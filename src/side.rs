//! What stands to the right of a chat: terminals in the folder of the project, and a browser for its page. Each project
//! has its own. Folded away they go on; only the cross of a tab and the end of the app stop them.

use crate::app::DeckApp;
use crate::chat::{button, grip};
use crate::facts::{Facts, Made};
use crate::hand::{Hand, Reply};
use crate::icons::{self, Icon};
use crate::monitor::Session;
use crate::panes::{self, Drop, Panes, Spot};
use crate::screen::{self, Eye};
use crate::send::{Outbox, Shown, Wish};
use crate::services;
use crate::settings::{tr, Lang};
use crate::term::Shell;
use crate::theme::*;
use crate::ui::{bold, quiet_button};
use crate::web::{self, Page, State};
use egui::{Align, FontId, Frame, Label, Layout, Margin, Rect, RichText, Stroke, Ui, Vec2};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

/// The least the chat, the list and this need next to each other.
const CHAT: f32 = 360.0;
const LIST: f32 = 180.0;
const LEAST: f32 = 300.0;
/// With less than this the list goes away instead.
const GOOD: f32 = 420.0;
/// So many pages stay as they are while they are out of sight. A browser takes a lot of memory.
const PAGES: usize = 3;
/// The row with the tabs, at the top of the side and in a pane below another one.
const ROW: f32 = 50.0;
const LOW_ROW: f32 = 42.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
enum Tab {
    Shell(u32),
    Page,
    /// What the session does in the background, and what it has made.
    Info,
}

/// One terminal, by its number.
struct Desk {
    number: u32,
    shell: Shell,
    eye: Eye,
    /// The agent that was started with it.
    agent: Option<&'static str>,
    /// What was started with it.
    command: Option<String>,
    since: Instant,
    /// When it was asked last whether something runs, and what came of it. On Windows that looks at all processes.
    looked: Cell<Option<(Instant, bool)>>,
}

impl Desk {
    fn new(number: u32, shell: Shell, command: Option<&str>) -> Desk {
        Desk { number, shell, eye: Eye::default(), agent: command.map(agent_of), command: command.map(String::from), since: Instant::now(), looked: Cell::new(None) }
    }

    /// Whether the agent that was started with it still runs.
    fn has_agent(&self) -> bool {
        if self.agent.is_none() || self.shell.has_ended() {
            return false;
        }
        // The shell reads the settings of the person first.
        if self.since.elapsed() < Duration::from_secs(10) {
            return true;
        }
        if let Some((_, runs)) = self.looked.get().filter(|(at, _)| at.elapsed() < Duration::from_secs(1)) {
            return runs;
        }
        let runs = self.shell.is_busy();
        self.looked.set(Some((Instant::now(), runs)));
        runs
    }
}

fn agent_of(command: &str) -> &'static str {
    if command.starts_with("codex") { "Codex" } else { "Claude Code" }
}

/// What the person can open here.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Open {
    Shell,
    Page,
    Info,
    /// The page above a terminal.
    Both,
    /// Both stay, but only one of them is on the screen.
    Single,
}

/// What a project has here.
struct Room {
    shown: bool,
    tab: Tab,
    desks: Vec<Desk>,
    /// The number of a terminal that starts as soon as it is known how much room there is.
    begin: Option<u32>,
    /// What runs in it first.
    command: Option<String>,
    /// Terminals of an earlier run. Each starts anew once it is seen.
    waiting: Vec<u32>,
    /// The page of an earlier run. It loads once it is seen.
    later: Option<String>,
    /// All of this goes out of sight as soon as the agent in it is ready, because the person has not opened it.
    folds: bool,
    page: Page,
    has_page: bool,
    has_info: bool,
    panes: Panes<Tab>,
    /// Without room for all panes there is one with all tabs.
    fits: bool,
    /// The tab that the person pulls somewhere else.
    pulled: Option<Tab>,
    /// The terminal whose cross was clicked although something runs there.
    ends: Option<u32>,
    trouble: Option<String>,
    /// A session wants to read and use this site, and waits for the person.
    asks: Option<(String, String)>,
    /// Sessions, and the sites here that they may use or not. Forgotten when DotCrew ends.
    allowed: HashSet<(String, String)>,
    refused: HashSet<(String, String)>,
    /// A session is at work in the page.
    hand: bool,
    used: Instant,
    /// Before the info came with its button: the tab that was in front, and whether the side was there at all.
    before: Option<(Tab, bool)>,
}

impl Room {
    fn new() -> Room {
        Room {
            shown: true,
            tab: Tab::Page,
            desks: Vec::new(),
            begin: None,
            command: None,
            waiting: Vec::new(),
            later: None,
            folds: false,
            page: Page::default(),
            has_page: false,
            has_info: false,
            panes: Panes::default(),
            fits: true,
            pulled: None,
            ends: None,
            trouble: None,
            asks: None,
            allowed: HashSet::new(),
            refused: HashSet::new(),
            hand: false,
            used: Instant::now(),
            before: None,
        }
    }

    /// All terminals, with the one that is about to start.
    fn numbers(&self) -> Vec<u32> {
        self.desks.iter().map(|d| d.number).chain(self.waiting.iter().copied()).chain(self.begin).collect()
    }

    fn is_empty(&self) -> bool {
        self.numbers().is_empty() && !self.has_page && !self.has_info
    }

    /// What is new gets its tab next to this one.
    fn open(&mut self, what: Open, near: Option<Tab>) {
        (self.shown, self.folds, self.before) = (true, false, None);
        match what {
            Open::Shell => self.one_more(near),
            Open::Page => self.show_page(near),
            Open::Info => {
                self.has_info = true;
                self.put(Tab::Info, near);
            }
            Open::Both => {
                self.has_page = true;
                if self.numbers().is_empty() {
                    self.begin = Some(1);
                }
                let shells: Vec<Tab> = self.numbers().into_iter().map(Tab::Shell).collect();
                let on = shells.iter().copied().find(|t| *t == self.tab).unwrap_or(shells[shells.len() - 1]);
                let below = shells.into_iter().chain(self.has_info.then_some(Tab::Info)).collect();
                self.panes = Panes::two(true, 0.55, Panes::single(vec![Tab::Page], Tab::Page), Panes::single(below, on));
                self.turn_to(on);
            }
            Open::Single => self.panes = Panes::single(self.panes.all(), self.tab),
        }
    }

    /// The button for the infos: shows them, and afterwards everything is as it was.
    fn turn_info(&mut self) {
        if self.shown && self.sees(Tab::Info) {
            let before = self.before.take();
            self.close(Tab::Info, true);
            if let Some((tab, was_shown)) = before {
                if self.panes.all().contains(&tab) {
                    self.turn_to(tab);
                }
                self.shown &= was_shown;
            }
        } else {
            let before = (!self.is_empty()).then_some((self.tab, self.shown));
            self.open(Open::Info, None);
            self.before = before;
        }
    }

    fn one_more(&mut self, near: Option<Tab>) {
        let number = self.begin.unwrap_or_else(|| self.free_number());
        (self.begin, self.command, self.trouble) = (Some(number), None, None);
        self.put(Tab::Shell(number), near);
    }

    /// A terminal of its own for this command. Gives back its number.
    fn run(&mut self, command: &str) -> u32 {
        let was_open = self.shown && !self.is_empty();
        self.open(Open::Shell, None);
        self.command = Some(command.into());
        self.folds = !was_open;
        self.begin.unwrap_or_default()
    }

    /// A terminal that runs already. It does not come to the front.
    fn take_in(&mut self, shell: Shell, command: &str) -> u32 {
        let (number, tab, was_empty) = (self.free_number(), self.tab, self.is_empty());
        self.desks.push(Desk::new(number, shell, Some(command)));
        self.put(Tab::Shell(number), None);
        if !was_empty {
            self.turn_to(tab);
        }
        number
    }

    /// What stands on this tab.
    fn name(&self, tab: Tab, lang: Lang) -> String {
        let shell = tr(lang, "터미널", "Terminal");
        let agent = |n: u32| match self.desks.iter().find(|d| d.number == n) {
            Some(desk) => desk.agent.filter(|_| desk.has_agent()),
            None if self.begin == Some(n) => self.command.as_deref().map(agent_of),
            None => None,
        };
        let number = match tab {
            Tab::Shell(number) => number,
            Tab::Page => return tr(lang, "브라우저", "Browser").into(),
            Tab::Info => return tr(lang, "정보", "Info").into(),
        };
        let own = agent(number);
        let alike: Vec<u32> = self.numbers().into_iter().filter(|n| agent(*n) == own).collect();
        // One needs no number.
        match (own, &alike[..]) {
            (Some(name), [_]) => name.into(),
            (Some(name), _) => format!("{name} {}", alike.iter().position(|n| *n == number).unwrap_or(0) + 1),
            (None, [1]) => shell.into(),
            (None, _) => format!("{shell} {number}"),
        }
    }

    fn show_page(&mut self, near: Option<Tab>) {
        self.has_page = true;
        self.put(Tab::Page, near);
    }

    fn put(&mut self, tab: Tab, near: Option<Tab>) {
        if !self.panes.all().contains(&tab) {
            self.panes.add(tab, near.or(Some(self.tab)));
        }
        self.turn_to(tab);
    }

    fn turn_to(&mut self, tab: Tab) {
        (self.tab, self.ends) = (tab, None);
        self.panes.turn_to(tab);
        if let Tab::Shell(number) = tab {
            if let Some(desk) = self.desks.iter_mut().find(|d| d.number == number) {
                desk.eye.wanted = true;
            }
        }
    }

    /// Whether this is on the screen while the room is.
    fn sees(&self, tab: Tab) -> bool {
        if self.fits { self.panes.seen().contains(&tab) } else { self.tab == tab }
    }

