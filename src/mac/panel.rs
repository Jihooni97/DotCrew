//! The card that opens under the menu bar item. Drawn by ourselves: a menu of macOS has one line of
//! plain text per entry, too little for a title, a project and a state.
//!
//! It does not bring the app to the front and also opens while the main window is hidden.

use crate::card::{self, Press, gauge_color, gauge_top, inks, pose, spoken, Entry, Part, Tone, CELLS, EDGE, QUOTE_LINE, QUOTE_SIZE, BOX, STEP, FIGURE, INNER, LAST, LINE, RULE, WIDTH};
use crate::ask::CALM;
use crate::crew::{self, Pose};
use crate::theme::{hues, rgb};
use egui::Color32;
use crate::menubar::{lets_go_on, stays};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{define_class, msg_send, sel, AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityButtonRole, NSAccessibilityStaticTextRole, NSBackingStoreType, NSBezierPath, NSBitmapImageFileType,
    NSBitmapImageRep, NSColor, NSDeviceRGBColorSpace, NSEvent, NSEventMask, NSFont, NSFontAttributeName, NSFontWeightMedium,
    NSFontWeightRegular, NSFontWeightSemibold, NSForegroundColorAttributeName, NSLineBreakMode, NSMutableParagraphStyle, NSPanel,
    NSParagraphStyleAttributeName, NSStatusBarButton, NSStringDrawing, NSTextAlignment, NSTrackingArea, NSTrackingAreaOptions, NSView,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};
use std::cell::{Cell, OnceCell, RefCell};
use std::ptr::NonNull;
use std::time::{Duration, Instant};

/// Where everything goes, from the top, and how high the whole is.
fn layout(entries: &[Entry]) -> (Vec<NSRect>, f64) {
    let (areas, high) = card::layout(entries);
    (areas.into_iter().map(|a| rect(a.x, a.y, a.w, a.h)).collect(), high)
}

fn color(c: Color32) -> Retained<NSColor> {
    let [r, g, b] = [c.r(), c.g(), c.b()].map(|part| f64::from(part) / 255.0);
    NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0)
}

fn fill(r: NSRect, radius: f64, c: Color32) {
    color(c).setFill();
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, radius, radius).fill();
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

#[derive(Clone, Copy)]
enum Weight {
    Regular,
    Medium,
    Bold,
}

/// One line of text, cut with "…" where it does not fit. Returns the width it would like to have.
fn text(s: &str, r: NSRect, size: f64, weight: Weight, c: Color32, right: bool) -> f64 {
    // SAFETY: plain constants of AppKit.
    let weight = unsafe {
        match weight {
            Weight::Regular => NSFontWeightRegular,
            Weight::Medium => NSFontWeightMedium,
            Weight::Bold => NSFontWeightSemibold,
        }
    };
    let font = NSFont::monospacedDigitSystemFontOfSize_weight(size, weight);
    let style = NSMutableParagraphStyle::new();
    style.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    style.setAlignment(if right { NSTextAlignment::Right } else { NSTextAlignment::Left });
    let color = color(c);
    let s = NSString::from_str(s);
    // SAFETY: each name gets a value of the type it asks for.
    unsafe {
        let names = [NSFontAttributeName, NSForegroundColorAttributeName, NSParagraphStyleAttributeName];
        let values: [&AnyObject; 3] = [font.as_ref(), color.as_ref(), style.as_ref()];
        let attributes = NSDictionary::from_slices(&names, &values);
        let wanted = s.sizeWithAttributes(Some(&attributes));
        if r.size.width > 0.0 {
            let y = r.origin.y + (r.size.height - wanted.height) / 2.0;
            s.drawInRect_withAttributes(rect(r.origin.x, y, r.size.width, wanted.height), Some(&attributes));
        }
        wanted.width.ceil()
    }
}

