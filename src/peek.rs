//! A file of a session, to read inside of the info tab. It only shows: nothing is changed, and nothing is started.

use crate::reading;
use crate::settings::{tr, Lang};
use crate::theme::*;
use egui::{Color32, FontId, Label, RichText, Ui, Vec2};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// Words with headings and lists are laid out all at once, program text only where it is seen.
const WORDS: u64 = 100_000;
const PROGRAM: u64 = 2_000_000;
const PICTURE: u64 = 50_000_000;
/// Longer sides are made smaller. More would only take memory.
const SIDE: u32 = 1600;
/// No line is longer on the screen.
const LINE: usize = 2000;
/// So often it looks whether the file has changed.
const AGAIN: Duration = Duration::from_secs(3);
const ROW: f32 = 20.0;

enum What {
    Words(String),
    Program(Vec<String>),
    Picture(egui::TextureHandle),
    Nothing,
}

struct Sheet {
    what: What,
    /// There is more of it.
    is_cut: bool,
}

/// When it was changed, and how long it is.
type Mark = Option<(SystemTime, u64)>;

pub struct Peek {
    pub path: PathBuf,
    sheet: Arc<Mutex<Option<Arc<Sheet>>>>,
    mark: Mark,
    looked: Instant,
}

impl Peek {
    pub fn new(path: &Path, ctx: &egui::Context) -> Peek {
        let peek = Peek { path: path.into(), sheet: Default::default(), mark: mark(path), looked: Instant::now() };
        peek.read(ctx);
        peek
    }

    #[cfg(debug_assertions)]
    pub fn demo(path: &str, words: &str) -> Peek {
        let sheet = Sheet { what: What::Words(words.into()), is_cut: false };
        Peek { path: path.into(), sheet: Arc::new(Mutex::new(Some(Arc::new(sheet)))), mark: None, looked: Instant::now() }
    }

    fn read(&self, ctx: &egui::Context) {
        let (path, to, ctx) = (self.path.clone(), Arc::downgrade(&self.sheet), ctx.clone());
        std::thread::spawn(move || {
            let sheet = read(&path, &ctx);
            if let Some(to) = to.upgrade() {
                *to.lock().unwrap() = Some(Arc::new(sheet));
                ctx.request_repaint();
            }
        });
    }

    /// Draws all of it, and reads it again after a change. `name` says what a link to another note means.
    pub fn show(&mut self, ui: &mut Ui, lang: Lang, name: impl Fn(&str) -> Option<String>) {
        if self.looked.elapsed() > AGAIN {
            self.looked = Instant::now();
            let now = mark(&self.path);
            if now != self.mark {
                self.mark = now;
                self.read(ui.ctx());
            }
        }
        ui.ctx().request_repaint_after(AGAIN + Duration::from_millis(100));
        let t = |ko, en| tr(lang, ko, en);
        let quiet = |ui: &mut Ui, text: &str| ui.add(Label::new(RichText::new(text).size(13.0).color(hues().dim)).wrap());
        let sheet = self.sheet.lock().unwrap().clone();
        let Some(sheet) = sheet else {
            quiet(ui, t("읽는 중", "Reading"));
            return;
        };
        let more = |ui: &mut Ui| {
            if sheet.is_cut {
                quiet(ui, t("길어서 앞부분만 보여요", "It is long, so this is only the beginning"));
                ui.add_space(6.0);
            }
        };
        match &sheet.what {
            What::Words(text) => {
                more(ui);
                let area = egui::ScrollArea::vertical().id_salt(("words", &self.path)).auto_shrink([false, false]);
                area.show(ui, |ui| {
                    // Beside the bar for scrolling.
                    ui.set_max_width(ui.available_width() - 8.0);
                    reading::words(ui, &linked(text, name), lang);
                });
            }
            What::Program(lines) => {
                more(ui);
                ui.spacing_mut().item_spacing.y = 0.0;
                egui::ScrollArea::both().id_salt(("program", &self.path)).auto_shrink([false, false]).show_rows(ui, ROW, lines.len(), |ui, rows| {
                    for line in &lines[rows] {
                        let words = RichText::new(line).font(FontId::monospace(reading::CODE)).line_height(Some(ROW)).color(hues().dim);
                        ui.add(Label::new(words).extend());
                    }
                });
            }
            What::Picture(picture) => {
                egui::ScrollArea::vertical().id_salt(("picture", &self.path)).auto_shrink([false, false]).show(ui, |ui| {
                    let size = picture.resolution_vec2() / ui.ctx().pixels_per_point();
                    let size = size * (ui.available_width() / size.x).min(1.0);
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    ui.painter().image(picture.id(), rect, egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(1.0)), Color32::WHITE);
                });
            }
            What::Nothing => {
                quiet(ui, t("여기서는 볼 수 없어요. 파일이 없어졌거나 읽을 수 없어요", "This cannot be shown here. The file is gone or cannot be read"));
            }
        }
    }
}

fn mark(path: &Path) -> Mark {
    let about = std::fs::metadata(path).ok()?;
    Some((about.modified().ok()?, about.len()))
}

