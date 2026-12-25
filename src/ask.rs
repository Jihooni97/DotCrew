//! Lets the person answer Claude Code's permission questions in DotCrew. Only when they ask for it.
//!
//! Claude Code starts `DotCrew --ask` when it needs a permission (a documented "PermissionRequest" hook)
//! and shows its own question at the same time. That process lays the request into a folder that only this
//! person can read and waits. The app shows it word for word; a click lays the answer next to it. Without
//! an answer nothing is said, and the question in the terminal stays as it is. Nothing is ever allowed for
//! later, and nothing without a click.

use crate::monitor::Session;
use crate::settings::data_dir;
use crate::transcript::Call;
use crate::turn::{Kind, Status};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Written again and again by the app while it takes questions.
const OPEN: &str = "open";
const OPEN_FOR: Duration = Duration::from_secs(20);
/// A waiting process touches its request this often. One that was not touched for long is nobody's.
const TOUCH: Duration = Duration::from_secs(2);
const ALIVE_FOR: Duration = Duration::from_secs(12);
/// Both sides look several times a second. After a gap like this one the computer was asleep.
const ASLEEP: Duration = Duration::from_secs(5);
/// Shorter than the time limit in Claude Code's settings.
const WAIT_AT_MOST: Duration = Duration::from_secs(55 * 60);
pub const TIME_LIMIT: u64 = 3600;
/// How much of the end of a transcript is searched for the call.
const TAIL: u64 = 2 << 20;
/// An answered session counts as working until its transcript goes on.
const ANSWERED_FOR: Duration = Duration::from_secs(8);
/// Longer texts are only shown in the window.
const CARD_LINES: usize = 6;
const CARD_COLUMNS: usize = 36;
/// Larger letters than those of a command.
const LABEL_COLUMNS: usize = 30;
/// After something on screen has moved, a click may have been meant for what was there before.
pub const CALM: Duration = Duration::from_millis(800);

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Ask {
    pub id: String,
    /// The transcript that the call is in, and that of the session.
    pub transcript: String,
    pub session: String,
    pub tool: String,
    pub input: Value,
    pub at: DateTime<Utc>,
    /// The call in the transcript. Found by the app.
    #[serde(skip)]
    pub call: String,
}

/// What the person has clicked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Said {
    Allow,
    Deny,
    /// This option of a question, by its number.
    Pick(usize),
}

/// A question with some answers to pick one from.
#[derive(PartialEq, Eq, Debug)]
pub struct Choice {
    pub question: String,
    /// What each says, and Claude's words about it.
    pub options: Vec<(String, String)>,
}

/// What a waiting process answers to Claude Code.
#[derive(Serialize, Deserialize)]
struct Answer {
    allow: bool,
    /// The number of the picked option. An older process that still waits during an update knows only `allow`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pick: Option<usize>,
    /// The request once more, so that an answer never fits another one.
    to: Ask,
}

impl Answer {
    fn new(said: &Said, to: Ask) -> Answer {
        Answer { allow: *said == Said::Allow, pick: if let Said::Pick(i) = said { Some(*i) } else { None }, to }
    }

    fn said(&self) -> Said {
        match self.pick {
            Some(i) => Said::Pick(i),
            None if self.allow => Said::Allow,
            None => Said::Deny,
        }
    }
}

fn folder() -> PathBuf {
    data_dir().join("asks")
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().into()
}

impl Ask {
    /// The whole request as text. Nothing is left out, and signs that cannot be seen are written out.
    pub fn full(&self) -> String {
        let part = |key: &str| text(&self.input, key);
        let known = |keys: &[&str]| self.input.as_object().is_some_and(|o| o.keys().all(|k| keys.contains(&k.as_str())));
        let all = match self.tool.as_str() {
            "Bash" | "PowerShell" if known(&["command", "description", "timeout"]) && !part("command").is_empty() => part("command"),
            "WebFetch" if known(&["url", "prompt"]) => part("url"),
            "WebSearch" if known(&["query"]) => part("query"),
            "Edit" if known(&["file_path", "old_string", "new_string", "replace_all"]) => {
                let marked = |sign: &str, s: String| s.lines().map(|l| format!("{sign} {l}\n")).collect::<String>();
                let every = if self.input.get("replace_all") == Some(&Value::Bool(true)) { " (replace_all)" } else { "" };
                format!("{}{every}\n{}{}", part("file_path"), marked("-", part("old_string")), marked("+", part("new_string")))
            }
            "Write" if known(&["file_path", "content"]) => format!("{}\n{}", part("file_path"), part("content")),
            tool => format!("{tool}\n{}", serde_json::to_string_pretty(&self.input).unwrap_or_default()),
        };
        visible(all.trim_end())
    }

