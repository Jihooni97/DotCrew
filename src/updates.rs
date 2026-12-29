//! Asks GitHub once a day, or when the person clicks for it, which versions of DotCrew there are. This, and getting a new version, is all that
//! DotCrew does over the network itself. Nothing about the person or their work is sent, and the settings
//! can turn off the daily question.
//!
//! Both go through `curl`, which is part of macOS and Windows. A new version is only installed when the
//! person asks for it (`src/install.rs`).

use crate::settings::{self, tr, Lang};
use crate::signed::{self, Offer};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const LIST: &str = "https://api.github.com/repos/Jihooni97/DotCrew/releases?per_page=30";
const PAGES: &str = "https://github.com/Jihooni97/DotCrew/releases/tag/";
const FILES: &str = "https://github.com/Jihooni97/DotCrew/releases/download/";
/// What a click on the notification opens if DotCrew can install the version itself.
const HERE: &str = "dotcrew:update";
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
    /// There is a signed note with the version.
    #[serde(default)]
    signed: bool,
    /// The note, if it is genuine. Without it only the page can be opened.
    #[serde(skip)]
    pub offer: Option<Offer>,
}

/// The person clicked the notification.
static WANTED: AtomicBool = AtomicBool::new(false);

/// Shows what is new, as after a click on the notification.
pub fn want() {
    WANTED.store(true, Ordering::Relaxed);
}

/// What came of the last question.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Check {
    /// Not asked yet, or a newer version is known.
    #[default]
    Rest,
    /// The person has clicked.
    Asking,
    /// There was nothing newer at this time, in Unix seconds.
    Newest(i64),
    /// The person has clicked, and GitHub did not answer.
    Failed,
}

/// Once for each click.
pub fn take_wanted() -> bool {
    WANTED.swap(false, Ordering::Relaxed)
}

const SYSTEM: &str = if cfg!(windows) { "windows" } else { "mac" };

/// The key that has to fit. A debug build can be given another one, to try an update.
pub fn key() -> String {
    #[cfg(debug_assertions)]
    if let Ok(key) = std::env::var("DOTCREW_UPDATE_KEY") {
        return key;
    }
    signed::KEY.into()
}

/// A folder in the place of GitHub, to try an update with a debug build.
fn stand_in() -> Option<String> {
    #[cfg(debug_assertions)]
    return std::env::var("DOTCREW_UPDATES").ok();
    #[cfg(not(debug_assertions))]
    None
}

/// A debug build that a script gave another place than GitHub. It updates without a click.
pub fn is_trial() -> bool {
    stand_in().is_some()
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

    /// Where a file of this version is.
    pub fn address(&self, file: &str) -> String {
        stand_in().map_or_else(|| format!("{FILES}{}/{file}", self.tag), |base| format!("{base}/{file}"))
    }

    /// What a click on the notification opens.
    pub fn opens(&self) -> String {
        if self.offer.is_some() { HERE.into() } else { self.page() }
    }

    fn note_name(&self, system: &str) -> String {
        format!("DotCrew-{}-{system}.update", self.name())
    }

    /// Reads the note. It has to be about this very version, and for this system.
    fn with_note(mut self, note: Option<&str>) -> Update {
        let offer = note.and_then(|n| Offer::read(n, &key()));
        self.offer = offer.filter(|o| o.version == self.name() && o.system == SYSTEM);
        self
    }

    pub fn text(&self, lang: Lang) -> String {
        format!("{} {}", tr(lang, "새 버전", "New version"), self.name())
    }

    #[cfg(debug_assertions)]
    pub fn demo() -> Update {
        let lines = |l: [&str; 2]| l.map(String::from).to_vec();
        let offer = Offer {
            version: "9.0.0".into(),
            system: SYSTEM.into(),
            file: String::new(),
            size: 1,
            signature: String::new(),
            ko: lines(["Windows 아이콘을 오른쪽 클릭하면 Mac과 같은 카드가 떠요", "버튼 한 번으로 새 버전을 설치할 수 있어요"]),
            en: lines(["A right click on the Windows icon opens the same card as on a Mac", "New versions install with one click"]),
        };
        Update { tag: "v9.0.0".into(), signed: true, offer: Some(offer) }
    }
}

