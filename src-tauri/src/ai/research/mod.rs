pub mod github;
pub mod intent;
pub mod search;

use crate::config::settings::{AppSettings, LlmProviderId, WebSearchProvider};
use crate::skills::profile::PersonLinks;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use tracing::warn;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceRef {
    pub title: String,
    pub url: String,
    pub kind: String,
}

#[derive(Debug, Clone, Default)]
pub struct ResearchContext {
    pub context_block: String,
    pub sources: Vec<SourceRef>,
    pub elapsed_ms: u64,
    pub used_web: bool,
    pub used_github: bool,
    pub enable_google_search: bool,
}

fn primary_route_is_gemini(settings: &AppSettings) -> bool {
    let first_enabled = settings.routes.iter().find(|r| r.enabled);
    matches!(
        first_enabled.map(|r| r.provider),
        Some(LlmProviderId::Gemini)
    )
}

/// Runs fast heuristic intent classification and bounded parallel web/GitHub context fetches.
pub async fn gather_research_context<F>(
    http: &reqwest::Client,
    settings: &AppSettings,
    person_links: &PersonLinks,
    query: &str,
    mut on_status: F,
) -> ResearchContext
where
    F: FnMut(&str),
{
    let started = Instant::now();
    let intent = intent::classify(query, person_links);
    let allow_web =
        settings.web_search_enabled && settings.web_search_provider != WebSearchProvider::Off;
    let want_web = allow_web && intent.needs_web;
    let want_github = settings.github_research_enabled && !intent.github_repos.is_empty();
    let want_urls = allow_web && !intent.urls.is_empty();

    let use_gemini_grounding = want_web
        && matches!(
            settings.web_search_provider,
            WebSearchProvider::Auto | WebSearchProvider::GeminiGrounding
        )
        && primary_route_is_gemini(settings);

    if !want_web && !want_github && !want_urls {
        return ResearchContext::default();
    }

    let mut ctx = ResearchContext {
        enable_google_search: use_gemini_grounding,
        used_web: use_gemini_grounding,
        ..Default::default()
    };

    let run_external_search = want_web && !use_gemini_grounding;
    if run_external_search && want_github {
        on_status(&format!(
            "Searching web & reading {}…",
            intent.github_repos[0]
        ));
    } else if want_github {
        on_status(&format!("Reading GitHub {}…", intent.github_repos[0]));
    } else if run_external_search {
        on_status("Searching web…");
    } else if want_urls {
        on_status("Reading linked page…");
    } else if use_gemini_grounding {
        on_status("Searching Google…");
    }

    let budget = Duration::from_millis(settings.research_timeout_ms.clamp(500, 6000));
    let mut sections: Vec<String> = Vec::new();

    let web_fut = async {
        if !run_external_search {
            return None;
        }
        match search::search_web(http, settings.web_search_provider, query).await {
            Ok(results) if !results.is_empty() => Some(results),
            Ok(_) => None,
            Err(err) => {
                warn!(error = %err, "web search skipped");
                None
            }
        }
    };

    let url_fut = async {
        if !want_urls {
            return Vec::new();
        }
        let mut out = Vec::new();
        for url in intent.urls.iter().take(2) {
            match search::fetch_url_snippet(http, url).await {
                Ok(snippet) => out.push(snippet),
                Err(err) => warn!(url = %url, error = %err, "url fetch skipped"),
            }
        }
        out
    };

    let gh_fut = async {
        if !want_github {
            return Vec::new();
        }
        let mut out = Vec::new();
        for slug in intent.github_repos.iter().take(2) {
            match github::inspect_repo(http, slug, query).await {
                Ok(repo_ctx) => out.push(repo_ctx),
                Err(err) => warn!(repo = %slug, error = %err, "github repo inspect skipped"),
            }
        }
        out
    };

    let joined =
        tokio::time::timeout(budget, async { tokio::join!(web_fut, url_fut, gh_fut) }).await;

    if let Ok((maybe_web, url_snippets, repos)) = joined {
        if let Some(results) = maybe_web {
            ctx.used_web = true;
            let mut block = String::from("### Web Search Results\n");
            for r in results.into_iter().take(5) {
                block.push_str(&format!("- [{}]({}): {}\n", r.title, r.url, r.snippet));
                ctx.sources.push(SourceRef {
                    title: r.title,
                    url: r.url,
                    kind: "web".to_string(),
                });
            }
            sections.push(block.trim_end().to_string());
        }

        for snip in url_snippets {
            ctx.used_web = true;
            sections.push(format!(
                "### Page Excerpt: {}\nSource: {}\n{}",
                snip.title, snip.url, snip.body
            ));
            ctx.sources.push(SourceRef {
                title: snip.title,
                url: snip.url,
                kind: "portfolio".to_string(),
            });
        }

        for repo in repos {
            ctx.used_github = true;
            sections.push(repo.markdown);
            for src in repo.sources {
                ctx.sources.push(src);
            }
        }
    } else {
        warn!(
            timeout_ms = budget.as_millis() as u64,
            "research timed out; proceeding directly to LLM stream"
        );
    }

    ctx.context_block = sections.join("\n\n");
    ctx.elapsed_ms = started.elapsed().as_millis() as u64;
    ctx
}
