//! Application state, background workers and screen-independent logic.

use crate::accounts::Accounts;
use crate::ask::{self, Asks};
use crate::budget;
use crate::day::{self, Day};
use crate::hush::Hush;
use crate::install::{self, Step};
use crate::limits::{self, Asked};
use crate::line::{Halt, Line};
use crate::menubar::{self, MenuBar};
use crate::monitor::{self, Snapshot};
use crate::news::News;
use crate::notify;
use crate::pixels::{self, Counts, Lights, Pixel};
use crate::services::{self, KeepAwake, Metrics, MetricsProbe};
use crate::settings::{tr, ClipEntry, KeepAwake as KeepAwakeMode, Lang, Settings, Store, Tell};
use crate::turn::Status;
use crate::updates::{self, Update};
use chrono::{Datelike, Local, Timelike, Utc, Weekday};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Sessions,
    Usage,
    Stats,
    Tools,
    Settings,
}

#[derive(Clone, Copy)]
pub struct WorkerCfg {
    pub show_resting: bool,
    pub watch_codex: bool,
    pub watch_wsl: bool,
    pub claude_limits: bool,
    pub answer_here: bool,
    pub ko: bool,
    pub look_for_updates: bool,
}

#[derive(Default)]
pub struct Shared {
    pub snapshot: Snapshot,
    pub accounts: Accounts,
    /// What came of asking Claude Code for its limits.
    pub asked: Asked,
    pub metrics: Metrics,
    pub update: Option<Update>,
    pub check: updates::Check,
    /// The last question was one of the person, so the answer counts whatever the settings say.
    pub asked_by_hand: bool,
    /// The permission questions that can be answered here.
    pub asks: Asks,
}

