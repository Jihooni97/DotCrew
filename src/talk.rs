//! Reads what was said in a session, for the page on which the person talks with it.
//!
//! The agents write all of it down. A long session takes hundreds of megabytes, most of them results of tools, so
//! only the end is read, and more of it when the person wants to see what was before. As long as the page is open a
//! thread of its own waits for what is new. Nothing is written, and nothing leaves the computer.

use crate::ask::Change;
use crate::todo::Plan;
use crate::turn::Kind;
use chrono::{DateTime, Local};
use serde_json::Value;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, SystemTime};

/// How much of the end is read at first. For more it is read again, four times as much each time.
const FIRST: u64 = 2 * 1024 * 1024;
/// At first it goes on by itself until so many words are there, but not further back than this.
const ENOUGH: usize = 12;
const FAR: u64 = 32 * 1024 * 1024;
/// So many words more each wish for more brings, however much has to be read for them.
const MORE: usize = 24;
/// What is older falls away, until the person asks for it.
const AT_MOST: usize = 600;
const LONGEST: usize = 40_000;
const PAUSE: Duration = Duration::from_millis(400);
/// So often within a pause for the words that are being written.
const LOOKS: u32 = 3;
/// Lines of one change, and changes of one stretch of work that are shown line by line.
const CHANGE_LINES: usize = 60;
const CHANGES: usize = 40;

/// One call of a tool.
#[derive(Clone, Debug, PartialEq)]
pub struct Deed {
    pub kind: Kind,
    /// The command, file or address, in one line.
    pub about: String,
    pub change: Option<Change>,
    /// The same as the `id` of its piece, if it stood alone.
    pub at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    /// The person stopped the turn.
    Stopped,
    /// The agent summed up what was before.
    SummedUp,
    Denied,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// The person's words, and how many pictures came with them.
    Mine(String, usize),
    Agents(String),
    /// What the agent did between its words.
    Did(Vec<Deed>),
    Note(Note),
    Error(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// Where it stands in the file. It stays the same when more is read.
    pub id: u64,
    /// When it was said, if that is known.
    pub when: Option<DateTime<Local>>,
    pub what: What,
}

impl Piece {
    /// Where its line begins in the file.
    pub fn at(&self) -> u64 {
        self.id / PARTS
    }
}

/// So many pieces of one line can be told apart.
const PARTS: u64 = 64;

/// All that was read, in its order.
#[derive(Default, Debug)]
pub struct Talk {
    pub pieces: Vec<Piece>,
    /// The steps that the agent has written down for its work.
    pub plan: Plan,
    /// Something was said before the first piece.
    pub more: bool,
    /// False until the end was read for the first time.
    pub ready: bool,
    /// The person wants to see what was before.
    wants_more: bool,
    /// What was before is being read.
    pub reads_more: bool,
    /// What the agent is writing now. The pieces have it once it is complete.
    pub live: Option<String>,
    /// Grows with every change.
    pub version: u64,
    /// Changes when it was read anew from further back.
    pub start: u64,
}

/// A talk that is on the screen. When it is dropped, the thread ends.
pub struct Open {
    talk: Arc<Mutex<Talk>>,
    /// Sessions inside of a Linux are only looked at when they have changed: more would keep it awake.
    changed: Arc<Mutex<Option<SystemTime>>>,
}

impl Open {
    /// `from` is a piece that has to be there from the start.
    pub fn new(key: &str, codex: bool, from: Option<u64>, ctx: egui::Context) -> Open {
        let talk = Arc::new(Mutex::new(Talk::default()));
        let changed = Arc::new(Mutex::new(None));
        let (to, seen, path) = (Arc::downgrade(&talk), changed.clone(), PathBuf::from(key));
        let careful = crate::wsl::is_inside(key);
        std::thread::spawn(move || follow(&path, codex, from, &to, &seen, careful, &ctx));
        Open { talk, changed }
    }

    #[cfg(debug_assertions)]
    pub fn demo(key: &str, lang: crate::settings::Lang) -> Open {
        let mut talk = demo(lang, key);
        talk.live = std::env::var("DOTCREW_LIVE").ok();
        Open { talk: Arc::new(Mutex::new(talk)), changed: Default::default() }
    }

    pub fn talk(&self) -> std::sync::MutexGuard<'_, Talk> {
        self.talk.lock().unwrap()
    }

    pub fn want_more(&self) {
        let mut talk = self.talk();
        (talk.wants_more, talk.reads_more) = (true, true);
    }

    /// When the session was changed last, as the list knows it.
    pub fn changed(&self, at: SystemTime) {
        *self.changed.lock().unwrap() = Some(at);
    }
}

