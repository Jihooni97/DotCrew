//! The first steps: a figure by the fire shows a new person around, in four scenes, or five
//! where Windows hides the icon. It stands above the list,
//! so that nothing waits behind it.

use crate::app::{DeckApp, Tab};
use crate::{claude_link, codex_link};
use crate::hotkey::Shortcut;
use crate::lesson;
use crate::menubar;
use crate::monitor::{Agent, Session, Snapshot};
use crate::notify;
use crate::pixels::Pixel;
use crate::settings::{here, tr, Lang};
use crate::theme::*;
use crate::ui::{bold, pixel_steps, quiet_button};
use egui::{Align, Frame, Layout, Margin, RichText, Stroke, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scene {
    Sessions,
    /// Only where Windows hides the icon.
    Icon,
    Notes,
    Answers,
    Chat,
}

impl Scene {
    fn all(with_icon: bool) -> &'static [Scene] {
        const ALL: [Scene; 5] = [Scene::Sessions, Scene::Icon, Scene::Notes, Scene::Answers, Scene::Chat];
        const WITHOUT: [Scene; 4] = [Scene::Sessions, Scene::Notes, Scene::Answers, Scene::Chat];
        if with_icon { &ALL } else { &WITHOUT }
    }
}

/// What a drawn picture shows: the scene, the pixel in it, and which picture of the motion it is.
pub type Drawn = (Scene, Pixel, Option<u64>);

/// For pictures of a scene, in a debug build with DOTCREW_GUIDE=1 to 5. The icon on Windows is 4, the chat 5.
pub fn demo() -> Option<Scene> {
    let number: usize = std::env::var("DOTCREW_GUIDE").ok().filter(|_| cfg!(debug_assertions))?.parse().ok()?;
    [Scene::Sessions, Scene::Notes, Scene::Answers, Scene::Icon, Scene::Chat].get(number.checked_sub(1)?).copied()
}

/// What the figure says about the sessions. `None` as long as nobody has looked for them.
fn found(sessions: Option<usize>, lang: Lang) -> String {
    match (sessions, lang) {
        (None, _) => tr(lang, "켜진 세션을 찾고 있어요.", "Looking for open sessions.").into(),
        (Some(0), _) => tr(
            lang,
            "아직 켜진 세션이 없어요. Claude Code나 Codex에 일을 맡기면 몇 초 안에 이 방으로 와요. 따로 연결할 건 없어요.",
            "No session is open yet. Give Claude Code or Codex something to do, and it joins this room within seconds. There is nothing to connect.",
        )
        .into(),
        (Some(n), Lang::Ko) => format!("켜진 세션 {n}개를 찾았어요. 방에 있는 친구 하나가 세션 하나예요. 책상에 앉아 있으면 일하는 중이고, 손을 흔들면 답을 기다리는 중이에요."),
        (Some(1), Lang::En) => "One open session is here already. Each figure in the room is a session: at a desk it works, and when it waves it waits for you.".into(),
        (Some(n), Lang::En) => format!("{n} open sessions are here already. Each figure in the room is a session: at a desk it works, and when it waves it waits for you."),
    }
}

impl DeckApp {
    /// The guide from its start, for somebody who wants to see it again.
    pub fn show_guide(&mut self) {
        (self.tab, self.finding, self.guide) = (Tab::Sessions, None, Some(Scene::Sessions));
    }

    /// The person has seen it, or does not want to.
    fn end_guide(&mut self) {
        self.guide = None;
        self.hold_asks();
        if self.shot_path.is_some() {
            return;
        }
        // Whoever left it early is asked now, as macOS asks for every app.
        self.ask_for_notes();
        if self.store.guide {
            self.store.guide = false;
            self.store.save();
        }
    }

    /// The questions below have moved, perhaps under the hand of the person.
    fn hold_asks(&self) {
        self.shared.lock().unwrap().asks.hold();
    }

    fn ask_for_notes(&self) {
        if notify::is_unasked() && !crate::updates::is_trial() {
            notify::ask();
        }
    }

    /// Lets Claude Code hand over its questions, or no longer. Stays as it was if that fails.
    pub fn set_answer_here(&mut self, on: bool) {
        self.ask_error = if self.shot_path.is_some() { None } else { claude_link::set_asking(on).err() };
        if self.ask_error.is_none() {
            self.settings.answer_here = on;
        }
        self.save_settings();
    }

