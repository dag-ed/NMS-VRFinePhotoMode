use std::ptr::null_mut;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{ERROR_DEVICE_NOT_CONNECTED, FARPROC};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::UI::Input::XboxController::{
    XINPUT_CAPABILITIES, XINPUT_STATE, XINPUT_VIBRATION,
};
use windows_sys::core::GUID;

fn system_export(name: &std::ffi::CStr) -> FARPROC {
    static SYSTEM_XINPUT: OnceLock<usize> = OnceLock::new();
    let library = *SYSTEM_XINPUT.get_or_init(|| {
        let mut directory = [0u16; 260];
        let length = unsafe { GetSystemDirectoryW(directory.as_mut_ptr(), directory.len() as u32) };
        if length == 0 || length as usize >= directory.len() {
            return 0;
        }
        let mut path = directory[..length as usize].to_vec();
        path.extend("\\xinput9_1_0.dll\0".encode_utf16());
        // An absolute path distinguishes this from the proxy already loaded by the game.
        unsafe { LoadLibraryExW(path.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) as usize }
    });
    if library == 0 {
        return None;
    }
    // SAFETY: The system module stays loaded and name has a NUL terminator.
    unsafe { GetProcAddress(library as _, name.as_ptr().cast()) }
}

macro_rules! forward_xinput {
    ($name:ident($($argument:ident: $ty:ty),+)) => {
        #[unsafe(no_mangle)]
        unsafe extern "system" fn $name($($argument: $ty),+) -> u32 {
            type XInputFunction = unsafe extern "system" fn($($ty),+) -> u32;
            static FUNCTION: OnceLock<Option<XInputFunction>> = OnceLock::new();
            let target = FUNCTION.get_or_init(|| {
                let name = std::ffi::CStr::from_bytes_with_nul(concat!(stringify!($name), "\0").as_bytes())
                    .expect("XInput export name is a Rust identifier");
                // SAFETY: The signature matches the corresponding XInput function in the Windows SDK.
                system_export(name).map(|address| unsafe {
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, XInputFunction>(address)
                })
            });
            match target {
                Some(function) => unsafe { function($($argument),+) },
                None => ERROR_DEVICE_NOT_CONNECTED,
            }
        }
    };
}

forward_xinput!(
    XInputGetCapabilities(user: u32, flags: u32, capabilities: *mut XINPUT_CAPABILITIES)
);
forward_xinput!(XInputGetDSoundAudioDeviceGuids(user: u32, render: *mut GUID, capture: *mut GUID));
forward_xinput!(XInputGetState(user: u32, state: *mut XINPUT_STATE));
forward_xinput!(XInputSetState(user: u32, vibration: *const XINPUT_VIBRATION));
