//! The moving pictures beside the first steps: how to open the card, how a notification comes, how to answer,
//! how to talk to a session, and on Windows how to take the icon out from behind the "^". They are drawn cell by cell, with the pixel that
//! the person has chosen, and hold no words, so that they are the same in every language.

use crate::crew::{self, Pose};
use crate::guide::Scene;
use crate::pixels::{self, Image, Pixel};
use crate::room::Canvas;

pub const WIDE: usize = 118;
pub const HIGH: usize = 62;
/// Pictures per second, and how long it takes until everything starts again.
pub const PACE: f64 = 10.0;
pub const SECONDS: f64 = 6.0;

const SKY: u32 = 0x2C3566;
const BAR: u32 = 0x1B2140;
const EDGE: u32 = 0x3A4478;
const HELD: u32 = 0x39437A;
const FRAME: u32 = 0x4A558F;
const INSIDE: u32 = 0x232A52;
const OTHERS: u32 = 0x6C78B4;
const SIGNS: u32 = 0xC9D2EE;
const GOLD: u32 = 0xFFD48A;
const FIRE: u32 = 0xFF5A3C;
const DONE: u32 = 0x8FE3C0;
const CARD: u32 = 0x271A18;
const BORDER: u32 = 0x8A6A5A;
const ROW: u32 = 0x48322B;
const TEXT: u32 = 0xFFEFD8;
const FAINT: u32 = 0xB0968A;
const PAPER: u32 = 0xFFFBEF;

const ONE: [&str; 5] = [".#.", "##.", ".#.", ".#.", "###"];
const TWO: [&str; 5] = ["##.", "..#", ".#.", "#..", "###"];
const CHECK: [&str; 6] = ["......#", ".....##", "#...##.", "##.##..", ".###...", "..#...."];
const CROSS: [&str; 5] = ["#...#", ".#.#.", "..#..", ".#.#.", "#...#"];
const POINTER: [&str; 11] = [
    "K.......", "KK......", "KWK.....", "KWWK....", "KWWWK...", "KWWWWK..", "KWWWWWK.", "KWWKKK..", "KWKWK...", "KK.KWK..", "K...KK..",
];
const MOUSE: [&str; 9] = [".KKKKK.", "KWWKRRK", "KWWKRRK", "KWWKRRK", "KKKKKKK", "KWWWWWK", "KWWWWWK", "KWWWWWK", ".KKKKK."];

/// The middle of the icon: in the menu bar of a Mac, and in the taskbar of Windows.
const ON_MAC: (i32, i32) = (75, 7);
const ON_WINDOWS: (i32, i32) = (57, 53);
/// Where the taskbar starts, and where the menu bar ends.
const TASKBAR: i32 = 44;
const MENU_BAR: i32 = 14;

/// How long the words are.
const WORDS: [i32; 7] = [7, 4, 9, 5, 8, 6, 7];

type Spot = (f32, f32);

struct Picture {
    c: Canvas,
    pixel: Pixel,
    win: bool,
    /// Seconds since the start.
    at: f32,
}

