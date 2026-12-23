use super::registry::resolve_harness_binary;
use super::{
    InferenceCancelFlag, ScratchContext, compose_harness_prompt, harness_binary_name,
    split_cli_args,
};
use crate::ai::providers::InferenceRequest;
use crate::config::secrets::redact_sensitive_tokens;
use crate::config::settings::{HarnessProtocol, LlmProviderId, ProviderRoute};
use serde_json::{Value, json};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedEvent {
    Delta(String),
    FinalFallback(String),
    Error(String),
    Ignore,
}

fn extract_content_blocks(blocks: &[Value]) -> Option<String> {
    let mut out = String::new();
    for block in blocks {
        if let Some(txt) = block.get("text").and_then(Value::as_str) {
            out.push_str(txt);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Parses a single NDJSON line emitted by `agy -p --output-format stream-json`.
pub fn parse_agy_ndjson_line(line: &str) -> ParsedEvent {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return ParsedEvent::Ignore;
    }
    let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
        return ParsedEvent::Ignore;
    };

    if let Some(event_name) = val.get("event").and_then(Value::as_str) {
        return match event_name {
            "step_update" => {
                let step = val.get("step_update").unwrap_or(&val);
                if step.get("step_type").and_then(Value::as_str) == Some("agent_response")
                    && let Some(delta) = step.get("text_delta").and_then(Value::as_str)
                    && !delta.is_empty()
                {
                    return ParsedEvent::Delta(delta.to_string());
                }
                if let Some(err) = step
                    .pointer("/error/message")
                    .or_else(|| step.get("error"))
                    .and_then(Value::as_str)
                    && !err.is_empty()
                {
                    return ParsedEvent::Error(err.to_string());
                }
                ParsedEvent::Ignore
            }
            "result" => {
                let res = val.get("result").unwrap_or(&val);
                let status = res
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_ascii_uppercase();
                if matches!(status.as_str(), "ERROR" | "FAILED" | "CANCELLED") {
                    let msg = res
                        .get("error")
                        .or_else(|| res.pointer("/error/message"))
                        .or_else(|| res.get("message"))
                        .or_else(|| res.get("response"))
                        .and_then(Value::as_str)
                        .unwrap_or("agy returned an error result");
                    return ParsedEvent::Error(msg.to_string());
                }
                if let Some(resp) = res.get("response").and_then(Value::as_str)
                    && !resp.is_empty()
                {
                    return ParsedEvent::FinalFallback(resp.to_string());
                }
                ParsedEvent::Ignore
            }
            "error" => {
                let msg = val
                    .pointer("/error/message")
                    .or_else(|| val.get("message"))
                    .or_else(|| val.get("error"))
                    .and_then(Value::as_str)
                    .unwrap_or("agy stream error");
                ParsedEvent::Error(msg.to_string())
            }
            _ => ParsedEvent::Ignore,
        };
    }

    parse_claude_like_line(trimmed)
}

/// Parses a single NDJSON line emitted by `claude -p --output-format stream-json` or `grok -p --output-format stream-json`.
pub fn parse_claude_like_line(line: &str) -> ParsedEvent {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return ParsedEvent::Ignore;
    }
    let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
        return ParsedEvent::Ignore;
    };

    let event_type = val.get("type").and_then(Value::as_str).unwrap_or("");
    match event_type {
        "stream_event" => {
            if val.pointer("/event/type").and_then(Value::as_str) == Some("content_block_delta")
                && let Some(text) = val.pointer("/event/delta/text").and_then(Value::as_str)
                && !text.is_empty()
            {
                return ParsedEvent::Delta(text.to_string());
            }
            ParsedEvent::Ignore
        }
        "content_block_delta" => {
            if let Some(text) = val.pointer("/delta/text").and_then(Value::as_str)
                && !text.is_empty()
            {
                return ParsedEvent::Delta(text.to_string());
            }
            ParsedEvent::Ignore
        }
        "text" => {
            if let Some(text) = val
                .get("text")
                .or_else(|| val.pointer("/part/text"))
                .and_then(Value::as_str)
                && !text.is_empty()
            {
                return ParsedEvent::Delta(text.to_string());
            }
            ParsedEvent::Ignore
        }
        "assistant" => {
            if let Some(arr) = val.pointer("/message/content").and_then(Value::as_array)
                && let Some(text) = extract_content_blocks(arr)
            {
                return ParsedEvent::FinalFallback(text);
            }
            if let Some(text) = val.get("text").and_then(Value::as_str)
                && !text.is_empty()
            {
                return ParsedEvent::FinalFallback(text.to_string());
            }
            ParsedEvent::Ignore
        }
        "result" => {
            if val.get("is_error").and_then(Value::as_bool) == Some(true) {
                let err = val
                    .get("result")
                    .or_else(|| val.get("error"))
                    .and_then(Value::as_str)
                    .unwrap_or("Harness returned an error result");
                return ParsedEvent::Error(err.to_string());
            }
            if let Some(text) = val.get("result").and_then(Value::as_str)
                && !text.is_empty()
            {
                return ParsedEvent::FinalFallback(text.to_string());
            }
            ParsedEvent::Ignore
        }
        "error" => {
            let msg = val
                .pointer("/error/message")
                .or_else(|| val.get("message"))
                .or_else(|| val.get("error"))
                .and_then(Value::as_str)
                .unwrap_or("Harness stream error");
            ParsedEvent::Error(msg.to_string())
        }
        _ => parse_generic_jsonl_value(&val),
    }
}