pub struct DeckApp {
    pub settings: Settings,
    pub store: Store,
    pub shared: Arc<Mutex<Shared>>,
    pub cfg: Arc<Mutex<WorkerCfg>>,
    pub refresh_now: Arc<Mutex<bool>>,
    pub tab: Tab,
    /// Which settings are on the page.
    pub kind: crate::pages::Kind,
    /// Of several requests in the list, the one that shows in full, by its name.
    pub unfolded: Option<String>,
    /// The file that a chat was last saved in, and which chat.
    pub keeping: Option<(String, crate::keep::Keeping)>,
    /// Sessions that show more than one line.
    pub details: HashSet<String>,
    /// Sessions whose mark went because the person opened them in the list. They stay in place until they are closed.
    pub reading: HashSet<String>,
    /// The room as it was drawn last: its guests, width and moment.
    pub room: Option<((Vec<crate::room::Guest>, usize, crate::room::Decor, u64), egui::TextureHandle)>,
    /// The picture beside the first steps as it was drawn last, and when its scene began.
    pub lesson: Option<(crate::guide::Drawn, f64, egui::TextureHandle)>,
    pub news: News,
    /// The search for past sessions, while it stands in the place of the list.
    pub finding: Option<crate::past::Finding>,
    /// The talk with one session, in the place of the list.
    pub chat: Option<crate::chat::Chat>,
    /// New chats that the person has left before anything was said in them.
    pub begun: Vec<crate::chat::Chat>,
    /// What was open when DotCrew ended.
    pub left: crate::left::Keeper,
    pub order: crate::order::Order,
    /// Programs on this Mac that can open a project.
    pub openers: Vec<(&'static str, &'static str)>,
    /// There is a Linux in this Windows.
    pub has_wsl: bool,
    /// Whether Claude Code's status line passes on the limits, and what went wrong with the last change.
    pub linked: bool,
    pub link_error: Option<String>,
    pub next_link_check: f64,
    pub waited_saved: Instant,
    /// The picture of the day as it was drawn last, and what came of saving it.
    pub day_shown: Option<((Day, Lang, bool, crate::room::Decor), egui::TextureHandle)>,
    pub day_saved: Option<Result<PathBuf, String>>,
    /// The page shows the week and not the day.
    pub show_week: bool,
    /// What went wrong when Claude Code was told to hand over its permission questions.
    pub ask_error: Option<String>,
    /// Why Codex could not be connected, and whether the person has told it to trust the hook.
    pub codex_error: Option<String>,
    pub send_error: Option<String>,
    /// What the person writes to the sessions, and what is on its way.
    pub outbox: crate::send::Outbox,
    /// What the sessions are to do after that.
    pub lines: crate::line::Lines,
    pub codex_trusted: bool,
    /// The request whose field for own words gets the keys next.
    pub write_to: Option<String>,
    /// Where the first steps are, while they are shown.
    pub guide: Option<crate::guide::Scene>,
    /// Terminals and pages beside the chats, and the project whose are on the screen in this frame.
    pub side: crate::side::Side,
    pub beside: Option<String>,
    pub keep_awake: KeepAwake,
    pub last_clip: String,
    pub last_clip_poll: Instant,
    /// The session whose project is getting another figure.
    pub figure_editing: Option<String>,
    pub confirm_clear: bool,
    pub note_dirty_at: Option<Instant>,
    /// When the settings page next asks macOS about the notification permission, in egui time.
    pub next_access_check: f64,
    /// Whether Windows hides the icon, and when to look again.
    pub tucked_away: (bool, f64),
    pub applied_on_top: Option<bool>,
    pub last_title: String,
    pub menu_bar: MenuBar,
    pub keys: crate::hotkey::Keys,
    /// Drawn characters, kept as textures.
    pub art: HashMap<ArtKey, egui::TextureHandle>,
    /// The person speaks into a chat, or could not.
    pub voice: Option<crate::voice::Voice>,
    /// Files that the person chooses for this session.
    pub picking: Option<(String, crate::pick::Pick)>,
    /// The session whose turn is being ended, and when that began.
    pub stopping: Option<(String, Instant)>,
    /// When Escape was pressed for the first time. The second one ends the turn.
    pub escape: Option<Instant>,
    pub voice_trouble: Option<(String, crate::voice::Trouble)>,
    pub quitting: bool,
    /// Started in the place of an older version, until the person closes the line about it.
    pub updated: bool,
    /// The person wants to read about the new version.
    pub update_open: bool,
    /// Asks for new versions at once.
    pub look_now: mpsc::Sender<()>,
    pub install: Arc<Mutex<Step>>,
    /// The app runs, and an older version was told so.
    pub ticked: bool,
    // screenshot mode
    pub shot_path: Option<PathBuf>,
    pub frames: u32,
    /// When the first of them was drawn.
    pub first_frame: Option<Instant>,
    pub shot_requested: bool,
    pub shot_image: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
    pub started: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ArtKey {
    Tile(Pixel),
    MenuBar(Pixel, Lights, Counts),
    /// Awake, and the frame if it glitters.
    Glitter(Pixel, bool, Option<usize>),
}

impl DeckApp {
    pub fn new(cc: &eframe::CreationContext<'_>, shot_path: Option<PathBuf>, updated: bool) -> Self {
        let mut settings = Settings::load();
        // For pictures only: these are never saved.
        #[cfg(debug_assertions)]
        if shot_path.is_some() {
            match std::env::var("DOTCREW_LANG").as_deref() {
                Ok("en") => settings.language = Lang::En,
                Ok("ko") => settings.language = Lang::Ko,
                _ => {}
            }
            if let Some(theme) = crate::theme::Theme::of_picture() {
                settings.theme = theme;
            }
            settings.show_room &= std::env::var_os("DOTCREW_NO_ROOM").is_none();
        }
        crate::theme::wear(&cc.egui_ctx, settings.theme);
        #[allow(unused_mut)]
        let mut store = if shot_path.is_some() { Store::load() } else { Store::begin() };
        // Sample words for pictures, and never what this person has kept.
        #[cfg(debug_assertions)]
        if shot_path.is_some() {
            store.sayings = std::env::var("DOTCREW_SAYINGS").map(|s| s.split('|').map(String::from).collect()).unwrap_or_default();
        }
        #[cfg(debug_assertions)]
        if shot_path.is_some() && std::env::var_os("DOTCREW_DEMO").is_some() {
            store.waited = day::demo().1;
            day::demo_week(&mut Default::default(), &mut store.waited);
            if std::env::var_os("DOTCREW_DEMO").is_some_and(|d| d == "hush") {
                store.hush = Hush::start(Utc::now().timestamp());
            }
        }
        let offline = shot_path.is_some();
        if !offline && settings.answer_here {
            crate::claude_link::keep_asking();
            // The hook was taken out, by hand or with an earlier installation.
            if !crate::claude_link::is_asking() {
                settings.answer_here = false;
                settings.save();
            }
        }
        if !offline && settings.answer_codex {
            crate::codex_link::keep(settings.language == Lang::Ko);
            if !crate::codex_link::is_on() {
                settings.answer_codex = false;
                settings.save();
            }
        }
        let samples = offline || is_tried_aside();
        if !samples && settings.send_tasks {
            crate::send::keep();
            if !crate::send::is_on() {
                settings.send_tasks = false;
                settings.save();
            }
        }
        #[cfg(debug_assertions)]
        if samples && std::env::var_os("DOTCREW_SEND").is_some() {
            settings.send_tasks = true;
        }
        let outbox = if !samples { crate::send::Outbox::new() } else { demo_outbox(settings.language == Lang::Ko) };
        let lines = if samples { demo_lines(settings.language == Lang::Ko) } else { crate::line::Lines::load(&store.lines, &store.lines_going_on) };
        let cfg = Arc::new(Mutex::new(WorkerCfg {
            show_resting: settings.show_resting,
            watch_codex: settings.watch_codex,
            watch_wsl: settings.watch_wsl,
            claude_limits: settings.claude_limits,
            answer_here: settings.takes_asks(),
            ko: settings.language == Lang::Ko,
            look_for_updates: settings.look_for_updates,
        }));
        let shared = Arc::new(Mutex::new(Shared::default()));
        let refresh_now = Arc::new(Mutex::new(false));
        let (look_now, looks) = mpsc::channel();
        if !offline {
            if !updates::is_trial() {
                notify::start();
                // Somebody new is asked by the guide, which first says what for.
                if !store.guide {
                    notify::ask();
                }
            }
            spawn_accounts(cc.egui_ctx.clone(), shared.clone());
            spawn_updates(cc.egui_ctx.clone(), shared.clone(), cfg.clone(), looks);
            spawn_asks(cc.egui_ctx.clone(), shared.clone(), cfg.clone());
            spawn_limits(shared.clone(), cfg.clone(), refresh_now.clone());
        }
        crate::chat::start(&cc.egui_ctx);
        // Tries can click a notification that nobody has sent.
        if let Some(what) = std::env::var("DOTCREW_CLICK").ok().filter(|_| cfg!(debug_assertions)) {
            notify::clicked(&what);
        }
        spawn_monitor(cc.egui_ctx.clone(), shared.clone(), cfg.clone(), refresh_now.clone());
        let mut app = DeckApp {
            guide: crate::guide::demo().or((store.guide && shot_path.is_none()).then_some(crate::guide::Scene::Sessions)),
            settings,
            store,
            shared,
            cfg,
            refresh_now,
            tab: match std::env::var("DOTCREW_TAB").unwrap_or_default().as_str() {
                "usage" => Tab::Usage,
                "stats" => Tab::Stats,
                "tools" => Tab::Tools,
                "settings" => Tab::Settings,
                _ => Tab::Sessions,
            },
            kind: crate::pages::Kind::at_first(),
            unfolded: None,
            keeping: demo_keeping(),
            // Pictures of the sample sessions can show one of them open.
            details: std::env::var("DOTCREW_DETAILS").ok().filter(|_| cfg!(debug_assertions)).into_iter().collect(),
            reading: HashSet::new(),
            finding: demo_finding(),
            chat: crate::chat::demo(),
            begun: Vec::new(),
            left: Default::default(),
            order: Default::default(),
            room: None,
            lesson: None,
            news: News::default(),
            openers: services::openers(),
            has_wsl: !crate::wsl::distros().is_empty(),
            linked: false,
            link_error: None,
            next_link_check: 0.0,
            waited_saved: Instant::now(),
            day_shown: None,
            day_saved: None,
            show_week: cfg!(debug_assertions) && std::env::var_os("DOTCREW_WEEK").is_some(),
            ask_error: None,
            codex_error: None,
            send_error: None,
            outbox,
            lines,
            codex_trusted: false,
            write_to: None,
            side: Default::default(),
            beside: None,
            keep_awake: KeepAwake::new(),
            last_clip: String::new(),
            last_clip_poll: Instant::now(),
            figure_editing: std::env::var("DOTCREW_FIGURE").ok().filter(|_| cfg!(debug_assertions)),
            confirm_clear: false,
            note_dirty_at: None,
            next_access_check: 0.0,
            tucked_away: (false, 0.0),
            applied_on_top: None,
            last_title: String::new(),
            menu_bar: MenuBar::new(&cc.egui_ctx),
            keys: Default::default(),
            art: HashMap::new(),
            voice: None,
            picking: None,
            stopping: None,
            escape: None,
            voice_trouble: None,
            quitting: false,
            updated,
            update_open: cfg!(debug_assertions) && std::env::var("DOTCREW_STEP").is_ok_and(|s| s == "open"),
            look_now,
            install: Arc::new(Mutex::new(demo_step())),
            ticked: false,
            shot_path,
            frames: 0,
            first_frame: None,
            shot_requested: false,
            shot_image: Arc::new(Mutex::new(None)),
            started: Instant::now(),
        };
        if app.shot_path.is_none() {
            app.open_what_was_left();
        }
        app
    }

