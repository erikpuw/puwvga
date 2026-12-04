use crate::features::{self, IgclFeatureFns};
use crate::igcl_abi::*;
use libloading::Library;
use puwvga_core::{
    BackendError, ColorSettings, DisplayModeSettings, DisplayOutputInfo, GpuAdapterInfo, GpuBackend, GpuCapabilities,
    GpuId, GpuRole, ScalingMode, SettingDescriptor, SettingScope, SettingValue, SpanningConfig,
    SpanningLayout, Vendor,
};
use std::collections::BTreeMap;
use std::sync::Mutex;

struct IntelRuntime {
    _lib: Library,
    api_handle: CtlApiHandle,
    fn_close: FnCtlClose,
    fn_get_device_props: FnCtlGetDeviceProperties,
    fn_enum_displays: FnCtlEnumerateDisplayOutputs,
    fn_get_display_props: Option<FnCtlGetDisplayProperties>,
    fn_get_lace: Option<FnCtlGetLaceConfig>,
    fn_set_lace: Option<FnCtlSetLaceConfig>,
    fn_pixtx_get: Option<FnCtlPixelTransformationGetConfig>,
    fn_pixtx_set: Option<FnCtlPixelTransformationSetConfig>,
    fn_scaling_get: Option<FnCtlScalingSettings>,
    fn_scaling_set: Option<FnCtlScalingSettings>,
    fn_retro_scaling: Option<FnCtlRetroScaling>,
    fn_sharpness_caps: Option<FnCtlSharpnessCaps>,
    fn_sharpness_get: Option<FnCtlSharpnessSettings>,
    fn_sharpness_set: Option<FnCtlSharpnessSettings>,
    features: Option<IgclFeatureFns>,
    device_handles: Vec<CtlDeviceAdapterHandle>,
}

// Safety: IGCL handles are accessed exclusively behind a Mutex.
unsafe impl Send for IntelRuntime {}
unsafe impl Sync for IntelRuntime {}

impl Drop for IntelRuntime {
    fn drop(&mut self) {
        if !self.api_handle.is_null() {
            unsafe {
                let _ = (self.fn_close)(self.api_handle);
            }
            self.api_handle = std::ptr::null_mut();
        }
    }
}

pub struct IntelBackend {
    runtime: Mutex<IntelRuntime>,
    color_cache: Mutex<BTreeMap<String, ColorSettings>>,
    spanning_cache: Mutex<SpanningConfig>,
}

