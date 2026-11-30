# 開発者向けビルド・リリース手順

## 仕様の更新

個別の変更範囲と完了条件は依頼やIssueに記録します。複数の変更にわたって維持する挙動は [VRフォトモード仕様](docs/spec/vr-photo.md) を更新し、利用者の操作や設定に影響する差分は [利用者向けREADME](README.md) や [配布ZIPの導入案内](docs/user/install.md) に反映します。

仕様とテストの作成、ブランチ、PRの独立レビューは開発ガイドに従います。 [修正の進め方](AGENTS.md#修正の進め方)

既存の実装、描画経路、調査結果、再検証の手順は [技術資料](docs/development/index.md) から参照できます。

## ディレクトリ構成

| 場所 | 内容 |
| --- | --- |
| `rust/` | 配布DLL、セットアップ、素材生成、Rustのテスト |
| `packaging/` | 配布ZIPのビルド、導入コマンド、既定の撮影設定 |
| `docs/user/` | 利用者向けの導入・設定ガイド。ZIPにも同梱 |
| `docs/spec/`、`docs/development/` | 維持する仕様、内部実装、調査・検証記録 |
| `tools/`、`skills/` | 開発時に使うセーブ保護、診断、オフライン・VR検証のツールと手順 |

## ソースからのビルド

Windows x64のMSVC向けRustツールチェーンと、Visual Studio 2022の「C++によるデスクトップ開発」ワークロードを用意します。ZIPに標準ライブラリの著作権表示を入れるため、Rustの `rust-docs` コンポーネントもインストールします。

```powershell
./packaging/build.ps1
./packaging/build.ps1 -Asi
```

各コマンドはロック済みの依存関係を使い、Rustのテスト、モジュールとセットアップ実行ファイルのビルド、ZIPの内容確認を行います。DLL版は `dist/NMSVR_FinePhotoMode_Rust.zip`、ASI版は `dist/NMSVR_FinePhotoMode_ASI.zip` に出力します。ゲーム由来の素材は利用者のSteamインストールから生成します。

対応ゲーム実行ファイルを使う比較や仮想HMDの準備は任意です。配布ビルドとは別に実行します。 [検証手順](docs/development/verification.md)

## GitHub Actionsとリリース

[Build Windows ZIP](.github/workflows/build-windows.yml) は上の両コマンドを使います。`main` へのpush、プルリクエスト、手動実行のZIPは、各実行のArtifactsで取得できます。

`main` の成功ビルドでCargoの依存クレートとそのコンパイル結果をキャッシュします。プルリクエストやリリースタグのビルドでもこのキャッシュを再利用できます。テストと配布ZIPの生成・検証は各実行で行います。

バージョンは [Semantic Versioning 2.0.0](https://semver.org/) に準じ、Gitタグは `vMAJOR.MINOR.PATCH` とします。直近のリリースからの変更に応じて、互換性を保つ修正では `PATCH`、機能追加では `MINOR` を上げます。`v0` 系列では互換性を崩す変更も `MINOR` を上げ、`MINOR` を上げるときは `PATCH` を `0` に戻します。メンテナーが明示的に `v1.0.0` への移行を指示するまでは `v0` 系列を維持します。

プルリクエストのWindowsビルドを確認して `main` にマージしてから、配布するバージョンを決めます。マージ後の `main` を取得し、リリース対象のコミットにタグを付けます。タグをpushすると、ビルド成功後に同名のGitHub Releaseが公開され、DLL版とASI版のZIPが添付されます。

```powershell
$version = 'v0.X.Y'
git switch main
git pull --ff-only origin main
git tag -a $version -m "Release $version"
git push origin "refs/tags/$version"
```
