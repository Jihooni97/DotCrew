//! Draws a terminal and passes on what the person does in it: keys, Hangul on its way, the mouse and the wheel.

use crate::settings::{tr, Lang};
use crate::term::{self, Cell, Cursor, Link, Shell, Size, View};
use crate::theme::hues;
use alacritty_terminal::term::TermMode;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Event, EventFilter, FontId, ImeEvent, Key, Pos2, Rect, Sense, Stroke, Ui, Vec2};

const TEXT: f32 = 13.0;
/// Two clicks belong together within this many seconds.
const TOGETHER: f64 = 0.35;

/// What the window remembers about a terminal.
#[derive(Default)]
pub struct Eye {
    /// Hangul that is not finished yet. It belongs to the input method until then.
    on_its_way: String,
    /// The rest of a turn of the wheel that is less than a line.
    wheel: f32,
    /// Moment, picture, place and number of the last clicks.
    clicks: (f64, u64, (usize, usize), u32),
    /// The person marks text, or a program follows the mouse.
    pulls: Option<Pull>,
    had_focus: bool,
    /// The keys go here next.
    pub wanted: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Pull {
    Marks,
    Tells((usize, usize)),
}

struct Grid {
    area: Rect,
    cell: Vec2,
    scale: f32,
}

impl Grid {
    fn at(&self, row: usize, column: usize) -> Pos2 {
        self.area.min + Vec2::new(column as f32 * self.cell.x, row as f32 * self.cell.y)
    }

    fn rect(&self, row: usize, column: usize, cells: usize) -> Rect {
        Rect::from_min_size(self.at(row, column), Vec2::new(self.cell.x * cells as f32, self.cell.y))
    }

    /// Row, column, and whether it is the right half of the letter.
    fn place(&self, at: Pos2, size: Size) -> (usize, usize, bool) {
        let to = (at - self.area.min) / self.cell;
        let column = to.x.clamp(0.0, size.columns as f32 - 0.01);
        (to.y.clamp(0.0, size.lines as f32 - 0.01) as usize, column as usize, column.fract() >= 0.5)
    }
}

fn font() -> FontId {
    FontId::monospace(TEXT)
}

/// The size of a letter, in whole pixels of the screen, and what a letter of the font lacks to that.
fn measure(ui: &Ui) -> (Vec2, f32) {
    let scale = ui.ctx().pixels_per_point();
    let (wide, high) = ui.ctx().fonts_mut(|f| (f.glyph_width(&font(), 'M'), f.row_height(&font())));
    let cell = Vec2::new((wide * scale).round().max(1.0), (high * 1.12 * scale).round().max(1.0)) / scale;
    (cell, cell.x - wide)
}

/// How many letters fit into this much room.
pub fn fits(ui: &Ui, room: Vec2) -> Size {
    let (cell, _) = measure(ui);
    let scale = ui.ctx().pixels_per_point();
    let count = |room: f32, one: f32, least: f32| (room / one).floor().clamp(least, 1000.0) as usize;
    Size { columns: count(room.x, cell.x, 10.0), lines: count(room.y, cell.y, 3.0), cell: ((cell.x * scale) as u16, (cell.y * scale) as u16) }
}

/// The terminal in all of the room that is left. Gives back a link that was clicked.
pub fn show(ui: &mut Ui, id: egui::Id, shell: &Shell, eye: &mut Eye, lang: Lang) -> Option<String> {
    let scale = ui.ctx().pixels_per_point();
    let whole = ui.available_rect_before_wrap();
    let size = fits(ui, whole.size());
    let (cell, gap) = measure(ui);
    let area = Rect::from_min_size((whole.min * scale).round() / scale, Vec2::new(size.columns as f32, size.lines as f32) * cell);
    let grid = Grid { area, cell, scale };
    shell.resize(size);

    let resp = ui.interact(whole, id, Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Terminal, true, tr(lang, "터미널", "Terminal")));
    if std::mem::take(&mut eye.wanted) || ui.input(|i| i.pointer.any_pressed()) && resp.contains_pointer() {
        resp.request_focus();
    }
    let focused = resp.has_focus();
    if focused {
        let all = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
        ui.memory_mut(|m| m.set_focus_lock_filter(id, all));
        keys(ui, shell, eye, &ui.input(|i| i.filtered_events(&all)));
    } else {
        eye.on_its_way.clear();
    }
    if focused != eye.had_focus {
        eye.had_focus = focused;
        if shell.mode().contains(TermMode::FOCUS_IN_OUT) {
            shell.say(if focused { *b"\x1b[I" } else { *b"\x1b[O" });
        }
    }
    let link = mouse(ui, &resp, shell, eye, &grid, size);

