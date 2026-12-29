//! What the person has chosen, and small things the app keeps for them.

use crate::pixels::{Lights, Pixel};
use crate::services;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Ko,
    En,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListStyle {
    /// Sessions of one project next to each other.
    Grouped,
    Flat,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeepAwake {
    Off,
    DuringSessions,
    Always,
}

/// How much of a notification a project gets. In the list and the menu bar it shows either way.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tell {
    Aloud,
    /// A notification without its sound.
    Silent,
    Off,
}

impl Tell {
    pub const ALL: [Tell; 3] = [Tell::Aloud, Tell::Silent, Tell::Off];

    pub fn name(self, lang: Lang) -> &'static str {
        match self {
            Tell::Aloud => tr(lang, "소리까지", "With sound"),
            Tell::Silent => tr(lang, "소리 없이", "No sound"),
            Tell::Off => tr(lang, "안 함", "Off"),
        }
    }
}

pub fn opener_name(id: &str) -> &str {
    services::OPENERS.iter().find(|o| o.0 == id).map_or(id, |o| o.1)
}

/// "none", "default" (the one the system uses), or a file in assets/sounds. With names for the person.
pub const SOUNDS: [(&str, &str, &str); 6] = [
    ("none", "소리 없음", "No sound"),
    ("default", here("macOS 기본음", "Windows 기본음"), here("macOS default", "Windows default")),
    ("star", "별빛", "Starlight"),
    ("knock", "노크", "Knock"),
    ("ember", "불씨", "Ember"),
    ("hop", "폴짝", "Hop"),
];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub language: Lang,
    pub show_resting: bool,
    pub watch_codex: bool,
    /// Agents inside of WSL. Only shown where it is there.
    pub watch_wsl: bool,
    /// Ask Claude Code now and then how much of its limits is used.
    pub claude_limits: bool,
    pub list_style: ListStyle,
    /// Show the crew in its room above the list.
    pub show_room: bool,
    /// Identifier of the program that opens a project.
    pub opener: String,
    /// A click on a notification or on the card opens the chat with the session.
    pub open_chat: bool,
    pub on_top: bool,
    pub tell_turn: bool,
    pub tell_failed: bool,
    pub tell_done: bool,
    /// Answer Claude Code's permission questions in DotCrew. Changes the settings of Claude Code.
    pub answer_here: bool,
    /// The same for Codex.
    pub answer_codex: bool,
    /// Send the next task to an open session of Claude Code. Puts a mod into its folder.
    pub send_tasks: bool,
    /// What the person could say next stands in the empty field of a chat.
    pub guesses: bool,
    /// A click on a waiting session goes to its terminal and not to the project.
    pub go_to_terminal: bool,
    /// Once in the evening: what the day was like, at this hour.
    pub tell_day: bool,
    pub day_hour: u32,
    /// On Sunday the week, in place of the day.
    pub tell_week: bool,
    /// Project names on the picture of the day.
    pub day_names: bool,
    /// The room looks like the time of the year.
    pub seasons: bool,
    /// Finished work brings things into the room.
    pub grows: bool,
    /// Finished work stays marked until the person has looked at it.
    pub keep_finished: bool,
    /// Opens the card from anywhere.
    pub shortcut: crate::hotkey::Shortcut,
    /// Before a limit runs out, and when it starts anew.
    pub tell_limits: bool,
    /// An agent has said nothing for a long time, though it should be at work.
    pub tell_still: bool,
    /// A conversation is nearly full and will be summed up.
    pub tell_full: bool,
    /// Shorter turns end without a notice: the person is still looking.
    pub done_after_secs: u32,
    pub sound_turn: String,
    pub sound_done: String,
    pub quiet_on: bool,
    pub quiet_from: u32,
    pub quiet_to: u32,
    pub keep_awake: KeepAwake,
    pub launch_at_login: bool,
    /// Ask GitHub once a day whether there is a new version.
    pub look_for_updates: bool,
    /// Character for the app icon, the logo and the menu bar.
    pub pixel: Pixel,
    /// The colours of the window and of the card.
    pub theme: crate::theme::Theme,
    /// How wide the list beside a chat was pulled. 0 as long as the window decides.
    pub list_width: f32,
    /// The same for the terminal and the browser on the other side of it.
    pub right_width: f32,
    /// The parts of the info tab that the person has folded.
    pub info_folded: Vec<String>,
    /// The parts above the field of a chat that the person has unfolded: "steps", "queue".
    pub dock_open: Vec<String>,
    /// The agents whose tokens and models are unfolded on the usage page.
    pub usage_open: Vec<String>,
    /// Links in a chat open beside it, and not only those to this computer.
    pub links_beside: bool,
    /// A new chat runs in a terminal beside it, and not in one of its own window.
    pub chats_beside: bool,
    pub lights: Lights,
    /// Show the menu bar item; closing the window then keeps the app running.
    pub show_in_menu_bar: bool,
    pub clipboard_enabled: bool,
    /// Figures that were chosen by hand, by project.
    pub figures: HashMap<String, u32>,
    /// Projects whose notifications were chosen by hand, and what all the others get.
    pub tell_projects: HashMap<String, Tell>,
    pub tell_others: Tell,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: Lang::En,
            show_resting: true,
            watch_codex: true,
            watch_wsl: true,
            claude_limits: true,
            list_style: ListStyle::Grouped,
            show_room: true,
            // The last one is there on every computer.
            opener: services::OPENERS.last().map(|o| o.0).unwrap_or_default().into(),
            open_chat: true,
            on_top: false,
            tell_turn: true,
            tell_failed: true,
            tell_done: true,
            answer_here: false,
            answer_codex: false,
            send_tasks: false,
            guesses: true,
            go_to_terminal: true,
            tell_day: true,
            day_hour: 20,
            tell_week: true,
            day_names: true,
            seasons: true,
            grows: true,
            keep_finished: true,
            shortcut: Default::default(),
            tell_limits: true,
            tell_still: true,
            tell_full: true,
            done_after_secs: 30,
            sound_turn: "knock".into(),
            sound_done: "star".into(),
            quiet_on: false,
            quiet_from: 22,
            quiet_to: 8,
            keep_awake: KeepAwake::Off,
            launch_at_login: false,
            look_for_updates: true,
            pixel: Default::default(),
            theme: Default::default(),
            list_width: 0.0,
            right_width: 0.0,
            info_folded: vec![],
            dock_open: vec![],
            usage_open: vec![],
            links_beside: true,
            chats_beside: true,
            lights: Default::default(),
            show_in_menu_bar: true,
            clipboard_enabled: false,
            figures: HashMap::new(),
            tell_projects: HashMap::new(),
            tell_others: Tell::Aloud,
        }
    }
}

