use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontTweak, Stroke, Vec2, Visuals};
use memmap2::Mmap;
use puwvga_core::{Language, Vendor};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg_window: Color32,
    pub bg_sidebar: Color32,
    pub bg_card: Color32,
    pub bg_card_hover: Color32,
    pub bg_control: Color32,
    pub border_subtle: Color32,
    pub border_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_fg: Color32,
    pub accent_soft: Color32,
    pub warn: Color32,
    pub ok: Color32,
    pub ok_soft: Color32,
}

impl Palette {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                dark: true,
                bg_window: Color32::from_rgb(0x1C, 0x1C, 0x1E),
                bg_sidebar: Color32::from_rgb(0x18, 0x18, 0x1A),
                bg_card: Color32::from_rgb(0x24, 0x24, 0x27),
                bg_card_hover: Color32::from_rgb(0x2B, 0x2B, 0x30),
                bg_control: Color32::from_rgb(0x30, 0x30, 0x35),
                border_subtle: Color32::from_rgb(0x31, 0x31, 0x36),
                border_strong: Color32::from_rgb(0x42, 0x42, 0x4A),
                text_primary: Color32::from_rgb(0xF3, 0xF3, 0xF5),
                text_secondary: Color32::from_rgb(0xA1, 0xA1, 0xAA),
                text_muted: Color32::from_rgb(0x74, 0x74, 0x7E),
                accent: Color32::from_rgb(0x4C, 0xC2, 0xFF),
                accent_fg: Color32::from_rgb(0x0B, 0x14, 0x1A),
                // Opaque subtle tint matching rgba(76, 194, 255, 0.14) over #1c1c1e
                accent_soft: Color32::from_rgb(0x21, 0x2F, 0x38),
                warn: Color32::from_rgb(0xFB, 0xBF, 0x24),
                ok: Color32::from_rgb(0x34, 0xD3, 0x99),
                ok_soft: Color32::from_rgb(0x1D, 0x31, 0x2B),
            }
        } else {
            Self {
                dark: false,
                bg_window: Color32::from_rgb(0xF3, 0xF3, 0xF3),
                bg_sidebar: Color32::from_rgb(0xEC, 0xEC, 0xEF),
                bg_card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                bg_card_hover: Color32::from_rgb(0xFA, 0xFA, 0xFA),
                bg_control: Color32::from_rgb(0xF0, 0xF0, 0xF3),
                border_subtle: Color32::from_rgb(0xDF, 0xDF, 0xE4),
                border_strong: Color32::from_rgb(0xC8, 0xC8, 0xD0),
                text_primary: Color32::from_rgb(0x18, 0x18, 0x1B),
                text_secondary: Color32::from_rgb(0x52, 0x52, 0x5B),
                text_muted: Color32::from_rgb(0x71, 0x71, 0x7A),
                accent: Color32::from_rgb(0x00, 0x67, 0xC0),
                accent_fg: Color32::WHITE,
                accent_soft: Color32::from_rgb(0xE6, 0xF1, 0xFA),
                warn: Color32::from_rgb(0xB4, 0x53, 0x09),
                ok: Color32::from_rgb(0x05, 0x96, 0x69),
                ok_soft: Color32::from_rgb(0xE6, 0xF7, 0xF1),
            }
        }
    }
}

pub fn vendor_color(vendor: Vendor) -> Color32 {
    match vendor {
        Vendor::Nvidia => Color32::from_rgb(0x76, 0xB9, 0x00),
        Vendor::Intel => Color32::from_rgb(0x00, 0x71, 0xC5),
        Vendor::Amd => Color32::from_rgb(0xED, 0x1C, 0x24),
    }
}

/// Windows fonts behind Segoe UI for the scripts it lacks: (name, file, face index in the file).
const YAHEI: (&str, &str, u32) = ("yahei_ui", "msyh.ttc", 1);
const MALGUN: (&str, &str, u32) = ("malgun", "malgun.ttf", 0);
const YU_GOTHIC: (&str, &str, u32) = ("yu_gothic_ui", "YuGothM.ttc", 1);
const LEELAWADEE: (&str, &str, u32) = ("leelawadee_ui", "LeelawUI.ttf", 0);

/// Maps a file of the Windows font folder for the life of the process. The CJK fonts take
/// 10-20 MB each; mapped, only the glyphs in use are read.
fn windows_font(file: &'static str) -> Option<&'static [u8]> {
    static MAPPED: Mutex<BTreeMap<&str, &[u8]>> = Mutex::new(BTreeMap::new());
    let mut mapped = MAPPED.lock().unwrap();
    if let Some(bytes) = mapped.get(file) {
        return Some(bytes);
    }
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let font = std::fs::File::open(PathBuf::from(windows).join("Fonts").join(file)).ok()?;
    // SAFETY: Windows keeps its installed font files unchanged while they are in use.
    let map: &'static Mmap = Box::leak(Box::new(unsafe { Mmap::map(&font) }.ok()?));
    mapped.insert(file, map);
    Some(map)
}

/// Thai marks that sit on top of a vowel when there is one: the four tone marks and thanthakhat.
const THAI_TOP_MARKS: std::ops::RangeInclusive<char> = '\u{0E48}'..='\u{0E4C}';

/// Leelawadee UI reduced to `THAI_TOP_MARKS`. The font draws them at vowel height and relies on
/// text shaping to lift them; egui does no shaping, so they come from here, lifted by a tweak.
fn thai_top_marks() -> Option<&'static [u8]> {
    static FONT: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    FONT.get_or_init(|| keep_glyphs(windows_font(LEELAWADEE.1)?, THAI_TOP_MARKS)).as_deref()
}

