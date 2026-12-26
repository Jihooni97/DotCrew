//! Lets the person answer the permission questions of Claude Code and Codex in DotCrew. Only when they ask for it.
//!
//! Claude Code starts `DotCrew --ask` when it needs a permission (a documented "PermissionRequest" hook)
//! and shows its own question at the same time. That process lays the request into a folder that only this
//! person can read and waits. The app shows it word for word; a click lays the answer next to it. Without
//! an answer nothing is said, and the question in the terminal stays as it is. Nothing is ever allowed without
//! a click, and for later only what Claude Code itself suggests and what stands next to the button.
//!
//! Codex does the same with `DotCrew --ask-codex`, but asks nothing itself in the meantime (see `codex_link`).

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
/// How long Codex waits for a click if nobody knows where it runs, and so whether the person is there.
const BLIND_FOR: Duration = Duration::from_secs(30);
const APPEARS_IN: Duration = Duration::from_secs(6);
/// An answered session counts as working until its transcript goes on.
const ANSWERED_FOR: Duration = Duration::from_secs(8);
/// Longer texts are only shown in the window.
const CARD_LINES: usize = 6;
const CARD_COLUMNS: usize = 36;
/// Larger letters than those of a command.
const LABEL_COLUMNS: usize = 30;
/// What an answer on the card has room for in its second line, in points.
const PICK_ROOM: f64 = crate::card::WIDTH - 2.0 * crate::card::EDGE - crate::card::INDENT - 3.0 * crate::card::INNER;
/// The box in front of it, where more than one can be picked.
const BOX_COLUMNS: usize = 3;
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
    /// What Claude Code suggests to allow from now on, in its own form.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub later: Vec<Value>,
    pub at: DateTime<Utc>,
    /// The folder of a session of Codex. `None` for Claude Code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex: Option<String>,
    /// The call in the transcript. Found by the app.
    #[serde(skip)]
    pub call: String,
    /// What the person has picked so far. Only the app knows it, for the card and the window.
    #[serde(skip)]
    pub draft: Draft,
}

/// What the person has clicked. The first number is that of the question, so that a click never fits another one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Said {
    Allow,
    /// This one, and all that `Ask::always` says.
    Always,
    Deny,
    /// This option of a question.
    Pick(usize, usize),
    /// An answer in the person's own words, as far as it is written.
    Write(usize, String),
    /// On to the next question. After the last one the answers go out.
    Next(usize),
    Back(usize),
}

/// What would not be asked about any more.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Always {
    /// Each as Claude Code writes it down: "npm test *".
    pub rules: Vec<String>,
    /// Only until this session ends. Otherwise in this project from now on.
    pub session: bool,
}

impl Always {
    pub fn place(&self, ko: bool) -> &'static str {
        match (self.session, ko) {
            (true, true) => "이 세션에서",
            (true, false) => "in this session",
            (false, true) => "이 프로젝트에서",
            (false, false) => "in this project",
        }
    }

    /// The line for the small card, if it has all of it.
    pub fn short(&self, ko: bool) -> Option<String> {
        let [rule] = &self.rules[..] else { return None };
        let line = format!("{rule} · {}", self.place(ko));
        // It would be cut there, and nobody may allow what they cannot read. These widths are on the safe side.
        let wide = |c: char| match c {
            'i' | 'j' | 'l' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' | ' ' | '·' => 4.5,
            'm' | 'w' | '@' | '%' | '&' | 'A'..='Z' => 11.0,
            c if c.is_ascii() => 7.5,
            _ => 12.0,
        };
        (line.chars().map(wide).sum::<f64>() <= PICK_ROOM).then_some(line)
    }
}

/// A question of Claude with some answers to pick from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Question {
    /// One or two words about it. Can be empty.
    pub header: String,
    pub text: String,
    /// What each says, and Claude's words about it.
    pub options: Vec<(String, String)>,
    /// More than one can be picked.
    pub many: bool,
}

/// The answer to one question.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Eq, Debug)]
pub struct Given {
    /// The options by their numbers, the smallest first.
    pub picked: Vec<usize>,
    pub own: String,
}

impl Question {
    /// One answer, or at least one where there can be more.
    pub fn is_answered(&self, given: &Given) -> bool {
        let all = given.picked.len() + usize::from(!given.own.trim().is_empty());
        all >= 1 && (self.many || all == 1) && given.picked.iter().all(|i| *i < self.options.len())
    }

    /// The answer as the person reads it.
    pub fn answer(&self, given: &Given) -> String {
        let own = Some(visible(given.own.trim())).filter(|o| !o.is_empty());
        given.picked.iter().filter_map(|i| self.options.get(*i)).map(|o| o.0.clone()).chain(own).collect::<Vec<_>>().join(", ")
    }

    /// What it is called where there is little room.
    pub fn name(&self) -> &str {
        if self.header.is_empty() { &self.text } else { &self.header }
    }
}

/// The answers so far, and the question that the person is at. After the last one they see all of it once more.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Draft {
    pub at: usize,
    given: Vec<Given>,
}

#[derive(PartialEq, Eq, Debug)]
enum Then {
    Stays,
    /// Another question stands there now.
    Moves,
    Sends,
}

impl Draft {
    pub fn given(&self, question: usize) -> Given {
        self.given.get(question).cloned().unwrap_or_default()
    }

    /// `None` if the click does not fit what is there.
    fn take(&mut self, questions: &[Question], said: &Said) -> Option<Then> {
        self.given.resize(questions.len(), Given::default());
        let (Said::Pick(from, _) | Said::Write(from, _) | Said::Next(from) | Said::Back(from)) = said else { return None };
        if *from != self.at {
            return None;
        }
        let question = questions.get(self.at);
        match said {
            Said::Pick(_, i) => {
                let (question, given) = (question?, &mut self.given[self.at]);
                question.options.get(*i)?;
                if question.many {
                    match given.picked.binary_search(i) {
                        Ok(at) => drop(given.picked.remove(at)),
                        Err(at) => given.picked.insert(at, *i),
                    }
                    return Some(Then::Stays);
                }
                *given = Given { picked: vec![*i], own: String::new() };
            }
            Said::Write(_, text) => {
                let (question, given) = (question?, &mut self.given[self.at]);
                given.own = text.clone();
                if !question.many && !text.trim().is_empty() {
                    given.picked.clear();
                }
                return Some(Then::Stays);
            }
            Said::Back(_) => {
                self.at = self.at.checked_sub(1)?;
                return Some(Then::Moves);
            }
            _ if question.is_some_and(|q| !q.is_answered(&self.given[self.at])) => return None,
            _ => {}
        }
        // A single question needs no second look.
        if questions.len() == 1 || self.at == questions.len() {
            return Some(Then::Sends);
        }
        self.at += 1;
        Some(Then::Moves)
    }
}

/// What a waiting process answers to Claude Code.
#[derive(Serialize, Deserialize)]
struct Answer {
    allow: bool,
    /// Do not ask about it any more. A process of a version before this one only allows it once.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    always: bool,
    /// The number of the picked option, for a single question. During an update an older process can still wait:
    /// 0.1.8 knows only this one, and the versions before only `allow`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pick: Option<usize>,
    /// The answers to all questions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    given: Vec<Given>,
    /// The request once more, so that an answer never fits another one.
    to: Ask,
}

impl Answer {
    fn new(said: &Said, given: &[Given], to: Ask) -> Answer {
        let pick = match given {
            [Given { picked, own }] if picked.len() == 1 && own.is_empty() => Some(picked[0]),
            _ => None,
        };
        let always = *said == Said::Always;
        Answer { allow: always || *said == Said::Allow, always, pick, given: given.to_vec(), to: Ask { call: String::new(), draft: Draft::default(), ..to } }
    }

