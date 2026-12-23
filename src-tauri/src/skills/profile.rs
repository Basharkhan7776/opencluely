use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;
use tauri::{AppHandle, Manager};

pub const GITHUB_SYNC_START: &str = "<!-- GITHUB_SYNC_START -->";
pub const GITHUB_SYNC_END: &str = "<!-- GITHUB_SYNC_END -->";
const MAX_PERSON_MD_BYTES: usize = 256 * 1024;
pub const DEFAULT_PERSON_CONTEXT_CHARS: usize = 5000;

pub const DEFAULT_PERSON_TEMPLATE: &str = r#"# About Me
- Name: Bashar Khan
- Headline:
- Location:
- Experience:
- Target Roles:
- Core Stack:

# Links & Profiles
- Portfolio:
- GitHub: https://github.com/basharkhan7776
- X: https://x.com/_bashar_khan_
- LinkedIn:

# Key Projects
## Example Project
- Repo: https://github.com/basharkhan7776/OpenCluely
- Stack: Rust, Tauri v2, React 19, TypeScript
- How it works:
- Key decisions & impact:

# Work Experience
- Add roles, dates, responsibilities, and measurable outcomes here.

# Interview Style & Preferences
- Concise, direct, confident, first-person.
- Lead with the answer, then architecture/trade-offs or crisp code.

# Target Role / Job Description
- Paste target company, role, and JD notes here.
"#;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateProfile {
    pub resume_summary: String,
    pub target_role: String,
    pub job_description: String,
}

