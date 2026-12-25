<p align="center">
  <img src="assets/puwvga-256.png" width="112" alt="Biểu tượng puwvga">
</p>

<h1 align="center">puwvga</h1>

<p align="center"><b>Một bảng điều khiển cho cả Intel, NVIDIA và AMD.</b></p>

<p align="center">
  Màu sắc, độ phân giải, scaling, Display Mode (MUX) và thiết lập 3D của từng hãng, gom vào một cửa sổ.<br>
  Viết bằng Rust, bộ cài ~2,3 MB, không WebView, không chạy nền, không cần cài Visual C++ Redistributable.
</p>

<p align="center"><b>Tiếng Việt</b> · <a href="README.md">English</a> · <a href="https://github.com/erikpuw/puwvga/releases/latest"><img src="https://img.shields.io/github/v/release/erikpuw/puwvga?label=B%E1%BA%A3n%20m%E1%BB%9Bi%20nh%E1%BA%A5t" alt="Bản mới nhất" valign="middle"></a></p>

> Tôi mệt mỏi với các điều khiển VGA của từng hãng, nên ý tưởng xuất phát các điều chỉnh về một nơi.
>
> erikpuw

> **Chỉ tải từ nguồn của tác giả.** puwvga do tác giả (erikpuw) phát hành duy nhất tại [github.com/erikpuw/puwvga](https://github.com/erikpuw/puwvga). Bản tải từ nơi khác (trang chia sẻ, kho khác, bản đóng gói lại, tệp gửi qua mạng) không do tác giả kiểm soát và không được đảm bảo: có thể đã bị sửa đổi hoặc chèn thêm mã. Hãy chỉ dùng bản ở mục [Releases](https://github.com/erikpuw/puwvga/releases) của kho này.

![Tổng quan phần cứng](assets/screenshots/dashboard-vi.png)

## Tính năng

| Tính năng | Làm gì |
|---|---|
| **Nhận diện GPU** | Tìm mọi GPU trên máy (máy bàn 1 VGA hoặc laptop iGPU + dGPU) và gán từng màn hình cho đúng GPU đang xuất hình. |
| **Màu sắc** | Trên Intel iGPU có 1D LUT, Brightness, Contrast và Gamma đi thẳng vào khối 1D LUT phần cứng của IGCL kèm cờ giữ cấu hình qua chuyển đổi nguồn, nên game chạy trên dGPU (Optimus) không làm reset màu. Với NVIDIA, AMD hoặc màn hình không có 1D LUT phần cứng, các mục này dùng Gamma Ramp của Windows. Saturation và Hue đi qua driver: khối HueSat của Intel IGCL, Digital Vibrance của NVIDIA, `ADL2_Display_Color_Set` của AMD. Intel có thêm LACE (Dynamic Contrast Enhancement). |
| **Màu đi theo màn** | Cấu hình màu lưu theo định danh EDID của tấm nền, không theo GPU. Đổi MUX xong quay lại app thì màu được áp lại lên GPU mới. |
| **Display Mode (MUX)** | Chọn Auto, Optimus hoặc NVIDIA GPU là chuyển ngay. App gửi lệnh thẳng tới service `NVDisplay.Container` của driver, giống nút Apply trong NVIDIA Control Panel, nên không cần NVIDIA App hay Control Panel. Không cần quyền admin. |
| **Độ phân giải** | Đổi độ phân giải và tần số quét qua Windows CCD, tự hoàn tác sau 15 giây nếu chưa xác nhận. |
| **Scaling, Sharpness** | Intel: Scaling, Retro/Integer Scaling và Sharpness qua IGCL. NVIDIA và AMD: Scaling qua Windows CCD. |
| **G-SYNC** | Bật tắt G-SYNC toàn cục qua DRS (`VRR_MODE`). |
| **Thiết lập 3D NVIDIA** | Ghi thẳng vào DRS, cùng các key và giá trị mà NVIDIA App và Control Panel ghi: DLSS Override (model preset, Super Resolution, Frame Generation trên RTX 50), Smooth Motion, Low Latency (Off/On/Ultra), CUDA Sysmem Fallback, GPU App Assignment, Max FPS, OpenGL GDI, Power management, RTX Dynamic Vibrance, Shader Cache, VSync (cả Adaptive), Vulkan/OpenGL Present, Anisotropic, FXAA, Transparency AA, MFAA, Background FPS, Texture filtering, Threaded Optimization. Các mục bị driver giấu khỏi cặp hàm DRS công khai được đọc ghi qua cặp `GetSetting`/`SetSetting` mà NVIDIA Profile Inspector dùng, không cần NVIDIA App hay quyền admin. Đổi trong NVIDIA App hay Control Panel thì bấm **Làm mới** ở trang Tổng quan, hoặc mở lại puwvga, để thấy giá trị mới. Mọi lần đọc ghi driver chạy ở luồng nền nên giao diện không bị khựng. |
| **Video NVIDIA** | Các mục ở hai trang Video của NVIDIA Control Panel: màu video (độ sáng, tương phản, tông màu, độ bão hòa, dải động Full/Limited, chọn giữa màu của NVIDIA hay của trình phát), làm nét cạnh, giảm nhiễu, inverse telecine và RTX Video Super Resolution (tắt, tự động, mức 1–4). Các mục này không nằm trong DRS. puwvga đọc và ghi chúng qua dịch vụ NVDisplay.Container của driver, đúng đường NVCP dùng, nên không cần quyền admin. Khi màn hình laptop chạy bằng iGPU (Optimus) thì chỉ còn Super Resolution, giống NVCP. |
| **Thiết lập 3D và Video Intel** | Qua IGCL `ctlGetSet3DFeature` và `ctlGetSetVideoProcessingFeature`, chỉ hiện mục driver báo hỗ trợ, với miền giá trị lấy từ driver: Adaptive Tessellation, Sharpening Filter; Video: Sharpness, Noise Reduction, Adaptive Contrast Enhancement, Skin Tone, Color Correction. |
| **Tự áp màu** | Tác vụ Task Scheduler `puwvga_ApplyColor` chạy `puwvga.exe --apply-only` khi đăng nhập hoặc mở khóa máy, áp màu xong thoát ngay. |
| **Sáu ngôn ngữ, sáng tối** | Tiếng Việt, English, 简体中文, 한국어, 日本語 và ไทย, có trong cả app lẫn bộ cài. Giao diện sáng tối theo Windows 11. |
| **Preset** | Mọi thay đổi tự lưu vào `puwvga.presets.json` cạnh file exe, hoặc `%APPDATA%\puwvga\` nếu thư mục chỉ đọc. |

### Còn khóa hoặc chưa kiểm chứng

Những mục dưới đây hiện trong giao diện nhưng chưa ghi xuống driver, hoặc chưa được thử trên máy thật:

- **Ghép màn hình** (NVIDIA Mosaic, Intel Combined Display, AMD Eyefinity): mới có phần xem trước bố cục. Lệnh ghép qua driver đang khóa vì chưa thử trên máy nhiều màn hình.
- **VRR trên Intel, FreeSync trên AMD**: chưa có API bật tắt, đang khóa.
- **AMD**: phần màu viết theo ADL SDK nhưng chưa thử trên máy AMD thật. Thiết lập 3D và Video của AMD đang khóa, chỉ xem.
- **Mục chỉ có trong NVIDIA App** (BatteryBoost, Image Scaling, DSR, RTX HDR, PhysX) không nằm trong DRS nên puwvga không hiển thị.

## Ảnh chụp

| Màu sắc và độ sáng | Cấu hình 3D và Video |
|---|---|
| ![Màu sắc và độ sáng](assets/screenshots/color-vi.png) | ![Cấu hình 3D và Video](assets/screenshots/graphics-vi.png) |

## Cài đặt và dùng

1. Nếu puwvga đang mở, đóng app trước khi chạy bộ cài để ghi đè file.
2. Tải `puwvga-setup-v*-x64.exe` (~2,3 MB) từ mục [Releases](https://github.com/erikpuw/puwvga/releases/latest) rồi chạy để cài đặt (có lối tắt Start Menu, Desktop và mục gỡ cài trong Windows Settings).
3. Mở app, chọn màn hình ở trang Màu sắc hoặc Màn hình rồi chỉnh. Thay đổi được lưu ngay.
4. Muốn màu tự áp lại sau khi đăng nhập hoặc mở khóa máy, bật **Tự áp màu khi đăng nhập và mở khóa máy** trong Cài đặt.

Bản phát hành chưa có chữ ký số. Lần chạy đầu Windows SmartScreen có thể hiện "Windows protected your PC": chọn **More info** rồi **Run anyway** nếu bạn tải từ kho này.

## puwvga không làm gì

puwvga chỉ cấu hình hiển thị và driver. App không nạp `nvml.dll`, không đọc nhiệt độ, xung nhịp hay tốc độ quạt, không có overlay, không quay màn hình, không cần đăng nhập tài khoản, không ép xung và không sửa file cấu hình game. Đóng cửa sổ là thoát hẳn.

## Cấu trúc mã nguồn

| Crate | Vai trò |
|---|---|
| `puwvga-core` | Mô hình dữ liệu, trait `GpuBackend`, `SettingDescriptor`, sáu ngôn ngữ, Preset JSON. |
| `puwvga-win32` | DXGI, Windows CCD (độ phân giải, scaling, ánh xạ màn hình), Gamma Ramp, theme, Task Scheduler. |
| `puwvga-intel` | Nạp động `ControlLib.dll` (Intel IGCL). |
| `puwvga-nvidia` | Nạp động `nvapi64.dll` và DRS. Display Mode đi qua COM `IStateData` của NvXDCore trong `NVDisplay.Container`. |
| `puwvga-amd` | Nạp động `atiadlxx.dll` (AMD ADL2). |
| `puwvga-ui` | Giao diện `eframe`/`egui`. |
| `puwvga-installer` | Trình cài và gỡ cài viết bằng Rust. |

`installer/puwvga.iss` là script Inno Setup 6 dự phòng cho việc đóng gói.

## Tự build

Cần Rust target `x86_64-pc-windows-msvc` và Windows 10/11 SDK (`rc.exe`). `.cargo/config.toml` đã bật `-C target-feature=+crt-static` để nhúng tĩnh VC++ Runtime.

```powershell
# Chạy toàn bộ test
cargo test --workspace

# Build ứng dụng
cargo build --release -p puwvga-ui

# Build trình cài đặt (sau khi đã build puwvga-ui)
cargo build --release -p puwvga-installer
```

## Giấy phép

[Apache License 2.0](LICENSE).
