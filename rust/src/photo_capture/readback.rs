//! Pixel processing during the native save callback. All image operations
//! use owned scratch memory rather than a Rust borrow of the game's image.
use std::io;

use crate::{address::Stamp, capture::Vignette, memory, settings::Size};

struct Buffer {
    data: usize,
    len: usize,
}

impl Buffer {
    fn address(&self, offset: usize, len: usize) -> io::Result<usize> {
        if offset <= self.len && len <= self.len - offset {
            // Construction checks the entire range for overflow.
            return Ok(self.data + offset);
        }
        Err(io::Error::other(
            "Photo buffer range exceeds the native allocation",
        ))
    }

    fn read(&self, offset: usize, output: &mut [u8]) -> io::Result<()> {
        memory::read_into(self.address(offset, output.len())?, output)
    }

    fn write(&mut self, offset: usize, bytes: &[u8]) -> io::Result<()> {
        // SAFETY: The callback owns this live, bounded allocation for this call.
        unsafe { memory::write(self.address(offset, bytes.len())?, bytes) }
    }
}

/// # Safety
/// The matching stock save callback must still own the RGBA16F readback and
/// its texture header. The caller must invoke this before native encoding.
pub(super) unsafe fn apply(
    texture: usize,
    data: usize,
    size: Size,
    vignette: u8,
    stamp: Option<&Stamp>,
) {
    if data == 0 || (stamp.is_none() && vignette == 0) || texture.checked_add(0x18).is_none() {
        return;
    }
    let Ok(fields) = memory::read::<0x18>(texture as *const u8) else {
        return;
    };
    if fields[1] != 10
        || fields[0x10..0x14] != size.width().to_le_bytes()
        || fields[0x14..0x18] != size.height().to_le_bytes()
    {
        return;
    }
    let len = size.width() as usize * size.height() as usize * 8;
    if data.checked_add(len).is_none() {
        return;
    }
    let mut image = Buffer { data, len };
    if vignette != 0 && apply_vignette(&mut image, size, vignette, stamp) {
        return;
    }
    if let Some(stamp) = stamp {
        let _ = apply_stamp(&mut image, stamp);
    }
}

fn apply_stamp(image: &mut Buffer, stamp: &Stamp) -> io::Result<()> {
    // Check all overlay reads before the first write.
    let mut pixels = Vec::new();
    for (offset, length) in stamp.rows() {
        let start = pixels.len();
        pixels.resize(start + length, 0);
        image.read(offset, &mut pixels[start..])?;
    }
    let mut start = 0;
    for (y, (offset, length)) in stamp.rows().enumerate() {
        let row = &mut pixels[start..start + length];
        stamp.blend_row(y as u32, row);
        image.write(offset, row)?;
        start += length;
    }
    Ok(())
}

fn apply_vignette(image: &mut Buffer, size: Size, percent: u8, stamp: Option<&Stamp>) -> bool {
    const SCRATCH_MAX: usize = 1024 * 1024;
    let width = size.width() as usize;
    let height = size.height() as usize;
    let stride = width * 8;
    // Check the alpha marker written by the clean photo shader.
    let alpha = (height / 2 * width + width / 2) * 8 + 6;
    let mut marker = [0; 2];
    if image.read(alpha, &mut marker).is_err()
        || !matches!(u16::from_le_bytes(marker), 0x3400 | 0x3800)
    {
        return false;
    }
    let strip_rows = height.min((SCRATCH_MAX / stride).max(1));
    let strip_bytes = strip_rows * stride;
    let mut scratch = Vec::new();
    if scratch.try_reserve_exact(strip_bytes).is_err() {
        return false;
    }
    scratch.resize(strip_bytes, 0);
    let vignette = Vignette::new(size, percent);
    let mut overlay_rows = stamp
        .into_iter()
        .flat_map(Stamp::rows)
        .enumerate()
        .peekable();
    for start in (0..image.len).step_by(strip_bytes) {
        let end = (start + strip_bytes).min(image.len);
        let pixels = &mut scratch[..end - start];
        if image.read(start, pixels).is_err() {
            return start != 0;
        }
        vignette.apply_rows(start / stride, pixels);
        if let Some(stamp) = stamp {
            while overlay_rows
                .peek()
                .is_some_and(|&(_, (offset, _))| offset < end)
            {
                let (y, (offset, length)) = overlay_rows.next().unwrap();
                stamp.blend_row(
                    y as u32,
                    &mut pixels[offset - start..offset - start + length],
                );
            }
        }
        if image.write(start, pixels).is_err() {
            // A partial write may already contain the stamp. Avoid stamping twice.
            return true;
        }
    }
    true
}
