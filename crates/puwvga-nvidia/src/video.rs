//! NVIDIA Control Panel's "Adjust video color settings" and "Adjust video image settings".
//!
//! These are not in DRS. NVCP reads and writes them through NvXDCore's settings broker (see
//! `nvxd`), one operation per control; the service stores them, so no elevation is needed. In
//! each operation key `KEY_MODE` says whether the page uses the NVIDIA setting (`MODE_NVIDIA`) or
//! the video player's (`MODE_PLAYER`), and `KEY_LEVEL` holds a slider. The operation ids, keys and
//! encodings were measured with Frida against NVCP (driver r620); the defaults are the ones the
//! broker reports.

use crate::nvxd::{Entry, StateData, FLAG_CURRENT};
use puwvga_core::{BackendError, SettingControl, SettingDescriptor, SettingLockReason, SettingOption, SettingValue};
use windows::core::GUID;

const SECTION: &str = "NVIDIA Video";

const KEY_MODE: u32 = 0x1F0001;
const KEY_LEVEL: u32 = 0x200001;
const KEY_LIMITED_RANGE: u32 = 0x220001;
const KEY_CADENCE: u32 = 0x250001;
const KEY_SUPER_RESOLUTION: u32 = 0x260001;
const MODE_PLAYER: u32 = 0;
const MODE_NVIDIA: u32 = 2;
const CADENCE_INVERSE_TELECINE: u32 = 4;

const OP_BRIGHTNESS: GUID = GUID::from_u128(0xd1c34fa9_232f_4a3a_8940_6701ac52e229);
const OP_CONTRAST: GUID = GUID::from_u128(0xd5d6a556_bec8_4922_baba_381586c7c0e6);
const OP_HUE: GUID = GUID::from_u128(0x22280dc5_a885_4740_a62a_7f6dd2c4d765);
const OP_SATURATION: GUID = GUID::from_u128(0x6f960748_88ec_4b10_a1b1_708ab7b358c2);
const OP_DYNAMIC_RANGE: GUID = GUID::from_u128(0x1eda2ad1_e659_42e6_9df6_6cdcbf6f872c);
const OP_EDGE: GUID = GUID::from_u128(0xecb50e18_b6dc_4b9d_b522_9f43f39ad8db);
const OP_NOISE: GUID = GUID::from_u128(0xb6aaafd1_38be_4b4f_b05c_dbdf24d688f2);
const OP_CADENCE: GUID = GUID::from_u128(0x761ddb5a_e3a1_40f1_93aa_3e79f30b1cc8);
const OP_SUPER_RESOLUTION: GUID = GUID::from_u128(0x4dff7be7_3cd4_4692_822f_93d69e0096e5);

/// The operations the color page's "With the NVIDIA settings" switch covers: the four sliders,
/// dynamic range and the three gamma channels.
const COLOR_OPS: [GUID; 8] = [
    OP_BRIGHTNESS,
    OP_CONTRAST,
    OP_HUE,
    OP_SATURATION,
    OP_DYNAMIC_RANGE,
    GUID::from_u128(0x20fbfb3f_d13b_4a26_9a4f_352e402e57dc),
    GUID::from_u128(0xba16cdaa_84a5_4b81_896e_fd218f50d3b5),
    GUID::from_u128(0xefedbefd_493d_4886_9d7c_e3898e929fbe),
];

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

/// Locks the values that only apply while the switch `vi` / `en` is on, as NVCP greys them out.
fn lock_unless(on: bool, items: &mut [SettingDescriptor], vi: &str, en: &str) {
    if on {
        return;
    }
    for d in items {
        d.lock_reason = Some(SettingLockReason {
            vi: format!("Bật \"{vi}\" để chỉnh"),
            en: format!("Turn on \"{en}\" to adjust"),
        });
    }
}

/// Current value of `key` in `op` as the broker holds it.
pub type Read<'a> = &'a dyn Fn(GUID, u32) -> Option<Vec<u8>>;

fn read_u32(read: Read, op: GUID, key: u32) -> Option<u32> {
    read(op, key).and_then(|v| Some(u32::from_le_bytes(v.get(..4)?.try_into().ok()?)))
}

