//! Tables in the words of an agent: rows with thin lines between them, or, where they would be squeezed, a small
//! group for each row.

use crate::reading::{job, line_of_words, spans};
use crate::theme::*;
use egui::{Align, Layout, Pos2, Rect, Stroke, Vec2};

const SIZE: f32 = 14.0;
const HEAD: f32 = 13.0;
/// Between two columns, and above and below the words of a row.
const GAP: f32 = 16.0;
const AIR: f32 = 6.0;
/// A column with more to say than this can get as narrow as this, but no narrower.
const LEAST: f32 = 120.0;
/// A word longer than this is broken.
const LONG_WORD: f32 = 180.0;

#[derive(PartialEq, Debug)]
pub struct Table {
    head: Vec<String>,
    sides: Vec<Align>,
    rows: Vec<Vec<String>>,
}

/// The cells of a line. `\|` is a letter, and `<br>` begins a new line in the cell.
fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let mut out = vec![String::new()];
    let mut letters = line.chars().peekable();
    while let Some(c) = letters.next() {
        match c {
            '\\' if letters.peek() == Some(&'|') => out.last_mut().unwrap().extend(letters.next()),
            '|' => out.push(String::new()),
            _ => out.last_mut().unwrap().push(c),
        }
    }
    // Behind the last mark there is nothing.
    if out.len() > 1 && out.last().is_some_and(|c| c.trim().is_empty()) {
        out.pop();
    }
    out.iter().map(|c| ["<br>", "<br/>", "<br />"].iter().fold(c.trim().to_string(), |c, br| c.replace(br, "\n"))).collect()
}

/// "---", ":--", "--:" or ":-:" says where the words of a column stand.
fn side(cell: &str) -> Option<Align> {
    let line = cell.strip_prefix(':').unwrap_or(cell);
    let line = line.strip_suffix(':').unwrap_or(line);
    (!line.is_empty() && line.bytes().all(|b| b == b'-')).then_some(match (cell.starts_with(':'), cell.ends_with(':')) {
        (true, true) => Align::Center,
        (false, true) => Align::Max,
        _ => Align::Min,
    })
}

impl Table {
    /// `None` if the second line does not say that this is a table.
    pub fn read(lines: &[&str]) -> Option<Table> {
        let mut sides = cells(lines.get(1)?).iter().map(|c| side(c)).collect::<Option<Vec<_>>>()?;
        let mut head = cells(lines[0]);
        let many = head.len().max(sides.len());
        head.resize(many, String::new());
        sides.resize(many, Align::Min);
        let row = |line: &&str| {
            let mut row = cells(line);
            // Too many of them: a mark that was meant as a letter. Nothing gets lost.
            if row.len() > many {
                let rest = row.split_off(many - 1).join(" | ");
                row.push(rest);
            }
            row.resize(many, String::new());
            row
        };
        Some(Table { rows: lines[2..].iter().map(row).collect(), head, sides })
    }

    pub fn show(&self, ui: &mut egui::Ui) {
        ui.add_space(2.0);
        let gaps = GAP * (self.head.len() - 1) as f32;
        let columns: Vec<_> = (0..self.head.len())
            .map(|i| {
                let of = |(a, b): (f32, f32), (c, d): (f32, f32)| (a.max(c), b.max(d));
                self.rows.iter().map(|r| measure(ui, &r[i], SIZE, false)).fold(measure(ui, &self.head[i], HEAD, true), of)
            })
            .collect();
        match widths(ui.available_width() - gaps, &columns) {
            Some(widths) => self.as_rows(ui, &widths),
            None => self.as_groups(ui),
        }
        ui.add_space(4.0);
    }

