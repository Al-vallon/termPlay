//! Player backends. Isolated adapter; core has no mpv.
//! M1: `SimulatedPlayer`. M2: `MpvPlayer` (mpv JSON IPC). Same `Player` trait.

pub mod ipc;
pub mod mpv;
pub mod simulated;

pub use mpv::MpvPlayer;
pub use simulated::SimulatedPlayer;
