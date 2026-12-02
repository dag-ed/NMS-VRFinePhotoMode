//! A native Lens page for the local VR Photo Mode editor.
use std::{
    ffi::c_char,
    ptr,
    sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
};

use crate::{
    hooks::Hook,
    memory,
    optics::{FOCUS_DISTANCES, FOCUS_WIDTHS, Focus},
    settings::PHOTO_FOV_RANGE,
};

use crate::game_build::edition_187408::photo_lens::*;

static DEFAULT: AtomicU32 = AtomicU32::new(60.0f32.to_bits());
static DEFAULT_GLYPHS: AtomicBool = AtomicBool::new(false);
static VALUES: [AtomicU32; OPTIONS.len()] = [const { AtomicU32::new(0) }; OPTIONS.len()];
static ORIGINAL_FORMAT: AtomicUsize = AtomicUsize::new(0);
const FOV: usize = 0;
const ROLL: usize = 1;
const DOF: usize = 2;
const FOCUS_DISTANCE: usize = 3;
const FOCUS_WIDTH: usize = 4;
const LENS_FLARE: usize = 5;
const PREVIEW: usize = 6;
const GLYPHS: usize = 7;

const DEPTH_OF_FIELD_FORMAT: i32 = 5;
// The stock float formatter uses formats 0..=7.
const TOGGLE_FORMAT: i32 = 8;
const TOGGLE_OFF: f32 = 0.0;
const TOGGLE_ON: f32 = 1.0;

pub(crate) const ROLL_RANGE: std::ops::RangeInclusive<f32> = -180.0..=180.0;

struct OptionSpec {
    key: &'static [u8],
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    format: i32,
    choices: &'static [f32],
    default: f32,
}

impl OptionSpec {
    const fn toggle(key: &'static [u8]) -> Self {
        Self {
            key,
            range: TOGGLE_OFF..=TOGGLE_ON,
            step: TOGGLE_ON - TOGGLE_OFF,
            format: TOGGLE_FORMAT,
            choices: &[TOGGLE_OFF, TOGGLE_ON],
            default: TOGGLE_OFF,
        }
    }
}

const OPTIONS: [OptionSpec; 8] = [
    OptionSpec {
        key: b"FIELD_OF_VIEW\0",
        range: PHOTO_FOV_RANGE,
        step: 1.0,
        format: 4,
        choices: &[],
        default: 60.0,
    },
    OptionSpec {
        key: b"CTRL_BTN_PHOTO_CAMERAROLLRIGHT\0",
        range: ROLL_RANGE,
        step: 1.0,
        format: 4,
        choices: &[],
        default: 0.0,
    },
    OptionSpec {
        key: b"DEPTH_OF_FIELD\0",
        range: 0.0..=3.0,
        step: 1.0,
        format: DEPTH_OF_FIELD_FORMAT,
        choices: &[],
        default: 0.0,
    },
    OptionSpec {
        key: b"DEPTH_OF_FIELD_DISTANCE\0",
        range: FOCUS_DISTANCES[0]..=FOCUS_DISTANCES[FOCUS_DISTANCES.len() - 1],
        step: 0.25,
        format: 2,
        choices: &FOCUS_DISTANCES,
        default: 8.0,
    },
    OptionSpec {
        key: b"FOCAL_PLANE_DEPTH\0",
        range: FOCUS_WIDTHS[0]..=FOCUS_WIDTHS[FOCUS_WIDTHS.len() - 1],
        step: 0.25,
        format: 2,
        choices: &FOCUS_WIDTHS,
        default: 4.0,
    },
    OptionSpec::toggle(b"LENS FLARE\0"),
    OptionSpec::toggle(b"CAPTURE PREVIEW\0"),
    OptionSpec::toggle(b"GLYPHS AND GALAXY\0"),
];

#[repr(C)]
struct NativeList {
    capacity: u32,
    count: u32,
    data: usize,
}

#[repr(C)]
struct Group {
    key: [u8; 32],
    options: NativeList,
}

// Inline storage and self-pointer for the supported build's MSVC std::function.
#[repr(C, align(8))]
#[derive(Default)]
struct Callback {
    storage: [usize; 7],
    object: usize,
}

impl Callback {
    fn initialize(&mut self, vtable: usize, payload: usize) {
        self.storage[0] = vtable;
        self.storage[1] = payload;
        self.object = self as *mut Self as usize;
    }
}

type CopyCallback = unsafe extern "system" fn(*const usize, *mut usize) -> *mut usize;
type Get = extern "system" fn(usize) -> f32;
type Set = unsafe extern "system" fn(usize, *const f32);

#[repr(C)]
struct CallbackTable<T> {
    copy: CopyCallback,
    move_to: CopyCallback,
    call: T,
    type_info: extern "system" fn(usize) -> usize,
    destroy: extern "system" fn(usize, u8),
    target: extern "system" fn(usize) -> usize,
}