    /// Lets a session do the next step in the page, if the person sees it and has allowed this site. Asks them otherwise.
    fn lend(&mut self, session: &str, hand: &mut Hand, is_seen: bool, age: Duration, ctx: &egui::Context) -> Option<Reply> {
        if !is_seen {
            return (age > Duration::from_millis(1500)).then(|| Reply::just("unseen"));
        }
        if !self.has_page {
            return Some(Reply::just("empty"));
        }
        match self.page.state() {
            State::Empty => return Some(Reply::just("empty")),
            State::Silent(_) => return Some(Reply::just("silent")),
            State::Trouble(_) => return Some(Reply::just("trouble")),
            State::Asking | State::Shown => {}
        }
        if !hand.has_begun() && !(self.shown && self.sees(Tab::Page)) {
            (self.shown, self.folds) = (true, false);
            self.turn_to(Tab::Page);
        }
        if !self.page.is_seen() {
            return None;
        }
        let site = self.page.site()?;
        let who = (session.to_string(), site);
        if !self.allowed.contains(&who) {
            if hand.has_begun() {
                // A click has led somewhere else. While it still loads it may come back.
                return (!hand.rests() || !self.page.is_loading()).then(|| Reply::just("left"));
            }
            // A no stays a no, however often it is asked, until the person changes it above the page.
            if self.refused.contains(&who) {
                return Some(Reply::just("refused"));
            }
            if self.asks.as_ref() != Some(&who) {
                self.asks = Some(who);
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
            }
            return None;
        }
        if !hand.has_begun() && !self.page.is_loaded() && !self.page.takes_long(Duration::from_secs(6)) {
            return None;
        }
        let reply = hand.go_on(&self.page, &who.1)?;
        Some(if reply.state == "elsewhere" { Reply::just("left") } else { reply })
    }

    /// Why it took so long.
    fn late(&self, session: &str, is_seen: bool) -> Reply {
        Reply::just(match &self.asks {
            Some((who, _)) if who == session => "asks",
            _ if !is_seen => "unseen",
            _ => "busy",
        })
    }

    /// The cross of a tab. Something that still runs in a terminal is asked about first.
    fn close(&mut self, tab: Tab, sure: bool) {
        match tab {
            Tab::Page => (self.page, self.has_page, self.asks, self.later) = (Page::default(), false, None, None),
            Tab::Info => self.has_info = false,
            Tab::Shell(number) => {
                if !sure && self.desks.iter().any(|d| d.number == number && d.shell.is_busy()) {
                    self.turn_to(tab);
                    self.ends = Some(number);
                    return;
                }
                self.desks.retain(|d| d.number != number);
                self.waiting.retain(|n| *n != number);
                if self.begin == Some(number) {
                    (self.begin, self.command, self.trouble) = (None, None, None);
                }
            }
        }
        self.tidy();
    }

    /// Shells end by themselves when the person writes "exit". What is gone gives its place to something else, and
    /// without anything the whole side goes away.
    fn tidy(&mut self) {
        self.desks.retain(|d| !d.shell.has_ended());
        let numbers = self.numbers();
        self.ends = self.ends.filter(|n| numbers.contains(n));
        for tab in self.panes.all() {
            let is_there = match tab {
                Tab::Shell(number) => numbers.contains(&number),
                Tab::Page => self.has_page,
                Tab::Info => self.has_info,
            };
            if is_there {
                continue;
            }
            let next = self.panes.remove(tab);
            self.pulled = self.pulled.filter(|t| *t != tab);
            if self.tab == tab {
                match next.or(self.panes.seen().first().copied()) {
                    Some(next) => self.turn_to(next),
                    None => self.shown = false,
                }
            }
        }
    }

    /// Where the pulled tab would go from here, and how it would look.
    fn drop_here(&self, at: egui::Pos2, spots: &[Spot<Tab>], rows: &[(Tab, Rect)], whole: Rect) -> Option<(Panes<Tab>, Mark)> {
        let tab = self.pulled.filter(|_| self.fits)?;
        let spot = spots.iter().find(|s| s.rect.contains(at))?;
        let pane = spot.on?;
        let row = row_height(spot.rect, whole);
        let place = |next: &Panes<Tab>| next.spread(whole).0.into_iter().find(|s| s.on == Some(tab)).map(|s| s.rect);
        if at.y < spot.rect.top() + row {
            let others: Vec<Rect> = rows.iter().filter(|(t, _)| *t != tab && spot.tabs.contains(t)).map(|r| r.1).collect();
            let i = others.iter().filter(|r| r.center().x < at.x).count();
            let next = self.panes.moved(tab, pane, Drop::Among(i))?;
            let x = others.get(i).map(|r| r.left() - 2.0).or(others.last().map(|r| r.right() + 2.0))?;
            let y = others.first()?.y_range();
            return Some((next, Mark::Line(x, y)));
        }
        let body = spot.rect.with_min_y(spot.rect.top() + row);
        // Where there is no room for one more pane, the tab goes among the others.
        let next = [panes::drop_at(body, at), Drop::Among(usize::MAX)].into_iter().filter_map(|to| self.panes.moved(tab, pane, to)).find(|n| n.fits(whole.size()))?;
        let area = place(&next)?;
        Some((next, Mark::Area(area)))
    }

    /// As it is, for the next start. Agents are kept elsewhere, because they need the person to go on.
    fn place(&self) -> Option<Place> {
        let runs = |d: &&Desk| !d.has_agent();
        let begins = self.begin.filter(|_| self.command.is_none());
        let shells: Vec<u32> = self.desks.iter().filter(runs).map(|d| d.number).chain(self.waiting.iter().copied()).chain(begins).collect();
        if shells.is_empty() && !self.has_page && !self.has_info {
            return None;
        }
        let mut panes = self.panes.clone();
        for tab in panes.all() {
            if matches!(tab, Tab::Shell(n) if !shells.contains(&n)) {
                panes.remove(tab);
            }
        }
        let tab = Some(self.tab).filter(|t| panes.all().contains(t)).or(panes.seen().first().copied())?;
        let page = self.later.clone().or_else(|| self.page.url());
        Some(Place { shown: self.shown && !self.folds, tab, shells, has_page: self.has_page, has_info: self.has_info, page, panes })
    }

    /// The same, after a new start.
    fn again(place: &Place) -> Room {
        let mut room = Room { shown: place.shown, tab: place.tab, has_page: place.has_page, has_info: place.has_info, later: place.page.clone().filter(|_| place.has_page), ..Room::new() };
        for number in &place.shells {
            if !room.waiting.contains(number) {
                room.waiting.push(*number);
            }
        }
        // Whatever the file says, each thing has one tab.
        let own: Vec<Tab> = room.waiting.iter().map(|n| Tab::Shell(*n)).chain(room.has_page.then_some(Tab::Page)).chain(room.has_info.then_some(Tab::Info)).collect();
        let saved = place.panes.all();
        let is_whole = saved.len() == own.len() && own.iter().all(|t| saved.contains(t)) && saved.contains(&room.tab);
        if is_whole {
            room.panes = place.panes.clone();
        } else if let Some(first) = own.first() {
            room.tab = if own.contains(&room.tab) { room.tab } else { *first };
            room.panes = Panes::single(own, room.tab);
        }
        room
    }

    fn free_number(&self) -> u32 {
        let numbers = self.numbers();
        (1..).find(|n| !numbers.contains(n)).unwrap_or(1)
    }
}

/// What shows where a pulled tab goes.
#[derive(PartialEq, Debug)]
enum Mark {
    Line(f32, egui::Rangef),
    Area(Rect),
}

fn row_height(pane: Rect, whole: Rect) -> f32 {
    if pane.top() > whole.top() + 1.0 { LOW_ROW } else { ROW }
}

/// What the person wants although something still runs in a terminal.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Leave {
    Quit,
    Update,
}

/// Which links in a chat lead here.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Catch {
    #[default]
    Nothing,
    /// Those to a page on this computer.
    Here,
    /// All of them, with what stands below the address.
    All(&'static str),
}

thread_local! {
    /// What leads here now, and the address that was clicked.
    static CAUGHT: std::cell::RefCell<(Catch, Option<String>)> = const { std::cell::RefCell::new((Catch::Nothing, None)) };
}

fn is_caught(which: Catch, url: &str) -> bool {
    match which {
        Catch::Nothing => false,
        Catch::Here => web::is_here(url),
        Catch::All(_) => web::is_web(url),
    }
}

/// From now on, until `caught_page`.
pub fn catch_pages(which: Catch) {
    CAUGHT.set((which, None));
}

pub fn caught_page() -> Option<String> {
    CAUGHT.take().1
}

/// `false` if it has to open somewhere else.
pub fn takes_page(url: &str) -> bool {
    CAUGHT.with_borrow_mut(|c| {
        let caught = is_caught(c.0, url);
        if caught {
            c.1 = Some(url.into());
        }
        caught
    })
}

/// How this link opens in the browser of the person instead.
pub fn hint(url: &str) -> &'static str {
    CAUGHT.with_borrow(|c| match c.0 {
        Catch::All(hint) if web::is_web(url) => hint,
        _ => "",
    })
}

/// What stands beside the chats of a project, for the next start.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Place {
    shown: bool,
    tab: Tab,
    /// The numbers of the terminals.
    shells: Vec<u32>,
    has_page: bool,
    #[serde(default)]
    has_info: bool,
    page: Option<String>,
    panes: Panes<Tab>,
}

#[derive(Default)]
pub struct Side {
    rooms: HashMap<String, Room>,
    web: Option<wry::WebContext>,
    pub leaving: Option<Leave>,
    /// The project whose page was on the screen last.
    seen: Option<String>,
    /// Pages that a session has asked for, and their projects.
    opening: Vec<(Wish, String)>,
    /// What sessions do in a page, and their projects. One after the other.
    hands: Vec<(Wish, String, Hand)>,
    /// The chat on the screen with the new files among its changes, while the side is drawn.
    pub about: Option<(Session, Vec<Made>)>,
    pub facts: Option<Facts>,
}

/// Sessions without a folder of their own have one place each.
pub fn place_of(s: &Session) -> &str {
    if s.project_path.is_empty() { &s.key } else { &s.project_path }
}

/// How wide the list and this are in a window with so much room. Without room for all three the list goes away.
pub fn columns(room: f32, list: f32, pulled: f32) -> (Option<f32>, f32) {
    let list = (room >= LIST + CHAT + GOOD).then(|| list.min(room - CHAT - GOOD).round());
    let rest = room - list.unwrap_or(0.0);
    let own = if pulled > 0.0 { pulled } else { rest * 0.5 };
    (list, own.min(rest - CHAT).max(LEAST).round())
}

