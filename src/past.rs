//! Finds sessions from before, by title, project or first question, and goes on with them in a terminal.
//!
//! The list is made when the person asks for it. It reads only the start and the end of each transcript.

use crate::monitor::{id_of, last_part, transcripts, Agent, CodexTitles, Session};
use crate::search::{Hit, Hits};
use crate::talk::{all_words, Said};
use crate::turn::Status;
use crate::transcript::{storage_name, title_text};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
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
    pub words: String,
}

impl Past {
    /// Goes on with it. Every part is safe to put in a command as it is.
    pub fn command(&self) -> String {
        match self.agent {
            Agent::Claude => format!("claude --resume {}", self.id),
            Agent::Codex => format!("codex resume {}", self.id),
        }
    }

    /// As the list would have it, for the chat. Everything else is only known of sessions that are open.
    pub fn session(&self) -> Session {
        let origin = match self.agent {
            Agent::Claude => "Claude Code",
            Agent::Codex => "Codex",
        };
        Session {
            key: self.key.clone(),
            agent: self.agent,
            origin: origin.into(),
            started_from: String::new(),
            project_path: self.folder.clone(),
            project_name: self.project.clone(),
            title: self.title.clone(),
            open: false,
            status: Status::Resting,
            activity: String::new(),
            model: String::new(),
            modified: self.at,
            spent: Default::default(),
            helpers_spent: Default::default(),
            last_text: String::new(),
            changed: Default::default(),
            ask_detail: String::new(),
            ask: None,
            waiting_since: None,
            pid: None,
            host: None,
            moment: String::new(),
            turn_secs: 0.0,
            stopped: false,
            finished: None,
            unseen: false,
            full: None,
            still_since: None,
            pulse: Default::default(),
            helpers: vec![],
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

/// A single one, by its transcript.
pub fn one(path: &Path) -> Option<Past> {
    let agent = if crate::send::is_codex(&path.to_string_lossy()) { Agent::Codex } else { Agent::Claude };
    read(agent, path, path.metadata().ok()?.modified().ok()?, String::new())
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
    } else if text(v, "/payload/type") == Some("item_completed") && text(v, "/payload/item/type") == Some("UserMessage") {
        return Some(title_text(crate::transcript::codex_words(v.pointer("/payload/item")?).trim())).filter(|t| !t.is_empty());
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
    /// Everything that was said, by session. It fills up while the person types.
    said_in: Arc<Mutex<HashMap<String, Vec<Said>>>>,
    hits: Hits,
    /// The sessions of which the person wants to see every place.
    pub wide: HashSet<String>,
    /// The person was just told that a terminal opens, or why not.
    pub said: Option<(String, String)>,
}

impl Finding {
    /// Reads in the background and wakes the window when it is done. With `words` it goes on with everything that
    /// was said, and ends when nobody searches any more.
    pub fn start(codex: bool, words: bool, ctx: egui::Context) -> Finding {
        let finding = Finding::default();
        let to = finding.all.clone();
        let said_in = Arc::downgrade(&finding.said_in);
        std::thread::spawn(move || {
            let all = list(&dirs::home_dir().unwrap_or_default(), codex);
            let files: Vec<_> = all.iter().filter(|_| words).map(|p| (p.key.clone(), p.agent == Agent::Codex)).collect();
            *to.lock().unwrap() = Some(all);
            ctx.request_repaint();
            for (key, codex) in files {
                if said_in.strong_count() == 0 {
                    return;
                }
                let said = all_words(Path::new(&key), codex);
                let Some(said_in) = said_in.upgrade() else { return };
                said_in.lock().unwrap().insert(key, said);
                ctx.request_repaint();
            }
        });
        finding
    }

    /// The sessions that fit, each with the places where something was said that fits.
    pub fn found(&mut self) -> Option<Vec<(Past, Vec<Hit>)>> {
        self.hits.want(&self.words);
        let (all, said_in) = (self.all.lock().unwrap(), self.said_in.lock().unwrap());
        let mut found = Vec::new();
        for p in all.as_ref()? {
            let hits = self.hits.of(p, said_in.get(&p.key).map(Vec::as_slice)).unwrap_or_default();
            if !hits.is_empty() || p.fits(&self.words) {
                found.push((p.clone(), hits.to_vec()));
            }
        }
        Some(found)
    }

    /// Not everything was read yet.
    pub fn reads(&self) -> bool {
        self.all.lock().unwrap().as_ref().is_none_or(|all| self.said_in.lock().unwrap().len() < all.len())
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
    let said = |key: &Past, all: &[(bool, &str)]| {
        let when = |i: i64| Some(chrono::Local::now() - chrono::Duration::hours(26 - i * 5));
        (key.key.clone(), all.iter().enumerate().map(|(i, (mine, text))| Said { id: i as u64, when: when(i as i64), mine: *mine, text: text.to_string() }).collect())
    };
    let said_in = HashMap::from([
        said(&all[0], &[
            (true, t("환불 API에 테스트를 추가해줘. 금액이 0원일 때도 확인하고.", "Add tests for the refund API. Also check what happens when the amount is 0.")),
            (false, t("0원 환불이 그대로 **통과되고 있었어요.** 막는 코드를 넣고 테스트를 4개 추가했어요.", "Refunds of 0 **went through.** I stopped that and added 4 tests, one for each way to refund.")),
            (true, t("부분 환불도 스테이징에서 돌려봐.", "Run partial refunds on staging as well.")),
            (false, t("스테이징에서 부분 환불 세 건이 모두 통과했어요.", "All three partial refunds passed on staging.")),
        ]),
        said(&all[1], &[(true, t("글 초안을 써줘.", "Draft the post."))]),
        said(&all[2], &[
            (true, t("영수증 메일이 두 번 와.", "Receipts are mailed twice.")),
            (false, t("결제가 끝날 때 한 번, 환불을 확인할 때 또 한 번 보내고 있었어요. 이제 한 번만 보내요.", "One was sent after the payment and another when looking for a refund. Now there is only one.")),
        ]),
        said(&all[3], &[]),
        said(&all[4], &[]),
    ]);
    let words = std::env::var("DOTCREW_FIND").unwrap_or_default().trim_matches('1').into();
    Finding { words, all: Arc::new(Mutex::new(Some(all))), said_in: Arc::new(Mutex::new(said_in)), ..Default::default() }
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
