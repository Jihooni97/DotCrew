//! What a session does in the background, what it has made for the person, and what its agent reads every time.
//!
//! Claude Code writes down when something begins in the background and when it ends. Files come from the ones that it
//! has sent to the person, and from the new ones among the changes. Nothing is asked of the agent.

use crate::app::DeckApp;
use crate::ask::visible;
use crate::changes::is_work;
use crate::icons::{self, Icon};
use crate::monitor::{fmt_ago, Agent, Session};
use crate::peek::{self, Memory, Note, Peek};
use crate::settings::{tr, Lang};
use crate::theme::*;
use crate::transcript::time;
use crate::ui::{back_button, bold, quiet_button, sign_button};
use crate::{services, wsl};
use chrono::{DateTime, Utc};
use egui::{Align2, Color32, FontId, Label, Pos2, Rect, RichText, Sense, Ui, Vec2};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant, SystemTime};

const PAUSE: Duration = Duration::from_secs(1);
/// The files that the agent reads every time change seldom.
const NOTES_EVERY: Duration = Duration::from_secs(10);
/// So many calls are remembered until their results come.
const CALLS: usize = 200;
/// What went wrong stands above for so long. Then it goes to the others that have ended.
const FRESH: i64 = 30 * 60;
/// So many files are shown until the person wants to see all.
const FEW: usize = 6;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Runs,
    Done,
    Failed,
    Stopped,
}

/// Something that goes on while the agent does other things.
#[derive(Clone, PartialEq, Debug)]
pub struct Job {
    /// Its name in the transcript, and that of the call which has begun it.
    task: String,
    call: String,
    pub name: String,
    /// The command itself.
    pub detail: String,
    pub began: Option<DateTime<Utc>>,
    pub ended: Option<DateTime<Utc>>,
    pub state: State,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Made {
    pub path: PathBuf,
    pub when: Option<DateTime<Utc>>,
}

/// For which projects a file with rules counts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reach {
    Here,
    Above,
    All,
}

#[derive(Default, Clone)]
pub struct Found {
    /// The one that began last comes first.
    pub jobs: Vec<Job>,
    pub sent: Vec<Made>,
    pub rules: Vec<(PathBuf, Reach)>,
    /// What the agent has noted about the project by itself.
    pub memory: Option<Arc<Memory>>,
    pub ready: bool,
}

/// What the person looks at in the tab.
enum View {
    All,
    Notes,
    /// A file, what stands above it, and whether it was opened from the notes.
    File(Peek, String, bool),
}

/// The facts of one session. When it is dropped, the thread ends.
pub struct Facts {
    key: String,
    found: Arc<Mutex<Found>>,
    /// The process of the agent. What another one has begun before is over.
    pid: Arc<Mutex<Option<u32>>>,
    pub used: Instant,
    all_jobs: bool,
    all_files: bool,
    view: View,
    /// Which files are still there, and when that was looked up.
    there: (Option<Instant>, HashMap<PathBuf, bool>),
}

impl Facts {
    pub fn new(s: &Session, _lang: Lang, ctx: &egui::Context) -> Facts {
        #[allow(unused_mut)]
        let mut facts = Facts { key: s.key.clone(), found: Default::default(), pid: Arc::new(Mutex::new(s.pid)), used: Instant::now(), all_jobs: false, all_files: false, view: View::All, there: (None, HashMap::new()) };
        #[cfg(debug_assertions)]
        if s.key.starts_with("demo-") {
            *facts.found.lock().unwrap() = demo(_lang);
            facts.view = demo_view(_lang);
            return facts;
        }
        let (to, pid) = (Arc::downgrade(&facts.found), facts.pid.clone());
        let all = Collector::new(&s.key, s.agent == Agent::Codex, &s.project_path);
        let ctx = ctx.clone();
        std::thread::spawn(move || follow(all, &pid, &to, &ctx));
        facts
    }

    pub fn is_of(&self, s: &Session) -> bool {
        self.key == s.key
    }

    fn is_there(&mut self, path: &Path) -> bool {
        if self.there.0.is_none_or(|at| at.elapsed() > Duration::from_secs(3)) {
            self.there = (Some(Instant::now()), HashMap::new());
        }
        *self.there.1.entry(path.into()).or_insert_with(|| path.is_absolute() && path.is_file())
    }

    fn found(&self) -> MutexGuard<'_, Found> {
        self.found.lock().unwrap()
    }
}

fn follow(mut all: Collector, pid: &Mutex<Option<u32>>, to: &Weak<Mutex<Found>>, ctx: &egui::Context) {
    // Looking at the files of a Linux again and again would keep it awake.
    let once = wsl::is_inside(&all.key.to_string_lossy());
    let mut process: (Option<u32>, Option<DateTime<Utc>>) = (None, None);
    let mut notes: Option<(Instant, Vec<(PathBuf, Reach)>, Option<Arc<Memory>>)> = None;
    loop {
        let mut new = all.read();
        let pid = *pid.lock().unwrap();
        if pid != process.0 {
            process = (pid, pid.and_then(began));
            new = true;
        }
        if !once && notes.as_ref().is_none_or(|n| n.0.elapsed() > NOTES_EVERY) {
            let home = dirs::home_dir().unwrap_or_default();
            let (rules, memory) = (rules(&home, &all.project, all.codex), memory(&all.key, all.codex).map(Arc::new));
            new |= notes.as_ref().is_none_or(|n| n.1 != rules || n.2 != memory);
            notes = Some((Instant::now(), rules, memory));
        }
        let Some(to) = to.upgrade() else { return };
        if new || !to.lock().unwrap().ready {
            let (rules, memory) = notes.as_ref().map(|n| (n.1.clone(), n.2.clone())).unwrap_or_default();
            *to.lock().unwrap() = Found { jobs: all.jobs(process.1), sent: all.sent.clone(), rules, memory, ready: true };
            ctx.request_repaint();
        }
        drop(to);
        if once {
            return;
        }
        std::thread::sleep(PAUSE);
    }
}

