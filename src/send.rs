//! Sends what the person writes in DotCrew to an open session of Claude Code, as the next thing to do.
//!
//! A small mod in Claude Code's own folder makes that possible, and it is only there while the person wants it.
//! Each session with the mod says that it is there in a file of its own. Words for it go into another file, which
//! the session takes away and submits as the person's own words. If a turn runs, that waits until it is over.
//!
//! Codex has a queue of its own for this and needs no mod (`codex_say.rs`). Both look the same to the rest of DotCrew.

use crate::codex_say::{self, Said};
use crate::hand::{Do, Reply};
use crate::settings::data_dir;
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, TryRecvError};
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
/// A session waits a little longer than this for what became of its page.
const PAGE_WITHIN: Duration = Duration::from_secs(9);
/// It hears that it takes too long a little before it gives up. Milliseconds.
const ANSWER_BEFORE: u64 = 1500;
/// Sessions often do one thing after the other in a page. For so long after one the next is noticed soon.
const QUICK_FOR: Duration = Duration::from_secs(20);
/// Nobody waits for a page any more that was asked for so long ago.
const PAGE_OLD: u64 = 13_000;
/// How often a session hears that somebody looks at its chat. It believes that for three times as long.
const TELL_EVERY: Duration = Duration::from_secs(4);
/// Words that have not grown for so long are in the transcript, or will never be complete. Milliseconds.
const LIVE_FOR: u64 = 15_000;
/// Pictures from the clipboard that were given to a session.
const PASTED_FOR: Duration = Duration::from_secs(14 * 24 * 3600);
/// Leftovers of sessions that are long gone.
const KEPT_FOR: Duration = Duration::from_secs(24 * 3600);
/// A session reads no more of a file at once.
const BIGGEST: usize = 3_500_000;
const MOST_FILES: usize = 20;
/// How long it is known whether a Codex has a session open.
const OPEN_FOR: Duration = Duration::from_secs(2);
/// A Codex that is free takes its next words within a few seconds. An older one never does.
const CODEX_TAKES_WITHIN: Duration = Duration::from_secs(60);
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
    /// There is no Codex on this computer that could be asked.
    NoCodex,
    /// It has no queue yet.
    OldCodex,
    /// A pasted text, and this session cannot be given a file.
    TooLong,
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
    /// As the person sees it. The signs stand for long texts that were pasted.
    pub text: String,
    /// With those texts.
    whole: String,
    pub step: Step,
    since: Instant,
    /// How long the transcript was by then. What stands after this may be these words.
    from: u64,
    /// It stood in the line of the session, and goes back there if it is refused.
    in_line: bool,
    /// For the turn that runs, and not after it.
    pub now: bool,
}

/// Words on their way to a Codex.
#[derive(Default)]
struct Way {
    /// It was asked something and has not answered yet.
    hears: Option<Receiver<Said>>,
    /// Their name in the queue of Codex, and the program that has put them there.
    queued: Option<(String, PathBuf)>,
    /// They are to come back, and why.
    back: Option<Option<Why>>,
    /// They are no longer in the queue. If the session does not show them soon, somebody has taken them out.
    gone: Option<Instant>,
    /// The session has nothing to do since then, and still does not take them.
    rests: Option<Instant>,
    /// No Codex has the session open since then.
    closed: Option<Instant>,
    /// The transcript was looked through up to here.
    read_to: u64,
}

impl Way {
    /// Whether the session has begun with the words of this name. Looks at what is new in its transcript.
    fn has_begun(&mut self, key: &str, name: &str) -> bool {
        let Ok(mut file) = std::fs::File::open(key) else { return false };
        let mut new = Vec::new();
        if file.seek(SeekFrom::Start(self.read_to)).is_err() || file.read_to_end(&mut new).is_err() {
            return false;
        }
        // The last line may still be on its way.
        let whole = new.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        self.read_to += whole as u64;
        let is_it = |line: &str| {
            let v = serde_json::from_str::<Value>(line).unwrap_or_default();
            v.pointer("/payload/item/client_id").or(v.pointer("/payload/client_id")).and_then(Value::as_str) == Some(name)
        };
        String::from_utf8_lossy(&new[..whole]).lines().any(|l| l.contains(name) && is_it(l))
    }
}

/// Whether this is a session of Codex, which gets its words in another way.
pub fn is_codex(key: &str) -> bool {
    codex_say::id_of(key).is_some()
}

/// A session that takes words.
#[derive(Clone, Debug, Default)]
struct Here {
    folder: String,
    /// What its mod can do, word by word. Empty for one from before 0.1.35, until the session loads the new one.
    able: String,
}

impl Here {
    fn of(text: &str) -> Here {
        let (folder, able) = text.split_once('\n').unwrap_or((text, ""));
        Here { folder: folder.into(), able: able.into() }
    }

    fn can(&self, what: &str) -> bool {
        self.able.split(' ').any(|a| a == what)
    }
}

/// Something that a session does when it hears "/" and this name.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct Command {
    pub name: String,
    #[serde(default)]
    pub about: String,
}

/// The name in "/name and more".
pub fn command_in(text: &str) -> Option<&str> {
    text.trim().strip_prefix('/')?.split_whitespace().next()
}

/// When a turn of this session was ended from here. Its transcript does not tell.
pub fn stopped_at(id: &str) -> Option<DateTime<Utc>> {
    let text = std::fs::read_to_string(words_folder().join(format!("{id}.stopped"))).ok()?;
    DateTime::from_timestamp_millis(text.trim().parse().ok()?)
}

