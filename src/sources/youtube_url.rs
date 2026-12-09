//! Shared YouTube URL classification helpers.
//!
//! Keeps URL parsing independent of the yt-dlp adapter and application loop.

/// True for YouTube watch, playlist, short, share, embed, or `ytsearch` targets.
pub fn is_youtube_url(query: &str) -> bool {
    let query = query.trim().to_ascii_lowercase();
    query.starts_with("ytsearch")
        || query.starts_with("yt-search")
        || query.contains("youtube.com")
        || query.contains("youtu.be")
}

/// True for a YouTube playlist URL.
pub fn is_playlist_url(query: &str) -> bool {
    let query = query.trim().to_ascii_lowercase();
    query.contains("list=") || query.contains("/playlist")
}

/// True for a typed text search, rather than a watch URL or playlist URL.
pub fn is_text_search(query: &str) -> bool {
    let query = query.trim().to_ascii_lowercase();
    query.starts_with("ytsearch")
        || query.starts_with("yt-search")
        || (!is_youtube_url(&query) && !is_playlist_url(&query))
}

/// True when a target still points at a YouTube page instead of a playable media URL.
pub fn is_unresolved_youtube(target: &str) -> bool {
    let lower = target.trim().to_ascii_lowercase();
    if lower.starts_with("ytsearch") || lower.starts_with("yt-search") {
        return true;
    }

    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .unwrap_or(lower.as_str());
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host);
    let host = host.strip_prefix("www.").unwrap_or(host);

    host == "youtu.be"
        || host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host.ends_with(".youtube-nocookie.com")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_text_urls_and_playlists() {
        assert!(is_text_search("daft punk"));
        assert!(is_text_search("ytsearch:daft punk"));
        assert!(is_text_search("yt-search:daft punk"));
        assert!(!is_text_search("https://www.youtube.com/watch?v=abc"));
        assert!(is_playlist_url("https://www.youtube.com/playlist?list=abc"));
        assert!(is_playlist_url("https://youtube.com/watch?v=abc&list=abc"));
        assert!(!is_playlist_url("https://youtu.be/abc"));
    }

    #[test]
    fn identifies_unresolved_and_media_urls() {
        assert!(is_unresolved_youtube("https://www.youtube.com/watch?v=abc"));
        assert!(is_unresolved_youtube("https://youtu.be/abc"));
        assert!(is_unresolved_youtube("ytsearch5:miles davis"));
        assert!(!is_unresolved_youtube(
            "https://rr3---sn.googlevideo.com/videoplayback?id=1"
        ));
        assert!(!is_unresolved_youtube("/music/track.flac"));
    }
}
