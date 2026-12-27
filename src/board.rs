//! Draws the card into a picture, for the window under the Windows icon. It uses the text and shapes of
//! the app's own window, but the processor instead of the graphics card, so it looks the same on every
//! PC and costs nothing while it is closed. A Mac draws the card with AppKit (`mac/panel.rs`).

use crate::card::{self, gauge_color, gauge_top, inks, pose, Area, Entry, Part, Tone, CELLS, EDGE, QUOTE_LINE, QUOTE_SIZE, BOX, STEP, FIGURE, INNER, LAST, LINE, RULE, WIDTH};
use crate::crew;
use crate::theme::{self, hues};
use egui::epaint::{Mesh, Primitive, Shadow, Vertex};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{pos2, vec2, Align2, Color32, FontFamily, FontId, ImageData, LayerId, Painter, Rect, TextureId, ViewportId};
use std::collections::HashMap;

/// Room around the card for its shadow.
pub const MARGIN: f64 = 16.0;

/// Red, green, blue and alpha, already multiplied with alpha, as Windows wants them.
pub struct Picture {
    pub rgba: Vec<[u8; 4]>,
    pub w: usize,
    pub h: usize,
}

/// How large the picture is, in points.
pub fn size(entries: &[Entry]) -> (f64, f64) {
    (WIDTH + 2.0 * MARGIN, card::layout(entries).1 + 2.0 * MARGIN)
}

/// The entry at a place of the picture, if a click there does something.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn at(entries: &[Entry], x: f64, y: f64) -> Option<&str> {
    let (x, y) = (x - MARGIN, y - MARGIN);
    let hit = |a: &Area| (a.x..a.x + a.w).contains(&x) && (a.y..a.y + a.h).contains(&y);
    let places = card::layout(entries).0;
    entries.iter().zip(&places).find(|(e, a)| !e.id.is_empty() && hit(a)).map(|(e, _)| e.id.as_str())
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::from_min_size(pos2(x as f32, y as f32), vec2(w as f32, h as f32))
}

/// Draws at a place of the card.
struct Pen<'a> {
    p: &'a Painter,
    x: f64,
    y: f64,
}

impl Pen<'_> {
    fn fill(&self, a: Area, radius: f32, c: Color32) {
        self.p.rect_filled(rect(self.x + a.x, self.y + a.y, a.w, a.h), radius, c);
    }

    fn width_of(&self, s: &str, size: f64, bold: bool) -> f64 {
        self.p.layout_no_wrap(s.into(), font(size, bold), Color32::WHITE).size().x.ceil().into()
    }

    /// Never cut: the lines were made to fit.
    fn code(&self, s: &str, a: Area) {
        let galley = self.p.layout_no_wrap(s.into(), FontId::monospace(QUOTE_SIZE as f32), hues().text);
        let r = rect(self.x + a.x, self.y + a.y, a.w, a.h);
        self.p.galley(Align2::LEFT_CENTER.align_size_within_rect(galley.size(), r).min, galley, hues().text);
    }

    fn middle(&self, s: &str, a: Area, c: Color32) {
        let r = rect(self.x + a.x, self.y + a.y, a.w, a.h);
        self.p.text(r.center(), Align2::CENTER_CENTER, s, font(12.5, true), c);
    }

    /// One line of text, cut with "…" where it does not fit.
    fn text(&self, s: &str, a: Area, size: f64, bold: bool, c: Color32, right: bool) {
        let mut job = LayoutJob::single_section(s.replace('\n', " "), TextFormat::simple(font(size, bold), c));
        job.wrap = TextWrapping::truncate_at_width(a.w.max(0.0) as f32);
        let galley = self.p.layout_job(job);
        let r = rect(self.x + a.x, self.y + a.y, a.w, a.h);
        let from = if right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER }.align_size_within_rect(galley.size(), r);
        self.p.galley(from.min, galley, c);
    }
}

fn font(size: f64, bold: bool) -> FontId {
    FontId::new(size as f32, if bold { FontFamily::Name("bold".into()) } else { FontFamily::Proportional })
}

fn area(x: f64, y: f64, w: f64, h: f64) -> Area {
    Area { x, y, w, h }
}

