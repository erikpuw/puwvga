<p align="center">
  <img src="assets/puwvga-256.png" width="112" alt="ไอคอน puwvga">
</p>

<h1 align="center">puwvga</h1>

<p align="center"><b>แผงควบคุมเดียวสำหรับ Intel, NVIDIA และ AMD</b></p>

<p align="center">
  ปรับสี ความละเอียด สลับ GPU บนแล็ปท็อป และตั้งค่าไดรเวอร์ได้ในหน้าต่างเดียว<br>
  ฟรี โอเพนซอร์ส เขียนด้วย Rust
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.zh.md">简体中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <b>ไทย</b> · <a href="https://github.com/erikpuw/puwvga/releases/latest"><img src="https://img.shields.io/github/v/release/erikpuw/puwvga?label=Latest" alt="รุ่นล่าสุด" valign="middle"></a></p>

<p align="center"><img src="assets/screenshots/dashboard-th.png" width="100%" alt="ภาพรวมฮาร์ดแวร์"></p>

> ผมเบื่อที่ GPU แต่ละค่ายมีแผงควบคุมของตัวเอง เลยอยากรวมการตั้งค่าทั้งหมดไว้ที่เดียว
>
> erikpuw

> ดาวน์โหลด puwvga จากที่เก็บนี้เท่านั้น ([github.com/erikpuw/puwvga](https://github.com/erikpuw/puwvga)) ในหน้า [Releases](https://github.com/erikpuw/puwvga/releases) ไฟล์จากเว็บอื่นอาจถูกดัดแปลง

[การติดตั้ง](#การติดตั้ง) · [ทำอะไรได้บ้าง](#ทำอะไรได้บ้าง) · [ภาพหน้าจอ](#ภาพหน้าจอ) · [สิ่งที่ยังไม่พร้อม](#สิ่งที่ยังไม่พร้อม) · [ความเป็นส่วนตัว](#ความเป็นส่วนตัว) · [บิลด์](#บิลด์)

## การติดตั้ง

ดาวน์โหลด `puwvga-setup-*-x64.exe` (ประมาณ 2.4 MB) จาก[รุ่นล่าสุด](https://github.com/erikpuw/puwvga/releases/latest) แล้วเปิดไฟล์ ถ้า puwvga เปิดอยู่ ให้ปิดก่อน ใช้ได้กับ Windows 10 และ 11 แบบ 64 บิต

<details>
<summary>Windows ขึ้นคำเตือนตอนเปิดครั้งแรก?</summary>

แอปยังไม่มีลายเซ็นดิจิทัล SmartScreen จึงอาจขึ้นข้อความ "Windows protected your PC" ถ้าดาวน์โหลดจากที่เก็บนี้ ให้คลิก More info แล้วเลือก Run anyway

</details>

## ทำอะไรได้บ้าง

| ฟีเจอร์ | ทำอะไรได้ |
|---|---|
| สี | ปรับความสว่าง คอนทราสต์ แกมมา ความอิ่มตัว และเฉดสีของแต่ละจอ เมื่อสลับ GPU สีจะยังอยู่กับจอเดิม |
| Display Mode (MUX) | บนแล็ปท็อปที่รองรับ เลือกอัตโนมัติ, Optimus หรือ GPU NVIDIA ได้ในหน้าภาพรวม โดยไม่ต้องใช้ NVIDIA App |
| จอภาพ | เปลี่ยนความละเอียด อัตรารีเฟรช และการขยายภาพ ถ้าภาพผิดปกติ ระบบจะย้อนกลับเองใน 15 วินาที |
| การตั้งค่า NVIDIA | G-SYNC, DLSS, Low Latency, VSync, จำกัดเฟรมเรต, RTX Video Super Resolution และอื่น ๆ |
| การตั้งค่า Intel | ความคมชัด การลดสัญญาณรบกวน คอนทราสต์ และสีผิวของวิดีโอ รวมถึงตัวเลือก 3D ที่ไดรเวอร์รองรับ |
| ปรับสีอัตโนมัติ | เปิด "ปรับสีอัตโนมัติเมื่อลงชื่อเข้าใช้และปลดล็อก" ในการตั้งค่า แล้วสีของคุณจะกลับมาทุกครั้งที่ลงชื่อเข้าใช้ |
| หกภาษา | เลือกภาษาได้ในการตั้งค่า ตัวติดตั้งก็มีรายการเดียวกัน ธีมสว่างและมืดปรับตาม Windows ได้ |

แอปบันทึกทุกการเปลี่ยนแปลงให้ทันที

## ภาพหน้าจอ

| สีและความสว่าง | 3D และวิดีโอ |
|---|---|
| ![สีและความสว่าง](assets/screenshots/color-th.png) | ![3D และวิดีโอ](assets/screenshots/graphics-th.png) |

## สิ่งที่ยังไม่พร้อม

- การรวมหลายจอเป็นจอเดียวยังดูได้แค่ตัวอย่างการจัดวาง
- ยังเปิดปิด Intel VRR และ AMD FreeSync จากแอปไม่ได้
- การปรับสีของ AMD ยังไม่ได้ทดสอบกับการ์ด AMD จริง ส่วนการตั้งค่า 3D และวิดีโอของ AMD ดูได้อย่างเดียว

## ความเป็นส่วนตัว

puwvga ไม่ต้องใช้บัญชีและไม่เก็บข้อมูลการใช้งาน แอปไม่โอเวอร์คล็อกและไม่แตะไฟล์เกม ปิดหน้าต่างแล้วแอปจะปิดไปด้วย

## บิลด์

ต้องมี Rust และ Windows 10/11 SDK

```powershell
cargo test --workspace
cargo build --release -p puwvga-ui
cargo build --release -p puwvga-installer
```

## สัญญาอนุญาต

puwvga เผยแพร่ภายใต้ [Apache License 2.0](LICENSE)
