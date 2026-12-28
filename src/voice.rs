//! Speaking instead of writing. The system turns the voice into words (see `hear` of each system), and here they find
//! their place among what is already written. Nothing is sent by itself, and nothing of the sound is kept.

use crate::os::hear::Ear;
use crate::settings::Lang;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// So long nobody says anything until it stops by itself.
const SILENCE: Duration = Duration::from_secs(30);
/// The last words come a moment after the sound has ended.
const LAST_WORDS: Duration = Duration::from_secs(4);
/// Away from the screen for so long, for example on another page or with a hidden window.
const AWAY: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// Now the person can speak.
    Ready,
    /// Everything that was said since the start. The end of it can still change.
    Words(String),
    Trouble(Trouble),
    /// No more words will come.
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    NoMicrophone,
    /// The person or the system does not let the app hear.
    Microphone,
    /// Hearing is fine, but not turning it into words.
    Speech,
    /// The system does not know this language yet.
    Language,
    Other,
}

/// Wakes the window. It is called from other threads.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Puts sentences together. A system may begin anew after a pause, and leaves out what it has said before.
#[derive(Default)]
pub struct Joint {
    kept: String,
    now: String,
    ended: bool,
}

impl Joint {
    /// The words as the system has them now, and whether it takes this sentence for finished.
    pub fn hears(&mut self, text: &str, ends: bool) -> String {
        let text = text.trim();
        let letters = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<Vec<_>>();
        let (new, old) = (letters(text), letters(&self.now));
        let same = new.iter().zip(&old).take_while(|(a, b)| a == b).count();
        // Within a sentence the system corrects itself, so only a leap back counts.
        let is_anew = if self.ended { same * 10 < old.len() * 6 } else { old.len() >= 6 && new.len() * 2 < old.len() && same < 2 };
        if is_anew {
            self.close();
        }
        // After the last sentence some systems hand over nothing.
        if !text.is_empty() {
            self.now = text.into();
        }
        self.ended = ends;
        join(&self.kept, &self.now)
    }

    /// Whatever comes next is new.
    pub fn close(&mut self) {
        self.kept = join(&self.kept, &self.now);
        self.now.clear();
        self.ended = false;
    }
}

fn join(a: &str, b: &str) -> String {
    let gap = !a.is_empty() && !b.is_empty() && !a.ends_with(char::is_whitespace) && !b.starts_with(char::is_whitespace);
    [a, if gap { " " } else { "" }, b].concat()
}

/// What was written before, and where the cursor was in it.
struct Place {
    before: String,
    after: String,
}

impl Place {
    fn new(draft: &str, cursor: usize) -> Place {
        let at = draft.char_indices().nth(cursor).map_or(draft.len(), |(i, _)| i);
        Place { before: draft[..at].into(), after: draft[at..].into() }
    }

    /// The text with these words in it, no longer than `most` letters, and where the cursor belongs.
    fn with(&self, words: &str, most: usize) -> (String, usize) {
        if words.is_empty() {
            return (format!("{}{}", self.before, self.after), self.before.chars().count());
        }
        let room = most.saturating_sub(self.before.chars().count() + self.after.chars().count() + 2);
        let words: String = words.chars().take(room).collect();
        let front = join(&self.before, &words);
        let cursor = front.chars().count();
        (join(&front, &self.after), cursor)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    /// The system may ask the person whether that is all right.
    Starting,
    Listening,
    /// The microphone is off, the last words are on their way.
    Ending,
}

pub struct Voice {
    /// The chat that it is for.
    pub key: String,
    pub stage: Stage,
    ear: Option<Ear>,
    place: Place,
    words: String,
    /// When something was said last, or when this stage began.
    since: Instant,
    seen: Instant,
}

pub enum After {
    /// Goes on. With a text if there are new words: the whole draft and the place of the cursor.
    On(Option<(String, usize)>),
    Over(Option<(String, usize)>, Option<Trouble>),
}

impl Voice {
    pub fn start(key: &str, draft: &str, cursor: usize, lang: Lang, wake: Wake) -> Voice {
        Voice { ear: Some(Ear::new(lang, wake)), ..Voice::silent(key, draft, cursor) }
    }

    fn silent(key: &str, draft: &str, cursor: usize) -> Voice {
        let now = Instant::now();
        Voice { key: key.into(), stage: Stage::Starting, ear: None, place: Place::new(draft, cursor), words: String::new(), since: now, seen: now }
    }

    /// For pictures, without a microphone.
    #[cfg(debug_assertions)]
    pub fn demo(key: &str) -> Voice {
        Voice { stage: Stage::Listening, ..Voice::silent(key, "", 0) }
    }

    /// The person has said everything.
    pub fn stop(&mut self) {
        if let Some(ear) = &mut self.ear {
            ear.stop();
        }
        (self.stage, self.since) = (Stage::Ending, Instant::now());
    }

    /// Called whenever its field is drawn.
    pub fn listen(&mut self, most: usize) -> After {
        self.seen = Instant::now();
        let news = self.ear.as_mut().map(Ear::news).unwrap_or_default();
        self.take(news, most)
    }

