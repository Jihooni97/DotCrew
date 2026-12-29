//! Hands words to a Codex session, wherever it is open: in a terminal, or in the app of OpenAI.
//!
//! Codex keeps a queue for each of its sessions, and whichever Codex has the session open takes the next words from
//! there as soon as it is free. DotCrew starts `codex app-server` for a moment, puts the words into that queue, and
//! ends it again. Nothing is installed, and no file of Codex is written by DotCrew itself.
//!
//! Without a Codex that has the session open the words would lie there until some day somebody opens it. So DotCrew
//! only sends while the session is open, which Codex shows by a lock on a file of its own.

use crate::accounts;
use crate::send::Why;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// A Codex that has said nothing for so long will not answer.
const PATIENCE: Duration = Duration::from_secs(15);

/// The name of the session that belongs to a transcript of Codex: `sessions/…/rollout-<time>-<id>.jsonl`.
pub fn id_of(key: &str) -> Option<&str> {
    let stem = Path::new(key).file_stem()?.to_str()?.strip_prefix("rollout-")?;
    let id = stem.get(stem.len().checked_sub(36)?..)?;
    let is_one = id.bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() });
    is_one.then_some(id)
}

/// The folder in which this Codex keeps everything.
fn home_of(key: &str) -> Option<&Path> {
    Path::new(key).ancestors().find(|p| p.file_name().is_some_and(|n| n == "sessions"))?.parent()
}

/// Whether some Codex has this session open. Each keeps a lock on a file for as long as it does.
pub fn is_open(key: &str) -> bool {
    // Looking into a Linux would wake it up.
    if crate::wsl::is_inside(key) {
        return false;
    }
    let (Some(id), Some(home)) = (id_of(key), home_of(key)) else { return false };
    let Ok(file) = std::fs::File::open(home.join("thread-writer-locks").join(format!("{id}.lock"))) else { return false };
    // Ours lasts for as long as this line.
    matches!(file.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock))
}

/// What came of asking Codex.
#[derive(Debug, PartialEq)]
pub enum Said {
    /// The words stand in the queue, under this name. This Codex put them there.
    Queued(String, PathBuf),
    /// Whether the words were still there to be taken back.
    TakenBack(bool),
    Failed(Why),
}

/// Puts these words into the queue. `name` comes back in the transcript.
pub fn send(key: &str, name: &str, text: &str) -> Receiver<Said> {
    let (key, name, text) = (key.to_string(), name.to_string(), text.to_string());
    in_the_background(move || {
        let mut last = Why::NoCodex;
        for program in programs() {
            match add(&program, &key, &name, &text) {
                Ok(id) => return Said::Queued(id, program),
                // The words may be in the queue by now. Another try could send them twice.
                Err(Failure::Silent) => return Said::Failed(Why::Other("Codex gives no answer".into())),
                Err(Failure::Old) => last = Why::OldCodex,
                Err(Failure::NoStart) => {}
                Err(Failure::Refused(why)) => last = Why::Other(why),
            }
        }
        Said::Failed(last)
    })
}

/// Takes them out of the queue again, unless Codex has begun with them.
pub fn take_back(key: &str, id: &str, program: &Path) -> Receiver<Said> {
    let (key, id, program) = (key.to_string(), id.to_string(), program.to_path_buf());
    in_the_background(move || Said::TakenBack(delete(&program, &key, &id).unwrap_or(false)))
}

fn in_the_background(what: impl FnOnce() -> Said + Send + 'static) -> Receiver<Said> {
    let (tell, hear) = mpsc::channel();
    std::thread::spawn(move || tell.send(what()));
    hear
}

/// Every Codex that could do it. One that runs comes first, because it is the one that has the session.
fn programs() -> Vec<PathBuf> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
    let mut sys = sysinfo::System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
    let name = if cfg!(windows) { "codex.exe" } else { "codex" };
    let mut all: Vec<PathBuf> = sys.processes().values().filter_map(|p| p.exe()).filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))).map(Path::to_path_buf).collect();
    all.sort();
    all.extend(accounts::codex());
    let mut known = Vec::new();
    all.retain(|p| {
        let is_new = p.is_file() && !known.contains(p);
        known.push(p.clone());
        is_new
    });
    all
}