/// The video settings the broker offers. A page whose operations do not answer (no panel on the
/// NVIDIA GPU, e.g. Optimus) is left out, as in NVCP.
pub fn list(read: Read) -> Vec<SettingDescriptor> {
    let mut out = Vec::new();
    let mode = |op| read_u32(read, op, KEY_MODE);
    let level = |op, default| read_u32(read, op, KEY_LEVEL).unwrap_or(default);

    if let Some(color_mode) = mode(OP_BRIGHTNESS) {
        let first = out.len() + 1;
        let note_vi = "Có tác dụng khi bật \"Dùng màu của NVIDIA\"";
        let note_en = "Applies while \"Use NVIDIA color\" is on";
        out.push(descriptor(
            ID_COLOR_NVIDIA,
            "Dùng màu của NVIDIA cho video",
            "Use NVIDIA color for video",
            "Tắt: theo trình phát video",
            "Off: follow the video player",
            SettingControl::Toggle,
            SettingValue::Bool(color_mode == MODE_NVIDIA),
            SettingValue::Bool(false),
        ));
        out.push(descriptor(
            ID_BRIGHTNESS, "Độ sáng", "Brightness", note_vi, note_en,
            slider(0.0, 100.0, "%"),
            SettingValue::Float(brightness_pct(level(OP_BRIGHTNESS, 0))),
            SettingValue::Float(50.0),
        ));
        out.push(descriptor(
            ID_CONTRAST, "Độ tương phản", "Contrast", note_vi, note_en,
            slider(0.0, 100.0, "%"),
            SettingValue::Float(contrast_pct(level(OP_CONTRAST, 100))),
            SettingValue::Float(50.0),
        ));
        out.push(descriptor(
            ID_HUE, "Tông màu", "Hue", note_vi, note_en,
            slider(0.0, 359.0, "°"),
            SettingValue::Float(hue_deg(level(OP_HUE, 0))),
            SettingValue::Float(179.0),
        ));
        out.push(descriptor(
            ID_SATURATION, "Độ bão hòa", "Saturation", note_vi, note_en,
            slider(0.0, 100.0, "%"),
            SettingValue::Float(saturation_pct(level(OP_SATURATION, 100))),
            SettingValue::Float(50.0),
        ));
        let limited = read(OP_DYNAMIC_RANGE, KEY_LIMITED_RANGE).and_then(|v| v.first().copied()).is_none_or(|b| b != 0);
        out.push(descriptor(
            ID_DYNAMIC_RANGE, "Dải động", "Dynamic range", note_vi, note_en,
            enum_of(&[(0, "Full (0-255)", "Full (0-255)"), (1, "Limited (16-235)", "Limited (16-235)")]),
            SettingValue::EnumId(u32::from(limited)),
            SettingValue::EnumId(1),
        ));
        let (vi, en) = ("Dùng màu của NVIDIA cho video", "Use NVIDIA color for video");
        lock_unless(color_mode == MODE_NVIDIA, &mut out[first..], vi, en);
    }

    for (op, toggle, id, vi, en) in [
        (OP_EDGE, ID_EDGE_NVIDIA, ID_EDGE, "Làm nét cạnh", "Edge enhancement"),
        (OP_NOISE, ID_NOISE_NVIDIA, ID_NOISE, "Giảm nhiễu", "Noise reduction"),
    ] {
        let Some(m) = mode(op) else { continue };
        let (toggle_vi, toggle_en) = (format!("{vi}: dùng mức của NVIDIA"), format!("{en}: use the NVIDIA setting"));
        out.push(descriptor(
            toggle,
            &toggle_vi,
            &toggle_en,
            "Tắt: theo trình phát video",
            "Off: follow the video player",
            SettingControl::Toggle,
            SettingValue::Bool(m == MODE_NVIDIA),
            SettingValue::Bool(false),
        ));
        out.push(descriptor(
            id,
            &format!("Mức {}", vi.to_lowercase()),
            &format!("{en} level"),
            "Có tác dụng khi dùng mức của NVIDIA",
            "Applies with the NVIDIA setting",
            slider(0.0, 100.0, "%"),
            SettingValue::Float(level(op, 0).min(100) as f32),
            SettingValue::Float(0.0),
        ));
        let last = out.len() - 1;
        lock_unless(m == MODE_NVIDIA, &mut out[last..], &toggle_vi, &toggle_en);
    }

    if let Some(cadence) = read_u32(read, OP_CADENCE, KEY_CADENCE) {
        out.push(descriptor(
            ID_INVERSE_TELECINE,
            "Khử xen kẽ: inverse telecine",
            "Deinterlacing: inverse telecine",
            "",
            "",
            SettingControl::Toggle,
            SettingValue::Bool(cadence == CADENCE_INVERSE_TELECINE),
            SettingValue::Bool(true),
        ));
    }

    if let Some(sr) = read_u32(read, OP_SUPER_RESOLUTION, KEY_SUPER_RESOLUTION) {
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
            SettingValue::EnumId(sr.min(5)),
            SettingValue::EnumId(0),
        ));
    }
    out
}

