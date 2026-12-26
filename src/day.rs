//! The day, or the last seven, in a few numbers, and as a picture to keep or to show to somebody: what got done, which project
//! had the most work, and how long the agents waited for the person.

use crate::board::Board;
use crate::card::{BG, DIM, FAINT, GOLD, TEXT, TRACK};
use crate::monitor::{Snapshot, DAYS};
use crate::notify::Note;
use crate::pixels::Image;
use crate::room::{self, Decor, Guest, Place};
use crate::settings::{tr, Lang};
use crate::transcript;
use chrono::{DateTime, Datelike, Local, NaiveDate, Utc};
use egui::{pos2, vec2, Align2, Color32, FontFamily, FontId, Painter, Rect};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicU8, Ordering};

/// The work of one project, today or in these days.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Worked {
    pub name: String,
    /// Turns that ended by themselves.
    pub done: u32,
    pub secs: f64,
}

/// What only the app itself can see: how long somebody waited for the person. Kept over a new start.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Waited {
    pub day: i64,
    pub secs: f64,
    pub asked: u32,
    /// The days before that, as far as the week needs them: seconds and questions.
    before: BTreeMap<i64, (f64, u32)>,
    /// The first day that was kept. Versions up to 0.1.13 forgot each day at midnight.
    since: i64,
    #[serde(skip)]
    seen: HashSet<String>,
    #[serde(skip)]
    last: Option<DateTime<Local>>,
}

/// Looks further apart than this were not looks at the same moment: the computer slept.
const GAP: f64 = 10.0;

impl Waited {
    /// Call with every new look at the sessions. Returns whether something was added.
    pub fn look(&mut self, snap: &Snapshot) -> bool {
        let Some(now) = snap.scanned_at.filter(|t| self.last != Some(*t)) else { return false };
        let today = transcript::day(now.with_timezone(&Utc));
        if self.since == 0 {
            self.since = if self.day == 0 { today } else { self.day };
        }
        if self.day != today {
            if self.secs > 0.0 || self.asked > 0 {
                self.before.insert(self.day, (self.secs, self.asked));
            }
            self.before.retain(|d, _| (0..DAYS).contains(&(today - d)));
            (self.day, self.secs, self.asked) = (today, 0.0, 0);
        }
        let since = self.last.replace(now).map_or(0.0, |t| (now - t).num_milliseconds() as f64 / 1000.0);
        let mut waits = false;
        let mut asks = HashSet::new();
        for s in snap.sessions.iter().filter(|s| s.status == crate::turn::Status::YourTurn) {
            waits = true;
            asks.insert(s.moment.clone());
        }
        self.asked += asks.difference(&self.seen).count() as u32;
        self.seen = asks;
        // Two that wait at the same time are one person's wait.
        if waits && (0.0..=GAP).contains(&since) {
            self.secs += since;
        }
        waits
    }

    /// Seconds and questions of one day.
    fn on(&self, day: i64) -> (f64, u32) {
        if day == self.day { (self.secs, self.asked) } else { self.before.get(&day).copied().unwrap_or_default() }
    }
}

/// Everything about the day, or about the week that ends with it.
#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub date: NaiveDate,
    pub week: Option<Week>,
    /// The most work first.
    pub projects: Vec<Worked>,
    pub waited: f64,
    pub asked: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Week {
    /// Finished work, the oldest day first.
    pub done: [u32; DAYS as usize],
    /// How long they waited is known only from this day on.
    pub known_from: Option<NaiveDate>,
}

/// "3시간 12분"
pub fn long(secs: f64, lang: Lang) -> String {
    let m = (secs / 60.0).round() as u64;
    match (m / 60, m % 60, lang) {
        (0, m, Lang::Ko) => format!("{m}분"),
        (h, 0, Lang::Ko) => format!("{h}시간"),
        (h, m, Lang::Ko) => format!("{h}시간 {m}분"),
        (0, m, Lang::En) => format!("{m} min"),
        (h, 0, Lang::En) => format!("{h} h"),
        (h, m, Lang::En) => format!("{h} h {m} min"),
    }
}

