//! The page on which the person talks with a session: everyone on the left, what was said on the right, and a field
//! for the next words below. The agent runs where it was started, and this page reads and writes along with it.

use crate::app::{DeckApp, Tab};
use crate::crew::{self, Pose};
use crate::icons::{self, icon_button, Icon};
use crate::line::Halt;
use crate::monitor::{fmt_ago, Agent, Session, Snapshot};
use crate::past::Finding;
use crate::pick::{Pick, Picked};
use crate::reading;
use crate::review::Review;
use crate::search::{self, Wanted};
use crate::keep::{self, Keeping};
use crate::send::{self, Step};
use crate::side::Catch;
use crate::services;
use crate::settings::{tr, Lang, Settings};
use crate::talk::{sum_up, Deed, Note, Open, Piece, Talk, What};
use crate::theme::*;
use crate::todo::{self, Plan};
use crate::turn::Status;
use crate::ui::{back_button, column, bold, can_open, quiet_button, sign_button};
use crate::voice::{After, Stage, Trouble, Voice};
use chrono::{DateTime, Datelike, Local, NaiveDate};
use egui::{Align, Align2, Color32, FontId, Frame, Label, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Where the agent's words begin, right of its figure.
const INWARD: f32 = 44.0;
/// A long text of the person, such as a log, begins with this much.
const MINE_LINES: usize = 14;
const MINE_CHARS: usize = 1200;
/// So long a new terminal needs at most, if there is no question in it.
const STARTS_WITHIN: Duration = Duration::from_secs(12);

/// The second Escape has to come this soon.
const ESCAPE_WITHIN: Duration = Duration::from_secs(3);
/// So many commands are shown at once.
const COMMANDS: usize = 7;

/// So long the button says that it has copied something.
const COPIED_FOR: Duration = Duration::from_secs(3);

pub struct Chat {
    pub key: String,
    /// The session as it was last seen: it leaves the list some time after it was closed.
    last: Option<Session>,
    open: Option<Open>,
    /// Long texts and stretches of work that are shown in full.
    full: HashSet<u64>,
    /// How high everything was drawn last, for this width. What is out of sight only takes its place.
    heights: (f32, HashMap<u64, f32>),
    high: f32,
    offset: f32,
    start: u64,
    /// Where to go next in what was said.
    jump: Option<f32>,
    /// So far down it goes.
    end: f32,
    /// The place that the person has found in the search, until it is on the screen.
    goal: Option<Goal>,
    /// The talk is read from this piece on, or from near the end.
    from: Option<u64>,
    /// Where the words are marked that were looked for.
    marks: Option<(u64, Wanted)>,
    /// What the agent did there, as it was found among the changes.
    done: Option<u64>,
    /// The end of the talk when the person was last there.
    seen: u64,
    fresh: Option<Fresh>,
    ready_to_type: bool,
    /// A terminal was opened for a closed session, or could not be.
    again: Option<Again>,
    /// The command that connects a session was copied.
    copied: Option<Instant>,
    /// The person takes words away that were kept.
    trims: bool,
    /// The person has clicked "Empty" once. The second click does it.
    empties: bool,
    /// What the session has changed, and whether that is on the screen in place of the talk.
    pub review: Option<Review>,
    pub reviews: bool,
}

/// A place in what was said: the piece, how far down in it, and the words that were looked for.
pub struct Goal {
    pub id: u64,
    pub down: f32,
    pub wanted: Wanted,
    /// A single thing the agent did there.
    pub call: Option<u64>,
}

/// A new conversation: first its folder is chosen, then a terminal opens.
enum Fresh {
    Choosing(Finding, Option<Pick>),
    Starting(Start),
}

struct Start {
    folder: String,
    /// The terminal beside the chat that it runs in.
    desk: Option<u32>,
    name: String,
    /// Who was there before, in the list and with the mod.
    keys: HashSet<String>,
    here: HashSet<String>,
    at: Instant,
    trouble: Option<String>,
}

/// The person goes on with a session that was over.
struct Again {
    at: Instant,
    /// Its terminal, if that stands beside the chat.
    desk: Option<u32>,
    trouble: Option<String>,
}

impl Chat {
    pub fn of(s: &Session) -> Chat {
        Chat { last: Some(s.clone()), ..Chat::new(&s.key) }
    }

    /// One that has no transcript yet.
    pub fn is_new(&self) -> bool {
        self.fresh.is_some()
    }

    /// Its agent starts again in this terminal beside it.
    pub fn goes_on(&mut self, desk: Option<u32>) {
        self.again = desk.map(|desk| Again { at: Instant::now(), desk: Some(desk), trouble: None });
    }

    pub fn new(key: &str) -> Chat {
        Chat {
            key: key.into(),
            last: None,
            open: None,
            full: HashSet::new(),
            heights: (0.0, HashMap::new()),
            high: 0.0,
            offset: 0.0,
            start: 0,
            jump: None,
            end: 0.0,
            goal: None,
            from: None,
            marks: None,
            done: None,
            seen: 0,
            fresh: None,
            ready_to_type: true,
            again: None,
            copied: None,
            trims: false,
            empties: false,
            review: None,
            reviews: false,
        }
    }

    /// For a new conversation, which begins with its folder.
    fn choosing(ctx: &egui::Context) -> Chat {
        Chat { fresh: Some(Fresh::Choosing(Finding::start(false, false, ctx.clone()), None)), ..Chat::new("") }
    }

    pub fn to_the_end(&mut self) {
        self.jump = Some(self.end);
    }

    /// Reads the talk from this place on, and shows it.
    pub fn go_to(&mut self, goal: Goal) {
        (self.open, self.from) = (None, Some(goal.id));
        (self.marks, self.done, self.start) = (None, goal.call, 0);
        self.goal = Some(goal);
    }

    /// Nobody can see it: the text goes out of the memory, and nothing is read.
    pub fn rest(&mut self) {
        self.open = None;
        self.review = None;
    }
}

const CHAT: &str = "dotcrew:chat:";
/// The session whose notification was clicked, and what to open instead if there is no chat for it.
static WANTED: Mutex<Option<(String, String)>> = Mutex::new(None);
/// The window can be hidden, and then it looks only now and then.
static WINDOW: OnceLock<egui::Context> = OnceLock::new();

pub fn start(ctx: &egui::Context) {
    let _ = WINDOW.set(ctx.clone());
}

/// What a click on a notification about this session opens. Which of the two it is shows at the click, because
/// by then the question can be answered or the setting changed.
pub fn opens(s: &Session) -> String {
    let otherwise = if s.status.needs_you() { crate::jump::opens(s) } else { crate::seen::opens(s) };
    format!("{CHAT}{}\n{otherwise}", s.key)
}

/// `false` if this is not ours to open.
pub fn open(what: &str) -> bool {
    let Some((key, otherwise)) = what.strip_prefix(CHAT).and_then(|w| w.split_once('\n')) else { return false };
    *WANTED.lock().unwrap() = Some((key.into(), otherwise.into()));
    if let Some(ctx) = WINDOW.get() {
        ctx.request_repaint();
    }
    true
}

pub fn take_wanted() -> Option<(String, String)> {
    WANTED.lock().unwrap().take()
}

/// Whether a click outside of the window leads to the chat. A question that cannot be answered there is better
/// answered where it was asked.
pub fn is_for(s: &Session, settings: &Settings) -> bool {
    settings.open_chat && (s.status != Status::YourTurn || s.ask.is_some())
}

/// Sample sessions with this one in front, for pictures. "new" is the choice of a folder, "+" shows all of the work.
pub fn demo() -> Option<Chat> {
    let key = std::env::var("DOTCREW_CHAT").ok().filter(|_| cfg!(debug_assertions))?;
    let mut chat = Chat::new(key.trim_end_matches('+'));
    #[cfg(debug_assertions)]
    if key == "new" {
        chat.fresh = Some(Fresh::Choosing(crate::past::demo(std::env::var("DOTCREW_LANG").is_ok_and(|l| l == "ko")), None));
    }
    #[cfg(debug_assertions)]
    if key == "started" {
        let start = Start { folder: "/".into(), desk: Some(1), name: "mobile-app".into(), keys: HashSet::new(), here: HashSet::new(), at: Instant::now(), trouble: None };
        chat = Chat { fresh: Some(Fresh::Starting(start)), ..Chat::new("") };
    }
    // A place in the sample, and what was looked for: "3 refund".
    if let Some((id, words)) = std::env::var("DOTCREW_GOAL").ok().as_deref().and_then(|g| g.split_once(' ')) {
        chat.goal = Some(Goal { id: id.parse().unwrap_or(0), down: 0.5, wanted: Wanted::new(words), call: None });
    }
    chat.reviews = std::env::var_os("DOTCREW_EDITS").is_some();
    if key.ends_with('+') {
        chat.full.extend(0..100);
    }
    Some(chat)
}

/// The start of a long text, if it is long.
fn start_of(text: &str) -> Option<String> {
    let lines = text.lines().count();
    let chars = text.chars().count();
    (lines > MINE_LINES || chars > MINE_CHARS).then(|| {
        let start: Vec<&str> = text.lines().take(MINE_LINES - 2).collect();
        start.join("\n").chars().take(MINE_CHARS - 200).collect::<String>() + "…"
    })
}

pub fn button(ui: &mut Ui, text: &str, gold: bool, enabled: bool) -> egui::Response {
    let (ink, fill) = match (gold, enabled) {
        (true, true) => (hues().bg, hues().accent),
        (true, false) => (hues().faint, hues().track),
        _ => (hues().text, hues().control),
    };
    ui.add_enabled(enabled, egui::Button::new(RichText::new(text).font(bold(13.0)).color(ink)).fill(fill).min_size(Vec2::new(76.0, 32.0)))
}

/// So many words can be kept, and none that are longer.
const SAYINGS: usize = 12;
const LONG_SAYING: usize = 300;

fn can_be_kept(draft: &str, kept: &[String]) -> bool {
    let draft = draft.trim();
    !draft.is_empty() && kept.len() < SAYINGS && draft.chars().count() <= LONG_SAYING && !kept.iter().any(|k| k == draft)
}

/// Words that were kept, on a button that is as wide as they are.
fn saying(ui: &mut Ui, text: &str, trims: bool, enabled: bool) -> egui::Response {
    let ink = if enabled { hues().text } else { hues().faint };
    let mut job = egui::text::LayoutJob::simple_singleline(text.split_whitespace().collect::<Vec<_>>().join(" "), FontId::proportional(13.0), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(190.0);
    let words = ui.painter().layout_job(job);
    let sign = if trims { 16.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(words.size().x + sign + 20.0, 26.0), if enabled { Sense::click() } else { Sense::hover() });
    let fill = if enabled && resp.hovered() { hues().hover } else { hues().control };
    ui.painter().rect(rect, 7.0, fill, Stroke::new(1.0, if enabled { hues().control_border } else { hues().border }), egui::StrokeKind::Inside);
    if trims {
        icons::paint(ui.painter(), Icon::Less, Rect::from_center_size(rect.left_center() + Vec2::new(15.0, 0.0), Vec2::splat(10.0)), hues().err);
    }
    let at = Pos2::new(rect.left() + 10.0 + sign, rect.center().y - words.size().y / 2.0);
    ui.painter().galley(at, words, ink);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// The sessions as they stand in the list of the chats.
fn in_order(snap: &Snapshot) -> impl Iterator<Item = &Session> {
    let of = |f: fn(&Session) -> bool| snap.sessions.iter().filter(move |s| f(s));
    of(|s| s.status.needs_you()).chain(of(|s| s.status == Status::Working)).chain(of(|s| s.status == Status::Done)).chain(of(|s| s.status == Status::Resting))
}

/// Those with the same number stand below one title.
fn group_of(s: &Session) -> u8 {
    match s.status {
        Status::YourTurn | Status::Failed => 0,
        Status::Working => 1,
        Status::Done => 2,
        Status::Resting => 3,
    }
}

/// The commands that fit what was written behind the "/". Those that begin with it come first.
fn that_fit<'a>(all: &'a [send::Command], draft: &str) -> Vec<&'a send::Command> {
    let Some(name) = draft.strip_prefix('/').filter(|n| !n.contains(char::is_whitespace)).map(str::to_lowercase) else { return vec![] };
    let (first, second): (Vec<_>, Vec<_>) = all.iter().filter(|c| c.name.to_lowercase().contains(&name)).partition(|c| c.name.to_lowercase().starts_with(&name));
    first.into_iter().chain(second).collect()
}

/// "오늘", "어제", "12월 24일 목요일"
fn day_text(day: NaiveDate, today: NaiveDate, lang: Lang) -> String {
    match (today - day).num_days() {
        0 => return tr(lang, "오늘", "Today").into(),
        1 => return tr(lang, "어제", "Yesterday").into(),
        _ => {}
    }
    let is_old = day.year() != today.year();
    match lang {
        Lang::Ko => format!("{}{}월 {}일 {}요일", if is_old { format!("{}년 ", day.year()) } else { String::new() }, day.month(), day.day(), crate::day::weekday(day, lang)),
        Lang::En => day.format(if is_old { "%A, %B %-d, %Y" } else { "%A, %B %-d" }).to_string(),
    }
}

fn clock(when: Option<DateTime<Local>>) -> String {
    when.map(|w| w.format("%H:%M").to_string()).unwrap_or_default()
}

/// What was open stays open when more was read from before. A stretch of work can begin further back by then, and
/// has the place of its first piece.
fn still_open(full: &HashSet<u64>, pieces: &[Piece]) -> HashSet<u64> {
    full.iter().filter_map(|id| pieces[..pieces.partition_point(|p| p.id <= *id)].last()).map(|p| p.id).collect()
}

/// Under the last words of the agent: when they were said, and a button that copies them.
fn under_answer(ui: &mut Ui, look: &Look, text: &str, when: &str) {
    ui.add_space(5.0);
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    if ui.is_rect_visible(row) {
        let from = row.left_center() + Vec2::new(INWARD, 0.0);
        let time = ui.painter().text(from, Align2::LEFT_CENTER, when, FontId::proportional(13.0), hues().faint);
        let sign = Pos2::new(if when.is_empty() { from.x } else { time.right() + 14.0 }, from.y - 6.5);
        reading::copy_button(ui, Rect::from_min_size(sign, Vec2::splat(13.0)), text, look.lang, false, true);
    }
}

/// About how far down in a stretch of work something was done, from 0 to 1.
fn down_to(what: &What, call: u64) -> f32 {
    let What::Did(all) = what else { return 0.0 };
    let high = |d: &Deed| 22.0 + d.change.as_ref().map_or(0.0, |c| 22.0 + 19.0 * c.lines.len() as f32);
    let before: f32 = all.iter().take_while(|d| d.at != call).map(high).sum();
    let whole: f32 = all.iter().map(high).sum();
    if all.iter().any(|d| d.at == call) { (26.0 + before) / (26.0 + whole) } else { 0.0 }
}

/// Something that the person has said, at the right side, and when.
fn mine(ui: &mut Ui, text: &str, below: Option<(&str, Color32)>, fill: Color32, when: &str) -> egui::Response {
    let most = (ui.available_width() * 0.72).max(200.0);
    let pad = Vec2::new(13.0, 9.0);
    let mut words = egui::text::LayoutJob::simple(text.into(), FontId::proportional(reading::SIZE), hues().text, most - 2.0 * pad.x);
    words.sections.iter_mut().for_each(|s| s.format.line_height = Some(reading::line_high(reading::SIZE)));
    let words = ui.painter().layout_job(search::marked(ui, words));
    let note = below.map(|(t, color)| ui.painter().layout(t.into(), FontId::proportional(13.0), color, most - 2.0 * pad.x));
    let under = note.as_ref().map_or(Vec2::ZERO, |n| n.size() + Vec2::new(0.0, if text.is_empty() { 0.0 } else { 5.0 }));
    let words_high = if text.is_empty() { 0.0 } else { words.size().y };
    let size = Vec2::new(words.size().x.max(under.x), words_high + under.y) + 2.0 * pad;
    let (row, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size.y), Sense::hover());
    let bubble = Rect::from_min_size(Pos2::new(row.right() - size.x, row.top()), size);
    ui.painter().rect_filled(bubble, 10.0, fill);
    ui.painter().text(bubble.left_bottom() - Vec2::new(8.0, 3.0), Align2::RIGHT_BOTTOM, when, FontId::proportional(13.0), hues().dim);
    if !text.is_empty() {
        let at = Rect::from_min_size(bubble.min + pad, words.size());
        // A child of its own, so that what comes next begins below the bubble.
        ui.new_child(egui::UiBuilder::new().id_salt("mine").max_rect(at)).add(Label::new(words).selectable(true));
    }
    if let Some(note) = note {
        ui.painter().galley(bubble.left_bottom() + Vec2::new(pad.x, -pad.y - note.size().y), note, hues().dim);
    }
    response
}

