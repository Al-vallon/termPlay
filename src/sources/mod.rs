//! Sources. **`trait Source`.** M4 Mock+Local; **M5 YouTube + `ytdlp`.**
//! No shell. `yt-dlp` isolated. No `Source` enum rewrite; no plugins.
//! No radio (M6).

pub mod local;
pub mod radio;
pub mod source;
pub mod youtube;
pub mod ytdlp;

pub use local::LocalSource;
pub use radio::RadioSource;
pub use source::{MockSource, Source, SourceError};
pub use youtube::YouTubeSource;
