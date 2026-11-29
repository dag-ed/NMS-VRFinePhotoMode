# 開発者向けビルド・リリース手順

## 仕様の更新

個別の変更範囲と完了条件は依頼やIssueに記録します。複数の変更にわたって維持する挙動は [VRフォトモード仕様](docs/spec/vr-photo.md) を更新し、利用者の操作や設定に影響する差分は [利用者向けREADME](README.md) や [配布ZIPの導入案内](research/README-rust-photo.md) に反映します。

既存の実装、描画経路、調査結果、再検証の手順は [技術資料](research/notes/index.md) から参照できます。

## ソースからのビルド

Windows x64のMSVC向けRustツールチェーンと、Visual Studio 2022の「C++によるデスクトップ開発」ワークロードを用意します。ZIPに標準ライブラリの著作権表示を入れるため、Rustの `rust-docs` コンポーネントもインストールします。

```powershell
./build_rust_release.ps1
```

このコマンドでロック済みの依存関係を使い、Rustのテスト、DLLとセットアップ実行ファイルのビルド、ZIPの内容確認を行います。配布用の出力は `dist/NMSVR_FinePhotoMode_Rust.zip` です。ゲーム由来の素材は利用者のSteamインストールから生成します。

## GitHub Actionsとリリース

[Build Windows ZIP](.github/workflows/build-windows.yml) は同じビルドコマンドを使います。`main` とRust移植ブランチへのpush、プルリクエスト、手動実行のZIPは、各実行のArtifactsで取得できます。

バージョンは [Semantic Versioning 2.0.0](https://semver.org/) に準じ、Gitタグは `vMAJOR.MINOR.PATCH` とします。直近のリリースからの変更に応じて、互換性を保つ修正では `PATCH`、機能追加では `MINOR` を上げます。`v0` 系列では互換性を崩す変更も `MINOR` を上げ、`MINOR` を上げるときは `PATCH` を `0` に戻します。メンテナーが明示的に `v1.0.0` への移行を指示するまでは `v0` 系列を維持します。

プルリクエストのWindowsビルドを確認して `main` にマージしてから、配布するバージョンを決めます。マージ後の `main` を取得し、リリース対象のコミットにタグを付けます。タグをpushすると、ビルド成功後に同名のGitHub Releaseが公開され、Rust版ZIPが添付されます。

```powershell
$version = 'v0.X.Y'
git switch main
git pull --ff-only origin main
git tag -a $version -m "Release $version"
git push origin "refs/tags/$version"
```