    /// The same for Codex.
    pub fn set_answer_codex(&mut self, on: bool) {
        let ko = self.settings.language == Lang::Ko;
        self.codex_error = if self.shot_path.is_some() { None } else { codex_link::set(on, ko).err() };
        if self.codex_error.is_none() {
            self.settings.answer_codex = on;
            self.codex_trusted = codex_link::is_trusted();
        }
        self.save_settings();
    }

    /// Lets the sessions of Claude Code take what is written in the window.
    pub fn set_send_tasks(&mut self, on: bool) {
        self.send_error = if self.shot_path.is_some() { None } else { crate::send::set(on).err() };
        if self.send_error.is_none() {
            self.settings.send_tasks = on;
            self.lines.halt_all(|key| !crate::send::is_codex(key));
            if self.shot_path.is_none() {
                self.outbox.restart();
            }
        }
        self.save_settings();
    }

    pub fn ask_error_text(&self) -> Option<String> {
        let text = self.t("Claude Code 설정을 바꾸지 못했어요. 그대로 두었어요:", "Could not change the settings of Claude Code. They are as before:");
        self.ask_error.as_ref().map(|e| format!("{text} {e}"))
    }

    pub fn send_error_text(&self) -> Option<String> {
        let text = self.t("Claude Code에 넣지 못했어요. 그대로 두었어요:", "Could not add this to Claude Code. It is as before:");
        self.send_error.as_ref().map(|e| format!("{text} {e}"))
    }

