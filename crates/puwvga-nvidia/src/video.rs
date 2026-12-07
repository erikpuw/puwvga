//! NVIDIA Control Panel's "Adjust video color settings" and "Adjust video image settings".
//!
//! These are not in DRS. NVCP writes them as `_User_*` values into the adapter's driver key
//! (`Control\Class\{4d36e968…}\NNNN`) and into every subkey of `Control\Video\{VideoID}`, the
//! same values in each. Per-display values are named `_User_SUB0_DFP<n>_<KIND>_<Name>`, RTX
//! Video Super Resolution `_User_Global_<KIND>_SuperResolution`. `VAL_` holds the value, `XEN_`
//! whether the page uses the NVIDIA setting (`0x80000001`) or the video player's (`0`), and
//! `XALG_` an 8-byte choice. The encodings below were measured against NVCP (driver 59x).
//! Writing needs an elevated process: the keys live under HKLM.

use puwvga_core::{BackendError, SettingControl, SettingDescriptor, SettingOption, SettingValue};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE,
    KEY_QUERY_VALUE, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_DWORD, REG_SAM_FLAGS, REG_VALUE_TYPE,
};
use windows::core::{PCWSTR, PWSTR};

const SECTION: &str = "NVIDIA Video";
const XEN_NVIDIA: u32 = 0x8000_0001;
const XEN_PLAYER: u32 = 0;
/// Written by NVCP alongside the first video change.
const ACTIVE_DEVICE: &str = "_User_Video_Active_Device";
const ACTIVE_DEVICE_VALUE: u32 = 0x8000_0000;
const CADENCE_INVERSE_TELECINE: u8 = 0x04;
const SR_DAT_LEN: usize = 128;

pub const ID_COLOR_NVIDIA: &str = "nv.video.color_nvidia";
pub const ID_BRIGHTNESS: &str = "nv.video.brightness";
pub const ID_CONTRAST: &str = "nv.video.contrast";
pub const ID_HUE: &str = "nv.video.hue";
pub const ID_SATURATION: &str = "nv.video.saturation";
pub const ID_DYNAMIC_RANGE: &str = "nv.video.dynamic_range";
pub const ID_EDGE_NVIDIA: &str = "nv.video.edge_nvidia";
pub const ID_EDGE: &str = "nv.video.edge";
pub const ID_NOISE_NVIDIA: &str = "nv.video.noise_nvidia";
pub const ID_NOISE: &str = "nv.video.noise";
pub const ID_INVERSE_TELECINE: &str = "nv.video.inverse_telecine";
pub const ID_SUPER_RESOLUTION: &str = "nv.video.super_resolution";

/// The values the "With the NVIDIA settings" switch of the color page covers, with their defaults.
const COLOR_VALUES: [(&str, u32); 7] = [
    ("Brightness", 0),
    ("Contrast", 100),
    ("Hue", 0),
    ("Saturation", 100),
    ("RGB_Gamma_R", 100),
    ("RGB_Gamma_G", 100),
    ("RGB_Gamma_B", 100),
];

#[derive(Debug, Clone, PartialEq)]
pub enum Raw {
    Dword(u32),
    Binary(Vec<u8>),
}

impl Raw {
    fn dword(&self) -> Option<u32> {
        match self {
            Raw::Dword(v) => Some(*v),
            Raw::Binary(_) => None,
        }
    }

    fn first_byte(&self) -> Option<u8> {
        match self {
            Raw::Binary(b) => b.first().copied(),
            Raw::Dword(_) => None,
        }
    }
}

fn display_name(dfp: u32, kind: &str, name: &str) -> String {
    format!("_User_SUB0_DFP{dfp}_{kind}_{name}")
}

fn global_name(kind: &str, name: &str) -> String {
    format!("_User_Global_{kind}_{name}")
}

fn xalg(first: u8) -> Raw {
    Raw::Binary(vec![first, 0, 0, 0, 0, 0, 0, 0])
}

