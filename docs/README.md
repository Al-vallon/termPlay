# Documentation

This section describes the current behavior and structure of termPlay. It is maintained as reference documentation for users and contributors.

## Guides

- [Architecture](architecture.md) — single-crate modular monolith, module boundaries, and dependency direction.
- [Application flow](application-flow.md) — input processing, state transitions, playback effects, and rendering.
- [Data model](data-model.md) — tracks, queue entries, playlists, sources, and playback resources.
- [Playback](playback.md) — player interface, mpv JSON IPC, process lifecycle, and fallback behavior.
- [Sources](sources.md) — local files, YouTube through yt-dlp, and internet radio adapters.
- [Configuration](configuration.md) — configuration path, supported sections, defaults, and constraints.
- [Custom themes](custom-themes.md) — define a custom semantic color palette in TOML.
- [Visualization](visualization.md) — PipeWire capture, FFT processing, and simulated fallback.
- [Development](development.md) — repository layout, build checks, tests, and contribution practices.
- [Security](security.md) — subprocess execution, IPC endpoints, credential handling, and failure management.

## Architectural decision

[ADR-0001: Modular monolith](adr/0001-modular-monolith.md) documents the choice of a single Cargo crate over a workspace.

## Documentation conventions

- Documentation describes implemented behavior and known limitations, not planned work.
- Provider availability and external-tool behavior may vary by platform and installation.
- Simulated playback and simulated visualization are explicitly identified as fallbacks.
- Architecture decisions are recorded separately from operational guides.
