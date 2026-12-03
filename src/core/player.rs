//! Player adapter boundary (milestone 1).
//!
//! `core` never depends on mpv. Concrete backends (`SimulatedPlayer`, later
//! `MpvPlayer`) implement [`Player`]; the app only speaks [`PlayerCommand`] /
//! [`PlayerEvent`] and core types. Playback failures are **not** panics; they
//! are [`PlayerError`] + [`PlayerEvent::Error`] + [`PlaybackStatus::Error`].

use std::fmt;
use std::time::Duration;

use crate::core::model::PlaybackResource;

/// Explicit playback error. (No shell, no panic across the boundary.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerError {
    /// Resource unavailable / cannot be loaded.
    Unavailable(String),
    LoadFailed(String),
    Unsupported,
    /// IPC/protocol error (future mpv).
    Ipc(String),
    Timeout,
    NotConnected,
    /// Backend process terminated unexpectedly (future mpv).
    ProcessTerminated,
    Shutdown,
    Other(String),
}

impl fmt::Display for PlayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlayerError::Unavailable(m) => write!(f, "unavailable: {m}"),
            PlayerError::LoadFailed(m) => write!(f, "load failed: {m}"),
            PlayerError::Unsupported => write!(f, "unsupported operation"),
            PlayerError::Ipc(m) => write!(f, "ipc error: {m}"),
            PlayerError::Timeout => write!(f, "timeout"),
            PlayerError::NotConnected => write!(f, "not connected"),
            PlayerError::ProcessTerminated => write!(f, "process terminated"),
            PlayerError::Shutdown => write!(f, "shutdown"),
            PlayerError::Other(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for PlayerError {}

/// Playback status. Explicit; no hidden shared state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackStatus {
    Stopped,
    Loading,
    Playing,
    Paused,
    Buffering,
    Ended,
    Error,
}

/// Clamped volume `0..=100`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Volume(pub u8);

impl Volume {
    pub const MAX: u8 = 100;
    pub const STEP: u8 = 5;

    pub fn new(value: u8) -> Self {
        Volume(value.min(Self::MAX))
    }

    pub fn saturating_add_step(self) -> Self {
        Volume::new(self.0.saturating_add(Self::STEP).min(Self::MAX))
    }

    pub fn saturating_sub_step(self) -> Self {
        Volume(self.0.saturating_sub(Self::STEP))
    }

    pub fn percent(self) -> u8 {
        self.0
    }
}

impl Default for Volume {
    fn default() -> Self {
        Volume(80)
    }
}

/// App → player. The pure [`update`](crate::core::update::update) emits these;
/// the app applies them. Core does not call the backend directly.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerCommand {
    Load(PlaybackResource),
    Play,
    Pause,
    Resume,
    TogglePause,
    Stop,
    SeekTo(Duration),
    SeekBy(f64),
    Next,
    Previous,
    SetVolume(Volume),
    Shutdown,
}

/// Player → app. Playback events are separated from user input/app events.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    Started,
    Paused,
    Resumed,
    Stopped,
    PositionChanged(Duration),
    DurationKnown(Duration),
    Seeked(Duration),
    Buffering(bool),
    TrackEnded,
    NextRequested,
    PreviousRequested,
    VolumeChanged(Volume),
    Error(PlayerError),
    ProcessTerminated,
    Reconnected,
    /// M6 internet radio ICY stream title (mpv `metadata`.icy-title / `icy-title`).
    StreamTitle(String),
}

/// Isolated player adapter. Object-safe; no mpv types. Synchronous methods
/// return `Result`; events are delivered out-of-band via [`Player::drain_events`]
/// so a blocking backend can run internally without rewriting UI/state.
/// [`Player::tick`] is a no-op for real backends; `SimulatedPlayer` uses it.
pub trait Player {
    /// Poll a new backend process id (after recovery). Default: none.
    fn poll_pid(&self) -> Option<u32> {
        None
    }
    fn load(&mut self, resource: &PlaybackResource) -> Result<(), PlayerError>;
    fn play(&mut self) -> Result<(), PlayerError>;
    fn pause(&mut self) -> Result<(), PlayerError>;
    fn resume(&mut self) -> Result<(), PlayerError>;
    fn toggle_pause(&mut self) -> Result<(), PlayerError>;
    fn stop(&mut self) -> Result<(), PlayerError>;
    fn seek_to(&mut self, position: Duration) -> Result<(), PlayerError>;
    fn seek_by(&mut self, delta_seconds: f64) -> Result<(), PlayerError>;
    /// Request next track. Selection is queue-level; backend emits
    /// `PlayerEvent::NextRequested`. (Supported; app may use `PlayerCommand::Next`.)
    fn next(&mut self) -> Result<(), PlayerError>;
    /// Request previous track. See [`Player::next`].
    fn previous(&mut self) -> Result<(), PlayerError>;
    fn set_volume(&mut self, volume: Volume) -> Result<(), PlayerError>;
    fn volume(&self) -> Volume;
    fn status(&self) -> PlaybackStatus;
    fn position(&self) -> Option<Duration>;
    fn duration(&self) -> Option<Duration>;
    /// Per-frame hook. Real backends ignore it; `SimulatedPlayer` advances.
    fn tick(&mut self, _dt: Duration) {}
    /// Drain queued [`PlayerEvent`]s. Never blocks.
    fn drain_events(&mut self) -> Vec<PlayerEvent>;
    /// Cleanup. Kills/reaps backend (future mpv); removes temp artifacts.
    fn shutdown(&mut self) -> Result<(), PlayerError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_clamps() {
        assert_eq!(Volume::new(255).percent(), 100);
        assert_eq!(Volume::new(0).saturating_sub_step().percent(), 0);
        assert_eq!(Volume::new(98).saturating_add_step().percent(), 100);
        assert_eq!(Volume::new(50).saturating_add_step().percent(), 55);
    }
}
