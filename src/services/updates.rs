use std::process::Stdio;
use std::time::Duration;

use iced::futures::channel::mpsc::Sender;
use iced::futures::{SinkExt, Stream};
use iced::stream;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use crate::core::distro::ToolAvailability;
use crate::core::runner::{CommandSpec, LogEntry, LogStream};
use crate::services::dnf;
use crate::services::flatpak;
use crate::services::fwupd;
use crate::services::models::{PendingUpdate, RebootStatus, UpdateSource};

/// Structured events emitted by the update orchestrator to the UI.
#[derive(Debug, Clone)]
pub enum UpdateEvent {
    Log {
        stream: LogStream,
        text: String,
    },
    LogBatch(Vec<LogEntry>),
    DnfChecked(Result<Vec<PendingUpdate>, String>),
    FlatpakChecked(Result<Vec<PendingUpdate>, String>),
    FwupdChecked(Result<Vec<PendingUpdate>, String>),
    RebootChecked(Result<RebootStatus, String>),
    SectionUpdated {
        source: UpdateSource,
        success: bool,
    },
    /// Emitted when a privileged command fails sudo authentication.
    AuthFailed {
        message: String,
    },
    /// Emitted once by each spawned orchestrator stream when it finishes.
    TaskFinished,
}

const AUTH_FAILURE_MESSAGE: &str = "Incorrect sudo password — please try again.";
const LOG_BATCH_LINES: usize = 25;
const LOG_BATCH_DELAY: Duration = Duration::from_millis(80);

async fn flush_log_batch(output: &mut Sender<UpdateEvent>, batch: &mut Vec<LogEntry>) {
    if batch.is_empty() {
        return;
    }
    let entries = std::mem::take(batch);
    let _ = output.send(UpdateEvent::LogBatch(entries)).await;
}

fn is_sudo_auth_failure(err: &str) -> bool {
    let lower = err.to_lowercase();
    lower.contains("incorrect password")
        || lower.contains("sorry, try again")
        || lower.contains("authentication failure")
        || lower.contains("a password is required")
        || lower.contains("no password was provided")
        || lower.contains("not in the sudoers")
}