    pub fn guide_card(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let Some(scene) = self.guide else { return };
        let lang = self.settings.language;
        let (mut to, mut end) = (scene, false);
        // Looked up once a second. The scene stays when the icon comes out, and says so.
        let now = ui.input(|i| i.time);
        if now >= self.tucked_away.1 {
            self.tucked_away = (menubar::is_tucked_away(), now + 1.0);
        }
        let scenes = Scene::all(self.tucked_away.0 || scene == Scene::Icon);
        let number = scenes.iter().position(|s| *s == scene).unwrap_or(0);
        let (before, next) = (number.checked_sub(1).map(|i| scenes[i]), scenes.get(number + 1).copied());
        Frame::NONE.fill(hues().card).stroke(Stroke::new(1.0, hues().control_border)).corner_radius(12.0).inner_margin(Margin::symmetric(20, 16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (title, about) = match scene {
                    Scene::Sessions => (self.t("어서 와요, 난롯가예요", "Welcome to the fireside"), self.t("세션", "Sessions")),
                    Scene::Icon => (self.t("아이콘을 늘 보이게 할까요?", "Keep the icon in sight?"), self.t("아이콘", "Icon")),
                    Scene::Notes => (self.t("차례가 되면 알려 드릴게요", "I tell you when it is your turn"), self.t("알림", "Notifications")),
                    Scene::Answers => (self.t("답은 여기서 해도 돼요", "You can answer right here"), self.t("답하기", "Answers")),
                    Scene::Chat => (self.t("말도 여기서 걸 수 있어요", "You can talk to them right here"), self.t("대화", "Chat")),
                };
                ui.label(RichText::new(title).font(bold(17.0)).color(hues().text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.scope(|ui| pixel_steps(ui, number, scenes.len(), about));
                });
            });
            ui.add_space(4.0);
            match scene {
                Scene::Sessions => self.beside(ui, scene, |app, ui| app.guide_sessions(ui, snap)),
                Scene::Icon => self.guide_icon(ui),
                Scene::Notes => self.beside(ui, scene, Self::guide_notes),
                Scene::Answers => self.beside(ui, scene, Self::guide_answers),
                Scene::Chat => self.beside(ui, scene, |app, ui| app.guide_chat(ui, snap)),
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.set_min_height(32.0);
                match before {
                    Some(before) => {
                        if ui.add(egui::Button::new(RichText::new(self.t("이전", "Back")).font(bold(13.0)).color(hues().text)).min_size(Vec2::new(76.0, 32.0))).clicked() {
                            to = before;
                        }
                    }
                    None => {
                        let (other, name) = if lang == Lang::Ko { (Lang::En, "English") } else { (Lang::Ko, "한국어") };
                        if quiet_button(ui, name) {
                            self.settings.language = other;
                            self.save_settings();
                        }
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let text = if next.is_some() { self.t("다음", "Next") } else { self.t("시작하기", "Start") };
                    let button = egui::Button::new(RichText::new(text).font(bold(13.0)).color(hues().bg)).fill(hues().accent).min_size(Vec2::new(92.0, 32.0));
                    if ui.add(button).clicked() {
                        match next {
                            Some(next) => to = next,
                            None => end = true,
                        }
                    }
                    if next.is_some() {
                        ui.add_space(6.0);
                        end |= quiet_button(ui, self.t("건너뛰기", "Skip"));
                    }
                });
            });
        });
        ui.add_space(14.0);
        if end {
            return self.end_guide();
        }
        if to != scene {
            self.guide = Some(to);
            self.hold_asks();
            // The state of the notifications is on the next scene.
            self.next_access_check = 0.0;
        }
    }

    /// The moving picture of a scene, and next to it what `add` puts there.
    fn beside(&mut self, ui: &mut egui::Ui, scene: Scene, add: impl FnOnce(&mut Self, &mut egui::Ui)) {
        let now = ui.input(|i| i.time);
        let began = self.lesson.as_ref().filter(|((was, ..), ..)| *was == scene).map_or(now, |l| l.1);
        // Screenshots and people who do not want motion get the still one.
        let moves = self.shot_path.is_none() && menubar::may_move();
        let drawn = (scene, self.settings.pixel, moves.then(|| ((now - began) * lesson::PACE) as u64));
        if self.lesson.as_ref().is_none_or(|l| l.0 != drawn) {
            let img = lesson::draw(scene, drawn.1, cfg!(windows) || scene == Scene::Icon, drawn.2.map(|tick| tick as f64 / lesson::PACE));
            let image = egui::ColorImage::from_rgba_unmultiplied([img.w, img.h], &img.rgba);
            match &mut self.lesson {
                Some((was, since, tex)) => {
                    tex.set(image, egui::TextureOptions::NEAREST);
                    (*was, *since) = (drawn, began);
                }
                None => self.lesson = Some((drawn, began, ui.ctx().load_texture("lesson", image, egui::TextureOptions::NEAREST))),
            }
        }
        if moves {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(1.0 / lesson::PACE));
        }
        let Some((.., tex)) = &self.lesson else { return };
        // Whole screen pixels, and less of them in a small window.
        let (scale, window) = (ui.ctx().pixels_per_point(), ui.ctx().content_rect());
        let small = window.height() < 620.0 || window.width() < 900.0;
        let cell = (if small { 2.0 } else { 3.0 } * scale).round().max(1.0) / scale;
        let size = Vec2::new(lesson::WIDE as f32, lesson::HIGH as f32) * cell;
        let picture = egui::Image::new((tex.id(), size)).alt_text(shows(scene, self.settings.language));
        ui.horizontal_top(|ui| {
            ui.add(picture);
            ui.add_space(12.0);
            ui.vertical(|ui| add(self, ui));
        });
    }

    fn guide_sessions(&self, ui: &mut egui::Ui, snap: &Snapshot) {
        let lang = self.settings.language;
        says(ui, &found(snap.scanned_at.map(|_| snap.sessions.len()), lang));
        let stays = tr(
            lang,
            here("창을 닫아도 메뉴 막대에서 계속 지켜봐요. 거기 있는 그림을 누르면 카드가 열려요.", "창을 닫아도 시계 옆 아이콘으로 계속 지켜봐요. 왼쪽 클릭하면 이 창이, 오른쪽 클릭하면 카드가 열려요."),
            here("After you close the window I go on watching from the menu bar. A click on the figure there opens the card.", "After you close the window I go on watching next to the clock. Click the icon there for this window, right-click it for the card."),
        );
        ui.add_space(6.0);
        says(ui, stays);
    }

    /// Windows puts a new icon behind the "^", and an app cannot take it out.
    fn guide_icon(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        if !self.tucked_away.0 && self.shot_path.is_none() {
            says(ui, tr(
                lang,
                "아이콘이 시계 옆에 나와 있어요. 이제 몇이 기다리는지 늘 보여요.",
                "The icon is next to the clock now. You always see how many wait for you.",
            ));
            return;
        }
        self.beside(ui, Scene::Icon, |_, ui| {
            says(ui, tr(
                lang,
                "Windows가 DotCrew 아이콘을 시계 옆 ^ 안에 숨겨 뒀어요. 꺼내 두면 몇이 기다리는지 바로 보여요.",
                "Windows hides the DotCrew icon behind the ^ next to the clock. Take it out, and you see at once how many wait for you.",
            ));
            ui.add_space(8.0);
            let steps = [
                ("1", tr(lang, "시계 옆 ^를 눌러요", "Click the ^ next to the clock")),
                ("2", tr(lang, "DotCrew 아이콘을 시계 쪽으로 끌어다 놓아요", "Drag the DotCrew icon next to the clock")),
            ];
            for (number, text) in steps {
                ui.horizontal_top(|ui| {
                    ui.add_sized([10.0, 18.0], egui::Label::new(RichText::new(number).font(bold(14.0)).color(hues().accent)));
                    ui.add(egui::Label::new(RichText::new(text).size(14.0).color(hues().text)).wrap());
                });
            }
            ui.add_space(8.0);
            ui.label(RichText::new(tr(lang, "안 해도 돼요. 알림은 그대로 와요.", "You can skip this. Notifications come anyway.")).size(13.0).color(hues().dim));
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr(lang, "설정에서 켜기", "Use the settings")).clicked() {
                crate::services::open_page("ms-settings:taskbar");
            }
            let text = tr(
                lang,
                "끌어다 놓기가 안 되면, 열린 창의 시스템 트레이 아이콘 목록에서 DotCrew를 켜세요",
                "If dragging does not work, turn on DotCrew there in the list of system tray icons",
            );
            ui.label(RichText::new(text).size(13.0).color(hues().dim));
        });
    }

    fn guide_notes(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        let now = ui.input(|i| i.time);
        // The answer comes from the question of macOS or from the system's settings.
        if now >= self.next_access_check && self.shot_path.is_none() {
            self.next_access_check = now + 1.0;
            notify::refresh();
        }
        says(ui, tr(
            lang,
            "허락이나 답을 기다릴 때, 에러로 멈췄을 때, 일을 마쳤을 때 알려 드려요. 그동안 다른 일을 하고 있어도 돼요.",
            "When an agent waits for a permission or an answer, when an error stops it, and when it is done. Until then you can do something else.",
        ));
        ui.add_space(6.0);
        // Pictures show the state of a new Mac.
        let unasked = notify::is_unasked() || self.shot_path.is_some() && !cfg!(windows);
        ui.horizontal_wrapped(|ui| {
            if unasked {
                if ui.button(tr(lang, "알림 켜기", "Turn on notifications")).clicked() {
                    self.ask_for_notes();
                }
                ui.label(RichText::new(tr(lang, "macOS가 한 번 물어보면 허용을 눌러 주세요", "macOS asks once. Please choose Allow")).size(13.0).color(hues().dim));
            } else if notify::blocked() {
                if ui.button(tr(lang, here("시스템 설정에서 켜기", "Windows 설정에서 켜기"), here("Turn on in System Settings", "Turn on in the Windows settings"))).clicked() {
                    notify::open_system_settings();
                }
                let text = tr(lang, here("macOS에서 DotCrew 알림이 꺼져 있어요", "Windows에서 DotCrew 알림이 꺼져 있어요"), here("DotCrew notifications are turned off in macOS", "DotCrew notifications are turned off in Windows"));
                ui.label(RichText::new(text).size(13.0).color(hues().warn));
            } else {
                if ui.button(tr(lang, "하나 받아 보기", "Send me one")).clicked() {
                    let note = notify::Note {
                        id: "guide".into(),
                        title: "DotCrew".into(),
                        subtitle: tr(lang, "잘 도착했어요", "It works").into(),
                        body: tr(lang, "차례가 되면 이렇게 알려 드릴게요", "This is how I tell you that it is your turn").into(),
                        opens: String::new(),
                    };
                    notify::send(note, self.settings.sound_turn.clone());
                }
                ui.label(RichText::new(tr(lang, "알림이 켜져 있어요", "Notifications are on")).size(13.0).color(hues().dim));
            }
        });
        ui.add_space(4.0);
        ui.label(RichText::new(tr(lang, "무엇을 언제 알릴지는 설정에서 고를 수 있어요", "Choose in the settings what I tell you, and when")).size(13.0).color(hues().faint));
    }

    fn guide_answers(&mut self, ui: &mut egui::Ui) {
        let lang = self.settings.language;
        says(ui, tr(
            lang,
            "Claude Code가 허락을 묻거나 질문을 하면, 터미널로 가지 않고 카드나 이 창에서 답할 수 있어요. 터미널에서도 그대로 답할 수 있어요.",
            "When Claude Code asks for a permission or has a question, answer on the card or in this window and stay where you are. The terminal goes on asking as well.",
        ));
        ui.add_space(6.0);
        let mut on = self.settings.answer_here;
        if crate::ui::check(ui, &mut on, RichText::new(answer_here_name(lang)).font(bold(14.0)).color(hues().text)).changed() {
            self.set_answer_here(on);
        }
        let about = format!("{} {}", answer_here_warning(lang), tr(lang, "Codex는 설정에서 따로 켜요.", "Codex has a switch of its own in the settings."));
        ui.label(RichText::new(about).size(13.0).color(if on { hues().warn } else { hues().faint }));
        if let Some(e) = self.ask_error_text() {
            ui.label(RichText::new(e).size(13.0).color(hues().err));
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr(lang, "카드 여는 단축키", "Key for the card")).font(bold(14.0)));
            ui.add_space(6.0);
            let mut key = self.settings.shortcut;
            for k in Shortcut::ALL {
                ui.selectable_value(&mut key, k, k.name(lang));
            }
            if key != self.settings.shortcut {
                self.settings.shortcut = key;
                self.save_settings();
            }
        });
        if self.keys.is_taken() {
            ui.label(RichText::new(key_taken(lang)).size(13.0).color(hues().warn));
        }
    }

    /// Whoever switches it on here never has to connect a session: only those that are open already need it.
    fn guide_chat(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let lang = self.settings.language;
        says(ui, tr(
            lang,
            "세션을 누르면 지금까지 나눈 말이 메신저처럼 열려요. 아래를 켜면 거기서 다음 할 말도 보낼 수 있어요. 켠 뒤에 여는 세션은 저절로 연결돼요.",
            "Click a session to open it as a chat. Switch this on to write from there as well. Sessions that you open afterwards connect by themselves.",
        ));
        ui.add_space(6.0);
        let mut on = self.settings.send_tasks;
        if crate::ui::check(ui, &mut on, RichText::new(send_tasks_name(lang)).font(bold(14.0)).color(hues().text)).changed() {
            self.set_send_tasks(on);
        }
        ui.label(RichText::new(send_tasks_warning(lang)).size(13.0).color(if on { hues().warn } else { hues().faint }));
        if let Some(e) = self.send_error_text() {
            ui.label(RichText::new(e).size(13.0).color(hues().err));
        }
        if self.settings.send_tasks && snap.sessions.iter().any(|s| takes_words(s) && !self.outbox.is_here(&s.key)) {
            ui.add_space(6.0);
            let text = tr(
                lang,
                "지금 열려 있는 세션은 한 번만 연결해 주세요. 그 세션의 대화를 열면 방법이 나와요.",
                "Sessions that are open now have to be connected once. Open the chat of a session to see how.",
            );
            ui.label(RichText::new(text).size(13.0).color(hues().dim));
        }
        ui.add_space(4.0);
        ui.label(RichText::new(tr(lang, "Claude Code 2.1.287부터 돼요. Codex 대화는 이 스위치 없이도 돼요", "Needs Claude Code 2.1.287 or newer. Chats of Codex work without this switch")).size(13.0).color(hues().faint));
    }
}

