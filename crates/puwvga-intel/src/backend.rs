use crate::features::{self, IgclFeatureFns};
use crate::igcl_abi::*;
use libloading::Library;
use puwvga_core::{
    BackendError, ColorDepth, ColorSettings, DisplayModeSettings, DisplayOutputInfo, GpuAdapterInfo,
    GpuBackend, GpuCapabilities, GpuId, GpuRole, OutputColorFormat, ScalingMode, SettingDescriptor,
    SettingValue, SpanningConfig, SpanningLayout, Vendor, WireFormatCaps,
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
    fn_wire_format: Option<FnCtlGetSetWireFormat>,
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
            fn_wire_format,
        ) = unsafe {
            (
                lib.get::<FnCtlScalingSettings>(b"ctlGetCurrentScaling\0").ok().map(|s| *s),
                lib.get::<FnCtlScalingSettings>(b"ctlSetCurrentScaling\0").ok().map(|s| *s),
                lib.get::<FnCtlRetroScaling>(b"ctlGetSetRetroScaling\0").ok().map(|s| *s),
                lib.get::<FnCtlSharpnessCaps>(b"ctlGetSharpnessCaps\0").ok().map(|s| *s),
                lib.get::<FnCtlSharpnessSettings>(b"ctlGetCurrentSharpness\0").ok().map(|s| *s),
                lib.get::<FnCtlSharpnessSettings>(b"ctlSetCurrentSharpness\0").ok().map(|s| *s),
                lib.get::<FnCtlGetSetWireFormat>(b"ctlGetSetWireFormat\0").ok().map(|s| *s),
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
                fn_wire_format,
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
        let mut buf = CtlLaceCallBuf::new(CtlLaceConfig {
            op_type_get: CTL_GET_OPERATION_FLAG_CURRENT,
            ..Default::default()
        });
        if unsafe { get(disp, &mut buf.lace) } != CTL_RESULT_SUCCESS {
            return None;
        }
        if buf.lace.aggressiveness_percent == 0 && buf.fixed_aggressiveness_percent > 0 {
            buf.lace.aggressiveness_percent = buf.fixed_aggressiveness_percent;
        }
        Some(buf.lace)
    }

    /// Queries all pixel transformation blocks supported by `disp`.
    fn pixtx_blocks(rt: &IntelRuntime, disp: CtlDisplayOutputHandle) -> Vec<CtlPixtxBlockConfig> {
        let Some(get) = rt.fn_pixtx_get else {
            return Vec::new();
        };
        let mut caps = CtlPixtxPipeGetConfig {
            oper_type: CTL_PIXTX_CONFIG_QUERY_TYPE_CAPABILITY,
            ..Default::default()
        };
        if unsafe { get(disp, &mut caps) } != CTL_RESULT_SUCCESS
            || !(1..=32).contains(&caps.num_blocks)
        {
            return Vec::new();
        }
        let mut blocks = vec![CtlPixtxBlockConfig::default(); caps.num_blocks as usize];
        caps.p_block_configs = blocks.as_mut_ptr();
        if unsafe { get(disp, &mut caps) } != CTL_RESULT_SUCCESS {
            return Vec::new();
        }
        blocks
    }

    fn normalize_block(b: &CtlPixtxBlockConfig) -> CtlPixtxBlockConfig {
        CtlPixtxBlockConfig {
            size: std::mem::size_of::<CtlPixtxBlockConfig>() as u32,
            ..*b
        }
    }

    /// Output 1D LUT block (`rfind` picks the post-CSC Gamma LUT rather than input DeGamma).
    fn gamma_lut_block(blocks: &[CtlPixtxBlockConfig]) -> Option<CtlPixtxBlockConfig> {
        blocks
            .iter()
            .rfind(|b| {
                b.block_type == CTL_PIXTX_BLOCK_TYPE_1D_LUT
                    && unsafe { b.config.one_d_lut.sampling_type }
                        == CTL_PIXTX_LUT_SAMPLING_TYPE_UNIFORM
            })
            .map(Self::normalize_block)
    }

    /// The pipeline's `3X3_MATRIX` block, which Intel's color sample uses for hue/saturation
    /// (the `3X3_MATRIX_AND_OFFSETS` block is the linear-space CSC between DeGamma and Gamma).
    fn hue_sat_block(blocks: &[CtlPixtxBlockConfig]) -> Option<CtlPixtxBlockConfig> {
        blocks
            .iter()
            .find(|b| b.block_type == CTL_PIXTX_BLOCK_TYPE_3X3_MATRIX)
            .map(Self::normalize_block)
    }

    /// Applies pixel transformation blocks one at a time (`num_blocks = 1`) with
    /// `PERSIST_ACROSS_POWER_EVENTS`, falling back to `flags = 0` if persistence is rejected.
    fn apply_pixtx_op(
        set: FnCtlPixelTransformationSetConfig,
        disp: CtlDisplayOutputHandle,
        block: &mut CtlPixtxBlockConfig,
        oper_type: u32,
    ) -> CtlResult {
        let try_set = |b: &mut CtlPixtxBlockConfig, flags: u32| -> CtlResult {
            let mut pipe = CtlPixtxPipeSetConfig {
                oper_type,
                flags,
                num_blocks: 1,
                p_block_configs: b as *mut CtlPixtxBlockConfig,
                ..Default::default()
            };
            unsafe { set(disp, &mut pipe) }
        };
        let mut st = try_set(
            block,
            CTL_PIXTX_PIPE_SET_CONFIG_FLAG_PERSIST_ACROSS_POWER_EVENTS,
        );
        if st != CTL_RESULT_SUCCESS {
            st = try_set(block, 0);
        }
        st
    }

    fn apply_pixtx_blocks(
        set: FnCtlPixelTransformationSetConfig,
        disp: CtlDisplayOutputHandle,
        blocks: &mut [CtlPixtxBlockConfig],
    ) -> CtlResult {
        for b in blocks.iter_mut() {
            let st = Self::apply_pixtx_op(set, disp, b, CTL_PIXTX_CONFIG_OPER_TYPE_SET_CUSTOM);
            if st != CTL_RESULT_SUCCESS {
                return st;
            }
        }
        CTL_RESULT_SUCCESS
    }

    fn query_wire_format(
        rt: &IntelRuntime,
        disp: CtlDisplayOutputHandle,
    ) -> Option<CtlGetSetWireFormatConfig> {
        let wf_fn = rt.fn_wire_format?;
        let mut cfg = CtlGetSetWireFormatConfig::default();
        (unsafe { wf_fn(disp, &mut cfg) } == CTL_RESULT_SUCCESS).then_some(cfg)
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
                    video_processing: true,
                },
            });
        }
        Ok(out)
    }

    fn owns_display_lut(&self, display: &DisplayOutputInfo) -> bool {
        let rt = self.runtime.lock().unwrap();
        if rt.fn_pixtx_set.is_none() {
            return false;
        }
        let Some((_, disp)) = Self::display_target(&rt, display.target_id) else {
            return false;
        };
        let blocks = Self::pixtx_blocks(&rt, disp);
        Self::gamma_lut_block(&blocks).is_some()
    }

    fn lace_available(&self, display: &DisplayOutputInfo) -> bool {
        let rt = self.runtime.lock().unwrap();
        rt.fn_set_lace.is_some() && Self::display_target(&rt, display.target_id).is_some()
    }

    fn supported_wire_formats(&self, display: &DisplayOutputInfo) -> Option<WireFormatCaps> {
        let rt = self.runtime.lock().unwrap();
        let (_, disp) = Self::display_target(&rt, display.target_id)?;
        let cfg = Self::query_wire_format(&rt, disp)?;
        let mut formats = Vec::new();
        let mut depths = Vec::new();
        let push_entry = |wf: CtlWireFormat, formats: &mut Vec<OutputColorFormat>, depths: &mut Vec<ColorDepth>| {
            if wf.color_depth == 0 {
                return;
            }
            if let Some(fmt) = wire_model_to_format(wf.color_model) {
                if !formats.contains(&fmt) {
                    formats.push(fmt);
                }
            }
            for d in bpc_flags_to_depths(wf.color_depth) {
                if !depths.contains(&d) {
                    depths.push(d);
                }
            }
        };
        for wf in cfg.supported_wire_format {
            push_entry(wf, &mut formats, &mut depths);
        }
        if formats.is_empty() || depths.is_empty() {
            push_entry(cfg.wire_format, &mut formats, &mut depths);
        }
        (!formats.is_empty() && !depths.is_empty()).then_some(WireFormatCaps {
            depths,
            formats,
            dynamic_range_supported: false,
        })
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
            if let Some(wf_cfg) = Self::query_wire_format(&rt, disp) {
                if let Some(fmt) = wire_model_to_format(wf_cfg.wire_format.color_model) {
                    color.wire_format.format = fmt;
                }
                if let Some(d) = bpc_flags_to_depths(wf_cfg.wire_format.color_depth).into_iter().next() {
                    color.wire_format.depth = d;
                }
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
            if let Some(set) = rt.fn_pixtx_set {
                let blocks = Self::pixtx_blocks(&rt, disp);
                let mut to_apply = Vec::new();
                // Keep sample buffer alive across `apply_pixtx_blocks` since `p_sample_values` borrows it.
                let mut _lut_samples: Vec<f64> = Vec::new();

                let lut_is_neutral = (settings.brightness - 50.0).abs() < 0.01
                    && (settings.contrast - 50.0).abs() < 0.01
                    && (settings.gamma - 1.0).abs() < 0.005;

                if let Some(mut lut_block) = Self::gamma_lut_block(&blocks) {
                    let restored = lut_is_neutral
                        && Self::apply_pixtx_op(
                            set,
                            disp,
                            &mut lut_block,
                            CTL_PIXTX_CONFIG_OPER_TYPE_RESTORE_DEFAULT,
                        ) == CTL_RESULT_SUCCESS;
                    if !restored {
                        let cap_lut = unsafe { lut_block.config.one_d_lut };
                        let num_samples = if cap_lut.num_samples_per_channel == 0 {
                            256
                        } else {
                            (cap_lut.num_samples_per_channel as usize).clamp(2, 8192)
                        };
                        let num_channels = if cap_lut.num_channels == 0 {
                            3
                        } else {
                            (cap_lut.num_channels as usize).clamp(1, 3)
                        };
                        _lut_samples = build_1d_lut_samples(
                            settings.brightness,
                            settings.contrast,
                            settings.gamma,
                            num_samples,
                            num_channels,
                        );
                        lut_block.config.one_d_lut = CtlPixtx1DLutConfig {
                            size: std::mem::size_of::<CtlPixtx1DLutConfig>() as u32,
                            version: 0,
                            _pad0: [0; 3],
                            sampling_type: CTL_PIXTX_LUT_SAMPLING_TYPE_UNIFORM,
                            num_samples_per_channel: num_samples as u32,
                            num_channels: num_channels as u32,
                            _pad1: 0,
                            p_sample_values: _lut_samples.as_mut_ptr(),
                            p_sample_positions: std::ptr::null_mut(),
                        };
                        to_apply.push(lut_block);
                    }
                }

                if let Some(mut mat_block) = Self::hue_sat_block(&blocks) {
                    mat_block.config.matrix.matrix =
                        build_csc_matrix(settings.vibrance_or_saturation, settings.hue);
                    to_apply.push(mat_block);
                }

                if !to_apply.is_empty() {
                    check(
                        Self::apply_pixtx_blocks(set, disp, &mut to_apply),
                        "ctlPixelTransformationSetConfig",
                    )?;
                }
            }

            if let (Some(wf_fn), Some(mut wf_cfg)) =
                (rt.fn_wire_format, Self::query_wire_format(&rt, disp))
            {
                let target_model = format_to_wire_model(settings.wire_format.format);
                let target_depth = depth_to_bpc_flag(settings.wire_format.depth);
                let changed = wf_cfg.wire_format.color_model != target_model
                    || (wf_cfg.wire_format.color_depth & target_depth) == 0;
                let supported = wf_cfg.supported_wire_format.iter().any(|s| {
                    s.color_model == target_model && (s.color_depth & target_depth) != 0
                });
                if changed && supported {
                    wf_cfg.operation = CTL_WIRE_FORMAT_OPERATION_TYPE_SET;
                    wf_cfg.wire_format.color_model = target_model;
                    wf_cfg.wire_format.color_depth = target_depth;
                    check(unsafe { wf_fn(disp, &mut wf_cfg) }, "ctlGetSetWireFormat")?;
                }
            }

            if let (Some(set_lace), Some(enabled)) = (rt.fn_set_lace, settings.lace_enabled) {
                let current = Self::current_lace(&rt, disp);
                if current.map(|l| l.enabled) != Some(enabled) {
                    let mut lace_custom = CtlLaceCallBuf::new(CtlLaceConfig {
                        enabled,
                        op_type_set: CTL_SET_OPERATION_CUSTOM,
                        trigger: CTL_LACE_TRIGGER_FLAG_FIXED_AGGRESSIVENESS,
                        aggressiveness_percent: current
                            .map(|l| l.aggressiveness_percent)
                            .filter(|&a| a > 0)
                            .unwrap_or(50),
                        ..Default::default()
                    });
                    let st = unsafe { set_lace(disp, &mut lace_custom.lace) };
                    check(st, "ctlSetLACEConfig")?;
                }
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
    ) -> Result<Vec<SettingDescriptor>, BackendError> {
        let rt = self.runtime.lock().unwrap();
        Ok(feature_target(&rt, adapter)
            .map(|(fns, dev)| features::list(fns, dev, false))
            .unwrap_or_default())
    }

    fn apply_3d_setting(
        &self,
        adapter: &GpuId,
        setting_id: &str,
        value: &SettingValue,
    ) -> Result<Vec<SettingDescriptor>, BackendError> {
        let rt = self.runtime.lock().unwrap();
        let (fns, dev) = feature_target(&rt, adapter)?;
        features::apply(fns, dev, setting_id, value)?;
        Ok(features::list(fns, dev, false))
    }

    fn restore_3d_defaults(
        &self,
        adapter: &GpuId,
    ) -> Result<Vec<SettingDescriptor>, BackendError> {
        let rt = self.runtime.lock().unwrap();
        let (fns, dev) = feature_target(&rt, adapter)?;
        features::restore_3d_defaults(fns, dev)?;
        Ok(features::list(fns, dev, false))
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
    ) -> Result<Vec<SettingDescriptor>, BackendError> {
        let rt = self.runtime.lock().unwrap();
        let (fns, dev) = feature_target(&rt, adapter)?;
        features::apply(fns, dev, setting_id, value)?;
        Ok(features::list(fns, dev, true))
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

fn wire_model_to_format(model: u32) -> Option<OutputColorFormat> {
    match model {
        CTL_WIRE_FORMAT_COLOR_MODEL_RGB => Some(OutputColorFormat::Rgb),
        CTL_WIRE_FORMAT_COLOR_MODEL_YCBCR_420 => Some(OutputColorFormat::YCbCr420),
        CTL_WIRE_FORMAT_COLOR_MODEL_YCBCR_422 => Some(OutputColorFormat::YCbCr422),
        CTL_WIRE_FORMAT_COLOR_MODEL_YCBCR_444 => Some(OutputColorFormat::YCbCr444),
        _ => None,
    }
}

fn format_to_wire_model(fmt: OutputColorFormat) -> u32 {
    match fmt {
        OutputColorFormat::Rgb => CTL_WIRE_FORMAT_COLOR_MODEL_RGB,
        OutputColorFormat::YCbCr420 => CTL_WIRE_FORMAT_COLOR_MODEL_YCBCR_420,
        OutputColorFormat::YCbCr422 => CTL_WIRE_FORMAT_COLOR_MODEL_YCBCR_422,
        OutputColorFormat::YCbCr444 => CTL_WIRE_FORMAT_COLOR_MODEL_YCBCR_444,
    }
}

fn bpc_flags_to_depths(flags: u32) -> Vec<ColorDepth> {
    let mut out = Vec::new();
    if flags & CTL_OUTPUT_BPC_FLAG_6BPC != 0 {
        out.push(ColorDepth::Bpc6);
    }
    if flags & CTL_OUTPUT_BPC_FLAG_8BPC != 0 {
        out.push(ColorDepth::Bpc8);
    }
    if flags & CTL_OUTPUT_BPC_FLAG_10BPC != 0 {
        out.push(ColorDepth::Bpc10);
    }
    if flags & CTL_OUTPUT_BPC_FLAG_12BPC != 0 {
        out.push(ColorDepth::Bpc12);
    }
    out
}

fn depth_to_bpc_flag(depth: ColorDepth) -> u32 {
    match depth {
        ColorDepth::Bpc6 => CTL_OUTPUT_BPC_FLAG_6BPC,
        ColorDepth::Bpc8 => CTL_OUTPUT_BPC_FLAG_8BPC,
        ColorDepth::Bpc10 => CTL_OUTPUT_BPC_FLAG_10BPC,
        ColorDepth::Bpc12 => CTL_OUTPUT_BPC_FLAG_12BPC,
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
                    .list_3d_settings(&adapters[0].id)
                    .unwrap();
                assert!(list_3d.iter().all(|d| d.supported));
                let list_video = backend.list_video_settings(&adapters[0].id).unwrap();
                assert!(list_video.iter().all(|d| d.supported));
            }
            Err(BackendError::DllNotFound(_)) => {}
            Err(e) => panic!("Unexpected Intel IGCL error: {e}"),
        }
    }

    #[test]
    #[ignore]
    fn probe_intel_pixtx_pipeline() {
        let Ok(backend) = IntelBackend::try_load() else {
            println!("No Intel IGCL DLL");
            return;
        };
        let rt = backend.runtime.lock().unwrap();
        let get = rt.fn_pixtx_get.expect("fn_pixtx_get");
        for &dev in &rt.device_handles {
            let mut count = 0u32;
            let _ = unsafe { (rt.fn_enum_displays)(dev, &mut count, std::ptr::null_mut()) };
            let mut displays = vec![std::ptr::null_mut(); count as usize];
            if count == 0
                || unsafe { (rt.fn_enum_displays)(dev, &mut count, displays.as_mut_ptr()) }
                    != CTL_RESULT_SUCCESS
            {
                continue;
            }
            for &disp in &displays {
                let mut enc_id = 0u64;
                if let Some(get_props) = rt.fn_get_display_props {
                    let mut props = CtlDisplayProperties::default();
                    if unsafe { get_props(disp, &mut props) } == CTL_RESULT_SUCCESS {
                        enc_id = props.os_display_encoder_id;
                    }
                }
                let mut caps = CtlPixtxPipeGetConfig {
                    oper_type: CTL_PIXTX_CONFIG_QUERY_TYPE_CAPABILITY,
                    ..Default::default()
                };
                let st = unsafe { get(disp, &mut caps) };
                println!("disp enc={enc_id} get_caps st=0x{st:08x} num_blocks={}", caps.num_blocks);
                if st != CTL_RESULT_SUCCESS || !(1..=32).contains(&caps.num_blocks) {
                    continue;
                }
                let mut blocks = vec![CtlPixtxBlockConfig::default(); caps.num_blocks as usize];
                caps.p_block_configs = blocks.as_mut_ptr();
                let st2 = unsafe { get(disp, &mut caps) };
                println!("  get_blocks st=0x{st2:08x}");
                for (idx, b) in blocks.iter().enumerate() {
                    println!(
                        "  block[{idx}]: id={} type={} (size={} ver={})",
                        b.block_id, b.block_type, b.size, b.version
                    );
                    if b.block_type == CTL_PIXTX_BLOCK_TYPE_1D_LUT {
                        let lut = unsafe { b.config.one_d_lut };
                        println!(
                            "    1DLUT sampling={} samples_per_ch={} channels={} size={} ver={}",
                            lut.sampling_type,
                            lut.num_samples_per_channel,
                            lut.num_channels,
                            lut.size,
                            lut.version
                        );
                    }
                }

                // Live round-trip check on the first panel that has a Uniform 1D LUT + 3x3 Matrix.
                if let Some(mut lut_b) = IntelBackend::gamma_lut_block(&blocks) {
                    let cap_lut = unsafe { lut_b.config.one_d_lut };
                    let n = (cap_lut.num_samples_per_channel as usize).clamp(2, 8192);
                    let ch = (cap_lut.num_channels as usize).clamp(1, 3);
                    let mut orig_samples = vec![0.0_f64; n * ch];
                    let mut cur_lut = lut_b;
                    cur_lut.config.one_d_lut = CtlPixtx1DLutConfig {
                        size: std::mem::size_of::<CtlPixtx1DLutConfig>() as u32,
                        version: 0,
                        _pad0: [0; 3],
                        sampling_type: CTL_PIXTX_LUT_SAMPLING_TYPE_UNIFORM,
                        num_samples_per_channel: n as u32,
                        num_channels: ch as u32,
                        _pad1: 0,
                        p_sample_values: orig_samples.as_mut_ptr(),
                        p_sample_positions: std::ptr::null_mut(),
                    };
                    let mut cur_get = CtlPixtxPipeGetConfig {
                        oper_type: CTL_PIXTX_CONFIG_QUERY_TYPE_CURRENT,
                        num_blocks: 1,
                        p_block_configs: &mut cur_lut,
                        ..Default::default()
                    };
                    let get_cur_st = unsafe { get(disp, &mut cur_get) };
                    println!("  get_current 1DLUT st=0x{get_cur_st:08x}");

                    let mut test_samples = build_1d_lut_samples(52.0, 50.0, 1.05, n, ch);
                    lut_b.config.one_d_lut = CtlPixtx1DLutConfig {
                        size: std::mem::size_of::<CtlPixtx1DLutConfig>() as u32,
                        version: 0,
                        _pad0: [0; 3],
                        sampling_type: CTL_PIXTX_LUT_SAMPLING_TYPE_UNIFORM,
                        num_samples_per_channel: n as u32,
                        num_channels: ch as u32,
                        _pad1: 0,
                        p_sample_values: test_samples.as_mut_ptr(),
                        p_sample_positions: std::ptr::null_mut(),
                    };
                    let set = rt.fn_pixtx_set.expect("fn_pixtx_set");
                    let mut pipe_persist = CtlPixtxPipeSetConfig {
                        oper_type: CTL_PIXTX_CONFIG_OPER_TYPE_SET_CUSTOM,
                        flags: CTL_PIXTX_PIPE_SET_CONFIG_FLAG_PERSIST_ACROSS_POWER_EVENTS,
                        num_blocks: 1,
                        p_block_configs: &mut lut_b,
                        ..Default::default()
                    };
                    let set_st = unsafe { set(disp, &mut pipe_persist) };
                    println!("  set_custom 1DLUT (persist=1) st=0x{set_st:08x}");
                    assert_eq!(set_st, CTL_RESULT_SUCCESS);

                    if get_cur_st == CTL_RESULT_SUCCESS {
                        lut_b.config.one_d_lut.p_sample_values = orig_samples.as_mut_ptr();
                        let restore_st = IntelBackend::apply_pixtx_blocks(set, disp, std::slice::from_mut(&mut lut_b));
                        println!("  restore 1DLUT st=0x{restore_st:08x}");
                        assert_eq!(restore_st, CTL_RESULT_SUCCESS);
                    }
                }
            }
        }
    }

    #[test]
    #[ignore]
    fn probe_intel_lace() {
        let Ok(backend) = IntelBackend::try_load() else {
            return;
        };
        let rt = backend.runtime.lock().unwrap();
        let (Some(get_lace), Some(set_lace)) = (rt.fn_get_lace, rt.fn_set_lace) else {
            println!("No LACE fns");
            return;
        };
        for &dev in &rt.device_handles {
            let mut count = 0u32;
            let _ = unsafe { (rt.fn_enum_displays)(dev, &mut count, std::ptr::null_mut()) };
            let mut displays = vec![std::ptr::null_mut(); count as usize];
            if count == 0
                || unsafe { (rt.fn_enum_displays)(dev, &mut count, displays.as_mut_ptr()) }
                    != CTL_RESULT_SUCCESS
            {
                continue;
            }
            for &disp in &displays {
                let mut cur_buf = CtlLaceCallBuf::new(CtlLaceConfig {
                    op_type_get: CTL_GET_OPERATION_FLAG_CURRENT,
                    ..Default::default()
                });
                let st_get = unsafe { get_lace(disp, &mut cur_buf.lace) };
                let cur = cur_buf.lace;
                println!(
                    "get_lace st=0x{st_get:08x} enabled={} op_set={} trigger={} aggr={}",
                    cur.enabled, cur.op_type_set, cur.trigger, cur.aggressiveness_percent
                );
                if st_get != CTL_RESULT_SUCCESS {
                    continue;
                }
                let mut t1 = CtlLaceCallBuf::new(CtlLaceConfig {
                    enabled: !cur.enabled,
                    op_type_set: 0, // CTL_SET_OPERATION_DEFAULT
                    trigger: cur.trigger,
                    aggressiveness_percent: cur.aggressiveness_percent,
                    ..Default::default()
                });
                let st1 = unsafe { set_lace(disp, &mut t1.lace) };
                println!("  set_lace(op=DEFAULT, trigger=cur, aggr=cur) -> 0x{st1:08x}");

                let mut t2 = CtlLaceCallBuf::new(CtlLaceConfig {
                    enabled: !cur.enabled,
                    op_type_set: CTL_SET_OPERATION_CUSTOM,
                    trigger: CTL_LACE_TRIGGER_FLAG_FIXED_AGGRESSIVENESS,
                    aggressiveness_percent: if cur.aggressiveness_percent > 0 {
                        cur.aggressiveness_percent
                    } else {
                        50
                    },
                    ..Default::default()
                });
                let st2 = unsafe { set_lace(disp, &mut t2.lace) };
                println!("  set_lace(op=CUSTOM, trigger=FIXED, aggr=50) -> 0x{st2:08x}");

                let mut verify_buf = CtlLaceCallBuf::new(CtlLaceConfig {
                    op_type_get: CTL_GET_OPERATION_FLAG_CURRENT,
                    ..Default::default()
                });
                let st_v = unsafe { get_lace(disp, &mut verify_buf.lace) };
                println!(
                    "  after CUSTOM get_lace st=0x{st_v:08x} enabled={} trigger={} aggr20={} aggr24={}",
                    verify_buf.lace.enabled,
                    verify_buf.lace.trigger,
                    verify_buf.lace.aggressiveness_percent,
                    verify_buf.fixed_aggressiveness_percent
                );

                // Restore original LACE state
                let mut orig = CtlLaceCallBuf::new(CtlLaceConfig {
                    enabled: cur.enabled,
                    op_type_set: if st1 == CTL_RESULT_SUCCESS { 0 } else { CTL_SET_OPERATION_CUSTOM },
                    trigger: cur.trigger,
                    aggressiveness_percent: cur.aggressiveness_percent,
                    ..Default::default()
                });
                let st_r = unsafe { set_lace(disp, &mut orig.lace) };
                println!("  restore_lace -> 0x{st_r:08x}");
            }
        }
    }

    #[test]
    #[ignore]
    fn test_live_set_color_roundtrip() {
        let Ok(backend) = IntelBackend::try_load() else {
            return;
        };
        let target_id = {
            let rt = backend.runtime.lock().unwrap();
            let get_props = rt.fn_get_display_props.expect("fn_get_display_props");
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
                displays.into_iter().find_map(|disp| {
                    if IntelBackend::pixtx_blocks(&rt, disp).is_empty() {
                        return None;
                    }
                    let mut props = CtlDisplayProperties::default();
                    (unsafe { get_props(disp, &mut props) } == CTL_RESULT_SUCCESS)
                        .then_some(props.os_display_encoder_id as u32)
                })
            })
        };
        let Some(target_id) = target_id else {
            println!("No Intel display with pixtx blocks");
            return;
        };
        let disp = DisplayOutputInfo {
            id: format!("intel:{target_id}"),
            device_name: r"\\.\DISPLAY1".into(),
            target_id,
            panel_key: "TEST".into(),
            friendly_name: "Test".into(),
            adapter_luid_low: 0,
            adapter_luid_high: 0,
            width: 1920,
            height: 1080,
            refresh_hz: 60,
            bits_per_color: 8,
            hdr_active: false,
            is_primary: true,
        };
        let color = ColorSettings {
            brightness: 44.0,
            contrast: 53.0,
            gamma: 1.2,
            vibrance_or_saturation: 55.0,
            hue: 0.0,
            lace_enabled: None,
            ..Default::default()
        };
        let adapter = GpuId("intel:0".into());
        println!("Calling set_color for target_id={target_id}...");
        backend.set_color(&adapter, &disp, &color).expect("set_color");
        println!("set_color succeeded!");
    }

    #[test]
    #[ignore]
    fn probe_intel_wire_format() {
        let Ok(backend) = IntelBackend::try_load() else {
            return;
        };
        let rt = backend.runtime.lock().unwrap();
        let Some(wf_fn) = rt.fn_wire_format else {
            println!("No ctlGetSetWireFormat symbol");
            return;
        };
        for &dev in &rt.device_handles {
            let mut count = 0u32;
            let _ = unsafe { (rt.fn_enum_displays)(dev, &mut count, std::ptr::null_mut()) };
            let mut displays = vec![std::ptr::null_mut(); count as usize];
            if count == 0
                || unsafe { (rt.fn_enum_displays)(dev, &mut count, displays.as_mut_ptr()) }
                    != CTL_RESULT_SUCCESS
            {
                continue;
            }
            for &disp in &displays {
                let mut cfg = CtlGetSetWireFormatConfig::default();
                let st = unsafe { wf_fn(disp, &mut cfg) };
                println!(
                    "wf st=0x{st:08x} cur=(model={}, depth=0x{:x})",
                    cfg.wire_format.color_model, cfg.wire_format.color_depth
                );
                for (i, s) in cfg.supported_wire_format.iter().enumerate() {
                    println!("  sup[{i}]=(size={}, model={}, depth=0x{:x})", s.size, s.color_model, s.color_depth);
                }
            }
        }
    }
}
