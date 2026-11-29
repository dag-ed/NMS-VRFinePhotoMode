# 起動と配布構成

## ビルドの識別

SteamのBuild ID、ゲーム内のバージョン表示、NMS.exeの内部ビルド、MODの `v0.*` タグは別の識別子。実行時フックの選択に使うのは実行ファイルのSHA-256。7.14の初期検証はSteam Build ID `26540391`／内部ビルド `185034`。現行のセットアップは内部ビルド `186923` のハッシュを要求する。現行の描画素材ビルダーには対象のゲーム素材としてSteam Build ID `26918301` が記載されている。

`launch.py` は185034と `STOCK_RENDERERS` のハッシュに対応し、描画入口・キュー投入の戻り位置・読み戻し位置・撮影寸法の専用シーンを使えるかを切り替える。古い `stock_effects_186686.py` というファイル名も、ロード時のハッシュと選択されたプロファイルを確認すれば現行186923の経路をたどれる。ゲーム更新後は、実行ファイルとフックの前後、素材の入力ハッシュと生成結果をそれぞれ比較する。 [ビルド対応表](../vr_photo/stock_builds.py) · [ローダー](../vr_photo/launch.py) · [メディア生成](../build_stock_photo_effects.py)

## 旧ランチャー版の起動経路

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

## Steamの通常起動を使うDLL版

