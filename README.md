# termPlay

termPlay is a keyboard-driven terminal audio player written in Rust.

It provides a Ratatui-based interface for local audio libraries, YouTube search and playlists, internet radio, mpv playback, and optional audio visualization. Playback is handled through mpv JSON IPC, without shell invocation.

## Features

- Terminal interface with Vim-style and arrow-key navigation
- Local audio library discovery
- YouTube search and playlist support through yt-dlp
- mpv JSON IPC playback
- Queue and playback controls
- Volume and seek controls
- Desktop audio visualization through PipeWire PCM capture when available
- Responsive layouts and adaptive terminal themes
- TOML configuration
- Linux, macOS, and Windows builds
- Automated GitHub releases for x86-64 and ARM64 targets

## Requirements

For the best experience, install:

- Rust 1.93 or newer
- `mpv`
- `yt-dlp`
- A UTF-8 terminal

These tools are optional for building and running the interface, but required for real local or remote playback:

- `mpv` provides playback and JSON IPC control.
- `yt-dlp` provides YouTube metadata and media resolution.

A real audio device is not required for the interface or visualizer fallback, but playback and capture may vary by system and driver.

## Installation

### Download a release

Prebuilt archives are published by the GitHub Actions release workflow for Linux, macOS, and Windows.

1. Open the [releases page](https://github.com/Al-vallon/termPlay/releases).
2. Download the archive matching your platform and architecture.
3. Extract the archive and place `termplay` on your `PATH`.

On Windows, add the extracted directory containing `termplay.exe` to `PATH`, or run the executable directly.

### Build from source

```sh
git clone https://github.com/Al-vallon/termPlay.git
cd termPlay
cargo build --release
```

The release binary is written to:

```text
target/release/termplay
```

On Windows, the binary is named `termplay.exe`.

### System-local installation

With `mpv` and `yt-dlp` available on `PATH`, run:

```sh
termplay install --prefix ~/.local
```

Set `TERMPLAY_INSTALL_PREFIX` to change the default prefix, or use `--prefix` as shown above. The installer copies termPlay, mpv, and yt-dlp, and creates a launcher that sets `MPV_PATH` and `YT_DLP_PATH`.

The `--vendor` option additionally attempts to copy discovered mpv shared libraries and the yt-dlp Python package. Host kernel, loader, and Python runtime requirements may still apply.

## Usage

Start termPlay:

```sh
termplay
```

To use a local music directory, set `TERMPLAY_MUSIC_DIR` before starting:

```sh
TERMPLAY_MUSIC_DIR="$HOME/Music" termplay
```

When mpv or yt-dlp is unavailable, termPlay reports the missing integration and retains a safe interface fallback.

## Controls

| Key | Action |
| --- | --- |
| `j` / `↓` | Move down |
| `k` / `↑` | Move up |
| `h` / `←` | Move focus left |
| `l` / `→` | Move focus right |
| `Enter` | Select and play the current queue entry |
| `Space` | Pause or resume |
| `n` | Next track |
| `p` | Previous track |
| `+` | Increase volume |
| `-` | Decrease volume |
| `/` | Open search |
| `?` | Open help |
| `t` | Cycle theme |
| `v` | Toggle video display |
| `q` / `Ctrl+C` | Quit |

In search mode:

- Enter submits the search.
- Escape cancels the search.
- `/help` opens the command help view.
- Text searches use yt-dlp when YouTube is available; otherwise, the local library is filtered.
- Paste a YouTube watch or playlist URL to resolve that source.

## Configuration

termPlay reads an optional TOML configuration file from:

- `$XDG_CONFIG_HOME/termplay/config.toml`, or
- `~/.config/termplay/config.toml`

Configuration currently covers theme, key bindings, volume, and visualizer settings.

Example:

```toml
volume = 80

[theme]
name = "adaptive"
no_color = false
unicode = true

[visualizer]
enabled = true
bars = 48
```

Unknown fields are rejected. Configuration values that are not present use the application defaults.

## Development

```sh
cargo fmt --all -- --check
cargo check --all-targets
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
```

The project is organized as a single Cargo crate with a modular monolith architecture:

- `core` contains pure application state and transitions.
- `app` owns the event loop and coordinates adapters.
- `input` maps terminal events to commands.
- `player` implements playback adapters.
- `sources` provides local, YouTube, and radio sources.
- `ui` owns rendering and terminal themes.
- `visualization` provides spectrum capture and rendering support.

See [`docs/adr/0001-modular-monolith.md`](docs/adr/0001-modular-monolith.md) for the architectural decision and [`docs/PLAN.md`](docs/PLAN.md) for the implementation roadmap.

## Security and safety

- Unsafe Rust is forbidden.
- Playback subprocesses use direct argument lists, not a shell.
- mpv IPC sockets use private platform-specific endpoints where supported.
- IPC, subprocess, and source failures are represented as application events rather than process panics.
- The terminal is restored when the application exits or panics.
- The project does not store credentials or print secrets.

## License

termPlay is distributed under either of:

- Apache License 2.0
- MIT License

See `Cargo.toml` for package metadata.
