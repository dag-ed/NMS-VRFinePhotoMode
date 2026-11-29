//! A native Lens page for the local VR Photo Mode editor.
use std::{
    ffi::c_char,
    ptr,
    sync::atomic::{AtomicU32, Ordering},
};

use crate::{memory, settings::PHOTO_FOV_RANGE};

const GROUPS: usize = 0x980;
const ALLOCATE: usize = 0x2c928d0;
const EMPTY_STRING: usize = 0x4b11fb0;
const CONSTRUCT_FLOAT: usize = 0x9bd590;
const FLOAT_VTABLE: usize = 0x4b587e0;
const REFRESH_FLOAT: usize = 0x9bd560;
const APPEND_OPTION: usize = 0x9bd9e0;
const GROW_GROUPS: usize = 0x9bfd30;
const GROUP_CONSTRUCTOR_VTABLE: usize = 0x4b57d60;
const LENS_KEY: usize = 0x4b597e8;
const OPTION_KEY: &[u8] = b"FIELD_OF_VIEW\0";

static DEFAULT: AtomicU32 = AtomicU32::new(60.0f32.to_bits());
static CURRENT: AtomicU32 = AtomicU32::new(60.0f32.to_bits());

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
    // These callbacks are stateless. Their inline object consists of its vtable alone.
    unsafe { dest.write(source.read()) };
    dest
}

extern "system" fn no_target(_: usize) -> usize {
    0
}

extern "system" fn destroy_callback(_: usize, _: u8) {}

extern "system" fn get(_: usize) -> f32 {
    current()
}

unsafe extern "system" fn set(_: usize, value: *const f32) {
    // The native slider passes a pointer to its current float.
    let value = unsafe { value.read() };
    if PHOTO_FOV_RANGE.contains(&value) {
        CURRENT.store(value.to_bits(), Ordering::Relaxed);
    }
}

pub(crate) fn current() -> f32 {
    f32::from_bits(CURRENT.load(Ordering::Relaxed))
}

pub(crate) fn reset() {
    CURRENT.store(DEFAULT.load(Ordering::Relaxed), Ordering::Relaxed);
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

/// Call on the native UI thread after entering local VR Photo Mode. The caller
/// must provide the supported game image and its live Photo Mode editor.
pub(crate) unsafe fn start_session(base: usize, ui: usize, default: f32) {
    DEFAULT.store(default.to_bits(), Ordering::Relaxed);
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
    let lens = data + size_of::<Group>();
    if count == 2 && key_matches(lens, b"LENS\0") {
        let options = unsafe { &(*(lens as *const Group)).options };
        if options.count == 1 && options.data != 0 {
            let option = unsafe { (options.data as *const usize).read() };
            if option != 0
                && memory::read::<8>(option as *const u8)
                    .is_ok_and(|word| usize::from_le_bytes(word) == base + FLOAT_VTABLE)
                && key_matches(option + 8, OPTION_KEY)
            {
                let refresh: Refresh = unsafe { std::mem::transmute(base + REFRESH_FLOAT) };
                unsafe { refresh(option) };
            }
        }
        return;
    }
    if count != 1 {
        return;
    }

    let allocate: Allocate = unsafe { std::mem::transmute(base + ALLOCATE) };
    let empty = (base + EMPTY_STRING) as *const c_char;
    let option = unsafe { allocate(0x100, empty, 0, empty) };
    if option == 0 {
        return;
    }
    let mut key = [0; 32];
    key[..OPTION_KEY.len()].copy_from_slice(OPTION_KEY);
    let mut getter = Callback::default();
    let mut setter = Callback::default();
    let mut enabled = Callback::default();
    getter.initialize(&GETTER as *const _ as usize, 0);
    setter.initialize(&SETTER as *const _ as usize, 0);
    let construct: ConstructFloat = unsafe { std::mem::transmute(base + CONSTRUCT_FLOAT) };
    unsafe {
        construct(
            option,
            &key,
            *PHOTO_FOV_RANGE.start(),
            *PHOTO_FOV_RANGE.end(),
            1.0,
            4,
            &mut getter,
            &mut setter,
            &mut enabled,
        );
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
    let append: AppendOption = unsafe { std::mem::transmute(base + APPEND_OPTION) };
    // The native list owns the float, including destruction at scene teardown.
    unsafe { append(ptr::addr_of_mut!((*group).options), &option) };
}
