//! Visualization. Independent of playback and rendering. Update rate is
//! decoupled from TUI FPS. Milestone 1 ships concrete `SimulatedSpectrum`
//! (**labelled simulated**; not real audio analysis, not beat detection).
//! Real spectrum source (PipeWire + FFT / CAVA) is a later milestone; **no
//! `SpectrumSource` trait yet** (waits for a 2nd concrete impl; avoids
//! premature abstraction).

pub mod simulated;

pub use simulated::SimulatedSpectrum;

/// Honest label rendered in UI.
pub const SIMULATED_LABEL: &str = "simulated spectrum";
