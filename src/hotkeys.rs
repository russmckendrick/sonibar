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

    /// Gives this action a shortcut, taking it from any other action that
    /// had it: one shortcut cannot do two things. Empty leaves it with none.
    pub fn set_shortcut(self, hotkeys: &mut Hotkeys, shortcut: &str) {
        if !shortcut.is_empty() {
            let wanted = HotKey::from_str(shortcut).ok().map(|hotkey| hotkey.id());
            for other in Self::ALL {
                let theirs = HotKey::from_str(other.shortcut(hotkeys).trim())
                    .ok()
                    .map(|hotkey| hotkey.id());
                if other != self && wanted.is_some() && theirs == wanted {
                    *other.slot(hotkeys) = String::new();
                }
            }
        }
        *self.slot(hotkeys) = shortcut.to_owned();
    }

    fn slot(self, hotkeys: &mut Hotkeys) -> &mut String {
        match self {
            Self::PlayPause => &mut hotkeys.play_pause,
            Self::Next => &mut hotkeys.next,
            Self::Previous => &mut hotkeys.previous,
            Self::VolumeUp => &mut hotkeys.volume_up,
            Self::VolumeDown => &mut hotkeys.volume_down,
        }
    }
}

/// The keys held down with a pressed key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    /// Command on macOS, the Windows or Super key elsewhere.
    pub platform: bool,
}

/// A pressed key, as the window reports it, written the way the settings
/// keep a shortcut: `ctrl+alt+KeyN`. `None` for a key that cannot be a
/// shortcut, or one pressed without Control, Alt or Command: a global
/// shortcut on a bare or shifted key would take that key away from typing
/// everywhere. Function keys are the exception.
pub fn written(key: &str, held: Held) -> Option<String> {
    let name = match key {
        "space" => "Space".to_owned(),
        "up" => "ArrowUp".to_owned(),
        "down" => "ArrowDown".to_owned(),
        "left" => "ArrowLeft".to_owned(),
        "right" => "ArrowRight".to_owned(),
        "enter" => "Enter".to_owned(),
        "tab" => "Tab".to_owned(),
        "home" => "Home".to_owned(),
        "end" => "End".to_owned(),
        "pageup" => "PageUp".to_owned(),
        "pagedown" => "PageDown".to_owned(),
        "-" => "Minus".to_owned(),
        "=" => "Equal".to_owned(),
        "[" => "BracketLeft".to_owned(),
        "]" => "BracketRight".to_owned(),
        ";" => "Semicolon".to_owned(),
        "'" => "Quote".to_owned(),
        "," => "Comma".to_owned(),
        "." => "Period".to_owned(),
        "/" => "Slash".to_owned(),
        "\\" => "Backslash".to_owned(),
        "`" => "Backquote".to_owned(),
        _ => {
            let mut letters = key.chars();
            match (letters.next(), letters.as_str()) {
                (Some(letter), "") if letter.is_ascii_alphabetic() => {
                    format!("Key{}", letter.to_ascii_uppercase())
                }
                (Some(digit), "") if digit.is_ascii_digit() => format!("Digit{digit}"),
                (Some('f'), number)
                    if number.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)) =>
                {
                    format!("F{number}")
                }
                _ => return None,
            }
        }
    };
    let function_key = name.starts_with('F') && name[1..].parse::<u8>().is_ok();
    if !(held.control || held.alt || held.platform || function_key) {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for (down, modifier) in [
        (held.control, "ctrl"),
        (held.alt, "alt"),
        (held.shift, "shift"),
        (held.platform, "cmd"),
    ] {
        if down {
            parts.push(modifier);
        }
    }
    parts.push(&name);
    let shortcut = parts.join("+");
    // Only what the system will be able to register is worth keeping.
    HotKey::from_str(&shortcut).is_ok().then_some(shortcut)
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
        // While one is being chosen, pressing a shortcut must reach the
        // window choosing it, and not do what the shortcut does.
        if !hotkeys.enabled || hotkeys.choosing {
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
    fn a_pressed_key_is_written_as_the_settings_keep_it() {
        let held = Held {
            control: true,
            alt: true,
            ..Held::default()
        };
        assert_eq!(written("space", held).as_deref(), Some("ctrl+alt+Space"));
        assert_eq!(written("n", held).as_deref(), Some("ctrl+alt+KeyN"));
        assert_eq!(written("7", held).as_deref(), Some("ctrl+alt+Digit7"));
        assert_eq!(written("up", held).as_deref(), Some("ctrl+alt+ArrowUp"));
        assert_eq!(written("/", held).as_deref(), Some("ctrl+alt+Slash"));
        let everything = Held {
            control: true,
            alt: true,
            shift: true,
            platform: true,
        };
        assert_eq!(
            written("k", everything).as_deref(),
            Some("ctrl+alt+shift+cmd+KeyK")
        );
        // A bare or shifted key would be taken away from typing everywhere.
        assert_eq!(written("n", Held::default()), None);
        let shifted = Held {
            shift: true,
            ..Held::default()
        };
        assert_eq!(written("n", shifted), None);
        // A function key is fine on its own.
        assert_eq!(written("f9", Held::default()).as_deref(), Some("F9"));
        assert_eq!(written("f99", held), None);
        // Keys that are not a shortcut's to take.
        assert_eq!(written("escape", held), None);
        assert_eq!(written("shift", held), None);

        // Everything written is something the system can be asked for.
        for key in [
            "a", "z", "0", "9", "f1", "f24", "-", "=", "[", "]", ";", "'", ",", ".", "/", "\\",
            "`", "enter", "tab", "home", "end", "pageup", "pagedown",
        ] {
            assert!(written(key, held).is_some(), "{key}");
        }
    }

    #[test]
    fn a_shortcut_given_to_one_action_is_taken_from_another() {
        let mut hotkeys = Hotkeys::default();
        // Written differently, it is still the same keys.
        Action::Next.set_shortcut(&mut hotkeys, "alt+ctrl+Space");
        assert_eq!(hotkeys.next, "alt+ctrl+Space");
        assert_eq!(hotkeys.play_pause, "");
        assert_eq!(hotkeys.previous, Hotkeys::default().previous);

        Action::Next.set_shortcut(&mut hotkeys, "");
        assert_eq!(hotkeys.next, "");
        // Two actions may both have none.
        assert_eq!(hotkeys.play_pause, "");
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