fn follow(path: &Path, codex: bool, from: Option<u64>, to: &Weak<Mutex<Talk>>, changed: &Mutex<Option<SystemTime>>, careful: bool, ctx: &egui::Context) {
    let len = || std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    // Something from before it as well, so that the person sees what it was about.
    let mut span = from.map_or(FIRST, |id| len().saturating_sub(id / PARTS) + FIRST);
    let mut reader = Reader::new(len().saturating_sub(span), codex);
    let mut seen = None;
    let mut first = true;
    let mut live = crate::send::Live::of(&path.to_string_lossy()).filter(|_| !codex && !careful);
    let mut keep = if from.is_some() { usize::MAX } else { AT_MOST };
    loop {
        let stamp = *changed.lock().unwrap();
        let Some(talk) = to.upgrade() else { return };
        let more = std::mem::take(&mut talk.lock().unwrap().wants_more);
        let (mut enough, mut far) = (ENOUGH, FAR);
        if more && (reader.from > 0 || reader.cut) {
            (enough, far) = (reader.words() + MORE, u64::MAX);
            span = span.saturating_mul(4);
            keep = usize::MAX;
            reader = Reader::new(len().saturating_sub(span), codex);
            first = true;
        }
        if first || !careful || stamp != seen {
            seen = stamp;
            if len() < reader.to {
                // Written anew.
                reader = Reader::new(len().saturating_sub(span), codex);
                first = true;
            }
            let new = reader.read(path);
            // Mostly results of tools: go on until there is something to read.
            while first && reader.from > 0 && span < far && reader.words() < enough {
                span = span.saturating_mul(4);
                reader = Reader::new(len().saturating_sub(span), codex);
                reader.read(path);
            }
            // The steps were written down before all of this. Look further back for them, once.
            if reader.plan.torn && reader.from > 0 {
                let mut far = Reader { steps_only: true, ..Reader::new(len().saturating_sub(FAR), codex) };
                far.read(path);
                reader.plan = Plan { torn: false, ..far.plan };
            }
            if new || first {
                let mut talk = talk.lock().unwrap();
                if first {
                    talk.start += 1;
                }
                let left_out = reader.pieces.len().saturating_sub(keep);
                reader.pieces.drain(..left_out);
                reader.cut |= left_out > 0;
                talk.pieces.clone_from(&reader.pieces);
                talk.plan.clone_from(&reader.plan);
                talk.more = reader.from > 0 || reader.cut;
                (talk.ready, talk.version) = (true, talk.version + 1);
                talk.reads_more = false;
                first = false;
                // From here on only that much more may come.
                keep = keep.min(reader.pieces.len().max(AT_MOST) + AT_MOST);
                ctx.request_repaint();
            }
        }
        drop(talk);
        // Words that are being written come more often than whole paragraphs.
        for _ in 0..LOOKS {
            std::thread::sleep(PAUSE / LOOKS);
            let (Some(live), Some(talk)) = (&mut live, to.upgrade()) else { continue };
            let words = live.look();
            let mut talk = talk.lock().unwrap();
            let words = words.filter(|w| !is_there(&talk.pieces, w));
            if words != talk.live {
                talk.live = words;
                ctx.request_repaint();
            }
        }
    }
}

/// Whether the transcript already has what was being written.
fn is_there(pieces: &[Piece], words: &str) -> bool {
    let texts = pieces.iter().rev().take(6).filter_map(|p| match &p.what {
        What::Agents(text) => Some(text),
        _ => None,
    });
    texts.take(2).any(|t| t.trim_start().starts_with(words.trim()))
}

struct Reader {
    codex: bool,
    /// Only the words are wanted, and not what the agent did.
    quick: bool,
    /// Only the steps are wanted.
    steps_only: bool,
    plan: Plan,
    from: u64,
    to: u64,
    /// The first line is only the rest of one.
    torn: bool,
    /// Pieces at the start were left out.
    cut: bool,
    pieces: Vec<Piece>,
    /// Questions and plans that wait for the person. They are shown with the answer.
    open: Vec<(String, String)>,
}

/// Only what is needed to leave out the many entries that are not part of the talk, without reading them in full.
#[derive(serde::Deserialize)]
struct Head {
    #[serde(rename = "type", default)]
    kind: String,
}

fn text<'a>(v: &'a Value, at: &str) -> &'a str {
    v.pointer(at).and_then(Value::as_str).unwrap_or_default()
}

fn is(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool) == Some(true)
}

fn short(s: &str) -> String {
    match s.char_indices().nth(LONGEST) {
        Some((at, _)) => format!("{}…", &s[..at]),
        None => s.into(),
    }
}

/// What programs have added to the words of the person.
fn without_reminders(words: &str) -> String {
    let (mut out, mut rest) = (String::new(), words);
    while let Some(at) = rest.find("<system-reminder>") {
        let Some(end) = rest[at..].find("</system-reminder>") else { break };
        out.push_str(&rest[..at]);
        rest = &rest[at + end + "</system-reminder>".len()..];
    }
    out.push_str(rest);
    out.trim().into()
}

fn between<'a>(s: &'a str, tag: &str) -> Option<&'a str> {
    let from = s.find(&format!("<{tag}>"))? + tag.len() + 2;
    Some(s[from..from + s[from..].find(&format!("</{tag}>"))?].trim())
}

impl Reader {
    fn new(from: u64, codex: bool) -> Reader {
        Reader { codex, quick: false, steps_only: false, plan: Plan::default(), from, to: from, torn: from > 0, cut: false, pieces: vec![], open: vec![] }
    }

    fn words(&self) -> usize {
        self.pieces.iter().filter(|p| matches!(p.what, What::Mine(..) | What::Agents(_))).count()
    }

    /// Reads what was added. Says whether that has changed anything.
    fn read(&mut self, path: &Path) -> bool {
        self.read_with(path, &mut |_, _| {})
    }

    /// Shows every line to somebody else as well, with the `id` of its first piece.
    fn read_with(&mut self, path: &Path, also: &mut dyn FnMut(u64, &[u8])) -> bool {
        let Ok(mut file) = std::fs::File::open(path) else { return false };
        if file.metadata().map_or(true, |m| m.len() <= self.to) || file.seek(SeekFrom::Start(self.to)).is_err() {
            return false;
        }
        let mut lines = BufReader::with_capacity(1 << 16, file);
        let (mut line, mut new) = (Vec::new(), false);
        loop {
            line.clear();
            match lines.read_until(b'\n', &mut line) {
                Ok(n) if line.last() == Some(&b'\n') => {
                    let at = self.to;
                    self.to += n as u64;
                    if !std::mem::take(&mut self.torn) {
                        also(at * PARTS, &line);
                        new |= self.line(at, &line);
                    }
                }
                // A line that is still being written is read again next time.
                _ => return new,
            }
        }
    }

