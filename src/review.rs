//! What a session has changed, on a page of its own: the files on the left, the lines of one of them on the right.
//! It takes the place of the chat until the person goes back to it.

use crate::app::DeckApp;
use crate::chat::{button, Chat, Goal};
use crate::facts::Made;
use crate::edits::{Asked, Edit, Edits, File};
use crate::monitor::{Agent, Session};
use crate::settings::{tr, Lang};
use crate::theme::*;
use crate::ui::{back_button, bold, column, quiet_button, PAGE};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align, Color32, FontId, Frame, Label, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const ROW: f32 = 52.0;
/// So many lines of a change are shown at first.
const AT_FIRST: usize = 60;

pub struct Review {
    edits: Edits,
    /// The file on the right, by its name. The first one as long as nothing was chosen.
    chosen: Option<String>,
    /// How high each change was drawn last, for this file, so many changes and this width. What is out of sight only
    /// takes its place.
    heights: (String, usize, f32, HashMap<usize, f32>),
    /// Changes of this file that are shown with all of their lines.
    full: HashSet<usize>,
    /// Whether the file is still on this computer, looked up once.
    there: Option<(String, bool)>,
    /// Whether projects open in a program that can show a file.
    edits_text: bool,
}

impl Review {
    /// How many files, once that is known.
    pub fn count(&self) -> Option<usize> {
        let found = self.edits.found();
        found.ready.then_some(found.files.len())
    }

    /// Files that were not there before the session, and when it wrote in them last.
    pub fn made(&self) -> Vec<Made> {
        let when = |f: &crate::edits::File| f.edits.last().and_then(|e| e.0.when).map(|w| w.with_timezone(&chrono::Utc));
        self.edits.found().files.iter().filter(|f| f.is_new()).map(|f| Made { path: f.path.clone(), when: when(f) }).collect()
    }
}

/// What the person has clicked.
enum Next {
    Back,
    Place(Goal),
}

impl Review {
    pub fn new(s: &Session, _lang: Lang, ctx: &egui::Context) -> Review {
        #[cfg(debug_assertions)]
        if s.key.starts_with("demo-") {
            // For pictures: the name of a file, or anything else for the first one.
            let chosen = std::env::var("DOTCREW_EDITS").ok().filter(|n| n.contains('.'));
            return Review { chosen, ..Review::with(crate::edits::demo(_lang)) };
        }
        Review::with(Edits::new(&s.key, s.agent == Agent::Codex, &s.project_path, ctx.clone()))
    }

    fn with(edits: Edits) -> Review {
        Review { edits, chosen: None, heights: Default::default(), full: HashSet::new(), there: None, edits_text: false }
    }
}

/// "+42 −9", in their colours.
fn counts(count: (u32, u32), size: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut add = |text: String, color| job.append(&text, 0.0, TextFormat::simple(FontId::proportional(size), color));
    add(format!("+{}", count.0), hues().added);
    add(format!("  −{}", count.1), hues().err);
    job
}

/// The name of the file in one line, cut where it does not fit.
fn one_line(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    ui.painter().layout_job(job)
}

