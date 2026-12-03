# Documentation

This directory contains the design and operational documentation for termPlay. It describes the implementation as it exists today; future work and historical development plans are intentionally kept out of these guides.

## Guides

- [Architecture](architecture.md) — crate boundaries, dependency direction, and design principles.
- [Application flow](application-flow.md) — input, state transitions, playback effects, and rendering.
- [Data model](data-model.md) — tracks, queue entries, playlists, sources, and playback resources.
- [Playback](playback.md) — player abstraction, mpv process lifecycle, and JSON IPC.
- [Sources](sources.md) — local library, YouTube through yt-dlp, and internet radio adapters.
- [Configuration](configuration.md) — configuration file location, supported fields, and defaults.
- [Visualization](visualization.md) — PipeWire capture, FFT processing, and simulated fallback.
- [Development](development.md) — repository layout, quality checks, and integration tests.
- [Security](security.md) — subprocess, IPC, input, and failure-handling practices.

## Architecture decision

[ADR-0001: Modular monolith](adr/0001-modular-monolith.md) records why the project uses a single Cargo crate and keeps the core independent of terminal and playback adapters.
