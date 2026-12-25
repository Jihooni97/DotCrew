//! The card that opens at the icon in the Windows taskbar, with the same content as on a Mac. A menu of
//! Windows has one line of plain text per entry, too little for a title, a project and a state.
//!
//! It is a window of its own that gets a finished picture, so it also opens while the main window is
//! hidden. All of this runs on the main thread, where the icon lives. Calls that change the window can
//! come back into `answer`, so nothing may be borrowed meanwhile.

use crate::ask::CALM;
use crate::menubar::{lets_go_on, stays};
use crate::board::{self, Board, Picture, MARGIN};
use crate::card::{self, Entry, Press};
use std::cell::{Cell, OnceCell, RefCell};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetMonitorInfoW, MonitorFromPoint, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER,
    BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, LoadCursorW, RegisterClassW, SetForegroundWindow, SetWindowTextW, ShowWindow, UpdateLayeredWindow, IDC_ARROW,
    SW_HIDE, SW_SHOW, ULW_ALPHA, WM_ACTIVATE, WM_CLOSE, WM_DISPLAYCHANGE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

/// Room between the card and the taskbar or the edge of the screen, in points.
const AWAY: f64 = 8.0;

#[derive(Default)]
struct Panel {
    entries: RefCell<Vec<Entry>>,
    hot: RefCell<Option<String>>,
    window: OnceCell<HWND>,
    is_open: Cell<bool>,
    closed: Cell<Option<Instant>>,
    /// Where the icon is, in pixels.
    icon: Cell<RECT>,
    scale: Cell<f64>,
    /// When something on it last changed its place.
    moved: Cell<Option<Instant>>,
    /// The last click left the card open and may have changed what stands under the hand of the person.
    stepped: Cell<bool>,
    /// Where the mouse button went down.
    pressed: RefCell<Option<String>>,
    /// Windows was asked to tell when the pointer leaves.
    watched: Cell<bool>,
    board: RefCell<Option<Board>>,
    picked: OnceCell<Box<dyn Fn(&str)>>,
}

thread_local! {
    static PANEL: Panel = Panel::default();
}

/// What to do with the name of a clicked entry.
pub fn on_pick(f: impl Fn(&str) + 'static) {
    PANEL.with(|p| p.picked.set(Box::new(f)).ok());
}

/// Show this from now on, also when the card is open.
pub fn set(entries: &[Entry]) {
    PANEL.with(|p| {
        if *p.entries.borrow() != entries {
            if card::has_moved(&p.entries.borrow(), entries) {
                p.moved.set(Some(Instant::now()));
            }
            *p.entries.borrow_mut() = entries.to_vec();
            if p.is_open.get() {
                p.show();
            }
        }
    });
}

/// Opens the card at the icon, or closes it.
pub fn toggle(icon: RECT) {
    PANEL.with(|p| {
        if p.is_open.get() {
            close();
        } else if p.closed.get().is_none_or(|t| t.elapsed() > Duration::from_millis(400)) {
            // Otherwise this very click has just closed it.
            p.icon.set(icon);
            p.open();
        }
    });
}

/// The key that works everywhere: the first time the card, then whoever waits, and nobody closes it again.
pub fn by_key(icon: RECT) {
    match PANEL.with(|p| card::press(&p.entries.borrow(), p.is_open.get())) {
        Press::Open(first) => PANEL.with(|p| {
            p.icon.set(icon);
            p.open();
            p.mark(first);
        }),
        Press::Go(id) => pick(&id),
        Press::Close => close(),
    }
}

pub fn close() {
    PANEL.with(|p| {
        // First, because hiding the window calls this again.
        if !p.is_open.replace(false) {
            return;
        }
        p.closed.set(Some(Instant::now()));
        p.hot.take();
        p.watched.set(false);
        if let Some(window) = p.window.get() {
            // SAFETY: the window lives as long as the program.
            let _ = unsafe { ShowWindow(*window, SW_HIDE) };
        }
        // The letters take some memory.
        p.board.take();
    });
}

fn pick(id: &str) {
    // This click may have been meant for what stood here a moment ago.
    let (stepped, moved) = PANEL.with(|p| (p.stepped.get(), p.moved.get()));
    if (stepped || lets_go_on(id)) && moved.is_some_and(|t| t.elapsed() < CALM) {
        return;
    }
    // Another question follows, or more can be picked.
    if !stays(id) {
        close();
    }
    PANEL.with(|p| {
        p.stepped.set(stays(id));
        if let Some(f) = p.picked.get() {
            f(id);
        }
    });
}

