use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use iced::futures::channel::mpsc::Sender;
use iced::futures::{SinkExt, Stream};
use iced::stream;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::services::models::DownloadEngine;

/// Structured events streamed back by active download processes.
#[derive(Debug, Clone)]
pub enum DownloadEvent {
    Started {
        id: u64,
        filename: String,
    },
    Progress {
        id: u64,
        progress: f32,
        speed: String,
        eta: String,
        size: String,
        filename: Option<String>,
    },
    Completed {
        id: u64,
    },
    Failed {
        id: u64,
        error: String,
    },
    Cancelled {
        id: u64,
    },
}

/// Parsed progress fragment from an `aria2c` or `yt-dlp` output line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProgressUpdate {
    pub progress: Option<f32>,
    pub speed: Option<String>,
    pub eta: Option<String>,
    pub size: Option<String>,
    pub filename: Option<String>,
}

const MEDIA_HOSTS: &[&str] = &[
    "youtube.com",
    "youtu.be",
    "youtube-nocookie.com",
    "twitch.tv",
    "vimeo.com",
    "twitter.com",
    "x.com",
    "tiktok.com",
    "reddit.com",
    "redd.it",
    "soundcloud.com",
    "instagram.com",
    "facebook.com",
    "fb.watch",
    "dailymotion.com",
    "bilibili.com",
    "rumble.com",
    "odysee.com",
    "streamable.com",
    "bandcamp.com",
    "mixcloud.com",
    "pinterest.com",
    "linkedin.com",
    "snapchat.com",
    "kick.com",
];

fn cancel_registry() -> &'static Mutex<HashMap<u64, Arc<AtomicBool>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, Arc<AtomicBool>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn register_download(id: u64) -> Arc<AtomicBool> {
    let mut registry = cancel_registry()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if let Some(existing) = registry.get(&id) {
        return existing.clone();
    }
    let flag = Arc::new(AtomicBool::new(false));
    registry.insert(id, flag.clone());
    flag
}

fn unregister_download(id: u64) {
    let mut registry = cancel_registry()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    registry.remove(&id);
}

/// Requests cancellation of an active download by ID.
///
/// Returns `true` when the download has a live child process registered. When
/// the stream has not registered yet (a queued download), a pre-cancelled flag
/// is recorded so the stream stops as soon as it starts.
pub fn cancel_download(id: u64) -> bool {
    let mut registry = cancel_registry()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if let Some(flag) = registry.get(&id) {
        flag.store(true, Ordering::SeqCst);
        true
    } else {
        registry.insert(id, Arc::new(AtomicBool::new(true)));
        false
    }
}

/// Returns `true` when `url` is a BitTorrent magnet link or a `.torrent` file
/// (HTTP(S) URL or local filesystem path).
pub fn is_torrent(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("magnet:") {
        return true;
    }
    let path_part = if let Some(idx) = lower.find("://") {
        let after = &lower[idx + 3..];
        match after.find('/') {
            Some(slash) => &after[slash..],
            None => "",
        }
    } else {
        lower.as_str()
    };
    let without_query = path_part.split(['?', '#']).next().unwrap_or("");
    without_query.ends_with(".torrent")
}

/// Returns `true` when `url` points to a media site best handled by `yt-dlp`.
pub fn is_media_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    if lower.starts_with("magnet:") || lower.starts_with("ftp://") {
        return false;
    }
    let host = extract_host(&lower);
    if host.is_empty() {
        return false;
    }
    MEDIA_HOSTS.iter().any(|domain| {
        host == *domain
            || (host.len() > domain.len()
                && host.ends_with(domain)
                && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
    })
}

fn extract_host(url: &str) -> &str {
    let after_scheme = match url.find("://") {
        Some(idx) => &url[idx + 3..],
        None => url,
    };
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let without_user = authority.rsplit('@').next().unwrap_or(authority);
    without_user.split(':').next().unwrap_or("")
}

/// Resolves `Auto` to `yt-dlp` for media URLs and `aria2c` for direct files.
pub fn resolve_engine(engine: DownloadEngine, url: &str) -> DownloadEngine {
    match engine {
        DownloadEngine::Auto => {
            if is_torrent(url) {
                DownloadEngine::Aria2
            } else if is_media_url(url) {
                DownloadEngine::YtDlp
            } else {
                DownloadEngine::Aria2
            }
        }
        other => other,
    }
}

