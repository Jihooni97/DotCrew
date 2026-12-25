//! Finds sessions from before, by title, project or first question, and goes on with them in a terminal.
//!
//! The list is made when the person asks for it. It reads only the start and the end of each transcript.

use crate::monitor::{id_of, last_part, transcripts, Agent, CodexTitles};
use crate::transcript::{storage_name, title_text};
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// The first entries name the folder and the question, the last ones the title.
const START: u64 = 64 * 1024;
const END: u64 = 128 * 1024;
/// Newest first, so only what is very old is left out.
const AT_MOST: usize = 600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Past {
    /// The same as `Session::key`.
    pub key: String,
    pub agent: Agent,
    pub id: String,
    /// The title, or else the first question.
    pub title: String,
    pub project: String,
    /// Where the agent finds the session again.
    pub folder: String,
    pub at: SystemTime,
    /// Everything that is searched, in small letters.
    words: String,
}

impl Past {
    /// Goes on with it. Every part is safe to put in a command as it is.
    pub fn command(&self) -> String {
        match self.agent {
            Agent::Claude => format!("claude --resume {}", self.id),
            Agent::Codex => format!("codex resume {}", self.id),
        }
    }

    pub fn is_there(&self) -> bool {
        Path::new(&self.folder).is_dir()
    }

    /// Every word has to be somewhere.
    pub fn fits(&self, wanted: &str) -> bool {
        wanted.to_lowercase().split_whitespace().all(|w| self.words.contains(w))
    }
}

/// All of them, newest first.
pub fn list(home: &Path, codex: bool) -> Vec<Past> {
    let mut files = Vec::new();
    let mut add = |agent, dir: PathBuf| {
        let mut found = Vec::new();
        transcripts(&dir, SystemTime::UNIX_EPOCH, &mut found);
        // What stands deeper was written by helpers of Claude Code.
        found.retain(|(path, _)| agent == Agent::Codex || path.parent().and_then(Path::parent) == Some(&dir));
        files.extend(found.into_iter().map(|(path, at)| (agent, path, at)));
    };
    add(Agent::Claude, home.join(".claude/projects"));
    let mut titles = CodexTitles::default();
    if codex {
        add(Agent::Codex, home.join(".codex/sessions"));
        titles.refresh(&home.join(".codex/session_index.jsonl"));
    }
    files.sort_by_key(|f| std::cmp::Reverse(f.2));
    files.truncate(AT_MOST);
    files.into_iter().filter_map(|(agent, path, at)| read(agent, &path, at, titles.of(&path))).collect()
}

/// The entries at the start and at the end, without those that are cut.
fn entries(path: &Path) -> std::io::Result<(Vec<Value>, Vec<Value>)> {
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let parse = |bytes: &[u8]| bytes.split(|b| *b == b'\n').filter_map(|l| serde_json::from_slice(l).ok()).collect();
    let mut start = Vec::new();
    (&mut file).take(START).read_to_end(&mut start)?;
    let mut end = Vec::new();
    if len > START {
        file.seek(SeekFrom::Start(START.max(len.saturating_sub(END))))?;
        file.take(END).read_to_end(&mut end)?;
    }
    Ok((parse(&start), parse(&end)))
}

fn text<'a>(v: &'a Value, at: &str) -> Option<&'a str> {
    v.pointer(at)?.as_str().filter(|s| !s.is_empty())
}

/// What the person has written, but no command, and nothing that a program has put there.
fn question(v: &Value) -> Option<String> {
    let words = if text(v, "/type") == Some("user") {
        if v.get("isMeta") == Some(&Value::Bool(true)) || v.get("isCompactSummary") == Some(&Value::Bool(true)) {
            return None;
        }
        let content = v.pointer("/message/content")?;
        content.as_str().or_else(|| content.as_array()?.iter().find_map(|p| text(p, "/text")))?
    } else if text(v, "/type") == Some("event_msg") && text(v, "/payload/type") == Some("user_message") {
        text(v, "/payload/message")?
    } else {
        return None;
    };
    let words = words.trim_start();
    (!words.is_empty() && !words.starts_with(['<', '[']) && !words.starts_with("Caveat:")).then(|| title_text(words))
}

