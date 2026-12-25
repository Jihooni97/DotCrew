//! The icon in the Windows taskbar. There is no text next to such an icon, so the number of waiting
//! sessions is drawn into it. A left click shows the window, a right click the card.

use super::panel;
use crate::menubar::{action, inks, Action, Face, Model, ID_SHOW};
use crate::pixels::{self, Lights, Pixel};
use crate::services::{keys_below, read_number, read_text};
use crate::settings::Lang;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, KillTimer, SetTimer, SystemParametersInfoW, SM_CXSMICON, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

/// To show and hide the window from anywhere in the program.
static WINDOW: OnceLock<egui::Context> = OnceLock::new();

/// Windows does not tell the app that its window is hidden, so it would go on drawing it.
static HIDDEN: AtomicBool = AtomicBool::new(false);
static QUIT: AtomicBool = AtomicBool::new(false);

struct Tray {
    item: TrayIcon,
    frames: Vec<Icon>,
    next: usize,
    timer: usize,
}

thread_local! {
    /// The icon lives on the main thread, where also its timer runs.
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

fn icon(face: Face, dark: bool, size: usize, frame: Option<usize>) -> Option<Icon> {
    let img = pixels::tray(face.pixel, face.lights, face.counts, inks(dark), dark, frame, size);
    Icon::from_rgba(img.rgba, img.w as u32, img.h as u32).ok()
}

/// The taskbar can be light although the app is dark.
fn is_dark() -> bool {
    read_number(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "SystemUsesLightTheme") != Some(1)
}

/// The size of the icon in pixels; it follows the scale of the screen.
fn size() -> usize {
    // SAFETY: a plain call.
    unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as usize
}

/// Whether the icon may be behind the "^" next to the clock. Windows 11 writes down which icons the person has
/// taken out; Windows 10 does not tell.
pub fn is_tucked_away() -> bool {
    const ICONS: &str = r"Control Panel\NotifyIconSettings";
    let Ok(own) = std::env::current_exe() else { return true };
    let own = own.to_string_lossy().to_lowercase();
    // The path can start with the number of a folder that Windows knows, such as "{6D809377-...}\DotCrew".
    let last = own.rsplit('\\').take(2).collect::<Vec<_>>();
    !keys_below(ICONS).iter().map(|k| format!(r"{ICONS}\{k}")).any(|k| {
        let is_own = read_text(&k, "ExecutablePath").is_some_and(|p| p.to_lowercase().rsplit('\\').take(2).eq(last.iter().copied()));
        is_own && read_number(&k, "IsPromoted") == Some(1)
    })
}

/// Whether the person wants to see things move.
pub fn may_move() -> bool {
    let mut on = BOOL(1);
    // SAFETY: Windows writes one BOOL.
    let asked = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    asked.is_err() || on.as_bool()
}

/// The next picture of the glittering icon. Windows calls this on the main thread, also while the window is hidden.
unsafe extern "system" fn step(_: HWND, _: u32, _: usize, _: u32) {
    TRAY.with(|t| {
        let Ok(mut tray) = t.try_borrow_mut() else { return };
        let Some(tray) = tray.as_mut().filter(|t| !t.frames.is_empty()) else { return };
        let _ = tray.item.set_icon(tray.frames.get(tray.next % tray.frames.len()).cloned());
        tray.next += 1;
    });
}

impl Tray {
    fn draw(&mut self, face: Face, dark: bool, size: usize) {
        self.stop();
        if let Err(e) = self.item.set_icon(icon(face, dark, size, None)) {
            eprintln!("could not set the taskbar icon: {e}");
        }
        if face.lights == Lights::Glitter && face.counts.working > 0 && may_move() {
            self.frames = (0..pixels::FRAMES).filter_map(|f| icon(face, dark, size, Some(f))).collect();
            let every = pixels::speed(face.counts.working) * 1000.0;
            // SAFETY: `step` is there as long as the program.
            self.timer = unsafe { SetTimer(None, 0, every as u32, Some(step)) };
        }
    }

    fn stop(&mut self) {
        if self.timer != 0 {
            // SAFETY: the timer was started by this thread.
            let _ = unsafe { KillTimer(None, self.timer) };
        }
        (self.timer, self.next) = (0, 0);
        self.frames.clear();
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.stop();
    }
}

pub struct MenuBar {
    shown: Option<Model>,
    /// The icon on screen, and the taskbar it was drawn for.
    look: Option<(Face, bool, usize)>,
    clicks: Arc<Mutex<Vec<String>>>,
}

impl MenuBar {
    pub fn new(ctx: &egui::Context) -> Self {
        let _ = WINDOW.set(ctx.clone());
        let clicks: Arc<Mutex<Vec<String>>> = Default::default();
        let (sink, wake) = (clicks.clone(), ctx.clone());
        let pick = move |id: &str| {
            sink.lock().unwrap().push(id.to_string());
            wake.request_repaint();
        };
        panel::on_pick(pick.clone());
        // Called on the main thread, where the icon lives.
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| match e {
            TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => pick(ID_SHOW),
            TrayIconEvent::Click { button: MouseButton::Right, button_state: MouseButtonState::Up, rect, .. } => {
                let (left, top) = (rect.position.x as i32, rect.position.y as i32);
                panel::toggle(RECT { left, top, right: left + rect.size.width as i32, bottom: top + rect.size.height as i32 });
            }
            _ => {}
        }));
        MenuBar { shown: None, look: None, clicks }
    }

    pub fn is_shown(&self) -> bool {
        TRAY.with_borrow(|t| t.is_some())
    }

    /// Show this model, or remove the icon with `None`. Call on the main thread.
    pub fn update(&mut self, model: Option<Model>) {
        let Some(m) = &model else {
            panel::close();
            TRAY.set(None);
            (self.shown, self.look) = (None, None);
            return;
        };
        let look = (m.face, is_dark(), size());
        if self.look == Some(look) && self.shown == model {
            return;
        }
        TRAY.with_borrow_mut(|t| {
            if t.is_none() {
                match TrayIconBuilder::new().with_id("dotcrew").build() {
                    Ok(item) => *t = Some(Tray { item, frames: vec![], next: 0, timer: 0 }),
                    Err(e) => eprintln!("could not create the taskbar icon: {e}"),
                }
            }
            let Some(tray) = t.as_mut() else { return };
            if self.look != Some(look) {
                tray.draw(look.0, look.1, look.2);
                self.look = Some(look);
            }
            if self.shown == model {
                return;
            }
            panel::set(&m.entries);
            let _ = tray.item.set_tooltip(Some(if m.title.is_empty() { "DotCrew".into() } else { format!("DotCrew ({})", m.title) }));
            self.shown = model.clone();
        });
    }

    /// Only a Mac has a menu with a key for quitting. Here Alt-F4 closes the window like its button.
    pub fn update_quit_key(&mut self, _: Lang) {}

    pub fn take_actions(&self) -> Vec<Action> {
        let asked = QUIT.swap(false, Ordering::Relaxed).then_some(Action::Quit);
        self.clicks.lock().unwrap().drain(..).filter_map(|id| action(&id)).chain(asked).collect()
    }
}

