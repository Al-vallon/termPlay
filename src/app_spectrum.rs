//! Spectrum shown in the UI: simulated bars, replaced by a PipeWire FFT
//! while mpv's playback node is actually producing PCM.

use std::time::Duration;

use crate::core::player::PlaybackStatus;
use crate::core::spectrum::SpectrumFrame;
use crate::visualization::capture::{CaptureStatus, PcmCapture};
use crate::visualization::{FftSpectrum, SimulatedSpectrum};

const FFT_WINDOW: usize = 512;
const QUIET_FRAMES_BEFORE_RELEASE: u8 = 4;

pub struct SpectrumSession {
    simulated: SimulatedSpectrum,
    fft: FftSpectrum,
    capture: Option<PcmCapture>,
    capture_pid: Option<u32>,
    has_real_pcm: bool,
    quiet_frames: u8,
}

impl SpectrumSession {
    pub fn new(bars: usize, mpv_pid: Option<u32>) -> Self {
        Self {
            simulated: SimulatedSpectrum::new(bars),
            fft: FftSpectrum::new(bars, FFT_WINDOW),
            capture: mpv_pid.map(PcmCapture::start),
            capture_pid: mpv_pid,
            has_real_pcm: false,
            quiet_frames: 0,
        }
    }

    pub fn advance(&mut self, dt: Duration, playing: bool) {
        self.simulated.update(dt, playing);
    }

    pub fn on_process_exit(&mut self, note: &mut String) {
        self.capture = None;
        self.has_real_pcm = false;
        *note = "PCM capture stopped (mpv exited)".into();
    }

    /// Restart capture when mpv is respawned under a new pid.
    pub fn follow_pid(&mut self, pid: Option<u32>, note: &mut String) {
        let Some(pid) = pid else {
            return;
        };
        if Some(pid) == self.capture_pid {
            return;
        }
        self.capture = Some(PcmCapture::start(pid));
        self.capture_pid = Some(pid);
        self.has_real_pcm = false;
        if note == "waiting for PipeWire node…" {
            note.clear();
        }
    }

    pub fn poll(&mut self, status: PlaybackStatus, note: &mut String) {
        let step = match self.capture.as_mut() {
            Some(capture) => match capture.poll_status() {
                CaptureStatus::Failed(message) => CaptureStep::Failed(message),
                CaptureStatus::Live(_) => {
                    if note == "waiting for PipeWire node…"
                        || note == "PCM capture stopped (mpv exited)"
                    {
                        note.clear();
                    }
                    let mut batch = Vec::new();
                    while let Some(pcm) = capture.try_recv() {
                        batch.extend(pcm);
                    }
                    CaptureStep::Live(batch)
                }
                CaptureStatus::Starting => CaptureStep::Starting,
            },
            None => CaptureStep::Idle,
        };
        match step {
            CaptureStep::Failed(message) => {
                self.has_real_pcm = false;
                *note = message;
                self.capture = None;
            }
            CaptureStep::Live(batch) => self.absorb_pcm(&batch, note),
            CaptureStep::Starting => note_while_starting(status, note),
            CaptureStep::Idle => {}
        }
    }

    pub fn frame(&self) -> SpectrumFrame {
        if self.has_real_pcm {
            let mut real = self.fft.frame();
            real.simulated = false;
            real
        } else {
            self.simulated.frame()
        }
    }

    fn absorb_pcm(&mut self, batch: &[f32], note: &mut String) {
        if batch.is_empty() {
            self.quiet_frames = self.quiet_frames.saturating_add(1);
            if self.quiet_frames > QUIET_FRAMES_BEFORE_RELEASE {
                self.fft.release();
            }
        } else {
            self.quiet_frames = 0;
            self.fft.push_pcm(batch);
            self.has_real_pcm = true;
            note.clear();
        }
    }
}

enum CaptureStep {
    Idle,
    Starting,
    Live(Vec<f32>),
    Failed(String),
}

fn note_while_starting(status: PlaybackStatus, note: &mut String) {
    let active = matches!(
        status,
        PlaybackStatus::Loading | PlaybackStatus::Playing | PlaybackStatus::Buffering
    );
    if active && note.is_empty() {
        *note = "waiting for PipeWire node…".into();
    } else if !active && note == "waiting for PipeWire node…" {
        note.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_mpv_the_frame_stays_simulated() {
        let session = SpectrumSession::new(8, None);
        let frame = session.frame();
        assert!(frame.simulated);
        assert_eq!(frame.bands.len(), 8);
    }

    #[test]
    fn process_exit_records_why_capture_stopped() {
        let mut session = SpectrumSession::new(8, None);
        let mut note = String::new();
        session.on_process_exit(&mut note);
        assert_eq!(note, "PCM capture stopped (mpv exited)");
        assert!(session.frame().simulated);
    }

    #[test]
    fn missing_pid_leaves_the_waiting_note() {
        let mut session = SpectrumSession::new(8, None);
        let mut note = "waiting for PipeWire node…".into();
        session.follow_pid(None, &mut note);
        assert_eq!(note, "waiting for PipeWire node…");
    }
}
