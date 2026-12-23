use crate::ai::harness::{InferenceCancelFlag, is_harness_provider, run_harness_stream};
use crate::ai::providers::{InferenceRequest, stream_provider_response};
use crate::ai::research::SourceRef;
use crate::ai::sanitizer::StreamSanitizer;
use crate::config::secrets::{load_api_key, redact_sensitive_tokens};
use crate::config::settings::{LlmProviderId, ProviderRoute};
use serde::Serialize;
use std::time::Instant;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamDelta {
    pub request_id: String,
    pub kind: &'static str,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub text: Option<String>,
    pub error: Option<String>,
    pub latency_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sources: Option<Vec<SourceRef>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub research_ms: Option<u64>,
}

fn provider_name(id: LlmProviderId) -> &'static str {
    match id {
        LlmProviderId::Agy => "agy",
        LlmProviderId::Opencode => "opencode",
        LlmProviderId::GrokCli => "grok_cli",
        LlmProviderId::ClaudeCli => "claude_cli",
        LlmProviderId::CodexCli => "codex_cli",
        LlmProviderId::GeminiCli => "gemini_cli",
        LlmProviderId::CustomHarness => "custom_harness",
        LlmProviderId::Gemini => "gemini",
        LlmProviderId::Groq => "groq",
        LlmProviderId::Openrouter => "openrouter",
        LlmProviderId::Openai => "openai",
        LlmProviderId::Anthropic => "anthropic",
        LlmProviderId::Ollama => "ollama",
        LlmProviderId::Custom => "custom",
    }
}

pub fn select_candidate_routes(routes: &[ProviderRoute]) -> Vec<ProviderRoute> {
    let mut enabled: Vec<ProviderRoute> = routes.iter().filter(|r| r.enabled).cloned().collect();
    if enabled.is_empty() {
        enabled = routes.to_vec();
    }
    enabled
}

