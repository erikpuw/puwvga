use crate::drs::{build_nvidia_3d_descriptors, default_nvidia_values, drs_read, drs_writes};
use crate::nvapi_abi::*;
use crate::video::{self, VideoRegistry};
use libloading::Library;
use puwvga_core::{
    BackendError, ColorSettings, DisplayModeSettings, DisplayOutputInfo, GpuAdapterInfo, GpuBackend, GpuCapabilities,
    GpuId, GpuRole, ScalingMode, SettingControl, SettingDescriptor, SettingLockReason,
    SettingValue, SpanningConfig, SpanningLayout, Vendor,
};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::Mutex;

/// NVIDIA App's "GPU App Assignment", kept in DRS as a string, not through `drs_writes`.
const GPU_ASSIGN: &str = "nv.gpu_assign";

struct NvRuntime {
    _lib: Library,
    fn_unload: Option<FnUnload>,
    fn_get_driver_ver: Option<FnGetDriverVersion>,
    fn_gpu_full_name: Option<FnGpuGetFullName>,
    fn_assoc_display: Option<FnGetAssociatedDisplayHandle>,
    fn_display_output_id: Option<FnGetAssociatedDisplayOutputId>,
    fn_get_dvc: Option<FnGetDvcInfoEx>,
    fn_set_dvc: Option<FnSetDvcLevelEx>,
    fn_drs_create: Option<FnDrsCreateSession>,
    fn_drs_destroy: Option<FnDrsDestroySession>,
    fn_drs_load: Option<FnDrsLoadSettings>,
    fn_drs_save: Option<FnDrsSaveSettings>,
    fn_drs_base_profile: Option<FnDrsGetBaseProfile>,
    fn_drs_get_setting: Option<FnDrsGetSetting>,
    fn_drs_set_setting: Option<FnDrsSetSetting>,
    fn_drs_restore_all: Option<FnDrsRestoreAllDefaults>,
    gpu_handles: Vec<NvPhysicalGpuHandle>,
}

unsafe impl Send for NvRuntime {}
unsafe impl Sync for NvRuntime {}

impl Drop for NvRuntime {
    fn drop(&mut self) {
        if let Some(unload) = self.fn_unload {
            unsafe {
                let _ = unload();
            }
        }
    }
}

pub struct NvidiaBackend {
    runtime: Mutex<NvRuntime>,
    gpu_name: String,
    is_laptop: bool,
    /// Identifier of the only NVIDIA GPU as GPU App Assignment writes it; `None` when there
    /// are several NVIDIA GPUs (their list format is unverified) or a query failed.
    cuda_gpu_id: Option<String>,
    /// NVCP's video settings; `None` with several NVIDIA GPUs (nvlddmkm names one VideoID).
    video: Option<VideoRegistry>,
    settings_cache: Mutex<BTreeMap<String, SettingValue>>,
    color_cache: Mutex<BTreeMap<String, ColorSettings>>,
    spanning_cache: Mutex<SpanningConfig>,
}

unsafe fn query_fn<T>(qi: FnQueryInterface, id: u32) -> Option<T> {
    let ptr: *const c_void = unsafe { qi(id) };
    if ptr.is_null() {
        None
    } else {
        Some(unsafe { std::mem::transmute_copy(&ptr) })
    }
}

