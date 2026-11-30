# 起動と配布構成

## ビルドの識別

SteamのBuild ID、ゲーム内のバージョン表示、NMS.exeの内部ビルド、MODの `v0.*` タグは別の識別子。実行時フックの選択に使うのは実行ファイルのSHA-256。7.14の初期検証はSteam Build ID `26540391`／内部ビルド `185034`。現行のセットアップは内部ビルド `186923` のハッシュを要求する。現行の描画素材ビルダーには対象のゲーム素材としてSteam Build ID `26918301` が記載されている。

更新後は実行ファイルのハッシュ、フックの前後の命令とレイアウト、素材の入力ハッシュと生成結果を照合する。旧Python版の `stock_effects_186686.py` もロード時にハッシュからプロファイルを選ぶため、ファイル名と対象のビルド番号は一致しない場合がある。 [対応ビルドの判定](../../rust/src/pause.rs) · [ゲーム素材の検証と生成](../../rust/src/assets.rs) · [旧版の起動経路](history.md#旧版の起動と配布)

## 通常起動と時間停止

`rust/` のWindows x64向けDLLは、システムのXInputへ既存の4関数を同じ序数で転送する。対応するビルドでVR起動を検出すると、フォトモードに入るイベントでゲームの判定を有効にし、参加者の状態を非VRと同じ条件で扱う。非VRと未対応ビルドではゲーム標準の処理を使う。

移植初期には、別のテスト用プロセスでWindowsによるDLLの自動読み込み、XInputの転送、VR指定時の未対応ビルドの検出を確認した。時間停止判定が旧Python版と同一になり、参加者の状態、時間刻み、退出を変えた512条件でも非VR基準と一致した。 [起動処理](../../rust/src/lib.rs) · [オフライン検証手順](verification.md#コードとオフラインの確認)

## 描画素材を単独で生成する

以下はゲームの素材を読み取り、新しい出力フォルダーに撮影・基地用の描画パイプラインとグリフ素材を作るコマンド。配布版と同じ設定から解像度を解決する場合は `--game NMS.exe photo_settings.json 出力先` を使用する。

```powershell
$game = 'C:/SteamLibrary/steamapps/common/No Man''s Sky'
New-Item -ItemType Directory -Path build -Force | Out-Null
cargo run --manifest-path rust/Cargo.toml --release --locked --bin prepare_renderer -- --banks "$game/GAMEDATA/PCBANKS" build/rust-assets 2560x1440
```

被写界深度とレンズフレアの工程はPC用の `PIPELINEDEFERRED.BIN` から取得する。展開済み素材を `--stock` に渡す場合は、このファイルと `PIPELINEDEFERREDVR.BIN` を両方 `PIPELINES` に揃える。生成した撮影専用テンプレートは、次回起動時の撮影解像度更新にも使う。

移植時は旧版の出力を基準に、SPIR-Vなど7ファイルのバイト列、撮影用と基地用のXMLの要素・属性・命令順、グリフPNGの画素、3種のフォントを照合した。同じ比較を行う場合は [当時の比較スクリプト](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/check_rust_assets.py) を旧版のチェックアウトで実行し、Rustの出力、旧版の描画素材、グリフ素材、幅と高さを渡す。旧版の素材を生成したツールは [描画素材](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/build_stock_photo_effects.py) と [グリフ素材](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/prepare_vr_address_assets.py) を参照する。

## Rust版の描画・保存と導入ZIP

Rustのキャプチャ処理を、対象ビルドのテクスチャ確保、シャッター、ビュー描画、命令投入と実行、保存前読み戻しに接続した。描画入口で通常撮影と基地カメラを識別する。通常撮影は命令の実行に合わせて描画設定を切り替え、実行後に復帰する。保存はゲーム標準の経路を通り、グリフと銀河名はシャッター時に選んだテクスチャの読み戻しに合成する。 [Rustの撮影処理](../../rust/src/photo_capture.rs)

複数用途のゲーム関数では、呼び出し元をWin64のスタックから受け取って対象の呼び出しを照合する。引数位置とスタック復帰に加え、例外処理用のアンワインド情報もテストする。対応実行ファイルを起動せず別プロセスにマップし、呼び出し元の宛先と6つのフック登録を照合する。 [Win64の呼び出し規約](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention?view=msvc-170) · [Win64のプロローグとエピローグ](https://learn.microsoft.com/en-us/cpp/build/prolog-and-epilog?view=msvc-170)

```powershell
./packaging/build.ps1
```

ビルドは `dist/NMSVR_FinePhotoMode_Rust.zip` を作る。ZIPのセットアップは、確認済みのゲームから現地で描画素材を作る。ゲームのディレクトリにある他のMODのDLLを保護し、書き換え途中で中断された場合は、再実行時に以前の状態へ復帰する。実インストールに変更を加えずに確認する手順は [オフライン検証](verification.md#コードとオフラインの確認) を参照する。 [Rust版の導入手順](../user/install.md)

フックの一括有効化は途中で失敗する場合がある。有効化を試みたフックは、無効化後も実行中のコールバックから元の関数を呼べるよう、トランポリンをプロセス終了まで保持する。撮影・UI・入力の状態はフック登録の成功後に公開する。

起動ワーカーは検証済みゲームイメージを受け取り、同じ設定の読み込み結果を撮影とカメラ設定に渡す。撮影用フックを登録できた場合に、撮影枠・入力・カメラ設定を有効にする。セットアップ実行中はゲーム実行ファイルを読み取り専用で排他的に開き、復旧と差し替えが完了するまで新規起動を防ぐ。 [起動ワーカー](../../rust/src/runtime.rs) · [セットアップ](../../rust/src/installer.rs)

ネイティブのシャッター・描画・保存フックは `photo_capture/native.rs` に置く。保存関数の入口で撮影IDを関連付け、その呼び出し内の読み戻しだけに設定を反映する。画像に触る処理は `photo_capture/readback.rs` が、保存コールバックの有効期間内に形式と寸法を確認して処理する。 [描画と保存のフック](../../rust/src/photo_capture/native.rs) · [画像バッファ](../../rust/src/photo_capture/readback.rs)

撮影枠の実機検証では、下キー長押しによるフォトモード入場直後にクラッシュした。ダンプでは、撮影枠のアスペクト比を設定する呼び出しが `IVROverlay_028` の隣の取得関数に入り、値を書き込む先が無効だった。撮影枠と利き目の関数位置を、インターフェースのバージョンごとに公式Cヘッダーと照合した。個別の数値テストに加え、フォトモード入場と撮影枠の表示・非表示を実際に通す必要がある。 [OpenVRのCヘッダー](https://github.com/ValveSoftware/openvr/blob/master/headers/openvr_capi.h) · [Rustの撮影枠](../../rust/src/openvr_frame.rs)

2026年11月29日、ビルド186923と修正版Rust DLLをSteam Frameで確認した。通常セーブの検証用コピーで下キー長押しからフォトモードに入り、宇宙ステーション内と地上で保存された2560×1440のJPEGを計7枚確認した。いずれも開け、フレーム外周の欠けは目視で見当たらなかった。修正版の適用から正常終了までNMSの新しいクラッシュダンプはなかった。この回は復帰後のFPSとGPUメモリの比較を計測していない。検証後は通常セーブとマルチプレイ設定を復元し、通常セーブがバックアップの69ファイルと一致することを照合した。

対応ビルドの標準保存経路では、形式10の画像に幅×高さ×8バイトを確保し、同期読み戻し後にエンコードする。グリフ合成はその間に対象行をローカルバッファに読み、合成後に書き戻す。通常描画の命令処理は撮影命令や復帰が保留されているときだけ撮影状態をロックする。SteamVRへの入力問い合わせも入力状態のロックの外で行う。グリフ画像は撮影解像度に合わせて初期化時に拡縮する。 [保存と描画命令](../../rust/src/photo_capture.rs) · [入力](../../rust/src/openvr_input.rs) · [グリフ](../../rust/src/address.rs)

VR起動時に設定を読み、実効解像度が変わった場合は、インストール済みの標準描画素材から撮影用パイプラインだけを再生成する。ファイル名は固定し、パイプライン、準備済み寸法、セットアップ記録を同じトランザクションで更新する。中断した更新は次回起動で復旧する。ゲームがMODファイルを調べる前に終えるため、DLLの起動処理ではファイル操作とデータ変換だけを同期実行し、ゲーム内フックの登録は従来のワーカーで行う。 [起動処理](../../rust/src/lib.rs) · [セットアップと復旧](../../rust/src/installer.rs) · [DLL起動時の制約](https://learn.microsoft.com/en-us/windows/win32/dlls/dynamic-link-library-best-practices)

2026年11月29日のSteam Frame実機検証では、セットアップ後の2560×1440から手動設定だけを1920×1080に変更した。SteamからVRで通常起動すると、ゲームがVRモードに入る前に撮影用パイプラインと準備済み寸法が更新された。生成した素材は1920×1080の参照出力と一致し、基地用パイプラインのハッシュとセットアップ記録も照合できた。宇宙ステーション内で撮影したJPEGは1920×1080で開け、Steamのログではゲームが正常終了した。検証後は通常セーブとマルチプレイ設定を復元し、通常セーブの69ファイルと元の撮影設定・2560×1440のパイプラインを検証前の記録と照合した。
