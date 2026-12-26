//! Notifications: what they say. How they are sent depends on the system.

pub use crate::os::notify::*;
use crate::services;
use crate::settings::Settings;
use std::path::Path;

/// The person clicked a notification that opens this.
pub fn clicked(path: &str) {
    if path == services::CLAUDE_APP || Path::new(path).is_dir() {
        services::open_project(path, &Settings::load().opener);
    } else if !crate::chat::open(path) && !crate::jump::open(path) && !crate::seen::open(path) && !crate::budget::open(path) && !crate::day::open(path) && !crate::updates::open(path) {
        // Nothing to open, or the folder has gone.
        crate::menubar::show_app();
    }
}

/// Longest body in characters: about two lines of a banner.
const MAX_BODY: usize = 70;

pub struct Note {
    /// A new note replaces an older one with the same id.
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub body: String,
    /// What a click opens: a folder, or a name that one of the parts of DotCrew knows. DotCrew itself if empty.
    pub opens: String,
}

/// The first sentence of an agent's answer, short enough for a banner.
pub fn summary(text: &str) -> String {
    plain_start(text, MAX_BODY)
}

/// The first sentence of an answer as plain text, without Markdown marks.
pub fn plain_start(text: &str, max: usize) -> String {
    let mut in_code = false;
    let mut plain = String::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        // Tables and rules say nothing without their layout.
        if in_code || line.starts_with('|') || (!line.is_empty() && line.chars().all(|c| "-*_=".contains(c))) {
            continue;
        }
        let heading = line.starts_with('#') || (line.len() > 4 && line.starts_with("**") && line.ends_with("**"));
        let mut line = strip_marks(line);
        if line.is_empty() {
            continue;
        }
        // "Cause" above "The file is empty." reads as "Cause: The file is empty."
        if heading && !line.ends_with([':', '.', '!', '?']) {
            line.push(':');
        }
        if !plain.is_empty() {
            plain.push(' ');
        }
        plain.push_str(&line);
        if let Some(end) = sentence_end(&plain) {
            plain.truncate(end);
            break;
        }
    }
    shorten(plain.trim().trim_end_matches(':'), max)
}

/// End of the first sentence that says more than "Done."
fn sentence_end(s: &str) -> Option<usize> {
    let mut chars = s.char_indices().peekable();
    let mut count = 0;
    while let Some((i, c)) = chars.next() {
        count += 1;
        let closes = ".!?。".contains(c) && chars.peek().is_none_or(|(_, n)| n.is_whitespace());
        if closes && count >= 6 {
            return Some(i + c.len_utf8());
        }
    }
    None
}

fn strip_marks(line: &str) -> String {
    let mut s = line.trim_start_matches(['#', '>', ' ']);
    for bullet in ["- [ ] ", "- [x] ", "- ", "* ", "• "] {
        if let Some(rest) = s.strip_prefix(bullet) {
            s = rest;
            break;
        }
    }
    // Links keep their text: [text](address)
    let mut out = String::new();
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let link = rest[open..].find("](").and_then(|mid| {
            let end = rest[open + mid..].find(')')?;
            Some((&rest[open + 1..open + mid], open + mid + end + 1))
        });
        match link {
            Some((label, after)) => {
                out.push_str(&rest[..open]);
                out.push_str(label);
                rest = &rest[after..];
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "").replace("__", "").replace('`', "").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Cut at a space where possible, so no word is broken.
pub fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max - 1).collect();
    let at = cut.rfind(' ').filter(|i| cut[..*i].chars().count() > max / 2).unwrap_or(cut.len());
    format!("{}…", cut[..at].trim_end_matches([' ', ',', '.', ':']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_is_one_plain_sentence() {
        assert_eq!(summary("바로가기 지웠음. 이제 `App` 폴더에는 `DotCrew`만 남았고, 안의 파일 230개는 그대로임."), "바로가기 지웠음.");
        assert_eq!(summary("## 결과\n\n**테스트** 15개 `cargo test` 통과. 끝"), "결과: 테스트 15개 cargo test 통과.");
        assert_eq!(summary("**난롯가 색**"), "난롯가 색");
        assert_eq!(summary("네. 메뉴 막대를 고쳤음. 다음"), "네. 메뉴 막대를 고쳤음.");
        assert_eq!(summary("See [main.rs](src/main.rs:3) v1.2 now. More"), "See main.rs v1.2 now.");
        assert_eq!(summary("| a | b |\n|---|---|\n```bash\nls\n```\n---\n- 항목 하나"), "항목 하나");
        assert_eq!(summary("배열 [0]과 [1"), "배열 [0]과 [1");
        assert_eq!(summary(""), "");
    }

    #[test]
    fn long_text_is_cut_between_words() {
        let s = summary(&"가나다라 ".repeat(40));
        assert!(s.chars().count() <= MAX_BODY && s.ends_with("라…"), "{s}");
        assert_eq!(shorten(&"가".repeat(100), 10), format!("{}…", "가".repeat(9)));
    }
}
