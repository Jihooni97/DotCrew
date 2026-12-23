//! A small pixel figure for each project. It is put together from parts, and the project's name picks
//! them, so a project looks the same everywhere without anyone choosing.

use egui::{Color32, CornerRadius, Painter, Rect, Vec2};

pub const COLS: usize = 8;
pub const ROWS: usize = 7;

/// Left halves; the right one is the mirror image. "#" is body, "o" an eye.
const HEADS: [[&str; 2]; 7] = [
    ["....", "..##"],
    ["#...", ".###"],
    [".#..", "..##"],
    ["...#", "..##"],
    [".##.", ".###"],
    ["..#.", "####"],
    ["##..", "####"],
];
const FACES: [[&str; 3]; 6] = [
    ["####", "##o#", "####"],
    ["####", "#o##", "####"],
    ["##o#", "##o#", "####"],
    ["####", "#oo#", "####"],
    [".###", "##o#", "#.##"],
    ["#.##", "##o#", ".###"],
];
const FEET: [[&str; 2]; 7] = [
    [".###", ".#.."],
    ["####", "#.#."],
    [".##.", "#..."],
    ["..##", "..#."],
    [".#.#", ".#.#"],
    ["#.##", "..#."],
    [".###", "##.."],
];
/// Kept apart from the colors that mean something: red-orange, gold and blue.
const COLORS: [u32; 8] = [0x8FE0C4, 0xC9A8FF, 0xFFA3B8, 0xB9DC62, 0x7FDCEB, 0xF3E6CF, 0xE88BD0, 0xD9A27E];
pub const TILE: u32 = 0x1B2146;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Figure {
    color: u32,
    head: usize,
    face: usize,
    feet: usize,
}

/// The number that a project's name stands for.
pub fn number(name: &str) -> u32 {
    name.bytes().fold(5381u32, |n, b| n.wrapping_mul(33) ^ b as u32)
}

pub fn figure(number: u32) -> Figure {
    // Neighboring numbers shall look different.
    let mut n = number.wrapping_mul(0x9E37_79B1);
    n = (n ^ n >> 15).wrapping_mul(0x85EB_CA6B);
    n ^= n >> 13;
    let mut pick = |len: usize| {
        let i = n as usize % len;
        n /= len as u32;
        i
    };
    Figure { color: COLORS[pick(COLORS.len())], head: pick(HEADS.len()), face: pick(FACES.len()), feet: pick(FEET.len()) }
}

impl Figure {
    /// The part of the body at a place, if any.
    fn cell(&self, x: usize, y: usize) -> Option<bool> {
        let rows = HEADS[self.head].iter().chain(&FACES[self.face]).chain(&FEET[self.feet]);
        let x = x.min(COLS - 1 - x);
        match rows.clone().nth(y)?.as_bytes()[x] {
            b'#' => Some(true),
            b'o' => Some(false),
            _ => None,
        }
    }

    /// Colored places. Eyes are left out: the tile shows through.
    pub fn body(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        (0..ROWS).flat_map(|y| (0..COLS).map(move |x| (x, y))).filter(|(x, y)| self.cell(*x, *y) == Some(true))
    }

    /// On its tile, as large as `rect` allows with whole screen pixels.
    pub fn paint(&self, p: &Painter, rect: Rect) {
        let [_, r, g, b] = TILE.to_be_bytes();
        p.rect_filled(rect, CornerRadius::same((rect.width() / 6.0) as u8), Color32::from_rgb(r, g, b));
        let scale = p.ctx().pixels_per_point();
        let cell = (rect.width() * 0.8 / COLS as f32 * scale).floor().max(1.0) / scale;
        let size = Vec2::new(COLS as f32, ROWS as f32) * cell;
        let from = ((rect.center() - size / 2.0) * scale).round() / scale;
        let [_, r, g, b] = self.color.to_be_bytes();
        for (x, y) in self.body() {
            let at = from + Vec2::new(x as f32, y as f32) * cell;
            p.rect_filled(Rect::from_min_size(at, Vec2::splat(cell)), 0, Color32::from_rgb(r, g, b));
        }
    }

    #[cfg_attr(windows, allow(dead_code))]
    pub fn color(&self) -> u32 {
        self.color
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn parts_fit_together() {
        for n in 0..3000 {
            let f = figure(n);
            assert!(f.body().count() >= 24, "{n} is too thin");
            assert_eq!((0..COLS).filter(|x| (0..ROWS).any(|y| f.cell(*x, y) == Some(false))).count() % 2, 0);
        }
        let all = HEADS.iter().flatten().chain(FACES.iter().flatten()).chain(FEET.iter().flatten());
        assert!(all.into_iter().all(|r| r.len() == COLS / 2));
    }

    #[test]
    fn projects_look_different_and_stay_the_same() {
        assert_eq!(figure(number("DotCrew")), figure(number("DotCrew")));
        let seen: HashSet<String> = (0..200).map(|i| format!("{:?}", figure(number(&format!("project-{i}"))))).collect();
        assert!(seen.len() > 185, "{} of 200 are different", seen.len());
    }
}
