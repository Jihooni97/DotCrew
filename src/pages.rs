//! Usage, statistics, tools and settings pages.

use crate::app::{ArtKey, DeckApp};
use crate::accounts::{Accounts, Login};
use crate::{claude_link, codex_link};
use crate::crew;
use crate::guide;
use crate::day::{self, Day};
use crate::budget;
use crate::limits::{Asked, Limits, Window};
use crate::hotkey::Shortcut;
use crate::monitor::{fmt_tokens, span, Agent, Snapshot, Usage};
use crate::notify;
use crate::pixels::{self, Counts, Lights, Pixel};
use crate::prices::CHECKED_ON;
use crate::services::{self, Metrics};
use crate::settings::{here, opener_name, tr, KeepAwake as KeepAwakeMode, Lang, ListStyle, Settings, Tell, SOUNDS};
use crate::theme::*;
use crate::transcript::Tally;
use crate::ui::{beside, bold, card, check, choice, cost_text, load_color, model_name, progress_bar, quiet_button, section_title};
use crate::updates::Check;
use chrono::{Local, TimeZone};
use egui::{Align, Align2, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense, Vec2};
use std::time::Instant;

enum Help {
    /// To run in a terminal.
    Command(&'static str),
    /// Where to read how to install it.
    Page(&'static str),
}

/// Why a provider shows nothing, and the one thing to do about it.
fn account_help(ui: &mut egui::Ui, lang: Lang, title: &str, hint: &str, help: Help) {
    ui.label(RichText::new(title).font(bold(14.5)).color(hues().warn));
    ui.add_space(2.0);
    ui.label(RichText::new(hint).color(hues().dim));
    ui.add_space(6.0);
    ui.horizontal(|ui| match help {
        Help::Command(c) => {
            ui.label(RichText::new(c).monospace().size(13.0).color(hues().text));
            if ui.button(tr(lang, "명령 복사", "Copy command")).clicked() {
                services::copy_text(c);
            }
        }
        Help::Page(url) => {
            if ui.button(tr(lang, "설치 방법 보기", "How to install")).on_hover_text(url).clicked() {
                services::open_page(url);
            }
        }
    });
}

/// "2시간 14분", "3일 5시간"
fn wait(minutes: i64, ko: bool) -> String {
    let (d, h, m) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    let parts = [(d, "일", "d"), (h, "시간", "h"), (m, "분", "m")];
    let shown = parts.into_iter().filter(|p| p.0 > 0).take(2);
    shown.map(|(n, k, e)| format!("{n}{}", if ko { k } else { e })).collect::<Vec<_>>().join(" ")
}

/// Room for two agents next to each other, and the widest that the box of one gets.
/// The name of a part inside of a box.
fn part_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(14.0)).color(hues().dim));
}

/// Between two rows, with this much room above and below.
fn thin_line(ui: &mut egui::Ui, room: f32) {
    let own = ui.spacing().item_spacing.y;
    ui.add_space((room - own).max(0.0));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, egui::Stroke::new(1.0, hues().border));
    ui.add_space((room - own).max(0.0));
}

/// Draws into a place of a row, from its left end and at half its height.
fn in_cell(ui: &mut egui::Ui, rect: egui::Rect, add: impl FnOnce(&mut egui::Ui)) {
    // Not a scope: that would move what comes next in the row to the end of what is drawn here.
    add(&mut ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center))));
}

/// The columns below "Used": the agent, today, the week, and a button.
struct Cols {
    is_wide: bool,
    name: f32,
    each: f32,
}

const BUTTON: f32 = 80.0;

impl Cols {
    fn of(room: f32) -> Cols {
        let is_wide = room >= WIDE;
        let name = if is_wide { 210.0 } else { 130.0 };
        Cols { is_wide, name, each: ((room - name - BUTTON) / 2.0).max(0.0) }
    }

    fn row(&self, ui: &mut egui::Ui, high: f32, name: impl FnOnce(&mut egui::Ui), values: [&dyn Fn(&mut egui::Ui); 2], button: impl FnOnce(&mut egui::Ui)) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), high), Sense::hover());
        let at = |x: f32, wide: f32| egui::Rect::from_min_size(rect.min + Vec2::new(x, 0.0), Vec2::new(wide, high));
        in_cell(ui, at(0.0, self.name - 10.0), name);
        for (i, value) in values.into_iter().enumerate() {
            in_cell(ui, at(self.name + i as f32 * self.each, self.each - 10.0), |ui| value(ui));
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(at(rect.width() - BUTTON, BUTTON)).layout(Layout::right_to_left(Align::Center)), button);
    }
}

/// From this width on, a limit has one line.
const WIDE: f32 = 800.0;
/// An older report says so in its row. Claude is asked at least every half an hour.
const OLD: i64 = 40 * 60;

/// The fullest limit first. One that has started anew stands at the end, because nobody knows yet how full it is.
fn by_use<T>(all: &mut [(T, &Window, i64)], now: i64) {
    all.sort_by(|(_, a, _), (_, b, _)| {
        let known = |w: &Window| w.left(now).is_some();
        known(b).cmp(&known(a)).then(b.used.total_cmp(&a.used))
    });
}

fn limit_row(ui: &mut egui::Ui, lang: Lang, name: &str, w: &Window, at: i64, pace: &budget::Pace, now: i64) {
    let ko = lang == Lang::Ko;
    let age = span((now - at).max(0) as f64, ko);
    let age = if ko { format!("{age} 전 기준") } else { format!("As of {age} ago") };
    let left = w.left(now);
    let anew = match left.map(|left| wait(left, ko)) {
        Some(left) if ko => format!("{left} 뒤 다시 시작"),
        Some(left) => format!("Starts anew in {left}"),
        None => tr(lang, "새로 시작됐어요. 다음 답이 오면 나와요", "Started anew. Shows up with the next answer").into(),
    };
    let guess = left.and_then(|_| budget::forecast(if name == "Codex" { "Codex" } else { "Claude" }, w, pace, now, &chrono::Local, lang));
    let who = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.x = 9.0;
        ui.label(RichText::new(name).font(bold(15.0)));
        ui.label(RichText::new(w.name(lang)).size(14.0).color(hues().dim)).on_hover_text(&age);
    };
    let share = |ui: &mut egui::Ui| {
        let color = if w.used >= 90.0 { hues().err } else { hues().text };
        let text = if left.is_some() { format!("{:.0}%", w.used) } else { "–".into() };
        ui.label(RichText::new(text).font(bold(21.0)).color(if left.is_some() { color } else { hues().faint }));
    };
    let bar = |ui: &mut egui::Ui| progress_bar(ui, if left.is_some() { (w.used / 100.0) as f32 } else { 0.0 }, load_color(w.used), 11.0);
    let words = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let mut say = |text: &str, color| _ = ui.add(egui::Label::new(RichText::new(text).size(13.0).color(color)).wrap());
        say(&anew, hues().text);
        if let Some(guess) = &guess {
            say(guess, hues().warn);
        }
        if now - at > OLD {
            say(&age, hues().faint);
        }
    };
    if ui.available_width() < WIDE {
        ui.horizontal(|ui| {
            who(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), share);
        });
        ui.add_space(3.0);
        bar(ui);
        ui.add_space(5.0);
        ui.scope(words);
        return;
    }
    let room = ui.available_width();
    let last = if ko { 236.0 } else { 290.0 };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let cell = |ui: &mut egui::Ui, wide: f32, add: &dyn Fn(&mut egui::Ui)| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(wide, 30.0), Sense::hover());
            in_cell(ui, rect, add);
        };
        cell(ui, 210.0, &who);
        cell(ui, 82.0, &share);
        cell(ui, room - 210.0 - 82.0 - 20.0 - last, &bar);
        ui.add_space(20.0);
        ui.vertical(|ui| {
            ui.set_width(last);
            // A single line stands at the height of the bar.
            if guess.is_none() && now - at <= OLD {
                ui.add_space(6.0);
            }
            words(ui);
        });
    });
}

/// The kinds of tokens, and beside them the models of the week.
fn used_details(ui: &mut egui::Ui, lang: Lang, usage: &Usage, indent: f32) {
    let t = |ko: &'static str, en: &'static str| tr(lang, ko, en);
    let head = |ui: &mut egui::Ui, text: &str| _ = ui.label(RichText::new(text).size(13.0).color(hues().faint));
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(indent);
        ui.vertical(|ui| {
            ui.set_width(270.0);
            ui.spacing_mut().item_spacing.y = 3.0;
            amounts_row(ui, t("토큰", "Tokens"), [t("오늘", "Today"), t("7일", "7 days")], hues().faint);
            for (part, of) in [
                (t("새로 읽음", "Newly read"), (|t| t.fresh + t.kept) as fn(&Tally) -> u64),
                (t("캐시에서 다시 읽음", "Read from the cache"), |t| t.again),
                (t("답변", "Answers"), |t| t.output),
            ] {
                amounts_row(ui, part, [&fmt_tokens(of(&usage.today)), &fmt_tokens(of(&usage.week))], hues().dim);
            }
        });
        ui.add_space(40.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            head(ui, t("모델별 (7일)", "By model (7 days)"));
            let all = usage.models.iter().filter(|m| m.1.tokens() > 0);
            let most = all.clone().next().map_or(1, |m| m.1.tokens()).max(1);
            for (model, tally) in all.take(6) {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 21.0), Sense::hover());
                let at = |x: f32, wide: f32| egui::Rect::from_min_size(rect.min + Vec2::new(x, 0.0), Vec2::new(wide, rect.height()));
                let (name, last) = (if indent > 0.0 { 120.0 } else { 92.0 }, 140.0);
                in_cell(ui, at(0.0, name - 8.0), |ui| _ = ui.add(egui::Label::new(RichText::new(model_name(model)).size(13.0)).truncate()));
                in_cell(ui, at(name, (rect.width() - name - last - 10.0).max(10.0)), |ui| progress_bar(ui, tally.tokens() as f32 / most as f32, hues().accent, 8.0));
                let amounts = format!("{} · {}", fmt_tokens(tally.tokens()), cost_text(tally, lang));
                ui.scope_builder(egui::UiBuilder::new().max_rect(at(rect.width() - last, last)).layout(Layout::right_to_left(Align::Center)), |ui| ui.add(egui::Label::new(RichText::new(amounts).size(13.0).color(hues().dim)).truncate()));
            }
        });
    });
}

