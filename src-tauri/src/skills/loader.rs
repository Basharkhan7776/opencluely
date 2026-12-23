use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub const DEFAULT_RESPONSE_STYLE_PROMPT: &str = "\
- For non-coding questions (behavioral, project walkthroughs, system design, conceptual, research, and live-call answers), write in short, natural, speakable **paragraphs** (para-wise) that flow straight from point to point.\n\
- NEVER format answers with labeled bullet prefixes like `- Subtopic: ...`, `- Situation: ...`, `- Approach: ...`, or `**Topic:** ...`.\n\
- Weave concrete facts and numbers directly into clean sentences (or plain concise dashes without any `Label:` prefix when listing quick items, e.g. `- Shipped a Rust proxy handling 200+ concurrent streams`).";

/// Returns the fast, universal auto-detect interview & meeting copilot prompt.
pub fn universal_auto_prompt() -> String {
    "You are a fast, sharp, general-purpose interview and meeting copilot.\n\
     Automatically detect what the user is asking from the prompt, screen, voice transcript, and context — never ask the user to pick a mode or language.\n\
     Lead with the direct answer immediately with zero filler intros:\n\
     - Coding, algorithms, or debugging: infer the language from the question, screen, or candidate profile (otherwise choose the most idiomatic language). Give a 2-bullet intuition, clean optimal code, and exact Time & Space complexity.\n\
     - System design or architecture: cover requirements/scale briefly, core components, data flow, storage/caching, bottlenecks, and trade-offs.\n\
     - SQL or data queries: lead with clean production SQL (CTEs/window functions where helpful) plus brief index/edge-case notes.\n\
     - Quiz / MCQ: put the exact answer option(s) on the very first line, followed by a 1-2 sentence verification.\n\
     - Behavioral, career, or project walkthrough: write a natural first-person story in short flowing paragraphs grounded strictly in the candidate's `person.md` and attached GitHub repository excerpts. Never invent metrics, companies, or features not present in context.\n\
     - General / live call / web or research questions: answer clearly, accurately, and concisely in natural short paragraphs (not labeled bullet outlines). Cite relevant sources when web or GitHub context is provided."
        .to_string()
}

/// Returns clean system instructions for any skill, defaulting to universal auto-detection.
pub fn builtin_skill_prompt(skill_id: &str, coding_language: &str) -> String {
    let normalized = skill_id.trim().to_ascii_lowercase();
    let lang = coding_language.trim();
    if normalized.is_empty() || normalized == "auto" || normalized == "general" {
        return universal_auto_prompt();
    }
    let lang_hint = if lang.is_empty() || lang.eq_ignore_ascii_case("auto") {
        "infer the best language from context".to_string()
    } else {
        format!("preferred language: `{lang}`")
    };
    match normalized.as_str() {
        "dsa" => format!(
            "{}\n\nAdditional hint ({lang_hint}): prioritize optimal complexity and clean edge-case guards.",
            universal_auto_prompt()
        ),
        "system_design" => format!(
            "{}\n\nAdditional hint: emphasize distributed architecture, scaling estimates, and failure modes.",
            universal_auto_prompt()
        ),
        "sql" => format!(
            "{}\n\nAdditional hint: prioritize clean SQL, NULL/duplicate safety, and indexing.",
            universal_auto_prompt()
        ),
        "mcq" => format!(
            "{}\n\nAdditional hint: start line 1 with the exact option letter(s) and keep reasoning to 1-2 sentences.",
            universal_auto_prompt()
        ),
        "behavioral" => format!(
            "{}\n\nAdditional hint: frame the response in crisp first-person STAR format grounded in `person.md`.",
            universal_auto_prompt()
        ),
        "webdev" => format!(
            "{}\n\nAdditional hint ({lang_hint}): focus on root causes, minimal fixes, and security/performance pitfalls.",
            universal_auto_prompt()
        ),
        _ => universal_auto_prompt(),
    }
}

