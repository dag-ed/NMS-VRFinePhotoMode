//! The native hook offsets and shipped pipeline layout target this Windows build.
use std::{fs::File, io, path::Path, ptr::null};

use sha2::{Digest, Sha256};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

pub(crate) mod edition_186923;

const BUILD_186923: [u8; 32] = [
    0x96, 0x6b, 0xad, 0x4d, 0x8a, 0x66, 0x5d, 0xd6, 0x5a, 0x59, 0x3c, 0x5e, 0x55, 0xf0, 0xa8, 0xe8,
    0xb5, 0x02, 0x9f, 0xfa, 0xae, 0x17, 0x6f, 0x01, 0x6c, 0x4b, 0x28, 0x3a, 0x46, 0x63, 0x00, 0x75,
];

pub(crate) fn verify(path: &Path) -> io::Result<()> {
    verify_contents(&mut File::open(path)?)
}

pub(crate) fn verify_contents(input: &mut impl io::Read) -> io::Result<()> {
    let mut hash = Sha256::new();
    io::copy(input, &mut hash)?;
    if hash.finalize()[..] != BUILD_186923 {
        return Err(io::Error::other("Unsupported No Man's Sky executable"));
    }
    Ok(())
}

pub(crate) struct VerifiedGame(usize);

impl VerifiedGame {
    pub(crate) fn current() -> io::Result<Self> {
        verify(&std::env::current_exe()?)?;
        // A null name obtains the process image. It stays mapped until exit.
        let image = unsafe { GetModuleHandleW(null()) };
        if image.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(image as usize))
    }

    pub(crate) fn base(&self) -> usize {
        self.0
    }
}
