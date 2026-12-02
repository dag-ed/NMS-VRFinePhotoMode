use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek},
    os::windows::fs::OpenOptionsExt,
    path::Path,
    time::SystemTime,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{BUILD_187408, image};
use crate::{
    assets::{game_assets, verify_stock_renderer},
    settings::Size,
};

const FILE: &str = "build-compatibility.json";
const SCHEMA: u32 = 2;
const MAX_IMAGE: u64 = 256 * 1024 * 1024;
pub(super) const REFERENCE_LAYOUT: [u8; 32] = [
    0xb4, 0x21, 0x08, 0x71, 0x43, 0xf2, 0xbe, 0x22, 0x0c, 0xbd, 0x87, 0x36, 0xa6, 0x7b, 0xdf, 0x64,
    0xa0, 0x05, 0xe3, 0x15, 0xee, 0xed, 0xc0, 0x46, 0xe4, 0x4c, 0xe9, 0x5c, 0x1e, 0xc5, 0xf2, 0x2e,
];

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Ready,
    Analyze,
    Rejected,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Report {
    schema: u32,
    game_sha256: [u8; 32],
    reference_layout_sha256: [u8; 32],
    banks: [Bank; 4],
    stock_renderer_current: Option<bool>,
    outcome: Outcome,
}

#[derive(Deserialize, Serialize)]
enum Outcome {
    Compatible,
    Unsupported(String),
}

#[derive(Eq, PartialEq, Deserialize, Serialize)]
struct Bank {
    length: u64,
    modified: SystemTime,
}

fn banks(executable: &Path) -> io::Result<std::path::PathBuf> {
    Ok(executable
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| io::Error::other("Missing game directory"))?
        .join("GAMEDATA/PCBANKS"))
}

fn bank_snapshot(executable: &Path) -> io::Result<[Bank; 4]> {
    let root = banks(executable)?;
    let stat = |name| -> io::Result<Bank> {
        let file = fs::metadata(root.join(name))?;
        Ok(Bank {
            length: file.len(),
            modified: file.modified()?,
        })
    };
    Ok([
        stat("NMSARC.pipelines.pak")?,
        stat("NMSARC.Shaders.pak")?,
        stat("NMSARC.TexUI.pak")?,
        stat("NMSARC.fonts.pak")?,
    ])
}

pub(super) fn digest(input: &mut impl Read) -> io::Result<[u8; 32]> {
    let mut hash = Sha256::new();
    io::copy(input, &mut hash)?;
    Ok(hash.finalize().into())
}

fn matches_layout(file: &mut File, expected_hash: [u8; 32]) -> io::Result<bool> {
    file.rewind()?;
    let mut bytes = Vec::new();
    file.take(MAX_IMAGE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_IMAGE || Sha256::digest(&bytes)[..] != expected_hash {
        return Ok(false);
    }
    Ok(image::fingerprint(bytes).is_ok_and(|value| value == REFERENCE_LAYOUT))
}

impl Report {
    fn read(package: &Path) -> Option<Self> {
        let mut bytes = Vec::new();
        File::open(package.join(FILE))
            .ok()?
            .take(8193)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() <= 8192)
            .then(|| serde_json::from_slice(&bytes).ok())
            .flatten()
    }

    fn applies_to(&self, sha: [u8; 32]) -> bool {
        self.schema == SCHEMA
            && self.game_sha256 == sha
            && self.reference_layout_sha256 == REFERENCE_LAYOUT
    }

    fn publish(&self, package: &Path) -> io::Result<()> {
        // A single verifier holds the analysis lock across publication.
        let pending = package.join(format!("build-compatibility-{}.tmp", std::process::id()));
        let mut file = File::create_new(&pending)?;
        let written = serde_json::to_writer_pretty(&mut file, self)
            .map_err(io::Error::other)
            .and_then(|()| file.sync_all());
        drop(file);
        let result = written.and_then(|()| fs::rename(&pending, package.join(FILE)));
        if result.is_err() {
            let _ = fs::remove_file(pending);
        }
        result
    }
}