    let view = shell.view();
    paint(ui, &grid, gap, &view, focused, &eye.on_its_way);
    if let Some(link) = &link {
        let line = Stroke::new(1.0, hues().accent);
        for (row, column) in &link.cells {
            let r = grid.rect(*row, *column, 1);
            ui.painter().hline(r.x_range(), r.bottom() - 1.0, line);
        }
    }
    place_of_way_up(ui, whole, &view, size);
    if focused {
        // The input method shows its list next to the cursor.
        let at = view.cursor.map_or(area.left_bottom(), |(row, column, ..)| grid.at(row, column));
        let cursor_rect = Rect::from_min_size(at, Vec2::new(1.0, cell.y));
        ui.output_mut(|o| o.ime = Some(egui::output::IMEOutput { purpose: egui::IMEPurpose::Terminal, rect: whole, cursor_rect, should_interrupt_composition: false }));
    }
    let clicked = resp.clicked() && shell.marked().is_none();
    if let Some(link) = link {
        let tip = tr(lang, "누르면 열려요", "A click opens it");
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text_at_pointer(format!("{}\n{tip}", link.url));
        return clicked.then_some(link.url);
    }
    resp.on_hover_cursor(egui::CursorIcon::Text);
    None
}

fn keys(ui: &Ui, shell: &Shell, eye: &mut Eye, events: &[Event]) {
    for event in events {
        match event {
            Event::Text(text) => shell.type_in(text.as_bytes()),
            Event::Ime(ImeEvent::Preedit { text, .. }) => eye.on_its_way = text.chars().filter(|c| !c.is_control()).collect(),
            Event::Ime(ImeEvent::Commit(text)) => {
                eye.on_its_way.clear();
                // The key itself comes as well.
                if !text.is_empty() && text != "\n" && text != "\r" {
                    shell.type_in(text.as_bytes());
                }
            }
            Event::Paste(text) => shell.paste(text),
            Event::Copy => match shell.marked() {
                Some(text) => {
                    ui.ctx().copy_text(text);
                    shell.unmark();
                }
                // On Windows the same keys stop a program.
                None if cfg!(windows) => shell.type_in([3]),
                None => {}
            },
            Event::Cut if cfg!(windows) => shell.type_in([24]),
            Event::Key { key: Key::K, pressed: true, modifiers, .. } if modifiers.mac_cmd => shell.clear(),
            Event::Key { key: key @ (Key::PageUp | Key::PageDown), pressed: true, modifiers, .. } if modifiers.shift => shell.page(*key == Key::PageUp),
            Event::Key { key, pressed: true, modifiers, .. } => {
                if let Some(bytes) = term::key_bytes(*key, *modifiers, shell.mode()) {
                    shell.type_in(bytes);
                }
            }
            _ => {}
        }
    }
}

