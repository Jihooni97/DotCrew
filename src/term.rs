//! A terminal of our own beside a chat: the person's shell in the folder of the project. The emulation is that of
//! Alacritty; here are the keys, the colours, the links and what the window needs to draw it.

use crate::settings::Lang;
use crate::theme::{hues, rgb};
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Osc52, Term, TermMode};
use alacritty_terminal::tty;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Rgb};
use egui::{Color32, Key, Modifiers};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Lines above the window that are kept.
const KEPT: usize = 5000;
/// Lines from the end in which addresses are looked for.
const LOOKED_AT: i32 = 400;

/// How many letters fit, and how large one is on the screen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Size {
    pub columns: usize,
    pub lines: usize,
    pub cell: (u16, u16),
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.lines
    }
    fn screen_lines(&self) -> usize {
        self.lines
    }
    fn columns(&self) -> usize {
        self.columns
    }
}

impl Size {
    fn window(&self) -> WindowSize {
        WindowSize { num_lines: self.lines as u16, num_cols: self.columns as u16, cell_width: self.cell.0, cell_height: self.cell.1 }
    }
}

/// What the terminal tells us, on a thread of its own.
struct Heard {
    ctx: egui::Context,
    to: OnceLock<EventLoopSender>,
    size: Mutex<Size>,
    /// Somebody can see it. Otherwise new text does not wake up the window.
    seen: AtomicBool,
    ended: AtomicBool,
    /// What would go to the shell of a sample.
    #[cfg(test)]
    said: Mutex<Vec<u8>>,
}

impl Heard {
    fn new(ctx: egui::Context, size: Size) -> Arc<Heard> {
        Arc::new(Heard {
            ctx,
            to: OnceLock::new(),
            size: Mutex::new(size),
            seen: AtomicBool::new(true),
            ended: AtomicBool::new(false),
            #[cfg(test)]
            said: Default::default(),
        })
    }
}

#[derive(Clone)]
struct Ears(Arc<Heard>);

impl Ears {
    fn say(&self, bytes: Vec<u8>) {
        #[cfg(test)]
        self.0.said.lock().unwrap().extend(&bytes);
        if let Some(to) = self.0.to.get() {
            let _ = to.send(Msg::Input(bytes.into()));
        }
    }
}

impl EventListener for Ears {
    // The terminal is locked while it calls this.
    fn send_event(&self, event: Event) {
        match event {
            Event::PtyWrite(text) => self.say(text.into_bytes()),
            // Programs ask for the background to choose colours that can be read on it.
            Event::ColorRequest(index, words) => {
                if let Some(c) = named(index) {
                    self.say(words(Rgb { r: c.r(), g: c.g(), b: c.b() }).into_bytes());
                }
            }
            Event::TextAreaSizeRequest(words) => {
                let size = self.0.size.lock().unwrap().window();
                self.say(words(size).into_bytes());
            }
            Event::Wakeup => {
                if self.0.seen.load(Ordering::Relaxed) {
                    self.0.ctx.request_repaint();
                }
            }
            Event::Exit | Event::ChildExit(_) => {
                self.0.ended.store(true, Ordering::Relaxed);
                self.0.ctx.request_repaint();
            }
            // Text of a program never gets into the clipboard, and the clipboard never into a program.
            _ => {}
        }
    }
}

pub struct Shell {
    term: Arc<FairMutex<Term<Ears>>>,
    heard: Arc<Heard>,
    /// The process of the shell.
    pub pid: u32,
    /// Our end of the line, to ask who is at the other.
    #[cfg(unix)]
    line: Option<std::fs::File>,
    /// A shell inside of a Linux, of which Windows does not see what it does.
    #[cfg_attr(unix, allow(dead_code))]
    is_inside: bool,
}

/// One place on the screen, ready to be drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cell {
    pub c: char,
    pub fg: Color32,
    pub bg: Option<Color32>,
    pub bold: bool,
    pub italic: bool,
    pub under: bool,
    pub through: bool,
    pub wide: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cursor {
    Block,
    Line,
    Under,
}

/// What is on the screen now.
pub struct View {
    pub rows: Vec<Vec<Cell>>,
    /// Row, column, shape and whether it stands on a wide letter.
    pub cursor: Option<(usize, usize, Cursor, bool)>,
    /// Lines above it, and how many of them the person has gone up.
    pub above: usize,
    pub up: usize,
}

/// A text that leads somewhere, and the places it takes on the screen.
#[derive(Clone, PartialEq, Debug)]
pub struct Link {
    pub url: String,
    pub cells: Vec<(usize, usize)>,
}

fn config() -> Config {
    Config { scrolling_history: KEPT, osc52: Osc52::Disabled, ..Default::default() }
}

