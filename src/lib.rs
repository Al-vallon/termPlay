//! termPlay library. Single-crate modular monolith.
//! `core` is pure; adapters (`ui`, `input`, `player`, `visualization`) sit at
//! the edges; `app` wires the event loop. No unsafe.

#![forbid(unsafe_code)]

pub mod app;
pub mod config;
pub mod core;
pub mod input;
pub mod install;
pub mod player;
pub mod sources;
pub mod ui;
pub mod vendor;
pub mod visualization;