impl Day {
    pub fn new(snap: &Snapshot, waited: &Waited) -> Day {
        let now = Local::now();
        let (secs, asked) = waited.on(transcript::day(now.with_timezone(&Utc)));
        Day { date: now.date_naive(), week: None, projects: snap.stats.day.clone(), waited: secs, asked }
    }

    /// The last seven days, today included.
    pub fn week(snap: &Snapshot, waited: &Waited) -> Day {
        let now = Local::now();
        let (date, today) = (now.date_naive(), transcript::day(now.with_timezone(&Utc)));
        let first = today - DAYS + 1;
        let mut done = [0; DAYS as usize];
        for (day, n) in snap.stats.done.iter().filter(|(d, _)| (first..=today).contains(d)) {
            done[(day - first) as usize] = *n;
        }
        let known_from = (waited.since > first).then(|| date - chrono::Duration::days((today - waited.since).max(0)));
        let (waited, asked) = (first..=today).map(|d| waited.on(d)).fold((0.0, 0), |sum, d| (sum.0 + d.0, sum.1 + d.1));
        Day { date, week: Some(Week { done, known_from }), projects: snap.stats.week_work.clone(), waited, asked }
    }

    pub fn done(&self) -> u32 {
        self.projects.iter().map(|p| p.done).sum()
    }

    fn worked(&self) -> f64 {
        self.projects.iter().map(|p| p.secs).sum()
    }

    pub fn date_text(&self, lang: Lang) -> String {
        if self.week.is_some() {
            let first = self.date - chrono::Duration::days(DAYS - 1);
            return match lang {
                Lang::Ko => format!("{}월 {}일 ~ {}월 {}일", first.month(), first.day(), self.date.month(), self.date.day()),
                Lang::En => format!("{} – {}", first.format("%B %-d"), self.date.format("%B %-d")),
            };
        }
        match lang {
            Lang::Ko => format!("{}월 {}일 {}요일", self.date.month(), self.date.day(), weekday(self.date, lang)),
            Lang::En => self.date.format("%A, %B %-d").to_string(),
        }
    }

    pub fn headline(&self, lang: Lang) -> String {
        match (self.done(), self.week.is_some(), lang) {
            (0, false, Lang::Ko) => "아직 끝난 일이 없어요".into(),
            (0, true, Lang::Ko) => "7일 동안 끝난 일이 없어요".into(),
            (n, false, Lang::Ko) => format!("오늘 일 {n}개를 끝냈어요"),
            (n, true, Lang::Ko) => format!("7일 동안 일 {n}개를 끝냈어요"),
            (0, false, Lang::En) => "Nothing finished yet".into(),
            (0, true, Lang::En) => "Nothing finished in 7 days".into(),
            (1, false, Lang::En) => "One piece of work got done today".into(),
            (1, true, Lang::En) => "One piece of work got done in 7 days".into(),
            (n, false, Lang::En) => format!("{n} pieces of work got done today"),
            (n, true, Lang::En) => format!("{n} pieces of work got done in 7 days"),
        }
    }

    /// Names and values, for the page and the picture.
    fn facts(&self, lang: Lang, names: bool) -> Vec<(String, String)> {
        let mut out = vec![(tr(lang, "에이전트가 일한 시간", "Time the agents worked").into(), long(self.worked(), lang))];
        if let Some(p) = self.projects.first().filter(|_| names) {
            out.push((tr(lang, "가장 바빴던 프로젝트", "Busiest project").into(), p.name.clone()));
        }
        let known_from = self.week.and_then(|w| w.known_from);
        let more = match (known_from, self.asked, lang) {
            (Some(from), _, Lang::Ko) => format!(" ({}/{}부터)", from.month(), from.day()),
            (Some(from), _, Lang::En) => format!(" (since {})", from.format("%b %-d")),
            (None, 0, _) => String::new(),
            (None, n, Lang::Ko) => format!(" (질문 {n}번)"),
            (None, 1, Lang::En) => " (1 question)".into(),
            (None, n, Lang::En) => format!(" ({n} questions)"),
        };
        out.push((tr(lang, "나를 기다린 시간", "Time they waited for you").into(), format!("{}{more}", long(self.waited, lang))));
        out
    }