/// Whether what is written in the window can reach this session, once it is connected.
pub fn takes_words(s: &Session) -> bool {
    // Sessions inside of a Linux read the settings of Claude Code there.
    s.agent == Agent::Claude && s.open && !crate::wsl::is_inside(&s.key) && s.project_path != crate::services::CLAUDE_APP
}

/// The picture of a scene in words, for people who cannot see it.
fn shows(scene: Scene, lang: Lang) -> &'static str {
    match scene {
        Scene::Sessions => tr(
            lang,
            here("메뉴 막대의 아이콘을 누르면 세션 셋이 있는 카드가 열리는 그림", "시계 옆 아이콘을 오른쪽 클릭하면 세션 셋이 있는 카드가 열리는 그림"),
            here("A click on the icon in the menu bar opens a card with three sessions", "A right click on the icon next to the clock opens a card with three sessions"),
        ),
        Scene::Icon => tr(
            lang,
            "시계 옆 ^ 안에 있는 DotCrew 아이콘을 작업 표시줄로 끌어다 놓는 그림",
            "The DotCrew icon is dragged from behind the ^ next to the clock to the taskbar",
        ),
        Scene::Notes => tr(
            lang,
            here("글을 쓰는 동안 오른쪽 위에 알림이 뜨는 그림", "글을 쓰는 동안 오른쪽 아래에 알림이 뜨는 그림"),
            here("While somebody writes, a notification comes at the top right", "While somebody writes, a notification comes at the bottom right"),
        ),
        Scene::Answers => tr(lang, "카드에서 명령을 읽고 허락하면 에이전트가 다시 일하는 그림", "A command is read and allowed on the card, and the agent goes back to work"),
        Scene::Chat => tr(lang, "창에서 할 말을 적어 보내면 에이전트가 일을 하고 답하는 그림", "Words are written and sent in the window, and the agent works and answers"),
    }
}

