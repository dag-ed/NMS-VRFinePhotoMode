//! The native hook offsets and shipped pipeline layout target this Windows build.
use std::{fs::File, io, path::Path, ptr::null};

use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

pub(crate) mod compatibility;
pub(crate) mod edition_187408;
mod image;

pub(crate) use compatibility::{Decision, analyze};

const BUILD_187408: [u8; 32] = [
    0x6b, 0x65, 0x6b, 0x4f, 0x21, 0x3c, 0x0f, 0x31, 0x0e, 0x5a, 0x5b, 0x89, 0xf6, 0x84, 0x82, 0x99,
    0x13, 0xf2, 0x18, 0x12, 0xb6, 0x7c, 0xae, 0x8a, 0xa8, 0x46, 0xc4, 0x80, 0xd0, 0xf1, 0x25, 0x21,
];

pub(crate) fn verify(path: &Path) -> io::Result<()> {
    verify_contents(&mut File::open(path)?)
}

fn verify_contents(input: &mut impl io::Read) -> io::Result<()> {
    if compatibility::digest(input)? != BUILD_187408 {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Unsupported No Man's Sky executable",
        ));
    }
    Ok(())
}

pub(crate) fn check_launch(executable: &Path, package: &Path) -> io::Result<Decision> {
    compatibility::check_launch(executable, package)
}

pub(crate) struct VerifiedGame(usize);

impl VerifiedGame {
    /// Safety: the early startup path must have accepted the current executable.
    pub(crate) unsafe fn mapped() -> io::Result<Self> {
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