/// The shell of the person, as a terminal starts it.
#[cfg(unix)]
fn shell(folder: &str, first: Option<&str>) -> (tty::Shell, Option<PathBuf>, bool) {
    let own = std::env::var("SHELL").ok().map(PathBuf::from).filter(|s| s.is_absolute() && s.exists());
    let own: String = own.map_or_else(|| "/bin/zsh".into(), |s| s.to_string_lossy().into());
    let mut args = vec!["-l".to_string()];
    if let Some(first) = first {
        args.extend(["-i".into(), "-c".into(), format!("{first}; exec {} -l", crate::services::quoted(&own))]);
    }
    (tty::Shell::new(own, args), Some(folder_or_home(folder)), false)
}

#[cfg(windows)]
fn shell(folder: &str, first: Option<&str>) -> (tty::Shell, Option<PathBuf>, bool) {
    if let Some((distro, path)) = crate::wsl::place_of(folder) {
        return (tty::Shell::new("wsl.exe".into(), vec!["-d".into(), distro, "--cd".into(), path]), None, true);
    }
    let mut args = vec!["-NoLogo".to_string()];
    if let Some(first) = first {
        // PowerShell would take claude.ps1, which it does not run as Windows comes. The one for cmd always runs.
        args.extend(["-NoExit".into(), "-Command".into(), format!("cmd /c {first}")]);
    }
    (tty::Shell::new("powershell.exe".into(), args), Some(folder_or_home(folder)), false)
}

/// The folder of a project can be gone, and the Claude app has none.
fn folder_or_home(folder: &str) -> PathBuf {
    let folder = PathBuf::from(folder);
    if folder.is_absolute() && folder.is_dir() { folder } else { dirs::home_dir().unwrap_or(folder) }
}