/// What something is, and how much of it today and in the week, each in its column.
fn amounts_row(ui: &mut egui::Ui, what: &str, values: [&str; 2], color: egui::Color32) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 19.0), Sense::hover());
    let font = FontId::proportional(13.0);
    ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, what, font.clone(), color);
    for (value, x) in values.into_iter().zip([rect.right() - 72.0, rect.right()]) {
        ui.painter().text(egui::pos2(x, rect.center().y), Align2::RIGHT_CENTER, value, font.clone(), color);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{what} {} {}", values[0], values[1])));
}

/// Settings that belong together. A thin line stands between their rows.
fn group(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    part_title(ui, title);
    ui.data_mut(|d| d.insert_temp(first_row(), true));
    add(ui);
    ui.add_space(20.0);
}

fn first_row() -> egui::Id {
    egui::Id::unique("first row of a group")
}

/// Settings that only matter because of the one above them.
fn under(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    Frame::NONE.inner_margin(Margin { left: 18, right: 0, top: 0, bottom: 0 }).show(ui, add);
}

/// What the person has to know about the row above.
fn note(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    ui.label(RichText::new(text).size(13.0).color(color));
}

/// One settings row: title + hint on the left, control on the right.
fn row(ui: &mut egui::Ui, title: &str, sub: &str, add: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    row_beside(ui, 165.0, title, sub, Sense::hover(), add).0
}

/// Something to switch on or off. A click anywhere in the row does it, and the row lights up under the pointer.
fn switch(ui: &mut egui::Ui, value: &mut bool, title: &str, sub: &str) -> bool {
    told(ui, value, title, sub, "")
}

/// A switch with more about it under the pointer.
fn told(ui: &mut egui::Ui, value: &mut bool, title: &str, sub: &str, tip: &str) -> bool {
    let (ticked, row) = row_beside(ui, 40.0, title, sub, Sense::click(), |ui| {
        // Without words next to it the box ends where the row ends.
        ui.spacing_mut().icon_spacing = 0.0;
        ui.add_space(-5.0);
        check(ui, value, "").changed()
    });
    let row = if tip.is_empty() { row } else { row.on_hover_text(tip) };
    if row.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *value = !*value;
        return true;
    }
    ticked
}

/// A row with this much room for its control. The words get the rest, and both stand at the same height.
fn row_beside(ui: &mut egui::Ui, room: f32, title: &str, sub: &str, sense: Sense, add: impl FnOnce(&mut egui::Ui) -> bool) -> (bool, egui::Response) {
    const APART: f32 = 3.0;
    let wide = ui.available_width();
    let words = |text: &str, size: f32, color| ui.painter().layout(text.into(), FontId::proportional(size), color, (wide - room).max(0.0));
    let title = words(title, 14.0, hues().text);
    let sub = (!sub.is_empty()).then(|| words(sub, 13.0, hues().faint));
    let high = title.size().y + sub.as_ref().map_or(0.0, |s| APART + s.size().y);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(wide, high.max(28.0) + 6.0), sense);
    let is_first = ui.data_mut(|d| {
        let was = d.get_temp(first_row()).unwrap_or(true);
        d.insert_temp(first_row(), false);
        was
    });
    if !is_first {
        ui.painter().hline(rect.x_range(), rect.top() - ui.spacing().item_spacing.y / 2.0, egui::Stroke::new(1.0, hues().border));
    }
    if sense.senses_click() && resp.hovered() {
        ui.painter().rect_filled(rect.expand2(Vec2::new(8.0, 0.0)), 8.0, hues().card);
    }
    let at = egui::Rect::from_center_size(rect.center(), Vec2::new(wide, high));
    let left = &mut ui.new_child(egui::UiBuilder::new().max_rect(at).layout(Layout::top_down(Align::Min)));
    left.spacing_mut().item_spacing.y = APART;
    left.add(egui::Label::new(title).selectable(false));
    if let Some(sub) = sub {
        left.add(egui::Label::new(sub).selectable(false));
    }
    let changed = add(&mut ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::right_to_left(Align::Center))));
    (changed, resp)
}

/// There was nothing newer at this time.
fn newest_text(at: i64, lang: Lang) -> String {
    let Some(at) = Local.timestamp_opt(at, 0).single() else { return String::new() };
    let time = at.format("%H:%M");
    match (at.date_naive() == Local::now().date_naive(), lang) {
        (true, Lang::Ko) => format!("가장 새 버전이에요. 오늘 {time}에 확인했어요"),
        (true, Lang::En) => format!("This is the newest version. Checked today at {time}"),
        (false, Lang::Ko) => format!("{}에 확인했을 때 가장 새 버전이었어요", at.format("%-m월 %-d일 %H:%M")),
        (false, Lang::En) => format!("This was the newest version on {}", at.format("%B %-d at %H:%M")),
    }
}

/// How much of a notification a project gets.
fn tell_choice(ui: &mut egui::Ui, project: &str, tell: &mut Tell, lang: Lang) -> bool {
    let mut c = false;
    egui::ComboBox::from_id_salt(("tell", project)).selected_text(tell.name(lang)).show_ui(ui, |ui| {
        for choice in Tell::ALL {
            c |= ui.selectable_value(tell, choice, choice.name(lang)).changed();
        }
    });
    c
}

/// The projects to choose notifications for: those with a choice already, then the ones of this week.
fn projects(settings: &Settings, snap: &Snapshot) -> Vec<String> {
    let mut out: Vec<String> = settings.tell_projects.keys().cloned().collect();
    out.sort();
    let open = snap.sessions.iter().map(|s| &s.project_name);
    for name in open.chain(snap.stats.projects.iter().map(|p| &p.name)) {
        if out.len() < MOST_PROJECTS && !out.contains(name) {
            out.push(name.clone());
        }
    }
    out
}

/// More would make the page too long. The others can be chosen for in the list of sessions.
const MOST_PROJECTS: usize = 8;

/// Between the picture of the day and the numbers of the week.
const NEXT_TO_DAY: f32 = 32.0;

/// Whether the numbers have a place next to the picture, which does not get wider than it is saved.
fn fits_beside_day(room: f32) -> bool {
    room >= day::WIDE as f32 + NEXT_TO_DAY + 160.0
}

/// A large number, and what it counts.
fn number(ui: &mut egui::Ui, (what, value): (&str, String)) {
    card(ui, |ui| {
        ui.label(RichText::new(what).color(hues().dim).size(13.0));
        ui.label(RichText::new(value).font(bold(22.0)));
    });
}

/// What a chat looks like in these colours: words of the person at the right, and an answer.
fn small_chat(p: &egui::Painter, page: egui::Rect, hues: &Hues) {
    let line = |x: f32, y: f32, wide: f32, high: f32, color| {
        p.rect_filled(egui::Rect::from_min_size(page.min + Vec2::new(x, y), Vec2::new(wide, high)), 2.0, color);
    };
    let wide = page.width();
    p.rect(page, 7.0, hues.bg, egui::Stroke::new(1.0, hues.border), egui::StrokeKind::Inside);
    p.rect_filled(egui::Rect::from_min_size(page.min + Vec2::new(wide * 0.45, 8.0), Vec2::new(wide * 0.55 - 9.0, 15.0)), 5.0, hues.selected);
    line(wide * 0.45 + 7.0, 14.0, wide * 0.55 - 23.0, 3.0, hues.text);
    line(10.0, 32.0, 7.0, 7.0, hues.accent);
    line(24.0, 31.0, wide * 0.55, 3.0, hues.text);
    line(24.0, 39.0, wide * 0.42, 3.0, hues.dim);
    line(24.0, 47.0, wide * 0.3, 3.0, hues.faint);
}

const SETTINGS_SIDE: f32 = 24.0;

/// What the settings are about. One of them at a time is on the page.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Look,
    List,
    Chat,
    Tell,
    App,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Look, Kind::List, Kind::Chat, Kind::Tell, Kind::App];

    fn name(self, lang: Lang) -> &'static str {
        match self {
            Kind::Look => tr(lang, "모양", "Look"),
            Kind::List => tr(lang, "세션 목록", "Session list"),
            Kind::Chat => tr(lang, "대화와 답하기", "Chats"),
            Kind::Tell => tr(lang, "알림", "Notifications"),
            Kind::App => tr(lang, "앱", "App"),
        }
    }

    /// The first one, or in pictures the one of `DOTCREW_KIND`.
    pub fn at_first() -> Kind {
        let wanted = std::env::var("DOTCREW_KIND").ok().filter(|_| cfg!(debug_assertions));
        Kind::ALL.into_iter().find(|k| wanted.as_deref() == Some(&format!("{k:?}").to_lowercase())).unwrap_or(Kind::Look)
    }
}

