//! How full a conversation is. When it gets full, the agent sums up what was said before, and details can get lost.
//!
//! 100 % is where that happens, not the end of the model's window: by default Claude Code sums up long before it.

use crate::transcript::Transcript;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;

/// Told once it is this full, in percent.
pub const NEARLY: u8 = 85;
/// Claude Code sums up this long before its window ends: at 367k of 400k and at 967k of 1M, says its documentation.
const RESERVE: u64 = 33_000;
const LARGE: u64 = 1_000_000;
const USUAL: u64 = 400_000;
const SMALL: u64 = 200_000;
/// Codex has done it at 94 % of the window that it writes down.
const CODEX_PART: f64 = 0.94;

/// What the settings of Claude Code say about it. A window for a single start or a single project is not known here.
#[derive(Default)]
pub struct Windows {
    read: Option<SystemTime>,
    /// It never sums up by itself.
    off: bool,
    /// Before everything else.
    forced: Option<u64>,
    all: Option<u64>,
    models: HashMap<String, u64>,
    /// No model gets its large window.
    no_large: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fill {
    pub percent: u8,
    /// The agent sums up by itself when it is full.
    pub sums_up: bool,
}

impl Fill {
    /// Something to tell the person about.
    pub fn is_nearly_full(self) -> bool {
        self.sums_up && self.percent >= NEARLY
    }

    pub fn text(self, ko: bool) -> String {
        if ko { format!("대화 {}% 참", self.percent) } else { format!("{}% full", self.percent) }
    }
}

/// "200000", 200000, "200k" or "1M". Smaller ones count as 100k.
fn size(v: &Value) -> Option<u64> {
    let text = v.as_str().map(str::to_lowercase);
    let n = match text.as_deref() {
        None => v.as_u64()?,
        Some(t) => match (t.strip_suffix('k'), t.strip_suffix('m')) {
            (Some(k), _) => (k.parse::<f64>().ok()? * 1e3) as u64,
            (_, Some(m)) => (m.parse::<f64>().ok()? * 1e6) as u64,
            _ => t.parse().ok()?,
        },
    };
    (n > 0).then_some(n.clamp(100_000, LARGE))
}

/// Whether the model has a large window without being asked for it: Opus since 4.7, Sonnet since 5, Haiku since 5.5,
/// and every family that is newer than these.
fn is_large(model: &str) -> bool {
    let mut parts = model.strip_prefix("claude-").unwrap_or(model).split('-');
    let family = parts.next().unwrap_or_default();
    // A long number is a date.
    let mut number = || parts.next().and_then(|p| p.parse::<u32>().ok()).filter(|n| *n < 100).unwrap_or(0);
    let version = (number(), number());
    match family {
        "opus" => version >= (4, 7),
        "sonnet" => version >= (5, 0),
        "haiku" => version >= (5, 5),
        // "claude-3-5-sonnet"
        _ => !family.starts_with(|c: char| c.is_ascii_digit()),
    }
}

impl Windows {
    pub fn refresh(&mut self, home: &Path) {
        let file = home.join(".claude/settings.json");
        let at = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
        if at != self.read || at.is_none() {
            let saved = std::fs::read(&file).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default();
            *self = Windows { read: at, ..Windows::from(&saved) };
        }
    }

    fn from(saved: &Value) -> Windows {
        let env = |name: &str| saved.get("env")?.get(name);
        let models = saved.get("modelSettings").and_then(Value::as_object).into_iter().flatten();
        Windows {
            read: None,
            off: saved.get("autoCompactEnabled") == Some(&Value::Bool(false)),
            forced: env("CLAUDE_CODE_AUTO_COMPACT_WINDOW").and_then(size),
            all: saved.get("autoCompactWindow").and_then(size),
            models: models.filter_map(|(m, v)| Some((m.clone(), size(v.get("autoCompactWindow")?)?))).collect(),
            no_large: env("CLAUDE_CODE_DISABLE_1M_CONTEXT").is_some_and(|v| v.as_str() == Some("1") || v.as_u64() == Some(1)),
        }
    }

