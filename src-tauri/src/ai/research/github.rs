use super::SourceRef;
use crate::config::secrets;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const GITHUB_CACHE_TTL: Duration = Duration::from_secs(900);
const MAX_TREE_PATHS: usize = 160;
const MAX_FILE_CHARS: usize = 3200;
const MAX_README_CHARS: usize = 2800;

#[derive(Debug, Clone)]
pub struct RepoContext {
    pub markdown: String,
    pub sources: Vec<SourceRef>,
}

#[derive(Clone)]
struct CachedRepoMeta {
    fetched_at: Instant,
    default_branch: String,
    description: String,
    language: String,
    topics: Vec<String>,
    readme: String,
    tree_paths: Vec<String>,
}

fn repo_cache() -> &'static Mutex<HashMap<String, CachedRepoMeta>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedRepoMeta>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn github_get(http: &reqwest::Client, url: &str) -> reqwest::RequestBuilder {
    let mut req = http
        .get(url)
        .header("User-Agent", "OpenCluely-Research/2.0")
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_millis(2400));
    if let Some(tok) = secrets::load_api_key("github_token") {
        req = req.bearer_auth(tok);
    }
    req
}

pub fn parse_github_repo_slug(input: &str) -> Option<String> {
    let trimmed = input.trim();
    let rest = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))
        .or_else(|| trimmed.strip_prefix("github.com/"))
        .unwrap_or(trimmed);
    let mut parts = rest
        .split('/')
        .filter(|s| !s.is_empty() && !s.starts_with('?') && !s.starts_with('#'));
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim().trim_end_matches(".git");
    if owner.is_empty()
        || repo.is_empty()
        || owner.contains(':')
        || owner.contains(' ')
        || repo.contains(' ')
        || matches!(
            owner.to_ascii_lowercase().as_str(),
            "topics" | "orgs" | "features" | "settings" | "explore" | "users"
        )
    {
        return None;
    }
    Some(format!("{owner}/{repo}"))
}

pub fn is_interesting_source_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    for skip in [
        "node_modules/",
        "target/",
        "dist/",
        "build/",
        ".git/",
        "vendor/",
        "__pycache__/",
        ".next/",
    ] {
        if lower.contains(skip) {
            return false;
        }
    }
    let file_name = lower.rsplit('/').next().unwrap_or(&lower);
    if matches!(
        file_name,
        "cargo.lock" | "bun.lock" | "package-lock.json" | "yarn.lock" | "pnpm-lock.yaml"
    ) {
        return false;
    }
    for skip_ext in [
        ".png", ".jpg", ".jpeg", ".webp", ".gif", ".ico", ".svg", ".woff", ".woff2", ".ttf",
        ".pdf", ".zip", ".tar", ".gz", ".exe", ".dll", ".so", ".bin", ".map", ".min.js",
    ] {
        if lower.ends_with(skip_ext) {
            return false;
        }
    }
    true
}

pub fn select_relevant_paths(paths: &[String], query: &str, max_files: usize) -> Vec<String> {
    let tokens: HashSet<String> = query
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.len() >= 3)
        .collect();

    let mut scored: Vec<(usize, usize, &String)> = paths
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            let lower = p.to_ascii_lowercase();
            let mut score = 0usize;
            for tok in &tokens {
                if lower.contains(tok.as_str()) {
                    score += 4;
                }
            }
            if lower.ends_with("package.json") || lower.ends_with("cargo.toml") {
                score += 2;
            }
            if lower.ends_with("main.rs")
                || lower.ends_with("lib.rs")
                || lower.ends_with("app.tsx")
                || lower.ends_with("index.ts")
                || lower.ends_with("main.py")
                || lower.ends_with("main.go")
            {
                score += 1;
            }
            (score, idx, p)
        })
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(max_files)
        .map(|(_, _, p)| p.clone())
        .collect()
}