/// Parses a single JSONL line emitted by `opencode run --format json`.
pub fn parse_opencode_json_line(line: &str) -> ParsedEvent {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return ParsedEvent::Ignore;
    }
    let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
        return ParsedEvent::Ignore;
    };
    let event_type = val.get("type").and_then(Value::as_str).unwrap_or("");
    match event_type {
        "text" => {
            if let Some(text) = val
                .pointer("/part/text")
                .or_else(|| val.get("text"))
                .and_then(Value::as_str)
                && !text.is_empty()
            {
                return ParsedEvent::Delta(text.to_string());
            }
            ParsedEvent::Ignore
        }
        "error" => {
            let msg = val
                .pointer("/error/data/message")
                .or_else(|| val.pointer("/error/message"))
                .or_else(|| val.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("OpenCode returned an error");
            ParsedEvent::Error(msg.to_string())
        }
        _ => ParsedEvent::Ignore,
    }
}

/// Parses a single JSONL line emitted by `codex exec --json`.
pub fn parse_codex_jsonl_line(line: &str) -> ParsedEvent {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return ParsedEvent::Ignore;
    }
    let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
        return ParsedEvent::Ignore;
    };
    let event_type = val.get("type").and_then(Value::as_str).unwrap_or("");
    match event_type {
        "item.agent_message.delta" | "agent_message.delta" => {
            if let Some(delta) = val
                .get("delta")
                .or_else(|| val.pointer("/item/delta"))
                .and_then(Value::as_str)
                && !delta.is_empty()
            {
                return ParsedEvent::Delta(delta.to_string());
            }
            ParsedEvent::Ignore
        }
        "item.completed" => {
            if val.pointer("/item/type").and_then(Value::as_str) == Some("agent_message")
                && let Some(text) = val.pointer("/item/text").and_then(Value::as_str)
                && !text.is_empty()
            {
                return ParsedEvent::FinalFallback(text.to_string());
            }
            ParsedEvent::Ignore
        }
        "turn.failed" | "error" => {
            let msg = val
                .pointer("/error/message")
                .or_else(|| val.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("Codex execution failed");
            ParsedEvent::Error(msg.to_string())
        }
        _ => ParsedEvent::Ignore,
    }
}

/// Parses a single JSONL line emitted by `gemini -p ... --output-format stream-json`.
pub fn parse_gemini_cli_line(line: &str) -> ParsedEvent {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return ParsedEvent::Ignore;
    }
    let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
        return ParsedEvent::Ignore;
    };
    let event_type = val.get("type").and_then(Value::as_str).unwrap_or("");
    match event_type {
        "message" if val.get("role").and_then(Value::as_str) == Some("assistant") => {
            if let Some(content) = val.get("content").and_then(Value::as_str)
                && !content.is_empty()
            {
                if val.get("delta").and_then(Value::as_bool) == Some(true) {
                    return ParsedEvent::Delta(content.to_string());
                }
                return ParsedEvent::FinalFallback(content.to_string());
            }
            ParsedEvent::Ignore
        }
        "error" => {
            let msg = val
                .pointer("/error/message")
                .or_else(|| val.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("Gemini CLI error");
            ParsedEvent::Error(msg.to_string())
        }
        _ => {
            if let Some(resp) = val.get("response").and_then(Value::as_str)
                && !resp.is_empty()
            {
                return ParsedEvent::FinalFallback(resp.to_string());
            }
            parse_generic_jsonl_value(&val)
        }
    }
}

