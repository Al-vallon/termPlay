//! Event separation.
//!
//! `InputEvent` (raw) → [`Command`] (intent) → [`AppEvent`] (to reducer) →
//! `update` → [`PlayerCommand`] (effects out). [`PlayerEvent`] (playback back in)
//! is a distinct channel. `Tick`/`Resize` are just app events. Rendering is
//! separate and pure.

use crate::core::player::PlayerEvent;

// Re-export player-command boundary type at event layer for convenience.
pub use crate::core::player::PlayerCommand;

/// Raw terminal input, before mapping to intent. (Crossterm-independent.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    Key(KeyInput),
    Resize { width: u16, height: u16 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyInput {
    pub code: KeyCode,
    pub modifiers: Modifiers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCode {
    Char(char),
    Enter,
    Esc,
    Backspace,
    Tab,
    BackTab,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

/// User intent. `update` matches on this; keys are mapped in `input`, never
/// hardcoded in the reducer. Configurable keymaps later target this enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    None,
    Quit,
    Up,
    Down,
    Left,
    Right,
    Select,
    TogglePause,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    Search,
    SearchInput(char),
    SearchBackspace,
    SearchSubmit,
    SearchCancel,
    Help,
    CycleTheme,
    // horizontal focus helpers
    FocusLeft,
    FocusRight,
    /// Check or uncheck "display video". Enter applies it to the selected track.
    ToggleDisplayVideo,
}

/// Events delivered to the pure reducer.
#[derive(Debug, Clone, PartialEq)]
pub enum AppEvent {
    Input(Command),
    Playback(PlayerEvent),
    Tick,
    Resize { width: u16, height: u16 },
    Quit,
}

/// Effects emitted by `update`, applied by `app` to the player. Keeps `update`
/// free of I/O. (No shared mutable state.)
#[derive(Debug, Clone, PartialEq)]
pub struct Effects {
    pub player: Vec<PlayerCommand>,
}

impl Effects {
    pub fn none() -> Self {
        Self { player: Vec::new() }
    }
    pub fn player(cmds: Vec<PlayerCommand>) -> Self {
        Self { player: cmds }
    }
}