    /// One evening's notice. `None` if nothing got done.
    pub fn note(&self, lang: Lang) -> Option<Note> {
        if self.done() == 0 {
            return None;
        }
        let busy = self.projects.first().map(|p| p.name.as_str()).unwrap_or_default();
        let waited = long(self.waited, lang);
        let (title, opens, body) = match (self.week, lang) {
            (None, Lang::Ko) => ("오늘 하루", HERE, format!("{busy}에서 가장 바빴고, 나를 {waited} 기다렸어요. 누르면 난롯가에서 하루를 볼 수 있어요")),
            (None, Lang::En) => ("Your day", HERE, format!("Busiest in {busy}, and they waited for you for {waited}. Click to see the day by the fire")),
            // The first week would tell too little about the waiting.
            (Some(Week { known_from: Some(_), .. }), Lang::Ko) => ("한 주 돌아보기", WEEK, format!("{busy}에서 가장 바빴어요. 누르면 난롯가에서 한 주를 볼 수 있어요")),
            (Some(Week { known_from: Some(_), .. }), Lang::En) => ("Your week", WEEK, format!("Busiest in {busy}. Click to see the week by the fire")),
            (Some(_), Lang::Ko) => ("한 주 돌아보기", WEEK, format!("{busy}에서 가장 바빴고, 나를 {waited} 기다렸어요. 누르면 난롯가에서 한 주를 볼 수 있어요")),
            (Some(_), Lang::En) => ("Your week", WEEK, format!("Busiest in {busy}, and they waited for you for {waited}. Click to see the week by the fire")),
        };
        Some(Note { id: "day".into(), title: title.into(), subtitle: self.headline(lang), body, opens: opens.into() })
    }

    /// Height of the picture in points.
    pub fn high(&self) -> f64 {
        if self.week.is_some() { HIGH + WEEK_HIGH } else { HIGH }
    }

    /// The room in the evening with everyone who worked today, and the numbers below it. `None` for a
    /// name leaves it out, for a picture that others will see.
    pub fn picture(&self, lang: Lang, names: bool, decor: Decor, figure: impl Fn(&str) -> u32) -> Image {
        let guests: Vec<Guest> = self.projects.iter().map(|p| Guest { figure: figure(&p.name), place: if p.done > 0 { Place::Done } else { Place::Rests } }).collect();
        // The first is the busiest and sits in the middle, by the fire's side of the window.
        let room = room::draw(&guests, CELLS, decor, 1);
        let picture = Board::new().paint(WIDE, self.high(), 2.0, |p| self.paint(p, &room, lang, names));
        // Nothing of it is see-through, so the colors are as they should be.
        Image { rgba: picture.rgba.into_iter().flatten().collect(), w: picture.w, h: picture.h }
    }