impl IntelBackend {
    /// Dynamically loads `ControlLib.dll` (Intel IGCL). Returns `DllNotFound` on non-Intel systems.
    pub fn try_load() -> Result<Self, BackendError> {
        let lib = unsafe { Library::new("ControlLib.dll") }
            .map_err(|_| BackendError::DllNotFound("ControlLib.dll"))?;

        let (
            fn_init,
            fn_close,
            fn_enum_devices,
            fn_get_device_props,
            fn_enum_displays,
            fn_get_display_props,
            fn_get_lace,
            fn_set_lace,
            fn_pixtx_get,
            fn_pixtx_set,
        ) = unsafe {
            let init: FnCtlInit = *lib
                .get(b"ctlInit\0")
                .map_err(|_| BackendError::DllNotFound("ControlLib.dll (ctlInit)"))?;
            let close: FnCtlClose = *lib
                .get(b"ctlClose\0")
                .map_err(|_| BackendError::DllNotFound("ControlLib.dll (ctlClose)"))?;
            let enum_dev: FnCtlEnumerateDevices = *lib
                .get(b"ctlEnumerateDevices\0")
                .map_err(|_| BackendError::DllNotFound("ControlLib.dll (ctlEnumerateDevices)"))?;
            let dev_props: FnCtlGetDeviceProperties = *lib
                .get(b"ctlGetDeviceProperties\0")
                .map_err(|_| BackendError::DllNotFound("ControlLib.dll (ctlGetDeviceProperties)"))?;
            let enum_disp: FnCtlEnumerateDisplayOutputs = *lib
                .get(b"ctlEnumerateDisplayOutputs\0")
                .map_err(|_| {
                    BackendError::DllNotFound("ControlLib.dll (ctlEnumerateDisplayOutputs)")
                })?;
            let display_props = lib
                .get::<FnCtlGetDisplayProperties>(b"ctlGetDisplayProperties\0")
                .ok()
                .map(|s| *s);
            let get_lace = lib
                .get::<FnCtlGetLaceConfig>(b"ctlGetLACEConfig\0")
                .ok()
                .map(|s| *s);
            let set_lace = lib
                .get::<FnCtlSetLaceConfig>(b"ctlSetLACEConfig\0")
                .ok()
                .map(|s| *s);
            let pixtx_get = lib
                .get::<FnCtlPixelTransformationGetConfig>(b"ctlPixelTransformationGetConfig\0")
                .ok()
                .map(|s| *s);
            let pixtx_set = lib
                .get::<FnCtlPixelTransformationSetConfig>(b"ctlPixelTransformationSetConfig\0")
                .ok()
                .map(|s| *s);
            (
                init,
                close,
                enum_dev,
                dev_props,
                enum_disp,
                display_props,
                get_lace,
                set_lace,
                pixtx_get,
                pixtx_set,
            )
        };

        let (
            fn_scaling_get,
            fn_scaling_set,
            fn_retro_scaling,
            fn_sharpness_caps,
            fn_sharpness_get,
            fn_sharpness_set,
        ) = unsafe {
            (
                lib.get::<FnCtlScalingSettings>(b"ctlGetCurrentScaling\0").ok().map(|s| *s),
                lib.get::<FnCtlScalingSettings>(b"ctlSetCurrentScaling\0").ok().map(|s| *s),
                lib.get::<FnCtlRetroScaling>(b"ctlGetSetRetroScaling\0").ok().map(|s| *s),
                lib.get::<FnCtlSharpnessCaps>(b"ctlGetSharpnessCaps\0").ok().map(|s| *s),
                lib.get::<FnCtlSharpnessSettings>(b"ctlGetCurrentSharpness\0").ok().map(|s| *s),
                lib.get::<FnCtlSharpnessSettings>(b"ctlSetCurrentSharpness\0").ok().map(|s| *s),
            )
        };

        let features = unsafe {
            (|| {
                Some(IgclFeatureFns {
                    caps_3d: *lib.get(b"ctlGetSupported3DCapabilities\0").ok()?,
                    getset_3d: *lib.get(b"ctlGetSet3DFeature\0").ok()?,
                    caps_video: *lib.get(b"ctlGetSupportedVideoProcessingCapabilities\0").ok()?,
                    getset_video: *lib.get(b"ctlGetSetVideoProcessingFeature\0").ok()?,
                })
            })()
        };

        let mut init_args = CtlInitArgs::default();
        let mut api_handle: CtlApiHandle = std::ptr::null_mut();
        let status = unsafe { fn_init(&mut init_args, &mut api_handle) };
        if status != CTL_RESULT_SUCCESS || api_handle.is_null() {
            return Err(BackendError::DriverError {
                code: status as i32,
                message: "Intel IGCL ctlInit failed".into(),
            });
        }

        let mut count = 0u32;
        let _ = unsafe { fn_enum_devices(api_handle, &mut count, std::ptr::null_mut()) };
        let mut handles = vec![std::ptr::null_mut(); count as usize];
        if count > 0 {
            let _ = unsafe { fn_enum_devices(api_handle, &mut count, handles.as_mut_ptr()) };
            handles.truncate(count as usize);
        }

        Ok(Self {
            runtime: Mutex::new(IntelRuntime {
                _lib: lib,
                api_handle,
                fn_close,
                fn_get_device_props,
                fn_enum_displays,
                fn_get_display_props,
                fn_get_lace,
                fn_set_lace,
                fn_pixtx_get,
                fn_pixtx_set,
                fn_scaling_get,
                fn_scaling_set,
                fn_retro_scaling,
                fn_sharpness_caps,
                fn_sharpness_get,
                fn_sharpness_set,
                features,
                device_handles: handles,
            }),
            color_cache: Mutex::new(BTreeMap::new()),
            spanning_cache: Mutex::new(SpanningConfig {
                enabled: false,
                layout: SpanningLayout::Horizontal1x2,
                display_ids: Vec::new(),
                bezel: Default::default(),
            }),
        })
    }

