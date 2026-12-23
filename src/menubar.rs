//! The menu bar item: one glance shows whether a session waits for the person.
//!
//! Icon: the chosen pixel character with one light per agent: gold works, blue sleeps, fire red waits
//! for the person. The number of waiting ones stands next to the icon.

use crate::accounts::{Accounts, Login};
use crate::monitor::{fmt_waited, Session, Snapshot};
use crate::panel::{self, Entry, Gauge, Part, Tone};
use crate::pixels::{self, Counts, Inks, Lights, Pixel};
use crate::settings::{tr, Lang};
use crate::turn::Status;
use crate::updates::Update;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{sel, AllocAnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSAppearanceCustomization, NSApplication, NSImage, NSMenuItem, NSWindowOcclusionState, NSWorkspace};
use objc2_foundation::{ns_string, NSData, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer};
use std::cell::Cell;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// Sessions on the card; the window shows the rest.
const MAX_CARDS: usize = 8;

/// What the icon shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Face {
    pub pixel: Pixel,
    pub lights: Lights,
    pub counts: Counts,
}

/// Everything the menu bar shows. Compared with the last one, so the card is only rebuilt on change.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Model {
    pub face: Face,
    /// Text next to the icon: the number of waiting sessions, or nothing.
    pub title: String,
    pub entries: Vec<Entry>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action {
    ShowWindow,
    /// Show the limits, and how to log in.
    ShowUsage,
    OpenProject(String),
    /// Open the page of the new version.
    GetUpdate,
    Quit,
}

const ID_SHOW: &str = "show";
const ID_USAGE: &str = "usage";
const ID_QUIT: &str = "quit";
const ID_UPDATE: &str = "update";
const ID_MORE: &str = "more";
/// Followed by the session, since two of them can be in one project, and by what to open.
const ID_PROJECT: &str = "project:";

fn action(id: &str) -> Option<Action> {
    match id {
        ID_SHOW | ID_MORE => Some(Action::ShowWindow),
        _ if id.starts_with(ID_USAGE) => Some(Action::ShowUsage),
        ID_UPDATE => Some(Action::GetUpdate),
        ID_QUIT => Some(Action::Quit),
        _ => {
            let (_, path) = id.strip_prefix(ID_PROJECT)?.split_once('\n')?;
            Some(if path.is_empty() { Action::ShowWindow } else { Action::OpenProject(path.to_string()) })
        }
    }
}

pub fn model(pixel: Pixel, lights: Lights, snap: &Snapshot, accounts: Accounts, lang: Lang, update: Option<&Update>, figure: impl Fn(&str) -> u32) -> Model {
    let of = |f: &dyn Fn(&Session) -> bool| -> Vec<&Session> { snap.sessions.iter().filter(|s| f(s)).collect() };
    let mine = of(&|s| s.status.needs_you());
    let working = of(&|s| s.status == Status::Working);
    let sleeping = of(&|s| s.sleeps());
    let all: Vec<&Session> = [&mine[..], &working, &sleeping].concat();
    let entry = |id: &str, part: Part| Entry { id: id.into(), part };
    let mut entries: Vec<Entry> = all.iter().take(MAX_CARDS).map(|s| card(s, figure(&s.project_name), lang)).collect();
    if all.is_empty() {
        entries.push(entry("", Part::Note { text: tr(lang, "모두 쉬는 중이에요", "The crew is off duty").into() }));
    }
    if all.len() > MAX_CARDS {
        let more = all.len() - MAX_CARDS;
        entries.push(entry(ID_MORE, Part::Line { text: if lang == Lang::Ko { format!("외 {more}개 더 보기") } else { format!("Show {more} more") } }));
    }
    for (login, id, text) in [
        (accounts.claude, "usage:claude", tr(lang, "Claude 로그인 필요", "Claude: log in")),
        (accounts.codex, "usage:codex", tr(lang, "Codex 로그인 필요", "Codex: log in")),
    ] {
        if login == Login::Out {
            entries.push(entry(id, Part::Line { text: text.into() }));
        }
    }
    if let Some(update) = update {
        entries.push(entry(ID_UPDATE, Part::Line { text: format!("{} {}", update.text(lang), tr(lang, "받기", "is out")) }));
    }
    let now = chrono::Utc::now().timestamp();
    let mut gauges = Vec::new();
    for (agent, limits) in [("Claude", &snap.claude_limits), ("Codex", &snap.codex_limits)] {
        let windows = limits.iter().flat_map(|l| &l.windows).filter(|w| w.left(now).is_some());
        gauges.extend(windows.map(|w| Gauge { agent, window: w.name(lang), percent: w.used.round() as u8 }));
    }
    if !gauges.is_empty() {
        entries.push(entry(ID_USAGE, Part::Limits(gauges)));
    }
    entries.push(entry(ID_SHOW, Part::Open { text: tr(lang, "DotCrew 열기", "Open DotCrew").into() }));
    entries.push(entry(ID_QUIT, Part::Quit { text: tr(lang, "종료", "Quit").into() }));
    Model {
        face: Face { pixel, lights, counts: Counts { waiting: mine.len(), working: working.len(), sleeping: sleeping.len() } },
        title: if mine.is_empty() { String::new() } else { mine.len().to_string() },
        entries,
    }
}

