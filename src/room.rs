//! The room at the top of the sessions page: everyone in it does what their session does. Who needs the
//! person stands by the fire, who works sits at a desk, and who is done or rests is on a rug by the window.
//!
//! It is drawn cell by cell into a small picture, which the window shows with large, sharp pixels.

use crate::crew::{self, Pose};
use crate::guide::Scene;
use crate::pixels::Image;
use chrono::{Datelike, Local, NaiveDate, Timelike};

/// Height in cells. The width follows the window.
pub const HIGH: usize = 39;
/// Pictures per second while something moves.
pub const PACE: f64 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// Shows a new person around.
    Guides(Scene),
    /// Asks something.
    Asks,
    /// Stopped by an error.
    Fell,
    Works,
    Done,
    Rests,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Guest {
    pub figure: u32,
    pub place: Place,
}

/// What the time of the year adds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Season {
    /// Switched off.
    Plain,
    Spring,
    Summer,
    Autumn,
    Winter,
    /// Winter with a tree.
    Christmas,
}

impl Season {
    pub fn on(date: NaiveDate) -> Season {
        match (date.month(), date.day()) {
            (12, 15..=26) => Season::Christmas,
            (12 | 1 | 2, _) => Season::Winter,
            (3..=5, _) => Season::Spring,
            (6..=8, _) => Season::Summer,
            _ => Season::Autumn,
        }
    }

    pub fn now() -> Season {
        // For pictures of another time of the year. Only for development.
        #[cfg(debug_assertions)]
        if let Some(date) = std::env::var("DOTCREW_DATE").ok().and_then(|d| d.parse().ok()) {
            return Season::on(date);
        }
        Season::on(Local::now().date_naive())
    }
}

/// What the room has besides its guests.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Decor {
    pub season: Season,
    /// How many of the things are there that finished work brings.
    pub stage: u8,
}

impl Default for Decor {
    fn default() -> Self {
        Decor { season: Season::Plain, stage: 0 }
    }
}

const FLOOR: i32 = 30;
/// Cells from the right edge to the fireplace.
const HEARTH: i32 = 33;
const FRONT_STEP: i32 = 15;
const DESK_STEP: i32 = 24;
const RUG_STEP: i32 = 20;

const LIGHT: u32 = 0xFFEFD8;
const STAR: u32 = 0xFFD48A;
const GOLD: u32 = 0xFFD35C;
const FIRE: u32 = 0xFF5A3C;
const EMBER: u32 = 0xFF8E4A;
const DARK: u32 = 0x1B1220;
const INK: u32 = 0xB0968A;
const WOOD: u32 = 0x6B4A3B;
const WOOD_LIGHT: u32 = 0x8A614C;

pub struct Canvas {
    pub img: Image,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Canvas {
        Canvas { img: Image { rgba: vec![0; w * h * 4], w, h } }
    }

    pub fn dot(&mut self, x: i32, y: i32, c: u32, part: f32) {
        let (w, h) = (self.img.w as i32, self.img.h as i32);
        if (0..w).contains(&x) && (0..h).contains(&y) {
            let at = ((y * w + x) * 4) as usize;
            let [_, r, g, b] = c.to_be_bytes();
            for (k, v) in [r, g, b].into_iter().enumerate() {
                let old = f32::from(self.img.rgba[at + k]);
                self.img.rgba[at + k] = (old + (f32::from(v) - old) * part).round() as u8;
            }
            self.img.rgba[at + 3] = 255;
        }
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        for y in y..y + h {
            for x in x..x + w {
                self.dot(x, y, c, 1.0);
            }
        }
    }

    /// Letters stand for colors, a dot for nothing.
    pub fn map(&mut self, x: i32, y: i32, rows: &[&str], ink: impl Fn(u8) -> u32) {
        for (j, row) in rows.iter().enumerate() {
            for (i, k) in row.bytes().enumerate().filter(|(_, k)| *k != b'.') {
                self.dot(x + i as i32, y + j as i32, ink(k), 1.0);
            }
        }
    }