    pub fn ko(&self) -> bool {
        self.settings.language == Lang::Ko
    }

    pub fn t(&self, ko: &'static str, en: &'static str) -> &'static str {
        tr(self.settings.language, ko, en)
    }

    pub fn save_settings(&mut self) {
        if self.shot_path.is_none() {
            self.settings.save();
        }
        let mut c = self.cfg.lock().unwrap();
        c.show_resting = self.settings.show_resting;
        c.watch_codex = self.settings.watch_codex;
        c.watch_wsl = self.settings.watch_wsl;
        c.claude_limits = self.settings.claude_limits;
        c.answer_here = self.settings.takes_asks();
        c.ko = self.settings.language == Lang::Ko;
        c.look_for_updates = self.settings.look_for_updates;
    }

    /// A pixel character as a texture: its tile, or its menu bar item with this many lights and waiting ones.
    pub fn art(&mut self, ctx: &egui::Context, key: ArtKey) -> egui::load::SizedTexture {
        // The samples of the menu bar stand on the page. A change of the theme empties `art`.
        let is_dark = self.settings.theme.is_dark();
        let tex = self.art.entry(key).or_insert_with(|| {
            let img = match key {
                ArtKey::Tile(p) => pixels::tile(p, 144, false),
                ArtKey::MenuBar(p, lights, counts) => pixels::menu_bar(p, lights, counts, menubar::inks(is_dark)),
                ArtKey::Glitter(p, awake, frame) => pixels::glitter(p, is_dark, awake, frame),
            };
            let image = egui::ColorImage::from_rgba_unmultiplied([img.w, img.h], &img.rgba);
            ctx.load_texture(format!("{key:?}"), image, egui::TextureOptions::LINEAR)
        });
        egui::load::SizedTexture::from_handle(tex)
    }

    pub fn figure_of(&self, project: &str) -> u32 {
        monitor::figure_of(&self.settings.figures, project)
    }

    /// The sessions with the questions that can be answered here.
    pub fn snapshot(&self) -> Snapshot {
        let shared = self.shared.lock().unwrap();
        let mut snap = shared.snapshot.clone();
        if self.settings.takes_asks() {
            shared.asks.apply(&mut snap.sessions, self.settings.language == Lang::Ko);
        }
        if !self.settings.go_to_terminal {
            snap.sessions.iter_mut().for_each(|s| s.host = None);
        }
        // Sample sessions have their marks already.
        if !cfg!(debug_assertions) || std::env::var_os("DOTCREW_DEMO").is_none() {
            self.store.seen.apply(&mut snap.sessions, &self.settings, |key| self.reading.contains(key), Utc::now().timestamp_millis());
        }
        snap
    }

    /// The person allows or denies a request, or answers a question. Only a click gets here.
    pub fn answer(&self, id: &str, said: &crate::ask::Said) {
        self.shared.lock().unwrap().asks.answer(id, said);
    }

    /// The person has seen what these sessions have done.
    pub fn look_at(&mut self, sessions: &[monitor::Session]) {
        let now = Utc::now().timestamp_millis();
        let marked = sessions.iter().filter(|s| self.store.seen.look(s, now)).count();
        if marked > 0 && self.shot_path.is_none() {
            self.store.save();
        }
    }

    /// Where the session waits for the person, or else its project.
    pub fn go_to(&mut self, s: &monitor::Session) {
        self.look_at(std::slice::from_ref(s));
        match &s.host {
            Some(host) if host.is_ours() && self.side.show_process(host.pid) => {
                self.tab = Tab::Sessions;
                if self.chat.as_ref().is_none_or(|c| c.key != s.key) {
                    self.open_chat(s);
                }
                menubar::show_app();
            }
            Some(host) => crate::jump::go(host.pid, s.project_path.clone()),
            None => services::open_project(&s.project_path, &self.settings.opener),
        }
    }

    /// Brings the chat with this session to the front. `false` if the person wants something else, or if the
    /// question can only be answered where it was asked.
    fn lead_to_chat(&mut self, snap: &Snapshot, key: &str) -> bool {
        // Those that rest can be left out of the list.
        let is_it = |s: &&monitor::Session| s.key == key;
        let found = snap.sessions.iter().find(is_it).cloned().or_else(|| self.shared.lock().unwrap().snapshot.sessions.iter().find(is_it).cloned());
        let Some(s) = found.filter(|s| crate::chat::is_for(s, &self.settings)) else { return false };
        self.tab = Tab::Sessions;
        self.finding = None;
        match &mut self.chat {
            Some(chat) if chat.key == s.key => chat.to_the_end(),
            _ => self.open_chat(&s),
        }
        menubar::show_app();
        true
    }

    /// The list has every question. The talk stays if it is the one that is meant.
    fn show_ask(&mut self, snap: &Snapshot, id: Option<&str>) {
        let key = self.chat.as_ref().map(|c| c.key.as_str());
        let is_open = |s: &&monitor::Session| Some(s.key.as_str()) == key && s.ask.as_ref().is_some_and(|a| id.is_none_or(|id| a.id == id));
        if snap.sessions.iter().find(is_open).is_none() {
            self.leave_chat();
        }
        if let Some(id) = id {
            self.unfolded = Some(id.into());
        }
    }

