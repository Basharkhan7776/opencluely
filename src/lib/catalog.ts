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

export const DEFAULT_MODELS_BY_PROVIDER: Partial<Record<LlmProviderId, readonly string[]>> = {
  gemini: ['gemini-2.5-flash', 'gemini-2.5-pro', 'gemini-2.0-flash'],
  groq: ['llama-3.3-70b-versatile', 'llama-3.1-8b-instant', 'qwen/qwen3-32b'],
  openrouter: [
    'openrouter/auto',
    'google/gemini-2.5-flash',
    'anthropic/claude-sonnet-4',
    'openai/gpt-4.1-mini',
  ],
  openai: ['gpt-4.1-mini', 'gpt-4.1', 'o4-mini'],
  anthropic: ['claude-sonnet-4-20250514', 'claude-3-5-haiku-20241022'],
  ollama: ['qwen2.5-coder:7b', 'llama3.2:3b', 'deepseek-r1:7b'],
  custom: ['llama-3.3-70b-instruct'],
};

export function getProviderLabel(id: string): string {
  const h = HARNESS_PRESETS.find((p) => p.id === id);
  if (h) return h.shortName;
  const a = PROVIDER_PRESETS.find((p) => p.id === id);
  if (a) return a.name;
  return id;
}

export interface WebSearchProviderMeta {
  id:
    | 'auto'
    | 'gemini_grounding'
    | 'duck_duck_go'
    | 'brave'
    | 'tavily'
    | 'serper'
    | 'off';
  label: string;
  keyName?: string;
  hint: string;
}

export const WEB_SEARCH_PROVIDERS: readonly WebSearchProviderMeta[] = [
  {
    id: 'auto',
    label: 'Auto (Fastest Available)',
    hint: 'Uses Gemini Google Search Grounding when Gemini is primary, then Brave/Tavily/Serper if keyed, else DuckDuckGo Instant Answer.',
  },
  {
    id: 'gemini_grounding',
    label: 'Google Search (Gemini Grounding)',
    hint: 'Native Google Search in a single RTT using your existing Gemini API key.',
  },
  {
    id: 'duck_duck_go',
    label: 'DuckDuckGo (No Key)',
    hint: 'Zero-key DuckDuckGo Instant Answer JSON API for quick factual lookups.',
  },
  {
    id: 'brave',
    label: 'Brave Search API',
    keyName: 'brave_search',
    hint: 'Fast structured web SERP results (requires Brave Search API key).',
  },
  {
    id: 'tavily',
    label: 'Tavily Search API',
    keyName: 'tavily',
    hint: 'AI-agent tuned search snippets (requires Tavily API key).',
  },
  {
    id: 'serper',
    label: 'Serper (Google SERP API)',
    keyName: 'serper',
    hint: 'Structured Google Search JSON results (requires Serper API key).',
  },
  {
    id: 'off',
    label: 'Off',
    hint: 'Never perform automatic web searches.',
  },
];

export interface ResponseStylePresetMeta {
  id: string;
  label: string;
  prompt: string;
}

export const DEFAULT_RESPONSE_STYLE_PROMPT =
  '- For non-coding questions (behavioral, project walkthroughs, system design, conceptual, research, and live-call answers), write in short, natural, speakable **paragraphs** (para-wise) that flow straight from point to point.\n- NEVER format answers with labeled bullet prefixes like `- Subtopic: ...`, `- Situation: ...`, `- Approach: ...`, or `**Topic:** ...`.\n- Weave concrete facts and numbers directly into clean sentences (or plain concise dashes without any `Label:` prefix when listing quick items, e.g. `- Shipped a Rust proxy handling 200+ concurrent streams`).';

export const RESPONSE_STYLE_PRESETS: readonly ResponseStylePresetMeta[] = [
  {
    id: 'paragraphs',
    label: 'Paragraphs (Default)',
    prompt: DEFAULT_RESPONSE_STYLE_PROMPT,
  },
  {
    id: 'bullets',
    label: 'Concise Bullets',
    prompt:
      '- Answer non-coding questions with tight, high-signal bullet points (3-6 bullets max, one clear idea per line).\n- Lead immediately with the direct takeaway on the first line.',
  },
  {
    id: 'ultra_short',
    label: 'Ultra-Short (2-3 lines)',
    prompt:
      '- Keep every non-coding answer to 2-3 short, direct sentences you can read aloud immediately in a live call.\n- Skip intros, fluff, and filler transitions.',
  },
  {
    id: 'star',
    label: 'STAR Structured',
    prompt:
      '- For behavioral and project questions, structure answers clearly as Situation, Task, Action, and Result with concrete numbers grounded in `person.md`.',
  },
];

export interface ShortcutMeta {
  id: string;
  keys: string;
  action: string;
}

export const GLOBAL_SHORTCUTS: readonly ShortcutMeta[] = [
  { id: 'snap', keys: 'Ctrl+Shift+S', action: 'Snap full screen & solve' },
  { id: 'snip', keys: 'Ctrl+Shift+A', action: 'Snip screen area & solve' },
  { id: 'mic', keys: 'Alt+R', action: 'Start / stop voice listening' },
  { id: 'answer', keys: 'Ctrl+Shift+C', action: 'Open Answer & Chat box' },
  { id: 'settings', keys: 'Ctrl+,', action: 'Open / close Settings' },
  { id: 'click_through', keys: 'Alt+A', action: 'Click through overlay toggle' },
  { id: 'hide', keys: 'Alt+H / Ctrl+Shift+V', action: 'Hide / show everything' },
  { id: 'panic', keys: 'Ctrl+Alt+Q', action: 'Panic hide & clear session' },
  { id: 'esc', keys: 'Esc', action: 'Stop auto-typing, stream, or snip' },
];

export function shortcutFor(id: string): string | undefined {
  return GLOBAL_SHORTCUTS.find((s) => s.id === id)?.keys;
}

export function findSkill(skillId: string): SkillMeta {
  return BUILTIN_SKILLS.find((s) => s.id === skillId) ?? BUILTIN_SKILLS[0];
}

export function findLanguage(languageId: string): CodingLanguageMeta {
  return CODING_LANGUAGES.find((l) => l.id === languageId) ?? CODING_LANGUAGES[0];
}
