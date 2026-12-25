//! What stands on the card of the menu bar item or of the Windows icon, and where.

use crate::crew::Pose;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Turn,
    Failed,
    Working,
    /// The answer is there.
    Done,
    Sleeping,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Gauge {
    pub agent: &'static str,
    pub window: String,
    pub percent: u8,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Part {
    /// A session. The first line is the largest.
    Card { figure: u32, tone: Tone, lines: Vec<String>, side: String },
    /// What would be allowed, word for word, in lines that fit. Belongs to the card above it.
    Quote { lines: Vec<String> },
    /// Which of several questions this is, as one pixel for each, and a word about it.
    Steps { at: usize, of: usize, text: String },
    /// The two answers to it, in one line. `Deny` also goes back to the question before.
    Deny { text: String },
    /// Also goes on to the next question. Without an answer it is not `ready`.
    Allow { text: String, ready: bool },
    /// One of the answers to a question, and what Claude says about it. With a box where there can be `many`.
    Pick { text: String, more: String, many: bool, on: bool },
    /// Goes to the window, where there is more room. Next to `Deny`, if that stands before it.
    Look { text: String },
    /// A line that does something, such as "3 more".
    Line { text: String },
    /// Nothing to click.
    Note { text: String },
    Limits(Vec<Gauge>),
    Open { text: String },
    Quit { text: String },
}

/// A part and the name of what a click on it does.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    pub id: String,
    pub part: Part,
}

/// What the key that works everywhere does.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Press {
    /// Open the card, with this entry marked.
    Open(Option<String>),
    /// Go where this entry goes.
    Go(String),
    Close,
}

/// First it opens the card, then it goes to whoever waits. They stand at the top. It never answers a question.
pub fn press(entries: &[Entry], is_open: bool) -> Press {
    let first = entries.first().filter(|e| !e.id.is_empty() && matches!(e.part, Part::Card { tone: Tone::Turn | Tone::Failed, .. }));
    match (is_open, first.map(|e| e.id.clone())) {
        (false, first) => Press::Open(first),
        (true, Some(id)) => Press::Go(id),
        (true, None) => Press::Close,
    }
}

/// What a screen reader says.
pub fn spoken(part: &Part) -> String {
    match part {
        Part::Card { lines, side, .. } => format!("{}, {side}", lines.join(", ")),
        Part::Limits(g) => g.iter().map(|g| format!("{} {} {}%", g.agent, g.window, g.percent)).collect::<Vec<_>>().join(", "),
        Part::Quote { lines } => lines.join("\n"),
        Part::Steps { at, of, text } => format!("{} / {of}, {text}", at + 1),
        Part::Deny { text } | Part::Allow { text, .. } | Part::Look { text } => text.clone(),
        Part::Pick { text, more, on, .. } => {
            let mark = if *on { "✓ " } else { "" };
            if more.is_empty() { format!("{mark}{text}") } else { format!("{mark}{text}, {more}") }
        }
        Part::Line { text } | Part::Note { text } | Part::Open { text } | Part::Quit { text } => text.clone(),
    }
}

/// Measures and colors, the same on every system.
pub const WIDTH: f64 = 340.0;
pub const EDGE: f64 = 10.0;
pub const INNER: f64 = 10.0;
pub const GAP: f64 = 6.0;
pub const FIGURE: f64 = 30.0;
pub const LINE: f64 = 17.0;
pub const RULE: f64 = 7.0;
/// The box of an answer where more than one can be picked, and one pixel of the steps.
pub const BOX: f64 = 11.0;
pub const STEP: f64 = 7.0;
/// One line of a quote, and the size of its letters.
pub const QUOTE_LINE: f64 = 15.0;
pub const QUOTE_SIZE: f64 = 11.0;
/// Everything below a card starts where its words start.
pub const INDENT: f64 = INNER + FIGURE + 10.0;
/// The height of the last line, with "open" and "quit".
pub const LAST: f64 = 32.0;
/// Pixels of a gauge.
pub const CELLS: usize = 10;

pub const BG: u32 = 0x271A18;
pub const BORDER: u32 = 0x4F382F;
pub const CARD: u32 = 0x33231F;
pub const CARD_HOT: u32 = 0x48322B;
pub const TEXT: u32 = 0xFFEFD8;
pub const DIM: u32 = 0xD6BFAC;
pub const FAINT: u32 = 0xB0968A;
pub const TRACK: u32 = 0x48322B;