fn began(pid: u32) -> Option<DateTime<Utc>> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let (pid, mut sys) = (Pid::from_u32(pid), System::new());
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing());
    DateTime::from_timestamp(sys.process(pid)?.start_time() as i64, 0)
}

struct Call {
    id: String,
    tool: String,
    name: String,
    detail: String,
}

struct Collector {
    key: PathBuf,
    codex: bool,
    project: String,
    /// Everything before this was read.
    to: u64,
    calls: VecDeque<Call>,
    all: Vec<Job>,
    sent: Vec<Made>,
}

fn text<'a>(v: &'a Value, at: &str) -> &'a str {
    v.pointer(at).and_then(Value::as_str).unwrap_or_default()
}

fn between<'a>(s: &'a str, tag: &str) -> Option<&'a str> {
    let rest = &s[s.find(&format!("<{tag}>"))? + tag.len() + 2..];
    Some(rest[..rest.find(&format!("</{tag}>"))?].trim())
}

/// One line, not too long, in which nothing is hidden.
fn short(s: &str) -> String {
    let line = s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    visible(&line.chars().take(200).collect::<String>())
}

impl Collector {
    fn new(key: &str, codex: bool, project: &str) -> Collector {
        Collector { key: key.into(), codex, project: project.into(), to: 0, calls: VecDeque::new(), all: vec![], sent: vec![] }
    }

    /// Reads what was added. Says whether something was found.
    fn read(&mut self) -> bool {
        // Codex notes nothing of this kind.
        if self.codex {
            return false;
        }
        let Ok(mut file) = std::fs::File::open(&self.key) else { return false };
        let len = file.metadata().map_or(0, |m| m.len());
        let again = len < self.to;
        if again {
            *self = Collector::new(&self.key.to_string_lossy(), self.codex, &self.project);
        }
        if len == self.to || file.seek(SeekFrom::Start(self.to)).is_err() {
            return again;
        }
        let (mut lines, mut line, mut new) = (BufReader::with_capacity(1 << 16, file), Vec::new(), again);
        loop {
            line.clear();
            match lines.read_until(b'\n', &mut line) {
                Ok(n) if line.last() == Some(&b'\n') => {
                    self.to += n as u64;
                    new |= std::str::from_utf8(&line).is_ok_and(|l| self.line(l));
                }
                // A line that is still being written is read again next time.
                _ => return new,
            }
        }
    }

