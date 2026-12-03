//! Pure state transitions. No I/O, no terminal, no mpv. Returns `Effects`
//! (player commands) for `app` to apply. Playback failure is handled, never a
//! panic. `update` is deterministic and unit-tested.

use crate::core::event::{AppEvent, Command, Effects};
use crate::core::model::resource_for;
use crate::core::player::{PlaybackStatus, PlayerCommand, PlayerEvent, Volume};
use crate::core::state::{AppState, Focus, PlaybackState, UiMode};

/// `/help` in the search box opens the command list instead of yt-dlp.
pub(crate) fn is_help_query(query: &str) -> bool {
    let q = query.trim().trim_start_matches('/');
    !q.is_empty() && q.eq_ignore_ascii_case("help")
}

pub fn update(state: &mut AppState, event: AppEvent) -> Effects {
    match event {
        AppEvent::Resize { width, height } => {
            state.size = (width, height);
            Effects::none()
        }
        AppEvent::Tick => {
            state.tick = state.tick.wrapping_add(1);
            Effects::none()
        }
        AppEvent::Quit => {
            state.should_quit = true;
            Effects::player(vec![PlayerCommand::Shutdown])
        }
        AppEvent::Input(cmd) => apply_command(state, cmd),
        AppEvent::Playback(pe) => apply_player_event(state, pe),
    }
}

fn apply_command(state: &mut AppState, cmd: Command) -> Effects {
    match cmd {
        Command::None => Effects::none(),

        Command::Quit => {
            state.should_quit = true;
            Effects::player(vec![PlayerCommand::Shutdown])
        }

        // ---- navigation (Vim + arrows handled in `input`; core just reacts) ----
        Command::Up => {
            move_up(state);
            Effects::none()
        }
        Command::Down => {
            move_down(state);
            Effects::none()
        }
        Command::Left | Command::FocusLeft => {
            state.focus = state.focus.left();
            Effects::none()
        }
        Command::Right | Command::FocusRight => {
            state.focus = state.focus.right();
            Effects::none()
        }

        // ---- queue selection + playback ----
        Command::Select => select_current(state),
        Command::TogglePause => toggle_pause(state),
        Command::Next => advance(state, Direction::Next),
        Command::Previous => advance(state, Direction::Previous),

        Command::VolumeUp => set_volume(state, state.volume.saturating_add_step()),
        Command::VolumeDown => set_volume(state, state.volume.saturating_sub_step()),

        // ---- search (hook; filtering itself is not part of milestone 1) ----
        Command::Search => {
            match state.mode {
                UiMode::Search => {
                    state.mode = UiMode::Normal;
                    state.search_query.clear();
                }
                _ => state.mode = UiMode::Search,
            }
            Effects::none()
        }
        Command::SearchInput(c) => {
            if state.mode == UiMode::Search {
                state.search_query.push(c);
            }
            Effects::none()
        }
        Command::SearchBackspace => {
            if state.mode == UiMode::Search {
                state.search_query.pop();
            }
            Effects::none()
        }
        Command::SearchSubmit => {
            // `/help` opens the command list. `app` skips yt-dlp for that query.
            let help = is_help_query(&state.search_query);
            state.search_query.clear();
            if help {
                state.mode = UiMode::Help;
                state.status_line = "/help — Esc to close".into();
            } else {
                state.mode = UiMode::Normal;
            }
            Effects::none()
        }
        Command::SearchCancel => {
            state.mode = UiMode::Normal;
            state.search_query.clear();
            Effects::none()
        }

        // ---- help + theme ----
        Command::Help => {
            state.mode = if state.mode == UiMode::Help {
                UiMode::Normal
            } else {
                UiMode::Help
            };
            Effects::none()
        }
        Command::CycleTheme => {
            state.theme_kind = state.theme_kind.cycle();
            state.status_line = format!("theme: {}", state.theme_kind.label());
            Effects::none()
        }
        Command::ToggleDisplayVideo => {
            state.display_video = !state.display_video;
            state.status_line = if state.display_video {
                "display video on — Enter to apply".into()
            } else {
                "display video off — Enter to apply".into()
            };
            Effects::none()
        }
    }
}

