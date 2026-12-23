import type { CodingLanguageMeta, HarnessProtocol, LlmProviderId, SkillMeta } from './types';

export const CODING_LANGUAGES: readonly CodingLanguageMeta[] = [
  { id: 'cpp', label: 'C++', shortLabel: 'C++', shikiLang: 'cpp' },
  { id: 'python', label: 'Python', shortLabel: 'Py', shikiLang: 'python' },
  { id: 'java', label: 'Java', shortLabel: 'Java', shikiLang: 'java' },
  { id: 'javascript', label: 'JavaScript', shortLabel: 'JS', shikiLang: 'javascript' },
  { id: 'typescript', label: 'TypeScript', shortLabel: 'TS', shikiLang: 'typescript' },
  { id: 'c', label: 'C', shortLabel: 'C', shikiLang: 'c' },
  { id: 'go', label: 'Go', shortLabel: 'Go', shikiLang: 'go' },
  { id: 'rust', label: 'Rust', shortLabel: 'Rust', shikiLang: 'rust' },
  { id: 'csharp', label: 'C#', shortLabel: 'C#', shikiLang: 'csharp' },
  { id: 'kotlin', label: 'Kotlin', shortLabel: 'Kt', shikiLang: 'kotlin' },
  { id: 'swift', label: 'Swift', shortLabel: 'Swift', shikiLang: 'swift' },
  { id: 'php', label: 'PHP', shortLabel: 'PHP', shikiLang: 'php' },
  { id: 'ruby', label: 'Ruby', shortLabel: 'Rb', shikiLang: 'ruby' },
  { id: 'bash', label: 'Bash', shortLabel: 'Sh', shikiLang: 'bash' },
];

export const BUILTIN_SKILLS: readonly SkillMeta[] = [
  {
    id: 'dsa',
    name: 'DSA & Coding',
    shortLabel: 'DSA',
    description: 'Optimal algorithms, clean code, and Big-O complexity.',
    requiresCodeLanguage: true,
  },
  {
    id: 'system_design',
    name: 'System Design',
    shortLabel: 'Sys',
    description: 'Scalable architecture, bottlenecks, storage, and trade-offs.',
  },
  {
    id: 'sql',
    name: 'SQL & Data',
    shortLabel: 'SQL',
    description: 'Production queries, window functions, and schema indexing.',
  },
  {
    id: 'mcq',
    name: 'Quiz / MCQ',
    shortLabel: 'MCQ',
    description: 'Fastest accurate option selection with brief verification.',
    requiresCodeLanguage: false,
  },
  {
    id: 'behavioral',
    name: 'Behavioral (STAR)',
    shortLabel: 'STAR',
    description: 'Concise Situation-Task-Action-Result answers grounded in resume/JD.',
    requiresCodeLanguage: false,
  },
  {
    id: 'webdev',
    name: 'Web Dev & Debug',
    shortLabel: 'Web',
    description: 'Frontend/backend bugs, APIs, React/Svelte, CSS, and SQL fixes.',
    requiresCodeLanguage: true,
  },
  {
    id: 'general',
    name: 'General & Meeting',
    shortLabel: 'Gen',
    description: 'Direct answers, dictation help, and open-ended technical Q&A.',
  },
  {
    id: 'custom',
    name: 'Custom Prompt',
    shortLabel: 'Custom',
    description: 'User-authored system instruction profile.',
  },
];

export interface HarnessPresetMeta {
  id: LlmProviderId;
  name: string;
  shortName: string;
  binary: string;
  defaultProtocol: HarnessProtocol;
  supportsAcp: boolean;
  hint: string;
}

export const HARNESS_PRESETS: readonly HarnessPresetMeta[] = [
  {
    id: 'agy',
    name: 'Antigravity (agy)',
    shortName: 'agy',
    binary: 'agy',
    defaultProtocol: 'stream_json',
    supportsAcp: true,
    hint: 'Uses your local agy login via `-p stream-json` or `agy acp --stdio`.',
  },
  {
    id: 'opencode',
    name: 'OpenCode',
    shortName: 'opencode',
    binary: 'opencode',
    defaultProtocol: 'stream_json',
    supportsAcp: true,
    hint: 'Routes through OpenCode providers via `run --format json` or `opencode acp`.',
  },
  {
    id: 'grok_cli',
    name: 'Grok CLI',
    shortName: 'grok',
    binary: 'grok',
    defaultProtocol: 'stream_json',
    supportsAcp: false,
    hint: 'Uses your local Grok CLI session via `-p --output-format stream-json`.',
  },
  {
    id: 'claude_cli',
    name: 'Claude Code CLI',
    shortName: 'claude',
    binary: 'claude',
    defaultProtocol: 'stream_json',
    supportsAcp: false,
    hint: 'Uses your Claude subscription via `claude -p --output-format stream-json`.',
  },
  {
    id: 'codex_cli',
    name: 'Codex CLI',
    shortName: 'codex',
    binary: 'codex',
    defaultProtocol: 'stream_json',
    supportsAcp: false,
    hint: 'Uses your Codex login via `codex exec --json -`.',
  },
  {
    id: 'gemini_cli',
    name: 'Gemini CLI',
    shortName: 'gemini-cli',
    binary: 'gemini',
    defaultProtocol: 'stream_json',
    supportsAcp: false,
    hint: 'Uses your local Gemini CLI login via `gemini -p --output-format stream-json`.',
  },
  {
    id: 'custom_harness',
    name: 'Custom ACP / CLI',
    shortName: 'custom-cli',
    binary: '',
    defaultProtocol: 'acp_stdio',
    supportsAcp: true,
    hint: 'Hermes Agent, Dusk, Aider, Pi, Qwen, or any ACP stdio / CLI command.',
  },
];

