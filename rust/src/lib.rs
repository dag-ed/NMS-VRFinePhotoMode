#![cfg(all(windows, target_arch = "x86_64", target_env = "msvc"))]
#![deny(unsafe_op_in_unsafe_fn)]

mod armour;
mod caller;
mod display;
mod display_geometry;
mod game_build;
mod hooks;
mod memory;
mod openvr_frame;
mod openvr_input;
mod optics;
mod pause;
mod photo_capture;
mod photo_lens;
mod photo_menu;
mod photo_preview;
mod photo_ui;
mod runtime;
mod settings_ui;
#[cfg(not(feature = "asi"))]
mod xinput;

pub mod address;
pub mod assets;
pub mod button;
pub mod capture;
pub mod installer;
pub mod render;
pub mod settings;

use std::ffi::{CString, OsStr, c_void};
use std::io;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use game_build::Decision;
use installer::LoadMethod;
use windows_sys::Win32::Foundation::CloseHandle;
#[cfg(not(feature = "asi"))]
use windows_sys::Win32::Foundation::{HINSTANCE, TRUE};
use windows_sys::Win32::System::Diagnostics::Debug::OutputDebugStringA;
#[cfg(not(feature = "asi"))]
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows_sys::Win32::System::Threading::CreateThread;
#[cfg(not(feature = "asi"))]
use windows_sys::core::BOOL;

static RESIZE_ERROR: OnceLock<io::Error> = OnceLock::new();
static LAUNCH: OnceLock<io::Result<Decision>> = OnceLock::new();

fn vr_requested(args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> bool {
    let mut args = args.into_iter().peekable();
    while let Some(argument) = args.next() {
        let argument = argument.as_ref();
        if argument.eq_ignore_ascii_case("-hmdenable=1")
            || (argument.eq_ignore_ascii_case("-hmdenable")
                && args.peek().is_some_and(|next| next.as_ref() == "1"))
        {
            return true;
        }
    }
    false
}

fn is_game(executable: &Path) -> bool {
    executable
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("NMS.exe"))
}

fn debug_error(context: &str, error: &io::Error) {
    if let Ok(message) = CString::new(format!("NMSVR Photo Rust: {context}: {error}\n")) {
        unsafe { OutputDebugStringA(message.as_ptr().cast()) };
    }
}

unsafe extern "system" fn initialize(_: *mut c_void) -> u32 {
    let Ok(executable) = std::env::current_exe() else {
        return 0;
    };
    if !is_game(&executable) {
        return 0;
    }
    if let Some(error) = RESIZE_ERROR.get() {
        debug_error("photo resolution update unavailable", error);
    }
    match LAUNCH.get() {
        Some(Ok(Decision::Ready)) if vr_requested(std::env::args_os().skip(1)) => {
            // The early startup check selected the supported native layout.
            match unsafe { game_build::VerifiedGame::mapped() } {
                Ok(game) => runtime::install(&game, &executable),
                Err(error) => debug_error("VR photo mod unavailable", &error),
            }
        }
        Some(Ok(Decision::Analyze)) => {
            if let Err(error) = start_build_analysis(&executable) {
                debug_error("VR photo compatibility check could not start", &error);
            }
        }
        Some(Ok(Decision::Rejected)) => debug_error(
            "VR photo mod unavailable",
            &io::Error::new(
                io::ErrorKind::Unsupported,
                "Install a compatible VR Photo Mode release",
            ),
        ),
        Some(Err(error)) => debug_error("VR photo initialization failed", error),
        _ => {}
    }
    0
}

fn prepare_early(executable: &Path) {
    LAUNCH.get_or_init(|| {
        installer::prepare_launch(
            executable,
            LoadMethod::BUILD,
            vr_requested(std::env::args_os().skip(1)),
        )
    });
}

fn start_build_analysis(executable: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    let binaries = executable
        .parent()
        .ok_or_else(|| io::Error::other("Missing Binaries directory"))?;
    let tool = binaries.join(installer::PACKAGE).join("SetupPhoto.exe");
    std::process::Command::new(tool)
        .arg("--check-build-background")
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    Ok(())
}

fn start_worker() {
    // SAFETY: The worker has a static entry point and needs no context pointer.
    let thread = unsafe { CreateThread(null(), 0, Some(initialize), null_mut(), 0, null_mut()) };
    if !thread.is_null() {
        unsafe { CloseHandle(thread) };
    }
}

#[cfg(not(feature = "asi"))]
#[unsafe(no_mangle)]
unsafe extern "system" fn DllMain(_: HINSTANCE, reason: u32, reserved: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        // The proxy is a static import. Complete file-only preparation before NMS
        // can discover its loose MOD files. Hook installation runs on the worker.
        if !reserved.is_null()
            && let Ok(executable) = std::env::current_exe()
            && is_game(&executable)
        {
            prepare_early(&executable);
        }
        // Windows waits until DLL entry points return before starting the worker.
        // The proxy is an import of NMS.exe and stays mapped until process exit.
        start_worker();
    }
    TRUE
}

#[cfg(feature = "asi")]
#[unsafe(no_mangle)]
pub extern "C" fn InitializeASI() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW,
    };

    let Ok(executable) = std::env::current_exe() else {
        return;
    };
    if !is_game(&executable) {
        return;
    }
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    // SAFETY: FROM_ADDRESS interprets the function pointer as an address inside
    // this module. Pin it before publishing any process-lifetime detours.
    let mut module = null_mut();
    if unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
            InitializeASI as *const u16,
            &mut module,
        )
    } == 0
    {
        debug_error("could not pin the ASI module", &io::Error::last_os_error());
        return;
    }
    // Ultimate ASI Loader invokes this synchronously during game startup.
    prepare_early(&executable);
    start_worker();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_both_steam_vr_flag_forms() {
        assert!(vr_requested(["-HMDEnaBle=1"]));
        assert!(vr_requested(["-other", "-hmdenable", "1"]));
        assert!(vr_requested(["-hmdenable", "-hmdenable=1"]));
    }

    #[test]
    fn ignores_desktop_missing_and_partial_flags() {
        for arguments in [
            &[][..],
            &["-hmdenable=0"],
            &["-hmdenable", "0", "1"],
            &["-hmdenable=10"],
            &["-hmdenable"],
            &["--hmdenable=1"],
        ] {
            assert!(!vr_requested(arguments), "{arguments:?}");
        }
    }

    #[test]
    fn limits_initialization_to_the_game_executable() {
        assert!(is_game(Path::new(r"C:\Steam Games\Binaries\nms.EXE")));
        assert!(!is_game(Path::new(r"C:\Steam Games\Binaries\NMS.exe.old")));
        assert!(!is_game(Path::new("Steam.exe")));
    }
}
