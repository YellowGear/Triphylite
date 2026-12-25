use iced::futures::channel::mpsc::Sender;
use iced::futures::{SinkExt, Stream};
use iced::stream;
use serde::Deserialize;

use crate::core::runner::{self, CommandSpec, LogEntry, LogStream};
use crate::services::models::{
    DnfPackage, DnfSearchResult, PendingUpdate, RebootStatus, UpdateSource,
};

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

/// Returns the `CommandSpec` for listing installed DNF5 packages (unprivileged).
pub fn list_installed_spec() -> CommandSpec {
    CommandSpec::new(
        "dnf5",
        [
            "repoquery",
            "--installed",
            "--qf",
            "%{name}\t%{arch}\t%{evr}\t%{from_repo}\n",
        ],
    )
    .with_env("DNF5_FORCE_INTERACTIVE", "0")
}

/// Returns the `CommandSpec` for searching DNF5 repositories (unprivileged).
pub fn search_spec(query: &str) -> CommandSpec {
    CommandSpec::new("dnf5", ["search", "--quiet", query])
        .with_env("DNF5_FORCE_INTERACTIVE", "0")
}

/// Returns the `CommandSpec` for installing a DNF5 package via `sudo -S`.
pub fn install_spec(password: impl Into<String>, pkg_name: &str) -> CommandSpec {
    CommandSpec::new(
        "sudo",
        [
            "-S",
            "-p",
            "",
            "dnf5",
            "install",
            "-y",
            "--setopt=max_parallel_downloads=10",
            "--setopt=skip_if_unavailable=True",
            pkg_name,
        ],
    )
    .with_env("DNF5_FORCE_INTERACTIVE", "0")
    .with_secret(password)
}

/// Returns the `CommandSpec` for removing a DNF5 package via `sudo -S`.
pub fn remove_spec(password: impl Into<String>, pkg_name: &str) -> CommandSpec {
    CommandSpec::new(
        "sudo",
        ["-S", "-p", "", "dnf5", "remove", "-y", pkg_name],
    )
    .with_env("DNF5_FORCE_INTERACTIVE", "0")
    .with_secret(password)
}

/// Returns the `CommandSpec` for reinstalling a DNF5 package via `sudo -S`.
pub fn reinstall_spec(password: impl Into<String>, pkg_name: &str) -> CommandSpec {
    CommandSpec::new(
        "sudo",
        [
            "-S",
            "-p",
            "",
            "dnf5",
            "reinstall",
            "-y",
            "--setopt=max_parallel_downloads=10",
            "--setopt=skip_if_unavailable=True",
            pkg_name,
        ],
    )
    .with_env("DNF5_FORCE_INTERACTIVE", "0")
    .with_secret(password)
}

/// Returns the `CommandSpec` for removing unused DNF5 packages via `sudo -S`.
pub fn autoremove_spec(password: impl Into<String>) -> CommandSpec {
    CommandSpec::new(
        "sudo",
        ["-S", "-p", "", "dnf5", "autoremove", "-y"],
    )
    .with_env("DNF5_FORCE_INTERACTIVE", "0")
    .with_secret(password)
}

/// Parses `dnf5 repoquery --installed --qf "%{name}\t%{arch}\t%{evr}\t%{from_repo}\n"`.
pub fn parse_installed_packages(output: &str) -> Vec<DnfPackage> {
    let mut packages = Vec::new();
    for raw_line in output.lines() {
        if raw_line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = raw_line.split('\t').map(str::trim).collect();
        if cols.len() < 3 {
            continue;
        }
        let name = cols[0];
        let arch = cols[1];
        if name.is_empty() || name.eq_ignore_ascii_case("name") {
            continue;
        }
        packages.push(DnfPackage {
            name: name.to_string(),
            arch: arch.to_string(),
            version: cols.get(2).copied().unwrap_or("").to_string(),
            repo: cols.get(3).copied().unwrap_or("").to_string(),
        });
    }
    packages
}

/// Parses `dnf5 search --quiet <query>` output into search results.
///
/// DNF5 prints lines of the form `package.arch : Summary`, optionally grouped
/// under `=== Name Exactly Matched: foo ===` headers which are ignored.
pub fn parse_search_output(output: &str) -> Vec<DnfSearchResult> {
    let mut results = Vec::new();
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with('=')
            || line.to_ascii_lowercase().starts_with("updating and loading")
            || line.to_ascii_lowercase().starts_with("repositories loaded")
        {
            continue;
        }
        let Some((left, summary)) = line.split_once(" : ") else {
            continue;
        };
        let left = left.trim();
        if left.is_empty() || left.contains(char::is_whitespace) {
            continue;
        }
        let (name, arch) = match left.rsplit_once('.') {
            Some((name, arch))
                if !name.is_empty()
                    && !arch.is_empty()
                    && arch.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
            {
                (name, arch)
            }
            _ => (left, ""),
        };
        results.push(DnfSearchResult {
            name: name.to_string(),
            arch: arch.to_string(),
            summary: summary.trim().to_string(),
        });
    }
    results
}

