//! Main window: navigation rail, header, sessions page and drawing helpers.

use crate::app::{ArtKey, DeckApp, Tab};
use crate::ask::{Question, Said};
use crate::chat::Goal;
use crate::icons::{self, icon_button, Icon};
use crate::menubar;
use crate::accounts::{Accounts, Login};
use crate::crew::{self, Pose};
use crate::install::{Step, Trouble};
use crate::monitor::{fmt_ago, fmt_tokens, fmt_waited, Agent, Session, Snapshot};
use crate::notify;
use crate::past::{Finding, Past};
use crate::room::{self, Decor, Guest, Place, Season};
use crate::search::Wanted;
use crate::send::{self, Why};
use crate::services;
use crate::settings::{here, opener_name, tr, KeepAwake as KeepAwakeMode, Lang, ListStyle, Tell};
use crate::signed::Offer;
use crate::theme::*;
use crate::transcript::Tally;
use crate::turn::Status;
use crate::updates::Update;
use egui::{Align, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, Vec2};
use std::time::Duration;

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let out = Frame::NONE.inner_margin(Margin { left: 0, right: 0, top: 16, bottom: 14 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    let r = out.response.rect;
    ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, hues().border));
    out.inner
}

/// The widest that a page gets. In a wider window it stands in the middle, or what belongs together would be far apart.
pub const PAGE: f32 = 1000.0;

/// The place for something that is this wide at most: in the middle, with this much room at the left and the right.
pub fn middle(room: egui::Rect, [left, right]: [f32; 2], most: f32) -> egui::Rect {
    let free = (room.width() - left - right).max(0.0);
    let wide = free.min(most);
    egui::Rect::from_min_size(room.min + Vec2::new(left + ((free - wide) / 2.0).floor(), 0.0), Vec2::new(wide, room.height()))
}

/// Draws in the middle of the room that there is.
pub fn column<R>(ui: &mut egui::Ui, sides: [f32; 2], most: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let place = middle(ui.available_rect_before_wrap(), sides, most);
    ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
        ui.set_width(place.width());
        add(ui)
    })
    .inner
}

/// Columns of the same width with clear space between them, so that nobody takes the end of one for the start of the next.
pub fn beside<R>(ui: &mut egui::Ui, many: usize, add: impl FnOnce(&mut [egui::Ui]) -> R) -> R {
    let own = ui.spacing().item_spacing.x;
    let gap = if ui.available_width() < 800.0 { 24.0 } else { 40.0 };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.columns(many, |cols| {
            cols.iter_mut().for_each(|c| c.spacing_mut().item_spacing.x = own);
            add(cols)
        })
    })
    .inner
}

pub fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(16.0)).color(hues().text));
    ui.add_space(4.0);
}

/// A box to tick. One that is on is filled with gold, so that it shows from afar.
pub fn check(ui: &mut egui::Ui, on: &mut bool, label: impl Into<RichText>) -> egui::Response {
    let label = label.into();
    ui.scope(|ui| {
        if *on {
            let widgets = &mut ui.visuals_mut().widgets;
            for w in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active] {
                w.bg_fill = hues().accent;
                w.bg_stroke = Stroke::new(1.0, hues().accent);
                w.fg_stroke = Stroke::new(2.0, hues().on_bright);
            }
        }
        ui.checkbox(on, label)
    })
    .inner
}

pub fn progress_bar(ui: &mut egui::Ui, frac: f32, color: Color32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let count = ((rect.width() + 2.0) / (height + 2.0)).floor().max(1.0) as usize;
    // A little wider than high, so that the last one ends where the line above ends.
    let scale = ui.ctx().pixels_per_point();
    let at = |i: usize| (i as f32 * (rect.width() + 2.0) / count as f32 * scale).round() / scale;
    // Even a little shows as one pixel.
    let lit = if frac > 0.0 { ((frac.min(1.0) * count as f32).round() as usize).max(1) } else { 0 };
    // And it looks full only when it is.
    let lit = if frac < 1.0 && count > 1 { lit.min(count - 1) } else { lit };
    for i in 0..count {
        let r = egui::Rect::from_min_size(rect.min + Vec2::new(at(i), 0.0), Vec2::new(at(i + 1) - at(i) - 2.0, height));
        ui.painter().rect_filled(r, 1.0, if i < lit { color } else { hues().track });
    }
}

/// Twenty pixels in a row, one for each five percent.
pub fn pixel_bar(ui: &mut egui::Ui, percent: f64, color: Color32) {
    const STEP: f32 = 13.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(20.0 * STEP - 3.0, 10.0), Sense::hover());
    let lit = (percent / 5.0).ceil() as usize;
    for i in 0..20 {
        let r = egui::Rect::from_min_size(rect.min + Vec2::new(i as f32 * STEP, 0.0), Vec2::splat(10.0));
        ui.painter().rect_filled(r, 2.0, if i < lit { color } else { hues().track });
    }
}

/// One pixel for each step, lit up to this one, and what it is about.
pub fn pixel_steps(ui: &mut egui::Ui, at: usize, of: usize, text: &str) {
    ui.horizontal(|ui| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(of as f32 * 13.0, 16.0), Sense::hover());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{} / {of}", (at + 1).min(of))));
        for i in 0..of {
            let spot = egui::Rect::from_min_size(rect.min + Vec2::new(i as f32 * 13.0, 4.0), Vec2::splat(9.0));
            ui.painter().rect_filled(spot, 2.0, if i <= at { hues().accent } else { hues().track });
        }
        ui.label(RichText::new(text).size(13.0).color(hues().dim));
    });
}

/// A button for what matters less: smaller than the others, but with a border, so that everybody sees that it can be clicked.
pub fn quiet_button(ui: &mut egui::Ui, text: &str) -> bool {
    press(ui, None, text, hues().text).clicked()
}

/// Goes back to where the person was before.
pub fn back_button(ui: &mut egui::Ui, text: &str) -> bool {
    press(ui, Some(Icon::Back), text, hues().text).clicked()
}

pub fn sign_button(ui: &mut egui::Ui, icon: Icon, text: &str) -> bool {
    press(ui, Some(icon), text, hues().text).clicked()
}

/// One of a few things to choose from, next to each other. All have a border, and the chosen one is filled.
pub fn choice<T: PartialEq>(ui: &mut egui::Ui, now: &mut T, this: T, text: &str) -> bool {
    let is_on = *now == this;
    let resp = press_in(ui, None, text, hues().text, if is_on { hues().selected } else { hues().control });
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, is_on, text));
    if resp.clicked() && !is_on {
        *now = this;
        return true;
    }
    false
}

fn press(ui: &mut egui::Ui, icon: Option<Icon>, text: &str, ink: Color32) -> egui::Response {
    press_in(ui, icon, text, ink, hues().control)
}

fn press_in(ui: &mut egui::Ui, icon: Option<Icon>, text: &str, ink: Color32, fill: Color32) -> egui::Response {
    let words = ui.painter().layout_no_wrap(text.into(), FontId::proportional(13.0), ink);
    let sign = if icon.is_some() { 21.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(words.size().x + sign + 20.0, 26.0), Sense::click());
    let lit = resp.hovered() || resp.has_focus();
    let border = egui::Stroke::new(1.0, if lit { hues().accent } else { hues().control_border });
    ui.painter().rect(rect, 7.0, if resp.hovered() { hues().hover } else { fill }, border, egui::StrokeKind::Inside);
    if let Some(icon) = icon {
        icons::paint(ui.painter(), icon, egui::Rect::from_center_size(egui::Pos2::new(rect.left() + 17.0, rect.center().y), Vec2::splat(16.0)), hues().accent);
    }
    ui.painter().galley(egui::Pos2::new(rect.left() + 10.0 + sign, rect.center().y - words.size().y / 2.0), words, ink);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What the rows below have in common, and how many there are. Returns whether the button at the right was clicked.
pub fn group_title(ui: &mut egui::Ui, title: &str, count: usize, color: Color32, button: Option<&str>) -> bool {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.set_min_height(26.0);
        ui.spacing_mut().item_spacing.x = 7.0;
        ui.label(RichText::new(title).font(bold(13.0)).color(color));
        ui.label(RichText::new(count.to_string()).size(13.0).color(hues().faint));
        button.is_some_and(|text| ui.with_layout(Layout::right_to_left(Align::Center), |ui| quiet_button(ui, text)).inner)
    }).inner
}

/// The request that is unfolded: the one that was, as long as it waits, or else the first.
fn unfolded<'a>(was: Option<&str>, asks: &[&'a str]) -> Option<&'a str> {
    asks.iter().find(|id| Some(**id) == was).or(asks.first()).copied()
}

/// Whether there is something to open. The samples show the button as well.
pub fn can_open(s: &Session) -> bool {
    !s.project_path.is_empty() || cfg!(debug_assertions) && s.key.starts_with("demo-")
}

/// Two texts in one line, which is cut where it does not fit.
pub fn two_tones(ui: &mut egui::Ui, first: &str, a: Color32, then: &str, b: Color32, size: f32) {
    let format = |color| egui::text::TextFormat::simple(FontId::proportional(size), color);
    let mut job = egui::text::LayoutJob::default();
    job.append(first, 0.0, format(a));
    job.append(&then.replace('\n', " "), 7.0, format(b));
    ui.add(egui::Label::new(job).truncate());
}

/// Activity of the last half hour as columns of pixels: the more happened in a step, the more light up.
fn activity_pixels(ui: &mut egui::Ui, bins: &[u16], color: Color32, hint: &str) {
    const ROWS: usize = 4;
    const STEP: f32 = 6.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(bins.len() as f32 * STEP - 1.5, ROWS as f32 * STEP - 1.5), Sense::hover());
    let max = bins.iter().copied().max().unwrap_or(0).max(1) as f32;
    for (x, n) in bins.iter().enumerate() {
        let lit = ((*n as f32 / max).sqrt() * ROWS as f32).ceil() as usize;
        for y in 0..ROWS {
            let corner = egui::pos2(rect.left() + x as f32 * STEP, rect.bottom() - (y + 1) as f32 * STEP + 1.5);
            let fill = if y < lit { color } else { hues().track };
            ui.painter().rect_filled(egui::Rect::from_min_size(corner, Vec2::splat(4.5)), 1.0, fill);
        }
    }
    resp.on_hover_text(hint);
}

/// "claude-opus-5-6" as "Opus 5.6"; names of other makers stay as they are.
pub fn model_name(id: &str) -> String {
    let Some(rest) = id.strip_prefix("claude-") else { return id.to_string() };
    // A long number is a release date.
    let parts: Vec<&str> = rest.split('-').filter(|p| !p.is_empty() && !(p.len() >= 6 && p.bytes().all(|b| b.is_ascii_digit()))).collect();
    let (numbers, words): (Vec<&str>, Vec<&str>) = parts.into_iter().partition(|p| p.starts_with(|c: char| c.is_ascii_digit()));
    let family: Vec<String> = words
        .iter()
        .map(|w| w.chars().enumerate().map(|(i, c)| if i == 0 { c.to_ascii_uppercase() } else { c }).collect())
        .collect();
    format!("{} {}", family.join(" "), numbers.join(".")).trim().to_string()
}

/// Cents only matter for small amounts.
pub fn fmt_cost(c: f64) -> String {
    if c >= 100.0 {
        format!("${c:.0}")
    } else {
        format!("${c:.2}")
    }
}

