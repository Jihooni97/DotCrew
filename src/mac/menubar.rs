//! The menu bar item of a Mac.

use super::panel;
use crate::menubar::{action, current, inks, Action, Face, Model};
use crate::pixels::{self, Lights, Pixel};
use crate::settings::{tr, Lang};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{sel, AllocAnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSAppearanceCustomization, NSApplication, NSImage, NSMenuItem, NSWindowOcclusionState, NSWorkspace};
use objc2_foundation::{ns_string, NSData, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer};
use std::cell::Cell;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// What the card shows now, as a picture.
pub fn picture() -> Option<Vec<u8>> {
    NSApplication::sharedApplication(MainThreadMarker::new()?);
    panel::picture(&current().entries)
}

fn icon(face: Face, dark: bool) -> Option<Icon> {
    let img = match face.lights {
        Lights::Glitter => pixels::glitter(face.pixel, dark, face.counts.waiting + face.counts.working > 0, None),
        _ => pixels::menu_bar(face.pixel, face.lights, face.counts, inks(dark)),
    };
    // The image is drawn at twice its size in points.
    Icon::from_rgba_with_scale(img.rgba, img.w as u32, img.h as u32, 2.0).ok()
}

/// The menu bar follows the wallpaper, so it can be light although the app is dark.
fn is_dark(tray: &TrayIcon) -> bool {
    MainThreadMarker::new()
        .and_then(|mtm| tray.ns_status_item()?.button(mtm))
        .is_some_and(|b| b.effectiveAppearance().name().to_string().contains("Dark"))
}

/// For DOTCREW_TRAY_INFO=1: what the item shows and where macOS put it.
fn describe(tray: &TrayIcon, face: Face) -> Option<String> {
    let mtm = MainThreadMarker::new()?;
    let item = tray.ns_status_item()?;
    let w = item.button(mtm)?.window()?;
    let f = w.frame();
    let on_screen = w.occlusionState().contains(NSWindowOcclusionState::Visible);
    Some(format!(
        "waiting {} working {} sleeping {} | allowed {} on screen {on_screen} | x {} y {} width {} height {}",
        face.counts.waiting, face.counts.working, face.counts.sleeping, item.isVisible(), f.origin.x, f.origin.y, f.size.width, f.size.height
    ))
}

/// Whether the person wants to see things move.
pub fn may_move() -> bool {
    !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Whether the screen is dark, so that nobody sees the icon.
fn is_screen_off() -> bool {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGMainDisplayID() -> u32;
        fn CGDisplayIsAsleep(display: u32) -> u32;
    }
    // SAFETY: both only read, and an unknown display counts as awake.
    unsafe { CGDisplayIsAsleep(CGMainDisplayID()) != 0 }
}

/// Swaps the icon while agents work. A timer of its own, so that the window need not be drawn for it.
struct Glitter(Retained<NSTimer>);

impl Glitter {
    fn start(tray: &TrayIcon, face: Face, dark: bool) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        if !may_move() {
            return None;
        }
        let button = tray.ns_status_item()?.button(mtm)?;
        let frames: Vec<Retained<NSImage>> = (0..pixels::FRAMES)
            .filter_map(|f| {
                let img = pixels::glitter(face.pixel, dark, true, Some(f));
                let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&pixels::png(&img)?))?;
                image.setSize(NSSize::new(img.w as f64 / 2.0, img.h as f64 / 2.0));
                Some(image)
            })
            .collect();
        let next = Cell::new(0);
        let step = RcBlock::new(move |_: NonNull<NSTimer>| {
            if is_screen_off() {
                return;
            }
            if let Some(image) = frames.get(next.get() % pixels::FRAMES) {
                button.setImage(Some(image));
            }
            next.set(next.get() + 1);
        });
        let every = pixels::speed(face.counts.working);
        // SAFETY: the timer runs on the main run loop, where the button may be used.
        let timer = unsafe { NSTimer::timerWithTimeInterval_repeats_block(every, true, &step) };
        // Lets macOS join it with other work, which saves power.
        timer.setTolerance(every * 0.2);
        unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
        Some(Glitter(timer))
    }
}

impl Drop for Glitter {
    fn drop(&mut self) {
        self.0.invalidate();
    }
}

pub struct MenuBar {
    tray: Option<TrayIcon>,
    shown: Option<Model>,
    /// The icon on screen and whether it was drawn for a dark menu bar.
    icon: Option<(Face, bool)>,
    glitter: Option<Glitter>,
    quit_key: QuitKey,
    info: Option<String>,
    clicks: Arc<Mutex<Vec<String>>>,
}

impl MenuBar {
    pub fn new(ctx: &egui::Context) -> Self {
        let clicks: Arc<Mutex<Vec<String>>> = Default::default();
        let (sink, ctx) = (clicks.clone(), ctx.clone());
        panel::on_pick(move |id| {
            sink.lock().unwrap().push(id.to_string());
            ctx.request_repaint();
        });
        // Called on the main thread, where the item lives.
        TrayIconEvent::set_event_handler(Some(|e: TrayIconEvent| match e {
            TrayIconEvent::Click { button: MouseButton::Left | MouseButton::Right, button_state: MouseButtonState::Down, .. } => panel::toggle(),
            TrayIconEvent::Click { button_state: MouseButtonState::Up, .. } => panel::keep_highlight(),
            _ => {}
        }));
        MenuBar { tray: None, shown: None, icon: None, glitter: None, quit_key: QuitKey::default(), info: None, clicks }
    }

