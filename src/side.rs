//! What stands to the right of a chat: terminals in the folder of the project, and a browser for its page. Each project
//! has its own. Folded away they go on; only "End" and the end of the app stop them.

use crate::app::DeckApp;
use crate::chat::{button, grip};
use crate::icons::{self, Icon};
use crate::monitor::Session;
use crate::screen::{self, Eye};
use crate::services;
use crate::settings::{tr, Lang};
use crate::term::Shell;
use crate::theme::*;
use crate::ui::{bold, quiet_button};
use crate::web::{self, Page, State};
use egui::{Align, FontId, Frame, Label, Layout, Margin, Rect, RichText, Stroke, Ui, Vec2};
use std::collections::HashMap;
use std::time::Instant;

/// The least the chat, the list and this need next to each other.
const CHAT: f32 = 360.0;
const LIST: f32 = 180.0;
const LEAST: f32 = 300.0;
/// With less than this the list goes away instead.
const GOOD: f32 = 420.0;
/// So many pages stay as they are while they are out of sight. A browser takes a lot of memory.
const PAGES: usize = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Shell(u32),
    Page,
}

/// One terminal, by its number.
struct Desk {
    number: u32,
    shell: Shell,
    eye: Eye,
}

/// What a project has here.
struct Room {
    shown: bool,
    tab: Tab,
    desks: Vec<Desk>,
    page: Page,
    /// The person has clicked "End" once, and something runs there. The second click does it.
    ends: bool,
    trouble: Option<String>,
    used: Instant,
}

impl Room {
    fn new() -> Room {
        Room { shown: true, tab: Tab::Shell(1), desks: Vec::new(), page: Page::default(), ends: false, trouble: None, used: Instant::now() }
    }

    fn turn_to(&mut self, tab: Tab) {
        (self.tab, self.ends, self.trouble) = (tab, false, None);
        if let Tab::Shell(number) = tab {
            if let Some(desk) = self.desks.iter_mut().find(|d| d.number == number) {
                desk.eye.wanted = true;
            }
        }
    }

    /// Shells end by themselves when the person writes "exit".
    fn tidy(&mut self) {
        let before = self.desks.len();
        self.desks.retain(|d| !d.shell.has_ended());
        if let Tab::Shell(number) = self.tab {
            if self.desks.len() < before && !self.desks.iter().any(|d| d.number == number) {
                match self.desks.last().map(|d| d.number) {
                    Some(last) => self.turn_to(Tab::Shell(last)),
                    None => (self.shown, self.tab) = (false, Tab::Shell(1)),
                }
            }
        }
    }

    fn free_number(&self) -> u32 {
        (1..).find(|n| !self.desks.iter().any(|d| d.number == *n)).unwrap_or(1)
    }
}

/// What the person wants although something still runs in a terminal.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Leave {
    Quit,
    Update,
}

thread_local! {
    /// Whether a click on an address of this computer leads here, and the one that was clicked.
    static CAUGHT: std::cell::RefCell<(bool, Option<String>)> = const { std::cell::RefCell::new((false, None)) };
}

/// From now on, until `caught_page`.
pub fn catch_pages(on: bool) {
    CAUGHT.with_borrow_mut(|c| *c = (on, None));
}

pub fn caught_page() -> Option<String> {
    CAUGHT.with_borrow_mut(|c| std::mem::take(c).1)
}

/// `false` if it has to open somewhere else.
pub fn takes_page(url: &str) -> bool {
    web::is_here(url) && CAUGHT.with_borrow_mut(|c| {
        if c.0 {
            c.1 = Some(url.into());
        }
        c.0
    })
}

#[derive(Default)]
pub struct Side {
    rooms: HashMap<String, Room>,
    web: Option<wry::WebContext>,
    pub leaving: Option<Leave>,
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

impl Side {
    pub fn is_shown(&self, s: &Session) -> bool {
        self.rooms.get(place_of(s)).is_some_and(|r| r.shown)
    }

    pub fn toggle(&mut self, s: &Session) {
        match self.rooms.get_mut(place_of(s)) {
            Some(room) => {
                room.shown = !room.shown;
                room.turn_to(room.tab);
            }
            None => {
                self.rooms.insert(place_of(s).into(), Room::new());
            }
        }
    }

    /// Shows an address of this computer in the browser of this project.
    pub fn browse(&mut self, s: &Session, url: &str, ctx: &egui::Context) {
        let room = self.rooms.entry(place_of(s).into()).or_insert_with(Room::new);
        room.shown = true;
        room.turn_to(Tab::Page);
        room.page.go(url, ctx);
    }

