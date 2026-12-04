pub mod display_ccd;
pub mod dxgi;
pub mod gamma_ramp;
pub mod task_scheduler;
pub mod theme;

pub use display_ccd::{
    apply_display_mode, dedup_and_sort_modes, enumerate_active_displays, get_display_scaling,
    list_supported_modes, set_display_scaling,
};
pub use dxgi::{enumerate_dxgi_adapters, DxgiAdapter};
pub use gamma_ramp::{apply_gamma_ramp, build_gamma_ramp, read_gamma_ramp_estimate};
pub use task_scheduler::{is_apply_on_startup_enabled, set_apply_on_startup, STARTUP_TASK_NAME};
pub use theme::{
    center_process_windows, hide_process_windows, is_windows_dark_mode, open_nvidia_control_panel, read_nvidia_mux_state,
    relaunch_as_administrator,
};
