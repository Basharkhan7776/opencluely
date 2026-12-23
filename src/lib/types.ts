export type HudWindowLabel = 'pill' | 'answer' | 'snipper' | 'settings' | 'onboarding' | 'toast';

export type AudioSourceMode = 'mic' | 'loopback' | 'dual';

export type LlmProviderId =
  | 'agy'
  | 'opencode'
  | 'grok_cli'
  | 'claude_cli'
  | 'codex_cli'
  | 'gemini_cli'
  | 'custom_harness'
  | 'gemini'
  | 'groq'
  | 'openrouter'
  | 'openai'
  | 'anthropic'
  | 'ollama'
  | 'custom';

export type HarnessProtocol = 'stream_json' | 'acp_stdio' | 'plain_text';

export interface HarnessInfo {
  id: LlmProviderId;
  name: string;
  binary: string;
  installed: boolean;
  resolvedPath?: string | null;
  version?: string | null;
  supportsAcp: boolean;
  supportsStreamJson: boolean;
  supportsImages: boolean;
  defaultProtocol: HarnessProtocol;
  hint: string;
}

export type SttEngineMode = 'local_whisper' | 'groq_whisper' | 'deepgram' | 'azure_rest';

export type WhisperModelId = 'base.en.q5_1' | 'small.q5_0' | 'large-v3-turbo-q5_0';

export interface StealthConfig {
  excludeFromCapture: boolean;
  nonActivating: boolean;
  opaqueMode: boolean;
  clickThrough: boolean;
  lockCursor: boolean;
  opacity: number;
}

export interface StealthStatus {
  captureExcluded: boolean;
  nonActivating: boolean;
  layeredStripped: boolean;
  summary: string;
}

export interface HudVisibilitySnapshot {
  hudVisible: boolean;
  answerOpen: boolean;
  settingsOpen: boolean;
  snipperOpen: boolean;
  onboardingOpen: boolean;
  focusUnlocked: boolean;
}

export interface PlatformInfo {
  os: string;
  stealth: StealthStatus;
}

export interface CodingLanguageMeta {
  id: string;
  label: string;
  shortLabel: string;
  shikiLang: string;
}

export interface SkillMeta {
  id: string;
  name: string;
  shortLabel: string;
  description: string;
  requiresCodeLanguage?: boolean;
}

export interface ProviderRoute {
  provider: LlmProviderId;
  model: string;
  baseUrl?: string;
  command?: string;
  cliArgs?: string;
  harnessProtocol?: HarnessProtocol;
  enabled: boolean;
}

export interface SourceRef {
  title: string;
  url: string;
  kind: 'web' | 'github' | 'portfolio' | string;
}

export type WebSearchProvider =
  | 'auto'
  | 'gemini_grounding'
  | 'duck_duck_go'
  | 'brave'
  | 'tavily'
  | 'serper'
  | 'off';

export interface PersonLinks {
  githubUsername?: string | null;
  githubRepos: string[];
  portfolioUrl?: string | null;
  allUrls: string[];
}

export interface PersonMdPayload {
  path: string;
  content: string;
  parsedLinks: PersonLinks;
  charCount: number;
  estTokens: number;
}

export interface GitHubSyncResult {
  repoCount: number;
  person: PersonMdPayload;
}

export interface PersonaTurn {
  role: 'user' | 'assistant';
  text: string;
}

export interface PersonaBuilderResponse {
  mode: 'ask' | 'synthesize' | 'quick_update' | string;
  done: boolean;
  message: string;
  provider?: string | null;
  model?: string | null;
  person?: PersonMdPayload | null;
}

export interface MonitorInfo {
  index: number;
  name: string;
  width: number;
  height: number;
  x: number;
  y: number;
  scaleFactor: number;
  isPrimary: boolean;
}

export interface AnswerEntry {
  id: string;
  prompt: string;
  source: 'screen' | 'snip' | 'voice' | 'chat';
  skillId: string;
  provider?: string;
  model?: string;
  latencyMs?: number;
  researchMs?: number;
  status?: string;
  sources?: SourceRef[];
  ocrElapsedMs?: number;
  content: string;
  streaming: boolean;
  error?: string;
  createdAt: number;
}

export interface ChatSession {
  id: string;
  title: string;
  createdAt: number;
  updatedAt: number;
  entries: AnswerEntry[];
}

export interface ChatStorePayload {
  sessions: ChatSession[];
  activeSessionId: string;
}

export interface GitHubRepoStats {
  stars: number;
  downloads: number;
  forks: number;
  repoUrl: string;
}

export interface TranscriptLine {
  id: string;
  speaker: 'you' | 'interviewer';
  text: string;
  timestamp: number;
  isFinal: boolean;
}

export interface StreamDelta {
  sessionId?: string;
  requestId: string;
  kind: 'start' | 'chunk' | 'done' | 'error' | 'status' | 'sources';
  provider?: string;
  model?: string;
  text?: string;
  error?: string;
  latencyMs?: number;
  status?: string;
  sources?: SourceRef[];
  researchMs?: number;
}

export interface WhisperModelSpec {
  id: WhisperModelId;
  filename: string;
  url: string;
  approxMb: number;
  installed: boolean;
}

export interface ModelDownloadProgress {
  modelId: WhisperModelId;
  downloadedBytes: number;
  totalBytes?: number;
  percent: number;
  done: boolean;
  status: 'downloading' | 'paused' | 'cancelled' | 'error' | 'done';
  error?: string | null;
}

export interface LogEntry {
  id: number;
  timestampMs: number;
  level: string;
  source: string;
  message: string;
}

export interface CandidateProfile {
  resumeSummary: string;
  targetRole: string;
  jobDescription: string;
}

export interface CaptureRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface AnswerInitPayload {
  sessionId?: string;
  requestId: string;
  prompt: string;
  source: 'screen' | 'snip' | 'voice' | 'chat';
  skillId: string;
  ocrElapsedMs?: number;
}

export interface TyperStatusPayload {
  state: 'idle' | 'typing' | 'paused' | 'done' | 'cancelled';
  typedChars: number;
  totalChars: number;
}

export type ToastLevel = 'error' | 'warning' | 'success' | 'info';

export interface ToastPayload {
  id: string;
  level: ToastLevel;
  source: string;
  title: string;
  detail?: string;
  timestampMs: number;
  count?: number;
}

export interface AppSettings {
  codingLanguage: string;
  activeSkill: string;
  audioSourceMode: AudioSourceMode;
  sttEngine: SttEngineMode;
  whisperModel: WhisperModelId;
  whisperLanguage: string;
  vadSilenceMs: number;
  ocrPreferTextFastPath: boolean;
  liveWatchEnabled: boolean;
  liveWatchIntervalMs: number;
  stealth: StealthConfig;
  windowGapPx: number;
  routes: ProviderRoute[];
  harnessTimeoutSecs: number;
  webSearchEnabled: boolean;
  webSearchProvider: WebSearchProvider;
  githubResearchEnabled: boolean;
  githubUsername: string;
  researchTimeoutMs: number;
  preferredMonitorIndex?: number | null;
  autoHideOnIdleSecs: number;
  responseStylePrompt?: string;
  typerWpm: number;
  typerTrimIndent: boolean;
  onboardingCompleted: boolean;
}