/// Marks text, turns the wheel and tells programs about it. Gives back the link under the pointer.
fn mouse(ui: &Ui, resp: &egui::Response, shell: &Shell, eye: &mut Eye, grid: &Grid, size: Size) -> Option<Link> {
    let (at, down, released, held, now) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down(), i.pointer.primary_released(), i.modifiers, i.time));
    // On a slow computer several of them come between two pictures.
    let presses: Vec<Pos2> = ui.input(|i| {
        let press = |e: &Event| if let Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, .. } = e { Some(*pos) } else { None };
        i.events.iter().filter_map(press).filter(|at| resp.rect.contains(*at)).collect()
    });
    let at = at?;
    let (row, column, right) = grid.place(at, size);
    let mode = shell.mode();
    let tells = mode.intersects(TermMode::MOUSE_MODE) && !held.shift;
    let tell = |button, pressed| {
        if let Some(bytes) = term::mouse_bytes(button, row, column, pressed, held, mode) {
            shell.say(bytes);
        }
    };
    let pressed = !presses.is_empty();
    if pressed && resp.contains_pointer() {
        if tells {
            tell(0, true);
            eye.pulls = Some(Pull::Tells((row, column)));
        } else {
            let picture = ui.ctx().cumulative_frame_nr();
            for at in presses {
                let (row, column, right) = grid.place(at, size);
                let (when, last, place, count) = eye.clicks;
                // Without a picture between them the moments say how slow the computer is, and not the person.
                let together = now - when < TOGETHER || picture <= last + 1;
                let count = if count > 0 && together && place == (row, column) { count % 3 + 1 } else { 1 };
                eye.clicks = (now, picture, (row, column), count);
                shell.mark(row, column, right, count);
            }
            eye.pulls = Some(Pull::Marks);
        }
    }
    match eye.pulls {
        Some(Pull::Marks) if down => {
            // Past the edge the text comes along.
            if at.y < grid.area.top() || at.y > grid.area.bottom() {
                shell.scroll(if at.y < grid.area.top() { 1 } else { -1 });
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
            }
            shell.mark_to(row, column, right);
        }
        Some(Pull::Tells(last)) if down => {
            if last != (row, column) && mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION) {
                tell(32, true);
                eye.pulls = Some(Pull::Tells((row, column)));
            }
        }
        Some(pull) if released || !down => {
            if matches!(pull, Pull::Tells(_)) {
                tell(0, false);
            }
            eye.pulls = None;
        }
        _ => {}
    }
    if !resp.contains_pointer() {
        return None;
    }
    eye.wheel += ui.input(|i| i.smooth_scroll_delta().y) / grid.cell.y;
    let lines = eye.wheel.trunc();
    eye.wheel -= lines;
    if lines != 0.0 {
        let up = lines > 0.0;
        for _ in 0..if tells || mode.contains(TermMode::ALT_SCREEN) { lines.abs() as usize } else { 0 } {
            if tells {
                tell(if up { 64 } else { 65 }, true);
            } else if mode.contains(TermMode::ALTERNATE_SCROLL) {
                // Programs with the whole screen, such as a pager, take it as arrows.
                shell.say(term::key_bytes(if up { Key::ArrowUp } else { Key::ArrowDown }, Default::default(), mode).unwrap_or_default());
            }
        }
        if !tells && !mode.contains(TermMode::ALT_SCREEN) {
            shell.scroll(lines as i32);
        }
    }
    if tells || down && eye.pulls.is_some() && !pressed { None } else { shell.link_at(row, column) }
}

