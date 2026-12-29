//! What was open when DotCrew ended: the chat, what stood beside the chats, and the agents that ran there.
//!
//! The next start opens it again. An agent ends with the app and is not started without the person: one line says
//! which chats have stopped, and one click goes on with all of them.

use crate::app::DeckApp;
use crate::monitor::{Session, Snapshot};
use crate::settings::{data_dir, write};
use crate::side::Place;
use crate::theme::hues;
use crate::ui::quiet_button;
use crate::{codex_say, past, send, services};
use egui::{Align, CornerRadius, Frame, Label, Layout, Margin, RichText, Ui};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

const FILE: &str = "left.json";
/// How often it is looked up what is open.
const EVERY: Duration = Duration::from_secs(4);

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Left {
    /// The transcript of the chat on the screen. Empty without one.
    pub chat: String,
    /// What stood beside the chats of these projects.
    pub places: BTreeMap<String, Place>,
    pub stopped: Vec<Stopped>,
}

/// A chat whose agent ran in DotCrew, and ends with it.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Stopped {
    /// Its transcript.
    pub key: String,
    /// The folder in which the agent finds it again.
    pub place: String,
    pub title: String,
}

impl Stopped {
    /// Goes on with it. `None` if that is no name of a session: it becomes a part of a command.
    pub fn command(&self) -> Option<String> {
        let (program, id) = match codex_say::id_of(&self.key) {
            Some(id) => ("codex resume", id),
            None => ("claude --resume", send::id_of(&self.key)?),
        };
        let is_name = id.starts_with(|c: char| c.is_ascii_alphanumeric()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        is_name.then(|| format!("{program} {id}"))
    }

    fn can_go_on(&self) -> bool {
        self.command().is_some() && Path::new(&self.key).is_file() && Path::new(&self.place).is_dir()
    }
}

impl Left {
    fn load() -> Left {
        let saved = std::fs::read_to_string(data_dir().join(FILE)).ok();
        saved.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn save(&self) {
        write(FILE, &serde_json::to_string(self).unwrap_or_default());
    }
}

/// Keeps the file as things are.
pub struct Keeper {
    saved: Left,
    /// Chats that have stopped with an earlier run, until the person goes on with them or closes the line.
    pub stopped: Vec<Stopped>,
    /// Which chat runs in which terminal, by the number of its shell.
    runs: HashMap<u32, Stopped>,
    /// The processes above that of an agent. They do not change.
    above: HashMap<u32, Vec<u32>>,
    /// How it was the last time. Only what stays for a moment is kept: when the computer shuts down, everything ends
    /// a little before DotCrew does.
    was: Option<Left>,
    looked: Instant,
    began: SystemTime,
}

impl Default for Keeper {
    fn default() -> Keeper {
        Keeper { saved: Left::default(), stopped: vec![], runs: HashMap::new(), above: HashMap::new(), was: None, looked: Instant::now(), began: SystemTime::now() }
    }
}

impl Keeper {
    /// The chats that run in terminals of DotCrew now. `desks`: the shell of each agent, and what was started in it.
    fn running(&mut self, desks: &[(String, u32, Option<String>)], sessions: &[Session], parents: impl Fn(u32) -> Vec<u32>) -> Vec<Stopped> {
        self.runs.retain(|shell, _| desks.iter().any(|(_, s, _)| s == shell));
        if desks.is_empty() {
            self.above.clear();
            return vec![];
        }
        self.above.retain(|pid, _| sessions.iter().any(|s| s.pid == Some(*pid)));
        for s in sessions {
            let by_process = s.pid.and_then(|pid| {
                let above = self.above.entry(pid).or_insert_with(|| parents(pid));
                desks.iter().find(|(_, shell, _)| *shell == pid || above.contains(shell))
            });
            // One that rests may show no process.
            let id = codex_say::id_of(&s.key).or(send::id_of(&s.key)).unwrap_or_default();
            let by_name = || desks.iter().find(|(_, shell, command)| !self.runs.contains_key(shell) && !id.is_empty() && command.as_ref().is_some_and(|c| c.ends_with(&format!(" {id}"))));
            if let Some((place, shell, _)) = by_process.or_else(by_name) {
                let title = match self.runs.get(shell) {
                    _ if !s.title.is_empty() => s.title.clone(),
                    Some(known) if known.key == s.key => known.title.clone(),
                    // The first words of the person say more than the name of the project.
                    _ => past::one(Path::new(&s.key)).map_or_else(|| s.project_name.clone(), |p| p.title),
                };
                self.runs.insert(*shell, Stopped { key: s.key.clone(), place: place.clone(), title });
            }
        }
        desks.iter().filter_map(|(_, shell, _)| self.runs.get(shell).cloned()).collect()
    }