fn says(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(14.0).color(hues().dim)).wrap());
}

pub fn answer_here_name(lang: Lang) -> &'static str {
    tr(lang, "여기서 허락하고 답하기", "Allow and answer here")
}

/// Stands next to the switch, wherever that is.
pub fn answer_here_warning(lang: Lang) -> &'static str {
    tr(
        lang,
        "허락하면 그 명령이 바로 실행돼요. 한 번에 하나만 허락되고, 저절로 허락되는 일은 없어요. ~/.claude/settings.json에 훅 하나를 넣고, 끄면 빼요.",
        "What you allow runs at once. Each click allows one request, and nothing is allowed by itself. Adds one hook to ~/.claude/settings.json and removes it when you switch this off.",
    )
}

pub fn send_tasks_name(lang: Lang) -> &'static str {
    tr(lang, "여기서 다음 할 일 보내기", "Send the next task from here")
}

/// Stands next to the switch, wherever that is.
pub fn send_tasks_warning(lang: Lang) -> &'static str {
    tr(
        lang,
        "Claude는 보낸 글을 직접 입력한 말로 받아요. ~/.claude/skills/dotcrew에 작은 mod를 넣고, 끄면 빼요.",
        "Claude takes what you send as if you had typed it there. Adds a small mod in ~/.claude/skills/dotcrew and removes it when you switch this off.",
    )
}

