//! Tells the person before a subscription's limit runs out, and when they can go on.

use crate::limits::{Limits, Window};
use crate::notify::Note;
use crate::settings::{tr, Lang};
use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

/// Each is told once in every window.
const STEPS: [f64; 2] = [95.0, 80.0];
/// Reports of the same window differ by some seconds. This close to its end a warning helps nobody either.
const SLACK: i64 = 120;
/// "You can go on" is no news any more after this many seconds.
const NEWS_FOR: i64 = 12 * 3600;

/// A window that the person was warned about.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Told {
    agent: String,
    minutes: i64,
    resets_at: i64,
    step: f64,
}

/// Notes to send now, and whether each may make a sound. `told` has to be kept if it changes, so that a
/// new start does not warn again.
pub fn collect(told: &mut Vec<Told>, all: [(&str, Option<&Limits>); 2], now: i64, lang: Lang) -> Vec<(Note, bool)> {
    let mut out = Vec::new();
    for (agent, limits) in all {
        let windows = limits.map_or(&[][..], |l| &l.windows);
        let open = || windows.iter().filter(|w| w.resets_at > now + SLACK);
        told.retain(|t| {
            if t.agent != agent || t.resets_at + SLACK > now {
                return true;
            }
            // Someone who still had a fifth left was never held up, and a full week still holds them up.
            let free = !windows.is_empty() && open().all(|w| w.used < 100.0);
            if t.step >= STEPS[0] && free && now - t.resets_at < NEWS_FOR {
                let w = Window { minutes: t.minutes, used: 0.0, resets_at: 0 };
                out.push((note(agent, &w, freed(&w, lang), tr(lang, "이어서 일할 수 있어요", "You can go on").into()), false));
            }
            false
        });
        for w in open() {
            let same = |t: &Told| t.agent == agent && t.minutes == w.minutes;
            // The limits can also start anew before their time, or belong to another login now.
            told.retain(|t| !same(t) || w.used + 30.0 > t.step);
            let Some(step) = STEPS.into_iter().find(|s| w.used.round() >= *s) else { continue };
            if told.iter().any(|t| same(t) && t.step >= step) {
                continue;
            }
            told.retain(|t| !same(t));
            told.push(Told { agent: agent.into(), minutes: w.minutes, resets_at: w.resets_at, step });
            let body = [forecast(w, now, &Local, lang), Some(anew(w, now, &Local, lang))].into_iter().flatten().collect::<Vec<_>>().join(". ");
            out.push((note(agent, w, used(w, lang), body), step == STEPS[0]));
        }
    }
    out
}

fn note(agent: &str, w: &Window, subtitle: String, body: String) -> Note {
    Note { id: format!("limit-{agent}-{}", w.minutes), title: agent.into(), subtitle, body, opens: HERE.into() }
}

fn used(w: &Window, lang: Lang) -> String {
    let name = w.name(lang);
    match (lang, w.used.round() >= 100.0) {
        (Lang::Ko, true) => format!("{name} 한도를 다 썼어요"),
        (Lang::En, true) => format!("The {name} limit is used up"),
        (Lang::Ko, false) => format!("{name} 한도를 {:.0}% 썼어요", w.used),
        (Lang::En, false) => format!("{:.0}% of the {name} limit is used", w.used),
    }
}

fn freed(w: &Window, lang: Lang) -> String {
    let name = w.name(lang);
    if lang == Lang::Ko { format!("{name} 한도가 다시 풀렸어요") } else { format!("The {name} limit started anew") }
}

fn anew<Z: TimeZone>(w: &Window, now: i64, zone: &Z, lang: Lang) -> String {
    let at = clock(w.resets_at, now, zone, lang);
    if lang == Lang::Ko { format!("{at}에 다시 시작돼요") } else { format!("Starts anew {at}") }
}

/// When the limit runs out if the work goes on as it did since the window began. `None` if it lasts.
pub fn runs_out(w: &Window, now: i64) -> Option<i64> {
    let gone = now - (w.resets_at - w.minutes * 60);
    // Too early to say anything.
    if w.used < 20.0 || w.used >= 100.0 || gone < 300 || w.resets_at <= now {
        return None;
    }
    let at = now + (gone as f64 * (100.0 - w.used) / w.used) as i64;
    (at + SLACK < w.resets_at).then_some(at)
}

