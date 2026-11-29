# No Man’s Sky VR Photo Mode DLL版

Windows Steam版の内部ビルド186923向けです。専用Pythonと依存ライブラリを同梱しています。セットアップ後はSteamの通常のVR起動で使えます。

1. ゲームを終了し、Steamのローカルファイルを開きます。ZIP内の `NMSVR_FinePhotoMode_DLL` フォルダーを `NMS.exe` がある `Binaries` に置きます。
2. `NMSVR_FinePhotoMode_DLL` 内の `Install.cmd` を開きます。ゲームの素材から撮影用のファイルを準備し、`Binaries` に起動用DLLを配置します。
3. Steamの「プレイ」からVR版を起動します。ランチャー版から切り替える場合は、Steamのゲームプロパティで撮影MOD用の旧起動オプションを外します。

`vr_photo/photo_settings.json` で撮影設定を変更できます。撮影解像度は既定で非VR版の解像度設定を使います。解像度を変更したときは、ゲームを閉じてから `Install.cmd` を再実行してください。 [フォトモードの操作と設定](Photo-Settings.md)

Steam Frame実機と仮想HMDで、ゲーム内シャッターと写真の保存を確認しています。仮想TouchのY長押しでログメニューが開いた場合は、メニューとフォトモードを閉じ、入り直してください。

`Binaries/xinput9_1_0.dll` を別のMODが使用している場合、セットアップは中止します。アンインストールするときはゲームを終了し、このセットアップで配置した `Binaries/xinput9_1_0.dll`、`Binaries/NMSVR_FinePhotoMode_DLL`、`GAMEDATA/MODS/NMSVR_FinePhotoMode_DLL` を取り除きます。更新時は設定ファイルを保存したうえで旧版を取り外し、新版のセットアップ前に設定ファイルを戻します。起動の記録は `Binaries/NMSVR_FinePhotoMode_DLL/vr_photo/logs` に残ります。

MOD本体はzlibライセンスです。Pythonのライセンスは `runtime/LICENSE.txt` にあります。
