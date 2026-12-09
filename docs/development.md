# Development

termPlay is a Rust 2024 Cargo package. The package's declared minimum Rust version is 1.93. The project is organized as one crate; see [Architecture](architecture.md) for module responsibilities.

## Repository layout

```text
src/
  app.rs                 Event loop and adapter orchestration
  core/                  Domain model, state, events, queue, transitions
  input/                 Terminal event and keymap translation
  ui/                    Ratatui rendering, layout, themes, widgets
  player/                Simulated player, mpv adapter, JSON IPC
  sources/               Local, YouTube/yt-dlp, and radio adapters
  config/                TOML configuration
  visualization/         Simulated spectrum, PipeWire capture, FFT
  install/               Local installation support
docs/
  adr/                   Architecture decision records
```

## Local checks

Run the standard checks from the repository root:

```sh
cargo fmt --all -- --check
cargo check --all-targets
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
```

## Integration tests

Some integration tests require external programs and are ignored during the ordinary test run. Run them only when their dependencies are installed and you intend to exercise those integrations:

```sh
cargo test --test mpv_real -- --ignored
cargo test --test ytdlp_real -- --ignored
```

These tests exercise local tool availability and integration behavior; a passing test does not guarantee audible output, availability of a particular online item, or identical behavior on every host.

## Change guidance

- Keep state transitions in `core::update`; keep I/O in application or adapter modules.
- Add a provider's metadata to `ProviderData` rather than expanding common metadata with provider-specific fields.
- Keep player failures explicit and non-fatal to the terminal interface where recovery is possible.
- Launch external programs with direct argument lists, not shell command strings.
- Add unit tests for parsing and state transitions; use opt-in integration tests for external tools.
- Update the relevant guide when behavior or configuration changes. Record significant architectural choices as ADRs.
