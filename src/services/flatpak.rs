use std::process::Stdio;
use std::time::Duration;

use iced::futures::channel::mpsc::Sender;
use iced::futures::{SinkExt, Stream};
use iced::stream;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use crate::core::runner::{CommandSpec, LogEntry, LogStream};
use crate::services::models::{
    FlatpakFilter, FlatpakRemote, FlatpakSearchResult, InstalledFlatpak, PendingUpdate,
    UpdateSource,
};

const LOG_BATCH_LINES: usize = 25;
const LOG_BATCH_DELAY: Duration = Duration::from_millis(80);

/// Structured events emitted by Flatpak management streams.
#[derive(Debug, Clone)]
pub enum FlatpakEvent {
    Log {
        stream: LogStream,
        text: String,
    },
    LogBatch(Vec<LogEntry>),
    InstalledLoaded {
        filter: FlatpakFilter,
        result: Result<Vec<InstalledFlatpak>, String>,
    },
    SearchDone(Result<Vec<FlatpakSearchResult>, String>),
    OperationFinished(Result<(), String>),
    RemotesLoaded(Result<Vec<FlatpakRemote>, String>),
    RemoteOperationFinished(Result<(), String>),
}

/// Returns the `CommandSpec` for checking Flatpak updates (unprivileged).
pub fn check_updates_spec() -> CommandSpec {
    CommandSpec::new(
        "flatpak",
        [
            "remote-ls",
            "--updates",
            "--columns=name,application,version,branch,origin",
        ],
    )
}

/// Returns the `CommandSpec` for applying Flatpak updates (unprivileged).
pub fn update_spec() -> CommandSpec {
    CommandSpec::new("flatpak", ["update", "-y"])
}

/// Returns the `CommandSpec` for listing installed Flatpak apps or runtimes.
pub fn list_installed_spec(filter: FlatpakFilter) -> CommandSpec {
    let scope = match filter {
        FlatpakFilter::Apps => "--app",
        FlatpakFilter::Runtimes => "--runtime",
    };
    CommandSpec::new(
        "flatpak",
        [
            "list",
            scope,
            "--columns=name,application,version,origin,size",
        ],
    )
}

/// Returns the `CommandSpec` for searching configured Flatpak remotes.
pub fn search_spec(query: &str) -> CommandSpec {
    CommandSpec::new(
        "flatpak",
        [
            "search",
            "--columns=name,description,application,version,branch,remotes",
            query,
        ],
    )
}

fn primary_remote(remotes: &str) -> &str {
    remotes
        .split(',')
        .map(str::trim)
        .find(|remote| !remote.is_empty())
        .unwrap_or("flathub")
}

fn remote_listed_and_enabled(output: &str, remote: &str) -> bool {
    output.lines().any(|line| {
        let mut cols = line.split('\t').map(str::trim);
        let name = cols.next().unwrap_or("");
        let options = cols.next().unwrap_or("");
        name == remote && !options.split(',').any(|opt| opt.trim() == "disabled")
    })
}

/// Finds the installation (`--system` or `--user`) that provides an enabled
/// remote named `remote`, preferring the system installation.
///
/// Flatpak refuses to resolve a remote by name when it exists in more than one
/// installation (a common setup when Flathub was added for both system and
/// user), so install commands must pass an explicit installation flag.
async fn resolve_remote_installation(remote: &str) -> Result<&'static str, String> {
    for flag in ["--system", "--user"] {
        let output = Command::new("flatpak")
            .args([flag, "remotes", "--show-disabled", "--columns=name,options"])
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|err| format!("Failed to run flatpak: {err}"))?;
        if output.status.success()
            && remote_listed_and_enabled(&String::from_utf8_lossy(&output.stdout), remote)
        {
            return Ok(flag);
        }
    }
    Err(format!(
        "Flatpak remote `{remote}` is not configured or is disabled. Add or enable it in the Repositories tab."
    ))
}

/// Returns the `CommandSpec` for installing a Flatpak from the first available remote.
pub fn install_spec(app_id: &str, remotes: &str, installation: Option<&str>) -> CommandSpec {
    let remote = primary_remote(remotes);
    let mut args = vec!["install".to_string(), "-y".to_string()];
    if let Some(flag) = installation {
        args.push(flag.to_string());
    }
    args.push(remote.to_string());
    args.push(app_id.to_string());
    CommandSpec::new("flatpak", args)
}

