use std::io;

use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

pub fn read<const N: usize>(address: *const u8) -> io::Result<[u8; N]> {
    let mut buffer = [0; N];
    read_into(address as usize, &mut buffer)?;
    Ok(buffer)
}

pub fn read_into(address: usize, buffer: &mut [u8]) -> io::Result<()> {
    let mut read = 0;
    // Windows validates the input pages before copying into this buffer.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const _,
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            &mut read,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    if read != buffer.len() {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "Incomplete read of game memory",
        ));
    }
    Ok(())
}

/// The caller must own the write window for the verified game buffer.
pub unsafe fn write(address: usize, buffer: &[u8]) -> io::Result<()> {
    let mut written = 0;
    let ok = unsafe {
        WriteProcessMemory(
            GetCurrentProcess(),
            address as *mut _,
            buffer.as_ptr().cast(),
            buffer.len(),
            &mut written,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    if written != buffer.len() {
        return Err(io::Error::new(
            io::ErrorKind::WriteZero,
            "Incomplete write of game memory",
        ));
    }
    Ok(())
}
