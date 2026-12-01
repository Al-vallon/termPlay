//! Sources. **`trait Source` introduced in M4** (2nd concrete source:
//! `MockSource` + `LocalSource`). No `Source` enum rewrite; no plugins.
//! No yt-dlp/YouTube (M5). No shell.

pub mod local;
pub mod source;

pub use local::LocalSource;
pub use source::{MockSource, Source, SourceError};
