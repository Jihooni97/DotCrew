//! The room fills up with the work that gets done: first a plant, later a cat. Nothing is ever taken away.

use crate::settings::{tr, Lang};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How much finished work brings what: words for the line about it, in Korean with their particle.
const THINGS: [(u32, &str, &str); 6] = [
    (10, "창가에 작은 화분이", "a small plant on the sill"),
    (40, "책이 꽂힌 선반이", "a shelf with books"),
    (120, "난로 앞에 러그가", "a rug in front of the fire"),
    (300, "러그 위에 고양이가", "a cat on the rug"),
    (700, "창 옆에 커다란 화분이", "a big plant next to the window"),
    (1500, "벽시계가", "a clock on the wall"),
];

/// The most that a room can have.
pub const FULL: u8 = THINGS.len() as u8;

/// Finished work per local day. Transcripts go away after some time, what was counted stays.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Grown {
    days: BTreeMap<i64, u32>,
    before: u32,
    /// How many of the things the person has been told about.
    pub told: u8,
}

impl Grown {
    /// Takes over what the transcripts say. True if there is something to save.
    pub fn look(&mut self, days: &[(i64, u32)], today: i64) -> bool {
        let mut changed = false;
        for (day, done) in days.iter().filter(|(day, done)| *done > 0 && *day > today - 10) {
            let known = self.days.entry(*day).or_default();
            // Less than before means that a transcript is gone, not the work.
            changed |= *done > *known;
            *known = (*known).max(*done);
        }
        while let Some(first) = self.days.first_entry().filter(|d| *d.key() <= today - 10) {
            self.before += first.remove();
            changed = true;
        }
        changed
    }

    pub fn done(&self) -> u32 {
        self.before + self.days.values().sum::<u32>()
    }

    /// How many things are in the room.
    pub fn stage(&self) -> u8 {
        THINGS.iter().filter(|t| self.done() >= t.0).count() as u8
    }

    /// The line about what has come since the person was last told.
    pub fn news(&self, lang: Lang) -> Option<String> {
        let stage = self.stage();
        let (_, ko, en) = THINGS.get(usize::from(stage).checked_sub(1)?).filter(|_| stage > self.told)?;
        let done = self.done();
        // At the first start, the work of the last days counts at once.
        let new = stage - self.told;
        if new > 1 {
            return Some(match lang {
                Lang::Ko => format!("끝낸 일이 {done}개예요. 그만큼 난롯가 방에 물건 {new}개가 생겼어요"),
                Lang::En => format!("{done} pieces of work done, which has brought {new} things into the room"),
            });
        }
        Some(match lang {
            Lang::Ko => format!("끝낸 일이 {done}개가 됐어요. {ko} 생겼어요"),
            Lang::En => format!("{done} pieces of work done. The room now has {en}"),
        })
    }

    /// For the page with the numbers.
    pub fn text(&self, lang: Lang) -> String {
        let done = self.done();
        let next = THINGS.iter().find(|t| t.0 > done).map(|t| t.0 - done);
        let so_far = tr(lang, "지금까지 끝낸 일", "Work done so far:");
        match (next, lang) {
            (Some(n), Lang::Ko) => format!("{so_far} {done}개. {n}개 더 끝내면 방에 새 물건이 생겨요"),
            (Some(n), Lang::En) => format!("{so_far} {done}. After {n} more the room gets something new"),
            (None, Lang::Ko) => format!("{so_far} {done}개. 방이 다 채워졌어요"),
            (None, Lang::En) => format!("{so_far} {done}. The room has everything"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_adds_up_over_the_days() {
        let mut g = Grown::default();
        assert!(!g.look(&[(100, 0)], 100) && g.stage() == 0 && g.news(Lang::Ko).is_none());
        assert!(g.look(&[(99, 4), (100, 5)], 100));
        assert!(!g.look(&[(99, 4), (100, 5)], 100), "nothing new");
        assert!(!g.look(&[(100, 2)], 100), "a transcript was deleted");
        assert_eq!((g.done(), g.stage()), (9, 0));
        assert!(g.look(&[(100, 6)], 100));
        assert_eq!((g.done(), g.stage()), (10, 1));
        assert_eq!(g.news(Lang::Ko).unwrap(), "끝낸 일이 10개가 됐어요. 창가에 작은 화분이 생겼어요");
        g.told = 1;
        assert_eq!(g.news(Lang::Ko), None);
        assert_eq!(Grown { before: 200, ..Default::default() }.news(Lang::En).unwrap(), "200 pieces of work done, which has brought 3 things into the room");

        // Weeks later only the sum is kept, and an old transcript does not count twice.
        assert!(g.look(&[(130, 35), (100, 6)], 130));
        assert_eq!((g.done(), g.days.len(), g.stage()), (45, 1, 2));
        assert!(!g.look(&[(100, 6)], 130));
        assert_eq!(serde_json::from_str::<Grown>(&serde_json::to_string(&g).unwrap()).unwrap(), g);
        assert_eq!(g.text(Lang::En), "Work done so far: 45. After 75 more the room gets something new");
        g.look(&[(130, 9999)], 130);
        assert_eq!(g.stage(), FULL);
        assert!(g.text(Lang::Ko).ends_with("방이 다 채워졌어요"));
    }
}