async fn resolve_install_spec(app_id: &str, remotes: &str) -> Result<CommandSpec, String> {
    let remote = primary_remote(remotes);
    let installation = resolve_remote_installation(remote).await?;
    Ok(install_spec(app_id, remotes, Some(installation)))
}

/// Returns the `CommandSpec` for uninstalling a Flatpak.
pub fn uninstall_spec(app_id: &str) -> CommandSpec {
    CommandSpec::new("flatpak", ["uninstall", "-y", app_id])
}

/// Returns the `CommandSpec` for reinstalling a Flatpak from its origin.
pub fn reinstall_spec(app_id: &str, origin: &str, installation: Option<&str>) -> CommandSpec {
    let mut args = vec![
        "install".to_string(),
        "--reinstall".to_string(),
        "-y".to_string(),
    ];
    if let Some(flag) = installation {
        args.push(flag.to_string());
    }
    let origin = origin.trim();
    if !origin.is_empty() {
        args.push(origin.to_string());
    }
    args.push(app_id.to_string());
    CommandSpec::new("flatpak", args)
}

async fn resolve_reinstall_spec(app_id: &str, origin: &str) -> Result<CommandSpec, String> {
    let origin = origin.trim();
    if origin.is_empty() {
        return Ok(reinstall_spec(app_id, origin, None));
    }
    let remote = primary_remote(origin);
    let installation = resolve_remote_installation(remote).await?;
    Ok(reinstall_spec(app_id, origin, Some(installation)))
}

/// Returns the `CommandSpec` for removing unused Flatpak runtimes.
pub fn uninstall_unused_spec() -> CommandSpec {
    CommandSpec::new("flatpak", ["uninstall", "--unused", "-y"])
}

/// Returns the `CommandSpec` for listing configured Flatpak remotes (including disabled).
pub fn list_remotes_spec() -> CommandSpec {
    CommandSpec::new(
        "flatpak",
        [
            "remotes",
            "--show-disabled",
            "--columns=name,title,url,options",
        ],
    )
}

/// Returns the `CommandSpec` for adding the Flathub remote.
pub fn add_flathub_spec() -> CommandSpec {
    CommandSpec::new(
        "flatpak",
        [
            "remote-add",
            "--if-not-exists",
            "flathub",
            "https://dl.flathub.org/repo/flathub.flatpakrepo",
        ],
    )
}

/// Returns the `CommandSpec` for adding the Flathub Beta remote.
pub fn add_flathub_beta_spec() -> CommandSpec {
    CommandSpec::new(
        "flatpak",
        [
            "remote-add",
            "--if-not-exists",
            "flathub-beta",
            "https://flathub.org/beta-repo/flathub-beta.flatpakrepo",
        ],
    )
}

/// Returns the `CommandSpec` for enabling or disabling a Flatpak remote.
pub fn toggle_remote_spec(name: &str, enabled: bool) -> CommandSpec {
    CommandSpec::new(
        "flatpak",
        [
            "remote-modify",
            if enabled { "--enable" } else { "--disable" },
            name,
        ],
    )
}

/// Returns the `CommandSpec` for deleting a Flatpak remote.
pub fn delete_remote_spec(name: &str) -> CommandSpec {
    CommandSpec::new("flatpak", ["remote-delete", "--force", name])
}

/// Parses the stdout of `flatpak remote-ls --updates --columns=name,application,version,branch,origin`.
pub fn parse_flatpak_updates(output: &str) -> Vec<PendingUpdate> {
    let mut updates = Vec::new();

    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        let cols: Vec<&str> = line.split('\t').map(str::trim).collect();
        if cols.len() >= 5 {
            let name = cols[0];
            let app_id = cols[1];
            let version = if cols[2].is_empty() { cols[3] } else { cols[2] };
            let origin = cols[4];

            if name.eq_ignore_ascii_case("Name") && app_id.eq_ignore_ascii_case("Application ID") {
                continue;
            }

            updates.push(PendingUpdate {
                name: name.to_string(),
                id: app_id.to_string(),
                version: version.to_string(),
                repo_or_origin: origin.to_string(),
                source: UpdateSource::Flatpak,
            });
        } else if cols.len() >= 2 {
            // Fallback for minimal tab-separated output
            let name = cols[0];
            let app_id = cols[1];
            let version = cols.get(2).copied().unwrap_or("");
            let origin = cols.last().copied().unwrap_or("flathub");
            updates.push(PendingUpdate {
                name: name.to_string(),
                id: app_id.to_string(),
                version: version.to_string(),
                repo_or_origin: origin.to_string(),
                source: UpdateSource::Flatpak,
            });
        }
    }

    updates
}

