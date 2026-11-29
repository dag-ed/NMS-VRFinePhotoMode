# 開発者向けビルド・リリース手順

## 仕様の更新

個別の変更範囲と完了条件は依頼やIssueに記録します。複数の変更にわたって維持する挙動は [VRフォトモード仕様](docs/spec/vr-photo.md) を更新し、利用者の操作や設定に影響する差分は [利用者向けREADME](README.md) や [配布ZIPの導入案内](research/README-stock-photo.md) に反映します。

既存の実装、描画経路、調査結果、再検証の手順は [技術資料](research/notes/index.md) から参照できます。

## ソースからのビルド

[Windows x64版のPython 3.13](research/README-stock-photo.md#windowsへのpython導入) と、Visual Studio 2022の「C++によるデスクトップ開発」ワークロードを用意します。

```powershell
py -3.13 build_release.py --edition all
```

このコマンドで依存関係とOpenVRヘッダーを取得し、DLLのコンパイルとテスト、ZIPの展開検査を行います。出力は `dist/NMSVR_FinePhotoMode_Windows.zip` と `dist/NMSVR_FinePhotoMode_DLL.zip` です。片方だけをビルドする場合は `--edition launcher` または `--edition dll` を使います。

DLL版は公式の組み込み用Windows x64版CPythonと依存ライブラリを含み、展開検査も同梱の `python.exe` で行います。両版ともゲーム由来の素材は利用者のSteamインストールから生成します。

## GitHub Actionsとリリース

[Build Windows ZIP](.github/workflows/build-windows.yml) は同じビルドコマンドを使います。`main` へのpush、プルリクエスト、手動実行のZIPは、各実行のArtifactsで取得できます。

バージョンは [Semantic Versioning 2.0.0](https://semver.org/) に準じ、Gitタグは `vMAJOR.MINOR.PATCH` とします。直近のリリースからの変更に応じて、互換性を保つ修正では `PATCH`、機能追加では `MINOR` を上げます。`v0` 系列では互換性を崩す変更も `MINOR` を上げ、`MINOR` を上げるときは `PATCH` を `0` に戻します。メンテナーが明示的に `v1.0.0` への移行を指示するまでは `v0` 系列を維持します。

配布したいコミットにバージョンタグを付けてpushすると、ビルド成功後に同名のGitHub Releaseが公開され、両方のZIPが添付されます。以下のタグは実際に配布するバージョンに置き換えてください。

```powershell
git tag -a v0.2.0 -m "Release v0.2.0"
git push origin refs/tags/v0.2.0
```
