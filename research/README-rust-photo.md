# No Man’s Sky VR Photo Mode Rust版

Windows Steam版の内部ビルド186923に対応します。セットアップとゲーム内処理はネイティブで動作します。Steam Frameで長押しによる入場とゲーム内撮影を確認済みです。

## 導入・更新

1. ゲームを終了し、Steamでローカルファイルを開きます。
2. ZIP内の `NMSVR_FinePhotoMode_Rust` フォルダーを `NMS.exe` がある `Binaries` へ展開します。
3. フォルダー内の `Install.cmd` を実行します。必要な描画素材とグリフをインストール済みのゲームから生成し、起動DLLを配置します。
4. Steamの「プレイ」からVRで起動します。Pythonや追加のSteam起動オプションは不要です。

旧DLL版から移行する場合は、設定ファイルを保存し、その版で導入した `Binaries/xinput9_1_0.dll` と `GAMEDATA/MODS/NMSVR_FinePhotoMode_DLL` をゲームフォルダーの外に退避してください。設定はRust版フォルダーの `vr_photo/photo_settings.json` に引き継げます。他のMODが同名DLLを使用している場合、セットアップはそこで止まります。

Rust版の更新時は同じフォルダーへ展開し、保存した設定を戻してからセットアップを再実行します。途中で中断した場合は、ゲームを閉じた状態でセットアップをもう一度実行してください。

## 撮影と設定

ゲーム内のフォトモードと基地コンピューターのシャッターを使います。撮影幅・高さの既定値は非VR版の解像度設定に従います。解像度を変えたらゲームを閉じてセットアップを再実行してください。画角、枠、グリフ、長押しは設定ファイルで調整します。 [操作と設定](Photo-Settings.md)

## 取り外し

ゲームを終了し、このセットアップが配置した `Binaries/xinput9_1_0.dll`、`Binaries/NMSVR_FinePhotoMode_Rust`、`GAMEDATA/MODS/NMSVR_FinePhotoMode_Rust` を取り外します。旧版へ戻す場合は、退避した旧版のファイルを元の場所に戻します。

MOD本体のライセンスは [LICENSE](LICENSE) に、依存ライブラリのライセンスは `licenses` にあります。
