use std::{env, fs, io, path::PathBuf};
use xinput9_1_0::{
    assets::{Asset, game_assets, renderer_assets},
    settings::{Settings, Size},
};

fn main() -> io::Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.as_slice() == ["--install"] {
        let executable = env::current_exe()?;
        let package = executable
            .parent()
            .ok_or_else(|| io::Error::other("Missing package directory"))?;
        return xinput9_1_0::installer::install(package);
    }
    let (output, assets) = match args.as_slice() {
        [mode, game, settings, output] if mode == "--game" => {
            let game = fs::canonicalize(game)?;
            let config = PathBuf::from(settings);
            let settings = Settings::load(&config, &game, None)?;
            let installation = game
                .parent()
                .and_then(|binaries| binaries.parent())
                .ok_or_else(|| io::Error::other("Expected the installed Binaries/NMS.exe"))?;
            let mut assets = game_assets(&installation.join("GAMEDATA/PCBANKS"), settings.size)?;
            assets.push(Asset {
                path: "vr_photo/photo_settings.json".into(),
                content: fs::read(config)?,
            });
            assets.push(Asset {
                path: "dll-photo-size.txt".into(),
                content: format!("{}x{}\n", settings.size.width(), settings.size.height())
                    .into_bytes(),
            });
            (output, assets)
        }
        [mode, source, output, size] if mode == "--banks" || mode == "--stock" => {
            let size = Size::parse(
                size.to_str()
                    .ok_or_else(|| io::Error::other("Invalid photo dimensions"))?,
            )?;
            let source = PathBuf::from(source);
            let assets = if mode == "--banks" {
                game_assets(&source, size)?
            } else {
                renderer_assets(&source, size)?
            };
            (output, assets)
        }
        _ => {
            return Err(io::Error::other(
                "Usage: prepare_renderer (--banks | --stock) SOURCE NEW_OUTPUT_FOLDER WIDTHxHEIGHT\n       prepare_renderer --game NMS.EXE SETTINGS.JSON NEW_OUTPUT_FOLDER",
            ));
        }
    };
    let output = PathBuf::from(output);
    // Refuse to publish over an existing set or an active installation.
    fs::create_dir(&output)?;
    for asset in assets {
        let destination = output.join(asset.path);
        fs::create_dir_all(destination.parent().unwrap())?;
        fs::write(destination, asset.content)?;
    }
    Ok(())
}
