<p align="center">
  <img src="assets/puwvga-256.png" width="112" alt="puwvga 图标">
</p>

<h1 align="center">puwvga</h1>

<p align="center"><b>Intel、NVIDIA 和 AMD 共用一个控制面板。</b></p>

<p align="center">
  颜色、分辨率、笔记本显卡切换和驱动设置，都在一个窗口里。<br>
  免费开源，用 Rust 编写。
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.vi.md">Tiếng Việt</a> · <b>简体中文</b> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.th.md">ไทย</a> · <a href="https://github.com/erikpuw/puwvga/releases/latest"><img src="https://img.shields.io/github/v/release/erikpuw/puwvga?label=%E6%9C%80%E6%96%B0%E7%89%88" alt="最新版" valign="middle"></a></p>

<p align="center"><img src="assets/screenshots/dashboard-zh.png" width="100%" alt="硬件概览"></p>

> 每家显卡厂商都有自己的控制面板，我用得烦了，于是想把这些设置放到一个地方。
>
> erikpuw

> 请只从本仓库（[github.com/erikpuw/puwvga](https://github.com/erikpuw/puwvga)）的 [Releases](https://github.com/erikpuw/puwvga/releases) 下载 puwvga。其他网站的版本可能被改动过。

[安装](#安装) · [功能](#功能) · [截图](#截图) · [尚未完成](#尚未完成) · [隐私](#隐私) · [构建](#构建)

## 安装

从[最新版](https://github.com/erikpuw/puwvga/releases/latest)下载 `puwvga-setup-*-x64.exe`（约 2.4 MB）并运行。如果 puwvga 已经打开，请先关闭。支持 64 位 Windows 10 和 11。

<details>
<summary>首次运行时 Windows 弹出警告？</summary>

应用还没有代码签名，SmartScreen 可能会显示“Windows 已保护你的电脑”。如果文件是从本仓库下载的，点击“更多信息”，再点击“仍要运行”。

</details>

## 功能

| 功能 | 可以做什么 |
|---|---|
| 颜色 | 为每台显示器调整亮度、对比度、伽马、饱和度和色调。切换显卡后，颜色仍跟随原来的显示器。 |
| Display Mode (MUX) | 在支持的笔记本上，可以在“概览”页选择自动、Optimus 或 NVIDIA 显卡，不需要 NVIDIA App。 |
| 显示器 | 更改分辨率、刷新率和缩放方式。如果画面异常，15 秒后会自动还原。 |
| NVIDIA 设置 | G-SYNC、DLSS、低延迟、垂直同步、帧率限制、RTX Video Super Resolution 等。 |
| Intel 设置 | 视频的锐化、降噪、对比度和肤色，以及驱动支持的 3D 选项。 |
| 自动应用颜色 | 在设置中打开“登录和解锁时自动应用颜色”，每次登录都会恢复你的颜色。 |
| 六种语言 | 在设置中选择语言，安装程序里也有同样的列表。浅色和深色主题可以跟随 Windows。 |

所有更改都会随时保存。

## 截图

| 颜色和亮度 | 3D 和视频 |
|---|---|
| ![颜色和亮度](assets/screenshots/color-zh.png) | ![3D 和视频](assets/screenshots/graphics-zh.png) |

## 尚未完成

- 多屏拼接目前只能预览布局。
- 暂时不能在应用里开关 Intel VRR 和 AMD FreeSync。
- AMD 的颜色调整还没有在真实的 AMD 显卡上测试过，AMD 的 3D 和视频设置只能查看。

## 隐私

puwvga 不需要账号，也不收集使用数据。它不会超频，也不会改动游戏文件，关闭窗口就会完全退出。

## 构建

需要 Rust 和 Windows 10/11 SDK。

```powershell
cargo test --workspace
cargo build --release -p puwvga-ui
cargo build --release -p puwvga-installer
```

## 许可证

puwvga 以 [Apache License 2.0](LICENSE) 发布。