/// Resolves the engine for a request, honoring the Audio Only MP3 toggle.
pub fn resolve_engine_for_request(
    engine: DownloadEngine,
    url: &str,
    audio_only: bool,
) -> DownloadEngine {
    if engine == DownloadEngine::Auto && audio_only && !is_torrent(url) {
        DownloadEngine::YtDlp
    } else {
        resolve_engine(engine, url)
    }
}

/// Builds the argument list for `aria2c`.
pub fn aria2c_args(url: &str, dest_dir: &str) -> Vec<String> {
    let mut args = vec![
        "-x".to_string(),
        "16".to_string(),
        "-s".to_string(),
        "16".to_string(),
        "-k".to_string(),
        "1M".to_string(),
        "--continue=true".to_string(),
        "--file-allocation=falloc".to_string(),
        "--summary-interval=1".to_string(),
        "--console-log-level=notice".to_string(),
    ];

    if is_torrent(url) {
        args.extend(
            [
                "--seed-time=0",
                "--enable-dht=true",
                "--bt-enable-lpd=true",
                "--bt-max-peers=60",
                "--follow-torrent=true",
            ]
            .into_iter()
            .map(str::to_string),
        );
    } else {
        args.push("--auto-file-renaming=true".to_string());
    }

    args.push("-d".to_string());
    args.push(dest_dir.to_string());
    args.push(url.to_string());
    args
}

/// Builds the argument list for `yt-dlp`.
pub fn yt_dlp_args(url: &str, dest_dir: &str, audio_only: bool) -> Vec<String> {
    let mut args = vec![
        "--newline".to_string(),
        "--progress".to_string(),
        "--concurrent-fragments".to_string(),
        "8".to_string(),
        "-P".to_string(),
        dest_dir.to_string(),
    ];
    if audio_only {
        args.push("-x".to_string());
        args.push("--audio-format".to_string());
        args.push("mp3".to_string());
    }
    args.push(url.to_string());
    args
}

/// Derives a friendly display filename from a URL.
pub fn suggest_filename(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.to_ascii_lowercase().starts_with("magnet:") {
        return "magnet-download".to_string();
    }
    let without_fragment = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let path_part = match without_fragment.find("://") {
        Some(idx) => {
            let rest = &without_fragment[idx + 3..];
            rest.split_once('/').map(|(_, path)| path).unwrap_or("")
        }
        None => without_fragment,
    };
    let name = path_part
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("");
    if name.is_empty() {
        "download".to_string()
    } else {
        name.to_string()
    }
}

fn token_after(line: &str, marker: &str) -> Option<String> {
    let start = line.find(marker)? + marker.len();
    let token = line[start..]
        .split(|c: char| c.is_whitespace() || c == ']' || c == ')' || c == ',')
        .next()
        .unwrap_or("");
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

/// Parses a live `aria2c` progress/summary line.
///
/// Example: `[#2089b0 12MiB/45MiB(26%) CN:16 DL:12MiB ETA:10s]`
pub fn parse_aria2_progress(line: &str) -> Option<ProgressUpdate> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }

    let progress = line.find('%').and_then(|pct_idx| {
        let before = &line[..pct_idx];
        let start = before
            .rfind(|c: char| !(c.is_ascii_digit() || c == '.'))
            .map(|idx| idx + 1)
            .unwrap_or(0);
        before[start..].parse::<f32>().ok()
    });
    let speed = token_after(line, "DL:");
    let eta = token_after(line, "ETA:");
    let size = line.find('%').and_then(|pct_idx| {
        let before = &line[..pct_idx];
        let open = before.rfind('(')?;
        let stats = &before[..open];
        let slash = stats.rfind('/')?;
        let token = stats[slash + 1..]
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim();
        if token.is_empty() {
            None
        } else {
            Some(token.to_string())
        }
    });

    if progress.is_none() && speed.is_none() && eta.is_none() {
        return None;
    }

    Some(ProgressUpdate {
        progress,
        speed,
        eta,
        size,
        filename: None,
    })
}