impl NvidiaBackend {
    /// Dynamically loads `nvapi64.dll` (zero `nvml.dll`, zero telemetry).
    pub fn try_load() -> Result<Self, BackendError> {
        let lib = unsafe { Library::new("nvapi64.dll") }
            .map_err(|_| BackendError::DllNotFound("nvapi64.dll"))?;

        let qi: FnQueryInterface = unsafe {
            let sym = lib
                .get::<FnQueryInterface>(b"nvapi_QueryInterface\0")
                .map_err(|_| BackendError::DllNotFound("nvapi64.dll (nvapi_QueryInterface)"))?;
            *sym
        };

        let fn_init: FnInitialize = unsafe { query_fn(qi, NVAPI_INITIALIZE) }
            .ok_or(BackendError::DllNotFound("nvapi64.dll (NvAPI_Initialize)"))?;
        let status = unsafe { fn_init() };
        if status != NVAPI_OK {
            return Err(BackendError::DriverError {
                code: status,
                message: "NvAPI_Initialize failed".into(),
            });
        }

        let fn_unload: Option<FnUnload> = unsafe { query_fn(qi, NVAPI_UNLOAD) };
        let fn_get_driver_ver: Option<FnGetDriverVersion> =
            unsafe { query_fn(qi, NVAPI_SYS_GET_DRIVER_AND_BRANCH_VERSION) };
        let fn_enum_gpus: Option<FnEnumPhysicalGpus> =
            unsafe { query_fn(qi, NVAPI_ENUM_PHYSICAL_GPUS) };
        let fn_gpu_full_name: Option<FnGpuGetFullName> =
            unsafe { query_fn(qi, NVAPI_GPU_GET_FULL_NAME) };
        let fn_assoc_display: Option<FnGetAssociatedDisplayHandle> =
            unsafe { query_fn(qi, NVAPI_GET_ASSOCIATED_NVIDIA_DISPLAY_HANDLE) };
        let fn_display_output_id: Option<FnGetAssociatedDisplayOutputId> =
            unsafe { query_fn(qi, NVAPI_GET_ASSOCIATED_DISPLAY_OUTPUT_ID) };
        let fn_get_dvc: Option<FnGetDvcInfoEx> = unsafe { query_fn(qi, NVAPI_GET_DVC_INFO_EX) };
        let fn_set_dvc: Option<FnSetDvcLevelEx> = unsafe { query_fn(qi, NVAPI_SET_DVC_LEVEL_EX) };

        let fn_drs_create: Option<FnDrsCreateSession> =
            unsafe { query_fn(qi, NVAPI_DRS_CREATE_SESSION) };
        let fn_drs_destroy: Option<FnDrsDestroySession> =
            unsafe { query_fn(qi, NVAPI_DRS_DESTROY_SESSION) };
        let fn_drs_load: Option<FnDrsLoadSettings> =
            unsafe { query_fn(qi, NVAPI_DRS_LOAD_SETTINGS) };
        let fn_drs_save: Option<FnDrsSaveSettings> =
            unsafe { query_fn(qi, NVAPI_DRS_SAVE_SETTINGS) };
        let fn_drs_base_profile: Option<FnDrsGetBaseProfile> =
            unsafe { query_fn(qi, NVAPI_DRS_GET_BASE_PROFILE) };
        let fn_drs_get_setting: Option<FnDrsGetSetting> =
            unsafe { query_fn(qi, NVAPI_DRS_GET_SETTING) }
                .or_else(|| unsafe { query_fn(qi, NVAPI_DRS_GET_SETTING_PUBLIC) });
        let fn_drs_set_setting: Option<FnDrsSetSetting> =
            unsafe { query_fn(qi, NVAPI_DRS_SET_SETTING) }
                .or_else(|| unsafe { query_fn(qi, NVAPI_DRS_SET_SETTING_PUBLIC) });
        let fn_drs_restore_all: Option<FnDrsRestoreAllDefaults> =
            unsafe { query_fn(qi, NVAPI_DRS_RESTORE_ALL_DEFAULTS) };

        let mut raw_handles = [std::ptr::null_mut(); NVAPI_MAX_PHYSICAL_GPUS];
        let mut count = 0u32;
        if let Some(enum_fn) = fn_enum_gpus {
            let _ = unsafe { enum_fn(raw_handles.as_mut_ptr(), &mut count) };
        }
        let gpu_handles = raw_handles[..(count as usize).min(NVAPI_MAX_PHYSICAL_GPUS)].to_vec();

        let mut gpu_name = "NVIDIA GPU".to_string();
        if let (Some(&first), Some(name_fn)) = (gpu_handles.first(), fn_gpu_full_name) {
            let mut buf = [0u8; NVAPI_SHORT_STRING_MAX];
            if unsafe { name_fn(first, buf.as_mut_ptr()) } == NVAPI_OK {
                let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                let parsed = String::from_utf8_lossy(&buf[..nul]).trim().to_string();
                if !parsed.is_empty() {
                    gpu_name = parsed;
                }
            }
        }
        let is_laptop = gpu_name.to_ascii_lowercase().contains("laptop");
        let cuda_gpu_id = match gpu_handles.as_slice() {
            [gpu] => unsafe { Self::cuda_gpu_id(qi, *gpu) },
            _ => None,
        };
        let video = (gpu_handles.len() == 1).then(VideoRegistry::locate).flatten();

        // Filled from the driver by the first list or apply, which open a DRS session anyway.
        let cache = default_nvidia_values(&gpu_name);
        let rt = NvRuntime {
            _lib: lib,
            fn_unload,
            fn_get_driver_ver,
            fn_gpu_full_name,
            fn_assoc_display,
            fn_display_output_id,
            fn_get_dvc,
            fn_set_dvc,
            fn_drs_create,
            fn_drs_destroy,
            fn_drs_load,
            fn_drs_save,
            fn_drs_base_profile,
            fn_drs_get_setting,
            fn_drs_set_setting,
            fn_drs_restore_all,
            gpu_handles,
        };

        Ok(Self {
            runtime: Mutex::new(rt),
            gpu_name,
            is_laptop,
            cuda_gpu_id,
            video,
            settings_cache: Mutex::new(cache),
            color_cache: Mutex::new(BTreeMap::new()),
            spanning_cache: Mutex::new(SpanningConfig {
                enabled: false,
                layout: SpanningLayout::Horizontal1x2,
                display_ids: Vec::new(),
                bezel: Default::default(),
            }),
        })
    }

