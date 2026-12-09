//! Event loop + wiring. `AppState` is owned by the event loop; player and
//! search work are kept off the UI thread.

use std::io::{self, Stdout};
use std::time::{Duration, Instant};

use crossterm::event::{self, Event};
use ratatui::{Terminal, backend::CrosstermBackend};

use crate::app_playback::PlaybackSession;
use crate::app_spectrum::SpectrumSession;
use crate::core::event::{AppEvent, InputEvent};
use crate::core::player::{Player, PlayerError, PlayerEvent};
use crate::core::state::AppState;
use crate::core::update::update;
use crate::input::{Keymap, to_input_event};
use crate::player::{MpvPlayer, SimulatedPlayer};
use crate::sources::LocalSource;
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
    fn from(error: io::Error) -> Self {
        AppError::Io(error)
    }
}

impl From<PlayerError> for AppError {
    fn from(error: PlayerError) -> Self {
        AppError::Player(error)
    }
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

    let mut spectrum = SpectrumSession::new(spectrum_bars, mpv_pid);
    let mut playback = PlaybackSession::new(if has_local { local_tracks } else { Vec::new() });

    if mpv_ok && mpv_pid.is_none() {
        state.capture_note = "PCM capture inactive: mpv pid unavailable".into();
    }
    let mut last = Instant::now();

    loop {
        let dt = last.elapsed();
        last = Instant::now();

        player.tick(dt);
        let playing = state.playback.status == crate::core::player::PlaybackStatus::Playing;
        spectrum.advance(dt, playing);

        let mut raw_events = Vec::new();
        if event::poll(POLL)? {
            raw_events.push(event::read()?);
            while event::poll(Duration::ZERO)? {
                raw_events.push(event::read()?);
            }
        }

        for raw in raw_events {
            let Some(application_event) = map_terminal_event(&raw, state.mode, &keymap) else {
                continue;
            };
            if matches!(
                application_event,
                AppEvent::Input(crate::core::event::Command::SearchSubmit)
            ) {
                playback.submit_search(&mut state);
            }
            let effects = update(&mut state, application_event);
            playback.apply(effects.player, &mut player, state.display_video);
        }

        let effects = update(&mut state, AppEvent::Tick);
        playback.apply(effects.player, &mut player, state.display_video);

        let mut mpv_died = false;
        for player_event in player.drain_events() {
            if matches!(player_event, PlayerEvent::ProcessTerminated) {
                mpv_died = true;
            }
            let effects = update(&mut state, AppEvent::Playback(player_event));
            playback.apply(effects.player, &mut player, state.display_video);
        }
        if mpv_died {
            spectrum.on_process_exit(&mut state.capture_note);
        }
        spectrum.follow_pid(player.poll_pid(), &mut state.capture_note);
        spectrum.poll(state.playback.status, &mut state.capture_note);

        playback.poll(&mut state, &mut player);

        state.spectrum = spectrum.frame();

        terminal.draw(|frame| crate::ui::render(frame, &state))?;
        if state.should_quit {
            break;
        }
    }

    playback.cancel();
    let _ = player.shutdown();
    Ok(())
}

fn map_terminal_event(
    event: &Event,
    mode: crate::core::state::UiMode,
    keymap: &Keymap,
) -> Option<AppEvent> {
    match to_input_event(event) {
        Some(InputEvent::Key(key)) => Some(AppEvent::Input(keymap.map_key(key, mode))),
        Some(InputEvent::Resize { width, height }) => Some(AppEvent::Resize { width, height }),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