/// One line of a command. Never cut: the lines were made to fit.
fn code(s: &str, x: f64, y: f64) {
    // SAFETY: a plain constant of AppKit.
    let font = NSFont::monospacedSystemFontOfSize_weight(QUOTE_SIZE, unsafe { NSFontWeightRegular });
    let color = color(hues().text);
    let s = NSString::from_str(s);
    // SAFETY: each name gets a value of the type it asks for.
    unsafe {
        let values: [&AnyObject; 2] = [font.as_ref(), color.as_ref()];
        let attributes = NSDictionary::from_slices(&[NSFontAttributeName, NSForegroundColorAttributeName], &values);
        s.drawAtPoint_withAttributes(NSPoint::new(x, y), Some(&attributes));
    }
}

fn width_of(s: &str, size: f64, weight: Weight) -> f64 {
    text(s, rect(0.0, 0.0, 0.0, 0.0), size, weight, Color32::BLACK, false)
}

fn draw_figure(number: u32, pose: Pose, x: f64, y: f64, behind: Color32) {
    const CELL: f64 = 3.0;
    let (w, h) = pose.size();
    let (left, top) = (x + ((FIGURE - w as f64 * CELL) / 2.0).floor(), y + ((FIGURE - h as f64 * CELL) / 2.0).floor());
    for (cx, cy, c) in crew::figure(number).cells(pose, behind) {
        color(rgb(c)).setFill();
        NSBezierPath::fillRect(rect(left + f64::from(cx) * CELL, top + f64::from(cy) * CELL, CELL, CELL));
    }
}

