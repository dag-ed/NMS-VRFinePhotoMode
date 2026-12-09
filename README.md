# No Man’s Sky VR Photo Mode

SteamVR向けのフォトモードMODです。ゲーム内シャッターで単眼の写真を撮影できます。撮影解像度は既定で非VR版の解像度設定に従います。配布ZIPはWindows Steam版7.16（内部ビルド187408）に対応します。

- フォトモードの時間停止と再開は、既定で非VR版と同じゲーム本体の判定に従います。「カメラ」の **Pause time in Photo Mode** で標準VRの挙動に切り替えられます。
- VRのマスクと周辺減光を撮影時に除き、ゲームの設定に従って水面・雲・屈折・光芒を描画します。
- 写真にビネットを反映し、「レンズ」で画角、カメラ回転、被写界深度、レンズフレアを調整できます。
- 編集メニューは開いた時の視点を基準に、閉じるまでその場所に固定されます。撮影プレビューを開いたまま移動し、構図やボケを確認できます。
- 撮影枠とグリフ・銀河名の写し込みを個別に切り替えられます。
- 標準割り当てでは、Steam Frameの左十字キー下、Quest Touchの左Yを長押しして離すとフォトモードに入ります。基地写真も単眼で保存できます。

## インストール

すでに導入済みの場合は、撮影設定のバックアップと復元を含む更新手順に従ってください。 [更新の手順](docs/user/install.md#更新)

### 新規導入

1. [GitHub Releases](https://github.com/dag-ed/NMS-VRFinePhotoMode/releases) から `NMSVR_FinePhotoMode_Rust.zip` を取得します。
2. ゲームを終了し、ZIP内の `NMSVR_FinePhotoMode_Rust` フォルダーを、ゲームの `NMS.exe` がある `Binaries` に展開します。
3. 展開したフォルダー内の `Install.cmd` を実行し、Steamの「プレイ」からVR版を起動します。

解像度やショートカットなどの常用設定は、VRの「オプション」→「カメラ」から変更できます。 [操作と設定](docs/user/Photo-Settings.md)

### ASIローダーを使う場合

Ultimate ASI Loaderを導入済みの環境では、`NMSVR_FinePhotoMode_ASI.zip` を選べます。同じ `xinput9_1_0.dll` を使う別のMODがある環境向けです。 [ASI版の導入と切り替え](docs/user/install-asi.md)

## ライセンス

MOD本体のコードはzlibライセンス（SPDX ID `Zlib`）で配布します。依存ライブラリのライセンスは配布ZIPの `licenses` に収録しています。 [ライセンス全文](LICENSE)
