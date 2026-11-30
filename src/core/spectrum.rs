//! Spectrum frame type. Visualization is independent of playback + rendering.

/// One spectrum frame: normalized bar heights `0.0..=1.0`.
/// `simulated` is honestly surfaced in the UI in milestone 1.
#[derive(Debug, Clone, PartialEq)]
pub struct SpectrumFrame {
    pub bands: Vec<f32>,
    pub simulated: bool,
}

impl SpectrumFrame {
    pub fn silent(bars: usize, simulated: bool) -> Self {
        Self {
            bands: vec![0.0; bars],
            simulated,
        }
    }
}

impl Default for SpectrumFrame {
    fn default() -> Self {
        Self::silent(24, true)
    }
}