    /// Builds the identifier NVIDIA App's GPU App Assignment writes for `gpu`.
    unsafe fn cuda_gpu_id(qi: FnQueryInterface, gpu: NvPhysicalGpuHandle) -> Option<String> {
        let pci: FnGpuGetPciIdentifiers = unsafe { query_fn(qi, NVAPI_GPU_GET_PCI_IDENTIFIERS) }?;
        let arch_fn: FnGpuGetArchInfo = unsafe { query_fn(qi, NVAPI_GPU_GET_ARCH_INFO) }?;
        let bus_fn: FnGpuGetBusId = unsafe { query_fn(qi, NVAPI_GPU_GET_BUS_ID) }?;
        let mem_fn: FnGpuGetMemoryInfo = unsafe { query_fn(qi, NVAPI_GPU_GET_MEMORY_INFO) }?;
        let (mut device, mut sub, mut rev, mut ext, mut bus) = (0u32, 0u32, 0u32, 0u32, 0u32);
        let mut arch = [16 | (2 << 16), 0, 0, 0];
        let mut mem = [32 | (3 << 16), 0, 0, 0, 0, 0, 0, 0];
        let ok = unsafe {
            pci(gpu, &mut device, &mut sub, &mut rev, &mut ext) == NVAPI_OK
                && arch_fn(gpu, &mut arch) == NVAPI_OK
                && bus_fn(gpu, &mut bus) == NVAPI_OK
                && mem_fn(gpu, &mut mem) == NVAPI_OK
        };
        ok.then(|| cuda_gpu_identifier(device, bus, [arch[1], arch[2], arch[3]], mem[1] / 1024))
    }

    /// The GPU App Assignment toggle: on while the GPU is not in "CUDA - Excluded GPUs".
    fn gpu_assign_descriptor(&self, drs: Option<&DrsSession>) -> SettingDescriptor {
        let excluded = drs
            .and_then(|d| d.get(DRS_CUDA_EXCLUDED_GPUS))
            .map(|s| s.current_string())
            .unwrap_or_default();
        let assigned = excluded.is_empty() || excluded.eq_ignore_ascii_case("none");
        let lock_reason = self.cuda_gpu_id.is_none().then(|| SettingLockReason {
            vi: "Chưa kiểm chứng trên máy có nhiều GPU NVIDIA".into(),
            en: "Not yet verified on machines with several NVIDIA GPUs".into(),
        });
        SettingDescriptor {
            id: GPU_ASSIGN.into(),
            section: String::new(),
            is_legacy: false,
            label_vi: format!("GPU App Assignment: {}", self.gpu_name),
            label_en: format!("GPU App Assignment: {}", self.gpu_name),
            desc_vi: "Cho ứng dụng CUDA và AI chạy trên GPU này".into(),
            desc_en: "Let CUDA and AI-accelerated apps run on this GPU".into(),
            control: SettingControl::Toggle,
            value: SettingValue::Bool(assigned),
            default_value: SettingValue::Bool(true),
            supported: lock_reason.is_none(),
            lock_reason,
        }
    }