    /// The person went on with this one somewhere else.
    fn forget_continued(&mut self, sessions: &[Session]) {
        let began = self.began;
        self.stopped.retain(|one| !sessions.iter().any(|s| s.key == one.key && s.open && s.modified > began));
    }
}

impl DeckApp {
    /// At the start: everything stands where it was. What costs something only begins once it is seen.
    pub fn open_what_was_left(&mut self) {
        let left = Left::load();
        self.side.restore(&left.places);
        self.left.stopped = left.stopped.iter().filter(|s| s.can_go_on()).cloned().collect();
        if self.guide.is_none() && self.chat.is_none() && !left.chat.is_empty() {
            if let Some(past) = past::one(Path::new(&left.chat)) {
                let title = left.stopped.iter().find(|s| s.key == left.chat).map(|s| s.title.clone());
                let mut s = past.session();
                s.title = title.unwrap_or(s.title);
                self.chat = Some(crate::chat::Chat::of(&s));
            }
        }
        self.left.saved = left;
    }

    /// Keeps what is open now. `last`: DotCrew is about to end.
    pub fn keep_what_is_open(&mut self, snap: &Snapshot, last: bool) {
        if self.quitting || !last && self.left.looked.elapsed() < EVERY {
            return;
        }
        self.left.looked = Instant::now();
        self.left.forget_continued(&snap.sessions);
        let mut stopped = self.left.running(&self.side.agents(), &snap.sessions, services::parents);
        for old in &self.left.stopped {
            if !stopped.iter().any(|s| s.key == old.key) {
                stopped.push(old.clone());
            }
        }
        stopped.sort_by(|a, b| a.key.cmp(&b.key));
        let chat = self.chat.as_ref().filter(|c| !c.is_new()).map(|c| c.key.clone()).unwrap_or_default();
        let now = Left { chat, places: self.side.places(), stopped };
        let stays = last || self.left.was.as_ref() == Some(&now);
        if stays && now != self.left.saved {
            now.save();
            self.left.saved = now.clone();
        }
        self.left.was = Some(now);
    }

    /// Those that are still closed.
    fn stopped_chats(&self, snap: &Snapshot) -> Vec<Stopped> {
        let runs = |one: &Stopped| snap.sessions.iter().any(|s| s.key == one.key && s.open);
        // Before the first look nobody knows.
        self.left.stopped.iter().filter(|s| snap.scanned_at.is_some() && !runs(s)).cloned().collect()
    }