    fn current_lace(rt: &IntelRuntime, disp: CtlDisplayOutputHandle) -> Option<CtlLaceConfig> {
        let get = rt.fn_get_lace?;
        let mut lace = CtlLaceConfig { op_type_get: CTL_GET_OPERATION_FLAG_CURRENT, ..Default::default() };
        (unsafe { get(disp, &mut lace) } == CTL_RESULT_SUCCESS).then_some(lace)
    }

    /// The pipeline's `3X3_MATRIX` block, which Intel's color sample uses for hue/saturation
    /// (the `3X3_MATRIX_AND_OFFSETS` block is the linear-space CSC between DeGamma and Gamma).
    fn hue_sat_block(rt: &IntelRuntime, disp: CtlDisplayOutputHandle) -> Option<CtlPixtxBlockConfig> {
        let get = rt.fn_pixtx_get?;
        let mut caps = CtlPixtxPipeGetConfig {
            oper_type: CTL_PIXTX_CONFIG_QUERY_TYPE_CAPABILITY,
            ..Default::default()
        };
        if unsafe { get(disp, &mut caps) } != CTL_RESULT_SUCCESS || !(1..=32).contains(&caps.num_blocks) {
            return None;
        }
        let mut blocks = vec![CtlPixtxBlockConfig::default(); caps.num_blocks as usize];
        caps.p_block_configs = blocks.as_mut_ptr();
        if unsafe { get(disp, &mut caps) } != CTL_RESULT_SUCCESS {
            return None;
        }
        blocks
            .into_iter()
            .find(|b| b.block_type == CTL_PIXTX_BLOCK_TYPE_3X3_MATRIX)
            .map(|b| CtlPixtxBlockConfig { size: std::mem::size_of::<CtlPixtxBlockConfig>() as u32, ..b })
    }

    /// Finds the IGCL device and output whose Windows encoder id equals the CCD target id.
    fn display_target(
        rt: &IntelRuntime,
        target_id: u32,
    ) -> Option<(CtlDeviceAdapterHandle, CtlDisplayOutputHandle)> {
        let get_props = rt.fn_get_display_props?;
        rt.device_handles.iter().find_map(|&dev| {
            let mut count = 0u32;
            let _ = unsafe { (rt.fn_enum_displays)(dev, &mut count, std::ptr::null_mut()) };
            let mut displays = vec![std::ptr::null_mut(); count as usize];
            if count == 0
                || unsafe { (rt.fn_enum_displays)(dev, &mut count, displays.as_mut_ptr()) }
                    != CTL_RESULT_SUCCESS
            {
                return None;
            }
            displays.truncate(count as usize);
            displays
                .into_iter()
                .find(|&disp| {
                    let mut props = CtlDisplayProperties::default();
                    (unsafe { get_props(disp, &mut props) }) == CTL_RESULT_SUCCESS
                        && props.os_display_encoder_id as u32 == target_id
                })
                .map(|disp| (dev, disp))
        })
    }
}

impl GpuBackend for IntelBackend {
    fn vendor(&self) -> Vendor {
        Vendor::Intel
    }

    fn enumerate_adapters(&self) -> Result<Vec<GpuAdapterInfo>, BackendError> {
        let rt = self.runtime.lock().unwrap();
        let mut out = Vec::new();
        for (idx, &handle) in rt.device_handles.iter().enumerate() {
            let mut props = CtlDeviceAdapterProperties::default();
            let res = unsafe { (rt.fn_get_device_props)(handle, &mut props) };
            if res != CTL_RESULT_SUCCESS {
                continue;
            }
            let nul = props
                .name
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(props.name.len());
            let name = String::from_utf8_lossy(&props.name[..nul]).trim().to_string();
            let is_integrated = (props.graphics_adapter_properties & 0x1) != 0;

            out.push(GpuAdapterInfo {
                id: GpuId(format!("intel:{idx}")),
                vendor: Vendor::Intel,
                name: if name.is_empty() {
                    "Intel Graphics".into()
                } else {
                    name
                },
                role: if is_integrated {
                    GpuRole::Integrated
                } else {
                    GpuRole::Discrete
                },
                driver_version: format_igcl_driver_version(props.driver_version),
                driver_api: "ControlLib.dll (IGCL)".into(),
                dedicated_vram_mb: 0,
                pci_vendor_id: props.pci_vendor_id,
                pci_device_id: props.pci_device_id,
                luid_low: 0,
                luid_high: 0,
                capabilities: GpuCapabilities {
                    color: true,
                    wire_format: true,
                    scaling: true,
                    sharpness: true,
                    lace: rt.fn_get_lace.is_some(),
                    vrr: true,
                    mux: false,
                    spanning: true,
                    per_app_3d: false,
                    video_processing: true,
                },
            });
        }
        Ok(out)
    }