// NVCP's sliders against the stored values. Contrast and saturation keep their 50% point at 100
// but start from 40 and 13; the driver truncates.
pub fn brightness_raw(pct: f32) -> u32 {
    (((pct.clamp(0.0, 100.0) - 50.0) * 2.0).round() as i32) as u32
}
pub fn brightness_pct(raw: u32) -> f32 {
    (raw as i32 as f32 / 2.0 + 50.0).round().clamp(0.0, 100.0)
}
pub fn contrast_raw(pct: f32) -> u32 {
    (40.0 + 1.2 * pct.clamp(0.0, 100.0)) as u32
}
pub fn contrast_pct(raw: u32) -> f32 {
    ((raw as f32 - 40.0) / 1.2).round().clamp(0.0, 100.0)
}
pub fn saturation_raw(pct: f32) -> u32 {
    (13.0 + 1.74 * pct.clamp(0.0, 100.0)) as u32
}
pub fn saturation_pct(raw: u32) -> f32 {
    ((raw as f32 - 13.0) / 1.74).round().clamp(0.0, 100.0)
}
/// NVCP shows hue in degrees, 179° being the stored 0.
pub fn hue_raw(deg: f32) -> u32 {
    (deg.clamp(0.0, 359.0).round() as i32 - 179) as u32
}
pub fn hue_deg(raw: u32) -> f32 {
    (raw as i32 + 179).clamp(0, 359) as f32
}

fn slider(min: f32, max: f32, unit: &str) -> SettingControl {
    SettingControl::Slider { min, max, step: 1.0, unit: unit.into() }
}

fn enum_of(options: &[(u32, &str, &str)]) -> SettingControl {
    SettingControl::Enum(
        options
            .iter()
            .map(|&(id, vi, en)| SettingOption { id, label_vi: vi.into(), label_en: en.into() })
            .collect(),
    )
}

#[allow(clippy::too_many_arguments)]
fn descriptor(
    id: &str,
    label_vi: &str,
    label_en: &str,
    desc_vi: &str,
    desc_en: &str,
    control: SettingControl,
    value: SettingValue,
    default_value: SettingValue,
) -> SettingDescriptor {
    SettingDescriptor {
        id: id.into(),
        section: SECTION.into(),
        is_legacy: false,
        label_vi: label_vi.into(),
        label_en: label_en.into(),
        desc_vi: desc_vi.into(),
        desc_en: desc_en.into(),
        control,
        value,
        default_value,
        supported: true,
        lock_reason: None,
    }
}