    /// At night, or because the person asked for it.
    fn is_quiet(&self) -> bool {
        self.store.hush.is_on() || self.settings.is_quiet(Local::now().hour())
    }

    /// Quiet for an hour, or not any more. Whoever ends it by hand sees by themselves what waits.
    pub fn set_hush(&mut self, on: bool) {
        self.store.hush = if on { Hush::start(Utc::now().timestamp()) } else { Hush::default() };
        if self.shot_path.is_none() {
            self.store.save();
        }
    }

    /// After an hour: what came together, in one notification.
    fn end_hush(&mut self, snap: &Snapshot) {
        let hush = self.store.hush;
        if !hush.is_over(Utc::now().timestamp()) {
            return;
        }
        self.set_hush(false);
        if let Some((note, sound)) = hush.note(&snap.sessions, &self.settings).filter(|_| !self.is_quiet()) {
            notify::send(note, sound);
        }
    }

    /// The new version, if there is one and the person wants to know.
    pub fn update(&self) -> Option<Update> {
        let shared = self.shared.lock().unwrap();
        shared.update.clone().filter(|_| self.settings.look_for_updates || shared.asked_by_hand)
    }

    /// The person does not want to wait for the question of the day.
    pub fn look_for_update(&mut self) {
        if self.look_now.send(()).is_ok() {
            self.shared.lock().unwrap().check = updates::Check::Asking;
        }
    }

    /// Each new version is announced once.
    fn announce_update(&mut self) {
        let Some(update) = self.update() else { return };
        if self.store.update_told == update.name() {
            return;
        }
        if self.shared.lock().unwrap().asked_by_hand {
            // They look at the answer already.
            self.store.update_told = update.name();
            return self.store.save();
        }
        if self.is_quiet() {
            return;
        }
        let note = notify::Note {
            id: "update".into(),
            title: format!("DotCrew {}", update.name()),
            subtitle: self.t("새 버전이 나왔어요", "A new version is out").into(),
            body: match update.offer {
                Some(_) => self.t("누르면 바뀐 점을 보고 바로 업데이트할 수 있어요", "Click to see what is new and update"),
                None => self.t("누르면 받을 수 있는 페이지가 열려요", "Click to open the page where you can get it"),
            }
            .into(),
            opens: update.opens(),
        };
        notify::send(note, "none".into());
        self.store.update_told = update.name();
        self.store.save();
    }

    /// Warnings wait for the end of the quiet hours: then only what still matters is told.
    fn announce_limits(&mut self, snap: &Snapshot) {
        if !self.settings.tell_limits || self.is_quiet() {
            return;
        }
        let before = self.store.limits_told.clone();
        let all = [("Claude", snap.claude_limits.as_ref()), ("Codex", snap.codex_limits.as_ref())];
        for (note, loud) in budget::collect(&mut self.store.limits_told, all, &snap.pace, Utc::now().timestamp(), self.settings.language) {
            notify::send(note, if loud { self.settings.sound_turn.clone() } else { "none".into() });
        }
        if self.store.limits_told != before {
            self.store.save();
        }
    }

    /// Sends the next thing to do wherever the one before is done.
    fn move_lines(&mut self, snap: &Snapshot) {
        for (key, text, why) in std::mem::take(&mut self.outbox.to_line) {
            self.lines.back(&key, text, why.clone().map_or(Halt::Paused, Halt::Returned));
            if why.is_some() {
                self.tell_halt(snap, &key);
            }
        }
        let time = Utc::now().timestamp();
        let limits = |key: &str| if crate::send::is_codex(key) { snap.codex_limits.as_ref() } else { snap.claude_limits.as_ref() };
        self.lines.free(limits, time);
        // Every session would seem to be closed right after a sleep of the computer.
        let moving = if self.outbox.is_waking() { vec![] } else { self.lines.moving() };
        for key in moving {
            let is_codex = crate::send::is_codex(&key);
            if !is_codex && !self.settings.send_tasks {
                continue;
            }
            let s = snap.sessions.iter().find(|s| s.key == key);
            let now = crate::line::Now {
                // One of the app of OpenAI leaves the list while it rests, although it is still open there.
                status: s.map(|s| s.status).or((is_codex && self.outbox.is_here(&key)).then_some(crate::turn::Status::Resting)),
                finished: s.and_then(|s| s.finished),
                stopped: s.is_some_and(|s| s.stopped),
                is_here: self.outbox.is_here(&key),
                waits: self.outbox.sent.contains_key(&key),
                sent_at: self.outbox.sent_at(&key),
                limits: limits(&key),
                time,
            };
            match self.lines.step(&key, &now) {
                Ok(None) => {}
                Ok(Some(text)) => self.outbox.send_next(&key, &text),
                Err(_) => self.tell_halt(snap, &key),
            }
        }
        // Also when the session has taken something, or it would go out again after a new start.
        let lines = self.lines.saved(&self.outbox);
        let going_on = self.lines.going_on(&lines);
        if lines != self.store.lines || going_on != self.store.lines_going_on {
            (self.store.lines, self.store.lines_going_on) = (lines, going_on);
            self.store.save();
        }
    }

    /// Errors have a notification of their own, and what the person did themselves is no news.
    fn tell_halt(&self, snap: &Snapshot, key: &str) {
        let Some(line) = self.lines.get(key) else { return };
        let Some(why) = &line.halt else { return };
        if why.is_calm() || *why == Halt::Failed || self.is_quiet() {
            return;
        }
        let s = snap.sessions.iter().find(|s| s.key == key);
        let sound = match s.map_or(Tell::Aloud, |s| self.settings.tell(&s.project_name)) {
            Tell::Off => return,
            // There is nothing to do.
            _ if line.waits() => "none".into(),
            Tell::Aloud => self.settings.sound_turn.clone(),
            Tell::Silent => "none".into(),
        };
        let note = notify::Note {
            id: format!("line {key}"),
            title: s.map_or("DotCrew", |s| &s.project_name).into(),
            subtitle: self.t("다음 할 일을 멈췄어요", "The next tasks have halted").into(),
            body: self.halt_text(line),
            opens: s.map(crate::chat::opens).unwrap_or_default(),
        };
        notify::send(note, sound);
    }

