//! Sounds, keep-awake, launch at login and opening a project on a Mac.

use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSBundle, NSString};
use std::path::PathBuf;
use std::process::{Child, Command};

/// The file of one of the app's own sounds: in the app bundle, or in the project for a debug build.
fn sound_file(name: &str) -> Option<PathBuf> {
    let bundle = NSBundle::mainBundle().resourcePath().map(|p| PathBuf::from(p.to_string()));
    #[cfg(debug_assertions)]
    let project = Some(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/sounds")));
    #[cfg(not(debug_assertions))]
    let project: Option<PathBuf> = None;
    bundle.into_iter().chain(project).map(|d| d.join(format!("{name}.wav"))).find(|f| f.exists())
}

/// Let the person hear a sound before choosing it.
pub fn play_sound(name: &str) {
    match sound_file(name) {
        Some(file) => drop(Command::new("/usr/bin/afplay").arg(file).spawn()),
        None if name == "default" => drop(Command::new("/usr/bin/osascript").args(["-e", "beep"]).spawn()),
        None => {}
    }
}

/// Keep the Mac awake with `caffeinate -di` (display + idle system sleep).
pub struct KeepAwake {
    child: Option<Child>,
}

impl KeepAwake {
    pub fn new() -> Self {
        KeepAwake { child: None }
    }
    pub fn set(&mut self, on: bool) {
        if on && self.child.is_none() {
            self.child = Command::new("/usr/bin/caffeinate")
                .args(["-di", "-w", &std::process::id().to_string()])
                .spawn()
                .ok();
        } else if !on {
            if let Some(mut c) = self.child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        self.set(false);
    }
}

const AGENT_LABEL: &str = "com.dotcrew.app";

pub fn set_launch_at_login(on: bool) {
    let Some(home) = dirs::home_dir() else { return };
    let dir = home.join("Library/LaunchAgents");
    let file = dir.join(format!("{AGENT_LABEL}.plist"));
    if on {
        let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>{AGENT_LABEL}</string>\n<key>ProgramArguments</key><array><string>{exe}</string></array>\n<key>RunAtLoad</key><true/>\n</dict></plist>\n"
        );
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(file, plist);
    } else {
        let _ = std::fs::remove_file(file);
    }
}

pub fn is_installed(bundle_id: &str) -> bool {
    NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle_id)).is_some()
}

/// Programs that can open a project folder: bundle identifier and name.
pub const OPENERS: &[(&str, &str)] = &[
    ("com.microsoft.VSCode", "VS Code"),
    ("com.todesktop.230313mzl4w4u92", "Cursor"),
    ("dev.zed.Zed", "Zed"),
    ("com.apple.dt.Xcode", "Xcode"),
    ("com.jetbrains.intellij", "IntelliJ IDEA"),
    ("com.jetbrains.intellij.ce", "IntelliJ IDEA CE"),
    ("com.googlecode.iterm2", "iTerm"),
    ("com.mitchellh.ghostty", "Ghostty"),
    ("dev.warp.Warp-Stable", "Warp"),
    ("com.apple.Terminal", "Terminal"),
    ("com.apple.finder", "Finder"),
];

/// The language this Mac is set to.
pub fn speaks_korean() -> bool {
    let out = Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLanguages"]).output();
    let list = out.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    list.trim_start_matches(|c: char| !c.is_alphabetic()).starts_with("ko")
}

/// The Claude desktop app. Used in place of a folder for what happens inside of it.
pub const CLAUDE_APP: &str = "com.anthropic.claudefordesktop";

pub fn open_project(path: &str, opener: &str) {
    if path == CLAUDE_APP {
        let _ = Command::new("/usr/bin/open").args(["-b", path]).spawn();
    } else if !path.is_empty() {
        let _ = Command::new("/usr/bin/open").args(["-b", opener, path]).spawn();
    }
}

/// A line for the shell with this text as one word.
fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Opens a new terminal window in this folder and runs the command there. It stays open afterwards.
pub fn run_in_terminal(folder: &str, command: &str) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = crate::settings::data_dir().join("run");
    std::fs::create_dir_all(&dir)?;
    let file = dir.join(format!("{}.command", chrono::Utc::now().timestamp_millis()));
    // The person's own shell knows where the agent is. The file is only needed to start it.
    let inside = quoted(&format!("{command}; exec \"$SHELL\" -l"));
    std::fs::write(&file, format!("#!/bin/sh\nrm -f -- \"$0\"\ncd {} || exit 1\nclear\nexec \"${{SHELL:-/bin/zsh}}\" -l -i -c {inside}\n", quoted(folder)))?;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700))?;
    // Whatever app the person has chosen for such files; that is Terminal as long as they have not.
    Command::new("/usr/bin/open").arg(&file).spawn().map(drop)
}

/// Show a file in the Finder.
pub fn show_file(file: &std::path::Path) {
    let _ = Command::new("/usr/bin/open").arg("-R").arg(file).spawn();
}

/// Open a web page in the browser.
pub fn open_page(url: &str) {
    let _ = Command::new("/usr/bin/open").arg(url).spawn();
}