    fn line(&mut self, at: u64, line: &[u8]) -> bool {
        let wanted: &[&str] = if self.codex { &["event_msg", "response_item"] } else { &["user", "assistant", "system", "attachment"] };
        if !serde_json::from_slice::<Head>(line).is_ok_and(|h| wanted.contains(&h.kind.as_str())) {
            return false;
        }
        // Results of tools take most of the space, and nobody said them. Answers to questions are short.
        if (self.quick || self.steps_only) && line.len() > LONG_RESULT && holds(line, b"\"type\":\"tool_result\"") {
            return false;
        }
        let Ok(v) = serde_json::from_slice::<Value>(line) else { return false };
        let mut found = Vec::new();
        if self.codex { self.codex(&v, &mut found) } else { self.claude(&v, &mut found) }
        if self.steps_only {
            return false;
        }
        let new = !found.is_empty();
        let when = if new { crate::transcript::time(&v).map(|t| t.with_timezone(&Local)) } else { None };
        for (i, mut what) in found.into_iter().enumerate() {
            let id = at * PARTS + (i as u64).min(PARTS - 1);
            if let What::Did(all) = &mut what {
                all.iter_mut().for_each(|d| d.at = id);
            }
            self.add(id, when, what);
        }
        new
    }

    fn add(&mut self, id: u64, when: Option<DateTime<Local>>, what: What) {
        match (self.pieces.last_mut().map(|p| &mut p.what), what) {
            (Some(What::Did(all)), What::Did(more)) => {
                let full = all.iter().filter(|d| d.change.is_some()).count() >= CHANGES;
                all.extend(more.into_iter().map(|d| if full { Deed { change: None, ..d } } else { d }));
            }
            (Some(What::Agents(last)), What::Agents(again)) if self.codex && *last == again => {}
            (Some(What::Mine(last, _)), What::Mine(again, _)) if self.codex && *last == again => {}
            (_, what) => self.pieces.push(Piece { id, when, what }),
        }
    }

    fn claude(&mut self, v: &Value, found: &mut Vec<What>) {
        if is(v, "isSidechain") {
            return;
        }
        let none = vec![];
        let parts = v.pointer("/message/content").and_then(Value::as_array).unwrap_or(&none);
        match text(v, "/type") {
            "system" if text(v, "/subtype") == "compact_boundary" => found.push(What::Note(Note::SummedUp)),
            // Written while the agent was at work.
            "attachment" if text(v, "/attachment/type") == "queued_command" && text(v, "/attachment/commandMode") == "prompt" => {
                if let Some(prompt) = v.pointer("/attachment/prompt") {
                    self.person(prompt, v.pointer("/attachment/origin"), found);
                }
            }
            "assistant" if is(v, "isApiErrorMessage") => {
                found.extend(parts.iter().map(|p| text(p, "/text")).filter(|t| !t.is_empty()).map(|t| What::Error(short(t))));
            }
            "assistant" => {
                for part in parts {
                    match text(part, "/type") {
                        "text" if !text(part, "/text").trim().is_empty() => found.push(What::Agents(short(text(part, "/text").trim()))),
                        "tool_use" => {
                            let (tool, input) = (text(part, "/name"), &part["input"]);
                            let kind = Kind::of(tool);
                            if kind == Kind::Plan && !self.quick {
                                self.plan.take(tool, input, text(part, "/id"));
                            }
                            if matches!(kind, Kind::Question | Kind::Review) {
                                self.open.push((text(part, "/id").into(), text(input, "/plan").into()));
                                continue;
                            }
                            // It keeps its place in the count.
                            found.push(What::Did(if self.quick { vec![] } else { vec![Deed { about: about(input), change: change(tool, input), kind, at: 0 }] }));
                        }
                        _ => {}
                    }
                }
            }
            "user" if is(v, "isMeta") || is(v, "isCompactSummary") => {}
            "user" => {
                for part in parts.iter().filter(|p| text(p, "/type") == "tool_result") {
                    self.result(v, part, found);
                }
                if let Some(content) = v.pointer("/message/content") {
                    let before = found.len();
                    self.person(content, v.get("origin"), found);
                    if found[before..].iter().any(|w| matches!(w, What::Mine(..))) {
                        self.plan.next_turn();
                    }
                }
            }
            _ => {}
        }
    }

    /// The answer to a question or a plan, or that the person did not want something.
    fn result(&mut self, v: &Value, part: &Value, found: &mut Vec<What>) {
        let id = text(part, "/tool_use_id");
        let words = part["content"].as_str().unwrap_or_else(|| text(part, "/content/0/text"));
        self.plan.answered(id, words);
        let denied = is(part, "is_error") && (words.starts_with("The user doesn't want") || words.starts_with("Permission to use"));
        if let Some(i) = self.open.iter().position(|(open, _)| open == id) {
            let (_, plan) = self.open.remove(i);
            if !plan.trim().is_empty() {
                found.push(What::Agents(short(plan.trim())));
            }
            for (question, answer) in v.pointer("/toolUseResult/answers").and_then(Value::as_object).into_iter().flatten() {
                found.push(What::Agents(short(question)));
                found.push(What::Mine(short(answer.as_str().unwrap_or_default()), 0));
            }
        }
        if denied {
            found.push(What::Note(Note::Denied));
        }
    }

