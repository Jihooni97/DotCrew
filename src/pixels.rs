//! Pixel characters. The chosen one is drawn as the app icon, the logo and the menu bar item, all
//! from the same rows of characters.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Pixel {
    #[default]
    Moon,
    Star,
    Saturn,
    Comet,
    Ufo,
    Rocket,
    Cat,
    Chick,
    Ghost,
    Robot,
    Heart,
    Fire,
}

struct Art {
    ko: &'static str,
    en: &'static str,
    /// Top and bottom color of the tile.
    tile: (u32, u32),
    /// Color per letter. A letter without a color is empty.
    colors: &'static [(char, u32)],
    /// Letters left out of the one-color menu bar version, such as eyes.
    cut: &'static str,
    /// Letters drawn lighter in the menu bar version.
    soft: &'static str,
    rows: &'static [&'static str],
}

/// Where the menu bar shows one light per agent.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Lights {
    /// Pixels of the character itself light up.
    #[default]
    Inside,
    /// Dots next to the character light up.
    Beside,
    /// No lights: the character has its own colors and glitters while agents work.
    Glitter,
}

/// Agents per state. With more agents than lights, the first states win.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Counts {
    /// Waits for the person.
    pub waiting: usize,
    pub working: usize,
    /// Open, but finished or quiet.
    pub sleeping: usize,
}

impl Counts {
    #[cfg_attr(windows, allow(dead_code))]
    pub fn any(self) -> bool {
        self.waiting + self.working + self.sleeping > 0
    }
}

/// Colors of the menu bar item.
#[derive(Clone, Copy, Debug)]
pub struct Inks {
    pub body: [u8; 3],
    pub waiting: [u8; 3],
    pub working: [u8; 3],
    pub sleeping: [u8; 3],
}

/// Lights in the menu bar; more agents than this keep them all on.
pub const MAX_LIGHTS: usize = 6;

pub struct Image {
    pub rgba: Vec<u8>,
    pub w: usize,
    pub h: usize,
}

impl Pixel {
    pub const ALL: [Pixel; 12] = [
        Pixel::Moon,
        Pixel::Star,
        Pixel::Saturn,
        Pixel::Comet,
        Pixel::Ufo,
        Pixel::Rocket,
        Pixel::Cat,
        Pixel::Chick,
        Pixel::Ghost,
        Pixel::Robot,
        Pixel::Heart,
        Pixel::Fire,
    ];

