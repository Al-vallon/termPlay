//! Configuration. **TOML.** `$XDG_CONFIG_HOME/termplay/config.toml` or
//! `~/.config/termplay/config.toml`. Defaults if missing; **unknown keys
//! rejected**; nothing is written automatically; **no queue/playlist
//! persistence** (M8, separate). No shell. No secrets read.
//!
//! Core-independent; `app` applies it; no TOML type leaks into `core`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::state::ThemeKind;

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
            ConfigError::Io(m) => write!(f, "io: {m}"),
            ConfigError::Parse(m) => write!(f, "parse: {m}"),
            ConfigError::Unknown => write!(f, "unknown"),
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

/// `[theme]`
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeConfig {
    /// dark | light | adaptive
    pub name: String,
    pub no_color: bool,
    pub unicode: bool,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            name: "adaptive".into(),
            no_color: false,
            unicode: true,
        }
    }
}

impl ThemeConfig {
    pub fn theme_kind(&self) -> ThemeKind {
        ThemeKind::parse(&self.name).unwrap_or(ThemeKind::Adaptive)
    }
}

/// `[keys]` — configurable intents. Defaults Vim+arrows. (Scaffold; map_key uses it.)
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

/// `[audio]` — scaffold. `device` **not forced** on mpv in M3.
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

/// `[visualizer]`. `enabled` only hides the spectrum widget: playback and PCM
/// analysis keep running, and the UI says so. `simulated` is not a backend
/// switch — it is forced to `true` on load. The on-screen label follows
/// whether real PCM actually arrived. `bars` is applied; `fps_cap` is a scaffold.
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

/// Root config.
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
    /// `$XDG_CONFIG_HOME/termplay/config.toml` or `~/.config/termplay/config.toml`.
    pub fn config_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("termplay").join("config.toml"))
    }

    /// Load; defaults if no file. Unknown keys → `ConfigError::Parse`. No write.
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
        cfg.volume = cfg.volume.min(100);
        cfg.visualizer.bars = cfg.visualizer.bars.clamp(1, 64);
        // Not a backend switch. Forcing `true` stops the file from claiming a
        // mode this key does not control; the UI label follows real PCM.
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
        assert!(c.visualizer.enabled);
        assert!(c.visualizer.simulated);
        assert_eq!(c.visualizer.bars, 24);
        assert_eq!(c.keys.quit, "q");
        assert_eq!(c.keys.down, "j");
        assert_eq!(c.keys.up, "k");
    }

    #[test]
    fn parse_full_toml() {
        let text = r#"
volume = 42
[theme]
name = "light"
no_color = true
unicode = false
[keys]
quit = "Q"
next = "right"
[audio]
device = "pipewire"
[visualizer]
enabled = false
bars = 16
fps_cap = 30
"#;
        let c = Config::parse(text).unwrap();
        assert_eq!(c.volume, 42);
        assert_eq!(c.theme.theme_kind(), ThemeKind::Light);
        assert!(c.theme.no_color);
        assert!(!c.theme.unicode);
        assert_eq!(c.keys.quit, "Q");
        assert_eq!(c.keys.next, "right");
        assert_eq!(c.audio.device, "pipewire");
        assert!(!c.visualizer.enabled);
        assert_eq!(c.visualizer.bars, 16);
        assert_eq!(c.visualizer.fps_cap, 30);
        // unknown visualizer key rejected
        assert!(Config::parse("[visualizer]\nbogus = 1\n").is_err());
    }

    #[test]
    fn unknown_keys_rejected() {
        assert!(Config::parse("bogus = 1").is_err());
        assert!(Config::parse("[theme]\nbogus = 1").is_err());
        assert!(Config::parse("[keys]\nbogus = \"x\"").is_err());
    }

    #[test]
    fn volume_clamped() {
        assert_eq!(Config::parse("volume = 255").unwrap().volume, 100);
    }

    #[test]
    fn simulated_forced_true() {
        let c = Config::parse("[visualizer]\nsimulated = false").unwrap();
        assert!(c.visualizer.simulated); // flag is not a backend switch
    }

    #[test]
    fn config_path_shape() {
        // doesn't require file to exist
        let p = Config::config_path();
        if let Some(p) = p {
            assert!(p.ends_with("termplay/config.toml"));
        }
    }
}