async fn load_or_fetch_repo_meta(
    http: &reqwest::Client,
    slug: &str,
) -> Result<CachedRepoMeta, String> {
    let key = slug.to_ascii_lowercase();
    if let Ok(guard) = repo_cache().lock()
        && let Some(cached) = guard.get(&key)
        && cached.fetched_at.elapsed() < GITHUB_CACHE_TTL
    {
        return Ok(cached.clone());
    }

    let meta_url = format!("https://api.github.com/repos/{slug}");
    let readme_url = format!("https://api.github.com/repos/{slug}/readme");

    let (meta_res, readme_res) = tokio::join!(
        github_get(http, &meta_url).send(),
        github_get(http, &readme_url).send()
    );

    let meta_resp = meta_res.map_err(|e| format!("GitHub repo request failed: {e}"))?;
    if !meta_resp.status().is_success() {
        return Err(format!("GitHub HTTP {} for `{slug}`", meta_resp.status()));
    }
    let meta_json: Value = meta_resp.json().await.map_err(|e| e.to_string())?;

    let default_branch = meta_json["default_branch"]
        .as_str()
        .unwrap_or("main")
        .to_string();
    let description = meta_json["description"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let language = meta_json["language"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let topics = meta_json["topics"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let readme = if let Ok(r) = readme_res
        && r.status().is_success()
        && let Ok(j) = r.json::<Value>().await
        && let Some(b64) = j.get("content").and_then(Value::as_str)
    {
        let cleaned = b64.replace('\n', "");
        BASE64
            .decode(cleaned)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .map(|s| s.chars().take(MAX_README_CHARS).collect::<String>())
            .unwrap_or_default()
    } else {
        String::new()
    };

    let tree_url =
        format!("https://api.github.com/repos/{slug}/git/trees/{default_branch}?recursive=1");
    let tree_paths = if let Ok(t) = github_get(http, &tree_url).send().await
        && t.status().is_success()
        && let Ok(j) = t.json::<Value>().await
        && let Some(arr) = j.get("tree").and_then(Value::as_array)
    {
        arr.iter()
            .filter(|e| e.get("type").and_then(Value::as_str) == Some("blob"))
            .filter_map(|e| e.get("path").and_then(Value::as_str))
            .filter(|p| is_interesting_source_path(p))
            .take(MAX_TREE_PATHS)
            .map(str::to_string)
            .collect()
    } else {
        Vec::new()
    };

    let cached = CachedRepoMeta {
        fetched_at: Instant::now(),
        default_branch,
        description,
        language,
        topics,
        readme,
        tree_paths,
    };

    if let Ok(mut guard) = repo_cache().lock() {
        guard.insert(key, cached.clone());
    }
    Ok(cached)
}

pub async fn inspect_repo(
    http: &reqwest::Client,
    slug: &str,
    query: &str,
) -> Result<RepoContext, String> {
    let meta = load_or_fetch_repo_meta(http, slug).await?;
    let picked = select_relevant_paths(&meta.tree_paths, query, 3);

    let mut file_futs = Vec::new();
    for path in &picked {
        let raw_url = format!(
            "https://raw.githubusercontent.com/{slug}/{}/{}",
            meta.default_branch, path
        );
        let client = http.clone();
        let path_owned = path.clone();
        file_futs.push(async move {
            let mut req = client
                .get(&raw_url)
                .header("User-Agent", "OpenCluely-Research/2.0")
                .timeout(Duration::from_millis(1800));
            if let Some(tok) = secrets::load_api_key("github_token") {
                req = req.bearer_auth(tok);
            }
            let resp = req.send().await.ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let text = resp.text().await.ok()?;
            let snippet: String = text.chars().take(MAX_FILE_CHARS).collect();
            Some((path_owned, snippet))
        });
    }

    let files = futures_util::future::join_all(file_futs).await;

    let mut md = format!("### GitHub Repo: `{slug}`\n");
    if !meta.description.is_empty() {
        md.push_str(&format!("- Description: {}\n", meta.description));
    }
    if !meta.language.is_empty() {
        md.push_str(&format!("- Primary language: {}\n", meta.language));
    }
    if !meta.topics.is_empty() {
        md.push_str(&format!("- Topics: {}\n", meta.topics.join(", ")));
    }
    if !meta.tree_paths.is_empty() {
        let sample: Vec<&str> = meta
            .tree_paths
            .iter()
            .take(40)
            .map(String::as_str)
            .collect();
        md.push_str(&format!("- Key files: {}\n", sample.join(", ")));
    }
    if !meta.readme.is_empty() {
        md.push_str(&format!("\n#### README excerpt\n{}\n", meta.readme.trim()));
    }

    let mut sources = vec![SourceRef {
        title: slug.to_string(),
        url: format!("https://github.com/{slug}"),
        kind: "github".to_string(),
    }];

    for (path, content) in files.into_iter().flatten() {
        md.push_str(&format!("\n#### File `{path}`\n```\n{content}\n```\n"));
        sources.push(SourceRef {
            title: format!("{slug}/{path}"),
            url: format!(
                "https://github.com/{slug}/blob/{}/{path}",
                meta.default_branch
            ),
            kind: "github".to_string(),
        });
    }

    Ok(RepoContext {
        markdown: md.trim_end().to_string(),
        sources,
    })
}

/// Fetches a GitHub user's top non-fork repos and README summaries for `person.md` sync.
pub async fn sync_github_profile_repos(
    http: &reqwest::Client,
    username: &str,
) -> Result<(usize, String), String> {
    let clean_user = username
        .trim()
        .trim_start_matches('@')
        .trim_start_matches("https://github.com/")
        .trim_end_matches('/');
    if clean_user.is_empty() {
        return Err("Enter a GitHub username first (or add it to person.md)".to_string());
    }

    let url = format!("https://api.github.com/users/{clean_user}/repos?sort=pushed&per_page=15");
    let resp = github_get(http, &url)
        .send()
        .await
        .map_err(|e| format!("GitHub repos request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub API HTTP {} while syncing `{clean_user}`",
            resp.status()
        ));
    }
    let arr = resp
        .json::<Value>()
        .await
        .map_err(|e| format!("GitHub JSON parse error: {e}"))?;
    let list = arr
        .as_array()
        .ok_or_else(|| "Unexpected GitHub response format".to_string())?;

    let mut sections = Vec::new();
    for repo in list
        .iter()
        .filter(|r| !r["fork"].as_bool().unwrap_or(false))
        .take(10)
    {
        let name = repo["name"].as_str().unwrap_or_default();
        let full_name = repo["full_name"].as_str().unwrap_or_default();
        let html_url = repo["html_url"].as_str().unwrap_or_default();
        let desc = repo["description"].as_str().unwrap_or_default();
        let lang = repo["language"].as_str().unwrap_or("Mixed");
        let stars = repo["stargazers_count"].as_u64().unwrap_or(0);
        let topics = repo["topics"]
            .as_array()
            .map(|t| {
                t.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();

        if name.is_empty() || html_url.is_empty() {
            continue;
        }
        let mut entry = format!("### {name}\n- Repo: {html_url}\n- Stack: {lang} · Stars: {stars}");
        if !topics.is_empty() {
            entry.push_str(&format!("\n- Topics: {topics}"));
        }
        if !desc.trim().is_empty() {
            entry.push_str(&format!("\n- Summary: {}", desc.trim()));
        }
        if !full_name.is_empty() {
            entry.push_str(&format!("\n- Full name: {full_name}"));
        }
        sections.push(entry);
    }

    if sections.is_empty() {
        return Err(format!(
            "No public non-fork repositories found for `{clean_user}`"
        ));
    }

    Ok((sections.len(), sections.join("\n\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_github_repo_slug_handles_urls_and_ignores_non_repos() {
        assert_eq!(
            parse_github_repo_slug("https://github.com/basharkhan7776/OpenCluely").as_deref(),
            Some("basharkhan7776/OpenCluely")
        );
        assert_eq!(
            parse_github_repo_slug("https://github.com/owner/repo.git").as_deref(),
            Some("owner/repo")
        );
        assert!(parse_github_repo_slug("https://github.com/basharkhan7776").is_none());
        assert!(parse_github_repo_slug("https://example.com/a/b").is_none());
    }

    #[test]
    fn filters_build_artifacts_and_ranks_matching_source_files() {
        assert!(!is_interesting_source_path("node_modules/react/index.js"));
        assert!(!is_interesting_source_path("src-tauri/target/debug/app"));
        assert!(!is_interesting_source_path("bun.lock"));
        assert!(is_interesting_source_path(
            "src/components/ErrorToastStack.tsx"
        ));

        let paths = vec![
            "src/windows/Onboarding.tsx".to_string(),
            "src/stores/toast.ts".to_string(),
            "src-tauri/src/lib.rs".to_string(),
        ];
        let picked = select_relevant_paths(&paths, "how does toast deduplication work", 2);
        assert_eq!(picked[0], "src/stores/toast.ts");
    }
}