    /// Resolves the NVAPI handle for one GDI output (`\\.\DISPLAYn`); `None` when the output
    /// is not driven by this NVIDIA GPU (e.g. Optimus panel on the iGPU).
    fn display_handle(rt: &NvRuntime, device_name: &str) -> Option<NvDisplayHandle> {
        let assoc = rt.fn_assoc_display?;
        let name = std::ffi::CString::new(device_name).ok()?;
        let mut h_disp: NvDisplayHandle = std::ptr::null_mut();
        (unsafe { assoc(name.as_ptr(), &mut h_disp) } == NVAPI_OK && !h_disp.is_null())
            .then_some(h_disp)
    }

    /// NVCP's `DFP<n>` index of every display the NVIDIA GPU drives. The output ID has one bit
    /// set; NVCP's index is that bit minus 8 (measured: panel output `0x2000` is `DFP5`).
    fn video_dfps(rt: &NvRuntime) -> Vec<u32> {
        let Some(output_id) = rt.fn_display_output_id else {
            return Vec::new();
        };
        let mut dfps: Vec<u32> = (1..=16)
            .filter_map(|n| Self::display_handle(rt, &format!(r"\\.\DISPLAY{n}")))
            .filter_map(|h| {
                let mut id = 0u32;
                (unsafe { output_id(h, &mut id) } == NVAPI_OK && id.count_ones() == 1)
                    .then(|| id.trailing_zeros())
                    .filter(|&bit| bit >= 8)
                    .map(|bit| bit - 8)
            })
            .collect();
        dfps.sort_unstable();
        dfps.dedup();
        dfps
    }

    /// The video list as the registry holds it, read for the first NVIDIA-driven display.
    fn list_video_in(&self, reg: &VideoRegistry, dfps: &[u32]) -> Vec<SettingDescriptor> {
        video::list(&|name| reg.read(name), dfps.first().copied())
    }

    /// The 3D list as `drs` holds it, refreshing the cache on the way. Without a session (DRS
    /// unavailable) the list shows the cached values.
    fn list_3d_in(&self, drs: Option<&DrsSession>) -> Vec<SettingDescriptor> {
        let mut list = {
            let mut cache = self.settings_cache.lock().unwrap();
            if let Some(drs) = drs {
                drs.sync_cache(&mut cache);
            }
            build_nvidia_3d_descriptors(&cache, &self.gpu_name)
        };
        // NVIDIA App lists it right after CUDA Memory Fallback.
        let at = list.iter().position(|d| d.id == "nv.cuda_fallback").map_or(0, |i| i + 1);
        let mut assign = self.gpu_assign_descriptor(drs);
        assign.section = list.get(at.saturating_sub(1)).map(|d| d.section.clone()).unwrap_or_default();
        list.insert(at, assign);
        list
    }
}

fn drs_error(code: NvApiStatus, call: &str) -> BackendError {
    BackendError::DriverError { code, message: format!("{call} failed") }
}

/// One DRS session with the settings database loaded and the Global (base) profile open.
/// Loading the database is the slow part (~130 ms), so each operation opens one session and does
/// all its reads and writes in it. Dropping it closes the session.
struct DrsSession<'a> {
    rt: &'a NvRuntime,
    session: NvDrsSessionHandle,
    profile: NvDrsProfileHandle,
}

impl<'a> DrsSession<'a> {
    fn open(rt: &'a NvRuntime) -> Result<Self, BackendError> {
        let (Some(create), Some(load), Some(base_prof)) =
            (rt.fn_drs_create, rt.fn_drs_load, rt.fn_drs_base_profile)
        else {
            return Err(BackendError::Unsupported("NVAPI DRS".into()));
        };
        let mut session: NvDrsSessionHandle = std::ptr::null_mut();
        let st = unsafe { create(&mut session) };
        if st != NVAPI_OK || session.is_null() {
            return Err(drs_error(st, "NvAPI_DRS_CreateSession"));
        }
        let mut drs = Self { rt, session, profile: std::ptr::null_mut() };
        let st = unsafe { load(session) };
        if st != NVAPI_OK {
            return Err(drs_error(st, "NvAPI_DRS_LoadSettings"));
        }
        let st = unsafe { base_prof(session, &mut drs.profile) };
        if st != NVAPI_OK {
            return Err(drs_error(st, "NvAPI_DRS_GetBaseProfile"));
        }
        Ok(drs)
    }