/// What a session hears about its page. `None`: it is too early to say.
fn became(state: &State, loaded: bool, seen: bool, age: Duration, late: bool) -> Option<Shown> {
    match state {
        State::Trouble(_) => Some(Shown::Trouble),
        // The window needs a moment to draw it. Only then it loads.
        _ if !seen => (age > Duration::from_millis(1500)).then_some(Shown::Later),
        State::Silent(_) => Some(Shown::Silent),
        State::Shown if loaded => Some(Shown::Shown),
        _ => late.then_some(Shown::Loading),
    }
}

impl Side {
    pub fn is_shown(&self, place: &str) -> bool {
        self.rooms.get(place).is_some_and(|r| r.shown)
    }

    /// Whether the person sees what this session does and has made.
    pub fn shows_facts(&self, place: &str) -> bool {
        self.rooms.get(place).is_some_and(|r| r.shown && r.sees(Tab::Info))
    }

    /// Folds away what is open beside this chat, or shows it again. `false` if nothing is.
    fn toggle(&mut self, place: &str) -> bool {
        let Some(room) = self.rooms.get_mut(place).filter(|r| !r.is_empty()) else { return false };
        (room.shown, room.folds, room.before) = (!room.shown, false, None);
        room.turn_to(room.tab);
        true
    }

    fn has_any(&self, place: &str) -> bool {
        self.rooms.get(place).is_some_and(|r| !r.is_empty())
    }

    fn open(&mut self, place: &str, what: Open) {
        self.rooms.entry(place.into()).or_insert_with(Room::new).open(what, None);
    }

    /// Starts an agent in a terminal of this folder. Gives back the number of the terminal.
    pub fn run(&mut self, place: &str, command: &str) -> u32 {
        self.rooms.entry(place.into()).or_insert_with(Room::new).run(command)
    }

    /// What is open now, for the next start.
    pub fn places(&self) -> BTreeMap<String, Place> {
        self.rooms.iter().filter_map(|(place, room)| Some((place.clone(), room.place()?))).collect()
    }

    /// What was open before. A folder that is gone takes its things along.
    pub fn restore(&mut self, places: &BTreeMap<String, Place>) {
        for (place, saved) in places.iter().filter(|(p, _)| !crate::wsl::is_inside(p) && std::path::Path::new(p).exists()) {
            let room = Room::again(saved);
            if !room.is_empty() {
                self.rooms.insert(place.clone(), room);
            }
        }
    }

    /// The agents that run here: the folder, the process of the shell, and what was started in it.
    pub fn agents(&self) -> Vec<(String, u32, Option<String>)> {
        let of = |(place, room): (&String, &Room)| room.desks.iter().filter(|d| d.has_agent()).map(|d| (place.clone(), d.shell.pid, d.command.clone())).collect::<Vec<_>>();
        self.rooms.iter().flat_map(of).collect()
    }

    /// The terminal in which this was started and still runs, or is about to.
    fn has_begun(&self, place: &str, command: &str) -> Option<u32> {
        let room = self.rooms.get(place)?;
        let begins = room.begin.filter(|_| room.command.as_deref() == Some(command));
        begins.or(room.desks.iter().find(|d| d.command.as_deref() == Some(command) && d.has_agent()).map(|d| d.number))
    }

    /// Whether the agent that was started in this terminal still runs, or is about to.
    pub fn has_agent(&self, place: &str, number: u32) -> bool {
        self.rooms.get(place).is_some_and(|r| r.begin == Some(number) || r.desks.iter().any(|d| d.number == number && d.has_agent()))
    }

    /// The agent here takes words in the chat, so its terminal is no longer needed. It goes on out of sight.
    /// `false` if it stays.
    pub fn is_ready(&mut self, place: &str) -> bool {
        let Some(room) = self.rooms.get_mut(place).filter(|r| r.folds) else { return false };
        (room.shown, room.folds) = (false, false);
        true
    }

    /// How many agents would end with the app, and whether something else would.
    fn at_stake(&self) -> (usize, bool) {
        let desks = || self.rooms.values().flat_map(|r| &r.desks);
        (desks().filter(|d| d.has_agent()).count(), desks().any(|d| !d.has_agent() && d.shell.is_busy()))
    }

    /// Shows an address in the browser of this project.
    pub fn browse(&mut self, s: &Session, url: &str, ctx: &egui::Context) {
        let room = self.rooms.entry(place_of(s).into()).or_insert_with(Room::new);
        room.open(Open::Page, None);
        room.page.go(url, ctx);
    }

    /// Opens the pages that sessions want to show, and tells them what became of them.
    pub fn serve(&mut self, outbox: &mut Outbox, sessions: &[Session], ctx: &egui::Context) {
        let answer = |outbox: &Outbox, wish: &Wish, shown, title: &str| outbox.answer(wish, shown, title);
        for wish in std::mem::take(&mut outbox.wishes) {
            if let Some(act) = wish.act.clone() {
                match sessions.iter().find(|s| crate::send::id_of(&s.key) == Some(&wish.session)) {
                    Some(s) => self.hands.push((wish, place_of(s).into(), Hand::new(act))),
                    None if wish.is_late() => outbox.reply(&wish, &Reply::just(Shown::Unknown.word()), ""),
                    None => outbox.wishes.push(wish),
                }
                continue;
            }
            let Some(url) = web::address(&wish.url) else {
                answer(outbox, &wish, Shown::Wrong, "");
                continue;
            };
            match sessions.iter().find(|s| crate::send::id_of(&s.key) == Some(&wish.session)) {
                Some(s) => {
                    self.browse(s, &url, ctx);
                    // The same project has only one page.
                    let place = place_of(s).to_string();
                    let (before, rest) = std::mem::take(&mut self.opening).into_iter().partition(|(_, p)| *p == place);
                    self.opening = rest;
                    let before: Vec<_> = before;
                    before.iter().for_each(|(w, _)| answer(outbox, w, Shown::Loading, ""));
                    self.opening.push((wish, place));
                }
                None if wish.is_late() => answer(outbox, &wish, Shown::Unknown, ""),
                None => outbox.wishes.push(wish),
            }
        }
        self.work(outbox, ctx);
        if self.opening.is_empty() {
            return;
        }
        let hidden = crate::menubar::is_hidden();
        let opening = std::mem::take(&mut self.opening);
        for (wish, place) in opening {
            let is_seen = !hidden && self.seen.as_ref() == Some(&place);
            let page = self.rooms.get(&place).map(|r| &r.page);
            let became = page.and_then(|p| became(p.state(), p.is_loaded(), is_seen, wish.age(), wish.is_late()));
            match (became, page) {
                (Some(shown), Some(page)) => answer(outbox, &wish, shown, if shown == Shown::Shown { page.title() } else { String::new() }.as_str()),
                (_, None) => answer(outbox, &wish, Shown::Later, ""),
                (None, _) => self.opening.push((wish, place)),
            }
        }
        // The page goes on while nothing else happens in the window.
        ctx.request_repaint_after(Duration::from_millis(300));
    }

    /// What sessions do in the pages here goes on by one step.
    fn work(&mut self, outbox: &Outbox, ctx: &egui::Context) {
        let mut busy = HashSet::new();
        for (wish, place, mut hand) in std::mem::take(&mut self.hands) {
            let is_first = busy.insert(place.clone());
            let is_seen = !crate::menubar::is_hidden() && self.seen.as_ref() == Some(&place);
            let room = self.rooms.entry(place.clone()).or_insert_with(Room::new);
            let reply = if is_first { room.lend(&wish.session, &mut hand, is_seen, wish.age(), ctx) } else { None };
            let reply = reply.or_else(|| wish.is_late().then(|| room.late(&wish.session, is_seen)));
            match reply {
                Some(reply) => {
                    // The address of a site that is not allowed is none of its business.
                    let url = room.page.url().filter(|u| web::site_of(u).is_some_and(|site| room.allowed.contains(&(wish.session.clone(), site)))).unwrap_or_default();
                    outbox.reply(&wish, &reply, &url.chars().take(500).collect::<String>());
                }
                None => self.hands.push((wish, place, hand)),
            }
        }
        for (place, room) in &mut self.rooms {
            room.hand = self.hands.iter().any(|(_, p, hand)| p == place && hand.has_begun());
        }
        if !self.hands.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
    }

    /// Whether a session waits for its page.
    pub fn is_opening(&self) -> bool {
        !self.opening.is_empty() || !self.hands.is_empty()
    }

    /// For tries of the program: the folders, what is open there, and what stands on their tabs.
    #[cfg(debug_assertions)]
    pub fn about(&self) -> String {
        let of = |(place, r): (&String, &Room)| format!("{} shown {} {:?}", place.rsplit('/').next().unwrap_or(place), r.shown, r.numbers().iter().map(|n| r.name(Tab::Shell(*n), Lang::En)).collect::<Vec<_>>());
        self.rooms.iter().map(of).collect::<Vec<_>>().join("; ")
    }

    /// Whether a tab is on its way to another place.
    pub fn is_pulled(&self) -> bool {
        self.rooms.values().any(|r| r.pulled.is_some())
    }

    /// The terminal in which this process runs comes to the front of its project.
    pub fn show_process(&mut self, pid: u32) -> bool {
        let above = services::parents(pid);
        for room in self.rooms.values_mut() {
            if let Some(number) = room.desks.iter().find(|d| above.contains(&d.shell.pid)).map(|d| d.number) {
                (room.shown, room.folds) = (true, false);
                room.turn_to(Tab::Shell(number));
                return true;
            }
        }
        false
    }

    /// Whether something would end with the app.
    pub fn is_busy(&self) -> bool {
        self.rooms.values().flat_map(|r| &r.desks).any(|d| d.shell.is_busy())
    }

