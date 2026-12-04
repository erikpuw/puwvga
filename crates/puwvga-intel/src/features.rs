//! Intel 3D and video-processing features through IGCL `ctlGetSet3DFeature` and
//! `ctlGetSetVideoProcessingFeature`. Only the features the driver reports as supported are
//! listed, with the ranges and defaults the driver reports.

use crate::igcl_abi::{CtlDeviceAdapterHandle, CtlResult, CTL_RESULT_SUCCESS};
use puwvga_core::{BackendError, SettingControl, SettingDescriptor, SettingValue};
use std::ffi::c_void;

const FT_3D_ADAPTIVE_TESSELLATION: u32 = 6;
const FT_3D_SHARPENING_FILTER: u32 = 7;
const FT_VP_NOISE_REDUCTION: u32 = 1;
const FT_VP_SHARPNESS: u32 = 2;
const FT_VP_ADAPTIVE_CONTRAST_ENHANCEMENT: u32 = 3;
const FT_VP_STANDARD_COLOR_CORRECTION: u32 = 5;
const FT_VP_SKIN_TONE_ENHANCEMENT: u32 = 7;
const VALUE_TYPE_CUSTOM: u32 = 5;

/// `ctl_3d_feature_caps_t` / `ctl_video_processing_feature_caps_t`
#[repr(C)]
struct CtlFeatureCaps {
    size: u32,
    version: u8,
    num_supported: u32,
    details: *mut u8,
}

/// `ctl_3d_feature_getset_t` (56 bytes); the video variant appends 16 reserved DWORDs (120).
/// `value` is `ctl_property_t`: byte 0 holds `Enable`, DWORD 1 the integer value.
#[repr(C)]
struct CtlFeatureGetSet {
    size: u32,
    version: u8,
    feature: u32,
    app_name: *mut i8,
    app_name_len: i8,
    set: bool,
    value_type: u32,
    value: [u32; 2],
    custom_size: i32,
    custom: *mut c_void,
    reserved: [u32; 16],
}

/// `ctl_video_processing_noise_reduction_t` / `..._adaptive_contrast_enhancement_t` (84 bytes)
#[repr(C)]
#[derive(Clone, Copy)]
struct CtlVpLevelCustom {
    size: u32,
    version: u8,
    level: [u32; 2],
    flag: bool,
    reserved: [u32; 16],
}

/// `ctl_video_processing_standard_color_correction_t` (88 bytes)
#[repr(C)]
#[derive(Clone, Copy)]
struct CtlVpColorCustom {
    size: u32,
    version: u8,
    enable: bool,
    values: [f32; 4],
    reserved: [u32; 16],
}

pub type FnCtlGetCaps = unsafe extern "C" fn(CtlDeviceAdapterHandle, *mut c_void) -> CtlResult;
pub type FnCtlGetSetFeature = unsafe extern "C" fn(CtlDeviceAdapterHandle, *mut c_void) -> CtlResult;

pub struct IgclFeatureFns {
    pub caps_3d: FnCtlGetCaps,
    pub getset_3d: FnCtlGetSetFeature,
    pub caps_video: FnCtlGetCaps,
    pub getset_video: FnCtlGetSetFeature,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub default: f32,
}

/// One feature's state: `levels` holds the level (or the four color values).
#[derive(Clone, Debug, PartialEq)]
struct State {
    enable: bool,
    levels: Vec<f32>,
    flag: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Enable,
    Level(usize),
    Flag,
}

struct Spec {
    id: &'static str,
    video: bool,
    feature: u32,
    part: Part,
    label_vi: &'static str,
    label_en: &'static str,
}

