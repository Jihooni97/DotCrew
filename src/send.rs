//! Sends what the person writes in DotCrew to an open session of Claude Code, as the next thing to do.
//!
//! A small mod in Claude Code's own folder makes that possible, and it is only there while the person wants it.
//! Each session with the mod says that it is there in a file of its own. Words for it go into another file, which
//! the session takes away and submits as the person's own words. If a turn runs, that waits until it is over.

use crate::settings::data_dir;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const MANIFEST: &str = include_str!("send/.claude-plugin/plugin.json");
const HOOKS: &str = include_str!("send/hooks/hooks.json");
const SCRIPT: &str = include_str!("send/hooks/register.js");
/// Stands in our manifest and in no other.
const MARK: &str = "DotCrew put this here";

/// A session says every 30 seconds or so that it is there. One that was closed the hard way does not say goodbye.
const HERE_FOR: Duration = Duration::from_secs(80);
/// It looks once a second. After this long the words go back to the person.
const TAKEN_WITHIN: Duration = Duration::from_secs(15);
/// How long it stands there that the work has begun. By then the session itself shows it.
const BEGUN_FOR: Duration = Duration::from_secs(5);
/// Nobody has looked for this long: the computer has slept, and so have the sessions.
const SLEPT: Duration = Duration::from_secs(40);
/// Leftovers of sessions that are long gone.
const KEPT_FOR: Duration = Duration::from_secs(24 * 3600);
pub const LONGEST: usize = 20_000;
/// Lets a session know the mod that was open before it came. In a terminal and in the Claude app alike.
pub const CONNECT: &str = "/reload-plugins";

fn claude_folder() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join(".claude")
}

fn mod_folder(claude: &Path) -> PathBuf {
    claude.join("skills/dotcrew")
}

fn words_folder() -> PathBuf {
    data_dir().join("words")
}

/// The files of the mod. The script knows the folder where the words are, written as in every script: with "/".
fn files(words: &Path) -> [(&'static str, String); 3] {
    let words = words.to_string_lossy();
    let words = if cfg!(windows) { words.replace('\\', "/") } else { words.into_owned() };
    [
        (".claude-plugin/plugin.json", MANIFEST.into()),
        ("hooks/hooks.json", HOOKS.into()),
        ("hooks/register.js", SCRIPT.replace("\"@FOLDER@\"", &json!(words).to_string())),
    ]
}

/// A folder of the same name that somebody else has made is none of our business.
fn is_ours(folder: &Path) -> bool {
    let real = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| !m.file_type().is_symlink());
    real(folder) && std::fs::read_to_string(folder.join(".claude-plugin/plugin.json")).is_ok_and(|t| t.contains(MARK))
}

fn put_in(claude: &Path, words: &Path) -> std::io::Result<()> {
    private_folder(words)?;
    let folder = mod_folder(claude);
    for (name, content) in files(words) {
        let file = folder.join(name);
        if std::fs::read_to_string(&file).is_ok_and(|old| old == content) {
            continue;
        }
        std::fs::create_dir_all(file.parent().unwrap_or(&folder))?;
        crate::ask::put(&file, &content)?;
    }
    Ok(())
}

