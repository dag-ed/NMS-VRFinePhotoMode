use std::{
    ffi::{CStr, c_void},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
};

use windows_sys::Win32::System::SystemInformation::GetTickCount64;

use crate::{
    button::{self, Binding, PhotoButton, ShortcutBinding},
    hooks::{self, Hook},
    openvr_frame::table,
};

const STALL_MS: u64 = 400;
const LEFT_PATH: &CStr = c"/user/hand/left";

type Update = unsafe extern "system" fn(*const Input, *mut c_void, u32, u32) -> i32;
type Digital = unsafe extern "system" fn(*const Input, u64, *mut DigitalAction, u32, u64) -> i32;
type StringProperty = unsafe extern "system" fn(u32, i32, *mut u8, u32, *mut i32) -> u32;

#[repr(C)]
struct Input(*const InputTable);

#[repr(C)]
struct InputTable {
    before_action: [usize; 2],
    action: unsafe extern "system" fn(*const Input, *const u8, *mut u64) -> i32,
    input_source: unsafe extern "system" fn(*const Input, *const u8, *mut u64) -> i32,
    update: Update,
    digital: Digital,
    before_origin: [usize; 20],
    origin: unsafe extern "system" fn(*const Input, u64, *mut Origin, u32) -> i32,
    bindings:
        unsafe extern "system" fn(*const Input, u64, *mut BindingInfo, u32, u32, *mut u32) -> i32,
}

#[repr(C)]
struct System {
    before_left: [usize; 18],
    device_index: unsafe extern "system" fn(i32) -> u32,
    before_string: [usize; 9],
    string: StringProperty,
}

#[repr(C)]
#[derive(Default)]
struct DigitalAction {
    active: u8,
    origin: u64,
    state: u8,
    changed: u8,
    update_time: f32,
}

#[repr(C)]
struct Origin {
    device_path: u64,
    index: u32,
    component: [u8; 128],
}

#[repr(C)]
struct BindingInfo {
    device: [u8; 128],
    input: [u8; 128],
    mode: [u8; 128],
    slot: [u8; 128],
    source: [u8; 32],
}

#[derive(Default)]
struct Control {
    button: PhotoButton,
    captured: bool,
    origin: u64,
}

struct InputBinding {
    input: usize,
    string_property: StringProperty,
    default: Option<&'static Binding>,
    hand_path: &'static CStr,
    hand: u64,
    actions: [u64; 2],
}

#[derive(Default)]
struct State {
    controls: [Control; 2],
    requested: Option<u64>,
    last_pump: u64,
    last_update: Option<u64>,
    last_sample: u64,
}

static BINDING: OnceLock<InputBinding> = OnceLock::new();
static STATE: Mutex<Option<State>> = Mutex::new(None);
static INSTALL: Mutex<()> = Mutex::new(());
static SAMPLE: AtomicU64 = AtomicU64::new(0);
static ORIGINAL_UPDATE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_DIGITAL: AtomicUsize = AtomicUsize::new(0);

fn c_bytes(array: &[u8]) -> Option<&[u8]> {
    Some(&array[..array.iter().position(|byte| *byte == 0)?])
}

fn controller(property: StringProperty, index: u32) -> Option<&'static Binding> {
    if index == u32::MAX {
        return None;
    }
    let mut name = [0u8; 128];
    let mut error = 0;
    unsafe {
        property(
            index,
            7000,
            name.as_mut_ptr(),
            name.len() as u32,
            &mut error,
        )
    };
    if error != 0 {
        return None;
    }
    button::binding(std::str::from_utf8(c_bytes(&name)?).ok()?)
}

