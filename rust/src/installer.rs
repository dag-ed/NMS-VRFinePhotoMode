use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{self, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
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

use crate::{
    assets::{PHOTO_TEMPLATE, STOCK_PIPELINE, game_assets, sized_photo, sized_preview},
    game_build,
    settings::{PHOTO_RESOURCE, PREVIEW_RESOURCE, Settings, Size},
};

pub(crate) const PACKAGE: &str = "NMSVR_FinePhotoMode_Rust";
const PROXY: &str = "xinput9_1_0.dll";
const ASI_PLUGIN: &str = "scripts/NMSVR_FinePhotoMode.asi";
const RECEIPT: &str = "installed.json";
const JOURNAL: &str = "setup-pending";
const ASI_JOURNAL: &str = "asi-setup-pending";
const SUSPENDED_JOURNAL: &str = "inactive-setup-pending";
const ASI_SUSPENDED_JOURNAL: &str = "asi-inactive-setup-pending";
const RESIZE_JOURNAL: &str = "resize-pending";
const SUSPENDED_RENDERER: &str = "inactive-renderer";
pub(crate) const CONFIG: &str = "vr_photo/photo_settings.json";
pub(crate) const DIMENSIONS: &str = "dll-photo-size.txt";
const READY: &str = "ready";
const COMMITTED: &str = "committed";
const OWNED: &str = "owned";
const ROLLED_BACK: &str = "rolled-back";

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LoadMethod {
    #[default]
    Proxy,
    Asi,
}

impl LoadMethod {
    pub(crate) const BUILD: Self = if cfg!(feature = "asi") {
        Self::Asi
    } else {
        Self::Proxy
    };

    fn is_proxy(&self) -> bool {
        *self == Self::Proxy
    }

    fn module_path(self, binaries: &Path) -> PathBuf {
        binaries.join(match self {
            Self::Proxy => PROXY,
            Self::Asi => ASI_PLUGIN,
        })
    }

    fn journal(self, suspended: bool) -> &'static str {
        match (self, suspended) {
            (Self::Proxy, false) => JOURNAL,
            (Self::Proxy, true) => SUSPENDED_JOURNAL,
            (Self::Asi, false) => ASI_JOURNAL,
            (Self::Asi, true) => ASI_SUSPENDED_JOURNAL,
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Proxy => Self::Asi,
            Self::Asi => Self::Proxy,
        }
    }

    fn payload(self) -> (&'static str, &'static str) {
        match self {
            Self::Proxy => ("photo-proxy.dll", "photo-proxy.sha256"),
            Self::Asi => ("photo-plugin.asi", "photo-plugin.sha256"),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    #[serde(default, skip_serializing_if = "LoadMethod::is_proxy")]
    load_method: LoadMethod,
    proxy: String,
    renderer: BTreeMap<PathBuf, String>,
}

impl Receipt {
    fn for_load_method(package: &Path, load_method: LoadMethod) -> io::Result<Self> {
        let receipt: Self =
            serde_json::from_slice(&fs::read(package.join(RECEIPT))?).map_err(io::Error::other)?;
        if receipt.load_method != load_method {
            return Err(io::Error::other("Use the installed VR Photo Mode module"));
        }
        Ok(receipt)
    }

    fn owns_module(&self, path: &Path, load_method: LoadMethod) -> bool {
        self.load_method == load_method && hash_file(path).is_ok_and(|hash| hash == self.proxy)
    }
}

pub(crate) fn verify_load_method(package: &Path, load_method: LoadMethod) -> io::Result<()> {
    Receipt::for_load_method(package, load_method).map(|_| ())
}

fn checked_install_target(
    binaries: &Path,
    load_method: LoadMethod,
    receipt: Option<&Receipt>,
) -> io::Result<()> {
    let target = load_method.module_path(binaries);
    if target.try_exists()? && !receipt.is_some_and(|entry| entry.owns_module(&target, load_method))
    {
        return Err(io::Error::other(format!(
            "{} belongs to another installation",
            target.display()
        )));
    }
    let other = load_method.other();
    let other_path = other.module_path(binaries);
    if other_path.try_exists()?
        && (other == LoadMethod::Asi
            || receipt.is_some_and(|entry| entry.owns_module(&other_path, other)))
    {
        return Err(io::Error::other(format!(
            "Move the other VR Photo Mode module out of the game directory first: {}",
            other_path.display()
        )));
    }
    Ok(())
}

fn setup_lock(package: &Path) -> io::Result<fs::File> {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0)
        .open(package.join("setup.lock"))
}

fn exclusive_game_image(executable: &Path) -> io::Result<fs::File> {
    OpenOptions::new().read(true).share_mode(0).open(executable)
}

pub(crate) fn preparation_pending(package: &Path) -> io::Result<bool> {
    Ok(setup_pending(package)? || package.join(RESIZE_JOURNAL).try_exists()?)
}

fn setup_pending(package: &Path) -> io::Result<bool> {
    for name in [
        JOURNAL,
        ASI_JOURNAL,
        SUSPENDED_JOURNAL,
        ASI_SUSPENDED_JOURNAL,
    ] {
        if package.join(name).try_exists()? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Called before the game discovers loose MOD files. This never starts a
/// process or waits for the asynchronous compatibility analysis.
pub(crate) fn prepare_launch(
    executable: &Path,
    load_method: LoadMethod,
    vr: bool,
) -> io::Result<game_build::Decision> {
    let (binaries, game) = game_directories(executable)?;
    let package = binaries.join(PACKAGE);
    let renderer = game.join("GAMEDATA/MODS").join(PACKAGE);
    let _lock = setup_lock(&package)?;
    let decision = game_build::check_launch(executable, &package)?;
    let ready = decision == game_build::Decision::Ready;
    if setup_pending(&package)? {
        return Err(io::Error::other(
            "Finish the interrupted photo setup with the game closed",
        ));
    }
    recover_resize(&package, &renderer)?;
    let receipt = Receipt::for_load_method(&package, load_method)?;
    let suspended = package.join(SUSPENDED_RENDERER);
    let from = if ready { &suspended } else { &renderer };
    let to = if ready { &renderer } else { &suspended };
    if from.try_exists()? {
        if to.try_exists()?
            || !receipt.owns_module(&load_method.module_path(binaries), load_method)
            || renderer_inventory(from)? != receipt.renderer
        {
            return Err(io::Error::other(
                "Cannot switch photo assets: installation files differ from the receipt",
            ));
        }
        fs::rename(from, to)?;
    }
    if ready
        && vr
        && let Err(error) = prepare_resolution(executable, &package, &renderer, receipt)
    {
        let _ = crate::RESIZE_ERROR.set(error);
    }
    Ok(decision)
}

fn game_directories(executable: &Path) -> io::Result<(&Path, &Path)> {
    let binaries = executable
        .parent()
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("Binaries"))
        })
        .ok_or_else(|| io::Error::other("Missing Binaries directory"))?;
    let game = binaries
        .parent()
        .ok_or_else(|| io::Error::other("Missing game directory"))?;
    Ok((binaries, game))
}

