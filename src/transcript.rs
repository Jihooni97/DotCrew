//! One transcript: reads what an agent writes down and keeps what matters about it.

use crate::limits::Limits;
use crate::prices::{self, Request};
use crate::changes::Changes;
use crate::turn::{Freedom, Kind};
use chrono::{DateTime, Local, Timelike, Utc};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::Path;

/// The activity picture covers this many minutes, in this many steps.
const PULSE_MINUTES: i64 = 30;
pub const PULSE_STEPS: usize = 20;
/// Characters kept of an answer and of a question.
const ANSWER_CHARS: usize = 240;
const DETAIL_CHARS: usize = 160;
const TITLE_CHARS: usize = 100;

/// Who has to act next.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Ball {
    /// Nothing was said yet.
    #[default]
    Nobody,
    Agent,
    Person,
}

/// A tool call without a result.
#[derive(Clone, Debug)]
pub struct Call {
    pub id: String,
    pub kind: Kind,
    /// The command, file or question.
    pub detail: String,
    pub at: DateTime<Utc>,
    /// Seconds that the call allows itself.
    pub limit: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tally {
    pub fresh: u64,
    pub kept: u64,
    pub again: u64,
    pub output: u64,
    pub usd: f64,
    /// Tokens of models without a known price.
    pub unpriced: u64,
}

impl Tally {
    pub fn tokens(&self) -> u64 {
        self.fresh + self.kept + self.again + self.output
    }
    /// Dollars, unless nothing here has a price.
    pub fn cost(&self) -> Option<f64> {
        (self.unpriced < self.tokens()).then_some(self.usd)
    }
    pub fn add(&mut self, o: &Tally) {
        self.fresh += o.fresh;
        self.kept += o.kept;
        self.again += o.again;
        self.output += o.output;
        self.usd += o.usd;
        self.unpriced += o.unpriced;
    }
    fn of(model: &str, r: &Request) -> Tally {
        let usd = prices::price(model, r);
        Tally {
            fresh: r.fresh,
            kept: r.kept_short + r.kept_long,
            again: r.again,
            output: r.output,
            usd: usd.unwrap_or(0.0),
            unpriced: if usd.is_none() { r.tokens() } else { 0 },
        }
    }
}

/// What was said in an item of Codex, which notes the words of both sides like this since 0.180.
pub fn codex_words(item: &Value) -> String {
    let parts = item.get("content").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    parts.iter().filter_map(|p| text(p, "text")).collect::<Vec<_>>().join("\n")
}

/// Answers that were already counted. A resumed or forked session starts with a copy of the old one.
#[derive(Default)]
pub struct Counted(HashSet<u64>);

impl Counted {
    fn first_time(&mut self, id: &str) -> bool {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        id.hash(&mut h);
        id.is_empty() || self.0.insert(h.finish())
    }
}

/// Between two entries of a turn. More than this was a question, or the computer slept.
const WORK_GAP: f64 = 600.0;

#[derive(Clone, Debug, Default)]
pub struct Transcript {
    read_to: u64,
    /// Names of the folders above the file. Claude Code names one after the project folder.
    stored_in: Vec<String>,
    /// Folder of the first entry: the agent process stays there when the session moves on.
    pub first_folder: String,
    pub folder: String,
    pub project_folder: String,
    pub model: String,
    pub freedom: Freedom,
    pub ball: Ball,
    /// Open calls, oldest first.
    pub calls: Vec<Call>,
    pub failed: bool,
    /// The person stopped the turn.
    pub stopped: bool,
    pub turn_began: Option<DateTime<Utc>>,
    pub last_at: Option<DateTime<Utc>>,
    pub answer: String,
    /// What the turn has changed so far.
    pub changed: Changes,
    /// Written by an agent that works for another one.
    pub is_helper: bool,
    /// Codex: the session a helper works for.
    pub works_for: String,
    /// What Claude Code was started from: "cli", "claude-desktop" and others.
    pub started_from: String,
    /// What the session is about, in Claude Code's words or the person's.
    pub title: String,
    /// The person chose the title, or the app did for them. It goes before one that Claude Code made up.
    title_chosen: bool,
    recent: Vec<i64>,
    /// Entries per local day and hour.
    pub hours: HashMap<(i64, u32), u32>,
    /// Seconds of work per local day, for the days of the statistics.
    pub worked: HashMap<i64, f64>,
    /// Turns that ended by themselves, per local day.
    pub done: HashMap<i64, u32>,
    /// Tokens per local day and model.
    pub spent: HashMap<(i64, String), Tally>,
    /// The steps that the agent has written down for its work.
    pub plan: crate::todo::Plan,
    /// Codex also reports how much of the limits is used.
    pub limits: Option<Limits>,
    /// Codex reports running totals.
    codex_total: Request,
    /// Tokens that the last answer was given for: all of the conversation so far. 0 while nobody knows.
    pub context: u64,
    /// How much fits, as Codex reports it.
    pub window: Option<u64>,
    /// How much it was when Claude Code summed it up by itself the last time.
    pub summed_up_at: Option<u64>,
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)?.as_str()
}

