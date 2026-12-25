use crate::state::AppState;
use crate::theme::Palette;
use crate::widgets::{language_picker, section_header, segmented_control, setting_card, spring_toggle};
use egui::{RichText, Ui};
use puwvga_core::{tr, TextKey, ThemePreference};

pub fn render(ui: &mut Ui, state: &mut AppState, p: Palette) {
    let lang = state.language;

    ui.label(
        RichText::new(tr(lang, TextKey::SettingsTitle))
            .size(21.0)
            .strong()
            .color(p.text_primary),
    );
    ui.label(
        RichText::new(tr(lang, TextKey::SettingsSubtitle))
            .size(12.5)
            .color(p.text_secondary),
    );
    ui.add_space(10.0);

    section_header(
        ui,
        p,
        lang.pick("Giao diện & Ngôn ngữ", "Appearance & Language"),
    );

    let mut theme_changed = false;
    setting_card(
        ui,
        p,
        tr(lang, TextKey::ThemeLabel),
        lang.pick("Theo hệ thống, tối hoặc sáng", "Follow the system, dark, or light"),
        None,
        |ui| {
            theme_changed = segmented_control(
                ui,
                p,
                &mut state.theme,
                &[
                    (ThemePreference::System, lang.pick("Hệ thống", "System")),
                    (ThemePreference::Dark, lang.pick("Tối", "Dark")),
                    (ThemePreference::Light, lang.pick("Sáng", "Light")),
                ],
            );
        },
    );

    let mut lang_changed = false;
    setting_card(
        ui,
        p,
        tr(lang, TextKey::LanguageLabel),
        lang.pick("Đổi ngay, không cần mở lại app", "Changes right away, no restart needed"),
        None,
        |ui| lang_changed = language_picker(ui, p, &mut state.language),
    );

    if theme_changed || lang_changed {
        state.auto_save_preset();
    }

    section_header(
        ui,
        p,
        lang.pick("Preset cục bộ (JSON)", "Local Presets (JSON)"),
    );

    let preset_desc = format!("{}", state.preset_path.display());
    let mut do_save = false;
    let mut do_apply = false;
    setting_card(
        ui,
        p,
        lang.pick("Lưu / Áp dụng Preset", "Save / Apply Preset"),
        &preset_desc,
        None,
        |ui| {
            if ui.button(tr(lang, TextKey::ApplyPreset)).clicked() {
                do_apply = true;
            }
            if ui.button(tr(lang, TextKey::SavePreset)).clicked() {
                do_save = true;
            }
        },
    );
    if do_save {
        state.save_preset();
    }
    if do_apply {
        state.apply_saved_preset();
    }

    section_header(
        ui,
        p,
        lang.pick("Khởi động cùng Windows", "Windows Startup"),
    );

    let mut startup_on = state.startup_task_enabled;
    let mut startup_changed = false;
    setting_card(
        ui,
        p,
        lang.pick("Tự áp màu khi đăng nhập và mở khóa máy", "Auto-apply color on logon and unlock"),
        lang.pick(
            "Áp màu xong thoát hẳn, không chạy nền",
            "Applies color, then exits. Nothing stays running",
        ),
        None,
        |ui| {
            if spring_toggle(ui, p, &mut startup_on).changed() {
                startup_changed = true;
            }
        },
    );
    if startup_changed {
        state.set_startup_task(startup_on);
    }

    section_header(ui, p, lang.pick("Thông tin", "About"));
    setting_card(
        ui,
        p,
        concat!("puwvga v", env!("CARGO_PKG_VERSION")),
        lang.pick(
            "Pure Rust · Static VC++ CRT · Không WebView · Không Telemetry · Không chạy nền",
            "Pure Rust · Static VC++ CRT · Zero WebView · Zero Telemetry · Zero Background Overhead",
        ),
        None,
        |ui| {
            ui.label(RichText::new(state.edition_label()).size(12.0).color(p.accent));
        },
    );
}
