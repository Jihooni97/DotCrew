//! How much of a subscription's limits is used, as the agents themselves report it. No login data is
//! needed: Codex writes it into its transcripts, and Claude Code hands it to its status line.

use crate::settings::{self, tr, Lang};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::UNIX_EPOCH;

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
    fn old_numbers_keep_their_age() {
        let file = std::env::temp_dir().join(format!("dotcrew-age-{}", std::process::id()));
        std::fs::write(&file, "").unwrap();
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(UNIX_EPOCH + std::time::Duration::from_secs(700)).unwrap();
        assert_eq!(reported_at(&json!({"transcript_path": file}), 1000), 700);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(reported_at(&json!({"transcript_path": file}), 1000), 1000);
    }
}
