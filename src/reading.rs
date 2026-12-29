//! Draws what the person reads: the words of an agent with their headings, lists and program text, and a change line
//! by line.

use crate::ask::Change;
use crate::icons::{self, Icon};
use crate::settings::{tr, Lang};
use crate::theme::*;
use crate::ui::bold;
use egui::text::LayoutJob;
use egui::{Align2, Color32, FontId, Frame, Label, Margin, Pos2, Rect, RichText, Stroke, TextFormat, Vec2};

#[derive(PartialEq, Debug)]
enum Line<'a> {
    Empty,
    Heading(usize, &'a str),
    /// How far in it stands, its number ("" for a point), and the rest.
    Item(usize, &'a str, &'a str),
    /// Program text.
    Code(&'a str),
    /// Of a table.
    Row(&'a str),
    /// Where program text starts or ends, and what is said about it.
    Fence(&'a str),
    Text(&'a str),
}

/// Reads one line of a plan. What it does not know stays as it is written.
fn read<'a>(line: &'a str, in_code: &mut bool) -> Line<'a> {
    let rest = line.trim_start();
    let inward = line.len() - rest.len();
    if rest.starts_with("```") {
        *in_code = !*in_code;
        return Line::Fence(rest.trim_start_matches('`').trim());
    }
    if *in_code {
        return Line::Code(line);
    }
    if rest.starts_with('|') {
        return Line::Row(line);
    }
    if rest.is_empty() {
        return Line::Empty;
    }
    let signs = rest.bytes().take_while(|b| *b == b'#').count();
    if let Some(words) = rest[signs..].strip_prefix(' ').filter(|_| (1..=6).contains(&signs)) {
        return Line::Heading(signs, words.trim());
    }
    if let Some(words) = rest.strip_prefix("- ").or_else(|| rest.strip_prefix("* ")).or_else(|| rest.strip_prefix("+ ")) {
        return Line::Item(inward, "", words);
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=3).contains(&digits) && (rest[digits..].starts_with(". ") || rest[digits..].starts_with(") ")) {
        return Line::Item(inward, &rest[..digits + 1], &rest[digits + 2..]);
    }
    Line::Text(line)
}

/// Words of one line that look the same.
#[derive(PartialEq, Debug, Clone, Copy, Default)]
pub struct Span<'a> {
    words: &'a str,
    code: bool,
    pub strong: bool,
    /// The address behind them, "" for none.
    link: &'a str,
}

/// Splits a line at `program text`, **strong words** and links. A mark without a second one stays.
pub fn spans(line: &str) -> Vec<Span<'_>> {
    let mut out = Vec::new();
    split(line, false, &mut out);
    out
}

fn split<'a>(line: &'a str, strong: bool, out: &mut Vec<Span<'a>>) {
    let plain = |words| Span { words, strong, ..Default::default() };
    let (mut from, mut at) = (0, 0);
    while at < line.len() {
        let rest = &line[at..];
        let inside = |mark: &str| rest.strip_prefix(mark).and_then(|r| r.find(mark).filter(|n| *n > 0).map(|n| &r[..n]));
        let mut found = Vec::new();
        let long = if let Some(words) = inside("`") {
            found.push(Span { code: true, ..plain(words) });
            words.len() + 2
        } else if let Some(words) = inside("**").filter(|_| !strong) {
            split(words, true, &mut found);
            words.len() + 4
        } else if let Some((name, link, long)) = named_link(rest) {
            let words = name.trim_matches(['`', '*']);
            found.push(Span { words, code: name.starts_with('`'), strong: strong || name.starts_with("**"), link });
            long
        } else {
            let long = bare_link(rest);
            found.push(Span { link: &rest[..long], ..plain(&rest[..long]) });
            long
        };
        if long > 0 {
            out.push(plain(&line[from..at]));
            out.append(&mut found);
            at += long;
            from = at;
        } else {
            at += if rest.starts_with("**") { 2 } else { rest.chars().next().map_or(1, char::len_utf8) };
        }
    }
    out.push(plain(&line[from..]));
    out.retain(|s| !s.words.is_empty());
}

fn is_web(link: &str) -> bool {
    link.starts_with("https://") || link.starts_with("http://")
}

