use std::{fs, io, path::Path};

use ab_glyph::{Font, FontArc, OutlinedGlyph, ScaleFont, point};
use half::f16;
use image::{GrayImage, Luma, imageops};

use crate::settings::Size;

pub struct AddressArt {
    size: Size,
    icons: [GrayImage; 16],
    latin: FontArc,
    japanese: FontArc,
    korean: FontArc,
}

impl AddressArt {
    pub fn load(folder: &Path, size: Size) -> io::Result<Self> {
        let atlas = image::open(folder.join("portals.png"))
            .map_err(io::Error::other)?
            .into_luma8();
        if atlas.dimensions() != (4096, 256) {
            return Err(io::Error::other("Unexpected portal glyph atlas dimensions"));
        }
        let font = |name: &str| {
            FontArc::try_from_vec(fs::read(folder.join(name))?).map_err(io::Error::other)
        };
        let cell = scaled(size, 32.0);
        let icons = std::array::from_fn(|index| {
            let icon = imageops::crop_imm(&atlas, index as u32 * 256, 0, 256, 256).to_image();
            imageops::resize(&icon, cell, cell, imageops::FilterType::Lanczos3)
        });
        Ok(Self {
            size,
            icons,
            latin: font("gamefont.ttf")?,
            japanese: font("japanesefont.ttf")?,
            korean: font("koreanfont.ttf")?,
        })
    }

    pub(crate) fn resized(&self, size: Size) -> Self {
        let cell = scaled(size, 32.0);
        Self {
            size,
            icons: self
                .icons
                .each_ref()
                .map(|icon| imageops::resize(icon, cell, cell, imageops::FilterType::Lanczos3)),
            latin: self.latin.clone(),
            japanese: self.japanese.clone(),
            korean: self.korean.clone(),
        }
    }

    pub fn stamp(&self, pixels: &mut [u8], size: Size, glyphs: &str, label: &str) -> bool {
        if size != self.size || pixels.len() != size.width() as usize * size.height() as usize * 8 {
            return false;
        }
        let Some(stamp) = self.prepare_stamp(glyphs, label) else {
            return false;
        };
        for (y, (offset, length)) in stamp.rows().enumerate() {
            stamp.blend_row(y as u32, &mut pixels[offset..offset + length]);
        }
        true
    }

    pub(crate) fn prepare_stamp(&self, glyphs: &str, label: &str) -> Option<Stamp> {
        if glyphs.len() != 12
            || !glyphs.bytes().all(|byte| byte.is_ascii_hexdigit())
            || label.is_empty()
            || label.len() > 128
        {
            return None;
        }
        let size = self.size;
        let cell = self.icons[0].width();
        let margin = scaled(size, 11.0);
        let font = if label
            .chars()
            .any(|c| ('\u{ac00}'..='\u{d7af}').contains(&c))
        {
            &self.korean
        } else if label.chars().any(|c| c >= '\u{3000}') {
            &self.japanese
        } else {
            &self.latin
        };
        let font = font.as_scaled(font.pt_to_px_scale(scaled(size, 19.0) as f32 * 0.75)?);
        let mut x = 0.0;
        let mut previous = None;
        let mut outlines = Vec::new();
        for character in label.chars() {
            let id = font.glyph_id(character);
            if let Some(previous) = previous {
                x += font.kern(previous, id);
            }
            if let Some(outline) =
                font.outline_glyph(id.with_scale_and_position(font.scale(), point(x, 0.0)))
            {
                outlines.push(outline);
            }
            x += font.h_advance(id);
            previous = Some(id);
        }
        let (left, top, right, bottom) = text_bounds(&outlines, x);
        let width = size
            .width()
            .checked_sub(2 * margin)?
            .min((cell * 12).max((right - left) as u32) + 2);
        let height = cell + (bottom - top) as u32 + 3;
        if width < cell * 12 || height + margin > size.height() {
            return None;
        }

        let mut mask = GrayImage::new(width, height);
        for (index, glyph) in glyphs.chars().enumerate() {
            let icon = &self.icons[glyph.to_digit(16)? as usize];
            for (x, y, pixel) in icon.enumerate_pixels() {
                let x = x + 1 + index as u32 * cell;
                if x < width {
                    mask.put_pixel(x, y + 1, *pixel);
                }
            }
        }
        for outline in outlines {
            let bounds = outline.px_bounds();
            outline.draw(|x, y, coverage| {
                let x = x as i32 + bounds.min.x as i32 - left + 1;
                let y = y as i32 + bounds.min.y as i32 - top + cell as i32 + 2;
                if let Some(pixel) = mask.get_pixel_mut_checked(x as u32, y as u32) {
                    *pixel = Luma([pixel[0].max((coverage * 225.0).round() as u8)]);
                }
            });
        }
        Some(Stamp {
            mask,
            size,
            left: margin,
            top: size.height() - margin - height,
        })
    }
}

