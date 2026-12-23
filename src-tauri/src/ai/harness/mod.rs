pub mod acp_client;
pub mod cli_stream;
pub mod registry;

use crate::ai::providers::InferenceRequest;
use crate::config::settings::{HarnessProtocol, LlmProviderId, ProviderRoute};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessInfo {
    pub id: LlmProviderId,
    pub name: &'static str,
    pub binary: &'static str,
    pub installed: bool,
    pub resolved_path: Option<String>,
    pub version: Option<String>,
    pub supports_acp: bool,
    pub supports_stream_json: bool,
    pub supports_images: bool,
    pub default_protocol: HarnessProtocol,
    pub hint: &'static str,
}

#[derive(Debug, Clone, Default)]
pub struct InferenceCancelFlag(Arc<AtomicBool>);

impl InferenceCancelFlag {
    pub fn reset(&self) {
        self.0.store(false, Ordering::SeqCst);
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

static SCRATCH_ROOT: OnceLock<PathBuf> = OnceLock::new();

pub fn init_scratch_dir(path: PathBuf) {
    let _ = fs::create_dir_all(&path);
    let _ = SCRATCH_ROOT.set(path);
}

pub fn scratch_dir() -> PathBuf {
    let dir = SCRATCH_ROOT
        .get()
        .cloned()
        .unwrap_or_else(|| std::env::temp_dir().join("opencluely-harness-cwd"));
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Manages an isolated temporary scratch directory and cleans up transient screenshot attachments on drop.
pub struct ScratchContext {
    pub cwd: PathBuf,
    temp_files: Vec<PathBuf>,
}

impl ScratchContext {
    pub fn new(image_jpeg: Option<&[u8]>) -> Result<Self, String> {
        let cwd = scratch_dir();
        let mut temp_files = Vec::new();
        if let Some(bytes) = image_jpeg {
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let img_path = cwd.join(format!("snap-{ts}.jpg"));
            fs::write(&img_path, bytes)
                .map_err(|e| format!("failed writing temp image for harness: {e}"))?;
            temp_files.push(img_path);
        }
        Ok(Self { cwd, temp_files })
    }

    pub fn image_path(&self) -> Option<&Path> {
        self.temp_files.first().map(PathBuf::as_path)
    }
}

impl Drop for ScratchContext {
    fn drop(&mut self) {
        for path in &self.temp_files {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn is_harness_provider(provider: LlmProviderId) -> bool {
    matches!(
        provider,
        LlmProviderId::Agy
            | LlmProviderId::Opencode
            | LlmProviderId::GrokCli
            | LlmProviderId::ClaudeCli
            | LlmProviderId::CodexCli
            | LlmProviderId::GeminiCli
            | LlmProviderId::CustomHarness
    )
}

pub fn harness_binary_name(provider: LlmProviderId) -> Option<&'static str> {
    match provider {
        LlmProviderId::Agy => Some("agy"),
        LlmProviderId::Opencode => Some("opencode"),
        LlmProviderId::GrokCli => Some("grok"),
        LlmProviderId::ClaudeCli => Some("claude"),
        LlmProviderId::CodexCli => Some("codex"),
        LlmProviderId::GeminiCli => Some("gemini"),
        LlmProviderId::CustomHarness => None,
        _ => None,
    }
}

pub fn default_protocol_for(provider: LlmProviderId) -> HarnessProtocol {
    match provider {
        LlmProviderId::CustomHarness => HarnessProtocol::PlainText,
        _ => HarnessProtocol::StreamJson,
    }
}

/// Formats system instructions, conversation history, user prompt, and optional image path into one prompt payload.
pub fn compose_harness_prompt(req: &InferenceRequest, image_path: Option<&Path>) -> String {
    let mut sections = Vec::new();
    if !req.system_prompt.trim().is_empty() {
        sections.push(format!(
            "<system_instructions>\n{}\n</system_instructions>",
            req.system_prompt.trim()
        ));
    }
    if !req.history.is_empty() {
        let mut hist = String::from("<conversation_history>\n");
        for msg in &req.history {
            let role = if msg.role == "assistant" {
                "Assistant"
            } else {
                "User"
            };
            hist.push_str(&format!("{role}: {}\n\n", msg.text.trim()));
        }
        hist.push_str("</conversation_history>");
        sections.push(hist);
    }
    if let Some(path) = image_path {
        sections.push(format!(
            "Attached screenshot image path: {}",
            path.display()
        ));
    }
    sections.push(req.user_prompt.trim().to_string());
    sections.join("\n\n")
}

/// Splits a raw CLI argument string respecting single/double quotes and backslash escapes without invoking a shell.
pub fn split_cli_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;

    for ch in raw.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && quote != Some('\'') {
            escaped = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                current.push(ch);
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            c if c.is_whitespace() => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

/// Executes a configured local CLI or ACP harness route and streams text chunks to `on_raw_chunk`.
pub async fn run_harness_stream<F>(
    route: &ProviderRoute,
    req: &InferenceRequest,
    timeout_secs: u64,
    cancel: &InferenceCancelFlag,
    on_raw_chunk: F,
) -> Result<(), String>
where
    F: FnMut(&str),
{
    let protocol = route
        .harness_protocol
        .unwrap_or_else(|| default_protocol_for(route.provider));
    let effective_timeout = timeout_secs.clamp(10, 300);

    match protocol {
        HarnessProtocol::AcpStdio => {
            acp_client::run_acp_prompt(route, req, effective_timeout, cancel, on_raw_chunk).await
        }
        HarnessProtocol::StreamJson | HarnessProtocol::PlainText => {
            cli_stream::run_cli_prompt(
                route,
                protocol,
                req,
                effective_timeout,
                cancel,
                on_raw_chunk,
            )
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_cli_args_handles_quotes_and_escapes() {
        let parsed = split_cli_args(r#"acp --name "Hermes Agent" --flag='a b' path\ with\ space"#);
        assert_eq!(
            parsed,
            vec![
                "acp",
                "--name",
                "Hermes Agent",
                "--flag=a b",
                "path with space"
            ]
        );
    }

    #[test]
    fn compose_harness_prompt_includes_system_history_and_image_path() {
        let req = InferenceRequest {
            system_prompt: "Be concise".to_string(),
            history: vec![crate::ai::providers::ChatMessage {
                role: "user".to_string(),
                text: "Hi".to_string(),
            }],
            user_prompt: "Solve Two Sum".to_string(),
            image_jpeg: None,
            enable_google_search: false,
        };
        let prompt = compose_harness_prompt(&req, Some(Path::new("/tmp/snap.jpg")));
        assert!(prompt.contains("Be concise"));
        assert!(prompt.contains("User: Hi"));
        assert!(prompt.contains("/tmp/snap.jpg"));
        assert!(prompt.contains("Solve Two Sum"));
    }
}