    fn person(&self, content: &Value, origin: Option<&Value>, found: &mut Vec<What>) {
        // What other programs and agents say has a mark of its own. Ours are the person's words.
        // A command that was sent from here has our name, but not that mark.
        let is_theirs = |o: &Value| text(o, "/kind") == "human" || is(o, "asUser");
        let ours = origin.is_some_and(|o| text(o, "/kind") == "plugin" && text(o, "/name") == "dotcrew" && !is(o, "asUser"));
        if origin.is_some_and(|o| !is_theirs(o)) && !ours {
            return;
        }
        let parts = content.as_array().map(Vec::as_slice).unwrap_or_default();
        let texts: Vec<&str> = content.as_str().into_iter().chain(parts.iter().filter(|p| text(p, "/type") == "text").map(|p| text(p, "/text"))).collect();
        let pictures = parts.iter().filter(|p| text(p, "/type") == "image").count();
        let words = without_reminders(&texts.join("\n"));
        if words.starts_with("[Request interrupted") {
            return found.push(What::Note(Note::Stopped));
        }
        if let Some(command) = between(&words, "command-name") {
            let more = between(&words, "command-args").unwrap_or_default();
            return found.push(What::Mine(short(format!("{command} {more}").trim()), 0));
        }
        if ours {
            return;
        }
        if let Some(command) = between(&words, "bash-input") {
            return found.push(What::Mine(short(&format!("! {command}")), 0));
        }
        let made = ["<local-command", "<command-", "<bash-", "<task-notification", "<agent-message", "Caveat:"];
        if made.iter().any(|m| words.starts_with(m)) || words.is_empty() && pictures == 0 {
            return;
        }
        found.push(What::Mine(short(&words), pictures));
    }

    fn codex(&mut self, v: &Value, found: &mut Vec<What>) {
        let p = &v["payload"];
        let say = |at: &str| Some(text(p, at).trim()).filter(|t| !t.is_empty()).map(short);
        match (text(v, "/type"), text(p, "/type")) {
            ("event_msg", "user_message") => {
                self.plan.next_turn();
                found.extend(say("/message").map(|t| What::Mine(t, 0)));
            }
            // The words of both sides since Codex 0.180.
            ("event_msg", "item_completed") => {
                let item = &p["item"];
                let words = crate::transcript::codex_words(item);
                match text(item, "/type") {
                    "UserMessage" => {
                        self.plan.next_turn();
                        let parts = item["content"].as_array().map(Vec::as_slice).unwrap_or_default();
                        let pictures = parts.iter().filter(|p| text(p, "/type").to_lowercase().contains("image")).count();
                        if !words.trim().is_empty() || pictures > 0 {
                            found.push(What::Mine(short(words.trim()), pictures));
                        }
                    }
                    "AgentMessage" if !words.trim().is_empty() => found.push(What::Agents(short(words.trim()))),
                    _ => {}
                }
            }
            ("event_msg", "agent_message") => found.extend(say("/message").map(What::Agents)),
            // Mostly the same once more, and then it is left out.
            ("event_msg", "task_complete") => found.extend(say("/last_agent_message").map(What::Agents)),
            ("event_msg", "turn_aborted") => found.push(What::Note(Note::Stopped)),
            ("event_msg", "error") => found.extend(say("/message").map(What::Error)),
            ("response_item", _) if self.quick => {}
            ("response_item", "function_call" | "custom_tool_call" | "local_shell_call") => {
                let input = crate::transcript::Transcript::codex_input(p);
                let tool = if text(p, "/name").is_empty() { "shell" } else { text(p, "/name") };
                if tool == "update_plan" {
                    self.plan.take(tool, &input, "");
                }
                let patch = if tool == "apply_patch" { change(tool, &serde_json::json!({ "command": text(p, "/input") })) } else { None };
                found.push(What::Did(vec![Deed { kind: Kind::of(tool), about: about(&input), change: patch, at: 0 }]));
            }
            _ => {}
        }
    }
}

/// Results of tools that are longer than this are not even looked at when only the words are wanted.
const LONG_RESULT: usize = 16 * 1024;

pub fn holds(line: &[u8], what: &[u8]) -> bool {
    line.windows(what.len()).any(|w| w == what)
}

/// Something that was said, for the search.
pub struct Said {
    /// The same as the `id` of its piece.
    pub id: u64,
    pub when: Option<DateTime<Local>>,
    pub mine: bool,
    pub text: String,
}

/// Everything that was said in a session. Reads the whole file.
pub fn all_words(path: &Path, codex: bool) -> Vec<Said> {
    Story::new(codex).read(path, &mut |_, _| {})
}

/// The whole talk with everything that is shown of it, for saving it. Reads the whole file.
pub fn whole(path: &Path, codex: bool) -> Vec<Piece> {
    let mut reader = Reader::new(0, codex);
    reader.read(path);
    reader.pieces
}

/// Reads what was said from the start of a file, and later what was added.
pub struct Story(Reader);

impl Story {
    pub fn new(codex: bool) -> Story {
        Story(Reader { quick: true, ..Reader::new(0, codex) })
    }

    pub fn read_until(&self) -> u64 {
        self.0.to
    }