fn card(s: &Session, figure: u32, lang: Lang) -> Entry {
    let tone = match s.status {
        Status::YourTurn => Tone::Turn,
        Status::Failed => Tone::Failed,
        Status::Working => Tone::Working,
        _ => Tone::Sleeping,
    };
    let mut lines = vec![s.title.clone(), s.project_name.clone()];
    lines.retain(|l| !l.is_empty());
    let side = match tone {
        Tone::Turn => {
            lines.push(s.activity.clone());
            // Whole minutes only, so that the card does not change every second.
            let since = s.waiting_since.filter(|t| (chrono::Utc::now() - *t).num_seconds() >= 60);
            since.map_or_else(|| tr(lang, "내 차례", "Your turn").into(), |at| fmt_waited(at, lang == Lang::Ko))
        }
        Tone::Failed | Tone::Working => s.activity.clone(),
        Tone::Sleeping => tr(lang, "쉬는 중", "Resting").into(),
    };
    Entry { id: format!("{ID_PROJECT}{}\n{}", s.key, s.project_path), part: Part::Card { figure, tone, lines, side } }
}

/// What the card shows now, as a picture.
pub fn picture() -> Option<Vec<u8>> {
    use crate::settings::Settings;
    let settings = Settings::load();
    let ko = settings.language == Lang::Ko;
    #[allow(unused_mut)]
    let mut snap = crate::monitor::Monitor::new().scan(settings.show_resting, settings.watch_codex, ko);
    #[cfg(debug_assertions)]
    if std::env::var_os("DOTCREW_DEMO").is_some() {
        snap.sessions = crate::monitor::demo_sessions(ko);
    }
    let figure = |p: &str| crate::monitor::figure_of(&settings.figures, p);
    NSApplication::sharedApplication(MainThreadMarker::new()?);
    panel::picture(&model(settings.pixel, settings.lights, &snap, Accounts::default(), settings.language, None, figure).entries)
}

