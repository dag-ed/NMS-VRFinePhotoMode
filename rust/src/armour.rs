use std::{
    arch::naked_asm,
    ffi::OsString,
    io,
    os::windows::ffi::OsStringExt,
    path::Path,
    ptr::null_mut,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleFileNameW,
    GetModuleHandleA, GetModuleHandleExW,
};
use windows_sys::Win32::System::Memory::{PAGE_WRITECOPY, VirtualProtect};

use crate::{memory, pause};

const LOCAL_SLOT: usize = 0x4b1ec78 + 0x30;
const VR_QUERY: usize = 0x2debf0;
const CHEST_RETURN: usize = 0x154eb37;
const CHEST_NODE: usize = 0x4bb7fa8;
const BRANCH: [u8; 22] = [
    0x48, 0x8b, 0x0b, 0x48, 0x8b, 0x01, 0xff, 0x50, 0x30, 0x84, 0xc0, 0x74, 0x3c, 0x8b, 0x53, 0x38,
    0x4c, 0x8d, 0x05, 0x63, 0x94, 0x66,
];

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static CALLER: AtomicUsize = AtomicUsize::new(0);
static INSTALL: Mutex<()> = Mutex::new(());

#[unsafe(naked)]
unsafe extern "system" fn local_vr_query(_: *mut u8) -> bool {
    // Preserve the stock query and its arguments for all callers outside chest selection.
    naked_asm!(
        "mov rax, [rsp]",
        "cmp rax, qword ptr [rip + {caller}]",
        "je 2f",
        "jmp qword ptr [rip + {original}]",
        "2:",
        "xor eax, eax",
        "ret",
        caller = sym CALLER,
        original = sym ORIGINAL,
    );
}

/// The caller verifies the game build and holds the image for the life of play.
pub unsafe fn install(image: *mut u8) -> io::Result<bool> {
    let _guard = INSTALL
        .lock()
        .map_err(|_| io::Error::other("Chest installation lock failed"))?;
    let site = image.wrapping_add(CHEST_RETURN - 9);
    if memory::read::<22>(site)? != BRANCH
        || &memory::read::<8>(image.wrapping_add(CHEST_NODE))? != b"_Chest_\0"
    {
        return Err(io::Error::other(
            "Chest selector does not match the supported build",
        ));
    }
    let slot = image.wrapping_add(LOCAL_SLOT);
    let stock = image.wrapping_add(VR_QUERY) as usize;
    let replacement = local_vr_query as *const () as usize;
    let found = usize::from_le_bytes(memory::read(slot)?);
    if found == replacement {
        return Ok(false);
    }
    if found != stock {
        return Err(io::Error::other("Another module owns the local VR query"));
    }
    let mut pinned = null_mut();
    if unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
            replacement as *const u16,
            &mut pinned,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let mut previous = 0;
    let size = std::mem::size_of::<usize>();
    if unsafe { VirtualProtect(slot.cast(), size, PAGE_WRITECOPY, &mut previous) } == 0 {
        return Err(io::Error::last_os_error());
    }
    ORIGINAL.store(stock, Ordering::Release);
    CALLER.store(image.wrapping_add(CHEST_RETURN) as usize, Ordering::Release);
    // The verified local vtable entry is aligned, and the game only reads it.
    let slot_atomic = unsafe { AtomicUsize::from_ptr(slot.cast()) };
    let installed =
        slot_atomic.compare_exchange(stock, replacement, Ordering::AcqRel, Ordering::Acquire);
    let mut ignored = 0;
    if unsafe { VirtualProtect(slot.cast(), size, previous, &mut ignored) } == 0 {
        let error = io::Error::last_os_error();
        if installed.is_ok() {
            let _ = slot_atomic.compare_exchange(
                replacement,
                stock,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
        unsafe { VirtualProtect(slot.cast(), size, previous, &mut ignored) };
        return Err(error);
    }
    installed
        .map(|_| true)
        .map_err(|_| io::Error::other("The local VR query changed during installation"))
}

// Used by the existing offline comparison and compatible with its C++ entry point.
#[unsafe(no_mangle)]
extern "C" fn install_vr_chest_armour() -> i32 {
    let image = unsafe { GetModuleHandleA(c"NMS.exe".as_ptr().cast()) };
    if image.is_null() {
        return 1;
    }
    let mut name = [0u16; 32768];
    let length =
        unsafe { GetModuleFileNameW(image, name.as_mut_ptr(), name.len() as u32) } as usize;
    if length == 0 || length >= name.len() {
        return 1;
    }
    let path = OsString::from_wide(&name[..length]);
    if pause::verify_build(Path::new(&path)).is_err() {
        return 1;
    }
    i32::from(unsafe { install(image.cast()) }.is_err())
}