fn draw(part: &Part, size: NSSize, hot: bool) {
    let (w, h) = (size.width, size.height);
    let all = rect(0.0, 0.0, w, h);
    let marked = |c: Color32| {
        if hot {
            fill(all, 8.0, c);
        }
    };
    match part {
        Part::Card { figure, tone, lines, side } => {
            let (ink, state) = inks(*tone);
            marked(hues().card_hi);
            draw_figure(*figure, pose(*tone), INNER, ((h - FIGURE) / 2.0).floor(), if hot { hues().card_hi } else { hues().bg });
            let left = INNER + FIGURE + 10.0;
            let weight = if *tone == Tone::Turn { Weight::Bold } else { Weight::Medium };
            let mut side_width = width_of(side, 12.0, weight).min(w * 0.42);
            let mut edge = w - INNER;
            if *tone == Tone::Turn {
                fill(rect(edge - side_width - 16.0, ((h - 22.0) / 2.0).floor(), side_width + 16.0, 22.0), 5.0, hues().fire);
                edge -= 8.0;
            }
            text(side, rect(edge - side_width, 0.0, side_width, h), 12.0, weight, state, true);
            side_width += 2.0 * (w - INNER - edge);
            let room = w - INNER - side_width - 10.0 - left;
            let mut y = (h - LINE * lines.len() as f64) / 2.0;
            for (i, line) in lines.iter().enumerate() {
                let (size, weight, c) = match i {
                    0 => (13.5, Weight::Bold, ink),
                    _ => (12.0, Weight::Regular, if *tone == Tone::Sleeping { hues().faint } else { hues().dim }),
                };
                text(line, rect(left, y, room, LINE), size, weight, c, false);
                y += LINE;
            }
        }
        Part::Quote { lines } => {
            fill(all, 6.0, hues().card);
            for (i, line) in lines.iter().enumerate() {
                code(line, 8.0, 6.0 + i as f64 * QUOTE_LINE);
            }
        }
        Part::Deny { text: t } | Part::Look { text: t } => {
            fill(all, 6.0, if hot { hues().border } else { hues().card_hi });
            let wide = width_of(t, 12.5, Weight::Bold);
            text(t, rect(((w - wide) / 2.0).max(0.0), 0.0, wide.min(w), h), 12.5, Weight::Bold, hues().text, false);
        }
        Part::Steps { at, of, text: t } => {
            for i in 0..*of {
                fill(rect(i as f64 * (STEP + 4.0), ((h - STEP) / 2.0).floor(), STEP, STEP), 1.5, if i <= *at { hues().accent } else { hues().track });
            }
            let left = *of as f64 * (STEP + 4.0) + 6.0;
            text(t, rect(left, 0.0, w - left, h), 12.0, Weight::Medium, hues().dim, false);
        }
        Part::Pick { text: t, more, many, on } => {
            fill(all, 6.0, if hot { hues().border } else { hues().card_hi });
            let mut left = INNER;
            if *many || *on {
                let y = ((h - BOX) / 2.0).floor();
                fill(rect(left, y, BOX, BOX), 2.5, if *on { hues().accent } else { hues().faint });
                if !on {
                    fill(rect(left + 1.5, y + 1.5, BOX - 3.0, BOX - 3.0), 1.5, hues().bg);
                }
                left += BOX + 9.0;
            }
            let line = |y: f64, h: f64| rect(left, y, w - left - INNER, h);
            text(t, if more.is_empty() { line(0.0, h) } else { line(5.0, LINE) }, 12.5, Weight::Bold, hues().text, false);
            if !more.is_empty() {
                text(more, line(21.0, LINE), 11.5, Weight::Regular, hues().dim, false);
            }
        }
        Part::Allow { text: t, ready } => {
            fill(all, 6.0, if !ready { hues().track } else if hot { hues().text } else { hues().accent });
            let wide = width_of(t, 12.5, Weight::Bold);
            text(t, rect(((w - wide) / 2.0).max(0.0), 0.0, wide.min(w), h), 12.5, Weight::Bold, if *ready { hues().on_bright } else { hues().faint }, false);
        }
        Part::Line { text: t } => {
            marked(hues().card_hi);
            text(t, rect(INNER, 0.0, w - 2.0 * INNER, h), 12.5, Weight::Medium, hues().dim, false);
        }
        Part::Note { text: t } => {
            text(t, rect(INNER, 0.0, w - 2.0 * INNER, h), 13.0, Weight::Regular, hues().dim, false);
        }
        Part::Limits(gauges) => {
            marked(hues().card);
            for (i, g) in gauges.iter().enumerate() {
                let y = 7.0 + gauge_top(gauges, i);
                if i == 0 || gauges[i - 1].agent != g.agent {
                    text(g.agent, rect(INNER, y, 56.0, 20.0), 12.5, Weight::Bold, hues().text, false);
                }
                text(&g.window, rect(INNER + 58.0, y, 48.0, 20.0), 12.0, Weight::Regular, hues().dim, false);
                let c = gauge_color(g.percent);
                let from = INNER + 108.0;
                let step = ((w - INNER - 44.0 - from) / CELLS as f64).floor();
                let lit = (g.percent as usize * CELLS).div_ceil(100);
                for k in 0..CELLS {
                    fill(rect(from + k as f64 * step, y + 6.0, step - 3.0, 8.0), 2.0, if k < lit { c } else { hues().track });
                }
                text(&format!("{}%", g.percent), rect(w - INNER - 40.0, y, 40.0, 20.0), 12.5, Weight::Bold, hues().text, true);
            }
        }
        Part::Open { text: t } => {
            marked(hues().card_hi);
            text(t, rect(INNER, 0.0, w - 2.0 * INNER, h), 13.0, Weight::Bold, hues().text, false);
        }
        Part::Quit { text: t } => {
            marked(hues().card_hi);
            text(t, rect(INNER, 0.0, w - 2.0 * INNER, h), 13.0, Weight::Regular, hues().dim, true);
        }
    }
}

struct Seen {
    entry: Entry,
    hot: Cell<bool>,
}

define_class!(
    // SAFETY: NSView may be subclassed, and nothing here breaks its rules.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "DotCrewPart"]
    #[ivars = Seen]
    struct PartView;

    unsafe impl NSObjectProtocol for PartView {}

    impl PartView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let v = self.ivars();
            draw(&v.entry.part, self.bounds().size, v.hot.get());
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            with(|p| p.mark(Some(&self.ivars().entry.id)));
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            if self.ivars().hot.get() {
                with(|p| p.mark(None));
            }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {}

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let at = self.convertPoint_fromView(event.locationInWindow(), None);
            let s = self.bounds().size;
            if at.x >= 0.0 && at.y >= 0.0 && at.x <= s.width && at.y <= s.height {
                pick(&self.ivars().entry.id);
            }
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn press(&self) -> bool {
            pick(&self.ivars().entry.id);
            true
        }
    }
);