    fn line(&mut self, line: &str) -> bool {
        // Most of a transcript is something else, and long.
        const SIGNS: [&str; 5] = ["\"tool_use\"", "\"backgroundTaskId\"", "\"async_launched\"", "<task-notification>", "\"task_id\""];
        let is_monitor = || self.calls.iter().any(|c| c.tool == "Monitor") && line.contains("\"taskId\"");
        if !SIGNS.iter().any(|s| line.contains(s)) && !is_monitor() {
            return false;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { return false };
        let when = time(&v);
        match text(&v, "/type") {
            "assistant" => self.calls_in(&v, when),
            // The same end is noted up to three times, and the first one counts.
            "queue-operation" if text(&v, "/operation") == "enqueue" => self.ends_in(text(&v, "/content"), when),
            "attachment" if text(&v, "/attachment/commandMode") == "task-notification" => self.ends_in(text(&v, "/attachment/prompt"), when),
            "user" if v.pointer("/message/content").is_some_and(Value::is_string) => self.ends_in(text(&v, "/message/content"), when),
            "user" => self.result(&v, when),
            _ => false,
        }
    }

    fn calls_in(&mut self, v: &Value, when: Option<DateTime<Utc>>) -> bool {
        let mut new = false;
        for call in v.pointer("/message/content").and_then(Value::as_array).into_iter().flatten().filter(|c| text(c, "/type") == "tool_use") {
            let input = &call["input"];
            let tool = text(call, "/name");
            if tool == "SendUserFile" {
                for path in input["files"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    let path = if Path::new(path).is_absolute() { PathBuf::from(path) } else { Path::new(text(v, "/cwd")).join(path) };
                    self.sent.retain(|m| m.path != path);
                    self.sent.push(Made { path, when });
                    new = true;
                }
                continue;
            }
            let detail = [text(input, "/command"), text(input, "/prompt")].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
            let name = [text(input, "/description"), detail, tool].into_iter().find(|t| !t.trim().is_empty()).unwrap_or_default();
            self.calls.push_back(Call { id: text(call, "/id").into(), tool: tool.into(), name: short(name), detail: visible(&detail.chars().take(600).collect::<String>()) });
            if self.calls.len() > CALLS {
                self.calls.pop_front();
            }
        }
        new
    }

    fn result(&mut self, v: &Value, when: Option<DateTime<Utc>>) -> bool {
        let id = v.pointer("/message/content").and_then(Value::as_array).into_iter().flatten().map(|c| text(c, "/tool_use_id")).find(|id| !id.is_empty()).unwrap_or_default();
        let Some(call) = self.calls.iter().position(|c| c.id == id).and_then(|i| self.calls.remove(i)) else { return false };
        let result = &v["toolUseResult"];
        if call.tool == "TaskStop" {
            let task = text(result, "/task_id");
            return self.end(|j| j.task == task, State::Stopped, when);
        }
        let task = match () {
            _ if !text(result, "/backgroundTaskId").is_empty() => text(result, "/backgroundTaskId"),
            _ if text(result, "/status") == "async_launched" => text(result, "/agentId"),
            _ if call.tool == "Monitor" => text(result, "/taskId"),
            _ => "",
        };
        if task.is_empty() {
            return false;
        }
        self.all.push(Job { task: task.into(), call: call.id, name: call.name, detail: call.detail, began: when, ended: None, state: State::Runs });
        true
    }

    fn ends_in(&mut self, words: &str, when: Option<DateTime<Utc>>) -> bool {
        // Somebody may write about such a note as well.
        if !words.trim_start().starts_with("<task-notification>") {
            return false;
        }
        let mut new = false;
        for note in words.split("<task-notification>").skip(1) {
            let state = match between(note, "status") {
                Some("completed") => State::Done,
                Some("failed") => State::Failed,
                Some("killed" | "stopped" | "cancelled") => State::Stopped,
                // It only tells something in between.
                _ => continue,
            };
            let (task, call) = (between(note, "task-id").unwrap_or_default(), between(note, "tool-use-id").unwrap_or_default());
            new |= self.end(|j| j.task == task || !call.is_empty() && j.call == call, state, when);
        }
        new
    }

    fn end(&mut self, which: impl Fn(&Job) -> bool, state: State, when: Option<DateTime<Utc>>) -> bool {
        let Some(job) = self.all.iter_mut().rev().find(|j| j.state == State::Runs && which(j)) else { return false };
        (job.state, job.ended) = (state, when);
        true
    }

    /// `since`: when the process of the agent began. What runs in the background ends with it.
    fn jobs(&self, since: Option<DateTime<Utc>>) -> Vec<Job> {
        let is_over = |j: &Job| j.state == State::Runs && since.zip(j.began).is_some_and(|(since, began)| began < since);
        self.all.iter().rev().map(|j| if is_over(j) { Job { state: State::Stopped, ..j.clone() } } else { j.clone() }).collect()
    }
}

/// The files with rules that the agent reads at the start of every session.
fn rules(home: &Path, project: &str, codex: bool) -> Vec<(PathBuf, Reach)> {
    let project = Path::new(project);
    let mut all = Vec::new();
    if project.is_absolute() {
        let here: &[&str] = if codex { &["AGENTS.override.md", "AGENTS.md"] } else { &["CLAUDE.md", ".claude/CLAUDE.md", "CLAUDE.local.md"] };
        all.extend(here.iter().map(|n| (project.join(n), Reach::Here)));
        if !codex && project != home {
            all.extend(project.ancestors().skip(1).take_while(|d| *d != home && d.parent().is_some()).map(|d| (d.join("CLAUDE.md"), Reach::Above)));
        }
    }
    all.push((home.join(if codex { ".codex/AGENTS.md" } else { ".claude/CLAUDE.md" }), Reach::All));
    let mut known: Vec<PathBuf> = Vec::new();
    all.retain(|(p, _)| {
        let is_new = p.is_file() && !known.contains(p);
        known.push(p.clone());
        is_new
    });
    all
}

/// What Claude Code has noted about this project by itself. It lies next to the transcripts.
fn memory(key: &Path, codex: bool) -> Option<Memory> {
    peek::memory(&key.parent().filter(|_| !codex)?.join("memory"))
}

/// Minutes and seconds, and hours with minutes.
fn took(secs: i64, ko: bool) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    match (h, m, ko) {
        (0, 0, true) => format!("{s}초"),
        (0, 0, false) => format!("{s}s"),
        (0, _, true) => format!("{m}분 {s}초"),
        (0, _, false) => format!("{m}m {s}s"),
        (_, 0, true) => format!("{h}시간"),
        (_, 0, false) => format!("{h}h"),
        (_, _, true) => format!("{h}시간 {m}분"),
        (_, _, false) => format!("{h}h {m}m"),
    }
}

/// A button opens these with the program of the person. Anything else could be a program itself, so it is only shown
/// in its folder.
fn is_harmless(path: &Path) -> bool {
    let kind = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    ["png", "jpg", "jpeg", "gif", "webp", "heic", "pdf", "txt", "md", "csv", "mp4", "mov", "mp3", "wav"].contains(&kind.as_str())
}

fn is_picture(path: &Path) -> bool {
    let kind = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    ["png", "jpg", "jpeg", "gif", "webp", "heic", "svg", "mp4", "mov"].contains(&kind.as_str())
}

/// The files that the session has sent, and the new ones among its changes. Each once, the last one first.
fn made(sent: &[Made], new: Vec<Made>, project: &str) -> Vec<Made> {
    let mut all: Vec<Made> = sent.to_vec();
    all.extend(new.into_iter().filter(|m| is_work(project, &m.path.to_string_lossy())));
    all.sort_by_key(|m| std::cmp::Reverse(m.when));
    let mut known = Vec::new();
    all.retain(|m| {
        let is_new = !known.contains(&m.path);
        known.push(m.path.clone());
        is_new
    });
    all
}

