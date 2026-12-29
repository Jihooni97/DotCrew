//! Finds the transcripts and the running agents, and puts together what the app shows.

use crate::cowork;
use crate::full::{Fill, Windows};
use crate::still::{Still, AFTER, WATCH};
use crate::crew;
use crate::day::Worked;
use crate::jump::Host;
use crate::budget::Pace;
use crate::changes::Changes;
use crate::limits::Limits;
use crate::services::CLAUDE_APP;
use crate::transcript::{day, title_text, Ball, Counted, Tally, Transcript, PULSE_STEPS};
use crate::turn::{self, Kind, Now, Run, Status};
use crate::wsl;
use chrono::{DateTime, Local, Utc};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A session that says it is at work stays among the others for this long, in seconds.
const STILL_SHOWN: f64 = 3600.0;

/// Days covered by the statistics, today included.
pub const DAYS: i64 = 7;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Agent {
    Claude,
    Codex,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub key: String,
    pub agent: Agent,
    /// Where it was started: "Claude Code", "Claude 앱", "Codex".
    pub origin: String,
    /// The same in Claude Code's own words, such as "cli" and "claude-desktop". Empty for the others.
    pub started_from: String,
    /// What "open" opens: a folder, or the Claude app for Cowork.
    pub project_path: String,
    pub project_name: String,
    /// What it is about; empty if the agent has not named it.
    pub title: String,
    /// An agent process for it still runs.
    pub open: bool,
    pub status: Status,
    pub activity: String,
    pub model: String,
    pub modified: SystemTime,
    /// With everything its helpers have spent.
    pub spent: Tally,
    pub helpers_spent: Tally,
    pub last_text: String,
    /// What the last turn has changed, with its helpers.
    pub changed: Changes,
    /// The command, file or question a waiting session asks about.
    pub ask_detail: String,
    /// The request itself, if the person may answer it here.
    pub ask: Option<crate::ask::Ask>,
    pub waiting_since: Option<DateTime<Utc>>,
    /// The process that works on it, as far as that is certain.
    pub pid: Option<u32>,
    /// Where it runs. Only looked up for sessions that wait for the person.
    pub host: Option<Host>,
    /// Names what happened last, so that nobody hears about it twice.
    pub moment: String,
    /// How long the last turn took, in seconds.
    pub turn_secs: f64,
    /// The person ended the last turn.
    pub stopped: bool,
    /// Names the work that is done, by the time it began in milliseconds. `None` while there is none.
    pub finished: Option<i64>,
    /// The person has not looked at it yet.
    pub unseen: bool,
    /// How full the conversation is, as far as that is known.
    pub full: Option<Fill>,
    /// It should be at work, but nothing has come from it since then.
    pub still_since: Option<SystemTime>,
    pub pulse: [u16; PULSE_STEPS],
    /// Agents that work for this one.
    pub helpers: Vec<Session>,
}

impl Session {
    /// Open, but with nothing to do.
    pub fn sleeps(&self) -> bool {
        self.open && matches!(self.status, Status::Done | Status::Resting)
    }
}

#[derive(Clone, Debug, Default)]
pub struct ProjectStat {
    pub name: String,
    pub sessions: u32,
    pub spent: Tally,
}

/// What one agent has used.
#[derive(Clone, Debug, Default)]
pub struct Usage {
    pub today: Tally,
    pub week: Tally,
    /// Tokens of the week by model, most first.
    pub models: Vec<(String, Tally)>,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub projects: Vec<ProjectStat>,
    pub hours: [u32; 24],
    /// Label and tokens, oldest first.
    pub days: Vec<(String, u64)>,
    pub sessions: u32,
    /// The work of today and of all these days by project, the most first.
    pub day: Vec<Worked>,
    pub week_work: Vec<Worked>,
    /// Finished turns per local day.
    pub done: Vec<(i64, u32)>,
    pub claude: Usage,
    pub codex: Usage,
}

impl Stats {
    pub fn today(&self) -> Tally {
        let mut sum = self.claude.today;
        sum.add(&self.codex.today);
        sum
    }
    pub fn week(&self) -> Tally {
        let mut sum = self.claude.week;
        sum.add(&self.codex.week);
        sum
    }
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub sessions: Vec<Session>,
    pub stats: Stats,
    pub claude_limits: Option<Limits>,
    pub codex_limits: Option<Limits>,
    pub pace: Pace,
    pub scanned_at: Option<DateTime<Local>>,
}

/// Running agent processes by the folder they were started in.
#[derive(Default)]
struct Processes {
    count: HashMap<(Agent, String), usize>,
    pids: HashMap<(Agent, String), Vec<u32>>,
    /// When the programs they started began, in unix seconds.
    children: HashMap<(Agent, String), Vec<i64>>,
}

impl Processes {
    /// The process of a session. Two in the same folder can only be told apart if Claude Code says so.
    fn pid(&self, agent: Agent, folder: &str, id: &str, home: &Path) -> Option<u32> {
        let all = self.pids.get(&(agent, folder_key("", folder)))?;
        let named = |pid: &&u32| {
            let text = std::fs::read_to_string(home.join(format!(".claude/sessions/{pid}.json"))).ok()?;
            let v: serde_json::Value = serde_json::from_str(&text).ok()?;
            Some(v.get("sessionId")?.as_str()? == id)
        };
        if agent == Agent::Claude {
            if let Some(pid) = all.iter().find(|p| named(p) == Some(true)) {
                return Some(*pid);
            }
            // The only one there is another session for certain.
            return if let [pid] = all[..] { (named(&&pid) != Some(false)).then_some(pid) } else { None };
        }
        if let [pid] = all[..] { Some(pid) } else { None }
    }

    /// Those inside of a Linux. They have no number that means something out here.
    fn add_linux(&mut self, distro: &str, all: &[wsl::Process]) {
        let asks_login = |p: &wsl::Process| p.args.iter().any(|a| a == "auth" || a == "login");
        let agents: HashMap<u32, (Agent, String)> =
            all.iter().filter(|p| !asks_login(p)).filter_map(|p| Some((p.pid, (p.agent()?, folder_key(distro, &p.folder))))).collect();
        for p in all {
            match (agents.get(&p.pid), agents.get(&p.parent)) {
                (Some(key), above) if above != Some(key) => *self.count.entry(key.clone()).or_default() += 1,
                (None, Some(key)) => self.children.entry(key.clone()).or_default().push(p.started),
                _ => {}
            }
        }
    }

    fn run(&self, agent: Agent, distro: &str, folder: &str, asked_at: DateTime<Utc>) -> Run {
        let key = (agent, folder_key(distro, folder));
        if !self.count.contains_key(&key) {
            return Run::Unknown;
        }
        // Start times are whole seconds, and an entry can be written a little late.
        let from = asked_at.timestamp() - 3;
        let started = self.children.get(&key).is_some_and(|v| v.iter().any(|t| *t >= from));
        if started { Run::Started } else { Run::NotStarted }
    }
}

/// One spelling for a folder. Windows does not care about capitals and has two kinds of slashes, and the
/// folder of a process ends with one.
fn folder_key(distro: &str, folder: &str) -> String {
    if !distro.is_empty() {
        return format!("{distro}:{folder}");
    }
    if cfg!(windows) { folder.replace('/', "\\").trim_end_matches('\\').to_lowercase() } else { folder.into() }
}

/// The agent that a process is, by its name and the start of its command. Installed with npm, the program
/// is Node and the agent its first argument.
pub fn agent_of(p: &sysinfo::Process) -> Option<Agent> {
    let mut names = vec![p.name().to_string_lossy().to_string()];
    names.extend(p.cmd().iter().take(2).map(|a| a.to_string_lossy().to_string()));
    let agent = named_agent(&names)?;
    // On Windows the Claude app has the same name as Claude Code. Apps of this kind bring this folder.
    let is_app = cfg!(windows) && p.exe().and_then(Path::parent).is_some_and(|d| d.join("resources").is_dir());
    (!is_app).then_some(agent)
}

/// Whether an agent still has this number.
pub fn is_agent(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let (mut sys, pid) = (System::new(), Pid::from_u32(pid));
    let what = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always).with_exe(UpdateKind::Always);
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, what);
    sys.process(pid).and_then(agent_of).is_some()
}

/// The agents of this kind that were started in a folder.
pub fn agents_in(agent: Agent, folder: &str) -> Vec<u32> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut sys = System::new();
    let what = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always).with_exe(UpdateKind::Always).with_cwd(UpdateKind::Always);
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, what);
    let is_there = |p: &sysinfo::Process| p.cwd().is_some_and(|c| folder_key("", &c.to_string_lossy()) == folder_key("", folder));
    sys.processes().iter().filter(|(_, p)| agent_of(p) == Some(agent) && is_there(p)).map(|(pid, _)| pid.as_u32()).collect()
}

pub fn named_agent(names: &[String]) -> Option<Agent> {
    let named = |wanted: &str, script: &str| {
        names.iter().any(|n| {
            let last = last_part(n);
            if !cfg!(windows) {
                return last == wanted;
            }
            // There npm starts Node with the script itself.
            let whole = n.to_lowercase().replace('/', "\\");
            [wanted.to_string(), format!("{wanted}.exe")].contains(&last.to_lowercase()) || whole.ends_with(script)
        })
    };
    if named("claude", r"\claude-code\cli.js") {
        Some(Agent::Claude)
    } else if named("codex", r"\codex\bin\codex.js") {
        Some(Agent::Codex)
    } else {
        None
    }
}

/// All transcripts below `dir` that changed after `since`.
pub fn transcripts(dir: &Path, since: SystemTime, out: &mut Vec<(PathBuf, SystemTime)>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        // Links are not followed, so there is no way to go around in circles.
        match entry.file_type() {
            Ok(t) if t.is_dir() => transcripts(&path, since, out),
            Ok(t) if t.is_file() && path.extension().is_some_and(|x| x == "jsonl") => {
                if let Some(at) = entry.metadata().and_then(|m| m.modified()).ok().filter(|at| *at >= since) {
                    out.push((path, at));
                }
            }
            _ => {}
        }
    }
}

