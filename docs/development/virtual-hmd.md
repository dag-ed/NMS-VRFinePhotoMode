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

## 検証用のゲームを起動する

通常のSteamクライアントを起動し、対象のゲームディレクトリにRust版をセットアップする。隔離したSteamVR設定を継承させるため、検証用PowerShellからゲームを直接VRで起動する。SteamVRログで仮想HMDがアクティブになったことを確認する。移設後に確認した範囲は仮想ドライバーの作成と入力ファイルの更新まで。

```powershell
$env:SteamAppId = '275850'
$env:SteamGameId = '275850'
$nmsExe = '<Steamライブラリ内のNMS.exe>'
Start-Process -FilePath $nmsExe -ArgumentList '-HmdEnable', '1' -WorkingDirectory (Split-Path -Parent $nmsExe)
```

入力を送る別のPowerShellでは `--state-file` に、準備時に表示された `HandState` のパスを指定する。再現条件に応じて検証用セーブに入った時点の視点を記録する。以前の宇宙の比較は、船外で保存したクリエイティブセーブのバックアップのコピーを使った。

## 仮想コントローラーで操作する

VRのゲーム画面を確認し、左・右の仮想入力を使う。MOD使用警告で止まっている場合もボタンを押して離す。画面を見て反応した入力を記録する。ポインターの向きはコントローラー姿勢で変え、UIの位置と押す操作を確認してから進める。

```powershell
$handState = '<準備スクリプトが出力したHandState>'
$control = './tools/virtual-hmd/set_test_hand.py'
py -3.13 $control --state-file $handState right --press first --seconds 0.45
py -3.13 $control --state-file $handState right --angles 0 -15 0
py -3.13 $control --state-file $handState right --press trigger --seconds 0.45
```

| 値 | 操作 |
| --- | --- |
| `left --press first` / `left --press second` | X / Y |
| `right --press first` / `right --press second` | A / B |
| `--press trigger` / `--press grip` / `--press stick` | トリガー / グリップ / スティック押下 |
| `--position x y z` / `--angles yaw pitch roll` | メートル単位の座標と度単位の回転。対象は `left`、`right`、`head`。 |
| `--joystick x y` | 入力軸の指定。離すと中立に戻る。 |

フォトモード内の標準シャッターには仮想右トリガーを使った。検証版でQuest標準の長押し経路を使える条件なら、左の `second` を0.7秒程度押して入場を試せる。入力の割り当てが違う場合は、その版の操作でフォトモードに入り、実際に表示された状態を確認する。長押しの検証を目的としない場合には、検証用のフックからゲーム標準の入場処理を呼ぶ方法も過去に使った。 [仮想入力のコマンド](../../tools/virtual-hmd/set_test_hand.py) · [撮影ショートカット](controls.md#フォトモードに直接入る長押し)

## 出力の確認と後片付け

- SteamVRのモニターまたは仮想画面は、HMD側に何が写ったかを調べるために使う。症状の判定には、ゲーム内シャッターのJPEGを確認する。旧版の比較ログでは `Stock photo readback`・`Photo Combine readback` が保存経路の目印になる。黒帯や左右差の場合は、保存サイズだけでなく背景・被写体・書き込まれた範囲を確認する。 [比較時に見る項目](verification.md#比較に使う画像とログ)
- 起動や入力が止まった場合は、テスト用 `vrserver.txt`、`vrcompositor.txt` とゲームのログを確認する。古いデスクトップ表示用HMDの試験ではモードとドライバー名に混同があったため、対象ドライバーが選ばれたことを先に確認する。MOD警告を越えられないときも、まず仮想コントローラーの入力が登録されているかを確認する。
- ゲームを通常終了し、テスト用SteamVRを終了する。検証用PowerShellを閉じると、そのセッションで設定した環境変数も終わる。ゲーム・Steamの状態を確認してから、隔離したセーブや一時変更した起動設定を復元し、照合する。検証用フォルダーの写真とログは試験記録として利用できる。

この手順の前身の仮想HMDでは、宇宙で右半分が暗い写真の再現、指定寸法の描画、雲の除外深度の切り分け、基地写真の比較を行った。 [描画の実測結果](rendering.md) · [基地写真の比較](capture.md#基地コンピューターのスクリーンショット)