/// Parses the stdout of `flatpak list --app|--runtime --columns=name,application,version,origin,size`.
pub fn parse_installed_flatpaks(output: &str, is_runtime: bool) -> Vec<InstalledFlatpak> {
    let mut installed = Vec::new();

    for raw_line in output.lines() {
        if raw_line.trim().is_empty() {
            continue;
        }

        let cols: Vec<&str> = raw_line.split('\t').map(str::trim).collect();
        let name = cols.first().copied().unwrap_or("");
        let app_id = cols.get(1).copied().unwrap_or("");

        if app_id.is_empty() {
            continue;
        }
        if name.eq_ignore_ascii_case("Name")
            && (app_id.eq_ignore_ascii_case("Application ID")
                || app_id.eq_ignore_ascii_case("Application"))
        {
            continue;
        }

        installed.push(InstalledFlatpak {
            name: if name.is_empty() {
                app_id.to_string()
            } else {
                name.to_string()
            },
            app_id: app_id.to_string(),
            version: cols.get(2).copied().unwrap_or("").to_string(),
            origin: cols.get(3).copied().unwrap_or("").to_string(),
            size: cols.get(4).copied().unwrap_or("").to_string(),
            is_runtime,
        });
    }

    installed
}

/// Parses the stdout of
/// `flatpak search --columns=name,description,application,version,branch,remotes <query>`.
pub fn parse_search_results(output: &str) -> Vec<FlatpakSearchResult> {
    let trimmed = output.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("No matches found") {
        return Vec::new();
    }

    let mut results = Vec::new();
    for raw_line in output.lines() {
        if raw_line.trim().is_empty() {
            continue;
        }
        if !raw_line.contains('\t')
            && raw_line
                .to_ascii_lowercase()
                .contains("no matches found")
        {
            continue;
        }

        let cols: Vec<&str> = raw_line.split('\t').map(str::trim).collect();
        if cols.len() < 3 {
            continue;
        }

        let name = cols[0];
        let description = cols.get(1).copied().unwrap_or("");
        let app_id = cols[2];
        if app_id.is_empty() {
            continue;
        }
        if name.eq_ignore_ascii_case("Name")
            && description.eq_ignore_ascii_case("Description")
            && (app_id.eq_ignore_ascii_case("Application ID")
                || app_id.eq_ignore_ascii_case("Application"))
        {
            continue;
        }

        results.push(FlatpakSearchResult {
            name: name.to_string(),
            description: description.to_string(),
            app_id: app_id.to_string(),
            version: cols.get(3).copied().unwrap_or("").to_string(),
            branch: cols.get(4).copied().unwrap_or("").to_string(),
            remotes: cols.get(5).copied().unwrap_or("").to_string(),
        });
    }

    results
}

/// Parses `flatpak remotes --show-disabled --columns=name,title,url,options`.
///
/// A remote is considered enabled when its options do not contain `disabled`.
pub fn parse_flatpak_remotes(output: &str) -> Vec<FlatpakRemote> {
    let mut remotes = Vec::new();
    for raw_line in output.lines() {
        if raw_line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = raw_line.split('\t').map(str::trim).collect();
        let name = cols.first().copied().unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let title = cols.get(1).copied().unwrap_or("");
        if name.eq_ignore_ascii_case("Name")
            && (title.eq_ignore_ascii_case("Title") || title.is_empty())
        {
            continue;
        }
        let options = cols.get(3).copied().unwrap_or("").to_string();
        let enabled = !options.contains("disabled");
        remotes.push(FlatpakRemote {
            name: name.to_string(),
            title: if title.is_empty() {
                name.to_string()
            } else {
                title.to_string()
            },
            url: cols.get(2).copied().unwrap_or("").to_string(),
            options,
            enabled,
        });
    }
    remotes
}

