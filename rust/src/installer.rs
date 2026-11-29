use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{self, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    },
};

use crate::{assets::game_assets, pause, settings::Settings};

pub(crate) const PACKAGE: &str = "NMSVR_FinePhotoMode_Rust";
const PROXY: &str = "xinput9_1_0.dll";
const RECEIPT: &str = "installed.json";
const JOURNAL: &str = "setup-pending";
const CONFIG: &str = "vr_photo/photo_settings.json";
const DIMENSIONS: &str = "dll-photo-size.txt";
const READY: &str = "ready";
const COMMITTED: &str = "committed";
const OWNED: &str = "owned";
const ROLLED_BACK: &str = "rolled-back";

#[derive(Serialize, Deserialize)]
struct Receipt {
    proxy: String,
    renderer: BTreeMap<PathBuf, String>,
}

pub fn install(folder: &Path) -> io::Result<()> {
    let package = folder.canonicalize()?;
    let binaries = package
        .parent()
        .ok_or_else(|| io::Error::other("Missing Binaries directory"))?;
    if package
        .file_name()
        .is_none_or(|name| !name.eq_ignore_ascii_case(PACKAGE))
        || binaries
            .file_name()
            .is_none_or(|name| !name.eq_ignore_ascii_case("Binaries"))
    {
        return Err(io::Error::other(
            "Extract the complete package into the game's Binaries directory",
        ));
    }
    if game_running()? {
        return Err(io::Error::other("Close No Man's Sky before running setup"));
    }
    let executable = binaries.join("NMS.exe");
    pause::verify_build(&executable)?;
    let game = binaries
        .parent()
        .ok_or_else(|| io::Error::other("Missing game directory"))?;
    let data = game.join("GAMEDATA");
    let mods = data.join("MODS");
    let proxy = binaries.join(PROXY);
    let renderer = mods.join(PACKAGE);
    let receipt_path = package.join(RECEIPT);
    let assets = package.join("vr_photo/assets");
    let dimensions = package.join(DIMENSIONS);
    let targets = [&renderer, &assets, &dimensions, &proxy, &receipt_path];
    let _exclusive = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0)
        .open(package.join("setup.lock"))?;
    let journal = package.join(JOURNAL);
    Transaction {
        journal: &journal,
        targets: &targets,
    }
    .recover()?;

    let receipt = match fs::read(&receipt_path) {
        Ok(bytes) => Some(serde_json::from_slice::<Receipt>(&bytes).map_err(io::Error::other)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    if mods.join("NMSVR_FinePhotoMode_DLL").exists()
        || mods.join("NMSVR_PhotoStockEffects_186686").exists()
    {
        return Err(io::Error::other(
            "Remove the active renderer from the previous photo mod before installing",
        ));
    }
    if proxy.exists()
        && receipt
            .as_ref()
            .is_none_or(|receipt| hash_file(&proxy).ok().as_ref() != Some(&receipt.proxy))
    {
        return Err(io::Error::other(
            "Binaries/xinput9_1_0.dll belongs to another installation",
        ));
    }
    if renderer.exists()
        && receipt.as_ref().is_none_or(|receipt| {
            renderer_inventory(&renderer).ok().as_ref() != Some(&receipt.renderer)
        })
    {
        return Err(io::Error::other(
            "Existing Rust renderer files do not match the setup receipt",
        ));
    }
    if receipt.is_none() && (assets.exists() || dimensions.exists()) {
        return Err(io::Error::other(
            "Previous setup data has no matching installation receipt",
        ));
    }

    let settings = Settings::load(&package.join(CONFIG), &executable, None)?;
    let generated = game_assets(&data.join("PCBANKS"), settings.size)?;
    let dll = fs::read(package.join("photo-proxy.dll"))?;
    if !dll.starts_with(b"MZ") {
        return Err(io::Error::other("Invalid packaged Windows DLL"));
    }
    fs::create_dir_all(&mods)?;
    fs::create_dir(&journal)?;
    let transaction = Transaction {
        journal: &journal,
        targets: &targets,
    };
    let result = (|| {
        transaction.mark(OWNED)?;
        fs::create_dir(transaction.staged(0))?;
        fs::create_dir(transaction.staged(1))?;
        let mut received = Receipt {
            proxy: sha256(&dll),
            renderer: BTreeMap::new(),
        };
        for asset in generated {
            if let Ok(name) = asset.path.strip_prefix("vr_photo/assets") {
                fs::write(transaction.staged(1).join(name), asset.content)?;
            } else {
                let destination = transaction.staged(0).join(&asset.path);
                fs::create_dir_all(destination.parent().unwrap())?;
                received.renderer.insert(asset.path, sha256(&asset.content));
                fs::write(destination, asset.content)?;
            }
        }
        let size = format!("{}x{}", settings.size.width(), settings.size.height());
        fs::write(transaction.staged(2), format!("{size}\n"))?;
        fs::write(transaction.staged(3), dll)?;
        fs::write(
            transaction.staged(4),
            serde_json::to_vec_pretty(&received).map_err(io::Error::other)?,
        )?;
        transaction.commit()?;
        println!(
            "Prepared {size} ({:?}). Start the game in SteamVR.",
            settings.source
        );
        Ok(())
    })();
    let recovered = transaction.recover();
    match (result, recovered) {
        (Err(error), Err(recovery)) => Err(io::Error::other(format!(
            "{error}; setup recovery also failed: {recovery}"
        ))),
        (Err(error), _) | (_, Err(error)) => Err(error),
        (Ok(()), Ok(())) => Ok(()),
    }
}

fn game_running() -> io::Result<bool> {
    struct Snapshot(windows_sys::Win32::Foundation::HANDLE);
    impl Drop for Snapshot {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let snapshot = Snapshot(snapshot);
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut current = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while current != 0 {
        let end = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
        if name.eq_ignore_ascii_case("NMS.exe") {
            return Ok(true);
        }
        current = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(18) {
        Ok(false)
    } else {
        Err(error)
    }
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn hash_file(path: &Path) -> io::Result<String> {
    Ok(sha256(&fs::read(path)?))
}

fn renderer_inventory(root: &Path) -> io::Result<BTreeMap<PathBuf, String>> {
    fn visit(root: &Path, folder: &Path, result: &mut BTreeMap<PathBuf, String>) -> io::Result<()> {
        for entry in folder.read_dir()? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                visit(root, &entry.path(), result)?;
            } else if kind.is_file() {
                let path = entry.path();
                result.insert(
                    path.strip_prefix(root).unwrap().to_owned(),
                    hash_file(&path)?,
                );
            } else {
                return Err(io::Error::other(
                    "Unexpected link or special file in renderer",
                ));
            }
        }
        Ok(())
    }
    if fs::symlink_metadata(root)?.file_type().is_symlink() {
        return Err(io::Error::other("The renderer is a link"));
    }
    let mut result = BTreeMap::new();
    visit(root, root, &mut result)?;
    Ok(result)
}

struct Transaction<'a> {
    journal: &'a Path,
    targets: &'a [&'a PathBuf],
}

