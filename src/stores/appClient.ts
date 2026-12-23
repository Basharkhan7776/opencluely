import { Channel, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview, type DragDropEvent } from '@tauri-apps/api/webview';
import type {
  AnswerInitPayload,
  AppSettings,
  CandidateProfile,
  CaptureRect,
  ChatSession,
  ChatStorePayload,
  GitHubRepoStats,
  GitHubSyncResult,
  HarnessInfo,
  HarnessProtocol,
  HudVisibilitySnapshot,
  HudWindowLabel,
  LlmProviderId,
  LogEntry,
  ModelDownloadProgress,
  MonitorInfo,
  PersonaBuilderResponse,
  PersonaTurn,
  PersonMdPayload,
  StealthStatus,
  StreamDelta,
  ToastPayload,
  TranscriptLine,
  TyperStatusPayload,
  WhisperModelId,
  WhisperModelSpec,
} from '@/lib/types';

export interface AppBootstrapPayload {
  os: string;
  settings: AppSettings;
  stealth: StealthStatus;
  visibility: HudVisibilitySnapshot;
  apiKeysConfigured: Record<string, boolean>;
  chats?: ChatSession[];
  activeChatId?: string;
}

export const defaultSettings: AppSettings = {
  codingLanguage: 'auto',
  activeSkill: 'auto',
  audioSourceMode: 'dual',
  sttEngine: 'local_whisper',
  whisperModel: 'small.q5_0',
  whisperLanguage: 'en',
  vadSilenceMs: 1800,
  ocrPreferTextFastPath: true,
  liveWatchEnabled: false,
  liveWatchIntervalMs: 2500,
  stealth: {
    excludeFromCapture: true,
    nonActivating: true,
    opaqueMode: true,
    clickThrough: false,
    lockCursor: true,
    opacity: 0.96,
  },
  windowGapPx: 12,
  harnessTimeoutSecs: 90,
  webSearchEnabled: true,
  webSearchProvider: 'auto',
  githubResearchEnabled: true,
  githubUsername: '',
  researchTimeoutMs: 2500,
  preferredMonitorIndex: null,
  autoHideOnIdleSecs: 0,
  responseStylePrompt: '',
  routes: [
    { provider: 'agy', model: '', command: 'agy', harnessProtocol: 'stream_json', enabled: false },
    { provider: 'opencode', model: '', command: 'opencode', harnessProtocol: 'stream_json', enabled: false },
    { provider: 'grok_cli', model: '', command: 'grok', harnessProtocol: 'stream_json', enabled: false },
    { provider: 'claude_cli', model: '', command: 'claude', harnessProtocol: 'stream_json', enabled: false },
    { provider: 'codex_cli', model: '', command: 'codex', harnessProtocol: 'stream_json', enabled: false },
    { provider: 'gemini_cli', model: '', command: 'gemini', harnessProtocol: 'stream_json', enabled: false },
    { provider: 'custom_harness', model: '', harnessProtocol: 'acp_stdio', enabled: false },
    { provider: 'gemini', model: 'gemini-2.5-flash', enabled: true },
    { provider: 'groq', model: 'llama-3.3-70b-versatile', enabled: false },
    { provider: 'openrouter', model: 'openrouter/auto', enabled: false },
    { provider: 'openai', model: 'gpt-4.1-mini', enabled: false },
    { provider: 'anthropic', model: 'claude-sonnet-4-20250514', enabled: false },
    {
      provider: 'ollama',
      model: 'qwen2.5-coder:7b',
      baseUrl: 'http://127.0.0.1:11434',
      enabled: false,
    },
    {
      provider: 'custom',
      model: 'llama-3.3-70b-instruct',
      baseUrl: 'https://api.example.com/v1',
      enabled: false,
    },
  ],
  typerWpm: 88,
  typerTrimIndent: true,
  onboardingCompleted: false,
};

