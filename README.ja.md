<p align="center">
  <img src="assets/puwvga-256.png" width="112" alt="puwvga のアイコン">
</p>

<h1 align="center">puwvga</h1>

<p align="center"><b>Intel、NVIDIA、AMD をまとめて扱えるコントロールパネル。</b></p>

<p align="center">
  色、解像度、ノート PC の GPU 切り替え、ドライバーの設定を 1 つのウィンドウで行えます。<br>
  無料のオープンソースで、Rust で書かれています。
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.zh.md">简体中文</a> · <b>日本語</b> · <a href="README.ko.md">한국어</a> · <a href="README.th.md">ไทย</a> · <a href="https://github.com/erikpuw/puwvga/releases/latest"><img src="https://img.shields.io/github/v/release/erikpuw/puwvga?label=%E6%9C%80%E6%96%B0%E7%89%88" alt="最新版" valign="middle"></a></p>

<p align="center"><img src="assets/screenshots/dashboard-ja.png" width="100%" alt="ハードウェアの概要"></p>

> GPU メーカーごとにコントロールパネルが違うのにうんざりして、設定を 1 か所にまとめようと思いました。
>
> erikpuw

> puwvga は、このリポジトリ（[github.com/erikpuw/puwvga](https://github.com/erikpuw/puwvga)）の [Releases](https://github.com/erikpuw/puwvga/releases) からのみダウンロードしてください。ほかのサイトのものは改変されている可能性があります。

[インストール](#インストール) · [できること](#できること) · [スクリーンショット](#スクリーンショット) · [未対応の機能](#未対応の機能) · [プライバシー](#プライバシー) · [ビルド](#ビルド)

## インストール

[最新版](https://github.com/erikpuw/puwvga/releases/latest)から `puwvga-setup-*-x64.exe`（約 2.4 MB）をダウンロードして実行します。puwvga を開いている場合は、先に閉じてください。64 ビット版の Windows 10 と 11 で動作します。

<details>
<summary>初回起動時に Windows の警告が出る場合</summary>

アプリにはまだコード署名がないため、SmartScreen が「Windows によって PC が保護されました」と表示することがあります。このリポジトリからダウンロードしたものであれば、「詳細情報」、「実行」の順にクリックしてください。

</details>

## できること

| 機能 | 内容 |
|---|---|
| 色 | ディスプレイごとに明るさ、コントラスト、ガンマ、彩度、色相を調整できます。GPU を切り替えても、色の設定はそのディスプレイに残ります。 |
| Display Mode (MUX) | 対応するノート PC では、「概要」ページで自動、Optimus、NVIDIA GPU を選べます。NVIDIA App は不要です。 |
| ディスプレイ | 解像度、リフレッシュレート、拡大方法を変更できます。画面がおかしくなっても、15 秒後に元に戻ります。 |
| NVIDIA の設定 | G-SYNC、DLSS、低遅延、垂直同期、フレームレート制限、RTX Video Super Resolution などを変更できます。 |
| Intel の設定 | 動画のシャープネス、ノイズ除去、コントラスト、肌の色と、ドライバーが対応する 3D 設定を変更できます。 |
| 色の自動適用 | 設定で「サインイン時とロック解除時に色を自動適用」をオンにすると、サインインのたびに色が元どおりになります。 |
| 6 つの言語 | 言語は設定で選べます。インストーラーにも同じ一覧があります。ライトとダークのテーマは Windows に合わせられます。 |

変更はその場で保存されます。

## スクリーンショット

| 色と明るさ | 3D とビデオ |
|---|---|
| ![色と明るさ](assets/screenshots/color-ja.png) | ![3D とビデオ](assets/screenshots/graphics-ja.png) |

## 未対応の機能

- 複数の画面を 1 つに結合する機能は、今のところ配置のプレビューだけです。
- Intel VRR と AMD FreeSync は、まだアプリから切り替えられません。
- AMD の色調整は実際の AMD カードで試していません。AMD の 3D とビデオの設定は表示のみです。

## プライバシー

puwvga にアカウントは不要で、使用状況も収集しません。オーバークロックやゲームファイルの変更は行わず、ウィンドウを閉じるとアプリも終了します。

## ビルド

Rust と Windows 10/11 SDK が必要です。

```powershell
cargo test --workspace
cargo build --release -p puwvga-ui
cargo build --release -p puwvga-installer
```

## ライセンス

puwvga は [Apache License 2.0](LICENSE) で公開しています。