async fn flush_log_batch(output: &mut Sender<FlatpakEvent>, batch: &mut Vec<LogEntry>) {
    if batch.is_empty() {
        return;
    }
    let entries = std::mem::take(batch);
    let _ = output.send(FlatpakEvent::LogBatch(entries)).await;
}

async fn run_command_streaming(
    spec: CommandSpec,
    logs_enabled: bool,
    output: &mut Sender<FlatpakEvent>,
) -> Result<(String, i32), String> {
    let display = spec.display_line();
    if logs_enabled {
        let _ = output
            .send(FlatpakEvent::Log {
                stream: LogStream::Command,
                text: format!("$ {display}"),
            })
            .await;
    }

    let has_secret = spec.stdin_secret.is_some();
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args)
        .envs(spec.envs.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(if has_secret {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .map_err(|err| format!("Failed to run `{display}`: {err}"))?;

    if let Some(secret) = spec.stdin_secret
        && let Some(mut stdin) = child.stdin.take()
    {
        let mut payload = secret.into_bytes();
        payload.push(b'\n');
        let _ = stdin.write_all(&payload).await;
        let _ = stdin.flush().await;
        let _ = stdin.shutdown().await;
        drop(stdin);
        payload.fill(0);
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let mut stdout_lines = stdout.map(|s| BufReader::new(s).lines());
    let mut stderr_lines = stderr.map(|s| BufReader::new(s).lines());
    let mut collected_stdout = String::new();
    let mut collected_stderr = String::new();
    let mut batch: Vec<LogEntry> = Vec::new();
    let mut last_flush = tokio::time::Instant::now();

    while stdout_lines.is_some() || stderr_lines.is_some() {
        let deadline = last_flush + LOG_BATCH_DELAY;
        tokio::select! {
            line = async {
                match stdout_lines.as_mut() {
                    Some(reader) => reader.next_line().await,
                    None => std::future::pending().await,
                }
            } => {
                match line {
                    Ok(Some(text)) => {
                        collected_stdout.push_str(&text);
                        collected_stdout.push('\n');
                        if logs_enabled {
                            batch.push(LogEntry { stream: LogStream::Stdout, text });
                            if batch.len() >= LOG_BATCH_LINES {
                                flush_log_batch(output, &mut batch).await;
                                last_flush = tokio::time::Instant::now();
                            }
                        }
                    }
                    Ok(None) => stdout_lines = None,
                    Err(err) => {
                        if logs_enabled {
                            batch.push(LogEntry {
                                stream: LogStream::Stderr,
                                text: format!("stdout read error: {err}"),
                            });
                            if batch.len() >= LOG_BATCH_LINES {
                                flush_log_batch(output, &mut batch).await;
                                last_flush = tokio::time::Instant::now();
                            }
                        }
                        stdout_lines = None;
                    }
                }
            }
            line = async {
                match stderr_lines.as_mut() {
                    Some(reader) => reader.next_line().await,
                    None => std::future::pending().await,
                }
            } => {
                match line {
                    Ok(Some(text)) => {
                        collected_stderr.push_str(&text);
                        collected_stderr.push('\n');
                        if logs_enabled {
                            batch.push(LogEntry { stream: LogStream::Stderr, text });
                            if batch.len() >= LOG_BATCH_LINES {
                                flush_log_batch(output, &mut batch).await;
                                last_flush = tokio::time::Instant::now();
                            }
                        }
                    }
                    Ok(None) => stderr_lines = None,
                    Err(err) => {
                        if logs_enabled {
                            batch.push(LogEntry {
                                stream: LogStream::Stderr,
                                text: format!("stderr read error: {err}"),
                            });
                            if batch.len() >= LOG_BATCH_LINES {
                                flush_log_batch(output, &mut batch).await;
                                last_flush = tokio::time::Instant::now();
                            }
                        }
                        stderr_lines = None;
                    }
                }
            }
            _ = tokio::time::sleep_until(deadline), if logs_enabled && !batch.is_empty() => {
                flush_log_batch(output, &mut batch).await;
                last_flush = tokio::time::Instant::now();
            }
        }
    }

    if logs_enabled {
        flush_log_batch(output, &mut batch).await;
    }

    let status = child
        .wait()
        .await
        .map_err(|err| format!("Failed waiting on `{display}`: {err}"))?;
    let code = status.code().unwrap_or(-1);

    if code == 0 {
        if logs_enabled {
            let _ = output
                .send(FlatpakEvent::Log {
                    stream: LogStream::Success,
                    text: format!("Finished `{display}` (exit {code})"),
                })
                .await;
        }
        Ok((collected_stdout, code))
    } else {
        let detail = collected_stderr.trim();
        let msg = if detail.is_empty() {
            format!("Exited `{display}` (exit {code})")
        } else {
            format!("Exited `{display}` (exit {code}): {detail}")
        };
        if logs_enabled {
            let _ = output
                .send(FlatpakEvent::Log {
                    stream: LogStream::Error,
                    text: msg.clone(),
                })
                .await;
        }
        Err(msg)
    }
}

async fn emit_installed(
    filter: FlatpakFilter,
    logs_enabled: bool,
    output: &mut Sender<FlatpakEvent>,
) {
    match run_command_streaming(list_installed_spec(filter), logs_enabled, output).await {
        Ok((stdout, _)) => {
            let parsed =
                parse_installed_flatpaks(&stdout, filter == FlatpakFilter::Runtimes);
            let _ = output
                .send(FlatpakEvent::InstalledLoaded {
                    filter,
                    result: Ok(parsed),
                })
                .await;
        }
        Err(err) => {
            let _ = output
                .send(FlatpakEvent::InstalledLoaded {
                    filter,
                    result: Err(err),
                })
                .await;
        }
    }
}

/// Lists installed Flatpak apps or runtimes and emits [`FlatpakEvent::InstalledLoaded`].
pub fn stream_installed(
    filter: FlatpakFilter,
    logs_enabled: bool,
) -> impl Stream<Item = FlatpakEvent> {
    stream::channel(64, async move |mut output| {
        emit_installed(filter, logs_enabled, &mut output).await;
    })
}

/// Searches configured remotes and emits [`FlatpakEvent::SearchDone`].
pub fn stream_search(query: String, logs_enabled: bool) -> impl Stream<Item = FlatpakEvent> {
    stream::channel(64, async move |mut output| {
        match run_command_streaming(search_spec(&query), logs_enabled, &mut output).await {
            Ok((stdout, _)) => {
                let parsed = parse_search_results(&stdout);
                let _ = output.send(FlatpakEvent::SearchDone(Ok(parsed))).await;
            }
            Err(err) => {
                if err.to_ascii_lowercase().contains("no matches found") {
                    let _ = output
                        .send(FlatpakEvent::SearchDone(Ok(Vec::new())))
                        .await;
                } else {
                    let _ =
                        output.send(FlatpakEvent::SearchDone(Err(err))).await;
                }
            }
        }
    })
}

async fn run_mutation(
    spec: Result<CommandSpec, String>,
    filter: FlatpakFilter,
    logs_enabled: bool,
    output: &mut Sender<FlatpakEvent>,
) {
    let result = match spec {
        Ok(spec) => run_command_streaming(spec, logs_enabled, output)
            .await
            .map(|_| ()),
        Err(err) => Err(err),
    };
    let _ = output
        .send(FlatpakEvent::OperationFinished(result))
        .await;
    // Always refresh the installed lists after a mutating operation.
    let other = match filter {
        FlatpakFilter::Apps => FlatpakFilter::Runtimes,
        FlatpakFilter::Runtimes => FlatpakFilter::Apps,
    };
    emit_installed(filter, logs_enabled, output).await;
    emit_installed(other, logs_enabled, output).await;
}

fn mutation_stream(
    spec: CommandSpec,
    filter: FlatpakFilter,
    logs_enabled: bool,
) -> impl Stream<Item = FlatpakEvent> {
    stream::channel(64, async move |mut output| {
        run_mutation(Ok(spec), filter, logs_enabled, &mut output).await;
    })
}

/// Installs a Flatpak app, then refreshes the installed list.
pub fn stream_install(
    app_id: String,
    remotes: String,
    filter: FlatpakFilter,
    logs_enabled: bool,
) -> impl Stream<Item = FlatpakEvent> {
    stream::channel(64, async move |mut output| {
        let spec = resolve_install_spec(&app_id, &remotes).await;
        run_mutation(spec, filter, logs_enabled, &mut output).await;
    })
}

/// Uninstalls a Flatpak app, then refreshes the installed list.
pub fn stream_uninstall(
    app_id: String,
    filter: FlatpakFilter,
    logs_enabled: bool,
) -> impl Stream<Item = FlatpakEvent> {
    mutation_stream(uninstall_spec(&app_id), filter, logs_enabled)
}

/// Reinstalls a Flatpak app from its origin, then refreshes the installed list.
pub fn stream_reinstall(
    app_id: String,
    origin: String,
    filter: FlatpakFilter,
    logs_enabled: bool,
) -> impl Stream<Item = FlatpakEvent> {
    stream::channel(64, async move |mut output| {
        let spec = resolve_reinstall_spec(&app_id, &origin).await;
        run_mutation(spec, filter, logs_enabled, &mut output).await;
    })
}

/// Removes unused Flatpak runtimes, then refreshes the installed list.
pub fn stream_uninstall_unused(
    filter: FlatpakFilter,
    logs_enabled: bool,
) -> impl Stream<Item = FlatpakEvent> {
    mutation_stream(uninstall_unused_spec(), filter, logs_enabled)
}

async fn emit_remotes(logs_enabled: bool, output: &mut Sender<FlatpakEvent>) {
    let result = run_command_streaming(list_remotes_spec(), logs_enabled, output)
        .await
        .map(|(stdout, _)| parse_flatpak_remotes(&stdout));
    let _ = output.send(FlatpakEvent::RemotesLoaded(result)).await;
}

/// Lists configured Flatpak remotes and emits [`FlatpakEvent::RemotesLoaded`].
pub fn stream_remotes(logs_enabled: bool) -> impl Stream<Item = FlatpakEvent> {
    stream::channel(64, async move |mut output| {
        emit_remotes(logs_enabled, &mut output).await;
    })
}

fn remote_mutation_stream(spec: CommandSpec, logs_enabled: bool) -> impl Stream<Item = FlatpakEvent> {
    stream::channel(64, async move |mut output| {
        let result = run_command_streaming(spec, logs_enabled, &mut output)
            .await
            .map(|_| ());
        let _ = output
            .send(FlatpakEvent::RemoteOperationFinished(result))
            .await;
        emit_remotes(logs_enabled, &mut output).await;
    })
}

/// Adds the Flathub remote, then refreshes remotes.
pub fn stream_add_flathub(logs_enabled: bool) -> impl Stream<Item = FlatpakEvent> {
    remote_mutation_stream(add_flathub_spec(), logs_enabled)
}

/// Adds the Flathub Beta remote, then refreshes remotes.
pub fn stream_add_flathub_beta(logs_enabled: bool) -> impl Stream<Item = FlatpakEvent> {
    remote_mutation_stream(add_flathub_beta_spec(), logs_enabled)
}

/// Enables or disables a Flatpak remote, then refreshes remotes.
pub fn stream_toggle_remote(
    name: String,
    enabled: bool,
    logs_enabled: bool,
) -> impl Stream<Item = FlatpakEvent> {
    remote_mutation_stream(toggle_remote_spec(&name, enabled), logs_enabled)
}

/// Deletes a Flatpak remote, then refreshes remotes.
pub fn stream_delete_remote(
    name: String,
    logs_enabled: bool,
) -> impl Stream<Item = FlatpakEvent> {
    remote_mutation_stream(delete_remote_spec(&name), logs_enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_flatpak_remote_ls_updates() {
        let sample = "Firefox\torg.mozilla.firefox\t132.0.1\tstable\tflathub\nGNOME Application Platform version 47\torg.gnome.Platform\t\t47\tflathub\n";
        let parsed = parse_flatpak_updates(sample);
        assert_eq!(parsed.len(), 2);

        assert_eq!(parsed[0].name, "Firefox");
        assert_eq!(parsed[0].id, "org.mozilla.firefox");
        assert_eq!(parsed[0].version, "132.0.1");
        assert_eq!(parsed[0].repo_or_origin, "flathub");
        assert_eq!(parsed[0].source, UpdateSource::Flatpak);

        assert_eq!(parsed[1].name, "GNOME Application Platform version 47");
        assert_eq!(parsed[1].id, "org.gnome.Platform");
        assert_eq!(parsed[1].version, "47");
        assert_eq!(parsed[1].repo_or_origin, "flathub");
    }

    #[test]
    fn parses_flatpak_list_installed_with_empty_version() {
        let sample = "Firefox\torg.mozilla.firefox\t132.0.1\tflathub\t250.4 MB\nSome App\tcom.example.SomeApp\t\tflathub\t12.3 MB\n";
        let parsed = parse_installed_flatpaks(sample, false);
        assert_eq!(parsed.len(), 2);

        assert_eq!(
            parsed[0],
            InstalledFlatpak {
                name: "Firefox".to_string(),
                app_id: "org.mozilla.firefox".to_string(),
                version: "132.0.1".to_string(),
                origin: "flathub".to_string(),
                size: "250.4 MB".to_string(),
                is_runtime: false,
            }
        );
        assert_eq!(parsed[1].name, "Some App");
        assert_eq!(parsed[1].app_id, "com.example.SomeApp");
        assert_eq!(parsed[1].version, "");
        assert_eq!(parsed[1].origin, "flathub");
        assert_eq!(parsed[1].size, "12.3 MB");
        assert!(!parsed[1].is_runtime);
    }

    #[test]
    fn parses_flatpak_search_results() {
        let sample = "Firefox\tFast, private web browser\torg.mozilla.firefox\t132.0.1\tstable\tflathub\nGIMP\tGNU Image Manipulation Program\torg.gimp.GIMP\t2.10.38\tstable\tflathub,beta\n";
        let parsed = parse_search_results(sample);
        assert_eq!(parsed.len(), 2);

        assert_eq!(
            parsed[0],
            FlatpakSearchResult {
                name: "Firefox".to_string(),
                description: "Fast, private web browser".to_string(),
                app_id: "org.mozilla.firefox".to_string(),
                version: "132.0.1".to_string(),
                branch: "stable".to_string(),
                remotes: "flathub".to_string(),
            }
        );
        assert_eq!(parsed[1].name, "GIMP");
        assert_eq!(parsed[1].app_id, "org.gimp.GIMP");
        assert_eq!(parsed[1].remotes, "flathub,beta");
    }

    #[test]
    fn parses_flatpak_remotes_with_disabled_state() {
        let sample = "flathub\tFlathub\thttps://dl.flathub.org/repo/\tsystem\n\
                      flathub-beta\tFlathub Beta\thttps://flathub.org/beta-repo/\tsystem,disabled\n";
        let parsed = parse_flatpak_remotes(sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed[0],
            FlatpakRemote {
                name: "flathub".to_string(),
                title: "Flathub".to_string(),
                url: "https://dl.flathub.org/repo/".to_string(),
                options: "system".to_string(),
                enabled: true,
            }
        );
        assert_eq!(parsed[1].name, "flathub-beta");
        assert_eq!(parsed[1].title, "Flathub Beta");
        assert_eq!(parsed[1].options, "system,disabled");
        assert!(!parsed[1].enabled);
    }

    #[test]
    fn handles_no_search_matches() {
        assert!(parse_search_results("No matches found").is_empty());
        assert!(parse_search_results("No matches found\n").is_empty());
        assert!(parse_search_results("").is_empty());
    }

    #[test]
    fn detects_enabled_remote_in_listing() {
        let output = "fedora\toci\nflathub\t\nflathub-beta\tdisabled\n";
        assert!(remote_listed_and_enabled(output, "flathub"));
        assert!(!remote_listed_and_enabled(output, "flathub-beta"));
        assert!(!remote_listed_and_enabled(output, "missing"));
    }

    #[test]
    fn install_spec_includes_explicit_installation() {
        let spec = install_spec("org.mozilla.firefox", "flathub", Some("--system"));
        assert_eq!(
            spec.args,
            ["install", "-y", "--system", "flathub", "org.mozilla.firefox"]
        );

        let spec = install_spec("org.mozilla.firefox", "beta,flathub", Some("--user"));
        assert_eq!(
            spec.args,
            ["install", "-y", "--user", "beta", "org.mozilla.firefox"]
        );
    }

    #[test]
    fn reinstall_spec_includes_explicit_installation() {
        let spec = reinstall_spec("org.mozilla.firefox", "flathub", Some("--system"));
        assert_eq!(
            spec.args,
            ["install", "--reinstall", "-y", "--system", "flathub", "org.mozilla.firefox"]
        );
    }
}
