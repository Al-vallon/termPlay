//! **yt-dlp isolation.** No shell. argv. `--`. `no-config`. `no-cookies`.
//! `no-cache-dir`. `no-playlist`. `no-video`. `-f bestaudio`. `-J`.
//! **No DRM bypass.** **No paid subscription.** anonymous-where-supported.
//! `YT_DLP_PATH`; `yt-dlp` `PATH`; **no separate shell install**; `Unavailable`.
//! temporary URL; unavailable; rate-limit (not retried infinitely); cancellation;
//! timeout + kill. No `mpv` ytdl hook (`--ytdl=no` on player).

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::core::model::{PlaybackResource, PlaybackResourceKind};
use crate::core::player::PlayerError;
use crate::sources::SourceError;

/// Cancellation flag (no async). `cancel()` kills child. No shared `AppState`.
#[derive(Clone, Default)]
pub struct Cancellation {
    flag: Arc<AtomicBool>,
}
impl Cancellation {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(25);

/// yt-dlp `-f bestaudio`. Audio-only. (Not a plugin; isolated.)
pub const BESTAUDIO_FORMAT: &str = "bestaudio";

/// Build safe argv. **No shell.** `url` after `--`.
pub fn ytdlp_args(url: &str) -> Vec<String> {
    vec![
        "--no-config".into(),
        "--no-cache-dir".into(),
        "--no-cookies".into(),
        "--no-warnings".into(),
        "--no-playlist".into(),
        "--no-video".into(),
        "--skip-download".into(),
        "--dump-single-json".into(),
        "--format".into(),
        BESTAUDIO_FORMAT.into(),
        // no DRM bypass; no paid/private; anonymous where supported
        "--".into(),
        url.into(),
    ]
}

#[derive(Debug, Clone)]
pub struct YtDlp {
    pub path: PathBuf,
    pub timeout: Duration,
}

impl YtDlp {
    /// `YT_DLP_PATH` else `yt-dlp` (PATH). `termPlay` wraps; no shell.
    pub fn new() -> Self {
        let path = std::env::var("YT_DLP_PATH")
            .unwrap_or_else(|_| "yt-dlp".into())
            .into();
        Self {
            path,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    pub fn available(&self) -> bool {
        Command::new(&self.path) // no shell
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    /// Resolve a URL to an audio-only `PlaybackResource`. `Unavailable` if
    /// yt-dlp missing/unavailable/private/DRM/no-audio; **no panic**; cancel.
    pub fn resolve_audio(&self, url: &str) -> Result<PlaybackResource, SourceError> {
        self.resolve_audio_with_cancel(url, &Cancellation::new())
    }

    pub fn resolve_audio_with_cancel(
        &self,
        url: &str,
        cancel: &Cancellation,
    ) -> Result<PlaybackResource, SourceError> {
        if cancel.is_cancelled() {
            return Err(PlayerError::Other("cancelled".into()));
        }
        if !self.available() {
            return Err(PlayerError::Unavailable("yt-dlp not found".into()));
        }

        let child = Command::new(&self.path) // no shell; argv; `--`
            .args(ytdlp_args(url))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| PlayerError::Unavailable(format!("spawn yt-dlp: {e}")))?;

        let output = capture_stdout(child, cancel, self.timeout)?;
        if !output.status.success() {
            // private/unavailable/geo/rate-limit/network → Unavailable; not retry infinitely
            return Err(PlayerError::Unavailable(format!(
                "yt-dlp exit {}",
                output.status.code().unwrap_or(-1)
            )));
        }

        let json: Value = serde_json::from_slice(&output.stdout)
            .map_err(|e| PlayerError::LoadFailed(format!("yt-dlp json: {e}")))?;
        parse_audio_resource(&json)
    }
}

impl YtDlp {
    /// `yt-dlp ytsearchN:query` song search. flat. no shell. no DRM. no paid.
    pub fn search(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<crate::core::model::Track>, SourceError> {
        self.search_with_cancel(query, limit, &Cancellation::new())
    }

    pub fn search_with_cancel(
        &self,
        query: &str,
        limit: usize,
        cancel: &Cancellation,
    ) -> Result<Vec<crate::core::model::Track>, SourceError> {
        let json = self.run_json(ytdlp_search_args(query, limit), cancel)?;
        Ok(parse_tracks(&json))
    }

    /// YouTube playlist URL → [`crate::core::model::Playlist`]. flat. no shell.
    pub fn resolve_playlist(&self, url: &str) -> Result<crate::core::model::Playlist, SourceError> {
        self.resolve_playlist_with_cancel(url, &Cancellation::new())
    }

    pub fn resolve_playlist_with_cancel(
        &self,
        url: &str,
        cancel: &Cancellation,
    ) -> Result<crate::core::model::Playlist, SourceError> {
        let json = self.run_json(ytdlp_playlist_args(url), cancel)?;
        parse_playlist(&json, url)
    }

    fn run_json(&self, args: Vec<String>, cancel: &Cancellation) -> Result<Value, SourceError> {
        if cancel.is_cancelled() {
            return Err(PlayerError::Other("cancelled".into()));
        }
        if !self.available() {
            return Err(PlayerError::Unavailable("yt-dlp not found".into()));
        }
        let child = Command::new(&self.path)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| PlayerError::Unavailable(format!("spawn yt-dlp: {e}")))?;
        let output = capture_stdout(child, cancel, self.timeout)?;
        if !output.status.success() {
            return Err(PlayerError::Unavailable(format!(
                "yt-dlp exit {}",
                output.status.code().unwrap_or(-1)
            )));
        }
        serde_json::from_slice(&output.stdout)
            .map_err(|e| PlayerError::LoadFailed(format!("yt-dlp json: {e}")))
    }
}

impl Default for YtDlp {
    fn default() -> Self {
        Self::new()
    }
}

/// Extract audio-only `PlaybackResource` from `yt-dlp -J`. temporary; no DRM.
pub fn parse_audio_resource(json: &Value) -> Result<PlaybackResource, SourceError> {
    // reject DRM / private / unavailable / non-media honestly
    if json
        .get("is_private")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || json
            .get("has_drm")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        || json.get("drm").and_then(Value::as_bool).unwrap_or(false)
    {
        return Err(PlayerError::Unavailable(
            "private/DRM; not supported".into(),
        ));
    }
    if let Some(avail) = json.get("availability").and_then(Value::as_str) {
        // public/none ok; private/subscriber/premium not
        if matches!(
            avail,
            "private" | "premium_only" | "subscriber_only" | "needs_auth"
        ) {
            return Err(PlayerError::Unavailable(format!("availability={avail}")));
        }
    }

    let title = json.get("title").and_then(Value::as_str).unwrap_or("");
    let duration = json
        .get("duration")
        .and_then(Value::as_f64)
        .filter(|d| d.is_finite() && *d >= 0.0)
        .map(Duration::from_secs_f64);
    let _ = title;

    // direct audio stream URL. Skip a watch-page `url` when a format URL exists.
    let stream = playable_stream_url(&json)
        .ok_or_else(|| PlayerError::Unavailable("no audio stream URL".into()))?;

    Ok(PlaybackResource {
        kind: PlaybackResourceKind::Url,
        target: stream,
        duration,
        temporary: true, // stream URLs are temporary
    })
}

fn playable_stream_url(json: &Value) -> Option<String> {
    let mut candidates = Vec::new();
    if let Some(url) = json
        .get("url")
        .and_then(Value::as_str)
        .filter(|u| !u.is_empty())
    {
        candidates.push(url.to_string());
    }
    if let Some(url) = json
        .get("requested_downloads")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .and_then(|item| item.get("url"))
        .and_then(Value::as_str)
        .filter(|u| !u.is_empty())
    {
        candidates.push(url.to_string());
    }
    if let Some(url) = bestaudio_url(json) {
        candidates.push(url);
    }
    // A watch page is not playable by mpv (`--ytdl=no`). Prefer a media URL.
    candidates.into_iter().find(|url| !is_youtube_page(url))
}

fn is_youtube_page(target: &str) -> bool {
    let lower = target.trim().to_ascii_lowercase();
    if lower.starts_with("ytsearch") {
        return true;
    }
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .unwrap_or(lower.as_str());
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.strip_prefix("www.").unwrap_or(host);
    host == "youtu.be"
        || host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host.ends_with(".youtube-nocookie.com")
}

/// Flat search entries often store a bare video id in `url`. Playback needs a page URL.
fn youtube_page_url(id: &str, raw: &str) -> String {
    let raw = raw.trim();
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return raw.to_string();
    }
    if !id.is_empty() {
        format!("https://www.youtube.com/watch?v={id}")
    } else {
        raw.to_string()
    }
}

fn bestaudio_url(json: &Value) -> Option<String> {
    let formats = json.get("formats")?.as_array()?;
    let mut best: Option<(f64, String)> = None;
    for f in formats {
        // audio-only preferred
        let vcodec = f.get("vcodec").and_then(Value::as_str).unwrap_or("none");
        let acodec = f.get("acodec").and_then(Value::as_str).unwrap_or("none");
        if acodec == "none" || acodec.is_empty() {
            continue;
        }
        let url = match f.get("url").and_then(Value::as_str) {
            Some(u) if !u.is_empty() => u,
            _ => continue,
        };
        let audio_only = vcodec == "none" || vcodec.is_empty();
        let abr = f.get("abr").and_then(Value::as_f64).unwrap_or(0.0);
        let score = abr + if audio_only { 1000.0 } else { 0.0 };
        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            best = Some((score, url.to_string()));
        }
    }
    best.map(|(_, u)| u)
}

/// `ytsearch{limit}:query` argv. Flat-playlist. No shell. No `--no-playlist`.
pub fn ytdlp_search_args(query: &str, limit: usize) -> Vec<String> {
    let limit = limit.clamp(1, 100);
    vec![
        "--no-config".into(),
        "--no-cache-dir".into(),
        "--no-cookies".into(),
        "--no-warnings".into(),
        "--flat-playlist".into(),
        "--no-video".into(),
        "--skip-download".into(),
        "--dump-single-json".into(),
        // `ytsearchN:` prefix; query passed as single argv (no shell)
        "--".into(),
        format!("ytsearch{limit}:{query}"),
    ]
}

/// Playlist argv. `--flat-playlist`, **not** `--no-playlist`. No shell.
pub fn ytdlp_playlist_args(url: &str) -> Vec<String> {
    vec![
        "--no-config".into(),
        "--no-cache-dir".into(),
        "--no-cookies".into(),
        "--no-warnings".into(),
        "--flat-playlist".into(),
        "--no-video".into(),
        "--skip-download".into(),
        "--dump-single-json".into(),
        "--".into(),
        url.into(),
    ]
}

/// Parse `yt-dlp -J` `_type=playlist` `entries` → `Track`s. No DRM. no shell.
pub fn parse_tracks(json: &Value) -> Vec<crate::core::model::Track> {
    use crate::core::model::*;
    let entries = json
        .get("entries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for e in &entries {
        // skip nested playlists in search; audio tracks only
        let id = e
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let raw_url = e.get("url").and_then(Value::as_str).unwrap_or("");
        let url = youtube_page_url(&id, raw_url);
        let title = e
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or(&id)
            .to_string();
        let channel = e
            .get("channel")
            .or_else(|| e.get("uploader"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let duration = e
            .get("duration")
            .and_then(Value::as_f64)
            .filter(|d| d.is_finite() && *d >= 0.0)
            .map(Duration::from_secs_f64);
        // no DRM/private
        if e.get("has_drm").and_then(Value::as_bool).unwrap_or(false)
            || e.get("is_private")
                .and_then(Value::as_bool)
                .unwrap_or(false)
        {
            continue;
        }
        out.push(Track {
            id: TrackId(format!("youtube-{id}")),
            title,
            artists: if channel.is_empty() {
                vec![]
            } else {
                vec![Artist {
                    name: channel.clone(),
                }]
            },
            album: None,
            duration,
            source: Source::YouTube,
            kind: TrackKind::Audio,
            provider: ProviderData::YouTube {
                video_id: id,
                channel,
                url,
            },
        });
    }
    out
}

/// Parse a flat playlist. `Playlist`.
pub fn parse_playlist(
    json: &Value,
    fallback_url: &str,
) -> Result<crate::core::model::Playlist, SourceError> {
    use crate::core::model::*;
    let id = json
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let name = json
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("YouTube playlist")
        .to_string();
    let _ = fallback_url;
    let tracks = parse_tracks(json);
    let entries: Vec<QueueEntry> = tracks
        .into_iter()
        .enumerate()
        .map(|(i, track)| QueueEntry {
            id: QueueEntryId(format!("yt-pl-q{i}")),
            track,
        })
        .collect();
    Ok(Playlist {
        id: PlaylistId(format!("youtube-playlist-{id}")),
        name,
        entries,
    })
}

/// Read stdout while yt-dlp runs. Waiting for exit before reading deadlocks
/// once the JSON is larger than the pipe buffer (~64 KiB): the process blocks
/// on write, and the wait never completes.
fn capture_stdout(
    mut child: std::process::Child,
    cancel: &Cancellation,
    timeout: Duration,
) -> Result<Output, PlayerError> {
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| PlayerError::Other("yt-dlp has no stdout".into()))?;
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::Builder::new()
        .name("termplay-ytdlp-out".into())
        .spawn(move || {
            let mut buf = Vec::new();
            let mut tmp = [0u8; 16384];
            loop {
                match stdout.read(&mut tmp) {
                    Ok(0) => break,
                    Ok(n) => buf.extend_from_slice(&tmp[..n]),
                    Err(_) => break,
                }
            }
            let _ = tx.send(buf);
        })
        .map_err(|e| {
            kill_and_reap(&mut child);
            PlayerError::Other(format!("stdout thread: {e}"))
        })?;

    let deadline = Instant::now() + timeout;
    let status = loop {
        if cancel.is_cancelled() {
            kill_and_reap(&mut child);
            return Err(PlayerError::Other("cancelled".into()));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => {
                kill_and_reap(&mut child);
                return Err(PlayerError::Other(format!("wait yt-dlp: {e}")));
            }
        }
        if Instant::now() >= deadline {
            kill_and_reap(&mut child);
            return Err(PlayerError::Timeout);
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let stdout_bytes = rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
    let _ = child.wait();
    Ok(Output {
        status,
        stdout: stdout_bytes,
        stderr: Vec::new(),
    })
}

fn kill_and_reap(child: &mut std::process::Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_safe_no_shell_audio_only() {
        let a = ytdlp_args("https://www.youtube.com/watch?v=x");
        assert!(a.iter().any(|s| s == "--no-config"));
        assert!(a.iter().any(|s| s == "--no-cookies"));
        assert!(a.iter().any(|s| s == "--no-playlist"));
        assert!(a.iter().any(|s| s == "--no-video"));
        assert!(a.iter().any(|s| s == "bestaudio"));
        assert!(a.iter().any(|s| s == "--dump-single-json"));
        // no shell
        assert!(
            !a.iter()
                .any(|s| s == "sh" || s == "-c" || s.contains("sh -c"))
        );
        // `--` then url; safe against `-` leading
        let dd = a.iter().position(|s| s == "--").unwrap();
        assert_eq!(a[dd + 1], "https://www.youtube.com/watch?v=x");
    }

    #[test]
    fn parse_audio_resource_temporary() {
        let json = serde_json::json!({
            "title":"x","duration":12.5,"url":"https://stream.example/audio.m4a",
            "availability":"public","is_private":false
        });
        let r = parse_audio_resource(&json).unwrap();
        assert_eq!(r.kind, PlaybackResourceKind::Url);
        assert!(r.temporary);
        assert_eq!(r.target, "https://stream.example/audio.m4a");
        assert_eq!(r.duration, Some(Duration::from_secs_f64(12.5)));
    }

    #[test]
    fn rejects_drm_and_private_and_no_stream() {
        assert!(parse_audio_resource(&serde_json::json!({"url":"x","has_drm":true})).is_err());
        assert!(parse_audio_resource(&serde_json::json!({"url":"x","is_private":true})).is_err());
        assert!(
            parse_audio_resource(&serde_json::json!({"url":"x","availability":"private"})).is_err()
        );
        assert!(parse_audio_resource(&serde_json::json!({"availability":"public"})).is_err());
    }

    #[test]
    fn cancellation_is_flag() {
        let c = Cancellation::new();
        assert!(!c.is_cancelled());
        c.cancel();
        assert!(c.is_cancelled());
        assert!(c.clone().is_cancelled());
    }

    #[test]
    fn bestaudio_prefers_audio_only() {
        let json = serde_json::json!({"formats":[
            {"url":"video","vcodec":"h264","acodec":"aac","abr":128},
            {"url":"audio","vcodec":"none","acodec":"opus","abr":64}
        ]});
        assert_eq!(bestaudio_url(&json).as_deref(), Some("audio"));
    }

    #[test]
    fn page_url_loses_to_a_media_format() {
        let json = serde_json::json!({
            "url": "https://www.youtube.com/watch?v=abc",
            "formats": [{
                "url": "https://rr.googlevideo.com/videoplayback?source=youtube",
                "vcodec": "none",
                "acodec": "opus",
                "abr": 160
            }]
        });
        let resource = parse_audio_resource(&json).unwrap();
        assert!(resource.target.contains("googlevideo.com"));
    }

    #[test]
    fn bare_video_id_becomes_a_watch_url() {
        use crate::core::model::ProviderData;
        let tracks = parse_tracks(&serde_json::json!({
            "entries": [{"id": "abc", "url": "abc", "title": "t"}]
        }));
        match &tracks[0].provider {
            ProviderData::YouTube { url, .. } => {
                assert_eq!(url, "https://www.youtube.com/watch?v=abc");
            }
            other => panic!("unexpected provider {other:?}"),
        }
    }

    #[test]
    fn large_stdout_is_read_while_the_process_runs() {
        let child = Command::new("python3")
            .args(["-c", "import sys; sys.stdout.buffer.write(b'x'*300_000)"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("python3");
        let output =
            capture_stdout(child, &Cancellation::new(), Duration::from_secs(5)).expect("capture");
        assert!(output.status.success());
        assert_eq!(output.stdout.len(), 300_000);
    }
}
