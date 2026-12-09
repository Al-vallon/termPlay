# Configuration

termPlay reads an optional TOML file from:

- `$XDG_CONFIG_HOME/termplay/config.toml`, when `XDG_CONFIG_HOME` is set and non-empty; or
- `~/.config/termplay/config.toml`, using `HOME` when `XDG_CONFIG_HOME` is not set.

If no configuration file is found, application defaults are used. Configuration is read at startup; the application does not write the file automatically. Unknown fields are rejected. Invalid configuration currently falls back to application defaults in the application startup path.

## Example

```toml
volume = 80

[theme]
name = "adaptive"
no_color = false
unicode = true

[keys]
quit = "q"
search = "/"
help = "?"
next = "n"
previous = "p"
toggle_pause = "space"
volume_up = "+"
volume_down = "-"
theme = "t"
select = "enter"
up = "k"
down = "j"
left = "h"
right = "l"

[audio]
device = "auto"

[visualizer]
enabled = true
bars = 24
fps_cap = 60
```

## Supported fields

| Field | Default | Notes |
| --- | --- | --- |
| `volume` | `80` | Clamped to the range 0–100. |
| `[theme].name` | `"adaptive"` | `dark`, `light`, or `adaptive`; an unrecognized name resolves to the adaptive default. |
| `[theme].no_color` | `false` | Requests color-free rendering; `NO_COLOR` and `TERM=dumb` are also considered. |
| `[theme].unicode` | `true` | Allows Unicode UI characters when the terminal environment supports them. |
| `[keys]` | Vim and arrow-key defaults | Configurable command bindings. See the example for field names. |
| `[audio].device` | `"auto"` | Configuration field currently retained as a scaffold; it does not select an mpv output device. |
| `[visualizer].enabled` | `true` | Controls whether the spectrum widget is shown. It does not enable or disable audio capture. |
| `[visualizer].bars` | `24` | Clamped to the supported range when parsed. |
| `[visualizer].fps_cap` | `60` | Configuration field retained as a scaffold; the application loop currently controls rendering cadence. |
| `[visualizer].simulated` | `true` | Not a backend selector. Loading configuration forces this field to `true`; the UI label follows whether real PCM has arrived. |

Key bindings are mapped to application commands, not to backend-specific actions. Queue and playlist persistence is not part of this configuration system.
