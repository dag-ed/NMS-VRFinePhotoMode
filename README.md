# No Man’s Sky VR Photo Mode

Steam Frame／SteamVR向けのフォトモードMODです。ゲーム内シャッターで単眼の写真を撮影でき、初期設定は2560×1440です。Windows Steam版の対応ビルドは [stock_builds.py](research/vr_photo/stock_builds.py) を参照してください。

- フォトモードの時間停止と再開を、非VR版と同じゲーム本体の判定に合わせます。
- VRのマスクと周辺減光を撮影時に除き、ゲームの設定に従って水面・雲・屈折・光芒を描画します。
- 撮影枠とグリフ・銀河名の写し込みを個別に切り替えられます。
- Steam Frameの左十字キー下の長押しでフォトモードに入り、基地写真も単眼で保存できます。

## ソースからのビルド

64ビットPython 3.11、NMS.py（nmspy）185034.0、pyMHF 0.2.5、cyminhook 0.1.6、Pillow 11.3.0、psutil 5.9.8を使用します。ネイティブ部分のビルドには Visual Studio 2022 Build Tools、OpenVRのヘッダー、MinHookが必要です。描画素材の生成には SPIR-V Tools を使います。

1. 対応するゲームをSteamでインストールし、パイプラインとシェーダーを手元に展開します。必要なファイルとハッシュは [描画素材のビルドスクリプト](research/build_stock_photo_effects.py) に定義されています。同スクリプトに入力ディレクトリ、出力先 `build/stock-effects-mod-186686`、SPIR-V Toolsのディレクトリを順に渡します。
2. [グリフ素材のビルドスクリプト](research/prepare_vr_address_assets.py) に、ゲームの `GAMEDATA/PCBANKS` とHGPAKtoolの実行ファイルを渡します。
3. [ネイティブビルドスクリプト](native/) の参照先にOpenVRとMinHookを用意し、`build_photo_button.cmd`、`build_photo_frame.cmd`、`build_vr_chest_armour.cmd` を実行します。
4. `python research/package_vr_photo.py --chest-armour` でローカル導入用ZIPを作成します。導入と撮影設定は [Windowsでの導入手順](research/README-stock-photo.md) を参照してください。

ゲームの素材と生成済みの配布ZIPは各自の環境で用意します。
