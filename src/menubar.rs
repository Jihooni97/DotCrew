//! The menu bar item: one glance shows whether a session waits for the person.
//!
//! Icon: the chosen pixel character with one light per agent: gold works, blue sleeps, fire red waits
//! for the person. The number of waiting ones stands next to the icon.

use crate::accounts::{Accounts, Login};
use crate::ask::Said;
use crate::card::{Entry, Gauge, Part, Tone};
use crate::hush::Hush;
use crate::monitor::{fmt_still, fmt_waited, Session, Snapshot};
use crate::pixels::{Counts, Inks, Lights, Pixel};
use crate::settings::{tr, Lang};
use crate::turn::Status;
use crate::updates::Update;

pub use crate::os::menubar::*;

/// Sessions on the card; the window shows the rest.
const MAX_CARDS: usize = 8;

/// What the icon shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Face {
    pub pixel: Pixel,
    pub lights: Lights,
    pub counts: Counts,
}

/// Everything the menu bar shows. Compared with the last one, so the card is only rebuilt on change.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Model {
    pub face: Face,
    /// Text next to the icon: the number of waiting sessions, or nothing.
    pub title: String,
    pub entries: Vec<Entry>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action {
    ShowWindow,
    /// Show the limits, and how to log in.
    ShowUsage,
    OpenProject(String),
    /// Go to where the session with this key waits.
    GoTo(String),
    /// The person allows or denies the request with this name, or answers its questions.
    Answer(String, Said),
    /// Answer this request in the window, in one's own words.
    Write(String),
    /// Show the sessions, where the whole request is.
    ShowAsk,
    /// Open the page of the new version.
    GetUpdate,
    /// No notifications for an hour, or again from now on.
    Hush(bool),
    Quit,
}

pub const ID_SHOW: &str = "show";
const ID_USAGE: &str = "usage";
const ID_QUIT: &str = "quit";
const ID_UPDATE: &str = "update";
const ID_MORE: &str = "more";
const ID_HUSH: &str = "hush";
const ID_HEAR: &str = "hear";
/// Followed by the session, since two of them can be in one project, and by what to open.
const ID_PROJECT: &str = "project:";
/// Followed by the session.
const ID_GO: &str = "go:";
/// Followed by the request.
const ID_ALLOW: &str = "allow:";
const ID_ALWAYS: &str = "always:";
const ID_DENY: &str = "deny:";
const ID_LOOK: &str = "look:";
const ID_WRITE: &str = "write:";
/// Followed by the question, the option, and the request.
const ID_PICK: &str = "pick:";
/// Followed by the question and the request.
const ID_NEXT: &str = "next:";
const ID_BACK: &str = "back:";
/// Before the others: there is more to click after this.
const ID_STAYS: &str = "stays:";

/// Answers that cannot be taken back. Such a click must not hit something that has only just come there.
pub fn lets_go_on(id: &str) -> bool {
    let id = id.strip_prefix(ID_STAYS).unwrap_or(id);
    [ID_ALLOW, ID_ALWAYS, ID_PICK, ID_NEXT].iter().any(|name| id.starts_with(name))
}

/// The card stays open after a click on this.
pub fn stays(id: &str) -> bool {
    id.starts_with(ID_STAYS)
}

