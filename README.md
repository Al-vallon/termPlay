# termPlay

Modern Rust TUI audio player (**Milestone 1**). **Audio-only**, keyboard-first,
lightweight.

> **Milestone 1 status: SIMULATED.** No real audio, no mpv, no yt-dlp, no
> YouTube, no internet radio, no external sources, no network. Playback and the
> spectrum are **simulated and labelled as such** in the UI. Nothing simulated
> is presented as real. The `Player` trait isolates playback so a real
> `MpvPlayer` (mpv JSON IPC) can replace `SimulatedPlayer` later **without
> rewriting UI or state**.

## Run (Milestone 1)

```sh
cargo run
```

## Keys (Vim-first + arrows)

| Key | Action |
|---|---|
| `j` / `↓` | down |
| `k` / `↑` | up |
| `h` / `←` | left panel |
| `l` / `→` | right panel |
| `Enter` | select queue entry (simulated play) |
| `Space` | pause/resume |
| `n` / `p` | next / previous |
| `+` / `-` | volume up/down |
| `/` | search hook (not implemented in M1) |
| `?` | help |
| `t` | cycle theme (dark/light/adaptive) |
| `q` / `Ctrl-C` | quit (terminal restored) |

## Themes

Centralized; `dark`, `light`, `adaptive` (fallback dark; `COLORFGBG` heuristic).
Capability fallbacks: `NO_COLOR`, `TERM=dumb`, no truecolor, no Unicode,
small terminal. TOML `[theme]` is **future work** (M3).

## Architecture

See [`docs/adr/0001-modular-monolith.md`](docs/adr/0001-modular-monolith.md).

Single crate; **`core` pure** (no `ratatui`/`crossterm`/mpv/I/O/async);
`Player` trait; `update` pure reducer; separated `InputEvent`/`Command`/
`AppEvent`/`PlayerCommand`/`PlayerEvent`; responsive layout; independent
visualization. 

## Develop

```sh
cargo fmt
cargo check
cargo test
```

## System dependencies

**Milestone 1:** Rust toolchain + a UTF-8 terminal. Nothing else.
(Future, **not** required now: `mpv` M2; `yt-dlp` + `ffmpeg` M5; PipeWire M7.
Fedora: `dnf install mpv yt-dlp ffmpeg pipewire`.)

## Platform

Prioritize **Linux** (Fedora). **Core is platform-independent.**

## Security

`#![forbid(unsafe_code)]`, explicit errors, **no shell**, no panic across
adapter boundary, no shared mutable state, no secrets in logs. No network in M1.