/// "1.2M tokens · about $3.40"
pub fn amounts(t: &Tally, lang: Lang) -> String {
    let tokens = format!("{} {}", fmt_tokens(t.tokens()), tr(lang, "토큰", "tokens"));
    if t.tokens() > 0 { format!("{tokens} · {}", cost_text(t, lang)) } else { tokens }
}

/// "about $3.40", or "over $3.40" when a part has no known price.
pub fn cost_text(t: &Tally, lang: Lang) -> String {
    match t.cost() {
        Some(c) if t.unpriced > 0 && lang == Lang::Ko => format!("{} 이상", fmt_cost(c)),
        Some(c) if t.unpriced > 0 => format!("over {}", fmt_cost(c)),
        Some(c) => format!("{} {}", tr(lang, "약", "about"), fmt_cost(c)),
        None => tr(lang, "가격 모름", "price unknown").into(),
    }
}

pub fn load_color(pct: f64) -> Color32 {
    if pct >= 90.0 {
        hues().err
    } else if pct >= 70.0 {
        hues().warn
    } else {
        hues().accent
    }
}

impl DeckApp {
    /// Tries of the program type without a person: DOTCREW_KEYS="3 say hello|4 Enter|6 paste 300|9 Escape|12 cmd+Enter", in seconds.
    #[cfg(debug_assertions)]
    fn type_by_itself(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        static DONE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let Ok(plan) = std::env::var("DOTCREW_KEYS") else { return };
        ctx.request_repaint_after(Duration::from_millis(100));
        // A window that is tried aside has no keyboard, but has to look as if.
        input.focused |= std::env::var_os("DOTCREW_AT").is_some();
        let done = DONE.load(std::sync::atomic::Ordering::Relaxed);
        let Some((at, what)) = plan.split('|').nth(done).and_then(|step| step.split_once(' ')) else { return };
        if self.started.elapsed().as_secs_f32() < at.parse().unwrap_or(0.0) {
            return;
        }
        if let Some(c) = &self.chat {
            let (key, status) = (&c.key, self.snapshot().sessions.iter().find(|s| s.key == c.key).map(|s| (s.status, s.stopped)));
            eprintln!("{at}s {what}: {status:?}, here {}, draft {:?}, sent {:?}, back {:?}, line {:?}", self.outbox.is_here(key), self.outbox.drafts.get(key), self.outbox.sent.get(key).map(|m| (m.step, &m.text)), self.outbox.returned.get(key), self.lines.get(key).map(|l| (&l.items, &l.halt)));
        }
        DONE.store(done + 1, std::sync::atomic::Ordering::Relaxed);
        if let Some(text) = what.strip_prefix("say ") {
            return input.events.push(egui::Event::Text(text.into()));
        }
        eprintln!("   side: {}. begun {}, leaving {:?}", self.side.about(), self.begun.len(), self.side.leaving);
        if let Some(at) = ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id)) {
            eprintln!("   keyboard at {:?}", at.rect);
        }
        if let Some((x, y)) = what.strip_prefix("point ").and_then(|at| at.split_once(',')) {
            return input.events.push(egui::Event::PointerMoved(egui::pos2(x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0))));
        }
        if let Some((x, y)) = what.strip_prefix("click ").and_then(|at| at.split_once(',')) {
            let pos = egui::pos2(x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0));
            input.events.push(egui::Event::PointerMoved(pos));
            for pressed in [true, false] {
                input.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            }
            return;
        }
        if let Some(lines) = what.strip_prefix("paste ").and_then(|n| n.parse::<usize>().ok()) {
            return input.events.push(egui::Event::Paste((0..lines).map(|i| format!("  \"{i}\": \"value\",\n")).collect()));
        }
        let (name, modifiers) = what.strip_prefix("cmd+").map_or((what, egui::Modifiers::NONE), |name| (name, egui::Modifiers::COMMAND));
        if let Some(key) = egui::Key::from_name(name) {
            for pressed in [true, false] {
                input.events.push(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
            }
        }
    }
}

impl eframe::App for DeckApp {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        #[cfg(debug_assertions)]
        self.type_by_itself(ctx, input);
        if self.order.sort(&mut input.events) {
            ctx.request_repaint();
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.background_tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if crate::menubar::is_hidden() {
            if let Some(chat) = &mut self.chat {
                chat.rest();
            }
            // `logic` goes on, woken by every new look at the sessions.
            return ctx.request_repaint_after(Duration::from_millis(1000));
        }
        let snap = self.snapshot();
        let (accounts, metrics) = {
            let s = self.shared.lock().unwrap();
            (s.accounts, s.metrics.clone())
        };
        if self.applied_on_top != Some(self.settings.on_top) {
            self.applied_on_top = Some(self.settings.on_top);
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.settings.on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
        }

        self.keys(&ctx, &snap);
        egui::Panel::left("rail")
            .exact_size(84.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(hues().bg).inner_margin(Margin::symmetric(10, 16)))
            .show(ui, |ui| self.rail(ui, &snap));

        const SIDE: f32 = 24.0;
        const BELOW: i8 = 16;
        // Above the title when there is no room above it.
        const ALONE: i8 = 18;
        egui::CentralPanel::default().frame(Frame::NONE.fill(hues().bg)).show(ui, |ui| {
            if self.tab == Tab::Sessions && self.chat.is_some() {
                self.chat_page(ui, &snap);
                return;
            }
            if self.tab == Tab::Sessions {
                // The room goes away with the list, so that a long one has all the space.
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let room = self.settings.show_room || self.guide.is_some();
                    if room {
                        self.room(ui, &snap);
                    }
                    let top = if room { 10 } else { ALONE };
                    Frame::NONE.inner_margin(Margin { left: 0, right: 0, top, bottom: BELOW }).show(ui, |ui| column(ui, [SIDE; 2], PAGE, |ui| {
                        self.guide_card(ui, &snap);
                        self.top_bar(ui, &snap, accounts);
                        ui.add_space(4.0);
                        self.update_line(ui);
                        self.hush_line(ui);
                        self.stopped_line(ui, &snap, None);
                        // One thing at a time.
                        if self.guide.is_none() {
                            self.grown_line(ui);
                        }
                        self.sessions_tab(ui, &snap);
                    }));
                });
                return;
            }
            Frame::NONE.inner_margin(Margin { left: 0, right: 0, top: ALONE, bottom: BELOW }).show(ui, |ui| {
                column(ui, [SIDE; 2], PAGE, |ui| {
                    self.top_bar(ui, &snap, accounts);
                    ui.add_space(4.0);
                    self.update_line(ui);
                });
                if self.tab == Tab::Settings {
                    self.settings_tab(ui, &snap);
                    return;
                }
                // As wide as the window, so that it can be scrolled next to the page as well.
                let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
                // Pictures can show the lower part of a page.
                if let Some(y) = std::env::var("DOTCREW_SCROLL").ok().filter(|_| cfg!(debug_assertions)).and_then(|y| y.parse().ok()) {
                    area = area.vertical_scroll_offset(y);
                }
                area.show(ui, |ui| column(ui, [SIDE; 2], PAGE, |ui| match self.tab {
                    Tab::Usage => self.usage_tab(ui, &snap, accounts),
                    Tab::Stats => self.stats_tab(ui, &snap),
                    Tab::Tools => self.tools_tab(ui, &metrics),
                    Tab::Settings | Tab::Sessions => {}
                }));
            });
        });

        if let Some(leave) = self.ask_to_leave(&ctx) {
            match leave {
                crate::side::Leave::Quit => self.quit(&ctx),
                crate::side::Leave::Update => self.start_update(&ctx),
            }
        }
        let seen = self.beside.take();
        self.side.settle(frame, &ctx, seen, self.settings.language);

        // The room moves a few times a second, but only while somebody may look at it.
        let moves = self.tab == Tab::Sessions && self.chat.is_none() && (self.settings.show_room || self.guide.is_some()) && (self.shot_path.is_some() || ctx.input(|i| i.focused)) && menubar::may_move();
        ctx.request_repaint_after(Duration::from_secs_f64(if moves { 1.0 / room::PACE } else { 1.0 }));
        self.screenshot_step(&ctx);
    }
}

impl DeckApp {
    /// The person knows what it stops.
    fn start_update(&mut self, ctx: &egui::Context) {
        if let Some((update, offer)) = self.update().and_then(|u| u.offer.clone().map(|o| (u, o))) {
            crate::install::start(update, offer, self.install.clone(), ctx.clone());
        }
    }

    /// The chosen pixel character on its tile.
    fn logo(&mut self, ui: &egui::Ui, rect: egui::Rect) {
        let tex = self.art(ui.ctx(), ArtKey::Tile(self.settings.pixel));
        egui::Image::new(tex).paint_at(ui, rect);
    }