/// One line: what it is on the left, and something about it on the right.
fn row(ui: &mut Ui, icon: Option<(Icon, Color32)>, name: &str, ink: Color32, rest: &str, tone: Color32, leads: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), if leads { Sense::click() } else { Sense::hover() });
    if leads && (resp.hovered() || resp.has_focus()) {
        ui.painter().rect_filled(rect.expand2(Vec2::new(6.0, 0.0)), 7.0, hues().card_hi);
    }
    let mut left = rect.left();
    if let Some((icon, color)) = icon {
        icons::paint(ui.painter(), icon, Rect::from_center_size(Pos2::new(left + 8.0, rect.center().y), Vec2::splat(16.0)), color);
        left += 24.0;
    }
    let words = ui.painter().layout_no_wrap(rest.into(), FontId::proportional(13.0), tone);
    let end = rect.right() - words.size().x;
    ui.painter().galley(Pos2::new(end, rect.center().y - words.size().y / 2.0), words, tone);
    let mut job = egui::text::LayoutJob::simple_singleline(name.into(), FontId::proportional(14.0), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width((end - 10.0 - left).max(0.0));
    let words = ui.painter().layout_job(job);
    ui.painter().galley(Align2::LEFT_CENTER.align_size_within_rect(words.size(), Rect::from_min_max(Pos2::new(left, rect.top()), Pos2::new(end, rect.bottom()))).min, words, ink);
    let about = format!("{name}, {rest}");
    resp.widget_info(|| egui::WidgetInfo::labeled(if leads { egui::Role::Button } else { egui::Role::Label }, true, &about));
    if leads { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

fn quiet(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).size(13.0).color(hues().dim)).wrap());
}

fn line(ui: &mut Ui) {
    ui.add_space(8.0);
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.top(), egui::Stroke::new(1.0, hues().border));
    ui.add_space(4.0);
}

/// The head of a part, with a sign that folds it. Folded, it says how much is inside.
fn head(ui: &mut Ui, text: &str, is_open: bool, inside: (&str, Color32), tip: &str) -> bool {
    ui.add_space(3.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::click());
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect.expand2(Vec2::new(6.0, 0.0)), 7.0, hues().card_hi);
    }
    let sign = Rect::from_center_size(Pos2::new(rect.right() - 6.0, rect.center().y), Vec2::splat(16.0));
    icons::paint(ui.painter(), if is_open { Icon::Less } else { Icon::More }, sign, hues().dim);
    ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, text, bold(13.0), hues().dim);
    if !is_open {
        ui.painter().text(Pos2::new(sign.left() - 6.0, rect.center().y), Align2::RIGHT_CENTER, inside.0, FontId::proportional(13.0), inside.1);
    }
    let about = if is_open { text.to_string() } else { format!("{text}, {}", inside.0) };
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_open, &about));
    resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A note: its title, and one line about it below.
fn note_row(ui: &mut Ui, note: &Note) -> bool {
    let has_words = !note.about.is_empty();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), if has_words { 48.0 } else { 32.0 }), Sense::click());
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect.expand2(Vec2::new(8.0, 0.0)), 7.0, hues().card_hi);
    }
    let put = |ui: &Ui, text: &str, font: FontId, color: Color32, y: f32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width());
        let words = ui.painter().layout_job(job);
        ui.painter().galley(Pos2::new(rect.left(), y - words.size().y / 2.0), words, color);
    };
    put(ui, &note.title, bold(14.0), hues().text, if has_words { rect.top() + 15.0 } else { rect.center().y });
    if has_words {
        put(ui, &note.about, FontId::proportional(13.0), hues().dim, rect.top() + 34.0);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}, {}", note.title, note.about)));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let resp = if has_words { resp.on_hover_text(&note.about) } else { resp };
    resp.clicked()
}

impl DeckApp {
    /// The tab with all of this, for the chat on the screen.
    pub fn facts_beside(&mut self, ui: &mut Ui) {
        let lang = self.settings.language;
        let sides = egui::Margin { left: 18, right: 16, top: 4, bottom: 16 };
        let Some((s, new)) = self.side.about.take() else {
            egui::Frame::NONE.inner_margin(sides).show(ui, |ui| quiet(ui, tr(lang, "대화를 시작하면 여기에 보여요", "It shows here once the chat has begun")));
            return;
        };
        let mut facts = self.side.facts.take().filter(|f| f.is_of(&s)).unwrap_or_else(|| Facts::new(&s, lang, ui.ctx()));
        facts.used = Instant::now();
        *facts.pid.lock().unwrap() = s.pid;
        let found = facts.found().clone();
        let mut view = std::mem::replace(&mut facts.view, View::All);
        let next = match &mut view {
            View::All => {
                let area = egui::ScrollArea::vertical().id_salt(("facts", &s.key)).auto_shrink([false, false]);
                area.show(ui, |ui| egui::Frame::NONE.inner_margin(sides).show(ui, |ui| self.all_facts(ui, &s, &mut facts, &found, new)).inner).inner
            }
            View::Notes => egui::Frame::NONE.inner_margin(sides).show(ui, |ui| self.notes(ui, &found)).inner,
            View::File(peek, title, from_notes) => egui::Frame::NONE.inner_margin(sides).show(ui, |ui| self.file(ui, &found, peek, title, *from_notes)).inner,
        };
        facts.view = next.unwrap_or(view);
        self.side.facts = Some(facts);
    }

    /// The head of a part. Gives back whether the part is open.
    fn part(&mut self, ui: &mut Ui, id: &str, text: &str, inside: (&str, Color32)) -> bool {
        let is_open = !self.settings.info_folded.iter().any(|f| f == id);
        let tip = if is_open { self.t("접기", "Fold") } else { self.t("펼치기", "Unfold") };
        if head(ui, text, is_open, inside, tip) {
            match is_open {
                true => self.settings.info_folded.push(id.into()),
                false => self.settings.info_folded.retain(|f| f != id),
            }
            self.save_settings();
        }
        is_open
    }

