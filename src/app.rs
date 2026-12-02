//! Event loop + wiring. **Single owner** of [`AppState`]; no shared mutable
//! state; no async. Responsive: `crossterm::event::poll(timeout)`, drain
//! player channel, never block UI on player; render pure.
//!
//! Playback failure does **not** crash the TUI (`PlayerEvent::Error`).
//! `PlayerCommand` effects from pure `update` are applied here to `Box<dyn Player>`.

use std::io::{self, Stdout};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event};
use ratatui::{Terminal, backend::CrosstermBackend};

use crate::core::event::InputEvent;
use crate::core::event::{AppEvent, PlayerCommand};
use crate::core::player::{Player, PlayerError, PlayerEvent};
use crate::core::state::AppState;
use crate::core::update::update;
use crate::input::{Keymap, to_input_event};
use crate::player::{MpvPlayer, SimulatedPlayer};
use crate::sources::LocalSource;
use crate::visualization::SimulatedSpectrum;

pub type Term = Terminal<CrosstermBackend<Stdout>>;

const POLL: Duration = Duration::from_millis(16);
const YOUTUBE_SEARCH_LIMIT: usize = 50;

#[derive(Debug)]
pub enum AppError {
    Io(io::Error),
    Player(PlayerError),
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppError::Io(e) => write!(f, "io error: {e}"),
            AppError::Player(e) => write!(f, "player error: {e}"),
        }
    }
}

impl std::error::Error for AppError {}

impl From<io::Error> for AppError {
    fn from(e: io::Error) -> Self {
        AppError::Io(e)
    }
}
impl From<PlayerError> for AppError {
    fn from(e: PlayerError) -> Self {
        AppError::Player(e)
    }
}