impl<T> CallbackTable<T> {
    const fn new(call: T) -> Self {
        Self {
            copy: copy_callback,
            move_to: copy_callback,
            call,
            type_info: no_target,
            destroy: destroy_callback,
            target: no_target,
        }
    }
}

static GETTER: CallbackTable<Get> = CallbackTable::new(get);
static SETTER: CallbackTable<Set> = CallbackTable::new(set);

unsafe extern "system" fn copy_callback(source: *const usize, dest: *mut usize) -> *mut usize {
    // The inline object holds its vtable and an index into the lens settings.
    unsafe { ptr::copy_nonoverlapping(source, dest, 2) };
    dest
}

extern "system" fn no_target(_: usize) -> usize {
    0
}

extern "system" fn destroy_callback(_: usize, _: u8) {}

extern "system" fn get(object: usize) -> f32 {
    // The native option passes a live copy of the two-word callback object.
    let index = unsafe { (object as *const usize).add(1).read() };
    value(index)
}

fn value(index: usize) -> f32 {
    VALUES
        .get(index)
        .map_or(0.0, |value| f32::from_bits(value.load(Ordering::Relaxed)))
}

fn toggle_label(row: &[u8; 0x80]) -> Option<&'static [u8]> {
    let format = i32::from_le_bytes(row[0x7c..].try_into().unwrap());
    if format != TOGGLE_FORMAT
        || !OPTIONS
            .iter()
            .any(|spec| spec.format == TOGGLE_FORMAT && row[8..0x28].starts_with(spec.key))
    {
        return None;
    }
    let value = f32::from_le_bytes(row[0x74..0x78].try_into().unwrap());
    match value {
        TOGGLE_OFF => Some(b"UI_DISABLED\0"),
        TOGGLE_ON => Some(b"UI_ENABLED\0"),
        _ => None,
    }
}

type FormatFloat = unsafe extern "system" fn(*const u8, *mut u8);

unsafe extern "system" fn format_float(option: *const u8, output: *mut u8) {
    if !output.is_null()
        && let Ok(row) = memory::read::<0x80>(option)
        && let Some(label) = toggle_label(&row)
    {
        // The native formatter's caller supplies a live 512-byte output buffer.
        // The editor translates the returned key before drawing the row.
        unsafe { ptr::copy_nonoverlapping(label.as_ptr(), output, label.len()) };
    } else {
        let original: FormatFloat =
            unsafe { std::mem::transmute(ORIGINAL_FORMAT.load(Ordering::Acquire)) };
        unsafe { original(option, output) };
    }
}

pub(crate) fn format_hook(base: usize) -> Hook {
    Hook {
        target: base + FORMAT_FLOAT,
        detour: format_float as *const () as usize,
        original: &ORIGINAL_FORMAT,
    }
}

unsafe extern "system" fn set(object: usize, value: *const f32) {
    // The native slider passes a pointer to its current float.
    let index = unsafe { (object as *const usize).add(1).read() };
    let request = unsafe { value.read() };
    let Some(spec) = OPTIONS
        .get(index)
        .filter(|option| option.range.contains(&request))
    else {
        return;
    };
    let current = self::value(index);
    let next = if spec.choices.is_empty() {
        request
    } else if request > current {
        spec.choices
            .iter()
            .copied()
            .find(|choice| *choice > current)
            .unwrap_or(current)
    } else if request < current {
        spec.choices
            .iter()
            .rev()
            .copied()
            .find(|choice| *choice < current)
            .unwrap_or(current)
    } else {
        current
    };
    VALUES[index].store(next.to_bits(), Ordering::Relaxed);
}

pub(crate) fn fov() -> f32 {
    f32::from_bits(VALUES[FOV].load(Ordering::Relaxed))
}

pub(crate) fn roll() -> f32 {
    f32::from_bits(VALUES[ROLL].load(Ordering::Relaxed))
}

pub(crate) fn reset() {
    VALUES[FOV].store(DEFAULT.load(Ordering::Relaxed), Ordering::Relaxed);
    for (value, spec) in VALUES[FOV + 1..GLYPHS]
        .iter()
        .zip(&OPTIONS[FOV + 1..GLYPHS])
    {
        value.store(spec.default.to_bits(), Ordering::Relaxed);
    }
    reset_glyphs();
}

fn begin_glyphs(default: bool) {
    DEFAULT_GLYPHS.store(default, Ordering::Relaxed);
    reset_glyphs();
}

fn reset_glyphs() {
    let default = if DEFAULT_GLYPHS.load(Ordering::Relaxed) {
        TOGGLE_ON
    } else {
        TOGGLE_OFF
    };
    VALUES[GLYPHS].store(default.to_bits(), Ordering::Relaxed);
}

