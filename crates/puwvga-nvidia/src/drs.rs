use crate::nvapi_abi::*;
use puwvga_core::{SettingControl, SettingDescriptor, SettingOption, SettingValue};
use std::collections::BTreeMap;

fn opt(id: u32, label: &str) -> SettingOption {
    SettingOption {
        id,
        label_vi: label.into(),
        label_en: label.into(),
    }
}

/// GeForce RTX generation from the marketing name ("RTX 4060 Laptop GPU" -> 4), `None` for
/// non-RTX parts. Decides which NVIDIA App features exist on this GPU.
fn rtx_series(gpu_name: &str) -> Option<u32> {
    let rest = &gpu_name[gpu_name.find("RTX ")? + 4..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    match digits.len() {
        4 => digits[..2].parse::<u32>().ok().map(|n| n / 10),
        3 => digits[..1].parse().ok(),
        _ => None,
    }
}

const VSYNC_APP: u32 = 0x6092_5292;
const VSYNC_OFF: u32 = 0x0841_6747;
const VSYNC_ON: u32 = 0x4781_4940;
const VSYNC_FAST: u32 = 0x1888_8888;
const VSYNC_HALF_REFRESH: u32 = 0x3261_0244;
const TEAR_STANDARD: u32 = 0x9686_1077;
const TEAR_ADAPTIVE: u32 = 0x9994_1284;
const DLSS_PRESET_RECOMMENDED: u32 = 0x00FF_FFFF;
const DLSS_FG_PRESET_RECOMMENDED: u32 = 0x00FF_FFFE;
const DLSS_MODE_APP: u32 = 3;
/// Driver default disk cache size, written when the user picks "Driver Default".
const SHADER_CACHE_DEFAULT_SIZE: u32 = 0x4000;

/// Settings whose stored value means the opposite of the toggle ("Trilinear optimization": 0 = on).
fn bool_inverted(setting_id: &str) -> bool {
    setting_id == "nv.tex_trilinear"
}

fn bool_key(setting_id: &str) -> Option<u32> {
    Some(match setting_id {
        "nv.smooth_motion" => DRS_SMOOTH_MOTION,
        "nv.rtx_dyn_vibrance" => DRS_RTX_DYNAMIC_VIBRANCE,
        "nv.fxaa" => DRS_FXAA_ENABLE,
        "nv.mfaa" => DRS_MFAA,
        "nv.tex_aniso_opt" => DRS_TEX_ANISO_OPT,
        "nv.tex_trilinear" => DRS_TEX_TRILINEAR_OPT,
        _ => return None,
    })
}

/// Enum settings whose UI option id is the stored DWORD itself.
fn identity_key(setting_id: &str) -> Option<u32> {
    Some(match setting_id {
        "nv.cuda_fallback" => DRS_CUDA_SYSMEM_FALLBACK,
        "nv.max_fps" => DRS_MAX_FRAME_RATE,
        "nv.bg_max_fps" => DRS_IDLE_MAX_FRAME_RATE,
        "nv.opengl_gdi" => DRS_OPENGL_GDI_COMPAT,
        "nv.vk_present" => DRS_VK_PRESENT_METHOD,
        "nv.tex_lod_bias" => DRS_TEX_NEG_LOD_BIAS,
        _ => return None,
    })
}

fn enum_of(cache: &BTreeMap<String, SettingValue>, key: &str) -> u32 {
    match cache.get(key) {
        Some(SettingValue::EnumId(v)) => *v,
        _ => 0,
    }
}

/// DLSS SR/RR overrides as NVIDIA App writes them: both follow the model preset and the
/// Super Resolution mode together, with Streamline override on whenever either is set.
fn dlss_writes(preset: u32, sr: u32, fg: u32) -> Vec<(u32, u32)> {
    let on = preset != 0 || sr != 0;
    let mode = match sr {
        1 => 4, // DLAA
        2 => 2, // Quality
        3 => 1, // Balanced
        4 => 0, // Performance
        5 => 5, // Ultra performance
        _ => DLSS_MODE_APP,
    };
    let ratio = match sr {
        2 => 0x43,
        3 => 0x3A,
        4 => 0x32,
        5 => 0x21,
        _ => 0,
    };
    let sr_preset = match (on, preset) {
        (false, _) => 0,
        (true, 0 | 1) => DLSS_PRESET_RECOMMENDED,
        (true, letter) => letter,
    };
    let rr_preset = if on { DLSS_PRESET_RECOMMENDED } else { 0 };
    let mut w = vec![
        (DRS_DLSS_SR_OVERRIDE, u32::from(on)),
        (DRS_DLSS_RR_OVERRIDE, u32::from(on)),
        (DRS_STREAMLINE_OVERRIDE, u32::from(on)),
        (DRS_DLSS_SR_PRESET, sr_preset),
        (DRS_DLSS_RR_PRESET, rr_preset),
        (DRS_DLSS_SR_MODE, mode),
        (DRS_DLSS_RR_MODE, mode),
        (DRS_DLSS_SR_RATIO, ratio),
        (DRS_DLSS_RR_RATIO, ratio),
    ];
    if preset != 0 {
        w.extend([(DRS_DLSS_FG_OVERRIDE, 1), (DRS_DLSS_FG_PRESET, DLSS_FG_PRESET_RECOMMENDED)]);
    } else if fg == 0 {
        w.extend([(DRS_DLSS_FG_OVERRIDE, 0), (DRS_DLSS_FG_PRESET, 0)]);
    }
    w
}

/// Every DRS key and DWORD a UI change writes, in one place, matching what NVIDIA Control Panel
/// and NVIDIA App write for the same choice. `None` for settings that are not DRS-backed.
pub fn drs_writes(
    setting_id: &str,
    value: &SettingValue,
    cache: &BTreeMap<String, SettingValue>,
) -> Option<Vec<(u32, u32)>> {
    if let (Some(key), SettingValue::Bool(b)) = (bool_key(setting_id), value) {
        return Some(vec![(key, u32::from(*b != bool_inverted(setting_id)))]);
    }
    let SettingValue::EnumId(v) = *value else {
        return None;
    };
    if let Some(key) = identity_key(setting_id) {
        return Some(vec![(key, v)]);
    }
    Some(match setting_id {
        "nv.dlss_preset" => dlss_writes(v, enum_of(cache, "nv.dlss_sr"), enum_of(cache, "nv.dlss_fg")),
        "nv.dlss_sr" => dlss_writes(enum_of(cache, "nv.dlss_preset"), v, enum_of(cache, "nv.dlss_fg")),
        "nv.dlss_fg" => {
            let keep_gate = v != 0 || enum_of(cache, "nv.dlss_preset") != 0;
            vec![
                (DRS_DLSS_FG_OVERRIDE, u32::from(keep_gate)),
                (DRS_DLSSG_MODE, if v != 0 { 2 } else { 0 }), // 2 = fixed count
                (DRS_DLSSG_MULTI_FRAME_COUNT, v),
            ]
        }
        // Control Panel writes all three keys: Off (0,0,0), On (1,1,0), Ultra (2,1,1).
        "nv.low_latency" => vec![
            (DRS_LOW_LATENCY_CPL_STATE, v.min(2)),
            (DRS_PRERENDER_LIMIT, u32::from(v != 0)),
            (DRS_FRL_LOW_LATENCY, u32::from(v == 2)),
        ],
        "nv.power_mode" => vec![(DRS_POWER_MANAGEMENT, if v == 1 { 1 } else { 5 })],
        "nv.shader_cache" => match v {
            1 => vec![(DRS_SHADER_CACHE_ENABLE, 0)],
            0 => vec![(DRS_SHADER_CACHE_ENABLE, 1), (DRS_SHADER_CACHE_SIZE, SHADER_CACHE_DEFAULT_SIZE)],
            size => vec![(DRS_SHADER_CACHE_ENABLE, 1), (DRS_SHADER_CACHE_SIZE, size)],
        },
        "nv.vsync" => {
            let mode = match v {
                1 => VSYNC_OFF,
                2 | 4 => VSYNC_ON,
                3 => VSYNC_FAST,
                5 => VSYNC_HALF_REFRESH,
                _ => VSYNC_APP,
            };
            let tear = if v >= 4 { TEAR_ADAPTIVE } else { TEAR_STANDARD };
            vec![(DRS_VSYNC_MODE, mode), (DRS_VSYNC_TEAR_CONTROL, tear)]
        }
        // Forcing a level also clamps negative LOD bias, as Control Panel does.
        "nv.af" => match v {
            0 => vec![(DRS_ANISO_MODE, 0), (DRS_TEX_NEG_LOD_BIAS, 0)],
            level => vec![
                (DRS_ANISO_MODE, 1),
                (DRS_ANISO_LEVEL, level),
                (DRS_TEX_NEG_LOD_BIAS, u32::from(level >= 2)),
            ],
        },
        "nv.aa_trans" => vec![
            (DRS_TRANSPARENCY_MSAA, if v == 1 { 4 } else { 0 }),
            (
                DRS_TRANSPARENCY_SSAA,
                match v {
                    2 => 0x14,
                    4 => 0x24,
                    8 => 0x34,
                    _ => 0,
                },
            ),
        ],
        // Performance and High performance also turn on anisotropic sample optimization.
        "nv.tex_quality" => vec![
            (
                DRS_TEX_QUALITY,
                match v {
                    0 => 0xFFFF_FFF6,
                    2 => 0x0A,
                    3 => 0x14,
                    _ => 0,
                },
            ),
            (DRS_TEX_ANISO_OPT, u32::from(v >= 2)),
        ],
        "nv.threaded_opt" => vec![(
            DRS_THREADED_OPT,
            match v {
                1 => 2,
                2 => 1,
                _ => 0,
            },
        )],
        _ => return None,
    })
}

/// Reads one UI setting back from DRS. `read` returns the effective DWORD of a key (the user
/// value, or the driver default when the key is not set).
pub fn drs_read(setting_id: &str, read: &dyn Fn(u32) -> Option<u32>) -> Option<SettingValue> {
    if let Some(key) = bool_key(setting_id) {
        return Some(SettingValue::Bool((read(key)? != 0) != bool_inverted(setting_id)));
    }
    if let Some(key) = identity_key(setting_id) {
        return Some(SettingValue::EnumId(read(key)?));
    }
    let on = |key| read(key).unwrap_or(0) != 0;
    let ui = match setting_id {
        "nv.dlss_preset" => match (on(DRS_DLSS_SR_OVERRIDE), read(DRS_DLSS_SR_PRESET)?) {
            (false, _) => 0,
            (true, DLSS_PRESET_RECOMMENDED | 0) => 1,
            (true, letter) => letter,
        },
        "nv.dlss_sr" if !on(DRS_DLSS_SR_OVERRIDE) => 0,
        "nv.dlss_sr" => match read(DRS_DLSS_SR_MODE)? {
            4 => 1,
            2 => 2,
            1 => 3,
            0 => 4,
            5 => 5,
            _ => 0,
        },
        "nv.dlss_fg" if !on(DRS_DLSS_FG_OVERRIDE) || !on(DRS_DLSSG_MODE) => 0,
        "nv.dlss_fg" => read(DRS_DLSSG_MULTI_FRAME_COUNT)?,
        "nv.low_latency" => match read(DRS_LOW_LATENCY_CPL_STATE) {
            Some(state) => state.min(2),
            None => u32::from(on(DRS_PRERENDER_LIMIT)),
        },
        "nv.power_mode" => u32::from(read(DRS_POWER_MANAGEMENT)? == 1),
        "nv.shader_cache" if !on(DRS_SHADER_CACHE_ENABLE) => 1,
        "nv.shader_cache" => match read(DRS_SHADER_CACHE_SIZE)? {
            SHADER_CACHE_DEFAULT_SIZE => 0,
            0 => 1,
            size => size,
        },
        "nv.vsync" => match (read(DRS_VSYNC_MODE)?, read(DRS_VSYNC_TEAR_CONTROL)) {
            (VSYNC_OFF, _) => 1,
            (VSYNC_ON, Some(TEAR_ADAPTIVE)) => 4,
            (VSYNC_ON, _) => 2,
            (VSYNC_FAST, _) => 3,
            (VSYNC_HALF_REFRESH, _) => 5,
            _ => 0,
        },
        "nv.af" if !on(DRS_ANISO_MODE) => 0,
        "nv.af" => read(DRS_ANISO_LEVEL)?,
        "nv.aa_trans" => match read(DRS_TRANSPARENCY_SSAA).unwrap_or(0) {
            0x14 => 2,
            0x24 => 4,
            0x34 => 8,
            _ => u32::from(read(DRS_TRANSPARENCY_MSAA).unwrap_or(0) == 4),
        },
        "nv.tex_quality" => match read(DRS_TEX_QUALITY)? {
            0xFFFF_FFF6 => 0,
            0x0A => 2,
            0x14 => 3,
            _ => 1,
        },
        "nv.threaded_opt" => match read(DRS_THREADED_OPT)? {
            2 => 1,
            1 => 2,
            _ => 0,
        },
        _ => return None,
    };
    Some(SettingValue::EnumId(ui))
}

/// Default value of every setting this GPU lists, keyed by setting id.
pub fn default_nvidia_values(gpu_name: &str) -> BTreeMap<String, SettingValue> {
    build_nvidia_3d_descriptors(&BTreeMap::new(), gpu_name)
        .into_iter()
        .map(|d| (d.id, d.default_value))
        .collect()
}

struct Item<'a> {
    id: &'a str,
    legacy: bool,
    label: &'a str,
    desc_vi: &'a str,
    desc_en: &'a str,
    control: SettingControl,
    default: SettingValue,
}