fn draw(pen: &Pen, part: &Part, w: f64, h: f64, hot: bool) {
    let all = area(0.0, 0.0, w, h);
    let line = area(INNER, 0.0, w - 2.0 * INNER, h);
    let marked = |c: Color32| {
        if hot {
            pen.fill(all, 8.0, c);
        }
    };
    match part {
        Part::Card { figure, tone, lines, side } => {
            let (ink, state) = inks(*tone);
            marked(hues().card_hi);
            let spot = rect(pen.x + INNER, pen.y + ((h - FIGURE) / 2.0).floor(), FIGURE, FIGURE);
            crew::figure(*figure).paint(pen.p, spot, pose(*tone), if hot { hues().card_hi } else { hues().bg });
            let left = INNER + FIGURE + 10.0;
            let turn = *tone == Tone::Turn;
            let mut side_width = pen.width_of(side, 12.0, turn).min(w * 0.42);
            let mut edge = w - INNER;
            if turn {
                pen.fill(area(edge - side_width - 16.0, ((h - 22.0) / 2.0).floor(), side_width + 16.0, 22.0), 5.0, hues().fire);
                edge -= 8.0;
            }
            pen.text(side, area(edge - side_width, 0.0, side_width, h), 12.0, turn, state, true);
            side_width += 2.0 * (w - INNER - edge);
            let room = w - INNER - side_width - 10.0 - left;
            let mut y = (h - LINE * lines.len() as f64) / 2.0;
            for (i, line) in lines.iter().enumerate() {
                let (size, bold, c) = match i {
                    0 => (13.5, true, ink),
                    _ => (12.0, false, if *tone == Tone::Sleeping { hues().faint } else { hues().dim }),
                };
                pen.text(line, area(left, y, room, LINE), size, bold, c, false);
                y += LINE;
            }
        }
        Part::Quote { lines } => {
            pen.fill(all, 6.0, hues().card);
            for (i, line) in lines.iter().enumerate() {
                pen.code(line, area(8.0, 6.0 + i as f64 * QUOTE_LINE, w - 10.0, QUOTE_LINE));
            }
        }
        Part::Deny { text } | Part::Look { text } => {
            pen.fill(all, 6.0, if hot { hues().border } else { hues().card_hi });
            pen.middle(text, all, hues().text);
        }
        Part::Steps { at, of, text } => {
            for i in 0..*of {
                pen.fill(area(i as f64 * (STEP + 4.0), ((h - STEP) / 2.0).floor(), STEP, STEP), 1.5, if i <= *at { hues().accent } else { hues().track });
            }
            let left = *of as f64 * (STEP + 4.0) + 6.0;
            pen.text(text, area(left, 0.0, w - left, h), 12.0, false, hues().dim, false);
        }
        Part::Pick { text, more, many, on } => {
            pen.fill(all, 6.0, if hot { hues().border } else { hues().card_hi });
            let mut left = INNER;
            if *many || *on {
                let y = ((h - BOX) / 2.0).floor();
                pen.fill(area(left, y, BOX, BOX), 2.5, if *on { hues().accent } else { hues().faint });
                if !on {
                    pen.fill(area(left + 1.5, y + 1.5, BOX - 3.0, BOX - 3.0), 1.5, hues().bg);
                }
                left += BOX + 9.0;
            }
            let wide = w - left - INNER;
            pen.text(text, if more.is_empty() { area(left, 0.0, wide, h) } else { area(left, 5.0, wide, LINE) }, 12.5, true, hues().text, false);
            if !more.is_empty() {
                pen.text(more, area(left, 21.0, wide, LINE), 11.5, false, hues().dim, false);
            }
        }
        Part::Allow { text, ready } => {
            pen.fill(all, 6.0, if !ready { hues().track } else if hot { hues().text } else { hues().accent });
            pen.middle(text, all, if *ready { hues().on_bright } else { hues().faint });
        }
        Part::Line { text } => {
            marked(hues().card_hi);
            pen.text(text, line, 12.5, false, hues().dim, false);
        }
        Part::Note { text } => pen.text(text, line, 13.0, false, hues().dim, false),
        Part::Limits(gauges) => {
            marked(hues().card);
            for (i, g) in gauges.iter().enumerate() {
                let y = 7.0 + gauge_top(gauges, i);
                if i == 0 || gauges[i - 1].agent != g.agent {
                    pen.text(g.agent, area(INNER, y, 56.0, 20.0), 12.5, true, hues().text, false);
                }
                pen.text(&g.window, area(INNER + 58.0, y, 48.0, 20.0), 12.0, false, hues().dim, false);
                let from = INNER + 108.0;
                let step = ((w - INNER - 44.0 - from) / CELLS as f64).floor();
                let lit = (g.percent as usize * CELLS).div_ceil(100);
                for k in 0..CELLS {
                    pen.fill(area(from + k as f64 * step, y + 6.0, step - 3.0, 8.0), 2.0, if k < lit { gauge_color(g.percent) } else { hues().track });
                }
                pen.text(&format!("{}%", g.percent), area(w - INNER - 40.0, y, 40.0, 20.0), 12.5, true, hues().text, true);
            }
        }
        Part::Open { text } => {
            marked(hues().card_hi);
            pen.text(text, line, 13.0, true, hues().text, false);
        }
        Part::Quit { text } => {
            marked(hues().card_hi);
            pen.text(text, line, 13.0, false, hues().dim, true);
        }
    }
}

