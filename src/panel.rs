//! The card that opens under the menu bar item. Drawn by ourselves: a menu of macOS has one line of
//! plain text per entry, too little for a title, a project and a state.
//!
//! It does not bring the app to the front and also opens while the main window is hidden.

use crate::crew;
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

const WIDTH: f64 = 340.0;
const EDGE: f64 = 10.0;
const INNER: f64 = 10.0;
const GAP: f64 = 6.0;
const FIGURE: f64 = 30.0;
const LINE: f64 = 17.0;
const RULE: f64 = 7.0;
/// Pixels of a gauge.
const CELLS: usize = 10;

const BG: u32 = 0x271A18;
const BORDER: u32 = 0x4F382F;
const CARD: u32 = 0x33231F;
const CARD_HOT: u32 = 0x48322B;
const TEXT: u32 = 0xFFEFD8;
const DIM: u32 = 0xD6BFAC;
const TRACK: u32 = 0x48322B;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Turn,
    Failed,
    Working,
    Sleeping,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Gauge {
    pub agent: &'static str,
    pub window: String,
    pub percent: u8,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Part {
    /// A session. The first line is the largest.
    Card { figure: u32, tone: Tone, lines: Vec<String>, side: String },
    /// A line that does something, such as "3 more".
    Line { text: String },
    /// Nothing to click.
    Note { text: String },
    Limits(Vec<Gauge>),
    Open { text: String },
    Quit { text: String },
}

/// A part and the name of what a click on it does.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    pub id: String,
    pub part: Part,
}

fn height(part: &Part) -> f64 {
    match part {
        Part::Card { lines, .. } => 12.0 + LINE * lines.len().max(2) as f64,
        Part::Line { .. } | Part::Note { .. } => 30.0,
        Part::Limits(g) => 14.0 + gauge_top(g, g.len() - 1) + 20.0,
        Part::Open { .. } | Part::Quit { .. } => 32.0,
    }
}

/// A little room between the agents.
fn gauge_top(g: &[Gauge], i: usize) -> f64 {
    let agents = (1..=i).filter(|k| g[*k].agent != g[k - 1].agent).count();
    20.0 * i as f64 + 6.0 * agents as f64
}

/// Where everything goes, from the top, and how high the whole is.
fn layout(entries: &[Entry]) -> (Vec<NSRect>, f64) {
    let inner = WIDTH - 2.0 * EDGE;
    let mut y = EDGE;
    let mut last = 0.0;
    let mut out = Vec::new();
    for e in entries {
        let h = height(&e.part);
        let (x, w) = match e.part {
            // The last two share a line, below a thin rule.
            Part::Open { .. } => {
                y += RULE;
                (0.0, inner * 0.7)
            }
            Part::Quit { .. } => {
                y = last;
                (inner * 0.7, inner * 0.3)
            }
            _ => (0.0, inner),
        };
        out.push(NSRect::new(NSPoint::new(EDGE + x, y), NSSize::new(w, h)));
        last = y;
        y += h + GAP;
    }
    (out, y - GAP + EDGE)
}

fn color(c: u32) -> Retained<NSColor> {
    let part = |shift: u32| f64::from(c >> shift & 0xFF) / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(part(16), part(8), part(0), 1.0)
}

