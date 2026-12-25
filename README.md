<p align="center">
  <img src="assets/puwvga-256.png" width="112" alt="puwvga icon">
</p>

<h1 align="center">puwvga</h1>

<p align="center"><b>One control panel for Intel, NVIDIA and AMD.</b></p>

<p align="center">
  Color, resolution, laptop GPU switching and driver settings, all in one window.<br>
  Free, open source, written in Rust.
</p>

<p align="center"><b>English</b> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.zh.md">简体中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.th.md">ไทย</a> · <a href="https://github.com/erikpuw/puwvga/releases/latest"><img src="https://img.shields.io/github/v/release/erikpuw/puwvga?label=Latest" alt="Latest release" valign="middle"></a></p>

<p align="center"><img src="assets/screenshots/dashboard-en.png" width="100%" alt="Hardware overview"></p>

> I got tired of every GPU vendor having its own control panel, so the idea was to bring all the settings into one place.
>
> erikpuw

> Download puwvga only from this repository ([github.com/erikpuw/puwvga](https://github.com/erikpuw/puwvga)) under [Releases](https://github.com/erikpuw/puwvga/releases). Copies from other sites may have been modified.

[Install](#install) · [What it does](#what-it-does) · [Screenshots](#screenshots) · [Not ready yet](#not-ready-yet) · [Privacy](#privacy) · [Build](#build)

## Install

Download `puwvga-setup-*-x64.exe` (~2.4 MB) from the [latest release](https://github.com/erikpuw/puwvga/releases/latest) and run it. If puwvga is already open, close it first. It runs on 64-bit Windows 10 and 11.

<details>
<summary>Windows shows a warning on first run?</summary>

The app is not code-signed yet, so SmartScreen may show "Windows protected your PC". If you downloaded it from this repository, click More info, then Run anyway.

</details>

## What it does

| Feature | What you can do |
|---|---|
| Color | Adjust brightness, contrast, gamma, saturation and hue for each display. The colors stay with that display when you switch GPUs. |
| Display Mode (MUX) | On supported laptops, choose Auto, Optimus or the NVIDIA GPU from the Dashboard. You do not need NVIDIA App. |
| Display | Change resolution, refresh rate and scaling. If the picture goes wrong, it reverts after 15 seconds. |
| NVIDIA settings | G-SYNC, DLSS, Low Latency, VSync, frame rate limit, RTX Video Super Resolution and more. |
| Intel settings | Sharpening, noise reduction, contrast and skin tone for video, plus the 3D options your driver supports. |
| Auto-apply color | Turn on "Auto-apply color on logon and unlock" in Settings to get your colors back each time you sign in. |
| Six languages | Pick a language in Settings. The installer has the same list. Light and dark themes can follow Windows. |

Changes are saved as you make them.

## Screenshots

| Color and brightness | 3D and video |
|---|---|
| ![Color and brightness](assets/screenshots/color-en.png) | ![3D and video](assets/screenshots/graphics-en.png) |

## Not ready yet

- Combining several displays into one is a layout preview for now.
- Intel VRR and AMD FreeSync cannot be switched from the app yet.
- AMD color controls have not been tested on a real AMD card, and AMD 3D and video settings are view only.

## Privacy

puwvga has no account and collects no usage data. It does not overclock or touch your game files, and closing the window closes the app.

## Build

You need Rust and the Windows 10/11 SDK.

```powershell
cargo test --workspace
cargo build --release -p puwvga-ui
cargo build --release -p puwvga-installer
```

## License

puwvga is released under the [Apache License 2.0](LICENSE).