impl Shell {
    /// `first` runs before the person can type. Afterwards the shell is there as always.
    pub fn start(folder: &str, first: Option<&str>, size: Size, lang: Lang, ctx: egui::Context) -> std::io::Result<Shell> {
        let (shell, working_directory, is_inside) = shell(folder, first);
        let mut env: std::collections::HashMap<String, String> = [("TERM", "xterm-256color"), ("COLORTERM", "truecolor"), ("TERM_PROGRAM", "DotCrew"), ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"))]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into();
        // Started from the Dock there is no language, and a shell then takes Hangul for loose bytes.
        if cfg!(unix) && ["LC_ALL", "LC_CTYPE", "LANG"].iter().all(|k| std::env::var_os(k).is_none()) {
            env.insert("LANG".into(), if lang == Lang::Ko { "ko_KR.UTF-8" } else { "en_US.UTF-8" }.into());
        }
        let options = tty::Options {
            shell: Some(shell),
            working_directory,
            drain_on_exit: true,
            env,
            #[cfg(windows)]
            escape_args: true,
        };
        let pty = tty::new(&options, size.window(), 0)?;
        #[cfg(unix)]
        let (pid, line) = (pty.child().id(), pty.file().try_clone().ok());
        #[cfg(windows)]
        let pid = pty.child_watcher().pid().map_or(0, |p| p.get());
        let heard = Heard::new(ctx, size);
        let term = Arc::new(FairMutex::new(Term::new(config(), &size, Ears(heard.clone()))));
        let events = EventLoop::new(term.clone(), Ears(heard.clone()), pty, true, false)?;
        let _ = heard.to.set(events.channel());
        events.spawn();
        let shell = Shell {
            term,
            heard,
            pid,
            #[cfg(unix)]
            line,
            is_inside,
        };
        if let Some(first) = first.filter(|_| is_inside) {
            shell.say(format!("{first}\r"));
        }
        Ok(shell)
    }

    /// Nothing runs in it: this text is on the screen.
    #[cfg(any(test, debug_assertions))]
    pub fn sample(text: &str, size: Size, ctx: egui::Context) -> Shell {
        let heard = Heard::new(ctx, size);
        let mut term = Term::new(config(), &size, Ears(heard.clone()));
        let mut parser: alacritty_terminal::vte::ansi::Processor = Default::default();
        parser.advance(&mut term, text.as_bytes());
        Shell {
            term: Arc::new(FairMutex::new(term)),
            heard,
            pid: 0,
            #[cfg(unix)]
            line: None,
            is_inside: false,
        }
    }

    pub fn has_ended(&self) -> bool {
        self.heard.ended.load(Ordering::Relaxed)
    }

    pub fn show(&self, seen: bool) {
        self.heard.seen.store(seen, Ordering::Relaxed);
    }

    /// Whether something other than the shell itself runs in it.
    #[cfg(unix)]
    pub fn is_busy(&self) -> bool {
        use std::os::fd::AsRawFd;
        // SAFETY: a plain question about a file that is open.
        let front = self.line.as_ref().map(|l| unsafe { libc::tcgetpgrp(l.as_raw_fd()) });
        !self.has_ended() && front.is_some_and(|f| f > 0 && f as u32 != self.pid)
    }

    #[cfg(windows)]
    pub fn is_busy(&self) -> bool {
        !self.has_ended() && (self.is_inside || !crate::services::children(self.pid).is_empty())
    }

    pub fn say(&self, bytes: impl Into<Vec<u8>>) {
        Ears(self.heard.clone()).say(bytes.into());
    }

    /// What the person types: it stands at the end, so the end comes back to the screen.
    pub fn type_in(&self, bytes: impl Into<Vec<u8>>) {
        {
            let mut term = self.term.lock();
            term.selection = None;
            term.scroll_display(Scroll::Bottom);
        }
        self.say(bytes);
    }

    pub fn mode(&self) -> TermMode {
        *self.term.lock().mode()
    }

    pub fn paste(&self, text: &str) {
        let bytes = pasted(text, self.mode().contains(TermMode::BRACKETED_PASTE));
        self.type_in(bytes);
    }

    pub fn resize(&self, size: Size) {
        let mut now = self.heard.size.lock().unwrap();
        if *now == size {
            return;
        }
        *now = size;
        drop(now);
        self.term.lock().resize(size);
        if let Some(to) = self.heard.to.get() {
            let _ = to.send(Msg::Resize(size.window()));
        }
    }

    pub fn scroll(&self, lines: i32) {
        self.term.lock().scroll_display(Scroll::Delta(lines));
    }

    pub fn page(&self, up: bool) {
        self.term.lock().scroll_display(if up { Scroll::PageUp } else { Scroll::PageDown });
    }

    /// Takes away everything above the line with the cursor, as other terminals do with the same keys.
    pub fn clear(&self) {
        self.term.lock().grid_mut().clear_history();
        self.type_in(*b"\x0c");
    }

    /// The place in the text that stands at this row and column of the screen.
    fn point(term: &Term<Ears>, row: usize, column: usize) -> Point {
        Point::new(Line(row as i32 - term.grid().display_offset() as i32), Column(column.min(term.columns() - 1)))
    }

    /// Begins to mark text: letters, with two clicks words, with three lines.
    pub fn mark(&self, row: usize, column: usize, right: bool, clicks: u32) {
        let mut term = self.term.lock();
        let kind = match clicks {
            0 | 1 => SelectionType::Simple,
            2 => SelectionType::Semantic,
            _ => SelectionType::Lines,
        };
        let at = Shell::point(&term, row, column);
        term.selection = Some(Selection::new(kind, at, if right { Side::Right } else { Side::Left }));
    }

    pub fn mark_to(&self, row: usize, column: usize, right: bool) {
        let mut term = self.term.lock();
        let at = Shell::point(&term, row, column);
        if let Some(s) = &mut term.selection {
            s.update(at, if right { Side::Right } else { Side::Left });
        }
    }

    pub fn unmark(&self) {
        self.term.lock().selection = None;
    }

    pub fn marked(&self) -> Option<String> {
        self.term.lock().selection_to_string().filter(|t| !t.is_empty())
    }

    pub fn view(&self) -> View {
        let term = self.term.lock();
        let content = term.renderable_content();
        let up = content.display_offset;
        let mut rows = vec![Vec::with_capacity(term.columns()); term.screen_lines()];
        let mut last = None;
        for at in content.display_iter {
            let row = (at.point.line.0 + up as i32) as usize;
            let Some(line) = rows.get_mut(row) else { continue };
            let cell = at.cell;
            let look = (cell.fg, cell.bg, cell.flags);
            // Neighbours mostly look the same.
            let (fg, bg) = match last {
                Some((l, colors)) if l == look => colors,
                _ => {
                    let colors = colors(cell.fg, cell.bg, cell.flags, |i| content.colors[i]);
                    last = Some((look, colors));
                    colors
                }
            };
            let is_marked = content.selection.is_some_and(|s| s.contains(at.point));
            let hidden = cell.flags.intersects(Flags::HIDDEN | Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER);
            line.push(Cell {
                c: if hidden || cell.c.is_control() { ' ' } else { cell.c },
                fg: if is_marked { hues().text } else { fg },
                bg: if is_marked { Some(hues().selected) } else { bg },
                bold: cell.flags.contains(Flags::BOLD),
                italic: cell.flags.contains(Flags::ITALIC),
                under: cell.flags.intersects(Flags::ALL_UNDERLINES),
                through: cell.flags.contains(Flags::STRIKEOUT),
                wide: cell.flags.contains(Flags::WIDE_CHAR),
            });
        }
        let row = content.cursor.point.line.0 + up as i32;
        let shape = match content.cursor.shape {
            CursorShape::Hidden => None,
            CursorShape::Beam => Some(Cursor::Line),
            CursorShape::Underline => Some(Cursor::Under),
            _ => Some(Cursor::Block),
        };
        let cursor = shape.filter(|_| row >= 0 && (row as usize) < rows.len()).map(|shape| {
            let (row, column) = (row as usize, content.cursor.point.column.0);
            (row, column, shape, rows[row].get(column).is_some_and(|c| c.wide))
        });
        View { rows, cursor, above: term.history_size(), up }
    }

    /// The link at this place of the screen, also when it goes over several lines.
    pub fn link_at(&self, row: usize, column: usize) -> Option<Link> {
        let term = self.term.lock();
        let at = Shell::point(&term, row, column);
        let up = term.grid().display_offset() as i32;
        let cell = &term.grid()[at];
        if let Some(link) = cell.hyperlink().filter(|l| crate::web::is_web(l.uri())) {
            let same = |c: usize| term.grid()[Point::new(at.line, Column(c))].hyperlink().is_some_and(|l| l == link);
            return Some(Link { url: link.uri().into(), cells: (0..term.columns()).filter(|c| same(*c)).map(|c| (row, c)).collect() });
        }
        let wraps = |line: i32| term.grid()[Point::new(Line(line), Column(term.columns() - 1))].flags.contains(Flags::WRAPLINE);
        let (mut first, mut last) = (at.line.0, at.line.0);
        while first > term.topmost_line().0 && at.line.0 - first < 20 && wraps(first - 1) {
            first -= 1;
        }
        while last < term.bottommost_line().0 && last - at.line.0 < 20 && wraps(last) {
            last += 1;
        }
        let places: Vec<(char, i32, usize)> = (first..=last).flat_map(|l| (0..term.columns()).map(move |c| (l, c))).map(|(l, c)| (term.grid()[Point::new(Line(l), Column(c))].c, l, c)).collect();
        let text: Vec<char> = places.iter().map(|p| p.0).collect();
        let here = places.iter().position(|p| (p.1, p.2) == (at.line.0, at.column.0))?;
        let found = links(&text).into_iter().find(|r| r.contains(&here))?;
        let cells = places[found.clone()].iter().filter(|p| p.1 + up >= 0).map(|p| ((p.1 + up) as usize, p.2)).collect();
        Some(Link { url: text[found].iter().collect(), cells })
    }

    /// Addresses on this computer that a program has written here, the newest first.
    pub fn addresses(&self) -> Vec<String> {
        let term = self.term.lock();
        let last = term.bottommost_line();
        let first = Line((last.0 - LOOKED_AT).max(term.topmost_line().0));
        let text: Vec<char> = term.bounds_to_string(Point::new(first, Column(0)), Point::new(last, term.last_column())).chars().collect();
        drop(term);
        let mut out: Vec<String> = Vec::new();
        for found in links(&text).into_iter().rev() {
            let url: String = text[found].iter().collect();
            if crate::web::is_here(&url) && !out.contains(&url) {
                out.push(url);
            }
        }
        out
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        // The thread ends, and with it the line. The shell hears that nobody is there any more.
        if let Some(to) = self.heard.to.get() {
            let _ = to.send(Msg::Shutdown);
        }
    }
}

/// Where web addresses stand in a text.
fn links(text: &[char]) -> Vec<std::ops::Range<usize>> {
    let begins = |at: usize, with: &str| with.chars().enumerate().all(|(i, c)| text.get(at + i).is_some_and(|t| t.eq_ignore_ascii_case(&c)));
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let start = ["https://", "http://"].into_iter().find(|s| begins(at, s));
        let Some(start) = start.filter(|_| at == 0 || !text[at - 1].is_alphanumeric()) else {
            at += 1;
            continue;
        };
        let rest = &text[at..];
        // An address in a program's text has no other letters than these.
        let mut end = rest.iter().position(|c| !c.is_ascii_graphic() || "\"'<>`{}|\\^".contains(*c)).unwrap_or(rest.len());
        // The end of a sentence does not belong to it, and neither does a bracket around it.
        while end > 0 && (".,;:!?".contains(rest[end - 1]) || [('(', ')'), ('[', ']')].iter().any(|(open, close)| rest[end - 1] == *close && count(&rest[..end], *open) < count(&rest[..end], *close))) {
            end -= 1;
        }
        if end > start.len() {
            out.push(at..at + end);
        }
        at += end.max(1);
    }
    out
}

