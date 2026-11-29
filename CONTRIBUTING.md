# 開発者向けビルド・リリース手順

## ソースからのビルド

64ビットPython 3.11と、Visual Studio 2022の「C++によるデスクトップ開発」ワークロードを用意します。

```powershell
py -3.11 build_release.py
```

このコマンドで依存関係とOpenVRヘッダーを取得し、DLLのコンパイルとテスト、ZIPの展開検査を行います。出力は `dist/NMSVR_FinePhotoMode_Windows.zip` です。配布ZIPにはMODのコードとDLLが入り、ゲーム由来の素材は各利用者のSteamインストールから生成します。

## GitHub Actionsとリリース

[Build Windows ZIP](.github/workflows/build-windows.yml) は同じビルドコマンドを使います。`main` へのpush、プルリクエスト、手動実行のZIPは、各実行のArtifactsで取得できます。

バージョンは [Semantic Versioning 2.0.0](https://semver.org/) に準じ、Gitタグは `vMAJOR.MINOR.PATCH` とします。直近のリリースからの変更に応じて、互換性を保つ修正では `PATCH`、機能追加では `MINOR` を上げます。`v0` 系列では互換性を崩す変更も `MINOR` を上げ、`MINOR` を上げるときは `PATCH` を `0` に戻します。メンテナーが明示的に `v1.0.0` への移行を指示するまでは `v0` 系列を維持します。

配布したいコミットにバージョンタグを付けてpushすると、ビルド成功後に同名のGitHub Releaseが公開され、ZIPが添付されます。以下のタグは実際に配布するバージョンに置き換えてください。

```powershell
git tag -a v0.2.0 -m "Release v0.2.0"
git push origin refs/tags/v0.2.0
```
