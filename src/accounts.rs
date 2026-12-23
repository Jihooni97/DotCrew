//! Can the agents be used? Asks the agents' own commands and reads no login data.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Seconds until the next look: soon while the person has something to do, rarely otherwise.
const SOON: u64 = 60;
const RARELY: u64 = 1800;
/// How long a command may take.
const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Login {
    /// Not asked yet, or no clear answer. Nothing is claimed then.
    #[default]
    Unknown,
    In,
    Out,
    /// The command is not on this Mac.
    Missing,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Accounts {
    pub claude: Login,
    pub codex: Login,
}

impl Accounts {
    pub fn check() -> Accounts {
        let ask = |name, args: &[&str], read: fn(String) -> Login| find(name).map_or(Login::Missing, |path| run(&path, args, &[], PATIENCE).map_or(Login::Unknown, read));
        Accounts { claude: ask("claude", &["auth", "status"], claude_answer), codex: ask("codex", &["login", "status"], codex_answer) }
    }

    pub fn next_check(&self) -> Duration {
        let to_do = [self.claude, self.codex].contains(&Login::Out);
        Duration::from_secs(if to_do { SOON } else { RARELY })
    }
}

/// `claude auth status` prints JSON; only this one field is looked at.
fn claude_answer(out: String) -> Login {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Answer {
        logged_in: bool,
    }
    match serde_json::from_str::<Answer>(&out) {
        Ok(a) if a.logged_in => Login::In,
        Ok(_) => Login::Out,
        Err(_) => Login::Unknown,
    }
}

fn codex_answer(out: String) -> Login {
    let out = out.to_lowercase();
    if out.contains("not logged in") {
        Login::Out
    } else if out.contains("logged in") {
        Login::In
    } else {
        Login::Unknown
    }
}

/// Folders with commands. An app does not get the PATH of the terminal.
fn folders() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    let mut all: Vec<PathBuf> = [".local/bin", ".claude/local", ".npm-global/bin", ".volta/bin", ".bun/bin"].iter().map(|d| home.join(d)).collect();
    all.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    let nvm = std::fs::read_dir(home.join(".nvm/versions/node")).into_iter().flatten().flatten();
    all.extend(nvm.map(|v| v.path().join("bin")));
    all
}

/// The Claude Code to ask: the person's own, or else the newest one that the Claude app has brought along.
pub fn claude() -> Option<PathBuf> {
    find("claude").or_else(|| dirs::home_dir().and_then(|h| of_the_app(&h)))
}

fn below(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
}

/// `Claude/claude-code/<version>/claude.app`, or one folder deeper.
fn of_the_app(home: &Path) -> Option<PathBuf> {
    let versions = below(&home.join("Library/Application Support/Claude/claude-code"));
    let folders = versions.flat_map(|v| below(&v).chain([v.clone()]).collect::<Vec<_>>());
    let programs = folders.map(|d| d.join("claude.app/Contents/MacOS/claude")).filter(|p| p.is_file());
    programs.max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
}

fn find(name: &str) -> Option<PathBuf> {
    folders().into_iter().map(|d| d.join(name)).find(|p| p.exists())
}

/// What the command prints, or `None` if it does not start or takes too long.
pub fn run(path: &Path, args: &[&str], env: &[(&str, &str)], patience: Duration) -> Option<String> {
    // A command that is a Node script needs to find Node.
    let mut search: Vec<PathBuf> = path.parent().map(Path::to_path_buf).into_iter().chain(folders()).collect();
    search.extend(["/usr/bin", "/bin"].map(PathBuf::from));
    let mut child = Command::new(path)
        .args(args)
        .envs(env.iter().copied())
        .env("PATH", std::env::join_paths(search).ok()?)
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    // Read while it runs: a long answer would not fit into the pipe, and the command would wait forever.
    fn all(mut from: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut text = vec![];
            let _ = from.read_to_end(&mut text);
            text
        })
    }
    let (out, err) = (all(child.stdout.take()?), all(child.stderr.take()?));
    let start = Instant::now();
    while child.try_wait().ok()?.is_none() {
        if start.elapsed() > patience {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let (out, err) = (out.join().ok()?, err.join().ok()?);
    // Codex answers on the error channel.
    Some(String::from_utf8_lossy(if out.is_empty() { &err } else { &out }).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clear_answer_counts() {
        assert_eq!(claude_answer(r#"{"loggedIn": true, "email": "x"}"#.into()), Login::In);
        assert_eq!(claude_answer(r#"{"loggedIn": false}"#.into()), Login::Out);
        assert_eq!(claude_answer("env: node: No such file or directory".into()), Login::Unknown);
        assert_eq!(codex_answer("Logged in using ChatGPT\n".into()), Login::In);
        assert_eq!(codex_answer("Not logged in\n".into()), Login::Out);
        assert_eq!(codex_answer(String::new()), Login::Unknown);
    }

    #[test]
    fn commands_are_run_with_a_limit() {
        assert_eq!(run(Path::new("/bin/echo"), &["a", "b"], &[], PATIENCE).as_deref(), Some("a b\n"));
        assert_eq!(run(Path::new("/no/such/command"), &["a", "b"], &[], PATIENCE), None);
        assert_eq!(Accounts { codex: Login::Out, ..Default::default() }.next_check().as_secs(), SOON);
        assert_eq!(Accounts { codex: Login::Missing, claude: Login::In }.next_check().as_secs(), RARELY);
    }

    #[test]
    fn long_answers_and_slow_commands_are_no_trap() {
        let sh = |line: &str, wait| run(Path::new("/bin/sh"), &["-c", line], &[("WORD", "hello")], Duration::from_secs(wait));
        assert_eq!(sh("head -c 300000 /dev/zero | tr '\\0' x", 10).unwrap().len(), 300_000);
        assert_eq!(sh("printf $WORD", 10).as_deref(), Some("hello"));
        assert_eq!(sh("exec sleep 5", 0), None);
    }

    #[test]
    fn the_app_brings_its_own_claude_code() {
        let home = std::env::temp_dir().join(format!("dotcrew-app-{}", std::process::id()));
        assert_eq!(of_the_app(&home), None);
        let put = |at: &str, age| {
            let file = home.join(at);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "").unwrap();
            let when = std::time::SystemTime::now() - Duration::from_secs(age);
            std::fs::File::options().write(true).open(&file).unwrap().set_modified(when).unwrap();
            file
        };
        let [old, new] = ["2.1.9", "2.1.10/ab"].map(|v| format!("Library/Application Support/Claude/claude-code/{v}/claude.app/Contents/MacOS/claude"));
        put(&old, 100);
        let new = put(&new, 10);
        let found = of_the_app(&home);
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(found, Some(new));
    }
}
