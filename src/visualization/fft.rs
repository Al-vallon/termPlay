//! Real FFT spectrum (M7 step 1). Consumes PCM samples; **no** audio capture
//! yet. Independent of playback + rendering; own update cadence via `push_pcm`.
//! Not beat detection. Band mapping: Hann window -> FFT -> log-spaced bands,
//! dBFS-ish normalization + EMA smoothing + bass emphasis.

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

    /// Feed PCM mono f32 samples. Analysis happens in fixed `window` chunks.
    pub fn push_pcm(&mut self, samples: &[f32]) {
        self.pcm.extend_from_slice(samples);
        while self.pcm.len() >= self.window {
            let chunk: Vec<f32> = self.pcm.drain(..self.window).collect();
            self.analyze(&chunk);
        }
    }

    fn analyze(&mut self, chunk: &[f32]) {
        let n = chunk.len();
        let mut buf: Vec<Complex<f32>> = chunk
            .iter()
            .enumerate()
            .map(|(i, &s)| {
                // Hann window
                let w = 0.5 * (1.0 - (std::f32::consts::TAU * i as f32 / n as f32).cos());
                Complex::new(s * w, 0.0)
            })
            .collect();
        self.fft.process(&mut buf);

        let half = n / 2;
        // log-spaced band edges, at least one bin per bar
        for b in 0..self.bars {
            let t0 = (b as f32 / self.bars as f32).powi(2);
            let t1 = ((b + 1) as f32 / self.bars as f32).powi(2);
            let lo = (1.0 + t0 * half as f32) as usize;
            let hi = ((1.0 + t1 * half as f32) as usize).max(lo + 1).min(half);
            let mut mag = 0.0f32;
            for v in buf.iter().take(hi).skip(lo) {
                mag = mag.max(v.norm());
            }
            // normalize + bass emphasis + smooth EMA
            let norm = (mag / (n as f32) * 4.0).tanh().clamp(0.0, 1.0);
            let bass = 1.0 + 0.35 * (1.0 - b as f32 / self.bars as f32);
            let target = (norm * bass).clamp(0.0, 1.0);
            self.bands[b] += (target - self.bands[b]) * 0.4;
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
}
