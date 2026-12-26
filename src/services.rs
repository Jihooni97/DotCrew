//! Side services: what the system does for us, copying text, and how busy the computer is.

pub use crate::os::services::*;

/// The programs on this computer that can open a project: identifier and name.
pub fn openers() -> Vec<(&'static str, &'static str)> {
    OPENERS.iter().copied().filter(|o| is_installed(o.0)).collect()
}

/// Whether this program shows the text of a file. The others would start some of them.
pub fn is_editor(id: &str) -> bool {
    const EDITORS: [&str; 6] = ["com.microsoft.VSCode", "com.todesktop.230313mzl4w4u92", "dev.zed.Zed", "com.apple.dt.Xcode", "com.jetbrains.intellij", "com.jetbrains.intellij.ce"];
    EDITORS.contains(&id) && is_installed(id)
}

pub fn copy_text(text: &str) {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        let _ = cb.set_text(text.to_string());
    }
}

/// The text in the clipboard, unless the program it comes from wants nobody to keep it.
pub fn copied_text() -> Option<String> {
    if is_copy_private() {
        return None;
    }
    let text = arboard::Clipboard::new().ok()?.get_text().ok()?;
    // Something else can have come in between.
    (!is_copy_private()).then_some(text)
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
    /// `agents` are the numbers of their processes.
    pub fn sample(&mut self, agents: &[u32]) -> Metrics {
        use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate};
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        // Those from the last time as well, so that it forgets the ones that have ended.
        let mut some: Vec<Pid> = agents.iter().map(|p| Pid::from_u32(*p)).chain(self.sys.processes().keys().copied()).collect();
        some.sort_unstable();
        some.dedup();
        self.sys.refresh_processes_specifics(ProcessesToUpdate::Some(&some), true, ProcessRefreshKind::nothing().with_cpu().with_memory());
        let mut m = Metrics {
            cpu: self.sys.global_cpu_usage(),
            mem_used: self.sys.used_memory(),
            mem_total: self.sys.total_memory(),
            cores: self.sys.cpus().len(),
            ..Default::default()
        };
        for p in agents.iter().filter_map(|p| self.sys.process(Pid::from_u32(*p))) {
            m.agent_cpu += p.cpu_usage();
            m.agent_mem += p.memory();
            m.agent_procs += 1;
        }
        m
    }
}
