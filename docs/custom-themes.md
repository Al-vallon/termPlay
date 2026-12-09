# Custom themes

Choose `name = "custom"` in the `[theme]` section of your termPlay configuration file, then override any semantic color roles in `[theme.colors]`. Colors use six-digit RGB hex strings (`#RRGGBB`). Any role not specified inherits the built-in dark palette.

```toml
[theme]
name = "custom"
no_color = false
unicode = true

[theme.colors]
background = "#101820"
foreground = "#F2F2F2"
accent = "#F2AA4C"
border_focus = "#2D9CDB"
selected_bg = "#263746"
selected_fg = "#FFFFFF"
cyan = "#56B4E9"
ok = "#62C370"
warn = "#E5C07B"
error = "#E06C75"
```

Supported roles are `background`, `foreground`, `accent`, `dim`, `border`, `border_focus`, `selected_bg`, `selected_fg`, `bar`, `bar_simulated`, `violet`, `cyan`, `ok`, `warn`, and `error`. Invalid color values or unknown fields are rejected by the normal strict configuration parser. `NO_COLOR`, `TERM=dumb`, and terminal color-depth fallbacks continue to apply. Press `t` to cycle through dark, light, adaptive, and custom during the session; the configured theme is loaded again on the next launch.
