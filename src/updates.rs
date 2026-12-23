//! Asks GitHub once a day which versions of DotCrew there are. This is the only thing DotCrew does
//! over the network itself. Nothing about the person or their work is sent, and the settings can turn it off.
//!
//! The question goes through `curl`, which is part of macOS and Windows.

use crate::settings::{self, tr, Lang};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::process::{Command, Stdio};
use std::time::Duration;

const LIST: &str = "https://api.github.com/repos/Jihooni97/DotCrew/releases?per_page=30";
const PAGES: &str = "https://github.com/Jihooni97/DotCrew/releases/tag/";
const FILE: &str = "update.json";
const DAY: i64 = 24 * 3600;
/// After a failure, for example without a network.
const AGAIN: i64 = 3600;
/// How often the thread looks at the clock and the settings.
pub const NAP: Duration = Duration::from_secs(300);

type Version = [u32; 3];

/// "v0.1.2" or "v0.1.2-windows-trial"
fn version(tag: &str) -> Option<Version> {
    let numbers = tag.strip_prefix('v').unwrap_or(tag).split('-').next()?;
    let parts: Vec<u32> = numbers.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

fn own() -> Version {
    version(env!("CARGO_PKG_VERSION")).unwrap_or_default()
}

/// A version that is newer than this one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Update {
    tag: String,
}

impl Update {
    /// "0.1.2"
    pub fn name(&self) -> String {
        version(&self.tag).unwrap_or_default().map(|n| n.to_string()).join(".")
    }

    /// Where the person can read about it and download it.
    pub fn page(&self) -> String {
        format!("{PAGES}{}", self.tag)
    }

    pub fn text(&self, lang: Lang) -> String {
        format!("{} {}", tr(lang, "새 버전", "New version"), self.name())
    }

    #[cfg(debug_assertions)]
    pub fn demo() -> Update {
        Update { tag: "v9.0.0".into() }
    }
}

/// Whether a notification opens one of our pages.
pub fn is_page(address: &str) -> bool {
    address.strip_prefix(PAGES).is_some_and(is_tag)
}

fn is_tag(tag: &str) -> bool {
    version(tag).is_some() && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// The newest version for this system, if it is newer than `than`.
fn newest(list: &Value, windows: bool, than: Version) -> Option<Update> {
    let fits = |r: &&Value| {
        let files = r["assets"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str());
        let mut files = files.filter(|n| if windows { n.contains("windows") && n.ends_with(".zip") } else { n.ends_with(".dmg") });
        // There are only trials for Windows so far. On a Mac nobody asked for one.
        r["draft"] != true && (windows || r["prerelease"] != true) && files.next().is_some()
    };
    let tags = list.as_array()?.iter().filter(fits).filter_map(|r| r["tag_name"].as_str()).filter(|t| is_tag(t));
    let tag = tags.max_by_key(|t| version(t))?;
    (version(tag)? > than).then(|| Update { tag: tag.into() })
}

/// What was found the last time.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Last {
    /// Unix seconds.
    asked_at: i64,
    found: Option<Update>,
}