struct Texture {
    pixels: Vec<Color32>,
    w: usize,
    h: usize,
}

/// Keeps the letters that were already drawn.
pub struct Board {
    ctx: egui::Context,
    textures: HashMap<TextureId, Texture>,
}

impl Board {
    pub fn new() -> Board {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        Board { ctx, textures: HashMap::new() }
    }

    /// `hot` is the entry under the pointer or chosen with the keys, `scale` the pixels per point.
    pub fn draw(&mut self, entries: &[Entry], hot: Option<&str>, scale: f32) -> Picture {
        let (places, high) = card::layout(entries);
        let (w, h) = size(entries);
        self.paint(w, h, scale, |p| {
            let card = rect(MARGIN, MARGIN, WIDTH, high);
            let shadow = Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(110) };
            p.add(shadow.as_shape(card, 14.0));
            p.rect_filled(card, 14.0, hues().border);
            p.rect_filled(card.shrink(1.0), 13.0, hues().bg);
            // The rule above "open" and "quit", which are always the last line.
            let pen = Pen { p, x: MARGIN, y: MARGIN };
            pen.fill(area(EDGE + INNER, high - EDGE - LAST - RULE, WIDTH - 2.0 * (EDGE + INNER), 1.0), 0.0, hues().border);
            for (e, a) in entries.iter().zip(&places) {
                let pen = Pen { p, x: MARGIN + a.x, y: MARGIN + a.y };
                draw(&pen, &e.part, a.w, a.h, !e.id.is_empty() && hot == Some(e.id.as_str()));
            }
        })
    }

    /// Any picture of this size in points.
    pub fn paint(&mut self, w: f64, h: f64, scale: f32, add: impl Fn(&Painter)) -> Picture {
        let mut input = egui::RawInput { screen_rect: Some(rect(0.0, 0.0, w, h)), ..Default::default() };
        input.viewports.entry(ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
        let mut out = self.ctx.run_pass(input, |ctx| {
            add(&ctx.layer_painter(LayerId::background()));
        });
        for (id, deltas) in std::mem::take(&mut out.textures_delta.set) {
            for delta in deltas {
                let ImageData::Color(new) = delta.image;
                let [w, h] = new.resolution();
                match (delta.pos, self.textures.get_mut(&id)) {
                    (Some([x, y]), Some(old)) => {
                        for row in 0..h {
                            let to = (y + row) * old.w + x;
                            old.pixels[to..to + w].copy_from_slice(&new.pixels()[row * w..(row + 1) * w]);
                        }
                    }
                    _ => drop(self.textures.insert(id, Texture { pixels: new.pixels().to_vec(), w, h })),
                }
            }
        }
        let (w, h) = ((w as f32 * scale).ceil() as usize, (h as f32 * scale).ceil() as usize);
        let mut picture = Picture { rgba: vec![[0; 4]; w * h], w, h };
        for shape in self.ctx.tessellate(out.shapes, out.pixels_per_point) {
            if let Primitive::Mesh(mesh) = shape.primitive {
                if let Some(texture) = self.textures.get(&mesh.texture_id) {
                    fill(&mut picture, &mesh, texture, scale);
                }
            }
        }
        for id in std::mem::take(&mut out.textures_delta.free) {
            self.textures.remove(&id);
        }
        picture
    }
}

/// Parts of a pixel that corners are rounded to. Whole numbers let neighbors meet without a gap or an overlap.
const FINE: f32 = 256.0;

fn fill(to: &mut Picture, mesh: &Mesh, texture: &Texture, scale: f32) {
    for corners in mesh.indices.chunks_exact(3) {
        triangle(to, [0, 1, 2].map(|i| mesh.vertices[corners[i] as usize]), texture, scale);
    }
}

