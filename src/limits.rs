//! How much of a subscription's limits is used, as the agents themselves report it. No login data is
//! needed: Codex writes it into its transcripts, and Claude Code answers `/usage`. It also hands the
//! numbers to its status line, if the person has connected DotCrew there.

use crate::accounts;
use crate::settings::{self, tr, Lang};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FILE: &str = "claude-limits.json";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub minutes: i64,
    /// Percent.
    pub used: f64,
    /// Unix seconds.
    pub resets_at: i64,
}

impl Window {
    pub fn name(&self, lang: Lang) -> String {
        let ko = lang == Lang::Ko;
        match self.minutes {
            10_080 => tr(lang, "주간", "week").into(),
            m if m % 1440 == 0 => format!("{}{}", m / 1440, if ko { "일" } else { "d" }),
            m if m % 60 == 0 => format!("{}{}", m / 60, if ko { "시간" } else { "h" }),
            m => format!("{m}{}", if ko { "분" } else { "m" }),
        }
    }

    /// Minutes until the window starts anew; `None` if it already has.
    pub fn left(&self, now: i64) -> Option<i64> {
        (self.resets_at > now).then(|| (self.resets_at - now + 59) / 60)
    }
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Limits {
    pub windows: Vec<Window>,
    /// When the agent reported this, in unix seconds.
    pub at: i64,
}

impl Limits {
    fn from(parts: [(Option<&Value>, &str, Option<i64>); 2], at: i64) -> Option<Limits> {
        let windows: Vec<Window> = parts
            .into_iter()
            .filter_map(|(part, used, minutes)| {
                let part = part?;
                Some(Window {
                    minutes: minutes.or_else(|| part.get("window_minutes")?.as_i64()).filter(|m| *m > 0)?,
                    used: part.get(used)?.as_f64()?.clamp(0.0, 100.0),
                    resets_at: part.get("resets_at")?.as_f64()? as i64,
                })
            })
            .collect();
        (!windows.is_empty()).then_some(Limits { windows, at })
    }

    /// From a `token_count` entry of Codex.
    pub fn from_codex(payload: &Value, at: i64) -> Option<Limits> {
        let r = payload.get("rate_limits")?;
        Limits::from([(r.get("primary"), "used_percent", None), (r.get("secondary"), "used_percent", None)], at)
    }

    /// From what Claude Code gives to a status line.
    fn from_claude(input: &Value, at: i64) -> Option<Limits> {
        let r = input.get("rate_limits")?;
        Limits::from([(r.get("five_hour"), "used_percentage", Some(300)), (r.get("seven_day"), "used_percentage", Some(10_080))], at)
    }

    /// The last values from Claude Code.
    pub fn load_claude() -> Option<Limits> {
        serde_json::from_str(&std::fs::read_to_string(settings::data_dir().join(FILE)).ok()?).ok()
    }

    /// Without the connection the last values would stay forever.
    pub fn forget_claude() {
        let _ = std::fs::remove_file(settings::data_dir().join(FILE));
    }

    /// "5시간 24%, 주간 37%", without windows that have started anew.
    pub fn text(&self, now: i64, lang: Lang) -> Option<String> {
        let parts: Vec<String> = self.windows.iter().filter(|w| w.left(now).is_some()).map(|w| format!("{} {:.0}%", w.name(lang), w.used)).collect();
        (!parts.is_empty()).then(|| parts.join(", "))
    }
}

/// What came of asking Claude Code.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Asked {
    #[default]
    NotYet,
    Fine,
    /// There is no Claude Code on this computer.
    NoCommand,
    /// It answered, but without limits: no login with a subscription, or no network.
    NoLimits,
    /// It did not understand, or took too long.
    NoAnswer,
}

/// `/usage` is answered by Claude Code itself: no model works, nothing is spent, no session is kept.
/// Safe mode leaves out the person's hooks and servers.
const USAGE: [&str; 7] = ["-p", "/usage", "--safe-mode", "--no-session-persistence", "--output-format", "stream-json", "--verbose"];
const QUIET: [(&str, &str); 2] = [("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"), ("DISABLE_AUTOUPDATER", "1")];

