//! The user's settings: theme, UI scale and changed shortcuts, in `settings.json` in the settings folder,
//! `$XDG_CONFIG_HOME/spumcake-for-desktop` or `~/.config/spumcake-for-desktop`. A file that cannot be read
//! falls back to the defaults and says so.

use crate::frame::{Shortcut, Theme};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub ui_scale: f32,
    /// Changed shortcuts by command id, as menus print them; an empty string removes one.
    pub shortcuts: BTreeMap<String, String>,
    /// Scene files and folders opened, the latest first, for the start screen.
    pub recent_scenes: Vec<PathBuf>,
    pub recent_folders: Vec<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { theme: Theme::Dark, ui_scale: 1.0, shortcuts: BTreeMap::new(), recent_scenes: Vec::new(), recent_folders: Vec::new() }
    }
}

/// The settings folder, or the one given by `SPUMCAKE_SETTINGS_DIR`, as tests use.
pub fn folder() -> PathBuf {
    if let Some(dir) = std::env::var_os("SPUMCAKE_SETTINGS_DIR") {
        return PathBuf::from(dir);
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    config.join("spumcake-for-desktop")
}

impl Settings {
    /// The settings, and a sentence when the file could not be read.
    pub fn load() -> (Self, Option<String>) {
        let path = folder().join("settings.json");
        match std::fs::read_to_string(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Self::default(), None),
            Err(e) => (Self::default(), Some(format!("Settings could not be read ({e}); using the defaults."))),
            Ok(text) => match serde_json::from_str(&text) {
                Ok(settings) => (settings, None),
                Err(e) => (Self::default(), Some(format!("Settings could not be read ({e}); using the defaults."))),
            },
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let dir = folder();
        std::fs::create_dir_all(&dir)?;
        let text = serde_json::to_string_pretty(self).expect("settings serialize");
        let temporary = dir.join("settings.json.new");
        std::fs::write(&temporary, text)?;
        std::fs::rename(temporary, dir.join("settings.json"))
    }

    /// Puts a path first in a recent list, keeping eight.
    pub fn remember(list: &mut Vec<PathBuf>, path: &std::path::Path) {
        list.retain(|p| p != path);
        list.insert(0, path.to_path_buf());
        list.truncate(8);
    }

    pub fn shortcut_overrides(&self) -> BTreeMap<String, Option<Shortcut>> {
        self.shortcuts.iter().map(|(id, text)| (id.clone(), if text.is_empty() { None } else { Shortcut::parse(text) })).collect()
    }

    pub fn set_shortcut_overrides(&mut self, overrides: &BTreeMap<String, Option<Shortcut>>) {
        self.shortcuts = overrides.iter().map(|(id, s)| (id.clone(), s.map(|s| s.label()).unwrap_or_default())).collect();
    }
}