fn millis() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

/// Whether the person wants to see what they could say next.
pub static GUESSES: AtomicBool = AtomicBool::new(true);

/// The words that the agent is writing, as its session tells them while somebody looks at the chat.
pub struct Live {
    folder: PathBuf,
    id: String,
    told: Option<Instant>,
    /// The session has the mod.
    is_here: bool,
}

impl Live {
    pub fn of(key: &str) -> Option<Live> {
        Some(Live { folder: words_folder(), id: id_of(key)?.into(), told: None, is_here: false })
    }

    fn file(&self, kind: &str) -> PathBuf {
        self.folder.join(format!("{}.{kind}", self.id))
    }

    /// Says from time to time that somebody looks, and returns what is being written.
    pub fn look(&mut self) -> Option<String> {
        if self.told.is_none_or(|at| at.elapsed() > TELL_EVERY) {
            self.told = Some(Instant::now());
            // Without the mod, or once it is switched off, writing would only leave files behind.
            self.is_here = self.file("here").exists();
            if self.is_here {
                // An older mod would not understand the second word.
                let guesses = GUESSES.load(Relaxed) && std::fs::read_to_string(self.file("here")).is_ok_and(|t| Here::of(&t).can("next"));
                let _ = crate::ask::put(&self.file("watch"), &format!("{}{}", millis(), if guesses { " next" } else { "" }));
            }
        }
        if !self.is_here {
            return None;
        }
        let v: Value = serde_json::from_slice(&std::fs::read(self.file("live")).ok()?).ok()?;
        let is_new = millis().saturating_sub(v.get("at")?.as_u64()?) < LIVE_FOR;
        v.get("text")?.as_str().filter(|t| is_new && !t.trim().is_empty()).map(String::from)
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        for kind in ["watch", "live"] {
            let _ = std::fs::remove_file(self.file(kind));
        }
    }
}

impl Message {
    /// What stands with these words in the transcript of Codex.
    fn name(&self) -> String {
        format!("dotcrew-{}", self.id)
    }

    /// These words of the transcript, which begin there, are the ones that were sent.
    pub fn is(&self, at: u64, words: &str) -> bool {
        let words = words.trim();
        // The chat keeps only the start of a very long one.
        let is_start = || words.strip_suffix('…').is_some_and(|w| w.len() > LONGEST && self.whole.starts_with(w));
        at >= self.from && (words == self.whole || is_start())
    }
}

/// A session wants to show the person a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    /// The name of the session.
    pub session: String,
    pub url: String,
    /// What it wants to do with the page that is there, instead of showing another one.
    pub act: Option<Do>,
    id: String,
    since: Instant,
    /// When the session gives up. An older mod does not say so.
    until: Option<u64>,
}

/// What became of a page that a session has asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Shown,
    Loading,
    /// The person is not looking at the chat now.
    Later,
    /// No server answers there.
    Silent,
    Trouble,
    Wrong,
    /// The list does not have this session.
    Unknown,
}

impl Shown {
    pub fn word(self) -> &'static str {
        match self {
            Shown::Shown => "shown",
            Shown::Loading => "loading",
            Shown::Later => "later",
            Shown::Silent => "silent",
            Shown::Trouble => "trouble",
            Shown::Wrong => "wrong",
            Shown::Unknown => "unknown",
        }
    }
}

impl Wish {
    pub fn age(&self) -> Duration {
        self.since.elapsed()
    }

    /// The session is about to give up.
    pub fn is_late(&self) -> bool {
        self.until.map_or(self.since.elapsed() > PAGE_WITHIN, |until| millis() + ANSWER_BEFORE > until)
    }
}

/// What is written and what is on its way, by session.
#[derive(Default)]
pub struct Outbox {
    folder: PathBuf,
    /// The sessions that take words, and their folders.
    here: HashMap<String, Here>,
    /// The commands of the sessions whose chats were open, and when they told them.
    commands: HashMap<String, (Option<SystemTime>, Vec<Command>)>,
    /// Files and pictures that go with the draft.
    pub files: HashMap<String, Vec<PathBuf>>,
    /// Pages that sessions want to show.
    pub wishes: Vec<Wish>,
    /// When the last one came.
    wished: Option<Instant>,
    /// What the person may want to say next, by session, and when that was written.
    guesses: HashMap<String, (Option<SystemTime>, String)>,
    /// A new session is on its way: look often.
    pub expects: bool,
    pub drafts: HashMap<String, String>,
    /// Long texts that were pasted into the drafts. Wherever words are kept here, only signs stand for these.
    pub pastes: crate::paste::Pastes,
    pub sent: HashMap<String, Message>,
    pub returned: HashMap<String, Why>,
    /// What came back from the lines: the session, the words, and why. Without a reason the person took it back.
    pub to_line: Vec<(String, String, Option<Why>)>,
    /// When something was sent last, by session. Milliseconds.
    sent_at: HashMap<String, i64>,
    /// What is on its way to sessions of Codex.
    ways: HashMap<String, Way>,
    /// Whether a Codex has these sessions open, and when that was looked up.
    opens: RefCell<HashMap<String, (Instant, bool)>>,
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