    /// One Global-profile setting; `None` when the key is not set.
    fn get(&self, drs_id: u32) -> Option<Box<NvDrsSetting>> {
        let get_fn = self.rt.fn_drs_get_setting?;
        let mut setting = Box::new(NvDrsSetting::new_dword(drs_id, 0));
        (unsafe { get_fn(self.session, self.profile, drs_id, setting.as_mut(), &mut 0) } == NVAPI_OK)
            .then_some(setting)
    }

    /// Refreshes every cached setting, so changes made in NVIDIA App or Control Panel show up.
    fn sync_cache(&self, cache: &mut BTreeMap<String, SettingValue>) {
        let read = |id: u32| self.get(id).map(|s| s.current_dword());
        let keys: Vec<String> = cache.keys().cloned().collect();
        for key in keys {
            if let Some(value) = drs_read(&key, &read) {
                cache.insert(key, value);
            }
        }
    }

    /// Sets the settings in this session and saves them to the driver once.
    fn write(&self, mut settings: Vec<Box<NvDrsSetting>>) -> Result<(), BackendError> {
        let set_fn = self
            .rt
            .fn_drs_set_setting
            .ok_or_else(|| BackendError::Unsupported("NVAPI DRS".into()))?;
        for setting in settings.iter_mut() {
            let drs_id = setting.setting_id;
            let st = unsafe { set_fn(self.session, self.profile, setting.as_mut(), 0, 0) };
            if st == NVAPI_INVALID_USER_PRIVILEGE {
                return Err(BackendError::AccessDenied(format!("NVIDIA DRS setting 0x{drs_id:08X}")));
            }
            if st != NVAPI_OK {
                return Err(drs_error(st, &format!("NvAPI_DRS_SetSetting(0x{drs_id:08X})")));
            }
        }
        self.save()
    }

    fn save(&self) -> Result<(), BackendError> {
        let save = self.rt.fn_drs_save.ok_or_else(|| BackendError::Unsupported("NVAPI DRS".into()))?;
        match unsafe { save(self.session) } {
            NVAPI_OK => Ok(()),
            st if st == -104 || st == NVAPI_INVALID_USER_PRIVILEGE => {
                Err(BackendError::AccessDenied("NVIDIA DRS SaveSettings".into()))
            }
            st => Err(drs_error(st, "NvAPI_DRS_SaveSettings")),
        }
    }

    /// Restores every profile to driver defaults and saves.
    fn restore_all(&self) -> Result<(), BackendError> {
        let restore = self
            .rt
            .fn_drs_restore_all
            .ok_or_else(|| BackendError::Unsupported("NVAPI DRS".into()))?;
        let st = unsafe { restore(self.session) };
        if st != NVAPI_OK {
            return Err(drs_error(st, "NvAPI_DRS_RestoreAllDefaults"));
        }
        self.save()
    }
}

impl Drop for DrsSession<'_> {
    fn drop(&mut self) {
        if let Some(destroy) = self.rt.fn_drs_destroy {
            unsafe {
                let _ = destroy(self.session);
            }
        }
    }
}
impl GpuBackend for NvidiaBackend {
    fn vendor(&self) -> Vendor {
        Vendor::Nvidia
    }