/// The video settings as `read` holds them. Without `dfp` (no panel on the NVIDIA GPU, e.g.
/// Optimus) only the global RTX Video Super Resolution is listed, as in NVCP.
pub fn list(read: &dyn Fn(&str) -> Option<Raw>, dfp: Option<u32>) -> Vec<SettingDescriptor> {
    let mut out = Vec::new();
    if let Some(n) = dfp {
        let val = |name: &str, default: u32| read(&display_name(n, "VAL", name)).and_then(|r| r.dword()).unwrap_or(default);
        let nvidia = |name: &str| read(&display_name(n, "XEN", name)).and_then(|r| r.dword()) == Some(XEN_NVIDIA);
        let color_note_vi = "Có tác dụng khi bật \"Dùng màu của NVIDIA\"";
        let color_note_en = "Applies while \"Use NVIDIA color\" is on";

        out.push(descriptor(
            ID_COLOR_NVIDIA,
            "Dùng màu của NVIDIA cho video",
            "Use NVIDIA color for video",
            "Tắt: theo trình phát video",
            "Off: follow the video player",
            SettingControl::Toggle,
            SettingValue::Bool(nvidia("Brightness")),
            SettingValue::Bool(false),
        ));
        out.push(descriptor(
            ID_BRIGHTNESS, "Độ sáng", "Brightness", color_note_vi, color_note_en,
            slider(0.0, 100.0, "%"),
            SettingValue::Float(brightness_pct(val("Brightness", 0))),
            SettingValue::Float(50.0),
        ));
        out.push(descriptor(
            ID_CONTRAST, "Độ tương phản", "Contrast", color_note_vi, color_note_en,
            slider(0.0, 100.0, "%"),
            SettingValue::Float(contrast_pct(val("Contrast", 100))),
            SettingValue::Float(50.0),
        ));
        out.push(descriptor(
            ID_HUE, "Tông màu", "Hue", color_note_vi, color_note_en,
            slider(0.0, 359.0, "°"),
            SettingValue::Float(hue_deg(val("Hue", 0))),
            SettingValue::Float(179.0),
        ));
        out.push(descriptor(
            ID_SATURATION, "Độ bão hòa", "Saturation", color_note_vi, color_note_en,
            slider(0.0, 100.0, "%"),
            SettingValue::Float(saturation_pct(val("Saturation", 100))),
            SettingValue::Float(50.0),
        ));
        let limited = read(&display_name(n, "XALG", "Color_Range")).and_then(|r| r.first_byte()) == Some(1);
        out.push(descriptor(
            ID_DYNAMIC_RANGE, "Dải động", "Dynamic range", color_note_vi, color_note_en,
            enum_of(&[(0, "Full (0-255)", "Full (0-255)"), (1, "Limited (16-235)", "Limited (16-235)")]),
            SettingValue::EnumId(u32::from(limited)),
            SettingValue::EnumId(0),
        ));

        for (toggle, level, name, vi, en) in [
            (ID_EDGE_NVIDIA, ID_EDGE, "Edge_Enhance", "Làm nét cạnh", "Edge enhancement"),
            (ID_NOISE_NVIDIA, ID_NOISE, "Noise_Reduce", "Giảm nhiễu", "Noise reduction"),
        ] {
            out.push(descriptor(
                toggle,
                &format!("{vi}: dùng mức của NVIDIA"),
                &format!("{en}: use the NVIDIA setting"),
                "Tắt: theo trình phát video",
                "Off: follow the video player",
                SettingControl::Toggle,
                SettingValue::Bool(nvidia(name)),
                SettingValue::Bool(false),
            ));
            out.push(descriptor(
                level,
                &format!("Mức {}", vi.to_lowercase()),
                &format!("{en} level"),
                "Có tác dụng khi dùng mức của NVIDIA",
                "Applies with the NVIDIA setting",
                slider(0.0, 100.0, "%"),
                SettingValue::Float(val(name, 0).min(100) as f32),
                SettingValue::Float(0.0),
            ));
        }

        let telecine = read(&display_name(n, "XALG", "Cadence"))
            .and_then(|r| r.first_byte())
            .is_none_or(|b| b & CADENCE_INVERSE_TELECINE != 0);
        out.push(descriptor(
            ID_INVERSE_TELECINE,
            "Khử xen kẽ: inverse telecine",
            "Deinterlacing: inverse telecine",
            "",
            "",
            SettingControl::Toggle,
            SettingValue::Bool(telecine),
            SettingValue::Bool(true),
        ));
    }

    let sr = read(&global_name("VAL", "SuperResolution")).and_then(|r| r.dword()).unwrap_or(0).min(5);
    out.push(descriptor(
        ID_SUPER_RESOLUTION,
        "RTX Video Super Resolution",
        "RTX Video Super Resolution",
        "Mức cao hơn dùng nhiều tài nguyên GPU hơn",
        "Higher levels use more GPU resources",
        enum_of(&[
            (0, "Tắt", "Off"),
            (5, "Tự động", "Auto"),
            (1, "Mức 1", "Level 1"),
            (2, "Mức 2", "Level 2"),
            (3, "Mức 3", "Level 3"),
            (4, "Mức 4", "Level 4"),
        ]),
        SettingValue::EnumId(sr),
        SettingValue::EnumId(0),
    ));
    out
}