    /// What was said since the last time. `also` gets every line, with the `id` of its first piece.
    pub fn read(&mut self, path: &Path, also: &mut dyn FnMut(u64, &[u8])) -> Vec<Said> {
        self.0.read_with(path, also);
        said(std::mem::take(&mut self.0.pieces))
    }
}

fn said(pieces: Vec<Piece>) -> Vec<Said> {
    let said = |p: Piece| match p.what {
        What::Mine(text, _) => Some(Said { id: p.id, when: p.when, mine: true, text }),
        What::Agents(text) => Some(Said { id: p.id, when: p.when, mine: false, text }),
        _ => None,
    };
    pieces.into_iter().filter_map(said).filter(|s| !s.text.is_empty()).collect()
}

fn about(input: &Value) -> String {
    crate::transcript::Call::line(input)
}

/// What a call changes, the start of it if that is long.
fn change(tool: &str, input: &Value) -> Option<Change> {
    let mut change = Change::of(tool, input)?;
    if change.lines.len() > CHANGE_LINES {
        // First of all what is different.
        let first = change.lines.iter().position(|l| l.0 != ' ').unwrap_or(0).saturating_sub(2);
        change.lines.drain(..first);
        change.lines.truncate(CHANGE_LINES);
        change.lines.push(('*', "…".into()));
    }
    Some(change)
}

/// "3번 살펴봄 · 파일 1개 고침 · 명령 2번"
pub fn sum_up(deeds: &[Deed], ko: bool) -> String {
    let count = |f: fn(&Kind) -> bool| deeds.iter().filter(|d| f(&d.kind)).count();
    let looked = count(|k| *k == Kind::Look);
    let commands = count(|k| *k == Kind::Command);
    let web = count(|k| *k == Kind::Web);
    let pages = count(|k| *k == Kind::Page);
    let uses = count(|k| *k == Kind::Browse);
    let helpers = count(|k| *k == Kind::Helper);
    let mut files: Vec<&str> = deeds.iter().filter(|d| d.kind == Kind::Change).map(|d| d.about.as_str()).collect();
    files.sort_unstable();
    files.dedup();
    let steps = count(|k| *k == Kind::Plan);
    let rest = deeds.len() - steps - looked - commands - web - pages - uses - helpers - count(|k| *k == Kind::Change);
    let words = [
        (looked, "#번 살펴봄", "look", "looks"),
        (files.len(), "파일 #개 고침", "file changed", "files changed"),
        (commands, "명령 #번", "command", "commands"),
        (web, "웹 #번", "web lookup", "web lookups"),
        (pages, "페이지 #개 엶", "page opened", "pages opened"),
        (uses, "페이지 #번 씀", "use of the page", "uses of the page"),
        (helpers, "도우미 #번", "helper call", "helper calls"),
        (steps, "할 일 정리 #번", "to-do update", "to-do updates"),
        (rest, "다른 도구 #번", "other tool", "other tools"),
    ];
    let part = |(n, k, one, many): &(usize, &str, &str, &str)| {
        if ko { k.replace('#', &n.to_string()) } else { format!("{n} {}", if *n == 1 { one } else { many }) }
    };
    words.iter().filter(|w| w.0 > 0).map(part).collect::<Vec<_>>().join(" · ")
}

