use std::fs;
use std::io;
use std::path::PathBuf;

use directories::ProjectDirs;

const APP_NAME: &str = "triphylite";

/// XDG standard directories for Triphylite configuration and persistent data.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
    pub data_dir: PathBuf,
}

impl AppPaths {
    /// Resolves XDG paths (`~/.config/triphylite` and `~/.local/share/triphylite`).
    pub fn discover() -> io::Result<Self> {
        let (config_dir, data_dir) = if let Some(proj) = ProjectDirs::from("", "", APP_NAME) {
            (
                proj.config_dir().to_path_buf(),
                proj.data_local_dir().to_path_buf(),
            )
        } else {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))?;
            (
                home.join(".config").join(APP_NAME),
                home.join(".local").join("share").join(APP_NAME),
            )
        };

        let config_file = config_dir.join("config.json");

        Ok(Self {
            config_dir,
            config_file,
            data_dir,
        })
    }

    /// Ensures the XDG config and data directories exist on disk.
    pub fn ensure_dirs(&self) -> io::Result<()> {
        fs::create_dir_all(&self.config_dir)?;
        fs::create_dir_all(&self.data_dir)?;
        Ok(())
    }
}
