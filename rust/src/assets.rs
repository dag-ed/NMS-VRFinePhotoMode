mod archive;
mod icons;
mod pipeline;
mod shader;

use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::{
    photo_preview::preview_size,
    settings::{BASE_THUMBNAIL_RESOURCE, PHOTO_RESOURCE, PREVIEW_RESOURCE, Size},
};

pub(crate) const STOCK_PIPELINE: &str = "PIPELINES/PIPELINEDEFERREDVR.BIN";
pub(crate) const PHOTO_TEMPLATE: &str = "PIPELINES/NMSVR_PHOTO_TEMPLATE.BIN";
const DESKTOP_PIPELINE: &str = "PIPELINES/PIPELINEDEFERRED.BIN";
const DESKTOP_HASH: &str = "35afdb959f21c21c47e10c833ce8e5457a3b0b8b8a58ca73ecc140845fdd7e4e";
const STOCK_UI: &str = "SHADERS/UI.SHADER.BIN";
const SHADER_DIR: &str = "SHADERS/CODE/BIN/PC";
const STOCK: [(&str, &str); 5] = [
    (
        STOCK_PIPELINE,
        "34096094c4a1343d36725a014c51513b430562dc7b5e720973d7514730b5306d",
    ),
    (
        STOCK_UI,
        "9f7b4dcc81364332754c6cafcd1b7d455a512935f395b0a214fae8a9a0bcc8ba",
    ),
    (
        "SHADERS/CODE/BIN/PC/UI_VERT_SCREENEFFECT_VR_0.SPV",
        "5111457c063dd643790483d22c8332a575c14ecadefd242fc10ceed28671283f",
    ),
    (
        "SHADERS/CODE/BIN/PC/UI_FRAG_SCREENEFFECT_VR_0.SPV",
        "ba92e1fe56e04c4e126e1f635801bfd62a5af04e9b8de667a4337323400d059c",
    ),
    (
        "SHADERS/CODE/BIN/PC/UI_COMP_SCREENEFFECT_VR_0.SPV",
        "5ad38a8beb509ee1699419518ef5c4f9f255149f9850ced0a7577de38cdc0157",
    ),
];

pub struct Asset {
    pub path: PathBuf,
    pub content: Vec<u8>,
}

pub fn renderer_assets(source: &Path, size: Size) -> io::Result<Vec<Asset>> {
    build_renderer(size, |path| fs::read(source.join(path)))
}

pub(crate) fn sized_photo(stock: &[u8], size: Size) -> io::Result<Vec<u8>> {
    pipeline::sized(stock, size, false, 1.0)
}

pub(crate) fn sized_preview(template: &[u8], photo: Size) -> io::Result<Vec<u8>> {
    let size = preview_size(photo);
    let scale = size.height() as f32 / photo.height() as f32;
    pipeline::sized(template, size, false, scale)
}

pub fn game_assets(banks: &Path, size: Size) -> io::Result<Vec<Asset>> {
    let mut pipelines = archive::Archive::open(&banks.join("NMSARC.pipelines.pak"))?;
    let mut shaders = archive::Archive::open(&banks.join("NMSARC.Shaders.pak"))?;
    let mut assets = build_renderer(size, |path| {
        let bank = if matches!(path, STOCK_PIPELINE | DESKTOP_PIPELINE) {
            &mut pipelines
        } else {
            &mut shaders
        };
        bank.read(path)
    })?;
    assets.extend(game_art_assets(banks)?);
    Ok(assets)
}

pub(crate) fn game_art_assets(banks: &Path) -> io::Result<Vec<Asset>> {
    let mut assets = Vec::new();
    let mut textures = archive::Archive::open(&banks.join("NMSARC.TexUI.pak"))?;
    let mut fonts = archive::Archive::open(&banks.join("NMSARC.fonts.pak"))?;
    assets.push(Asset {
        path: "vr_photo/assets/portals.png".into(),
        content: icons::atlas(|glyph| {
            textures.read(&format!(
                "textures/ui/frontend/icons/update3/portalsymbol.{glyph:x}.dds"
            ))
        })?,
    });
    for font in ["gamefont.ttf", "japanesefont.ttf", "koreanfont.ttf"] {
        assets.push(Asset {
            path: Path::new("vr_photo/assets").join(font),
            content: fonts.read(&format!("fonts/game/{font}"))?,
        });
    }
    Ok(assets)
}

