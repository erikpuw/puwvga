<p align="center">
  <img src="assets/puwvga-256.png" width="112" alt="Biểu tượng puwvga">
</p>

<h1 align="center">puwvga</h1>

<p align="center"><b>Một bảng điều khiển cho cả Intel, NVIDIA và AMD.</b></p>

<p align="center">
  Chỉnh màu, độ phân giải, chuyển GPU trên laptop và thiết lập driver trong một cửa sổ.<br>
  Miễn phí, mã nguồn mở, viết bằng Rust.
</p>

<p align="center"><a href="README.md">English</a> · <b>Tiếng Việt</b> · <a href="README.zh.md">简体中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.th.md">ไทย</a> · <a href="https://github.com/erikpuw/puwvga/releases/latest"><img src="https://img.shields.io/github/v/release/erikpuw/puwvga?label=B%E1%BA%A3n%20m%E1%BB%9Bi%20nh%E1%BA%A5t" alt="Bản mới nhất" valign="middle"></a></p>

<p align="center"><img src="assets/screenshots/dashboard-vi.png" width="100%" alt="Tổng quan phần cứng"></p>

> Tôi mệt mỏi với các điều khiển VGA của từng hãng, nên ý tưởng xuất phát các điều chỉnh về một nơi.
>
> erikpuw

> Chỉ tải puwvga từ kho này ([github.com/erikpuw/puwvga](https://github.com/erikpuw/puwvga)), ở mục [Releases](https://github.com/erikpuw/puwvga/releases). Bản tải từ trang khác có thể đã bị sửa đổi.

[Cài đặt](#cài-đặt) · [Làm được gì](#làm-được-gì) · [Ảnh chụp](#ảnh-chụp) · [Chưa hoàn thiện](#chưa-hoàn-thiện) · [Riêng tư](#riêng-tư) · [Tự build](#tự-build)

## Cài đặt

Tải `puwvga-setup-*-x64.exe` (~2,4 MB) từ [bản mới nhất](https://github.com/erikpuw/puwvga/releases/latest) rồi chạy. Nếu puwvga đang mở thì đóng lại trước. App chạy trên Windows 10 và 11 bản 64-bit.

<details>
<summary>Windows hiện cảnh báo ở lần chạy đầu?</summary>

App chưa có chữ ký số nên SmartScreen có thể hiện "Windows protected your PC". Nếu bạn tải từ kho này, bấm More info rồi chọn Run anyway.

</details>

## Làm được gì

| Tính năng | Bạn làm được gì |
|---|---|
| Màu sắc | Chỉnh độ sáng, tương phản, gamma, độ rực và tông màu cho từng màn hình. Đổi GPU thì màu vẫn đi theo màn hình đó. |
| Display Mode (MUX) | Trên laptop có hỗ trợ, chọn Tự động, Optimus hoặc GPU NVIDIA ngay ở trang Tổng quan, không cần NVIDIA App. |
| Màn hình | Đổi độ phân giải, tần số quét và cách kéo giãn hình. Lỡ mất hình thì 15 giây sau tự trở lại như cũ. |
| Thiết lập NVIDIA | G-SYNC, DLSS, Low Latency, VSync, giới hạn FPS, RTX Video Super Resolution và nhiều mục khác. |
| Thiết lập Intel | Làm nét, giảm nhiễu, tương phản và màu da khi xem video, cùng các mục 3D mà driver hỗ trợ. |
| Tự áp màu | Bật "Tự áp màu khi đăng nhập và mở khóa máy" trong Cài đặt, mỗi lần đăng nhập màu sẽ được áp lại. |
| Sáu ngôn ngữ | Chọn trong Cài đặt, bộ cài cũng có danh sách này. Giao diện sáng tối có thể đi theo Windows. |

Chỉnh tới đâu, app lưu tới đó.

## Ảnh chụp

| Màu sắc và độ sáng | 3D và Video |
|---|---|
| ![Màu sắc và độ sáng](assets/screenshots/color-vi.png) | ![3D và Video](assets/screenshots/graphics-vi.png) |

## Chưa hoàn thiện

- Ghép nhiều màn hình thành một mới chỉ xem trước được bố cục.
- Chưa bật tắt được VRR của Intel và FreeSync của AMD trong app.
- Phần chỉnh màu AMD chưa thử trên card AMD thật. Thiết lập 3D và Video của AMD chỉ xem được.

## Riêng tư

puwvga không cần tài khoản và không thu thập dữ liệu sử dụng. App không ép xung, không đụng vào file game, đóng cửa sổ là thoát hẳn.

## Tự build

Cần có Rust và Windows 10/11 SDK.

```powershell
cargo test --workspace
cargo build --release -p puwvga-ui
cargo build --release -p puwvga-installer
```

## Giấy phép

puwvga phát hành theo [Apache License 2.0](LICENSE).