    /// After everything of a frame was drawn: the pages go where they belong, and what nobody sees is quiet.
    pub fn settle(&mut self, frame: &eframe::Frame, ctx: &egui::Context, seen: Option<String>, lang: Lang) {
        // A page lies above everything of ours, menus too.
        let covered = self.leaving.is_some() || self.is_pulled() || egui::Popup::is_any_open(ctx);
        let clicked = ctx.input(|i| i.pointer.any_pressed());
        for (place, room) in &mut self.rooms {
            room.tidy();
            let is_seen = seen.as_deref() == Some(place.as_str()) && room.shown;
            for desk in &room.desks {
                desk.shell.show(is_seen && room.sees(Tab::Shell(desk.number)));
            }
            if is_seen {
                room.used = Instant::now();
            } else {
                room.pulled = None;
            }
            // Only made when there is a page to show.
            if room.page.is_made() || room.page.state() == &State::Shown {
                let web = self.web.get_or_insert_with(|| wry::WebContext::new(Some(crate::settings::data_dir().join("browser"))));
                room.page.settle(frame, ctx, web, covered, lang);
                if clicked {
                    room.page.give_back_keys();
                }
            }
        }
        self.seen = seen;
        // Nobody has looked at it for a while, so nothing needs to be read.
        self.facts.take_if(|f| f.used.elapsed() > Duration::from_secs(10));
        let mut made: Vec<(Instant, &mut Room)> = self.rooms.values_mut().filter(|r| r.page.is_made()).map(|r| (r.used, r)).collect();
        if made.len() > PAGES {
            made.sort_by_key(|m| std::cmp::Reverse(m.0));
            made.into_iter().skip(PAGES).for_each(|(_, r)| r.page.sleep());
        }
    }
}

/// What the person did with a tab.
#[derive(PartialEq)]
enum Hit {
    Nothing,
    Turn,
    Close,
    /// Begins to move it.
    Pull,
}

/// A tab for one of the things that stand here, with a cross that ends it.
fn tab(ui: &mut Ui, id: egui::Id, text: &str, on: bool, end: &str) -> (Hit, Rect) {
    const CROSS: f32 = 20.0;
    let ink = if on { hues().text } else { hues().dim };
    let words = ui.painter().layout_no_wrap(text.into(), if on { bold(13.0) } else { FontId::proportional(13.0) }, ink);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(10.0 + words.size().x + 4.0 + CROSS + 4.0, 28.0), egui::Sense::hover());
    let whole = ui.interact(rect, id, egui::Sense::click_and_drag());
    whole.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, text));
    let cross = Rect::from_center_size(egui::pos2(rect.right() - 4.0 - CROSS / 2.0, rect.center().y), Vec2::splat(CROSS));
    let close = ui.interact(cross, whole.id.with("cross"), egui::Sense::click());
    close.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{end}: {text}")));
    if on || whole.hovered() || close.hovered() {
        ui.painter().rect_filled(rect, 7.0, if on { hues().selected } else { hues().card_hi });
    }
    if close.hovered() {
        ui.painter().rect_filled(cross, 5.0, hues().control);
    }
    ui.painter().galley(egui::pos2(rect.left() + 10.0, rect.center().y - words.size().y / 2.0), words, ink);
    icons::paint(ui.painter(), Icon::Close, Rect::from_center_size(cross.center(), Vec2::splat(8.0)), if close.hovered() { hues().text } else { hues().dim });
    let hit = match () {
        _ if close.clicked() => Hit::Close,
        _ if whole.clicked() => Hit::Turn,
        _ if whole.drag_started_by(egui::PointerButton::Primary) => Hit::Pull,
        _ => Hit::Nothing,
    };
    close.on_hover_text(end);
    (hit, rect)
}

/// The menu with what can be opened here.
fn choose(from: &egui::Response, align: egui::RectAlign, (has_page, has_info): (bool, bool), tabs: usize, is_split: bool, lang: Lang) -> Option<Open> {
    let t = |ko, en| tr(lang, ko, en);
    let frame = Frame::NONE.fill(hues().card).stroke(Stroke::new(1.0, hues().control_border)).corner_radius(10.0).inner_margin(Margin::same(6));
    let mut all = vec![(Open::Shell, Icon::Shell, t("터미널", "Terminal"), t("프로젝트 폴더에서 열려요", "In the folder of the project"))];
    if !has_page {
        all.push((Open::Page, Icon::Web, t("브라우저", "Browser"), t("개발 서버나 웹 페이지를 봐요", "For your own server or any web page")));
    }
    if !has_info {
        all.push((Open::Info, Icon::Info, t("정보", "Info"), t("뒤에서 하는 일과 만든 파일", "Work in the background, and new files")));
    }
    all.push(match is_split {
        true => (Open::Single, Icon::Side, t("하나씩 보기", "One at a time"), t("탭으로 바꿔 가며 봐요", "The tabs change what you see")),
        false => (Open::Both, Icon::Split, t("위아래로 함께 보기", "Both at once"), t("위에 브라우저, 아래에 터미널", "The browser above a terminal")),
    });
    let shown = egui::Popup::menu(from).align(align).gap(4.0).frame(frame).width(244.0).show(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let chosen = all.into_iter().filter(|(_, icon, title, sub)| choice(ui, *icon, title, sub)).map(|(what, ..)| what).last();
        if tabs > 1 {
            Frame::NONE.inner_margin(Margin { left: 10, right: 10, top: 6, bottom: 6 }).show(ui, |ui| {
                ui.add(Label::new(RichText::new(t("탭을 끌면 원하는 자리로 옮길 수 있어요", "Pull a tab to put it somewhere else")).size(13.0).color(hues().faint)).wrap());
            });
        }
        chosen
    });
    shown.and_then(|s| s.inner)
}

fn choice(ui: &mut Ui, icon: Icon, title: &str, sub: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect, 7.0, hues().card_hi);
    }
    icons::paint(ui.painter(), icon, Rect::from_center_size(egui::pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(16.0)), hues().accent);
    let left = rect.left() + 40.0;
    ui.painter().text(egui::pos2(left, rect.top() + 16.0), egui::Align2::LEFT_CENTER, title, bold(14.0), hues().text);
    ui.painter().text(egui::pos2(left, rect.top() + 34.0), egui::Align2::LEFT_CENTER, sub, FontId::proportional(13.0), hues().dim);
    resp.clicked()
}

/// An icon whose words stand above it: below there is the page, which covers everything of ours.
fn tool(ui: &mut Ui, icon: Icon, on: bool, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), if on { egui::Sense::click() } else { egui::Sense::hover() });
    if on && resp.hovered() {
        ui.painter().rect_filled(rect, 7.0, hues().card_hi);
    }
    icons::paint(ui.painter(), icon, Rect::from_center_size(rect.center(), Vec2::splat(16.0)), if on { hues().dim } else { hues().track });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, tip));
    let clicked = resp.clicked();
    let mut tooltip = egui::Tooltip::for_enabled(&resp);
    tooltip.popup = tooltip.popup.align(egui::RectAlign::TOP);
    tooltip.show(|ui| ui.label(tip));
    clicked
}

impl DeckApp {
    /// The button above a chat that opens and folds this.
    pub fn side_button(&mut self, ui: &mut Ui, place: &str) {
        let on = self.side.is_shown(place);
        let has_any = self.side.has_any(place);
        let tip = match () {
            _ if on => self.t("옆 칸 접기. 하던 일은 계속돼요", "Fold the side away. Everything goes on"),
            _ if has_any => self.t("옆 칸 다시 보기", "Show the side again"),
            _ => self.t("옆에 터미널, 브라우저, 정보 열기", "Open a terminal, a browser or infos beside it"),
        };
        let resp = icons::icon_button(ui, Icon::Side, 18.0, if on { hues().accent } else { hues().dim }, on, tip);
        if has_any {
            if resp.clicked() {
                self.side.toggle(place);
            }
            return;
        }
        #[cfg(debug_assertions)]
        demo_menu(ui.ctx(), &resp);
        if let Some(what) = choose(&resp, egui::RectAlign::BOTTOM_END, (false, false), 0, false, self.settings.language) {
            self.side.open(place, what);
        }
    }

    /// The button next to it, for the infos alone.
    pub fn info_button(&mut self, ui: &mut Ui, place: &str) {
        let on = self.side.shows_facts(place);
        let tip = match on {
            true => self.t("정보 접기", "Fold the infos away"),
            false => self.t("정보 펼치기: 모델과 토큰, 프로젝트 열기, 뒤에서 하는 일, 만든 파일, 기억하는 것", "Show the infos: model and tokens, opening the project, work in the background, new files, and what it keeps in mind"),
        };
        if icons::icon_button(ui, Icon::Info, 18.0, if on { hues().accent } else { hues().dim }, on, tip).clicked() {
            self.side.rooms.entry(place.into()).or_insert_with(Room::new).turn_info();
        }
    }

    /// The line between the chat and this.
    pub fn pull_right(&mut self, ui: &mut Ui, whole: Rect, wide: f32) {
        let tip = self.t("끌어서 너비를 바꿔요. 두 번 누르면 처음대로", "Pull to change the width. Two clicks put it back");
        let held = grip(ui, "right side", whole.right() - wide, whole.y_range(), tip);
        if let Some(x) = held.at {
            self.settings.right_width = (whole.right() - x).clamp(LEAST, (whole.width() - CHAT).max(LEAST)).round();
        }
        if held.reset {
            self.settings.right_width = 0.0;
        }
        if held.done {
            self.save_settings();
        }
    }

    pub fn side_pane(&mut self, ui: &mut Ui, place: &str) {
        let lang = self.settings.language;
        let mut rooms = std::mem::take(&mut self.side.rooms);
        if let Some(room) = rooms.get_mut(place) {
            self.room_beside(ui, place, room, lang);
        }
        self.side.rooms = rooms;
    }

    fn room_beside(&mut self, ui: &mut Ui, place: &str, room: &mut Room, lang: Lang) {
        room.tidy();
        if !room.shown {
            return;
        }
        let whole = ui.available_rect_before_wrap();
        room.fits = room.panes.fits(whole.size());
        let (spots, lines) = match room.fits {
            true => room.panes.spread(whole),
            false => Panes::single(room.panes.all(), room.tab).spread(whole),
        };
        let mut rows = Vec::new();
        for (i, spot) in spots.iter().enumerate() {
            let builder = egui::UiBuilder::new().max_rect(spot.rect).id_salt(("pane", i));
            ui.scope_builder(builder, |ui| {
                ui.set_clip_rect(spot.rect.intersect(ui.clip_rect()));
                self.pane_beside(ui, place, room, spot, whole, &mut rows, lang);
            });
        }
        for line in lines {
            let (area, icon) = match line.down {
                true => (Rect::from_x_y_ranges(line.whole.x_range(), line.at - 4.0..=line.at + 4.0), egui::CursorIcon::ResizeVertical),
                false => (Rect::from_x_y_ranges(line.at - 4.0..=line.at + 4.0, line.whole.y_range()), egui::CursorIcon::ResizeHorizontal),
            };
            let held = ui.interact(area, egui::Id::unique(("between panes", line.number)), egui::Sense::click_and_drag()).on_hover_cursor(icon);
            if let Some(at) = held.interact_pointer_pos().filter(|_| held.dragged()) {
                room.panes.pull(line.number, Some(line.share(at)));
                ui.ctx().request_repaint();
            }
            if held.double_clicked() {
                room.panes.pull(line.number, None);
            }
            let stroke = if held.hovered() || held.dragged() { Stroke::new(2.0, hues().accent) } else { Stroke::new(1.0, hues().border) };
            match line.down {
                true => ui.painter().hline(line.whole.x_range(), line.at, stroke),
                false => ui.painter().vline(line.at, line.whole.y_range(), stroke),
            };
        }
        self.pull_tab(ui, room, &spots, &rows, whole, lang);
    }

