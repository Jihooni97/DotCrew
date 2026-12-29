//! The colours of the app. The person can choose between four sets of them; the first is sitting by a warm fire.
//! Everything stands on the same ground. What a session does shows in its figure, its words and its size. In every
//! set the fire is only for the button that answers a waiting agent and the number of them, and gold marks amounts
//! and what comes next.

use crate::settings::{tr, Lang};
use egui::{Color32, FontData, FontDefinitions, FontFamily};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Theme {
    #[default]
    Fireside,
    Ink,
    Night,
    Paper,
}

pub struct Hues {
    /// "Your turn", and the text on top of it. That text also stands on gold.
    pub fire: Color32,
    /// "Your turn" as words, which are thinner than a button and need to stand out more.
    pub fire_text: Color32,
    pub on_bright: Color32,
    /// Gold: bars, charts and what comes next.
    pub accent: Color32,
    pub bg: Color32,
    pub card: Color32,
    pub card_hi: Color32,
    /// The chosen option or a switched-on button.
    pub selected: Color32,
    /// Behind program text.
    pub code: Color32,
    /// Empty part of bars, rings and grids.
    pub track: Color32,
    pub border: Color32,
    /// Fields, sliders and buttons.
    pub control: Color32,
    pub control_border: Color32,
    pub hover: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub faint: Color32,
    pub warn: Color32,
    /// Lines of a change that are new. Those that go away have the colour of errors. They also have a sign.
    pub added: Color32,
    pub err: Color32,
}

pub const fn rgb(c: u32) -> Color32 {
    let [_, r, g, b] = c.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

/// Also the colours of the picture of the day, whatever the app looks like.
pub static FIRESIDE: Hues = Hues {
    fire: rgb(0xFF5A3C),
    fire_text: rgb(0xFF8469),
    on_bright: rgb(0x2A1408),
    accent: rgb(0xFFD48A),
    bg: rgb(0x271A18),
    card: rgb(0x33231F),
    card_hi: rgb(0x48322B),
    selected: rgb(0x634436),
    code: rgb(0x1D1311),
    track: rgb(0x48322B),
    border: rgb(0x4F382F),
    control: rgb(0x3B2923),
    control_border: rgb(0x8A6A5A),
    hover: rgb(0x563C32),
    text: rgb(0xFFEFD8),
    dim: rgb(0xD6BFAC),
    faint: rgb(0xC2A99C),
    warn: rgb(0xFFC27A),
    added: rgb(0xB5DB9B),
    err: rgb(0xFF9BA6),
};

/// Greys without a colour of their own.
static INK: Hues = Hues {
    fire: rgb(0xFF5A3C),
    fire_text: rgb(0xFF8469),
    on_bright: rgb(0x2A1408),
    accent: rgb(0xF2CB82),
    bg: rgb(0x1F1F1E),
    card: rgb(0x292928),
    card_hi: rgb(0x353533),
    selected: rgb(0x41413E),
    code: rgb(0x171716),
    track: rgb(0x3B3B39),
    border: rgb(0x3B3B39),
    control: rgb(0x2D2D2C),
    control_border: rgb(0x72716C),
    hover: rgb(0x3F3F3D),
    text: rgb(0xF7F6F1),
    dim: rgb(0xCBC9C1),
    faint: rgb(0xB0AEA5),
    warn: rgb(0xFFC27A),
    added: rgb(0xA9D99B),
    err: rgb(0xFF9BA6),
};

static NIGHT: Hues = Hues {
    fire: rgb(0xFF5A3C),
    fire_text: rgb(0xFF8469),
    on_bright: rgb(0x2A1408),
    accent: rgb(0xFFD98A),
    bg: rgb(0x141A2B),
    card: rgb(0x1C2438),
    card_hi: rgb(0x28324B),
    selected: rgb(0x34415F),
    code: rgb(0x0E1320),
    track: rgb(0x2B3550),
    border: rgb(0x2E3953),
    control: rgb(0x212A41),
    control_border: rgb(0x64749B),
    hover: rgb(0x2F3B58),
    text: rgb(0xEEF2FF),
    dim: rgb(0xBFC9E2),
    faint: rgb(0xA3B0CF),
    warn: rgb(0xFFC27A),
    added: rgb(0xA6DDA4),
    err: rgb(0xFF9BA6),
};

/// The only light one.
static PAPER: Hues = Hues {
    fire: rgb(0xC8381A),
    fire_text: rgb(0xB02D10),
    on_bright: rgb(0xFFFFFF),
    accent: rgb(0x855600),
    bg: rgb(0xFAF9F5),
    card: rgb(0xF1EFE8),
    card_hi: rgb(0xE8E5DB),
    selected: rgb(0xE2DDCF),
    code: rgb(0xF1EFE8),
    track: rgb(0xDDD9CD),
    border: rgb(0xDAD6C9),
    control: rgb(0xFFFFFF),
    control_border: rgb(0x9A9587),
    hover: rgb(0xEAE6DB),
    text: rgb(0x23211C),
    dim: rgb(0x4C4942),
    faint: rgb(0x615D53),
    warn: rgb(0x8F4600),
    added: rgb(0x2B651A),
    err: rgb(0xB0223A),
};

impl Theme {
    pub const ALL: [Theme; 4] = [Theme::Fireside, Theme::Ink, Theme::Night, Theme::Paper];

    pub fn name(self, lang: Lang) -> &'static str {
        match self {
            Theme::Fireside => tr(lang, "난롯가", "Fireside"),
            Theme::Ink => tr(lang, "먹색", "Ink"),
            Theme::Night => tr(lang, "밤하늘", "Night sky"),
            Theme::Paper => tr(lang, "종이", "Paper"),
        }
    }

    pub fn hues(self) -> &'static Hues {
        match self {
            Theme::Fireside => &FIRESIDE,
            Theme::Ink => &INK,
            Theme::Night => &NIGHT,
            Theme::Paper => &PAPER,
        }
    }

    /// Pictures can be taken in every theme, whatever this person has chosen.
    #[cfg(debug_assertions)]
    pub fn of_picture() -> Option<Theme> {
        let name = std::env::var("DOTCREW_THEME").ok()?;
        Theme::ALL.into_iter().find(|t| format!("{t:?}") == name)
    }

    pub fn is_dark(self) -> bool {
        self != Theme::Paper
    }
}

