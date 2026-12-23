use super::registry::resolve_harness_binary;
use super::{
    InferenceCancelFlag, ScratchContext, compose_harness_prompt, harness_binary_name,
    split_cli_args,
};
use crate::ai::providers::InferenceRequest;
use crate::config::secrets::redact_sensitive_tokens;
use crate::config::settings::{LlmProviderId, ProviderRoute};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, ChildStdout, Command};

fn default_acp_args(provider: LlmProviderId) -> Vec<String> {
    match provider {
        LlmProviderId::Agy => vec!["acp".to_string(), "--stdio".to_string()],
        LlmProviderId::Opencode => vec!["acp".to_string()],
        LlmProviderId::GeminiCli => vec!["--experimental-acp".to_string()],
        _ => Vec::new(),
    }
}

/// Builds a JSON-RPC 2.0 `initialize` request conforming to Agent Client Protocol (ACP) v1.
pub fn build_initialize_request(id: u64) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "protocolVersion": 1,
            "clientCapabilities": {},
            "clientInfo": {
                "name": "OpenCluely",
                "version": env!("CARGO_PKG_VERSION")
            }
        }
    })
}

/// Builds a JSON-RPC 2.0 cancellation response to auto-deny unsafe ACP tool permission prompts.
pub fn build_permission_denial(req_id: &Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "result": {
            "outcome": {
                "outcome": "cancelled"
            }
        }
    })
}

