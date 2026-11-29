use serde::Deserialize;
use std::{fs, io, path::Path};
use xmltree::{Element, XMLNode};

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

    pub fn resource(self) -> String {
        format!("PIPELINES/NMSVR_PHOTO_{}X{}.BIN", self.width, self.height)
    }
}

pub const BASE_THUMBNAIL_RESOURCE: &str = "PIPELINES/NMSVR_BASE_THUMBNAIL.BIN";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ResolutionMode {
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
pub struct PhotoOptions {
    #[serde(default = "enabled")]
    pub show_frame: bool,
    #[serde(default = "enabled")]
    pub include_glyphs: bool,
}

#[derive(Debug, Deserialize)]
struct RawSettings {
    width: u32,
    height: u32,
    #[serde(default)]
    resolution_mode: ResolutionMode,
    vertical_fov: f64,
    #[serde(default = "enabled")]
    enable_photo_shortcut: bool,
    #[serde(flatten)]
    options: PhotoOptions,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub size: Size,
    pub source: ResolutionSource,
    pub vertical_fov: f32,
    pub enable_photo_shortcut: bool,
    pub options: PhotoOptions,
}

impl Settings {
    pub fn load(path: &Path, game_exe: &Path, prepared: Option<Size>) -> io::Result<Self> {
        let raw: RawSettings = decode(&fs::read_to_string(path)?)?;
        Self::resolve(raw, prepared, || {
            let binaries = game_exe
                .parent()
                .ok_or_else(|| invalid("Game executable has no parent"))?;
            desktop_resolution(&fs::read(
                binaries.join("SETTINGS/TKGRAPHICSSETTINGS.MXML"),
            )?)
        })
    }

    pub fn reload_options(&mut self, path: &Path) -> io::Result<()> {
        self.options = decode(&fs::read_to_string(path)?)?;
        Ok(())
    }

    fn resolve(
        raw: RawSettings,
        prepared: Option<Size>,
        desktop: impl FnOnce() -> io::Result<Size>,
    ) -> io::Result<Self> {
        let fallback = Size::new(raw.width, raw.height)?;
        if !(1.0..=150.0).contains(&raw.vertical_fov) {
            return Err(invalid("vertical_fov must be between 1 and 150 degrees"));
        }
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
            vertical_fov: raw.vertical_fov as f32,
            enable_photo_shortcut: raw.enable_photo_shortcut,
            options: raw.options,
        })
    }
}

fn decode<T: serde::de::DeserializeOwned>(text: &str) -> io::Result<T> {
    serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(text)).map_err(io::Error::other)
}

fn enabled() -> bool {
    true
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn parse_dimension(text: &str) -> io::Result<u32> {
    text.trim().parse().map_err(io::Error::other)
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

    const STOCK: &str = include_str!("../../research/vr_photo/photo_settings.json");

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
