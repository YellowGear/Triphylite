use iced::futures::channel::mpsc::Sender;
use iced::futures::{SinkExt, Stream};
use iced::stream;

use crate::core::runner::{self, CommandSpec, LogEntry, LogStream};
use crate::services::models::DnfRepo;

/// Returns the `CommandSpec` for listing all DNF5 repositories as JSON.
pub fn dnf_repos_json_spec() -> CommandSpec {
    CommandSpec::new("dnf5", ["repo", "list", "--all", "--json"])
        .with_env("DNF5_FORCE_INTERACTIVE", "0")
}

/// Returns the fallback `CommandSpec` for listing DNF5 repositories as text.
pub fn dnf_repos_text_spec() -> CommandSpec {
    CommandSpec::new("dnf5", ["repo", "list", "--all"])
        .with_env("DNF5_FORCE_INTERACTIVE", "0")
}

/// Returns the `CommandSpec` for enabling or disabling a DNF5 repo via `sudo -S`.
pub fn toggle_repo_spec(password: impl Into<String>, repo_id: &str, enabled: bool) -> CommandSpec {
    CommandSpec::new(
        "sudo",
        [
            "-S",
            "-p",
            "",
            "dnf5",
            "config-manager",
            "setopt",
            &format!("{repo_id}.enabled={}", if enabled { 1 } else { 0 }),
        ],
    )
    .with_env("DNF5_FORCE_INTERACTIVE", "0")
    .with_secret(password)
}

/// Returns the `CommandSpec` for enabling a Copr project via `sudo -S`.
pub fn copr_enable_spec(password: impl Into<String>, project: &str) -> CommandSpec {
    CommandSpec::new(
        "sudo",
        ["-S", "-p", "", "dnf5", "copr", "enable", "-y", project],
    )
    .with_env("DNF5_FORCE_INTERACTIVE", "0")
    .with_secret(password)
}

/// Returns the `CommandSpec` for removing a Copr project via `sudo -S`.
pub fn copr_remove_spec(password: impl Into<String>, project: &str) -> CommandSpec {
    CommandSpec::new(
        "sudo",
        ["-S", "-p", "", "dnf5", "copr", "remove", "-y", project],
    )
    .with_env("DNF5_FORCE_INTERACTIVE", "0")
    .with_secret(password)
}

/// Extracts `owner/project` from a Copr repo ID such as
/// `copr:copr.fedorainfracloud.org:owner:project`.
pub fn extract_copr_repo(id: &str) -> Option<String> {
    let rest = id.trim().strip_prefix("copr:")?;
    let parts: Vec<&str> = rest.split(':').filter(|p| !p.is_empty()).collect();
    let start = usize::from(parts.first().is_some_and(|p| p.contains('.')));
    if parts.len() < start + 2 {
        return None;
    }
    Some(format!("{}/{}", parts[start], parts[start + 1]))
}

/// Validates a Copr `owner/project` identifier and returns its normalized form.
pub fn validate_copr_project(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    let mut parts = trimmed.split('/');
    let owner = parts.next().unwrap_or("").trim();
    let project = parts.next().unwrap_or("").trim();
    if parts.next().is_some() {
        return Err("Copr repo must be in owner/project format (e.g. atim/neovim).".to_string());
    }
    if owner.is_empty() || project.is_empty() {
        return Err("Copr repo must be in owner/project format (e.g. atim/neovim).".to_string());
    }
    let valid_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@' | '+');
    if !owner.chars().all(valid_char) || !project.chars().all(valid_char) {
        return Err("Copr owner/project contains invalid characters.".to_string());
    }
    Ok(format!("{owner}/{project}"))
}

fn value_string(item: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| item.get(*key))
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
}

fn value_enabled(item: &serde_json::Value) -> bool {
    match item.get("enabled") {
        Some(serde_json::Value::Bool(value)) => *value,
        Some(serde_json::Value::Number(value)) => value.as_i64().unwrap_or(0) != 0,
        Some(serde_json::Value::String(value)) => {
            matches!(value.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes")
        }
        _ => true,
    }
}

/// Parses JSON produced by `dnf5 repo list --all --json`.
pub fn parse_dnf_repos_json(output: &str) -> Result<Vec<DnfRepo>, String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let json_slice = match (trimmed.find(['[', '{']), trimmed.rfind([']', '}'])) {
        (Some(start), Some(end)) if start <= end => &trimmed[start..=end],
        _ => trimmed,
    };

    let value: serde_json::Value =
        serde_json::from_str(json_slice).map_err(|err| format!("Invalid dnf5 repo JSON: {err}"))?;

    let items: Vec<&serde_json::Value> = match &value {
        serde_json::Value::Array(items) => items.iter().collect(),
        serde_json::Value::Object(map) => {
            let array = map
                .get("repos")
                .or_else(|| map.get("repositories"))
                .or_else(|| map.get("data"))
                .and_then(serde_json::Value::as_array)
                .ok_or_else(|| "Expected a repo array in dnf5 repo JSON".to_string())?;
            array.iter().collect()
        }
        _ => return Err("Expected a JSON array or object from dnf5 repo list".to_string()),
    };

    let mut repos = Vec::new();
    for item in items {
        let Some(id) = value_string(item, &["id", "repo_id", "repoid"]) else {
            continue;
        };
        if id.is_empty() {
            continue;
        }
        let name = value_string(item, &["name", "repo_name"])
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| id.clone());
        repos.push(DnfRepo {
            id,
            name,
            enabled: value_enabled(item),
        });
    }
    Ok(repos)
}

