//! Provider-agnostic data model (milestone 1: mock source only).
//!
//! Common metadata ([`Track`]) is kept **separate** from provider-specific
//! data ([`ProviderData`]). No provider type leaks into core invariants.
//! [`PlaybackResource`] is what a player actually plays; it is distinct from
//! [`Track`] and from [`QueueEntry`].

use std::path::PathBuf;
use std::time::Duration;

/// Stable identifier for a track (newtype; not interchangeable with other ids).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrackId(pub String);

/// Stable identifier for a queue entry. A queue entry is distinct from a track:
/// the same track may appear multiple times in a queue.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct QueueEntryId(pub String);

/// Stable identifier for a playlist.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlaylistId(pub String);

/// Stable identifier for a source.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceId(pub String);

/// Where a track originates. `Mock` is the only concrete source in milestone 1.
/// Other variants are reserved; no `Source` trait yet (needs a 2nd impl).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Mock,
    Local,
    YouTube,
    Radio,
    Other(String),
}

impl Source {
    pub fn id(&self) -> SourceId {
        match self {
            Source::Mock => SourceId("mock".into()),
            Source::Local => SourceId("local".into()),
            Source::YouTube => SourceId("youtube".into()),
            Source::Radio => SourceId("radio".into()),
            Source::Other(s) => SourceId(s.clone()),
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Source::Mock => "mock",
            Source::Local => "local",
            Source::YouTube => "youtube",
            Source::Radio => "radio",
            Source::Other(s) => s,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackKind {
    Audio,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artist {
    pub name: String,
}

/// Provider-specific data, isolated from common metadata. Milestone 1 uses
/// `Mock`; `Local` is shown to illustrate separation (no external source yet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderData {
    Mock,
    Local {
        path: PathBuf,
    },
    /// M5 YouTube provider-specific; **common metadata separate**. No secrets.
    YouTube {
        video_id: String,
        channel: String,
        url: String,
    },
    /// M6 internet radio; common metadata separate.
    Radio {
        url: String,
        name: String,
    },
    Other(String),
}

/// Common, provider-independent track metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub id: TrackId,
    pub title: String,
    pub artists: Vec<Artist>,
    pub album: Option<String>,
    pub duration: Option<Duration>,
    pub source: Source,
    pub kind: TrackKind,
    /// Provider-specific payload, kept separate from common metadata.
    pub provider: ProviderData,
}

impl Track {
    pub fn artist_line(&self) -> String {
        if self.artists.is_empty() {
            return "Unknown artist".to_string();
        }
        self.artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// An entry in a queue. Distinct identity from [`Track`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueEntry {
    pub id: QueueEntryId,
    pub track: Track,
}

/// A named collection of queue entries. (Not persisted in milestone 1.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlist {
    pub id: PlaylistId,
    pub name: String,
    pub entries: Vec<QueueEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackResourceKind {
    /// Simulated resource (milestone 1; no real media).
    Mock,
    /// Local file path (not used in milestone 1; no I/O performed).
    File,
    /// Remote URL (not used in milestone 1; no network).
    Url,
    /// Continuous stream (not used in milestone 1; no network).
    Stream,
}

/// What a player backend actually plays. Distinct from [`Track`]/[`QueueEntry`].
/// `target` is a string passed verbatim to the backend; **no shell**. `target`
/// for milestone 1 is a synthetic `mock://` identifier; no file is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackResource {
    pub kind: PlaybackResourceKind,
    pub target: String,
    pub duration: Option<Duration>,
    /// Temporary URLs (e.g. future YouTube) may expire; flagged here.
    pub temporary: bool,
    /// Open an mpv video window for this load. Off unless the user asked.
    pub show_video: bool,
    /// Separate audio URL when `target` is a video-only stream (YouTube DASH).
    pub audio_track: Option<String>,
}

impl PlaybackResource {
    pub fn mock(target: impl Into<String>, duration: Option<Duration>) -> Self {
        Self {
            kind: PlaybackResourceKind::Mock,
            target: target.into(),
            duration,
            temporary: false,
            show_video: false,
            audio_track: None,
        }
    }
}

/// Build a [`PlaybackResource`] for a queue entry. Milestone 1: always mock.
pub fn resource_for(entry: &QueueEntry) -> PlaybackResource {
    let target = match &entry.track.provider {
        ProviderData::Mock => format!("mock://{}", entry.track.id.0),
        ProviderData::Local { path } => path.to_string_lossy().into_owned(),
        ProviderData::YouTube { url, .. } => url.clone(),
        ProviderData::Radio { url, .. } => url.clone(),
        ProviderData::Other(s) => s.clone(),
    };
    let kind = match &entry.track.provider {
        ProviderData::Local { .. } => PlaybackResourceKind::File,
        ProviderData::YouTube { .. } => PlaybackResourceKind::Url,
        ProviderData::Radio { .. } => PlaybackResourceKind::Stream,
        _ => PlaybackResourceKind::Mock,
    };
    let temporary = matches!(entry.track.provider, ProviderData::YouTube { .. });
    PlaybackResource {
        kind,
        target,
        duration: entry.track.duration,
        temporary,
        show_video: false,
        audio_track: None,
    }
}