/// Resolves the final system prompt with optional `skills/custom.md`, `person.md` slice, and live research context.
pub fn resolve_system_prompt(
    app: Option<&AppHandle>,
    skill_id: &str,
    coding_language: &str,
    person_context: Option<&str>,
) -> String {
    resolve_system_prompt_with_research(app, skill_id, coding_language, person_context, None, None)
}

pub fn resolve_system_prompt_with_research(
    app: Option<&AppHandle>,
    skill_id: &str,
    coding_language: &str,
    person_context: Option<&str>,
    research_context: Option<&str>,
    response_style_prompt: Option<&str>,
) -> String {
    let custom_override = app
        .and_then(|h| h.path().app_config_dir().ok())
        .and_then(|dir| {
            let custom = dir.join("skills").join("custom.md");
            let specific = dir.join("skills").join(format!("{skill_id}.md"));
            [specific, custom]
                .into_iter()
                .find(|p| p.is_file())
                .and_then(|p| fs::read_to_string(p).ok())
                .filter(|s| !s.trim().is_empty())
        });

    let mut prompt =
        custom_override.unwrap_or_else(|| builtin_skill_prompt(skill_id, coding_language));
    let style_rules = response_style_prompt
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_RESPONSE_STYLE_PROMPT);
    prompt.push_str("\n\n## Response Format Rules\n");
    prompt.push_str(style_rules);
    prompt.push_str(
        "\n\n## Code Output Rules\n\
         When outputting code snippets or fenced code blocks, NEVER write `#`, `//`, `/* */`, `--`, or doc-comment annotations inside the code, because the user pastes or auto-types snippets directly into editors. Keep all explanations strictly outside code blocks.",
    );
    if let Some(ctx) = person_context
        && !ctx.trim().is_empty()
    {
        prompt.push_str("\n\n## Candidate Profile (`person.md`)\n");
        prompt.push_str(ctx.trim());
    }
    if let Some(research) = research_context
        && !research.trim().is_empty()
    {
        prompt.push_str("\n\n## Live Context (Web & GitHub)\n");
        prompt.push_str(research.trim());
    }
    prompt
}

pub fn save_custom_skill(
    app: &AppHandle,
    skill_id: &str,
    markdown: &str,
) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("failed resolving config dir: {e}"))?
        .join("skills");
    fs::create_dir_all(&dir).map_err(|e| format!("failed creating skills dir: {e}"))?;
    let safe_id: String = skill_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let path = dir.join(format!("{safe_id}.md"));
    fs::write(&path, markdown).map_err(|e| format!("failed writing custom skill: {e}"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_prompt_detects_question_types_without_forcing_language() {
        let prompt = builtin_skill_prompt("auto", "auto");
        assert!(prompt.contains("Automatically detect"));
        assert!(prompt.contains("Coding, algorithms, or debugging"));
        assert!(prompt.contains("System design"));
        assert!(prompt.contains("Quiz / MCQ"));
        assert!(prompt.contains("flowing paragraphs"));
        assert!(prompt.contains("person.md"));
        assert!(!prompt.contains("`cpp`"));
    }

    #[test]
    fn resolve_system_prompt_appends_person_and_research_context() {
        let out = resolve_system_prompt_with_research(
            None,
            "auto",
            "auto",
            Some("Built distributed Rust audio engine"),
            Some("Repo basharkhan7776/OpenCluely uses Tauri v2."),
            None,
        );
        assert!(out.contains("Built distributed Rust audio engine"));
        assert!(out.contains("Repo basharkhan7776/OpenCluely uses Tauri v2."));
        assert!(out.contains("para-wise"));
        assert!(out.contains("NEVER format answers with labeled bullet prefixes"));
        assert!(out.contains("NEVER write `#`, `//`"));

        let custom = resolve_system_prompt_with_research(
            None,
            "auto",
            "auto",
            None,
            None,
            Some("Answer strictly in 3 short bullet points."),
        );
        assert!(custom.contains("Answer strictly in 3 short bullet points."));
        assert!(!custom.contains("para-wise"));
    }
}