fn scaled(size: Size, pixels: f64) -> u32 {
    let scale = (f64::from(size.width()) / 1920.0).min(f64::from(size.height()) / 1080.0);
    (pixels * scale).max(1.0).round_ties_even() as u32
}

fn text_bounds(outlines: &[OutlinedGlyph], advance: f32) -> (i32, i32, i32, i32) {
    let (mut left, mut top, mut right, mut bottom) = (0, 0, advance.ceil() as i32, i32::MIN);
    for outline in outlines {
        let bounds = outline.px_bounds();
        left = left.min(bounds.min.x as i32);
        top = top.min(bounds.min.y as i32);
        right = right.max(bounds.max.x as i32);
        bottom = bottom.max(bounds.max.y as i32);
    }
    (left, top, right, bottom.max(top))
}

pub(crate) struct Stamp {
    mask: GrayImage,
    size: Size,
    left: u32,
    top: u32,
}

impl Stamp {
    pub(crate) fn rows(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        let stride = self.size.width() as usize * 8;
        let start = self.top as usize * stride + self.left as usize * 8;
        let length = self.mask.width() as usize * 8;
        (0..self.mask.height() as usize).map(move |y| (start + y * stride, length))
    }

    pub(crate) fn blend_row(&self, y: u32, pixels: &mut [u8]) {
        let mask = &self.mask;
        for (x, pixel) in (0..mask.width()).zip(pixels.as_chunks_mut::<8>().0) {
            let alpha = mask.get_pixel(x, y);
            let mut outer = 0;
            for dy in y.saturating_sub(1)..=(y + 1).min(mask.height() - 1) {
                for dx in x.saturating_sub(1)..=(x + 1).min(mask.width() - 1) {
                    outer = outer.max(mask.get_pixel(dx, dy)[0]);
                }
            }
            if outer == 0 {
                continue;
            }
            let alpha = f64::from(alpha[0]) / 255.0;
            let retain = (1.0 - alpha) * (1.0 - 0.55 * (f64::from(outer) / 255.0 - alpha));
            for channel in pixel[..6].as_chunks_mut::<2>().0 {
                let value = f16::from_le_bytes(*channel);
                *channel = f16::from_f64(value.to_f64() * retain + alpha).to_le_bytes();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_white_and_dark_outline_without_changing_game_alpha() {
        let size = Size::new(5, 5).unwrap();
        let mut pixels = f16::from_f32(0.5).to_le_bytes().repeat(5 * 5 * 4);
        let mut mask = GrayImage::new(3, 3);
        mask.put_pixel(1, 1, Luma([255]));
        let stamp = Stamp {
            mask,
            size,
            left: 1,
            top: 1,
        };
        for (y, (offset, length)) in stamp.rows().enumerate() {
            stamp.blend_row(y as u32, &mut pixels[offset..offset + length]);
        }
        let sample = |x: usize, y: usize| {
            let off = (y * 5 + x) * 8;
            let values: Vec<_> = pixels[off..off + 8]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&data| f16::from_le_bytes(data))
                .collect();
            assert_eq!(values[3], f16::from_f32(0.5));
            values[0]
        };
        assert_eq!(sample(0, 0), f16::from_f32(0.5));
        assert_eq!(sample(2, 2), f16::ONE);
        assert_eq!(sample(1, 1), f16::from_f64(0.225));
    }

    #[test]
    #[ignore = "requires the locally extracted fonts and textures"]
    fn stamps_a_japanese_galaxy_name_using_generated_assets() {
        let path = std::env::var_os("NMSVR_TEST_GLYPH_DIR").unwrap();
        let size = Size::new(1920, 1080).unwrap();
        let art = AddressArt::load(Path::new(&path), size).unwrap();
        let thin = crate::photo_preview::preview_size(Size::new(48, 8192).unwrap());
        assert!(
            art.resized(thin)
                .prepare_stamp("0123456789AB", "ユークリッド銀河")
                .is_some()
        );
        let mut pixels = f16::from_f32(0.5).to_le_bytes().repeat(1920 * 1080 * 4);
        assert!(art.stamp(&mut pixels, size, "0123456789AB", "ユークリッド銀河"));
        let first_half = 1920 * 540 * 8;
        assert!(
            pixels[..first_half]
                .as_chunks::<2>()
                .0
                .iter()
                .all(|&pixel| pixel == f16::from_f32(0.5).to_le_bytes())
        );
        assert!(
            pixels[first_half..]
                .as_chunks::<2>()
                .0
                .iter()
                .any(|&pixel| pixel != f16::from_f32(0.5).to_le_bytes())
        );
    }
}
