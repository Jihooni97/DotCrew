//! The line icons, painted from points so they share one stroke style.

use crate::theme::*;
use egui::{pos2, Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// Status marker in front of a session; the color tells the status.
    Dot,
    Sessions,
    Usage,
    Stats,
    Tools,
    Settings,
    Refresh,
    Pin,
    Open,
    ChevronDown,
    ChevronRight,
    CupEmpty,
    CupHot,
}

/// A line with round ends and joints.
fn poly(p: &Painter, pts: Vec<Pos2>, width: f32, color: Color32) {
    for q in &pts {
        p.circle_filled(*q, width / 2.0, color);
    }
    p.add(Shape::line(pts, Stroke::new(width, color)));
}

fn arc(c: Pos2, r: f32, from_deg: f32, to_deg: f32) -> Vec<Pos2> {
    let n = 28;
    (0..=n)
        .map(|i| {
            let a = (from_deg + (to_deg - from_deg) * i as f32 / n as f32).to_radians();
            pos2(c.x + a.cos() * r, c.y + a.sin() * r)
        })
        .collect()
}

/// Icons live on a 24 x 24 grid.
pub fn paint(p: &Painter, icon: Icon, rect: Rect, color: Color32) {
    let k = rect.width() / 24.0;
    let w = (1.8 * k).max(1.4);
    let at = |x: f32, y: f32| pos2(rect.left() + x * k, rect.top() + y * k);
    let line = |pts: &[(f32, f32)]| poly(p, pts.iter().map(|(x, y)| at(*x, *y)).collect(), w, color);
    match icon {
        Icon::Dot => {
            p.rect_filled(Rect::from_center_size(at(12.0, 12.0), Vec2::splat(11.0 * k)), 2.0 * k, color);
        }
        // The six lights of the menu bar.
        Icon::Sessions => {
            for i in 0..6 {
                let c = at(5.0 + (i % 3) as f32 * 7.0, 8.5 + (i / 3) as f32 * 7.0);
                p.rect_filled(Rect::from_center_size(c, Vec2::splat(5.0 * k)), 1.0 * k, color);
            }
        }
        Icon::Usage => {
            poly(p, arc(at(12.0, 15.0), 8.5 * k, 180.0, 360.0), w, color);
            line(&[(12.0, 15.0), (16.0, 10.0)]);
        }
        Icon::Stats => {
            line(&[(6.0, 19.0), (6.0, 13.0)]);
            line(&[(12.0, 19.0), (12.0, 5.0)]);
            line(&[(18.0, 19.0), (18.0, 9.0)]);
        }
        Icon::Tools => {
            line(&[(4.0, 9.0), (20.0, 9.0), (20.0, 19.0), (4.0, 19.0), (4.0, 9.0)]);
            line(&[(9.0, 9.0), (9.0, 5.5), (15.0, 5.5), (15.0, 9.0)]);
            line(&[(4.0, 13.5), (20.0, 13.5)]);
        }
        Icon::Settings => {
            line(&[(4.0, 8.0), (6.5, 8.0)]);
            line(&[(11.5, 8.0), (20.0, 8.0)]);
            p.circle_stroke(at(9.0, 8.0), 2.5 * k, Stroke::new(w, color));
            line(&[(4.0, 16.0), (12.5, 16.0)]);
            line(&[(17.5, 16.0), (20.0, 16.0)]);
            p.circle_stroke(at(15.0, 16.0), 2.5 * k, Stroke::new(w, color));
        }
        Icon::Refresh => {
            poly(p, arc(at(12.0, 12.0), 7.0 * k, -20.0, 280.0), w, color);
            line(&[(19.5, 5.0), (18.7, 9.8), (14.0, 9.0)]);
        }
        Icon::Pin => {
            line(&[(8.0, 4.0), (16.0, 4.0)]);
            line(&[(10.0, 4.0), (10.0, 10.0), (7.0, 14.0), (17.0, 14.0), (14.0, 10.0), (14.0, 4.0)]);
            line(&[(12.0, 14.0), (12.0, 20.0)]);
        }
        Icon::Open => {
            line(&[(7.0, 17.0), (17.0, 7.0)]);
            line(&[(9.0, 7.0), (17.0, 7.0), (17.0, 15.0)]);
        }
        Icon::ChevronDown => line(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)]),
        Icon::ChevronRight => line(&[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)]),
        Icon::CupEmpty | Icon::CupHot => {
            line(&[(4.0, 10.0), (4.0, 17.0), (6.0, 19.0), (13.0, 19.0), (15.0, 17.0), (15.0, 10.0), (4.0, 10.0)]);
            line(&[(15.0, 12.0), (19.0, 12.0), (19.0, 16.0), (15.0, 16.0)]);
            if icon == Icon::CupHot {
                line(&[(7.5, 3.5), (7.5, 6.5)]);
                line(&[(11.5, 3.5), (11.5, 6.5)]);
            }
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
