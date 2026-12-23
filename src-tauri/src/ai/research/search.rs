use crate::config::secrets;
use crate::config::settings::WebSearchProvider;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const WEB_CACHE_TTL: Duration = Duration::from_secs(600);
const MAX_CACHE_ENTRIES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlSnippet {
    pub title: String,
    pub url: String,
    pub body: String,
}

type SearchCacheMap = HashMap<String, (Instant, Vec<SearchResult>)>;

fn web_cache() -> &'static Mutex<SearchCacheMap> {
    static CACHE: OnceLock<Mutex<SearchCacheMap>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cache_get(key: &str) -> Option<Vec<SearchResult>> {
    let guard = web_cache().lock().ok()?;
    let (ts, items) = guard.get(key)?;
    if ts.elapsed() < WEB_CACHE_TTL {
        Some(items.clone())
    } else {
        None
    }
}

fn cache_put(key: String, items: Vec<SearchResult>) {
    if let Ok(mut guard) = web_cache().lock() {
        if guard.len() >= MAX_CACHE_ENTRIES
            && let Some(oldest) = guard
                .iter()
                .min_by_key(|(_, (t, _))| *t)
                .map(|(k, _)| k.clone())
        {
            guard.remove(&oldest);
        }
        guard.insert(key, (Instant::now(), items));
    }
}

fn truncate_chars(raw: &str, max_chars: usize) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max_chars)
        .collect()
}

pub fn is_safe_public_url(raw: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(raw.trim()) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower.ends_with(".local") || lower == "metadata.google.internal" {
        return false;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                !(v4.is_private()
                    || v4.is_loopback()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_multicast())
            }
            IpAddr::V6(v6) => !(v6.is_loopback() || v6.is_unspecified() || v6.is_multicast()),
        };
    }
    true
}

pub fn parse_duckduckgo_instant_json(raw: &str) -> Vec<SearchResult> {
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let (Some(abs), Some(url)) = (
        v.get("AbstractText").and_then(Value::as_str),
        v.get("AbstractURL").and_then(Value::as_str),
    ) && !abs.trim().is_empty()
        && !url.trim().is_empty()
    {
        let title = v
            .get("Heading")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("DuckDuckGo Summary");
        out.push(SearchResult {
            title: title.to_string(),
            url: url.to_string(),
            snippet: truncate_chars(abs, 320),
        });
    }
    if let Some(topics) = v.get("RelatedTopics").and_then(Value::as_array) {
        for item in topics {
            if out.len() >= 5 {
                break;
            }
            if let (Some(text), Some(url)) = (
                item.get("Text").and_then(Value::as_str),
                item.get("FirstURL").and_then(Value::as_str),
            ) && !text.trim().is_empty()
                && !url.trim().is_empty()
            {
                let title: String = text.chars().take(64).collect();
                out.push(SearchResult {
                    title,
                    url: url.to_string(),
                    snippet: truncate_chars(text, 240),
                });
            }
        }
    }
    out
}