pub(crate) fn verify_stock_renderer(banks: &Path) -> io::Result<()> {
    let mut pipelines = archive::Archive::open(&banks.join("NMSARC.pipelines.pak"))?;
    let mut shaders = archive::Archive::open(&banks.join("NMSARC.Shaders.pak"))?;
    for (path, expected) in STOCK.into_iter().chain([(DESKTOP_PIPELINE, DESKTOP_HASH)]) {
        let bank = if matches!(path, STOCK_PIPELINE | DESKTOP_PIPELINE) {
            &mut pipelines
        } else {
            &mut shaders
        };
        verify_stock_asset(path, expected, &bank.read(path)?)?;
    }
    Ok(())
}

fn verify_stock_asset(path: &str, expected: &str, bytes: &[u8]) -> io::Result<()> {
    if format!("{:x}", Sha256::digest(bytes)) != expected {
        return Err(invalid(format!("Unexpected stock asset: {path}")));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn test_pipeline_archive(source: &Path, destination: &Path) -> io::Result<u64> {
    let mut original = archive::Archive::open(source)?;
    let manifest = format!("{STOCK_PIPELINE}\r\n{DESKTOP_PIPELINE}");
    let stock = original.read(STOCK_PIPELINE)?;
    let desktop = original.read(DESKTOP_PIPELINE)?;
    let entries = [manifest.as_bytes(), &stock, &desktop];
    let data_offset = 48 + 32 * entries.len() as u64;
    let mut pack = Vec::new();
    pack.extend_from_slice(b"HGPAK\0\0\0");
    for value in [2, entries.len() as u64, 0, 0, data_offset] {
        pack.extend_from_slice(&value.to_le_bytes());
    }
    let mut offset = data_offset;
    for entry in entries {
        pack.extend_from_slice(&[0; 16]);
        pack.extend_from_slice(&offset.to_le_bytes());
        pack.extend_from_slice(&(entry.len() as u64).to_le_bytes());
        offset += entry.len() as u64;
    }
    for entry in entries {
        pack.extend_from_slice(entry);
    }
    fs::write(destination, pack)?;
    Ok(data_offset + manifest.len() as u64)
}

fn build_renderer(
    size: Size,
    mut read: impl FnMut(&str) -> io::Result<Vec<u8>>,
) -> io::Result<Vec<Asset>> {
    let mut assets = Vec::new();
    let mut add = |path: &str, content| {
        assets.push(Asset {
            path: path.into(),
            content,
        })
    };
    for (path, expected) in STOCK {
        let bytes = read(path)?;
        verify_stock_asset(path, expected, &bytes)?;
        match path {
            STOCK_PIPELINE => {
                let stock = pipeline::stock_photo(&bytes)?;
                let desktop = read(DESKTOP_PIPELINE)?;
                verify_stock_asset(DESKTOP_PIPELINE, DESKTOP_HASH, &desktop)?;
                let template = pipeline::optical_template(&stock, &desktop)?;
                add(PHOTO_RESOURCE, sized_photo(&template, size)?);
                add(PREVIEW_RESOURCE, sized_preview(&template, size)?);
                add(PHOTO_TEMPLATE, template);
                add(
                    BASE_THUMBNAIL_RESOURCE,
                    pipeline::sized(&stock, Size::BASE_THUMBNAIL, true, 1.0)?,
                );
                add(path, stock);
            }
            STOCK_UI => add(path, shader::alternate_context(&bytes)?),
            _ => {
                let file = path.strip_prefix(SHADER_DIR).unwrap_or(path);
                let photo = path.replace("SCREENEFFECT_VR", "NMSPHOTO_VR");
                if file.contains("VERT") {
                    add(&photo, bytes);
                    continue;
                }
                let fragment = file.contains("FRAG");
                add(path, shader::reference_combine(&bytes, fragment)?);
                add(&photo, shader::photo_combine(&bytes, fragment)?);
            }
        }
    }
    Ok(assets)
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn replace_once(bytes: &[u8], old: &[u8], new: &[u8]) -> io::Result<Vec<u8>> {
    let mut matches = bytes
        .windows(old.len())
        .enumerate()
        .filter(|(_, part)| *part == old);
    let (index, _) = matches
        .next()
        .ok_or_else(|| invalid("Missing expected binary pattern"))?;
    if matches.next().is_some() {
        return Err(invalid("Ambiguous binary pattern"));
    }
    Ok([&bytes[..index], new, &bytes[index + old.len()..]].concat())
}