const SPECS: &[Spec] = &[
    Spec { id: "intel.tessellation", video: false, feature: FT_3D_ADAPTIVE_TESSELLATION, part: Part::Enable, label_vi: "Adaptive Tessellation", label_en: "Adaptive Tessellation" },
    Spec { id: "intel.tessellation_level", video: false, feature: FT_3D_ADAPTIVE_TESSELLATION, part: Part::Level(0), label_vi: "Adaptive Tessellation - Mức", label_en: "Adaptive Tessellation - Level" },
    Spec { id: "intel.sharpening", video: false, feature: FT_3D_SHARPENING_FILTER, part: Part::Enable, label_vi: "Sharpening Filter", label_en: "Sharpening Filter" },
    Spec { id: "intel.sharpening_level", video: false, feature: FT_3D_SHARPENING_FILTER, part: Part::Level(0), label_vi: "Sharpening Filter - Độ nét", label_en: "Sharpening Filter - Sharpness" },
    Spec { id: "intel.video_sharpness", video: true, feature: FT_VP_SHARPNESS, part: Part::Enable, label_vi: "Sharpness", label_en: "Sharpness" },
    Spec { id: "intel.video_sharpness_level", video: true, feature: FT_VP_SHARPNESS, part: Part::Level(0), label_vi: "Sharpness - Mức", label_en: "Sharpness - Level" },
    Spec { id: "intel.video_denoise", video: true, feature: FT_VP_NOISE_REDUCTION, part: Part::Enable, label_vi: "Noise Reduction", label_en: "Noise Reduction" },
    Spec { id: "intel.video_denoise_level", video: true, feature: FT_VP_NOISE_REDUCTION, part: Part::Level(0), label_vi: "Noise Reduction - Mức", label_en: "Noise Reduction - Level" },
    Spec { id: "intel.video_denoise_auto", video: true, feature: FT_VP_NOISE_REDUCTION, part: Part::Flag, label_vi: "Noise Reduction - Tự phát hiện", label_en: "Noise Reduction - Auto Detect" },
    Spec { id: "intel.video_ace", video: true, feature: FT_VP_ADAPTIVE_CONTRAST_ENHANCEMENT, part: Part::Enable, label_vi: "Adaptive Contrast Enhancement", label_en: "Adaptive Contrast Enhancement" },
    Spec { id: "intel.video_ace_level", video: true, feature: FT_VP_ADAPTIVE_CONTRAST_ENHANCEMENT, part: Part::Level(0), label_vi: "Adaptive Contrast Enhancement - Mức", label_en: "Adaptive Contrast Enhancement - Level" },
    Spec { id: "intel.video_skin_tone", video: true, feature: FT_VP_SKIN_TONE_ENHANCEMENT, part: Part::Enable, label_vi: "Skin Tone Enhancement", label_en: "Skin Tone Enhancement" },
    Spec { id: "intel.video_skin_tone_level", video: true, feature: FT_VP_SKIN_TONE_ENHANCEMENT, part: Part::Level(0), label_vi: "Skin Tone Enhancement - Mức", label_en: "Skin Tone Enhancement - Level" },
    Spec { id: "intel.video_color", video: true, feature: FT_VP_STANDARD_COLOR_CORRECTION, part: Part::Enable, label_vi: "Color Correction", label_en: "Color Correction" },
    Spec { id: "intel.video_brightness", video: true, feature: FT_VP_STANDARD_COLOR_CORRECTION, part: Part::Level(0), label_vi: "Color Correction - Độ sáng", label_en: "Color Correction - Brightness" },
    Spec { id: "intel.video_contrast", video: true, feature: FT_VP_STANDARD_COLOR_CORRECTION, part: Part::Level(1), label_vi: "Color Correction - Tương phản", label_en: "Color Correction - Contrast" },
    Spec { id: "intel.video_hue", video: true, feature: FT_VP_STANDARD_COLOR_CORRECTION, part: Part::Level(2), label_vi: "Color Correction - Hue", label_en: "Color Correction - Hue" },
    Spec { id: "intel.video_saturation", video: true, feature: FT_VP_STANDARD_COLOR_CORRECTION, part: Part::Level(3), label_vi: "Color Correction - Bão hòa", label_en: "Color Correction - Saturation" },
];

/// How a feature's value travels: a plain `ctl_property_t`, or one of the custom structs.
#[derive(Clone, Copy, PartialEq)]
enum Layout {
    Plain(u32),
    LevelCustom,
    ColorCustom,
}

fn layout(video: bool, feature: u32, value_type: u32) -> Option<Layout> {
    match (video, feature) {
        (false, FT_3D_ADAPTIVE_TESSELLATION | FT_3D_SHARPENING_FILTER)
        | (true, FT_VP_SHARPNESS | FT_VP_SKIN_TONE_ENHANCEMENT) => Some(Layout::Plain(value_type)),
        (true, FT_VP_NOISE_REDUCTION | FT_VP_ADAPTIVE_CONTRAST_ENHANCEMENT) if value_type == VALUE_TYPE_CUSTOM => {
            Some(Layout::LevelCustom)
        }
        (true, FT_VP_STANDARD_COLOR_CORRECTION) if value_type == VALUE_TYPE_CUSTOM => Some(Layout::ColorCustom),
        _ => None,
    }
}