pub fn last_part(path: &str) -> String {
    Path::new(path).file_name().map_or_else(|| path.into(), |n| n.to_string_lossy().into())
}

fn quiet_for(at: SystemTime) -> f64 {
    SystemTime::now().duration_since(at).unwrap_or_default().as_secs_f64()
}

fn seconds_since(at: DateTime<Utc>) -> f64 {
    ((Utc::now() - at).num_milliseconds() as f64 / 1000.0).max(0.0)
}

/// What wrote a transcript, as far as its place tells.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    Usual,
    Xcode,
    Cowork,
}

struct Found {
    agent: Agent,
    place: Place,
    /// The Linux in Windows that it is in, or empty.
    distro: String,
    path: PathBuf,
    at: SystemTime,
}

/// The name a session goes by: that of its transcript, for Codex only the end of it.
pub fn id_of(agent: Agent, path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let start = if agent == Agent::Codex { stem.len().saturating_sub(36) } else { 0 };
    stem.get(start..).unwrap_or(&stem).into()
}

/// The session that the writer of this transcript helps. Claude Code keeps those of helpers in
/// "<session>/subagents", some of them in folders below that.
fn boss_of(path: &Path, t: &Transcript) -> Option<String> {
    let folder = path.ancestors().skip(1).find(|d| d.ends_with("subagents")).and_then(Path::parent).and_then(Path::file_name);
    folder.map(|n| n.to_string_lossy().into()).or_else(|| Some(t.works_for.clone()).filter(|b| !b.is_empty()))
}

fn project_name(place: Place, t: &Transcript) -> String {
    if place == Place::Cowork { cowork::NAME.into() } else { last_part(&t.project_folder) }
}

fn origin(agent: Agent, started_from: &str, place: Place, ko: bool) -> String {
    match (agent, started_from) {
        (Agent::Codex, _) => "Codex",
        _ if place == Place::Xcode => "Claude · Xcode",
        _ if place == Place::Cowork && ko => "Claude 앱",
        _ if place == Place::Cowork => "Claude app",
        (_, "claude-desktop") if ko => "Claude 앱",
        (_, "claude-desktop") => "Claude app",
        _ => "Claude Code",
    }
    .into()
}

/// Codex keeps the titles of its sessions in one list, apart from the transcripts.
#[derive(Default)]
pub struct CodexTitles {
    read: Option<(SystemTime, u64)>,
    by_id: HashMap<String, String>,
}

impl CodexTitles {
    pub fn refresh(&mut self, file: &Path) {
        let now = std::fs::metadata(file).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
        if now != self.read {
            self.read = now;
            self.by_id = Self::parse(&std::fs::read_to_string(file).unwrap_or_default());
        }
    }

    /// A new title is added at the end.
    fn parse(list: &str) -> HashMap<String, String> {
        let entries = list.lines().filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok());
        entries.filter_map(|e| Some((e.get("id")?.as_str()?.to_string(), title_text(e.get("thread_name")?.as_str()?)))).collect()
    }

    pub fn of(&self, path: &Path) -> String {
        self.by_id.get(&id_of(Agent::Codex, path)).cloned().unwrap_or_default()
    }
}

/// Which process works on which session of Claude Code, as it notes down itself in "sessions/<pid>.json". It
/// tidies up when it ends, but not when somebody closes the terminal.
#[derive(Default)]
struct Owners {
    known: HashMap<String, Owner>,
    /// The processes whose notes are there now, and the folder in each note.
    noted: HashMap<u32, String>,
    /// Sessions in a container, about which nothing is known here.
    elsewhere: HashSet<String>,
}

#[derive(Clone, Copy)]
struct Owner {
    pid: u32,
    /// When it had started, in unix seconds. A process that began later has only got its number.
    started: Option<i64>,
    /// It shows a question to the person since then.
    asks_since: Option<DateTime<Utc>>,
    /// It says that it is at work.
    busy: bool,
}

/// A question about something the agent wants to do. "dialog open" is one that the person has opened.
const QUESTIONS: [&str; 3] = ["permission prompt", "input needed", "sandbox request"];

impl Owners {
    fn refresh(&mut self, home: &Path, runs: impl Fn(&Owner) -> bool) {
        // Only what a note says now counts, not what one said that is gone.
        self.known.values_mut().for_each(|o| o.asks_since = None);
        self.noted.clear();
        for entry in std::fs::read_dir(home.join(".claude/sessions")).into_iter().flatten().flatten() {
            let path = entry.path();
            let Some(pid) = path.file_name().and_then(|n| n.to_str()?.strip_suffix(".json")?.parse().ok()) else { continue };
            let named = std::fs::read(&path).ok().and_then(|t| serde_json::from_slice::<serde_json::Value>(&t).ok());
            let text = |key: &str| named.as_ref().and_then(|v| v.get(key)?.as_str());
            if let Some(id) = text("sessionId") {
                // In a container the same number is another process, about which nothing is known here.
                if text("pidDomain") != Some(if cfg!(windows) { "win32" } else { "darwin" }) {
                    self.known.remove(id);
                    self.elsewhere.insert(id.into());
                    continue;
                }
                // Continued somewhere else, a session has an old note and a new one.
                let number = |key: &str| named.as_ref().and_then(|v| v.get(key)?.as_i64());
                let owner = Owner { pid, started: number("startedAt").map(|ms| ms / 1000), asks_since: None, busy: text("status") == Some("busy") };
                let there = runs(&owner);
                if there {
                    self.noted.insert(pid, text("cwd").unwrap_or_default().into());
                }
                if there || !self.known.contains_key(id) {
                    let asks = text("status") == Some("waiting") && text("waitingFor").is_some_and(|w| QUESTIONS.contains(&w));
                    let since = number("statusUpdatedAt").and_then(DateTime::from_timestamp_millis);
                    self.known.insert(id.into(), Owner { asks_since: since.filter(|_| asks), ..owner });
                }
            }
        }
    }

    /// The process of this session has gone, for certain.
    fn has_ended(&self, id: &str, runs: impl Fn(&Owner) -> bool) -> bool {
        self.known.get(id).is_some_and(|o| !runs(o))
    }

    /// Every agent in the folder says which session it works on, and none names this one: it had been closed before
    /// DotCrew was started. A note follows its process to another session, also after `/clear`.
    fn is_left(&self, id: &str, agents: &[u32]) -> bool {
        !agents.is_empty() && agents.iter().all(|a| self.noted.contains_key(a)) && !self.known.contains_key(id) && !self.elsewhere.contains(id)
    }

    /// The process that says it is at work on this session.
    fn busy(&self, id: &str, runs: impl Fn(&Owner) -> bool) -> Option<u32> {
        self.known.get(id).filter(|o| o.busy && self.noted.contains_key(&o.pid) && runs(o)).map(|o| o.pid)
    }

    /// The process that shows a question of this session right now, and since when.
    fn asking(&self, id: &str, runs: impl Fn(&Owner) -> bool) -> Option<(u32, DateTime<Utc>)> {
        self.known.get(id).filter(|o| runs(o)).and_then(|o| Some((o.pid, o.asks_since?)))
    }
}

/// Whether the process of this note is still there.
fn runs(sys: &sysinfo::System, o: &Owner) -> bool {
    let Some(p) = sys.process(sysinfo::Pid::from_u32(o.pid)) else { return false };
    o.started.map_or_else(|| agent_of(p) == Some(Agent::Claude), |at| p.start_time() as i64 <= at)
}

/// How long after a call the question came up, if the call can be what the question is about.
fn asked_after(t: &Transcript, since: DateTime<Utc>) -> Option<chrono::Duration> {
    let call = t.calls.first().filter(|c| !t.failed && t.ball == Ball::Agent && !matches!(c.kind, Kind::Helper | Kind::Wait | Kind::Plan))?;
    Some(since - call.at).filter(|d| *d >= chrono::Duration::zero())
}

pub struct Monitor {
    pace: Pace,
    owners: Owners,
    files: HashMap<PathBuf, Transcript>,
    codex_titles: CodexTitles,
    cowork_titles: cowork::Titles,
    counted: Counted,
    windows: Windows,
    still: Still,
    sys: sysinfo::System,
    #[cfg(target_os = "macos")]
    marks: HashMap<u32, crate::os::processes::Mark>,
    /// How often it has looked at the processes.
    #[cfg(target_os = "macos")]
    looks: u32,
    /// The numbers of the agents and their helpers.
    agents: Vec<u32>,
    hosts: HashMap<u32, Option<Host>>,
    linux: wsl::Watch,
    /// The transcripts in a Linux as they were read last, and the titles of Codex there.
    linux_read: HashMap<PathBuf, wsl::File>,
    linux_titles: HashMap<String, CodexTitles>,
    /// The switches of the last scan.
    watched: (bool, bool),
}

