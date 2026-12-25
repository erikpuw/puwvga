use puwvga_amd::AmdBackend;
use puwvga_core::{
    BackendError, ColorSettings, DisplayModeSettings, DisplayOutputInfo, GpuAdapterInfo,
    GpuBackend, GpuCapabilities, GpuId, GpuRole, Language, MuxMode, PresetBundle, PresetStore,
    ScalingMode, SettingDescriptor, SettingValue, SpanningConfig, SpanningLayout,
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
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Driver work for the 3D & Video page. An NVIDIA read or write loads the driver's whole settings
/// database (~130 ms), so these run on a worker thread and the window keeps drawing.
enum GfxOp {
    Load,
    Set3d(String, SettingValue),
    SetVideo(String, SettingValue),
    Restore3d,
}

struct GfxJob {
    seq: u64,
    gpu: GpuId,
    backend: Arc<dyn GpuBackend>,
    op: GfxOp,
    toast: bool,
}

/// The 3D and video lists a job read back; `None` for a list it did not touch.
type GfxLists = (Option<Vec<SettingDescriptor>>, Option<Vec<SettingDescriptor>>);

struct GfxDone {
    seq: u64,
    gpu: GpuId,
    op: GfxOp,
    toast: bool,
    result: Result<GfxLists, BackendError>,
}

fn run_gfx(job: GfxJob) -> GfxDone {
    let (b, g) = (&job.backend, &job.gpu);
    let result = match &job.op {
        GfxOp::Load => Ok((
            Some(b.list_3d_settings(g).unwrap_or_default()),
            Some(b.list_video_settings(g).unwrap_or_default()),
        )),
        GfxOp::Set3d(id, v) => b.apply_3d_setting(g, id, v).map(|l| (Some(l), None)),
        GfxOp::SetVideo(id, v) => b.apply_video_setting(g, id, v).map(|l| (None, Some(l))),
        GfxOp::Restore3d => b.restore_3d_defaults(g).map(|l| (Some(l), None)),
    };
    GfxDone { seq: job.seq, gpu: job.gpu, op: job.op, toast: job.toast, result }
}

/// Runs jobs in order on one thread; `repaint` wakes the window when a result is ready.
fn spawn_gfx_worker(repaint: Option<egui::Context>) -> (Sender<GfxJob>, Receiver<GfxDone>) {
    let (job_tx, job_rx) = channel::<GfxJob>();
    let (done_tx, done_rx) = channel();
    std::thread::spawn(move || {
        for job in job_rx {
            if done_tx.send(run_gfx(job)).is_err() {
                break;
            }
            if let Some(ctx) = &repaint {
                ctx.request_repaint();
            }
        }
    });
    (job_tx, done_rx)
}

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
    pub show_legacy_nv: bool,
    pub settings_3d: Vec<SettingDescriptor>,
    pub settings_video: Vec<SettingDescriptor>,
    pub saved_3d: BTreeMap<String, SettingValue>,
    pub saved_video: BTreeMap<String, SettingValue>,
    /// GPU the 3D & Video lists were read from.
    gfx_gpu: Option<GpuId>,
    gfx_tx: Sender<GfxJob>,
    gfx_rx: Receiver<GfxDone>,
    /// Sequence number of the last job sent; only its lists are shown, older ones are stale.
    gfx_sent: u64,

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

fn done_is_active(gpu: &GpuId, active: Option<&GpuAdapterInfo>) -> bool {
    active.is_some_and(|g| &g.id == gpu)
}

fn gfx_ok_message(op: &GfxOp, lang: Language) -> &'static str {
    match op {
        GfxOp::Load => "",
        GfxOp::Set3d(..) => lang.pick("Đã áp dụng & lưu cấu hình 3D", "Applied & saved 3D setting"),
        GfxOp::SetVideo(..) => lang.pick("Đã áp dụng & lưu cấu hình Video", "Applied & saved video setting"),
        GfxOp::Restore3d => lang.pick("Đã khôi phục mặc định 3D", "3D defaults restored"),
    }
}

fn mux_mode_from(automatic: bool, mux: u32) -> MuxMode {
    match (automatic, mux) {
        (true, _) => MuxMode::Automatic,
        (false, MUX_DGPU) => MuxMode::DiscreteGpuOnly,
        _ => MuxMode::HybridOptimus,
    }
}

