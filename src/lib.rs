//! termPlay library. Single-crate modular monolith.
//! `core` is pure; adapters (`ui`, `input`, `player`, `visualization`) sit at
//! the edges; `app` wires the event loop. No unsafe.

#![forbid(unsafe_code)]

pub mod app;
pub mod core;
pub mod input;
pub mod player;
pub mod ui;
pub mod visualization;
