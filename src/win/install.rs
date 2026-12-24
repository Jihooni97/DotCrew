//! What an update needs from Windows: the app is one file that comes in a zip.

use super::{notify, services};
use crate::install::Place;
use crate::{claude_link, settings::Settings};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const NO_WINDOW: u32 = 0x0800_0000;

/// Windows lets a running program be renamed, but not deleted.
pub fn place() -> Option<Place> {
    let target = std::env::current_exe().ok()?;
    let folder = target.parent()?;
    let place = Place { new: folder.join("DotCrew-new.exe"), old: folder.join("DotCrew-old.exe"), target: target.clone() };
    (target != place.new && target != place.old).then_some(place)
}

pub fn program(app: &Path) -> PathBuf {
    app.into()
}

/// Takes the program out of the zip and puts it next to the installed one.
pub fn unpack(file: &Path, folder: &Path, to: &Path) -> Result<(), String> {
    let text = |e: std::io::Error| e.to_string();
    let out = folder.join("out");
    std::fs::create_dir_all(&out).map_err(text)?;
    let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join(r"System32\tar.exe");
    let name = file.file_name().ok_or("no file")?;
    let mut command = Command::new(tar);
    // Short names: it may not understand every letter in the path.
    command.arg("-xf").arg(name).args(["-C", "out"]).current_dir(folder).stdin(Stdio::null());
    let done = quietly(&mut command).output().map_err(text)?;
    if !done.status.success() {
        return Err(String::from_utf8_lossy(&done.stderr).trim().into());
    }
    // The files may stand in a folder of their own.
    let inside = std::fs::read_dir(&out).map_err(text)?.flatten().map(|e| e.path()).filter(|p| p.is_dir());
    let from = std::iter::once(out.clone()).chain(inside).find(|d| d.join("DotCrew.exe").is_file()).ok_or("no DotCrew.exe")?;
    std::fs::copy(from.join("DotCrew.exe"), to).map_err(text)?;
    if let Some(home) = to.parent() {
        for name in ["README.txt", "LICENSE.txt", "LICENSES.txt"] {
            // Only the ones from us that are there already.
            if home.join("LICENSES.txt").is_file() && home.join(name).is_file() {
                let _ = std::fs::copy(from.join(name), home.join(name));
            }
        }
    }
    Ok(())
}

pub fn quietly(command: &mut Command) -> &mut Command {
    command.creation_flags(NO_WINDOW)
}

/// The new version goes on when this one ends; Windows does that by itself.
pub fn on_its_own(command: &mut Command) -> &mut Command {
    command
}

/// Where scripts/windows/setup.iss lists the app for the settings of Windows.
const LISTED: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Jihooni97.DotCrew_is1";

/// Whether the setup program put this program here, and not a person who unpacked the zip.
fn is_set_up() -> bool {
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    let own = std::env::current_exe().ok().and_then(|exe| real(exe.parent()?));
    own.is_some() && services::read_text(LISTED, "InstallLocation").and_then(|folder| real(Path::new(&folder))) == own
}

/// Call once the app runs. "Update now" does not go through the setup program, so the number in the list
/// of apps would stay the old one. And a copy from the zip may have been in use before.
pub fn settle() {
    if !is_set_up() {
        return;
    }
    let own = env!("CARGO_PKG_VERSION");
    if services::read_text(LISTED, "DisplayVersion").as_deref() != Some(own) {
        services::write_registry(LISTED, "DisplayVersion", own);
    }
    if Settings::load().launch_at_login && !services::starts_at_login() {
        services::set_launch_at_login(true);
    }
    claude_link::follow();
}

/// Takes back what the app has changed outside of its own folders. The setup program calls this before it
/// removes the app.
pub fn leave() {
    if services::starts_at_login() {
        services::set_launch_at_login(false);
    }
    claude_link::leave();
    notify::forget_name();
}