/// Extracts streaming text chunk from an ACP `session/update` notification if present.
pub fn extract_acp_text_chunk(msg: &Value) -> Option<String> {
    if msg.get("method").and_then(Value::as_str) != Some("session/update") {
        return None;
    }
    let update = msg.pointer("/params/update")?;
    let kind = update.get("sessionUpdate").and_then(Value::as_str)?;
    if kind != "agent_message_chunk" {
        return None;
    }
    let content = update.get("content")?;
    if content.get("type").and_then(Value::as_str) != Some("text") {
        return None;
    }
    content
        .get("text")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

async fn send_jsonrpc(stdin: &mut ChildStdin, payload: &Value) -> Result<(), String> {
    let serialized = serde_json::to_string(payload)
        .map_err(|e| format!("failed serializing ACP payload: {e}"))?;
    stdin
        .write_all(serialized.as_bytes())
        .await
        .map_err(|e| format!("failed writing to ACP stdin: {e}"))?;
    stdin
        .write_all(b"\n")
        .await
        .map_err(|e| format!("failed flushing newline to ACP stdin: {e}"))?;
    stdin
        .flush()
        .await
        .map_err(|e| format!("failed flushing ACP stdin: {e}"))
}

async fn wait_for_response(
    stdin: &mut ChildStdin,
    lines: &mut tokio::io::Lines<BufReader<ChildStdout>>,
    expected_id: u64,
    deadline: tokio::time::Instant,
    cancel: &InferenceCancelFlag,
    mut on_chunk: impl FnMut(&str),
) -> Result<Value, String> {
    loop {
        if cancel.is_cancelled() {
            return Err("Cancelled by user".to_string());
        }
        let next = tokio::time::timeout_at(deadline, lines.next_line()).await;
        let line = match next {
            Err(_) => return Err("ACP harness timed out waiting for response".to_string()),
            Ok(Err(e)) => return Err(format!("ACP stdout read error: {e}")),
            Ok(Ok(None)) => {
                return Err("ACP harness exited before completing response".to_string());
            }
            Ok(Ok(Some(l))) => l,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        if let Some(method) = msg.get("method").and_then(Value::as_str) {
            if method == "session/update" {
                if let Some(chunk) = extract_acp_text_chunk(&msg) {
                    on_chunk(&chunk);
                }
                continue;
            }
            if method == "session/request_permission"
                && let Some(req_id) = msg.get("id")
            {
                // Auto-deny tool permissions so passive prompts never mutate user files or run shell commands.
                let denial = build_permission_denial(req_id);
                let _ = send_jsonrpc(stdin, &denial).await;
                continue;
            }
        }

        if msg.get("id").and_then(Value::as_u64) == Some(expected_id) {
            if let Some(err) = msg.get("error") {
                let code = err.get("code").and_then(Value::as_i64).unwrap_or(-1);
                let message = err
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("Unknown ACP error");
                return Err(format!("ACP error ({code}): {message}"));
            }
            return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
        }
    }
}

pub async fn probe_acp_server(
    provider: LlmProviderId,
    binary_path: &Path,
    extra_args: &[String],
) -> Result<String, String> {
    let mut args = default_acp_args(provider);
    if !extra_args.is_empty() {
        args = extra_args.to_vec();
    }
    let scratch = ScratchContext::new(None)?;
    let mut cmd = Command::new(binary_path);
    cmd.args(&args)
        .current_dir(&scratch.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed spawning ACP server: {e}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "missing ACP stdin".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "missing ACP stdout".to_string())?;
    let mut lines = BufReader::new(stdout).lines();
    let cancel = InferenceCancelFlag::default();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);

    send_jsonrpc(&mut stdin, &build_initialize_request(1)).await?;
    let result = wait_for_response(&mut stdin, &mut lines, 1, deadline, &cancel, |_| {}).await;
    let _ = child.kill().await;
    let res = result?;
    let agent_name = res
        .pointer("/agentInfo/name")
        .and_then(Value::as_str)
        .unwrap_or("ACP agent");
    let agent_ver = res
        .pointer("/agentInfo/version")
        .and_then(Value::as_str)
        .unwrap_or("v1");
    Ok(format!("{provider:?} ACP ready ({agent_name} {agent_ver})"))
}

pub async fn run_acp_prompt<F>(
    route: &ProviderRoute,
    req: &InferenceRequest,
    timeout_secs: u64,
    cancel: &InferenceCancelFlag,
    mut on_raw_chunk: F,
) -> Result<(), String>
where
    F: FnMut(&str),
{
    let binary_name = route
        .command
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| harness_binary_name(route.provider))
        .ok_or_else(|| format!("No ACP binary configured for `{:?}`", route.provider))?;

    let resolved = resolve_harness_binary(binary_name).ok_or_else(|| {
        format!(
            "ACP harness `{binary_name}` not found in PATH. Install it or set its full path in Settings → Local Harnesses."
        )
    })?;

    let mut args = default_acp_args(route.provider);
    if let Some(raw_args) = route.cli_args.as_deref().filter(|s| !s.trim().is_empty()) {
        args = split_cli_args(raw_args);
    }

    let scratch = ScratchContext::new(None)?;
    let mut cmd = Command::new(&resolved);
    cmd.args(&args)
        .current_dir(&scratch.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed starting ACP harness `{binary_name}`: {e}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "missing ACP stdin pipe".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "missing ACP stdout pipe".to_string())?;
    let stderr_handle = child.stderr.take().map(|mut se| {
        tokio::spawn(async move {
            let mut buf = Vec::new();
            let _ = se.read_to_end(&mut buf).await;
            String::from_utf8_lossy(&buf).into_owned()
        })
    });
    let mut lines = BufReader::new(stdout).lines();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs);
    let mut emitted_any = false;

    let session_res = async {
        send_jsonrpc(&mut stdin, &build_initialize_request(1)).await?;
        let _init = wait_for_response(&mut stdin, &mut lines, 1, deadline, cancel, |_| {}).await?;

        let new_session_req = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "session/new",
            "params": {
                "cwd": scratch.cwd.to_string_lossy(),
                "mcpServers": []
            }
        });
        send_jsonrpc(&mut stdin, &new_session_req).await?;
        let session_result =
            wait_for_response(&mut stdin, &mut lines, 2, deadline, cancel, |_| {}).await?;
        let session_id = session_result
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or_else(|| "ACP `session/new` did not return `sessionId`".to_string())?;

        let mut prompt_blocks = vec![json!({
            "type": "text",
            "text": compose_harness_prompt(req, None)
        })];
        if let Some(jpeg) = &req.image_jpeg {
            prompt_blocks.push(json!({
                "type": "image",
                "data": BASE64.encode(jpeg),
                "mimeType": "image/jpeg"
            }));
        }

        let prompt_req = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "session/prompt",
            "params": {
                "sessionId": session_id,
                "prompt": prompt_blocks
            }
        });
        send_jsonrpc(&mut stdin, &prompt_req).await?;
        wait_for_response(&mut stdin, &mut lines, 3, deadline, cancel, |chunk| {
            emitted_any = true;
            on_raw_chunk(chunk);
        })
        .await?;
        Ok::<(), String>(())
    }
    .await;

    drop(stdin);
    let _ = child.kill().await;
    let stderr_text = if let Some(h) = stderr_handle {
        h.await.unwrap_or_default()
    } else {
        String::new()
    };

    if let Err(err) = session_res {
        let snippet: String = stderr_text.trim().chars().take(320).collect();
        let combined = if snippet.is_empty() {
            format!("`{binary_name}` ACP failed: {err}")
        } else {
            format!("`{binary_name}` ACP failed: {err} | stderr: {snippet}")
        };
        return Err(redact_sensitive_tokens(&combined));
    }

    if !emitted_any {
        return Err(format!(
            "`{binary_name}` ACP completed without emitting any message text"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_acp_agent_message_chunk_and_builds_permission_denial() {
        let notif = json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {
                "sessionId": "ses-1",
                "update": {
                    "sessionUpdate": "agent_message_chunk",
                    "content": { "type": "text", "text": "Hello ACP" }
                }
            }
        });
        assert_eq!(extract_acp_text_chunk(&notif).as_deref(), Some("Hello ACP"));

        let tool_notif = json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {
                "update": {
                    "sessionUpdate": "tool_call",
                    "content": { "type": "text", "text": "ignored" }
                }
            }
        });
        assert_eq!(extract_acp_text_chunk(&tool_notif), None);

        let denial = build_permission_denial(&json!(42));
        assert_eq!(denial["id"], 42);
        assert_eq!(denial["result"]["outcome"]["outcome"], "cancelled");
    }
}