/// The external setup process validates the specific installation in which
/// it resides. Its only write while the game is open is the compatibility report.
pub fn analyze_installed_build(package: &Path) -> io::Result<()> {
    let package = package.canonicalize()?;
    let binaries = package
        .parent()
        .ok_or_else(|| io::Error::other("Missing Binaries directory"))?;
    let executable = binaries.join("NMS.exe");
    let _ = game_directories(&executable)?;
    if package
        .file_name()
        .is_none_or(|name| !name.eq_ignore_ascii_case(PACKAGE))
    {
        return Err(io::Error::other(
            "Open SetupPhoto from the installed photo package",
        ));
    }
    let load_method = LoadMethod::BUILD;
    let receipt = Receipt::for_load_method(&package, load_method)?;
    if !receipt.owns_module(&load_method.module_path(binaries), load_method) {
        return Err(io::Error::other(
            "The installed photo module differs from the receipt",
        ));
    }
    game_build::analyze(&executable, &package, &mut fs::File::open(&executable)?)
}

fn recover_resize(package: &Path, renderer: &Path) -> io::Result<()> {
    Transaction {
        journal: &package.join(RESIZE_JOURNAL),
        targets: &[
            &renderer.join(PHOTO_RESOURCE),
            &package.join(DIMENSIONS),
            &package.join(RECEIPT),
            &renderer.join(PREVIEW_RESOURCE),
        ],
    }
    .recover()
}

fn prepare_resolution(
    executable: &Path,
    package: &Path,
    renderer: &Path,
    mut receipt: Receipt,
) -> io::Result<()> {
    let config = package.join(CONFIG);
    if !config.try_exists()? {
        return Ok(());
    }
    let photo_resource = renderer.join(PHOTO_RESOURCE);
    let preview_resource = renderer.join(PREVIEW_RESOURCE);
    let dimensions = package.join(DIMENSIONS);
    let receipt_path = package.join(RECEIPT);
    let journal = package.join(RESIZE_JOURNAL);
    let transaction = Transaction {
        journal: &journal,
        targets: &[
            &photo_resource,
            &dimensions,
            &receipt_path,
            &preview_resource,
        ],
    };
    let previous = Size::parse(&fs::read_to_string(&dimensions)?)?;
    let desired = Settings::load(&config, executable, None)?.size;
    if previous == desired {
        return Ok(());
    }
    let (binaries, _) = game_directories(executable)?;
    if !receipt.owns_module(
        &receipt.load_method.module_path(binaries),
        receipt.load_method,
    ) || renderer_inventory(renderer)? != receipt.renderer
    {
        return Err(io::Error::other(
            "Photo setup files do not match their installation receipt",
        ));
    }
    let template = match fs::read(renderer.join(PHOTO_TEMPLATE)) {
        Ok(template) => template,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::read(renderer.join(STOCK_PIPELINE))?
        }
        Err(error) => return Err(error),
    };
    let photo = sized_photo(&template, desired)?;
    receipt
        .renderer
        .insert(PHOTO_RESOURCE.into(), sha256(&photo));
    let preview = if receipt.renderer.contains_key(Path::new(PREVIEW_RESOURCE)) {
        let preview = sized_preview(&template, desired)?;
        receipt
            .renderer
            .insert(PREVIEW_RESOURCE.into(), sha256(&preview));
        Some(preview)
    } else {
        None
    };
    let transaction = if preview.is_some() {
        transaction
    } else {
        Transaction {
            targets: &transaction.targets[..3],
            ..transaction
        }
    };
    transaction.run(|transaction| {
        fs::write(transaction.staged(0), photo)?;
        write_size(&transaction.staged(1), desired)?;
        if let Some(preview) = preview {
            fs::write(transaction.staged(3), preview)?;
        }
        write_receipt(&transaction.staged(2), &receipt)
    })
}

