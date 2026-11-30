//! `SimulatedPlayer`: implements [`Player`] **without real audio**.
//! Honestly labelled simulated. Same event/command contract as `MpvPlayer`
//! will have, so UI/state do not change when swapping backends.
//!
//! Error injection (`inject_error`, `fail_on_load`) exists for tests and to
//! prove playback failure does not crash the TUI.

use std::time::Duration;

use crate::core::model::PlaybackResource;
use crate::core::player::{PlaybackStatus, Player, PlayerError, PlayerEvent, Volume};

#[derive(Debug)]
pub struct SimulatedPlayer {
    status: PlaybackStatus,
    position: Duration,
    duration: Option<Duration>,
    volume: Volume,
    events: Vec<PlayerEvent>,
    /// test hook: next load fails
    fail_on_load: bool,
    /// whether currently paused (status mirrors, kept explicit)
    resource_loaded: bool,
}

impl SimulatedPlayer {
    pub fn new() -> Self {
        Self {
            status: PlaybackStatus::Stopped,
            position: Duration::ZERO,
            duration: None,
            volume: Volume::default(),
            events: Vec::new(),
            fail_on_load: false,
            resource_loaded: false,
        }
    }

    fn emit(&mut self, ev: PlayerEvent) {
        self.events.push(ev);
    }

    /// Test-only: inject a playback error event. Never panics.
    pub fn inject_error(&mut self, err: PlayerError) {
        self.status = PlaybackStatus::Error;
        self.emit(PlayerEvent::Error(err));
    }

    /// Test-only: make next `load` fail.
    pub fn set_fail_on_load(&mut self, v: bool) {
        self.fail_on_load = v;
    }

    /// True always in milestone 1; surfaced honestly in UI.
    pub fn is_simulated(&self) -> bool {
        true
    }
}

impl Default for SimulatedPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl Player for SimulatedPlayer {
    fn load(&mut self, resource: &PlaybackResource) -> Result<(), PlayerError> {
        if self.fail_on_load {
            self.fail_on_load = false;
            self.status = PlaybackStatus::Error;
            let err = PlayerError::LoadFailed(resource.target.clone());
            self.emit(PlayerEvent::Error(err.clone()));
            return Err(err);
        }

        self.status = PlaybackStatus::Loading;
        self.position = Duration::ZERO;
        self.duration = resource.duration;
        self.resource_loaded = true;

        if let Some(d) = self.duration {
            self.emit(PlayerEvent::DurationKnown(d));
        }
        self.emit(PlayerEvent::Started);
        self.status = PlaybackStatus::Playing;
        Ok(())
    }

    fn play(&mut self) -> Result<(), PlayerError> {
        if !self.resource_loaded {
            return Err(PlayerError::NotConnected);
        }
        self.status = PlaybackStatus::Playing;
        self.emit(PlayerEvent::Resumed);
        Ok(())
    }

    fn pause(&mut self) -> Result<(), PlayerError> {
        if self.status == PlaybackStatus::Playing {
            self.status = PlaybackStatus::Paused;
            self.emit(PlayerEvent::Paused);
        }
        Ok(())
    }

    fn resume(&mut self) -> Result<(), PlayerError> {
        if self.status == PlaybackStatus::Paused {
            self.status = PlaybackStatus::Playing;
            self.emit(PlayerEvent::Resumed);
        }
        Ok(())
    }

    fn toggle_pause(&mut self) -> Result<(), PlayerError> {
        match self.status {
            PlaybackStatus::Playing => self.pause(),
            PlaybackStatus::Paused => self.resume(),
            _ => Ok(()),
        }
    }

    fn stop(&mut self) -> Result<(), PlayerError> {
        self.status = PlaybackStatus::Stopped;
        self.position = Duration::ZERO;
        self.resource_loaded = false;
        self.emit(PlayerEvent::Stopped);
        Ok(())
    }

    fn seek_to(&mut self, position: Duration) -> Result<(), PlayerError> {
        let max = self.duration.unwrap_or(position);
        self.position = position.min(max);
        self.emit(PlayerEvent::Seeked(self.position));
        Ok(())
    }

    fn seek_by(&mut self, delta_seconds: f64) -> Result<(), PlayerError> {
        let cur = self.position.as_secs_f64();
        let mut next = cur + delta_seconds;
        if next < 0.0 {
            next = 0.0;
        }
        if let Some(d) = self.duration {
            next = next.min(d.as_secs_f64());
        }
        self.position = Duration::from_secs_f64(next);
        self.emit(PlayerEvent::Seeked(self.position));
        Ok(())
    }