fn split_repo_line(line: &str) -> Option<(String, String)> {
    if let Some((id, rest)) = line.split_once('\t') {
        let id = id.trim();
        let rest = rest.trim();
        if !id.is_empty() && !rest.is_empty() {
            return Some((id.to_string(), rest.to_string()));
        }
    }

    let mut column_start = None;
    let bytes = line.as_bytes();
    for i in 0..bytes.len().saturating_sub(1) {
        if bytes[i] == b' ' && bytes[i + 1] == b' ' {
            column_start = Some(i);
            break;
        }
    }
    if let Some(idx) = column_start {
        let id = line[..idx].trim();
        let rest = line[idx..].trim();
        if !id.is_empty() && !rest.is_empty() {
            return Some((id.to_string(), rest.to_string()));
        }
    }

    let mut parts = line.split_whitespace();
    let id = parts.next()?;
    let rest: Vec<&str> = parts.collect();
    if id.is_empty() || rest.is_empty() {
        return None;
    }
    Some((id.to_string(), rest.join(" ")))
}

/// Fallback plain-text parser for `dnf5 repo list --all`.
pub fn parse_dnf_repos_text(output: &str) -> Vec<DnfRepo> {
    let mut repos = Vec::new();
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('-') {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("repo id")
            || lower.starts_with("repository id")
            || lower.ends_with("repositories:")
            || lower.starts_with("updating and loading")
            || lower.starts_with("repositories loaded")
        {
            continue;
        }
        let Some((id, rest)) = split_repo_line(line) else {
            continue;
        };
        if id.eq_ignore_ascii_case("repo") || id.ends_with(':') {
            continue;
        }
        let enabled = !rest.to_ascii_lowercase().contains("disabled");
        let name = rest.replace("(disabled)", "").trim().to_string();
        repos.push(DnfRepo { id, name, enabled });
    }
    repos
}

/// Parses `dnf5 repo list --all` output, preferring JSON and falling back to text.
pub fn parse_dnf_repos(output: &str) -> Vec<DnfRepo> {
    if let Ok(repos) = parse_dnf_repos_json(output) {
        return repos;
    }
    parse_dnf_repos_text(output)
}

/// Structured events emitted by DNF repository management streams.
#[derive(Debug, Clone)]
pub enum ReposEvent {
    Log {
        stream: LogStream,
        text: String,
    },
    LogBatch(Vec<LogEntry>),
    DnfReposLoaded(Result<Vec<DnfRepo>, String>),
    OperationFinished(Result<(), String>),
}

fn event_log(stream: LogStream, text: String) -> ReposEvent {
    ReposEvent::Log { stream, text }
}

fn event_log_batch(entries: Vec<LogEntry>) -> ReposEvent {
    ReposEvent::LogBatch(entries)
}

async fn emit_dnf_repos(logs_enabled: bool, output: &mut Sender<ReposEvent>) {
    let mut result = runner::run_streaming_command(
        dnf_repos_json_spec(),
        &[0],
        logs_enabled,
        output,
        event_log,
        event_log_batch,
    )
    .await
    .map(|(stdout, _)| parse_dnf_repos(&stdout));

    if result.is_err() {
        // Older dnf5 builds may not support `--json`; fall back to plain text.
        result = runner::run_streaming_command(
            dnf_repos_text_spec(),
            &[0],
            logs_enabled,
            output,
            event_log,
            event_log_batch,
        )
        .await
        .map(|(stdout, _)| parse_dnf_repos_text(&stdout));
    }

    let _ = output.send(ReposEvent::DnfReposLoaded(result)).await;
}

/// Lists all DNF5 repositories and emits [`ReposEvent::DnfReposLoaded`].
pub fn stream_dnf_repos(logs_enabled: bool) -> impl Stream<Item = ReposEvent> {
    stream::channel(64, async move |mut output| {
        emit_dnf_repos(logs_enabled, &mut output).await;
    })
}