    /// Why nothing goes out. Empty while the line moves.
    pub fn halt_text(&self, line: &Line) -> String {
        let Some(why) = &line.halt else { return String::new() };
        match why {
            Halt::Paused => self.t("잠깐 멈춰 뒀어요", "You have paused this").into(),
            Halt::Restarted => self.t("DotCrew를 껐다 켜서 멈춰 뒀어요", "DotCrew was closed in the meantime").into(),
            Halt::Stopped => self.t("에이전트를 직접 멈춰서 여기도 멈췄어요", "You have stopped the agent, so this waits as well").into(),
            Halt::Failed => self.t("에러가 나서 다음 할 일을 보내지 않았어요", "There was an error, so the next task was not sent").into(),
            Halt::Closed => self.t("세션이 닫혀서 다음 할 일을 보내지 않았어요", "The session is closed, so the next task was not sent").into(),
            Halt::Limit(w) => {
                let (lang, now) = (self.settings.language, Utc::now().timestamp());
                let (name, used, at) = (w.name(lang), w.used, budget::free_at(w, now, lang));
                match (self.ko(), line.goes_on) {
                    (true, false) if w.left(now).is_none() => format!("{name} 한도가 다시 풀렸어요. 이어서 보낼 수 있어요"),
                    (false, false) if w.left(now).is_none() => format!("The {name} limit started anew. You can go on"),
                    (true, false) => format!("{name} 한도를 {used:.0}% 써서 다음 할 일을 보내지 않았어요. {at}에 풀려요"),
                    (false, false) => format!("{used:.0}% of the {name} limit is used, so the next task was not sent. It starts anew {at}"),
                    (true, true) => format!("{name} 한도를 {used:.0}% 썼어요. {at}에 한도가 풀리면 이어서 보내요"),
                    (false, true) => format!("{used:.0}% of the {name} limit is used. This goes on once it starts anew {at}"),
                }
            }
            Halt::Returned(why) => self.why_text(why),
        }
    }

    /// Whether what the person writes now has to wait for its turn.
    pub fn stands_in_line(&self, key: &str, status: Option<Status>) -> bool {
        // It takes a moment until the transcript shows that the session has begun with what was sent.
        status.is_some_and(|s| matches!(s, Status::Working | Status::YourTurn) || self.outbox.sent.contains_key(key) || self.lines.runs(key) || self.lines.waits(key))
    }

    /// Sends the draft, or puts it into the line. Says whether it was sent.
    pub fn say(&mut self, key: &str, status: Option<Status>) -> bool {
        self.voice = None;
        self.outbox.pack(key, crate::settings::tr(self.settings.language, "첨부:", "Attached:"));
        if !self.stands_in_line(key, status) {
            self.outbox.send(key);
            return true;
        }
        if !self.lines.is_full(key) {
            if let Some(draft) = self.outbox.drafts.remove(key) {
                self.lines.add(key, &draft);
            }
        }
        false
    }

    /// Hands the draft to the turn that runs, instead of waiting for its end.
    pub fn say_now(&mut self, key: &str) {
        self.voice = None;
        self.outbox.pack(key, crate::settings::tr(self.settings.language, "첨부:", "Attached:"));
        self.outbox.send_now(key);
    }

    /// Ends the turn that runs in this session.
    pub fn stop_turn(&mut self, key: &str) {
        self.outbox.stop(key);
        (self.stopping, self.escape) = (Some((key.into(), Instant::now())), None);
    }

    pub fn is_stopping(&self, key: &str) -> bool {
        self.stopping.as_ref().is_some_and(|(k, at)| k == key && at.elapsed() < Duration::from_secs(8))
    }

    pub fn day(&self, snap: &Snapshot) -> Day {
        Day::new(snap, &self.store.waited)
    }

    pub fn week(&self, snap: &Snapshot) -> Day {
        Day::week(snap, &self.store.waited)
    }

    /// Once in the evening, on Sunday about the week. A start of the app late at night still tells about the day.
    fn announce_day(&mut self, snap: &Snapshot) {
        if self.store.waited.look(snap) && self.waited_saved.elapsed() > Duration::from_secs(60) {
            self.waited_saved = Instant::now();
            self.store.save();
        }
        let (hour, today) = (Local::now().hour(), crate::transcript::day(Utc::now()));
        if !self.settings.tell_day || hour < self.settings.day_hour || self.store.day_told == today || self.is_quiet() {
            return;
        }
        let sunday = Local::now().weekday() == Weekday::Sun;
        let told = if self.settings.tell_week && sunday { self.week(snap) } else { self.day(snap) };
        if let Some(note) = told.note(self.settings.language) {
            notify::send(note, "none".into());
            self.store.day_told = today;
            self.store.save();
        }
    }

