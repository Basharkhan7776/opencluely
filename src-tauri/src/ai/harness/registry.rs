use super::{HarnessInfo, default_protocol_for, harness_binary_name, split_cli_args};
use crate::config::settings::{HarnessProtocol, LlmProviderId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};
use tokio::process::Command;

#[derive(Clone)]
struct CachedVersion {
    file_len: u64,
    modified: Option<SystemTime>,
    checked_at: Instant,
    version: Option<String>,
}

const VERSION_RETRY_TTL: Duration = Duration::from_secs(30);

fn version_cache() -> &'static Mutex<HashMap<PathBuf, CachedVersion>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedVersion>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn detect_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

struct HarnessSpec {
    id: LlmProviderId,
    name: &'static str,
    binary: &'static str,
    supports_acp: bool,
    supports_stream_json: bool,
    supports_images: bool,
    hint: &'static str,
}

const KNOWN_HARNESSES: &[HarnessSpec] = &[
    HarnessSpec {
        id: LlmProviderId::Agy,
        name: "Antigravity (agy)",
        binary: "agy",
        supports_acp: true,
        supports_stream_json: true,
        supports_images: true,
        hint: "Uses your local agy login via `-p stream-json` or `agy acp --stdio`.",
    },
    HarnessSpec {
        id: LlmProviderId::Opencode,
        name: "OpenCode",
        binary: "opencode",
        supports_acp: true,
        supports_stream_json: true,
        supports_images: true,
        hint: "Model-agnostic CLI across 75+ providers via `run --format json` or `opencode acp`.",
    },
    HarnessSpec {
        id: LlmProviderId::GrokCli,
        name: "Grok CLI",
        binary: "grok",
        supports_acp: false,
        supports_stream_json: true,
        supports_images: true,
        hint: "Uses your local Grok login via `grok -p --output-format stream-json`.",
    },
    HarnessSpec {
        id: LlmProviderId::ClaudeCli,
        name: "Claude Code CLI",
        binary: "claude",
        supports_acp: false,
        supports_stream_json: true,
        supports_images: true,
        hint: "Uses your Claude subscription via `claude -p --output-format stream-json`.",
    },
    HarnessSpec {
        id: LlmProviderId::CodexCli,
        name: "Codex CLI",
        binary: "codex",
        supports_acp: false,
        supports_stream_json: true,
        supports_images: true,
        hint: "Uses your Codex login via `codex exec --json -`.",
    },
    HarnessSpec {
        id: LlmProviderId::GeminiCli,
        name: "Gemini CLI",
        binary: "gemini",
        supports_acp: false,
        supports_stream_json: true,
        supports_images: true,
        hint: "Uses your local Gemini CLI login via `gemini -p --output-format stream-json`.",
    },
    HarnessSpec {
        id: LlmProviderId::CustomHarness,
        name: "Custom ACP / CLI",
        binary: "",
        supports_acp: true,
        supports_stream_json: true,
        supports_images: true,
        hint: "Plug in Hermes Agent, Dusk, Aider, Pi, Qwen, or any ACP stdio / CLI command.",
    },
];

fn candidate_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path_var));
    }
    #[cfg(unix)]
    {
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            dirs.push(home.join(".local/bin"));
            dirs.push(home.join(".cargo/bin"));
            dirs.push(home.join(".npm-global/bin"));
            dirs.push(home.join(".bun/bin"));
            dirs.push(home.join(".opencode/bin"));
        }
        dirs.push(PathBuf::from("/snap/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
    }
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            dirs.push(local.join("Microsoft/WinGet/Links"));
            dirs.push(local.join("Programs"));
        }
        if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
            dirs.push(appdata.join("npm"));
        }
    }
    dirs
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Resolves a CLI binary name or explicit path against `PATH` and standard user bin directories.
pub fn resolve_harness_binary(binary: &str) -> Option<PathBuf> {
    let trimmed = binary.trim();
    if trimmed.is_empty() {
        return None;
    }
    let direct = Path::new(trimmed);
    if direct.components().count() > 1 || direct.is_absolute() {
        return is_executable_file(direct).then(|| direct.to_path_buf());
    }
    for dir in candidate_search_dirs() {
        let candidate = dir.join(trimmed);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
        #[cfg(windows)]
        for ext in [".exe", ".cmd", ".bat"] {
            let with_ext = dir.join(format!("{trimmed}{ext}"));
            if is_executable_file(&with_ext) {
                return Some(with_ext);
            }
        }
    }
    None
}

/// Extracts the cleanest single-line version string from a CLI `--version` stdout/stderr dump.
pub fn parse_version_output(raw: &str) -> Option<String> {
    raw.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('⠀'))
        .map(|line| {
            let truncated: String = line.chars().take(48).collect();
            truncated
        })
}