fn matches_binding(binding: &InputBinding, api: &InputTable, action: u64, origin: u64) -> bool {
    let input = binding.input as *const Input;
    let mut source = Origin {
        device_path: 0,
        index: 0,
        component: [0; 128],
    };
    if unsafe { (api.origin)(input, origin, &mut source, size_of::<Origin>() as u32) } != 0
        || source.device_path != binding.hand
        || binding.default.is_some_and(|default| {
            controller(binding.string_property, source.index)
                .is_none_or(|actual| actual.controller != default.controller)
        })
    {
        return false;
    }
    let mut bindings: [BindingInfo; 16] = std::array::from_fn(|_| BindingInfo {
        device: [0; 128],
        input: [0; 128],
        mode: [0; 128],
        slot: [0; 128],
        source: [0; 32],
    });
    let mut count = 0;
    if unsafe {
        (api.bindings)(
            input,
            action,
            bindings.as_mut_ptr(),
            size_of::<BindingInfo>() as u32,
            16,
            &mut count,
        )
    } != 0
        || count > 16
    {
        return false;
    }
    matches_click(
        &bindings[..count as usize],
        binding.hand_path,
        binding.default,
    )
}

fn matches_click(bindings: &[BindingInfo], hand_path: &CStr, default: Option<&Binding>) -> bool {
    let mut hand_bindings = bindings
        .iter()
        .filter(|entry| c_bytes(&entry.device) == Some(hand_path.to_bytes()));
    let Some(first) = hand_bindings.next() else {
        return false;
    };
    let Some(path) = c_bytes(&first.input).filter(|path| path.starts_with(b"/input/")) else {
        return false;
    };
    let click = |entry: &BindingInfo| {
        if c_bytes(&entry.input) != Some(path) || c_bytes(&entry.slot) != Some(b"click") {
            return false;
        }
        let mode = c_bytes(&entry.mode);
        if let Some(default) = default {
            path == default.input_path.as_bytes() && mode == Some(b"button")
        } else {
            matches!(
                mode,
                Some(b"button" | b"trigger" | b"joystick" | b"trackpad")
            )
        }
    };
    click(first) && hand_bindings.all(click)
}

unsafe extern "system" fn update(
    caller: *const Input,
    sets: *mut c_void,
    size: u32,
    count: u32,
) -> i32 {
    let original: Update = unsafe { std::mem::transmute(ORIGINAL_UPDATE.load(Ordering::Acquire)) };
    let error = unsafe { original(caller, sets, size, count) };
    let Some(binding) = BINDING
        .get()
        .filter(|binding| binding.input == caller as usize)
    else {
        return error;
    };
    let sample = SAMPLE.fetch_add(1, Ordering::Relaxed) + 1;
    let api = unsafe { &*(*caller).0 };
    let now = unsafe { GetTickCount64() };
    let digital: Digital = unsafe { std::mem::transmute(ORIGINAL_DIGITAL.load(Ordering::Acquire)) };
    let readings = binding.actions.map(|action| {
        let mut raw = DigitalAction::default();
        if error != 0
            || unsafe {
                digital(
                    caller,
                    action,
                    &mut raw,
                    size_of::<DigitalAction>() as u32,
                    binding.hand,
                )
            } != 0
            || raw.active == 0
        {
            return None;
        }
        let capture =
            raw.state != 0 && raw.changed != 0 && matches_binding(binding, api, action, raw.origin);
        Some((raw, capture))
    });

    let Ok(mut state) = STATE.lock() else {
        return error;
    };
    let Some(state) = state.as_mut().filter(|state| state.last_sample < sample) else {
        return error;
    };
    state.last_sample = sample;
    // The game thread may have polled while SteamVR was providing the sample.
    // A newer poll must not look like a very old poll after unsigned subtraction.
    let stalled = now.saturating_sub(state.last_pump) > STALL_MS
        || state
            .last_update
            .is_some_and(|last| now.saturating_sub(last) > STALL_MS);
    state.last_update = Some(now);
    if stalled || error != 0 {
        state.requested = None;
    }
    for (control, reading) in state.controls.iter_mut().zip(readings) {
        let Some((raw, capture)) = reading else {
            if control.captured {
                control.button.interrupt();
            }
            continue;
        };
        if capture && !control.captured {
            control.captured = true;
            control.origin = raw.origin;
        }
        if !control.captured {
            continue;
        }
        if stalled {
            control.button.interrupt();
        }
        let interrupted = control.button.interrupted;
        if control.button.update(raw.state != 0, now) {
            state.requested = Some(now);
        }
        if !interrupted && !control.button.down && !control.button.menu && !control.button.changed {
            control.captured = false;
        }
    }
    error
}

