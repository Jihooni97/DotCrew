//! The icons, made of pixels like everything else here.

use crate::theme::*;
use egui::{Color32, CornerRadius, Painter, Rect, Response, Sense, Ui, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Sessions,
    Usage,
    Stats,
    Tools,
    Settings,
    Refresh,
    Pin,
    Open,
    /// Show more, show less.
    More,
    Less,
    CupEmpty,
    CupHot,
}

/// Eight cells wide.
fn cells(icon: Icon) -> &'static [&'static str] {
    match icon {
        // The six lights of the menu bar.
        Icon::Sessions => &["##.##.##", "##.##.##", "........", "##.##.##", "##.##.##"],
        Icon::Usage => &["..####..", ".#....#.", "#....#.#", "#...#..#", "#......#"],
        Icon::Stats => &["......#.", "..#...#.", "..#.#.#.", "#.#.#.#.", "#.#.#.#."],
        Icon::Tools => &["..####..", "..#..#..", "########", "#......#", "###..###", "########"],
        Icon::Settings => &[".##.....", "########", ".##.....", ".....##.", "########", ".....##."],
        Icon::Refresh => &["..####.#", ".#....##", "#....###", "#.......", "#......#", ".#....#.", "..####.."],
        Icon::Pin => &["..####..", "...##...", "...##...", ".######.", "...##...", "...##...", "...##..."],
        Icon::Open => &["...#####", "......##", ".....#.#", "....#..#", "...#...#", "..#.....", ".#......"],
        Icon::More => &["...##...", "...##...", ".######.", ".######.", "...##...", "...##..."],
        Icon::Less => &[".######.", ".######."],
        Icon::CupEmpty => &["######..", "#....###", "#....#.#", "#....###", "#....#..", ".####..."],
        Icon::CupHot => &["..#..#..", ".#..#...", "........", "######..", "########", "######.#", "########", "######..", ".####..."],
    }
}

/// In the middle of `rect`, with whole screen pixels.
pub fn paint(p: &Painter, icon: Icon, rect: Rect, color: Color32) {
    let rows = cells(icon);
    let scale = p.ctx().pixels_per_point();
    let cell = (rect.width() / 8.0 * scale).floor().max(1.0) / scale;
    let from = ((rect.center() - Vec2::new(8.0, rows.len() as f32) * cell / 2.0) * scale).round() / scale;
    for (y, row) in rows.iter().enumerate() {
        for (x, _) in row.bytes().enumerate().filter(|(_, k)| *k == b'#') {
            p.rect_filled(Rect::from_min_size(from + Vec2::new(x as f32, y as f32) * cell, Vec2::splat(cell)), 0, color);
        }
    }
}

/// A square icon button with a quiet hover and an optional "on" background.
pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, color: Color32, on: bool, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size + 10.0), Sense::click());
    if on {
        ui.painter().rect_filled(rect, CornerRadius::same(7), SELECTED);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(7), CARD_HI);
    }
    paint(ui.painter(), icon, Rect::from_center_size(rect.center(), Vec2::splat(size)), color);
    resp.on_hover_text(tip)
}
