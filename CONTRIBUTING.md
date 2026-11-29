# 開発者向けビルド・リリース手順

## ソースからのビルド

64ビットPython 3.11と、Visual Studio 2022の「C++によるデスクトップ開発」ワークロードを用意します。

```powershell
py -3.11 build_release.py
```

このコマンドで依存関係とOpenVRヘッダーを取得し、DLLのコンパイルとテスト、ZIPの展開検査を行います。出力は `dist/NMSVR_FinePhotoMode_Windows.zip` です。配布ZIPにはMODのコードとDLLが入り、ゲーム由来の素材は各利用者のSteamインストールから生成します。

## GitHub Actionsとリリース

[Build Windows ZIP](.github/workflows/build-windows.yml) は同じビルドコマンドを使います。`main` へのpush、プルリクエスト、手動実行のZIPは、各実行のArtifactsで取得できます。

配布したいコミットに `v1.2.3` のようなバージョンタグを付けてpushすると、ビルド成功後に同名のGitHub Releaseが公開され、ZIPが添付されます。タグは実際に配布するバージョンに置き換えてください。

```powershell
git tag -a v1.2.3 -m "Release v1.2.3"
git push origin refs/tags/v1.2.3
```