unsafe extern "system" fn digital(
    caller: *const Input,
    action: u64,
    data: *mut DigitalAction,
    size: u32,
    device: u64,
) -> i32 {
    let original: Digital =
        unsafe { std::mem::transmute(ORIGINAL_DIGITAL.load(Ordering::Acquire)) };
    let error = unsafe { original(caller, action, data, size, device) };
    if error != 0 || size < size_of::<DigitalAction>() as u32 {
        return error;
    }
    let Some(binding) = BINDING.get().filter(|binding| {
        binding.input == caller as usize && (device == 0 || device == binding.hand)
    }) else {
        return error;
    };
    if !binding.actions.contains(&action) {
        return error;
    }
    let Some(data) = (unsafe { data.as_mut() }) else {
        return error;
    };
    if data.active == 0 {
        return error;
    }
    let Ok(state) = STATE.lock() else {
        return error;
    };
    let Some(state) = state.as_ref() else {
        return error;
    };
    if let Some((_, control)) = binding
        .actions
        .iter()
        .zip(&state.controls)
        .find(|&(&candidate, control)| candidate == action && control.captured)
    {
        rewrite_digital(data, control);
    }
    error
}

fn rewrite_digital(data: &mut DigitalAction, control: &Control) {
    if data.origin == 0 || data.origin == control.origin {
        data.state = control.button.menu.into();
        data.changed = control.button.changed.into();
        data.origin = control.origin;
        data.update_time = 0.0;
    }
}

fn initialize(selection: ShortcutBinding) -> Option<(&'static Input, InputBinding)> {
    let input = unsafe { table::<Input>(c"IVRInput_011") }?;
    let api = unsafe { input.0.as_ref() }?;
    let system = unsafe { table::<System>(c"FnTable:IVRSystem_026") }?;
    let (hand_path, names, default) = if let Some((path, actions)) = selection.sources() {
        (path, actions, None)
    } else {
        let device = unsafe { (system.device_index)(1) };
        let binding = controller(system.string, device)?;
        (LEFT_PATH, [binding.on_foot, binding.in_ship], Some(binding))
    };
    let mut hand = 0;
    if unsafe { (api.input_source)(input, hand_path.as_ptr().cast(), &mut hand) } != 0 || hand == 0
    {
        return None;
    }
    let mut actions = [0; 2];
    for (action, name) in actions.iter_mut().zip(names) {
        let name = std::ffi::CString::new(name).ok()?;
        if unsafe { (api.action)(input, name.as_bytes_with_nul().as_ptr(), action) } != 0
            || *action == 0
        {
            return None;
        }
    }
    if actions[0] == actions[1] {
        return None;
    }
    Some((
        input,
        InputBinding {
            input: input as *const Input as usize,
            string_property: system.string,
            default,
            hand_path,
            hand,
            actions,
        },
    ))
}

pub(crate) fn install_photo_button(selection: ShortcutBinding) -> i32 {
    let Ok(_guard) = INSTALL.lock() else {
        return -1;
    };
    if BINDING.get().is_some() {
        return 1;
    }
    let Some((input, candidate)) = initialize(selection) else {
        return 0;
    };
    let api = unsafe { &*input.0 };
    let result = unsafe {
        hooks::install(&[
            Hook {
                target: api.update as usize,
                detour: update as *const () as usize,
                original: &ORIGINAL_UPDATE,
            },
            Hook {
                target: api.digital as usize,
                detour: digital as *const () as usize,
                original: &ORIGINAL_DIGITAL,
            },
        ])
    };
    if result.is_err() {
        return -1;
    }
    let Ok(mut state) = STATE.lock() else {
        return -1;
    };
    *state = Some(State::default());
    if BINDING.set(candidate).is_ok() {
        1
    } else {
        -1
    }
}