    fn next(&mut self) -> Result<(), PlayerError> {
        self.emit(PlayerEvent::NextRequested);
        Ok(())
    }

    fn previous(&mut self) -> Result<(), PlayerError> {
        self.emit(PlayerEvent::PreviousRequested);
        Ok(())
    }

    fn set_volume(&mut self, volume: Volume) -> Result<(), PlayerError> {
        self.volume = volume;
        self.emit(PlayerEvent::VolumeChanged(volume));
        Ok(())
    }

    fn volume(&self) -> Volume {
        self.volume
    }

    fn status(&self) -> PlaybackStatus {
        self.status
    }

    fn position(&self) -> Option<Duration> {
        Some(self.position)
    }

    fn duration(&self) -> Option<Duration> {
        self.duration
    }

    fn tick(&mut self, dt: Duration) {
        if self.status != PlaybackStatus::Playing {
            return;
        }
        self.position += dt;
        if let Some(d) = self.duration
            && self.position >= d
        {
            self.position = d;
            self.status = PlaybackStatus::Ended;
            self.emit(PlayerEvent::PositionChanged(self.position));
            self.emit(PlayerEvent::TrackEnded);
            return;
        }
        self.emit(PlayerEvent::PositionChanged(self.position));
    }

    fn drain_events(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut self.events)
    }

    fn shutdown(&mut self) -> Result<(), PlayerError> {
        self.status = PlaybackStatus::Stopped;
        self.resource_loaded = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::PlaybackResource;

    fn res(d: u64) -> PlaybackResource {
        PlaybackResource::mock("mock://x", Some(Duration::from_secs(d)))
    }

    #[test]
    fn full_simulated_transition_cycle() {
        let mut p = SimulatedPlayer::new();
        assert_eq!(p.status(), PlaybackStatus::Stopped);

        p.load(&res(10)).unwrap();
        assert_eq!(p.status(), PlaybackStatus::Playing);
        assert_eq!(p.duration(), Some(Duration::from_secs(10)));
        let evs = p.drain_events();
        assert!(evs.contains(&PlayerEvent::Started));
        assert!(evs.contains(&PlayerEvent::DurationKnown(Duration::from_secs(10))));

        // progress
        p.tick(Duration::from_secs(3));
        assert_eq!(p.position(), Some(Duration::from_secs(3)));
        let evs = p.drain_events();
        assert!(evs.contains(&PlayerEvent::PositionChanged(Duration::from_secs(3))));

        // pause / resume
        p.pause().unwrap();
        assert_eq!(p.status(), PlaybackStatus::Paused);
        let before = p.position();
        p.tick(Duration::from_secs(2)); // no advance while paused
        assert_eq!(p.position(), before);
        p.resume().unwrap();
        assert_eq!(p.status(), PlaybackStatus::Playing);

        // seek
        p.seek_to(Duration::from_secs(9)).unwrap();
        assert_eq!(p.position(), Some(Duration::from_secs(9)));

        // run to end -> TrackEnded, not a crash
        p.tick(Duration::from_secs(5));
        assert_eq!(p.status(), PlaybackStatus::Ended);
        assert!(p.drain_events().contains(&PlayerEvent::TrackEnded));

        // stop
        p.stop().unwrap();
        assert_eq!(p.status(), PlaybackStatus::Stopped);
    }

    #[test]
    fn volume_clamps() {
        let mut p = SimulatedPlayer::new();
        p.set_volume(Volume::new(255)).unwrap();
        assert_eq!(p.volume(), Volume::new(100));
    }

    #[test]
    fn next_previous_emit_requests() {
        let mut p = SimulatedPlayer::new();
        p.next().unwrap();
        p.previous().unwrap();
        let evs = p.drain_events();
        assert!(evs.contains(&PlayerEvent::NextRequested));
        assert!(evs.contains(&PlayerEvent::PreviousRequested));
    }

    #[test]
    fn error_injection_does_not_panic() {
        let mut p = SimulatedPlayer::new();
        p.inject_error(PlayerError::Unavailable("boom".into()));
        assert_eq!(p.status(), PlaybackStatus::Error);
        assert!(matches!(
            p.drain_events().first(),
            Some(PlayerEvent::Error(_))
        ));
    }

    #[test]
    fn load_failure_is_result_not_panic() {
        let mut p = SimulatedPlayer::new();
        p.set_fail_on_load(true);
        let r = p.load(&res(5));
        assert!(r.is_err());
        assert_eq!(p.status(), PlaybackStatus::Error);
    }

    #[test]
    fn simulated_flag_is_honest() {
        assert!(SimulatedPlayer::new().is_simulated());
    }
}
