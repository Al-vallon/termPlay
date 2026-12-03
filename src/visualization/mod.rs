//! Visualization. Independent of playback and rendering. Update rate is
//! decoupled from TUI FPS. Milestone 1 ships concrete `SimulatedSpectrum`
//! (**labelled simulated**; not real audio analysis, not beat detection).
//! Real spectrum source (PipeWire + FFT / CAVA) is a later milestone; **no
//! `SpectrumSource` trait yet** (waits for a 2nd concrete impl; avoids
//! premature abstraction).

pub mod capture;
pub mod fft;
pub mod simulated;

pub use fft::FftSpectrum;
pub use simulated::SimulatedSpectrum;

/// Spectrum source abstraction (introduced now: simulated + FFT).
pub trait SpectrumSource {
    fn frame(&self) -> crate::core::spectrum::SpectrumFrame;
}
impl SpectrumSource for SimulatedSpectrum {
    fn frame(&self) -> crate::core::spectrum::SpectrumFrame {
        SimulatedSpectrum::frame(self)
    }
}

/// Honest label rendered in UI.
pub const SIMULATED_LABEL: &str = "simulated spectrum";
