//! Agents that run inside of WSL, the Linux in Windows. One short script tells about a Linux: which agents
//! run there and which transcripts have changed. The transcripts themselves are read over the network folder
//! that Windows makes of it.
//!
//! A Linux that sleeps is never woken up: opening one file in it would start it. So nothing in there is
//! touched unless it has just told that it runs, and as long as no agent runs in it, it is asked so seldom
//! that it can go to sleep.

use crate::accounts::ask_program;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// With an agent in there, and without. A Linux without work ends after 15 seconds.
const BUSY: Duration = Duration::from_secs(4);
const IDLE: Duration = Duration::from_secs(40);
/// If it does not answer.
const LATER: Duration = Duration::from_secs(300);
const PATIENCE: Duration = Duration::from_secs(20);

/// Only commands that every small Linux has. The brackets keep `grep` from finding itself.
const SCRIPT: &str = r#"cd /proc || exit
echo "home $HOME"
echo "time $(date +%s) $(cat uptime)"
find "$HOME/.claude/projects" "$HOME/.codex/sessions" -type f -name '*.jsonl' -mtime -8 -exec stat -c 'file %Y %s %n' {} + 2>/dev/null
cat [0-9]*/stat 2>/dev/null | sed 's/^/stat /'
for p in $({ grep -la '[c]laude\|[c]odex' [0-9]*/cmdline; grep -l '^claude\|^codex' [0-9]*/comm; } 2>/dev/null | cut -d/ -f1 | sort -u); do
  echo "run $p"
  echo "cwd $(readlink "$p/cwd" 2>/dev/null)"
  tr '\0' '\n' < "$p/cmdline" 2>/dev/null | head -n 3 | sed 's/^/arg /'
done
echo end
"#;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
    /// In unix seconds.
    pub started: i64,
    /// Only for those that may be agents.
    pub folder: String,
    pub args: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    pub path: PathBuf,
    pub at: Option<SystemTime>,
    pub size: u64,
}

/// What a Linux has told.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub home: String,
    pub files: Vec<File>,
    pub processes: Vec<Process>,
}

/// "\\wsl.localhost\Ubuntu\home\me", or the own disk of Windows for "/mnt/c/me".
pub fn path_in(distro: &str, path: &str) -> String {
    let mut parts = path.trim_start_matches('/').splitn(3, '/');
    if let (Some("mnt"), Some(disk)) = (parts.next(), parts.next()) {
        if disk.len() == 1 && disk.as_bytes()[0].is_ascii_alphabetic() {
            return format!("{}:\\{}", disk.to_uppercase(), parts.next().unwrap_or_default().replace('/', "\\"));
        }
    }
    format!("{ROOT}{distro}{}", path.replace('/', "\\"))
}

/// Windows 10 knows the older name of this as well, but every WSL from the store has this one.
const ROOT: &str = r"\\wsl.localhost\";

/// This file is in a Linux.
pub fn is_inside(path: &str) -> bool {
    path.starts_with(ROOT)
}

/// The Linux and the path in it that "\\wsl.localhost\…" stands for.
#[cfg(any(windows, test))]
pub fn place_of(path: &str) -> Option<(String, String)> {
    let (distro, rest) = path.strip_prefix(ROOT)?.split_once('\\')?;
    Some((distro.into(), format!("/{}", rest.replace('\\', "/"))))
}

/// `None` if the answer is not complete.
fn read(distro: &str, answer: &str) -> Option<Look> {
    let mut look = Look::default();
    let (mut now, mut up) = (0i64, 0f64);
    let mut run: Option<usize> = None;
    let mut done = false;
    for line in answer.lines() {
        let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
        match what {
            "home" => look.home = rest.into(),
            "time" => {
                let mut n = rest.split(' ');
                now = n.next()?.parse().ok()?;
                up = n.next()?.parse().ok()?;
            }
            "file" => {
                let mut n = rest.splitn(3, ' ');
                let (at, size, path) = (n.next()?.parse::<u64>().ok()?, n.next()?.parse().ok()?, n.next()?);
                look.files.push(File { path: path_in(distro, path).into(), at: SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(at)), size });
            }
            // "12 (name) S 1 …": the name may have spaces and brackets.
            "stat" => {
                let Some((pid, name, more)) = rest.split_once(" (").and_then(|(pid, r)| r.rsplit_once(") ").map(|(name, more)| (pid, name, more))) else { continue };
                let more: Vec<&str> = more.split(' ').collect();
                let number = |i: usize| more.get(i).and_then(|n| n.parse::<f64>().ok());
                let (Ok(pid), Some(parent), Some(ticks)) = (pid.parse(), number(1), number(19)) else { continue };
                // A hundred ticks are a second on every Linux that Windows runs.
                let started = now - (up - ticks / 100.0) as i64;
                look.processes.push(Process { pid, parent: parent as u32, name: name.into(), started, ..Default::default() });
            }
            "run" => run = rest.parse().ok().and_then(|pid: u32| look.processes.iter().position(|p| p.pid == pid)),
            "cwd" => {
                if let Some(i) = run {
                    look.processes[i].folder = rest.into();
                }
            }
            "arg" => {
                if let Some(i) = run {
                    look.processes[i].args.push(rest.into());
                }
            }
            "end" => done = true,
            _ => {}
        }
    }
    (done && now > 0 && look.home.starts_with('/')).then_some(look)
}