    /// The tab that is being pulled: what it is stands at the pointer, and where it would go is marked.
    fn pull_tab(&mut self, ui: &mut Ui, room: &mut Room, spots: &[Spot<Tab>], rows: &[(Tab, Rect)], whole: Rect, lang: Lang) {
        let Some(tab) = room.pulled else { return };
        let ctx = ui.ctx().clone();
        let (at, is_held, gives_up) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down(), i.key_pressed(egui::Key::Escape)));
        #[cfg(debug_assertions)]
        let (at, is_held) = demo_pull().map_or((at, is_held), |p| (Some(p), true));
        let found = at.and_then(|at| room.drop_here(at, spots, rows, whole));
        if gives_up || !is_held {
            room.pulled = None;
            if let Some((next, _)) = found.filter(|_| !gives_up) {
                room.panes = next;
                room.turn_to(tab);
            }
            ctx.request_repaint();
            return;
        }
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("pulled tab")));
        match found {
            Some((_, Mark::Area(area))) => {
                painter.rect(area.shrink(4.0), 8.0, hues().accent.gamma_multiply(0.18), Stroke::new(2.0, hues().accent), egui::StrokeKind::Inside);
            }
            Some((_, Mark::Line(x, y))) => {
                painter.vline(x, y, Stroke::new(3.0, hues().accent));
            }
            None => {}
        }
        if let Some(at) = at {
            let words = painter.layout_no_wrap(room.name(tab, lang), bold(13.0), hues().text);
            let size = words.size() + Vec2::new(20.0, 12.0);
            let rect = Rect::from_min_size((at + Vec2::new(12.0, 10.0)).min(whole.max - size - Vec2::splat(4.0)), size);
            painter.rect(rect, 7.0, hues().selected, Stroke::new(1.0, hues().control_border), egui::StrokeKind::Inside);
            painter.galley(rect.min + Vec2::new(10.0, 6.0), words, hues().text);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pane_beside(&mut self, ui: &mut Ui, place: &str, room: &mut Room, spot: &Spot<Tab>, whole: Rect, rows: &mut Vec<(Tab, Rect)>, lang: Lang) {
        let t = |ko, en| tr(lang, ko, en);
        let is_top = row_height(spot.rect, whole) == ROW;
        // The button that folds all of it stands in the corner.
        let folds = is_top && spot.rect.right() > whole.right() - 1.0;
        Frame::NONE.inner_margin(Margin { left: 12, right: 10, top: if is_top { 14 } else { 7 }, bottom: if is_top { 8 } else { 7 } }).show(ui, |ui| {
            ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 28.0), Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if folds && icons::icon_button(ui, Icon::Less, 14.0, hues().dim, false, t("접기. 하던 일은 계속돼요", "Fold away. Everything goes on")).clicked() {
                    (room.shown, room.folds) = (false, false);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    egui::ScrollArea::horizontal().id_salt("tabs").show(ui, |ui| self.tabs_beside(ui, room, spot, rows, lang));
                });
            });
        });
        if let Some(number) = room.ends.filter(|n| spot.on == Some(Tab::Shell(*n))) {
            Frame::NONE.inner_margin(Margin { left: 16, right: 12, top: 0, bottom: 10 }).show(ui, |ui| {
                ui.add(Label::new(RichText::new(t("아직 실행 중인 일이 있어요. 끝내면 함께 멈춰요", "Something still runs here. It stops as well")).size(13.0).color(hues().warn)).wrap());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if button(ui, t("그래도 끝내기", "End it anyway"), false, true).clicked() {
                        room.close(Tab::Shell(number), true);
                    }
                    if button(ui, t("계속 쓰기", "Keep it"), true, true).clicked() {
                        room.turn_to(Tab::Shell(number));
                    }
                });
            });
        }
        // The page lies above the lines between the panes, so it ends before them.
        let free = Vec2::new(if spot.rect.right() < whole.right() - 1.0 { 4.0 } else { 0.0 }, if spot.rect.bottom() < whole.bottom() - 1.0 { 4.0 } else { 0.0 });
        match spot.on {
            Some(Tab::Page) if room.has_page && room.shown => self.page_beside(ui, room, free, lang),
            Some(Tab::Info) if room.has_info && room.shown => self.facts_beside(ui),
            Some(Tab::Shell(number)) if room.shown => self.shell_beside(ui, place, room, number, lang),
            _ => {}
        }
    }

    fn tabs_beside(&mut self, ui: &mut Ui, room: &mut Room, spot: &Spot<Tab>, rows: &mut Vec<(Tab, Rect)>, lang: Lang) {
        let t = |ko, en| tr(lang, ko, en);
        for which in &spot.tabs {
            let end = if *which == Tab::Info { t("닫기", "Close") } else { t("끝내기", "End") };
            let (hit, rect) = tab(ui, egui::Id::unique(("tab beside", *which)), &room.name(*which, lang), spot.on == Some(*which), end);
            rows.push((*which, rect));
            match hit {
                Hit::Close => room.close(*which, false),
                Hit::Turn => room.turn_to(*which),
                Hit::Pull => room.pulled = Some(*which),
                Hit::Nothing => {}
            }
        }
        let more = icons::icon_button(ui, Icon::More, 12.0, hues().dim, false, t("터미널, 브라우저, 정보 열기", "Open a terminal, a browser or infos"));
        #[cfg(debug_assertions)]
        demo_menu(ui.ctx(), &more);
        if let Some(what) = choose(&more, egui::RectAlign::BOTTOM_START, (room.has_page, room.has_info), room.panes.all().len(), room.panes.is_divided(), lang) {
            room.open(what, spot.on);
            ui.ctx().request_repaint();
        }
    }

    /// Starts an agent in a terminal of this folder at once and out of sight, as after a new chat. What the person has
    /// open stays as it is. Gives back the number of the terminal.
    pub fn start_beside(&mut self, place: &str, command: &str, ctx: &egui::Context) -> Option<u32> {
        if let Some(number) = self.side.has_begun(place, command) {
            return Some(number);
        }
        // It gets its real size as soon as somebody looks at it.
        let size = crate::term::Size { columns: 100, lines: 30, cell: (8, 16) };
        let shell = self.new_shell(place, Some(command), size, ctx).ok()?;
        let room = self.side.rooms.entry(place.into()).or_insert_with(|| Room { shown: false, ..Room::new() });
        Some(room.take_in(shell, command))
    }

    fn shell_beside(&mut self, ui: &mut Ui, place: &str, room: &mut Room, number: u32, lang: Lang) {
        let whole = ui.available_rect_before_wrap();
        ui.painter().rect_filled(whole, 0.0, hues().code);
        let inner = whole.shrink2(Vec2::new(10.0, 8.0));
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(inner));
        if room.waiting.contains(&number) && room.begin.is_none() {
            room.waiting.retain(|n| *n != number);
            (room.begin, room.command, room.trouble) = (Some(number), None, None);
        }
        if room.begin == Some(number) && room.trouble.is_none() {
            match self.new_shell(place, room.command.as_deref(), screen::fits(ui, inner.size()), ui.ctx()) {
                Ok(shell) => {
                    room.begin = None;
                    room.desks.push(Desk::new(number, shell, room.command.take().as_deref()));
                    room.turn_to(Tab::Shell(number));
                }
                Err(e) => room.trouble = Some(e.to_string()),
            }
        }
        if let Some(trouble) = room.trouble.as_ref().filter(|_| room.begin == Some(number)) {
            let words = tr(lang, "터미널을 열지 못했어요", "The terminal could not be opened");
            ui.add(Label::new(RichText::new(format!("{words}\n{trouble}")).size(13.0).color(hues().err)).wrap());
            if quiet_button(ui, tr(lang, "다시 열기", "Try again")) {
                room.trouble = None;
            }
            return;
        }
        let Some(desk) = room.desks.iter_mut().find(|d| d.number == number) else { return };
        let id = egui::Id::unique(("terminal", place, number));
        if let Some(url) = screen::show(ui, id, &desk.shell, &mut desk.eye, lang) {
            if web::is_here(&url) {
                room.show_page(Some(Tab::Shell(number)));
                room.page.go(&url, ui.ctx());
            } else {
                services::open_page(&url);
            }
        }
    }

    fn new_shell(&self, folder: &str, first: Option<&str>, size: crate::term::Size, ctx: &egui::Context) -> std::io::Result<Shell> {
        // Pictures show the same every time, and start nothing.
        #[cfg(debug_assertions)]
        if self.shot_path.is_some() {
            let text = first.map_or_else(|| demo(self.ko()), |_| format!("\x1b[33m*\x1b[0m Claude Code\r\n  \x1b[2m{folder}\x1b[0m\r\n\r\n\x1b[2m{0}\x1b[0m\r\n>\r\n\x1b[2m{0}\x1b[0m", "─".repeat(size.columns.min(40))));
            return Ok(Shell::sample(&text, size, ctx.clone()));
        }
        Shell::start(folder, first, size, self.settings.language, ctx.clone())
    }

    fn page_beside(&mut self, ui: &mut Ui, room: &mut Room, free: Vec2, lang: Lang) {
        let t = |ko, en| tr(lang, ko, en);
        let ctx = ui.ctx().clone();
        if let Some(url) = room.later.take() {
            room.page.go(&url, &ctx);
        }
        room.page.look(&ctx);
        let page = &mut room.page;
        Frame::NONE.inner_margin(Margin { left: 12, right: 10, top: 0, bottom: 8 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let (back, forward) = page.can_go();
                if tool(ui, Icon::Back, back, t("뒤로", "Back")) {
                    page.back();
                }
                if tool(ui, Icon::Forward, forward, t("앞으로", "Forward")) {
                    page.forward();
                }
                if tool(ui, Icon::Refresh, page.url().is_some(), t("다시 불러오기", "Load it again")) {
                    page.again(&ctx);
                }
                let wide = ui.max_rect().width() > web::PHONE;
                let tip = if page.narrow { t("다시 넓게 보기", "Use the whole width again") } else { t("휴대폰 너비로 보기", "See it as wide as on a phone") };
                if tool(ui, Icon::Phone, page.url().is_some() && (wide || page.narrow), tip) {
                    page.narrow = !page.narrow;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if tool(ui, Icon::Open, page.url().is_some(), t("쓰던 브라우저에서 열기", "Open in your browser")) {
                        if let Some(url) = page.url() {
                            services::open_page(&url);
                        }
                    }
                    ui.add_space(4.0);
                    let hint = RichText::new(t("주소나 포트 번호", "An address or a port")).size(13.0);
                    let color = if page.wrong { hues().err } else { hues().text };
                    let field = egui::TextEdit::singleline(&mut page.field).hint_text(hint).font(FontId::proportional(13.0)).text_color(color).margin(Margin::symmetric(8, 5));
                    let field = ui.add(field.desired_width(ui.available_width()));
                    if field.gained_focus() {
                        // As in every browser: the next letter begins a new address.
                        let mut state = egui::TextEdit::load_state(&ctx, field.id).unwrap_or_default();
                        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(page.field.chars().count()));
                        state.cursor.set_char_range(Some(all));
                        state.store(&ctx, field.id);
                    }
                    page.writes = field.has_focus();
                    if field.changed() {
                        page.wrong = false;
                    }
                    if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !page.go_to_field(&ctx) {
                        page.writes = true;
                        field.request_focus();
                    }
                });
            });
            let site = page.site();
            // The question is about the page that is there. If the person has gone on, it is over.
            if room.asks.as_ref().is_some_and(|(_, wanted)| site.as_ref().is_some_and(|s| s != wanted)) {
                room.asks = None;
            }
            if let Some((who, site)) = room.asks.clone() {
                ui.add_space(6.0);
                Frame::NONE.fill(hues().card).stroke(Stroke::new(1.0, hues().fire)).corner_radius(10.0).inner_margin(Margin::same(12)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let name = site.split_once("://").map_or(site.as_str(), |s| s.1);
                    let title = if lang == Lang::Ko { format!("Claude가 {name}에서 읽고, 누르고, 입력해도 될까요?") } else { format!("May Claude read, click and type on {name}?") };
                    ui.add(Label::new(RichText::new(title).font(bold(14.0)).color(hues().text)).wrap());
                    let rest = t("로그인한 화면도 볼 수 있어요. 이 대화에서만, DotCrew를 끌 때까지예요", "It also sees what is there because you have logged in. Only for this chat, and until DotCrew quits");
                    ui.add(Label::new(RichText::new(rest).size(13.0).color(hues().dim)).wrap());
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if button(ui, t("허락", "Allow"), true, true).clicked() {
                            room.allowed.insert((who.clone(), site.clone()));
                            room.asks = None;
                        }
                        if button(ui, t("거절", "Refuse"), false, true).clicked() {
                            room.refused.insert((who, site));
                            room.asks = None;
                        }
                    });
                });
            }
            let has = |all: &HashSet<(String, String)>| all.iter().any(|(_, s)| Some(s) == site.as_ref());
            let is_lent = has(&room.allowed);
            if is_lent || (has(&room.refused) && room.asks.is_none()) {
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if quiet_button(ui, if is_lent { t("그만 쓰게 하기", "Take it back") } else { t("쓰게 하기", "Allow it") }) {
                            let (from, to) = if is_lent { (&mut room.allowed, &mut room.refused) } else { (&mut room.refused, &mut room.allowed) };
                            to.extend(from.extract_if(|(_, s)| Some(&*s) == site.as_ref()));
                        }
                        let (text, color) = if !is_lent {
                            (t("Claude는 이 사이트를 쓸 수 없어요", "Claude may not use this site"), hues().dim)
                        } else if room.hand { (t("Claude가 이 페이지를 쓰고 있어요", "Claude is using this page"), hues().accent) } else { (t("Claude가 이 사이트를 쓸 수 있어요", "Claude may use this site"), hues().dim) };
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(RichText::new(text).size(13.0).color(color)).truncate()));
                    });
                });
            }
            let title = page.title();
            let (line, color) = match () {
                _ if page.wrong => (t("주소를 다시 확인해 주세요. 예: 3000, localhost:3000, example.com", "Please check the address, for example 3000, localhost:3000 or example.com"), hues().err),
                _ if page.is_slow() => (t("아직 아무것도 오지 않았어요. 주소나 인터넷을 확인해 주세요", "Nothing has come yet. Please check the address or the internet"), hues().warn),
                _ if page.is_loading() => (t("여는 중", "Loading"), hues().accent),
                _ => (title.as_str(), hues().faint),
            };
            if !line.is_empty() {
                ui.add_space(3.0);
                ui.add(Label::new(RichText::new(line).size(13.0).color(color)).truncate());
            }
        });
        let whole = ui.available_rect_before_wrap();
        ui.painter().rect_filled(whole, 0.0, hues().card);
        // The line at the left stays free, so that it can be pulled.
        let place = Rect::from_min_max(egui::pos2(whole.left() + 5.0, whole.top()), whole.max - free);
        let mut go = None;
        let mut center = |ui: &mut Ui, title: &str, rest: &str, addresses: &[String]| {
            let inner = place.shrink2(Vec2::new(20.0, 28.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.add(Label::new(RichText::new(title).font(bold(16.0)).color(hues().text)).wrap());
                ui.add(Label::new(RichText::new(rest).size(14.0).color(hues().dim)).wrap());
                for url in addresses {
                    if button(ui, url, false, true).clicked() {
                        go = Some(url.clone());
                    }
                }
            });
        };
        match page.state().clone() {
            State::Shown => page.lie(place),
            State::Asking => {}
            State::Empty => {
                let mut found: Vec<String> = Vec::new();
                for url in room.desks.iter().flat_map(|d| d.shell.addresses()) {
                    if !found.contains(&url) && found.len() < 5 {
                        found.push(url);
                    }
                }
                let rest = if found.is_empty() {
                    t("개발 서버의 포트 번호나 주소를 위에 적어 주세요. 예: 3000", "Write the port or the address of your page above, for example 3000")
                } else {
                    t("터미널에 나온 주소예요. 누르면 열려요", "These addresses are in the terminal. A click opens them")
                };
                center(ui, t("어떤 페이지를 볼까요?", "Which page do you want to see?"), rest, &found);
            }
            State::Silent(url) => {
                let rest = t("이 주소에서 아직 응답이 없어요. 개발 서버를 켜면 저절로 열려요", "Nothing answers at this address yet. The page opens by itself once your server runs");
                center(ui, &url, rest, &[]);
            }
            State::Trouble(text) => center(ui, t("브라우저를 열지 못했어요", "The browser could not be opened"), &text, &[]),
        }
        if let Some(url) = go {
            room.page.go(&url, &ctx);
        }
    }

    /// Asks before something ends that still runs in a terminal. Gives back what the person has agreed to.
    pub fn ask_to_leave(&mut self, ctx: &egui::Context) -> Option<Leave> {
        let leave = self.side.leaving?;
        let mut answer = None;
        let (agents, others) = self.side.at_stake();
        #[cfg(debug_assertions)]
        let agents = std::env::var("DOTCREW_LEAVE").ok().and_then(|n| n.parse().ok()).filter(|n| *n > 1).unwrap_or(agents);
        let title = match (agents, self.ko()) {
            (0, _) => self.t("터미널에서 실행 중인 일이 있어요", "Something still runs in a terminal").to_string(),
            (1, _) => self.t("여기서 켠 대화가 있어요", "A chat still runs in here").to_string(),
            (n, true) => format!("여기서 켠 대화가 {n}개 있어요"),
            (n, false) => format!("{n} chats still run in here"),
        };
        let frame = Frame::NONE.fill(hues().card).stroke(Stroke::new(1.0, hues().control_border)).corner_radius(12.0).inner_margin(Margin::same(20));
        let shown = egui::Modal::new(egui::Id::unique("leave")).frame(frame).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new(title).font(bold(16.0)).color(hues().text));
            ui.add_space(6.0);
            let rest = match leave {
                Leave::Quit => self.t("DotCrew를 종료하면 함께 멈춰요", "It stops when DotCrew quits"),
                Leave::Update => self.t("업데이트하면 DotCrew가 다시 켜지면서 함께 멈춰요", "It stops when DotCrew starts again for the update"),
            };
            ui.add(Label::new(RichText::new(rest).size(14.0).color(hues().dim)).wrap());
            if agents > 0 {
                ui.add_space(4.0);
                ui.add(Label::new(RichText::new(self.t("나눈 말은 남아 있어요. 다시 켜지면 한 번 눌러서 모두 이어서 할 수 있어요", "What was said stays. After the next start one click goes on with all of it")).size(14.0).color(hues().dim)).wrap());
                if others {
                    ui.add_space(4.0);
                    ui.add(Label::new(RichText::new(self.t("터미널에서 실행 중인 다른 일도 멈춰요", "Something else in a terminal stops as well")).size(14.0).color(hues().dim)).wrap());
                }
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let go = if leave == Leave::Quit { self.t("그래도 종료", "Quit anyway") } else { self.t("그래도 업데이트", "Update anyway") };
                if button(ui, go, false, true).clicked() {
                    answer = Some(true);
                }
                if button(ui, self.t("계속 쓰기", "Stay"), true, true).clicked() {
                    answer = Some(false);
                }
            });
        });
        if shown.should_close() {
            answer = Some(false);
        }
        if answer.is_some() {
            self.side.leaving = None;
            ctx.request_repaint();
        }
        (answer == Some(true)).then_some(leave)
    }

    /// For pictures and for trying it out: "shell", "web", or an address. A picture has an example instead of a shell.
    #[cfg(debug_assertions)]
    pub fn demo_side(&mut self, s: &Session, ctx: &egui::Context) {
        let Ok(what) = std::env::var("DOTCREW_SIDE") else { return };
        if self.side.rooms.contains_key(place_of(s)) {
            return;
        }
        // "none" shows the menu, with `DOTCREW_MENU`.
        if what == "none" {
            return;
        }
        let mut room = Room::new();
        room.open(if what == "shell" { Open::Shell } else { Open::Page }, None);
        if what != "shell" && self.shot_path.is_some() {
            let size = crate::term::Size { columns: 60, lines: 20, cell: (8, 16) };
            room.desks.push(Desk::new(1, Shell::sample(&demo(self.ko()), size, Default::default()), None));
            room.panes = Panes::single(vec![Tab::Shell(1), Tab::Page], Tab::Page);
            if std::env::var_os("DOTCREW_SPLIT").is_some() {
                room.open(Open::Both, None);
            }
            room.pulled = demo_pull().map(|_| Tab::Shell(1));
            room.ends = std::env::var_os("DOTCREW_ENDS").map(|_| 1);
        }
        if matches!(&*what, "info" | "notes" | "note") {
            room.open(Open::Info, None);
        }
        if web::is_web(&what) {
            room.page.go(&what, ctx);
        }
        if let Some(id) = crate::send::id_of(&s.key).filter(|_| std::env::var_os("DOTCREW_ASKS").is_some()) {
            room.asks = Some((id.into(), web::site_of(&what).unwrap_or("https://example.com".into())));
        }
        self.side.rooms.insert(place_of(s).into(), room);
        if std::env::var_os("DOTCREW_LEAVE").is_some() {
            self.side.leaving = Some(Leave::Update);
        }
    }
}

