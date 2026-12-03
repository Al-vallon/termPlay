//! `YouTubeSource` (M5). **yt-dlp isolated** in [`super::ytdlp`]. No shell.
//! audio-only `bestaudio`; anonymous-where-supported; **no DRM**; **no paid
//! subscription**; temporary stream URL; unavailable; cancellation;
//! no network in tests. `core` has no yt-dlp.

use crate::core::model::*;
use crate::core::player::PlayerError;
use crate::sources::ytdlp::{Cancellation, YtDlp};
use crate::sources::{Source, SourceError};

pub struct YouTubeSource {
    pub url: String,
    pub ytdlp: YtDlp,
}

impl YouTubeSource {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            ytdlp: YtDlp::new(),
        }
    }

    /// Basic video id extraction (provider-specific; core unaffected).
    pub fn video_id(url: &str) -> Option<String> {
        // watch?v=ID ; youtu.be/ID ; /shorts/ID
        for pat in ["v=", "youtu.be/", "/shorts/", "/embed/"] {
            if let Some(rest) = url.split(pat).nth(1) {
                let id: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                    .collect();
                if !id.is_empty() {
                    return Some(id);
                }
            }
        }
        None
    }

    /// `yt-dlp ytsearchN`. song search. no shell. no DRM/paid.
    pub fn search_limit(&self, query: &str, limit: usize) -> Result<Vec<Track>, SourceError> {
        self.search_limit_with_cancel(query, limit, &Cancellation::new())
    }

    pub fn search_limit_with_cancel(
        &self,
        query: &str,
        limit: usize,
        cancel: &Cancellation,
    ) -> Result<Vec<Track>, SourceError> {
        self.ytdlp.search_with_cancel(query, limit, cancel)
    }

    pub fn search_page_with_cancel(
        &self,
        query: &str,
        start: usize,
        end: usize,
        cancel: &Cancellation,
    ) -> Result<Vec<Track>, SourceError> {
        self.ytdlp
            .search_page_with_cancel(query, start, end, cancel)
    }

    /// YouTube playlist → `Playlist`. `Source::Playlist`. no shell.
    pub fn resolve_playlist(&self, url: &str) -> Result<Playlist, SourceError> {
        self.resolve_playlist_with_cancel(url, &Cancellation::new())
    }

    pub fn resolve_playlist_with_cancel(
        &self,
        url: &str,
        cancel: &Cancellation,
    ) -> Result<Playlist, SourceError> {
        self.ytdlp.resolve_playlist_with_cancel(url, cancel)
    }

    fn track(&self) -> Track {
        let video_id = Self::video_id(&self.url).unwrap_or_default();
        Track {
            id: TrackId(format!("youtube-{video_id}")),
            title: video_id.clone(),
            artists: vec![],
            album: None,
            duration: None,
            source: crate::core::model::Source::YouTube,
            kind: TrackKind::Audio,
            provider: ProviderData::YouTube {
                video_id,
                channel: String::new(),
                url: self.url.clone(),
            },
        }
    }
}

impl Source for YouTubeSource {
    fn id(&self) -> SourceId {
        SourceId("youtube".into())
    }
    fn origin(&self) -> crate::core::model::Source {
        crate::core::model::Source::YouTube
    }
    fn tracks(&self) -> Result<Vec<Track>, SourceError> {
        Ok(vec![self.track()])
    }
    fn search(&self, query: &str) -> Result<Vec<Track>, SourceError> {
        self.search_limit(query, 50)
    }
    fn resolve(&self, track: &Track) -> Result<PlaybackResource, SourceError> {
        let url = match &track.provider {
            ProviderData::YouTube { url, .. } => url.clone(),
            _ => self.url.clone(),
        };
        if url.is_empty() {
            return Err(PlayerError::Unavailable("empty youtube url".into()));
        }
        // `yt-dlp` isolated; `mpv --ytdl=no`; no shell; temp stream; no DRM.
        self.ytdlp.resolve_audio(&url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_id_parsing() {
        assert_eq!(
            YouTubeSource::video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            Some("dQw4w9WgXcQ".into())
        );
        assert_eq!(
            YouTubeSource::video_id("https://youtu.be/dQw4w9WgXcQ"),
            Some("dQw4w9WgXcQ".into())
        );
        assert_eq!(
            YouTubeSource::video_id("https://www.youtube.com/shorts/abc123"),
            Some("abc123".into())
        );
    }

    #[test]
    fn source_origin_and_track() {
        let s = YouTubeSource::new("https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert_eq!(s.origin(), crate::core::model::Source::YouTube);
        assert_eq!(s.id(), SourceId("youtube".into()));
        let t = s.tracks().unwrap();
        assert_eq!(t.len(), 1);
        assert!(matches!(t[0].provider, ProviderData::YouTube { .. }));
        assert_eq!(t[0].source, crate::core::model::Source::YouTube);
    }
}
