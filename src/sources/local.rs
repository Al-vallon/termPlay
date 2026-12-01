//! Local file source (M2). Produces [`PlaybackResource`] for a local audio
//! file. **No shell**; canonicalize; verify existence. No audio reading here;
//! mpv does playback. No external source.

use std::path::{Path, PathBuf};

use crate::core::model::{PlaybackResource, PlaybackResourceKind};
use crate::core::player::PlayerError;

pub struct LocalSource;

impl LocalSource {
    /// Resolve a local file to a `PlaybackResource` (`kind = File`).
    /// No shell; no execution; `PlayerError::Unavailable` if not a file.
    pub fn resource_for(path: impl AsRef<Path>) -> Result<PlaybackResource, PlayerError> {
        let p = path.as_ref();
        let canonical = std::fs::canonicalize(p)
            .map_err(|e| PlayerError::Unavailable(format!("{}: {e}", p.display())))?;
        if !canonical.is_file() {
            return Err(PlayerError::Unavailable(format!(
                "not a file: {}",
                canonical.display()
            )));
        }
        Ok(PlaybackResource {
            kind: PlaybackResourceKind::File,
            target: canonical.to_string_lossy().into_owned(),
            duration: None,
            temporary: false,
        })
    }

    /// Path helper.
    pub fn canonical(path: impl AsRef<Path>) -> Result<PathBuf, PlayerError> {
        std::fs::canonicalize(path.as_ref()).map_err(|e| PlayerError::Unavailable(e.to_string()))
    }

    /// Scan a directory (non-recursive) for local audio files, sorted. No shell.
    pub fn scan_dir(dir: impl AsRef<Path>) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Ok(rd) = std::fs::read_dir(dir.as_ref()) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() && is_audio_ext(&p) {
                    out.push(p);
                }
            }
        }
        out.sort();
        out
    }

    /// Build provider-agnostic `Track`s for local audio files. No audio read;
    /// duration unknown here (mpv emits `DurationKnown`). No shell.
    pub fn local_tracks(dir: impl AsRef<Path>) -> Vec<crate::core::model::Track> {
        use crate::core::model::*;
        Self::scan_dir(dir)
            .into_iter()
            .enumerate()
            .map(|(i, path)| {
                let title = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "unknown".into());
                let canonical = std::fs::canonicalize(&path).unwrap_or(path.clone());
                Track {
                    id: TrackId(format!("local-{i}")),
                    title,
                    artists: vec![],
                    album: None,
                    duration: None,
                    source: Source::Local,
                    kind: TrackKind::Audio,
                    provider: ProviderData::Local { path: canonical },
                }
            })
            .collect()
    }
}

fn is_audio_ext(p: &Path) -> bool {
    const EXTS: &[&str] = &[
        "mp3", "flac", "ogg", "oga", "opus", "wav", "aif", "aiff", "m4a", "aac", "wma", "mp4a",
    ];
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| EXTS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_is_unavailable_not_panic() {
        let r = LocalSource::resource_for("/no/such/termplay/file.flac");
        assert!(matches!(r, Err(PlayerError::Unavailable(_))));
    }

    #[test]
    fn existing_file_is_local_resource() {
        // a known existing file in repo
        let r = LocalSource::resource_for("Cargo.toml").unwrap();
        assert_eq!(r.kind, PlaybackResourceKind::File);
        assert!(r.target.ends_with("Cargo.toml"));
        assert!(!r.temporary);
    }
}
