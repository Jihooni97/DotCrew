//! Side services: what the system does for us, copying text, and how busy the computer is.

pub use crate::os::services::*;

/// The programs on this computer that can open a project: identifier and name.
pub fn openers() -> Vec<(&'static str, &'static str)> {
    OPENERS.iter().copied().filter(|o| is_installed(o.0)).collect()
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
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
        let what = ProcessRefreshKind::nothing().with_cpu().with_memory();
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            // On Windows the command tells the agents from other programs.
            if cfg!(windows) { what.with_cmd(UpdateKind::OnlyIfNotSet).with_exe(UpdateKind::OnlyIfNotSet) } else { what },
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
            let is_agent = if cfg!(windows) { crate::monitor::agent_of(p).is_some() } else { n == "claude" || n == "codex" };
            if is_agent || n.starts_with("codex-") {
                m.agent_cpu += p.cpu_usage();
                m.agent_mem += p.memory();
                m.agent_procs += 1;
            }
        }
        m
    }
}
