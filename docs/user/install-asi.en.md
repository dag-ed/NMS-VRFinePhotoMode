# Installing the No Man’s Sky VR Photo Mode ASI package

[日本語](install-asi.md)

Supports the Windows Steam version 7.16 (internal build 187408). The tested loader is the x64 version of Ultimate ASI Loader v10.0.5, which initializes the plugin at game startup. Use only one of the photo mod's packages, DLL or ASI, in a given game installation. [Ultimate ASI Loader v10.0.5](https://github.com/ThirteenAG/Ultimate-ASI-Loader/releases/tag/v10.0.5)

## After a game update

Setup checks your game build. You can keep using the same version of the mod if the check confirms that only the locations of sections within the executable or the Windows load base address have changed.

Setup also checks for changes to the game's rendering assets. If required assets are incompatible, it disables the mod's capture features and shows the check result.

If you update the game with the mod installed, the first launch temporarily disables the mod and checks compatibility in a separate process. A Windows dialog shows the result. If the check succeeds, close the game and launch it again from Steam. Changes to the relative locations of internal game functions, their instructions, or rendering assets require a release that supports your build. You can keep your capture settings when you run the updated setup.

## Installing and updating

1. Close the game. Check that your existing ASI loader can load plugins from `Binaries/scripts` at game startup. The loader's default initialization timing works.
2. If you already use the Rust version, copy `Binaries/NMSVR_FinePhotoMode_Rust/vr_photo/photo_settings.json` somewhere outside the extraction folder. If you're switching from the Rust DLL package, move the photo mod's `Binaries/xinput9_1_0.dll` outside the game folder. Leave DLLs installed by other mods or your ASI loader in place.
3. Extract the ASI ZIP's `NMSVR_FinePhotoMode_Rust` folder into `Binaries`, beside `NMS.exe`. If you backed up your settings, restore them to `vr_photo/photo_settings.json` in the extracted folder.
4. Run `Install.cmd`. Setup generates capture assets from your local game files and installs `Binaries/scripts/NMSVR_FinePhotoMode.asi`.
5. Start the game in VR from Steam.

If setup is interrupted, close the game and rerun `Install.cmd` from the same ZIP. Setup recovers the interrupted installation before checking compatibility with the current game and keeps your capture settings.

### Switching from a pre-Rust version

- For the legacy DLL package, back up `Binaries/NMSVR_FinePhotoMode_DLL/vr_photo/photo_settings.json`. Move the legacy package's `Binaries/xinput9_1_0.dll` and `GAMEDATA/MODS/NMSVR_FinePhotoMode_DLL` outside the game folder.
- For the legacy launcher package, back up `vr_photo/photo_settings.json` from the launcher folder and remove the legacy launcher from the game's Steam launch options. If `GAMEDATA/MODS/NMSVR_PhotoStockEffects_186686` is still present, move it outside the game folder.

Then extract the ASI package, restore your settings to the new `vr_photo/photo_settings.json`, and run `Install.cmd`.

## Taking photos and changing settings

Use the in-game shutter in Photo Mode or on the Base Computer. If you change the resolution, the mod updates its capture assets the next time you start the game in VR. [Controls and settings](Photo-Settings.en.md)

Compatibility with other mods depends on which game features and assets they change. Test each combination that touches the same functions or rendering assets.

## Uninstalling or switching to the DLL package

Close the game and remove the photo mod's `Binaries/scripts/NMSVR_FinePhotoMode.asi`. To uninstall the mod completely, also remove `Binaries/NMSVR_FinePhotoMode_Rust` and `GAMEDATA/MODS/NMSVR_FinePhotoMode_Rust`.

To switch to the DLL package, make sure `Binaries/xinput9_1_0.dll` is available first. If the ASI loader uses that location, remove the loader or move it to a supported filename that still works for your other mods. Back up your settings, extract the DLL release ZIP, restore your settings, and run `Install.cmd`.

The release ZIP includes the mod's `LICENSE` and a `licenses` folder with dependency licenses.
