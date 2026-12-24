//! Sounds, keep-awake, start at login and opening a project on Windows.

use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// The app's own sounds are part of the program: there is no folder that comes with it.
fn sound(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "star" => include_bytes!("../../assets/sounds/star.wav"),
        "knock" => include_bytes!("../../assets/sounds/knock.wav"),
        "ember" => include_bytes!("../../assets/sounds/ember.wav"),
        "hop" => include_bytes!("../../assets/sounds/hop.wav"),
        _ => return None,
    })
}

/// Let the person hear a sound before choosing it.
pub fn play_sound(name: &str) {
    // SAFETY: the sounds are static, so they are still there while they play.
    let _ = unsafe {
        match sound(name) {
            Some(wav) => PlaySoundW(PCWSTR(wav.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT),
            None if name == "default" => PlaySoundW(w!("Notification.Default"), None, SND_ALIAS | SND_ASYNC),
            None => return,
        }
    };
}

/// Keeps the computer and its screen awake. Windows ties this to the thread, so always call it from the
/// same one, and forgets it when the program ends.
pub struct KeepAwake {
    on: bool,
}

impl KeepAwake {
    pub fn new() -> Self {
        KeepAwake { on: false }
    }
    pub fn set(&mut self, on: bool) {
        if on != self.on {
            let what = if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS };
            // SAFETY: a plain call. It returns 0 if it did not work.
            if unsafe { SetThreadExecutionState(what) }.0 != 0 {
                self.on = on;
            }
        }
    }
}

/// Write a text below HKEY_CURRENT_USER.
pub fn write_registry(key: &str, name: &str, text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the length is that of the text, in bytes.
    let done = unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(wide.as_ptr().cast()), (wide.len() * 2) as u32)
    };
    if let Err(e) = done.ok() {
        eprintln!("registry: {e}");
    }
}

/// A text below HKEY_CURRENT_USER, such as a path.
pub fn read_text(key: &str, name: &str) -> Option<String> {
    let mut text = [0u16; 1024];
    let mut size = std::mem::size_of_val(&text) as u32;
    // SAFETY: only a text is accepted, and Windows does not write more than `size` bytes.
    let done = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size))
    };
    done.ok().ok()?;
    Some(String::from_utf16_lossy(&text).trim_end_matches('\0').into())
}

pub fn remove_registry(key: &str) {
    // SAFETY: deletes this one key and what is below it.
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) };
}

pub fn read_number(key: &str, name: &str) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    // SAFETY: only a number is accepted, and it fits.
    let done = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some((&raw mut value).cast()), Some(&mut size))
    };
    done.ok().ok().map(|_| value)
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub fn set_launch_at_login(on: bool) {
    if on {
        let Ok(exe) = std::env::current_exe() else { return };
        write_registry(RUN, "DotCrew", &format!("\"{}\"", exe.display()));
    } else {
        // SAFETY: deletes this one value and nothing else.
        let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN), w!("DotCrew")) };
    }
}

/// Whether it is this program that Windows starts at login, and not a copy of it elsewhere.
pub fn starts_at_login() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    read_text(RUN, "DotCrew").is_some_and(|c| c.trim_matches('"').eq_ignore_ascii_case(&exe.to_string_lossy()))
}

/// Programs that can open a project folder. The names are those of the Mac version.
pub const OPENERS: &[(&str, &str)] = &[
    ("com.microsoft.VSCode", "VS Code"),
    ("com.todesktop.230313mzl4w4u92", "Cursor"),
    ("dev.zed.Zed", "Zed"),
    ("com.jetbrains.intellij", "IntelliJ IDEA"),
    ("windows.terminal", "Windows Terminal"),
    ("windows.explorer", "탐색기 (Explorer)"),
];

fn folder(variable: &str) -> PathBuf {
    std::env::var_os(variable).map(PathBuf::from).unwrap_or_default()
}