/// A supported feature as the driver reports it.
struct Feature {
    video: bool,
    feature: u32,
    layout: Layout,
    default_enable: bool,
    default_flag: bool,
    ranges: Vec<Range>,
}

fn word(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(buf[off..off + 4].try_into().unwrap())
}

/// Range info laid out as {DefaultEnable, min, max, step, default}, integer or float.
fn range_at(buf: &[u8], off: usize, float: bool) -> (bool, Range) {
    let v = |i: usize| {
        let w = word(buf, off + 4 + 4 * i);
        if float { f32::from_bits(w) } else { w as i32 as f32 }
    };
    (buf[off] != 0, Range { min: v(0), max: v(1), step: v(2), default: v(3) })
}

fn check(st: CtlResult, what: &str) -> Result<(), BackendError> {
    if st == CTL_RESULT_SUCCESS {
        Ok(())
    } else {
        Err(BackendError::DriverError { code: st as i32, message: format!("Intel IGCL {what} failed") })
    }
}

fn read_caps(fns: &IgclFeatureFns, dev: CtlDeviceAdapterHandle, video: bool) -> Vec<Feature> {
    let (get, stride, head) = if video { (fns.caps_video, 120usize, 8usize) } else { (fns.caps_3d, 72, 0) };
    let mut caps = CtlFeatureCaps {
        size: std::mem::size_of::<CtlFeatureCaps>() as u32,
        version: 0,
        num_supported: 0,
        details: std::ptr::null_mut(),
    };
    if unsafe { get(dev, (&mut caps as *mut CtlFeatureCaps).cast()) } != CTL_RESULT_SUCCESS || caps.num_supported == 0 {
        return Vec::new();
    }
    let n = caps.num_supported as usize;
    let mut buf = vec![0u8; stride * n];
    if video {
        for k in 0..n {
            buf[k * stride..k * stride + 4].copy_from_slice(&(stride as u32).to_le_bytes());
        }
    }
    caps.details = buf.as_mut_ptr();
    if unsafe { get(dev, (&mut caps as *mut CtlFeatureCaps).cast()) } != CTL_RESULT_SUCCESS {
        return Vec::new();
    }
    // Custom features describe their ranges in a second buffer the caller provides.
    let mut custom: Vec<Vec<u8>> = vec![Vec::new(); n];
    if video {
        for (k, slot) in custom.iter_mut().enumerate() {
            let size = word(&buf, k * stride + head + 32) as i32;
            if size > 0 {
                *slot = vec![0u8; size as usize];
                slot[..4].copy_from_slice(&(size as u32).to_le_bytes());
                let ptr = slot.as_mut_ptr() as u64;
                buf[k * stride + head + 40..k * stride + head + 48].copy_from_slice(&ptr.to_le_bytes());
            }
        }
        if unsafe { get(dev, (&mut caps as *mut CtlFeatureCaps).cast()) } != CTL_RESULT_SUCCESS {
            return Vec::new();
        }
    }
    (0..n)
        .filter_map(|k| {
            let base = k * stride + head;
            let (feature, value_type) = (word(&buf, base), word(&buf, base + 4));
            let layout = layout(video, feature, value_type)?;
            let info = &buf[base + 8..];
            let float = value_type == 1;
            let (default_enable, default_flag, ranges) = match layout {
                Layout::Plain(_) => {
                    let (de, r) = range_at(info, 0, float);
                    (de, false, vec![r])
                }
                Layout::LevelCustom => {
                    let c = &custom[k];
                    if c.len() < 32 {
                        return None;
                    }
                    let (de, r) = range_at(c, 8, false);
                    (de, c[28] != 0, vec![r])
                }
                Layout::ColorCustom => {
                    let c = &custom[k];
                    if c.len() < 8 + 4 * 20 {
                        return None;
                    }
                    let ranges = (0..4).map(|i| range_at(c, 8 + 20 * i, true).1).collect();
                    (false, false, ranges)
                }
            };
            Some(Feature { video, feature, layout, default_enable, default_flag, ranges })
        })
        .collect()
}

