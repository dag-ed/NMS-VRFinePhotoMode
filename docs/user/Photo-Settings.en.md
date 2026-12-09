# Photo Mode controls and settings

[日本語](Photo-Settings.md)

## Controls

- On Steam Frame, hold Down on the left D-pad for about 0.55 seconds or longer, then release it to open Photo Mode. The shortcut works on foot and in a starship. A short press opens the Quick Menu. This works with the default layout that assigns Down on the left D-pad to the Quick Menu.
- On Quest Touch, hold Y on the left controller for about 0.55 seconds or longer, then release it to open Photo Mode. A short press opens the standard pause menu. SteamVR must recognize the controllers as Touch, with left Y assigned to the pause menu.
- Photo Mode shows your full character model while you move the camera or edit settings. Your usual VR body setting is restored when you exit.
- The Base Computer's **Take Screenshot** action saves a monoscopic 16:9 image framed by the base camera. The base preview uses the game's standard 640 × 360 resolution. Take a new screenshot at the Base Computer to update an existing base photo.
- Hiding the menu with the menu visibility toggle also hides the framing guide. The default is Y on the right controller for Steam Frame and B on the right controller for Quest Touch. Photos taken with the menu hidden also omit the glyphs and galaxy name. The menu and guide are always excluded from saved photos.
- In the **Scene** tab, use **GLYPHS AND GALAXY** to change whether the glyphs and galaxy name appear in photos. The setting returns to your Camera options default when you reopen or reset Photo Mode.
- In the **Scene** tab, the **Vignette** setting applies to saved photos. Set it to 0% for an image without vignette shading. Higher values darken all four corners evenly around the center of the photo.
- In the Photo Mode editor, choose **Lens → Field of View** to adjust the vertical capture field of view in 1° steps. With the default bindings on Quest Touch, move the right stick left or right to change tabs and use the left and right grips to adjust the value. On Steam Frame, switch tabs with the left and right bumpers and adjust the value with Left or Right on the left D-pad. The framing guide updates immediately, and the photo matches the area inside the guide as seen from the dominant eye selected in SteamVR.
- When you reopen Photo Mode, the field of view returns to the default saved under **Options → Camera → Photo vertical FOV**.
- The camera roll setting in **Lens** tilts the framing guide, photo, and preview panel. The range is −180° to 180° in 1° steps, with a starting value of 0° each time you enter Photo Mode.
- The depth-of-field setting in **Lens** lets you choose the blur strength or Macro. Distance sets where the camera focuses, and focal plane depth sets how much in front of and behind that distance remains sharp. Macro narrows that range further. Saved photos include the blur.
- Turn on **LENS FLARE** in **Lens** to capture flare from light sources. It starts off each time you enter Photo Mode.
- Turn on **CAPTURE PREVIEW** in **Lens** to see the entire capture area on a small monitor. You can check composition, roll, and focus while moving the camera. The preview's long edge is at most 640 pixels, and the shutter saves photos at the configured resolution. Use the standard HUD visibility toggle to hide the preview temporarily. The preview starts off each time you enter Photo Mode.
- When you open the effects editor, its menu appears near your current viewpoint and stays fixed in space until you close it. Move and reopen the editor to place the menu at your new location.

## Changing settings

Start the game in VR and open **Options → Camera**. The **VR Photo Mode** section shows the current capture resolution and the available settings.

- **VR photo resolution** lets you use the saved desktop resolution, a preset, or custom dimensions. For custom dimensions, edit **Photo width** and **Photo height**.
- **Photo vertical FOV** sets the default vertical field of view. **Show photo frame** controls the framing guide, **Include glyphs and galaxy** controls the glyphs and galaxy name in photos, and **Hold for Photo Mode** controls the hold shortcut.
- **Photo shortcut binding** lets you choose the default binding or the Quick Menu or pause menu on either hand. To change the physical button, follow the instructions below.
- **Pause time in Photo Mode** is enabled by default. When enabled, time pauses under the same conditions as in the desktop game. When disabled, the game uses its standard VR pause behavior. The preview and capture fixes are available in either case.
- Use the game's **Apply** button to save your changes. When settings such as the capture resolution, hold shortcut, or time pause require a restart, a message appears below the **VR Photo Mode** heading. Changes to the field of view, framing guide, and glyphs take effect the next time you open Photo Mode.
- **Show VR chest armour** controls the fix that displays the chest plate on your own VR body. It is enabled by default. After applying a change, restart the game in VR.

### Assigning the Photo Mode hold shortcut

1. Turn on **Hold for Photo Mode**, choose the hand and menu under **Photo shortcut binding**, and apply the change.
2. In SteamVR's controller bindings for No Man’s Sky, open both the on-foot and starship action sets. Assign the chosen menu action to a button click in each set. If the menu action has multiple click bindings on the chosen hand, keep only one. [SteamVR Input](https://partner.steamgames.com/doc/features/steamvr/input)
3. Restart the game in VR. A short press opens the chosen menu. Hold the button for about 0.55 seconds or longer, then release it to open Photo Mode.

### Editing the settings file

Open No Man’s Sky's local files from Steam and edit `Binaries/NMSVR_FinePhotoMode_Rust/vr_photo/photo_settings.json` in a text editor.

| Setting | Behavior | When it takes effect |
| --- | --- | --- |
| `photo_shortcut_binding` | Defaults to `"controller_default"`. Custom choices are `"left_quick_menu"`, `"right_quick_menu"`, `"left_pause_menu"`, and `"right_pause_menu"`. | Restart the game |
| `show_frame` | Set to `false` to hide the framing guide. | Reopen Photo Mode |
| `include_glyphs` | Sets whether to include glyphs and the galaxy name when opening Photo Mode. | Reopen Photo Mode |
| `enable_photo_shortcut` | Set to `false` to disable the hold shortcut. | Restart the game |
| `enable_photo_pause` | Set to `false` to use the game's standard VR pause behavior. Defaults to `true`, including when omitted. | Restart the game in VR |
| `enable_vr_chest_armour` | Set to `false` to restore the game's standard chest plate behavior. | Restart the game in VR |
| `vertical_fov` | Sets the starting vertical field of view from 1° to 150°. The default is 60°. The horizontal field of view depends on the photo's aspect ratio. | Reopen Photo Mode |
| `resolution_mode` | The distributed default, `"desktop"`, uses the screen size saved by the desktop game. `"custom"` and older settings files without this key use `width` and `height`. | Restart the game in VR |
| `width`, `height` | Custom dimensions, also used in `"desktop"` mode if the desktop settings can't be read. The fallback is 2560 × 1440. Each dimension can be 1–8192 pixels, with up to 16,777,216 pixels in total. | Restart the game in VR |

If the resolution changes, the mod regenerates the required rendering assets the next time you start in VR. This also applies when you change the desktop game's screen size in `"desktop"` mode. Find your photos in Steam's screenshot location for the game.

### Example using a fixed resolution of 2560 × 1440

```json
{
  "photo_shortcut_binding": "controller_default",
  "resolution_mode": "custom",
  "width": 2560,
  "height": 1440,
  "vertical_fov": 60,
  "show_frame": true,
  "include_glyphs": true,
  "enable_photo_pause": true,
  "enable_vr_chest_armour": true,
  "enable_photo_shortcut": true
}
```