    fn paint(&self, p: &Painter, room: &Image, lang: Lang, names: bool) {
        let ink = |c: u32| Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
        let bold = |size| FontId::new(size, FontFamily::Name("bold".into()));
        p.rect_filled(Rect::from_min_size(pos2(0.0, 0.0), vec2(WIDE as f32, self.high() as f32)), 0.0, ink(BG));
        for y in 0..room.h {
            let row = &room.rgba[y * room.w * 4..(y + 1) * room.w * 4];
            let mut x = 0;
            while x < room.w {
                let color = &row[x * 4..x * 4 + 3];
                let end = (x..room.w).find(|i| &row[i * 4..i * 4 + 3] != color).unwrap_or(room.w);
                let at = Rect::from_min_max(pos2(x as f32 * CELL, y as f32 * CELL), pos2(end as f32 * CELL, (y + 1) as f32 * CELL));
                p.rect_filled(at, 0.0, Color32::from_rgb(color[0], color[1], color[2]));
                x = end;
            }
        }
        let (left, right) = (SIDE, WIDE as f32 - SIDE);
        let mut y = room.h as f32 * CELL + 28.0;
        p.text(pos2(left, y), Align2::LEFT_CENTER, self.date_text(lang), FontId::proportional(14.0), ink(FAINT));
        p.text(pos2(right, y), Align2::RIGHT_CENTER, "DotCrew", bold(14.0), ink(FAINT));
        y += 33.0;
        p.text(pos2(left, y), Align2::LEFT_CENTER, self.headline(lang), bold(28.0), ink(TEXT));
        y += 44.0;
        for (name, value) in self.facts(lang, names) {
            p.text(pos2(left, y), Align2::LEFT_CENTER, name, FontId::proportional(15.0), ink(DIM));
            one_line(p, &value, left + 190.0, y, WIDE as f32 / 2.0 - 190.0 - SIDE, bold(15.0), ink(TEXT));
            y += 27.0;
        }
        // The projects, with pixels for their share.
        let most = self.projects.first().map_or(1.0, |p| p.secs).max(1.0);
        let from = WIDE as f32 / 2.0 + 24.0;
        let mut y = room.h as f32 * CELL + 105.0;
        for (i, w) in self.projects.iter().take(3).enumerate() {
            let name = if names { w.name.clone() } else { format!("{} {}", tr(lang, "프로젝트", "Project"), i + 1) };
            one_line(p, &name, from, y, 128.0, FontId::proportional(14.0), ink(DIM));
            let lit = ((w.secs / most * 14.0).ceil() as usize).clamp(1, 14);
            for k in 0..14 {
                let cell = Rect::from_min_size(pos2(from + 140.0 + k as f32 * 11.0, y - 4.0), vec2(8.0, 8.0));
                p.rect_filled(cell, 1.0, ink(if k < lit { GOLD } else { TRACK }));
            }
            p.text(pos2(right, y), Align2::RIGHT_CENTER, w.done.to_string(), bold(14.0), ink(TEXT));
            y += 27.0;
        }
        // The days, with a stack of pixels for what got done.
        let Some(week) = self.week else { return };
        let most = week.done.iter().copied().max().unwrap_or(0).max(1);
        let step = (right - left) / DAYS as f32;
        for (i, done) in week.done.into_iter().enumerate() {
            let middle = left + step * (i as f32 + 0.5);
            let lit = (done * STACK).div_ceil(most);
            for row in 0..STACK {
                for k in 0..6 {
                    let at = pos2(middle - 32.0 + k as f32 * 11.0, HIGH as f32 + 8.0 + (STACK - 1 - row) as f32 * 11.0);
                    p.rect_filled(Rect::from_min_size(at, vec2(8.0, 8.0)), 1.0, ink(if row < lit { GOLD } else { TRACK }));
                }
            }
            let y = HIGH as f32 + 8.0 + STACK as f32 * 11.0 + 14.0;
            let date = self.date - chrono::Duration::days(DAYS - 1 - i as i64);
            p.text(pos2(middle - 4.0, y), Align2::RIGHT_CENTER, weekday(date, lang), FontId::proportional(14.0), ink(DIM));
            p.text(pos2(middle + 4.0, y), Align2::LEFT_CENTER, done.to_string(), bold(14.0), ink(TEXT));
        }
    }
}

pub fn weekday(date: NaiveDate, lang: Lang) -> &'static str {
    let names = match lang {
        Lang::Ko => ["월", "화", "수", "목", "금", "토", "일"],
        Lang::En => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    };
    names[date.weekday().num_days_from_monday() as usize]
}