    pub fn figure(&mut self, number: u32, pose: Pose, x: i32, y: i32) {
        for (cx, cy, c) in crew::figure(number).cells(pose, crate::theme::rgb(DARK)) {
            self.dot(x + cx, y + cy, c, 1.0);
        }
    }
}

/// Where the guests are, by their left upper cell. Those without room are only in the list below.
pub fn places(guests: &[Guest], w: usize) -> Vec<Option<(i32, i32)>> {
    let w = w as i32;
    let of = |places: &[Place]| -> Vec<usize> { (0..guests.len()).filter(|i| places.contains(&guests[*i].place)).collect() };
    let guides = (0..guests.len()).filter(|i| matches!(guests[*i].place, Place::Guides(_)));
    let (front, desks, rugs) = (guides.chain(of(&[Place::Asks, Place::Fell])).collect::<Vec<_>>(), of(&[Place::Works]), of(&[Place::Done, Place::Rests]));
    let fits = |all: usize, room: i32, step: i32| (all as i32).min((room / step).max(0));
    let mut out = vec![None; guests.len()];

    // Who needs the person comes first, then who works.
    let edge = w - HEARTH - 2;
    let f = fits(front.len(), edge - 6, FRONT_STEP);
    // The first in the list is the closest to the fire.
    for (n, i) in front.iter().take(f as usize).enumerate() {
        let y = if guests[*i].place == Place::Fell { 28 } else { 26 };
        out[*i] = Some((edge - 9 - n as i32 * FRONT_STEP, y));
    }
    let edge = edge - f * FRONT_STEP;
    let left = 11;
    let d = fits(desks.len(), edge - left, DESK_STEP);
    let r = fits(rugs.len(), edge - left - d * DESK_STEP, RUG_STEP);
    for (n, i) in rugs.iter().take(r as usize).enumerate() {
        out[*i] = Some((left + 4 + n as i32 * RUG_STEP, 25));
    }
    let left = left + r * RUG_STEP;
    let start = left + (edge - left - d * DESK_STEP) / 2;
    for (n, i) in desks.iter().take(d as usize).enumerate() {
        out[*i] = Some((start + 4 + n as i32 * DESK_STEP, 20));
    }
    out
}

