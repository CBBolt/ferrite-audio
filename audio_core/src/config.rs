use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::effects::EffectConfig;

pub const MIN_AUX_CHANNELS: usize = 0;
pub const MAX_AUX_CHANNELS: usize = 6;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineConfig {
    pub name: String,
    pub mic_device: String,
    pub master_output: String,
    pub monitor_output: String,
    pub aux_channels: usize,
    pub master_volume: f32,
    pub monitor_volume: f32,
    pub channels: Vec<ChannelConfig>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        let aux_channels = 4;
        Self {
            name: "Default".to_string(),
            mic_device: String::new(),
            master_output: "CABLE Input".to_string(),
            monitor_output: String::new(),
            aux_channels,
            master_volume: 1.0,
            monitor_volume: 1.0,
            channels: Self::default_channels(aux_channels),
        }
    }
}

impl EngineConfig {
    fn default_channel(index: usize) -> ChannelConfig {
        ChannelConfig {
            name: if index == 0 {
                "Microphone".to_string()
            } else {
                format!("Aux {}", index)
            },
            color: None,
            device: None,
            enabled: index == 0,
            muted: false,
            volume: 1.0,
            pan: 0.0,
            send_to_master: true,
            send_to_monitor: false,
            effects: Vec::new(),
        }
    }

    pub fn default_channels(aux_channels: usize) -> Vec<ChannelConfig> {
        let clamped_aux = aux_channels.clamp(MIN_AUX_CHANNELS, MAX_AUX_CHANNELS);
        let total_slots = 1 + clamped_aux;
        (0..total_slots).map(Self::default_channel).collect()
    }

    /// Normalizes values and ensures `channels` matches `1 + aux_channels`.
    pub fn normalize(&mut self) {
        self.aux_channels = self.aux_channels.clamp(MIN_AUX_CHANNELS, MAX_AUX_CHANNELS);
        self.master_volume = self.master_volume.clamp(0.0, 2.0);
        self.monitor_volume = self.monitor_volume.clamp(0.0, 2.0);

        let expected_slots = 1 + self.aux_channels;

        for ch in &mut self.channels {
            ch.volume = ch.volume.clamp(0.0, 2.0);
            ch.pan = ch.pan.clamp(-1.0, 1.0);
        }

        if self.channels.len() < expected_slots {
            for i in self.channels.len()..expected_slots {
                self.channels.push(Self::default_channel(i));
            }
        } else if self.channels.len() > expected_slots {
            self.channels.truncate(expected_slots);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelConfig {
    pub name: String,
    pub color: Option<[u8; 3]>,
    pub pan: f32,
    pub device: Option<String>,
    pub enabled: bool,
    pub muted: bool,
    pub volume: f32,
    pub send_to_master: bool,
    pub send_to_monitor: bool,
    pub effects: Vec<EffectConfig>,
}

impl Default for ChannelConfig {
    fn default() -> Self {
        Self {
            name: "Channel".to_string(),
            color: None,
            device: None,
            enabled: false,
            muted: false,
            volume: 1.0,
            pan: 0.0,
            send_to_master: true,
            send_to_monitor: false,
            effects: Vec::new(),
        }
    }
}

/// Summary metadata for listing saved config files in the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigSummary {
    pub file_name: String,
    pub path: PathBuf,
    pub config_name: String,
    pub mic_device: String,
    pub channel_count: usize,
    pub monitor_device: String,
}

impl ConfigSummary {
    pub fn from_config(path: PathBuf, config: &EngineConfig) -> Self {
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();

        let fallback_name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Unnamed")
            .to_string();

        let config_name = if config.name.trim().is_empty() {
            fallback_name
        } else {
            config.name.clone()
        };

        Self {
            file_name,
            path,
            config_name,
            mic_device: config.mic_device.clone(),
            channel_count: config.channels.len(),
            monitor_device: config.monitor_output.clone(),
        }
    }
}

/// Saves `EngineConfig` to disk as pretty-printed JSON using a temp-file + rename.
pub fn save_config(path: impl AsRef<Path>, config: &EngineConfig) -> Result<(), anyhow::Error> {
    let mut normalized = config.clone();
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

/// Loads and normalizes `EngineConfig` from a JSON file.
pub fn load_config(path: impl AsRef<Path>) -> Result<EngineConfig, anyhow::Error> {
    let content = fs::read_to_string(path)?;
    let mut config: EngineConfig = serde_json::from_str(&content)?;
    config.normalize();
    Ok(config)
}

/// Deletes a saved config file on disk.
pub fn delete_config(path: impl AsRef<Path>) -> Result<(), anyhow::Error> {
    let path = path.as_ref();
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

/// Updates `config.name` and writes to `<new_stem>.json`.
/// If renamed to a different file path, removes the old config file after saving.
pub fn save_config_as(
    old_path: Option<&Path>,
    raw_new_name: &str,
    config: &EngineConfig,
) -> Result<(String, PathBuf), anyhow::Error> {
    let (new_stem, new_path) = config_file_path_for_name(raw_new_name)?;

    let mut updated = config.clone();
    updated.name = new_stem.clone();
    save_config(&new_path, &updated)?;

    if let Some(old) = old_path {
        if old != new_path && old.exists() {
            let _ = fs::remove_file(old);
        }
    }

    Ok((new_stem, new_path))
}

/// Returns the application config directory and ensures it exists.
pub fn app_config_dir() -> PathBuf {
    if let Some(proj_dirs) = ProjectDirs::from("dev", "FerriteStudio", "FerriteStudio") {
        let dir = proj_dirs.config_dir().to_path_buf();
        let _ = fs::create_dir_all(&dir);
        return dir;
    }

    let fallback = PathBuf::from("config");
    let _ = fs::create_dir_all(&fallback);
    fallback
}

/// Returns the full path for a config file inside `app_config_dir()`.
pub fn app_config_path(filename: &str) -> PathBuf {
    app_config_dir().join(filename)
}

/// Scans `dir` for `.json` config files (ignoring `.tmp` files) and returns sorted summaries.
const UI_SETTINGS_FILE_NAME: &str = "settings.json";

pub fn list_configs_in_dir(dir: impl AsRef<Path>) -> Result<Vec<ConfigSummary>, anyhow::Error> {
    let dir = dir.as_ref();
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut summaries = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }

        let is_settings_file = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(UI_SETTINGS_FILE_NAME));
        if is_settings_file {
            continue;
        }

        let is_json = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
        if !is_json {
            continue;
        }

        if let Ok(cfg) = load_config(&path) {
            summaries.push(ConfigSummary::from_config(path, &cfg));
        }
    }

    summaries.sort_by(|a, b| {
        a.config_name
            .to_lowercase()
            .cmp(&b.config_name.to_lowercase())
            .then_with(|| a.file_name.cmp(&b.file_name))
    });

    Ok(summaries)
}

/// Lists all saved configs in `app_config_dir()`.
pub fn list_saved_configs() -> Result<Vec<ConfigSummary>, anyhow::Error> {
    list_configs_in_dir(app_config_dir())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigNameError {
    Empty,
    ReservedName,
}

impl std::fmt::Display for ConfigNameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(f, "Config name cannot be empty or only punctuation."),
            Self::ReservedName => write!(f, "Config name uses a reserved system name."),
        }
    }
}

