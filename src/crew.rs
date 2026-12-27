//! A small pixel figure for each project. It is put together from parts, and the project's name picks
//! them, so a project looks the same everywhere without anyone choosing.

use egui::{Color32, Painter, Rect, Vec2};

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

/// What a figure does. The state of a session shows in it, not only in a color.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pose {
    Sit,
    /// With an arm up: it wants something.
    Wave,
    WaveLow,
    /// Tipped over: something went wrong.
    Down,
    /// With closed eyes.
    Sleep,
}

impl Pose {
    /// Columns and rows.
    pub fn size(self) -> (usize, usize) {
        match self {
            Pose::Wave | Pose::WaveLow => (COLS + 2, ROWS),
            Pose::Down => (ROWS, COLS),
            _ => (COLS, ROWS),
        }
    }
}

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

    /// The colored cells: column, row and color. `behind` is what shows through open eyes.
    pub fn cells(&self, pose: Pose, behind: Color32) -> Vec<(i32, i32, u32)> {
        let behind = u32::from_be_bytes([0, behind.r(), behind.g(), behind.b()]);
        // The colours are made for a dark ground. On paper they need more ink.
        let body = if behind > 0x80_80_80 { mix(self.color, mix(self.color, 0)) } else { self.color };
        let mut out = Vec::with_capacity(COLS * ROWS + 3);
        for y in 0..ROWS {
            for x in 0..COLS {
                let color = match self.cell(x, y) {
                    Some(true) => body,
                    Some(false) if pose == Pose::Sleep => mix(body, behind),
                    Some(false) => behind,
                    None => continue,
                };
                let (x, y) = if pose == Pose::Down { (y, COLS - 1 - x) } else { (x, y) };
                out.push((x as i32, y as i32, color));
            }
        }
        let arm: &[(i32, i32)] = match pose {
            Pose::Wave => &[(0, 0), (1, -1), (1, -2)],
            Pose::WaveLow => &[(0, 0), (1, 0), (1, -1)],
            _ => &[],
        };
        // From a place where the body reaches the side.
        let from = (2..ROWS).find(|y| self.cell(COLS - 1, *y) == Some(true)).unwrap_or(2) as i32;
        out.extend(arm.iter().map(|(x, y)| (COLS as i32 + x, from + y, body)));
        out
    }

    /// In the middle of `rect`, as large as it allows with whole screen pixels.
    pub fn paint(&self, p: &Painter, rect: Rect, pose: Pose, behind: Color32) {
        let scale = p.ctx().pixels_per_point();
        let (w, h) = pose.size();
        let cell = ((rect.width() / w as f32).min(rect.height() / h as f32) * scale).floor().max(1.0) / scale;
        let from = ((rect.center() - Vec2::new(w as f32, h as f32) * cell / 2.0) * scale).round() / scale;
        let cells = self.cells(pose, behind).into_iter().map(|(x, y, color)| {
            let [_, r, g, b] = color.to_be_bytes();
            (Rect::from_min_size(from + Vec2::new(x as f32, y as f32) * cell, Vec2::splat(cell)), Color32::from_rgb(r, g, b))
        });
        crate::icons::squares(p, cells);
    }
}

/// Halfway between two colors.
fn mix(a: u32, b: u32) -> u32 {
    let (a, b) = (a.to_be_bytes(), b.to_be_bytes());
    u32::from_be_bytes(std::array::from_fn(|i| ((u16::from(a[i]) + u16::from(b[i])) / 2) as u8))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn parts_fit_together() {
        for n in 0..3000 {
            let f = figure(n);
            assert!(f.cells(Pose::Sit, Color32::BLACK).len() >= 24, "{n} is too thin");
            for pose in [Pose::Sit, Pose::Wave, Pose::WaveLow, Pose::Down, Pose::Sleep] {
                let (w, h) = pose.size();
                assert!(f.cells(pose, Color32::BLACK).iter().all(|(x, y, _)| (0..w as i32).contains(x) && (0..h as i32).contains(y)), "{n} {pose:?}");
            }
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
