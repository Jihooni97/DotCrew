//! Quiet for an hour, for a meeting. It ends by itself, and then one notification says what came together.

use crate::monitor::Session;
use crate::notify::Note;
use crate::settings::{tr, Lang, Settings, Tell};
use crate::turn::Status;
use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};
use std::time::{Duration, UNIX_EPOCH};

const LONG: i64 = 60 * 60;

/// From when until when, in seconds. Saved, so that a new start of the app does not end it.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(default)]
pub struct Hush {
    from: i64,
    /// 0 without any.
    until: i64,
}

impl Hush {
    pub fn start(now: i64) -> Hush {
        Hush { from: now, until: now + LONG }
    }

    /// Also for the moment between its end and the notification about it, so that nothing is told twice.
    pub fn is_on(&self) -> bool {
        self.until != 0
    }

    /// A clock that was set back must not make it longer.
    pub fn is_over(&self, now: i64) -> bool {
        self.is_on() && !(self.from..self.until).contains(&now)
    }

    /// "Quiet until 16:30"
    pub fn text(&self, lang: Lang) -> String {
        let time = Local.timestamp_opt(self.until, 0).single().map(|t| t.format("%H:%M").to_string()).unwrap_or_default();
        if lang == Lang::Ko { format!("{time}까지 조용해요") } else { format!("Quiet until {time}") }
    }

    /// What came together and still matters, with its sound. `None` if there is nothing.
    pub fn note(&self, sessions: &[Session], settings: &Settings) -> Option<(Note, String)> {
        let ko = settings.language == Lang::Ko;
        let from = UNIX_EPOCH + Duration::from_secs(self.from.max(0) as u64);
        let since = |s: &Session| s.waiting_since.map_or(s.modified, Into::into) >= from;
        let heard: Vec<&Session> = sessions.iter().filter(|s| settings.tell(&s.project_name) != Tell::Off && since(s)).collect();
        let waiting: Vec<&Session> = heard
            .iter()
            .copied()
            .filter(|s| match s.status {
                Status::YourTurn => settings.tell_turn,
                Status::Failed => settings.tell_failed,
                _ => false,
            })
            .collect();
        let done = heard.iter().filter(|s| s.status == Status::Done && s.unseen && settings.tell_done).count();
        let finished = match done {
            0 => String::new(),
            n if ko => format!("새로 끝난 일 {n}개"),
            1 => "1 new result".into(),
            n => format!("{n} new results"),
        };
        let (subtitle, body) = match waiting.len() {
            0 if done == 0 => return None,
            0 => (finished, String::new()),
            n => {
                let mut names: Vec<&str> = Vec::new();
                for s in &waiting {
                    if !names.contains(&s.project_name.as_str()) {
                        names.push(&s.project_name);
                    }
                }
                let lines = [crate::notify::shorten(&names.join(", "), 60), finished];
                let body = lines.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
                (if ko { format!("내 차례 {n}개") } else { format!("Your turn: {n}") }, body)
            }
        };
        let aloud = waiting.iter().any(|s| settings.tell(&s.project_name) == Tell::Aloud);
        let note = Note {
            id: "hush".into(),
            title: tr(settings.language, "조용한 시간이 끝났어요", "The quiet hour is over").into(),
            subtitle,
            body,
            // The only one is opened at once. With more of them, the list is the place to go.
            opens: match waiting[..] {
                [one] if done == 0 => crate::chat::opens(one),
                _ => String::new(),
            },
        };
        Some((note, if aloud { settings.sound_turn.clone() } else { "none".into() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::demo_sessions;
    use std::time::SystemTime;

    const NOW: i64 = 1_800_000_000;

    fn at(secs: i64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs as u64)
    }

    fn session(project: &str, status: Status, when: i64) -> Session {
        let mut s = demo_sessions(true).remove(0);
        (s.project_name, s.status, s.modified, s.unseen) = (project.into(), status, at(when), status == Status::Done);
        s.project_path = format!("/{project}");
        s.waiting_since = (status == Status::YourTurn).then(|| at(when).into());
        s
    }

    #[test]
    fn it_ends_by_itself() {
        let hush = Hush::start(NOW);
        assert_eq!([NOW, NOW + LONG - 1, NOW + LONG, NOW - 1].map(|t| hush.is_over(t)), [false, false, true, true]);
        assert!(hush.is_on() && !Hush::default().is_on() && !Hush::default().is_over(NOW));
        assert_eq!(serde_json::from_str::<Hush>(&serde_json::to_string(&hush).unwrap()).unwrap(), hush);
    }

    #[test]
    fn one_note_tells_what_came_together() {
        let (hush, all) = (Hush::start(NOW), Settings { language: Lang::Ko, ..Default::default() });
        let of = |sessions: &[Session], settings: &Settings| hush.note(sessions, settings).map(|(n, sound)| (n.subtitle, n.body, sound, n.opens.is_empty()));
        let ask = |project: &str| session(project, Status::YourTurn, NOW + 60);
        let text = |s: &str| s.to_string();

        assert_eq!(of(&[session("a", Status::YourTurn, NOW - 60), session("b", Status::Working, NOW + 60)], &all), None, "told before, or nothing to tell");
        assert_eq!(of(&[ask("a")], &all), Some((text("내 차례 1개"), text("a"), text("knock"), false)), "the only one is opened");
        let many = [ask("a"), ask("a"), session("b", Status::Failed, NOW + 60), session("c", Status::Done, NOW + 60)];
        assert_eq!(of(&many, &all), Some((text("내 차례 3개"), text("a, b\n새로 끝난 일 1개"), text("knock"), true)));
        assert_eq!(of(&many[3..], &all), Some((text("새로 끝난 일 1개"), String::new(), text("none"), true)));
        let seen = Session { unseen: false, ..many[3].clone() };
        assert_eq!(of(&[seen], &all), None);

        let mut chosen = Settings { tell_others: Tell::Off, ..all.clone() };
        assert_eq!(of(&many, &chosen), None);
        chosen.tell_projects.insert("a".into(), Tell::Silent);
        assert_eq!(of(&many, &chosen), Some((text("내 차례 2개"), text("a"), text("none"), true)));
        assert_eq!(of(&many, &Settings { tell_turn: false, tell_failed: false, tell_done: false, ..all }), None);
    }
}