fn triangle(to: &mut Picture, mut v: [Vertex; 3], texture: &Texture, scale: f32) {
    let place = |v: &Vertex| ((v.pos.x * scale * FINE).round() as i64, (v.pos.y * scale * FINE).round() as i64);
    let edge = |a: (i64, i64), b: (i64, i64), p: (i64, i64)| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    let mut c = [place(&v[0]), place(&v[1]), place(&v[2])];
    let mut whole = edge(c[0], c[1], c[2]);
    if whole == 0 {
        return;
    }
    if whole < 0 {
        v.swap(1, 2);
        c.swap(1, 2);
        whole = -whole;
    }
    // A pixel exactly on a line belongs to the triangle to the right of it or below it.
    let owns = |a: (i64, i64), b: (i64, i64)| i64::from(!(b.1 < a.1 || (b.1 == a.1 && b.0 > a.0)));
    let sides = [(c[1], c[2]), (c[2], c[0]), (c[0], c[1])];
    let least = sides.map(|(a, b)| owns(a, b));
    let one = FINE as i64;
    let range = |all: [i64; 3], end: usize| {
        let (low, high) = (all.into_iter().min().unwrap(), all.into_iter().max().unwrap());
        (low.div_euclid(one).clamp(0, end as i64), (high.div_euclid(one) + 1).clamp(0, end as i64))
    };
    let (left, right) = range(c.map(|p| p.0), to.w);
    let (top, bottom) = range(c.map(|p| p.1), to.h);
    let flat = v.iter().all(|x| x.uv == v[0].uv && x.color == v[0].color).then(|| tint(sample(texture, v[0].uv.x, v[0].uv.y), v[0].color.to_array().map(f32::from)));
    for y in top..bottom {
        // Many triangles are long and thin, so each row only visits the pixels inside.
        let (mut from, mut end) = (left, right);
        let start = sides.map(|(a, b)| edge(a, b, (one / 2, y * one + one / 2)));
        let step = sides.map(|(a, b)| (a.1 - b.1) * one);
        for i in 0..3 {
            let missing = least[i] - start[i];
            match step[i] {
                0 if missing > 0 => end = from,
                0 => {}
                s if s > 0 => from = from.max(-(-missing).div_euclid(s)),
                s => end = end.min((-missing).div_euclid(-s) + 1),
            }
        }
        for x in from..end {
            let far = [0, 1, 2].map(|i| start[i] + step[i] * x);
            let ink = flat.unwrap_or_else(|| {
                let part = far.map(|f| f as f32 / whole as f32);
                let mix = |f: &dyn Fn(&Vertex) -> f32| (0..3).map(|i| f(&v[i]) * part[i]).sum::<f32>();
                let color = [0, 1, 2, 3].map(|k| mix(&|v| f32::from(v.color.to_array()[k])));
                tint(sample(texture, mix(&|v| v.uv.x), mix(&|v| v.uv.y)), color)
            });
            let under = &mut to.rgba[y as usize * to.w + x as usize];
            let through = 1.0 - ink[3] / 255.0;
            for k in 0..4 {
                under[k] = (ink[k] + f32::from(under[k]) * through + 0.5).min(255.0) as u8;
            }
        }
    }
}

fn tint(texel: [f32; 4], color: [f32; 4]) -> [f32; 4] {
    [0, 1, 2, 3].map(|k| texel[k] * color[k] / 255.0)
}

