//! Event loop + wiring. **Single owner** of [`AppState`]; no shared mutable
//! state; no async. Responsive: `crossterm::event::poll(timeout)`, drain
//! player channel, never block UI on player; render pure.
//!
//! Playback failure does **not** crash the TUI (`PlayerEvent::Error`).
//! `PlayerCommand` effects from pure `update` are applied here to `Box<dyn Player>`.

use std::io::{self, Stdout};
use std::time::{Duration, Instant};

use crossterm::event::{self, Event};
use ratatui::{Terminal, backend::CrosstermBackend};

use crate::core::event::InputEvent;
use crate::core::event::{AppEvent, PlayerCommand};
use crate::core::player::{Player, PlayerError};
use crate::core::state::AppState;
use crate::core::update::update;
use crate::input::{Keymap, to_input_event};
use crate::player::{MpvPlayer, SimulatedPlayer};
use crate::sources::LocalSource;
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

    let mut last = Instant::now();

    loop {
        let dt = last.elapsed();
        last = Instant::now();

        // ---- gather input (non-blocking; short poll) ----
        let mut events: Vec<AppEvent> = Vec::new();
        if event::poll(POLL)? {
            collect_event(&mut events, event::read()?, state.mode, &keymap);
            // drain any additional ready events
            while event::poll(Duration::ZERO)? {
                collect_event(&mut events, event::read()?, state.mode, &keymap);
            }
        }
        events.push(AppEvent::Tick);

        // ---- advance simulated player + spectrum (no shared state) ----
        player.tick(dt);
        let playing = state.playback.status == crate::core::player::PlaybackStatus::Playing;
        spectrum.update(dt, playing);
        state.spectrum = spectrum.frame();

        // ---- apply input/app events (pure update → effects) ----
        for ev in events {
            // M5.1: `/` search -> `yt-dlp` (YouTube) + local filter; no shell; no crash.
            if matches!(
                ev,
                AppEvent::Input(crate::core::event::Command::SearchSubmit)
            ) {
                on_search(&mut state, &mut player);
                // `update` also clears mode/query; still run it for consistent state
            }
            let fx = update(&mut state, ev);
            apply(fx.player, &mut player);
        }

        // ---- feed playback events back (separate channel) ----
        for pe in player.drain_events() {
            let fx = update(&mut state, AppEvent::Playback(pe));
            apply(fx.player, &mut player);
        }

        // re-read spectrum after updates (still independent)
        state.spectrum = spectrum.frame();

        // ---- render (pure; separate from transitions) ----
        terminal.draw(|frame| crate::ui::render(frame, &state))?;

        if state.should_quit {
            break;
        }
    }

    // cleanup: never leave a backend running
    let _ = player.shutdown();
    Ok(())
}

fn collect_event(
    events: &mut Vec<AppEvent>,
    ev: Event,
    mode: crate::core::state::UiMode,
    keymap: &Keymap,
) {
    match to_input_event(&ev) {
        Some(InputEvent::Key(k)) => {
            events.push(AppEvent::Input(keymap.map_key(k, mode)));
        }
        Some(InputEvent::Resize { width, height }) => {
            events.push(AppEvent::Resize { width, height });
        }
        None => {}
    }
}

fn resolve_for_player(
    r: &crate::core::model::PlaybackResource,
) -> crate::core::model::PlaybackResource {
    use crate::core::model::PlaybackResourceKind;
    // YouTube `Url` (not a direct audio stream, not `Stream` radio): `yt-dlp`.
    if r.kind == PlaybackResourceKind::Url
        && (r.target.contains("youtube.com") || r.target.contains("youtu.be"))
    {
        let y = crate::sources::ytdlp::YtDlp::new();
        if let Ok(resolved) = y.resolve_audio(&r.target) {
            return resolved; // temporary audio-only stream; no shell
        }
        // `PlayerEvent::Error` surfaces; fall back to `r` (still no crash)
    }
    r.clone()
}

fn apply(cmds: Vec<PlayerCommand>, player: &mut Box<dyn Player>) {
    for cmd in cmds {
        match cmd {
            PlayerCommand::Load(r) => {
                // M5.1: isolated yt-dlp resolves YouTube page → temporary audio
                // stream; `mpv --ytdl=no`. no shell; no crash; fallback to `r`.
                let resource = resolve_for_player(&r);
                let _ = player.load(&resource); // failure → event; never panic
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
/// `yt-dlp` synchronous in app thread (no async M1-M6); bounded; fallback.
fn on_search(state: &mut AppState, player: &mut Box<dyn Player>) {
    let query = state.search_query.trim().to_string();
    if query.is_empty() {
        return;
    }

    // Detect YouTube intent: explicit URL/playlist, or search term.
    let (tracks, from_youtube) = if is_youtube_url(&query) {
        let src = crate::sources::YouTubeSource::new(&query);
        // playlist?
        if is_playlist_url(&query) {
            match src.resolve_playlist(&query) {
                Ok(pl) => (
                    pl.entries.into_iter().map(|e| e.track).collect::<Vec<_>>(),
                    true,
                ),
                Err(_) => (Vec::new(), true),
            }
        } else {
            let t = crate::sources::Source::tracks(&src).unwrap_or_default();
            (t, true)
        }
    } else if query.starts_with("ytsearch") || query.starts_with("yt-search") {
        let src = crate::sources::YouTubeSource::new("");
        let q = query.split_once(':').map(|x| x.1).unwrap_or(&query);
        (src.search_limit(q, 10).unwrap_or_default(), true)
    } else {
        // Default `/` search: try YouTube song search (network); fallback local filter.
        let src = crate::sources::YouTubeSource::new("");
        match src.search_limit(&query, 10) {
            Ok(t) if !t.is_empty() => (t, true),
            _ => (local_filter(state, &query), false),
        }
    };

    if tracks.is_empty() {
        // honest local fallback filter
        let local = local_filter(state, &query);
        if !local.is_empty() {
            state.library = local;
            rebuild_queue_from_library(state);
            state.status_line = format!("local search: {}", state.library.len());
        } else {
            state.status_line = format!("no results for '{query}'");
        }
        return;
    }

    state.library = tracks;
    rebuild_queue_from_library(state);
    state.status_line = if from_youtube {
        format!("youtube: {} result(s) for '{query}'", state.library.len())
    } else {
        format!("{} result(s) for '{query}'", state.library.len())
    };

    // select first result (user can Enter); not auto-play to avoid surprise.
    let _ = player;
}

fn local_filter(state: &AppState, query: &str) -> Vec<crate::core::model::Track> {
    let q = query.to_lowercase();
    state
        .library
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
