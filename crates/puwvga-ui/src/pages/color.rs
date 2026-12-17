use crate::state::AppState;
use crate::theme::{vendor_color, Palette};
use crate::widgets::{
    fluent_slider, section_header, setting_card, setting_card_with_icon, spring_toggle, vendor_dot,
    IconKind,
};
use egui::{CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use puwvga_core::{
    tr, ColorDepth, ColorSettings, DynamicRange, Language, OutputColorFormat, TextKey, Vendor,
};
use puwvga_win32::apply_gamma_ramp;

pub fn render(ui: &mut Ui, state: &mut AppState, p: Palette) {
    let lang = state.language;
    let is_vi = lang == Language::Vi;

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
                    state.handle_backend_result(res, "Đã khôi phục màu mặc định");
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
            if is_vi {
                "Điều chỉnh hình ảnh"
            } else {
                "Color Adjustments"
            },
            owner.as_ref().map(|g| g.name.as_str()).unwrap_or("GPU")
        ),
    );

    let mut gamma_live_changed = false;

    setting_card_with_icon(
        ui,
        p,
        IconKind::Sliders,
        "Brightness",
        if is_vi {
            "Độ sáng hiển thị đầu ra của driver"
        } else {
            "Driver output brightness"
        },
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
        if is_vi {
            "Độ tương phản giữa vùng sáng và vùng tối"
        } else {
            "Contrast ratio adjustment"
        },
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
        if is_vi {
            "Đường cong sáng trung gian (mặc định 1.00)"
        } else {
            "Mid-tone gamma curve (default 1.00)"
        },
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
        if is_vi {
            "Độ rực màu sắc hiển thị"
        } else {
            "Color saturation / vibrance intensity"
        },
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
        if is_vi {
            "Dịch chuyển tông màu (-180° đến +180°)"
        } else {
            "Color hue angle (-180° to +180°)"
        },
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
                if is_vi {
                    "Tự cân bằng tương phản cục bộ"
                } else {
                    "Intel Local Adaptive Contrast Enhancement"
                }
            } else if is_vi {
                "Tạm khóa khi đang dùng 1D LUT màu tùy chỉnh (đặt Brightness/Contrast/Gamma về mặc định để dùng LACE)"
            } else {
                "Locked while custom Brightness/Contrast/Gamma 1D LUT is active"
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
            if is_vi {
                "Nhiệt độ màu (Kelvin)"
            } else {
                "Display color temperature (Kelvin)"
            },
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
        if is_vi {
            "Định dạng tín hiệu màu (Wire Format)"
        } else {
            "Output Color Format"
        },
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
        if is_vi { "Độ sâu màu mỗi kênh (bpc)" } else { "Bits per color channel" }
    } else if let Some(d) = wf_caps.as_ref().and_then(|c| c.depths.first().copied()) {
        if is_vi {
            match d {
                ColorDepth::Bpc6 => "Màn hình chỉ hỗ trợ 6 bpc",
                ColorDepth::Bpc8 => "Màn hình chỉ hỗ trợ 8 bpc",
                ColorDepth::Bpc10 => "Màn hình chỉ hỗ trợ 10 bpc",
                ColorDepth::Bpc12 => "Màn hình chỉ hỗ trợ 12 bpc",
            }
        } else {
            match d {
                ColorDepth::Bpc6 => "Panel supports 6 bpc only",
                ColorDepth::Bpc8 => "Panel supports 8 bpc only",
                ColorDepth::Bpc10 => "Panel supports 10 bpc only",
                ColorDepth::Bpc12 => "Panel supports 12 bpc only",
            }
        }
    } else if is_vi {
        "Driver hiện tại chưa hỗ trợ đổi trực tiếp"
    } else {
        "Direct driver change not supported on this GPU"
    };
    setting_card(
        ui,
        p,
        "Output Color Depth",
        depth_desc,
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
        if is_vi { "Không gian màu xuất ra màn hình" } else { "Pixel format sent to display" }
    } else if let Some(f) = wf_caps.as_ref().and_then(|c| c.formats.first().copied()) {
        if is_vi {
            match f {
                OutputColorFormat::Rgb => "Màn hình chỉ hỗ trợ RGB",
                OutputColorFormat::YCbCr444 => "Màn hình chỉ hỗ trợ YCbCr444",
                OutputColorFormat::YCbCr422 => "Màn hình chỉ hỗ trợ YCbCr422",
                OutputColorFormat::YCbCr420 => "Màn hình chỉ hỗ trợ YCbCr420",
            }
        } else {
            match f {
                OutputColorFormat::Rgb => "Panel supports RGB only",
                OutputColorFormat::YCbCr444 => "Panel supports YCbCr444 only",
                OutputColorFormat::YCbCr422 => "Panel supports YCbCr422 only",
                OutputColorFormat::YCbCr420 => "Panel supports YCbCr420 only",
            }
        }
    } else if is_vi {
        "Driver hiện tại chưa hỗ trợ đổi trực tiếp"
    } else {
        "Direct driver change not supported on this GPU"
    };
    setting_card(
        ui,
        p,
        "Output Color Format",
        fmt_desc,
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
            if is_vi {
                "Full (0–255) cho màn hình PC, Limited (16–235) cho TV"
            } else {
                "Full (0-255) for monitors, Limited (16-235) for TVs"
            }
        } else if is_vi {
            "Cố định Full (0–255) trên màn hình hiện tại"
        } else {
            "Fixed to Full (0-255) on current display"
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
            if is_vi {
                "Đã áp dụng & lưu cấu hình màu"
            } else {
                "Applied & saved color settings"
            },
        );
    }
}
