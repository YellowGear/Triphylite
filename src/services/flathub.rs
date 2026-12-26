use std::collections::HashSet;
use std::future::Future;
use std::path::PathBuf;
use std::time::Duration;

use iced::futures::stream::{self as futures_stream, StreamExt};
use iced::futures::{SinkExt, Stream};
use iced::stream;
use iced::widget::image;
use serde::Deserialize;

use crate::services::models::{FlathubApp, FlathubCollection};

const SEARCH_ENDPOINT: &str = "https://flathub.org/api/v2/search";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(25);
/// Number of apps requested per Flathub API page.
const PAGE_SIZE: u32 = 250;
/// Maximum number of page requests in flight at once while paginating.
const MAX_CONCURRENT_PAGE_REQUESTS: usize = 8;

/// Structured events emitted by Flathub API and icon streams.
#[derive(Debug, Clone)]
pub enum FlathubEvent {
    AppsLoaded {
        collection: FlathubCollection,
        result: Result<Vec<FlathubApp>, String>,
    },
    SearchDone(Result<Vec<FlathubApp>, String>),
    IconLoaded {
        app_id: String,
        handle: image::Handle,
    },
    IconFailed {
        app_id: String,
    },
}

#[derive(Debug, Deserialize)]
struct FlathubResponse {
    #[serde(default)]
    hits: Vec<FlathubHit>,
    #[serde(default, rename = "totalPages")]
    total_pages: u32,
}

#[derive(Debug, Deserialize)]
struct FlathubHit {
    #[serde(default)]
    app_id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    icon: Option<String>,
}

fn parse_flathub_page(json: &str) -> Result<(Vec<FlathubApp>, u32), String> {
    let response: FlathubResponse = serde_json::from_str(json)
        .map_err(|err| format!("Invalid Flathub API response: {err}"))?;

    let apps = response
        .hits
        .into_iter()
        .filter(|hit| !hit.app_id.trim().is_empty())
        .map(|hit| FlathubApp {
            name: if hit.name.trim().is_empty() {
                hit.app_id.clone()
            } else {
                hit.name
            },
            app_id: hit.app_id,
            summary: hit.summary.trim().to_string(),
            icon: hit.icon.unwrap_or_default(),
        })
        .collect();

    Ok((apps, response.total_pages))
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("triphylite/0.1 (+https://github.com/triphylite)")
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(|err| format!("Failed to build HTTP client: {err}"))
}

async fn fetch_collection_page(
    client: &reqwest::Client,
    collection: FlathubCollection,
    page: u32,
) -> Result<(Vec<FlathubApp>, u32), String> {
    let response = client
        .get(collection.endpoint(page, PAGE_SIZE))
        .send()
        .await
        .map_err(|err| format!("Failed to reach Flathub: {err}"))?;
    if !response.status().is_success() {
        return Err(format!("Flathub returned HTTP {}", response.status()));
    }
    let body = response
        .text()
        .await
        .map_err(|err| format!("Failed to read Flathub response: {err}"))?;
    parse_flathub_page(&body)
}

async fn fetch_search_page(
    client: &reqwest::Client,
    query: &str,
    page: u32,
) -> Result<(Vec<FlathubApp>, u32), String> {
    let response = client
        .post(SEARCH_ENDPOINT)
        .json(&serde_json::json!({
            "query": query,
            "page": page,
            "hits_per_page": PAGE_SIZE,
        }))
        .send()
        .await
        .map_err(|err| format!("Failed to reach Flathub search: {err}"))?;
    if !response.status().is_success() {
        return Err(format!("Flathub search returned HTTP {}", response.status()));
    }
    let body = response
        .text()
        .await
        .map_err(|err| format!("Failed to read Flathub search response: {err}"))?;
    parse_flathub_page(&body)
}

/// Fetches every remaining page (`2..=total_pages`) with bounded concurrency,
/// preserving page order.
async fn fetch_remaining_pages<F, Fut>(
    total_pages: u32,
    fetch_page: F,
) -> Vec<Result<Vec<FlathubApp>, String>>
where
    F: Fn(u32) -> Fut,
    Fut: Future<Output = Result<(Vec<FlathubApp>, u32), String>>,
{
    if total_pages <= 1 {
        return Vec::new();
    }

    let mut results: Vec<(u32, Result<Vec<FlathubApp>, String>)> =
        futures_stream::iter(2..=total_pages)
            .map(|page| {
                let future = fetch_page(page);
                async move { (page, future.await.map(|(apps, _)| apps)) }
            })
            .buffer_unordered(MAX_CONCURRENT_PAGE_REQUESTS)
            .collect()
            .await;

    results.sort_by_key(|(page, _)| *page);
    results.into_iter().map(|(_, result)| result).collect()
}

fn merge_unique(pages: impl IntoIterator<Item = Vec<FlathubApp>>) -> Vec<FlathubApp> {
    let mut seen = HashSet::new();
    let mut merged = Vec::new();
    for apps in pages {
        for app in apps {
            if seen.insert(app.app_id.clone()) {
                merged.push(app);
            }
        }
    }
    merged
}

async fn fetch_collection(collection: FlathubCollection) -> Result<Vec<FlathubApp>, String> {
    let client = http_client()?;
    let (first_page, total_pages) = fetch_collection_page(&client, collection, 1).await?;

    let remaining = fetch_remaining_pages(total_pages, |page| {
        fetch_collection_page(&client, collection, page)
    })
    .await;

    let mut pages = vec![first_page];
    for result in remaining {
        pages.push(result?);
    }
    Ok(merge_unique(pages))
}

