//! Centralized semantic theme roles and terminal capability fallbacks.

use crate::config::{Config, ThemeColorsConfig};
use crate::core::state::ThemeKind;
use ratatui::style::Color;
use std::sync::OnceLock;

#[derive(Debug, Clone)]
pub struct ThemeEnv {
    pub no_color: bool,
    pub term_dumb: bool,
    pub truecolor: bool,
    pub colorfgbg: Option<String>,
    pub unicode: bool,
}
impl ThemeEnv {
    pub fn from_env() -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some();
        let term = std::env::var("TERM").unwrap_or_default();
        let term_dumb = term.is_empty() || term == "dumb";
        let truecolor = std::env::var("COLORTERM")
            .map(|v| v.contains("truecolor") || v.contains("24bit"))
            .unwrap_or(false)
            || term.contains("256color")
            || term.contains("truecolor")
            || term.contains("direct");
        let colorfgbg = std::env::var("COLORFGBG").ok();
        let unicode = !term_dumb
            && std::env::var("LANG")
                .or_else(|_| std::env::var("LC_ALL"))
                .or_else(|_| std::env::var("LC_CTYPE"))
                .map(|v| v.to_lowercase().contains("utf-8") || v.to_lowercase().contains("utf8"))
                .unwrap_or(true);
        Self {
            no_color,
            term_dumb,
            truecolor,
            colorfgbg,
            unicode,
        }
    }
    pub fn prefers_light(&self) -> bool {
        if let Some(v) = &self.colorfgbg {
            if let Some(bg) = v
                .split(';')
                .filter_map(|p| p.parse::<u8>().ok())
                .next_back()
            {
                return bg >= 8;
            }
        }
        false
    }
}

#[derive(Debug, Clone)]
pub struct Theme {
    pub kind: ThemeKind,
    pub bg: Color,
    pub fg: Color,
    pub accent: Color,
    pub dim: Color,
    pub border: Color,
    pub border_focus: Color,
    pub selected_bg: Color,
    pub selected_fg: Color,
    pub bar: Color,
    pub bar_simulated: Color,
    pub violet: Color,
    pub cyan: Color,
    pub ok: Color,
    pub warn: Color,
    pub error: Color,
    pub no_color: bool,
    pub unicode: bool,
}
impl Theme {
    pub fn resolve(kind: ThemeKind, env: &ThemeEnv) -> Self {
        let custom = if kind == ThemeKind::Custom {
            Some(custom_colors())
        } else {
            None
        };
        Self::resolve_with_colors(kind, env, custom)
    }

    fn resolve_with_colors(
        kind: ThemeKind,
        env: &ThemeEnv,
        custom: Option<&ThemeColorsConfig>,
    ) -> Self {
        let effective = match kind {
            ThemeKind::Adaptive => {
                if env.prefers_light() {
                    ThemeKind::Light
                } else {
                    ThemeKind::Dark
                }
            }
            ThemeKind::Custom => ThemeKind::Dark,
            other => other,
        };
        let mut t = match effective {
            ThemeKind::Light => light(),
            ThemeKind::Hacker => hacker(),
            ThemeKind::Synthwave => synthwave(),
            _ => dark(),
        };
        if kind == ThemeKind::Custom {
            apply_custom_colors(&mut t, custom);
        }
        t.kind = kind;
        if env.no_color || env.term_dumb {
            t = no_color(t);
        } else if !env.truecolor {
            t = downgrade(t);
        }
        t.no_color = env.no_color || env.term_dumb;
        t.unicode = env.unicode;
        t
    }

    pub fn fg(&self, c: Color) -> Color {
        if self.no_color { Color::Reset } else { c }
    }
}