    fn take(&mut self, news: Vec<Heard>, most: usize) -> After {
        let (mut words, mut trouble, mut over) = (None, None, false);
        for one in news {
            match one {
                Heard::Ready if self.stage == Stage::Starting => (self.stage, self.since) = (Stage::Listening, Instant::now()),
                Heard::Ready => {}
                Heard::Words(text) => {
                    if text != self.words {
                        self.words = text;
                        words = Some(self.place.with(&self.words, most));
                        if self.stage == Stage::Listening {
                            self.since = Instant::now();
                        }
                    }
                }
                Heard::Trouble(t) => (trouble, over) = (Some(t), true),
                Heard::End => over = true,
            }
        }
        if over || self.stage == Stage::Ending && self.since.elapsed() > LAST_WORDS {
            return After::Over(words, trouble);
        }
        if self.stage == Stage::Listening && self.since.elapsed() > SILENCE {
            self.stop();
        }
        After::On(words)
    }

    /// Nobody sees that it listens. Then it must not.
    pub fn is_forgotten(&self) -> bool {
        self.seen.elapsed() > AWAY && self.stage != Stage::Starting
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentences_are_put_together() {
        // One that hands over everything each time.
        let mut all = Joint::default();
        assert_eq!(all.hears("버튼", false), "버튼");
        assert_eq!(all.hears("버튼 색을 바꿔 줘", true), "버튼 색을 바꿔 줘");
        assert_eq!(all.hears("버튼 색을 바꿔 줘. 그리고", false), "버튼 색을 바꿔 줘. 그리고");
        // One that begins anew after a pause, with and without saying so.
        let mut anew = Joint::default();
        anew.hears("버튼 색을 바꿔 줘", true);
        assert_eq!(anew.hears("그리고", false), "버튼 색을 바꿔 줘 그리고");
        assert_eq!(anew.hears("그리고 테스트도 돌려 줘", false), "버튼 색을 바꿔 줘 그리고 테스트도 돌려 줘");
        assert_eq!(anew.hears("끝", false), "버튼 색을 바꿔 줘 그리고 테스트도 돌려 줘 끝");
        // The end hands over nothing, and nothing gets lost.
        assert_eq!(anew.hears("", true), "버튼 색을 바꿔 줘 그리고 테스트도 돌려 줘 끝");
        anew.close();
        assert_eq!(anew.hears("끝", true), "버튼 색을 바꿔 줘 그리고 테스트도 돌려 줘 끝 끝");
    }

    #[test]
    fn a_correction_is_not_a_new_sentence() {
        let mut j = Joint::default();
        j.hears("그 버튼 세계", false);
        assert_eq!(j.hears("그 버튼 색을", false), "그 버튼 색을");
        assert_eq!(j.hears("그 버튼", false), "그 버튼");
        assert_eq!(j.hears("이 버튼 색을 바꿔", false), "이 버튼 색을 바꿔");
    }

    #[test]
    fn words_come_to_the_cursor() {
        assert_eq!(Place::new("", 0).with("안녕", 100), ("안녕".into(), 2));
        assert_eq!(Place::new("먼저 고치고", 6).with("시험해 줘", 100), ("먼저 고치고 시험해 줘".into(), 12));
        assert_eq!(Place::new("앞 뒤", 2).with("가운데", 100), ("앞 가운데 뒤".into(), 5));
        assert_eq!(Place::new("첫 줄\n", 4).with("둘째", 100), ("첫 줄\n둘째".into(), 6));
        // Nothing said leaves everything as it was.
        assert_eq!(Place::new("앞 뒤", 2).with("", 100), ("앞 뒤".into(), 2));
        assert_eq!(Place::new("ab", 2).with("cdefgh", 7).0, "ab cde");
    }

    #[test]
    fn it_ends_by_itself() {
        let mut v = Voice::silent("k", "", 0);
        assert!(matches!(v.take(vec![Heard::Ready, Heard::Words("하나".into())], 99), After::On(Some((t, 2))) if t == "하나"));
        assert_eq!(v.stage, Stage::Listening);
        assert!(matches!(v.take(vec![Heard::Words("하나".into())], 99), After::On(None)));
        let long_ago = |by: Duration| Instant::now().checked_sub(by + Duration::from_millis(50));
        // Right after a start of the computer there is no time so long ago.
        let Some(then) = long_ago(SILENCE) else { return };
        v.since = then;
        assert!(matches!(v.take(vec![], 99), After::On(None)));
        assert_eq!(v.stage, Stage::Ending);
        // The last words still count, and without an end it does not wait forever.
        assert!(matches!(v.take(vec![Heard::Words("하나 둘".into())], 99), After::On(Some((t, 4))) if t == "하나 둘"));
        v.since = long_ago(LAST_WORDS).unwrap();
        assert!(matches!(v.take(vec![], 99), After::Over(None, None)));
        v.seen = long_ago(AWAY).unwrap();
        assert!(v.is_forgotten());
        assert!(matches!(Voice::silent("k", "", 0).take(vec![Heard::Trouble(Trouble::NoMicrophone)], 99), After::Over(None, Some(Trouble::NoMicrophone))));
    }
}