impl PartView {
    fn new(mtm: MainThreadMarker, entry: Entry, frame: NSRect, hot: bool) -> Retained<Self> {
        let clicks = !entry.id.is_empty();
        let label = NSString::from_str(&spoken(&entry.part));
        let this = Self::alloc(mtm).set_ivars(Seen { entry, hot: Cell::new(hot) });
        // SAFETY: the initializer of NSView.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setAccessibilityElement(true);
        this.setAccessibilityLabel(Some(&label));
        // SAFETY: plain constants of AppKit.
        this.setAccessibilityRole(Some(unsafe { if clicks { NSAccessibilityButtonRole } else { NSAccessibilityStaticTextRole } }));
        if clicks {
            let options = NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect;
            // SAFETY: the view owns the area, so it lives at least as long.
            let area = unsafe {
                NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), rect(0.0, 0.0, 0.0, 0.0), options, Some(&this), None)
            };
            this.addTrackingArea(&area);
        }
        this
    }
}

define_class!(
    // SAFETY: as above.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "DotCrewBoard"]
    struct Board;

    unsafe impl NSObjectProtocol for Board {}

    impl Board {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let s = self.bounds().size;
            fill(rect(0.0, 0.0, s.width, s.height), 14.0, hues().border);
            fill(rect(1.0, 1.0, s.width - 2.0, s.height - 2.0), 13.0, hues().bg);
            // The rule above "open" and "quit", which are always the last line.
            fill(rect(EDGE + INNER, s.height - EDGE - LAST - RULE, s.width - 2.0 * (EDGE + INNER), 1.0), 0.0, hues().border);
        }
    }
);

/// The background with all parts on it. `hot` is the part under the pointer or chosen with the keys.
fn board(mtm: MainThreadMarker, entries: &[Entry], hot: Option<&str>) -> (Retained<Board>, Vec<Retained<PartView>>) {
    let (places, high) = layout(entries);
    // SAFETY: the initializer of NSView.
    let board: Retained<Board> = unsafe { msg_send![Board::alloc(mtm), initWithFrame: rect(0.0, 0.0, WIDTH, high)] };
    let parts: Vec<_> = entries
        .iter()
        .zip(places)
        .map(|(e, r)| PartView::new(mtm, e.clone(), r, !e.id.is_empty() && hot == Some(e.id.as_str())))
        .collect();
    parts.iter().for_each(|p| board.addSubview(p));
    (board, parts)
}

/// The card as a PNG picture, to look at it without opening it.
pub fn picture(entries: &[Entry]) -> Option<Vec<u8>> {
    let mtm = MainThreadMarker::new()?;
    let (board, _parts) = board(mtm, entries, None);
    let size = board.bounds().size;
    // SAFETY: AppKit makes room for the pixels itself.
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), size.width as isize * 2, size.height as isize * 2, 8, 4, true, false,
            NSDeviceRGBColorSpace, 0, 0,
        )
    }?;
    rep.setSize(size);
    board.cacheDisplayInRect_toBitmapImageRep(board.bounds(), &rep);
    // SAFETY: no properties, so none of a wrong type.
    let png = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?;
    Some(png.to_vec())
}

define_class!(
    // SAFETY: NSPanel may be subclassed, and nothing here breaks its rules.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "DotCrewPanel"]
    struct Window;

    unsafe impl NSObjectProtocol for Window {}

    impl Window {
        /// Without a title bar a window gets no keys unless it says so.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }

        #[unsafe(method(resignKeyWindow))]
        fn resign_key(&self) {
            // SAFETY: NSWindow has this method.
            let _: () = unsafe { msg_send![super(self), resignKeyWindow] };
            close();
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            match event.keyCode() {
                53 => close(),
                125 => drop(with(|p| p.step(1))),
                126 => drop(with(|p| p.step(-1))),
                36 | 49 | 76 => {
                    let id = with(|p| p.hot.borrow().clone()).flatten();
                    if let Some(id) = id {
                        pick(&id);
                    }
                }
                _ => {}
            }
        }

        /// VoiceOver presses the menu bar item itself; the mouse goes through `TrayIconEvent`.
        #[unsafe(method(toggleCard:))]
        fn toggle_card(&self, _sender: Option<&AnyObject>) {
            toggle();
        }
    }
);

