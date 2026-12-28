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

fn all_processes() -> sysinfo::System {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    sys
}

/// Windows keeps the number of a parent that has ended, and soon gives the same number to another process. That one is
/// younger than its "child". 0 is an unknown time.
fn may_be_parent(parent_began: u64, child_began: u64) -> bool {
    parent_began == 0 || child_began == 0 || parent_began <= child_began
}

/// The processes that this one was started from, the closest first.
pub fn parents(pid: u32) -> Vec<u32> {
    let sys = all_processes();
    let mut out = Vec::new();
    let mut at = sys.process(sysinfo::Pid::from_u32(pid));
    while let Some(child) = at {
        let Some(id) = child.parent().filter(|p| !out.contains(&p.as_u32())) else { break };
        at = sys.process(id);
        if at.is_some_and(|p| !may_be_parent(p.start_time(), child.start_time())) {
            break;
        }
        out.push(id.as_u32());
    }
    out
}

/// What this process has started and still runs: number, name and when it began.
#[cfg(windows)]
pub fn children(pid: u32) -> Vec<(u32, String, u64)> {
    let sys = all_processes();
    let id = sysinfo::Pid::from_u32(pid);
    let began = sys.process(id).map_or(0, |p| p.start_time());
    let below = sys.processes().values().filter(|p| p.parent() == Some(id) && may_be_parent(began, p.start_time()));
    below.map(|p| (p.pid().as_u32(), p.name().to_string_lossy().into(), p.start_time())).collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Only reads, because the clipboard belongs to the person. Without its feature, the window has a clipboard of its own,
    /// which is empty at first, and nothing from other programs could be pasted.
    #[test]
    fn the_window_has_the_clipboard_of_the_system() {
        // SAFETY: without a display there is nothing that has to live on.
        let of_window = unsafe { egui_winit::clipboard::Clipboard::new(None) }.get();
        let of_system = arboard::Clipboard::new().unwrap().get_text().ok();
        assert!(of_window == of_system, "not the same");
    }

    #[test]
    fn a_number_that_was_given_again_is_no_parent() {
        assert!(may_be_parent(100, 100) && may_be_parent(100, 200) && !may_be_parent(200, 100));
        // Windows does not tell about every process when it began.
        assert!(may_be_parent(0, 100) && may_be_parent(200, 0));
        let me = std::process::id();
        assert!(!parents(me).is_empty() && !parents(me).contains(&me));
    }
}
