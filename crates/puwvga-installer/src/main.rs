#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod install;
mod shortcut;

use install::{
    default_install_dir, launch_installed_app, perform_install, perform_uninstall, InstallOptions,
    APP_NAME, APP_VERSION,
};
use puwvga_win32::is_windows_dark_mode;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1StrokeStyle,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, DeleteObject, GetMonitorInfoW, InvalidateRect, MonitorFromPoint,
    SetBkColor, SetTextColor, ValidateRect, CLEARTYPE_QUALITY, DEFAULT_CHARSET, DEFAULT_PITCH,
    FF_DONTCARE, HBRUSH, HDC, HFONT, MONITORINFO, MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForMonitor, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, FOS_FORCEFILESYSTEM,
    FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos,
    GetMessageW, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, LoadCursorW, LoadIconW,
    MoveWindow, PostQuitMessage, RegisterClassExW, SendMessageW, SetWindowLongPtrW,
    SetWindowTextW, ShowWindow, TranslateMessage, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW,
    EN_KILLFOCUS, EN_SETFOCUS, ES_AUTOHSCROLL, GWLP_USERDATA, HMENU, IDC_ARROW, IDC_HAND, MSG,
    SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_SETCURSOR, WM_SETFONT, WM_SIZE, WNDCLASSEXW,
    WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP,
    WS_VISIBLE,
};

const LOGICAL_W: f32 = 560.0;
const LOGICAL_H_INSTALL: f32 = 384.0;
const LOGICAL_H_UNINSTALL: f32 = 276.0;
const ID_EDIT_DIR: usize = 101;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Install,
    Uninstall,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Ready,
    Done,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HitId {
    LangToggle,
    BrowseBtn,
    CheckStartMenu,
    CheckDesktop,
    CheckStartup,
    CheckLaunch,
    PrimaryBtn,
    CancelBtn,
}

#[derive(Clone, Copy)]
struct Palette {
    bg: D2D1_COLOR_F,
    card: D2D1_COLOR_F,
    card_border: D2D1_COLOR_F,
    input_bg: D2D1_COLOR_F,
    input_bg_gdi: COLORREF,
    input_border: D2D1_COLOR_F,
    text_pri: D2D1_COLOR_F,
    text_pri_gdi: COLORREF,
    text_sec: D2D1_COLOR_F,
    accent: D2D1_COLOR_F,
    accent_hover: D2D1_COLOR_F,
    accent_press: D2D1_COLOR_F,
    accent_text: D2D1_COLOR_F,
    btn_bg: D2D1_COLOR_F,
    btn_hover: D2D1_COLOR_F,
    btn_press: D2D1_COLOR_F,
    btn_border: D2D1_COLOR_F,
    check_border: D2D1_COLOR_F,
    err: D2D1_COLOR_F,
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (r as f32) / 255.0,
        g: (g as f32) / 255.0,
        b: (b as f32) / 255.0,
        a,
    }
}

const fn gdi_rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

impl Palette {
    fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                bg: rgba(24, 24, 24, 1.0),
                card: rgba(34, 34, 34, 1.0),
                card_border: rgba(56, 56, 56, 1.0),
                input_bg: rgba(26, 26, 26, 1.0),
                input_bg_gdi: gdi_rgb(26, 26, 26),
                input_border: rgba(74, 74, 74, 1.0),
                text_pri: rgba(243, 243, 243, 1.0),
                text_pri_gdi: gdi_rgb(243, 243, 243),
                text_sec: rgba(168, 168, 168, 1.0),
                accent: rgba(76, 194, 255, 1.0),
                accent_hover: rgba(102, 204, 255, 1.0),
                accent_press: rgba(58, 176, 238, 1.0),
                accent_text: rgba(12, 16, 20, 1.0),
                btn_bg: rgba(45, 45, 45, 1.0),
                btn_hover: rgba(58, 58, 58, 1.0),
                btn_press: rgba(38, 38, 38, 1.0),
                btn_border: rgba(72, 72, 72, 1.0),
                check_border: rgba(132, 132, 132, 1.0),
                err: rgba(255, 110, 110, 1.0),
            }
        } else {
            Self {
                bg: rgba(243, 243, 243, 1.0),
                card: rgba(255, 255, 255, 1.0),
                card_border: rgba(224, 224, 224, 1.0),
                input_bg: rgba(255, 255, 255, 1.0),
                input_bg_gdi: gdi_rgb(255, 255, 255),
                input_border: rgba(196, 196, 196, 1.0),
                text_pri: rgba(24, 24, 24, 1.0),
                text_pri_gdi: gdi_rgb(24, 24, 24),
                text_sec: rgba(96, 96, 96, 1.0),
                accent: rgba(0, 103, 192, 1.0),
                accent_hover: rgba(0, 120, 212, 1.0),
                accent_press: rgba(0, 90, 168, 1.0),
                accent_text: rgba(255, 255, 255, 1.0),
                btn_bg: rgba(251, 251, 251, 1.0),
                btn_hover: rgba(240, 240, 240, 1.0),
                btn_press: rgba(232, 232, 232, 1.0),
                btn_border: rgba(204, 204, 204, 1.0),
                check_border: rgba(134, 134, 134, 1.0),
                err: rgba(196, 43, 28, 1.0),
            }
        }
    }
}