/// A quiet line that shows more when it is clicked.
fn fold(ui: &mut Ui, text: &str, is_open: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::click());
    let ink = if resp.hovered() { hues().dim } else { hues().faint };
    let icon = Rect::from_center_size(rect.left_center() + Vec2::new(6.0, 0.0), Vec2::splat(12.0));
    icons::paint(ui.painter(), if is_open { Icon::Less } else { Icon::More }, icon, ink);
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), FontId::proportional(13.0), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 20.0);
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(Align2::LEFT_CENTER.align_size_within_rect(galley.size(), rect.with_min_x(rect.left() + 20.0)).min, galley, ink);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// What the agent did, one by one.
fn deeds(ui: &mut Ui, all: &[Deed], ko: bool, done: Option<u64>) {
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.spacing_mut().interact_size.y = 17.0;
    for deed in all {
        let is_it = done == Some(deed.at);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(RichText::new(deed.kind.name(ko)).size(13.0).color(if is_it { hues().accent } else { hues().faint }));
            ui.add(Label::new(RichText::new(&deed.about).font(FontId::monospace(13.0)).color(if is_it { hues().accent } else { hues().dim })).truncate()).on_hover_text(&deed.about);
        });
        if let Some(change) = &deed.change {
            Frame::NONE.fill(hues().code).corner_radius(7.0).inner_margin(Margin::symmetric(11, 8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                // The line above has the name of the file.
                reading::lines(ui, change);
            });
            ui.add_space(2.0);
        }
    }
}

struct Look {
    lang: Lang,
    figure: u32,
    width: f32,
    /// What the person has come to see.
    done: Option<u64>,
}

/// One piece of the talk. Says whether the person wants to see more or less of it.
fn piece(ui: &mut Ui, look: &Look, piece: &Piece, first: bool, is_full: bool) -> bool {
    let ko = look.lang == Lang::Ko;
    if first {
        let at = Rect::from_min_size(ui.cursor().min, Vec2::new(34.0, 24.0));
        crew::figure(look.figure).paint(ui.painter(), at, Pose::Sit, hues().bg);
    }
    let inside = |ui: &mut Ui, add: &mut dyn FnMut(&mut Ui)| {
        Frame::NONE.inner_margin(Margin { left: INWARD as i8, right: 0, top: 0, bottom: 0 }).show(ui, |ui| {
            ui.set_width(look.width - INWARD);
            add(ui);
        });
    };
    let mut toggled = false;
    match &piece.what {
        What::Mine(text, pictures) => {
            let short = start_of(text);
            let note = (*pictures > 0).then(|| match (ko, pictures) {
                (true, n) => format!("그림 {n}장"),
                (false, 1) => "1 picture".into(),
                (false, n) => format!("{n} pictures"),
            });
            mine(ui, if is_full { text } else { short.as_deref().unwrap_or(text) }, note.as_deref().map(|n| (n, hues().dim)), hues().selected, &clock(piece.when));
            if short.is_some() {
                ui.add_space(4.0);
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    toggled = quiet_button(ui, if is_full { tr(look.lang, "줄여 보기", "Show less") } else { tr(look.lang, "전부 보기", "Show all of it") });
                });
            }
        }
        What::Agents(text) => {
            inside(ui, &mut |ui| reading::words(ui, text, look.lang));
        }
        What::Did(all) => {
            inside(ui, &mut |ui| {
                toggled = fold(ui, &sum_up(all, ko), is_full);
                if is_full {
                    deeds(ui, all, ko, look.done);
                }
            });
        }
        What::Note(note) => {
            let text = match note {
                Note::Stopped => tr(look.lang, "여기서 멈췄어요", "You stopped it here"),
                Note::SummedUp => tr(look.lang, "여기까지의 대화를 에이전트가 요약했어요", "The agent summed up what was said until here"),
                Note::Denied => tr(look.lang, "거절했어요", "You said no"),
            };
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(13.0), hues().faint);
        }
        What::Error(text) => {
            inside(ui, &mut |ui| drop(ui.add(Label::new(RichText::new(text).size(14.0).color(hues().err)).wrap())));
        }
    }
    toggled
}

/// Whether the agent has said something since the person was at the end.
fn is_news(pieces: &[Piece], seen: u64) -> bool {
    pieces.iter().rev().take_while(|p| p.id > seen).any(|p| matches!(p.what, What::Agents(_) | What::Error(_)))
}

/// Above the end of the talk, while the person reads further up. Says whether they want to go there.
fn to_end(ui: &mut Ui, area: Rect, asks: bool, news: bool, lang: Lang) -> bool {
    let (text, ink, fill) = match (asks, news) {
        (true, _) => (tr(lang, "내 차례 보기", "See your turn"), hues().on_bright, hues().fire),
        (_, true) => (tr(lang, "새 답 보기", "See the new answer"), hues().bg, hues().accent),
        _ => (tr(lang, "맨 아래로", "To the end"), hues().text, hues().control),
    };
    let size = Vec2::new(if lang == Lang::Ko { 104.0 } else { 150.0 }, 30.0);
    let at = Rect::from_min_size(Pos2::new((area.center().x - size.x / 2.0).round(), area.bottom() - size.y - 10.0), size);
    let place = egui::UiBuilder::new().id_salt("to the end").max_rect(at);
    let label = egui::Button::new(RichText::new(text).font(bold(13.0)).color(ink)).fill(fill).stroke(Stroke::new(1.0, hues().control_border)).corner_radius(15.0);
    ui.new_child(place).add_sized(size, label).clicked()
}

/// The least a list beside a chat needs, and the least that stays for what is next to it.
const SIDE: f32 = 180.0;
/// The widest that a talk and the field below it get. Longer lines are hard to read.
const TALK: f32 = 740.0;
/// Next to a talk there is room for the scroll bar.
const TALK_SIDES: [f32; 2] = [0.0, 10.0];
/// A row of the list this wide has room for the state next to the name.
const ROOMY: f32 = 236.0;
const BESIDE: f32 = 400.0;
/// The inner margin of the box with the field, at both sides.
const DOCK: f32 = 6.0;
/// More marks than this in one line say nothing.
const MARKS: usize = 10;

/// How wide the list is in a window with this much room: as it was pulled, or its own width when it never was.
pub fn side_width(pulled: f32, room: f32, own: f32) -> f32 {
    // Whole points, or the line next to it gets lost between two of them.
    if pulled > 0.0 { pulled.clamp(SIDE, (room - BESIDE).max(SIDE)).round() } else { own.round() }
}

/// What the person does with a line between two parts of the window.
pub struct Grip {
    /// Where the line is pulled to.
    pub at: Option<f32>,
    /// Two clicks: back to where it was at first.
    pub reset: bool,
    /// The new width is to be kept.
    pub done: bool,
}

/// Draws a line from top to bottom that can be pulled.
pub fn grip(ui: &mut Ui, name: &str, x: f32, high: egui::Rangef, tip: &str) -> Grip {
    let area = Rect::from_x_y_ranges(x - 4.0..=x + 4.0, high);
    let resp = ui.interact(area, egui::Id::unique(name), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    let at = resp.interact_pointer_pos().filter(|_| resp.dragged()).map(|p| p.x);
    if at.is_some() {
        ui.ctx().request_repaint();
    }
    let is_held = resp.hovered() || resp.dragged();
    ui.painter().vline(x, high, if is_held { Stroke::new(2.0, hues().accent) } else { Stroke::new(1.0, hues().border) });
    let reset = resp.double_clicked();
    let done = resp.drag_stopped() || reset;
    if !resp.dragged() {
        resp.on_hover_text_at_pointer(tip);
    }
    Grip { at, reset, done }
}

/// The line at the right end of a list. Says when the width is to be kept.
fn pull_line(ui: &mut Ui, whole: Rect, wide: f32, pulled: &mut f32, tip: &str) -> bool {
    let held = grip(ui, "side", whole.left() + wide, whole.y_range(), tip);
    if let Some(x) = held.at {
        *pulled = side_width((x - whole.left()).max(1.0), whole.width(), wide);
    }
    if held.reset {
        *pulled = 0.0;
    }
    held.done
}

/// The steps of the agent: done, at work, and to come.
fn steps(ui: &mut Ui, plan: &Plan) {
    ui.spacing_mut().item_spacing = Vec2::new(10.0, 7.0);
    if !plan.intro.is_empty() {
        ui.add(Label::new(RichText::new(&plan.intro).size(14.0).color(hues().dim)).wrap());
    }
    for step in &plan.steps {
        ui.horizontal_top(|ui| {
            let (place, resp) = ui.allocate_exact_size(Vec2::new(12.0, 19.0), Sense::hover());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, step.state == todo::State::Done, &step.text));
            let color = match step.state {
                todo::State::Done => hues().faint,
                todo::State::Runs => hues().text,
                todo::State::Waits => hues().dim,
            };
            step_mark(ui, place.center(), step.state);
            let mut words = RichText::new(&step.text).size(14.0).color(color);
            if step.state == todo::State::Done {
                words = words.strikethrough();
            } else if step.state == todo::State::Runs {
                words = words.font(bold(14.0));
            }
            ui.add(Label::new(words).wrap());
        });
    }
}

fn step_mark(ui: &Ui, at: Pos2, state: todo::State) {
    let mark = Rect::from_center_size(at, Vec2::splat(10.0));
    match state {
        todo::State::Done => ui.painter().rect_filled(mark, 2.0, hues().control_border),
        todo::State::Runs => ui.painter().rect_filled(mark, 2.0, hues().accent),
        todo::State::Waits => ui.painter().rect_stroke(mark, 2.0, Stroke::new(1.0, hues().control_border), egui::StrokeKind::Inside),
    };
}

/// It needs the person, and not only time.
fn is_loud(line: &crate::line::Line) -> bool {
    line.halt.as_ref().is_some_and(|h| !h.is_calm()) && !line.waits()
}

/// The steps of the agent, while it is at them.
fn plan_of(chat: &Chat, s: &Session) -> Option<Plan> {
    let open = chat.open.as_ref().filter(|_| s.status == Status::Working)?;
    let plan = open.talk().plan.clone();
    plan.is_shown().then_some(plan)
}

/// The step that stands for the whole plan while it is folded: the one at work, or the next. Counted from 1.
fn step_now(plan: &Plan) -> Option<(usize, &str)> {
    let find = |state| plan.steps.iter().position(|s| s.state == state);
    let at = find(todo::State::Runs).or_else(|| find(todo::State::Waits))?;
    Some((at + 1, &plan.steps[at].text))
}

/// The line between two parts of the box that the field is in, from one edge to the other.
fn divider(ui: &mut Ui) {
    ui.add_space(5.0);
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.left() - DOCK..=r.right() + DOCK, r.top(), Stroke::new(1.0, hues().border));
    ui.add_space(5.0);
}

impl DeckApp {
    /// The line between a list and what is next to it.
    pub fn pull_side(&mut self, ui: &mut Ui, whole: Rect, wide: f32) {
        let tip = self.t("끌어서 너비를 바꿔요. 두 번 누르면 처음대로", "Pull to change the width. Two clicks put it back");
        if pull_line(ui, whole, wide, &mut self.settings.list_width, tip) {
            self.save_settings();
        }
    }

    /// Nothing of the talk is on the screen any more.
    pub fn leave_chat(&mut self) {
        if let Some(chat) = self.chat.take() {
            self.put_away(chat);
        }
    }

    /// One that has just begun is not in the list yet, and its terminal would be out of reach.
    fn put_away(&mut self, chat: Chat) {
        if matches!(&chat.fresh, Some(Fresh::Starting(s)) if s.desk.is_some()) {
            self.begun.push(chat);
        }
    }

    /// Whether an agent for this folder starts beside the chat.
    pub fn runs_beside(&self, folder: &str) -> bool {
        self.settings.chats_beside && !crate::wsl::is_inside(folder)
    }

    /// Opens the chat of a session that is over, and goes on with it in a terminal beside it.
    pub fn go_on_beside(&mut self, s: &Session, command: &str) {
        self.open_chat(s);
        let desk = self.side.run(crate::side::place_of(s), command);
        if let Some(chat) = &mut self.chat {
            chat.again = Some(Again { at: Instant::now(), desk: Some(desk), trouble: None });
        }
    }

    /// Opens the talk with a session.
    pub fn open_chat(&mut self, s: &Session) {
        self.leave_chat();
        self.look_at(std::slice::from_ref(s));
        self.chat = Some(Chat::of(s));
    }