/// `tick` counts the pictures; the same one gives the same picture.
pub fn draw(guests: &[Guest], w: usize, decor: Decor, tick: u64) -> Image {
    let season = decor.season;
    let mut c = Canvas { img: Image { rgba: vec![0; w * HIGH * 4], w, h: HIGH } };
    let (wide, high) = (w as i32, HIGH as i32);
    let busy = guests.iter().any(|g| matches!(g.place, Place::Asks | Place::Fell));

    c.fill(0, 0, wide, FLOOR, 0x30201C);
    for x in (0..wide).step_by(22) {
        c.fill(x, 0, 1, FLOOR, 0x2B1C19);
    }
    c.fill(0, FLOOR, wide, high - FLOOR, 0x4A3128);
    c.fill(0, FLOOR, wide, 1, 0x5E4034);
    for x in (9..wide).step_by(27) {
        c.fill(x, FLOOR + 1, 1, 3, 0x3F2922);
        c.fill(x + 13, FLOOR + 5, 1, 4, 0x3F2922);
    }
    window(&mut c, season, tick);
    hearth(&mut c, wide - HEARTH, busy, tick);
    if season == Season::Christmas {
        christmas(&mut c, wide - HEARTH, tick);
    }
    things(&mut c, wide - HEARTH, decor.stage, tick);

    let spots = places(guests, w);
    for (n, (g, at)) in guests.iter().zip(&spots).enumerate() {
        let Some((x, y)) = *at else { continue };
        // Everyone at another moment.
        let own = tick + n as u64 * 7;
        let awake = if own % 23 == 0 { Pose::Sleep } else { Pose::Sit };
        match g.place {
            Place::Asks => {
                c.figure(g.figure, if own / 3 % 2 == 0 { Pose::Wave } else { Pose::WaveLow }, x, y);
                c.fill(x - 1, 13, 11, 10, LIGHT);
                c.fill(x - 2, 14, 13, 8, LIGHT);
                c.fill(x + 3, 23, 3, 1, LIGHT);
                c.fill(x + 4, 24, 1, 1, LIGHT);
                c.map(x + 2, 15, &[".###.", "#...#", "...#.", "..#..", ".....", "..#.."], |_| FIRE);
            }
            Place::Guides(scene) => {
                c.figure(g.figure, if own / 3 % 2 == 0 { Pose::Wave } else { Pose::WaveLow }, x, y);
                c.fill(x - 1, 13, 11, 10, LIGHT);
                c.fill(x - 2, 14, 13, 8, LIGHT);
                c.fill(x + 3, 23, 3, 1, LIGHT);
                c.fill(x + 4, 24, 1, 1, LIGHT);
                // One of the crew, an arrow, a bell, a tick, and two lines of a talk.
                let sign = match scene {
                    Scene::Sessions => ["b.....b", ".bbbbb.", "bb.b.bb", "bbbbbbb", ".b...b."],
                    Scene::Icon => ["...b...", "...b...", ".bbbbb.", "..bbb..", "...b..."],
                    Scene::Notes => ["..bbb..", ".bbbbb.", ".bbbbb.", "bbbbbbb", "...b..."],
                    Scene::Answers => ["......b", ".....bb", "b...bb.", "bb.bb..", ".bbb..."],
                    Scene::Chat => ["bbbbb..", "bbbbb..", ".......", "..bbbbb", "..bbbbb"],
                };
                c.map(x + 1, 15, &sign, |_| WOOD_LIGHT);
            }
            Place::Fell => {
                c.figure(g.figure, Pose::Down, x, y);
                // Seeing stars.
                let turn = (own / 2 % 2) as i32;
                c.map(x + turn, y - 4, &[".o.....", "ooo...o", ".o....."], |_| STAR);
            }
            Place::Works => {
                c.figure(g.figure, awake, x, y);
                c.fill(x - 4, 27, 19, 1, WOOD_LIGHT);
                c.fill(x - 3, 28, 1, 6, WOOD);
                c.fill(x + 13, 28, 1, 6, WOOD);
                c.fill(x + 8, 22, 6, 4, DARK);
                c.fill(x + 7, 26, 8, 1, INK);
                for (line, step) in [(23, 2), (24, 3)] {
                    let long = 1 + (own / 2 * step % 4) as i32;
                    c.fill(x + 9, line, long, 1, GOLD);
                }
            }
            Place::Done | Place::Rests => {
                c.fill(x - 4, 33, 17, 2, 0x59406B);
                c.fill(x - 3, 32, 15, 1, 0x6D5182);
                if g.place == Place::Done {
                    c.figure(g.figure, awake, x, y);
                    c.fill(x + 9, 26, 4, 5, LIGHT);
                    c.fill(x + 10, 27, 2, 1, INK);
                    c.fill(x + 10, 29, 1, 1, INK);
                } else {
                    c.figure(g.figure, Pose::Sleep, x, y);
                    let up = (own / 4 % 2) as i32;
                    c.map(x + 9, 25 - up, &["zzz", "..z", ".z.", "zzz"].map(|r| r), |_| 0xD6BFAC);
                }
            }
        }
    }
    c.img
}