struct TextFormats {
    title: IDWriteTextFormat,
    subtitle: IDWriteTextFormat,
    label_bold: IDWriteTextFormat,
    body: IDWriteTextFormat,
    notice: IDWriteTextFormat,
    button: IDWriteTextFormat,
}

impl TextFormats {
    fn create(dw: &IDWriteFactory) -> Result<Self, String> {
        Ok(Self {
            title: make_text_format(dw, 21.0, DWRITE_FONT_WEIGHT_BOLD, false, false)?,
            subtitle: make_text_format(dw, 12.5, DWRITE_FONT_WEIGHT_NORMAL, false, false)?,
            label_bold: make_text_format(dw, 13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, false, false)?,
            body: make_text_format(dw, 13.0, DWRITE_FONT_WEIGHT_NORMAL, false, false)?,
            notice: make_text_format(dw, 11.5, DWRITE_FONT_WEIGHT_NORMAL, false, true)?,
            button: make_text_format(dw, 13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, true, false)?,
        })
    }
}

fn make_text_format(
    dw: &IDWriteFactory,
    size_dip: f32,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    center: bool,
    wrap: bool,
) -> Result<IDWriteTextFormat, String> {
    unsafe {
        let fmt = dw
            .CreateTextFormat(
                w!("Segoe UI"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size_dip,
                w!(""),
            )
            .map_err(|e| format!("CreateTextFormat: {e}"))?;
        let _ = fmt.SetTextAlignment(if center {
            DWRITE_TEXT_ALIGNMENT_CENTER
        } else {
            DWRITE_TEXT_ALIGNMENT_LEADING
        });
        let _ = fmt.SetParagraphAlignment(if wrap {
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR
        } else {
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER
        });
        let _ = fmt.SetWordWrapping(if wrap {
            DWRITE_WORD_WRAPPING_WRAP
        } else {
            DWRITE_WORD_WRAPPING_NO_WRAP
        });
        Ok(fmt)
    }
}

struct D2dResources {
    factory: ID2D1Factory,
    _dwrite: IDWriteFactory,
    formats: TextFormats,
    check_stroke: ID2D1StrokeStyle,
    rt: Option<ID2D1HwndRenderTarget>,
}

impl D2dResources {
    fn create() -> Result<Self, String> {
        unsafe {
            let factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory: {e}"))?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory: {e}"))?;
            let formats = TextFormats::create(&dwrite)?;
            let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 2.0,
                ..Default::default()
            };
            let check_stroke = factory
                .CreateStrokeStyle(&stroke_props, None)
                .map_err(|e| format!("CreateStrokeStyle: {e}"))?;
            Ok(Self {
                factory,
                _dwrite: dwrite,
                formats,
                check_stroke,
                rt: None,
            })
        }
    }

    fn ensure_target(&mut self, hwnd: HWND, dpi: u32) -> Option<&ID2D1HwndRenderTarget> {
        if self.rt.is_none() {
            unsafe {
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let size = D2D_SIZE_U {
                    width: (rc.right - rc.left).max(1) as u32,
                    height: (rc.bottom - rc.top).max(1) as u32,
                };
                let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_IGNORE,
                    },
                    dpiX: dpi as f32,
                    dpiY: dpi as f32,
                    ..Default::default()
                };
                let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd,
                    pixelSize: size,
                    presentOptions: D2D1_PRESENT_OPTIONS_NONE,
                };
                if let Ok(rt) = self
                    .factory
                    .CreateHwndRenderTarget(&rt_props, &hwnd_props)
                {
                    rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
                    self.rt = Some(rt);
                }
            }
        }
        self.rt.as_ref()
    }

    fn resize(&mut self, width: u32, height: u32, dpi: u32) {
        if let Some(rt) = &self.rt {
            unsafe {
                rt.SetDpi(dpi as f32, dpi as f32);
                let _ = rt.Resize(&D2D_SIZE_U {
                    width: width.max(1),
                    height: height.max(1),
                });
            }
        }
    }

    fn discard_target(&mut self) {
        self.rt = None;
    }
}

#[derive(Clone, Copy)]
struct Layout {
    lang_btn: D2D_RECT_F,
    card: D2D_RECT_F,
    input_frame: D2D_RECT_F,
    edit_dip: D2D_RECT_F,
    browse_btn: D2D_RECT_F,
    check_start_menu: D2D_RECT_F,
    check_desktop: D2D_RECT_F,
    check_startup: D2D_RECT_F,
    check_launch: D2D_RECT_F,
    notice: D2D_RECT_F,
    message: D2D_RECT_F,
    primary_btn: D2D_RECT_F,
    cancel_btn: D2D_RECT_F,
}