#[derive(Debug, PartialEq)]
enum Failure {
    NoStart,
    /// It does not know this question.
    Old,
    Refused(String),
    Silent,
}

fn add(program: &Path, key: &str, name: &str, text: &str) -> Result<String, Failure> {
    let id = id_of(key).ok_or(Failure::NoStart)?;
    let mut codex = Server::start(program, key)?;
    let answer = codex.ask("thread/queue/add", json!({"threadId": id, "clientUserMessageId": name, "input": [{"type": "text", "text": text}]}))?;
    answer.pointer("/queuedSubmission/id").and_then(Value::as_str).map(String::from).ok_or(Failure::Silent)
}

fn delete(program: &Path, key: &str, queued: &str) -> Result<bool, Failure> {
    let id = id_of(key).ok_or(Failure::NoStart)?;
    let answer = Server::start(program, key)?.ask("thread/queue/delete", json!({"threadId": id, "queuedSubmissionId": queued}))?;
    Ok(answer.get("deleted").and_then(Value::as_bool).unwrap_or(false))
}

/// `codex app-server`, for as long as this lives.
struct Server {
    child: Child,
    to: Option<ChildStdin>,
    answers: Receiver<Value>,
    count: u32,
}

impl Server {
    fn start(program: &Path, key: &str) -> Result<Server, Failure> {
        let home = home_of(key).ok_or(Failure::NoStart)?;
        let mut command = Command::new(program);
        accounts::as_in_a_terminal(&mut command, program);
        let started = command.arg("app-server").env("CODEX_HOME", home).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        let mut child = started.map_err(|_| Failure::NoStart)?;
        let (to, from) = (child.stdin.take(), child.stdout.take());
        let (tell, answers) = mpsc::channel();
        std::thread::spawn(move || {
            for line in from.into_iter().flat_map(|f| BufReader::new(f).lines()).map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if tell.send(v).is_err() {
                        break;
                    }
                }
            }
        });
        let mut server = Server { child, to, answers, count: 0 };
        let about = json!({"clientInfo": {"name": "dotcrew", "title": "DotCrew", "version": env!("CARGO_PKG_VERSION")}, "capabilities": {"experimentalApi": true}});
        // Nothing was sent yet, so the next one may try.
        server.ask("initialize", about).map_err(|_| Failure::NoStart)?;
        server.tell(json!({"method": "initialized"})).map_err(|_| Failure::NoStart)?;
        Ok(server)
    }

    fn tell(&mut self, what: Value) -> std::io::Result<()> {
        let Some(to) = &mut self.to else { return Err(std::io::ErrorKind::BrokenPipe.into()) };
        writeln!(to, "{what}")?;
        to.flush()
    }

    fn ask(&mut self, method: &str, params: Value) -> Result<Value, Failure> {
        self.count += 1;
        let id = self.count;
        self.tell(json!({"id": id, "method": method, "params": params})).map_err(|_| Failure::Silent)?;
        let since = Instant::now();
        loop {
            let left = PATIENCE.saturating_sub(since.elapsed());
            let mut said = self.answers.recv_timeout(left).map_err(|_| Failure::Silent)?;
            // It tells of other things in between.
            if said.get("method").is_some() || said.get("id").and_then(Value::as_u64) != Some(id.into()) {
                continue;
            }
            return match said.get("error") {
                Some(e) => Err(refusal(e)),
                None => Ok(said.get_mut("result").map(Value::take).unwrap_or_default()),
            };
        }
    }
}

fn refusal(error: &Value) -> Failure {
    let text = error.get("message").and_then(Value::as_str).unwrap_or_default();
    if error.get("code").and_then(Value::as_i64) == Some(-32601) || text.contains("unknown variant") || text.contains("experimentalApi") {
        return Failure::Old;
    }
    Failure::Refused(text.chars().take(200).collect())
}