/// Name, address and length of a "[name](address)" at the start.
fn named_link(s: &str) -> Option<(&str, &str, usize)> {
    let name = &s.strip_prefix('[')?[..s.find(']')?.checked_sub(1)?];
    let rest = s[name.len() + 2..].strip_prefix('(')?;
    let mut deep = 1;
    let end = rest.char_indices().find(|(_, c)| {
        deep += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        deep == 0
    })?;
    // Behind a space there can be a title.
    let link = rest[..end.0].split(' ').next()?.trim_matches(['<', '>']);
    let is_name = !name.contains('[') && !name.trim_matches(['`', '*', ' ']).is_empty();
    // An address, and not a call in a piece of program text.
    (is_name && (is_web(link) || link.contains(['/', '.', '#']))).then_some((name, link, name.len() + end.0 + 4))
}

/// How long the address is with which this begins. Korean words follow without a space.
fn bare_link(s: &str) -> usize {
    if !is_web(s) {
        return 0;
    }
    let long = s.find(|c: char| !c.is_ascii_graphic() || "<>\"'`|*[]{}\\".contains(c)).unwrap_or(s.len());
    let mut link = s[..long].trim_end_matches(['.', ',', ';', ':', '!', '?']);
    while link.ends_with(')') && link.matches(')').count() > link.matches('(').count() {
        link = link[..link.len() - 1].trim_end_matches(['.', ',', ';', ':', '!', '?']);
    }
    if link.ends_with("//") { 0 } else { link.len() }
}

/// Words to read, as large and with as much air as the chat in Claude's own app has for Korean.
pub const SIZE: f32 = 15.0;
/// Program text, and how high its lines are.
pub const CODE: f32 = 13.0;
const CODE_LINE: f32 = 20.0;

/// How high a line of words of this size is.
pub fn line_high(size: f32) -> f32 {
    (size * 1.6).round()
}

pub fn job(spans: &[Span], size: f32, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for s in spans {
        let font_id = if s.code { FontId::monospace(size - 1.5) } else if s.strong { bold(size) } else { FontId::proportional(size) };
        let background = if s.code { hues().track } else { Color32::TRANSPARENT };
        let underline = if is_web(s.link) { Stroke::new(1.0, hues().control_border) } else { Stroke::NONE };
        let color = if is_web(s.link) { hues().accent } else { color };
        job.append(s.words, 0.0, TextFormat { font_id, color, background, underline, line_height: Some(line_high(size)), ..Default::default() });
    }
    job
}

/// Which letter is at this place, counted from the start.
fn letter_at(galley: &egui::Galley, at: Vec2) -> Option<usize> {
    let mut before = 0;
    for row in &galley.rows {
        let r = row.rect();
        if r.y_range().contains(at.y) {
            return row.glyphs.iter().position(|g| (g.pos.x..g.pos.x + g.advance_width).contains(&(at.x - r.left()))).map(|i| before + i);
        }
        before += row.glyphs.len();
    }
    None
}

/// One line of words. A click on a link opens the web page, beside the chat or in the browser of the person.
pub fn line_of_words(ui: &mut egui::Ui, spans: &[Span], size: f32, color: Color32) {
    if let Some(link) = line(ui, spans, size, color) {
        if ui.input(|i| i.modifiers.command) || !crate::side::takes_page(link) {
            crate::services::open_page(link);
        }
    }
}

/// Draws a line. A link says where it leads. Gives the address of the one that was clicked.
fn line<'a>(ui: &mut egui::Ui, spans: &[Span<'a>], size: f32, color: Color32) -> Option<&'a str> {
    let mut job = crate::search::marked(ui, job(spans, size, color));
    if spans.iter().all(|s| s.link.is_empty()) {
        ui.add(Label::new(job).wrap());
        return None;
    }
    job.wrap.max_width = ui.available_width();
    let galley = ui.painter().layout_job(job);
    let label = ui.add(Label::new(galley.clone()));
    let letter = label.hover_pos().and_then(|p| letter_at(&galley, p - label.rect.min))?;
    let mut end = 0;
    let under = spans.iter().find(|s| {
        end += s.words.chars().count();
        letter < end
    });
    let link = under.map(|s| s.link).filter(|l| !l.is_empty())?;
    // The name can say anything, so the person sees the address before the click.
    let clicked = label.clicked();
    match crate::side::hint(link) {
        "" => label.on_hover_text_at_pointer(link),
        hint => label.on_hover_text_at_pointer(format!("{link}\n{hint}")),
    };
    if !is_web(link) {
        return None;
    }
    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    clicked.then_some(link)
}

