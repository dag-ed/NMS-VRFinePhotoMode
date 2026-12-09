//! VR photo settings appended to the game's Camera options page.
use std::{
    ffi::{CStr, CString, c_char, c_void},
    io,
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use crate::{
    button::ShortcutBinding,
    caller::with_caller,
    hooks::{self, Hook},
    memory,
    settings::{PhotoConfig, ResolutionMode, Settings},
};

use crate::game_build::edition_187408::settings_ui::*;

const RESTART_TITLE: &CStr = c"UI_POPUP_RESTART_TITLE";
const SAVE_ERROR: &CStr = c"Could not save VR photo settings";

type Builder = *mut c_void;
type Footer = unsafe extern "system" fn(Builder, u8, u8) -> i32;
type Section = unsafe extern "system" fn(Builder, *const c_char, i32);
type Toggle = unsafe extern "system" fn(
    Builder,
    *const c_char,
    *const c_char,
    u8,
    u8,
    *const *const c_char,
) -> u8;
type Slider = unsafe extern "system" fn(
    Builder,
    *const c_char,
    *const c_char,
    f32,
    f32,
    f32,
    f32,
    *const SliderFormat,
) -> f32;
type BeginList =
    unsafe extern "system" fn(Builder, *const c_char, *const c_char, i32, i32, *const i32);
type ListItem = unsafe extern "system" fn(Builder, *const c_char, i32);
type EndList = unsafe extern "system" fn(Builder) -> i32;

#[repr(C)]
struct SliderFormat {
    step: f32,
    multiplier: f32,
    suffix: *const c_char,
    printf_format: *const c_char,
}

const PRESETS: [(u32, u32, &CStr); 4] = [
    (1280, 720, c"1280 x 720"),
    (1920, 1080, c"1920 x 1080"),
    (2560, 1440, c"2560 x 1440"),
    (3840, 2160, c"3840 x 2160"),
];
const DESKTOP: i32 = 0;
const CUSTOM: i32 = 1;
const FIRST_PRESET: i32 = 2;

struct Draft {
    saved: PhotoConfig,
    edited: PhotoConfig,
    resolution: i32,
    restart_required: bool,
    save_failed: bool,
}

impl Draft {
    fn new(saved: PhotoConfig) -> Self {
        Self {
            saved,
            edited: saved,
            resolution: selection(saved),
            restart_required: false,
            save_failed: false,
        }
    }

    fn select_resolution(&mut self, resolution: i32) {
        if resolution == self.resolution {
            return;
        }
        self.resolution = resolution;
        self.edited.resolution_mode = if resolution == DESKTOP {
            ResolutionMode::Desktop
        } else {
            ResolutionMode::Custom
        };
        if let Some(&(width, height, _)) = resolution
            .checked_sub(FIRST_PRESET)
            .and_then(|index| PRESETS.get(index as usize))
        {
            self.edited.width = width;
            self.edited.height = height;
        }
    }
}

struct Menu {
    base: usize,
    path: PathBuf,
    executable: PathBuf,
    applied: Settings,
    defaults: PhotoConfig,
    title: CString,
    draft: Mutex<DraftState>,
}

#[derive(Default)]
enum DraftState {
    #[default]
    Empty,
    Unreadable {
        retry_at: Instant,
    },
    Editing(Draft),
}

impl DraftState {
    fn get_or_load(
        &mut self,
        now: Instant,
        load: impl FnOnce() -> io::Result<Draft>,
    ) -> Option<&mut Draft> {
        if matches!(self, Self::Empty)
            || matches!(self, Self::Unreadable { retry_at } if now >= *retry_at)
        {
            *self = match load() {
                Ok(draft) => Self::Editing(draft),
                Err(_) => Self::Unreadable {
                    retry_at: now + Duration::from_secs(2),
                },
            };
        }
        match self {
            Self::Editing(draft) => Some(draft),
            _ => None,
        }
    }
}

static MENU: OnceLock<Menu> = OnceLock::new();
static ORIGINAL_FOOTER: AtomicUsize = AtomicUsize::new(0);

fn selection(config: PhotoConfig) -> i32 {
    if config.resolution_mode == ResolutionMode::Desktop {
        DESKTOP
    } else {
        PRESETS
            .iter()
            .position(|&(w, h, _)| (w, h) == (config.width, config.height))
            .map_or(CUSTOM, |index| FIRST_PRESET + index as i32)
    }
}

// The stock footer has three arguments. Leave r9 unused so the appended
// return address is the fifth argument, in the first Win64 stack slot.
with_caller!(settings_footer, footer, 40, 32, [], (Builder, u8, u8, usize) -> i32);

extern "system" fn footer(
    builder: Builder,
    native_dirty: u8,
    compact: u8,
    _unused: usize,
    caller: usize,
) -> i32 {
    let original: Footer = unsafe { std::mem::transmute(ORIGINAL_FOOTER.load(Ordering::Acquire)) };
    let stock = |dirty| unsafe { original(builder, dirty, compact) };
    let Some(menu) = MENU.get() else {
        return stock(native_dirty);
    };
    if caller != menu.base + CAMERA_FOOTER_RETURN
        || memory::read::<4>(builder.cast::<u8>().wrapping_add(STANDARD_FRONTEND)).ok()
            != Some([0; 4])
    {
        return stock(native_dirty);
    }
    let Ok(mut editing) = menu.draft.try_lock() else {
        return stock(native_dirty);
    };
    let draft = editing.get_or_load(Instant::now(), || {
        let config = PhotoConfig::read(&menu.path)?;
        let mut draft = Draft::new(config);
        draft.restart_required = menu.restart_required(config).unwrap_or(false);
        Ok(draft)
    });
    let Some(draft) = draft else {
        return stock(native_dirty);
    };
    // SAFETY: Only the build-checked Camera page call supplies this stock builder.
    unsafe { menu.draw(builder, draft) };
    let photo_dirty = draft.saved != draft.edited;
    if photo_dirty {
        // The shared footer uses both the builder flag and its dirty argument.
        let _ = unsafe { memory::write(builder as usize + OPTIONS_CHANGED, &[1]) };
    }
    let result = stock(native_dirty | u8::from(photo_dirty));
    match result {
        // The game's Apply and confirmed Reset both persist the current options.
        1 | 3 => {
            if result == 3 {
                draft.edited = menu.defaults;
            }
            if draft.edited != draft.saved {
                match menu.apply(draft) {
                    Ok(restart) => {
                        let mut saved = Draft::new(draft.edited);
                        saved.restart_required = restart;
                        *draft = saved;
                    }
                    Err(error) => {
                        crate::debug_error("could not save VR photo settings", &error);
                        draft.save_failed = true;
                    }
                }
            }
        }
        2 => *editing = DraftState::Empty,
        _ => {}
    }
    result
}

impl Menu {
    fn restart_required(&self, config: PhotoConfig) -> io::Result<bool> {
        Ok(
            config.effective_size(&self.executable)? != self.applied.size
                || config.enable_photo_pause != self.applied.enable_photo_pause
                || config.enable_vr_chest_armour != self.applied.enable_vr_chest_armour
                || config.enable_photo_shortcut != self.applied.enable_photo_shortcut
                || config.photo_shortcut_binding != self.applied.photo_shortcut_binding,
        )
    }

    fn apply(&self, draft: &Draft) -> io::Result<bool> {
        let restart = self.restart_required(draft.edited)?;
        draft.edited.save(&self.path, draft.saved)?;
        Ok(restart)
    }

    unsafe fn draw(&self, builder: Builder, draft: &mut Draft) {
        let section: Section = unsafe { std::mem::transmute(self.base + SETTINGS_SECTION) };
        unsafe { section(builder, self.title.as_ptr(), 0) };
        if draft.restart_required {
            unsafe { section(builder, RESTART_TITLE.as_ptr(), 0) };
        }
        if draft.save_failed {
            unsafe { section(builder, SAVE_ERROR.as_ptr(), 0) };
        }
        if crate::RESIZE_ERROR.get().is_some() {
            unsafe { section(builder, c"Photo resize failed".as_ptr(), 0) };
        }
        let saved = draft.saved;
        let resolution = unsafe { self.resolution(builder, draft.resolution, selection(saved)) };
        draft.select_resolution(resolution);
        let config = &mut draft.edited;
        if config.resolution_mode == ResolutionMode::Custom {
            let dimensions = (config.width, config.height);
            config.width = unsafe {
                self.number(
                    builder,
                    c"Photo width",
                    config.width as f32,
                    saved.width as f32,
                    8192.min(16_777_216 / config.height) as f32,
                    c" px",
                )
            } as u32;
            config.height = unsafe {
                self.number(
                    builder,
                    c"Photo height",
                    config.height as f32,
                    saved.height as f32,
                    8192.min(16_777_216 / config.width) as f32,
                    c" px",
                )
            } as u32;
            if (config.width, config.height) != dimensions {
                draft.resolution = CUSTOM;
            }
        }
        let fov = unsafe {
            self.number(
                builder,
                c"Photo vertical FOV",
                config.vertical_fov as f32,
                saved.vertical_fov as f32,
                150.0,
                c" deg",
            )
        };
        if fov != config.vertical_fov as f32 {
            config.vertical_fov = f64::from(fov);
        }
        config.options.show_frame = unsafe {
            self.toggle(
                builder,
                c"Show photo frame",
                c"Show the frame when the photo menu is visible.",
                config.options.show_frame,
                saved.options.show_frame,
            )
        };
        config.options.include_glyphs = unsafe {
            self.toggle(
                builder,
                c"Include glyphs and galaxy",
                c"Save the address and galaxy when the photo menu is visible.",
                config.options.include_glyphs,
                saved.options.include_glyphs,
            )
        };
        config.enable_photo_pause = unsafe {
            self.toggle(
                builder,
                c"Pause time in Photo Mode",
                c"Pause when the game allows it. Changes require a game restart.",
                config.enable_photo_pause,
                saved.enable_photo_pause,
            )
        };
        config.enable_vr_chest_armour = unsafe {
            self.toggle(
                builder,
                c"Show VR chest armour",
                c"Show your equipped chest plate on your VR body. Requires a game restart.",
                config.enable_vr_chest_armour,
                saved.enable_vr_chest_armour,
            )
        };
        config.enable_photo_shortcut = unsafe {
            self.toggle(
                builder,
                c"Hold for Photo Mode",
                c"Enable the VR photo shortcut. Changes require a game restart.",
                config.enable_photo_shortcut,
                saved.enable_photo_shortcut,
            )
        };
        if config.enable_photo_shortcut {
            let selection = unsafe {
                self.cycle(
                    builder,
                    c"Photo shortcut binding",
                    c"Use the controller default or a SteamVR menu binding on either hand.",
                    (
                        config.photo_shortcut_binding as i32,
                        saved.photo_shortcut_binding as i32,
                    ),
                    ShortcutBinding::CHOICES.map(|(value, label)| (value as i32, label)),
                )
            };
            if let Some((binding, _)) = ShortcutBinding::CHOICES
                .into_iter()
                .find(|(binding, _)| *binding as i32 == selection)
            {
                config.photo_shortcut_binding = binding;
            }
        }
    }

    unsafe fn resolution(&self, builder: Builder, current: i32, previous: i32) -> i32 {
        let presets = PRESETS
            .iter()
            .enumerate()
            .map(|(index, &(_, _, label))| (FIRST_PRESET + index as i32, label));
        let selected = unsafe {
            self.cycle(
                builder,
                c"VR photo resolution",
                c"Output size for Photo Mode. A new size requires a VR game restart.",
                (current, previous),
                [(DESKTOP, c"Follow desktop"), (CUSTOM, c"Custom")]
                    .into_iter()
                    .chain(presets),
            )
        };
        if (DESKTOP..FIRST_PRESET + PRESETS.len() as i32).contains(&selected) {
            selected
        } else {
            current
        }
    }

    unsafe fn cycle(
        &self,
        builder: Builder,
        title: &CStr,
        description: &CStr,
        (current, previous): (i32, i32),
        choices: impl IntoIterator<Item = (i32, &'static CStr)>,
    ) -> i32 {
        let begin: BeginList = unsafe { std::mem::transmute(self.base + LIST_BEGIN) };
        let item: ListItem = unsafe { std::mem::transmute(self.base + LIST_ITEM) };
        let end: EndList = unsafe { std::mem::transmute(self.base + LIST_END) };
        let cycle_layout = 0;
        unsafe {
            begin(
                builder,
                title.as_ptr(),
                description.as_ptr(),
                current,
                previous,
                &cycle_layout,
            );
            for (value, label) in choices {
                item(builder, label.as_ptr(), value);
            }
            end(builder)
        }
    }

    unsafe fn number(
        &self,
        builder: Builder,
        name: &CStr,
        current: f32,
        saved: f32,
        max: f32,
        suffix: &CStr,
    ) -> f32 {
        let slider: Slider = unsafe { std::mem::transmute(self.base + SLIDER) };
        let format = SliderFormat {
            step: 1.0,
            multiplier: 1.0,
            suffix: suffix.as_ptr(),
            printf_format: std::ptr::null(),
        };
        let value = unsafe {
            slider(
                builder,
                name.as_ptr(),
                c"".as_ptr(),
                current,
                saved,
                1.0,
                max,
                &format,
            )
        };
        if value.is_finite() {
            value.clamp(1.0, max)
        } else {
            current
        }
    }

    unsafe fn toggle(
        &self,
        builder: Builder,
        name: &CStr,
        description: &CStr,
        current: bool,
        saved: bool,
    ) -> bool {
        let toggle: Toggle = unsafe { std::mem::transmute(self.base + TOGGLE) };
        let values = [c"UI_ENABLED".as_ptr(), c"UI_DISABLED".as_ptr()];
        unsafe {
            toggle(
                builder,
                name.as_ptr(),
                description.as_ptr(),
                u8::from(current),
                u8::from(saved),
                values.as_ptr(),
            ) != 0
        }
    }
}

/// The caller must verify the game's hash before supplying the mapped image.
pub(crate) unsafe fn install(
    base: usize,
    path: PathBuf,
    executable: PathBuf,
    applied: Settings,
) -> io::Result<()> {
    let call = memory::read::<5>((base + CAMERA_FOOTER_RETURN - 5) as *const u8)?;
    let displacement = i32::from_le_bytes([call[1], call[2], call[3], call[4]]);
    if call[0] != 0xe8
        || CAMERA_FOOTER_RETURN.checked_add_signed(displacement as isize) != Some(OPTIONS_FOOTER)
    {
        return Err(io::Error::other("Camera options footer does not match"));
    }
    let title = CString::new(format!(
        "VR Photo Mode ({} x {})",
        applied.size.width(),
        applied.size.height()
    ))
    .map_err(io::Error::other)?;
    let defaults = serde_json::from_str(include_str!("../../packaging/photo_settings.json"))?;
    unsafe {
        hooks::install(&[Hook {
            target: base + OPTIONS_FOOTER,
            detour: settings_footer as *const () as usize,
            original: &ORIGINAL_FOOTER,
        }])?
    };
    let menu = Menu {
        base,
        path,
        executable,
        applied,
        defaults,
        title,
        draft: Mutex::new(DraftState::default()),
    };
    let _ = MENU.set(menu);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Size;
    use std::fs;

    #[test]
    fn unreadable_settings_are_not_retried_each_frame() {
        let mut state = DraftState::default();
        let now = Instant::now();
        let mut reads = 0;
        let mut fail = || {
            reads += 1;
            Err(io::Error::other("unreadable"))
        };
        assert!(state.get_or_load(now, &mut fail).is_none());
        for frame in 1..=30 {
            assert!(
                state
                    .get_or_load(now + Duration::from_millis(frame * 16), &mut fail)
                    .is_none()
            );
        }
        assert_eq!(reads, 1);
        let config =
            serde_json::from_str(include_str!("../../packaging/photo_settings.json")).unwrap();
        assert!(
            state
                .get_or_load(now + Duration::from_secs(2), || Ok(Draft::new(config)))
                .is_some()
        );
    }

    #[test]
    fn keeps_custom_selected_when_the_dimensions_match_a_preset() {
        let config =
            serde_json::from_str(include_str!("../../packaging/photo_settings.json")).unwrap();
        let mut draft = Draft::new(config);
        assert_eq!(draft.resolution, DESKTOP);

        draft.select_resolution(CUSTOM);
        assert_eq!(draft.resolution, CUSTOM);
        assert_eq!(draft.edited.resolution_mode, ResolutionMode::Custom);
        assert_eq!((draft.edited.width, draft.edited.height), (2560, 1440));

        draft.select_resolution(FIRST_PRESET);
        assert_eq!(draft.resolution, FIRST_PRESET);
        assert_eq!((draft.edited.width, draft.edited.height), (1280, 720));
    }

    #[test]
    fn applies_options_and_fov_without_resizing_the_active_camera() -> io::Result<()> {
        let directory =
            std::env::temp_dir().join(format!("nmsvr-settings-menu-{}", std::process::id()));
        fs::create_dir(&directory)?;
        let path = directory.join("photo_settings.json");
        let result = (|| {
            fs::write(
                &path,
                r#"{"width":2560,"height":1440,"vertical_fov":60,"extra":{"kept":true}}"#,
            )?;
            let executable = directory.join("NMS.exe");
            let size = Size::new(2560, 1440)?;
            let applied = Settings::load(&path, &executable, Some(size))?;
            let initial = PhotoConfig::read(&path)?;
            let menu = Menu {
                base: 0,
                path: path.clone(),
                executable,
                applied,
                defaults: initial,
                title: CString::default(),
                draft: Mutex::new(DraftState::default()),
            };
            let mut session = applied;
            assert_eq!(
                session.photo_shortcut_binding,
                ShortcutBinding::ControllerDefault
            );

            let mut binding = Draft::new(PhotoConfig::read(&path)?);
            binding.edited.photo_shortcut_binding = ShortcutBinding::RightQuickMenu;
            assert!(menu.apply(&binding)?);
            session.reload_photo_defaults(&path)?;
            assert_eq!(
                session.photo_shortcut_binding,
                ShortcutBinding::ControllerDefault
            );
            let restarted = Settings::load(&path, &menu.executable, Some(size))?;
            assert_eq!(
                restarted.photo_shortcut_binding,
                ShortcutBinding::RightQuickMenu
            );
            let mut draft = Draft::new(PhotoConfig::read(&path)?);
            draft.edited = initial;
            draft.edited.vertical_fov = 70.5;
            draft.edited.options.show_frame = false;
            assert!(!menu.apply(&draft)?);
            session.reload_photo_defaults(&path)?;
            assert_eq!(session.vertical_fov, 70.5);
            assert!(!session.options.show_frame);
            assert!(session.options.include_glyphs);
            assert!(session.enable_vr_chest_armour);

            let mut armour = Draft::new(PhotoConfig::read(&path)?);
            armour.edited.enable_vr_chest_armour = false;
            assert!(menu.apply(&armour)?);
            session.reload_photo_defaults(&path)?;
            assert!(session.enable_vr_chest_armour);
            let restarted = Settings::load(&path, &menu.executable, Some(size))?;
            assert!(!restarted.enable_vr_chest_armour);

            let mut draft = Draft::new(PhotoConfig::read(&path)?);
            draft.edited.width = 1920;
            draft.edited.height = 1080;
            draft.edited.options.include_glyphs = false;
            assert!(menu.apply(&draft)?);
            session.reload_photo_defaults(&path)?;
            assert_eq!(session.size, size);
            assert!(!session.options.include_glyphs);
            let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
            assert_eq!(saved["extra"]["kept"], true);

            // Reject stale or invalid writes while preserving the last valid settings.
            let latest = fs::read(&path)?;
            assert!(menu.apply(&draft).is_err());
            let mut draft = Draft::new(PhotoConfig::read(&path)?);
            draft.edited.width = 8192;
            draft.edited.height = 8192;
            assert!(menu.apply(&draft).is_err());
            assert_eq!(fs::read(&path)?, latest);
            Ok(())
        })();
        let _ = fs::remove_file(&path);
        let _ = fs::remove_dir(directory);
        result
    }

    #[test]
    fn photo_pause_apply_and_discard_respect_the_running_setting() -> io::Result<()> {
        let directory =
            std::env::temp_dir().join(format!("nmsvr-pause-setting-{}", std::process::id()));
        fs::create_dir(&directory)?;
        let path = directory.join("photo_settings.json");
        let result = (|| {
            let legacy = r#"{"width":800,"height":600,"vertical_fov":60}"#;
            fs::write(&path, legacy)?;
            let executable = directory.join("NMS.exe");
            let mut session = Settings::load(&path, &executable, None)?;
            let initial = PhotoConfig::read(&path)?;
            let mut menu = Menu {
                base: 0,
                path: path.clone(),
                executable,
                applied: session,
                defaults: initial,
                title: CString::default(),
                draft: Mutex::new(DraftState::default()),
            };
            assert!(session.enable_photo_pause);
            assert!(!menu.restart_required(initial)?);

            let mut editing = DraftState::Editing(Draft::new(initial));
            let draft = editing
                .get_or_load(Instant::now(), || unreachable!())
                .unwrap();
            draft.edited.enable_photo_pause = false;
            assert_ne!(draft.saved, draft.edited);
            editing = DraftState::Empty; // Same discard path as the stock footer.
            let draft = editing
                .get_or_load(Instant::now(), || Ok(Draft::new(PhotoConfig::read(&path)?)))
                .unwrap();
            assert!(draft.edited.enable_photo_pause);
            assert_eq!(fs::read_to_string(&path)?, legacy);

            draft.edited.enable_photo_pause = false;
            assert!(menu.apply(draft)?);
            session.reload_photo_defaults(&path)?;
            assert!(session.enable_photo_pause);
            let saved = PhotoConfig::read(&path)?;
            assert!(!saved.enable_photo_pause);
            assert!(menu.restart_required(saved)?);
            menu.applied = Settings::load(&path, &menu.executable, None)?;
            assert!(!menu.applied.enable_photo_pause);
            assert!(!menu.restart_required(saved)?);

            let mut reset = Draft::new(saved);
            reset.edited = menu.defaults;
            assert!(menu.apply(&reset)?);
            assert!(PhotoConfig::read(&path)?.enable_photo_pause);
            Ok(())
        })();
        let _ = fs::remove_file(&path);
        let _ = fs::remove_dir(directory);
        result
    }
}
