# Architecture

termPlay is a single-crate Rust application organized as a modular monolith. The crate boundary keeps development and testing straightforward; module boundaries separate application rules from terminal, playback, source, and audio-capture integrations.

## Design principles

- Keep application state and transition rules independent of terminal and provider APIs.
- Give the event loop sole ownership of `AppState`.
- Have the core express playback work as commands and consume playback results as events; it does not call mpv directly.
- Keep provider-specific metadata separate from common track metadata.
- Use explicit errors and events for integration failures rather than allowing expected failures to terminate the interface.
- Avoid introducing a workspace, plugin system, or asynchronous runtime without a concrete need.
- Forbid unsafe Rust in the crate with `#![forbid(unsafe_code)]`.

The decision to use this structure is recorded in [ADR-0001](adr/0001-modular-monolith.md).

## Module responsibilities

| Module | Responsibility |
| --- | --- |
| `core` | Application state, domain types, queue behavior, events, and deterministic state transitions. |
| `app` | Event loop and orchestration between core, terminal input, player, sources, and visualization. |
| `input` | Translate Crossterm events into terminal-independent input events and application commands. |
| `ui` | Render a read-only view of application state with Ratatui; resolve themes and responsive layouts. |
| `player` | Simulated playback and the mpv adapter, including IPC and process lifecycle. |
| `sources` | Track discovery and resolution for local files, YouTube, and radio streams. |
| `config` | Parse TOML configuration and provide application defaults. |
| `visualization` | Capture PCM when supported, calculate spectrum frames, and provide simulated frames. |
| `install` and `vendor` | OS-specific installation and uninstall, plus optional dependency vendoring. |

## Dependency direction

The core owns domain concepts and does not import Ratatui, Crossterm, mpv, or provider-specific types. The application layer connects the core to edge adapters. Rendering reads state but does not perform transitions.

```mermaid
graph TD
    APP[app: event loop and orchestration]
    CORE[core: state, model, events, update]
    INPUT[input: Crossterm mapping]
    UI[ui: Ratatui rendering]
    PLAYER[player: simulated and mpv]
    SOURCES[sources: local, YouTube, radio]
    CONFIG[config: TOML]
    VIZ[visualization: capture and spectrum]

    APP --> CORE
    APP --> INPUT
    APP --> UI
    APP --> PLAYER
    APP --> SOURCES
    APP --> CONFIG
    APP --> VIZ
    INPUT --> CORE
    UI --> CORE
    PLAYER --> CORE
    SOURCES --> CORE
    VIZ --> CORE
```

This diagram describes module dependencies at a high level. It does not imply that every source adapter is exposed through a dedicated screen or enabled in every runtime environment.

## Concurrency and ownership

The event loop owns and updates `AppState`. The mpv adapter owns its child process and IPC connection on a dedicated thread; application commands and player events cross that boundary through standard-library channels. Search and media resolution run on worker threads so external processes do not hold up terminal input and rendering. Request generations prevent stale search or resolution results from replacing newer state.

There is no async runtime. This keeps the core synchronous and makes ownership and cancellation explicit at the adapter boundaries.