    fn get_color(
        &self,
        _adapter: &GpuId,
        display: &DisplayOutputInfo,
    ) -> Result<ColorSettings, BackendError> {
        let mut color = self
            .color_cache
            .lock()
            .unwrap()
            .get(&display.id)
            .cloned()
            .unwrap_or_else(|| ColorSettings {
                lace_enabled: Some(true),
                ..ColorSettings::default()
            });

        let rt = self.runtime.lock().unwrap();
        if let Some(disp) = Self::display_target(&rt, display.target_id).map(|(_, d)| d) {
            if let Some(lace) = Self::current_lace(&rt, disp) {
                color.lace_enabled = Some(lace.enabled);
            }
        }
        Ok(color)
    }

    fn set_color(
        &self,
        _adapter: &GpuId,
        display: &DisplayOutputInfo,
        settings: &ColorSettings,
    ) -> Result<(), BackendError> {
        let rt = self.runtime.lock().unwrap();
        if let Some(disp) = Self::display_target(&rt, display.target_id).map(|(_, d)| d) {
            let check = |st: CtlResult, call: &str| {
                if st == CTL_RESULT_SUCCESS {
                    Ok(())
                } else {
                    Err(BackendError::DriverError { code: st as i32, message: format!("{call} failed") })
                }
            };
            if let (Some(set_lace), Some(enabled)) = (rt.fn_set_lace, settings.lace_enabled) {
                let current = Self::current_lace(&rt, disp);
                if current.map(|l| l.enabled) != Some(enabled) {
                    let mut lace = CtlLaceConfig {
                        enabled,
                        op_type_set: CTL_SET_OPERATION_CUSTOM,
                        trigger: CTL_LACE_TRIGGER_FLAG_FIXED_AGGRESSIVENESS,
                        aggressiveness_percent: current
                            .map(|l| l.aggressiveness_percent)
                            .filter(|&a| a > 0)
                            .unwrap_or(50),
                        ..Default::default()
                    };
                    check(unsafe { set_lace(disp, &mut lace) }, "ctlSetLACEConfig")?;
                }
            }
            if let (Some(set), Some(mut block)) = (rt.fn_pixtx_set, Self::hue_sat_block(&rt, disp)) {
                block.matrix_config.matrix =
                    build_csc_matrix(settings.vibrance_or_saturation, settings.hue);
                let mut pipe = CtlPixtxPipeSetConfig {
                    oper_type: CTL_PIXTX_CONFIG_OPER_TYPE_SET_CUSTOM,
                    num_blocks: 1,
                    p_block_configs: &mut block,
                    ..Default::default()
                };
                check(unsafe { set(disp, &mut pipe) }, "ctlPixelTransformationSetConfig")?;
            }
        }
        drop(rt);
        self.color_cache
            .lock()
            .unwrap()
            .insert(display.id.clone(), settings.clone());
        Ok(())
    }

    fn get_display(
        &self,
        _adapter: &GpuId,
        display: &DisplayOutputInfo,
    ) -> Result<DisplayModeSettings, BackendError> {
        let mut ds = DisplayModeSettings {
            width: display.width,
            height: display.height,
            refresh_hz: display.refresh_hz,
            scaling: ScalingMode::AspectRatio,
            vrr_enabled: false,
            sharpness: None,
        };
        let rt = self.runtime.lock().unwrap();
        let Some((dev, disp)) = Self::display_target(&rt, display.target_id) else {
            return Ok(ds);
        };
        if let Some(get) = rt.fn_scaling_get {
            // `PreferredScalingType` holds the mode in effect; `ScalingType` reads Identity at native.
            let mut s = CtlScalingSettings::default();
            if unsafe { get(disp, &mut s) } == CTL_RESULT_SUCCESS {
                ds.scaling = scaling_from_igcl(s.preferred_scaling_type);
            }
        }
        if let Some(retro) = rt.fn_retro_scaling {
            let mut r = CtlRetroScalingSettings { get: 1, ..Default::default() };
            if unsafe { retro(dev, &mut r) } == CTL_RESULT_SUCCESS
                && r.enable != 0
                && r.retro_scaling_type & CTL_RETRO_SCALING_TYPE_FLAG_INTEGER != 0
            {
                ds.scaling = ScalingMode::Integer;
            }
        }
        if let Some(get) = rt.fn_sharpness_get {
            let mut s = CtlSharpnessSettings::default();
            if unsafe { get(disp, &mut s) } == CTL_RESULT_SUCCESS {
                let level = if s.enable != 0 { s.intensity.round().clamp(0.0, 100.0) } else { 0.0 };
                ds.sharpness = Some(level as u32);
            }
        }
        Ok(ds)
    }