    /// The terminal in which this process runs comes to the front of its project.
    pub fn show_process(&mut self, pid: u32) -> bool {
        let above = services::parents(pid);
        for room in self.rooms.values_mut() {
            if let Some(number) = room.desks.iter().find(|d| above.contains(&d.shell.pid)).map(|d| d.number) {
                room.shown = true;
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
        let covered = self.leaving.is_some();
        let clicked = ctx.input(|i| i.pointer.any_pressed());
        for (place, room) in &mut self.rooms {
            room.tidy();
            let is_seen = seen.as_deref() == Some(place.as_str()) && room.shown;
            for desk in &room.desks {
                desk.shell.show(is_seen && room.tab == Tab::Shell(desk.number));
            }
            if is_seen {
                room.used = Instant::now();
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
        let mut made: Vec<(Instant, &mut Room)> = self.rooms.values_mut().filter(|r| r.page.is_made()).map(|r| (r.used, r)).collect();
        if made.len() > PAGES {
            made.sort_by_key(|m| std::cmp::Reverse(m.0));
            made.into_iter().skip(PAGES).for_each(|(_, r)| r.page.sleep());
        }
    }
}

/// A button for one of the things that stand here.
fn tab(ui: &mut Ui, text: &str, on: bool) -> bool {
    let text = RichText::new(text).font(if on { bold(13.0) } else { FontId::proportional(13.0) }).color(if on { hues().text } else { hues().dim });
    ui.add(egui::Button::new(text).fill(if on { hues().selected } else { hues().bg }).stroke(Stroke::NONE).min_size(Vec2::new(0.0, 28.0))).clicked()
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
    pub fn side_button(&mut self, ui: &mut Ui, s: &Session) {
        let on = self.side.is_shown(s);
        let tip = if on { self.t("옆 칸 접기", "Fold the side away") } else { self.t("옆에 터미널과 브라우저 열기", "Open a terminal and a browser beside it") };
        if icons::icon_button(ui, Icon::Side, 18.0, if on { hues().accent } else { hues().dim }, on, tip).clicked() {
            self.side.toggle(s);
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

    pub fn side_pane(&mut self, ui: &mut Ui, s: &Session) {
        let (lang, place) = (self.settings.language, place_of(s).to_string());
        let mut rooms = std::mem::take(&mut self.side.rooms);
        if let Some(room) = rooms.get_mut(&place) {
            self.room_beside(ui, s, room, lang);
        }
        self.side.rooms = rooms;
    }

    fn room_beside(&mut self, ui: &mut Ui, s: &Session, room: &mut Room, lang: Lang) {
        let t = |ko, en| tr(lang, ko, en);
        room.tidy();
        if !room.shown {
            return;
        }
        // The first one comes by itself.
        let mut begin = matches!(room.tab, Tab::Shell(_)) && room.desks.is_empty() && room.trouble.is_none();
        Frame::NONE.inner_margin(Margin { left: 12, right: 10, top: 14, bottom: 8 }).show(ui, |ui| {
            ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 28.0), Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icons::icon_button(ui, Icon::Less, 14.0, hues().dim, false, t("접기. 하던 일은 계속돼요", "Fold away. Everything goes on")).clicked() {
                        room.shown = false;
                    }
                    let there = match room.tab {
                        Tab::Shell(n) => room.desks.iter().position(|d| d.number == n),
                        Tab::Page => (room.page.state() != &State::Empty).then_some(usize::MAX),
                    };
                    if let Some(i) = there {
                        let words = if room.ends { t("그래도 끝내기", "End it anyway") } else { t("끝내기", "End") };
                        if quiet_button(ui, words) {
                            match room.tab {
                                Tab::Page => room.page = Page::default(),
                                _ if room.desks[i].shell.is_busy() && !room.ends => room.ends = true,
                                _ => {
                                    room.desks.remove(i);
                                    match room.desks.last().map(|d| d.number) {
                                        Some(n) => room.turn_to(Tab::Shell(n)),
                                        None => (room.shown, room.ends) = (false, false),
                                    }
                                }
                            }
                        }
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        egui::ScrollArea::horizontal().id_salt("tabs").show(ui, |ui| {
                            let numbers: Vec<u32> = if room.desks.is_empty() { vec![1] } else { room.desks.iter().map(|d| d.number).collect() };
                            for n in &numbers {
                                // One needs no number.
                                let name = if numbers == [1] { t("터미널", "Terminal").into() } else { format!("{} {n}", t("터미널", "Terminal")) };
                                if tab(ui, &name, room.tab == Tab::Shell(*n)) {
                                    room.turn_to(Tab::Shell(*n));
                                }
                            }
                            if !room.desks.is_empty() && icons::icon_button(ui, Icon::More, 12.0, hues().faint, false, t("터미널 하나 더", "One more terminal")).clicked() {
                                begin = true;
                            }
                            if tab(ui, t("브라우저", "Browser"), room.tab == Tab::Page) {
                                room.turn_to(Tab::Page);
                            }
                        });
                    });
                });
            });
        });
        if room.ends {
            Frame::NONE.inner_margin(Margin { left: 16, right: 12, top: 0, bottom: 6 }).show(ui, |ui| {
                ui.add(Label::new(RichText::new(t("아직 실행 중인 일이 있어요. 끝내면 함께 멈춰요", "Something still runs here. It stops as well")).size(13.0).color(hues().warn)).wrap());
            });
        }
        if !room.shown {
            return;
        }
        match room.tab {
            Tab::Page if !begin => self.page_beside(ui, room, lang),
            _ => self.shell_beside(ui, s, room, begin, lang),
        }
    }