/// What finished work has brought, in the order of `grown::THINGS`. `x` is the left edge of the fireplace.
/// None of it stands where a guest or the tree does.
fn things(c: &mut Canvas, x: i32, stage: u8, tick: u64) {
    const LEAF: u32 = 0x4F8F5E;
    const SHADE: u32 = 0x36694A;
    const POT: u32 = 0xB5654A;
    let green = |k: u8| match k {
        b'g' => LEAF,
        b'd' => SHADE,
        b'r' => 0xE58A9B,
        _ => POT,
    };
    if stage >= 1 {
        c.map(49, 17, &["..r..", ".rgg.", "gg.dg", ".gd..", ".ppp.", ".ppp.", ".ppp."], green);
    }
    // The wall between the window and the fire, as far as there is one.
    let shelf = x - 21;
    if stage >= 2 && shelf > 60 {
        let books = ["..........bb....", "aa.cc.ee..bb....", "aa.cc.eeffbb..o.", "aaccc.eeffbb.oo.", "aaccc.eeffbb.oo.", "aaccc.eeffbb.oo."];
        c.map(shelf, 3, &books, |k| match k {
            b'a' => 0xA8475C,
            b'b' => 0x4C6CA8,
            b'c' => 0xD9A05B,
            b'e' => 0x5E8C6A,
            b'f' => 0x8A6BB0,
            _ => 0xE8D5B8,
        });
        c.fill(shelf - 1, 9, 18, 1, WOOD_LIGHT);
        c.fill(shelf + 1, 10, 1, 2, WOOD);
        c.fill(shelf + 14, 10, 1, 2, WOOD);
    }
    if stage >= 3 {
        c.fill(x + 1, 34, 28, 4, 0x7A3E4E);
        c.fill(x + 2, 35, 26, 2, 0x96566A);
        for at in (x + 4..x + 27).step_by(4) {
            c.fill(at, 35, 2, 1, STAR);
            c.fill(at + 1, 36, 2, 1, 0xC98A6A);
        }
    }
    if stage >= 4 {
        // Asleep. It breathes, its tail moves, and now and then it looks up.
        let rows = if tick % 41 > 35 {
            ["k.......k.k..", "k.......kkkkk", "kkkkkkkkkykyk", "kkkskskkkkkkk", "kkkkkkkkkkkk."]
        } else if tick / 6 % 4 == 0 {
            ["k.......k.k..", "k.kkkkk.kkkkk", "kkkskskkkkkkk", "kkkskskkkekek", "kkkkkkkkkkkk."]
        } else {
            ["........k.k..", "..kkkkk.kkkkk", ".kkskskkkkkkk", "kkkskskkkekek", "kkkkkkkkkkkk."]
        };
        c.map(x + 9, 31, &rows, |k| match k {
            b'k' => 0xE0A25E,
            b's' | b'e' => 0xB5713A,
            b'y' => 0x3E7D58,
            _ => DARK,
        });
    }
    if stage >= 5 {
        let leaves = ["...g....", "g..gg...", "gg.gd.g.", ".ggd.gg.", "..gdgg..", "g.gdd..g", "gg.d..gg", ".ggdggd.", "...dd...", "...d....", ".pppppp.", ".pppppp.", "..pppp..", "..pppp.."];
        c.map(0, 19, &leaves, green);
    }
    if stage >= 6 && x > 95 {
        clock(c, 63, 1, tick);
    }
}

/// A clock with the real time in rough steps.
fn clock(c: &mut Canvas, x: i32, y: i32, tick: u64) {
    c.map(x, y, &["..www..", ".wlllw.", "wlllllw", "wlllllw", "wlllllw", ".wlllw.", "..www.."], |k| if k == b'w' { WOOD_LIGHT } else { LIGHT });
    let now = Local::now();
    let hand = |part: f64, long: f64| {
        let (sin, cos) = (part * std::f64::consts::TAU).sin_cos();
        (x + 3 + (sin * long).round() as i32, y + 3 - (cos * long).round() as i32)
    };
    let (mx, my) = hand(f64::from(now.minute()) / 60.0, 2.0);
    let (hx, hy) = hand(f64::from(now.hour() % 12) / 12.0, 1.0);
    c.dot(mx, my, INK, 1.0);
    let (nx, ny) = hand(f64::from(now.minute()) / 60.0, 1.0);
    c.dot(nx, ny, INK, 1.0);
    c.dot(hx, hy, DARK, 1.0);
    c.dot(x + 3, y + 3, if tick % 8 < 4 { DARK } else { INK }, 1.0);
}