/// So long a button says that it has copied something.
const COPIED_FOR: f64 = 3.0;

/// Copies a text, and says so. `at` is the place of the sign; the words stand next to it, on the left or on the right.
pub fn copy_button(ui: &mut egui::Ui, at: Rect, text: &str, lang: Lang, says_left: bool, name: bool) {
    if copy_sign(ui, at, lang, says_left, name) {
        crate::services::copy_text(text);
    }
}

fn copy_sign(ui: &mut egui::Ui, at: Rect, lang: Lang, says_left: bool, name: bool) -> bool {
    let id = ui.scope_id().with(("copy", at.min.x as i32));
    let resp = ui.interact(at.expand(4.0), id, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let now = ui.input(|i| i.time);
    if resp.clicked() {
        ui.data_mut(|d| d.insert_temp(id, now));
    }
    let copied = ui.data(|d| d.get_temp::<f64>(id)).is_some_and(|then| now - then < COPIED_FOR);
    let ink = if copied { hues().accent } else if resp.hovered() { hues().text } else { hues().faint };
    icons::paint(ui.painter(), Icon::Copy, at, ink);
    let label = if copied { tr(lang, "복사했어요", "Copied") } else { tr(lang, "복사", "Copy") };
    if copied || name {
        let (place, align) = if says_left { (at.left_center() - Vec2::new(7.0, 0.0), Align2::RIGHT_CENTER) } else { (at.right_center() + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER) };
        let words = ui.painter().layout_no_wrap(label.into(), FontId::proportional(13.0), ink);
        let place = align.anchor_size(place, words.size());
        if says_left {
            // The program text can be as wide as its box.
            ui.painter().rect_filled(place.expand(3.0), 3.0, hues().code);
        }
        ui.painter().galley(place.min, words, ink);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    resp.clicked()
}

/// Program text in a box of its own. New lines and those that go away have their colours if it is a change.
fn code(ui: &mut egui::Ui, about: &str, lines: &[&str], lang: Lang) {
    let mut job = LayoutJob::default();
    for (i, line) in lines.iter().enumerate() {
        let color = match line.as_bytes().first() {
            Some(b'+') if about == "diff" => hues().added,
            Some(b'-') if about == "diff" => hues().err,
            _ => hues().dim,
        };
        let format = TextFormat { font_id: FontId::monospace(CODE), color, line_height: Some(CODE_LINE), ..Default::default() };
        job.append(&format!("{}{line}", if i == 0 { "" } else { "\n" }), 0.0, format);
    }
    let sides = Margin { left: 11, right: 32, top: 8, bottom: 8 };
    let shown = Frame::NONE.fill(hues().code).corner_radius(7.0).inner_margin(sides).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if !matches!(about, "" | "diff") {
            ui.add(Label::new(RichText::new(about).size(13.0).color(hues().faint)).wrap());
        }
        ui.add(Label::new(crate::search::marked(ui, job)).wrap());
    });
    let corner = shown.response.rect.right_top();
    let sign = Rect::from_min_size(Pos2::new(corner.x - 23.0, corner.y + 9.0), Vec2::splat(13.0));
    ui.push_id(shown.response.id, |ui| copy_button(ui, sign, &lines.join("\n"), lang, true, false));
}

/// Lines that begin like a table and are none stay as they are written.
fn table(ui: &mut egui::Ui, lines: &[&str], lang: Lang) {
    match crate::table::Table::read(lines) {
        Some(table) => table.show(ui),
        None => code(ui, "", lines, lang),
    }
}

