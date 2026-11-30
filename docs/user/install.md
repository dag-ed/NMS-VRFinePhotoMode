# No Man’s Sky VR Photo Mode Rust版

Windows Steam版の内部ビルド186923に対応します。セットアップとゲーム内処理はネイティブで動作します。Steam Frameで長押しによる入場とゲーム内撮影を確認済みです。

## 新規導入

1. ゲームを終了し、Steamでローカルファイルを開きます。
2. ZIP内の `NMSVR_FinePhotoMode_Rust` フォルダーを `NMS.exe` がある `Binaries` へ展開します。
3. フォルダー内の `Install.cmd` を実行します。必要な描画素材とグリフをインストール済みのゲームから生成し、起動DLLを配置します。
4. Steamの「プレイ」からVRで起動します。Pythonや追加のSteam起動オプションは不要です。

## 旧DLL版からの移行

1. ゲームを終了し、旧DLL版の `Binaries/NMSVR_FinePhotoMode_DLL/vr_photo/photo_settings.json` を保存します。
2. 旧DLL版が配置した `Binaries/xinput9_1_0.dll` と `GAMEDATA/MODS/NMSVR_FinePhotoMode_DLL` をゲームフォルダーの外に退避します。他のMODが同名のDLLを使用している場合は、既存のDLLを保護するためにセットアップが停止します。
3. Rust版のZIPを展開し、保存した設定ファイルをRust版フォルダーの `vr_photo/photo_settings.json` に戻してから `Install.cmd` を実行します。

## Rust版の更新

配布ZIPの `photo-proxy.dll` と `photo-proxy.sha256` は同じZIPから展開してください。セットアップは中断した更新を先に復旧し、新しいDLLのSHA-256を照合します。チェックサムが欠けているか一致しない場合は差し替え前に終了するので、ZIP一式を展開し直してください。

ゲームを終了し、現在の `vr_photo/photo_settings.json` を保存してから同じフォルダーに更新ZIPを展開します。保存した設定を戻して `Install.cmd` を再実行してください。途中で中断した場合も、ゲームを閉じてセットアップを再実行します。

## 撮影と設定

ゲーム内のフォトモードと基地コンピューターのシャッターを使います。`vr_photo/photo_settings.json` で解像度、画角、撮影枠、グリフ、長押しを調整できます。解像度を変更した場合は、次回のVR起動時に必要な描画素材が自動で更新されます。項目ごとの反映方法と設定例は [操作と設定](Photo-Settings.md) を参照してください。

撮影用の描画処理が準備中、または前の写真を処理中というSteamVRの通知が出たら、少し待ってから再度シャッターを押してください。ゲーム側の保存が終了せず、案内が続く場合はゲームを再起動してください。

## 取り外し

ゲームを終了し、このセットアップが配置した `Binaries/xinput9_1_0.dll`、`Binaries/NMSVR_FinePhotoMode_Rust`、`GAMEDATA/MODS/NMSVR_FinePhotoMode_Rust` を取り外します。旧版へ戻す場合は、退避した旧版のファイルを元の場所に戻します。

配布ZIPにはMOD本体の `LICENSE` と、依存ライブラリのライセンスを収録した `licenses` フォルダーが入っています。
