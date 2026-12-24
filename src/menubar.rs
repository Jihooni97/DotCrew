//! The menu bar item: one glance shows whether a session waits for the person.
//!
//! Icon: the chosen pixel character with one light per agent: gold works, blue sleeps, fire red waits
//! for the person. The number of waiting ones stands next to the icon.

use crate::accounts::{Accounts, Login};
use crate::card::{Entry, Gauge, Part, Tone};
use crate::monitor::{fmt_waited, Session, Snapshot};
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
    /// Open the page of the new version.
    GetUpdate,
    Quit,
}

pub const ID_SHOW: &str = "show";
const ID_USAGE: &str = "usage";
const ID_QUIT: &str = "quit";
const ID_UPDATE: &str = "update";
const ID_MORE: &str = "more";
/// Followed by the session, since two of them can be in one project, and by what to open.
const ID_PROJECT: &str = "project:";

pub fn action(id: &str) -> Option<Action> {
    match id {
        ID_SHOW | ID_MORE => Some(Action::ShowWindow),
        _ if id.starts_with(ID_USAGE) => Some(Action::ShowUsage),
        ID_UPDATE => Some(Action::GetUpdate),
        ID_QUIT => Some(Action::Quit),
        _ => {
            let (_, path) = id.strip_prefix(ID_PROJECT)?.split_once('\n')?;
            Some(if path.is_empty() { Action::ShowWindow } else { Action::OpenProject(path.to_string()) })
        }
    }
}

pub fn model(pixel: Pixel, lights: Lights, snap: &Snapshot, accounts: Accounts, lang: Lang, update: Option<&Update>, figure: impl Fn(&str) -> u32) -> Model {
    let of = |f: &dyn Fn(&Session) -> bool| -> Vec<&Session> { snap.sessions.iter().filter(|s| f(s)).collect() };
    let mine = of(&|s| s.status.needs_you());
    let working = of(&|s| s.status == Status::Working);
    let sleeping = of(&|s| s.sleeps());
    let all: Vec<&Session> = [&mine[..], &working, &sleeping].concat();
    let entry = |id: &str, part: Part| Entry { id: id.into(), part };
    let mut entries: Vec<Entry> = all.iter().take(MAX_CARDS).map(|s| card(s, figure(&s.project_name), lang)).collect();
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
    }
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
        _ => Tone::Sleeping,
    };
    let mut lines = vec![s.title.clone(), s.project_name.clone()];
    lines.retain(|l| !l.is_empty());
    if s.status.needs_you() {
        // What it says comes first, then who says it.
        lines.reverse();
        lines = vec![s.activity.clone(), lines.join(", ")];
    }
    // Whole minutes only, so that the card does not change every second.
    let since = s.waiting_since.filter(|t| (chrono::Utc::now() - *t).num_seconds() >= 60).map(|at| fmt_waited(at, lang == Lang::Ko));
    let side = match tone {
        Tone::Turn => since.unwrap_or_else(|| tr(lang, "내 차례", "Your turn").into()),
        Tone::Failed => since.unwrap_or_default(),
        Tone::Working => s.activity.clone(),
        Tone::Sleeping => tr(lang, "쉬는 중", "Resting").into(),
    };
    Entry { id: format!("{ID_PROJECT}{}\n{}", s.key, s.project_path), part: Part::Card { figure, tone, lines, side } }
}

/// What the card shows now.
pub fn current() -> Model {
    use crate::settings::Settings;
    let settings = Settings::load();
    let ko = settings.language == Lang::Ko;
    #[allow(unused_mut)]
    let mut snap = crate::monitor::Monitor::new().scan(settings.show_resting, settings.watch_codex, ko);
    #[allow(unused_mut)]
    let mut update: Option<Update> = None;
    #[cfg(debug_assertions)]
    if let Some(demo) = std::env::var_os("DOTCREW_DEMO") {
        snap.sessions = crate::monitor::demo_sessions(ko);
        update = (demo == "update").then(Update::demo);
    }
    let figure = |p: &str| crate::monitor::figure_of(&settings.figures, p);
    model(settings.pixel, settings.lights, &snap, Accounts::default(), settings.language, update.as_ref(), figure)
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
        model(Pixel::Cat, Lights::Inside, snap, accounts, lang, None, |_| 7)
    }

    /// Each part as text: the lines of a card and what stands on its right.
    fn texts(m: &Model) -> Vec<String> {
        let of = |e: &Entry| match &e.part {
            Part::Card { lines, side, .. } => format!("{} [{side}]", lines.join(" / ")),
            Part::Line { text } | Part::Note { text } | Part::Open { text } | Part::Quit { text } => text.clone(),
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
        assert_eq!(t[4..], ["출시 소식 글 초안 / blog [쉬는 중]", "runcat-snowfall [쉬는 중]", "DotCrew 열기", "종료"]);
        let mut closed = snap.clone();
        closed.sessions.iter_mut().for_each(|s| s.open = false);
        assert_eq!(show(&closed, Accounts::default(), Lang::Ko).face.counts.sleeping, 0, "a closed session has no light");
        // No seconds anywhere: two builds in a row are equal, so the card is not rebuilt.
        assert_eq!(m, show(&snap, Accounts::default(), Lang::Ko));
        let ids: std::collections::HashSet<_> = m.entries.iter().map(|e| &e.id).collect();
        assert_eq!(ids.len(), m.entries.len(), "two sessions of one project are apart");
    }

    #[test]
    fn many_sessions_are_cut_short() {
        let mut sessions = demo_sessions(false);
        sessions.extend(demo_sessions(false));
        let t = texts(&show(&Snapshot { sessions, ..Default::default() }, Accounts::default(), Lang::En));
        assert_eq!((t.len(), t[MAX_CARDS].as_str()), (MAX_CARDS + 3, "Show 4 more"));
    }

    #[test]
    fn working_and_quiet_show_no_number() {
        let mut sessions = demo_sessions(false);
        sessions.retain(|s| s.status == Status::Working);
        let m = show(&Snapshot { sessions, ..Default::default() }, Accounts::default(), Lang::En);
        assert_eq!((m.face.counts, m.title.as_str()), (Counts { working: 2, ..Default::default() }, ""));
        let m = show(&Snapshot::default(), Accounts { claude: Login::Out, codex: Login::Missing }, Lang::En);
        assert_eq!(m.face.counts, Counts::default());
        assert_eq!(texts(&m), ["The crew is off duty", "Claude: log in", "Open DotCrew", "Quit"]);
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
        let m = model(Pixel::Cat, Lights::Inside, &Snapshot::default(), Accounts::default(), Lang::Ko, Some(&Update::demo()), |_| 7);
        assert_eq!(texts(&m), ["모두 쉬는 중이에요", "새 버전 9.0.0 받기", "DotCrew 열기", "종료"]);
        assert_eq!(action(&m.entries[1].id), Some(Action::GetUpdate));
    }

    #[test]
    fn clicks_become_actions() {
        let snap = Snapshot { sessions: demo_sessions(true), ..Default::default() };
        assert_eq!(action(&show(&snap, Accounts::default(), Lang::Ko).entries[0].id), Some(Action::ShowWindow), "nothing to open");
        assert_eq!(action("project:/log.jsonl\n/a/b"), Some(Action::OpenProject("/a/b".into())));
        assert_eq!((action("show"), action("more")), (Some(Action::ShowWindow), Some(Action::ShowWindow)));
        assert_eq!((action("usage"), action("usage:codex")), (Some(Action::ShowUsage), Some(Action::ShowUsage)));
        assert_eq!((action("quit"), action("other")), (Some(Action::Quit), None));
    }
}
