//! Event separation.

pub use crate::core::player::PlayerCommand;
use crate::core::player::PlayerEvent;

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
    FocusLeft,
    FocusRight,
    ToggleDisplayVideo,
    ShowErrors,
    CloseErrors,
    ErrorUp,
    ErrorDown,
    ClearErrors,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AppEvent {
    Input(Command),
    Playback(PlayerEvent),
    Tick,
    Resize { width: u16, height: u16 },
    Quit,
}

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
