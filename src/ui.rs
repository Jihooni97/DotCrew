//! Main window: navigation rail, header, sessions page and drawing helpers.

use crate::app::{ArtKey, DeckApp, Tab};
use crate::icons::{self, icon_button, Icon};
use crate::accounts::{Accounts, Login};
use crate::crew;
use crate::monitor::{fmt_ago, fmt_tokens, fmt_waited, Session, Snapshot};
use crate::notify;
use crate::services;
use crate::settings::{opener_name, tr, KeepAwake as KeepAwakeMode, Lang, ListStyle};
use crate::theme::*;
use crate::transcript::Tally;
use crate::turn::Status;
use egui::{Align, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, Vec2};
use std::time::Duration;

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    Frame::NONE
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(12.0)).color(DIM));
    ui.add_space(2.0);
}

pub fn progress_bar(ui: &mut egui::Ui, frac: f32, color: Color32, height: f32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height), Sense::hover());
    let r = CornerRadius::same((height / 2.0) as u8);
    ui.painter().rect_filled(rect, r, TRACK);
    if frac > 0.0 {
        let mut fill = rect;
        fill.set_width((rect.width() * frac.clamp(0.0, 1.0)).max(height));
        ui.painter().rect_filled(fill, r, color);
    }
}

/// The text cursor: blinks while an agent is at work or waits for the person.
pub fn cursor_block(ui: &mut egui::Ui, height: f32, t: f64, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(height * 0.5, height), Sense::hover());
    let a = 0.35 + 0.65 * ((t * 3.6).sin() * 0.5 + 0.5) as f32;
    ui.painter().rect_filled(rect, CornerRadius::same(1), color.linear_multiply(a));
}

/// The title of a session in the room that is left; the whole of it on hover. For right-to-left rows.
fn title_label(ui: &mut egui::Ui, title: &str, size: f32, color: Color32) {
    if !title.is_empty() {
        ui.add_space(8.0);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(title).size(size).color(color)).truncate());
        });
    }
}

/// Twenty pixels in a row, one for each five percent.
pub fn pixel_bar(ui: &mut egui::Ui, percent: f64, color: Color32) {
    const STEP: f32 = 13.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(20.0 * STEP - 3.0, 10.0), Sense::hover());
    let lit = (percent / 5.0).ceil() as usize;
    for i in 0..20 {
        let r = egui::Rect::from_min_size(rect.min + Vec2::new(i as f32 * STEP, 0.0), Vec2::splat(10.0));
        ui.painter().rect_filled(r, 2.0, if i < lit { color } else { TRACK });
    }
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
            let fill = if y < lit { color } else { TRACK };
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
        ERR
    } else if pct >= 70.0 {
        WARN
    } else {
        ACCENT
    }
}

impl eframe::App for DeckApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.background_tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if crate::menubar::is_hidden() {
            // `logic` goes on, woken by every new look at the sessions.
            return ctx.request_repaint_after(Duration::from_millis(1000));
        }
        let (snap, accounts, metrics) = {
            let s = self.shared.lock().unwrap();
            (s.snapshot.clone(), s.accounts, s.metrics.clone())
        };
        if self.applied_on_top != Some(self.settings.on_top) {
            self.applied_on_top = Some(self.settings.on_top);
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.settings.on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
        }

        egui::Panel::left("rail")
            .exact_size(84.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(RAIL).inner_margin(Margin::symmetric(10, 16)))
            .show(ui, |ui| self.rail(ui, &snap));

        egui::Panel::top("top")
            .exact_size(60.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(BG).inner_margin(Margin { left: 24, right: 20, top: 16, bottom: 4 }))
            .show(ui, |ui| self.top_bar(ui, &snap, accounts));

        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(BG).inner_margin(Margin { left: 24, right: 20, top: 6, bottom: 16 }))
            .show(ui, |ui| {
                self.update_line(ui);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.tab {
                    Tab::Sessions => self.sessions_tab(ui, &snap),
                    Tab::Usage => self.usage_tab(ui, &snap, accounts),
                    Tab::Stats => self.stats_tab(ui, &snap),
                    Tab::Tools => self.tools_tab(ui, &metrics),
                    Tab::Settings => self.settings_tab(ui),
                });
            });

        if snap.sessions.iter().any(|s| s.status.is_active()) {
            ctx.request_repaint_after(Duration::from_millis(50));
        } else {
            ctx.request_repaint_after(Duration::from_millis(1000));
        }
        self.screenshot_step(&ctx);
    }
}

