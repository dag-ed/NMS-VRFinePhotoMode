use std::io;
use std::ptr;

use sha2::{Digest, Sha256};
use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_WRITECOPY, VirtualProtect};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const DECISION: usize = 0x990F04;
const DECISION_SIZE: usize = 0xC8;
const STOCK_DIGEST: [u8; 32] = [
    0x40, 0x17, 0xcb, 0xba, 0xf3, 0xcb, 0xf5, 0xac, 0x32, 0x22, 0xef, 0x28, 0x8f, 0x35, 0x5b, 0xdd,
    0x58, 0x33, 0x44, 0xbd, 0x19, 0xfc, 0x6a, 0xda, 0x3c, 0xd5, 0x9a, 0x29, 0x83, 0x24, 0x18, 0x30,
];
const VR_SKIP_DISTANCE: usize = 0x990F99 - DECISION;
const STOCK_DISTANCE: u8 = 0x32;

fn read_decision(image: *mut u8) -> io::Result<[u8; DECISION_SIZE]> {
    crate::memory::read(image.wrapping_add(DECISION))
}

fn needs_change(mut decision: [u8; DECISION_SIZE], expected: [u8; 32]) -> io::Result<bool> {
    let distance = decision[VR_SKIP_DISTANCE];
    decision[VR_SKIP_DISTANCE] = STOCK_DISTANCE;
    if !matches!(distance, 0 | STOCK_DISTANCE) || Sha256::digest(decision)[..] != expected {
        return Err(io::Error::other(
            "The mapped photo pause decision did not match",
        ));
    }
    Ok(distance == STOCK_DISTANCE)
}

/// When enabled, the caller must verify the executable and keep its mapped image alive.
pub(crate) unsafe fn install(image: *mut u8, enabled: bool) -> io::Result<bool> {
    if !enabled || !needs_change(read_decision(image)?, STOCK_DIGEST)? {
        return Ok(false);
    }

    let displacement = image.wrapping_add(DECISION + VR_SKIP_DISTANCE);
    let mut previous = 0;
    // SAFETY: The matching decision was read from the validated image at this address.
    if unsafe {
        VirtualProtect(
            displacement.cast(),
            1,
            PAGE_EXECUTE_WRITECOPY,
            &mut previous,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }

    // With no skip, VR falls through to the original desktop session checks.
    unsafe { ptr::write_volatile(displacement, 0) };
    let process = unsafe { GetCurrentProcess() };
    let mut ignored = 0;
    let applied = unsafe {
        FlushInstructionCache(process, displacement.cast(), 1) != 0
            && VirtualProtect(displacement.cast(), 1, previous, &mut ignored) != 0
    };
    if applied {
        return Ok(true);
    }

    let error = io::Error::last_os_error();
    // The page is still writable if either operation above failed.
    unsafe { ptr::write_volatile(displacement, STOCK_DISTANCE) };
    let flushed = unsafe { FlushInstructionCache(process, displacement.cast(), 1) };
    let restored = unsafe { VirtualProtect(displacement.cast(), 1, previous, &mut ignored) };
    if flushed == 0 || restored == 0 {
        return Err(io::Error::other(format!(
            "Could not roll back the photo pause decision: {error}"
        )));
    }
    Err(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows_sys::Win32::System::LibraryLoader::{DONT_RESOLVE_DLL_REFERENCES, LoadLibraryExW};

    #[test]
    fn disabled_pause_skips_the_native_decision() {
        // The disabled path works without mapping or reading the executable.
        assert!(!unsafe { install(null_mut(), false) }.unwrap());
    }

    #[test]
    fn validates_original_and_already_applied_decisions() {
        let mut decision = [1u8; DECISION_SIZE];
        decision[VR_SKIP_DISTANCE] = STOCK_DISTANCE;
        let expected = Sha256::digest(decision).into();
        assert!(needs_change(decision, expected).unwrap());
        decision[VR_SKIP_DISTANCE] = 0;
        assert!(!needs_change(decision, expected).unwrap());
        decision[VR_SKIP_DISTANCE] = 1;
        assert!(needs_change(decision, expected).is_err());
        decision[VR_SKIP_DISTANCE] = STOCK_DISTANCE;
        decision[0] ^= 1;
        assert!(needs_change(decision, expected).is_err());
    }

    #[test]
    #[ignore = "requires an installed, supported copy of the game"]
    fn exports_verified_game_decision_for_offline_comparison() {
        struct TestImage(HMODULE);
        impl Drop for TestImage {
            fn drop(&mut self) {
                unsafe { FreeLibrary(self.0) };
            }
        }

        let executable = std::env::var_os("NMSVR_TEST_EXE").expect("path to the installed game");
        let output = std::env::var_os("NMSVR_PAUSE_DECISION_OUT").expect("local output path");
        crate::game_build::verify(std::path::Path::new(&executable)).unwrap();
        let path: Vec<u16> = executable.encode_wide().chain(Some(0)).collect();
        // Map the PE into the test process without running the game or resolving imports.
        let image = TestImage(unsafe {
            LoadLibraryExW(path.as_ptr(), null_mut(), DONT_RESOLVE_DLL_REFERENCES)
        });
        assert!(!image.0.is_null(), "{}", io::Error::last_os_error());
        let mapped = image.0.cast();
        let mut expected = read_decision(mapped).unwrap();
        assert_eq!(expected[VR_SKIP_DISTANCE], STOCK_DISTANCE);
        assert!(!unsafe { install(mapped, false) }.unwrap());
        assert_eq!(read_decision(mapped).unwrap(), expected);
        assert!(unsafe { install(mapped, true) }.unwrap());
        assert!(!unsafe { install(mapped, true) }.unwrap());
        expected[VR_SKIP_DISTANCE] = 0;
        let actual = read_decision(mapped).unwrap();
        assert_eq!(actual, expected);
        std::fs::write(output, actual).unwrap();
    }
}
