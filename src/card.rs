//! What stands on the card of the menu bar item, or in the menu of the Windows icon.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Turn,
    Failed,
    Working,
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
