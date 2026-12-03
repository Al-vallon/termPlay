# termPlay

termPlay is a keyboard-driven terminal audio player written in Rust.

It provides a Ratatui interface for local audio libraries, YouTube search and playlists, internet radio adapters, mpv playback, and optional audio visualization. Playback uses mpv's JSON IPC interface; YouTube search and media resolution use yt-dlp.

## Features

- Browse and play local audio files
- Search YouTube and resolve playlists with yt-dlp
- Represent internet radio streams through a dedicated source adapter
- Control playback, queue, volume, and seeking from the keyboard
- Optional audio visualization using PipeWire PCM capture when available
- Vim-style and arrow-key navigation
- TOML configuration for themes, key bindings, volume, and visualization
- Linux, macOS, and Windows support

## Requirements

For real playback, install [mpv](https://mpv.io/). Install [yt-dlp](https://github.com/yt-dlp/yt-dlp) for YouTube search, playlists, and media resolution. A UTF-8-compatible terminal is recommended.

Rust 1.93 or newer is required to build from source. mpv and yt-dlp are not required to compile the project or start the interface, but playback integrations that depend on a missing tool will be unavailable. Real audio output and capture depend on the host system and its audio stack.

## Installation

### Download a release

Prebuilt archives for Linux, macOS, and Windows are published on the [releases page](https://github.com/Al-vallon/termPlay/releases). Download the archive for your platform and architecture, extract it, and place the `termplay` executable on your `PATH`.

On Windows, add the directory containing `termplay.exe` to `PATH`, or run the executable directly.

### Build from source

```sh
git clone https://github.com/Al-vallon/termPlay.git
cd termPlay
cargo build --release
```

The executable is created at `target/release/termplay` (or `target/release/termplay.exe` on Windows).

### System-local installation

With mpv and yt-dlp available on `PATH`, run:

```sh
termplay install --prefix ~/.local
```

Set `TERMPLAY_INSTALL_PREFIX` to change the default prefix, or pass `--prefix` explicitly. The installer copies termPlay, mpv, and yt-dlp and creates a launcher configured to use those copies.

The optional `--vendor` flag also attempts to copy discovered mpv shared libraries and the yt-dlp Python package. System loader, kernel, and Python runtime requirements may still apply.

## Usage

Start the application:

```sh
termplay
```

To use a specific local music directory, set `TERMPLAY_MUSIC_DIR`:

```sh
TERMPLAY_MUSIC_DIR="$HOME/Music" termplay
```

Use `MPV_PATH` or `YT_DLP_PATH` to point to a specific executable when it is not available under its default name on `PATH`.

When mpv or yt-dlp is unavailable, termPlay reports the missing integration and retains an interface fallback. Simulated playback is not real audio output.

## Controls

| Key | Action |
| --- | --- |
| `j` / `↓` | Move down |
| `k` / `↑` | Move up |
| `h` / `←` | Move focus left |
| `l` / `→` | Move focus right |
| `Enter` | Select and play the current queue entry |
| `Space` | Pause or resume playback |
| `n` | Next track |
| `p` | Previous track |
| `+` / `-` | Increase / decrease volume |
| `/` | Open search |
| `?` | Open help |
| `t` | Cycle theme |
| `v` | Toggle video display |
| `q` / `Ctrl+C` | Quit |

In search mode, press Enter to submit or Escape to cancel. Enter `/help` to open command help. Text searches use yt-dlp when YouTube is available; local results are filtered when YouTube search is unavailable or returns no matches. You can paste a YouTube watch or playlist URL to resolve it as a source.

## Configuration

termPlay reads an optional TOML configuration file from `$XDG_CONFIG_HOME/termplay/config.toml`, or `~/.config/termplay/config.toml` when `XDG_CONFIG_HOME` is not set. See the [configuration guide](docs/configuration.md) for supported fields and defaults.

## Development

```sh
cargo fmt --all -- --check
cargo check --all-targets
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
```

The project is a single Cargo crate with a modular monolith architecture. Read the [documentation index](docs/README.md) for the architecture, application flow, data model, adapters, configuration, and development guides. The architectural decision is recorded in [ADR-0001](docs/adr/0001-modular-monolith.md).

## Security

- Unsafe Rust is forbidden.
- External programs are launched with direct argument lists rather than through a shell.
- mpv IPC uses private, platform-specific endpoints where supported.
- IPC, subprocess, source, and capture failures are surfaced rather than treated as successful playback.
- The application does not implement credential storage for YouTube.

See the [security guide](docs/security.md) for implementation details and limitations.

## License

termPlay is available under either the [Apache License 2.0](LICENSE-APACHE) or the [MIT License](LICENSE-MIT). See `Cargo.toml` for package metadata.
