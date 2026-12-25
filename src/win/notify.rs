//! Sends notifications on Windows. A click opens the project as long as DotCrew runs.

use crate::notify::Note;
use crate::pixels;
use crate::services;
use crate::settings::{data_dir, Settings};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use windows::core::{IInspectable, HSTRING};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_ACCEPTS_NOTIFICATIONS};
use windows::UI::Notifications::{NotificationSetting, ToastNotification, ToastNotificationManager, ToastNotifier};

/// Windows holds this app's notifications back. Kept for the settings page.
static BLOCKED: AtomicBool = AtomicBool::new(false);
/// A click only reaches notifications that are still in memory.
static SHOWN: Mutex<Option<HashMap<String, ToastNotification>>> = Mutex::new(None);

pub fn blocked() -> bool {
    BLOCKED.load(Ordering::Relaxed)
}

/// Windows lets every app send notifications until the person turns them off.
pub fn is_unasked() -> bool {
    false
}

pub fn ask() {}

fn notifier() -> windows::core::Result<ToastNotifier> {
    // SAFETY: a constant text.
    let id = unsafe { super::APP_ID.to_hstring() };
    ToastNotificationManager::CreateToastNotifierWithId(&id)
}

pub fn refresh() {
    // Windows may not know the app before its first notification; nothing is claimed then.
    let setting = notifier().and_then(|n| n.Setting());
    BLOCKED.store(setting.is_ok_and(|s| s != NotificationSetting::Enabled), Ordering::Relaxed);
}

/// The page of the Windows settings with the notification switches.
pub fn open_system_settings() {
    services::open_page("ms-settings:notifications");
}

/// Where Windows looks for the name and the picture of the app.
fn name_key() -> String {
    // SAFETY: a constant text.
    let id = unsafe { super::APP_ID.to_hstring() }.to_string_lossy();
    format!(r"Software\Classes\AppUserModelId\{id}")
}

pub fn forget_name() {
    services::remove_registry(&name_key());
}

/// Tell Windows the name and the picture that stand on the notifications.
pub fn start() {
    let picture = data_dir().join("icon.png");
    let png = pixels::png(&pixels::tile(Settings::load().pixel, 128, false));
    if let Some(png) = png {
        let _ = std::fs::create_dir_all(data_dir());
        let _ = std::fs::write(&picture, png);
    }
    let key = name_key();
    services::write_registry(&key, "DisplayName", "DotCrew");
    services::write_registry(&key, "IconUri", &picture.to_string_lossy());
    refresh();
}

/// Text inside of XML. Windows refuses the whole notification if one control character is left.
fn escape(text: &str) -> String {
    let plain = text.chars().filter(|c| !c.is_control() && !matches!(c, '\u{FFFE}' | '\u{FFFF}')).collect::<String>();
    plain.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The first line is the title; Windows shows up to three.
fn xml(note: &Note, own_sound: bool) -> String {
    let lines: String = [&note.title, &note.subtitle].into_iter().map(|l| escape(l)).chain([note.body.lines().map(escape).collect::<Vec<_>>().join("&#10;")]).filter(|l| !l.is_empty()).map(|l| format!("<text>{l}</text>")).collect();
    let audio = if own_sound { "<audio silent=\"true\"/>" } else { "" };
    format!("<toast><visual><binding template=\"ToastGeneric\">{lines}</binding></visual>{audio}</toast>")
}

fn clicked(path: &str) {
    if path == services::CLAUDE_APP || Path::new(path).is_dir() {
        services::open_project(path, &Settings::load().opener);
    } else if !crate::jump::open(path) && !crate::seen::open(path) && !crate::budget::open(path) && !crate::day::open(path) && !crate::updates::open(path) {
        // Nothing to open, or the folder has gone.
        super::menubar::show_app();
    }
}

fn show(note: &Note, sound: &str) -> windows::core::Result<()> {
    let page = XmlDocument::new()?;
    page.LoadXml(&HSTRING::from(xml(note, sound != "default")))?;
    let toast = ToastNotification::CreateToastNotification(&page)?;
    // A newer notification with the same tag replaces the older one. Tags have to be short.
    let mut hash = DefaultHasher::new();
    note.id.hash(&mut hash);
    let tag = format!("{:016x}", hash.finish());
    toast.SetTag(&HSTRING::from(&tag))?;
    let opens = note.opens.clone();
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, _| {
        clicked(&opens);
        Ok(())
    }))?;
    notifier()?.Show(&toast)?;
    SHOWN.lock().unwrap().get_or_insert_default().insert(tag, toast);
    Ok(())
}

pub fn send(note: Note, sound: String) {
    refresh();
    if blocked() {
        return;
    }
    if let Err(e) = show(&note, &sound) {
        eprintln!("notifications: {e}");
        return;
    }
    // Windows plays no sound of ours, so we do; not while it holds notifications back for a full screen.
    // SAFETY: a plain call.
    if sound != "default" && unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_ACCEPTS_NOTIFICATIONS) {
        services::play_sound(&sound);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_text_makes_a_page_windows_can_read() {
        let note = Note {
            id: "a".into(),
            title: "app · <b> & \"말\"".into(),
            subtitle: "내 차례\u{1b}[1m".into(),
            body: "첫 줄\n둘째 'line' 🌙".into(),
            opens: String::new(),
        };
        for own_sound in [true, false] {
            let page = XmlDocument::new().unwrap();
            page.LoadXml(&HSTRING::from(xml(&note, own_sound))).unwrap();
            let texts = page.GetElementsByTagName(&HSTRING::from("text")).unwrap();
            let read = |i| texts.Item(i).unwrap().InnerText().unwrap().to_string_lossy();
            assert_eq!((texts.Length().unwrap(), read(0), read(1)), (3, note.title.clone(), "내 차례[1m".into()));
            assert_eq!(read(2), note.body);
        }
    }
}
