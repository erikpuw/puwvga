use puwvga_amd::AmdBackend;
use puwvga_core::{
    BackendError, ColorSettings, DisplayModeSettings, DisplayOutputInfo, GpuAdapterInfo,
    GpuBackend, GpuCapabilities, GpuId, GpuRole, Language, MuxMode, PresetBundle, PresetStore,
    ScalingMode, SettingDescriptor, SettingScope, SettingValue, SpanningConfig, SpanningLayout,
    ThemePreference, Vendor,
};
use puwvga_intel::IntelBackend;
use puwvga_nvidia::dds::{Dds, MUX_DGPU, MUX_IGPU};
use puwvga_nvidia::NvidiaBackend;
use puwvga_win32::{
    apply_display_mode, apply_gamma_ramp, enumerate_active_displays, enumerate_dxgi_adapters,
    get_display_scaling, is_apply_on_startup_enabled, is_windows_dark_mode, list_supported_modes,
    read_gamma_ramp_estimate, read_nvidia_mux_state, set_apply_on_startup, set_display_scaling,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    Color,
    Display,
    Graphics,
    Settings,
}

#[derive(Debug, Clone)]
pub struct PendingDisplayRevert {
    pub deadline: Instant,
    pub kind: RevertKind,
}

#[derive(Debug, Clone)]
pub enum RevertKind {
    Mode {
        device_name: String,
        prev_width: u32,
        prev_height: u32,
        prev_hz: u32,
    },
    Spanning {
        gpu_id: GpuId,
    },
}

pub struct AppState {
    pub page: Page,
    pub language: Language,
    pub theme: ThemePreference,
    pub system_dark: bool,
    pub preset_path: PathBuf,
    /// False when an installer's uninstaller sits next to the exe (setup build).
    pub portable: bool,

    pub adapters: Vec<GpuAdapterInfo>,
    pub displays: Vec<DisplayOutputInfo>,
    pub selected_gpu_idx: usize,
    pub selected_display_idx: usize,

    pub backends: BTreeMap<Vendor, Arc<dyn GpuBackend>>,

    // Cached per-GPU & per-display editable state
    pub color_by_display: BTreeMap<String, ColorSettings>,
    pub modes_by_device: BTreeMap<String, Vec<(u32, u32, u32)>>,
    pub display_settings_by_id: BTreeMap<String, DisplayModeSettings>,
    pub spanning_by_gpu: BTreeMap<GpuId, SpanningConfig>,

    // Vendor-native 3D & Video descriptors for selected GPU + persistent overrides
    pub gfx_scope: SettingScope,
    pub per_app_name: String,
    pub show_legacy_nv: bool,
    pub settings_3d: Vec<SettingDescriptor>,
    pub settings_video: Vec<SettingDescriptor>,
    pub saved_3d: BTreeMap<String, SettingValue>,
    pub saved_video: BTreeMap<String, SettingValue>,

    // Safety & feedback
    pub pending_revert: Option<PendingDisplayRevert>,
    pub toast: Option<(String, Instant)>,
    pub needs_admin_banner: bool,
    pub startup_task_enabled: bool,
    /// NVIDIA "Manage Display mode" as persisted by the driver; `None` without NVIDIA hybrid graphics.
    pub mux_mode: Option<MuxMode>,
    /// Driver NvXDCore DDS bridge (NVDisplay.Container); `None` when it is unavailable
    /// (switching then falls back to opening NVIDIA Control Panel).
    pub dds: Option<Dds>,
    /// A MUX switch moves the panel between GPUs a moment later; re-scan hardware then.
    pub mux_refresh_at: Option<Instant>,
}

fn mux_mode_from(automatic: bool, mux: u32) -> MuxMode {
    match (automatic, mux) {
        (true, _) => MuxMode::Automatic,
        (false, MUX_DGPU) => MuxMode::DiscreteGpuOnly,
        _ => MuxMode::HybridOptimus,
    }
}

