//! Finds what was said in the sessions, and marks it where it is shown.

use crate::past::Past;
use crate::talk::Said;
use crate::theme::*;
use egui::text::{ByteIndex, LayoutJob};
use std::collections::HashMap;
use std::ops::Range;

/// One letter fits nearly everything.
const LEAST: usize = 2;
/// So much is shown before the first word that fits, and in all.
const BEFORE: usize = 24;
const LONG: usize = 240;

/// The words that are looked for, in small letters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wanted(Vec<String>);

/// A place where something was said that fits.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// The same as the `id` of the piece in the talk.
    pub id: u64,
    pub when: Option<chrono::DateTime<chrono::Local>>,
    pub mine: bool,
    /// One line around the first word that fits.
    pub line: String,
    /// How far down in the text that word is, from 0 to 1.
    pub down: f32,
}

/// One small letter for each letter, so that both can be counted alike.
fn small(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Small letters, and where each of their bytes comes from.
fn lower(text: &str) -> (String, Vec<usize>) {
    let (mut out, mut from) = (String::with_capacity(text.len()), Vec::with_capacity(text.len() + 1));
    for (at, c) in text.char_indices() {
        out.push(small(c));
        from.resize(out.len(), at);
    }
    from.push(text.len());
    (out, from)
}

impl Wanted {
    pub fn new(typed: &str) -> Wanted {
        Wanted(typed.split_whitespace().map(|w| w.chars().map(small).collect()).collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Long enough to look for in everything that was said.
    pub fn is_enough(&self) -> bool {
        self.0.iter().any(|w| w.chars().count() >= LEAST)
    }

    /// Where the words are in a text, in order and without overlaps.
    pub fn places(&self, text: &str) -> Vec<Range<usize>> {
        let (low, from) = lower(text);
        let mut all: Vec<_> = self.0.iter().flat_map(|w| low.match_indices(w.as_str()).map(|(at, w)| from[at]..from[at + w.len()])).collect();
        all.sort_by_key(|r| (r.start, r.end));
        let mut out: Vec<Range<usize>> = vec![];
        for r in all {
            match out.last_mut() {
                Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
                _ => out.push(r),
            }
        }
        out
    }

    /// Every word is in this text, or in what the session is about. At least one is in the text.
    fn hit(&self, said: &Said, about: &str) -> Option<Hit> {
        let low = lower(&said.text).0;
        let there = |w: &&String| low.contains(w.as_str());
        // The rarest thing first: most texts have none of them.
        if !self.0.iter().any(|w| there(&w) && w.chars().count() >= LEAST) || !self.0.iter().all(|w| there(&w) || about.contains(w.as_str())) {
            return None;
        }
        let first = self.places(&said.text).first()?.start;
        let back = said.text[..first].char_indices().rev().nth(BEFORE - 1).map_or(0, |(at, _)| at);
        // Better at the start of a word.
        let from = if back == 0 { 0 } else { said.text[back..first].find(char::is_whitespace).map_or(back, |n| back + n) };
        // One line has no use for signs that make letters bold.
        let words = said.text[from..].chars().filter(|c| !matches!(c, '*' | '`')).take(LONG).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
        let line = format!("{}{words}", if from > 0 { "…" } else { "" });
        Some(Hit { id: said.id, when: said.when, mine: said.mine, line, down: first as f32 / said.text.len().max(1) as f32 })
    }

    /// The newest first.
    fn hits(&self, said: &[Said], about: &str) -> Vec<Hit> {
        said.iter().rev().filter_map(|s| self.hit(s, about)).collect()
    }
}

/// What was found for the words that were typed last. It is only looked for again when they change.
#[derive(Default)]
pub struct Hits {
    wanted: Wanted,
    by_session: HashMap<String, Vec<Hit>>,
}

impl Hits {
    pub fn want(&mut self, typed: &str) {
        let wanted = Wanted::new(typed);
        if wanted != self.wanted {
            *self = Hits { wanted, ..Default::default() };
        }
    }

    /// `None` as long as the session was not read.
    pub fn of(&mut self, p: &Past, said: Option<&[Said]>) -> Option<&[Hit]> {
        if !self.wanted.is_enough() {
            return Some(&[]);
        }
        if !self.by_session.contains_key(&p.key) {
            self.by_session.insert(p.key.clone(), self.wanted.hits(said?, &p.words));
        }
        self.by_session.get(&p.key).map(Vec::as_slice)
    }
}

fn mark_id() -> egui::Id {
    egui::Id::unique("words that were looked for")
}

/// Everything that is drawn until `None` has these words marked.
pub fn mark(ui: &egui::Ui, wanted: Option<&Wanted>) {
    ui.data_mut(|d| match wanted {
        Some(w) => {
            d.insert_temp(mark_id(), w.clone());
        }
        None => d.remove::<Wanted>(mark_id()),
    });
}

/// Marks the words in what is about to be drawn, if there are any to mark.
pub fn marked(ui: &egui::Ui, job: LayoutJob) -> LayoutJob {
    match ui.data(|d| d.get_temp::<Wanted>(mark_id())) {
        Some(w) => light_up(job, &w),
        None => job,
    }
}

/// Cuts the parts of a job where the words begin and end. The letters stay as they are.
pub fn light_up(mut job: LayoutJob, wanted: &Wanted) -> LayoutJob {
    let places = wanted.places(&job.text);
    if places.is_empty() {
        return job;
    }
    for part in std::mem::take(&mut job.sections) {
        let (start, end) = (usize::from(part.byte_range.start), usize::from(part.byte_range.end));
        let mut at = start;
        let mut space = part.leading_space;
        let mut cut = |to: usize, lit: bool| {
            if to > at {
                let mut new = part.clone();
                (new.byte_range, new.leading_space) = (ByteIndex(at)..ByteIndex(to), std::mem::take(&mut space));
                if lit {
                    (new.format.color, new.format.background) = (hues().on_bright, hues().accent);
                }
                job.sections.push(new);
                at = to;
            }
        };
        for p in places.iter().filter(|p| p.start < end && p.end > start) {
            cut(p.start.clamp(start, end), false);
            cut(p.end.min(end), true);
        }
        cut(end, false);
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Color32, FontId, TextFormat};

    fn said(id: u64, text: &str) -> Said {
        Said { id, when: None, mine: false, text: text.into() }
    }

    #[test]
    fn words_are_found_however_they_are_written() {
        let w = Wanted::new(" Refund  환불 ");
        let text = "İ REFUND와 환불, refund";
        assert_eq!(w.places(text).iter().map(|r| &text[r.clone()]).collect::<Vec<_>>(), ["REFUND", "환불", "refund"]);
        assert_eq!(Wanted::new("aba bab").places("xababx"), [1..5], "overlaps are one");
        assert!(Wanted::new("").places("abc").is_empty() && Wanted::new("환").places("a").is_empty());
        assert!(Wanted::new("a 환불").is_enough() && !Wanted::new("a b").is_enough() && !Wanted::new("").is_enough());
    }

    #[test]
    fn a_hit_shows_the_words_around_it() {
        let long = format!("{}\n\n여기서 환불을\n막아요. {}", "앞의 말 ".repeat(40), "뒤의 말 ".repeat(200));
        let hit = Wanted::new("환불").hit(&said(7, &long), "").unwrap();
        assert!(hit.line.starts_with('…') && hit.line.contains("여기서 환불을 막아요.") && hit.line.chars().count() <= LONG + 1, "{}", hit.line);
        assert!(hit.line.find("환불").unwrap() < 90 && hit.id == 7 && (0.1..0.3).contains(&hit.down), "{hit:?}");
        let of = |typed: &str, about: &str| Wanted::new(typed).hit(&said(1, "The refund works"), about).map(|h| h.line);
        assert_eq!(Wanted::new("refund").hit(&said(1, "**The `refund` works**"), "").unwrap().line, "The refund works");
        assert_eq!(of("refund", ""), Some("The refund works".into()));
        assert_eq!((of("refund shop", ""), of("refund shop", "shop").is_some(), of("shop", "shop")), (None, true, None));
        assert_eq!(of("e", ""), None, "one letter fits nearly everything");
    }

    #[test]
    fn the_newest_place_comes_first() {
        let all = [said(1, "refund one"), said(2, "other"), said(3, "refund two")];
        assert_eq!(Wanted::new("refund").hits(&all, "").iter().map(|h| h.id).collect::<Vec<_>>(), [3, 1]);
    }

    #[test]
    fn marking_changes_no_letter() {
        let mut job = LayoutJob::default();
        let format = |color| TextFormat { font_id: FontId::proportional(13.0), color, ..Default::default() };
        job.append("Give a ref", 3.0, format(Color32::RED));
        job.append("und 환불", 0.0, format(Color32::GREEN));
        let new = light_up(job.clone(), &Wanted::new("refund give"));
        assert_eq!(new.text, job.text);
        let parts: Vec<_> = new.sections.iter().map(|s| (&new.text[usize::from(s.byte_range.start)..usize::from(s.byte_range.end)], s.format.color == hues().on_bright)).collect();
        assert_eq!(parts, [("Give", true), (" a ", false), ("ref", true), ("und", true), (" 환불", false)]);
        assert_eq!(new.sections.iter().map(|s| s.leading_space).collect::<Vec<_>>(), [3.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(light_up(job.clone(), &Wanted::new("none")), job);
    }
}
