//! Finished work stays marked until the person has looked at it, however long that takes.
//!
//! Nobody can know what the person reads in a terminal. So the mark goes when they open the session from here,
//! or give it new work, or say that they have seen it.

use crate::monitor::Session;
use crate::settings::Settings;
use crate::turn::Status;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// Whoever has not looked by then will not.
const MARKED_FOR: i64 = 7 * DAY_MS;

/// Times in milliseconds, as `Session::finished` has them.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Seen {
    /// What was finished before DotCrew kept this is not new. 0 until the first start.
    since: i64,
    /// The last work of each session that the person has looked at.
    looked: HashMap<String, i64>,
}

impl Seen {
    /// Begins at the first start. True if there is something to save.
    pub fn begin(&mut self, now: i64) -> bool {
        let first = self.since == 0;
        if first {
            self.since = now;
        }
        first
    }

    fn is_new(&self, s: &Session, settings: &Settings, now: i64) -> bool {
        let worth_it = settings.keep_finished && s.turn_secs >= settings.done_after_secs as f64;
        let Some(at) = s.finished.filter(|_| worth_it && self.since > 0 && s.open) else { return false };
        at > self.since.max(now - MARKED_FOR) && self.looked.get(&s.key) != Some(&at)
    }

    /// Marks what is new, and keeps it among the finished work instead of the resting sessions. `reading` are the
    /// sessions that the person has open in the list: they stay where they are.
    pub fn apply(&self, sessions: &mut Vec<Session>, settings: &Settings, reading: impl Fn(&str) -> bool, now: i64) {
        for s in sessions.iter_mut() {
            s.unseen = self.is_new(s, settings, now);
            if s.status == Status::Resting && (s.unseen || reading(&s.key)) {
                s.status = Status::Done;
            }
        }
        sessions.retain(|s| settings.show_resting || s.status != Status::Resting);
        sessions.sort_by_key(|s| (s.status.order(), std::cmp::Reverse(s.modified)));
    }

    /// The person has looked at this session. True if it was marked.
    pub fn look(&mut self, s: &Session, now: i64) -> bool {
        let Some(at) = s.finished.filter(|_| s.unseen) else { return false };
        self.looked.retain(|_, at| *at > now - MARKED_FOR);
        self.looked.insert(s.key.clone(), at);
        true
    }
}

const DONE: &str = "dotcrew:done:";
/// Sessions whose notification was clicked.
static CLICKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// What a click on the notification about finished work opens.
pub fn opens(s: &Session) -> String {
    format!("{DONE}{}\n{}", s.key, s.project_path)
}

/// `false` if this is not ours to open.
pub fn open(what: &str) -> bool {
    let Some((key, project)) = what.strip_prefix(DONE).and_then(|w| w.split_once('\n')) else { return false };
    CLICKED.lock().unwrap().push(key.into());
    if project == crate::services::CLAUDE_APP || std::path::Path::new(project).is_dir() {
        crate::services::open_project(project, &Settings::load().opener);
    } else {
        crate::menubar::show_app();
    }
    true
}

pub fn take_clicked() -> Vec<String> {
    std::mem::take(&mut CLICKED.lock().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::demo_sessions;

    const NOW: i64 = 100 * DAY_MS;

    fn finished(at: i64) -> Session {
        let mut s = demo_sessions(true).remove(0);
        (s.status, s.finished, s.turn_secs, s.open) = (Status::Resting, Some(at), 60.0, true);
        s
    }

    fn after(seen: &Seen, s: &Session, settings: &Settings, reading: bool) -> Option<(Status, bool)> {
        let mut all = vec![s.clone()];
        seen.apply(&mut all, settings, |_| reading, NOW);
        all.first().map(|s| (s.status, s.unseen))
    }

    #[test]
    fn work_stays_marked_until_somebody_looks() {
        let (mut seen, all) = (Seen::default(), Settings::default());
        let s = finished(NOW - 5000);
        assert_eq!(after(&seen, &s, &all, false), Some((Status::Resting, false)), "nothing is known yet");
        assert!(seen.begin(NOW - 9000) && !seen.begin(NOW));
        assert_eq!(after(&seen, &s, &all, false), Some((Status::Done, true)));
        assert_eq!(after(&seen, &finished(NOW - 9500), &all, false), Some((Status::Resting, false)), "older than DotCrew");

        let marked = Session { unseen: true, ..s.clone() };
        assert!(seen.look(&marked, NOW) && !seen.look(&s, NOW));
        assert_eq!(after(&seen, &s, &all, true), Some((Status::Done, false)), "does not move while it is read");
        assert_eq!(after(&seen, &s, &all, false), Some((Status::Resting, false)));
        assert_eq!(after(&seen, &finished(NOW - 10), &all, false), Some((Status::Done, true)), "the next work is new again");
    }

    #[test]
    fn not_everything_is_worth_a_mark() {
        let (mut seen, all) = (Seen::default(), Settings { show_resting: false, ..Default::default() });
        seen.begin(1);
        let s = finished(NOW - 5000);
        assert_eq!(after(&seen, &s, &all, false), Some((Status::Done, true)), "also without the resting ones");
        assert_eq!(after(&seen, &Session { turn_secs: 5.0, ..s.clone() }, &all, false), None, "short");
        assert_eq!(after(&seen, &Session { open: false, ..s.clone() }, &all, false), None, "closed by the person");
        assert_eq!(after(&seen, &Session { finished: None, ..s.clone() }, &all, false), None, "stopped, or at work");
        assert_eq!(after(&seen, &finished(NOW - MARKED_FOR - 1), &all, false), None);
        assert_eq!(after(&seen, &s, &Settings { keep_finished: false, ..all }, false), None);
    }

    #[test]
    fn what_was_seen_is_not_kept_for_ever() {
        let mut seen = Seen::default();
        seen.begin(1);
        for (key, at) in [("a", NOW - MARKED_FOR - 5), ("b", NOW - 5), ("c", NOW)] {
            seen.look(&Session { key: key.into(), unseen: true, ..finished(at) }, at);
        }
        assert_eq!(seen.looked.len(), 2);
        let text = serde_json::to_string(&seen).unwrap();
        assert_eq!(serde_json::from_str::<Seen>(&text).unwrap(), seen);
    }

    #[test]
    fn a_click_on_the_notification_counts() {
        let s = Session { key: "/log.jsonl".into(), project_path: "/a b".into(), ..finished(1) };
        assert_eq!(opens(&s), "dotcrew:done:/log.jsonl\n/a b");
        assert!(!open("/a b") && !open("dotcrew:go:5\n/a"));
    }
}
