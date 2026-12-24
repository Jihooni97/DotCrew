//! Cowork: tasks in the Claude desktop app. Each one has a folder of its own with an ordinary Claude
//! Code transcript inside, and a file next to that folder with its title.
//!
//! `local-agent-mode-sessions/<account>/<organization>/<task>/.claude/projects/<folder>/<id>.jsonl`
//! `local-agent-mode-sessions/<account>/<organization>/local_<uuid>.json`
//!
//! The folder of the task is named "local_<uuid>" or with the first eight characters of the uuid.

use crate::transcript::title_text;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const PLACE: &str = if cfg!(windows) {
    "AppData/Roaming/Claude/local-agent-mode-sessions"
} else {
    "Library/Application Support/Claude/local-agent-mode-sessions"
};
/// Shown as the project: a task has no folder of the person that we could name.
pub const NAME: &str = "Cowork";

fn folders(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries.filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
}

/// The places below `home` with transcripts of Cowork.
pub fn places(home: &Path) -> Vec<PathBuf> {
    let mut roots = vec![home.join(PLACE)];
    if cfg!(windows) {
        // Installed from the Microsoft Store or as a package, the app sees its own copy of that folder.
        let packages = folders(&home.join("AppData/Local/Packages")).into_iter();
        let own = packages.filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("Claude_")));
        roots.extend(own.map(|p| p.join("LocalCache/Roaming/Claude/local-agent-mode-sessions")));
    }
    let organizations = roots.iter().flat_map(|r| folders(r)).flat_map(|account| folders(&account));
    let tasks = organizations.flat_map(|o| folders(&o));
    tasks.map(|t| t.join(".claude/projects")).filter(|p| p.is_dir()).collect()
}

/// The file that describes the task with this folder.
fn description(task: &Path) -> Option<PathBuf> {
    let name = task.file_name()?.to_str()?;
    let beside = task.parent()?;
    if name.starts_with("local_") {
        return Some(beside.join(format!("{name}.json"))).filter(|f| f.is_file());
    }
    let start = format!("local_{name}-");
    let files = std::fs::read_dir(beside).ok()?.flatten().map(|e| e.path());
    // A second task with the same eight characters has a folder with its full name.
    files.filter(|f| f.extension().is_some_and(|x| x == "json") && !f.with_extension("").is_dir()).find(|f| {
        f.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&start))
    })
}

/// Titles by the folder of the task, read again when their file changes.
#[derive(Default)]
pub struct Titles(HashMap<PathBuf, (SystemTime, String)>);

impl Titles {
    /// The title of the task this transcript belongs to; empty if it has none.
    pub fn of(&mut self, transcript: &Path) -> String {
        let task = transcript.ancestors().find(|d| d.ends_with(".claude")).and_then(Path::parent);
        let Some((task, file)) = task.and_then(|t| Some((t, description(t)?))) else { return String::new() };
        let Ok(changed) = std::fs::metadata(&file).and_then(|m| m.modified()) else { return String::new() };
        if self.0.get(task).is_none_or(|(at, _)| *at != changed) {
            let all: Value = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let title = title_text(all.get("title").and_then(Value::as_str).unwrap_or_default());
            self.0.insert(task.into(), (changed, title));
        }
        self.0[task].1.clone()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A home folder with one task of each kind. The transcripts are empty.
    pub fn sample_home(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let home = std::env::temp_dir().join(format!("dotcrew-cowork-{name}-{}", std::process::id()));
        let organization = home.join(PLACE).join("9f000000-0000/9e000000-0000");
        let make = |folder: &str, uuid: &str, title: &str| {
            let inside = organization.join(folder).join(".claude/projects/-sessions-kind-old-fox");
            std::fs::create_dir_all(&inside).unwrap();
            std::fs::write(organization.join(format!("local_{uuid}.json")), format!("{{\"title\": \"{title}\"}}")).unwrap();
            let transcript = inside.join("11111111-2222-3333-4444-555555555555.jsonl");
            std::fs::write(&transcript, "").unwrap();
            transcript
        };
        let short = make("aabbccdd", "aabbccdd-0000-0000-0000-000000000001", "짧은 이름");
        let long = make("local_aabbccdd-0000-0000-0000-000000000002", "aabbccdd-0000-0000-0000-000000000002", "긴 이름");
        // Not a task, and a log that is no transcript.
        std::fs::create_dir_all(organization.join("rpm/plugin")).unwrap();
        std::fs::write(organization.join("aabbccdd/audit.jsonl"), "{}\n").unwrap();
        (home, short, long)
    }

    #[test]
    fn tasks_and_their_titles_are_found() {
        let (home, short, long) = sample_home("titles");
        let mut found = places(&home);
        found.sort();
        assert_eq!(found, [&short, &long].map(|t| t.parent().unwrap().parent().unwrap().to_path_buf()));
        let mut titles = Titles::default();
        assert_eq!((titles.of(&short).as_str(), titles.of(&long).as_str()), ("짧은 이름", "긴 이름"));
        assert_eq!(titles.of(Path::new("/nowhere/.claude/projects/a/b.jsonl")), "");
        std::fs::remove_dir_all(&home).unwrap();
    }
}
