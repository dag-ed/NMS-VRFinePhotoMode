# 起動と配布構成

## ビルドの識別

SteamのBuild ID、ゲーム内のバージョン表示、NMS.exeの内部ビルド、MODの `v0.*` タグは別の識別子。実行時フックの選択に使うのは実行ファイルのSHA-256。7.14の初期検証はSteam Build ID `26540391`／内部ビルド `185034`。現行のセットアップは内部ビルド `186923` のハッシュを要求する。現行の描画素材ビルダーには対象のゲーム素材としてSteam Build ID `26918301` が記載されている。

`launch.py` は185034と `STOCK_RENDERERS` のハッシュに対応し、描画入口・キュー投入の戻り位置・読み戻し位置・撮影寸法の専用シーンを使えるかを切り替える。古い `stock_effects_186686.py` というファイル名も、ロード時のハッシュと選択されたプロファイルを確認すれば現行186923の経路をたどれる。ゲーム更新後は、実行ファイルとフックの前後、素材の入力ハッシュと生成結果をそれぞれ比較する。 [ビルド対応表](../vr_photo/stock_builds.py) · [ローダー](../vr_photo/launch.py) · [メディア生成](../build_stock_photo_effects.py)

## Steamからの通常起動

1. Steamの起動オプションが展開先の `pythonw.exe` と `start_steam_photo.py` に `%command%` を渡す。実行ファイルの引数から `NMS.exe` と `Binaries`、同じインストールの `GAMEDATA` を確認する。開発環境の `steam_photo_release.txt` がある場合は、指定した展開版をその入口から読み込む。
2. `-hmdenable=1` または `-hmdenable 1` でVR起動を見分ける。非VRではゲーム本体の終了を待つ。VRでは既定の起動猶予のあと `launch.py` を別プロセスで実行する。ローダーは単一のNMSプロセスと実行ファイルの一致を確認し、NMS.pyとpyMHFの `load_mod_file` で対応プロファイルを読み込む。
3. 通常配布は `--stock-effects` を選ぶ。パッケージ内の `stock_effects_186686.py` は `vr_chest_profile.py` の入口で、実際の撮影クラスは `stock_effects_base.py` に入る。入口は撮影クラスを継承し、対応ビルドで胸部プレートのDLLを読み込む。開発ツリーと配布先では、同じファイル名が指す内容を確認する。
4. 現行186923の `--stock-effects` はプレイヤーのマルチプレイ設定が有効でも起動できる。旧ビルドや診断プロファイルにはMXMLの `Multiplayer=false` を要求するローダー側の条件があり、NMS.pyの共通制限として扱うと現行経路を見失う。時間停止そのものはゲーム本体が判定する。 [Steamランチャー](../start_steam_photo.py) · [プロファイル](../vr_chest_profile.py) · [梱包](../package_vr_photo.py)

## 画像素材の適用と復帰

通常配布では `GAMEDATA/NMSVR_PhotoStockEffects_186686.completed` を保管場所にする。VR起動中だけ `GAMEDATA/MODS/` の下へ移し、ビルドと素材の照合後に指定寸法の撮影パイプラインと基地用パイプラインを生成する。ゲームの終了時に生成したパイプラインを片付け、素材一式を `.completed` に戻す。次回のVR起動でも使える。初期の比較には `.nextVR` を使う一回限りの試験版があった。通常プロファイルはクライアントの `VRVignetteStrength` を保ったまま撮影側で補正する。

ランチャーの固定ファイル名、全ファイルの照合、排他ロックで、別の試験版や二重起動の混入を見分ける。強制終了後に `MODS` に残った素材は起動時に回収を試みる。生成物は元のパイプラインから再生成した内容と一致するものを除去する。利用者が加工したファイル、競合する試験版、旧版で生成した内容の違うパイプラインは自動回収の対象から外れるため、起動が止まった場合は起動ログと残留ファイルを照合する。 [ランチャーの素材管理](../start_steam_photo.py) · [生成物の検証](../build_sized_photo_pipeline.py)

撮影時の12グリフの値と銀河名は、すでに実行中のゲームの現在地とローカライズ処理から取得している。文字と記号を保存バッファに合成するためのフォント・アトラスは、インストール時にゲームの実データから生成する。ゲームのUIを直接描かせる場合は、標準シャッターがUIを外す経路と、単眼の保存バッファに描く位置・寸法を調べ直す必要がある。

撮影用には、元の描画構成とSPIR-Vを基に撮影分岐と実寸のレンダーターゲットを作る。NMS起動前にMODの資産として公開し、撮影時のフックから利用する。実行時フックはNMSの起動後に読み込まれるため、描画初期化後に置き換える方式に変えるには、資産の再登録やGPU側の同期・寿命を再検証する必要がある。 [位置情報の取得と合成](../vr_photo/photo_address.py) · [シェーダー生成](../build_stock_photo_effects.py) · [撮影用シーン生成](../build_sized_photo_pipeline.py)