async fn run_command_streaming(
    spec: CommandSpec,
    valid_exit_codes: &[i32],
    logs_enabled: bool,
    output: &mut Sender<UpdateEvent>,
) -> Result<(String, i32), String> {
    let display = spec.display_line();
    if logs_enabled {
        let _ = output
            .send(UpdateEvent::Log {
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

    if valid_exit_codes.contains(&code) {
        if logs_enabled {
            let _ = output
                .send(UpdateEvent::Log {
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
                .send(UpdateEvent::Log {
                    stream: LogStream::Error,
                    text: msg.clone(),
                })
                .await;
        }
        Err(msg)
    }
}

async fn run_check_dnf(
    cached: bool,
    logs_enabled: bool,
    output: &mut Sender<UpdateEvent>,
) {
    let spec = if cached {
        dnf::check_upgrade_cached_spec()
    } else {
        dnf::check_upgrade_spec()
    };
    match run_command_streaming(spec, &[0, 1, 100], logs_enabled, output).await {
        Ok((stdout, code)) => {
            if stdout.trim().is_empty() && code != 0 {
                let _ = output
                    .send(UpdateEvent::DnfChecked(Err(format!(
                        "dnf5 check-upgrade exited with code {code} without JSON output"
                    ))))
                    .await;
            } else {
                let parsed = dnf::parse_check_upgrade_json(&stdout);
                let _ = output.send(UpdateEvent::DnfChecked(parsed)).await;
            }
        }
        Err(err) => {
            let _ = output.send(UpdateEvent::DnfChecked(Err(err))).await;
        }
    }
}

async fn run_check_reboot(logs_enabled: bool, output: &mut Sender<UpdateEvent>) {
    match run_command_streaming(
        dnf::needs_restarting_spec(),
        &[0, 1],
        logs_enabled,
        output,
    )
    .await
    {
        Ok((stdout, _code)) => {
            let parsed = dnf::parse_needs_restarting_json(&stdout);
            let _ = output.send(UpdateEvent::RebootChecked(parsed)).await;
        }
        Err(err) => {
            let _ = output.send(UpdateEvent::RebootChecked(Err(err))).await;
        }
    }
}

/// Checks DNF5 updates and emits [`UpdateEvent::DnfChecked`].
pub fn check_dnf(tools: ToolAvailability, logs_enabled: bool) -> impl Stream<Item = UpdateEvent> {
    stream::channel(128, async move |mut output| {
        if tools.has_dnf5() {
            run_check_dnf(false, logs_enabled, &mut output).await;
        }
        let _ = output.send(UpdateEvent::TaskFinished).await;
    })
}

/// Checks whether DNF5 recommends a reboot and emits [`UpdateEvent::RebootChecked`].
pub fn check_reboot(
    tools: ToolAvailability,
    logs_enabled: bool,
) -> impl Stream<Item = UpdateEvent> {
    stream::channel(128, async move |mut output| {
        if tools.has_dnf5() {
            run_check_reboot(logs_enabled, &mut output).await;
        }
        let _ = output.send(UpdateEvent::TaskFinished).await;
    })
}

/// Checks Flatpak updates and emits [`UpdateEvent::FlatpakChecked`].
pub fn check_flatpak(
    tools: ToolAvailability,
    logs_enabled: bool,
) -> impl Stream<Item = UpdateEvent> {
    stream::channel(128, async move |mut output| {
        if tools.flatpak.is_some() {
            match run_command_streaming(
                flatpak::check_updates_spec(),
                &[0],
                logs_enabled,
                &mut output,
            )
            .await
            {
                Ok((stdout, _)) => {
                    let parsed = flatpak::parse_flatpak_updates(&stdout);
                    let _ = output.send(UpdateEvent::FlatpakChecked(Ok(parsed))).await;
                }
                Err(err) => {
                    let _ = output.send(UpdateEvent::FlatpakChecked(Err(err))).await;
                }
            }
        }
        let _ = output.send(UpdateEvent::TaskFinished).await;
    })
}

/// Checks firmware updates and emits [`UpdateEvent::FwupdChecked`].
pub fn check_fwupd(
    tools: ToolAvailability,
    logs_enabled: bool,
) -> impl Stream<Item = UpdateEvent> {
    stream::channel(128, async move |mut output| {
        if tools.fwupdmgr.is_some() {
            match run_command_streaming(
                fwupd::check_updates_spec(),
                &[0, 2],
                logs_enabled,
                &mut output,
            )
            .await
            {
                Ok((stdout, code)) => {
                    if code == 2 {
                        let _ = output.send(UpdateEvent::FwupdChecked(Ok(Vec::new()))).await;
                    } else {
                        let parsed = fwupd::parse_fwupd_updates_json(&stdout);
                        let _ = output.send(UpdateEvent::FwupdChecked(parsed)).await;
                    }
                }
                Err(err) => {
                    let _ = output.send(UpdateEvent::FwupdChecked(Err(err))).await;
                }
            }
        }
        let _ = output.send(UpdateEvent::TaskFinished).await;
    })
}

/// Applies updates for a single section, then checks `dnf5 needs-restarting` if DNF5 was updated.
/// DNF and Firmware require `sudo_password`; Flatpak runs unprivileged.
pub fn update_section(
    source: UpdateSource,
    tools: ToolAvailability,
    sudo_password: Option<String>,
    logs_enabled: bool,
) -> impl Stream<Item = UpdateEvent> {
    stream::channel(128, async move |mut output| {
        let spec = match source {
            UpdateSource::Dnf => dnf::upgrade_spec(sudo_password.unwrap_or_default()),
            UpdateSource::Flatpak => flatpak::update_spec(),
            UpdateSource::Firmware => fwupd::update_spec(sudo_password.unwrap_or_default()),
        };

        let is_privileged = matches!(source, UpdateSource::Dnf | UpdateSource::Firmware);
        let (success, auth_failed) =
            match run_command_streaming(spec, &[0], logs_enabled, &mut output).await {
                Ok(_) => (true, false),
                Err(err) => {
                    let auth_failed = is_privileged && is_sudo_auth_failure(&err);
                    if auth_failed {
                        let _ = output
                            .send(UpdateEvent::AuthFailed {
                                message: AUTH_FAILURE_MESSAGE.to_string(),
                            })
                            .await;
                    }
                    (false, auth_failed)
                }
            };
        let _ = output
            .send(UpdateEvent::SectionUpdated { source, success })
            .await;

        if source == UpdateSource::Dnf && tools.has_dnf5() && !auth_failed {
            if success {
                run_check_dnf(true, logs_enabled, &mut output).await;
            }
            run_check_reboot(logs_enabled, &mut output).await;
        }

        let _ = output.send(UpdateEvent::TaskFinished).await;
    })
}

/// Coordinates **Update All**:
/// - Runs unprivileged `flatpak update -y` directly (never under `sudo`).
/// - Batches privileged upgrades (`dnf5 upgrade -y` and `fwupdmgr update -y --no-reboot-check`)
///   into a single `sudo -S -p "" sh -c "..."` call so the password is only needed once.
/// - Automatically runs `dnf5 needs-restarting --json` afterwards if `dnf5` is present.
pub fn update_all(
    tools: ToolAvailability,
    run_dnf: bool,
    run_flatpak: bool,
    run_fwupd: bool,
    sudo_password: Option<String>,
    logs_enabled: bool,
) -> impl Stream<Item = UpdateEvent> {
    stream::channel(128, async move |mut output| {
        if run_flatpak && tools.flatpak.is_some() {
            let success = run_command_streaming(
                flatpak::update_spec(),
                &[0],
                logs_enabled,
                &mut output,
            )
            .await
            .is_ok();
            let _ = output
                .send(UpdateEvent::SectionUpdated {
                    source: UpdateSource::Flatpak,
                    success,
                })
                .await;
        }

        let do_dnf = run_dnf && tools.has_dnf5();
        let do_fwupd = run_fwupd && tools.fwupdmgr.is_some();

        let mut dnf_updated = false;

        if do_dnf || do_fwupd {
            let password = sudo_password.unwrap_or_default();
            let privileged_spec = match (do_dnf, do_fwupd) {
                (true, true) => CommandSpec::new(
                    "sudo",
                    [
                        "-S",
                        "-p",
                        "",
                        "sh",
                        "-c",
                        "dnf5 upgrade -y --setopt=skip_if_unavailable=True --setopt=max_parallel_downloads=10 && fwupdmgr update -y --no-reboot-check",
                    ],
                )
                .with_secret(password),
                (true, false) => dnf::upgrade_spec(password),
                (false, true) => fwupd::update_spec(password),
                (false, false) => unreachable!(),
            };

            let (success, auth_failed) =
                match run_command_streaming(privileged_spec, &[0], logs_enabled, &mut output).await
                {
                    Ok(_) => (true, false),
                    Err(err) => {
                        let auth_failed = is_sudo_auth_failure(&err);
                        if auth_failed {
                            let _ = output
                                .send(UpdateEvent::AuthFailed {
                                    message: AUTH_FAILURE_MESSAGE.to_string(),
                                })
                                .await;
                        }
                        (false, auth_failed)
                    }
                };

            if do_dnf {
                if success {
                    dnf_updated = true;
                }
                let _ = output
                    .send(UpdateEvent::SectionUpdated {
                        source: UpdateSource::Dnf,
                        success,
                    })
                    .await;
            }
            if do_fwupd {
                let _ = output
                    .send(UpdateEvent::SectionUpdated {
                        source: UpdateSource::Firmware,
                        success,
                    })
                    .await;
            }

            if auth_failed {
                let _ = output.send(UpdateEvent::TaskFinished).await;
                return;
            }
        }

        if tools.has_dnf5() {
            if dnf_updated {
                run_check_dnf(true, logs_enabled, &mut output).await;
            }
            run_check_reboot(logs_enabled, &mut output).await;
        }

        let _ = output.send(UpdateEvent::TaskFinished).await;
    })
}
