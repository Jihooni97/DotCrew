//! Finds the app a session runs in, and in Terminal and iTerm the very tab.

use super::services::{is_installed, OPENERS};
use crate::jump::Host;
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

struct Process {
    parent: u32,
    /// "ttys003"; "??" without a terminal.
    tty: String,
    program: String,
}

/// `ps` also knows the parent of programs that belong to the system, such as `login`.
fn processes() -> HashMap<u32, Process> {
    let out = Command::new("/bin/ps").args(["-axo", "pid=,ppid=,tty=,comm="]).output();
    out.map(|o| parse(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
}

fn parse(list: &str) -> HashMap<u32, Process> {
    let line = |l: &str| {
        let mut rest = l.trim_start();
        let mut word = || {
            let (word, after) = rest.split_once(char::is_whitespace)?;
            rest = after.trim_start();
            Some(word.to_string())
        };
        let (pid, parent, tty) = (word()?.parse().ok()?, word()?.parse().ok()?, word()?);
        Some((pid, Process { parent, tty, program: rest.trim_end().into() }))
    };
    list.lines().filter_map(line).collect()
}

/// The apps above this process, the closest first: "/Applications/iTerm.app". Helpers inside of one count as it.
fn apps_of(all: &HashMap<u32, Process>, pid: u32) -> Vec<&str> {
    let mut out = Vec::new();
    let mut at = pid;
    // Longer than any real line of parents.
    for _ in 0..40 {
        let Some(p) = all.get(&at).and_then(|p| all.get(&p.parent).inspect(|_| at = p.parent)) else { break };
        // Codex comes in an app of its own, also when it runs in a terminal.
        if let Some(end) = p.program.find(".app/Contents/").filter(|_| !p.program.ends_with("/codex")) {
            let app = &p.program[..end + 4];
            if out.last() != Some(&app) {
                out.push(app);
            }
        }
    }
    out
}

/// The app that started this process.
fn app_of(all: &HashMap<u32, Process>, pid: u32) -> Option<&str> {
    apps_of(all, pid).first().copied()
}

fn name_of(app: &str) -> String {
    Path::new(app).file_stem().unwrap_or_default().to_string_lossy().into()
}

pub fn hosts(pids: &[u32]) -> HashMap<u32, Host> {
    let all = processes();
    pids.iter().filter_map(|pid| Some((*pid, Host::new(*pid, &name_of(app_of(&all, *pid)?))))).collect()
}

/// The apps around these processes that a person can bring to the front.
pub fn places(pids: &[u32]) -> Vec<String> {
    let all = processes();
    // The closest can be one without a window, such as Python.
    let mut out: Vec<String> = pids.iter().flat_map(|p| apps_of(&all, *p)).map(String::from).collect();
    out.sort();
    out.dedup();
    objc2::rc::autoreleasepool(|_| {
        let running = objc2_app_kit::NSWorkspace::sharedWorkspace().runningApplications();
        let shown: Vec<String> = running
            .iter()
            .filter(|a| a.activationPolicy() == objc2_app_kit::NSApplicationActivationPolicy::Regular)
            .filter_map(|a| Some(a.bundleURL()?.path()?.to_string()))
            .collect();
        out.retain(|a| shown.contains(a));
    });
    out
}

/// The app that the person uses now, in the same words.
pub fn front() -> Option<String> {
    objc2::rc::autoreleasepool(|_| {
        let app = objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication()?;
        Some(app.bundleURL()?.path()?.to_string())
    })
}

const TERMINAL: &str = r#"on run argv
  set wanted to item 1 of argv
  tell application id "com.apple.Terminal"
    repeat with w in windows
      try
        repeat with t in tabs of w
          if tty of t is wanted then
            set miniaturized of w to false
            set selected of t to true
            set index of w to 1
            activate
            return "found"
          end if
        end repeat
      end try
    end repeat
  end tell
  return "nothing"
end run"#;

const ITERM: &str = r#"on run argv
  set wanted to item 1 of argv
  tell application id "com.googlecode.iterm2"
    repeat with w in windows
      repeat with t in tabs of w
        repeat with s in sessions of t
          if tty of s is wanted then
            select w
            tell t to select
            tell s to select
            activate
            return "found"
          end if
        end repeat
      end repeat
    end repeat
  end tell
  return "nothing"
end run"#;

/// The script and the identifier of the app it talks to.
fn script(app: &str) -> Option<&'static str> {
    match name_of(app).as_str() {
        "Terminal" => Some(TERMINAL),
        "iTerm" | "iTerm2" => Some(ITERM),
        _ => None,
    }
}

/// Brings the place of this process to the front. `false` if there is none.
pub fn go(pid: u32, project: &str) -> bool {
    let all = processes();
    let Some(app) = app_of(&all, pid) else { return false };
    if let (Some(script), Some(p)) = (script(app), all.get(&pid).filter(|p| p.tty.starts_with("tty"))) {
        // The name of the terminal is given on as it is and never becomes part of the script.
        let out = Command::new("/usr/bin/osascript").args(["-e", script, &format!("/dev/{}", p.tty)]).output();
        match out {
            Ok(o) if String::from_utf8_lossy(&o.stdout).trim() == "found" => return true,
            Ok(o) if !o.status.success() => eprintln!("the terminal: {}", String::from_utf8_lossy(&o.stderr).trim()),
            _ => {}
        }
    }
    let mut open = Command::new("/usr/bin/open");
    open.args(["-a", app]);
    // An editor has one window for each project.
    let editors = ["VS Code", "Cursor", "Zed"];
    let host = Host::new(pid, &name_of(app));
    if editors.contains(&host.name.as_str()) && Path::new(project).is_dir() {
        if let Some((id, _)) = OPENERS.iter().find(|o| o.1 == host.name).filter(|o| is_installed(o.0)) {
            open = Command::new("/usr/bin/open");
            open.args(["-b", id, project]);
        }
    }
    open.status().is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "    1     0 ??       /sbin/launchd
  400     1 ??       /System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal
  401   400 ttys003  /usr/bin/login
  402   401 ttys003  -zsh
  403   402 ttys003  claude
  500     1 ??       /Applications/Visual Studio Code.app/Contents/MacOS/Code
  501   500 ??       /Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper (Plugin).app/Contents/MacOS/Code Helper (Plugin)
  502   501 ttys004  /bin/zsh
  503   502 ttys004  /Users/me/a b/claude.app/Contents/MacOS/claude
  600     1 ??       tmux
  601   600 ttys009  claude
  700   402 ttys003  /opt/Python.app/Contents/MacOS/Python
  701   700 ttys003  /Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex
  702   701 ttys003  /bin/zsh
";

    #[test]
    fn the_app_around_an_agent_is_found() {
        let all = parse(LIST);
        assert_eq!(app_of(&all, 403), Some("/System/Applications/Utilities/Terminal.app"));
        assert_eq!((all[&403].tty.as_str(), script(app_of(&all, 403).unwrap())), ("ttys003", Some(TERMINAL)));
        // The agent itself can be an app as well.
        assert_eq!(app_of(&all, 503), Some("/Applications/Visual Studio Code.app"));
        assert_eq!((app_of(&all, 601), app_of(&all, 7)), (None, None), "no window belongs to tmux");
        // From the hook of a Codex that somebody started in a terminal.
        assert_eq!(apps_of(&all, 702), ["/opt/Python.app", "/System/Applications/Utilities/Terminal.app"]);
        assert!(processes().contains_key(&std::process::id()));
    }

    /// Compiles the scripts without running them. The words of iTerm are only known where it is installed.
    #[test]
    fn the_script_is_understood() {
        let out = std::env::temp_dir().join(format!("dotcrew-{}.scpt", std::process::id()));
        let done = Command::new("/usr/bin/osacompile").args(["-e", TERMINAL, "-o"]).arg(&out).output().unwrap();
        let _ = std::fs::remove_file(&out);
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    }
}
