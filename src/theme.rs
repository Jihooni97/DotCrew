//! Visual theme: sitting by a warm fire and looking out at the stars. The rail is the night sky, the
//! rest is the room. Fire red is reserved for things that wait on the person, so it always means
//! "your turn"; starlight gold marks amounts.

use crate::turn::Status;
use egui::{Color32, FontData, FontDefinitions, FontFamily};
use std::sync::Arc;

/// Fire: "your turn", as in the menu bar. A fill only, never for text.
pub const BRAND: Color32 = Color32::from_rgb(0xFF, 0x5A, 0x3C);
/// The lights of the menu bar have the same colors: a working agent and a sleeping one.
pub const WORKING: Color32 = Color32::from_rgb(0xFF, 0xD3, 0x5C);
pub const SLEEPING: Color32 = Color32::from_rgb(0x6E, 0x93, 0xFF);
/// Secondary text on top of `BRAND`.
pub const ON_BRAND_DIM: Color32 = Color32::from_rgb(0x3A, 0x14, 0x08);
/// Text on top of `BRAND`.
pub const ON_BRAND: Color32 = Color32::from_rgb(0x2A, 0x14, 0x08);
/// The rail has its own text and selection colors, since it is night blue.
pub const RAIL_TEXT: Color32 = Color32::from_rgb(0xFF, 0xEF, 0xD8);
pub const RAIL_DIM: Color32 = Color32::from_rgb(0xA9, 0xA9, 0xC6);
pub const RAIL_SELECTED: Color32 = Color32::from_rgb(0x2B, 0x33, 0x64);
/// Fields, sliders and buttons.
pub const CONTROL: Color32 = Color32::from_rgb(0x3B, 0x29, 0x23);
pub const CONTROL_BORDER: Color32 = Color32::from_rgb(0x8A, 0x6A, 0x5A);
pub const HOVER: Color32 = Color32::from_rgb(0x56, 0x3C, 0x32);
/// Starlight: bars and charts.
pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0xD4, 0x8A);
pub const BG: Color32 = Color32::from_rgb(0x27, 0x1A, 0x18);
pub const RAIL: Color32 = Color32::from_rgb(0x15, 0x1B, 0x3A);
pub const CARD: Color32 = Color32::from_rgb(0x33, 0x23, 0x1F);
pub const CARD_HI: Color32 = Color32::from_rgb(0x48, 0x32, 0x2B);
/// The chosen option or a switched-on button.
pub const SELECTED: Color32 = Color32::from_rgb(0x63, 0x44, 0x36);
/// Empty part of bars, rings and grids.
pub const TRACK: Color32 = Color32::from_rgb(0x48, 0x32, 0x2B);
pub const BORDER: Color32 = Color32::from_rgb(0x4F, 0x38, 0x2F);
pub const TEXT: Color32 = Color32::from_rgb(0xFF, 0xEF, 0xD8);
pub const DIM: Color32 = Color32::from_rgb(0xD6, 0xBF, 0xAC);
pub const FAINT: Color32 = Color32::from_rgb(0xB0, 0x96, 0x8A);
pub const WARN: Color32 = Color32::from_rgb(0xFF, 0xC2, 0x7A);
pub const ERR: Color32 = Color32::from_rgb(0xFF, 0x9B, 0xA6);
pub const ERR_BG: Color32 = Color32::from_rgb(0x54, 0x21, 0x2B);
pub const IDLE: Color32 = Color32::from_rgb(0x97, 0x80, 0x7A);

pub fn status_color(s: Status) -> Color32 {
    match s {
        Status::Working => WORKING,
        Status::YourTurn => WARN,
        Status::Failed => ERR,
        Status::Done | Status::Resting => SLEEPING,
    }
}

/// Hangul needs a system font: these ship with every Mac, or with Windows. The color emoji are for project
/// icons. Names, files and the place inside of the file.
#[cfg(not(windows))]
const SYSTEM_FONTS: [(&str, &str, u32); 3] = [
    ("hangul", "/System/Library/Fonts/AppleSDGothicNeo.ttc", 0),
    ("hangul_bold", "/System/Library/Fonts/AppleSDGothicNeo.ttc", 6),
    ("emoji", "/System/Library/Fonts/Apple Color Emoji.ttc", 0),
];
#[cfg(windows)]
const SYSTEM_FONTS: [(&str, &str, u32); 3] = [
    ("hangul", r"C:\Windows\Fonts\malgun.ttf", 0),
    ("hangul_bold", r"C:\Windows\Fonts\malgunbd.ttf", 0),
    ("emoji", r"C:\Windows\Fonts\seguiemj.ttf", 0),
];

/// Map a font file instead of reading it: the emoji and Hangul fonts are about 300 MB together, and
/// only the parts that are drawn get loaded this way.
fn map_font(path: &str, index: u32) -> Option<FontData> {
    let file = std::fs::File::open(path).ok()?;
    // SAFETY: a mapped file must not shrink while in use. These belong to the system, and only it replaces them.
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    Some(FontData::from_blob(Arc::new(map), index))
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, path, index) in SYSTEM_FONTS {
        if let Some(fd) = map_font(path, index) {
            fonts.font_data.insert(name.to_string(), Arc::new(fd));
        }
    }
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        let mono = fam == FontFamily::Monospace;
        let list = fonts.families.entry(fam).or_default();
        // Text uses the system's own font for both Latin and Hangul; code keeps its fixed-width Latin
        // font. Color emoji and the bundled symbol fonts follow.
        let mut at = if mono { 1.min(list.len()) } else { 0 };
        if fonts.font_data.contains_key("hangul") {
            list.insert(at, "hangul".into());
            at += 1;
        }
        if fonts.font_data.contains_key("emoji") {
            list.insert(at, "emoji".into());
        }
    }
    if fonts.font_data.contains_key("hangul_bold") {
        let mut bold = vec!["hangul_bold".to_string()];
        bold.extend(fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
        fonts.families.insert(FontFamily::Name("bold".into()), bold);
    } else {
        let p = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
        fonts.families.insert(FontFamily::Name("bold".into()), p);
    }
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 24.0;
    let v = &mut style.visuals;
    *v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = CONTROL;
    v.faint_bg_color = CONTROL;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = SELECTED;
    v.selection.stroke = egui::Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER);
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, CONTROL_BORDER);
    v.widgets.inactive.bg_fill = CARD_HI;
    v.widgets.inactive.weak_bg_fill = CONTROL;
    v.widgets.hovered.bg_fill = HOVER;
    v.widgets.hovered.weak_bg_fill = HOVER;
    v.widgets.active.bg_fill = SELECTED;
    v.widgets.active.weak_bg_fill = SELECTED;
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = egui::CornerRadius::same(7);
    }
    ctx.set_global_style(style);
}