/// Those of other programs have nobody working in them.
#[cfg(any(windows, test))]
fn is_for_people(distro: &str) -> bool {
    !["docker-desktop", "rancher-desktop", "podman-"].iter().any(|p| distro.starts_with(p))
}

/// Every Linux on this computer. Asks the registry: `wsl.exe` is there even if WSL is not.
pub fn distros() -> Vec<String> {
    #[cfg(windows)]
    {
        const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Lxss";
        let all = crate::services::keys_below(KEY).into_iter();
        all.filter_map(|k| crate::services::read_text(&format!(r"{KEY}\{k}"), "DistributionName")).filter(|d| is_for_people(d)).collect()
    }
    #[cfg(not(windows))]
    vec![]
}

/// `wsl.exe` writes two bytes for each letter.
fn words(text: &[u8]) -> String {
    if text.contains(&0) {
        let wide: Vec<u16> = text.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&wide)
    } else {
        String::from_utf8_lossy(text).into()
    }
}

/// Those that run now. Asking for this wakes nobody.
fn awake(all: &[String]) -> Vec<String> {
    let out = ask_program(Path::new("wsl.exe"), &["--list", "--running", "--quiet"], None, PATIENCE).unwrap_or_default();
    let out = words(&out);
    let running: Vec<&str> = out.lines().map(|l| l.trim_matches(['\u{feff}', '\r', ' '])).collect();
    all.iter().filter(|d| running.contains(&d.as_str())).cloned().collect()
}

fn look_into(distro: &str) -> Option<Look> {
    // The script goes in through the pipe: `wsl.exe` has its own ideas about quotes.
    let out = ask_program(Path::new("wsl.exe"), &["-d", distro, "--exec", "sh"], Some(SCRIPT), PATIENCE)?;
    read(distro, &String::from_utf8_lossy(&out))
}

/// What is known about a Linux.
#[derive(Clone, Debug, Default)]
pub struct Known {
    /// The last look. The numbers of the week stay when it goes to sleep.
    pub look: Look,
    /// It runs now, so its files can be opened.
    pub awake: bool,
}

#[derive(Default)]
struct Shared {
    on: bool,
    known: HashMap<String, Known>,
}

/// Asks in the background: `wsl.exe` can take its time.
#[derive(Default)]
pub struct Watch {
    shared: Arc<Mutex<Shared>>,
    started: bool,
}

impl Watch {
    /// Everything known now. Call with every scan.
    pub fn known(&mut self, on: bool) -> HashMap<String, Known> {
        if on && cfg!(windows) && !self.started {
            self.started = true;
            let shared = Arc::downgrade(&self.shared);
            std::thread::spawn(move || {
                // Until the scan is gone.
                while let Some(shared) = shared.upgrade() {
                    let pause = if shared.lock().unwrap().on { round(&shared) } else { Duration::from_secs(2) };
                    drop(shared);
                    std::thread::sleep(pause);
                }
            });
        }
        let mut shared = self.shared.lock().unwrap();
        shared.on = on;
        if !on {
            shared.known.clear();
        }
        shared.known.clone()
    }
}

/// One look at everything. Returns how long to wait for the next one.
fn round(shared: &Mutex<Shared>) -> Duration {
    let all = distros();
    if all.is_empty() {
        shared.lock().unwrap().known.clear();
        return LATER;
    }
    let awake = awake(&all);
    // From here on nobody opens a file in one that sleeps.
    shared.lock().unwrap().known.retain(|d, k| {
        k.awake &= awake.contains(d);
        all.contains(d)
    });
    let mut pause = IDLE;
    for distro in awake {
        let look = look_into(&distro);
        let mut shared = shared.lock().unwrap();
        if !shared.on {
            break;
        }
        match look {
            Some(look) => {
                let busy = look.processes.iter().any(|p| p.is_agent());
                pause = pause.min(if busy { BUSY } else { IDLE });
                shared.known.insert(distro, Known { look, awake: true });
            }
            None => {
                pause = pause.max(LATER);
                if let Some(k) = shared.known.get_mut(&distro) {
                    k.awake = false;
                }
            }
        }
    }
    pause
}

impl Process {
    pub fn agent(&self) -> Option<crate::monitor::Agent> {
        let names: Vec<String> = std::iter::once(&self.name).chain(self.args.iter().take(2)).cloned().collect();
        // Without a folder it belongs to somebody else.
        crate::monitor::named_agent(&names).filter(|_| !self.folder.is_empty())
    }

