---
name: nms-vr-hardware-validation
description: Verify No Man's Sky VR Photo Mode on a physical Steam Frame or Quest, including headset display, controller input, in-game photos, and performance after leaving photo mode.
---

# No Man's SkyのVR実機検証

作業対象リポジトリのルートで `AGENTS.md` と `docs/development/hardware-verification.md` を読む。確認対象の仕様は `docs/spec/vr-photo.md`、ログの目印と未確認事項は `docs/development/verification.md` にある。

1. 依頼された現象から、最小の場面・構図・写真枚数を決める。ゲームのビルド、起動されたMOD版、実機、設定を確認する。セーブの切り替えを含む場合は最新の通常セーブを検証済みのバックアップへ残し、隔離したコピーを使う。
2. 実機を直接操作できない場合は、利用者に必要な操作をまとめて渡す。通常のVR表示、ゲーム内シャッター、撮影直後の両眼表示と退出後の動作を、対象の症状に合わせて確認する。比較画像が必要なら同じフォトモード中のハンドフレームとゲーム内シャッターの原本を区別する。
3. 写真の保存時刻と枚数を確認し、診断ログがあれば同じ写真と照合する。描画なら保存寸法と実際の描画範囲を、操作なら対象の短押し・長押し・メニューと復帰を確認する。性能なら一枚撮って通常プレイに戻る操作の反復を、同じ入場内の連写や撮影なしの退出と比べる。
4. 試した機種・場面、写真とログ、確認済みの結果を記録する。セーブや起動設定を一時変更した場合は、許可された検証の後片付けとして復元と照合まで行う。

仮想HMDやオフラインの結果しかない場合は、確認範囲をその条件で記録する。実機での操作が検証に必要なら、データ解析を進められるところまで行い、残っている具体的な操作を伝える。
