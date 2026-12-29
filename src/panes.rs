//! How the things beside a chat share their room: panes next to and above each other, each with tabs of its own.
//! Only the arrangement. What a tab holds is known in `side.rs`.

use egui::{Rect, Vec2};
use serde::{Deserialize, Serialize};

/// The least that a pane needs.
pub const LEAST: Vec2 = Vec2::new(200.0, 150.0);
const SHARE: f32 = 0.5;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Panes<T> {
    One { tabs: Vec<T>, on: Option<T> },
    /// `down`: the second is below the first, and to its right otherwise.
    Two { down: bool, share: f32, both: Box<[Panes<T>; 2]> },
}

/// Where a tab goes, seen from another pane.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Drop {
    /// Among its tabs, at this place of those that are not moved.
    Among(usize),
    Left,
    Right,
    Above,
    Below,
}

/// One pane where it is drawn.
#[derive(Clone, PartialEq, Debug)]
pub struct Spot<T> {
    pub tabs: Vec<T>,
    pub on: Option<T>,
    pub rect: Rect,
}

/// The line between two parts, by its number, with the room that both share.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Line {
    pub number: usize,
    pub down: bool,
    pub at: f32,
    pub whole: Rect,
}

impl<T> Default for Panes<T> {
    fn default() -> Self {
        Panes::One { tabs: Vec::new(), on: None }
    }
}

impl<T: Copy + PartialEq> Panes<T> {
    pub fn single(tabs: Vec<T>, on: T) -> Self {
        Panes::One { on: tabs.contains(&on).then_some(on).or(tabs.first().copied()), tabs }
    }

    pub fn two(down: bool, share: f32, first: Self, second: Self) -> Self {
        Panes::Two { down, share, both: Box::new([first, second]) }
    }

    pub fn is_divided(&self) -> bool {
        matches!(self, Panes::Two { .. })
    }

    pub fn all(&self) -> Vec<T> {
        match self {
            Panes::One { tabs, .. } => tabs.clone(),
            Panes::Two { both, .. } => both.iter().flat_map(Self::all).collect(),
        }
    }

    /// The tabs that are on top in their panes.
    pub fn seen(&self) -> Vec<T> {
        match self {
            Panes::One { on, .. } => on.iter().copied().collect(),
            Panes::Two { both, .. } => both.iter().flat_map(Self::seen).collect(),
        }
    }

    fn pane_of(&mut self, tab: T) -> Option<&mut Self> {
        match self {
            Panes::One { tabs, .. } => tabs.contains(&tab).then_some(self),
            Panes::Two { both, .. } => both.iter_mut().find_map(|p| p.pane_of(tab)),
        }
    }

    fn first(&mut self) -> &mut Self {
        match self {
            Panes::One { .. } => self,
            Panes::Two { both, .. } => both[0].first(),
        }
    }

    pub fn turn_to(&mut self, tab: T) {
        if let Some(Panes::One { on, .. }) = self.pane_of(tab) {
            *on = Some(tab);
        }
    }

    /// A new tab at the end of the pane with this other one.
    pub fn add(&mut self, tab: T, near: Option<T>) {
        let has_it = near.is_some_and(|n| self.pane_of(n).is_some());
        let pane = if has_it { near.and_then(|n| self.pane_of(n)) } else { Some(self.first()) };
        if let Some(Panes::One { tabs, on }) = pane {
            tabs.push(tab);
            *on = Some(tab);
        }
    }

    /// Gives back what is seen in its place now. A pane without tabs leaves its room to the one next to it.
    pub fn remove(&mut self, tab: T) -> Option<T> {
        match self {
            Panes::One { tabs, on } => {
                let i = tabs.iter().position(|t| *t == tab)?;
                tabs.remove(i);
                if *on == Some(tab) {
                    *on = tabs.get(i).or(tabs.last()).copied();
                }
                *on
            }
            Panes::Two { both, .. } => {
                let i = both.iter_mut().position(|p| p.pane_of(tab).is_some())?;
                let next = both[i].remove(tab);
                if both[i].all().is_empty() {
                    *self = std::mem::take(&mut both[1 - i]);
                }
                next
            }
        }
    }