pub fn strip_html_to_text(html: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(html.len().min(max_chars + 128));
    let mut in_tag = false;
    let mut skip_block: Option<&'static str> = None;
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let lower_bytes = lower.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() && out.chars().count() < max_chars {
        if let Some(end_pat) = skip_block {
            if lower_bytes[i..].starts_with(end_pat.as_bytes()) {
                i += end_pat.len();
                skip_block = None;
            } else {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'<' {
            if lower_bytes[i..].starts_with(b"<script") {
                skip_block = Some("</script>");
                i += 7;
                continue;
            }
            if lower_bytes[i..].starts_with(b"<style") {
                skip_block = Some("</style>");
                i += 6;
                continue;
            }
            in_tag = true;
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'>' && in_tag {
            in_tag = false;
            i += 1;
            continue;
        }
        if !in_tag {
            let ch = html[i..].chars().next().unwrap_or(' ');
            i += ch.len_utf8();
            if ch.is_whitespace() {
                if !out.ends_with(' ') && !out.is_empty() {
                    out.push(' ');
                }
            } else {
                out.push(ch);
            }
        } else {
            i += 1;
        }
    }

    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

pub async fn search_web(
    http: &reqwest::Client,
    provider: WebSearchProvider,
    query: &str,
) -> Result<Vec<SearchResult>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() || provider == WebSearchProvider::Off {
        return Ok(Vec::new());
    }
    let cache_key = format!("{provider:?}:{}", trimmed.to_ascii_lowercase());
    if let Some(cached) = cache_get(&cache_key) {
        return Ok(cached);
    }

    let results = match provider {
        WebSearchProvider::Brave => search_brave(http, trimmed).await?,
        WebSearchProvider::Tavily => search_tavily(http, trimmed).await?,
        WebSearchProvider::Serper => search_serper(http, trimmed).await?,
        WebSearchProvider::DuckDuckGo => search_ddg_instant(http, trimmed).await?,
        WebSearchProvider::Auto | WebSearchProvider::GeminiGrounding => {
            if secrets::load_api_key("brave_search").is_some() {
                search_brave(http, trimmed).await?
            } else if secrets::load_api_key("tavily").is_some() {
                search_tavily(http, trimmed).await?
            } else if secrets::load_api_key("serper").is_some() {
                search_serper(http, trimmed).await?
            } else {
                search_ddg_instant(http, trimmed).await?
            }
        }
        WebSearchProvider::Off => Vec::new(),
    };

    if !results.is_empty() {
        cache_put(cache_key, results.clone());
    }
    Ok(results)
}

async fn search_brave(http: &reqwest::Client, query: &str) -> Result<Vec<SearchResult>, String> {
    let key = secrets::load_api_key("brave_search")
        .ok_or_else(|| "Missing Brave Search API key".to_string())?;
    let url = reqwest::Url::parse_with_params(
        "https://api.search.brave.com/res/v1/web/search",
        &[("q", query), ("count", "5")],
    )
    .map_err(|e| format!("Invalid Brave URL: {e}"))?;
    let resp = http
        .get(url)
        .header("X-Subscription-Token", key)
        .header("Accept", "application/json")
        .timeout(Duration::from_millis(2200))
        .send()
        .await
        .map_err(|e| format!("Brave Search error: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Brave Search HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    if let Some(arr) = val.pointer("/web/results").and_then(Value::as_array) {
        for item in arr.iter().take(5) {
            if let (Some(title), Some(url)) = (
                item.get("title").and_then(Value::as_str),
                item.get("url").and_then(Value::as_str),
            ) {
                let snippet = item
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                out.push(SearchResult {
                    title: truncate_chars(title, 80),
                    url: url.to_string(),
                    snippet: truncate_chars(snippet, 260),
                });
            }
        }
    }
    Ok(out)
}

async fn search_tavily(http: &reqwest::Client, query: &str) -> Result<Vec<SearchResult>, String> {
    let key =
        secrets::load_api_key("tavily").ok_or_else(|| "Missing Tavily API key".to_string())?;
    let payload = json!({
        "api_key": key,
        "query": query,
        "search_depth": "basic",
        "max_results": 5,
        "include_answer": false
    });
    let resp = http
        .post("https://api.tavily.com/search")
        .json(&payload)
        .timeout(Duration::from_millis(2200))
        .send()
        .await
        .map_err(|e| format!("Tavily error: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Tavily HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    if let Some(arr) = val.get("results").and_then(Value::as_array) {
        for item in arr.iter().take(5) {
            if let (Some(title), Some(url)) = (
                item.get("title").and_then(Value::as_str),
                item.get("url").and_then(Value::as_str),
            ) {
                let snippet = item
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                out.push(SearchResult {
                    title: truncate_chars(title, 80),
                    url: url.to_string(),
                    snippet: truncate_chars(snippet, 260),
                });
            }
        }
    }
    Ok(out)
}

async fn search_serper(http: &reqwest::Client, query: &str) -> Result<Vec<SearchResult>, String> {
    let key =
        secrets::load_api_key("serper").ok_or_else(|| "Missing Serper API key".to_string())?;
    let payload = json!({ "q": query, "num": 5 });
    let resp = http
        .post("https://google.serper.dev/search")
        .header("X-API-KEY", key)
        .json(&payload)
        .timeout(Duration::from_millis(2200))
        .send()
        .await
        .map_err(|e| format!("Serper error: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Serper HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    if let Some(arr) = val.get("organic").and_then(Value::as_array) {
        for item in arr.iter().take(5) {
            if let (Some(title), Some(url)) = (
                item.get("title").and_then(Value::as_str),
                item.get("link").and_then(Value::as_str),
            ) {
                let snippet = item
                    .get("snippet")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                out.push(SearchResult {
                    title: truncate_chars(title, 80),
                    url: url.to_string(),
                    snippet: truncate_chars(snippet, 260),
                });
            }
        }
    }
    Ok(out)
}

async fn search_ddg_instant(
    http: &reqwest::Client,
    query: &str,
) -> Result<Vec<SearchResult>, String> {
    let url = reqwest::Url::parse_with_params(
        "https://api.duckduckgo.com/",
        &[
            ("q", query),
            ("format", "json"),
            ("no_html", "1"),
            ("skip_disambig", "1"),
        ],
    )
    .map_err(|e| format!("Invalid DuckDuckGo URL: {e}"))?;
    let resp = http
        .get(url)
        .header("User-Agent", "OpenCluely-Research/2.0")
        .timeout(Duration::from_millis(2000))
        .send()
        .await
        .map_err(|e| format!("DuckDuckGo API error: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("DuckDuckGo HTTP {}", resp.status()));
    }
    let body = resp.text().await.map_err(|e| e.to_string())?;
    Ok(parse_duckduckgo_instant_json(&body))
}

/// Fetches a safe public web page (such as a portfolio or docs link) and extracts plain text.
pub async fn fetch_url_snippet(http: &reqwest::Client, url: &str) -> Result<UrlSnippet, String> {
    if !is_safe_public_url(url) {
        return Err("Refused non-public or invalid URL".to_string());
    }
    let resp = http
        .get(url)
        .header("User-Agent", "OpenCluely-Research/2.0")
        .timeout(Duration::from_millis(2400))
        .send()
        .await
        .map_err(|e| format!("URL fetch failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("URL HTTP {}", resp.status()));
    }
    let raw = resp.text().await.map_err(|e| e.to_string())?;
    let lower = raw.to_ascii_lowercase();
    if lower.contains("cf-turnstile") || lower.contains("captcha") {
        return Err("Page gated by anti-bot challenge; skipped".to_string());
    }
    let title = reqwest::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| url.to_string());
    let body = strip_html_to_text(&raw, 3600);
    Ok(UrlSnippet {
        title,
        url: url.to_string(),
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ddg_json_parser_extracts_abstract_and_related_topics() {
        let json = r#"{
            "Heading": "Tauri",
            "AbstractText": "Tauri is a framework for building desktop apps with web frontends and Rust.",
            "AbstractURL": "https://tauri.app",
            "RelatedTopics": [
                { "Text": "Rust - systems programming language", "FirstURL": "https://rust-lang.org" }
            ]
        }"#;
        let out = parse_duckduckgo_instant_json(json);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].title, "Tauri");
        assert_eq!(out[1].url, "https://rust-lang.org");
    }

    #[test]
    fn ssrf_guard_blocks_private_and_loopback_hosts() {
        assert!(!is_safe_public_url("http://127.0.0.1:8080/secret"));
        assert!(!is_safe_public_url("http://192.168.1.5/admin"));
        assert!(!is_safe_public_url("http://localhost:1420"));
        assert!(!is_safe_public_url("file:///etc/passwd"));
        assert!(is_safe_public_url(
            "https://github.com/basharkhan7776/OpenCluely"
        ));
    }

    #[test]
    fn strip_html_removes_scripts_and_tags() {
        let html = "<html><head><style>body{}</style></head><body><script>alert(1)</script><h1>Hello</h1><p>World &amp; Friends</p></body></html>";
        let text = strip_html_to_text(html, 200);
        assert!(text.contains("Hello"));
        assert!(text.contains("World & Friends"));
        assert!(!text.contains("alert(1)"));
        assert!(!text.contains("body{}"));
    }
}