    fn all_facts(&mut self, ui: &mut Ui, s: &Session, facts: &mut Facts, found: &Found, new: Vec<Made>) -> Option<View> {
        let (lang, ko) = (self.settings.language, self.ko());
        let t = |ko, en| tr(lang, ko, en);
        let count = |n: usize| if ko { format!("{n}개") } else { n.to_string() };
        let now = Utc::now();
        let mut next = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        let model = if s.model.is_empty() { s.origin.clone() } else { crate::ui::model_name(&s.model) };
        if self.part(ui, "about", t("이 세션", "This session"), (&model, hues().faint)) {
            self.session_facts(ui, s, (0, 0), true);
            self.keep_chat(ui, s);
            ui.add_space(4.0);
        }
        line(ui);
        if !found.ready {
            quiet(ui, t("읽는 중", "Reading"));
            ui.ctx().request_repaint_after(Duration::from_millis(200));
            return None;
        }
        if s.agent == Agent::Claude {
            // Everything in the background ends with the agent.
            let state = |j: &Job| if j.state == State::Runs && !s.open { State::Stopped } else { j.state };
            let is_fresh = |j: &Job| state(j) == State::Failed && j.ended.is_some_and(|e| (now - e).num_seconds() < FRESH);
            let (above, below): (Vec<&Job>, Vec<&Job>) = found.jobs.iter().partition(|j| state(j) == State::Runs || is_fresh(j));
            let failed = above.iter().filter(|j| is_fresh(j)).count();
            let inside = match (failed, above.len()) {
                (0, 0) => (t("없음", "None").into(), hues().faint),
                (0, n) => (count(n), hues().faint),
                (n, _) if ko => (format!("실패 {n}개"), hues().err),
                (n, _) => (format!("{n} failed"), hues().err),
            };
            if self.part(ui, "jobs", t("뒤에서 하는 일", "In the background"), (&inside.0, inside.1)) {
                if above.is_empty() {
                    quiet(ui, t("지금은 없어요", "Nothing right now"));
                }
                let show = |ui: &mut Ui, j: &Job| {
                    let ago = |at: Option<DateTime<Utc>>| at.map(|e| fmt_ago(SystemTime::from(e), ko)).unwrap_or_default();
                    let (color, rest, tone) = match state(j) {
                        State::Runs => (hues().accent, j.began.map(|b| took((now - b).num_seconds().max(0), ko)).unwrap_or_default(), hues().dim),
                        State::Done => (asleep(), ago(j.ended), hues().faint),
                        State::Failed => (hues().err, t("실패", "Failed").into(), hues().err),
                        State::Stopped => (hues().faint, t("멈춤", "Stopped").into(), hues().faint),
                    };
                    let ink = if state(j) == State::Runs { hues().text } else { hues().dim };
                    let resp = row(ui, Some((Icon::Dot, color)), &j.name, ink, &rest, tone, false);
                    if !j.detail.is_empty() {
                        resp.on_hover_text(RichText::new(&j.detail).monospace().size(13.0));
                    }
                };
                above.iter().for_each(|j| show(ui, j));
                if !below.is_empty() {
                    let text = if ko { format!("끝난 일 {}개", below.len()) } else { format!("{} ended", below.len()) };
                    let more = if facts.all_jobs { t("접기", "Show less") } else { t("모두 보기", "Show all") };
                    if row(ui, Some((Icon::Dot, asleep())), &text, hues().dim, more, hues().dim, true).clicked() {
                        facts.all_jobs = !facts.all_jobs;
                    }
                    if facts.all_jobs {
                        below.iter().take(50).for_each(|j| show(ui, j));
                    }
                }
                if above.iter().any(|j| state(j) == State::Runs) {
                    ui.ctx().request_repaint_after(Duration::from_secs(1));
                }
            }
            line(ui);
        }
        let files = made(&found.sent, new, &s.project_path);
        if self.part(ui, "files", t("만든 파일", "Files it has made"), (&count(files.len()), hues().faint)) {
            if files.is_empty() {
                quiet(ui, t("아직 없어요", "None yet"));
            }
            let inside = wsl::is_inside(&s.key);
            for m in files.iter().take(if facts.all_files { 200 } else { FEW }) {
                let name = m.path.file_name().map(|n| visible(&n.to_string_lossy())).unwrap_or_default();
                let is_there = inside || s.key.starts_with("demo-") || facts.is_there(&m.path);
                let (ink, rest) = match is_there {
                    true => (hues().text, m.when.map(|w| fmt_ago(SystemTime::from(w), ko)).unwrap_or_default()),
                    false => (hues().faint, t("지금은 없음", "Gone").into()),
                };
                let icon = if is_picture(&m.path) { Icon::Picture } else { Icon::Sheet };
                let resp = row(ui, Some((icon, if is_there { hues().accent } else { hues().faint })), &name, ink, &rest, hues().faint, is_there && !inside);
                if resp.on_hover_text(visible(&m.path.to_string_lossy())).clicked() {
                    match peek::can_show(&m.path) {
                        true => next = Some(View::File(Peek::new(&m.path, ui.ctx()), name, false)),
                        false if is_harmless(&m.path) => services::open_file(&m.path),
                        false => services::show_file(&m.path),
                    }
                }
            }
            if files.len() > FEW {
                ui.add_space(6.0);
                let text = match (facts.all_files, ko) {
                    (true, _) => t("접기", "Show less").to_string(),
                    (false, true) => format!("{}개 모두 보기", files.len()),
                    (false, false) => format!("Show all {}", files.len()),
                };
                if quiet_button(ui, &text) {
                    facts.all_files = !facts.all_files;
                }
            }
        }
        line(ui);
        let text = if s.agent == Agent::Codex { t("Codex가 늘 읽는 것", "What Codex always reads") } else { t("Claude가 기억하는 것", "What Claude keeps in mind") };
        if self.part(ui, "notes", text, (&count(found.rules.len() + found.memory.is_some() as usize), hues().faint)) {
            if found.rules.is_empty() && found.memory.is_none() {
                quiet(ui, t("지침 파일이 아직 없어요", "There is no file with rules yet"));
            }
            for (path, reach) in &found.rules {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let title = format!("{} {name}", t("지침", "Rules"));
                let rest = match reach {
                    Reach::Here => t("이 프로젝트", "This project"),
                    Reach::Above => t("위 폴더", "A folder above"),
                    Reach::All => t("모든 프로젝트", "All projects"),
                };
                if row(ui, Some((Icon::Sheet, hues().accent)), &title, hues().text, rest, hues().faint, true).on_hover_text(path.to_string_lossy()).clicked() {
                    next = Some(View::File(Peek::new(path, ui.ctx()), title, false));
                }
            }
            if let Some(memory) = &found.memory {
                let rest = match (ko, memory.notes.len().max(1)) {
                    (true, n) => format!("{n}개"),
                    (false, 1) => "1 note".into(),
                    (false, n) => format!("{n} notes"),
                };
                if row(ui, Some((Icon::Sheet, hues().accent)), t("메모리", "Memory"), hues().text, &rest, hues().faint, true).on_hover_text(t("이 프로젝트에서 스스로 적어 둔 것", "What it has noted about this project by itself")).clicked() {
                    next = Some(match &memory.list {
                        // Then the notes are in the list itself.
                        Some(list) if memory.notes.is_empty() => View::File(Peek::new(list, ui.ctx()), t("메모리", "Memory").into(), false),
                        _ => View::Notes,
                    });
                }
            }
        }
        next
    }