impl Monitor {
    pub fn new() -> Self {
        Monitor {
            pace: Pace::default(),
            owners: Owners::default(),
            files: HashMap::new(),
            codex_titles: CodexTitles::default(),
            cowork_titles: cowork::Titles::default(),
            counted: Counted::default(),
            windows: Windows::default(),
            still: Still::new(SystemTime::now()),
            sys: sysinfo::System::new(),
            #[cfg(target_os = "macos")]
            marks: HashMap::new(),
            #[cfg(target_os = "macos")]
            looks: 0,
            agents: Vec::new(),
            hosts: HashMap::new(),
            linux: wsl::Watch::default(),
            linux_read: HashMap::new(),
            linux_titles: HashMap::new(),
            watched: (false, false),
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn look_at_processes(&mut self) {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
        // Nothing changes the command of a process on Windows.
        let how = if cfg!(windows) { UpdateKind::OnlyIfNotSet } else { UpdateKind::Always };
        self.sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_cwd(how).with_cmd(how).with_exe(how));
    }

    /// Reading the commands of all processes takes most of the time of a scan, so it reads those that are new or
    /// different. A script that ends with "exec claude" becomes the agent and keeps its number, but not its mark.
    #[cfg(target_os = "macos")]
    fn look_at_processes(&mut self) {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
        /// About once a minute it reads all of them, in case something has changed without a mark.
        const ALL: u32 = 30;
        /// Node gives itself another name a moment after the start.
        const YOUNG: u64 = 10;
        let marks = crate::os::processes::marks();
        let now = Utc::now().timestamp() as u64;
        let all = self.looks.is_multiple_of(ALL) || marks.is_empty();
        self.looks = self.looks.wrapping_add(1);
        let is_new = |pid: &u32, m: &crate::os::processes::Mark| self.marks.get(pid) != Some(m) || m.started + YOUNG > now || self.agents.contains(pid);
        let new = marks.iter().filter(|(pid, m)| is_new(pid, m)).map(|(pid, _)| *pid);
        // Those that are gone have to be named as well to be forgotten.
        let gone = self.marks.keys().filter(|pid| !marks.contains_key(pid)).copied();
        let some: Vec<_> = new.chain(gone).map(sysinfo::Pid::from_u32).collect();
        let what = ProcessRefreshKind::nothing().with_cwd(UpdateKind::Always).with_cmd(UpdateKind::Always);
        self.sys.refresh_processes_specifics(if all { ProcessesToUpdate::All } else { ProcessesToUpdate::Some(&some) }, true, what);
        self.marks = marks;
    }

    /// The numbers of the agents and their helpers, as the last scan has found them.
    pub fn agents(&self) -> &[u32] {
        &self.agents
    }

    #[cfg(all(test, unix))]
    fn processes(&mut self) -> Processes {
        self.look_at_processes();
        self.sort_processes()
    }

    /// Finds the agents among the processes. The notes of Claude Code have to be read before.
    fn sort_processes(&mut self) -> Processes {
        // Codex starts helpers with names like "codex-linux-sandbox".
        let helps = |p: &sysinfo::Process| p.name().to_string_lossy().to_lowercase().starts_with("codex-");
        self.agents = self.sys.processes().iter().filter(|(_, p)| agent_of(p).is_some() || helps(p)).map(|(pid, _)| pid.as_u32()).collect();
        let mut found = Processes::default();
        let mut agents = HashMap::new();
        for (pid, p) in self.sys.processes() {
            let Some(agent) = agent_of(p) else { continue };
            // Our own question about the login is no session.
            let asks_login = p.cmd().iter().any(|a| a == "auth" || a == "login");
            // Nor is the Codex that puts words into a queue for us.
            let helps_us = p.parent().is_some_and(|p| p.as_u32() == std::process::id()) && p.cmd().iter().any(|a| a == "app-server");
            if let (Some(folder), false) = (p.cwd(), asks_login || helps_us) {
                agents.insert(*pid, (agent, folder_key("", &folder.to_string_lossy())));
            }
        }
        // In a terminal of an administrator a process hides its folder and its command from us, but it can still
        // write a note about itself. This goes for Claude Code only.
        for (pid, folder) in self.owners.noted.iter().filter(|(_, f)| !f.is_empty()) {
            let hides = self.sys.process(sysinfo::Pid::from_u32(*pid)).is_some_and(|p| p.cwd().is_none());
            if hides {
                agents.insert(sysinfo::Pid::from_u32(*pid), (Agent::Claude, folder_key("", folder)));
                if !self.agents.contains(pid) {
                    self.agents.push(*pid);
                }
            }
        }
        for (pid, key) in &agents {
            // A starter script and the agent it started are one session.
            let parent = self.sys.process(*pid).and_then(|p| p.parent());
            if parent.is_none_or(|pp| agents.get(&pp) != Some(key)) {
                *found.count.entry(key.clone()).or_default() += 1;
                found.pids.entry(key.clone()).or_default().push(pid.as_u32());
            }
        }
        for (pid, p) in self.sys.processes() {
            // Windows adds this one to every program with a console; the agent did not start it.
            if cfg!(windows) && p.name() == "conhost.exe" {
                continue;
            }
            if let Some(key) = p.parent().and_then(|pp| agents.get(&pp)).filter(|_| !agents.contains_key(pid)) {
                found.children.entry(key.clone()).or_default().push(p.start_time() as i64);
            }
        }
        found
    }

    pub fn scan(&mut self, show_resting: bool, watch_codex: bool, watch_wsl: bool, ko: bool) -> Snapshot {
        let linux = self.linux.known(watch_wsl);
        if self.watched != (watch_codex, watch_wsl) {
            // What was left out has to be counted anew.
            self.watched = (watch_codex, watch_wsl);
            self.files.clear();
            self.linux_read.clear();
            self.counted = Counted::default();
        }
        self.scan_in(&dirs::home_dir().unwrap_or_default(), &linux, show_resting, watch_codex, ko)
    }

    /// Reads a transcript in a Linux only if it has just told of something new in it.
    fn read_linux(&mut self, f: &Found, known: &wsl::Known) {
        let Some(file) = known.look.files.iter().find(|x| x.path == f.path) else { return };
        if !known.awake || self.linux_read.get(&f.path) == Some(file) {
            return;
        }
        self.linux_read.insert(f.path.clone(), file.clone());
        self.files.entry(f.path.clone()).or_default().catch_up(&f.path, f.agent == Agent::Codex, &mut self.counted);
        if f.agent == Agent::Codex {
            let list = wsl::path_in(&f.distro, &format!("{}/.codex/session_index.jsonl", known.look.home));
            self.linux_titles.entry(f.distro.clone()).or_default().refresh(Path::new(&list));
        }
    }

    /// What each program that this process has started has used of the processor so far, in milliseconds.
    fn used_below(&mut self, pid: u32) -> HashMap<u32, u64> {
        use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate};
        let mut below = vec![Pid::from_u32(pid)];
        let mut i = 0;
        while let Some(parent) = below.get(i).copied() {
            let new: Vec<Pid> = self.sys.processes().iter().filter(|(p, x)| x.parent() == Some(parent) && !below.contains(p)).map(|(p, _)| *p).collect();
            below.extend(new);
            i += 1;
        }
        let below = &below[1..];
        self.sys.refresh_processes_specifics(ProcessesToUpdate::Some(below), false, ProcessRefreshKind::nothing().with_cpu());
        below.iter().filter_map(|p| self.sys.process(*p)).map(|p| (p.pid().as_u32(), p.accumulated_cpu_time())).collect()
    }

    /// Finds the sessions of Claude Code from which nothing has come for a long time, though they are at work.
    fn find_still(&mut self, sessions: &mut [Session], helped: &HashMap<String, SystemTime>, ko: bool) {
        self.still.look(SystemTime::now());
        for s in sessions.iter_mut().filter(|s| s.status == Status::Working && s.agent == Agent::Claude) {
            let path = Path::new(&s.key);
            let id = id_of(s.agent, path);
            let Some(pid) = self.owners.busy(&id, |o| runs(&self.sys, o)) else { continue };
            let heard = helped.get(&id).map_or(s.modified, |at| s.modified.max(*at));
            if SystemTime::now().duration_since(heard).unwrap_or_default() < WATCH {
                continue;
            }
            let calls = self.files.get(path).map_or(&[][..], |t| &t.calls);
            // It waits on purpose.
            if calls.iter().any(|c| c.kind == Kind::Wait) {
                continue;
            }
            let limit = calls.iter().filter_map(|c| c.limit).reduce(f64::max);
            let name = calls.first().map(|c| c.id.clone()).unwrap_or_default();
            let used = self.used_below(pid);
            if self.still.is_still(&s.key, heard, used, limit) {
                s.still_since = Some(heard);
                s.moment = format!("still {name} {}", DateTime::<Utc>::from(heard).timestamp_millis());
                // The last thing that it was seen to do.
                if s.activity.is_empty() {
                    s.activity = turn::thinking(ko);
                }
            }
        }
    }