/// What goes by outside. Everything stays within the panes.
fn outside(c: &mut Canvas, season: Season, tick: u64) {
    const HIGH: i32 = 19;
    const WIDE: i32 = 46;
    let t = tick as i32 % (HIGH * WIDE * 12);
    // Falls by one cell in `slow` pictures and drifts to the side.
    let mut fall = |many: i32, slow: i32, drift: i32, inks: &[u32]| {
        for n in 0..many {
            let down = t / slow + n * 11;
            let x = (n * 17 + down * drift / 3 + (down / 3 % 2)).rem_euclid(WIDE);
            c.dot(10 + x, 4 + down.rem_euclid(HIGH), inks[n as usize % inks.len()], if n % 3 == 0 { 0.6 } else { 0.95 });
        }
    };
    match season {
        Season::Plain => {}
        Season::Spring => {
            fall(9, 3, 2, &[0xF7C6D2, 0xEFA9BC]);
            // A branch with blossoms.
            c.map(10, 4, &["bbbbb.p....", "..p.bbbp...", ".ppp..pbbp.", "..p.....pp."], |k| if k == b'b' { 0x5A4038 } else { 0xF2B4C6 });
        }
        Season::Summer => {
            // Fireflies over the grass.
            c.fill(10, 21, WIDE, 2, 0x23402F);
            for x in (0..WIDE).step_by(3) {
                c.dot(10 + x, 20, 0x23402F, 1.0);
            }
            for n in 0..7 {
                let glow = [0.25, 0.7, 1.0, 0.7, 0.25, 0.0, 0.0, 0.0][((t / 2 + n * 3) % 8) as usize];
                let (x, y) = ((n * 13 + t / 9) % WIDE, 9 + (n * 5 + (t / 7) % 3) % 10);
                c.dot(10 + x, 4 + y, 0xE9F07A, glow);
            }
        }
        Season::Autumn => fall(8, 3, -2, &[0xD98A3D, 0xE8B04A, 0xA8663A]),
        Season::Winter | Season::Christmas => {
            fall(17, 3, 1, &[0xFFFFFF, 0xDCE4FF]);
            c.fill(10, 21, WIDE, 2, 0xDDE3F5);
            for (x, w) in [(3, 9), (18, 6), (30, 12)] {
                c.fill(10 + x, 20, w, 1, 0xDDE3F5);
            }
        }
    }
}

const TREE: [&str; 22] = [
    ".......s.......",
    "......sss......",
    ".......g.......",
    "......ggd......",
    ".....gggdd.....",
    "....g1gggdd....",
    "......ggd......",
    ".....gg2dd.....",
    "....ggggddd....",
    "...ggggg3ddd...",
    "..gg3ggggdddd..",
    ".....gggdd.....",
    "....gggggdd....",
    "...g2ggg1ddd...",
    "..gggggggdddd..",
    ".gggg3gggg2ddd.",
    "gg1ggggggggdddd",
    "......www......",
    "......www......",
    "....ppppppp....",
    "....ppppppp....",
    ".....ppppp.....",
];

/// A tree next to the window, and the fireplace dressed up. `x` is the left edge of the fireplace.
fn christmas(c: &mut Canvas, x: i32, tick: u64) {
    // Every light has its own moment to be dim.
    let light = |n: u64, ink: u32, dim: u32| if (tick / 3 + n) % 4 == 0 { dim } else { ink };
    let (gold, rose, blue) = (light(0, GOLD, 0x8A7A3C), light(1, 0xF29BB0, 0x7D5F62), light(2, 0x9CC2FF, 0x5A7383));
    // Not in a narrow window, where the guests need the room.
    if x > 95 {
        c.map(61, FLOOR + 1 - TREE.len() as i32, &TREE, |k| match k {
            b's' => STAR,
            b'g' => 0x3E7D58,
            b'd' => 0x2D5E43,
            b'1' => gold,
            b'2' => rose,
            b'3' => blue,
            b'w' => WOOD,
            _ => 0x7A4A5E,
        });
    }
    for i in 0..30 {
        let hangs = 7 + [0, 1, 1, 1, 0][(i % 5) as usize];
        c.dot(x + i, hangs, if i % 5 == 2 { [gold, rose, blue][(i / 5 % 3) as usize] } else { 0x3E7D58 }, 1.0);
    }
    for (at, ink) in [(x + 2, 0xA8475C), (x + 25, 0x4C6CA8)] {
        c.map(at, 11, &["lll.", "lll.", "iii.", "iii.", "iiii", "iiii"], |k| if k == b'l' { LIGHT } else { ink });
    }
}