    /// All notes, each with a line about it.
    fn notes(&mut self, ui: &mut Ui, found: &Found) -> Option<View> {
        let mut next = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        if back_button(ui, self.t("정보로", "Back to Info")) {
            next = Some(View::All);
        }
        ui.add_space(12.0);
        ui.label(RichText::new(self.t("메모리", "Memory")).font(bold(16.0)).color(hues().text));
        ui.add_space(3.0);
        quiet(ui, self.t("Claude가 이 프로젝트에서 스스로 적어 둔 것이에요", "What Claude has noted about this project by itself"));
        line(ui);
        let Some(memory) = &found.memory else {
            quiet(ui, self.t("아직 없어요", "None yet"));
            return next;
        };
        // The light behind a row is a little wider than its words.
        let mut place = ui.available_rect_before_wrap();
        place.min.x -= 8.0;
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(place));
        egui::ScrollArea::vertical().id_salt("notes").auto_shrink([false, false]).show(&mut ui, |ui| {
            egui::Frame::NONE.inner_margin(egui::Margin { left: 8, right: 14, top: 0, bottom: 0 }).show(ui, |ui| {
                for note in &memory.notes {
                    if note_row(ui, note) {
                        next = Some(View::File(Peek::new(&note.path, ui.ctx()), note.title.clone(), true));
                    }
                }
                if let Some(list) = &memory.list {
                    line(ui);
                    ui.add_space(6.0);
                    if quiet_button(ui, self.t("목록 파일 보기", "Show the list itself")) {
                        next = Some(View::File(Peek::new(list, ui.ctx()), "MEMORY.md".into(), true));
                    }
                }
            });
        });
        next
    }

    fn file(&mut self, ui: &mut Ui, found: &Found, peek: &mut Peek, title: &str, from_notes: bool) -> Option<View> {
        let mut next = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal(|ui| {
            let back = if from_notes { self.t("메모리로", "Back to Memory") } else { self.t("정보로", "Back to Info") };
            if back_button(ui, back) {
                next = Some(if from_notes { View::Notes } else { View::All });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let opens = self.edits(&peek.path) || is_harmless(&peek.path);
                if sign_button(ui, Icon::Open, if opens { self.t("파일로 열기", "Open file") } else { self.t("폴더에서 보기", "Show in folder") }) {
                    self.show_outside(&peek.path);
                }
            });
        });
        ui.add_space(12.0);
        ui.add(Label::new(RichText::new(title).font(bold(16.0)).color(hues().text)).wrap()).on_hover_text(visible(&peek.path.to_string_lossy()));
        line(ui);
        ui.add_space(4.0);
        let name = |link: &str| {
            let notes = &found.memory.as_ref()?.notes;
            notes.iter().find(|n| n.path.file_stem().is_some_and(|s| s.to_string_lossy() == link)).map(|n| n.title.clone())
        };
        peek.show(ui, self.settings.language, name);
        next
    }

    /// Whether something that can be read here goes to the editor of the person. Pictures do not.
    fn edits(&self, path: &Path) -> bool {
        services::is_editor(&self.settings.opener) && !is_picture(path)
    }

    /// What is read here, in the editor or the program of the person, or else in its folder.
    fn show_outside(&self, path: &Path) {
        match () {
            _ if self.edits(path) => services::edit_file(path, &self.settings.opener),
            _ if is_harmless(path) => services::open_file(path),
            _ => services::show_file(path),
        }
    }
}

#[cfg(debug_assertions)]
fn demo(lang: Lang) -> Found {
    let t = |ko: &'static str, en: &'static str| tr(lang, ko, en).to_string();
    let at = |secs: i64| Some(Utc::now() - chrono::Duration::seconds(secs));
    let job = |name: String, detail: &str, began, ended, state| Job { task: String::new(), call: String::new(), name, detail: detail.into(), began: at(began), ended: if ended < 0 { None } else { at(ended) }, state };
    let mut jobs = vec![
        job(t("전체 시험 돌리기", "Run all tests"), "npm test", 223, -1, State::Runs),
        job(t("개발 서버", "Development server"), "npm run dev", 745, -1, State::Runs),
        job(t("그림 크기 줄이기", "Make the pictures smaller"), "node shrink.js", 400, 320, State::Failed),
    ];
    jobs.extend((0..8).map(|i| job(t("시험 돌리기", "Run the tests"), "npm test", 3000 + i * 500, 2900 + i * 500, State::Done)));
    let sent = [("pay-after.png", 20), ("report.md", 300)].map(|(name, secs)| Made { path: Path::new("/demo").join(name), when: at(secs) }).to_vec();
    let rules = vec![(PathBuf::from("/demo/CLAUDE.md"), Reach::Here), (PathBuf::from("/home/.claude/CLAUDE.md"), Reach::All)];
    Found { jobs, sent, rules, memory: Some(Arc::new(demo_memory(lang))), ready: true }
}

