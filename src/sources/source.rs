//! `Source` trait — introduced **now** because a 2nd concrete source exists
//! (Mock + Local). Object-safe. No provider-specific type leaks into `core`.
//! `core::model::Source` enum (origin) is separate and unchanged.
//! Cancellation: `resolve` is synchronous + local-only in M4; playback
//! cancellation via `PlayerCommand::Stop`/`Shutdown`; async source
//! cancellation deferred (M5, no async in core). No shell.

use crate::core::model::{PlaybackResource, SourceId, Track};
use crate::core::player::PlayerError;

/// Explicit source error. (Reuses player error surface for `Unavailable`.)
pub type SourceError = PlayerError;

/// A source of tracks + resolution to a [`PlaybackResource`].
/// `MockSource`, `LocalSource`; YouTube/radio later (not M4). No plugins.
pub trait Source {
    /// Stable source id.
    fn id(&self) -> SourceId;
    /// Origin kind (core enum; separate from this trait).
    fn origin(&self) -> crate::core::model::Source;
    /// List known tracks ("library"). No network in M4.
    fn tracks(&self) -> Result<Vec<Track>, SourceError>;
    /// Resolve a track to what a player should play. `Unavailable` if can't.
    fn resolve(&self, track: &Track) -> Result<PlaybackResource, SourceError>;
    /// Search. Default = `tracks`. `YouTubeSource` uses `yt-dlp ytsearch`. No shell.
    fn search(&self, _query: &str) -> Result<Vec<Track>, SourceError> {
        self.tracks()
    }
}

/// `Source` impl for milestone-1 mock tracks. **No real media.**
#[derive(Debug, Default, Clone, Copy)]
pub struct MockSource;

impl MockSource {
    pub fn new() -> Self {
        Self
    }
}

impl Source for MockSource {
    fn id(&self) -> SourceId {
        SourceId("mock".into())
    }
    fn origin(&self) -> crate::core::model::Source {
        crate::core::model::Source::Mock
    }
    fn tracks(&self) -> Result<Vec<Track>, SourceError> {
        Ok(crate::core::state::mock_tracks())
    }
    fn resolve(&self, track: &Track) -> Result<PlaybackResource, SourceError> {
        Ok(PlaybackResource::mock(
            format!("mock://{}", track.id.0),
            track.duration,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_source_two_concrete_trait() {
        let s = MockSource::new();
        assert_eq!(s.id(), SourceId("mock".into()));
        assert_eq!(s.origin(), crate::core::model::Source::Mock);
        let tracks = s.tracks().unwrap();
        assert!(!tracks.is_empty());
        let r = s.resolve(&tracks[0]).unwrap();
        assert_eq!(r.kind, crate::core::model::PlaybackResourceKind::Mock);
    }

    #[test]
    fn trait_object_safe() {
        let _: Box<dyn Source> = Box::new(MockSource::new());
    }
}