#[derive(Default)]
struct Panel {
    entries: RefCell<Vec<Entry>>,
    window: OnceCell<Retained<Window>>,
    parts: RefCell<Vec<Retained<PartView>>>,
    hot: RefCell<Option<String>>,
    button: RefCell<Option<Retained<NSStatusBarButton>>>,
    is_open: Cell<bool>,
    /// Tells about clicks outside while the card is open.
    monitor: RefCell<Option<Retained<AnyObject>>>,
    closed: Cell<Option<Instant>>,
    /// When something on it last changed its place.
    moved: Cell<Option<Instant>>,
    /// The last click left the card open and may have changed what stands under the hand of the person.
    stepped: Cell<bool>,
    picked: OnceCell<Box<dyn Fn(&str)>>,
}

thread_local! {
    static PANEL: Panel = Panel::default();
}

fn with<R>(f: impl FnOnce(&Panel) -> R) -> Option<R> {
    PANEL.try_with(f).ok()
}

/// What to do with the name of a clicked part.
pub fn on_pick(f: impl Fn(&str) + 'static) {
    with(|p| p.picked.set(Box::new(f)).ok());
}

/// The menu bar item the card belongs to.
pub fn attach(button: Option<Retained<NSStatusBarButton>>) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    if button.is_none() {
        close();
    }
    with(|p| {
        if let Some(b) = &button {
            let window: &AnyObject = p.window(mtm).as_ref();
            // SAFETY: the window has this method and lives as long as the app.
            unsafe {
                b.setTarget(Some(window));
                b.setAction(Some(sel!(toggleCard:)));
            }
        }
        *p.button.borrow_mut() = button;
    });
}

/// Show this from now on, also when the card is open.
pub fn set(entries: &[Entry]) {
    with(|p| {
        if *p.entries.borrow() != entries {
            if card::has_moved(&p.entries.borrow(), entries) {
                p.moved.set(Some(Instant::now()));
            }
            *p.entries.borrow_mut() = entries.to_vec();
            if p.is_open.get() {
                p.fill();
            }
        }
    });
}

fn pick(id: &str) {
    if id.is_empty() {
        return;
    }
    // This click may have been meant for what stood here a moment ago.
    let stepped = with(|p| p.stepped.get()).unwrap_or_default();
    if (stepped || lets_go_on(id)) && with(|p| p.moved.get()).flatten().is_some_and(|t| t.elapsed() < CALM) {
        return;
    }
    let id = id.to_string();
    // Another question follows, or more can be picked.
    if !stays(&id) {
        close();
    }
    with(|p| {
        p.stepped.set(stays(&id));
        if let Some(f) = p.picked.get() {
            f(&id);
        }
    });
}

pub fn close() {
    with(|p| {
        // First, because closing makes the window call this again.
        if !p.is_open.replace(false) {
            return;
        }
        p.closed.set(Some(Instant::now()));
        if let Some(m) = p.monitor.take() {
            // SAFETY: it came from `addGlobalMonitor…`.
            unsafe { NSEvent::removeMonitor(&m) };
        }
        if let Some(b) = &*p.button.borrow() {
            b.highlight(false);
        }
        p.window.get().unwrap().orderOut(None);
        p.hot.take();
    });
}

pub fn toggle() {
    with(|p| {
        if p.is_open.get() {
            close();
        } else if p.closed.get().is_none_or(|t| t.elapsed() > Duration::from_millis(250)) {
            // Otherwise this very click has just closed it.
            p.open();
        }
    });
}

