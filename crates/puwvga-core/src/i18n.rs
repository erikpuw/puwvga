use crate::translations::TRANSLATIONS;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    Vi,
    En,
    ZhHans,
    Ko,
    Ja,
    Th,
}

impl Language {
    /// Every language, in the order the pickers list them.
    pub const ALL: [Self; 6] = [Self::Vi, Self::En, Self::ZhHans, Self::Ko, Self::Ja, Self::Th];

    /// The language's name in its own script, as the pickers show it.
    pub fn native_name(self) -> &'static str {
        match self {
            Self::Vi => "Tiếng Việt",
            Self::En => "English",
            Self::ZhHans => "简体中文",
            Self::Ko => "한국어",
            Self::Ja => "日本語",
            Self::Th => "ไทย",
        }
    }

    /// BCP 47 tag, which text engines use to choose fonts and glyph forms.
    pub fn code(self) -> &'static str {
        match self {
            Self::Vi => "vi",
            Self::En => "en",
            Self::ZhHans => "zh-Hans",
            Self::Ko => "ko",
            Self::Ja => "ja",
            Self::Th => "th",
        }
    }

    /// Text in this language. Vietnamese and English sit side by side where the text is used; the
    /// other languages are looked up by the English text. Names that stay English in Vietnamese
    /// (`vi == en`: driver feature names and their options) stay English everywhere.
    pub fn pick<'a>(self, vi: &'a str, en: &'a str) -> &'a str {
        let column = match self {
            Self::Vi => return vi,
            Self::En => return en,
            Self::ZhHans => 0,
            Self::Ko => 1,
            Self::Ja => 2,
            Self::Th => 3,
        };
        if vi == en {
            return en;
        }
        TRANSLATIONS.iter().find(|(key, _)| *key == en).map_or(en, |(_, texts)| texts[column])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKey {
    NavDashboard,
    NavColor,
    NavDisplay,
    NavGraphics,
    NavSettings,
    DashboardTitle,
    DashboardSubtitle,
    ColorTitle,
    ColorSubtitle,
    DisplayTitle,
    DisplaySubtitle,
    GraphicsTitle,
    GraphicsSubtitle,
    SettingsTitle,
    SettingsSubtitle,
    Refresh,
    ResetDefaults,
    ShowLegacy,
    HideLegacy,
    ThemeLabel,
    LanguageLabel,
    SavePreset,
    ApplyPreset,
    EnableSpanning,
    DisableSpanning,
    KeepChanges,
    RevertNow,
    NeedTwoDisplays,
    RelaunchAdmin,
}

pub fn tr(lang: Language, key: TextKey) -> &'static str {
    use TextKey::*;
    let (vi, en) = match key {
        NavDashboard => ("Tổng quan", "Dashboard"),
        NavColor => ("Màu & Độ sáng", "Color & Brightness"),
        NavDisplay => ("Màn hình & MUX", "Display & MUX"),
        NavGraphics => ("3D & Video", "3D & Video"),
        NavSettings => ("Cài đặt", "Settings"),
        DashboardTitle => ("Tổng quan phần cứng", "Hardware Overview"),
        DashboardSubtitle => (
            "Thông tin phần cứng & driver tĩnh · Không telemetry, không chạy nền",
            "Static GPU & driver info only · Zero telemetry, zero polling",
        ),
        ColorTitle => ("Màu sắc & Độ sáng", "Color & Brightness"),
        ColorSubtitle => (
            "Chỉnh trực tiếp trên màn hình đang nối với GPU chủ quản",
            "Adjust directly on the display owned by its active GPU driver",
        ),
        DisplayTitle => ("Màn hình, Ghép màn hình & MUX", "Display, Spanning & MUX"),
        DisplaySubtitle => (
            "Độ phân giải, tần số quét, Scaling, VRR, Ghép màn hình và MUX",
            "Resolution, Refresh Rate, Scaling, VRR, Multi-Display Spanning & MUX",
        ),
        GraphicsTitle => ("Cấu hình 3D & Video", "3D & Video Settings"),
        GraphicsSubtitle => ("Bộ cấu hình gốc riêng cho từng hãng", "Vendor-native driver configuration"),
        SettingsTitle => ("Cài đặt ứng dụng", "Application Settings"),
        SettingsSubtitle => ("Giao diện, ngôn ngữ và Preset JSON", "Theme, language, and JSON presets"),
        Refresh => ("Làm mới", "Refresh"),
        ResetDefaults => ("Khôi phục mặc định", "Restore Defaults"),
        ShowLegacy => ("Hiện cài đặt cũ", "Show Legacy Settings"),
        HideLegacy => ("Ẩn cài đặt cũ", "Hide Legacy Settings"),
        ThemeLabel => ("Chủ đề giao diện", "Appearance Theme"),
        LanguageLabel => ("Ngôn ngữ", "Language"),
        SavePreset => ("Lưu Preset", "Save Preset"),
        ApplyPreset => ("Áp dụng", "Apply"),
        EnableSpanning => ("Bật ghép màn hình", "Enable Spanning"),
        DisableSpanning => ("Tách màn hình", "Disable Spanning"),
        KeepChanges => ("Giữ thay đổi", "Keep Changes"),
        RevertNow => ("Hoàn tác ngay", "Revert Now"),
        NeedTwoDisplays => (
            "Cần tối thiểu 2 màn hình nối trực tiếp vào cùng GPU",
            "Requires at least 2 displays attached to the same GPU",
        ),
        RelaunchAdmin => ("Chạy lại với quyền Administrator", "Relaunch as Administrator"),
    };
    lang.pick(vi, en)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                rust_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// String literals of the non-test code, comments skipped.
    fn literals(source: &str) -> Vec<String> {
        let code: String = source
            .split("#[cfg(test)]")
            .next()
            .unwrap()
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .map(|l| format!("{l}\n"))
            .collect();
        let mut out = Vec::new();
        let mut chars = code.chars();
        while let Some(c) = chars.next() {
            if c != '"' {
                continue;
            }
            let mut text = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => match chars.next() {
                        Some('n') => text.push('\n'),
                        Some(escaped) => text.push(escaped),
                        None => break,
                    },
                    c => text.push(c),
                }
            }
            out.push(text);
        }
        out
    }

    fn is_vietnamese(text: &str) -> bool {
        text.to_lowercase()
            .chars()
            .any(|c| "ăâđêôơưàáãèéìíòóõùúýĩũ".contains(c) || ('\u{1EA0}'..='\u{1EF9}').contains(&c))
    }

    /// Every Vietnamese text in the workspace is followed by its English text, which has a row in
    /// `TRANSLATIONS`; every row is used.
    #[test]
    fn every_text_is_translated() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut files = Vec::new();
        rust_files(crates, &mut files);
        let rows: BTreeSet<&str> = TRANSLATIONS.iter().map(|(en, _)| *en).collect();
        assert_eq!(rows.len(), TRANSLATIONS.len(), "duplicate rows");

        let (mut used, mut missing) = (BTreeSet::new(), BTreeSet::new());
        for file in files.iter().filter(|f| !f.ends_with("translations.rs")) {
            let texts = literals(&std::fs::read_to_string(file).unwrap());
            for pair in texts.windows(2) {
                if !is_vietnamese(&pair[0]) || pair[0] == Language::Vi.native_name() {
                    continue;
                }
                match rows.get(pair[1].as_str()) {
                    Some(row) => _ = used.insert(*row),
                    None => _ = missing.insert(format!("{:?} / {:?}", pair[0], pair[1])),
                }
            }
        }
        assert!(missing.is_empty(), "no translation for:\n{}", missing.into_iter().collect::<Vec<_>>().join("\n"));
        let unused: Vec<_> = rows.difference(&used).collect();
        assert!(unused.is_empty(), "unused rows: {unused:#?}");
    }

    #[test]
    fn translations_keep_their_placeholders() {
        let placeholders = |s: &str| {
            let mut found: Vec<String> =
                s.split('{').skip(1).filter_map(|r| r.split_once('}')).map(|(name, _)| name.to_string()).collect();
            found.sort();
            found
        };
        for (en, texts) in TRANSLATIONS {
            for text in texts {
                assert!(!text.trim().is_empty(), "{en}");
                assert_eq!(placeholders(en), placeholders(text), "{en} / {text}");
            }
        }
    }

    #[test]
    fn picks_the_language_and_keeps_product_names() {
        assert_eq!(tr(Language::Vi, TextKey::NavSettings), "Cài đặt");
        assert_eq!(tr(Language::En, TextKey::NavSettings), "Settings");
        assert_eq!(tr(Language::ZhHans, TextKey::NavSettings), "设置");
        assert_eq!(tr(Language::Ko, TextKey::NavSettings), "설정");
        assert_eq!(tr(Language::Ja, TextKey::NavSettings), "設定");
        assert_eq!(tr(Language::Th, TextKey::NavSettings), "การตั้งค่า");
        assert_eq!(Language::Ja.pick("Off", "Off"), "Off");
    }
}
