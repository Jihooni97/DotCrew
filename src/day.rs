//! The day in a few numbers, and as a picture to keep or to show to somebody: what got done, which project
//! had the most work, and how long the agents waited for the person.

use crate::board::Board;
use crate::card::{BG, DIM, FAINT, GOLD, TEXT, TRACK};
use crate::monitor::Snapshot;
use crate::notify::Note;
use crate::pixels::Image;
use crate::room::{self, Decor, Guest, Place};
use crate::settings::{tr, Lang};
use crate::transcript;
use chrono::{DateTime, Datelike, Local, NaiveDate, Utc};
use egui::{pos2, vec2, Align2, Color32, FontFamily, FontId, Painter, Rect};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

/// The work of one project today.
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
        if self.day != today {
            *self = Waited { day: today, last: self.last, seen: std::mem::take(&mut self.seen), ..Default::default() };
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
}

/// Everything about the day.
#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub date: NaiveDate,
    /// The most work first.
    pub projects: Vec<Worked>,
    pub waited: f64,
    pub asked: u32,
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
        let same = waited.day == transcript::day(now.with_timezone(&Utc));
        let (secs, asked) = if same { (waited.secs, waited.asked) } else { (0.0, 0) };
        Day { date: now.date_naive(), projects: snap.stats.day.clone(), waited: secs, asked }
    }

    pub fn done(&self) -> u32 {
        self.projects.iter().map(|p| p.done).sum()
    }

    fn worked(&self) -> f64 {
        self.projects.iter().map(|p| p.secs).sum()
    }

    pub fn date_text(&self, lang: Lang) -> String {
        const DAYS: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];
        match lang {
            Lang::Ko => format!("{}월 {}일 {}요일", self.date.month(), self.date.day(), DAYS[self.date.weekday().num_days_from_monday() as usize]),
            Lang::En => self.date.format("%A, %B %-d").to_string(),
        }
    }

    pub fn headline(&self, lang: Lang) -> String {
        match (self.done(), lang) {
            (0, Lang::Ko) => "아직 끝난 일이 없어요".into(),
            (n, Lang::Ko) => format!("오늘 일 {n}개를 끝냈어요"),
            (0, Lang::En) => "Nothing finished yet".into(),
            (1, Lang::En) => "One piece of work got done today".into(),
            (n, Lang::En) => format!("{n} pieces of work got done today"),
        }
    }

    /// Names and values, for the page and the picture.
    fn facts(&self, lang: Lang, names: bool) -> Vec<(String, String)> {
        let mut out = vec![(tr(lang, "에이전트가 일한 시간", "Time the agents worked").into(), long(self.worked(), lang))];
        if let Some(p) = self.projects.first().filter(|_| names) {
            out.push((tr(lang, "가장 바빴던 프로젝트", "Busiest project").into(), p.name.clone()));
        }
        let asked = match (self.asked, lang) {
            (0, _) => String::new(),
            (n, Lang::Ko) => format!(" (질문 {n}번)"),
            (1, Lang::En) => " (1 question)".into(),
            (n, Lang::En) => format!(" ({n} questions)"),
        };
        out.push((tr(lang, "나를 기다린 시간", "Time they waited for you").into(), format!("{}{asked}", long(self.waited, lang))));
        out
    }

    /// One evening's notice. `None` on a day without work.
    pub fn note(&self, lang: Lang) -> Option<Note> {
        if self.done() == 0 {
            return None;
        }
        let busy = self.projects.first().map(|p| p.name.as_str()).unwrap_or_default();
        let waited = long(self.waited, lang);
        let body = match lang {
            Lang::Ko => format!("{busy}에서 가장 바빴고, 나를 {waited} 기다렸어요. 누르면 난롯가에서 하루를 볼 수 있어요"),
            Lang::En => format!("Busiest in {busy}, and they waited for you for {waited}. Click to see the day by the fire"),
        };
        Some(Note { id: "day".into(), title: tr(lang, "오늘 하루", "Your day").into(), subtitle: self.headline(lang), body, opens: HERE.into() })
    }

    /// The room in the evening with everyone who worked today, and the numbers below it. `None` for a
    /// name leaves it out, for a picture that others will see.
    pub fn picture(&self, lang: Lang, names: bool, decor: Decor, figure: impl Fn(&str) -> u32) -> Image {
        let guests: Vec<Guest> = self.projects.iter().map(|p| Guest { figure: figure(&p.name), place: if p.done > 0 { Place::Done } else { Place::Rests } }).collect();
        // The first is the busiest and sits in the middle, by the fire's side of the window.
        let room = room::draw(&guests, CELLS, decor, 1);
        let picture = Board::new().paint(WIDE, HIGH, 2.0, |p| self.paint(p, &room, lang, names));
        // Nothing of it is see-through, so the colors are as they should be.
        Image { rgba: picture.rgba.into_iter().flatten().collect(), w: picture.w, h: picture.h }
    }

    fn paint(&self, p: &Painter, room: &Image, lang: Lang, names: bool) {
        let ink = |c: u32| Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
        let bold = |size| FontId::new(size, FontFamily::Name("bold".into()));
        p.rect_filled(Rect::from_min_size(pos2(0.0, 0.0), vec2(WIDE as f32, HIGH as f32)), 0.0, ink(BG));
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
    }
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

/// What a click on the notification opens: the page with the day.
const HERE: &str = "dotcrew:day";
static WANTED: AtomicBool = AtomicBool::new(false);

/// `false` if this is not ours to open.
pub fn open(what: &str) -> bool {
    if what == HERE {
        WANTED.store(true, Ordering::Relaxed);
        crate::menubar::show_app();
    }
    what == HERE
}

/// Once for each click.
pub fn take_wanted() -> bool {
    WANTED.swap(false, Ordering::Relaxed)
}

/// Puts the picture into the person's own folder for pictures. A second one of the same day replaces the first.
pub fn save(image: &Image, date: NaiveDate) -> Result<std::path::PathBuf, String> {
    let dir = dirs::picture_dir().or_else(dirs::home_dir).ok_or("no folder for pictures")?.join("DotCrew");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("DotCrew {date}.png"));
    std::fs::write(&file, crate::pixels::png(image).ok_or("png")?).map_err(|e| e.to_string())?;
    Ok(file)
}

#[cfg(any(test, debug_assertions))]
pub fn demo() -> (Vec<Worked>, Waited) {
    let work = |name: &str, done, minutes: f64| Worked { name: name.into(), done, secs: minutes * 60.0 };
    let projects = vec![work("payment-server", 9, 192.0), work("mobile-app", 5, 121.0), work("blog", 3, 34.0), work("docs", 1, 12.0), work("runcat-snowfall", 0, 4.0)];
    (projects, Waited { day: transcript::day(Utc::now()), secs: 24.0 * 60.0, asked: 7, ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::demo_sessions;

    fn day() -> Day {
        let (projects, waited) = demo();
        Day { date: NaiveDate::from_ymd_opt(2026, 12, 24).unwrap(), projects, waited: waited.secs, asked: waited.asked }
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
