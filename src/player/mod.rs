//! Player backends. Isolated adapter; core has no mpv. Milestone 1 ships only
//! `SimulatedPlayer`. `MpvPlayer` later implements the same `Player` trait.

pub mod simulated;

pub use simulated::SimulatedPlayer;