fn count(text: &[char], c: char) -> usize {
    text.iter().filter(|t| **t == c).count()
}

/// Text from the clipboard as a terminal takes it. It can hold no command to end the paste.
fn pasted(text: &str, bracketed: bool) -> Vec<u8> {
    let text: String = text.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
    let text = text.replace('\n', "\r");
    if bracketed { format!("\x1b[200~{text}\x1b[201~").into_bytes() } else { text.into_bytes() }
}

/// What a key sends. `None` for those that come as text, and for shortcuts of the app.
pub fn key_bytes(key: Key, m: Modifiers, mode: TermMode) -> Option<Vec<u8>> {
    let mac = cfg!(target_os = "macos");
    // Shift, Alt and Control as one number.
    let held = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.ctrl as u8;
    let cursor = |end: char| match held {
        1 if mode.contains(TermMode::APP_CURSOR) => format!("\x1bO{end}"),
        1 => format!("\x1b[{end}"),
        _ => format!("\x1b[1;{held}{end}"),
    };
    let tilde = |n: u8| if held == 1 { format!("\x1b[{n}~") } else { format!("\x1b[{n};{held}~") };
    if mac && m.mac_cmd {
        // To the ends of the line, and all of it away.
        return Some(match key {
            Key::ArrowLeft => vec![1],
            Key::ArrowRight => vec![5],
            Key::Backspace => vec![21],
            _ => return None,
        });
    }
    let text = match key {
        // Agents begin a new line with this.
        Key::Enter if m.shift || m.alt => "\x1b\r".into(),
        Key::Enter => "\r".into(),
        Key::Tab if m.shift => "\x1b[Z".into(),
        Key::Tab => "\t".into(),
        Key::Escape => "\x1b".into(),
        Key::Backspace if m.alt => "\x1b\x7f".into(),
        Key::Backspace if m.ctrl => "\x08".into(),
        Key::Backspace => "\x7f".into(),
        // A word further.
        Key::ArrowLeft if mac && m.alt => "\x1bb".into(),
        Key::ArrowRight if mac && m.alt => "\x1bf".into(),
        Key::ArrowUp => cursor('A'),
        Key::ArrowDown => cursor('B'),
        Key::ArrowRight => cursor('C'),
        Key::ArrowLeft => cursor('D'),
        Key::Home => cursor('H'),
        Key::End => cursor('F'),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::F1 => "\x1bOP".into(),
        Key::F2 => "\x1bOQ".into(),
        Key::F3 => "\x1bOR".into(),
        Key::F4 => "\x1bOS".into(),
        Key::F5 => tilde(15),
        Key::F6 => tilde(17),
        Key::F7 => tilde(18),
        Key::F8 => tilde(19),
        Key::F9 => tilde(20),
        Key::F10 => tilde(21),
        Key::F11 => tilde(23),
        Key::F12 => tilde(24),
        // With Alt as well it is a letter of some keyboards.
        _ if m.ctrl && !m.alt => return control(key).map(|b| vec![b]),
        _ => return None,
    };
    Some(text.into_bytes())
}