    pub fn name(self, ko: bool) -> &'static str {
        let a = self.art();
        if ko {
            a.ko
        } else {
            a.en
        }
    }

    /// Columns and rows.
    pub fn size(self) -> (i32, i32) {
        let a = self.art();
        (a.rows[0].len() as i32, a.rows.len() as i32)
    }

    /// Every cell in its own color, as (column, row, color).
    pub fn cells(self) -> impl Iterator<Item = (i32, i32, u32)> {
        let a = self.art();
        let letters = a.rows.iter().enumerate().flat_map(|(y, row)| row.chars().enumerate().map(move |(x, k)| (x, y, k)));
        letters.filter_map(|(x, y, k)| Some((x as i32, y as i32, a.colors.iter().find(|(l, _)| *l == k)?.1)))
    }

    fn art(self) -> &'static Art {
        match self {
            Pixel::Moon => &Art {
                ko: "달",
                en: "Moon",
                tile: (0x18204F, 0x54304A),
                colors: &[('H', 0xFFFBEF), ('X', 0xFFEBC8), ('S', 0xFF9F5C), ('*', 0xFFD27A)],
                cut: "*",
                soft: "",
                rows: &[
                    "...HHHH...",
                    ".HHXXX....",
                    ".HXXX..*..",
                    "HXXX..***.",
                    "HXXX...*..",
                    "HXXXX.....",
                    "XXXXXX...S",
                    ".XXXXXXXXS",
                    ".SXXXXXXS.",
                    "...SSSS...",
                ],
            },
            Pixel::Star => &Art {
                ko: "별",
                en: "Star",
                tile: (0xFF8A6B, 0xE8503F),
                colors: &[('H', 0xFFFDF4), ('X', 0xFFF0D2), ('S', 0xFFC9A3)],
                cut: "",
                soft: "",
                rows: &[
                    ".....H.....",
                    "....HXX....",
                    "....HXX....",
                    "...HXXXX...",
                    "HHHXXXXXXXX",
                    ".HXXXXXXXS.",
                    "..XXXXXXX..",
                    "..XXXXXXX..",
                    ".XXXXXXXXS.",
                    ".XXXS.SXXS.",
                    ".XS.....SS.",
                ],
            },
            Pixel::Saturn => &Art {
                ko: "토성",
                en: "Saturn",
                tile: (0x1C6A5C, 0x0A302B),
                colors: &[('H', 0xFFC08A), ('X', 0xFF9458), ('S', 0xD9662F), ('R', 0xBDF5DC)],
                cut: "",
                soft: "HXS",
                rows: &[
                    ".....HHX.....",
                    "....HHXXX....",
                    "...HHXXXXX...",
                    ".RRHXXXXXSRR.",
                    "R..XXXXXXS..R",
                    ".RRRRRRRRRRR.",
                    "...XXXXXSS...",
                    "....XXXSS....",
                    ".....SSS.....",
                ],
            },
            Pixel::Comet => &Art {
                ko: "별똥별",
                en: "Comet",
                tile: (0x4A6DFF, 0x1B37CF),
                colors: &[('H', 0xFFFFFF), ('X', 0xE2FF4F), ('S', 0xA9CF1F), ('1', 0xD5E6FF), ('2', 0x9DB4FF), ('3', 0x7289FF)],
                cut: "",
                soft: "123",
                rows: &[
                    "...........3",
                    ".........332",
                    "........322.",
                    "...H...221.3",
                    "..HXX.211.3.",
                    "..HXX111.2..",
                    "HHXXXXXX2...",
                    ".XXXXXS.....",
                    "..XXXXS.....",
                    ".XXSSXXS....",
                    ".XS...SS....",
                ],
            },
            Pixel::Ufo => &Art {
                ko: "UFO",
                en: "UFO",
                tile: (0x7A2358, 0x320C28),
                colors: &[('G', 0x7FE0F5), ('W', 0xFFFFFF), ('H', 0xFFD3E2), ('X', 0xFF6B9C), ('S', 0xC93A70), ('L', 0xFFF3B8), ('B', 0xD88BB0)],
                cut: "L",
                soft: "GWB",
                rows: &[
                    "....GGG....",
                    "...WGGGG...",
                    "...GGGGG...",
                    ".HHHHHHHHH.",
                    "XXLXXLXXLXX",
                    ".SSSSSSSSS.",
                    "...SSSSS...",
                    "...........",
                    "...B.B.B...",
                    "..B..B..B..",
                ],
            },
            Pixel::Rocket => &Art {
                ko: "로켓",
                en: "Rocket",
                tile: (0x4FC3E8, 0x1A7FB8),
                colors: &[('X', 0xFFFFFF), ('S', 0xC9DCE8), ('R', 0xF2503C), ('G', 0x1F4E79), ('F', 0xFFD25A)],
                cut: "G",
                soft: "F",
                rows: &[
                    "....R....",
                    "...RRR...",
                    "..XXXXS..",
                    "..XGGXS..",
                    "..XGGXS..",
                    "..XXXXS..",
                    ".RXXXXSR.",
                    "RRXXXXSRR",
                    "RR.XXS.RR",
                    "...FFF...",
                    "....F....",
                ],
            },
            Pixel::Cat => &Art {
                ko: "고양이",
                en: "Cat",
                tile: (0xFFB98F, 0xF08A5D),
                colors: &[('X', 0x3A2B3F), ('S', 0x271B2C), ('P', 0xFF9DB0), ('K', 0xFFF3D6)],
                cut: "K",
                soft: "P",
                rows: &[
                    ".X.......X.",
                    "XXX.....XXX",
                    "XPXXXXXXXPX",
                    "XXXXXXXXXXX",
                    "XXKXXXXXKXX",
                    "XXKXXXXXKXX",
                    "XXXXXPXXXXX",
                    "XXXXXXXXXXX",
                    ".XXXXXXXXX.",
                    "..SSSSSSS..",
                ],
            },
            Pixel::Chick => &Art {
                ko: "병아리",
                en: "Chick",
                tile: (0x7FDCC0, 0x35A98C),
                colors: &[('X', 0xFFE27A), ('S', 0xF2BE45), ('O', 0xF47B3A), ('K', 0x2B2418)],
                cut: "K",
                soft: "O",
                rows: &[
                    "...XXXX...",
                    "..XXXXXX..",
                    ".XXKXXKXX.",
                    ".XXXOOXXX.",
                    ".XXXXXXXX.",
                    "XXXXXXXXXX",
                    "XSXXXXXXSX",
                    ".XXXXXXXX.",
                    "..SSSSSS..",
                    "...O..O...",
                ],
            },
            Pixel::Ghost => &Art {
                ko: "유령",
                en: "Ghost",
                tile: (0xB79CF2, 0x7A5BD0),
                colors: &[('X', 0xFFFFFF), ('S', 0xDCD2F7), ('K', 0x2E2250), ('P', 0xFFB3CB)],
                cut: "K",
                soft: "P",
                rows: &[
                    "...XXX...",
                    ".XXXXXXX.",
                    ".XXXXXXX.",
                    "XXKXXXKXX",
                    "XXKXXXKXX",
                    "XPXXKXXPX",
                    "XXXXXXXXX",
                    "XXXXXXXXS",
                    "XXXXXXXSS",
                    "XX.XXX.SS",
                ],
            },
            Pixel::Robot => &Art {
                ko: "로봇",
                en: "Robot",
                tile: (0x4A5160, 0x20242E),
                colors: &[('T', 0xFF7A5C), ('X', 0xBFE9E2), ('S', 0x86BDB6), ('K', 0x1D2A33)],
                cut: "K",
                soft: "",
                rows: &[
                    ".....T.....",
                    ".....X.....",
                    ".XXXXXXXXX.",
                    ".XXXXXXXXX.",
                    "XXKKXXXKKXX",
                    "XXKKXXXKKXX",
                    ".XXXXXXXXX.",
                    ".XXKKKKKXX.",
                    ".XXXXXXXXX.",
                    "..SSSSSSS..",
                ],
            },
            Pixel::Heart => &Art {
                ko: "하트",
                en: "Heart",
                tile: (0xFFD9E3, 0xF7AFC3),
                colors: &[('H', 0xFFF4F7), ('X', 0xF0386B), ('S', 0xB81E4E)],
                cut: "",
                soft: "",
                rows: &[
                    ".XX...XX.",
                    "XHXX.XXXX",
                    "XHXXXXXXX",
                    "XXXXXXXXS",
                    ".XXXXXXS.",
                    "..XXXXS..",
                    "...XXS...",
                    "....S....",
                ],
            },
            Pixel::Fire => &Art {
                ko: "불꽃",
                en: "Fire",
                tile: (0x4B2A26, 0x1F0F10),
                colors: &[('R', 0xF4512C), ('O', 0xFF9A3D), ('Y', 0xFFE27A)],
                cut: "Y",
                soft: "O",
                rows: &[
                    "....R....",
                    "...RR....",
                    "...RRR.R.",
                    ".R.RRRRR.",
                    ".RRRRRRRR",
                    "RRROORRRR",
                    "RROOOOORR",
                    "RROYYYORR",
                    ".ROYYYOR.",
                    "..RRRRR..",
                ],
            },
        }
    }
}

