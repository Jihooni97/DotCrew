//! Puts a new version in the place of this one, after the person has clicked "Update now".
//!
//! The file is only used if its signature fits. The new program is tried first, then takes the place of the
//! old one, which stays next to it. This program ends when the new one says that it runs. If it does not say
//! so, the old one gets its place back, and nothing has changed for the person.

use crate::os::install as os;
use crate::settings::data_dir;
use crate::signed::Offer;
use crate::updates::{self, Update};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Tells a program that it was started in the place of an older one.
pub const UPDATED: &str = "--updated";
/// Virus scanners may look at a new program for a while before it starts.
fn patience() -> Duration {
    Duration::from_secs(if updates::is_trial() { 15 } else { 60 })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Rest,
    /// How much of the file is here, from 0 to 1.
    Loading(f32),
    Placing,
    /// The new version runs, and this one has to end.
    Done,
    Failed(Trouble),
}

impl Step {
    pub fn is_busy(self) -> bool {
        matches!(self, Step::Loading(_) | Step::Placing | Step::Done)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trouble {
    Network,
    /// The file is not the one that was announced.
    Signature,
    /// This folder cannot be changed, for example on the disk image.
    Place,
    /// The new version did not start here, and the old one is back.
    Start,
}

/// This program (on a Mac the whole app bundle), and its neighbors during an update.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub target: PathBuf,
    pub new: PathBuf,
    pub old: PathBuf,
}

/// Downloads end up here. Everything in it belongs to the update.
fn folder() -> PathBuf {
    data_dir().join("update")
}

/// The new version writes its number into it.
fn word() -> PathBuf {
    folder().join("runs")
}

pub fn start(update: Update, offer: Offer, step: Arc<Mutex<Step>>, ctx: egui::Context) {
    *step.lock().unwrap() = Step::Loading(0.0);
    std::thread::spawn(move || {
        let tell = |s: Step| {
            *step.lock().unwrap() = s;
            ctx.request_repaint();
        };
        let end = run(&update, &offer, &tell);
        tell(end.map_or_else(Step::Failed, |()| Step::Done));
    });
}

fn log<E: std::fmt::Display>(trouble: Trouble) -> impl Fn(E) -> Trouble {
    move |e| {
        eprintln!("update: {trouble:?}: {e}");
        trouble
    }
}

fn run(update: &Update, offer: &Offer, tell: &dyn Fn(Step)) -> Result<(), Trouble> {
    let place = os::place().ok_or(Trouble::Place)?;
    // Before the download, so that nobody waits for nothing.
    probe(&place).map_err(log(Trouble::Place))?;
    let folder = folder();
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).map_err(log(Trouble::Place))?;
    let end = load(update, offer, &folder, tell).and_then(|file| {
        tell(Step::Placing);
        os::unpack(&file, &folder, &place.new).map_err(log(Trouble::Place))?;
        try_out(&os::program(&place.new), &offer.version).map_err(log(Trouble::Start))?;
        swap(&place).map_err(log(Trouble::Place))?;
        hand_over(&os::program(&place.target), &offer.version, patience()).map_err(|e| {
            if let Err(e) = restore(&place) {
                eprintln!("update: the old version is still at {}: {e}", place.old.display());
            }
            log(Trouble::Start)(e)
        })
    });
    if end.is_err() {
        discard(&place.new);
        let _ = std::fs::remove_dir_all(&folder);
    }
    end
}

/// Whether this folder can be changed.
fn probe(place: &Place) -> std::io::Result<()> {
    discard(&place.new);
    std::fs::create_dir(&place.new)?;
    std::fs::remove_dir(&place.new)
}

/// Gets the file and checks its signature.
fn load(update: &Update, offer: &Offer, folder: &Path, tell: &dyn Fn(Step)) -> Result<PathBuf, Trouble> {
    let file = folder.join(&offer.file);
    let mut command = updates::curl(&update.address(&offer.file), offer.size, Duration::from_secs(1800));
    // A name without a folder: curl may not understand every letter in the path.
    command.args(["--output", &offer.file]).current_dir(folder).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = command.spawn().map_err(log(Trouble::Network))?;
    let done = loop {
        if let Some(status) = child.try_wait().map_err(log(Trouble::Network))? {
            break status;
        }
        let here = std::fs::metadata(&file).map_or(0, |m| m.len());
        tell(Step::Loading((here as f32 / offer.size.max(1) as f32).min(1.0)));
        std::thread::sleep(Duration::from_millis(100));
    };
    if !done.success() {
        return Err(log(Trouble::Network)(done));
    }
    let bytes = std::fs::read(&file).map_err(log(Trouble::Network))?;
    offer.is_file(&bytes, &updates::key()).then_some(file).ok_or_else(|| log(Trouble::Signature)("the file does not fit"))
}