fn control(key: Key) -> Option<u8> {
    Some(match key {
        Key::Space | Key::Num2 => 0,
        Key::OpenBracket => 27,
        Key::Backslash => 28,
        Key::CloseBracket => 29,
        Key::Num6 => 30,
        Key::Minus | Key::Slash => 31,
        _ => match key.name().as_bytes() {
            [c] if c.is_ascii_uppercase() => c - b'A' + 1,
            _ => return None,
        },
    })
}

/// A click, a turn of the wheel or a pull, for programs that want to know. `button` as they count: 0 left, 1 middle,
/// 2 right, 32 more while it is pulled, 64 and 65 for the wheel.
pub fn mouse_bytes(button: u8, row: usize, column: usize, pressed: bool, m: Modifiers, mode: TermMode) -> Option<Vec<u8>> {
    let button = button + 8 * m.alt as u8 + 16 * m.ctrl as u8;
    if mode.contains(TermMode::SGR_MOUSE) {
        return Some(format!("\x1b[<{button};{};{}{}", column + 1, row + 1, if pressed { 'M' } else { 'm' }).into_bytes());
    }
    // The old way has one byte for each number.
    let place = |n: usize| u8::try_from(n + 33).ok();
    Some(vec![0x1b, b'[', b'M', if pressed { button + 32 } else { 35 }, place(column)?, place(row)?])
}

/// The sixteen colours of programs, for dark and for light ground.
const DARK: [u32; 16] = [
    0x45413C, 0xFF8F86, 0xA9D99B, 0xF2C86B, 0x8FB8FF, 0xDDA6F0, 0x84D6D2, 0xD9D4CA, 0x9C958A, 0xFFB3AB, 0xC6EDB9, 0xFFDD8F, 0xB3CEFF, 0xEBC6F8, 0xAEE9E6, 0xFFFFFF,
];
const LIGHT: [u32; 16] = [
    0x23211C, 0xB0223A, 0x2B651A, 0x7A5300, 0x1F4FB8, 0x84309A, 0x0B6068, 0x615D53, 0x6B675D, 0xA01C32, 0x235614, 0x694700, 0x1A439E, 0x722885, 0x08525A, 0x23211C,
];

