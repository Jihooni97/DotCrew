//! Speaking into a chat on Windows. Its own voice typing does all of it, in every language that it knows, and writes
//! into the field like a keyboard. What a program could use by itself knows no Korean. So this only opens it.

use crate::settings::{tr, Lang};
use crate::voice::{Heard, Trouble, Wake};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_H, VK_LWIN};

/// Windows looks for a field with the cursor. It gets there with the next picture.
const FIELD: Duration = Duration::from_millis(200);

pub struct Ear {
    begin: Option<Instant>,
}

fn key(key: VIRTUAL_KEY, up: bool) -> INPUT {
    let ki = KEYBDINPUT { wVk: key, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

impl Ear {
    pub fn new(_: Lang, wake: Wake) -> Ear {
        wake();
        Ear { begin: Some(Instant::now()) }
    }

    /// Clicked once more before it was open.
    pub fn stop(&mut self) {
        self.begin = None;
    }

    pub fn news(&mut self) -> Vec<Heard> {
        match self.begin {
            Some(begin) if begin.elapsed() < FIELD => return vec![],
            Some(_) => {
                self.begin = None;
                // SAFETY: Windows+H, pressed and let go. If Windows refuses, nothing happens.
                unsafe { SendInput(&[key(VK_LWIN, false), key(VK_H, false), key(VK_H, true), key(VK_LWIN, true)], size_of::<INPUT>() as i32) };
            }
            None => {}
        }
        // From here on the window of Windows says what goes on.
        vec![Heard::End]
    }
}

pub fn tip(lang: Lang) -> &'static str {
    tr(
        lang,
        "말로 입력하기 (Windows+H)\nWindows 음성 입력이 열려요. 소리는 Microsoft가 글로 바꾸고, DotCrew는 듣지 않아요",
        "Speak instead of typing (Windows+H)\nOpens the voice typing of Windows. Microsoft turns the sound into text, DotCrew does not hear it",
    )
}

pub fn settings_page(_: Trouble) -> Option<&'static str> {
    None
}
