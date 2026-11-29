# No Man’s Sky VR Photo Mode

SteamVR向けのフォトモードMODです。ゲーム内シャッターで単眼の写真を撮影できます。撮影解像度は既定で非VR版の解像度設定に従い、幅・高さと垂直画角を設定ファイルで調整できます。配布ZIPはWindows Steam版の内部ビルド186923に対応します。

- フォトモードの時間停止と再開を、非VR版と同じゲーム本体の判定に合わせます。
- VRのマスクと周辺減光を撮影時に除き、ゲームの設定に従って水面・雲・屈折・光芒を描画します。
- 撮影枠とグリフ・銀河名の写し込みを個別に切り替えられます。
- Steam Frameの左十字キー下、Quest Touchの左Yの長押しでフォトモードに入れます。基地写真も単眼で保存できます。

## インストール

1. GitHubの **Releases** で目的のバージョンを開き、Assetsの `NMSVR_FinePhotoMode_Windows.zip` をダウンロードして展開します。
2. ゲームを終了します。Windows用64ビットPython 3.11で、展開先から `py -3.11 setup_photo.py` を実行します。依存関係を専用の仮想環境にセットアップし、Steamのゲームデータから素材を生成します。
3. セットアップが表示した起動オプションをSteamのゲームプロパティへ貼り付け、SteamVRでゲームを起動します。

Steamのインストールを自動で見つけられない場合は、`--game` にゲームのフォルダーを指定します。操作や設定の詳細は [導入手順](research/README-stock-photo.md) にあります。

## ライセンス

MOD本体のコードは [zlibライセンス](LICENSE)（SPDX ID `Zlib`）で配布します。OpenVRとMinHookのライセンスは [licenses](licenses/) にあります。