pub fn run(terminal: &mut Term) -> Result<(), AppError> {
    // ---- M2.1 backend selection (no UI/state rewrite) ----
    // Real local tracks from TERMPLAY_MUSIC_DIR; real mpv if available; else
    // SimulatedPlayer fallback (clearly labelled). No external sources.
    let local_tracks = std::env::var("TERMPLAY_MUSIC_DIR")
        .ok()
        .map(|dir| {
            let src = LocalSource::new(dir);
            crate::sources::Source::tracks(&src).unwrap_or_default() // no crash
        })
        .unwrap_or_default();
    let has_local = !local_tracks.is_empty();

    // Real mpv if available (local M2.1 + YouTube M5.1); else SimulatedPlayer.
    // M1 without local + mpv remains **simulated & labelled**; no crash.
    let mpv = MpvPlayer::new();
    let mpv_pid = mpv.as_ref().ok().and_then(|p| p.process_id());
    let (mut player, mpv_ok): (Box<dyn Player>, bool) = match mpv {
        Ok(p) => (Box::new(p), true),
        Err(_) => (Box::new(SimulatedPlayer::new()), false), // fallback
    };
    let mut state = if mpv_ok && has_local {
        AppState::new_local(local_tracks)
    } else {
        AppState::new_mock()
    };
    // `simulated` label: only truly simulated backend is `SimulatedPlayer`
    state.simulated = !mpv_ok;

    // ---- M3 configuration (TOML; defaults; no persistence; no write) ----
    let config = crate::config::Config::load().unwrap_or_default();
    let keymap = Keymap::new(config.keys.clone());
    state.volume = crate::core::player::Volume::new(config.volume);
    state.theme_kind = config.theme.theme_kind();
    state.no_color = config.theme.no_color;
    state.unicode = config.theme.unicode;
    state.visualizer_enabled = config.visualizer.enabled;
    let spectrum_bars = config.visualizer.bars;

    // initial size
    let size = terminal.size()?;
    state.size = (size.width, size.height);

    // keep volume in sync
    let _ = player.set_volume(state.volume);

    // visualization independent of playback + rendering; own cadence; simulated (M3)
    let mut spectrum = SimulatedSpectrum::new(spectrum_bars);

    // M5.2: yt-dlp search runs off the UI thread; results arrive via channel.
    // Each search and each load carries a generation so a late worker cannot
    // overwrite a newer request.
    let (search_tx, search_rx) = mpsc::channel::<SearchResult>();
    let (load_tx, load_rx) = mpsc::channel::<LoadOutcome>();
    let mut load_gate = LoadGate::new(load_tx);
    let mut search_generation: u64 = 0;
    let mut search_cancel = crate::sources::ytdlp::Cancellation::new();
    let base_library = state.library.clone();
    let mut capture = mpv_pid.map(crate::visualization::capture::PcmCapture::start);
    let mut capture_pid = mpv_pid;
    if mpv_ok && capture.is_none() {
        state.capture_note = "PCM capture inactive: mpv pid unavailable".into();
    }
    let mut fft = crate::visualization::fft::FftSpectrum::new(spectrum_bars, 512);
    let mut has_real_pcm = false;
    let mut spectrum_quiet_frames: u8 = 0;

    let mut last = Instant::now();

    loop {
        let dt = last.elapsed();
        last = Instant::now();

        player.tick(dt);
        let playing = state.playback.status == crate::core::player::PlaybackStatus::Playing;
        spectrum.update(dt, playing);
        state.spectrum = spectrum.frame();

        // Map each key with the mode *after* the previous key, so `/query`
        // typed in one burst is a search and not a series of normal commands.
        let mut raws: Vec<Event> = Vec::new();
        if event::poll(POLL)? {
            raws.push(event::read()?);
            while event::poll(Duration::ZERO)? {
                raws.push(event::read()?);
            }
        }
        for raw in raws {
            let Some(ev) = map_terminal_event(&raw, state.mode, &keymap) else {
                continue;
            };
            if matches!(
                ev,
                AppEvent::Input(crate::core::event::Command::SearchSubmit)
            ) {
                on_search(
                    &mut state,
                    &search_tx,
                    &mut search_generation,
                    &mut search_cancel,
                );
            }
            let fx = update(&mut state, ev);
            apply(fx.player, &mut player, &mut load_gate);
        }
        let fx = update(&mut state, AppEvent::Tick);
        apply(fx.player, &mut player, &mut load_gate);

        // ---- feed playback events back (separate channel) ----
        let mut mpv_died = false;
        for pe in player.drain_events() {
            if matches!(pe, PlayerEvent::ProcessTerminated) {
                mpv_died = true;
            }
            let fx = update(&mut state, AppEvent::Playback(pe));
            apply(fx.player, &mut player, &mut load_gate);
        }
        if mpv_died {
            capture = None;
            has_real_pcm = false;
            state.capture_note = "PCM capture stopped (mpv exited)".into();
        }

        // Recovery: mpv was respawned -> retarget capture to the new PID.
        // The previous capture is dropped here, which cancels its worker.
        if let Some(new_pid) = player.poll_pid()
            && Some(new_pid) != capture_pid
        {
            capture = Some(crate::visualization::capture::PcmCapture::start(new_pid));
            capture_pid = Some(new_pid);
            has_real_pcm = false;
            if state.capture_note == "waiting for PipeWire node…" {
                state.capture_note.clear();
            }
        }

        let mut drop_capture = false;
        if let Some(cap) = capture.as_mut() {
            use crate::visualization::capture::CaptureStatus;
            match cap.poll_status() {
                CaptureStatus::Failed(msg) => {
                    has_real_pcm = false;
                    state.capture_note = msg;
                    drop_capture = true;
                }
                CaptureStatus::Live(_) => {
                    if state.capture_note == "waiting for PipeWire node…"
                        || state.capture_note == "PCM capture stopped (mpv exited)"
                    {
                        state.capture_note.clear();
                    }
                    let mut batch = Vec::new();
                    while let Some(pcm) = cap.try_recv() {
                        batch.extend(pcm);
                    }
                    if batch.is_empty() {
                        spectrum_quiet_frames = spectrum_quiet_frames.saturating_add(1);
                        // A single empty poll is normal (audio arrives ~every 12 ms).
                        // After a short gap the bars fall instead of freezing.
                        if spectrum_quiet_frames > 4 {
                            fft.release();
                        }
                    } else {
                        spectrum_quiet_frames = 0;
                        fft.push_pcm(&batch);
                        has_real_pcm = true;
                        state.capture_note.clear();
                    }
                }
                CaptureStatus::Starting => {
                    let active = matches!(
                        state.playback.status,
                        crate::core::player::PlaybackStatus::Loading
                            | crate::core::player::PlaybackStatus::Playing
                            | crate::core::player::PlaybackStatus::Buffering
                    );
                    if active && state.capture_note.is_empty() {
                        state.capture_note = "waiting for PipeWire node…".into();
                    } else if !active && state.capture_note == "waiting for PipeWire node…" {
                        state.capture_note.clear();
                    }
                }
            }
        }
        if drop_capture {
            capture = None;
        }

        // M5.2: apply resolved playback resources (off UI thread).
        // A stale generation is dropped. A failed resolve is an error, never
        // a raw YouTube page handed to mpv (`--ytdl=no`).
        while let Ok(msg) = load_rx.try_recv() {
            if msg.generation != load_gate.generation {
                continue;
            }
            match msg.result {
                Ok(r) => {
                    if let Err(e) = player.load(&r) {
                        let fx = update(&mut state, AppEvent::Playback(PlayerEvent::Error(e)));
                        apply(fx.player, &mut player, &mut load_gate);
                    }
                }
                Err(e) => {
                    let fx = update(&mut state, AppEvent::Playback(PlayerEvent::Error(e)));
                    apply(fx.player, &mut player, &mut load_gate);
                }
            }
        }

        // M5.2: apply finished searches (never block the UI thread).
        while let Ok(res) = search_rx.try_recv() {
            if res.generation != search_generation {
                continue;
            }
            apply_search_result(&mut state, res, &base_library);
        }

        // re-read spectrum after updates (real PCM wins when available)
        state.spectrum = if has_real_pcm {
            let mut real = fft.frame();
            real.simulated = false;
            real
        } else {
            spectrum.frame()
        };

        // ---- render (pure; separate from transitions) ----
        terminal.draw(|frame| crate::ui::render(frame, &state))?;

        if state.should_quit {
            break;
        }
    }

    // cleanup: cancel in-flight yt-dlp, then stop the backend
    search_cancel.cancel();
    load_gate.cancel.cancel();
    let _ = player.shutdown();
    Ok(())
}

