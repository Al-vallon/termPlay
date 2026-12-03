//! Real FFT spectrum. Hann window, log-spaced bands, fast attack and slower
//! release so kicks rise immediately and the bars fall with the phrase.
//! Not a BPM detector: it follows loudness and frequency energy.

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

use crate::core::spectrum::SpectrumFrame;

pub struct FftSpectrum {
    bars: usize,
    window: usize,
    pcm: Vec<f32>,
    bands: Vec<f32>,
    fft: std::sync::Arc<dyn Fft<f32>>,
    has_real_data: bool,
}

impl FftSpectrum {
    pub fn new(bars: usize, window: usize) -> Self {
        let bars = bars.clamp(1, 128);
        let window = window.max(64).next_power_of_two();
        let fft = FftPlanner::<f32>::new().plan_fft_forward(window);
        Self {
            bars,
            window,
            pcm: Vec::with_capacity(window),
            bands: vec![0.0; bars],
            fft,
            has_real_data: false,
        }
    }

    /// Feed PCM mono f32 samples. Only the newest window is analyzed, so a
    /// burst of chunks still shows the sound that is playing right now.
    pub fn push_pcm(&mut self, samples: &[f32]) {
        self.pcm.extend_from_slice(samples);
        if self.pcm.len() >= self.window {
            let start = self.pcm.len() - self.window;
            let chunk: Vec<f32> = self.pcm[start..].to_vec();
            self.pcm.clear();
            self.analyze(&chunk);
        }
    }

    /// Drop the bars when a frame arrives with no fresh samples.
    pub fn release(&mut self) {
        if !self.has_real_data {
            return;
        }
        for band in &mut self.bands {
            *band *= 0.86;
            if *band < 0.015 {
                *band = 0.0;
            }
        }
    }

    fn analyze(&mut self, chunk: &[f32]) {
        let n = chunk.len();
        let rms = (chunk.iter().map(|s| s * s).sum::<f32>() / n as f32).sqrt();
        // Loudness of this window. A kick pushes it toward 1; a quiet bar falls.
        let env = (rms * 3.4).clamp(0.0, 1.0);
        let mut buf: Vec<Complex<f32>> = chunk
            .iter()
            .enumerate()
            .map(|(i, &s)| {
                let w = 0.5 * (1.0 - (std::f32::consts::TAU * i as f32 / n as f32).cos());
                Complex::new(s * w, 0.0)
            })
            .collect();
        self.fft.process(&mut buf);

        let half = n / 2;
        for b in 0..self.bars {
            let t0 = (b as f32 / self.bars as f32).powi(2);
            let t1 = ((b + 1) as f32 / self.bars as f32).powi(2);
            let lo = (1.0 + t0 * half as f32) as usize;
            let hi = ((1.0 + t1 * half as f32) as usize).max(lo + 1).min(half);
            let mut mag = 0.0f32;
            for v in buf.iter().take(hi).skip(lo) {
                mag = mag.max(v.norm());
            }
            let power = mag / n as f32;
            let norm = (power * 16.0).tanh();
            let pos = 1.0 - b as f32 / self.bars as f32;
            // Kicks live in the low bands; the rest follows the tone.
            let bass = 1.0 + pos * pos;
            let shaped = (norm * bass).clamp(0.0, 1.0);
            let target = (shaped * (0.4 + 0.6 * env) + env * pos * 0.28).clamp(0.0, 1.0);
            // Rise with the hit, fall more slowly so the phrase stays visible.
            let coeff = if target > self.bands[b] { 0.92 } else { 0.38 };
            self.bands[b] += (target - self.bands[b]) * coeff;
        }
        self.has_real_data = true;
    }

    pub fn frame(&self) -> SpectrumFrame {
        SpectrumFrame {
            bands: self.bands.clone(),
            simulated: !self.has_real_data, // honest until PCM arrives
        }
    }
}

impl super::SpectrumSource for FftSpectrum {
    fn frame(&self) -> SpectrumFrame {
        FftSpectrum::frame(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sine_produces_energy() {
        let mut s = FftSpectrum::new(16, 256);
        let samples: Vec<f32> = (0..256)
            .map(|i| (std::f32::consts::TAU * 40.0 * i as f32 / 44100.0).sin())
            .collect();
        s.push_pcm(&samples);
        let f = s.frame();
        assert!(!f.simulated, "real PCM processed");
        assert!(f.bands.iter().sum::<f32>() > 0.0, "sine produced spectrum");
        assert!(f.bands.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn silence_is_zero_and_honest_before_pcm() {
        let s = FftSpectrum::new(8, 64);
        assert!(s.frame().simulated);
        let mut s = s;
        s.push_pcm(&[0.0; 64]);
        let f = s.frame();
        assert!(!f.simulated);
        assert!(f.bands.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn a_hit_rises_immediately_and_falls_slowly() {
        let mut s = FftSpectrum::new(8, 64);
        let quiet: Vec<f32> = (0..64).map(|i| 0.04 * (i as f32 * 0.5).sin()).collect();
        s.push_pcm(&quiet);
        let low = s.frame().bands[0];
        let kick: Vec<f32> = (0..64).map(|i| 0.95 * (i as f32 * 0.45).sin()).collect();
        s.push_pcm(&kick);
        let hit = s.frame().bands[0];
        assert!(hit > low + 0.15, "kick should jump, low={low} hit={hit}");
        s.push_pcm(&[0.0; 64]);
        let after = s.frame().bands[0];
        assert!(after < hit, "bars fall after the hit");
        assert!(after > hit * 0.4, "fall is slower than the attack");
    }
}