/// Runs streaming inference across enabled harness and API routes in priority order with pre-token failover.
pub async fn run_with_failover<F>(
    client: &reqwest::Client,
    routes: &[ProviderRoute],
    harness_timeout_secs: u64,
    cancel: &InferenceCancelFlag,
    request_id: &str,
    req: &InferenceRequest,
    mut emit: F,
) -> Result<(), String>
where
    F: FnMut(StreamDelta),
{
    let candidates = select_candidate_routes(routes);
    if candidates.is_empty() {
        return Err("No AI providers or local harnesses configured".to_string());
    }

    let mut errors = Vec::new();
    cancel.reset();

    for route in candidates {
        if cancel.is_cancelled() {
            let msg = "Inference cancelled by user".to_string();
            emit(StreamDelta {
                request_id: request_id.to_string(),
                kind: "error",
                provider: None,
                model: None,
                text: None,
                error: Some(msg.clone()),
                latency_ms: None,
                status: None,
                sources: None,
                research_ms: None,
            });
            return Err(msg);
        }

        let p_name = provider_name(route.provider);
        let is_harness = is_harness_provider(route.provider);
        let key = if is_harness {
            None
        } else {
            load_api_key(p_name)
        };
        if !is_harness
            && key.is_none()
            && route.provider != LlmProviderId::Ollama
            && route.provider != LlmProviderId::Custom
        {
            errors.push(format!("{p_name}: no API key stored"));
            continue;
        }

        let display_model = if route.model.trim().is_empty() && is_harness {
            route
                .harness_protocol
                .map(|p| format!("{p:?}").to_lowercase())
                .unwrap_or_else(|| "default".to_string())
        } else {
            route.model.clone()
        };

        let started = Instant::now();
        let mut sanitizer = StreamSanitizer::default();
        let mut emitted_any = false;
        let mut first_token_ms: Option<u64> = None;

        emit(StreamDelta {
            request_id: request_id.to_string(),
            kind: "start",
            provider: Some(p_name.to_string()),
            model: Some(display_model.clone()),
            text: None,
            error: None,
            latency_ms: None,
            status: None,
            sources: None,
            research_ms: None,
        });

        let result: Result<Vec<SourceRef>, String> = if is_harness {
            run_harness_stream(&route, req, harness_timeout_secs, cancel, |raw| {
                let clean = sanitizer.push(raw);
                if !clean.is_empty() {
                    emitted_any = true;
                    if first_token_ms.is_none() {
                        first_token_ms = Some(started.elapsed().as_millis() as u64);
                    }
                    emit(StreamDelta {
                        request_id: request_id.to_string(),
                        kind: "chunk",
                        provider: Some(p_name.to_string()),
                        model: Some(display_model.clone()),
                        text: Some(clean),
                        error: None,
                        latency_ms: first_token_ms,
                        status: None,
                        sources: None,
                        research_ms: None,
                    });
                }
            })
            .await
            .map(|()| Vec::new())
        } else {
            stream_provider_response(
                client,
                route.provider,
                &route.model,
                route.base_url.as_deref(),
                key.as_deref(),
                req,
                |raw| {
                    let clean = sanitizer.push(raw);
                    if !clean.is_empty() {
                        emitted_any = true;
                        if first_token_ms.is_none() {
                            first_token_ms = Some(started.elapsed().as_millis() as u64);
                        }
                        emit(StreamDelta {
                            request_id: request_id.to_string(),
                            kind: "chunk",
                            provider: Some(p_name.to_string()),
                            model: Some(display_model.clone()),
                            text: Some(clean),
                            error: None,
                            latency_ms: first_token_ms,
                            status: None,
                            sources: None,
                            research_ms: None,
                        });
                    }
                },
            )
            .await
        };

        match result {
            Ok(grounding_sources) => {
                let tail = sanitizer.flush();
                if !tail.is_empty() {
                    emit(StreamDelta {
                        request_id: request_id.to_string(),
                        kind: "chunk",
                        provider: Some(p_name.to_string()),
                        model: Some(display_model.clone()),
                        text: Some(tail),
                        error: None,
                        latency_ms: first_token_ms,
                        status: None,
                        sources: None,
                        research_ms: None,
                    });
                }
                if !grounding_sources.is_empty() {
                    emit(StreamDelta {
                        request_id: request_id.to_string(),
                        kind: "sources",
                        provider: Some(p_name.to_string()),
                        model: Some(display_model.clone()),
                        text: None,
                        error: None,
                        latency_ms: first_token_ms,
                        status: None,
                        sources: Some(grounding_sources),
                        research_ms: None,
                    });
                }
                emit(StreamDelta {
                    request_id: request_id.to_string(),
                    kind: "done",
                    provider: Some(p_name.to_string()),
                    model: Some(display_model),
                    text: None,
                    error: None,
                    latency_ms: Some(
                        first_token_ms.unwrap_or_else(|| started.elapsed().as_millis() as u64),
                    ),
                    status: None,
                    sources: None,
                    research_ms: None,
                });
                return Ok(());
            }
            Err(err) => {
                let safe_err = redact_sensitive_tokens(&err);
                if emitted_any || cancel.is_cancelled() {
                    emit(StreamDelta {
                        request_id: request_id.to_string(),
                        kind: "error",
                        provider: Some(p_name.to_string()),
                        model: Some(display_model),
                        text: None,
                        error: Some(safe_err.clone()),
                        latency_ms: first_token_ms,
                        status: None,
                        sources: None,
                        research_ms: None,
                    });
                    return Err(safe_err);
                }
                errors.push(format!("{p_name}: {safe_err}"));
            }
        }
    }

    let combined = format!("All AI routes failed: {}", errors.join(" | "));
    emit(StreamDelta {
        request_id: request_id.to_string(),
        kind: "error",
        provider: None,
        model: None,
        text: None,
        error: Some(combined.clone()),
        latency_ms: None,
        status: None,
        sources: None,
        research_ms: None,
    });
    Err(combined)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_candidate_routes_prioritizes_enabled_routes() {
        let routes = vec![
            ProviderRoute {
                provider: LlmProviderId::Gemini,
                model: "gemini-2.5-flash".to_string(),
                base_url: None,
                command: None,
                cli_args: None,
                harness_protocol: None,
                enabled: false,
            },
            ProviderRoute {
                provider: LlmProviderId::Groq,
                model: "llama-3.3-70b-versatile".to_string(),
                base_url: None,
                command: None,
                cli_args: None,
                harness_protocol: None,
                enabled: true,
            },
        ];
        let picked = select_candidate_routes(&routes);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].provider, LlmProviderId::Groq);
    }

    #[tokio::test]
    async fn run_with_failover_falls_over_from_missing_harness_to_next_route() {
        let client = reqwest::Client::new();
        let cancel = InferenceCancelFlag::default();
        let routes = vec![
            ProviderRoute {
                provider: LlmProviderId::CustomHarness,
                model: String::new(),
                base_url: None,
                command: Some("definitely-missing-opencluely-harness-bin".to_string()),
                cli_args: None,
                harness_protocol: Some(crate::config::settings::HarnessProtocol::PlainText),
                enabled: true,
            },
            ProviderRoute {
                provider: LlmProviderId::Gemini,
                model: "gemini-2.5-flash".to_string(),
                base_url: None,
                command: None,
                cli_args: None,
                harness_protocol: None,
                enabled: true,
            },
        ];
        let req = InferenceRequest {
            system_prompt: String::new(),
            history: Vec::new(),
            user_prompt: "hi".to_string(),
            image_jpeg: None,
            enable_google_search: false,
        };
        let err = run_with_failover(&client, &routes, 5, &cancel, "req-1", &req, |_| {})
            .await
            .expect_err("expected failover exhaustion");
        assert!(err.contains("custom_harness"));
        assert!(err.contains("not found"));
    }
}