## データMODと実行時フック

7.14のデータMOD試作ではHGPAKtoolで資産を抽出し、MBINCompilerでMBINを編集可能な形式へ変換し、必要な値だけ変えてゲームのMODディレクトリから上書きした。再変換後に対象以外のプロパティも照合する構成。カメラ初期位置、入力割り当て、アップロード用寸法はこの方法で比較できた。 [データMODの試作ビルダー](../../build_probes.py)

現行版のシャッター、停止判定、非同期の描画命令とGPU読み戻し、SteamVRの入力は、実行時のタイミングと状態を扱うためPythonとネイティブDLLのフックを使う。描画側は元のVRパイプラインを基にした撮影分岐を加える。従来のMXML／MBIN編集で変更できる設定と、ゲーム中の処理を差し替えるフックの境界は、調査対象の入口で判断する。

## 初回セットアップと梱包

- 配布ZIPにはPythonのコード、`photo_frame.dll`、`photo_button.dll`、`vr_chest_armour.dll`、設定・導入文書・ライセンスが入る。プロジェクト本体はzlibライセンス。OpenVRとMinHookのライセンスを添付する。ゲームのシェーダー、フォント、グリフ、抽出済みパイプラインはインストール先のゲーム素材を入力に生成する。 [梱包ファイル表](../package_vr_photo.py) · [ライセンス](../../LICENSE)
- 配布版の `Install.cmd` は、展開先からセットアップを呼び、Steamの起動オプションをコピーする。`setup_photo.py` はSteamのレジストリとライブラリ情報、アプリのマニフェストからインストールを見つける。候補が一つに決まらない場合は `--game` が使える。対応実行ファイルを確認し、専用 `.venv-3.13` に固定依存を導入する。HGPAKtoolで必要なゲーム素材だけを抽出し、生成ファイルのハッシュを確認して配置する。既設の描画素材は同じ内容を照合して再利用する。 [インストール入口](../Install.cmd) · [初回セットアップ](../setup_photo.py) · [依存一覧](../../requirements.txt)
- ビルド側はWindows x64版の標準CPython 3.13とVisual Studio 2022のx64ツールチェーンを使う。OpenVR 2.15.6のヘッダーはハッシュで固定し、MinHookのヘッダーとライブラリは固定バージョンのcyminhook wheelから取得する。pyMHF 0.2.5のインポート時に生じる対話コンソール初期化は専用仮想環境の読み込みガードで抑える。SPIR-Vの対応箇所はPythonで処理し、配布ビルドと初回セットアップにVulkan SDKを要求しない。 [配布ビルド](../../build_release.py) · [仮想環境](../photo_environment.py)
- ゲームを置かない環境でもDLLのコンパイル、入力状態機械のテスト、ZIPの空フォルダーへの展開、収録ファイルの一致、主要DLLのロードを確認できる。ゲーム資産からの再生成と再セットアップも、実インストールを入力にして検証用の配置先で照合した。GitHub Actionsは同じビルダーを使い、バージョンタグではその実行の成果物をリリースに添付する。 [GitHub Actions](../../.github/workflows/build-windows.yml) · [配布手順](../../CONTRIBUTING.md)

## Python 3.13への移行

旧版はWindows x64のPython 3.11を使う。3.11のセキュリティ修正は2027年10月まで予定されているが、Python公式のWindows用バイナリ配布は3.11.9で終了した。3.13は2029年10月までセキュリティサポートが予定され、2026年11月29日の公式Windows配布一覧で `3.13-64` は3.13.17を指す。新しい環境は旧版の `.venv` と別に作り、Steamの起動オプションを更新して切り替える。 [Pythonのサポート表](https://devguide.python.org/versions/) · [Python 3.11の配布方針](https://www.python.org/downloads/release/python-31118/) · [公式Windows配布一覧](https://www.python.org/ftp/python/index-windows.json)

CPython 3.13.17 x64では固定依存をWindowsのwheelだけで導入でき、既存テスト28件と配布ZIPビルドが通った。ZIPを展開した検証先で実ゲームの素材から描画資産を生成し、セットアップと起動オプションの出力を確認した。別途、テスト用プロセスで `pyrun-injected` による3.13の起動とpyMHF・NMS.pyのインポートを確認した。3.13でのVRゲーム内撮影は未検証。

3.14.10 x64では、pyMHF 0.2.5が `pymem[speed]` 経由で要求する `regex==2024.9.11` にCPython 3.14用wheelがなく、同じ方法で依存を導入できなかった。対応版を再検討するときは依存のメタデータに加え、ネイティブ拡張のwheel、ZIPからのセットアップ、VRゲーム内でのロードと撮影を確認する。 [pyMHF](https://pypi.org/project/pymhf/0.2.5/) · [PyMem](https://pypi.org/project/Pymem/1.14.0/) · [regexの配布ファイル](https://pypi.org/project/regex/2024.9.11/#files)