impl AppState {
    pub fn new() -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        let appdata_dir = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| exe_dir.clone());
        let preset_path = PresetStore::resolve_path(&exe_dir, &appdata_dir);
        let portable = !["puwvga-uninstall.exe", "unins000.exe"]
            .iter()
            .any(|f| exe_dir.join(f).is_file());

        let loaded = PresetStore::load(&preset_path).unwrap_or_default();

        let mut state = Self {
            page: Page::Dashboard,
            language: loaded.language,
            theme: loaded.theme,
            system_dark: is_windows_dark_mode(),
            preset_path,
            portable,
            adapters: Vec::new(),
            displays: Vec::new(),
            selected_gpu_idx: 0,
            selected_display_idx: 0,
            backends: BTreeMap::new(),
            color_by_display: loaded.display_colors,
            modes_by_device: BTreeMap::new(),
            display_settings_by_id: loaded.display_modes,
            spanning_by_gpu: BTreeMap::new(),
            gfx_scope: SettingScope::Global,
            per_app_name: "cs2.exe".into(),
            show_legacy_nv: false,
            settings_3d: Vec::new(),
            settings_video: Vec::new(),
            saved_3d: loaded.settings_3d,
            saved_video: loaded.settings_video,
            pending_revert: None,
            toast: None,
            needs_admin_banner: false,
            startup_task_enabled: is_apply_on_startup_enabled(),
            mux_mode: None,
            dds: Dds::load(),
            mux_refresh_at: None,
        };

        state.init_backends();
        state.refresh_hardware();
        state
    }

    pub fn set_startup_task(&mut self, enabled: bool) {
        let Ok(exe) = std::env::current_exe() else {
            self.set_toast("Không xác định được đường dẫn puwvga.exe");
            return;
        };
        match set_apply_on_startup(enabled, &exe) {
            Ok(()) => {
                self.startup_task_enabled = enabled;
                let msg = match (self.language, enabled) {
                    (Language::Vi, true) => {
                        "Đã bật tự áp màu cùng Windows (Task Scheduler: Logon & Unlock)"
                    }
                    (Language::Vi, false) => "Đã tắt tự áp màu khi khởi động Windows",
                    (Language::En, true) => {
                        "Enabled auto-apply with Windows (Task Scheduler: Logon & Unlock)"
                    }
                    (Language::En, false) => "Disabled auto-apply on Windows startup",
                };
                self.set_toast(msg);
            }
            Err(e) => {
                self.startup_task_enabled = is_apply_on_startup_enabled();
                self.set_toast(format!("Task Scheduler error: {e}"));
            }
        }
    }

    fn init_backends(&mut self) {
        if let Ok(intel) = IntelBackend::try_load() {
            self.backends.insert(Vendor::Intel, Arc::new(intel));
        }
        if let Ok(nv) = NvidiaBackend::try_load() {
            self.backends.insert(Vendor::Nvidia, Arc::new(nv));
        }
        if let Ok(amd) = AmdBackend::try_load() {
            self.backends.insert(Vendor::Amd, Arc::new(amd));
        }
    }

    fn read_mux_mode(&self) -> Option<MuxMode> {
        self.dds
            .as_ref()
            .and_then(Dds::state)
            .map(|s| mux_mode_from(s.automatic, s.mux))
            .or_else(|| read_nvidia_mux_state().map(|(state, automatic)| mux_mode_from(automatic, state)))
    }

    /// Switches NVIDIA Display Mode the way NVIDIA Control Panel's Apply does. Returns `false` when
    /// the driver's NvXDCore is unavailable, so the caller can fall back to NVIDIA Control Panel.
    pub fn set_mux_mode(&mut self, mode: MuxMode) -> bool {
        let Some(dds) = &self.dds else {
            return false;
        };
        let current = dds.state().map_or(MUX_IGPU, |s| s.mux);
        let (automatic, mux) = match mode {
            MuxMode::Automatic => (true, current),
            MuxMode::HybridOptimus => (false, MUX_IGPU),
            MuxMode::DiscreteGpuOnly => (false, MUX_DGPU),
        };
        let res = dds.set(automatic, mux);
        if res.is_ok() {
            self.mux_mode = Some(mode);
            self.mux_refresh_at = Some(Instant::now() + Duration::from_secs(2));
        }
        let msg = if self.language == Language::Vi { "Đã chuyển Display Mode" } else { "Display Mode switched" };
        self.handle_backend_result(res, msg);
        true
    }

    /// Re-reads hardware when the display topology changed while the app was in the background
    /// (e.g. a MUX switch moved the panel to the other GPU), which also re-applies saved colors.
    pub fn refresh_if_topology_changed(&mut self) {
        let ids = |v: &[DisplayOutputInfo]| v.iter().map(|d| d.id.clone()).collect::<Vec<_>>();
        let live = enumerate_active_displays().unwrap_or_default();
        if ids(&live) != ids(&self.displays) || self.read_mux_mode() != self.mux_mode {
            self.refresh_hardware();
        }
    }

    /// Reads static GPU & display topology once on startup or explicit refresh (zero background polling).
    pub fn refresh_hardware(&mut self) {
        self.system_dark = is_windows_dark_mode();
        self.mux_mode = self.read_mux_mode();
        self.displays = enumerate_active_displays().unwrap_or_default();

        let dxgi_list = enumerate_dxgi_adapters().unwrap_or_default();
        let multi_gpu = dxgi_list.len() > 1;

        let mut adapters = Vec::new();
        for (idx, d) in dxgi_list.iter().enumerate() {
            let vendor_info = self
                .backends
                .get(&d.vendor)
                .and_then(|b| b.enumerate_adapters().ok())
                .and_then(|v| v.into_iter().next());

            let role = if !multi_gpu {
                GpuRole::Primary
            } else if d.dedicated_vram_mb >= 2048 || d.vendor == Vendor::Nvidia {
                GpuRole::Discrete
            } else {
                GpuRole::Integrated
            };

            let (driver_version, driver_api, capabilities) = if let Some(vi) = vendor_info {
                (vi.driver_version, vi.driver_api, vi.capabilities)
            } else {
                (
                    "Windows DCH".into(),
                    match d.vendor {
                        Vendor::Intel => "DXGI (ControlLib unavailable)".into(),
                        Vendor::Nvidia => "DXGI (nvapi64 unavailable)".into(),
                        Vendor::Amd => "DXGI (atiadlxx unavailable)".into(),
                    },
                    GpuCapabilities {
                        color: true,
                        ..Default::default()
                    },
                )
            };

            adapters.push(GpuAdapterInfo {
                id: GpuId(format!("{}:{idx}", d.vendor.display_name().to_lowercase())),
                vendor: d.vendor,
                name: d.name.clone(),
                role,
                driver_version,
                driver_api,
                dedicated_vram_mb: d.dedicated_vram_mb,
                pci_vendor_id: d.pci_vendor_id,
                pci_device_id: d.pci_device_id,
                luid_low: d.luid_low,
                luid_high: d.luid_high,
                capabilities,
            });
        }

        self.adapters = adapters;
        if self.selected_gpu_idx >= self.adapters.len() {
            self.selected_gpu_idx = 0;
        }
        if self.selected_display_idx >= self.displays.len() {
            self.selected_display_idx = 0;
        }

        // Populate modes & initial color/display states
        let displays_snapshot = self.displays.clone();
        for disp in &displays_snapshot {
            let modes = list_supported_modes(&disp.device_name);
            self.modes_by_device.insert(disp.device_name.clone(), modes);
            let ds = self.read_display_settings(disp);
            self.display_settings_by_id.insert(disp.id.clone(), ds);

            // Colors follow the physical panel. Presets written before panel keys existed used the
            // GPU-specific id or the GDI name; migrate them once and drop the stale keys.
            let saved_color = [&disp.panel_key, &disp.id, &disp.device_name]
                .into_iter()
                .find_map(|k| self.color_by_display.get(k).cloned());
            self.color_by_display.remove(&disp.id);
            self.color_by_display.remove(&disp.device_name);

            if let Some(color) = saved_color {
                self.color_by_display
                    .insert(disp.panel_key.clone(), color.clone());
                let _ = apply_gamma_ramp(
                    &disp.device_name,
                    color.brightness,
                    color.contrast,
                    color.gamma,
                );
                if let Some(gpu) = self.owner_gpu_for_display(disp).cloned() {
                    if let Some(backend) = self.backends.get(&gpu.vendor) {
                        let _ = backend.set_color(&gpu.id, disp, &color);
                    }
                }
            } else {
                let mut initial = if let Some(gpu) = self.owner_gpu_for_display(disp) {
                    self.backends
                        .get(&gpu.vendor)
                        .and_then(|b| b.get_color(&gpu.id, disp).ok())
                        .unwrap_or_default()
                } else {
                    ColorSettings::default()
                };
                if let Some((b, c, g)) = read_gamma_ramp_estimate(&disp.device_name) {
                    initial.brightness = b;
                    initial.contrast = c;
                    initial.gamma = g;
                }
                self.color_by_display.insert(disp.panel_key.clone(), initial);
            }
        }

        for gpu in &self.adapters {
            let attached: Vec<String> = self
                .displays_for_gpu(gpu)
                .into_iter()
                .map(|d| d.id.clone())
                .collect();
            self.spanning_by_gpu
                .entry(gpu.id.clone())
                .or_insert(SpanningConfig {
                    enabled: false,
                    layout: SpanningLayout::Horizontal1x2,
                    display_ids: attached,
                    bezel: Default::default(),
                });
        }

        self.reload_active_graphics_settings();
    }

    pub fn is_dark(&self) -> bool {
        match self.theme {
            ThemePreference::System => self.system_dark,
            ThemePreference::Dark => true,
            ThemePreference::Light => false,
        }
    }

    pub fn active_gpu(&self) -> Option<&GpuAdapterInfo> {
        self.adapters.get(self.selected_gpu_idx)
    }

    pub fn owner_gpu_for_display<'a>(
        &'a self,
        disp: &DisplayOutputInfo,
    ) -> Option<&'a GpuAdapterInfo> {
        self.adapters
            .iter()
            .find(|g| g.luid_low == disp.adapter_luid_low && g.luid_high == disp.adapter_luid_high)
            .or_else(|| self.adapters.first())
    }

    pub fn displays_for_gpu<'a>(&'a self, gpu: &GpuAdapterInfo) -> Vec<&'a DisplayOutputInfo> {
        self.displays
            .iter()
            .filter(|d| d.adapter_luid_low == gpu.luid_low && d.adapter_luid_high == gpu.luid_high)
            .collect()
    }

    /// Live display state: vendor fields from the backend, non-Intel scaling from Windows CCD.
    pub fn read_display_settings(&self, disp: &DisplayOutputInfo) -> DisplayModeSettings {
        let gpu = self.owner_gpu_for_display(disp);
        let mut ds = gpu
            .and_then(|g| self.backends.get(&g.vendor).and_then(|b| b.get_display(&g.id, disp).ok()))
            .unwrap_or(DisplayModeSettings {
                width: disp.width,
                height: disp.height,
                refresh_hz: disp.refresh_hz,
                scaling: ScalingMode::AspectRatio,
                vrr_enabled: false,
                sharpness: None,
            });
        if gpu.map(|g| g.vendor) != Some(Vendor::Intel) {
            if let Some(scaling) = get_display_scaling(&disp.device_name) {
                ds.scaling = scaling;
            }
        }
        ds
    }

    /// Applies a Display page change; on failure the page falls back to what the hardware reports.
    pub fn apply_display_settings(
        &mut self,
        gpu: &GpuAdapterInfo,
        disp: &DisplayOutputInfo,
        prev: &DisplayModeSettings,
        next: &DisplayModeSettings,
    ) {
        let mut res = Ok(());
        if gpu.vendor != Vendor::Intel && next.scaling != prev.scaling {
            res = set_display_scaling(&disp.device_name, next.scaling);
        }
        if res.is_ok() {
            if let Some(backend) = self.backends.get(&gpu.vendor).cloned() {
                res = backend.set_display(&gpu.id, disp, next);
            }
        }
        if res.is_err() {
            let live = self.read_display_settings(disp);
            self.display_settings_by_id.insert(disp.id.clone(), live);
        }
        let msg = if self.language == Language::Vi {
            "Đã áp dụng thiết lập hiển thị"
        } else {
            "Display settings applied"
        };
        self.handle_backend_result(res, msg);
    }

    pub fn select_gpu(&mut self, idx: usize) {
        if idx < self.adapters.len() && idx != self.selected_gpu_idx {
            self.selected_gpu_idx = idx;
            self.reload_active_graphics_settings();
        }
    }

    pub fn reload_active_graphics_settings(&mut self) {
        self.settings_3d.clear();
        self.settings_video.clear();
        let Some(gpu) = self.active_gpu().cloned() else {
            return;
        };
        if let Some(backend) = self.backends.get(&gpu.vendor) {
            // The driver is the source of truth: values changed in the vendor's own app show up.
            if let Ok(s3d) = backend.list_3d_settings(&gpu.id, &self.gfx_scope) {
                self.settings_3d = s3d;
            }
            if let Ok(svid) = backend.list_video_settings(&gpu.id) {
                self.settings_video = svid;
            }
        }
    }

    /// Writes the preset's 3D and video values to the active GPU, for the settings it lists.
    fn push_saved_graphics_settings(&mut self) {
        let Some(gpu) = self.active_gpu().cloned() else {
            return;
        };
        let Some(backend) = self.backends.get(&gpu.vendor).cloned() else {
            return;
        };
        for (id, val) in &self.saved_3d {
            if self.settings_3d.iter().any(|d| &d.id == id && d.supported) {
                let _ = backend.apply_3d_setting(&gpu.id, &self.gfx_scope, id, val);
            }
        }
        for (id, val) in &self.saved_video {
            if self.settings_video.iter().any(|d| &d.id == id && d.supported) {
                let _ = backend.apply_video_setting(&gpu.id, id, val);
            }
        }
    }

    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now() + Duration::from_secs(2)));
    }

    pub fn handle_backend_result(&mut self, res: Result<(), BackendError>, ok_msg: &str) {
        match res {
            Ok(()) => self.set_toast(ok_msg),
            Err(BackendError::AccessDenied(what)) => {
                self.needs_admin_banner = true;
                self.set_toast(format!("Cần quyền Administrator: {what}"));
            }
            Err(e) => self.set_toast(format!("{e}")),
        }
    }

    pub fn apply_mode_with_revert(
        &mut self,
        device_name: &str,
        prev: (u32, u32, u32),
        next: (u32, u32, u32),
    ) {
        let res = apply_display_mode(device_name, next.0, next.1, next.2);
        match res {
            Ok(()) => {
                self.pending_revert = Some(PendingDisplayRevert {
                    deadline: Instant::now() + Duration::from_secs(15),
                    kind: RevertKind::Mode {
                        device_name: device_name.to_string(),
                        prev_width: prev.0,
                        prev_height: prev.1,
                        prev_hz: prev.2,
                    },
                });
                self.refresh_hardware();
            }
            Err(e) => self.set_toast(format!("{e}")),
        }
    }

    pub fn apply_spanning_with_revert(&mut self, gpu_id: GpuId, vendor: Vendor, cfg: SpanningConfig) {
        if let Some(backend) = self.backends.get(&vendor).cloned() {
            let res = backend.apply_spanning(&gpu_id, &cfg);
            if res.is_ok() {
                self.spanning_by_gpu.insert(gpu_id.clone(), cfg);
                self.pending_revert = Some(PendingDisplayRevert {
                    deadline: Instant::now() + Duration::from_secs(15),
                    kind: RevertKind::Spanning { gpu_id },
                });
            }
            self.handle_backend_result(
                res,
                "Đã bật ghép màn hình (tự hoàn tác sau 15s nếu chưa xác nhận)",
            );
        }
    }

    pub fn tick_revert(&mut self) {
        let expired = self
            .pending_revert
            .as_ref()
            .is_some_and(|p| Instant::now() >= p.deadline);
        if expired {
            self.revert_pending();
        }
    }

    pub fn keep_pending(&mut self) {
        self.pending_revert = None;
        self.set_toast(match self.language {
            Language::Vi => "Đã giữ cấu hình hiển thị mới",
            Language::En => "Display configuration kept",
        });
    }

    pub fn revert_pending(&mut self) {
        let Some(pending) = self.pending_revert.take() else {
            return;
        };
        match pending.kind {
            RevertKind::Mode {
                device_name,
                prev_width,
                prev_height,
                prev_hz,
            } => {
                let _ = apply_display_mode(&device_name, prev_width, prev_height, prev_hz);
                self.refresh_hardware();
            }
            RevertKind::Spanning { gpu_id } => {
                if let Some(gpu) = self.adapters.iter().find(|g| g.id == gpu_id) {
                    if let Some(backend) = self.backends.get(&gpu.vendor) {
                        let _ = backend.disable_spanning(&gpu_id);
                    }
                }
                if let Some(cfg) = self.spanning_by_gpu.get_mut(&gpu_id) {
                    cfg.enabled = false;
                }
            }
        }
        self.set_toast(match self.language {
            Language::Vi => "Đã hoàn tác về cấu hình hiển thị trước đó",
            Language::En => "Reverted to previous display configuration",
        });
    }

    fn current_preset_bundle(&self) -> PresetBundle {
        PresetBundle {
            language: self.language,
            theme: self.theme,
            display_colors: self.color_by_display.clone(),
            display_modes: self.display_settings_by_id.clone(),
            settings_3d: self.saved_3d.clone(),
            settings_video: self.saved_video.clone(),
        }
    }

    /// Automatically persists current settings to `puwvga.presets.json` whenever any control changes.
    pub fn edition_label(&self) -> &'static str {
        match (self.portable, self.language == Language::Vi) {
            (true, _) => "Portable",
            (false, true) => "Bản cài đặt",
            (false, false) => "Installed",
        }
    }

    pub fn auto_save_preset(&self) {
        let bundle = self.current_preset_bundle();
        let _ = PresetStore::save(&self.preset_path, &bundle);
    }

    pub fn save_preset(&mut self) {
        let bundle = self.current_preset_bundle();
        match PresetStore::save(&self.preset_path, &bundle) {
            Ok(()) => self.set_toast(format!("Đã lưu {}", self.preset_path.display())),
            Err(e) => self.set_toast(format!("Lỗi lưu preset: {e}")),
        }
    }

    pub fn apply_saved_preset(&mut self) {
        match PresetStore::load(&self.preset_path) {
            Ok(bundle) => {
                self.language = bundle.language;
                self.theme = bundle.theme;
                self.saved_3d = bundle.settings_3d;
                self.saved_video = bundle.settings_video;
                self.display_settings_by_id = bundle.display_modes;
                for (disp_id, color) in bundle.display_colors {
                    if let Some(disp) = self
                        .displays
                        .iter()
                        .find(|d| d.panel_key == disp_id || d.id == disp_id || d.device_name == disp_id)
                        .cloned()
                    {
                        let _ = apply_gamma_ramp(
                            &disp.device_name,
                            color.brightness,
                            color.contrast,
                            color.gamma,
                        );
                        if let Some(gpu) = self.owner_gpu_for_display(&disp).cloned() {
                            if let Some(backend) = self.backends.get(&gpu.vendor) {
                                let _ = backend.set_color(&gpu.id, &disp, &color);
                            }
                        }
                    }
                    self.color_by_display.insert(disp_id, color);
                }
                self.push_saved_graphics_settings();
                self.reload_active_graphics_settings();
                self.set_toast(match self.language {
                    Language::Vi => "Đã áp dụng Preset từ file JSON",
                    Language::En => "Applied Preset from JSON file",
                });
            }
            Err(e) => self.set_toast(format!("Chưa có file preset: {e}")),
        }
    }
}
