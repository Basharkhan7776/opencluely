use super::github::parse_github_repo_slug;
use crate::skills::profile::PersonLinks;
use std::collections::HashSet;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResearchIntent {
    pub needs_web: bool,
    pub github_repos: Vec<String>,
    pub urls: Vec<String>,
}

fn clean_url(tok: &str) -> String {
    tok.trim()
        .trim_end_matches([')', ']', ',', ';', '.', '>', '"', '\''])
        .to_string()
}

/// Pure-Rust zero-LLM intent router (< 1ms) deciding whether web search or GitHub inspection helps.
pub fn classify(query: &str, person_links: &PersonLinks) -> ResearchIntent {
    let lower = query.to_ascii_lowercase();
    let mut github_repos = Vec::new();
    let mut seen_repos = HashSet::new();
    let mut urls = Vec::new();
    let mut seen_urls = HashSet::new();

    for tok in query.split_whitespace() {
        if let Some(pos) = tok.find("https://").or_else(|| tok.find("http://")) {
            let url = clean_url(&tok[pos..]);
            if let Some(slug) = parse_github_repo_slug(&url) {
                if seen_repos.insert(slug.to_ascii_lowercase()) {
                    github_repos.push(slug);
                }
            } else if url.len() > 10 && seen_urls.insert(url.clone()) {
                urls.push(url);
            }
        }
    }

    for slug in &person_links.github_repos {
        if let Some((_, repo_name)) = slug.split_once('/') {
            let needle = repo_name.to_ascii_lowercase();
            if needle.len() >= 3
                && lower.contains(&needle)
                && seen_repos.insert(slug.to_ascii_lowercase())
            {
                github_repos.push(slug.clone());
            }
        }
    }

    let mentions_own_work = [
        "my project",
        "my repo",
        "my github",
        "my codebase",
        "in my code",
        "walk me through my",
        "my app",
        "my open source",
    ]
    .iter()
    .any(|p| lower.contains(p));

    if mentions_own_work && github_repos.is_empty() {
        for slug in person_links.github_repos.iter().take(2) {
            if seen_repos.insert(slug.to_ascii_lowercase()) {
                github_repos.push(slug.clone());
            }
        }
    }

    if lower.contains("portfolio")
        && let Some(portfolio) = &person_links.portfolio_url
        && seen_urls.insert(portfolio.clone())
    {
        urls.push(portfolio.clone());
    }

    let web_cues = [
        "latest",
        "today",
        "current version",
        "newest",
        "recent release",
        "release notes",
        "changelog",
        "pricing",
        "benchmark",
        "news",
        "search ",
        "google ",
        "look up",
        "official docs",
        "2025",
        "2026",
        "2027",
        "right now",
        "who is the current",
        "stock price",
        "weather",
    ];
    let needs_web = web_cues.iter().any(|cue| lower.contains(cue));

    ResearchIntent {
        needs_web,
        github_repos,
        urls,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_direct_web_and_github_queries_accurately() {
        let links = PersonLinks {
            github_username: Some("basharkhan7776".to_string()),
            github_repos: vec!["basharkhan7776/OpenCluely".to_string()],
            portfolio_url: Some("https://basharkhan.dev".to_string()),
            all_urls: Vec::new(),
        };

        let direct = classify("Reverse a linked list in O(n) time and O(1) space", &links);
        assert!(!direct.needs_web);
        assert!(direct.github_repos.is_empty());
        assert!(direct.urls.is_empty());

        let web = classify("What is the latest stable Tauri release in 2026?", &links);
        assert!(web.needs_web);

        let gh = classify("How does toast deduplication work in OpenCluely?", &links);
        assert_eq!(gh.github_repos, vec!["basharkhan7776/OpenCluely"]);

        let portfolio = classify("Summarize my portfolio site", &links);
        assert_eq!(portfolio.urls, vec!["https://basharkhan.dev"]);

        let explicit = classify("Explain https://github.com/tokio-rs/tokio runtime", &links);
        assert_eq!(explicit.github_repos, vec!["tokio-rs/tokio"]);
    }
}
