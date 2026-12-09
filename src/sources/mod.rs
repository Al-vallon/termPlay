//! Sources. **`trait Source`.** M4 Mock+Local; **M5 YouTube + `ytdlp`.**
//! No shell. `yt-dlp` isolated. No `Source` enum rewrite; no plugins.
//! No radio (M6).

pub mod local;
pub mod radio;
pub mod source;
pub mod youtube;
pub mod youtube_url;
pub mod ytdlp;

pub use local::LocalSource;
pub use radio::RadioSource;
pub use source::{MockSource, Source, SourceError};
pub use youtube::YouTubeSource;
pub use youtube_url::{is_playlist_url, is_text_search, is_unresolved_youtube, is_youtube_url};