fn parse_generic_jsonl_value(val: &Value) -> ParsedEvent {
    if let Some(delta) = val.get("delta").and_then(Value::as_str)
        && !delta.is_empty()
    {
        return ParsedEvent::Delta(delta.to_string());
    }
    if let Some(text) = val
        .get("content")
        .or_else(|| val.get("text"))
        .and_then(Value::as_str)
        && !text.is_empty()
    {
        return ParsedEvent::FinalFallback(text.to_string());
    }
    ParsedEvent::Ignore
}

pub fn parse_harness_line(
    provider: LlmProviderId,
    protocol: HarnessProtocol,
    line: &str,
) -> ParsedEvent {
    if protocol == HarnessProtocol::PlainText {
        return ParsedEvent::Delta(format!("{line}\n"));
    }
    match provider {
        LlmProviderId::Agy => parse_agy_ndjson_line(line),
        LlmProviderId::Opencode => parse_opencode_json_line(line),
        LlmProviderId::GrokCli | LlmProviderId::ClaudeCli => parse_claude_like_line(line),
        LlmProviderId::CodexCli => parse_codex_jsonl_line(line),
        LlmProviderId::GeminiCli => parse_gemini_cli_line(line),
        _ => match serde_json::from_str::<Value>(line.trim()) {
            Ok(v) => parse_generic_jsonl_value(&v),
            Err(_) => ParsedEvent::Ignore,
        },
    }
}

fn build_cli_invocation(
    route: &ProviderRoute,
    protocol: HarnessProtocol,
    req: &InferenceRequest,
    image_path: Option<&Path>,
) -> Result<(Vec<String>, Option<String>), String> {
    let model = route.model.trim();
    let extra_args = route
        .cli_args
        .as_deref()
        .map(split_cli_args)
        .unwrap_or_default();
    let combined_prompt = compose_harness_prompt(req, image_path);

    let (mut args, stdin_payload) = match route.provider {
        LlmProviderId::Agy => {
            let mut a = vec![
                "-p".to_string(),
                combined_prompt,
                "--output-format".to_string(),
                if protocol == HarnessProtocol::PlainText {
                    "text".to_string()
                } else {
                    "stream-json".to_string()
                },
                "--sandbox".to_string(),
                "--disable-slash-commands".to_string(),
            ];
            if !model.is_empty() {
                a.push("--model".to_string());
                a.push(model.to_string());
            }
            (a, None)
        }
        LlmProviderId::Opencode => {
            let mut a = vec![
                "run".to_string(),
                "--format".to_string(),
                if protocol == HarnessProtocol::PlainText {
                    "default".to_string()
                } else {
                    "json".to_string()
                },
            ];
            if !model.is_empty() {
                a.push("-m".to_string());
                a.push(model.to_string());
            }
            if let Some(img) = image_path {
                a.push("-f".to_string());
                a.push(img.to_string_lossy().into_owned());
            }
            a.push(compose_harness_prompt(req, None));
            (a, None)
        }
        LlmProviderId::GrokCli => {
            let mut a = vec![
                "--output-format".to_string(),
                if protocol == HarnessProtocol::PlainText {
                    "plain".to_string()
                } else {
                    "stream-json".to_string()
                },
                "--no-memory".to_string(),
                "--no-subagents".to_string(),
            ];
            if protocol != HarnessProtocol::PlainText {
                a.push("--include-partial-messages".to_string());
            }
            if !model.is_empty() {
                a.push("-m".to_string());
                a.push(model.to_string());
            }
            if !req.system_prompt.trim().is_empty() {
                a.push("--system-prompt".to_string());
                a.push(req.system_prompt.trim().to_string());
            }
            let prompt_body = compose_harness_prompt(
                &InferenceRequest {
                    system_prompt: String::new(),
                    history: req.history.clone(),
                    user_prompt: req.user_prompt.clone(),
                    image_jpeg: None,
                    enable_google_search: false,
                },
                image_path,
            );
            if let Some(img) = image_path
                && let Ok(bytes) = std::fs::read(img)
            {
                use base64::Engine as _;
                let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                let blocks = json!([
                    { "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": b64 } },
                    { "type": "text", "text": prompt_body }
                ]);
                a.push("--prompt-json".to_string());
                a.push(blocks.to_string());
            } else {
                a.push("-p".to_string());
                a.push(prompt_body);
            }
            (a, None)
        }
        LlmProviderId::ClaudeCli => {
            let mut a = vec![
                "-p".to_string(),
                "--output-format".to_string(),
                if protocol == HarnessProtocol::PlainText {
                    "text".to_string()
                } else {
                    "stream-json".to_string()
                },
            ];
            if protocol != HarnessProtocol::PlainText {
                a.push("--verbose".to_string());
                a.push("--include-partial-messages".to_string());
            }
            if !model.is_empty() {
                a.push("--model".to_string());
                a.push(model.to_string());
            }
            if !req.system_prompt.trim().is_empty() {
                a.push("--system-prompt".to_string());
                a.push(req.system_prompt.trim().to_string());
            }
            let user_body = compose_harness_prompt(
                &InferenceRequest {
                    system_prompt: String::new(),
                    history: req.history.clone(),
                    user_prompt: req.user_prompt.clone(),
                    image_jpeg: None,
                    enable_google_search: false,
                },
                image_path,
            );
            (a, Some(user_body))
        }
        LlmProviderId::CodexCli => {
            let mut a = vec!["exec".to_string()];
            if protocol != HarnessProtocol::PlainText {
                a.push("--json".to_string());
            }
            if !model.is_empty() {
                a.push("-m".to_string());
                a.push(model.to_string());
            }
            if let Some(img) = image_path {
                a.push("-i".to_string());
                a.push(img.to_string_lossy().into_owned());
            }
            a.push("-".to_string());
            (a, Some(combined_prompt))
        }
        LlmProviderId::GeminiCli => {
            let mut a = vec!["-p".to_string(), combined_prompt];
            if protocol != HarnessProtocol::PlainText {
                a.push("--output-format".to_string());
                a.push("stream-json".to_string());
            }
            if !model.is_empty() {
                a.push("-m".to_string());
                a.push(model.to_string());
            }
            (a, None)
        }
        LlmProviderId::CustomHarness => {
            let mut used_prompt_placeholder = false;
            let img_str = image_path
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let replaced: Vec<String> = extra_args
                .iter()
                .map(|arg| {
                    if arg.contains("{prompt}") {
                        used_prompt_placeholder = true;
                    }
                    arg.replace("{prompt}", &combined_prompt)
                        .replace("{system}", req.system_prompt.trim())
                        .replace("{model}", model)
                        .replace("{image}", &img_str)
                })
                .collect();
            let stdin = (!used_prompt_placeholder).then_some(combined_prompt);
            return Ok((replaced, stdin));
        }
        other => {
            return Err(format!("`{other:?}` is not a local CLI harness provider"));
        }
    };

    args.extend(extra_args);
    Ok((args, stdin_payload))
}

