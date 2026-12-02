use std::{
    env, fs, io,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::MoveFileW;
use xinput9_1_0::{
    assets::{Asset, game_assets, renderer_assets},
    settings::{Settings, Size},
};

fn main() -> io::Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.as_slice() == ["--install"]
        || args.as_slice() == ["--check-build"]
        || args.as_slice() == ["--check-build-background"]
    {
        let executable = env::current_exe()?;
        let package = executable
            .parent()
            .ok_or_else(|| io::Error::other("Missing package directory"))?;
        if args.as_slice() == ["--install"] {
            return xinput9_1_0::installer::install(package);
        }
        let result = xinput9_1_0::installer::analyze_installed_build(package);
        if args.as_slice() == ["--check-build-background"] {
            show_build_status(&result);
        } else if result.is_ok() {
            println!("The game build is compatible. Restart the game to enable VR Photo Mode.");
        }
        return result;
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
    publish_assets(Path::new(output), assets)
}

fn show_build_status(result: &io::Result<()>) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW};

    let message = match result {
        Ok(()) => {
            "This game update is compatible. Restart the game to enable VR Photo Mode.".into()
        }
        Err(error) => format!("VR Photo Mode was paused for this game update.\n\n{error}"),
    };
    let title: Vec<_> = "VR Photo Mode".encode_utf16().chain([0]).collect();
    let message: Vec<_> = message.encode_utf16().chain([0]).collect();
    // The setup process owns these buffers and does not block the game process.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        )
    };
}

fn publish_assets(output: &Path, assets: Vec<Asset>) -> io::Result<()> {
    // Normalize the complete ordinary Windows path before introducing the
    // verbatim prefix from canonicalize; keep explicitly verbatim paths.
    let output = std::path::absolute(output)?;
    let name = output
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Expected an output folder"))?;
    let parent = fs::canonicalize(
        output
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?;
    let output = parent.join(name);
    if output.try_exists()? {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Output folder already exists",
        ));
    }

    static NEXT_STAGE: AtomicU32 = AtomicU32::new(0);
    let staging = loop {
        let sequence = NEXT_STAGE.fetch_add(1, Ordering::Relaxed);
        let candidate = staging_name(sequence);
        if name.eq_ignore_ascii_case(std::ffi::OsStr::new(&candidate)) {
            continue;
        }
        let staging = parent.join(candidate);
        match fs::create_dir(&staging) {
            Ok(()) => break staging,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };

    let result = (|| {
        for asset in assets {
            let destination = staging.join(asset.path);
            fs::create_dir_all(destination.parent().unwrap())?;
            fs::write(destination, asset.content)?;
        }
        publish_directory(&staging, &output)
    })();
    if let Err(error) = result {
        if let Err(cleanup) = fs::remove_dir_all(&staging) {
            return Err(io::Error::new(
                error.kind(),
                format!("{error}; could not remove {}: {cleanup}", staging.display()),
            ));
        }
        return Err(error);
    }
    Ok(())
}

fn staging_name(sequence: u32) -> String {
    // Use an 8.3 name so Windows cannot expose the staging directory under a
    // separate short alias that matches the requested output.
    format!("{:08X}.NVR", std::process::id().wrapping_add(sequence))
}

fn publish_directory(staging: &Path, output: &Path) -> io::Result<()> {
    let staging: Vec<_> = staging.as_os_str().encode_wide().chain([0]).collect();
    let output: Vec<_> = output.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: Both buffers are live, NUL-terminated Windows paths. MoveFileW
    // checks that the destination is absent in the same operation as the move.
    if unsafe { MoveFileW(staging.as_ptr(), output.as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(path: &str, content: &[u8]) -> Asset {
        Asset {
            path: path.into(),
            content: content.to_vec(),
        }
    }

    #[test]
    fn staging_names_fit_in_windows_short_names() {
        for sequence in [0, 1, u32::MAX] {
            let name = staging_name(sequence);
            let (stem, extension) = name.split_once('.').unwrap();
            assert!((1..=8).contains(&stem.len()));
            assert!((1..=3).contains(&extension.len()));
            assert!(
                stem.bytes()
                    .chain(extension.bytes())
                    .all(|byte| byte.is_ascii_digit() || byte.is_ascii_uppercase())
            );
        }
    }

    #[test]
    fn failed_output_can_be_retried_at_the_same_path() -> io::Result<()> {
        let root = env::temp_dir().join(format!("nmsvr-render-output-{}", std::process::id()));
        fs::create_dir(&root)?;
        let output = root.join("assets");
        let failure = publish_assets(
            &output,
            vec![asset("first", b"a"), asset("first/child", b"b")],
        );
        let output_after_failure = output.exists();
        let entries_after_failure = fs::read_dir(&root)?.count();
        let retry = publish_assets(&output, vec![asset("first/child", b"c")]);
        let overwrite = publish_assets(&output, vec![asset("first/child", b"d")]);
        let published = fs::read(output.join("first/child"));
        fs::remove_dir_all(&root)?;
        assert!(failure.is_err());
        assert!(!output_after_failure);
        assert_eq!(entries_after_failure, 0);
        retry?;
        assert!(overwrite.is_err());
        assert_eq!(published?, b"c");
        Ok(())
    }

    #[test]
    fn ordinary_windows_aliases_do_not_publish_a_second_directory() -> io::Result<()> {
        let root = env::temp_dir().join(format!("nmsvr-render-alias-{}", std::process::id()));
        fs::create_dir(&root)?;
        let output = root.join("assets");
        fs::create_dir(&output)?;
        let guard = output.join("existing");
        fs::write(&guard, b"keep")?;
        let results = ["assets.", "assets "]
            .map(|name| publish_assets(&root.join(name), vec![asset("unexpected", b"new")]));
        let entries = fs::read_dir(&root)?.count();
        let old = fs::read(&guard);
        fs::remove_dir_all(&root)?;
        assert!(results.iter().all(|result| {
            result
                .as_ref()
                .is_err_and(|err| err.kind() == io::ErrorKind::AlreadyExists)
        }));
        assert_eq!(entries, 1);
        assert_eq!(old?, b"keep");
        Ok(())
    }

    #[test]
    fn publication_refuses_a_destination_that_appears_after_staging() -> io::Result<()> {
        let root = env::temp_dir().join(format!("nmsvr-render-race-{}", std::process::id()));
        fs::create_dir(&root)?;
        let staged = root.join("staged");
        let output = root.join("assets");
        fs::create_dir(&staged)?;
        fs::write(staged.join("data"), b"unpublished")?;
        fs::create_dir(&output)?;
        let result = publish_directory(&staged, &output);
        let staged_contents = fs::read(staged.join("data"));
        let count = fs::read_dir(&output)?.count();
        fs::remove_dir_all(&root)?;
        assert!(result.is_err());
        assert_eq!(staged_contents?, b"unpublished");
        assert_eq!(count, 0);
        Ok(())
    }
}