/// Cut with "…" where it does not fit.
fn one_line(p: &Painter, s: &str, x: f32, y: f32, wide: f32, font: FontId, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(s.into(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(wide);
    let galley = p.layout_job(job);
    p.galley(pos2(x, y - galley.size().y / 2.0), galley, color);
}

/// Size of the picture in points; it has twice as many pixels.
const CELLS: usize = 160;
const CELL: f32 = 5.0;
pub const WIDE: f64 = 800.0;
pub const HIGH: f64 = 382.0;
const SIDE: f32 = 32.0;
/// What the picture of a week has below that of a day: a stack of pixels for each day.
const WEEK_HIGH: f64 = 106.0;
const STACK: u32 = 5;

/// What a click on the notification opens: the page with the day, or with the week.
const HERE: &str = "dotcrew:day";
const WEEK: &str = "dotcrew:week";
static WANTED: AtomicU8 = AtomicU8::new(0);

/// `false` if this is not ours to open.
pub fn open(what: &str) -> bool {
    let wanted = match what {
        HERE => 1,
        WEEK => 2,
        _ => return false,
    };
    WANTED.store(wanted, Ordering::Relaxed);
    crate::menubar::show_app();
    true
}

/// Once for each click: whether it is the week.
pub fn take_wanted() -> Option<bool> {
    match WANTED.swap(0, Ordering::Relaxed) {
        0 => None,
        n => Some(n == 2),
    }
}

/// Puts the picture into the person's own folder for pictures. A second one of the same day replaces the first.
pub fn save(image: &Image, day: &Day) -> Result<std::path::PathBuf, String> {
    let dir = dirs::picture_dir().or_else(dirs::home_dir).ok_or("no folder for pictures")?.join("DotCrew");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let first = if day.week.is_some() { format!("{} ~ ", day.date - chrono::Duration::days(DAYS - 1)) } else { String::new() };
    let file = dir.join(format!("DotCrew {first}{}.png", day.date));
    std::fs::write(&file, crate::pixels::png(image).ok_or("png")?).map_err(|e| e.to_string())?;
    Ok(file)
}

#[cfg(any(test, debug_assertions))]
pub fn demo() -> (Vec<Worked>, Waited) {
    let work = |name: &str, done, minutes: f64| Worked { name: name.into(), done, secs: minutes * 60.0 };
    let projects = vec![work("payment-server", 9, 192.0), work("mobile-app", 5, 121.0), work("blog", 3, 34.0), work("docs", 1, 12.0), work("runcat-snowfall", 0, 4.0)];
    (projects, Waited { day: transcript::day(Utc::now()), secs: 24.0 * 60.0, asked: 7, ..Default::default() })
}

/// The made-up week that ends with the made-up day.
#[cfg(any(test, debug_assertions))]
pub fn demo_week(stats: &mut crate::monitor::Stats, waited: &mut Waited) {
    let today = transcript::day(Utc::now());
    let work = |name: &str, done, hours: f64| Worked { name: name.into(), done, secs: hours * 3600.0 };
    stats.week_work = vec![work("payment-server", 31, 11.2), work("mobile-app", 24, 8.4), work("blog", 9, 2.6), work("docs", 6, 1.4), work("runcat-snowfall", 2, 0.4)];
    stats.done = [11, 6, 14, 9, 3, 11, 18].into_iter().enumerate().map(|(i, n)| (today - DAYS + 1 + i as i64, n)).collect();
    waited.since = today - DAYS;
    waited.before = (1..DAYS).map(|d| (today - d, (1500.0 + 300.0 * d as f64, 6))).collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::demo_sessions;

    fn day() -> Day {
        let (projects, waited) = demo();
        Day { date: NaiveDate::from_ymd_opt(2026, 12, 24).unwrap(), week: None, projects, waited: waited.secs, asked: waited.asked }
    }

    #[test]
    fn the_day_has_its_words() {
        let d = day();
        assert_eq!((d.date_text(Lang::Ko).as_str(), d.date_text(Lang::En).as_str()), ("12월 24일 목요일", "Thursday, December 24"));
        assert_eq!((d.headline(Lang::Ko).as_str(), long(192.0 * 60.0, Lang::Ko).as_str(), long(3600.0, Lang::En).as_str()), ("오늘 일 18개를 끝냈어요", "3시간 12분", "1 h"));
        let note = d.note(Lang::Ko).unwrap();
        assert!(note.body.starts_with("payment-server에서 가장 바빴고, 나를 24분 기다렸어요"));
        let quiet = Day { projects: vec![], ..d.clone() };
        assert!(quiet.note(Lang::Ko).is_none(), "a day off is no news");
        assert!(!d.facts(Lang::En, false).iter().any(|f| f.1.contains("payment")), "names can stay out");
    }

    #[test]
    fn the_week_adds_up() {
        let mut snap = Snapshot::default();
        let mut waited = demo().1;
        demo_week(&mut snap.stats, &mut waited);
        snap.stats.done.push((transcript::day(Utc::now()) - DAYS, 99));
        let w = Day::week(&snap, &waited);
        let days = w.week.unwrap();
        assert_eq!((w.done(), days.done.iter().sum::<u32>(), days.known_from), (72, 72, None), "eight days ago is over");
        assert_eq!((w.waited, w.asked), (24.0 * 60.0 + 6.0 * 1500.0 + 21.0 * 300.0, 43));
        assert_eq!(w.note(Lang::Ko).unwrap().opens, WEEK);
        let w = Day { date: NaiveDate::from_ymd_opt(2026, 12, 27).unwrap(), ..w };
        assert_eq!((w.date_text(Lang::Ko).as_str(), w.headline(Lang::Ko).as_str()), ("12월 21일 ~ 12월 27일", "7일 동안 일 72개를 끝냈어요"));
        assert_eq!(w.picture(Lang::En, true, Decor::default(), |_| 7).h, 976);
        // An older version kept only today.
        let new = Day::week(&snap, &Waited { since: transcript::day(Utc::now()), before: BTreeMap::new(), ..waited });
        assert_eq!((new.week.unwrap().known_from, new.asked), (Some(new.date), 7));
        assert!(!new.note(Lang::Ko).unwrap().body.contains("기다렸"), "too little is known");
        assert!(new.facts(Lang::Ko, true).last().unwrap().1.ends_with("부터)"));
    }

    #[test]
    fn waiting_is_counted_once_and_not_over_night() {
        let look = |secs: i64, waiting: usize| {
            let mut sessions = demo_sessions(true);
            sessions.iter_mut().for_each(|s| s.status = crate::turn::Status::Working);
            for (i, s) in sessions.iter_mut().take(waiting).enumerate() {
                (s.status, s.moment) = (crate::turn::Status::YourTurn, format!("ask {i}"));
            }
            let noon = Local::now().date_naive().and_hms_opt(12, 0, 0).unwrap().and_local_timezone(Local).unwrap();
            Snapshot { sessions, scanned_at: Some(noon + chrono::Duration::seconds(secs)), ..Default::default() }
        };
        let mut w = Waited::default();
        assert!(!w.look(&look(0, 0)) && w.look(&look(2, 1)) && w.look(&look(4, 2)));
        assert!(!w.look(&look(4, 2)), "the same look again");
        assert_eq!((w.secs, w.asked), (4.0, 2));
        w.look(&look(900, 2));
        assert_eq!((w.secs, w.asked), (4.0, 2), "the computer slept in between");
        w.look(&look(902, 0));
        w.look(&look(86_400, 1));
        assert_eq!((w.secs, w.asked), (0.0, 1), "a new day");
        let yesterday = w.day - 1;
        assert_eq!((w.on(yesterday), w.since), ((4.0, 2), yesterday), "kept for the week");
        w.look(&look(8 * 86_400, 0));
        assert!(!w.before.contains_key(&yesterday), "and then forgotten");
        let kept: Waited = serde_json::from_str(&serde_json::to_string(&Waited { secs: 9.0, asked: 3, day: 5, ..w }).unwrap()).unwrap();
        assert_eq!((kept.day, kept.secs, kept.asked), (5, 9.0, 3));
    }

    #[test]
    fn the_picture_is_full_and_sharp() {
        let img = day().picture(Lang::Ko, true, Decor::default(), |_| 7);
        assert_eq!((img.w, img.h), (1600, 764));
        assert!(img.rgba.chunks(4).all(|c| c[3] == 255));
        // One cell of the room is ten pixels wide, all of the same color.
        let at = |x: usize, y: usize| &img.rgba[(y * img.w + x) * 4..][..4];
        assert!((0..160).all(|cx| (1..10).all(|k| at(cx * 10, 100) == at(cx * 10 + k, 100))));
        let other = day().picture(Lang::Ko, false, Decor::default(), |_| 7);
        assert!(other.rgba != img.rgba);
    }
}