fn paint(ui: &Ui, grid: &Grid, gap: f32, view: &View, focused: bool, on_its_way: &str) {
    let painter = ui.painter().with_clip_rect(grid.area.expand(1.0).intersect(ui.clip_rect()));
    let mut squares: Vec<(Rect, Color32)> = Vec::new();
    for (row, cells) in view.rows.iter().enumerate() {
        let mut from = 0;
        while from < cells.len() {
            let color = cells[from].bg;
            let to = from + cells[from..].iter().take_while(|c| c.bg == color).count();
            if let Some(color) = color {
                squares.push((grid.rect(row, from, to - from), color));
            }
            from = to;
        }
    }
    let ground = |c: &Cell| c.bg.unwrap_or(hues().code);
    // Boxes and blocks have to touch each other, so they do not come from a font.
    for (row, cells) in view.rows.iter().enumerate() {
        for (column, c) in cells.iter().enumerate().filter(|(_, c)| ('\u{2500}'..='\u{259f}').contains(&c.c)) {
            squares.extend(shapes(c.c, grid.rect(row, column, 1), grid.scale).into_iter().flatten().map(|(r, strength)| (r, ground(c).lerp_to_gamma(c.fg, strength))));
        }
    }
    let cursor = view.cursor.map(|(row, column, shape, wide)| (grid.rect(row, column, 1 + wide as usize), shape));
    let is_block = focused && on_its_way.is_empty() && matches!(cursor, Some((_, Cursor::Block)));
    if let Some((r, shape)) = cursor.filter(|_| focused && on_its_way.is_empty()) {
        let r = match shape {
            Cursor::Block => r,
            Cursor::Line => r.with_max_x(r.left() + 2.0),
            Cursor::Under => r.with_min_y(r.bottom() - 2.0),
        };
        squares.push((r, hues().accent));
    }
    crate::icons::squares(&painter, squares.into_iter());

    for (row, cells) in view.rows.iter().enumerate() {
        let mut column = 0;
        while column < cells.len() {
            let c = cells[column];
            let start = column;
            column += 1;
            let is_drawn = ('\u{2500}'..='\u{259f}').contains(&c.c) && shapes(c.c, Rect::ZERO, 1.0).is_some();
            if (c.c == ' ' || is_drawn) && !c.under && !c.through {
                continue;
            }
            let on_cursor = |column: usize| is_block && view.cursor.is_some_and(|v| (v.0, v.1) == (row, column));
            let mut text = String::from(c.c);
            if c.c.is_ascii() && !on_cursor(start) {
                while let Some(next) = cells.get(column).filter(|n| n.c.is_ascii() && (n.fg, n.bg, n.bold, n.italic, n.under, n.through) == (c.fg, c.bg, c.bold, c.italic, c.under, c.through) && !on_cursor(column)) {
                    text.push(next.c);
                    column += 1;
                }
            }
            let ink = if on_cursor(start) { hues().on_bright } else { term::readable(c.fg, ground(&c)) };
            let place = grid.rect(row, start, if c.wide { 2 } else { column - start });
            if is_drawn {
                // Only its line.
            } else if c.c.is_ascii() {
                write(&painter, place, &text, ink, &c, gap);
            } else {
                // From another font: in the middle of its place, and no wider than that.
                write_one(&painter, place, c.c, ink, &c);
            }
            if c.under {
                painter.hline(place.x_range(), place.bottom() - 1.0, Stroke::new(1.0, ink));
            }
            if c.through {
                painter.hline(place.x_range(), place.center().y, Stroke::new(1.0, ink));
            }
        }
    }
    let Some((r, _)) = cursor else { return };
    if !focused {
        painter.rect_stroke(r, 0.0, Stroke::new(1.0, hues().faint), egui::StrokeKind::Inside);
    } else if !on_its_way.is_empty() {
        // Hangul that is not finished stands over what is there.
        let galley = painter.layout_no_wrap(on_its_way.into(), font(), hues().text);
        let wide = (galley.size().x / grid.cell.x).ceil().max(2.0) * grid.cell.x;
        let left = r.left().min(grid.area.right() - wide).max(grid.area.left());
        let place = Rect::from_min_size(Pos2::new(left, r.top()), Vec2::new(wide, r.height()));
        painter.rect_filled(place, 0.0, hues().selected);
        painter.galley(Pos2::new(left, place.center().y - galley.size().y / 2.0), galley, hues().text);
        painter.hline(place.x_range(), place.bottom() - 1.0, Stroke::new(2.0, hues().accent));
    }
}

/// Letters of the font for program text, each in its own place.
fn write(painter: &egui::Painter, place: Rect, text: &str, ink: Color32, c: &Cell, gap: f32) {
    let format = TextFormat { font_id: font(), color: ink, italics: c.italic, extra_letter_spacing: gap, ..Default::default() };
    let galley = painter.layout_job(LayoutJob { wrap: egui::text::TextWrapping::no_max_width(), ..LayoutJob::single_section(text.into(), format) });
    put(painter, Pos2::new(place.left(), place.center().y - galley.size().y / 2.0), galley, ink, c.bold);
}