fn getset(
    fns: &IgclFeatureFns,
    dev: CtlDeviceAdapterHandle,
    f: &Feature,
    set: Option<&State>,
) -> Result<State, BackendError> {
    let mut gs = CtlFeatureGetSet {
        size: if f.video { 120 } else { 56 },
        version: 0,
        feature: f.feature,
        app_name: std::ptr::null_mut(),
        app_name_len: 0,
        set: false,
        value_type: match f.layout {
            Layout::Plain(vt) => vt,
            _ => VALUE_TYPE_CUSTOM,
        },
        value: [0; 2],
        custom_size: 0,
        custom: std::ptr::null_mut(),
        reserved: [0; 16],
    };
    let call = if f.video { fns.getset_video } else { fns.getset_3d };
    let mut level = CtlVpLevelCustom { size: 84, version: 0, level: [0; 2], flag: false, reserved: [0; 16] };
    let mut color = CtlVpColorCustom { size: 88, version: 0, enable: false, values: [0.0; 4], reserved: [0; 16] };
    match f.layout {
        Layout::Plain(_) => {}
        Layout::LevelCustom => {
            gs.custom_size = 84;
            gs.custom = (&mut level as *mut CtlVpLevelCustom).cast();
        }
        Layout::ColorCustom => {
            gs.custom_size = 88;
            gs.custom = (&mut color as *mut CtlVpColorCustom).cast();
        }
    }
    if let Some(s) = set {
        gs.set = true;
        let lvl = s.levels.first().copied().unwrap_or(0.0).round() as i32 as u32;
        match f.layout {
            Layout::Plain(_) => gs.value = [u32::from(s.enable), lvl],
            Layout::LevelCustom => {
                level.level = [u32::from(s.enable), lvl];
                level.flag = s.flag;
            }
            Layout::ColorCustom => {
                color.enable = s.enable;
                for (dst, src) in color.values.iter_mut().zip(&s.levels) {
                    *dst = *src;
                }
            }
        }
    }
    check(unsafe { call(dev, (&mut gs as *mut CtlFeatureGetSet).cast()) }, "feature get/set")?;
    Ok(match f.layout {
        Layout::Plain(_) => State {
            enable: gs.value[0] & 0xFF != 0,
            levels: vec![gs.value[1] as i32 as f32],
            flag: false,
        },
        Layout::LevelCustom => State {
            enable: level.level[0] & 0xFF != 0,
            levels: vec![level.level[1] as f32],
            flag: level.flag,
        },
        Layout::ColorCustom => State { enable: color.enable, levels: color.values.to_vec(), flag: false },
    })
}

/// Turning a feature on with a level of 0 would leave it doing nothing (or, for color
/// correction, a black picture): fill such levels with the driver's defaults.
fn fill_defaults(state: &mut State, ranges: &[Range]) {
    for (v, r) in state.levels.iter_mut().zip(ranges) {
        if *v == 0.0 && r.default != 0.0 {
            *v = r.default;
        }
    }
}

fn find(features: &[Feature], spec: &Spec) -> Option<usize> {
    features.iter().position(|f| f.video == spec.video && f.feature == spec.feature)
}

/// Descriptors with live values for every supported feature of one kind (3D or video).
pub fn list(fns: &IgclFeatureFns, dev: CtlDeviceAdapterHandle, video: bool) -> Vec<SettingDescriptor> {
    let features = read_caps(fns, dev, video);
    let section = if video {
        "Intel Video Processing (IGCL · ctlGetSetVideoProcessingFeature)"
    } else {
        "Intel 3D Features (IGCL · ctlGetSet3DFeature)"
    };
    let states: Vec<Option<State>> = features.iter().map(|f| getset(fns, dev, f, None).ok()).collect();
    SPECS
        .iter()
        .filter(|s| s.video == video)
        .filter_map(|spec| {
            let i = find(&features, spec)?;
            let (f, state) = (&features[i], states[i].as_ref()?);
            let (control, value, default) = match spec.part {
                Part::Enable => (SettingControl::Toggle, SettingValue::Bool(state.enable), SettingValue::Bool(f.default_enable)),
                Part::Flag => (SettingControl::Toggle, SettingValue::Bool(state.flag), SettingValue::Bool(f.default_flag)),
                Part::Level(n) => {
                    let r = *f.ranges.get(n)?;
                    (
                        SettingControl::Slider { min: r.min, max: r.max, step: r.step, unit: String::new() },
                        SettingValue::Float(*state.levels.get(n)?),
                        SettingValue::Float(r.default),
                    )
                }
            };
            Some(SettingDescriptor {
                id: spec.id.into(),
                section: section.into(),
                is_legacy: false,
                label_vi: spec.label_vi.into(),
                label_en: spec.label_en.into(),
                desc_vi: String::new(),
                desc_en: String::new(),
                control,
                value,
                default_value: default,
                supported: true,
                lock_reason: None,
            })
        })
        .collect()
}