/// Where a program that opens projects is, if it is there.
fn program(id: &str) -> Option<PathBuf> {
    let (local, all) = (folder("LOCALAPPDATA"), folder("ProgramFiles"));
    let places = match id {
        "com.microsoft.VSCode" => vec![local.join(r"Programs\Microsoft VS Code\Code.exe"), all.join(r"Microsoft VS Code\Code.exe")],
        "com.todesktop.230313mzl4w4u92" => vec![local.join(r"Programs\cursor\Cursor.exe"), all.join(r"cursor\Cursor.exe")],
        "dev.zed.Zed" => vec![local.join(r"Programs\Zed\Zed.exe"), all.join(r"Zed\Zed.exe")],
        "com.jetbrains.intellij" => {
            let found = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten();
            let named = found(local.join("Programs")).chain(found(all.join("JetBrains")));
            named.filter(|d| d.file_name().to_string_lossy().starts_with("IntelliJ IDEA")).map(|d| d.path().join(r"bin\idea64.exe")).collect()
        }
        "windows.terminal" => vec![local.join(r"Microsoft\WindowsApps\wt.exe")],
        "windows.explorer" => vec![folder("SystemRoot").join("explorer.exe")],
        _ => vec![],
    };
    // Windows Terminal is a link that only starting it can follow.
    places.into_iter().find(|p| p.is_absolute() && p.symlink_metadata().is_ok())
}

pub fn is_installed(id: &str) -> bool {
    program(id).is_some()
}

pub fn speaks_korean() -> bool {
    // SAFETY: a plain call. The lower ten bits are the language, the rest the country.
    unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x12 }
}

/// The Claude desktop app. Used in place of a folder for what happens inside of it.
pub const CLAUDE_APP: &str = "com.anthropic.claudefordesktop";

pub fn open_project(path: &str, opener: &str) {
    if path == CLAUDE_APP {
        return open_page("claude://");
    }
    if !Path::new(path).is_dir() {
        return;
    }
    let explorer = "windows.explorer";
    let (id, app) = match program(opener) {
        Some(app) => (opener, app),
        // Removed since it was chosen, or settings from a Mac.
        None => (explorer, program(explorer).unwrap_or_else(|| "explorer.exe".into())),
    };
    let mut start = Command::new(app);
    if id == "windows.terminal" {
        // It starts the next command at a semicolon.
        start.arg("-d").arg(path.replace(';', "\\;"));
    } else {
        // Explorer does not understand the other slash.
        start.arg(path.replace('/', "\\"));
    }
    if let Err(e) = start.spawn() {
        eprintln!("could not open the project: {e}");
    }
}

/// Show a file in Explorer.
pub fn show_file(file: &Path) {
    use std::os::windows::process::CommandExt;
    // Explorer reads its command line in its own way: the quotes go around the file only.
    let _ = Command::new(folder("SystemRoot").join("explorer.exe")).raw_arg(format!("/select,\"{}\"", file.display())).spawn();
}

/// Open a web page in the browser, or a page of the Windows settings.
pub fn open_page(url: &str) {
    // SAFETY: only called with addresses that are part of this program.
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_is_always_there() {
        assert!(is_installed("windows.explorer") && !is_installed("com.apple.finder"));
        assert!(OPENERS.last().is_some_and(|o| is_installed(o.0)), "the default opener is the last one");
    }

    #[test]
    fn every_sound_is_a_wave_file() {
        for (name, _, _) in crate::settings::SOUNDS.iter().filter(|s| !["none", "default"].contains(&s.0)) {
            assert!(sound(name).is_some_and(|s| s.starts_with(b"RIFF")), "{name}");
        }
    }

    #[test]
    fn the_registry_keeps_what_is_written() {
        let key = format!(r"Software\DotCrew-test-{}", std::process::id());
        write_registry(&key, "Name", "한글 text");
        let read = read_text(&key, "Name");
        assert_eq!((read.as_deref(), read_number(&key, "Name")), (Some("한글 text"), None));
        remove_registry(&key);
        assert_eq!(read_text(&key, "Name"), None);
    }
}
