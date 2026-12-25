use std::path::PathBuf;

/// Native system package manager detected for the current distribution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativePackageManager {
    Dnf5,
    Apt,
    Unknown,
}

impl NativePackageManager {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Dnf5 => "dnf5",
            Self::Apt => "apt",
            Self::Unknown => "other",
        }
    }
}

/// Detected distribution identity and native package manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemInfo {
    pub distro: String,
    pub package_manager: NativePackageManager,
}

impl SystemInfo {
    /// Detects OS identity from `/etc/os-release` and selects the native package manager.
    pub fn detect(tools: &ToolAvailability) -> Self {
        let distro = detect_distro_name();
        let package_manager = if tools.has_dnf5() {
            NativePackageManager::Dnf5
        } else if which::which("apt").is_ok() || which::which("apt-get").is_ok() {
            NativePackageManager::Apt
        } else {
            NativePackageManager::Unknown
        };
        Self {
            distro,
            package_manager,
        }
    }

    /// Compact footer label such as `Fedora / dnf5` or `Debian / apt`.
    pub fn summary(&self) -> String {
        format!("{} / {}", self.distro, self.package_manager.label())
    }
}

fn detect_distro_name() -> String {
    let raw = std::fs::read_to_string("/etc/os-release")
        .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
        .unwrap_or_default();
    distro_name_from_os_release(&raw).unwrap_or_else(|| "Linux".to_string())
}

fn distro_name_from_os_release(raw: &str) -> Option<String> {
    let mut id = None;
    let mut name = None;
    let mut id_like = None;
    for line in raw.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"').trim_matches('\'').to_string();
        match key {
            "ID" => id = Some(value),
            "NAME" => name = Some(value),
            "ID_LIKE" => id_like = Some(value),
            _ => {}
        }
    }

    let key = id.as_deref().or(id_like.as_deref())?.to_ascii_lowercase();
    let first = key.split_whitespace().next().unwrap_or("");
    let mapped = match first {
        "fedora" => Some("Fedora"),
        "debian" => Some("Debian"),
        "ubuntu" => Some("Ubuntu"),
        "rhel" => Some("RHEL"),
        "centos" => Some("CentOS"),
        "rocky" => Some("Rocky Linux"),
        "almalinux" => Some("AlmaLinux"),
        "arch" => Some("Arch Linux"),
        "opensuse" | "opensuse-leap" | "opensuse-tumbleweed" | "suse" => Some("openSUSE"),
        "nobara" => Some("Nobara"),
        "bazzite" => Some("Bazzite"),
        _ => None,
    };
    mapped
        .map(str::to_string)
        .or_else(|| name.filter(|n| !n.is_empty()))
        .or_else(|| id.filter(|value| !value.is_empty()))
}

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