/// Asks Claude Code for the limits and keeps them.
pub fn ask_claude() -> Asked {
    let Some(claude) = accounts::claude() else { return Asked::NoCommand };
    let Some(out) = accounts::run(&claude, &USAGE, &QUIET, Duration::from_secs(60)) else { return Asked::NoAnswer };
    match from_answer(&out, chrono::Utc::now().timestamp()) {
        Ok(new) => {
            settings::write(FILE, &serde_json::to_string(&new).unwrap_or_default());
            Asked::Fine
        }
        Err(why) => why,
    }
}

/// One JSON object per line; one of them has the `usage_report` that the Agent SDK describes.
fn from_answer(out: &str, at: i64) -> Result<Limits, Asked> {
    let mut lines = out.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).peekable();
    if lines.peek().is_none() {
        return Err(Asked::NoAnswer);
    }
    let report = lines.find_map(|l| l.pointer("/usage_report/rate_limits/limits")?.as_array().cloned());
    let windows: Vec<Window> = report.iter().flatten().filter_map(window).collect();
    if windows.is_empty() { Err(Asked::NoLimits) } else { Ok(Limits { windows, at }) }
}

/// Limits for a single model have no place on the page.
fn window(row: &Value) -> Option<Window> {
    let minutes = match row.get("kind")?.as_str()? {
        "session" => 300,
        "weekly_all" => 10_080,
        _ => return None,
    };
    // A window without use has no end yet, which counts as started anew.
    let end = row.get("resets_at").and_then(Value::as_str).and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok());
    Some(Window { minutes, used: row.get("percent")?.as_f64()?.clamp(0.0, 100.0), resets_at: end.map_or(0, |t| t.timestamp()) })
}

/// Seconds between two questions: while Claude works, and otherwise.
const OFTEN: i64 = 300;
const RARELY: i64 = 1800;

/// Whether to ask again. `worked` is when a session of Claude last wrote something.
pub fn is_due(last: Option<(i64, Asked)>, worked: Option<SystemTime>, now: i64) -> bool {
    let Some((at, asked)) = last else { return true };
    let worked = worked.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
    let wait = if asked != Asked::Fine || worked > at { OFTEN } else { RARELY };
    // The clock may have been set back.
    !(0..wait).contains(&(now - at))
}

/// `DotCrew --ask-claude`: what Claude Code answers, to find out why the limits are missing.
pub fn report() -> String {
    let command = accounts::claude().map_or("none".into(), |p| p.display().to_string());
    let asked = ask_claude();
    let limits = Limits::load_claude().filter(|_| asked == Asked::Fine);
    let text = limits.and_then(|l| l.text(chrono::Utc::now().timestamp(), Lang::En)).unwrap_or_default();
    format!("Claude Code: {command}\nAnswer: {asked:?} {text}")
}

/// A session that rests still redraws its status line, with the numbers of its last answer. The
/// transcript tells how old they are.
fn reported_at(input: &Value, now: i64) -> i64 {
    let transcript = input.get("transcript_path").and_then(Value::as_str);
    let changed = transcript.and_then(|p| std::fs::metadata(p).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok());
    changed.map_or(now, |d| (d.as_secs() as i64).min(now))
}