impl DeckApp {
    /// Every limit in one list, the fullest first, and below that what was used.
    pub fn usage_tab(&mut self, ui: &mut egui::Ui, snap: &Snapshot, accounts: Accounts) {
        let lang = self.settings.language;
        let ko = lang == Lang::Ko;
        let agents = [
            (Agent::Claude, "Claude Code", accounts.claude, &snap.stats.claude, "claude auth login", "https://code.claude.com/docs/en/setup"),
            (Agent::Codex, "Codex", accounts.codex, &snap.stats.codex, "codex login", "https://developers.openai.com/codex/cli"),
        ];
        let agents: Vec<_> = agents.into_iter().filter(|a| a.0 != Agent::Codex || self.settings.watch_codex).collect();
        ui.add_space(8.0);
        // What the person has to do comes first.
        for (_, name, login, usage, command, page) in &agents {
            if *login == Login::Out {
                let title = if ko { format!("{name}에 로그인해 주세요") } else { format!("Please log in to {name}") };
                let hint = tr(lang, "터미널에서 이 명령을 실행하면 돼요. 끝나면 이 안내는 저절로 사라져요", "Run this in a terminal. This note goes away by itself afterwards");
                account_help(ui, lang, &title, hint, Help::Command(command));
                ui.add_space(14.0);
            } else if *login == Login::Missing && usage.week.tokens() == 0 {
                let title = if ko { format!("{name} 명령이 {}에 없어요", here("이 Mac", "이 PC")) } else { format!("The {name} command is not on this {}", here("Mac", "PC")) };
                let hint = tr(lang, "설치해서 쓰면 사용량이 여기에 쌓여요", "Install it, and what you use adds up here");
                account_help(ui, lang, &title, hint, Help::Page(page));
                ui.add_space(14.0);
            }
        }
        // Nothing about an agent that is not even there.
        let agents: Vec<_> = agents.into_iter().filter(|a| a.2 != Login::Missing || a.3.week.tokens() > 0).collect();
        self.limits_part(ui, snap, &agents.iter().map(|a| (a.0, a.1, a.2)).collect::<Vec<_>>());
        if agents.is_empty() {
            return;
        }
        ui.add_space(22.0);
        self.used_part(ui, &agents.iter().map(|a| (a.1, a.3)).collect::<Vec<_>>());
        ui.add_space(12.0);
        let note = if ko {
            format!("금액은 {CHECKED_ON}에 확인한 API 공식 가격으로 셈한 참고값이에요. 구독 요금제는 이렇게 청구되지 않아요.")
        } else {
            format!("Amounts use the official API prices as of {CHECKED_ON}. Subscriptions are not billed this way.")
        };
        ui.add(egui::Label::new(RichText::new(note).size(13.0).color(hues().faint)).wrap());
    }

    /// The limits of all agents, or how to see them.
    fn limits_part(&mut self, ui: &mut egui::Ui, snap: &Snapshot, agents: &[(Agent, &str, Login)]) {
        let lang = self.settings.language;
        let now = chrono::Utc::now().timestamp();
        let mut all = vec![];
        let mut unknown = None;
        for (agent, name, login) in agents {
            let limits = match agent {
                Agent::Claude if !self.settings.claude_limits => continue,
                Agent::Claude => &snap.claude_limits,
                Agent::Codex => &snap.codex_limits,
            };
            match limits {
                Some(l) => all.extend(l.windows.iter().map(|w| (*name, w, l.at))),
                None if *agent == Agent::Claude => unknown = Some(*login),
                None => {}
            }
        }
        by_use(&mut all, now);
        if all.is_empty() && unknown.is_none() {
            return;
        }
        ui.horizontal(|ui| {
            part_title(ui, tr(lang, "한도", "Limits"));
            if all.len() > 1 {
                ui.label(RichText::new(tr(lang, "많이 쓴 것부터", "The fullest first")).size(13.0).color(hues().faint));
            }
        });
        for (name, w, at) in all {
            thin_line(ui, 13.0);
            limit_row(ui, lang, name, w, at, &snap.pace, now);
        }
        if let Some(login) = unknown {
            thin_line(ui, 10.0);
            self.no_limits_yet(ui, login);
        }
    }

