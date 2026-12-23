//! Side services: sounds, keep-awake, launch at login, opening a project, system metrics.

use crate::settings;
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

/// The programs on this Mac that can open a project: identifier and name.
pub fn openers() -> Vec<(&'static str, &'static str)> {
    settings::OPENERS.into_iter().filter(|o| is_installed(o.0)).collect()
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

/// Open a web page in the browser.
pub fn open_page(url: &str) {
    let _ = Command::new("/usr/bin/open").arg(url).spawn();
}

pub fn copy_text(text: &str) {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        let _ = cb.set_text(text.to_string());
    }
}

#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub cpu: f32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub agent_cpu: f32,
    pub agent_mem: u64,
    pub agent_procs: u32,
    pub cores: usize,
}

pub struct MetricsProbe {
    sys: sysinfo::System,
}

impl MetricsProbe {
    pub fn new() -> Self {
        MetricsProbe { sys: sysinfo::System::new() }
    }
    pub fn sample(&mut self) -> Metrics {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate};
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        let mut m = Metrics {
            cpu: self.sys.global_cpu_usage(),
            mem_used: self.sys.used_memory(),
            mem_total: self.sys.total_memory(),
            cores: self.sys.cpus().len(),
            ..Default::default()
        };
        for p in self.sys.processes().values() {
            let n = p.name().to_string_lossy().to_lowercase();
            if n == "claude" || n == "codex" || n.starts_with("codex-") {
                m.agent_cpu += p.cpu_usage();
                m.agent_mem += p.memory();
                m.agent_procs += 1;
            }
        }
        m
    }
}