async fn fetch_search(query: String) -> Result<Vec<FlathubApp>, String> {
    let client = http_client()?;
    let (first_page, total_pages) = fetch_search_page(&client, &query, 1).await?;

    let remaining =
        fetch_remaining_pages(total_pages, |page| fetch_search_page(&client, &query, page)).await;

    let mut pages = vec![first_page];
    for result in remaining {
        pages.push(result?);
    }
    Ok(merge_unique(pages))
}

/// Fetches all pages of one Flathub collection and emits [`FlathubEvent::AppsLoaded`].
pub fn stream_collection(collection: FlathubCollection) -> impl Stream<Item = FlathubEvent> {
    stream::channel(8, async move |mut output| {
        let result = fetch_collection(collection).await;
        let _ = output
            .send(FlathubEvent::AppsLoaded { collection, result })
            .await;
    })
}

/// Searches the full Flathub catalog and emits [`FlathubEvent::SearchDone`].
pub fn stream_search(query: String) -> impl Stream<Item = FlathubEvent> {
    stream::channel(8, async move |mut output| {
        let result = fetch_search(query).await;
        let _ = output.send(FlathubEvent::SearchDone(result)).await;
    })
}

/// Returns the local cache directory `~/.cache/triphylite/icons`.
pub fn icon_cache_dir() -> PathBuf {
    if let Some(base) = directories::BaseDirs::new() {
        return base.cache_dir().join("triphylite").join("icons");
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join(".cache")
        .join("triphylite")
        .join("icons")
}

/// Returns the cached PNG path for `app_id`.
pub fn icon_cache_path(app_id: &str) -> PathBuf {
    let safe_id = app_id.replace(['/', '\\'], "_");
    icon_cache_dir().join(format!("{safe_id}.png"))
}

async fn load_or_fetch_icon(app_id: &str, icon_url: &str) -> Option<image::Handle> {
    let cache_path = icon_cache_path(app_id);
    if cache_path.is_file() {
        return Some(image::Handle::from_path(cache_path));
    }
    let icon_url = icon_url.trim();
    if icon_url.is_empty() {
        return None;
    }

    let client = http_client().ok()?;
    let response = client.get(icon_url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = response.bytes().await.ok()?;
    if bytes.is_empty() {
        return None;
    }
    if let Some(parent) = cache_path.parent() {
        std::fs::create_dir_all(parent).ok()?;
    }
    std::fs::write(&cache_path, &bytes).ok()?;
    Some(image::Handle::from_bytes(bytes.to_vec()))
}

/// Downloads (or reads from local cache) an app icon and emits a ready handle.
pub fn stream_icon(app_id: String, icon_url: String) -> impl Stream<Item = FlathubEvent> {
    stream::channel(4, async move |mut output| {
        match load_or_fetch_icon(&app_id, &icon_url).await {
            Some(handle) => {
                let _ = output.send(FlathubEvent::IconLoaded { app_id, handle }).await;
            }
            None => {
                let _ = output.send(FlathubEvent::IconFailed { app_id }).await;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_flathub_v2_collection_json() {
        let sample = r#"{
          "hits": [
            {
              "name": "Firefox",
              "summary": "Fast, Private & Safe Web Browser",
              "app_id": "org.mozilla.firefox",
              "icon": "https://dl.flathub.org/media/icons/128x128/org.mozilla.firefox.png"
            },
            {
              "name": "",
              "summary": "",
              "app_id": "com.example.App",
              "icon": null
            },
            {
              "name": "Missing ID",
              "summary": "Should be skipped",
              "app_id": ""
            }
          ]
        }"#;

        let (parsed, _) = parse_flathub_page(sample).expect("valid Flathub JSON");
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed[0],
            FlathubApp {
                app_id: "org.mozilla.firefox".to_string(),
                name: "Firefox".to_string(),
                summary: "Fast, Private & Safe Web Browser".to_string(),
                icon: "https://dl.flathub.org/media/icons/128x128/org.mozilla.firefox.png"
                    .to_string(),
            }
        );
        assert_eq!(parsed[1].app_id, "com.example.App");
        assert_eq!(parsed[1].name, "com.example.App");
        assert_eq!(parsed[1].icon, "");
    }

    #[test]
    fn parses_total_pages_from_flathub_response() {
        let sample = r#"{ "hits": [], "totalPages": 14 }"#;
        let (apps, total_pages) = parse_flathub_page(sample).expect("valid Flathub JSON");
        assert!(apps.is_empty());
        assert_eq!(total_pages, 14);

        let (_, missing) = parse_flathub_page("{}").expect("missing totalPages defaults to 0");
        assert_eq!(missing, 0);
    }

    #[test]
    fn merges_pages_and_deduplicates_app_ids() {
        let make = |id: &str| FlathubApp {
            app_id: id.to_string(),
            name: id.to_string(),
            summary: String::new(),
            icon: String::new(),
        };
        let merged = merge_unique(vec![
            vec![make("org.example.A"), make("org.example.B")],
            vec![make("org.example.B"), make("org.example.C")],
        ]);
        let ids: Vec<&str> = merged.iter().map(|app| app.app_id.as_str()).collect();
        assert_eq!(ids, ["org.example.A", "org.example.B", "org.example.C"]);
    }

    #[test]
    fn rejects_invalid_flathub_json() {
        assert!(parse_flathub_page("not json").is_err());
        let (empty, _) = parse_flathub_page("{}").expect("missing hits defaults to empty");
        assert!(empty.is_empty());
    }

    #[test]
    fn icon_cache_path_uses_app_id_png() {
        let path = icon_cache_path("org.mozilla.firefox");
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("org.mozilla.firefox.png")
        );
        assert!(path.to_string_lossy().contains("triphylite"));
        assert!(path.to_string_lossy().contains("icons"));
    }
}
