//! Keymap: raw [`KeyInput`] + [`UiMode`] → [`Command`].
//! Vim-first **and** arrow keys. Keys are mapped here, never hardcoded in
//! `update`. (Configurable `[keys]` is future work; defaults shipped.)

use crate::core::event::{Command, KeyCode, KeyInput};
use crate::core::state::UiMode;

pub fn map_key(key: KeyInput, mode: UiMode) -> Command {
    // Ctrl-C always quits, in any mode.
    if key.modifiers.ctrl && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('C')) {
        return Command::Quit;
    }

    match mode {
        UiMode::Search => map_search_key(key),
        UiMode::Help => map_help_key(key),
        UiMode::Normal => map_normal_key(key),
    }
}

fn map_normal_key(key: KeyInput) -> Command {
    match key.code {
        // quit
        KeyCode::Char('q') => Command::Quit,

        // Vim + arrows: vertical
        KeyCode::Char('j') | KeyCode::Down => Command::Down,
        KeyCode::Char('k') | KeyCode::Up => Command::Up,

        // Vim + arrows: horizontal
        KeyCode::Char('h') | KeyCode::Left => Command::Left,
        KeyCode::Char('l') | KeyCode::Right => Command::Right,

        // selection
        KeyCode::Enter => Command::Select,

        // playback
        KeyCode::Char(' ') => Command::TogglePause,
        KeyCode::Char('n') => Command::Next,
        KeyCode::Char('p') => Command::Previous,

        // volume
        KeyCode::Char('+') | KeyCode::Char('=') | KeyCode::Char(']') => Command::VolumeUp,
        KeyCode::Char('-') | KeyCode::Char('_') | KeyCode::Char('[') => Command::VolumeDown,

        // search hook
        KeyCode::Char('/') => Command::Search,

        // help
        KeyCode::Char('?') => Command::Help,

        // theme cycle (not required, but centralized adaptive theme is)
        KeyCode::Char('t') => Command::CycleTheme,

        KeyCode::Esc => Command::None,
        _ => Command::None,
    }
}

fn map_help_key(key: KeyInput) -> Command {
    match key.code {
        KeyCode::Char('q') => Command::Quit,
        KeyCode::Char('?') | KeyCode::Esc | KeyCode::Char('h') => Command::Help,
        _ => Command::None,
    }
}

fn map_search_key(key: KeyInput) -> Command {
    match key.code {
        KeyCode::Esc => Command::SearchCancel,
        KeyCode::Enter => Command::SearchSubmit,
        KeyCode::Backspace => Command::SearchBackspace,
        KeyCode::Char(c) => Command::SearchInput(c),
        _ => Command::None,
    }
}

/// Default keymap documentation (rendered in help). Kept next to logic.
pub const DEFAULT_KEYS: &[(&str, &str)] = &[
    ("j / ↓", "down"),
    ("k / ↑", "up"),
    ("h / ←", "left panel"),
    ("l / →", "right panel"),
    ("Enter", "select"),
    ("Space", "pause/resume"),
    ("n", "next"),
    ("p", "previous"),
    ("+ / -", "volume up/down"),
    ("/", "search (hook; milestone 1)"),
    ("?", "help"),
    ("t", "cycle theme"),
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
    fn vim_and_arrows_both_work() {
        assert_eq!(
            map_key(key(KeyCode::Char('j')), UiMode::Normal),
            Command::Down
        );
        assert_eq!(map_key(key(KeyCode::Down), UiMode::Normal), Command::Down);
        assert_eq!(
            map_key(key(KeyCode::Char('k')), UiMode::Normal),
            Command::Up
        );
        assert_eq!(map_key(key(KeyCode::Up), UiMode::Normal), Command::Up);
        assert_eq!(
            map_key(key(KeyCode::Char('h')), UiMode::Normal),
            Command::Left
        );
        assert_eq!(map_key(key(KeyCode::Left), UiMode::Normal), Command::Left);
        assert_eq!(
            map_key(key(KeyCode::Char('l')), UiMode::Normal),
            Command::Right
        );
        assert_eq!(map_key(key(KeyCode::Right), UiMode::Normal), Command::Right);
    }

    #[test]
    fn core_keys_map() {
        assert_eq!(
            map_key(key(KeyCode::Enter), UiMode::Normal),
            Command::Select
        );
        assert_eq!(
            map_key(key(KeyCode::Char(' ')), UiMode::Normal),
            Command::TogglePause
        );
        assert_eq!(
            map_key(key(KeyCode::Char('n')), UiMode::Normal),
            Command::Next
        );
        assert_eq!(
            map_key(key(KeyCode::Char('p')), UiMode::Normal),
            Command::Previous
        );
        assert_eq!(
            map_key(key(KeyCode::Char('q')), UiMode::Normal),
            Command::Quit
        );
        assert_eq!(
            map_key(key(KeyCode::Char('/')), UiMode::Normal),
            Command::Search
        );
        assert_eq!(
            map_key(key(KeyCode::Char('?')), UiMode::Normal),
            Command::Help
        );
    }

    #[test]
    fn ctrl_c_always_quits() {
        let k = KeyInput {
            code: KeyCode::Char('c'),
            modifiers: Modifiers {
                ctrl: true,
                ..Default::default()
            },
        };
        assert_eq!(map_key(k, UiMode::Search), Command::Quit);
        assert_eq!(map_key(k, UiMode::Help), Command::Quit);
        assert_eq!(map_key(k, UiMode::Normal), Command::Quit);
    }

    #[test]
    fn search_mode_captures_text() {
        assert_eq!(
            map_key(key(KeyCode::Char('a')), UiMode::Search),
            Command::SearchInput('a')
        );
        assert_eq!(
            map_key(key(KeyCode::Backspace), UiMode::Search),
            Command::SearchBackspace
        );
        assert_eq!(
            map_key(key(KeyCode::Esc), UiMode::Search),
            Command::SearchCancel
        );
        assert_eq!(
            map_key(key(KeyCode::Enter), UiMode::Search),
            Command::SearchSubmit
        );
    }
}