fn rect_f(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

fn compute_layout(w: f32, h: f32, mode: Mode) -> Layout {
    let pad = 24.0;
    let lang_btn = rect_f(w - pad - 44.0, 22.0, w - pad, 50.0);

    let card_top = 80.0;
    let card_bottom = match mode {
        Mode::Install => 282.0,
        Mode::Uninstall => 176.0,
    };
    let card = rect_f(pad, card_top, w - pad, card_bottom);

    let inner_l = card.left + 16.0;
    let inner_r = card.right - 16.0;
    let browse_w = 88.0;
    let gap = 8.0;

    let input_top = card_top + 38.0;
    let input_bottom = input_top + 32.0;
    let input_frame = rect_f(inner_l, input_top, inner_r - browse_w - gap, input_bottom);
    let edit_dip = rect_f(
        input_frame.left + 9.0,
        input_frame.top + 6.0,
        input_frame.right - 9.0,
        input_frame.bottom - 5.0,
    );
    let browse_btn = rect_f(inner_r - browse_w, input_top, inner_r, input_bottom);

    let row_h = 26.0;
    let row0 = input_bottom + 14.0;
    let check_start_menu = rect_f(inner_l, row0, inner_r, row0 + row_h);
    let check_desktop = rect_f(inner_l, row0 + row_h, inner_r, row0 + row_h * 2.0);
    let check_startup = rect_f(inner_l, row0 + row_h * 2.0, inner_r, row0 + row_h * 3.0);
    let check_launch = rect_f(inner_l, row0 + row_h * 3.0, inner_r, row0 + row_h * 4.0);

    let notice = rect_f(pad, card_bottom + 10.0, w - pad, card_bottom + 28.0);
    let message = rect_f(pad, card_bottom + 30.0, w - pad - 228.0, h - 14.0);

    let btn_y1 = h - 18.0;
    let btn_y0 = btn_y1 - 34.0;
    let cancel_w = 92.0;
    let primary_w = 122.0;
    let cancel_btn = rect_f(w - pad - cancel_w, btn_y0, w - pad, btn_y1);
    let primary_btn = rect_f(cancel_btn.left - 10.0 - primary_w, btn_y0, cancel_btn.left - 10.0, btn_y1);

    Layout {
        lang_btn,
        card,
        input_frame,
        edit_dip,
        browse_btn,
        check_start_menu,
        check_desktop,
        check_startup,
        check_launch,
        notice,
        message,
        primary_btn,
        cancel_btn,
    }
}

fn pt_in_rect(r: D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

fn dip_to_px(v: f32, dpi: u32) -> i32 {
    ((v * dpi as f32) / 96.0).round() as i32
}

fn px_to_dip(v: i32, dpi: u32) -> f32 {
    (v as f32) * 96.0 / (dpi as f32)
}

fn make_edit_font(dpi: u32) -> HFONT {
    let height = -dip_to_px(13.5, dpi);
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            0,
            CLEARTYPE_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            w!("Segoe UI"),
        )
    }
}

/// Opens the native Windows folder picker (`IFileOpenDialog` with `FOS_PICKFOLDERS`).
fn pick_install_folder(owner: HWND, current: &str, is_vi: bool) -> Option<PathBuf> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let needs_uninit = hr.is_ok();
        let res = (|| -> Option<PathBuf> {
            let dlg: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            let opts = dlg.GetOptions().ok()?;
            let _ = dlg.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST);
            let title = if is_vi {
                w!("Chọn thư mục cài đặt puwvga")
            } else {
                w!("Select puwvga installation folder")
            };
            let _ = dlg.SetTitle(title);

            // Seed initial folder to the current path or its nearest existing ancestor
            let mut seed = PathBuf::from(current.trim());
            while !seed.exists() {
                if !seed.pop() {
                    break;
                }
            }
            if seed.exists() {
                let seed_h = HSTRING::from(seed.as_os_str());
                if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                    PCWSTR(seed_h.as_ptr()),
                    None,
                ) {
                    let _ = dlg.SetFolder(&item);
                }
            }

            if dlg.Show(owner).is_err() {
                return None;
            }
            let item = dlg.GetResult().ok()?;
            let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let picked_str = pwstr.to_string().ok()?;
            CoTaskMemFree(Some(pwstr.0 as *const c_void));

            let mut path = PathBuf::from(picked_str);
            let ends_with_app = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.eq_ignore_ascii_case(APP_NAME))
                .unwrap_or(false);
            if !ends_with_app {
                path.push(APP_NAME);
            }
            Some(path)
        })();
        if needs_uninit {
            CoUninitialize();
        }
        res
    }
}

struct InstallerState {
    mode: Mode,
    is_vi: bool,
    dark: bool,
    dpi: u32,
    palette: Palette,
    d2d: D2dResources,
    edit_hwnd: HWND,
    edit_font: HFONT,
    edit_brush: HBRUSH,
    edit_focused: bool,
    install_dir_text: String,
    create_start_menu: bool,
    create_desktop: bool,
    enable_startup_task: bool,
    launch_after: bool,
    status: Status,
    message: String,
    installed_exe: Option<PathBuf>,
    hovered: Option<HitId>,
    pressed: Option<HitId>,
    tracking_mouse: bool,
}

impl InstallerState {
    fn new(mode: Mode, dpi: u32) -> Result<Self, String> {
        let dark = is_windows_dark_mode();
        let palette = Palette::for_mode(dark);
        let d2d = D2dResources::create()?;
        let dir = if mode == Mode::Uninstall {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .unwrap_or_else(default_install_dir)
        } else {
            default_install_dir()
        };
        let edit_font = make_edit_font(dpi);
        let edit_brush = unsafe { CreateSolidBrush(palette.input_bg_gdi) };
        Ok(Self {
            mode,
            is_vi: true,
            dark,
            dpi,
            palette,
            d2d,
            edit_hwnd: HWND::default(),
            edit_font,
            edit_brush,
            edit_focused: false,
            install_dir_text: dir.display().to_string(),
            create_start_menu: true,
            create_desktop: true,
            enable_startup_task: true,
            launch_after: true,
            status: Status::Ready,
            message: String::new(),
            installed_exe: None,
            hovered: None,
            pressed: None,
            tracking_mouse: false,
        })
    }

