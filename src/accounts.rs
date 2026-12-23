//! Can the agents be used? Asks the agents' own commands and reads no login data.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Seconds until the next look: soon while the person has something to do, rarely otherwise.
const SOON: u64 = 60;
const RARELY: u64 = 1800;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Login {
    /// Not asked yet, or no clear answer. Nothing is claimed then.
    #[default]
    Unknown,
    In,
    Out,
    /// The command is not on this computer.
    Missing,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Accounts {
    pub claude: Login,
    pub codex: Login,
}

impl Accounts {
    pub fn check() -> Accounts {
        let ask = |name, args, read: fn(String) -> Login| find(name).map_or(Login::Missing, |path| run(&path, args).map_or(Login::Unknown, read));
        Accounts { claude: ask("claude", ["auth", "status"], claude_answer), codex: ask("codex", ["login", "status"], codex_answer) }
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

/// Folders with commands. A Mac app does not get the PATH of the terminal.
#[cfg(not(windows))]
fn folders() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    let mut all: Vec<PathBuf> = [".local/bin", ".claude/local", ".npm-global/bin", ".volta/bin", ".bun/bin"].iter().map(|d| home.join(d)).collect();
    all.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    let nvm = std::fs::read_dir(home.join(".nvm/versions/node")).into_iter().flatten().flatten();
    all.extend(nvm.map(|v| v.path().join("bin")));
    all
}

/// Folders with commands: those everyone uses, and what the person added since DotCrew started.
#[cfg(windows)]
fn folders() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    let mut all: Vec<PathBuf> = [".local/bin", ".volta/bin", ".bun/bin"].iter().map(|d| home.join(d)).collect();
    all.extend(dirs::config_dir().map(|d| d.join("npm")));
    all.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).filter(|d| d.is_absolute()));
    all
}

fn find(name: &str) -> Option<PathBuf> {
    // npm puts a script without an ending next to the one that Windows can run.
    let endings: &[&str] = if cfg!(windows) { &[".exe", ".cmd"] } else { &[""] };
    folders().into_iter().flat_map(|d| endings.iter().map(move |e| d.join(format!("{name}{e}")))).find(|p| p.exists())
}

/// What the command prints, or `None` if it does not start or takes too long.
fn run(path: &Path, args: [&str; 2]) -> Option<String> {
    // A command that is a Node script needs to find Node.
    let mut search: Vec<PathBuf> = path.parent().map(Path::to_path_buf).into_iter().chain(folders()).collect();
    #[cfg(not(windows))]
    search.extend(["/usr/bin", "/bin"].map(PathBuf::from));
    search.retain(|d| std::env::join_paths([d]).is_ok());
    let mut command = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Or a black window would flash.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .args(args)
        .env("PATH", std::env::join_paths(search).ok()?)
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let start = Instant::now();
    while child.try_wait().ok()?.is_none() {
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let out = child.wait_with_output().ok()?;
    // Codex answers on the error channel.
    Some(String::from_utf8_lossy(if out.stdout.is_empty() { &out.stderr } else { &out.stdout }).into())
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
        #[cfg(not(windows))]
        assert_eq!(run(Path::new("/bin/echo"), ["a", "b"]).as_deref(), Some("a b\n"));
        #[cfg(windows)]
        assert_eq!(run(Path::new(r"C:\Windows\System32\cmd.exe"), ["/c", "echo a"]).as_deref(), Some("a\r\n"));
        assert_eq!(run(Path::new("/no/such/command"), ["a", "b"]), None);
        assert_eq!(Accounts { codex: Login::Out, ..Default::default() }.next_check().as_secs(), SOON);
        assert_eq!(Accounts { codex: Login::Missing, claude: Login::In }.next_check().as_secs(), RARELY);
    }
}
