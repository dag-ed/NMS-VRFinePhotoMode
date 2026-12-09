# No Man’s Sky VR Photo Mode ASI版の導入

[English](install-asi.en.md)

Windows Steam版7.16（内部ビルド187408）が対象です。確認したローダーは、ゲーム起動時にプラグインを初期化する Ultimate ASI Loader v10.0.5のx64版です。撮影MODのDLL版とASI版は、同じゲーム環境で片方を選んでください。 [Ultimate ASI Loader v10.0.5](https://github.com/ThirteenAG/Ultimate-ASI-Loader/releases/tag/v10.0.5)

## ゲームが更新されたとき

セットアップはゲーム本体のバージョンを確認します。ファイル内のセクション位置やWindowsで読み込む基準アドレスだけが変わったと確認できれば、同じ撮影MODを使えます。

純正の描画素材だけが変更された場合も照合します。撮影に必要な素材が対応外の場合は撮影を停止し、確認結果を表示します。

導入済みの環境でゲームを更新すると、最初の起動は撮影MODを一時停止して、別プロセスで確認します。結果はWindowsのダイアログに表示されます。対応できた場合は、ゲームを閉じてSteamからもう一度起動してください。ゲーム内部の関数の相対位置、命令、描画素材が変わった場合は、そのゲームビルドに対応した配布版が必要です。撮影設定は次のセットアップに引き継げます。

## 導入と更新

1. ゲームを終了します。既存のASIローダーが、ゲームの起動時に `Binaries/scripts` 内のプラグインを読み込めることを確認します。ローダーの起動タイミング設定は既定値で使えます。
2. すでにRust版を使っている場合は、`Binaries/NMSVR_FinePhotoMode_Rust/vr_photo/photo_settings.json` を展開先とは別の場所へコピーします。RustのDLL版から切り替えるときは、撮影MODが配置した `Binaries/xinput9_1_0.dll` をゲームフォルダーの外へ移します。他のMODやASIローダーが配置したDLLはそのまま使います。
3. ASI版ZIP内の `NMSVR_FinePhotoMode_Rust` フォルダーを `NMS.exe` がある `Binaries` へ展開します。保存した設定があれば、`vr_photo/photo_settings.json` に戻します。
4. `Install.cmd` を実行します。ゲームから撮影用の素材を生成し、`Binaries/scripts/NMSVR_FinePhotoMode.asi` を配置します。
5. SteamからVRで起動します。

セットアップを中断した場合は、ゲームを閉じて同じZIPの `Install.cmd` を再実行してください。セットアップは中断した入れ替えを復旧してから、現在のゲームとの互換性を確認します。撮影設定は引き継がれます。

### Rust版より前の版から切り替える場合

- 旧DLL版では `Binaries/NMSVR_FinePhotoMode_DLL/vr_photo/photo_settings.json` を保存します。この旧版が配置した `Binaries/xinput9_1_0.dll` と `GAMEDATA/MODS/NMSVR_FinePhotoMode_DLL` をゲームフォルダーの外へ移します。
- 旧ランチャー版では、展開先の `vr_photo/photo_settings.json` を保存し、Steamの起動オプションから旧ランチャーの指定を外します。`GAMEDATA/MODS/NMSVR_PhotoStockEffects_186686` が残っていれば、ゲームフォルダーの外へ移します。

その後、ASI版を展開し、保存した設定を新しい `vr_photo/photo_settings.json` に戻してから `Install.cmd` を実行します。

## 撮影と設定

ゲーム内のフォトモードと基地コンピューターのシャッターを使います。解像度を変更すると、次回のVR起動時に撮影用の素材が自動で更新されます。 [操作と設定](Photo-Settings.md)

併用できるかは、各MODが変更するゲーム内の処理や素材によります。同じ関数や描画素材を変更する組み合わせは個別に確認してください。

## 取り外しとDLL版への切り替え

ゲームを終了し、撮影MODが配置した `Binaries/scripts/NMSVR_FinePhotoMode.asi` を取り外します。撮影MODを完全に取り外す場合は `Binaries/NMSVR_FinePhotoMode_Rust` と `GAMEDATA/MODS/NMSVR_FinePhotoMode_Rust` も取り外します。

DLL版へ切り替えるには、先に `Binaries/xinput9_1_0.dll` の配置先を空けます。ASIローダーがこの場所を使っている場合は、ローダーを取り外すか、他のMODも動作する対応ファイル名に配置し直してください。その後、設定をバックアップしてDLL版ZIPを展開し、設定を戻してから `Install.cmd` を実行します。

配布ZIPにはMOD本体の `LICENSE` と、依存ライブラリのライセンスを収録した `licenses` フォルダーが入っています。