    /// The person has switched sending to Claude Code on or off. What concerns Codex stays.
    pub fn restart(&mut self) {
        let mut old = std::mem::replace(self, Outbox::new());
        old.pastes.retain(is_codex);
        self.pastes = old.pastes;
        fn stay<T>(all: HashMap<String, T>) -> HashMap<String, T> {
            all.into_iter().filter(|(key, _)| is_codex(key)).collect()
        }
        (self.drafts, self.files, self.sent, self.returned) = (stay(old.drafts), stay(old.files), stay(old.sent), stay(old.returned));
        (self.sent_at, self.ways, self.count) = (stay(old.sent_at), old.ways, old.count);
    }

    /// Words from an earlier run must not go out now, and nobody waits for their answers.
    fn tidy_up(&self) {
        for entry in std::fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age > KEPT_FOR);
            if old || entry.path().extension().is_none_or(|e| e != "here" && e != "stopped" && e != "commands") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        for entry in std::fs::read_dir(pasted_folder()).into_iter().flatten().flatten() {
            if entry.metadata().and_then(|m| m.modified()).ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age > PASTED_FOR) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    fn file(&self, id: &str, kind: &str) -> PathBuf {
        self.folder.join(format!("{id}.{kind}"))
    }

    /// Whether this session takes words.
    pub fn is_here(&self, key: &str) -> bool {
        if is_codex(key) {
            return self.is_open(key);
        }
        id_of(key).is_some_and(|id| self.here.contains_key(id))
    }

    fn is_open(&self, key: &str) -> bool {
        let mut opens = self.opens.borrow_mut();
        if let Some((_, open)) = opens.get(key).filter(|(at, _)| at.elapsed() < OPEN_FOR) {
            return *open;
        }
        let open = codex_say::is_open(key);
        opens.insert(key.into(), (Instant::now(), open));
        open
    }

    /// Whether the mod of this session can do that: "stop", "now", "live" or "commands".
    pub fn can(&self, key: &str, what: &str) -> bool {
        id_of(key).and_then(|id| self.here.get(id)).is_some_and(|h| h.can(what))
    }

    /// The commands of this session. Empty until its chat was open for a moment.
    pub fn commands(&self, key: &str) -> &[Command] {
        id_of(key).and_then(|id| self.commands.get(id)).map_or(&[], |(_, all)| all)
    }

    /// Ends the turn that runs.
    pub fn stop(&mut self, key: &str) {
        let Some(id) = id_of(key).filter(|_| self.can(key, "stop")) else { return };
        if let Err(e) = crate::ask::put(&self.file(id, "stop"), &json!({"at": millis()}).to_string()) {
            eprintln!("stop: {e}");
        }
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
        self.here.iter().find(|(id, h)| !before.contains(*id) && !h.folder.is_empty() && real(&h.folder) == wanted).map(|(id, _)| id.clone())
    }

    /// The list knows this session under another name than the one that was made up for it.
    pub fn rename(&mut self, old: &str, new: &str) {
        if let Some(m) = self.sent.remove(old) {
            self.sent.insert(new.into(), m);
        }
        if let Some(d) = self.drafts.remove(old) {
            self.drafts.insert(new.into(), d);
        }
        self.pastes.rename(old, new);
        if let Some(w) = self.returned.remove(old) {
            self.returned.insert(new.into(), w);
        }
        if let Some(f) = self.files.remove(old) {
            self.files.insert(new.into(), f);
        }
    }

    /// What keeps these words from being sent to this session.
    pub fn trouble(&self, key: &str, text: &str) -> Option<Trouble> {
        let text = text.trim();
        if text.is_empty() {
            Some(Trouble::Empty)
        } else if text.starts_with('/') && !self.knows(key, text) {
            Some(Trouble::Command)
        } else {
            None
        }
    }

    /// A command that this session can run from here.
    fn knows(&self, key: &str, text: &str) -> bool {
        command_in(text).is_some_and(|name| self.commands(key).iter().any(|c| c.name == name))
    }

    /// The files go into the draft, one path a line. The agent opens them there.
    pub fn pack(&mut self, key: &str, head: &str) {
        let files = self.files.remove(key).unwrap_or_default();
        if files.is_empty() {
            return;
        }
        let paths: Vec<String> = files.iter().map(|f| f.to_string_lossy().into_owned()).collect();
        let draft = self.drafts.entry(key.into()).or_default();
        *draft = format!("{}\n\n{head}\n{}", draft.trim_end(), paths.join("\n")).trim_start().into();
    }

    /// Before a field sees the keys: long texts from the clipboard become signs, and what is too long for a message goes
    /// along as a file, if it can.
    pub fn takes_paste(&mut self, ui: &egui::Ui, key: &str, id: egui::Id, draft: &str, ko: bool, takes_files: bool) {
        for text in self.pastes.before_field(ui, key, id, draft, ko) {
            let has_room = takes_files && self.files.get(key).is_none_or(|f| f.len() < MOST_FILES);
            match if has_room { keep_text(&text).map_err(Why::Other) } else { Err(Why::TooLong) } {
                Ok(file) => self.attach(key, [file]),
                Err(why) => drop(self.returned.insert(key.into(), why)),
            }
        }
    }

    /// Adds files to the draft, each only once.
    pub fn attach(&mut self, key: &str, files: impl IntoIterator<Item = PathBuf>) {
        let all = self.files.entry(key.into()).or_default();
        for file in files {
            if !all.contains(&file) && all.len() < MOST_FILES {
                all.push(file);
            }
        }
    }