/// Words of an agent, with headings, lists, links, tables and program text.
pub fn words(ui: &mut egui::Ui, text: &str, lang: Lang) {
    ui.spacing_mut().item_spacing.y = 4.0;
    let mut in_code = false;
    let (mut block, mut about): (Vec<&str>, &str) = (vec![], "");
    let mut rows: Vec<&str> = vec![];
    for (i, line) in text.split('\n').enumerate() {
        let line = read(line, &mut in_code);
        if let Line::Row(line) = line {
            rows.push(line);
            continue;
        }
        if !rows.is_empty() {
            table(ui, &std::mem::take(&mut rows), lang);
        }
        if let Line::Code(line) = line {
            block.push(line);
            continue;
        }
        if !block.is_empty() {
            code(ui, about, &std::mem::take(&mut block), lang);
            about = "";
        }
        match line {
            Line::Empty => ui.add_space(3.0),
            Line::Heading(level, words) => {
                if i > 0 {
                    ui.add_space(4.0);
                }
                let size = [19.0, 17.0][level.min(2) - 1] - if level > 2 { 1.0 } else { 0.0 };
                let mut spans = spans(words);
                spans.iter_mut().for_each(|s| (s.code, s.strong) = (false, true));
                line_of_words(ui, &spans, size, hues().text);
            }
            Line::Item(inward, number, words) => {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    ui.add_space(3.0 + inward.min(16) as f32 * 7.0);
                    if number.is_empty() {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(5.0, line_high(SIZE)), egui::Sense::hover());
                        ui.painter().rect_filled(egui::Rect::from_center_size(rect.center(), Vec2::splat(4.0)), 0.0, hues().accent);
                    } else {
                        ui.label(RichText::new(number).font(bold(SIZE)).line_height(Some(line_high(SIZE))).color(hues().accent));
                    }
                    line_of_words(ui, &spans(words), SIZE, hues().text);
                });
            }
            Line::Fence(what) => about = what,
            Line::Code(_) | Line::Row(_) => {}
            Line::Text(line) => line_of_words(ui, &spans(line), SIZE, hues().text),
        }
    }
    // Also when the end of it is missing.
    if !block.is_empty() {
        code(ui, about, &block, lang);
    }
    if !rows.is_empty() {
        table(ui, &rows, lang);
    }
}

/// New lines and those that go away have a sign and a colour of their own.
pub fn change(ui: &mut egui::Ui, change: &Change) {
    if !change.file.is_empty() {
        ui.add(Label::new(RichText::new(&change.file).font(FontId::monospace(CODE)).color(hues().dim)).wrap());
        ui.add_space(5.0);
    }
    lines(ui, change);
}