/// From 0 to 1, slow at both ends.
fn ease(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Where the pointer is: it starts at `from`, and is at each place at the end of its time.
fn way(at: f32, from: Spot, stops: &[(f32, f32, Spot)]) -> Spot {
    stops.iter().filter(|(start, ..)| at >= *start).fold(from, |was, (start, end, to)| {
        let k = ease((at - start) / (end - start));
        (was.0 + (to.0 - was.0) * k, was.1 + (to.1 - was.1) * k)
    })
}

impl Picture {
    /// A box without its four corners.
    fn soft_box(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        self.c.fill(x + 1, y, w - 2, h, color);
        self.c.fill(x, y + 1, w, h - 2, color);
    }

    fn ink(&mut self, x: i32, y: i32, rows: &[&str], color: u32) {
        self.c.map(x, y, rows, |_| color);
    }

    fn card(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.soft_box(x, y, w, h, BORDER);
        self.soft_box(x + 1, y + 1, w - 2, h - 2, CARD);
    }

    /// Something written, too small to read.
    fn words(&mut self, x: i32, y: i32, w: i32, color: u32) {
        let mut at = 0;
        for long in WORDS {
            if at + long > w {
                break;
            }
            self.c.fill(x + at, y, long, 1, color);
            at += long + 2;
        }
    }

    /// The same words, but only as far as they are written yet.
    fn typed(&mut self, x: i32, y: i32, w: i32, color: u32) {
        let mut at = 0;
        for long in WORDS {
            self.c.fill(x + at, y, long.min(w - at).max(0), 1, color);
            at += long + 2;
        }
    }

    fn pointer(&mut self, (x, y): Spot) {
        self.c.map(x.round() as i32, y.round() as i32, &POINTER, |k| if k == b'K' { 0x1B1220 } else { PAPER });
    }

    /// A short flash around the tip of the pointer.
    fn click(&mut self, (x, y): Spot, when: f32) {
        let since = self.at - when;
        if !(0.0..0.35).contains(&since) {
            return;
        }
        let (x, y, r) = (x as i32, y as i32, if since < 0.18 { 3 } else { 5 });
        for (x, y, w, h) in [(x - 1, y - r - 1, 2, 2), (x - 1, y + r, 2, 2), (x - r - 1, y - 1, 2, 2), (x + r, y - 1, 2, 2)] {
            self.c.fill(x, y, w, h, GOLD);
        }
    }

    /// The chosen pixel around a place. It glitters where agents work.
    fn icon(&mut self, middle: (i32, i32), part: f32, glitters: bool) {
        let (w, h) = self.pixel.size();
        let frame = (self.at * 4.0) as usize;
        for (x, y, color) in self.pixel.cells() {
            let to = (middle.0 - w / 2 + x, middle.1 - h / 2 + y);
            self.c.dot(to.0, to.1, color, part);
            if glitters {
                self.c.dot(to.0, to.1, 0xFFFFFF, pixels::flash(x as usize, y as usize, frame) * 0.8);
            }
        }
    }

    fn number(&mut self, middle: (i32, i32)) {
        let (w, h) = self.pixel.size();
        if self.win {
            let (x, y) = (middle.0 + w - w / 2 - 2, middle.1 + h - h / 2 - 5);
            self.c.fill(x, y, 5, 7, 0xD8321A);
            self.ink(x + 1, y + 1, &ONE, 0xFFFFFF);
        } else {
            self.ink(middle.0 + w - w / 2 + 3, 5, &ONE, FIRE);
        }
    }

    fn icon_place(&self) -> (i32, i32) {
        if self.win { ON_WINDOWS } else { ON_MAC }
    }

    /// The screen of a Mac or of Windows, without our icon.
    fn desk(&mut self) {
        let (w, h) = (WIDE as i32, HIGH as i32);
        self.c.fill(0, 0, w, h, SKY);
        for i in 0..14 {
            self.c.dot((i * 37 + 9) % w, 16 + (i * 23) % 28, if i % 3 == 0 { 0xFFE9C4 } else { 0x5A66A8 }, 1.0);
        }
        let time = ["##......###.###", "..#..#..#.#...#", ".#......#.#..#.", "..#..#..#.#..#.", "##......###..#."];
        let network = [".#####.", "#.....#", "..###..", ".#...#.", "...#..."];
        if self.win {
            self.c.fill(0, TASKBAR, w, h - TASKBAR, BAR);
            self.c.fill(0, TASKBAR, w, 1, EDGE);
            for (x, y) in [(5, 50), (9, 50), (5, 54), (9, 54)] {
                self.c.fill(x, y, 3, 3, 0xA9C1FF);
            }
            self.ink(72, 51, &network, SIGNS);
            self.ink(83, 50, &["..#..#.", ".##...#", "###.#.#", "###.#.#", ".##...#", "..#..#."], SIGNS);
            self.ink(98, 51, &time, SIGNS);
        } else {
            self.c.fill(0, 0, w, MENU_BAR, BAR);
            self.ink(92, 5, &network, SIGNS);
            self.ink(101, 5, &time, SIGNS);
        }
    }

    /// The "^" of Windows. DotCrew has no such signs, but this one is a button there and has to look like it.
    fn hidden_icons(&mut self, x: i32, held: bool) {
        if held {
            self.soft_box(x - 5, TASKBAR + 1, 15, 16, HELD);
        }
        self.ink(x, 52, &["..#..", ".#.#.", "#...#"], if held { GOLD } else { SIGNS });
    }

    /// The icon next to the clock with the number of those who wait, and lighter behind it while its card is open.
    fn our_icon(&mut self, waits: bool, open: bool) {
        let (middle, (w, h)) = (self.icon_place(), self.pixel.size());
        if open && self.win {
            self.soft_box(middle.0 - w / 2 - 3, TASKBAR + 1, w + 7, 16, HELD);
        } else if open {
            self.soft_box(middle.0 - w / 2 - 2, (7 - h / 2 - 1).max(0), w + if waits { 10 } else { 4 }, h + 2, HELD);
        }
        self.icon(middle, 1.0, true);
        if waits {
            self.number(middle);
        }
    }

    /// One session on the card.
    fn session(&mut self, x: i32, y: i32, w: i32, name: &str, state: State) {
        let beat = (self.at * 4.0) as i32;
        let (mut pose, mut hop) = (Pose::Sit, 0);
        match state {
            State::Asks => {
                self.soft_box(x, y, w, 12, ROW);
                self.soft_box(x + w - 13, y + 3, 10, 6, FIRE);
                pose = if beat % 2 == 0 { Pose::Wave } else { Pose::WaveLow };
            }
            State::Works => {
                hop = beat % 2;
                for i in 0..3 {
                    self.c.fill(x + w - 11 + i * 3, y + 5, 2, 2, if beat % 3 == i { GOLD } else { 0x6B4A3B });
                }
            }
            State::Done => self.ink(x + w - 11, y + 3, &CHECK, DONE),
        }
        self.c.figure(crew::number(name), pose, x + 3, y + 3 - hop);
        let wide = if state == State::Asks { 20 } else { 26 };
        self.words(x + 16, y + 4, wide, TEXT);
        self.words(x + 16, y + 7, 16, FAINT);
    }

    /// The icon opens the card.
    fn sessions(&mut self) {
        let open = (2.0..5.2).contains(&self.at);
        self.desk();
        if self.win {
            self.hidden_icons(40, false);
        }
        self.our_icon(true, (1.7..5.2).contains(&self.at));
        if open {
            let (x, y) = if self.win { (28, 1) } else { (52, 16) };
            self.card(x, y, 62, 42);
            for (i, (name, state)) in [("payment-server", State::Asks), ("mobile-app", State::Works), ("blog", State::Done)].into_iter().enumerate() {
                self.session(x + 3, y + 3 + 12 * i as i32, 56, name, state);
            }
        }
        let (tip, rest) = ((self.icon_place().0 as f32, self.icon_place().1 as f32), (14.0, 30.0));
        self.click(tip, 1.9);
        self.pointer(way(self.at, rest, &[(0.5, 1.6, tip), (5.2, 5.9, rest)]));
        // The right button of the mouse.
        if self.win && (1.1..3.6).contains(&self.at) {
            let lit = if (self.at * 5.0) as i32 % 2 == 1 || self.at < 1.8 { 0xFF8E4A } else { 0xFFC9A3 };
            self.c.map(22, 48, &MOUSE, |k| match k {
                b'K' => 0x1B1220,
                b'R' => lit,
                _ => PAPER,
            });
        }
    }

    /// A notification comes while the person writes.
    fn notes(&mut self) {
        self.desk();
        if self.win {
            self.hidden_icons(40, false);
        }
        self.our_icon(self.at >= 1.6, false);
        let top = if self.win { 5 } else { 18 };
        self.soft_box(5, top, 48, if self.win { 35 } else { 40 }, PAPER);
        self.soft_box(5, top, 48, 6, 0xD3C3B0);
        if self.win {
            self.ink(47, top + 1, &["#.#", ".#.", "#.#"], 0x7D6A60);
        } else {
            (0..3).for_each(|i| self.c.fill(8 + i * 3, top + 2, 2, 2, 0x8A7566));
        }
        let mut left = 22 + (self.at * 8.0) as i32;
        for (i, long) in [36, 30, 38, 24].into_iter().enumerate() {
            let (y, w) = (top + 11 + 6 * i as i32, left.clamp(0, long));
            self.c.fill(10, y, w, 1, 0x7D6A60);
            if (0..long).contains(&left) {
                self.c.fill(11 + w, y - 2, 1, 4, 0xFF8E4A);
            }
            left -= long;
        }
        let there = ease((self.at - 1.6) / 0.4) - ease((self.at - 5.2) / 0.35);
        if there > 0.0 {
            let (x, y) = (60 + ((1.0 - there) * 62.0).round() as i32, if self.win { 21 } else { 18 });
            self.card(x, y, 55, 20);
            self.soft_box(x + 2, y + 2, 16, 16, 0x18204F);
            self.icon((x + 10, y + 10), 1.0, false);
            self.words(x + 21, y + 5, 28, TEXT);
            self.soft_box(x + 21, y + 8, 14, 4, FIRE);
            self.words(x + 21, y + 14, 22, FAINT);
        }
    }

    /// The command is read and allowed.
    fn answers(&mut self) {
        let allowed = self.at >= 3.1;
        self.desk();
        if self.win {
            self.hidden_icons(40, false);
        }
        self.our_icon(!allowed, true);
        let (x, y, w) = if self.win { (22, 1, 74) } else { (34, 16, 74) };
        self.card(x, y, w, 42);
        if allowed {
            for (i, (name, state)) in [("payment-server", State::Works), ("mobile-app", State::Works), ("blog", State::Done)].into_iter().enumerate() {
                self.session(x + 4, y + 3 + 12 * i as i32, w - 8, name, state);
            }
        } else {
            let pose = if (self.at * 4.0) as i32 % 2 == 0 { Pose::Wave } else { Pose::WaveLow };
            self.c.figure(crew::number("payment-server"), pose, x + 5, y + 5);
            self.words(x + 19, y + 6, 30, TEXT);
            self.words(x + 19, y + 9, 18, FAINT);
            self.soft_box(x + w - 15, y + 4, 11, 6, FIRE);
            self.soft_box(x + 5, y + 15, w - 10, 10, 0x14100F);
            self.c.fill(x + 8, y + 18, 2, 4, GOLD);
            self.words(x + 13, y + 19, 44, TEXT);
            self.soft_box(x + 5, y + 28, 31, 10, ROW);
            self.ink(x + 18, y + 30, &CROSS, FAINT);
            self.soft_box(x + 38, y + 28, 31, 10, if self.at >= 2.8 { 0xC99A4E } else { GOLD });
            self.ink(x + 50, y + 30, &CHECK, CARD);
        }
        let home = (self.icon_place().0 as f32, self.icon_place().1 as f32);
        let allow = ((x + 58) as f32, (y + 34) as f32);
        self.click(allow, 2.9);
        self.pointer(way(self.at, home, &[(1.4, 2.5, allow), (4.4, 5.4, home)]));
    }

    /// A task is written in the window and sent, and the agent answers.
    fn chat(&mut self) {
        const BUBBLE: u32 = 0x674537;
        let (at, sent, answered) = (self.at, self.at >= 2.9, self.at >= 4.3);
        self.desk();
        if self.win {
            self.hidden_icons(40, false);
        }
        self.our_icon(false, false);
        let (x, y, w) = (7, if self.win { 1 } else { 17 }, 100);
        self.card(x, y, w, 42);
        // The sessions, and the one that is open.
        self.soft_box(x + 3, y + 3, 17, 12, ROW);
        for (i, name) in ["payment-server", "mobile-app", "blog"].into_iter().enumerate() {
            let hop = if i == 0 && sent && !answered { (at * 4.0) as i32 % 2 } else { 0 };
            self.c.figure(crew::number(name), Pose::Sit, x + 6, y + 6 + 12 * i as i32 - hop);
        }
        self.c.fill(x + 22, y + 1, 1, 40, ROW);
        let (left, right) = (x + 26, x + w - 4);
        self.words(left, y + 5, 40, TEXT);
        self.words(left, y + 8, 24, FAINT);
        if sent {
            self.soft_box(right - 38, y + 12, 38, 7, BUBBLE);
            self.words(right - 35, y + 15, 32, TEXT);
            if answered {
                self.ink(left, y + 21, &CHECK, DONE);
                self.words(left + 10, y + 23, 36, TEXT);
            } else {
                let beat = (at * 4.0) as i32;
                (0..3).for_each(|i| self.c.fill(left + i * 3, y + 23, 2, 2, if beat % 3 == i { GOLD } else { 0x6B4A3B }));
            }
        }
        // The field, and the button next to it.
        self.soft_box(left - 1, y + 30, right - left + 1, 9, BORDER);
        self.soft_box(left, y + 31, right - left - 1, 7, 0x1D1312);
        let written = if sent { 0 } else { ((at - 0.6) * 20.0).clamp(0.0, 32.0) as i32 };
        self.typed(left + 3, y + 34, written, TEXT);
        if !sent && (written > 0 || (at * 3.0) as i32 % 2 == 0) {
            self.c.fill(left + 4 + written, y + 32, 1, 5, 0xFF8E4A);
        }
        let button = (right - 14, y + 32);
        self.soft_box(button.0, button.1, 12, 5, if written > 0 { GOLD } else { ROW });
        let (tip, rest) = (((button.0 + 6) as f32, (button.1 + 2) as f32), ((right - 20) as f32, (y + 23) as f32));
        self.click(tip, 2.8);
        self.pointer(way(at, rest, &[(2.0, 2.6, tip), (5.2, 5.9, rest)]));
    }

    fn step(&mut self, x: i32, y: i32, digit: &[&str]) {
        self.c.fill(x, y, 9, 9, GOLD);
        self.ink(x + 3, y + 2, digit, CARD);
    }

    /// The icon is dragged out. As a still picture it shows the whole way at once.
    fn icon_out(&mut self, still: bool) {
        const HIDDEN: (i32, i32) = (23, 29);
        let (at, place) = (self.at, ON_WINDOWS);
        let (open, out) = (still || (1.1..4.6).contains(&at), !still && at >= 4.0);
        self.desk();
        self.hidden_icons(19, still || (0.9..4.6).contains(&at));
        if open {
            self.soft_box(2, 6, 44, 34, FRAME);
            self.soft_box(3, 7, 42, 32, INSIDE);
            self.ink(8, 12, &["####", "#..#", "#..#", "####"], OTHERS);
            self.ink(21, 12, &[".##.", "####", "####", ".##."], OTHERS);
            self.ink(34, 12, &["#..#", ".##.", ".##.", "#..#"], OTHERS);
            self.ink(8, 27, &["#..#", ".##.", ".##.", "#..#"], OTHERS);
            if !out {
                // The way to its place.
                for (x, y) in [(34, 26), (38, 25), (42, 25), (46, 26), (50, 28), (53, 31), (55, 34), (57, 37), (57, 40)] {
                    self.c.fill(x, y, 2, 2, GOLD);
                }
                for i in (0..17).step_by(2) {
                    for (x, y) in [(place.0 - 8 + i, 45), (place.0 - 8 + i, 61), (place.0 - 8, 45 + i), (place.0 + 8, 45 + i)] {
                        self.c.dot(x, y, GOLD, 1.0);
                    }
                }
            }
        }
        let (caret, from, to) = ((21.0, 54.0), (HIDDEN.0 as f32, HIDDEN.1 as f32), (place.0 as f32, place.1 as f32));
        let hand = if still { from } else { way(at, (70.0, 24.0), &[(0.2, 0.9, caret), (1.6, 2.3, from), (2.7, 3.9, to), (4.8, 5.8, (70.0, 24.0))]) };
        if still {
            self.icon(place, 0.55, false);
        }
        if out {
            self.icon(place, 1.0, true);
            if at >= 4.8 {
                self.number(place);
            }
        } else if open {
            let held = if at >= 2.7 && !still { (hand.0 as i32, hand.1 as i32) } else { HIDDEN };
            self.icon(held, 1.0, false);
        }
        if still || at < 1.6 {
            self.step(3, 49, &ONE);
        }
        if still || (1.6..4.4).contains(&at) {
            self.step(63, 24, &TWO);
        }
        if !still {
            self.click(caret, 0.95);
        }
        self.pointer((hand.0 + 2.0, hand.1 + 2.0));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Asks,
    Works,
    Done,
}

/// The picture at a moment, or the one that tells most by itself, for people who do not want motion.
pub fn draw(scene: Scene, pixel: Pixel, win: bool, moment: Option<f64>) -> Image {
    let still = match scene {
        Scene::Sessions | Scene::Notes => 3.0,
        Scene::Answers => 2.6,
        Scene::Chat => 4.8,
        Scene::Icon => 0.0,
    };
    let at = moment.map_or(still, |m| (m % SECONDS) as f32);
    let mut p = Picture { c: Canvas::new(WIDE, HIGH), pixel, win, at };
    match scene {
        Scene::Sessions => p.sessions(),
        Scene::Icon => p.icon_out(moment.is_none()),
        Scene::Notes => p.notes(),
        Scene::Answers => p.answers(),
        Scene::Chat => p.chat(),
    }
    p.c.img
}

/// All scenes below each other, each as a still picture and at seven moments, to look at. Only for development.
#[cfg(debug_assertions)]
pub fn sheet(pixel: Pixel, win: bool) -> Image {
    const LARGE: usize = 3;
    let moments = [None, Some(0.7), Some(1.8), Some(2.9), Some(3.4), Some(4.3), Some(5.0), Some(5.5)];
    let scenes: &[Scene] = if win { &[Scene::Sessions, Scene::Icon, Scene::Notes, Scene::Answers, Scene::Chat] } else { &[Scene::Sessions, Scene::Notes, Scene::Answers, Scene::Chat] };
    let (cw, ch) = (WIDE * LARGE + 6, HIGH * LARGE + 6);
    let (w, h) = (cw * 4, ch * 2 * scenes.len());
    let mut all = Image { rgba: vec![255; w * h * 4], w, h };
    for (s, scene) in scenes.iter().enumerate() {
        for (m, moment) in moments.into_iter().enumerate() {
            let one = draw(*scene, pixel, win, moment);
            let (left, top) = (m % 4 * cw, (s * 2 + m / 4) * ch);
            for y in 0..HIGH * LARGE {
                for x in 0..WIDE * LARGE {
                    let (from, to) = ((y / LARGE * WIDE + x / LARGE) * 4, ((top + y) * w + left + x) * 4);
                    all.rgba[to..to + 4].copy_from_slice(&one.rgba[from..from + 4]);
                }
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENES: [Scene; 5] = [Scene::Sessions, Scene::Icon, Scene::Notes, Scene::Answers, Scene::Chat];

    #[test]
    fn every_pixel_fits_into_its_places() {
        for pixel in Pixel::ALL {
            let (w, h) = pixel.size();
            // The menu bar is 14 high; the dotted place in the taskbar holds 15 by 15.
            assert!(w <= 15 && h <= 13, "{pixel:?} is {w} by {h}");
            // The number next to it ends before the network sign of a Mac, and before the one of Windows.
            assert!(ON_MAC.0 + w - w / 2 + 3 + 3 < 92 && ON_WINDOWS.0 + w - w / 2 + 3 < 72, "{pixel:?}");
        }
    }

    #[test]
    fn the_pictures_are_full_and_move() {
        for scene in SCENES {
            for win in [false, true] {
                let at = |m| draw(scene, Pixel::Moon, win, m).rgba;
                let still = at(None);
                assert_eq!(still.len(), WIDE * HIGH * 4);
                assert!(still.chunks(4).all(|p| p[3] == 255));
                assert_ne!(at(Some(1.0)), at(Some(3.0)), "{scene:?}");
                assert_eq!(at(Some(1.0)), at(Some(1.0 + SECONDS)), "{scene:?} starts again");
                assert_ne!(still, draw(scene, Pixel::Cat, win, None).rgba, "{scene:?} shows the chosen pixel");
            }
        }
    }

    #[test]
    fn the_pointer_is_where_it_clicks() {
        let stops = [(0.5, 1.5, (10.0, 20.0)), (3.0, 4.0, (0.0, 0.0))];
        assert_eq!(way(0.0, (0.0, 0.0), &stops), (0.0, 0.0));
        assert_eq!(way(2.0, (0.0, 0.0), &stops), (10.0, 20.0));
        assert_eq!(way(5.0, (0.0, 0.0), &stops), (0.0, 0.0));
    }
}