/// "x,y": a tab is on its way there, for a picture.
#[cfg(debug_assertions)]
fn demo_pull() -> Option<egui::Pos2> {
    let at = std::env::var("DOTCREW_PULL").ok()?;
    let (x, y) = at.split_once(',')?;
    Some(egui::pos2(x.parse().ok()?, y.parse().ok()?))
}

/// Opens the menu once, for a picture.
#[cfg(debug_assertions)]
fn demo_menu(ctx: &egui::Context, from: &egui::Response) {
    static OPEN: std::sync::Once = std::sync::Once::new();
    if std::env::var_os("DOTCREW_MENU").is_some() {
        OPEN.call_once(|| egui::Popup::open_id(ctx, egui::Popup::default_response_id(from)));
    }
}

#[cfg(debug_assertions)]
fn demo(ko: bool) -> String {
    let (commit, open) = if ko { ("결제 실패 화면 고치기", "브라우저에서 확인하세요") } else { ("Fix the page for failed payments", "See it in the browser") };
    let all = [
        "\x1b[32m➜\x1b[0m  \x1b[36mshop-web\x1b[0m \x1b[34mgit:(\x1b[31mmain\x1b[34m)\x1b[0m git log --oneline -2",
        &format!("\x1b[33m4f1c2ab\x1b[0m {commit}"),
        "\x1b[33m91d0e77\x1b[0m Add retry to checkout",
        "\x1b[32m➜\x1b[0m  \x1b[36mshop-web\x1b[0m \x1b[34mgit:(\x1b[31mmain\x1b[34m)\x1b[0m npm run dev",
        "",
        "  \x1b[1;32mVITE\x1b[0m \x1b[32mv7.2.4\x1b[0m  \x1b[2mready in\x1b[0m \x1b[1m312\x1b[0m ms",
        "",
        "  \x1b[32m➜\x1b[0m  \x1b[1mLocal\x1b[0m:   \x1b[36mhttp://localhost:\x1b[1m5173\x1b[0m\x1b[36m/\x1b[0m",
        "  \x1b[2m➜  Network: use --host to expose\x1b[0m",
        "",
        "╭────────────────────────────╮",
        "│ \x1b[38;2;217;119;87m▐▛███▜▌\x1b[0m  \x1b[1mPayments\x1b[0m   \x1b[42;30m PASS \x1b[0m │",
        "│ \x1b[38;2;217;119;87m▝▜█████▛▘\x1b[0m \x1b[38;5;240m12 tests\x1b[0m  \x1b[41;97m FAIL \x1b[0m │",
        "╰────────────────────────────╯",
        &format!("{open} \x1b[3mitalic\x1b[0m \x1b[4munderline\x1b[0m \x1b[7m inverse \x1b[0m"),
        "",
    ];
    // `DOTCREW_SIDE_ALL` has everything that a program can draw.
    if std::env::var_os("DOTCREW_SIDE_ALL").is_some() { all.join("\r\n") } else { all[..10].join("\r\n") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chat_keeps_its_room() {
        // The smallest window, the usual one and a wide one.
        for (room, list, pulled) in [(676.0, 210.0, 0.0), (676.0, 210.0, 900.0), (896.0, 269.0, 0.0), (896.0, 269.0, 320.0), (1300.0, 280.0, 0.0), (1300.0, 600.0, 5000.0), (1300.0, 280.0, 20.0)] {
            let (list, side) = columns(room, list, pulled);
            assert!(side >= LEAST && room - side - list.unwrap_or(0.0) >= CHAT, "{room} {list:?} {side}");
            assert!(list.is_none_or(|l| l >= LIST));
        }
        assert_eq!(columns(896.0, 269.0, 0.0), (None, 448.0));
        assert_eq!(columns(1300.0, 280.0, 0.0), (Some(280.0), 510.0));
        assert_eq!(columns(1300.0, 280.0, 400.0), (Some(280.0), 400.0));
    }

    fn desk(number: u32) -> Desk {
        let size = crate::term::Size { columns: 20, lines: 5, cell: (8, 16) };
        Desk::new(number, Shell::sample("", size, Default::default()), None)
    }

    /// What `shell_beside` does as soon as there is room.
    fn start(room: &mut Room) {
        let number = room.begin.take().unwrap();
        room.desks.push(desk(number));
    }

    #[test]
    fn a_cross_ends_one_tab() {
        let mut room = Room::new();
        assert!(room.is_empty());
        room.open(Open::Shell, None);
        assert_eq!((room.tab, room.numbers()), (Tab::Shell(1), vec![1]));
        start(&mut room);
        room.open(Open::Shell, None);
        start(&mut room);
        room.open(Open::Page, None);
        assert_eq!((room.tab, room.numbers()), (Tab::Page, vec![1, 2]));
        // One that is out of sight, and then the one that is not.
        room.close(Tab::Shell(1), false);
        assert_eq!((room.tab, room.numbers(), room.shown), (Tab::Page, vec![2], true));
        room.close(Tab::Page, false);
        assert_eq!((room.tab, room.has_page, room.shown), (Tab::Shell(2), false, true));
        room.open(Open::Shell, None);
        assert_eq!(room.numbers(), vec![2, 1], "a number that is free again");
        room.close(Tab::Shell(1), false);
        room.close(Tab::Shell(2), false);
        assert!(room.is_empty() && !room.shown);
        // A new one after all of them were gone.
        room.open(Open::Page, None);
        assert!(room.shown && room.sees(Tab::Page));
    }

    /// After a new start everything stands where it was, without the agents.
    #[test]
    fn a_room_comes_back() {
        let mut room = Room::new();
        room.open(Open::Both, None);
        start(&mut room);
        room.open(Open::Shell, Some(Tab::Shell(1)));
        start(&mut room);
        room.later = Some("http://localhost:3000/".into());
        room.take_in(Shell::sample("", crate::term::Size { columns: 20, lines: 5, cell: (8, 16) }, Default::default()), "claude");
        assert_eq!((room.numbers(), room.tab), (vec![1, 2, 3], Tab::Shell(2)), "it does not come to the front");
        let saved = serde_json::to_string(&room.place().unwrap()).unwrap();
        let mut again = Room::again(&serde_json::from_str(&saved).unwrap());
        assert_eq!((again.numbers(), again.tab, again.shown), (vec![1, 2], Tab::Shell(2), true));
        assert!(again.panes.is_divided() && again.sees(Tab::Page) && again.desks.is_empty() && again.page.state() == &State::Empty);
        assert_eq!(serde_json::to_string(&again.place().unwrap()).unwrap(), saved, "nothing gets lost if nobody looks at it");
        again.close(Tab::Shell(2), false);
        assert_eq!(again.numbers(), vec![1]);
        again.close(Tab::Page, false);
        assert_eq!(again.place().unwrap().page, None);
        again.close(Tab::Shell(1), false);
        assert!(again.is_empty() && again.place().is_none());
        // Only an agent was there.
        let mut side = Side::default();
        side.run("/a", "claude");
        assert!(side.places().is_empty());
    }

    #[test]
    fn the_info_tab_is_one_of_them() {
        let mut room = Room::new();
        assert!(room.is_empty());
        room.open(Open::Info, None);
        assert!(room.sees(Tab::Info) && !room.is_empty());
        assert_eq!((room.name(Tab::Info, Lang::Ko), room.name(Tab::Info, Lang::En)), ("정보".into(), "Info".into()));
        // It stays for the next start.
        let saved = serde_json::to_string(&room.place().unwrap()).unwrap();
        let again = Room::again(&serde_json::from_str(&saved).unwrap());
        assert!(again.has_info && again.shown && again.sees(Tab::Info));
        // A second click finds the same one, and nothing is lost when the browser goes above a terminal.
        room.open(Open::Info, None);
        room.open(Open::Both, None);
        assert_eq!(room.panes.all(), [Tab::Page, Tab::Shell(1), Tab::Info]);
        room.close(Tab::Info, false);
        assert!(!room.has_info && !room.panes.all().contains(&Tab::Info) && room.shown);
        // Alone it takes the side along.
        let mut room = Room::new();
        room.open(Open::Info, None);
        room.close(Tab::Info, false);
        assert!(room.is_empty() && !room.shown);
    }

    #[test]
    fn the_button_for_the_infos_leaves_no_trace() {
        // Alone it takes the side along.
        let mut room = Room::new();
        room.turn_info();
        assert!(room.shown && room.sees(Tab::Info));
        room.turn_info();
        assert!(room.is_empty() && !room.shown);
        // The tab from before comes back.
        room.open(Open::Page, None);
        room.open(Open::Shell, None);
        room.turn_to(Tab::Page);
        room.turn_info();
        room.turn_info();
        assert!(room.shown && room.tab == Tab::Page && !room.has_info && room.sees(Tab::Page));
        // What was folded away folds away again.
        room.shown = false;
        room.turn_info();
        assert!(room.shown && room.sees(Tab::Info));
        room.turn_info();
        assert!(!room.shown && !room.is_empty());
        // But not something that was opened since then.
        room.turn_info();
        room.open(Open::Shell, None);
        assert!(!room.sees(Tab::Info));
        room.turn_info();
        room.turn_info();
        assert!(room.shown && !room.has_info);
        // Behind another tab, it comes to the front.
        room.open(Open::Info, None);
        room.turn_to(Tab::Page);
        room.turn_info();
        assert!(room.sees(Tab::Info));
    }

    #[test]
    fn what_an_earlier_version_has_kept_still_opens() {
        let place: Place = serde_json::from_str(&serde_json::to_string(&Room { has_page: true, panes: Panes::single(vec![Tab::Page], Tab::Page), ..Room::new() }.place().unwrap()).unwrap().replace(",\"has_info\":false", "")).unwrap();
        assert!(!place.has_info && place.has_page);
    }

    #[test]
    fn a_file_that_makes_no_sense_still_gives_each_thing_one_tab() {
        let one = |tabs: Vec<Tab>| Panes::single(tabs, Tab::Page);
        for panes in [one(vec![]), one(vec![Tab::Page, Tab::Page]), one(vec![Tab::Shell(7), Tab::Page])] {
            let mut room = Room::again(&Place { shown: true, tab: Tab::Shell(9), shells: vec![1, 1], has_page: true, has_info: false, page: None, panes });
            room.tidy();
            assert_eq!((room.panes.all(), room.tab), (vec![Tab::Shell(1), Tab::Page], Tab::Shell(1)));
        }
        assert!(Room::again(&Place { shown: true, tab: Tab::Page, shells: vec![], has_page: false, has_info: false, page: None, panes: one(vec![Tab::Page]) }).is_empty());
    }

    /// The terminal of a new chat shows itself until the chat is there, unless the person had something open.
    #[test]
    fn a_new_chat_folds_its_terminal() {
        let mut side = Side::default();
        assert_eq!(side.run("/a", "claude"), 1);
        assert!(side.is_shown("/a") && side.has_agent("/a", 1) && !side.has_agent("/a", 2));
        assert_eq!(side.rooms["/a"].name(Tab::Shell(1), Lang::Ko), "Claude Code");
        side.is_ready("/a");
        assert!(!side.is_shown("/a") && side.has_any("/a"));
        // It starts all the same, and one more is one more.
        let room = side.rooms.get_mut("/a").unwrap();
        start(room);
        room.desks[0].agent = Some("Claude Code");
        assert_eq!(side.at_stake(), (1, false));
        assert_eq!(side.run("/a", "claude --resume x"), 2);
        let room = &side.rooms["/a"];
        assert_eq!((room.name(Tab::Shell(1), Lang::Ko), room.name(Tab::Shell(2), Lang::Ko)), ("Claude Code 1".into(), "Claude Code 2".into()));
        // The person wants to see it.
        side.toggle("/a");
        side.toggle("/a");
        side.is_ready("/a");
        assert!(side.is_shown("/a"));
        // Something was open before.
        side.open("/b", Open::Page);
        side.run("/b", "codex resume x");
        side.is_ready("/b");
        assert!(side.is_shown("/b"));
        assert_eq!(side.rooms["/b"].name(Tab::Shell(1), Lang::Ko), "Codex");
    }

    #[test]
    fn a_page_and_a_terminal_at_once() {
        let mut room = Room::new();
        room.open(Open::Both, None);
        assert!(room.sees(Tab::Page) && room.sees(Tab::Shell(1)));
        start(&mut room);
        // The plus of a pane puts it there.
        room.open(Open::Shell, Some(Tab::Shell(1)));
        start(&mut room);
        assert!(room.sees(Tab::Page) && room.sees(Tab::Shell(2)) && !room.sees(Tab::Shell(1)));
        room.turn_to(Tab::Page);
        room.close(Tab::Shell(2), false);
        assert!(room.sees(Tab::Page) && room.sees(Tab::Shell(1)), "the other one comes up below the page");
        // A window that is too small for both.
        room.fits = false;
        assert!(room.sees(Tab::Page) && !room.sees(Tab::Shell(1)));
        room.fits = true;
        room.open(Open::Single, None);
        assert!(!room.panes.is_divided() && room.has_page && room.numbers() == [1]);
        room.open(Open::Both, None);
        assert!(room.panes.is_divided() && room.numbers() == [1], "what is there is enough");
        room.close(Tab::Page, false);
        assert!(!room.panes.is_divided() && room.tab == Tab::Shell(1));
    }

    #[test]
    fn a_pulled_tab_finds_its_place() {
        let whole = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(500.0, 700.0));
        let mut room = Room::new();
        room.open(Open::Shell, None);
        start(&mut room);
        room.open(Open::Page, None);
        let rows = [(Tab::Shell(1), Rect::from_min_size(egui::pos2(12.0, 14.0), Vec2::new(70.0, 28.0))), (Tab::Page, Rect::from_min_size(egui::pos2(86.0, 14.0), Vec2::new(80.0, 28.0)))];
        let look = |room: &Room, x, y| room.drop_here(egui::pos2(x, y), &room.panes.spread(whole).0, &rows, whole);
        assert!(look(&room, 250.0, 690.0).is_none(), "nothing is pulled");
        room.pulled = Some(Tab::Shell(1));
        let (below, mark) = look(&room, 250.0, 690.0).unwrap();
        assert_eq!(mark, Mark::Area(whole.with_min_y(350.0)));
        assert_eq!((below.all(), below.seen().len()), (vec![Tab::Page, Tab::Shell(1)], 2));
        let (right, mark) = look(&room, 495.0, 400.0).unwrap();
        assert_eq!((mark, right.seen().len()), (Mark::Area(whole.with_min_x(250.0)), 2));
        // Among the tabs: behind the other one, and where it was.
        assert_eq!(look(&room, 150.0, 30.0).unwrap().0.all(), [Tab::Page, Tab::Shell(1)]);
        assert_eq!(look(&room, 90.0, 30.0).unwrap().0, Panes::single(vec![Tab::Shell(1), Tab::Page], Tab::Shell(1)), "it only comes to the front");
        // Not beside the side, and not where there is no room.
        assert!(look(&room, 900.0, 30.0).is_none());
        let narrow = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(300.0, 700.0));
        let near_right = room.drop_here(egui::pos2(295.0, 400.0), &room.panes.spread(narrow).0, &rows, narrow);
        assert!(near_right.is_none_or(|n| !n.0.is_divided()));
    }

    #[test]
    #[cfg(unix)]
    fn a_cross_asks_before_it_ends_what_runs() {
        let size = crate::term::Size { columns: 40, lines: 5, cell: (8, 16) };
        let shell = Shell::start(&std::env::temp_dir().to_string_lossy(), None, size, Lang::En, Default::default()).unwrap();
        let wait = |shell: &Shell, busy: bool| {
            let end = Instant::now() + Duration::from_secs(20);
            // What the shell itself starts at first is over soon.
            let mut calm = 0;
            while calm < 10 {
                assert!(Instant::now() < end, "busy should be {busy}");
                calm = if shell.is_busy() == busy { calm + 1 } else { 0 };
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        wait(&shell, false);
        shell.type_in(*b"sleep 60\r");
        wait(&shell, true);
        let mut room = Room::new();
        room.open(Open::Shell, None);
        room.begin = None;
        room.desks.push(Desk::new(1, shell, None));
        room.open(Open::Page, None);
        room.close(Tab::Shell(1), false);
        assert_eq!((room.ends, room.tab, room.numbers()), (Some(1), Tab::Shell(1), vec![1]), "it comes to the front and asks");
        room.turn_to(Tab::Shell(1));
        assert_eq!(room.ends, None, "the person keeps it");
        room.close(Tab::Shell(1), false);
        room.close(Tab::Shell(1), true);
        assert_eq!((room.ends, room.tab, room.numbers()), (None, Tab::Page, vec![]));
    }

    #[test]
    fn a_session_hears_what_became_of_its_page() {
        let (soon, later) = (Duration::from_millis(400), Duration::from_secs(3));
        let shown = |loaded, seen, age, late| became(&State::Shown, loaded, seen, age, late);
        assert_eq!(shown(false, false, soon, false), None, "it is about to be drawn");
        assert_eq!(shown(false, false, later, false), Some(Shown::Later));
        assert_eq!(shown(false, true, later, false), None, "it still loads");
        assert_eq!(shown(true, true, later, false), Some(Shown::Shown));
        assert_eq!(shown(false, true, later, true), Some(Shown::Loading));
        assert_eq!(became(&State::Silent("x".into()), false, true, soon, false), Some(Shown::Silent));
        assert_eq!(became(&State::Trouble("x".into()), false, false, soon, false), Some(Shown::Trouble));
    }

    #[test]
    fn links_open_beside_the_chat_as_the_person_wants() {
        assert!(!takes_page("http://localhost:3000"), "nobody waits for one");
        catch_pages(Catch::All("hint"));
        assert!(!takes_page("file:///etc/hosts") && !takes_page("javascript:alert(1)") && caught_page().is_none());
        catch_pages(Catch::All("hint"));
        assert_eq!((hint("https://example.com"), hint("file:///a")), ("hint", ""));
        assert!(takes_page("https://example.com"));
        assert_eq!(caught_page().as_deref(), Some("https://example.com"));
        // Without the setting only what runs on this computer.
        catch_pages(Catch::Here);
        assert!(!takes_page("https://example.com") && hint("http://localhost:3000").is_empty());
        assert!(takes_page("http://localhost:3000/a"));
        assert_eq!(caught_page().as_deref(), Some("http://localhost:3000/a"));
        assert!(caught_page().is_none() && !takes_page("http://localhost:3000"));
    }
}