/// `DotCrew --limits`: Claude Code's status line passes its input through here. Prints a short line
/// if there is no other status line.
pub fn take_status_line(input: &str, show: bool) {
    let Ok(input) = serde_json::from_str::<Value>(input) else { return };
    let now = chrono::Utc::now().timestamp();
    let Some(new) = Limits::from_claude(&input, reported_at(&input, now)) else { return };
    if show {
        println!("{}", new.text(now, Lang::En).unwrap_or_default());
    }
    if Limits::load_claude().is_none_or(|old| new.at >= old.at) {
        settings::write(FILE, &serde_json::to_string(&new).unwrap_or_default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn both_agents_are_understood() {
        let codex = json!({"rate_limits": {"limit_id": "codex", "primary": {"used_percent": 24.0, "window_minutes": 300, "resets_at": 2000}, "secondary": {"used_percent": 37.0, "window_minutes": 10080, "resets_at": 9000}}});
        let claude = json!({"rate_limits": {"five_hour": {"used_percentage": 23.5, "resets_at": 2000}, "seven_day": {"used_percentage": 41.2, "resets_at": 9000}}});
        let (a, b) = (Limits::from_codex(&codex, 5).unwrap(), Limits::from_claude(&claude, 6).unwrap());
        assert_eq!(a.text(1000, Lang::Ko).unwrap(), "5시간 24%, 주간 37%");
        assert_eq!(b.text(1000, Lang::En).unwrap(), "5h 24%, week 41%");
        assert_eq!(a.text(3000, Lang::Ko).unwrap(), "주간 37%", "the five hours are over");
        assert_eq!((a.text(9000, Lang::Ko), a.windows[0].left(1939), a.at), (None, Some(2), 5));
    }

    #[test]
    fn missing_parts_are_no_limits() {
        assert_eq!(Limits::from_codex(&json!({"rate_limits": null}), 1), None);
        assert_eq!(Limits::from_codex(&json!({"rate_limits": {"primary": null}}), 1), None);
        assert_eq!(Limits::from_claude(&json!({"model": {}}), 1), None);
        let week = Limits::from_claude(&json!({"rate_limits": {"seven_day": {"used_percentage": 1, "resets_at": 99}}}), 1).unwrap();
        assert_eq!((week.windows.len(), week.windows[0].minutes), (1, 10_080));
    }

    #[test]
    fn the_answer_to_usage_is_understood() {
        let answer = |limits: &str| format!("{{\"type\":\"system\"}}\n{{\"type\":\"assistant\",\"usage_report\":{{\"rate_limits\":{limits}}}}}\n{{\"type\":\"result\"}}\n");
        let full = answer(
            r#"{"limits":[{"kind":"session","percent":67,"resets_at":"2026-12-23T11:10:00+00:00"},{"kind":"weekly_all","percent":21,"resets_at":"2026-12-28T14:00:00Z"},{"kind":"weekly_scoped","percent":90,"resets_at":null}]}"#,
        );
        let l = from_answer(&full, 7).unwrap();
        assert_eq!(l.text(1_798_020_000, Lang::Ko).unwrap(), "5시간 67%, 주간 21%");
        assert_eq!((l.windows[0].resets_at, l.windows.len(), l.at), (1_798_024_200, 2, 7));
        let unused = from_answer(&answer(r#"{"limits":[{"kind":"session","percent":0,"resets_at":null}]}"#), 7).unwrap();
        assert_eq!(unused.windows[0].left(1), None);
        assert_eq!(from_answer(&answer("null"), 7), Err(Asked::NoLimits));
        assert_eq!(from_answer(&answer(r#"{"limits":[]}"#), 7), Err(Asked::NoLimits));
        assert_eq!(from_answer("error: unknown option '--safe-mode'", 7), Err(Asked::NoAnswer));
    }

    #[test]
    fn asked_more_often_while_claude_works() {
        let at = |s| Some(UNIX_EPOCH + Duration::from_secs(s));
        let last = |a| Some((1000, a));
        assert!(is_due(None, None, 1000));
        assert!(!is_due(last(Asked::Fine), at(1100), 1299) && is_due(last(Asked::Fine), at(1100), 1300));
        assert!(!is_due(last(Asked::Fine), at(900), 2799) && is_due(last(Asked::Fine), None, 2800));
        assert!(is_due(last(Asked::NoLimits), None, 1300) && is_due(last(Asked::Fine), None, 10));
    }

    #[test]
    fn old_numbers_keep_their_age() {
        let file = std::env::temp_dir().join(format!("dotcrew-age-{}", std::process::id()));
        std::fs::write(&file, "").unwrap();
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(UNIX_EPOCH + std::time::Duration::from_secs(700)).unwrap();
        assert_eq!(reported_at(&json!({"transcript_path": file}), 1000), 700);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(reported_at(&json!({"transcript_path": file}), 1000), 1000);
    }
}