pub(crate) fn include_glyphs(menu_visible: bool) -> bool {
    menu_visible && value(GLYPHS) == TOGGLE_ON
}

pub(crate) fn focus() -> Focus {
    let distance = value(FOCUS_DISTANCE);
    let width = value(FOCUS_WIDTH);
    Focus {
        mode: value(DOF) as usize,
        distance: FOCUS_DISTANCES
            .iter()
            .position(|v| *v == distance)
            .unwrap_or(0),
        width: FOCUS_WIDTHS.iter().position(|v| *v == width).unwrap_or(0),
    }
}

pub(crate) fn lens_flare() -> bool {
    value(LENS_FLARE) == TOGGLE_ON
}

pub(crate) fn preview_enabled() -> bool {
    value(PREVIEW) == TOGGLE_ON
}

type Allocate = unsafe extern "system" fn(usize, *const c_char, i32, *const c_char) -> usize;
type ConstructFloat = unsafe extern "system" fn(
    usize,
    *const [u8; 32],
    f32,
    f32,
    f32,
    i32,
    *mut Callback,
    *mut Callback,
    *mut Callback,
) -> usize;
type AppendOption = unsafe extern "system" fn(*mut NativeList, *const usize);
type Refresh = unsafe extern "system" fn(usize);

// The native group's emplace specialization has a split Win64 argument area.
// Argument 2 is unused. Arguments 5/6 hold the insertion index and constructor,
// and arguments 13/14 hold the old data and optional inline storage.
type Grow = unsafe extern "system" fn(
    *mut NativeList,
    usize,
    usize,
    usize,
    usize,
    *mut Callback,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
) -> usize;

fn key_matches(address: usize, prefix: &[u8]) -> bool {
    memory::read::<32>(address as *const u8).is_ok_and(|key| key.starts_with(prefix))
}

unsafe fn append_option(base: usize, list: *mut NativeList, index: usize) -> bool {
    let allocate: Allocate = unsafe { std::mem::transmute(base + ALLOCATE) };
    let construct: ConstructFloat = unsafe { std::mem::transmute(base + CONSTRUCT_FLOAT) };
    let append: AppendOption = unsafe { std::mem::transmute(base + APPEND_OPTION) };
    let empty = (base + EMPTY_STRING) as *const c_char;
    let spec = &OPTIONS[index];
    let option = unsafe { allocate(0x100, empty, 0, empty) };
    if option == 0 {
        return false;
    }
    let mut key = [0; 32];
    key[..spec.key.len()].copy_from_slice(spec.key);
    let mut getter = Callback::default();
    let mut setter = Callback::default();
    let mut enabled = Callback::default();
    getter.initialize(&GETTER as *const _ as usize, index);
    setter.initialize(&SETTER as *const _ as usize, index);
    unsafe {
        construct(
            option,
            &key,
            *spec.range.start(),
            *spec.range.end(),
            spec.step,
            spec.format,
            &mut getter,
            &mut setter,
            &mut enabled,
        );
        // The native list owns the option, including destruction at scene teardown.
        append(list, &option);
    }
    true
}

fn matches_option(base: usize, option: usize, spec: &OptionSpec) -> bool {
    option != 0
        && memory::read::<8>(option as *const u8)
            .is_ok_and(|word| usize::from_le_bytes(word) == base + FLOAT_VTABLE)
        && key_matches(option + 8, spec.key)
}

unsafe fn update_scene_glyph_option(base: usize, scene: *mut Group) {
    // The native Scene group owns this list even when the editor is reopened.
    let list = unsafe { ptr::addr_of_mut!((*scene).options) };
    let NativeList {
        count,
        capacity,
        data,
    } = unsafe { list.read() };
    if count > capacity || count > 32 || (count != 0 && data == 0) {
        return;
    }
    for index in 0..count as usize {
        let option = unsafe { (data as *const usize).add(index).read() };
        if matches_option(base, option, &OPTIONS[GLYPHS]) {
            let refresh: Refresh = unsafe { std::mem::transmute(base + REFRESH_FLOAT) };
            unsafe { refresh(option) };
            return;
        }
    }
    unsafe { append_option(base, list, GLYPHS) };
}