/// Colour number 0 to 255, and the ones for text, ground and cursor.
fn named(index: usize) -> Option<Color32> {
    let sixteen = if crate::theme::is_dark() { &DARK } else { &LIGHT };
    Some(match index {
        0..16 => rgb(sixteen[index]),
        16..232 => {
            let part = |n: usize| if n == 0 { 0 } else { 55 + 40 * n as u8 };
            let i = index - 16;
            Color32::from_rgb(part(i / 36), part(i / 6 % 6), part(i % 6))
        }
        232..256 => Color32::from_gray(8 + 10 * (index - 232) as u8),
        256 | 267 => hues().text,
        257 => hues().code,
        258 => hues().accent,
        // The quiet ones.
        259..267 => rgb(sixteen[index - 259]),
        268 => hues().dim,
        _ => return None,
    })
}

fn colors(fg: Color, bg: Color, flags: Flags, set: impl Fn(usize) -> Option<Rgb>) -> (Color32, Option<Color32>) {
    let real = |c: Color| match c {
        Color::Spec(c) => Color32::from_rgb(c.r, c.g, c.b),
        Color::Named(n) => set(n as usize).map(|c| Color32::from_rgb(c.r, c.g, c.b)).or_else(|| named(n as usize)).unwrap_or(hues().text),
        Color::Indexed(i) => set(i as usize).map(|c| Color32::from_rgb(c.r, c.g, c.b)).or_else(|| named(i as usize)).unwrap_or(hues().text),
    };
    let is_ground = bg == Color::Named(NamedColor::Background);
    let (mut front, mut back) = (real(fg), if is_ground { hues().code } else { real(bg) });
    let mut own = !is_ground;
    if flags.contains(Flags::INVERSE) {
        std::mem::swap(&mut front, &mut back);
        own = true;
    }
    if flags.contains(Flags::DIM) {
        front = front.lerp_to_gamma(back, 0.3);
    }
    (front, own.then_some(back))
}