impl Last {
    pub fn load() -> Last {
        let saved = std::fs::read_to_string(settings::data_dir().join(FILE)).ok();
        saved.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    /// Not a version that has been installed since then.
    pub fn found(&self) -> Option<Update> {
        self.found.clone().filter(|u| is_tag(&u.tag) && version(&u.tag) > Some(own()))
    }

    /// A clock that was set back does not stop the question for long.
    fn is_due(&self, now: i64) -> bool {
        !(self.asked_at..self.asked_at + DAY).contains(&now)
    }

    /// Asks if a day has passed. Without an answer the old one stays.
    pub fn refresh(&mut self, now: i64) {
        if !self.is_due(now) {
            return;
        }
        match ask() {
            Ok(list) => {
                *self = Last { asked_at: now, found: newest(&list, cfg!(windows), own()) };
                settings::write(FILE, &serde_json::to_string(self).unwrap_or_default());
            }
            Err(e) => {
                eprintln!("could not look for a new version: {e}");
                self.asked_at = now - DAY + AGAIN;
            }
        }
    }
}

fn ask() -> Result<Value, String> {
    let curl = if cfg!(windows) {
        std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join(r"System32\curl.exe")
    } else {
        "/usr/bin/curl".into()
    };
    let mut command = Command::new(curl);
    // The person's own settings for curl do not matter here.
    command.args(["--disable", "--silent", "--show-error", "--fail", "--proto", "=https", "--max-time", "20", "--max-filesize", "4000000"]);
    command.args(["--user-agent", "DotCrew", LIST]).stdin(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no window
    let out = command.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
}

/// `DotCrew --newest`: asks now, whatever the settings say.
pub fn report() -> Result<String, String> {
    let found = newest(&ask()?, cfg!(windows), Version::default()).ok_or("no version for this system")?;
    let state = if version(&found.tag) > Some(own()) { "newer than" } else { "not newer than" };
    Ok(format!("{} is {state} {}: {}", found.name(), env!("CARGO_PKG_VERSION"), found.page()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(tag: &str, trial: bool, file: &str) -> Value {
        json!({"tag_name": tag, "prerelease": trial, "draft": false, "assets": [{"name": file}, {"name": format!("{file}.sha256")}]})
    }

    #[test]
    fn each_system_gets_its_own_newest() {
        let list = json!([
            release("v0.1.3-windows-trial", true, "DotCrew-0.1.3-windows-trial.zip"),
            release("v0.1.9", false, "DotCrew-0.1.9-apple-silicon.dmg"),
            release("v0.1.10", false, "DotCrew-0.1.10-apple-silicon.dmg"),
            release("v0.3.0", true, "DotCrew-0.3.0-apple-silicon.dmg"),
            {"tag_name": "v0.4.0", "prerelease": false, "draft": false, "assets": []},
            {"tag_name": "nightly", "assets": [{"name": "a.dmg"}]},
        ]);
        let name = |windows, than| newest(&list, windows, than).map(|u| u.name());
        assert_eq!(name(false, [0, 1, 9]).as_deref(), Some("0.1.10"));
        assert_eq!(name(true, [0, 1, 1]).as_deref(), Some("0.1.3"));
        assert_eq!((name(false, [0, 1, 10]), name(true, [0, 2, 0])), (None, None));
        assert_eq!(newest(&json!({"message": "rate limit"}), false, [0; 3]), None);
        assert_eq!(newest(&list, true, [0; 3]).unwrap().page(), "https://github.com/Jihooni97/DotCrew/releases/tag/v0.1.3-windows-trial");
    }

    #[test]
    fn only_our_pages_are_opened() {
        assert!(is_page(&Update { tag: "v0.1.3-windows-trial".into() }.page()));
        for other in ["https://example.com/", "https://github.com/Jihooni97/DotCrew/releases/tag/../../x", "/Users/a/b", ""] {
            assert!(!is_page(other), "{other}");
        }
        let strange = json!([release("v1.0.0-x&calc", false, "a.dmg")]);
        assert_eq!(newest(&strange, false, [0; 3]), None);
    }

    #[test]
    fn one_question_a_day() {
        let last = Last { asked_at: 1_000_000, found: Some(Update { tag: "v0.0.1".into() }) };
        assert!(!last.is_due(1_000_000 + DAY - 1));
        assert!(last.is_due(1_000_000 + DAY) && last.is_due(999_999) && Last::default().is_due(1_000_000));
        assert_eq!(last.found(), None, "older than this one");
        let new = Last { asked_at: 0, found: Some(Update { tag: "v99.0.0".into() }) };
        assert_eq!(new.found().unwrap().text(Lang::En), "New version 99.0.0");
    }
}
