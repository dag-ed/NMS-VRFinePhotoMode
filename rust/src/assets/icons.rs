use super::invalid;
use image::{ColorType, ImageEncoder, codecs::png::PngEncoder};
use std::io;

const SIDE: usize = 256;
const GLYPHS: usize = 16;

pub fn atlas(mut read: impl FnMut(usize) -> io::Result<Vec<u8>>) -> io::Result<Vec<u8>> {
    let width = SIDE * GLYPHS;
    let mut mask = vec![0; width * SIDE];
    for glyph in 0..GLYPHS {
        let dds = read(glyph)?;
        let surface = dds
            .get(148..148 + SIDE * SIDE)
            .ok_or_else(|| invalid("Truncated portal glyph DDS"))?;
        let word = |offset| u32::from_le_bytes(dds[offset..offset + 4].try_into().unwrap());
        if &dds[..4] != b"DDS "
            || word(4) != 124
            || &dds[84..88] != b"DX10"
            || word(12) != SIDE as u32
            || word(16) != SIDE as u32
            || !matches!(word(128), 98 | 99)
            || word(132) != 3
            || word(140) != 1
        {
            return Err(invalid("Unexpected portal glyph DDS layout"));
        }
        let mut rgba = [0; 64];
        for (block, encoded) in surface.as_chunks::<16>().0.iter().enumerate() {
            let x = block % (SIDE / 4) * 4 + glyph * SIDE;
            let y = block / (SIDE / 4) * 4;
            bcdec_rs::bc7(encoded, &mut rgba, 16);
            for row in 0..4 {
                for column in 0..4 {
                    mask[(y + row) * width + x + column] = rgba[(row * 4 + column) * 4 + 3];
                }
            }
        }
    }
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(&mask, width as u32, SIDE as u32, ColorType::L8.into())
        .map_err(io::Error::other)?;
    Ok(png)
}