/// A click on the notification. `false` if it was not about a new version.
pub fn open(what: &str) -> bool {
    if what == HERE {
        want();
        crate::menubar::show_app();
    } else if is_page(what) {
        crate::services::open_page(what);
    }
    what == HERE || is_page(what)
}

/// Whether this is one of our pages.
fn is_page(address: &str) -> bool {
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
    let mut update = Update { tag: tag.into(), signed: false, offer: None };
    let note = update.note_name(if windows { "windows" } else { "mac" });
    let release = list.as_array()?.iter().find(|r| r["tag_name"] == tag)?;
    update.signed = release["assets"].as_array()?.iter().any(|a| a["name"] == note.as_str());
    (version(tag)? > than).then_some(update)
}

/// What was found the last time.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Last {
    /// Unix seconds.
    asked_at: i64,
    /// When GitHub answered. Zero if an earlier version wrote this.
    answered_at: i64,
    found: Option<Update>,
    note: Option<String>,
}

impl Last {
    pub fn load() -> Last {
        let saved = std::fs::read_to_string(settings::data_dir().join(FILE)).ok();
        saved.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    /// Not a version that has been installed since then.
    pub fn found(&self) -> Option<Update> {
        self.found.clone().filter(|u| is_tag(&u.tag) && version(&u.tag) > Some(own())).map(|u| u.with_note(self.note.as_deref()))
    }

    /// A clock that was set back does not stop the question for long.
    fn is_due(&self, now: i64) -> bool {
        !(self.asked_at..self.asked_at + DAY).contains(&now)
    }

    pub fn check(&self) -> Check {
        if self.found().is_some() || self.answered_at == 0 { Check::Rest } else { Check::Newest(self.answered_at) }
    }

    /// Asks if a day has passed, and says whether it did.
    pub fn refresh(&mut self, now: i64) -> bool {
        let is_due = self.is_due(now);
        if is_due {
            self.ask(now);
        }
        is_due
    }

    /// Asks now, and says whether there was an answer. Without one the old one stays.
    pub fn ask(&mut self, now: i64) -> bool {
        let answer = ask();
        let is_answer = answer.is_ok();
        match answer {
            Ok(list) => {
                let found = newest(&list, cfg!(windows), own());
                let note = found.as_ref().filter(|u| u.signed).map(|u| fetch(&u.address(&u.note_name(SYSTEM)), 100_000));
                // Without the note, for example because the network has just gone, ask again soon.
                let asked_at = if matches!(note, Some(Err(_))) { now - DAY + AGAIN } else { now };
                *self = Last { asked_at, answered_at: now, found, note: note.and_then(|n| String::from_utf8(n.ok()?).ok()) };
                settings::write(FILE, &serde_json::to_string(self).unwrap_or_default());
            }
            Err(e) => {
                eprintln!("could not look for a new version: {e}");
                self.asked_at = now - DAY + AGAIN;
            }
        }
        is_answer
    }
}

/// The system's program for downloads. It takes no longer and gets no more than this.
pub fn curl(address: &str, size: u64, time: Duration) -> Command {
    let curl = if cfg!(windows) {
        std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join(r"System32\curl.exe")
    } else {
        "/usr/bin/curl".into()
    };
    let mut command = Command::new(curl);
    let allowed = if stand_in().is_some() { "=https,file" } else { "=https" };
    // The person's own settings for curl do not matter here. GitHub keeps files at another address.
    command.args(["--disable", "--silent", "--show-error", "--fail", "--location", "--proto", allowed, "--proto-redir", "=https"]);
    command.args(["--connect-timeout", "20", "--speed-limit", "500", "--speed-time", "30"]);
    command.args(["--max-time", &time.as_secs().to_string(), "--max-filesize", &size.to_string()]);
    command.args(["--user-agent", "DotCrew", address]).stdin(Stdio::null());
    crate::os::install::quietly(&mut command);
    command
}

fn fetch(address: &str, size: u64) -> Result<Vec<u8>, String> {
    let out = curl(address, size, Duration::from_secs(20)).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(out.stdout)
}

fn ask() -> Result<Value, String> {
    let list = stand_in().map_or_else(|| LIST.into(), |base| format!("{base}/releases.json"));
    serde_json::from_slice(&fetch(&list, 4_000_000)?).map_err(|e| e.to_string())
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

    fn found(tag: &str) -> Update {
        Update { tag: tag.into(), signed: true, offer: None }
    }

    #[test]
    fn a_note_has_to_fit_the_version() {
        let note = |version: &str, system: &str, secret: &str| {
            let offer = Offer { version: version.into(), system: system.into(), file: "DotCrew-a.zip".into(), size: 0, signature: String::new(), ko: vec![], en: vec![] };
            signed::write::note(offer, b"", secret).unwrap()
        };
        // Signed by somebody else: the page is all that is left.
        let update = found("v99.0.0").with_note(Some(&note("99.0.0", SYSTEM, &"07".repeat(32))));
        assert_eq!((update.offer.clone(), update.opens()), (None, update.page()));
        assert_eq!(found("v99.0.0").with_note(None).offer, None);
        assert_eq!(Update::demo().opens(), HERE);
        assert_eq!(found("v0.1.4-windows-trial").address("DotCrew-a.zip"), "https://github.com/Jihooni97/DotCrew/releases/download/v0.1.4-windows-trial/DotCrew-a.zip");
    }

    #[test]
    fn each_system_gets_its_own_newest() {
        let list = json!([
            release("v0.1.3-windows-trial", true, "DotCrew-0.1.3-windows-trial.zip"),
            release("v0.1.9", false, "DotCrew-0.1.9-apple-silicon.dmg"),
            release("v0.1.10", false, "DotCrew-0.1.10-apple-silicon.dmg"),
            {"tag_name": "v0.2.0", "prerelease": false, "assets": [{"name": "DotCrew-0.2.0.dmg"}, {"name": "DotCrew-0.2.0-mac.update"}]},
            release("v0.3.0", true, "DotCrew-0.3.0-apple-silicon.dmg"),
            {"tag_name": "v0.4.0", "prerelease": false, "draft": false, "assets": []},
            {"tag_name": "nightly", "assets": [{"name": "a.dmg"}]},
        ]);
        let name = |windows, than| newest(&list, windows, than).map(|u| u.name());
        assert_eq!(name(false, [0, 1, 9]).as_deref(), Some("0.2.0"));
        assert_eq!(name(true, [0, 1, 1]).as_deref(), Some("0.1.3"));
        assert_eq!((name(false, [0, 2, 0]), name(true, [0, 2, 0])), (None, None));
        assert!(newest(&list, false, [0; 3]).unwrap().signed && !newest(&list, true, [0; 3]).unwrap().signed);
        assert_eq!(newest(&json!({"message": "rate limit"}), false, [0; 3]), None);
        assert_eq!(newest(&list, true, [0; 3]).unwrap().page(), "https://github.com/Jihooni97/DotCrew/releases/tag/v0.1.3-windows-trial");
    }

    #[test]
    fn only_our_pages_are_opened() {
        assert!(is_page(&found("v0.1.3-windows-trial").page()));
        for other in ["https://example.com/", "https://github.com/Jihooni97/DotCrew/releases/tag/../../x", "/Users/a/b", ""] {
            assert!(!is_page(other), "{other}");
        }
        let strange = json!([release("v1.0.0-x&calc", false, "a.dmg")]);
        assert_eq!(newest(&strange, false, [0; 3]), None);
    }

    #[test]
    fn one_question_a_day() {
        let last = Last { asked_at: 1_000_000, answered_at: 999_000, found: Some(found("v0.0.1")), note: None };
        assert!(!last.is_due(1_000_000 + DAY - 1));
        assert!(last.is_due(1_000_000 + DAY) && last.is_due(999_999) && Last::default().is_due(1_000_000));
        assert_eq!(last.found(), None, "older than this one");
        assert_eq!((last.check(), Last::default().check()), (Check::Newest(999_000), Check::Rest));
        let new = Last { asked_at: 0, answered_at: 1, found: Some(found("v99.0.0")), note: None };
        assert_eq!(new.check(), Check::Rest, "there is something newer");
        assert_eq!(new.found().unwrap().text(Lang::En), "New version 99.0.0");
    }
}