impl std::error::Error for ConfigNameError {}

fn is_windows_reserved_name(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    let base_upper = upper.split('.').next().unwrap_or("");
    matches!(
        base_upper,
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Converts user input into a safe single-segment filename stem (without extension).
pub fn sanitize_config_name(raw: &str) -> Result<String, ConfigNameError> {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            other => other,
        })
        .collect();

    let mut collapsed = String::with_capacity(cleaned.len());
    let mut prev_underscore = false;
    for c in cleaned.chars() {
        if c == '_' {
            if !prev_underscore {
                collapsed.push('_');
                prev_underscore = true;
            }
        } else {
            collapsed.push(c);
            prev_underscore = false;
        }
    }

    let stem = collapsed
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .to_string();

    if stem.is_empty() {
        return Err(ConfigNameError::Empty);
    }

    if is_windows_reserved_name(&stem) {
        return Err(ConfigNameError::ReservedName);
    }

    if stem.eq_ignore_ascii_case("settings") {
        return Err(ConfigNameError::ReservedName);
    }

    Ok(stem)
}

/// Builds `<app_config_dir>/<sanitized_stem>.json` from a raw config name.
pub fn config_file_path_for_name(raw_name: &str) -> Result<(String, PathBuf), ConfigNameError> {
    let stem = sanitize_config_name(raw_name)?;
    let path = app_config_path(&format!("{stem}.json"));
    Ok((stem, path))
}

/// Builds `<base_dir>/<sanitized_stem>.json` and verifies it stays a single normal file component.
pub fn config_file_path(base_dir: &Path, raw_name: &str) -> Result<(String, PathBuf), ConfigNameError> {
    let stem = sanitize_config_name(raw_name)?;
    let file_name = format!("{stem}.json");
    let candidate = base_dir.join(&file_name);

    match candidate.file_name() {
        Some(_) if matches!(Path::new(&file_name).components().next(), Some(Component::Normal(_))) => {
            Ok((stem, candidate))
        }
        _ => Err(ConfigNameError::Empty),
    }
}