/// The NVIDIA 3D settings NVIDIA App or Control Panel offer on this GPU, each backed by DRS
/// keys in `drs_writes`. Controls the vendor apps keep outside DRS are not listed.
pub fn build_nvidia_3d_descriptors(
    cache: &BTreeMap<String, SettingValue>,
    gpu_name: &str,
) -> Vec<SettingDescriptor> {
    let series = rtx_series(gpu_name);
    let rtx = series.is_some();
    let mut items = Vec::new();
    if rtx {
        items.push(Item {
            id: "nv.dlss_preset",
            legacy: false,
            label: "DLSS Override - Model Presets",
            desc_vi: "Ghi đè model AI DLSS (Super Resolution, Ray Reconstruction, Frame Generation)",
            desc_en: "Override the DLSS AI model (Super Resolution, Ray Reconstruction, Frame Generation)",
            control: SettingControl::Enum(vec![
                opt(0, "Use 3D app setting"),
                opt(1, "Recommended"),
                opt(13, "Preset M (Transformer 2)"),
                opt(12, "Preset L (Transformer 2)"),
                opt(11, "Preset K (Transformer)"),
                opt(10, "Preset J (Transformer)"),
            ]),
            default: SettingValue::EnumId(0),
        });
        if series.is_some_and(|s| s >= 5) {
            items.push(Item {
                id: "nv.dlss_fg",
                legacy: false,
                label: "DLSS Override - Frame Generation Mode",
                desc_vi: "Ghi đè hệ số tạo khung hình DLSS Multi Frame Generation",
                desc_en: "Override the DLSS Multi Frame Generation multiplier",
                control: SettingControl::Enum(vec![
                    opt(0, "Use 3D app setting"),
                    opt(1, "2x"),
                    opt(2, "3x"),
                    opt(3, "4x"),
                ]),
                default: SettingValue::EnumId(0),
            });
        }
        items.push(Item {
            id: "nv.dlss_sr",
            legacy: false,
            label: "DLSS Override - Super Resolution Mode",
            desc_vi: "Ghi đè tỷ lệ dựng hình DLSS Super Resolution / DLAA",
            desc_en: "Override DLSS Super Resolution scale or force DLAA",
            control: SettingControl::Enum(vec![
                opt(0, "Use 3D app setting"),
                opt(1, "DLAA (100%)"),
                opt(2, "Quality (67%)"),
                opt(3, "Balanced (58%)"),
                opt(4, "Performance (50%)"),
                opt(5, "Ultra Performance (33%)"),
            ]),
            default: SettingValue::EnumId(0),
        });
    }
    if series.is_some_and(|s| s >= 4) {
        items.push(Item {
            id: "nv.smooth_motion",
            legacy: false,
            label: "Smooth Motion",
            desc_vi: "Tạo khung hình trung gian cấp driver cho game DX11/DX12",
            desc_en: "Driver-level frame interpolation for DX11/DX12 titles",
            control: SettingControl::Toggle,
            default: SettingValue::Bool(false),
        });
    }
    items.extend([
        Item {
            id: "nv.low_latency",
            legacy: false,
            label: "Low Latency Mode",
            desc_vi: "On: giới hạn 1 khung hình chờ CPU → GPU. Ultra: thêm giới hạn khung hình độ trễ thấp",
            desc_en: "On: limit the render queue to 1 frame. Ultra: also enables the low latency frame limiter",
            control: SettingControl::Enum(vec![opt(0, "Off"), opt(1, "On"), opt(2, "Ultra")]),
            default: SettingValue::EnumId(0),
        },
        Item {
            id: "nv.cuda_fallback",
            legacy: false,
            label: "CUDA - Sysmem Fallback Policy",
            desc_vi: "Cho phép hoặc chặn tràn VRAM sang RAM hệ thống khi chạy CUDA",
            desc_en: "Control system memory fallback when VRAM is full",
            control: SettingControl::Enum(vec![
                opt(0, "Driver Default"),
                opt(2, "Prefer No Sysmem Fallback"),
                opt(1, "Prefer Sysmem Fallback"),
            ]),
            default: SettingValue::EnumId(0),
        },
        Item {
            id: "nv.max_fps",
            legacy: false,
            label: "Max Frame Rate",
            desc_vi: "Giới hạn FPS tối đa qua driver NVIDIA",
            desc_en: "Driver-level maximum frame rate cap",
            control: SettingControl::Enum(vec![
                opt(0, "Off"),
                opt(60, "60 FPS"),
                opt(120, "120 FPS"),
                opt(144, "144 FPS"),
                opt(162, "162 FPS"),
                opt(240, "240 FPS"),
            ]),
            default: SettingValue::EnumId(0),
        },
        Item {
            id: "nv.opengl_gdi",
            legacy: false,
            label: "OpenGL GDI Compatibility",
            desc_vi: "Tương thích hiển thị cửa sổ OpenGL kết hợp Windows GDI",
            desc_en: "Compatibility between OpenGL and Windows GDI",
            control: SettingControl::Enum(vec![
                opt(2, "Auto"),
                opt(0, "Prefer Performance"),
                opt(1, "Prefer Compatible"),
            ]),
            default: SettingValue::EnumId(2),
        },
        Item {
            id: "nv.power_mode",
            legacy: false,
            label: "Power Management Mode",
            desc_vi: "Chế độ cấp xung nhịp / điện năng cho ngữ cảnh 3D",
            desc_en: "3D context clock & power policy",
            control: SettingControl::Enum(vec![
                opt(0, "Normal"),
                opt(1, "Prefer Maximum Performance"),
            ]),
            default: SettingValue::EnumId(0),
        },
    ]);
    if rtx {
        items.push(Item {
            id: "nv.rtx_dyn_vibrance",
            legacy: false,
            label: "RTX Dynamic Vibrance",
            desc_vi: "Tăng độ rực màu AI thích ứng theo từng khung hình game",
            desc_en: "AI-assisted per-frame color vibrancy enhancement",
            control: SettingControl::Toggle,
            default: SettingValue::Bool(false),
        });
    }
    items.extend([
        Item {
            id: "nv.shader_cache",
            legacy: false,
            label: "Shader Cache",
            desc_vi: "Dung lượng bộ nhớ đệm shader biên dịch trên đĩa",
            desc_en: "Disk quota for compiled shader cache",
            control: SettingControl::Enum(vec![
                opt(0, "Driver Default"),
                opt(1, "Disabled"),
                opt(128, "128 MB"),
                opt(512, "512 MB"),
                opt(1024, "1 GB"),
                opt(5120, "5 GB"),
                opt(10240, "10 GB"),
                opt(0xFFFF_FFFF, "Unlimited"),
            ]),
            default: SettingValue::EnumId(0),
        },
        Item {
            id: "nv.vsync",
            legacy: false,
            label: "Vertical Sync",
            desc_vi: "Đồng bộ dọc (theo app / Off / On / Fast / Adaptive)",
            desc_en: "Vertical synchronization mode",
            control: SettingControl::Enum(vec![
                opt(0, "Use 3D app setting"),
                opt(1, "Off"),
                opt(2, "On"),
                opt(3, "Fast"),
                opt(4, "Adaptive"),
                opt(5, "Adaptive (half refresh rate)"),
            ]),
            default: SettingValue::EnumId(0),
        },
        Item {
            id: "nv.vk_present",
            legacy: false,
            label: "Vulkan/OpenGL Present Method",
            desc_vi: "Cách xuất khung hình Vulkan/OpenGL",
            desc_en: "Swapchain presentation path for Vulkan/OpenGL",
            control: SettingControl::Enum(vec![
                opt(2, "Auto"),
                opt(0, "Prefer Native"),
                opt(1, "Prefer Layered on DXGI Swapchain"),
            ]),
            default: SettingValue::EnumId(2),
        },
        Item {
            id: "nv.af",
            legacy: true,
            label: "Anisotropic Filtering",
            desc_vi: "Lọc dị hướng bề mặt ở góc nhìn nghiêng; ép mức sẽ kẹp LOD bias như Control Panel",
            desc_en: "Sharpen textures viewed at oblique angles; forcing a level clamps LOD bias like Control Panel",
            control: SettingControl::Enum(vec![
                opt(0, "Application-controlled"),
                opt(1, "Off"),
                opt(2, "2x"),
                opt(4, "4x"),
                opt(8, "8x"),
                opt(16, "16x"),
            ]),
            default: SettingValue::EnumId(0),
        },
        Item {
            id: "nv.fxaa",
            legacy: true,
            label: "Antialiasing - FXAA",
            desc_vi: "Khử răng cưa hậu kỳ nhanh bằng driver",
            desc_en: "Fast approximate post-process antialiasing",
            control: SettingControl::Toggle,
            default: SettingValue::Bool(false),
        },
        Item {
            id: "nv.aa_trans",
            legacy: true,
            label: "Antialiasing - Transparency",
            desc_vi: "Khử răng cưa cho vật thể trong suốt (lá cây, hàng rào)",
            desc_en: "Antialiasing for alpha-tested transparent textures",
            control: SettingControl::Enum(vec![
                opt(0, "Off"),
                opt(1, "Multisample"),
                opt(2, "2x (supersample)"),
                opt(4, "4x (supersample)"),
                opt(8, "8x (supersample)"),
            ]),
            default: SettingValue::EnumId(0),
        },
        Item {
            id: "nv.bg_max_fps",
            legacy: true,
            label: "Background Application Max Frame Rate",
            desc_vi: "Giới hạn FPS khi cửa sổ game/app chạy nền",
            desc_en: "Cap framerate when application loses focus",
            control: SettingControl::Enum(vec![
                opt(0, "Off"),
                opt(20, "20 FPS"),
                opt(30, "30 FPS"),
                opt(60, "60 FPS"),
            ]),
            default: SettingValue::EnumId(30),
        },
        Item {
            id: "nv.mfaa",
            legacy: true,
            label: "Multi-Frame Sampled AA (MFAA)",
            desc_vi: "Khử răng cưa đa khung hình tối ưu hiệu năng hơn MSAA",
            desc_en: "Multi-Frame Sampled Antialiasing",
            control: SettingControl::Toggle,
            default: SettingValue::Bool(false),
        },
        Item {
            id: "nv.tex_aniso_opt",
            legacy: true,
            label: "Texture Filtering - Anisotropic Sample Optimization",
            desc_vi: "Giảm số mẫu lọc dị hướng để tăng nhẹ hiệu năng",
            desc_en: "Limit anisotropic samples for minor performance gain",
            control: SettingControl::Toggle,
            default: SettingValue::Bool(false),
        },
        Item {
            id: "nv.tex_lod_bias",
            legacy: true,
            label: "Texture Filtering - Negative LOD Bias",
            desc_vi: "Allow để giữ độ nét hoặc Clamp để giảm nhấp nháy texture",
            desc_en: "Allow sharp LOD bias or Clamp to reduce shimmering",
            control: SettingControl::Enum(vec![opt(0, "Allow"), opt(1, "Clamp")]),
            default: SettingValue::EnumId(0),
        },
        Item {
            id: "nv.tex_quality",
            legacy: true,
            label: "Texture Filtering - Quality",
            desc_vi: "Ưu tiên độ nét texture hay hiệu năng lọc mẫu",
            desc_en: "Trade-off between texture filtering fidelity and speed",
            control: SettingControl::Enum(vec![
                opt(0, "High Quality"),
                opt(1, "Quality"),
                opt(2, "Performance"),
                opt(3, "High Performance"),
            ]),
            default: SettingValue::EnumId(1),
        },
        Item {
            id: "nv.tex_trilinear",
            legacy: true,
            label: "Texture Filtering - Trilinear Optimization",
            desc_vi: "Tối ưu lọc tuyến tính ba chiều cho texture",
            desc_en: "Optimize trilinear texture filtering",
            control: SettingControl::Toggle,
            default: SettingValue::Bool(true),
        },
        Item {
            id: "nv.threaded_opt",
            legacy: true,
            label: "Threaded Optimization",
            desc_vi: "Phân luồng xử lý lệnh đồ họa đa nhân CPU",
            desc_en: "Multi-threaded CPU command dispatch",
            control: SettingControl::Enum(vec![opt(0, "Auto"), opt(1, "Off"), opt(2, "On")]),
            default: SettingValue::EnumId(0),
        },
    ]);

    let main_sec = "NVIDIA Driver Settings (DRS · nvdrsdb.bin)";
    let legacy_sec = "Legacy Settings (NVIDIA DRS)";
    items
        .into_iter()
        .map(|it| SettingDescriptor {
            id: it.id.into(),
            section: if it.legacy { legacy_sec } else { main_sec }.into(),
            is_legacy: it.legacy,
            label_vi: it.label.into(),
            label_en: it.label.into(),
            desc_vi: it.desc_vi.into(),
            desc_en: it.desc_en.into(),
            control: it.control,
            value: cache.get(it.id).cloned().unwrap_or_else(|| it.default.clone()),
            default_value: it.default,
            supported: true,
            lock_reason: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(id: &str, ui: SettingValue, cache: &BTreeMap<String, SettingValue>) -> SettingValue {
        let writes: BTreeMap<u32, u32> = drs_writes(id, &ui, cache).unwrap().into_iter().collect();
        drs_read(id, &|k| writes.get(&k).copied()).unwrap()
    }

    #[test]
    fn every_listed_setting_round_trips() {
        let cache = BTreeMap::new();
        for d in build_nvidia_3d_descriptors(&cache, "NVIDIA GeForce RTX 5070 Laptop GPU") {
            match &d.control {
                SettingControl::Toggle => {
                    for b in [false, true] {
                        assert_eq!(round_trip(&d.id, SettingValue::Bool(b), &cache), SettingValue::Bool(b), "{}", d.id);
                    }
                }
                SettingControl::Enum(opts) => {
                    for o in opts {
                        let v = SettingValue::EnumId(o.id);
                        assert_eq!(round_trip(&d.id, v.clone(), &cache), v, "{}={}", d.id, o.id);
                    }
                }
                _ => panic!("unexpected control for {}", d.id),
            }
        }
    }

    #[test]
    fn writes_match_vendor_apps() {
        let cache = BTreeMap::new();
        let w = |id, v| drs_writes(id, &SettingValue::EnumId(v), &cache).unwrap();
        assert_eq!(
            w("nv.low_latency", 2),
            vec![(DRS_LOW_LATENCY_CPL_STATE, 2), (DRS_PRERENDER_LIMIT, 1), (DRS_FRL_LOW_LATENCY, 1)]
        );
        assert!(w("nv.vsync", 4).contains(&(DRS_VSYNC_TEAR_CONTROL, TEAR_ADAPTIVE)));
        assert!(w("nv.af", 16).contains(&(DRS_TEX_NEG_LOD_BIAS, 1)));
        assert!(w("nv.tex_quality", 3).contains(&(DRS_TEX_ANISO_OPT, 1)));
        let rec = w("nv.dlss_preset", 1);
        for key in [DRS_DLSS_SR_OVERRIDE, DRS_DLSS_RR_OVERRIDE, DRS_STREAMLINE_OVERRIDE, DRS_DLSS_FG_OVERRIDE] {
            assert!(rec.contains(&(key, 1)), "{key:#x}");
        }
        assert!(rec.contains(&(DRS_DLSS_FG_PRESET, DLSS_FG_PRESET_RECOMMENDED)));
        assert!(w("nv.dlss_sr", 3).contains(&(DRS_DLSS_SR_RATIO, 0x3A)));
    }

    #[test]
    fn features_follow_gpu_generation() {
        let ids = |name| {
            build_nvidia_3d_descriptors(&BTreeMap::new(), name)
                .into_iter()
                .map(|d| d.id)
                .collect::<Vec<_>>()
        };
        let rtx40 = ids("NVIDIA GeForce RTX 4060 Laptop GPU");
        assert!(rtx40.contains(&"nv.smooth_motion".into()) && !rtx40.contains(&"nv.dlss_fg".into()));
        assert!(ids("NVIDIA GeForce RTX 5080").contains(&"nv.dlss_fg".into()));
        let gtx = ids("NVIDIA GeForce GTX 1650");
        assert!(!gtx.contains(&"nv.dlss_preset".into()) && !gtx.contains(&"nv.smooth_motion".into()));
        assert_eq!(rtx_series("NVIDIA GeForce RTX 2080 Ti"), Some(2));
    }
}