    fn scan_in(&mut self, home: &Path, linux: &HashMap<String, wsl::Known>, show_resting: bool, watch_codex: bool, ko: bool) -> Snapshot {
        let since = SystemTime::now() - Duration::from_secs(DAYS as u64 * 86400);
        const XCODE: &str = "Library/Developer/Xcode/CodingAssistant/ClaudeAgentConfig/projects";
        let mut places = vec![
            (Agent::Claude, Place::Usual, home.join(".claude/projects")),
            (Agent::Claude, Place::Xcode, home.join(XCODE)),
        ];
        places.extend(cowork::places(home).into_iter().map(|p| (Agent::Claude, Place::Cowork, p)));
        if watch_codex {
            places.push((Agent::Codex, Place::Usual, home.join(".codex/sessions")));
        }
        let mut found = Vec::new();
        for (agent, place, dir) in places {
            let mut files = Vec::new();
            transcripts(&dir, since, &mut files);
            found.extend(files.into_iter().map(|(path, at)| Found { agent, place, distro: String::new(), path, at }));
        }
        for (distro, known) in linux {
            for file in &known.look.files {
                let agent = if file.path.components().any(|c| c.as_os_str() == ".codex") { Agent::Codex } else { Agent::Claude };
                if let Some(at) = file.at.filter(|at| *at >= since && (agent == Agent::Claude || watch_codex)) {
                    found.push(Found { agent, place: Place::Usual, distro: distro.clone(), path: file.path.clone(), at });
                }
            }
        }
        // Oldest first: a copy must not take the tokens of the session it was copied from.
        found.sort_by_key(|f| f.at);
        for f in &found {
            if let Some(known) = linux.get(&f.distro) {
                self.files.entry(f.path.clone()).or_default();
                self.read_linux(f, known);
                continue;
            }
            self.files.entry(f.path.clone()).or_default().catch_up(&f.path, f.agent == Agent::Codex, &mut self.counted);
        }
        for f in found.iter().filter(|f| f.agent == Agent::Claude && f.distro.is_empty() && quiet_for(f.at) < STILL_SHOWN) {
            let Some(t) = self.files.get_mut(&f.path).filter(|t| t.ball == Ball::Agent && !t.is_helper) else { continue };
            if let Some(at) = crate::send::stopped_at(&id_of(f.agent, &f.path)) {
                t.stopped_at(at);
            }
        }
        let there: HashSet<&PathBuf> = found.iter().map(|f| &f.path).collect();
        self.files.retain(|path, _| there.contains(path));
        self.linux_read.retain(|path, _| there.contains(path));

        if watch_codex {
            self.codex_titles.refresh(&home.join(".codex/session_index.jsonl"));
        }

        self.windows.refresh(home);
        self.look_at_processes();
        let sys = &self.sys;
        self.owners.refresh(home, |o| runs(sys, o));
        // Newest first: of the sessions in one folder, as many are open as agents run there.
        let mut processes = self.sort_processes();
        for (distro, known) in linux.iter().filter(|(_, k)| k.awake) {
            processes.add_linux(distro, &known.look.processes);
        }
        let runs = |o: &Owner| runs(&self.sys, o);
        let mut left = processes.count.clone();
        let mut sessions = Vec::new();
        let mut helpers: HashMap<String, Vec<Session>> = HashMap::new();
        let mut helpers_spent: HashMap<(Agent, String), Tally> = HashMap::new();
        let mut helpers_changed: HashMap<String, Vec<(Option<DateTime<Utc>>, &Changes)>> = HashMap::new();
        // When something came from a helper for the last time.
        let mut helped: HashMap<String, SystemTime> = HashMap::new();
        for f in &found {
            let t = &self.files[&f.path];
            if let Some(boss) = boss_of(&f.path, t) {
                helped.entry(boss.clone()).and_modify(|at| *at = f.at.max(*at)).or_insert(f.at);
                helpers_changed.entry(boss.clone()).or_default().push((t.last_at, &t.changed));
                helpers_spent.entry((f.agent, boss)).or_default().add(&t.total());
            }
        }
        // A session and its helpers ask in the same terminal. The question is about the call right before it.
        let mut asking: HashMap<String, (chrono::Duration, &PathBuf, u32)> = HashMap::new();
        for f in found.iter().filter(|f| f.agent == Agent::Claude && f.distro.is_empty()) {
            let t = &self.files[&f.path];
            let id = boss_of(&f.path, t).unwrap_or_else(|| id_of(f.agent, &f.path));
            let Some((pid, since)) = self.owners.asking(&id, runs) else { continue };
            if let Some(after) = asked_after(t, since).filter(|a| asking.get(&id).is_none_or(|(best, ..)| a < best)) {
                asking.insert(id, (after, &f.path, pid));
            }
        }
        for Found { agent, place, distro, path, at: modified } in found.iter().rev() {
            let t = &self.files[path];
            let boss = boss_of(path, t);
            let asks = asking.get(boss.as_deref().unwrap_or(&id_of(*agent, path))).filter(|(_, p, _)| *p == path).map(|(.., pid)| *pid);
            let helper = t.is_helper || boss.is_some();
            let ended = *agent == Agent::Claude && distro.is_empty() && {
                let id = boss.clone().unwrap_or_else(|| id_of(*agent, path));
                let there = [&t.first_folder, &t.project_folder, &t.folder].into_iter().flat_map(|f| processes.pids.get(&(*agent, folder_key("", f)))).flatten();
                self.owners.has_ended(&id, runs) || *place == Place::Usual && self.owners.is_left(&id, &there.copied().collect::<Vec<_>>())
            };
            // The process stays in the folder it was started in, whatever folder the agent works in.
            let home_folder = [&t.first_folder, &t.project_folder, &t.folder].into_iter().filter(|_| !ended).find(|f| left.get(&(*agent, folder_key(distro, f))).is_some_and(|n| *n > 0));
            let open = home_folder.is_some();
            if let (Some(folder), false) = (home_folder, helper) {
                *left.get_mut(&(*agent, folder_key(distro, folder))).unwrap() -= 1;
            }
            let run = match (home_folder, t.calls.first()) {
                (Some(folder), Some(call)) => processes.run(*agent, distro, folder, call.at),
                _ => Run::Unknown,
            };
            let quiet = quiet_for(*modified);
            let since = t.asked_at().map_or(0.0, seconds_since);
            // What Claude Code says itself goes before the guess, for as long as it takes.
            let status = if asks.is_some() { Status::YourTurn } else { turn::status(t, since, Now { quiet, open, run }) };
            // An agent that says it is at work is not at rest, however long it has said nothing.
            let thinks = status == Status::Resting && t.ball == Ball::Agent && !t.failed && t.calls.is_empty() && quiet >= AFTER.as_secs_f64() && quiet < STILL_SHOWN;
            let thinks = thinks && !helper && open && distro.is_empty() && self.owners.busy(&id_of(*agent, path), runs).is_some();
            let status = if thinks { Status::Working } else { status };
            let open = open || asks.is_some();
            // Somebody closed the terminal: nobody works there any more, and nobody can answer.
            if ended && status.is_active() {
                continue;
            }
            if status == Status::Resting && (!open || helper || t.ball == Ball::Nobody) {
                continue;
            }
            let title = match (agent, place) {
                (Agent::Codex, _) if !distro.is_empty() => self.linux_titles.get(distro).map(|t| t.of(path)).unwrap_or_default(),
                (Agent::Codex, _) => self.codex_titles.of(path),
                (_, Place::Cowork) => Some(self.cowork_titles.of(path)).filter(|t| !t.is_empty()).unwrap_or_else(|| t.title.clone()),
                _ => t.title.clone(),
            };
            let pid = asks.or_else(|| home_folder.filter(|_| status.needs_you() && distro.is_empty()).and_then(|f| processes.pid(*agent, f, &id_of(*agent, path), home)));
            let helpers_spent = helpers_spent.get(&(*agent, id_of(*agent, path))).filter(|_| !helper).copied().unwrap_or_default();
            let mut spent = t.total();
            spent.add(&helpers_spent);
            let mut changed = t.changed.clone();
            // Only of the helpers that worked in this turn.
            for (_, c) in helpers_changed.get(&id_of(*agent, path)).into_iter().flatten().filter(|(at, _)| *at >= t.turn_began) {
                changed.join(c);
            }
            let mut origin = origin(*agent, &t.started_from, *place, ko);
            if !distro.is_empty() {
                origin = format!("{origin} · {distro}");
            }
            let project_path = match place {
                Place::Cowork => CLAUDE_APP.into(),
                _ if !distro.is_empty() && !t.project_folder.is_empty() => wsl::path_in(distro, &t.project_folder),
                _ => t.project_folder.clone(),
            };
            let session = Session {
                key: path.to_string_lossy().into(),
                agent: *agent,
                origin,
                started_from: t.started_from.clone(),
                project_path,
                project_name: project_name(*place, t),
                title,
                open,
                status,
                activity: activity(t, status, ko),
                model: t.model.clone(),
                modified: *modified,
                spent,
                helpers_spent,
                last_text: t.answer.clone(),
                changed,
                ask_detail: t.calls.first().map(|c| c.detail.clone()).unwrap_or_default(),
                ask: None,
                waiting_since: t.asked_at().filter(|_| status == Status::YourTurn),
                pid,
                host: None,
                moment: moment(t, status),
                turn_secs: t.turn_began.zip(t.last_at).map_or(0.0, |(a, b)| (b - a).num_seconds() as f64),
                stopped: t.stopped,
                finished: t.turn_began.filter(|_| matches!(status, Status::Done | Status::Resting) && t.ball == Ball::Person && !t.stopped).map(|at| at.timestamp_millis()),
                unseen: false,
                full: self.windows.fill(t, *agent == Agent::Codex).filter(|_| !helper),
                still_since: None,
                pulse: t.pulse(),
                helpers: vec![],
            };
            match boss {
                // Codex helpers check the work of their session and have nothing to tell the person.
                Some(id) if status.is_active() && *agent == Agent::Claude => helpers.entry(id).or_default().push(session),
                _ if helper => {}
                _ => sessions.push(session),
            }
        }
        for s in &mut sessions {
            if let Some(list) = helpers.remove(&id_of(s.agent, Path::new(&s.key))) {
                take_in(s, list, ko);
            }
        }
        self.find_still(&mut sessions, &helped, ko);
        self.find_hosts(&mut sessions);
        // What the person has not looked at yet stays; `Seen` decides that.
        sessions.retain(|s| show_resting || s.status != Status::Resting || s.finished.is_some());
        sessions.sort_by_key(|s| (s.status.order(), std::cmp::Reverse(s.modified)));
        let codex_limits = self.files.values().filter_map(|t| t.limits.as_ref()).max_by_key(|l| l.at).cloned();
        let claude_limits = Limits::load_claude();
        self.pace.look("Claude", claude_limits.as_ref());
        self.pace.look("Codex", codex_limits.as_ref());
        Snapshot { sessions, stats: self.stats(&found), claude_limits, codex_limits, pace: self.pace.clone(), scanned_at: Some(Local::now()) }
    }

    /// Looking is slow, and an agent never moves to another terminal.
    fn find_hosts(&mut self, sessions: &mut [Session]) {
        let wanted: Vec<u32> = sessions.iter().filter_map(|s| s.pid).collect();
        self.hosts.retain(|pid, _| wanted.contains(pid));
        let new: Vec<u32> = wanted.into_iter().filter(|p| !self.hosts.contains_key(p)).collect();
        if !new.is_empty() {
            let mut found = crate::os::jump::hosts(&new);
            self.hosts.extend(new.into_iter().map(|p| (p, found.remove(&p))));
        }
        for s in sessions {
            s.host = s.pid.and_then(|p| self.hosts.get(&p).cloned().flatten());
        }
    }