#[cfg(debug_assertions)]
fn demo_memory(lang: Lang) -> Memory {
    let note = |name: &str, (ko, en): (&'static str, &'static str), (about, words): (&'static str, &'static str)| Note { path: Path::new("/demo").join(name), title: tr(lang, ko, en).into(), about: tr(lang, about, words).into() };
    let notes = vec![
        note("refunds.md", ("환불 규칙", "Rules for refunds"), ("0원은 막고, 부분 환불은 세 번까지", "Not for 0, and in parts up to three times")),
        note("staging.md", ("스테이징 쓰는 법", "How to use staging"), ("옮기기 전에 먼저 여기서 돌리기", "Run every migration there first")),
        note("tests.md", ("시험 돌리는 법", "How to run the tests"), ("데이터베이스를 먼저 켜야 통과해요", "They need the database to pass")),
        note("words.md", ("말투", "How to write"), ("짧고 쉬운 말로, 어려운 말은 풀어서", "Short and simple, without hard words")),
    ];
    Memory { list: Some("/demo/MEMORY.md".into()), notes }
}

/// `DOTCREW_SIDE`: "notes" for all notes, "note" for one of them.
#[cfg(debug_assertions)]
fn demo_view(lang: Lang) -> View {
    match std::env::var("DOTCREW_SIDE").as_deref() {
        Ok("notes") => View::Notes,
        Ok("note") => {
            let words = tr(
                lang,
                "환불은 돈이 나가는 일이라 **막는 규칙**이 먼저예요.\n\n- 0원 환불은 `RefundError`로 막기\n- 부분 환불은 세 번까지\n- 낸 돈보다 큰 금액은 막기\n\n## 왜\n2026년 11월에 0원 환불이 그대로 통과된 적이 있어요.\n\n## 확인\n```\nnpm test -- refunds\n```",
                "A refund gives money away, so the **rules that stop it** come first.\n\n- Stop refunds of 0 with `RefundError`\n- In parts up to three times\n- Never more than was paid\n\n## Why\nIn November 2026 refunds of 0 went through.\n\n## Check\n```\nnpm test -- refunds\n```",
            );
            View::File(Peek::demo("/demo/refunds.md", words), tr(lang, "환불 규칙", "Rules for refunds").into(), true)
        }
        _ => View::All,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dotcrew-facts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn call(id: &str, tool: &str, input: Value) -> Value {
        json!({"type": "assistant", "cwd": "/work", "timestamp": "2026-12-29T07:00:00Z", "message": {"content": [{"type": "tool_use", "id": id, "name": tool, "input": input}]}})
    }

    fn result(id: &str, result: Value) -> Value {
        json!({"type": "user", "timestamp": "2026-12-29T07:00:01Z", "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": "ok"}]}, "toolUseResult": result})
    }

    fn note(task: &str, call: &str, status: &str) -> String {
        format!("<task-notification>\n<task-id>{task}</task-id>\n<tool-use-id>{call}</tool-use-id>\n<status>{status}</status>\n</task-notification>")
    }

    fn collect(lines: &[Value]) -> Collector {
        let mut all = Collector::new("", false, "/work");
        lines.iter().for_each(|l| {
            all.line(&l.to_string());
        });
        all
    }

    fn states(all: &Collector, since: Option<DateTime<Utc>>) -> Vec<(String, State)> {
        all.jobs(since).into_iter().map(|j| (j.name, j.state)).collect()
    }

    #[test]
    fn what_begins_in_the_background_ends_there() {
        let all = collect(&[
            call("t1", "Bash", json!({"command": "npm test", "description": "Run all tests"})),
            result("t1", json!({"backgroundTaskId": "b1", "stdout": ""})),
            call("t2", "Bash", json!({"command": "\nnpm run dev\nmore"})),
            result("t2", json!({"backgroundTaskId": "b2"})),
            call("t3", "Bash", json!({"command": "ls"})),
            result("t3", json!({"stdout": "task_id"})),
            call("t4", "Agent", json!({"description": "Look around", "prompt": "Find it"})),
            result("t4", json!({"status": "async_launched", "agentId": "a4"})),
            call("t5", "Bash", json!({"command": "sleep 9", "description": "Wait"})),
            result("t5", json!({"backgroundTaskId": "b5"})),
            call("t6", "TaskStop", json!({"task_id": "b5"})),
            result("t6", json!({"message": "Successfully stopped task: b5", "task_id": "b5"})),
            json!({"type": "queue-operation", "operation": "enqueue", "timestamp": "2026-12-29T07:05:00Z", "content": note("b1", "t1", "completed")}),
            // The same once more.
            json!({"type": "attachment", "timestamp": "2026-12-29T07:06:00Z", "attachment": {"commandMode": "task-notification", "prompt": note("b1", "t1", "failed")}}),
            json!({"type": "user", "timestamp": "2026-12-29T07:07:00Z", "message": {"content": note("a4", "t4", "failed")}}),
        ]);
        let name = |n: &str, s| (n.to_string(), s);
        assert_eq!(states(&all, None), [name("Wait", State::Stopped), name("Look around", State::Failed), name("npm run dev", State::Runs), name("Run all tests", State::Done)]);
        assert_eq!(all.jobs(None)[3].ended, "2026-12-29T07:05:00Z".parse().ok());
        // The agent was started again since then.
        let later = "2026-12-29T08:00:00Z".parse().ok();
        assert_eq!(states(&all, later)[2].1, State::Stopped);
        assert_eq!(states(&all, "2026-12-29T06:00:00Z".parse().ok())[2].1, State::Runs);
    }

    #[test]
    fn words_about_a_note_are_no_note() {
        let all = collect(&[
            call("t1", "Bash", json!({"command": "npm test"})),
            result("t1", json!({"backgroundTaskId": "b1"})),
            json!({"type": "user", "message": {"content": format!("what is {}", note("b1", "t1", "completed"))}}),
            json!({"type": "queue-operation", "operation": "remove", "content": note("b1", "t1", "completed")}),
            // One that tells something in between has no state.
            json!({"type": "user", "message": {"content": "<task-notification><task-id>b1</task-id></task-notification>"}}),
        ]);
        assert_eq!(all.jobs(None)[0].state, State::Runs);
    }

    #[test]
    fn it_reads_on_and_begins_again() {
        let dir = place("reads");
        let key = dir.join("s.jsonl");
        let lines = [call("t1", "Bash", json!({"command": "a"})), result("t1", json!({"backgroundTaskId": "b1"}))].map(|l| format!("{l}\n")).concat();
        // The end of the second line is not there yet.
        std::fs::write(&key, &lines[..lines.len() - 5]).unwrap();
        let mut all = Collector::new(&key.to_string_lossy(), false, "/work");
        assert!(!all.read() && all.all.is_empty());
        std::fs::write(&key, &lines).unwrap();
        assert!(all.read() && all.all.len() == 1);
        assert!(!all.read());
        std::fs::write(&key, "{}\n").unwrap();
        assert!(all.read() && all.all.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn files_stand_there_once() {
        let all = collect(&[
            call("t1", "SendUserFile", json!({"files": ["shots/a.png", "/tmp/b.zip"]})),
            call("t2", "SendUserFile", json!({"files": ["shots/a.png"]})),
        ]);
        let paths = |m: &[Made]| m.iter().map(|m| m.path.to_string_lossy().replace('\\', "/")).collect::<Vec<_>>();
        assert_eq!(paths(&all.sent), ["/tmp/b.zip", "/work/shots/a.png"]);
        let at = |t: &str| t.parse().ok();
        let new = ["/work/shots/a.png", "/work/new.rs", "/tmp/try.py"].map(|p| Made { path: p.into(), when: at("2026-12-29T09:00:00Z") });
        // A try of the agent is no work, but a file that it has sent is meant for the person.
        assert_eq!(paths(&made(&all.sent, new.to_vec(), "/work")), ["/work/shots/a.png", "/work/new.rs", "/tmp/b.zip"]);
    }

    #[test]
    fn rules_and_notes_are_found() {
        let home = place("rules");
        let project = home.join("App/shop");
        let key = home.join(".claude/projects/-App-shop/s.jsonl");
        let memory_of = key.parent().unwrap().join("memory");
        for d in [&project, &home.join(".claude"), &home.join(".codex"), &memory_of] {
            std::fs::create_dir_all(d).unwrap();
        }
        assert!(rules(&home, &project.to_string_lossy(), false).is_empty() && memory(&key, false).is_none());
        for f in [project.join("CLAUDE.md"), home.join("App/CLAUDE.md"), home.join(".claude/CLAUDE.md"), project.join("AGENTS.md"), memory_of.join("MEMORY.md"), memory_of.join("a.md"), memory_of.join("b.md")] {
            std::fs::write(f, "x").unwrap();
        }
        let found = rules(&home, &project.to_string_lossy(), false);
        assert_eq!(found, [(project.join("CLAUDE.md"), Reach::Here), (home.join("App/CLAUDE.md"), Reach::Above), (home.join(".claude/CLAUDE.md"), Reach::All)]);
        assert_eq!(rules(&home, &project.to_string_lossy(), true), [(project.join("AGENTS.md"), Reach::Here)]);
        let found = memory(&key, false).unwrap();
        assert_eq!((found.list, found.notes.len()), (Some(memory_of.join("MEMORY.md")), 2));
        assert_eq!(memory(&key, true), None);
        std::fs::remove_dir_all(home).unwrap();
    }

    /// By hand: `DOTCREW_TRY=<transcript> cargo test -- --ignored --nocapture a_real_transcript`.
    #[test]
    #[ignore]
    fn a_real_transcript() {
        let key = std::env::var("DOTCREW_TRY").unwrap();
        let (mut all, at) = (Collector::new(&key, false, ""), Instant::now());
        all.read();
        let count = |s: State| all.all.iter().filter(|j| j.state == s).count();
        println!("{} ms, runs {} done {} failed {} stopped {}, sent {}", at.elapsed().as_millis(), count(State::Runs), count(State::Done), count(State::Failed), count(State::Stopped), all.sent.len());
        all.jobs(None).iter().filter(|j| j.state == State::Runs).take(12).for_each(|j| println!("  {:?} {} {}", j.began, j.task, j.name));
    }

    #[test]
    fn only_harmless_files_open() {
        assert!(is_harmless(Path::new("/a/b.PNG")) && is_harmless(Path::new("/a/b.md")));
        assert!(!["/a/run.command", "/a/setup.exe", "/a/x.app", "/a/page.html", "/a/x", "/a/x.png.bat"].iter().any(|p| is_harmless(Path::new(p))));
    }

    #[test]
    fn time_is_easy_to_read() {
        assert_eq!([took(5, true), took(223, true), took(3600, true), took(7384, false)], ["5초", "3분 43초", "1시간", "2h 3m"]);
    }
}
