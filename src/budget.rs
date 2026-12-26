//! Tells the person before a subscription's limit runs out, and when they can go on.

use crate::limits::{Limits, Window};
use crate::notify::Note;
use crate::settings::{tr, Lang};
use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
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

/// How fast the short limits fill up right now: the average since the window began says little about the
/// last hour. The long ones have nights in them, so for those the average is the better guess.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pace {
    /// Time and percent of the reports of the last hour, by agent and window.
    seen: HashMap<(&'static str, i64), Vec<(i64, f64)>>,
}

impl Pace {
    const LOOKS_BACK: i64 = 3600;
    /// A shorter time says little, as the reports have whole percents.
    const AT_LEAST: i64 = 900;

    pub fn look(&mut self, agent: &'static str, limits: Option<&Limits>) {
        let Some(l) = limits else { return };
        for w in l.windows.iter().filter(|w| w.minutes <= 1440) {
            let seen = self.seen.entry((agent, w.minutes)).or_default();
            if seen.last().is_some_and(|(at, _)| *at >= l.at) {
                continue;
            }
            // Less than before is a new window.
            if seen.last().is_some_and(|(_, used)| w.used < *used) {
                seen.clear();
            }
            seen.push((l.at, w.used));
            seen.retain(|(at, _)| *at >= l.at - Self::LOOKS_BACK);
        }
    }

    /// Percent per second. `None` if too little was seen lately.
    fn of(&self, agent: &str, w: &Window, now: i64) -> Option<f64> {
        let seen = self.seen.iter().find(|((a, m), _)| *a == agent && *m == w.minutes)?.1;
        let (first, last) = (seen.first()?, seen.last()?);
        let long = last.0 - first.0;
        (long >= Self::AT_LEAST && now - last.0 < Self::AT_LEAST).then(|| (last.1 - first.1) / long as f64)
    }
}

/// Notes to send now, and whether each may make a sound. `told` has to be kept if it changes, so that a
/// new start does not warn again.
pub fn collect(told: &mut Vec<Told>, all: [(&str, Option<&Limits>); 2], pace: &Pace, now: i64, lang: Lang) -> Vec<(Note, bool)> {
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
            let body = [forecast(agent, w, pace, now, &Local, lang), Some(anew(w, now, &Local, lang))].into_iter().flatten().collect::<Vec<_>>().join(". ");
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

/// When this one starts anew.
pub fn free_at(w: &Window, now: i64, lang: Lang) -> String {
    clock(w.resets_at, now, &Local, lang)
}

/// When the limit runs out if the work goes on like this. `None` if it lasts.
pub fn runs_out(agent: &str, w: &Window, pace: &Pace, now: i64) -> Option<i64> {
    let gone = now - (w.resets_at - w.minutes * 60);
    // Too early to say anything.
    if w.used < 20.0 || w.used >= 100.0 || gone < 300 || w.resets_at <= now {
        return None;
    }
    let speed = pace.of(agent, w, now).unwrap_or(w.used / gone as f64);
    if speed <= 0.0 {
        return None;
    }
    let at = now + ((100.0 - w.used) / speed) as i64;
    (at + SLACK < w.resets_at).then_some(at)
}

/// The same as a sentence. It is a guess, so the time is a round one, and never one that is over.
pub fn forecast<Z: TimeZone>(agent: &str, w: &Window, pace: &Pace, now: i64, zone: &Z, lang: Lang) -> Option<String> {
    let at = runs_out(agent, w, pace, now)?;
    let round = if at - now > 12 * 3600 { 3600 } else { 600 };
    let at = clock((at + round - 1) / round * round, now, zone, lang);
    Some(if lang == Lang::Ko { format!("이 속도면 {at}쯤 다 써요") } else { format!("At this pace it runs out {at} or so") })
}

/// The limit that runs out first, for the card.
pub fn soonest(all: [(&str, Option<&Limits>); 2], pace: &Pace, now: i64, lang: Lang) -> Option<String> {
    let windows = all.into_iter().flat_map(|(agent, l)| l.into_iter().flat_map(move |l| l.windows.iter().map(move |w| (agent, w))));
    let (_, agent, w) = windows.filter_map(|(agent, w)| Some((runs_out(agent, w, pace, now)?, agent, w))).min_by_key(|(at, ..)| *at)?;
    let guess = forecast(agent, w, pace, now, &Local, lang)?;
    let guess = if lang == Lang::En { guess.replacen('A', "a", 1) } else { guess };
    Some(format!("{agent} {}, {guess}", w.name(lang)))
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
        collect(told, [("Claude", Some(&l)), ("Codex", None)], &Pace::default(), now, Lang::Ko).into_iter().map(|(n, _)| n.subtitle).collect()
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
        let notes = collect(&mut told, [("Claude", Some(&l)), ("Codex", Some(&l))], &Pace::default(), NOW, Lang::En);
        assert_eq!(notes.iter().map(|(n, loud)| (n.id.as_str(), *loud)).collect::<Vec<_>>(), [("limit-Claude-300", true), ("limit-Codex-300", true)]);
        // Claude's limits were switched off in the meantime.
        let notes = collect(&mut told, [("Claude", None), ("Codex", Some(&l))], &Pace::default(), NOW + 2 * HOUR, Lang::En);
        assert_eq!(notes.iter().map(|(n, loud)| (n.title.as_str(), n.subtitle.as_str(), *loud)).collect::<Vec<_>>(), [("Codex", "The 5h limit started anew", false)]);
    }

    #[test]
    fn the_last_hour_counts_more_than_the_average() {
        let end = NOW + 2 * HOUR;
        let after = |reports: &[(i64, f64)]| {
            let mut pace = Pace::default();
            for (at, used) in reports {
                pace.look("Claude", Some(&Limits { windows: vec![five(*used, end), Window { minutes: 10_080, used: *used, resets_at: end }], at: NOW + at }));
            }
            pace
        };
        let w = five(60.0, end);
        // On average it lasts. At 20% in 20 minutes it does not.
        let fast = after(&[(-1200, 40.0), (-600, 50.0), (-600, 50.0), (0, 60.0)]);
        assert_eq!((runs_out("Claude", &w, &fast, NOW), runs_out("Codex", &w, &fast, NOW)), (Some(NOW + 2400), None));
        assert_eq!(fast.of("Claude", &Window { minutes: 10_080, ..w }, NOW), None, "a week has nights in it");
        assert!(soonest([("Claude", Some(&Limits { windows: vec![w], at: NOW })), ("Codex", None)], &fast, NOW, Lang::Ko).unwrap().starts_with("Claude 5시간, 이 속도면 "));
        // Nothing is used up while nobody works, whatever was before.
        assert_eq!(runs_out("Claude", &five(90.0, end), &after(&[(-1800, 90.0), (0, 90.0)]), NOW), None);
        // Too short, too long ago, and a new window in between.
        for reports in [&[(-300, 50.0), (0, 60.0)][..], &[(-3000, 40.0), (-1200, 60.0)], &[(-1200, 99.0), (-60, 1.0), (0, 2.0)]] {
            assert_eq!(after(reports).of("Claude", &w, NOW), None, "{reports:?}");
        }
        assert_eq!(after(&[(-9000, 0.0), (-1200, 40.0), (0, 60.0)]).of("Claude", &w, NOW), Some(20.0 / 1200.0), "only the last hour");
    }

    #[test]
    fn the_guess_follows_the_pace() {
        let runs_out = |w: &Window, now| runs_out("Claude", w, &Pace::default(), now);
        let forecast = |w: &Window, now, zone: &FixedOffset, lang| forecast("Claude", w, &Pace::default(), now, zone, lang);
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