/// Use the chosen character for the window and in the taskbar.
pub fn set_dock_icon(pixel: Pixel) {
    if let Some(ctx) = WINDOW.get() {
        let img = pixels::tile(pixel, 256, false);
        let icon = egui::IconData { rgba: img.rgba, width: img.w as u32, height: img.h as u32 };
        ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(Arc::new(icon))));
    }
}

pub fn is_hidden() -> bool {
    HIDDEN.load(Ordering::Relaxed)
}

pub fn hide_app() {
    if let Some(ctx) = WINDOW.get() {
        HIDDEN.store(true, Ordering::Relaxed);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }
}

/// The key that works everywhere was pressed.
pub fn by_key() {
    let at = TRAY.with(|t| t.try_borrow().ok()?.as_ref()?.item.rect());
    match at {
        Some(rect) => {
            let (left, top) = (rect.position.x as i32, rect.position.y as i32);
            panel::by_key(RECT { left, top, right: left + rect.size.width as i32, bottom: top + rect.size.height as i32 });
        }
        None => show_app(),
    }
}

/// Like "Quit" on the card. For the setup program, from another thread.
pub fn quit_app() {
    QUIT.store(true, Ordering::Relaxed);
    if let Some(ctx) = WINDOW.get() {
        ctx.request_repaint();
    }
}

pub fn show_app() {
    if let Some(ctx) = WINDOW.get() {
        HIDDEN.store(false, Ordering::Relaxed);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }
}

/// The icon in every size and on both taskbars, below each other.
pub fn picture() -> Option<Vec<u8>> {
    let face = crate::menubar::current().face;
    pixels::png(&pixels::tray_sheet(face.pixel, &[(Lights::Inside, face.counts), (Lights::Glitter, face.counts)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_becomes_an_icon() {
        let counts = crate::pixels::Counts { waiting: 1, working: 2, sleeping: 1 };
        for pixel in Pixel::ALL {
            for lights in [Lights::Inside, Lights::Beside, Lights::Glitter] {
                for (dark, frame) in [(true, None), (false, None), (true, Some(3))] {
                    assert!(icon(Face { pixel, lights, counts }, dark, size(), frame).is_some());
                }
            }
        }
    }
}