pub fn action(id: &str) -> Option<Action> {
    let id = id.strip_prefix(ID_STAYS).unwrap_or(id);
    // A number, and what follows it.
    let part = |s: &str| s.split_once(':').and_then(|(n, rest)| Some((n.parse::<usize>().ok()?, rest.to_string())));
    match id {
        ID_SHOW | ID_MORE => Some(Action::ShowWindow),
        _ if id.starts_with(ID_USAGE) => Some(Action::ShowUsage),
        ID_UPDATE => Some(Action::GetUpdate),
        ID_QUIT => Some(Action::Quit),
        ID_HUSH => Some(Action::Hush(true)),
        ID_HEAR => Some(Action::Hush(false)),
        _ if id.starts_with(ID_GO) => Some(Action::GoTo(id[ID_GO.len()..].into())),
        _ if id.starts_with(ID_LOOK) => Some(Action::ShowAsk),
        _ if id.starts_with(ID_ALLOW) => Some(Action::Answer(id[ID_ALLOW.len()..].into(), Said::Allow)),
        _ if id.starts_with(ID_ALWAYS) => Some(Action::Answer(id[ID_ALWAYS.len()..].into(), Said::Always)),
        _ if id.starts_with(ID_WRITE) => Some(Action::Write(id[ID_WRITE.len()..].into())),
        _ if id.starts_with(ID_PICK) => {
            let (question, rest) = part(&id[ID_PICK.len()..])?;
            let (option, ask) = part(&rest)?;
            Some(Action::Answer(ask, Said::Pick(question, option)))
        }
        _ if id.starts_with(ID_NEXT) => part(&id[ID_NEXT.len()..]).map(|(q, ask)| Action::Answer(ask, Said::Next(q))),
        _ if id.starts_with(ID_BACK) => part(&id[ID_BACK.len()..]).map(|(q, ask)| Action::Answer(ask, Said::Back(q))),
        _ if id.starts_with(ID_DENY) => Some(Action::Answer(id[ID_DENY.len()..].into(), Said::Deny)),
        _ => {
            let (_, path) = id.strip_prefix(ID_PROJECT)?.split_once('\n')?;
            Some(if path.is_empty() { Action::ShowWindow } else { Action::OpenProject(path.to_string()) })
        }
    }
}

pub fn model(pixel: Pixel, lights: Lights, snap: &Snapshot, accounts: Accounts, lang: Lang, update: Option<&Update>, hush: Hush, figure: impl Fn(&str) -> u32) -> Model {
    let of = |f: &dyn Fn(&Session) -> bool| -> Vec<&Session> { snap.sessions.iter().filter(|s| f(s)).collect() };
    let mine = of(&|s| s.status.needs_you());
    let working = of(&|s| s.status == Status::Working);
    let sleeping = of(&|s| s.sleeps());
    let all: Vec<&Session> = [&mine[..], &working, &sleeping].concat();
    let entry = |id: &str, part: Part| Entry { id: id.into(), part };
    let mut entries: Vec<Entry> = all.iter().take(MAX_CARDS).flat_map(|s| std::iter::once(card(s, figure(&s.project_name), lang)).chain(answers(s, lang))).collect();
    if all.is_empty() {
        entries.push(entry("", Part::Note { text: tr(lang, "모두 쉬는 중이에요", "The crew is off duty").into() }));
    }
    if all.len() > MAX_CARDS {
        let more = all.len() - MAX_CARDS;
        entries.push(entry(ID_MORE, Part::Line { text: if lang == Lang::Ko { format!("외 {more}개 더 보기") } else { format!("Show {more} more") } }));
    }
    for (login, id, text) in [
        (accounts.claude, "usage:claude", tr(lang, "Claude 로그인 필요", "Claude: log in")),
        (accounts.codex, "usage:codex", tr(lang, "Codex 로그인 필요", "Codex: log in")),
    ] {
        if login == Login::Out {
            entries.push(entry(id, Part::Line { text: text.into() }));
        }
    }
    if let Some(update) = update {
        entries.push(entry(ID_UPDATE, Part::Line { text: format!("{} {}", update.text(lang), tr(lang, "받기", "is out")) }));
    }
    let now = chrono::Utc::now().timestamp();
    let mut gauges = Vec::new();
    for (agent, limits) in [("Claude", &snap.claude_limits), ("Codex", &snap.codex_limits)] {
        let windows = limits.iter().flat_map(|l| &l.windows).filter(|w| w.left(now).is_some());
        gauges.extend(windows.map(|w| Gauge { agent, window: w.name(lang), percent: w.used.round() as u8 }));
    }
    if !gauges.is_empty() {
        entries.push(entry(ID_USAGE, Part::Limits(gauges)));
        let all = [("Claude", snap.claude_limits.as_ref()), ("Codex", snap.codex_limits.as_ref())];
        entries.extend(crate::budget::soonest(all, &snap.pace, now, lang).map(|text| entry("", Part::Note { text })));
    }
    // The card stays, so that the person sees that it worked.
    let (id, text) = if hush.is_on() { (ID_HEAR, format!("{} · {}", hush.text(lang), tr(lang, "풀기", "End"))) } else { (ID_HUSH, tr(lang, "1시간 조용히", "Quiet for 1 hour").into()) };
    entries.push(entry(&format!("{ID_STAYS}{id}"), Part::Line { text }));
    entries.push(entry(ID_SHOW, Part::Open { text: tr(lang, "DotCrew 열기", "Open DotCrew").into() }));
    entries.push(entry(ID_QUIT, Part::Quit { text: tr(lang, "종료", "Quit").into() }));
    Model {
        face: Face { pixel, lights, counts: Counts { waiting: mine.len(), working: working.len(), sleeping: sleeping.len() } },
        title: if mine.is_empty() { String::new() } else { mine.len().to_string() },
        entries,
    }
}