/// Parses a live `yt-dlp` progress or destination line.
///
/// Example: `[download]  42.3% of  120.5MiB at  8.4MiB/s ETA 00:08`
pub fn parse_yt_dlp_progress(line: &str) -> Option<ProgressUpdate> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("[download]")?.trim();
    if rest.is_empty() {
        return None;
    }

    if let Some(dest) = rest.strip_prefix("Destination:") {
        let filename = dest
            .trim()
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .to_string();
        if filename.is_empty() {
            return None;
        }
        return Some(ProgressUpdate {
            filename: Some(filename),
            ..Default::default()
        });
    }

    let progress = rest.find('%').and_then(|pct_idx| {
        let before = &rest[..pct_idx];
        let start = before
            .rfind(|c: char| !(c.is_ascii_digit() || c == '.'))
            .map(|idx| idx + 1)
            .unwrap_or(0);
        before[start..].parse::<f32>().ok()
    });
    let size = rest.find(" of ").and_then(|idx| {
        let tail = rest[idx + 4..].trim_start();
        let token = tail.split_whitespace().next().unwrap_or("");
        if token.is_empty() {
            None
        } else {
            Some(token.to_string())
        }
    });
    let speed = rest.find(" at ").and_then(|idx| {
        let tail = rest[idx + 4..].trim_start();
        let until_eta = tail.split("ETA").next().unwrap_or(tail).trim();
        if until_eta.is_empty() {
            None
        } else {
            Some(until_eta.to_string())
        }
    });
    let eta = rest.find("ETA ").and_then(|idx| {
        let token = rest[idx + 4..]
            .split_whitespace()
            .next()
            .unwrap_or("");
        if token.is_empty() {
            None
        } else {
            Some(token.to_string())
        }
    });

    if progress.is_none() && speed.is_none() && eta.is_none() && size.is_none() {
        return None;
    }

    Some(ProgressUpdate {
        progress,
        speed,
        eta,
        size,
        filename: None,
    })
}

fn merge_progress(acc: &mut ProgressUpdate, update: ProgressUpdate) {
    if let Some(v) = update.progress {
        acc.progress = Some(v);
    }
    if let Some(v) = update.speed {
        acc.speed = Some(v);
    }
    if let Some(v) = update.eta {
        acc.eta = Some(v);
    }
    if let Some(v) = update.size {
        acc.size = Some(v);
    }
    if let Some(v) = update.filename {
        acc.filename = Some(v);
    }
}

async fn emit_progress(
    output: &mut Sender<DownloadEvent>,
    id: u64,
    resolved: DownloadEngine,
    line: &str,
    acc: &mut ProgressUpdate,
) {
    let parsed = match resolved {
        DownloadEngine::YtDlp => parse_yt_dlp_progress(line),
        _ => parse_aria2_progress(line),
    };
    if let Some(update) = parsed {
        let had_progress = update.progress.is_some()
            || update.speed.is_some()
            || update.eta.is_some()
            || update.size.is_some();
        let filename = update.filename.clone();
        merge_progress(acc, update);
        if had_progress {
            let _ = output
                .send(DownloadEvent::Progress {
                    id,
                    progress: acc.progress.unwrap_or(0.0),
                    speed: acc.speed.clone().unwrap_or_default(),
                    eta: acc.eta.clone().unwrap_or_default(),
                    size: acc.size.clone().unwrap_or_default(),
                    filename,
                })
                .await;
        }
    }
}