    /// Something is on its way to this session and has not begun, so nothing else can go.
    pub fn waits(&self, key: &str) -> bool {
        self.sent.get(key).is_some_and(|m| m.step != Step::Begun)
    }

    /// Sends the draft of this session.
    pub fn send(&mut self, key: &str) {
        let Some(draft) = self.drafts.get(key).cloned() else { return };
        self.post(key, &draft, false, false);
    }

    /// Sends the draft into the turn that runs.
    pub fn send_now(&mut self, key: &str) {
        let Some(draft) = self.drafts.get(key).cloned().filter(|_| self.can(key, "now")) else { return };
        self.post(key, &draft, false, true);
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
        self.post(key, text, true, false);
    }

    fn post(&mut self, key: &str, text: &str, in_line: bool, now: bool) {
        let id = id_of(key).map(String::from).filter(|_| self.is_here(key));
        let Some(id) = id.filter(|_| !self.waits(key) && self.trouble(key, text).is_none()) else {
            if in_line {
                self.to_line.push((key.into(), text.into(), Some(Why::NotTaken)));
            }
            return;
        };
        let clean = |text: &str| -> String { text.trim().chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect() };
        let (text, whole) = (clean(text), clean(&self.pastes.unfold(key, text)));
        self.count += 1;
        let at = millis();
        let command = text.starts_with('/');
        let from = std::fs::metadata(key).map_or(0, |m| m.len());
        let message = Message { id: format!("{at}-{}", self.count), text, whole, step: Step::Sent, since: Instant::now(), from, in_line, now };
        self.returned.remove(key);
        if is_codex(key) {
            let name = message.name();
            self.ways.insert(key.into(), Way { hears: Some(codex_say::send(key, &name, &message.whole)), read_to: from, ..Default::default() });
            if !in_line {
                self.drafts.remove(key);
            }
            self.sent_at.insert(key.into(), at as i64);
            self.sent.insert(key.into(), message);
            self.looked = None;
            return;
        }
        let _ = std::fs::remove_file(self.file(&id, "state"));
        let content = json!({"id": message.id, "at": at, "text": message.whole, "now": now, "command": command}).to_string();
        match crate::ask::put(&self.file(&id, "json"), &content) {
            Ok(()) => {
                if !in_line {
                    self.drafts.remove(key);
                }
                // The line waits for a turn that began after this. These two may begin none.
                if !now && !command {
                    self.sent_at.insert(key.into(), at as i64);
                }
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
        if is_codex(key) {
            // Only Codex knows whether it is too late. `follow_codex` asks it.
            if let Some(way) = self.ways.get_mut(key).filter(|_| self.sent.get(key).is_some_and(|m| m.step != Step::Begun)) {
                way.back.get_or_insert(why);
                self.looked = None;
            }
            return false;
        }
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

    /// What the sessions of Codex do now that have words in their queue. One that is free and leaves them there is too
    /// old for this, and they go back to the person.
    pub fn watch_codex(&mut self, is_free: impl Fn(&str) -> bool) {
        for (key, way) in &mut self.ways {
            let waits = is_free(key) && self.sent.get(key).is_some_and(|m| m.step == Step::Taken);
            way.rests = if waits { way.rests.or(Some(Instant::now())) } else { None };
            if way.rests.is_some_and(|at| at.elapsed() > CODEX_TAKES_WITHIN) && way.gone.is_none() {
                way.back.get_or_insert(Some(Why::OldCodex));
            }
        }
    }

    /// Whether the person can still have the words back. Codex keeps them in its queue until it begins.
    pub fn can_come_back(&self, key: &str) -> bool {
        let is_early = |m: &Message| m.step == Step::Sent || m.step == Step::Taken && is_codex(key);
        self.sent.get(key).is_some_and(is_early) && self.ways.get(key).is_none_or(|w| w.back.is_none() && w.gone.is_none())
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
        !self.sent.is_empty() || !self.wishes.is_empty() || self.expects || self.wished.is_some_and(|at| at.elapsed() < QUICK_FOR)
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
        let (mut listed, mut guessed) = (Vec::new(), Vec::new());
        for entry in std::fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let name = entry.file_name();
            if let Some(session) = name.to_str().and_then(|n| n.strip_suffix(".page")) {
                if let Some(wish) = wish(&entry.path(), session) {
                    self.wished = Some(Instant::now());
                    self.wishes.push(wish);
                }
                continue;
            }
            if let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".next")) {
                guessed.push((id.to_string(), entry.path(), entry.metadata().and_then(|m| m.modified()).ok()));
                continue;
            }
            if let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".commands")) {
                listed.push((id.to_string(), entry.path(), entry.metadata().and_then(|m| m.modified()).ok()));
                continue;
            }
            let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".here")) else { continue };
            // A clock that was set back must not hide a session.
            let fresh = entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().map_or(true, |age| age < HERE_FOR));
            if fresh {
                self.here.insert(id.into(), Here::of(&std::fs::read_to_string(entry.path()).unwrap_or_default()));
            }
        }
        for (id, file, at) in listed {
            if self.commands.get(&id).is_none_or(|(known, _)| *known != at) {
                if let Some(all) = std::fs::read(&file).ok().and_then(|t| serde_json::from_slice(&t).ok()) {
                    self.commands.insert(id, (at, all));
                }
            }
        }
        self.guesses.retain(|id, _| guessed.iter().any(|(known, ..)| known == id));
        for (id, file, at) in guessed {
            if self.guesses.get(&id).is_none_or(|(known, _)| *known != at) {
                self.guesses.insert(id, (at, guess_in(&file).unwrap_or_default()));
            }
        }
        for key in self.sent.keys().cloned().collect::<Vec<_>>() {
            self.follow(&key);
        }
    }

    /// Tells the session what became of its page.
    pub fn answer(&self, wish: &Wish, shown: Shown, title: &str) {
        let title: String = title.chars().filter(|c| !c.is_control()).take(200).collect();
        let content = json!({"id": wish.id, "state": shown.word(), "title": title}).to_string();
        if let Err(e) = crate::ask::put(&self.file(&wish.session, "opened"), &content) {
            eprintln!("page: {e}");
        }
    }

    /// Tells the session what became of what it did in the page.
    pub fn reply(&self, wish: &Wish, reply: &Reply, url: &str) {
        let mut state = reply.state.as_str();
        if let Some(picture) = &reply.picture {
            if picture.len() > BIGGEST || private_folder(&self.folder).and_then(|()| std::fs::write(self.file(&wish.session, "jpg"), picture)).is_err() {
                state = "failed";
            }
        }
        let has_picture = reply.picture.is_some() && state == "done";
        let content = json!({"id": wish.id, "state": state, "title": reply.title, "url": url, "text": reply.text, "picture": has_picture}).to_string();
        if let Err(e) = crate::ask::put(&self.file(&wish.session, "opened"), &content) {
            eprintln!("page: {e}");
        }
    }

    /// What the person may want to say next. Only for a session that is open.
    pub fn guess(&self, key: &str) -> Option<&str> {
        let id = id_of(key).filter(|id| self.here.contains_key(*id))?;
        self.guesses.get(id).map(|(_, text)| text.as_str()).filter(|t| !t.is_empty())
    }

    /// The person has said something else, or does not want it.
    pub fn drop_guess(&mut self, key: &str) {
        let Some(id) = id_of(key) else { return };
        if let Some((_, text)) = self.guesses.get_mut(id) {
            text.clear();
        }
    }

    /// The same for a session of Codex.
    fn follow_codex(&mut self, key: &str) {
        let is_open = self.is_open(key);
        let (Some(way), Some(message)) = (self.ways.get_mut(key), self.sent.get_mut(key)) else {
            self.ways.remove(key);
            self.sent.remove(key);
            return;
        };
        if message.step != Step::Begun && way.has_begun(key, &message.name()) {
            (message.step, message.since) = (Step::Begun, Instant::now());
        }
        if message.step == Step::Begun {
            if message.since.elapsed() > BEGUN_FOR {
                self.sent.remove(key);
                self.ways.remove(key);
            }
            return;
        }
        let said = match way.hears.as_ref().map(Receiver::try_recv) {
            Some(Ok(said)) => Some(said),
            Some(Err(TryRecvError::Disconnected)) => Some(Said::Failed(Why::NotTaken)),
            _ => None,
        };
        let mut returns = None;
        if let Some(said) = said {
            way.hears = None;
            match said {
                Said::Queued(id, program) => {
                    way.queued = Some((id, program));
                    (message.step, message.since) = (Step::Taken, Instant::now());
                }
                Said::TakenBack(true) => returns = Some(way.back.take().flatten()),
                Said::TakenBack(false) => (way.back, way.gone) = (None, Some(Instant::now())),
                Said::Failed(why) => returns = Some(Some(why)),
            }
        }
        way.closed = if is_open { None } else { way.closed.or(Some(Instant::now())) };
        if way.gone.is_some_and(|at| at.elapsed() > TAKEN_WITHIN) {
            returns = Some(Some(Why::Removed));
        } else if way.closed.is_some_and(|at| at.elapsed() > TAKEN_WITHIN) && way.gone.is_none() {
            // Or they would begin some day, when somebody opens the session again.
            way.back.get_or_insert(Some(Why::Closed));
        }
        if let Some(why) = returns {
            self.ways.remove(key);
            self.give_back(key, why);
            return;
        }
        if let (None, Some((id, program)), true) = (&way.hears, &way.queued, way.back.is_some()) {
            way.hears = Some(codex_say::take_back(key, id, program));
        }
    }

    fn follow(&mut self, key: &str) {
        if is_codex(key) {
            return self.follow_codex(key);
        }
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
        let mut outbox = Outbox { here: keys.iter().filter_map(|k| id_of(k)).map(|id| (id.into(), Here { folder: String::new(), able: "stop now live commands next".into() })).collect(), looked: Some(Instant::now() + Duration::from_secs(3600)), folder: std::env::temp_dir().join("dotcrew-samples"), ..Default::default() };
        let text = if ko { "좋아. 이제 환불 화면에도 같은 테스트를 추가하고, 다 통과하면 바뀐 점을 짧게 정리해 줘." } else { "Good. Now add the same tests for the refund page, and when they all pass, sum up briefly what has changed." };
        for key in keys {
            match which {
                5 => outbox.here.clear(),
                2 => drop(outbox.drafts.insert(key.clone(), text.into())),
                3 => drop(outbox.sent.insert(key.clone(), Message { id: String::new(), text: text.into(), whole: text.into(), step: Step::Taken, since: Instant::now(), from: 0, in_line: false, now: false })),
                4 => {
                    outbox.drafts.insert(key.clone(), text.into());
                    outbox.returned.insert(key.clone(), Why::Stopped);
                }
                _ => {}
            }
        }
        let about = |ko_text: &str, en: &str| if ko { ko_text.to_string() } else { en.to_string() };
        let all = vec![
            Command { name: "compact".into(), about: about("지금까지의 대화를 요약하고 이어 가요", "Sum up what was said and go on") },
            Command { name: "code-review".into(), about: about("바뀐 코드를 살펴봐요", "Review the changes") },
            Command { name: "commit".into(), about: about("바뀐 파일을 커밋해요", "Commit the changed files") },
        ];
        if let Ok(draft) = std::env::var("DOTCREW_DRAFT") {
            keys.iter().for_each(|k| drop(outbox.drafts.insert(k.clone(), draft.clone())));
        }
        if std::env::var_os("DOTCREW_GUESS").is_some() {
            let text = about("환불 화면에도 같은 테스트를 추가해 줘", "Add the same tests for the refund page");
            outbox.guesses = outbox.here.keys().map(|id| (id.clone(), (None, text.clone()))).collect();
        }
        outbox.commands = outbox.here.keys().map(|id| (id.clone(), (None, all.clone()))).collect();
        outbox
    }
}

