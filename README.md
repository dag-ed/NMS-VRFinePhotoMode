# No Man’s Sky VR Photo Mode

SteamVR向けのフォトモードMODです。ゲーム内シャッターで単眼の写真を撮影でき、初期設定は2560×1440です。配布ZIPはWindows Steam版の内部ビルド186923に対応します。

- フォトモードの時間停止と再開を、非VR版と同じゲーム本体の判定に合わせます。
- VRのマスクと周辺減光を撮影時に除き、ゲームの設定に従って水面・雲・屈折・光芒を描画します。
- 撮影枠とグリフ・銀河名の写し込みを個別に切り替えられます。
- Steam Frameの左十字キー下、Quest Touchの左Yの長押しでフォトモードに入れます。基地写真も単眼で保存できます。

## インストール

1. GitHubの **Releases** で目的のバージョンを開き、Assetsの `NMSVR_FinePhotoMode_Windows.zip` をダウンロードして展開します。
2. ゲームを終了します。Windows用64ビットPython 3.11で、展開先から `py -3.11 setup_photo.py` を実行します。依存関係を専用の仮想環境にセットアップし、Steamのゲームデータから素材を生成します。
3. セットアップが表示した起動オプションをSteamのゲームプロパティへ貼り付け、SteamVRでゲームを起動します。

Steamのインストールを自動で見つけられない場合は、`--game` にゲームのフォルダーを指定します。操作や設定の詳細は [導入手順](research/README-stock-photo.md) にあります。

## ソースからのビルド

64ビットPython 3.11と、Visual Studio 2022の「C++によるデスクトップ開発」ワークロードを用意します。

```powershell
py -3.11 build_release.py
```

このコマンドで依存関係とOpenVRヘッダーを取得し、DLLのコンパイルとテスト、ZIPの展開検査を行います。出力は `dist/NMSVR_FinePhotoMode_Windows.zip` です。GitHub Actionsも同じコマンドを使います。配布ZIPにはMODのコードとDLLが入り、ゲーム由来の素材は各自のSteamインストールから生成します。

## リリース

配布したいコミットに `v1.2.3` のようなバージョンタグを付け、タグをpushすると、GitHub Actionsがビルド結果のZIPを添付して、同名のGitHub Releaseを公開します。タグは実際に配布するバージョンに置き換えてください。

```powershell
git tag -a v1.2.3 -m "Release v1.2.3"
git push origin refs/tags/v1.2.3
```

`main` へのpush、プルリクエスト、手動実行のZIPは、**Build Windows ZIP** のArtifactsで取得できます。