// Read once: theme rendering runs every frame, but the palette is fixed for the process.
fn custom_colors() -> &'static ThemeColorsConfig {
    static COLORS: OnceLock<ThemeColorsConfig> = OnceLock::new();
    COLORS.get_or_init(|| {
        Config::load()
            .map(|config| config.theme.colors)
            .unwrap_or_default()
    })
}
fn role_color(value: &Option<String>) -> Option<Color> {
    ThemeColorsConfig::rgb(value.as_deref()).map(|[r, g, b]| Color::Rgb(r, g, b))
}
fn apply_custom_colors(theme: &mut Theme, colors: Option<&ThemeColorsConfig>) {
    let Some(c) = colors else { return };
    macro_rules! assign {
        ($field:ident, $source:ident) => {
            if let Some(color) = role_color(&c.$source) {
                theme.$field = color;
            }
        };
    }
    assign!(bg, background);
    assign!(fg, foreground);
    assign!(accent, accent);
    assign!(dim, dim);
    assign!(border, border);
    assign!(border_focus, border_focus);
    assign!(selected_bg, selected_bg);
    assign!(selected_fg, selected_fg);
    assign!(bar, bar);
    assign!(bar_simulated, bar_simulated);
    assign!(violet, violet);
    assign!(cyan, cyan);
    assign!(ok, ok);
    assign!(warn, warn);
    assign!(error, error);
}

