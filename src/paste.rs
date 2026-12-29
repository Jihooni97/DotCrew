//! Long texts from the clipboard. In the field stands only a short sign for each of them, as in Claude Code, and the
//! session gets every word of it. Nothing is ever cut: what is too long even for that goes along as a file.

use egui::text::{CCursor, CharIndex};
use egui::text_edit::TextEditState;
use egui::{Event, Key, Ui};
use std::collections::HashMap;
use std::ops::Range;

/// Up to this it stands in the field as it is.
const LINES: usize = 10;
const CHARS: usize = 800;
/// So much of this goes with one message. Characters.
const MOST: usize = 100_000;

/// By session: the sign in the field, and what it stands for.
#[derive(Default)]
pub struct Pastes(HashMap<String, Vec<(String, String)>>);

fn is_long(text: &str) -> bool {
    text.lines().count() > LINES || text.chars().count() > CHARS
}

/// 12345 as 12,345.
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(d);
    }
    out
}

impl Pastes {
    fn of(&self, key: &str) -> &[(String, String)] {
        self.0.get(key).map(Vec::as_slice).unwrap_or_default()
    }

    /// The signs in these words, in their order: where they stand, in bytes, and what they stand for.
    fn found<'a>(&'a self, key: &str, words: &str) -> Vec<(Range<usize>, &'a str)> {
        let mut all: Vec<_> = self.of(key).iter().flat_map(|(sign, text)| words.match_indices(sign.as_str()).map(|(at, s)| (at..at + s.len(), text.as_str())).collect::<Vec<_>>()).collect();
        all.sort_by_key(|(at, _)| at.start);
        all
    }

    pub fn is_in(&self, key: &str, words: &str) -> bool {
        !self.found(key, words).is_empty()
    }

    /// The words with everything that was pasted. A sign inside of a pasted text is only text.
    pub fn unfold(&self, key: &str, words: &str) -> String {
        let (mut out, mut from) = (String::new(), 0);
        for (at, text) in self.found(key, words) {
            out += &words[from..at.start];
            out += text;
            from = at.end;
        }
        out + &words[from..]
    }

    /// Keeps a long text and says what stands for it. `None` if there is no room for it in this message.
    pub(crate) fn fold(&mut self, key: &str, draft: &str, text: &str, ko: bool) -> Option<String> {
        let chars = text.chars().count();
        let before: usize = self.found(key, draft).iter().map(|(_, t)| t.chars().count()).sum();
        if before + chars > MOST {
            return None;
        }
        let all = self.0.entry(key.into()).or_default();
        let (n, lines) = (all.len() + 1, text.lines().count());
        let sign = match (ko, lines > 1) {
            (true, true) => format!("[붙여넣은 글 #{n} · {}줄]", grouped(lines)),
            (true, false) => format!("[붙여넣은 글 #{n} · {}자]", grouped(chars)),
            (false, true) => format!("[Pasted text #{n} · {} lines]", grouped(lines)),
            (false, false) => format!("[Pasted text #{n} · {} characters]", grouped(chars)),
        };
        all.push((sign.clone(), text.into()));
        Some(sign)
    }

    /// Before the field sees the keys: long texts become signs, and a sign is one thing for the cursor. Returns the
    /// texts for which there is no room.
    pub fn before_field(&mut self, ui: &Ui, key: &str, id: egui::Id, draft: &str, ko: bool) -> Vec<String> {
        let mut too_long = vec![];
        if !ui.memory(|m| m.has_focus(id)) {
            return too_long;
        }
        ui.input_mut(|i| {
            i.events.retain_mut(|e| {
                let Event::Paste(text) = e else { return true };
                if !is_long(text) {
                    return true;
                }
                match self.fold(key, draft, text, ko) {
                    Some(sign) => *text = sign,
                    None => too_long.push(std::mem::take(text)),
                }
                !text.is_empty()
            })
        });
        let signs: Vec<Range<usize>> = self.found(key, draft).into_iter().map(|(at, _)| draft[..at.start].chars().count()..draft[..at.end].chars().count()).collect();
        if let (false, Some(mut state)) = (signs.is_empty(), TextEditState::load(ui.ctx(), id)) {
            let pressed = |key: Key| ui.input(|i| i.key_pressed(key));
            if let Some(mut range) = state.cursor.char_range() {
                let old = range;
                let (mut first, mut second) = (range.primary.index.0, range.secondary.index.0);
                for sign in &signs {
                    for at in [&mut first, &mut second] {
                        if *at > sign.start && *at < sign.end {
                            *at = if *at - sign.start < sign.end - *at { sign.start } else { sign.end };
                        }
                    }
                }
                let one = first == second;
                if let Some(sign) = signs.iter().find(|s| s.end == first) {
                    if one && pressed(Key::Backspace) {
                        second = sign.start;
                    } else if pressed(Key::ArrowLeft) {
                        // From here the key itself takes it to the start.
                        first = sign.start + 1;
                        second = if one { first } else { second };
                    }
                }
                if let Some(sign) = signs.iter().find(|s| s.start == first) {
                    if one && pressed(Key::Delete) {
                        second = sign.end;
                    } else if pressed(Key::ArrowRight) {
                        first = sign.end - 1;
                        second = if one { first } else { second };
                    }
                }
                (range.primary, range.secondary) = (CCursor::new(CharIndex(first)), CCursor::new(CharIndex(second)));
                if (range.primary.index, range.secondary.index) != (old.primary.index, old.secondary.index) {
                    state.cursor.set_char_range(Some(range));
                    state.store(ui.ctx(), id);
                }
            }
        }
        too_long
    }

    /// The list knows this session under another name than before.
    pub fn rename(&mut self, old: &str, new: &str) {
        if let Some(all) = self.0.remove(old) {
            self.0.insert(new.into(), all);
        }
    }

    pub fn retain(&mut self, stays: impl Fn(&str) -> bool) {
        self.0.retain(|key, _| stays(key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;

    /// A field in a window, and somebody at the keys.
    struct Field {
        ctx: egui::Context,
        pastes: Pastes,
        draft: String,
        too_long: Vec<String>,
    }

    impl Field {
        fn new() -> Field {
            let mut field = Field { ctx: Default::default(), pastes: Default::default(), draft: String::new(), too_long: vec![] };
            field.gets(vec![]);
            field.ctx.memory_mut(|m| m.request_focus(egui::Id::unique("field")));
            field.gets(vec![]);
            field
        }

        fn gets(&mut self, events: Vec<Event>) {
            let id = egui::Id::unique("field");
            let mut out = self.ctx.clone().run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                self.too_long.extend(self.pastes.before_field(ui, "s", id, &self.draft, true));
                ui.add(egui::TextEdit::multiline(&mut self.draft).id(id));
            });
            out.textures_delta.clear();
        }

        fn key(&mut self, key: Key) {
            self.gets(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        }

        fn types(&mut self, text: &str) {
            self.gets(vec![Event::Text(text.into())]);
        }

        fn whole(&self) -> String {
            self.pastes.unfold("s", &self.draft)
        }
    }

    fn json(lines: usize) -> String {
        (0..lines).map(|i| format!("  \"이름 {i}\": \"value\",\n")).collect()
    }

    #[test]
    fn a_long_text_becomes_a_sign_and_nothing_is_cut() {
        let mut f = Field::new();
        let long = json(3000);
        assert!(long.chars().count() > 50_000, "more than the field used to take");
        f.types("왜 이래? ");
        f.gets(vec![Event::Paste(long.clone())]);
        assert_eq!(f.draft, "왜 이래? [붙여넣은 글 #1 · 3,000줄]");
        f.types(" 봐 줘");
        assert_eq!(f.whole(), format!("왜 이래? {long} 봐 줘"));
        f.gets(vec![Event::Paste("a".repeat(1234))]);
        assert!(f.draft.ends_with("봐 줘[붙여넣은 글 #2 · 1,234자]") && f.whole().ends_with(&"a".repeat(1234)));
        // Short ones stay as they are.
        let mut f = Field::new();
        f.gets(vec![Event::Paste(json(3))]);
        assert_eq!(f.draft, json(3));
        assert!(!f.pastes.is_in("s", &f.draft));
    }

    #[test]
    fn what_has_no_room_is_handed_back() {
        let mut f = Field::new();
        f.gets(vec![Event::Paste("a".repeat(MOST - 10))]);
        f.gets(vec![Event::Paste("b".repeat(CHARS + 1))]);
        assert_eq!((f.too_long.len(), f.too_long[0].len(), f.whole().len()), (1, CHARS + 1, MOST - 10));
        f.key(Key::Backspace);
        f.gets(vec![Event::Paste("b".repeat(CHARS + 1))]);
        assert_eq!((f.too_long.len(), f.whole().len()), (1, CHARS + 1), "now there is room");
    }

    #[test]
    fn a_sign_is_one_thing_for_the_cursor() {
        let long = json(20);
        let start = || {
            let mut f = Field::new();
            f.types("a");
            f.gets(vec![Event::Paste(long.clone())]);
            f
        };
        let mut f = start();
        f.key(Key::Backspace);
        assert_eq!(f.draft, "a");
        let mut f = start();
        f.key(Key::ArrowLeft);
        f.types("b");
        assert_eq!(f.whole(), format!("ab{long}"));
        f.key(Key::ArrowRight);
        f.types("c");
        assert_eq!(f.whole(), format!("ab{long}c"));
        f.key(Key::ArrowLeft);
        f.key(Key::ArrowLeft);
        f.key(Key::Delete);
        assert_eq!(f.draft, "abc");
        // A click into the middle of it.
        let mut f = start();
        let id = egui::Id::unique("field");
        let mut state = TextEditState::load(&f.ctx, id).unwrap();
        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(CCursor::new(CharIndex(4)))));
        state.store(&f.ctx, id);
        f.types("x");
        assert_eq!(f.whole(), format!("ax{long}"));
    }

    #[test]
    fn a_sign_within_a_pasted_text_is_only_text() {
        let mut p = Pastes::default();
        let one = p.fold("s", "", &json(20), true).unwrap();
        let two = p.fold("s", "", &format!("{one}{}", json(20)), true).unwrap();
        assert_eq!(p.unfold("s", &format!("{two} {one}")), format!("{one}{} {}", json(20), json(20)));
        assert_eq!(p.unfold("other", &one), one);
        assert_eq!(p.fold("s", "", &json(12), false).unwrap(), "[Pasted text #3 · 12 lines]");
    }
}
