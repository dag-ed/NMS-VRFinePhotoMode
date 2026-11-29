# No Man’s Sky SteamVR 撮影版

Windows Steam版・内部ビルド186923用です。マルチプレイ設定のオン・オフにかかわらず、VRフォトモードでゲーム内シャッターを使えます。時間停止と再開は非VR版と同じゲーム本体の判定に従います。

## 操作

- 徒歩または宇宙船で、Steam Frameの左十字キー下を約0.55秒押し続けるとフォトモードに入ります。短く押して離すとクイックメニューが開きます。左十字キー下をクイックメニューに割り当てた標準配列に対応します。
- Quest Touchでは左Yを約0.55秒押し続けるとフォトモードに入り、短く押して離すと標準のポーズメニューが開きます。SteamVRがTouchとして認識し、左Yがポーズメニューに割り当てられている場合に有効です。
- カメラの移動中と設定の編集中は自分の全身モデルを表示し、退出時に通常のVR設定に戻します。
- 基地コンピューターの「スクリーンショットを撮る」では、基地カメラで決めた構図を16:9の単眼で撮影します。基地プレビューはゲーム標準の640×360で保存されます。既存の基地写真を更新するには基地コンピューターで撮り直してください。
- Yでメニューを隠すと撮影枠が消え、その状態で撮った写真ではグリフと銀河名も省かれます。メニューや枠は保存写真に入りません。撮影後はゲーム標準のスクリーンショットの保存先で確認できます。
- `vr_photo/photo_settings.json` の `show_frame` と `include_glyphs` で枠とグリフを個別に無効化できます。次のフォトモード入場時に反映します。長押しを使わない場合は、`enable_photo_shortcut` を `false` にしてゲームを再起動します。

## 撮影解像度と画角

展開先の `vr_photo/photo_settings.json` で変更します。次回ゲームを起動したときに、保存写真と撮影枠に反映されます。

| 設定 | 動作 |
| --- | --- |
| `resolution_mode` | `"desktop"` が配布時の既定値です。非VR版のグラフィック設定 `TKGRAPHICSSETTINGS.MXML` にある幅・高さを使います。`"custom"` では `width` と `height` を使います。この項目がない旧設定も、保存済みの幅・高さを使います。 |
| `width`、`height` | 手動指定と、非VRの解像度を読み取れない場合の予備値です。既定の予備値は2560×1440です。各辺は1〜8192、総画素数は16,777,216以下です。 |
| `vertical_fov` | 垂直画角を1〜150度の範囲で指定します。既定は60度です。横方向の画角は出力の縦横比に合わせて変わります。 |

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
