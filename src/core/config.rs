use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::theme::ThemeConfig;

fn default_true() -> bool {
    true
}

/// Resolves the default download directory (`~/Downloads` or XDG downloads dir).
pub fn default_download_dir() -> String {
    if let Some(user_dirs) = directories::UserDirs::new() {
        if let Some(downloads) = user_dirs.download_dir() {
            return downloads.display().to_string();
        }
        return user_dirs.home_dir().join("Downloads").display().to_string();
    }
    "Downloads".to_string()
}

/// Persisted application configuration stored at `~/.config/triphylite/config.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// Whether the bottom live terminal log drawer starts expanded.
    pub log_drawer_open: bool,
    /// Maximum number of log lines retained in memory.
    pub max_log_lines: usize,
    /// Whether terminal log streaming and the bottom log drawer are enabled.
    #[serde(default = "default_true")]
    pub logs_enabled: bool,
    /// Dynamic theme presets and color overrides.
    #[serde(default)]
    pub theme: ThemeConfig,
    /// Destination directory for downloads from the Download Manager tab.
    #[serde(default = "default_download_dir")]
    pub download_dir: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            log_drawer_open: false,
            max_log_lines: 1000,
            logs_enabled: true,
            theme: ThemeConfig::default(),
            download_dir: default_download_dir(),
        }
    }
}

impl AppConfig {
    /// Loads configuration from `path`.
    ///
    /// Returns `(AppConfig::default(), None)` if the file does not exist yet.
    /// If reading or parsing fails, falls back to defaults and returns a warning message.
    pub fn load(path: &Path) -> (Self, Option<String>) {
        if !path.exists() {
            return (Self::default(), None);
        }

        match fs::read_to_string(path) {
            Ok(raw) => match serde_json::from_str::<Self>(&raw) {
                Ok(cfg) => (cfg, None),
                Err(err) => (
                    Self::default(),
                    Some(format!(
                        "Failed to parse config at {}: {err}. Using defaults.",
                        path.display()
                    )),
                ),
            },
            Err(err) => (
                Self::default(),
                Some(format!(
                    "Failed to read config at {}: {err}. Using defaults.",
                    path.display()
                )),
            ),
        }
    }

    /// Saves configuration to `path` using an atomic write-and-rename sequence.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let parent = path.parent().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Config path must have a parent directory",
            )
        })?;
        fs::create_dir_all(parent)?;

        let json = serde_json::to_string_pretty(self)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;

        let tmp_name = format!(
            ".{}.tmp.{}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("config.json"),
            std::process::id()
        );
        let tmp_path = parent.join(tmp_name);

        let write_result = (|| -> io::Result<()> {
            let mut file = File::create(&tmp_path)?;
            file.write_all(json.as_bytes())?;
            file.write_all(b"\n")?;
            file.sync_all()?;
            Ok(())
        })();

        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }

        if let Err(err) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_collapses_log_drawer_and_uses_amber_theme() {
        let cfg = AppConfig::default();
        assert!(!cfg.log_drawer_open);
        assert_eq!(cfg.theme.preset_name, "Amber Mineral");
    }

    #[test]
    fn loads_legacy_config_without_theme() {
        let legacy = r#"{"log_drawer_open": false, "max_log_lines": 500}"#;
        let cfg: AppConfig = serde_json::from_str(legacy).expect("legacy JSON should deserialize");
        assert!(!cfg.log_drawer_open);
        assert_eq!(cfg.max_log_lines, 500);
        assert!(cfg.logs_enabled);
        assert_eq!(cfg.theme, ThemeConfig::default());
    }
}
