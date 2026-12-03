//! Central application state. Single owner; no shared mutable state.
//! `update` mutates a `&mut AppState`; rendering takes `&AppState`.

use std::time::Duration;

use crate::core::model::*;
use crate::core::player::{PlaybackStatus, Volume};
use crate::core::queue::Queue;
use crate::core::spectrum::SpectrumFrame;

/// Centralized theme kind. Resolved to a concrete `ui::theme::Theme` at render.
/// `Custom` is future work. `Adaptive` resolves via terminal hints + fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    Dark,
    Light,
    Adaptive,
}

impl ThemeKind {
    pub fn cycle(self) -> Self {
        match self {
            ThemeKind::Dark => ThemeKind::Light,
            ThemeKind::Light => ThemeKind::Adaptive,
            ThemeKind::Adaptive => ThemeKind::Dark,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeKind::Dark => "dark",
            ThemeKind::Light => "light",
            ThemeKind::Adaptive => "adaptive",
        }
    }

    /// Parse `dark|light|adaptive`. Custom themes are future work.
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "dark" => Some(ThemeKind::Dark),
            "light" => Some(ThemeKind::Light),
            "adaptive" => Some(ThemeKind::Adaptive),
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
            Focus::Left => Focus::Left,
            Focus::Center => Focus::Left,
            Focus::Right => Focus::Center,
            Focus::Bottom => Focus::Right,
        }
    }
    pub fn right(self) -> Self {
        match self {
            Focus::Left => Focus::Center,
            Focus::Center => Focus::Right,
            Focus::Right => Focus::Bottom,
            Focus::Bottom => Focus::Bottom,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiMode {
    Normal,
    Search,
    Help,
}

/// Playback slice of state. Distinct from queue selection.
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
    /// Progress `0.0..=1.0`.
    pub fn progress(&self) -> f64 {
        match self.duration {
            Some(d) if !d.is_zero() => {
                (self.position.as_secs_f64() / d.as_secs_f64()).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppState {
    /// Library of mock tracks (milestone 1; no external source).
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
    /// Query that produced the current library, kept after the search box is cleared.
    pub results_query: String,
    /// Visible PipeWire capture problem. Empty when capture is healthy or unused.
    pub capture_note: String,
    pub should_quit: bool,
    /// Honest flag surfaced in UI. Milestone 1 is always `true`.
    pub simulated: bool,
    pub tick: u64,
    // M3 configuration (from TOML; defaults)
    /// honor NO_COLOR + config `[theme].no_color`
    pub no_color: bool,
    /// Unicode bars/borders; fallback ASCII
    pub unicode: bool,
    /// `[visualizer].enabled`
    pub visualizer_enabled: bool,
    /// What the center list is showing.
    pub origin: LibraryOrigin,
    /// `yt-dlp` is on PATH, so YouTube search and playlists can run.
    pub youtube_ready: bool,
    /// Audio files found in `TERMPLAY_MUSIC_DIR`, even after a search replaces the list.
    pub local_count: usize,
    /// User asked for a video window. Off until `x` then Enter.
    pub display_video: bool,
}

/// What filled [`AppState::library`].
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
        let entries: Vec<QueueEntry> = tracks
            .iter()
            .enumerate()
            .map(|(i, t)| QueueEntry {
                id: QueueEntryId(format!("q{i}")),
                track: t.clone(),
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
        }
    }
}

impl AppState {
    /// Real local tracks (M2.1). `simulated=false`. Queue from local files.
    pub fn new_local(tracks: Vec<Track>) -> Self {
        let mut s = Self::new_mock();
        let entries: Vec<QueueEntry> = tracks
            .iter()
            .enumerate()
            .map(|(i, t)| QueueEntry {
                id: QueueEntryId(format!("local-q{i}")),
                track: t.clone(),
            })
            .collect();
        s.library = tracks;
        s.queue = Queue::new(entries);
        s.simulated = false;
        s.origin = LibraryOrigin::Local;
        s.local_count = s.library.len();
        s.status_line = "local files — / to search YouTube, or paste a playlist URL".into();
        s
    }
}

/// Synthetic mock tracks. Clearly not real media; no file is read; no network.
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
        .map(|(id, title, artist, album, secs)| Track {
            id: TrackId((*id).into()),
            title: (*title).into(),
            artists: vec![Artist {
                name: (*artist).into(),
            }],
            album: Some((*album).into()),
            duration: Some(Duration::from_secs(*secs)),
            source: Source::Mock,
            kind: TrackKind::Audio,
            provider: ProviderData::Mock,
        })
        .collect()
}