/// Settings saved before December 2026 had other names for some choices.
fn renamed(saved: &mut serde_json::Map<String, Value>) {
    for (old, new) in [
        ("show_idle_sessions", "show_resting"),
        ("monitor_codex", "watch_codex"),
        ("pinned_on_top", "on_top"),
        ("notify_on_approval", "tell_turn"),
        ("notify_on_error", "tell_failed"),
        ("notify_on_complete", "tell_done"),
        ("quiet_hours_enabled", "quiet_on"),
        ("quiet_start", "quiet_from"),
        ("quiet_end", "quiet_to"),
    ] {
        if let Some(v) = saved.remove(old) {
            saved.insert(new.into(), v);
        }
    }
    let app = match saved.remove("open_with").as_ref().and_then(Value::as_str) {
        Some("VSCode") => Some("com.microsoft.VSCode"),
        Some("Cursor") => Some("com.todesktop.230313mzl4w4u92"),
        Some("IntelliJ") => Some("com.jetbrains.intellij"),
        Some("Terminal") => Some("com.apple.Terminal"),
        _ => None,
    };
    if let Some(app) = app {
        saved.insert("opener".into(), app.into());
    }
    if let Some(sound) = saved.remove("completion_sound") {
        let sound = sound.as_str().unwrap_or_default().to_string();
        let keep = sound == "none" || sound == "default";
        saved.insert("sound_turn".into(), if keep { sound.clone() } else { "knock".into() }.into());
        saved.insert("sound_done".into(), if keep { sound } else { "star".into() }.into());
        // Every finished turn was announced then.
        saved.insert("done_after_secs".into(), 0.into());
    }
}