pub async fn run_cli_prompt<F>(
    route: &ProviderRoute,
    protocol: HarnessProtocol,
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
        .ok_or_else(|| format!("No binary command configured for `{:?}`", route.provider))?;

    let resolved = resolve_harness_binary(binary_name).ok_or_else(|| {
        format!(
            "Local harness `{binary_name}` not found in PATH. Install it or configure its path in Settings → Local Harnesses."
        )
    })?;

    let scratch = ScratchContext::new(req.image_jpeg.as_deref())?;
    let (args, stdin_payload) = build_cli_invocation(route, protocol, req, scratch.image_path())?;

    let mut cmd = Command::new(&resolved);
    cmd.args(&args)
        .current_dir(&scratch.cwd)
        .stdin(if stdin_payload.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed launching `{binary_name}`: {e}"))?;

    if let Some(prompt_text) = stdin_payload
        && let Some(mut stdin) = child.stdin.take()
    {
        let _ = stdin.write_all(prompt_text.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| format!("Failed reading stdout from `{binary_name}`"))?;
    let stderr_handle = child.stderr.take().map(|mut se| {
        tokio::spawn(async move {
            let mut buf = Vec::new();
            let _ = se.read_to_end(&mut buf).await;
            String::from_utf8_lossy(&buf).into_owned()
        })
    });

    let mut lines = BufReader::new(stdout).lines();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs);
    let mut emitted_delta = false;
    let mut final_fallback: Option<String> = None;
    let mut stream_err: Option<String> = None;

    loop {
        if cancel.is_cancelled() {
            let _ = child.kill().await;
            return Err("Cancelled by user".to_string());
        }
        let next = tokio::time::timeout_at(deadline, lines.next_line()).await;
        match next {
            Err(_) => {
                let _ = child.kill().await;
                return Err(format!("`{binary_name}` timed out after {timeout_secs}s"));
            }
            Ok(Err(e)) => {
                let _ = child.kill().await;
                return Err(format!("`{binary_name}` stdout read error: {e}"));
            }
            Ok(Ok(None)) => break,
            Ok(Ok(Some(line))) => match parse_harness_line(route.provider, protocol, &line) {
                ParsedEvent::Delta(chunk) => {
                    emitted_delta = true;
                    on_raw_chunk(&chunk);
                }
                ParsedEvent::FinalFallback(text) => {
                    final_fallback = Some(text);
                }
                ParsedEvent::Error(err) => {
                    stream_err = Some(err);
                }
                ParsedEvent::Ignore => {}
            },
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Failed waiting for `{binary_name}`: {e}"))?;
    let stderr_text = if let Some(h) = stderr_handle {
        h.await.unwrap_or_default()
    } else {
        String::new()
    };

    if let Some(err) = stream_err {
        return Err(redact_sensitive_tokens(&format!(
            "`{binary_name}` error: {err}"
        )));
    }
    if !status.success() {
        let snippet: String = stderr_text.trim().chars().take(480).collect();
        let detail = if snippet.is_empty() {
            format!("exited with {status}")
        } else {
            format!("exited with {status}: {snippet}")
        };
        return Err(redact_sensitive_tokens(&format!(
            "`{binary_name}` {detail}"
        )));
    }
    if !emitted_delta && let Some(fallback) = final_fallback {
        on_raw_chunk(&fallback);
        emitted_delta = true;
    }
    if !emitted_delta {
        let snippet: String = stderr_text.trim().chars().take(240).collect();
        return Err(format!(
            "`{binary_name}` exited cleanly but emitted no response text{}",
            if snippet.is_empty() {
                String::new()
            } else {
                format!(" ({snippet})")
            }
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_agy_step_update_and_result_events() {
        let delta = r#"{"event":"step_update","step_update":{"step_index":1,"state":"ACTIVE","step_type":"agent_response","text_delta":"OK"}}"#;
        assert_eq!(
            parse_agy_ndjson_line(delta),
            ParsedEvent::Delta("OK".to_string())
        );

        let result_ok = r#"{"event":"result","result":{"status":"SUCCESS","response":"OK\n"}}"#;
        assert_eq!(
            parse_agy_ndjson_line(result_ok),
            ParsedEvent::FinalFallback("OK\n".to_string())
        );

        let result_err =
            r#"{"event":"result","result":{"status":"ERROR","error":"Not logged in"}}"#;
        assert_eq!(
            parse_agy_ndjson_line(result_err),
            ParsedEvent::Error("Not logged in".to_string())
        );

        let user_step = r#"{"event":"step_update","step_update":{"step_index":0,"state":"DONE","step_type":"user_input"}}"#;
        assert_eq!(parse_agy_ndjson_line(user_step), ParsedEvent::Ignore);
    }

    #[test]
    fn parses_claude_and_grok_stream_json_deltas_and_errors() {
        let delta = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hello "}}}"#;
        assert_eq!(
            parse_claude_like_line(delta),
            ParsedEvent::Delta("Hello ".to_string())
        );

        let result = r#"{"type":"result","is_error":false,"result":"Final text"}"#;
        assert_eq!(
            parse_claude_like_line(result),
            ParsedEvent::FinalFallback("Final text".to_string())
        );

        let err = r#"{"type":"result","is_error":true,"result":"Authentication required"}"#;
        assert_eq!(
            parse_claude_like_line(err),
            ParsedEvent::Error("Authentication required".to_string())
        );
    }

    #[test]
    fn parses_opencode_json_text_and_error_events() {
        let text = r#"{"type":"text","part":{"text":"Use a hashmap."}}"#;
        assert_eq!(
            parse_opencode_json_line(text),
            ParsedEvent::Delta("Use a hashmap.".to_string())
        );

        let err = r#"{"type":"error","error":{"data":{"message":"Provider rate limit"}}}"#;
        assert_eq!(
            parse_opencode_json_line(err),
            ParsedEvent::Error("Provider rate limit".to_string())
        );
    }

    #[test]
    fn parses_codex_and_gemini_cli_jsonl_events() {
        let codex =
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"O(n) solution"}}"#;
        assert_eq!(
            parse_codex_jsonl_line(codex),
            ParsedEvent::FinalFallback("O(n) solution".to_string())
        );

        let gemini_delta = r#"{"type":"message","role":"assistant","content":"Hi ","delta":true}"#;
        assert_eq!(
            parse_gemini_cli_line(gemini_delta),
            ParsedEvent::Delta("Hi ".to_string())
        );
    }
}
