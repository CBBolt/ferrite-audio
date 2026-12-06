use audio_core::app_config_dir;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::theme::ThemeMode;

pub const UI_SETTINGS_FILE: &str = "settings.json";
pub const DEFAULT_ACCENT_COLOR: [u8; 3] = [0xD1, 0x80, 0x17]; // #d18017

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    pub theme: ThemeMode,
    /// RGB bytes for the primary GUI accent color.
    pub accent_color: [u8; 3],
    /// When `true`, automatically enable virtual audio devices on start/open
    /// and disable/hide them on close so they do not clutter the system.
    pub manage_virtual_devices_on_lifecycle: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Light,
            accent_color: DEFAULT_ACCENT_COLOR,
            manage_virtual_devices_on_lifecycle: false,
        }
    }
}

impl UiSettings {
    pub fn normalize(&mut self) {
        // `[u8; 3]` is already bounded to 0..=255 per channel; keep hook for future fields.
    }

    pub fn accent_hex(&self) -> String {
        let [r, g, b] = self.accent_color;
        format!("#{r:02X}{g:02X}{b:02X}")
    }

    pub fn set_accent_hex(&mut self, hex: &str) -> Result<(), &'static str> {
        let trimmed = hex.trim().trim_start_matches('#');
        if trimmed.len() != 6 {
            return Err("Accent hex color must be 6 hex digits (RRGGBB).");
        }
        let r = u8::from_str_radix(&trimmed[0..2], 16).map_err(|_| "Invalid red byte.")?;
        let g = u8::from_str_radix(&trimmed[2..4], 16).map_err(|_| "Invalid green byte.")?;
        let b = u8::from_str_radix(&trimmed[4..6], 16).map_err(|_| "Invalid blue byte.")?;
        self.accent_color = [r, g, b];
        Ok(())
    }
}

pub fn ui_settings_path() -> PathBuf {
    app_config_dir().join(UI_SETTINGS_FILE)
}

/// Loads `UiSettings` from disk, falling back to defaults if the file does not exist yet.
pub fn load_ui_settings_or_default(path: impl AsRef<Path>) -> Result<UiSettings, anyhow::Error> {
    let path = path.as_ref();
    if !path.exists() {
        return Ok(UiSettings::default());
    }
    let content = fs::read_to_string(path)?;
    let mut settings: UiSettings = serde_json::from_str(&content)?;
    settings.normalize();
    Ok(settings)
}

/// Saves `UiSettings` atomically as pretty-printed JSON using a temp file + rename.
pub fn save_ui_settings(path: impl AsRef<Path>, settings: &UiSettings) -> Result<(), anyhow::Error> {
    let mut normalized = settings.clone();
    normalized.normalize();

    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let json = serde_json::to_string_pretty(&normalized)?;
    let mut tmp_os = OsString::from(path.as_os_str());
    tmp_os.push(".tmp");
    let tmp_path = PathBuf::from(tmp_os);

    fs::write(&tmp_path, json)?;
    fs::rename(&tmp_path, path)?;
    Ok(())
}