impl DeckApp {
    /// The chosen pixel character on its tile.
    fn logo(&mut self, ui: &egui::Ui, rect: egui::Rect) {
        let tex = self.art(ui.ctx(), ArtKey::Tile(self.settings.pixel));
        egui::Image::new(tex).paint_at(ui, rect);
    }

    /// One line about a new version, until the person closes it.
    fn update_line(&mut self, ui: &mut egui::Ui) {
        let Some(update) = self.update().filter(|u| u.name() != self.store.update_closed) else { return };
        Frame::NONE.fill(CARD_HI).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let text = if self.ko() { format!("DotCrew {} 버전이 나왔어요", update.name()) } else { format!("DotCrew {} is out", update.name()) };
                ui.label(RichText::new(text).size(13.5).color(TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new(self.t("닫기", "Close")).size(12.5).color(DIM)).frame(false)).clicked() {
                        self.store.update_closed = update.name();
                        if self.shot_path.is_none() {
                            self.store.save();
                        }
                    }
                    ui.add_space(6.0);
                    if ui.button(self.t("받으러 가기", "Get it")).clicked() {
                        services::open_page(&update.page());
                    }
                });
            });
        });
        ui.add_space(10.0);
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
                let p = ui.painter();
                if sel {
                    p.rect_filled(rect, CornerRadius::same(12), RAIL_SELECTED);
                } else if resp.hovered() {
                    p.rect_filled(rect, CornerRadius::same(12), RAIL_SELECTED.linear_multiply(0.5));
                }
                let col = if sel { RAIL_TEXT } else { RAIL_DIM };
                icons::paint(p, icon, egui::Rect::from_center_size(rect.center() - Vec2::new(0.0, 9.0), Vec2::splat(20.0)), col);
                p.text(
                    rect.center() + Vec2::new(0.0, 14.0),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(11.0),
                    col,
                );
                if badge > 0 {
                    let bc = rect.right_top() + Vec2::new(-14.0, 10.0);
                    p.circle_filled(bc, 8.5, BRAND);
                    p.text(bc, Align2::CENTER_CENTER, badge.to_string(), bold(11.0), ON_BRAND);
                }
                if resp.clicked() {
                    self.tab = tab;
                }
                ui.add_space(4.0);
            }
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                let mode = self.settings.keep_awake;
                let (icon, col, on) = match mode {
                    KeepAwakeMode::Off => (Icon::CupEmpty, RAIL_DIM, false),
                    KeepAwakeMode::DuringSessions => (Icon::CupHot, RAIL_TEXT, false),
                    KeepAwakeMode::Always => (Icon::CupHot, RAIL_TEXT, true),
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
            let mine = snap.sessions.iter().filter(|s| s.status.needs_you()).count();
            let title: String = match self.tab {
                Tab::Sessions if mine > 0 => format!("{} {mine}", self.t("내 차례", "Your turn")),
                Tab::Sessions => self.t("내 차례 없음", "Nothing needs you").into(),
                Tab::Usage => self.t("사용량", "Usage").into(),
                Tab::Stats => self.t("최근 7일", "Last 7 days").into(),
                Tab::Tools => self.t("도구", "Tools").into(),
                Tab::Settings => self.t("설정", "Settings").into(),
            };
            ui.label(RichText::new(title).font(bold(22.0)).color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let pin = self.settings.on_top;
                let tip = self.t("항상 위에 표시", "Keep window on top");
                if icon_button(ui, Icon::Pin, 16.0, if pin { TEXT } else { DIM }, pin, tip).clicked() {
                    self.settings.on_top = !pin;
                    self.save_settings();
                }
                if icon_button(ui, Icon::Refresh, 16.0, DIM, false, self.t("새로고침", "Refresh")).clicked() {
                    *self.refresh_now.lock().unwrap() = true;
                }
                let lang_label = if self.ko() { "EN" } else { "한" };
                if ui.add(egui::Button::new(RichText::new(lang_label).size(12.0).color(DIM)).frame(false)).clicked() {
                    self.settings.language = if self.ko() { Lang::En } else { Lang::Ko };
                    self.save_settings();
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
                for (name, limits) in [("Codex", &snap.codex_limits), ("Claude", &snap.claude_limits)] {
                    let Some(l) = limits else { continue };
                    let Some(text) = l.text(now, lang) else { continue };
                    any = true;
                    let most = l.windows.iter().filter(|w| w.left(now).is_some()).map(|w| w.used).fold(0.0, f64::max);
                    let tip = self.t("쓴 한도. 자세한 것은 사용량에 있어요", "Limits used. Usage has the details");
                    let color = if most >= 70.0 { load_color(most) } else { DIM };
                    ui.label(RichText::new(format!("{name} {text}")).size(12.5).color(color)).on_hover_text(tip);
                    ui.add_space(6.0);
                }
                let today = snap.stats.today();
                if today.tokens() > 0 && !any {
                    let text = format!("{} {}", self.t("오늘", "Today"), amounts(&today, self.settings.language));
                    let tip = self.t("오늘 쓴 토큰과 API 가격으로 셈한 값", "Tokens used today, and what they would cost through the API");
                    ui.label(RichText::new(text).size(12.5).color(DIM)).on_hover_text(tip);
                }
            });
        });
    }

    /// Stands where the usage would be; a click shows what to do.
    fn login_link(&mut self, ui: &mut egui::Ui, text: &str) {
        let tip = self.t("해결 방법 보기", "Show what to do");
        if ui.add(egui::Button::new(RichText::new(text).size(12.5).color(WARN)).frame(false)).on_hover_text(tip).clicked() {
            self.tab = Tab::Usage;
        }
    }

    /// Sessions that wait for the person come first and large; everything else is a quiet list.
    fn sessions_tab(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        if snap.sessions.is_empty() {
            self.empty_state(ui, snap);
            return;
        }
        let t = ui.input(|i| i.time);
        for s in snap.sessions.iter().filter(|s| s.status.needs_you()) {
            self.turn_card(ui, s, t);
            ui.add_space(4.0);
        }
        let groups = [
            (self.t("알아서 진행 중", "Working on their own"), &[Status::Working][..]),
            (self.t("응답 완료", "Finished, ready for more"), &[Status::Done][..]),
            (self.t("쉬는 중", "Resting"), &[Status::Resting][..]),
        ];
        for (title, wanted) in groups {
            let mut list: Vec<&Session> = snap.sessions.iter().filter(|s| wanted.contains(&s.status)).collect();
            if list.is_empty() {
                continue;
            }
            // "Grouped" keeps the sessions of one project next to each other, newest project first.
            if self.settings.list_style == ListStyle::Grouped {
                let order: Vec<String> = list.iter().map(|s| s.project_name.clone()).collect();
                list.sort_by_key(|s| order.iter().position(|n| *n == s.project_name));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).font(bold(12.5)).color(DIM));
                ui.label(RichText::new(list.len().to_string()).size(12.5).color(FAINT));
            });
            ui.add_space(2.0);
            for s in list {
                self.session_row(ui, s, t);
            }
        }
        ui.add_space(16.0);
        self.week_line(ui, snap);
    }

    /// What the button for opening does.
    fn open_tip(&self, s: &Session) -> String {
        if s.project_path == services::CLAUDE_APP {
            return self.t("Claude 앱 열기", "Open the Claude app").into();
        }
        format!("{} · {}", s.project_path, opener_name(&self.settings.opener))
    }

    /// The figure of a project; a click opens the picker under this session.
    fn figure_button(&mut self, ui: &mut egui::Ui, s: &Session, size: f32) {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
        crew::figure(self.figure_of(&s.project_name)).paint(ui.painter(), rect);
        let tip = self.t("다른 모습으로 바꾸기", "Choose another figure");
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
        if resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.figure_editing = if self.figure_editing.as_deref() == Some(s.key.as_str()) { None } else { Some(s.key.clone()) };
        }
    }

    fn turn_card(&mut self, ui: &mut egui::Ui, s: &Session, t: f64) {
        let ko = self.ko();
        let failed = s.status == Status::Failed;
        let (fill, dim) = if failed { (ERR_BG, ERR) } else { (BRAND, ON_BRAND_DIM) };
        let ink = if failed { TEXT } else { ON_BRAND };
        Frame::NONE.fill(fill).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            // As high as the button from the start, so that everything has the same middle.
            ui.spacing_mut().interact_size.y = 32.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size.y = 18.0;
                let (r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                icons::paint(ui.painter(), Icon::Dot, r, if failed { ERR } else { ON_BRAND });
                self.figure_button(ui, s, 24.0);
                ui.label(RichText::new(&s.project_name).font(bold(18.0)).color(ink));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !s.project_path.is_empty() || cfg!(debug_assertions) && s.key.starts_with("demo-") {
                        let label = if s.project_path == services::CLAUDE_APP { self.t("Claude 열기", "Open Claude") } else { self.t("프로젝트 열기", "Open project") };
                        let label = RichText::new(label).font(bold(13.0)).color(if failed { BG } else { BRAND });
                        let b = egui::Button::new(label).fill(ink).stroke(Stroke::NONE).min_size(Vec2::new(0.0, 32.0));
                        if ui.add(b).on_hover_text(self.open_tip(s)).clicked() {
                            services::open_project(&s.project_path, &self.settings.opener);
                        }
                    }
                    let when = match s.waiting_since {
                        Some(at) if !failed => fmt_waited(at, ko),
                        _ => fmt_ago(s.modified, ko),
                    };
                    ui.add_space(6.0);
                    ui.label(RichText::new(when).size(13.0).color(dim));
                    title_label(ui, &s.title, 14.0, ink);
                });
            });
            ui.spacing_mut().interact_size.y = 18.0;
            ui.horizontal(|ui| {
                ui.add_space(28.0);
                let line = if failed { self.t("에러로 멈췄어요", "Stopped by an error") } else { s.activity.as_str() };
                ui.label(RichText::new(line).size(14.5).color(if failed { ERR } else { ON_BRAND }));
                if !failed {
                    cursor_block(ui, 15.0, t, ON_BRAND);
                }
            });
            let detail = if failed { &s.last_text } else { &s.ask_detail };
            if !detail.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(28.0);
                    let text = RichText::new(detail.replace('\n', " ")).monospace().size(12.0).color(dim);
                    ui.add(egui::Label::new(text).truncate());
                });
            }
        });
        if self.figure_editing.as_deref() == Some(s.key.as_str()) {
            self.figure_picker(ui, &s.project_name);
        }
    }

    fn figure_picker(&mut self, ui: &mut egui::Ui, project: &str) {
        let title = self.t("이 프로젝트의 모습", "How this project looks");
        let own = crew::number(project);
        let now = self.figure_of(project);
        let mut picked = None;
        card(ui, |ui| {
            ui.label(RichText::new(title).color(DIM).size(12.0));
            ui.horizontal_wrapped(|ui| {
                // The one that belongs to the name comes first.
                for n in (0..24).map(|i| own.wrapping_add(i)) {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
                    if n == now || resp.hovered() {
                        ui.painter().rect_filled(rect, CornerRadius::same(8), if n == now { SELECTED } else { CARD_HI });
                    }
                    crew::figure(n).paint(ui.painter(), rect.shrink(5.0));
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        picked = Some(n);
                    }
                }
            });
        });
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

    fn session_row(&mut self, ui: &mut egui::Ui, s: &Session, t: f64) {
        let lang = self.settings.language;
        let ko = self.ko();
        let working = s.status == Status::Working;
        let quiet = s.status == Status::Resting;
        let mark = if s.open || working { status_color(s.status) } else { IDLE };
        let open_subs = !*self.collapsed.get(&s.key).unwrap_or(&false);
        let out = Frame::NONE.inner_margin(Margin { left: 2, right: 0, top: 10, bottom: 11 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 5.0;
            // As high as the activity picture from the start, so that everything has the same middle.
            ui.spacing_mut().interact_size.y = 24.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size.y = 16.0;
                let (r, _) = ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                icons::paint(ui.painter(), Icon::Dot, r, mark);
                self.figure_button(ui, s, 20.0);
                ui.label(RichText::new(&s.project_name).font(bold(14.0)).color(if quiet { DIM } else { TEXT }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if s.project_path.is_empty() {
                        ui.add_space(26.0);
                    } else {
                        let tip = self.open_tip(s);
                        if icon_button(ui, Icon::Open, 14.0, DIM, false, &tip).clicked() {
                            services::open_project(&s.project_path, &self.settings.opener);
                        }
                    }
                    // fixed width, so the activity lines of all rows start at the same place
                    ui.allocate_ui_with_layout(Vec2::new(62.0, 18.0), Layout::right_to_left(Align::Center), |ui| {
                        ui.set_min_width(62.0);
                        ui.label(RichText::new(fmt_ago(s.modified, ko)).size(12.0).color(FAINT));
                    });
                    let hint = tr(lang, "최근 30분 활동", "Activity in the last 30 minutes");
                    activity_pixels(ui, &s.pulse, mark, hint);
                    title_label(ui, &s.title, 13.5, if quiet { DIM } else { TEXT });
                });
            });
            ui.spacing_mut().interact_size.y = 16.0;
            if working {
                ui.horizontal(|ui| {
                    ui.add_space(23.0);
                    ui.label(RichText::new(&s.activity).size(13.0).color(DIM));
                    cursor_block(ui, 13.0, t, TEXT);
                });
            }
            let answer = if s.status == Status::Done { notify::plain_start(&s.last_text, 120) } else { String::new() };
            if !answer.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(23.0);
                    ui.add(egui::Label::new(RichText::new(answer).size(13.5).color(TEXT)).truncate());
                });
            }
            ui.horizontal(|ui| {
                ui.add_space(23.0);
                let mut parts = vec![s.origin.clone()];
                if !s.model.is_empty() {
                    parts.push(model_name(&s.model));
                }
                if s.spent.tokens() > 0 {
                    parts.push(amounts(&s.spent, lang));
                }
                let line = ui.label(RichText::new(parts.join(" · ")).size(12.0).color(FAINT));
                if s.helpers_spent.tokens() > 0 {
                    let part = amounts(&s.helpers_spent, lang);
                    line.on_hover_text(if ko { format!("도우미가 쓴 {part} 포함") } else { format!("Includes {part} of its helpers") });
                }
            });
            if !s.helpers.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(23.0);
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                    icons::paint(ui.painter(), if open_subs { Icon::ChevronDown } else { Icon::ChevronRight }, r, TEXT);
                    let label = format!("{} {}", tr(lang, "도우미", "Helpers"), s.helpers.len());
                    let b = egui::Button::new(RichText::new(label).size(12.0).color(TEXT)).frame(false);
                    let tip = tr(lang, "도우미 보기, 숨기기", "Show or hide the helpers");
                    if ui.add(b).on_hover_text(tip).clicked() {
                        self.collapsed.insert(s.key.clone(), open_subs);
                    }
                });
                for sub in s.helpers.iter().filter(|_| open_subs) {
                    ui.horizontal(|ui| {
                        ui.add_space(38.0);
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
                        icons::paint(ui.painter(), Icon::Dot, r, status_color(sub.status));
                        ui.label(RichText::new(&sub.activity).size(12.5).color(DIM));
                        ui.label(RichText::new(fmt_ago(sub.modified, ko)).size(11.5).color(FAINT));
                    });
                }
            }
        });
        let r = out.response.rect;
        ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, BORDER));
        if self.figure_editing.as_deref() == Some(s.key.as_str()) {
            self.figure_picker(ui, &s.project_name);
        }
    }

    /// One line with the weekly totals; the Stats page has the details.
    fn week_line(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let s = &snap.stats;
        let week = amounts(&s.week(), self.settings.language);
        let text = if self.ko() { format!("최근 7일: {week} · 세션 {}개", s.sessions) } else { format!("Last 7 days: {week} · {} sessions", s.sessions) };
        ui.label(RichText::new(text).size(12.5).color(DIM));
    }

    fn empty_state(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        ui.add_space(24.0);
        let (title, hint, mon) = (
            self.t("모두 쉬는 중이에요", "The crew is off duty"),
            self.t("Claude Code나 Codex에 일을 맡기면 몇 초 안에 여기로 와요", "Give Claude Code or Codex something to do, and it joins here within seconds"),
            self.t("터미널, 데스크톱 앱, 편집기 안의 세션을 모두 봐요", "Sessions in terminals, desktop apps and editors all count"),
        );
        card(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(20.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
                self.logo(ui, rect);
                ui.add_space(10.0);
                ui.label(RichText::new(title).font(bold(17.0)));
                ui.add_space(4.0);
                ui.label(RichText::new(hint).color(DIM));
                ui.add_space(6.0);
                ui.label(RichText::new(mon).color(FAINT).size(11.5));
                ui.add_space(16.0);
            });
        });
        ui.add_space(12.0);
        self.week_line(ui, snap);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
