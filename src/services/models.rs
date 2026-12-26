/// Backend source for a pending software or firmware update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateSource {
    Dnf,
    Flatpak,
    Firmware,
}

/// A single pending update reported by DNF5, Flatpak, or fwupd.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingUpdate {
    pub name: String,
    pub id: String,
    pub version: String,
    pub repo_or_origin: String,
    pub source: UpdateSource,
}

/// Which kind of Flatpak packages to list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FlatpakFilter {
    #[default]
    Apps,
    Runtimes,
}

/// An installed Flatpak application or runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledFlatpak {
    pub name: String,
    pub app_id: String,
    pub version: String,
    pub origin: String,
    pub size: String,
    pub is_runtime: bool,
}

/// A Flatpak available from configured remotes (e.g. Flathub).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatpakSearchResult {
    pub name: String,
    pub description: String,
    pub app_id: String,
    pub version: String,
    pub branch: String,
    pub remotes: String,
}

/// An installed DNF5 package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnfPackage {
    pub name: String,
    pub arch: String,
    pub version: String,
    pub repo: String,
}

/// A package matching a `dnf5 search` query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnfSearchResult {
    pub name: String,
    pub arch: String,
    pub summary: String,
}

/// A configured DNF5 repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnfRepo {
    pub id: String,
    pub name: String,
    pub enabled: bool,
}

/// A configured Flatpak remote (e.g. Flathub).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatpakRemote {
    pub name: String,
    pub title: String,
    pub url: String,
    pub options: String,
    pub enabled: bool,
}

/// Backend engine used for a download.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DownloadEngine {
    #[default]
    Auto,
    Aria2,
    YtDlp,
}

impl DownloadEngine {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Aria2 => "aria2c",
            Self::YtDlp => "yt-dlp",
        }
    }
}

/// Lifecycle state of a queued or finished download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Completed,
    Failed(String),
    Cancelled,
}

/// A single download tracked by the download manager tab.
#[derive(Debug, Clone, PartialEq)]
pub struct DownloadItem {
    pub id: u64,
    pub url: String,
    pub filename: String,
    pub engine: DownloadEngine,
    pub dest_dir: String,
    pub progress: f32,
    pub speed: String,
    pub eta: String,
    pub size: String,
    pub status: DownloadStatus,
}

/// Curated Flathub collection tabs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FlathubCollection {
    #[default]
    Popular,
    Trending,
    RecentlyUpdated,
}

impl FlathubCollection {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Popular => "Popular",
            Self::Trending => "Trending",
            Self::RecentlyUpdated => "Updated",
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Popular => "popular",
            Self::Trending => "trending",
            Self::RecentlyUpdated => "recently-updated",
        }
    }

    /// Builds the Flathub API v2 collection endpoint for a single page.
    pub fn endpoint(self, page: u32, per_page: u32) -> String {
        format!(
            "https://flathub.org/api/v2/collection/{}?page={page}&per_page={per_page}",
            self.slug()
        )
    }
}

/// An application returned by the Flathub API v2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlathubApp {
    pub app_id: String,
    pub name: String,
    pub summary: String,
    pub icon: String,
}

/// Reboot recommendation status reported by `dnf5 needs-restarting --json`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RebootStatus {
    pub reboot_required: bool,
    pub packages: Vec<String>,
}

impl RebootStatus {
    /// Returns `true` when any triggering package is a Linux kernel package
    /// (`kernel`, `kernel-core`, `kernel-modules`, etc.).
    pub fn has_kernel_update(&self) -> bool {
        self.packages
            .iter()
            .any(|pkg| pkg.starts_with("kernel"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_kernel_package_in_reboot_status() {
        let status = RebootStatus {
            reboot_required: true,
            packages: vec!["glibc".to_string(), "kernel-core".to_string()],
        };
        assert!(status.has_kernel_update());
    }

    #[test]
    fn detects_plain_kernel_package() {
        let status = RebootStatus {
            reboot_required: true,
            packages: vec!["kernel".to_string()],
        };
        assert!(status.has_kernel_update());
    }

    #[test]
    fn ignores_non_kernel_packages() {
        let status = RebootStatus {
            reboot_required: true,
            packages: vec!["glibc".to_string(), "systemd".to_string()],
        };
        assert!(!status.has_kernel_update());

        let empty = RebootStatus::default();
        assert!(!empty.has_kernel_update());
    }
}
