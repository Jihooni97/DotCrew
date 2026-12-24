//! What is worth a notification, and what it says.

use crate::monitor::{Agent, Session};
use crate::notify::{self, Note};
use crate::settings::{tr, Settings};
use crate::turn::Status;
use std::collections::HashMap;
use std::time::Duration;

/// Results older than this are no news, for example when the app finds a session late.
const NEWS_FOR: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct News {
    /// The last thing told about each session.
    told: HashMap<String, String>,
    /// What was there when the app started is not news either.
    started: bool,
}

impl News {
    /// Notes to send now, each with its sound. Every question and every result is told once.
    pub fn collect(&mut self, sessions: &[Session], settings: &Settings) -> Vec<(Note, String)> {
        let mut out = Vec::new();
        for s in sessions.iter().filter(|s| !s.moment.is_empty()) {
            if self.told.insert(s.key.clone(), s.moment.clone()).as_ref() != Some(&s.moment) && self.started {
                out.extend(note(s, settings));
            }
        }
        self.started = true;
        out
    }
}

fn note(s: &Session, settings: &Settings) -> Option<(Note, String)> {
    let lang = settings.language;
    let fresh = s.modified.elapsed().unwrap_or_default() < NEWS_FOR;
    let (subtitle, body, sound) = match s.status {
        Status::YourTurn if settings.tell_turn => {
            let mut body = s.activity.clone();
            if !s.ask_detail.is_empty() {
                body = format!("{body}\n{}", notify::shorten(&s.ask_detail, 60));
            }
            (tr(lang, "내 차례", "Your turn"), body, &settings.sound_turn)
        }
        Status::Failed if settings.tell_failed && fresh => {
            (tr(lang, "에러로 멈췄어요", "Stopped by an error"), notify::summary(&s.last_text), &settings.sound_turn)
        }
        Status::Done if settings.tell_done && fresh && !s.stopped && s.turn_secs >= settings.done_after_secs as f64 => {
            let who = match s.agent {
                Agent::Claude => tr(lang, "Claude 작업 완료", "Claude is done"),
                Agent::Codex => tr(lang, "Codex 작업 완료", "Codex is done"),
            };
            let changed = s.changed.text(lang == crate::settings::Lang::Ko);
            (who, [changed, notify::summary(&s.last_text)].into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"), &settings.sound_done)
        }
        _ => return None,
    };
    let title = if s.title.is_empty() { s.project_name.clone() } else { format!("{} · {}", s.project_name, notify::shorten(&s.title, 40)) };
    // A question is answered where it is asked. Everything else is about the project.
    let opens = if s.status.needs_you() { crate::jump::opens(s) } else { s.project_path.clone() };
    let note = Note { id: s.key.clone(), title, subtitle: subtitle.into(), body, opens };
    Some((note, sound.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::demo_sessions;
    use std::time::SystemTime;

    fn session(status: Status, moment: &str) -> Session {
        let mut s = demo_sessions(true).remove(0);
        (s.status, s.moment, s.modified, s.turn_secs) = (status, moment.into(), SystemTime::now(), 20.0);
        s
    }

    fn told(news: &mut News, s: &Session, settings: &Settings) -> usize {
        news.collect(std::slice::from_ref(s), settings).len()
    }

    #[test]
    fn each_question_is_told_once() {
        let (mut news, all) = (News::default(), Settings::default());
        assert_eq!(told(&mut news, &session(Status::YourTurn, "ask 1"), &all), 0, "it was there at the start");
        assert_eq!(told(&mut news, &session(Status::YourTurn, "ask 1"), &all), 0);
        assert_eq!(told(&mut news, &session(Status::Working, ""), &all), 0);
        assert_eq!(told(&mut news, &session(Status::YourTurn, "ask 1"), &all), 0);
        assert_eq!(told(&mut news, &session(Status::YourTurn, "ask 2"), &all), 1, "at once, however soon it comes");
        assert_eq!(told(&mut news, &session(Status::YourTurn, "ask 3"), &Settings { tell_turn: false, ..all }), 0);
    }

    #[test]
    fn only_results_worth_it_are_told() {
        let mut news = News { started: true, ..Default::default() };
        let every = Settings { done_after_secs: 0, ..Default::default() };
        assert_eq!(told(&mut news, &session(Status::Done, "done 1"), &every), 1);
        assert_eq!(told(&mut news, &session(Status::Done, "done 2"), &Settings::default()), 0, "20 seconds are short");
        assert_eq!(told(&mut news, &Session { stopped: true, ..session(Status::Done, "done 3") }, &every), 0);
        let old = SystemTime::now() - Duration::from_secs(300);
        assert_eq!(told(&mut news, &Session { modified: old, ..session(Status::Done, "done 4") }, &every), 0);
        let mut s = session(Status::Failed, "failed 1");
        s.last_text = "API Error: 529".into();
        let (note, sound) = news.collect(&[s], &every).remove(0);
        assert_eq!((note.title.as_str(), note.body.as_str(), sound.as_str()), ("payment-server · 결제 테이블 마이그레이션", "API Error: 529", "knock"));
    }
}
