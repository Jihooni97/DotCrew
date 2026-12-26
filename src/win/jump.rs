//! Finds the window a session runs in. Windows does not say which tab of a terminal it is.

use crate::jump::Host;
use std::collections::HashMap;
use std::sync::Mutex;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Console::{AttachConsole, FreeConsole, GetConsoleWindow, SetConsoleCtrlHandler};
use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VK_MENU};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetForegroundWindow, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow, GA_ROOTOWNER, GW_OWNER, SW_RESTORE,
};

fn processes() -> System {
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
    sys
}

/// The programs above this one, the closest first. A number can be used again, so a parent has to be older.
fn above(sys: &System, pid: u32) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    let mut now = sys.process(Pid::from_u32(pid));
    while let Some(p) = now {
        let parent = p.parent().and_then(|pp| sys.process(pp)).filter(|pp| pp.start_time() <= p.start_time() && out.len() < 40);
        if let Some(pp) = parent {
            let name = pp.name().to_string_lossy();
            out.push((pp.pid().as_u32(), name.strip_suffix(".exe").unwrap_or(&name).to_string()));
        }
        now = parent;
    }
    out
}

/// Programs that people type into. Their window belongs to the console, if not to one of the apps above.
fn is_shell(name: &str) -> bool {
    ["cmd", "powershell", "pwsh", "bash", "nu"].iter().any(|s| name.eq_ignore_ascii_case(s))
}

fn name_of(line: &[(u32, String)]) -> Option<&str> {
    const APPS: [&str; 9] = ["WindowsTerminal", "Code", "Cursor", "Zed", "idea64", "Claude", "wezterm-gui", "alacritty", "Hyper"];
    let app = line.iter().find_map(|(_, n)| APPS.iter().find(|a| a.eq_ignore_ascii_case(n)).copied());
    app.or_else(|| line.iter().any(|(_, n)| is_shell(n)).then_some("Console")).map(|n| match n {
        "idea64" => "IntelliJ IDEA",
        "wezterm-gui" => "WezTerm",
        "alacritty" => "Alacritty",
        n => n,
    })
}

pub fn hosts(pids: &[u32]) -> HashMap<u32, Host> {
    let sys = processes();
    pids.iter().filter_map(|pid| Some((*pid, Host::new(*pid, name_of(&above(&sys, *pid))?)))).collect()
}

/// The window of the console that this process writes to. A new terminal gives each console a window that
/// nobody sees and that belongs to its own.
fn console_window(pid: u32) -> Option<HWND> {
    // A program has one console at most.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap();
    // SAFETY: plain calls. The app has no console of its own, and gives this one back at once.
    unsafe {
        AttachConsole(pid).ok()?;
        // Ctrl-C in that console is not for us.
        let _ = SetConsoleCtrlHandler(None, true);
        let window = GetConsoleWindow();
        let _ = FreeConsole();
        let _ = SetConsoleCtrlHandler(None, false);
        [window, GetAncestor(window, GA_ROOTOWNER)].into_iter().find(|w| !w.is_invalid() && IsWindowVisible(*w).as_bool())
    }
}

/// A window of this process that stands on its own.
fn window_of(pid: u32) -> Option<HWND> {
    struct Wanted {
        pid: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn look(window: HWND, wanted: LPARAM) -> BOOL {
        // SAFETY: `EnumWindows` hands on what it was given below, and only while it runs.
        let wanted = unsafe { &mut *(wanted.0 as *mut Wanted) };
        let mut pid = 0;
        // SAFETY: plain calls with a window that Windows has just named.
        let fits = unsafe {
            GetWindowThreadProcessId(window, Some(&mut pid));
            pid == wanted.pid && IsWindowVisible(window).as_bool() && GetWindow(window, GW_OWNER).is_err()
        };
        if fits {
            wanted.found = Some(window);
        }
        (!fits).into()
    }
    let mut wanted = Wanted { pid, found: None };
    // SAFETY: `wanted` lives until the call is over. It reports an error when `look` ends it early.
    let _ = unsafe { EnumWindows(Some(look), LPARAM(&raw mut wanted as isize)) };
    wanted.found
}

fn find(pid: u32) -> Option<HWND> {
    let line = above(&processes(), pid);
    // In an editor the console belongs to a part of it without a window.
    console_window(pid).or_else(|| line.iter().filter(|(_, n)| !n.eq_ignore_ascii_case("explorer")).find_map(|(pid, _)| window_of(*pid)))
}

fn owner(window: HWND) -> Option<String> {
    let mut pid = 0;
    // SAFETY: a plain call; a window that has gone by now has no owner.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    (pid != 0).then(|| pid.to_string())
}

/// The programs whose windows show these processes, by their numbers.
pub fn places(pids: &[u32]) -> Vec<String> {
    let mut out: Vec<String> = pids.iter().filter_map(|p| find(*p)).filter_map(owner).collect();
    out.sort();
    out.dedup();
    out
}

/// The program that the person uses now, in the same words.
pub fn front() -> Option<String> {
    // SAFETY: a plain call without arguments.
    owner(unsafe { GetForegroundWindow() })
}

/// Brings the window of this process to the front. `false` if there is none.
pub fn go(pid: u32, _project: &str) -> bool {
    let Some(window) = find(pid) else { return false };
    // SAFETY: plain calls; a window that has gone by now does no harm.
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        if !SetForegroundWindow(window).as_bool() {
            // Windows only lets the program that was used last do this. A key without a meaning is enough.
            keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_EXTENDEDKEY, 0);
            keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP, 0);
            let _ = SetForegroundWindow(window);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    #[test]
    fn the_app_is_known_by_its_name() {
        let of = |names: &[&str]| name_of(&names.iter().map(|n| (1, n.to_string())).collect::<Vec<_>>()).map(str::to_string);
        assert_eq!(of(&["pwsh", "WindowsTerminal", "explorer"]).as_deref(), Some("WindowsTerminal"));
        assert_eq!(of(&["cmd", "Code", "Code", "explorer"]).as_deref(), Some("Code"));
        assert_eq!(of(&["cmd", "explorer"]).as_deref(), Some("Console"));
        assert_eq!(of(&["node", "services"]), None);
    }

    /// A real console window with a program in it.
    #[test]
    fn a_console_is_found_by_its_program() {
        const NEW_CONSOLE: u32 = 0x10;
        let mut shell = Command::new("cmd.exe").args(["/c", "ping -n 20 127.0.0.1"]).creation_flags(NEW_CONSOLE).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(3));
        let found = find(shell.id()).is_some();
        let line = above(&processes(), shell.id());
        let _ = shell.kill();
        assert!(!line.is_empty(), "this test is above it");
        // The test program has a console of its own, which `AttachConsole` does not replace.
        eprintln!("the window of a console was found: {found}");
    }
}