pub fn key_taken(lang: Lang) -> &'static str {
    tr(lang, "다른 프로그램이 이 단축키를 쓰고 있어요. 다른 것을 골라 주세요", "Another program uses this key. Please choose another one")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_has_a_scene_only_where_it_is_hidden() {
        assert_eq!(Scene::all(false), [Scene::Sessions, Scene::Notes, Scene::Answers, Scene::Chat]);
        assert_eq!(Scene::all(true), [Scene::Sessions, Scene::Icon, Scene::Notes, Scene::Answers, Scene::Chat]);
    }

    #[test]
    fn only_open_sessions_of_claude_code_take_words() {
        let any = crate::monitor::demo_sessions(true).remove(0);
        let one = Session { agent: Agent::Claude, open: true, project_path: "/u/App".into(), ..any };
        assert!(takes_words(&one));
        assert!(!takes_words(&Session { open: false, ..one.clone() }));
        assert!(!takes_words(&Session { agent: Agent::Codex, ..one.clone() }));
        assert!(!takes_words(&Session { project_path: crate::services::CLAUDE_APP.into(), ..one }));
    }

    #[test]
    fn says_how_many_sessions_there_are() {
        assert!(found(Some(3), Lang::Ko).contains("3개"));
        assert!(found(Some(1), Lang::En).starts_with("One open session is"));
        assert!(found(Some(0), Lang::En).starts_with("No session"));
        assert!(found(None, Lang::Ko).contains("찾고 있어요"));
    }
}
