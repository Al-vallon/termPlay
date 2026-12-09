//! Event loop + wiring. `AppState` is owned by the event loop; player and
//! search work are kept off the UI thread.

use std::io::{self, Stdout};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event};
use ratatui::{Terminal, backend::CrosstermBackend};

use crate::app_search::{SearchPager, YOUTUBE_PAGE_SIZE, YOUTUBE_PREFETCH};
use crate::core::event::{AppEvent, InputEvent, PlayerCommand};
use crate::core::player::{Player, PlayerError, PlayerEvent};
use crate::core::state::AppState;
use crate::core::update::update;
use crate::input::{Keymap, to_input_event};
use crate::player::{MpvPlayer, SimulatedPlayer};
use crate::sources::{LocalSource, is_playlist_url, is_text_search, is_unresolved_youtube, is_youtube_url};
use crate::visualization::SimulatedSpectrum;

pub type Term = Terminal<CrosstermBackend<Stdout>>;
const POLL: Duration = Duration::from_millis(16);

#[derive(Debug)]
pub enum AppError {
    Io(io::Error),
    Player(PlayerError),
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppError::Io(error) => write!(f, "io error: {error}"),
            AppError::Player(error) => write!(f, "player error: {error}"),
        }
    }
}

impl std::error::Error for AppError {}

impl From<io::Error> for AppError {
    fn from(error: io::Error) -> Self { AppError::Io(error) }
}

impl From<PlayerError> for AppError {
    fn from(error: PlayerError) -> Self { AppError::Player(error) }
}