impl CandidateProfile {
    pub fn to_prompt_context(&self) -> String {
        let mut parts = Vec::new();
        if !self.target_role.trim().is_empty() {
            parts.push(format!("Target Role: {}", self.target_role.trim()));
        }
        if !self.resume_summary.trim().is_empty() {
            parts.push(format!(
                "Resume Highlights:\n{}",
                self.resume_summary.trim()
            ));
        }
        if !self.job_description.trim().is_empty() {
            parts.push(format!("Job Description:\n{}", self.job_description.trim()));
        }
        parts.join("\n\n")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PersonLinks {
    pub github_username: Option<String>,
    pub github_repos: Vec<String>,
    pub portfolio_url: Option<String>,
    pub all_urls: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonMdPayload {
    pub path: String,
    pub content: String,
    pub parsed_links: PersonLinks,
    pub char_count: usize,
    pub est_tokens: usize,
}

#[derive(Clone)]
struct CachedPersonMd {
    path: PathBuf,
    modified: Option<SystemTime>,
    content: String,
}

fn person_cache() -> &'static Mutex<Option<CachedPersonMd>> {
    static CACHE: OnceLock<Mutex<Option<CachedPersonMd>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn legacy_profile_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("failed resolving config dir: {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| format!("failed creating config dir: {e}"))?;
    Ok(dir.join("profile.json"))
}

pub fn person_md_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("failed resolving config dir: {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| format!("failed creating config dir: {e}"))?;
    Ok(dir.join("person.md"))
}

pub fn load_profile(app: &AppHandle) -> CandidateProfile {
    let Ok(path) = legacy_profile_path(app) else {
        return CandidateProfile::default();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return CandidateProfile::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_profile(app: &AppHandle, profile: &CandidateProfile) -> Result<(), String> {
    let path = legacy_profile_path(app)?;
    let raw = serde_json::to_string_pretty(profile).map_err(|e| e.to_string())?;
    fs::write(path, raw).map_err(|e| format!("failed saving profile: {e}"))
}

fn build_migrated_person_md(profile: &CandidateProfile) -> String {
    let mut md = DEFAULT_PERSON_TEMPLATE.to_string();
    let legacy = profile.to_prompt_context();
    if !legacy.trim().is_empty() {
        md.push_str("\n# Migrated Profile Notes\n");
        md.push_str(legacy.trim());
        md.push('\n');
    }
    md
}

fn atomic_write(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("failed creating dir: {e}"))?;
    }
    let tmp = path.with_extension("md.tmp");
    fs::write(&tmp, content).map_err(|e| format!("failed writing temp person.md: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("failed saving person.md: {e}"))
}

/// Ensures `person.md` exists (migrating legacy `profile.json` once) and returns its live content using an mtime cache.
pub fn load_person_md(app: &AppHandle) -> Result<(PathBuf, String), String> {
    let path = person_md_path(app)?;
    if !path.is_file() {
        let legacy = load_profile(app);
        let initial = build_migrated_person_md(&legacy);
        atomic_write(&path, &initial)?;
    }

    let modified = fs::metadata(&path).ok().and_then(|m| m.modified().ok());
    if let Ok(guard) = person_cache().lock()
        && let Some(cached) = guard.as_ref()
        && cached.path == path
        && cached.modified == modified
    {
        return Ok((path, cached.content.clone()));
    }

    let content =
        fs::read_to_string(&path).map_err(|e| format!("failed reading person.md: {e}"))?;
    if let Ok(mut guard) = person_cache().lock() {
        *guard = Some(CachedPersonMd {
            path: path.clone(),
            modified,
            content: content.clone(),
        });
    }
    Ok((path, content))
}

pub fn save_person_md(app: &AppHandle, content: &str) -> Result<PersonMdPayload, String> {
    if content.len() > MAX_PERSON_MD_BYTES {
        return Err(format!(
            "person.md exceeds {} KB limit",
            MAX_PERSON_MD_BYTES / 1024
        ));
    }
    let path = person_md_path(app)?;
    atomic_write(&path, content)?;
    let modified = fs::metadata(&path).ok().and_then(|m| m.modified().ok());
    if let Ok(mut guard) = person_cache().lock() {
        *guard = Some(CachedPersonMd {
            path: path.clone(),
            modified,
            content: content.to_string(),
        });
    }
    Ok(build_person_payload(&path, content))
}

pub fn build_person_payload(path: &Path, content: &str) -> PersonMdPayload {
    let char_count = content.chars().count();
    PersonMdPayload {
        path: path.to_string_lossy().into_owned(),
        content: content.to_string(),
        parsed_links: parse_person_links(content),
        char_count,
        est_tokens: char_count.div_ceil(4),
    }
}

fn clean_url_token(raw: &str) -> String {
    raw.trim()
        .trim_end_matches([')', ']', ',', ';', '.', '>', '"', '\''])
        .to_string()
}

/// Extracts GitHub username, `owner/repo` slugs, and portfolio URL from `person.md`.
pub fn parse_person_links(md: &str) -> PersonLinks {
    let mut github_username: Option<String> = None;
    let mut repos: Vec<String> = Vec::new();
    let mut seen_repos = HashSet::new();
    let mut portfolio_url: Option<String> = None;
    let mut all_urls: Vec<String> = Vec::new();
    let mut seen_urls = HashSet::new();

    for line in md.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        for tok in trimmed.split_whitespace() {
            if let Some(pos) = tok.find("https://").or_else(|| tok.find("http://")) {
                let url = clean_url_token(&tok[pos..]);
                if url.len() <= 8 {
                    continue;
                }
                if seen_urls.insert(url.clone()) {
                    all_urls.push(url.clone());
                }
                if lower.starts_with("- portfolio:") && portfolio_url.is_none() {
                    portfolio_url = Some(url.clone());
                }
                if let Some(rest) = url
                    .strip_prefix("https://github.com/")
                    .or_else(|| url.strip_prefix("http://github.com/"))
                {
                    let segs: Vec<&str> = rest
                        .split('/')
                        .filter(|s| !s.is_empty() && !s.starts_with('?') && !s.starts_with('#'))
                        .collect();
                    if let Some(owner) = segs.first() {
                        let clean_owner = owner.trim();
                        if !clean_owner.is_empty()
                            && !matches!(
                                clean_owner.to_ascii_lowercase().as_str(),
                                "topics" | "orgs" | "features" | "settings" | "explore"
                            )
                        {
                            if github_username.is_none()
                                && (segs.len() == 1 || lower.contains("github:"))
                            {
                                github_username = Some(clean_owner.to_string());
                            }
                            if segs.len() >= 2 {
                                let repo = segs[1].trim_end_matches(".git");
                                if !repo.is_empty() {
                                    let slug = format!("{clean_owner}/{repo}");
                                    if seen_repos.insert(slug.to_ascii_lowercase()) {
                                        repos.push(slug);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if github_username.is_none()
        && let Some(first_repo) = repos.first()
        && let Some((owner, _)) = first_repo.split_once('/')
    {
        github_username = Some(owner.to_string());
    }

    PersonLinks {
        github_username,
        github_repos: repos,
        portfolio_url,
        all_urls,
    }
}

/// Strips accidental outer ```markdown / ```md / ``` code fences returned by an LLM or harness.
pub fn extract_markdown_document(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(after_open) = trimmed.strip_prefix("```") {
        let rest = after_open
            .split_once('\n')
            .map(|(_, body)| body)
            .unwrap_or(after_open);
        if let Some(without_close) = rest.trim_end().strip_suffix("```") {
            return without_close.trim().to_string();
        }
    }
    trimmed.to_string()
}

/// Preserves any existing delimited GitHub sync block if synthesized Markdown omitted it.
pub fn preserve_synced_github_block(existing: &str, generated: &str) -> String {
    if generated.contains(GITHUB_SYNC_START) && generated.contains(GITHUB_SYNC_END) {
        return format!("{}\n", generated.trim());
    }
    if let (Some(start), Some(end)) = (
        existing.find(GITHUB_SYNC_START),
        existing.find(GITHUB_SYNC_END),
    ) && start < end
    {
        let block = &existing[start..end + GITHUB_SYNC_END.len()];
        return format!("{}\n\n{block}\n", generated.trim_end());
    }
    format!("{}\n", generated.trim())
}

/// Parses an interviewer turn reply, treating a leading `READY:` marker as completion.
pub fn parse_interviewer_reply(raw: &str) -> (bool, String) {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("READY:") {
        let msg = rest.trim();
        (
            true,
            if msg.is_empty() {
                "I have enough context to build your person.md now. Click Build person.md to save it, or add more details."
                    .to_string()
            } else {
                msg.to_string()
            },
        )
    } else {
        (false, trimmed.to_string())
    }
}

pub fn build_persona_interviewer_prompt(current_md: &str) -> String {
    let mut prompt = String::from(
        "You are an intelligent onboarding interviewer building the user's personal `person.md` context file for live technical and behavioral interviews.\n\
         Ask EXACTLY ONE short, sharp, conversational question at a time to learn about the user.\n\
         Do NOT repeat facts already present in their current `person.md` or earlier answers.\n\
         Cover gaps naturally in this order:\n\
         1. Name, current headline/role, years of experience, core tech stack, target roles.\n\
         2. Portfolio URL, GitHub profile URL, and key links.\n\
         3. Top 2-3 flagship projects (what each does, stack, how it works under the hood, key trade-offs/impact).\n\
         4. Work experience highlights, proudest achievements, and concrete metrics (only what the user gives).\n\
         5. Speaking/interview style preferences and any active target company/job description.\n\
         Keep every question under 2 sentences with zero preamble or filler.\n\
         Once you have gathered enough solid details across these areas (usually 4-6 user answers), start your reply with `READY:` followed by a 1-sentence summary inviting them to click **Build person.md** (or share anything else).",
    );
    if !current_md.trim().is_empty() {
        prompt.push_str("\n\n## Current `person.md`\n");
        let sliced: String = current_md.trim().chars().take(4500).collect();
        prompt.push_str(&sliced);
    }
    prompt
}

pub fn build_persona_synthesize_prompt(current_md: &str) -> String {
    let mut prompt = String::from(
        "You are compiling the user's personal `person.md` file for an AI interview copilot.\n\
         Merge all facts from the existing `person.md`, the user's raw knowledge notes, and the Q&A transcript into one crisp, clean, well-structured Markdown document.\n\
         Use these canonical headings where applicable:\n\
         # About Me\n\
         # Links & Profiles\n\
         # Key Projects\n\
         # Work Experience\n\
         # Interview Style & Preferences\n\
         # Target Role / Job Description\n\
         Rules:\n\
         - NEVER invent employers, metrics, projects, URLs, degrees, or technologies not explicitly supplied by the user or existing `person.md`.\n\
         - Remove empty placeholder lines once real info replaces them.\n\
         - Keep bullets tight, factual, and high-signal so retrieval stays fast during live interviews.\n\
         - Preserve any `<!-- GITHUB_SYNC_START --> ... <!-- GITHUB_SYNC_END -->` block verbatim if present.\n\
         - Output ONLY the final Markdown document with no conversational intro, outro, or wrapping code fences.",
    );
    if !current_md.trim().is_empty() {
        prompt.push_str("\n\n## Existing `person.md`\n");
        let sliced: String = current_md.trim().chars().take(6000).collect();
        prompt.push_str(&sliced);
    }
    prompt
}

/// Replaces or appends the delimited auto-synced GitHub projects block without touching manual sections.
pub fn merge_synced_github_section(existing: &str, generated_markdown: &str) -> String {
    let wrapped = format!(
        "{GITHUB_SYNC_START}\n## Synced GitHub Projects\n\n{}\n{GITHUB_SYNC_END}",
        generated_markdown.trim()
    );
    if let (Some(start), Some(end)) = (
        existing.find(GITHUB_SYNC_START),
        existing.find(GITHUB_SYNC_END),
    ) && start < end
    {
        let after_end = end + GITHUB_SYNC_END.len();
        return format!(
            "{}{}{wrapped}{}",
            existing[..start].trim_end(),
            if start > 0 { "\n\n" } else { "" },
            &existing[after_end..]
        );
    }
    let trimmed = existing.trim_end();
    if trimmed.is_empty() {
        format!("{wrapped}\n")
    } else {
        format!("{trimmed}\n\n{wrapped}\n")
    }
}

fn tokenize_keywords(text: &str) -> HashSet<String> {
    const STOP: &[&str] = &[
        "the", "and", "for", "with", "how", "what", "why", "who", "this", "that", "from", "are",
        "was", "were", "have", "has", "had", "about", "your", "you", "can", "does", "did", "tell",
        "walk", "through", "project", "projects", "work", "into", "over", "explain", "make",
        "using", "used", "built",
    ];
    let stop: HashSet<&str> = STOP.iter().copied().collect();
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.len() >= 2 && !stop.contains(s.as_str()))
        .collect()
}

/// Compacts `person.md` to fit within `max_chars`, always keeping core sections and ranking projects by query relevance.
pub fn compact_person_context(md: &str, query: &str, max_chars: usize) -> String {
    let trimmed = md.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }

    let mut always_blocks: Vec<String> = Vec::new();
    let mut ranked_blocks: Vec<(usize, usize, String)> = Vec::new();
    let query_tokens = tokenize_keywords(query);

    let mut cur_heading = String::new();
    let mut cur_lines: Vec<&str> = Vec::new();
    let mut order: usize = 0;

    let flush = |heading: &str,
                 lines: &[&str],
                 order_idx: &mut usize,
                 always: &mut Vec<String>,
                 ranked: &mut Vec<(usize, usize, String)>| {
        let block = lines.join("\n").trim().to_string();
        if block.is_empty() {
            return;
        }
        let h_lower = heading.to_ascii_lowercase();
        let is_core = h_lower.contains("about me")
            || h_lower.contains("links")
            || h_lower.contains("interview style")
            || h_lower.contains("preferences")
            || h_lower.contains("target role")
            || h_lower.contains("job description");
        if is_core {
            always.push(block);
        } else {
            let block_tokens = tokenize_keywords(&block);
            let score = query_tokens.intersection(&block_tokens).count();
            ranked.push((score, *order_idx, block));
        }
        *order_idx += 1;
    };

    for line in trimmed.lines() {
        let is_section = line.starts_with("# ") || line.starts_with("## ");
        if is_section && !cur_lines.is_empty() {
            flush(
                &cur_heading,
                &cur_lines,
                &mut order,
                &mut always_blocks,
                &mut ranked_blocks,
            );
            cur_lines.clear();
        }
        if is_section {
            cur_heading = line.to_string();
        }
        cur_lines.push(line);
    }
    flush(
        &cur_heading,
        &cur_lines,
        &mut order,
        &mut always_blocks,
        &mut ranked_blocks,
    );

    ranked_blocks.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let mut out = String::new();
    for block in always_blocks {
        if out.chars().count() + block.chars().count() + 2 > max_chars {
            let remaining = max_chars.saturating_sub(out.chars().count());
            if remaining > 64 {
                if !out.is_empty() {
                    out.push_str("\n\n");
                }
                let sliced: String = block.chars().take(remaining).collect();
                out.push_str(&sliced);
            }
            return out.trim().to_string();
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(&block);
    }

    for (_, _, block) in ranked_blocks {
        if out.chars().count() + block.chars().count() + 2 > max_chars {
            continue;
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(&block);
    }

    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_person_links_extracts_username_repos_and_portfolio() {
        let md = "\
# Links & Profiles
- Portfolio: https://basharkhan.dev
- GitHub: https://github.com/basharkhan7776
# Key Projects
- Repo: https://github.com/basharkhan7776/OpenCluely
- Repo: https://github.com/basharkhan7776/OtherApp.git
";
        let links = parse_person_links(md);
        assert_eq!(links.github_username.as_deref(), Some("basharkhan7776"));
        assert_eq!(
            links.portfolio_url.as_deref(),
            Some("https://basharkhan.dev")
        );
        assert_eq!(
            links.github_repos,
            vec!["basharkhan7776/OpenCluely", "basharkhan7776/OtherApp"]
        );
    }

    #[test]
    fn merge_synced_github_section_preserves_handwritten_content() {
        let manual = "# About Me\n- Name: Bashar Khan\n";
        let first = merge_synced_github_section(manual, "## Repo A\nRust app");
        assert!(first.contains("Name: Bashar Khan"));
        assert!(first.contains("Repo A"));

        let second = merge_synced_github_section(&first, "## Repo B\nGo service");
        assert!(second.contains("Name: Bashar Khan"));
        assert!(!second.contains("Repo A"));
        assert!(second.contains("Repo B"));
    }

    #[test]
    fn compact_person_context_keeps_core_and_prefers_matching_projects() {
        let mut md = String::from("# About Me\n- Name: Bashar Khan\n\n");
        md.push_str("## Cooking App\n");
        md.push_str(&"recipes pasta ".repeat(120));
        md.push_str("\n\n## Rust Telemetry Proxy\nBuilt async tokio websocket proxy in Rust.\n");
        let compact = compact_person_context(&md, "Tell me about your Rust proxy", 450);
        assert!(compact.contains("Bashar Khan"));
        assert!(compact.contains("Rust Telemetry Proxy"));
        assert!(compact.chars().count() <= 450);
    }

    #[test]
    fn extract_markdown_and_preserve_github_sync_work_cleanly() {
        let fenced = "```markdown\n# About Me\n- Name: Bashar Khan\n```";
        assert_eq!(
            extract_markdown_document(fenced),
            "# About Me\n- Name: Bashar Khan"
        );

        let existing = format!(
            "# About Me\nOld\n\n{GITHUB_SYNC_START}\n## Synced\nRepoX\n{GITHUB_SYNC_END}\n"
        );
        let generated = "# About Me\n- Name: Bashar Khan";
        let merged = preserve_synced_github_block(&existing, generated);
        assert!(merged.contains("Name: Bashar Khan"));
        assert!(merged.contains("RepoX"));
        assert!(merged.contains(GITHUB_SYNC_START));
    }

    #[test]
    fn parse_interviewer_reply_detects_ready_prefix() {
        let (done, msg) = parse_interviewer_reply("READY: Ready to generate your person.md.");
        assert!(done);
        assert_eq!(msg, "Ready to generate your person.md.");

        let (done2, msg2) = parse_interviewer_reply("What is your flagship project?");
        assert!(!done2);
        assert_eq!(msg2, "What is your flagship project?");
    }
}
