---
name: nms-vr-virtual-hmd-validation
description: Reproduce and investigate No Man's Sky VR Photo Mode rendering and input with an isolated SteamVR virtual HMD and simulated Touch controllers.
---

# No Man's Skyの仮想HMD検証

対象リポジトリのルートで `AGENTS.md` と `docs/development/virtual-hmd.md` を読む。測定やログの読み方には `docs/development/verification.md`、描画現象の既知の原因には `docs/development/rendering.md` を使う。

1. 依頼にゲームの起動が含まれる場合は、対象のゲームビルド、検証版、セーブの隔離と復元経路を確認する。ゲームと通常のSteamVRが終了した状態で `tools/virtual-hmd/Prepare-VirtualPhoto.ps1` を使い、テスト専用の設定、ログ、ドライバーを生成する。
2. 同じ検証用シェルで `VR_PATHREG_OVERRIDE` と `NMS_PHOTO_TEST_HANDS` を設定してSteamVRとゲームを起動する。起動ログでテストHMDと左右Touchが選ばれたことを確認する。
3. `tools/virtual-hmd/set_test_hand.py --state-file` でモッド警告やVRのメニューを進める。入力の効果を画面やログで確かめ、ゲーム内シャッターを右トリガーで操作する。比較では頭・手の姿勢、シーン、設定をできる範囲で固定する。
4. 何が表示されたかはHMD側の画、何が保存されたかはゲーム内の原本と読み戻しログで照合する。起動・入力・保存のいずれかが止まったら、SteamVRとゲームのログから止まった段階を確認してから再試行する。通常のSteamVR設定や稼働中のユーザーセッションへの切り替えは依頼の範囲に従う。
5. ゲームと検証用SteamVRを終了して、変更したセーブや起動設定を復元・照合する。仮想入力とPC内の描画で確認できた範囲を記録し、物理コントローラー、レンズ、映像転送の確認は実機の結果として扱う。