fn window(c: &mut Canvas, season: Season, tick: u64) {
    c.fill(9, 3, 48, 21, WOOD);
    c.fill(10, 4, 46, 19, 0x151B3A);
    c.fill(10, 17, 46, 6, 0x1E2750);
    for (n, (x, y, light)) in [(14, 7, 1.0), (21, 12, 0.6), (26, 6, 0.8), (36, 14, 0.7), (38, 8, 1.0), (52, 15, 0.8), (17, 18, 0.5), (44, 19, 0.5), (29, 10, 0.4)].into_iter().enumerate() {
        // Now and then one of them twinkles.
        let dim = (tick / 2 + n as u64 * 5) % 19 == 0;
        c.dot(x, y, LIGHT, if dim { light * 0.4 } else { light });
    }
    c.map(46, 6, &["..##", "##..", "##..", "####", ".##."], |_| LIGHT);
    outside(c, season, tick);
    c.fill(32, 4, 1, 19, WOOD);
    c.fill(8, 24, 50, 1, 0x80594A);
}

const FLAMES: [[&str; 8]; 3] = [
    ["....F.....", "...FF..F..", ".F.FFF.FF.", ".FFFOFFFF.", "FFFOOFOFFF", "FFOOYOOOFF", "FOOYYYYOOF", ".OYYWYYYO."],
    [".....F....", "..F.FF....", "..FFFF..F.", ".FFOFFFFF.", ".FFOOFOOFF", "FFOOOYOOFF", "FOYYYYYOOF", ".OYYYWYYO."],
    ["...F......", "...FF...F.", "F..FFF.FF.", "FFFFOFFFF.", "FFOOOFOOF.", "FFOOYYOOFF", "FOOYYYYOOF", ".OYWYYYYO."],
];

const EMBERS: [[&str; 5]; 3] = [
    ["....F.....", "...FF.F...", "..FFOFFF..", ".FOOYOOFF.", ".OYYWYYOO."],
    ["......F...", "...F.FF...", "..FFFOFF..", ".FFOYYOOF.", ".OOYYWYYO."],
    ["..........", "...F..F...", "..FFFFFF..", ".FOOYYOFF.", ".OYWYYYOO."],
];