fn card(s: &Session, figure: u32, lang: Lang) -> Entry {
    let tone = match s.status {
        Status::YourTurn => Tone::Turn,
        Status::Failed => Tone::Failed,
        Status::Working => Tone::Working,
        Status::Done => Tone::Done,
        _ => Tone::Sleeping,
    };
    let mut lines = vec![s.title.clone(), s.project_name.clone()];
    lines.retain(|l| !l.is_empty());
    if s.status.needs_you() {
        // What it says comes first, then who says it.
        lines.reverse();
        lines = vec![s.activity.clone(), lines.join(", ")];
    }
    let ko = lang == Lang::Ko;
    let mut add = |text: String| {
        if let Some(last) = lines.last_mut().filter(|_| !text.is_empty()) {
            *last = format!("{last}, {text}");
        }
    };
    if s.still_since.is_some() {
        add(s.activity.clone());
    }
    // Only when it matters.
    if let Some(full) = s.full.filter(|f| f.is_nearly_full() && s.status != Status::Resting) {
        add(full.text(ko));
    }
    if s.status == Status::Done {
        // What came of it, so that the person knows without opening it.
        add(s.changed.text(ko));
        lines.extend(Some(crate::notify::plain_start(&s.last_text, 120)).filter(|a| !a.is_empty()));
    }
    // Whole minutes only, so that the card does not change every second.
    let since = s.waiting_since.filter(|t| (chrono::Utc::now() - *t).num_seconds() >= 60).map(|at| fmt_waited(at, ko));
    let side = match tone {
        Tone::Turn => since.unwrap_or_else(|| tr(lang, "내 차례", "Your turn").into()),
        Tone::Failed => since.unwrap_or_default(),
        Tone::Working => s.still_since.map_or_else(|| s.activity.clone(), |at| fmt_still(at, ko)),
        Tone::Done if s.unseen => tr(lang, "새로 끝났어요", "New result").into(),
        Tone::Done => tr(lang, "다 했어요", "Finished").into(),
        Tone::Sleeping => tr(lang, "쉬는 중", "Resting").into(),
    };
    // The person has seen a marked one once they have opened it.
    let id = if s.host.is_some() || (s.unseen && !s.project_path.is_empty()) { format!("{ID_GO}{}", s.key) } else { format!("{ID_PROJECT}{}\n{}", s.key, s.project_path) };
    Entry { id, part: Part::Card { figure, tone, lines, side } }
}

/// Below a card whose question can be answered here: what it is about, and the two answers.
fn answers(s: &Session, lang: Lang) -> Vec<Entry> {
    let Some(ask) = &s.ask else { return vec![] };
    let entry = |id: &str, part: Part| Entry { id: if id.is_empty() { String::new() } else { format!("{id}{}", ask.id) }, part };
    let look = |text: &str| vec![entry(ID_LOOK, Part::Look { text: text.into() })];
    if ask.questions().is_some() {
        return question(ask, lang).unwrap_or_else(|| look(tr(lang, "전부 읽고 고르기", "Read it all and choose")));
    }
    if ask.plan().is_some() {
        return look(tr(lang, "계획 읽고 정하기", "Read the plan and decide"));
    }
    match ask.short() {
        Some(lines) => {
            let mut out = vec![
                entry("", Part::Quote { lines }),
                entry(ID_DENY, Part::Deny { text: tr(lang, "거절", "Deny").into() }),
                entry(ID_ALLOW, Part::Allow { text: tr(lang, "허락", "Allow").into(), ready: true }),
            ];
            // Only with all that it covers.
            let more = ask.always().and_then(|a| a.short(lang == Lang::Ko));
            out.extend(more.map(|more| entry(ID_ALWAYS, Part::Pick { text: tr(lang, "계속 허락", "Always allow").into(), more, many: false, on: false })));
            out
        }
        None => look(tr(lang, "전부 읽고 정하기", "Read it all and decide")),
    }
}