fn rgb(c: u32) -> [f32; 3] {
    [(c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32]
}

/// Is the point inside a rounded square that starts at 0 and is `size` wide?
fn in_rounded(x: f32, y: f32, size: f32, r: f32) -> bool {
    if x < 0.0 || y < 0.0 || x > size || y > size {
        return false;
    }
    let dx = (r - x).max(x - (size - r)).max(0.0);
    let dy = (r - y).max(y - (size - r)).max(0.0);
    dx * dx + dy * dy <= r * r
}

/// The app icon: the character on its colored tile. `margin` adds the empty border of the macOS icon grid.
pub fn tile(pixel: Pixel, size: usize, margin: bool) -> Image {
    const N: usize = 4; // samples per side of one pixel
    let a = pixel.art();
    let (cols, rows) = (a.rows[0].len(), a.rows.len());
    let step = 74.0 / cols.max(rows) as f32;
    let (left, top) = (50.0 - cols as f32 * step / 2.0, 50.0 - rows as f32 * step / 2.0);
    let (from, to) = (rgb(a.tile.0), rgb(a.tile.1));
    let (off, span) = if margin { (100.0 / 1024.0, 824.0 / 1024.0) } else { (0.0, 1.0) };
    let mut rgba = Vec::with_capacity(size * size * 4);
    for py in 0..size {
        for px in 0..size {
            let (mut sum, mut hits) = ([0.0f32; 3], 0.0f32);
            for k in 0..N * N {
                let at = |p: usize, i: usize| ((p as f32 + (i as f32 + 0.5) / N as f32) / size as f32 - off) / span * 100.0;
                let (x, y) = (at(px, k % N), at(py, k / N));
                if !in_rounded(x, y, 100.0, 23.0) {
                    continue;
                }
                let mut c = [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * y / 100.0);
                let (cx, cy) = ((x - left) / step, (y - top) / step);
                if cx >= 0.0 && cy >= 0.0 {
                    let letter = a.rows.get(cy as usize).and_then(|r| r.as_bytes().get(cx as usize)).map(|b| *b as char);
                    let color = letter.and_then(|l| a.colors.iter().find(|(k, _)| *k == l));
                    if let Some((_, color)) = color {
                        if in_rounded(cx.fract() - 0.035, cy.fract() - 0.035, 0.93, 0.16) {
                            c = rgb(*color);
                        }
                    }
                }
                hits += 1.0;
                (0..3).for_each(|i| sum[i] += c[i]);
            }
            let n = hits.max(1.0);
            rgba.extend(sum.map(|v| (v / n).round() as u8));
            rgba.push((hits / (N * N) as f32 * 255.0).round() as u8);
        }
    }
    Image { rgba, w: size, h: size }
}

/// Where the lights inside a character go, as (column, row) of the top left cell. One cell is too
/// small to see in the menu bar, so a light covers two by two. Each next one is as far as possible
/// from those before it, so that they can be counted.
fn spots(a: &Art) -> Vec<(usize, usize)> {
    let filled = |x: usize, y: usize| {
        a.rows.get(y).and_then(|r| r.chars().nth(x)).is_some_and(|c| c != '.' && !a.cut.contains(c))
    };
    let (cols, rows) = (a.rows[0].len(), a.rows.len());
    let free: Vec<(usize, usize)> = (0..rows)
        .flat_map(|y| (0..cols).map(move |x| (x, y)))
        .filter(|&(x, y)| filled(x, y) && filled(x + 1, y) && filled(x, y + 1) && filled(x + 1, y + 1))
        .collect();
    let gap = |p: (usize, usize), q: (usize, usize)| p.0.abs_diff(q.0).pow(2) + p.1.abs_diff(q.1).pow(2);
    // Try every first light, and keep the start that places the most lights with the widest gaps.
    let from = |start: (usize, usize)| {
        let (mut out, mut narrowest) = (vec![start], usize::MAX);
        while out.len() < MAX_LIGHTS {
            let apart = |p: &(usize, usize)| out.iter().all(|q| p.0.abs_diff(q.0) >= 2 || p.1.abs_diff(q.1) >= 2);
            let next = free.iter().copied().filter(apart).map(|p| (out.iter().map(|q| gap(p, *q)).min().unwrap_or(0), p)).max();
            let Some((g, p)) = next else { break };
            narrowest = narrowest.min(g);
            out.push(p);
        }
        (out.len(), narrowest, out)
    };
    free.iter().map(|p| from(*p)).max().map(|(_, _, out)| out).unwrap_or_default()
}

/// The menu bar item at two pixels per point: the character and one light per agent,
/// inside it or next to it, colored by state.
/// `Lights::Glitter` is drawn by `glitter` instead.
pub fn menu_bar(pixel: Pixel, lights: Lights, counts: Counts, inks: Inks) -> Image {
    const H: usize = 36;
    let colors: Vec<[u8; 3]> = [(inks.waiting, counts.waiting), (inks.working, counts.working), (inks.sleeping, counts.sleeping)]
        .into_iter()
        .flat_map(|(color, n)| std::iter::repeat_n(color, n.min(MAX_LIGHTS)))
        .take(MAX_LIGHTS)
        .collect();
    let a = pixel.art();
    // Without the parts that are left out, the character may be narrower.
    let filled = |c: char| c != '.' && !a.cut.contains(c);
    let cols = a.rows.iter().filter_map(|r| r.rfind(filled)).max().unwrap_or(0) + 1;
    let cell = (34 / a.rows.len()).min(40 / cols).max(1);
    let (cw, ch) = (cols * cell, a.rows.len() * cell);
    let w = if lights == Lights::Inside { cw } else { cw + 8 + 3 * 8 + 2 * 3 };
    let mut img = Image { rgba: vec![0; w * H * 4], w, h: H };
    let mut put = |x: usize, y: usize, c: [u8; 3], alpha: f32| {
        let i = (y * w + x) * 4;
        img.rgba[i..i + 3].copy_from_slice(&c);
        img.rgba[i + 3] = (alpha * 255.0).round() as u8;
    };
    // Lights inside need a faint character to stand out from.
    let base = match lights {
        Lights::Inside => 0.38,
        Lights::Beside if counts.waiting + counts.working > 0 => 1.0,
        Lights::Beside | Lights::Glitter => 0.4,
    };
    for (j, row) in a.rows.iter().enumerate() {
        for (i, c) in row.chars().enumerate().filter(|(_, c)| *c != '.' && !a.cut.contains(*c)) {
            let alpha = if a.soft.contains(c) { base * 0.55 } else { base };
            for k in 0..cell * cell {
                put(i * cell + k % cell, (H - ch) / 2 + j * cell + k / cell, inks.body, alpha);
            }
        }
    }
    if lights == Lights::Inside {
        for ((i, j), color) in spots(a).into_iter().zip(&colors) {
            for k in 0..4 * cell * cell {
                let (x, y) = (i * cell + k % (2 * cell), (H - ch) / 2 + j * cell + k / (2 * cell));
                put(x, y, *color, 1.0);
            }
        }
        return img;
    }
    for n in 0..MAX_LIGHTS {
        let (x, y) = (cw + 8 + n / 2 * 11, 8 + n % 2 * 11);
        let (color, alpha) = colors.get(n).map_or((inks.body, 0.25), |c| (*c, 1.0));
        for k in 0..64 {
            let (i, j) = (k % 8, k / 8);
            let corner = (i == 0 || i == 7) && (j == 0 || j == 7);
            put(x + i, y + j, color, if corner { alpha * 0.4 } else { alpha });
        }
    }
    img
}

/// Frames of one round of glittering.
pub const FRAMES: usize = 6;

/// Seconds per frame: the more agents work, the faster it glitters. Each new menu bar image costs
/// macOS several milliseconds, so this stays below seven a second.
pub fn speed(working: usize) -> f64 {
    0.3 - 0.03 * (working.clamp(1, 6) - 1) as f64
}

fn blend(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Brightness as the eye sees it, from 0 to 1.
fn brightness(c: [f32; 3]) -> f32 {
    let [r, g, b] = c.map(|v| (v / 255.0).powf(2.2));
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Move a color away from the menu bar until it stands out from it, on a dark one toward the
/// character's `warm` color if that is bright enough.
fn visible(color: [f32; 3], dark: bool, warm: [f32; 3]) -> [f32; 3] {
    let (bar, wanted) = if dark { (rgb(0x2A2C31), 3.2) } else { (rgb(0xE9EBEE), 1.6) };
    let contrast = |c| {
        let (a, b) = (brightness(c) + 0.05, brightness(bar) + 0.05);
        if dark { a / b } else { b / a }
    };
    let away = match dark {
        true if contrast(warm) > 2.0 * wanted => warm,
        true => [255.0; 3],
        false => [0.0; 3],
    };
    (0..=20).map(|i| blend(color, away, i as f32 / 20.0)).find(|c| contrast(*c) >= wanted).unwrap_or(away)
}

/// How strongly a cell flashes in this frame, from 0 to 1. Scattered, but the same cells every time.
pub fn flash(i: usize, j: usize, frame: usize) -> f32 {
    if i > 99 || j > 99 {
        return 0.0;
    }
    let seed = ((i * 31 + 7) * (j * 17 + 3) + i * i * 5 + j * 11) % 97;
    if seed % 6 != 0 {
        return 0.0;
    }
    [1.0, 0.7, 0.2, 0.0, 0.0, 0.5][(frame + seed / 6) % FRAMES]
}

/// The character in its own colors at two pixels per point. Asleep it is faint; awake it is bright,
/// and every `frame` other pixels flash.
pub fn glitter(pixel: Pixel, dark: bool, awake: bool, frame: Option<usize>) -> Image {
    const H: usize = 36;
    let a = pixel.art();
    let cols = a.rows[0].len();
    let cell = (34 / a.rows.len()).min(40 / cols).max(1);
    let (w, top) = (cols * cell, (H - a.rows.len() * cell) / 2);
    let mut img = Image { rgba: vec![0; w * H * 4], w, h: H };
    for (j, row) in a.rows.iter().enumerate() {
        for (i, c) in row.chars().enumerate() {
            let Some((_, color)) = a.colors.iter().find(|(k, _)| *k == c) else { continue };
            // Eyes and windows may be as dark as the menu bar: they read as holes.
            let hole = a.cut.contains(c);
            let mut color = if hole { rgb(*color) } else { visible(rgb(*color), dark, rgb(a.tile.0)) };
            if let Some(f) = frame.filter(|_| !hole) {
                // A white character has to step back a little to be able to flash.
                if brightness(color) > 0.65 {
                    color = blend(color, [0.0; 3], 0.16);
                }
                // A flashing pixel is white, and its light falls on the four around it.
                let near = [(i + 1, j), (i.wrapping_sub(1), j), (i, j + 1), (i, j.wrapping_sub(1))];
                let around = near.map(|(x, y)| flash(x, y, f)).into_iter().fold(0.0, f32::max);
                color = blend(color, [255.0; 3], flash(i, j, f).max(around * 0.45));
            }
            let alpha = if awake { 255 } else { 120 };
            for k in 0..cell * cell {
                let at = ((top + j * cell + k / cell) * w + i * cell + k % cell) * 4;
                img.rgba[at..at + 3].copy_from_slice(&color.map(|v| v.round() as u8));
                img.rgba[at + 3] = alpha;
            }
        }
    }
    img
}

/// Digits for the number in the Windows taskbar icon, three by five.
#[cfg(any(windows, test))]
const DIGITS: [[&str; 5]; 9] = [
    [".#.", "##.", ".#.", ".#.", "###"],
    ["##.", "..#", ".#.", "#..", "###"],
    ["##.", "..#", ".#.", "..#", "##."],
    ["#.#", "#.#", "###", "..#", "..#"],
    ["###", "#..", "##.", "..#", "##."],
    [".##", "#..", "###", "#.#", "###"],
    ["###", "..#", ".#.", ".#.", ".#."],
    ["###", "#.#", "###", "#.#", "###"],
    ["###", "#.#", "###", "..#", "##."],
];

/// The icon in the Windows taskbar: a square of `size` pixels with the character, and the number of
/// waiting sessions on a tile in the corner.
#[cfg(any(windows, test))]
pub fn tray(pixel: Pixel, lights: Lights, counts: Counts, inks: Inks, dark: bool, frame: Option<usize>, size: usize) -> Image {
    let from = match lights {
        Lights::Glitter => glitter(pixel, dark, counts.waiting + counts.working > 0, frame),
        // A square has no room for lights next to the character.
        _ => menu_bar(pixel, Lights::Inside, counts, inks),
    };
    let a = pixel.art();
    let cell = (34 / a.rows.len()).min(40 / a.rows[0].len()).max(1);
    let (cols, rows) = (from.w / cell, a.rows.len());
    let top = (from.h - rows * cell) / 2;
    // Whole pixels per cell look sharp; only where that leaves the icon small, they are mixed.
    let most = cols.max(rows);
    let sharp = size / most;
    let step = if (sharp * most) as f32 >= size as f32 * 0.8 { sharp as f32 } else { size as f32 / most as f32 };
    let left = ((size as f32 - cols as f32 * step) / 2.0).floor();
    // With a number, the character makes room for it.
    let above = if counts.waiting > 0 { 0.0 } else { ((size as f32 - rows as f32 * step) / 2.0).floor() };
    let mut img = Image { rgba: vec![0; size * size * 4], w: size, h: size };
    const N: usize = 4;
    for at in 0..size * size {
        let (mut sum, mut alpha) = ([0.0f32; 3], 0.0f32);
        for k in 0..N * N {
            let x = ((at % size) as f32 + ((k % N) as f32 + 0.5) / N as f32 - left) / step;
            let y = ((at / size) as f32 + ((k / N) as f32 + 0.5) / N as f32 - above) / step;
            if x < 0.0 || y < 0.0 || x as usize >= cols || y as usize >= rows {
                continue;
            }
            let i = ((top + y as usize * cell) * from.w + x as usize * cell) * 4;
            let a = from.rgba[i + 3] as f32;
            (0..3).for_each(|c| sum[c] += from.rgba[i + c] as f32 * a);
            alpha += a;
        }
        if alpha > 0.0 {
            (0..3).for_each(|c| img.rgba[at * 4 + c] = (sum[c] / alpha).round() as u8);
            img.rgba[at * 4 + 3] = (alpha / (N * N) as f32).round() as u8;
        }
    }
    if let Some(digit) = counts.waiting.checked_sub(1).map(|n| DIGITS[n.min(8)]) {
        let k = size.div_ceil(16);
        let (w, h) = (5 * k, 7 * k);
        for y in 0..h {
            for x in 0..w {
                let (i, j) = (x / k, y / k);
                let lit = (1..4).contains(&i) && (1..6).contains(&j) && digit[j - 1].as_bytes()[i - 1] == b'#';
                let color = if lit { [255; 3] } else { [0xD8, 0x32, 0x1A] };
                let at = ((size - h + y) * size + size - w + x) * 4;
                img.rgba[at..at + 3].copy_from_slice(&color);
                img.rgba[at + 3] = 255;
            }
        }
    }
    img
}

/// A picture file for Windows with the tile in all sizes that it shows.
#[cfg(not(windows))]
pub fn ico(pixel: Pixel) -> Option<Vec<u8>> {
    const SIZES: [usize; 6] = [16, 24, 32, 48, 64, 256];
    let pictures: Vec<Vec<u8>> = SIZES.iter().map(|s| png(&tile(pixel, *s, false))).collect::<Option<_>>()?;
    let mut out = vec![0, 0, 1, 0, SIZES.len() as u8, 0];
    let mut at = 6 + 16 * SIZES.len();
    for (size, p) in SIZES.iter().zip(&pictures) {
        // A size of 256 is written as 0; one plane, 32 bits per pixel.
        out.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        out.extend((p.len() as u32).to_le_bytes());
        out.extend((at as u32).to_le_bytes());
        at += p.len();
    }
    pictures.iter().for_each(|p| out.extend(p));
    Some(out)
}

/// The taskbar icon in all sizes on a dark and a light taskbar, four times as large, to look at.
#[cfg(windows)]
pub fn tray_sheet(pixel: Pixel, looks: &[(Lights, Counts)]) -> Image {
    const ZOOM: usize = 4;
    const SIZES: [usize; 4] = [16, 20, 24, 32];
    let (w, line) = (SIZES.iter().map(|s| s + 6).sum::<usize>() * 2 * ZOOM, 38 * ZOOM);
    let mut sheet = Image { rgba: vec![255; w * line * looks.len() * 4], w, h: line * looks.len() };
    for (n, (lights, counts)) in looks.iter().enumerate() {
        for (side, dark) in [true, false].into_iter().enumerate() {
            let bar = if dark { [0x1C, 0x1C, 0x1C] } else { [0xEE, 0xEE, 0xEE] };
            for y in 0..line {
                for x in w / 2 * side..w / 2 * (side + 1) {
                    let at = ((n * line + y) * w + x) * 4;
                    sheet.rgba[at..at + 3].copy_from_slice(&bar);
                }
            }
            let mut left = w / 2 * side + 3 * ZOOM;
            for size in SIZES {
                let img = tray(pixel, *lights, *counts, crate::menubar::inks(dark), dark, None, size);
                for at in 0..size * ZOOM * size * ZOOM {
                    let (x, y) = (at % (size * ZOOM), at / (size * ZOOM));
                    let i = (y / ZOOM * size + x / ZOOM) * 4;
                    let to = ((n * line + 3 * ZOOM + y) * w + left + x) * 4;
                    let alpha = img.rgba[i + 3] as f32 / 255.0;
                    (0..3).for_each(|c| sheet.rgba[to + c] = (img.rgba[i + c] as f32 * alpha + bar[c] as f32 * (1.0 - alpha)) as u8);
                }
                left += (size + 6) * ZOOM;
            }
        }
    }
    sheet
}

pub fn png(img: &Image) -> Option<Vec<u8>> {
    let buf = image::RgbaImage::from_raw(img.w as u32, img.h as u32, img.rgba.clone())?;
    let mut out = std::io::Cursor::new(Vec::new());
    buf.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_design_is_well_formed() {
        for p in Pixel::ALL {
            let a = p.art();
            for r in a.rows {
                assert_eq!(r.len(), a.rows[0].len(), "{p:?}: rows differ in length");
                for c in r.chars().filter(|c| *c != '.') {
                    assert!(a.colors.iter().any(|(k, _)| *k == c), "{p:?}: no color for {c}");
                }
            }
            let t = tile(p, 32, false);
            assert_eq!(t.rgba.len(), 32 * 32 * 4);
            assert_eq!(t.rgba[3], 0, "the corner is empty");
        }
    }

    const INKS: Inks = Inks { body: [0; 3], waiting: [1; 3], working: [2; 3], sleeping: [3; 3] };

    /// Colors of the six lights for these counts.
    fn expected(c: Counts) -> Vec<[u8; 3]> {
        let mut v = vec![[1; 3]; c.waiting];
        v.resize(c.waiting + c.working, [2; 3]);
        v.resize(c.waiting + c.working + c.sleeping, [3; 3]);
        v.truncate(MAX_LIGHTS);
        v
    }

    fn all_counts() -> impl Iterator<Item = Counts> {
        (0..5 * 5 * 5).map(|i| Counts { waiting: i % 5, working: i / 5 % 5, sleeping: i / 25 * 2 })
    }

    #[test]
    fn lights_inside_can_be_counted() {
        for p in Pixel::ALL {
            let spots = spots(p.art());
            assert_eq!(spots.len(), MAX_LIGHTS, "{p:?}");
            for (n, s) in spots.iter().enumerate() {
                assert!(spots[..n].iter().all(|q| s.0.abs_diff(q.0) >= 2 || s.1.abs_diff(q.1) >= 2), "{p:?}: lights overlap");
            }
            let bright = |c: Counts, color: [u8; 3]| {
                menu_bar(p, Lights::Inside, c, INKS).rgba.chunks(4).filter(|c| c[3] == 255 && c[..3] == color).count()
            };
            let one = bright(Counts { waiting: 1, ..Default::default() }, INKS.waiting);
            assert!(one >= 36, "{p:?}: a light is at least 3 points wide");
            for c in all_counts() {
                for color in [INKS.waiting, INKS.working, INKS.sleeping] {
                    let n = expected(c).iter().filter(|x| **x == color).count();
                    assert_eq!(bright(c, color), n * one, "{p:?} {c:?}");
                }
            }
        }
    }

    #[test]
    fn glitter_moves_and_stays_visible() {
        for p in Pixel::ALL {
            for dark in [true, false] {
                let frames: Vec<_> = (0..FRAMES).map(|f| glitter(p, dark, true, Some(f)).rgba).collect();
                for f in 0..FRAMES {
                    assert_ne!(frames[f], frames[(f + 1) % FRAMES], "{p:?}: frame {f} does not move");
                }
                let changing = (0..frames[0].len() / 4).filter(|i| frames.iter().any(|f| f[i * 4..i * 4 + 4] != frames[0][i * 4..i * 4 + 4])).count();
                let filled = frames[0].chunks(4).filter(|c| c[3] > 0).count();
                assert!((0.08..0.8).contains(&(changing as f32 / filled as f32)), "{p:?}: {changing} of {filled} pixels flash");
            }
        }
        assert!(speed(1) > speed(2) && speed(2) > speed(6) && speed(6) == speed(60));
    }

    #[test]
    fn lights_beside_follow_the_same_order() {
        for p in Pixel::ALL {
            for c in all_counts() {
                let img = menu_bar(p, Lights::Beside, c, INKS);
                assert_eq!((img.rgba.len(), img.h), (img.w * img.h * 4, 36));
                let lit: Vec<[u8; 3]> = (0..MAX_LIGHTS)
                    .filter_map(|n| {
                        // Middle of light `n`, counted from the right edge.
                        let i = ((8 + n % 2 * 11 + 4) * img.w + img.w - 30 + n / 2 * 11 + 4) * 4;
                        (img.rgba[i + 3] == 255).then(|| [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]])
                    })
                    .collect();
                assert_eq!(lit, expected(c), "{p:?} {c:?}");
            }
        }
    }

    #[test]
    fn the_taskbar_icon_fits_its_square() {
        for p in Pixel::ALL {
            for size in [16, 20, 24, 28, 32, 40, 48, 64] {
                for c in [Counts::default(), Counts { waiting: 12, working: 1, sleeping: 1 }] {
                    let img = tray(p, Lights::Glitter, c, INKS, true, None, size);
                    assert_eq!((img.w, img.h, img.rgba.len()), (size, size, size * size * 4));
                    assert_eq!(img.rgba[size * size * 4 - 1] == 255, c.waiting > 0, "{p:?} {size}: the number is in the corner");
                    let seen = img.rgba.chunks(4).filter(|c| c[3] > 0).count();
                    assert!(seen > size * size / 5, "{p:?} {size}: large enough to see");
                }
            }
        }
    }
}