    fn stats(&self, found: &[Found]) -> Stats {
        let today = day(Utc::now());
        let in_range = |d: i64| today - d < DAYS;
        let mut out = Stats::default();
        let mut projects: HashMap<String, ProjectStat> = HashMap::new();
        let mut days: HashMap<i64, u64> = HashMap::new();
        let mut done: HashMap<i64, u32> = HashMap::new();
        let (mut work, mut week_work) = (HashMap::new(), HashMap::new());
        let mut models: HashMap<(Agent, &str), Tally> = HashMap::new();
        for Found { agent, place, path, .. } in found {
            let t = &self.files[path];
            for ((_, hour), n) in t.hours.iter().filter(|((d, _), _)| in_range(*d)) {
                out.hours[*hour as usize] += n;
            }
            let name = project_name(*place, t);
            let project = projects.entry(name.clone()).or_insert_with(|| ProjectStat { name, ..Default::default() });
            if !t.is_helper && boss_of(path, t).is_none() && t.last_at.is_some_and(|at| in_range(day(at))) {
                project.sessions += 1;
                out.sessions += 1;
                t.done.iter().filter(|(d, _)| in_range(**d)).for_each(|(d, n)| *done.entry(*d).or_default() += n);
                let on = |d: i64| (t.done.get(&d).copied().unwrap_or(0), t.worked.get(&d).copied().unwrap_or(0.0));
                for d in today - DAYS + 1..=today {
                    add_work(&mut week_work, &project.name, on(d));
                }
                add_work(&mut work, &project.name, on(today));
            }
            let usage = if *agent == Agent::Codex { &mut out.codex } else { &mut out.claude };
            for ((d, model), tally) in t.spent.iter().filter(|((d, _), _)| in_range(*d)) {
                usage.week.add(tally);
                if *d == today {
                    usage.today.add(tally);
                }
                project.spent.add(tally);
                *days.entry(*d).or_default() += tally.tokens();
                models.entry((*agent, model)).or_default().add(tally);
            }
        }
        for ((agent, model), tally) in models {
            let usage = if agent == Agent::Codex { &mut out.codex } else { &mut out.claude };
            usage.models.push((model.into(), tally));
        }
        for usage in [&mut out.claude, &mut out.codex] {
            usage.models.sort_by(|a, b| b.1.tokens().cmp(&a.1.tokens()).then(a.0.cmp(&b.0)));
        }
        out.done = done.into_iter().collect();
        for (list, work) in [(&mut out.day, work), (&mut out.week_work, week_work)] {
            *list = work.into_values().collect();
            list.sort_by(|a, b| b.secs.total_cmp(&a.secs).then(a.name.cmp(&b.name)));
        }
        out.projects = projects.into_values().filter(|p| p.spent.tokens() > 0).collect();
        out.projects.sort_by(|a, b| b.spent.tokens().cmp(&a.spent.tokens()).then(a.name.cmp(&b.name)));
        out.days = (today - DAYS + 1..=today)
            .map(|d| {
                let date = chrono::NaiveDate::default() + chrono::Duration::days(d);
                (date.format("%-m/%-d").to_string(), days.get(&d).copied().unwrap_or(0))
            })
            .collect();
        out
    }
}

fn add_work(all: &mut HashMap<String, Worked>, project: &str, (done, secs): (u32, f64)) {
    if done > 0 || secs > 0.0 {
        let w = all.entry(project.into()).or_insert_with(|| Worked { name: project.into(), ..Default::default() });
        w.done += done;
        w.secs += secs;
    }
}

fn activity(t: &Transcript, status: Status, ko: bool) -> String {
    match status {
        // The step it is at says more than that it thinks.
        Status::Working => t.calls.first().map_or_else(|| t.plan.at_work().map_or_else(|| turn::thinking(ko), String::from), |c| c.kind.doing(ko)),
        Status::YourTurn => t.calls.first().map(|c| c.kind.asking(ko)).unwrap_or_default(),
        Status::Failed => (if ko { "에러로 멈췄어요" } else { "Stopped by an error" }).into(),
        Status::Done | Status::Resting => String::new(),
    }
}

fn moment(t: &Transcript, status: Status) -> String {
    let at = |d: Option<DateTime<Utc>>| d.map_or(0, |d| d.timestamp_millis());
    match status {
        Status::YourTurn => format!("ask {}", t.calls.first().map_or("", |c| &c.id)),
        Status::Failed => format!("failed {}", at(t.last_at)),
        Status::Done => format!("done {}", at(t.turn_began)),
        Status::Working | Status::Resting => String::new(),
    }
}

/// A session is as busy as its helpers, and their questions are its questions.
fn take_in(s: &mut Session, list: Vec<Session>, ko: bool) {
    if let Some(asks) = list.iter().find(|h| h.status == Status::YourTurn).filter(|_| s.status != Status::YourTurn) {
        s.status = asks.status;
        s.activity = asks.activity.clone();
        s.ask_detail = asks.ask_detail.clone();
        s.waiting_since = asks.waiting_since;
        s.pid = s.pid.or(asks.pid);
        s.moment = asks.moment.clone();
        s.finished = None;
    } else if matches!(s.status, Status::Done | Status::Resting) {
        s.status = Status::Working;
        s.activity = turn::Kind::Helper.doing(ko);
        s.moment.clear();
        s.finished = None;
    }
    s.helpers = list;
}

/// The figure of a project: the chosen one, or the one that belongs to its name.
pub fn figure_of(chosen: &HashMap<String, u32>, project: &str) -> u32 {
    chosen.get(project).copied().unwrap_or_else(|| crew::number(project))
}

pub fn fmt_tokens(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_949 => format!("{:.1}k", n as f64 / 1e3),
        999_950..=999_949_999 => format!("{:.1}M", n as f64 / 1e6),
        _ => format!("{:.1}B", n as f64 / 1e9),
    }
}

/// "12초", "3분", "2시간" / "12s", "3m", "2h"
pub fn span(secs: f64, ko: bool) -> String {
    let s = secs as u64;
    let (n, k, e) = match s {
        0..=59 => (s, "초", "s"),
        60..=3599 => (s / 60, "분", "m"),
        3600..=86399 => (s / 3600, "시간", "h"),
        _ => (s / 86400, "일", "d"),
    };
    format!("{n}{}", if ko { k } else { e })
}

pub fn fmt_ago(t: SystemTime, ko: bool) -> String {
    format!("{}{}", span(quiet_for(t), ko), if ko { " 전" } else { " ago" })
}

/// "12분째 조용해요"
pub fn fmt_still(since: SystemTime, ko: bool) -> String {
    let long = span(quiet_for(since), ko);
    if ko { format!("{long}째 조용해요") } else { format!("Silent for {long}") }
}

/// How long something has lasted: "2분째", "2m".
pub fn fmt_waited(since: DateTime<Utc>, ko: bool) -> String {
    format!("{}{}", span(seconds_since(since), ko), if ko { "째" } else { "" })
}

/// What the samples have used.
#[cfg(debug_assertions)]
pub fn demo_usage() -> (Usage, Usage) {
    let of = |fresh, again, output, usd| Tally { fresh, again, output, usd, ..Default::default() };
    let models = vec![("claude-opus-5-6".into(), of(4_300_000, 30_800_000, 900_000, 52.1)), ("claude-sonnet-5-6".into(), of(1_600_000, 10_300_000, 300_000, 9.3))];
    let claude = Usage { today: of(400_000, 2_600_000, 100_000, 4.82), week: of(5_900_000, 41_100_000, 1_200_000, 61.4), models };
    let week = of(2_100_000, 13_100_000, 400_000, 14.2);
    (claude, Usage { today: of(180_000, 980_000, 40_000, 1.1), week, models: vec![("gpt-6.3-astra".into(), week)] })
}

/// Sample sessions for design work: run a debug build with DOTCREW_DEMO=1.
#[cfg(any(test, debug_assertions))]
pub fn demo_sessions(ko: bool) -> Vec<Session> {
    use turn::Kind;
    let title = |seed: u16| match seed {
        3 => ("결제 테이블 마이그레이션", "Migrate the payments table"),
        4 => ("로그인 화면을 새 디자인으로 바꾸고 다크 모드에서도 잘 보이는지 확인하기", "Move the login screen to the new design and check that it also looks right in dark mode"),
        6 => ("설치 문서 정리", "Tidy up the install guide"),
        7 => ("환불 API 테스트 추가", "Add tests for the refund API"),
        9 => ("출시 소식 글 초안", "Draft the launch post"),
        _ => ("", ""),
    };
    // Where the samples were started, for a picture.
    let from = std::env::var("DOTCREW_FROM").unwrap_or_else(|_| "cli".into());
    let make = |name: &str, status, activity: String, ago: u64, tokens: u64, usd: f64, text: &str, detail: &str, seed: u16| {
        let codex = name == "runcat-snowfall";
        let agent = if codex { Agent::Codex } else { Agent::Claude };
        Session {
            key: format!("demo-{name}-{seed}"),
            agent,
            origin: origin(agent, &from, Place::Usual, ko),
            started_from: from.clone(),
            project_path: String::new(),
            project_name: name.to_string(),
            title: (if ko { title(seed).0 } else { title(seed).1 }).into(),
            open: true,
            status,
            activity,
            model: if codex { "gpt-6.2-sol" } else { "claude-opus-5-6" }.to_string(),
            modified: SystemTime::now() - Duration::from_secs(ago),
            spent: Tally { again: tokens, usd, ..Default::default() },
            helpers_spent: Tally::default(),
            last_text: text.to_string(),
            changed: Changes::default(),
            ask_detail: detail.to_string(),
            ask: None,
            waiting_since: Some(Utc::now() - chrono::Duration::seconds(ago as i64)),
            pid: None,
            host: None,
            moment: String::new(),
            turn_secs: 0.0,
            stopped: false,
            finished: None,
            unseen: false,
            full: None,
            still_since: None,
            pulse: std::array::from_fn(|i| if seed == 0 { 0 } else { ((i as u16 * 7 + seed * 5) % 11).saturating_sub(4) }),
            helpers: vec![],
        }
    };
    let mut app = make("mobile-app", Status::Working, Kind::Change.doing(ko), 3, 6_400_000, 9.73, "", "", 4);
    app.helpers = vec![make("helper", Status::Working, Kind::Look.doing(ko), 6, 0, 0.0, "", "", 2)];
    let failed = if ko { "에러로 멈췄어요" } else { "Stopped by an error" };
    let mut blog = make("blog", Status::Done, String::new(), 95, 2_500_000, 1.38, if ko { "**글 초안**을 `draft.md`에 다 썼어요. 제목 후보 세 개 중 하나를 골라 주세요." } else { "The **draft** is in `draft.md`. Please pick one of the three titles." }, "", 9);
    (blog.finished, blog.unseen, blog.turn_secs) = (Some(Utc::now().timestamp_millis()), true, 240.0);
    blog.changed = Changes::demo(&[("draft.md", 86, 0), ("images/cover.svg", 34, 0), ("index.md", 3, 12)]);
    vec![
        make("payment-server", Status::YourTurn, Kind::Command.asking(ko), 130, 18_400_000, 28.46, "", "npm run migrate -- --env staging", 3),
        make("docs", Status::Failed, failed.into(), 40, 900_000, 0.41, "API Error: 529 overloaded", "", 6),
        app,
        make("payment-server", Status::Working, Kind::Command.doing(ko), 11, 3_100_000, 4.82, "", "", 7),
        blog,
        make("runcat-snowfall", Status::Resting, String::new(), 900, 2_800_000, 4.29, "", "", 0),
    ]
}

