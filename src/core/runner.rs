use std::fmt;
use std::process::Stdio;
use std::time::Duration;

use iced::futures::channel::mpsc::Sender;
use iced::futures::{SinkExt, Stream};
use iced::stream;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

/// Origin of a single log entry emitted into the live terminal drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogStream {
    System,
    Command,
    Stdout,
    Stderr,
    Success,
    Error,
}

impl LogStream {
    pub fn tag(self) -> &'static str {
        match self {
            Self::System => "SYS",
            Self::Command => "CMD",
            Self::Stdout => "OUT",
            Self::Stderr => "ERR",
            Self::Success => "OK ",
            Self::Error => "FAIL",
        }
    }
}

/// Single line stored in the live terminal log buffer.
#[derive(Debug, Clone)]
pub struct LogEntry {
    pub stream: LogStream,
    pub text: String,
}

/// Structured events streamed back from an async subprocess.
#[derive(Debug, Clone)]
pub enum RunnerEvent {
    Started {
        command: String,
    },
    LogBatch(Vec<LogEntry>),
    Finished {
        command: String,
        code: Option<i32>,
    },
    Failed {
        command: String,
        error: String,
    },
}

/// Specification for a CLI command to execute via [`stream_command`].
#[derive(Clone)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub envs: Vec<(String, String)>,
    pub stdin_secret: Option<String>,
}

impl fmt::Debug for CommandSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommandSpec")
            .field("program", &self.program)
            .field("args", &self.args)
            .field("envs", &self.envs)
            .field("has_secret", &self.stdin_secret.is_some())
            .finish()
    }
}

impl CommandSpec {
    pub fn new(program: impl Into<String>, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
            envs: Vec::new(),
            stdin_secret: None,
        }
    }

    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.envs.push((key.into(), value.into()));
        self
    }

    pub fn with_secret(mut self, secret: impl Into<String>) -> Self {
        self.stdin_secret = Some(secret.into());
        self
    }

    pub fn display_line(&self) -> String {
        if self.args.is_empty() {
            self.program.clone()
        } else {
            format!("{} {}", self.program, self.args.join(" "))
        }
    }
}

const LOG_BATCH_LINES: usize = 25;
const LOG_BATCH_DELAY: Duration = Duration::from_millis(80);

async fn flush_log_batch(output: &mut Sender<RunnerEvent>, batch: &mut Vec<LogEntry>) {
    if batch.is_empty() {
        return;
    }
    let entries = std::mem::take(batch);
    let _ = output.send(RunnerEvent::LogBatch(entries)).await;
}