/// The question that the person is at, or all answers before they go out. `None` if there is too much to read.
fn question(ask: &crate::ask::Ask, lang: Lang) -> Option<Vec<Entry>> {
    let all = ask.short_questions()?;
    let (at, of, ask_id) = (ask.draft.at, all.len(), &ask.id);
    let entry = |id: String, part: Part| Entry { id, part };
    let back = |text: &str| entry(format!("{ID_STAYS}{ID_BACK}{at}:{ask_id}"), Part::Deny { text: text.into() });
    let steps = |text: &str| entry(String::new(), Part::Steps { at, of, text: text.into() });
    let send = tr(lang, "보내기", "Send");
    let Some((q, lines)) = all.get(at) else {
        return Some(vec![
            steps(tr(lang, "이렇게 답할게요", "Your answers")),
            entry(String::new(), Part::Quote { lines: ask.short_answers(&all)? }),
            back(tr(lang, "고치기", "Change")),
            entry(format!("{ID_NEXT}{at}:{ask_id}"), Part::Allow { text: send.into(), ready: true }),
        ]);
    };
    let given = ask.draft.given(at);
    // A click on the only answer of the only question is all it takes.
    let more = |last: bool| if of > 1 || !last { ID_STAYS } else { "" };
    let mut out = Vec::new();
    if of > 1 {
        out.push(steps(&q.header));
    }
    out.push(entry(String::new(), Part::Quote { lines: lines.clone() }));
    for (i, (text, about)) in q.options.iter().enumerate() {
        let part = Part::Pick { text: text.clone(), more: about.clone(), many: q.many, on: given.picked.contains(&i) };
        out.push(entry(format!("{}{ID_PICK}{at}:{i}:{ask_id}", more(!q.many)), part));
    }
    let own = given.own.trim();
    let write = entry(format!("{ID_WRITE}{ask_id}"), Part::Look { text: if own.is_empty() { tr(lang, "직접 쓰기", "Write my own").into() } else { crate::notify::shorten(own, 14) } });
    let next = entry(format!("{}{ID_NEXT}{at}:{ask_id}", more(true)), Part::Allow { text: if of > 1 { tr(lang, "다음", "Next") } else { send }.into(), ready: q.is_answered(&given) });
    let before = (at > 0).then(|| back(tr(lang, "이전", "Back")));
    if q.many {
        out.push(write);
        out.extend(before);
        out.push(next);
    } else {
        out.extend(before);
        out.push(write);
    }
    Some(out)
}

/// What the card shows now.
pub fn current() -> Model {
    use crate::settings::Settings;
    let settings = Settings::load();
    let ko = settings.language == Lang::Ko;
    #[allow(unused_mut)]
    let mut snap = crate::monitor::Monitor::new().scan(settings.show_resting, settings.watch_codex, false, ko);
    #[allow(unused_mut)]
    let mut update: Option<Update> = None;
    #[allow(unused_mut)]
    let mut store = crate::settings::Store::load();
    store.seen.apply(&mut snap.sessions, &settings, |_| false, chrono::Utc::now().timestamp_millis());
    #[cfg(debug_assertions)]
    if let Some(demo) = std::env::var_os("DOTCREW_DEMO") {
        snap.sessions = crate::monitor::demo_sessions(ko);
        if demo == "still" {
            crate::monitor::demo_still(&mut snap.sessions);
        }
        if let Some(at) = demo.to_str().and_then(|d| d.strip_prefix("ask")) {
            crate::ask::demo_all(&mut snap.sessions, at.parse().ok(), ko);
        }
        // The three moments of the moving picture on the web page: at work, a question, allowed.
        if let Some(moment) = demo.to_str().and_then(|d| d.strip_prefix("story")) {
            snap.sessions = crate::monitor::demo_story(moment, ko);
        }
        update = (demo == "update").then(Update::demo);
        if demo == "hush" {
            store.hush = Hush::start(chrono::Utc::now().timestamp());
        }
    }
    let figure = |p: &str| crate::monitor::figure_of(&settings.figures, p);
    model(settings.pixel, settings.lights, &snap, Accounts::default(), settings.language, update.as_ref(), store.hush, figure)
}

