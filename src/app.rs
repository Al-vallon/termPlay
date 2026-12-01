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

    let (mut player, simulated): (Box<dyn Player>, bool) = if has_local {
        match MpvPlayer::new() {
            Ok(p) => (Box::new(p), false),
            Err(_) => (Box::new(SimulatedPlayer::new()), true), // fallback; no crash
        }
    } else {
        (Box::new(SimulatedPlayer::new()), true) // M1 simulated; labelled
    };

    let mut state = if !simulated {
        AppState::new_local(local_tracks)
    } else {
        AppState::new_mock()
    };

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

fn apply(cmds: Vec<PlayerCommand>, player: &mut Box<dyn Player>) {
    for cmd in cmds {
        match cmd {
            PlayerCommand::Load(r) => {
                let _ = player.load(&r); // failure → event; never panic/crash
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