fn read(agent: Agent, path: &Path, at: SystemTime, mut title: String) -> Option<Past> {
    let id = id_of(agent, path);
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || id.starts_with('-') {
        return None;
    }
    let (start, end) = entries(path).ok()?;
    let all = || start.iter().chain(&end);
    // A script asked once, or it is a helper: nobody wants to go on with that.
    if all().any(|v| text(v, "/entrypoint").is_some_and(|e| e.starts_with("sdk")) || v.pointer("/payload/source/subagent").is_some() || text(v, "/payload/source") == Some("exec")) {
        return None;
    }
    let folders: Vec<&str> = all().filter_map(|v| text(v, "/cwd").or_else(|| text(v, "/payload/cwd"))).collect();
    let mut folder = folders.first()?.to_string();
    if agent == Agent::Claude {
        // Claude Code looks for a session only among those of the folder it is started in.
        let stored = path.parent()?.file_name()?.to_string_lossy().to_string();
        let same = |d: &&Path| storage_name(d) == stored || cfg!(windows) && storage_name(d).eq_ignore_ascii_case(&stored);
        if let Some(root) = folders.iter().find_map(|f| Path::new(f).ancestors().find(same)) {
            folder = root.to_string_lossy().into();
        }
        let last = |kind: &str, at: &str| all().filter(|v| text(v, "/type") == Some(kind)).filter_map(|v| text(v, at)).last().map(title_text);
        title = last("custom-title", "/customTitle").or_else(|| last("ai-title", "/aiTitle")).unwrap_or_default();
    }
    let first = start.iter().find_map(question).unwrap_or_default();
    if title.is_empty() {
        title.clone_from(&first);
    }
    if title.is_empty() {
        return None;
    }
    let project = last_part(&folder);
    let words = [&title, &first, &project, &folder].map(|s| s.to_lowercase()).join("\n");
    Some(Past { key: path.to_string_lossy().into(), agent, id, title, project, folder, at, words })
}

/// What the search page of the window shows.
#[derive(Default)]
pub struct Finding {
    pub words: String,
    /// `None` while it is being read.
    pub all: Arc<Mutex<Option<Vec<Past>>>>,
    /// The person was just told that a terminal opens, or why not.
    pub said: Option<(String, String)>,
}

impl Finding {
    /// Reads in the background and wakes the window when it is done.
    pub fn start(codex: bool, ctx: egui::Context) -> Finding {
        let finding = Finding::default();
        let to = finding.all.clone();
        std::thread::spawn(move || {
            let all = list(&dirs::home_dir().unwrap_or_default(), codex);
            *to.lock().unwrap() = Some(all);
            ctx.request_repaint();
        });
        finding
    }

    pub fn found(&self) -> Option<Vec<Past>> {
        self.all.lock().unwrap().as_ref().map(|all| all.iter().filter(|p| p.fits(&self.words)).cloned().collect())
    }
}

