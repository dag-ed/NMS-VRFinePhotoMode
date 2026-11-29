# No Man’s Sky VR Photo Mode

SteamVR向けのフォトモードMODです。ゲーム内シャッターで単眼の写真を撮影できます。撮影解像度は既定で非VR版の解像度設定に従い、幅・高さと垂直画角を設定ファイルで調整できます。配布ZIPはWindows Steam版の内部ビルド186923に対応します。

- フォトモードの時間停止と再開を、非VR版と同じゲーム本体の判定に合わせます。
- VRのマスクと周辺減光を撮影時に除き、ゲームの設定に従って水面・雲・屈折・光芒を描画します。
- 撮影枠とグリフ・銀河名の写し込みを個別に切り替えられます。
- Steam Frameの左十字キー下、Quest Touchの左Yの長押しでフォトモードに入れます。基地写真も単眼で保存できます。

## インストール

GitHubの **Releases** から、次のどちらか一方を選びます。

| ZIP | 導入方法 |
| --- | --- |
| `NMSVR_FinePhotoMode_DLL.zip` | DLL版（試験提供）。Python同梱。初回セットアップ後はSteamの「プレイ」からVR版を起動します。 [DLL版の導入手順](research/README-dll-photo.md) |
| `NMSVR_FinePhotoMode_Windows.zip` | ランチャー版。Windows x64版のPython 3.13を入れ、`Install.cmd` がコピーしたSteam起動オプションを設定します。 [ランチャー版の導入手順](research/README-stock-photo.md) |

撮影解像度・画角・グリフ・撮影枠は [操作と設定](research/Photo-Settings.md) を参照してください。

## ライセンス

MOD本体のコードは [zlibライセンス](LICENSE)（SPDX ID `Zlib`）で配布します。OpenVRとMinHookのライセンスは [licenses](licenses/) にあります。