    /// Moves a tab to the pane with this other one, or beside it. `None` if that changes nothing.
    pub fn moved(&self, tab: T, pane: T, to: Drop) -> Option<Self> {
        let mut next = self.clone();
        // The pane is known by a tab that stays there.
        let stays = match next.pane_of(pane)? {
            Panes::One { tabs, .. } => tabs.iter().copied().find(|t| *t != tab)?,
            Panes::Two { .. } => return None,
        };
        next.pane_of(tab)?;
        next.remove(tab);
        let place = next.pane_of(stays)?;
        if let Drop::Among(i) = to {
            if let Panes::One { tabs, on } = place {
                tabs.insert(i.min(tabs.len()), tab);
                *on = Some(tab);
            }
        } else {
            let (old, new) = (std::mem::take(place), Self::single(vec![tab], tab));
            let down = matches!(to, Drop::Above | Drop::Below);
            *place = match to {
                Drop::Left | Drop::Above => Self::two(down, SHARE, new, old),
                _ => Self::two(down, SHARE, old, new),
            };
        }
        (next != *self).then_some(next)
    }

    pub fn least(&self) -> Vec2 {
        match self {
            Panes::One { .. } => LEAST,
            Panes::Two { down, both, .. } => {
                let (a, b) = (both[0].least(), both[1].least());
                if *down { Vec2::new(a.x.max(b.x), a.y + b.y) } else { Vec2::new(a.x + b.x, a.y.max(b.y)) }
            }
        }
    }

    pub fn fits(&self, room: Vec2) -> bool {
        let least = self.least();
        !self.is_divided() || least.x <= room.x && least.y <= room.y
    }

    pub fn spread(&self, whole: Rect) -> (Vec<Spot<T>>, Vec<Line>) {
        let (mut spots, mut lines) = (Vec::new(), Vec::new());
        self.lay(whole, &mut spots, &mut lines);
        (spots, lines)
    }

    fn lay(&self, whole: Rect, spots: &mut Vec<Spot<T>>, lines: &mut Vec<Line>) {
        match self {
            Panes::One { tabs, on } => spots.push(Spot { tabs: tabs.clone(), on: *on, rect: whole }),
            Panes::Two { down, share, both } => {
                let (a, b) = (both[0].least(), both[1].least());
                let at = |from: f32, to: f32, a: f32, b: f32| (from + (to - from) * share).min(to - b).max(from + a).round();
                let (at, first, second) = if *down {
                    let y = at(whole.top(), whole.bottom(), a.y, b.y);
                    (y, whole.with_max_y(y), whole.with_min_y(y))
                } else {
                    let x = at(whole.left(), whole.right(), a.x, b.x);
                    (x, whole.with_max_x(x), whole.with_min_x(x))
                };
                lines.push(Line { number: lines.len(), down: *down, at, whole });
                both[0].lay(first, spots, lines);
                both[1].lay(second, spots, lines);
            }
        }
    }

    /// Pulls the line with this number, or puts it back into the middle.
    pub fn pull(&mut self, number: usize, to: Option<f32>) {
        self.pull_nth(&mut { number }, to);
    }

    fn pull_nth(&mut self, left: &mut usize, to: Option<f32>) -> bool {
        let Panes::Two { share, both, .. } = self else { return false };
        if *left == 0 {
            *share = to.unwrap_or(SHARE).clamp(0.0, 1.0);
            return true;
        }
        *left -= 1;
        both.iter_mut().any(|p| p.pull_nth(left, to))
    }
}

impl Line {
    /// The share of the first part when the line is pulled here.
    pub fn share(&self, to: egui::Pos2) -> f32 {
        if self.down { (to.y - self.whole.top()) / self.whole.height() } else { (to.x - self.whole.left()) / self.whole.width() }
    }
}

