use std::{
    ffi::c_void,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use crate::{
    hooks::{self, Hook},
    installer::DIMENSIONS,
    memory, openvr_frame, openvr_input, photo_capture, photo_lens,
    settings::{Settings, Size},
};

const SCENE_SLOT: usize = 0x6f71768;
const MODE_SLOT: usize = 0x6ef5660;
const ALLOW_SLOT: usize = 0x5351a5b;
pub(crate) const PHOTO_UI: usize = 0x87f9e0 + 0x1ef60;
const STATE: usize = 0x9a4;
const MENU_HIDDEN: usize = 0x9bd;
const SCENE_OPTIONS: usize = 0x988;
const INTEGER_OPTION_VTABLE: usize = 0x4b58820;
const PLAYER: usize = 0x72ce80;
const MODEL: usize = 0x148;
const UI_STATE_CHANGED: usize = 0x98e3c0;
const UI_UPDATE: usize = 0x98cf10;
const RESET_PHOTO: usize = 0x98eb40;
const OPEN_PHOTO: usize = 0x991330;
const SELECT_MODEL: usize = 0x15516a0;
const REFRESH_MODEL: usize = 0x1551a30;

static GAME: OnceLock<Game> = OnceLock::new();
static ORIGINAL_STATE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_UPDATE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_RESET: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_SELECT: AtomicUsize = AtomicUsize::new(0);
static OWNER: AtomicUsize = AtomicUsize::new(0);

pub(crate) struct Game {
    base: usize,
    config: PathBuf,
    session: Mutex<Session>,
}

struct Session {
    settings: Settings,
    active: bool,
    origin: Option<[f32; 3]>,
    frame_angles: Option<(f32, f32)>,
    shortcut_status: i32,
    shortcut_retry: Instant,
}

type Change = unsafe extern "system" fn(*mut c_void, i32);
type Update = unsafe extern "system" fn(*mut c_void, f32);
type Select = unsafe extern "system" fn(*mut c_void) -> i32;
type ObjectFn = unsafe extern "system" fn(*mut c_void);

fn pointer(address: usize) -> Option<usize> {
    let value = usize::from_le_bytes(memory::read(address as *const u8).ok()?);
    (value != 0).then_some(value)
}

fn integer(address: usize) -> Option<i32> {
    Some(i32::from_le_bytes(memory::read(address as *const u8).ok()?))
}

fn byte(address: usize) -> Option<u8> {
    Some(memory::read::<1>(address as *const u8).ok()?[0])
}

impl Game {
    pub(crate) fn scene(&self) -> Option<usize> {
        if integer(self.base + MODE_SLOT) != Some(5) {
            return None;
        }
        pointer(self.base + SCENE_SLOT)
    }

    fn current_scene(&self, ui: *mut c_void) -> Option<usize> {
        self.scene().filter(|scene| scene + PHOTO_UI == ui as usize)
    }

    pub(crate) fn photo_active(&self, scene: usize, editing: bool) -> bool {
        self.scene() == Some(scene)
            && integer(scene + PHOTO_UI + STATE)
                .is_some_and(|state| state == 2 || editing && state == 1)
    }

    pub(crate) fn menu_visible(&self, ui: usize) -> bool {
        byte(ui + MENU_HIDDEN) == Some(0)
    }

    pub(crate) fn vignette_percent(&self, ui: usize) -> Option<u8> {
        // The supported build puts VIGNETTE in the fourth row of the Scene
        // group. Verify the native integer option before using its value.
        let scene = pointer(ui + SCENE_OPTIONS)?;
        let count = integer(scene.checked_add(0x24)?)?;
        if count <= 3 {
            return None;
        }
        let options = pointer(scene.checked_add(0x28)?)?;
        let option = pointer(options.checked_add(3 * size_of::<usize>())?)?;
        let record = memory::read::<0x78>(option as *const u8).ok()?;
        let vtable = usize::from_le_bytes(record[..8].try_into().ok()?);
        let current = i32::from_le_bytes(record[0x74..0x78].try_into().ok()?);
        (vtable == self.base + INTEGER_OPTION_VTABLE
            && &record[8..17] == b"VIGNETTE\0"
            && (0..=100).contains(&current))
        .then_some(current as u8)
    }

    pub(crate) fn camera(&self) -> Option<(Settings, Option<[f32; 3]>)> {
        let session = self.session.lock().ok()?;
        let mut settings = session.settings;
        if session.active {
            settings.vertical_fov = photo_lens::fov();
        }
        Some((settings, session.origin))
    }

    fn local_model(&self, scene: usize) -> Option<usize> {
        let player = scene + PLAYER;
        pointer(player + MODEL).filter(|model| pointer(*model) == Some(player))
    }

    fn change_body(&self, scene: usize, active: bool) {
        let model = self.local_model(scene);
        let owner = if active { model.unwrap_or(0) } else { 0 };
        let previous = OWNER.swap(owner, Ordering::AcqRel);
        if owner != previous
            && let Some(model) = model.filter(|&model| owner == model || previous == model)
        {
            let refresh: ObjectFn = unsafe { std::mem::transmute(self.base + REFRESH_MODEL) };
            unsafe { refresh(model as _) };
        }
    }
}

impl Session {
    fn update_frame(&mut self, ui: *mut c_void) {
        let Some(origin) = self.origin else {
            return;
        };
        let visible =
            self.settings.options.show_frame && byte(ui as usize + MENU_HIDDEN) == Some(0);
        let angles = (photo_lens::fov(), photo_lens::roll());
        if visible && self.frame_angles != Some(angles) {
            if unsafe {
                openvr_frame::show_frame(&origin, angles.0, self.settings.size.aspect(), angles.1)
            } == 0
            {
                self.frame_angles = Some(angles);
            }
        } else if !visible && self.frame_angles.is_some() {
            self.hide_frame();
        }
    }

    fn hide_frame(&mut self) {
        if matches!(openvr_frame::hide_frame(), 0 | 11) {
            self.frame_angles = None;
        }
    }
}

fn body_mode(stock: i32, owner: bool, photo: bool) -> i32 {
    if owner && photo && matches!(stock, 2 | 3) {
        4
    } else {
        stock
    }
}

unsafe extern "system" fn select_model(model: *mut c_void) -> i32 {
    let original: Select = unsafe { std::mem::transmute(ORIGINAL_SELECT.load(Ordering::Acquire)) };
    let stock = unsafe { original(model) };
    let owns_model = !model.is_null() && OWNER.load(Ordering::Acquire) == model as usize;
    let photo = owns_model
        && GAME
            .get()
            .and_then(Game::scene)
            .is_some_and(|scene| matches!(integer(scene + PHOTO_UI + STATE), Some(1 | 2)));
    body_mode(stock, owns_model, photo)
}

unsafe extern "system" fn change_state(ui: *mut c_void, next: i32) {
    let original: Change = unsafe { std::mem::transmute(ORIGINAL_STATE.load(Ordering::Acquire)) };
    unsafe { original(ui, next) };
    let Some(game) = GAME.get() else {
        return;
    };
    let Some(scene) = game.current_scene(ui) else {
        return;
    };
    if integer(ui as usize + STATE) != Some(next) {
        return;
    }
    let active = matches!(next, 1 | 2);
    game.change_body(scene, active);
    let Ok(mut session) = game.session.lock() else {
        return;
    };
    if active {
        if !session.active {
            let _ = session.settings.reload_photo_defaults(&game.config);
            // The original transition has initialized the native editor.
            unsafe {
                photo_lens::start_session(game.base, ui as usize, session.settings.vertical_fov)
            };
        }
        if session.origin.is_none() {
            let mut origin = [0.0; 3];
            if matches!(unsafe { openvr_frame::photo_eye(&mut origin) }, 0 | 1) {
                session.origin = Some(origin);
            }
        }
        session.update_frame(ui);
    } else {
        session.hide_frame();
        session.origin = None;
    }
    session.active = active;
    drop(session);
    if next == 2 {
        photo_capture::prepare(false);
    } else if !active {
        photo_capture::exit();
    }
}

unsafe extern "system" fn reset_photo(ui: *mut c_void) {
    let original: ObjectFn = unsafe { std::mem::transmute(ORIGINAL_RESET.load(Ordering::Acquire)) };
    if GAME.get().and_then(|game| game.current_scene(ui)).is_some()
        && matches!(integer(ui as usize + STATE), Some(1 | 2))
    {
        // The stock reset refreshes the values of all native rows, including Lens.
        photo_lens::reset();
    }
    unsafe { original(ui) };
}

unsafe extern "system" fn update(ui: *mut c_void, elapsed: f32) {
    let original: Update = unsafe { std::mem::transmute(ORIGINAL_UPDATE.load(Ordering::Acquire)) };
    unsafe { original(ui, elapsed) };
    let Some(game) = GAME.get() else {
        return;
    };
    if game.current_scene(ui).is_none() {
        return;
    }
    photo_capture::prepare(true);
    if integer(ui as usize + STATE) == Some(2) {
        photo_capture::prepare(false);
    }
    let now = Instant::now();
    let Ok(mut session) = game.session.lock() else {
        return;
    };
    session.update_frame(ui);
    let install = session.settings.enable_photo_shortcut
        && session.shortcut_status == 0
        && now >= session.shortcut_retry;
    if install {
        session.shortcut_retry = now + Duration::from_secs(2);
    }
    let status = session.shortcut_status;
    let binding = session.settings.photo_shortcut_binding;
    drop(session);
    let status = if install {
        let status = openvr_input::install_photo_button(binding);
        if let Ok(mut session) = game.session.lock() {
            session.shortcut_status = status;
        }
        status
    } else {
        status
    };
    if status == 1
        && openvr_input::take_photo_button() != 0
        && byte(game.base + ALLOW_SLOT).is_some_and(|value| value != 0)
        && integer(ui as usize + STATE) == Some(0)
    {
        let open: ObjectFn = unsafe { std::mem::transmute(game.base + OPEN_PHOTO) };
        unsafe { open(ui) };
    }
}

pub(crate) fn game() -> Option<&'static Game> {
    GAME.get()
}