fn fill(r: NSRect, radius: f64, c: u32) {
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
fn text(s: &str, r: NSRect, size: f64, weight: Weight, c: u32, right: bool) -> f64 {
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

fn width_of(s: &str, size: f64, weight: Weight) -> f64 {
    text(s, rect(0.0, 0.0, 0.0, 0.0), size, weight, 0, false)
}

fn draw_figure(number: u32, x: f64, y: f64) {
    let f = crew::figure(number);
    fill(rect(x, y, FIGURE, FIGURE), 5.0, crew::TILE);
    color(f.color()).setFill();
    const CELL: f64 = 3.0;
    let (left, top) = (x + (FIGURE - crew::COLS as f64 * CELL) / 2.0, y + ((FIGURE - crew::ROWS as f64 * CELL) / 2.0).floor());
    for (cx, cy) in f.body() {
        NSBezierPath::fillRect(rect(left + cx as f64 * CELL, top + cy as f64 * CELL, CELL, CELL));
    }
}

fn draw(part: &Part, size: NSSize, hot: bool) {
    let (w, h) = (size.width, size.height);
    let all = rect(0.0, 0.0, w, h);
    let marked = |c: u32| {
        if hot {
            fill(all, 8.0, c);
        }
    };
    match part {
        Part::Card { figure, tone, lines, side } => {
            let (back, back_hot, ink, dim, state) = match tone {
                Tone::Turn => (0xFF5A3C, 0xFF7459, 0x2A1408, 0x3A1408, 0x2A1408),
                Tone::Failed => (0x54212B, 0x6B2C38, TEXT, 0xFF9BA6, 0xFF9BA6),
                Tone::Working => (CARD, CARD_HOT, TEXT, DIM, 0xFFD35C),
                Tone::Sleeping => (CARD, CARD_HOT, TEXT, DIM, 0x8FABFF),
            };
            fill(all, 8.0, if hot { back_hot } else { back });
            draw_figure(*figure, INNER, ((h - FIGURE) / 2.0).floor());
            let left = INNER + FIGURE + 10.0;
            let side_width = width_of(side, 12.0, Weight::Medium).min(w * 0.42);
            text(side, rect(w - INNER - side_width, 0.0, side_width, h), 12.0, Weight::Medium, state, true);
            let room = w - INNER - side_width - 10.0 - left;
            let mut y = (h - LINE * lines.len() as f64) / 2.0;
            for (i, line) in lines.iter().enumerate() {
                let (size, weight, c) = match i {
                    0 => (13.5, Weight::Bold, ink),
                    // The question is what the person has to know.
                    _ if *tone == Tone::Turn && i + 1 == lines.len() => (12.5, Weight::Medium, ink),
                    _ => (12.0, Weight::Regular, dim),
                };
                text(line, rect(left, y, room, LINE), size, weight, c, false);
                y += LINE;
            }
        }
        Part::Line { text: t } => {
            marked(CARD_HOT);
            text(t, rect(INNER, 0.0, w - 2.0 * INNER, h), 12.5, Weight::Medium, DIM, false);
        }
        Part::Note { text: t } => {
            text(t, rect(INNER, 0.0, w - 2.0 * INNER, h), 13.0, Weight::Regular, DIM, false);
        }
        Part::Limits(gauges) => {
            marked(CARD);
            for (i, g) in gauges.iter().enumerate() {
                let y = 7.0 + gauge_top(gauges, i);
                if i == 0 || gauges[i - 1].agent != g.agent {
                    text(g.agent, rect(INNER, y, 56.0, 20.0), 12.5, Weight::Bold, TEXT, false);
                }
                text(&g.window, rect(INNER + 58.0, y, 48.0, 20.0), 12.0, Weight::Regular, DIM, false);
                let c = match g.percent {
                    90.. => 0xFF9BA6,
                    70.. => 0xFFC27A,
                    _ => 0xFFD48A,
                };
                let from = INNER + 108.0;
                let step = ((w - INNER - 44.0 - from) / CELLS as f64).floor();
                let lit = (g.percent as usize * CELLS).div_ceil(100);
                for k in 0..CELLS {
                    fill(rect(from + k as f64 * step, y + 6.0, step - 3.0, 8.0), 2.0, if k < lit { c } else { TRACK });
                }
                text(&format!("{}%", g.percent), rect(w - INNER - 40.0, y, 40.0, 20.0), 12.5, Weight::Bold, TEXT, true);
            }
        }
        Part::Open { text: t } => {
            marked(CARD_HOT);
            text(t, rect(INNER, 0.0, w - 2.0 * INNER, h), 13.0, Weight::Bold, TEXT, false);
        }
        Part::Quit { text: t } => {
            marked(CARD_HOT);
            text(t, rect(INNER, 0.0, w - 2.0 * INNER, h), 13.0, Weight::Regular, DIM, true);
        }
    }
}

/// For VoiceOver.
fn spoken(part: &Part) -> String {
    match part {
        Part::Card { lines, side, .. } => format!("{}, {side}", lines.join(", ")),
        Part::Limits(g) => g.iter().map(|g| format!("{} {} {}%", g.agent, g.window, g.percent)).collect::<Vec<_>>().join(", "),
        Part::Line { text } | Part::Note { text } | Part::Open { text } | Part::Quit { text } => text.clone(),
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
            fill(rect(0.0, 0.0, s.width, s.height), 14.0, BORDER);
            fill(rect(1.0, 1.0, s.width - 2.0, s.height - 2.0), 13.0, BG);
            // The rule above "open" and "quit", which are always the last line.
            fill(rect(EDGE + INNER, s.height - EDGE - 32.0 - RULE, s.width - 2.0 * (EDGE + INNER), 1.0), 0.0, BORDER);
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
    let id = id.to_string();
    close();
    with(|p| {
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
        let ids: Vec<String> = self.parts.borrow().iter().map(|p| p.ivars().entry.id.clone()).filter(|i| !i.is_empty()).collect();
        if ids.is_empty() {
            return;
        }
        let now = self.hot.borrow().as_ref().and_then(|h| ids.iter().position(|i| i == h));
        let next = match now {
            Some(i) => (i as isize + by).rem_euclid(ids.len() as isize) as usize,
            None if by > 0 => 0,
            None => ids.len() - 1,
        };
        self.mark(Some(&ids[next]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_stand_below_each_other() {
        let entry = |part| Entry { id: "x".into(), part };
        let card = |n: usize| entry(Part::Card { figure: 1, tone: Tone::Working, lines: vec!["a".into(); n], side: String::new() });
        let (r, high) = layout(&[card(1), card(3), entry(Part::Open { text: "o".into() }), entry(Part::Quit { text: "q".into() })]);
        assert_eq!((r[0].size.height, r[1].size.height), (46.0, 63.0), "one line takes the room of two");
        assert_eq!(r[1].origin.y, EDGE + 46.0 + GAP);
        assert_eq!(r[2].origin.y, r[1].origin.y + 63.0 + GAP + RULE);
        assert_eq!(r[2].origin.y, r[3].origin.y, "open and quit share a line");
        assert_eq!(r[2].origin.x + r[2].size.width, r[3].origin.x);
        assert_eq!(high, r[3].origin.y + 32.0 + EDGE);
    }
}
