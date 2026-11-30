# 検証手順と確認範囲

## 比較に使う画像とログ

| 入力 | 確認できる範囲 |
| --- | --- |
| 非VRのゲーム内シャッター | ゲーム標準の保存、画角、表示効果、時間停止の基準。ゲーム本体のバージョンとクライアント設定を記録する。 |
| VR表示／VRハンドフレーム | 通常のVR描画に何が出ていたかを照合する。クロップ、両眼・単眼の違い、表示からの取得経路を記録する。 |
| VRのゲーム内シャッター | MODの対象となる保存画像。解像度のヘッダー、端までの描画、姿勢、目印、描画効果を調べる。 |
| 同じ命令のログとRGBA16F | 選択したステージ、変数のコピー、実際の描画先、JPEG前の色・深度・マスクなどを結び付ける。 |

場面の時刻、カメラ位置、天候、水面の状態、FSR、霧・雲品質をできる範囲で揃える。同じフォトモード中に採ったVR表示と保存画像は、体積雲や水面の大きな欠落を検出する基準になる。反射の強度や色まで比較する場合は海況・角度・設定を揃える。設定差に従った描画は期待どおり。最終工程のログでフラグが有効でも、出力の生成や書き込みを確かめるには、添付テクスチャ、画素の目印、または同じ場面のA/B比較を使う。

旧版の診断ログを読む場合は、`vr_photo/logs` にあるSteamランチャーとpyMHFの記録を使う。 `Photo target size`、`Sized photo scene`、`Photo dispatch entered/finished`、`Stock photo readback`、`Photo Combine readback`、`Stock shutter scene variables` は、入場・対象の描画・保存前の状態を順に追う目印。基地写真は `Base thumbnail mono`、水面診断は `Water diagnostic shutter` のチケットを使う。

Rust配布版ではゲームとSteamVRの記録、保存画像、セットアップ時のファイルを照合する。ゲーム本体のバージョン、モード、写真のファイル名、撮影順、終了時刻を一緒に控える。公開文書やIssueへ転載するときは、セーブや位置情報を分離し、再検証に必要な部分を選ぶ。

## ゲームを実際に起動する比較

準備から撮影・復帰までの操作は [実機での検証](hardware-verification.md) と [仮想HMDでの検証](virtual-hmd.md) にある。