fn write_one(painter: &egui::Painter, place: Rect, letter: char, ink: Color32, c: &Cell) {
    let lay = |size: f32| {
        let format = TextFormat { font_id: FontId::monospace(size), color: ink, italics: c.italic, ..Default::default() };
        painter.layout_job(LayoutJob::single_section(letter.into(), format))
    };
    // Hangul is narrower than the two places it has, so it may be a little larger.
    let mut galley = lay(if c.wide { TEXT + 1.5 } else { TEXT });
    let wide = galley.size().x;
    if wide > place.width() * 1.15 {
        galley = lay((TEXT * place.width() * 1.1 / wide).max(6.0));
    }
    put(painter, place.center() - galley.size() / 2.0, galley, ink, c.bold);
}

/// There is no bold font for program text, so bold is written twice, a pixel apart.
fn put(painter: &egui::Painter, at: Pos2, galley: std::sync::Arc<egui::Galley>, ink: Color32, bold: bool) {
    if bold {
        painter.galley(at + Vec2::new(1.0 / painter.ctx().pixels_per_point(), 0.0), galley.clone(), ink);
    }
    painter.galley(at, galley, ink);
}

/// Up, right, down, left: how thick the line of a box is on each side.
fn arms(c: char) -> Option<[u8; 4]> {
    Some(match c {
        '─' | '╌' | '┄' | '┈' => [0, 1, 0, 1],
        '━' | '╍' | '┅' | '┉' => [0, 2, 0, 2],
        '│' | '╎' | '┆' | '┊' => [1, 0, 1, 0],
        '┃' | '╏' | '┇' | '┋' => [2, 0, 2, 0],
        '┌' | '╭' => [0, 1, 1, 0],
        '┏' => [0, 2, 2, 0],
        '┐' | '╮' => [0, 0, 1, 1],
        '┓' => [0, 0, 2, 2],
        '└' | '╰' => [1, 1, 0, 0],
        '┗' => [2, 2, 0, 0],
        '┘' | '╯' => [1, 0, 0, 1],
        '┛' => [2, 0, 0, 2],
        '├' => [1, 1, 1, 0],
        '┣' => [2, 2, 2, 0],
        '┤' => [1, 0, 1, 1],
        '┫' => [2, 0, 2, 2],
        '┬' => [0, 1, 1, 1],
        '┳' => [0, 2, 2, 2],
        '┴' => [1, 1, 0, 1],
        '┻' => [2, 2, 0, 2],
        '┼' => [1, 1, 1, 1],
        '╋' => [2, 2, 2, 2],
        '╴' => [0, 0, 0, 1],
        '╵' => [1, 0, 0, 0],
        '╶' => [0, 1, 0, 0],
        '╷' => [0, 0, 1, 0],
        '╸' => [0, 0, 0, 2],
        '╹' => [2, 0, 0, 0],
        '╺' => [0, 2, 0, 0],
        '╻' => [0, 0, 2, 0],
        _ => return None,
    })
}

