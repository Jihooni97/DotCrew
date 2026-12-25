//! Agents that work, as far as anybody knows, but from which nothing has come for a long time.
//!
//! A long test is no such thing: as long as something that the agent has started uses the processor, it is at work.

use std::collections::HashMap;
use std::time::{Duration, SystemTime};

/// Nothing new in the transcript for this long. 99 of 100 answers begin within 46 s.
pub const AFTER: Duration = Duration::from_secs(600);
/// Its programs are watched from here on, so that they were still for a while when the time is over.
pub const WATCH: Duration = Duration::from_secs(240);
const IDLE: Duration = Duration::from_secs(300);
/// Between two looks this far apart the computer was asleep.
const ASLEEP: Duration = Duration::from_secs(60);

#[derive(Clone, Copy)]
struct Mark {
    /// When its programs did something for the last time, and what they had used by then, in milliseconds.
    at: SystemTime,
    cpu: u64,
    seen: SystemTime,
}

pub struct Still {
    looked: SystemTime,
    /// The app is there, and the computer awake, since then.
    awake: SystemTime,
    marks: HashMap<String, Mark>,
}

fn since(from: SystemTime, now: SystemTime) -> Duration {
    now.duration_since(from).unwrap_or_default()
}

impl Still {
    pub fn new(now: SystemTime) -> Still {
        Still { looked: now, awake: now, marks: HashMap::new() }
    }

    /// Call once for every look, before the others.
    pub fn look(&mut self, now: SystemTime) {
        let before = self.looked;
        if since(before, now) > ASLEEP || now < before {
            self.awake = now;
            self.marks.clear();
        }
        self.marks.retain(|_, m| m.seen >= before);
        self.looked = now;
    }

    /// `heard` is when something came from it for the last time, `cpu` what its programs have used so far, in
    /// milliseconds, and `limit` how long its command may take.
    pub fn is_still(&mut self, key: &str, heard: SystemTime, cpu: u64, limit: Option<f64>) -> bool {
        let now = self.looked;
        let mark = self.marks.entry(key.into()).or_insert(Mark { at: now, cpu, seen: now });
        mark.seen = now;
        // Some programs always do a little. Less than before means that one has ended.
        let little = mark.cpu + 1000 + since(mark.at, now).as_millis() as u64 / 50;
        if !(mark.cpu..=little).contains(&cpu) {
            (mark.at, mark.cpu) = (now, cpu);
        }
        let quiet = since(heard.max(self.awake), now);
        quiet >= AFTER && quiet.as_secs_f64() >= limit.unwrap_or(0.0) && since(mark.at, now) >= IDLE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Looks every two seconds, and returns after how many seconds it counts as still.
    fn goes_still(limit: Option<f64>, cpu: impl Fn(u64) -> u64, gap_at: Option<u64>) -> Option<u64> {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let mut still = Still::new(start - Duration::from_secs(1));
        for s in (0..3600).step_by(2) {
            // An hour of sleep.
            let slept = if gap_at.is_some_and(|g| s >= g) { 3600 } else { 0 };
            still.look(start + Duration::from_secs(s + slept));
            if s >= WATCH.as_secs() && still.is_still("a", start, cpu(s), limit) {
                return Some(s);
            }
        }
        None
    }

    #[test]
    fn silence_counts_after_ten_minutes() {
        assert_eq!(goes_still(None, |_| 0, None), Some(600));
        assert_eq!(goes_still(None, |s| s * 10, None), Some(600), "one percent is what a waiting program needs");
        assert_eq!(goes_still(Some(1200.0), |_| 0, None), Some(1200), "the command may take that long");
    }

    #[test]
    fn work_is_not_silence() {
        assert_eq!(goes_still(None, |s| s * 500, None), None, "a long test");
        assert_eq!(goes_still(None, |s| s.min(900) * 500, None), Some(1200), "it has stopped after 15 minutes");
        assert_eq!(goes_still(None, |s| if s % 60 < 30 { 5000 } else { 0 }, None), None, "programs come and go");
    }

    #[test]
    fn sleep_does_not_count() {
        assert_eq!(goes_still(None, |_| 0, Some(500)), Some(1100));
        let mut still = Still::new(SystemTime::UNIX_EPOCH + Duration::from_secs(9000));
        still.look(SystemTime::UNIX_EPOCH + Duration::from_secs(9002));
        assert!(!still.is_still("a", SystemTime::UNIX_EPOCH, 0, None), "the app has only just been started");
    }
}