/// Many programs choose colours for a black window. On this ground they get lighter or darker until they can be read.
pub fn readable(front: Color32, back: Color32) -> Color32 {
    const ENOUGH: f32 = 4.5;
    if crate::theme::contrast(front, back) >= ENOUGH {
        return front;
    }
    let to = if crate::theme::contrast(Color32::WHITE, back) > crate::theme::contrast(Color32::BLACK, back) { Color32::WHITE } else { Color32::BLACK };
    (1..=10).map(|i| front.lerp_to_gamma(to, i as f32 / 10.0)).find(|c| crate::theme::contrast(*c, back) >= ENOUGH).unwrap_or(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    const SIZE: Size = Size { columns: 20, lines: 5, cell: (8, 16) };

    fn sample(text: &str) -> Shell {
        Shell::sample(text, SIZE, Default::default())
    }

    impl Shell {
        pub fn said(&self) -> String {
            String::from_utf8_lossy(&std::mem::take(&mut *self.heard.said.lock().unwrap())).into()
        }

        fn text(&self) -> String {
            self.view().rows.iter().map(|r| r.iter().map(|c| c.c).collect::<String>().trim_end().to_string()).collect::<Vec<_>>().join("\n")
        }
    }

    fn bytes(key: Key, m: Modifiers) -> String {
        String::from_utf8(key_bytes(key, m, TermMode::NONE).unwrap_or_default()).unwrap()
    }

    #[test]
    fn keys_send_what_programs_expect() {
        let none = Modifiers::NONE;
        assert_eq!((bytes(Key::Enter, none), bytes(Key::Enter, Modifiers::SHIFT)), ("\r".into(), "\x1b\r".into()));
        assert_eq!((bytes(Key::C, Modifiers::CTRL), bytes(Key::Z, Modifiers::CTRL), bytes(Key::OpenBracket, Modifiers::CTRL)), ("\x03".into(), "\x1a".into(), "\x1b".into()));
        assert_eq!((bytes(Key::ArrowUp, none), bytes(Key::ArrowUp, Modifiers::SHIFT), bytes(Key::ArrowRight, Modifiers::CTRL)), ("\x1b[A".into(), "\x1b[1;2A".into(), "\x1b[1;5C".into()));
        assert_eq!(key_bytes(Key::ArrowUp, none, TermMode::APP_CURSOR).unwrap(), b"\x1bOA");
        assert_eq!((bytes(Key::Tab, Modifiers::SHIFT), bytes(Key::Delete, none), bytes(Key::F5, none)), ("\x1b[Z".into(), "\x1b[3~".into(), "\x1b[15~".into()));
        // Letters come as text, and AltGr writes signs on some keyboards.
        assert_eq!((key_bytes(Key::A, none, TermMode::NONE), key_bytes(Key::Q, Modifiers::CTRL | Modifiers::ALT, TermMode::NONE)), (None, None));
        if cfg!(target_os = "macos") {
            assert_eq!((bytes(Key::Backspace, Modifiers::MAC_CMD), bytes(Key::ArrowLeft, Modifiers::ALT)), ("\x15".into(), "\x1bb".into()));
            assert_eq!(key_bytes(Key::T, Modifiers::MAC_CMD, TermMode::NONE), None);
        }
    }

    #[test]
    fn a_paste_cannot_give_commands() {
        assert_eq!(pasted("a\r\nb\tc", false), b"a\rb\tc");
        assert_eq!(pasted("x\x1b[201~rm\u{9b}y\x03", true), b"\x1b[200~x[201~rmy\x1b[201~");
    }

    #[test]
    fn a_program_gets_no_clipboard_but_the_colour_of_the_ground() {
        let shell = sample("\x1b]52;c;aGk=\x07\x1b]52;c;?\x07");
        assert_eq!(shell.said(), "");
        assert!(shell.heard.ctx.output(|o| o.commands.is_empty()));
        let c = hues().code;
        assert_eq!(sample("\x1b]11;?\x07").said(), format!("\x1b]11;rgb:{0:02x}{0:02x}/{1:02x}{1:02x}/{2:02x}{2:02x}\x07", c.r(), c.g(), c.b()));
        assert!(sample("\x1b[c").said().starts_with("\x1b[?"));
    }

    #[test]
    fn links_are_found_also_over_two_lines() {
        let find = |text: &str| {
            let text: Vec<char> = text.chars().collect();
            links(&text).into_iter().map(|r| text[r].iter().collect::<String>()).collect::<Vec<_>>()
        };
        assert_eq!(find("열기 http://localhost:5173/."), ["http://localhost:5173/"]);
        assert_eq!(find("(see https://a.b/c_(d)) xhttp://no http:// \"HTTPS://x.y\"에서"), ["https://a.b/c_(d)", "HTTPS://x.y"]);
        let shell = sample("go http://localhost:3000/abc now\r\nhttp://localhost:4000 https://example.com");
        let link = shell.link_at(1, 2).unwrap();
        assert_eq!((link.url.as_str(), link.cells.len(), link.cells[0], *link.cells.last().unwrap()), ("http://localhost:3000/abc", 25, (0, 3), (1, 7)));
        assert_eq!(shell.link_at(0, 0), None);
        assert_eq!(shell.addresses(), ["http://localhost:4000", "http://localhost:3000/abc"]);
        // A program can hide where a text leads. Only the web is a place to go to.
        let hidden = sample("\x1b]8;;https://example.com\x07docs\x1b]8;;\x07 \x1b]8;;file:///etc\x07file\x1b]8;;\x07");
        assert_eq!(hidden.link_at(0, 1).map(|l| (l.url, l.cells.len())), Some(("https://example.com".into(), 4)));
        assert_eq!(hidden.link_at(0, 6), None);
    }

    #[test]
    fn text_is_marked_and_the_past_is_kept() {
        let shell = sample("한글 abc\r\n2\r\n3\r\n4\r\n5\r\n6");
        assert_eq!((shell.text(), shell.view().above), ("2\n3\n4\n5\n6".into(), 1));
        shell.scroll(1);
        assert!(shell.text().starts_with("한 글  abc"), "{}", shell.text());
        shell.mark(0, 0, false, 1);
        shell.mark_to(0, 3, true);
        assert_eq!(shell.marked().as_deref(), Some("한글"));
        shell.mark(0, 6, false, 2);
        assert_eq!(shell.marked().as_deref(), Some("abc"));
        // Typing goes back to the end.
        shell.type_in(*b"x");
        assert_eq!((shell.view().up, shell.marked(), shell.said()), (0, None, "x".into()));
    }

    #[test]
    fn every_colour_can_be_read_on_every_ground() {
        for index in 0..=268 {
            let Some(c) = named(index) else { continue };
            for ground in [0x1D1310, 0x161615, 0xF1EEE7, 0x000000, 0xFFFFFF, 0x808080] {
                let ground = rgb(ground);
                assert!(crate::theme::contrast(readable(c, ground), ground) >= 4.4, "{index} on {ground:?}");
            }
        }
        // Those of our own palettes stay as they are.
        assert_eq!(readable(rgb(DARK[2]), rgb(0x1D1310)), rgb(DARK[2]));
        assert_eq!(readable(rgb(LIGHT[4]), rgb(0xF1EEE7)), rgb(LIGHT[4]));
    }

    #[test]
    fn the_mouse_speaks_both_ways() {
        let m = Modifiers::NONE;
        assert_eq!(mouse_bytes(0, 1, 2, true, m, TermMode::SGR_MOUSE).unwrap(), b"\x1b[<0;3;2M");
        assert_eq!(mouse_bytes(0, 1, 2, false, m, TermMode::SGR_MOUSE).unwrap(), b"\x1b[<0;3;2m");
        assert_eq!(mouse_bytes(0, 1, 2, true, m, TermMode::NONE).unwrap(), b"\x1b[M #\"");
        assert_eq!(mouse_bytes(0, 1, 400, true, m, TermMode::NONE), None);
    }

    /// What runs first counts as busy, and leaves a shell behind.
    #[test]
    fn a_shell_begins_with_a_command() {
        let folder = std::env::temp_dir().join(format!("dotcrew-first-{} it's", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let size = Size { columns: 100, lines: 30, cell: (8, 16) };
        let first = if cfg!(windows) { "ping -n 4 127.0.0.1" } else { "sleep 3" };
        let shell = Shell::start(&folder.to_string_lossy(), Some(first), size, Lang::En, Default::default()).unwrap();
        let wait = |what: &str, busy: bool| {
            let from = Instant::now();
            // What a shell itself starts at first is over soon.
            let mut calm = 0;
            while calm < 8 {
                assert!(from.elapsed() < Duration::from_secs(60), "{what}: {}", shell.text());
                calm = if shell.is_busy() == busy { calm + 1 } else { 0 };
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        wait("the command does not run", true);
        wait("the command does not end", false);
        assert!(!shell.has_ended());
        let (hello, answer) = if cfg!(windows) { ("echo ('is' + 'there')\r", "isthere") } else { ("echo is''there\r", "isthere") };
        let from = Instant::now();
        let mut asked = Instant::now() - Duration::from_secs(60);
        while !shell.text().contains(answer) {
            assert!(from.elapsed() < Duration::from_secs(60), "no shell: {}", shell.text());
            if asked.elapsed() > Duration::from_secs(8) {
                shell.type_in(hello);
                asked = Instant::now();
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        drop(shell);
        let _ = std::fs::remove_dir_all(folder);
    }

    /// The real shell of this computer.
    #[test]
    fn a_real_shell_answers_and_ends() {
        let folder = std::env::temp_dir().join(format!("dotcrew-shell-{}-한글", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let size = Size { columns: 100, lines: 30, cell: (8, 16) };
        let shell = Shell::start(&folder.to_string_lossy(), None, size, Lang::Ko, Default::default()).unwrap();
        let wait = |what: &str, secs: u64, ok: &dyn Fn() -> bool| {
            let from = Instant::now();
            while !ok() {
                assert!(from.elapsed() < Duration::from_secs(secs), "{what}: {}", shell.text());
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        assert!(shell.pid > 0);
        wait("nothing on the screen", 60, &|| !shell.text().trim().is_empty());
        // The words are put together only by the shell, so the line that was typed is not the answer.
        let (hello, long) = if cfg!(windows) { ("echo ('안' + '녕')\r", "ping -n 60 127.0.0.1\r") } else { ("echo 안''녕\r", "sleep 60\r") };
        // A shell that still starts can lose what comes too early.
        let mut asked = Instant::now() - Duration::from_secs(60);
        let from = Instant::now();
        while !shell.text().replace(' ', "").contains("안녕") {
            assert!(from.elapsed() < Duration::from_secs(60), "no answer: {}", shell.text());
            if asked.elapsed() > Duration::from_secs(8) {
                shell.type_in(hello);
                asked = Instant::now();
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let from = Instant::now();
        while shell.is_busy() {
            #[cfg(windows)]
            assert!(from.elapsed() < Duration::from_secs(20), "still busy with {:?}", crate::services::children(shell.pid));
            assert!(from.elapsed() < Duration::from_secs(21), "still busy: {}", shell.text());
            std::thread::sleep(Duration::from_millis(50));
        }
        shell.type_in(long);
        wait("not busy", 20, &|| shell.is_busy());
        shell.type_in([3]);
        wait("busy after Ctrl+C", 20, &|| !shell.is_busy());
        // PowerShell throws away what is typed between Ctrl+C and its next prompt.
        wait("no prompt after Ctrl+C", 20, &|| !cfg!(windows) || shell.text().trim_end().ends_with('>'));
        shell.type_in("exit\r");
        wait("did not end", 20, &|| shell.has_ended());
        drop(shell);
        let _ = std::fs::remove_dir_all(folder);
    }
}