fn rgb(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

struct Palette {
    bg: u32,
    fg: u32,
    accent: u32,
    dim: u32,
    border: u32,
    border_focus: u32,
    selected_bg: u32,
    selected_fg: u32,
    bar: u32,
    bar_simulated: u32,
    violet: u32,
    cyan: u32,
    ok: u32,
    warn: u32,
    error: u32,
}

fn palette(kind: ThemeKind, colors: Palette) -> Theme {
    Theme {
        kind,
        bg: rgb(colors.bg),
        fg: rgb(colors.fg),
        accent: rgb(colors.accent),
        dim: rgb(colors.dim),
        border: rgb(colors.border),
        border_focus: rgb(colors.border_focus),
        selected_bg: rgb(colors.selected_bg),
        selected_fg: rgb(colors.selected_fg),
        bar: rgb(colors.bar),
        bar_simulated: rgb(colors.bar_simulated),
        violet: rgb(colors.violet),
        cyan: rgb(colors.cyan),
        ok: rgb(colors.ok),
        warn: rgb(colors.warn),
        error: rgb(colors.error),
        no_color: false,
        unicode: true,
    }
}

fn map_roles(theme: &mut Theme, mut map: impl FnMut(Color) -> Color) {
    for role in [
        &mut theme.bg,
        &mut theme.fg,
        &mut theme.accent,
        &mut theme.dim,
        &mut theme.border,
        &mut theme.border_focus,
        &mut theme.selected_bg,
        &mut theme.selected_fg,
        &mut theme.bar,
        &mut theme.bar_simulated,
        &mut theme.violet,
        &mut theme.cyan,
        &mut theme.ok,
        &mut theme.warn,
        &mut theme.error,
    ] {
        *role = map(*role);
    }
}

fn dark() -> Theme {
    palette(
        ThemeKind::Dark,
        Palette {
            bg: 0x120e1c,
            fg: 0xf4eeff,
            accent: 0xc084fc,
            dim: 0x9b93b8,
            border: 0x4c3d72,
            border_focus: 0x2dd4bf,
            selected_bg: 0x2e1f4d,
            selected_fg: 0xf8f5ff,
            bar: 0x22d3ee,
            bar_simulated: 0xa78bfa,
            violet: 0xc084fc,
            cyan: 0x2dd4bf,
            ok: 0x34d399,
            warn: 0xfbbf24,
            error: 0xfb7185,
        },
    )
}
fn light() -> Theme {
    palette(
        ThemeKind::Light,
        Palette {
            bg: 0xf6f2ff,
            fg: 0x1e1632,
            accent: 0x7c3aed,
            dim: 0x6d6386,
            border: 0xd4c4f5,
            border_focus: 0x0f766e,
            selected_bg: 0xe9ddff,
            selected_fg: 0x1e1632,
            bar: 0x0f766e,
            bar_simulated: 0x7c3aed,
            violet: 0x7c3aed,
            cyan: 0x0f766e,
            ok: 0x05804b,
            warn: 0xb45309,
            error: 0xbe123c,
        },
    )
}
fn no_color(mut theme: Theme) -> Theme {
    map_roles(&mut theme, |_| Color::Reset);
    theme
}
fn downgrade(mut theme: Theme) -> Theme {
    fn basic(color: Color) -> Color {
        match color {
            Color::Rgb(r, g, b) => {
                if r > 150 && b > 150 && g + 40 < r.max(b) {
                    Color::Magenta
                } else if g > 120 && b > 140 && r + 30 < g.max(b) {
                    Color::Cyan
                } else if r > 180 && g > 150 && b < 120 {
                    Color::Yellow
                } else if r > g && r > b && r > 140 {
                    Color::Red
                } else if g > r && g > b && g > 120 {
                    Color::Green
                } else if b > r && b > g && b > 100 {
                    Color::Blue
                } else if r as u32 + g as u32 + b as u32 > 480 {
                    Color::White
                } else if r as u32 + g as u32 + b as u32 > 180 {
                    Color::Gray
                } else {
                    Color::Black
                }
            }
            other => other,
        }
    }

    map_roles(&mut theme, basic);
    theme
}

fn hacker() -> Theme {
    palette(
        ThemeKind::Hacker,
        Palette {
            bg: 0x040a06,
            fg: 0x5cff8a,
            accent: 0x00ff41,
            dim: 0x2f8f4f,
            border: 0x144d2a,
            border_focus: 0x00ff41,
            selected_bg: 0x0b2e1a,
            selected_fg: 0xb8ffd0,
            bar: 0x00e05a,
            bar_simulated: 0x00b8a0,
            violet: 0xb08cff,
            cyan: 0x00e5d0,
            ok: 0x39ff14,
            warn: 0xffd33d,
            error: 0xff3b4f,
        },
    )
}

fn synthwave() -> Theme {
    palette(
        ThemeKind::Synthwave,
        Palette {
            bg: 0x1a0f2e,
            fg: 0xf5e9ff,
            accent: 0xff2e97,
            dim: 0x9a8cc4,
            border: 0x4a2a7a,
            border_focus: 0x36f9f6,
            selected_bg: 0x3a1f6b,
            selected_fg: 0xffffff,
            bar: 0x36f9f6,
            bar_simulated: 0xb967ff,
            violet: 0xb967ff,
            cyan: 0x36f9f6,
            ok: 0x72f1b8,
            warn: 0xfede5d,
            error: 0xfe4450,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn env() -> ThemeEnv {
        ThemeEnv {
            no_color: false,
            term_dumb: false,
            truecolor: true,
            colorfgbg: None,
            unicode: true,
        }
    }
    #[test]
    fn dark_light_adaptive_resolve() {
        let e = env();
        assert_eq!(Theme::resolve(ThemeKind::Dark, &e).fg, dark().fg);
        assert_eq!(Theme::resolve(ThemeKind::Light, &e).fg, light().fg);
        assert_eq!(Theme::resolve(ThemeKind::Adaptive, &e).fg, dark().fg);
    }
    #[test]
    fn adaptive_uses_colorfgbg_light() {
        let mut e = env();
        e.colorfgbg = Some("0;15".into());
        assert_eq!(Theme::resolve(ThemeKind::Adaptive, &e).fg, light().fg);
    }
    #[test]
    fn custom_role_overrides_work_and_other_roles_keep_defaults() {
        let colors = ThemeColorsConfig {
            background: Some("#101820".into()),
            accent: Some("#F2AA4C".into()),
            ..Default::default()
        };
        let t = Theme::resolve_with_colors(ThemeKind::Custom, &env(), Some(&colors));
        assert_eq!(t.bg, Color::Rgb(16, 24, 32));
        assert_eq!(t.accent, Color::Rgb(242, 170, 76));
        assert_eq!(t.fg, dark().fg);
    }
    #[test]
    fn no_color_forces_reset() {
        let mut e = env();
        e.no_color = true;
        let t = Theme::resolve(ThemeKind::Dark, &e);
        assert!(t.no_color);
        assert_eq!(t.fg, Color::Reset);
        assert_eq!(t.bar, Color::Reset);
    }
    #[test]
    fn term_dumb_forces_no_color_and_no_unicode() {
        let mut e = env();
        e.term_dumb = true;
        e.unicode = false;
        let t = Theme::resolve(ThemeKind::Dark, &e);
        assert!(t.no_color);
        assert!(!t.unicode);
    }
    #[test]
    fn hacker_synthwave_resolve() {
        let e = env();
        assert_eq!(
            Theme::resolve(ThemeKind::Hacker, &e).accent,
            hacker().accent
        );
        assert_eq!(
            Theme::resolve(ThemeKind::Synthwave, &e).accent,
            synthwave().accent
        );
    }
}
