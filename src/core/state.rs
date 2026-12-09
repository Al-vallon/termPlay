//! Central application state. Single owner; no shared mutable state.

use crate::core::model::*;
use crate::core::player::{PlaybackStatus, Volume};
use crate::core::queue::Queue;
use crate::core::spectrum::SpectrumFrame;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    Dark,
    Light,
    Adaptive,
    Custom,
    Hacker,
    Synthwave,
}
impl ThemeKind {
    pub fn cycle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Adaptive,
            Self::Adaptive => Self::Custom,
            Self::Custom => Self::Hacker,
            Self::Hacker => Self::Synthwave,
            Self::Synthwave => Self::Dark,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::Adaptive => "adaptive",
            Self::Custom => "custom",
            Self::Hacker => "hacker",
            Self::Synthwave => "synthwave",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_lowercase().as_str() {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            "adaptive" => Some(Self::Adaptive),
            "custom" => Some(Self::Custom),
            "hacker" => Some(Self::Hacker),
            "synthwave" => Some(Self::Synthwave),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Left,
    Center,
    Right,
    Bottom,
}
impl Focus {
    pub fn left(self) -> Self {
        match self {
            Self::Left => Self::Left,
            Self::Center => Self::Left,
            Self::Right => Self::Center,
            Self::Bottom => Self::Right,
        }
    }
    pub fn right(self) -> Self {
        match self {
            Self::Left => Self::Center,
            Self::Center => Self::Right,
            Self::Right => Self::Bottom,
            Self::Bottom => Self::Bottom,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiMode {
    Normal,
    Search,
    Help,
    Errors,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppErrorRecord {
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackState {
    pub status: PlaybackStatus,
    pub current: Option<QueueEntryId>,
    pub position: Duration,
    pub duration: Option<Duration>,
}
impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            status: PlaybackStatus::Stopped,
            current: None,
            position: Duration::ZERO,
            duration: None,
        }
    }
}
impl PlaybackState {
    pub fn progress(&self) -> f64 {
        match self.duration {
            Some(duration) if !duration.is_zero() => {
                (self.position.as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub library: Vec<Track>,
    pub queue: Queue,
    pub playback: PlaybackState,
    pub volume: Volume,
    pub theme_kind: ThemeKind,
    pub focus: Focus,
    pub mode: UiMode,
    pub search_query: String,
    pub size: (u16, u16),
    pub spectrum: SpectrumFrame,
    pub status_line: String,
    pub results_query: String,
    pub capture_note: String,
    pub should_quit: bool,
    pub simulated: bool,
    pub tick: u64,
    pub no_color: bool,
    pub unicode: bool,
    pub visualizer_enabled: bool,
    pub origin: LibraryOrigin,
    pub youtube_ready: bool,
    pub local_count: usize,
    pub display_video: bool,
    pub errors: Vec<AppErrorRecord>,
    pub error_selected: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryOrigin {
    YouTube,
    Playlist,
    Local,
    Samples,
}

impl AppState {
    pub fn new_mock() -> Self {
        let tracks = mock_tracks();
        let entries = tracks
            .iter()
            .enumerate()
            .map(|(index, track)| QueueEntry {
                id: QueueEntryId(format!("q{index}")),
                track: track.clone(),
            })
            .collect();
        Self {
            library: tracks,
            queue: Queue::new(entries),
            playback: PlaybackState::default(),
            volume: Volume::default(),
            theme_kind: ThemeKind::Adaptive,
            focus: Focus::Center,
            mode: UiMode::Normal,
            search_query: String::new(),
            size: (80, 24),
            spectrum: SpectrumFrame::default(),
            status_line: "Milestone 1 — SIMULATED playback; no real audio. ? for help.".into(),
            results_query: String::new(),
            capture_note: String::new(),
            should_quit: false,
            simulated: true,
            tick: 0,
            no_color: false,
            unicode: true,
            visualizer_enabled: true,
            origin: LibraryOrigin::Samples,
            youtube_ready: false,
            local_count: 0,
            display_video: false,
            errors: Vec::new(),
            error_selected: 0,
        }
    }

    pub fn push_error(&mut self, message: impl Into<String>) {
        const MAX_ERRORS: usize = 100;
        self.errors.push(AppErrorRecord {
            message: message.into(),
        });
        if self.errors.len() > MAX_ERRORS {
            self.errors.remove(0);
        }
        self.error_selected = self.errors.len().saturating_sub(1);
    }

    pub fn new_local(tracks: Vec<Track>) -> Self {
        let mut state = Self::new_mock();
        state.local_count = tracks.len();
        state.replace_library(tracks, "local-q");
        state.simulated = false;
        state.origin = LibraryOrigin::Local;
        state.status_line = "local files — / to search YouTube, or paste a playlist URL".into();
        state
    }

    pub fn replace_library(&mut self, tracks: Vec<Track>, id_prefix: &str) {
        self.queue = Queue::from_tracks(&tracks, id_prefix);
        self.library = tracks;
    }

    pub fn append_library(&mut self, tracks: Vec<Track>, id_prefix: &str) {
        let appended = self.queue.append_tracks(tracks, id_prefix);
        self.library.extend(appended);
    }
}

pub fn mock_tracks() -> Vec<Track> {
    let data = [
        (
            "m1",
            "Ferris Theme",
            "Rustacean Orchestra",
            "Rust Symphony",
            183,
        ),
        (
            "m2",
            "Borrow Checker Blues",
            "Ownership Quartet",
            "Lifetimes",
            214,
        ),
        (
            "m3",
            "Zero-Cost Abstractions",
            "Monomorph Mix",
            "Optimized",
            258,
        ),
        ("m4", "Async Lullaby", "Tokio Trio", "Reactor Dreams", 196),
        ("m5", "Cargo Nights", "The Builders", "Lockfile", 172),
        ("m6", "Unsafe (Do Not Use)", "FFI Folk", "Boundary", 241),
        ("m7", "Clippy's Advice", "Lint Ensemble", "Pedantic", 199),
        ("m8", "Heap and Stack", "Memory Choir", "Allocation", 227),
    ];
    data.iter()
        .map(|(id, title, artist, album, seconds)| Track {
            id: TrackId((*id).into()),
            title: (*title).into(),
            artists: vec![Artist {
                name: (*artist).into(),
            }],
            album: Some((*album).into()),
            duration: Some(Duration::from_secs(*seconds)),
            source: Source::Mock,
            kind: TrackKind::Audio,
            provider: ProviderData::Mock,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_library_syncs_queue() {
        let mut state = AppState::new_mock();
        let tracks = mock_tracks();
        state.replace_library(tracks.clone(), "search-q");
        assert_eq!(state.library.len(), tracks.len());
        assert_eq!(state.queue.len(), tracks.len());
    }

    #[test]
    fn append_library_preserves_selection_and_skips_duplicates() {
        let mut state = AppState::new_mock();
        state.queue.selected = 3;
        let mut extra = state.library[0].clone();
        extra.id = TrackId("extra".into());
        let duplicate = state.library[1].clone();
        let before = state.library.len();
        state.append_library(vec![duplicate, extra], "search-q");
        assert_eq!(state.queue.selected, 3);
        assert_eq!(state.library.len(), before + 1);
        assert_eq!(state.queue.len(), before + 1);
    }
}