/// The same as a sentence. It is a guess, so the time is a round one, and never one that is over.
pub fn forecast<Z: TimeZone>(w: &Window, now: i64, zone: &Z, lang: Lang) -> Option<String> {
    let at = runs_out(w, now)?;
    let round = if at - now > 12 * 3600 { 3600 } else { 600 };
    let at = clock((at + round - 1) / round * round, now, zone, lang);
    Some(if lang == Lang::Ko { format!("이 속도면 {at}쯤 다 써요") } else { format!("At this pace it runs out {at} or so") })
}

/// "15:20", "내일 15:20" or "일요일 15:20"; "at 15:20", "tomorrow at 15:20" or "on Sunday at 15:20".
fn clock<Z: TimeZone>(t: i64, now: i64, zone: &Z, lang: Lang) -> String {
    let local = |t| zone.timestamp_opt(t, 0).single().map(|d| d.naive_local());
    let (Some(at), Some(today)) = (local(t), local(now)) else { return String::new() };
    let time = at.format("%H:%M");
    match (at.date() - today.date()).num_days() {
        0 => format!("{}{time}", tr(lang, "", "at ")),
        1 => format!("{}{time}", tr(lang, "내일 ", "tomorrow at ")),
        _ => {
            use chrono::{Datelike, Weekday::*};
            let (ko, en) = match at.weekday() {
                Mon => ("월요일", "on Monday at "),
                Tue => ("화요일", "on Tuesday at "),
                Wed => ("수요일", "on Wednesday at "),
                Thu => ("목요일", "on Thursday at "),
                Fri => ("금요일", "on Friday at "),
                Sat => ("토요일", "on Saturday at "),
                Sun => ("일요일", "on Sunday at "),
            };
            if lang == Lang::Ko { format!("{ko} {time}") } else { format!("{en}{time}") }
        }
    }
}

/// What a click on the notification opens.
const HERE: &str = "dotcrew:usage";
static WANTED: AtomicBool = AtomicBool::new(false);

/// `false` if this is not ours to open.
pub fn open(what: &str) -> bool {
    if what == HERE {
        WANTED.store(true, Ordering::Relaxed);
        crate::menubar::show_app();
    }
    what == HERE
}