/// Colors on a light or dark menu bar.
pub fn inks(dark: bool) -> Inks {
    let rgb = |c: u32| [(c >> 16) as u8, (c >> 8) as u8, c as u8];
    let [body, waiting, working, sleeping] =
        if dark { [0xFFFFFF, 0xFF5A3C, 0xFFD35C, 0x6E93FF] } else { [0x1B1A17, 0xD8321A, 0xC98A00, 0x3457D5] }.map(rgb);
    Inks { body, waiting, working, sleeping }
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

/// Swaps the icon while agents work. A timer of its own, so that the window need not be drawn for it.
struct Glitter(Retained<NSTimer>);

impl Glitter {
    fn start(tray: &TrayIcon, face: Face, dark: bool) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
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
    use crate::monitor::demo_sessions;

    fn show(snap: &Snapshot, accounts: Accounts, lang: Lang) -> Model {
        model(Pixel::Cat, Lights::Inside, snap, accounts, lang, None, |_| 7)
    }

    /// Each part as text: the lines of a card and what stands on its right.
    fn texts(m: &Model) -> Vec<String> {
        let of = |e: &Entry| match &e.part {
            Part::Card { lines, side, .. } => format!("{} [{side}]", lines.join(" / ")),
            Part::Line { text } | Part::Note { text } | Part::Open { text } | Part::Quit { text } => text.clone(),
            Part::Limits(g) => g.iter().map(|g| format!("{} {} {}", g.agent, g.window, g.percent)).collect::<Vec<_>>().join(", "),
        };
        m.entries.iter().map(of).collect()
    }

    #[test]
    fn waiting_sessions_come_first() {
        let snap = Snapshot { sessions: demo_sessions(true), ..Default::default() };
        let m = show(&snap, Accounts::default(), Lang::Ko);
        assert_eq!((m.face, m.title.as_str()), (Face { pixel: Pixel::Cat, lights: Lights::Inside, counts: Counts { waiting: 2, working: 2, sleeping: 2 } }, "2"));
        let t = texts(&m);
        assert_eq!(t[0], "결제 테이블 마이그레이션 / payment-server / 이 명령, 돌려도 될까요? [2분째]");
        assert_eq!(t[1], "설치 문서 정리 / docs [에러로 멈췄어요]");
        assert_eq!(t[4..], ["출시 소식 글 초안 / blog [쉬는 중]", "runcat-snowfall [쉬는 중]", "DotCrew 열기", "종료"]);
        let mut closed = snap.clone();
        closed.sessions.iter_mut().for_each(|s| s.open = false);
        assert_eq!(show(&closed, Accounts::default(), Lang::Ko).face.counts.sleeping, 0, "a closed session has no light");
        // No seconds anywhere: two builds in a row are equal, so the card is not rebuilt.
        assert_eq!(m, show(&snap, Accounts::default(), Lang::Ko));
        let ids: std::collections::HashSet<_> = m.entries.iter().map(|e| &e.id).collect();
        assert_eq!(ids.len(), m.entries.len(), "two sessions of one project are apart");
    }

    #[test]
    fn many_sessions_are_cut_short() {
        let mut sessions = demo_sessions(false);
        sessions.extend(demo_sessions(false));
        let t = texts(&show(&Snapshot { sessions, ..Default::default() }, Accounts::default(), Lang::En));
        assert_eq!((t.len(), t[MAX_CARDS].as_str()), (MAX_CARDS + 3, "Show 4 more"));
    }

    #[test]
    fn working_and_quiet_show_no_number() {
        let mut sessions = demo_sessions(false);
        sessions.retain(|s| s.status == Status::Working);
        let m = show(&Snapshot { sessions, ..Default::default() }, Accounts::default(), Lang::En);
        assert_eq!((m.face.counts, m.title.as_str()), (Counts { working: 2, ..Default::default() }, ""));
        let m = show(&Snapshot::default(), Accounts { claude: Login::Out, codex: Login::Missing }, Lang::En);
        assert_eq!(m.face.counts, Counts::default());
        assert_eq!(texts(&m), ["The crew is off duty", "Claude: log in", "Open DotCrew", "Quit"]);
    }

    #[test]
    fn only_running_windows_have_a_gauge() {
        let now = chrono::Utc::now().timestamp();
        let window = |minutes, used, resets_at| crate::limits::Window { minutes, used, resets_at };
        let windows = vec![window(300, 75.6, now + 900), window(10_080, 11.0, now - 1)];
        let snap = Snapshot { claude_limits: Some(crate::limits::Limits { windows, at: now }), ..Default::default() };
        assert_eq!(texts(&show(&snap, Accounts::default(), Lang::Ko))[1], "Claude 5시간 76");
    }

    #[test]
    fn a_new_version_has_a_line() {
        let m = model(Pixel::Cat, Lights::Inside, &Snapshot::default(), Accounts::default(), Lang::Ko, Some(&Update::demo()), |_| 7);
        assert_eq!(texts(&m), ["모두 쉬는 중이에요", "새 버전 9.0.0 받기", "DotCrew 열기", "종료"]);
        assert_eq!(action(&m.entries[1].id), Some(Action::GetUpdate));
    }

    #[test]
    fn clicks_become_actions() {
        let snap = Snapshot { sessions: demo_sessions(true), ..Default::default() };
        assert_eq!(action(&show(&snap, Accounts::default(), Lang::Ko).entries[0].id), Some(Action::ShowWindow), "nothing to open");
        assert_eq!(action("project:/log.jsonl\n/a/b"), Some(Action::OpenProject("/a/b".into())));
        assert_eq!((action("show"), action("more")), (Some(Action::ShowWindow), Some(Action::ShowWindow)));
        assert_eq!((action("usage"), action("usage:codex")), (Some(Action::ShowUsage), Some(Action::ShowUsage)));
        assert_eq!((action("quit"), action("other")), (Some(Action::Quit), None));
    }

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