/// Spawns `spec` using `tokio::process::Command` and streams batched
/// stdout/stderr lines without blocking the UI thread. When `logs_enabled` is
/// false, output is drained silently and no log events are emitted.
pub fn stream_command(spec: CommandSpec, logs_enabled: bool) -> impl Stream<Item = RunnerEvent> {
    stream::channel(128, async move |mut output| {
        let display = spec.display_line();

        let _ = output
            .send(RunnerEvent::Started {
                command: display.clone(),
            })
            .await;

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

        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(err) => {
                let _ = output
                    .send(RunnerEvent::Failed {
                        command: display,
                        error: err.to_string(),
                    })
                    .await;
                return;
            }
        };

        if let Some(secret) = spec.stdin_secret
            && let Some(mut stdin) = child.stdin.take()
        {
            let mut payload = secret.into_bytes();
            payload.push(b'\n');
            let _ = stdin.write_all(&payload).await;
            let _ = stdin.flush().await;
            let _ = stdin.shutdown().await;
            drop(stdin);
            // Scrub the password from memory once written.
            payload.fill(0);
        }

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let mut stdout_lines = stdout.map(|s| BufReader::new(s).lines());
        let mut stderr_lines = stderr.map(|s| BufReader::new(s).lines());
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
                            if logs_enabled {
                                batch.push(LogEntry { stream: LogStream::Stdout, text });
                                if batch.len() >= LOG_BATCH_LINES {
                                    flush_log_batch(&mut output, &mut batch).await;
                                    last_flush = tokio::time::Instant::now();
                                }
                            }
                        }
                        Ok(None) => {
                            stdout_lines = None;
                        }
                        Err(err) => {
                            if logs_enabled {
                                batch.push(LogEntry {
                                    stream: LogStream::Stderr,
                                    text: format!("stdout read error: {err}"),
                                });
                                if batch.len() >= LOG_BATCH_LINES {
                                    flush_log_batch(&mut output, &mut batch).await;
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
                            if logs_enabled {
                                batch.push(LogEntry { stream: LogStream::Stderr, text });
                                if batch.len() >= LOG_BATCH_LINES {
                                    flush_log_batch(&mut output, &mut batch).await;
                                    last_flush = tokio::time::Instant::now();
                                }
                            }
                        }
                        Ok(None) => {
                            stderr_lines = None;
                        }
                        Err(err) => {
                            if logs_enabled {
                                batch.push(LogEntry {
                                    stream: LogStream::Stderr,
                                    text: format!("stderr read error: {err}"),
                                });
                                if batch.len() >= LOG_BATCH_LINES {
                                    flush_log_batch(&mut output, &mut batch).await;
                                    last_flush = tokio::time::Instant::now();
                                }
                            }
                            stderr_lines = None;
                        }
                    }
                }
                _ = tokio::time::sleep_until(deadline), if logs_enabled && !batch.is_empty() => {
                    flush_log_batch(&mut output, &mut batch).await;
                    last_flush = tokio::time::Instant::now();
                }
            }
        }

        if logs_enabled {
            flush_log_batch(&mut output, &mut batch).await;
        }

        match child.wait().await {
            Ok(status) => {
                let _ = output
                    .send(RunnerEvent::Finished {
                        command: display,
                        code: status.code(),
                    })
                    .await;
            }
            Err(err) => {
                let _ = output
                    .send(RunnerEvent::Failed {
                        command: display,
                        error: err.to_string(),
                    })
                    .await;
            }
        }
    })
}

/// Runs a command to completion, streaming batched log lines through caller-
/// supplied event constructors. Returns collected stdout when the exit code is
/// in `valid_exit_codes`.
///
/// Shared by the DNF and Repositories services to avoid duplicating subprocess
/// streaming and sudo password handling.
pub async fn run_streaming_command<T: Send>(
    spec: CommandSpec,
    valid_exit_codes: &[i32],
    logs_enabled: bool,
    output: &mut Sender<T>,
    make_log: impl Fn(LogStream, String) -> T + Copy + Send,
    make_log_batch: impl Fn(Vec<LogEntry>) -> T + Copy + Send,
) -> Result<(String, i32), String> {
    let display = spec.display_line();
    if logs_enabled {
        let _ = output
            .send(make_log(LogStream::Command, format!("$ {display}")))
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
                                let _ = output.send(make_log_batch(std::mem::take(&mut batch))).await;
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
                                let _ = output.send(make_log_batch(std::mem::take(&mut batch))).await;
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
                        }
                        stderr_lines = None;
                    }
                }
            }
            _ = tokio::time::sleep_until(deadline), if logs_enabled && !batch.is_empty() => {
                let _ = output.send(make_log_batch(std::mem::take(&mut batch))).await;
                last_flush = tokio::time::Instant::now();
            }
        }
    }

    if logs_enabled && !batch.is_empty() {
        let _ = output.send(make_log_batch(batch)).await;
    }

    let status = child
        .wait()
        .await
        .map_err(|err| format!("Failed waiting on `{display}`: {err}"))?;
    let code = status.code().unwrap_or(-1);

    if valid_exit_codes.contains(&code) {
        if logs_enabled {
            let _ = output
                .send(make_log(
                    LogStream::Success,
                    format!("Finished `{display}` (exit {code})"),
                ))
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
                .send(make_log(LogStream::Error, msg.clone()))
                .await;
        }
        Err(msg)
    }
}