/// Call on the native UI thread after entering local VR Photo Mode. The caller
/// must provide the supported game image and its live Photo Mode editor.
pub(crate) unsafe fn start_session(base: usize, ui: usize, default: f32, glyphs: bool) {
    DEFAULT.store(default.to_bits(), Ordering::Relaxed);
    begin_glyphs(glyphs);
    reset();

    let list = (ui + GROUPS) as *mut NativeList;
    // SAFETY: The supported editor owns this header for its lifetime. This UI
    // thread is responsible for constructing and changing the native pages.
    let NativeList {
        count,
        capacity,
        data,
    } = unsafe { list.read() };
    if count == 0 || count > capacity || data == 0 || !key_matches(data, b"SCENE\0") {
        return;
    }
    unsafe { update_scene_glyph_option(base, data as *mut Group) };
    let lens = data + size_of::<Group>();
    if count == 2 && key_matches(lens, b"LENS\0") {
        let options = unsafe { &(*(lens as *const Group)).options };
        if options.count as usize <= GLYPHS && options.data != 0 {
            let refresh: Refresh = unsafe { std::mem::transmute(base + REFRESH_FLOAT) };
            for (index, spec) in OPTIONS.iter().take(options.count as usize).enumerate() {
                let option = unsafe { (options.data as *const usize).add(index).read() };
                if matches_option(base, option, spec) {
                    unsafe { refresh(option) };
                }
            }
        }
        return;
    }
    if count != 1 {
        return;
    }

    let group = if count < capacity {
        let group = lens as *mut Group;
        let mut key = [0; 32];
        key[..4].copy_from_slice(b"LENS");
        // This is the unused slot immediately after the initialized Scene page.
        unsafe {
            group.write(Group {
                key,
                options: NativeList {
                    capacity: 0,
                    count: 0,
                    data: 0,
                },
            });
            (*list).count = 2;
        }
        group
    } else {
        let grow: Grow = unsafe { std::mem::transmute(base + GROW_GROUPS) };
        let mut constructor = Callback::default();
        constructor.initialize(base + GROUP_CONSTRUCTOR_VTABLE, base + LENS_KEY);
        let grown = unsafe {
            grow(
                list,
                0,
                2,
                data,
                1,
                &mut constructor,
                0,
                0,
                0,
                0,
                0,
                0,
                data,
                0,
            )
        };
        unsafe { (*list).data = grown };
        (grown + size_of::<Group>()) as *mut Group
    };
    unsafe {
        let options = ptr::addr_of_mut!((*group).options);
        for index in 0..GLYPHS {
            if !append_option(base, options, index) {
                break;
            }
        }
        // The stock page renderer requires at least one selectable row.
        if (*group).options.count == 0 {
            (*list).count = 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_glyph_selection_is_local_to_the_session_and_gated_by_the_menu() {
        begin_glyphs(true);
        assert!(include_glyphs(true));
        assert!(!include_glyphs(false));
        let callback = [0, GLYPHS];
        let first_shutter = include_glyphs(true);
        unsafe { set(callback.as_ptr() as usize, &TOGGLE_OFF) };
        let second_shutter = include_glyphs(true);
        assert!(first_shutter);
        assert!(!second_shutter);
        reset_glyphs();
        assert!(include_glyphs(true));

        begin_glyphs(false);
        assert!(!include_glyphs(true));
        unsafe { set(callback.as_ptr() as usize, &TOGGLE_ON) };
        assert!(include_glyphs(true));
        assert!(!include_glyphs(false));
        assert!(include_glyphs(true));
        begin_glyphs(false);
        assert!(!include_glyphs(true));
    }

    #[test]
    fn binary_labels_use_the_generic_game_keys_only_for_toggle_rows() {
        let mut row = [0; 0x80];
        row[8..8 + OPTIONS[LENS_FLARE].key.len()].copy_from_slice(OPTIONS[LENS_FLARE].key);
        row[0x7c..].copy_from_slice(&8i32.to_le_bytes());
        assert_eq!(toggle_label(&row), Some(b"UI_DISABLED\0".as_slice()));
        row[0x74..0x78].copy_from_slice(&1.0f32.to_le_bytes());
        assert_eq!(toggle_label(&row), Some(b"UI_ENABLED\0".as_slice()));
        row[0x7c..].copy_from_slice(&5i32.to_le_bytes());
        assert_eq!(toggle_label(&row), None);
    }

    #[test]
    fn binary_lens_options_use_the_native_off_and_on_choices() {
        for index in [LENS_FLARE, PREVIEW] {
            let spec = &OPTIONS[index];
            assert_eq!(spec.format, TOGGLE_FORMAT);
            assert_eq!(spec.range, 0.0..=1.0);
            assert_eq!(spec.step, 1.0);
            assert_eq!(spec.default, 0.0);
            let callback = [0, index];
            let selected = || {
                if index == LENS_FLARE {
                    lens_flare()
                } else {
                    preview_enabled()
                }
            };

            VALUES[index].store(spec.default.to_bits(), Ordering::Relaxed);
            assert!(!selected());
            unsafe { set(callback.as_ptr() as usize, &1.0) };
            assert!(selected());
            unsafe { set(callback.as_ptr() as usize, &0.0) };
            assert!(!selected());
        }
    }
}