    /// The chats that ended with DotCrew. `beside`: the chat on the screen, which has a button of its own for this.
    pub fn stopped_line(&mut self, ui: &mut Ui, snap: &Snapshot, beside: Option<&str>) {
        let all = self.stopped_chats(snap);
        if all.iter().all(|s| beside == Some(s.key.as_str())) {
            return;
        }
        let n = all.len();
        let text = match (n, self.ko()) {
            (1, true) => "멈춘 대화가 있어요".into(),
            (1, false) => "A chat has stopped".into(),
            (_, true) => format!("멈춘 대화가 {n}개 있어요"),
            (_, false) => format!("{n} chats have stopped"),
        };
        let names = all.iter().map(|s| s.title.as_str()).collect::<Vec<_>>().join(", ");
        let why = self.t("DotCrew가 꺼질 때 함께 멈췄어요. 나눈 말은 그대로 있어요", "They stopped when DotCrew quit. What was said is still there");
        let label = if n == 1 { self.t("이어서 하기", "Go on") } else { self.t("모두 이어서 하기", "Go on with all") };
        let (mut go, mut close) = (false, false);
        Frame::NONE.fill(hues().card_hi).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(14, 9)).show(ui, |ui| {
            ui.allocate_ui_with_layout(egui::Vec2::new(ui.available_width(), 38.0), Layout::right_to_left(Align::Center), |ui| {
                close = quiet_button(ui, self.t("닫기", "Close"));
                ui.add_space(6.0);
                go = ui.button(label).clicked();
                ui.add_space(8.0);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.add(Label::new(RichText::new(text).size(14.0).color(hues().text)).truncate()).on_hover_text(why);
                    ui.add(Label::new(RichText::new(&names).size(13.0).color(hues().dim)).truncate()).on_hover_text(&names);
                });
            });
        });
        ui.add_space(10.0);
        if go {
            for one in &all {
                if let Some(command) = one.command() {
                    let desk = self.start_beside(&one.place, &command, ui.ctx());
                    if let Some(chat) = self.chat.as_mut().filter(|c| c.key == one.key) {
                        chat.goes_on(desk);
                    }
                }
            }
        }
        if go || close {
            self.left.stopped.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "01a2c08e-6ed5-7643-b87e-7fb5a63c05ba";

    fn one(key: &str) -> Stopped {
        Stopped { key: key.into(), place: "/a".into(), title: "x".into() }
    }

    fn session(key: &str, pid: Option<u32>) -> Session {
        let mut s = crate::monitor::demo_sessions(false).remove(0);
        (s.key, s.pid, s.title, s.open, s.modified) = (key.into(), pid, "Tidy up".into(), true, SystemTime::now());
        s
    }

    #[test]
    fn only_a_name_becomes_a_command() {
        assert_eq!(one(&format!("/p/{ID}.jsonl")).command(), Some(format!("claude --resume {ID}")));
        assert_eq!(one(&format!("/h/sessions/2026/12/29/rollout-2026-12-29T15-48-09-{ID}.jsonl")).command(), Some(format!("codex resume {ID}")));
        for bad in ["", "/p/a; rm b.jsonl", "/p/--help.jsonl", "/p/$(x).jsonl"] {
            assert_eq!(one(bad).command(), None, "{bad}");
        }
    }

    #[test]
    fn a_chat_is_found_by_its_process_and_else_by_its_name() {
        let mut keeper = Keeper::default();
        let desks = [("/a".to_string(), 10, Some("claude".to_string())), ("/b".to_string(), 20, Some(format!("claude --resume {ID}")))];
        let parents = |pid| if pid == 12 { vec![11, 10, 1] } else { vec![1] };
        let resumed = format!("/p/{ID}.jsonl");
        let all = [session("/p/first.jsonl", Some(12)), session(&resumed, None), session("/p/elsewhere.jsonl", Some(99))];
        let names = |found: Vec<Stopped>| found.into_iter().map(|s| (s.key, s.place)).collect::<Vec<_>>();
        let both = vec![("/p/first.jsonl".to_string(), "/a".to_string()), (resumed, "/b".to_string())];
        assert_eq!(names(keeper.running(&desks, &all, parents)), both);
        // It rests and is no longer in the list, but its terminal is still there.
        assert_eq!(names(keeper.running(&desks, &[], parents)), both);
        // Another chat in the same terminal takes its place.
        assert_eq!(names(keeper.running(&desks[..1], &[session("/p/second.jsonl", Some(12))], parents)), [("/p/second.jsonl".to_string(), "/a".to_string())]);
        assert!(keeper.running(&[], &all, parents).is_empty());
    }

    #[test]
    fn what_goes_on_elsewhere_is_no_longer_offered() {
        let mut keeper = Keeper { stopped: vec![one("/p/a.jsonl"), one("/p/b.jsonl")], ..Default::default() };
        let old = Session { modified: SystemTime::UNIX_EPOCH, ..session("/p/a.jsonl", None) };
        keeper.forget_continued(&[old]);
        assert_eq!(keeper.stopped.len(), 2);
        keeper.began = SystemTime::UNIX_EPOCH;
        keeper.forget_continued(&[session("/p/a.jsonl", None)]);
        assert_eq!(keeper.stopped, [one("/p/b.jsonl")]);
    }

    #[test]
    fn an_old_or_broken_file_does_no_harm() {
        assert_eq!(serde_json::from_str::<Left>("{}").unwrap(), Left::default());
        assert_eq!(serde_json::from_str::<Left>(r#"{"stopped":[{"key":"/p/a.jsonl"}],"other":1}"#).unwrap().stopped[0].key, "/p/a.jsonl");
    }
}