/// The key that works everywhere: the first time the card, then whoever waits, and nobody closes it again.
/// `false` without a menu bar item.
pub fn by_key() -> bool {
    if with(|p| p.button.borrow().is_none()).unwrap_or(true) {
        return false;
    }
    match with(|p| card::press(&p.entries.borrow(), p.is_open.get())) {
        Some(Press::Open(first)) => drop(with(|p| {
            p.open();
            p.mark(first.as_deref());
        })),
        Some(Press::Go(id)) => pick(&id),
        Some(Press::Close) | None => close(),
    }
    true
}

/// The mouse button went up on the item, which takes the item's highlight away.
pub fn keep_highlight() {
    with(|p| {
        if let Some(b) = p.button.borrow().as_ref().filter(|_| p.is_open.get()) {
            b.highlight(true);
        }
    });
}

/// For DOTCREW_TRAY_INFO=1.
pub fn describe() -> String {
    with(|p| {
        p.window.get().map(|w| {
            let f = w.frame();
            format!("card open {} key {} parts {} at {},{} size {}x{}", w.isVisible(), w.isKeyWindow(), p.parts.borrow().len(), f.origin.x, f.origin.y, f.size.width, f.size.height)
        })
    })
    .flatten()
    .unwrap_or_default()
}

impl Panel {
    fn window(&self, mtm: MainThreadMarker) -> &Retained<Window> {
        self.window.get_or_init(|| {
            // SAFETY: the initializer of NSWindow.
            let w: Retained<Window> = unsafe {
                msg_send![
                    Window::alloc(mtm),
                    initWithContentRect: rect(0.0, 0.0, WIDTH, 100.0),
                    styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                    backing: NSBackingStoreType::Buffered,
                    defer: true,
                ]
            };
            // SAFETY: it is kept here, so closing must not free it.
            unsafe { w.setReleasedWhenClosed(false) };
            w.setOpaque(false);
            w.setBackgroundColor(Some(&NSColor::clearColor()));
            w.setHasShadow(true);
            // Above all windows, like a menu, and there even while the app is hidden.
            w.setLevel(101);
            w.setHidesOnDeactivate(false);
            w.setCanHide(false);
            w.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::Transient,
            );
            w.setTitle(&NSString::from_str("DotCrew"));
            w
        })
    }

    /// Build the content anew and put the card under the item.
    fn fill(&self) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let (board, parts) = board(mtm, &self.entries.borrow(), self.hot.borrow().as_deref());
        let size = board.frame().size;
        let item = self.button.borrow().as_ref().and_then(|b| b.window());
        let window = self.window(mtm);
        window.setContentView(Some(&board));
        *self.parts.borrow_mut() = parts;
        if let Some(item) = item {
            let at = item.frame();
            let mut x = at.origin.x;
            if let Some(screen) = item.screen().map(|s| s.visibleFrame()) {
                x = x.min(screen.origin.x + screen.size.width - size.width - 8.0).max(screen.origin.x + 8.0);
            }
            window.setFrame_display(rect(x, at.origin.y - size.height - 5.0, size.width, size.height), true);
        }
        window.invalidateShadow();
    }

    fn open(&self) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        self.fill();
        // Clicks into other programs; our own windows take the keys away instead.
        let away = RcBlock::new(|_: NonNull<NSEvent>| close());
        let clicks = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
        *self.monitor.borrow_mut() = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(clicks, &away);
        self.is_open.set(true);
        self.moved.set(Some(Instant::now()));
        self.stepped.set(false);
        self.window(mtm).makeKeyAndOrderFront(None);
        if let Some(b) = &*self.button.borrow() {
            b.highlight(true);
        }
    }

    fn mark(&self, id: Option<&str>) {
        *self.hot.borrow_mut() = id.filter(|i| !i.is_empty()).map(str::to_string);
        for p in self.parts.borrow().iter() {
            let hot = !p.ivars().entry.id.is_empty() && id == Some(p.ivars().entry.id.as_str());
            if p.ivars().hot.replace(hot) != hot {
                p.setNeedsDisplay(true);
            }
        }
    }

    /// Go to the next or the last part that can be chosen.
    fn step(&self, by: isize) {
        let next = card::step(&self.entries.borrow(), self.hot.borrow().as_deref(), by);
        if next.is_some() {
            self.mark(next.as_deref());
        }
    }
}
