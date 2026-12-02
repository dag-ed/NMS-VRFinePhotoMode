use std::{
    ffi::c_void,
    io,
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use crate::{
    display,
    display_geometry::Frame,
    hooks::{self, Hook},
    memory, openvr_frame, openvr_input, photo_capture, photo_lens, photo_menu,
    settings::Settings,
};

pub(crate) use crate::game_build::edition_187408::photo_ui::PHOTO_UI;
use crate::game_build::edition_187408::photo_ui::*;

static GAME: OnceLock<Game> = OnceLock::new();
static ORIGINAL_STATE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_UPDATE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_RESET: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_SELECT: AtomicUsize = AtomicUsize::new(0);
static OWNER: AtomicUsize = AtomicUsize::new(0);
static ACTIVE_SCENE: AtomicUsize = AtomicUsize::new(0);

pub(crate) struct Game {
    base: usize,
    config: PathBuf,
    session: Mutex<Session>,
}

struct Session {
    settings: Settings,
    origin: Option<[f32; 3]>,
    frame_angles: Option<(f32, f32)>,
    menu: photo_menu::Follow,
    wrist: photo_menu::WristMenu,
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
        if ACTIVE_SCENE.load(Ordering::Acquire) != 0 {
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

    fn leave_photo(&self, owner: usize) {
        let Ok(mut session) = self.session.lock() else {
            return;
        };
        if ACTIVE_SCENE.load(Ordering::Acquire) != owner {
            return;
        }
        ACTIVE_SCENE.store(0, Ordering::Release);
        session.hide_frame();
        display::set_eyes(None);
        let mut menu = std::mem::take(&mut session.menu);
        let mut wrist = std::mem::take(&mut session.wrist);
        session.origin = None;
        drop(session);
        // When the scene was replaced, even reading the old menu handles is
        // unsafe. The old roots belong to the outgoing scene.
        if self.scene() == Some(owner) {
            menu.exit(self.base, owner);
            wrist.restore(self.base, owner);
            self.change_body(owner, false);
        } else {
            OWNER.store(0, Ordering::Release);
        }
        photo_capture::exit();
    }
}

fn lost_owner(owner: usize, current: Option<usize>) -> Option<usize> {
    (owner != 0 && current != Some(owner)).then_some(owner)
}

pub(crate) fn check_owner() {
    let owner = ACTIVE_SCENE.load(Ordering::Acquire);
    if owner != 0
        && let Some(game) = game()
        && !game.photo_active(owner, true)
    {
        game.leave_photo(owner);
    }
}

impl Session {
    fn update_eyes(&mut self) {
        if self.origin.is_none()
            && let Some((origin, eyes)) = openvr_frame::photo_eyes()
        {
            self.origin = Some(origin);
            display::set_eyes(Some(eyes));
        }
    }

    fn update_frame(&mut self, ui: *mut c_void) {
        if self.origin.is_none() {
            return;
        }
        let visible =
            self.settings.options.show_frame && byte(ui as usize + MENU_HIDDEN) == Some(0);
        let angles = (photo_lens::fov(), photo_lens::roll());
        if visible && self.frame_angles != Some(angles) {
            if display::set_frame(Some(Frame {
                aspect: self.settings.size.aspect(),
                fov: angles.0,
                roll: angles.1,
            })) {
                self.frame_angles = Some(angles);
            }
        } else if !visible && self.frame_angles.is_some() {
            self.hide_frame();
        }
    }

    fn hide_frame(&mut self) {
        if display::set_frame(None) {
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
    let opening_view = GAME.get().and_then(|game| {
        let scene = game.current_scene(ui)?;
        (next == 1 && integer(ui as usize + STATE) == Some(2))
            .then(|| photo_menu::camera_pose(game.base, scene))
            .flatten()
    });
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
    let owner = ACTIVE_SCENE.load(Ordering::Acquire);
    if let Some(old) = lost_owner(owner, active.then_some(scene)) {
        game.leave_photo(old);
    }
    if !active {
        return;
    }
    game.change_body(scene, true);
    let Ok(mut session) = game.session.lock() else {
        return;
    };
    if ACTIVE_SCENE.load(Ordering::Acquire) == 0 {
        let _ = session.settings.reload_photo_defaults(&game.config);
        // The original transition has initialized the native editor.
        unsafe {
            photo_lens::start_session(
                game.base,
                ui as usize,
                session.settings.vertical_fov,
                session.settings.options.include_glyphs,
            )
        };
        ACTIVE_SCENE.store(scene, Ordering::Release);
    }
    session.wrist.hide(game.base, scene);
    session.update_eyes();
    session
        .menu
        .change_mode(game.base, scene, next == 1, opening_view);
    session.update_frame(ui);
    drop(session);
    photo_capture::prepare(false);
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
    let Some(scene) = game.current_scene(ui) else {
        return;
    };
    photo_capture::prepare(true);
    let photo_state = integer(ui as usize + STATE);
    let active =
        ACTIVE_SCENE.load(Ordering::Acquire) == scene && matches!(photo_state, Some(1 | 2));
    if active {
        photo_capture::prepare(false);
    }
    let now = Instant::now();
    let Ok(mut session) = game.session.lock() else {
        return;
    };
    if active {
        session.wrist.hide(game.base, scene);
        session.update_eyes();
        session.update_frame(ui);
        let editing = photo_state == Some(1);
        session.menu.update(
            game.base,
            scene,
            editing,
            editing && game.menu_visible(ui as usize),
        );
    }
    let install = session.settings.enable_photo_shortcut
        && session.shortcut_status == 0
        && now >= session.shortcut_retry;
    if install {
        session.shortcut_retry = now + Duration::from_secs(2);
    }
    let status = session.shortcut_status;
    let binding = session.settings.photo_shortcut_binding;
    drop(session);
    if active {
        photo_capture::preview_tick(game, scene, ui as usize);
    }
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
pub unsafe fn install(base: usize, config: PathBuf, settings: Settings) -> io::Result<()> {
    let game = Game {
        base,
        config,
        session: Mutex::new(Session {
            settings,
            origin: None,
            frame_angles: None,
            menu: photo_menu::Follow::default(),
            wrist: photo_menu::WristMenu::default(),
            shortcut_status: 0,
            shortcut_retry: Instant::now(),
        }),
    };
    unsafe {
        hooks::install(&[
            photo_lens::format_hook(base),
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
    use std::path::Path;

    #[test]
    fn verifies_the_owner_even_when_the_stock_exit_notification_is_missing() {
        assert_eq!(lost_owner(0, Some(42)), None);
        assert_eq!(lost_owner(42, Some(42)), None);
        assert_eq!(lost_owner(42, None), Some(42));
        assert_eq!(lost_owner(42, Some(43)), Some(42));
    }

    #[test]
    #[ignore = "requires the installed, supported copy of the game"]
    fn registers_ui_and_body_hooks_in_an_offline_game_image() {
        use std::os::windows::ffi::OsStrExt;
        use std::ptr::null_mut;
        use windows_sys::Win32::System::LibraryLoader::{
            DONT_RESOLVE_DLL_REFERENCES, LoadLibraryExW,
        };

        let executable = PathBuf::from(std::env::var_os("NMSVR_TEST_EXE").unwrap());
        crate::game_build::verify(&executable).unwrap();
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
        let settings = Settings::load(&config, &executable, None).unwrap();
        unsafe { install(image as usize, config.clone(), settings) }.unwrap();
        unsafe { crate::display::install(image as usize) }.unwrap();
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
