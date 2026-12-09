//! Keymap: raw [`KeyInput`] + [`UiMode`] → [`Command`]. Vim-first **and**
//! arrows. **Keys mapped here, never hardcoded in `update`.** M3: `Keymap`
//! structure + `[keys]` config (defaults; remappable subset). `Command` target.

use crate::config::KeysConfig;
use crate::core::event::{Command, KeyCode, KeyInput};
use crate::core::state::UiMode;

/// Configurable keymap. Defaults = Vim + arrows + requirements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keymap {
    pub keys: KeysConfig,
}

impl Keymap {
    pub fn new(keys: KeysConfig) -> Self {
        Self { keys }
    }

    pub fn map_key(&self, key: KeyInput, mode: UiMode) -> Command {
        if key.modifiers.ctrl && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('C')) {
            return Command::Quit;
        }

        match mode {
            UiMode::Search => self.map_search_key(key),
            UiMode::Help => self.map_help_key(key),
            UiMode::Errors => self.map_errors_key(key),
            UiMode::Normal => self.map_normal_key(key),
        }
    }

    fn map_normal_key(&self, key: KeyInput) -> Command {
        if matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
            return if key.modifiers.shift || matches!(key.code, KeyCode::BackTab) {
                Command::Left
            } else {
                Command::Right
            };
        }

        let k = &self.keys;
        if key_matches(&k.quit, key.code) {
            return Command::Quit;
        }
        if key_matches(&k.search, key.code) {
            return Command::Search;
        }
        if key_matches(&k.help, key.code) {
            return Command::Help;
        }
        if key_matches(&k.next, key.code) {
            return Command::Next;
        }
        if key_matches(&k.previous, key.code) {
            return Command::Previous;
        }
        if key_matches(&k.toggle_pause, key.code) {
            return Command::TogglePause;
        }
        if key_matches(&k.volume_up, key.code) {
            return Command::VolumeUp;
        }
        if key_matches(&k.volume_down, key.code) {
            return Command::VolumeDown;
        }
        if key_matches(&k.theme, key.code) {
            return Command::CycleTheme;
        }
        if key_matches(&k.select, key.code) {
            return Command::Select;
        }
        if key_matches(&k.up, key.code) || matches!(key.code, KeyCode::Up) {
            return Command::Up;
        }
        if key_matches(&k.down, key.code) || matches!(key.code, KeyCode::Down) {
            return Command::Down;
        }
        if key_matches(&k.left, key.code) || matches!(key.code, KeyCode::Left) {
            return Command::Left;
        }
        if key_matches(&k.right, key.code) || matches!(key.code, KeyCode::Right) {
            return Command::Right;
        }

        match key.code {
            KeyCode::Enter => Command::Select,
            KeyCode::Char(' ') => Command::TogglePause,
            KeyCode::Char('q') => Command::Quit,
            KeyCode::Char('n') => Command::Next,
            KeyCode::Char('p') => Command::Previous,
            KeyCode::Char('+') | KeyCode::Char('=') | KeyCode::Char(']') => Command::VolumeUp,
            KeyCode::Char('-') | KeyCode::Char('_') | KeyCode::Char('[') => Command::VolumeDown,
            KeyCode::Char('/') => Command::Search,
            KeyCode::Char('?') => Command::Help,
            KeyCode::Char('e') | KeyCode::Char('E') => Command::ShowErrors,
            KeyCode::Char('t') => Command::CycleTheme,
            KeyCode::Char('x') | KeyCode::Char('X') => Command::ToggleDisplayVideo,
            KeyCode::Char('j') | KeyCode::Down => Command::Down,
            KeyCode::Char('k') | KeyCode::Up => Command::Up,
            KeyCode::Char('h') | KeyCode::Left => Command::Left,
            KeyCode::Char('l') | KeyCode::Right => Command::Right,
            KeyCode::Esc => Command::None,
            _ => Command::None,
        }
    }

    fn map_help_key(&self, key: KeyInput) -> Command {
        match key.code {
            KeyCode::Char('q') => Command::Quit,
            KeyCode::Char('?') | KeyCode::Esc | KeyCode::Char('h') => Command::Help,
            KeyCode::Char('e') | KeyCode::Char('E') => Command::ShowErrors,
            _ => Command::None,
        }
    }

    fn map_errors_key(&self, key: KeyInput) -> Command {
        match key.code {
            KeyCode::Esc | KeyCode::Char('e') | KeyCode::Char('E') => Command::CloseErrors,
            KeyCode::Up | KeyCode::Char('k') => Command::ErrorUp,
            KeyCode::Down | KeyCode::Char('j') => Command::ErrorDown,
            KeyCode::Char('c') | KeyCode::Char('C') => Command::ClearErrors,
            _ => Command::None,
        }
    }

    fn map_search_key(&self, key: KeyInput) -> Command {
        match key.code {
            KeyCode::Esc => Command::SearchCancel,
            KeyCode::Enter => Command::SearchSubmit,
            KeyCode::Backspace => Command::SearchBackspace,
            KeyCode::Char(c) => Command::SearchInput(c),
            _ => Command::None,
        }
    }
}