/// The rectangles that such a letter consists of, and how strong they are. `None` for those that the font draws.
fn shapes(c: char, r: Rect, scale: f32) -> Option<Vec<(Rect, f32)>> {
    let snap = |v: f32| (v * scale).round() / scale;
    let part = |x0: f32, y0: f32, x1: f32, y1: f32| {
        let to = |x: f32, y: f32| Pos2::new(snap(r.left() + r.width() * x), snap(r.top() + r.height() * y));
        (Rect::from_min_max(to(x0, y0), to(x1, y1)), 1.0)
    };
    if let Some([up, right, down, left]) = arms(c) {
        let thick = |n: u8| n as f32 * (scale.round().max(1.0) / scale);
        let most = thick(up.max(right).max(down).max(left));
        let (x, y) = (snap(r.center().x - most / 2.0), snap(r.center().y - most / 2.0));
        let sides = [
            (up, Rect::from_min_max(Pos2::new(x, r.top()), Pos2::new(x + thick(up), y + most))),
            (right, Rect::from_min_max(Pos2::new(x, y), Pos2::new(r.right(), y + thick(right)))),
            (down, Rect::from_min_max(Pos2::new(x, y), Pos2::new(x + thick(down), r.bottom()))),
            (left, Rect::from_min_max(Pos2::new(r.left(), y), Pos2::new(x + most, y + thick(left)))),
        ];
        return Some(sides.into_iter().filter(|(n, _)| *n > 0).map(|(_, r)| (r, 1.0)).collect());
    }
    // Upper left, upper right, lower left, lower right.
    let quarters = |q: [bool; 4]| {
        let all = [part(0.0, 0.0, 0.5, 0.5), part(0.5, 0.0, 1.0, 0.5), part(0.0, 0.5, 0.5, 1.0), part(0.5, 0.5, 1.0, 1.0)];
        all.into_iter().zip(q).filter(|(_, on)| *on).map(|(r, _)| r).collect()
    };
    let eighth = |from: char| (c as u32 - from as u32) as f32 / 8.0;
    Some(match c {
        '▀' => vec![part(0.0, 0.0, 1.0, 0.5)],
        '▁'..='█' => vec![part(0.0, 1.0 - eighth('▀'), 1.0, 1.0)],
        '▉'..='▏' => vec![part(0.0, 0.0, 1.0 - eighth('█'), 1.0)],
        '▐' => vec![part(0.5, 0.0, 1.0, 1.0)],
        '░' => vec![(r, 0.25)],
        '▒' => vec![(r, 0.5)],
        '▓' => vec![(r, 0.75)],
        '▔' => vec![part(0.0, 0.0, 1.0, 0.125)],
        '▕' => vec![part(0.875, 0.0, 1.0, 1.0)],
        '▖' => quarters([false, false, true, false]),
        '▗' => quarters([false, false, false, true]),
        '▘' => quarters([true, false, false, false]),
        '▙' => quarters([true, false, true, true]),
        '▚' => quarters([true, false, false, true]),
        '▛' => quarters([true, true, true, false]),
        '▜' => quarters([true, true, false, true]),
        '▝' => quarters([false, true, false, false]),
        '▞' => quarters([false, true, true, false]),
        '▟' => quarters([false, true, true, true]),
        _ => return None,
    })
}

