//! The icon in the Windows taskbar. There is no text next to such an icon, so the number of waiting
//! sessions is drawn into it. A right click opens a menu with the sessions.

use crate::card::{Entry, Part, Tone};
use crate::menubar::{action, inks, Action, Face, Model, ID_SHOW};
use crate::pixels::{self, Lights, Pixel};
use crate::services::read_number;
use crate::settings::Lang;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tray_icon::menu::{IconMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::core::BOOL;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetGUIThreadInfo, GetSystemMetrics, KillTimer, SetTimer, SystemParametersInfoW, GUITHREADINFO, GUI_INMENUMODE, GUI_POPUPMENUMODE,
    SM_CXSMICON, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

/// To show and hide the window from anywhere in the program.
static WINDOW: OnceLock<egui::Context> = OnceLock::new();

/// Windows does not tell the app that its window is hidden, so it would go on drawing it.
static HIDDEN: AtomicBool = AtomicBool::new(false);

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

fn may_move() -> bool {
    let mut on = BOOL(1);
    // SAFETY: Windows writes one BOOL.
    let asked = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    asked.is_err() || on.as_bool()
}

/// Whether a menu is open. It must not be replaced then.
fn in_menu() -> bool {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    // SAFETY: the size is set. Zero would be the thread in front.
    let thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
    unsafe { GetGUIThreadInfo(thread, &mut info) }.is_ok() && info.flags.0 & (GUI_INMENUMODE.0 | GUI_POPUPMENUMODE.0) != 0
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

/// One line per entry. "&" would underline the next letter.
fn line(entry: &Entry) -> String {
    let text = match &entry.part {
        // The activity is the same as the text on the side unless the session waits.
        Part::Card { lines, side, .. } => format!("{}  ({side})", lines.iter().take(2).cloned().collect::<Vec<_>>().join(" · ")),
        Part::Limits(gauges) => {
            let one = |g: &crate::card::Gauge| format!("{} {} {}%", g.agent, g.window, g.percent);
            gauges.iter().map(one).collect::<Vec<_>>().join("  ")
        }
        Part::Line { text } | Part::Note { text } | Part::Open { text } | Part::Quit { text } => text.clone(),
    };
    text.replace('&', "&&")
}

/// A pixel in the color of the state. Windows draws emoji in menus without their colors.
fn mark(tone: Tone) -> Option<tray_icon::menu::Icon> {
    let inks = inks(false);
    let [r, g, b] = match tone {
        Tone::Turn => inks.waiting,
        Tone::Failed => [0xB0, 0x2A, 0x5B],
        Tone::Working => inks.working,
        Tone::Sleeping => inks.sleeping,
    };
    let inside = |i: usize| (4..12).contains(&(i % 16)) && (4..12).contains(&(i / 16));
    let rgba = (0..16 * 16).flat_map(|i| if inside(i) { [r, g, b, 255] } else { [0; 4] }).collect();
    tray_icon::menu::Icon::from_rgba(rgba, 16, 16).ok()
}

fn menu(entries: &[Entry]) -> tray_icon::menu::Result<Menu> {
    let menu = Menu::new();
    for e in entries {
        if matches!(e.part, Part::Open { .. } | Part::Limits(_)) {
            menu.append(&PredefinedMenuItem::separator())?;
        }
        if let Part::Card { tone, .. } = &e.part {
            menu.append(&IconMenuItem::with_id(e.id.as_str(), line(e), true, mark(*tone), None))?;
            continue;
        }
        menu.append(&MenuItem::with_id(e.id.as_str(), line(e), !matches!(e.part, Part::Note { .. }), None))?;
    }
    Ok(menu)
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
        let pick = Arc::new(move |id: &str| {
            sink.lock().unwrap().push(id.to_string());
            wake.request_repaint();
        });
        let pick_too = pick.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| pick(e.id.as_ref()))));
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                pick_too(ID_SHOW);
            }
        }));
        MenuBar { shown: None, look: None, clicks }
    }

    pub fn is_shown(&self) -> bool {
        TRAY.with_borrow(|t| t.is_some())
    }

    /// Show this model, or remove the icon with `None`. Call on the main thread.
    pub fn update(&mut self, model: Option<Model>) {
        let Some(m) = &model else {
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
                match TrayIconBuilder::new().with_id("dotcrew").with_menu_on_left_click(false).build() {
                    Ok(item) => *t = Some(Tray { item, frames: vec![], next: 0, timer: 0 }),
                    Err(e) => eprintln!("could not create the taskbar icon: {e}"),
                }
            }
            let Some(tray) = t.as_mut() else { return };
            if self.look != Some(look) {
                tray.draw(look.0, look.1, look.2);
                self.look = Some(look);
            }
            if self.shown == model || in_menu() {
                return;
            }
            match menu(&m.entries) {
                Ok(menu) => tray.item.set_menu(Some(Box::new(menu))),
                Err(e) => eprintln!("could not create the menu: {e}"),
            }
            let _ = tray.item.set_tooltip(Some(if m.title.is_empty() { "DotCrew".into() } else { format!("DotCrew ({})", m.title) }));
            self.shown = model.clone();
        });
    }

    /// Only a Mac has a menu with a key for quitting. Here Alt-F4 closes the window like its button.
    pub fn update_quit_key(&mut self, _: Lang) {}

    pub fn take_actions(&self) -> Vec<Action> {
        self.clicks.lock().unwrap().drain(..).filter_map(|id| action(&id)).collect()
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

    #[test]
    fn a_menu_line_says_who_and_what() {
        let lines = vec!["Fix R&D".into(), "shop".into(), "May I?".into()];
        let card = Entry { id: "x".into(), part: Part::Card { figure: 1, tone: Tone::Turn, lines, side: "2 min".into() } };
        assert_eq!(line(&card), "Fix R&&D · shop  (2 min)");
    }
}
