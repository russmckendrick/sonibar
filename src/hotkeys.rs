//! Keyboard shortcuts that work whatever application is in front.
//!
//! The shortcuts themselves are in the settings; this registers them with
//! the system and reports when one is pressed. Registering is the only thing
//! here that touches the system, and nothing does it until [`install`] is
//! called, which UI tests never do.
//!
//! [`install`]: GlobalHotkeys::install

use std::collections::HashMap;
use std::str::FromStr as _;
use std::sync::{Arc, Mutex};

use anyhow::{Context as _, Result};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use crate::settings::Hotkeys;

/// What a shortcut does to the default room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    PlayPause,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
}

impl Action {
    pub const ALL: [Self; 5] = [
        Self::PlayPause,
        Self::Next,
        Self::Previous,
        Self::VolumeUp,
        Self::VolumeDown,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::PlayPause => "Play or pause",
            Self::Next => "Next track",
            Self::Previous => "Previous track",
            Self::VolumeUp => "Volume up",
            Self::VolumeDown => "Volume down",
        }
    }

    /// The shortcut the settings give this action.
    pub fn shortcut(self, hotkeys: &Hotkeys) -> &str {
        match self {
            Self::PlayPause => &hotkeys.play_pause,
            Self::Next => &hotkeys.next,
            Self::Previous => &hotkeys.previous,
            Self::VolumeUp => &hotkeys.volume_up,
            Self::VolumeDown => &hotkeys.volume_down,
        }
    }
}

/// A shortcut as written in the settings, set out for reading: `⌃⌥Space`
/// on macOS, `Ctrl+Alt+Space` elsewhere.
pub fn display(shortcut: &str) -> String {
    let mac = cfg!(target_os = "macos");
    let parts: Vec<String> = shortcut
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            let name = match part.to_uppercase().as_str() {
                "CTRL" | "CONTROL" => {
                    if mac {
                        "⌃"
                    } else {
                        "Ctrl"
                    }
                }
                "ALT" | "OPTION" => {
                    if mac {
                        "⌥"
                    } else {
                        "Alt"
                    }
                }
                "SHIFT" => {
                    if mac {
                        "⇧"
                    } else {
                        "Shift"
                    }
                }
                "CMD" | "COMMAND" | "SUPER" | "META" => {
                    if mac {
                        "⌘"
                    } else {
                        "Super"
                    }
                }
                "ARROWUP" | "UP" => "↑",
                "ARROWDOWN" | "DOWN" => "↓",
                "ARROWLEFT" | "LEFT" => "←",
                "ARROWRIGHT" | "RIGHT" => "→",
                _ => return part.strip_prefix("Key").unwrap_or(part).to_owned(),
            };
            name.to_owned()
        })
        .collect();
    parts.join(if mac { "" } else { "+" })
}

/// The shortcuts in the settings that can be understood, with what each
/// does, and those that cannot, as they were written.
pub fn bindings(hotkeys: &Hotkeys) -> (Vec<(Action, HotKey)>, Vec<String>) {
    let mut understood = Vec::new();
    let mut rejected = Vec::new();
    for action in Action::ALL {
        let shortcut = action.shortcut(hotkeys).trim();
        if shortcut.is_empty() {
            continue;
        }
        match HotKey::from_str(shortcut) {
            Ok(hotkey) => understood.push((action, hotkey)),
            Err(_) => rejected.push(shortcut.to_owned()),
        }
    }
    (understood, rejected)
}

/// The shortcuts registered with the system. Dropping it releases them.
pub struct GlobalHotkeys {
    manager: GlobalHotKeyManager,
    registered: Vec<HotKey>,
    /// Which action each registered shortcut stands for, shared with the
    /// handler the system calls.
    actions: Arc<Mutex<HashMap<u32, Action>>>,
}

impl GlobalHotkeys {
    /// Starts listening for shortcuts, with none registered yet. Must be
    /// called on the main thread.
    pub fn install(pressed: async_channel::Sender<Action>) -> Result<Self> {
        let manager =
            GlobalHotKeyManager::new().context("this system has no global shortcuts to offer")?;
        let actions: Arc<Mutex<HashMap<u32, Action>>> = Arc::default();

        let lookup = actions.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state() != HotKeyState::Pressed {
                return;
            }
            let action = lookup
                .lock()
                .ok()
                .and_then(|actions| actions.get(&event.id()).copied());
            if let Some(action) = action {
                let _ = pressed.try_send(action);
            }
        }));

        Ok(Self {
            manager,
            registered: Vec::new(),
            actions,
        })
    }

    /// Registers the shortcuts the settings ask for, in place of whatever
    /// was registered before. Returns the ones that could not be: written in
    /// a way that is not understood, or already taken by something else.
    pub fn apply(&mut self, hotkeys: &Hotkeys) -> Vec<String> {
        if !self.registered.is_empty() {
            let _ = self.manager.unregister_all(&self.registered);
            self.registered.clear();
        }
        let mut actions = match self.actions.lock() {
            Ok(actions) => actions,
            Err(poisoned) => poisoned.into_inner(),
        };
        actions.clear();
        if !hotkeys.enabled {
            return Vec::new();
        }

        let (understood, mut failed) = bindings(hotkeys);
        for (action, hotkey) in understood {
            match self.manager.register(hotkey) {
                Ok(()) => {
                    actions.insert(hotkey.id(), action);
                    self.registered.push(hotkey);
                }
                Err(error) => {
                    tracing::warn!("could not register a shortcut: {error}");
                    failed.push(action.shortcut(hotkeys).to_owned());
                }
            }
        }
        failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_shortcuts_are_all_understood() {
        let (understood, rejected) = bindings(&Hotkeys::default());
        assert_eq!(rejected, Vec::<String>::new());
        let actions: Vec<Action> = understood.iter().map(|(action, _)| *action).collect();
        assert_eq!(actions, Action::ALL);
        // No two actions share a shortcut.
        let mut ids: Vec<u32> = understood.iter().map(|(_, hotkey)| hotkey.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), Action::ALL.len());
    }

    #[test]
    fn empty_shortcuts_are_skipped_and_bad_ones_reported() {
        let hotkeys = Hotkeys {
            next: String::new(),
            previous: "ctrl+NotAKey".to_owned(),
            volume_up: "MediaPlayPause".to_owned(),
            ..Hotkeys::default()
        };
        let (understood, rejected) = bindings(&hotkeys);
        assert_eq!(rejected, ["ctrl+NotAKey"]);
        let actions: Vec<Action> = understood.iter().map(|(action, _)| *action).collect();
        assert_eq!(
            actions,
            [Action::PlayPause, Action::VolumeUp, Action::VolumeDown]
        );
    }

    #[test]
    fn shortcuts_are_set_out_for_reading() {
        let shown = display("ctrl+alt+ArrowUp");
        if cfg!(target_os = "macos") {
            assert_eq!(shown, "⌃⌥↑");
            assert_eq!(display("cmd+shift+KeyN"), "⌘⇧N");
        } else {
            assert_eq!(shown, "Ctrl+Alt+↑");
            assert_eq!(display("cmd+shift+KeyN"), "Super+Shift+N");
        }
    }
}