#[derive(Clone, Copy)]
enum Direction {
    Next,
    Previous,
}

fn move_up(state: &mut AppState) {
    // queue/list navigation for center + right panels
    if state.focus == Focus::Right || state.focus == Focus::Center {
        state.queue.select_up();
    }
}

fn move_down(state: &mut AppState) {
    if state.focus == Focus::Right || state.focus == Focus::Center {
        state.queue.select_down();
    }
}

fn select_current(state: &mut AppState) -> Effects {
    if state.queue.is_empty() {
        state.status_line = "queue is empty".into();
        return Effects::none();
    }
    let id = state.queue.select_current_from_selected();
    let Some(entry) = state.queue.current_entry().cloned() else {
        return Effects::none();
    };
    let resource = resource_for(&entry);
    state.playback = PlaybackState {
        status: PlaybackStatus::Loading,
        current: id.clone(),
        position: std::time::Duration::ZERO,
        duration: entry.track.duration,
    };
    state.status_line = format!("loading: {}", entry.track.title);
    Effects::player(vec![PlayerCommand::Load(resource)])
}

fn advance(state: &mut AppState, dir: Direction) -> Effects {
    let id = match dir {
        Direction::Next => state.queue.next(),
        Direction::Previous => state.queue.previous(),
    };
    match id {
        Some(_) => {
            let Some(entry) = state.queue.current_entry().cloned() else {
                return Effects::none();
            };
            let resource = resource_for(&entry);
            state.playback = PlaybackState {
                status: PlaybackStatus::Loading,
                current: state.queue.current_entry().map(|e| e.id.clone()),
                position: std::time::Duration::ZERO,
                duration: entry.track.duration,
            };
            state.status_line = format!("loading: {}", entry.track.title);
            Effects::player(vec![PlayerCommand::Load(resource)])
        }
        None => {
            // No next/previous: stop cleanly.
            state.playback.status = PlaybackStatus::Stopped;
            state.playback.position = std::time::Duration::ZERO;
            Effects::player(vec![PlayerCommand::Stop])
        }
    }
}

fn toggle_pause(state: &mut AppState) -> Effects {
    match state.playback.status {
        PlaybackStatus::Playing => {
            state.playback.status = PlaybackStatus::Paused;
            Effects::player(vec![PlayerCommand::Pause])
        }
        PlaybackStatus::Paused => {
            state.playback.status = PlaybackStatus::Playing;
            Effects::player(vec![PlayerCommand::Resume])
        }
        PlaybackStatus::Stopped | PlaybackStatus::Ended | PlaybackStatus::Error => {
            // Space on a stopped track starts the selected entry.
            select_current(state)
        }
        _ => Effects::player(vec![PlayerCommand::TogglePause]),
    }
}

fn set_volume(state: &mut AppState, volume: Volume) -> Effects {
    state.volume = volume;
    Effects::player(vec![PlayerCommand::SetVolume(volume)])
}

