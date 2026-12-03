# termPlay

termPlay is a keyboard-driven terminal audio player written in Rust.

It provides a Ratatui interface for local audio libraries, YouTube search and playlists, internet radio stream resources, mpv playback, and optional audio visualization. Playback uses mpv's JSON IPC interface; YouTube search and media resolution use yt-dlp.

## Features

- Browse and play local audio files
- Search YouTube and resolve playlists with yt-dlp
- Represent internet radio streams through the source adapter
- Control playback, queue, volume, and seeking from the keyboard
- Analyze captured PCM for an optional spectrum display
- Navigate with Vim-style keys or arrow keys
- Load themes, key bindings, volume, and visualizer settings from TOML
- Support Linux, macOS, and Windows

## Requirements

- Rust 1.93 or newer to build from source
- `mpv` for real playback
- `yt-dlp` for YouTube search, playlist resolution, and temporary media URLs
- A UTF-8-compatible terminal

mpv and yt-dlp are optional when building or opening the interface, but their corresponding playback features will be unavailable if the tools cannot be started. Real audio output and audio capture remain dependent on the host system.

## Installation

### Prebuilt release

1. Open the [releases page](https://github.com/Al-vallon/termPlay/releases).
2. Download the archive matching the platform and architecture.
3. Extract the archive and place `termplay` on `PATH`.

On Windows, add the directory containing `termplay.exe` to `PATH`, or run the executable directly.

### Build from source

```sh
git clone https://github.com/Al-vallon/termPlay.git
cd termPlay
cargo build --release
```

The executable is written to `target/release/termplay`, or `target/release/termplay.exe` on Windows.

### System-local installation

If mpv and yt-dlp are available on `PATH`, install termPlay under `~/.local`:

```sh
termplay install --prefix ~/.local
```

Set `TERMPLAY_INSTALL_PREFIX` to change the default prefix. The installer creates a launcher that provides the installed tool locations to termPlay.

Use `--vendor` to include discovered mpv libraries and the yt-dlp Python package when the host environment permits it. Host-specific loader, kernel, and Python dependencies may still be required.

## Usage

Start the application:

```sh
termplay
```

Set a local music directory before startup:

```sh
TERMPLAY_MUSIC_DIR="$HOME/Music" termplay
```

Set `MPV_PATH` or `YT_DLP_PATH` when an executable is installed outside `PATH`.

If mpv or yt-dlp cannot be started, termPlay reports the missing integration and keeps the interface usable. Playback without mpv is simulated and does not produce real audio.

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
| `+` / `-` | Increase or decrease volume |
| `/` | Open search |
| `?` | Open help |
| `t` | Cycle theme |
| `v` | Toggle video display |
| `q` / `Ctrl+C` | Quit |

In search mode:

- Enter submits the search.
- Escape cancels the search.
- `/help` opens command help.
- Text searches use yt-dlp when YouTube is available.
- Local files can be filtered when yt-dlp is unavailable.
- YouTube watch URLs and playlist URLs can be resolved into playback resources.

## Configuration

The optional TOML file is read from:

- `$XDG_CONFIG_HOME/termplay/config.toml`, or
- `~/.config/termplay/config.toml` when `XDG_CONFIG_HOME` is unset.

Supported settings cover themes, key bindings, volume, audio scaffolding, and the visualizer. Unknown fields are rejected. Configuration is read at startup and is not written automatically.

See the [configuration guide](docs/configuration.md) for the full schema and defaults.

## Development

```sh
cargo fmt --all -- --check
cargo check --all-targets
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
```

The project uses a single-crate modular monolith. The core is independent of terminal and playback APIs. See the [documentation index](docs/README.md) for architecture and implementation details. The architectural decision is recorded in [ADR-0001](docs/adr/0001-modular-monolith.md).

## Security

- Unsafe Rust is forbidden.
- External programs are launched with direct argument lists rather than through a shell.
- mpv IPC uses private platform-specific endpoints where supported.
- Subprocess, IPC, source, and capture failures are represented as application events or status.
- The application does not store credentials or print secrets.

See the [security guide](docs/security.md) for details and limitations.

## License

termPlay is distributed under the Apache License 2.0 or the MIT License. Package metadata and license files are included in the repository.