    /// Everyone at the place of their session. A click opens the project.
    fn room(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let place = |s: &Session| match s.status {
            Status::YourTurn => Place::Asks,
            Status::Failed => Place::Fell,
            Status::Working => Place::Works,
            Status::Done => Place::Done,
            Status::Resting => Place::Rests,
        };
        // Who shows a new person around stands next to the fire.
        let guide = self.guide.map(|scene| Guest { figure: crate::crew::number("DotCrew guide"), place: Place::Guides(scene) });
        let first = usize::from(guide.is_some());
        let sessions = snap.sessions.iter().map(|s| Guest { figure: self.figure_of(&s.project_name), place: place(s) });
        let guests: Vec<Guest> = guide.into_iter().chain(sessions).collect();
        // Whole screen pixels: small ones in a low window, larger ones where the room would look empty.
        let scale = ui.ctx().pixels_per_point();
        let cell = (match (ui.available_width(), ui.ctx().content_rect().height()) {
            (_, high) if high < 620.0 => 4.0,
            (wide, high) if wide >= 1700.0 && high >= 1000.0 => 7.0,
            (wide, high) if wide >= 1300.0 && high >= 840.0 => 6.0,
            _ => 5.0,
        } * scale).round() / scale;
        let wide = (ui.available_width() / cell).ceil().max(1.0) as usize;
        let tick = if menubar::may_move() { (ui.input(|i| i.time) * room::PACE) as u64 } else { 0 };
        let size = Vec2::new(wide as f32, room::HIGH as f32) * cell;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size.y), Sense::hover());

        let now = (guests, wide, self.decor(), tick);
        if self.room.as_ref().is_none_or(|(was, _)| *was != now) {
            let img = room::draw(&now.0, wide, now.2, tick);
            let image = egui::ColorImage::from_rgba_unmultiplied([img.w, img.h], &img.rgba);
            match &mut self.room {
                Some((was, tex)) => {
                    tex.set(image, egui::TextureOptions::NEAREST);
                    *was = now;
                }
                None => self.room = Some((now, ui.ctx().load_texture("room", image, egui::TextureOptions::NEAREST))),
            }
        }
        let Some(((guests, ..), tex)) = &self.room else { return };
        let shown = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let all = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
        shown.image(tex.id(), egui::Rect::from_min_size(rect.min, size), all, Color32::WHITE);

        for (s, at) in snap.sessions.iter().zip(room::places(guests, wide).into_iter().skip(first)) {
            let Some((x, y)) = at else { continue };
            let spot = egui::Rect::from_min_size(rect.min + Vec2::new(x as f32 - 1.0, y as f32 - 1.0) * cell, Vec2::new(11.0, 9.0) * cell);
            let resp = ui.interact(spot, ui.scope_id().with(("guest", &s.key)), Sense::click());
            let tip = format!("{}\n{}", s.project_name, self.state_text(s));
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &tip));
            let resp = resp.on_hover_text(tip);
            if (!s.project_path.is_empty() || s.host.is_some()) && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.go_to(s);
            }
        }
    }

    /// What is in the room and outside of its window.
    pub fn decor(&self) -> Decor {
        // For pictures of another stage. Only for development.
        let wanted = std::env::var("DOTCREW_STAGE").ok().filter(|_| cfg!(debug_assertions)).and_then(|s| s.parse().ok());
        let stage = wanted.unwrap_or_else(|| if self.settings.grows { self.store.grown.stage() } else { 0 });
        Decor { season: if self.settings.seasons { Season::now() } else { Season::Plain }, stage }
    }

    /// Something new stands in the room, until the person closes the line about it.
    fn grown_line(&mut self, ui: &mut egui::Ui) {
        let news = self.store.grown.news(self.settings.language).filter(|_| self.settings.grows && self.settings.show_room);
        if news.is_some_and(|text| self.note_line(ui, &text, None, self.t("닫기", "Close")).1) {
            self.store.grown.told = self.store.grown.stage();
            if self.shot_path.is_none() {
                self.store.save();
            }
        }
    }

    /// What a session does, in a few words.
    pub fn state_text(&self, s: &Session) -> String {
        match s.status {
            Status::Failed => self.t("에러로 멈췄어요", "Stopped by an error").into(),
            Status::Done if s.unseen => self.t("새로 끝났어요", "New result").into(),
            Status::Done => self.t("다 했어요", "Finished").into(),
            Status::Resting => self.t("쉬는 중", "Resting").into(),
            Status::Working if s.still_since.is_some() => crate::monitor::fmt_still(s.still_since.unwrap(), self.ko()),
            Status::YourTurn | Status::Working => s.activity.clone(),
        }
    }

    /// The title of the sessions page.
    fn headline(&self, snap: &Snapshot) -> String {
        let count = |f: fn(Status) -> bool| snap.sessions.iter().filter(|s| f(s.status)).count();
        let new = snap.sessions.iter().filter(|s| s.unseen).count();
        match (count(Status::needs_you), self.ko()) {
            (0, true) if new > 0 => format!("새로 끝난 일이 {new}개 있어요"),
            (0, false) if new > 0 => format!("{new} new {}", if new == 1 { "result" } else { "results" }),
            (0, _) if count(|s| s == Status::Working) > 0 => self.t("다들 알아서 일하고 있어요", "Everyone works on their own").into(),
            (0, _) => self.t("모두 쉬는 중이에요", "The crew is off duty").into(),
            (n, true) => match n {
                1 => "하나가 기다리고 있어요".into(),
                2 => "둘이 기다리고 있어요".into(),
                3 => "셋이 기다리고 있어요".into(),
                4 => "넷이 기다리고 있어요".into(),
                _ => format!("{n}개가 기다리고 있어요"),
            },
            (1, false) => "One is waiting for you".into(),
            (n, false) => format!("{n} are waiting for you"),
        }
    }

    /// A new version, until the person closes it: one line, or what is new and the button to install it.
    fn update_line(&mut self, ui: &mut egui::Ui) {
        let step = *self.install.lock().unwrap();
        let found = self.update().filter(|u| self.update_open || step != Step::Rest || u.name() != self.store.update_closed);
        let Some(update) = found else { return self.updated_line(ui) };
        if self.update_open || step != Step::Rest {
            if let Some(offer) = update.offer.clone() {
                return self.update_card(ui, &update, offer, step);
            }
        }
        let text = if self.ko() { format!("DotCrew {} 버전이 나왔어요", update.name()) } else { format!("DotCrew {} is out", update.name()) };
        let label = if update.offer.is_some() { self.t("업데이트", "Update") } else { self.t("받으러 가기", "Get it") };
        let (go, close) = self.note_line(ui, &text, Some(label), self.t("닫기", "Close"));
        if go {
            crate::updates::open(&update.opens());
        }
        if close {
            self.close_update(&update);
        }
    }

    fn close_update(&mut self, update: &Update) {
        self.update_open = false;
        *self.install.lock().unwrap() = Step::Rest;
        self.store.update_closed = update.name();
        if self.shot_path.is_none() {
            self.store.save();
        }
    }

    /// While it is quiet by hand.
    fn hush_line(&mut self, ui: &mut egui::Ui) {
        if self.store.hush.is_on() && self.note_line(ui, &self.store.hush.text(self.settings.language), None, self.t("풀기", "End")).1 {
            self.set_hush(false);
        }
    }

    /// Right after an update.
    fn updated_line(&mut self, ui: &mut egui::Ui) {
        if self.updated {
            let own = env!("CARGO_PKG_VERSION");
            let text = if self.ko() { format!("DotCrew {own} 버전으로 업데이트했어요") } else { format!("DotCrew is now version {own}") };
            self.updated = !self.note_line(ui, &text, None, self.t("닫기", "Close")).1;
        }
    }

    /// Says whether its button and "close" were clicked.
    fn note_line(&self, ui: &mut egui::Ui, text: &str, button: Option<&str>, away: &str) -> (bool, bool) {
        let (mut go, mut close) = (false, false);
        Frame::NONE.fill(hues().card_hi).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                // As high as the buttons, so that the words stand in the middle of them.
                ui.set_min_height(26.0);
                ui.label(RichText::new(text).size(14.0).color(hues().text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = quiet_button(ui, away);
                    ui.add_space(6.0);
                    go = button.is_some_and(|b| ui.button(b).clicked());
                });
            });
        });
        ui.add_space(10.0);
        (go, close)
    }

    fn update_card(&mut self, ui: &mut egui::Ui, update: &Update, offer: Offer, step: Step) {
        let (mut install, mut close) = (false, false);
        Frame::NONE.fill(hues().card).stroke(Stroke::new(1.0, hues().control_border)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let title = if self.ko() { format!("DotCrew {} 버전", update.name()) } else { format!("DotCrew {}", update.name()) };
            ui.label(RichText::new(title).font(bold(16.0)).color(hues().text));
            ui.add_space(4.0);
            for line in if self.ko() { &offer.ko } else { &offer.en } {
                ui.horizontal_top(|ui| {
                    let (dot, _) = ui.allocate_exact_size(Vec2::new(8.0, 18.0), Sense::hover());
                    ui.painter().rect_filled(egui::Rect::from_center_size(dot.center(), Vec2::splat(5.0)), 1.0, hues().accent);
                    ui.add(egui::Label::new(RichText::new(line).size(14.0).color(hues().dim)).wrap());
                });
            }
            ui.add_space(10.0);
            match step {
                Step::Loading(part) => {
                    ui.horizontal(|ui| {
                        pixel_bar(ui, f64::from(part) * 100.0, hues().accent);
                        ui.add_space(8.0);
                        ui.label(RichText::new(format!("{} {:.0}%", self.t("받는 중", "Downloading"), part * 100.0)).size(13.0).color(hues().text));
                    });
                }
                Step::Placing | Step::Done => {
                    ui.horizontal(|ui| {
                        pixel_bar(ui, 100.0, hues().accent);
                        ui.add_space(8.0);
                        ui.label(RichText::new(self.t("바꾸는 중이에요. 곧 새 버전이 켜져요", "Installing. The new version opens in a moment")).size(13.0).color(hues().text));
                    });
                }
                Step::Rest | Step::Failed(_) => {
                    if let Step::Failed(trouble) = step {
                        ui.add(egui::Label::new(RichText::new(self.trouble_text(trouble)).size(13.0).color(hues().err)).wrap());
                        ui.add_space(8.0);
                    }
                    ui.horizontal(|ui| {
                        // A folder that cannot be changed stays like that.
                        if step != Step::Failed(Trouble::Place) {
                            let label = if step == Step::Rest { self.t("지금 업데이트", "Update now") } else { self.t("다시 해 보기", "Try again") };
                            let button = egui::Button::new(RichText::new(label).font(bold(14.0)).color(hues().bg)).fill(hues().accent);
                            install = ui.add(button).clicked();
                            ui.add_space(6.0);
                        }
                        if ui.button(self.t("페이지 보기", "Open the page")).clicked() {
                            services::open_page(&update.page());
                        }
                        ui.add_space(6.0);
                        close = quiet_button(ui, self.t("나중에", "Later"));
                    });
                    if step == Step::Rest {
                        ui.add_space(6.0);
                        let text = self.t("DotCrew가 새 버전을 받아 바꾸고 다시 켜져요. 설정은 그대로예요", "DotCrew gets the new version and starts again. Your settings stay");
                        ui.label(RichText::new(text).size(13.0).color(hues().faint));
                    }
                }
            }
        });
        ui.add_space(10.0);
        if install {
            if self.side.is_busy() {
                self.side.leaving = Some(crate::side::Leave::Update);
            } else {
                crate::install::start(update.clone(), offer, self.install.clone(), ui.ctx().clone());
            }
        }
        if close {
            self.close_update(update);
        }
        if step.is_busy() {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
    }

    fn trouble_text(&self, trouble: Trouble) -> &'static str {
        match trouble {
            Trouble::Network => self.t("파일을 받지 못했어요. 인터넷 연결을 확인해 주세요", "The download did not work. Check your internet connection"),
            Trouble::Signature => self.t(
                "받은 파일이 알려진 파일과 달라서 설치하지 않고 지웠어요",
                "The file is not the one that was announced, so it was deleted and not installed",
            ),
            Trouble::Place => self.t(
                here("지금 있는 위치에서는 바꿀 수 없어요. DotCrew를 응용 프로그램 폴더로 옮기거나 페이지에서 받아 주세요", "이 폴더에서는 바꿀 수 없어요. 페이지에서 받아 주세요"),
                here("DotCrew cannot be changed where it is. Move it to the Applications folder, or get the new version from the page", "This folder cannot be changed. Get the new version from the page"),
            ),
            Trouble::Start => self.t("새 버전이 켜지지 않아서 지금 버전을 그대로 두었어요", "The new version did not start, so this one stays"),
        }
    }

    fn rail(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        ui.vertical_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
            self.logo(ui, rect);
            ui.add_space(22.0);
            let mine = snap.sessions.iter().filter(|s| s.status.needs_you()).count();
            let items = [
                (Tab::Sessions, Icon::Sessions, self.t("세션", "Sessions"), mine),
                (Tab::Usage, Icon::Usage, self.t("사용량", "Usage"), 0),
                (Tab::Stats, Icon::Stats, self.t("통계", "Stats"), 0),
                (Tab::Tools, Icon::Tools, self.t("도구", "Tools"), 0),
                (Tab::Settings, Icon::Settings, self.t("설정", "Settings"), 0),
            ];
            for (tab, icon, label, badge) in items {
                let sel = self.tab == tab;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(64.0, 56.0), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, sel, label));
                let p = ui.painter();
                if sel {
                    p.rect_filled(rect, CornerRadius::same(12), hues().control);
                } else if resp.hovered() {
                    p.rect_filled(rect, CornerRadius::same(12), hues().card);
                }
                let col = if sel { hues().text } else { hues().faint };
                icons::paint(p, icon, egui::Rect::from_center_size(rect.center() - Vec2::new(0.0, 9.0), Vec2::splat(20.0)), col);
                p.text(
                    rect.center() + Vec2::new(0.0, 14.0),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(13.0),
                    col,
                );
                if badge > 0 {
                    let bc = rect.right_top() + Vec2::new(-14.0, 10.0);
                    p.rect_filled(egui::Rect::from_center_size(bc, Vec2::splat(18.0)), 4.0, hues().fire);
                    p.text(bc, Align2::CENTER_CENTER, badge.to_string(), bold(13.0), hues().on_bright);
                }
                if resp.clicked() {
                    // From a talk back to everyone.
                    if sel && tab == Tab::Sessions {
                        self.leave_chat();
                    }
                    self.tab = tab;
                }
                ui.add_space(4.0);
            }
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                let mode = self.settings.keep_awake;
                let (icon, col, on) = match mode {
                    KeepAwakeMode::Off => (Icon::CupEmpty, hues().faint, false),
                    KeepAwakeMode::DuringSessions => (Icon::CupHot, hues().text, false),
                    KeepAwakeMode::Always => (Icon::CupHot, hues().text, true),
                };
                let hover = match (mode, self.ko()) {
                    (KeepAwakeMode::Off, true) => "잠자기 방지: 꺼짐",
                    (KeepAwakeMode::Off, false) => "Keep Awake: Off",
                    (KeepAwakeMode::DuringSessions, true) => "잠자기 방지: 세션 실행 중에만 켜짐",
                    (KeepAwakeMode::DuringSessions, false) => "Keep Awake: During Sessions Only",
                    (KeepAwakeMode::Always, true) => "잠자기 방지: 항상 켜짐",
                    (KeepAwakeMode::Always, false) => "Keep Awake: Always On",
                };
                if icon_button(ui, icon, 20.0, col, on, hover).clicked() {
                    self.settings.keep_awake = match mode {
                        KeepAwakeMode::Off => KeepAwakeMode::DuringSessions,
                        KeepAwakeMode::DuringSessions => KeepAwakeMode::Always,
                        KeepAwakeMode::Always => KeepAwakeMode::Off,
                    };
                    self.save_settings();
                }
            });
        });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, snap: &Snapshot, accounts: Accounts) {
        ui.horizontal(|ui| {
            let title: String = match self.tab {
                Tab::Sessions if self.finding.is_some() => self.t("지난 세션 찾기", "Find a past session").into(),
                Tab::Sessions => self.headline(snap),
                Tab::Usage => self.t("사용량", "Usage").into(),
                Tab::Stats => self.t("오늘과 최근 7일", "Today and the last 7 days").into(),
                Tab::Tools => self.t("도구", "Tools").into(),
                Tab::Settings => self.t("설정", "Settings").into(),
            };
            ui.label(RichText::new(title).font(bold(20.0)).color(hues().text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let pin = self.settings.on_top;
                let tip = self.t("항상 위에 표시", "Keep window on top");
                if icon_button(ui, Icon::Pin, 16.0, if pin { hues().text } else { hues().dim }, pin, tip).clicked() {
                    self.settings.on_top = !pin;
                    self.save_settings();
                }
                if icon_button(ui, Icon::Refresh, 16.0, hues().dim, false, self.t("새로고침", "Refresh")).clicked() {
                    *self.refresh_now.lock().unwrap() = true;
                }
                let lang_label = if self.ko() { "EN" } else { "한" };
                if quiet_button(ui, lang_label) {
                    self.settings.language = if self.ko() { Lang::En } else { Lang::Ko };
                    self.save_settings();
                }
                // The usage page itself says all of the following.
                if self.tab == Tab::Usage {
                    return;
                }
                ui.add_space(6.0);
                for (login, text) in [
                    (accounts.claude, self.t("Claude 로그인 필요", "Claude: log in")),
                    (accounts.codex, self.t("Codex 로그인 필요", "Codex: log in")),
                ] {
                    if login == Login::Out {
                        self.login_link(ui, text);
                    }
                }
                let now = chrono::Utc::now().timestamp();
                let lang = self.settings.language;
                let mut any = false;
                // In a narrow window without the bars, or the title would be below them.
                let has_bars = ui.available_width() >= 330.0;
                for (name, limits) in [("Codex", &snap.codex_limits), ("Claude", &snap.claude_limits)] {
                    let Some(l) = limits else { continue };
                    let Some(text) = l.text(now, lang) else { continue };
                    any = true;
                    // Room for one: the fullest. All of them show under the pointer.
                    let windows = l.windows.iter().filter(|w| w.left(now).is_some());
                    let Some(most) = windows.max_by(|a, b| a.used.total_cmp(&b.used)) else { continue };
                    let tip = format!("{name} {text}\n{}", self.t("쓴 한도. 자세한 것은 사용량에 있어요", "Limits used. Usage has the details"));
                    ui.add_space(8.0);
                    let shown = ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.0;
                        ui.label(RichText::new(format!("{:.0}%", most.used)).size(13.0).color(if most.used >= 70.0 { load_color(most.used) } else { hues().dim }));
                        if has_bars {
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(48.0, 4.0), Sense::hover());
                            for i in 0..10 {
                                let r = egui::Rect::from_min_size(rect.min + Vec2::new(i as f32 * 5.0, 0.0), Vec2::new(3.5, 4.0));
                                ui.painter().rect_filled(r, 0, if (i as f64) < (most.used / 10.0).ceil() { load_color(most.used) } else { hues().track });
                            }
                        }
                        ui.label(RichText::new(format!("{name} {}", most.name(lang))).size(13.0).color(hues().dim));
                    });
                    shown.response.on_hover_text(tip);
                }
                let today = snap.stats.today();
                if today.tokens() > 0 && !any {
                    let text = format!("{} {}", self.t("오늘", "Today"), amounts(&today, self.settings.language));
                    let tip = self.t("오늘 쓴 토큰과 API 가격으로 셈한 값", "Tokens used today, and what they would cost through the API");
                    ui.label(RichText::new(text).size(13.0).color(hues().dim)).on_hover_text(tip);
                }
            });
        });
    }

    /// Stands where the usage would be; a click shows what to do.
    fn login_link(&mut self, ui: &mut egui::Ui, text: &str) {
        let tip = self.t("해결 방법 보기", "Show what to do");
        if press(ui, None, text, hues().warn).on_hover_text(tip).clicked() {
            self.tab = Tab::Usage;
        }
    }

    /// Sessions that wait for the person come first and large; everything else is a quiet list.
    fn sessions_tab(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        if self.finding.is_some() {
            self.find_page(ui, snap);
            return;
        }
        if snap.sessions.is_empty() {
            self.empty_state(ui, snap);
            return;
        }
        let waiting: Vec<&Session> = snap.sessions.iter().filter(|s| s.status.needs_you()).collect();
        // One request at a time, or they would push everybody else off the page.
        let asks: Vec<&str> = waiting.iter().filter_map(|s| s.ask.as_ref()).map(|a| a.id.as_str()).collect();
        let shown = unfolded(self.unfolded.as_deref(), &asks).map(str::to_string);
        if shown != self.unfolded {
            // Its buttons stand where others were.
            self.shared.lock().unwrap().asks.hold();
            self.unfolded = shown;
        }
        if !waiting.is_empty() {
            group_title(ui, self.t("내 차례", "Your turn"), waiting.len(), hues().fire_text, None);
        }
        for (i, s) in waiting.into_iter().enumerate() {
            self.waiting_row(ui, s, i == 0);
        }
        for wanted in [Status::Working, Status::Done, Status::Resting] {
            let mut list: Vec<&Session> = snap.sessions.iter().filter(|s| s.status == wanted).collect();
            if list.is_empty() {
                continue;
            }
            // "Grouped" keeps the sessions of one project next to each other, newest project first.
            if self.settings.list_style == ListStyle::Grouped {
                let order: Vec<String> = list.iter().map(|s| s.project_name.clone()).collect();
                list.sort_by_key(|s| order.iter().position(|n| *n == s.project_name));
            }
            let new: Vec<Session> = list.iter().filter(|s| s.unseen).map(|s| (*s).clone()).collect();
            let title = match wanted {
                Status::Working => self.t("일하는 중", "At work"),
                Status::Resting => self.t("쉬는 중", "Resting"),
                _ if new.len() == list.len() => self.t("새로 끝났어요", "New results"),
                _ => self.t("끝났어요", "Finished"),
            };
            // One is quickly opened; several get a button of their own.
            let all = (new.len() > 1).then(|| self.t("모두 확인했어요", "I have seen them all"));
            if group_title(ui, title, list.len(), hues().dim, all) {
                self.look_at(&new);
            }
            for (i, s) in list.into_iter().enumerate() {
                self.session_row(ui, s, i == 0);
            }
        }
        ui.add_space(16.0);
        self.week_line(ui, snap);
    }

    /// What the button for opening does.
    pub fn open_tip(&self, s: &Session) -> String {
        if let Some(host) = &s.host {
            return host.name.clone();
        }
        if s.project_path == services::CLAUDE_APP {
            return self.t("Claude 앱 열기", "Open the Claude app").into();
        }
        format!("{} · {}", s.project_path, opener_name(&self.settings.opener))
    }

    /// The figure of a project; a click opens the picker under this session.
    fn figure_button(&mut self, ui: &mut egui::Ui, s: &Session, rect: egui::Rect, pose: Pose) {
        let resp = ui.interact(rect, ui.scope_id().with(("figure", &s.key)), Sense::click());
        crew::figure(self.figure_of(&s.project_name)).paint(ui.painter(), rect, pose, hues().bg);
        let tip = self.t("모습과 알림 바꾸기", "Change its figure and notifications");
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
        if resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.figure_editing = if self.figure_editing.as_deref() == Some(s.key.as_str()) { None } else { Some(s.key.clone()) };
        }
    }

    /// A session that needs the person: what it says is the largest. Of several requests only one is unfolded.
    fn waiting_row(&mut self, ui: &mut egui::Ui, s: &Session, is_first: bool) {
        let failed = s.status == Status::Failed;
        let folded = s.ask.as_ref().filter(|a| self.unfolded.as_ref() != Some(&a.id)).map(|a| a.id.clone());
        let mut unfold = false;
        if !is_first {
            let r = ui.available_rect_before_wrap();
            ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, hues().border));
        }
        // A click next to the buttons opens the talk, or a request that is folded.
        let row = ui.scope_builder(egui::UiBuilder::new().id_salt(("talk", &s.key)).sense(Sense::click()), |ui| Frame::NONE.inner_margin(Margin { left: 0, right: 0, top: if is_first { 6 } else { 13 }, bottom: 6 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(40.0, 42.0), Sense::hover());
                self.figure_button(ui, s, rect, if failed { Pose::Down } else { Pose::Wave });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if folded.is_some() {
                        unfold = quiet_button(ui, self.t("펼쳐서 답하기", "Open to answer"));
                    } else if failed && s.host.is_none() {
                        if quiet_button(ui, self.t("대화 열기", "Open the chat")) {
                            self.open_chat(s);
                        }
                    } else if can_open(s) || s.host.is_some() {
                        let label = match &s.host {
                            Some(host) => host.label(self.ko()),
                            None if s.project_path == services::CLAUDE_APP => self.t("Claude 열기", "Open Claude").into(),
                            None => self.t("프로젝트 열기", "Open project").into(),
                        };
                        // With an answer below, that is the first thing to do.
                        let failed = failed || s.ask.is_some();
                        let label = RichText::new(label).font(bold(13.0)).color(if failed { hues().text } else { hues().on_bright });
                        let b = egui::Button::new(label).min_size(Vec2::new(0.0, 32.0));
                        let b = if failed { b.fill(hues().bg).stroke(Stroke::new(1.0, hues().control_border)) } else { b.fill(hues().fire).stroke(Stroke::NONE) };
                        if ui.add(b).on_hover_text(self.open_tip(s)).clicked() {
                            self.go_to(s);
                        }
                    }
                    let detail = if failed { &s.last_text } else { &s.ask_detail }.replace('\n', " ");
                    // The whole request stands below.
                    let detail = if s.ask.is_some() { String::new() } else { detail };
                    let mono = |size| FontId::monospace(size);
                    let long = ui.painter().layout_no_wrap(detail.clone(), mono(13.0), hues().faint).size().x;
                    // A short command stands next to the question, a long one gets a line of its own.
                    let beside = !detail.is_empty() && long < (ui.available_width() - 260.0).min(300.0);
                    if beside {
                        ui.label(RichText::new(&detail).font(mono(13.0)).color(hues().faint));
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        if beside || detail.is_empty() {
                            // Both lines in the middle of the figure.
                            ui.add_space(1.0);
                        }
                        ui.add(egui::Label::new(RichText::new(self.state_text(s)).font(bold(16.5)).color(hues().text)).truncate());
                        let when = match s.waiting_since {
                            Some(at) if !failed => fmt_waited(at, self.ko()),
                            _ => fmt_ago(s.modified, self.ko()),
                        };
                        let when = match s.full.filter(|f| f.is_nearly_full()) {
                            Some(full) => format!("{when}, {}", full.text(self.ko())),
                            None => when,
                        };
                        let rest = if s.title.is_empty() { when } else { format!("{}, {when}", s.title) };
                        two_tones(ui, &s.project_name, hues().dim, &rest, hues().faint, 13.0);
                        if !beside && !detail.is_empty() {
                            let line = ui.add(egui::Label::new(RichText::new(&detail).font(mono(13.0)).color(hues().faint)).truncate());
                            line.on_hover_text(&detail);
                        }
                    });
                });
            });
        }));
        let does = if folded.is_some() { self.t("펼쳐서 답하기", "Open to answer") } else { self.t("대화 열기", "Open the chat") };
        let name = format!("{does}, {}", s.project_name);
        row.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        let clicked = row.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
        if let Some(id) = folded {
            ui.add_space(6.0);
            if clicked || unfold {
                self.unfolded = Some(id);
                self.shared.lock().unwrap().asks.hold();
                ui.ctx().request_repaint();
            }
        } else if clicked {
            self.open_chat(s);
        } else if let Some(ask) = &s.ask {
            self.request(ui, ask, 54);
        } else if failed && self.outbox.is_here(&s.key) || self.outbox.drafts.contains_key(&s.key) || self.outbox.sent.contains_key(&s.key) || self.outbox.returned.contains_key(&s.key) {
            Frame::NONE.inner_margin(Margin { left: 54, right: 0, top: 0, bottom: 12 }).show(ui, |ui| self.next_task(ui, s));
        }
        if self.figure_editing.as_deref() == Some(s.key.as_str()) {
            self.figure_picker(ui, &s.project_name);
        }
    }

    /// Everything that would be allowed, word for word, and the two answers.
    pub fn request(&mut self, ui: &mut egui::Ui, ask: &crate::ask::Ask, left: i8) {
        if let Some(all) = ask.questions() {
            return self.questions(ui, ask, &all, left);
        }
        if let Some(plan) = ask.plan() {
            return self.plan(ui, ask, &plan, left);
        }
        // Worked out once and not for every picture.
        type Text = std::sync::Arc<(String, Option<crate::ask::Change>)>;
        let id = ui.scope_id().with(("ask text", &ask.id));
        let text: Text = ui.data_mut(|d| d.get_temp_mut_or_insert_with(id, || std::sync::Arc::new((ask.full(), ask.change()))).clone());
        let (full, change) = &*text;
        let lines = full.lines().count();
        let calm = self.shot_path.is_some() || self.shared.lock().unwrap().asks.is_calm();
        let mut said = None;
        Frame::NONE.inner_margin(Margin { left, right: 0, top: 2, bottom: 14 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            Frame::NONE.fill(hues().card).corner_radius(8.0).inner_margin(Margin::symmetric(12, 9)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().id_salt(("ask", &ask.id)).max_height(230.0).auto_shrink([false, true]).show(ui, |ui| {
                    match change {
                        Some(change) => crate::reading::change(ui, change),
                        None => drop(ui.add(egui::Label::new(RichText::new(full).font(FontId::monospace(13.0)).color(hues().text)).wrap())),
                    }
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let size = Vec2::new(76.0, 30.0);
                    let allow = egui::Button::new(RichText::new(self.t("허락", "Allow")).font(bold(13.0)).color(hues().bg)).fill(hues().accent).min_size(size);
                    if ui.add_enabled(calm, allow).clicked() {
                        said = Some(Said::Allow);
                    }
                    let deny = egui::Button::new(RichText::new(self.t("거절", "Deny")).font(bold(13.0)).color(hues().text)).min_size(size);
                    if ui.add(deny).clicked() {
                        said = Some(Said::Deny);
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let reason = ask.reason();
                        if !reason.is_empty() {
                            let text = format!("{} {reason}", self.t("에이전트의 설명:", "The agent says:"));
                            ui.add(egui::Label::new(RichText::new(text).size(13.0).color(hues().dim)).truncate());
                        }
                        if ask.is_risky() {
                            let text = self.t("되돌리기 어려운 명령일 수 있어요. 끝까지 읽고 정해 주세요", "This may be hard to undo. Please read it to the end");
                            ui.add(egui::Label::new(RichText::new(text).size(13.0).color(hues().warn)).truncate());
                        } else if let Some((new, gone)) = change.as_ref().map(crate::ask::Change::count) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                let ko = self.ko();
                                let word = |n: usize, ko_word: &str, en_word: &str| if ko { format!("{ko_word} {n}줄") } else { format!("{n} {}{en_word}", if n == 1 { "line " } else { "lines " }) };
                                for (n, text, color) in [(new, word(new, "추가", "added"), hues().added), (gone, word(gone, "삭제", "removed"), hues().err)] {
                                    if n > 0 {
                                        ui.label(RichText::new(text).size(13.0).color(color));
                                    }
                                }
                            });
                        } else if lines > 12 {
                            let text = if self.ko() { format!("모두 {lines}줄이에요") } else { format!("{lines} lines in all") };
                            ui.label(RichText::new(text).size(13.0).color(hues().faint));
                        }
                    });
                });
            });
            // What it covers stands there in full: a rule for each part of a command.
            if let Some(always) = ask.always() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        let button = egui::Button::new(RichText::new(self.t("계속 허락", "Always allow")).font(bold(13.0)).color(hues().text)).min_size(Vec2::new(158.0, 30.0));
                        if ui.add_enabled(calm, button).clicked() {
                            said = Some(Said::Always);
                        }
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let text = if self.ko() { format!("{} 다시 묻지 않을 명령", always.place(true)) } else { format!("Never asked about again {}", always.place(false)) };
                            ui.label(RichText::new(text).size(13.0).color(hues().dim));
                            for rule in &always.rules {
                                ui.add(egui::Label::new(RichText::new(rule).font(FontId::monospace(13.0)).color(hues().text)).wrap());
                            }
                        });
                    });
                });
            }
        });
        if let Some(said) = said {
            self.answer(&ask.id, &said);
        }
        if !calm {
            ui.ctx().request_repaint_after(crate::ask::CALM);
        }
    }

    /// The whole plan, and the two ways on: go ahead, or say what should be different.
    fn plan(&mut self, ui: &mut egui::Ui, ask: &crate::ask::Ask, plan: &str, left: i8) {
        let calm = self.shot_path.is_some() || self.shared.lock().unwrap().asks.is_calm();
        let mut said = Vec::new();
        Frame::NONE.inner_margin(Margin { left, right: 0, top: 2, bottom: 14 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            Frame::NONE.fill(hues().card).corner_radius(8.0).inner_margin(Margin::symmetric(14, 11)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let lang = self.settings.language;
                let height = (ui.ctx().content_rect().height() - 330.0).clamp(200.0, 460.0);
                egui::ScrollArea::vertical().id_salt(("plan", &ask.id)).max_height(height).auto_shrink([false, true]).show(ui, |ui| crate::reading::words(ui, plan, lang));
            });
            ui.add_space(4.0);
            let mut own = ask.draft.given(0).own;
            let hint = self.t("고칠 점이 있으면 적어 주세요", "Say what should be different");
            let id = ui.scope_id().with(("own", &ask.id));
            let field = egui::TextEdit::multiline(&mut own).id(id).hint_text(hint).desired_rows(2).char_limit(4000).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 7)).font(FontId::proportional(14.0));
            if ui.add(field).changed() {
                said.push(Said::Write(0, own.clone()));
            }
            ui.add_space(2.0);
            let words = !own.trim().is_empty();
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // The next thing to do is gold. With words in the field that is to send them.
                    let button = |text: &str, next: bool| {
                        let label = RichText::new(text).font(bold(13.0)).color(if next { hues().bg } else { hues().faint });
                        egui::Button::new(label).fill(if next { hues().accent } else { hues().track }).min_size(Vec2::new(76.0, 32.0))
                    };
                    let go = ui.add_enabled(calm && !words, button(self.t("진행", "Go ahead"), !words));
                    if go.on_disabled_hover_text(self.t("적은 말을 먼저 보내거나 지워 주세요", "Send or delete your words first")).clicked() {
                        said.push(Said::Allow);
                    }
                    if ui.add_enabled(calm && words, button(self.t("고칠 점 보내기", "Send changes"), words)).clicked() {
                        said.push(Said::Next(0));
                    }
                    let text = if words {
                        self.t("Claude가 읽고 계획을 고쳐요", "Claude reads this and changes the plan")
                    } else {
                        self.t("진행해도 허락이 필요한 일은 그때마다 물어요", "Claude still asks for each permission that it needs")
                    };
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(RichText::new(text).size(13.0).color(hues().dim)).truncate()));
                });
            });
        });
        for said in &said {
            self.answer(&ask.id, said);
        }
        if !said.is_empty() {
            ui.ctx().request_repaint();
        }
        if !calm {
            ui.ctx().request_repaint_after(crate::ask::CALM);
        }
    }

    /// The question that the person is at, with its answers, or all of the answers before they go out.
    fn questions(&mut self, ui: &mut egui::Ui, ask: &crate::ask::Ask, all: &[Question], left: i8) {
        let calm = self.shot_path.is_some() || self.shared.lock().unwrap().asks.is_calm();
        let (at, of) = (ask.draft.at, all.len());
        let mut said = Vec::new();
        let gold = |text: &str, ready: bool| egui::Button::new(RichText::new(text).font(bold(13.0)).color(if ready { hues().bg } else { hues().faint })).fill(if ready { hues().accent } else { hues().track }).min_size(Vec2::new(76.0, 32.0));
        let plain = |text: &str| egui::Button::new(RichText::new(text).font(bold(13.0)).color(hues().text)).min_size(Vec2::new(76.0, 32.0));
        Frame::NONE.inner_margin(Margin { left, right: 0, top: 2, bottom: 14 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            if of > 1 {
                let name = all.get(at).map_or(self.t("이렇게 답할게요", "Your answers"), |q| &q.header);
                pixel_steps(ui, at, of, name);
            }
            let Some(q) = all.get(at) else {
                Frame::NONE.fill(hues().card).corner_radius(8.0).inner_margin(Margin::symmetric(12, 9)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for (i, q) in all.iter().enumerate() {
                        let format = |font_id, color| egui::TextFormat { font_id, color, ..Default::default() };
                        let mut text = egui::text::LayoutJob::default();
                        text.append(&q.text, 0.0, format(FontId::proportional(13.0), hues().dim));
                        text.append(&format!("\n{}", q.answer(&ask.draft.given(i))), 0.0, format(bold(14.0), hues().text));
                        ui.add(egui::Label::new(text).wrap());
                    }
                });
                ui.horizontal(|ui| {
                    if ui.add(plain(self.t("고치기", "Change"))).clicked() {
                        said.push(Said::Back(at));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add_enabled(calm, gold(self.t("보내기", "Send"), true)).clicked() {
                            said.push(Said::Next(at));
                        }
                    });
                });
                return;
            };
            let given = ask.draft.given(at);
            ui.add(egui::Label::new(RichText::new(&q.text).size(14.0).color(hues().text)).wrap());
            if q.many {
                ui.label(RichText::new(self.t("여러 개를 골라도 돼요", "You can pick more than one")).size(13.0).color(hues().faint));
            }
            for (i, (label, more)) in q.options.iter().enumerate() {
                let on = given.picked.contains(&i);
                let mut text = egui::text::LayoutJob::default();
                let format = |font_id, color| egui::TextFormat { font_id, color, ..Default::default() };
                // Room for the box.
                let left = if q.many || on { 22.0 } else { 0.0 };
                text.append(label, left, format(bold(13.0), hues().text));
                if !more.is_empty() {
                    text.append("\n", 0.0, format(FontId::proportional(13.0), hues().dim));
                    text.append(more, left, format(FontId::proportional(13.0), hues().dim));
                }
                let button = egui::Button::new(text).wrap().right_text("").min_size(Vec2::new(ui.available_width(), 32.0));
                let resp = ui.add_enabled(calm, button);
                if q.many || on {
                    let spot = egui::Rect::from_center_size(egui::pos2(resp.rect.left() + 16.0, resp.rect.center().y), Vec2::splat(12.0));
                    ui.painter().rect_filled(spot, 2.5, if on { hues().accent } else { hues().faint });
                    if !on {
                        ui.painter().rect_filled(spot.shrink(1.5), 1.5, hues().bg);
                    }
                }
                if q.many {
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, calm, on, label));
                }
                if resp.clicked() {
                    said.push(Said::Pick(at, i));
                }
            }
            let ready = q.is_answered(&given);
            let next = if of > 1 { self.t("다음", "Next") } else { self.t("보내기", "Send") };
            ui.horizontal(|ui| {
                if at > 0 && ui.add(plain(self.t("이전", "Back"))).clicked() {
                    said.push(Said::Back(at));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // One click on an answer goes on by itself.
                    let go = ui.add_enabled(calm && ready, gold(next, ready)).clicked();
                    let mut own = given.own.clone();
                    let hint = self.t("직접 쓰기", "Write my own");
                    let id = ui.scope_id().with(("own", &ask.id, at));
                    let field = egui::TextEdit::singleline(&mut own).id(id).hint_text(hint).char_limit(1000).desired_width(ui.available_width()).margin(Margin::symmetric(10, 7)).font(FontId::proportional(14.0));
                    let field = ui.add(field);
                    if self.write_to.as_deref() == Some(ask.id.as_str()) {
                        self.write_to = None;
                        field.request_focus();
                        field.scroll_to_me(Some(Align::Center));
                    }
                    if field.changed() {
                        said.push(Said::Write(at, own));
                    }
                    if go || field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        said.push(Said::Next(at));
                    }
                });
            });
        });
        for said in &said {
            self.answer(&ask.id, said);
        }
        if !said.is_empty() {
            ui.ctx().request_repaint();
        }
        if !calm {
            ui.ctx().request_repaint_after(crate::ask::CALM);
        }
    }

    fn figure_picker(&mut self, ui: &mut egui::Ui, project: &str) {
        let title = self.t("이 프로젝트의 모습", "How this project looks");
        let own = crew::number(project);
        let now = self.figure_of(project);
        let mut picked = None;
        let mut tell = self.settings.tell(project);
        card(ui, |ui| {
            ui.label(RichText::new(title).color(hues().dim).size(13.0));
            ui.horizontal_wrapped(|ui| {
                // The one that belongs to the name comes first.
                for n in (0..24).map(|i| own.wrapping_add(i)) {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
                    if n == now || resp.hovered() {
                        ui.painter().rect_filled(rect, CornerRadius::same(8), if n == now { hues().selected } else { hues().card_hi });
                    }
                    crew::figure(n).paint(ui.painter(), rect.shrink(5.0), Pose::Sit, hues().bg);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        picked = Some(n);
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(self.t("이 프로젝트의 알림", "Notifications of this project")).color(hues().dim).size(13.0));
                for choice in Tell::ALL {
                    ui.selectable_value(&mut tell, choice, choice.name(self.settings.language));
                }
            });
        });
        if tell != self.settings.tell(project) {
            self.settings.tell_projects.insert(project.to_string(), tell);
            self.save_settings();
        }
        if let Some(n) = picked {
            if n == own {
                self.settings.figures.remove(project);
            } else {
                self.settings.figures.insert(project.to_string(), n);
            }
            self.figure_editing = None;
            self.save_settings();
        }
        ui.add_space(6.0);
    }

    /// A session that needs nothing. A click opens the talk with it, and the buttons show while the pointer is on the row.
    fn session_row(&mut self, ui: &mut egui::Ui, s: &Session, is_first: bool) {
        let ko = self.ko();
        let quiet = s.status == Status::Resting;
        let open = self.details.contains(&s.key);
        let mut title = s.title.clone();
        if !s.helpers.is_empty() {
            title = format!("{title}{}{} {}", if title.is_empty() { "" } else { " · " }, self.t("도우미", "Helpers"), s.helpers.len());
        }
        // What came of it, or what it was seen to do last. The title then moves up, next to the name.
        let mut below = if s.status == Status::Done { notify::plain_start(&s.last_text, 120) } else { String::new() };
        if s.still_since.is_some() {
            below = if s.ask_detail.is_empty() { s.activity.clone() } else { format!("{}: {}", s.activity, s.ask_detail) };
        }
        let beside = if below.is_empty() { below = title; String::new() } else { title };
        let state = self.state_text(s);
        // The title of the group says that it is done or rests.
        let news = match s.status {
            Status::Done => s.changed.text(ko),
            Status::Resting => String::new(),
            _ => state.clone(),
        };
        // Only when it matters; the details always have it.
        let full = s.full.filter(|f| f.is_nearly_full() && !quiet).map(|f| f.text(ko)).unwrap_or_default();

        let two = !below.is_empty() || !news.is_empty();
        let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 0.0);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), if two { 52.0 } else { 42.0 }), Sense::click());
        ui.spacing_mut().item_spacing.y = gap;
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}, {}, {state}", s.project_name, s.title)));
        // Also for somebody who goes through the page with the keyboard.
        let within = ui.scope_id().with(("within", &s.key));
        let is_lit = ui.rect_contains_pointer(rect) || resp.has_focus() || ui.data(|d| d.get_temp(within)).unwrap_or(false);
        if is_lit || open {
            ui.painter().rect_filled(rect.expand2(Vec2::new(8.0, 0.0)), 8.0, hues().card);
        } else if !is_first {
            ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, hues().border));
        }

        let (left, right) = (rect.left() + 54.0, rect.right());
        let (upper, lower) = if two { (rect.top() + 17.0, rect.top() + 36.0) } else { (rect.center().y, rect.center().y) };
        let painter = ui.painter().clone();
        let words = |text: &str, font: FontId, color: Color32, most: f32| {
            let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(most.max(0.0));
            painter.layout_job(job)
        };
        let small = || FontId::proportional(13.0);
        // From the right: what it does, and below that since when.
        let when = words(&fmt_ago(s.modified, ko), small(), hues().faint, 90.0);
        let news = words(&news, small(), hues().dim, 170.0);
        let full = words(&full, small(), hues().warn, 120.0);
        let put = |x: f32, y: f32, galley: &std::sync::Arc<egui::Galley>| {
            painter.galley(egui::pos2(x, y - galley.size().y / 2.0), galley.clone(), hues().dim);
        };
        let has_news = news.size().x > 0.0;
        put(right - news.size().x, upper, &news);
        let y = if has_news { lower } else { rect.center().y };
        let mut line = right - when.size().x;
        put(line, y, &when);
        if full.size().x > 0.0 {
            line -= full.size().x + 12.0;
            put(line, y, &full);
        }
        let mut end = line.min(right - news.size().x) - 16.0;

        let (mut more, mut go) = (false, false);
        if is_lit || open {
            let room = egui::Rect::from_min_max(egui::pos2(left, rect.top()), egui::pos2(end, rect.bottom()));
            // A child of its own, so that the next row does not move up to it.
            let mut part = ui.new_child(egui::UiBuilder::new().id_salt(("buttons", &s.key)).max_rect(room).layout(Layout::right_to_left(Align::Center)));
            let hit = press(&mut part, None, if open { self.t("접기", "Fold") } else { self.t("자세히", "Details") }, hues().text);
            (more, end) = (hit.clicked(), hit.rect.left() - 14.0);
            // The row counts too: when Tab leaves it, the buttons have to be there already to be the next.
            let mut has_focus = resp.has_focus() || hit.has_focus();
            if can_open(s) {
                let label = if s.project_path == services::CLAUDE_APP { self.t("Claude 열기", "Open Claude") } else { self.t("프로젝트 열기", "Open project") };
                let hit = press(&mut part, None, label, hues().text).on_hover_text(self.open_tip(s));
                (go, end) = (hit.clicked(), hit.rect.left() - 14.0);
                has_focus |= hit.has_focus();
            }
            ui.data_mut(|d| d.insert_temp(within, has_focus));
        }

        let ink = if quiet { hues().dim } else { hues().text };
        let name = words(&s.project_name, bold(14.0), ink, end - left);
        let y = if below.is_empty() { rect.center().y } else { upper };
        put(left, y, &name);
        let next = left + name.size().x + 10.0;
        if !beside.is_empty() && end - next > 40.0 {
            put(next, y, &words(&beside, small(), hues().faint, end - next));
        }
        let line = words(&below, small(), if quiet { hues().faint } else { hues().dim }, end - left);
        put(left, lower, &line);
        // The title stands in full below when there was no room for all of it.
        let is_cut = line.elided || !beside.is_empty();
        let figure = egui::Rect::from_center_size(egui::pos2(rect.left() + 20.0, rect.center().y), Vec2::new(40.0, 20.0));
        self.figure_button(ui, s, figure, if quiet { Pose::Sleep } else { Pose::Sit });
        if s.unseen {
            icons::paint(&painter, Icon::New, egui::Rect::from_center_size(figure.right_top() + Vec2::new(-3.0, -3.0), Vec2::splat(8.0)), hues().accent);
        }

        if go {
            self.look_at(std::slice::from_ref(s));
            services::open_project(&s.project_path, &self.settings.opener);
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.open_chat(s);
        }
        if more {
            if self.details.remove(&s.key) {
                self.reading.remove(&s.key);
            } else {
                self.details.insert(s.key.clone());
                if s.unseen {
                    self.reading.insert(s.key.clone());
                    self.look_at(std::slice::from_ref(s));
                }
            }
        }
        if open {
            self.session_facts(ui, s, (54, 60), is_cut);
            Frame::NONE.inner_margin(Margin { left: 54, right: 60, top: 0, bottom: 12 }).show(ui, |ui| self.next_task(ui, s));
        }
        if self.figure_editing.as_deref() == Some(s.key.as_str()) {
            self.figure_picker(ui, &s.project_name);
        }
    }

    /// The model, what it has used and what it has changed.
    pub fn session_facts(&self, ui: &mut egui::Ui, s: &Session, (left, right): (i8, i8), has_title: bool) {
        let lang = self.settings.language;
        let ko = self.ko();
        Frame::NONE.inner_margin(Margin { left, right, top: 4, bottom: 8 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            if has_title && !s.title.is_empty() {
                ui.add(egui::Label::new(RichText::new(&s.title).size(14.0).color(hues().text)).wrap());
            }
            let mut parts = vec![s.origin.clone()];
            if !s.model.is_empty() {
                parts.push(model_name(&s.model));
            }
            if s.spent.tokens() > 0 {
                parts.push(amounts(&s.spent, lang));
            }
            let line = ui.label(RichText::new(parts.join(" · ")).size(13.0).color(hues().dim));
            if s.helpers_spent.tokens() > 0 {
                let part = amounts(&s.helpers_spent, lang);
                line.on_hover_text(if ko { format!("도우미가 쓴 {part} 포함") } else { format!("Includes {part} of its helpers") });
            }
            ui.horizontal(|ui| {
                let hint = tr(lang, "최근 30분 활동", "Activity in the last 30 minutes");
                activity_pixels(ui, &s.pulse, hues().accent, hint);
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(hint).size(13.0).color(hues().faint)).truncate());
            });
            if let Some(full) = s.full {
                ui.horizontal(|ui| {
                    pixel_bar(ui, full.percent.into(), if full.is_nearly_full() { hues().warn } else { hues().accent });
                    ui.add_space(4.0);
                    let hint = if full.sums_up { tr(lang, "다 차면 앞 내용이 요약돼요", "What was said before gets summed up when it is full") } else { "" };
                    let text = [full.text(ko).as_str(), hint].join(if hint.is_empty() { "" } else { ". " });
                    ui.add(egui::Label::new(RichText::new(text).size(13.0).color(hues().faint)).truncate());
                });
            }
            let changed = s.changed.list(&s.project_path);
            if !changed.is_empty() {
                let title = format!("{} {}", tr(lang, "마지막 일에서 바꾼", "Last changed"), s.changed.text(ko));
                ui.label(RichText::new(title).size(13.0).color(hues().dim));
                const SHOWN: usize = 8;
                for (path, lines) in changed.iter().take(SHOWN) {
                    let size = Vec2::new(ui.available_width(), 17.0);
                    ui.allocate_ui(size, |ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(lines).size(13.0).color(hues().dim));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.add(egui::Label::new(RichText::new(path).font(FontId::monospace(13.0)).color(hues().faint)).truncate());
                            });
                        });
                    });
                }
                if changed.len() > SHOWN {
                    let more = changed.len() - SHOWN;
                    ui.label(RichText::new(if ko { format!("외 {more}개") } else { format!("and {more} more") }).size(13.0).color(hues().faint));
                }
            }
            for sub in &s.helpers {
                two_tones(ui, &format!("{}: {}", tr(lang, "도우미", "Helper"), sub.activity), hues().dim, &fmt_ago(sub.modified, ko), hues().faint, 13.0);
            }
        });
    }

    /// Why words came back.
    pub fn why_text(&self, why: &Why) -> String {
        match why {
            Why::NotTaken => self.t("세션이 받지 않아서 글을 되돌려 놓았어요", "The session did not take this, so here it is again").to_string(),
            Why::Stopped => self.t("직접 멈춘 세션이에요. 세션이 열린 곳에서 한 번 말을 건 다음에 다시 보내 주세요", "You stopped this session. Say something where it is open first, then send this again").to_string(),
            Why::Removed => self.t("시작하기 전에 멈춰서 글을 되돌려 놓았어요", "It was stopped before this began, so here it is again").to_string(),
            Why::Closed => self.t("세션이 닫혀서 글을 되돌려 놓았어요", "The session was closed, so here it is again").to_string(),
            Why::NoCodex => self.t("이 컴퓨터에서 Codex를 찾지 못해서 글을 되돌려 놓았어요", "There is no Codex on this computer to hand this to, so here it is again").to_string(),
            Why::OldCodex => self.t("이 Codex는 다른 앱의 말을 받지 못해요. Codex를 업데이트한 다음에 다시 보내 주세요", "This Codex cannot take words from another app yet. Update Codex, then send this again").to_string(),
            Why::TooLong => self.t("글이 너무 길어서 넣지 못했어요. 파일로 저장하고 그 위치를 알려 주세요", "This text is too long to go in here. Save it as a file and tell the agent where it is").to_string(),
            Why::Other(e) => format!("{} {e}", self.t("보내지 못했어요:", "Could not send this:")),
        }
    }

    /// A field for what this session is to do next, or what became of it. Nothing if the session cannot take it.
    fn next_task(&mut self, ui: &mut egui::Ui, s: &Session) {
        let is_codex = send::is_codex(&s.key) && !crate::wsl::is_inside(&s.key);
        if !is_codex && (!self.settings.send_tasks || !crate::guide::takes_words(s)) {
            return;
        }
        let busy = s.status == Status::Working;
        ui.spacing_mut().item_spacing.y = 6.0;
        if let Some(message) = self.outbox.sent.get(&s.key) {
            let step = message.step;
            let mut back = false;
            Frame::NONE.fill(hues().card_hi).corner_radius(8.0).inner_margin(Margin::symmetric(12, 9)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().id_salt(("sent", &s.key)).max_height(110.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&message.text).size(13.0).color(hues().text)).wrap());
                });
                ui.horizontal(|ui| {
                    let text = match step {
                        send::Step::Sent => self.t("보내는 중", "Sending"),
                        send::Step::Begun => self.t("시작했어요", "It has begun"),
                        send::Step::Taken if s.status == Status::YourTurn => self.t("받았어요. 질문에 답하면 그다음에 시작해요", "It has this and begins once you have answered the question"),
                        send::Step::Taken if busy => self.t("받았어요. 지금 일이 끝나면 시작해요", "It has this and begins when the current work is done"),
                        send::Step::Taken => self.t("받았어요. 곧 시작해요", "It has this and is about to begin"),
                    };
                    ui.label(RichText::new(text).size(13.0).color(hues().accent));
                    if self.outbox.can_come_back(&s.key) {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| back = quiet_button(ui, self.t("되돌리기", "Take it back")));
                    }
                });
            });
            if back {
                self.outbox.take_back(&s.key, None);
            }
            return;
        }
        let here = self.outbox.is_here(&s.key);
        let mut draft = self.outbox.drafts.get(&s.key).cloned().unwrap_or_default();
        let faint = |ui: &mut egui::Ui, text: &str, color| ui.add(egui::Label::new(RichText::new(text).size(13.0).color(color)).wrap());
        if !here && draft.is_empty() {
            if !is_codex {
                faint(ui, &self.how_to_connect(s), hues().faint);
            }
            return;
        }
        let id = ui.scope_id().with(("next", &s.key));
        let ko = self.ko();
        // Files that go along are only seen in the chat.
        self.outbox.takes_paste(ui, &s.key, id, &draft, ko, false);
        if let Some(why) = self.outbox.returned.get(&s.key) {
            faint(ui, &self.why_text(why), hues().warn);
        }
        let send_key = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Enter);
        // Before the field sees it, which would begin a new line.
        let by_key = ui.memory(|m| m.has_focus(id)) && ui.input_mut(|i| i.consume_shortcut(&send_key));
        let hint = self.t("다음에 할 일을 적어 주세요", "Write what it should do next");
        let in_line = self.stands_in_line(&s.key, Some(s.status));
        if let Some(line) = self.lines.get(&s.key) {
            let n = line.items.len();
            let text = match (self.ko(), line.halt.is_some()) {
                (true, _) if line.waits() => format!("다음 할 일 {n}개가 한도가 풀리면 이어서 나가요"),
                (false, _) if line.waits() => format!("Tasks in the queue: {n}. They go on once the limit is free"),
                (true, false) => format!("다음 할 일 {n}개. 대화에서 보고 바꿀 수 있어요"),
                (true, true) => format!("다음 할 일 {n}개가 멈춰 있어요. 대화에서 이어서 보낼 수 있어요"),
                (false, false) => format!("Tasks in the queue: {n}. The chat shows them"),
                (false, true) => format!("Tasks in the queue: {n}. They have halted, and the chat lets them go on"),
            };
            faint(ui, &text, if line.halt.is_some() && !line.waits() { hues().warn } else { hues().faint });
        }
        let field = egui::TextEdit::multiline(&mut draft).id(id).hint_text(hint).desired_rows(2).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 7)).font(FontId::proportional(14.0));
        let height = (ui.ctx().content_rect().height() * 0.4).max(90.0);
        let changed = egui::ScrollArea::vertical().id_salt(("next", &s.key)).max_height(height).auto_shrink([false, true]).show(ui, |ui| ui.add(field).changed()).inner;
        if changed {
            self.outbox.returned.remove(&s.key);
            if draft.is_empty() {
                self.outbox.drafts.remove(&s.key);
            } else {
                self.outbox.drafts.insert(s.key.clone(), draft.clone());
            }
        }
        let trouble = self.outbox.trouble(&s.key, &draft);
        let ready = trouble.is_none() && here && !self.lines.is_full(&s.key);
        let mut send = by_key;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = RichText::new(if in_line { self.t("줄에 넣기", "Queue") } else { self.t("보내기", "Send") }).font(bold(13.0)).color(if ready { hues().bg } else { hues().faint });
                let button = egui::Button::new(label).fill(if ready { hues().accent } else { hues().track }).min_size(Vec2::new(76.0, 32.0));
                let button = ui.add_enabled(ready, button).on_hover_text(if cfg!(windows) { "Ctrl+Enter" } else { "⌘ Enter" });
                send |= button.clicked();
                let (text, color) = match trouble {
                    _ if !here => (self.t("세션을 다시 열면 보낼 수 있어요", "Open the session again to send this"), hues().warn),
                    Some(send::Trouble::Command) => (self.t("/로 시작하는 명령은 세션이 열린 곳에서만 할 수 있어요", "Commands that start with / only work where the session is open"), hues().warn),
                    _ if s.status == Status::YourTurn => (self.t("질문에 답하고 그 일이 끝나면 차례대로 시작해요", "It begins after your answer, once that work is done"), hues().dim),
                    _ if self.lines.waits(&s.key) => (self.t("한도가 풀리면 차례대로 시작해요", "They begin one after the other, once the limit is free"), hues().dim),
                    _ if in_line => (self.t("지금 일이 잘 끝나면 차례대로 시작해요", "They begin one after the other, once the current work has ended well"), hues().dim),
                    _ => (self.t("바로 시작해요. 허락이 필요한 일은 그때마다 물어요", "It begins at once, and still asks for each permission that it needs"), hues().dim),
                };
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(RichText::new(text).size(13.0).color(color)).truncate()));
            });
        });
        if send && ready {
            self.look_at(std::slice::from_ref(s));
            self.say(&s.key, Some(s.status));
            ui.ctx().request_repaint();
        }
    }

    /// One line with the weekly totals; the Stats page has the details.
    fn week_line(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let s = &snap.stats;
        let week = amounts(&s.week(), self.settings.language);
        let text = if self.ko() { format!("최근 7일: {week} · 세션 {}개", s.sessions) } else { format!("Last 7 days: {week} · {} sessions", s.sessions) };
        let find = ui.horizontal(|ui| {
            ui.label(RichText::new(text).size(13.0).color(hues().dim));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| quiet_button(ui, self.t("지난 세션 찾기", "Find a past session"))).inner
        });
        if find.inner {
            self.finding = Some(Finding::start(self.settings.watch_codex, true, ui.ctx().clone()));
        }
    }

    /// In the place of the list: sessions from before, and a button that goes on with one.
    fn find_page(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let lang = self.settings.language;
        let ko = self.ko();
        let Some(mut finding) = self.finding.take() else { return };
        let mut close = ui.input(|i| i.key_pressed(egui::Key::Escape));
        ui.horizontal(|ui| {
            // As high as the field, so that the button stands in the middle of it.
            ui.set_min_height(31.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close |= back_button(ui, tr(lang, "목록으로", "Back to the list"));
                ui.add_space(6.0);
                let hint = tr(lang, "제목, 프로젝트, 나눈 말", "Title, project or anything that was said");
                let field = egui::TextEdit::singleline(&mut finding.words).hint_text(hint).desired_width(ui.available_width()).margin(Margin::symmetric(10, 7)).font(FontId::proportional(14.0));
                let field = ui.add(field);
                // Ready to type, but another field on the page may take the keys.
                if ui.memory(|m| m.focused().is_none()) {
                    field.request_focus();
                }
            });
        });
        ui.add_space(8.0);
        match finding.found() {
            None => {
                ui.label(RichText::new(tr(lang, "기록을 읽고 있어요", "Reading the transcripts")).size(13.0).color(hues().dim));
            }
            Some(found) if found.is_empty() && finding.reads() => {
                ui.label(RichText::new(tr(lang, "나눈 말을 읽고 있어요", "Reading what was said")).size(13.0).color(hues().dim));
            }
            Some(found) if found.is_empty() => {
                ui.label(RichText::new(tr(lang, "맞는 세션이 없어요", "No session fits")).size(13.0).color(hues().dim));
            }
            Some(found) => {
                const SHOWN: usize = 60;
                let wanted = Wanted::new(&finding.words);
                let (mut go, mut goes_on) = (None, None);
                for (p, hits) in found.iter().take(SHOWN) {
                    let open = snap.sessions.iter().find(|s| s.open && s.key == p.key);
                    let mut here = false;
                    if self.past_row(ui, p, open, &mut finding.said, &mut here) {
                        go = Some((p, None));
                    }
                    if here {
                        goes_on = Some(p);
                    }
                    let shown = if finding.wide.contains(&p.key) { hits.len() } else { HITS };
                    for hit in hits.iter().take(shown) {
                        if hit_row(ui, p, hit, &wanted, lang) {
                            go = Some((p, Some(hit)));
                        }
                    }
                    if hits.len() > shown {
                        let more = hits.len() - shown;
                        ui.horizontal(|ui| {
                            ui.add_space(HIT_IN);
                            if quiet_button(ui, &if ko { format!("{more}곳 더 보기") } else { format!("Show {more} more") }) {
                                finding.wide.insert(p.key.clone());
                            }
                        });
                    }
                    if !hits.is_empty() {
                        ui.add_space(6.0);
                    }
                }
                if finding.reads() && !wanted.is_empty() {
                    ui.label(RichText::new(tr(lang, "나눈 말을 더 읽고 있어요", "Still reading what was said")).size(13.0).color(hues().faint));
                }
                if let Some(p) = goes_on {
                    self.go_on_beside(&p.session(), &p.command());
                } else if let Some((p, hit)) = go {
                    let s = snap.sessions.iter().find(|s| s.key == p.key).cloned().unwrap_or_else(|| p.session());
                    match hit {
                        Some(h) => self.open_chat_at(&s, Goal { id: h.id, down: h.down, wanted, call: None }),
                        None => self.open_chat(&s),
                    }
                }
                if found.len() > SHOWN {
                    let more = found.len() - SHOWN;
                    let text = if ko { format!("{more}개가 더 있어요. 더 적으면 줄어들어요") } else { format!("{more} more. Type more to narrow it down") };
                    ui.label(RichText::new(text).size(13.0).color(hues().faint));
                }
            }
        }
        ui.add_space(12.0);
        if !close {
            self.finding = Some(finding);
        }
    }

    fn past_row(&mut self, ui: &mut egui::Ui, p: &Past, open: Option<&Session>, said: &mut Option<(String, String)>, here: &mut bool) -> bool {
        let lang = self.settings.language;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}, {}", p.project, p.title)));
        if ui.rect_contains_pointer(rect) {
            ui.painter().rect_filled(rect.expand2(Vec2::new(8.0, 0.0)), 8.0, hues().card);
        }
        let figure = egui::Rect::from_center_size(egui::pos2(rect.left() + 20.0, rect.center().y), Vec2::new(40.0, 20.0));
        crew::figure(self.figure_of(&p.project)).paint(ui.painter(), figure, if open.is_some() { Pose::Sit } else { Pose::Sleep }, hues().bg);
        // From the right: the buttons, the time, then the title with what is left.
        let inner = egui::Rect::from_min_max(egui::pos2(rect.left() + 54.0, rect.top()), rect.max);
        let row = &mut ui.new_child(egui::UiBuilder::new().id_salt(("past", &p.key)).max_rect(inner).layout(Layout::right_to_left(Align::Center)));
        row.spacing_mut().item_spacing.x = 10.0;
        if let Some(s) = open {
            if row.button(self.t("켜져 있어요", "Is open")).on_hover_text(self.open_tip(s)).clicked() {
                self.go_to(s);
            }
        } else if p.is_there() {
            let tip = format!("{}\n{}", p.folder, p.command());
            let goes_on = row.button(self.t("이어서 하기", "Go on")).on_hover_text(tip).clicked();
            if goes_on && self.runs_beside(&p.folder) {
                *here = true;
            } else if goes_on {
                let text = match services::run_in_terminal(&p.folder, &p.command()) {
                    Ok(()) => self.t("터미널을 열었어요", "Opened a terminal").to_string(),
                    Err(e) => format!("{} {e}", self.t("터미널을 열지 못했어요:", "Could not open a terminal:")),
                };
                *said = Some((p.key.clone(), text));
            }
            if quiet_button(row, self.t("명령 복사", "Copy command")) {
                services::copy_text(&p.command());
                *said = Some((p.key.clone(), self.t("복사했어요", "Copied").into()));
            }
        } else {
            row.label(RichText::new(self.t("폴더가 없어졌어요", "The folder is gone")).size(13.0).color(hues().faint)).on_hover_text(&p.folder);
        }
        let note = said.as_ref().filter(|(key, _)| *key == p.key).map(|(_, text)| text.clone());
        row.label(RichText::new(note.clone().unwrap_or_else(|| fmt_ago(p.at, lang == Lang::Ko))).size(13.0).color(if note.is_some() { hues().text } else { hues().faint }));
        row.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let size = Vec2::new(130.0, 20.0);
            ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_width(size.x);
                ui.add(egui::Label::new(RichText::new(&p.project).font(bold(14.0)).color(hues().text)).selectable(false).truncate());
            });
            ui.add(egui::Label::new(RichText::new(&p.title).size(13.0).color(hues().dim)).selectable(false).truncate());
        });
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    fn empty_state(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let (hint, mon) = (
            self.t("Claude Code나 Codex에 일을 맡기면 몇 초 안에 여기로 와요", "Give Claude Code or Codex something to do, and it joins here within seconds"),
            self.t("터미널, 데스크톱 앱, 편집기 안의 세션을 모두 봐요", "Sessions in terminals, desktop apps and editors all count"),
        );
        card(ui, |ui| {
            ui.label(RichText::new(hint).size(14.0).color(hues().text));
            ui.label(RichText::new(mon).size(13.0).color(hues().dim));
        });
        ui.add_space(12.0);
        self.week_line(ui, snap);
    }
}