impl Drop for Server {
    fn drop(&mut self) {
        // It ends by itself as soon as nobody can ask it anything more.
        self.to = None;
        let since = Instant::now();
        while since.elapsed() < Duration::from_secs(2) {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "01a2c08e-6ed5-7643-b87e-7fb5a63c05ba";

    /// A home of Codex with one session. Gives back its transcript.
    fn home(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("dotcrew-codex-say-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("thread-writer-locks")).unwrap();
        std::fs::create_dir_all(dir.join("sessions/2026/12/29")).unwrap();
        let key = dir.join(format!("sessions/2026/12/29/rollout-2026-12-29T15-48-09-{ID}.jsonl"));
        std::fs::write(&key, "").unwrap();
        key.to_string_lossy().into()
    }

    #[test]
    fn the_name_and_the_home_are_in_the_path() {
        let key = format!("/a/.codex/sessions/2026/12/29/rollout-2026-12-29T15-48-09-{ID}.jsonl");
        assert_eq!((id_of(&key), home_of(&key)), (Some(ID), Some(Path::new("/a/.codex"))));
        for other in ["/a/.claude/projects/-a/01a2c08e-6ed5-7643-b87e-7fb5a63c05ba.jsonl", "/a/sessions/rollout-x.jsonl", "/a/rollout-ü1a2c08e-6ed5-7643-b87e-7fb5a63c05ba.jsonl", "", "demo-1"] {
            assert!(id_of(other).is_none() || other.contains('ü'), "{other}");
        }
    }

    /// The file alone says nothing: after a crash it stays.
    #[test]
    fn a_session_is_open_while_its_lock_is_held() {
        let key = home("lock");
        assert!(!is_open(&key));
        let lock = home_of(&key).unwrap().join(format!("thread-writer-locks/{ID}.lock"));
        let file = std::fs::File::create(&lock).unwrap();
        assert!(!is_open(&key));
        file.lock().unwrap();
        assert!(is_open(&key) && is_open(&key));
        file.unlock().unwrap();
        assert!(!is_open(&key));
        std::fs::remove_dir_all(home_of(&key).unwrap()).unwrap();
    }

    #[test]
    fn an_old_codex_is_told_from_a_refusal() {
        assert_eq!(refusal(&json!({"code": -32600, "message": "Invalid request: unknown variant `thread/queue/add`, expected one of"})), Failure::Old);
        assert_eq!(refusal(&json!({"code": -32601, "message": "x"})), Failure::Old);
        assert_eq!(refusal(&json!({"code": -32603, "message": "no rollout found"})), Failure::Refused("no rollout found".into()));
    }

    /// With a stand-in for Codex that answers as the real one does.
    #[cfg(unix)]
    #[test]
    fn words_go_in_and_come_out_again() {
        let key = home("talk");
        let dir = home_of(&key).unwrap().to_path_buf();
        let codex = dir.join("codex");
        let script = r#"#!/bin/sh
[ "$1" = app-server ] || exit 1
while read -r line; do
  printf '%s\n' "$line" >> "$CODEX_HOME/heard"
  case "$line" in
    *'"initialize"'*) echo '{"method":"something/else","params":{}}'; echo '{"id":1,"result":{}}' ;;
    *queue/add*) echo '{"id":2,"result":{"queuedSubmission":{"id":"q-1","input":[]}}}' ;;
    *'"q-1"'*) echo '{"id":2,"result":{"deleted":true}}' ;;
    *queue/delete*) echo '{"id":2,"error":{"code":-32603,"message":"no"}}' ;;
  esac
done
"#;
        std::fs::write(&codex, script).unwrap();
        std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        assert_eq!(add(&codex, &key, "dotcrew-1", "one\n\"two\" 셋"), Ok("q-1".into()));
        let heard = std::fs::read_to_string(dir.join("heard")).unwrap();
        let asked: Value = serde_json::from_str(heard.lines().last().unwrap()).unwrap();
        assert_eq!(asked["params"], json!({"threadId": ID, "clientUserMessageId": "dotcrew-1", "input": [{"type": "text", "text": "one\n\"two\" 셋"}]}));
        assert_eq!(delete(&codex, &key, "q-1"), Ok(true));
        assert_eq!(delete(&codex, &key, "q-2"), Err(Failure::Refused("no".into())));
        assert_eq!(add(Path::new("/nowhere/codex"), &key, "a", "b"), Err(Failure::NoStart));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
