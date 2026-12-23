pub mod ai;
pub mod config;
pub mod logger;
pub mod pipeline;
pub mod platform;
pub mod skills;
pub mod stt;
pub mod window_coordinator;

use ai::harness::{
    HarnessInfo, init_scratch_dir, is_harness_provider,
    registry::{
        cached_harness_models, detect_local_harnesses as scan_local_harnesses,
        list_harness_models as query_harness_models, probe_harness,
    },
};
use ai::providers::verify_provider_api_key;
use ai::router::StreamDelta;
use config::chats::{ChatSession, ChatStore, StoredAnswerEntry, load_chats, now_ms, save_chats};
use config::secrets;
use config::settings::{
    AppSettings, HarnessProtocol, LlmProviderId, WhisperModelId, load_settings, save_settings,
};
use logger::LogEntry;
use pipeline::{CaptureSummary, PipelineRuntime, PromptRunInput, read_dropped_text_file};
use platform::traits::{CaptureRect, StealthStatus};
#[cfg(any(target_os = "windows", target_os = "linux"))]
use platform::traits::{KeyTyper, TyperOptions};
use serde::Serialize;
use skills::loader::save_custom_skill;
use skills::profile::{
    CandidateProfile, PersonMdPayload, build_person_payload, build_persona_interviewer_prompt,
    build_persona_synthesize_prompt, extract_markdown_document, load_person_md, load_profile,
    merge_synced_github_section, parse_interviewer_reply, parse_person_links, person_md_path,
    preserve_synced_github_block, save_person_md, save_profile,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use stt::vad::SILERO_VAD_MODEL_URL;
use stt::whisper::{
    DownloadControl, ModelDownloadProgress, WhisperModelSpec, download_file_atomic,
};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tracing::{error, info, warn};
use tracing_subscriber::prelude::*;
use window_coordinator::{
    HudVisibilitySnapshot, MonitorInfo, WindowCoordinator, stealth_hw_changed,
};

#[cfg(target_os = "linux")]
use platform::linux::typer::LinuxKeyTyper as PlatformKeyTyper;
#[cfg(target_os = "windows")]
use platform::windows::typer::WindowsKeyTyper as PlatformKeyTyper;

pub struct AppState {
    pub settings: Mutex<AppSettings>,
    pub profile: Mutex<CandidateProfile>,
    pub chats: Mutex<ChatStore>,
    pub github_stats_cache: Mutex<Option<(std::time::Instant, GitHubRepoStats)>>,
    pub coordinator: WindowCoordinator,
    pub pipeline: Arc<PipelineRuntime>,
    pub download_control: DownloadControl,
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pub typer: PlatformKeyTyper,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepoStats {
    pub stars: u64,
    pub downloads: u64,
    pub forks: u64,
    pub repo_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppBootstrapPayload {
    pub os: &'static str,
    pub settings: AppSettings,
    pub stealth: StealthStatus,
    pub visibility: HudVisibilitySnapshot,
    pub api_keys_configured: HashMap<String, bool>,
    pub chats: Vec<ChatSession>,
    pub active_chat_id: String,
}

fn key_presence_map() -> HashMap<String, bool> {
    let mut map = HashMap::new();
    for provider in [
        "gemini",
        "groq",
        "openrouter",
        "openai",
        "anthropic",
        "custom",
        "deepgram",
        "azure_speech",
        "brave_search",
        "tavily",
        "serper",
        "github_token",
    ] {
        map.insert(
            provider.to_string(),
            secrets::load_api_key(provider).is_some(),
        );
    }
    map
}

fn build_bootstrap_payload(state: &AppState) -> AppBootstrapPayload {
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let mut stealth = platform::current_stealth_status();
    stealth.non_activating = settings.stealth.non_activating;
    #[cfg(target_os = "windows")]
    {
        stealth.capture_excluded = settings.stealth.exclude_from_capture;
    }
    stealth.layered_stripped = settings.stealth.opaque_mode || !settings.stealth.click_through;
    let (chats, active_chat_id) = state
        .chats
        .lock()
        .map(|c| (c.sessions.clone(), c.active_session_id.clone()))
        .unwrap_or_else(|_| {
            let def = ChatStore::default();
            (def.sessions, def.active_session_id)
        });
    AppBootstrapPayload {
        os: std::env::consts::OS,
        settings,
        stealth,
        visibility: state.coordinator.snapshot(),
        api_keys_configured: key_presence_map(),
        chats,
        active_chat_id,
    }
}

#[tauri::command]
fn get_app_state(_app: AppHandle, state: State<AppState>) -> AppBootstrapPayload {
    build_bootstrap_payload(&state)
}

const GITHUB_STATS_TTL: std::time::Duration = std::time::Duration::from_secs(300);
const GITHUB_REPO_API: &str = "https://api.github.com/repos/basharkhan7776/OpenCluely";
const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/basharkhan7776/OpenCluely/releases?per_page=100";

#[tauri::command]
async fn get_github_repo_stats(state: State<'_, AppState>) -> Result<GitHubRepoStats, String> {
    if let Ok(cache) = state.github_stats_cache.lock()
        && let Some((fetched_at, ref cached)) = *cache
        && fetched_at.elapsed() < GITHUB_STATS_TTL
    {
        return Ok(cached.clone());
    }

    let client = state.pipeline.http_client.clone();
    let repo_req = client
        .get(GITHUB_REPO_API)
        .header("User-Agent", "OpenCluely-App")
        .header("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(6))
        .send();
    let releases_req = client
        .get(GITHUB_RELEASES_API)
        .header("User-Agent", "OpenCluely-App")
        .header("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(6))
        .send();

    let (repo_res, releases_res) = tokio::join!(repo_req, releases_req);
    let repo_resp = repo_res.map_err(|e| format!("GitHub repo request failed: {e}"))?;
    if !repo_resp.status().is_success() {
        return Err(format!("GitHub repo HTTP {}", repo_resp.status()));
    }
    let repo_json: serde_json::Value = repo_resp
        .json()
        .await
        .map_err(|e| format!("GitHub repo JSON error: {e}"))?;

    let stars = repo_json["stargazers_count"].as_u64().unwrap_or(0);
    let forks = repo_json["forks_count"].as_u64().unwrap_or(0);

    let mut downloads = 0u64;
    if let Ok(rel_resp) = releases_res
        && rel_resp.status().is_success()
        && let Ok(rel_json) = rel_resp.json::<serde_json::Value>().await
        && let Some(arr) = rel_json.as_array()
    {
        for rel in arr {
            if let Some(assets) = rel["assets"].as_array() {
                for asset in assets {
                    downloads =
                        downloads.saturating_add(asset["download_count"].as_u64().unwrap_or(0));
                }
            }
        }
    }

    let stats = GitHubRepoStats {
        stars,
        downloads,
        forks,
        repo_url: "https://github.com/basharkhan7776/OpenCluely".to_string(),
    };
    if let Ok(mut cache) = state.github_stats_cache.lock() {
        *cache = Some((std::time::Instant::now(), stats.clone()));
    }
    Ok(stats)
}

#[tauri::command]
fn reset_settings_to_defaults(
    app: AppHandle,
    state: State<AppState>,
) -> Result<AppBootstrapPayload, String> {
    let next = AppSettings {
        onboarding_completed: true,
        ..Default::default()
    };
    save_settings(&app, &next)?;
    {
        let mut guard = state
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned".to_string())?;
        *guard = next.clone();
    }
    let _ = state
        .coordinator
        .apply_stealth_to_all(&app, &next.stealth)?;
    let _ = app.emit("hud:settings-updated", &next);
    info!("all settings restored to defaults");
    Ok(build_bootstrap_payload(&state))
}

#[tauri::command]
fn restart_onboarding(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let next = {
        let mut guard = state
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned".to_string())?;
        guard.onboarding_completed = false;
        guard.clone()
    };
    save_settings(&app, &next)?;
    let _ = app.emit("hud:settings-updated", &next);
    let _ = state
        .coordinator
        .set_window_visible(&app, "settings", false, false, &next.stealth);
    if let Some(onboarding) = app.get_webview_window("onboarding") {
        let _ = onboarding.center();
    }
    state
        .coordinator
        .set_window_visible(&app, "onboarding", true, true, &next.stealth)?;
    let _ = app.emit_to("onboarding", "hud:onboarding-reset", ());
    info!("onboarding wizard restarted from preferences");
    Ok(())
}

#[tauri::command]
fn update_settings(
    app: AppHandle,
    state: State<AppState>,
    next: AppSettings,
) -> Result<StealthStatus, String> {
    save_settings(&app, &next)?;
    let prev_stealth = {
        let mut guard = state
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned".to_string())?;
        let old = guard.stealth.clone();
        *guard = next.clone();
        old
    };
    let stealth = if stealth_hw_changed(&prev_stealth, &next.stealth) {
        state
            .coordinator
            .apply_stealth_to_all(&app, &next.stealth)?
    } else {
        let mut status = platform::current_stealth_status();
        status.non_activating = next.stealth.non_activating;
        #[cfg(target_os = "windows")]
        {
            status.capture_excluded = next.stealth.exclude_from_capture;
        }
        status.layered_stripped = !next.stealth.click_through;
        status
    };
    let _ = app.emit("hud:settings-updated", &next);
    Ok(stealth)
}

#[tauri::command]
fn set_provider_api_key(
    app: AppHandle,
    provider: String,
    api_key: String,
) -> Result<HashMap<String, bool>, String> {
    secrets::store_api_key(&provider, &api_key)?;
    let status = key_presence_map();
    let _ = app.emit("hud:keys-updated", &status);
    Ok(status)
}

#[tauri::command]
fn toggle_hud_visibility(
    app: AppHandle,
    state: State<AppState>,
) -> Result<HudVisibilitySnapshot, String> {
    let stealth = state
        .settings
        .lock()
        .map(|s| s.stealth.clone())
        .unwrap_or_default();
    state.coordinator.toggle_all_visibility(&app, &stealth)
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToastEventPayload {
    pub id: String,
    pub level: String,
    pub source: String,
    pub title: String,
    #[serde(default)]
    pub detail: Option<String>,
    pub timestamp_ms: u64,
}

fn emit_toast(
    app: &AppHandle,
    level: &str,
    source: &str,
    title: &str,
    detail: Option<&str>,
    id: Option<&str>,
    origin: Option<&str>,
) {
    let safe_title = secrets::redact_sensitive_tokens(title);
    let safe_detail = detail
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(secrets::redact_sensitive_tokens);
    let payload = ToastEventPayload {
        id: id.map(str::to_string).unwrap_or_else(|| {
            format!(
                "{source}:{}",
                safe_title.chars().take(48).collect::<String>()
            )
        }),
        level: level.to_ascii_lowercase(),
        source: source.to_string(),
        title: safe_title,
        detail: safe_detail,
        timestamp_ms: now_ms(),
    };
    let state = app.state::<AppState>();
    let _ = state.coordinator.set_toast_window_visible(app, true);
    for label in ["toast", "answer", "settings", "onboarding"] {
        if origin != Some(label) {
            let _ = app.emit_to(label, "hud:toast", &payload);
        }
    }
}

#[tauri::command]
fn push_toast(app: AppHandle, payload: ToastEventPayload, origin: Option<String>) {
    emit_toast(
        &app,
        &payload.level,
        &payload.source,
        &payload.title,
        payload.detail.as_deref(),
        Some(&payload.id),
        origin.as_deref(),
    );
}

#[tauri::command]
fn set_toast_window_visible(
    app: AppHandle,
    state: State<AppState>,
    visible: bool,
) -> Result<(), String> {
    state.coordinator.set_toast_window_visible(&app, visible)
}

#[tauri::command]
async fn detect_local_harnesses() -> Vec<HarnessInfo> {
    scan_local_harnesses().await
}

#[tauri::command]
fn get_cached_harness_models() -> HashMap<String, Vec<String>> {
    cached_harness_models()
}

#[tauri::command]
async fn list_harness_models(
    app: AppHandle,
    provider: LlmProviderId,
) -> Result<Vec<String>, String> {
    let models = query_harness_models(provider).await?;
    let payload = serde_json::json!({
        "provider": provider,
        "models": &models,
    });
    let _ = app.emit("hud:harness-models-updated", payload);
    Ok(models)
}

#[tauri::command]
fn cancel_active_inference(state: State<AppState>) {
    state.pipeline.cancel_flag.cancel();
    info!("active AI / harness inference cancelled");
}

#[tauri::command]
fn panic_wipe_hud(app: AppHandle, state: State<AppState>) -> Result<HudVisibilitySnapshot, String> {
    state.pipeline.cancel_flag.cancel();
    let _ = state.pipeline.stop_listening();
    state.pipeline.clear_history();
    if let Ok(mut chats) = state.chats.lock() {
        chats.reset_all_sessions();
        let _ = save_chats(&app, &chats);
        let _ = app.emit("hud:chats-updated", &*chats);
    }
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    state.typer.cancel();
    state.coordinator.panic_wipe(&app)
}

#[tauri::command]
fn toggle_click_through(app: AppHandle, state: State<AppState>) -> Result<StealthStatus, String> {
    let updated = {
        let mut guard = state
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned".to_string())?;
        guard.stealth.click_through = !guard.stealth.click_through;
        guard.clone()
    };
    save_settings(&app, &updated)?;
    let status = state
        .coordinator
        .apply_stealth_to_all(&app, &updated.stealth)?;
    let _ = app.emit("hud:settings-updated", &updated);
    Ok(status)
}

#[tauri::command]
fn set_pill_popover(app: AppHandle, state: State<AppState>, expanded: bool) -> Result<(), String> {
    state.coordinator.set_pill_popover(&app, expanded)
}

#[tauri::command]
fn open_answer_deck(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let gap = state.settings.lock().map(|s| s.window_gap_px).unwrap_or(10);
    state.coordinator.open_answer_deck(&app, gap)
}

#[tauri::command]
fn close_answer_deck(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    state.coordinator.close_answer_deck(&app)
}

#[tauri::command]
fn open_snipper(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let stealth = state
        .settings
        .lock()
        .map(|s| s.stealth.clone())
        .unwrap_or_default();
    state.coordinator.open_snipper(&app, &stealth)
}

#[tauri::command]
fn close_snipper(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let stealth = state
        .settings
        .lock()
        .map(|s| s.stealth.clone())
        .unwrap_or_default();
    state.coordinator.close_snipper(&app, &stealth)
}

static SETTINGS_HOTKEY_REGISTERED: AtomicBool = AtomicBool::new(false);

fn toggle_settings_surface(
    app: &AppHandle,
    state: &AppState,
    open: Option<bool>,
) -> Result<(), String> {
    let tracked_open = state.coordinator.snapshot().settings_open;
    let actually_visible = state
        .coordinator
        .is_window_actually_visible(app, "settings");
    let is_focused = app
        .get_webview_window("settings")
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false);
    // Only close on toggle when Settings is genuinely open, OS-visible, and focused.
    let currently_active = tracked_open && actually_visible && is_focused;
    let next_open = open.unwrap_or(!currently_active);
    let stealth = state
        .settings
        .lock()
        .map(|s| s.stealth.clone())
        .unwrap_or_default();
    state
        .coordinator
        .set_window_visible(app, "settings", next_open, next_open, &stealth)
}

#[tauri::command]
fn toggle_settings_window(
    app: AppHandle,
    state: State<AppState>,
    open: Option<bool>,
) -> Result<(), String> {
    toggle_settings_surface(&app, &state, open)
}

#[tauri::command]
fn is_settings_shortcut_registered() -> bool {
    SETTINGS_HOTKEY_REGISTERED.load(Ordering::Acquire)
}

#[tauri::command]
fn set_input_focus_unlock(
    app: AppHandle,
    state: State<AppState>,
    window_label: String,
    unlocked: bool,
) -> Result<StealthStatus, String> {
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    state
        .coordinator
        .set_input_focus_unlock(&app, &window_label, &settings, unlocked)
}

#[tauri::command]
fn begin_window_drag(window: WebviewWindow, state: State<AppState>) -> Result<(), String> {
    state.coordinator.begin_window_drag(&window)
}

#[tauri::command]
fn complete_onboarding(
    app: AppHandle,
    state: State<AppState>,
    next: AppSettings,
) -> Result<(), String> {
    let mut final_settings = next;
    final_settings.onboarding_completed = true;
    save_settings(&app, &final_settings)?;
    if let Ok(mut guard) = state.settings.lock() {
        *guard = final_settings.clone();
    }
    state.coordinator.set_window_visible(
        &app,
        "onboarding",
        false,
        false,
        &final_settings.stealth,
    )?;
    let _ = state
        .coordinator
        .apply_stealth_to_all(&app, &final_settings.stealth);
    let _ = app.emit("hud:settings-updated", &final_settings);
    Ok(())
}

#[tauri::command]
fn start_listening(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let settings = state
        .settings
        .lock()
        .map_err(|_| "settings lock poisoned".to_string())?
        .clone();
    state
        .pipeline
        .start_listening(app.clone(), settings.clone())?;
    if let Err(err) = state
        .coordinator
        .open_answer_deck(&app, settings.window_gap_px)
    {
        warn!(error = %err, "failed opening answer deck on voice capture start");
    }
    let _ = app.emit("hud:listening-changed", true);
    info!("live audio listening started");
    Ok(())
}

#[tauri::command]
fn stop_listening(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    state.pipeline.stop_listening()?;
    let _ = app.emit("hud:listening-changed", false);
    info!("live audio listening stopped");
    Ok(())
}

fn sync_active_chat_history(state: &AppState, store: &ChatStore) {
    state.pipeline.set_history(store.active_history_messages());
}

#[tauri::command]
fn create_chat_session(app: AppHandle, state: State<AppState>) -> Result<ChatStore, String> {
    let snapshot = {
        let mut guard = state
            .chats
            .lock()
            .map_err(|_| "chats lock poisoned".to_string())?;
        guard.create_session();
        save_chats(&app, &guard)?;
        sync_active_chat_history(&state, &guard);
        guard.clone()
    };
    let _ = app.emit("hud:chats-updated", &snapshot);
    info!(session_id = %snapshot.active_session_id, "created new chat session");
    Ok(snapshot)
}

#[tauri::command]
fn select_chat_session(
    app: AppHandle,
    state: State<AppState>,
    session_id: String,
) -> Result<ChatStore, String> {
    let snapshot = {
        let mut guard = state
            .chats
            .lock()
            .map_err(|_| "chats lock poisoned".to_string())?;
        guard.select_session(&session_id)?;
        save_chats(&app, &guard)?;
        sync_active_chat_history(&state, &guard);
        guard.clone()
    };
    let _ = app.emit("hud:chats-updated", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn delete_chat_session(
    app: AppHandle,
    state: State<AppState>,
    session_id: String,
) -> Result<ChatStore, String> {
    let snapshot = {
        let mut guard = state
            .chats
            .lock()
            .map_err(|_| "chats lock poisoned".to_string())?;
        guard.delete_session(&session_id)?;
        save_chats(&app, &guard)?;
        sync_active_chat_history(&state, &guard);
        guard.clone()
    };
    let _ = app.emit("hud:chats-updated", &snapshot);
    info!(deleted = %session_id, active = %snapshot.active_session_id, "deleted chat session");
    Ok(snapshot)
}

#[tauri::command]
fn clear_session_history(app: AppHandle, state: State<AppState>) {
    // Starts a fresh active chat while keeping previous stored chats accessible via < >.
    if let Ok(mut guard) = state.chats.lock() {
        guard.create_session();
        let _ = save_chats(&app, &guard);
        sync_active_chat_history(&state, &guard);
        let _ = app.emit("hud:chats-updated", &*guard);
    } else {
        state.pipeline.clear_history();
        let _ = app.emit("hud:history-cleared", ());
    }
    info!("started new chat session");
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionDeltaEvent<'a> {
    session_id: &'a str,
    #[serde(flatten)]
    delta: &'a StreamDelta,
}

fn emit_loading_answer_card(
    app: &AppHandle,
    state: &AppState,
    settings: &AppSettings,
    session_id: &str,
    request_id: &str,
    source: &str,
    preview_prompt: &str,
) {
    let _ = state
        .coordinator
        .open_answer_deck(app, settings.window_gap_px);
    if let Ok(mut chats) = state.chats.lock() {
        chats.upsert_entry_init(
            session_id,
            StoredAnswerEntry {
                id: request_id.to_string(),
                prompt: preview_prompt.to_string(),
                source: source.to_string(),
                skill_id: settings.active_skill.clone(),
                provider: None,
                model: None,
                latency_ms: None,
                ocr_elapsed_ms: None,
                content: String::new(),
                streaming: true,
                error: None,
                created_at: now_ms(),
            },
        );
    }
    let payload = serde_json::json!({
        "sessionId": session_id,
        "requestId": request_id,
        "prompt": preview_prompt,
        "source": source,
        "skillId": settings.active_skill,
    });
    let _ = app.emit_to("answer", "hud:answer-init", payload);
}

fn emit_answer_error_delta(
    app: &AppHandle,
    state: &AppState,
    session_id: &str,
    request_id: &str,
    err: &str,
) {
    if let Ok(mut chats) = state.chats.lock() {
        chats.finalize_entry(
            session_id,
            request_id,
            None,
            None,
            None,
            None,
            Some(err.to_string()),
        );
        let _ = save_chats(app, &chats);
        let _ = app.emit("hud:chats-updated", &*chats);
    }
    let delta = StreamDelta {
        request_id: request_id.to_string(),
        kind: "error",
        provider: None,
        model: None,
        text: None,
        error: Some(err.to_string()),
        latency_ms: None,
        status: None,
        sources: None,
        research_ms: None,
    };
    let _ = app.emit_to(
        "answer",
        "hud:answer-delta",
        SessionDeltaEvent {
            session_id,
            delta: &delta,
        },
    );
    emit_toast(
        app,
        "error",
        "pipeline",
        "Capture / Solve failed",
        Some(err),
        Some(request_id),
        None,
    );
}

struct StreamDispatchRequest {
    session_id: String,
    request_id: String,
    preview_prompt: String,
    prompt: String,
    source: String,
    ocr_elapsed_ms: Option<u64>,
    image_jpeg: Option<Vec<u8>>,
}

async fn dispatch_answer_prompt(
    app: &AppHandle,
    state: &State<'_, AppState>,
    req: StreamDispatchRequest,
) -> Result<(), String> {
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let profile = state
        .profile
        .lock()
        .map_err(|_| "profile lock poisoned".to_string())?
        .clone();

    state
        .coordinator
        .open_answer_deck(app, settings.window_gap_px)?;

    let history_for_session = if let Ok(mut chats) = state.chats.lock() {
        let hist = chats.history_messages_for(&req.session_id);
        chats.upsert_entry_init(
            &req.session_id,
            StoredAnswerEntry {
                id: req.request_id.clone(),
                prompt: req.preview_prompt.clone(),
                source: req.source.clone(),
                skill_id: settings.active_skill.clone(),
                provider: None,
                model: None,
                latency_ms: None,
                ocr_elapsed_ms: req.ocr_elapsed_ms,
                content: String::new(),
                streaming: true,
                error: None,
                created_at: now_ms(),
            },
        );
        hist
    } else {
        state.pipeline.snapshot_history()
    };

    let mut init_payload = serde_json::json!({
        "sessionId": req.session_id,
        "requestId": req.request_id,
        "prompt": req.preview_prompt,
        "source": req.source,
        "skillId": settings.active_skill,
    });
    if let Some(ms) = req.ocr_elapsed_ms {
        init_payload["ocrElapsedMs"] = serde_json::json!(ms);
    }
    let _ = app.emit_to("answer", "hud:answer-init", init_payload);

    let target_session_id = req.session_id.clone();
    let request_id_copy = req.request_id.clone();
    let mut last_provider: Option<String> = None;
    let mut last_model: Option<String> = None;
    let mut last_latency: Option<u64> = None;
    let mut last_error: Option<String> = None;

    let stream_res = state
        .pipeline
        .run_prompt_with_stream(
            app,
            &settings,
            &profile,
            PromptRunInput {
                request_id: req.request_id,
                prompt: req.prompt,
                image_jpeg: req.image_jpeg,
                history_override: Some(history_for_session),
            },
            |delta| {
                if delta.provider.is_some() {
                    last_provider = delta.provider.clone();
                }
                if delta.model.is_some() {
                    last_model = delta.model.clone();
                }
                if delta.latency_ms.is_some() {
                    last_latency = delta.latency_ms;
                }
                if let Some(err) = &delta.error {
                    last_error = Some(err.clone());
                }
                let _ = app.emit_to(
                    "answer",
                    "hud:answer-delta",
                    SessionDeltaEvent {
                        session_id: &target_session_id,
                        delta: &delta,
                    },
                );
            },
        )
        .await;

    let (final_content, final_error) = match &stream_res {
        Ok(answer) => (Some(answer.clone()), None),
        Err(err) => {
            let msg = last_error.or_else(|| Some(err.clone()));
            emit_toast(
                app,
                "error",
                "ai:router",
                "AI / Harness request failed",
                msg.as_deref(),
                Some(&request_id_copy),
                None,
            );
            (None, msg)
        }
    };

    if let Ok(mut chats) = state.chats.lock() {
        chats.finalize_entry(
            &target_session_id,
            &request_id_copy,
            last_provider,
            last_model,
            last_latency,
            final_content,
            final_error,
        );
        let _ = save_chats(app, &chats);
        sync_active_chat_history(state, &chats);
        let _ = app.emit("hud:chats-updated", &*chats);
    }

    stream_res.map(|_| ())
}

#[tauri::command]
async fn capture_and_solve(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    rect: Option<CaptureRect>,
    custom_prompt: Option<String>,
    skip_if_unchanged: bool,
) -> Result<CaptureSummary, String> {
    let settings = state
        .settings
        .lock()
        .map_err(|_| "settings lock poisoned".to_string())?
        .clone();
    let (scale, origin_override) = if rect.is_some() {
        app.get_webview_window("snipper")
            .map(|w| {
                let s = w.scale_factor().unwrap_or(1.0);
                let pos = w.outer_position().ok().map(|p| (p.x, p.y));
                (s, pos)
            })
            .unwrap_or_else(|| {
                let s = app
                    .get_webview_window("pill")
                    .and_then(|w| w.scale_factor().ok())
                    .unwrap_or(1.0);
                (s, None)
            })
    } else {
        let s = app
            .get_webview_window("pill")
            .and_then(|w| w.scale_factor().ok())
            .unwrap_or(1.0);
        (s, None)
    };

    let target_session_id = state
        .chats
        .lock()
        .map(|c| c.active_session_id.clone())
        .unwrap_or_default();

    let source_kind = if rect.is_some() { "snip" } else { "screen" };
    if !skip_if_unchanged {
        let initial_preview = if rect.is_some() {
            "Capturing selected region and analyzing..."
        } else {
            "Capturing screen and analyzing..."
        };
        emit_loading_answer_card(
            &app,
            &state,
            &settings,
            &target_session_id,
            &request_id,
            source_kind,
            initial_preview,
        );
    }

    let pipeline = Arc::clone(&state.pipeline);
    let settings_for_cap = settings.clone();
    let capture_res = tokio::task::spawn_blocking(move || {
        pipeline.capture_screen_for_solve(
            scale,
            rect,
            origin_override,
            &settings_for_cap,
            skip_if_unchanged,
        )
    })
    .await
    .map_err(|e| format!("capture worker panicked: {e}"))
    .and_then(|r| r);

    let (summary, base_prompt, jpeg) = match capture_res {
        Ok(val) => val,
        Err(err) => {
            error!(source = source_kind, error = %err, "screen capture/OCR failed");
            if !skip_if_unchanged {
                emit_answer_error_delta(&app, &state, &target_session_id, &request_id, &err);
            }
            return Err(err);
        }
    };

    if summary.skipped_unchanged {
        return Ok(summary);
    }

    let final_prompt = match custom_prompt.filter(|p| !p.trim().is_empty()) {
        Some(custom) => format!("{custom}\n\n{base_prompt}"),
        None => base_prompt,
    };

    if let Err(err) = dispatch_answer_prompt(
        &app,
        &state,
        StreamDispatchRequest {
            session_id: target_session_id,
            request_id: request_id.clone(),
            preview_prompt: summary.ocr_preview.clone(),
            prompt: final_prompt,
            source: source_kind.to_string(),
            ocr_elapsed_ms: summary.ocr_elapsed_ms,
            image_jpeg: jpeg,
        },
    )
    .await
    {
        error!(source = source_kind, error = %err, "AI solve dispatch failed");
        return Err(err);
    }

    Ok(summary)
}

#[tauri::command]
async fn ask_ai_prompt(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    prompt: String,
    source: Option<String>,
) -> Result<(), String> {
    let target_session_id = state
        .chats
        .lock()
        .map(|c| c.active_session_id.clone())
        .unwrap_or_default();
    dispatch_answer_prompt(
        &app,
        &state,
        StreamDispatchRequest {
            session_id: target_session_id,
            request_id,
            preview_prompt: prompt.clone(),
            prompt,
            source: source.unwrap_or_else(|| "chat".to_string()),
            ocr_elapsed_ms: None,
            image_jpeg: None,
        },
    )
    .await
}

#[tauri::command]
async fn solve_dropped_file(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    path: String,
) -> Result<(), String> {
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let target_session_id = state
        .chats
        .lock()
        .map(|c| c.active_session_id.clone())
        .unwrap_or_default();
    emit_loading_answer_card(
        &app,
        &state,
        &settings,
        &target_session_id,
        &request_id,
        "screen",
        "Reading dropped file...",
    );
    let pipeline = Arc::clone(&state.pipeline);
    let drop_path = PathBuf::from(path);
    let prepared = tokio::task::spawn_blocking(move || {
        pipeline.prepare_dropped_file_for_solve(&drop_path, &settings)
    })
    .await
    .map_err(|e| format!("drop worker panicked: {e}"))
    .and_then(|r| r);

    let prepared = match prepared {
        Ok(p) => p,
        Err(err) => {
            error!(error = %err, "dropped file solve failed");
            emit_answer_error_delta(&app, &state, &target_session_id, &request_id, &err);
            return Err(err);
        }
    };

    dispatch_answer_prompt(
        &app,
        &state,
        StreamDispatchRequest {
            session_id: target_session_id,
            request_id,
            preview_prompt: prepared.preview,
            prompt: prepared.prompt,
            source: "screen".to_string(),
            ocr_elapsed_ms: prepared.ocr_elapsed_ms,
            image_jpeg: prepared.image_jpeg,
        },
    )
    .await
}

#[tauri::command]
fn read_dropped_text(path: String) -> Result<String, String> {
    read_dropped_text_file(&PathBuf::from(path))
}

#[tauri::command]
fn list_whisper_models(state: State<AppState>) -> Vec<WhisperModelSpec> {
    state.pipeline.whisper.list_models()
}

#[tauri::command]
async fn download_whisper_model(
    state: State<'_, AppState>,
    model_id: WhisperModelId,
    on_progress: Channel<ModelDownloadProgress>,
) -> Result<String, String> {
    let vad_dest = state.pipeline.models_dir.join("ggml-silero-v5.1.2.bin");
    if !vad_dest.is_file() {
        let _ = download_file_atomic(
            &state.pipeline.download_client,
            SILERO_VAD_MODEL_URL,
            &vad_dest,
            |_, _| {},
        )
        .await;
    }

    info!(?model_id, "starting whisper model download");
    let path = state
        .pipeline
        .whisper
        .download_model(
            &state.pipeline.download_client,
            model_id,
            &state.download_control,
            |prog| {
                let _ = on_progress.send(prog);
            },
        )
        .await?;
    info!(?model_id, path = %path.display(), "whisper model download complete");
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
fn pause_whisper_download(state: State<AppState>) {
    state.download_control.pause();
    info!("whisper model download paused");
}

#[tauri::command]
fn resume_whisper_download(state: State<AppState>) {
    state.download_control.resume();
    info!("whisper model download resumed");
}

#[tauri::command]
fn cancel_whisper_download(state: State<AppState>) {
    state.download_control.cancel();
    info!("whisper model download cancelled");
}

#[tauri::command]
async fn verify_provider_key(
    state: State<'_, AppState>,
    provider: LlmProviderId,
    api_key: Option<String>,
    base_url: Option<String>,
    command: Option<String>,
    cli_args: Option<String>,
    harness_protocol: Option<HarnessProtocol>,
) -> Result<String, String> {
    if is_harness_provider(provider) {
        return probe_harness(
            provider,
            command.as_deref(),
            cli_args.as_deref(),
            harness_protocol,
        )
        .await;
    }

    let provider_str = match provider {
        LlmProviderId::Gemini => "gemini",
        LlmProviderId::Groq => "groq",
        LlmProviderId::Openrouter => "openrouter",
        LlmProviderId::Openai => "openai",
        LlmProviderId::Anthropic => "anthropic",
        LlmProviderId::Ollama => "ollama",
        LlmProviderId::Custom => "custom",
        other => {
            return Err(format!("Unsupported API provider `{other:?}`"));
        }
    };
    let effective_key = api_key
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| secrets::load_api_key(provider_str))
        .unwrap_or_default();

    verify_provider_api_key(
        &state.pipeline.http_client,
        provider,
        base_url.as_deref(),
        &effective_key,
    )
    .await
}

#[tauri::command]
fn get_app_logs() -> Vec<LogEntry> {
    logger::list_entries()
}

#[tauri::command]
fn clear_app_logs() {
    logger::clear_entries();
}

#[tauri::command]
fn log_frontend_event(level: String, source: String, message: String) {
    logger::record(&level, &source, &message);
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("Only http/https URLs are permitted".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/c", "start", "", trimmed])
            .spawn()
            .map_err(|e| format!("failed opening browser: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("failed opening browser: {e}"))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("failed opening browser: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn get_candidate_profile(state: State<AppState>) -> CandidateProfile {
    state.profile.lock().map(|p| p.clone()).unwrap_or_default()
}

#[tauri::command]
fn get_person_md(app: AppHandle) -> Result<PersonMdPayload, String> {
    let (path, content) = load_person_md(&app)?;
    Ok(build_person_payload(&path, &content))
}

#[tauri::command]
fn save_person_md_cmd(app: AppHandle, content: String) -> Result<PersonMdPayload, String> {
    save_person_md(&app, &content)
}

#[tauri::command]
fn open_person_md_file(app: AppHandle) -> Result<String, String> {
    let (path, _) = load_person_md(&app)?;
    let path_str = path.to_string_lossy().into_owned();
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &path_str])
            .spawn()
            .map_err(|e| format!("failed opening person.md: {e}"))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&path_str)
            .spawn()
            .map_err(|e| format!("failed opening person.md: {e}"))?;
    }
    Ok(path_str)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GitHubSyncResult {
    repo_count: usize,
    person: PersonMdPayload,
}

#[tauri::command]
async fn sync_person_from_github(
    app: AppHandle,
    state: State<'_, AppState>,
    username: Option<String>,
) -> Result<GitHubSyncResult, String> {
    let (_, existing) = load_person_md(&app)?;
    let links = parse_person_links(&existing);
    let resolved_user = username
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or(links.github_username)
        .or_else(|| {
            state
                .settings
                .lock()
                .ok()
                .map(|s| s.github_username.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .ok_or_else(|| {
            "Add your GitHub profile URL to person.md or enter a username before syncing."
                .to_string()
        })?;

    let (repo_count, generated_md) = ai::research::github::sync_github_profile_repos(
        &state.pipeline.http_client,
        &resolved_user,
    )
    .await?;
    let merged = merge_synced_github_section(&existing, &generated_md);
    let saved = save_person_md(&app, &merged)?;
    if let Ok(mut guard) = state.settings.lock()
        && guard.github_username.trim().is_empty()
    {
        guard.github_username = resolved_user;
        let _ = save_settings(&app, &guard);
    }
    let _ = person_md_path(&app);
    Ok(GitHubSyncResult {
        repo_count,
        person: saved,
    })
}

#[derive(Debug, Clone, serde::Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct PersonaTurn {
    role: String,
    text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PersonaBuilderResponse {
    mode: String,
    done: bool,
    message: String,
    provider: Option<String>,
    model: Option<String>,
    person: Option<PersonMdPayload>,
}

#[tauri::command]
async fn persona_builder_turn(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: String,
    turns: Vec<PersonaTurn>,
    raw_input: Option<String>,
) -> Result<PersonaBuilderResponse, String> {
    let settings = state
        .settings
        .lock()
        .map_err(|_| "settings lock poisoned".to_string())?
        .clone();
    let (_, existing_md) = load_person_md(&app)?;
    let extra_note = raw_input.unwrap_or_default();
    let extra_trimmed = extra_note.trim();

    let (system_prompt, history, user_prompt) = match mode.as_str() {
        "ask" => {
            let mut chat_hist: Vec<ai::providers::ChatMessage> = turns
                .iter()
                .filter(|t| !t.text.trim().is_empty())
                .map(|t| ai::providers::ChatMessage {
                    role: if t.role == "assistant" {
                        "assistant".to_string()
                    } else {
                        "user".to_string()
                    },
                    text: t.text.trim().to_string(),
                })
                .collect();
            let prompt = if !extra_trimmed.is_empty() {
                extra_trimmed.to_string()
            } else if chat_hist.last().is_some_and(|m| m.role == "user") {
                chat_hist.pop().map(|m| m.text).unwrap_or_default()
            } else {
                "Start the onboarding interview now by asking the single highest-value question missing from my person.md."
                    .to_string()
            };
            (
                build_persona_interviewer_prompt(&existing_md),
                chat_hist,
                prompt,
            )
        }
        "quick_update" => {
            if extra_trimmed.is_empty() {
                return Err(
                    "Enter some knowledge, bio notes, project details, or links first.".to_string(),
                );
            }
            let prompt = format!(
                "Update my `person.md` by merging these new facts cleanly into the right sections:\n\n{extra_trimmed}"
            );
            (
                build_persona_synthesize_prompt(&existing_md),
                Vec::new(),
                prompt,
            )
        }
        "synthesize" => {
            let mut transcript = String::new();
            if !extra_trimmed.is_empty() {
                transcript.push_str("## Additional Notes\n");
                transcript.push_str(extra_trimmed);
                transcript.push_str("\n\n");
            }
            if !turns.is_empty() {
                transcript.push_str("## Interview Q&A\n");
                for t in &turns {
                    if t.text.trim().is_empty() {
                        continue;
                    }
                    let label = if t.role == "assistant" {
                        "Interviewer"
                    } else {
                        "Candidate"
                    };
                    transcript.push_str(&format!("{label}: {}\n\n", t.text.trim()));
                }
            }
            if transcript.trim().is_empty() {
                return Err(
                    "Share at least one note or answer before building person.md.".to_string(),
                );
            }
            (
                build_persona_synthesize_prompt(&existing_md),
                Vec::new(),
                transcript.trim().to_string(),
            )
        }
        other => return Err(format!("Unknown persona builder mode `{other}`")),
    };

    let req = ai::providers::InferenceRequest {
        system_prompt,
        history,
        user_prompt,
        image_jpeg: None,
        enable_google_search: false,
    };

    let mut full = String::new();
    let mut used_provider: Option<String> = None;
    let mut used_model: Option<String> = None;
    let req_id = format!("persona-{}", now_ms());

    let res = ai::router::run_with_failover(
        &state.pipeline.http_client,
        &settings.routes,
        settings.harness_timeout_secs,
        &state.pipeline.cancel_flag,
        &req_id,
        &req,
        |delta| {
            if delta.provider.is_some() {
                used_provider = delta.provider;
            }
            if delta.model.is_some() {
                used_model = delta.model;
            }
            if delta.kind == "chunk"
                && let Some(t) = delta.text
            {
                full.push_str(&t);
            }
        },
    )
    .await;

    if let Err(err) = res {
        emit_toast(
            &app,
            "error",
            "persona",
            "Persona Builder failed",
            Some(&err),
            Some("persona-builder"),
            None,
        );
        return Err(err);
    }

    if mode == "ask" {
        let (done, message) = parse_interviewer_reply(&full);
        return Ok(PersonaBuilderResponse {
            mode,
            done,
            message,
            provider: used_provider,
            model: used_model,
            person: None,
        });
    }

    let cleaned = extract_markdown_document(&full);
    if cleaned.trim().len() < 12 {
        return Err(
            "Agent returned empty person.md content. Try again or add more detail.".to_string(),
        );
    }
    let merged = preserve_synced_github_block(&existing_md, &cleaned);
    let saved = save_person_md(&app, &merged)?;
    Ok(PersonaBuilderResponse {
        mode,
        done: true,
        message: "Updated person.md from your answers and notes.".to_string(),
        provider: used_provider,
        model: used_model,
        person: Some(saved),
    })
}

#[tauri::command]
fn list_monitors(app: AppHandle, state: State<AppState>) -> Vec<MonitorInfo> {
    state.coordinator.list_monitors(&app)
}

#[tauri::command]
fn move_hud_to_monitor(
    app: AppHandle,
    state: State<AppState>,
    index: usize,
) -> Result<MonitorInfo, String> {
    let info = state.coordinator.move_all_to_monitor(&app, index)?;
    if let Ok(mut guard) = state.settings.lock() {
        guard.preferred_monitor_index = Some(index);
        let _ = save_settings(&app, &guard);
        let _ = app.emit("hud:settings-updated", &*guard);
    }
    Ok(info)
}

#[tauri::command]
fn save_candidate_profile(
    app: AppHandle,
    state: State<AppState>,
    profile: CandidateProfile,
) -> Result<(), String> {
    save_profile(&app, &profile)?;
    if let Ok(mut guard) = state.profile.lock() {
        *guard = profile;
    }
    Ok(())
}

#[tauri::command]
fn save_skill_prompt(app: AppHandle, skill_id: String, markdown: String) -> Result<String, String> {
    let path = save_custom_skill(&app, &skill_id, &markdown)?;
    Ok(path.to_string_lossy().into_owned())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TyperStateEvent {
    state: &'static str,
    typed_chars: usize,
    total_chars: usize,
}

#[tauri::command]
async fn auto_type_text(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
) -> Result<(), String> {
    let (wpm, trim_indent) = state
        .settings
        .lock()
        .map(|s| (s.typer_wpm, s.typer_trim_indent))
        .unwrap_or((88, true));

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        use tauri_plugin_clipboard_manager::ClipboardExt;
        let typer = state.typer.clone();
        let app_handle = app.clone();
        let text_for_fallback = text.clone();
        // Dispatch after short delay so cursor stays cleanly in foreground editor.
        tokio::time::sleep(std::time::Duration::from_millis(220)).await;
        let res = tokio::task::spawn_blocking(move || {
            let mut last_state = "";
            let mut last_emit_chars = 0usize;
            typer.type_text_with_progress(
                &text,
                &TyperOptions {
                    wpm,
                    trim_auto_indent: trim_indent,
                },
                |state_str, typed_chars, total_chars| {
                    // Emit on every state transition and periodically during typing to keep UI snappy.
                    if state_str != last_state
                        || typed_chars == total_chars
                        || typed_chars.saturating_sub(last_emit_chars) >= 8
                    {
                        last_state = state_str;
                        last_emit_chars = typed_chars;
                        let _ = app_handle.emit(
                            "hud:typer-state",
                            TyperStateEvent {
                                state: state_str,
                                typed_chars,
                                total_chars,
                            },
                        );
                    }
                },
            )
        })
        .await
        .map_err(|e| format!("typer task error: {e}"))?;

        if let Err(err) = res {
            #[cfg(target_os = "windows")]
            if err.contains("Administrator") {
                let _ = app.clipboard().write_text(text_for_fallback);
                return Err(
                    "Target window is running as Administrator (Windows UIPI blocks typing from standard apps). Snippet copied to clipboard — press Ctrl+V to paste, or run @OpenCluely V2 as Administrator."
                        .to_string(),
                );
            }
            #[cfg(target_os = "linux")]
            if !err.contains("stopped") && !err.contains("empty") {
                let _ = app.clipboard().write_text(text_for_fallback);
                let msg = format!("{err} Snippet copied to clipboard — press Ctrl+V to paste.");
                emit_toast(
                    &app,
                    "warning",
                    "typer",
                    "Auto-type unavailable",
                    Some(&msg),
                    Some("typer-fallback"),
                    None,
                );
                return Err(msg);
            }
            emit_toast(
                &app,
                "error",
                "typer",
                "Auto-type failed",
                Some(&err),
                Some("typer-error"),
                None,
            );
            return Err(err);
        }
        Ok(())
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (app, text, wpm, trim_indent);
        Err("Auto-typer is not implemented on this platform yet".to_string())
    }
}

#[tauri::command]
fn pause_auto_type(app: AppHandle, state: State<AppState>) {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        state.typer.pause();
        if state.typer.is_active() {
            let _ = app.emit(
                "hud:typer-state",
                TyperStateEvent {
                    state: "paused",
                    typed_chars: 0,
                    total_chars: 0,
                },
            );
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let _ = (app, state);
}

#[tauri::command]
fn resume_auto_type(app: AppHandle, state: State<AppState>) {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        state.typer.resume();
        if state.typer.is_active() {
            let _ = app.emit(
                "hud:typer-state",
                TyperStateEvent {
                    state: "typing",
                    typed_chars: 0,
                    total_chars: 0,
                },
            );
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let _ = (app, state);
}

#[tauri::command]
fn cancel_auto_type(app: AppHandle, state: State<AppState>) {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        state.typer.cancel();
        let _ = app.emit(
            "hud:typer-state",
            TyperStateEvent {
                state: "cancelled",
                typed_chars: 0,
                total_chars: 0,
            },
        );
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let _ = (app, state);
}

#[tauri::command]
fn quit_app(app: AppHandle, state: State<AppState>) {
    let _ = state.pipeline.stop_listening();
    app.exit(0);
}

fn register_global_shortcuts(app: &AppHandle) {
    let gs = app.global_shortcut();
    let specs: &[(&str, &str)] = &[
        ("Alt+H", "visibility"),
        ("CommandOrControl+Shift+V", "visibility"),
        ("CommandOrControl+Alt+Q", "panic"),
        ("Alt+A", "click_through"),
        ("CommandOrControl+Shift+S", "snap"),
        ("CommandOrControl+Shift+A", "snip"),
        ("Alt+R", "mic_toggle"),
        ("CommandOrControl+Shift+C", "chat_focus"),
        ("CommandOrControl+Comma", "settings"),
    ];

    for (accelerator, action) in specs {
        let action_name = (*action).to_string();
        if let Err(err) = gs.on_shortcut(*accelerator, move |app_handle, _shortcut, event| {
            if event.state != ShortcutState::Pressed {
                return;
            }
            let state = app_handle.state::<AppState>();
            match action_name.as_str() {
                "visibility" => {
                    let stealth = state
                        .settings
                        .lock()
                        .map(|s| s.stealth.clone())
                        .unwrap_or_default();
                    let _ = state
                        .coordinator
                        .toggle_all_visibility(app_handle, &stealth);
                }
                "panic" => {
                    state.pipeline.cancel_flag.cancel();
                    let _ = state.pipeline.stop_listening();
                    state.pipeline.clear_history();
                    if let Ok(mut chats) = state.chats.lock() {
                        chats.reset_all_sessions();
                        let _ = save_chats(app_handle, &chats);
                        let _ = app_handle.emit("hud:chats-updated", &*chats);
                    }
                    #[cfg(any(target_os = "windows", target_os = "linux"))]
                    state.typer.cancel();
                    let _ = state.coordinator.panic_wipe(app_handle);
                }
                "click_through" => {
                    if let Ok(mut settings) = state.settings.lock() {
                        settings.stealth.click_through = !settings.stealth.click_through;
                        let clone = settings.clone();
                        drop(settings);
                        let _ = save_settings(app_handle, &clone);
                        let _ = state
                            .coordinator
                            .apply_stealth_to_all(app_handle, &clone.stealth);
                        let _ = app_handle.emit("hud:settings-updated", &clone);
                    }
                }
                "snap" => {
                    let _ = app_handle.emit("hud:shortcut-snap", ());
                }
                "snip" => {
                    let stealth = state
                        .settings
                        .lock()
                        .map(|s| s.stealth.clone())
                        .unwrap_or_default();
                    let _ = state.coordinator.open_snipper(app_handle, &stealth);
                    let _ = app_handle.emit("hud:shortcut-snip", ());
                }
                "mic_toggle" => {
                    let _ = app_handle.emit("hud:shortcut-mic", ());
                }
                "chat_focus" => {
                    let gap = state.settings.lock().map(|s| s.window_gap_px).unwrap_or(10);
                    let _ = state.coordinator.open_answer_deck(app_handle, gap);
                    let _ = app_handle.emit("hud:focus-followup", ());
                }
                "settings" => {
                    let _ = toggle_settings_surface(app_handle, &state, None);
                }
                _ => {}
            }
        }) {
            warn!(shortcut = %accelerator, error = %err, "failed registering global shortcut");
            if *action == "settings" {
                SETTINGS_HOTKEY_REGISTERED.store(false, Ordering::Release);
            }
        } else if *action == "settings" {
            SETTINGS_HOTKEY_REGISTERED.store(true, Ordering::Release);
        }
    }
}

pub fn run() {
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "opencluely=info,opencluely_lib=info".into());
    tracing_subscriber::registry()
        .with(env_filter)
        .with(tracing_subscriber::fmt::layer())
        .with(logger::CaptureLogLayer)
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            let state = app.state::<AppState>();
            let stealth = state
                .settings
                .lock()
                .map(|s| s.stealth.clone())
                .unwrap_or_default();
            let wants_toggle = args.iter().any(|a| a == "--toggle");
            let wants_show = args.iter().any(|a| a == "--show");
            let is_hidden = !state.coordinator.snapshot().hud_visible;
            if wants_toggle || (wants_show && is_hidden) || is_hidden {
                let _ = state.coordinator.toggle_all_visibility(app, &stealth);
                info!(
                    toggle = wants_toggle,
                    "HUD visibility toggled via CLI/single-instance"
                );
            } else {
                info!("second instance suppressed cleanly without stealing focus");
            }
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let loaded = load_settings(app.handle());
            let profile = load_profile(app.handle());
            let chats = load_chats(app.handle());
            let local_data = app
                .path()
                .app_local_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("OpenCluely"));
            logger::init_log_file(local_data.join("logs").join("opencluely.log"));
            init_scratch_dir(local_data.join("harness-cwd"));
            let models_dir = local_data.join("models");

            let coordinator = WindowCoordinator::default();
            if let Err(err) = coordinator.initialize_hud(app.handle(), &loaded) {
                warn!(error = %err, "HUD initialization warning");
            }

            let pipeline = Arc::new(PipelineRuntime::new(models_dir));
            pipeline.set_history(chats.active_history_messages());
            app.manage(AppState {
                settings: Mutex::new(loaded),
                profile: Mutex::new(profile),
                chats: Mutex::new(chats),
                github_stats_cache: Mutex::new(None),
                coordinator,
                pipeline,
                download_control: DownloadControl::default(),
                #[cfg(any(target_os = "windows", target_os = "linux"))]
                typer: PlatformKeyTyper::default(),
            });
            register_global_shortcuts(app.handle());
            let startup_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(220)).await;
                let st = startup_handle.state::<AppState>();
                let current = st.settings.lock().map(|s| s.clone()).unwrap_or_default();
                st.coordinator
                    .ensure_startup_surfaces(&startup_handle, &current);
            });
            info!("@OpenCluely V2 HUD & Native Core active");
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let label = window.label();
                if matches!(
                    label,
                    "settings" | "answer" | "snipper" | "onboarding" | "toast"
                ) {
                    api.prevent_close();
                    let app = window.app_handle();
                    let state = app.state::<AppState>();
                    let stealth = state
                        .settings
                        .lock()
                        .map(|s| s.stealth.clone())
                        .unwrap_or_default();
                    let _ = state
                        .coordinator
                        .set_window_visible(app, label, false, false, &stealth);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_app_state,
            get_github_repo_stats,
            update_settings,
            reset_settings_to_defaults,
            restart_onboarding,
            set_provider_api_key,
            toggle_hud_visibility,
            panic_wipe_hud,
            toggle_click_through,
            set_pill_popover,
            open_answer_deck,
            close_answer_deck,
            open_snipper,
            close_snipper,
            toggle_settings_window,
            is_settings_shortcut_registered,
            set_input_focus_unlock,
            begin_window_drag,
            complete_onboarding,
            detect_local_harnesses,
            get_cached_harness_models,
            list_harness_models,
            cancel_active_inference,
            push_toast,
            set_toast_window_visible,
            start_listening,
            stop_listening,
            create_chat_session,
            select_chat_session,
            delete_chat_session,
            clear_session_history,
            capture_and_solve,
            ask_ai_prompt,
            solve_dropped_file,
            read_dropped_text,
            list_whisper_models,
            download_whisper_model,
            pause_whisper_download,
            resume_whisper_download,
            cancel_whisper_download,
            verify_provider_key,
            get_app_logs,
            clear_app_logs,
            log_frontend_event,
            open_external_url,
            get_candidate_profile,
            save_candidate_profile,
            get_person_md,
            save_person_md_cmd,
            open_person_md_file,
            sync_person_from_github,
            persona_builder_turn,
            list_monitors,
            move_hud_to_monitor,
            save_skill_prompt,
            auto_type_text,
            pause_auto_type,
            resume_auto_type,
            cancel_auto_type,
            quit_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running OpenCluely");
}
