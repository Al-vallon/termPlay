//! `RadioSource` (M6 internet radio). Stream URL. No shell. No scraping.
//! No paid/private. No DRM. `PlaybackResourceKind::Stream`. Unavailable.
//! Cancellation `PlayerCommand::Stop/Shutdown`. ICY via mpv `--icy-metadata`
//! + `PlayerEvent::StreamTitle`. No directory API. No radio enumeration.

use crate::core::model::*;
use crate::core::player::PlayerError;
use crate::sources::{Source, SourceError};

pub struct RadioSource {
    pub url: String,
    pub name: String,
}

impl RadioSource {
    pub fn new(url: impl Into<String>) -> Self {
        let url = url.into();
        Self {
            name: url.clone(),
            url,
        }
    }

    pub fn with_name(url: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            name: name.into(),
        }
    }

    fn track(&self) -> Track {
        Track {
            id: TrackId(format!("radio-{}", short_id(&self.url))),
            title: self.name.clone(),
            artists: vec![],
            album: None,
            duration: None, // live stream
            source: crate::core::model::Source::Radio,
            kind: TrackKind::Audio,
            provider: ProviderData::Radio {
                url: self.url.clone(),
                name: self.name.clone(),
            },
        }
    }
}

impl Source for RadioSource {
    fn id(&self) -> SourceId {
        SourceId("radio".into())
    }
    fn origin(&self) -> crate::core::model::Source {
        crate::core::model::Source::Radio
    }
    fn tracks(&self) -> Result<Vec<Track>, SourceError> {
        Ok(vec![self.track()])
    }
    fn resolve(&self, track: &Track) -> Result<PlaybackResource, SourceError> {
        let url = match &track.provider {
            ProviderData::Radio { url, .. } => url.clone(),
            _ => self.url.clone(),
        };
        if url.trim().is_empty() {
            return Err(PlayerError::Unavailable("empty radio url".into()));
        }
        // validate scheme lightly; actual availability decided by player; no network here; no shell
        let ok = url.starts_with("http://")
            || url.starts_with("https://")
            || url.starts_with("icy://")
            || url.starts_with("mms://")
            || url.starts_with("rtsp://");
        if !ok {
            return Err(PlayerError::Unavailable("unsupported radio scheme".into()));
        }
        Ok(PlaybackResource {
            kind: PlaybackResourceKind::Stream,
            target: url,
            duration: None,
            temporary: true,
            show_video: false,
            audio_track: None,
        })
    }
}

fn short_id(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(24)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_origin_and_stream_resource() {
        let s = RadioSource::with_name("https://radio.example/stream", "Example FM");
        assert_eq!(s.origin(), crate::core::model::Source::Radio);
        assert_eq!(s.id(), SourceId("radio".into()));
        let tracks = s.tracks().unwrap();
        assert!(matches!(tracks[0].provider, ProviderData::Radio { .. }));
        let r = s.resolve(&tracks[0]).unwrap();
        assert_eq!(r.kind, PlaybackResourceKind::Stream);
        assert_eq!(r.target, "https://radio.example/stream");
        assert!(r.duration.is_none());
    }

    #[test]
    fn rejects_empty_and_unsupported() {
        let s = RadioSource::new("");
        let t = s.tracks().unwrap();
        assert!(s.resolve(&t[0]).is_err());
        let s2 = RadioSource::new("file:///etc/passwd"); // not radio stream scheme
        let t2 = s2.tracks().unwrap();
        assert!(s2.resolve(&t2[0]).is_err());
    }
}