fn file_row(ui: &mut Ui, f: &File, chosen: bool, lang: Lang) -> bool {
    let quiet = if chosen { hues().dim } else { hues().faint };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
    if chosen || resp.hovered() {
        ui.painter().rect_filled(rect, 9.0, if chosen { hues().card_hi } else { hues().card });
    }
    let (folder, name) = f.split();
    let inner = rect.shrink2(Vec2::new(12.0, 0.0));
    let above = one_line(ui, name, FontId::monospace(13.0), hues().text, inner.width());
    ui.painter().galley(Pos2::new(inner.left(), rect.top() + 8.0), above, hues().text);
    let number = ui.painter().layout_job(counts(f.count, 13.0));
    let row = rect.top() + 28.0;
    let left = inner.right() - number.size().x;
    ui.painter().galley(Pos2::new(left, row), number, quiet);
    let kind = match (f.is_new(), f.is_gone()) {
        (true, _) => tr(lang, "새 파일", "New file"),
        (_, true) => tr(lang, "지운 파일", "Deleted"),
        _ => "",
    };
    let folder = if folder.is_empty() { tr(lang, "맨 위 폴더", "Top folder") } else { folder };
    let below = [folder, kind].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
    let below = one_line(ui, &below, FontId::proportional(13.0), quiet, left - inner.left() - 8.0);
    ui.painter().galley(Pos2::new(inner.left(), row), below, quiet);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{} +{} −{}", f.name, f.count.0, f.count.1)));
    resp.on_hover_text(&f.name).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// "14:06", with the day if that is not today.
fn time_of(e: &Edit) -> String {
    let is_today = |w: &chrono::DateTime<chrono::Local>| w.date_naive() == chrono::Local::now().date_naive();
    e.when.map(|w| w.format(if is_today(&w) { "%H:%M" } else { "%Y-%m-%d %H:%M" }).to_string()).unwrap_or_default()
}

/// About how high a change will be.
fn guess(e: &Edit, full: bool) -> f32 {
    let lines: usize = e.parts.iter().map(|p| p.lines.len()).sum();
    62.0 + 22.0 * e.parts.len() as f32 + 20.0 * if full { lines } else { lines.min(AT_FIRST) } as f32
}

/// One change: when, what for, and its lines. Says whether the person wants to see it in the chat.
fn change(ui: &mut Ui, e: &Edit, asked: Option<&Asked>, full: &mut bool, lang: Lang) -> bool {
    let mut go = false;
    ui.horizontal(|ui| {
        ui.set_min_height(20.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if e.call.is_some() || asked.is_some() {
                go = quiet_button(ui, tr(lang, "대화에서 보기", "See it in the chat"));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new(time_of(e)).size(13.0).color(hues().faint));
                if let Some(a) = asked {
                    let words = a.text.split_whitespace().collect::<Vec<_>>().join(" ");
                    ui.add(Label::new(RichText::new(format!("“{words}”")).size(13.0).color(hues().dim)).truncate());
                }
            });
        });
    });
    ui.add_space(4.0);
    if e.parts.is_empty() {
        let text = match (e.is_gone, e.count) {
            (true, _) => tr(lang, "파일을 지웠어요", "The file was deleted").to_string(),
            (_, Some((a, r))) if lang == Lang::Ko => format!("명령으로 바뀌었어요. 줄 수(+{a} −{r})만 기록에 남아 있어요"),
            (_, Some((a, r))) => format!("Changed by a command. Only the number of lines (+{a} −{r}) was written down"),
            _ => tr(lang, "명령으로 바뀌었어요. 무엇이 바뀌었는지는 기록에 없어요", "Changed by a command. What is different was not written down").into(),
        };
        ui.add(Label::new(RichText::new(text).size(13.0).color(hues().faint)).wrap());
        return go;
    }
    Frame::NONE.fill(hues().code).corner_radius(7.0).inner_margin(Margin::symmetric(11, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 5.0;
        let all: usize = e.parts.iter().map(|p| p.lines.len()).sum();
        let mut room = if *full { all } else { AT_FIRST };
        for (i, p) in e.parts.iter().enumerate() {
            if room == 0 {
                break;
            }
            let lines = &p.lines[..p.lines.len().min(room)];
            room -= lines.len();
            match p.line {
                Some(line) if line > 1 => {
                    let text = if lang == Lang::Ko { format!("{line}번째 줄부터") } else { format!("From line {line}") };
                    ui.label(RichText::new(text).size(13.0).color(hues().faint));
                }
                None if i > 0 => {
                    ui.add_space(6.0);
                }
                _ => {}
            }
            let mut job = LayoutJob::default();
            job.wrap.max_width = ui.available_width();
            for (n, (sign, line)) in lines.iter().enumerate() {
                let color = match sign {
                    '+' => hues().added,
                    '-' => hues().err,
                    _ => hues().dim,
                };
                let end = if n + 1 < lines.len() { "\n" } else { "" };
                job.append(&format!("{sign} {line}{end}"), 0.0, TextFormat { line_height: Some(20.0), ..TextFormat::simple(FontId::monospace(13.0), color) });
            }
            ui.add(Label::new(job).selectable(true));
        }
        if !*full && all > AT_FIRST {
            let rest = all - AT_FIRST;
            *full = quiet_button(ui, &if lang == Lang::Ko { format!("{rest}줄 더 보기") } else { format!("Show {rest} more lines") });
            return;
        }
        let kept = e.parts.iter().flat_map(|p| &p.lines).filter(|l| l.0 != ' ').count();
        let rest = e.count.map_or(0, |(a, r)| (a + r) as usize).saturating_sub(kept);
        if rest > 0 {
            let text = if lang == Lang::Ko { format!("바뀐 줄이 {rest}줄 더 있어요. 파일에서 볼 수 있어요") } else { format!("{rest} more lines have changed. They are in the file") };
            ui.label(RichText::new(text).size(13.0).color(hues().faint));
        }
    });
    go
}