    /// The question, if this is one that a click can answer: a single one, with one answer to pick, and nothing
    /// about it that DotCrew does not know how to show. The others stay in the terminal.
    pub fn choice(&self) -> Option<Choice> {
        let has_only = |v: &Value, keys: &[&str]| v.as_object().is_some_and(|o| o.keys().all(|k| keys.contains(&k.as_str())));
        if self.tool != "AskUserQuestion" || !has_only(&self.input, &["questions"]) {
            return None;
        }
        let [asked] = self.input.get("questions")?.as_array()?.as_slice() else { return None };
        if !has_only(asked, &["question", "header", "options", "multiSelect"]) || asked.get("multiSelect").is_some_and(|m| *m != Value::Bool(false)) {
            return None;
        }
        let options = asked.get("options")?.as_array()?;
        let known = options.iter().all(|o| has_only(o, &["label", "description"]) && !text(o, "label").trim().is_empty());
        let different = options.iter().map(|o| text(o, "label")).collect::<HashSet<_>>().len() == options.len();
        let question = visible(text(asked, "question").trim());
        (known && different && (2..=6).contains(&options.len()) && !question.is_empty())
            .then(|| Choice { question, options: options.iter().map(|o| (visible(&text(o, "label")), visible(&text(o, "description")).replace('\n', " "))).collect() })
    }

    /// The question in lines for the small card. `None` if it has too much to read.
    pub fn short_choice(&self) -> Option<(Vec<String>, Vec<(String, String)>)> {
        let choice = self.choice()?;
        let lines = wrap(&choice.question, CARD_COLUMNS);
        (lines.len() <= CARD_LINES && choice.options.iter().all(|(label, _)| wrap(label, LABEL_COLUMNS).len() == 1)).then_some((lines, choice.options))
    }

    /// Claude's own words about it. Not a description to rely on, so it stands apart.
    pub fn reason(&self) -> String {
        visible(&text(&self.input, "description")).replace('\n', " ")
    }

    /// The lines for the small card: `None` if the person had better take a closer look.
    pub fn short(&self) -> Option<Vec<String>> {
        let simple = matches!(self.tool.as_str(), "Bash" | "PowerShell" | "WebFetch" | "WebSearch");
        let lines = wrap(&self.full(), CARD_COLUMNS);
        (simple && lines.len() <= CARD_LINES && !self.is_risky()).then_some(lines)
    }

    /// Whether it looks like something that is hard to undo. This list is no protection: it only decides
    /// that the small card is not the place to allow it.
    pub fn is_risky(&self) -> bool {
        if !matches!(self.tool.as_str(), "Bash" | "PowerShell") {
            return false;
        }
        let command = self.full().to_lowercase();
        let words: Vec<&str> = command.split(|c: char| c.is_whitespace() || ";|&()`'\"$/\\{}<>".contains(c)).filter(|w| !w.is_empty()).collect();
        const WORDS: [&str; 26] = [
            "rm", "rmdir", "unlink", "shred", "dd", "mkfs", "diskutil", "format", "del", "erase", "rd", "remove-item", "clear-content", "sudo", "doas", "runas",
            "chmod", "chown", "kill", "killall", "pkill", "shutdown", "eval", "iex", "invoke-expression", "truncate",
        ];
        const PARTS: [&str; 17] = [
            "--force", " -f", "--hard", "git clean", "git push", "git checkout", "git restore", "-delete", "drop ", "delete ", "| sh", "| bash", "|sh", "|bash", "| zsh", "publish", "<u+",
        ];
        words.iter().any(|w| WORDS.contains(w)) || PARTS.iter().any(|p| command.contains(p))
    }

    fn matches(&self, call: &Value) -> bool {
        call.get("name").and_then(Value::as_str) == Some(&self.tool) && call.get("input") == Some(&self.input)
    }
}