/// A sample talk for pictures.
#[cfg(debug_assertions)]
fn demo(lang: crate::settings::Lang, key: &str) -> Talk {
    let t = |ko: &'static str, en: &'static str| crate::settings::tr(lang, ko, en).to_string();
    let deed = |kind, about: &str| Deed { kind, about: about.into(), change: None, at: 2 };
    let edit = serde_json::json!({"file_path": "src/refund.ts", "old_string": "  const amount = order.paid - fee;\n  if (amount < 0) throw new RefundError();\n  return amount;", "new_string": "  const amount = order.paid - fee;\n  if (amount <= 0) throw new RefundError();\n  return amount;"});
    let fix = Deed { kind: Kind::Change, about: "src/refund.ts".into(), change: change("Edit", &edit), at: 3 };
    let mut all = vec![
        What::Mine(t("환불 API에 테스트를 추가해줘. 금액이 0원일 때도 확인하고.", "Add tests for the refund API. Also check what happens when the amount is 0."), 0),
        What::Agents(t("먼저 환불 코드와 지금 있는 테스트를 볼게요.", "I will look at the refund code and the tests that are there first.")),
        What::Did(vec![deed(Kind::Look, "src/refund.ts"), deed(Kind::Look, "tests/refund.test.ts"), deed(Kind::Look, "src/orders.ts"), fix, deed(Kind::Command, "npm test -- refund"), deed(Kind::Command, "npm run lint")]),
        What::Agents(t(
            "0원 환불이 그대로 **통과되고 있었어요.** 막는 코드를 넣고 테스트를 4개 추가했어요.\n\n```diff\n- if (amount < 0) throw new RefundError();\n+ if (amount <= 0) throw new RefundError();\n```\n\n- 전체 환불과 부분 환불\n- 0원, 그리고 낸 돈보다 큰 금액\n\n모두 통과해요. `npm test`로 확인했어요.",
            "Refunds of 0 **went through.** I stopped that and added 4 tests.\n\n```diff\n- if (amount < 0) throw new RefundError();\n+ if (amount <= 0) throw new RefundError();\n```\n\n- Full and partial refunds\n- An amount of 0, and more than was paid\n\nAll of them pass with `npm test`.",
        )),
        What::Mine(t("좋아. 스테이징 DB에도 돌려봐.", "Good. Run it on the staging database as well."), 0),
    ];
    if key.starts_with("demo-blog") {
        all.extend([What::Note(Note::Stopped), What::Mine(t("아니다, 제목부터 정하자. 이 그림 느낌으로.", "No, let us find a title first. In the mood of this picture."), 1), What::Error("API Error: 529 overloaded".into())]);
    }
    if key.starts_with("demo-docs") {
        all.push(What::Agents(t(
            "파일 세 개를 고쳤어요.\n\n| 파일 | 바뀐 것 | 시험 |\n|---|---|--:|\n| `refund.ts` | 0원 환불을 막아요 | 4개 |\n| `orders.ts` | 수량을 곱해서 더해요 | 2개 |\n| `mail.ts` | 환불 메일을 보내요 | 1개 |\n\n남은 일은 두 가지예요.\n\n| 일 | 왜 | 어디 | 언제 |\n|---|---|---|---|\n| **문서 고치기** | 부분 환불이 빠져 있어서 고객이 어떻게 신청하는지 알 수 없어요 | [환불 안내](https://example.com/refunds) | 이번 주 |\n| 색인 추가 | 환불이 많아지면 목록이 느려져요 | `migrations/0043_refunds.sql` | 다음 배포<br>전까지 |",
            "I changed three files.\n\n| File | What is new | Tests |\n|---|---|--:|\n| `refund.ts` | Stops refunds of 0 | 4 |\n| `orders.ts` | Counts the items | 2 |\n| `mail.ts` | Sends a mail | 1 |\n\nTwo things are left.\n\n| Task | Why | Where | When |\n|---|---|---|---|\n| **Update the docs** | Partial refunds are missing, so customers cannot find out how to ask for one | [Refunds](https://example.com/refunds) | This week |\n| Add an index | The list gets slow with many refunds | `migrations/0043_refunds.sql` | Before the<br>next release |",
        )));
    }
    if key.starts_with("demo-payment-server-3") {
        all = vec![
            What::Mine(t("결제 테이블 마이그레이션을 스테이징에서 먼저 돌려줘.", "Run the migration of the payments table on staging first."), 0),
            What::Did(vec![deed(Kind::Look, "migrations/0042_payments.sql"), deed(Kind::Look, "package.json"), deed(Kind::Command, "npm run migrate -- --dry-run")]),
            What::Agents(t(
                "미리 돌려 보니 바뀌는 테이블은 두 개예요.\n\n- `payments`: 열 1개 추가\n- `refunds`: 색인 1개 추가\n\n지워지는 데이터는 없어요. 이제 스테이징에 돌릴게요.",
                "A dry run changes two tables.\n\n- `payments`: 1 new column\n- `refunds`: 1 new index\n\nNo data goes away. Now I will run it on staging.",
            )),
        ];
    }
    let mut plan = Plan::default();
    if key.starts_with("demo-mobile") || key.starts_with("demo-payment-server-7") {
        let step = |ko, en, status: &str| serde_json::json!({ "content": t(ko, en), "status": status });
        let items = [step("환불 코드와 테스트 살펴보기", "Look at the refund code and its tests", "completed"), step("0원 환불 막기", "Stop refunds of 0", "completed"), step("스테이징 DB에서 돌려 보기", "Run it on the staging database", "in_progress"), step("결과 정리하기", "Sum up the results", "pending")];
        let intro = t("스테이징에서도 0원 환불이 막히는지 확인할게요.", "I will check that refunds of 0 are stopped on staging as well.");
        plan.take("update_plan", &serde_json::json!({ "explanation": intro, "plan": items }), "");
    }
    let today = Local::now().date_naive();
    let pieces = all.into_iter().enumerate().map(|(i, what)| Piece { id: i as u64, when: today.and_hms_opt(14, 2 + i as u32 * 2, 0).and_then(|t| t.and_local_timezone(Local).earliest()), what }).collect();
    Talk { pieces, plan, more: true, ready: true, version: 1, ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn file(name: &str, lines: &[Value]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("dotcrew-talk-{name}-{}.jsonl", std::process::id()));
        std::fs::write(&path, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        path
    }

    fn read(name: &str, codex: bool, lines: &[Value]) -> Vec<What> {
        let path = file(name, lines);
        let mut reader = Reader::new(0, codex);
        reader.read(&path);
        std::fs::remove_file(path).unwrap();
        reader.pieces.into_iter().map(|p| p.what).collect()
    }

    fn user(content: Value) -> Value {
        json!({"type": "user", "message": {"content": content}})
    }

    fn agent(part: Value) -> Value {
        json!({"type": "assistant", "message": {"content": [part]}})
    }

    fn mine(words: &str) -> What {
        What::Mine(words.into(), 0)
    }

    #[test]
    fn only_what_the_person_and_the_agent_said_is_shown() {
        let from = |kind: Value| json!({"type": "user", "origin": kind, "message": {"content": "hi"}});
        let talk = read("said", false, &[
            json!({"type": "mode", "mode": "x"}),
            user(json!("<system-reminder>secret</system-reminder> 고쳐줘")),
            from(json!({"kind": "plugin", "name": "dotcrew", "asUser": true})),
            from(json!({"kind": "peer"})),
            user(json!("<task-notification>x</task-notification>")),
            user(json!("<command-name>/model</command-name>\n<command-args>opus</command-args>")),
            user(json!("<local-command-stdout>ok</local-command-stdout>")),
            json!({"type": "user", "isMeta": true, "message": {"content": "meta"}}),
            json!({"type": "user", "isSidechain": true, "message": {"content": "helper"}}),
            json!({"type": "attachment", "attachment": {"type": "queued_command", "commandMode": "prompt", "origin": {"kind": "human"}, "prompt": "그리고 이것도"}}),
            json!({"type": "attachment", "attachment": {"type": "queued_command", "commandMode": "task-notification", "prompt": "<task-notification>"}}),
            user(json!([{"type": "text", "text": "look"}, {"type": "image", "source": {}}])),
            agent(json!({"type": "thinking", "thinking": "hmm"})),
            agent(json!({"type": "text", "text": "Done.\n"})),
            json!({"type": "system", "subtype": "compact_boundary"}),
            json!({"type": "assistant", "isApiErrorMessage": true, "message": {"content": [{"type": "text", "text": "API Error"}]}}),
            user(json!([{"type": "text", "text": "[Request interrupted by user]"}])),
        ]);
        assert_eq!(talk, [
            mine("고쳐줘"), mine("hi"), mine("/model opus"), mine("그리고 이것도"), What::Mine("look".into(), 1), What::Agents("Done.".into()),
            What::Note(Note::SummedUp), What::Error("API Error".into()), What::Note(Note::Stopped),
        ]);
    }

    #[test]
    fn a_command_that_was_sent_from_here_is_shown() {
        let ours = json!({"kind": "plugin", "name": "dotcrew"});
        let line = |origin: &Value, words: &str| json!({"type": "user", "origin": origin, "message": {"role": "user", "content": words}});
        let command = "<command-message>greet</command-message>\n<command-name>/greet</command-name>\n<command-args>Bob</command-args>";
        let other = json!({"kind": "plugin", "name": "other"});
        assert_eq!(read("command", false, &[line(&ours, command), line(&ours, "not theirs"), line(&other, command)]), [mine("/greet Bob")]);
    }

    #[test]
    fn what_is_being_written_makes_room_for_the_transcript() {
        let piece = |text: &str| Piece { id: 1, when: None, what: What::Agents(text.into()) };
        assert!(is_there(&[piece("All of it.")], "All of ") && !is_there(&[piece("All")], "All of it") && !is_there(&[], "a"));
    }

    #[test]
    fn work_between_words_is_put_together() {
        let call = |id: &str, tool: &str, input: Value| agent(json!({"type": "tool_use", "id": id, "name": tool, "input": input}));
        let result = |id: &str| user(json!([{"type": "tool_result", "tool_use_id": id, "content": "x"}]));
        let talk = read("did", false, &[
            call("1", "Read", json!({"file_path": "a.rs"})),
            result("1"),
            call("2", "Edit", json!({"file_path": "a.rs", "old_string": "a\nb", "new_string": "a\nc"})),
            call("3", "Edit", json!({"file_path": "a.rs", "old_string": "x", "new_string": "y"})),
            call("4", "Bash", json!({"command": "cargo test"})),
            user(json!([{"type": "tool_result", "tool_use_id": "4", "is_error": true, "content": "The user doesn't want to proceed with this tool use."}])),
            call("5", "AskUserQuestion", json!({"questions": []})),
            json!({"type": "user", "toolUseResult": {"answers": {"Which one?": "B"}}, "message": {"content": [{"type": "tool_result", "tool_use_id": "5", "content": "ok"}]}}),
            call("6", "ExitPlanMode", json!({"plan": "# Plan"})),
        ]);
        let What::Did(deeds) = &talk[0] else { panic!("{talk:?}") };
        assert_eq!(deeds.len(), 4);
        assert_eq!(deeds[1].change.as_ref().unwrap().lines, [(' ', "a".to_string()), ('-', "b".into()), ('+', "c".into())]);
        assert_eq!(sum_up(deeds, true), "1번 살펴봄 · 파일 1개 고침 · 명령 1번");
        assert_eq!(sum_up(deeds, false), "1 look · 1 file changed · 1 command");
        // The plan still waits, so it is not part of the talk yet.
        assert_eq!(talk[1..], [What::Note(Note::Denied), What::Agents("Which one?".into()), mine("B")]);
    }

    #[test]
    fn codex_talks_in_its_own_way() {
        let event = |p: Value| json!({"type": "event_msg", "payload": p});
        let talk = read("codex", true, &[
            event(json!({"type": "user_message", "message": "fix it"})),
            json!({"type": "response_item", "payload": {"type": "function_call", "name": "shell", "arguments": "{\"command\":[\"ls\",\"-l\"]}"}}),
            json!({"type": "response_item", "payload": {"type": "custom_tool_call", "name": "apply_patch", "input": "*** Begin Patch\n+new"}}),
            event(json!({"type": "agent_message", "message": "Fixed"})),
            event(json!({"type": "task_complete", "last_agent_message": "Fixed"})),
            event(json!({"type": "turn_aborted"})),
        ]);
        let What::Did(deeds) = &talk[1] else { panic!("{talk:?}") };
        assert_eq!((deeds[0].about.as_str(), deeds[1].change.as_ref().unwrap().lines.len()), ("ls -l", 2));
        assert_eq!((&talk[0], &talk[2..]), (&mine("fix it"), &[What::Agents("Fixed".into()), What::Note(Note::Stopped)][..]));
    }

    /// Since 0.180 the words of both sides stand in items, and the last answer once more at the end of the turn.
    #[test]
    fn codex_notes_what_was_said_as_items() {
        let item = |item: Value| json!({"type": "event_msg", "payload": {"type": "item_completed", "item": item}});
        let talk = read("codex-items", true, &[
            item(json!({"type": "UserMessage", "client_id": "dotcrew-1", "content": [{"type": "text", "text": "fix it"}, {"type": "local_image", "path": "/a.png"}]})),
            item(json!({"type": "Reasoning", "content": [{"type": "text", "text": "hm"}]})),
            item(json!({"type": "AgentMessage", "phase": "commentary", "content": [{"type": "Text", "text": "I look"}]})),
            item(json!({"type": "AgentMessage", "phase": "final_answer", "content": [{"type": "Text", "text": "Fixed"}]})),
            json!({"type": "event_msg", "payload": {"type": "task_complete", "last_agent_message": "Fixed"}}),
        ]);
        assert_eq!(talk, [What::Mine("fix it".into(), 1), What::Agents("I look".into()), What::Agents("Fixed".into())]);
    }

    /// Results of tools can take megabytes, and what was said stands between them.
    #[test]
    fn more_goes_back_to_what_was_said() {
        let big = "x".repeat(700_000);
        let lines: Vec<Value> = (0..80).flat_map(|i| [user(json!(format!("word {i}"))), json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "1", "content": big}]}})]).collect();
        let path = file("back", &lines);
        let open = Open::new(&path.to_string_lossy(), false, None, egui::Context::default());
        let wait = |start: u64| {
            for _ in 0..600 {
                if open.talk().start > start {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let talk = open.talk();
            assert!(talk.start > start && !talk.reads_more);
            (talk.start, talk.pieces.len(), talk.more)
        };
        let (start, few, more) = wait(0);
        assert!(few >= ENOUGH && more, "{few}");
        open.want_more();
        let (_, many, _) = wait(start);
        assert!(many >= few + MORE, "{few} {many}");
        drop(open);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn it_knows_when_something_was_said() {
        let path = file("when", &[json!({"type": "user", "timestamp": "2026-12-23T01:00:00Z", "message": {"content": "hi"}}), user(json!("no time"))]);
        let mut reader = Reader::new(0, false);
        reader.read(&path);
        std::fs::remove_file(path).unwrap();
        assert_eq!(reader.pieces.iter().map(|p| p.when.map(|w| w.timestamp())).collect::<Vec<_>>(), [Some(1_797_987_600), None]);
    }

    #[test]
    fn more_is_read_from_where_it_stopped() {
        let path = file("more", &[user(json!("one")), user(json!("two"))]);
        let len = std::fs::metadata(&path).unwrap().len();
        let mut whole = Reader::new(0, false);
        assert!(whole.read(&path) && !whole.read(&path));
        // From the middle of the first line on.
        let mut end = Reader::new(9, false);
        end.read(&path);
        assert_eq!(end.pieces, whole.pieces[1..]);
        let mut text = std::fs::read_to_string(&path).unwrap();
        text += &user(json!("three")).to_string();
        std::fs::write(&path, &text).unwrap();
        assert!(!whole.read(&path) && whole.to == len, "a line that is still being written waits");
        std::fs::write(&path, text + "\n").unwrap();
        assert!(whole.read(&path));
        assert_eq!(whole.pieces.last().unwrap().what, mine("three"));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn the_search_and_the_talk_agree_on_the_places() {
        let long = "x".repeat(LONG_RESULT);
        let lines = [
            user(json!("고쳐줘")),
            agent(json!({"type": "tool_use", "id": "1", "name": "Bash", "input": {"command": "ls"}})),
            json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "1", "content": long}]}}),
            json!({"type": "assistant", "message": {"content": [
                {"type": "text", "text": "첫째"}, {"type": "tool_use", "id": "2", "name": "Bash", "input": {"command": "ls"}}, {"type": "text", "text": "둘째"},
            ]}}),
            user(json!(format!("긴 말 {long} \"type\":\"tool_result\""))),
        ];
        let path = file("places", &lines);
        let said = all_words(&path, false);
        let mut whole = Reader::new(0, false);
        whole.read(&path);
        std::fs::remove_file(path).unwrap();
        assert_eq!(said.iter().map(|s| s.mine).collect::<Vec<_>>(), [true, false, false, true]);
        for s in &said {
            let there = whole.pieces.iter().find(|p| p.id == s.id).map(|p| &p.what);
            assert!(matches!(there, Some(What::Mine(t, _) | What::Agents(t)) if *t == s.text), "{}", s.text.chars().take(20).collect::<String>());
        }
    }

    /// How long the real files take. `cargo test --release -- --ignored how_long`
    #[test]
    #[ignore]
    fn how_long_the_real_files_take() {
        let all = crate::past::list(&dirs::home_dir().unwrap(), true);
        let (mut texts, mut bytes, t0) = (0, 0, std::time::Instant::now());
        for p in &all {
            let t = std::time::Instant::now();
            let said = all_words(Path::new(&p.key), p.agent == crate::monitor::Agent::Codex);
            texts += said.len();
            bytes += said.iter().map(|s| s.text.len()).sum::<usize>();
            let len = std::fs::metadata(&p.key).unwrap().len();
            if len > 50_000_000 {
                let quick = t.elapsed();
                let t = std::time::Instant::now();
                let mut whole = Reader::new(0, false);
                whole.read(Path::new(&p.key));
                println!("{} MB: words {:?}, everything {:?}, {} words, {} pieces", len >> 20, quick, t.elapsed(), said.len(), whole.pieces.len());
            }
        }
        println!("{} sessions, {texts} texts, {bytes} bytes, {:?}", all.len(), t0.elapsed());
    }
}