fn kind(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn is_picture(path: &Path) -> bool {
    ["png", "jpg", "jpeg"].contains(&kind(path).as_str())
}

/// Whether this can be read here: a picture, or words. It looks at the beginning of the file.
pub fn can_show(path: &Path) -> bool {
    is_picture(path) || begins(path, 8192).is_some_and(|(all, _)| is_text(&all))
}

/// The beginning of a file, and whether there is more.
fn begins(path: &Path, most: u64) -> Option<(Vec<u8>, bool)> {
    let mut all = Vec::new();
    let file = std::fs::File::open(path).ok()?;
    // Reading from a pipe would never end.
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    file.take(most + 1).read_to_end(&mut all).ok()?;
    let is_cut = all.len() as u64 > most;
    all.truncate(most as usize);
    Some((all, is_cut))
}

fn is_text(all: &[u8]) -> bool {
    // A letter may be cut in two at the end.
    !all.contains(&0) && std::str::from_utf8(all).err().is_none_or(|e| e.error_len().is_none())
}

fn read(path: &Path, ctx: &egui::Context) -> Sheet {
    let nothing = Sheet { what: What::Nothing, is_cut: false };
    if is_picture(path) {
        return picture(path).map_or(nothing, |image| {
            let picture = ctx.load_texture(path.to_string_lossy(), image, egui::TextureOptions::LINEAR);
            Sheet { what: What::Picture(picture), is_cut: false }
        });
    }
    let has_words = ["md", "markdown", "txt"].contains(&kind(path).as_str());
    let Some((all, is_cut)) = begins(path, if has_words { WORDS } else { PROGRAM }).filter(|(all, _)| is_text(all)) else { return nothing };
    let text = String::from_utf8_lossy(&all);
    let text = text.trim_start_matches('\u{feff}').trim_end_matches('\u{fffd}').replace("\r\n", "\n");
    let what = match has_words {
        true => What::Words(body(&text).trim_matches('\n').into()),
        false => What::Program(text.lines().map(|l| l.replace('\t', "    ").chars().take(LINE).collect()).collect()),
    };
    Sheet { what, is_cut }
}

fn picture(path: &Path) -> Option<egui::ColorImage> {
    if std::fs::metadata(path).ok()?.len() > PICTURE {
        return None;
    }
    // Not by its name, which can be wrong. A picture that would need very much memory is refused.
    let image = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let image = if image.width().max(image.height()) > SIDE { image.thumbnail(SIDE, SIDE) } else { image };
    let image = image.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], &image))
}

/// Something that Claude Code has noted about a project by itself.
#[derive(Clone, PartialEq, Debug)]
pub struct Note {
    pub path: PathBuf,
    pub title: String,
    /// One line about it.
    pub about: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Memory {
    /// The file that lists the notes.
    pub list: Option<PathBuf>,
    pub notes: Vec<Note>,
}

/// The notes of a folder: first those of its list, in that order, then all others.
pub fn memory(dir: &Path) -> Option<Memory> {
    let mut names: Vec<String> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".md")).collect();
    names.sort();
    if names.is_empty() {
        return None;
    }
    let list = names.iter().position(|n| n == "MEMORY.md").map(|at| dir.join(names.remove(at)));
    let text = list.as_ref().and_then(|l| begins(l, WORDS)).map(|(all, _)| String::from_utf8_lossy(&all).into_owned()).unwrap_or_default();
    let mut notes: Vec<Note> = Vec::new();
    for (title, name, about) in text.lines().filter_map(listed) {
        // Only what lies in this folder. The list could name any file.
        if let Some(at) = names.iter().position(|n| n == name) {
            notes.push(Note { path: dir.join(names.remove(at)), title: plain(title), about: plain(about) });
        }
    }
    for name in names {
        let path = dir.join(&name);
        let text = begins(&path, 4096).map(|(all, _)| String::from_utf8_lossy(&all).replace("\r\n", "\n")).unwrap_or_default();
        let title = body(&text).lines().find_map(|l| l.strip_prefix("# ")).unwrap_or(name.trim_end_matches(".md"));
        notes.push(Note { title: plain(title), about: plain(described(&text)), path });
    }
    Some(Memory { list, notes })
}

/// Title, file and words of a line like "- [Title](file.md) — words".
fn listed(line: &str) -> Option<(&str, &str, &str)> {
    let line = line.trim_start().trim_start_matches(['-', '*', '+']).trim_start().strip_prefix('[')?;
    let (title, rest) = line.split_once("](")?;
    let (name, about) = rest.split_once(')')?;
    Some((title, name.trim_start_matches("./"), about.trim_start_matches([' ', '-', '–', '—', ':'])))
}

fn plain(words: &str) -> String {
    words.replace("**", "").replace('`', "").trim().chars().filter(|c| !c.is_control()).collect()
}

/// What stands before the words of a note, between two lines of "---", and the words.
fn parts(text: &str) -> (&str, &str) {
    let split = text.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---\n").or_else(|| Some((rest.strip_suffix("\n---")?, ""))));
    split.unwrap_or(("", text))
}

