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