/// Between the four nearest points of the texture, like a graphics card.
fn sample(t: &Texture, u: f32, v: f32) -> [f32; 4] {
    let (w, h) = (t.w, t.h);
    let (x, y) = ((u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32), (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32));
    let (left, top, fx, fy) = (x as usize, y as usize, x.fract(), y.fract());
    let get = |x: usize, y: usize| t.pixels[y.min(h - 1) * w + x.min(w - 1)].to_array().map(f32::from);
    let (a, b, c, d) = (get(left, top), get(left + 1, top), get(left, top + 1), get(left + 1, top + 1));
    [0, 1, 2, 3].map(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
}

/// The card as a PNG picture, to look at it without opening it.
#[cfg(debug_assertions)]
pub fn png(entries: &[Entry], scale: f32) -> Option<Vec<u8>> {
    let p = Board::new().draw(entries, None, scale);
    // On gray, so that the shadow is there to see.
    let rgba = p.rgba.iter().flat_map(|c| [0, 1, 2].map(|k| c[k] + (128 * (255 - u32::from(c[3])) / 255) as u8).into_iter().chain([255])).collect();
    crate::pixels::png(&crate::pixels::Image { rgba, w: p.w, h: p.h })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<Entry> {
        let entry = |id: &str, part| Entry { id: id.into(), part };
        let card = Part::Card { figure: 1, tone: Tone::Turn, lines: vec!["제목".into(), "shop".into(), "May I?".into()], side: "2분째".into() };
        vec![entry("a", card), entry("", Part::Note { text: "n".into() }), entry("o", Part::Open { text: "Open".into() }), entry("q", Part::Quit { text: "Quit".into() })]
    }

    #[test]
    fn every_scale_gives_a_full_card() {
        let (all, mut board) = (entries(), Board::new());
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let p = board.draw(&all, None, scale);
            let (w, h) = size(&all);
            assert_eq!((p.w, p.h), ((w as f32 * scale).ceil() as usize, (h as f32 * scale).ceil() as usize));
            let get = |x: f64, y: f64| p.rgba[(y as f32 * scale) as usize * p.w + (x as f32 * scale) as usize];
            assert_eq!(get(0.5, 0.5)[3], 0, "nothing in the corner");
            assert_eq!(get(MARGIN + 5.0, h / 2.0), [0x27, 0x1A, 0x18, 255]);
            assert_eq!(get(MARGIN + EDGE + 4.0, MARGIN + EDGE + 31.0), [0x27, 0x1A, 0x18, 255], "a card has no color of its own");
            let fire: Vec<usize> = (0..p.rgba.len()).filter(|i| p.rgba[*i] == [0xFF, 0x5A, 0x3C, 255]).map(|i| i % p.w).collect();
            assert!(fire.len() as f32 > 300.0 * scale * scale, "fire behind the time");
            assert!(fire.iter().all(|x| *x > p.w / 2), "and nowhere else");
            // Neither gaps nor overlaps inside of the card.
            for y in (MARGIN as usize + 14)..(h - MARGIN) as usize - 14 {
                assert_eq!(get(w / 2.0, y as f64)[3], 255);
            }
            assert!(p.rgba.iter().all(|c| c[..3].iter().all(|k| *k <= c[3])), "colors are multiplied with alpha");
        }
    }

    #[test]
    fn letters_are_drawn_and_the_pointer_shows() {
        let (all, mut board) = (entries(), Board::new());
        let (cold, hot, again) = (board.draw(&all, None, 1.0).rgba, board.draw(&all, Some("o"), 1.0).rgba, board.draw(&all, None, 1.0).rgba);
        assert!(cold == again && cold != hot);
        let dark = cold.iter().filter(|c| c[0] < 0x40 && c[1] < 0x20 && c[3] == 255).count();
        assert!(dark > 200);
        let bright = cold.iter().filter(|c| c[0] > 0xF0 && c[1] > 0xE0).count();
        assert!(bright > 30, "{bright} pixels of light text");
    }

    /// What would be allowed from now on is never cut.
    #[test]
    fn the_widest_rule_fits() {
        let mut board = Board::new();
        board.draw(&entries(), None, 1.0);
        for letter in ["i", "m", "W", "a", "0", "*", "_", "@", "-", "/", "한", " a"] {
            let rule = (1..60).map(|n| crate::ask::Always { rules: vec![letter.repeat(n)], session: false }).filter_map(|a| a.short(true)).next_back().unwrap();
            let p = board.ctx.layer_painter(LayerId::background());
            let wide = p.layout_no_wrap(rule.clone(), font(11.5, false), Color32::WHITE).size().x;
            assert!(f64::from(wide) <= WIDTH - 2.0 * EDGE - card::INDENT - 3.0 * INNER, "{rule}: {wide}");
        }
    }

    #[test]
    fn a_click_finds_its_entry() {
        let all = entries();
        let (_, h) = size(&all);
        assert_eq!(at(&all, MARGIN + 50.0, MARGIN + 30.0), Some("a"));
        assert_eq!(at(&all, MARGIN + 50.0, MARGIN + 95.0), None, "a note");
        assert_eq!(at(&all, MARGIN + 50.0, h - MARGIN - 20.0), Some("o"));
        assert_eq!(at(&all, MARGIN + 300.0, h - MARGIN - 20.0), Some("q"));
        assert_eq!(at(&all, 4.0, 50.0), None, "the shadow");
    }
}
