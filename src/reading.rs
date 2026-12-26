//! Draws what the person reads before they decide: a plan with its headings and lists, and a change line by line.

use crate::ask::Change;
use crate::theme::*;
use crate::ui::bold;
use egui::text::LayoutJob;
use egui::{Color32, FontId, Label, RichText, TextFormat, Vec2};

#[derive(PartialEq, Debug)]
enum Line<'a> {
    Empty,
    Heading(usize, &'a str),
    /// How far in it stands, its number ("" for a point), and the rest.
    Item(usize, &'a str, &'a str),
    /// Program text and tables.
    Code(&'a str),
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
    if *in_code || rest.starts_with('|') {
        return Line::Code(line);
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

/// Splits a line at `program text` and **strong words**. A mark without a second one stays.
fn spans(line: &str) -> Vec<(&str, bool, bool)> {
    let (mut out, mut from, mut at) = (Vec::new(), 0, 0);
    while at < line.len() {
        let rest = &line[at..];
        let mark = if rest.starts_with('`') { "`" } else if rest.starts_with("**") { "**" } else { "" };
        let inside = (!mark.is_empty()).then(|| rest[mark.len()..].find(mark)).flatten().filter(|n| *n > 0);
        if let Some(n) = inside {
            out.push((&line[from..at], false, false));
            let start = at + mark.len();
            out.push((&line[start..start + n], mark == "`", mark == "**"));
            at = start + n + mark.len();
            from = at;
        } else {
            at += if mark.is_empty() { rest.chars().next().map_or(1, char::len_utf8) } else { mark.len() };
        }
    }
    out.push((&line[from..], false, false));
    out.retain(|s| !s.0.is_empty());
    out
}

fn job(line: &str, size: f32, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (words, code, strong) in spans(line) {
        let font_id = if code { FontId::monospace(size - 1.0) } else if strong { bold(size) } else { FontId::proportional(size) };
        let background = if code { TRACK } else { Color32::TRANSPARENT };
        job.append(words, 0.0, TextFormat { font_id, color, background, ..Default::default() });
    }
    job
}

pub fn plan(ui: &mut egui::Ui, plan: &str) {
    ui.spacing_mut().item_spacing.y = 4.0;
    let mut in_code = false;
    for (i, line) in plan.split('\n').enumerate() {
        match read(line, &mut in_code) {
            Line::Empty => ui.add_space(3.0),
            Line::Heading(level, words) => {
                if i > 0 {
                    ui.add_space(4.0);
                }
                let size = [17.0, 15.0][level.min(2) - 1] - if level > 2 { 1.0 } else { 0.0 };
                ui.add(Label::new(RichText::new(words.replace("**", "").replace('`', "")).font(bold(size)).color(TEXT)).wrap());
            }
            Line::Item(inward, number, words) => {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    ui.add_space(3.0 + inward.min(16) as f32 * 7.0);
                    if number.is_empty() {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(5.0, 18.0), egui::Sense::hover());
                        ui.painter().rect_filled(egui::Rect::from_center_size(rect.center(), Vec2::splat(4.0)), 0.0, ACCENT);
                    } else {
                        ui.label(RichText::new(number).font(bold(13.5)).color(ACCENT));
                    }
                    ui.add(Label::new(job(words, 13.5, TEXT)).wrap());
                });
            }
            Line::Fence("") => ui.add_space(2.0),
            Line::Fence(about) => drop(ui.add(Label::new(RichText::new(about).size(11.5).color(FAINT)).wrap())),
            Line::Code(line) => drop(ui.add(Label::new(RichText::new(line).font(FontId::monospace(12.0)).color(DIM)).wrap())),
            Line::Text(line) => drop(ui.add(Label::new(job(line, 13.5, TEXT)).wrap())),
        }
    }
}

/// New lines and those that go away have a sign and a colour of their own.
pub fn change(ui: &mut egui::Ui, change: &Change) {
    ui.spacing_mut().item_spacing.y = 1.0;
    let mono = |text: &str, color| RichText::new(text).font(FontId::monospace(12.5)).color(color);
    if !change.file.is_empty() {
        ui.add(Label::new(mono(&change.file, DIM)).wrap());
        ui.add_space(5.0);
    }
    for (sign, line) in &change.lines {
        let color = match sign {
            '+' => ADDED,
            '-' => REMOVED,
            '*' => FAINT,
            _ => DIM,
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
        assert_eq!((of("#hash"), of("2026 was"), of("-x"), of("| a | b |")), (Line::Text("#hash"), Line::Text("2026 was"), Line::Text("-x"), Line::Code("| a | b |")));
        assert_eq!((of("```sh"), of("# no heading"), of("```"), of("# one")), (Line::Fence("sh"), Line::Code("# no heading"), Line::Fence(""), Line::Heading(1, "one")));
    }

    #[test]
    fn marks_without_a_second_one_stay() {
        assert_eq!(spans("run `npm test`, **then** 끝"), [("run ", false, false), ("npm test", true, false), (", ", false, false), ("then", false, true), (" 끝", false, false)]);
        for whole in ["2 ** 3 `x", "한글`", "****", "``"] {
            assert_eq!(spans(whole).iter().map(|s| s.0).collect::<String>(), whole);
        }
    }
}