/// Sample sessions for design work.
#[cfg(debug_assertions)]
pub fn demo(ko: bool) -> Finding {
    let make = |project: &str, title: &str, hours: u64, agent| Past {
        key: format!("demo-{title}"),
        agent,
        id: "787513ee-958d-4d58-a808-636a5a75e09b".into(),
        title: title.into(),
        project: project.into(),
        folder: "/".into(),
        at: SystemTime::now() - std::time::Duration::from_secs(hours * 3600),
        words: format!("{title}\n{project}").to_lowercase(),
    };
    let t = |k: &'static str, e: &'static str| if ko { k } else { e };
    let all = vec![
        make("payment-server", t("환불 API 테스트 추가", "Add tests for the refund API"), 3, Agent::Claude),
        make("blog", t("출시 소식 글 초안", "Draft the launch post"), 20, Agent::Claude),
        make("payment-server", t("영수증 메일이 두 번 가는 문제 고치기", "Fix receipts that are mailed twice"), 50, Agent::Codex),
        make("mobile-app", t("앱 아이콘을 새 크기로 뽑기", "Export the app icon in the new sizes"), 90, Agent::Claude),
        make("docs", t("설치 문서 정리", "Tidy up the install guide"), 200, Agent::Codex),
    ];
    Finding { words: std::env::var("DOTCREW_FIND").unwrap_or_default().trim_matches('1').into(), all: Arc::new(Mutex::new(Some(all))), said: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "787513ee-958d-4d58-a808-636a5a75e09b";

    fn home(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("dotcrew-past-{name}-{}", std::process::id()));
        std::fs::create_dir_all(home.join(".claude/projects/-u-App")).unwrap();
        home
    }

    fn user(words: &str, more: &str) -> String {
        format!("{{\"type\":\"user\",\"cwd\":\"/u/App/src\",{more}\"message\":{{\"content\":\"{words}\"}}}}\n")
    }

    #[test]
    fn a_session_is_found_by_what_it_is_about() {
        let home = home("claude");
        let dir = home.join(".claude/projects/-u-App");
        let title = |t: &str| format!("{{\"type\":\"ai-title\",\"aiTitle\":\"{t}\"}}\n");
        let long = user("x", "").repeat(4000);
        std::fs::write(dir.join(format!("{ID}.jsonl")), [&user("<command-name>/clear", ""), &user("Note", "\"isMeta\":true,"), &user("환불 고쳐줘", ""), &title("Old"), &long, &title("Refund API")].map(String::as_str).concat()).unwrap();
        std::fs::write(dir.join("script.jsonl"), user("hello", "\"entrypoint\":\"sdk-cli\",")).unwrap();
        std::fs::write(dir.join("empty.jsonl"), title("")).unwrap();
        std::fs::write(dir.join("a;b.jsonl"), user("hello", "")).unwrap();
        std::fs::create_dir_all(dir.join(format!("{ID}/subagents"))).unwrap();
        std::fs::write(dir.join(format!("{ID}/subagents/agent-1.jsonl")), user("help", "")).unwrap();
        let all = list(&home, true);
        std::fs::remove_dir_all(&home).unwrap();
        let [one] = &all[..] else { panic!("{all:?}") };
        assert_eq!((one.title.as_str(), one.project.as_str(), one.folder.as_str()), ("Refund API", "App", "/u/App"));
        assert_eq!(one.command(), format!("claude --resume {ID}"));
        assert!(one.fits("") && one.fits("api refund") && one.fits("환불") && one.fits("app") && !one.fits("refund other"));
        assert!(!one.is_there());
    }

    #[test]
    fn codex_has_its_own_words() {
        let home = home("codex");
        let dir = home.join(".codex/sessions/2026/12/01");
        std::fs::create_dir_all(&dir).unwrap();
        let file = |id: &str| dir.join(format!("rollout-2026-12-01T10-00-00-{id}.jsonl"));
        let meta = |source: &str| format!("{{\"type\":\"session_meta\",\"payload\":{{\"cwd\":\"/u/web\",\"source\":{source}}}}}\n");
        let ask = "{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"Tidy up\"}}\n";
        std::fs::write(file(ID), meta("\"cli\"") + ask).unwrap();
        std::fs::write(file(&ID.replace('7', "8")), meta("{\"subagent\":\"review\"}") + ask).unwrap();
        let (all, without) = (list(&home, true), list(&home, false));
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(all.iter().map(|p| (p.title.as_str(), p.command())).collect::<Vec<_>>(), [("Tidy up", format!("codex resume {ID}"))]);
        assert!(without.is_empty());
    }
}
