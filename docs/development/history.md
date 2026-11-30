# 初期調査と設計の経緯

ここでは旧版の実装と、当時のゲームビルドでの検証を記録する。現行版の手順は [起動と配布構成](runtime.md) と [検証手順](verification.md) を参照する。

## 旧版のソースと検証用ツール

Rust移植をマージした時点のコミット `cc7fd56` に、Pythonランチャー、同梱PythonのDLL版、C++試作、素材生成スクリプトと旧テストを保存している。過去の調査を再現する場合は、そのコミットのチェックアウトと当時の対応ゲームビルドを使う。 [旧版を含むソースツリー](https://github.com/dag-ed/NMS-VRFinePhotoMode/tree/cc7fd56c9650451f004cb21feeb27f3bf79a8d73)

移植時は旧版と現行実装の原型を比較し、SPIR-Vなど7ファイルのバイト列、撮影用と基地用のXML、グリフPNG、3種のフォントを照合した。当時の比較にはRustの出力、旧版の描画素材、グリフ素材、幅と高さを渡す。 [比較スクリプト](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/check_rust_assets.py) · [描画素材](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/build_stock_photo_effects.py) · [グリフ素材](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/prepare_vr_address_assets.py)

### 旧版の診断ログ

旧版の `vr_photo/logs` にSteamランチャーとpyMHFの記録があった。`Photo target size`、`Sized photo scene`、`Photo dispatch entered/finished`、`Stock photo readback`、`Photo Combine readback`、`Stock shutter scene variables` は、入場・対象の描画・保存前の状態を順に追う目印だった。基地写真は `Base thumbnail mono`、水面診断は `Water diagnostic shutter` のチケットを使った。

旧診断画像では、アルファに目印を付けたRGBA16Fの読み戻しから、明るさの比較画像を生成した。テスト用のファイアウォール設定には当時のSteamライブラリの固定パスを使っていた。 [明るさの比較スクリプト](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/compare_brightness.py) · [当時のネットワーク隔離スクリプト](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/Photo-Network.ps1)

## 7.14の非VR基準

内部185034、Steam Build ID 26540391の検証用クリエイティブセーブを使用した。非VRのソロ・徒歩で、標準フォトモードに入る前は停止要求と世界更新の停止判定がともに0、撮影状態では1、通常プレイに戻ると0だった。追試の有効サンプル3,080件のうち、撮影状態の連続1,304件で両方が1だった。同じ位置から32秒間隔でゲーム標準の2560×1440 JPEGを2枚保存し、人物・船・背景は同じ配置だった。RGBの平均絶対差は8ビットの255段階で1.28、1.18、1.55。雲や粒子などの個別の停止まで判定できる測定ではない。

この検証でクイックメニューのリモート入力に反応しなかったため、隔離セッションで徒歩の `Quick_Menu` をホイール下にし、即時UI入力を一時的に有効にした。非VRの撮影が終わると `save_guard.py restore` で入力、マルチプレイと通常セーブを戻し、更新前とファイルごとのハッシュを照合した。元の記録は作業環境の `PLAN.md` と `build/desktop-photo-solo-714-04.csv`。 [7.14観測ツール](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/Observe-Photo.ps1) · [セーブと入力の復元](../../tools/save/save_guard.py)

## データMODだけでの試作

7.14のゲームデータには `PhotoMode_PauseApplication` の項目があったが外部入力IDが空で、標準のカメラ移動アクションセットに登録がなかった。左バンパーで停止を試すため、`GCACTIONSETS` と `GCINPUTACTIONINFO` の対応を変える試験版を作った。旧標準シャッターの範囲では撮影と位置コピーの入力照会は特定できたが、停止アクションの実効性は確定しなかった。

カメラと画像サイズも個別に試作した。`PhotoModeVRFPOffset.X` の変更は初期視点への影響を見るため、`ScreenshotForUploadWidth/Height` はアップロード用の寸法が通常写真と共有されるか確かめるための試作。非VRでは `CharacterUnarmedCam.OffsetX` を+0.8から−0.8へ変更し、通常プレイから視点が変わって手前の人物が隠していた船体側面が見えることを確認した。3点の水平変位は人物のリング859 px、船体の標識176 px、遠方の植物22 px。部位による差と遮蔽の変化は、画面の単純な横ずらしと視点の移動を区別するのに使える。撮影間に照明と待機姿勢の差があったので、対応位置は正規化相互相関で比較した。 [試作ビルダー](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/build_probes.py) · [対応位置の測定](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/measure_parallax.py)

## 標準シャッター、カメラノード、投影

7.14の独自SDR PNG出力と姿勢の試作では `output`、`lock_first_shot`、`local_offset` を使った。後のランチャーでは、起動前に解決した寸法を可変名の `PIPELINES/NMSVR_PHOTO_<幅>X<高さ>.BIN` と子プロセスの `NMS_VR_PHOTO_LAUNCH_RESOLUTION` に渡した。 [旧PNGの設定](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/vr_photo/photo_core.py) · [7.14試作](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/vr_photo/README.md)

- 7.14のOpenVR初期化はモード値5を設定する。元のシャッターにはVRで幅だけを半分にする分岐があり、エミュレーターで1920×1080→960×1080を再現した。このビルドの別の箇所ではVR時の比率を1.6に固定し、画角をHMD側から取得していた。幅と高さの変更に加え、撮影時の投影条件も確認する必要がある。7.13で似た原本寸法が報告されたが、7.13で同じ命令を通ったかは未確認。 [ゲーム命令のオフライン確認](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/check_game_paths.py)
- 型情報の `cGcCameraBehaviourPhotoMode` と `cGcCameraBehaviourScreenshot` には別の仮想関数表があった。標準シャッターの描画コールバックは姿勢・投影・パイプライン・出力先を共通描画関数へ渡す。標準保存コールバックは同じ出力先から寸法とピクセルを得る。視錐台を作る関数まで描画経路をたどれた。共通描画への7か所の直接呼び出しは同じグラフィックスマネージャーを使っていた。
- 非VRでノード表を観測すると、通常・左目・右目のカメラは同じ親グループ配下にあり、非VR中も左右眼用のノードが存在した。照明用 `HDRICamera` はセーブ読み込み時にルートの下に登録された。撮影前後406サンプルで4台の識別子は一定。標準の通常描画と撮影は同じパイプラインIDで、撮影の出力先IDだけが変わった。
- シャッターが描画関数を呼ぶ直前にソフトウェアブレークポイントを置く旧試験では、ゲームが例外 `0x80000003` をクラッシュとして扱った。ダンプから非VRの画角引数35、比率16:9、姿勢64バイトを照合した。姿勢の各ベクトルの第4成分も使われ、ローカル軸方向へ移動するには位置ベクトルの4成分を変更する。エミュレーターで基準→横移動→基準の順を確認した。 [ダンプからの抽出](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/read_shutter_dump.py) · [7.14姿勢の試験データ](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/desktop_shutter_714.json) · [C++姿勢の計算](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/native/shutter_pose.hpp)

## 独立カメラとリソースの寿命

専用カメラの初期試作では、画角・比率・元の姿勢と、描画に渡すカメラ・親グループを切り替えた。オフラインでは通常カメラだけを動かしても専用側の引数は一定で、専用側の移動だけを反映できた。ノード表の無効ハンドル、世代違い、型違い、登録失敗を確認した。親と子を所有するC++試作では、同じスロットが再利用された場合も世代を照合し、終了時に親の解放を1回だけ要求する。20回の登録・再利用・退出と割り込みを試験した。ノードの確保や個別のデストラクタには模擬を使った。 [ノード所有の試作](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/native/photo_nodes.hpp) · [登録・解放の検証](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/check_photo_nodes.py)

Vulkanのゲーム外試作では単眼カラー・深度とPNGまで接続した。単純な板の1920×1080の比較で、視点を0.9単位横に移すと隠れていた赤い板が0から23,104画素になった。1×1、1×300、1920×1080、3840×2160、1080×1920、2048×2048、1537×997で、7寸法×2視点のPNGをそれぞれCPUの投影結果と全画素照合した。NMSの機能を使った実ゲームの画質を測る場合は、この単純なテストとは別に地形とエフェクトを撮影する。 [GPU検証コード](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/native/camera_check.cpp) · [寸法比較](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/native/check_sizes.py)

旧VR試験で専用の描画リソースを入場ごとに確保し、退出ごとに解放すると、1回目の写真が保存された後、2回目のフォトモード入場で大幅な処理落ちが起きた。GPU待ち付近で応答が止まった記録もある。撮影に使わず確保と解放だけ行う条件でも再現した。一度も確保しない条件では3回目まで計4枚、最初の入場で確保して保持する条件でも3回目まで正常だった。保持したリソースを撮影に使った試験でも再入場後の写真は保存できたが、当時は空が黒くなる問題が残った。確保と解放のどちらが直接の引き金だったか、どのGPU処理が止まったかは未確定。

この結果から現行は、標準シャッターと既存のカメラ姿勢・保存処理を使い、撮影専用の描画リソースを必要な範囲でプロセス中に保持する。専用カメラの早い試験で消えた噴射光・流線の報告は、新しい描画先やカメラを導入する際の確認材料として残す。噴射光と流線は別々に確認し、見えている最終合成の有無だけで個々のエフェクトが生成されたかは判定しない。 [入退場ごとの確保の試作](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/vr_photo/private_camera_trial.py) · [保持だけの比較](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/vr_photo/retained_pipeline_trial.py) · [保持した描画先を使う比較](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/vr_photo/retained_camera_trial.py)

## 旧版の起動と配布

### 旧ランチャー版の起動経路

1. Steamの起動オプションが展開先の `pythonw.exe` と `start_steam_photo.py` に `%command%` を渡す。実行ファイルの引数から `NMS.exe` と `Binaries`、同じインストールの `GAMEDATA` を確認する。開発環境の `steam_photo_release.txt` がある場合は、指定した展開版をその入口から読み込む。
2. `-hmdenable=1` または `-hmdenable 1` でVR起動を見分ける。非VRではゲーム本体の終了を待つ。VRでは既定の起動猶予のあと `launch.py` を別プロセスで実行する。ローダーは単一のNMSプロセスと実行ファイルの一致を確認し、NMS.pyとpyMHFの `load_mod_file` で対応プロファイルを読み込む。
3. 当時の配布版は `--stock-effects` を選ぶ。パッケージ内の `stock_effects_186686.py` は `vr_chest_profile.py` の入口で、実際の撮影クラスは `stock_effects_base.py` に入る。入口は撮影クラスを継承し、対応ビルドで胸部プレートのDLLを読み込む。開発ツリーと配布先では、同じファイル名が指す内容を確認する。
4. 当時の186923の `--stock-effects` はプレイヤーのマルチプレイ設定が有効でも起動できる。旧ビルドや診断プロファイルにはMXMLの `Multiplayer=false` を要求するローダー側の条件があり、NMS.pyの共通制限として扱うと当時の経路を見失う。時間停止そのものはゲーム本体が判定する。 [Steamランチャー](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/start_steam_photo.py) · [プロファイル](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/vr_chest_profile.py) · [梱包](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/package_vr_photo.py)

### 画像素材の適用と復帰

当時の配布版では `GAMEDATA/NMSVR_PhotoStockEffects_186686.completed` を保管場所にする。VR起動中だけ `GAMEDATA/MODS/` の下へ移し、ビルドと素材の照合後に指定寸法の撮影パイプラインと基地用パイプラインを生成する。ゲームの終了時に生成したパイプラインを片付け、素材一式を `.completed` に戻す。次回のVR起動でも使える。初期の比較には `.nextVR` を使う一回限りの試験版があった。通常プロファイルはクライアントの `VRVignetteStrength` を保ったまま撮影側で補正する。

ランチャーの固定ファイル名、全ファイルの照合、排他ロックで、別の試験版や二重起動の混入を見分ける。強制終了後に `MODS` に残った素材は起動時に回収を試みる。生成物は元のパイプラインから再生成した内容と一致するものを除去する。利用者が加工したファイル、競合する試験版、旧版で生成した内容の違うパイプラインは自動回収の対象から外れるため、起動が止まった場合は起動ログと残留ファイルを照合する。 [ランチャーの素材管理](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/start_steam_photo.py) · [生成物の検証](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/build_sized_photo_pipeline.py)

撮影時の12グリフの値と銀河名は、すでに実行中のゲームの現在地とローカライズ処理から取得している。文字と記号を保存バッファに合成するためのフォント・アトラスは、インストール時にゲームの実データから生成する。ゲームのUIを直接描かせる場合は、標準シャッターがUIを外す経路と、単眼の保存バッファに描く位置・寸法を調べ直す必要がある。

撮影用には、元の描画構成とSPIR-Vを基に撮影分岐と実寸のレンダーターゲットを作る。NMS起動前にMODの資産として公開し、撮影時のフックから利用する。実行時フックはNMSの起動後に読み込まれるため、描画初期化後に置き換える方式に変えるには、資産の再登録やGPU側の同期・寿命を再検証する必要がある。 [位置情報の取得と合成](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/vr_photo/photo_address.py) · [シェーダー生成](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/build_stock_photo_effects.py) · [撮影用シーン生成](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/build_sized_photo_pipeline.py)

### データMODと実行時フック

7.14のデータMOD試作ではHGPAKtoolで資産を抽出し、MBINCompilerでMBINを編集可能な形式へ変換し、必要な値だけ変えてゲームのMODディレクトリから上書きした。再変換後に対象以外のプロパティも照合する構成。カメラ初期位置、入力割り当て、アップロード用寸法はこの方法で比較できた。 [データMODの試作ビルダー](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/build_probes.py)

当時のシャッター、停止判定、非同期の描画命令とGPU読み戻し、SteamVRの入力は、実行時のタイミングと状態を扱うためPythonとネイティブDLLのフックを使う。描画側は元のVRパイプラインを基にした撮影分岐を加える。従来のMXML／MBIN編集で変更できる設定と、ゲーム中の処理を差し替えるフックの境界は、調査対象の入口で判断する。

### 初回セットアップと梱包

- 配布ZIPにはPythonのコード、`photo_frame.dll`、`photo_button.dll`、`vr_chest_armour.dll`、設定・導入文書・ライセンスが入る。プロジェクト本体はzlibライセンス。OpenVRとMinHookのライセンスを添付する。ゲームのシェーダー、フォント、グリフ、抽出済みパイプラインはインストール先のゲーム素材を入力に生成する。 [梱包ファイル表](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/package_vr_photo.py) · [ライセンス](../../LICENSE)
- 配布版の `Install.cmd` は、展開先からセットアップを呼び、Steamの起動オプションをコピーする。`setup_photo.py` はSteamのレジストリとライブラリ情報、アプリのマニフェストからインストールを見つける。候補が一つに決まらない場合は `--game` が使える。対応実行ファイルを確認し、専用 `.venv-3.13` に固定依存を導入する。HGPAKtoolで必要なゲーム素材だけを抽出し、生成ファイルのハッシュを確認して配置する。既設の描画素材は同じ内容を照合して再利用する。 [インストール入口](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/Install.cmd) · [初回セットアップ](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/setup_photo.py) · [依存一覧](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/requirements.txt)
- ビルド側はWindows x64版の標準CPython 3.13とVisual Studio 2022のx64ツールチェーンを使う。OpenVR 2.15.6のヘッダーはハッシュで固定し、MinHookのヘッダーとライブラリは固定バージョンのcyminhook wheelから取得する。pyMHF 0.2.5のインポート時に生じる対話コンソール初期化は専用仮想環境の読み込みガードで抑える。SPIR-Vの対応箇所はPythonで処理し、配布ビルドと初回セットアップにVulkan SDKを要求しない。 [配布ビルド](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/build_release.py) · [仮想環境](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/photo_environment.py)
- ゲームを置かない環境でもDLLのコンパイル、入力状態機械のテスト、ZIPの空フォルダーへの展開、収録ファイルの一致、主要DLLのロードを確認できる。ゲーム資産からの再生成と再セットアップも、実インストールを入力にして検証用の配置先で照合した。GitHub Actionsは同じビルダーを使い、バージョンタグではその実行の成果物をリリースに添付する。 [GitHub Actions](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/.github/workflows/build-windows.yml) · [配布手順](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/CONTRIBUTING.md)

### Python 3.13への移行

旧版はWindows x64のPython 3.11を使う。3.11のセキュリティ修正は2027年10月まで予定されているが、Python公式のWindows用バイナリ配布は3.11.9で終了した。3.13は2029年10月までセキュリティサポートが予定され、2026年11月29日の公式Windows配布一覧で `3.13-64` は3.13.17を指す。新しい環境は旧版の `.venv` と別に作り、Steamの起動オプションを更新して切り替える。 [Pythonのサポート表](https://devguide.python.org/versions/) · [Python 3.11の配布方針](https://www.python.org/downloads/release/python-31118/) · [公式Windows配布一覧](https://www.python.org/ftp/python/index-windows.json)

CPython 3.13.17 x64では固定依存をWindowsのwheelだけで導入でき、既存テスト28件と配布ZIPビルドが通った。ZIPを展開した検証先で実ゲームの素材から描画資産を生成し、セットアップと起動オプションの出力を確認した。別途、テスト用プロセスで `pyrun-injected` による3.13の起動とpyMHF・NMS.pyのインポートを確認した。3.13でのVRゲーム内撮影は未検証。

3.14.10 x64では、pyMHF 0.2.5が `pymem[speed]` 経由で要求する `regex==2024.9.11` にCPython 3.14用wheelがなく、同じ方法で依存を導入できなかった。対応版を再検討するときは依存のメタデータに加え、ネイティブ拡張のwheel、ZIPからのセットアップ、VRゲーム内でのロードと撮影を確認する。 [pyMHF](https://pypi.org/project/pymhf/0.2.5/) · [PyMem](https://pypi.org/project/Pymem/1.14.0/) · [regexの配布ファイル](https://pypi.org/project/regex/2024.9.11/#files)

### Steamの通常起動を使うDLL版

インストール済みのWindows Steam版 `NMS.exe` のSHA-256が内部ビルド186923の値と一致することを確認し、PEの通常インポートに `XINPUT9_1_0.dll` と `WINMM.dll` があることを確認した。NMS.rs 4.xはゲームと同じフォルダーにDLLを置いて通常起動時に読み込ませる。同名DLLを使う他のMODとの併用には、既存のASIローダー向けの配布形態も設けている。 [対応ビルドのハッシュ](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/vr_photo/stock_builds.py) · [NMS.rsの起動設計](https://github.com/skythebro/NMS.rs/blob/main/docs/how-it-works.md)

撮影MODでは、Windows x64向けの組み込み用CPythonと固定依存をZIPに同梱し、ゲームが読み込むDLLから既存の撮影処理を初期化する案がある。Pythonの事前導入とSteamの起動オプションを省きつつ、撮影処理を再利用できる。初期化や補助プロセスの起動は `DllMain` の外で行う。Pythonランタイム自体を省く場合は、描画・保存フックやグリフの合成、素材生成の移植が必要になる。 [Windowsの組み込み用Python](https://docs.python.org/3.13/using/windows.html#the-embeddable-package) · [DLLの初期化に関するMicrosoftの指針](https://learn.microsoft.com/en-us/windows/win32/dlls/dynamic-link-library-best-practices)

旧ランチャーはVR判定、素材の照合・公開、保存寸法の決定を `NMS.exe` 起動前に行い、その後に撮影フックを読み込む。DLL試作版は、同梱のPythonで最初に実ゲームの素材からその時点の解像度の撮影用パイプラインと基地プレビュー用パイプラインを生成し、`GAMEDATA/MODS/NMSVR_FinePhotoMode_DLL` に配置する。解像度を変更したときは、ゲームを終了してセットアップを再実行する。撮影処理は生成時の寸法を使う。プロキシDLLはXInput呼び出しをシステムDLLに転送し、VR起動時にだけ同梱Pythonで既存の `--stock-effects` を起動する。配布ZIPを展開するだけで使うための初回生成・公開の自動化は未実装。 [旧ランチャーの起動順序](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/start_steam_photo.py) · [試作DLL](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/native/photo_proxy.cpp) · [素材生成](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/setup_photo.py)

2026年11月29日の仮想HMD検証では、WindowsのPATHにシステムのディレクトリだけを置き、旧フォトMODのSteam起動オプションを一時退避した状態でSteamからVRを起動した。DLLが同梱CPython 3.13.17を起動し、pyMHFが撮影MODと8個のフックを読み込んだ。隔離したクリエイティブセーブでゲーム内シャッターを2回使い、非VR設定に従った2560×1440のJPEGが2枚保存された。仮想TouchのYを約0.85秒長押しした初回の写真にはゲームのログメニューが写った。約0.60秒で入り直した写真にはログメニューが写らず、雲・地形とグリフ・銀河名を確認できた。退出後の時間停止解除と通常セーブ・起動設定の復元も確認した。メニューの写り込みが従来版でも再現するか、物理HMDでの撮影と非VR側での影響は未確認。 [仮想HMDでの検証手順](virtual-hmd.md)

v0.2.0では両ZIPの展開と主要モジュールのロードを確認した。DLL版は別フォルダーに展開し、同梱ランタイムだけで初回導入、撮影用パイプラインの2560×1440から1920×1080への再生成、寸法マーカー不一致からの復旧、同名の別DLLを保護する動作を確認した。続く実機検証では、DLL版のロード、2560×1440での4枚の読み戻し、2回のフォトモード退出後に時間停止が解除されたことをログで確認した。実機検証後の配布ビルドはDLL版ZIPを生成する。 [DLL版の導入手順](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/README-dll-photo.md) · [リリースビルド](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/CONTRIBUTING.md)