/// The answer that lets the agent go on, and the text on it.
pub const GOLD: u32 = 0xFFD48A;
pub const ON_GOLD: u32 = 0x2A1408;

/// Behind the time that an agent has been waiting, and the text on it. Nothing else has this color.
pub const FIRE: u32 = 0xFF5A3C;
pub const ON_FIRE: u32 = 0x2A1408;

/// The colors of the title and of the state. What a session does shows in its figure and its words.
pub fn inks(tone: Tone) -> (u32, u32) {
    match tone {
        Tone::Turn => (TEXT, ON_FIRE),
        Tone::Failed | Tone::Working | Tone::Done => (TEXT, DIM),
        Tone::Sleeping => (DIM, FAINT),
    }
}

pub fn pose(tone: Tone) -> Pose {
    match tone {
        Tone::Turn => Pose::Wave,
        Tone::Failed => Pose::Down,
        Tone::Working | Tone::Done => Pose::Sit,
        Tone::Sleeping => Pose::Sleep,
    }
}

pub fn gauge_color(percent: u8) -> u32 {
    match percent {
        90.. => 0xFF9BA6,
        70.. => 0xFFC27A,
        _ => 0xFFD48A,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

fn height(part: &Part) -> f64 {
    match part {
        Part::Card { lines, .. } => 12.0 + LINE * lines.len().max(2) as f64,
        Part::Quote { lines } => 12.0 + QUOTE_LINE * lines.len() as f64,
        Part::Steps { .. } => 16.0,
        Part::Deny { .. } | Part::Allow { .. } | Part::Look { .. } => 28.0,
        Part::Pick { more, .. } => if more.is_empty() { 28.0 } else { 42.0 },
        Part::Line { .. } | Part::Note { .. } => 30.0,
        Part::Limits(g) => 14.0 + gauge_top(g, g.len() - 1) + 20.0,
        Part::Open { .. } | Part::Quit { .. } => LAST,
    }
}

/// A little room between the agents.
pub fn gauge_top(g: &[Gauge], i: usize) -> f64 {
    let agents = (1..=i).filter(|k| g[*k].agent != g[k - 1].agent).count();
    20.0 * i as f64 + 6.0 * agents as f64
}

/// Where everything goes, from the top, and how high the whole is.
pub fn layout(entries: &[Entry]) -> (Vec<Area>, f64) {
    let inner = WIDTH - 2.0 * EDGE;
    let mut y = EDGE;
    let mut last = 0.0;
    let mut out = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        let h = height(&e.part);
        let beside = i > 0 && matches!(entries[i - 1].part, Part::Deny { .. });
        let (x, w) = match e.part {
            Part::Allow { .. } | Part::Look { .. } if beside => {
                y = last;
                let w = (inner - INDENT - INNER - GAP) / 2.0;
                (INDENT + w + GAP, w)
            }
            Part::Quote { .. } | Part::Look { .. } | Part::Pick { .. } | Part::Steps { .. } | Part::Allow { .. } => (INDENT, inner - INDENT - INNER),
            Part::Deny { .. } => (INDENT, (inner - INDENT - INNER - GAP) / 2.0),
            // The last two share a line, below a thin rule.
            Part::Open { .. } => {
                y += RULE;
                (0.0, inner * 0.7)
            }
            Part::Quit { .. } => {
                y = last;
                (inner * 0.7, inner * 0.3)
            }
            _ => (0.0, inner),
        };
        out.push(Area { x: EDGE + x, y, w, h });
        last = y;
        y += h + GAP;
    }
    (out, y - GAP + EDGE)
}

/// Whether a click could now hit something else than a moment ago.
pub fn has_moved(before: &[Entry], after: &[Entry]) -> bool {
    let places = |e: &[Entry]| e.iter().map(|e| e.id.clone()).zip(layout(e).0).collect::<Vec<_>>();
    places(before) != places(after)
}

/// The next or the last entry that can be chosen, for the arrow keys.
pub fn step(entries: &[Entry], now: Option<&str>, by: isize) -> Option<String> {
    let ids: Vec<&str> = entries.iter().map(|e| e.id.as_str()).filter(|i| !i.is_empty()).collect();
    let next = match now.and_then(|h| ids.iter().position(|i| *i == h)) {
        Some(i) => (i as isize + by).rem_euclid(ids.len() as isize) as usize,
        None if by > 0 => 0,
        None => ids.len().checked_sub(1)?,
    };
    ids.get(next).map(|i| i.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, part: Part) -> Entry {
        Entry { id: id.into(), part }
    }

    #[test]
    fn parts_stand_below_each_other() {
        let card = |n: usize| entry("x", Part::Card { figure: 1, tone: Tone::Working, lines: vec!["a".into(); n], side: String::new() });
        let (r, high) = layout(&[card(1), card(3), entry("o", Part::Open { text: "o".into() }), entry("q", Part::Quit { text: "q".into() })]);
        assert_eq!((r[0].h, r[1].h), (46.0, 63.0), "one line takes the room of two");
        assert_eq!(r[1].y, EDGE + 46.0 + GAP);
        assert_eq!(r[2].y, r[1].y + 63.0 + GAP + RULE);
        assert_eq!(r[2].y, r[3].y, "open and quit share a line");
        assert_eq!(r[2].x + r[2].w, r[3].x);
        assert_eq!(high, r[3].y + LAST + EDGE);
    }

    #[test]
    fn the_key_opens_the_card_and_then_goes_to_whoever_waits() {
        let card = |id: &str, tone| entry(id, Part::Card { figure: 1, tone, lines: vec!["a".into()], side: String::new() });
        let allow = || entry("allow:1", Part::Allow { text: "y".into(), ready: true });
        let waits = [card("go:1", Tone::Turn), allow(), card("go:2", Tone::Working)];
        assert_eq!(press(&waits, false), Press::Open(Some("go:1".into())));
        assert_eq!(press(&waits, true), Press::Go("go:1".into()));
        for nobody in [vec![card("go:2", Tone::Working)], vec![allow()], vec![]] {
            assert_eq!((press(&nobody, false), press(&nobody, true)), (Press::Open(None), Press::Close));
        }
    }

    #[test]
    fn the_answers_stand_below_their_question() {
        let turn = |side: &str| entry("p", Part::Card { figure: 1, tone: Tone::Turn, lines: vec!["a".into(), "b".into()], side: side.into() });
        let ask = |side: &str| vec![turn(side), entry("", Part::Quote { lines: vec!["ls".into(), "x".into()] }), entry("deny:1", Part::Deny { text: "n".into() }), entry("allow:1", Part::Allow { text: "y".into(), ready: true }), entry("o", Part::Open { text: "o".into() }), entry("q", Part::Quit { text: "q".into() })];
        let (r, _) = layout(&ask("1"));
        assert_eq!((r[1].y, r[1].h), (r[0].y + r[0].h + GAP, 42.0));
        assert_eq!((r[2].y, r[2].x), (r[3].y, r[1].x));
        assert!(r[2].x + r[2].w < r[3].x && (r[3].x + r[3].w - r[1].x - r[1].w).abs() < 0.01);
        assert_eq!(r[4].y, r[3].y + r[3].h + GAP + RULE);
        assert!(!has_moved(&ask("1"), &ask("2")), "only the time is another");
        let (alone, _) = layout(&[turn("1"), ask("1").remove(3), entry("w", Part::Look { text: "w".into() })]);
        assert!(alone[1].w == r[1].w && alone[2].w == r[1].w && alone[2].y > alone[1].y, "without the first one each has a line of its own");
        assert!(has_moved(&ask("1"), &ask("1")[1..]) && has_moved(&ask("1"), &[&[turn("1")], &ask("1")[..]].concat()));
    }

    #[test]
    fn the_keys_go_around_and_skip_notes() {
        let all = [entry("", Part::Note { text: "n".into() }), entry("o", Part::Open { text: "o".into() }), entry("q", Part::Quit { text: "q".into() })];
        let go = |now, by| step(&all, now, by);
        assert_eq!((go(None, 1).as_deref(), go(None, -1).as_deref()), (Some("o"), Some("q")));
        assert_eq!((go(Some("q"), 1).as_deref(), go(Some("o"), -1).as_deref()), (Some("o"), Some("q")));
        assert_eq!((step(&all[..1], None, 1), step(&[], None, -1)), (None, None));
    }
}