    /// `None` as long as nothing is known about it.
    pub fn fill(&self, t: &Transcript, codex: bool) -> Option<Fill> {
        if t.context == 0 {
            return None;
        }
        let of = |end: u64, sums_up: bool| Some(Fill { percent: (t.context as f64 / end as f64 * 100.0).floor().min(99.0) as u8, sums_up });
        if codex {
            return of((t.window.filter(|w| *w > 0)? as f64 * CODEX_PART) as u64, true);
        }
        let most = if is_large(&t.model) && !self.no_large { LARGE } else { SMALL };
        if self.off {
            return of(if t.context > most { LARGE } else { most }, false);
        }
        let chosen = self.forced.or_else(|| self.models.get(&t.model).copied()).or(self.all);
        let end = chosen.unwrap_or(USUAL).min(most) - RESERVE;
        // Where this very session was summed up the last time is better than any rule.
        let end = t.summed_up_at.filter(|at| *at > 50_000).unwrap_or(end);
        // It goes on behind that point, so this session has the largest window.
        of(if t.context > end + end / 20 { LARGE - RESERVE } else { end }, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(model: &str, context: u64) -> Transcript {
        let mut t = Transcript::default();
        (t.model, t.context) = (model.into(), context);
        t
    }

    #[test]
    fn full_is_where_claude_code_sums_up() {
        let usual = Windows::default();
        let percent = |w: &Windows, t: &Transcript| w.fill(t, false).unwrap().percent;
        assert_eq!(usual.fill(&at("claude-opus-5-6", 0), false), None);
        assert_eq!(percent(&usual, &at("claude-opus-5-6", 183_500)), 50);
        assert_eq!(percent(&usual, &at("claude-opus-5-6", 366_000)), 99);
        assert_eq!(percent(&usual, &at("claude-haiku-4-5-20251001", 83_500)), 50, "a small window");
        assert_eq!(percent(&usual, &at("claude-opus-5-6", 483_500)), 50, "this one has a larger window than usual");
        let mut before = at("claude-opus-5-6", 150_000);
        before.summed_up_at = Some(300_000);
        assert_eq!(percent(&usual, &before), 50, "as the last time");
        assert!(usual.fill(&at("claude-opus-5-6", 312_000), false).unwrap().is_nearly_full());
        assert!(!usual.fill(&at("claude-opus-5-6", 300_000), false).unwrap().is_nearly_full());
    }

    #[test]
    fn the_settings_of_claude_code_count() {
        let of = |saved: Value, context: u64| Windows::from(&saved).fill(&at("claude-opus-5-6", context), false).unwrap();
        assert_eq!(of(json!({"autoCompactWindow": 200_000}), 83_500).percent, 50);
        assert_eq!(of(json!({"autoCompactWindow": 200_000, "modelSettings": {"claude-opus-5-6": {"autoCompactWindow": 1_000_000}}}), 483_500).percent, 50);
        assert_eq!(of(json!({"modelSettings": {"claude-opus-5-6": {"autoCompactWindow": "auto", "effortLevel": "high"}}}), 183_500).percent, 50);
        assert_eq!(of(json!({"autoCompactWindow": 900_000, "env": {"CLAUDE_CODE_AUTO_COMPACT_WINDOW": "200k"}}), 83_500).percent, 50);
        assert_eq!(of(json!({"env": {"CLAUDE_CODE_DISABLE_1M_CONTEXT": "1"}}), 83_500).percent, 50);
        let off = of(json!({"autoCompactEnabled": false}), 950_000);
        assert_eq!((off.percent, off.is_nearly_full()), (95, false), "nothing gets summed up");
        assert_eq!([json!("1M"), json!("50000"), json!("x"), json!(0)].map(|v| size(&v)), [Some(1_000_000), Some(100_000), None, None]);
    }

    #[test]
    fn newer_models_have_a_large_window() {
        for (model, large) in [("claude-opus-4-6", false), ("claude-opus-4-7", true), ("claude-opus-5", true), ("claude-sonnet-4-6", false), ("claude-sonnet-5-20260601", true), ("claude-haiku-5", false), ("claude-haiku-5-5", true), ("claude-fable-5-2", true), ("claude-3-5-sonnet-20241022", false)] {
            assert_eq!(is_large(model), large, "{model}");
        }
    }

    #[test]
    fn codex_says_how_large_its_window_is() {
        let mut t = at("gpt-6.2-sol", 121_448);
        assert_eq!(Windows::default().fill(&t, true), None);
        t.window = Some(258_400);
        assert_eq!(Windows::default().fill(&t, true), Some(Fill { percent: 50, sums_up: true }));
    }
}