pub(super) fn check_launch(executable: &Path, package: &Path) -> io::Result<Decision> {
    let mut file = File::open(executable)?;
    let sha = digest(&mut file)?;
    let known = sha == BUILD_187408;
    if known && verify_stock_renderer(&banks(executable)?).is_ok() {
        return Ok(Decision::Ready);
    }
    let Some(report) = Report::read(package).filter(|report| report.applies_to(sha)) else {
        return Ok(Decision::Analyze);
    };
    if !bank_snapshot(executable).is_ok_and(|current| current == report.banks) {
        return Ok(Decision::Analyze);
    }
    let previous = match &report.outcome {
        Outcome::Compatible => Some(true),
        Outcome::Unsupported(_) => report.stock_renderer_current,
    };
    if let Some(previous) = previous {
        // The exact-build stock inputs were already found invalid above.
        let current = !known && verify_stock_renderer(&banks(executable)?).is_ok();
        if current != previous {
            return Ok(Decision::Analyze);
        }
    }
    Ok(match report.outcome {
        // The local cache cannot grant a different game layout native access.
        Outcome::Compatible if matches_layout(&mut file, sha)? => Decision::Ready,
        Outcome::Compatible | Outcome::Unsupported(_) => Decision::Rejected,
    })
}

/// Both setup and the launch worker's child process call the same verifier.
/// Only setup is allowed to prepare installed assets and modules afterward.
pub(crate) fn analyze(executable: &Path, package: &Path, file: &mut File) -> io::Result<()> {
    let sha = digest(file)?;
    let known = sha == BUILD_187408;
    let root = banks(executable)?;
    let known_stock_error = known
        .then(|| verify_stock_renderer(&root))
        .and_then(Result::err);
    if known && known_stock_error.is_none() {
        return Ok(());
    }
    let _lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0)
        .open(package.join("build-compatibility.lock"))?;
    let sources = bank_snapshot(executable)?;
    let mut stock_renderer_current = None;
    let outcome = if let Some(error) = known_stock_error {
        stock_renderer_current = Some(false);
        Outcome::Unsupported(format!("The game's photo assets changed: {error}"))
    } else if !matches_layout(file, sha)? {
        Outcome::Unsupported(
            "The game's loaded code, data or relative addresses changed. Update VR Photo Mode."
                .into(),
        )
    } else {
        match game_assets(&root, Size::BASE_THUMBNAIL) {
            Ok(_) => {
                stock_renderer_current = Some(true);
                Outcome::Compatible
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::InvalidData | io::ErrorKind::NotFound
                ) =>
            {
                stock_renderer_current = Some(verify_stock_renderer(&root).is_ok());
                Outcome::Unsupported(format!("The game's photo assets changed: {error}"))
            }
            Err(error) => return Err(error),
        }
    };
    if bank_snapshot(executable)? != sources {
        return Err(io::Error::other(
            "The game assets changed during compatibility analysis",
        ));
    }
    let report = Report {
        schema: SCHEMA,
        game_sha256: sha,
        reference_layout_sha256: REFERENCE_LAYOUT,
        banks: sources,
        stock_renderer_current,
        outcome,
    };
    report.publish(package)?;
    match report.outcome {
        Outcome::Compatible => Ok(()),
        Outcome::Unsupported(reason) => Err(io::Error::new(io::ErrorKind::Unsupported, reason)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_is_bound_to_schema_game_and_known_layout() {
        let mut report = Report {
            schema: SCHEMA,
            game_sha256: [9; 32],
            reference_layout_sha256: REFERENCE_LAYOUT,
            banks: std::array::from_fn(|_| Bank {
                length: 0,
                modified: SystemTime::UNIX_EPOCH,
            }),
            stock_renderer_current: Some(true),
            outcome: Outcome::Compatible,
        };
        assert!(report.applies_to([9; 32]));
        assert!(!report.applies_to([8; 32]));
        report.reference_layout_sha256[0] ^= 1;
        assert!(!report.applies_to([9; 32]));
        report.reference_layout_sha256 = REFERENCE_LAYOUT;
        report.schema += 1;
        assert!(!report.applies_to([9; 32]));
    }
}
