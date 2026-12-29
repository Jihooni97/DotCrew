//! What a session is to do next, one thing after the other.
//!
//! The next one goes out only when the one before has ended well. An error, a stop by the person or a limit that is
//! nearly used up halts the line, and only a click lets it go on. For a limit the person can choose beforehand that
//! the line goes on by itself once it is free again. Nothing here answers a question of an agent.

use crate::limits::{Limits, Window};
use crate::send::{Outbox, Why};
use crate::turn::Status;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// From this share of a limit on, in percent, the person decides whether to go on.
pub const LIMIT: f64 = 90.0;
/// The end of a window differs by some seconds from report to report.
const SLACK: i64 = 120;
/// Seconds after its end. Claude's clock and this one need not agree.
const REST: i64 = 60;
/// More than that is no list that anybody looks through.
pub const MOST: usize = 50;

/// Why nothing goes out.
#[derive(Clone, Debug, PartialEq)]
pub enum Halt {
    /// The person wanted a pause.
    Paused,
    /// DotCrew was closed in the meantime.
    Restarted,
    /// The person has stopped the agent.
    Stopped,
    Failed,
    Closed,
    /// As the limit was at that moment.
    Limit(Window),
    /// The session did not take the words.
    Returned(Why),
}

impl Halt {
    /// The person has done this, or it is nothing that has gone wrong.
    pub fn is_calm(&self) -> bool {
        matches!(self, Halt::Paused | Halt::Restarted | Halt::Stopped)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Line {
    pub items: Vec<String>,
    pub halt: Option<Halt>,
    /// Once a limit is free again, this goes on without a click.
    pub goes_on: bool,
    /// The person has clicked "Go on": the first one goes out as soon as the session is free, however the last turn ended.
    go: bool,
    /// The limits that the person has gone beyond with a click.
    known: Vec<Window>,
}

/// Whether the limit that has halted a line is free again.
fn is_free(w: &Window, limits: Option<&Limits>, time: i64) -> bool {
    // It can also start anew before its time.
    let much_less = |l: &Limits| l.windows.iter().any(|n| n.minutes == w.minutes && n.used + 30.0 <= LIMIT);
    time >= w.resets_at + REST || limits.is_some_and(much_less)
}

/// How things are with a session.
pub struct Now<'a> {
    pub status: Option<Status>,
    /// When the last turn began, if it ended well. Milliseconds.
    pub finished: Option<i64>,
    /// The person stopped the last turn.
    pub stopped: bool,
    pub is_here: bool,
    /// Something is on its way.
    pub waits: bool,
    /// When something was sent last. Milliseconds.
    pub sent_at: Option<i64>,
    pub limits: Option<&'a Limits>,
    /// Seconds.
    pub time: i64,
}

#[derive(Debug, PartialEq)]
enum Next {
    Wait,
    Send,
    Halt(Halt),
}

impl Line {
    /// A limit has halted this, and it goes on by itself.
    pub fn waits(&self) -> bool {
        self.goes_on && matches!(self.halt, Some(Halt::Limit(_)))
    }

    fn next(&self, now: &Now) -> Next {
        if self.items.is_empty() || self.halt.is_some() || now.waits {
            return Next::Wait;
        }
        if !now.is_here {
            return Next::Halt(Halt::Closed);
        }
        match now.status {
            None | Some(Status::Working | Status::YourTurn) => return Next::Wait,
            _ if self.go => {}
            Some(Status::Failed) => return Next::Halt(Halt::Failed),
            _ if now.stopped => return Next::Halt(Halt::Stopped),
            // What was sent last has to be over, and not only the turn before it.
            _ if now.finished.is_none_or(|began| now.sent_at.is_some_and(|sent| began < sent)) => return Next::Wait,
            _ => {}
        }
        let is_known = |w: &Window| self.known.iter().any(|k| k.minutes == w.minutes && (k.resets_at - w.resets_at).abs() <= SLACK);
        let full = now.limits.into_iter().flat_map(|l| &l.windows).filter(|w| w.left(now.time).is_some() && w.used >= LIMIT && !is_known(w));
        // The one that takes longest, as the line cannot go on before.
        full.max_by_key(|w| w.resets_at).map_or(Next::Send, |w| Next::Halt(Halt::Limit(*w)))
    }
}

/// The lines of all sessions, by the path of the transcript.
#[derive(Default)]
pub struct Lines {
    all: HashMap<String, Line>,
}

impl Lines {
    /// From an earlier run. Nothing goes out before the person says so.
    pub fn load(saved: &BTreeMap<String, Vec<String>>, going_on: &BTreeSet<String>) -> Lines {
        let is_there = |key: &str| std::path::Path::new(key).exists();
        let line = |key: &String, items: &Vec<String>| Line { items: items.clone(), halt: Some(Halt::Restarted), goes_on: going_on.contains(key), ..Default::default() };
        Lines { all: saved.iter().filter(|(key, items)| !items.is_empty() && is_there(key)).map(|(key, items)| (key.clone(), line(key, items))).collect() }
    }