/// Where the card goes, in pixels: at the icon, on the side of it that has more room, and inside of `work`,
/// the screen without the taskbar. `size` is without the shadow.
fn place(icon: RECT, work: RECT, size: (i32, i32), away: i32) -> (i32, i32) {
    let middle = |a: i32, b: i32| a + (b - a) / 2;
    let x = middle(icon.left, icon.right) - size.0 / 2;
    let below = middle(icon.top, icon.bottom) < middle(work.top, work.bottom);
    let y = if below { icon.bottom.max(work.top) + away } else { icon.top.min(work.bottom) - away - size.1 };
    let inside = |at: i32, low: i32, high: i32, size: i32| at.min(high - away - size).max(low + away);
    (inside(x, work.left, work.right, size.0), inside(y, work.top, work.bottom, size.1))
}

/// The screen with the icon, without the taskbar, and its pixels per point.
fn screen(icon: RECT) -> (RECT, f64) {
    let at = POINT { x: icon.left + (icon.right - icon.left) / 2, y: icon.top + (icon.bottom - icon.top) / 2 };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut dpi, mut same) = (96, 96);
    // SAFETY: Windows writes into variables of the right type; the size is set.
    unsafe {
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(monitor, &mut info);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
    }
    (info.rcWork, f64::from(dpi.max(96)) / 96.0)
}

