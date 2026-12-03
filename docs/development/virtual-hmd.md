# 仮想HMDでVRフォトモードを検証する

Windowsでゲーム本体とSteamVRを起動し、仮想のHMDと左右Touchを使ってVRの描画と操作を再現する。PC内のレンダーターゲット、ゲーム内シャッター、入力・保存ログを照合できる。Steam Frameの転送、実機のレンズとトラッキング、実コントローラーでの操作は [実機での検証](hardware-verification.md) で確かめる。

## 独立したSteamVR設定を用意する

1. NMSと通常のSteamVRを終了しておく。テストでゲームを起動する場合は、通常セーブを保護した検証環境を用意する。ゲーム本体と配布版は特定のビルドの組み合わせを使う。 [セーブ保護の手順](../../AGENTS.md#セーブを使う検証)
2. x64のVisual Studio開発用PowerShellでリポジトリを開き、以下を実行する。`-SteamVrRoot` はSteamVRのインストール先、`-OpenVrInclude` はOpenVR 2.15.6の `openvr_driver.h` が入ったディレクトリ。以前の作業環境では後者が `build/vr-null-714` にあった。 [ValveのOpenVRヘッダー](https://github.com/ValveSoftware/openvr/tree/v2.15.6/headers)

   ```powershell
   $test = ./tools/virtual-hmd/Prepare-VirtualPhoto.ps1 -SteamVrRoot '<SteamVRのフォルダー>' -OpenVrInclude '<OpenVRのinclude>'
   $test
   ```

3. 指定したSteamVR内の `bin/win64/vrstartup.exe` を、次の環境変数を設定した検証用PowerShellから起動する。同じPowerShellからゲームも起動する。SteamVRが先に通常の環境で動いている場合は、検証用のドライバーが使われていない可能性がある。

   ```powershell
   $env:VR_PATHREG_OVERRIDE = $test.Registry
   $env:NMS_PHOTO_TEST_HANDS = $test.HandState
   Start-Process -FilePath $test.Startup -WindowStyle Hidden
   ```

検証用の `openvrpaths.vrpath` は SteamVRのプログラムを参照し、設定、ログ、外部ドライバーのルートには新しい作業用フォルダーを使う。ドライバー名は `photohands`。`NMSPhotoHmd`、`NMSPhotoLeft`、`NMSPhotoRight` がそのログに登録され、仮想HMDがアクティブになったことを確認する。以前の比較は同じ仮想ディスプレイ方式の `offscreen` を使った。通常の `openvrpaths.vrpath` と普段のドライバー登録を切り替える必要はない。 [テスト用ドライバー](../../tools/virtual-hmd/photo_hands.cpp) · [設定の生成](../../tools/virtual-hmd/Prepare-VirtualPhoto.ps1)

## MODなしの比較用コピーを用意する

ゲームの隔離コピーには、Steamが配布する `Binaries` の実行ファイルとDLL、ゲームの起動に使う `Binaries/SETTINGS`、`GAMEDATA/INPUT`、`GAMEDATA/PCBANKS` 全体を揃える。MODが追加したプロキシDLLや設定、および `GAMEDATA/MODS` の中身はコピーしない。アーカイブをコピーするときは拡張子で絞らず、`BankSignatures.bin` も含める。

内部ビルド186923では、同じ隔離コピーで `BankSignatures.bin` だけを退避すると起動エラーを再現し、元のファイルを復元すると仮想HMDでタイトル画面が表示された。左右Touchの認識と、仮想右トリガーでタイトル画面からゲームモード選択に進めることを確認した。

準備時に `-StockGameRoot '<コピー先のゲームルート>'` を指定すると、署名ファイルと仮想Touchに必要な入力定義が揃い、このMODのプロキシDLLとMOD素材が外れているかを確認する。生成結果の `GameExe` が起動対象になる。

## 検証用のゲームを起動する

通常のSteamクライアントを起動する。MODを比較する場合は、対象のゲームディレクトリにRust版をセットアップする。隔離したSteamVR設定を継承させるため、検証用PowerShellからゲームを直接VRで起動する。SteamVRログで仮想HMDがアクティブになったことを確認する。

```powershell
$env:SteamAppId = '275850'
$env:SteamGameId = '275850'
$nmsExe = '<対象のBinaries/NMS.exe>'
Start-Process -FilePath $nmsExe -ArgumentList '-HmdEnable', '1' -WorkingDirectory (Split-Path -Parent $nmsExe)
```

通常セーブを切り替えずにタイトル画面を確認する場合は、No Man's SkyのSteam Cloudがオフであることを確認し、ゲーム起動用のPowerShellで `USERPROFILE` を新規の検証用フォルダーに設定する。`APPDATA` と `LOCALAPPDATA` はそれぞれその配下の `AppData/Roaming` と `AppData/Local` に設定する。通常セーブを使う比較では、検証用コピーを準備してから進める。 [セーブ保護の手順](../../AGENTS.md#セーブを使う検証)

入力を送る別のPowerShellでは `--state-file` に、準備時に表示された `HandState` のパスを指定する。再現条件に応じて検証用セーブに入った時点の視点を記録する。以前の宇宙の比較は、船外で保存したクリエイティブセーブのバックアップのコピーを使った。

## 仮想コントローラーで操作する

VRのゲーム画面を確認し、左・右の仮想入力を使う。両方のコントローラーが接続済みでも、SteamVRが片手の役割を割り当てていない場合がある。初回の入力で反応がないときは左右のグリップを一度ずつ押して離し、MOD使用警告では右トリガーを試す。

ミラーにSteamの「ゲームを再開」が見えている間は、ダッシュボードが前面にあるものとして扱う。SteamVRが閉じた状態を返すときも、ミラー上でパネルが消えたことを確認してからゲーム内入力を送る。SteamVR同梱の既定バインドでは、Oculus Touchの左Menuの短押しと解放（`/user/hand/left/input/system` の `single`）で `ToggleDashboard` を実行する。Steam Frameは左右のシステムボタンに `ToggleDashboard` を割り当てている。

SteamVR 2.19.6では、隔離設定の `dashboard.autoShowGameTheater` を `false` にして再起動し、`/input/system/click` を追加した検証用仮想Touchの左Menuで「ゲームを再開」を閉じられた。現行の `set_test_hand.py` にMenuを送るオプションはなく、この確認では検証専用ドライバーを使った。

メニューを指すには `--aim` で仮想Touchのポインターの方向を指定する。仮想ドライバーで使うQuest 2のモデルでは先端が本体の姿勢から37.4度下を向くため、`--aim` はその分だけ本体を上に傾ける。ヨーの正は左、ピッチの正は上。最初は `--press` を付けず、カーソルとハイライトを画面で確認する。組み合わせて使うと、姿勢の変更から0.25秒後に押す。

```powershell
$handState = '<準備スクリプトが出力したHandState>'
$control = './tools/virtual-hmd/set_test_hand.py'
py -3.13 $control --state-file $handState right --position 0.18 -0.15 -0.30 --aim 22 -1.4
py -3.13 $control --state-file $handState right --aim 22 -1.4 --press trigger --seconds 1.15
py -3.13 $control --state-file $handState right --aim 14 10.6 --press trigger --seconds 0.52
```

この例は、頭が原点を正面に向いているときに、タイトル画面の「オプション」を指して開き、その中の「カメラ」を選ぶ。ゲーム内のポーズメニューや、頭を動かしてから開いた画面ではパネルの位置が変わるので、同じように画面を見ながら方向を調整する。

| 値 | 操作 |
| --- | --- |
| `left --press first` / `left --press second` | X / Y |
| `right --press first` / `right --press second` | A / B |
| `--press trigger` / `--press grip` / `--press stick` | トリガー / グリップ / スティック押下 |
| `--position x y z` / `--angles yaw pitch roll` | メートル単位の座標と度単位の回転。対象は `left`、`right`、`head`。 |
| `--aim yaw pitch` | 左右のTouchのポインター方向を度で指定する。 |
| `--joystick x y` | 入力軸の指定。離すと中立に戻る。 |

Quest Touchの標準設定では、左の `second` を0.7秒程度押して離すとフォトモードに入る。そこで仮想右トリガーでゲーム内シャッターを操作する。割り当てを変更した場合は、実際の設定と画面の案内を確認して操作する。 [仮想入力のコマンド](../../tools/virtual-hmd/set_test_hand.py) · [撮影ショートカット](controls.md#フォトモードに直接入る長押し)

### 左手の甲の縮小メニューを同じ位置で撮影する

Steam版7.16の地上で、仮想Touchの左手の甲をカメラの前に出した。以下の例は頭の位置が原点で、ゲーム開始時の正面を基準とする。

```powershell
py -3.13 $control --state-file $handState head --angles 17 -9 0
py -3.13 $control --state-file $handState left --position -0.15 -0.08 -0.55 --angles 0 -10 180
py -3.13 $control --state-file $handState right --position 0.06 -0.16 -0.22 --aim -20 22
```

小さい青い投影枠が見えたことをミラーで確認し、左 `second` を0.85秒押して離す。フォトモードが表示されてから、右トリガーで撮影する。通常プレイへ戻り、右手だけを `--aim 17.1 9.8` に変える。アイコン面と外枠を確認してから、トリガーで展開する前に同じ手順で撮る。それぞれの保存JPEGで、手と腕を基準に小さい青い投影枠・中央の点・アイコン面の有無を比較する。退出後は縮小メニューが戻り、再び展開できることを確認する。 [実機での手順](hardware-verification.md#左手の甲の縮小メニュー)

## エージェントから画面を観測して操作する

開発用の仮想HMDセッションでは、画面取得用と文字認識用のプロセスを再利用し、画面上の文字・位置・SteamVRダッシュボードの状態をJSONで受け取る。操作する側はその観測を確認し、対応する仮想コントローラーの方向やボタンを指定する。操作後は新しい観測で画面遷移を確認する。

接続済みの仮想ドライバー、検証用のゲームプロセス、直前の観測を実行前に照合する。ゲームがフォーカスを失った場合、ダッシュボードが手前にある場合、観測が古い場合は入力を拒否する。ゲームを使わずに保存画像の文字認識も検証できる。

### 準備と起動

ミラーの取得には OpenVR SDK の `headers`、Windows x64 用の `openvr_api.lib` と `openvr_api.dll` が必要。x64のVisual Studio開発用PowerShellでビルドする。認識には開発用PythonとWindowsの文字認識言語パックを使う。既定の言語は日本語で、`--language` で変更できる。

```powershell
$mirror = ./tools/virtual-hmd/Build-VirtualPhotoMirror.ps1 `
    -OpenVrInclude '<OpenVR SDK>/headers' `
    -OpenVrLibrary '<OpenVR SDK>/lib/win64/openvr_api.lib' `
    -OpenVrDll '<OpenVR SDK>/bin/win64/openvr_api.dll' `
    -OutputDirectory './build/virtual-photo-mirror'
py -3.13 ./tools/virtual-hmd/virtual_photo_agent.py `
    --registry $test.Registry --game-exe '<検証用コピー>/Binaries/NMS.exe' --mirror $mirror
```

先に上記の手順で隔離SteamVRとコピーしたゲームを起動する。`--registry` にはそのセッションのパスを渡す。ミラーワーカーを再ビルドするときは新しい `-OutputDirectory` を指定する。起動したエージェントはテスト中維持し、標準入力にUTF-8のJSONを1行送り、標準出力の応答を読んでから次の操作を送る。

| コマンド | 用途 |
| --- | --- |
| `observe` | 左目ミラーを取得する。`screen` は画面分類、`lines` はOCRの文字列と位置、`image` は画像のパス。画像は次の取得で上書きされる。 |
| `point` | 直前の観測を使い、指定した位置と奥行きに合わせて仮想Touchを向ける。 |
| `act` | 仮想Touchのボタンやスティックを操作する。角度が分かっていれば `aim` も指定できる。 |

`observe` に `terms` と `timeout` を指定すると、すべての語が見つかるか時間切れになるまで、0.25秒を目安に再取得する。時間切れで `matched: false` が返っても、`lines` と `image` で現在の画面を確認できる。`frame` は取得から30秒、または次の観測や入力まで有効。`frame: null` が返る場合は、ダッシュボードを閉じるか検証用ゲームにフォーカスを戻し、観測し直す。

### 画面位置を指す

`point` は直前の観測のピクセル、またはOCRで一意に見つかった行の中央を指す。`depth_m` には左目から対象までの前方方向の奥行きをメートルで指定する。同じピクセルでも奥行きによって方向が変わるため、省略できない。観測時の左目の投影と姿勢を使って空間上の点を求め、仮想Touchの手元と先端の位置を使って向きを計算する。ミラー画像の上端をOpenVRの `bottom`（+Y）、下端を `top`（−Y）の接線に対応させ、上下で視野の広さが異なるHMDにも対応する。`point` のあとに観測し直し、ハイライトを確認してから `act` で押す。 [OpenVRの投影規約](https://github.com/ValveSoftware/openvr/blob/master/docs/Driver_API_Documentation.md#ivrdisplaycomponent)

```jsonl
{"op":"observe","terms":["オプション"],"timeout":5}
{"op":"point","frame":1,"side":"right","term":"オプション","depth_m":1.4}
{"op":"observe"}
{"op":"act","frame":2,"side":"right","press":"trigger"}
```

例を1行ずつ送り、`frame` を直前の応答の値に、`depth_m` を対象の奥行きに置き換える。最後の `act` は、3行目の `observe` でハイライトを確認してから送る。押した後の画面遷移も `observe` で確認する。`sent: true` はドライバーへの入力送信を示す。

- OCRで候補が複数ある場合や文字のないボタンでは、`term` の代わりに `"pixel":[640,480]` で画像左上からの座標を指定する。
- 同じメニューでも、開いたときの視点やパネルの位置が違う場合は、観測し直して対象の奥行きを見直す。例の `1.4` は入力形式を示す値。奥行きが分からなければ、`act` で `"aim":[ヨー,ピッチ]` を少しずつ調整し、ハイライトを確認する。
- `pointing geometry unavailable` が出る場合は、ミラーワーカーのビルドと、観測時に仮想HMDおよび対象のコントローラーを追跡できているかを確認する。観測が古い場合や手・頭を動かした後は `observe` からやり直す。

隔離したSteamVRで仮想HMDを傾け、同じ画面座標に奥行き0.7 mと2.0 mの対象点を置いた。左右それぞれで計算した向きをドライバーに送り、OpenVRから読み戻したコントローラー姿勢で先端のレイが対象点を通ることを確認した。ゲーム内パネルでのハイライトと、画面ごとの設定に適した奥行きは未確認。

### 画面の分類

`observe` は `screen` に画面の分類と判定元を返す。ダッシュボードはSteamVRの状態とWindows OCRで判定する。ミラーに「ゲームを再開」または「Resume Game」が残っている場合や、Decisionsがダッシュボードと判定した場合も、有効な操作用フレームを発行しない。標準の起動コマンドはローカル認識を使う。画像を外部送信できる検証で `--decisions` を付けると、ローカルで分類できなかった観測の最終フレームだけをDecisions APIのGPT-6 Lunaに送る。長辺1280ピクセル以内のPNGに変換する。認証には実行時の `OPENAI_API_KEY` またはWindowsの汎用資格情報 `NMSVR-OpenAI-Benchmark` を使う。PNG変換には開発用Pythonに Pillow を導入する。

Decisionsの応答にはモデルの信頼度が付く。信頼度が0.5未満の場合は `unknown` と参考の `candidate_state` を返す。0.5は試作の値で、実機画像の検証を通じて見直す。通信や認証に失敗した場合も `unknown` を返し、画像とOCR結果を使って確認を続けられる。`--image` も同じ分類を返す。`act` に `expect_state` を指定すると、直前の観測が指定した状態の場合に限り入力を送る。

### オフライン確認と計測

```powershell
py -3.13 ./tools/virtual-hmd/virtual_photo_agent.py --image '<保存済みの画面画像>'
py -3.13 ./tools/virtual-hmd/virtual_photo_agent.py --image '<保存済みの画面画像>' --decisions
py -3.13 -m unittest discover -s tools/virtual-hmd
```

従来の手動検証で保存した画面23枚の間隔は中央値31.5秒、範囲13.5〜108.5秒だった。ゲームのロードや操作判断も含む値。保存済みの2268×2520画像を同じWindows OCRプロセスで認識した場合は、初回を除いた20回で中央値70ミリ秒、95パーセンタイル118ミリ秒だった。保存済みの仮想HMDタイトル画面で既知の日本語項目を識別し、その観測を使ってテスト用入力ファイルに右手の方向・トリガー入力を送るところまで確認した。ライブの画面取得時間とゲーム内の入力反映は別途測る。

保存画像14枚を各2回使い、最終版のOCRとDecisions経路で28件を正しく分類した。10件をOCRで分類し、18件をDecisionsに送った。Decisions経路のPNG変換・通信・判定の中央値は約492ミリ秒だった。編集画面の認識結果を使い、別の画面を指定した入力が拒否され、編集画面を指定した入力がテスト用入力ファイルに反映されることも確認した。この再生検証ではダッシュボードの状態も画像から判定した。ライブ時はミラー取得前にSteamVRの状態を使う。

### プレビューが表示されない場合の切り分け

内部ビルド186923とプレビュー継続表示版 `72098b3` で、エージェントの `point` で「プレイ」と検証用セーブを選択し、仮想Touchで撮影プレビューを100％にした。撮影枠は表示され、SteamVRはプレビューを640×360の表示状態と報告したが、ミラーでは画像が見えず、オーバーレイから読み戻したRGBAは全画素がゼロだった。

同じ仮想SteamVRで別の小さなテストアプリから同寸法の単色画像を送り、`SetOverlayTexture`（DirectX）と `SetOverlayRaw` の両方で、単発の登録とミラーへの表示を確認した。ゲーム側の診断版では、SteamVRへの送信前の画像は24件とも全画素が不透明だった。最初の送信は成功を返し、残る23件は `InvalidTexture` を返した。SteamVRログにはシーンプロセスのD3D11共有テクスチャの作成失敗も記録された。表示状態とサイズの確認に加え、送信前とオーバーレイ側の画素および実際のミラーを照合する。

通常プレイ前後のSteamVR推奨描画サイズは片眼1852×2056、ミラーは2268×2520で同じだった。フォトモード終了後はプレビューが破棄され、撮影枠も非表示になった。立体視の実機表示、Steam Linkの転送解像度、正しく表示されたプレビューでのロールやフォーカスの一致はこの検証では未確認。

## 出力の確認と後片付け

- SteamVRのモニターまたは仮想画面はHMD側の表示を調べるために使う。保存結果はゲーム内シャッターのJPEGで確認する。黒帯や左右差を調べるときは、保存サイズに加えて背景・被写体・描画範囲を確認する。 [比較時に見る項目](verification.md#比較に使う画像とログ)
- 起動や入力が止まった場合は、テスト用 `vrserver.txt`、`vrcompositor.txt` とゲームのログを確認する。古いデスクトップ表示用HMDの試験ではモードとドライバー名に混同があったため、対象ドライバーが選ばれたことを先に確認する。MOD警告を越えられないときも、まず仮想コントローラーの入力が登録されているかを確認する。
- ゲームを通常終了し、テスト用SteamVRを終了する。検証用PowerShellを閉じると、そのセッションで設定した環境変数も終わる。ゲーム・Steamの状態を確認してから、隔離したセーブや一時変更した起動設定を復元し、照合する。検証用フォルダーの写真とログは試験記録として利用できる。

この手順の前身の仮想HMDでは、宇宙で右半分が暗い写真の再現、指定寸法の描画、雲の除外深度の切り分け、基地写真の比較を行った。 [描画の実測結果](rendering.md) · [基地写真の比較](capture.md#基地コンピューターのスクリーンショット)