fn write_size(path: &Path, size: Size) -> io::Result<()> {
    fs::write(path, format!("{}x{}\n", size.width(), size.height()))
}

fn write_receipt(path: &Path, receipt: &Receipt) -> io::Result<()> {
    fs::write(
        path,
        serde_json::to_vec_pretty(receipt).map_err(io::Error::other)?,
    )
}

pub fn install(folder: &Path) -> io::Result<()> {
    let load_method = LoadMethod::BUILD;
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
    let game = binaries
        .parent()
        .ok_or_else(|| io::Error::other("Missing game directory"))?;
    let data = game.join("GAMEDATA");
    let mods = data.join("MODS");
    let module = load_method.module_path(binaries);
    let active = mods.join(PACKAGE);
    let suspended = package.join(SUSPENDED_RENDERER);
    let receipt_path = package.join(RECEIPT);
    let assets = package.join("vr_photo/assets");
    let dimensions = package.join(DIMENSIONS);
    let _exclusive = setup_lock(&package)?;
    let mut game_image = exclusive_game_image(&executable)
        .map_err(|error| io::Error::other(format!("Cannot reserve NMS.exe for setup: {error}")))?;
    if game_running()? {
        return Err(io::Error::other("Close No Man's Sky before running setup"));
    }
    for inactive in [false, true] {
        if package
            .join(load_method.other().journal(inactive))
            .try_exists()?
        {
            return Err(io::Error::other(
                "Finish the interrupted setup with the same ZIP before switching versions",
            ));
        }
    }
    if active.try_exists()? && suspended.try_exists()? {
        return Err(io::Error::other(
            "Both active and suspended photo assets are present",
        ));
    }
    let active_pending = package.join(load_method.journal(false)).try_exists()?;
    let suspended_pending = package.join(load_method.journal(true)).try_exists()?;
    if active_pending && suspended_pending {
        return Err(io::Error::other("Two photo setup transactions are pending"));
    }
    let inactive = suspended_pending || (!active_pending && suspended.try_exists()?);
    let renderer = if inactive { &suspended } else { &active };
    let targets = [renderer, &assets, &dimensions, &module, &receipt_path];
    let journal = package.join(load_method.journal(inactive));
    let transaction = Transaction {
        journal: &journal,
        targets: &targets,
    };
    let dll = recover_and_read_module(
        &package,
        &transaction,
        || recover_resize(&package, &active),
        load_method,
    )?;
    // An incompatible update must not leave an interrupted setup half installed.
    game_build::analyze(&executable, &package, &mut game_image)?;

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
    checked_install_target(binaries, load_method, receipt.as_ref())?;
    if renderer.exists()
        && receipt.as_ref().is_none_or(|receipt| {
            renderer_inventory(renderer).ok().as_ref() != Some(&receipt.renderer)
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
    if game_running()? {
        return Err(io::Error::other("Close No Man's Sky before running setup"));
    }
    fs::create_dir_all(&mods)?;
    fs::create_dir_all(module.parent().unwrap())?;
    transaction.run(|transaction| {
        fs::create_dir(transaction.staged(0))?;
        fs::create_dir(transaction.staged(1))?;
        let mut received = Receipt {
            load_method,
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
        write_size(&transaction.staged(2), settings.size)?;
        fs::write(transaction.staged(3), dll)?;
        write_receipt(&transaction.staged(4), &received)
    })?;
    println!(
        "Prepared {}x{} ({:?}). Start the game in SteamVR.",
        settings.size.width(),
        settings.size.height(),
        settings.source,
    );
    Ok(())
}

fn recover_and_read_module(
    package: &Path,
    setup: &Transaction<'_>,
    recover_resize: impl FnOnce() -> io::Result<()>,
    load_method: LoadMethod,
) -> io::Result<Vec<u8>> {
    setup.recover()?;
    recover_resize()?;
    read_packaged_module(package, load_method)
}

fn read_packaged_module(package: &Path, load_method: LoadMethod) -> io::Result<Vec<u8>> {
    let (module_name, checksum_name) = load_method.payload();
    let checksum = fs::read_to_string(package.join(checksum_name)).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("Cannot read {checksum_name}. Extract the complete package: {error}"),
        )
    })?;
    let dll = fs::read(package.join(module_name))?;
    if !dll.starts_with(b"MZ") {
        return Err(io::Error::other("Invalid packaged Windows DLL"));
    }
    if !sha256(&dll).eq_ignore_ascii_case(checksum.trim()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{module_name} does not match {checksum_name}. Extract the complete package"),
        ));
    }
    Ok(dll)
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
            let metadata = fs::symlink_metadata(entry.path())?;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err(io::Error::other("Unexpected reparse point in renderer"));
            }
            let kind = metadata.file_type();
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
    if fs::symlink_metadata(root)?.file_attributes() & 0x400 != 0 {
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
    fn run(&self, stage: impl FnOnce(&Self) -> io::Result<()>) -> io::Result<()> {
        fs::create_dir(self.journal)?;
        let result = self
            .mark(OWNED)
            .and_then(|()| stage(self))
            .and_then(|()| self.commit());
        match (result, self.recover()) {
            (Err(error), Err(recovery)) => Err(io::Error::other(format!(
                "{error}; photo setup recovery also failed: {recovery}"
            ))),
            (Err(error), _) | (_, Err(error)) => Err(error),
            (Ok(()), Ok(())) => Ok(()),
        }
    }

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
        if resolved != parent.join(self.journal.file_name().unwrap())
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
    fn legacy_receipt_still_owns_the_xinput_proxy() {
        let receipt: Receipt = serde_json::from_str(r#"{"proxy":"abc","renderer":{}}"#).unwrap();
        assert_eq!(receipt.load_method, LoadMethod::Proxy);
        let encoded = serde_json::to_value(receipt).unwrap();
        assert!(encoded.get("load_method").is_none());
    }

    #[test]
    fn only_the_installed_module_can_start_the_runtime() -> io::Result<()> {
        let package =
            std::env::temp_dir().join(format!("nmsvr-load-method-{}", std::process::id()));
        fs::create_dir(&package)?;
        let receipt = package.join(RECEIPT);
        fs::write(&receipt, r#"{"proxy":"abc","renderer":{}}"#)?;
        assert!(verify_load_method(&package, LoadMethod::Proxy).is_ok());
        assert!(verify_load_method(&package, LoadMethod::Asi).is_err());
        fs::write(
            &receipt,
            r#"{"load_method":"asi","proxy":"abc","renderer":{}}"#,
        )?;
        assert!(verify_load_method(&package, LoadMethod::Asi).is_ok());
        assert!(verify_load_method(&package, LoadMethod::Proxy).is_err());
        fs::remove_file(receipt)?;
        assert!(verify_load_method(&package, LoadMethod::Asi).is_err());
        fs::remove_dir(package)
    }

    #[test]
    fn asi_setup_leaves_an_external_proxy_and_other_plugins_alone() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!("nmsvr-asi-assets-{}", std::process::id()));
        fs::create_dir_all(root.join("scripts"))?;
        let proxy = root.join(PROXY);
        let companion = root.join("scripts/OtherMod.asi");
        fs::write(&proxy, b"existing loader")?;
        fs::write(&companion, b"other plugin")?;
        let receipt = Receipt {
            load_method: LoadMethod::Proxy,
            proxy: sha256(b"our old proxy"),
            renderer: BTreeMap::new(),
        };
        checked_install_target(&root, LoadMethod::Asi, Some(&receipt))?;
        let asi_path = LoadMethod::Asi.module_path(&root);
        assert_eq!(asi_path, root.join("scripts/NMSVR_FinePhotoMode.asi"));
        fs::write(&asi_path, b"foreign file")?;
        assert!(checked_install_target(&root, LoadMethod::Asi, Some(&receipt)).is_err());
        fs::remove_file(&asi_path)?;
        fs::write(&proxy, b"our old proxy")?;
        assert!(checked_install_target(&root, LoadMethod::Asi, Some(&receipt)).is_err());
        fs::write(&proxy, b"existing loader")?;
        fs::write(&asi_path, b"our ASI")?;
        let receipt = Receipt {
            load_method: LoadMethod::Asi,
            proxy: sha256(b"our ASI"),
            renderer: BTreeMap::new(),
        };
        checked_install_target(&root, LoadMethod::Asi, Some(&receipt))?;
        assert!(checked_install_target(&root, LoadMethod::Proxy, Some(&receipt)).is_err());
        assert_eq!(fs::read(&proxy)?, b"existing loader");
        assert_eq!(fs::read(&companion)?, b"other plugin");
        fs::remove_file(asi_path)?;
        fs::remove_file(companion)?;
        fs::remove_file(proxy)?;
        fs::remove_dir(root.join("scripts"))?;
        fs::remove_dir(root)
    }

    #[test]
    fn requires_a_matching_packaged_proxy_checksum() -> io::Result<()> {
        let package = std::env::temp_dir().join(format!("nmsvr-proxy-{}", std::process::id()));
        fs::create_dir(&package)?;
        let (module_name, checksum_name) = LoadMethod::BUILD.payload();
        let dll = package.join(module_name);
        let checksum = package.join(checksum_name);
        let bytes = b"MZtest proxy payload";
        fs::write(&dll, bytes)?;
        let missing = read_packaged_module(&package, LoadMethod::BUILD);
        fs::write(&checksum, "not a checksum")?;
        let malformed = read_packaged_module(&package, LoadMethod::BUILD);
        fs::write(&checksum, format!("{}\n", sha256(bytes).to_uppercase()))?;
        let matching = read_packaged_module(&package, LoadMethod::BUILD);
        let corrupted_hash = format!("\u{feff}{}\0", sha256(bytes));
        fs::write(&checksum, corrupted_hash)?;
        let extraneous_characters = read_packaged_module(&package, LoadMethod::BUILD);
        fs::write(&checksum, sha256(bytes))?;
        fs::write(&dll, b"MZ")?;
        let truncated = read_packaged_module(&package, LoadMethod::BUILD);
        fs::remove_file(&checksum)?;
        fs::remove_file(&dll)?;
        fs::remove_dir(&package)?;

        assert_eq!(matching?, bytes);
        assert!(missing.is_err());
        assert!(malformed.is_err());
        assert!(extraneous_characters.is_err());
        assert!(truncated.is_err());
        Ok(())
    }

    #[test]
    fn broken_package_still_recovers_the_existing_proxy_and_receipt() -> io::Result<()> {
        let root =
            std::env::temp_dir().join(format!("nmsvr-broken-package-{}", std::process::id()));
        let binaries = root.join("Binaries");
        let package = binaries.join(PACKAGE);
        fs::create_dir_all(&package)?;
        let proxy = binaries.join(PROXY);
        let receipt = package.join(RECEIPT);
        fs::write(&proxy, b"existing proxy")?;
        fs::write(&receipt, b"existing receipt")?;
        fs::write(package.join("photo-proxy.dll"), b"MZ")?;
        fs::write(
            package.join("photo-proxy.sha256"),
            sha256(b"MZvalid package"),
        )?;
        let journal = package.join(JOURNAL);
        let setup = Transaction {
            journal: &journal,
            targets: &[&proxy, &receipt],
        };
        let resize = Transaction {
            journal: &package.join(RESIZE_JOURNAL),
            targets: &[],
        };
        let no_pending =
            recover_and_read_module(&package, &setup, || resize.recover(), LoadMethod::Proxy);
        assert_eq!(no_pending.unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read(&proxy)?, b"existing proxy");
        assert_eq!(fs::read(&receipt)?, b"existing receipt");

        fs::create_dir(&journal)?;
        setup.mark(OWNED)?;
        fs::write(setup.staged(0), b"replacement proxy")?;
        fs::write(setup.staged(1), b"replacement receipt")?;
        setup.mark(READY)?;
        fs::rename(&proxy, setup.backup(0))?;
        let result =
            recover_and_read_module(&package, &setup, || resize.recover(), LoadMethod::Proxy);
        let proxy = fs::read(&proxy);
        let receipt = fs::read(&receipt);
        let removed_journal = !journal.exists();
        fs::remove_dir_all(&root)?;

        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(proxy?, b"existing proxy");
        assert_eq!(receipt?, b"existing receipt");
        assert!(removed_journal);
        Ok(())
    }

    #[test]
    fn setup_restores_interrupted_install_before_rejecting_changed_game_assets() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!(
            "nmsvr-setup-incompatible-assets-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos(),
        ));
        fs::create_dir(&root)?;
        for inactive in [false, true] {
            let load_method = LoadMethod::BUILD;
            let game = root.join(if inactive { "inactive" } else { "active" });
            let binaries = game.join("Binaries");
            let package = binaries.join(PACKAGE);
            let mods = game.join("GAMEDATA/MODS");
            let banks = game.join("GAMEDATA/PCBANKS");
            let renderer = if inactive {
                package.join(SUSPENDED_RENDERER)
            } else {
                mods.join(PACKAGE)
            };
            let assets = package.join("vr_photo/assets");
            let dimensions = package.join(DIMENSIONS);
            let receipt = package.join(RECEIPT);
            let module = load_method.module_path(&binaries);
            let other_mod = mods.join("OtherMod");
            fs::create_dir_all(&renderer)?;
            fs::create_dir_all(&assets)?;
            fs::create_dir_all(&other_mod)?;
            fs::create_dir_all(&banks)?;
            fs::create_dir_all(module.parent().unwrap())?;
            fs::write(binaries.join("NMS.exe"), b"game image fixture")?;
            fs::write(banks.join("NMSARC.pipelines.pak"), b"original pipeline")?;
            fs::write(renderer.join("pipeline.bin"), b"original renderer")?;
            fs::write(assets.join("glyphs.bin"), b"original glyphs")?;
            fs::write(&dimensions, b"1920x1080")?;
            fs::write(package.join(CONFIG), b"saved settings")?;
            fs::write(&receipt, b"original receipt")?;
            fs::write(&module, b"original module")?;
            fs::write(other_mod.join("asset.bin"), b"unrelated mod")?;
            let (payload, checksum) = load_method.payload();
            fs::write(package.join(payload), b"MZreplacement module")?;
            fs::write(package.join(checksum), sha256(b"MZreplacement module"))?;
            let journal = package.join(load_method.journal(inactive));
            let transaction = Transaction {
                journal: &journal,
                targets: &[&renderer, &assets, &dimensions, &module, &receipt],
            };
            fs::create_dir(&journal)?;
            transaction.mark(OWNED)?;
            fs::create_dir(transaction.staged(0))?;
            fs::write(
                transaction.staged(0).join("pipeline.bin"),
                b"staged renderer",
            )?;
            fs::create_dir(transaction.staged(1))?;
            fs::write(transaction.staged(1).join("glyphs.bin"), b"staged glyphs")?;
            for index in 2..transaction.targets.len() {
                fs::write(transaction.staged(index), b"staged replacement")?;
            }
            transaction.mark(READY)?;
            for index in 0..transaction.targets.len() {
                transaction.swap(index)?;
            }
            // A Steam update left the stock archive unavailable.
            fs::remove_file(banks.join("NMSARC.pipelines.pak"))?;

            assert_eq!(
                install(&package).unwrap_err().kind(),
                io::ErrorKind::NotFound
            );
            assert_eq!(
                fs::read(renderer.join("pipeline.bin"))?,
                b"original renderer"
            );
            assert_eq!(fs::read(assets.join("glyphs.bin"))?, b"original glyphs");
            assert_eq!(fs::read(&dimensions)?, b"1920x1080");
            assert_eq!(fs::read(package.join(CONFIG))?, b"saved settings");
            assert_eq!(fs::read(&receipt)?, b"original receipt");
            assert_eq!(fs::read(&module)?, b"original module");
            assert_eq!(fs::read(other_mod.join("asset.bin"))?, b"unrelated mod");
            assert!(!journal.try_exists()?);
        }
        fs::remove_dir_all(root)
    }

    #[test]
    fn setup_launch_exclusion_prevents_a_new_process_until_release() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!("nmsvr-launch-gate-{}", std::process::id()));
        fs::create_dir(&root)?;
        let executable = root.join("test-copy.exe");
        fs::copy(std::env::current_exe()?, &executable)?;
        let lock = exclusive_game_image(&executable)?;
        let blocked = std::process::Command::new(&executable)
            .arg("--list")
            .output();
        drop(lock);
        let available = std::process::Command::new(&executable)
            .arg("--list")
            .output();
        fs::remove_file(&executable)?;
        fs::remove_dir(&root)?;
        assert!(blocked.is_err());
        assert!(available?.status.success());
        Ok(())
    }

    #[test]
    #[ignore = "requires copied game executables and stock banks"]
    fn launch_suspends_then_restores_assets_after_offline_analysis() -> io::Result<()> {
        use game_build::Decision;
        use std::io::{Read, Seek};

        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                if self.0.canonicalize().is_ok_and(|path| path == self.0) {
                    let _ = fs::remove_dir_all(&self.0);
                }
            }
        }
        let root = std::env::temp_dir()
            .canonicalize()?
            .join(format!("nmsvr-compatible-build-{}", std::process::id()));
        fs::create_dir(&root)?;
        let _cleanup = Fixture(root.clone());
        let binaries = root.join("Binaries");
        let game = binaries.join("NMS.exe");
        let package = binaries.join(PACKAGE);
        let active = root.join("GAMEDATA/MODS").join(PACKAGE);
        let inactive = package.join(SUSPENDED_RENDERER);
        let banks = root.join("GAMEDATA/PCBANKS");
        let stock_banks = PathBuf::from(std::env::var_os("NMSVR_TEST_STOCK_BANKS").unwrap());
        let changed_file = PathBuf::from(std::env::var_os("NMSVR_TEST_COMPATIBLE_EXE").unwrap());
        let baseline = PathBuf::from(std::env::var_os("NMSVR_TEST_EXE").unwrap());
        fs::create_dir_all(&banks)?;
        for name in ["Shaders", "TexUI", "fonts"] {
            let name = format!("NMSARC.{name}.pak");
            let source = stock_banks.join(&name);
            let target = banks.join(name);
            if fs::hard_link(&source, &target).is_err() {
                fs::copy(source, target)?;
            }
        }
        let pipeline_bank = banks.join("NMSARC.pipelines.pak");
        let stock_pipeline_offset = crate::assets::test_pipeline_archive(
            &stock_banks.join("NMSARC.pipelines.pak"),
            &pipeline_bank,
        )?;
        fs::create_dir_all(&active)?;
        let other = root.join("GAMEDATA/MODS/Independent");
        fs::create_dir(&other)?;
        fs::write(other.join("other.bin"), b"another MOD")?;
        fs::write(active.join("renderer.bin"), b"verified installation")?;
        fs::create_dir_all(package.join("vr_photo"))?;
        fs::write(package.join(CONFIG), b"saved settings")?;
        let load_method = LoadMethod::BUILD;
        let module = load_method.module_path(&binaries);
        fs::create_dir_all(module.parent().unwrap())?;
        fs::write(&module, b"verified module")?;
        if load_method == LoadMethod::Asi {
            fs::write(binaries.join(PROXY), b"independent ASI loader")?;
        }
        write_receipt(
            &package.join(RECEIPT),
            &Receipt {
                load_method,
                proxy: hash_file(&module)?,
                renderer: renderer_inventory(&active)?,
            },
        )?;

        fs::copy(&changed_file, &game)?;
        assert_eq!(
            prepare_launch(&game, load_method, false)?,
            Decision::Analyze
        );
        assert!(!active.exists());
        assert!(inactive.join("renderer.bin").is_file());
        analyze_installed_build(&package)?;
        assert!(!active.exists());
        assert_eq!(prepare_launch(&game, load_method, false)?, Decision::Ready);
        assert!(active.join("renderer.bin").is_file());
        assert!(!inactive.exists());

        let bank_backup = banks.join("pipeline-reference.pak");
        let original = fs::metadata(&pipeline_bank)?;
        let mut changed = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&pipeline_bank)?;
        let mut payload = [0u8; 1];
        changed.seek(io::SeekFrom::Start(stock_pipeline_offset))?;
        changed.read_exact(&mut payload)?;
        changed.seek(io::SeekFrom::Start(stock_pipeline_offset))?;
        changed.write_all(&[payload[0] ^ 1])?;
        changed.set_modified(original.modified()?)?;
        drop(changed);
        let write_payload = |byte: u8| -> io::Result<()> {
            let mut file = OpenOptions::new().write(true).open(&pipeline_bank)?;
            file.seek(io::SeekFrom::Start(stock_pipeline_offset))?;
            file.write_all(&[byte])?;
            file.set_modified(original.modified()?)
        };
        assert_eq!(fs::metadata(&pipeline_bank)?.len(), original.len());
        assert_eq!(
            fs::metadata(&pipeline_bank)?.modified()?,
            original.modified()?
        );
        assert!(
            crate::assets::verify_stock_renderer(&banks)
                .unwrap_err()
                .to_string()
                .contains("Unexpected stock asset")
        );
        assert_eq!(
            prepare_launch(&game, load_method, false)?,
            Decision::Analyze
        );
        assert!(!active.exists());
        assert_eq!(
            analyze_installed_build(&package).unwrap_err().kind(),
            io::ErrorKind::Unsupported
        );
        assert_eq!(
            prepare_launch(&game, load_method, false)?,
            Decision::Rejected
        );

        write_payload(payload[0])?;
        assert_eq!(
            prepare_launch(&game, load_method, false)?,
            Decision::Analyze
        );
        assert!(!active.exists());
        analyze_installed_build(&package)?;
        assert_eq!(prepare_launch(&game, load_method, false)?, Decision::Ready);

        fs::copy(&baseline, &game)?;
        write_payload(payload[0] ^ 1)?;
        assert_eq!(
            prepare_launch(&game, load_method, false)?,
            Decision::Analyze
        );
        assert_eq!(
            analyze_installed_build(&package).unwrap_err().kind(),
            io::ErrorKind::Unsupported
        );
        assert_eq!(
            prepare_launch(&game, load_method, false)?,
            Decision::Rejected
        );
        assert!(!active.exists());

        write_payload(payload[0])?;
        assert_eq!(prepare_launch(&game, load_method, false)?, Decision::Ready);
        assert!(active.join("renderer.bin").is_file());
        assert!(!inactive.exists());

        fs::copy(changed_file, &game)?;
        assert_eq!(
            prepare_launch(&game, load_method, false)?,
            Decision::Analyze
        );
        assert!(!active.exists());
        analyze_installed_build(&package)?;
        assert_eq!(prepare_launch(&game, load_method, false)?, Decision::Ready);
        fs::rename(&pipeline_bank, &bank_backup)?;
        fs::write(&pipeline_bank, [0u8; 48])?;
        assert_eq!(
            prepare_launch(&game, load_method, false)?,
            Decision::Analyze
        );
        assert!(analyze_installed_build(&package).is_err());
        assert_eq!(
            prepare_launch(&game, load_method, false)?,
            Decision::Rejected
        );
        fs::remove_file(&pipeline_bank)?;
        fs::rename(&bank_backup, &pipeline_bank)?;
        assert_eq!(
            prepare_launch(&game, load_method, false)?,
            Decision::Analyze
        );
        assert!(!active.exists());
        analyze_installed_build(&package)?;
        assert_eq!(prepare_launch(&game, load_method, false)?, Decision::Ready);

        {
            let mut file = OpenOptions::new().write(true).open(&game)?;
            file.seek(io::SeekFrom::Start(0x600))?;
            file.write_all(&[0xf1, 0xf1, 0xf1, 0xf1])?;
        }
        assert_eq!(
            prepare_launch(&game, load_method, false)?,
            Decision::Analyze
        );
        assert_eq!(
            analyze_installed_build(&package).unwrap_err().kind(),
            io::ErrorKind::Unsupported
        );
        assert_eq!(
            prepare_launch(&game, load_method, false)?,
            Decision::Rejected
        );
        assert!(!active.exists());

        fs::copy(baseline, &game)?;
        assert_eq!(prepare_launch(&game, load_method, false)?, Decision::Ready);
        assert_eq!(
            fs::read(active.join("renderer.bin"))?,
            b"verified installation"
        );
        assert_eq!(fs::read(other.join("other.bin"))?, b"another MOD");
        assert_eq!(fs::read(package.join(CONFIG))?, b"saved settings");
        assert_eq!(fs::read(module)?, b"verified module");
        if load_method == LoadMethod::Asi {
            assert_eq!(fs::read(binaries.join(PROXY))?, b"independent ASI loader");
        }
        Ok(())
    }
    #[test]
    #[ignore = "requires the supported game and an installed staging directory"]
    fn launch_resizes_photo_and_preview_pipelines_and_caches_the_result() -> io::Result<()> {
        let temp = std::env::temp_dir().canonicalize()?;
        let root = temp.join(format!("nmsvr-rust-resize-{}", std::process::id()));
        fs::create_dir(&root)?;
        struct TestDirectory(PathBuf);
        impl Drop for TestDirectory {
            fn drop(&mut self) {
                if self.0.canonicalize().is_ok_and(|path| path == self.0) {
                    let _ = fs::remove_dir_all(&self.0);
                }
            }
        }
        let _cleanup = TestDirectory(root.clone());
        let binaries = root.join("Binaries");
        let package = binaries.join(PACKAGE);
        let renderer = root.join("GAMEDATA/MODS").join(PACKAGE);
        fs::create_dir_all(package.join("vr_photo"))?;
        fs::create_dir_all(renderer.join("PIPELINES"))?;
        let executable = binaries.join("NMS.exe");
        fs::copy(std::env::var_os("NMSVR_TEST_EXE").unwrap(), &executable)?;
        let stage = PathBuf::from(std::env::var_os("NMSVR_TEST_STAGE").unwrap());
        let source = stage.join("GAMEDATA/MODS").join(PACKAGE);
        let stock_banks = std::env::var_os("NMSVR_TEST_STOCK_BANKS")
            .map_or_else(|| stage.join("GAMEDATA/PCBANKS"), PathBuf::from);
        let banks = root.join("GAMEDATA/PCBANKS");
        fs::create_dir_all(&banks)?;
        for name in ["NMSARC.pipelines.pak", "NMSARC.Shaders.pak"] {
            let source = stock_banks.join(name);
            let target = banks.join(name);
            if fs::hard_link(&source, &target).is_err() {
                fs::copy(source, target)?;
            }
        }
        let stock = fs::read(source.join(STOCK_PIPELINE))?;
        fs::write(renderer.join(STOCK_PIPELINE), &stock)?;
        let template = fs::read(source.join(PHOTO_TEMPLATE))?;
        fs::write(renderer.join(PHOTO_TEMPLATE), &template)?;
        let original = Size::new(2560, 1440)?;
        let desired = Size::new(1600, 1200)?;
        let photo = renderer.join(PHOTO_RESOURCE);
        let preview = renderer.join(PREVIEW_RESOURCE);
        fs::write(&photo, sized_photo(&template, original)?)?;
        fs::write(&preview, sized_preview(&template, original)?)?;
        let load_method = LoadMethod::BUILD;
        let module_path = load_method.module_path(&binaries);
        fs::create_dir_all(module_path.parent().unwrap())?;
        let proxy = b"unchanged module fixture";
        fs::write(&module_path, proxy)?;
        if load_method == LoadMethod::Asi {
            fs::write(binaries.join(PROXY), b"existing ASI loader fixture")?;
        }
        let old_receipt = Receipt {
            load_method,
            proxy: sha256(proxy),
            renderer: renderer_inventory(&renderer)?,
        };
        let receipt = package.join(RECEIPT);
        write_receipt(&receipt, &old_receipt)?;
        let dimensions = package.join(DIMENSIONS);
        write_size(&dimensions, original)?;
        let config = package.join(CONFIG);
        fs::write(
            &config,
            r#"{"resolution_mode":"custom","width":1600,"height":1200,"vertical_fov":60}"#,
        )?;

        assert!(prepare_launch(&executable, load_method.other(), true).is_err());
        assert_eq!(Size::parse(&fs::read_to_string(&dimensions)?)?, original);
        assert_eq!(
            prepare_launch(&executable, load_method, true)?,
            game_build::Decision::Ready
        );
        assert_eq!(Size::parse(&fs::read_to_string(&dimensions)?)?, desired);
        assert_eq!(fs::read(&photo)?, sized_photo(&template, desired)?);
        assert_eq!(fs::read(&preview)?, sized_preview(&template, desired)?);
        assert_eq!(fs::read(renderer.join(STOCK_PIPELINE))?, stock);
        assert_eq!(fs::read(renderer.join(PHOTO_TEMPLATE))?, template);
        assert_eq!(fs::read(module_path)?, proxy);
        if load_method == LoadMethod::Asi {
            assert_eq!(
                fs::read(binaries.join(PROXY))?,
                b"existing ASI loader fixture"
            );
        }
        let updated: Receipt =
            serde_json::from_slice(&fs::read(&receipt)?).map_err(io::Error::other)?;
        assert_eq!(updated.proxy, old_receipt.proxy);
        assert_eq!(updated.renderer, renderer_inventory(&renderer)?);

        let modified = fs::metadata(&photo)?.modified()?;
        let preview_modified = fs::metadata(&preview)?.modified()?;
        assert_eq!(
            prepare_launch(&executable, load_method, true)?,
            game_build::Decision::Ready
        );
        assert_eq!(fs::metadata(&photo)?.modified()?, modified);
        assert_eq!(fs::metadata(&preview)?.modified()?, preview_modified);
        assert!(!preparation_pending(&package)?);

        fs::write(
            config,
            r#"{"resolution_mode":"desktop","width":2560,"height":1440,"vertical_fov":60}"#,
        )?;
        fs::create_dir(binaries.join("SETTINGS"))?;
        fs::write(
            binaries.join("SETTINGS/TKGRAPHICSSETTINGS.MXML"),
            br#"<Data><Property name="ResolutionWidth" value="1600"/><Property name="ResolutionHeight" value="900"/></Data>"#,
        )?;
        assert_eq!(
            prepare_launch(&executable, load_method, true)?,
            game_build::Decision::Ready
        );
        assert_eq!(
            Size::parse(&fs::read_to_string(dimensions)?)?,
            Size::new(1600, 900)?
        );
        assert_eq!(
            fs::read(&preview)?,
            sized_preview(&template, Size::new(1600, 900)?)?
        );
        Ok(())
    }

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