    /// The lines that go on by themselves once a limit is free, to keep them.
    pub fn going_on(&self, saved: &BTreeMap<String, Vec<String>>) -> BTreeSet<String> {
        self.all.iter().filter(|(key, l)| l.goes_on && saved.contains_key(*key)).map(|(key, _)| key.clone()).collect()
    }

    /// With what is on its way and may not have arrived.
    pub fn saved(&self, outbox: &Outbox) -> BTreeMap<String, Vec<String>> {
        let mut all: BTreeMap<String, Vec<String>> = self.all.iter().filter(|(_, l)| !l.items.is_empty()).map(|(key, l)| (key.clone(), l.items.clone())).collect();
        for (key, text) in outbox.not_taken() {
            all.entry(key.into()).or_default().insert(0, text.into());
        }
        // The next run does not know what the signs stand for.
        for (key, items) in &mut all {
            items.iter_mut().for_each(|text| *text = outbox.pastes.unfold(key, text));
        }
        all
    }

    pub fn get(&self, key: &str) -> Option<&Line> {
        self.all.get(key).filter(|l| !l.items.is_empty())
    }

    /// Something stands in this line and will go out.
    pub fn runs(&self, key: &str) -> bool {
        self.get(key).is_some_and(|l| l.halt.is_none())
    }

    /// Something stands in this line and goes out once a limit is free.
    pub fn waits(&self, key: &str) -> bool {
        self.get(key).is_some_and(Line::waits)
    }

    pub fn set_goes_on(&mut self, key: &str, on: bool) {
        if let Some(line) = self.all.get_mut(key) {
            line.goes_on = on;
        }
    }

    /// Lets the lines go on whose limit is free again. What else could be in the way is looked at with the next step.
    pub fn free<'a>(&mut self, limits: impl Fn(&str) -> Option<&'a Limits>, time: i64) {
        for (key, line) in self.all.iter_mut().filter(|(_, l)| l.waits()) {
            if matches!(&line.halt, Some(Halt::Limit(w)) if is_free(w, limits(key), time)) {
                line.halt = None;
            }
        }
    }

    pub fn is_full(&self, key: &str) -> bool {
        self.get(key).is_some_and(|l| l.items.len() >= MOST)
    }

    pub fn add(&mut self, key: &str, text: &str) {
        let line = self.all.entry(key.into()).or_default();
        if line.items.is_empty() {
            // The choice stays: the last one may only have been taken out to change it.
            *line = Line { goes_on: line.goes_on, ..Default::default() };
        }
        line.items.push(text.trim().into());
    }

    /// Takes one out.
    pub fn take(&mut self, key: &str, i: usize) -> Option<String> {
        let line = self.all.get_mut(key).filter(|l| i < l.items.len())?;
        Some(line.items.remove(i))
    }

    pub fn swap(&mut self, key: &str, a: usize, b: usize) {
        if let Some(line) = self.all.get_mut(key).filter(|l| a.max(b) < l.items.len()) {
            line.items.swap(a, b);
        }
    }

    pub fn clear(&mut self, key: &str) {
        self.all.remove(key);
    }

    pub fn halt(&mut self, key: &str, why: Halt) {
        if let Some(line) = self.all.get_mut(key) {
            (line.halt, line.go) = (Some(why), false);
        }
    }

    pub fn go_on(&mut self, key: &str) {
        if let Some(line) = self.all.get_mut(key) {
            if let Some(Halt::Limit(w)) = line.halt.take() {
                line.known.push(w);
            }
            line.go = true;
        }
    }

    /// The session did not take this. It is the first again.
    pub fn back(&mut self, key: &str, text: String, why: Halt) {
        self.all.entry(key.into()).or_default().items.insert(0, text);
        self.halt(key, why);
    }

    /// Nothing of these moves any more.
    pub fn halt_all(&mut self, which: impl Fn(&str) -> bool) {
        self.moving().iter().filter(|key| which(key)).for_each(|key| self.halt(key, Halt::Paused));
    }

