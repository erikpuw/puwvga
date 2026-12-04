use crate::state::AppState;
use crate::theme::{vendor_color, Palette};
use crate::widgets::{metric_box, pill_badge, section_header, setting_card_with_icon, vendor_dot, IconKind};
use egui::{CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use puwvga_core::{tr, GpuAdapterInfo, GpuRole, Language, MuxMode, TextKey};

pub fn render(ui: &mut Ui, state: &mut AppState, p: Palette) {
    let lang = state.language;
    let is_vi = lang == Language::Vi;

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(tr(lang, TextKey::DashboardTitle))
                    .size(22.0)
                    .strong()
                    .color(p.text_primary),
            );
            ui.label(
                RichText::new(tr(lang, TextKey::DashboardSubtitle))
                    .size(12.5)
                    .color(p.text_secondary),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr(lang, TextKey::Refresh)).clicked() {
                state.refresh_hardware();
                state.set_toast(if is_vi {
                    "Đã làm mới danh sách GPU & màn hình"
                } else {
                    "Refreshed GPU & display list"
                });
            }
        });
    });

    ui.add_space(16.0);

    let adapters = state.adapters.clone();
    if adapters.is_empty() {
        setting_card_with_icon(
            ui,
            p,
            IconKind::Info,
            if is_vi {
                "Không phát hiện VGA Intel / NVIDIA / AMD"
            } else {
                "No Intel / NVIDIA / AMD GPU detected"
            },
            "",
            None,
            |_| {},
        );
        return;
    }

    // Side-by-side 2-column GPU cards (exactly like mockup on dual-GPU laptops; single wide card on 1-GPU PC)
    if adapters.len() >= 2 {
        for pair in adapters.chunks(2) {
            ui.columns(2, |cols| {
                render_gpu_panel(&mut cols[0], state, &pair[0], p, is_vi);
                if let Some(second) = pair.get(1) {
                    render_gpu_panel(&mut cols[1], state, second, p, is_vi);
                }
            });
            ui.add_space(10.0);
        }
    } else {
        render_gpu_panel(ui, state, &adapters[0], p, is_vi);
        ui.add_space(10.0);
    }

    section_header(
        ui,
        p,
        if is_vi {
            "Trạng thái nhanh"
        } else {
            "Quick Status"
        },
    );

    if adapters.len() > 1 {
        // The driver persists the Control Panel choice; without that key (no NVIDIA hybrid
        // registry), fall back to which GPU drives the displays.
        let routed_to = |role: GpuRole| {
            state
                .displays
                .iter()
                .any(|d| state.owner_gpu_for_display(d).is_some_and(|g| g.role == role))
        };
        let mode = state.mux_mode.unwrap_or(
            if routed_to(GpuRole::Discrete) && !routed_to(GpuRole::Integrated) {
                MuxMode::DiscreteGpuOnly
            } else {
                MuxMode::HybridOptimus
            },
        );
        let mut selected = mode;
        setting_card_with_icon(
            ui,
            p,
            IconKind::List,
            "Display Mode (MUX / Optimus)",
            if is_vi {
                "Chọn GPU xuất hình cho màn laptop ngay trong app.\nKhông cần NVIDIA App hay NVIDIA Control Panel."
            } else {
                "Pick which GPU drives the laptop panel right here.\nNo NVIDIA App or NVIDIA Control Panel needed."
            },
            None,
            |ui| {
                egui::ComboBox::from_id_salt("dash_mux")
                    .selected_text(mux_label(selected, is_vi))
                    .show_ui(ui, |ui| {
                        for m in [MuxMode::Automatic, MuxMode::HybridOptimus, MuxMode::DiscreteGpuOnly] {
                            ui.selectable_value(&mut selected, m, mux_label(m, is_vi));
                        }
                    });
            },
        );
        // Switches through the driver's NvXDCore; if that is unavailable, open NVIDIA Control Panel.
        if selected != mode && !state.set_mux_mode(selected) {
            state.set_toast(if !puwvga_win32::open_nvidia_control_panel() {
                if is_vi { "Không mở được NVIDIA Control Panel".to_string() } else { "Could not open NVIDIA Control Panel".to_string() }
            } else if is_vi {
                format!("Chọn \"{}\" trong Manage Display mode rồi bấm Apply", mux_label(selected, false))
            } else {
                format!("Pick \"{}\" under Manage Display mode, then Apply", mux_label(selected, false))
            });
        }
    } else if let Some(gpu) = adapters.first() {
        let disp_desc = state
            .displays
            .first()
            .map(|d| {
                format!(
                    "{} ({}×{} @ {}Hz)",
                    d.friendly_name, d.width, d.height, d.refresh_hz
                )
            })
            .unwrap_or_else(|| gpu.name.clone());
        setting_card_with_icon(
            ui,
            p,
            IconKind::Display,
            if is_vi {
                "Chế độ đơn GPU (PC)"
            } else {
                "Single GPU Mode (Desktop)"
            },
            &disp_desc,
            None,
            |ui| {
                pill_badge(ui, "Direct Output", p.accent, p.accent_soft);
            },
        );
    }
}

fn render_gpu_panel(
    ui: &mut Ui,
    state: &AppState,
    gpu: &GpuAdapterInfo,
    p: Palette,
    is_vi: bool,
) {
    let attached = state.displays_for_gpu(gpu).len();
    let vram_text = if gpu.dedicated_vram_mb >= 1024 {
        format!("{:.1} GB", gpu.dedicated_vram_mb as f64 / 1024.0)
    } else if gpu.dedicated_vram_mb > 0 {
        format!("{} MB", gpu.dedicated_vram_mb)
    } else {
        "Shared (DXGI)".into()
    };
    let pci_text = format!(
        "VEN_{:04X} · DEV_{:04X}",
        gpu.pci_vendor_id, gpu.pci_device_id
    );

    Frame::new()
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                vendor_dot(ui, vendor_color(gpu.vendor));
                ui.vertical(|ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&gpu.name)
                                .size(14.0)
                                .strong()
                                .color(p.text_primary),
                        )
                        .truncate(),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{} · {}", gpu.driver_api, gpu.driver_version))
                                .size(11.5)
                                .color(p.text_secondary),
                        )
                        .truncate(),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    pill_badge(ui, "Active", p.ok, p.ok_soft);
                });
            });

            ui.add_space(12.0);
            // 2x2 grid inside each GPU panel — matches mockup 1:1
            ui.columns(2, |cols| {
                metric_box(&mut cols[0], p, "Driver", &gpu.driver_version);
                metric_box(&mut cols[1], p, "VRAM", &vram_text);
            });
            ui.add_space(8.0);
            ui.columns(2, |cols| {
                metric_box(&mut cols[0], p, "PCI ID", &pci_text);
                metric_box(
                    &mut cols[1],
                    p,
                    if is_vi {
                        "Màn hình kết nối"
                    } else {
                        "Connected Displays"
                    },
                    &attached.to_string(),
                );
            });
        });
}

fn mux_label(mode: MuxMode, is_vi: bool) -> &'static str {
    match (mode, is_vi) {
        (MuxMode::Automatic, true) => "Chọn tự động",
        (MuxMode::Automatic, false) => "Automatic Select",
        (MuxMode::HybridOptimus, _) => "Optimus (iGPU + dGPU)",
        (MuxMode::DiscreteGpuOnly, true) => "Chỉ dùng GPU NVIDIA",
        (MuxMode::DiscreteGpuOnly, false) => "Discrete NVIDIA GPU Only",
    }
}
