//! Notifications: what they say and how they are sent.
//!
//! The installed app sends them itself, so they carry its icon and a click opens the project. A build that runs
//! outside an app bundle cannot do that and goes through `osascript`.

use crate::services;
use crate::settings::Settings;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, ProtocolObject};
use objc2::{define_class, msg_send, AllocAnyThread, MainThreadMarker};
use objc2_foundation::{ns_string, NSBundle, NSDictionary, NSError, NSObjectProtocol, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification, UNNotificationPresentationOptions,
    UNNotificationRequest, UNNotificationResponse, UNNotificationSettings, UNNotificationSound, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};
use std::path::Path;
use std::process::Command;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};

/// Longest body in characters: about two lines of a banner.
const MAX_BODY: usize = 70;

pub struct Note {
    /// A new note replaces an older one with the same id.
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub body: String,
    /// The project that a click opens; DotCrew itself if empty.
    pub opens: String,
}

/// The first sentence of an agent's answer, short enough for a banner.
pub fn summary(text: &str) -> String {
    plain_start(text, MAX_BODY)
}

/// The first sentence of an answer as plain text, without Markdown marks.
pub fn plain_start(text: &str, max: usize) -> String {
    let mut in_code = false;
    let mut plain = String::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        // Tables and rules say nothing without their layout.
        if in_code || line.starts_with('|') || (!line.is_empty() && line.chars().all(|c| "-*_=".contains(c))) {
            continue;
        }
        let heading = line.starts_with('#') || (line.len() > 4 && line.starts_with("**") && line.ends_with("**"));
        let mut line = strip_marks(line);
        if line.is_empty() {
            continue;
        }
        // "Cause" above "The file is empty." reads as "Cause: The file is empty."
        if heading && !line.ends_with([':', '.', '!', '?']) {
            line.push(':');
        }
        if !plain.is_empty() {
            plain.push(' ');
        }
        plain.push_str(&line);
        if let Some(end) = sentence_end(&plain) {
            plain.truncate(end);
            break;
        }
    }
    shorten(plain.trim().trim_end_matches(':'), max)
}

/// End of the first sentence that says more than "Done."
fn sentence_end(s: &str) -> Option<usize> {
    let mut chars = s.char_indices().peekable();
    let mut count = 0;
    while let Some((i, c)) = chars.next() {
        count += 1;
        let closes = ".!?。".contains(c) && chars.peek().is_none_or(|(_, n)| n.is_whitespace());
        if closes && count >= 6 {
            return Some(i + c.len_utf8());
        }
    }
    None
}

fn strip_marks(line: &str) -> String {
    let mut s = line.trim_start_matches(['#', '>', ' ']);
    for bullet in ["- [ ] ", "- [x] ", "- ", "* ", "• "] {
        if let Some(rest) = s.strip_prefix(bullet) {
            s = rest;
            break;
        }
    }
    // Links keep their text: [text](address)
    let mut out = String::new();
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let link = rest[open..].find("](").and_then(|mid| {
            let end = rest[open + mid..].find(')')?;
            Some((&rest[open + 1..open + mid], open + mid + end + 1))
        });
        match link {
            Some((label, after)) => {
                out.push_str(&rest[..open]);
                out.push_str(label);
                rest = &rest[after..];
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "").replace("__", "").replace('`', "").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Cut at a space where possible, so no word is broken.
pub fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max - 1).collect();
    let at = cut.rfind(' ').filter(|i| cut[..*i].chars().count() > max / 2).unwrap_or(cut.len());
    format!("{}…", cut[..at].trim_end_matches([' ', ',', '.', ':']))
}

/// macOS refuses this app's notifications. Kept for the settings page; sending always asks anew.
static BLOCKED: AtomicBool = AtomicBool::new(false);

pub fn blocked() -> bool {
    BLOCKED.load(Ordering::Relaxed)
}

/// Ask macOS whether notifications are allowed; the answer arrives on another thread.
fn with_status(center: &UNUserNotificationCenter, then: impl Fn(UNAuthorizationStatus) + 'static) {
    let answer = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
        let status = unsafe { settings.as_ref() }.authorizationStatus();
        BLOCKED.store(status == UNAuthorizationStatus::Denied, Ordering::Relaxed);
        then(status);
    });
    center.getNotificationSettingsWithCompletionHandler(&answer);
}

pub fn refresh() {
    if let Some(center) = center() {
        with_status(&center, |_| {});
    }
}

/// The page of System Settings with this app's notification switch.
pub fn open_system_settings() {
    let id = NSBundle::mainBundle().bundleIdentifier().map(|s| s.to_string()).unwrap_or_default();
    let url = format!("x-apple.systempreferences:com.apple.Notifications-Settings.extension?id={id}");
    let _ = Command::new("/usr/bin/open").arg(url).spawn();
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and the class has no state.
    #[unsafe(super(NSObject))]
    #[name = "DotCrewNotificationDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        /// Show the banner even while the window is in front.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _note: &UNNotification,
            done: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            done.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &block2::DynBlock<dyn Fn()>,
        ) {
            clicked(&opens(&response.notification().request().content().userInfo()));
            done.call(());
        }
    }
);