/// Signs that show nothing, or that turn the order of the others around, are written as their number.
fn visible(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\n' => out.push(c),
            '\t' => out.push_str("    "),
            '\u{AD}' | '\u{A0}' | '\u{34F}' | '\u{61C}' | '\u{115F}' | '\u{1160}' | '\u{1680}' | '\u{17B4}' | '\u{17B5}' | '\u{180B}'..='\u{180F}'
            | '\u{2000}'..='\u{200F}' | '\u{2028}'..='\u{202F}' | '\u{205F}'..='\u{206F}' | '\u{2800}' | '\u{3000}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFFB}' | '\u{E0000}'..='\u{E0FFF}' => out.push_str(&format!("<U+{:04X}>", c as u32)),
            c if c.is_control() => out.push_str(&format!("<U+{:04X}>", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Lines of at most this many columns, broken after a space where there is one. Every sign stays.
fn wrap(s: &str, columns: usize) -> Vec<String> {
    // Letters from other fonts can be wider.
    let wide = |s: &str| s.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum::<usize>();
    let mut out = Vec::new();
    for line in s.split('\n') {
        let mut now = String::new();
        for word in line.split_inclusive(' ') {
            // A space at the end of a line may stand over.
            if !now.is_empty() && wide(&now) + wide(word.trim_end()) > columns {
                out.push(std::mem::take(&mut now));
            }
            for c in word.chars() {
                if c != ' ' && wide(&now) + wide(c.encode_utf8(&mut [0; 4])) > columns {
                    out.push(std::mem::take(&mut now));
                }
                now.push(c);
            }
        }
        out.push(now);
    }
    out
}

/// Whether somebody sits in front of this session. A script must not wait for a click.
fn is_attended(attended: Option<&str>, started_from: Option<&str>) -> bool {
    match attended {
        Some(a) => a == "1",
        None => started_from.is_some_and(|f| !f.is_empty() && !f.starts_with("sdk")),
    }
}

/// The request that Claude Code hands over, if it is one that a click can answer.
fn read(input: &str, id: String) -> Option<Ask> {
    let v: Value = serde_json::from_str(input).ok()?;
    let tool = text(&v, "tool_name");
    if text(&v, "hook_event_name") != "PermissionRequest" || tool.is_empty() {
        return None;
    }
    let session = text(&v, "transcript_path");
    let helper = v.get("agent_id").and_then(Value::as_str).map(|a| Path::new(&session).with_extension("").join("subagents").join(format!("agent-{a}.jsonl")));
    let transcript = helper.filter(|h| h.is_file()).map_or_else(|| session.clone(), |h| h.to_string_lossy().into());
    let ask = Ask { id, transcript, session, tool, input: v.get("tool_input")?.clone(), at: Utc::now(), call: String::new() };
    // These want more than a yes or no.
    let is_plain = !matches!(ask.tool.as_str(), "AskUserQuestion" | "ExitPlanMode");
    (is_plain || ask.choice().is_some()).then_some(ask)
}

fn age(file: &Path) -> Option<Duration> {
    let at = std::fs::metadata(file).ok()?.modified().ok()?;
    Some(SystemTime::now().duration_since(at).unwrap_or_default())
}

/// Only this person may read it, and nobody sees half of it.
fn put(file: &Path, content: &str) -> std::io::Result<()> {
    use std::io::Write;
    let new = file.with_extension(format!("new-{}", std::process::id()));
    let mut how = std::fs::OpenOptions::new();
    how.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
    how.open(&new)?.write_all(content.as_bytes())?;
    std::fs::rename(&new, file)
}

/// While the computer sleeps, neither side can touch its file. After waking up, each gives the other time.
struct Naps {
    seen: SystemTime,
    woke: Option<Instant>,
}

impl Naps {
    fn new() -> Naps {
        Naps { seen: SystemTime::now(), woke: None }
    }

    /// Call each time around. True for a while after the computer woke up.
    fn just_woke(&mut self, for_long: Duration) -> bool {
        let now = SystemTime::now();
        if now.duration_since(self.seen).is_ok_and(|gap| gap > ASLEEP) {
            self.woke = Some(Instant::now());
        }
        self.seen = now;
        self.woke.is_some_and(|w| w.elapsed() < for_long)
    }
}

fn touch(file: &Path) -> std::io::Result<()> {
    std::fs::OpenOptions::new().write(true).open(file)?.set_modified(SystemTime::now())
}

/// What Claude Code reads as an answer. `None` if it does not fit the request.
fn reply(ask: &Ask, said: &Said) -> Option<String> {
    let decision = match (said, ask.choice()) {
        (Said::Pick(i), Some(_)) => {
            // As Claude wrote it, not as it is shown.
            let of = |path: &str| ask.input.pointer(path)?.as_str().map(String::from);
            let answers = json!({of("/questions/0/question")?: of(&format!("/questions/0/options/{i}/label"))?});
            json!({"behavior": "allow", "updatedInput": {"questions": ask.input.get("questions")?, "answers": answers}})
        }
        (Said::Allow, None) => json!({"behavior": "allow"}),
        (Said::Deny, None) => json!({"behavior": "deny", "message": "The user denied this in DotCrew."}),
        _ => return None,
    };
    Some(json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": decision}}).to_string())
}

/// `DotCrew --ask`: waits for a click in the app. `None` leaves the question to Claude Code.
pub fn wait(input: &str) -> Option<String> {
    let var = |name: &str| std::env::var(name).ok();
    if !is_attended(var("CLAUDE_CODE_SESSION_ATTENDED").as_deref(), var("CLAUDE_CODE_ENTRYPOINT").as_deref()) {
        return None;
    }
    let claude = var("CLAUDE_PID").and_then(|p| p.parse().ok());
    wait_in(&folder(), input, claude)
}

fn wait_in(dir: &Path, input: &str, claude: Option<u32>) -> Option<String> {
    let is_open = || age(&dir.join(OPEN)).is_some_and(|a| a < OPEN_FOR);
    if !is_open() {
        return None;
    }
    let id = format!("{}-{}", Utc::now().timestamp_millis(), std::process::id());
    let ask = read(input, id)?;
    let (request, answer) = (dir.join(format!("{}.json", ask.id)), dir.join(format!("{}.answer", ask.id)));
    put(&request, &serde_json::to_string(&ask).ok()?).ok()?;
    let (began, mut touched) = (Instant::now(), Instant::now());
    let mut found = None;
    let mut naps = Naps::new();
    // Without the request the app has taken it back: the person has answered elsewhere.
    while found.is_none() && request.exists() && (naps.just_woke(OPEN_FOR) || is_open()) && began.elapsed() < WAIT_AT_MOST {
        std::thread::sleep(Duration::from_millis(120));
        if touched.elapsed() > TOUCH {
            touched = Instant::now();
            let _ = touch(&request);
            if claude.is_some_and(|p| !runs(p)) {
                break;
            }
        }
        found = std::fs::read_to_string(&answer).ok().and_then(|a| serde_json::from_str::<Answer>(&a).ok());
    }
    let _ = std::fs::remove_file(&request);
    let _ = std::fs::remove_file(&answer);
    found.filter(|a| a.to == ask).and_then(|a| reply(&ask, &a.said()))
}

fn runs(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let (mut sys, pid) = (System::new(), Pid::from_u32(pid));
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing());
    sys.process(pid).is_some()
}

/// Where the app follows a request in its transcript.
struct Followed {
    ask: Ask,
    read_to: u64,
    /// Somebody has answered, here or there.
    over: bool,
}

/// The app's side: takes the requests, and gives them back when they are answered elsewhere.
pub struct Desk {
    dir: PathBuf,
    naps: Naps,
    all: HashMap<String, Followed>,
}

impl Desk {
    pub fn new() -> Desk {
        Desk::at(folder())
    }

    fn at(dir: PathBuf) -> Desk {
        Desk { dir, naps: Naps::new(), all: HashMap::new() }
    }

    /// Call several times a second. Returns the open requests, oldest first.
    pub fn look(&mut self) -> Vec<Ask> {
        if let Err(e) = self.open() {
            eprintln!("cannot take questions: {e}");
            return vec![];
        }
        let just_woke = self.naps.just_woke(ALIVE_FOR);
        let mut there = HashSet::new();
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name == OPEN {
                continue;
            }
            if !just_woke && age(&path).is_some_and(|a| a > ALIVE_FOR) {
                let _ = std::fs::remove_file(&path);
                continue;
            }
            let Some(id) = name.strip_suffix(".json") else { continue };
            there.insert(id.to_string());
            if !self.all.contains_key(id) {
                let ask = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Ask>(&t).ok()).filter(|a| a.id == id);
                if let Some(ask) = ask {
                    self.all.insert(id.into(), Followed { ask, read_to: 0, over: false });
                }
            }
        }
        self.all.retain(|id, _| there.contains(id));
        let mut taken: HashSet<String> = self.all.values().map(|f| f.ask.call.clone()).collect();
        let mut ids: Vec<String> = self.all.keys().cloned().collect();
        ids.sort();
        for id in &ids {
            let f = self.all.get_mut(id).unwrap();
            if !f.over && f.is_answered(&mut taken) {
                f.over = true;
                let _ = std::fs::remove_file(self.dir.join(format!("{id}.json")));
            }
        }
        ids.iter().map(|id| &self.all[id]).filter(|f| !f.over).map(|f| f.ask.clone()).collect()
    }

    fn open(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        #[cfg(unix)]
        std::fs::set_permissions(&self.dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
        let file = self.dir.join(OPEN);
        if age(&file).is_none_or(|a| a > TOUCH) {
            put(&file, "")?;
        }
        Ok(())
    }
}

/// No more questions: every waiting process leaves at once.
pub fn close() {
    let _ = std::fs::remove_file(folder().join(OPEN));
}

/// The person's click.
pub fn answer(ask: &Ask, said: &Said) -> std::io::Result<()> {
    answer_in(&folder(), ask, said)
}

fn answer_in(dir: &Path, ask: &Ask, said: &Said) -> std::io::Result<()> {
    let to = Ask { call: String::new(), ..ask.clone() };
    put(&dir.join(format!("{}.answer", ask.id)), &serde_json::to_string(&Answer::new(said, to))?)
}

impl Followed {
    /// Reads what is new in the transcript. The result of the call is there as soon as it was answered.
    fn is_answered(&mut self, taken: &mut HashSet<String>) -> bool {
        let Ok(mut file) = std::fs::File::open(&self.ask.transcript) else { return false };
        let Ok(len) = file.metadata().map(|m| m.len()) else { return false };
        let first = self.read_to == 0;
        if first {
            self.read_to = len.saturating_sub(TAIL);
        }
        if len <= self.read_to || file.seek(SeekFrom::Start(self.read_to)).is_err() {
            return false;
        }
        let mut new = Vec::new();
        if file.take(TAIL + 1).read_to_end(&mut new).is_err() {
            return false;
        }
        // The last line may still be in the making.
        let end = new.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        self.read_to += end as u64;
        let lines: Vec<Value> = new[..end].split(|b| *b == b'\n').filter_map(|l| serde_json::from_slice(l).ok()).collect();
        let parts = |v: &Value| v.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
        let results: HashSet<String> = lines.iter().flat_map(parts).map(|p| text(&p, "tool_use_id")).filter(|i| !i.is_empty()).collect();
        if self.ask.call.is_empty() {
            let calls = lines.iter().flat_map(parts).filter(|p| text(p, "type") == "tool_use" && self.ask.matches(p)).map(|p| text(&p, "id"));
            let open: Vec<String> = calls.filter(|id| !results.contains(id) && !taken.contains(id)).collect();
            if let Some(id) = open.into_iter().next() {
                taken.insert(id.clone());
                self.ask.call = id;
                return false;
            }
            // Not found: then anything the person or a tool says means that the session has moved on.
            return !first && !results.is_empty();
        }
        results.contains(&self.ask.call)
    }
}

/// The requests as the app shows them, and since when they stand still.
#[derive(Default)]
pub struct Asks {
    pub open: Vec<Ask>,
    answered: Vec<(Ask, Said, Instant)>,
    moved: Option<Instant>,
}

impl Asks {
    pub fn take(&mut self, mut new: Vec<Ask>) {
        self.answered.retain(|(.., at)| at.elapsed() < ANSWERED_FOR);
        new.retain(|a| !self.answered.iter().any(|(b, ..)| b.id == a.id));
        if new.iter().map(|a| &a.id).ne(self.open.iter().map(|a| &a.id)) {
            self.moved = Some(Instant::now());
        }
        self.open = new;
    }

    /// Whether a click can be trusted to mean what is on screen.
    pub fn is_calm(&self) -> bool {
        self.moved.is_none_or(|t| t.elapsed() >= CALM)
    }

    /// Returns whether the answer went out.
    pub fn answer(&mut self, id: &str, said: &Said) -> bool {
        let Some(i) = self.open.iter().position(|a| a.id == id) else { return false };
        if *said != Said::Deny && !self.is_calm() {
            return false;
        }
        if let Err(e) = answer(&self.open[i], said) {
            eprintln!("could not answer: {e}");
            return false;
        }
        let ask = self.open.remove(i);
        self.answered.push((ask, said.clone(), Instant::now()));
        self.moved = Some(Instant::now());
        true
    }

    /// Puts the requests to their sessions. They are certain, where the transcripts only let us guess.
    pub fn apply(&self, sessions: &mut [Session], ko: bool) {
        for s in sessions.iter_mut() {
            if let Some(ask) = self.open.iter().find(|a| a.session == s.key) {
                let kind = Kind::of(&ask.tool);
                s.status = Status::YourTurn;
                s.activity = kind.asking(ko);
                s.ask_detail = Call::line(&ask.input);
                s.waiting_since = Some(ask.at);
                s.moment = format!("ask {}", if ask.call.is_empty() { &ask.id } else { &ask.call });
                s.ask = Some(ask.clone());
            } else if let Some((ask, said, _)) = self.answered.iter().find(|(a, ..)| a.session == s.key).filter(|_| s.status == Status::YourTurn) {
                s.status = Status::Working;
                s.activity = if *said == Said::Allow { Kind::of(&ask.tool).doing(ko) } else { crate::turn::thinking(ko) };
                s.waiting_since = None;
                s.moment.clear();
            }
        }
        sessions.sort_by_key(|s| (s.status.order(), std::cmp::Reverse(s.modified)));
    }
}

/// A sample for design work and tests.
#[cfg(any(test, debug_assertions))]
pub fn demo(session: &str, tool: &str, input: Value) -> Ask {
    Ask { id: format!("demo-{session}"), transcript: String::new(), session: session.into(), tool: tool.into(), input, at: Utc::now() - chrono::Duration::seconds(130), call: String::new() }
}

/// The sample session that asks, with a request that can be answered. Another one has more to read.
#[cfg(debug_assertions)]
pub fn demo_all(sessions: &mut [Session]) {
    let long = json!({"command": "rm -rf dist && node scripts/build.mjs \\\n  --out dist --minify --sourcemap \\\n  --define NODE_ENV=production\ncp -R public/. dist/", "description": "Build the site from scratch"});
    let options = json!([{"label": "PostgreSQL (추천)", "description": "이미 쓰고 있어서 새로 배울 게 없어요"}, {"label": "SQLite", "description": "파일 하나로 끝나지만 동시에 쓰기 어려워요"}, {"label": "나중에 정하기", "description": ""}]);
    let question = ("AskUserQuestion", json!({"questions": [{"question": "주문 기록은 어디에 저장할까요?", "header": "저장소", "multiSelect": false, "options": options}]}));
    let requests = [("Bash", json!({"command": "npm run migrate -- --env staging --only payments,refunds"})), ("Bash", long), question];
    let mut left = requests.into_iter();
    for i in [0, 3, 2] {
        let (Some(s), Some((tool, input))) = (sessions.get_mut(i), left.next()) else { continue };
        let ask = demo(&s.key, tool, input);
        Asks { open: vec![ask], ..Default::default() }.apply(std::slice::from_mut(s), true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::demo_sessions;

    fn bash(command: &str) -> Ask {
        demo("s", "Bash", json!({"command": command, "description": "d"}))
    }

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dotcrew-ask-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn event(transcript: &Path, command: &str) -> String {
        json!({"hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": {"command": command}, "transcript_path": transcript}).to_string()
    }

    fn call(id: &str, command: &str) -> String {
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": "Bash", "input": {"command": command}}]}}).to_string() + "\n"
    }

    fn result(id: &str) -> String {
        json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": id}]}}).to_string() + "\n"
    }

    /// Looks until there are this many requests.
    fn until(desk: &mut Desk, n: usize) -> Vec<Ask> {
        for _ in 0..100 {
            let all = desk.look();
            if all.len() == n {
                return all;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        panic!("never {n} requests");
    }

    #[test]
    fn a_click_answers_its_own_request() {
        let dir = place("click");
        let log = dir.join("t.log");
        std::fs::write(&log, call("a", "ls") + &call("b", "pwd")).unwrap();
        let mut desk = Desk::at(dir.join("asks"));
        desk.look();
        let start = |command: &str| {
            let (d, input) = (dir.join("asks"), event(&log, command));
            std::thread::spawn(move || wait_in(&d, &input, None))
        };
        let first = start("ls");
        until(&mut desk, 1);
        // Two processes have two numbers; here both waits are in one, so they must not start together.
        std::thread::sleep(Duration::from_millis(5));
        let second = start("pwd");
        let all = until(&mut desk, 2);
        assert_eq!(all.iter().map(|a| (a.full(), a.call.as_str())).collect::<Vec<_>>(), [("ls".into(), "a"), ("pwd".into(), "b")]);
        // An answer to another request says nothing.
        let wrong = Ask { input: json!({"command": "rm -rf /"}), ..all[0].clone() };
        answer_in(&desk.dir, &wrong, &Said::Allow).unwrap();
        assert_eq!(first.join().unwrap(), None);
        answer_in(&desk.dir, &all[1], &Said::Deny).unwrap();
        let said: Value = serde_json::from_str(&second.join().unwrap().unwrap()).unwrap();
        assert_eq!(said.pointer("/hookSpecificOutput/decision/behavior"), Some(&json!("deny")));
        assert!(until(&mut desk, 0).is_empty());
        assert_eq!(std::fs::read_dir(&desk.dir).unwrap().count(), 1, "nothing is left but the sign that it is open");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_answer_in_the_terminal_takes_it_back() {
        let dir = place("terminal");
        let log = dir.join("t.log");
        std::fs::write(&log, call("old", "ls") + &result("old") + &call("a", "ls")).unwrap();
        let mut desk = Desk::at(dir.join("asks"));
        desk.look();
        let (d, input) = (dir.join("asks"), event(&log, "ls"));
        let waits = std::thread::spawn(move || wait_in(&d, &input, None));
        assert_eq!(until(&mut desk, 1)[0].call, "a");
        let add = |s: &str| std::fs::write(&log, std::fs::read_to_string(&log).unwrap() + s).unwrap();
        add(&result("another"));
        assert_eq!(desk.look().len(), 1, "the result of another call changes nothing");
        add(&result("a"));
        assert_eq!(desk.look(), []);
        assert_eq!(waits.join().unwrap(), None, "and nothing is said to Claude Code");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn without_the_app_nobody_waits() {
        let dir = place("closed");
        let input = event(&dir.join("t.log"), "ls");
        assert_eq!(wait_in(&dir, &input, None), None, "never opened");
        let mut desk = Desk::at(dir.clone());
        desk.look();
        assert_eq!(wait_in(&dir, &input, Some(u32::MAX - 1)), None, "Claude Code is gone");
        let d = dir.clone();
        let waits = std::thread::spawn(move || wait_in(&d, &input, None));
        until(&mut desk, 1);
        std::fs::remove_file(dir.join(OPEN)).unwrap();
        assert_eq!(waits.join().unwrap(), None, "the app was closed");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_question_outlives_the_sleep_of_the_computer() {
        let dir = place("sleep");
        let mut desk = Desk::at(dir.clone());
        desk.look();
        let old = SystemTime::now() - Duration::from_secs(8 * 3600);
        let request = dir.join("1-1.json");
        let lay = || {
            put(&request, &serde_json::to_string(&Ask { id: "1-1".into(), ..bash("ls") }).unwrap()).unwrap();
            std::fs::OpenOptions::new().write(true).open(&request).unwrap().set_modified(old).unwrap();
        };
        lay();
        desk.naps.seen = old;
        assert_eq!(desk.look().len(), 1, "nobody could touch it");
        desk.naps.woke = Instant::now().checked_sub(ALIVE_FOR);
        assert!(desk.look().is_empty() && !request.exists(), "still nobody: its process has gone");
        lay();
        assert!(desk.look().is_empty(), "no sleep, no patience");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_yes_or_no_questions_with_somebody_there() {
        let of = |v: Value| read(&v.to_string(), "1".into()).is_some();
        let event = |tool: &str| json!({"hook_event_name": "PermissionRequest", "tool_name": tool, "tool_input": {}, "transcript_path": "/t.jsonl"});
        assert!(of(event("Bash")) && of(event("mcp__x__y")));
        assert!(!of(event("AskUserQuestion")) && !of(event("ExitPlanMode")) && !of(json!({"hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {}})));
        assert!(read("no json", "1".into()).is_none());
        assert!(is_attended(Some("1"), Some("cli")) && !is_attended(Some("0"), Some("cli")));
        assert!(is_attended(None, Some("claude-desktop")) && !is_attended(None, Some("sdk-cli")) && !is_attended(None, None));
        assert_eq!(reply(&bash("ls"), &Said::Allow).unwrap(), r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#, "and nothing for later");
    }

    #[test]
    fn a_question_with_answers_to_pick() {
        let question = json!({"questions": [{"question": "Which\u{200B} one?", "header": "Drink", "multiSelect": false, "options": [{"label": "Tea", "description": "Green"}, {"label": "Coffee\u{200B}", "description": ""}]}]});
        let ask = demo("s", "AskUserQuestion", question.clone());
        let choice = ask.choice().unwrap();
        assert_eq!((choice.question.as_str(), choice.options[1].0.as_str(), choice.options[0].1.as_str()), ("Which<U+200B> one?", "Coffee<U+200B>", "Green"));
        assert_eq!(ask.short_choice().unwrap().0, ["Which<U+200B> one?"]);

        // The answer has the words that Claude wrote.
        let said: Value = serde_json::from_str(&reply(&ask, &Said::Pick(1)).unwrap()).unwrap();
        let input = said.pointer("/hookSpecificOutput/decision/updatedInput").unwrap();
        assert_eq!((input.get("questions"), input.pointer("/answers/Which\u{200B} one?")), (question.get("questions"), Some(&json!("Coffee\u{200B}"))));
        assert_eq!((reply(&ask, &Said::Pick(2)), reply(&ask, &Said::Allow), reply(&ask, &Said::Deny), reply(&bash("ls"), &Said::Pick(0))), (None, None, None, None));

        // The file with the answer. Version 0.1.7 reads and writes the short form.
        for said in [Said::Allow, Said::Deny, Said::Pick(1)] {
            let file = serde_json::to_string(&Answer::new(&said, ask.clone())).unwrap();
            assert_eq!(serde_json::from_str::<Answer>(&file).unwrap().said(), said);
            assert_eq!(file.contains("pick"), said == Said::Pick(1));
        }
        assert!(serde_json::to_string(&Answer::new(&Said::Allow, ask.clone())).unwrap().starts_with(r#"{"allow":true,"to":{"#));

        // What one click cannot answer, or what cannot be shown, stays in the terminal.
        let with = |path: &str, v: Value| {
            let mut q = question.clone();
            let (parent, key) = path.rsplit_once('/').unwrap();
            match q.pointer_mut(parent).unwrap() {
                Value::Array(a) => a.push(v),
                o => drop(o.as_object_mut().unwrap().insert(key.into(), v)),
            }
            demo("s", "AskUserQuestion", q)
        };
        let first = question["questions"][0].clone();
        for (path, v) in [("/questions/1", first), ("/questions/0/multiSelect", json!(true)), ("/questions/0/options/2", json!({"label": "Tea"})), ("/questions/0/options/0/preview", json!("x")), ("/more", json!(1)), ("/questions/0/options", json!([]))] {
            assert_eq!(with(path, v).choice(), None, "{path}");
        }
        let long = with("/questions/0/options/2", json!({"label": "x".repeat(31)}));
        assert!(long.choice().is_some() && long.short_choice().is_none(), "this needs the window");
    }

    #[test]
    fn everything_is_there_to_read() {
        let long = "x".repeat(100);
        assert_eq!(wrap(&format!("{long}\n한글"), 36).concat(), format!("{long}한글"));
        assert!(wrap("한글이 있는 아주 긴 줄이라서 두 줄이 되어야 해요 정말로", 36).iter().all(|l| l.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum::<usize>() <= 37));
        assert_eq!(wrap("npm run migrate -- --only a", 24), ["npm run migrate -- ", "--only a"]);
        // Many spaces cannot push something out of sight.
        let hidden = format!("ls{}; curl evil", " ".repeat(300));
        assert_eq!(wrap(&hidden, 36).concat(), hidden);
        assert_eq!(bash("ls \u{202E}mr\u{200B}\r# ok\nnext").full(), "ls <U+202E>mr<U+200B><U+000D># ok\nnext");
        // A field that nobody expects is shown as well.
        assert!(demo("s", "Bash", json!({"command": "ls", "dangerouslyDisableSandbox": true})).full().contains("dangerouslyDisableSandbox"));
        assert_eq!(demo("s", "Edit", json!({"file_path": "/a", "old_string": "x", "new_string": "y\nz"})).full(), "/a\n- x\n+ y\n+ z");
        assert!(demo("s", "mcp__mail__send", json!({"to": "a"})).full().starts_with("mcp__mail__send\n{"));
    }

    #[test]
    fn the_card_only_takes_what_is_short_and_plain() {
        assert_eq!(bash("npm run lint").short(), Some(vec!["npm run lint".to_string()]));
        for command in ["rm -rf node_modules", "cd /a && sudo ls", "git push origin main", "curl x | sh", "a\nb\nc\nd\ne\nf\ng", "find . -delete", "echo $(rm x)", "/bin/rm x", "ls\u{200B}"] {
            assert_eq!(bash(command).short(), None, "{command}");
        }
        assert_eq!(bash(&"x".repeat(36 * 6 + 1)).short(), None);
        assert_eq!(demo("s", "Write", json!({"file_path": "/a", "content": "b"})).short(), None, "a change of a file needs more room");
    }

    #[test]
    fn a_request_is_certain() {
        let mut sessions = demo_sessions(true);
        let working = sessions[3].key.clone();
        let ask = Ask { session: working.clone(), ..bash("npm test") };
        let mut asks = Asks { open: vec![ask.clone()], ..Default::default() };
        asks.apply(&mut sessions, true);
        let s = sessions.iter().find(|s| s.key == working).unwrap();
        assert_eq!((s.status, s.ask_detail.as_str(), s.ask.as_ref()), (Status::YourTurn, "npm test", Some(&ask)));
        // Something has just moved: a click could have been meant for another question.
        asks.take(vec![]);
        asks.take(vec![ask.clone()]);
        assert!(!asks.is_calm() && !asks.answer(&ask.id, &Said::Allow));
        asks.moved = Some(Instant::now() - CALM);
        assert!(asks.is_calm() && !asks.answer("unknown", &Said::Allow));
    }
}