    /// Everything that must go on while the window is hidden or covered.
    pub fn background_tick(&mut self, ctx: &egui::Context) {
        if self.voice.is_some() {
            self.voice.take_if(|v| v.is_forgotten());
            ctx.request_repaint_after(Duration::from_millis(400));
        }
        crate::send::GUESSES.store(self.settings.guesses, std::sync::atomic::Ordering::Relaxed);
        if self.shot_path.is_none() && !is_tried_aside() {
            self.outbox.look();
            if self.outbox.is_busy() {
                ctx.request_repaint_after(Duration::from_millis(400));
            }
        }
        let (snap, accounts) = (self.snapshot(), self.shared.lock().unwrap().accounts);
        if snap.scanned_at.is_some() && (!self.outbox.wishes.is_empty() || self.side.is_opening()) {
            self.side.serve(&mut self.outbox, &snap.sessions, ctx);
        }
        if snap.scanned_at.is_some() {
            self.react_to_snapshot(ctx, &snap);
        }
        self.poll_clipboard();
        if self.note_dirty_at.is_some_and(|t| t.elapsed() > Duration::from_millis(800)) {
            self.store.save();
            self.note_dirty_at = None;
        }
        if self.shot_path.is_some() {
            return;
        }
        self.announce_update();
        if self.store.seen.begin(Utc::now().timestamp_millis()) {
            self.store.save();
        }
        if self.store.grown.look(&snap.stats.done, crate::transcript::day(Utc::now())) {
            self.store.save();
        }
        for key in crate::seen::take_clicked() {
            self.look_at(&snap.sessions.iter().filter(|s| s.key == key).cloned().collect::<Vec<_>>());
        }
        if snap.scanned_at.is_some() {
            if let Some((key, otherwise)) = crate::chat::take_wanted() {
                if !self.lead_to_chat(&snap, &key) {
                    // Only this app knows which of its own terminals it is.
                    match snap.sessions.iter().find(|s| s.key == key && s.status.needs_you() && s.host.as_ref().is_some_and(|h| h.is_ours())).cloned() {
                        Some(s) => self.go_to(&s),
                        None => notify::clicked(&otherwise),
                    }
                }
            }
            self.outbox.watch_codex(|key| snap.sessions.iter().find(|s| s.key == key).is_none_or(|s| matches!(s.status, crate::turn::Status::Resting | crate::turn::Status::Done)));
            self.move_lines(&snap);
            self.keep_what_is_open(&snap, false);
            self.end_hush(&snap);
            self.announce_limits(&snap);
            self.announce_day(&snap);
        }
        if !self.ticked {
            self.ticked = true;
            install::arrived(self.updated);
        }

        let update = self.update();
        if budget::take_wanted() {
            self.tab = Tab::Usage;
        }
        if let Some(week) = day::take_wanted() {
            (self.tab, self.show_week) = (Tab::Stats, week);
        }
        if updates::take_wanted() {
            self.update_open = true;
        }
        // The scripts that try an update cannot click.
        if updates::is_trial() && !self.quitting && *self.install.lock().unwrap() == Step::Rest {
            if let Some((update, offer)) = update.clone().and_then(|u| u.offer.clone().map(|o| (u, o))) {
                install::start(update, offer, self.install.clone(), ctx.clone());
            }
        }
        if *self.install.lock().unwrap() == Step::Done && !self.quitting {
            self.quit(ctx);
        }
        let model = self.settings.show_in_menu_bar.then(|| {
            menubar::model(self.settings.pixel, self.settings.lights, &snap, accounts, self.settings.language, update.as_ref(), self.store.hush, |p| self.figure_of(p))
        });
        self.menu_bar.update(model);
        self.menu_bar.update_quit_key(self.settings.language);
        self.keys.set(self.settings.shortcut);
        for a in self.menu_bar.take_actions() {
            match a {
                menubar::Action::ShowWindow => menubar::show_app(),
                menubar::Action::ShowUsage => {
                    self.tab = Tab::Usage;
                    menubar::show_app();
                }
                menubar::Action::GetUpdate => {
                    if let Some(update) = &update {
                        updates::open(&update.opens());
                    }
                }
                menubar::Action::GoTo(key) => {
                    if !self.lead_to_chat(&snap, &key) {
                        match snap.sessions.iter().find(|s| s.key == key) {
                            Some(s) if s.host.is_some() || !s.project_path.is_empty() => self.go_to(s),
                            _ => menubar::show_app(),
                        }
                    }
                }
                menubar::Action::Answer(id, said) => {
                    self.answer(&id, &said);
                    // The next question comes to the card.
                    ctx.request_repaint();
                }
                menubar::Action::Write(id) => {
                    self.tab = Tab::Sessions;
                    self.finding = None;
                    self.show_ask(&snap, Some(&id));
                    self.write_to = Some(id);
                    menubar::show_app();
                }
                menubar::Action::ShowAsk => {
                    self.tab = Tab::Sessions;
                    self.show_ask(&snap, None);
                    menubar::show_app();
                }
                menubar::Action::Hush(on) => {
                    self.set_hush(on);
                    // The line on the card changes.
                    ctx.request_repaint();
                }
                menubar::Action::Quit => self.wants_to_quit(ctx),
            }
        }
        // With the menu bar item in place, closing the window only hides it, and so does Command-Q.
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && self.menu_bar.is_shown() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.voice = None;
            menubar::hide_app();
        } else if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && self.side.is_busy() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.wants_to_quit(ctx);
        }
    }

    /// Quits, or asks first if something still runs in a terminal.
    fn wants_to_quit(&mut self, ctx: &egui::Context) {
        if self.side.is_busy() && self.shot_path.is_none() {
            self.side.leaving = Some(crate::side::Leave::Quit);
            menubar::show_app();
            ctx.request_repaint();
        } else {
            self.quit(ctx);
        }
    }

    pub fn quit(&mut self, ctx: &egui::Context) {
        if self.note_dirty_at.take().is_some() || self.store.waited.secs > 0.0 {
            self.store.save();
        }
        if self.shot_path.is_none() {
            self.keep_what_is_open(&self.snapshot(), true);
        }
        self.quitting = true;
        if self.settings.takes_asks() {
            ask::close();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Notifications, keep-awake and window title after each new snapshot.
    pub fn react_to_snapshot(&mut self, ctx: &egui::Context, snap: &Snapshot) {
        let offline = self.shot_path.is_some();
        let notes = self.news.collect(&snap.sessions, &self.settings);
        if !offline && !self.is_quiet() {
            for (note, sound) in notes {
                notify::send(note, sound);
            }
        }

        let any_active = snap.sessions.iter().any(|s| s.status.is_active());
        let want = match self.settings.keep_awake {
            KeepAwakeMode::Off => false,
            KeepAwakeMode::Always => true,
            KeepAwakeMode::DuringSessions => any_active,
        };
        if !offline {
            self.keep_awake.set(want);
        }

        // The window title carries the one number that matters: sessions waiting for the person.
        let mine = snap.sessions.iter().filter(|s| s.status.needs_you()).count();
        let title = match (mine, self.ko()) {
            (0, _) => String::from("DotCrew"),
            (n, true) => format!("내 차례 {n} · DotCrew"),
            (n, false) => format!("Your turn {n} · DotCrew"),
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    pub fn poll_clipboard(&mut self) {
        if !self.settings.clipboard_enabled || self.shot_path.is_some() {
            return;
        }
        if self.last_clip_poll.elapsed() < Duration::from_millis(1000) {
            return;
        }
        self.last_clip_poll = Instant::now();
        let Some(text) = services::copied_text().filter(|t| !t.trim().is_empty() && *t != self.last_clip) else { return };
        self.last_clip = text.clone();
        if self.store.clipboard.first().is_none_or(|e| e.text != text) {
            self.store.clipboard.retain(|e| e.text != text);
            self.store.clipboard.insert(0, ClipEntry { text, at: Utc::now().timestamp() });
            self.store.clipboard.truncate(50);
            self.store.save();
        }
    }

    /// `--screenshot`: draw until everything has come to rest, grab the window, save PNG, exit.
    pub fn screenshot_step(&mut self, ctx: &egui::Context) {
        let Some(path) = self.shot_path.clone() else { return };
        ctx.request_repaint();
        // start counting frames once the first scan has landed, so the picture shows real data
        let ready = self.shared.lock().unwrap().snapshot.scanned_at.is_some();
        if ready || self.started.elapsed() > Duration::from_secs(45) {
            self.frames += 1;
            self.first_frame.get_or_insert_with(Instant::now);
        }
        let taken = self.shot_image.lock().unwrap().take();
        if let Some(img) = taken {
            let [w, h] = img.resolution();
            let mut buf = Vec::with_capacity(w * h * 4);
            for p in img.pixels() {
                buf.extend_from_slice(&[p.r(), p.g(), p.b(), 255]);
            }
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            match image::save_buffer(&path, &buf, w as u32, h as u32, image::ColorType::Rgba8) {
                Ok(_) => eprintln!("saved screenshot to {}", path.display()),
                Err(e) => eprintln!("could not save screenshot: {e}"),
            }
            std::process::exit(0);
        }
        // 120 frames are two seconds, but half a minute where the screen is slow. What moves goes by the clock.
        let rests = self.frames >= 120 || self.frames >= 12 && self.first_frame.is_some_and(|at| at.elapsed() > Duration::from_millis(2500));
        if rests && !self.shot_requested {
            self.shot_requested = true;
            let slot = self.shot_image.clone();
            let c2 = ctx.clone();
            ctx.request_screenshot(move |img| {
                *slot.lock().unwrap() = Some(img);
                c2.request_repaint();
            });
        }
        if self.started.elapsed() > Duration::from_secs(90) {
            eprintln!("screenshot timed out");
            std::process::exit(2);
        }
    }
}

/// A window with DOTCREW_AT whose sample sessions take words. It has a home folder of its own.
fn is_tried_aside() -> bool {
    cfg!(debug_assertions) && ["DOTCREW_AT", "DOTCREW_DEMO", "DOTCREW_SEND"].iter().all(|n| std::env::var_os(n).is_some())
}

/// With DOTCREW_SEND=1 to 5 the sample sessions take words.
fn demo_outbox(_ko: bool) -> crate::send::Outbox {
    #[cfg(debug_assertions)]
    if let Some(which) = std::env::var("DOTCREW_SEND").ok().and_then(|w| w.parse().ok()) {
        let keys: Vec<String> = monitor::demo_sessions(_ko).into_iter().map(|s| s.key).collect();
        return crate::send::Outbox::demo(which, &keys, _ko);
    }
    Default::default()
}

/// With DOTCREW_LINE=runs, paused, failed, limit or waits the sample sessions have something to do next.
fn demo_lines(_ko: bool) -> crate::line::Lines {
    #[allow(unused_mut)]
    let mut lines = crate::line::Lines::default();
    #[cfg(debug_assertions)]
    if let Ok(state) = std::env::var("DOTCREW_LINE") {
        let tasks = if _ko { ["테스트 돌려줘", "README에 바뀐 점 적어줘", "커밋해줘"] } else { ["Run the tests", "Write down what is new in the README", "Commit this"] };
        for s in monitor::demo_sessions(_ko) {
            tasks.iter().for_each(|t| lines.add(&s.key, t));
            match state.as_str() {
                "paused" => lines.halt(&s.key, Halt::Paused),
                "failed" => lines.halt(&s.key, Halt::Failed),
                "limit" | "waits" => {
                    lines.halt(&s.key, Halt::Limit(crate::limits::Window { minutes: 300, used: 92.0, resets_at: Utc::now().timestamp() + 8000 }));
                    lines.set_goes_on(&s.key, state == "waits");
                }
                _ => {}
            }
        }
    }
    lines
}

/// With DOTCREW_KEPT=1 a sample chat was just saved.
fn demo_keeping() -> Option<(String, crate::keep::Keeping)> {
    #[cfg(debug_assertions)]
    if std::env::var_os("DOTCREW_KEPT").is_some() {
        return Some(("demo-".into(), crate::keep::Keeping::demo()));
    }
    None
}

/// The search, to look at in a debug build with DOTCREW_FIND=1 or some words.
fn demo_finding() -> Option<crate::past::Finding> {
    #[cfg(debug_assertions)]
    if std::env::var_os("DOTCREW_FIND").is_some() {
        return Some(crate::past::demo(std::env::var("DOTCREW_LANG").is_ok_and(|l| l == "ko")));
    }
    None
}

/// A step of an update to look at in a debug build: open, loading, placing, network, signature, place or start.
fn demo_step() -> Step {
    #[cfg(debug_assertions)]
    {
        use crate::install::Trouble;
        match std::env::var("DOTCREW_STEP").unwrap_or_default().as_str() {
            "loading" => return Step::Loading(0.45),
            "placing" => return Step::Placing,
            "network" => return Step::Failed(Trouble::Network),
            "signature" => return Step::Failed(Trouble::Signature),
            "place" => return Step::Failed(Trouble::Place),
            "start" => return Step::Failed(Trouble::Start),
            _ => {}
        }
    }
    Step::Rest
}

fn spawn_monitor(
    ctx: egui::Context,
    shared: Arc<Mutex<Shared>>,
    cfg: Arc<Mutex<WorkerCfg>>,
    refresh_now: Arc<Mutex<bool>>,
) {
    std::thread::spawn(move || {
        let mut mon = monitor::Monitor::new();
        let mut probe = MetricsProbe::new();
        loop {
            let c = *cfg.lock().unwrap();
            // Only new lines are read, so looking every two seconds costs little.
            let mut snap = mon.scan(c.show_resting, c.watch_codex, c.watch_wsl, c.ko);
            if !c.claude_limits {
                snap.claude_limits = None;
            }
            #[cfg(debug_assertions)]
            // 1, calm, empty, many, a login state to look at (missing, login), or update
            if let Some(demo) = std::env::var_os("DOTCREW_DEMO") {
                use crate::accounts::Login;
                snap.sessions = monitor::demo_sessions(c.ko);
                if let Some(at) = demo.to_str().and_then(|d| d.strip_prefix("ask")) {
                    ask::demo_all(&mut snap.sessions, at.parse().ok(), c.ko);
                }
                match demo.to_str() {
                    Some("calm") => snap.sessions.retain(|s| !s.status.needs_you()),
                    Some("empty") => snap.sessions.clear(),
                    Some("still") => monitor::demo_still(&mut snap.sessions),
                    Some("many") => {
                        for n in 0..3 {
                            snap.sessions.extend(monitor::demo_sessions(c.ko).into_iter().map(|mut s| {
                                s.key += &format!("-{n}");
                                s.project_name += &format!("-{n}");
                                s
                            }));
                        }
                    }
                    _ => {}
                }
                snap.stats.day = if demo == "empty" { vec![] } else { day::demo().0 };
                if demo != "empty" {
                    (snap.stats.claude, snap.stats.codex) = monitor::demo_usage();
                    day::demo_week(&mut snap.stats, &mut Default::default());
                }
                let login = match demo.to_str() {
                    Some("missing") => Login::Missing,
                    Some("login") => Login::Out,
                    _ => Login::In,
                };
                shared.lock().unwrap().update = (demo == "update").then(Update::demo);
                if login != Login::In {
                    snap.stats.claude = Default::default();
                    snap.stats.codex = Default::default();
                }
                let now = Utc::now().timestamp();
                let limits = |used, week, ago| {
                    use crate::limits::{Limits, Window};
                    let windows = vec![Window { minutes: 300, used, resets_at: now + 8000 }, Window { minutes: 10_080, used: week, resets_at: now + 300_000 }];
                    (login == Login::In).then_some(Limits { windows, at: now - ago })
                };
                (snap.claude_limits, snap.codex_limits) = (limits(62.0, 41.0, 200), limits(93.0, 37.0, 5000));
                shared.lock().unwrap().accounts = Accounts { claude: login, codex: login };
            }
            let metrics = probe.sample(mon.agents());
            {
                let mut s = shared.lock().unwrap();
                s.snapshot = snap;
                s.metrics = metrics;
            }
            ctx.request_repaint();
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(100));
                let mut r = refresh_now.lock().unwrap();
                if *r {
                    *r = false;
                    break;
                }
            }
        }
    });
}

/// Takes the permission questions of the agents, as long as the settings allow it.
fn spawn_asks(ctx: egui::Context, shared: Arc<Mutex<Shared>>, cfg: Arc<Mutex<WorkerCfg>>) {
    std::thread::spawn(move || {
        let mut desk = None;
        loop {
            if cfg.lock().unwrap().answer_here {
                let listed: Vec<String> = shared.lock().unwrap().snapshot.sessions.iter().map(|s| s.key.clone()).collect();
                let open = desk.get_or_insert_with(ask::Desk::new).look_with(|key| listed.iter().any(|l| l == key));
                let mut s = shared.lock().unwrap();
                let new = s.asks.open != open;
                s.asks.take(open);
                drop(s);
                if new {
                    ctx.request_repaint();
                }
            } else if desk.take().is_some() {
                ask::close();
                shared.lock().unwrap().asks = Asks::default();
            }
            std::thread::sleep(Duration::from_millis(if desk.is_some() { 300 } else { 1000 }));
        }
    });
}

/// Asks now and then whether the agents are logged in.
fn spawn_accounts(ctx: egui::Context, shared: Arc<Mutex<Shared>>) {
    std::thread::spawn(move || loop {
        let accounts = Accounts::check();
        shared.lock().unwrap().accounts = accounts;
        ctx.request_repaint();
        std::thread::sleep(accounts.next_check());
    });
}

/// Asks Claude Code for its limits, more often while it works, as long as the settings allow it.
fn spawn_limits(shared: Arc<Mutex<Shared>>, cfg: Arc<Mutex<WorkerCfg>>, refresh_now: Arc<Mutex<bool>>) {
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            if !cfg.lock().unwrap().claude_limits {
                last = None;
                shared.lock().unwrap().asked = Asked::NotYet;
            } else {
                let sessions = |s: &Shared| s.snapshot.sessions.iter().filter(|s| s.agent == monitor::Agent::Claude).map(|s| s.modified).max();
                let worked = sessions(&shared.lock().unwrap());
                if limits::is_due(last, worked, Utc::now().timestamp()) {
                    let at = Utc::now().timestamp();
                    let asked = limits::ask_claude();
                    last = Some((at, asked));
                    shared.lock().unwrap().asked = asked;
                    // The numbers are read with the next look at the sessions.
                    *refresh_now.lock().unwrap() = true;
                }
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

/// Looks for a new version once a day, as long as the settings allow it, and whenever the person asks for it.
fn spawn_updates(ctx: egui::Context, shared: Arc<Mutex<Shared>>, cfg: Arc<Mutex<WorkerCfg>>, looks: mpsc::Receiver<()>) {
    std::thread::spawn(move || {
        let mut last = updates::Last::load();
        let mut by_hand = false;
        loop {
            let now = Utc::now().timestamp();
            if by_hand {
                let is_answer = last.ask(now);
                let found = last.found();
                if is_answer && found.is_some() {
                    updates::want();
                }
                let mut shared = shared.lock().unwrap();
                shared.check = if is_answer { last.check() } else { updates::Check::Failed };
                (shared.update, shared.asked_by_hand) = (found, true);
            } else if cfg.lock().unwrap().look_for_updates {
                let has_asked = last.refresh(now);
                let mut shared = shared.lock().unwrap();
                shared.update = last.found();
                if has_asked {
                    shared.asked_by_hand = false;
                }
                // What a click has just brought stays there to be read, and so does a click that waits for its answer.
                if has_asked && shared.check != updates::Check::Asking || shared.check == updates::Check::Rest {
                    shared.check = last.check();
                }
            }
            ctx.request_repaint();
            by_hand = match looks.recv_timeout(updates::NAP) {
                Ok(()) => {
                    // Several clicks are one question.
                    while looks.try_recv().is_ok() {}
                    true
                }
                Err(mpsc::RecvTimeoutError::Timeout) => false,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            };
        }
    });
}