pub fn run(terminal: &mut Term) -> Result<(), AppError> {
    let local_tracks = std::env::var("TERMPLAY_MUSIC_DIR")
        .ok()
        .map(|directory| {
            let source = LocalSource::new(directory);
            crate::sources::Source::tracks(&source).unwrap_or_default()
        })
        .unwrap_or_default();
    let has_local = !local_tracks.is_empty();

    let mpv = MpvPlayer::new();
    let mpv_pid = mpv.as_ref().ok().and_then(|player| player.process_id());
    let (mut player, mpv_ok): (Box<dyn Player>, bool) = match mpv {
        Ok(player) => (Box::new(player), true),
        Err(_) => (Box::new(SimulatedPlayer::new()), false),
    };

    let mut state = if mpv_ok && has_local {
        AppState::new_local(local_tracks.clone())
    } else {
        AppState::new_mock()
    };
    state.simulated = !mpv_ok;
    state.youtube_ready = mpv_ok && crate::sources::ytdlp::YtDlp::new().available();
    state.local_count = if has_local { local_tracks.len() } else { 0 };

    if mpv_ok && !has_local {
        state.replace_library(Vec::new(), "youtube-q");
        state.origin = crate::core::state::LibraryOrigin::YouTube;
        state.status_line = if state.youtube_ready {
            "YouTube — / to search, scroll for more, or paste a playlist URL".into()
        } else {
            "yt-dlp not found — YouTube search unavailable".into()
        };
    }

    let config = crate::config::Config::load().unwrap_or_default();
    let keymap = Keymap::new(config.keys.clone());
    state.volume = crate::core::player::Volume::new(config.volume);
    state.theme_kind = config.theme.theme_kind();
    state.no_color = config.theme.no_color;
    state.unicode = config.theme.unicode;
    state.visualizer_enabled = config.visualizer.enabled;
    let spectrum_bars = config.visualizer.bars;

    let size = terminal.size()?;
    state.size = (size.width, size.height);
    let _ = player.set_volume(state.volume);

    let mut spectrum = SimulatedSpectrum::new(spectrum_bars);
    let (search_tx, search_rx) = mpsc::channel::<SearchResult>();
    let (load_tx, load_rx) = mpsc::channel::<LoadOutcome>();
    let mut load_gate = LoadGate::new(load_tx);
    let mut search_generation: u64 = 0;
    let mut search_cancel = crate::sources::ytdlp::Cancellation::new();
    let mut pager = SearchPager::default();
    let base_library = if has_local { local_tracks } else { Vec::new() };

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

        let mut raw_events = Vec::new();
        if event::poll(POLL)? {
            raw_events.push(event::read()?);
            while event::poll(Duration::ZERO)? { raw_events.push(event::read()?); }
        }

        for raw in raw_events {
            let Some(application_event) = map_terminal_event(&raw, state.mode, &keymap) else { continue };
            if matches!(application_event, AppEvent::Input(crate::core::event::Command::SearchSubmit)) {
                on_search(&mut state, &search_tx, &mut search_generation, &mut search_cancel, &mut pager);
            }
            let effects = update(&mut state, application_event);
            apply(effects.player, &mut player, &mut load_gate, state.display_video);
        }

        let effects = update(&mut state, AppEvent::Tick);
        apply(effects.player, &mut player, &mut load_gate, state.display_video);

        let mut mpv_died = false;
        for player_event in player.drain_events() {
            if matches!(player_event, PlayerEvent::ProcessTerminated) { mpv_died = true; }
            let effects = update(&mut state, AppEvent::Playback(player_event));
            apply(effects.player, &mut player, &mut load_gate, state.display_video);
        }
        if mpv_died {
            capture = None;
            has_real_pcm = false;
            state.capture_note = "PCM capture stopped (mpv exited)".into();
        }

        if let Some(new_pid) = player.poll_pid()
            && Some(new_pid) != capture_pid
        {
            capture = Some(crate::visualization::capture::PcmCapture::start(new_pid));
            capture_pid = Some(new_pid);
            has_real_pcm = false;
            if state.capture_note == "waiting for PipeWire node…" { state.capture_note.clear(); }
        }

        let mut drop_capture = false;
        if let Some(capture_state) = capture.as_mut() {
            use crate::visualization::capture::CaptureStatus;
            match capture_state.poll_status() {
                CaptureStatus::Failed(message) => {
                    has_real_pcm = false;
                    state.capture_note = message;
                    drop_capture = true;
                }
                CaptureStatus::Live(_) => {
                    if state.capture_note == "waiting for PipeWire node…"
                        || state.capture_note == "PCM capture stopped (mpv exited)"
                    { state.capture_note.clear(); }
                    let mut batch = Vec::new();
                    while let Some(pcm) = capture_state.try_recv() { batch.extend(pcm); }
                    if batch.is_empty() {
                        spectrum_quiet_frames = spectrum_quiet_frames.saturating_add(1);
                        if spectrum_quiet_frames > 4 { fft.release(); }
                    } else {
                        spectrum_quiet_frames = 0;
                        fft.push_pcm(&batch);
                        has_real_pcm = true;
                        state.capture_note.clear();
                    }
                }
                CaptureStatus::Starting => {
                    let active = matches!(state.playback.status,
                        crate::core::player::PlaybackStatus::Loading
                        | crate::core::player::PlaybackStatus::Playing
                        | crate::core::player::PlaybackStatus::Buffering);
                    if active && state.capture_note.is_empty() {
                        state.capture_note = "waiting for PipeWire node…".into();
                    } else if !active && state.capture_note == "waiting for PipeWire node…" {
                        state.capture_note.clear();
                    }
                }
            }
        }
        if drop_capture { capture = None; }

        while let Ok(message) = load_rx.try_recv() {
            if message.generation != load_gate.generation { continue; }
            match message.result {
                Ok(resource) => {
                    if let Err(error) = player.load(&resource) {
                        let effects = update(&mut state, AppEvent::Playback(PlayerEvent::Error(error)));
                        apply(effects.player, &mut player, &mut load_gate, state.display_video);
                    }
                }
                Err(error) => {
                    let effects = update(&mut state, AppEvent::Playback(PlayerEvent::Error(error)));
                    apply(effects.player, &mut player, &mut load_gate, state.display_video);
                }
            }
        }

        while let Ok(result) = search_rx.try_recv() {
            if result.generation != search_generation { continue; }
            if result.append {
                apply_search_page(&mut state, &mut pager, result);
            } else {
                apply_search_result(&mut state, result, &base_library, &mut pager);
            }
        }
        maybe_load_more(&mut state, &search_tx, search_generation, &search_cancel, &mut pager);

        state.spectrum = if has_real_pcm {
            let mut real = fft.frame();
            real.simulated = false;
            real
        } else {
            spectrum.frame()
        };

        terminal.draw(|frame| crate::ui::render(frame, &state))?;
        if state.should_quit { break; }
    }

    search_cancel.cancel();
    load_gate.cancel.cancel();
    let _ = player.shutdown();
    Ok(())
}

