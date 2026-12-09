use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::{
    armour, debug_error, display,
    game_build::VerifiedGame,
    installer::{self, CONFIG, DIMENSIONS, LoadMethod, PACKAGE},
    pause, photo_capture, photo_ui,
    settings::{PhotoConfig, Settings, Size},
    settings_ui,
};

struct CaptureSetup {
    config: PathBuf,
    game_data: PathBuf,
    assets: PathBuf,
    settings: Settings,
}

impl CaptureSetup {
    fn new(executable: &Path, package: &Path, raw: PhotoConfig) -> io::Result<Self> {
        if installer::preparation_pending(package)? {
            return Err(io::Error::other(
                "The photo setup must finish before loading",
            ));
        }
        let marker = fs::read_to_string(package.join(DIMENSIONS))?;
        let settings = raw.runtime(executable, Some(Size::parse(&marker)?))?;
        let game = executable
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| io::Error::other("Missing game directory"))?;
        Ok(Self {
            config: package.join(CONFIG),
            game_data: game.join("GAMEDATA"),
            assets: package.join("vr_photo/assets"),
            settings,
        })
    }

    fn enable(self, game: &VerifiedGame, executable: &Path) -> io::Result<()> {
        let base = game.base();
        // The capture detours pass through until the native Photo Mode UI
        // adapter is available. Never publish that adapter if capture failed.
        unsafe { photo_capture::install(base, &self.assets, &self.game_data, self.settings.size)? };
        unsafe { photo_ui::install(base, self.config.clone(), self.settings)? };
        if let Err(error) = unsafe { display::install(base) } {
            debug_error("VR photo display unavailable", &error);
        }
        if let Err(error) =
            unsafe { settings_ui::install(base, self.config, executable.to_owned(), self.settings) }
        {
            debug_error("VR photo settings menu unavailable", &error);
        }
        Ok(())
    }
}

pub(crate) fn install(game: &VerifiedGame, executable: &Path) {
    let Some(binaries) = executable.parent() else {
        return;
    };
    let package = binaries.join(PACKAGE);
    if let Err(error) = installer::verify_load_method(&package, LoadMethod::BUILD) {
        debug_error("VR photo runtime unavailable", &error);
        return;
    }
    let base = game.base();
    let (enable_photo_pause, config) = PhotoConfig::read_for_startup(&package.join(CONFIG));
    if let Err(error) = unsafe { pause::install(base as *mut u8, enable_photo_pause) } {
        debug_error("native photo pause unavailable", &error);
    }
    let config = match config {
        Ok(config) => config,
        Err(error) => {
            debug_error("VR photo settings unavailable", &error);
            return;
        }
    };
    if config.enable_vr_chest_armour
        && let Err(error) = unsafe { armour::install(base as *mut u8) }
    {
        debug_error("chest armour unavailable", &error);
    }
    if let Err(error) = CaptureSetup::new(executable, &package, config)
        .and_then(|setup| setup.enable(game, executable))
    {
        debug_error("capture initialization failed", &error);
    }
}
