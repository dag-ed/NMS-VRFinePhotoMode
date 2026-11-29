# No Man’s Sky VR Photo Mode

SteamVR向けのフォトモードMODです。ゲーム内シャッターで単眼の写真を撮影できます。撮影解像度は既定で非VR版の解像度設定に従い、幅・高さと垂直画角を設定ファイルで調整できます。配布ZIPはWindows Steam版の内部ビルド186923に対応します。

- フォトモードの時間停止と再開を、非VR版と同じゲーム本体の判定に合わせます。
- VRのマスクと周辺減光を撮影時に除き、ゲームの設定に従って水面・雲・屈折・光芒を描画します。
- 撮影枠とグリフ・銀河名の写し込みを個別に切り替えられます。
- Steam Frameの左十字キー下、Quest Touchの左Yの長押しでフォトモードに入れます。基地写真も単眼で保存できます。

## インストール

1. Rust版の `NMSVR_FinePhotoMode_Rust.zip` を取得します。
2. ゲームを終了し、ZIP内の `NMSVR_FinePhotoMode_Rust` フォルダーを、ゲームの `NMS.exe` がある `Binaries` に展開します。
3. 展開したフォルダー内の `Install.cmd` を実行し、Steamの「プレイ」からVR版を起動します。Pythonや追加のSteam起動オプションは不要です。

Rust版はSteam Frameで長押しによる入場とゲーム内撮影を確認済みです。旧版からの移行、更新、アンインストールの手順は [導入案内](research/README-rust-photo.md) を参照してください。

撮影解像度・画角・グリフ・撮影枠は [操作と設定](research/Photo-Settings.md) を参照してください。

## ライセンス

MOD本体のコードは [zlibライセンス](LICENSE)（SPDX ID `Zlib`）で配布します。OpenVRとMinHookのライセンスは [licenses](licenses/) にあります。