    fn set_display(
        &self,
        adapter: &GpuId,
        display: &DisplayOutputInfo,
        settings: &DisplayModeSettings,
    ) -> Result<(), BackendError> {
        let current = self.get_display(adapter, display)?;
        let rt = self.runtime.lock().unwrap();
        let Some((dev, disp)) = Self::display_target(&rt, display.target_id) else {
            return Err(BackendError::InvalidArgument(format!(
                "{} is not driven by the Intel GPU",
                display.device_name
            )));
        };
        let check = |st: CtlResult, call: &str| {
            if st == CTL_RESULT_SUCCESS {
                Ok(())
            } else {
                Err(BackendError::DriverError { code: st as i32, message: format!("{call} failed") })
            }
        };
        if settings.scaling != current.scaling {
            // Integer (retro) scaling is adapter-wide; the other modes are per display.
            let integer = settings.scaling == ScalingMode::Integer;
            if let Some(retro) = rt.fn_retro_scaling {
                if integer || current.scaling == ScalingMode::Integer {
                    // IGCL rejects type 0; disabling keeps the INTEGER type and clears Enable.
                    let mut r = CtlRetroScalingSettings {
                        enable: u8::from(integer),
                        retro_scaling_type: CTL_RETRO_SCALING_TYPE_FLAG_INTEGER,
                        ..Default::default()
                    };
                    check(unsafe { retro(dev, &mut r) }, "ctlGetSetRetroScaling")?;
                }
            }
            if let (Some(set), Some(flag)) = (rt.fn_scaling_set, igcl_scaling(settings.scaling)) {
                let mut s = CtlScalingSettings { enable: 1, scaling_type: flag, ..Default::default() };
                check(unsafe { set(disp, &mut s) }, "ctlSetCurrentScaling")?;
            }
        }
        if let (Some(level), Some(caps), Some(set)) =
            (settings.sharpness, rt.fn_sharpness_caps, rt.fn_sharpness_set)
        {
            if Some(level) != current.sharpness {
                let mut c = CtlSharpnessCaps::default();
                check(unsafe { caps(disp, &mut c) }, "ctlGetSharpnessCaps")?;
                let mut s = CtlSharpnessSettings {
                    enable: u8::from(level > 0),
                    filter_type: c.supported_filter_flags,
                    intensity: level.min(100) as f32,
                    ..Default::default()
                };
                check(unsafe { set(disp, &mut s) }, "ctlSetCurrentSharpness")?;
            }
        }
        Ok(())
    }

    fn get_spanning(&self, _adapter: &GpuId) -> Result<SpanningConfig, BackendError> {
        Ok(self.spanning_cache.lock().unwrap().clone())
    }

    fn apply_spanning(
        &self,
        _adapter: &GpuId,
        config: &SpanningConfig,
    ) -> Result<(), BackendError> {
        if config.display_ids.len() < 2 {
            return Err(BackendError::InvalidArgument(
                "Intel Combined Display requires at least 2 displays".into(),
            ));
        }
        *self.spanning_cache.lock().unwrap() = config.clone();
        Ok(())
    }

    fn disable_spanning(&self, _adapter: &GpuId) -> Result<(), BackendError> {
        self.spanning_cache.lock().unwrap().enabled = false;
        Ok(())
    }