/// Kept with the notification, so a click also works after DotCrew was started anew.
fn keep_opens(content: &UNMutableNotificationContent, path: &str) {
    let info = NSDictionary::<NSString, NSString>::from_slices(&[ns_string!("opens")], &[&*NSString::from_str(path)]);
    // SAFETY: macOS wants property list types, and a string is one.
    unsafe { content.setUserInfo(info.cast_unchecked()) };
}

fn opens(info: &NSDictionary) -> String {
    let value = info.objectForKey(ns_string!("opens"));
    value.and_then(|v| v.downcast::<NSString>().ok()).map(|s| s.to_string()).unwrap_or_default()
}

fn clicked(path: &str) {
    if path == services::CLAUDE_APP || Path::new(path).is_dir() {
        services::open_project(path, &Settings::load().opener);
    } else if crate::updates::is_page(path) {
        services::open_page(path);
    } else {
        // Nothing to open, or the folder has gone.
        crate::menubar::show_app();
    }
}

/// The notification center exists only for an app bundle; asking for it elsewhere ends the program.
fn center() -> Option<Retained<UNUserNotificationCenter>> {
    let bundle = NSBundle::mainBundle();
    (bundle.bundleIdentifier().is_some() && bundle.bundlePath().to_string().ends_with(".app"))
        .then(UNUserNotificationCenter::currentNotificationCenter)
}

/// Ask once for permission. macOS shows the question the first time only.
pub fn start() {
    let Some(center) = center() else { return };
    if MainThreadMarker::new().is_none() {
        return;
    }
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(), init] };
    center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    // The center keeps only a weak reference, and the delegate lives as long as the app.
    std::mem::forget(delegate);
    let answer = RcBlock::new(|granted: Bool, error: *mut NSError| {
        BLOCKED.store(!granted.as_bool(), Ordering::Relaxed);
        if let Some(e) = NonNull::new(error) {
            eprintln!("notifications: {}", unsafe { e.as_ref() }.localizedDescription());
        }
    });
    center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound, &answer);
}

pub fn send(note: Note, sound: String) {
    let Some(center) = center() else { return send_script(&note, &sound) };
    with_status(&center, move |status| match status {
        // The person said no.
        UNAuthorizationStatus::Denied => {}
        // The question is still open.
        UNAuthorizationStatus::NotDetermined => send_script(&note, &sound),
        _ => send_own(&UNUserNotificationCenter::currentNotificationCenter(), &note, &sound),
    });
}

fn send_own(center: &UNUserNotificationCenter, note: &Note, sound: &str) {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&note.title));
    content.setSubtitle(&NSString::from_str(&note.subtitle));
    content.setBody(&NSString::from_str(&note.body));
    keep_opens(&content, &note.opens);
    let tone = match sound {
        "none" => None,
        "default" => Some(UNNotificationSound::defaultSound()),
        // scripts/install.sh puts them into the bundle, where macOS looks for them.
        name => Some(UNNotificationSound::soundNamed(&NSString::from_str(&format!("{name}.wav")))),
    };
    content.setSound(tone.as_deref());
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(&note.id), &content, None);
    let failed = RcBlock::new(|error: *mut NSError| {
        if let Some(e) = NonNull::new(error) {
            eprintln!("notification not sent: {}", unsafe { e.as_ref() }.localizedDescription());
        }
    });
    center.addNotificationRequest_withCompletionHandler(&request, Some(&failed));
}

fn send_script(note: &Note, sound: &str) {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let mut script = format!(
        "display notification \"{}\" with title \"{}\" subtitle \"{}\"",
        esc(&note.body),
        esc(&note.title),
        esc(&note.subtitle)
    );
    if sound != "none" {
        script.push_str(" sound name \"default\"");
    }
    let _ = Command::new("/usr/bin/osascript").arg("-e").arg(script).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_is_one_plain_sentence() {
        assert_eq!(summary("바로가기 지웠음. 이제 `App` 폴더에는 `DotCrew`만 남았고, 안의 파일 230개는 그대로임."), "바로가기 지웠음.");
        assert_eq!(summary("## 결과\n\n**테스트** 15개 `cargo test` 통과. 끝"), "결과: 테스트 15개 cargo test 통과.");
        assert_eq!(summary("**난롯가 색**"), "난롯가 색");
        assert_eq!(summary("네. 메뉴 막대를 고쳤음. 다음"), "네. 메뉴 막대를 고쳤음.");
        assert_eq!(summary("See [main.rs](src/main.rs:3) v1.2 now. More"), "See main.rs v1.2 now.");
        assert_eq!(summary("| a | b |\n|---|---|\n```bash\nls\n```\n---\n- 항목 하나"), "항목 하나");
        assert_eq!(summary("배열 [0]과 [1"), "배열 [0]과 [1");
        assert_eq!(summary(""), "");
    }

    #[test]
    fn a_notification_keeps_what_it_opens() {
        let content = UNMutableNotificationContent::new();
        assert_eq!(opens(&content.userInfo()), "");
        keep_opens(&content, "/Users/나/내 앱");
        assert_eq!(opens(&content.userInfo()), "/Users/나/내 앱");
    }

    #[test]
    fn long_text_is_cut_between_words() {
        let s = summary(&"가나다라 ".repeat(40));
        assert!(s.chars().count() <= MAX_BODY && s.ends_with("라…"), "{s}");
        assert_eq!(shorten(&"가".repeat(100), 10), format!("{}…", "가".repeat(9)));
    }
}