    fn is_agent(&self) -> bool {
        self.agent().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = "home /home/me\ntime 1766570000 1000.50 3900.12\n\
        file 1766569990 4096 /home/me/.claude/projects/-home-me-my app/0b.jsonl\n\
        stat 1 (init(Ubuntu)) S 0 0 0 0 -1 4194560 1 0 0 0 0 0 0 0 20 0 2 0 5 100 200\n\
        stat 40 (claude) S 12 40 12 34816 40 4194304 1 0 0 0 0 0 0 0 20 0 9 0 90000 100 200\n\
        stat 55 (bash) S 40 55 55 0 -1 4194304 1 0 0 0 0 0 0 0 20 0 1 0 99050 100 200\n\
        run 40\ncwd /home/me/my app\narg claude\narg --continue\n\
        run 99\ncwd /\narg codex\nend\n";

    #[test]
    fn a_linux_tells_about_itself() {
        let look = read("Ubuntu", ANSWER).unwrap();
        assert_eq!(look.files[0].path.to_str(), Some(r"\\wsl.localhost\Ubuntu\home\me\.claude\projects\-home-me-my app\0b.jsonl"));
        assert_eq!((look.files.len(), look.files[0].size, look.processes.len()), (1, 4096, 3));
        let claude = &look.processes[1];
        assert_eq!((claude.pid, claude.parent, claude.started, claude.folder.as_str()), (40, 12, 1_766_569_900, "/home/me/my app"));
        assert_eq!((claude.agent(), look.processes[2].agent()), (Some(crate::monitor::Agent::Claude), None));
        assert_eq!((look.processes[0].name.as_str(), look.processes[2].started), ("init(Ubuntu)", 1_766_569_990));
        assert_eq!(read("Ubuntu", ANSWER.trim_end_matches("end\n")), None, "half an answer is none");
        assert_eq!(read("Ubuntu", "Please press any key to continue"), None);
    }

    #[test]
    fn paths_go_both_ways() {
        assert_eq!(path_in("Ubuntu", "/mnt/c/Users/me/app"), r"C:\Users\me\app");
        assert_eq!((path_in("Ubuntu", "/mnt/d").as_str(), path_in("Ubuntu", "/mnt/wsl/x").as_str()), (r"D:\", r"\\wsl.localhost\Ubuntu\mnt\wsl\x"));
        let there = path_in("Ubuntu-24.04", "/home/me/my app");
        assert_eq!(place_of(&there), Some(("Ubuntu-24.04".into(), "/home/me/my app".into())));
        assert_eq!(place_of(r"C:\Users\me"), None);
    }

    #[test]
    fn the_list_can_be_wide() {
        let wide: Vec<u8> = "Ubuntu\r\nDebian\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!((words(&wide).lines().count(), words(b"Ubuntu\n").as_str()), (2, "Ubuntu\n"));
        assert!(is_for_people("Ubuntu") && !is_for_people("docker-desktop-data"));
    }

    /// Runs the script itself, with the commands of this computer if they are those of a Linux.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_script_runs() {
        let out = ask_program(Path::new("/bin/sh"), &[], Some(SCRIPT), PATIENCE).unwrap();
        assert!(read("x", &String::from_utf8_lossy(&out)).is_some());
    }

    /// Needs a Linux that scripts/windows/wsl.ps1 has made.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn a_real_linux_is_seen_and_may_sleep() {
        use crate::monitor::Monitor;
        use crate::turn::Status;
        let distro = std::env::var("DOTCREW_WSL").unwrap();
        assert!(distros().contains(&distro), "{:?}", distros());
        let mut mon = Monitor::new();
        let mut find = |wanted: &dyn Fn(&crate::monitor::Session) -> bool, secs: u64| {
            let start = std::time::Instant::now();
            loop {
                let snap = mon.scan(true, true, true, true);
                if let Some(s) = snap.sessions.iter().find(|s| s.origin.contains(&distro) && wanted(s)) {
                    return s.clone();
                }
                assert!(start.elapsed().as_secs() < secs, "{:#?} {:?}", snap.sessions, look_into(&distro));
                std::thread::sleep(Duration::from_secs(1));
            }
        };
        let s = find(&|s| s.status == Status::YourTurn, 90);
        assert_eq!((s.project_name.as_str(), s.open, s.ask_detail.as_str()), ("shop app", true, "npm test"));
        assert!(Path::new(&s.project_path).is_dir(), "{}", s.project_path);
        // The answer: the transcript goes on, and the agent ends.
        ask_program(Path::new("wsl.exe"), &["-d", &distro, "--exec", "sh"], Some("echo go > /root/answer\n"), PATIENCE).unwrap();
        let s = find(&|s| s.status == Status::Done, 60);
        assert_eq!(s.last_text, "All tests pass.");
        // Now it may sleep, though the app still looks.
        let start = std::time::Instant::now();
        while !awake(&[distro.clone()]).is_empty() {
            assert!(start.elapsed().as_secs() < 150, "it is kept awake");
            mon.scan(true, true, true, true);
            std::thread::sleep(Duration::from_secs(2));
        }
        for _ in 0..50 {
            let snap = mon.scan(true, true, true, true);
            assert!(awake(&[distro.clone()]).is_empty(), "it was woken up");
            assert!(snap.stats.claude.week.tokens() > 0, "its numbers stay");
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}