export function createHudClient() {
  return {
    async bootstrap(): Promise<AppBootstrapPayload> {
      return invoke<AppBootstrapPayload>('get_app_state');
    },
    async getGitHubStats(): Promise<GitHubRepoStats> {
      return invoke<GitHubRepoStats>('get_github_repo_stats');
    },
    async detectLocalHarnesses(): Promise<HarnessInfo[]> {
      return invoke<HarnessInfo[]>('detect_local_harnesses');
    },
    async getCachedHarnessModels(): Promise<Record<string, string[]>> {
      return invoke<Record<string, string[]>>('get_cached_harness_models');
    },
    async listHarnessModels(provider: LlmProviderId): Promise<string[]> {
      return invoke<string[]>('list_harness_models', { provider });
    },
    async cancelActiveInference(): Promise<void> {
      return invoke('cancel_active_inference');
    },
    async pushToast(payload: ToastPayload, origin?: HudWindowLabel): Promise<void> {
      return invoke('push_toast', { payload, origin: origin ?? null });
    },
    async setToastWindowVisible(visible: boolean): Promise<void> {
      return invoke('set_toast_window_visible', { visible });
    },
    async updateSettings(next: AppSettings): Promise<StealthStatus> {
      return invoke<StealthStatus>('update_settings', { next });
    },
    async resetSettingsToDefaults(): Promise<AppBootstrapPayload> {
      return invoke<AppBootstrapPayload>('reset_settings_to_defaults');
    },
    async restartOnboarding(): Promise<void> {
      return invoke('restart_onboarding');
    },
    async setProviderApiKey(provider: string, apiKey: string): Promise<Record<string, boolean>> {
      return invoke<Record<string, boolean>>('set_provider_api_key', { provider, apiKey });
    },
    async setPillPopover(expanded: boolean): Promise<void> {
      return invoke('set_pill_popover', { expanded });
    },
    async openAnswerDeck(): Promise<void> {
      return invoke('open_answer_deck');
    },
    async closeAnswerDeck(): Promise<void> {
      return invoke('close_answer_deck');
    },
    async openSnipper(): Promise<void> {
      return invoke('open_snipper');
    },
    async closeSnipper(): Promise<void> {
      return invoke('close_snipper');
    },
    async toggleSettings(open?: boolean): Promise<void> {
      return invoke('toggle_settings_window', { open: open ?? null });
    },
    async isSettingsShortcutRegistered(): Promise<boolean> {
      return invoke<boolean>('is_settings_shortcut_registered');
    },
    async toggleClickThrough(): Promise<StealthStatus> {
      return invoke<StealthStatus>('toggle_click_through');
    },
    async toggleVisibility(): Promise<unknown> {
      return invoke('toggle_hud_visibility');
    },
    async panicWipe(): Promise<unknown> {
      return invoke('panic_wipe_hud');
    },
    async setFocusUnlock(windowLabel: string, unlocked: boolean): Promise<StealthStatus> {
      return invoke<StealthStatus>('set_input_focus_unlock', { windowLabel, unlocked });
    },
    async completeOnboarding(next: AppSettings): Promise<void> {
      return invoke('complete_onboarding', { next });
    },
    async startListening(): Promise<void> {
      return invoke('start_listening');
    },
    async stopListening(): Promise<void> {
      return invoke('stop_listening');
    },
    async createChatSession(): Promise<ChatStorePayload> {
      return invoke<ChatStorePayload>('create_chat_session');
    },
    async selectChatSession(sessionId: string): Promise<ChatStorePayload> {
      return invoke<ChatStorePayload>('select_chat_session', { sessionId });
    },
    async deleteChatSession(sessionId: string): Promise<ChatStorePayload> {
      return invoke<ChatStorePayload>('delete_chat_session', { sessionId });
    },
    async clearHistory(): Promise<void> {
      return invoke('clear_session_history');
    },
    async captureAndSolve(
      rect?: CaptureRect,
      customPrompt?: string,
      skipIfUnchanged = false
    ): Promise<unknown> {
      const requestId = crypto.randomUUID();
      return invoke('capture_and_solve', {
        requestId,
        rect: rect ?? null,
        customPrompt: customPrompt ?? null,
        skipIfUnchanged,
      });
    },
    async askAiPrompt(
      prompt: string,
      source: 'chat' | 'voice' = 'chat'
    ): Promise<void> {
      const requestId = crypto.randomUUID();
      return invoke('ask_ai_prompt', {
        requestId,
        prompt,
        source,
      });
    },
    async solveDroppedFile(path: string): Promise<void> {
      const requestId = crypto.randomUUID();
      return invoke('solve_dropped_file', { requestId, path });
    },
    async readDroppedText(path: string): Promise<string> {
      return invoke<string>('read_dropped_text', { path });
    },
    async listWhisperModels(): Promise<WhisperModelSpec[]> {
      return invoke<WhisperModelSpec[]>('list_whisper_models');
    },
    async downloadWhisperModel(
      modelId: WhisperModelId,
      onProgressCb: (prog: ModelDownloadProgress) => void
    ): Promise<string> {
      const onProgress = new Channel<ModelDownloadProgress>();
      onProgress.onmessage = (msg) => onProgressCb(msg);
      return invoke<string>('download_whisper_model', { modelId, onProgress });
    },
    async pauseWhisperDownload(): Promise<void> {
      return invoke('pause_whisper_download');
    },
    async resumeWhisperDownload(): Promise<void> {
      return invoke('resume_whisper_download');
    },
    async cancelWhisperDownload(): Promise<void> {
      return invoke('cancel_whisper_download');
    },
    async verifyProviderKey(
      provider: LlmProviderId,
      apiKey?: string,
      baseUrl?: string,
      command?: string,
      cliArgs?: string,
      harnessProtocol?: HarnessProtocol
    ): Promise<string> {
      return invoke<string>('verify_provider_key', {
        provider,
        apiKey: apiKey ?? null,
        baseUrl: baseUrl ?? null,
        command: command ?? null,
        cliArgs: cliArgs ?? null,
        harnessProtocol: harnessProtocol ?? null,
      });
    },
    async getAppLogs(): Promise<LogEntry[]> {
      return invoke<LogEntry[]>('get_app_logs');
    },
    async clearAppLogs(): Promise<void> {
      return invoke('clear_app_logs');
    },
    async logFrontendEvent(level: string, source: string, message: string): Promise<void> {
      return invoke('log_frontend_event', { level, source, message });
    },
    async openExternalUrl(url: string): Promise<void> {
      return invoke('open_external_url', { url });
    },
    async getCandidateProfile(): Promise<CandidateProfile> {
      return invoke<CandidateProfile>('get_candidate_profile');
    },
    async saveCandidateProfile(profile: CandidateProfile): Promise<void> {
      return invoke('save_candidate_profile', { profile });
    },
    async getPersonMd(): Promise<PersonMdPayload> {
      return invoke<PersonMdPayload>('get_person_md');
    },
    async savePersonMd(content: string): Promise<PersonMdPayload> {
      return invoke<PersonMdPayload>('save_person_md_cmd', { content });
    },
    async openPersonMdFile(): Promise<string> {
      return invoke<string>('open_person_md_file');
    },
    async syncPersonFromGithub(username?: string): Promise<GitHubSyncResult> {
      return invoke<GitHubSyncResult>('sync_person_from_github', {
        username: username ?? null,
      });
    },
    async personaBuilderTurn(
      mode: 'ask' | 'synthesize' | 'quick_update',
      turns: PersonaTurn[],
      rawInput?: string
    ): Promise<PersonaBuilderResponse> {
      return invoke<PersonaBuilderResponse>('persona_builder_turn', {
        mode,
        turns,
        rawInput: rawInput ?? null,
      });
    },
    async listMonitors(): Promise<MonitorInfo[]> {
      return invoke<MonitorInfo[]>('list_monitors');
    },
    async moveHudToMonitor(index: number): Promise<MonitorInfo> {
      return invoke<MonitorInfo>('move_hud_to_monitor', { index });
    },
    async autoTypeText(text: string): Promise<void> {
      return invoke('auto_type_text', { text });
    },
    async pauseAutoType(): Promise<void> {
      return invoke('pause_auto_type');
    },
    async resumeAutoType(): Promise<void> {
      return invoke('resume_auto_type');
    },
    async cancelAutoType(): Promise<void> {
      return invoke('cancel_auto_type');
    },
    async quitApp(): Promise<void> {
      return invoke('quit_app');
    },
    onSettingsUpdated(cb: (settings: AppSettings) => void) {
      return listen<AppSettings>('hud:settings-updated', (e) => cb(e.payload));
    },
    onStealthChanged(cb: (stealth: StealthStatus) => void) {
      return listen<StealthStatus>('hud:stealth-changed', (e) => cb(e.payload));
    },
    onKeysUpdated(cb: (keys: Record<string, boolean>) => void) {
      return listen<Record<string, boolean>>('hud:keys-updated', (e) => cb(e.payload));
    },
    onAnswerInit(cb: (payload: AnswerInitPayload) => void) {
      return listen<AnswerInitPayload>('hud:answer-init', (e) => cb(e.payload));
    },
    onAnswerDelta(cb: (delta: StreamDelta) => void) {
      return listen<StreamDelta>('hud:answer-delta', (e) => cb(e.payload));
    },
    onTranscriptLine(cb: (line: TranscriptLine) => void) {
      return listen<TranscriptLine>('hud:transcript-line', (e) => cb(e.payload));
    },
    onShortcutSnap(cb: () => void) {
      return listen('hud:shortcut-snap', () => cb());
    },
    onShortcutMic(cb: () => void) {
      return listen('hud:shortcut-mic', () => cb());
    },
    onPanicWipe(cb: () => void) {
      return listen('hud:panic-wipe', () => cb());
    },
    onCollapsePopovers(cb: () => void) {
      return listen('hud:collapse-popovers', () => cb());
    },
    onTyperState(cb: (payload: TyperStatusPayload) => void) {
      return listen<TyperStatusPayload>('hud:typer-state', (e) => cb(e.payload));
    },
    onSnipperOpened(cb: () => void) {
      return listen('hud:snipper-opened', () => cb());
    },
    onListeningChanged(cb: (listening: boolean) => void) {
      return listen<boolean>('hud:listening-changed', (e) => cb(e.payload));
    },
    onAudioError(cb: (message: string) => void) {
      return listen<string>('hud:audio-error', (e) => cb(e.payload));
    },
    onVisibilityChanged(cb: (snap: HudVisibilitySnapshot) => void) {
      return listen<HudVisibilitySnapshot>('hud:visibility-changed', (e) => cb(e.payload));
    },
    onHistoryCleared(cb: () => void) {
      return listen('hud:history-cleared', () => cb());
    },
    onChatsUpdated(cb: (payload: ChatStorePayload) => void) {
      return listen<ChatStorePayload>('hud:chats-updated', (e) => cb(e.payload));
    },
    onOnboardingReset(cb: () => void) {
      return listen('hud:onboarding-reset', () => cb());
    },
    onToast(cb: (payload: ToastPayload) => void) {
      return listen<ToastPayload>('hud:toast', (e) => cb(e.payload));
    },
    onHarnessModelsUpdated(
      cb: (payload: { provider: LlmProviderId; models: string[] }) => void
    ) {
      return listen<{ provider: LlmProviderId; models: string[] }>(
        'hud:harness-models-updated',
        (e) => cb(e.payload)
      );
    },
    onDragDrop(cb: (payload: DragDropEvent) => void) {
      return getCurrentWebview().onDragDropEvent((event) => cb(event.payload));
    },
  };
}