/// The new program has to run on this computer before it gets the place of the old one.
fn try_out(program: &Path, version: &str) -> Result<(), String> {
    let mut command = Command::new(program);
    command.arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = os::quietly(&mut command).spawn().map_err(|e| e.to_string())?;
    if !wait(patience(), || !matches!(child.try_wait(), Ok(None))) {
        let _ = child.kill();
        return Err("no answer".into());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let says = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (says == version).then_some(()).ok_or(format!("it says {says:?} and not {version}"))
}

fn wait(at_most: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if start.elapsed() > at_most {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// Virus scanners hold on to new files for a moment.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    for _ in 0..20 {
        if std::fs::rename(from, to).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    std::fs::rename(from, to)
}

fn swap(place: &Place) -> std::io::Result<()> {
    discard(&place.old);
    rename(&place.target, &place.old)?;
    rename(&place.new, &place.target).inspect_err(|_| {
        let _ = rename(&place.old, &place.target);
    })
}

fn restore(place: &Place) -> std::io::Result<()> {
    discard(&place.new);
    rename(&place.target, &place.new)?;
    rename(&place.old, &place.target)
}

/// A folder on a Mac, a file on Windows.
fn discard(path: &Path) {
    let _ = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
}

/// Starts the new version and waits until it runs.
fn hand_over(program: &Path, version: &str, patience: Duration) -> Result<(), String> {
    let word = word();
    let _ = std::fs::remove_file(&word);
    let mut command = Command::new(program);
    command.arg(UPDATED).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child: Child = os::on_its_own(&mut command).spawn().map_err(|e| e.to_string())?;
    let mut ended = None;
    let runs = || std::fs::read_to_string(&word).is_ok_and(|v| v == version);
    wait(patience, || {
        ended = child.try_wait().ok().flatten();
        ended.is_some() || runs()
    });
    if ended.is_none() && runs() {
        return Ok(());
    }
    let _ = child.kill();
    let _ = child.wait();
    Err(ended.map_or("it did not say that it runs".into(), |status| format!("it ended: {status}")))
}

/// Call once the app runs. The version before this one ends then, and what is left of it goes.
pub fn arrived(updated: bool) {
    if updated {
        let _ = std::fs::write(word(), env!("CARGO_PKG_VERSION"));
    }
    let Some(place) = os::place() else { return };
    std::thread::spawn(move || {
        #[cfg(windows)]
        os::settle();
        // The old program still runs for a moment, and Windows keeps its file until then.
        let gone = wait(Duration::from_secs(if updated { 60 } else { 0 }), || {
            discard(&place.old);
            !place.old.exists()
        });
        if gone && updated {
            // Not at once: the old version still has to read the word.
            std::thread::sleep(Duration::from_secs(5));
            let _ = std::fs::remove_dir_all(folder());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swap_can_be_taken_back() {
        let dir = std::env::temp_dir().join(format!("dotcrew-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let place = Place { target: dir.join("DotCrew"), new: dir.join("new"), old: dir.join("old") };
        let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
        std::fs::write(&place.target, "1").unwrap();
        // Something left from an earlier try does not matter.
        std::fs::write(&place.old, "0").unwrap();
        probe(&place).unwrap();
        std::fs::write(&place.new, "2").unwrap();
        swap(&place).unwrap();
        assert_eq!((read(&place.target), read(&place.old), place.new.exists()), ("2".into(), "1".into(), false));
        restore(&place).unwrap();
        assert_eq!((read(&place.target), place.old.exists()), ("1".into(), false));
        // Without a new version the old one stays.
        discard(&place.new);
        assert!(swap(&place).is_err());
        assert_eq!(read(&place.target), "1");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(probe(&place).is_err());
    }

    #[test]
    fn another_program_is_not_taken_for_the_new_version() {
        // This one runs the tests and says something else.
        assert!(try_out(&std::env::current_exe().unwrap(), "0.2.0").is_err());
        assert!(try_out(Path::new("/nothing/here"), "0.2.0").is_err());
    }
}