fn map_terminal_event(event: &Event, mode: crate::core::state::UiMode, keymap: &Keymap) -> Option<AppEvent> {
    match to_input_event(event) {
        Some(InputEvent::Key(key)) => Some(AppEvent::Input(keymap.map_key(key, mode))),
        Some(InputEvent::Resize { width, height }) => Some(AppEvent::Resize { width, height }),
        None => None,
    }
}

struct LoadOutcome { generation: u64, result: Result<crate::core::model::PlaybackResource, PlayerError> }

struct LoadGate {
    generation: u64,
    cancel: crate::sources::ytdlp::Cancellation,
    tx: mpsc::Sender<LoadOutcome>,
}

impl LoadGate {
    fn new(tx: mpsc::Sender<LoadOutcome>) -> Self {
        Self { generation: 0, cancel: crate::sources::ytdlp::Cancellation::new(), tx }
    }

    fn bump(&mut self) -> (u64, crate::sources::ytdlp::Cancellation) {
        self.cancel.cancel();
        self.generation = self.generation.wrapping_add(1);
        let cancel = crate::sources::ytdlp::Cancellation::new();
        self.cancel = cancel.clone();
        (self.generation, cancel)
    }
}

fn is_playable_audio(resource: &crate::core::model::PlaybackResource) -> bool {
    let target = resource.target.trim();
    !target.is_empty() && !is_unresolved_youtube(target)
}

fn resolve_for_player_async(resource: crate::core::model::PlaybackResource, generation: u64, cancel: crate::sources::ytdlp::Cancellation, tx: &mpsc::Sender<LoadOutcome>, show_video: bool) {
    use crate::core::model::PlaybackResourceKind;
    if resource.kind == PlaybackResourceKind::Url && is_unresolved_youtube(&resource.target) {
        let tx = tx.clone();
        let _ = std::thread::Builder::new()
            .name("termplay-resolve".into())
            .spawn(move || {
                if cancel.is_cancelled() { return; }
                let ytdlp = crate::sources::ytdlp::YtDlp::new();
                let result = if show_video {
                    match ytdlp.resolve_video_with_cancel(&resource.target, &cancel) {
                        Ok(resolved) if is_playable_audio(&resolved) => Ok(resolved),
                        Ok(_) => Err(PlayerError::LoadFailed("yt-dlp did not return a playable video URL".into())),
                        Err(error) => Err(error),
                    }
                } else {
                    match ytdlp.resolve_audio_with_cancel(&resource.target, &cancel) {
                        Ok(resolved) if is_playable_audio(&resolved) => Ok(resolved),
                        Ok(_) => Err(PlayerError::LoadFailed("yt-dlp did not return a playable audio URL".into())),
                        Err(error) => Err(error),
                    }
                };
                if !cancel.is_cancelled() { let _ = tx.send(LoadOutcome { generation, result }); }
            });
    } else {
        let mut resource = resource;
        if show_video && resource.kind == PlaybackResourceKind::File { resource.show_video = true; }
        let _ = tx.send(LoadOutcome { generation, result: Ok(resource) });
    }
}

fn apply(commands: Vec<PlayerCommand>, player: &mut Box<dyn Player>, load_gate: &mut LoadGate, show_video: bool) {
    for command in commands {
        match command {
            PlayerCommand::Load(resource) => {
                let (generation, cancel) = load_gate.bump();
                resolve_for_player_async(resource, generation, cancel, &load_gate.tx, show_video);
            }
            PlayerCommand::Play => { let _ = player.play(); }
            PlayerCommand::Pause => { let _ = player.pause(); }
            PlayerCommand::Resume => { let _ = player.resume(); }
            PlayerCommand::TogglePause => { let _ = player.toggle_pause(); }
            PlayerCommand::Stop => { let _ = player.stop(); }
            PlayerCommand::SeekTo(position) => { let _ = player.seek_to(position); }
            PlayerCommand::SeekBy(seconds) => { let _ = player.seek_by(seconds); }
            PlayerCommand::Next => { let _ = player.next(); }
            PlayerCommand::Previous => { let _ = player.previous(); }
            PlayerCommand::SetVolume(volume) => { let _ = player.set_volume(volume); }
            PlayerCommand::Shutdown => { let _ = player.shutdown(); }
        }
    }
}

