//! Real-yt-dlp isolation test (M5). Requires `yt-dlp`. `#[ignore]`.
//! Verifies `available`, safe argv, cancellation. **Not YouTube network** by
//! default; optional `TERMPLAY_TEST_URL` (real web URL). NOT DRM. NOT paid.
//! `file://` NOT enabled (yt-dlp security). Local files are NOT a yt-dlp use
//! (that's `LocalSource` + mpv `PlaybackResourceKind::File`).

#![cfg(unix)]

use termplay::core::model::PlaybackResourceKind;
use termplay::sources::ytdlp::{Cancellation, YtDlp, ytdlp_args};

#[test]
#[ignore = "requires yt-dlp binary"]
fn real_ytdlp_available_and_argv_safe() {
    let y = YtDlp::new();
    assert!(y.available(), "yt-dlp required (yt-dlp --version)");
    let a = ytdlp_args("https://www.youtube.com/watch?v=x");
    assert!(a.iter().any(|s| s == "bestaudio"));
    assert!(a.iter().any(|s| s == "--no-cookies"));
    assert!(!a.iter().any(|s| s == "sh" || s == "-c"));
    assert!(!a.iter().any(|s| s == "--enable-file-urls"));
}

#[test]
#[ignore = "requires yt-dlp + real web URL; network; NOT guaranteed DRM-free"]
fn real_ytdlp_resolve_optional_web_url() {
    let url = match std::env::var("TERMPLAY_TEST_URL") {
        Ok(u) if !u.is_empty() => u,
        _ => {
            eprintln!("skipping: set TERMPLAY_TEST_URL to a real web URL");
            return;
        }
    };
    let y = YtDlp::new();
    let r = y.resolve_audio(&url).expect("yt-dlp resolve");
    assert_eq!(r.kind, PlaybackResourceKind::Url);
    assert!(r.temporary);
}

#[test]
#[ignore = "requires yt-dlp binary"]
fn cancellation_kills_child() {
    let y = YtDlp::new();
    let c = Cancellation::new();
    c.cancel(); // pre-cancelled
    let r = y.resolve_audio_with_cancel("https://www.youtube.com/watch?v=x", &c);
    assert!(r.is_err());
}

#[test]
#[ignore = "requires yt-dlp + network"]
fn real_ytdlp_song_search_and_playlist() {
    let y = YtDlp::new();
    let tracks = y.search("rust", 3).expect("ytsearch");
    assert!(!tracks.is_empty(), "expected ytsearch results");
    assert!(
        tracks
            .iter()
            .all(|t| t.source == termplay::core::model::Source::YouTube)
    );
    assert!(tracks.iter().all(|t| matches!(
        t.provider,
        termplay::core::model::ProviderData::YouTube { .. }
    )));
    eprintln!(
        "search results: {:?}",
        tracks.iter().map(|t| &t.title).collect::<Vec<_>>()
    );
}