    fn given(&self) -> Vec<Given> {
        match self.pick {
            Some(i) if self.given.is_empty() => vec![Given { picked: vec![i], own: String::new() }],
            _ => self.given.clone(),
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
    pub fn new(id: String, transcript: String, session: String, tool: String, input: Value) -> Ask {
        Ask { id, transcript, session, tool, input, later: vec![], at: Utc::now(), codex: None, call: String::new(), draft: Draft::default() }
    }

    /// The process that waits for the answer.
    fn asker(&self) -> u32 {
        self.id.rsplit('-').next().and_then(|p| p.parse().ok()).unwrap_or(0)
    }

    /// Whether there is nothing in the request but these parts.
    fn has_only(&self, keys: &[&str]) -> bool {
        self.input.as_object().is_some_and(|o| o.keys().all(|k| keys.contains(&k.as_str())))
    }

    /// The whole request as text. Nothing is left out, and signs that cannot be seen are written out.
    pub fn full(&self) -> String {
        let part = |key: &str| text(&self.input, key);
        let known = |keys: &[&str]| self.has_only(keys);
        if let Some(change) = self.change().filter(|_| self.tool == "Edit") {
            return change.lines.iter().fold(change.file, |all, (sign, line)| format!("{all}\n{sign} {line}")).trim_end().into();
        }
        let all = match self.tool.as_str() {
            "Bash" | "PowerShell" if known(&["command", "description", "timeout"]) && !part("command").is_empty() => part("command"),
            // A command that asks Codex to leave its sandbox always says so, and that is what is asked here.
            "Bash" if self.codex.is_some() && known(&["command", "description", "sandbox_permissions"]) && matches!(part("sandbox_permissions").as_str(), "" | "require_escalated") && !part("command").is_empty() => part("command"),
            "apply_patch" if known(&["command", "description"]) && !part("command").is_empty() => part("command"),
            "WebFetch" if known(&["url", "prompt"]) => part("url"),
            "WebSearch" if known(&["query"]) => part("query"),
            "Write" if known(&["file_path", "content"]) => format!("{}\n{}", part("file_path"), part("content")),
            tool => format!("{tool}\n{}", serde_json::to_string_pretty(&self.input).unwrap_or_default()),
        };
        visible(all.trim_end())
    }

    /// What would change in a file, line by line. Like `full`, it leaves nothing out.
    pub fn change(&self) -> Option<Change> {
        let known: &[&str] = match self.tool.as_str() {
            "Edit" => &["file_path", "old_string", "new_string", "replace_all"],
            "Write" => &["file_path", "content"],
            "apply_patch" => &["command", "description"],
            _ => return None,
        };
        if self.has_only(known) { Change::of(&self.tool, &self.input) } else { None }
    }

    /// The plan that Claude Code wants a word on, if there is nothing else in the request.
    pub fn plan(&self) -> Option<String> {
        let plan = text(&self.input, "plan");
        let is_plan = self.tool == "ExitPlanMode" && self.codex.is_none() && self.has_only(&["plan", "planFilePath"]) && !plan.trim().is_empty();
        // This one only gives the sign before it its colours.
        is_plan.then(|| visible(plan.trim_end()).replace("<U+FE0F>", ""))
    }

    /// The person can change the plan in an editor while it waits. What they see here would not be that one.
    fn is_still_the_plan(&self) -> bool {
        let same = |now: String| now.replace('\r', "").trim() == text(&self.input, "plan").replace('\r', "").trim();
        std::fs::read_to_string(text(&self.input, "planFilePath")).map_or(true, same)
    }

    /// The questions, if clicks can answer them all and there is nothing about them that DotCrew does not know how
    /// to show. The others stay in the terminal.
    pub fn questions(&self) -> Option<Vec<Question>> {
        let has_only = |v: &Value, keys: &[&str]| v.as_object().is_some_and(|o| o.keys().all(|k| keys.contains(&k.as_str())));
        let different = |all: Vec<String>| all.iter().collect::<HashSet<_>>().len() == all.len();
        if self.tool != "AskUserQuestion" || !has_only(&self.input, &["questions"]) {
            return None;
        }
        let asked = self.input.get("questions")?.as_array()?;
        // The answers go back by the words of their question.
        if !(1..=4).contains(&asked.len()) || !different(asked.iter().map(|q| text(q, "question")).collect()) {
            return None;
        }
        let question = |q: &Value| {
            let many = match q.get("multiSelect") {
                None | Some(Value::Bool(false)) => false,
                Some(Value::Bool(true)) => true,
                _ => return None,
            };
            let options = q.get("options")?.as_array()?;
            let known = has_only(q, &["question", "header", "options", "multiSelect"]) && options.iter().all(|o| has_only(o, &["label", "description"]) && !text(o, "label").trim().is_empty());
            let words = visible(text(q, "question").trim());
            if !known || !different(options.iter().map(|o| text(o, "label")).collect()) || !(2..=6).contains(&options.len()) || words.is_empty() {
                return None;
            }
            // Claude often only says the same again.
            let about = |o: &Value| Some(text(o, "description")).filter(|d| *d != text(o, "label")).map(|d| visible(&d).replace('\n', " ")).unwrap_or_default();
            let options = options.iter().map(|o| (visible(&text(o, "label")), about(o))).collect();
            Some(Question { header: visible(text(q, "header").trim()).replace('\n', " "), text: words, options, many })
        };
        asked.iter().map(question).collect()
    }

    /// The questions with their lines for the small card. `None` if one of them has too much to read.
    pub fn short_questions(&self) -> Option<Vec<(Question, Vec<String>)>> {
        let fits = |label: &str, many: bool| wrap(label, if many { LABEL_COLUMNS - BOX_COLUMNS } else { LABEL_COLUMNS }).len() == 1;
        let short = |q: Question| {
            let lines = wrap(&q.text, CARD_COLUMNS);
            (lines.len() <= CARD_LINES && fits(&q.header, false) && q.options.iter().all(|(label, _)| fits(label, q.many))).then_some((q, lines))
        };
        self.questions()?.into_iter().map(short).collect()
    }

    /// All answers in lines for the small card, before they go out. `None` if they are too long for it.
    pub fn short_answers(&self, questions: &[(Question, Vec<String>)]) -> Option<Vec<String>> {
        let one = |(i, (q, _)): (usize, &(Question, Vec<String>))| wrap(&format!("{}: {}", q.name(), q.answer(&self.draft.given(i))), CARD_COLUMNS);
        let lines: Vec<String> = questions.iter().enumerate().flat_map(one).collect();
        (lines.len() <= 2 * CARD_LINES).then_some(lines)
    }

    /// What can be allowed from now on. `None` unless every part of it is a plain rule that DotCrew can show, for
    /// commands that are not hard to undo. Other modes and more folders stay in the terminal.
    pub fn always(&self) -> Option<Always> {
        if self.later.is_empty() || self.is_risky() || matches!(self.tool.as_str(), "AskUserQuestion" | "ExitPlanMode") {
            return None;
        }
        let (mut rules, mut places) = (Vec::new(), HashSet::new());
        for entry in &self.later {
            let known = entry.as_object()?.keys().all(|k| ["type", "rules", "behavior", "destination"].contains(&k.as_str()));
            if !known || text(entry, "type") != "addRules" || text(entry, "behavior") != "allow" {
                return None;
            }
            places.insert(match text(entry, "destination").as_str() {
                "session" => true,
                "localSettings" => false,
                _ => return None,
            });
            for rule in entry.get("rules")?.as_array()? {
                let known = rule.as_object()?.keys().all(|k| ["toolName", "ruleContent"].contains(&k.as_str()));
                let (tool, content) = (text(rule, "toolName"), text(rule, "ruleContent"));
                // The whole of a tool only for one tool of a server.
                let whole = rule.get("ruleContent").is_none() && tool.starts_with("mcp__") && tool == self.tool;
                let plain = content.chars().any(char::is_alphanumeric);
                if !known || tool != self.tool || !(whole || plain) || self.with(&content).is_risky() {
                    return None;
                }
                rules.push(visible(if whole { &tool } else { &content }).replace('\n', "<U+000A>"));
            }
        }
        (!rules.is_empty() && places.len() == 1).then(|| Always { rules, session: places.contains(&true) })
    }

    /// The same request with another command.
    fn with(&self, command: &str) -> Ask {
        Ask { input: json!({"command": command}), later: vec![], ..self.clone() }
    }

    /// Claude's own words about it. Not a description to rely on, so it stands apart.
    pub fn reason(&self) -> String {
        visible(&text(&self.input, "description")).replace('\n', " ")
    }

    /// The lines for the small card: `None` if the person had better take a closer look.
    pub fn short(&self) -> Option<Vec<String>> {
        let simple = matches!(self.tool.as_str(), "Bash" | "PowerShell" | "WebFetch" | "WebSearch");
        let lines = simple.then(|| wrap(&self.full(), CARD_COLUMNS))?;
        (lines.len() <= CARD_LINES && !self.is_risky()).then_some(lines)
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

    /// The call of Codex that asks, by its command or its patch.
    fn is_call(&self, call: &Value) -> bool {
        let words = text(&self.input, "command");
        let given = serde_json::from_str::<Value>(&text(call, "arguments")).unwrap_or_default();
        !words.is_empty() && (text(&given, "cmd") == words || text(&given, "command") == words || text(call, "input") == words)
    }

    fn matches(&self, call: &Value) -> bool {
        // Claude calls for a look at its plan without the plan itself.
        call.get("name").and_then(Value::as_str) == Some(&self.tool) && (call.get("input") == Some(&self.input) || self.tool == "ExitPlanMode")
    }
}

/// A change of a file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Change {
    /// Empty where the lines say it themselves.
    pub file: String,
    /// `+` is new, `-` goes away, a space stays, and `*` is about the change itself.
    pub lines: Vec<(char, String)>,
}

impl Change {
    /// What a call changes, if it is one that DotCrew can show line by line.
    pub fn of(tool: &str, input: &Value) -> Option<Change> {
        let part = |key: &str| text(input, key);
        let (file, lines) = match tool {
            "Edit" => {
                let every = if input.get("replace_all") == Some(&Value::Bool(true)) { " (replace_all)" } else { "" };
                (part("file_path") + every, compare(&part("old_string"), &part("new_string")))
            }
            "Write" => {
                let content = part("content");
                (part("file_path"), content.strip_suffix('\n').unwrap_or(&content).split('\n').map(|l| ('+', l.to_string())).collect())
            }
            "apply_patch" if !part("command").is_empty() => {
                let line = |l: &str| match l.chars().next() {
                    Some(sign @ ('+' | '-' | ' ')) => (sign, l[1..].to_string()),
                    _ => ('*', l.to_string()),
                };
                (String::new(), part("command").trim_end().split('\n').map(line).collect())
            }
            _ => return None,
        };
        Some(Change { file: visible(&file), lines: lines.into_iter().map(|(sign, l)| (sign, visible(&l))).collect() })
    }

    /// How many lines come and go.
    pub fn count(&self) -> (usize, usize) {
        let of = |sign| self.lines.iter().filter(|l| l.0 == sign).count();
        (of('+'), of('-'))
    }
}

/// What is different between two texts. Lines that are in both stand there once.
fn compare(old: &str, new: &str) -> Vec<(char, String)> {
    let lines = |s: &str| -> Vec<String> { if s.is_empty() { vec![] } else { s.split('\n').map(String::from).collect() } };
    let (a, b) = (lines(old), lines(new));
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let end = a[start..].iter().rev().zip(b[start..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (left, right) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    let mut out: Vec<(char, String)> = a[..start].iter().map(|l| (' ', l.clone())).collect();
    let (mut i, mut j) = (0, 0);
    // How many lines the rest of both has in common. Very long ones simply stand below each other.
    if left.len() * right.len() <= 250_000 {
        let mut common = vec![vec![0u32; right.len() + 1]; left.len() + 1];
        for i in (0..left.len()).rev() {
            for j in (0..right.len()).rev() {
                common[i][j] = if left[i] == right[j] { common[i + 1][j + 1] + 1 } else { common[i + 1][j].max(common[i][j + 1]) };
            }
        }
        while i < left.len() && j < right.len() {
            if left[i] == right[j] {
                out.push((' ', left[i].clone()));
                (i, j) = (i + 1, j + 1);
            } else if common[i + 1][j] >= common[i][j + 1] {
                out.push(('-', left[i].clone()));
                i += 1;
            } else {
                out.push(('+', right[j].clone()));
                j += 1;
            }
        }
    }
    out.extend(left[i..].iter().map(|l| ('-', l.clone())));
    out.extend(right[j..].iter().map(|l| ('+', l.clone())));
    out.extend(a[a.len() - end..].iter().map(|l| (' ', l.clone())));
    out
}

/// Signs that show nothing, or that turn the order of the others around, are written as their number.
pub fn visible(s: &str) -> String {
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
    let later = v.get("permission_suggestions").and_then(Value::as_array).cloned().unwrap_or_default();
    let ask = Ask { later, ..Ask::new(id, transcript, session, tool, v.get("tool_input")?.clone()) };
    // These want more than a yes or no.
    let is_plain = !matches!(ask.tool.as_str(), "AskUserQuestion" | "ExitPlanMode");
    (is_plain || ask.questions().is_some() || ask.plan().is_some()).then_some(ask)
}

fn age(file: &Path) -> Option<Duration> {
    let at = std::fs::metadata(file).ok()?.modified().ok()?;
    Some(SystemTime::now().duration_since(at).unwrap_or_default())
}

/// Only this person may read it, and nobody sees half of it.
pub fn put(file: &Path, content: &str) -> std::io::Result<()> {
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
fn reply(ask: &Ask, answer: &Answer) -> Option<String> {
    let given = answer.given();
    let decision = match ask.questions() {
        Some(questions) => {
            if given.len() != questions.len() || !questions.iter().zip(&given).all(|(q, g)| q.is_answered(g)) {
                return None;
            }
            // As Claude wrote it, not as it is shown.
            let of = |path: String| ask.input.pointer(&path)?.as_str().map(String::from);
            let mut answers = serde_json::Map::new();
            for (i, g) in given.iter().enumerate() {
                let own = Some(g.own.trim().to_string()).filter(|o| !o.is_empty());
                let all: Option<Vec<String>> = g.picked.iter().map(|o| of(format!("/questions/{i}/options/{o}/label"))).chain(own.map(Some)).collect();
                answers.insert(of(format!("/questions/{i}/question"))?, all?.join(", ").into());
            }
            json!({"behavior": "allow", "updatedInput": {"questions": ask.input.get("questions")?, "answers": answers}})
        }
        None if ask.plan().is_some() => match &given[..] {
            // Without the plan itself Claude Code goes on asking. After it, the person is asked about each step, as
            // with "manually approve edits" in the terminal.
            [] if answer.allow && !answer.always && ask.is_still_the_plan() => {
                json!({"behavior": "allow", "updatedInput": ask.input, "updatedPermissions": [{"type": "setMode", "mode": "default", "destination": "session"}]})
            }
            [Given { picked, own }] if !answer.allow && picked.is_empty() && !own.trim().is_empty() => {
                json!({"behavior": "deny", "message": format!("The user has read the plan in DotCrew and wants it changed before you go on. Their words:\n{}", own.trim())})
            }
            _ => return None,
        },
        None if !given.is_empty() => return None,
        None if answer.always => {
            ask.always()?;
            json!({"behavior": "allow", "updatedPermissions": ask.later})
        }
        None if answer.allow => json!({"behavior": "allow"}),
        None => json!({"behavior": "deny", "message": "The user denied this in DotCrew."}),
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

/// `DotCrew --ask-codex`: the same for Codex, which ends this process itself when the turn is stopped.
pub fn wait_codex(input: &str) -> Option<String> {
    hold(&folder(), None, |id| crate::codex_link::request(input, id))
}

fn wait_in(dir: &Path, input: &str, claude: Option<u32>) -> Option<String> {
    hold(dir, claude, |id| read(input, id))
}

fn hold(dir: &Path, claude: Option<u32>, request: impl FnOnce(String) -> Option<Ask>) -> Option<String> {
    let is_open = || age(&dir.join(OPEN)).is_some_and(|a| a < OPEN_FOR);
    if !is_open() {
        return None;
    }
    let ask = request(format!("{}-{}", Utc::now().timestamp_millis(), std::process::id()))?;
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
    // An app of a version before this one leaves out what it does not know.
    found.filter(|a| a.to == ask || !a.always && a.to == Ask { later: vec![], ..ask.clone() }).and_then(|a| reply(&ask, &a))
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
    /// The programs that show this session of Codex.
    shown_in: Vec<String>,
}

/// The app's side: takes the requests, and gives them back when they are answered elsewhere.
pub struct Desk {
    dir: PathBuf,
    naps: Naps,
    all: HashMap<String, Followed>,
    /// What the person looks at, and where a process and the sessions of Codex in a folder are shown.
    front: fn() -> Option<String>,
    places: fn(u32, &str) -> Vec<String>,
}

impl Desk {
    pub fn new() -> Desk {
        Desk::at(folder())
    }

    fn at(dir: PathBuf) -> Desk {
        Desk { dir, naps: Naps::new(), all: HashMap::new(), front: crate::os::jump::front, places: crate::jump::places }
    }

    #[cfg(test)]
    fn look(&mut self) -> Vec<Ask> {
        self.look_with(|_| true)
    }

    /// Call several times a second, with the sessions that the person can see. Returns the open requests, oldest first.
    pub fn look_with(&mut self, listed: impl Fn(&str) -> bool) -> Vec<Ask> {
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
                    let shown_in = ask.codex.as_deref().map(|folder| (self.places)(ask.asker(), folder)).unwrap_or_default();
                    self.all.insert(id.into(), Followed { ask, read_to: 0, over: false, shown_in });
                }
            }
        }
        self.all.retain(|id, _| there.contains(id));
        let mut taken: HashSet<String> = self.all.values().map(|f| f.ask.call.clone()).collect();
        let mut ids: Vec<String> = self.all.keys().cloned().collect();
        ids.sort();
        let front = self.all.values().any(|f| f.ask.codex.is_some() && !f.over).then(self.front).flatten();
        for id in &ids {
            let f = self.all.get_mut(id).unwrap();
            // Codex asks by itself as soon as nobody waits here.
            if f.over || f.is_there(front.as_deref()) || f.is_hidden(&listed) || f.is_answered(&mut taken) {
                f.over = true;
                // Tried again if the file was in use.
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

fn answer_in(dir: &Path, ask: &Ask, said: &Said, given: &[Given]) -> std::io::Result<()> {
    put(&dir.join(format!("{}.answer", ask.id)), &serde_json::to_string(&Answer::new(said, given, ask.clone()))?)
}

impl Followed {
    /// Whether Codex had better ask by itself.
    fn is_there(&self, front: Option<&str>) -> bool {
        if self.ask.codex.is_none() {
            return false;
        }
        let waited = (Utc::now() - self.ask.at).to_std().unwrap_or_default();
        front.is_some_and(|f| self.shown_in.iter().any(|s| s == f)) || self.shown_in.is_empty() && waited > BLIND_FOR
    }

    /// Nobody can answer a question of a session that is not in the list, and Codex would wait for nothing. A new
    /// session gets the time to appear there.
    fn is_hidden(&self, listed: &impl Fn(&str) -> bool) -> bool {
        self.ask.codex.is_some() && !listed(&self.ask.session) && (Utc::now() - self.ask.at).to_std().unwrap_or_default() > APPEARS_IN
    }

    /// Codex says when a call or the whole turn has ended. The call stands there before the hook runs.
    fn has_moved_on(&mut self, lines: &[Value], taken: &mut HashSet<String>) -> bool {
        let of = |l: &Value, kind: &str| l.get("payload").filter(|_| text(l, "type") == kind).cloned();
        if self.ask.call.is_empty() {
            let calls = lines.iter().filter_map(|l| of(l, "response_item")).filter(|p| self.ask.is_call(p)).map(|p| text(&p, "call_id"));
            if let Some(id) = calls.filter(|id| !id.is_empty() && !taken.contains(id)).last() {
                taken.insert(id.clone());
                self.ask.call = id;
            }
        }
        let since = |l: &Value| text(l, "timestamp").parse::<DateTime<Utc>>().is_ok_and(|at| at >= self.ask.at);
        lines.iter().filter(|l| since(l)).any(|l| {
            let ended = of(l, "event_msg").is_some_and(|p| ["turn_aborted", "task_complete", "task_started"].contains(&text(&p, "type").as_str()));
            let done = of(l, "response_item").is_some_and(|p| text(&p, "type").ends_with("_call_output") && !self.ask.call.is_empty() && text(&p, "call_id") == self.ask.call);
            ended || done
        })
    }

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
        if self.ask.codex.is_some() {
            return self.has_moved_on(&lines, taken);
        }
        let parts = |v: &Value| v.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
        let results: HashSet<String> = lines.iter().flat_map(parts).map(|p| text(&p, "tool_use_id")).filter(|i| !i.is_empty()).collect();
        if self.ask.call.is_empty() {
            let calls = lines.iter().flat_map(parts).filter(|p| text(p, "type") == "tool_use" && self.ask.matches(p)).map(|p| text(&p, "id"));
            let (done, open): (Vec<String>, Vec<String>) = calls.filter(|id| !taken.contains(id)).partition(|id| results.contains(id));
            if let Some(id) = open.into_iter().next() {
                taken.insert(id.clone());
                self.ask.call = id;
                return false;
            }
            // An answer in the terminal can be faster than the first look. Then the result is younger than the request.
            let since = |l: &Value| text(l, "timestamp").parse::<DateTime<Utc>>().is_ok_and(|at| at >= self.ask.at);
            let answered = |l: &Value| since(l) && parts(l).iter().any(|p| done.contains(&text(p, "tool_use_id")));
            // Not found: then anything the person or a tool says means that the session has moved on.
            return if first { lines.iter().any(answered) } else { !results.is_empty() };
        }
        results.contains(&self.ask.call)
    }
}

/// The requests as the app shows them, and since when they stand still.
#[derive(Default)]
pub struct Asks {
    pub open: Vec<Ask>,
    /// What the person has picked for the open ones, by their names.
    drafts: HashMap<String, Draft>,
    /// The request, and whether something was allowed.
    answered: Vec<(Ask, bool, Instant)>,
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
        self.drafts.retain(|id, _| self.open.iter().any(|a| a.id == *id));
    }

    /// The list has moved for another reason.
    pub fn hold(&mut self) {
        self.moved = Some(Instant::now());
    }

    /// Whether a click can be trusted to mean what is on screen.
    pub fn is_calm(&self) -> bool {
        self.moved.is_none_or(|t| t.elapsed() >= CALM)
    }

    /// Takes a click. Returns whether an answer went out.
    pub fn answer(&mut self, id: &str, said: &Said) -> bool {
        self.answer_with(id, said, |ask, said, given| answer_in(&folder(), ask, said, given))
    }

    fn answer_with(&mut self, id: &str, said: &Said, send: impl Fn(&Ask, &Said, &[Given]) -> std::io::Result<()>) -> bool {
        let Some(i) = self.open.iter().position(|a| a.id == id) else { return false };
        if !matches!(said, Said::Deny | Said::Write(..) | Said::Back(_)) && !self.is_calm() {
            return false;
        }
        let given = match (self.open[i].questions(), said) {
            (Some(questions), _) => {
                let draft = self.drafts.entry(id.into()).or_default();
                match draft.take(&questions, said) {
                    Some(Then::Sends) => draft.given.clone(),
                    Some(Then::Moves) => {
                        self.moved = Some(Instant::now());
                        return false;
                    }
                    Some(Then::Stays) | None => return false,
                }
            }
            (None, _) if self.open[i].plan().is_some() => {
                let draft = self.drafts.entry(id.into()).or_default();
                draft.given.resize(1, Given::default());
                let words = !draft.given[0].own.trim().is_empty();
                match said {
                    Said::Write(0, text) => {
                        draft.given[0].own = text.clone();
                        return false;
                    }
                    Said::Next(0) if words => draft.given.clone(),
                    // Words that were written would be lost.
                    Said::Allow if !words => vec![],
                    _ => return false,
                }
            }
            (None, Said::Always) if self.open[i].always().is_none() => return false,
            (None, Said::Allow | Said::Always | Said::Deny) => vec![],
            (None, _) => return false,
        };
        let allow = matches!(said, Said::Allow | Said::Always);
        if let Err(e) = send(&self.open[i], said, &given) {
            eprintln!("could not answer: {e}");
            return false;
        }
        let ask = self.open.remove(i);
        self.drafts.remove(id);
        self.answered.push((ask, allow, Instant::now()));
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
                s.ask = Some(Ask { draft: self.drafts.get(&ask.id).cloned().unwrap_or_default(), ..ask.clone() });
            } else if let Some((ask, allowed, _)) = self.answered.iter().find(|(a, ..)| a.session == s.key).filter(|_| s.status == Status::YourTurn) {
                s.status = Status::Working;
                s.activity = if *allowed && ask.plan().is_none() { Kind::of(&ask.tool).doing(ko) } else { crate::turn::thinking(ko) };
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
    Ask { id: format!("demo-{session}"), transcript: String::new(), session: session.into(), tool: tool.into(), input, later: vec![], at: Utc::now() - chrono::Duration::seconds(130), codex: None, call: String::new(), draft: Draft::default() }
}

/// The sample session that asks, with a request that can be answered. Another one has more to read. With a number
/// it asks several questions and is at this one of them. 7 to 9 are a plan: with words, alone, and next to a change.
#[cfg(debug_assertions)]
pub fn demo_all(sessions: &mut [Session], at: Option<usize>, ko: bool) {
    let w = |a: &'static str, b: &'static str| if ko { a } else { b };
    let long = json!({"command": "rm -rf dist && node scripts/build.mjs \\\n  --out dist --minify --sourcemap \\\n  --define NODE_ENV=production\ncp -R public/. dist/", "description": "Build the site from scratch"});
    let place = json!({"question": w("주문 기록은 어디에 저장할까요?", "Where should the orders be stored?"), "header": w("저장소", "Storage"), "multiSelect": false, "options": [
        {"label": w("PostgreSQL (추천)", "PostgreSQL (recommended)"), "description": w("이미 쓰고 있어서 새로 배울 게 없어요", "Already in use, so nothing new to learn")},
        {"label": "SQLite", "description": w("파일 하나로 끝나지만 동시에 쓰기 어려워요", "A single file, but hard to share")},
        {"label": w("나중에 정하기", "Decide later"), "description": ""}]});
    if let Some(which @ 7..=9) = at {
        let plan = w(
            "# 환불 기능 추가\n\n결제 화면에서 바로 환불할 수 있게 해요.\n\n## 바꿀 것\n\n1. `src/refund.ts`를 새로 만들고 부분 환불까지 계산해요\n2. 주문 화면에 **환불하기** 버튼을 넣어요\n   - 이미 환불한 주문에는 안 보여요\n   - 관리자만 누를 수 있어요\n3. 환불 기록을 `refunds` 표에 남겨요\n\n## 확인하는 방법\n\n```sh\nnpm test -- refund\nnpm run dev\n```\n\n결제 회사의 시험용 카드로 전액 환불과 부분 환불을 한 번씩 해 봐요.",
            "# Add refunds\n\nLet people refund an order right from the payment page.\n\n## Changes\n\n1. Add `src/refund.ts`, which also works out partial refunds\n2. Put a **Refund** button on the order page\n   - Hidden once an order is refunded\n   - Only for administrators\n3. Keep every refund in the `refunds` table\n\n## How to check it\n\n```sh\nnpm test -- refund\nnpm run dev\n```\n\nTry one full and one partial refund with a test card of the payment company.",
        );
        let change = json!({"file_path": "src/orders.ts", "old_string": "export function total(order: Order) {\n  const sum = order.items.reduce((a, i) => a + i.price, 0);\n  return sum;\n}", "new_string": "export function total(order: Order) {\n  const sum = order.items.reduce((a, i) => a + i.price * i.count, 0);\n  const refunded = order.refunds.reduce((a, r) => a + r.amount, 0);\n  return sum - refunded;\n}"});
        for (i, tool, input) in [(0, "ExitPlanMode", json!({"plan": plan})), (3, "Edit", change)].into_iter().take(if which == 9 { 2 } else { 1 }) {
            let Some(s) = sessions.get_mut(i) else { continue };
            let ask = demo(&s.key, tool, input);
            let own = if which == 7 { w("관리자 말고 상담원도 환불할 수 있게 해 주세요", "Let the support team refund as well, not only administrators") } else { "" };
            let draft = Draft { at: 0, given: vec![Given { picked: vec![], own: own.into() }] };
            Asks { drafts: HashMap::from([(ask.id.clone(), draft)]), open: vec![ask], ..Default::default() }.apply(std::slice::from_mut(s), ko);
        }
        return;
    }
    let Some(at) = at else {
        let requests = [("Bash", json!({"command": "npm run migrate -- --env staging --only payments,refunds"})), ("Bash", long), ("AskUserQuestion", json!({"questions": [place]}))];
        let mut left = requests.into_iter();
        for i in [0, 3, 2] {
            let (Some(s), Some((tool, input))) = (sessions.get_mut(i), left.next()) else { continue };
            let mut ask = demo(&s.key, tool, input);
            if i == 0 {
                ask.later = vec![json!({"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "npm run *"}], "behavior": "allow", "destination": "localSettings"})];
            }
            Asks { open: vec![ask], ..Default::default() }.apply(std::slice::from_mut(s), ko);
        }
        return;
    };
    let ways = json!({"question": w("어떤 결제 방법을 넣을까요?", "Which ways to pay should there be?"), "header": w("결제", "Payment"), "multiSelect": true, "options": [
        {"label": w("카드", "Card"), "description": w("국내외 신용카드와 체크카드", "Credit and debit cards")},
        {"label": w("계좌 이체", "Bank transfer"), "description": ""},
        {"label": w("간편 결제", "Wallets"), "description": w("Apple Pay와 Google Pay", "Apple Pay and Google Pay")}]});
    let test = json!({"question": w("테스트도 함께 쓸까요?", "Write tests as well?"), "header": w("테스트", "Tests"), "multiSelect": false, "options": [{"label": w("네, 함께 써 주세요", "Yes, please"), "description": ""}, {"label": w("나중에", "Later"), "description": ""}]});
    let Some(s) = sessions.first_mut() else { return };
    let ask = demo(&s.key, "AskUserQuestion", json!({"questions": [place, ways, test]}));
    let given = [Given { picked: vec![0], own: String::new() }, Given { picked: vec![0, 2], own: String::new() }, Given { picked: vec![], own: w("결제 쪽만 써 주세요", "Only for the payments").into() }];
    let draft = Draft { at: at.min(3), given: given.into_iter().take(if at == 0 { 0 } else { at + 1 }).collect() };
    Asks { drafts: HashMap::from([(ask.id.clone(), draft)]), open: vec![ask], ..Default::default() }.apply(std::slice::from_mut(s), ko);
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

    fn rules(destination: &str, contents: &[&str]) -> Value {
        let rules: Vec<Value> = contents.iter().map(|c| json!({"toolName": "Bash", "ruleContent": c})).collect();
        json!({"type": "addRules", "rules": rules, "behavior": "allow", "destination": destination})
    }

    #[test]
    fn only_plain_rules_are_allowed_for_later() {
        let of = |command: &str, later: Value| Ask { later: vec![later], ..bash(command) }.always();
        let test = of("npm test", rules("localSettings", &["npm test *"])).unwrap();
        assert_eq!((test.short(true).unwrap().as_str(), test.short(false).unwrap().as_str()), ("npm test * · 이 프로젝트에서", "npm test * · in this project"));
        let long = of("npm run test:integration", rules("localSettings", &["npm run test:integration-with-coverage *"])).unwrap();
        assert_eq!((long.short(true), long.rules.len()), (None, 1), "too long for the card, but not for the window");
        let two = of("npm run lint && node x.js", rules("session", &["npm run *", "node x.js"])).unwrap();
        assert_eq!((two.rules.len(), two.session, two.short(true)), (2, true, None), "only the window has room for more than one");
        assert_eq!(of("ls", rules("localSettings", &["ls \u{202e}x"])), None, "something hides in it");
        // Hard to undo, by the command or by the rule.
        assert_eq!(of("git push origin main", rules("localSettings", &["git push *"])), None);
        assert_eq!(of("npm test", rules("localSettings", &["rm *"])), None);
        for wide in ["*", "", " "] {
            assert_eq!(of("npm test", rules("localSettings", &[wide])), None, "everything");
        }
        for other in [
            json!({"type": "setMode", "mode": "acceptEdits", "destination": "session"}),
            json!({"type": "addDirectories", "directories": ["/"], "destination": "session"}),
            json!({"type": "addRules", "rules": [{"toolName": "Bash"}], "behavior": "allow", "destination": "localSettings"}),
            json!({"type": "addRules", "rules": [{"toolName": "Write", "ruleContent": "a"}], "behavior": "allow", "destination": "localSettings"}),
            json!({"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "a", "more": 1}], "behavior": "allow", "destination": "localSettings"}),
            rules("userSettings", &["npm test *"]),
            json!("x"),
        ] {
            assert_eq!(of("npm test", other.clone()), None, "{other}");
            let mixed = Ask { later: vec![rules("session", &["npm test *"]), other], ..bash("npm test") };
            assert_eq!(mixed.always(), None, "all of it or nothing");
        }
        let server = json!({"type": "addRules", "rules": [{"toolName": "mcp__a__b"}], "behavior": "allow", "destination": "localSettings"});
        assert_eq!(Ask { later: vec![server.clone()], ..demo("s", "mcp__a__b", json!({})) }.always().unwrap().rules, ["mcp__a__b"]);
        assert_eq!(Ask { later: vec![server], ..demo("s", "mcp__a__c", json!({})) }.always(), None);
    }

    #[test]
    fn always_gives_back_what_claude_code_suggested() {
        let ask = Ask { later: vec![rules("localSettings", &["npm test *"])], ..bash("npm test") };
        let decision = |said: &Said, ask: &Ask| reply(ask, &Answer::new(said, &[], ask.clone())).map(|r| serde_json::from_str::<Value>(&r).unwrap()["hookSpecificOutput"]["decision"].clone());
        assert_eq!(decision(&Said::Always, &ask).unwrap(), json!({"behavior": "allow", "updatedPermissions": ask.later}));
        assert_eq!(decision(&Said::Allow, &ask).unwrap(), json!({"behavior": "allow"}), "once is once");
        assert_eq!(decision(&Said::Always, &bash("npm test")), None, "nothing to allow for later");
        let mut asks = Asks { open: vec![bash("npm test"), Ask { id: "2".into(), ..ask }], ..Default::default() };
        assert!(!asks.answer_with("demo-s", &Said::Always, |_, _, _| Ok(())) && asks.answer_with("2", &Said::Always, |_, said, _| { assert_eq!(*said, Said::Always); Ok(()) }));
    }

    /// During an update the other side can still be of the version before.
    #[test]
    fn versions_before_know_nothing_of_later() {
        let mut event: Value = serde_json::from_str(&event(Path::new("/none"), "npm test")).unwrap();
        event["permission_suggestions"] = json!([rules("localSettings", &["npm test *"])]);
        let answered = |change: &dyn Fn(&mut Value)| {
            let dir = place("before");
            put(&dir.join(OPEN), "").unwrap();
            let (there, input) = (dir.clone(), event.to_string());
            let waiting = std::thread::spawn(move || wait_in(&there, &input, None));
            let ask = loop {
                let file = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "json"));
                if let Some(text) = file.and_then(|f| std::fs::read_to_string(f).ok()) {
                    break serde_json::from_str::<Ask>(&text).unwrap();
                }
                std::thread::sleep(Duration::from_millis(20));
            };
            let mut answer = serde_json::to_value(Answer::new(&Said::Allow, &[], ask.clone())).unwrap();
            change(&mut answer);
            put(&dir.join(format!("{}.answer", ask.id)), &answer.to_string()).unwrap();
            let out = waiting.join().unwrap();
            std::fs::remove_dir_all(&dir).unwrap();
            out
        };
        let without = |a: &mut Value| drop(a["to"].as_object_mut().unwrap().remove("later"));
        assert!(answered(&without).is_some_and(|r| !r.contains("updatedPermissions")));
        assert_eq!(answered(&|a| { without(a); a["always"] = true.into() }), None);
        assert!(answered(&|a| a["always"] = true.into()).unwrap().contains("npm test *"));
    }

    #[test]
    fn codex_asks_by_itself_as_soon_as_the_person_is_there() {
        let dir = place("codex");
        let log = dir.join("t.log");
        let call = |id: &str, cmd: &str| json!({"type": "response_item", "payload": {"type": "function_call", "call_id": id, "arguments": json!({"cmd": cmd}).to_string()}}).to_string() + "\n";
        let new = |ago: i64| Ask { codex: Some("/u/App".into()), at: Utc::now() - chrono::Duration::seconds(ago), ..Ask::new("1-77".into(), log.to_string_lossy().into(), "s".into(), "Bash".into(), json!({"command": "ls", "sandbox_permissions": "require_escalated"})) };
        let start = |ask: &Ask, places: fn(u32, &str) -> Vec<String>, front: fn() -> Option<String>| {
            std::fs::write(&log, call("a", "pwd") + &call("b", "ls")).unwrap();
            let _ = std::fs::remove_dir_all(dir.join("asks"));
            let mut desk = Desk { front, places, ..Desk::at(dir.join("asks")) };
            desk.look();
            put(&desk.dir.join("1-77.json"), &serde_json::to_string(ask).unwrap()).unwrap();
            desk
        };
        let in_terminal: fn(u32, &str) -> Vec<String> = |asker, folder| {
            assert_eq!((asker, folder), (77, "/u/App"));
            vec!["Terminal".into()]
        };
        let elsewhere: fn() -> Option<String> = || Some("Browser".into());
        let add = |line: Value| {
            use std::io::Write;
            writeln!(std::fs::OpenOptions::new().append(true).open(&log).unwrap(), "{line}").unwrap();
        };
        let mut desk = start(&new(0), in_terminal, elsewhere);
        let open = desk.look();
        assert_eq!((open[0].full().as_str(), open[0].call.as_str(), open[0].short().is_some()), ("ls", "b", true));
        // Another call of the same turn ends, and then this one.
        let done = |id: &str| json!({"type": "response_item", "timestamp": Utc::now(), "payload": {"type": "function_call_output", "call_id": id}});
        add(done("a"));
        assert_eq!(desk.look().len(), 1);
        add(done("b"));
        assert!(desk.look().is_empty() && !desk.dir.join("1-77.json").exists());
        // The turn was stopped.
        let mut desk = start(&new(0), in_terminal, elsewhere);
        assert_eq!(desk.look().len(), 1);
        add(json!({"type": "event_msg", "timestamp": Utc::now(), "payload": {"type": "turn_aborted"}}));
        assert!(desk.look().is_empty());
        // The person is there, or comes back.
        assert!(start(&new(0), in_terminal, || Some("Terminal".into())).look().is_empty());
        // Known places keep it as long as the person is elsewhere, unknown ones only for a short time.
        assert_eq!(start(&new(300), in_terminal, elsewhere).look().len(), 1);
        assert_eq!((start(&new(7), in_terminal, elsewhere).look_with(|_| false).len(), start(&new(0), in_terminal, elsewhere).look_with(|_| false).len()), (0, 1), "not in the list");
        assert_eq!(start(&new(5), |_, _| vec![], elsewhere).look().len(), 1);
        assert!(start(&new(31), |_, _| vec![], elsewhere).look().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn codex_shows_all_that_it_asks_for() {
        let of = |tool: &str, input: Value| Ask { codex: Some("/".into()), ..demo("s", tool, input) };
        let patch = of("apply_patch", json!({"command": "*** Begin Patch\n+a\n*** End Patch"}));
        assert_eq!((patch.full().as_str(), patch.short()), ("*** Begin Patch\n+a\n*** End Patch", None), "only the window has room for a change");
        let more = of("Bash", json!({"command": "ls", "sandbox_permissions": "with_additional_permissions", "additional_permissions": {"network": true}}));
        assert!(more.full().contains("network"), "nothing unknown is left out");
        assert_eq!(more.always(), None);
        let said = reply(&patch, &Answer::new(&Said::Allow, &[], patch.clone())).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&said).unwrap()["hookSpecificOutput"]["decision"], json!({"behavior": "allow"}), "Codex refuses anything more");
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
        answer_in(&desk.dir, &wrong, &Said::Allow, &[]).unwrap();
        assert_eq!(first.join().unwrap(), None);
        answer_in(&desk.dir, &all[1], &Said::Deny, &[]).unwrap();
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

    /// The call and its result are both there at the first look.
    #[test]
    fn a_very_fast_answer_in_the_terminal_counts() {
        let dir = place("fast");
        let log = dir.join("t.log");
        let ask = read(&event(&log, "ls"), "1-1".into()).unwrap();
        let at = |seconds: i64| result("a").replacen('{', &format!("{{\"timestamp\":\"{}\",", (ask.at + chrono::Duration::seconds(seconds)).to_rfc3339()), 1);
        let looks = |lines: String| {
            std::fs::write(&log, lines).unwrap();
            Followed { ask: ask.clone(), read_to: 0, over: false, shown_in: vec![] }.is_answered(&mut HashSet::new())
        };
        assert!(looks(call("a", "ls") + &at(1)));
        assert!(!looks(call("a", "ls") + &at(-60)), "the same command, a minute before");
        assert!(!looks(call("a", "pwd") + &at(1)), "another command");
        assert!(!looks(call("a", "ls") + &at(-60) + &call("b", "ls")), "and now it asks again");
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
        assert_eq!(reply(&bash("ls"), &Answer::new(&Said::Allow, &[], bash("ls"))).unwrap(), r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#, "and nothing for later");
    }

    #[test]
    fn a_plan_goes_ahead_or_back_with_words() {
        let dir = place("plan");
        let file = dir.join("plan.md");
        std::fs::write(&file, "# Plan\n\n1. Go\n").unwrap();
        let input = json!({"plan": "# Plan\n\n1. Go\n", "planFilePath": file});
        let ask = read(&json!({"hook_event_name": "PermissionRequest", "tool_name": "ExitPlanMode", "tool_input": input, "transcript_path": "/t.jsonl"}).to_string(), "1".into()).unwrap();
        assert_eq!((ask.plan().as_deref(), ask.short(), ask.always()), (Some("# Plan\n\n1. Go"), None, None));
        let click = |clicks: &[Said]| {
            let mut asks = Asks { open: vec![ask.clone()], ..Default::default() };
            let sent = std::cell::RefCell::new(None);
            let out: Vec<bool> = clicks.iter().map(|c| asks.answer_with("1", c, |ask, said, given| { *sent.borrow_mut() = reply(ask, &Answer::new(said, given, ask.clone())); Ok(()) })).collect();
            (out.last() == Some(&true), sent.into_inner().map(|r| serde_json::from_str::<Value>(&r).unwrap()["hookSpecificOutput"]["decision"].clone()))
        };
        // The person is asked about every step after it, whatever the mode was before.
        let mode = json!([{"type": "setMode", "mode": "default", "destination": "session"}]);
        assert_eq!(click(&[Said::Allow]), (true, Some(json!({"behavior": "allow", "updatedInput": input, "updatedPermissions": mode}))));
        let write = |words: &str| Said::Write(0, words.into());
        let (sent, back) = click(&[write("Use *two* steps "), Said::Next(0)]);
        assert!(sent && back.as_ref().unwrap()["behavior"] == "deny" && back.unwrap()["message"].as_str().unwrap().ends_with("\nUse *two* steps"));
        for other in [vec![Said::Next(0)], vec![write(" "), Said::Next(0)], vec![write("a"), Said::Allow], vec![Said::Always], vec![Said::Deny], vec![Said::Pick(0, 0)], vec![write("a"), Said::Next(1)]] {
            assert_eq!(click(&other), (false, None), "{other:?}");
        }
        assert_eq!(click(&[write("a"), write(""), Said::Allow]).0, true, "words that are gone again do not count");
        // Somebody has changed the plan in an editor in the meantime.
        std::fs::write(&file, "# Plan\r\n\r\n1. Go").unwrap();
        assert!(click(&[Said::Allow]).1.is_some(), "only the ends of the lines are different");
        std::fs::write(&file, "# Another plan").unwrap();
        assert!(click(&[Said::Allow]).1.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
        // More than a plan stays in the terminal, and so does one of Codex.
        for more in [json!({"plan": "a", "allowedPrompts": []}), json!({"plan": " "}), json!({})] {
            assert_eq!(demo("s", "ExitPlanMode", more).plan(), None);
        }
        assert!(ask.matches(&json!({"name": "ExitPlanMode", "input": {}})));
    }

    #[test]
    fn a_change_shows_what_is_different() {
        let of = |old: &str, new: &str| demo("s", "Edit", json!({"file_path": "/a", "old_string": old, "new_string": new})).change().unwrap();
        let flat = |c: &Change| c.lines.iter().map(|(s, l)| format!("{s}{l}")).collect::<Vec<_>>().join("|");
        let change = of("a\nb\nc\nd", "a\nx\nc\ny\nd");
        assert_eq!((flat(&change).as_str(), change.count()), (" a|-b|+x| c|+y| d", (2, 1)));
        assert_eq!((flat(&of("", "a\nb")), flat(&of("a", "")), flat(&of("a\n", "a"))), ("+a|+b".into(), "-a".into(), " a|-".into()), "a line end is something too");
        // Both texts can be put together again, also where they are too long to compare.
        let long: String = (0..600).map(|n| format!("{}\n", n * 7 % 13)).collect();
        for (old, new) in [("a\na\nb", "a\nb\nb\na"), ("x", "y"), (long.as_str(), "1\n2\n3")] {
            for (old, new) in [(old, new), (new, old)] {
                let lines = compare(old, new);
                let side = |gone: char| lines.iter().filter(|l| l.0 != gone).map(|l| l.1.as_str()).collect::<Vec<_>>().join("\n");
                assert_eq!((side('+').as_str(), side('-').as_str()), (old, new));
            }
        }
        let write = demo("s", "Write", json!({"file_path": "/a", "content": "- a\n\u{202E}b\n"})).change().unwrap();
        assert_eq!((write.file.as_str(), flat(&write).as_str()), ("/a", "+- a|+<U+202E>b"));
        let patch = demo("s", "apply_patch", json!({"command": "*** Begin Patch\n*** Update File: a\n@@\n b\n-c\n+d\n*** End Patch\n"})).change().unwrap();
        assert_eq!((flat(&patch).as_str(), patch.count()), ("**** Begin Patch|**** Update File: a|*@@| b|-c|+d|**** End Patch", (1, 1)));
        assert_eq!(demo("s", "Edit", json!({"file_path": "/a", "old_string": "a", "new_string": "b", "more": 1})).change(), None);
    }

    fn picked(all: &[usize]) -> Given {
        Given { picked: all.to_vec(), own: String::new() }
    }

    /// Three questions: one answer, several answers, one answer.
    fn three() -> Ask {
        let of = |q: &str, many: bool, options: &[&str]| json!({"question": q, "header": q.trim_end_matches('?'), "multiSelect": many, "options": options.iter().map(|o| json!({"label": o, "description": ""})).collect::<Vec<_>>()});
        demo("s", "AskUserQuestion", json!({"questions": [of("Drink?", false, &["Tea", "Coffee"]), of("Snacks?", true, &["Nuts", "Cake", "Fruit"]), of("Where?", false, &["Here", "There"])]}))
    }

    #[test]
    fn a_question_with_answers_to_pick() {
        let question = json!({"questions": [{"question": "Which\u{200B} one?", "header": "Drink", "multiSelect": false, "options": [{"label": "Tea", "description": "Green"}, {"label": "Coffee\u{200B}", "description": ""}]}]});
        let ask = demo("s", "AskUserQuestion", question.clone());
        let q = ask.questions().unwrap().remove(0);
        assert_eq!((q.text.as_str(), q.options[1].0.as_str(), q.options[0].1.as_str()), ("Which<U+200B> one?", "Coffee<U+200B>", "Green"));
        assert_eq!(ask.short_questions().unwrap()[0].1, ["Which<U+200B> one?"]);
        let again = demo("s", "AskUserQuestion", json!({"questions": [{"question": "Which?", "options": [{"label": "Tea", "description": "Tea"}, {"label": "Milk", "description": "Warm"}]}]}));
        assert_eq!(again.questions().unwrap()[0].options, [("Tea".into(), "".into()), ("Milk".into(), "Warm".into())]);

        // The answer has the words that Claude wrote.
        let say = |ask: &Ask, allow: bool, given: &[Given]| reply(ask, &Answer::new(if allow { &Said::Allow } else { &Said::Deny }, given, ask.clone()));
        let said: Value = serde_json::from_str(&say(&ask, false, &[picked(&[1])]).unwrap()).unwrap();
        let input = said.pointer("/hookSpecificOutput/decision/updatedInput").unwrap();
        assert_eq!((input.get("questions"), input.pointer("/answers/Which\u{200B} one?")), (question.get("questions"), Some(&json!("Coffee\u{200B}"))));
        for wrong in [&[picked(&[2])][..], &[picked(&[])], &[picked(&[0, 1])], &[picked(&[0]), picked(&[0])], &[]] {
            assert_eq!(say(&ask, true, wrong), None, "{wrong:?}");
        }
        assert_eq!(say(&bash("ls"), true, &[picked(&[0])]), None);

        // What clicks cannot answer, or what cannot be shown, stays in the terminal.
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
        for (path, v) in [("/questions/1", first), ("/questions/0/multiSelect", json!("yes")), ("/questions/0/options/2", json!({"label": "Tea"})), ("/questions/0/options/0/preview", json!("x")), ("/more", json!(1)), ("/questions/0/options", json!([]))] {
            assert_eq!(with(path, v).questions(), None, "{path}");
        }
        let long = with("/questions/0/options/2", json!({"label": "x".repeat(31)}));
        assert!(long.questions().is_some() && long.short_questions().is_none(), "this needs the window");
    }

    #[test]
    fn older_versions_can_read_the_answer() {
        let ask = three();
        let file = |allow: bool, given: &[Given]| serde_json::to_string(&Answer::new(if allow { &Said::Allow } else { &Said::Deny }, given, ask.clone())).unwrap();
        assert!(file(true, &[]).starts_with(r#"{"allow":true,"to":{"#), "0.1.7");
        assert!(file(false, &[picked(&[1])]).starts_with(r#"{"allow":false,"pick":1,"given":"#), "0.1.8");
        assert!(!file(false, &[Given { own: "x".into(), ..picked(&[1]) }]).contains("pick\":1"), "not only a part of the answer");
        let old = format!(r#"{{"allow":false,"pick":1,"to":{}}}"#, serde_json::to_string(&ask).unwrap());
        assert_eq!(serde_json::from_str::<Answer>(&old).unwrap().given(), [picked(&[1])]);
        assert!(!serde_json::to_string(&Ask { draft: Draft { at: 2, given: vec![] }, ..ask }).unwrap().contains("draft"));
    }

    #[test]
    fn several_questions_one_after_the_other() {
        let ask = three();
        let mut asks = Asks { open: vec![ask.clone()], ..Default::default() };
        let sent = std::cell::RefCell::new(vec![]);
        let say = |asks: &mut Asks, said: Said| {
            asks.moved = None;
            let out = asks.answer_with(&ask.id, &said, |_, _, given| {
                sent.borrow_mut().push(given.to_vec());
                Ok(())
            });
            (asks.drafts.get(&ask.id).map(|d| d.at), out)
        };
        assert_eq!(say(&mut asks, Said::Next(0)), (Some(0), false), "nothing is picked yet");
        assert_eq!(say(&mut asks, Said::Pick(0, 1)), (Some(1), false));
        assert_eq!(say(&mut asks, Said::Pick(0, 0)), (Some(1), false), "a second click meant the question before");
        for i in [2, 0, 1, 1] {
            assert_eq!(say(&mut asks, Said::Pick(1, i)), (Some(1), false));
        }
        assert!(asks.moved.is_none(), "nothing has moved, so the next click counts");
        assert_eq!(say(&mut asks, Said::Write(1, " Kimchi ".into())), (Some(1), false));
        assert_eq!(say(&mut asks, Said::Next(1)), (Some(2), false));
        assert!(!asks.is_calm());
        assert!(!asks.answer_with(&ask.id, &Said::Pick(2, 0), |_, _, _| Ok(())) && asks.drafts[&ask.id].at == 2, "too soon after the question before");
        assert_eq!(say(&mut asks, Said::Pick(2, 5)), (Some(2), false), "there is no such answer");
        assert_eq!(say(&mut asks, Said::Write(2, "Outside".into())), (Some(2), false));
        assert_eq!(say(&mut asks, Said::Next(2)), (Some(3), false), "now all of it stands there once more");

        let mut session = demo_sessions(false);
        session.truncate(1);
        asks.open[0].session = session[0].key.clone();
        asks.apply(&mut session, false);
        let shown = session[0].ask.clone().unwrap();
        assert_eq!(shown.short_answers(&shown.short_questions().unwrap()).unwrap(), ["Drink: Coffee", "Snacks: Nuts, Fruit, Kimchi", "Where: Outside"]);

        assert_eq!(say(&mut asks, Said::Back(3)), (Some(2), false));
        assert_eq!(say(&mut asks, Said::Pick(2, 0)), (Some(3), false), "an option takes the place of the own words");
        assert_eq!(say(&mut asks, Said::Next(3)), (None, true));
        assert!(asks.open.is_empty());
        let given = sent.borrow()[0].clone();
        let said: Value = serde_json::from_str(&reply(&ask, &Answer::new(&Said::Deny, &given, ask.clone())).unwrap()).unwrap();
        assert_eq!(said.pointer("/hookSpecificOutput/decision/updatedInput/answers"), Some(&json!({"Drink?": "Coffee", "Snacks?": "Nuts, Fruit, Kimchi", "Where?": "Here"})));
    }

    #[test]
    fn a_single_question_goes_out_at_once() {
        let mut input = three().input;
        input["questions"].as_array_mut().unwrap().truncate(2);
        for (which, clicks) in [(0, vec![Said::Pick(0, 0)]), (0, vec![Said::Write(0, "Milk".into()), Said::Next(0)]), (1, vec![Said::Pick(0, 1), Said::Pick(0, 2), Said::Next(0)])] {
            let ask = demo("s", "AskUserQuestion", json!({"questions": [input["questions"][which]]}));
            let mut asks = Asks { open: vec![ask.clone()], ..Default::default() };
            let out: Vec<bool> = clicks.iter().map(|c| asks.answer_with(&ask.id, c, |_, _, _| Ok(()))).collect();
            assert!(out.iter().rev().skip(1).all(|o| !o) && out.last() == Some(&true), "{clicks:?}");
        }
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