struct SearchResult {
    generation: u64,
    query: String,
    tracks: Vec<crate::core::model::Track>,
    from_youtube: bool,
    append: bool,
    failed: bool,
}

fn on_search(state: &mut AppState, tx: &mpsc::Sender<SearchResult>, generation: &mut u64, cancel: &mut crate::sources::ytdlp::Cancellation, pager: &mut SearchPager) {
    let query = state.search_query.trim().to_string();
    if query.is_empty() || crate::core::update::is_help_query(&query) { return; }
    cancel.cancel();
    *generation = generation.wrapping_add(1);
    let job_cancel = crate::sources::ytdlp::Cancellation::new();
    *cancel = job_cancel.clone();
    pager.start(query.clone());
    state.status_line = format!("searching '{query}'…");
    spawn_search(tx.clone(), *generation, job_cancel, query, 1, YOUTUBE_PAGE_SIZE, false);
}

fn search_worker(query: &str, cancel: &crate::sources::ytdlp::Cancellation) -> (Vec<crate::core::model::Track>, bool) {
    if cancel.is_cancelled() { return (Vec::new(), false); }
    if is_youtube_url(query) {
        let source = crate::sources::YouTubeSource::new(query);
        if is_playlist_url(query) {
            match source.resolve_playlist_with_cancel(query, cancel) {
                Ok(playlist) => (playlist.entries.into_iter().map(|entry| entry.track).collect(), true),
                Err(_) => (Vec::new(), true),
            }
        } else { (crate::sources::Source::tracks(&source).unwrap_or_default(), true) }
    } else if query.starts_with("ytsearch") || query.starts_with("yt-search") {
        let source = crate::sources::YouTubeSource::new("");
        let query = query.split_once(':').map(|part| part.1).unwrap_or(query);
        (source.search_limit_with_cancel(query, YOUTUBE_PAGE_SIZE, cancel).unwrap_or_default(), true)
    } else {
        let source = crate::sources::YouTubeSource::new("");
        match source.search_limit_with_cancel(query, YOUTUBE_PAGE_SIZE, cancel) {
            Ok(tracks) if !tracks.is_empty() => (tracks, true),
            _ => (Vec::new(), false),
        }
    }
}

fn apply_search_result(state: &mut AppState, result: SearchResult, base_library: &[crate::core::model::Track], pager: &mut SearchPager) {
    let mut tracks = result.tracks;
    if tracks.is_empty() && !result.from_youtube { tracks = local_filter(base_library, &result.query); }
    if tracks.is_empty() {
        pager.loading = false;
        pager.exhausted = true;
        state.status_line = if result.from_youtube && is_playlist_url(&result.query) { "playlist unavailable".into() } else { format!("no results for '{}'", result.query) };
        return;
    }

    state.results_query = result.query.clone();
    state.replace_library(tracks, "search-q");
    let playlist = result.from_youtube && is_playlist_url(&result.query);
    state.origin = if playlist { crate::core::state::LibraryOrigin::Playlist } else if result.from_youtube { crate::core::state::LibraryOrigin::YouTube } else { crate::core::state::LibraryOrigin::Local };

    let count = state.library.len();
    state.status_line = if playlist {
        format!("playlist: {count} tracks")
    } else if result.from_youtube {
        if is_text_search(&result.query) && count >= YOUTUBE_PAGE_SIZE { format!("youtube: {count} result(s) for '{}' — scroll for more", result.query) } else { format!("youtube: {count} result(s) for '{}'", result.query) }
    } else {
        format!("local: {count} result(s) for '{}'", result.query)
    };
    pager.first_page_applied(count);
    if result.from_youtube && is_text_search(&result.query) { pager.query = result.query; }
}