/// Whether the page with the usage is to be shown; once for each click.
pub fn take_wanted() -> bool {
    WANTED.swap(false, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    const NOW: i64 = 1_798_100_000; // Thursday, 24 December 2026, 08:13:20 UTC
    const HOUR: i64 = 3600;

    fn five(used: f64, resets_at: i64) -> Window {
        Window { minutes: 300, used, resets_at }
    }

    /// The subtitles that Claude's limits lead to.
    fn say(told: &mut Vec<Told>, windows: &[Window], now: i64) -> Vec<String> {
        let l = Limits { windows: windows.to_vec(), at: now };
        collect(told, [("Claude", Some(&l)), ("Codex", None)], now, Lang::Ko).into_iter().map(|(n, _)| n.subtitle).collect()
    }

    #[test]
    fn each_step_is_told_once() {
        let (mut told, end) = (vec![], NOW + HOUR);
        assert!(say(&mut told, &[five(79.0, end)], NOW).is_empty());
        assert_eq!(say(&mut told, &[five(81.0, end)], NOW), ["5시간 한도를 81% 썼어요"]);
        assert!(say(&mut told, &[five(90.0, end + 5)], NOW).is_empty(), "the end moves by some seconds");
        // As after a new start of the app.
        let mut told: Vec<Told> = serde_json::from_str(&serde_json::to_string(&told).unwrap()).unwrap();
        assert!(say(&mut told, &[five(91.0, end)], NOW).is_empty());
        assert_eq!(say(&mut told, &[five(96.0, end)], NOW), ["5시간 한도를 96% 썼어요"]);
        assert!(say(&mut told, &[five(100.0, end)], NOW).is_empty());
        assert_eq!(say(&mut vec![], &[five(100.0, end)], NOW), ["5시간 한도를 다 썼어요"], "from nothing to full is one note");
        assert!(say(&mut vec![], &[five(99.0, NOW + 60)], NOW).is_empty(), "over in a minute");
    }

    #[test]
    fn the_end_is_told_to_those_who_waited() {
        let end = NOW + HOUR;
        let (mut told, mut calm) = (vec![], vec![]);
        say(&mut told, &[five(97.0, end)], NOW);
        say(&mut calm, &[five(85.0, end)], NOW);
        assert!(say(&mut told, &[five(97.0, end)], end + 1).is_empty(), "the last report may be a little off");
        assert!(say(&mut calm, &[five(85.0, end)], end + 200).is_empty() && calm.is_empty());
        let mut late = told.clone();
        assert_eq!(say(&mut told, &[five(97.0, end)], end + 200), ["5시간 한도가 다시 풀렸어요"]);
        assert!(say(&mut told, &[five(97.0, end)], end + 210).is_empty() && told.is_empty());
        assert_eq!(say(&mut told, &[five(82.0, end + 5 * HOUR)], end + 4 * HOUR), ["5시간 한도를 82% 썼어요"], "the next window counts anew");
        assert!(say(&mut late, &[five(97.0, end)], end + 13 * HOUR).is_empty() && late.is_empty());
    }

    #[test]
    fn a_full_week_still_holds_the_person_up() {
        let week = Window { minutes: 10_080, used: 100.0, resets_at: NOW + 50 * HOUR };
        let mut told = vec![];
        assert_eq!(say(&mut told, &[five(100.0, NOW + HOUR), week], NOW).len(), 2);
        assert!(say(&mut told, &[five(100.0, NOW + HOUR), week], NOW + 2 * HOUR).is_empty());
        assert_eq!(told.len(), 1, "the week is still remembered");
        // The week starts anew before its time.
        assert!(say(&mut told, &[Window { used: 3.0, resets_at: NOW + 160 * HOUR, ..week }], NOW + 3 * HOUR).is_empty() && told.is_empty());
    }

    #[test]
    fn agents_do_not_mix() {
        let l = Limits { windows: vec![five(96.0, NOW + HOUR)], at: NOW };
        let mut told = vec![];
        let notes = collect(&mut told, [("Claude", Some(&l)), ("Codex", Some(&l))], NOW, Lang::En);
        assert_eq!(notes.iter().map(|(n, loud)| (n.id.as_str(), *loud)).collect::<Vec<_>>(), [("limit-Claude-300", true), ("limit-Codex-300", true)]);
        // Claude's limits were switched off in the meantime.
        let notes = collect(&mut told, [("Claude", None), ("Codex", Some(&l))], NOW + 2 * HOUR, Lang::En);
        assert_eq!(notes.iter().map(|(n, loud)| (n.title.as_str(), n.subtitle.as_str(), *loud)).collect::<Vec<_>>(), [("Codex", "The 5h limit started anew", false)]);
    }

    #[test]
    fn the_guess_follows_the_pace() {
        // Three of five hours are gone.
        let w = |used| five(used, NOW + 2 * HOUR);
        assert_eq!(runs_out(&w(90.0), NOW), Some(NOW + 1200));
        assert_eq!((runs_out(&w(60.0), NOW), runs_out(&w(100.0), NOW)), (None, None), "just enough, and used up");
        assert_eq!(runs_out(&five(30.0, NOW + 5 * HOUR - 100), NOW), None, "too early");
        let seoul = FixedOffset::east_opt(9 * 3600).unwrap(); // 17:13 there
        assert_eq!(forecast(&w(90.0), NOW, &seoul, Lang::Ko).unwrap(), "이 속도면 17:40쯤 다 써요");
        assert_eq!(forecast(&w(90.0), NOW, &seoul, Lang::En).unwrap(), "At this pace it runs out at 17:40 or so");
        assert_eq!(anew(&w(90.0), NOW, &seoul, Lang::Ko), "19:13에 다시 시작돼요");
        assert_eq!(anew(&five(90.0, NOW + 10 * HOUR), NOW, &seoul, Lang::En), "Starts anew tomorrow at 03:13");
        assert_eq!(anew(&five(90.0, NOW + 60 * HOUR), NOW, &seoul, Lang::Ko), "일요일 05:13에 다시 시작돼요");
    }
}