async fn read_binary_version(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok();
    let file_len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let modified = meta.and_then(|m| m.modified().ok());

    if let Ok(guard) = version_cache().lock()
        && let Some(cached) = guard.get(path)
        && cached.file_len == file_len
        && cached.modified == modified
        && (cached.version.is_some() || cached.checked_at.elapsed() < VERSION_RETRY_TTL)
    {
        return cached.version.clone();
    }

    let mut cmd = Command::new(path);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let version = match tokio::time::timeout(Duration::from_secs(3), cmd.output()).await {
        Ok(Ok(output)) => {
            let combined = if !output.stdout.is_empty() {
                String::from_utf8_lossy(&output.stdout).into_owned()
            } else {
                String::from_utf8_lossy(&output.stderr).into_owned()
            };
            parse_version_output(&combined)
        }
        _ => None,
    };

    if let Ok(mut guard) = version_cache().lock() {
        guard.insert(
            path.to_path_buf(),
            CachedVersion {
                file_len,
                modified,
                checked_at: Instant::now(),
                version: version.clone(),
            },
        );
    }

    version
}

pub async fn detect_local_harnesses() -> Vec<HarnessInfo> {
    let _guard = detect_lock().lock().await;
    let mut out = Vec::with_capacity(KNOWN_HARNESSES.len());
    for spec in KNOWN_HARNESSES {
        let resolved = if spec.binary.is_empty() {
            None
        } else {
            resolve_harness_binary(spec.binary)
        };
        let version = match &resolved {
            Some(path) => read_binary_version(path).await,
            None => None,
        };
        out.push(HarnessInfo {
            id: spec.id,
            name: spec.name,
            binary: spec.binary,
            installed: resolved.is_some(),
            resolved_path: resolved.map(|p| p.to_string_lossy().into_owned()),
            version,
            supports_acp: spec.supports_acp,
            supports_stream_json: spec.supports_stream_json,
            supports_images: spec.supports_images,
            default_protocol: default_protocol_for(spec.id),
            hint: spec.hint,
        });
    }
    out
}

pub async fn probe_harness(
    provider: LlmProviderId,
    custom_command: Option<&str>,
    cli_args: Option<&str>,
    protocol: Option<HarnessProtocol>,
) -> Result<String, String> {
    let binary_str = custom_command
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| harness_binary_name(provider))
        .ok_or_else(|| format!("No command configured for harness `{provider:?}`"))?;

    let resolved = resolve_harness_binary(binary_str).ok_or_else(|| {
        format!(
            "Harness binary `{binary_str}` not found in PATH. Install it or set its full path in Settings → Local Harnesses."
        )
    })?;

    let chosen_protocol = protocol.unwrap_or_else(|| default_protocol_for(provider));
    if chosen_protocol == HarnessProtocol::AcpStdio {
        let extra = cli_args.map(split_cli_args).unwrap_or_default();
        return super::acp_client::probe_acp_server(provider, &resolved, &extra).await;
    }

    let version = read_binary_version(&resolved)
        .await
        .unwrap_or_else(|| "version unknown".to_string());
    Ok(format!(
        "{provider:?} ready ({version}) at {}",
        resolved.display()
    ))
}

pub async fn list_harness_models(provider: LlmProviderId) -> Result<Vec<String>, String> {
    let bin = harness_binary_name(provider)
        .ok_or_else(|| format!("Model discovery is not supported for `{provider:?}`"))?;
    let resolved = resolve_harness_binary(bin)
        .ok_or_else(|| format!("Harness `{bin}` is not installed in PATH"))?;

    if !matches!(
        provider,
        LlmProviderId::Agy | LlmProviderId::Opencode | LlmProviderId::GrokCli
    ) {
        return Err(format!(
            "`{bin}` does not expose a standard `models` command"
        ));
    }

    let mut cmd = Command::new(&resolved);
    cmd.arg("models")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(6), cmd.output())
        .await
        .map_err(|_| format!("`{bin} models` timed out after 6s"))?
        .map_err(|e| format!("failed running `{bin} models`: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "`{bin} models` failed ({}): {}",
            output.status,
            stderr.trim()
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let models = stdout
        .lines()
        .map(str::trim)
        .filter(|l| {
            !l.is_empty()
                && !l.starts_with("Available")
                && !l.starts_with("---")
                && !l.starts_with("Model")
        })
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_string)
        .take(80)
        .collect();
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_version_output_skips_blank_and_banner_lines() {
        assert_eq!(
            parse_version_output("\n  1.6.3  \n").as_deref(),
            Some("1.6.3")
        );
        assert_eq!(
            parse_version_output("grok 1.0.116 (abc) [stable]\nmore").as_deref(),
            Some("grok 1.0.116 (abc) [stable]")
        );
    }
}
