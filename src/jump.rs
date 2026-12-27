//! Brings the very terminal to the front in which a session waits for the person, or the app it runs in.
//! How that works depends on the system; without a way there, the project is opened as always.

use crate::monitor::{self, Session};
use crate::settings::Settings;
use crate::{os, services};

/// Where a session runs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Host {
    /// The process of the agent.
    pub pid: u32,
    /// "Terminal", "iTerm", "VS Code"
    pub name: String,
    pub is_terminal: bool,
}

const TERMINALS: [&str; 14] = [
    "terminal", "iterm", "iterm2", "ghostty", "warp", "kitty", "alacritty", "wezterm", "hyper", "tabby", "rio", "windows terminal", "windowsterminal", "console",
];

impl Host {
    pub fn new(pid: u32, name: &str) -> Host {
        let shown = match name {
            "iTerm2" => "iTerm",
            "WindowsTerminal" => "Windows Terminal",
            "Visual Studio Code" | "Code" => "VS Code",
            other => other,
        };
        Host { pid, name: shown.into(), is_terminal: TERMINALS.contains(&name.to_lowercase().as_str()) }
    }

    /// It runs in a terminal beside a chat.
    pub fn is_ours(&self) -> bool {
        self.name.eq_ignore_ascii_case("dotcrew")
    }

    /// The words on the button.
    pub fn label(&self, ko: bool) -> String {
        match (self.is_terminal || self.is_ours(), ko) {
            (true, true) => "터미널로 가기".into(),
            (true, false) => "Go to the terminal".into(),
            (false, true) => format!("{} 열기", self.name),
            (false, false) => format!("Open {}", self.name),
        }
    }
}

/// Where a question of Codex would be seen: around the process that asks, and around every Codex in this folder. A
/// Codex in the background can serve several terminals, so the first alone does not say it.
pub fn places(asker: u32, folder: &str) -> Vec<String> {
    let mut pids = monitor::agents_in(monitor::Agent::Codex, folder);
    pids.push(asker);
    os::jump::places(&pids)
}

const GO: &str = "dotcrew:go:";

/// What a click on a notification about this session opens.
pub fn opens(s: &Session) -> String {
    s.host.as_ref().map_or_else(|| s.project_path.clone(), |h| format!("{GO}{}\n{}", h.pid, s.project_path))
}

/// `false` if this is not ours to open.
pub fn open(what: &str) -> bool {
    let Some((pid, project)) = what.strip_prefix(GO).and_then(|w| w.split_once('\n')) else { return false };
    go(pid.parse().unwrap_or(0), project.into());
    true
}

/// Goes to the agent with this process. It can take a moment, and macOS asks the first time.
pub fn go(pid: u32, project: String) {
    std::thread::spawn(move || {
        // The number may belong to something else by now.
        if monitor::is_agent(pid) && os::jump::go(pid, &project) {
            return;
        }
        if project.is_empty() {
            crate::menubar::show_app();
        } else {
            services::open_project(&project, &Settings::load().opener);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_says_where_it_goes() {
        assert_eq!(Host::new(1, "iTerm2").label(true), "터미널로 가기");
        assert_eq!(Host::new(1, "Visual Studio Code").label(false), "Open VS Code");
        assert_eq!(Host::new(1, "Claude").label(true), "Claude 열기");
        let mut s = monitor::demo_sessions(true).remove(0);
        (s.project_path, s.host) = ("/a b/c".into(), Some(Host::new(77, "Terminal")));
        assert_eq!(opens(&s), "dotcrew:go:77\n/a b/c");
        s.host = None;
        assert_eq!(opens(&s), "/a b/c");
        assert!(!open("/a b/c") && !open("dotcrew:usage"));
    }
}
