//! `SimulatedSpectrum`: synthetic vertical-bar spectrum. **Not** real audio
//! analysis; **not** beat detection. Always `simulated = true`.
//! Smooth animation; own cadence; independent of playback + rendering.

use std::time::Duration;

use crate::core::spectrum::SpectrumFrame;

pub struct SimulatedSpectrum {
    pub bars: usize,
    phase: f32,
    bands: Vec<f32>,
    /// smoothing factor 0..1 (higher = snappier)
    smoothing: f32,
    /// own update accumulator to decouple from TUI FPS
    accum: Duration,
    /// target update period (~30 Hz)
    period: Duration,
    playing: bool,
}

impl SimulatedSpectrum {
    pub fn new(bars: usize) -> Self {
        Self {
            bars,
            phase: 0.0,
            bands: vec![0.0; bars],
            smoothing: 0.35,
            accum: Duration::ZERO,
            period: Duration::from_millis(33),
            playing: false,
        }
    }

    fn targets(&self) -> Vec<f32> {
        // synthetic spectrum with bass emphasis + smooth motion; NOT real FFT.
        (0..self.bars)
            .map(|i| {
                let x = i as f32 / self.bars.max(1) as f32;
                // lower bands (bass) get more energy
                let bass = (1.0 - x).powi(2);
                let wave = (self.phase * 1.3 + x * 6.0).sin() * 0.5 + 0.5;
                let ripple = (self.phase * 0.7 + x * 12.0).cos() * 0.25 + 0.75;
                let amp = if self.playing { 0.85 } else { 0.12 };
                ((bass * 0.55 + wave * 0.45) * ripple * amp).clamp(0.0, 1.0)
            })
            .collect()
    }
}

impl Default for SimulatedSpectrum {
    fn default() -> Self {
        Self::new(24)
    }
}

impl SimulatedSpectrum {
    pub fn update(&mut self, dt: Duration, playing: bool) {
        self.playing = playing;
        self.accum += dt;
        // advance in fixed steps; independent of TUI render FPS
        while self.accum >= self.period {
            self.accum -= self.period;
            self.phase += 0.18;
            let targets = self.targets();
            for (b, t) in self.bands.iter_mut().zip(targets) {
                *b += (t - *b) * self.smoothing; // smooth attack/decay (EMA)
            }
        }
    }

    pub fn frame(&self) -> SpectrumFrame {
        SpectrumFrame {
            bands: self.bands.clone(),
            simulated: true, // honest
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn produces_correct_bar_count_and_range() {
        let mut s = SimulatedSpectrum::new(16);
        for _ in 0..10 {
            s.update(Duration::from_millis(33), true);
        }
        let f = s.frame();
        assert_eq!(f.bands.len(), 16);
        assert!(f.bands.iter().all(|b| (0.0..=1.0).contains(b)));
        assert!(f.simulated);
    }

    #[test]
    fn animates_over_time() {
        let mut s = SimulatedSpectrum::new(8);
        s.update(Duration::from_millis(100), true);
        let a = s.frame().bands;
        for _ in 0..5 {
            s.update(Duration::from_millis(33), true);
        }
        let b = s.frame().bands;
        assert_ne!(a, b, "spectrum should animate");
    }

    #[test]
    fn bass_response_emphasizes_low_bands() {
        let mut s = SimulatedSpectrum::new(16);
        for _ in 0..30 {
            s.update(Duration::from_millis(33), true);
        }
        let f = s.frame();
        let low: f32 = f.bands[..4].iter().sum();
        let high: f32 = f.bands[12..].iter().sum();
        assert!(low >= high, "bass bands should carry energy");
    }

    #[test]
    fn decoupled_from_render_fps() {
        // tiny dts accumulate; big dt advances multiple fixed steps; stable.
        let mut a = SimulatedSpectrum::new(8);
        let mut b = SimulatedSpectrum::new(8);
        // same total time, different chunking
        for _ in 0..4 {
            a.update(Duration::from_millis(25), true);
        }
        b.update(Duration::from_millis(100), true);
        assert_eq!(a.frame(), b.frame());
    }
}