/// The broker entries one setting change writes, as NVCP writes them.
pub fn writes(setting_id: &str, value: &SettingValue) -> Option<Vec<Entry>> {
    let pct = || match value {
        SettingValue::Float(f) => Some(*f),
        SettingValue::Int(i) => Some(*i as f32),
        _ => None,
    };
    let on = || match value {
        SettingValue::Bool(b) => Some(*b),
        _ => None,
    };
    let mode = |b: bool| if b { MODE_NVIDIA } else { MODE_PLAYER };
    let level = |op, raw| Some(vec![Entry::u32(op, KEY_LEVEL, raw)]);

    match setting_id {
        ID_COLOR_NVIDIA => {
            let m = mode(on()?);
            Some(COLOR_OPS.iter().map(|&op| Entry::u32(op, KEY_MODE, m)).collect())
        }
        ID_BRIGHTNESS => level(OP_BRIGHTNESS, brightness_raw(pct()?)),
        ID_CONTRAST => level(OP_CONTRAST, contrast_raw(pct()?)),
        ID_HUE => level(OP_HUE, hue_raw(pct()?)),
        ID_SATURATION => level(OP_SATURATION, saturation_raw(pct()?)),
        ID_DYNAMIC_RANGE => {
            let SettingValue::EnumId(id @ 0..=1) = value else { return None };
            Some(vec![Entry::bool(OP_DYNAMIC_RANGE, KEY_LIMITED_RANGE, *id == 1)])
        }
        ID_EDGE_NVIDIA => Some(vec![Entry::u32(OP_EDGE, KEY_MODE, mode(on()?))]),
        ID_NOISE_NVIDIA => Some(vec![Entry::u32(OP_NOISE, KEY_MODE, mode(on()?))]),
        ID_EDGE => level(OP_EDGE, pct()?.clamp(0.0, 100.0).round() as u32),
        ID_NOISE => level(OP_NOISE, pct()?.clamp(0.0, 100.0).round() as u32),
        ID_INVERSE_TELECINE => {
            let cadence = if on()? { CADENCE_INVERSE_TELECINE } else { 0 };
            Some(vec![Entry::u32(OP_CADENCE, KEY_CADENCE, cadence)])
        }
        ID_SUPER_RESOLUTION => {
            let SettingValue::EnumId(level @ 0..=5) = value else { return None };
            Some(vec![Entry::u32(OP_SUPER_RESOLUTION, KEY_SUPER_RESOLUTION, *level)])
        }
        _ => None,
    }
}

/// The video list from a fresh broker connection on this thread; empty without the broker.
pub fn list_live() -> Vec<SettingDescriptor> {
    StateData::connect().map(|sd| list(&|op, key| sd.read(op, key, FLAG_CURRENT))).unwrap_or_default()
}