    /// Opens the talk where something was said.
    pub fn open_chat_at(&mut self, s: &Session, goal: Goal) {
        self.open_chat(s);
        if let Some(chat) = &mut self.chat {
            chat.go_to(goal);
        }
    }

    pub fn chat_page(&mut self, ui: &mut Ui, snap: &Snapshot) {
        let Some(mut chat) = self.chat.take() else { return };
        // The one of a sample picture is found by the start of its name.
        if let Some(s) = snap.sessions.iter().find(|s| s.key == chat.key || cfg!(debug_assertions) && chat.key.starts_with("demo-") && s.key.starts_with(&chat.key)) {
            chat.key.clone_from(&s.key);
            chat.last = Some(s.clone());
        } else if let Some(last) = &mut chat.last {
            (last.open, last.ask, last.host) = (false, None, None);
            if last.status != Status::Failed {
                last.status = Status::Resting;
            }
        }
        self.outbox.expects = false;
        self.find_fresh(&mut chat, snap);
        self.find_begun(snap);
        if let Some(s) = chat.last.as_ref().filter(|s| chat.again.is_some() && s.open && self.outbox.is_here(&s.key)) {
            chat.ready_to_type |= self.side.is_ready(crate::side::place_of(s));
        }
        // Whoever reads along has seen the result.
        if chat.fresh.is_none() && ui.input(|i| i.focused) {
            if let Some(s) = chat.last.as_ref().filter(|s| s.unseen) {
                self.look_at(std::slice::from_ref(s));
            }
        }
        if chat.reviews {
            if let Some(s) = chat.last.clone().filter(|_| chat.fresh.is_none()) {
                chat.review.get_or_insert_with(|| Review::new(&s, self.settings.language, ui.ctx()));
                self.review_page(ui, &mut chat, &s);
                self.chat = Some(chat);
                return;
            }
        }
        let mut next = None;
        // Escape first closes a menu and lets go of a tab.
        let is_busy = egui::Popup::is_any_open(ui.ctx()) || self.side.is_pulled();
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape)) && ui.memory(|m| m.focused().is_none()) && !is_busy;
        // While the agent works, it ends the turn, as in the terminal. The first one only says so, because work would be lost.
        let works = chat.fresh.is_none() && chat.last.as_ref().is_some_and(|s| s.status == Status::Working && self.outbox.can(&s.key, "stop"));
        if escape && works {
            match self.escape.filter(|at| at.elapsed() < ESCAPE_WITHIN) {
                Some(_) => self.stop_turn(&chat.key),
                None => self.escape = Some(Instant::now()),
            }
            chat.ready_to_type = true;
        }
        let mut close = escape && !works;
        let whole = ui.max_rect();
        let wide = side_width(self.settings.list_width, whole.width(), (whole.width() * 0.3).clamp(210.0, 280.0));
        #[cfg(debug_assertions)]
        if let Some(s) = chat.last.as_ref().filter(|_| chat.fresh.is_none()) {
            self.demo_side(s, ui.ctx());
        }
        #[cfg(debug_assertions)]
        if let Some(Fresh::Starting(start)) = chat.fresh.as_ref().filter(|_| self.shot_path.is_some()) {
            if !self.side.is_shown(&start.folder) {
                self.side.run(&start.folder, "claude");
            }
        }
        let beside = match &chat.fresh {
            Some(Fresh::Starting(start)) => start.desk.map(|_| start.folder.clone()),
            Some(Fresh::Choosing(..)) => None,
            None => chat.last.as_ref().map(|s| crate::side::place_of(s).to_string()),
        };
        let beside = beside.filter(|place| self.side.is_shown(place));
        let (list, right) = match &beside {
            Some(_) => crate::side::columns(whole.width(), wide, self.settings.right_width),
            None => (Some(wide), 0.0),
        };
        if let Some(place) = &beside {
            egui::Panel::right("beside")
                .exact_size(right)
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::NONE.fill(hues().bg))
                .show(ui, |ui| {
                    if self.side.shows_facts(place) {
                        let made = chat.review.as_ref().map(Review::made).unwrap_or_default();
                        self.side.about = chat.last.clone().filter(|_| chat.fresh.is_none()).map(|s| (s, made));
                    }
                    self.side_pane(ui, place);
                    self.side.about = None;
                });
        }
        if let Some(wide) = list {
            egui::Panel::left("chats")
                .exact_size(wide)
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::NONE.fill(hues().bg).inner_margin(Margin { left: 12, right: 10, top: 18, bottom: 16 }))
                .show(ui, |ui| self.chat_list(ui, snap, &chat, &mut next, &mut close));
        }
        crate::side::catch_pages(match self.settings.links_beside {
            _ if chat.fresh.is_some() => Catch::Nothing,
            true if cfg!(windows) => Catch::All(self.t("옆에 열려요. Ctrl을 누른 채 누르면 쓰던 브라우저로", "Opens beside the chat. Hold Ctrl for your own browser")),
            true => Catch::All(self.t("옆에 열려요. ⌘를 누른 채 누르면 쓰던 브라우저로", "Opens beside the chat. Hold ⌘ for your own browser")),
            false => Catch::Here,
        });
        egui::CentralPanel::default().frame(Frame::NONE.fill(hues().bg).inner_margin(Margin { left: 18, right: 22, top: 16, bottom: 16 })).show(ui, |ui| {
            match &mut chat.fresh {
                Some(Fresh::Choosing(..)) => column(ui, TALK_SIDES, TALK, |ui| self.choose_folder(ui, snap, &mut chat)),
                Some(Fresh::Starting(_)) => {
                    if list.is_none() && back_button(ui, self.t("목록으로", "Back to the list")) {
                        close = true;
                    }
                    column(ui, TALK_SIDES, TALK, |ui| self.starting(ui, &mut chat));
                }
                None => match chat.last.clone() {
                    Some(s) => {
                        if list.is_none() && back_button(ui, self.t("목록으로", "Back to the list")) {
                            close = true;
                        }
                        ui.add_space(if list.is_none() { 6.0 } else { 0.0 });
                        self.stopped_line(ui, snap, Some(&s.key));
                        self.talk_with(ui, &mut chat, &s);
                    }
                    None => close = snap.scanned_at.is_some(),
                },
            }
        });
        if let (Some(url), Some(s)) = (crate::side::caught_page(), &chat.last) {
            self.side.browse(s, &url, ui.ctx());
        }
        if beside.is_some() {
            self.pull_right(ui, whole, right);
        }
        if let Some(wide) = list {
            self.pull_side(ui, whole, wide);
        }
        self.beside = beside.filter(|_| next.is_none() && !close);
        // The menu bar can have closed or changed it in the meantime.
        if let Some(next) = next {
            self.put_away(chat);
            self.chat = Some(next);
        } else if close {
            self.put_away(chat);
        } else {
            self.chat = Some(chat);
        }
    }

    fn chat_list(&mut self, ui: &mut Ui, snap: &Snapshot, chat: &Chat, next: &mut Option<Chat>, close: &mut bool) {
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(self.t("대화", "Chats")).font(bold(20.0)).color(hues().text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let back = if self.finding.is_some() { self.t("검색으로", "Back to the search") } else { self.t("목록으로", "Back to the list") };
                *close |= back_button(ui, back);
            });
        });
        ui.add_space(8.0);
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(2.0);
            let label = RichText::new(self.t("새 대화", "New chat")).font(bold(13.0)).color(hues().text);
            let size = Vec2::new(ui.available_width(), 34.0);
            if ui.add_sized(size, egui::Button::new(label).fill(hues().control)).clicked() {
                *next = Some(Chat::choosing(ui.ctx()));
            }
            ui.add_space(6.0);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                egui::ScrollArea::vertical().id_salt("chats").auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    self.begun_rows(ui, chat, next);
                    let mut group = None;
                    for s in in_order(snap) {
                        let is_of = |other: &Session| group_of(other) == group_of(s);
                        if group.replace(group_of(s)) != Some(group_of(s)) {
                            let all: Vec<_> = snap.sessions.iter().filter(|s| is_of(s)).collect();
                            let (title, color) = match s.status {
                                Status::YourTurn | Status::Failed => (self.t("내 차례", "Your turn"), hues().fire_text),
                                Status::Working => (self.t("일하는 중", "At work"), hues().dim),
                                Status::Resting => (self.t("쉬는 중", "Resting"), hues().dim),
                                Status::Done if all.iter().all(|s| s.unseen) => (self.t("새로 끝났어요", "New results"), hues().dim),
                                Status::Done => (self.t("끝났어요", "Finished"), hues().dim),
                            };
                            Frame::NONE.inner_margin(Margin { left: 8, right: 0, top: 0, bottom: 0 }).show(ui, |ui| crate::ui::group_title(ui, title, all.len(), color, None));
                        }
                        if self.chat_row(ui, s, chat.fresh.is_none() && s.key == chat.key) && s.key != chat.key {
                            self.look_at(std::slice::from_ref(s));
                            *next = Some(Chat::of(s));
                        }
                    }
                });
            });
        });
    }

    /// New chats that wait for their first words.
    fn begun_rows(&mut self, ui: &mut Ui, chat: &Chat, next: &mut Option<Chat>) {
        let row = |app: &DeckApp, ui: &mut Ui, start: &Start, selected: bool| {
            let below = app.t("첫마디를 기다려요", "Waits for your first words");
            app.list_row(ui, &start.name, (app.t("새 대화", "New chat"), hues().accent), below, Pose::Sit, false, selected)
        };
        if let Some(Fresh::Starting(start)) = &chat.fresh {
            row(self, ui, start, true);
        }
        let mut clicked = None;
        for (i, one) in self.begun.iter().enumerate() {
            if let Some(Fresh::Starting(start)) = &one.fresh {
                if ui.push_id(("begun", i), |ui| row(self, ui, start, false)).inner {
                    clicked = Some(i);
                }
            }
        }
        if let Some(i) = clicked {
            *next = Some(self.begun.remove(i));
        }
    }

    fn chat_row(&self, ui: &mut Ui, s: &Session, selected: bool) -> bool {
        let pose = match s.status {
            Status::YourTurn => Pose::Wave,
            Status::Failed => Pose::Down,
            Status::Resting => Pose::Sleep,
            _ => Pose::Sit,
        };
        let ago = fmt_ago(s.modified, self.ko());
        // The title of the group says the rest.
        let state = match s.status {
            Status::Failed => (self.t("에러", "Error"), hues().err),
            Status::Done if s.unseen => (ago.as_str(), hues().accent),
            _ => (ago.as_str(), hues().faint),
        };
        let below = match s.status {
            Status::YourTurn | Status::Working if s.title.is_empty() => s.activity.clone(),
            _ if s.title.is_empty() => crate::notify::plain_start(&s.last_text, 80),
            _ => s.title.clone(),
        };
        self.list_row(ui, &s.project_name, state, &below, pose, s.status == Status::Resting && !selected, selected)
    }

    #[allow(clippy::too_many_arguments)]
    fn list_row(&self, ui: &mut Ui, name: &str, (state, color): (&str, Color32), below: &str, pose: Pose, quiet: bool, selected: bool) -> bool {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 50.0), Sense::click());
        if selected || resp.hovered() {
            ui.painter().rect_filled(rect, 9.0, if selected { hues().card_hi } else { hues().card });
        }
        let figure = Rect::from_center_size(Pos2::new(rect.left() + 27.0, rect.center().y), Vec2::new(36.0, 26.0));
        crew::figure(self.figure_of(name)).paint(ui.painter(), figure, pose, if selected { hues().card_hi } else { hues().bg });
        let put = |text: &str, font: FontId, color: Color32, at: Rect, align: Align2| {
            let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(at.width().max(0.0));
            let galley = ui.painter().layout_job(job);
            let wide = galley.size().x;
            ui.painter().galley(align.align_size_within_rect(galley.size(), at).min, galley, color);
            wide
        };
        let line = |top: f32| Rect::from_min_max(Pos2::new(rect.left() + 54.0, rect.top() + top), Pos2::new(rect.right() - 10.0, rect.top() + top + 18.0));
        let above = line(6.0);
        // In a narrow list the name needs all of its line, and the state begins the next one.
        let roomy = rect.width() >= ROOMY;
        let taken = if roomy { put(state, FontId::proportional(13.0), color, above, Align2::RIGHT_CENTER) } else { -8.0 };
        put(name, bold(14.0), if quiet { hues().dim } else { hues().text }, above.with_max_x(above.right() - taken - 8.0), Align2::LEFT_CENTER);
        let second = line(26.0);
        let taken = if roomy { 0.0 } else { put(state, FontId::proportional(13.0), color, second, Align2::LEFT_CENTER) + 8.0 };
        put(below, FontId::proportional(13.0), if quiet { hues().faint } else { hues().dim }, second.with_min_x(second.left() + taken), Align2::LEFT_CENTER);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{name}, {below}, {state}")));
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    fn talk_with(&mut self, ui: &mut Ui, chat: &mut Chat, s: &Session) {
        self.chat_head(ui, chat, s);
        egui::Panel::bottom("words").resizable(false).show_separator_line(false).frame(Frame::NONE.fill(hues().bg).inner_margin(Margin { left: 0, right: 0, top: 8, bottom: 0 })).show(ui, |ui| {
            column(ui, TALK_SIDES, TALK, |ui| self.composer(ui, chat, s));
        });
        self.messages(ui, chat, s);
    }

    /// The place where the session is, and the whole chat as a file.
    pub fn keep_chat(&mut self, ui: &mut Ui, s: &Session) {
        let is_its = |key: &str| key == s.key || cfg!(debug_assertions) && key == "demo-" && s.key.starts_with(key);
        let step = self.keeping.as_ref().filter(|(key, _)| is_its(key)).and_then(|(_, k)| k.step());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            self.place_button(ui, s);
            let rests = !matches!(step, Some(keep::Step::Asking | keep::Step::Writing));
            if button(ui, self.t("대화 저장", "Save chat"), false, rests).on_hover_text(self.t("처음부터 끝까지 Markdown 파일로 저장해요", "Saves all of it as a Markdown file")).clicked() {
                self.keeping = Some((s.key.clone(), Keeping::start(s, self.settings.language, ui.ctx())));
            }
            match &step {
                Some(keep::Step::Writing) => {
                    ui.label(RichText::new(self.t("저장하는 중", "Saving")).size(13.0).color(hues().accent));
                }
                Some(keep::Step::Done(path)) => {
                    ui.label(RichText::new(self.t("저장했어요", "Saved")).size(13.0).color(hues().accent)).on_hover_text(path.display().to_string());
                    if quiet_button(ui, self.t("폴더에서 보기", "Show in folder")) {
                        services::show_file(path.as_path());
                    }
                }
                Some(keep::Step::Failed(why)) => {
                    ui.add(Label::new(RichText::new(format!("{} {why}", self.t("저장하지 못했어요:", "Could not save it:"))).size(13.0).color(hues().err)).wrap());
                }
                Some(keep::Step::Asking) | None => {}
            }
        });
    }

    fn chat_head(&mut self, ui: &mut Ui, chat: &mut Chat, s: &Session) {
        ui.horizontal(|ui| {
            ui.set_min_height(40.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 30.0), Sense::hover());
            let pose = if s.open { Pose::Sit } else { Pose::Sleep };
            crew::figure(self.figure_of(&s.project_name)).paint(ui.painter(), rect, pose, hues().bg);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.side_button(ui, crate::side::place_of(s));
                self.info_button(ui, crate::side::place_of(s));
                ui.add_space(4.0);
                self.changes_button(ui, chat, s);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(Label::new(RichText::new(&s.project_name).font(bold(16.0)).color(hues().text)).truncate());
                    // More about it is in the info tab.
                    let below = if s.title.is_empty() { &s.origin } else { &s.title };
                    ui.add(Label::new(RichText::new(below).size(13.0).color(hues().dim)).truncate());
                });
            });
        });
        ui.add_space(8.0);
        let r = ui.available_rect_before_wrap();
        ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, hues().border));
        ui.add_space(1.0);
    }

    /// Leads to the terminal or the app that the session is in, or to its project.
    fn place_button(&mut self, ui: &mut Ui, s: &Session) {
        if can_open(s) || s.host.is_some() {
            let label = match &s.host {
                Some(host) => host.label(self.ko()),
                None if s.project_path == services::CLAUDE_APP => self.t("Claude 열기", "Open Claude").into(),
                None => self.t("프로젝트 열기", "Open project").into(),
            };
            if button(ui, &label, false, true).on_hover_text(self.open_tip(s)).clicked() {
                self.go_to(s);
            }
        }
    }

    /// Shows what the session has changed, once it has.
    fn changes_button(&mut self, ui: &mut Ui, chat: &mut Chat, s: &Session) {
        // Looking for changes would wake up a Linux, so there it waits for the click.
        let asleep = crate::wsl::is_inside(&s.key);
        if chat.review.is_none() && !asleep {
            chat.review = Some(Review::new(s, self.settings.language, ui.ctx()));
        }
        let n = chat.review.as_ref().and_then(Review::count);
        if asleep || n.is_some_and(|n| n > 0) {
            let label = match n {
                Some(n) if self.ko() => format!("고친 파일 {n}"),
                Some(1) => "1 changed file".into(),
                Some(n) => format!("{n} changed files"),
                None => self.t("고친 파일", "Changed files").into(),
            };
            chat.reviews = quiet_button(ui, &label);
        }
    }

    fn messages(&mut self, ui: &mut Ui, chat: &mut Chat, s: &Session) {
        let key = chat.key.clone();
        #[cfg(debug_assertions)]
        if key.starts_with("demo-") && chat.open.is_none() {
            chat.open = Some(Open::demo(&key, self.settings.language));
        }
        let open = chat.open.get_or_insert_with(|| Open::new(&key, s.agent == Agent::Codex, chat.from, ui.ctx().clone()));
        open.changed(s.modified);
        let talk = open.talk();
        let room = ui.available_height();
        let look = Look { lang: self.settings.language, figure: self.figure_of(&s.project_name), width: (ui.available_width() - TALK_SIDES[1]).min(TALK), done: chat.done };
        if chat.heights.0 != look.width {
            chat.heights = (look.width, HashMap::new());
        }
        let mut more = false;
        let was = chat.high;
        let mut area = egui::ScrollArea::vertical().id_salt(("talk", &key)).auto_shrink([false, false]);
        let jump = chat.jump.take();
        // Else it would stay at the end, where every talk begins.
        area = area.stick_to_bottom(jump.is_none_or(|y| y == chat.end));
        // More was read from before: what the person was reading stays where it is.
        let longer = chat.start != 0 && chat.start != talk.start;
        if chat.start != talk.start && !longer {
            chat.start = talk.start;
        }
        if longer {
            chat.full = still_open(&chat.full, &talk.pieces);
        }
        if let Some(y) = jump {
            area = area.vertical_scroll_offset(y);
        }
        // The piece itself, or the stretch that it has become a part of.
        let goal = chat.goal.as_ref().filter(|_| talk.ready).and_then(|g| Some((talk.pieces[..talk.pieces.partition_point(|p| p.id <= g.id)].last()?, g))).map(|(p, g)| (p.id, g.call.map_or(g.down, |call| down_to(&p.what, call))));
        if let Some((id, _)) = goal {
            chat.full.insert(id);
        }
        let mut goal_at = None;
        let today = Local::now().date_naive();
        ui.spacing_mut().item_spacing.y = 0.0;
        let out = area.show(ui, |ui| column(ui, TALK_SIDES, TALK, |ui| {
            // A short talk stands at the bottom, next to the field.
            ui.add_space((room - chat.high).max(0.0));
            let top = ui.cursor().top();
            ui.add_space(10.0);
            if !talk.ready {
                ui.label(RichText::new(self.t("대화를 읽고 있어요", "Reading what was said")).size(14.0).color(hues().dim));
            } else if talk.pieces.is_empty() {
                ui.label(RichText::new(self.t("아직 나눈 말이 없어요", "Nothing was said yet")).size(14.0).color(hues().dim));
            }
            if talk.more && talk.reads_more {
                let label = RichText::new(self.t("앞의 대화를 읽고 있어요", "Reading what was before")).size(13.0).color(hues().faint);
                ui.vertical_centered(|ui| ui.add(egui::Button::new(label).frame(false).sense(Sense::hover())));
                ui.add_space(12.0);
            } else if talk.more {
                ui.vertical_centered(|ui| more = quiet_button(ui, self.t("앞의 대화 더 보기", "Show what was before")));
                ui.add_space(12.0);
            }
            let mut before: Option<&What> = None;
            let mut day = None;
            for (i, p) in talk.pieces.iter().enumerate() {
                let is_mine = |w: &What| matches!(w, What::Mine(..));
                let apart = match before {
                    None => 0.0,
                    Some(w) if is_mine(w) != is_mine(&p.what) => 18.0,
                    Some(What::Did(_)) => 8.0,
                    Some(_) if matches!(p.what, What::Did(_)) => 6.0,
                    Some(_) => 12.0,
                };
                ui.add_space(apart);
                let new_day = p.when.map(|w| w.date_naive()).filter(|d| day != Some(*d));
                if let Some(new_day) = new_day {
                    day = Some(new_day);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::hover());
                    if ui.is_rect_visible(rect) {
                        ui.painter().text(rect.center() - Vec2::new(0.0, 6.0), Align2::CENTER_CENTER, day_text(new_day, today, look.lang), FontId::proportional(13.0), hues().faint);
                    }
                }
                // The figure stands next to its first words after something else was said.
                let agents = |w: &What| matches!(w, What::Agents(_) | What::Did(_));
                let first = agents(&p.what) && (new_day.is_some() || !before.is_some_and(agents));
                before = Some(&p.what);
                let at = ui.cursor().min;
                let known = chat.heights.1.get(&p.id).copied();
                let is_last = talk.pieces.last().is_some_and(|l| l.id == p.id);
                if let Some(high) = known.filter(|h| !is_last && !ui.is_rect_visible(Rect::from_min_size(at, Vec2::new(look.width, *h)))) {
                    ui.add_space(high);
                } else {
                    let marks = chat.marks.as_ref().filter(|(id, _)| *id == p.id).map(|(_, w)| w);
                    if marks.is_some() {
                        search::mark(ui, marks);
                    }
                    let toggled = ui.push_id(p.id, |ui| ui.vertical(|ui| piece(ui, &look, p, first, chat.full.contains(&p.id))).inner).inner;
                    if marks.is_some() {
                        search::mark(ui, None);
                    }
                    chat.heights.1.insert(p.id, ui.cursor().top() - at.y);
                    if toggled {
                        if !chat.full.remove(&p.id) {
                            chat.full.insert(p.id);
                        }
                        chat.heights.1.remove(&p.id);
                        ui.ctx().request_repaint();
                    }
                }
                if let Some((_, down)) = goal.filter(|(id, _)| *id == p.id) {
                    goal_at = Some(at.y - top + (ui.cursor().top() - at.y) * down);
                }
                // The last words of a turn are the answer. While the agent works or waits, more can follow.
                let ends = talk.pieces.get(i + 1).map_or(!matches!(s.status, Status::Working | Status::YourTurn), |next| !agents(&next.what));
                if let (What::Agents(text), true) = (&p.what, ends) {
                    ui.push_id(("under", p.id), |ui| under_answer(ui, &look, text, &clock(p.when)));
                }
            }
            self.now(ui, &look, s, &talk);
            ui.add_space(8.0);
            ui.cursor().top() - top
        }));
        chat.high = out.inner;
        if longer {
            chat.start = talk.start;
            chat.jump = Some((chat.offset + chat.high - was).max(0.0));
            ui.ctx().request_discard("the talk got longer at its start");
        } else {
            chat.offset = out.state.unclamped_offset().y;
            if (was - chat.high).abs() > 0.5 && was.min(chat.high) < room {
                ui.ctx().request_discard("the talk stands at the bottom");
            }
            chat.end = (out.content_size.y - out.inner_rect.height()).max(0.0);
            if chat.offset >= chat.end - 24.0 {
                chat.seen = talk.pieces.last().map_or(0, |p| p.id);
            } else if to_end(ui, out.inner_rect, s.status == Status::YourTurn, is_news(&talk.pieces, chat.seen), look.lang) {
                chat.jump = Some(chat.end);
                ui.ctx().request_repaint();
            }
        }
        if let (Some((id, _)), Some(y)) = (goal, goal_at) {
            // Some of what was before stays on the screen as well.
            chat.jump = Some((y + (room - chat.high).max(0.0) - room * 0.3).max(0.0));
            chat.marks = chat.goal.take().map(|g| (id, g.wanted));
            chat.heights.1.remove(&id);
            chat.seen = talk.pieces.last().map_or(0, |p| p.id);
            ui.ctx().request_discard("going to the place that was found");
            ui.ctx().request_repaint();
        }
        drop(talk);
        if more {
            open.want_more();
        }
    }

    /// Below what was said: what is on its way, what the agent does now, and what it asks.
    fn now(&mut self, ui: &mut Ui, look: &Look, s: &Session, talk: &Talk) {
        let (said, plan) = (&talk.pieces, &talk.plan);
        let working = s.status == Status::Working;
        let doing = |app: &DeckApp, ui: &mut Ui| {
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 24.0), Sense::hover());
                // It already sits next to what it is writing.
                if talk.live.is_none() {
                    crew::figure(look.figure).paint(ui.painter(), rect, Pose::Sit, hues().bg);
                }
                // The step it is at stands above the field.
                let words = if talk.live.is_some() { app.t("쓰는 중", "Writing").into() } else { app.state_text(s) };
                let words = if plan.is_shown() && plan.at_work() == Some(&words) { crate::turn::thinking(app.ko()) } else { words };
                ui.add(Label::new(RichText::new(words).size(14.0).color(hues().accent)).truncate());
            });
        };
        if let Some(words) = &talk.live {
            // As the piece that this is about to become.
            let first = !matches!(said.last().map(|p| &p.what), Some(What::Agents(_) | What::Did(_)));
            ui.add_space(if first { 18.0 } else { 8.0 });
            let new = Piece { id: u64::MAX, when: None, what: What::Agents(words.clone()) };
            ui.push_id("live", |ui| piece(ui, look, &new, first, false));
        }
        if !working && s.stopped && said.last().is_some_and(|p| !matches!(p.what, What::Note(Note::Stopped))) {
            ui.add_space(10.0);
            piece(ui, look, &Piece { id: u64::MAX - 1, when: None, what: What::Note(Note::Stopped) }, false, false);
        }
        if working {
            doing(self, ui);
        }
        if s.status == Status::YourTurn {
            ui.add_space(16.0);
            Frame::NONE.fill(hues().bg).stroke(Stroke::new(1.0, hues().fire)).corner_radius(10.0).inner_margin(Margin { left: 14, right: 14, top: 12, bottom: 0 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(RichText::new(self.t("내 차례", "Your turn")).font(bold(13.0)).color(hues().fire_text));
                ui.add(Label::new(RichText::new(self.state_text(s)).font(bold(15.0)).color(hues().text)).wrap());
                ui.add_space(2.0);
                if let Some(ask) = &s.ask {
                    self.request(ui, ask, 0);
                    return;
                }
                if !s.ask_detail.is_empty() {
                    ui.add(Label::new(RichText::new(&s.ask_detail).font(FontId::monospace(13.0)).color(hues().dim)).wrap());
                }
                let text = match s.host.as_ref().map(|h| h.is_terminal) {
                    Some(true) => self.t("답은 터미널에서 해 주세요", "Please answer in the terminal"),
                    _ => self.t("답은 세션이 열려 있는 곳에서 해 주세요", "Please answer where the session is open"),
                };
                ui.label(RichText::new(text).size(13.0).color(hues().faint));
                ui.add_space(6.0);
                self.place_button(ui, s);
                ui.add_space(12.0);
            });
        }
        // The transcript has them a moment before the session says so.
        let is_said = |m: &send::Message| said.iter().rev().any(|p| matches!(&p.what, What::Mine(words, _) if m.is(p.at(), words)));
        if let Some(message) = self.outbox.sent.get(&s.key).filter(|m| !is_said(m)) {
            let step = message.step;
            let text = match step {
                Step::Taken if message.now => self.t("받았어요. 지금 하는 일에 곧 전해져요", "It has this. The agent hears it in a moment"),
                Step::Sent => self.t("보내는 중", "Sending"),
                Step::Begun => self.t("시작했어요", "It has begun"),
                Step::Taken if s.status == Status::YourTurn => self.t("받았어요. 질문에 답하면 그다음에 시작해요", "It has this and begins once you have answered the question"),
                Step::Taken if working => self.t("받았어요. 지금 일이 끝나면 시작해요", "It has this and begins when the current work is done"),
                Step::Taken => self.t("받았어요. 곧 시작해요", "It has this and is about to begin"),
            };
            let words = message.text.clone();
            // By then it is part of the talk.
            if step != Step::Begun {
                ui.add_space(18.0);
                mine(ui, start_of(&words).as_deref().unwrap_or(&words), Some((text, hues().accent)), hues().card_hi, "");
            }
            if self.outbox.can_come_back(&s.key) {
                ui.add_space(4.0);
                let back = ui.with_layout(Layout::right_to_left(Align::Min), |ui| quiet_button(ui, self.t("되돌리기", "Take it back"))).inner;
                if back {
                    self.outbox.take_back(&s.key, None);
                }
            }
        }
    }

    /// What the person does so that a session takes words that was open before the switch was turned on.
    pub fn how_to_connect(&self, s: &Session) -> String {
        let command = send::CONNECT;
        let (ko, en) = match s.started_from.as_str() {
            "claude-desktop" => ("Claude 앱을 열고 이 세션에", "in this session in the Claude app"),
            "claude-vscode" => ("VS Code에서 이 세션에", "in this session in VS Code"),
            "cli" => ("이 세션이 열린 터미널에", "in the terminal of this session"),
            _ => ("이 세션이 열려 있는 곳에", "where this session is open"),
        };
        if self.ko() {
            format!("보내기를 켜기 전에 열린 세션이에요. {ko} {command}를 한 번 입력하면 여기에 글 적는 칸이 생겨요. Claude Code 2.1.287부터 돼요")
        } else {
            format!("It was open before you switched on sending. Enter {command} once {en}, and the field appears here. Needs Claude Code 2.1.287 or newer")
        }
    }

    /// The field for the next words, or why there is none.
    fn composer(&mut self, ui: &mut Ui, chat: &mut Chat, s: &Session) {
        let key = chat.key.clone();
        let draft = self.outbox.drafts.get(&key).is_some_and(|d| !d.is_empty());
        // Without a field, what is next has a box of its own.
        let plan = plan_of(chat, s);
        let mut note = |app: &mut DeckApp, ui: &mut Ui, text: &str, below: &str, label: Option<&str>| {
            let mut clicked = false;
            if plan.is_some() || app.lines.get(&key).is_some() {
                app.dock_frame(&key).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    app.dock(ui, &key, plan.as_ref(), &mut chat.empties, &mut chat.ready_to_type);
                });
                ui.add_space(8.0);
            }
            Frame::NONE.fill(hues().card).corner_radius(10.0).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(label) = label {
                        clicked = button(ui, label, true, true).clicked();
                        ui.add_space(8.0);
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.add(Label::new(RichText::new(text).size(14.0).color(hues().text)).wrap());
                        if !below.is_empty() {
                            ui.add(Label::new(RichText::new(below).size(13.0).color(hues().dim)).wrap());
                        }
                    });
                });
            });
            clicked
        };
        if s.agent == Agent::Codex {
            if crate::wsl::is_inside(&key) {
                note(self, ui, self.t("이 세션은 여기서 읽을 수만 있어요", "This session can only be read here"), self.t("이어서 할 말은 열려 있는 곳에 적어 주세요", "Please write to it where it is open"), None);
            } else if self.outbox.is_here(&key) || draft {
                self.words_for(ui, chat, s);
            } else {
                note(self, ui, self.t("지금 Codex에 열려 있지 않은 대화예요", "Codex does not have this chat open now"), self.t("Codex에서 이 대화를 열면 여기서도 말할 수 있어요", "Open it in Codex, and you can talk with it from here as well"), None);
            }
            return;
        }
        if s.project_path == services::CLAUDE_APP || crate::wsl::is_inside(&key) {
            note(self, ui, self.t("이 세션은 여기서 읽을 수만 있어요", "This session can only be read here"), self.t("이어서 할 말은 열려 있는 곳에 적어 주세요", "Please write to it where it is open"), None);
            return;
        }
        if !s.open && !draft {
            let id = send::id_of(&key).unwrap_or_default().to_string();
            let is_there = std::path::Path::new(&s.project_path).is_dir() && !id.is_empty();
            let label = self.t("이어서 하기", "Go on");
            // It takes a moment until it is there.
            let place = crate::side::place_of(s).to_string();
            if chat.again.as_ref().and_then(|a| a.desk).is_some_and(|desk| self.side.has_agent(&place, desk)) {
                let below = self.t("옆 터미널에서 물어보는 게 있으면 거기에 답해 주세요", "If the terminal beside this asks something, please answer it there");
                note(self, ui, self.t("Claude Code를 켜는 중이에요", "Starting Claude Code"), below, None);
                return;
            }
            if let Some(Again { trouble, .. }) = chat.again.as_ref().filter(|a| a.desk.is_none() && a.at.elapsed() < STARTS_WITHIN) {
                let text = if trouble.is_some() { self.t("터미널을 열지 못했어요", "Could not open a terminal") } else { self.t("터미널을 열었어요", "Opened a terminal") };
                let below = trouble.as_deref().unwrap_or(self.t("Claude Code가 켜지면 여기서 이어서 말할 수 있어요", "Once Claude Code is ready, you can go on from here"));
                note(self, ui, text, below, None);
                return;
            }
            let below = match self.settings.chats_beside {
                true => self.t("다시 켜면 여기서 이어서 말할 수 있어요", "Start it again to go on with it here"),
                false => self.t("새 터미널에서 다시 열면 이어서 말할 수 있어요", "Open it again in a new terminal to go on with it"),
            };
            if note(self, ui, self.t("닫힌 세션이에요", "This session is closed"), below, is_there.then_some(label)) {
                let command = format!("claude --resume {id}");
                let (desk, trouble) = match self.runs_beside(&place) {
                    true => (Some(self.side.run(&place, &command)), None),
                    false => (None, services::run_in_terminal(&place, &command).err().map(|e| e.to_string())),
                };
                chat.again = Some(Again { at: Instant::now(), desk, trouble });
                self.left.stopped.retain(|one| one.key != key);
            }
            return;
        }
        if !self.settings.send_tasks {
            let below = match &self.send_error {
                Some(e) => format!("{} {e}", self.t("Claude Code에 넣지 못했어요:", "Could not add this to Claude Code:")),
                None => self.t("~/.claude/skills/dotcrew에 작은 mod를 넣어요. 설정에서 끄면 빼요", "Adds a small mod in ~/.claude/skills/dotcrew. Switch it off in the settings to remove it").into(),
            };
            if note(self, ui, self.t("여기서 말을 보내려면 보내기를 켜 주세요", "Switch on sending to talk from here"), &below, Some(self.t("켜기", "Switch on"))) {
                self.set_send_tasks(true);
            }
            return;
        }
        if !self.outbox.is_here(&key) && !draft {
            let copied = chat.copied.is_some_and(|at| at.elapsed() < COPIED_FOR);
            let label = if copied { self.t("복사했어요", "Copied") } else { self.t("명령 복사", "Copy command") };
            if note(self, ui, self.t("이 세션은 아직 말을 받을 수 없어요", "This session cannot take words yet"), &self.how_to_connect(s), Some(label)) {
                services::copy_text(send::CONNECT);
                chat.copied = Some(Instant::now());
            }
            return;
        }
        self.words_for(ui, chat, s);
    }

    /// The field itself, with the words that are sent often above it.
    fn words_for(&mut self, ui: &mut Ui, chat: &mut Chat, s: &Session) {
        let key = chat.key.clone();
        let sent = self.sayings(ui, &key, s.status, &mut chat.trims);
        let plan = plan_of(chat, s);
        let empties = &mut chat.empties;
        if self.field(ui, &key, Some(s.status), &mut chat.ready_to_type, |app, ui, ready| app.dock(ui, &key, plan.as_ref(), empties, ready)) || sent {
            // The person wants to see where the words have gone.
            chat.jump = Some(chat.end);
            self.look_at(std::slice::from_ref(s));
        }
    }

    /// The box with the field, and with what stands above it.
    fn dock_frame(&self, key: &str) -> Frame {
        let edge = if self.lines.get(key).is_some_and(is_loud) { hues().fire } else { hues().control_border };
        Frame::NONE.fill(hues().card).stroke(Stroke::new(1.0, edge)).corner_radius(10.0).inner_margin(Margin::symmetric(DOCK as i8, 5))
    }

    /// What the agent is at and what comes after that, a line for each. Says whether there was something to show.
    fn dock(&mut self, ui: &mut Ui, key: &str, plan: Option<&Plan>, empties: &mut bool, ready_to_type: &mut bool) -> bool {
        let has_line = self.lines.get(key).is_some();
        if let Some(plan) = plan {
            self.plan_line(ui, key, plan);
            if has_line {
                divider(ui);
            }
        }
        if has_line {
            self.next_up(ui, key, empties, ready_to_type);
        } else {
            *empties = false;
        }
        has_line || plan.is_some()
    }

    /// Whether this part above the field is unfolded. A click on the button changes it for all chats.
    fn dock_button(&mut self, ui: &mut Ui, id: &str, more: &str) -> bool {
        let is_open = self.settings.dock_open.iter().any(|p| p == id);
        if quiet_button(ui, if is_open { self.t("접기", "Fold") } else { more }) {
            match is_open {
                true => self.settings.dock_open.retain(|p| p != id),
                false => self.settings.dock_open.push(id.into()),
            }
            self.save_settings();
        }
        is_open
    }

    fn plan_line(&mut self, ui: &mut Ui, key: &str, plan: &Plan) {
        let Some((at, text)) = step_now(plan) else { return };
        let of = plan.steps.len();
        let mut is_open = false;
        Frame::NONE.inner_margin(Margin { left: 8, right: 2, top: 0, bottom: 0 }).show(ui, |ui| {
            ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                is_open = self.dock_button(ui, "steps", self.t("모두 보기", "Show all"));
                let count = if self.ko() { format!("{of}개 중 {at}번째") } else { format!("{at} of {of}") };
                ui.label(RichText::new(count).size(13.0).color(hues().faint));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if of <= MARKS && ui.available_width() > 240.0 {
                        let (place, _) = ui.allocate_exact_size(Vec2::new(of as f32 * 14.0 - 4.0, 20.0), Sense::hover());
                        for (i, step) in plan.steps.iter().enumerate() {
                            step_mark(ui, Pos2::new(place.left() + 5.0 + i as f32 * 14.0, place.center().y), step.state);
                        }
                    }
                    ui.add(Label::new(RichText::new(text).font(bold(14.0)).color(hues().text)).truncate());
                });
            }));
            if is_open {
                ui.add_space(6.0);
                // In a low window some of the talk has to stay in sight.
                let high = ui.ctx().content_rect().height();
                let most = (high * if high < 620.0 { 0.2 } else { 0.3 }).max(88.0);
                egui::ScrollArea::vertical().id_salt(("steps", key)).max_height(most).auto_shrink([false, true]).show(ui, |ui| steps(ui, plan));
                ui.add_space(3.0);
            }
        });
    }

    /// What the session is to do next, and why it has halted.
    fn next_up(&mut self, ui: &mut Ui, key: &str, empties: &mut bool, ready_to_type: &mut bool) {
        enum Click {
            Swap(usize, usize),
            Edit(usize),
            Remove(usize),
            Pause,
            Empty,
            GoOn,
            ByItself(bool),
        }
        let Some(line) = self.lines.get(key).cloned() else { return };
        let (ko, n, mut click) = (self.ko(), line.items.len(), None);
        let mut is_open = false;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let left = match n {
                n if ko => format!("다음 할 일 {n}개"),
                1 => "1 task is next".into(),
                n => format!("{n} tasks are next"),
            };
            Frame::NONE.inner_margin(Margin { left: 8, right: 2, top: 0, bottom: 0 }).show(ui, |ui| {
                if line.halt.is_some() {
                    let is_loud = is_loud(&line);
                    ui.add_space(3.0);
                    if is_loud {
                        ui.label(RichText::new(self.t("줄을 멈췄어요", "The next tasks have halted")).font(bold(13.0)).color(hues().fire_text));
                    }
                    ui.add(Label::new(RichText::new(self.halt_text(&line)).size(if is_loud { 14.0 } else { 13.0 }).color(if is_loud { hues().text } else { hues().dim })).wrap());
                    ui.add_space(4.0);
                }
                let row = Vec2::new(ui.available_width(), if line.halt.is_some() { 32.0 } else { 26.0 });
                ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                    is_open = self.dock_button(ui, "queue", self.t("펼치기", "Unfold"));
                    if line.halt.is_some() {
                        // Nobody has to click while it only waits for a limit.
                        let label = if line.waits() { self.t("지금 보내기", "Go on now") } else { self.t("이어서 보내기", "Go on") };
                        if button(ui, label, !line.waits(), self.outbox.is_here(key)).clicked() {
                            click = Some(Click::GoOn);
                        }
                        if is_open && quiet_button(ui, if *empties { self.t("모두 지워요", "Remove them all") } else { self.t("비우기", "Empty") }) {
                            click = Some(Click::Empty);
                        }
                    } else if is_open && quiet_button(ui, self.t("잠깐 멈추기", "Pause")) {
                        click = Some(Click::Pause);
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        ui.add(Label::new(RichText::new(&left).size(13.0).color(hues().faint)).truncate());
                        if let Some(first) = line.items.first().filter(|_| !is_open && ui.available_width() > 60.0) {
                            let first = first.split_whitespace().collect::<Vec<_>>().join(" ");
                            ui.add(Label::new(RichText::new(first).size(14.0).color(hues().dim)).truncate());
                        }
                    });
                });
            });
            if !is_open {
                return;
            }
            let most = (ui.ctx().content_rect().height() * 0.22).max(88.0);
            egui::ScrollArea::vertical().id_salt(("next up", key)).max_height(most).auto_shrink([false, true]).show(ui, |ui| {
                for (i, text) in line.items.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
                    let is_over = ui.rect_contains_pointer(rect);
                    if is_over {
                        ui.painter().rect_filled(rect, 8.0, hues().card_hi);
                    }
                    let mut row = ui.new_child(egui::UiBuilder::new().id_salt(("task", i)).max_rect(rect.shrink2(Vec2::new(8.0, 0.0))).layout(Layout::right_to_left(Align::Center)));
                    row.spacing_mut().item_spacing.x = 6.0;
                    if is_over {
                        let mut put = |ui: &mut Ui, text: &str, what: Click| {
                            if quiet_button(ui, text) {
                                click = Some(what);
                            }
                        };
                        put(&mut row, self.t("빼기", "Remove"), Click::Remove(i));
                        put(&mut row, self.t("고치기", "Edit"), Click::Edit(i));
                        if i + 1 < n {
                            put(&mut row, self.t("아래로", "Down"), Click::Swap(i, i + 1));
                        }
                        if i > 0 {
                            put(&mut row, self.t("위로", "Up"), Click::Swap(i, i - 1));
                        }
                    }
                    row.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let is_next = i == 0 && line.halt.is_none();
                        let (place, _) = ui.allocate_exact_size(Vec2::new(if n > 9 { 16.0 } else { 9.0 }, 20.0), Sense::hover());
                        ui.painter().text(place.left_center(), Align2::LEFT_CENTER, i + 1, FontId::proportional(13.0), if is_next { hues().accent } else { hues().faint });
                        let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
                        ui.add(Label::new(RichText::new(one_line).size(14.0).color(hues().text)).selectable(false).truncate());
                    });
                    resp.on_hover_text(start_of(text).as_deref().unwrap_or(text));
                }
            });
            // Without the limits of Claude nothing would ever halt for one.
            if self.settings.claude_limits {
                Frame::NONE.inner_margin(Margin { left: 8, right: 6, top: 4, bottom: 2 }).show(ui, |ui| {
                    let mut on = line.goes_on;
                    let label = RichText::new(self.t("한도가 풀리면 저절로 이어서 보내기", "Go on by itself once a limit is free")).size(13.0).color(if on { hues().text } else { hues().dim });
                    let tip = self.t(
                        "한도를 90% 넘게 쓰면 줄이 멈춰요. 켜 두면 한도가 다시 풀렸을 때 이어서 보내요. 에러가 났거나 직접 멈춘 줄은 그대로 있어요. DotCrew와 세션이 열려 있어야 해요",
                        "The queue halts once 90% of a limit is used. With this it goes on when the limit starts anew. After an error, or if you have stopped it, it still waits for you. DotCrew and the session have to stay open",
                    );
                    if crate::ui::check(ui, &mut on, label).on_hover_text(tip).changed() {
                        click = Some(Click::ByItself(on));
                    }
                });
            }
        });
        match click {
            Some(Click::Swap(a, b)) => self.lines.swap(key, a, b),
            Some(Click::Remove(i)) => drop(self.lines.take(key, i)),
            Some(Click::Edit(i)) => {
                if let Some(text) = self.lines.take(key, i) {
                    let draft = self.outbox.drafts.entry(key.into()).or_default();
                    // What the person has begun to write stays there as well.
                    *draft = if draft.trim().is_empty() { text } else { format!("{text}\n\n{draft}") };
                    *ready_to_type = true;
                }
            }
            Some(Click::Pause) => self.lines.halt(key, Halt::Paused),
            Some(Click::Empty) if *empties => self.lines.clear(key),
            Some(Click::GoOn) => self.lines.go_on(key),
            Some(Click::ByItself(on)) => self.lines.set_goes_on(key, on),
            _ => {}
        }
        if let Some(click) = click {
            *empties = matches!(click, Click::Empty) && !*empties;
            ui.ctx().request_repaint();
        }
    }

    /// Words that the person sends often. A click sends them, or adds them to what is in the field.
    fn sayings(&mut self, ui: &mut Ui, key: &str, status: Status, trims: &mut bool) -> bool {
        if self.store.sayings.is_empty() {
            *trims = false;
            return false;
        }
        let ready = self.outbox.is_here(key);
        let in_line = self.stands_in_line(key, Some(status));
        let is_new = self.outbox.drafts.get(key).is_none_or(|d| d.trim().is_empty());
        let (mut used, mut gone) = (None, None);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            for (i, text) in self.store.sayings.iter().enumerate() {
                let tip = match (*trims, is_new) {
                    (true, _) => self.t("누르면 지워요", "A click takes this away"),
                    (_, true) if in_line => self.t("누르면 다음 할 일에 넣어요", "A click puts this among the next tasks"),
                    (_, true) => self.t("누르면 바로 보내요", "A click sends this at once"),
                    _ => self.t("누르면 적던 말 뒤에 붙여요", "A click adds this to what you write"),
                };
                if saying(ui, text, *trims, *trims || ready).on_hover_text(format!("{text}\n\n{tip}")).clicked() {
                    *(if *trims { &mut gone } else { &mut used }) = Some(i);
                }
            }
            // With a sign, or it would look like one more thing to say.
            if if *trims { quiet_button(ui, self.t("다 했어요", "Done")) } else { sign_button(ui, Icon::Less, self.t("지우기", "Remove")) } {
                *trims = !*trims;
            }
        });
        ui.add_space(7.0);
        if let Some(i) = gone {
            self.store.sayings.remove(i);
            self.store.save();
        }
        let Some(text) = used.map(|i| self.store.sayings[i].clone()) else { return false };
        let draft = self.outbox.drafts.entry(key.into()).or_default();
        if !is_new {
            *draft = format!("{} {text}", draft.trim_end());
            return false;
        }
        *draft = text;
        self.outbox.returned.remove(key);
        ui.ctx().request_repaint();
        self.say(key, Some(status))
    }

    /// Where the person writes. Enter sends, Shift+Enter begins a new line. Says whether something was sent. `above` draws
    /// what else stands in its box, if there is something.
    fn field(&mut self, ui: &mut Ui, key: &str, status: Option<Status>, ready_to_type: &mut bool, above: impl FnOnce(&mut DeckApp, &mut Ui, &mut bool) -> bool) -> bool {
        let here = self.outbox.is_here(key);
        let mut draft = self.outbox.drafts.get(key).cloned().unwrap_or_default();
        let id = ui.scope_id().with(("words", key));
        self.hears(ui.ctx(), key, id, &mut draft);
        self.takes_files(ui, key, here && !crate::wsl::is_inside(key));
        let picked = self.commands_above(ui, key, id, &mut draft);
        if picked {
            self.outbox.drafts.insert(key.into(), draft.clone());
            *ready_to_type = true;
        }
        // Not while it works: by then the person has other things to say.
        let can_guess = self.settings.guesses && here && draft.is_empty() && !self.outbox.waits(key) && self.lines.get(key).is_none() && self.outbox.files.get(key).is_none_or(Vec::is_empty);
        let guess = self.outbox.guess(key).filter(|_| can_guess && status.is_none_or(|s| s != Status::Working)).map(String::from);
        if let Some(text) = guess.as_ref().filter(|_| ui.memory(|m| m.focused().is_none_or(|f| f == id)) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))) {
            draft.clone_from(text);
            self.outbox.drafts.insert(key.into(), draft.clone());
            *ready_to_type = true;
        }
        // Taken out before the field sees it. What an input method hands over with the same key still gets there first.
        let (mut wanted, mut at_once) = (false, false);
        if ui.memory(|m| m.has_focus(id)) {
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    let sends = matches!(e, egui::Event::Key { key: egui::Key::Enter, pressed: true, modifiers, .. } if !modifiers.shift && !modifiers.alt);
                    at_once |= matches!(e, egui::Event::Key { modifiers, .. } if sends && modifiers.command);
                    wanted |= sends;
                    !sends
                })
            });
        }
        let ko = self.ko();
        self.outbox.takes_paste(ui, key, id, &draft, ko, here && !crate::wsl::is_inside(key));
        if let Some(why) = self.outbox.returned.get(key) {
            ui.add(Label::new(RichText::new(self.why_text(why)).size(13.0).color(hues().warn)).wrap());
            ui.add_space(4.0);
        }
        let mut changed = false;
        let mut clicked = false;
        let (mut speaks, mut clips, mut halts) = (false, false, false);
        let works = status == Some(Status::Working);
        let (can_stop, stops) = (works && self.outbox.can(key, "stop"), works && self.is_stopping(key));
        let has_files = self.outbox.files.get(key).is_some_and(|f| !f.is_empty());
        let is_empty = draft.trim().is_empty() && !has_files;
        // Files alone are words enough.
        let trouble = self.outbox.trouble(key, &draft).filter(|t| *t != send::Trouble::Empty || !has_files);
        let in_line = self.stands_in_line(key, status);
        // A new session is not known well enough for a line of its own.
        let waits = !in_line && self.outbox.waits(key) || self.lines.is_full(key);
        self.dock_frame(key).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let was = self.outbox.drafts.get(key).cloned();
            if above(self, ui, ready_to_type) {
                divider(ui);
                // A task that is changed comes back into the field.
                if let Some(text) = self.outbox.drafts.get(key).filter(|d| Some(*d) != was.as_ref()) {
                    draft.clone_from(text);
                }
            }
            let most = (ui.ctx().content_rect().height() * 0.3).max(80.0);
            let whole = ui.available_width();
            self.files_above(ui, key);
            let field = ui.allocate_ui(Vec2::new(whole - 86.0 - 38.0 * 2.0, 32.0), |ui| {
                ui.set_min_height(32.0);
                egui::ScrollArea::vertical().id_salt(("words", key)).max_height(most).auto_shrink([false, true]).show(ui, |ui| {
                    let hint = if let Some(guess) = &guess { guess.as_str() } else if in_line { self.t("다음에 할 일을 적어 주세요", "Write what to do after that") } else { self.t("이어서 할 말을 적어 주세요", "Write what to do next") };
                    let new_line = egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Enter);
                    let field = egui::TextEdit::multiline(&mut draft).id(id).hint_text(RichText::new(hint).size(reading::SIZE)).desired_rows(1).return_key(new_line).lock_focus(guess.is_some());
                    let field = ui.add(field.desired_width(f32::INFINITY).frame(Frame::NONE.inner_margin(Margin::symmetric(8, 7))).font(FontId::proportional(reading::SIZE)));
                    changed = field.changed();
                    if std::mem::take(ready_to_type) && self.shot_path.is_none() {
                        field.request_focus();
                        // Whoever goes on with a text writes at its end.
                        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                        let end = egui::text::CCursor::new(draft.chars().count());
                        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
                        state.store(ui.ctx(), id);
                    }
                });
            });
            // Next to the last line, however many there are.
            let ready = trouble.is_none() && here && !waits;
            let row = field.response.rect;
            let at = Rect::from_min_size(Pos2::new(row.left() + whole - 78.0, row.bottom() - 32.0), Vec2::new(78.0, 32.0));
            let place = egui::UiBuilder::new().id_salt("send").max_rect(at).layout(Layout::centered_and_justified(egui::Direction::LeftToRight));
            let ear = Rect::from_min_size(Pos2::new(at.left() - 38.0, at.top()), Vec2::splat(32.0));
            speaks = self.voice_button(&mut ui.new_child(egui::UiBuilder::new().id_salt("voice").max_rect(ear)), key);
            let clip = &mut ui.new_child(egui::UiBuilder::new().id_salt("clip").max_rect(ear.translate(Vec2::new(-38.0, 0.0))));
            clips = icon_button(clip, Icon::Clip, 20.0, hues().dim, false, self.t("파일 붙이기. 끌어다 놓거나 복사한 그림을 붙여넣어도 돼요", "Add files. You can also drop them here, or paste a picture")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
            let place = &mut ui.new_child(place);
            if can_stop && is_empty {
                let label = if stops { self.t("멈추는 중", "Stopping") } else { self.t("멈추기", "Stop") };
                halts = button(place, label, false, !stops).on_hover_text(self.t("지금 하는 일을 멈춰요. Esc를 두 번 눌러도 돼요", "Ends what it does now. Pressing Esc twice does it too")).clicked();
            } else {
                clicked = button(place, if in_line { self.t("줄에 넣기", "Queue") } else { self.t("보내기", "Send") }, true, ready).clicked();
            }
        });
        if halts {
            self.stop_turn(key);
            *ready_to_type = true;
        }
        if clips && self.picking.is_none() {
            let folder = self.folder_of(key);
            self.picking = Some((key.into(), Pick::files(self.t("파일 붙이기", "Add files"), &folder, ui.ctx())));
        }
        if speaks {
            self.speak(ui.ctx(), key, id, &draft);
        }
        if changed {
            // Whoever writes by hand has the word again.
            self.voice = None;
            self.voice_trouble = None;
            self.outbox.returned.remove(key);
            if draft.is_empty() {
                self.outbox.drafts.remove(key);
            } else {
                self.outbox.drafts.insert(key.into(), draft.clone());
            }
        }
        let trouble = self.outbox.trouble(key, &draft).filter(|t| *t != send::Trouble::Empty || !has_files);
        let can_now = works && self.outbox.can(key, "now") && here && !self.outbox.waits(key) && trouble.is_none() && !draft.trim().starts_with('/');
        let is_old = here && !send::is_codex(key) && !self.outbox.can(key, "stop") && send::id_of(key).is_some() && status.is_some();
        let armed = works && self.escape.is_some_and(|at| at.elapsed() < ESCAPE_WITHIN);
        if armed {
            ui.ctx().request_repaint_after(ESCAPE_WITHIN);
        }
        let voice = self.voice.as_ref().filter(|v| v.key == key).map(|v| v.stage);
        let deaf = self.voice_trouble.as_ref().filter(|(k, _)| k == key).map(|(_, t)| *t);
        let (text, color) = match trouble {
            _ if voice.is_some() => (self.voice_text(voice.unwrap_or(Stage::Ending)), hues().text),
            _ if deaf.is_some() => (self.deaf_text(deaf.unwrap_or(Trouble::Other)), hues().warn),
            _ if !here => (self.t("세션을 다시 열면 보낼 수 있어요", "Open the session again to send this"), hues().warn),
            _ if armed => (self.t("Esc를 한 번 더 누르면 하던 일을 멈춰요", "Press Esc once more to end what it does"), hues().accent),
            _ if stops => (self.t("하던 일을 멈추고 있어요", "It is about to stop"), hues().dim),
            Some(send::Trouble::Command) if self.outbox.commands(key).is_empty() => (self.t("/로 시작하는 명령은 세션이 열린 곳에서만 할 수 있어요", "Commands that start with / only work where the session is open"), hues().warn),
            Some(send::Trouble::Command) if picked || !that_fit(self.outbox.commands(key), &draft).is_empty() => (self.t("↑↓로 고르고 Enter로 넣어요", "Choose with ↑↓ and take it with Enter"), hues().faint),
            Some(send::Trouble::Command) => (self.t("이 명령은 세션이 열린 곳에서만 할 수 있어요", "This command only works where the session is open"), hues().warn),
            _ if self.lines.is_full(key) => (self.t("다음 할 일은 50개까지 넣을 수 있어요", "There is room for 50 tasks"), hues().warn),
            _ if waits => (self.t("앞에 보낸 말이 시작되면 또 보낼 수 있어요", "You can send this once your last words have begun"), hues().faint),
            _ if self.lines.waits(key) => (self.t("한도가 풀리면 차례대로 시작해요", "They begin one after the other, once the limit is free"), hues().faint),
            _ if in_line && !self.lines.runs(key) && self.lines.get(key).is_some() => (self.t("멈춰 있어요. 이어서 보내기를 누르면 차례대로 시작해요", "They have halted. Click Go on to let them begin"), hues().faint),
            _ if status == Some(Status::YourTurn) => (self.t("질문에 답하고 그 일이 끝나면 차례대로 시작해요", "It begins after your answer, once that work is done"), hues().faint),
            _ if is_old => (self.t("세션에서 /reload-plugins를 한 번 하면 여기서 멈추기와 바로 전하기도 할 수 있어요", "Run /reload-plugins once in the session to stop it or tell it something at once from here"), hues().faint),
            _ if in_line && !is_empty && can_now && cfg!(windows) => (self.t("Enter는 이 일이 끝난 다음에, Ctrl+Enter는 지금 바로 전해요", "Enter is for after this work, Ctrl+Enter tells it now"), hues().faint),
            _ if in_line && !is_empty && can_now => (self.t("Enter는 이 일이 끝난 다음에, ⌘Enter는 지금 바로 전해요", "Enter is for after this work, ⌘Enter tells it now"), hues().faint),
            _ if guess.is_some() && draft.is_empty() => (self.t("Tab을 누르면 제안한 말이 들어가요. 보내기 전에 고칠 수 있어요", "Tab takes these words. You can still change them"), hues().faint),
            _ if in_line => (self.t("지금 일이 잘 끝나면 차례대로 시작해요", "They begin one after the other, once the current work has ended well"), hues().faint),
            _ => (self.t("Enter로 보내고, Shift+Enter로 줄을 바꿔요", "Enter sends, Shift+Enter begins a new line"), hues().faint),
        };
        // How it works matters to those who write. Its place stays, or the field would move.
        let is_said = color != hues().faint || !draft.trim().is_empty() || has_files || guess.is_some() || is_old && works;
        let text = if is_said { text } else { "" };
        ui.add_space(4.0);
        let can_keep = trouble.is_none() && can_be_kept(&draft, &self.store.sayings) && !self.outbox.pastes.is_in(key, &draft);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if can_now && !is_empty {
                    at_once |= quiet_button(ui, self.t("지금 바로 전하기", "Tell it now"));
                } else if can_keep && quiet_button(ui, self.t("자주 쓰는 말로 저장", "Keep for later")) {
                    self.store.sayings.push(draft.trim().into());
                    self.store.save();
                }
                if let Some(page) = deaf.filter(|_| voice.is_none()).and_then(crate::os::hear::settings_page) {
                    if quiet_button(ui, self.t("설정 열기", "Open the settings")) {
                        services::open_page(page);
                        self.voice_trouble = None;
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(RichText::new(text).size(13.0).color(color)).truncate()));
            });
        });
        if at_once && can_now {
            self.say_now(key);
            *ready_to_type = true;
            ui.ctx().request_repaint();
            return true;
        }
        if (wanted || clicked) && trouble.is_none() && here && !waits && !is_empty {
            *ready_to_type = true;
            ui.ctx().request_repaint();
            self.outbox.drop_guess(key);
            return self.say(key, status);
        }
        false
    }

    /// Files that were chosen or dropped, and pictures that were pasted, go with the draft of this session.
    fn takes_files(&mut self, ui: &mut Ui, key: &str, can: bool) {
        #[cfg(debug_assertions)]
        if std::env::var("DOTCREW_FILES").is_ok() && !self.outbox.files.contains_key(key) {
            self.outbox.attach(key, ["화면 1.png".into(), "report-2026.pdf".into()]);
        }
        if let Some((to, pick)) = &self.picking {
            match pick.look() {
                Picked::NotYet => {}
                Picked::Files(files) => {
                    let to = to.clone();
                    self.picking = None;
                    self.outbox.attach(&to, files);
                }
                Picked::Failed(e) => {
                    self.outbox.returned.insert(to.clone(), send::Why::Other(e));
                    self.picking = None;
                }
            }
        }
        if !can {
            return;
        }
        let dropped: Vec<_> = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        self.outbox.attach(key, dropped);
        let picture = ui.input_mut(|i| {
            let at = i.events.iter().position(|e| matches!(e, egui::Event::PasteImage(_)))?;
            Some(i.events.remove(at))
        });
        if let (Some(egui::Event::PasteImage(picture)), None) = (picture, &self.picking) {
            self.picking = Some((key.into(), Pick::picture(picture, ui.ctx())));
        }
    }

    /// The files that go along, in the field above the words. A click takes one out again.
    fn files_above(&mut self, ui: &mut Ui, key: &str) {
        let Some(files) = self.outbox.files.get(key).filter(|f| !f.is_empty()) else { return };
        let mut gone = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            for (i, file) in files.iter().enumerate() {
                let name = file.file_name().unwrap_or(file.as_os_str()).to_string_lossy();
                let tip = format!("{}\n\n{}", file.display(), self.t("누르면 빼요", "A click takes this out"));
                if saying(ui, &name, true, true).on_hover_text(tip).clicked() {
                    gone = Some(i);
                }
            }
        });
        ui.add_space(5.0);
        if let Some(i) = gone {
            self.outbox.files.entry(key.into()).or_default().remove(i);
        }
    }

    /// While a command is being written: those that fit, to choose from. Says whether one was taken.
    fn commands_above(&mut self, ui: &mut Ui, key: &str, field: egui::Id, draft: &mut String) -> bool {
        let fit = that_fit(self.outbox.commands(key), draft);
        // Written in full, Enter is for sending it.
        let is_whole = fit.first().is_some_and(|c| draft.strip_prefix('/') == Some(&c.name));
        if fit.is_empty() || is_whole && fit.len() == 1 {
            return false;
        }
        let at = field.with("command");
        let mut chosen = ui.data(|d| d.get_temp::<usize>(at)).unwrap_or(0).min(fit.len() - 1);
        let mut taken = None;
        if ui.memory(|m| m.has_focus(field)) {
            ui.input_mut(|i| {
                let none = egui::Modifiers::NONE;
                if i.consume_key(none, egui::Key::ArrowDown) {
                    chosen = (chosen + 1) % fit.len();
                }
                if i.consume_key(none, egui::Key::ArrowUp) {
                    chosen = (chosen + fit.len() - 1) % fit.len();
                }
                if !(is_whole && chosen == 0) && i.consume_key(none, egui::Key::Enter) {
                    taken = Some(chosen);
                }
            });
        }
        let from = (chosen + 1).saturating_sub(COMMANDS);
        Frame::NONE.fill(hues().card).stroke(Stroke::new(1.0, hues().border)).corner_radius(10.0).inner_margin(Margin::same(5)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, c) in fit.iter().enumerate().skip(from).take(COMMANDS) {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
                if i == chosen || resp.hovered() {
                    ui.painter().rect_filled(rect, 7.0, if i == chosen { hues().card_hi } else { hues().control });
                }
                let inner = rect.shrink2(Vec2::new(9.0, 0.0));
                let name = ui.painter().text(inner.left_center(), Align2::LEFT_CENTER, format!("/{}", c.name), bold(13.0), hues().text);
                let mut about = egui::text::LayoutJob::simple_singleline(c.about.split_whitespace().collect::<Vec<_>>().join(" "), FontId::proportional(13.0), hues().dim);
                about.wrap = egui::text::TextWrapping::truncate_at_width((inner.right() - name.right() - 12.0).max(0.0));
                let about = ui.painter().layout_job(about);
                ui.painter().galley(Pos2::new(name.right() + 12.0, rect.center().y - about.size().y / 2.0), about, hues().dim);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("/{}, {}", c.name, c.about)));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    taken = Some(i);
                }
            }
        });
        ui.add_space(6.0);
        if let Some(i) = taken {
            *draft = format!("/{} ", fit[i].name);
            chosen = 0;
        }
        ui.data_mut(|d| d.insert_temp(at, chosen));
        taken.is_some()
    }

    /// Where the person looks for files first.
    fn folder_of(&self, key: &str) -> String {
        self.chat.as_ref().and_then(|c| c.last.as_ref()).filter(|s| s.key == key).map(|s| s.project_path.clone()).unwrap_or_default()
    }

    /// Keys that work on every page: a new chat, the search, and the first nine chats.
    pub fn keys(&mut self, ctx: &egui::Context, snap: &Snapshot) {
        use egui::{Key, Modifiers};
        // In a terminal on Windows, Ctrl and a letter belong to the program that runs there.
        let writes = |id| egui::TextEdit::load_state(ctx, id).is_some();
        if cfg!(windows) && ctx.memory(|m| m.focused()).is_some_and(|id| !writes(id)) {
            return;
        }
        let pressed = |key: Key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
        if pressed(Key::N) {
            self.tab = Tab::Sessions;
            self.leave_chat();
            self.chat = Some(Chat::choosing(ctx));
        }
        if pressed(Key::K) {
            self.tab = Tab::Sessions;
            self.leave_chat();
            self.finding = Some(Finding::start(self.settings.watch_codex, true, ctx.clone()));
        }
        const DIGITS: [Key; 9] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
        if let Some(s) = DIGITS.iter().position(|k| pressed(*k)).and_then(|n| in_order(snap).nth(n)) {
            self.tab = Tab::Sessions;
            if self.chat.as_ref().is_none_or(|c| c.key != s.key) {
                self.open_chat(&s.clone());
            }
        }
    }

    /// What was said since the last picture comes into the field.
    fn hears(&mut self, ctx: &egui::Context, key: &str, id: egui::Id, draft: &mut String) {
        // For pictures: DOTCREW_VOICE=on, or a trouble.
        #[cfg(debug_assertions)]
        match std::env::var("DOTCREW_VOICE").as_deref().unwrap_or_default() {
            "on" if self.voice.is_none() => self.voice = Some(Voice::demo(key)),
            "off" => self.voice_trouble = Some((key.into(), Trouble::Microphone)),
            _ => {}
        }
        let Some(voice) = self.voice.as_mut().filter(|v| v.key == key) else { return };
        let words = match voice.listen(send::LONGEST) {
            After::On(words) => words,
            After::Over(words, trouble) => {
                self.voice = None;
                self.voice_trouble = trouble.map(|t| (key.into(), t));
                words
            }
        };
        // The microphone blinks.
        ctx.request_repaint_after(Duration::from_millis(250));
        let Some((text, cursor)) = words else { return };
        *draft = text;
        self.outbox.returned.remove(key);
        self.outbox.drafts.insert(key.into(), draft.clone());
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(cursor))));
        state.store(ctx, id);
    }

    /// The microphone next to the field. Says whether it was clicked.
    fn voice_button(&self, ui: &mut Ui, key: &str) -> bool {
        let on = self.voice.as_ref().filter(|v| v.key == key).map(|v| v.stage);
        let blinks = on == Some(Stage::Listening) && ui.input(|i| i.time) % 1.0 < 0.5;
        let tip = match on {
            Some(_) => self.t("다 말했으면 누르세요", "Click when you have said everything"),
            None => crate::os::hear::tip(self.settings.language),
        };
        let color = if on.is_some() { hues().accent } else { hues().dim };
        let resp = icon_button(ui, if blinks { Icon::VoiceOn } else { Icon::Voice }, 22.0, color, on.is_some(), tip);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on.is_some(), self.t("말로 입력하기", "Speak instead of typing")));
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    /// Begins to listen, or stops.
    fn speak(&mut self, ctx: &egui::Context, key: &str, id: egui::Id, draft: &str) {
        self.voice_trouble = None;
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.request_repaint();
        if let Some(voice) = self.voice.as_mut().filter(|v| v.key == key) {
            return voice.stop();
        }
        let cursor = egui::TextEdit::load_state(ctx, id).and_then(|s| s.cursor.char_range()).map_or(usize::MAX, |r| r.primary.index.0);
        let wake = ctx.clone();
        self.voice = Some(Voice::start(key, draft, cursor, self.settings.language, std::sync::Arc::new(move || wake.request_repaint())));
    }

    fn voice_text(&self, stage: Stage) -> &'static str {
        match stage {
            Stage::Starting => self.t("마이크를 준비하고 있어요", "Getting the microphone ready"),
            Stage::Listening => self.t("듣고 있어요. 다 말했으면 마이크를 다시 눌러 주세요", "Listening. Click the microphone again when you are done"),
            Stage::Ending => self.t("마지막 말을 적고 있어요", "Writing down your last words"),
        }
    }

    fn deaf_text(&self, trouble: Trouble) -> &'static str {
        match trouble {
            Trouble::NoMicrophone => self.t("쓸 수 있는 마이크가 없어요", "There is no microphone to use"),
            Trouble::Microphone => self.t("DotCrew가 마이크를 쓸 수 없어요. 설정에서 켜 주세요", "DotCrew may not use the microphone. Please turn it on in the settings"),
            Trouble::Speech => self.t("DotCrew가 음성 인식을 쓸 수 없어요. 설정에서 켜 주세요", "DotCrew may not use speech recognition. Please turn it on in the settings"),
            Trouble::Language => self.t("키보드 설정에서 받아쓰기를 켜 주세요", "Please turn on Dictation in the keyboard settings"),
            Trouble::Other => self.t("듣지 못했어요. 마이크를 다시 눌러 주세요", "That did not work. Click the microphone again"),
        }
    }

    /// The folders in which there was a session, the last one first.
    fn choose_folder(&mut self, ui: &mut Ui, snap: &Snapshot, chat: &mut Chat) {
        let Some(Fresh::Choosing(finding, pick)) = &mut chat.fresh else { return };
        let mut chosen = None;
        match pick.as_ref().map(Pick::look) {
            Some(Picked::Files(all)) => {
                chosen = all.first().map(|f| (f.to_string_lossy().into_owned(), f.file_name().unwrap_or(f.as_os_str()).to_string_lossy().into_owned()));
                *pick = None;
            }
            Some(Picked::Failed(_)) => *pick = None,
            _ => {}
        }
        ui.label(RichText::new(self.t("어디서 시작할까요?", "Where should it begin?")).font(bold(20.0)).color(hues().text));
        ui.label(RichText::new(match self.settings.chats_beside {
            true => self.t("고른 폴더에서 Claude Code가 시작돼요", "Claude Code starts in this folder"),
            false => self.t("고른 폴더에서 새 터미널이 열리고 Claude Code가 시작돼요", "A new terminal opens in this folder and starts Claude Code"),
        }).size(14.0).color(hues().dim));
        ui.add_space(10.0);
        let Some(found) = finding.found() else {
            ui.label(RichText::new(self.t("기록을 읽고 있어요", "Reading the transcripts")).size(14.0).color(hues().dim));
            return;
        };
        let mut folders: Vec<(String, String)> = Vec::new();
        for p in found.iter().map(|(p, _)| p).filter(|p| p.agent == Agent::Claude) {
            if folders.iter().all(|(f, _)| *f != p.folder || cfg!(debug_assertions) && p.key.starts_with("demo-")) && !crate::wsl::is_inside(&p.folder) && p.is_there() {
                folders.push((p.folder.clone(), p.project.clone()));
            }
        }
        if folders.is_empty() {
            ui.label(RichText::new(self.t("아직 아는 폴더가 없어요", "No folder is known yet")).size(14.0).color(hues().text));
        }
        egui::ScrollArea::vertical().id_salt("folders").max_height(ui.available_height() - 44.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (folder, name) in &folders {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(rect, 9.0, hues().card);
                }
                let figure = Rect::from_center_size(Pos2::new(rect.left() + 24.0, rect.center().y), Vec2::new(36.0, 22.0));
                crew::figure(self.figure_of(name)).paint(ui.painter(), figure, Pose::Sit, hues().bg);
                let inner = rect.with_min_x(rect.left() + INWARD + 8.0).shrink2(Vec2::new(0.0, 4.0));
                let row = &mut ui.new_child(egui::UiBuilder::new().id_salt(("folder", folder, name)).max_rect(inner).layout(Layout::top_down(Align::Min)));
                row.spacing_mut().item_spacing.y = 1.0;
                row.add(Label::new(RichText::new(name).font(bold(14.0)).color(hues().text)).selectable(false).truncate());
                row.add(Label::new(RichText::new(folder).size(13.0).color(hues().faint)).selectable(false).truncate());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{name}, {folder}")));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    chosen = Some((folder.clone(), name.clone()));
                }
            }
        });
        ui.add_space(6.0);
        if button(ui, self.t("다른 폴더 고르기", "Choose another folder"), false, pick.is_none()).clicked() {
            *pick = Some(Pick::folder(self.t("어디서 시작할까요?", "Where should it begin?"), ui.ctx()));
        }
        if let Some((folder, name)) = chosen {
            // The session says where it really is.
            #[cfg(unix)]
            let folder = std::fs::canonicalize(&folder).map_or(folder, |f| f.to_string_lossy().into_owned());
            let (desk, trouble) = match self.runs_beside(&folder) {
                true => (Some(self.side.run(&folder, "claude")), None),
                false => (None, services::run_in_terminal(&folder, "claude").err().map(|e| e.to_string())),
            };
            let keys = snap.sessions.iter().map(|s| s.key.clone()).collect();
            chat.fresh = Some(Fresh::Starting(Start { folder, desk, name, keys, here: self.outbox.all_here(), at: Instant::now(), trouble }));
        }
    }

    /// Until something was said there is no transcript, and the list does not know the session yet.
    fn starting(&mut self, ui: &mut Ui, chat: &mut Chat) {
        let Some(Fresh::Starting(start)) = &chat.fresh else { return };
        ui.horizontal(|ui| {
            ui.set_min_height(40.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 30.0), Sense::hover());
            crew::figure(self.figure_of(&start.name)).paint(ui.painter(), rect, Pose::Sit, hues().bg);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if start.desk.is_some() {
                    self.side_button(ui, &start.folder);
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(&start.name).font(bold(16.0)).color(hues().text));
                    ui.add(Label::new(RichText::new(&start.folder).size(13.0).color(hues().faint)).truncate());
                });
            });
        });
        ui.add_space(14.0);
        let is_here = !chat.key.is_empty();
        let ended = start.desk.is_some_and(|desk| !self.side.has_agent(&start.folder, desk));
        let (text, below) = match &start.trouble {
            None if ended => (self.t("Claude Code가 꺼졌어요", "Claude Code has ended"), self.t("새 대화를 누르면 다시 켤 수 있어요", "Choose New chat to start it again")),
            Some(e) => (self.t("터미널을 열지 못했어요", "Could not open a terminal"), e.as_str()),
            None if is_here => (self.t("Claude Code가 켜졌어요", "Claude Code is ready"), self.t("첫마디를 아래에 적어 주세요", "Write your first words below")),
            None if !self.settings.send_tasks => (
                self.t("터미널을 열었어요", "Opened a terminal"),
                self.t("첫마디는 터미널에 적어 주세요. 그러면 대화가 여기로 와요", "Write your first words in the terminal, and the conversation shows up here"),
            ),
            None if start.at.elapsed() > STARTS_WITHIN => (
                self.t("아직 준비가 안 됐어요", "It is not ready yet"),
                self.t("터미널에 답할 질문이 있는지 봐 주세요. 첫마디를 터미널에 적어도 대화가 여기로 와요", "Please look for a question in the terminal. You can also write your first words there, and the conversation shows up here"),
            ),
            None => (self.t("Claude Code를 켜는 중이에요", "Starting Claude Code"), ""),
        };
        ui.label(RichText::new(text).size(14.0).color(hues().text));
        ui.add(Label::new(RichText::new(below).size(14.0).color(hues().dim)).wrap());
        if !is_here || ended {
            return;
        }
        let key = chat.key.clone();
        egui::Panel::bottom("words").resizable(false).show_separator_line(false).frame(Frame::NONE.fill(hues().bg).inner_margin(Margin { left: 0, right: 0, top: 8, bottom: 0 })).show(ui, |ui| {
            if let Some(message) = self.outbox.sent.get(&key) {
                mine(ui, &message.text, Some((self.t("보냈어요", "Sent"), hues().accent)), hues().card_hi, "");
                ui.add_space(14.0);
            }
            self.field(ui, &key, None, &mut chat.ready_to_type, |_, _, _| false);
        });
    }

    /// Those that have come are in the list, and those that were ended are gone.
    fn find_begun(&mut self, snap: &Snapshot) {
        for i in 0..self.begun.len() {
            let mut chat = std::mem::replace(&mut self.begun[i], Chat::new(""));
            self.find_fresh(&mut chat, snap);
            self.begun[i] = chat;
        }
        let side = &self.side;
        self.begun.retain(|c| matches!(&c.fresh, Some(Fresh::Starting(s)) if s.desk.is_some_and(|desk| side.has_agent(&s.folder, desk))));
    }

    /// Looks whether the session that was started has come.
    fn find_fresh(&mut self, chat: &mut Chat, snap: &Snapshot) {
        let Some(Fresh::Starting(start)) = &chat.fresh else { return };
        self.outbox.expects |= chat.key.is_empty() && start.at.elapsed() < Duration::from_secs(300);
        if chat.key.is_empty() {
            if let Some(id) = self.outbox.newcomer(&start.here, &start.folder) {
                // Two that begin in one folder are two sessions.
                for other in &mut self.begun {
                    if let Some(Fresh::Starting(other)) = &mut other.fresh {
                        other.here.insert(id.clone());
                    }
                }
                chat.key = id;
                chat.ready_to_type = true;
                self.side.is_ready(&start.folder);
            }
        }
        let is_it = |s: &&Session| match chat.key.is_empty() {
            false => send::id_of(&s.key) == Some(&chat.key),
            true => s.agent == Agent::Claude && s.project_path == start.folder && !start.keys.contains(&s.key),
        };
        if let Some(s) = snap.sessions.iter().find(is_it) {
            self.outbox.rename(&chat.key, &s.key);
            *chat = Chat { last: Some(s.clone()), ..Chat::new(&s.key) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With a real pointer: press on the line, move, let go. Then two clicks.
    #[test]
    fn the_line_beside_the_list_can_be_pulled() {
        let ctx = egui::Context::default();
        let whole = Rect::from_min_size(Pos2::new(84.0, 0.0), Vec2::new(896.0, 600.0));
        let mut pulled = 0.0;
        let mut time = 0.0;
        let mut step = |events: Vec<egui::Event>, pulled: &mut f32| {
            time += 0.05;
            let mut kept = false;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(980.0, 600.0))), time: Some(time), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                let wide = side_width(*pulled, whole.width(), 269.0);
                egui::CentralPanel::default().show(ui, |ui| kept = pull_line(ui, whole, wide, pulled, "tip"));
            });
            out.textures_delta.clear();
            kept
        };
        let to = |x: f32| egui::Event::PointerMoved(Pos2::new(x, 300.0));
        let press = |x: f32, pressed| egui::Event::PointerButton { pos: Pos2::new(x, 300.0), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        step(vec![to(353.0)], &mut pulled);
        step(vec![], &mut pulled);
        assert!(!step(vec![press(353.0, true)], &mut pulled));
        step(vec![to(400.0)], &mut pulled);
        assert!(!step(vec![to(470.0)], &mut pulled));
        assert_eq!(pulled, 386.0);
        assert!(step(vec![press(470.0, false)], &mut pulled));
        assert_eq!(pulled, 386.0);
        // Far to the right the chat keeps its room.
        step(vec![press(470.0, true)], &mut pulled);
        step(vec![to(960.0)], &mut pulled);
        step(vec![press(960.0, false)], &mut pulled);
        assert_eq!(pulled, 896.0 - BESIDE);
        let x = 84.0 + pulled;
        step(vec![to(x)], &mut pulled);
        for pressed in [true, false, true] {
            step(vec![press(x, pressed)], &mut pulled);
        }
        assert!(step(vec![press(x, false)], &mut pulled));
        assert_eq!(pulled, 0.0);
    }

    #[test]
    fn a_pulled_list_leaves_room_for_the_chat() {
        assert_eq!(side_width(0.0, 900.0, 270.0), 270.0);
        assert_eq!(side_width(340.0, 900.0, 270.0), 340.0);
        assert_eq!(side_width(20.0, 900.0, 270.0), SIDE);
        assert_eq!(side_width(800.0, 900.0, 270.0), 900.0 - BESIDE);
        // A small window later on: the chat keeps its room, and the width comes back with the window.
        assert_eq!(side_width(500.0, 676.0, 210.0), 276.0);
        assert_eq!(side_width(500.0, 300.0, 210.0), SIDE);
    }

    #[test]
    fn a_long_text_shows_its_start() {
        assert_eq!(start_of("one\ntwo"), None);
        let log = "line\n".repeat(40);
        assert_eq!(start_of(&log).unwrap().lines().count(), MINE_LINES - 2);
        assert_eq!(start_of(&"가".repeat(2000)).unwrap().chars().count(), MINE_CHARS - 199);
    }

    #[test]
    fn commands_are_found_by_a_part_of_their_name() {
        let all = ["recompile", "compact", "commit"].map(|n| send::Command { name: n.into(), about: String::new() });
        let names = |draft: &str| that_fit(&all, draft).iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        assert_eq!(names("/comp"), ["compact", "recompile"]);
        assert_eq!(names("/").len(), 3);
        assert!(names("/commit now").is_empty() && names("commit").is_empty() && names("/x").is_empty());
    }

    #[test]
    fn a_folded_plan_shows_the_step_at_work_or_the_next() {
        let plan = |states: [&str; 3]| {
            let steps: Vec<_> = states.iter().zip(["a", "b", "c"]).map(|(state, text)| serde_json::json!({"content": text, "status": state})).collect();
            let mut plan = Plan::default();
            plan.take("TodoWrite", &serde_json::json!({ "todos": steps }), "");
            plan
        };
        assert_eq!(step_now(&plan(["completed", "pending", "in_progress"])), Some((3, "c")));
        assert_eq!(step_now(&plan(["completed", "pending", "pending"])), Some((2, "b")));
        assert_eq!(step_now(&plan(["completed"; 3])), None);
    }

    #[test]
    fn words_are_kept_once() {
        let kept = ["테스트 돌려줘".to_string()];
        assert!(can_be_kept(" 커밋해줘\n", &kept) && !can_be_kept("테스트 돌려줘 ", &kept) && !can_be_kept("  ", &kept));
        assert!(!can_be_kept(&"a".repeat(LONG_SAYING + 1), &kept) && !can_be_kept("new", &vec!["x".to_string(); SAYINGS]));
    }

    #[test]
    fn a_notification_leads_to_the_chat() {
        let mut s = crate::monitor::demo_sessions(true).remove(0);
        (s.key, s.project_path, s.host) = ("/log.jsonl".into(), "/a b".into(), Some(crate::jump::Host::new(7, "Terminal")));
        assert_eq!(opens(&s), "dotcrew:chat:/log.jsonl\ndotcrew:go:7\n/a b");
        s.status = Status::Done;
        assert_eq!(opens(&s), "dotcrew:chat:/log.jsonl\ndotcrew:done:/log.jsonl\n/a b");
        assert!(!open("/a b") && !open("dotcrew:go:7\n/a b"));
        assert!(open(&opens(&s)));
        assert_eq!(take_wanted(), Some(("/log.jsonl".into(), "dotcrew:done:/log.jsonl\n/a b".into())));
        assert_eq!(take_wanted(), None);

        let on = Settings::default();
        assert!(is_for(&s, &on) && !is_for(&s, &Settings { open_chat: false, ..on.clone() }));
        (s.status, s.ask) = (Status::YourTurn, None);
        assert!(!is_for(&s, &on), "nobody can answer it in the chat");
        let mut all = crate::monitor::demo_sessions(true);
        crate::ask::demo_all(&mut all, None, true);
        assert!(all.iter().any(|s| s.ask.is_some() && is_for(s, &on)));
    }

    #[test]
    fn days_have_names() {
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let today = day(2027, 1, 1);
        let text = |d, lang| day_text(d, today, lang);
        assert_eq!((text(today, Lang::Ko), text(day(2026, 12, 31), Lang::Ko)), ("오늘".into(), "어제".into()));
        assert_eq!(text(day(2026, 12, 24), Lang::Ko), "2026년 12월 24일 목요일");
        assert_eq!(day_text(day(2026, 12, 24), day(2026, 12, 26), Lang::Ko), "12월 24일 목요일");
        assert_eq!((text(day(2026, 12, 24), Lang::En), text(day(2026, 12, 31), Lang::En)), ("Thursday, December 24, 2026".into(), "Yesterday".into()));
    }

    #[test]
    fn what_was_open_stays_open() {
        let did = |id| Piece { id, when: None, what: What::Did(vec![]) };
        let pieces = [did(10), did(50), did(90)];
        assert_eq!(still_open(&HashSet::from([50, 70, 95, 3]), &pieces), HashSet::from([50, 90]));
        assert_eq!(still_open(&HashSet::from([15]), &pieces), HashSet::from([10]));
    }

    #[test]
    fn only_words_of_the_agent_are_news() {
        let new = |id, what| Piece { id, when: None, what };
        let pieces = [new(1, What::Agents("a".into())), new(2, What::Mine("b".into(), 0)), new(3, What::Did(vec![]))];
        assert!(!is_news(&pieces, 1) && is_news(&pieces, 0) && !is_news(&pieces, 9));
    }
}