impl AppState {
    /// `repaint` is the window's context, woken when driver work finishes; `None` without a window.
    pub fn new(repaint: Option<egui::Context>) -> Self {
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
        let (gfx_tx, gfx_rx) = spawn_gfx_worker(repaint);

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
            show_legacy_nv: false,
            settings_3d: Vec::new(),
            settings_video: Vec::new(),
            saved_3d: loaded.settings_3d,
            saved_video: loaded.settings_video,
            gfx_gpu: None,
            gfx_tx,
            gfx_rx,
            gfx_sent: 0,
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
            self.set_toast(self.language.pick(
                "Không xác định được đường dẫn puwvga.exe",
                "Could not find the path of puwvga.exe",
            ));
            return;
        };
        match set_apply_on_startup(enabled, &exe) {
            Ok(()) => {
                self.startup_task_enabled = enabled;
                let msg = if enabled {
                    self.language.pick(
                        "Đã bật tự áp màu cùng Windows (Task Scheduler: Logon & Unlock)",
                        "Enabled auto-apply with Windows (Task Scheduler: Logon & Unlock)",
                    )
                } else {
                    self.language.pick(
                        "Đã tắt tự áp màu khi khởi động Windows",
                        "Disabled auto-apply on Windows startup",
                    )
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
        let msg = self.language.pick("Đã chuyển Display Mode", "Display Mode switched");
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

            let (driver_version, capabilities) = if let Some(vi) = vendor_info {
                (vi.driver_version, vi.capabilities)
            } else {
                (
                    "Windows DCH".into(),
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
                let _ = self.apply_display_color(disp, &color);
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

    pub fn display_uses_driver_lut(&self, disp: &DisplayOutputInfo) -> bool {
        self.owner_gpu_for_display(disp)
            .and_then(|gpu| self.backends.get(&gpu.vendor))
            .is_some_and(|b| b.owns_display_lut(disp))
    }

    /// Applies color settings to `disp`, routing Brightness/Contrast/Gamma to the driver's
    /// hardware 1D LUT when supported (and neutralizing GDI gamma ramp to avoid double-apply).
    pub fn apply_display_color(
        &self,
        disp: &DisplayOutputInfo,
        color: &ColorSettings,
    ) -> Result<(), BackendError> {
        if let Some(gpu) = self.owner_gpu_for_display(disp) {
            if let Some(backend) = self.backends.get(&gpu.vendor) {
                if backend.owns_display_lut(disp) {
                    if let Some((b, c, g)) = read_gamma_ramp_estimate(&disp.device_name) {
                        if (b - 50.0).abs() > 0.5 || (c - 50.0).abs() > 0.5 || (g - 1.0).abs() > 0.02
                        {
                            let _ = apply_gamma_ramp(&disp.device_name, 50.0, 50.0, 1.0);
                        }
                    }
                    return backend.set_color(&gpu.id, disp, color);
                }
                let _ = apply_gamma_ramp(
                    &disp.device_name,
                    color.brightness,
                    color.contrast,
                    color.gamma,
                );
                return backend.set_color(&gpu.id, disp, color);
            }
        }
        apply_gamma_ramp(
            &disp.device_name,
            color.brightness,
            color.contrast,
            color.gamma,
        )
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
        let msg = self.language.pick("Đã áp dụng thiết lập hiển thị", "Display settings applied");
        self.handle_backend_result(res, msg);
    }

    pub fn select_gpu(&mut self, idx: usize) {
        if idx < self.adapters.len() && idx != self.selected_gpu_idx {
            self.selected_gpu_idx = idx;
            self.reload_active_graphics_settings();
        }
    }

    /// Reads the active GPU's 3D and video lists from the driver in the background.
    pub fn reload_active_graphics_settings(&mut self) {
        // Another GPU's lists must not stay on screen while this one loads.
        if self.gfx_gpu.as_ref() != self.active_gpu().map(|g| &g.id) {
            self.settings_3d.clear();
            self.settings_video.clear();
            self.gfx_gpu = None;
        }
        self.queue_gfx(GfxOp::Load, false);
    }

    pub fn apply_3d_setting(&mut self, id: String, value: SettingValue) {
        self.queue_gfx(GfxOp::Set3d(id, value), true);
    }

    pub fn apply_video_setting(&mut self, id: String, value: SettingValue) {
        self.queue_gfx(GfxOp::SetVideo(id, value), true);
    }

    pub fn restore_3d_defaults(&mut self) {
        self.queue_gfx(GfxOp::Restore3d, true);
    }

    fn queue_gfx(&mut self, op: GfxOp, toast: bool) {
        let Some(gpu) = self.active_gpu() else {
            return;
        };
        let Some(backend) = self.backends.get(&gpu.vendor).cloned() else {
            return;
        };
        let gpu = gpu.id.clone();
        self.gfx_sent += 1;
        let _ = self.gfx_tx.send(GfxJob { seq: self.gfx_sent, gpu, backend, op, toast });
    }

    /// Takes finished driver work: shows the lists of the latest job and reports results.
    pub fn poll_graphics(&mut self) {
        while let Ok(done) = self.gfx_rx.try_recv() {
            let active = done_is_active(&done.gpu, self.active_gpu());
            match done.result {
                Ok((s3d, svid)) => {
                    if active && done.seq == self.gfx_sent {
                        if let Some(list) = s3d {
                            self.settings_3d = list;
                        }
                        if let Some(list) = svid {
                            self.settings_video = list;
                        }
                        self.gfx_gpu = Some(done.gpu);
                    }
                    if done.toast {
                        let msg = gfx_ok_message(&done.op, self.language);
                        self.set_toast(msg);
                    }
                }
                Err(e) => {
                    self.handle_backend_result(Err(e), "");
                    // The page shows what was clicked; show what the driver really holds.
                    if active {
                        self.queue_gfx(GfxOp::Load, false);
                    }
                }
            }
        }
    }

    /// Writes the preset's 3D and video values to the active GPU, for the settings it lists.
    fn push_saved_graphics_settings(&mut self) {
        let supported = |list: &[SettingDescriptor], id: &str| list.iter().any(|d| d.id == id && d.supported);
        let mut ops = Vec::new();
        for (id, val) in &self.saved_3d {
            if supported(&self.settings_3d, id) {
                ops.push(GfxOp::Set3d(id.clone(), val.clone()));
            }
        }
        for (id, val) in &self.saved_video {
            if supported(&self.settings_video, id) {
                ops.push(GfxOp::SetVideo(id.clone(), val.clone()));
            }
        }
        for op in ops {
            self.queue_gfx(op, false);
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
                let msg = self.language.pick("Cần quyền Administrator", "Administrator rights needed");
                self.set_toast(format!("{msg}: {what}"));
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
                self.language.pick(
                    "Đã bật ghép màn hình (tự hoàn tác sau 15s nếu chưa xác nhận)",
                    "Display spanning on (reverts in 15s unless confirmed)",
                ),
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
        self.set_toast(self.language.pick("Đã giữ cấu hình hiển thị mới", "Display configuration kept"));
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
        self.set_toast(self.language.pick(
            "Đã hoàn tác về cấu hình hiển thị trước đó",
            "Reverted to previous display configuration",
        ));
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
        if self.portable {
            "Portable"
        } else {
            self.language.pick("Bản cài đặt", "Installed")
        }
    }

    pub fn auto_save_preset(&self) {
        let bundle = self.current_preset_bundle();
        let _ = PresetStore::save(&self.preset_path, &bundle);
    }

    pub fn save_preset(&mut self) {
        let bundle = self.current_preset_bundle();
        match PresetStore::save(&self.preset_path, &bundle) {
            Ok(()) => {
                let msg = self.language.pick("Đã lưu", "Saved");
                self.set_toast(format!("{msg}: {}", self.preset_path.display()));
            }
            Err(e) => {
                let msg = self.language.pick("Lỗi lưu preset", "Could not save the preset");
                self.set_toast(format!("{msg}: {e}"));
            }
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
                        let _ = self.apply_display_color(&disp, &color);
                    }
                    self.color_by_display.insert(disp_id, color);
                }
                self.push_saved_graphics_settings();
                self.reload_active_graphics_settings();
                self.set_toast(
                    self.language.pick("Đã áp dụng Preset từ file JSON", "Applied Preset from JSON file"),
                );
            }
            Err(e) => {
                let msg = self.language.pick("Chưa có file preset", "No preset file yet");
                self.set_toast(format!("{msg}: {e}"));
            }
        }
    }
}