impl Transaction<'_> {
    fn staged(&self, item: usize) -> PathBuf {
        self.journal.join(format!("new-{item}"))
    }
    fn backup(&self, item: usize) -> PathBuf {
        self.journal.join(format!("backup-{item}"))
    }

    fn mark(&self, name: &str) -> io::Result<()> {
        let mut file = fs::File::create_new(self.journal.join(name))?;
        file.write_all(b"NMSVR Rust setup\n")?;
        file.sync_all()
    }

    fn swap(&self, item: usize) -> io::Result<()> {
        let target = self.targets[item];
        if target.try_exists()? {
            fs::rename(target, self.backup(item))?;
        }
        fs::rename(self.staged(item), target)
    }

    fn commit(&self) -> io::Result<()> {
        self.mark(READY)?;
        for item in 0..self.targets.len() {
            self.swap(item)?;
        }
        self.mark(COMMITTED)
    }

    fn recover(&self) -> io::Result<()> {
        if !self.journal.try_exists()? {
            return Ok(());
        }
        let parent = self.journal.parent().unwrap().canonicalize()?;
        let resolved = self.journal.canonicalize()?;
        if resolved != parent.join(JOURNAL)
            || fs::symlink_metadata(self.journal)?.file_type().is_symlink()
        {
            return Err(io::Error::other("Unexpected setup journal location"));
        }
        if !self.journal.join(OWNED).is_file() {
            return fs::remove_dir(self.journal);
        }
        if self.journal.join(READY).is_file()
            && !self.journal.join(COMMITTED).is_file()
            && !self.journal.join(ROLLED_BACK).is_file()
        {
            for (item, target) in self.targets.iter().enumerate().rev() {
                let new = self.staged(item);
                let backup = self.backup(item);
                if !new.try_exists()? && target.try_exists()? {
                    fs::rename(target, &new)?;
                }
                if backup.try_exists()? {
                    fs::rename(&backup, target)?;
                }
            }
            self.mark(ROLLED_BACK)?;
        }
        // Keep the journal markers until all other entries are gone so another retry
        // can distinguish completed installs from installations that need rollback.
        for entry in self.journal.read_dir()? {
            let entry = entry?;
            if [READY, COMMITTED, OWNED, ROLLED_BACK]
                .iter()
                .any(|name| entry.file_name() == *name)
            {
                continue;
            }
            if !(0..self.targets.len())
                .any(|item| entry.path() == self.staged(item) || entry.path() == self.backup(item))
            {
                return Err(io::Error::other("Unexpected file in the setup journal"));
            }
            if entry.file_type()?.is_dir() {
                fs::remove_dir_all(entry.path())?;
            } else {
                fs::remove_file(entry.path())?;
            }
        }
        for marker in [READY, COMMITTED, ROLLED_BACK, OWNED] {
            let path = self.journal.join(marker);
            if path.try_exists()? {
                fs::remove_file(path)?;
            }
        }
        fs::remove_dir(self.journal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_update_restores_old_files_and_removes_new_files() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!("nmsvr-rust-setup-{}", std::process::id()));
        fs::create_dir(&root)?;
        let journal = root.join(JOURNAL);
        fs::create_dir(&journal)?;
        let (old, new) = (root.join("old"), root.join("new"));
        let transaction = Transaction {
            journal: &journal,
            targets: &[&old, &new],
        };
        transaction.mark(OWNED)?;
        fs::write(&old, b"original")?;
        fs::write(transaction.staged(0), b"replacement")?;
        fs::write(transaction.staged(1), b"added")?;
        transaction.mark(READY)?;
        transaction.swap(0)?;
        transaction.swap(1)?;
        transaction.recover()?;
        assert_eq!(fs::read(&old)?, b"original");
        assert!(!new.exists());
        assert!(!journal.exists());
        fs::remove_file(old)?;
        fs::remove_dir(root)
    }
}