/// Spawns the chosen download backend and streams live progress events.
pub fn stream_download(
    id: u64,
    url: String,
    engine: DownloadEngine,
    dest_dir: String,
    audio_only: bool,
) -> impl Stream<Item = DownloadEvent> {
    stream::channel(128, async move |mut output| {
        let resolved = resolve_engine_for_request(engine, &url, audio_only);
        let initial_filename = suggest_filename(&url);
        let _ = output
            .send(DownloadEvent::Started {
                id,
                filename: initial_filename,
            })
            .await;

        let program = match resolved {
            DownloadEngine::YtDlp => "yt-dlp",
            _ => "aria2c",
        };
        let args = match resolved {
            DownloadEngine::YtDlp => yt_dlp_args(&url, &dest_dir, audio_only),
            _ => aria2c_args(&url, &dest_dir),
        };

        let _ = std::fs::create_dir_all(&dest_dir);
        let cancel = register_download(id);
        let mut cmd = Command::new(program);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(err) => {
                unregister_download(id);
                let _ = output
                    .send(DownloadEvent::Failed {
                        id,
                        error: format!("Failed to launch `{program}`: {err}"),
                    })
                    .await;
                return;
            }
        };

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let mut stdout_lines = stdout.map(|s| BufReader::new(s).lines());
        let mut stderr_lines = stderr.map(|s| BufReader::new(s).lines());
        let mut acc = ProgressUpdate::default();
        let mut cancelled = false;

        while stdout_lines.is_some() || stderr_lines.is_some() {
            if cancel.load(Ordering::SeqCst) {
                cancelled = true;
                break;
            }
            tokio::select! {
                line = async {
                    match stdout_lines.as_mut() {
                        Some(reader) => reader.next_line().await,
                        None => std::future::pending().await,
                    }
                } => {
                    match line {
                        Ok(Some(text)) => {
                            emit_progress(&mut output, id, resolved, &text, &mut acc).await;
                        }
                        Ok(None) => stdout_lines = None,
                        Err(_) => stdout_lines = None,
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
                            emit_progress(&mut output, id, resolved, &text, &mut acc).await;
                        }
                        Ok(None) => stderr_lines = None,
                        Err(_) => stderr_lines = None,
                    }
                }
                _ = tokio::time::sleep(Duration::from_millis(100)) => {
                    if cancel.load(Ordering::SeqCst) {
                        cancelled = true;
                        break;
                    }
                }
            }
        }

        if cancelled || cancel.load(Ordering::SeqCst) {
            let _ = child.kill().await;
            let _ = child.wait().await;
            unregister_download(id);
            let _ = output.send(DownloadEvent::Cancelled { id }).await;
            return;
        }

        let status = loop {
            if cancel.load(Ordering::SeqCst) {
                let _ = child.kill().await;
                let _ = child.wait().await;
                unregister_download(id);
                let _ = output.send(DownloadEvent::Cancelled { id }).await;
                return;
            }
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => tokio::time::sleep(Duration::from_millis(80)).await,
                Err(err) => break Err(err),
            }
        };

        unregister_download(id);
        match status {
            Ok(exit) if exit.success() => {
                let _ = output.send(DownloadEvent::Completed { id }).await;
            }
            Ok(exit) => {
                let code = exit
                    .code()
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "signal".to_string());
                let _ = output
                    .send(DownloadEvent::Failed {
                        id,
                        error: format!("`{program}` exited with status {code}"),
                    })
                    .await;
            }
            Err(err) => {
                let _ = output
                    .send(DownloadEvent::Failed {
                        id,
                        error: format!("Failed waiting on `{program}`: {err}"),
                    })
                    .await;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_detects_media_urls_for_yt_dlp() {
        assert_eq!(
            resolve_engine(DownloadEngine::Auto, "https://www.youtube.com/watch?v=abc123"),
            DownloadEngine::YtDlp
        );
        assert_eq!(
            resolve_engine(DownloadEngine::Auto, "https://youtu.be/abc123"),
            DownloadEngine::YtDlp
        );
        assert_eq!(
            resolve_engine(DownloadEngine::Auto, "https://twitch.tv/videos/12345"),
            DownloadEngine::YtDlp
        );
        assert_eq!(
            resolve_engine(DownloadEngine::Auto, "https://soundcloud.com/artist/track"),
            DownloadEngine::YtDlp
        );
    }

    #[test]
    fn auto_detects_direct_files_for_aria2c() {
        assert_eq!(
            resolve_engine(DownloadEngine::Auto, "https://example.com/fedora.iso"),
            DownloadEngine::Aria2
        );
        assert_eq!(
            resolve_engine(
                DownloadEngine::Auto,
                "https://example.com/archive.tar.gz?download=1"
            ),
            DownloadEngine::Aria2
        );
        assert_eq!(
            resolve_engine(DownloadEngine::Auto, "magnet:?xt=urn:btih:abcdef"),
            DownloadEngine::Aria2
        );
        assert_eq!(
            resolve_engine(DownloadEngine::Auto, "https://example.com/file.bin"),
            DownloadEngine::Aria2
        );
        assert_eq!(
            resolve_engine(DownloadEngine::YtDlp, "https://example.com/file.iso"),
            DownloadEngine::YtDlp
        );
    }

    #[test]
    fn detects_magnet_links_and_torrent_files() {
        assert!(is_torrent("magnet:?xt=urn:btih:abcdef"));
        assert!(is_torrent("  MAGNET:?xt=urn:btih:abcdef  "));
        assert!(is_torrent("https://example.com/fedora.torrent"));
        assert!(is_torrent("http://example.com/files/debian.iso.torrent?x=1"));
        assert!(is_torrent("/home/user/Downloads/ubuntu-24.04.torrent"));
        assert!(is_torrent("./relative/file.TORRENT"));

        assert!(!is_torrent("https://example.com/fedora.iso"));
        assert!(!is_torrent("/home/user/Downloads/archive.tar.gz"));
        assert!(!is_torrent("https://www.youtube.com/watch?v=abc"));
        assert!(!is_torrent("https://example.com/torrent-file"));
    }

    #[test]
    fn auto_routes_torrents_and_magnets_to_aria2c() {
        assert_eq!(
            resolve_engine(DownloadEngine::Auto, "magnet:?xt=urn:btih:abcdef"),
            DownloadEngine::Aria2
        );
        assert_eq!(
            resolve_engine(DownloadEngine::Auto, "https://example.com/fedora.torrent"),
            DownloadEngine::Aria2
        );
        assert_eq!(
            resolve_engine(DownloadEngine::Auto, "/tmp/debian.torrent"),
            DownloadEngine::Aria2
        );
        assert_eq!(
            resolve_engine(DownloadEngine::Aria2, "magnet:?xt=urn:btih:abcdef"),
            DownloadEngine::Aria2
        );
    }

    #[test]
    fn generates_optimal_bittorrent_flags_for_aria2c() {
        let args = aria2c_args("magnet:?xt=urn:btih:abcdef", "/tmp/downloads");
        let joined = args.join(" ");
        for flag in [
            "-x 16",
            "-s 16",
            "-k 1M",
            "--continue=true",
            "--file-allocation=falloc",
            "--summary-interval=1",
            "--console-log-level=notice",
            "--seed-time=0",
            "--enable-dht=true",
            "--bt-enable-lpd=true",
            "--bt-max-peers=60",
            "--follow-torrent=true",
            "-d /tmp/downloads",
        ] {
            assert!(
                joined.contains(flag),
                "expected `{flag}` in aria2c args: {joined}"
            );
        }
        assert!(!joined.contains("--auto-file-renaming=true"));

        let torrent_file_args = aria2c_args("/home/user/Downloads/debian.torrent", "/tmp");
        assert!(torrent_file_args.join(" ").contains("--seed-time=0"));
        assert_eq!(torrent_file_args.last().map(String::as_str), Some("/home/user/Downloads/debian.torrent"));

        let direct_args = aria2c_args("https://example.com/file.iso", "/tmp");
        let direct_joined = direct_args.join(" ");
        assert!(direct_joined.contains("--auto-file-renaming=true"));
        assert!(!direct_joined.contains("--seed-time=0"));
    }

    #[test]
    fn parses_aria2_progress_line() {
        let line = "[#2089b0 12MiB/45MiB(26%) CN:16 DL:12MiB ETA:10s]";
        let parsed = parse_aria2_progress(line).expect("aria2 progress should parse");
        assert_eq!(parsed.progress, Some(26.0));
        assert_eq!(parsed.speed.as_deref(), Some("12MiB"));
        assert_eq!(parsed.eta.as_deref(), Some("10s"));
        assert_eq!(parsed.size.as_deref(), Some("45MiB"));
    }

    #[test]
    fn parses_yt_dlp_progress_line() {
        let line = "[download]  42.3% of  120.5MiB at  8.4MiB/s ETA 00:08";
        let parsed = parse_yt_dlp_progress(line).expect("yt-dlp progress should parse");
        assert_eq!(parsed.progress, Some(42.3));
        assert_eq!(parsed.size.as_deref(), Some("120.5MiB"));
        assert_eq!(parsed.speed.as_deref(), Some("8.4MiB/s"));
        assert_eq!(parsed.eta.as_deref(), Some("00:08"));
    }

    #[test]
    fn parses_yt_dlp_destination_filename() {
        let line = "[download] Destination: /home/user/Downloads/My Video.mp4";
        let parsed = parse_yt_dlp_progress(line).expect("destination should parse");
        assert_eq!(parsed.filename.as_deref(), Some("My Video.mp4"));
    }
}