fn number(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

pub fn time(v: &Value) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text(v, "timestamp")?).ok().map(|d| d.with_timezone(&Utc))
}

/// Local days since 1970.
pub fn day(t: DateTime<Utc>) -> i64 {
    t.with_timezone(&Local).date_naive().signed_duration_since(chrono::NaiveDate::default()).num_days()
}

/// Claude Code's name for the folder of a project: everything but a-z, A-Z and 0-9 becomes "-".
pub fn storage_name(dir: &Path) -> String {
    dir.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// One line without extra spaces.
pub fn title_text(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TITLE_CHARS).collect()
}

impl Call {
    /// The part of its input that tells the person what they would allow, in one line.
    pub fn line(input: &Value) -> String {
        let question = input.pointer("/questions/0/question").and_then(Value::as_str);
        let found = question.or_else(|| ["command", "file_path", "url", "query", "description"].iter().find_map(|k| text(input, k)));
        found.unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(DETAIL_CHARS).collect()
    }
}

impl Transcript {
    #[cfg(test)]
    pub fn at(ball: Ball, calls: Vec<Call>, freedom: Freedom) -> Self {
        Transcript { ball, calls, freedom, ..Default::default() }
    }

    /// Read what was added since the last time.
    pub fn catch_up(&mut self, path: &Path, codex: bool, counted: &mut Counted) {
        let Ok(mut file) = std::fs::File::open(path) else { return };
        let Ok(len) = file.metadata().map(|m| m.len()) else { return };
        if len < self.read_to {
            // Written anew.
            *self = Transcript::default();
        }
        if len == self.read_to || file.seek(SeekFrom::Start(self.read_to)).is_err() {
            return;
        }
        if self.stored_in.is_empty() {
            self.stored_in = path.ancestors().skip(1).filter_map(|d| Some(d.file_name()?.to_string_lossy().into())).collect();
        }
        let mut reader = BufReader::with_capacity(1 << 16, file);
        let mut line = Vec::new();
        // Always to the end: half a transcript would show, and announce, what is long over.
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                // A line that is still being written is read again next time.
                Ok(n) if line.last() == Some(&b'\n') => self.read_to += n as u64,
                _ => break,
            }
            if let Ok(v) = serde_json::from_slice(&line) {
                let before = (self.ball, self.last_at);
                if codex { self.codex(&v) } else { self.claude(&v, counted) }
                self.log(before, counted);
            }
        }
    }

    /// Counts what the last entry has changed. A copy of a session has the same moments.
    fn log(&mut self, before: (Ball, Option<DateTime<Utc>>), counted: &mut Counted) {
        let (Some(last), Some(now)) = (before.1, self.last_at) else { return };
        if before.0 != Ball::Agent {
            return;
        }
        let name = |what: &str| format!("{what} {} {}", last.timestamp_millis(), now.timestamp_millis());
        let done = self.ball == Ball::Person && !self.stopped && !self.failed && counted.first_time(&name("done"));
        if done {
            *self.done.entry(day(now)).or_default() += 1;
        }
        if day(Utc::now()) - day(now) >= crate::monitor::DAYS {
            return;
        }
        let secs = (now - last).num_milliseconds() as f64 / 1000.0;
        if secs > 0.0 && secs <= WORK_GAP && self.turn_began != Some(now) && counted.first_time(&name("work")) {
            *self.worked.entry(day(now)).or_default() += secs;
        }
    }

    fn mark(&mut self, at: Option<DateTime<Utc>>) {
        let Some(at) = at else { return };
        self.last_at = Some(at);
        let from = Utc::now().timestamp() - PULSE_MINUTES * 60;
        if at.timestamp() >= from {
            self.recent.push(at.timestamp());
            if self.recent.len() > 4000 {
                self.recent.retain(|t| *t >= from);
            }
        }
        *self.hours.entry((day(at), at.with_timezone(&Local).hour())).or_default() += 1;
    }

    /// Entries per step of the last half hour, oldest first.
    pub fn pulse(&self) -> [u16; PULSE_STEPS] {
        let span = PULSE_MINUTES * 60;
        let from = Utc::now().timestamp() - span;
        let mut out = [0u16; PULSE_STEPS];
        for t in self.recent.iter().filter(|t| **t >= from) {
            let i = ((t - from) * PULSE_STEPS as i64 / span).min(PULSE_STEPS as i64 - 1) as usize;
            out[i] = out[i].saturating_add(1);
        }
        out
    }

    fn is_stored_as(&self, name: &str) -> bool {
        // On Windows a folder can be written "C:" in one place and "c:" in another.
        self.stored_in.iter().any(|s| s == name || cfg!(windows) && s.eq_ignore_ascii_case(name))
    }

    fn move_to(&mut self, folder: &str) {
        if self.first_folder.is_empty() {
            self.first_folder = folder.into();
        }
        if self.folder == folder {
            return;
        }
        self.folder = folder.into();
        // The project is this folder or one above it. A session that moves to another project takes its
        // transcript along, so the place of the file is right where the first entry is not.
        match Path::new(folder).ancestors().find(|d| self.is_stored_as(&storage_name(d))) {
            Some(root) => self.project_folder = root.to_string_lossy().into(),
            None if self.project_folder.is_empty() => self.project_folder = folder.into(),
            None => {}
        }
    }

    fn spend(&mut self, at: Option<DateTime<Utc>>, r: Request) {
        if let (Some(at), true) = (at, r.tokens() > 0) {
            self.spent.entry((day(at), self.model.clone())).or_default().add(&Tally::of(&self.model, &r));
        }
    }

    pub fn total(&self) -> Tally {
        let mut sum = Tally::default();
        self.spent.values().for_each(|t| sum.add(t));
        sum
    }

    fn begin(&mut self, at: Option<DateTime<Utc>>) {
        self.ball = Ball::Agent;
        self.turn_began = at;
        self.calls.clear();
        self.changed = Changes::default();
        self.plan.next_turn();
        self.failed = false;
        self.stopped = false;
    }

    fn finish(&mut self, stopped: bool) {
        self.ball = Ball::Person;
        self.calls.clear();
        self.stopped = stopped;
    }

    /// The turn was ended from here, which the transcript does not tell. What was still written right after that belongs to it.
    pub fn stopped_at(&mut self, at: DateTime<Utc>) {
        let late = chrono::Duration::seconds(3);
        if self.ball == Ball::Agent && self.turn_began.is_none_or(|began| began <= at) && self.last_at.is_none_or(|last| last <= at + late) {
            self.finish(true);
        }
    }

    fn call(&mut self, id: &str, tool: &str, input: &Value, at: Option<DateTime<Utc>>) {
        let kind = Kind::of(tool);
        self.ball = Ball::Agent;
        if kind == Kind::Plan {
            self.plan.take(tool, input, id);
        }
        let limit = input.get("timeout").and_then(Value::as_f64).map(|ms| ms / 1000.0);
        self.calls.push(Call { id: id.into(), kind, detail: Call::line(input), at: at.unwrap_or_else(Utc::now), limit });
    }

    fn say(&mut self, words: &str) {
        if !words.trim().is_empty() {
            self.answer = words.chars().take(ANSWER_CHARS).collect();
        }
    }

    /// Since when the first open call has been the only thing to wait for. A call waits for the ones
    /// before it, so its time starts with the last entry.
    pub fn asked_at(&self) -> Option<DateTime<Utc>> {
        let first = self.calls.first()?;
        Some(self.last_at.map_or(first.at, |t| t.max(first.at)))
    }

    fn claude(&mut self, v: &Value, counted: &mut Counted) {
        let at = time(v);
        match text(v, "type") {
            Some("custom-title") => {
                self.title = title_text(text(v, "customTitle").unwrap_or_default());
                self.title_chosen = !self.title.is_empty();
                return;
            }
            Some("ai-title") => {
                if !self.title_chosen {
                    self.title = title_text(text(v, "aiTitle").unwrap_or_default());
                }
                return;
            }
            _ => {}
        }
        if let Some(folder) = text(v, "cwd") {
            self.move_to(folder);
        }
        if let Some(mode) = text(v, "permissionMode") {
            self.freedom = Freedom::of(mode);
        }
        if let Some(from) = text(v, "entrypoint").filter(|f| *f != self.started_from) {
            self.started_from = from.into();
        }
        let flag = |key: &str| v.get(key).and_then(Value::as_bool) == Some(true);
        let Some(content) = v.pointer("/message/content") else {
            if text(v, "type") == Some("system") && text(v, "subtype") == Some("turn_duration") {
                self.finish(self.stopped);
            }
            if text(v, "subtype") == Some("compact_boundary") {
                let about = v.get("compactMetadata").unwrap_or(&Value::Null);
                self.context = number(about, "postTokens");
                if text(about, "trigger") == Some("auto") {
                    self.summed_up_at = Some(number(about, "preTokens"));
                }
            }
            return;
        };
        match text(v, "type") {
            Some("assistant") => self.claude_says(v, content, at, flag("isApiErrorMessage"), counted),
            Some("user") if flag("isMeta") || flag("isCompactSummary") => {}
            Some("user") => {
                self.person_says(content, at);
                if let Some(result) = v.get("toolUseResult") {
                    self.changed.read(&self.project_folder, result);
                }
            }
            _ => return,
        }
        self.mark(at);
    }

    fn claude_says(&mut self, v: &Value, content: &Value, at: Option<DateTime<Utc>>, error: bool, counted: &mut Counted) {
        let msg = &v["message"];
        if let Some(m) = text(msg, "model").filter(|m| m.starts_with("claude")) {
            self.model = m.into();
        }
        self.failed = error;
        self.ball = Ball::Agent;
        for part in content.as_array().into_iter().flatten() {
            match text(part, "type") {
                Some("text") => self.say(text(part, "text").unwrap_or_default()),
                Some("tool_use") => {
                    self.call(text(part, "id").unwrap_or_default(), text(part, "name").unwrap_or_default(), &part["input"], at);
                }
                _ => {}
            }
        }
        // Every answer says why it ended. Only a tool call goes on.
        if error || !matches!(text(msg, "stop_reason"), None | Some("tool_use" | "pause_turn")) {
            self.finish(false);
        }
        let sum = |u: &Value| ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"].iter().map(|k| number(u, k)).sum();
        // Messages that Claude Code writes itself have none.
        self.context = msg.get("usage").map(sum).filter(|n| *n > 0).unwrap_or(self.context);
        // An answer is written in several entries that all repeat its usage.
        if let Some(u) = msg.get("usage").filter(|_| counted.first_time(text(msg, "id").unwrap_or_default())) {
            let kept = number(u, "cache_creation_input_tokens");
            let kept_long = u.get("cache_creation").map_or(0, |c| number(c, "ephemeral_1h_input_tokens")).min(kept);
            let r = Request {
                fresh: number(u, "input_tokens"),
                kept_short: kept - kept_long,
                kept_long,
                again: number(u, "cache_read_input_tokens"),
                output: number(u, "output_tokens"),
                fast: text(u, "speed") == Some("fast"),
                us_only: text(u, "inference_geo") == Some("us"),
            };
            self.spend(at, r);
        }
    }

    fn person_says(&mut self, content: &Value, at: Option<DateTime<Utc>>) {
        let parts = content.as_array().map(Vec::as_slice).unwrap_or_default();
        let results: Vec<&str> = parts.iter().filter_map(|p| text(p, "tool_use_id")).collect();
        if !results.is_empty() {
            self.calls.retain(|c| !results.contains(&c.id.as_str()));
            for part in parts.iter().filter(|p| text(p, "type") == Some("tool_result")) {
                let answer = part["content"].as_str().or_else(|| part.pointer("/content/0/text").and_then(Value::as_str));
                self.plan.answered(text(part, "tool_use_id").unwrap_or_default(), answer.unwrap_or_default());
            }
        }
        let words = content.as_str().or_else(|| parts.iter().find_map(|p| text(p, "text"))).unwrap_or_default();
        if words.starts_with("[Request interrupted") {
            self.finish(true);
        } else if results.is_empty() && !["<command-name>", "<local-command", "<bash-"].iter().any(|s| words.starts_with(s)) {
            // Commands that the person runs by themselves start no work.
            self.begin(at);
        }
    }

    fn codex(&mut self, v: &Value) {
        let at = time(v);
        let Some(p) = v.get("payload") else { return };
        let what = text(p, "type").unwrap_or_default();
        match text(v, "type") {
            Some("session_meta") => {
                self.move_to(text(p, "cwd").unwrap_or_default());
                self.is_helper = p.pointer("/source/subagent").is_some();
                // The first is the session the person sees, the second can be another helper.
                let own = text(p, "id");
                let boss = [text(p, "session_id"), text(p, "parent_thread_id")].into_iter().flatten().find(|b| Some(*b) != own);
                self.works_for = boss.filter(|_| self.is_helper).unwrap_or_default().into();
            }
            Some("turn_context") => {
                if let Some(folder) = text(p, "cwd") {
                    self.move_to(folder);
                }
                if let Some(m) = text(p, "model") {
                    self.model = m.into();
                }
                if let Some(a) = text(p, "approval_policy") {
                    self.freedom = Freedom::of(a);
                }
            }
            Some("event_msg") => {
                match what {
                    "task_started" => self.begin(at),
                    "task_complete" => {
                        self.say(text(p, "last_agent_message").unwrap_or_default());
                        self.finish(false);
                    }
                    "turn_aborted" => self.finish(true),
                    "agent_message" => self.say(text(p, "message").unwrap_or_default()),
                    "item_completed" if p.pointer("/item/type").and_then(Value::as_str) == Some("AgentMessage") => self.say(&codex_words(&p["item"])),
                    "error" => {
                        self.say(text(p, "message").unwrap_or_default());
                        self.failed = true;
                        self.finish(false);
                    }
                    "token_count" => self.codex_usage(p, at),
                    _ => {}
                }
                self.mark(at);
            }
            Some("response_item") => {
                match what {
                    "function_call" | "custom_tool_call" | "local_shell_call" => {
                        let id = text(p, "call_id").unwrap_or_default();
                        self.call(id, text(p, "name").unwrap_or("shell"), &Self::codex_input(p), at);
                    }
                    "function_call_output" | "custom_tool_call_output" => {
                        let id = text(p, "call_id").unwrap_or_default();
                        self.calls.retain(|c| c.id != id);
                    }
                    _ => {}
                }
                self.mark(at);
            }
            _ => {}
        }
    }

    /// Codex writes the arguments of a call as text, sometimes with the command as a list of words.
    pub fn codex_input(p: &Value) -> Value {
        let mut input = text(p, "arguments").and_then(|a| serde_json::from_str::<Value>(a).ok()).unwrap_or_default();
        let command = input.get("command").or_else(|| input.get("cmd")).cloned();
        if let (Some(c), Some(fields)) = (command, input.as_object_mut()) {
            let line = match &c {
                Value::Array(words) => words.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "),
                other => other.as_str().unwrap_or_default().into(),
            };
            fields.insert("command".into(), line.into());
        }
        input
    }

    fn codex_usage(&mut self, p: &Value, at: Option<DateTime<Utc>>) {
        if let Some(new) = at.and_then(|at| Limits::from_codex(p, at.timestamp())) {
            self.limits = Some(new);
        }
        if let Some(last) = p.pointer("/info/last_token_usage") {
            self.context = number(last, "total_tokens");
            self.window = p.pointer("/info/model_context_window").and_then(Value::as_u64);
        }
        let Some(all) = p.pointer("/info/total_token_usage") else { return };
        // Here the input includes what came from the cache and what went into it.
        let (again, kept) = (number(all, "cached_input_tokens"), number(all, "cache_write_input_tokens"));
        let now = Request {
            fresh: number(all, "input_tokens").saturating_sub(again + kept),
            kept_short: kept,
            again,
            output: number(all, "output_tokens"),
            ..Default::default()
        };
        // Smaller totals are a new count.
        let old = if now.tokens() < self.codex_total.tokens() { Request::default() } else { self.codex_total };
        self.codex_total = now;
        self.spend(
            at,
            Request {
                fresh: now.fresh.saturating_sub(old.fresh),
                kept_short: now.kept_short.saturating_sub(old.kept_short),
                again: now.again.saturating_sub(old.again),
                output: now.output.saturating_sub(old.output),
                ..Default::default()
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn claude(lines: &[Value]) -> Transcript {
        let mut t = Transcript::default();
        let mut counted = Counted::default();
        lines.iter().for_each(|l| t.claude(l, &mut counted));
        t
    }

    fn says(id: &str, stop: &str, content: Value) -> Value {
        json!({"type": "assistant", "timestamp": "2026-12-23T01:00:05Z", "message": {"id": id, "model": "claude-opus-5-6",
            "stop_reason": stop, "content": content, "usage": {"input_tokens": 10, "cache_creation_input_tokens": 100,
            "cache_read_input_tokens": 1000, "output_tokens": 5, "cache_creation": {"ephemeral_1h_input_tokens": 60}}}})
    }

    fn person(content: Value) -> Value {
        json!({"type": "user", "timestamp": "2026-12-23T01:00:00Z", "message": {"content": content}})
    }

    #[test]
    fn a_conversation_gets_full_and_is_summed_up() {
        let answer = |again: u64| json!({"type": "assistant", "message": {"id": again.to_string(), "model": "claude-opus-5-6", "stop_reason": "end_turn", "content": [], "usage": {"input_tokens": 10, "cache_creation_input_tokens": 90, "cache_read_input_tokens": again, "output_tokens": 5}}});
        let summed = |how: &str| json!({"type": "system", "subtype": "compact_boundary", "compactMetadata": {"trigger": how, "preTokens": 367_000, "postTokens": 48_000}});
        let none = json!({"type": "assistant", "message": {"id": "x", "model": "<synthetic>", "stop_reason": "end_turn", "content": [], "usage": {"input_tokens": 0}}});
        let of = |lines: &[Value]| { let t = claude(lines); (t.context, t.summed_up_at) };
        assert_eq!(of(&[answer(900), none]), (1000, None));
        assert_eq!(of(&[answer(360_000), summed("manual")]), (48_000, None), "the person chose the moment");
        assert_eq!(of(&[answer(360_000), summed("auto")]), (48_000, Some(367_000)));
        assert_eq!(of(&[summed("auto"), answer(60_000)]), (60_100, Some(367_000)));
        let mut t = Transcript::default();
        t.codex(&json!({"type": "event_msg", "payload": {"type": "token_count", "info": {"last_token_usage": {"total_tokens": 170_222}, "model_context_window": 258_400}}}));
        assert_eq!((t.context, t.window), (170_222, Some(258_400)));
    }

    #[test]
    fn the_ball_goes_back_and_forth() {
        let ask = person(json!("do it"));
        let two = json!([{"type": "tool_use", "id": "a", "name": "Read", "input": {}}, {"type": "tool_use", "id": "b", "name": "Bash", "input": {"command": "npm  run\n test", "timeout": 300000}}]);
        let first = person(json!([{"type": "tool_result", "tool_use_id": "a"}]));
        let t = claude(&[ask.clone(), says("1", "tool_use", two), first]);
        assert_eq!((t.ball, t.calls.len()), (Ball::Agent, 1), "one of two results is there");
        assert_eq!((t.calls[0].detail.as_str(), t.calls[0].limit), ("npm run test", Some(300.0)));
        let end = says("2", "end_turn", json!([{"type": "text", "text": "Done."}]));
        let t = claude(&[ask.clone(), end.clone()]);
        assert_eq!((t.ball, t.answer.as_str(), t.stopped), (Ball::Person, "Done.", false));
        let t = claude(&[ask.clone(), person(json!([{"type": "text", "text": "[Request interrupted by user]"}]))]);
        assert_eq!((t.ball, t.stopped), (Ball::Person, true));
        let t = claude(&[ask, end, person(json!("<command-name>/cost</command-name>"))]);
        assert_eq!(t.ball, Ball::Person, "a command of the person starts no work");
    }

    #[test]
    fn the_step_at_work_is_known() {
        let call = |id: &str, tool: &str, input: Value| says(id, "tool_use", json!([{"type": "tool_use", "id": id, "name": tool, "input": input}]));
        let result = |id: &str, words: &str| person(json!([{"type": "tool_result", "tool_use_id": id, "content": words}]));
        let all = [
            person(json!("go")),
            call("a", "TaskCreate", json!({"subject": "Fix the login"})),
            result("a", "Task #1 created successfully: Fix the login"),
            call("b", "TaskUpdate", json!({"taskId": "1", "status": "in_progress"})),
            result("b", "Updated task #1 status"),
            person(json!("and now something else")),
        ];
        assert_eq!(claude(&all[..3]).plan.at_work(), None);
        assert_eq!(claude(&all[..5]).plan.at_work(), Some("Fix the login"));
        assert_eq!(claude(&all).plan.at_work(), None);
    }

    #[test]
    fn each_turn_counts_its_own_changes() {
        let mut result = person(json!([{"type": "tool_result", "tool_use_id": "a"}]));
        result["toolUseResult"] = json!({"filePath": "/u/App/a", "structuredPatch": [{"lines": ["+x"]}]});
        let end = says("2", "end_turn", json!([{"type": "text", "text": "Done."}]));
        let all = [person(json!("go")), result, end, person(json!("and now?"))];
        assert_eq!(claude(&all[..3]).changed.text(false), "1 file +1");
        assert_eq!(claude(&all).changed, Changes::default());
    }

    #[test]
    fn errors_end_the_turn_until_the_next_one() {
        let mut bad = says("1", "stop_sequence", json!([{"type": "text", "text": "API Error"}]));
        bad["isApiErrorMessage"] = json!(true);
        assert!(claude(&[person(json!("go")), bad.clone()]).failed);
        assert!(!claude(&[person(json!("go")), bad, person(json!("again"))]).failed);
    }

    #[test]
    fn a_chosen_title_goes_first() {
        let made = |t: &str| json!({"type": "ai-title", "aiTitle": t});
        let chosen = |t: &str| json!({"type": "custom-title", "customTitle": t});
        let title = |lines: &[Value]| claude(lines).title;
        assert_eq!(title(&[person(json!("hi"))]), "");
        assert_eq!(title(&[made("First"), made(" Fix\n the  login ")]), "Fix the login");
        assert_eq!(title(&[made("First"), chosen("Mine"), made("Second")]), "Mine");
        assert_eq!(title(&[chosen("Mine"), chosen("Better")]), "Better");
        assert_eq!(title(&[chosen("Mine"), chosen(""), made("Second")]), "Second");
    }

    #[test]
    fn an_answer_counts_once() {
        let mut counted = Counted::default();
        let line = says("same", "tool_use", json!([]));
        let (mut a, mut copy) = (Transcript::default(), Transcript::default());
        a.claude(&line, &mut counted);
        a.claude(&line, &mut counted);
        copy.claude(&line, &mut counted);
        let sum = a.total();
        assert_eq!((sum.fresh, sum.kept, sum.again, sum.output, sum.unpriced), (10, 100, 1000, 5, 0));
        assert_eq!(sum.tokens(), 1115);
        // 10 fresh, 40 short, 60 long, 1000 again, 5 out at 4 / 5 / 8 / 0.2 / 20 dollars per million
        assert!((sum.usd - 0.00102).abs() < 1e-9, "{}", sum.usd);
        assert_eq!(copy.total().tokens(), 0, "a fork repeats what was counted");
    }

    #[test]
    fn codex_turns_and_totals() {
        let ev = |kind: &str, p: Value| json!({"type": kind, "timestamp": "2026-12-23T01:00:00Z", "payload": p});
        let mut t = Transcript::default();
        let total = |i: u64, c: u64, o: u64| json!({"type": "token_count", "info": {"total_token_usage": {"input_tokens": i, "cached_input_tokens": c, "output_tokens": o}}});
        t.codex(&ev("session_meta", json!({"cwd": "/u/App", "source": "cli"})));
        t.codex(&ev("turn_context", json!({"model": "gpt-6.2-sol", "approval_policy": "on-request"})));
        t.codex(&ev("event_msg", json!({"type": "task_started"})));
        t.codex(&ev("response_item", json!({"type": "function_call", "name": "shell", "call_id": "x", "arguments": "{\"command\":[\"ls\",\"-la\"]}"})));
        assert_eq!((t.ball, t.calls[0].detail.as_str(), t.freedom, t.is_helper), (Ball::Agent, "ls -la", Freedom::Asks, false));
        t.codex(&ev("response_item", json!({"type": "function_call_output", "call_id": "x"})));
        t.codex(&ev("event_msg", total(100, 40, 10)));
        t.codex(&ev("event_msg", total(100, 40, 10)));
        t.codex(&ev("event_msg", total(300, 200, 30)));
        t.codex(&ev("event_msg", json!({"type": "item_completed", "item": {"type": "AgentMessage", "content": [{"type": "Text", "text": "soon"}]}})));
        assert_eq!(t.answer, "soon");
        t.codex(&ev("event_msg", json!({"type": "task_complete", "last_agent_message": "ok"})));
        let sum = t.total();
        assert_eq!((t.ball, t.calls.len(), t.answer.as_str()), (Ball::Person, 0, "ok"));
        assert_eq!((sum.fresh, sum.again, sum.output), (100, 200, 30));
    }

    #[test]
    fn codex_helpers_name_their_session() {
        let boss = |p: Value| {
            let mut t = Transcript::default();
            t.codex(&json!({"type": "session_meta", "timestamp": "2026-12-23T01:00:00Z", "payload": p}));
            t.works_for
        };
        let helper = json!({"subagent": {"other": "guardian"}});
        assert_eq!(boss(json!({"id": "c", "session_id": "a", "parent_thread_id": "b", "source": helper})), "a");
        assert_eq!(boss(json!({"id": "c", "parent_thread_id": "b", "source": helper})), "b");
        assert_eq!(boss(json!({"id": "c", "session_id": "a", "source": "cli"})), "", "a session of its own");
    }

    #[test]
    fn the_project_stays_when_the_agent_changes_folder() {
        let project = |stored: &str, folders: &[&str]| {
            let mut t = Transcript { stored_in: vec![stored.into(), "projects".into()], ..Default::default() };
            folders.iter().for_each(|f| t.move_to(f));
            t.project_folder
        };
        assert_eq!(project("-u-App-Dot", &["/u/App/Dot", "/u/App/Dot/app", "/tmp"]), "/u/App/Dot");
        assert_eq!(project("-u-App-Dot", &["/u/App/Dot/app/src"]), "/u/App/Dot", "a helper can start in a subfolder");
        assert_eq!(project("-u-App-Dot", &["/u/App/Old", "/u/App/Old/app", "/u/App/Dot"]), "/u/App/Dot", "renamed or moved");
        assert_eq!(project("-u-Downloads---", &["/u/Downloads/배포/안쪽", "/u/Downloads/배포"]), "/u/Downloads/배포");
        assert_eq!(project("23", &["/u/App/Dot", "/u/App/Dot/app"]), "/u/App/Dot", "Codex stores by date");
    }

    #[test]
    fn half_written_lines_wait_for_the_rest() {
        use std::io::Write;
        let path = std::env::temp_dir().join(format!("dotcrew-read-{}.jsonl", std::process::id()));
        let line = |id: &str, word: &str| says(id, "end_turn", json!([{"type": "text", "text": word}])).to_string();
        let (first, second) = (line("1", "하나"), line("2", "둘째"));
        let (head, tail) = second.as_bytes().split_at(second.find('째').unwrap() + 1); // inside a character
        let mut file = std::fs::File::create(&path).unwrap();
        let (mut t, mut counted) = (Transcript::default(), Counted::default());
        file.write_all(format!("{first}\n\nnot json\n").as_bytes()).unwrap();
        file.write_all(head).unwrap();
        for _ in 0..2 {
            t.catch_up(&path, false, &mut counted);
            assert_eq!((t.answer.as_str(), t.total().output), ("하나", 5));
        }
        file.write_all(tail).unwrap();
        file.write_all(b"\n").unwrap();
        t.catch_up(&path, false, &mut counted);
        std::fs::remove_file(&path).unwrap();
        assert_eq!((t.answer.as_str(), t.total().output), ("둘째", 10));
    }

    #[test]
    fn a_turn_that_was_ended_from_here_is_over() {
        let now = Utc::now();
        let at = |secs: i64| now + chrono::Duration::seconds(secs);
        let works = || Transcript { ball: Ball::Agent, turn_began: Some(at(-60)), last_at: Some(at(1)), ..Default::default() };
        let mut t = works();
        t.stopped_at(now);
        assert!(t.ball == Ball::Person && t.stopped, "the last words came right after it");
        for (mut t, why) in [(Transcript { last_at: Some(at(20)), ..works() }, "it went on"), (Transcript { turn_began: Some(at(1)), ..works() }, "another turn")] {
            t.stopped_at(now);
            assert!(t.ball == Ball::Agent && !t.stopped, "{why}");
        }
    }

    #[test]
    fn work_is_counted_once_and_by_day() {
        // Yesterday at noon: no midnight in between, and still one of the days that count.
        let start = (chrono::Local::now().date_naive() - chrono::Duration::days(1)).and_hms_opt(12, 0, 0).unwrap().and_local_timezone(chrono::Local).unwrap().with_timezone(&Utc);
        let at = |s: i64| (start + chrono::Duration::seconds(s)).to_rfc3339();
        let person = |s: i64| format!(r#"{{"type":"user","timestamp":"{}","message":{{"content":"go"}}}}"#, at(s));
        let agent = |s: i64, stop: &str| format!(r#"{{"type":"assistant","timestamp":"{}","message":{{"id":"m{s}","stop_reason":"{stop}","content":[]}}}}"#, at(s));
        let stopped = format!(r#"{{"type":"user","timestamp":"{}","message":{{"content":"[Request interrupted by user]"}}}}"#, at(640));
        let lines = [person(0), agent(10, "tool_use"), agent(30, "end_turn"), person(300), agent(305, "end_turn"), person(600), agent(620, "tool_use"), stopped];
        let file = std::env::temp_dir().join(format!("dotcrew-worked-{}.jsonl", std::process::id()));
        std::fs::write(&file, lines.join("\n") + "\n").unwrap();
        let mut counted = Counted::default();
        let (mut t, mut copy) = (Transcript::default(), Transcript::default());
        t.catch_up(&file, false, &mut counted);
        copy.catch_up(&file, false, &mut counted);
        std::fs::remove_file(&file).unwrap();
        // The time between a result and the next request is the person's.
        let yesterday = day(start);
        assert_eq!((t.done[&yesterday], t.worked[&yesterday].round(), t.worked.len()), (2, 75.0, 1), "a stopped turn is work, but no result");
        assert!(copy.done.is_empty() && copy.worked.is_empty(), "a copy of the session counts nothing");
    }
}
