# No Man’s Sky VR Photo Mode

[日本語](#日本語)

A Photo Mode mod for SteamVR. Use the in-game shutter to take monoscopic photos. By default, the capture resolution follows the desktop game's resolution setting. The release ZIPs support the Windows Steam version 7.16 (internal build 187408).

- By default, Photo Mode pauses and resumes time under the same conditions as the desktop game. Use **Pause time in Photo Mode** in the Camera options to switch to the game's standard VR behavior.
- Captures remove the VR mask and peripheral shading. Water surfaces, clouds, refraction, and light shafts follow your graphics settings.
- Photo Mode applies the vignette to saved photos. The Lens tab lets you adjust the field of view, camera roll, depth of field, and lens flare.
- The effects menu stays where you opened it until you close it. Keep the capture preview open while moving the camera to check composition and focus.
- Toggle the framing guide and the inclusion of glyphs and the galaxy name independently.
- With the default bindings, hold and release Down on the left D-pad on Steam Frame or Y on the left Quest Touch controller to open Photo Mode. Base screenshots can also be saved as monoscopic images.

## Installation

If you already use the mod, follow the update instructions to back up and restore your capture settings. [Updating the mod](docs/user/install.en.md#updating-the-mod)

### First-time installation

1. Download `NMSVR_FinePhotoMode_Rust.zip` from [GitHub Releases](https://github.com/dag-ed/NMS-VRFinePhotoMode/releases).
2. Close the game and extract the `NMSVR_FinePhotoMode_Rust` folder into the game's `Binaries` folder, beside `NMS.exe`.
3. Run `Install.cmd` from the extracted folder, then choose Play in Steam and start the game in VR.

Change the capture resolution, shortcut, and other defaults under **Options → Camera** in VR. [Controls and settings](docs/user/Photo-Settings.en.md)

### Using an ASI loader

If you already use Ultimate ASI Loader, choose `NMSVR_FinePhotoMode_ASI.zip`. This package is useful when another mod uses the same `xinput9_1_0.dll` filename. [Installing or switching to the ASI package](docs/user/install-asi.en.md)

## License

The mod's code is distributed under the zlib license (SPDX ID `Zlib`). Each release ZIP includes dependency licenses in the `licenses` folder. [Full license text](LICENSE)

## 日本語

SteamVR向けのフォトモードMODです。ゲーム内シャッターで単眼の写真を撮影できます。撮影解像度は既定で非VR版の解像度設定に従います。配布ZIPはWindows Steam版7.16（内部ビルド187408）に対応します。

- フォトモードの時間停止と再開は、既定で非VR版と同じゲーム本体の判定に従います。「カメラ」の **Pause time in Photo Mode** で標準VRの挙動に切り替えられます。
- VRのマスクと周辺減光を撮影時に除き、ゲームの設定に従って水面・雲・屈折・光芒を描画します。
- 写真にビネットを反映し、「レンズ」で画角、カメラ回転、被写界深度、レンズフレアを調整できます。
- 編集メニューは開いた時の視点を基準に、閉じるまでその場所に固定されます。撮影プレビューを開いたまま移動し、構図やボケを確認できます。
- 撮影枠とグリフ・銀河名の写し込みを個別に切り替えられます。
- 標準割り当てでは、Steam Frameの左十字キー下、Quest Touchの左Yを長押しして離すとフォトモードに入ります。基地写真も単眼で保存できます。

### インストール

すでに導入済みの場合は、撮影設定のバックアップと復元を含む更新手順に従ってください。 [更新の手順](docs/user/install.md#更新)

#### 新規導入

1. [GitHub Releases](https://github.com/dag-ed/NMS-VRFinePhotoMode/releases) から `NMSVR_FinePhotoMode_Rust.zip` を取得します。
2. ゲームを終了し、ZIP内の `NMSVR_FinePhotoMode_Rust` フォルダーを、ゲームの `NMS.exe` がある `Binaries` に展開します。
3. 展開したフォルダー内の `Install.cmd` を実行し、Steamの「プレイ」からVR版を起動します。

解像度やショートカットなどの常用設定は、VRの「オプション」→「カメラ」から変更できます。 [操作と設定](docs/user/Photo-Settings.md)

#### ASIローダーを使う場合

Ultimate ASI Loaderを導入済みの環境では、`NMSVR_FinePhotoMode_ASI.zip` を選べます。同じ `xinput9_1_0.dll` を使う別のMODがある環境向けです。 [ASI版の導入と切り替え](docs/user/install-asi.md)

### ライセンス

MOD本体のコードはzlibライセンス（SPDX ID `Zlib`）で配布します。依存ライブラリのライセンスは配布ZIPの `licenses` に収録しています。 [ライセンス全文](LICENSE)