/// Copy of a TrueType font whose character map holds only `chars`.
fn keep_glyphs(font: &[u8], chars: impl Iterator<Item = char>) -> Option<Vec<u8>> {
    let face = ttf_parser::Face::parse(font, 0).ok()?;
    let groups: Vec<[u32; 3]> = chars
        .filter_map(|c| Some([c as u32, c as u32, u32::from(face.glyph_index(c)?.0)]))
        .collect();

    // Header with one Windows/UCS-4 record, then a format 12 subtable.
    let mut cmap: Vec<u8> = [0u16, 1, 3, 10, 0, 12, 12, 0].iter().flat_map(|v| v.to_be_bytes()).collect();
    let count = groups.len() as u32;
    let subtable = [16 + 12 * count, 0, count];
    cmap.extend(subtable.iter().chain(groups.iter().flatten()).flat_map(|v| v.to_be_bytes()));

    // Append it and point the table directory at it.
    let tables = usize::from(u16::from_be_bytes(font.get(4..6)?.try_into().ok()?));
    let record = (0..tables).map(|i| 12 + 16 * i).find(|&at| font.get(at..at + 4) == Some(b"cmap"))?;
    let mut out = font.to_vec();
    out.resize(out.len().next_multiple_of(4), 0);
    let offset = u32::try_from(out.len()).ok()?;
    out[record + 8..record + 12].copy_from_slice(&offset.to_be_bytes());
    out[record + 12..record + 16].copy_from_slice(&(cmap.len() as u32).to_be_bytes());
    out.extend(cmap);
    Some(out)
}

/// Segoe UI for Latin and Vietnamese, then the Windows fonts for the other scripts. Chinese and
/// Japanese share code points but draw them differently, so the font of `lang` comes first.
pub fn configure_fonts(ctx: &egui::Context, lang: Language) {
    let fallbacks = match lang {
        Language::Ja => [YU_GOTHIC, YAHEI, MALGUN, LEELAWADEE],
        Language::Ko => [MALGUN, YAHEI, YU_GOTHIC, LEELAWADEE],
        _ => [YAHEI, YU_GOTHIC, MALGUN, LEELAWADEE],
    };
    let latin = ["segoeui.ttf", "arial.ttf"].into_iter().find(|f| windows_font(f).is_some());
    let mut fonts = FontDefinitions::default();
    let mut order = Vec::new();
    for (name, file, index) in latin.map(|f| ("segoe_ui", f, 0)).into_iter().chain(fallbacks) {
        if let Some(bytes) = windows_font(file) {
            let data = FontData { index, ..FontData::from_static(bytes) };
            fonts.font_data.insert(name.into(), data.into());
            order.push(name.to_string());
        }
    }
    if let Some(bytes) = thai_top_marks() {
        let tweak = FontTweak { y_offset_factor: -0.2, ..FontTweak::default() };
        let name = "thai_top_marks".to_string();
        fonts.font_data.insert(name.clone(), FontData::from_static(bytes).tweak(tweak).into());
        order.insert(order.len() - 1, name); // right before Leelawadee UI, the last one
    }
    fonts.families.entry(FontFamily::Proportional).or_default().splice(0..0, order);
    ctx.set_fonts(fonts);
}

pub fn apply_fluent_visuals(ctx: &egui::Context, p: Palette) {
    let mut style = (*ctx.style()).clone();
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.combo_width = 195.0;
    style.spacing.slider_width = 165.0;
    style.spacing.interact_size.y = 28.0;
    // Floating overlay scrollbar: reserves zero width, so content never shifts when it appears.
    style.spacing.scroll = egui::style::ScrollStyle {
        bar_width: 6.0,
        floating_width: 3.0,
        floating_allocated_width: 0.0,
        bar_inner_margin: 2.0,
        bar_outer_margin: 2.0,
        ..egui::style::ScrollStyle::floating()
    };

    let mut visuals = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = p.bg_window;
    visuals.window_fill = p.bg_card;
    visuals.extreme_bg_color = p.bg_control;
    visuals.faint_bg_color = p.bg_card;
    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent_fg);
    visuals.window_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 90 } else { 35 }),
    };

    visuals.widgets.noninteractive.bg_fill = p.bg_card;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border_subtle);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    visuals.widgets.inactive.bg_fill = p.bg_control;
    visuals.widgets.inactive.weak_bg_fill = p.bg_control;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = p.bg_card_hover;
    visuals.widgets.hovered.weak_bg_fill = p.bg_card_hover;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = p.accent_soft;
    visuals.widgets.active.weak_bg_fill = p.accent_soft;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    style.visuals = visuals;
    // Labels are display text, not documents: no I-beam, no drag-selecting inside clickable cards.
    style.interaction.selectable_labels = false;
    ctx.set_style(style);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_requested_glyphs() {
        let font = windows_font(LEELAWADEE.1).expect("Leelawadee UI ships with Windows");
        let full = ttf_parser::Face::parse(font, 0).unwrap();
        let marks = ttf_parser::Face::parse(thai_top_marks().unwrap(), 0).unwrap();
        for c in THAI_TOP_MARKS {
            assert!(marks.glyph_index(c).is_some());
            assert_eq!(marks.glyph_index(c), full.glyph_index(c));
        }
        assert_eq!(marks.glyph_index('ก'), None);
        assert_eq!(marks.glyph_index('A'), None);
    }
}
