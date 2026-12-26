//! The picture for people on Windows that shows how to take the icon out from behind the "^" next to the clock.
//! It is drawn, not photographed: it holds the pixel that the person has chosen.

use crate::pixels::{Image, Pixel};
use crate::room::Canvas;

pub const WIDE: usize = 118;
pub const HIGH: usize = 62;

const SKY: u32 = 0x2C3566;
const BAR: u32 = 0x1B2140;
const EDGE: u32 = 0x3A4478;
const HELD: u32 = 0x39437A;
const FRAME: u32 = 0x4A558F;
const INSIDE: u32 = 0x232A52;
const OTHERS: u32 = 0x6C78B4;
const SIGNS: u32 = 0xC9D2EE;
const GOLD: u32 = 0xFFD48A;
const DARK: u32 = 0x271A18;

/// Where the taskbar starts.
const TASKBAR: i32 = 44;
/// The middle of the icon among the hidden ones, and the place next to the clock where it belongs.
const HIDDEN: (i32, i32) = (23, 29);
const PLACE: (i32, i32) = (50, 53);

const ONE: [&str; 5] = [".#.", "##.", ".#.", ".#.", "###"];
const TWO: [&str; 5] = ["##.", "..#", ".#.", "#..", "###"];
const HAND: [&str; 11] = [
    "..KK......",
    ".KWWK.....",
    ".KWWK.....",
    ".KWWKKK...",
    ".KWWKWWKK.",
    "KKWWWWWWWK",
    "KWWWWWWWWK",
    "KWWWWWWWWK",
    ".KWWWWWWK.",
    "..KWWWWWK.",
    "..KKKKKK..",
];

/// A box without its four corners.
fn soft_box(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, color: u32) {
    c.fill(x + 1, y, w - 2, h, color);
    c.fill(x, y + 1, w, h - 2, color);
}

fn icon(c: &mut Canvas, pixel: Pixel, middle: (i32, i32), part: f32) {
    let (w, h) = pixel.size();
    for (x, y, color) in pixel.cells() {
        c.dot(middle.0 - w / 2 + x, middle.1 - h / 2 + y, color, part);
    }
}

fn step(c: &mut Canvas, x: i32, y: i32, digit: &[&str]) {
    c.fill(x, y, 9, 9, GOLD);
    c.map(x + 3, y + 2, digit, |_| DARK);
}

pub fn draw(pixel: Pixel) -> Image {
    let mut c = Canvas::new(WIDE, HIGH);
    let (w, h) = (WIDE as i32, HIGH as i32);
    c.fill(0, 0, w, h, SKY);
    c.fill(0, TASKBAR, w, h - TASKBAR, BAR);
    c.fill(0, TASKBAR, w, 1, EDGE);

    // Network, sound and the time, as they stand in the corner of every PC.
    let signs = |_| SIGNS;
    c.map(66, 51, &[".#####.", "#.....#", "..###..", ".#...#.", "...#..."], signs);
    c.map(78, 50, &["..#..#.", ".##...#", "###.#.#", "###.#.#", ".##...#", "..#..#."], signs);
    c.map(96, 51, &["##......###.###", "..#..#..#.#...#", ".#......#.#..#.", "..#..#..#.#..#.", "##......###..#."], signs);

    // The "^", pressed. DotCrew has no such signs, but this one is a button of Windows and has to look like it.
    soft_box(&mut c, 14, TASKBAR + 1, 15, 16, HELD);
    c.map(19, 52, &["..#..", ".#.#.", "#...#"], |_| GOLD);

    // What was behind it: icons of other apps, and ours.
    soft_box(&mut c, 2, 6, 44, 34, FRAME);
    soft_box(&mut c, 3, 7, 42, 32, INSIDE);
    let others = |_| OTHERS;
    c.map(8, 12, &["####", "#..#", "#..#", "####"], others);
    c.map(21, 12, &[".##.", "####", "####", ".##."], others);
    c.map(34, 12, &["#..#", ".##.", ".##.", "#..#"], others);
    c.map(8, 27, &["#..#", ".##.", ".##.", "#..#"], others);
    icon(&mut c, pixel, HIDDEN, 1.0);

    // The way to its place.
    for (x, y) in [(33, 26), (36, 25), (39, 25), (42, 26), (45, 28), (47, 31), (49, 34), (50, 37), (50, 40)] {
        c.fill(x, y, 2, 2, GOLD);
    }
    for i in (0..17).step_by(2) {
        for (x, y) in [(PLACE.0 - 8 + i, 45), (PLACE.0 - 8 + i, 61), (PLACE.0 - 8, 45 + i), (PLACE.0 + 8, 45 + i)] {
            c.dot(x, y, GOLD, 1.0);
        }
    }
    icon(&mut c, pixel, PLACE, 0.55);
    c.map(27, 32, &HAND, |k| if k == b'K' { 0x1B1220 } else { 0xFFFBEF });

    step(&mut c, 3, 49, &ONE);
    step(&mut c, 54, 24, &TWO);
    c.img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pixel_fits_into_its_places() {
        for pixel in Pixel::ALL {
            let (w, h) = pixel.size();
            // The frame around the place next to the clock is 17 wide and high.
            assert!(w <= 15 && h <= 15, "{pixel:?} is {w} by {h}");
            // Above it are other icons, left of it is one more, below it the box ends.
            assert!(HIDDEN.0 - w / 2 > 12 && HIDDEN.1 - h / 2 > 16 && HIDDEN.1 - h / 2 + h < 39, "{pixel:?}");
        }
    }

    #[test]
    fn the_picture_is_full_and_shows_the_chosen_pixel() {
        let (moon, cat) = (draw(Pixel::Moon), draw(Pixel::Cat));
        assert_eq!((moon.w, moon.h, moon.rgba.len()), (WIDE, HIGH, WIDE * HIGH * 4));
        assert!(moon.rgba.chunks(4).all(|p| p[3] == 255));
        assert_ne!(moon.rgba, cat.rgba);
    }
}