    fn as_rows(&self, ui: &mut egui::Ui, widths: &[f32]) {
        let mut row = |cells: &[String], is_head: bool, under: Option<egui::Color32>| {
            let from = ui.cursor().min;
            let (mut x, mut high) = (from.x, 0f32);
            for (i, cell) in cells.iter().enumerate() {
                let (size, color) = if is_head { (HEAD, hues().dim) } else { (SIZE, hues().text) };
                let place = Rect::from_min_size(Pos2::new(x, from.y + AIR), Vec2::new(widths[i], f32::INFINITY));
                high = high.max(words(ui, place, self.sides[i], cell, size, color, is_head));
                x += widths[i] + GAP;
            }
            let (_, rect) = ui.allocate_space(Vec2::new(ui.available_width(), high + 2.0 * AIR));
            if let Some(color) = under {
                ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, color));
            }
        };
        row(&self.head, true, Some(hues().control_border));
        for (i, cells) in self.rows.iter().enumerate() {
            row(cells, false, (i + 1 < self.rows.len()).then_some(hues().border));
        }
    }

    /// The first cell names the group. The others stand below it, each with the name of its column.
    fn as_groups(&self, ui: &mut egui::Ui) {
        let wide = ui.available_width();
        let widest = |column: usize| self.rows.iter().map(|r| measure(ui, &r[column], SIZE, false).0).fold(0.0, f32::max);
        let named: Vec<f32> = self.head.iter().map(|h| measure(ui, h, HEAD, false).0).collect();
        // Short ones stand at the right edge. A sentence there is hard to read, so with one all begin at the same place.
        let one_line = self.rows.iter().flatten().all(|c| !c.contains('\n'));
        let short = one_line && (1..self.head.len()).all(|i| named[i] + GAP + widest(i) <= wide && widest(i) <= wide * 0.5);
        let names = named[1..].iter().copied().fold(0.0, f32::max).min(wide * 0.4);
        for row in &self.rows {
            let y = ui.cursor().top() + AIR;
            ui.painter().hline(ui.available_rect_before_wrap().x_range(), y, Stroke::new(1.0, hues().border));
            ui.add_space(2.0 * AIR + 1.0);
            let mut from = ui.cursor().min;
            let top = from.y;
            if !row[0].is_empty() {
                let place = Rect::from_min_size(from, Vec2::new(wide, f32::INFINITY));
                from.y += words(ui, place, Align::Min, &row[0], SIZE, hues().text, true) + 3.0;
            }
            for (i, cell) in row.iter().enumerate().skip(1).filter(|(_, c)| !c.is_empty()) {
                let place = |x: f32, w: f32, down: f32| Rect::from_min_size(from + Vec2::new(x, down), Vec2::new(w, f32::INFINITY));
                let (x, side) = if short { (named[i] + GAP, Align::Max) } else { (names + GAP, Align::Min) };
                // Smaller words stand a little lower, so that both are on one line.
                let name = words(ui, place(0.0, x - GAP, 1.5), Align::Min, &self.head[i], HEAD, hues().faint, false);
                from.y += name.max(words(ui, place(x, wide - x, 0.0), side, cell, SIZE, hues().text, false)) + 3.0;
            }
            ui.allocate_space(Vec2::new(wide, from.y - top));
        }
    }
}

/// Draws the words of a cell and gives their height.
fn words(ui: &mut egui::Ui, place: Rect, side: Align, cell: &str, size: f32, color: egui::Color32, strong: bool) -> f32 {
    let salt = (place.min.x as i32, place.min.y as i32 - ui.min_rect().top() as i32);
    let mut ui = ui.new_child(egui::UiBuilder::new().id_salt(salt).max_rect(place).layout(Layout::top_down(side)));
    ui.spacing_mut().item_spacing.y = 2.0;
    for line in cell.split('\n') {
        let mut spans = spans(line);
        spans.iter_mut().for_each(|s| s.strong |= strong);
        line_of_words(&mut ui, &spans, size, color);
    }
    ui.min_rect().height()
}

/// How wide the words are on one line, and the longest of them.
fn measure(ui: &egui::Ui, cell: &str, size: f32, strong: bool) -> (f32, f32) {
    let (mut wide, mut longest) = (0f32, 0f32);
    for line in cell.split('\n') {
        let mut spans = spans(line);
        spans.iter_mut().for_each(|s| s.strong |= strong);
        let galley = ui.painter().layout_job(crate::search::marked(ui, job(&spans, size, hues().text)));
        wide = wide.max(galley.size().x.ceil() + 1.0);
        let mut word = 0.0;
        for g in galley.rows.iter().flat_map(|r| &r.glyphs) {
            word = if g.chr.is_whitespace() { 0.0 } else { word + g.advance_width };
            longest = longest.max(word.ceil() + 1.0);
        }
    }
    (wide, longest)
}