impl Settings {
    /// Whether an agent hands its permission questions over.
    pub fn takes_asks(&self) -> bool {
        self.answer_here || self.answer_codex
    }

    /// Takes over every choice that still makes sense; one that does not leaves the others alone.
    fn from_json(text: &str) -> Option<Settings> {
        let Value::Object(mut saved) = serde_json::from_str(text).ok()? else { return None };
        renamed(&mut saved);
        let Ok(Value::Object(mut all)) = serde_json::to_value(Settings::default()) else { return None };
        for (key, value) in saved {
            let Some(before) = all.get(&key).cloned() else { continue };
            all.insert(key.clone(), value);
            if serde_json::from_value::<Settings>(Value::Object(all.clone())).is_err() {
                all.insert(key, before);
            }
        }
        serde_json::from_value(Value::Object(all)).ok()
    }

    pub fn load() -> Settings {
        let saved = std::fs::read_to_string(data_dir().join("settings.json")).ok();
        saved.and_then(|s| Settings::from_json(&s)).unwrap_or_else(|| {
            let opener = services::openers().first().map(|o| o.0.to_string()).unwrap_or_else(|| Settings::default().opener);
            let language = if services::speaks_korean() { Lang::Ko } else { Lang::En };
            Settings { language, opener, ..Default::default() }
        })
    }

    pub fn save(&self) {
        write("settings.json", &serde_json::to_string_pretty(self).unwrap_or_default());
    }

    /// How much of a notification this project gets.
    pub fn tell(&self, project: &str) -> Tell {
        self.tell_projects.get(project).copied().unwrap_or(self.tell_others)
    }

    /// Whether notifications are held back at this hour.
    pub fn is_quiet(&self, hour: u32) -> bool {
        let (from, to) = (self.quiet_from, self.quiet_to);
        self.quiet_on && if from <= to { (from..to).contains(&hour) } else { hour >= from || hour < to }
    }
}

pub fn data_dir() -> PathBuf {
    data_dir_in(&dirs::config_dir().unwrap_or_else(std::env::temp_dir))
}

fn data_dir_in(base: &Path) -> PathBuf {
    let dir = base.join("DotCrew");
    if !dir.exists() {
        // Carry over what was saved under the app's earlier names, newest first.
        if let Some(old) = ["AgentPulse", "AgentDeck"].map(|n| base.join(n)).into_iter().find(|d| d.exists()) {
            let _ = std::fs::rename(old, &dir);
        }
    }
    dir
}

