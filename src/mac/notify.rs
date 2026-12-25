//! Sends notifications on a Mac.
//!
//! The installed app sends them itself, so they carry its icon and a click opens the project. A build that runs
//! outside an app bundle cannot do that and goes through `osascript`.

use crate::notify::Note;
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

/// macOS refuses this app's notifications. Kept for the settings page; sending always asks anew.
static BLOCKED: AtomicBool = AtomicBool::new(false);
/// macOS has not asked the person yet.
static UNASKED: AtomicBool = AtomicBool::new(false);

pub fn blocked() -> bool {
    BLOCKED.load(Ordering::Relaxed)
}

pub fn is_unasked() -> bool {
    UNASKED.load(Ordering::Relaxed)
}

/// Ask macOS whether notifications are allowed; the answer arrives on another thread.
fn with_status(center: &UNUserNotificationCenter, then: impl Fn(UNAuthorizationStatus) + 'static) {
    let answer = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
        let status = unsafe { settings.as_ref() }.authorizationStatus();
        BLOCKED.store(status == UNAuthorizationStatus::Denied, Ordering::Relaxed);
        UNASKED.store(status == UNAuthorizationStatus::NotDetermined, Ordering::Relaxed);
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
    } else if !crate::jump::open(path) && !crate::seen::open(path) && !crate::budget::open(path) && !crate::day::open(path) && !crate::updates::open(path) {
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

/// Clicks on notifications come to this app.
pub fn start() {
    let Some(center) = center() else { return };
    if MainThreadMarker::new().is_none() {
        return;
    }
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(), init] };
    center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    // The center keeps only a weak reference, and the delegate lives as long as the app.
    std::mem::forget(delegate);
    refresh();
}

/// Ask for permission. macOS shows the question the first time only.
pub fn ask() {
    let Some(center) = center() else { return };
    let answer = RcBlock::new(|granted: Bool, error: *mut NSError| {
        BLOCKED.store(!granted.as_bool(), Ordering::Relaxed);
        UNASKED.store(false, Ordering::Relaxed);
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
    fn a_notification_keeps_what_it_opens() {
        let content = UNMutableNotificationContent::new();
        assert_eq!(opens(&content.userInfo()), "");
        keep_opens(&content, "/Users/나/내 앱");
        assert_eq!(opens(&content.userInfo()), "/Users/나/내 앱");
    }
}
