use std::fs::File;
use std::io;
use std::path::Path;
use std::ptr;

use sha2::{Digest, Sha256};
use windows_sys::Win32::System::Diagnostics::Debug::{FlushInstructionCache, ReadProcessMemory};
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_WRITECOPY, VirtualProtect};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const BUILD_186923: [u8; 32] = [
    0x96, 0x6b, 0xad, 0x4d, 0x8a, 0x66, 0x5d, 0xd6, 0x5a, 0x59, 0x3c, 0x5e, 0x55, 0xf0, 0xa8, 0xe8,
    0xb5, 0x02, 0x9f, 0xfa, 0xae, 0x17, 0x6f, 0x01, 0x6c, 0x4b, 0x28, 0x3a, 0x46, 0x63, 0x00, 0x75,
];
const DECISION: usize = 0x98D904;
const DECISION_SIZE: usize = 0xC8;
const STOCK_DIGEST: [u8; 32] = [
    0xa0, 0x99, 0x20, 0x82, 0x78, 0x6d, 0x19, 0x87, 0xcc, 0x65, 0x6c, 0xa4, 0xe8, 0xdc, 0x07, 0x16,
    0xdd, 0x61, 0x38, 0xc3, 0x19, 0x6a, 0x01, 0xda, 0x93, 0x19, 0x9b, 0xe9, 0x2e, 0x30, 0x71, 0x2a,
];
const VR_SKIP_DISTANCE: usize = 0x98D999 - DECISION;
const STOCK_DISTANCE: u8 = 0x32;

pub(crate) fn verify_build(path: &Path) -> io::Result<()> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hash)?;
    if hash.finalize()[..] != BUILD_186923 {
        return Err(io::Error::other("Unsupported No Man's Sky executable"));
    }
    Ok(())
}

fn read_decision(image: *mut u8) -> io::Result<[u8; DECISION_SIZE]> {
    let mut decision = [0u8; DECISION_SIZE];
    let mut read = 0;
    // SAFETY: The output buffer covers the full read. Windows checks the source pages.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            image.wrapping_add(DECISION).cast(),
            decision.as_mut_ptr().cast(),
            decision.len(),
            &mut read,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    if read != decision.len() {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "Incomplete photo pause decision",
        ));
    }
    Ok(decision)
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

/// The caller must verify the executable and keep its mapped image alive through this call.
pub(crate) unsafe fn install(image: *mut u8) -> io::Result<bool> {
    if !needs_change(read_decision(image)?, STOCK_DIGEST)? {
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
        verify_build(Path::new(&executable)).unwrap();
        let path: Vec<u16> = executable.encode_wide().chain(Some(0)).collect();
        // Map the PE into the test process without running the game or resolving imports.
        let image = TestImage(unsafe {
            LoadLibraryExW(path.as_ptr(), null_mut(), DONT_RESOLVE_DLL_REFERENCES)
        });
        assert!(!image.0.is_null(), "{}", io::Error::last_os_error());
        let mapped = image.0.cast();
        let mut expected = read_decision(mapped).unwrap();
        assert_eq!(expected[VR_SKIP_DISTANCE], STOCK_DISTANCE);
        assert!(unsafe { install(mapped) }.unwrap());
        assert!(!unsafe { install(mapped) }.unwrap());
        expected[VR_SKIP_DISTANCE] = 0;
        let actual = read_decision(mapped).unwrap();
        assert_eq!(actual, expected);
        std::fs::write(output, actual).unwrap();
    }
}
