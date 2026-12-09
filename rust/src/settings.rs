use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    io::Write,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};
use xmltree::{Element, XMLNode};

use crate::button::ShortcutBinding;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Size {
    width: u32,
    height: u32,
}

impl Size {
    pub const BASE_THUMBNAIL: Self = Self {
        width: 640,
        height: 360,
    };

    pub fn new(width: u32, height: u32) -> io::Result<Self> {
        if !(1..=8192).contains(&width)
            || !(1..=8192).contains(&height)
            || width * height > 16_777_216
        {
            return Err(invalid(
                "Photo dimensions exceed the 8192-side / 16 megapixel limit",
            ));
        }
        Ok(Self { width, height })
    }

    pub fn parse(text: &str) -> io::Result<Self> {
        let (width, height) = text
            .trim()
            .split_once('x')
            .ok_or_else(|| invalid("Expected WIDTHxHEIGHT"))?;
        Self::new(parse_dimension(width)?, parse_dimension(height)?)
    }

    pub fn width(self) -> u32 {
        self.width
    }
    pub fn height(self) -> u32 {
        self.height
    }
    pub fn aspect(self) -> f32 {
        self.width as f32 / self.height as f32
    }
}

pub const PHOTO_RESOURCE: &str = "PIPELINES/NMSVR_PHOTO.BIN";
pub(crate) const PREVIEW_RESOURCE: &str = "PIPELINES/NMSVR_PHOTO_PREVIEW.BIN";
pub const BASE_THUMBNAIL_RESOURCE: &str = "PIPELINES/NMSVR_BASE_THUMBNAIL.BIN";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ResolutionMode {
    Desktop,
    #[default]
    Custom,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResolutionSource {
    Desktop,
    Custom,
    CustomFallback,
    Prepared,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct PhotoOptions {
    #[serde(default = "enabled")]
    pub show_frame: bool,
    #[serde(default = "enabled")]
    pub include_glyphs: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub(crate) struct PhotoConfig {
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub resolution_mode: ResolutionMode,
    pub vertical_fov: f64,
    #[serde(default = "enabled")]
    pub enable_photo_shortcut: bool,
    #[serde(default = "enabled")]
    pub enable_vr_chest_armour: bool,
    #[serde(default = "enabled")]
    pub enable_photo_pause: bool,
    #[serde(flatten)]
    pub options: PhotoOptions,
    #[serde(default)]
    pub photo_shortcut_binding: ShortcutBinding,
}

impl PhotoConfig {
    pub(crate) fn runtime(self, executable: &Path, prepared: Option<Size>) -> io::Result<Settings> {
        Settings::resolve(self, prepared, || read_desktop_resolution(executable))
    }

    pub(crate) fn read(path: &Path) -> io::Result<Self> {
        Self::parse(&fs::read_to_string(path)?)
    }

    pub(crate) fn read_for_startup(path: &Path) -> (bool, io::Result<Self>) {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse_for_startup(&text),
            Err(error) => (enabled(), Err(error)),
        }
    }

    fn parse_for_startup(text: &str) -> (bool, io::Result<Self>) {
        let config = Self::parse(text);
        // An invalid capture setting should not change the independent pause feature.
        let pause = config.as_ref().map_or_else(
            |_| {
                decode::<serde_json::Value>(text)
                    .ok()
                    .and_then(|document| document.get("enable_photo_pause")?.as_bool())
                    .unwrap_or_else(enabled)
            },
            |config| config.enable_photo_pause,
        );
        (pause, config)
    }

    fn parse(text: &str) -> io::Result<Self> {
        let config: Self = decode(text)?;
        config.custom_size()?;
        validated_fov(config.vertical_fov)?;
        Ok(config)
    }

    pub(crate) fn custom_size(self) -> io::Result<Size> {
        Size::new(self.width, self.height)
    }

    pub(crate) fn effective_size(self, executable: &Path) -> io::Result<Size> {
        Ok(Settings::resolve(self, None, || read_desktop_resolution(executable))?.size)
    }

    pub(crate) fn save(self, path: &Path, previous: Self) -> io::Result<()> {
        self.custom_size()?;
        validated_fov(self.vertical_fov)?;
        let old = fs::read_to_string(path)?;
        if decode::<Self>(&old)? != previous {
            return Err(io::Error::other(
                "Photo settings changed outside the settings screen",
            ));
        }
        let mut document: serde_json::Map<String, serde_json::Value> = decode(&old)?;
        let changed: serde_json::Map<String, serde_json::Value> =
            serde_json::from_value(serde_json::to_value(self)?)?;
        document.extend(changed);

        // Stage the update beside the original and publish it only after the write completes.
        static NEXT_EDIT: AtomicUsize = AtomicUsize::new(0);
        let edit = NEXT_EDIT.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_extension(format!("{}.{}.tmp", std::process::id(), edit));
        let mut file = fs::File::create_new(&temp)?;
        let staged = (|| {
            serde_json::to_writer_pretty(&mut file, &document)?;
            file.write_all(b"\n")?;
            file.sync_all()
        })();
        drop(file);
        let result = staged.and_then(|()| {
            if fs::read_to_string(path)? != old {
                return Err(io::Error::other("Photo settings changed during the write"));
            }
            fs::rename(&temp, path)
        });
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub size: Size,
    pub source: ResolutionSource,
    pub vertical_fov: f32,
    pub enable_photo_shortcut: bool,
    pub enable_vr_chest_armour: bool,
    pub enable_photo_pause: bool,
    pub options: PhotoOptions,
    pub photo_shortcut_binding: ShortcutBinding,
}

impl Settings {
    pub fn load(path: &Path, game_exe: &Path, prepared: Option<Size>) -> io::Result<Self> {
        let raw = decode(&fs::read_to_string(path)?)?;
        Self::resolve(raw, prepared, || read_desktop_resolution(game_exe))
    }

    pub fn reload_photo_defaults(&mut self, path: &Path) -> io::Result<()> {
        let raw: PhotoConfig = decode(&fs::read_to_string(path)?)?;
        let vertical_fov = validated_fov(raw.vertical_fov)?;
        self.vertical_fov = vertical_fov;
        self.options = raw.options;
        Ok(())
    }

    fn resolve(
        raw: PhotoConfig,
        prepared: Option<Size>,
        desktop: impl FnOnce() -> io::Result<Size>,
    ) -> io::Result<Self> {
        let fallback = raw.custom_size()?;
        let vertical_fov = validated_fov(raw.vertical_fov)?;
        let (size, source) = match (prepared, raw.resolution_mode) {
            (Some(size), _) => (size, ResolutionSource::Prepared),
            (None, ResolutionMode::Custom) => (fallback, ResolutionSource::Custom),
            (None, ResolutionMode::Desktop) => desktop()
                .map_or((fallback, ResolutionSource::CustomFallback), |size| {
                    (size, ResolutionSource::Desktop)
                }),
        };
        Ok(Self {
            size,
            source,
            vertical_fov,
            enable_photo_shortcut: raw.enable_photo_shortcut,
            enable_vr_chest_armour: raw.enable_vr_chest_armour,
            enable_photo_pause: raw.enable_photo_pause,
            options: raw.options,
            photo_shortcut_binding: raw.photo_shortcut_binding,
        })
    }
}

fn decode<T: serde::de::DeserializeOwned>(text: &str) -> io::Result<T> {
    serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(text)).map_err(io::Error::other)
}

fn enabled() -> bool {
    true
}

pub(crate) const PHOTO_FOV_RANGE: std::ops::RangeInclusive<f32> = 1.0..=150.0;

fn validated_fov(value: f64) -> io::Result<f32> {
    let range = f64::from(*PHOTO_FOV_RANGE.start())..=f64::from(*PHOTO_FOV_RANGE.end());
    if !range.contains(&value) {
        return Err(invalid("vertical_fov must be between 1 and 150 degrees"));
    }
    Ok(value as f32)
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn parse_dimension(text: &str) -> io::Result<u32> {
    text.trim().parse().map_err(io::Error::other)
}

fn read_desktop_resolution(game_exe: &Path) -> io::Result<Size> {
    let binaries = game_exe
        .parent()
        .ok_or_else(|| invalid("Game executable has no parent"))?;
    desktop_resolution(&fs::read(
        binaries.join("SETTINGS/TKGRAPHICSSETTINGS.MXML"),
    )?)
}

fn desktop_resolution(xml: &[u8]) -> io::Result<Size> {
    let root = Element::parse(xml).map_err(io::Error::other)?;
    let property = |name: &str| {
        let mut items = root
            .children
            .iter()
            .filter_map(XMLNode::as_element)
            .filter(|item| {
                item.name == "Property"
                    && item
                        .attributes
                        .get("name")
                        .is_some_and(|value| value == name)
            });
        let item = items
            .next()
            .ok_or_else(|| invalid("Missing desktop dimension"))?;
        if items.next().is_some() {
            return Err(invalid("Ambiguous desktop dimension"));
        }
        let value = item
            .attributes
            .get("value")
            .ok_or_else(|| invalid("Missing desktop dimension value"))?;
        parse_dimension(value)
    };
    Size::new(property("ResolutionWidth")?, property("ResolutionHeight")?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOCK: &str = include_str!("../../packaging/photo_settings.json");

    #[test]
    fn photo_pause_defaults_to_enabled_and_accepts_an_explicit_override() {
        let defaults: serde_json::Value = decode(STOCK).unwrap();
        assert_eq!(defaults["enable_photo_pause"], true);

        for (suffix, expected) in [
            ("", true),
            (r#","enable_photo_pause":true"#, true),
            (r#","enable_photo_pause":false"#, false),
        ] {
            let document = format!(r#"{{"width":800,"height":600,"vertical_fov":60{suffix}}}"#);
            let config: PhotoConfig = decode(&document).unwrap();
            assert_eq!(config.enable_photo_pause, expected);
            assert_eq!(
                Settings::resolve(config, None, || panic!("custom resolution"))
                    .unwrap()
                    .enable_photo_pause,
                expected
            );
        }
    }

    #[test]
    fn photo_pause_at_startup_survives_invalid_capture_settings() {
        for (document, expected) in [
            (r#"{"width":800,"height":600,"vertical_fov":151}"#, true),
            (
                r#"{"width":800,"height":600,"vertical_fov":151,"enable_photo_pause":true}"#,
                true,
            ),
            (
                r#"{"width":800,"height":600,"vertical_fov":151,"enable_photo_pause":false}"#,
                false,
            ),
            (r#"{"width":"invalid","enable_photo_pause":false}"#, false),
            ("{", true),
        ] {
            let (pause, config) = PhotoConfig::parse_for_startup(document);
            assert_eq!(pause, expected);
            assert!(config.is_err());
        }
    }

    #[test]
    fn default_uses_desktop_and_prepared_size_overrides_it() {
        let desktop = || Size::new(1920, 1080);
        let settings = Settings::resolve(decode(STOCK).unwrap(), None, desktop).unwrap();
        assert_eq!(settings.source, ResolutionSource::Desktop);
        assert_eq!(settings.size, Size::new(1920, 1080).unwrap());
        assert_eq!(settings.vertical_fov, 60.0);
        let prepared = Size::parse("1366x768\r\n").unwrap();
        let settings = Settings::resolve(decode(STOCK).unwrap(), Some(prepared), desktop).unwrap();
        assert_eq!(settings.source, ResolutionSource::Prepared);
        assert_eq!(settings.size, prepared);
    }

    #[test]
    fn invalid_desktop_uses_configured_size_and_legacy_settings_stay_custom() {
        let settings =
            Settings::resolve(decode(STOCK).unwrap(), None, || desktop_resolution(b"<x/>"))
                .unwrap();
        assert_eq!(settings.source, ResolutionSource::CustomFallback);
        assert_eq!(settings.size, Size::new(2560, 1440).unwrap());
        let legacy = r#"{"width": 800, "height": 600, "vertical_fov": 70}"#;
        let settings =
            Settings::resolve(decode(legacy).unwrap(), None, || panic!("legacy is custom"))
                .unwrap();
        assert_eq!(settings.source, ResolutionSource::Custom);
        assert!(settings.options.include_glyphs && settings.options.show_frame);
    }

    #[test]
    fn validates_mxml_dimensions_and_photo_options() {
        let xml = r#"<Data><Property name="ResolutionWidth" value="1920"/><Property name="ResolutionHeight" value="1080"/></Data>"#;
        assert_eq!(
            desktop_resolution(xml.as_bytes()).unwrap(),
            Size::new(1920, 1080).unwrap()
        );
        let duplicate = xml.replace(
            "</Data>",
            r#"<Property name="ResolutionWidth" value="1280"/></Data>"#,
        );
        assert!(desktop_resolution(duplicate.as_bytes()).is_err());
        assert!(Size::new(8192, 8192).is_err());
        assert!(Size::new(8193, 1).is_err());
        assert!(decode::<PhotoOptions>(r#"{"include_glyphs": 1}"#).is_err());
        assert!(
            !decode::<PhotoOptions>("\u{feff}{\"show_frame\":false}")
                .unwrap()
                .show_frame
        );
    }
}