fn apply_player_event(state: &mut AppState, event: PlayerEvent) -> Effects {
    match event {
        PlayerEvent::Started => {
            state.playback.status = PlaybackStatus::Playing;
            Effects::none()
        }
        PlayerEvent::Paused => {
            state.playback.status = PlaybackStatus::Paused;
            Effects::none()
        }
        PlayerEvent::Resumed => {
            state.playback.status = PlaybackStatus::Playing;
            Effects::none()
        }
        PlayerEvent::Stopped => {
            state.playback.status = PlaybackStatus::Stopped;
            state.playback.position = std::time::Duration::ZERO;
            Effects::none()
        }
        PlayerEvent::PositionChanged(pos) => {
            state.playback.position = pos;
            Effects::none()
        }
        PlayerEvent::DurationKnown(d) => {
            state.playback.duration = Some(d);
            Effects::none()
        }
        PlayerEvent::Seeked(pos) => {
            state.playback.position = pos;
            Effects::none()
        }
        PlayerEvent::Buffering(b) => {
            state.playback.status = if b {
                PlaybackStatus::Buffering
            } else if state.playback.status == PlaybackStatus::Buffering {
                PlaybackStatus::Playing
            } else {
                state.playback.status
            };
            Effects::none()
        }
        PlayerEvent::TrackEnded => {
            state.playback.status = PlaybackStatus::Ended;
            state.status_line = "track ended (simulated)".into();
            Effects::none()
        }
        PlayerEvent::NextRequested => apply_command(state, Command::Next),
        PlayerEvent::PreviousRequested => apply_command(state, Command::Previous),
        PlayerEvent::VolumeChanged(v) => {
            state.volume = v;
            Effects::none()
        }
        PlayerEvent::Error(err) => {
            // Playback failure must not crash the TUI.
            state.playback.status = PlaybackStatus::Error;
            state.status_line = format!("playback error: {err}");
            Effects::none()
        }
        PlayerEvent::ProcessTerminated => {
            state.playback.status = PlaybackStatus::Error;
            state.status_line = "player process terminated".into();
            Effects::none()
        }
        PlayerEvent::Reconnected => {
            state.status_line = "player reconnected".into();
            Effects::none()
        }
        PlayerEvent::StreamTitle(title) => {
            // M6 radio ICY title; not a playback failure
            state.status_line = format!("stream: {title}");
            Effects::none()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::event::Command;
    use crate::core::state::{AppState, UiMode};

    fn app() -> AppState {
        AppState::new_mock()
    }

    #[test]
    fn resize_updates_size() {
        let mut s = app();
        update(
            &mut s,
            AppEvent::Resize {
                width: 10,
                height: 5,
            },
        );
        assert_eq!(s.size, (10, 5));
    }

    #[test]
    fn vim_navigation_moves_queue_when_focused() {
        let mut s = app();
        s.focus = Focus::Right;
        update(&mut s, AppEvent::Input(Command::Down));
        assert_eq!(s.queue.selected, 1);
        update(&mut s, AppEvent::Input(Command::Up));
        assert_eq!(s.queue.selected, 0);
    }

    #[test]
    fn horizontal_focus_moves_between_panels() {
        let mut s = app();
        assert_eq!(s.focus, Focus::Center);
        update(&mut s, AppEvent::Input(Command::Left));
        assert_eq!(s.focus, Focus::Left);
        update(&mut s, AppEvent::Input(Command::Right));
        assert_eq!(s.focus, Focus::Center);
    }

    #[test]
    fn select_loads_current_entry() {
        let mut s = app();
        s.queue.select(2);
        let fx = update(&mut s, AppEvent::Input(Command::Select));
        assert_eq!(s.queue.current, Some(2));
        assert_eq!(s.playback.status, PlaybackStatus::Loading);
        assert!(matches!(fx.player.first(), Some(PlayerCommand::Load(_))));
        assert_eq!(
            s.playback.duration,
            s.queue.current_entry().unwrap().track.duration
        );
    }

    #[test]
    fn toggle_pause_play_pause_resume() {
        let mut s = app();
        // from stopped, space starts
        let fx = update(&mut s, AppEvent::Input(Command::TogglePause));
        assert!(matches!(fx.player.first(), Some(PlayerCommand::Load(_))));
        s.playback.status = PlaybackStatus::Playing;
        let fx = update(&mut s, AppEvent::Input(Command::TogglePause));
        assert_eq!(s.playback.status, PlaybackStatus::Paused);
        assert!(fx.player.contains(&PlayerCommand::Pause));
        let fx = update(&mut s, AppEvent::Input(Command::TogglePause));
        assert_eq!(s.playback.status, PlaybackStatus::Playing);
        assert!(fx.player.contains(&PlayerCommand::Resume));
    }

    #[test]
    fn next_previous_advance_queue() {
        let mut s = app();
        update(&mut s, AppEvent::Input(Command::Select));
        update(&mut s, AppEvent::Input(Command::Next));
        assert_eq!(s.queue.current, Some(1));
        update(&mut s, AppEvent::Input(Command::Previous));
        assert_eq!(s.queue.current, Some(0));
    }

    #[test]
    fn volume_clamps_and_emits() {
        let mut s = app();
        let fx = update(&mut s, AppEvent::Input(Command::VolumeUp));
        assert_eq!(s.volume.percent(), 85);
        assert!(
            fx.player
                .contains(&PlayerCommand::SetVolume(Volume::new(85)))
        );
        s.volume = Volume::new(100);
        update(&mut s, AppEvent::Input(Command::VolumeUp));
        assert_eq!(s.volume.percent(), 100);
    }

    #[test]
    fn playback_error_does_not_panic() {
        let mut s = app();
        update(
            &mut s,
            AppEvent::Playback(PlayerEvent::Error(
                crate::core::player::PlayerError::Unavailable("x".into()),
            )),
        );
        assert_eq!(s.playback.status, PlaybackStatus::Error);
        assert!(s.status_line.contains("error"));
    }

    #[test]
    fn track_ended_sets_ended() {
        let mut s = app();
        s.playback.status = PlaybackStatus::Playing;
        update(&mut s, AppEvent::Playback(PlayerEvent::TrackEnded));
        assert_eq!(s.playback.status, PlaybackStatus::Ended);
    }

    #[test]
    fn quit_sets_flag_and_shutdown() {
        let mut s = app();
        let fx = update(&mut s, AppEvent::Input(Command::Quit));
        assert!(s.should_quit);
        assert!(fx.player.contains(&PlayerCommand::Shutdown));
    }

    #[test]
    fn theme_cycles() {
        let mut s = app();
        let start = s.theme_kind;
        update(&mut s, AppEvent::Input(Command::CycleTheme));
        assert_ne!(s.theme_kind, start);
    }

    #[test]
    fn display_video_toggles_without_loading() {
        let mut s = app();
        assert!(!s.display_video);
        let fx = update(&mut s, AppEvent::Input(Command::ToggleDisplayVideo));
        assert!(s.display_video);
        assert!(fx.player.is_empty());
        assert!(s.status_line.contains("Enter"));
        update(&mut s, AppEvent::Input(Command::ToggleDisplayVideo));
        assert!(!s.display_video);
    }

    #[test]
    fn help_toggles() {
        let mut s = app();
        update(&mut s, AppEvent::Input(Command::Help));
        assert_eq!(s.mode, UiMode::Help);
        update(&mut s, AppEvent::Input(Command::Help));
        assert_eq!(s.mode, UiMode::Normal);
    }

    #[test]
    fn search_hook_opens_and_submits_without_crash() {
        let mut s = app();
        update(&mut s, AppEvent::Input(Command::Search));
        assert_eq!(s.mode, UiMode::Search);
        update(&mut s, AppEvent::Input(Command::SearchInput('a')));
        update(&mut s, AppEvent::Input(Command::SearchSubmit));
        assert_eq!(s.mode, UiMode::Normal);
    }

    #[test]
    fn slash_help_opens_the_command_list() {
        let mut s = app();
        update(&mut s, AppEvent::Input(Command::Search));
        for c in ['h', 'e', 'l', 'p'] {
            update(&mut s, AppEvent::Input(Command::SearchInput(c)));
        }
        update(&mut s, AppEvent::Input(Command::SearchSubmit));
        assert_eq!(s.mode, UiMode::Help);
        assert!(s.search_query.is_empty());
    }
}
