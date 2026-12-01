//! Sources. Milestone 1 used mock; **M2 adds local files**.
//! No `Source` trait yet (introduced when a 2nd concrete source justifies it;
//! history already has mock + local, trait reserved for M4). No shell.
//! No yt-dlp/YouTube in M2.

pub mod local;

pub use local::LocalSource;