/// Applies one setting through the broker and returns the list as it then stands.
pub fn apply_live(setting_id: &str, value: &SettingValue) -> Result<Vec<SettingDescriptor>, BackendError> {
    let entries = writes(setting_id, value).ok_or_else(|| BackendError::Unsupported(setting_id.into()))?;
    let sd = StateData::connect().ok_or_else(|| BackendError::Unsupported(setting_id.into()))?;
    sd.write(&entries)
        .map_err(|e| BackendError::DriverError { code: e.code().0, message: format!("NVIDIA Video write: {e}") })?;
    Ok(list(&|op, key| sd.read(op, key, FLAG_CURRENT)))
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
        // Saturation 70% as NVCP sent it to the broker.
        assert_eq!(saturation_pct(135), 70.0);
    }

    type Store = BTreeMap<(u128, u32), Vec<u8>>;

    fn store(values: &[(GUID, u32, Vec<u8>)]) -> Store {
        values.iter().map(|(op, key, v)| ((op.to_u128(), *key), v.clone())).collect()
    }

    fn u(v: u32) -> Vec<u8> {
        v.to_le_bytes().to_vec()
    }

    fn listed(s: &Store) -> Vec<SettingDescriptor> {
        list(&|op, key| s.get(&(op.to_u128(), key)).cloned())
    }

    #[test]
    fn lists_only_the_pages_the_broker_answers() {
        let s = store(&[(OP_SUPER_RESOLUTION, KEY_SUPER_RESOLUTION, u(0))]);
        let list = listed(&s);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, ID_SUPER_RESOLUTION);
        assert!(listed(&Store::new()).is_empty());
    }

    #[test]
    fn reads_the_values_nvcp_wrote() {
        let s = store(&[
            (OP_BRIGHTNESS, KEY_MODE, u(MODE_NVIDIA)),
            (OP_BRIGHTNESS, KEY_LEVEL, u(20)),
            (OP_CONTRAST, KEY_LEVEL, u(88)),
            (OP_HUE, KEY_LEVEL, u(1)),
            (OP_SATURATION, KEY_LEVEL, u(135)),
            (OP_DYNAMIC_RANGE, KEY_LIMITED_RANGE, vec![0]),
            (OP_EDGE, KEY_MODE, u(MODE_NVIDIA)),
            (OP_EDGE, KEY_LEVEL, u(30)),
            (OP_NOISE, KEY_MODE, u(MODE_PLAYER)),
            (OP_NOISE, KEY_LEVEL, u(20)),
            (OP_CADENCE, KEY_CADENCE, u(0)),
            (OP_SUPER_RESOLUTION, KEY_SUPER_RESOLUTION, u(4)),
        ]);
        let list = listed(&s);
        let get = |id: &str| list.iter().find(|d| d.id == id).unwrap().value.clone();
        assert_eq!(get(ID_COLOR_NVIDIA), SettingValue::Bool(true));
        assert_eq!(get(ID_BRIGHTNESS), SettingValue::Float(60.0));
        assert_eq!(get(ID_CONTRAST), SettingValue::Float(40.0));
        assert_eq!(get(ID_HUE), SettingValue::Float(180.0));
        assert_eq!(get(ID_SATURATION), SettingValue::Float(70.0));
        assert_eq!(get(ID_DYNAMIC_RANGE), SettingValue::EnumId(0));
        assert_eq!(get(ID_EDGE_NVIDIA), SettingValue::Bool(true));
        assert_eq!(get(ID_EDGE), SettingValue::Float(30.0));
        assert_eq!(get(ID_NOISE_NVIDIA), SettingValue::Bool(false));
        assert_eq!(get(ID_NOISE), SettingValue::Float(20.0));
        assert_eq!(get(ID_INVERSE_TELECINE), SettingValue::Bool(false));
        assert_eq!(get(ID_SUPER_RESOLUTION), SettingValue::EnumId(4));

        let locked = |id: &str| list.iter().find(|d| d.id == id).unwrap().lock_reason.is_some();
        for id in [ID_COLOR_NVIDIA, ID_BRIGHTNESS, ID_DYNAMIC_RANGE, ID_EDGE_NVIDIA, ID_EDGE, ID_NOISE_NVIDIA] {
            assert!(!locked(id), "{id}");
        }
        assert!(locked(ID_NOISE));
    }

    /// The broker's own defaults (its "Restore Defaults" values) read as the defaults.
    #[test]
    fn broker_defaults_read_as_defaults() {
        let s = store(&[
            (OP_BRIGHTNESS, KEY_MODE, u(MODE_PLAYER)),
            (OP_BRIGHTNESS, KEY_LEVEL, u(0)),
            (OP_CONTRAST, KEY_LEVEL, u(100)),
            (OP_HUE, KEY_LEVEL, u(0)),
            (OP_SATURATION, KEY_LEVEL, u(100)),
            (OP_DYNAMIC_RANGE, KEY_LIMITED_RANGE, vec![1]),
            (OP_EDGE, KEY_MODE, u(MODE_PLAYER)),
            (OP_NOISE, KEY_MODE, u(MODE_PLAYER)),
            (OP_CADENCE, KEY_CADENCE, u(CADENCE_INVERSE_TELECINE)),
            (OP_SUPER_RESOLUTION, KEY_SUPER_RESOLUTION, u(0)),
        ]);
        let list = listed(&s);
        assert_eq!(list.len(), 12);
        // Everything a switch covers stays locked while the video player decides.
        let locked: Vec<&str> = list.iter().filter(|d| d.lock_reason.is_some()).map(|d| d.id.as_str()).collect();
        assert_eq!(locked, [ID_BRIGHTNESS, ID_CONTRAST, ID_HUE, ID_SATURATION, ID_DYNAMIC_RANGE, ID_EDGE, ID_NOISE]);
        for d in list {
            assert_eq!(d.value, d.default_value, "{}", d.id);
        }
    }

    /// The batches NVCP sent in the Frida trace.
    #[test]
    fn writes_like_nvcp() {
        let w = writes(ID_COLOR_NVIDIA, &SettingValue::Bool(true)).unwrap();
        assert_eq!(w.len(), 8);
        assert!(w.iter().all(|e| e.key == KEY_MODE && e.payload == u(MODE_NVIDIA)));

        let w = writes(ID_BRIGHTNESS, &SettingValue::Float(0.0)).unwrap();
        assert_eq!(w, vec![Entry::u32(OP_BRIGHTNESS, KEY_LEVEL, -100i32 as u32)]);
        assert_eq!(writes(ID_CONTRAST, &SettingValue::Float(40.0)).unwrap()[0].payload, u(88));
        assert_eq!(
            writes(ID_DYNAMIC_RANGE, &SettingValue::EnumId(1)).unwrap(),
            vec![Entry::bool(OP_DYNAMIC_RANGE, KEY_LIMITED_RANGE, true)]
        );
        assert_eq!(writes(ID_EDGE, &SettingValue::Float(30.0)).unwrap(), vec![Entry::u32(OP_EDGE, KEY_LEVEL, 30)]);
        assert_eq!(
            writes(ID_NOISE_NVIDIA, &SettingValue::Bool(false)).unwrap(),
            vec![Entry::u32(OP_NOISE, KEY_MODE, MODE_PLAYER)]
        );
        assert_eq!(writes(ID_INVERSE_TELECINE, &SettingValue::Bool(true)).unwrap()[0].payload, u(4));
        assert_eq!(writes(ID_SUPER_RESOLUTION, &SettingValue::EnumId(5)).unwrap()[0].payload, u(5));

        assert!(writes(ID_SUPER_RESOLUTION, &SettingValue::EnumId(6)).is_none());
        assert!(writes(ID_CONTRAST, &SettingValue::Bool(true)).is_none());
        assert!(writes("nv.video.unknown", &SettingValue::Bool(true)).is_none());
    }

    /// Reads this machine's live values through the broker; never writes.
    #[test]
    fn reads_live_broker() {
        let list = list_live();
        println!("{:#?}", list.iter().map(|d| (&d.id, &d.value)).collect::<Vec<_>>());
    }

    /// Moves the edge enhancement level by one and back on the live driver, unelevated:
    /// `cargo test -p puwvga-nvidia writes_live -- --ignored`.
    #[test]
    #[ignore]
    fn writes_live_round_trip() {
        let level = |list: &[SettingDescriptor]| list.iter().find(|d| d.id == ID_EDGE).map(|d| d.value.clone());
        let Some(SettingValue::Float(before)) = level(&list_live()) else { panic!("no edge level") };
        let moved = if before < 100.0 { before + 1.0 } else { before - 1.0 };
        let after = apply_live(ID_EDGE, &SettingValue::Float(moved)).expect("write");
        assert_eq!(level(&after), Some(SettingValue::Float(moved)));
        apply_live(ID_EDGE, &SettingValue::Float(before)).expect("restore");
        assert_eq!(level(&list_live()), Some(SettingValue::Float(before)));
    }
}
