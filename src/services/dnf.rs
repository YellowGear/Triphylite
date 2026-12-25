use serde::Deserialize;

use crate::core::runner::CommandSpec;
use crate::services::models::{PendingUpdate, RebootStatus, UpdateSource};

/// Returns the `CommandSpec` for checking DNF5 updates
/// (`dnf5 check-upgrade --json --assumeno --quiet`). `--assumeno` plus
/// `DNF5_FORCE_INTERACTIVE=0` prevents hanging on interactive GPG prompts.
pub fn check_upgrade_spec() -> CommandSpec {
    check_upgrade_spec_with_cache(false)
}

/// Returns the `CommandSpec` for re-checking DNF5 updates immediately after an
/// upgrade, using `--cacheonly` to skip redundant repository metadata downloads.
pub fn check_upgrade_cached_spec() -> CommandSpec {
    check_upgrade_spec_with_cache(true)
}

fn check_upgrade_spec_with_cache(cached: bool) -> CommandSpec {
    let mut args = vec![
        "check-upgrade",
        "--json",
        "--assumeno",
        "--quiet",
    ];
    if cached {
        args.push("--cacheonly");
    }
    CommandSpec::new("dnf5", args).with_env("DNF5_FORCE_INTERACTIVE", "0")
}

/// Returns the `CommandSpec` for applying DNF5 updates via `sudo -S -p ""`.
pub fn upgrade_spec(password: impl Into<String>) -> CommandSpec {
    CommandSpec::new(
        "sudo",
        [
            "-S",
            "-p",
            "",
            "dnf5",
            "upgrade",
            "-y",
            "--setopt=skip_if_unavailable=True",
            "--setopt=max_parallel_downloads=10",
        ],
    )
    .with_env("DNF5_FORCE_INTERACTIVE", "0")
    .with_secret(password)
}

/// Returns the `CommandSpec` for checking whether a reboot is recommended
/// (`dnf5 needs-restarting --json --quiet`). Exit code `0` = no reboot, `1` = reboot recommended.
pub fn needs_restarting_spec() -> CommandSpec {
    CommandSpec::new("dnf5", ["needs-restarting", "--json", "--quiet"])
}

#[derive(Debug, Deserialize)]
struct Dnf5UpgradeEntry {
    name: String,
    #[serde(default)]
    arch: String,
    #[serde(default)]
    evr: String,
    #[serde(default)]
    repository: String,
}

/// Parses the JSON object output of `dnf5 check-upgrade --json` into
/// [`PendingUpdate`] items. Section keys (e.g. `"Upgrades"`) map to arrays of
/// `{ "name", "arch", "evr", "repository" }` entries.
pub fn parse_check_upgrade_json(output: &str) -> Result<Vec<PendingUpdate>, String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    // Tolerate stray non-JSON preamble lines around the JSON object.
    let json_slice = match (trimmed.find('{'), trimmed.rfind('}')) {
        (Some(start), Some(end)) if start <= end => &trimmed[start..=end],
        _ => trimmed,
    };

    let value: serde_json::Value = serde_json::from_str(json_slice)
        .map_err(|e| format!("Invalid dnf5 check-upgrade JSON: {e}"))?;

    let Some(sections) = value.as_object() else {
        return Err("Expected a JSON object from dnf5 check-upgrade".to_string());
    };

    let mut updates = Vec::new();
    for section in sections.values() {
        let Some(entries) = section.as_array() else {
            continue;
        };
        for item in entries {
            let Ok(entry) = serde_json::from_value::<Dnf5UpgradeEntry>(item.clone()) else {
                continue;
            };

            let id = if entry.arch.is_empty() {
                entry.name.clone()
            } else {
                format!("{}.{}", entry.name, entry.arch)
            };

            updates.push(PendingUpdate {
                name: entry.name,
                id,
                version: entry.evr,
                repo_or_origin: entry.repository,
                source: UpdateSource::Dnf,
            });
        }
    }

    Ok(updates)
}

#[derive(Debug, Deserialize)]
struct NeedsRestartingEntry {
    #[serde(rename = "type")]
    entry_type: Option<String>,
    reboot_required: Option<bool>,
    #[serde(default)]
    packages: Vec<String>,
}

/// Parses the JSON array output of `dnf5 needs-restarting --json` into [`RebootStatus`].
pub fn parse_needs_restarting_json(output: &str) -> Result<RebootStatus, String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Ok(RebootStatus::default());
    }

    let entries: Vec<NeedsRestartingEntry> =
        serde_json::from_str(trimmed).map_err(|e| format!("Invalid needs-restarting JSON: {e}"))?;

    let mut status = RebootStatus::default();
    for entry in entries {
        let is_reboot = entry.entry_type.as_deref() == Some("reboot")
            || entry.reboot_required.unwrap_or(false);
        if is_reboot && entry.reboot_required.unwrap_or(false) {
            status.reboot_required = true;
            for pkg in entry.packages {
                if !status.packages.contains(&pkg) {
                    status.packages.push(pkg);
                }
            }
        }
    }

    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dnf5_check_upgrade_json_output() {
        let sample = r#"{
  "Upgrades": [
    {
      "name": "NetworkManager",
      "arch": "x86_64",
      "evr": "1:1.48.10-1.fc41",
      "repository": "updates"
    },
    {
      "name": "kernel",
      "arch": "x86_64",
      "evr": "6.11.5-300.fc41",
      "repository": "updates"
    },
    {
      "name": "vim-enhanced",
      "arch": "x86_64",
      "evr": "2:9.1.794-1.fc41",
      "repository": "updates"
    }
  ]
}"#;

        let parsed = parse_check_upgrade_json(sample).expect("valid json");
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].name, "NetworkManager");
        assert_eq!(parsed[0].id, "NetworkManager.x86_64");
        assert_eq!(parsed[0].version, "1:1.48.10-1.fc41");
        assert_eq!(parsed[0].repo_or_origin, "updates");
        assert_eq!(parsed[0].source, UpdateSource::Dnf);

        assert_eq!(parsed[1].name, "kernel");
        assert_eq!(parsed[2].name, "vim-enhanced");
    }

    #[test]
    fn parses_needs_restarting_reboot_required() {
        let sample = r#"[{"type": "reboot", "reboot_required": true, "packages": ["kernel", "glibc"]}]"#;
        let status = parse_needs_restarting_json(sample).expect("valid json");
        assert!(status.reboot_required);
        assert_eq!(status.packages, vec!["kernel", "glibc"]);
    }

    #[test]
    fn parses_needs_restarting_no_reboot() {
        let sample = r#"[{"type": "reboot", "reboot_required": false, "packages": []}]"#;
        let status = parse_needs_restarting_json(sample).expect("valid json");
        assert!(!status.reboot_required);
        assert!(status.packages.is_empty());
    }
}