/// The set that is worn, as its place in `Theme::ALL`. The card is drawn without the window, so it is kept here.
static WORN: AtomicU8 = AtomicU8::new(0);

fn worn() -> Theme {
    Theme::ALL[usize::from(WORN.load(Ordering::Relaxed)) % Theme::ALL.len()]
}

pub fn is_dark() -> bool {
    worn().is_dark()
}

pub fn hues() -> &'static Hues {
    worn().hues()
}

/// For what is drawn without a window.
pub fn choose(theme: Theme) {
    WORN.store(theme as u8, Ordering::Relaxed);
}

/// Changes the colours of everything, and the title bar with them.
pub fn wear(ctx: &egui::Context, theme: Theme) {
    choose(theme);
    dress(ctx);
    let bar = if theme.is_dark() { egui::SystemTheme::Dark } else { egui::SystemTheme::Light };
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(bar));
}

/// The lights in the menu bar character: a working agent, a sleeping one, and one that waits.
pub const WORKING: Color32 = rgb(0xFFD35C);
pub const SLEEPING: Color32 = rgb(0x6E93FF);
pub const WAITING: Color32 = rgb(0xFF5A3C);

/// The blue of what rests, on the ground of the window.
pub fn asleep() -> Color32 {
    if is_dark() { SLEEPING } else { rgb(0x3457D5) }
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

    dress(ctx);
}

fn dress(ctx: &egui::Context) {
    let is_dark = worn().is_dark();
    ctx.set_theme(if is_dark { egui::Theme::Dark } else { egui::Theme::Light });
    let hues = hues();
    let mut style = (*ctx.global_style()).clone();
    for kind in [egui::TextStyle::Body, egui::TextStyle::Button] {
        style.text_styles.insert(kind, egui::FontId::proportional(13.0));
    }
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 24.0;
    let v = &mut style.visuals;
    *v = if is_dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = hues.bg;
    v.window_fill = hues.card;
    v.extreme_bg_color = hues.control;
    v.faint_bg_color = hues.control;
    v.override_text_color = Some(hues.text);
    v.selection.bg_fill = hues.selected;
    v.selection.stroke = egui::Stroke::new(1.0, hues.accent);
    v.hyperlink_color = hues.accent;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, hues.border);
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, hues.control_border);
    v.widgets.inactive.bg_fill = hues.card_hi;
    v.widgets.inactive.weak_bg_fill = hues.control;
    v.widgets.hovered.bg_fill = hues.hover;
    v.widgets.hovered.weak_bg_fill = hues.hover;
    v.widgets.active.bg_fill = hues.selected;
    v.widgets.active.weak_bg_fill = hues.selected;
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

/// How well one colour can be read on the other, from 1 to 21, as the web's rules for it count.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let light = |c: Color32| {
        let [r, g, b] = [c.r(), c.g(), c.b()].map(|v| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_can_be_read() {
        for theme in Theme::ALL {
            let h = theme.hues();
            for (what, ground) in [("bg", h.bg), ("card", h.card), ("card_hi", h.card_hi), ("selected", h.selected), ("code", h.code), ("control", h.control), ("hover", h.hover)] {
                // Nothing faint is written on what is selected.
                for (ink, color, least) in [("text", h.text, 7.0), ("dim", h.dim, 4.5), ("faint", h.faint, if what == "selected" { 3.0 } else { 4.5 })] {
                    let found = contrast(color, ground);
                    assert!(found >= least, "{theme:?}: {ink} on {what} is {found:.1}");
                }
            }
            for (what, ink, ground) in [
                ("fire", h.on_bright, h.fire),
                ("your turn", h.fire_text, h.bg),
                ("your turn on card", h.fire_text, h.card),
                ("your turn on a marked row", h.fire_text, h.card_hi),
                ("gold", h.on_bright, h.accent),
                ("bg on gold", h.bg, h.accent),
                ("gold as text", h.accent, h.bg),
                ("gold on card", h.accent, h.card_hi),
                ("warning", h.warn, h.bg),
                ("error", h.err, h.bg),
                ("new line", h.added, h.code),
                ("line that goes", h.err, h.code),
            ] {
                let found = contrast(ink, ground);
                assert!(found >= 4.5, "{theme:?}: {what} is {found:.1}");
            }
        }
    }

    #[test]
    fn each_theme_has_its_own_place() {
        for (i, theme) in Theme::ALL.into_iter().enumerate() {
            assert_eq!(theme as usize, i);
        }
    }
}