- **セーブ保護**。最新の通常セーブをバックアップしてハッシュを照合し、ゲームとSteamを終了してから検証環境を隔離する。以前の場面はチェックポイントのコピーを使う。宇宙の右半分の再現には、宇宙で船外になった00:26のクリエイティブセーブのコピーを使った。基地やコルベットでリソース負荷が高い場合は、最新通常セーブを保存したうえで、その検証用コピーを使う。
- **復帰**。ゲームとSteamを終了し、元の通常セーブと設定を復元。テスト中に変更したSteam Cloudや起動設定を戻し、セーブを照合する。中断した場合は `save_guard.py status` を確認して復元から再開する。操作の順序はAGENTS.mdを参照。 [セーブ保護の方針](../../AGENTS.md#セーブを使う検証) · [復元ツール](../../tools/save/save_guard.py)
- **非VR**。7.14で行った読み取り専用観測は `Observe-Photo.ps1` を使う。スクリプトがハッシュを確認し、モード、UI、停止要求、カメラノードを取る。非VR入力や撮影を自動化するツールは対象ビルド、フォアグラウンド、隔離セッションを事前に確認する。 [7.14観測](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/Observe-Photo.ps1) · [非VR撮影スクリプト](https://github.com/dag-ed/NMS-VRFinePhotoMode/blob/cc7fd56c9650451f004cb21feeb27f3bf79a8d73/research/Test-DesktopShutter.ps1)
- **仮想HMD**。隔離したSteamVR設定とテスト用のOpenVRドライバーでHMDと左右Touchを登録する。頭・手の姿勢、トリガー、グリップ、ボタン、スティックはテスト用の状態ファイルから渡す。VRのゲーム画面やMODの警告は、ゲームが受け取る仮想コントローラー入力で進める。既存の撮影試験では入場をゲーム標準の処理から呼び、シャッターは仮想右トリガーで操作した。仮想HMDはSteam Frame実機の光学系、入力、転送負荷の代わりにはならない。 [仮想デバイスの実装](../../tools/virtual-hmd/photo_hands.cpp) · [仮想入力の指定](../../tools/virtual-hmd/set_test_hand.py)
- **実機**。Steam Frameでは時間停止・退出、風景・宇宙船、グリフ表示切り替え、長押し、身体と胸部プレート、水上・水中の撮影を過去に確認した。再試験する際は結果が得られる最小の場面を選び、連続撮影や通常プレイへ復帰した経路を実際に操作する。配布版の検証ではZIPから導入したDLLと、ゲーム側のDLLを照合する。

### VRフォト設定の確認

仮想Touchで左Yの長押しから入場し、右トリガーで1920×1080の写真を保存できた。同じ起動中に設定ファイルの垂直画角を60度から45度に変えると、フォトモードへの入り直しで撮影枠と保存画像の両方の画角が変わった。撮影枠とグリフ・銀河名のオフも入り直しで反映された。解像度を1280×720に変更してVRで再起動すると、撮影用の描画素材が自動更新され、ゲーム内シャッターのJPEGが1280×720になった。

仮想Touchでタイトル画面から「オプション」→「カメラ」を開き、画角と撮影枠・グリフの変更を「適用」で保存した。解像度を1920×1080（非VRの設定に従う）から1280×720に変えて適用すると、見出しの下に「再起動が必要です」と表示された。VRで再起動すると見出しが1280×720に変わって案内が消え、ゲーム内シャッターで1280×720のJPEGが保存された。 [仮想ポインターの操作](virtual-hmd.md#仮想コントローラーで操作する)

## コードとオフラインの確認

フォトモード入場直後のシャッターでは、撮影専用パイプラインの準備を確認する。読み込み中のシャッターでJPEGが作られないこと、案内がSteamVRに出ること、読み込み後のシャッターでレンズの設定が反映されたJPEGが保存されることを確認する。

ゲームはフォトモード用の保存先テクスチャを再利用する。シャッター時に保存前の読み戻しまで枠を確保し、その間の連打は直前のグリフ・ビネットの値を変更しない。退出後の描画でも投入時のチケットと同じシーンを照合する。読み戻しが来ない場合は8秒で期限切れとなる。異なるシーンの撮影も古い状態を引き継がない。

配布ビルドは、ゲームを用意せずにRustの標準テストとZIPの内容確認を実行する。セーブ保護ツールを変更した場合は、一時ディレクトリでバックアップ・復元を試すテストも実行する。

```powershell
cargo test --manifest-path rust/Cargo.toml --locked
py -3.13 -m unittest discover -s tools/save -p 'test_*.py'
```

対応ビルドを使う追加テストには、ゲームの実行ファイルのコピー、配布物と同じ素材を配置したステージング先、グリフ素材が必要。ステージング先の `GAMEDATA/MODS/NMSVR_FinePhotoMode_Rust` には生成した描画素材を置く。生成方法は [起動と配布構成](runtime.md#描画素材を単独で生成する) を参照。オフラインテストはゲームの初期化を省いて実行ファイルをマップし、解像度変更のテストは別の一時ディレクトリにコピーを作る。

```powershell
$env:NMSVR_TEST_STAGE = (Resolve-Path 'build/rust-package-test').Path
$env:NMSVR_TEST_EXE = Join-Path $env:NMSVR_TEST_STAGE 'Binaries/NMS.exe'
$env:NMSVR_TEST_GLYPH_DIR = Join-Path $env:NMSVR_TEST_STAGE 'Binaries/NMSVR_FinePhotoMode_Rust/vr_photo/assets'
$env:NMSVR_PAUSE_DECISION_OUT = Join-Path (Resolve-Path build).Path 'rust-pause-decision.bin'
cargo test --manifest-path rust/Cargo.toml --release --locked --target x86_64-pc-windows-msvc -- --include-ignored --test-threads=1
```

ネイティブ経路の比較には開発用Python環境へ `tools/offline/requirements.txt` の依存を導入する。停止判定の比較には上のテストが出力したバイト列を渡す。胸部プレートの比較には `./packaging/build.ps1` で作ったDLLを指定する。

```powershell
py -3.13 -m pip install -r tools/offline/requirements.txt
py -3.13 tools/offline/check_stock_photo_pause.py --game $env:NMSVR_TEST_EXE --rust-decision $env:NMSVR_PAUSE_DECISION_OUT
py -3.13 tools/offline/test_vr_chest_armour.py --game $env:NMSVR_TEST_EXE --dll rust/target/x86_64-pc-windows-msvc/release/xinput9_1_0.dll
```

| 範囲 | 既存の検証 |
| --- | --- |
| Rustの撮影・設定 | 対象命令の照合と復帰、カメラ姿勢、描画素材、グリフ、コントローラー、セットアップの整合性。対応実行ファイルを使う追加テストでは、実際のフック登録と解像度素材の更新も確認する。 |
| 停止判定 | 512条件。非VR基準と、Rustが変更した判定での停止要求、時間刻み、退出時の結果を比較する。 |
| 胸部プレート | 24条件。本人・ネットワークモデル、VR／非VR、装備有無、他の呼び出し元を比較する。 |

[撮影と保存のテスト](../../rust/src/photo_capture.rs) · [描画素材と起動時の更新](../../rust/src/installer.rs) · [セーブのテスト](../../tools/save/test_save_guard.py) · [停止判定の比較](../../tools/offline/check_stock_photo_pause.py) · [胸部の比較](../../tools/offline/test_vr_chest_armour.py)

## 性能の確認と残件

通常セーブで一枚撮ってフォトモードから戻るとFPSが下がり、別の入場でもう一枚撮って戻るとさらに下がったという報告がある。その後、同じフォトモード内の連続撮影では大きな低下を観測しなかった。前者の撮影前のメモリ値がなく、入退場の回数と場面も異なるのでメモリリークの確定には至っていない。

再現する場合は高負荷の検証用コピーで、撮影前の通常プレイ、フォトモード入場と撮影、退出後しばらくの通常プレイを2回以上記録する。同じ入場内の連続撮影、撮らずに退出、同じ場面に居るだけの基準と比べる。 `Measure-PhotoMemory.ps1` のプロセスのprivate bytes、GPUの専用と共有メモリ、ローカル時刻を、写真・退出のログとSteamVRのフレーム供給や再投影と照合する。撮影用リソースを保持する場合、初回だけの増加と毎回の増加を区別する。PC側のレンダリングとSteam Frameへの配信は別々に計測する。 [GPUメモリ観測](../../tools/diagnostics/Measure-PhotoMemory.ps1) · [旧版の再入場問題](history.md#独立カメラとリソースの寿命)

| 未確定または追加確認の条件 | 現時点までの根拠 |
| --- | --- |
| 別プレイヤーと合流した状態の撮影 | 非VR相当の停止条件はオフラインで一致。実機合流での撮影は未確認。 |
| パルスドライブ中の押下から停止まで | 定期確認を使った旧版で遅れの報告。現行はイベントでゲーム判定を利用する。押下からの実測は未確認。 |
| Quest実機での長押し | ゲームの割り当てを旧C++版とRustの入力テストで確認。実機でのボタン操作は未確認。 |
| 通常プレイに戻るたびに発生するFPS低下 | 報告あり。安定回の計測はあるが、同じ再入場条件での比較が必要。 |
| ジェットパックの噴煙 | 通常VRでも見えないとの報告。生成と本人視点の表示条件は切り分け保留。 |
| 水の反射・ブルーム・被写界深度・レンズフレアの細部 | 非VR固有の処理や履歴利用がある。水面や厚い雲が写ることを確認した場面と、個別効果の見え方を同条件で比較する試験は区別する。 |