/// The registry values one setting change writes, for every display in `dfps`. NVCP writes the
/// companions of a value (its `XEN_`, `XALG_`, the SR data block) together with it, so missing
/// companions are filled with NVCP's defaults.
pub fn writes(
    setting_id: &str,
    value: &SettingValue,
    dfps: &[u32],
    read: &dyn Fn(&str) -> Option<Raw>,
) -> Option<Vec<(String, Raw)>> {
    let mut out = Vec::new();
    let put_missing = |out: &mut Vec<(String, Raw)>, name: String, raw: Raw| {
        if read(&name).is_none() {
            out.push((name, raw));
        }
    };

    if setting_id == ID_SUPER_RESOLUTION {
        let SettingValue::EnumId(level @ 0..=5) = value else { return None };
        out.push((global_name("VAL", "SuperResolution"), Raw::Dword(*level)));
        out.push((global_name("XEN", "SuperResolution"), Raw::Dword(XEN_NVIDIA)));
        put_missing(&mut out, global_name("DAT", "SuperResolution"), Raw::Binary(vec![0; SR_DAT_LEN]));
        put_missing(&mut out, ACTIVE_DEVICE.into(), Raw::Dword(ACTIVE_DEVICE_VALUE));
        return Some(out);
    }

    if dfps.is_empty() {
        return None;
    }
    let pct = |v: &SettingValue| match v {
        SettingValue::Float(f) => Some(*f),
        SettingValue::Int(i) => Some(*i as f32),
        _ => None,
    };
    let on = |v: &SettingValue| match v {
        SettingValue::Bool(b) => Some(*b),
        _ => None,
    };
    let xen = |b: bool| Raw::Dword(if b { XEN_NVIDIA } else { XEN_PLAYER });

    for &n in dfps {
        match setting_id {
            ID_COLOR_NVIDIA => {
                let b = on(value)?;
                for (name, default) in COLOR_VALUES {
                    put_missing(&mut out, display_name(n, "VAL", name), Raw::Dword(default));
                    out.push((display_name(n, "XEN", name), xen(b)));
                }
                put_missing(&mut out, display_name(n, "XALG", "Color_Range"), xalg(0));
                out.push((display_name(n, "XEN", "Color_Range"), xen(b)));
            }
            ID_BRIGHTNESS => out.push((display_name(n, "VAL", "Brightness"), Raw::Dword(brightness_raw(pct(value)?)))),
            ID_CONTRAST => out.push((display_name(n, "VAL", "Contrast"), Raw::Dword(contrast_raw(pct(value)?)))),
            ID_HUE => out.push((display_name(n, "VAL", "Hue"), Raw::Dword(hue_raw(pct(value)?)))),
            ID_SATURATION => out.push((display_name(n, "VAL", "Saturation"), Raw::Dword(saturation_raw(pct(value)?)))),
            ID_DYNAMIC_RANGE => {
                let SettingValue::EnumId(id @ 0..=1) = value else { return None };
                out.push((display_name(n, "XALG", "Color_Range"), xalg(*id as u8)));
            }
            ID_EDGE_NVIDIA | ID_NOISE_NVIDIA => {
                let name = if setting_id == ID_EDGE_NVIDIA { "Edge_Enhance" } else { "Noise_Reduce" };
                put_missing(&mut out, display_name(n, "VAL", name), Raw::Dword(0));
                put_missing(&mut out, display_name(n, "XALG", name), xalg(0));
                out.push((display_name(n, "XEN", name), xen(on(value)?)));
            }
            ID_EDGE | ID_NOISE => {
                let name = if setting_id == ID_EDGE { "Edge_Enhance" } else { "Noise_Reduce" };
                out.push((display_name(n, "VAL", name), Raw::Dword(pct(value)?.clamp(0.0, 100.0).round() as u32)));
            }
            ID_INVERSE_TELECINE => {
                let first = if on(value)? { CADENCE_INVERSE_TELECINE } else { 0 };
                out.push((display_name(n, "XALG", "Cadence"), xalg(first)));
                out.push((display_name(n, "XEN", "Cadence"), Raw::Dword(XEN_NVIDIA)));
            }
            _ => return None,
        }
    }
    put_missing(&mut out, ACTIVE_DEVICE.into(), Raw::Dword(ACTIVE_DEVICE_VALUE));
    Some(out)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct Key(HKEY);

impl Key {
    fn open(path: &str, access: REG_SAM_FLAGS) -> Result<Self, WIN32_ERROR> {
        let path = wide(path);
        let mut h = HKEY::default();
        let rc = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(path.as_ptr()), 0, access, &mut h) };
        if rc == ERROR_SUCCESS { Ok(Key(h)) } else { Err(rc) }
    }

    fn read(&self, name: &str) -> Option<(REG_VALUE_TYPE, Vec<u8>)> {
        let name = wide(name);
        let (mut ty, mut len) = (REG_VALUE_TYPE::default(), 0u32);
        let rc = unsafe { RegQueryValueExW(self.0, PCWSTR(name.as_ptr()), None, Some(&mut ty), None, Some(&mut len)) };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        let rc = unsafe {
            RegQueryValueExW(self.0, PCWSTR(name.as_ptr()), None, Some(&mut ty), Some(buf.as_mut_ptr()), Some(&mut len))
        };
        (rc == ERROR_SUCCESS).then(|| {
            buf.truncate(len as usize);
            (ty, buf)
        })
    }

    fn raw(&self, name: &str) -> Option<Raw> {
        match self.read(name)? {
            (REG_DWORD, b) if b.len() == 4 => Some(Raw::Dword(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))),
            (REG_BINARY, b) => Some(Raw::Binary(b)),
            _ => None,
        }
    }

    fn string(&self, name: &str) -> Option<String> {
        let (_, b) = self.read(name)?;
        let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|&u| u != 0).collect();
        Some(String::from_utf16_lossy(&units))
    }

    fn subkeys(&self) -> Vec<String> {
        let mut out = Vec::new();
        for i in 0.. {
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            let rc = unsafe { RegEnumKeyExW(self.0, i, PWSTR(buf.as_mut_ptr()), &mut len, None, PWSTR::null(), None, None) };
            if rc != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        out
    }

    fn set(&self, name: &str, raw: &Raw) -> Result<(), WIN32_ERROR> {
        let name = wide(name);
        let (ty, data) = match raw {
            Raw::Dword(v) => (REG_DWORD, v.to_le_bytes().to_vec()),
            Raw::Binary(b) => (REG_BINARY, b.clone()),
        };
        let rc = unsafe { RegSetValueExW(self.0, PCWSTR(name.as_ptr()), 0, ty, Some(&data)) };
        if rc == ERROR_SUCCESS { Ok(()) } else { Err(rc) }
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

const CONTROL: &str = r"SYSTEM\CurrentControlSet\Control";

/// The registry keys NVCP keeps the video settings in, for the GPU nvlddmkm drives.
pub struct VideoRegistry {
    /// The adapter's driver key first (read from), then the `Video\{VideoID}\NNNN` copies.
    paths: Vec<String>,
}

impl VideoRegistry {
    /// `nvlddmkm\Video\VideoID` names the `Control\Video\{id}` key, whose `Video\Driver` is the
    /// adapter's driver key under `Control\Class`.
    pub fn locate() -> Option<Self> {
        let id = Key::open(r"SYSTEM\CurrentControlSet\Services\nvlddmkm\Video", KEY_QUERY_VALUE).ok()?.string("VideoID")?;
        let video = format!(r"{CONTROL}\Video\{id}");
        let driver = Key::open(&format!(r"{video}\Video"), KEY_QUERY_VALUE).ok()?.string("Driver")?;
        let mut paths = vec![format!(r"{CONTROL}\Class\{driver}")];
        Key::open(&paths[0], KEY_QUERY_VALUE).ok()?;
        let copies = Key::open(&video, KEY_READ).ok()?.subkeys();
        paths.extend(
            copies
                .into_iter()
                .filter(|k| k.len() == 4 && k.bytes().all(|b| b.is_ascii_digit()))
                .map(|k| format!(r"{video}\{k}")),
        );
        Some(Self { paths })
    }

    /// Reads one value from the driver key.
    pub fn read(&self, name: &str) -> Option<Raw> {
        Key::open(&self.paths[0], KEY_QUERY_VALUE).ok()?.raw(name)
    }

    /// Writes every value into every key; a non-elevated process gets `AccessDenied`.
    pub fn write(&self, values: &[(String, Raw)]) -> Result<(), BackendError> {
        let fail = |rc: WIN32_ERROR| {
            if rc == ERROR_ACCESS_DENIED {
                BackendError::AccessDenied("NVIDIA Video".into())
            } else {
                BackendError::DriverError { code: rc.0 as i32, message: "registry write (NVIDIA Video)".into() }
            }
        };
        for path in &self.paths {
            let key = Key::open(path, KEY_SET_VALUE | KEY_QUERY_VALUE).map_err(fail)?;
            for (name, raw) in values {
                key.set(name, raw).map_err(fail)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Readings taken from NVCP: (slider, stored value).
    #[test]
    fn encodings_match_nvcp() {
        for (pct, raw) in [(50.0, 0i32), (60.0, 20), (100.0, 100), (0.0, -100)] {
            assert_eq!(brightness_raw(pct), raw as u32);
            assert_eq!(brightness_pct(raw as u32), pct);
        }
        for (pct, raw) in [(0.0, 40), (40.0, 88), (50.0, 100), (85.0, 142), (100.0, 160)] {
            assert_eq!(contrast_raw(pct), raw);
            assert_eq!(contrast_pct(raw), pct);
        }
        for (pct, raw) in [(0.0, 13), (50.0, 100), (55.0, 108), (75.0, 143), (100.0, 187)] {
            assert_eq!(saturation_raw(pct), raw);
            assert_eq!(saturation_pct(raw), pct);
        }
        for (deg, raw) in [(179.0, 0i32), (180.0, 1)] {
            assert_eq!(hue_raw(deg), raw as u32);
            assert_eq!(hue_deg(raw as u32), deg);
        }
        assert_eq!(hue_deg(-180i32 as u32), 0.0);
        // Driver readings off by one from the slider still show the slider's value.
        assert_eq!(brightness_pct(101), 100.0);
    }

    fn store(values: &[(&str, Raw)]) -> BTreeMap<String, Raw> {
        values.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
    }

    #[test]
    fn lists_nothing_per_display_without_an_nvidia_panel() {
        let empty: BTreeMap<String, Raw> = BTreeMap::new();
        let list = list(&|n| empty.get(n).cloned(), None);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, ID_SUPER_RESOLUTION);
        assert_eq!(list[0].value, SettingValue::EnumId(0));
    }

    #[test]
    fn reads_the_values_nvcp_wrote() {
        let s = store(&[
            ("_User_SUB0_DFP5_VAL_Brightness", Raw::Dword(20)),
            ("_User_SUB0_DFP5_XEN_Brightness", Raw::Dword(XEN_NVIDIA)),
            ("_User_SUB0_DFP5_VAL_Contrast", Raw::Dword(88)),
            ("_User_SUB0_DFP5_VAL_Hue", Raw::Dword(1)),
            ("_User_SUB0_DFP5_VAL_Saturation", Raw::Dword(108)),
            ("_User_SUB0_DFP5_XALG_Color_Range", xalg(1)),
            ("_User_SUB0_DFP5_VAL_Edge_Enhance", Raw::Dword(50)),
            ("_User_SUB0_DFP5_XEN_Edge_Enhance", Raw::Dword(XEN_NVIDIA)),
            ("_User_SUB0_DFP5_XEN_Noise_Reduce", Raw::Dword(XEN_PLAYER)),
            ("_User_SUB0_DFP5_XALG_Cadence", xalg(0)),
            ("_User_Global_VAL_SuperResolution", Raw::Dword(4)),
        ]);
        let list = list(&|n| s.get(n).cloned(), Some(5));
        let get = |id: &str| list.iter().find(|d| d.id == id).unwrap().value.clone();
        assert_eq!(get(ID_COLOR_NVIDIA), SettingValue::Bool(true));
        assert_eq!(get(ID_BRIGHTNESS), SettingValue::Float(60.0));
        assert_eq!(get(ID_CONTRAST), SettingValue::Float(40.0));
        assert_eq!(get(ID_HUE), SettingValue::Float(180.0));
        assert_eq!(get(ID_SATURATION), SettingValue::Float(55.0));
        assert_eq!(get(ID_DYNAMIC_RANGE), SettingValue::EnumId(1));
        assert_eq!(get(ID_EDGE_NVIDIA), SettingValue::Bool(true));
        assert_eq!(get(ID_EDGE), SettingValue::Float(50.0));
        assert_eq!(get(ID_NOISE_NVIDIA), SettingValue::Bool(false));
        assert_eq!(get(ID_INVERSE_TELECINE), SettingValue::Bool(false));
        assert_eq!(get(ID_SUPER_RESOLUTION), SettingValue::EnumId(4));
    }

    #[test]
    fn absent_values_read_as_nvcp_defaults() {
        let empty: BTreeMap<String, Raw> = BTreeMap::new();
        for d in list(&|n| empty.get(n).cloned(), Some(5)) {
            assert_eq!(d.value, d.default_value, "{}", d.id);
        }
    }

    #[test]
    fn writes_companions_like_nvcp() {
        let empty: BTreeMap<String, Raw> = BTreeMap::new();
        let read = |n: &str| empty.get(n).cloned();
        let w = writes(ID_COLOR_NVIDIA, &SettingValue::Bool(true), &[5], &read).unwrap();
        assert!(w.contains(&("_User_SUB0_DFP5_XEN_Saturation".into(), Raw::Dword(XEN_NVIDIA))));
        assert!(w.contains(&("_User_SUB0_DFP5_VAL_Contrast".into(), Raw::Dword(100))));
        assert!(w.contains(&("_User_SUB0_DFP5_XEN_Color_Range".into(), Raw::Dword(XEN_NVIDIA))));
        assert!(w.contains(&(ACTIVE_DEVICE.into(), Raw::Dword(ACTIVE_DEVICE_VALUE))));

        let w = writes(ID_INVERSE_TELECINE, &SettingValue::Bool(false), &[5], &read).unwrap();
        assert!(w.contains(&("_User_SUB0_DFP5_XALG_Cadence".into(), xalg(0))));

        let w = writes(ID_SUPER_RESOLUTION, &SettingValue::EnumId(5), &[], &read).unwrap();
        assert_eq!(w[0], ("_User_Global_VAL_SuperResolution".into(), Raw::Dword(5)));
        assert!(w.contains(&("_User_Global_DAT_SuperResolution".into(), Raw::Binary(vec![0; SR_DAT_LEN]))));

        let w = writes(ID_CONTRAST, &SettingValue::Float(100.0), &[5, 6], &read).unwrap();
        assert!(w.contains(&("_User_SUB0_DFP6_VAL_Contrast".into(), Raw::Dword(160))));

        assert!(writes(ID_CONTRAST, &SettingValue::Float(50.0), &[], &read).is_none());
        assert!(writes(ID_SUPER_RESOLUTION, &SettingValue::EnumId(6), &[], &read).is_none());
    }

    /// Reads this machine's live values; never writes.
    #[test]
    fn reads_live_registry() {
        if let Some(reg) = VideoRegistry::locate() {
            let list = list(&|n| reg.read(n), Some(5));
            assert!(list.iter().any(|d| d.id == ID_SUPER_RESOLUTION));
            println!("{:#?}", list.iter().map(|d| (&d.id, &d.value)).collect::<Vec<_>>());
        }
    }
}