#[unsafe(no_mangle)]
pub(crate) extern "C" fn take_photo_button() -> i32 {
    let Ok(mut state) = STATE.lock() else {
        return 0;
    };
    let Some(state) = state.as_mut() else {
        return 0;
    };
    let now = unsafe { GetTickCount64() };
    state.last_pump = now;
    state
        .requested
        .take()
        .is_some_and(|at| now.wrapping_sub(at) <= STALL_MS)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_the_other_hands_press_and_release() {
        let control = Control {
            captured: true,
            origin: 42,
            ..Default::default()
        };
        for pressed in [true, false] {
            let mut other = DigitalAction {
                active: 1,
                origin: 17,
                state: pressed.into(),
                changed: 1,
                update_time: -0.25,
            };
            rewrite_digital(&mut other, &control);
            assert_eq!(other.origin, 17);
            assert_eq!(other.state, u8::from(pressed));
            assert_eq!(other.changed, 1);
            assert_eq!(other.update_time, -0.25);
        }
    }

    #[test]
    fn preserves_the_short_press_pulse_for_captured_and_empty_origins() {
        let mut control = Control {
            captured: true,
            origin: 42,
            ..Default::default()
        };
        control.button.menu = true;
        control.button.changed = true;
        for origin in [0, 42] {
            let mut data = DigitalAction {
                active: 1,
                origin,
                ..Default::default()
            };
            rewrite_digital(&mut data, &control);
            assert_eq!((data.origin, data.state, data.changed), (42, 1, 1));
        }
    }

    fn entry(device: &CStr, path: &CStr, mode: &CStr, slot: &CStr) -> BindingInfo {
        let mut binding = unsafe { std::mem::zeroed::<BindingInfo>() };
        for (output, input) in [
            (&mut binding.device, device),
            (&mut binding.input, path),
            (&mut binding.mode, mode),
            (&mut binding.slot, slot),
        ] {
            output[..input.to_bytes().len()].copy_from_slice(input.to_bytes());
        }
        binding
    }

    #[test]
    fn accepts_the_selected_steamvr_click_on_either_hand() {
        let (right, actions) = ShortcutBinding::RightQuickMenu.sources().unwrap();
        assert!(actions.iter().all(|action| action.ends_with("/quick_menu")));
        let mut bindings = [
            entry(LEFT_PATH, c"/input/y", c"button", c"click"),
            entry(right, c"/input/joystick", c"joystick", c"click"),
        ];
        assert!(matches_click(&bindings, right, None));
        let touch = button::binding("oculus_touch");
        assert!(matches_click(&bindings, LEFT_PATH, touch));
        assert!(!matches_click(&bindings, right, touch));

        bindings[0] = entry(right, c"/input/a", c"button", c"click");
        assert!(!matches_click(&bindings, right, None));
        bindings[1] = entry(right, c"/input/a", c"button", c"touch");
        assert!(!matches_click(&bindings, right, None));
        assert!(!matches_click(&bindings, LEFT_PATH, None));
    }

    #[test]
    fn preserves_openvr_input_abi_and_handles_absence() {
        assert_eq!(size_of::<DigitalAction>(), 24);
        assert_eq!(size_of::<Origin>(), 144);
        assert_eq!(size_of::<BindingInfo>(), 544);
        assert_eq!(
            std::mem::offset_of!(InputTable, update),
            4 * size_of::<usize>()
        );
        assert_eq!(
            std::mem::offset_of!(InputTable, digital),
            5 * size_of::<usize>()
        );
        assert_eq!(
            std::mem::offset_of!(InputTable, bindings),
            27 * size_of::<usize>()
        );
        assert_eq!(install_photo_button(ShortcutBinding::ControllerDefault), 0);
        assert_eq!(take_photo_button(), 0);
    }
}