impl Default for Keymap {
    fn default() -> Self {
        Self::new(KeysConfig::default())
    }
}

fn key_matches(name: &str, code: KeyCode) -> bool {
    let n = name.trim().to_lowercase();
    if n.is_empty() {
        return false;
    }
    match n.as_str() {
        "space" | "spc" => matches!(code, KeyCode::Char(' ')),
        "enter" | "return" => matches!(code, KeyCode::Enter),
        "esc" | "escape" => matches!(code, KeyCode::Esc),
        "backspace" => matches!(code, KeyCode::Backspace),
        "tab" => matches!(code, KeyCode::Tab),
        "up" => matches!(code, KeyCode::Up),
        "down" => matches!(code, KeyCode::Down),
        "left" => matches!(code, KeyCode::Left),
        "right" => matches!(code, KeyCode::Right),
        "home" => matches!(code, KeyCode::Home),
        "end" => matches!(code, KeyCode::End),
        _ => {
            let mut chars = n.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => {
                    matches!(code, KeyCode::Char(x) if x == c || x == c.to_ascii_uppercase())
                }
                _ => false,
            }
        }
    }
}

pub fn map_key(key: KeyInput, mode: UiMode) -> Command {
    Keymap::default().map_key(key, mode)
}

pub const DEFAULT_KEYS: &[(&str, &str)] = &[
    ("/help", "command list"),
    ("j / ↓", "down"),
    ("k / ↑", "up"),
    ("h / ←", "left panel"),
    ("l / →", "right panel"),
    ("Tab / Shift+Tab", "next / previous panel"),
    ("Enter", "play — applies display video"),
    ("Space", "pause/resume"),
    ("n", "next"),
    ("p", "previous"),
    ("+ / -", "volume up/down"),
    ("/", "youtube search or playlist URL"),
    ("e", "open session error list"),
    ("j / k", "navigate errors"),
    ("c", "clear errors"),
    ("?", "help"),
    ("t", "cycle theme"),
    ("x", "check display video"),
    ("q", "quit"),
    ("Ctrl-C", "quit"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::event::Modifiers;
    fn key(code: KeyCode) -> KeyInput {
        KeyInput {
            code,
            modifiers: Modifiers::default(),
        }
    }

    #[test]
    fn errors_mode_maps_navigation_and_close() {
        let km = Keymap::default();
        assert_eq!(
            km.map_key(key(KeyCode::Char('e')), UiMode::Normal),
            Command::ShowErrors
        );
        assert_eq!(
            km.map_key(key(KeyCode::Char('j')), UiMode::Errors),
            Command::ErrorDown
        );
        assert_eq!(
            km.map_key(key(KeyCode::Char('k')), UiMode::Errors),
            Command::ErrorUp
        );
        assert_eq!(
            km.map_key(key(KeyCode::Char('c')), UiMode::Errors),
            Command::ClearErrors
        );
        assert_eq!(
            km.map_key(key(KeyCode::Esc), UiMode::Errors),
            Command::CloseErrors
        );
    }
}
