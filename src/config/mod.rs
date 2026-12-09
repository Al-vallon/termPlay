//! Configuration. TOML; unknown keys are rejected and values are validated.

use crate::core::state::ThemeKind;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq)]
pub enum ConfigError {
    Io(String),
    Parse(String),
    #[default]
    Unknown,
}
impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(m) => write!(f, "io: {m}"),
            Self::Parse(m) => write!(f, "parse: {m}"),
            Self::Unknown => write!(f, "unknown"),
        }
    }
}
impl std::error::Error for ConfigError {}

fn default_volume() -> u8 {
    80
}
fn default_bars() -> usize {
    24
}
fn default_fps_cap() -> u32 {
    60
}

/// Optional semantic role overrides for the built-in dark palette.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeColorsConfig {
    pub background: Option<String>,
    pub foreground: Option<String>,
    pub accent: Option<String>,
    pub dim: Option<String>,
    pub border: Option<String>,
    pub border_focus: Option<String>,
    pub selected_bg: Option<String>,
    pub selected_fg: Option<String>,
    pub bar: Option<String>,
    pub bar_simulated: Option<String>,
    pub violet: Option<String>,
    pub cyan: Option<String>,
    pub ok: Option<String>,
    pub warn: Option<String>,
    pub error: Option<String>,
}
impl ThemeColorsConfig {
    fn values(&self) -> [&Option<String>; 15] {
        [
            &self.background,
            &self.foreground,
            &self.accent,
            &self.dim,
            &self.border,
            &self.border_focus,
            &self.selected_bg,
            &self.selected_fg,
            &self.bar,
            &self.bar_simulated,
            &self.violet,
            &self.cyan,
            &self.ok,
            &self.warn,
            &self.error,
        ]
    }
    pub fn is_valid(&self) -> bool {
        self.values()
            .into_iter()
            .all(|v| v.as_deref().is_none_or(valid_hex_color))
    }
    pub fn rgb(value: Option<&str>) -> Option<[u8; 3]> {
        let value = value?.strip_prefix('#')?;
        if value.len() != 6 {
            return None;
        }
        Some([
            u8::from_str_radix(&value[0..2], 16).ok()?,
            u8::from_str_radix(&value[2..4], 16).ok()?,
            u8::from_str_radix(&value[4..6], 16).ok()?,
        ])
    }
}
fn valid_hex_color(value: &str) -> bool {
    ThemeColorsConfig::rgb(Some(value)).is_some()
}

/// `[theme]`; custom colors are specified in a nested `[theme.colors]` table.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeConfig {
    /// dark | light | adaptive | custom
    pub name: String,
    pub no_color: bool,
    pub unicode: bool,
    pub colors: ThemeColorsConfig,
}
impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            name: "adaptive".into(),
            no_color: false,
            unicode: true,
            colors: ThemeColorsConfig::default(),
        }
    }
}
impl ThemeConfig {
    pub fn theme_kind(&self) -> ThemeKind {
        ThemeKind::parse(&self.name).unwrap_or(ThemeKind::Adaptive)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct KeysConfig {
    pub quit: String,
    pub search: String,
    pub help: String,
    pub next: String,
    pub previous: String,
    pub toggle_pause: String,
    pub volume_up: String,
    pub volume_down: String,
    pub theme: String,
    pub select: String,
    pub up: String,
    pub down: String,
    pub left: String,
    pub right: String,
}
impl Default for KeysConfig {
    fn default() -> Self {
        Self {
            quit: "q".into(),
            search: "/".into(),
            help: "?".into(),
            next: "n".into(),
            previous: "p".into(),
            toggle_pause: "space".into(),
            volume_up: "+".into(),
            volume_down: "-".into(),
            theme: "t".into(),
            select: "enter".into(),
            up: "k".into(),
            down: "j".into(),
            left: "h".into(),
            right: "l".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct AudioConfig {
    pub device: String,
}
impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            device: "auto".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct VisualizerConfig {
    pub enabled: bool,
    pub simulated: bool,
    pub bars: usize,
    pub fps_cap: u32,
}
impl Default for VisualizerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            simulated: true,
            bars: default_bars(),
            fps_cap: default_fps_cap(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    #[serde(default = "default_volume")]
    pub volume: u8,
    pub theme: ThemeConfig,
    pub keys: KeysConfig,
    pub audio: AudioConfig,
    pub visualizer: VisualizerConfig,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            volume: default_volume(),
            theme: ThemeConfig::default(),
            keys: KeysConfig::default(),
            audio: AudioConfig::default(),
            visualizer: VisualizerConfig::default(),
        }
    }
}
impl Config {
    pub fn config_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("termplay").join("config.toml"))
    }
    pub fn load() -> Result<Self, ConfigError> {
        match Self::config_path() {
            Some(p) if p.exists() => Self::load_from(&p),
            _ => Ok(Self::default()),
        }
    }
    pub fn load_from(path: &Path) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|e| ConfigError::Io(e.to_string()))?;
        Self::parse(&text)
    }
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let mut cfg: Config =
            toml::from_str(text).map_err(|e| ConfigError::Parse(e.to_string()))?;
        if !cfg.theme.colors.is_valid() {
            return Err(ConfigError::Parse(
                "theme colors must be #RRGGBB values".into(),
            ));
        }
        cfg.volume = cfg.volume.min(100);
        cfg.visualizer.bars = cfg.visualizer.bars.clamp(1, 64);
        cfg.visualizer.simulated = true;
        Ok(cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_are_safe() {
        let c = Config::default();
        assert_eq!(c.volume, 80);
        assert_eq!(c.theme.theme_kind(), ThemeKind::Adaptive);
        assert!(c.visualizer.enabled && c.visualizer.simulated);
        assert_eq!(c.visualizer.bars, 24);
        assert_eq!(c.keys.quit, "q");
    }
    #[test]
    fn custom_theme_colors_parse_and_validate() {
        let c = Config::parse("[theme]\nname = \"custom\"\n[theme.colors]\nbackground = \"#101820\"\naccent = \"#F2AA4C\"\n").unwrap();
        assert_eq!(c.theme.theme_kind(), ThemeKind::Custom);
        assert_eq!(
            ThemeColorsConfig::rgb(c.theme.colors.background.as_deref()),
            Some([16, 24, 32])
        );
        assert!(Config::parse("[theme.colors]\naccent = \"orange\"\n").is_err());
        assert!(Config::parse("[theme.colors]\nbogus = \"#ffffff\"\n").is_err());
    }
    #[test]
    fn existing_configuration_defaults_and_constraints_still_work() {
        let c = Config::parse("volume = 255\n[theme]\nname = \"light\"\n[visualizer]\nbars = 100\nsimulated = false\n").unwrap();
        assert_eq!(c.volume, 100);
        assert_eq!(c.visualizer.bars, 64);
        assert!(c.visualizer.simulated);
    }
}
