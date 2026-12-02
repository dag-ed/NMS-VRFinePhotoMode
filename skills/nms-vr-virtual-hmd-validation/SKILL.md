---
name: nms-vr-virtual-hmd-validation
description: Test No Man's Sky VR menus, Photo Mode settings, rendering, and saved photos on an isolated SteamVR virtual HMD. Use the local observer with OCR and depth-aware aiming to operate simulated Touch controllers.
---

# No Man's Skyの仮想HMD検証

対象リポジトリのルートで `AGENTS.md` と `docs/development/virtual-hmd.md` を読む。測定やログの読み方には `docs/development/verification.md`、描画現象の既知の原因には `docs/development/rendering.md` を使う。

1. 依頼にゲームの起動が含まれる場合は、対象のゲームビルド、検証版、セーブの隔離と復元経路を確認する。ゲームと通常のSteamVRが終了した状態で `tools/virtual-hmd/Prepare-VirtualPhoto.ps1` を使い、テスト専用の設定、ログ、ドライバーを生成する。
2. 同じ検証用シェルで `VR_PATHREG_OVERRIDE` と `NMS_PHOTO_TEST_HANDS` を設定してSteamVRとゲームを起動する。起動ログでテストHMDと左右Touchが選ばれたことを確認する。
3. MOD警告、メニュー、ゲーム内シャッターは仮想コントローラーで操作する。比較では頭・手の姿勢、シーン、設定をできる範囲で固定する。手動操作には準備時の `HandState` を `tools/virtual-hmd/set_test_hand.py --state-file` に渡す。
4. HMD側の画とゲーム内シャッターの保存原本を照合する。診断用ビルドを使った場合は同じシャッターの読み戻し記録も確認する。起動・入力・保存のいずれかが止まったら、SteamVRとゲームのログから止まった段階を確認してから再試行する。通常のSteamVR設定や稼働中のユーザーセッションへの切り替えは依頼の範囲に従う。
5. ゲームと検証用SteamVRを終了して、変更したセーブや起動設定を復元・照合する。仮想入力とPC内の描画で確認できた範囲を記録し、物理コントローラー、レンズ、映像転送の確認は実機の結果として扱う。

## 仮想Touchでメニューを指す

- リポジトリに `tools/virtual-hmd/virtual_photo_agent.py` がある場合は、`docs/development/virtual-hmd.md` の「エージェントから画面を観測して操作する」に従ってミラーワーカーをビルドし、検証用ゲームのコピーと隔離SteamVRに接続する。エージェントを維持し、UTF-8のJSONを1行ずつ送り、応答を確認して進める。保存画像の認識だけなら `--image` を使う。標準はローカルOCR。`--decisions` を使う場合は、未判定のフレームを外部送信できることを確認する。
- `observe` → `point` → `observe` の順で、カーソルと対象のハイライトを確認する。`point` には最新の `frame` と `term` または `pixel`、対象の `depth_m` を渡す。奥行きは左目の前方方向に沿った距離で、画面上の位置から一意に決まらない。画面やパネルごとに確認し、値が不明なら手動で `--aim` または `act` の `aim` を調整する。`term` が複数行に一致する場合は `image` で対象を見て `pixel` を指定する。
- ハイライトを確認してから最新の `frame` で `act` を送り、押した後は再観測して画面遷移を確かめる。頭や手を動かしたとき、観測が古いとき、SteamVRダッシュボードや別画面が手前にあるときも観測からやり直す。
- `right --aim YAW PITCH` でコントローラー先端の方向を指定する。ヨーの正は左、ピッチの正は上。Quest 2のモデルでは、先端が本体から37.4度下を向くため、本体の角度を指定する `--angles` とは指す方向が異なる。
- まず `--aim` だけでカーソルと項目のハイライトを確認し、`--press trigger` で選択する。両方を同じコマンドに指定すると、姿勢を反映してから押す。タイトル画面から「オプション」→「カメラ」に入る実測例は `docs/development/virtual-hmd.md` の「仮想コントローラーで操作する」を参照する。例の角度は頭が原点で正面を向いた状態の値。パネルの位置が違えば画面を見て調整する。
- 反応がない場合は、SteamVRダッシュボードがゲームの前に出ていないかを画面で確認し、左右のグリップを一度ずつ押して手の役割を認識させる。角度を変えてハイライトと遷移を確かめる。MODの撮影設定を検証する場合は「適用」後の設定値と、解像度変更時の再起動案内および再起動後のJPEG寸法を照合する。
