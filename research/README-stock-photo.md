# No Man’s Sky SteamVR 撮影版

Windows Steam版・内部ビルド186923用です。マルチプレイ設定のオン・オフにかかわらず、VRフォトモードでゲーム内シャッターを使えます。時間停止と再開は非VR版と同じゲーム本体の判定に従います。

操作と設定の詳細は [フォトモードの操作と設定](Photo-Settings.md) を参照してください。

## WindowsへのPython導入

この配布版はWindows x64向けの標準CPython 3.13を使います。既に入っている場合は、手順3で確認してMODの導入へ進めます。

1. [Python公式ダウンロードページ](https://www.python.org/downloads/windows/) から **Python install manager** をダウンロードし、開いてインストールします。
2. PowerShellを新しく開き、Python 3.13のx64版を入れます。

   ```powershell
   pymanager install 3.13-64
   ```

3. 次のコマンドで `Python 3.13.x` と `64 bit (AMD64)` が表示されることを確認します。

   ```powershell
   py -3.13 -VV
   ```

別バージョンのPythonも併用できます。`pymanager` や `py` が見つからない場合は [Python公式のトラブルシューティング](https://docs.python.org/3/using/windows.html#troubleshooting) を参照してください。

## WindowsでのMOD導入

1. ゲームを終了し、配布ZIPを専用フォルダーに展開します。
2. 展開先の `Install.cmd` をダブルクリックします。依存関係とゲーム由来の素材が準備され、Steamの起動オプションがクリップボードに入ります。
3. Steamのゲームプロパティの「起動オプション」に貼り付け、SteamVRで起動します。手動でコピーする場合は、セットアップのウィンドウに表示されたオプションを使えます。起動記録は展開先の `vr_photo/logs` に残ります。

ゲームのインストール先を自動検出できない場合は、展開先で次を実行します。

```powershell
py -3.13 setup_photo.py --game "D:\SteamLibrary\steamapps\common\No Man's Sky" --copy-launch-option
```

Python 3.11を使う旧版から更新する場合も、新版の `Install.cmd` を実行してSteamの起動オプションを貼り直します。新版の専用環境は `.venv-3.13` に作成されます。

既存のローカル開発ZIPを使う場合は、準備済みの `NMSVR_PhotoStockEffects_186686.completed` フォルダーをゲームの `GAMEDATA` に置き、撮影用のPython環境で `start_steam_photo.py` を指定します。

## ライセンス

MOD本体のコードはzlibライセンス（SPDX ID `Zlib`）で配布します。展開先の `LICENSE` に本文があり、`licenses` にOpenVRとMinHookのライセンスがあります。
