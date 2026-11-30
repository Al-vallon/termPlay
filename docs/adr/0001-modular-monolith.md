# ADR-0001: Modular monolith (single Cargo crate) over Cargo workspace

- Status: Accepted
- Date: 2026-11-30
- Deciders: architect + user

## Context

Greenfield Rust TUI audio player. Need clear separation of application state,
UI, input/events, queue/playlists, playback, configuration, sources and
visualization; **core must not depend on mpv or the terminal**; testability;
Linux/Fedora first; **Core platform-independent**. Milestone 1 is simulated
(no mpv/yt-dlp/YouTube/external); mpv + yt-dlp + visualizer come later.
No external consumers yet.

## Decision

Single crate, modular monolith.

- `src/core` is **pure**: no `ratatui`, no `crossterm`, no mpv, no I/O, no async.
- `Player` trait isolates playback; `SimulatedPlayer` now, `MpvPlayer` later
  behind the **same** trait; core never names mpv.
- Event-driven **single-owner** `AppState`; `update` is a pure reducer returning
  effects; `std::thread` + `std::sync::mpsc` when needed; **no shared mutable
  state**.
- **No async runtime in milestone 1.** `std::thread` + `crossterm::event::poll`.
  Tokio reconsidered only if justified.
- **No plugin framework.** **No premature abstractions**: `Source` and
  `SpectrumSource` traits only when a 2nd concrete impl exists. **No workspace.**
- `#![forbid(unsafe_code)]`. Explicit errors. No shell. `Cargo.lock` committed.

## Considered options

- **A) Single crate (CHOSEN).**
- **B) Cargo workspace** (`core`, `tui`, `player-mpv`, `sources`, `visualizer`, …).
- **C) Hybrid; extract `core` later.**

## Consequences

**Positive:** simplest; fastest builds; one lockfile; easy testing; cheap
refactors; minimal dependencies; clear inward-only boundaries.

**Negative / mitigations:** boundary discipline not hard-enforced → strict module
tree + review + `clippy`/`cargo-deny` later. No formal package separation →
mechanical extraction later.

## Migration path (documented, not executed)

If a second binary (headless CLI/test harness) or external reuse of `core`
appears, convert to a workspace and extract `crates/core`, `crates/...`.
Boundaries are explicit from day one, so extraction is mechanical. **Not before.**