    /// What was used today and in the week, a row for each agent. What it is made of unfolds below the row.
    fn used_part(&mut self, ui: &mut egui::Ui, agents: &[(&str, &Usage)]) {
        let lang = self.settings.language;
        let t = |ko: &'static str, en: &'static str| tr(lang, ko, en);
        let cols = Cols::of(ui.available_width());
        let small = |text: &str| RichText::new(text).font(bold(14.0)).color(hues().dim);
        cols.row(ui, 22.0, |ui| _ = ui.label(small(t("쓴 양", "Used"))), [&|ui| _ = ui.label(small(t("오늘", "Today"))), &|ui| _ = ui.label(small(t("최근 7일", "Last 7 days")))], |_| {});
        ui.add_space(9.0);
        for (i, (name, usage)) in agents.iter().enumerate() {
            thin_line(ui, if i == 0 { 5.0 } else { 9.0 });
            let title = RichText::new(*name).font(bold(15.0));
            if usage.week.tokens() == 0 {
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(cols.name, 28.0), Sense::hover());
                    in_cell(ui, rect, |ui| _ = ui.label(title));
                    ui.add(egui::Label::new(RichText::new(t("최근 7일 동안 쓴 기록이 없어요", "Not used in the last 7 days")).color(hues().dim)).truncate());
                });
                continue;
            }
            let of = |ui: &mut egui::Ui, tally: &Tally| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(RichText::new(fmt_tokens(tally.tokens())).font(bold(17.0)));
                ui.add(egui::Label::new(RichText::new(cost_text(tally, lang)).size(14.0).color(hues().accent)).truncate());
            };
            let is_open = self.settings.usage_open.iter().any(|n| n == name);
            let mut turned = false;
            cols.row(ui, 28.0, |ui| _ = ui.label(title), [&|ui| of(ui, &usage.today), &|ui| of(ui, &usage.week)], |ui| {
                turned = quiet_button(ui, if is_open { t("접기", "Fold") } else { t("자세히", "Details") });
            });
            if turned {
                match is_open {
                    true => self.settings.usage_open.retain(|n| n != name),
                    false => self.settings.usage_open.push(name.to_string()),
                }
                self.save_settings();
            }
            if is_open {
                ui.add_space(6.0);
                used_details(ui, lang, usage, if cols.is_wide { cols.name } else { 0.0 });
                ui.add_space(6.0);
            }
        }
        thin_line(ui, 8.0);
    }

    /// Why there are no limits of Claude, and what helps.
    fn no_limits_yet(&self, ui: &mut egui::Ui, login: Login) {
        let lang = self.settings.language;
        let title = tr(lang, "한도를 아직 볼 수 없어요", "The limits cannot be shown yet");
        let asked = self.shared.lock().unwrap().asked;
        match asked {
            Asked::NotYet | Asked::Fine => {
                ui.label(RichText::new(tr(lang, "Claude Code에 한도를 물어보고 있어요", "Asking Claude Code for the limits")).size(13.0).color(hues().dim));
            }
            // The page already asks the person to log in.
            _ if login == Login::Out => {}
            Asked::NoCommand | Asked::NoLimits if login == Login::Missing => {
                let hint = tr(lang, "Claude Code를 설치하고 터미널에서 claude auth login으로 로그인하면 나와요", "Install Claude Code and log in with claude auth login in a terminal");
                account_help(ui, lang, title, hint, Help::Page("https://code.claude.com/docs/en/setup"));
            }
            Asked::NoCommand | Asked::NoLimits => {
                let hint = tr(
                    lang,
                    "Claude Code가 한도를 알려 주지 않았어요. 인터넷이 되는지, Pro나 Max 같은 구독으로 로그인했는지 확인해 주세요. 5분마다 다시 물어봐요",
                    "Claude Code told no limits. Check the network, and that you are logged in with a subscription such as Pro or Max. DotCrew asks again every 5 minutes",
                );
                account_help(ui, lang, title, hint, Help::Command("claude auth login"));
            }
            Asked::NoAnswer => {
                let hint = tr(
                    lang,
                    "Claude Code가 답하지 않았어요. 오래된 버전이면 업데이트해 주세요. 5분마다 다시 물어봐요",
                    "Claude Code did not answer. If it is an old version, update it. DotCrew asks again every 5 minutes",
                );
                account_help(ui, lang, title, hint, Help::Command("claude update"));
            }
        }
    }

    /// The person may also change Claude Code's settings by hand.
    fn check_link(&mut self, ui: &egui::Ui) {
        let now = ui.input(|i| i.time);
        if now >= self.next_link_check {
            self.next_link_check = now + 3.0;
            self.linked = claude_link::is_on();
        }
    }

    /// Versions up to 0.1.1 got the limits through Claude Code's status line.
    fn unlink(&mut self) {
        if self.shot_path.is_some() {
            return;
        }
        if self.linked {
            self.link_error = claude_link::set(false).err();
            self.linked = claude_link::is_on();
        }
        Limits::forget_claude();
    }

    fn link_trouble(&self) -> Option<String> {
        let text = tr(self.settings.language, "Claude Code 설정을 바꾸지 못했어요. 그대로 두었어요:", "Could not change the settings of Claude Code. They are as before:");
        self.link_error.as_ref().map(|e| format!("{text} {e}"))
    }

    /// The day as a picture, just as it is saved.
    fn day_part(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let lang = self.settings.language;
        let decor = self.decor();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let before = self.show_week;
            ui.selectable_value(&mut self.show_week, false, tr(lang, "오늘", "Today"));
            ui.selectable_value(&mut self.show_week, true, tr(lang, "최근 7일", "Last 7 days"));
            if self.show_week != before {
                self.day_saved = None;
            }
        });
        let now = (if self.show_week { self.week(snap) } else { self.day(snap) }, lang, self.settings.day_names, decor);
        // Whole minutes are enough: every new look at the sessions moves the seconds a little.
        let same = |a: &Day, b: &Day| {
            let short = |d: &Day| (d.date, d.week, d.done(), d.asked, (d.waited / 60.0) as u64, d.projects.iter().map(|p| (p.name.clone(), (p.secs / 60.0) as u64)).collect::<Vec<_>>());
            short(a) == short(b)
        };
        if self.day_shown.as_ref().is_none_or(|((d, l, n, s), _)| !same(d, &now.0) || (*l, *n, *s) != (now.1, now.2, now.3)) {
            let img = now.0.picture(lang, now.2, decor, |p| self.figure_of(p));
            let image = egui::ColorImage::from_rgba_unmultiplied([img.w, img.h], &img.rgba);
            let tex = ui.ctx().load_texture("day", image, egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)));
            self.day_shown = Some((now, tex));
        }
        let Some(((day, ..), tex)) = &self.day_shown else { return };
        let day = day.clone();
        let wide = ui.available_width().min(day::WIDE as f32);
        let picture = egui::Image::new((tex.id(), Vec2::new(wide, wide * (day.high() / day::WIDE) as f32))).corner_radius(10);
        ui.add_space(6.0);
        let numbers = fits_beside_day(ui.available_width()).then(|| self.week_numbers(snap));
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = NEXT_TO_DAY;
            ui.add(picture).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, format!("{}. {}", day.date_text(lang), day.headline(lang))));
            if let Some(numbers) = numbers {
                ui.vertical(|ui| {
                    section_title(ui, tr(lang, "최근 7일", "Last 7 days"));
                    for item in numbers {
                        number(ui, item);
                    }
                });
            }
        });
        ui.add_space(4.0);
        let mut names = self.settings.day_names;
        ui.horizontal(|ui| {
            if ui.button(tr(lang, "그림으로 저장", "Save as a picture")).clicked() {
                let saved = day::save(&day.picture(lang, names, decor, |p| self.figure_of(p)), &day);
                if let Ok(file) = &saved {
                    services::show_file(file);
                }
                self.day_saved = Some(saved);
            }
            ui.add_space(4.0);
            check(ui, &mut names, RichText::new(tr(lang, "프로젝트 이름 넣기", "With the project names")).color(hues().text));
            ui.add_space(4.0);
            match &self.day_saved {
                Some(Ok(file)) => drop(ui.label(RichText::new(file.to_string_lossy()).size(13.0).color(hues().faint))),
                Some(Err(e)) => drop(ui.label(RichText::new(format!("{} {e}", tr(lang, "저장하지 못했어요:", "Could not save it:"))).size(13.0).color(hues().err))),
                None => {}
            }
        });
        if names != self.settings.day_names {
            self.settings.day_names = names;
            self.save_settings();
        }
        ui.add_space(14.0);
    }

    /// What the last 7 days came to.
    fn week_numbers(&self, snap: &Snapshot) -> [(&'static str, String); 3] {
        let lang = self.settings.language;
        let week = snap.stats.week();
        [
            (tr(lang, "토큰", "Tokens"), fmt_tokens(week.tokens())),
            (tr(lang, "API 가격으로 셈하면", "At API prices"), cost_text(&week, lang)),
            (tr(lang, "세션", "Sessions"), snap.stats.sessions.to_string()),
        ]
    }

    pub fn stats_tab(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        self.day_part(ui, snap);
        let lang = self.settings.language;
        if self.settings.grows {
            ui.label(RichText::new(self.store.grown.text(lang)).size(13.0).color(hues().dim));
            ui.add_space(8.0);
        }
        let s = &snap.stats;
        if !fits_beside_day(ui.available_width()) {
            beside(ui, 3, |cols| {
                for (col, item) in cols.iter_mut().zip(self.week_numbers(snap)) {
                    number(col, item);
                }
            });
            ui.add_space(10.0);
        }
        beside(ui, 2, |cols| {
            card(&mut cols[0], |ui| {
                section_title(ui, tr(lang, "일별 토큰", "Daily tokens"));
                let max = s.days.iter().map(|d| d.1).max().unwrap_or(0).max(1);
                let h = 120.0;
                let w = ui.available_width();
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h + 20.0), Sense::hover());
                let n = s.days.len().max(1);
                let bw = rect.width() / n as f32;
                for (i, (label, v)) in s.days.iter().enumerate() {
                    let x = rect.left() + i as f32 * bw;
                    let bh = (*v as f32 / max as f32) * h;
                    let bar = egui::Rect::from_min_max(
                        egui::pos2(x + bw * 0.22, rect.top() + h - bh.max(2.0)),
                        egui::pos2(x + bw * 0.78, rect.top() + h),
                    );
                    let col = if i + 1 == n { hues().accent } else { hues().accent.linear_multiply(0.28) };
                    ui.painter().rect_filled(bar, CornerRadius::same(4), col);
                    ui.painter().text(
                        egui::pos2(x + bw / 2.0, rect.top() + h + 10.0),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(13.0),
                        hues().faint,
                    );
                }
            });
            card(&mut cols[1], |ui| {
                section_title(ui, tr(lang, "활성 시간대 (7일)", "Active hours (7 days)"));
                let max = *s.hours.iter().max().unwrap_or(&0);
                let w = ui.available_width();
                let cw = w / 12.0;
                let cell = cw.min(40.0);
                for rowi in 0..2 {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, cell), Sense::hover());
                    for c in 0..12 {
                        let hr = rowi * 12 + c;
                        let v = s.hours[hr];
                        let a = if max == 0 { 0.0 } else { v as f32 / max as f32 };
                        let r = egui::Rect::from_min_size(
                            egui::pos2(rect.left() + c as f32 * cw + 2.0, rect.top() + 2.0),
                            Vec2::new(cw - 4.0, cell - 4.0),
                        );
                        let col = if v == 0 { hues().track } else { hues().accent.linear_multiply(0.12 + 0.88 * a) };
                        ui.painter().rect_filled(r, CornerRadius::same(5), col);
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            hr.to_string(),
                            FontId::proportional(13.0),
                            if a > 0.42 { hues().bg } else { hues().dim },
                        );
                    }
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new(tr(lang, "숫자는 시각(0–23시), 밝을수록 활동이 많아요", "Hours 0–23; brighter means more activity"))
                        .color(hues().faint)
                        .size(13.0),
                );
            });
        });
        ui.add_space(10.0);
        card(ui, |ui| {
            section_title(ui, tr(lang, "프로젝트 (7일)", "Projects (7 days)"));
            if s.projects.is_empty() {
                ui.label(RichText::new(tr(lang, "아직 데이터 없음", "No data yet")).color(hues().dim));
            }
            let max = s.projects.first().map(|p| p.spent.tokens()).unwrap_or(1).max(1);
            for p in s.projects.iter().take(12) {
                let figure = crew::figure(self.figure_of(&p.name));
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    figure.paint(ui.painter(), rect, crate::crew::Pose::Sit, hues().bg);
                    ui.allocate_ui_with_layout(Vec2::new(190.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.set_min_width(190.0);
                        ui.add(egui::Label::new(RichText::new(&p.name).size(14.0)).truncate());
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_sized([84.0, 20.0], egui::Label::new(RichText::new(cost_text(&p.spent, lang)).color(hues().dim).size(13.0)));
                        ui.add_sized([64.0, 20.0], egui::Label::new(RichText::new(fmt_tokens(p.spent.tokens())).size(13.0)));
                        ui.add_sized(
                            [60.0, 20.0],
                            egui::Label::new(RichText::new(format!("{} {}", p.sessions, tr(lang, "세션", "sess."))).color(hues().faint).size(13.0)),
                        );
                        ui.vertical(|ui| {
                            ui.add_space(6.0);
                            progress_bar(ui, p.spent.tokens() as f32 / max as f32, hues().accent, 8.0);
                        });
                    });
                });
            }
        });
    }

    pub fn tools_tab(&mut self, ui: &mut egui::Ui, m: &Metrics) {
        let lang = self.settings.language;
        card(ui, |ui| {
            section_title(ui, tr(lang, "시스템 지표", "System metrics"));
            if m.mem_total == 0 {
                ui.label(RichText::new(tr(lang, "시스템 지표 로딩 중...", "Loading system metrics...")).color(hues().dim));
                return;
            }
            let gb = |b: u64| b as f64 / 1024f64.powi(3);
            let mp = m.mem_used as f64 / m.mem_total as f64;
            beside(ui, 3, |cols| {
                cols[0].label(RichText::new(format!("CPU · {} cores", m.cores)).color(hues().dim).size(13.0));
                cols[0].label(RichText::new(format!("{:.0}%", m.cpu)).font(bold(20.0)));
                progress_bar(&mut cols[0], m.cpu / 100.0, load_color(m.cpu as f64), 7.0);
                cols[1].label(RichText::new(tr(lang, "메모리", "Memory")).color(hues().dim).size(13.0));
                cols[1].label(RichText::new(format!("{:.1} / {:.0} GB", gb(m.mem_used), gb(m.mem_total))).font(bold(20.0)));
                progress_bar(&mut cols[1], mp as f32, load_color(mp * 100.0), 7.0);
                cols[2].label(RichText::new(tr(lang, "에이전트 프로세스", "Agent processes")).color(hues().dim).size(13.0));
                cols[2].label(RichText::new(format!("{} · {:.0}%", m.agent_procs, m.agent_cpu)).font(bold(20.0)));
                cols[2].label(RichText::new(format!("{:.0} MB", m.agent_mem as f64 / 1048576.0)).color(hues().faint).size(13.0));
            });
        });
        ui.add_space(10.0);
        let mut save = false;
        let mut copy: Option<String> = None;
        let mut clear = false;
        let mut note_changed = false;
        beside(ui, 2, |cols| {
            card(&mut cols[0], |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(26.0);
                    section_title(ui, tr(lang, "클립보드 히스토리", "Clipboard history"));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let on = self.settings.clipboard_enabled;
                        if quiet_button(ui, if on { tr(lang, "끄기", "Turn off") } else { tr(lang, "켜기", "Turn on") }) {
                            self.settings.clipboard_enabled = !on;
                            save = true;
                        }
                    });
                });
                if !self.settings.clipboard_enabled {
                    ui.label(RichText::new(tr(lang, "클립보드 히스토리가 꺼져 있습니다", "Clipboard history is off")).color(hues().dim));
                    ui.label(RichText::new(tr(lang, "기능을 켜야 복사한 텍스트가 여기에 저장됩니다", "Turn it on to save copied text here")).color(hues().faint).size(13.0));
                } else {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "복사한 글을 암호화하지 않고 저장해요. 비밀번호 관리 앱이 숨긴 것은 빼지만, 직접 복사한 비밀번호는 남아요",
                            "Copied text is saved without encryption. What a password manager hides is left out, but not a password that you copy by hand",
                        ))
                        .color(hues().warn)
                        .size(13.0),
                    );
                    if self.store.clipboard.is_empty() {
                        ui.label(RichText::new(tr(lang, "복사한 텍스트가 여기에 표시됩니다", "Copied text will appear here")).color(hues().dim));
                    }
                    egui::ScrollArea::vertical().id_salt("clips").max_height(220.0).show(ui, |ui| {
                        for e in self.store.clipboard.iter() {
                            let short: String = e.text.chars().take(80).collect::<String>().replace('\n', " ⏎ ");
                            if ui
                                .add(egui::Button::new(RichText::new(short).size(13.0)).fill(hues().card_hi))
                                .on_hover_text(tr(lang, "클릭해서 다시 복사", "Click to copy again"))
                                .clicked()
                            {
                                copy = Some(e.text.clone());
                            }
                        }
                    });
                }
                // Also with the history turned off: what was saved before is still there.
                if !self.store.clipboard.is_empty() {
                    if self.confirm_clear {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr(lang, "모든 클립보드 히스토리를 삭제할까요?", "Delete all clipboard history?")).color(hues().warn));
                            if ui.button(tr(lang, "삭제", "Delete")).clicked() {
                                clear = true;
                            }
                            if ui.button(tr(lang, "취소", "Cancel")).clicked() {
                                self.confirm_clear = false;
                            }
                        });
                    } else if ui.small_button(tr(lang, "전체 삭제", "Clear all")).clicked() {
                        self.confirm_clear = true;
                    }
                }
            });
            card(&mut cols[1], |ui| {
                // As high as the title next to it.
                ui.horizontal(|ui| {
                    ui.set_min_height(24.0);
                    section_title(ui, tr(lang, "빠른 메모", "Quick note"));
                });
                let r = ui.add(
                    egui::TextEdit::multiline(&mut self.store.note)
                        .desired_rows(11)
                        .desired_width(f32::INFINITY)
                        .hint_text(tr(lang, "떠오른 생각을 적어 두세요…", "Jot something down…")),
                );
                note_changed = r.changed();
            });
        });
        if save {
            self.save_settings();
        }
        if let Some(c) = copy {
            self.last_clip = c.clone();
            services::copy_text(&c);
        }
        if clear {
            self.store.clipboard.clear();
            self.store.save();
            self.confirm_clear = false;
        }
        if note_changed {
            self.note_dirty_at = Some(Instant::now());
        }
    }

    /// Which version this is, and a button for those who do not want to wait for the question of the day.
    fn version_row(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        let check = self.shared.lock().unwrap().check;
        let found = self.update();
        let sub = match (&found, check) {
            (_, Check::Asking) => tr(lang, "새 버전이 있는지 확인하는 중이에요", "Looking for a new version").into(),
            (_, Check::Failed) => tr(lang, "확인하지 못했어요. 인터넷 연결을 확인하고 다시 눌러 주세요", "Could not ask GitHub. Check your internet connection and try again").into(),
            (Some(update), _) if lang == Lang::Ko => format!("{} 버전이 나왔어요", update.name()),
            (Some(update), _) => format!("Version {} is out", update.name()),
            (None, Check::Newest(at)) => newest_text(at, lang),
            (None, Check::Rest) if self.settings.look_for_updates => tr(lang, "하루에 한 번 저절로 확인해요", "Looks for a new version once a day").into(),
            (None, Check::Rest) => tr(lang, "저절로 확인하지 않아요. 누를 때만 확인해요", "Does not look by itself, only when you click").into(),
        };
        let is_busy = check == Check::Asking || self.install.lock().unwrap().is_busy();
        let is_open = self.update_open || *self.install.lock().unwrap() != crate::install::Step::Rest;
        let (mut look, mut open, mut changed) = (false, false, false);
        group(ui, tr(lang, "버전", "Version"), |ui| {
            row(ui, concat!("DotCrew ", env!("CARGO_PKG_VERSION")), &sub, |ui| {
                ui.add_enabled_ui(!is_busy, |ui| match &found {
                    // Its button stands right above.
                    Some(update) if is_open && update.offer.is_some() => {}
                    Some(update) if check != Check::Failed && check != Check::Asking => {
                        let label = if update.offer.is_some() { tr(lang, "업데이트", "Update") } else { tr(lang, "받으러 가기", "Get it") };
                        open = ui.button(label).clicked();
                    }
                    _ => look = ui.button(tr(lang, "업데이트 확인", "Check for updates")).clicked(),
                });
                false
            });
            changed = switch(ui, &mut self.settings.look_for_updates, tr(lang, "새 버전 알려 주기", "Tell me about new versions"), tr(
                lang,
                "GitHub에 물어보기만 하고, 기록이나 사용량은 보내지 않아요",
                "Only asks GitHub, and sends nothing about your work",
            ));
        });
        if changed {
            self.save_settings();
        }
        if look {
            self.look_for_update();
        }
        if let Some(update) = found.filter(|_| open) {
            crate::updates::open(&update.opens());
        }
    }

    /// Choose the colours, from a small chat in each of them.
    fn theme_picker(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        let now = self.settings.theme;
        let mut picked = None;
        group(ui, tr(lang, "색상 테마", "Colors"), |ui| {
            ui.label(RichText::new(tr(lang, here("창과 메뉴 막대 카드의 색이 바뀝니다", "창과 작업 표시줄 카드의 색이 바뀝니다"), here("Changes the window and the menu bar card", "Changes the window and the taskbar card"))).color(hues().faint).size(13.0));
            ui.add_space(6.0);
            const GAP: f32 = 8.0;
            let many = Theme::ALL.len() as f32;
            let width = ((ui.available_width() - (many - 1.0) * GAP) / many).floor();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for theme in Theme::ALL {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 104.0), Sense::click());
                    let p = ui.painter();
                    if theme == now {
                        p.rect_filled(rect, 12.0, hues().selected);
                    } else if resp.hovered() {
                        p.rect_filled(rect, 12.0, hues().card_hi);
                    }
                    let page = egui::Rect::from_min_max(rect.min + Vec2::splat(8.0), rect.max - Vec2::new(8.0, 28.0));
                    small_chat(p, page, theme.hues());
                    let color = if theme == now { hues().text } else { hues().dim };
                    p.text(rect.center_bottom() - Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, theme.name(lang), FontId::proportional(13.0), color);
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, theme == now, theme.name(lang)));
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        picked = Some(theme);
                    }
                }
            });
        });
        if let Some(theme) = picked.filter(|t| *t != now) {
            self.settings.theme = theme;
            self.save_settings();
            wear(ui.ctx(), theme);
            self.art.clear();
        }
    }

    /// Choose the character used for the menu bar, the Dock icon and the logo.
    fn pixel_picker(&mut self, ui: &mut egui::Ui) {
        let ko = self.ko();
        let lang = self.settings.language;
        let tiles: Vec<_> = Pixel::ALL.iter().map(|p| (*p, self.art(ui.ctx(), ArtKey::Tile(*p)))).collect();
        let now = self.settings.pixel;
        let samples = [
            (tr(lang, "2개 작업 중", "2 working"), Counts { working: 2, ..Default::default() }),
            (tr(lang, "1개 작업, 2개 잠", "1 working, 2 asleep"), Counts { working: 1, sleeping: 2, ..Default::default() }),
            (tr(lang, "1개는 내 차례", "1 is your turn"), Counts { waiting: 1, working: 2, sleeping: 2 }),
        ];
        let styles = [
            (Lights::Inside, tr(lang, "픽셀 안에 켜짐", "Lights inside")),
            (Lights::Beside, tr(lang, "픽셀 옆에 켜짐", "Lights beside")),
        ]
        // The icon in the Windows taskbar is square, without room for lights next to the character.
        .into_iter()
        .filter(|(l, _)| !(cfg!(windows) && *l == Lights::Beside))
        .map(|(l, name)| {
            (l, name, samples.map(|(label, c)| (label, self.art(ui.ctx(), ArtKey::MenuBar(now, l, c)), c.waiting)))
        })
        .collect::<Vec<_>>();
        let now_time = ui.input(|i| i.time);
        let glitter = [
            (tr(lang, "쉬는 중", "Resting"), 0, 0),
            (tr(lang, "1개 작업 중", "1 working"), 1, 0),
            (tr(lang, "4개 작업, 1개 내 차례", "4 working, 1 your turn"), 4, 1),
        ]
        .map(|(label, working, waiting)| {
            let frame = (working > 0).then(|| (now_time / pixels::speed(working)) as usize % pixels::FRAMES);
            (label, self.art(ui.ctx(), ArtKey::Glitter(now, working > 0, frame)), waiting)
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(75));
        let mut lights = self.settings.lights;
        let mut picked = None;
        group(ui, tr(lang, "픽셀", "Pixel"), |ui| {
            ui.label(RichText::new(tr(lang, here("메뉴 막대, Dock 아이콘, 로고가 고른 픽셀로 바뀝니다", "작업 표시줄 아이콘과 로고가 고른 픽셀로 바뀝니다"), here("Changes the menu bar, the Dock icon and the logo", "Changes the taskbar icons and the logo"))).color(hues().faint).size(13.0));
            ui.add_space(6.0);
            // Even rows, also in a narrow window.
            let many = if ui.available_width() >= 480.0 { 6 } else { 4 };
            let width = ((ui.available_width() - (many - 1) as f32 * 6.0) / many as f32).floor();
            egui::Grid::new("pixels").spacing([6.0, 6.0]).show(ui, |ui| {
                for (i, (p, tex)) in tiles.into_iter().enumerate() {
                    if i > 0 && i % many == 0 {
                        ui.end_row();
                    }
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 84.0), egui::Sense::click());
                    let painter = ui.painter();
                    if p == now {
                        painter.rect_filled(rect, 12, hues().selected);
                    } else if resp.hovered() {
                        painter.rect_filled(rect, 12, hues().card_hi);
                    }
                    let image = egui::Rect::from_center_size(rect.center() - egui::vec2(0.0, 9.0), egui::Vec2::splat(48.0));
                    egui::Image::new(tex).paint_at(ui, image);
                    let color = if p == now { hues().text } else { hues().dim };
                    painter.text(rect.center_bottom() - egui::vec2(0.0, 12.0), egui::Align2::CENTER_CENTER, p.name(ko), egui::FontId::proportional(13.0), color);
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, p == now, p.name(ko)));
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        picked = Some(p);
                    }
                }
            });
        });
        group(ui, tr(lang, here("메뉴 막대 표시", "작업 표시줄 표시"), here("Menu bar style", "Taskbar style")), |ui| {
            ui.horizontal(|ui| {
                for (color, name) in [
                    (WORKING, tr(lang, "작업 중", "Working")),
                    (SLEEPING, tr(lang, "잠자는 중", "Sleeping")),
                    (WAITING, tr(lang, "내 차례", "Your turn")),
                ] {
                    let (r, _) = ui.allocate_exact_size(egui::Vec2::splat(9.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 2, color);
                    ui.label(RichText::new(name).size(13.0).color(hues().faint));
                    ui.add_space(10.0);
                }
            });
            ui.add_space(4.0);
            // In a narrow window the words show under the pointer.
            let has_words = ui.available_width() >= 590.0;
            egui::Grid::new("lights").spacing([22.0, 8.0]).show(ui, |ui| {
                let last = (Lights::Glitter, tr(lang, "항상 색, 작업하면 반짝임", "Own colors, glitters at work"), glitter);
                for (l, name, samples) in styles.into_iter().chain([last]) {
                    ui.radio_value(&mut lights, l, name);
                    for (label, tex, waiting) in samples {
                        ui.horizontal(|ui| {
                            ui.add(egui::Image::new(tex).fit_to_exact_size(tex.size / 2.0));
                            if waiting > 0 {
                                ui.label(RichText::new(waiting.to_string()).size(13.0));
                            }
                            if has_words {
                                ui.label(RichText::new(label).size(13.0).color(hues().faint));
                            }
                        }).response.on_hover_text(label);
                    }
                    ui.end_row();
                }
            });
        });
        if lights != self.settings.lights {
            self.settings.lights = lights;
            self.save_settings();
        }
        if let Some(p) = picked.filter(|p| *p != now) {
            self.settings.pixel = p;
            self.save_settings();
            if self.shot_path.is_none() {
                crate::menubar::set_dock_icon(p);
            }
        }
    }

    /// The kinds of settings at the left, and those of the chosen kind next to them. Only these scroll.
    pub fn settings_tab(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        self.check_settings(ui);
        let whole = ui.available_rect_before_wrap();
        let (list, gap) = if whole.width() < 560.0 { (118.0, 18.0) } else { (156.0, 34.0) };
        let page = crate::ui::middle(whole, [SETTINGS_SIDE; 2], crate::ui::PAGE);
        let at = egui::Rect::from_min_size(page.min + Vec2::new(0.0, 14.0), Vec2::new(list, page.height() - 14.0));
        self.settings_list(&mut ui.new_child(egui::UiBuilder::new().max_rect(at).layout(Layout::top_down(Align::Min))));
        // Up to the edge of the window, so that it can be scrolled next to the page as well.
        let room = egui::Rect::from_min_max(egui::pos2(at.right() + gap, whole.top()), whole.max);
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(room).layout(Layout::top_down(Align::Min)));
        // Each kind begins at its top.
        let mut area = egui::ScrollArea::vertical().id_salt(("settings", self.kind)).auto_shrink([false, false]);
        if let Some(y) = std::env::var("DOTCREW_SCROLL").ok().filter(|_| cfg!(debug_assertions)).and_then(|y| y.parse().ok()) {
            area = area.vertical_scroll_offset(y);
        }
        area.show(ui, |ui| {
            // The rows light up a little beyond their ends.
            Frame::NONE.inner_margin(Margin { left: 8, right: 0, top: 14, bottom: 8 }).show(ui, |ui| {
                ui.set_width((page.right() - at.right() - gap - 8.0).min(640.0));
                self.settings_of(ui, snap);
            });
        });
    }

    fn check_settings(&mut self, ui: &egui::Ui) {
        // The person may switch notifications on or off in System Settings while this page is open.
        let now = ui.input(|i| i.time);
        if now >= self.next_access_check {
            self.next_access_check = now + 2.0;
            notify::refresh();
            // Somebody took the hook out of Claude Code's settings by hand.
            if self.settings.answer_here && self.shot_path.is_none() && !claude_link::is_asking() {
                self.settings.answer_here = false;
                self.save_settings();
            }
            if self.settings.send_tasks && self.shot_path.is_none() && !crate::send::is_on() {
                self.settings.send_tasks = false;
                self.save_settings();
            }
            if self.settings.answer_codex && self.shot_path.is_none() {
                self.codex_trusted = codex_link::is_trusted();
                if !codex_link::is_on() {
                    self.settings.answer_codex = false;
                    self.save_settings();
                }
            }
        }
        self.check_link(ui);
    }

    /// Whether something in there does not work or waits for the person.
    fn needs_care(&self, kind: Kind) -> bool {
        match kind {
            Kind::Look => false,
            Kind::List => self.link_error.is_some(),
            Kind::Chat => self.ask_error.is_some() || self.send_error.is_some() || self.codex_error.is_some() || self.keys.is_taken() || self.settings.answer_codex && self.settings.watch_codex && !self.codex_trusted,
            Kind::Tell => notify::blocked(),
            Kind::App => self.update().is_some(),
        }
    }

    fn settings_list(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        for kind in Kind::ALL {
            let name = kind.name(self.settings.language);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
            let is_here = kind == self.kind;
            if is_here || resp.hovered() || resp.has_focus() {
                ui.painter().rect_filled(rect, 8.0, if is_here { hues().selected } else { hues().card_hi });
            }
            let (font, color) = if is_here { (bold(14.0), hues().text) } else { (FontId::proportional(14.0), hues().dim) };
            ui.painter().text(rect.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, name, font, color);
            if self.needs_care(kind) {
                let dot = egui::Rect::from_center_size(rect.right_center() - Vec2::new(12.0, 0.0), Vec2::splat(7.0));
                ui.painter().rect_filled(dot, 1.0, hues().warn);
            }
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, is_here, name));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.kind = kind;
            }
        }
    }

    fn settings_of(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let limits_before = self.settings.claude_limits;
        let asks_before = self.settings.answer_here;
        let send_before = self.settings.send_tasks;
        let codex_before = self.settings.answer_codex;
        let login_before = self.settings.launch_at_login;
        let changed;
        match self.kind {
            Kind::Look => {
                self.theme_picker(ui);
                self.pixel_picker(ui);
                changed = self.room_settings(ui);
            }
            Kind::List => changed = self.list_settings(ui),
            Kind::Chat => changed = self.chat_settings(ui),
            Kind::Tell => changed = self.tell_settings(ui, snap),
            Kind::App => {
                self.version_row(ui);
                changed = self.app_settings(ui);
            }
        }
        if limits_before && !self.settings.claude_limits {
            self.unlink();
        }
        let answer_here = self.settings.answer_here;
        if answer_here != asks_before {
            self.settings.answer_here = asks_before;
            self.set_answer_here(answer_here);
        }
        // Without Codex in the list its questions would be nowhere.
        let answer_codex = self.settings.answer_codex && self.settings.watch_codex;
        if answer_codex != codex_before {
            self.settings.answer_codex = codex_before;
            self.set_answer_codex(answer_codex);
        }
        let send_tasks = self.settings.send_tasks;
        if send_tasks != send_before {
            self.settings.send_tasks = send_before;
            self.set_send_tasks(send_tasks);
        }
        if self.settings.launch_at_login != login_before {
            services::set_launch_at_login(self.settings.launch_at_login);
        }
        if changed {
            self.save_settings();
        }
    }

    fn room_settings(&mut self, ui: &mut egui::Ui) -> bool {
        let lang = self.settings.language;
        let s = &mut self.settings;
        let mut changed = false;
        group(ui, tr(lang, "난롯가 방", "The room"), |ui| {
            changed |= switch(ui, &mut s.show_room, tr(lang, "목록 위에 방 보기", "Show it above the list"), "");
            if s.show_room {

                under(ui, |ui| {
                    changed |= switch(ui, &mut s.seasons, tr(lang, "계절 꾸미기", "Seasons"), tr(lang, "창밖에 눈이 오고 꽃잎이 날려요", "Snow, petals and leaves outside the window"));
                    changed |= switch(ui, &mut s.grows, tr(lang, "함께 크는 방", "The room grows"), tr(lang, "일을 끝낼수록 화분, 선반, 고양이가 생겨요", "Finished work brings plants, a shelf and a cat"));
                });
            }
        });
        changed
    }

    fn list_settings(&mut self, ui: &mut egui::Ui) -> bool {
        let lang = self.settings.language;
        let trouble = self.link_trouble();
        let openers = self.openers.clone();
        let has_wsl = self.has_wsl;
        let s = &mut self.settings;
        let mut changed = false;
        group(ui, tr(lang, "무엇을 볼까요", "What to show"), |ui| {
            changed |= switch(ui, &mut s.watch_codex, tr(lang, "Codex도 함께 보기", "Watch Codex too"), "");
            if has_wsl {
                changed |= switch(ui, &mut s.watch_wsl, tr(lang, "WSL 안의 세션도 보기", "Watch sessions in WSL too"), tr(lang, "잠든 Linux는 깨우지 않아요", "A Linux that sleeps is not woken up"));
            }
            changed |= switch(ui, &mut s.show_resting, tr(lang, "쉬는 세션도 보기", "Show resting sessions"), "");
            changed |= switch(ui, &mut s.keep_finished, tr(lang, "끝난 일은 확인할 때까지 표시", "Mark finished work until I have looked"), "");
            changed |= switch(ui, &mut s.claude_limits, tr(lang, "Claude 한도 보기", "Show Claude's limits"), tr(lang, "Claude Code에 가끔 물어봐요. 토큰은 쓰지 않아요", "Asks Claude Code now and then. Uses no tokens"));
            if let Some(e) = &trouble {
                note(ui, e, hues().err);
            }
        });
        group(ui, tr(lang, "순서와 열기", "Order and opening"), |ui| {
            changed |= row(ui, tr(lang, "순서", "Order"), "", |ui| {
                let b = choice(ui, &mut s.list_style, ListStyle::Grouped, tr(lang, "프로젝트끼리", "By project"));
                let a = choice(ui, &mut s.list_style, ListStyle::Flat, tr(lang, "최근 순서", "Newest first"));
                a || b
            });
            changed |= row(ui, tr(lang, "프로젝트를 열 앱", "Open projects in"), "", |ui| {
                let mut c = false;
                egui::ComboBox::from_id_salt("opener").selected_text(opener_name(&s.opener)).show_ui(ui, |ui| {
                    for (id, name) in &openers {
                        c |= ui.selectable_value(&mut s.opener, id.to_string(), *name).changed();
                    }
                });
                c
            });
        });
        changed
    }

    fn chat_settings(&mut self, ui: &mut egui::Ui) -> bool {
        let lang = self.settings.language;
        let ask_error = self.ask_error_text();
        let send_error = self.send_error_text();
        let codex_error = self.codex_error.as_ref().map(|e| format!("{} {e}", self.t("Codex 설정을 바꾸지 못했어요. 그대로 두었어요:", "Could not change the settings of Codex. They are as before:")));
        let codex_waits = self.settings.answer_codex && !self.codex_trusted;
        let has_codex = self.settings.answer_codex || codex_link::is_there();
        let key_taken = self.keys.is_taken();
        let s = &mut self.settings;
        let mut changed = false;
        group(ui, tr(lang, "내 차례일 때", "When it is my turn"), |ui| {
            changed |= switch(ui, &mut s.answer_here, guide::answer_here_name(lang), tr(lang, "Claude Code의 허락, 질문, 계획에 카드와 창에서 답해요", "Permissions, questions and plans of Claude Code"));
            if s.answer_here {
                note(ui, guide::answer_here_warning(lang), hues().warn);
            }
            if let Some(e) = &ask_error {
                note(ui, e, hues().err);
            }
            if has_codex && s.watch_codex {
                changed |= told(
                    ui,
                    &mut s.answer_codex,
                    tr(lang, "Codex도 여기서 허락하기", "Allow for Codex here as well"),
                    tr(lang, "다른 일을 하는 동안 물으면 여기에 떠요", "When it asks while you do something else"),
                    tr(lang, "Codex 창을 보고 있거나 그 창으로 돌아가면 원래대로 거기서 물어요", "When you look at Codex or go back to it, it asks there as before"),
                );
            }
            if codex_waits && s.watch_codex {
                note(ui, tr(
                    lang,
                    "한 가지가 남았어요. Codex를 새로 열고, Review hooks에서 DotCrew 훅을 믿는다고(Trust) 해 주세요. ChatGPT 앱에서는 설정의 Hooks에 있어요. 그 전에는 원래대로 Codex에서 물어요.",
                    "One step is left: start Codex again and trust the DotCrew hook under \"Review hooks\". In the ChatGPT app it is in the settings under Hooks. Until then Codex asks as before.",
                ), hues().warn);
            }
            if s.answer_codex && s.watch_codex {
                note(ui, tr(
                    lang,
                    "~/.codex/hooks.json에 훅 하나를 넣고, 끄면 빼요. Codex가 스스로 검토하게 해 두었다면 사람에게 묻지 않으니 여기에도 안 나와요.",
                    "Adds one hook to ~/.codex/hooks.json and removes it when you switch this off. If Codex reviews requests by itself, it asks nobody, and nothing shows up here either.",
                ), hues().faint);
            }
            if let Some(e) = &codex_error {
                note(ui, e, hues().err);
            }
            changed |= told(
                ui,
                &mut s.open_chat,
                tr(lang, "알림과 카드에서 대화 열기", "Open the chat from notifications and the card"),
                tr(lang, "끄면 프로젝트나 터미널을 열어요", "Off: they open the project or the terminal"),
                tr(lang, "여기서 답할 수 없는 질문은 언제나 물어본 곳으로 가요", "Questions that cannot be answered here always lead to where they were asked"),
            );
            changed |= told(
                ui,
                &mut s.go_to_terminal,
                tr(lang, "기다리는 터미널로 가기", "Go to the waiting terminal"),
                tr(lang, "끄면 프로젝트를 열어요", "Off: it opens the project"),
                tr(
                    lang,
                    here("Terminal과 iTerm은 물어보는 바로 그 탭이, 다른 앱은 앱만 앞으로 와요. macOS가 한 번 허락을 물어요", "물어보는 창이 앞으로 와요"),
                    here("Terminal and iTerm show the very tab that asks, others just come to the front. macOS asks once whether it may", "The window that asks comes to the front"),
                ),
            );
            changed |= row(ui, tr(lang, "카드 여는 단축키", "Key for the card"), tr(lang, "한 번 더 누르면 기다리는 세션으로 가요", "Press it again to go to whoever waits"), |ui| {
                let mut c = false;
                egui::ComboBox::from_id_salt("shortcut").selected_text(s.shortcut.name(lang)).show_ui(ui, |ui| {
                    for k in Shortcut::ALL {
                        c |= ui.selectable_value(&mut s.shortcut, k, k.name(lang)).changed();
                    }
                });
                c
            });
            if key_taken {
                note(ui, guide::key_taken(lang), hues().warn);
            }
        });
        group(ui, tr(lang, "할 말 보내기", "Sending"), |ui| {
            changed |= switch(ui, &mut s.send_tasks, crate::guide::send_tasks_name(lang), tr(lang, "대화를 열고 적으면 그 Claude Code 세션이 시작해요", "Open a chat, and that Claude Code session does what you write"));
            if s.send_tasks {
                note(ui, tr(
                    lang,
                    "이미 열려 있는 세션은 그 세션에 /reload-plugins를 한 번 입력하거나 다시 열어 주세요. Claude Code 2.1.287부터 돼요.",
                    "In sessions that are open already, enter /reload-plugins once, or open them again. Needs Claude Code 2.1.287 or newer.",
                ), hues().warn);
                note(ui, crate::guide::send_tasks_warning(lang), hues().faint);
            }
            if let Some(e) = &send_error {
                note(ui, e, hues().err);
            }
            if s.send_tasks {
                under(ui, |ui| {
                    changed |= told(
                        ui,
                        &mut s.guesses,
                        tr(lang, "다음에 할 말 제안하기", "Suggest what to say next"),
                        tr(lang, "빈 칸에 흐리게 떠요. 한 번에 토큰을 조금 써요", "Shows dimly in the empty field. Each uses a few tokens"),
                        tr(lang, "Tab을 누르면 들어가요. 대화를 보고 있을 때만 만들어요", "Tab takes it. Only made while you look at the chat"),
                    );
                });
            }
        });
        group(ui, tr(lang, "대화 화면", "The chat"), |ui| {
            changed |= told(
                ui,
                &mut s.chats_beside,
                tr(lang, "새 대화를 DotCrew 안에서 열기", "Run new chats inside DotCrew"),
                tr(lang, "DotCrew를 종료하면 함께 꺼지고, 이어서 하기로 다시 열어요", "They stop when DotCrew quits, and Go on opens them again"),
                tr(lang, "대화 옆 터미널에서 켜져요. 업데이트할 때도 함께 꺼져요. 이 설정을 끄면 쓰던 터미널 창이 열려요", "They run in the terminal beside the chat, and also stop for an update. Switch this off to use a terminal window of its own"),
            );
            changed |= switch(ui, &mut s.links_beside, tr(lang, "대화의 링크를 옆에 열기", "Open links beside the chat"), tr(
                lang,
                here("⌘를 누른 채 누르면 쓰던 브라우저로 열려요", "Ctrl을 누른 채 누르면 쓰던 브라우저로 열려요"),
                here("Hold ⌘ to open one in your own browser", "Hold Ctrl to open one in your own browser"),
            ));
        });
        changed
    }

    fn app_settings(&mut self, ui: &mut egui::Ui) -> bool {
        let lang = self.settings.language;
        let s = &mut self.settings;
        let (mut changed, mut show_guide) = (false, false);
        group(ui, tr(lang, "켜고 끄기", "Starting and quitting"), |ui| {
            changed |= switch(ui, &mut s.launch_at_login, tr(lang, "로그인하면 바로 시작", "Start at login"), "");
            changed |= told(
                ui,
                &mut s.show_in_menu_bar,
                tr(lang, here("메뉴 막대에 두기", "작업 표시줄에 두기"), here("Keep in the menu bar", "Keep in the taskbar")),
                tr(lang, "창을 닫아도 계속 지켜봐요", "Goes on watching after you close the window"),
                tr(
                    lang,
                    here("⌘Q를 눌러도 계속 지켜봐요. 끌 때는 메뉴 막대 아이콘을 누르고 종료를 눌러요", "시계 옆 아이콘이 안 보이면 ^ 안에 있으니 밖으로 끌어다 놓으세요. 끌 때는 오른쪽 클릭하고 종료를 눌러요"),
                    here("Also after ⌘Q. To quit, click the menu bar icon, then Quit", "If the icon is not next to the clock, drag it out from behind the ^. To quit, right-click it, then Quit"),
                ),
            );
            changed |= row(ui, tr(lang, here("Mac 재우지 않기", "PC 재우지 않기"), here("Keep the Mac awake", "Keep the PC awake")), "", |ui| {
                let mut c = false;
                let label = |m: KeepAwakeMode| match m {
                    KeepAwakeMode::Off => tr(lang, "안 함", "Never"),
                    KeepAwakeMode::DuringSessions => tr(lang, "작업하는 동안", "While agents work"),
                    KeepAwakeMode::Always => tr(lang, "항상", "Always"),
                };
                egui::ComboBox::from_id_salt("awake").selected_text(label(s.keep_awake)).show_ui(ui, |ui| {
                    for m in [KeepAwakeMode::Off, KeepAwakeMode::DuringSessions, KeepAwakeMode::Always] {
                        c |= ui.selectable_value(&mut s.keep_awake, m, label(m)).changed();
                    }
                });
                c
            });
        });
        group(ui, tr(lang, "언어와 안내", "Language and help"), |ui| {
            changed |= row(ui, tr(lang, "언어", "Language"), "", |ui| {
                let a = choice(ui, &mut s.language, Lang::En, "English");
                let b = choice(ui, &mut s.language, Lang::Ko, "한국어");
                a || b
            });
            row(ui, tr(lang, "처음 안내", "First steps"), "", |ui| {
                show_guide = quiet_button(ui, tr(lang, "다시 보기", "Show me again"));
                false
            });
            ui.add_space(10.0);
            note(ui, tr(
                lang,
                here("에이전트가 이 Mac에 남기는 기록을 읽고, 어디로도 보내지 않아요.", "에이전트가 이 PC에 남기는 기록을 읽고, 어디로도 보내지 않아요."),
                here("Reads what the agents write down on this Mac, and sends nothing anywhere.", "Reads what the agents write down on this PC, and sends nothing anywhere."),
            ), hues().faint);
        });
        if show_guide {
            self.show_guide();
        }
        changed
    }

    fn tell_settings(&mut self, ui: &mut egui::Ui, snap: &Snapshot) -> bool {
        let lang = self.settings.language;
        let hush = self.store.hush;
        let mut set_hush = None;
        let projects = projects(&self.settings, snap);
        let s = &mut self.settings;
        let mut changed = false;
        if notify::blocked() {
            ui.label(RichText::new(tr(lang, here("macOS에서 DotCrew 알림이 꺼져 있어요", "Windows에서 DotCrew 알림이 꺼져 있어요"), here("DotCrew notifications are turned off in macOS", "DotCrew notifications are turned off in Windows"))).color(hues().warn));
            if ui.button(tr(lang, here("시스템 설정에서 켜기", "Windows 설정에서 켜기"), here("Turn on in System Settings", "Turn on in the Windows settings"))).clicked() {
                notify::open_system_settings();
            }
            ui.add_space(14.0);
        }
        group(ui, tr(lang, "언제 알릴까요", "When to tell me"), |ui| {
            changed |= switch(ui, &mut s.tell_turn, tr(lang, "내 차례가 되면", "When it is my turn"), "");
            changed |= switch(ui, &mut s.tell_failed, tr(lang, "에러로 멈추면", "When an error stops it"), "");
            changed |= told(ui, &mut s.tell_done, tr(lang, "일을 마치면", "When it is done"), "", tr(lang, "내가 직접 멈춘 일은 알리지 않아요", "Not for work that you stopped yourself"));
            if s.tell_done {

                under(ui, |ui| {
                    changed |= row(ui, tr(lang, "이만큼 걸린 일만", "Only if it took"), "", |ui| {
                        let mut c = false;
                        for (secs, name) in [(120, tr(lang, "2분 넘게", "2 min")), (30, tr(lang, "30초 넘게", "30 s")), (0, tr(lang, "모두", "Any"))] {
                            c |= choice(ui, &mut s.done_after_secs, secs, name);
                        }
                        c
                    });
                });
            }
            changed |= told(ui, &mut s.tell_still, tr(lang, "10분 넘게 조용하면", "When it has been silent for 10 minutes"), "", tr(lang, "일하는 중인데 소식이 없을 때. 긴 테스트처럼 계속 돌아가는 일은 빼요", "At work, but no news. Not for long tests that are still running"));
            changed |= told(ui, &mut s.tell_full, tr(lang, "대화가 거의 차면", "When a conversation is nearly full"), "", tr(lang, "차면 에이전트가 앞 내용을 요약해요. 세션마다 한 번만 알려요", "The agent then sums up what was said before. Told once for each session"));
            changed |= switch(ui, &mut s.tell_limits, tr(lang, "한도가 얼마 안 남으면", "When a limit is nearly used up"), tr(lang, "80%와 95%를 썼을 때, 그리고 다시 풀렸을 때", "At 80% and 95%, and when you can go on"));
        });
        group(ui, tr(lang, "하루 돌아보기", "Looking back"), |ui| {
            changed |= switch(ui, &mut s.tell_day, tr(lang, "저녁에 하루 돌아보기", "Look back at the day in the evening"), tr(lang, "오늘 끝낸 일과 나를 기다린 시간", "What got done, and how long they waited for you"));
            if s.tell_day {

                under(ui, |ui| {
                    changed |= row(ui, tr(lang, "알려 줄 시각", "At"), "", |ui| ui.add(egui::DragValue::new(&mut s.day_hour).range(15..=23).suffix(tr(lang, "시", ":00"))).changed());
                    changed |= switch(ui, &mut s.tell_week, tr(lang, "일요일엔 한 주 돌아보기", "On Sunday, look back at the week"), "");
                });
            }
        });
        group(ui, tr(lang, "소리", "Sounds"), |ui| {
            for (id, title, value) in [
                ("sound_turn", tr(lang, "내 차례", "My turn"), &mut s.sound_turn),
                ("sound_done", tr(lang, "완료", "Done"), &mut s.sound_done),
            ] {
                changed |= row(ui, title, "", |ui| {
                    let mut c = false;
                    let name = |id: &str| SOUNDS.iter().find(|x| x.0 == id).map_or("", |x| tr(lang, x.1, x.2));
                    if quiet_button(ui, tr(lang, "들어 보기", "Listen")) {
                        services::play_sound(value);
                    }
                    egui::ComboBox::from_id_salt(id).selected_text(name(value)).show_ui(ui, |ui| {
                        for (sound, _, _) in SOUNDS {
                            c |= ui.selectable_value(value, sound.to_string(), name(sound)).changed();
                        }
                    });
                    c
                });
            }
        });
        group(ui, tr(lang, "조용히", "Quiet"), |ui| {
            let (title, about) = if hush.is_on() { (hush.text(lang), "") } else { (tr(lang, "잠깐 조용히", "Quiet for now").into(), tr(lang, "끝나면 쌓인 내 차례를 한 번에 알려 줘요", "Then one notification says what waits for you")) };
            row(ui, &title, about, |ui| {
                if quiet_button(ui, if hush.is_on() { tr(lang, "풀기", "End") } else { tr(lang, "1시간", "1 hour") }) {
                    set_hush = Some(!hush.is_on());
                }
                false
            });
            changed |= told(ui, &mut s.quiet_on, tr(lang, "밤에는 조용히", "Quiet at night"), "", here(tr(lang, "macOS 집중 모드는 저절로 지켜져요", "macOS Focus works by itself"), ""));
            if s.quiet_on {

                under(ui, |ui| {
                    changed |= row(ui, tr(lang, "조용한 시간", "Quiet hours"), "", |ui| {
                        // From the right.
                        let to = ui.add(egui::DragValue::new(&mut s.quiet_to).range(0..=23).suffix(tr(lang, "시까지", ":00"))).changed();
                        ui.label(tr(lang, "", "to"));
                        let from = ui.add(egui::DragValue::new(&mut s.quiet_from).range(0..=23).suffix(tr(lang, "시부터", ":00"))).changed();
                        from || to
                    });
                    if s.quiet_from == s.quiet_to {
                        note(ui, tr(lang, "두 시각이 같으면 조용한 시간이 없어요", "The same hour twice means no quiet time"), hues().warn);
                    }
                });
            }
        });
        group(ui, tr(lang, "프로젝트별 알림", "By project"), |ui| {
            for name in &projects {
                let mut tell = s.tell(name);
                if row(ui, name, "", |ui| tell_choice(ui, name, &mut tell, lang)) {
                    s.tell_projects.insert(name.clone(), tell);
                    changed = true;
                }
            }
            changed |= row(ui, tr(lang, "그 밖의 프로젝트", "All other projects"), "", |ui| tell_choice(ui, "", &mut s.tell_others, lang));
        });
        if let Some(on) = set_hush {
            self.set_hush(on);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fullest_limit_comes_first_and_one_that_started_anew_last() {
        let limit = |used, resets_at| Window { minutes: 300, used, resets_at };
        let (a, b, c) = (limit(41.0, 200), limit(93.0, 200), limit(99.0, 50));
        let mut all = [("a", &a, 0), ("c", &c, 0), ("b", &b, 0)];
        by_use(&mut all, 100);
        assert_eq!(all.map(|(name, ..)| name), ["b", "a", "c"]);
    }
    use egui::{pos2, Event, PointerButton, Pos2, Rect};

    #[test]
    fn a_click_anywhere_in_the_row_switches_it() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut on = false;
        let mut step = |events: Vec<Event>| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 200.0))), events, ..Default::default() };
            let mut changed = false;
            let mut out = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| changed = switch(ui, &mut on, "Seasons", "Snow outside of the window"));
            });
            out.textures_delta.clear();
            (changed, on)
        };
        let press = |at: Pos2, pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        step(vec![]);
        let mut wanted = false;
        // The words, the empty middle, and the box itself: each of them switches it once.
        for x in [30.0, 300.0, 480.0] {
            let at = pos2(x, 28.0);
            step(vec![Event::PointerMoved(at)]);
            step(vec![]);
            step(vec![press(at, true)]);
            wanted = !wanted;
            assert_eq!(step(vec![press(at, false)]), (true, wanted), "at {x}");
            assert_eq!(step(vec![]), (false, wanted));
        }
    }
}
