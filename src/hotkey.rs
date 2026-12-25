//! A key that works everywhere: it opens the card, and pressed once more it goes to whoever waits.

use crate::settings::{here, tr, Lang};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use serde::{Deserialize, Serialize};

/// Off until the person chooses one: a key that DotCrew takes no longer reaches other programs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shortcut {
    #[default]
    Off,
    D,
    J,
    K,
}

impl Shortcut {
    pub const ALL: [Shortcut; 4] = [Shortcut::Off, Shortcut::D, Shortcut::J, Shortcut::K];

    pub fn name(self, lang: Lang) -> &'static str {
        match self {
            Shortcut::Off => tr(lang, "안 함", "None"),
            Shortcut::D => here("Ctrl+Option+D", "Ctrl+Alt+D"),
            Shortcut::J => here("Ctrl+Option+J", "Ctrl+Alt+J"),
            Shortcut::K => here("Ctrl+Option+K", "Ctrl+Alt+K"),
        }
    }

    fn key(self) -> Option<HotKey> {
        let code = match self {
            Shortcut::Off => return None,
            Shortcut::D => Code::KeyD,
            Shortcut::J => Code::KeyJ,
            Shortcut::K => Code::KeyK,
        };
        Some(HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), code))
    }
}

/// Listens for one key at a time. Lives on the main thread, where also the card is.
#[derive(Default)]
pub struct Keys {
    manager: Option<GlobalHotKeyManager>,
    wanted: Shortcut,
    taken: bool,
}

impl Keys {
    pub fn set(&mut self, wanted: Shortcut) {
        if wanted == self.wanted {
            return;
        }
        // Also lets go of the key before.
        (self.manager, self.wanted, self.taken) = (None, wanted, false);
        let Some(key) = wanted.key() else { return };
        // The system calls this on the main thread.
        GlobalHotKeyEvent::set_event_handler(Some(|e: GlobalHotKeyEvent| {
            if e.state == HotKeyState::Pressed {
                crate::menubar::by_key();
            }
        }));
        let manager = GlobalHotKeyManager::new().and_then(|m| m.register(key).map(|()| m));
        match manager {
            Ok(m) => self.manager = Some(m),
            Err(e) => {
                eprintln!("could not listen for {}: {e}", wanted.name(Lang::En));
                self.taken = true;
            }
        }
    }

    /// Another program has this key.
    pub fn is_taken(&self) -> bool {
        self.taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_is_another_key() {
        let keys: std::collections::HashSet<_> = Shortcut::ALL.iter().map(|s| s.key().map(|k| k.id())).collect();
        assert_eq!(keys.len(), Shortcut::ALL.len());
        assert_eq!(Shortcut::default().key(), None);
        assert!(Shortcut::ALL.iter().all(|s| !s.name(Lang::Ko).is_empty()));
    }
}