/// Structured events emitted by DNF package management streams.
#[derive(Debug, Clone)]
pub enum DnfEvent {
    Log {
        stream: LogStream,
        text: String,
    },
    LogBatch(Vec<LogEntry>),
    InstalledLoaded(Result<Vec<DnfPackage>, String>),
    SearchDone(Result<Vec<DnfSearchResult>, String>),
    OperationFinished(Result<(), String>),
}

fn event_log(stream: LogStream, text: String) -> DnfEvent {
    DnfEvent::Log { stream, text }
}

fn event_log_batch(entries: Vec<LogEntry>) -> DnfEvent {
    DnfEvent::LogBatch(entries)
}

async fn emit_installed(logs_enabled: bool, output: &mut Sender<DnfEvent>) {
    let result = runner::run_streaming_command(
        list_installed_spec(),
        &[0],
        logs_enabled,
        output,
        event_log,
        event_log_batch,
    )
    .await
    .map(|(stdout, _)| parse_installed_packages(&stdout));
    let _ = output.send(DnfEvent::InstalledLoaded(result)).await;
}

/// Lists installed DNF5 packages and emits [`DnfEvent::InstalledLoaded`].
pub fn stream_installed(logs_enabled: bool) -> impl Stream<Item = DnfEvent> {
    stream::channel(64, async move |mut output| {
        emit_installed(logs_enabled, &mut output).await;
    })
}

/// Searches DNF5 repositories and emits [`DnfEvent::SearchDone`].
pub fn stream_search(query: String, logs_enabled: bool) -> impl Stream<Item = DnfEvent> {
    stream::channel(64, async move |mut output| {
        let result = runner::run_streaming_command(
            search_spec(&query),
            &[0, 1],
            logs_enabled,
            &mut output,
            event_log,
            event_log_batch,
        )
        .await
        .map(|(stdout, _)| parse_search_output(&stdout));
        let _ = output.send(DnfEvent::SearchDone(result)).await;
    })
}

fn mutation_stream(
    spec: CommandSpec,
    logs_enabled: bool,
) -> impl Stream<Item = DnfEvent> {
    stream::channel(64, async move |mut output| {
        let result = runner::run_streaming_command(
            spec,
            &[0],
            logs_enabled,
            &mut output,
            event_log,
            event_log_batch,
        )
        .await
        .map(|_| ());
        let _ = output.send(DnfEvent::OperationFinished(result)).await;
        emit_installed(logs_enabled, &mut output).await;
    })
}

/// Installs a DNF5 package, then refreshes installed packages.
pub fn stream_install(
    pkg_name: String,
    password: String,
    logs_enabled: bool,
) -> impl Stream<Item = DnfEvent> {
    mutation_stream(install_spec(password, &pkg_name), logs_enabled)
}

/// Removes a DNF5 package, then refreshes installed packages.
pub fn stream_remove(
    pkg_name: String,
    password: String,
    logs_enabled: bool,
) -> impl Stream<Item = DnfEvent> {
    mutation_stream(remove_spec(password, &pkg_name), logs_enabled)
}

/// Reinstalls a DNF5 package, then refreshes installed packages.
pub fn stream_reinstall(
    pkg_name: String,
    password: String,
    logs_enabled: bool,
) -> impl Stream<Item = DnfEvent> {
    mutation_stream(reinstall_spec(password, &pkg_name), logs_enabled)
}

/// Autoremoves unused DNF5 packages, then refreshes installed packages.
pub fn stream_autoremove(password: String, logs_enabled: bool) -> impl Stream<Item = DnfEvent> {
    mutation_stream(autoremove_spec(password), logs_enabled)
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
    fn parses_dnf5_repoquery_installed_output() {
        let sample = "vim-enhanced\tx86_64\t2:9.1.794-1.fc41\tfedora\n\
                      kernel-core\tx86_64\t6.11.5-300.fc41\tupdates\n";
        let parsed = parse_installed_packages(sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed[0],
            DnfPackage {
                name: "vim-enhanced".to_string(),
                arch: "x86_64".to_string(),
                version: "2:9.1.794-1.fc41".to_string(),
                repo: "fedora".to_string(),
            }
        );
        assert_eq!(parsed[1].name, "kernel-core");
        assert_eq!(parsed[1].repo, "updates");
    }

    #[test]
    fn parses_dnf5_search_output() {
        let sample = "Updating and loading repositories:\n\
                      Repositories loaded.\n\
                      ==== Name Exactly Matched: vim ====\n\
                      vim.x86_64 : The VIM editor\n\
                      vim-enhanced.x86_64 : A version of the VIM editor with enhancements\n";
        let parsed = parse_search_output(sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed[0],
            DnfSearchResult {
                name: "vim".to_string(),
                arch: "x86_64".to_string(),
                summary: "The VIM editor".to_string(),
            }
        );
        assert_eq!(parsed[1].name, "vim-enhanced");
        assert_eq!(parsed[1].arch, "x86_64");
        assert_eq!(
            parsed[1].summary,
            "A version of the VIM editor with enhancements"
        );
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