fn pasted_folder() -> PathBuf {
    data_dir().join("pasted")
}

/// Keeps a text that is too long for a message in a file.
pub fn keep_text(text: &str) -> Result<PathBuf, String> {
    keep_text_in(&pasted_folder(), text)
}

fn keep_text_in(folder: &Path, text: &str) -> Result<PathBuf, String> {
    let file = free_name(folder, "txt")?;
    std::fs::write(&file, text).map_err(|e| e.to_string())?;
    Ok(file)
}

fn free_name(folder: &Path, kind: &str) -> Result<PathBuf, String> {
    private_folder(folder).map_err(|e| e.to_string())?;
    let name = chrono::Local::now().format("%Y-%m-%d-%H%M%S");
    (1..).map(|n| folder.join(format!("{name}-{n}.{kind}"))).find(|f| !f.exists()).ok_or("no name is free".into())
}

/// Keeps a picture from the clipboard in a file, because a session takes nothing but text.
pub fn keep_picture(size: [usize; 2], rgba: &[u8]) -> Result<PathBuf, String> {
    keep_picture_in(&pasted_folder(), size, rgba)
}

fn keep_picture_in(folder: &Path, size: [usize; 2], rgba: &[u8]) -> Result<PathBuf, String> {
    let file = free_name(folder, "png")?;
    image::save_buffer(&file, rgba, size[0] as u32, size[1] as u32, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
    Ok(file)
}

/// One line of what the person may want to say next.
fn guess_in(file: &Path) -> Option<String> {
    let v: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    let text: String = v.get("text")?.as_str()?.lines().next()?.chars().filter(|c| !c.is_control()).take(200).collect();
    // A click or a key takes it into the field. Commands are the person's own to write.
    Some(text.trim().to_string()).filter(|t| !t.is_empty() && !t.starts_with('/'))
}

/// Takes away what a session has written about a page. Nothing if nobody waits for it any more.
fn wish(file: &Path, session: &str) -> Option<Wish> {
    let text = std::fs::read(file).ok();
    let _ = std::fs::remove_file(file);
    let v: Value = serde_json::from_slice(&text?).ok()?;
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).ok()?.as_millis() as u64;
    let until = v.get("until").and_then(Value::as_u64);
    if until.map_or(now.saturating_sub(v.get("at")?.as_u64()?) > PAGE_OLD, |until| now > until) {
        return None;
    }
    let act = if v.get("do").is_some() { Some(Do::of(&v)?) } else { None };
    let url = if act.is_some() { String::new() } else { v.get("url")?.as_str()?.into() };
    Some(Wish { session: session.into(), url, act, id: v.get("id")?.as_str()?.into(), since: Instant::now(), until })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Empty,
    /// This session does not run that command from here.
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
        let o = Outbox::default();
        assert_eq!(o.trouble(KEY, " \n"), Some(Trouble::Empty));
        assert_eq!(o.trouble(KEY, " /clear"), Some(Trouble::Command));
        assert_eq!(o.trouble(KEY, "fix src/a.rs"), None);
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
    fn a_session_shows_a_page() {
        let mut o = outbox("page");
        let at = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as u64;
        let ask = |o: &Outbox, at: u64| std::fs::write(o.file("3a8b-01", "page"), json!({"id": "w1", "at": at, "url": "localhost:3000"}).to_string()).unwrap();
        ask(&o, at - PAGE_OLD * 2);
        look(&mut o);
        assert!(o.wishes.is_empty() && !o.file("3a8b-01", "page").exists(), "nobody waits for it any more");
        ask(&o, at);
        look(&mut o);
        look(&mut o);
        assert_eq!(o.wishes.len(), 1, "once");
        assert!(o.is_busy() && !o.wishes[0].is_late());
        let wish = o.wishes.pop().unwrap();
        assert_eq!((wish.session.as_str(), wish.url.as_str()), ("3a8b-01", "localhost:3000"));
        o.answer(&wish, Shown::Shown, "My\u{7} page");
        let v: Value = serde_json::from_slice(&std::fs::read(o.file("3a8b-01", "opened")).unwrap()).unwrap();
        assert_eq!(v, json!({"id": "w1", "state": "shown", "title": "My page"}));
        // Every answer has its words in the script.
        for s in [Shown::Shown, Shown::Loading, Shown::Later, Shown::Silent, Shown::Trouble, Shown::Wrong, Shown::Unknown] {
            assert!(SCRIPT.contains(&format!("\n  {}: '", s.word())), "{s:?}");
        }
        for word in ["done", "left", "refused", "empty", "unseen", "busy", "failed"] {
            assert!(SCRIPT.contains(&format!("\n  {word}: '")), "{word}");
        }
        // By lines, because Git ends them in another way on Windows.
        assert!(SCRIPT.lines().any(|l| l == "  asks:"));
        std::fs::write(o.file("3a8b-01", "page"), "no json").unwrap();
        look(&mut o);
        assert!(o.wishes.is_empty() && !o.file("3a8b-01", "page").exists());
        std::fs::remove_dir_all(&o.folder).unwrap();
    }

    #[test]
    fn a_session_uses_a_page() {
        let mut o = outbox("hand");
        let ask = |o: &Outbox, v: Value| std::fs::write(o.file("3a8b-01", "page"), v.to_string()).unwrap();
        ask(&o, json!({"id": "w1", "at": millis(), "until": millis() - 1, "do": "read"}));
        look(&mut o);
        assert!(o.wishes.is_empty(), "nobody waits for it any more");
        ask(&o, json!({"id": "w2", "at": millis(), "until": millis() + 9000, "do": "format the disk"}));
        look(&mut o);
        assert!(o.wishes.is_empty(), "not known here");
        ask(&o, json!({"id": "w3", "at": millis() - 20_000, "until": millis() + 9000, "do": "click", "element": 4}));
        look(&mut o);
        let wish = o.wishes.pop().unwrap();
        assert_eq!(wish.act, Some(Do::Click(4)));
        assert!(!wish.is_late() && Wish { until: Some(millis() + 500), ..wish.clone() }.is_late());
        let opened = |o: &Outbox| serde_json::from_slice::<Value>(&std::fs::read(o.file("3a8b-01", "opened")).unwrap()).unwrap();
        o.reply(&wish, &Reply { text: "[1] link".into(), ..Reply::just("done") }, "http://localhost:3000/");
        assert_eq!(opened(&o), json!({"id": "w3", "state": "done", "title": "", "url": "http://localhost:3000/", "text": "[1] link", "picture": false}));
        o.reply(&wish, &Reply { picture: Some(vec![1, 2, 3]), ..Reply::just("done") }, "");
        assert_eq!((opened(&o)["picture"].as_bool(), std::fs::read(o.file("3a8b-01", "jpg")).unwrap()), (Some(true), vec![1, 2, 3]));
        o.reply(&wish, &Reply { picture: Some(vec![0; BIGGEST + 1]), ..Reply::just("done") }, "");
        assert_eq!((opened(&o)["state"].as_str(), opened(&o)["picture"].as_bool()), (Some("failed"), Some(false)));
        std::fs::remove_dir_all(&o.folder).unwrap();
    }

    #[test]
    fn a_session_says_what_may_come_next() {
        let mut o = outbox("next");
        let tell = |o: &Outbox, text: &str| std::fs::write(o.file("3a8b-01", "next"), json!({"at": 1, "text": text}).to_string()).unwrap();
        tell(&o, " Run the \u{7}tests\nand more");
        look(&mut o);
        assert_eq!(o.guess(KEY), Some("Run the tests"));
        o.drop_guess(KEY);
        look(&mut o);
        assert_eq!(o.guess(KEY), None, "the person has said something else");
        std::fs::remove_file(o.file("3a8b-01", "next")).unwrap();
        look(&mut o);
        tell(&o, "/clear");
        look(&mut o);
        assert_eq!(o.guess(KEY), None, "commands are the person's own to write");
        std::fs::remove_dir_all(&o.folder).unwrap();
    }

    /// What the mod writes about itself and its commands.
    fn able(o: &mut Outbox) {
        std::fs::write(o.file("3a8b-01", "here"), "/work\nstop now live commands").unwrap();
        std::fs::write(o.file("3a8b-01", "commands"), r#"[{"name":"compact","about":"Sums up"},{"name":"greet"}]"#).unwrap();
        look(o);
    }

    #[test]
    fn a_session_with_an_older_mod_can_do_less() {
        let mut o = outbox("able");
        assert!(o.is_here(KEY) && !o.can(KEY, "stop"));
        o.stop(KEY);
        o.drafts.insert(KEY.into(), "at once".into());
        o.send_now(KEY);
        assert!(!o.file("3a8b-01", "stop").exists() && o.sent.is_empty() && o.drafts[KEY] == "at once");
        able(&mut o);
        assert!(o.can(KEY, "stop") && o.can(KEY, "now") && !o.can(KEY, "sto"));
        assert_eq!(o.newcomer(&HashSet::new(), "/work").as_deref(), Some("3a8b-01"));
        o.stop(KEY);
        assert!(o.file("3a8b-01", "stop").exists());
        std::fs::remove_dir_all(&o.folder).unwrap();
    }

    #[test]
    fn words_for_the_turn_that_runs_do_not_hold_up_the_line() {
        let mut o = outbox("now");
        able(&mut o);
        o.drafts.insert(KEY.into(), "at once".into());
        o.send_now(KEY);
        let v: Value = serde_json::from_slice(&std::fs::read(o.file("3a8b-01", "json")).unwrap()).unwrap();
        assert!(v["now"] == true && v["command"] == false && o.sent[KEY].now && o.sent_at(KEY).is_none());
        std::fs::remove_dir_all(&o.folder).unwrap();
    }

    #[test]
    fn only_commands_that_the_session_has_told_are_sent() {
        let mut o = outbox("commands");
        assert_eq!(o.trouble(KEY, "/compact"), Some(Trouble::Command));
        able(&mut o);
        assert_eq!((o.trouble(KEY, " /compact now"), o.trouble(KEY, "/comp"), o.trouble(KEY, "/usage")), (None, Some(Trouble::Command), Some(Trouble::Command)));
        o.drafts.insert(KEY.into(), "/greet Bob".into());
        o.send(KEY);
        let v: Value = serde_json::from_slice(&std::fs::read(o.file("3a8b-01", "json")).unwrap()).unwrap();
        assert!(v["command"] == true && v["text"] == "/greet Bob");
        std::fs::remove_dir_all(&o.folder).unwrap();
    }

    #[test]
    fn files_go_along_as_their_paths() {
        let mut o = Outbox::default();
        o.attach(KEY, ["/a/one.png".into(), "/a/two.pdf".into(), "/a/one.png".into()]);
        o.drafts.insert(KEY.into(), "Look at this ".into());
        o.pack(KEY, "Attached:");
        o.pack(KEY, "Attached:");
        assert_eq!(o.drafts[KEY], "Look at this\n\nAttached:\n/a/one.png\n/a/two.pdf");
        o.drafts.clear();
        o.attach(KEY, ["/a/one.png".into()]);
        o.pack(KEY, "Attached:");
        assert_eq!(o.drafts[KEY], "Attached:\n/a/one.png");
    }

    #[test]
    fn a_pasted_text_goes_out_whole_and_comes_back_as_a_sign() {
        let mut o = outbox("signs");
        let long: String = (0..3000).map(|i| format!("  \"이름 {i}\": \"value\",\n")).collect();
        let sign = o.pastes.fold(KEY, "", &long, true).unwrap();
        let (draft, whole) = (format!("왜 이래? {sign} 봐 줘"), format!("왜 이래? {long} 봐 줘"));
        o.drafts.insert(KEY.into(), draft.clone());
        o.send(KEY);
        let v: Value = serde_json::from_slice(&std::fs::read(o.file("3a8b-01", "json")).unwrap()).unwrap();
        assert_eq!(v["text"], whole);
        // The chat finds it in the transcript, of which it keeps only the start.
        let start: String = whole.chars().take(40_000).collect();
        let m = &o.sent[KEY];
        assert!(m.text == draft && m.is(0, &whole) && m.is(0, &format!("{start}…")) && !m.is(0, &draft) && !m.is(0, "왜…"));
        assert!(o.take_back(KEY, None));
        assert_eq!(o.drafts[KEY], draft);
        // A line keeps the sign as well, but the next run of DotCrew would not know it.
        let mut lines = crate::line::Lines::default();
        lines.add(KEY, &draft);
        assert_eq!(lines.get(KEY).unwrap().items, [draft.as_str()]);
        assert_eq!(lines.saved(&o)[KEY], [whole.as_str()]);
        o.send_next(KEY, &draft);
        let v: Value = serde_json::from_slice(&std::fs::read(o.file("3a8b-01", "json")).unwrap()).unwrap();
        assert_eq!(v["text"], whole);
        assert_eq!(lines.saved(&o)[KEY], [whole.as_str(), whole.as_str()], "what is on its way is kept too");
        o.rename(KEY, "/new/3a8b-01.jsonl");
        assert_eq!(o.pastes.unfold("/new/3a8b-01.jsonl", &draft), whole);
    }

    #[test]
    fn a_text_without_room_becomes_a_file() {
        let folder = place("texts");
        let (one, two) = (keep_text_in(&folder, "{\"글\": 1}").unwrap(), keep_text_in(&folder, "b").unwrap());
        assert!(one != two && one.extension().is_some_and(|e| e == "txt"));
        assert_eq!(std::fs::read_to_string(one).unwrap(), "{\"글\": 1}");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_picture_from_the_clipboard_becomes_a_file() {
        let folder = place("pasted");
        let rgba = [255, 0, 0, 255, 0, 0, 255, 128];
        let (one, two) = (keep_picture_in(&folder, [2, 1], &rgba).unwrap(), keep_picture_in(&folder, [2, 1], &rgba).unwrap());
        assert!(one != two && image::open(&one).unwrap().into_rgba8().into_raw() == rgba);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_is_being_written_is_only_for_a_while() {
        let o = outbox("live");
        let mut live = Live { folder: o.folder.clone(), id: "3a8b-01".into(), told: None, is_here: false };
        let write = |at: u64| std::fs::write(o.file("3a8b-01", "live"), json!({"at": at, "text": "Hel"}).to_string()).unwrap();
        assert_eq!(live.look(), None);
        assert!(o.file("3a8b-01", "watch").exists());
        write(millis());
        assert_eq!(live.look().as_deref(), Some("Hel"));
        write(millis() - LIVE_FOR);
        assert_eq!(live.look(), None);
        drop(live);
        assert!(!o.file("3a8b-01", "watch").exists() && !o.file("3a8b-01", "live").exists());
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
