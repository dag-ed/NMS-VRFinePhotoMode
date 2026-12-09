# No Man’s Sky VR Photo Mode の導入

[English](install.en.md)

Windows Steam版7.16（内部ビルド187408）に対応します。

すでに導入済みの場合は、撮影設定のバックアップと復元を含む更新手順に従ってください。 [更新の手順](#更新)

ASI版から切り替えるときは、ゲームを終了してこのMODの `Binaries/scripts/NMSVR_FinePhotoMode.asi` をゲームフォルダーの外へ移します。ASIローダーが `Binaries/xinput9_1_0.dll` を使っている場合は、ローダーを取り外すか、他のMODも動作する対応ファイル名に配置し直してから、以下の更新手順に進みます。

## 新規導入

1. ゲームを終了し、Steamでローカルファイルを開きます。
2. ZIP内の `NMSVR_FinePhotoMode_Rust` フォルダーを `NMS.exe` がある `Binaries` へ展開します。
3. フォルダー内の `Install.cmd` を実行します。必要な描画素材とグリフをインストール済みのゲームから生成し、起動DLLを配置します。
4. Steamの「プレイ」からVRで起動します。

## ゲームが更新されたとき

セットアップはゲーム本体のバージョンを確認します。ファイル内のセクション位置やWindowsで読み込む基準アドレスだけが変わったと確認できれば、同じ撮影MODを使えます。

純正の描画素材だけが変更された場合も照合します。撮影に必要な素材が対応外の場合は撮影を停止し、確認結果を表示します。

導入済みの環境でゲームを更新すると、最初の起動は撮影MODを一時停止して、別プロセスで確認します。結果はWindowsのダイアログに表示されます。対応できた場合は、ゲームを閉じてSteamからもう一度起動してください。ゲーム内部の関数の相対位置、命令、描画素材が変わった場合は、そのゲームビルドに対応した配布版が必要です。撮影設定は次のセットアップに引き継げます。

## 更新

1. ゲームを終了し、現在の `Binaries/NMSVR_FinePhotoMode_Rust/vr_photo/photo_settings.json` を展開先とは別の場所へコピーします。コピーはセットアップが成功するまで残します。
2. 更新ZIP内の `NMSVR_FinePhotoMode_Rust` を `Binaries` に上書き展開し、保存しておいた設定ファイルを元の場所に戻します。
3. `Install.cmd` を実行します。途中で中断した場合は、ゲームを閉じて同じZIPの `Install.cmd` を再実行してください。セットアップは中断した入れ替えを復旧してから、現在のゲームとの互換性を確認します。撮影設定は引き継がれます。

セットアップが `photo-proxy.sha256` の読み取りエラーやチェックサムの不一致を報告した場合は、先に設定のコピーを確認します。コピーがなく現在の設定ファイルがある場合は、展開前に別の場所へコピーしてください。その後、同じ配布ZIPから一式を展開し直し、コピーがあれば設定を元の場所に再度戻してから `Install.cmd` を実行します。同名のDLLを使う別のMODがある場合は、既存のDLLを保護するためにセットアップが停止します。

### 旧DLL版から更新する場合

ゲームを終了し、`Binaries/NMSVR_FinePhotoMode_DLL/vr_photo/photo_settings.json` を保存します。旧版が配置した `Binaries/xinput9_1_0.dll` と `GAMEDATA/MODS/NMSVR_FinePhotoMode_DLL` をゲームフォルダーの外に退避してから新しいZIPを展開し、設定を `Binaries/NMSVR_FinePhotoMode_Rust/vr_photo/photo_settings.json` に戻して `Install.cmd` を実行します。

### 旧ランチャー版から更新する場合

1. ゲームを終了し、旧ランチャーの展開先にある `vr_photo/photo_settings.json` を保存します。
2. Steamのゲームプロパティで、このMODの旧ランチャーを指定した起動オプションを外します。`GAMEDATA/MODS/NMSVR_PhotoStockEffects_186686` が残っている場合は、ゲームフォルダーの外に退避します。
3. 新しいZIPを展開し、保存した設定を `Binaries/NMSVR_FinePhotoMode_Rust/vr_photo/photo_settings.json` に戻してから `Install.cmd` を実行します。

## 撮影と設定

ゲーム内のフォトモードと基地コンピューターのシャッターを使います。`vr_photo/photo_settings.json` で解像度、画角、撮影枠、グリフ、長押しを調整できます。解像度を変更した場合は、次回のVR起動時に必要な描画素材が自動で更新されます。項目ごとの反映方法と設定例は [操作と設定](Photo-Settings.md) を参照してください。

撮影用の描画処理が準備中、または前の写真を処理中というSteamVRの通知が出たら、少し待ってから再度シャッターを押してください。ゲーム側の保存が終了せず、案内が続く場合はゲームを再起動してください。

## 取り外し

ゲームを終了し、このセットアップが配置した `Binaries/xinput9_1_0.dll`、`Binaries/NMSVR_FinePhotoMode_Rust`、`GAMEDATA/MODS/NMSVR_FinePhotoMode_Rust` を取り外します。旧版へ戻す場合は、退避した旧版のファイルを元の場所に戻します。

配布ZIPにはMOD本体の `LICENSE` と、依存ライブラリのライセンスを収録した `licenses` フォルダーが入っています。