/// The fire is high when somebody waits for the person, and low otherwise.
fn hearth(c: &mut Canvas, x: i32, high: bool, tick: u64) {
    c.fill(x + 2, 6, 26, 25, WOOD);
    c.fill(x, 5, 30, 2, WOOD_LIGHT);
    c.fill(x + 6, 12, 18, 19, 0x1B1110);
    for y in (8..30).step_by(3) {
        for at in (2 + (y % 2) * 2..28).step_by(5).filter(|at| !(6..24).contains(at)) {
            c.dot(x + at, y, 0x59392D, 1.0);
        }
    }
    c.fill(x + 8, 29, 14, 1, 0x8A4A2C);
    let now = (tick % 3) as usize;
    let flames: &[&str] = if high { &FLAMES[now] } else { &EMBERS[now] };
    c.map(x + 10, 29 - flames.len() as i32, flames, |k| match k {
        b'F' if high => FIRE,
        b'F' | b'O' => EMBER,
        b'Y' => GOLD,
        _ => LIGHT,
    });
    // Its light on the room, in rings of whole cells.
    let flicker = (tick % 3) as f32 * 0.6;
    for y in 0..HIGH as i32 {
        for at in x - 22..c.img.w as i32 {
            let far = (((at - x - 15) as f32).powi(2) + ((y - 29) as f32 / 0.55).powi(2)).sqrt();
            let rings = [34.0, 25.0, 16.0].iter().filter(|r| far < **r * if high { 1.0 } else { 0.75 } + flicker).count();
            c.dot(at, y, EMBER, rings as f32 * 0.055);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guests(asks: usize, works: usize, rests: usize) -> Vec<Guest> {
        let of = |place, n| (0..n).map(move |i| Guest { figure: i as u32, place });
        of(Place::Rests, rests).chain(of(Place::Works, works)).chain(of(Place::Asks, asks)).collect()
    }

    #[test]
    fn nobody_stands_on_anybody() {
        for w in [100, 135, 179, 300] {
            for (a, b, c) in [(0, 0, 0), (1, 0, 0), (2, 2, 2), (0, 9, 9), (9, 9, 9), (30, 1, 1)] {
                let all = guests(a, b, c);
                let mut taken: Vec<(i32, i32)> = places(&all, w)
                    .iter()
                    .zip(&all)
                    .filter_map(|(at, g)| {
                        let x = (*at)?.0;
                        Some(match g.place {
                            Place::Works => (x - 4, x + 15),
                            Place::Asks | Place::Fell => (x - 2, x + 11),
                            _ => (x - 4, x + 13),
                        })
                    })
                    .collect();
                taken.sort();
                assert!(taken.windows(2).all(|t| t[0].1 <= t[1].0), "{w}: {taken:?}");
                assert!(taken.iter().all(|(l, r)| *l >= 0 && *r <= w as i32 - HEARTH + 1), "{w}: {taken:?}");
            }
        }
    }

    #[test]
    fn who_needs_the_person_is_always_there() {
        let all = guests(3, 9, 9);
        let at = places(&all, 135);
        assert!(at[18..].iter().all(Option::is_some));
        assert!(at[18] > at[19], "the first one is the closest to the fire");
        // Everyone fits into a usual window.
        assert!(places(&guests(2, 2, 2), 179).iter().all(Option::is_some));
        // Whoever shows a new person around stands where the first one would.
        let guide = Guest { figure: 1, place: Place::Guides(Scene::Notes) };
        let with: Vec<Guest> = all.iter().copied().chain([guide]).collect();
        assert_eq!(places(&with, 135)[21], at[18]);
    }

    #[test]
    fn the_picture_is_full_and_moves() {
        let all = guests(1, 1, 1);
        let (a, b) = (draw(&all, 179, Decor::default(), 0), draw(&all, 179, Decor::default(), 1));
        assert_eq!(a.rgba.len(), 179 * HIGH * 4);
        assert!(a.rgba.chunks(4).all(|p| p[3] == 255));
        assert!(a.rgba != b.rgba && a.rgba == draw(&all, 179, Decor::default(), 0).rgba);
    }

    #[test]
    fn every_thing_changes_the_picture() {
        for w in [100, 135, 179] {
            let of = |stage| draw(&[], w, Decor { season: Season::Plain, stage }, 5).rgba;
            for stage in 1..=crate::grown::FULL {
                assert!(of(stage) != of(stage - 1) || w == 100, "{w} {stage}");
            }
        }
    }

    #[test]
    fn every_season_has_its_days_and_its_picture() {
        let on = |m, d| Season::on(NaiveDate::from_ymd_opt(2027, m, d).unwrap());
        assert_eq!([(12, 14), (12, 24), (12, 27), (2, 28), (3, 1), (6, 1), (9, 1), (11, 30)].map(|(m, d)| on(m, d)), [
            Season::Winter, Season::Christmas, Season::Winter, Season::Winter, Season::Spring, Season::Summer, Season::Autumn, Season::Autumn,
        ]);
        let plain = draw(&[], 179, Decor::default(), 5).rgba;
        for s in [Season::Spring, Season::Summer, Season::Autumn, Season::Winter, Season::Christmas] {
            let img = draw(&[], 179, Decor { season: s, stage: 0 }, 5);
            assert!(img.rgba != plain && img.rgba.len() == plain.len(), "{s:?}");
            // Only Christmas changes anything but the view from the window.
            let elsewhere = (0..plain.len() / 4).filter(|i| plain[i * 4..i * 4 + 4] != img.rgba[i * 4..i * 4 + 4]).any(|i| !(10..56).contains(&(i % 179)) || !(4..23).contains(&(i / 179)));
            assert_eq!(elsewhere, s == Season::Christmas);
            for tick in [u64::MAX / 2, 1 << 33] {
                draw(&[], 60, Decor { season: s, stage: crate::grown::FULL }, tick);
            }
        }
    }
}