    pub fn is_shown(&self) -> bool {
        self.tray.is_some()
    }

    /// Show this model, or remove the item with `None`. Call on the main thread.
    pub fn update(&mut self, model: Option<Model>) {
        let Some(m) = &model else {
            self.glitter = None;
            panel::attach(None);
            self.tray = None;
            self.shown = None;
            self.icon = None;
            return;
        };
        if self.tray.is_none() {
            match TrayIconBuilder::new().with_id("dotcrew").with_autosave_name("DotCrew").with_tooltip("DotCrew").build() {
                Ok(t) => {
                    panel::attach(MainThreadMarker::new().and_then(|mtm| t.ns_status_item()?.button(mtm)));
                    self.tray = Some(t);
                }
                Err(e) => {
                    eprintln!("could not create the menu bar item: {e}");
                    return;
                }
            }
        }
        if let Some(tray) = &self.tray {
            // A one-color template image follows the menu bar by itself. With a light on it cannot
            // be one, so it is drawn for the current menu bar and again when that changes.
            let glitter = m.face.lights == Lights::Glitter;
            let colored = glitter || m.face.counts.any();
            let want = (m.face, colored && is_dark(tray));
            if self.icon != Some(want) {
                self.glitter = None;
                let image = icon(want.0, want.1);
                let set = if colored { tray.set_icon(image) } else { tray.set_icon_templated(image) };
                if let Err(e) = set {
                    eprintln!("could not set the menu bar icon: {e}");
                }
                self.icon = Some(want);
                if glitter && m.face.counts.working > 0 {
                    self.glitter = Glitter::start(tray, want.0, want.1);
                }
            }
            if std::env::var_os("DOTCREW_TRAY_INFO").is_some() {
                let info = describe(tray, m.face).map(|i| format!("{i} | {}", panel::describe()));
                if self.info != info {
                    eprintln!("menu bar: {}", info.as_deref().unwrap_or("no item"));
                    self.info = info;
                }
            }
            if self.shown == model {
                return;
            }
            tray.set_title(Some(&m.title));
            panel::set(&m.entries);
        }
        self.shown = model;
    }

    /// Command-Q hides the app as long as the item is there to quit it.
    pub fn update_quit_key(&mut self, lang: Lang) {
        let hides = self.is_shown();
        self.quit_key.set(hides, lang);
    }

    pub fn take_actions(&self) -> Vec<Action> {
        self.clicks.lock().unwrap().drain(..).filter_map(|id| action(&id)).collect()
    }
}

/// Use the chosen character in the Dock while the app runs.
pub fn set_dock_icon(pixel: Pixel) {
    let (Some(mtm), Some(png)) = (MainThreadMarker::new(), pixels::png(&pixels::tile(pixel, 512, true))) else {
        return;
    };
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&png)) {
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}

/// Who has Command-Q in the app's own menu. Quitting from the Dock and logging out go another way and
/// always work.
#[derive(Default)]
struct QuitKey {
    set: Option<(bool, Lang)>,
    /// The entry that hides the app; it stands above the one that quits.
    hide: Option<Retained<NSMenuItem>>,
}

impl QuitKey {
    fn set(&mut self, hides: bool, lang: Lang) {
        if self.set == Some((hides, lang)) {
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else { return };
        let menu = NSApplication::sharedApplication(mtm).mainMenu().and_then(|m| m.itemAtIndex(0)?.submenu());
        let Some(menu) = menu else { return };
        let quit = menu.itemArray().iter().find(|i| i.action() == Some(sel!(terminate:)));
        let Some(quit) = quit else { return };
        if let Some(old) = self.hide.take() {
            menu.removeItem(&old);
        }
        quit.setTitle(&NSString::from_str(tr(lang, "DotCrew 종료", "Quit DotCrew")));
        quit.setKeyEquivalent(if hides { ns_string!("") } else { ns_string!("q") });
        if hides {
            let title = NSString::from_str(tr(lang, "창만 닫고 계속 지켜보기", "Close the Window and Keep Watching"));
            // SAFETY: every NSApplication has `hide:`.
            let item = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &title, Some(sel!(hide:)), ns_string!("q")) };
            menu.insertItem_atIndex(&item, menu.indexOfItem(&quit));
            self.hide = Some(item);
        }
        self.set = Some((hides, lang));
    }
}

/// Whether drawing would be for nothing. macOS says so by itself.
pub fn is_hidden() -> bool {
    false
}

/// Only Windows hides icons. On a Mac without room for it nothing can be done here.
pub fn is_tucked_away() -> bool {
    false
}

/// The key that works everywhere was pressed.
pub fn by_key() {
    if !panel::by_key() {
        show_app();
    }
}

/// Hide the app like Cmd-H. The Dock, Spotlight and `open` bring the window back by themselves.
pub fn hide_app() {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).hide(None);
    }
}

pub fn show_app() {
    if let Some(mtm) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        app.unhide(None);
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::Counts;

    #[test]
    fn icons_load() {
        for pixel in Pixel::ALL {
            for dark in [false, true] {
                for lights in [Lights::Inside, Lights::Beside, Lights::Glitter] {
                    assert!(icon(Face { pixel, lights, counts: Counts { waiting: 1, working: 2, sleeping: 1 } }, dark).is_some());
                }
            }
        }
    }
}