/// A thin bar while the person has gone up, so that it is clear that there is more below.
fn place_of_way_up(ui: &Ui, whole: Rect, view: &View, size: Size) {
    if view.up == 0 {
        return;
    }
    let all = (view.above + size.lines) as f32;
    let high = (whole.height() * size.lines as f32 / all).max(24.0);
    let top = whole.top() + (whole.height() - high) * (view.above - view.up) as f32 / view.above.max(1) as f32;
    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(whole.right() - 4.0, top), Vec2::new(4.0, high)), 2.0, hues().control_border);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_touch_each_other() {
        let r = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(8.0, 17.0));
        let all = |c| shapes(c, r, 2.0).unwrap().into_iter().map(|s| s.0).reduce(|a, b| a.union(b)).unwrap();
        assert_eq!(all('█'), r);
        assert_eq!(all('┼'), r);
        assert_eq!((all('─').left(), all('─').right()), (10.0, 18.0));
        assert_eq!((all('╭').right(), all('╭').bottom()), (18.0, 37.0));
        assert_eq!((all('▄').bottom(), all('▄').left()), (37.0, 10.0));
        assert_eq!(all('▌').right(), 14.0);
        // Corners meet the lines next to them.
        assert_eq!(shapes('╮', r, 2.0).unwrap()[1].0.y_range(), all('─').y_range());
        assert!(shapes('═', r, 2.0).is_none());
    }

    /// Runs one frame with the terminal in all of the window.
    fn frame(ctx: &egui::Context, shell: &Shell, eye: &mut Eye, events: Vec<Event>) {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 300.0))), events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            show(ui, egui::Id::unique("t"), shell, eye, Lang::Ko);
        });
        out.textures_delta.clear();
    }

    fn press(key: Key, modifiers: egui::Modifiers) -> Event {
        Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers }
    }

    /// The events of an input method for Hangul, as the window hands them over.
    #[test]
    fn hangul_is_put_together_before_it_is_sent() {
        let ctx = egui::Context::default();
        let shell = Shell::sample("$ ", Size { columns: 40, lines: 10, cell: (8, 16) }, ctx.clone());
        let mut eye = Eye { wanted: true, ..Default::default() };
        frame(&ctx, &shell, &mut eye, vec![]);
        shell.said();
        let on_its_way = |text: &str| Event::Ime(ImeEvent::Preedit { text: text.into(), active_range_chars: None });
        for text in ["ㅎ", "하", "한"] {
            frame(&ctx, &shell, &mut eye, vec![on_its_way(text)]);
            assert_eq!((eye.on_its_way.as_str(), shell.said().as_str()), (text, ""));
        }
        // The next letter begins, and then Enter ends the word and the line.
        frame(&ctx, &shell, &mut eye, vec![Event::Ime(ImeEvent::Commit("한".into())), on_its_way("ㄱ")]);
        assert_eq!((eye.on_its_way.as_str(), shell.said().as_str()), ("ㄱ", "한"));
        frame(&ctx, &shell, &mut eye, vec![on_its_way("글")]);
        frame(&ctx, &shell, &mut eye, vec![on_its_way(""), Event::Ime(ImeEvent::Commit("글".into())), press(Key::Enter, Default::default())]);
        assert_eq!((eye.on_its_way.as_str(), shell.said().as_str()), ("", "글\r"));
        // Given up in the middle.
        frame(&ctx, &shell, &mut eye, vec![on_its_way("ㅎ")]);
        frame(&ctx, &shell, &mut eye, vec![on_its_way(""), press(Key::C, egui::Modifiers::CTRL)]);
        assert_eq!(shell.said(), "\x03");
        frame(&ctx, &shell, &mut eye, vec![Event::Text("a".into()), press(Key::Tab, Default::default()), press(Key::ArrowLeft, Default::default()), Event::Paste("x\ny".into())]);
        assert_eq!(shell.said(), "a\t\x1b[Dx\ry");
    }

    /// Runs the clicks of a mouse, as many of its events in each picture, and says what is marked then.
    fn marked_by(clicks: usize, each: &[usize], seconds: f64) -> Option<String> {
        let ctx = egui::Context::default();
        let shell = Shell::sample("one two", Size { columns: 40, lines: 10, cell: (8, 16) }, ctx.clone());
        let (mut eye, mut time) = (Eye::default(), 1.0);
        let at = Pos2::new(6.0, 6.0);
        let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let mut draw = |events: Vec<Event>| {
            time += seconds;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 300.0))), time: Some(time), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                show(ui, egui::Id::unique("t"), &shell, &mut eye, Lang::Ko);
            });
            out.textures_delta.clear();
        };
        for _ in 0..2 {
            draw(vec![Event::PointerMoved(at)]);
        }
        let mut events = (0..clicks).flat_map(|_| [true, false]).map(button);
        for n in each {
            draw(events.by_ref().take(*n).collect());
        }
        assert!(events.next().is_none());
        let marked = shell.marked();
        draw(vec![Event::Copy]);
        assert_eq!(shell.marked(), None);
        marked
    }

    #[test]
    fn a_word_is_marked_with_two_clicks() {
        for each in [&[1, 1, 1, 1][..], &[4], &[3, 1], &[2, 2], &[1, 3], &[1, 2, 1]] {
            assert_eq!(marked_by(2, each, 0.02).as_deref(), Some("one"), "{each:?}");
        }
        // As on a computer that needs a third of a second and more for a picture.
        for each in [&[4][..], &[3, 1], &[2, 2], &[1, 2, 1]] {
            assert_eq!(marked_by(2, each, 0.4).as_deref(), Some("one"), "slow: {each:?}");
        }
        // One click after the other, with time between them, marks nothing.
        assert_eq!(marked_by(2, &[1, 1, 0, 0, 1, 1], 0.2), None);
        assert_eq!(marked_by(1, &[2], 0.4), None);
        // A third one takes the line.
        for each in [&[1, 1, 1, 1, 1, 1][..], &[6], &[3, 3]] {
            assert_eq!(marked_by(3, each, 0.05).as_deref().map(str::trim_end), Some("one two"), "{each:?}");
        }
    }
}
