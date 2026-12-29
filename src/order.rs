//! Hands the clicks and moves of the mouse over in the order in which they came.
//!
//! On a slow computer several of them come between two pictures. egui then looks for what lies below the mouse only at
//! its last place: a tab that was pulled quickly stays where it is, and something else gets the click. So whatever comes
//! after a button was pressed or let go, and the mouse has gone somewhere else, waits for the next picture.

use egui::{Event, Pos2};

/// Closer than this it is still the same place, as for egui.
const SAME: f32 = 6.0;

#[derive(Default)]
pub struct Order {
    later: Vec<Event>,
}

impl Order {
    /// Leaves in `events` what belongs into this picture. `true` if there is more, and one more picture is needed.
    pub fn sort(&mut self, events: &mut Vec<Event>) -> bool {
        if !self.later.is_empty() {
            self.later.append(events);
            std::mem::swap(&mut self.later, events);
        }
        let mut button: Option<Pos2> = None;
        let cut = events.iter().position(|e| match e {
            Event::PointerButton { pos, .. } => {
                button = Some(*pos);
                false
            }
            Event::PointerMoved(to) => button.is_some_and(|from| from.distance(*to) > SAME),
            Event::PointerGone => button.is_some(),
            _ => false,
        });
        if let Some(cut) = cut {
            self.later = events.split_off(cut);
        }
        !self.later.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Key, PointerButton, Rect, Sense, Vec2};

    fn button(x: f32, pressed: bool) -> Event {
        Event::PointerButton { pos: Pos2::new(x, 10.0), button: PointerButton::Primary, pressed, modifiers: Default::default() }
    }

    fn to(x: f32) -> Event {
        Event::PointerMoved(Pos2::new(x, 10.0))
    }

    fn all(mut events: Vec<Event>) -> Vec<Vec<Event>> {
        let (mut order, mut pictures) = (Order::default(), vec![]);
        loop {
            let more = order.sort(&mut events);
            pictures.push(std::mem::take(&mut events));
            if !more {
                return pictures;
            }
        }
    }

    #[test]
    fn a_move_waits_after_a_press() {
        let key = Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        // Nothing to wait for: moves alone, a double click, and a hand that is not quite still.
        for events in [vec![], vec![to(1.0), to(90.0), key.clone()], vec![to(5.0), button(5.0, true), button(5.0, false), to(6.0), button(6.0, true), button(6.0, false)]] {
            assert_eq!(all(events.clone()), [events]);
        }
        let pulled = vec![to(5.0), button(5.0, true), to(7.0), to(50.0), to(90.0), button(90.0, false), to(200.0), key.clone()];
        assert_eq!(all(pulled), [vec![to(5.0), button(5.0, true), to(7.0)], vec![to(50.0), to(90.0), button(90.0, false)], vec![to(200.0), key]]);
        assert_eq!(all(vec![button(5.0, true), Event::PointerGone]).len(), 2);
    }

    #[test]
    fn what_comes_meanwhile_stays_behind_it() {
        let mut order = Order::default();
        let mut events = vec![button(5.0, true), to(50.0)];
        assert!(order.sort(&mut events));
        events = vec![to(60.0), button(60.0, false), to(99.0)];
        assert!(order.sort(&mut events));
        assert_eq!(events, [to(50.0), to(60.0), button(60.0, false)]);
        events.clear();
        assert!(!order.sort(&mut events));
        assert_eq!(events, [to(99.0)]);
    }

    /// The same as in the window: a small thing that can be pulled, on a computer that needs very long for a picture.
    #[test]
    fn a_quick_pull_begins_where_it_was_pressed() {
        let pulls = |sorted: bool| {
            let (ctx, mut order, mut pulled) = (egui::Context::default(), Order::default(), false);
            let mut time = 0.0;
            let mut later = vec![vec![to(20.0)], vec![to(20.0)], vec![button(20.0, true), to(60.0), to(120.0)], vec![to(200.0)], vec![button(200.0, false)]].into_iter();
            let mut more = false;
            loop {
                let next = later.next();
                if next.is_none() && !more {
                    return pulled;
                }
                let mut events = next.unwrap_or_default();
                more = sorted && order.sort(&mut events);
                time += 0.3;
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0))), time: Some(time), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    let thing = ui.interact(Rect::from_min_size(Pos2::ZERO, Vec2::splat(40.0)), egui::Id::unique("thing"), Sense::click_and_drag());
                    pulled |= thing.drag_started();
                });
                out.textures_delta.clear();
            }
        };
        assert!(pulls(true));
        assert!(!pulls(false), "egui does this by itself now, and all of this can go");
    }
}