    fn list_3d_settings(
        &self,
        adapter: &GpuId,
        _scope: &SettingScope,
    ) -> Result<Vec<SettingDescriptor>, BackendError> {
        let rt = self.runtime.lock().unwrap();
        Ok(feature_target(&rt, adapter)
            .map(|(fns, dev)| features::list(fns, dev, false))
            .unwrap_or_default())
    }

    fn apply_3d_setting(
        &self,
        adapter: &GpuId,
        _scope: &SettingScope,
        setting_id: &str,
        value: &SettingValue,
    ) -> Result<(), BackendError> {
        let rt = self.runtime.lock().unwrap();
        let (fns, dev) = feature_target(&rt, adapter)?;
        features::apply(fns, dev, setting_id, value)
    }

    fn restore_3d_defaults(
        &self,
        adapter: &GpuId,
        _scope: &SettingScope,
    ) -> Result<(), BackendError> {
        let rt = self.runtime.lock().unwrap();
        let (fns, dev) = feature_target(&rt, adapter)?;
        features::restore_3d_defaults(fns, dev)
    }

    fn list_video_settings(&self, adapter: &GpuId) -> Result<Vec<SettingDescriptor>, BackendError> {
        let rt = self.runtime.lock().unwrap();
        Ok(feature_target(&rt, adapter)
            .map(|(fns, dev)| features::list(fns, dev, true))
            .unwrap_or_default())
    }

    fn apply_video_setting(
        &self,
        adapter: &GpuId,
        setting_id: &str,
        value: &SettingValue,
    ) -> Result<(), BackendError> {
        let rt = self.runtime.lock().unwrap();
        let (fns, dev) = feature_target(&rt, adapter)?;
        features::apply(fns, dev, setting_id, value)
    }
}

/// IGCL feature entry points and the device handle behind a `GpuId` of the form `intel:<index>`.
fn feature_target<'a>(
    rt: &'a IntelRuntime,
    adapter: &GpuId,
) -> Result<(&'a IgclFeatureFns, CtlDeviceAdapterHandle), BackendError> {
    let dev = adapter
        .0
        .strip_prefix("intel:")
        .and_then(|i| i.parse::<usize>().ok())
        .and_then(|i| rt.device_handles.get(i).copied());
    match (&rt.features, dev) {
        (Some(fns), Some(dev)) => Ok((fns, dev)),
        _ => Err(BackendError::Unsupported("Intel IGCL 3D/video features".into())),
    }
}

fn igcl_scaling(mode: ScalingMode) -> Option<u32> {
    match mode {
        ScalingMode::AspectRatio => Some(CTL_SCALING_TYPE_FLAG_ASPECT_RATIO_CENTERED_MAX),
        ScalingMode::FullScreen => Some(CTL_SCALING_TYPE_FLAG_STRETCHED),
        ScalingMode::Center => Some(CTL_SCALING_TYPE_FLAG_CENTERED),
        ScalingMode::Integer => None,
    }
}

fn scaling_from_igcl(flag: u32) -> ScalingMode {
    match flag {
        CTL_SCALING_TYPE_FLAG_STRETCHED => ScalingMode::FullScreen,
        CTL_SCALING_TYPE_FLAG_CENTERED => ScalingMode::Center,
        _ => ScalingMode::AspectRatio,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn igcl_scaling_round_trips() {
        for m in [ScalingMode::AspectRatio, ScalingMode::FullScreen, ScalingMode::Center] {
            assert_eq!(scaling_from_igcl(igcl_scaling(m).unwrap()), m);
        }
        assert!(igcl_scaling(ScalingMode::Integer).is_none());
    }

    #[test]
    fn smoke_intel_igcl_read_only() {
        // On non-Intel machines, DllNotFound is valid; on Intel machines it must enumerate cleanly.
        match IntelBackend::try_load() {
            Ok(backend) => {
                let adapters = backend.enumerate_adapters().expect("IGCL enumerate");
                assert!(!adapters.is_empty());
                let list_3d = backend
                    .list_3d_settings(&adapters[0].id, &SettingScope::Global)
                    .unwrap();
                assert!(list_3d.iter().all(|d| d.supported));
                let list_video = backend.list_video_settings(&adapters[0].id).unwrap();
                assert!(list_video.iter().all(|d| d.supported));
            }
            Err(BackendError::DllNotFound(_)) => {}
            Err(e) => panic!("Unexpected Intel IGCL error: {e}"),
        }
    }
}