    fn client_dip_size(&self, hwnd: HWND) -> (f32, f32) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        (
            px_to_dip((rc.right - rc.left).max(1), self.dpi),
            px_to_dip((rc.bottom - rc.top).max(1), self.dpi),
        )
    }

    fn layout(&self, hwnd: HWND) -> Layout {
        let (w, h) = self.client_dip_size(hwnd);
        compute_layout(w, h, self.mode)
    }

    fn sync_edit_from_hwnd(&mut self) {
        if self.edit_hwnd.0.is_null() {
            return;
        }
        unsafe {
            let len = GetWindowTextLengthW(self.edit_hwnd);
            let mut buf = vec![0u16; (len as usize) + 1];
            let copied = GetWindowTextW(self.edit_hwnd, &mut buf);
            self.install_dir_text = String::from_utf16_lossy(&buf[..copied as usize]);
        }
    }

    fn set_edit_text(&mut self, text: &str) {
        self.install_dir_text = text.to_string();
        if !self.edit_hwnd.0.is_null() {
            let h = HSTRING::from(text);
            unsafe {
                let _ = SetWindowTextW(self.edit_hwnd, PCWSTR(h.as_ptr()));
            }
        }
    }

    fn position_edit(&self, hwnd: HWND) {
        if self.edit_hwnd.0.is_null() {
            return;
        }
        let l = self.layout(hwnd);
        let x = dip_to_px(l.edit_dip.left, self.dpi);
        let y = dip_to_px(l.edit_dip.top, self.dpi);
        let w = dip_to_px(l.edit_dip.right - l.edit_dip.left, self.dpi).max(10);
        let h = dip_to_px(l.edit_dip.bottom - l.edit_dip.top, self.dpi).max(14);
        unsafe {
            let _ = MoveWindow(self.edit_hwnd, x, y, w, h, true);
        }
    }

    fn hit_test(&self, hwnd: HWND, x_dip: f32, y_dip: f32) -> Option<HitId> {
        let l = self.layout(hwnd);
        if pt_in_rect(l.lang_btn, x_dip, y_dip) {
            return Some(HitId::LangToggle);
        }
        if self.status == Status::Done {
            if pt_in_rect(l.cancel_btn, x_dip, y_dip) {
                return Some(HitId::PrimaryBtn);
            }
            return None;
        }
        if pt_in_rect(l.primary_btn, x_dip, y_dip) {
            return Some(HitId::PrimaryBtn);
        }
        if pt_in_rect(l.cancel_btn, x_dip, y_dip) {
            return Some(HitId::CancelBtn);
        }
        if self.mode == Mode::Install {
            if pt_in_rect(l.browse_btn, x_dip, y_dip) {
                return Some(HitId::BrowseBtn);
            }
            if pt_in_rect(l.check_start_menu, x_dip, y_dip) {
                return Some(HitId::CheckStartMenu);
            }
            if pt_in_rect(l.check_desktop, x_dip, y_dip) {
                return Some(HitId::CheckDesktop);
            }
            if pt_in_rect(l.check_startup, x_dip, y_dip) {
                return Some(HitId::CheckStartup);
            }
            if pt_in_rect(l.check_launch, x_dip, y_dip) {
                return Some(HitId::CheckLaunch);
            }
        }
        None
    }

    fn activate(&mut self, hwnd: HWND, hit: HitId) {
        match hit {
            HitId::LangToggle => {
                self.is_vi = !self.is_vi;
                if self.status == Status::Done {
                    self.message = self.done_message();
                }
            }
            HitId::BrowseBtn => {
                self.sync_edit_from_hwnd();
                if let Some(picked) = pick_install_folder(hwnd, &self.install_dir_text, self.is_vi) {
                    let s = picked.display().to_string();
                    self.set_edit_text(&s);
                }
            }
            HitId::CheckStartMenu => self.create_start_menu = !self.create_start_menu,
            HitId::CheckDesktop => self.create_desktop = !self.create_desktop,
            HitId::CheckStartup => self.enable_startup_task = !self.enable_startup_task,
            HitId::CheckLaunch => self.launch_after = !self.launch_after,
            HitId::CancelBtn => unsafe {
                let _ = DestroyWindow(hwnd);
                return;
            },
            HitId::PrimaryBtn => {
                if self.status == Status::Done {
                    if self.mode == Mode::Install && self.launch_after {
                        if let Some(exe) = &self.installed_exe {
                            launch_installed_app(exe);
                        }
                    }
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                    return;
                }
                self.run_primary_action();
            }
        }
        unsafe {
            let _ = InvalidateRect(hwnd, None, false);
        }
    }

    fn done_message(&self) -> String {
        match (self.mode, self.is_vi) {
            (Mode::Install, true) => format!("Đã cài đặt thành công {APP_NAME} v{APP_VERSION}!"),
            (Mode::Install, false) => format!("{APP_NAME} v{APP_VERSION} installed successfully!"),
            (Mode::Uninstall, true) => format!("Đã gỡ cài đặt {APP_NAME} khỏi máy."),
            (Mode::Uninstall, false) => format!("{APP_NAME} has been uninstalled."),
        }
    }

    fn run_primary_action(&mut self) {
        self.sync_edit_from_hwnd();
        let trimmed = self.install_dir_text.trim();
        let dir = if trimmed.is_empty() {
            default_install_dir()
        } else {
            PathBuf::from(trimmed)
        };
        match self.mode {
            Mode::Install => {
                let opts = InstallOptions {
                    install_dir: dir,
                    create_start_menu: self.create_start_menu,
                    create_desktop: self.create_desktop,
                    enable_startup_task: self.enable_startup_task,
                };
                match perform_install(&opts) {
                    Ok(exe) => {
                        self.installed_exe = Some(exe);
                        self.status = Status::Done;
                        self.message = self.done_message();
                    }
                    Err(err) => {
                        self.status = Status::Failed;
                        self.message = err;
                    }
                }
            }
            Mode::Uninstall => match perform_uninstall(Path::new(&dir)) {
                Ok(()) => {
                    self.status = Status::Done;
                    self.message = self.done_message();
                }
                Err(err) => {
                    self.status = Status::Failed;
                    self.message = err;
                }
            },
        }
    }

    fn paint(&mut self, hwnd: HWND) {
        let l = self.layout(hwnd);
        let p = self.palette;
        let dpi = self.dpi;
        let is_vi = self.is_vi;
        let mode = self.mode;
        let status = self.status;
        let hovered = self.hovered;
        let pressed = self.pressed;
        let edit_focused = self.edit_focused;
        let dir_text = self.install_dir_text.clone();
        let msg_text = self.message.clone();
        let checks = [
            (
                HitId::CheckStartMenu,
                l.check_start_menu,
                self.create_start_menu,
                if is_vi {
                    "Tạo lối tắt trong Start Menu"
                } else {
                    "Create Start Menu shortcut"
                },
            ),
            (
                HitId::CheckDesktop,
                l.check_desktop,
                self.create_desktop,
                if is_vi {
                    "Tạo lối tắt ngoài Desktop"
                } else {
                    "Create Desktop shortcut"
                },
            ),
            (
                HitId::CheckStartup,
                l.check_startup,
                self.enable_startup_task,
                if is_vi {
                    "Tự áp màu cùng Windows (Task Scheduler, không chạy nền)"
                } else {
                    "Auto-apply color with Windows (Task Scheduler, no background process)"
                },
            ),
            (
                HitId::CheckLaunch,
                l.check_launch,
                self.launch_after,
                if is_vi {
                    "Mở puwvga sau khi cài xong"
                } else {
                    "Launch puwvga after installation"
                },
            ),
        ];

        let factory = self.d2d.factory.clone();
        let check_stroke = self.d2d.check_stroke.clone();
        let fmt_title = self.d2d.formats.title.clone();
        let fmt_sub = self.d2d.formats.subtitle.clone();
        let fmt_bold = self.d2d.formats.label_bold.clone();
        let fmt_body = self.d2d.formats.body.clone();
        let fmt_notice = self.d2d.formats.notice.clone();
        let fmt_btn = self.d2d.formats.button.clone();

        let Some(rt) = self.d2d.ensure_target(hwnd, dpi) else {
            return;
        };

        let end_res = unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&p.bg));

            // Header title & subtitle
            let title = format!("{APP_NAME} v{APP_VERSION} Setup");
            draw_text(
                rt,
                &title,
                &fmt_title,
                rect_f(24.0, 18.0, l.lang_btn.left - 12.0, 46.0),
                p.text_pri,
            );
            let subtitle = if is_vi {
                "Trình cài đặt bảng điều khiển VGA (Intel, NVIDIA, AMD)"
            } else {
                "Unified GPU Control Panel Installer (Intel, NVIDIA, AMD)"
            };
            draw_text(
                rt,
                subtitle,
                &fmt_sub,
                rect_f(24.0, 48.0, l.lang_btn.left - 12.0, 68.0),
                p.text_sec,
            );

            // Language toggle button
            draw_button(
                rt,
                l.lang_btn,
                if is_vi { "EN" } else { "VI" },
                &fmt_btn,
                false,
                hovered == Some(HitId::LangToggle),
                pressed == Some(HitId::LangToggle),
                p,
            );

            // Main Fluent card
            draw_round_rect(rt, l.card, 8.0, p.card, Some((p.card_border, 1.0)));

            match mode {
                Mode::Install => {
                    draw_text(
                        rt,
                        if is_vi { "Thư mục cài đặt" } else { "Installation folder" },
                        &fmt_bold,
                        rect_f(l.card.left + 16.0, l.card.top + 12.0, l.card.right - 16.0, l.card.top + 32.0),
                        p.text_pri,
                    );

                    // Rounded input box border around native EDIT control
                    let input_border = if edit_focused { p.accent } else { p.input_border };
                    let input_stroke = if edit_focused { 1.5 } else { 1.0 };
                    draw_round_rect(
                        rt,
                        l.input_frame,
                        6.0,
                        p.input_bg,
                        Some((input_border, input_stroke)),
                    );

                    // Browse folder button
                    draw_button(
                        rt,
                        l.browse_btn,
                        if is_vi { "Chọn..." } else { "Browse..." },
                        &fmt_btn,
                        false,
                        hovered == Some(HitId::BrowseBtn),
                        pressed == Some(HitId::BrowseBtn),
                        p,
                    );

                    // Smooth Direct2D checkboxes + vector checkmarks
                    for (id, row_rect, checked, label) in checks {
                        draw_checkbox(
                            rt,
                            &factory,
                            &check_stroke,
                            row_rect,
                            checked,
                            hovered == Some(id),
                            label,
                            &fmt_body,
                            p,
                        );
                    }
                }
                Mode::Uninstall => {
                    draw_text(
                        rt,
                        if is_vi {
                            "Gỡ cài đặt puwvga khỏi máy tính này"
                        } else {
                            "Uninstall puwvga from this computer"
                        },
                        &fmt_bold,
                        rect_f(l.card.left + 16.0, l.card.top + 16.0, l.card.right - 16.0, l.card.top + 40.0),
                        p.text_pri,
                    );
                    let folder_line = format!(
                        "{}: {}",
                        if is_vi { "Thư mục" } else { "Folder" },
                        dir_text
                    );
                    draw_text(
                        rt,
                        &folder_line,
                        &fmt_body,
                        rect_f(l.card.left + 16.0, l.card.top + 46.0, l.card.right - 16.0, l.card.bottom - 14.0),
                        p.text_sec,
                    );
                }
            }

            // Unsigned notice
            let notice = if is_vi {
                "Giấy phép Apache 2.0 · Bản cài đặt chưa có chữ ký số (Unsigned) · Chỉ tải từ github.com/erikpuw/puwvga"
            } else {
                "Apache 2.0 License · Unsigned installer build · Download only from github.com/erikpuw/puwvga"
            };
            draw_text(rt, notice, &fmt_notice, l.notice, p.text_sec);

            // Status / error message
            if !msg_text.is_empty() {
                let msg_col = match status {
                    Status::Done => p.accent,
                    Status::Failed => p.err,
                    Status::Ready => p.text_sec,
                };
                draw_text(rt, &msg_text, &fmt_notice, l.message, msg_col);
            }

            // Action buttons
            if status == Status::Done {
                draw_button(
                    rt,
                    l.cancel_btn,
                    if is_vi { "Hoàn tất" } else { "Finish" },
                    &fmt_btn,
                    true,
                    hovered == Some(HitId::PrimaryBtn),
                    pressed == Some(HitId::PrimaryBtn),
                    p,
                );
            } else {
                let primary_label = match (mode, is_vi) {
                    (Mode::Install, true) => "Cài đặt",
                    (Mode::Install, false) => "Install",
                    (Mode::Uninstall, true) => "Gỡ cài đặt",
                    (Mode::Uninstall, false) => "Uninstall",
                };
                draw_button(
                    rt,
                    l.primary_btn,
                    primary_label,
                    &fmt_btn,
                    true,
                    hovered == Some(HitId::PrimaryBtn),
                    pressed == Some(HitId::PrimaryBtn),
                    p,
                );
                draw_button(
                    rt,
                    l.cancel_btn,
                    if is_vi { "Đóng" } else { "Cancel" },
                    &fmt_btn,
                    false,
                    hovered == Some(HitId::CancelBtn),
                    pressed == Some(HitId::CancelBtn),
                    p,
                );
            }

            rt.EndDraw(None, None)
        };

        if end_res.is_err() {
            self.d2d.discard_target();
        }
        unsafe {
            let _ = ValidateRect(hwnd, None);
        }
    }
}

