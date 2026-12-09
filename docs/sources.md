# Sources

Source adapters discover or resolve tracks. They are kept separate from the core model and from the player: a source produces metadata or a playable resource, while a player consumes that resource.

## Local files

`LocalSource` scans a user-selected directory and maps supported entries to local track metadata and file resources. The application reads the directory from `TERMPLAY_MUSIC_DIR`. A missing or unreadable library does not prevent the interface from starting; unavailable local tracks are simply not added to the active list.

The local source does not require network access or a shell.

## YouTube and yt-dlp

`YouTubeSource` delegates search, playlist parsing, and media resolution to the isolated `YtDlp` adapter. Search and playlist results are converted to ordinary `Track` and `Playlist` values. Media resolution produces a direct temporary media URL before the player receives it.

The application runs search and resolution work on worker threads. Cancellation is signalled when a newer operation replaces an outstanding one, and stale results are discarded. Search results are loaded in pages with a hard upper bound; playlists also have a configured result cap.

The executable is selected from `YT_DLP_PATH`, or `yt-dlp` on `PATH`. The adapter uses explicit process arguments, disables configuration and cookies, requests audio-only formats for audio playback, and does not pass a YouTube page URL directly to mpv as if it were a media stream. Public availability, network access, service-side limits, and yt-dlp compatibility affect results.

The adapter does not provide DRM circumvention or access to private or subscription-only content. These integrations are subject to the provider's availability and terms.

## Internet radio

`RadioSource` represents a supplied stream URL as a track and resolves it to a stream resource. It accepts a limited set of stream schemes and relies on mpv to determine whether a URL is actually reachable and playable. ICY metadata can be reported as a stream-title playback event.

The adapter does not enumerate stations or scrape station directories. Having a radio adapter does not imply a built-in station catalogue or discovery screen.

## Source and player boundaries

A source adapter implements the `sources::Source` trait for track listing and resource resolution. The domain `core::model::Source` enum records the track's origin; it is not the adapter interface. `PlaybackResource` is the hand-off type between source resolution and a player backend.
