#![cfg(all(windows, target_arch = "x86_64", target_env = "msvc"))]

mod armour;
mod caller;
mod hooks;
mod memory;
mod openvr_frame;
mod openvr_input;
mod optics;
mod pause;
mod photo_capture;
mod photo_lens;
mod photo_ui;
mod settings_ui;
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
use std::ptr::null;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{CloseHandle, HINSTANCE, TRUE};
use windows_sys::Win32::System::Diagnostics::Debug::OutputDebugStringA;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows_sys::Win32::System::Threading::CreateThread;
use windows_sys::core::BOOL;

static RESIZE_ERROR: OnceLock<io::Error> = OnceLock::new();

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
    if !is_game(&executable) || !vr_requested(std::env::args_os().skip(1)) {
        return 0;
    }
    if let Some(error) = RESIZE_ERROR.get() {
        debug_error("photo resolution update unavailable", error);
    }
    let result = pause::verify_build(&executable).and_then(|()| {
        // The executable hash was checked above. A null name selects this process's image.
        let image = unsafe { GetModuleHandleW(null()) };
        if image.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: The validated executable is mapped for the lifetime of this process.
        let pause = unsafe { pause::install(image.cast()) };
        if let Some(binaries) = executable.parent() {
            let package = binaries.join(installer::PACKAGE);
            let file = package.join(installer::CONFIG);
            let chest_armour = settings::PhotoConfig::read(&file)
                .map_or(true, |config| config.enable_vr_chest_armour);
            if chest_armour && let Err(error) = unsafe { armour::install(image.cast()) } {
                debug_error("chest armour unavailable", &error);
            }
            if file.is_file() {
                let controls = installer::preparation_pending(&package).and_then(|pending| {
                    if pending {
                        return Err(io::Error::other(
                            "The photo setup must finish before loading",
                        ));
                    }
                    unsafe { photo_ui::install(image as usize, &executable, file.clone()) }
                });
                let runtime = controls.and_then(|()| {
                    let (settings, _) = photo_ui::game()
                        .and_then(|game| game.camera())
                        .ok_or_else(|| io::Error::other("Photo settings unavailable"))?;
                    if let Err(error) = unsafe {
                        settings_ui::install(image as usize, file, executable.clone(), settings)
                    } {
                        debug_error("VR photo settings menu unavailable", &error);
                    }
                    let data = binaries
                        .parent()
                        .ok_or_else(|| io::Error::other("Missing game directory"))?;
                    let art = package.join("vr_photo/assets");
                    unsafe {
                        photo_capture::install(
                            image as usize,
                            &art,
                            &data.join("GAMEDATA"),
                            settings.size,
                        )
                    }
                });
                if let Err(error) = runtime {
                    debug_error("capture initialization failed", &error);
                }
            }
        }
        pause
    });
    if let Err(error) = result {
        debug_error("native photo pause unavailable", &error);
    }
    0
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllMain(_: HINSTANCE, reason: u32, reserved: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        // The proxy is a static import. Complete file-only preparation before NMS
        // can discover its loose MOD files. Hook installation runs on the worker.
        if !reserved.is_null()
            && let Ok(executable) = std::env::current_exe()
            && is_game(&executable)
            && vr_requested(std::env::args_os().skip(1))
            && let Err(error) = installer::prepare_resolution(&executable)
        {
            let _ = RESIZE_ERROR.set(error);
        }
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