/// Where a tab goes that is let go at this point of a pane, below its tabs. The middle takes it in, the edges divide it.
pub fn drop_at(rect: Rect, at: egui::Pos2) -> Drop {
    let (x, y) = ((at.x - rect.left()) / rect.width(), (at.y - rect.top()) / rect.height());
    let edges = [(x, Drop::Left), (1.0 - x, Drop::Right), (y, Drop::Above), (1.0 - y, Drop::Below)];
    let near = edges.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).filter(|e| e.0 < 0.3);
    near.map_or(Drop::Among(usize::MAX), |e| e.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn whole() -> Rect {
        Rect::from_min_max(pos2(100.0, 50.0), pos2(700.0, 750.0))
    }

    #[test]
    fn a_tab_goes_where_it_is_let_go() {
        let one = Panes::single(vec!['a', 'b', 'w'], 'w');
        // Below the others, then to the right of that, then back among the first ones.
        let two = one.moved('a', 'w', Drop::Below).unwrap();
        assert_eq!((two.all(), two.seen()), (vec!['b', 'w', 'a'], vec!['w', 'a']));
        let three = two.moved('b', 'a', Drop::Right).unwrap();
        assert_eq!((three.all(), three.seen()), (vec!['w', 'a', 'b'], vec!['w', 'a', 'b']));
        let back = three.moved('a', 'w', Drop::Among(0)).unwrap();
        assert_eq!((back.all(), back.seen()), (vec!['a', 'w', 'b'], vec!['a', 'b']));
        assert_eq!(back.moved('b', 'a', Drop::Among(usize::MAX)).unwrap(), Panes::single(vec!['a', 'w', 'b'], 'b'));
        // What changes nothing: a pane beside itself, and the same place.
        assert_eq!(back.moved('b', 'b', Drop::Left), None);
        assert_eq!(one.moved('w', 'w', Drop::Among(2)), None);
        assert_eq!(one.moved('a', 'a', Drop::Among(1)).unwrap().all(), ['b', 'a', 'w']);
        assert_eq!(one.moved('x', 'a', Drop::Left), None);
    }

    #[test]
    fn a_pane_without_tabs_goes_away() {
        let mut p = Panes::single(vec![1, 2, 3], 2);
        assert_eq!(p.remove(2), Some(3));
        assert_eq!(p.remove(3), Some(1));
        p = p.moved(1, 1, Drop::Left).unwrap_or(p);
        p.add(4, Some(1));
        p = p.moved(4, 1, Drop::Above).unwrap();
        assert_eq!(p.all(), [4, 1]);
        p.add(5, Some(1));
        assert_eq!((p.seen(), p.remove(4)), (vec![4, 5], None));
        assert_eq!(p, Panes::single(vec![1, 5], 5));
        p.remove(1);
        assert_eq!((p.remove(5), p.clone()), (None, Panes::default()));
        p.add(6, Some(1));
        assert_eq!(p.seen(), [6]);
    }

    #[test]
    fn every_pane_keeps_the_least_it_needs() {
        let p = Panes::single(vec!['a', 'b', 'c'], 'a').moved('b', 'a', Drop::Below).unwrap().moved('c', 'b', Drop::Right).unwrap();
        assert_eq!(p.least(), Vec2::new(400.0, 300.0));
        assert!(p.fits(Vec2::new(400.0, 300.0)) && !p.fits(Vec2::new(399.0, 900.0)) && !p.fits(Vec2::new(900.0, 299.0)));
        for (line, to) in [(0, 0.0), (0, 1.0), (1, 0.0), (1, 5.0), (1, 0.5)] {
            let mut p = p.clone();
            p.pull(line, Some(to));
            let (spots, lines) = p.spread(whole());
            assert_eq!((spots.len(), lines.len(), lines[1].down), (3, 2, false));
            assert!(spots.iter().all(|s| s.rect.width() >= LEAST.x && s.rect.height() >= LEAST.y && whole().contains_rect(s.rect)), "{line} {to}");
            let area: f32 = spots.iter().map(|s| s.rect.area()).sum();
            assert_eq!(area, whole().area(), "nothing is left over");
        }
        let mut pulled = p.clone();
        pulled.pull(1, Some(0.4));
        let (_, lines) = pulled.spread(whole());
        assert_eq!((lines[1].at, lines[1].share(pos2(340.0, 0.0))), (340.0, 0.4));
        pulled.pull(1, None);
        assert_eq!(pulled, p);
    }

    #[test]
    fn the_edges_divide_and_the_middle_takes_in() {
        let at = |x, y| drop_at(whole(), pos2(x, y));
        assert_eq!((at(110.0, 400.0), at(690.0, 400.0), at(400.0, 60.0), at(400.0, 740.0)), (Drop::Left, Drop::Right, Drop::Above, Drop::Below));
        assert_eq!(at(400.0, 400.0), Drop::Among(usize::MAX));
    }
}