fn mutation_stream(spec: CommandSpec, logs_enabled: bool) -> impl Stream<Item = ReposEvent> {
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
        let _ = output.send(ReposEvent::OperationFinished(result)).await;
        emit_dnf_repos(logs_enabled, &mut output).await;
    })
}

/// Enables or disables a DNF5 repo, then refreshes the repo list.
pub fn stream_toggle_repo(
    repo_id: String,
    enabled: bool,
    password: String,
    logs_enabled: bool,
) -> impl Stream<Item = ReposEvent> {
    mutation_stream(
        toggle_repo_spec(password, &repo_id, enabled),
        logs_enabled,
    )
}

/// Enables a Copr repository, then refreshes the DNF repo list.
pub fn stream_copr_enable(
    project_input: String,
    password: String,
    logs_enabled: bool,
) -> impl Stream<Item = ReposEvent> {
    stream::channel(64, async move |mut output| {
        let project = match validate_copr_project(&project_input) {
            Ok(project) => project,
            Err(err) => {
                let _ = output
                    .send(ReposEvent::OperationFinished(Err(err)))
                    .await;
                return;
            }
        };
        let result = runner::run_streaming_command(
            copr_enable_spec(password, &project),
            &[0],
            logs_enabled,
            &mut output,
            event_log,
            event_log_batch,
        )
        .await
        .map(|_| ());
        let _ = output.send(ReposEvent::OperationFinished(result)).await;
        emit_dnf_repos(logs_enabled, &mut output).await;
    })
}

/// Removes a Copr repository (accepting a repo ID or `owner/project`), then refreshes repos.
pub fn stream_copr_remove(
    repo_id_or_project: String,
    password: String,
    logs_enabled: bool,
) -> impl Stream<Item = ReposEvent> {
    stream::channel(64, async move |mut output| {
        let project = match extract_copr_repo(&repo_id_or_project) {
            Some(project) => project,
            None => match validate_copr_project(&repo_id_or_project) {
                Ok(project) => project,
                Err(err) => {
                    let _ = output
                        .send(ReposEvent::OperationFinished(Err(err)))
                        .await;
                    return;
                }
            },
        };
        let result = runner::run_streaming_command(
            copr_remove_spec(password, &project),
            &[0],
            logs_enabled,
            &mut output,
            event_log,
            event_log_batch,
        )
        .await
        .map(|_| ());
        let _ = output.send(ReposEvent::OperationFinished(result)).await;
        emit_dnf_repos(logs_enabled, &mut output).await;
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dnf5_repo_list_json() {
        let sample = r#"[
  {"id": "fedora", "name": "Fedora 41 - x86_64", "enabled": true},
  {"id": "updates-testing", "name": "Fedora 41 - x86_64 - Test Updates", "enabled": false}
]"#;
        let parsed = parse_dnf_repos_json(sample).expect("valid json");
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed[0],
            DnfRepo {
                id: "fedora".to_string(),
                name: "Fedora 41 - x86_64".to_string(),
                enabled: true,
            }
        );
        assert_eq!(parsed[1].id, "updates-testing");
        assert!(!parsed[1].enabled);
    }

    #[test]
    fn parses_dnf5_repo_list_plain_text_fallback() {
        let sample = "repo id                     repo name\n\
                      fedora                      Fedora 41 - x86_64\n\
                      copr:copr.fedorainfracloud.org:atim:neovim  Copr repo for neovim (disabled)\n";
        let parsed = parse_dnf_repos_text(sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].id, "fedora");
        assert_eq!(parsed[0].name, "Fedora 41 - x86_64");
        assert!(parsed[0].enabled);
        assert_eq!(parsed[1].id, "copr:copr.fedorainfracloud.org:atim:neovim");
        assert_eq!(parsed[1].name, "Copr repo for neovim");
        assert!(!parsed[1].enabled);
    }

    #[test]
    fn extracts_copr_owner_project_from_repo_id() {
        assert_eq!(
            extract_copr_repo("copr:copr.fedorainfracloud.org:atim:neovim"),
            Some("atim/neovim".to_string())
        );
        assert_eq!(
            extract_copr_repo("copr:copr.fedorainfracloud.org:fedora:foo"),
            Some("fedora/foo".to_string())
        );
        assert_eq!(extract_copr_repo("fedora"), None);
    }

    #[test]
    fn validates_copr_owner_project_format() {
        assert_eq!(
            validate_copr_project(" atim/neovim "),
            Ok("atim/neovim".to_string())
        );
        assert!(validate_copr_project("neovim").is_err());
        assert!(validate_copr_project("a/b/c").is_err());
        assert!(validate_copr_project("/neovim").is_err());
        assert!(validate_copr_project("owner/").is_err());
        assert!(validate_copr_project("own er/project").is_err());
    }
}
