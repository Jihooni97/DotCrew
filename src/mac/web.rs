//! Copying and pasting in the browser beside a chat. On a Mac these keys belong to the "Edit" menu, which this app does
//! not have, so they are handed to the page here. All other keys, and those for our own window, go their usual way.

use crate::hand::Slot;
use block2::RcBlock;
use objc2::runtime::{AnyClass, AnyObject, NSObjectProtocol, Sel};
use objc2::{msg_send, sel, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSBitmapImageFileType, NSBitmapImageRep, NSEvent, NSEventMask, NSEventModifierFlags, NSImage};
use objc2_foundation::{NSDictionary, NSError};
use objc2_web_kit::WKWebView;
use std::ptr::NonNull;
use std::sync::Once;
use wry::WebViewExtMacOS;

/// What the page does at this key with Command.
fn action(key: &str, shift: bool) -> Option<Sel> {
    Some(match (key, shift) {
        ("c", false) => sel!(copy:),
        ("x", false) => sel!(cut:),
        ("v", false) => sel!(paste:),
        ("a", false) => sel!(selectAll:),
        ("z", false) => sel!(undo:),
        ("z", true) => sel!(redo:),
        _ => return None,
    })
}

/// The letter on the key itself: with a Korean keyboard its text is Hangul.
fn letter(code: u16) -> &'static str {
    match code {
        8 => "c",
        7 => "x",
        9 => "v",
        0 => "a",
        6 => "z",
        _ => "",
    }
}

fn is_page(responder: &AnyObject) -> bool {
    AnyClass::get(c"WKWebView").is_some_and(|class| {
        // SAFETY: every object of AppKit answers this.
        unsafe { msg_send![responder, isKindOfClass: class] }
    })
}

/// Whether the page has taken it.
fn handle(event: &NSEvent) -> bool {
    let flags = event.modifierFlags();
    let others = NSEventModifierFlags::Control | NSEventModifierFlags::Option;
    if !flags.contains(NSEventModifierFlags::Command) || flags.intersects(others) {
        return false;
    }
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let typed = event.charactersIgnoringModifiers().map(|c| c.to_string().to_lowercase()).unwrap_or_default();
    let key = if typed.is_ascii() { typed.as_str() } else { letter(event.keyCode()) };
    let Some(action) = action(key, flags.contains(NSEventModifierFlags::Shift)) else { return false };
    let Some(responder) = event.window(mtm).and_then(|w| w.firstResponder()) else { return false };
    if !is_page(&responder) || !responder.respondsToSelector(action) {
        return false;
    }
    // SAFETY: it answers to this, and all of these take the sender.
    unsafe { NSApplication::sharedApplication(mtm).sendAction_to_from(action, Some(&responder), None) }
}

/// Once there is a page. Stays for the rest of the time.
pub fn pass_on_keys() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let block = RcBlock::new(|event: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: AppKit hands over an event that lives during the call.
            if handle(unsafe { event.as_ref() }) { std::ptr::null_mut() } else { event.as_ptr() }
        });
        // SAFETY: the block gives back the event or nothing, as AppKit expects.
        if let Some(monitor) = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block) } {
            std::mem::forget(monitor);
        }
    });
}

fn jpeg(picture: &NSImage) -> Option<Vec<u8>> {
    let dots = NSBitmapImageRep::imageRepWithData(&*picture.TIFFRepresentation()?)?;
    // SAFETY: without properties there is nothing of a wrong type among them.
    let file = unsafe { dots.representationUsingType_properties(NSBitmapImageFileType::JPEG, &NSDictionary::new()) };
    Some(file?.to_vec())
}

/// What the page shows now, as a JPEG.
pub fn picture(view: &wry::WebView, answer: Slot<Result<Vec<u8>, String>>) {
    let done = RcBlock::new(move |picture: *mut NSImage, error: *mut NSError| {
        // SAFETY: WebKit hands over either of them, and it lives during the call.
        let (picture, error) = unsafe { (picture.as_ref(), error.as_ref()) };
        let file = picture.and_then(jpeg).ok_or_else(|| error.map_or("no picture".into(), |e| e.localizedDescription().to_string()));
        *answer.lock().unwrap() = Some(file);
    });
    let view = view.webview();
    let view: &WKWebView = &view;
    // SAFETY: called on the main thread, where the window is drawn.
    unsafe { view.takeSnapshotWithConfiguration_completionHandler(None, &done) };
}
