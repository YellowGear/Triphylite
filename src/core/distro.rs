use std::path::PathBuf;

/// Detected availability and resolved paths of external CLI tools on `PATH`.
#[derive(Debug, Clone)]
pub struct ToolAvailability {
    pub dnf5: Option<PathBuf>,
    pub flatpak: Option<PathBuf>,
    pub fwupdmgr: Option<PathBuf>,
    pub aria2c: Option<PathBuf>,
    pub yt_dlp: Option<PathBuf>,
}

impl ToolAvailability {
    /// Probes `PATH` for all supported backend CLI binaries.
    pub fn detect() -> Self {
        Self {
            dnf5: which::which("dnf5").ok(),
            flatpak: which::which("flatpak").ok(),
            fwupdmgr: which::which("fwupdmgr").ok(),
            aria2c: which::which("aria2c").ok(),
            yt_dlp: which::which("yt-dlp").ok(),
        }
    }

    /// Returns `true` when `dnf5` is available (Fedora-family systems).
    pub fn has_dnf5(&self) -> bool {
        self.dnf5.is_some()
    }

    /// Returns a summary list of `(name, Option<&PathBuf>)` for diagnostics and UI display.
    pub fn summary(&self) -> [(&'static str, Option<&PathBuf>); 5] {
        [
            ("dnf5", self.dnf5.as_ref()),
            ("flatpak", self.flatpak.as_ref()),
            ("fwupdmgr", self.fwupdmgr.as_ref()),
            ("aria2c", self.aria2c.as_ref()),
            ("yt-dlp", self.yt_dlp.as_ref()),
        ]
    }
}