fn local_filter(library: &[crate::core::model::Track], query: &str) -> Vec<crate::core::model::Track> {
    let query = query.to_lowercase();
    library.iter().filter(|track| {
        track.title.to_lowercase().contains(&query)
            || track.artist_line().to_lowercase().contains(&query)
            || track.album.as_deref().unwrap_or("").to_lowercase().contains(&query)
    }).cloned().collect()
}

fn spawn_search(tx: mpsc::Sender<SearchResult>, generation: u64, cancel: crate::sources::ytdlp::Cancellation, query: String, start: usize, end: usize, append: bool) {
    let _ = std::thread::Builder::new().name("termplay-search".into()).spawn(move || {
        let (tracks, from_youtube, failed) = if append {
            let source = crate::sources::YouTubeSource::new("");
            match source.search_page_with_cancel(&query, start, end, &cancel) {
                Ok(tracks) => (tracks, true, false),
                Err(_) => (Vec::new(), true, true),
            }
        } else {
            let (tracks, from_youtube) = search_worker(&query, &cancel);
            (tracks, from_youtube, false)
        };
        if !cancel.is_cancelled() {
            let _ = tx.send(SearchResult { generation, query, tracks, from_youtube, append, failed });
        }
    });
}

fn maybe_load_more(state: &mut AppState, tx: &mpsc::Sender<SearchResult>, generation: u64, cancel: &crate::sources::ytdlp::Cancellation, pager: &mut SearchPager) {
    if !pager.can_load_more(Instant::now()) { return; }
    if state.origin != crate::core::state::LibraryOrigin::YouTube { return; }
    if state.results_query != pager.query || !is_text_search(&pager.query) { return; }
    let count = state.library.len();
    if count == 0 || state.queue.selected + YOUTUBE_PREFETCH < count { return; }
    let start = pager.loaded + 1;
    if start > crate::sources::ytdlp::SEARCH_HARD_CAP { pager.exhausted = true; return; }
    let end = (start + YOUTUBE_PAGE_SIZE - 1).min(crate::sources::ytdlp::SEARCH_HARD_CAP);
    pager.loading = true;
    state.status_line = format!("loading more… ({count} so far)");
    spawn_search(tx.clone(), generation, cancel.clone(), pager.query.clone(), start, end, true);
}

fn apply_search_page(state: &mut AppState, pager: &mut SearchPager, result: SearchResult) {
    if result.failed {
        if pager.page_failed() {
            state.status_line = format!("youtube: {} result(s)", state.library.len());
        } else {
            state.status_line = format!("youtube: {} result(s) — retrying…", state.library.len());
        }
        return;
    }
    let got = result.tracks.len();
    state.append_library(result.tracks, "search-q");
    pager.page_applied(got, crate::sources::ytdlp::SEARCH_HARD_CAP);
    let total = state.library.len();
    state.status_line = if pager.exhausted { format!("youtube: {total} result(s) for '{}'", result.query) } else { format!("youtube: {total} result(s) for '{}' — scroll for more", result.query) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{PlaybackResource, PlaybackResourceKind};

    #[test]
    fn youtube_page_is_not_playable() {
        let page = PlaybackResource { kind: PlaybackResourceKind::Url, target: "https://www.youtube.com/watch?v=abc".into(), duration: None, temporary: true, show_video: false, audio_track: None };
        assert!(is_unresolved_youtube(&page.target));
        assert!(!is_playable_audio(&page));
    }

    #[test]
    fn stale_generation_is_not_current() {
        let mut gate = LoadGate::new(mpsc::channel().0);
        let (first, _) = gate.bump();
        let (second, _) = gate.bump();
        assert_ne!(first, gate.generation);
        assert_eq!(second, gate.generation);
    }

    #[test]
    fn append_keeps_cursor_and_skips_duplicates() {
        let mut state = AppState::new_mock();
        state.queue.selected = 3;
        let before = state.library.len();
        let mut extra = state.library[0].clone();
        extra.id = crate::core::model::TrackId("page-2".into());
        let duplicate = state.library[1].clone();
        state.append_library(vec![duplicate, extra], "search-q");
        assert_eq!(state.queue.selected, 3);
        assert_eq!(state.library.len(), before + 1);
        assert_eq!(state.queue.len(), before + 1);
    }
}