fn map_terminal_event(
    ev: &Event,
    mode: crate::core::state::UiMode,
    keymap: &Keymap,
) -> Option<AppEvent> {
    match to_input_event(ev) {
        Some(InputEvent::Key(k)) => Some(AppEvent::Input(keymap.map_key(k, mode))),
        Some(InputEvent::Resize { width, height }) => Some(AppEvent::Resize { width, height }),
        None => None,
    }
}

struct LoadOutcome {
    generation: u64,
    result: Result<crate::core::model::PlaybackResource, PlayerError>,
}

struct LoadGate {
    generation: u64,
    cancel: crate::sources::ytdlp::Cancellation,
    tx: mpsc::Sender<LoadOutcome>,
}

impl LoadGate {
    fn new(tx: mpsc::Sender<LoadOutcome>) -> Self {
        Self {
            generation: 0,
            cancel: crate::sources::ytdlp::Cancellation::new(),
            tx,
        }
    }

    /// Invalidate the previous yt-dlp resolve and return this request's id.
    fn bump(&mut self) -> (u64, crate::sources::ytdlp::Cancellation) {
        self.cancel.cancel();
        self.generation = self.generation.wrapping_add(1);
        let cancel = crate::sources::ytdlp::Cancellation::new();
        self.cancel = cancel.clone();
        (self.generation, cancel)
    }
}