    /// The sessions whose line may move.
    pub fn moving(&self) -> Vec<String> {
        self.all.keys().filter(|k| self.runs(k)).cloned().collect()
    }

    /// The next one, if it is time. Or why the line has halted just now.
    pub fn step(&mut self, key: &str, now: &Now) -> Result<Option<String>, Halt> {
        let Some(line) = self.all.get_mut(key) else { return Ok(None) };
        match line.next(now) {
            Next::Wait => Ok(None),
            Next::Send => {
                line.go = false;
                Ok(self.take(key, 0))
            }
            Next::Halt(why) => {
                self.halt(key, why.clone());
                Err(why)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now(status: Status, finished: Option<i64>, sent_at: Option<i64>) -> Now<'static> {
        Now { status: Some(status), finished, stopped: false, is_here: true, waits: false, sent_at, limits: None, time: 100 }
    }

    /// The last turn has ended well, and this is known about the limits.
    fn rests(time: i64, limits: &Limits) -> Now<'_> {
        Now { status: Some(Status::Resting), finished: Some(10), stopped: false, is_here: true, waits: false, sent_at: None, limits: Some(limits), time }
    }

    fn two() -> Lines {
        let mut all = Lines::default();
        all.add("s", " one ");
        all.add("s", "two");
        all
    }

    #[test]
    fn one_after_the_other() {
        let mut all = two();
        assert_eq!(all.step("s", &now(Status::Working, None, None)), Ok(None));
        assert_eq!(all.step("s", &now(Status::YourTurn, None, None)), Ok(None), "the person answers, not the line");
        assert_eq!(all.step("s", &now(Status::Done, Some(10), None)), Ok(Some("one".into())));
        assert_eq!(all.step("s", &Now { waits: true, ..now(Status::Done, Some(10), Some(20)) }), Ok(None));
        assert_eq!(all.step("s", &now(Status::Done, Some(10), Some(20))), Ok(None), "this is still the turn before");
        assert_eq!(all.step("s", &now(Status::Resting, None, Some(20))), Ok(None), "nobody knows how it ended");
        assert_eq!(all.step("s", &now(Status::Resting, Some(21), Some(20))), Ok(Some("two".into())));
        assert_eq!(all.step("s", &now(Status::Done, Some(41), Some(40))), Ok(None));
        assert!(all.get("s").is_none() && all.moving().is_empty());
    }

    #[test]
    fn trouble_halts_it_until_a_click() {
        let limits = Limits { windows: vec![Window { minutes: 300, used: 91.0, resets_at: 200 }, Window { minutes: 10_080, used: 99.0, resets_at: 50 }], at: 0 };
        let fine = || now(Status::Done, Some(10), None);
        let cases = [
            (Now { status: Some(Status::Failed), finished: None, ..fine() }, Halt::Failed),
            (Now { stopped: true, finished: None, ..fine() }, Halt::Stopped),
            (Now { is_here: false, ..fine() }, Halt::Closed),
            // The other one has started anew since then.
            (Now { limits: Some(&limits), ..fine() }, Halt::Limit(limits.windows[0])),
        ];
        for (now, why) in cases {
            let mut all = two();
            assert_eq!(all.step("s", &now), Err(why.clone()));
            assert_eq!(all.step("s", &fine()), Ok(None), "it does not go on by itself");
            assert_eq!(all.get("s").unwrap().halt, Some(why.clone()));
            all.go_on("s");
            assert_eq!(all.step("s", &Now { status: Some(Status::Working), ..now }), if why == Halt::Closed { Err(Halt::Closed) } else { Ok(None) });
            if why != Halt::Closed {
                assert_eq!(all.step("s", &now), Ok(Some("one".into())));
                if why == Halt::Failed {
                    assert_eq!(all.step("s", &now), Err(Halt::Failed), "a click is good for one time");
                }
            }
        }
    }

    #[test]
    fn it_goes_on_by_itself_once_the_limit_is_free() {
        let limits = |five: (f64, i64), week: (f64, i64)| Limits { windows: vec![Window { minutes: 300, used: five.0, resets_at: five.1 }, Window { minutes: 10_080, used: week.0, resets_at: week.1 }], at: 0 };
        let full = limits((92.0, 1000), (40.0, 90_000));
        let halted = |on| {
            let mut all = two();
            all.set_goes_on("s", on);
            assert_eq!(all.step("s", &rests(100, &full)), Err(Halt::Limit(full.windows[0])));
            all
        };
        let tries = |all: &mut Lines, time, l: &Limits| {
            all.free(|_| Some(l), time);
            if all.runs("s") { all.step("s", &rests(time, l)) } else { Ok(None) }
        };

        let mut all = halted(true);
        assert!(all.waits("s"));
        assert_eq!(tries(&mut all, 1000 + REST - 1, &full), Ok(None));
        assert_eq!(tries(&mut all, 1000 + REST, &full), Ok(Some("one".into())));

        let mut all = halted(false);
        assert_eq!(tries(&mut all, 5000, &full), Ok(None), "only if the person wants it");
        all.set_goes_on("s", true);
        assert_eq!(tries(&mut all, 5000, &full), Ok(Some("one".into())), "also when they say so later");

        // Before its time, but a little less is only another way to count.
        let mut all = halted(true);
        assert_eq!(tries(&mut all, 200, &limits((89.0, 1000), (40.0, 90_000))), Ok(None));
        assert_eq!(tries(&mut all, 200, &limits((2.0, 9000), (40.0, 90_000))), Ok(Some("one".into())));

        // The week is full as well: that one counts.
        let both = limits((92.0, 1000), (95.0, 90_000));
        let mut all = halted(true);
        assert_eq!(tries(&mut all, 2000, &both), Err(Halt::Limit(both.windows[1])));
        assert_eq!(tries(&mut all, 3000, &both), Ok(None));

        // Everything else that went wrong still needs a click.
        for (now, why) in [
            (Now { status: Some(Status::Failed), finished: None, ..rests(5000, &full) }, Halt::Failed),
            (Now { stopped: true, finished: None, ..rests(5000, &full) }, Halt::Stopped),
            (Now { is_here: false, ..rests(5000, &full) }, Halt::Closed),
        ] {
            let mut all = halted(true);
            all.free(|_| Some(&full), 5000);
            assert_eq!(all.step("s", &now), Err(why.clone()));
            all.free(|_| Some(&full), 99_000);
            assert_eq!(all.get("s").unwrap().halt, Some(why));
        }
    }

    #[test]
    fn a_click_goes_beyond_one_limit_only() {
        let limits = |used, resets_at| Limits { windows: vec![Window { minutes: 300, used, resets_at }], at: 0 };
        let mut all = two();
        all.add("s", "three");
        assert!(all.step("s", &rests(100, &limits(92.0, 1000))).is_err());
        all.go_on("s");
        assert_eq!(all.step("s", &rests(100, &limits(92.0, 1000))), Ok(Some("one".into())));
        assert_eq!(all.step("s", &rests(200, &limits(96.0, 1003))), Ok(Some("two".into())), "the same one, as another report has it");
        assert!(all.step("s", &rests(15_000, &limits(90.0, 19_000))).is_err(), "this is the next one");

        let mut all = two();
        all.halt("s", Halt::Paused);
        all.go_on("s");
        assert!(all.step("s", &rests(100, &limits(92.0, 1000))).is_err(), "the person has not heard of the limit yet");
    }

    #[test]
    fn it_can_be_put_in_order_and_kept() {
        let mut all = two();
        all.add("s", "three");
        all.swap("s", 0, 2);
        all.swap("s", 0, 9);
        assert_eq!(all.take("s", 1).as_deref(), Some("two"));
        assert_eq!(all.take("s", 5), None);
        all.back("s", "zero".into(), Halt::Returned(Why::NotTaken));
        assert_eq!(all.get("s").unwrap().items, ["zero", "three", "one"]);
        assert!(!all.runs("s"));
        // What was halted and then emptied begins anew.
        for _ in 0..3 {
            all.take("s", 0);
        }
        all.add("s", "again");
        assert!(all.runs("s"));

        let file = std::env::temp_dir().join(format!("dotcrew-line-{}", std::process::id()));
        std::fs::write(&file, "").unwrap();
        let key = file.to_string_lossy().into_owned();
        let saved = BTreeMap::from([(key.clone(), vec!["a".to_string()]), ("/gone".into(), vec!["b".into()])]);
        let all = Lines::load(&saved, &BTreeSet::from([key.clone()]));
        assert!(all.get(&key).unwrap().goes_on && !all.waits(&key), "a new start needs a click all the same");
        assert_eq!(all.going_on(&saved), BTreeSet::from([key.clone()]));
        assert_eq!((all.get(&key).unwrap().halt.clone(), all.get("/gone").is_none()), (Some(Halt::Restarted), true));
        assert_eq!(all.saved(&Outbox::default()), BTreeMap::from([(key, vec!["a".to_string()])]));
        std::fs::remove_file(file).unwrap();
    }
}