    fn enumerate_adapters(&self) -> Result<Vec<GpuAdapterInfo>, BackendError> {
        let rt = self.runtime.lock().unwrap();
        let driver_version = if let Some(ver_fn) = rt.fn_get_driver_ver {
            let mut ver = 0u32;
            let mut branch = [0u8; NVAPI_SHORT_STRING_MAX];
            if unsafe { ver_fn(&mut ver, branch.as_mut_ptr()) } == NVAPI_OK {
                format_nv_driver_version(ver)
            } else {
                "Unknown".into()
            }
        } else {
            "Unknown".into()
        };

        let mut out = Vec::new();
        for (idx, &handle) in rt.gpu_handles.iter().enumerate() {
            let mut name = self.gpu_name.clone();
            if let Some(name_fn) = rt.fn_gpu_full_name {
                let mut buf = [0u8; NVAPI_SHORT_STRING_MAX];
                if unsafe { name_fn(handle, buf.as_mut_ptr()) } == NVAPI_OK {
                    let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                    let s = String::from_utf8_lossy(&buf[..nul]).trim().to_string();
                    if !s.is_empty() {
                        name = s;
                    }
                }
            }
            out.push(GpuAdapterInfo {
                id: GpuId(format!("nvidia:{idx}")),
                vendor: Vendor::Nvidia,
                name,
                role: if self.is_laptop {
                    GpuRole::Discrete
                } else {
                    GpuRole::Primary
                },
                driver_version: driver_version.clone(),
                dedicated_vram_mb: 0,
                pci_vendor_id: 0x10DE,
                pci_device_id: 0,
                luid_low: 0,
                luid_high: 0,
                capabilities: GpuCapabilities {
                    color: true,
                    wire_format: true,
                    scaling: true,
                    sharpness: false,
                    lace: false,
                    vrr: true,
                    mux: self.is_laptop,
                    spanning: true,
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
            .unwrap_or_default();

        let rt = self.runtime.lock().unwrap();
        if let Some(get_dvc) = rt.fn_get_dvc {
            if let Some(h_disp) = Self::display_handle(&rt, &display.device_name) {
                let mut dvc = NvDisplayDvcInfoEx::default();
                if unsafe { get_dvc(h_disp, 0, &mut dvc) } == NVAPI_OK {
                    let span = (dvc.max_level - dvc.min_level).max(1) as f32;
                    color.vibrance_or_saturation =
                        (((dvc.current_level - dvc.min_level) as f32) * 100.0 / span)
                            .clamp(0.0, 100.0);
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
        if let (Some(get_dvc), Some(set_dvc)) = (rt.fn_get_dvc, rt.fn_set_dvc) {
            if let Some(h_disp) = Self::display_handle(&rt, &display.device_name) {
                let mut dvc = NvDisplayDvcInfoEx::default();
                if unsafe { get_dvc(h_disp, 0, &mut dvc) } == NVAPI_OK {
                    let span = (dvc.max_level - dvc.min_level).max(1) as f32;
                    dvc.current_level = dvc.min_level
                        + ((settings.vibrance_or_saturation.clamp(0.0, 100.0) / 100.0) * span)
                            .round() as i32;
                    let _ = unsafe { set_dvc(h_disp, 0, &mut dvc) };
                }
            }
        }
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
        let rt = self.runtime.lock().unwrap();
        let drs = DrsSession::open(&rt).ok();
        Ok(DisplayModeSettings {
            width: display.width,
            height: display.height,
            refresh_hz: display.refresh_hz,
            scaling: ScalingMode::AspectRatio,
            vrr_enabled: vrr_on(drs.as_ref()),
            sharpness: None,
        })
    }

    fn set_display(
        &self,
        _adapter: &GpuId,
        _display: &DisplayOutputInfo,
        settings: &DisplayModeSettings,
    ) -> Result<(), BackendError> {
        let rt = self.runtime.lock().unwrap();
        let drs = DrsSession::open(&rt).ok();
        if settings.vrr_enabled != vrr_on(drs.as_ref()) {
            let drs = drs.ok_or_else(|| BackendError::Unsupported("NVAPI DRS".into()))?;
            drs.write(vec![Box::new(NvDrsSetting::new_dword(DRS_VRR_MODE, u32::from(settings.vrr_enabled)))])?;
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
                "NVIDIA Mosaic/Surround requires at least 2 displays".into(),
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
        _adapter: &GpuId,
    ) -> Result<Vec<SettingDescriptor>, BackendError> {
        let rt = self.runtime.lock().unwrap();
        let drs = DrsSession::open(&rt).ok();
        Ok(self.list_3d_in(drs.as_ref()))
    }

    fn apply_3d_setting(
        &self,
        _adapter: &GpuId,
        setting_id: &str,
        value: &SettingValue,
    ) -> Result<Vec<SettingDescriptor>, BackendError> {
        let rt = self.runtime.lock().unwrap();
        let drs = DrsSession::open(&rt)?;
        let writes = if setting_id == GPU_ASSIGN {
            let (Some(id), SettingValue::Bool(assigned)) = (&self.cuda_gpu_id, value) else {
                return Err(BackendError::Unsupported(setting_id.into()));
            };
            let excluded = if *assigned { "none" } else { id.as_str() };
            vec![Box::new(NvDrsSetting::new_string(DRS_CUDA_EXCLUDED_GPUS, excluded))]
        } else {
            // Linked writes (DLSS overrides, AF clamping LOD bias) depend on the current values.
            let mut cache = self.settings_cache.lock().unwrap();
            drs.sync_cache(&mut cache);
            drs_writes(setting_id, value, &cache)
                .ok_or_else(|| BackendError::Unsupported(setting_id.into()))?
                .into_iter()
                .map(|(id, v)| Box::new(NvDrsSetting::new_dword(id, v)))
                .collect()
        };
        drs.write(writes)?;
        // Read back in the same session: linked keys show without loading the database again.
        Ok(self.list_3d_in(Some(&drs)))
    }

    fn restore_3d_defaults(
        &self,
        _adapter: &GpuId,
    ) -> Result<Vec<SettingDescriptor>, BackendError> {
        let rt = self.runtime.lock().unwrap();
        let drs = DrsSession::open(&rt)?;
        drs.restore_all()?;
        *self.settings_cache.lock().unwrap() = default_nvidia_values(&self.gpu_name);
        Ok(self.list_3d_in(Some(&drs)))
    }

    /// NVCP's video color and image settings, kept in the registry (see `video`).
    fn list_video_settings(&self, _adapter: &GpuId) -> Result<Vec<SettingDescriptor>, BackendError> {
        let Some(reg) = &self.video else {
            return Ok(Vec::new());
        };
        let dfps = Self::video_dfps(&self.runtime.lock().unwrap());
        Ok(self.list_video_in(reg, &dfps))
    }

    /// Per-display values go to every display the NVIDIA GPU drives.
    fn apply_video_setting(
        &self,
        _adapter: &GpuId,
        setting_id: &str,
        value: &SettingValue,
    ) -> Result<Vec<SettingDescriptor>, BackendError> {
        let reg = self.video.as_ref().ok_or_else(|| BackendError::Unsupported(setting_id.into()))?;
        let dfps = Self::video_dfps(&self.runtime.lock().unwrap());
        let values = video::writes(setting_id, value, &dfps, &|name| reg.read(name))
            .ok_or_else(|| BackendError::Unsupported(setting_id.into()))?;
        reg.write(&values)?;
        Ok(self.list_video_in(reg, &dfps))
    }
}

/// VRR as the driver holds it; an absent key means the default, VRR_MODE_FULLSCREEN_ONLY (on).
fn vrr_on(drs: Option<&DrsSession>) -> bool {
    drs.and_then(|d| d.get(DRS_VRR_MODE)).is_none_or(|s| s.current_dword() != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoke_nvidia_nvapi_read_only() {
        match NvidiaBackend::try_load() {
            Ok(backend) => {
                let adapters = backend.enumerate_adapters().expect("NVAPI enumerate");
                assert!(!adapters.is_empty());
                let list_3d = backend
                    .list_3d_settings(&adapters[0].id)
                    .unwrap();
                assert!(list_3d.len() >= 17);
                assert!(list_3d.iter().any(|d| d.id == GPU_ASSIGN));
                let video = backend.list_video_settings(&adapters[0].id).unwrap();
                if backend.video.is_some() {
                    assert!(video.iter().any(|d| d.id == video::ID_SUPER_RESOLUTION));
                }
            }
            Err(BackendError::DllNotFound(_)) => {}
            Err(e) => panic!("Unexpected NVIDIA NVAPI error: {e}"),
        }
    }

    /// Unticks and reticks GPU App Assignment on the live driver (leaves it assigned).
    #[test]
    #[ignore]
    fn gpu_assign_round_trips_live() {
        let backend = NvidiaBackend::try_load().unwrap();
        let gpu = &backend.enumerate_adapters().unwrap()[0].id;
        let read = |b: &NvidiaBackend| {
            let list = b.list_3d_settings(gpu).unwrap();
            list.into_iter().find(|d| d.id == GPU_ASSIGN).unwrap().value
        };
        println!("id = {:?}", backend.cuda_gpu_id);
        for on in [false, true] {
            let written = backend
                .apply_3d_setting(gpu, GPU_ASSIGN, &SettingValue::Bool(on))
                .unwrap();
            let rt = backend.runtime.lock().unwrap();
            let drs = DrsSession::open(&rt).unwrap();
            println!("{on}: {:?}", drs.get(DRS_CUDA_EXCLUDED_GPUS).map(|s| s.current_string()));
            drop(drs);
            drop(rt);
            let returned = written.into_iter().find(|d| d.id == GPU_ASSIGN).unwrap().value;
            assert_eq!(returned, SettingValue::Bool(on));
            assert_eq!(read(&backend), SettingValue::Bool(on));
        }
    }
}