/// Without the name of the file.
pub fn lines(ui: &mut egui::Ui, change: &Change) {
    ui.spacing_mut().item_spacing.y = 1.0;
    let mono = |text: &str, color| RichText::new(text).font(FontId::monospace(CODE)).color(color);
    for (sign, line) in &change.lines {
        let color = match sign {
            '+' => hues().added,
            '-' => hues().err,
            '*' => hues().faint,
            _ => hues().dim,
        };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if *sign != '*' {
                ui.label(mono(&sign.to_string(), color));
            }
            ui.add(Label::new(mono(line, color)).wrap());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_is_read_line_by_line() {
        let mut code = false;
        let mut of = |line| read(line, &mut code);
        assert_eq!((of("## Steps"), of("  - one"), of("12. two"), of("  ")), (Line::Heading(2, "Steps"), Line::Item(2, "", "one"), Line::Item(0, "12.", "two"), Line::Empty));
        assert_eq!((of("#hash"), of("2026 was"), of("-x"), of("| a | b |")), (Line::Text("#hash"), Line::Text("2026 was"), Line::Text("-x"), Line::Row("| a | b |")));
        assert_eq!((of("```"), of("| no table |"), of("```")), (Line::Fence(""), Line::Code("| no table |"), Line::Fence("")));
        assert_eq!((of("```sh"), of("# no heading"), of("```"), of("# one")), (Line::Fence("sh"), Line::Code("# no heading"), Line::Fence(""), Line::Heading(1, "one")));
    }

    /// Marked with what it is: c for program text, s for strong, and the address of a link.
    fn told(line: &str) -> Vec<(&str, &str, &str)> {
        let kind = |s: &Span| match (s.code, s.strong) {
            (true, true) => "cs",
            (true, _) => "c",
            (_, true) => "s",
            _ => "",
        };
        spans(line).iter().map(|s| (s.words, kind(s), s.link)).collect()
    }

    #[test]
    fn marks_without_a_second_one_stay() {
        assert_eq!(told("run `npm test`, **then** 끝"), [("run ", "", ""), ("npm test", "c", ""), (", ", "", ""), ("then", "s", ""), (" 끝", "", "")]);
        assert_eq!(told("**now `x` ok**"), [("now ", "s", ""), ("x", "cs", ""), (" ok", "s", "")]);
        for whole in ["2 ** 3 `x", "한글`", "****", "``", "[ ] todo", "[1] and (2)", "a[0](x)", "[](a.b)", "[a](b", "[한글", "https://", "**[a*"] {
            assert_eq!(spans(whole).iter().map(|s| s.words).collect::<String>(), whole);
            assert!(spans(whole).iter().all(|s| s.link.is_empty()), "{whole}");
        }
    }

    #[test]
    fn links_are_found() {
        assert_eq!(told("- [Mac 0.1](https://a.b/c_(d)) 끝"), [("- ", "", ""), ("Mac 0.1", "", "https://a.b/c_(d)"), (" 끝", "", "")]);
        assert_eq!(told("**[a](https://x.y)** [`b.rs`](src/b.rs:4)"), [("a", "s", "https://x.y"), (" ", "", ""), ("b.rs", "c", "src/b.rs:4")]);
        assert_eq!(told("(https://x.y/z?q=1)에서"), [("(", "", ""), ("https://x.y/z?q=1", "", "https://x.y/z?q=1"), (")에서", "", "")]);
        assert_eq!(told("http://localhost:3000에서 봐요."), [("http://localhost:3000", "", "http://localhost:3000"), ("에서 봐요.", "", "")]);
        assert_eq!(told("[x] [y](https://z.z \"title\")"), [("[x] ", "", ""), ("y", "", "https://z.z")]);
        assert!(told("`https://x.y`").iter().all(|s| s.2.is_empty()));
        // Only these are opened. The rest is a name.
        assert!(!is_web("file:///etc/passwd") && !is_web("javascript:alert(1)") && !is_web("src/b.rs"));
    }

    /// What a click at this place does, with the fonts of the app left out.
    fn click<T: Default>(at: Pos2, mut show: impl FnMut(&mut egui::Ui) -> T, is_it: impl Fn(&T) -> bool) -> T {
        let ctx = egui::Context::default();
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let mut got = T::default();
        for events in [vec![], vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0))), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                let now = show(ui);
                if is_it(&now) {
                    got = now;
                }
            });
            out.textures_delta.clear();
        }
        got
    }

    #[test]
    fn a_click_on_a_link_opens_only_that_link() {
        let text = "[Mac](https://a.b/mac) and [Windows](https://a.b/win) and [file](src/b.rs)";
        let at = |x: f32| click(Pos2::new(x, 8.0), |ui| line(ui, &spans(text), 13.5, hues().text).map(String::from), Option::is_some);
        let all: Vec<_> = (0..300).step_by(3).map(|x| at(x as f32)).collect();
        let mut seen = all.clone();
        seen.dedup();
        let link = |s: &str| Some(format!("https://a.b/{s}"));
        assert!(seen.windows(4).any(|w| w == [link("mac"), None, link("win"), None]), "{seen:?}");
        assert_eq!(all.last(), Some(&None), "the name of a file opens nothing");
    }

    #[test]
    fn the_sign_for_copying_takes_a_click() {
        let sign = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::splat(13.0));
        let at = |x: f32, y: f32| click(Pos2::new(x, y), |ui| copy_sign(ui, sign, Lang::Ko, false, true), |c| *c);
        assert!(at(106.0, 56.0) && !at(106.0, 90.0));
    }

    #[test]
    fn the_letter_under_the_pointer_is_found() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let mut job = job(&spans("one two three four five six"), 13.5, hues().text);
            job.wrap.max_width = 60.0;
            let galley = ui.painter().layout_job(job);
            assert!(galley.rows.len() > 1);
            let last = galley.rows.last().unwrap();
            let end = last.rect().right_center() - Vec2::new(1.0, 0.0);
            assert_eq!((letter_at(&galley, Vec2::new(1.0, 5.0)), letter_at(&galley, end.to_vec2())), (Some(0), Some(26)));
            assert_eq!(letter_at(&galley, Vec2::new(500.0, 5.0)), None);
        });
        out.textures_delta.clear();
    }
}