impl Drop for InstallerState {
    fn drop(&mut self) {
        unsafe {
            if !self.edit_font.0.is_null() {
                let _ = DeleteObject(self.edit_font);
            }
            if !self.edit_brush.0.is_null() {
                let _ = DeleteObject(self.edit_brush);
            }
        }
    }
}

unsafe fn draw_round_rect(
    rt: &ID2D1HwndRenderTarget,
    rect: D2D_RECT_F,
    radius: f32,
    fill: D2D1_COLOR_F,
    stroke: Option<(D2D1_COLOR_F, f32)>,
) {
    unsafe {
        let rr = D2D1_ROUNDED_RECT {
            rect,
            radiusX: radius,
            radiusY: radius,
        };
        if let Ok(brush) = rt.CreateSolidColorBrush(&fill, None) {
            rt.FillRoundedRectangle(&rr, &brush);
        }
        if let Some((col, width)) = stroke {
            let inset = width * 0.5;
            let rr_stroke = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: rect.left + inset,
                    top: rect.top + inset,
                    right: rect.right - inset,
                    bottom: rect.bottom - inset,
                },
                radiusX: radius,
                radiusY: radius,
            };
            if let Ok(brush) = rt.CreateSolidColorBrush(&col, None) {
                rt.DrawRoundedRectangle(&rr_stroke, &brush, width, None);
            }
        }
    }
}

