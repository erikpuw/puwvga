<p align="center">
  <img src="assets/puwvga-256.png" width="112" alt="puwvga icon">
</p>

<h1 align="center">puwvga</h1>

<p align="center"><b>One control panel for Intel, NVIDIA and AMD.</b></p>

<p align="center">
  Color, resolution, scaling, Display Mode (MUX) and each vendor's 3D settings, in a single window.<br>
  Written in Rust, ~2.3 MB installer, no WebView, nothing left running in the background, no Visual C++ Redistributable needed.
</p>

<p align="center"><a href="README.vi.md">Tiếng Việt</a> · <b>English</b> · <a href="https://github.com/erikpuw/puwvga/releases/latest"><img src="https://img.shields.io/github/v/release/erikpuw/puwvga?label=Latest" alt="Latest release" valign="middle"></a></p>

> I got tired of every GPU vendor having its own control panel, so the idea was to bring all the settings into one place.
>
> erikpuw

> **Download only from the author.** puwvga is published by its author (erikpuw) only at [github.com/erikpuw/puwvga](https://github.com/erikpuw/puwvga). Copies from anywhere else (download sites, other repositories, repackaged builds, files passed around online) are outside the author's control and not guaranteed: they may have been modified or had code injected. Use only the builds under this repository's [Releases](https://github.com/erikpuw/puwvga/releases).

![Hardware overview](assets/screenshots/dashboard-en.png)

## Features

| Feature | What it does |
|---|---|
| **GPU detection** | Finds every GPU in the machine (single-GPU desktop or iGPU + dGPU laptop) and maps each display to the GPU that drives it. |
| **Color** | On Intel iGPU displays with a hardware 1D LUT, brightness, contrast and gamma are written straight to IGCL's 1D LUT block with power-event persistence, so games running on the dGPU under Optimus do not reset your colors. On NVIDIA, AMD or panels without a hardware 1D LUT, those controls use the Windows gamma ramp. Saturation and hue go through the driver: Intel IGCL's HueSat block, NVIDIA Digital Vibrance, AMD `ADL2_Display_Color_Set`. Intel also gets LACE (Dynamic Contrast Enhancement). |
| **Color follows the panel** | Color settings are stored per panel EDID, not per GPU. After a MUX switch, coming back to the app re-applies them on the new GPU. |
| **Display Mode (MUX)** | Pick Auto, Optimus or NVIDIA GPU and it switches right away. The app sends the request straight to the driver's `NVDisplay.Container` service, the same way NVIDIA Control Panel's Apply does, so neither NVIDIA App nor Control Panel is needed. No admin rights required. |
| **Resolution** | Changes resolution and refresh rate through Windows CCD, with a 15-second auto-revert if you don't confirm. |
| **Scaling, Sharpness** | Intel: scaling, Retro/Integer Scaling and sharpness through IGCL. NVIDIA and AMD: scaling through Windows CCD. |
| **G-SYNC** | Turns global G-SYNC on or off through DRS (`VRR_MODE`). |
| **NVIDIA 3D settings** | Written straight to DRS, with the same keys and values NVIDIA App and Control Panel write: DLSS Override (model preset, Super Resolution, Frame Generation on RTX 50), Smooth Motion, Low Latency (Off/On/Ultra), CUDA Sysmem Fallback, GPU App Assignment, Max FPS, OpenGL GDI, power management, RTX Dynamic Vibrance, Shader Cache, VSync (including Adaptive), Vulkan/OpenGL Present, anisotropic filtering, FXAA, Transparency AA, MFAA, Background FPS, texture filtering, Threaded Optimization. Settings the driver hides from the public DRS calls are read and written through the `GetSetting`/`SetSetting` pair NVIDIA Profile Inspector uses, with no NVIDIA App and no admin rights. Changes made in NVIDIA App or Control Panel show up after **Refresh** on the Dashboard, or when puwvga is reopened. Driver reads and writes run on a background thread, so the window never stalls. |
| **NVIDIA video** | What NVIDIA Control Panel's two Video pages hold: video color (brightness, contrast, hue, saturation, Full/Limited dynamic range, NVIDIA color or the video player's), edge enhancement, noise reduction, inverse telecine, and RTX Video Super Resolution (off, auto, levels 1–4). These are not in DRS. puwvga reads and writes them through the driver's NVDisplay.Container service, the same path NVCP uses, so no administrator rights are needed. While the laptop panel runs on the iGPU (Optimus), only Super Resolution is listed, as in NVCP. |
| **Intel 3D and video settings** | Through IGCL `ctlGetSet3DFeature` and `ctlGetSetVideoProcessingFeature`, listing only what the driver reports as supported, with the driver's own ranges: Adaptive Tessellation, Sharpening Filter; video: Sharpness, Noise Reduction, Adaptive Contrast Enhancement, Skin Tone, Color Correction. |
| **Auto-apply color** | The `puwvga_ApplyColor` Task Scheduler task runs `puwvga.exe --apply-only` on logon and unlock, applies color and exits. |
| **Six languages, light and dark** | Tiếng Việt, English, 简体中文, 한국어, 日本語 and ไทย, in both the app and the installer. Light and dark theme follow Windows 11. |
| **Presets** | Every change is saved to `puwvga.presets.json` next to the exe, or `%APPDATA%\puwvga\` when that folder is read-only. |

### Locked or not yet verified

These show up in the UI but are not written to the driver yet, or have not been tested on real hardware:

- **Display spanning** (NVIDIA Mosaic, Intel Combined Display, AMD Eyefinity): layout preview only. The driver spanning call is locked until it is tested on a multi-monitor machine.
- **Intel VRR, AMD FreeSync**: no switch API wired yet, locked.
- **AMD**: color follows the ADL SDK but has not been tested on AMD hardware. AMD 3D and Video settings are locked and read-only.
- **NVIDIA App-only items** (BatteryBoost, Image Scaling, DSR, RTX HDR, PhysX) are not in DRS, so puwvga does not show them.

## Screenshots

| Color and brightness | 3D and Video |
|---|---|
| ![Color and brightness](assets/screenshots/color-en.png) | ![3D and Video](assets/screenshots/graphics-en.png) |

## Install and use

1. If puwvga is already running, close it first so the installer can replace the exe.
2. Download `puwvga-setup-v*-x64.exe` (~2.3 MB) from [Releases](https://github.com/erikpuw/puwvga/releases/latest) and run it to install (creates Start Menu and Desktop shortcuts and an entry under Windows Settings > Apps for uninstalling).
3. Open the app, pick a display on the Color or Display page and adjust. Changes are saved immediately.
4. To have color re-applied after logon or unlock, turn on **Auto-apply color on logon and unlock** in Settings.

Releases are not code-signed yet. On first run Windows SmartScreen may show "Windows protected your PC": choose **More info**, then **Run anyway** if you downloaded it from this repository.

## What puwvga does not do

puwvga only configures displays and drivers. It does not load `nvml.dll`, read temperatures, clocks or fan speeds, draw an overlay, record the screen, ask for an account, overclock, or edit game config files. Closing the window exits the app.

## Source layout

| Crate | Role |
|---|---|
| `puwvga-core` | Data model, `GpuBackend` trait, `SettingDescriptor`, texts in six languages, preset JSON. |
| `puwvga-win32` | DXGI, Windows CCD (resolution, scaling, display mapping), gamma ramp, theme, Task Scheduler. |
| `puwvga-intel` | Loads `ControlLib.dll` (Intel IGCL) at runtime. |
| `puwvga-nvidia` | Loads `nvapi64.dll` and DRS. Display Mode goes through NvXDCore's `IStateData` COM interface in `NVDisplay.Container`. |
| `puwvga-amd` | Loads `atiadlxx.dll` (AMD ADL2) at runtime. |
| `puwvga-ui` | `eframe`/`egui` user interface. |
| `puwvga-installer` | Installer and uninstaller written in Rust. |

`installer/puwvga.iss` is a backup Inno Setup 6 script for packaging.

## Building

You need the Rust `x86_64-pc-windows-msvc` target and the Windows 10/11 SDK (`rc.exe`). `.cargo/config.toml` already sets `-C target-feature=+crt-static` to link the VC++ runtime statically.

```powershell
# Run all tests
cargo test --workspace

# Build the app
cargo build --release -p puwvga-ui

# Build the installer (after building puwvga-ui)
cargo build --release -p puwvga-installer
```

## License

[Apache License 2.0](LICENSE).
