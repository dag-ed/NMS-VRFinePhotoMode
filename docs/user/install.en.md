# Installing No Man’s Sky VR Photo Mode

[日本語](install.md)

Supports the Windows Steam version 7.16 (internal build 187408).

If you already have the mod installed, follow the [update instructions](#updating-the-mod) to back up and restore your capture settings.

To switch from the ASI package, close the game and move this mod's `Binaries/scripts/NMSVR_FinePhotoMode.asi` outside the game folder. If your ASI loader uses `Binaries/xinput9_1_0.dll`, remove the loader or move it to a supported filename that still works for your other mods. Then follow the update instructions below.

## First-time installation

1. Close the game and open its local files from Steam.
2. Extract the `NMSVR_FinePhotoMode_Rust` folder from the ZIP into `Binaries`, beside `NMS.exe`.
3. Run `Install.cmd` inside the extracted folder. Setup generates the capture assets and glyphs from your game installation and installs the startup DLL.
4. Choose Play in Steam and start the game in VR.

## After a game update

Setup checks your game build. You can keep using the same version of the mod if the check confirms that only the locations of sections within the executable or the Windows load base address have changed.

Setup also checks for changes to the game's rendering assets. If required assets are incompatible, it disables the mod's capture features and shows the check result.

If you update the game with the mod installed, the first launch temporarily disables the mod and checks compatibility in a separate process. A Windows dialog shows the result. If the check succeeds, close the game and launch it again from Steam. Changes to the relative locations of internal game functions, their instructions, or rendering assets require a release that supports your build. You can keep your capture settings when you run the updated setup.

## Updating the mod

1. Close the game and copy your current `Binaries/NMSVR_FinePhotoMode_Rust/vr_photo/photo_settings.json` somewhere outside the extraction folder. Keep the copy until setup succeeds.
2. Extract the new ZIP's `NMSVR_FinePhotoMode_Rust` folder into `Binaries`, overwriting the existing files, then copy your saved settings back to their original location.
3. Run `Install.cmd`. If setup is interrupted, close the game and rerun `Install.cmd` from the same ZIP. Setup recovers the interrupted installation before checking compatibility with the current game and keeps your capture settings.

If setup reports an error reading `photo-proxy.sha256` or a checksum mismatch, check for a copy of your settings first. If you have no backup and the current settings file still exists, copy it elsewhere before extracting. Extract the complete contents of the same release ZIP, restore your settings from the copy if available, and run `Install.cmd` again. If another mod uses the same DLL filename, setup stops to protect the existing DLL.

### Updating from the legacy DLL package

Close the game and back up `Binaries/NMSVR_FinePhotoMode_DLL/vr_photo/photo_settings.json`. Move the legacy package's `Binaries/xinput9_1_0.dll` and `GAMEDATA/MODS/NMSVR_FinePhotoMode_DLL` outside the game folder. Extract the new ZIP, restore your settings to `Binaries/NMSVR_FinePhotoMode_Rust/vr_photo/photo_settings.json`, and run `Install.cmd`.

### Updating from the legacy launcher package

1. Close the game and back up `vr_photo/photo_settings.json` from the legacy launcher folder.
2. In the game's Steam properties, remove the launch option that points to the mod's legacy launcher. If `GAMEDATA/MODS/NMSVR_PhotoStockEffects_186686` is still present, move it outside the game folder.
3. Extract the new ZIP, restore your settings to `Binaries/NMSVR_FinePhotoMode_Rust/vr_photo/photo_settings.json`, and run `Install.cmd`.

## Taking photos and changing settings

Use the in-game shutter in Photo Mode or on the Base Computer. You can edit `vr_photo/photo_settings.json` to change the resolution, field of view, framing guide, glyphs, and hold shortcut. If you change the resolution, the mod updates the required rendering assets the next time you start in VR. For when each setting takes effect and an example configuration, see [Controls and settings](Photo-Settings.en.md).

If SteamVR says the capture renderer is still starting or a previous capture is still processing, wait briefly and press the shutter again. Restart the game if it still hasn't finished saving and the notification persists.

## Uninstalling

Close the game and remove `Binaries/xinput9_1_0.dll`, `Binaries/NMSVR_FinePhotoMode_Rust`, and `GAMEDATA/MODS/NMSVR_FinePhotoMode_Rust` installed by this setup. To return to a legacy version, restore the legacy files you moved aside.

The release ZIP includes the mod's `LICENSE` and a `licenses` folder with dependency licenses.