/// The caller must verify the supported game image before installing its UI hooks.
pub unsafe fn install(base: usize, game_exe: &Path, config: PathBuf) -> io::Result<()> {
    let package = config
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| io::Error::other("Missing package path"))?;
    let size = match fs::read_to_string(package.join(DIMENSIONS)) {
        Ok(marker) => Some(Size::parse(&marker)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let settings = Settings::load(&config, game_exe, size)?;
    let game = Game {
        base,
        config,
        session: Mutex::new(Session {
            settings,
            active: false,
            origin: None,
            frame_angles: None,
            shortcut_status: 0,
            shortcut_retry: Instant::now(),
        }),
    };
    unsafe {
        hooks::install(&[
            Hook {
                target: base + UI_STATE_CHANGED,
                detour: change_state as *const () as usize,
                original: &ORIGINAL_STATE,
            },
            Hook {
                target: base + UI_UPDATE,
                detour: update as *const () as usize,
                original: &ORIGINAL_UPDATE,
            },
            Hook {
                target: base + RESET_PHOTO,
                detour: reset_photo as *const () as usize,
                original: &ORIGINAL_RESET,
            },
            Hook {
                target: base + SELECT_MODEL,
                detour: select_model as *const () as usize,
                original: &ORIGINAL_SELECT,
            },
        ])
    }?;
    GAME.set(game)
        .map_err(|_| io::Error::other("Photo UI already initialized"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the installed, supported copy of the game"]
    fn registers_ui_and_body_hooks_in_an_offline_game_image() {
        use std::os::windows::ffi::OsStrExt;
        use std::ptr::null_mut;
        use windows_sys::Win32::System::LibraryLoader::{
            DONT_RESOLVE_DLL_REFERENCES, LoadLibraryExW,
        };

        let executable = PathBuf::from(std::env::var_os("NMSVR_TEST_EXE").unwrap());
        crate::pause::verify_build(&executable).unwrap();
        let path: Vec<u16> = executable
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        // This fixture never calls game initialization. The image and trampolines
        // stay mapped until the test process exits.
        let image =
            unsafe { LoadLibraryExW(path.as_ptr(), null_mut(), DONT_RESOLVE_DLL_REFERENCES) };
        assert!(!image.is_null(), "{}", io::Error::last_os_error());
        let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packaging/photo_settings.json");
        unsafe { install(image as usize, &executable, config.clone()) }.unwrap();
        assert_ne!(ORIGINAL_STATE.load(Ordering::Acquire), 0);
        assert_ne!(ORIGINAL_UPDATE.load(Ordering::Acquire), 0);
        assert_ne!(ORIGINAL_RESET.load(Ordering::Acquire), 0);
        assert_ne!(ORIGINAL_SELECT.load(Ordering::Acquire), 0);
        let (settings, _) = game().unwrap().camera().unwrap();
        unsafe { crate::settings_ui::install(image as usize, config, executable, settings) }
            .unwrap();
    }

    #[test]
    fn preserves_hidden_vehicle_remote_and_other_models() {
        for stock in 0..=8 {
            assert_eq!(body_mode(stock, false, true), stock);
            assert_eq!(body_mode(stock, true, false), stock);
            assert_eq!(
                body_mode(stock, true, true),
                if matches!(stock, 2 | 3) { 4 } else { stock }
            );
        }
    }
}
