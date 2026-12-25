use crate::state::AppState;
use crate::theme::{vendor_color, Palette};
use crate::widgets::{
    fluent_slider, section_header, setting_card, setting_card_with_icon, spring_toggle, vendor_dot,
    IconKind,
};
use egui::{CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use puwvga_core::{
    tr, ColorDepth, ColorSettings, DynamicRange, OutputColorFormat, TextKey, Vendor,
};
use puwvga_win32::apply_gamma_ramp;

pub fn render(ui: &mut Ui, state: &mut AppState, p: Palette) {
    let lang = state.language;

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(tr(lang, TextKey::ColorTitle))
                    .size(21.0)
                    .strong()
                    .color(p.text_primary),
            );
            ui.label(
                RichText::new(tr(lang, TextKey::ColorSubtitle))
                    .size(12.5)
                    .color(p.text_secondary),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr(lang, TextKey::ResetDefaults)).clicked() {
                if let Some(disp) = state.displays.get(state.selected_display_idx).cloned() {
                    let def = ColorSettings::default();
                    let _ = apply_gamma_ramp(&disp.device_name, def.brightness, def.contrast, def.gamma);
                    let res = state.apply_display_color(&disp, &def);
                    state.handle_backend_result(res, lang.pick("Đã khôi phục màu mặc định", "Default colors restored"));
                    state.color_by_display.insert(disp.panel_key, def);
                    state.auto_save_preset();
                }
            }
        });
    });

    ui.add_space(10.0);

    if state.displays.is_empty() {
        return;
    }

    // Display selector strip showing owning GPU for each monitor
    let displays = state.displays.clone();
    ui.horizontal_wrapped(|ui| {
        for (idx, disp) in displays.iter().enumerate() {
            let active = idx == state.selected_display_idx;
            let owner = state.owner_gpu_for_display(disp).cloned();
            let frame = Frame::new()
                .fill(if active { p.accent_soft } else { p.bg_card })
                .stroke(Stroke::new(
                    1.0_f32,
                    if active { p.accent } else { p.border_subtle },
                ))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 8));
            let resp = frame
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            if let Some(ref g) = owner {
                                vendor_dot(ui, vendor_color(g.vendor));
                            }
                            ui.label(
                                RichText::new(&disp.friendly_name)
                                    .size(13.0)
                                    .strong()
                                    .color(p.text_primary),
                            );
                        });
                        let owner_name = owner
                            .as_ref()
                            .map(|g| g.name.as_str())
                            .unwrap_or("GPU");
                        ui.label(
                            RichText::new(format!(
                                "{} · {}×{} @ {}Hz",
                                owner_name, disp.width, disp.height, disp.refresh_hz
                            ))
                            .size(11.5)
                            .color(p.text_secondary),
                        );
                    });
                })
                .response
                .interact(egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                state.selected_display_idx = idx;
            }
        }
    });

    let disp = displays[state.selected_display_idx].clone();
    let owner = state.owner_gpu_for_display(&disp).cloned();
    let vendor = owner.as_ref().map(|g| g.vendor).unwrap_or(Vendor::Intel);
    let mut color = state
        .color_by_display
        .get(&disp.panel_key)
        .cloned()
        .unwrap_or_default();
    let mut changed = false;

    section_header(
        ui,
        p,
        &format!(
            "{} · {}",
            lang.pick("Điều chỉnh hình ảnh", "Color Adjustments"),
            owner.as_ref().map(|g| g.name.as_str()).unwrap_or("GPU")
        ),
    );

    let mut gamma_live_changed = false;

    setting_card_with_icon(
        ui,
        p,
        IconKind::Sliders,
        "Brightness",
        lang.pick("Độ sáng hiển thị đầu ra của driver", "Driver output brightness"),
        None,
        |ui| {
            let r = fluent_slider(ui, p, &mut color.brightness, 0.0..=100.0, 1.0, "%", 0);
            if r.changed() {
                gamma_live_changed = true;
            }
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                changed = true;
            }
        },
    );

    setting_card_with_icon(
        ui,
        p,
        IconKind::Sliders,
        "Contrast",
        lang.pick("Độ tương phản giữa vùng sáng và vùng tối", "Contrast ratio adjustment"),
        None,
        |ui| {
            let r = fluent_slider(ui, p, &mut color.contrast, 0.0..=100.0, 1.0, "%", 0);
            if r.changed() {
                gamma_live_changed = true;
            }
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                changed = true;
            }
        },
    );

    setting_card_with_icon(
        ui,
        p,
        IconKind::Sliders,
        "Gamma",
        lang.pick(
            "Đường cong sáng trung gian (mặc định 1.00)",
            "Mid-tone gamma curve (default 1.00)",
        ),
        None,
        |ui| {
            let r = fluent_slider(ui, p, &mut color.gamma, 0.5..=2.5, 0.05, "", 2);
            if r.changed() {
                gamma_live_changed = true;
            }
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                changed = true;
            }
        },
    );

    if gamma_live_changed {
        if state.display_uses_driver_lut(&disp) {
            let _ = state.apply_display_color(&disp, &color);
        } else {
            let _ = apply_gamma_ramp(&disp.device_name, color.brightness, color.contrast, color.gamma);
        }
    }

    setting_card_with_icon(
        ui,
        p,
        IconKind::Sliders,
        if vendor == Vendor::Nvidia {
            "Digital Vibrance"
        } else {
            "Saturation"
        },
        lang.pick("Độ rực màu sắc hiển thị", "Color saturation / vibrance intensity"),
        None,
        |ui| {
            let r = fluent_slider(
                ui,
                p,
                &mut color.vibrance_or_saturation,
                0.0..=100.0,
                1.0,
                "%",
                0,
            );
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                changed = true;
            }
        },
    );

    setting_card_with_icon(
        ui,
        p,
        IconKind::Sliders,
        "Hue",
        lang.pick("Dịch chuyển tông màu (-180° đến +180°)", "Color hue angle (-180° to +180°)"),
        None,
        |ui| {
            let r = fluent_slider(ui, p, &mut color.hue, -180.0..=180.0, 1.0, "°", 0);
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                changed = true;
            }
        },
    );

    if vendor == Vendor::Intel {
        let lace_ok = owner
            .as_ref()
            .and_then(|g| state.backends.get(&g.vendor))
            .is_some_and(|b| b.lace_available(&disp));
        let mut lace = color.lace_enabled.unwrap_or(false);
        setting_card_with_icon(
            ui,
            p,
            IconKind::Toggle,
            "Dynamic Contrast Enhancement (LACE)",
            if lace_ok {
                lang.pick(
                    "Tự cân bằng tương phản cục bộ",
                    "Intel Local Adaptive Contrast Enhancement",
                )
            } else {
                lang.pick(
                    "Màn hình hiện tại không hỗ trợ LACE",
                    "LACE is not supported on this display",
                )
            },
            None,
            |ui| {
                ui.add_enabled_ui(lace_ok, |ui| {
                    if spring_toggle(ui, p, &mut lace).changed() {
                        color.lace_enabled = Some(lace);
                        changed = true;
                    }
                });
            },
        );
    }

    if vendor == Vendor::Amd {
        let mut k = color.color_temp_kelvin.unwrap_or(6500) as f32;
        setting_card_with_icon(
            ui,
            p,
            IconKind::Sliders,
            "Color Temperature",
            lang.pick("Nhiệt độ màu (Kelvin)", "Display color temperature (Kelvin)"),
            None,
            |ui| {
                let r = fluent_slider(ui, p, &mut k, 4000.0..=10000.0, 100.0, " K", 0);
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    color.color_temp_kelvin = Some(k.round() as u32);
                    changed = true;
                }
            },
        );
    }

    section_header(
        ui,
        p,
        lang.pick("Định dạng tín hiệu màu (Wire Format)", "Output Color Format"),
    );

    let wf_caps = owner
        .as_ref()
        .and_then(|g| state.backends.get(&g.vendor))
        .and_then(|b| b.supported_wire_formats(&disp));
    let prev_wf = color.wire_format;

    let depth_label = |d: ColorDepth| match d {
        ColorDepth::Bpc6 => "6 bpc",
        ColorDepth::Bpc8 => "8 bpc",
        ColorDepth::Bpc10 => "10 bpc",
        ColorDepth::Bpc12 => "12 bpc",
    };
    let can_pick_depth = wf_caps.as_ref().is_some_and(|c| c.depths.len() > 1);
    let depth_desc = if can_pick_depth {
        lang.pick("Độ sâu màu mỗi kênh (bpc)", "Bits per color channel").to_string()
    } else if let Some(d) = wf_caps.as_ref().and_then(|c| c.depths.first().copied()) {
        lang.pick("Màn hình chỉ hỗ trợ {}", "Panel supports {} only").replace("{}", depth_label(d))
    } else {
        lang.pick(
            "Driver hiện tại chưa hỗ trợ đổi trực tiếp",
            "Direct driver change not supported on this GPU",
        )
        .to_string()
    };
    setting_card(
        ui,
        p,
        "Output Color Depth",
        &depth_desc,
        None,
        |ui| {
            ui.add_enabled_ui(can_pick_depth, |ui| {
                egui::ComboBox::from_id_salt("wf_depth")
                    .selected_text(depth_label(color.wire_format.depth))
                    .show_ui(ui, |ui| {
                        if let Some(ref caps) = wf_caps {
                            for &d in &caps.depths {
                                ui.selectable_value(&mut color.wire_format.depth, d, depth_label(d));
                            }
                        }
                    });
            });
        },
    );

    let fmt_label = |f: OutputColorFormat| match f {
        OutputColorFormat::Rgb => "RGB",
        OutputColorFormat::YCbCr444 => "YCbCr444",
        OutputColorFormat::YCbCr422 => "YCbCr422",
        OutputColorFormat::YCbCr420 => "YCbCr420",
    };
    let can_pick_fmt = wf_caps.as_ref().is_some_and(|c| c.formats.len() > 1);
    let fmt_desc = if can_pick_fmt {
        lang.pick("Không gian màu xuất ra màn hình", "Pixel format sent to display").to_string()
    } else if let Some(f) = wf_caps.as_ref().and_then(|c| c.formats.first().copied()) {
        lang.pick("Màn hình chỉ hỗ trợ {}", "Panel supports {} only").replace("{}", fmt_label(f))
    } else {
        lang.pick(
            "Driver hiện tại chưa hỗ trợ đổi trực tiếp",
            "Direct driver change not supported on this GPU",
        )
        .to_string()
    };
    setting_card(
        ui,
        p,
        "Output Color Format",
        &fmt_desc,
        None,
        |ui| {
            ui.add_enabled_ui(can_pick_fmt, |ui| {
                egui::ComboBox::from_id_salt("wf_fmt")
                    .selected_text(fmt_label(color.wire_format.format))
                    .show_ui(ui, |ui| {
                        if let Some(ref caps) = wf_caps {
                            for &f in &caps.formats {
                                ui.selectable_value(&mut color.wire_format.format, f, fmt_label(f));
                            }
                        }
                    });
            });
        },
    );

    let can_pick_range = wf_caps.as_ref().is_some_and(|c| c.dynamic_range_supported);
    setting_card(
        ui,
        p,
        "Output Dynamic Range",
        if can_pick_range {
            lang.pick(
                "Full (0–255) cho màn hình PC, Limited (16–235) cho TV",
                "Full (0-255) for monitors, Limited (16-235) for TVs",
            )
        } else {
            lang.pick(
                "Cố định Full (0–255) trên màn hình hiện tại",
                "Fixed to Full (0-255) on current display",
            )
        },
        None,
        |ui| {
            ui.add_enabled_ui(can_pick_range, |ui| {
                egui::ComboBox::from_id_salt("wf_range")
                    .selected_text(match color.wire_format.dynamic_range {
                        DynamicRange::Full => "Full (0-255)",
                        DynamicRange::Limited => "Limited (16-235)",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut color.wire_format.dynamic_range,
                            DynamicRange::Full,
                            "Full (0-255)",
                        );
                        ui.selectable_value(
                            &mut color.wire_format.dynamic_range,
                            DynamicRange::Limited,
                            "Limited (16-235)",
                        );
                    });
            });
        },
    );

    if color.wire_format != prev_wf {
        changed = true;
    }

    state
        .color_by_display
        .insert(disp.panel_key.clone(), color.clone());
    if changed {
        state.auto_save_preset();
        let res = state.apply_display_color(&disp, &color);
        state.handle_backend_result(
            res,
            lang.pick("Đã áp dụng & lưu cấu hình màu", "Applied & saved color settings"),
        );
    }
}
