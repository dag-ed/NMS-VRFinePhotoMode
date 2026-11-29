# No Man’s Sky VR Photo Mode

SteamVR向けのフォトモードMODです。ゲーム内シャッターで単眼の写真を撮影できます。撮影解像度は既定で非VR版の解像度設定に従います。フォトモードでは撮影時の画角を調整でき、撮影枠もその場で変わります。配布ZIPはWindows Steam版の内部ビルド186923に対応します。

- フォトモードの時間停止と再開を、非VR版と同じゲーム本体の判定に合わせます。
- VRのマスクと周辺減光を撮影時に除き、ゲームの設定に従って水面・雲・屈折・光芒を描画します。
- 撮影枠とグリフ・銀河名の写し込みを個別に切り替えられます。
- Steam Frameの左十字キー下、Quest Touchの左Yの長押しでフォトモードに入れます。基地写真も単眼で保存できます。

## インストール

旧DLL版からの移行やRust版の更新では、展開前に撮影設定を保存してください。 [移行・更新の手順](docs/user/install.md)

1. [GitHub Releases](https://github.com/dag-ed/NMS-VRFinePhotoMode/releases) から `NMSVR_FinePhotoMode_Rust.zip` を取得します。
2. ゲームを終了し、ZIP内の `NMSVR_FinePhotoMode_Rust` フォルダーを、ゲームの `NMS.exe` がある `Binaries` に展開します。
3. 展開したフォルダー内の `Install.cmd` を実行し、Steamの「プレイ」からVR版を起動します。Pythonや追加のSteam起動オプションは不要です。

Rust版はSteam Frameで長押しによる入場と、宇宙ステーション内および地上でのゲーム内撮影を確認済みです。撮影解像度を変更した場合は、次のVR起動時に撮影用の描画素材を自動で更新します。画角・グリフ・撮影枠の設定方法も参照できます。 [操作と設定](docs/user/Photo-Settings.md)

## ライセンス

MOD本体のコードは [zlibライセンス](LICENSE)（SPDX ID `Zlib`）で配布します。Rust版の依存ライブラリのライセンスは配布ZIPの `licenses` に収録しています。