impl DeckApp {
    /// Draws both sides in place of the chat.
    pub fn review_page(&mut self, ui: &mut Ui, chat: &mut Chat, s: &Session) {
        let lang = self.settings.language;
        let Some(review) = &mut chat.review else { return };
        let mut next = None;
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) && ui.memory(|m| m.focused().is_none()) {
            next = Some(Next::Back);
        }
        let found = review.edits.found();
        // The one that was chosen stays, also when another file is changed meanwhile.
        let mut at = review.chosen.as_ref().and_then(|c| found.files.iter().position(|f| f.name == *c)).unwrap_or(0);
        let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
        let mut show = None;
        if (up || down) && !found.files.is_empty() && ui.memory(|m| m.focused().is_none()) {
            at = if up { at.saturating_sub(1) } else { (at + 1).min(found.files.len() - 1) };
            show = Some(at);
        }
        let whole = ui.max_rect();
        let wide = crate::chat::side_width(self.settings.list_width, whole.width(), (whole.width() * 0.34).clamp(220.0, 330.0));
        egui::Panel::left("changed files")
            .exact_size(wide)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(hues().bg).inner_margin(Margin { left: 12, right: 10, top: 18, bottom: 16 }))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    let n = found.files.len();
                    let text = match lang {
                        _ if n == 0 => tr(lang, "고친 파일", "Changed files").to_string(),
                        Lang::Ko => format!("고친 파일 {n}개"),
                        Lang::En if n == 1 => "1 changed file".into(),
                        Lang::En => format!("{n} changed files"),
                    };
                    ui.label(RichText::new(text).font(bold(if lang == Lang::Ko { 20.0 } else { 17.0 })).color(hues().text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if back_button(ui, tr(lang, "대화로", "To the chat")) {
                            next = Some(Next::Back);
                        }
                    });
                });
                if !found.files.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        ui.label(counts(found.count(), 13.0));
                    });
                }
                ui.add_space(8.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                egui::Panel::bottom("what is missing").resizable(false).show_separator_line(false).frame(Frame::NONE.inner_margin(Margin { left: 8, right: 0, top: 8, bottom: 0 })).show(ui, |ui| {
                    let text = tr(lang, "명령으로 바꾼 파일은 빠질 수 있어요", "Files changed by commands may be missing");
                    ui.add(Label::new(RichText::new(text).size(13.0).color(hues().faint)).wrap());
                });
                let mut area = egui::ScrollArea::vertical().id_salt("changed files").auto_shrink([false, false]);
                if let Some(i) = show {
                    // The one above and the one below stay in sight.
                    let (top, room) = (i as f32 * (ROW + 2.0), ui.available_height());
                    let now = ui.data(|d| d.get_temp::<f32>(egui::Id::unique("changed files at"))).unwrap_or(0.0);
                    area = area.vertical_scroll_offset(now.clamp((top + 2.0 * ROW - room).max(0.0), (top - ROW).max(0.0).max((top + 2.0 * ROW - room).max(0.0))));
                }
                let out = area.show_rows(ui, ROW, found.files.len(), |ui, rows| {
                    for i in rows {
                        if file_row(ui, &found.files[i], i == at, lang) {
                            (at, show) = (i, Some(i));
                        }
                    }
                });
                ui.data_mut(|d| d.insert_temp(egui::Id::unique("changed files at"), out.state.unclamped_offset().y));
            });
        egui::CentralPanel::default().frame(Frame::NONE.fill(hues().bg).inner_margin(Margin { left: 18, right: 22, top: 16, bottom: 16 })).show(ui, |ui| {
            let Some(f) = found.files.get(at) else {
                let (text, below) = match found.ready {
                    false => (tr(lang, "기록을 읽고 있어요", "Reading the transcript"), ""),
                    true => (tr(lang, "아직 고친 파일이 없어요", "No file was changed yet"), tr(lang, "에이전트가 파일을 고치면 여기에 모여요", "Files show up here once the agent changes them")),
                };
                ui.label(RichText::new(text).size(14.0).color(hues().text));
                ui.add(Label::new(RichText::new(below).size(13.0).color(hues().dim)).wrap());
                return;
            };
            if review.there.as_ref().is_none_or(|(name, _)| *name != f.name) {
                review.edits_text = crate::services::is_editor(&self.settings.opener);
                review.there = Some((f.name.clone(), cfg!(debug_assertions) && s.key.starts_with("demo-") || !crate::wsl::is_inside(&s.key) && f.path.exists()));
            }
            ui.horizontal(|ui| {
                ui.set_min_height(40.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if review.there.as_ref().is_some_and(|t| t.1) && button(ui, if review.edits_text { tr(lang, "파일 열기", "Open file") } else { tr(lang, "폴더에서 보기", "Show in folder") }, false, true).clicked() {
                        if review.edits_text {
                            crate::services::edit_file(&f.path, &self.settings.opener);
                        } else {
                            crate::services::show_file(&f.path);
                        }
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.add(Label::new(RichText::new(&f.name).font(FontId::monospace(14.0)).color(hues().text)).truncate());
                        let n = f.edits.len();
                        let times = match lang {
                            Lang::Ko => format!("{n}번 고침"),
                            Lang::En if n == 1 => "Changed once".into(),
                            Lang::En => format!("Changed {n} times"),
                        };
                        ui.label(RichText::new(times).size(13.0).color(hues().faint));
                    });
                });
            });
            ui.add_space(8.0);
            let r = ui.available_rect_before_wrap();
            ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, hues().border));
            ui.add_space(1.0);
            let width = (ui.available_width() - 10.0).min(PAGE);
            if review.heights.0 != f.name {
                review.full.clear();
            }
            if review.heights.0 != f.name || review.heights.1 != f.edits.len() || review.heights.2 != width {
                review.heights = (f.name.clone(), f.edits.len(), width, HashMap::new());
            }
            egui::ScrollArea::vertical().id_salt(("changes", &f.name)).auto_shrink([false, false]).show(ui, |ui| column(ui, [0.0, 10.0], PAGE, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space(12.0);
                for (i, (e, asked)) in f.edits.iter().enumerate() {
                    let top = ui.cursor().min;
                    let mut full = review.full.contains(&i);
                    let high = review.heights.3.get(&i).copied().unwrap_or_else(|| guess(e, full));
                    if !ui.is_rect_visible(Rect::from_min_size(top, Vec2::new(width, high))) {
                        ui.add_space(high);
                        continue;
                    }
                    // What was asked for stands above the first change it has led to.
                    let same = i > 0 && f.edits[i - 1].1 == *asked;
                    if ui.push_id(i, |ui| ui.vertical(|ui| change(ui, e, asked.as_deref().filter(|_| !same), &mut full, lang)).inner).inner {
                        let id = e.call.or(asked.as_ref().map(|a| a.id));
                        next = id.map(|id| Next::Place(Goal { id, down: 0.0, wanted: Default::default(), call: e.call }));
                    }
                    ui.add_space(18.0);
                    review.heights.3.insert(i, ui.cursor().top() - top.y);
                    if full && review.full.insert(i) {
                        review.heights.3.remove(&i);
                        ui.ctx().request_repaint();
                    }
                }
            }));
        });
        if show.is_some() || review.chosen.is_none() {
            // Before anything was clicked the newest one is on the right, and it stays there.
            review.chosen = found.files.get(at).map(|f| f.name.clone());
        }
        drop(found);
        self.pull_side(ui, whole, wide);
        if next.is_some() && crate::wsl::is_inside(&s.key) {
            // It was read only once.
            chat.review = None;
        }
        match next {
            Some(Next::Back) => chat.reviews = false,
            Some(Next::Place(goal)) => {
                chat.reviews = false;
                chat.go_to(goal);
            }
            None => {}
        }
    }
}
