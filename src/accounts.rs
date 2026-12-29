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

/// The Claude Code to ask: the person's own, or else the newest one that the Claude app has brought along.
pub fn claude() -> Option<PathBuf> {
    find("claude").or_else(|| dirs::home_dir().and_then(|h| of_the_app(&h)))
}

/// The Codex of the person, or the one that the app of OpenAI has brought along.
pub fn codex() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    let roots = [PathBuf::from("/Applications"), home.join("Applications")];
    let inside = ["ChatGPT.app/Contents/Resources/codex-cli/bin/codex", "Codex.app/Contents/Resources/codex"];
    let of_the_app = roots.iter().flat_map(|r| inside.map(|i| r.join(i))).filter(|_| !cfg!(windows));
    find("codex").into_iter().chain(of_the_app).filter(|p| p.is_file()).collect()
}

fn below(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
}

/// `Claude/claude-code/<version>/claude.exe`, or one folder deeper.
fn of_the_app(home: &Path) -> Option<PathBuf> {
    let (roots, program) = if cfg!(windows) {
        // Installed as a package, the app sees its own copy of the usual folder.
        let own = below(&home.join("AppData/Local/Packages")).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("Claude_")));
        let roots = own.map(|p| p.join("LocalCache/Roaming")).chain([home.join("AppData/Roaming")]).collect();
        (roots, "claude.exe")
    } else {
        (vec![home.join("Library/Application Support")], "claude.app/Contents/MacOS/claude")
    };
    let versions = roots.iter().flat_map(|r| below(&r.join("Claude/claude-code")));
    let programs = versions.flat_map(|v| below(&v).chain([v.clone()]).collect::<Vec<_>>()).map(|d| d.join(program)).filter(|p| p.is_file());
    programs.max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
}

fn find(name: &str) -> Option<PathBuf> {
    // npm puts a script without an ending next to the one that Windows can run.
    let endings: &[&str] = if cfg!(windows) { &[".exe", ".cmd"] } else { &[""] };
    folders().into_iter().flat_map(|d| endings.iter().map(move |e| d.join(format!("{name}{e}")))).find(|p| p.exists())
}

/// What the command prints, or `None` if it does not start or takes too long.
pub fn run(path: &Path, args: &[&str], env: &[(&str, &str)], patience: Duration) -> Option<String> {
    let mut command = Command::new(path);
    as_in_a_terminal(&mut command, path);
    command.envs(env.iter().copied());
    let (out, err) = finish(command.args(args), None, patience)?;
    // Codex answers on the error channel.
    Some(String::from_utf8_lossy(if out.is_empty() { &err } else { &out }).into())
}

/// Lets a command find what it would find in a terminal: one that is a Node script needs Node.
pub fn as_in_a_terminal(command: &mut Command, path: &Path) {
    let mut search: Vec<PathBuf> = path.parent().map(Path::to_path_buf).into_iter().chain(folders()).collect();
    #[cfg(not(windows))]
    search.extend(["/usr/bin", "/bin"].map(PathBuf::from));
    search.retain(|d| std::env::join_paths([d]).is_ok());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Or a black window would flash.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    if let Ok(search) = std::env::join_paths(search) {
        command.env("PATH", search);
    }
    command.current_dir("/");
}

/// The answer of a program that needs nothing special.
pub fn ask_program(program: &Path, args: &[&str], input: Option<&str>, patience: Duration) -> Option<Vec<u8>> {
    let mut command = Command::new(program);
    Some(finish(crate::os::install::quietly(&mut command).args(args), input, patience)?.0)
}

fn finish(command: &mut Command, input: Option<&str>, patience: Duration) -> Option<(Vec<u8>, Vec<u8>)> {
    let stdin = if input.is_some() { Stdio::piped() } else { Stdio::null() };
    let mut child = command.stdin(stdin).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    if let (Some(mut to), Some(text)) = (child.stdin.take(), input) {
        // Short enough for the pipe, and closed right after.
        let _ = std::io::Write::write_all(&mut to, text.as_bytes());
    }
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
    Some((out.join().ok()?, err.join().ok()?))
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
        assert_eq!(run(Path::new("/bin/echo"), &["a", "b"], &[], PATIENCE).as_deref(), Some("a b\n"));
        #[cfg(windows)]
        assert_eq!(run(Path::new(r"C:\Windows\System32\cmd.exe"), &["/c", "echo a"], &[], PATIENCE).as_deref(), Some("a\r\n"));
        assert_eq!(run(Path::new("/no/such/command"), &["a", "b"], &[], PATIENCE), None);
        assert_eq!(Accounts { codex: Login::Out, ..Default::default() }.next_check().as_secs(), SOON);
        assert_eq!(Accounts { codex: Login::Missing, claude: Login::In }.next_check().as_secs(), RARELY);
    }

    #[cfg(not(windows))]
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
        let [old, new] = if cfg!(windows) {
            ["AppData/Roaming/Claude/claude-code/2.1.9/claude.exe", "AppData/Local/Packages/Claude_x/LocalCache/Roaming/Claude/claude-code/2.1.10/ab/claude.exe"]
        } else {
            ["2.1.9", "2.1.10/ab"].map(|v| &*format!("Library/Application Support/Claude/claude-code/{v}/claude.app/Contents/MacOS/claude").leak())
        };
        put(old, 100);
        let new = put(new, 10);
        let found = of_the_app(&home);
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(found, Some(new));
    }
}