    fn shell_beside(&mut self, ui: &mut Ui, s: &Session, room: &mut Room, begin: bool, lang: Lang) {
        let whole = ui.available_rect_before_wrap();
        ui.painter().rect_filled(whole, 0.0, hues().code);
        let inner = whole.shrink2(Vec2::new(10.0, 8.0));
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(inner));
        if begin {
            let number = room.free_number();
            match self.new_shell(place_of(s), screen::fits(ui, inner.size()), ui.ctx()) {
                Ok(shell) => {
                    room.desks.push(Desk { number, shell, eye: Eye::default() });
                    room.turn_to(Tab::Shell(number));
                }
                Err(e) => room.trouble = Some(e.to_string()),
            }
        }
        if let Some(trouble) = &room.trouble {
            let words = tr(lang, "터미널을 열지 못했어요", "The terminal could not be opened");
            ui.add(Label::new(RichText::new(format!("{words}\n{trouble}")).size(13.0).color(hues().err)).wrap());
            if quiet_button(ui, tr(lang, "다시 열기", "Try again")) {
                room.trouble = None;
            }
            return;
        }
        let Tab::Shell(number) = room.tab else { return };
        let Some(desk) = room.desks.iter_mut().find(|d| d.number == number) else { return };
        let id = egui::Id::unique(("terminal", place_of(s), number));
        if let Some(url) = screen::show(ui, id, &desk.shell, &mut desk.eye, lang) {
            if web::is_here(&url) {
                room.page.go(&url, ui.ctx());
                room.turn_to(Tab::Page);
            } else {
                services::open_page(&url);
            }
        }
    }

    fn new_shell(&self, folder: &str, size: crate::term::Size, ctx: &egui::Context) -> std::io::Result<Shell> {
        // Pictures show the same every time, and start nothing.
        #[cfg(debug_assertions)]
        if self.shot_path.is_some() {
            return Ok(Shell::sample(&demo(self.ko()), size, ctx.clone()));
        }
        Shell::start(folder, size, self.settings.language, ctx.clone())
    }

    fn page_beside(&mut self, ui: &mut Ui, room: &mut Room, lang: Lang) {
        let t = |ko, en| tr(lang, ko, en);
        let ctx = ui.ctx().clone();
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
        let place = whole.with_min_x(whole.left() + 5.0);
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
        let frame = Frame::NONE.fill(hues().card).stroke(Stroke::new(1.0, hues().control_border)).corner_radius(12.0).inner_margin(Margin::same(20));
        let shown = egui::Modal::new(egui::Id::unique("leave")).frame(frame).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new(self.t("터미널에서 실행 중인 일이 있어요", "Something still runs in a terminal")).font(bold(16.0)).color(hues().text));
            ui.add_space(6.0);
            let rest = match leave {
                Leave::Quit => self.t("DotCrew를 종료하면 함께 멈춰요", "It stops when DotCrew quits"),
                Leave::Update => self.t("업데이트하면 DotCrew가 다시 켜지면서 함께 멈춰요", "It stops when DotCrew starts again for the update"),
            };
            ui.add(Label::new(RichText::new(rest).size(14.0).color(hues().dim)).wrap());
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
        let mut room = Room::new();
        if what != "shell" {
            room.tab = Tab::Page;
        }
        if what != "shell" && self.shot_path.is_some() {
            let size = crate::term::Size { columns: 60, lines: 20, cell: (8, 16) };
            room.desks.push(Desk { number: 1, shell: Shell::sample(&demo(self.ko()), size, Default::default()), eye: Eye::default() });
        }
        if web::is_web(&what) {
            room.page.go(&what, ctx);
        }
        self.side.rooms.insert(place_of(s).into(), room);
        if std::env::var_os("DOTCREW_LEAVE").is_some() {
            self.side.leaving = Some(Leave::Update);
        }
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

    #[test]
    fn only_addresses_of_this_computer_open_beside_the_chat() {
        assert!(!takes_page("http://localhost:3000"), "nobody waits for one");
        catch_pages(true);
        assert!(!takes_page("https://example.com") && !takes_page("file:///etc/hosts"));
        assert!(takes_page("http://localhost:3000/a"));
        assert_eq!(caught_page().as_deref(), Some("http://localhost:3000/a"));
        assert!(caught_page().is_none() && !takes_page("http://localhost:3000"));
    }
}