/// Colors on a light or dark menu bar.
pub fn inks(dark: bool) -> Inks {
    let rgb = |c: u32| [(c >> 16) as u8, (c >> 8) as u8, c as u8];
    let [body, waiting, working, sleeping] =
        if dark { [0xFFFFFF, 0xFF5A3C, 0xFFD35C, 0x6E93FF] } else { [0x1B1A17, 0xD8321A, 0xC98A00, 0x3457D5] }.map(rgb);
    Inks { body, waiting, working, sleeping }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::demo_sessions;

    fn show(snap: &Snapshot, accounts: Accounts, lang: Lang) -> Model {
        model(Pixel::Cat, Lights::Inside, snap, accounts, lang, None, Hush::default(), |_| 7)
    }

    /// Each part as text: the lines of a card and what stands on its right.
    fn texts(m: &Model) -> Vec<String> {
        let of = |e: &Entry| match &e.part {
            Part::Card { lines, side, .. } => format!("{} [{side}]", lines.join(" / ")),
            Part::Line { text } | Part::Note { text } | Part::Open { text } | Part::Quit { text } => text.clone(),
            Part::Quote { lines } => lines.join("|"),
            Part::Steps { at, of, text } => format!("{at}/{of} {text}"),
            Part::Deny { text } | Part::Allow { text, .. } | Part::Look { text } | Part::Pick { text, .. } => text.clone(),
            Part::Limits(g) => g.iter().map(|g| format!("{} {} {}", g.agent, g.window, g.percent)).collect::<Vec<_>>().join(", "),
        };
        m.entries.iter().map(of).collect()
    }

    #[test]
    fn waiting_sessions_come_first() {
        let snap = Snapshot { sessions: demo_sessions(true), ..Default::default() };
        let m = show(&snap, Accounts::default(), Lang::Ko);
        assert_eq!((m.face, m.title.as_str()), (Face { pixel: Pixel::Cat, lights: Lights::Inside, counts: Counts { waiting: 2, working: 2, sleeping: 2 } }, "2"));
        let t = texts(&m);
        assert_eq!(t[0], "이 명령, 돌려도 될까요? / payment-server, 결제 테이블 마이그레이션 [2분째]");
        assert_eq!(t[1], "에러로 멈췄어요 / docs, 설치 문서 정리 []");
        assert_eq!(t[4..], ["출시 소식 글 초안 / blog, 파일 3개 +123 −12 / 글 초안을 draft.md에 다 썼어요. [새로 끝났어요]", "runcat-snowfall [쉬는 중]", "1시간 조용히", "DotCrew 열기", "종료"]);
        let mut closed = snap.clone();
        closed.sessions.iter_mut().for_each(|s| s.open = false);
        assert_eq!(show(&closed, Accounts::default(), Lang::Ko).face.counts.sleeping, 0, "a closed session has no light");
        // No seconds anywhere: two builds in a row are equal, so the card is not rebuilt.
        assert_eq!(m, show(&snap, Accounts::default(), Lang::Ko));
        let ids: std::collections::HashSet<_> = m.entries.iter().map(|e| &e.id).collect();
        assert_eq!(ids.len(), m.entries.len(), "two sessions of one project are apart");
    }

    #[test]
    fn an_hour_of_quiet_starts_and_ends_on_the_card() {
        let of = |hush| {
            let m = model(Pixel::Cat, Lights::Inside, &Snapshot::default(), Accounts::default(), Lang::Ko, None, hush, |_| 7);
            let e = m.entries[1].clone();
            (texts(&m)[1].clone(), action(&e.id), stays(&e.id))
        };
        assert_eq!(of(Hush::default()), ("1시간 조용히".into(), Some(Action::Hush(true)), true));
        let (text, does, stays) = of(Hush::start(1_800_000_000));
        assert!(text.ends_with("까지 조용해요 · 풀기") && stays, "{text}");
        assert_eq!(does, Some(Action::Hush(false)));
    }

    #[test]
    fn silence_and_a_full_conversation_stand_on_the_card() {
        let mut sessions = demo_sessions(true);
        crate::monitor::demo_still(&mut sessions);
        let t = texts(&show(&Snapshot { sessions, ..Default::default() }, Accounts::default(), Lang::Ko));
        assert!(t[2].contains("mobile-app, 대화 88% 참 [코드 고치는 중]"), "{}", t[2]);
        assert!(t[3].contains("payment-server, 명령 돌리는 중 [12분째 조용해요]"), "{}", t[3]);
    }

    #[test]
    fn a_request_can_be_answered_on_the_card() {
        let mut sessions = demo_sessions(true);
        let ask = |command: &str| Some(crate::ask::demo("s", "Bash", serde_json::json!({"command": command})));
        sessions[0].ask = ask("npm run lint");
        let m = show(&Snapshot { sessions: sessions.clone(), ..Default::default() }, Accounts::default(), Lang::Ko);
        assert_eq!(texts(&m)[1..4], ["npm run lint", "거절", "허락"]);
        assert_eq!([2, 3].map(|i| action(&m.entries[i].id)), [Said::Deny, Said::Allow].map(|said| Some(Action::Answer("demo-s".into(), said))));
        assert!(lets_go_on(&m.entries[3].id) && !lets_go_on(&m.entries[2].id) && !lets_go_on(&m.entries[0].id));

        let options = serde_json::json!([{"label": "Tea", "description": "Green"}, {"label": "Coffee"}]);
        sessions[0].ask = Some(crate::ask::demo("s", "AskUserQuestion", serde_json::json!({"questions": [{"question": "Which?", "options": options}]})));
        let m = show(&Snapshot { sessions: sessions.clone(), ..Default::default() }, Accounts::default(), Lang::Ko);
        assert_eq!(texts(&m)[1..5], ["Which?", "Tea", "Coffee", "직접 쓰기"]);
        assert_eq!(action(&m.entries[3].id), Some(Action::Answer("demo-s".into(), Said::Pick(0, 1))));
        assert!(lets_go_on(&m.entries[3].id) && !stays(&m.entries[3].id));
        assert_eq!(action(&m.entries[4].id), Some(Action::Write("demo-s".into())));
        let mut again = ask("npm run lint").unwrap();
        again.later = vec![serde_json::json!({"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "npm run *"}], "behavior": "allow", "destination": "localSettings"})];
        sessions[0].ask = Some(again);
        let m = show(&Snapshot { sessions: sessions.clone(), ..Default::default() }, Accounts::default(), Lang::Ko);
        assert_eq!(texts(&m)[2..5], ["거절", "허락", "계속 허락"]);
        assert!(matches!(&m.entries[4].part, Part::Pick { more, .. } if more == "npm run * · 이 프로젝트에서"));
        assert_eq!(action(&m.entries[4].id), Some(Action::Answer("demo-s".into(), Said::Always)));
        assert!(lets_go_on(&m.entries[4].id) && !stays(&m.entries[4].id));
        sessions[0].ask = ask("rm -rf build");
        let m = show(&Snapshot { sessions, ..Default::default() }, Accounts::default(), Lang::Ko);
        assert_eq!((texts(&m)[1].as_str(), action(&m.entries[1].id)), ("전부 읽고 정하기", Some(Action::ShowAsk)));
    }

    #[test]
    fn several_questions_stand_there_one_by_one() {
        let of = |at: usize| {
            let mut sessions = demo_sessions(true);
            crate::ask::demo_all(&mut sessions, Some(at), true);
            sessions.truncate(1);
            let m = show(&Snapshot { sessions, ..Default::default() }, Accounts::default(), Lang::Ko);
            let actions: Vec<_> = m.entries.iter().map(|e| (action(&e.id), stays(&e.id))).collect();
            (texts(&m)[1..].to_vec(), actions[1..].to_vec(), m)
        };
        let said = |said: Said, stays: bool| (Some(Action::Answer("demo-demo-payment-server-3".into(), said)), stays);
        let (texts, actions, _) = of(0);
        assert_eq!(texts[..6], ["0/3 저장소", "주문 기록은 어디에 저장할까요?", "PostgreSQL (추천)", "SQLite", "나중에 정하기", "직접 쓰기"]);
        assert_eq!(actions[3], said(Said::Pick(0, 1), true), "the next question follows");
        let (texts, actions, m) = of(1);
        assert_eq!(texts[5..8], ["직접 쓰기", "이전", "다음"]);
        assert_eq!(actions[6..8], [said(Said::Back(1), true), said(Said::Next(1), true)]);
        let on: Vec<bool> = m.entries.iter().filter_map(|e| if let Part::Pick { on, many: true, .. } = e.part { Some(on) } else { None }).collect();
        assert_eq!(on, [true, false, true]);
        assert!(m.entries.iter().any(|e| matches!(e.part, Part::Allow { ready: true, .. })));
        let (texts, _, _) = of(2);
        assert_eq!(texts[4..6], ["이전", "결제 쪽만 써 주세요"], "the own words");
        let (texts, actions, m) = of(3);
        assert_eq!(texts[..4], ["3/3 이렇게 답할게요", "저장소: PostgreSQL (추천)|결제: 카드, 간편 결제|테스트: 결제 쪽만 써 주세요", "고치기", "보내기"]);
        assert_eq!(actions[2..4], [said(Said::Back(3), true), said(Said::Next(3), false)]);
        assert!(lets_go_on(&m.entries[4].id) && !lets_go_on(&m.entries[3].id));
    }

    #[test]
    fn many_sessions_are_cut_short() {
        let mut sessions = demo_sessions(false);
        sessions.extend(demo_sessions(false));
        let t = texts(&show(&Snapshot { sessions, ..Default::default() }, Accounts::default(), Lang::En));
        assert_eq!((t.len(), t[MAX_CARDS].as_str()), (MAX_CARDS + 4, "Show 4 more"));
    }

    #[test]
    fn working_and_quiet_show_no_number() {
        let mut sessions = demo_sessions(false);
        sessions.retain(|s| s.status == Status::Working);
        let m = show(&Snapshot { sessions, ..Default::default() }, Accounts::default(), Lang::En);
        assert_eq!((m.face.counts, m.title.as_str()), (Counts { working: 2, ..Default::default() }, ""));
        let m = show(&Snapshot::default(), Accounts { claude: Login::Out, codex: Login::Missing }, Lang::En);
        assert_eq!(m.face.counts, Counts::default());
        assert_eq!(texts(&m), ["The crew is off duty", "Claude: log in", "Quiet for 1 hour", "Open DotCrew", "Quit"]);
    }

    #[test]
    fn only_running_windows_have_a_gauge() {
        let now = chrono::Utc::now().timestamp();
        let window = |minutes, used, resets_at| crate::limits::Window { minutes, used, resets_at };
        let windows = vec![window(300, 75.6, now + 900), window(10_080, 11.0, now - 1)];
        let snap = Snapshot { claude_limits: Some(crate::limits::Limits { windows, at: now }), ..Default::default() };
        assert_eq!(texts(&show(&snap, Accounts::default(), Lang::Ko))[1], "Claude 5시간 76");
    }

    #[test]
    fn a_new_version_has_a_line() {
        let m = model(Pixel::Cat, Lights::Inside, &Snapshot::default(), Accounts::default(), Lang::Ko, Some(&Update::demo()), Hush::default(), |_| 7);
        assert_eq!(texts(&m), ["모두 쉬는 중이에요", "새 버전 9.0.0 받기", "1시간 조용히", "DotCrew 열기", "종료"]);
        assert_eq!(action(&m.entries[1].id), Some(Action::GetUpdate));
    }

    #[test]
    fn clicks_become_actions() {
        let snap = Snapshot { sessions: demo_sessions(true), ..Default::default() };
        assert_eq!(action(&show(&snap, Accounts::default(), Lang::Ko).entries[0].id), Some(Action::ShowWindow), "nothing to open");
        assert_eq!(action("project:/log.jsonl\n/a/b"), Some(Action::OpenProject("/a/b".into())));
        assert_eq!((action("show"), action("more")), (Some(Action::ShowWindow), Some(Action::ShowWindow)));
        assert_eq!((action("usage"), action("usage:codex")), (Some(Action::ShowUsage), Some(Action::ShowUsage)));
        let mut sessions = demo_sessions(true);
        sessions[0].host = Some(crate::jump::Host::new(5, "Terminal"));
        let first = show(&Snapshot { sessions, ..Default::default() }, Accounts::default(), Lang::Ko).entries.remove(0);
        assert_eq!(action(&first.id), Some(Action::GoTo("demo-payment-server-3".into())));
        assert_eq!((action("quit"), action("other")), (Some(Action::Quit), None));
    }
}