/// Reads the feature, changes the one part the setting controls, and writes it back.
pub fn apply(
    fns: &IgclFeatureFns,
    dev: CtlDeviceAdapterHandle,
    setting_id: &str,
    value: &SettingValue,
) -> Result<(), BackendError> {
    let spec = SPECS
        .iter()
        .find(|s| s.id == setting_id)
        .ok_or_else(|| BackendError::Unsupported(setting_id.into()))?;
    let features = read_caps(fns, dev, spec.video);
    let f = find(&features, spec)
        .map(|i| &features[i])
        .ok_or_else(|| BackendError::Unsupported(setting_id.into()))?;
    let mut state = getset(fns, dev, f, None)?;
    let before = state.clone();
    match (spec.part, value) {
        (Part::Enable, SettingValue::Bool(on)) => {
            state.enable = *on;
            if *on {
                fill_defaults(&mut state, &f.ranges);
            }
        }
        (Part::Flag, SettingValue::Bool(on)) => state.flag = *on,
        (Part::Level(n), SettingValue::Float(v)) if n < state.levels.len() => state.levels[n] = *v,
        _ => return Err(BackendError::InvalidArgument(setting_id.into())),
    }
    // The video engine drops levels and flags of a disabled feature, so adjusting one turns
    // the feature on, as the slider in Intel Graphics Software only works while it is on.
    // Writing back what a disabled feature already reports must not switch it on (presets
    // replay every part, levels included).
    if state == before {
        return Ok(());
    }
    if spec.video && spec.part != Part::Enable && !state.enable {
        state.enable = true;
        fill_defaults(&mut state, &f.ranges);
        if let (Part::Level(n), SettingValue::Float(v)) = (spec.part, value) {
            state.levels[n] = *v;
        }
    }
    getset(fns, dev, f, Some(&state)).map(|_| ())
}

/// Puts every supported 3D feature back to the driver's default enable state and level.
pub fn restore_3d_defaults(fns: &IgclFeatureFns, dev: CtlDeviceAdapterHandle) -> Result<(), BackendError> {
    for f in read_caps(fns, dev, false) {
        let state = State {
            enable: f.default_enable,
            levels: f.ranges.iter().map(|r| r.default).collect(),
            flag: f.default_flag,
        };
        getset(fns, dev, &f, Some(&state))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn struct_sizes_match_igcl_header() {
        assert_eq!(std::mem::size_of::<CtlFeatureGetSet>(), 120);
        assert_eq!(std::mem::offset_of!(CtlFeatureGetSet, value), 32);
        assert_eq!(std::mem::offset_of!(CtlFeatureGetSet, custom), 48);
        assert_eq!(std::mem::size_of::<CtlVpLevelCustom>(), 84);
        assert_eq!(std::mem::offset_of!(CtlVpLevelCustom, flag), 16);
        assert_eq!(std::mem::size_of::<CtlVpColorCustom>(), 88);
        assert_eq!(std::mem::offset_of!(CtlVpColorCustom, values), 8);
        assert_eq!(std::mem::size_of::<CtlFeatureCaps>(), 24);
    }

    #[test]
    fn enabling_fills_zero_levels_with_defaults() {
        let ranges = [
            Range { min: -100.0, max: 100.0, step: 1.0, default: 0.0 },
            Range { min: 0.0, max: 10.0, step: 0.1, default: 1.0 },
        ];
        let mut s = State { enable: true, levels: vec![0.0, 0.0], flag: false };
        fill_defaults(&mut s, &ranges);
        assert_eq!(s.levels, vec![0.0, 1.0]);
    }
}
