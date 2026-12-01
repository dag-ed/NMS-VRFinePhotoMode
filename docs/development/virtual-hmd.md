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

先に上記の手順で隔離SteamVRとコピーしたゲームを起動する。プロセスの標準入力に1行1件のJSONを送り、標準出力のJSONを読む。エージェントは入力を直列化する。`observe` は左目ミラーを取得し、視認できた文字とピクセル座標を返す。`terms` と `timeout` を指定すると、すべての語が見つかるか時間切れになるまで、0.25秒を目安に再取得する。各結果には取得・認識の所要時間が含まれる。

```jsonl
{"op":"observe","terms":["最新情報とアップデート情報"],"timeout":5}
{"op":"act","frame":1,"side":"right","aim":[22,-1.4]}
{"op":"observe"}
{"op":"act","frame":2,"side":"right","press":"trigger","seconds":0.45}
```

`frame` は直前の応答に置き換える。未認識の文字は `matches` に入らない。観測を更新すると前の `frame` は失効し、取得から30秒経過した観測も使用できない。画像座標はミラー上の座標であり、ポインター角度は頭と手の姿勢を基準に指定する。向きを変えたあとに観測し直し、狙った項目のハイライトを見て押す。細い文字や図形の判定には応答の `image` を参照できる。一時画像は次の取得で上書きされる。

### 画面位置を指す

`point` は直前の観測のピクセル、またはOCRで一意に見つかった行の中央を指す。`depth_m` には左目から対象までの前方方向の奥行きをメートルで指定する。同じピクセルでも奥行きによって方向が変わるため、省略できない。観測時の左目の投影と姿勢を使って空間上の点を求め、仮想Touchの手元と先端の位置を使って向きを計算する。`point` のあとに観測し直し、ハイライトを確認してから `act` で押す。

```jsonl
{"op":"observe","terms":["オプション"],"timeout":5}
{"op":"point","frame":1,"side":"right","term":"オプション","depth_m":1.4}
{"op":"observe"}
{"op":"act","frame":2,"side":"right","press":"trigger"}
```

`frame` は応答の値、`depth_m` はその画面での対象の奥行きに置き換える。ピクセルで指定する場合は `term` の代わりに `"pixel":[640,480]` を渡す。座標の原点は画像の左上。OCRは文字の位置を返すため、ハイライトが合わなければピクセルまたは奥行きを調整する。視点やパネルを動かした後は観測し直す。`point` を使うにはミラーワーカーも再ビルドする。

隔離したSteamVRで仮想HMDを傾け、同じ画面座標に奥行き0.7 mと2.0 mの対象点を置いた。左右それぞれで計算した向きをドライバーに送り、OpenVRから読み戻したコントローラー姿勢で先端のレイが対象点を通ることを確認した。ゲーム内パネルでのハイライトと、画面ごとの設定に適した奥行きは未確認。

### 画面の分類

`observe` は `screen` に画面の分類と判定元を返す。ダッシュボードはSteamVRの状態で判定し、ほかの画面は既知の文字をWindows OCRで探す。`--decisions` を付けると、ローカルで分類できなかった観測の最終フレームだけ、Decisions APIのGPT-6 Lunaに送る。未判定時には小さい文字も含めた画像全体が必要なので、長辺1280ピクセル以内のPNGに変換する。認証には実行時の `OPENAI_API_KEY` またはWindowsの汎用資格情報 `NMSVR-OpenAI-Benchmark` を使う。PNG変換には開発用Pythonに Pillow を導入する。

Decisionsの応答にはモデルの信頼度が付く。信頼度が0.5未満の場合は `unknown` と参考の `candidate_state` を返す。0.5は試作の値で、実機画像の検証を通じて見直す。通信や認証に失敗した場合も `unknown` を返し、画像とOCR結果を使って確認を続けられる。`--image` も同じ分類を返す。`act` に `expect_state` を指定すると、直前の観測が指定した状態の場合に限り入力を送る。

### オフライン確認と計測

```powershell
py -3.13 ./tools/virtual-hmd/virtual_photo_agent.py --image '<保存済みの画面画像>'
py -3.13 ./tools/virtual-hmd/virtual_photo_agent.py --image '<保存済みの画面画像>' --decisions
py -3.13 -m unittest discover -s tools/virtual-hmd
```

従来の手動検証で保存した画面23枚の間隔は中央値31.5秒、範囲13.5〜108.5秒だった。ゲームのロードや操作判断も含む値。保存済みの2268×2520画像を同じWindows OCRプロセスで認識した場合は、初回を除いた20回で中央値70ミリ秒、95パーセンタイル118ミリ秒だった。保存済みの仮想HMDタイトル画面で既知の日本語項目を識別し、その観測を使ってテスト用入力ファイルに右手の方向・トリガー入力を送るところまで確認した。ライブの画面取得時間とゲーム内の入力反映は別途測る。

保存画像14枚を各2回使い、最終版のOCRとDecisions経路で28件を正しく分類した。10件をOCRで分類し、18件をDecisionsに送った。Decisions経路のPNG変換・通信・判定の中央値は約492ミリ秒だった。編集画面の認識結果を使い、別の画面を指定した入力が拒否され、編集画面を指定した入力がテスト用入力ファイルに反映されることも確認した。この再生検証ではダッシュボードの状態も画像から判定した。ライブ時はミラー取得前にSteamVRの状態を使う。

## 出力の確認と後片付け

- SteamVRのモニターまたは仮想画面はHMD側の表示を調べるために使う。保存結果はゲーム内シャッターのJPEGで確認する。黒帯や左右差を調べるときは、保存サイズに加えて背景・被写体・描画範囲を確認する。 [比較時に見る項目](verification.md#比較に使う画像とログ)
- 起動や入力が止まった場合は、テスト用 `vrserver.txt`、`vrcompositor.txt` とゲームのログを確認する。古いデスクトップ表示用HMDの試験ではモードとドライバー名に混同があったため、対象ドライバーが選ばれたことを先に確認する。MOD警告を越えられないときも、まず仮想コントローラーの入力が登録されているかを確認する。
- ゲームを通常終了し、テスト用SteamVRを終了する。検証用PowerShellを閉じると、そのセッションで設定した環境変数も終わる。ゲーム・Steamの状態を確認してから、隔離したセーブや一時変更した起動設定を復元し、照合する。検証用フォルダーの写真とログは試験記録として利用できる。

この手順の前身の仮想HMDでは、宇宙で右半分が暗い写真の再現、指定寸法の描画、雲の除外深度の切り分け、基地写真の比較を行った。 [描画の実測結果](rendering.md) · [基地写真の比較](capture.md#基地コンピューターのスクリーンショット)