/// Only our own files go. A folder in which there is something else stays.
fn take_out(claude: &Path, words: &Path) -> std::io::Result<()> {
    let folder = mod_folder(claude);
    // The manifest goes last: with it the folder is still known as ours if this fails halfway.
    for (name, _) in files(words).iter().rev() {
        match std::fs::remove_file(folder.join(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    for dir in ["hooks", ".claude-plugin", ""] {
        let _ = std::fs::remove_dir(folder.join(dir));
    }
    let _ = std::fs::remove_dir_all(words);
    Ok(())
}

fn private_folder(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    #[cfg(unix)]
    std::fs::set_permissions(folder, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(())
}

pub fn is_on() -> bool {
    is_ours(&mod_folder(&claude_folder()))
}

pub fn set(on: bool) -> Result<(), String> {
    set_in(&claude_folder(), &words_folder(), on)
}

fn set_in(claude: &Path, words: &Path, on: bool) -> Result<(), String> {
    let folder = mod_folder(claude);
    let ours = is_ours(&folder);
    if on {
        if !claude.is_dir() {
            return Err("~/.claude".into());
        }
        if !ours && std::fs::symlink_metadata(&folder).is_ok() {
            return Err("~/.claude/skills/dotcrew".into());
        }
        return put_in(claude, words).map_err(|e| {
            if !ours {
                let _ = take_out(claude, words);
            }
            e.to_string()
        });
    }
    if ours { take_out(claude, words).map_err(|e| e.to_string()) } else { Ok(()) }
}

/// At the start: a newer DotCrew may bring a newer mod.
pub fn keep() {
    if is_on() {
        if let Err(e) = put_in(&claude_folder(), &words_folder()) {
            eprintln!("next task: {e}");
        }
    }
}

/// The name of the session that belongs to a transcript.
pub fn id_of(key: &str) -> Option<&str> {
    let id = Path::new(key).file_stem()?.to_str()?;
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then_some(id)
}

/// Why the words came back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// The session did not take them.
    NotTaken,
    /// The person stopped the session, and Claude Code then wants to hear from them there first.
    Stopped,
    /// They stood in line, and the person took them out or stopped the turn.
    Removed,
    Closed,
    Other(String),
}

impl Why {
    fn of(text: &str) -> Why {
        match text {
            t if t.contains("nobody has sent input since") => Why::Stopped,
            t if t.contains("removed from the queue") => Why::Removed,
            "too old" => Why::NotTaken,
            other => Why::Other(other.chars().take(200).collect()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The session has not looked yet. The person can still have the words back.
    Sent,
    /// The session has them and begins when it can.
    Taken,
    Begun,
}

#[derive(Clone, Debug)]
pub struct Message {
    id: String,
    pub text: String,
    pub step: Step,
    since: Instant,
    /// How long the transcript was by then. What stands after this may be these words.
    from: u64,
    /// It stood in the line of the session, and goes back there if it is refused.
    in_line: bool,
}

impl Message {
    /// These words of the transcript, which begin there, are the ones that were sent.
    pub fn is(&self, at: u64, words: &str) -> bool {
        at >= self.from && words.trim() == self.text
    }
}

/// What is written and what is on its way, by session.
#[derive(Default)]
pub struct Outbox {
    folder: PathBuf,
    /// The sessions that take words, and their folders.
    here: HashMap<String, String>,
    /// A new session is on its way: look often.
    pub expects: bool,
    pub drafts: HashMap<String, String>,
    pub sent: HashMap<String, Message>,
    pub returned: HashMap<String, Why>,
    /// What came back from the lines: the session, the words, and why. Without a reason the person took it back.
    pub to_line: Vec<(String, String, Option<Why>)>,
    /// When something was sent last, by session. Milliseconds.
    sent_at: HashMap<String, i64>,
    looked: Option<Instant>,
    /// The same by the clock on the wall, which goes on while the computer sleeps.
    looked_at: Option<SystemTime>,
    /// The computer has slept until then.
    woke: Option<Instant>,
    count: u32,
}

impl Outbox {
    pub fn new() -> Outbox {
        let outbox = Outbox { folder: words_folder(), ..Default::default() };
        outbox.tidy_up();
        outbox
    }

    /// Words from an earlier run must not go out now, and nobody waits for their answers.
    fn tidy_up(&self) {
        for entry in std::fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age > KEPT_FOR);
            if old || entry.path().extension().is_none_or(|e| e != "here") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    fn file(&self, id: &str, kind: &str) -> PathBuf {
        self.folder.join(format!("{id}.{kind}"))
    }

    /// Whether this session takes words.
    pub fn is_here(&self, key: &str) -> bool {
        id_of(key).is_some_and(|id| self.here.contains_key(id))
    }

    /// Right after the computer has slept nobody knows yet which sessions are still open.
    pub fn is_waking(&self) -> bool {
        self.woke.is_some_and(|at| at.elapsed() < HERE_FOR)
    }

    /// The sessions that take words now.
    pub fn all_here(&self) -> HashSet<String> {
        self.here.keys().cloned().collect()
    }

    /// A session in this folder that was not there before.
    pub fn newcomer(&self, before: &HashSet<String>, folder: &str) -> Option<String> {
        let real = |f: &str| std::fs::canonicalize(f).unwrap_or_else(|_| f.into());
        let wanted = real(folder);
        self.here.iter().find(|(id, at)| !before.contains(*id) && !at.is_empty() && real(at) == wanted).map(|(id, _)| id.clone())
    }

    /// The list knows this session under another name than the one that was made up for it.
    pub fn rename(&mut self, old: &str, new: &str) {
        if let Some(m) = self.sent.remove(old) {
            self.sent.insert(new.into(), m);
        }
        if let Some(d) = self.drafts.remove(old) {
            self.drafts.insert(new.into(), d);
        }
        if let Some(w) = self.returned.remove(old) {
            self.returned.insert(new.into(), w);
        }
    }

    /// What keeps these words from being sent.
    pub fn trouble(text: &str) -> Option<Trouble> {
        let text = text.trim();
        if text.is_empty() {
            Some(Trouble::Empty)
        } else if text.starts_with('/') {
            Some(Trouble::Command)
        } else {
            None
        }
    }

    /// Something is on its way to this session and has not begun, so nothing else can go.
    pub fn waits(&self, key: &str) -> bool {
        self.sent.get(key).is_some_and(|m| m.step != Step::Begun)
    }

    /// Sends the draft of this session.
    pub fn send(&mut self, key: &str) {
        let Some(draft) = self.drafts.get(key).cloned() else { return };
        self.post(key, &draft, false);
    }

    /// When something was sent to this session last, in milliseconds.
    pub fn sent_at(&self, key: &str) -> Option<i64> {
        self.sent_at.get(key).copied()
    }

    /// What came from a line and is not in the hands of its session yet.
    pub fn not_taken(&self) -> impl Iterator<Item = (&str, &str)> {
        self.sent.iter().filter(|(_, m)| m.in_line && m.step == Step::Sent).map(|(key, m)| (key.as_str(), m.text.as_str()))
    }

    /// Sends the next one of a line. The draft stays as it is.
    pub fn send_next(&mut self, key: &str, text: &str) {
        self.post(key, text, true);
    }

    fn post(&mut self, key: &str, text: &str, in_line: bool) {
        let id = id_of(key).map(String::from).filter(|id| self.here.contains_key(id));
        let Some(id) = id.filter(|_| !self.waits(key) && Outbox::trouble(text).is_none()) else {
            if in_line {
                self.to_line.push((key.into(), text.into(), Some(Why::NotTaken)));
            }
            return;
        };
        let text: String = text.trim().chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
        self.count += 1;
        let at = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        let from = std::fs::metadata(key).map_or(0, |m| m.len());
        let message = Message { id: format!("{at}-{}", self.count), text, step: Step::Sent, since: Instant::now(), from, in_line };
        self.returned.remove(key);
        let _ = std::fs::remove_file(self.file(&id, "state"));
        let content = json!({"id": message.id, "at": at, "text": message.text}).to_string();
        match crate::ask::put(&self.file(&id, "json"), &content) {
            Ok(()) => {
                if !in_line {
                    self.drafts.remove(key);
                }
                self.sent_at.insert(key.into(), at as i64);
                self.sent.insert(key.into(), message);
            }
            Err(e) if in_line => self.to_line.push((key.into(), message.text, Some(Why::Other(e.to_string())))),
            Err(e) => {
                self.returned.insert(key.into(), Why::Other(e.to_string()));
            }
        }
        self.looked = None;
    }

    /// Takes the words back, if the session has not got them yet.
    pub fn take_back(&mut self, key: &str, why: Option<Why>) -> bool {
        let Some(id) = id_of(key).map(String::from) else { return false };
        // Whoever moves the file first has the words.
        let mine = self.file(&id, "back");
        if self.sent.get(key).is_none_or(|m| m.step != Step::Sent) || std::fs::rename(self.file(&id, "json"), &mine).is_err() {
            return false;
        }
        let _ = std::fs::remove_file(mine);
        self.give_back(key, why);
        true
    }

    fn give_back(&mut self, key: &str, why: Option<Why>) {
        let Some(message) = self.sent.remove(key) else { return };
        if message.in_line {
            self.to_line.push((key.into(), message.text, why));
            return;
        }
        let draft = self.drafts.entry(key.into()).or_default();
        // The person may have written something else in the meantime.
        *draft = if draft.trim().is_empty() { message.text } else { format!("{}\n\n{draft}", message.text) };
        if let Some(why) = why {
            self.returned.insert(key.into(), why);
        }
    }

    /// Something is on its way, so it is worth to look often.
    pub fn is_busy(&self) -> bool {
        !self.sent.is_empty() || self.expects
    }

    /// Looks who is there and what became of the words.
    pub fn look(&mut self) {
        let pause = Duration::from_millis(if self.is_busy() { 300 } else { 2000 });
        if self.looked.is_some_and(|at| at.elapsed() < pause) {
            return;
        }
        self.looked = Some(Instant::now());
        let now = SystemTime::now();
        if self.looked_at.replace(now).and_then(|at| now.duration_since(at).ok()).is_some_and(|gap| gap > SLEPT) {
            self.woke = Some(Instant::now());
        }
        self.here.clear();
        for entry in std::fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".here")) else { continue };
            // A clock that was set back must not hide a session.
            let fresh = entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().map_or(true, |age| age < HERE_FOR));
            if fresh {
                self.here.insert(id.into(), std::fs::read_to_string(entry.path()).unwrap_or_default());
            }
        }
        for key in self.sent.keys().cloned().collect::<Vec<_>>() {
            self.follow(&key);
        }
    }

    fn follow(&mut self, key: &str) {
        let Some(id) = id_of(key).map(String::from) else { return };
        let file = self.file(&id, "state");
        let said = std::fs::read(&file).ok().and_then(|t| serde_json::from_slice::<Value>(&t).ok());
        let is_here = self.here.contains_key(&id);
        let there = self.file(&id, "json").exists();
        let Some(message) = self.sent.get_mut(key) else { return };
        let text = |key: &str| said.as_ref().and_then(|v| v.get(key)?.as_str()).unwrap_or_default();
        let state = if text("id") == message.id { text("state") } else { "" };
        let next = match state {
            "refused" => {
                let why = Why::of(text("why"));
                let _ = std::fs::remove_file(file);
                self.give_back(key, Some(why));
                return;
            }
            "begun" => Step::Begun,
            "taken" => Step::Taken,
            // Also when it has just moved the file and is about to say so.
            _ => Step::Sent,
        };
        if next != message.step {
            message.step = next;
            message.since = Instant::now();
        }
        match next {
            Step::Begun if message.since.elapsed() > BEGUN_FOR => {
                self.sent.remove(key);
                let _ = std::fs::remove_file(file);
            }
            Step::Sent if message.since.elapsed() > TAKEN_WITHIN => {
                if self.take_back(key, Some(Why::NotTaken)) {
                    // The session did not look in time.
                } else if !there {
                    self.give_back(key, Some(Why::NotTaken));
                }
            }
            Step::Taken if !is_here && message.since.elapsed() > TAKEN_WITHIN => self.give_back(key, Some(Why::Closed)),
            _ => {}
        }
    }

    /// Sample sessions that take words, for pictures. 1: nothing written, 2: words, 3: they wait, 4: they came back, 5: not one is
    /// connected yet.
    #[cfg(debug_assertions)]
    pub fn demo(which: usize, keys: &[String], ko: bool) -> Outbox {
        let mut outbox = Outbox { here: keys.iter().filter_map(|k| id_of(k)).map(|id| (id.into(), String::new())).collect(), looked: Some(Instant::now() + Duration::from_secs(3600)), ..Default::default() };
        let text = if ko { "좋아. 이제 환불 화면에도 같은 테스트를 추가하고, 다 통과하면 바뀐 점을 짧게 정리해 줘." } else { "Good. Now add the same tests for the refund page, and when they all pass, sum up briefly what has changed." };
        for key in keys {
            match which {
                5 => outbox.here.clear(),
                2 => drop(outbox.drafts.insert(key.clone(), text.into())),
                3 => drop(outbox.sent.insert(key.clone(), Message { id: String::new(), text: text.into(), step: Step::Taken, since: Instant::now(), from: 0, in_line: false })),
                4 => {
                    outbox.drafts.insert(key.clone(), text.into());
                    outbox.returned.insert(key.clone(), Why::Stopped);
                }
                _ => {}
            }
        }
        outbox
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Empty,
    /// Claude Code takes commands only from its own prompt.
    Command,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dotcrew-send-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn all_files(dir: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(dir).into_iter().flatten().flatten().flat_map(|e| if e.path().is_dir() { all_files(&e.path()) } else { vec![e.path()] }).collect()
    }

    #[test]
    fn the_mod_comes_and_goes_without_a_trace() {
        let dir = place("mod");
        let (claude, words) = (dir.join("claude"), dir.join(if cfg!(windows) { "it's ${mine}/words" } else { "it's \"mine\"\\/words" }));
        assert!(set_in(&claude, &words, true).is_err(), "no Claude Code here");
        assert!(!claude.exists());
        std::fs::create_dir_all(claude.join("skills/other")).unwrap();
        std::fs::write(claude.join("skills/other/SKILL.md"), "x").unwrap();
        set_in(&claude, &words, true).unwrap();
        assert!(is_ours(&mod_folder(&claude)) && words.is_dir());
        let script = std::fs::read_to_string(mod_folder(&claude).join("hooks/register.js")).unwrap();
        let line = script.lines().find_map(|l| l.strip_prefix("const FOLDER = ")).unwrap();
        let folder: String = serde_json::from_str(line).unwrap();
        assert_eq!(folder, if cfg!(windows) { words.to_string_lossy().replace('\\', "/") } else { words.to_string_lossy().into_owned() });
        assert!(!script.contains("@FOLDER@"));
        // Again, after an update of the app.
        std::fs::write(mod_folder(&claude).join("hooks/register.js"), "old").unwrap();
        set_in(&claude, &words, true).unwrap();
        assert_eq!(std::fs::read_to_string(mod_folder(&claude).join("hooks/register.js")).unwrap(), script);
        set_in(&claude, &words, false).unwrap();
        assert_eq!(all_files(&claude), vec![claude.join("skills/other/SKILL.md")]);
        assert!(!mod_folder(&claude).exists() && !words.exists());
        set_in(&claude, &words, false).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_somebody_else_made_stays() {
        let dir = place("other");
        let (claude, words) = (dir.join("claude"), dir.join("words"));
        let folder = mod_folder(&claude);
        std::fs::create_dir_all(folder.join(".claude-plugin")).unwrap();
        let theirs = folder.join(".claude-plugin/plugin.json");
        std::fs::write(&theirs, "{\"name\":\"dotcrew\"}").unwrap();
        assert!(set_in(&claude, &words, true).is_err());
        set_in(&claude, &words, false).unwrap();
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "{\"name\":\"dotcrew\"}");
        // Something of the person inside of our folder.
        std::fs::remove_file(&theirs).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        set_in(&claude, &words, true).unwrap();
        std::fs::write(folder.join("notes.txt"), "mine").unwrap();
        set_in(&claude, &words, false).unwrap();
        assert_eq!(all_files(&claude), vec![folder.join("notes.txt")]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_not_ours() {
        let dir = place("link");
        let (claude, words, elsewhere) = (dir.join("claude"), dir.join("words"), dir.join("elsewhere"));
        std::fs::create_dir_all(claude.join("skills")).unwrap();
        std::fs::create_dir_all(elsewhere.join(".claude-plugin")).unwrap();
        std::fs::write(elsewhere.join(".claude-plugin/plugin.json"), MANIFEST).unwrap();
        std::os::unix::fs::symlink(&elsewhere, mod_folder(&claude)).unwrap();
        assert!(set_in(&claude, &words, true).is_err());
        set_in(&claude, &words, false).unwrap();
        assert_eq!(all_files(&elsewhere).len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    const KEY: &str = "/home/.claude/projects/-work/3a8b-01.jsonl";

    fn outbox(name: &str) -> Outbox {
        let folder = place(name);
        std::fs::write(folder.join("3a8b-01.here"), "").unwrap();
        let mut o = Outbox { folder, ..Default::default() };
        o.look();
        o
    }

    fn look(o: &mut Outbox) {
        o.looked = None;
        o.look();
    }

    /// What the session does: it takes the file away and says so.
    fn session(o: &Outbox, state: &str, why: &str) {
        let id = o.sent[KEY].id.clone();
        let _ = std::fs::remove_file(o.file("3a8b-01", "json"));
        std::fs::write(o.file("3a8b-01", "state"), json!({"id": id, "state": state, "why": why}).to_string()).unwrap();
    }

    #[test]
    fn words_go_out_once_and_word_for_word() {
        let mut o = outbox("out");
        assert!(o.is_here(KEY) && !o.is_here("/home/other.jsonl"));
        o.drafts.insert(KEY.into(), "  첫 줄 \"따옴표\"\n둘째 줄\u{7}  ".into());
        o.send(KEY);
        let v: Value = serde_json::from_slice(&std::fs::read(o.file("3a8b-01", "json")).unwrap()).unwrap();
        assert_eq!(v["text"], "첫 줄 \"따옴표\"\n둘째 줄");
        assert!(o.drafts.is_empty() && o.sent[KEY].step == Step::Sent);
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(o.file("3a8b-01", "json")).unwrap().permissions()) & 0o777, 0o600);
        // Nothing more goes out while this one is on its way.
        o.drafts.insert(KEY.into(), "next".into());
        o.send(KEY);
        assert_eq!(o.drafts[KEY], "next");
        session(&o, "taken", "");
        look(&mut o);
        assert_eq!(o.sent[KEY].step, Step::Taken);
        assert!(!o.take_back(KEY, None), "the session has them");
        session(&o, "begun", "");
        look(&mut o);
        assert_eq!(o.sent[KEY].step, Step::Begun);
        o.sent.get_mut(KEY).unwrap().since -= BEGUN_FOR * 2;
        look(&mut o);
        assert!(o.sent.is_empty() && !o.file("3a8b-01", "state").exists());
        assert_eq!(o.drafts[KEY], "next");
        std::fs::remove_dir_all(&o.folder).unwrap();
    }

    #[test]
    fn words_come_back_when_they_are_not_taken() {
        let mut o = outbox("back");
        let write = |o: &mut Outbox| {
            o.drafts.insert(KEY.into(), "do it".into());
            o.send(KEY);
        };
        write(&mut o);
        assert!(o.take_back(KEY, None));
        assert_eq!((o.drafts[KEY].as_str(), o.returned.get(KEY)), ("do it", None));
        assert!(!o.file("3a8b-01", "json").exists());
        // Nobody looks.
        write(&mut o);
        o.sent.get_mut(KEY).unwrap().since -= TAKEN_WITHIN * 2;
        look(&mut o);
        assert_eq!((o.drafts[KEY].as_str(), o.returned.get(KEY)), ("do it", Some(&Why::NotTaken)));
        assert!(!o.file("3a8b-01", "json").exists());
        // Stopped by the person, who has written something else since.
        write(&mut o);
        assert!(o.returned.is_empty());
        o.drafts.insert(KEY.into(), "more".into());
        session(&o, "refused", "the session was stopped and nobody has sent input since");
        look(&mut o);
        assert_eq!((o.drafts[KEY].as_str(), o.returned.get(KEY)), ("do it\n\nmore", Some(&Why::Stopped)));
        // The session was closed.
        write(&mut o);
        session(&o, "taken", "");
        std::fs::remove_file(o.file("3a8b-01", "here")).unwrap();
        look(&mut o);
        assert!(o.drafts.is_empty());
        o.sent.get_mut(KEY).unwrap().since -= TAKEN_WITHIN * 2;
        look(&mut o);
        assert_eq!((o.drafts[KEY].as_str(), o.returned.get(KEY)), ("do it", Some(&Why::Closed)));
        std::fs::remove_dir_all(&o.folder).unwrap();
    }

    #[test]
    fn an_answer_to_earlier_words_is_not_for_these() {
        let mut o = outbox("earlier");
        o.drafts.insert(KEY.into(), "one".into());
        o.send(KEY);
        std::fs::write(o.file("3a8b-01", "state"), "{\"id\":\"other\",\"state\":\"refused\"}").unwrap();
        look(&mut o);
        assert_eq!(o.sent[KEY].step, Step::Sent);
        o.tidy_up();
        assert_eq!(all_files(&o.folder), vec![o.file("3a8b-01", "here")], "a new start sends nothing old");
        std::fs::remove_dir_all(&o.folder).unwrap();
    }

    #[test]
    fn only_words_for_a_session_that_is_there() {
        assert_eq!(Outbox::trouble(" \n"), Some(Trouble::Empty));
        assert_eq!(Outbox::trouble(" /clear"), Some(Trouble::Command));
        assert_eq!(Outbox::trouble("fix src/a.rs"), None);
        assert_eq!(id_of("C:/x/3a8b-01.jsonl"), Some("3a8b-01"));
        assert_eq!(id_of("/x/..jsonl"), None);
        let mut o = outbox("gone");
        std::fs::File::options().write(true).open(o.file("3a8b-01", "here")).unwrap().set_modified(SystemTime::now() - HERE_FOR * 2).unwrap();
        look(&mut o);
        o.drafts.insert(KEY.into(), "hello".into());
        o.send(KEY);
        assert!(!o.is_here(KEY) && o.sent.is_empty() && o.drafts[KEY] == "hello");
        std::fs::remove_dir_all(&o.folder).unwrap();
    }

    #[test]
    fn a_sleep_of_the_computer_is_noticed() {
        let mut o = outbox("sleep");
        look(&mut o);
        look(&mut o);
        assert!(!o.is_waking());
        o.looked_at = Some(SystemTime::now() - Duration::from_secs(7200));
        look(&mut o);
        assert!(o.is_waking());
        look(&mut o);
        assert!(o.is_waking(), "the sessions need a while to say that they are there");
        std::fs::remove_dir_all(&o.folder).unwrap();
    }

    #[test]
    fn a_new_session_is_found_by_its_folder() {
        let mut o = outbox("new");
        let (work, other) = (o.folder.join("work"), o.folder.join("other"));
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let work = work.to_string_lossy().into_owned();
        std::fs::write(o.file("old-1", "here"), &work).unwrap();
        look(&mut o);
        let before = o.all_here();
        assert_eq!(before.len(), 2);
        assert_eq!(o.newcomer(&before, &work), None, "it was there before");
        // One in another folder, and one from an older mod that does not say where it is.
        std::fs::write(o.file("new-1", "here"), other.to_string_lossy().as_bytes()).unwrap();
        std::fs::write(o.file("new-2", "here"), "").unwrap();
        look(&mut o);
        assert_eq!(o.newcomer(&before, &work), None);
        std::fs::write(o.file("new-3", "here"), &work).unwrap();
        look(&mut o);
        assert_eq!(o.newcomer(&before, &work).as_deref(), Some("new-3"));
        std::fs::remove_dir_all(&o.folder).unwrap();
    }

    #[test]
    fn words_follow_a_session_to_its_name_in_the_list() {
        let mut o = outbox("name");
        o.drafts.insert("3a8b-01.jsonl".into(), "one".into());
        o.send("3a8b-01.jsonl");
        assert!(o.waits("3a8b-01.jsonl"));
        o.drafts.insert("3a8b-01.jsonl".into(), "two".into());
        o.rename("3a8b-01.jsonl", KEY);
        assert!(o.waits(KEY) && !o.waits("3a8b-01.jsonl"));
        assert_eq!(o.drafts.get(KEY).map(String::as_str), Some("two"));
        session(&o, "begun", "");
        look(&mut o);
        assert!(!o.waits(KEY), "the next words can go");
        // The transcript says it a moment before the session does. Earlier words can be the same.
        o.sent.get_mut(KEY).unwrap().from = 100;
        assert!(o.sent[KEY].is(100, "one\n") && !o.sent[KEY].is(40, "one") && !o.sent[KEY].is(100, "two"));
        std::fs::remove_dir_all(&o.folder).unwrap();
    }
}
