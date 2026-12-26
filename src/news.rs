//! What is worth a notification, and what it says.

use crate::monitor::{Agent, Session};
use crate::notify::{self, Note};
use crate::settings::{tr, Lang, Settings, Tell};
use crate::turn::Status;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// Results older than this are no news, for example when the app finds a session late.
const NEWS_FOR: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct News {
    /// The last thing told about each session.
    told: HashMap<String, String>,
    /// Sessions whose conversation was nearly full once. A long one gets there again and again.
    full: HashSet<String>,
    /// What was there when the app started is not news either.
    started: bool,
}

impl News {
    /// Notes to send now, each with its sound. Every question and every result is told once.
    pub fn collect(&mut self, sessions: &[Session], settings: &Settings) -> Vec<(Note, String)> {
        let mut found = Vec::new();
        for s in sessions.iter().filter(|s| !s.moment.is_empty()) {
            if self.told.insert(s.key.clone(), s.moment.clone()).as_ref() != Some(&s.moment) && self.started {
                found.extend(note(s, settings).map(|(note, sound)| (s, note, sound)));
            }
        }
        for s in sessions.iter().filter(|s| s.full.is_some_and(|f| f.is_nearly_full())) {
            if self.full.insert(s.key.clone()) && self.started && settings.tell_full {
                found.push((s, full_note(s, settings.language), "none".into()));
            }
        }
        self.started = true;
        // What a project keeps to itself counts as told: turned on again, it tells nothing old.
        let heard = |(s, note, sound): (&Session, Note, String)| match settings.tell(&s.project_name) {
            Tell::Aloud => Some((note, sound)),
            Tell::Silent => Some((note, "none".into())),
            Tell::Off => None,
        };
        found.into_iter().filter_map(heard).collect()
    }
}

fn title(s: &Session) -> String {
    if s.title.is_empty() { s.project_name.clone() } else { format!("{} · {}", s.project_name, notify::shorten(&s.title, 40)) }
}

/// There is still time to say once more what must not get lost.
fn full_note(s: &Session, lang: Lang) -> Note {
    Note {
        // Next to what else there is to tell about this session, not in its place.
        id: format!("full-{}", s.key),
        title: title(s),
        subtitle: tr(lang, "대화가 거의 찼어요", "The conversation is nearly full").into(),
        body: tr(lang, "곧 앞 내용이 요약돼요. 꼭 지킬 것은 파일에 적어 두라고 하면 안전해요", "What was said before will be summed up soon. Have it write down in a file what must not get lost").into(),
        opens: crate::seen::opens(s),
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
            let changed = s.changed.text(lang == Lang::Ko);
            (who, [changed, notify::summary(&s.last_text)].into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"), &settings.sound_done)
        }
        Status::Working if settings.tell_still && s.still_since.is_some() => {
            (tr(lang, "오래 조용해요", "Silent for long"), format!("{}\n{}", s.activity, notify::shorten(&s.ask_detail, 60)).trim_end().into(), &settings.sound_turn)
        }
        _ => return None,
    };
    // A question is answered where it is asked. Everything else is about the project.
    let opens = if s.status.needs_you() { crate::jump::opens(s) } else { crate::seen::opens(s) };
    let note = Note { id: s.key.clone(), title: title(s), subtitle: subtitle.into(), body, opens };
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
    fn a_project_can_be_silent_or_off() {
        let mut news = News { started: true, ..Default::default() };
        let mut settings = Settings::default();
        let project = session(Status::YourTurn, "").project_name;
        let mut ask = |n: u32, settings: &Settings| news.collect(&[session(Status::YourTurn, &format!("ask {n}"))], settings).pop().map(|n| n.1);
        assert_eq!(ask(1, &settings).as_deref(), Some("knock"));
        settings.tell_others = Tell::Silent;
        assert_eq!(ask(2, &settings).as_deref(), Some("none"));
        settings.tell_projects.insert(project.clone(), Tell::Aloud);
        assert_eq!(ask(3, &settings).as_deref(), Some("knock"), "chosen by hand");
        settings.tell_projects.insert(project, Tell::Off);
        assert_eq!(ask(4, &settings), None);
        assert_eq!(ask(4, &Settings::default()), None, "nothing old when it is turned on again");
    }

    #[test]
    fn long_silence_is_told_once() {
        let mut news = News { started: true, ..Default::default() };
        let still = |moment: &str| Session { still_since: Some(SystemTime::now()), ..session(Status::Working, moment) };
        let all = Settings::default();
        assert_eq!([told(&mut news, &still("still 1"), &all), told(&mut news, &still("still 1"), &all), told(&mut news, &still("still 2"), &all)], [1, 0, 1]);
        assert_eq!(told(&mut news, &still("still 3"), &Settings { tell_still: false, ..all }), 0);
    }

    #[test]
    fn a_full_conversation_is_told_once_for_each_session() {
        let full = |percent| Session { full: Some(crate::full::Fill { percent, sums_up: true }), ..session(Status::Working, "") };
        let (mut news, all) = (News { started: true, ..Default::default() }, Settings::default());
        assert_eq!([80, 85, 90, 10, 86].map(|p| told(&mut news, &full(p), &all)), [0, 1, 0, 0, 0]);
        let mut late = News::default();
        assert_eq!([90, 91].map(|p| told(&mut late, &full(p), &all)), [0, 0], "it was full when the app started");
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