fn body(text: &str) -> &str {
    parts(text).1
}

fn described(text: &str) -> &str {
    parts(text).0.lines().find_map(|l| l.strip_prefix("description:")).unwrap_or_default().trim().trim_matches(['"', '\''])
}

/// Notes name each other as "[[file]]". The person reads the title instead.
fn linked(text: &str, name: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, then)) = rest.split_once("[[") {
        out.push_str(before);
        let found = then.split_once("]]").filter(|(link, _)| !link.contains(['\n', '['])).and_then(|(link, after)| Some((name(link)?, after)));
        match found {
            Some((title, after)) => {
                out.push_str(&title);
                rest = after;
            }
            None => {
                out.push_str("[[");
                rest = then;
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dotcrew-peek-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn notes_have_titles_and_words() {
        let dir = place("notes");
        assert_eq!(memory(&dir), None);
        let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
        write("MEMORY.md", "# Notes\r\n- [How to **publish**](b.md) — after `all` tests\r\n- [Gone](gone.md) — x\n- [Other](../a.md) — x\n- [Twice](b.md) — x\nwords\n");
        write("a.md", "---\r\nname: a\r\ndescription: \"Seven of them\"\r\n---\r\n\r\n# Colours\r\nRed\r\n");
        write("b.md", "Publish it");
        write("c.md", "no title");
        write("d.txt", "no note");
        let all = memory(&dir).unwrap();
        let read: Vec<_> = all.notes.iter().map(|n| (n.path.file_name().unwrap().to_str().unwrap(), n.title.as_str(), n.about.as_str())).collect();
        assert_eq!(read, [("b.md", "How to publish", "after all tests"), ("a.md", "Colours", "Seven of them"), ("c.md", "c", "")]);
        assert_eq!(all.list, Some(dir.join("MEMORY.md")));
        // What stands before the words is not for reading.
        let What::Words(text) = read_now(&dir.join("a.md")) else { panic!() };
        assert_eq!(text, "# Colours\nRed");
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn read_now(path: &Path) -> What {
        read(path, &egui::Context::default()).what
    }

    #[test]
    fn a_line_between_words_stays() {
        assert_eq!(body("a\n---\nb\n---\nc"), "a\n---\nb\n---\nc");
        assert_eq!(body("---\nno end"), "---\nno end");
        assert_eq!((described("---\nname: x\ndescription: y: z\n---\nb"), body("---\nname: x\n---")), ("y: z", ""));
    }

    #[test]
    fn links_become_titles() {
        let name = |link: &str| (link == "a-b").then(|| "Title".to_string());
        assert_eq!(linked("see [[a-b]], [[none]] and [[a-b", name), "see Title, [[none]] and [[a-b");
        assert_eq!(linked("[[ [[a-b]] 한글]]", name), "[[ Title 한글]]");
    }

    #[test]
    fn only_words_and_pictures_are_shown() {
        let dir = place("kinds");
        let write = |name: &str, all: &[u8]| {
            std::fs::write(dir.join(name), all).unwrap();
            dir.join(name)
        };
        assert!(can_show(&write("run.sh", b"echo 1\n")) && can_show(&write("empty", b"")));
        assert!(!can_show(&write("tool", b"\x7fELF\0\0")) && !can_show(&write("old.txt", b"\xb0\xa1\xb3\xaa words")));
        assert!(!can_show(&dir) && !can_show(&dir.join("gone")));
        // A letter that ends behind the first 8192 bytes.
        assert!(can_show(&write("long.txt", ["a".repeat(8191), "가나".into()].concat().as_bytes())));
        assert!(matches!(read_now(&dir.join("run.sh")), What::Program(l) if l == ["echo 1"]));
        assert!(matches!(read_now(&write("bad.png", b"no picture")), What::Nothing));
        assert!(matches!(read_now(&dir.join("gone.md")), What::Nothing));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn long_files_are_cut() {
        let dir = place("long");
        std::fs::write(dir.join("a.md"), "가".repeat(WORDS as usize)).unwrap();
        std::fs::write(dir.join("b.md"), "b").unwrap();
        let ctx = egui::Context::default();
        let long = read(&dir.join("a.md"), &ctx);
        let What::Words(text) = long.what else { panic!() };
        assert!(long.is_cut && !text.contains('\u{fffd}') && text.len() as u64 <= WORDS);
        assert!(!read(&dir.join("b.md"), &ctx).is_cut);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pictures_are_read_and_made_smaller() {
        let dir = place("pictures");
        for name in ["a.png", "b.jpg"] {
            image::RgbImage::from_pixel(3200, 100, image::Rgb([200, 100, 50])).save(dir.join(name)).unwrap();
            assert_eq!(picture(&dir.join(name)).unwrap().resolution(), [1600, 50], "{name}");
        }
        // The name says something else than the file.
        std::fs::rename(dir.join("a.png"), dir.join("c.jpg")).unwrap();
        assert!(picture(&dir.join("c.jpg")).is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