/// A YouTube watch/playlist page. mpv is started with `--ytdl=no`, so this
/// must be resolved to a media URL before `loadfile`.
fn is_unresolved_youtube(target: &str) -> bool {
    let lower = target.trim().to_ascii_lowercase();
    if lower.starts_with("ytsearch") {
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

fn is_playable_audio(resource: &crate::core::model::PlaybackResource) -> bool {
    let target = resource.target.trim();
    !target.is_empty() && !is_unresolved_youtube(target)
}

/// M5.2: YouTube page URL -> temporary audio stream on a worker thread.
/// Non-YouTube resources are forwarded on the same channel (local, no I/O).
/// Failure sends [`PlayerEvent::Error`] via [`LoadOutcome`]; the page URL is
/// never forwarded.
fn resolve_for_player_async(
    r: crate::core::model::PlaybackResource,
    generation: u64,
    cancel: crate::sources::ytdlp::Cancellation,
    tx: &mpsc::Sender<LoadOutcome>,
) {
    use crate::core::model::PlaybackResourceKind;
    if r.kind == PlaybackResourceKind::Url && is_unresolved_youtube(&r.target) {
        let tx = tx.clone();
        let _ = std::thread::Builder::new()
            .name("termplay-resolve".into())
            .spawn(move || {
                if cancel.is_cancelled() {
                    return;
                }
                let y = crate::sources::ytdlp::YtDlp::new();
                let result = match y.resolve_audio_with_cancel(&r.target, &cancel) {
                    Ok(resolved) if is_playable_audio(&resolved) => Ok(resolved),
                    Ok(_) => Err(PlayerError::LoadFailed(
                        "yt-dlp did not return a playable audio URL".into(),
                    )),
                    Err(e) => Err(e),
                };
                if cancel.is_cancelled() {
                    return;
                }
                let _ = tx.send(LoadOutcome { generation, result });
            });
    } else {
        let _ = tx.send(LoadOutcome {
            generation,
            result: Ok(r),
        });
    }
}

fn apply(cmds: Vec<PlayerCommand>, player: &mut Box<dyn Player>, load_gate: &mut LoadGate) {
    for cmd in cmds {
        match cmd {
            PlayerCommand::Load(r) => {
                // M5.2: never resolve yt-dlp on the UI thread.
                let (generation, cancel) = load_gate.bump();
                resolve_for_player_async(r, generation, cancel, &load_gate.tx);
            }
            PlayerCommand::Play => {
                let _ = player.play();
            }
            PlayerCommand::Pause => {
                let _ = player.pause();
            }
            PlayerCommand::Resume => {
                let _ = player.resume();
            }
            PlayerCommand::TogglePause => {
                let _ = player.toggle_pause();
            }
            PlayerCommand::Stop => {
                let _ = player.stop();
            }
            PlayerCommand::SeekTo(d) => {
                let _ = player.seek_to(d);
            }
            PlayerCommand::SeekBy(s) => {
                let _ = player.seek_by(s);
            }
            PlayerCommand::Next => {
                let _ = player.next();
            }
            PlayerCommand::Previous => {
                let _ = player.previous();
            }
            PlayerCommand::SetVolume(v) => {
                let _ = player.set_volume(v);
            }
            PlayerCommand::Shutdown => {
                let _ = player.shutdown();
            }
        }
    }
}

/// `/` search. YouTube `yt-dlp ytsearch` + local filter. no shell; no crash.
/// The query lives in the result so clearing the input box cannot drop it.
struct SearchResult {
    generation: u64,
    query: String,
    tracks: Vec<crate::core::model::Track>,
    from_youtube: bool,
}

/// M5.2: kick off search on a worker thread; return immediately. The UI
/// keeps polling keys/rendering; results arrive via `search_rx`.
/// A newer submit cancels the previous yt-dlp and ignores its result.
fn on_search(
    state: &mut AppState,
    tx: &mpsc::Sender<SearchResult>,
    generation: &mut u64,
    cancel: &mut crate::sources::ytdlp::Cancellation,
) {
    let query = state.search_query.trim().to_string();
    if query.is_empty() || crate::core::update::is_help_query(&query) {
        return;
    }
    cancel.cancel();
    *generation = generation.wrapping_add(1);
    let generation = *generation;
    let job_cancel = crate::sources::ytdlp::Cancellation::new();
    *cancel = job_cancel.clone();
    state.status_line = format!("searching '{query}'…");
    let tx = tx.clone();
    let _ = std::thread::Builder::new()
        .name("termplay-search".into())
        .spawn(move || {
            let (tracks, from_youtube) = search_worker(&query, &job_cancel);
            if job_cancel.is_cancelled() {
                return;
            }
            let _ = tx.send(SearchResult {
                generation,
                query,
                tracks,
                from_youtube,
            });
        });
}

/// Runs on the worker thread only.
fn search_worker(
    query: &str,
    cancel: &crate::sources::ytdlp::Cancellation,
) -> (Vec<crate::core::model::Track>, bool) {
    if cancel.is_cancelled() {
        return (Vec::new(), false);
    }
    if is_youtube_url(query) {
        let src = crate::sources::YouTubeSource::new(query);
        if is_playlist_url(query) {
            match src.resolve_playlist_with_cancel(query, cancel) {
                Ok(pl) => (
                    pl.entries.into_iter().map(|e| e.track).collect::<Vec<_>>(),
                    true,
                ),
                Err(_) => (Vec::new(), true),
            }
        } else {
            (
                crate::sources::Source::tracks(&src).unwrap_or_default(),
                true,
            )
        }
    } else if query.starts_with("ytsearch") || query.starts_with("yt-search") {
        let src = crate::sources::YouTubeSource::new("");
        let q = query.split_once(':').map(|x| x.1).unwrap_or(query);
        (
            src.search_limit_with_cancel(q, YOUTUBE_SEARCH_LIMIT, cancel)
                .unwrap_or_default(),
            true,
        )
    } else {
        let src = crate::sources::YouTubeSource::new("");
        match src.search_limit_with_cancel(query, YOUTUBE_SEARCH_LIMIT, cancel) {
            Ok(t) if !t.is_empty() => (t, true),
            _ => (Vec::new(), false),
        }
    }
}

fn apply_search_result(
    state: &mut AppState,
    res: SearchResult,
    base_library: &[crate::core::model::Track],
) {
    let mut tracks = res.tracks;
    let mut from_youtube = res.from_youtube;
    if tracks.is_empty() {
        tracks = local_filter(base_library, &res.query);
        from_youtube = false;
    }
    if tracks.is_empty() {
        state.status_line = format!("no results for '{}'", res.query);
        return;
    }
    state.results_query = res.query.clone();
    state.library = tracks;
    rebuild_queue_from_library(state);
    state.status_line = if from_youtube {
        format!(
            "youtube: {} result(s) for '{}'",
            state.library.len(),
            res.query
        )
    } else {
        format!(
            "local: {} result(s) for '{}'",
            state.library.len(),
            res.query
        )
    };
}

fn local_filter(
    library: &[crate::core::model::Track],
    query: &str,
) -> Vec<crate::core::model::Track> {
    let q = query.to_lowercase();
    library
        .iter()
        .filter(|t| {
            t.title.to_lowercase().contains(&q)
                || t.artist_line().to_lowercase().contains(&q)
                || t.album.as_deref().unwrap_or("").to_lowercase().contains(&q)
        })
        .cloned()
        .collect()
}

fn rebuild_queue_from_library(state: &mut AppState) {
    let entries = state
        .library
        .iter()
        .enumerate()
        .map(|(i, t)| crate::core::model::QueueEntry {
            id: crate::core::model::QueueEntryId(format!("search-q{i}")),
            track: t.clone(),
        })
        .collect();
    state.queue = crate::core::queue::Queue::new(entries);
}

fn is_youtube_url(q: &str) -> bool {
    q.contains("youtube.com") || q.contains("youtu.be") || q.starts_with("ytsearch")
}

fn is_playlist_url(q: &str) -> bool {
    q.contains("list=") || q.contains("/playlist")
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use crate::core::model::{PlaybackResource, PlaybackResourceKind};

    #[test]
    fn youtube_page_is_not_playable() {
        assert!(super::is_unresolved_youtube(
            "https://www.youtube.com/watch?v=abc"
        ));
        assert!(super::is_unresolved_youtube("https://youtu.be/abc"));
        assert!(super::is_unresolved_youtube("ytsearch5:miles davis"));
        assert!(!super::is_unresolved_youtube(
            "https://rr3---sn.googlevideo.com/videoplayback?id=1&source=youtube&origin=https://www.youtube.com"
        ));
        assert!(!super::is_unresolved_youtube("/music/track.flac"));
        let page = PlaybackResource {
            kind: PlaybackResourceKind::Url,
            target: "https://www.youtube.com/watch?v=abc".into(),
            duration: None,
            temporary: true,
        };
        assert!(!super::is_playable_audio(&page));
    }

    #[test]
    fn stale_generation_is_not_current() {
        let mut gate = super::LoadGate::new(mpsc::channel().0);
        let (first, _) = gate.bump();
        let (second, _) = gate.bump();
        assert_ne!(first, gate.generation);
        assert_eq!(second, gate.generation);
    }

    #[test]
    fn local_filter_uses_the_base_library() {
        let base = crate::core::state::mock_tracks();
        let hits = super::local_filter(&base, "ferris");
        assert!(!hits.is_empty());
        assert!(super::local_filter(&base, "no-such-track-xyz").is_empty());
    }
}