/// Gives the window its picture, size and place in one step.
fn put(window: HWND, picture: &Picture, at: (i32, i32)) -> windows::core::Result<()> {
    let size = SIZE { cx: picture.w as i32, cy: picture.h as i32 };
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: size.cx,
        // Less than zero: the first row is the top one.
        biHeight: -size.cy,
        biPlanes: 1,
        biBitCount: 32,
        ..Default::default()
    };
    let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    // SAFETY: the bitmap has four bytes for each pixel of the picture, and everything made here is freed here.
    unsafe {
        let canvas = CreateCompatibleDC(None);
        let made = CreateDIBSection(Some(canvas), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let done = made.and_then(|bitmap| {
            let to = std::slice::from_raw_parts_mut(bits.cast::<[u8; 4]>(), picture.w * picture.h);
            for (to, [r, g, b, a]) in to.iter_mut().zip(&picture.rgba) {
                *to = [*b, *g, *r, *a];
            }
            let before = SelectObject(canvas, bitmap.into());
            let at = POINT { x: at.0, y: at.1 };
            let done = UpdateLayeredWindow(window, None, Some(&at), Some(&size), Some(canvas), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(canvas, before);
            let _ = DeleteObject(bitmap.into());
            done
        });
        let _ = DeleteDC(canvas);
        done
    }
}

impl Panel {
    fn window(&self) -> Option<HWND> {
        if self.window.get().is_none() {
            let name = w!("DotCrewCard");
            // SAFETY: the class and its function are there as long as the program.
            let made = unsafe {
                let program = GetModuleHandleW(None).ok()?;
                let class = WNDCLASSW {
                    lpfnWndProc: Some(answer),
                    hInstance: program.into(),
                    hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                    lpszClassName: name,
                    ..Default::default()
                };
                RegisterClassW(&class);
                let style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
                CreateWindowExW(style, name, w!("DotCrew menu"), WS_POPUP, 0, 0, 0, 0, None, None, Some(program.into()), None)
            };
            match made {
                Ok(window) => drop(self.window.set(window)),
                Err(e) => eprintln!("could not create the card: {e}"),
            }
        }
        self.window.get().copied()
    }

    fn open(&self) {
        let Some(window) = self.window() else { return };
        self.is_open.set(true);
        self.moved.set(Some(Instant::now()));
        self.stepped.set(false);
        self.show();
        // SAFETY: plain calls with a window of this thread.
        unsafe {
            let _ = ShowWindow(window, SW_SHOW);
            // Keys go to the card then, and Windows tells when the person clicks elsewhere.
            let _ = SetForegroundWindow(window);
        }
    }

    /// Draws the card and puts it at the icon.
    fn show(&self) {
        let Some(window) = self.window() else { return };
        let (entries, hot) = (self.entries.borrow().clone(), self.hot.borrow().clone());
        let (work, mut scale) = screen(self.icon.get());
        let (w, h) = board::size(&entries);
        let (w, h) = (w - 2.0 * MARGIN, h - 2.0 * MARGIN);
        // Many sessions on a small screen: rather smaller than cut off.
        scale = scale.min(f64::from(work.bottom - work.top) / (h + 2.0 * AWAY)).max(0.5);
        let pixels = |points: f64| (points * scale).round() as i32;
        let (x, y) = place(self.icon.get(), work, (pixels(w), pixels(h)), pixels(AWAY));
        let picture = self.board.borrow_mut().get_or_insert_with(Board::new).draw(&entries, hot.as_deref(), scale as f32);
        self.scale.set(scale);
        if let Err(e) = put(window, &picture, (x - pixels(MARGIN), y - pixels(MARGIN))) {
            eprintln!("could not draw the card: {e}");
        }
    }

    fn mark(&self, id: Option<String>) {
        if !self.is_open.get() || *self.hot.borrow() == id {
            return;
        }
        let text = id.as_ref().and_then(|id| self.entries.borrow().iter().find(|e| e.id == *id).map(|e| card::spoken(&e.part)));
        *self.hot.borrow_mut() = id;
        if let Some(window) = self.window() {
            // The name of the window is what a screen reader can tell about it.
            // SAFETY: a plain call with a window of this thread.
            let _ = unsafe { SetWindowTextW(window, &HSTRING::from(text.as_deref().unwrap_or("DotCrew menu"))) };
        }
        self.show();
    }

    /// The entry at a place that Windows gives with a message.
    fn at(&self, l: LPARAM) -> Option<String> {
        let part = |shift: isize| f64::from((l.0 >> shift) as i16) / self.scale.get();
        board::at(&self.entries.borrow(), part(0), part(16)).map(str::to_string)
    }

    fn key(&self, key: u16) {
        let step = |by| {
            let next = card::step(&self.entries.borrow(), self.hot.borrow().as_deref(), by);
            if next.is_some() {
                self.mark(next);
            }
        };
        match key {
            k if k == VK_ESCAPE.0 => close(),
            k if k == VK_DOWN.0 || k == VK_TAB.0 => step(1),
            k if k == VK_UP.0 => step(-1),
            k if k == VK_RETURN.0 || k == VK_SPACE.0 => {
                let hot = self.hot.borrow().clone();
                if let Some(id) = hot {
                    pick(&id);
                }
            }
            _ => {}
        }
    }
}

/// Everything Windows tells the card.
unsafe extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let known = PANEL.try_with(|p| {
        match message {
            WM_MOUSEMOVE => {
                if !p.watched.replace(true) {
                    let mut leave =
                        TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, ..Default::default() };
                    // SAFETY: the size is set, and the window is this one.
                    let _ = unsafe { TrackMouseEvent(&mut leave) };
                }
                p.mark(p.at(l));
            }
            WM_MOUSELEAVE => {
                p.watched.set(false);
                p.mark(None);
            }
            WM_LBUTTONDOWN => drop(p.pressed.replace(p.at(l))),
            WM_LBUTTONUP => {
                if let Some(id) = p.at(l).filter(|id| p.pressed.take().as_ref() == Some(id)) {
                    pick(&id);
                }
            }
            WM_KEYDOWN => p.key(w.0 as u16),
            // Zero: another window is in front now.
            WM_ACTIVATE if w.0 & 0xFFFF == 0 => close(),
            WM_CLOSE | WM_DISPLAYCHANGE => close(),
            _ => return false,
        }
        true
    });
    if known.unwrap_or(false) {
        return LRESULT(0);
    }
    // SAFETY: passes on what Windows has given.
    unsafe { DefWindowProcW(window, message, w, l) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_stays_on_the_screen() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let size = (340, 500);
        // The taskbar at the bottom, with the icon near the corner and further to the left.
        assert_eq!(place(r(1800, 1045, 1824, 1069), r(0, 0, 1920, 1032), size, 8), (1572, 524));
        assert_eq!(place(r(1000, 1045, 1024, 1069), r(0, 0, 1920, 1032), size, 8), (842, 524));
        // At the top, on the left side, and on a second screen to the left.
        assert_eq!(place(r(1800, 8, 1824, 32), r(0, 40, 1920, 1080), size, 8), (1572, 48));
        assert_eq!(place(r(10, 1000, 34, 1024), r(48, 0, 1920, 1080), size, 8), (56, 492));
        assert_eq!(place(r(-100, 1045, -76, 1069), r(-1920, 0, 0, 1032), size, 8), (-348, 524));
        // Among the hidden icons, which stand above the taskbar.
        assert_eq!(place(r(1700, 960, 1724, 984), r(0, 0, 1920, 1032), size, 8), (1542, 452));
    }
}
