#![cfg(all(windows, target_arch = "x86_64", target_env = "msvc"))]

mod pause;
mod xinput;

use std::ffi::{OsStr, c_void};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::ptr::null;

use windows_sys::Win32::Foundation::{CloseHandle, HINSTANCE, TRUE};
use windows_sys::Win32::System::Diagnostics::Debug::OutputDebugStringA;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows_sys::Win32::System::Threading::CreateThread;
use windows_sys::core::BOOL;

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

fn log_result(executable: &Path, result: &io::Result<bool>) -> io::Result<()> {
    let binaries = executable
        .parent()
        .ok_or_else(|| io::Error::other("Could not locate the game directory"))?;
    let folder = binaries.join("NMSVR_FinePhotoMode_Rust").join("logs");
    fs::create_dir_all(&folder)?;
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join("pause.log"))?;
    let pid = std::process::id();
    match result {
        Ok(true) => writeln!(log, "PID {pid}: Native photo pause enabled"),
        Ok(false) => writeln!(log, "PID {pid}: Native photo pause already enabled"),
        Err(error) => writeln!(log, "PID {pid}: Native photo pause unavailable: {error}"),
    }
}

unsafe extern "system" fn initialize(_: *mut c_void) -> u32 {
    let Ok(executable) = std::env::current_exe() else {
        return 0;
    };
    if !is_game(&executable) || !vr_requested(std::env::args_os().skip(1)) {
        return 0;
    }
    let result = pause::verify_build(&executable).and_then(|()| {
        // The executable hash was checked above. A null name selects this process's image.
        let image = unsafe { GetModuleHandleW(null()) };
        if image.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: The validated executable is mapped for the lifetime of this process.
        unsafe { pause::install(image.cast()) }
    });
    if log_result(&executable, &result).is_err() {
        // SAFETY: The debug message is a static NUL-terminated string.
        unsafe {
            OutputDebugStringA(
                c"NMSVR Photo Rust: could not write the pause log."
                    .as_ptr()
                    .cast(),
            )
        };
    }
    0
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllMain(_: HINSTANCE, reason: u32, _: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        // Windows waits until DLL entry points return before starting the worker.
        // The proxy is an import of NMS.exe and stays mapped until process exit.
        let thread = unsafe {
            CreateThread(
                null(),
                0,
                Some(initialize),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        if !thread.is_null() {
            unsafe { CloseHandle(thread) };
        }
    }
    TRUE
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