export interface ProviderPresetMeta {
  id: LlmProviderId;
  name: string;
  defaultModel: string;
  requiresKey: boolean;
  defaultBaseUrl?: string;
  hint: string;
}

export const PROVIDER_PRESETS: readonly ProviderPresetMeta[] = [
  {
    id: 'gemini',
    name: 'Google Gemini',
    defaultModel: 'gemini-2.5-flash',
    requiresKey: true,
    hint: 'Fast multimodal default via Google AI Studio key.',
  },
  {
    id: 'groq',
    name: 'Groq',
    defaultModel: 'llama-3.3-70b-versatile',
    requiresKey: true,
    hint: 'Sub-300ms token generation & fast Whisper fallback.',
  },
  {
    id: 'openrouter',
    name: 'OpenRouter',
    defaultModel: 'openrouter/auto',
    requiresKey: true,
    hint: 'Access free and frontier models behind one BYOK key.',
  },
  {
    id: 'openai',
    name: 'OpenAI',
    defaultModel: 'gpt-4.1-mini',
    requiresKey: true,
    hint: 'Vision & reasoning fallback via OpenAI key.',
  },
  {
    id: 'anthropic',
    name: 'Anthropic Claude',
    defaultModel: 'claude-sonnet-4-20250514',
    requiresKey: true,
    hint: 'Deep coding and system design reasoning.',
  },
  {
    id: 'ollama',
    name: 'Ollama (Local)',
    defaultModel: 'qwen2.5-coder:7b',
    requiresKey: false,
    defaultBaseUrl: 'http://127.0.0.1:11434',
    hint: '100% offline local inference with zero API keys.',
  },
  {
    id: 'custom',
    name: 'OpenAI-Compatible',
    defaultModel: 'llama-3.3-70b-instruct',
    requiresKey: false,
    defaultBaseUrl: 'http://127.0.0.1:1234/v1',
    hint: 'Meta, DeepSeek, LM Studio, or vLLM compatible endpoint.',
  },
];

export const HARNESS_IDS = new Set<LlmProviderId>(HARNESS_PRESETS.map((h) => h.id));

export function isHarnessProvider(id: LlmProviderId): boolean {
  return HARNESS_IDS.has(id);
}

export function getProviderLabel(id: string): string {
  const h = HARNESS_PRESETS.find((p) => p.id === id);
  if (h) return h.shortName;
  const a = PROVIDER_PRESETS.find((p) => p.id === id);
  if (a) return a.name;
  return id;
}

export interface ShortcutMeta {
  keys: string;
  action: string;
}

export const GLOBAL_SHORTCUTS: readonly ShortcutMeta[] = [
  { keys: 'Ctrl+Shift+S', action: 'Snap full screen & solve' },
  { keys: 'Ctrl+Shift+A', action: 'Snip screen area & solve' },
  { keys: 'Ctrl+Shift+V', action: 'Hide / show OpenCluely' },
  { keys: 'Alt+A', action: 'Click through overlay toggle' },
  { keys: 'Alt+R', action: 'Start / stop voice listening' },
  { keys: 'Ctrl+Shift+C', action: 'Open Answer & Chat box' },
  { keys: 'Ctrl+,', action: 'Open / close Settings' },
  { keys: 'Ctrl+Alt+Q', action: 'Hide everything & clear session' },
  { keys: 'Esc', action: 'Stop auto-typing or cancel snip' },
];

export function findSkill(skillId: string): SkillMeta {
  return BUILTIN_SKILLS.find((s) => s.id === skillId) ?? BUILTIN_SKILLS[0];
}

export function findLanguage(languageId: string): CodingLanguageMeta {
  return CODING_LANGUAGES.find((l) => l.id === languageId) ?? CODING_LANGUAGES[0];
}
