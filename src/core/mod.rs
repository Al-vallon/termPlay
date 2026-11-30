//! Pure domain core. No `ratatui`, no `crossterm`, no mpv, no I/O, no async.
//! State transitions live in [`update`]; rendering and player backends consume
//! [`AppState`]. Everything crossing the boundary uses explicit types/errors.

#![allow(unused_imports)]

pub mod error;
pub mod event;
pub mod model;
pub mod player;
pub mod queue;
pub mod spectrum;
pub mod state;
pub mod update;

pub use error::CoreError;
pub use event::{AppEvent, Command, PlayerCommand};
pub use model::*;
pub use player::{PlaybackStatus, Player, PlayerError, PlayerEvent, Volume};
pub use queue::Queue;
pub use spectrum::SpectrumFrame;
pub use state::{AppState, Focus, PlaybackState, ThemeKind, UiMode};
pub use update::update;