/// So many places are shown for each session at first, and where they begin.
const HITS: usize = 2;
const HIT_IN: f32 = 54.0;

/// Something that was said and fits. A click goes there.
fn hit_row(ui: &mut egui::Ui, p: &Past, hit: &crate::search::Hit, wanted: &Wanted, lang: Lang) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect.with_min_x(rect.left() + HIT_IN - 8.0).expand2(Vec2::new(8.0, 0.0)), 7.0, hues().card_hi);
    }
    let who = match p.agent {
        _ if hit.mine => tr(lang, "나", "You"),
        Agent::Claude => "Claude",
        Agent::Codex => "Codex",
    };
    let small = FontId::proportional(13.0);
    let from = rect.left_center() + Vec2::new(HIT_IN, 0.0);
    ui.painter().text(from, egui::Align2::LEFT_CENTER, who, small.clone(), hues().faint);
    let when = hit.when.map(|w| w.format(if w.date_naive() == chrono::Local::now().date_naive() { "%H:%M" } else { "%Y-%m-%d" }).to_string()).unwrap_or_default();
    let time = ui.painter().text(rect.right_center(), egui::Align2::RIGHT_CENTER, when, small, hues().faint);
    let from = from + Vec2::new(50.0, 0.0);
    let mut job = egui::text::LayoutJob::simple_singleline(hit.line.clone(), FontId::proportional(13.0), hues().dim);
    job.wrap = egui::text::TextWrapping::truncate_at_width((time.left() - from.x - 12.0).max(40.0));
    let words = ui.painter().layout_job(crate::search::light_up(job, wanted));
    ui.painter().galley(from - Vec2::new(0.0, words.size().y / 2.0), words, hues().dim);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{who}: {}", hit.line)));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_stands_in_the_middle_of_a_wide_window() {
        let at = |wide: f32, sides| {
            let r = middle(egui::Rect::from_min_size(egui::pos2(84.0, 10.0), Vec2::new(wide, 500.0)), sides, PAGE);
            (r.left() - 84.0, r.width())
        };
        // No room to waste: from one side to the other.
        assert_eq!(at(676.0, [24.0; 2]), (24.0, 628.0));
        assert_eq!(at(1048.0, [24.0; 2]), (24.0, PAGE));
        // As much free on the left as on the right, however wide the window is.
        assert_eq!(at(1428.0, [24.0; 2]), (214.0, PAGE));
        assert_eq!(at(3000.0, [24.0; 2]), (1000.0, PAGE));
        assert_eq!(at(1210.0, [0.0, 10.0]), (100.0, PAGE));
        assert_eq!(at(20.0, [24.0; 2]).1, 0.0);
    }

    #[test]
    fn a_request_stays_unfolded_until_it_is_answered() {
        assert_eq!(unfolded(None, &["a", "b"]), Some("a"));
        // A new one above it does not take its place, or a click could mean the wrong one.
        assert_eq!(unfolded(Some("b"), &["new", "a", "b"]), Some("b"));
        assert_eq!(unfolded(Some("b"), &["a", "c"]), Some("a"));
        assert_eq!(unfolded(Some("b"), &[]), None);
    }

    #[test]
    fn unknown_prices_are_not_hidden() {
        let t = |usd, unpriced| Tally { fresh: 1000, usd, unpriced, ..Default::default() };
        assert_eq!(amounts(&t(3.4, 0), Lang::En), "1.0k tokens · about $3.40");
        assert_eq!(amounts(&t(3.4, 10), Lang::Ko), "1.0k 토큰 · $3.40 이상");
        assert_eq!(amounts(&t(0.0, 1000), Lang::En), "1.0k tokens · price unknown");
    }

    #[test]
    fn names_and_amounts_are_short() {
        assert_eq!(model_name("claude-opus-5-6"), "Opus 5.6");
        assert_eq!(model_name("claude-3-5-sonnet-20241022"), "Sonnet 3.5");
        assert_eq!(model_name("claude-"), "");
        assert_eq!(model_name("gpt-5"), "gpt-5");
        assert_eq!((fmt_cost(643.49), fmt_cost(3.86)), ("$643".into(), "$3.86".into()));
    }
}