unsafe fn draw_text(
    rt: &ID2D1HwndRenderTarget,
    text: &str,
    fmt: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    color: D2D1_COLOR_F,
) {
    unsafe {
        let wide: Vec<u16> = text.encode_utf16().collect();
        if let Ok(brush) = rt.CreateSolidColorBrush(&color, None) {
            rt.DrawText(
                &wide,
                fmt,
                &rect,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

unsafe fn draw_button(
    rt: &ID2D1HwndRenderTarget,
    rect: D2D_RECT_F,
    label: &str,
    fmt: &IDWriteTextFormat,
    primary: bool,
    hovered: bool,
    pressed: bool,
    p: Palette,
) {
    let (fill, border, fg) = if primary {
        let f = if pressed {
            p.accent_press
        } else if hovered {
            p.accent_hover
        } else {
            p.accent
        };
        (f, None, p.accent_text)
    } else {
        let f = if pressed {
            p.btn_press
        } else if hovered {
            p.btn_hover
        } else {
            p.btn_bg
        };
        (f, Some((p.btn_border, 1.0)), p.text_pri)
    };
    unsafe {
        draw_round_rect(rt, rect, 6.0, fill, border);
        draw_text(rt, label, fmt, rect, fg);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_checkbox(
    rt: &ID2D1HwndRenderTarget,
    factory: &ID2D1Factory,
    stroke_style: &ID2D1StrokeStyle,
    row_rect: D2D_RECT_F,
    checked: bool,
    hovered: bool,
    label: &str,
    fmt: &IDWriteTextFormat,
    p: Palette,
) {
    let box_sz = 17.0;
    let cy = (row_rect.top + row_rect.bottom) * 0.5;
    let bx = rect_f(
        row_rect.left,
        cy - box_sz * 0.5,
        row_rect.left + box_sz,
        cy + box_sz * 0.5,
    );

    unsafe {
        if checked {
            let fill = if hovered { p.accent_hover } else { p.accent };
            draw_round_rect(rt, bx, 4.0, fill, None);

            // Smooth anti-aliased Direct2D PathGeometry checkmark
            if let Ok(geo) = factory.CreatePathGeometry() {
                if let Ok(sink) = geo.Open() {
                    let p0 = D2D_POINT_2F {
                        x: bx.left + 4.0,
                        y: bx.top + 8.8,
                    };
                    let p1 = D2D_POINT_2F {
                        x: bx.left + 7.2,
                        y: bx.top + 12.1,
                    };
                    let p2 = D2D_POINT_2F {
                        x: bx.left + 13.1,
                        y: bx.top + 5.4,
                    };
                    sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddLine(p1);
                    sink.AddLine(p2);
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    if sink.Close().is_ok() {
                        if let Ok(brush) = rt.CreateSolidColorBrush(&p.accent_text, None) {
                            rt.DrawGeometry(&geo, &brush, 2.0, stroke_style);
                        }
                    }
                }
            }
        } else {
            let border_col = if hovered { p.accent } else { p.check_border };
            draw_round_rect(rt, bx, 4.0, p.input_bg, Some((border_col, 1.25)));
        }

        let text_rect = rect_f(bx.right + 10.0, row_rect.top, row_rect.right, row_rect.bottom);
        draw_text(rt, label, fmt, text_rect, p.text_pri);
    }
}

unsafe fn get_state<'a>(hwnd: HWND) -> Option<&'a mut InstallerState> {
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut InstallerState;
        if ptr.is_null() {
            None
        } else {
            Some(&mut *ptr)
        }
    }
}

fn lparam_xy(lp: LPARAM) -> (i32, i32) {
    let x = (lp.0 & 0xFFFF) as i16 as i32;
    let y = ((lp.0 >> 16) & 0xFFFF) as i16 as i32;
    (x, y)
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
        WM_NCCREATE => {
            let cs = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CREATE => {
            if let Some(st) = get_state(hwnd) {
                let dark_val: i32 = if st.dark { 1 } else { 0 };
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    &dark_val as *const i32 as *const c_void,
                    std::mem::size_of::<i32>() as u32,
                );

                if st.mode == Mode::Install {
                    let hinst = GetModuleHandleW(None).unwrap_or_default();
                    let init_text = HSTRING::from(st.install_dir_text.as_str());
                    if let Ok(edit) = CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        w!("EDIT"),
                        PCWSTR(init_text.as_ptr()),
                        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                        0,
                        0,
                        100,
                        24,
                        hwnd,
                        HMENU(ID_EDIT_DIR as *mut c_void),
                        hinst,
                        None,
                    ) {
                        st.edit_hwnd = edit;
                        SendMessageW(
                            edit,
                            WM_SETFONT,
                            WPARAM(st.edit_font.0 as usize),
                            LPARAM(1),
                        );
                        st.position_edit(hwnd);
                    }
                }
            }
            LRESULT(0)
        }
        WM_SIZE => {
            if let Some(st) = get_state(hwnd) {
                let w = (lparam.0 & 0xFFFF) as u32;
                let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
                st.d2d.resize(w, h, st.dpi);
                st.position_edit(hwnd);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            if let Some(st) = get_state(hwnd) {
                let new_dpi = (wparam.0 & 0xFFFF) as u32;
                if new_dpi > 0 {
                    st.dpi = new_dpi;
                    if !st.edit_font.0.is_null() {
                        let _ = DeleteObject(st.edit_font);
                    }
                    st.edit_font = make_edit_font(new_dpi);
                    if !st.edit_hwnd.0.is_null() {
                        SendMessageW(
                            st.edit_hwnd,
                            WM_SETFONT,
                            WPARAM(st.edit_font.0 as usize),
                            LPARAM(1),
                        );
                    }
                    let suggested = &*(lparam.0 as *const RECT);
                    let _ = MoveWindow(
                        hwnd,
                        suggested.left,
                        suggested.top,
                        suggested.right - suggested.left,
                        suggested.bottom - suggested.top,
                        true,
                    );
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    st.d2d.resize(
                        (rc.right - rc.left).max(1) as u32,
                        (rc.bottom - rc.top).max(1) as u32,
                        new_dpi,
                    );
                    st.position_edit(hwnd);
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_CTLCOLOREDIT => {
            if let Some(st) = get_state(hwnd) {
                let hdc = HDC(wparam.0 as *mut c_void);
                SetTextColor(hdc, st.palette.text_pri_gdi);
                SetBkColor(hdc, st.palette.input_bg_gdi);
                return LRESULT(st.edit_brush.0 as isize);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if id == ID_EDIT_DIR {
                if let Some(st) = get_state(hwnd) {
                    if code == EN_SETFOCUS {
                        st.edit_focused = true;
                        let _ = InvalidateRect(hwnd, None, false);
                    } else if code == EN_KILLFOCUS {
                        st.edit_focused = false;
                        st.sync_edit_from_hwnd();
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(st) = get_state(hwnd) {
                if !st.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                    st.tracking_mouse = true;
                }
                let (x, y) = lparam_xy(lparam);
                let new_hover = st.hit_test(hwnd, px_to_dip(x, st.dpi), px_to_dip(y, st.dpi));
                if new_hover != st.hovered {
                    st.hovered = new_hover;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(st) = get_state(hwnd) {
                st.tracking_mouse = false;
                if st.hovered.is_some() || st.pressed.is_some() {
                    st.hovered = None;
                    st.pressed = None;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let hit_code = (lparam.0 & 0xFFFF) as u32;
            if hit_code == 1 {
                if let Some(st) = get_state(hwnd) {
                    let cursor_id = if st.hovered.is_some() {
                        IDC_HAND
                    } else {
                        IDC_ARROW
                    };
                    if let Ok(cur) = LoadCursorW(None, cursor_id) {
                        windows::Win32::UI::WindowsAndMessaging::SetCursor(cur);
                        return LRESULT(1);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONDOWN => {
            if let Some(st) = get_state(hwnd) {
                let (x, y) = lparam_xy(lparam);
                st.pressed = st.hit_test(hwnd, px_to_dip(x, st.dpi), px_to_dip(y, st.dpi));
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Some(st) = get_state(hwnd) {
                let (x, y) = lparam_xy(lparam);
                let up_hit = st.hit_test(hwnd, px_to_dip(x, st.dpi), px_to_dip(y, st.dpi));
                let was_pressed = st.pressed.take();
                if let Some(hit) = up_hit {
                    if was_pressed == Some(hit) {
                        st.activate(hwnd, hit);
                        return LRESULT(0);
                    }
                }
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 {
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            if vk == VK_RETURN.0 {
                if let Some(st) = get_state(hwnd) {
                    st.activate(hwnd, HitId::PrimaryBtn);
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_PAINT => {
            if let Some(st) = get_state(hwnd) {
                st.paint(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut InstallerState;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

fn current_monitor_work_area_and_dpi() -> (RECT, u32) {
    unsafe {
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let work = if GetMonitorInfoW(mon, &mut mi).as_bool() {
            mi.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        };
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_err() || dpi_x == 0 {
            dpi_x = 96;
        }
        (work, dpi_x)
    }
}

fn run_gui(mode: Mode) -> Result<(), String> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let (work, dpi) = current_monitor_work_area_and_dpi();
        let state = Box::new(InstallerState::new(mode, dpi)?);

        let hinst = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW: {e}"))?;
        let class_name = w!("PuwvgaD2dInstallerWindow");
        let icon = LoadIconW(hinst, PCWSTR(1usize as *const u16)).unwrap_or_default();

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst.into(),
            hIcon: icon,
            hIconSm: icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let logical_h = match mode {
            Mode::Install => LOGICAL_H_INSTALL,
            Mode::Uninstall => LOGICAL_H_UNINSTALL,
        };
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: dip_to_px(LOGICAL_W, dpi),
            bottom: dip_to_px(logical_h, dpi),
        };
        let _ = AdjustWindowRectExForDpi(&mut rc, style, false, WINDOW_EX_STYLE(0), dpi);
        let win_w = rc.right - rc.left;
        let win_h = rc.bottom - rc.top;
        let x = work.left + ((work.right - work.left - win_w) / 2);
        let y = work.top + ((work.bottom - work.top - win_h) / 2);

        let title = HSTRING::from(format!("{APP_NAME} v{APP_VERSION} Setup"));
        let raw_state = Box::into_raw(state);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            PCWSTR(title.as_ptr()),
            style,
            x,
            y,
            win_w,
            win_h,
            None,
            None,
            hinst,
            Some(raw_state as *const c_void),
        )
        .map_err(|e| {
            drop(Box::from_raw(raw_state));
            format!("CreateWindowExW: {e}")
        })?;

        let _ = ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let self_is_uninstaller = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()))
        .map(|n| n.contains("uninstall"))
        .unwrap_or(false);

    if args.iter().any(|a| a == "--silent-install" || a == "/S") {
        let opts = InstallOptions {
            install_dir: default_install_dir(),
            create_start_menu: true,
            create_desktop: true,
            enable_startup_task: true,
        };
        let _ = perform_install(&opts);
        return;
    }
    if args.iter().any(|a| a == "--silent-uninstall") {
        let dir = default_install_dir();
        let _ = perform_uninstall(&dir);
        return;
    }

    let mode = if self_is_uninstaller || args.iter().any(|a| a == "--uninstall") {
        Mode::Uninstall
    } else {
        Mode::Install
    };

    let _ = run_gui(mode);
}