インストール済みのWindows Steam版 `NMS.exe` のSHA-256が内部ビルド186923の値と一致することを確認し、PEの通常インポートに `XINPUT9_1_0.dll` と `WINMM.dll` があることを確認した。NMS.rs 4.xはゲームと同じフォルダーにDLLを置いて通常起動時に読み込ませる。同名DLLを使う他のMODとの併用には、既存のASIローダー向けの配布形態も設けている。 [対応ビルドのハッシュ](../vr_photo/stock_builds.py) · [NMS.rsの起動設計](https://github.com/skythebro/NMS.rs/blob/main/docs/how-it-works.md)

撮影MODでは、Windows x64向けの組み込み用CPythonと固定依存をZIPに同梱し、ゲームが読み込むDLLから既存の撮影処理を初期化する案がある。Pythonの事前導入とSteamの起動オプションを省きつつ、撮影処理を再利用できる。初期化や補助プロセスの起動は `DllMain` の外で行う。Pythonランタイム自体を省く場合は、描画・保存フックやグリフの合成、素材生成の移植が必要になる。 [Windowsの組み込み用Python](https://docs.python.org/3.13/using/windows.html#the-embeddable-package) · [DLLの初期化に関するMicrosoftの指針](https://learn.microsoft.com/en-us/windows/win32/dlls/dynamic-link-library-best-practices)

現行ランチャーはVR判定、素材の照合・公開、保存寸法の決定を `NMS.exe` 起動前に行い、その後に撮影フックを読み込む。DLL試作版は、同梱のPythonで最初に実ゲームの素材からその時点の解像度の撮影用パイプラインと基地プレビュー用パイプラインを生成し、`GAMEDATA/MODS/NMSVR_FinePhotoMode_DLL` に配置する。解像度を変更したときは、ゲームを終了してセットアップを再実行する。撮影処理は生成時の寸法を使う。プロキシDLLはXInput呼び出しをシステムDLLに転送し、VR起動時にだけ同梱Pythonで既存の `--stock-effects` を起動する。配布ZIPを展開するだけで使うための初回生成・公開の自動化は未実装。 [現行の起動順序](../start_steam_photo.py) · [試作DLL](../../native/photo_proxy.cpp) · [素材生成](../setup_photo.py)

2026年11月29日の仮想HMD検証では、WindowsのPATHにシステムのディレクトリだけを置き、旧フォトMODのSteam起動オプションを一時退避した状態でSteamからVRを起動した。DLLが同梱CPython 3.13.17を起動し、pyMHFが撮影MODと8個のフックを読み込んだ。隔離したクリエイティブセーブでゲーム内シャッターを2回使い、非VR設定に従った2560×1440のJPEGが2枚保存された。仮想TouchのYを約0.85秒長押しした初回の写真にはゲームのログメニューが写った。約0.60秒で入り直した写真にはログメニューが写らず、雲・地形とグリフ・銀河名を確認できた。退出後の時間停止解除と通常セーブ・起動設定の復元も確認した。メニューの写り込みが従来版でも再現するか、物理HMDでの撮影と非VR側での影響は未確認。 [仮想HMDでの検証手順](virtual-hmd.md)

v0.2.0では両ZIPの展開と主要モジュールのロードを確認した。DLL版は別フォルダーに展開し、同梱ランタイムだけで初回導入、撮影用パイプラインの2560×1440から1920×1080への再生成、寸法マーカー不一致からの復旧、同名の別DLLを保護する動作を確認した。続く実機検証では、DLL版のロード、2560×1440での4枚の読み戻し、2回のフォトモード退出後に時間停止が解除されたことをログで確認した。実機検証後の配布ビルドはDLL版ZIPを生成する。 [DLL版の導入手順](../README-dll-photo.md) · [リリースビルド](../../CONTRIBUTING.md)

## Rust版の時間停止試作

`rust/` のWindows x64向けDLLは、システムのXInputへ既存の4関数を同じ序数で転送する。初期化はDLLの読み込み後に実行し、VRで起動した `NMS.exe` のSHA-256と時間停止判定のメモリ内容を照合してから、非VRと共通の判定を使うよう設定する。通常起動と未対応ビルドではゲーム標準の処理を使う。

MSVC向けRustツールチェーンとVisual StudioのC++ビルドツールを用意し、リポジトリのルートから実行する。

```powershell
cargo test --manifest-path rust/Cargo.toml --locked
cargo build --manifest-path rust/Cargo.toml --release --locked
```

対応ビルドの実行ファイルを使ったオフライン比較では、ゲームを起動せずにテストプロセスへ読み込む。既存のPython検証環境で以下を実行し、`NMSVR_TEST_EXE` は手元のインストール先に合わせる。

```powershell
New-Item -ItemType Directory -Force -Path build | Out-Null
$env:NMSVR_TEST_EXE = 'C:/SteamLibrary/steamapps/common/No Man''s Sky/Binaries/NMS.exe'
$env:NMSVR_PAUSE_DECISION_OUT = Join-Path (Get-Location) 'build/rust-pause-decision.bin'
cargo test --manifest-path rust/Cargo.toml --locked -- --ignored
py -3.13 research/check_stock_photo_pause.py --game $env:NMSVR_TEST_EXE --rust-decision $env:NMSVR_PAUSE_DECISION_OUT
```

試作では、RustとPythonが作る停止判定が一致し、参加者の有無、時間刻み、退出を含む512条件が非VR版と一致した。別のテスト用プログラムで、WindowsによるDLLの自動読み込み、XInputの転送、VR指定時の未対応ビルド検出を確認した。この試作の対象は時間停止まで。ゲーム内シャッターとHMDでの確認は今後の段階で行う。 [Rustの起動処理](../../rust/src/lib.rs) · [オフライン比較](../check_stock_photo_pause.py)

## Rust版の設定・入力・描画素材

Rustに撮影設定と写真ごとの保存情報、入力判定と撮影枠、フォトモード中の全身表示、胸部プレートを移した。撮影命令の照合、描画変数の引き継ぎと復帰、単眼の姿勢、基地写真の画角、グリフ合成はテスト用の入出力でも確認できる。日本語の銀河名はゲームから取り出したフォントで描けることを確認した。ゲーム内での描画命令・保存コールバックへの接続と、仮想HMD・実機での撮影は別途確認する。

下記はインストール済みの素材を読み取り専用で開き、新規の出力フォルダーに撮影・基地用の描画パイプラインとグリフ素材を作るコマンド。描画用のBINとSPIR-Vは対応ビルドのハッシュを確認してから処理する。配布版と同じ設定から解像度を解決する場合は `--game NMS.exe photo_settings.json 出力先` を使用する。

```powershell
$game = 'C:/SteamLibrary/steamapps/common/No Man''s Sky'
cargo run --manifest-path rust/Cargo.toml --release --locked --bin prepare_renderer -- --banks "$game/GAMEDATA/PCBANKS" build/rust-assets 2560x1440
py -3.13 research/check_rust_assets.py build/rust-assets build/stock-effects-mod-186686 build/vr-address-assets 2560 1440
```

比較先には従来の生成スクリプトが作る7ファイルとグリフ素材を用意する。Rustが生成する撮影用と基地写真用のXMLは要素・属性・命令順で比較し、SPIR-Vなど既存7ファイルはバイト列、グリフのPNGはデコードした画素、フォントは元ファイルを比較する。胸部表示には既存の比較をそのまま使える。 [素材の比較](../check_rust_assets.py) · [胸部プレートの比較](../test_vr_chest_armour.py)

```powershell
$env:NMSVR_TEST_EXE = "$game/Binaries/NMS.exe"
$env:NMSVR_TEST_GLYPH_DIR = (Resolve-Path 'build/rust-assets/vr_photo/assets').Path
cargo test --manifest-path rust/Cargo.toml --locked registers_ui_and_body_hooks -- --ignored
cargo test --manifest-path rust/Cargo.toml --locked stamps_a_japanese -- --ignored
py -3.13 research/test_vr_chest_armour.py --game $env:NMSVR_TEST_EXE --dll rust/target/release/xinput9_1_0.dll
```

## Rust版の描画・保存と導入ZIP

Rustのキャプチャ処理を、対象ビルドのテクスチャ確保、シャッター、ビュー描画、命令投入と実行、保存前読み戻しに接続した。描画入口で通常撮影と基地カメラを識別する。通常撮影は命令の実行に合わせて描画設定を切り替え、実行後に復帰する。保存はゲーム標準の経路を通り、グリフと銀河名はシャッター時に選んだテクスチャの読み戻しに合成する。 [Rustの撮影処理](../../rust/src/photo_capture.rs)

複数用途のゲーム関数では、呼び出し元をWin64のスタックから受け取って対象の呼び出しを照合する。引数位置とスタック復帰に加え、例外処理用のアンワインド情報もテストする。対応実行ファイルを起動せず別プロセスにマップし、呼び出し元の宛先と6つのフック登録を照合する。 [Win64の呼び出し規約](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention?view=msvc-170) · [Win64のプロローグとエピローグ](https://learn.microsoft.com/en-us/cpp/build/prolog-and-epilog?view=msvc-170)

```powershell
./build_rust_release.ps1
```

ビルドは `dist/NMSVR_FinePhotoMode_Rust.zip` を作る。ZIPのセットアップは、確認済みのゲームから現地で描画素材を作る。ゲームのディレクトリにある他のMODのDLLを保護し、書き換え途中で中断された場合は、再実行時に以前の状態へ復帰する。実インストールに変更を加えずに検証するには、対応する実行ファイル、グラフィック設定、読み取り専用で参照する素材を隔離したゲームディレクトリに用意し、ZIPを展開してセットアップする。 [Rust版の導入手順](../README-rust-photo.md)

```powershell
$env:NMSVR_TEST_EXE = 'C:/SteamLibrary/steamapps/common/No Man''s Sky/Binaries/NMS.exe'
$env:NMSVR_TEST_STAGE = (Resolve-Path 'build/rust-package-test').Path
cargo test --manifest-path rust/Cargo.toml --locked installs_capture_hooks -- --ignored
```

このテストはディスク上の実行ファイルを起動せずにマップし、フックを登録する。保存の確認では模擬テクスチャを使い、フォトモード退出後でも対象画像だけに一度だけグリフが入り、アルファが維持されることを照合する。HMDでの実際の描画、ゲームによるJPEG書き出し、基地DDSの見え方は実機検証項目に残る。

フックの一括有効化は途中で失敗する場合がある。有効化を試みたフックは、無効化後も実行中のコールバックから元の関数を呼べるよう、トランポリンをプロセス終了まで保持する。撮影・UI・入力の状態はフック登録の成功後に公開する。

撮影枠の実機検証では、下キー長押しによるフォトモード入場直後にクラッシュした。ダンプでは、撮影枠のアスペクト比を設定する呼び出しが `IVROverlay_028` の隣の取得関数に入り、値を書き込む先が無効だった。撮影枠と利き目の関数位置を、インターフェースのバージョンごとに公式Cヘッダーと照合した。個別の数値テストに加え、フォトモード入場と撮影枠の表示・非表示を実際に通す必要がある。 [OpenVRのCヘッダー](https://github.com/ValveSoftware/openvr/blob/master/headers/openvr_capi.h) · [Rustの撮影枠](../../rust/src/openvr_frame.rs)

2026年11月29日、ビルド186923と修正版Rust DLLをSteam Frameで確認した。通常セーブの検証用コピーで下キー長押しからフォトモードに入り、宇宙ステーション内と地上で保存された2560×1440のJPEGを計7枚確認した。いずれも開け、フレーム外周の欠けは目視で見当たらなかった。修正版の適用から正常終了までNMSの新しいクラッシュダンプはなかった。この回は復帰後のFPSとGPUメモリの比較を計測していない。検証後は通常セーブとマルチプレイ設定を復元し、通常セーブがバックアップの69ファイルと一致することを照合した。

対応ビルドの標準保存経路では、形式10の画像に幅×高さ×8バイトを確保し、同期読み戻し後にエンコードする。グリフ合成はその間に対象行をローカルバッファに読み、合成後に書き戻す。通常描画の命令処理は撮影命令や復帰が保留されているときだけ撮影状態をロックする。SteamVRへの入力問い合わせも入力状態のロックの外で行う。グリフ画像は撮影解像度に合わせて初期化時に拡縮する。 [保存と描画命令](../../rust/src/photo_capture.rs) · [入力](../../rust/src/openvr_input.rs) · [グリフ](../../rust/src/address.rs)

VR起動時に設定を読み、実効解像度が変わった場合は、インストール済みの標準描画素材から撮影用パイプラインだけを再生成する。ファイル名は固定し、パイプライン、準備済み寸法、セットアップ記録を同じトランザクションで更新する。中断した更新は次回起動で復旧する。ゲームがMODファイルを調べる前に終えるため、DLLの起動処理ではファイル操作とデータ変換だけを同期実行し、ゲーム内フックの登録は従来のワーカーで行う。 [起動処理](../../rust/src/lib.rs) · [セットアップと復旧](../../rust/src/installer.rs) · [DLL起動時の制約](https://learn.microsoft.com/en-us/windows/win32/dlls/dynamic-link-library-best-practices)

2026年11月29日のSteam Frame実機検証では、セットアップ後の2560×1440から手動設定だけを1920×1080に変更した。SteamからVRで通常起動すると、ゲームがVRモードに入る前に撮影用パイプラインと準備済み寸法が更新された。生成した素材は1920×1080の参照出力と一致し、基地用パイプラインのハッシュとセットアップ記録も照合できた。宇宙ステーション内で撮影したJPEGは1920×1080で開け、Steamのログではゲームが正常終了した。検証後は通常セーブとマルチプレイ設定を復元し、通常セーブの69ファイルと元の撮影設定・2560×1440のパイプラインを検証前の記録と照合した。