/// How wide each column gets, from the width of its words on one line and of its longest word. `None` if they
/// would be squeezed.
fn widths(room: f32, columns: &[(f32, f32)]) -> Option<Vec<f32>> {
    if columns.len() == 1 {
        return Some(vec![room]);
    }
    let all: f32 = columns.iter().map(|c| c.0).sum();
    if all <= room {
        return Some(columns.iter().map(|c| c.0 * room / all.max(1.0)).collect());
    }
    let least = |c: &(f32, f32)| c.0.min(c.1.clamp(LEAST, LONG_WORD));
    let need: f32 = columns.iter().map(least).sum();
    // Those with the most to say get the most of what is left.
    (need <= room).then(|| columns.iter().map(|c| least(c) + (room - need) * (c.0 - least(c)) / (all - need)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_is_read() {
        let t = Table::read(&["| File | What | Tests |", "|---|:-:|--:|", "| `a\\|b.ts` | one<br>two | 4 |", "| c.ts |", "| d | e | f | g |"]).unwrap();
        assert_eq!(t.head, ["File", "What", "Tests"]);
        assert_eq!(t.sides, [Align::Min, Align::Center, Align::Max]);
        assert_eq!(t.rows, [["`a|b.ts`", "one\ntwo", "4"], ["c.ts", "", ""], ["d", "e", "f | g"]]);
        assert_eq!(Table::read(&["|a|b|", "|-|-|"]).unwrap().rows.len(), 0);
        assert_eq!(cells("| a | |"), ["a", ""]);
        for no in [&["| a | b |"][..], &["| a |", "| b |"], &["|a|", "||"], &["|a|", "|:|"], &[]] {
            assert_eq!(Table::read(no), None, "{no:?}");
        }
    }

    #[test]
    fn columns_share_the_room() {
        assert_eq!(widths(300.0, &[(50.0, 20.0), (100.0, 30.0)]), Some(vec![100.0, 200.0]), "all of it is used");
        let got = widths(400.0, &[(80.0, 80.0), (900.0, 60.0), (300.0, 60.0)]).unwrap();
        assert!((got.iter().sum::<f32>() - 400.0).abs() < 0.1 && got[0] == 80.0 && got[1] > got[2] && got[2] >= LEAST, "{got:?}");
        assert_eq!(widths(300.0, &[(80.0, 80.0), (900.0, 60.0), (300.0, 60.0)]), None);
        assert_eq!(widths(40.0, &[(900.0, 60.0)]), Some(vec![40.0]), "a single column makes no groups");
    }

    /// Everything that is drawn: the words, and where.
    fn drawn(lines: &[&str], wide: f32) -> (Vec<(String, Rect)>, f32) {
        let table = Table::read(lines).unwrap();
        let ctx = egui::Context::default();
        let mut high = 0.0;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(wide, 900.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            table.show(ui);
            high = ui.min_rect().height();
        });
        out.textures_delta.clear();
        let texts = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect())),
            _ => None,
        });
        (texts.collect(), high)
    }

    #[test]
    fn nothing_is_lost_or_hidden() {
        let lines = ["| File | What it does now | Tests |", "|---|---|--:|", "| refund.ts | It stops refunds of nothing and tells the person why, in their own language | 4 |", "| orders.ts | It counts | 12 |"];
        for wide in [140.0, 200.0, 260.0, 330.0, 420.0, 600.0, 1200.0] {
            let (texts, high) = drawn(&lines, wide);
            for word in ["refund.ts", "It stops refunds of nothing and tells the person why, in their own language", "4", "orders.ts", "It counts", "12", "Tests"] {
                assert!(texts.iter().any(|t| t.0 == word), "{word} at {wide}");
            }
            for (i, (text, r)) in texts.iter().enumerate() {
                assert!(r.left() >= -1.0 && r.right() <= wide + 1.0 && r.bottom() <= high + 1.0, "{text} {r:?} at {wide}");
                for (other, o) in &texts[i + 1..] {
                    assert!(!r.shrink(1.5).intersects(o.shrink(1.5)), "{text} and {other} at {wide}");
                }
            }
        }
    }
}
