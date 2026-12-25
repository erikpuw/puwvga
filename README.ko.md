<p align="center">
  <img src="assets/puwvga-256.png" width="112" alt="puwvga 아이콘">
</p>

<h1 align="center">puwvga</h1>

<p align="center"><b>Intel, NVIDIA, AMD를 한곳에서 다루는 제어판.</b></p>

<p align="center">
  색상, 해상도, 노트북 GPU 전환, 드라이버 설정을 창 하나에서 바꿀 수 있습니다.<br>
  무료 오픈 소스이며 Rust로 만들었습니다.
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.zh.md">简体中文</a> · <a href="README.ja.md">日本語</a> · <b>한국어</b> · <a href="README.th.md">ไทย</a> · <a href="https://github.com/erikpuw/puwvga/releases/latest"><img src="https://img.shields.io/github/v/release/erikpuw/puwvga?label=%EC%B5%9C%EC%8B%A0%20%EB%B2%84%EC%A0%84" alt="최신 버전" valign="middle"></a></p>

<p align="center"><img src="assets/screenshots/dashboard-ko.png" width="100%" alt="하드웨어 개요"></p>

> GPU 제조사마다 제어판이 따로 있는 게 지겨워서, 모든 설정을 한곳에 모아 보자고 생각했습니다.
>
> erikpuw

> puwvga는 이 저장소([github.com/erikpuw/puwvga](https://github.com/erikpuw/puwvga))의 [Releases](https://github.com/erikpuw/puwvga/releases)에서만 받으세요. 다른 사이트의 파일은 변조되었을 수 있습니다.

[설치](#설치) · [주요 기능](#주요-기능) · [스크린샷](#스크린샷) · [아직 안 되는 것](#아직-안-되는-것) · [개인정보](#개인정보) · [빌드](#빌드)

## 설치

[최신 버전](https://github.com/erikpuw/puwvga/releases/latest)에서 `puwvga-setup-*-x64.exe`(약 2.4MB)를 받아 실행하세요. puwvga가 열려 있으면 먼저 닫아 주세요. 64비트 Windows 10과 11에서 실행됩니다.

<details>
<summary>처음 실행할 때 Windows 경고가 뜨나요?</summary>

앱에 아직 코드 서명이 없어서 SmartScreen이 "Windows의 PC 보호" 화면을 띄울 수 있습니다. 이 저장소에서 받은 파일이라면 "추가 정보"를 누른 뒤 "실행"을 선택하세요.

</details>

## 주요 기능

| 기능 | 할 수 있는 일 |
|---|---|
| 색상 | 디스플레이마다 밝기, 대비, 감마, 채도, 색조를 조정합니다. GPU를 바꿔도 색상은 그 디스플레이를 따라갑니다. |
| Display Mode (MUX) | 지원되는 노트북에서는 개요 페이지에서 자동, Optimus, NVIDIA GPU 중에 고를 수 있습니다. NVIDIA App은 필요 없습니다. |
| 디스플레이 | 해상도, 주사율, 화면 배율을 바꿉니다. 화면이 잘못되면 15초 뒤에 원래대로 돌아갑니다. |
| NVIDIA 설정 | G-SYNC, DLSS, 저지연, 수직 동기화, 프레임 제한, RTX Video Super Resolution 등을 바꿀 수 있습니다. |
| Intel 설정 | 비디오의 선명도, 노이즈 감소, 대비, 피부색과 드라이버가 지원하는 3D 옵션을 바꿀 수 있습니다. |
| 색상 자동 적용 | 설정에서 "로그인 및 잠금 해제 시 색상 자동 적용"을 켜면 로그인할 때마다 색상이 다시 적용됩니다. |
| 여섯 가지 언어 | 설정에서 언어를 고릅니다. 설치 프로그램에도 같은 목록이 있습니다. 밝은 테마와 어두운 테마는 Windows 설정을 따를 수 있습니다. |

바꾼 내용은 바로 저장됩니다.

## 스크린샷

| 색상 및 밝기 | 3D 및 비디오 |
|---|---|
| ![색상 및 밝기](assets/screenshots/color-ko.png) | ![3D 및 비디오](assets/screenshots/graphics-ko.png) |

## 아직 안 되는 것

- 여러 화면을 하나로 합치는 기능은 아직 배치 미리 보기만 됩니다.
- Intel VRR과 AMD FreeSync는 아직 앱에서 켜고 끌 수 없습니다.
- AMD 색상 조정은 실제 AMD 카드에서 시험하지 않았고, AMD의 3D 및 비디오 설정은 보기만 가능합니다.

## 개인정보

puwvga는 계정이 필요 없고 사용 데이터를 수집하지 않습니다. 오버클럭을 하거나 게임 파일을 건드리지 않으며, 창을 닫으면 앱도 종료됩니다.

## 빌드

Rust와 Windows 10/11 SDK가 필요합니다.

```powershell
cargo test --workspace
cargo build --release -p puwvga-ui
cargo build --release -p puwvga-installer
```

## 라이선스

puwvga는 [Apache License 2.0](LICENSE)으로 배포됩니다.