/// Written next to the old file first, so that a crash never leaves half a file.
pub fn write(name: &str, text: &str) {
    let dir = data_dir();
    // Several status lines can write at the same time.
    let new = dir.join(format!("{name}.{}", std::process::id()));
    let done = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&new, text)).and_then(|_| std::fs::rename(&new, dir.join(name)));
    if let Err(e) = done {
        eprintln!("could not save {name}: {e}");
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Store {
    pub clipboard: Vec<ClipEntry>,
    pub note: String,
    /// The new versions that were announced, and whose line in the window was closed.
    pub update_told: String,
    pub update_closed: String,
    /// The limits that the person was warned about.
    pub limits_told: Vec<crate::budget::Told>,
    /// How long the agents have waited today, and the day whose evening notice was sent.
    pub waited: crate::day::Waited,
    pub day_told: i64,
    /// The finished work that the person has looked at.
    pub seen: crate::seen::Seen,
    /// Words that the person sends often.
    pub sayings: Vec<String>,
    /// What sessions are to do next, by their transcript.
    pub lines: BTreeMap<String, Vec<String>>,
    /// Those of them that go on by themselves once a limit is free.
    pub lines_going_on: BTreeSet<String>,
    /// Quiet for a while, by hand.
    pub hush: crate::hush::Hush,
    /// All the work that got done.
    pub grown: crate::grown::Grown,
    /// The first steps are still to be shown. Only somebody new gets this.
    pub guide: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ClipEntry {
    pub text: String,
    pub at: i64,
}

/// Nothing was ever saved here, not even the place of the window.
fn is_new(dir: &Path) -> bool {
    ["settings.json", "store.json", "app.ron"].iter().all(|f| !dir.join(f).exists())
}

impl Store {
    /// At the start of the app. Whoever closes it in the middle of the first steps gets them again.
    pub fn begin() -> Store {
        if is_new(&data_dir()) {
            let store = Store { guide: true, ..Default::default() };
            store.save();
            return store;
        }
        Store::load()
    }

    pub fn load() -> Store {
        let saved = std::fs::read_to_string(data_dir().join("store.json")).ok();
        saved.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        write("store.json", &serde_json::to_string(self).unwrap_or_default());
    }
}

/// The words for this system.
pub const fn here(mac: &'static str, windows: &'static str) -> &'static str {
    if cfg!(windows) { windows } else { mac }
}

/// Small translation helper: Korean first, English second.
pub fn tr(lang: Lang, ko: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Ko => ko,
        Lang::En => en,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_choices_are_kept() {
        let s = Settings::from_json(
            r#"{"language": "Ko", "poll_interval": 10.0, "header_provider": "Gemini", "open_with": "VSCode", "completion_sound": "Hero",
                "show_idle_sessions": false, "notify_on_error": false, "quiet_start": 23, "launch_at_login": true, "list_style": "Flat"}"#,
        )
        .unwrap();
        assert_eq!((s.language, s.opener.as_str(), s.show_resting, s.tell_failed), (Lang::Ko, "com.microsoft.VSCode", false, false));
        assert_eq!((s.sound_turn.as_str(), s.sound_done.as_str(), s.done_after_secs), ("knock", "star", 0));
        assert_eq!((s.quiet_from, s.quiet_to, s.launch_at_login, s.list_style), (23, 8, true, ListStyle::Flat));
        let silent = Settings::from_json(r#"{"completion_sound": "none"}"#).unwrap();
        assert_eq!((silent.sound_turn.as_str(), silent.sound_done.as_str()), ("none", "none"));
    }

    #[test]
    fn one_bad_value_does_not_reset_the_rest() {
        let s = Settings::from_json(r#"{"language": "Klingon", "quiet_on": true, "pixel": 7, "on_top": true}"#).unwrap();
        assert_eq!((s.language, s.quiet_on, s.on_top, s.pixel), (Lang::En, true, true, Pixel::default()));
        let full = Settings { figures: HashMap::from([("a".into(), 5)]), ..s };
        assert_eq!(Settings::from_json(&serde_json::to_string(&full).unwrap()), Some(full));
        assert_eq!(Settings::from_json("{"), None);
    }

    #[test]
    fn quiet_hours_can_cross_midnight() {
        let at = |from, to, hour| Settings { quiet_on: true, quiet_from: from, quiet_to: to, ..Default::default() }.is_quiet(hour);
        assert!(at(22, 8, 23) && at(22, 8, 0) && !at(22, 8, 8) && !at(22, 8, 21));
        assert!(at(9, 12, 9) && !at(9, 12, 12) && !at(9, 9, 9), "the same start and end is no time at all");
        assert!(!Settings::default().is_quiet(23));
    }

    #[test]
    fn only_new_people_are_shown_around() {
        let dir = std::env::temp_dir().join(format!("dotcrew-new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(is_new(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        // Windows gets the picture for its notifications before anything else.
        std::fs::write(dir.join("icon.png"), "").unwrap();
        assert!(is_new(&dir));
        std::fs::write(dir.join("app.ron"), "").unwrap();
        assert!(!is_new(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!serde_json::from_str::<Store>(r#"{"note": "x"}"#).unwrap().guide, "from an earlier version");
    }

    #[test]
    fn settings_follow_the_new_name() {
        let base = std::env::temp_dir().join(format!("dotcrew-settings-{}", std::process::id()));
        for (name, text) in [("AgentPulse", "newer"), ("AgentDeck", "older")] {
            std::fs::create_dir_all(base.join(name)).unwrap();
            std::fs::write(base.join(name).join("settings.json"), text).unwrap();
        }
        let read = |dir: PathBuf| std::fs::read_to_string(dir.join("settings.json")).unwrap();
        assert_eq!(read(data_dir_in(&base)), "newer");
        assert!(!base.join("AgentPulse").exists());
        assert_eq!(read(data_dir_in(&base)), "newer", "a second start changes nothing");
        std::fs::remove_dir_all(&base).unwrap();
    }
}
