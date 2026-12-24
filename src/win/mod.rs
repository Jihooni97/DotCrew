//! Everything that only Windows has. `mac` has the same names for a Mac.

pub mod install;
pub mod menubar;
pub mod notify;
mod panel;
pub mod services;

use windows::core::w;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

/// The name under which Windows knows the app: for notifications and the taskbar.
const APP_ID: windows::core::PCWSTR = w!("Jihooni97.DotCrew");

/// Call first. `false` if DotCrew already runs: a closed window leaves it in the taskbar, so people start
/// it again to see it. That one shows its window then, and this one has to end. After an update the old
/// version is still there for a moment.
pub fn start(updated: bool) -> bool {
    // SAFETY: plain calls with constants; the event lives as long as the program.
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(APP_ID);
        let Ok(show) = CreateEventW(None, false, false, w!("Local\\DotCrew-show-window")) else { return true };
        if GetLastError() == ERROR_ALREADY_EXISTS && !updated {
            // Only the program the person just started may let another one come to the front.
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = SetEvent(show);
            return false;
        }
        let show = show.0 as usize;
        std::thread::spawn(move || loop {
            WaitForSingleObject(windows::Win32::Foundation::HANDLE(show as _), INFINITE);
            menubar::show_app();
        });
    }
    true
}