/// Three of them for scripts/make-demo.sh: "1" at work, "2" with a question, "3" after it was allowed.
#[cfg(debug_assertions)]
pub fn demo_story(moment: &str, ko: bool) -> Vec<Session> {
    let all = demo_sessions(ko);
    let mut out: Vec<Session> = [0, 2, 4].map(|i| all[i].clone()).into();
    if moment == "2" {
        crate::ask::demo_all(&mut out[..1], None, ko);
        out[0].waiting_since = Some(Utc::now());
    } else {
        out[0].status = Status::Working;
        out[0].activity = if moment == "1" { turn::Kind::Change } else { turn::Kind::Command }.doing(ko);
        out[0].ask_detail.clear();
    }
    out
}

/// With DOTCREW_DEMO=still one of them has been silent for long, and the conversation of another one is nearly full.
#[cfg(any(test, debug_assertions))]
pub fn demo_still(sessions: &mut [Session]) {
    sessions[2].full = Some(Fill { percent: 88, sums_up: true });
    (sessions[3].still_since, sessions[3].ask_detail) = (Some(SystemTime::now() - Duration::from_secs(760)), "npm run test:e2e -- --headed".into());
    sessions[3].modified = SystemTime::now() - Duration::from_secs(760);
    sessions[3].full = Some(Fill { percent: 41, sums_up: true });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_has_run_if_the_agent_started_something_since() {
        let at = |s: i64| DateTime::from_timestamp(s, 0).unwrap();
        let key = |f: &str| (Agent::Claude, folder_key("", f));
        let p = Processes {
            count: HashMap::from([(key("/a"), 1), (key("/b"), 1)]),
            pids: HashMap::new(),
            children: HashMap::from([(key("/a"), vec![100, 200])]),
        };
        assert_eq!(p.run(Agent::Claude, "", "/a", at(202)), Run::Started);
        assert_eq!(p.run(Agent::Claude, "", "/a", at(204)), Run::NotStarted);
        assert_eq!(p.run(Agent::Claude, "", "/b", at(1)), Run::NotStarted);
        assert_eq!(p.run(Agent::Codex, "", "/a", at(1)), Run::Unknown);
        assert_eq!(p.run(Agent::Claude, "", "/c", at(1)), Run::Unknown);
    }

    #[test]
    fn a_session_finds_its_process() {
        let home = std::env::temp_dir().join(format!("dotcrew-pids-{}", std::process::id()));
        std::fs::create_dir_all(home.join(".claude/sessions")).unwrap();
        for (pid, id) in [(11, "one"), (12, "two"), (21, "other")] {
            std::fs::write(home.join(format!(".claude/sessions/{pid}.json")), format!("{{\"sessionId\":\"{id}\"}}")).unwrap();
        }
        let key = |agent, f: &str| (agent, folder_key("", f));
        let pids = [(key(Agent::Claude, "/a"), vec![11, 12]), (key(Agent::Claude, "/b"), vec![21]), (key(Agent::Claude, "/c"), vec![31]), (key(Agent::Codex, "/a"), vec![41, 42])];
        let p = Processes { pids: HashMap::from(pids), ..Default::default() };
        let of = |agent, folder: &str, id: &str| p.pid(agent, folder, id, &home);
        assert_eq!((of(Agent::Claude, "/a", "two"), of(Agent::Claude, "/a", "three")), (Some(12), None));
        assert_eq!((of(Agent::Claude, "/b", "one"), of(Agent::Claude, "/c", "one")), (None, Some(31)), "without a list the only one is it");
        assert_eq!(of(Agent::Codex, "/a", "x"), None, "never a guess");
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn agents_are_known_by_name() {
        let of = |names: &[&str]| named_agent(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!(of(&["claude"]), Some(Agent::Claude));
        assert_eq!(of(&["node", "node", "/usr/local/bin/codex"]), Some(Agent::Codex));
        assert_eq!(of(&["node", "node", "/u/claude/server.js"]), None);
        // On Windows the Claude app is told apart by its folder.
        #[cfg(not(windows))]
        assert_eq!(of(&["Claude Helper", "/Applications/Claude.app/Contents/MacOS/Claude"]), None);
        #[cfg(windows)]
        {
            assert_eq!(of(&["claude.exe", r"C:\Users\me\.local\bin\claude.exe"]), Some(Agent::Claude));
            let npm = r"C:\Users\me\AppData\Roaming\npm\node_modules\";
            assert_eq!(of(&["node.exe", "node", &format!(r"{npm}@anthropic-ai\claude-code\cli.js")]), Some(Agent::Claude));
            assert_eq!(of(&["node.exe", "node", &format!(r"{npm}@openai\codex\bin\codex.js")]), Some(Agent::Codex));
            assert_eq!(of(&["node.exe", "node", r"C:\work\claude\server.js"]), None);
            assert_eq!(folder_key("", r"C:\Users\Me\App\"), folder_key("", "c:/users/me/app"));
        }
    }

    #[test]
    fn codex_titles_come_from_its_list() {
        let id = "01a2a133-43fa-7332-aa9f-b33219ee22ea";
        let list = format!("{{\"id\":\"{id}\",\"thread_name\":\"Old\"}}\nhalf a li\n{{\"id\":\"{id}\",\"thread_name\":\"러너 게임\"}}\n");
        let titles = CodexTitles { by_id: CodexTitles::parse(&list), ..Default::default() };
        assert_eq!(titles.of(Path::new(&format!("/s/rollout-2026-12-23T13-40-00-{id}.jsonl"))), "러너 게임");
        assert_eq!(titles.of(Path::new("/s/짧은 이름.jsonl")), "");
    }

    /// One answer of 1000 tokens that ends the turn.
    fn answer(id: &str, folder: &str) -> String {
        let now = Utc::now().to_rfc3339();
        format!(
            "{{\"type\":\"assistant\",\"timestamp\":\"{now}\",\"cwd\":\"{folder}\",\"message\":{{\"id\":\"{id}\",\"model\":\"claude-opus-5-6\",\"stop_reason\":\"end_turn\",\"content\":[],\"usage\":{{\"output_tokens\":1000}}}}}}\n"
        )
    }

    #[test]
    fn a_session_pays_for_its_helpers() {
        let home = std::env::temp_dir().join(format!("dotcrew-pay-{}", std::process::id()));
        let project = home.join(".claude/projects/-u-App");
        let below = project.join("one/subagents/workflows/w1");
        std::fs::create_dir_all(&below).unwrap();
        std::fs::write(project.join("one.jsonl"), answer("a", "/u/App").replacen('{', "{\"entrypoint\":\"claude-desktop\",", 1)).unwrap();
        std::fs::write(project.join("two.jsonl"), answer("b", "/u/App")).unwrap();
        std::fs::write(project.join("one/subagents/agent-1.jsonl"), answer("c", "/u/App")).unwrap();
        std::fs::write(below.join("agent-2.jsonl"), answer("d", "/u/App")).unwrap();
        let snap = Monitor::new().scan_in(&home, &HashMap::new(), true, true, true);
        std::fs::remove_dir_all(&home).unwrap();
        let of = |name: &str| snap.sessions.iter().find(|s| s.key.ends_with(name)).map(|s| (s.spent.tokens(), s.helpers_spent.tokens()));
        assert_eq!((of("one.jsonl"), of("two.jsonl"), snap.sessions.len()), (Some((3000, 2000)), Some((1000, 0)), 2));
        assert_eq!((snap.stats.week().tokens(), snap.stats.sessions), (4000, 2), "nothing counts twice");
        // The chat tells where to connect a session.
        assert!(snap.sessions.iter().all(|s| (s.started_from.as_str(), s.origin.as_str()) == if s.key.ends_with("one.jsonl") { ("claude-desktop", "Claude 앱") } else { ("", "Claude Code") }));
    }

    #[test]
    fn a_linux_in_windows_has_sessions_too() {
        let home = std::env::temp_dir().join(format!("dotcrew-linux-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let path = home.join("one.jsonl");
        let look = |text: &str, awake: bool| {
            std::fs::write(&path, text).unwrap();
            let file = wsl::File { path: path.clone(), at: Some(SystemTime::now()), size: text.len() as u64 };
            let claude = wsl::Process { pid: 7, parent: 1, name: "claude".into(), folder: "/home/me/App".into(), ..Default::default() };
            let look = wsl::Look { home: "/home/me".into(), files: vec![file], processes: vec![claude] };
            HashMap::from([("Ubuntu".to_string(), wsl::Known { look, awake })])
        };
        let mut mon = Monitor::new();
        let one = answer("a", "/home/me/App");
        let snap = mon.scan_in(&home, &look(&one, true), true, true, true);
        let [s] = &snap.sessions[..] else { panic!("{:?}", snap.sessions) };
        assert_eq!((s.origin.as_str(), s.project_name.as_str(), s.open, s.pid), ("Claude Code · Ubuntu", "App", true, None));
        assert_eq!(s.project_path, r"\\wsl.localhost\Ubuntu\home\me\App");
        // It sleeps: nothing in it is opened, but what it has used still counts.
        let snap = mon.scan_in(&home, &look(&(one.clone() + &answer("b", "/home/me/App")), false), true, true, true);
        assert_eq!((snap.stats.week().tokens(), snap.sessions[0].open), (1000, false));
        let snap = mon.scan_in(&home, &look(&(one + &answer("b", "/home/me/App")), true), true, true, true);
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(snap.stats.week().tokens(), 2000);
    }

    fn note_of(id: &str) -> String {
        format!("{{\"sessionId\":\"{id}\",\"pidDomain\":\"{}\"}}", if cfg!(windows) { "win32" } else { "darwin" })
    }

    /// Claude Code says that it is at work, but nothing has come from it for longer than any thought takes.
    #[test]
    fn a_silent_agent_is_not_at_rest() {
        let home = std::env::temp_dir().join(format!("dotcrew-silent-{}", std::process::id()));
        let (project, notes) = (home.join(".claude/projects/-u-App"), home.join(".claude/sessions"));
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&notes).unwrap();
        let log = project.join("one.jsonl");
        let ago = |minutes: u64| SystemTime::now() - Duration::from_secs(minutes * 60);
        let at = DateTime::<Utc>::from(ago(12)).to_rfc3339();
        std::fs::write(&log, format!("{{\"type\":\"user\",\"timestamp\":\"{at}\",\"cwd\":\"/u/App\",\"message\":{{\"content\":\"go\"}}}}\n")).unwrap();
        // This one hides its folder, so the note alone tells where it is.
        let pid = if cfg!(windows) { 4 } else { 1 };
        let say = |status: &str| {
            let more = format!(",\"startedAt\":{},\"cwd\":\"/u/App\",\"status\":\"{status}\"}}", Utc::now().timestamp_millis());
            std::fs::write(notes.join(format!("{pid}.json")), note_of("one").replace('}', &more)).unwrap();
        };
        let mut mon = Monitor::new();
        let mut look = |minutes: u64| {
            std::fs::File::options().write(true).open(&log).unwrap().set_modified(ago(minutes)).unwrap();
            let s = mon.scan_in(&home, &HashMap::new(), true, true, true).sessions.remove(0);
            (s.status, s.still_since.is_some())
        };
        say("busy");
        assert_eq!(look(12), (Status::Working, false), "the app has not been there long enough to know");
        assert_eq!(look(70).0, Status::Resting, "after an hour it is over");
        say("idle");
        assert_eq!(look(12).0, Status::Resting);
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// Takes six minutes: three stand-ins for Claude Code. One waits for nothing, one runs a long test, and one a build
    /// of many short programs. All of them have said nothing for ten minutes.
    #[cfg(unix)]
    #[test]
    #[ignore]
    fn a_real_silence_is_found() {
        use std::os::unix::process::CommandExt;
        let home = std::env::temp_dir().join(format!("dotcrew-real-{}", std::process::id()));
        let (project, notes) = (home.join(".claude/projects/-u-App"), home.join(".claude/sessions"));
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&notes).unwrap();
        let start = |id: &str, script: &str| {
            let child = std::process::Command::new("/bin/bash").args(["-c", &format!("exec -a claude /bin/bash -c '{script}'")]).current_dir(&home).process_group(0).spawn().unwrap();
            let folder = home.canonicalize().unwrap();
            let call = format!("{{\"type\":\"assistant\",\"timestamp\":\"{}\",\"cwd\":\"{}\",\"message\":{{\"id\":\"{id}\",\"model\":\"claude-opus-5-6\",\"stop_reason\":\"tool_use\",\"content\":[{{\"type\":\"tool_use\",\"id\":\"t\",\"name\":\"Bash\",\"input\":{{\"command\":\"npm test\"}}}}]}}}}\n", Utc::now().to_rfc3339(), folder.display());
            let log = project.join(format!("{id}.jsonl"));
            std::fs::write(&log, call).unwrap();
            std::fs::File::options().write(true).open(&log).unwrap().set_modified(SystemTime::now() - AFTER).unwrap();
            let more = format!(",\"startedAt\":{},\"status\":\"busy\"}}", Utc::now().timestamp_millis() + 2000);
            std::fs::write(notes.join(format!("{}.json", child.id())), note_of(id).replace('}', &more)).unwrap();
            child
        };
        let mut all = [
            start("waits", "/bin/sleep 900 & wait"),
            start("tests", "/bin/bash -c \"while :; do for i in {1..40000}; do :; done; /bin/sleep 1; done\" & wait"),
            start("build", "/bin/bash -c \"while :; do /bin/bash -c :; /bin/sleep 0.3; done\" & wait"),
        ];
        std::thread::sleep(Duration::from_secs(1));
        let (mut mon, began) = (Monitor::new(), std::time::Instant::now());
        mon.still = Still::since(SystemTime::now() - AFTER);
        let mut found = Vec::new();
        while began.elapsed() < Duration::from_secs(345) {
            for s in mon.scan_in(&home, &HashMap::new(), true, true, true).sessions {
                assert_eq!(s.status, Status::Working, "{}", s.key);
                let id = id_of(Agent::Claude, Path::new(&s.key));
                if s.still_since.is_some() && !found.iter().any(|(i, _)| *i == id) {
                    found.push((id, began.elapsed().as_secs()));
                    println!("{found:?}");
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        for c in &mut all {
            // With everything that it has started.
            let _ = std::process::Command::new("/bin/kill").args(["-9", "--", &format!("-{}", c.id())]).status();
            let _ = c.wait();
        }
        std::fs::remove_dir_all(&home).unwrap();
        assert!(matches!(&found[..], [(id, 298..=310)] if id == "waits"), "{found:?}");
    }

    #[cfg(unix)]
    #[test]
    fn what_the_programs_of_an_agent_use_is_seen() {
        // The one that works is started by another one.
        let mut quiet = std::process::Command::new("/bin/sh").args(["-c", "/bin/sleep 20 & wait"]).spawn().unwrap();
        let mut busy = std::process::Command::new("/bin/sh").args(["-c", "/bin/sh -c 'while :; do :; done' & read x; kill $!"]).stdin(std::process::Stdio::piped()).spawn().unwrap();
        let mut mon = Monitor::new();
        let mut used = |pid| {
            mon.look_at_processes();
            mon.used_below(pid).values().sum::<u64>()
        };
        std::thread::sleep(Duration::from_millis(300));
        let before = used(busy.id());
        std::thread::sleep(Duration::from_millis(900));
        let after = used(busy.id());
        let idle = used(quiet.id());
        drop(busy.stdin.take());
        let _ = busy.wait();
        let _ = quiet.kill();
        let _ = quiet.wait();
        assert!(after >= before + 100, "{before} {after}");
        assert!(idle < 100, "{idle}");
    }

    #[test]
    fn claude_code_says_itself_when_it_asks() {
        let home = std::env::temp_dir().join(format!("dotcrew-asking-{}", std::process::id()));
        let notes = home.join(".claude/sessions");
        std::fs::create_dir_all(&notes).unwrap();
        let at = Utc::now().timestamp_millis();
        let say = |status: &str| {
            let more = format!(",\"statusUpdatedAt\":{at},\"status\":{status}}}");
            std::fs::write(notes.join("7.json"), note_of("one").replace('}', &more)).unwrap();
        };
        let mut owners = Owners::default();
        let mut asks = |runs: bool| {
            owners.refresh(&home, |_| runs);
            owners.asking("one", |_| runs)
        };
        for what in QUESTIONS {
            say(&format!("\"waiting\",\"waitingFor\":\"{what}\""));
            assert_eq!(asks(true).map(|(pid, since)| (pid, since.timestamp_millis())), Some((7, at)));
        }
        assert_eq!(asks(false), None, "its process has gone");
        for other in ["\"busy\"", "\"idle\"", "\"waiting\"", "\"waiting\",\"waitingFor\":\"dialog open\""] {
            say(other);
            assert_eq!(asks(true), None, "{other}");
        }
        say("\"waiting\",\"waitingFor\":\"permission prompt\"");
        assert!(asks(true).is_some());
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(asks(true), None, "the note has gone");

        let call = |tool: &str, secs: i64| crate::transcript::Call { id: "1".into(), kind: Kind::of(tool), detail: String::new(), at: Utc::now() - chrono::Duration::seconds(secs), limit: None };
        let after = |ball, tool, secs| asked_after(&Transcript::at(ball, vec![call(tool, secs)], turn::Freedom::Asks), Utc::now() - chrono::Duration::seconds(5)).map(|d| d.num_seconds());
        assert_eq!(after(Ball::Agent, "Bash", 9), Some(4));
        assert_eq!(after(Ball::Agent, "Bash", 2), None, "this call came later than the question");
        assert_eq!(after(Ball::Agent, "Agent", 9), None, "it is one of the helpers that asks");
        assert_eq!(after(Ball::Person, "Bash", 9), None);
    }

    /// Looks again and again with the same eyes, as the running app does.
    #[cfg(unix)]
    #[test]
    fn a_script_can_become_the_agent() {
        let home = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("dotcrew-exec-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        std::os::unix::fs::symlink("/bin/sleep", home.join("claude")).unwrap();
        let mut script = std::process::Command::new("/bin/sh");
        let mut child = script.args(["-c", "read x; exec ./claude 30"]).current_dir(&home).stdin(std::process::Stdio::piped()).spawn().unwrap();
        let mut mon = Monitor::new();
        let key = (Agent::Claude, home.to_string_lossy().to_string());
        assert!(!mon.processes().count.contains_key(&key));
        std::io::Write::write_all(child.stdin.as_mut().unwrap(), b"\n").unwrap();
        let seen = (0..50).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            mon.processes().count.contains_key(&key)
        });
        let _ = child.kill();
        let _ = child.wait();
        std::fs::remove_dir_all(&home).unwrap();
        assert!(seen);
    }

    /// Only new processes are read, so one that has ended must not stay, and what an agent starts must show up.
    #[cfg(unix)]
    #[test]
    fn processes_come_and_go() {
        let home = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("dotcrew-come-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        // A shell with the name of the agent, that starts a program when it is told to.
        std::os::unix::fs::symlink("/bin/bash", home.join("claude")).unwrap();
        let mut mon = Monitor::new();
        mon.processes();
        let mut agent = std::process::Command::new(home.join("claude"));
        let mut agent = agent.args(["-c", "read x; /bin/sleep 30 & read x; kill %1; wait"]).current_dir(&home).stdin(std::process::Stdio::piped()).spawn().unwrap();
        let key = (Agent::Claude, home.to_string_lossy().to_string());
        let number = agent.id();
        let mut until = |what: &str, there: &dyn Fn(&Processes) -> bool| {
            let seen = (0..50).any(|_| {
                std::thread::sleep(Duration::from_millis(100));
                there(&mon.processes())
            });
            assert!(seen, "{what}");
            mon.agents().contains(&number)
        };
        assert!(until("the agent", &|p| p.count.contains_key(&key) && !p.children.contains_key(&key)));
        let mut say = agent.stdin.take().unwrap();
        std::io::Write::write_all(&mut say, b"\n").unwrap();
        assert!(until("its program", &|p| p.children.contains_key(&key)));
        std::io::Write::write_all(&mut say, b"\n").unwrap();
        let _ = agent.wait();
        assert!(!until("the end", &|p| !p.count.contains_key(&key)));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_closed_terminal_asks_nothing() {
        let home = std::env::temp_dir().join(format!("dotcrew-closed-{}", std::process::id()));
        let (project, notes) = (home.join(".claude/projects/-u-App"), home.join(".claude/sessions"));
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&notes).unwrap();
        let now = Utc::now().to_rfc3339();
        let asks = format!("{{\"type\":\"assistant\",\"timestamp\":\"{now}\",\"cwd\":\"/u/App\",\"message\":{{\"id\":\"a\",\"stop_reason\":\"tool_use\",\"content\":[{{\"type\":\"tool_use\",\"id\":\"t\",\"name\":\"AskUserQuestion\",\"input\":{{}}}}]}}}}\n");
        std::fs::write(project.join("one.jsonl"), &asks).unwrap();
        std::fs::write(project.join("two.jsonl"), &asks).unwrap();
        std::fs::write(project.join("done.jsonl"), answer("b", "/u/App")).unwrap();
        // This test is no agent, so its number stands for a process that has ended.
        for id in ["one", "done"] {
            std::fs::write(notes.join(format!("{}.json", std::process::id())), note_of(id)).unwrap();
        }
        std::fs::write(notes.join("4000000.json"), note_of("one")).unwrap();
        // Its number is used again, by a process that began later.
        std::fs::write(project.join("three.jsonl"), &asks).unwrap();
        std::fs::write(notes.join(format!("{}.json", std::process::id())), note_of("three").replace('}', ",\"startedAt\":1000}")).unwrap();
        // From inside of a container.
        std::fs::write(notes.join("12.json"), "{\"sessionId\":\"two\",\"pidDomain\":\"linux\"}").unwrap();
        let mut mon = Monitor::new();
        let names = |snap: &Snapshot| {
            let mut all: Vec<String> = snap.sessions.iter().map(|s| id_of(Agent::Claude, Path::new(&s.key))).collect();
            all.sort();
            all
        };
        assert_eq!(names(&mon.scan_in(&home, &HashMap::new(), true, true, true)), ["done", "two"], "nothing is known about the second one, and a result stays");
        // It is remembered when the note is tidied away.
        std::fs::remove_dir_all(&notes).unwrap();
        assert_eq!(names(&mon.scan_in(&home, &HashMap::new(), true, true, true)), ["done", "two"]);
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// Claude Code in a terminal of an administrator. The first process of the system hides its folder from us too.
    #[test]
    fn a_process_that_hides_its_folder_says_it_in_a_note() {
        let home = std::env::temp_dir().join(format!("dotcrew-hides-{}", std::process::id()));
        let (project, notes) = (home.join(".claude/projects/-u-App"), home.join(".claude/sessions"));
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&notes).unwrap();
        std::fs::write(project.join("one.jsonl"), answer("a", "/u/App")).unwrap();
        let pid = if cfg!(windows) { 4 } else { 1 };
        let mut mon = Monitor::new();
        mon.look_at_processes();
        assert!(mon.sys.process(sysinfo::Pid::from_u32(pid)).is_some_and(|p| p.cwd().is_none()));
        let mut open = || {
            let snap = mon.scan_in(&home, &HashMap::new(), true, true, true);
            (snap.sessions.iter().filter(|s| s.open).count(), mon.agents().contains(&pid))
        };
        assert_eq!(open(), (0, false));
        let note = |more: &str| std::fs::write(notes.join(format!("{pid}.json")), note_of("one").replace('}', &format!(",\"startedAt\":{}{more}}}", Utc::now().timestamp_millis()))).unwrap();
        note("");
        assert_eq!(open(), (0, false), "the note does not name a folder");
        note(",\"cwd\":\"/u/App\"");
        assert_eq!(open(), (1, true));
        std::fs::remove_file(notes.join(format!("{pid}.json"))).unwrap();
        assert_eq!(open(), (0, false), "it has ended");
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// scripts/windows/admin.ps1 starts "claude.exe" as an administrator, and this without the rights of one.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn an_agent_of_an_administrator_is_seen() {
        let folder = std::env::var("DOTCREW_ADMIN").unwrap();
        let home = std::env::temp_dir().join(format!("dotcrew-admin-{}", std::process::id()));
        let (project, notes) = (home.join(".claude/projects/-u-App"), home.join(".claude/sessions"));
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&notes).unwrap();
        std::fs::write(project.join("one.jsonl"), answer("a", &folder.replace('\\', "\\\\"))).unwrap();
        let mut mon = Monitor::new();
        mon.look_at_processes();
        let agent = mon.sys.processes().values().find(|p| agent_of(p) == Some(Agent::Claude)).expect("the agent");
        let pid = agent.pid().as_u32();
        println!("agent {pid} folder {:?} command {:?} started {}", agent.cwd(), agent.cmd(), agent.start_time());
        assert!(agent.cwd().is_none(), "it hides nothing, so this proves nothing");
        let mut open = || mon.scan_in(&home, &HashMap::new(), true, true, true).sessions.iter().any(|s| s.open);
        assert!(!open(), "without a note nobody can know");
        let cwd = serde_json::to_string(&folder).unwrap();
        std::fs::write(notes.join(format!("{pid}.json")), note_of("one").replace('}', &format!(",\"startedAt\":{},\"cwd\":{cwd}}}", Utc::now().timestamp_millis()))).unwrap();
        assert!(open());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_session_goes_with_its_newest_process() {
        let home = std::env::temp_dir().join(format!("dotcrew-owners-{}", std::process::id()));
        let notes = home.join(".claude/sessions");
        std::fs::create_dir_all(&notes).unwrap();
        for pid in [7, 8] {
            std::fs::write(notes.join(format!("{pid}.json")), note_of("one")).unwrap();
        }
        std::fs::write(notes.join("7.abc.key"), "x").unwrap();
        let mut owners = Owners::default();
        owners.refresh(&home, |o| o.pid == 8);
        std::fs::remove_dir_all(&home).unwrap();
        assert!(!owners.has_ended("one", |o| o.pid == 8) && !owners.has_ended("two", |_| false));
        assert!(owners.has_ended("one", |_| false));

        assert!(owners.is_left("two", &[8]), "the only agent there works on something else");
        assert!(!owners.is_left("two", &[8, 9]), "the second one says nothing");
        assert!(!owners.is_left("one", &[8]) && !owners.is_left("two", &[]));
    }

    #[test]
    fn cowork_tasks_are_sessions() {
        let (home, short, _) = cowork::tests::sample_home("scan");
        std::fs::write(&short, answer("a", "/sessions/kind-old-fox")).unwrap();
        let snap = Monitor::new().scan_in(&home, &HashMap::new(), true, true, true);
        std::fs::remove_dir_all(&home).unwrap();
        let [s] = &snap.sessions[..] else { panic!("{:?}", snap.sessions) };
        assert_eq!((s.project_name.as_str(), s.title.as_str(), s.origin.as_str()), ("Cowork", "짧은 이름", "Claude 앱"));
        assert_eq!((s.status, s.project_path.as_str()), (Status::Done, CLAUDE_APP));
        assert_eq!(snap.stats.projects[0].name, "Cowork");
    }

    #[test]
    fn helpers_speak_through_their_session() {
        let demo = demo_sessions(true);
        let (asks, works) = (demo[0].clone(), demo[3].clone());
        let mut s = demo[4].clone();
        take_in(&mut s, vec![works.clone()], true);
        assert_eq!((s.status, s.activity.as_str()), (Status::Working, "도우미와 나눠서 하는 중"));
        take_in(&mut s, vec![works, asks], true);
        assert_eq!((s.status, s.ask_detail.as_str(), s.helpers.len()), (Status::YourTurn, "npm run migrate -- --env staging", 2));
    }

    #[test]
    fn numbers_are_short() {
        assert_eq!([999, 1_000, 999_949, 999_950, 5_500_000_000].map(fmt_tokens), ["999", "1.0k", "999.9k", "1.0M", "5.5B"]);
        assert_eq!((span(59.9, true), span(3600.0, true), span(200_000.0, false)), ("59초".into(), "1시간".into(), "2d".into()));
    }
}
