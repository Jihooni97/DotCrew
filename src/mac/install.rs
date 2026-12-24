//! What an update needs from a Mac: the app is a folder that comes on a disk image.

use crate::install::Place;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const INSIDE: &str = "Contents/MacOS/DotCrew";

/// `None` outside of an app bundle, and where macOS only shows a copy of an app that was not moved yet.
pub fn place() -> Option<Place> {
    place_of(&std::env::current_exe().ok()?)
}

fn place_of(program: &Path) -> Option<Place> {
    let target = program.ancestors().nth(3)?;
    let folder = target.parent()?;
    let fits = target.extension().is_some_and(|e| e == "app") && target.join(INSIDE) == program && !program.components().any(|c| c.as_os_str() == "AppTranslocation");
    // Finder and Launchpad do not show names with a dot in front.
    fits.then(|| Place { target: target.into(), new: folder.join(".DotCrew-new.app"), old: folder.join(".DotCrew-old.app") })
}

pub fn program(app: &Path) -> PathBuf {
    app.join(INSIDE)
}

fn call(program: &str, args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let out = Command::new(program).args(args).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    out.status.success().then_some(()).ok_or_else(|| format!("{program}: {}", String::from_utf8_lossy(&out.stderr).trim()))
}

/// Copies the app from the disk image next to the installed one.
pub fn unpack(file: &Path, folder: &Path, to: &Path) -> Result<(), String> {
    let disk = folder.join("disk");
    std::fs::create_dir_all(&disk).map_err(|e| e.to_string())?;
    let hdiutil = "/usr/bin/hdiutil";
    call(hdiutil, &["attach".as_ref(), "-nobrowse".as_ref(), "-readonly".as_ref(), "-noautoopen".as_ref(), "-mountpoint".as_ref(), disk.as_ref(), file.as_ref()])?;
    let copied = call("/usr/bin/ditto", &[disk.join("DotCrew.app").as_ref(), to.as_ref()]);
    let gone = call(hdiutil, &["detach".as_ref(), disk.as_ref()]);
    if gone.is_err() {
        // Spotlight may still look at it.
        let _ = call(hdiutil, &["detach".as_ref(), "-force".as_ref(), disk.as_ref()]);
    }
    copied?;
    call("/usr/bin/codesign", &["--verify".as_ref(), "--strict".as_ref(), to.as_ref()])
}

pub fn quietly(command: &mut Command) -> &mut Command {
    command
}

/// The new version has to go on when this one ends. If macOS has started this one at login, it would
/// otherwise end the whole group.
pub fn on_its_own(command: &mut Command) -> &mut Command {
    command.process_group(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_real_app_is_replaced() {
        let place = |p: &str| place_of(Path::new(p));
        let found = place("/Applications/DotCrew.app/Contents/MacOS/DotCrew").unwrap();
        assert_eq!((found.target.to_str(), found.old.to_str()), (Some("/Applications/DotCrew.app"), Some("/Applications/.DotCrew-old.app")));
        assert_eq!(program(&found.target), Path::new("/Applications/DotCrew.app/Contents/MacOS/DotCrew"));
        for other in ["/a/target/debug/dotcrew", "/private/var/folders/x/AppTranslocation/1/d/DotCrew.app/Contents/MacOS/DotCrew", "/DotCrew"] {
            assert_eq!(place(other), None, "{other}");
        }
    }
}
