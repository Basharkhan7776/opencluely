import { useEffect, useState } from 'react';
import {
  ArrowDown,
  ArrowUp,
  BookOpen,
  Check,
  Cpu,
  Download,
  Eye,
  Keyboard,
  Mic,
  Pause,
  Play,
  Power,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Sparkles,
  Star,
  Terminal,
  Trash2,
  X,
} from 'lucide-react';
import { ErrorToastStack } from '@/components/ErrorToastStack';
import { HudSelect } from '@/components/HudSelect';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardPanel } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Kbd } from '@/components/ui/kbd';
import { Separator } from '@/components/ui/separator';
import { Slider } from '@/components/ui/slider';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsList, TabsPanel, TabsTab } from '@/components/ui/tabs';
import { Textarea } from '@/components/ui/textarea';
import {
  BUILTIN_SKILLS,
  CODING_LANGUAGES,
  GLOBAL_SHORTCUTS,
  HARNESS_PRESETS,
  PROVIDER_PRESETS,
} from '@/lib/catalog';
import { clonePlain } from '@/lib/clone';
import { handleDragRegionMouseDown } from '@/lib/drag';
import { cn } from '@/lib/utils';
import { toastStore } from '@/stores/toast';
import type {
  AppSettings,
  CandidateProfile,
  GitHubRepoStats,
  HarnessInfo,
  HarnessProtocol,
  LlmProviderId,
  LogEntry,
  ModelDownloadProgress,
  StealthStatus,
  WhisperModelId,
  WhisperModelSpec,
} from '@/lib/types';

interface SettingsDrawerProps {
  settings: AppSettings;
  stealth: StealthStatus;
  harnesses?: HarnessInfo[];
  apiKeysConfigured: Record<string, boolean>;
  whisperModels: WhisperModelSpec[];
  downloadProgress: ModelDownloadProgress | null;
  profile: CandidateProfile;
  githubStats?: GitHubRepoStats | null;
  logs?: LogEntry[];
  fileDragActive?: boolean;
  onSave: (next: AppSettings) => void;
  onSaveKey: (provider: string, key: string) => void;
  onVerifyRoute?: (
    provider: LlmProviderId,
    opts?: {
      apiKey?: string;
      baseUrl?: string;
      command?: string;
      cliArgs?: string;
      harnessProtocol?: HarnessProtocol;
    }
  ) => Promise<string>;
  onRefreshHarnesses?: () => Promise<void> | void;
  onListHarnessModels?: (provider: LlmProviderId) => Promise<string[]>;
  onDownloadWhisper: (modelId: WhisperModelId) => void;
  onPauseDownload?: () => void;
  onResumeDownload?: () => void;
  onCancelDownload?: () => void;
  onRefreshLogs?: () => void;
  onClearLogs?: () => void;
  onCopyText?: (text: string) => void;
  onOpenUrl?: (url: string) => void;
  onSaveProfile: (profile: CandidateProfile) => void;
  onResetDefaults?: () => void;
  onRestartOnboarding?: () => void;
  onClose: () => void;
  onQuit: () => void;
}

type SettingsTab =
  | 'harnesses'
  | 'models'
  | 'voice'
  | 'skills'
  | 'stealth'
  | 'logs'
  | 'about';

function ensureAllRoutes(routes: AppSettings['routes']): AppSettings['routes'] {
  const out = clonePlain(routes);
  for (const h of HARNESS_PRESETS) {
    if (!out.some((r) => r.provider === h.id)) {
      out.push({
        provider: h.id,
        model: '',
        command: h.binary || undefined,
        harnessProtocol: h.defaultProtocol,
        enabled: false,
      });
    }
  }
  for (const preset of PROVIDER_PRESETS) {
    if (!out.some((r) => r.provider === preset.id)) {
      out.push({
        provider: preset.id,
        model: preset.defaultModel,
        baseUrl: preset.defaultBaseUrl,
        enabled: false,
      });
    }
  }
  return out;
}

export function SettingsDrawer({
  settings,
  stealth,
  harnesses = [],
  apiKeysConfigured,
  whisperModels,
  downloadProgress,
  profile,
  githubStats = null,
  logs = [],
  fileDragActive = false,
  onSave,
  onSaveKey,
  onVerifyRoute,
  onRefreshHarnesses,
  onListHarnessModels,
  onDownloadWhisper,
  onPauseDownload,
  onResumeDownload,
  onCancelDownload,
  onRefreshLogs,
  onClearLogs,
  onCopyText,
  onOpenUrl,
  onSaveProfile,
  onResetDefaults,
  onRestartOnboarding,
  onClose,
  onQuit,
}: SettingsDrawerProps) {
  const [activeTab, setActiveTab] = useState<SettingsTab>('harnesses');
  const [logFilter, setLogFilter] = useState<'ALL' | 'ERROR' | 'WARN' | 'INFO'>('ALL');
  const [draft, setDraft] = useState<AppSettings>(() => {
    const c = clonePlain(settings);
    c.routes = ensureAllRoutes(c.routes);
    return c;
  });
  const [profileDraft, setProfileDraft] = useState<CandidateProfile>(() =>
    clonePlain(profile)
  );
  const [keyInputs, setKeyInputs] = useState<Record<string, string>>({});
  const [testingId, setTestingId] = useState<string | null>(null);
  const [modelSuggestions, setModelSuggestions] = useState<Record<string, string[]>>({});
  const [refreshingHarnesses, setRefreshingHarnesses] = useState(false);

  useEffect(() => {
    const c = clonePlain(settings);
    c.routes = ensureAllRoutes(c.routes);
    setDraft(c);
  }, [settings]);

  useEffect(() => {
    setProfileDraft(clonePlain(profile));
  }, [profile]);

  const commit = (next: AppSettings) => {
    setDraft(next);
    onSave(clonePlain(next));
  };

  const moveRoute = (index: number, delta: -1 | 1) => {
    const target = index + delta;
    if (target < 0 || target >= draft.routes.length) return;
    const next = clonePlain(draft);
    const [item] = next.routes.splice(index, 1);
    next.routes.splice(target, 0, item);
    commit(next);
  };

  const saveKeyInput = (provider: string, label: string) => {
    const raw = (keyInputs[provider] ?? '').trim();
    if (!raw) {
      toastStore.error('settings:keys', `Enter a valid ${label} API key before clicking Save`, 'Invalid API Key');
      return;
    }
    onSaveKey(provider, raw);
    setKeyInputs((prev) => ({ ...prev, [provider]: '' }));
    toastStore.success('settings:keys', `Saved ${label} key`, 'Stored securely in local secret store.');
  };

  const testRoute = async (routeIdx: number, label: string) => {
    if (!onVerifyRoute) return;
    const route = draft.routes[routeIdx];
    setTestingId(route.provider);
    try {
      const typed = (keyInputs[route.provider] ?? '').trim() || undefined;
      const msg = await onVerifyRoute(route.provider, {
        apiKey: typed,
        baseUrl: route.baseUrl,
        command: route.command,
        cliArgs: route.cliArgs,
        harnessProtocol: route.harnessProtocol,
      });
      toastStore.success(`test:${route.provider}`, `${label} verified`, msg);
    } catch (err) {
      toastStore.error(`test:${route.provider}`, err, `${label} check failed`);
    } finally {
      setTestingId(null);
    }
  };

  const discoverModels = async (provider: LlmProviderId) => {
    if (!onListHarnessModels) return;
    try {
      const list = await onListHarnessModels(provider);
      setModelSuggestions((prev) => ({ ...prev, [provider]: list }));
      toastStore.info(
        `harness:${provider}`,
        `Discovered ${list.length} models`,
        list.slice(0, 6).join(', ') || 'No models listed'
      );
    } catch (err) {
      toastStore.error(`harness:${provider}`, err, 'Model discovery failed');
    }
  };

  const handleRefreshHarnesses = async () => {
    if (!onRefreshHarnesses) return;
    setRefreshingHarnesses(true);
    try {
      await onRefreshHarnesses();
      toastStore.success('harnesses', 'Local CLI scan complete');
    } catch (err) {
      toastStore.error('harnesses', err, 'Local CLI scan failed');
    } finally {
      setRefreshingHarnesses(false);
    }
  };

  const filteredLogs =
    logFilter === 'ALL' ? logs : logs.filter((entry) => entry.level === logFilter);

  const harnessRoutes = draft.routes
    .map((route, idx) => ({ route, idx }))
    .filter(({ route }) => HARNESS_PRESETS.some((p) => p.id === route.provider));

  const apiRoutes = draft.routes
    .map((route, idx) => ({ route, idx }))
    .filter(({ route }) => PROVIDER_PRESETS.some((p) => p.id === route.provider));

  const navItems: { id: SettingsTab; label: string; icon: typeof Terminal }[] = [
    { id: 'harnesses', label: 'Local Harnesses', icon: Terminal },
    { id: 'models', label: 'AI Models', icon: Cpu },
    { id: 'voice', label: 'Audio & Whisper', icon: Mic },
    { id: 'skills', label: 'Skills & Profile', icon: Keyboard },
    { id: 'stealth', label: 'Stealth & Keys', icon: ShieldCheck },
    { id: 'logs', label: 'Guide & Logs', icon: BookOpen },
    { id: 'about', label: 'About', icon: Sparkles },
  ];

  return (
    <div className="h-full w-full p-2">
      <div
        className={cn(
          'hud-surface relative flex h-full w-full flex-col overflow-hidden rounded-2xl text-[#e7e9ea]',
          draft.stealth.opaqueMode && 'opaque-mode',
          fileDragActive && 'ring-2 ring-[#1d9bf0]'
        )}
      >
        {/* Top Header */}
        <div
          onMouseDown={(e) => handleDragRegionMouseDown(e.nativeEvent)}
          className="flex h-15 shrink-0 items-center justify-between border-b border-[#2f3336] bg-black px-6 select-none cursor-grab active:cursor-grabbing"
        >
          <div className="flex items-center gap-3 min-w-0">
            <span className="size-2.5 rounded-full bg-[#1d9bf0] shrink-0 pointer-events-none" />
            <h1 className="text-sm font-bold tracking-tight text-white pointer-events-none">
              Preferences
            </h1>
            <Badge
              variant={stealth.captureExcluded ? 'success' : 'info'}
              size="sm"
              className="font-mono pointer-events-none"
            >
              {stealth.captureExcluded ? 'Invisible on Share' : 'Visible on Share'}
            </Badge>
            <button
              type="button"
              onClick={() =>
                onOpenUrl?.(
                  githubStats?.repoUrl ?? 'https://github.com/basharkhan7776/OpenCluely'
                )
              }
              className="inline-flex items-center gap-1.5 rounded-full border border-[#2f3336] bg-[#16181c] px-2.5 py-1 font-mono text-[11px] text-[#e7e9ea] hover:bg-[#1d1f23] transition-colors cursor-pointer"
            >
              <Star className="size-3 fill-[#ffd400] text-[#ffd400]" />
              <span>{githubStats ? githubStats.stars.toLocaleString() : 'GitHub'}</span>
            </button>
          </div>

          <div className="flex items-center gap-2">
            {onResetDefaults && (
              <Button
                variant="outline"
                size="xs"
                className="rounded-full border-[#2f3336] bg-[#16181c]"
                onClick={() => {
                  onResetDefaults();
                  toastStore.success(
                    'settings',
                    'Settings restored to defaults',
                    'Stored API keys were preserved.'
                  );
                }}
                title="Reset all settings to default values"
              >
                <RotateCcw className="size-3" />
                <span>Reset Defaults</span>
              </Button>
            )}
            <Button
              variant="destructive-outline"
              size="xs"
              className="rounded-full"
              onClick={onQuit}
            >
              <Power className="size-3" />
              <span>Quit</span>
            </Button>
            <Button
              variant="ghost"
              size="icon-sm"
              className="rounded-full text-[#71767b] hover:text-white"
              onClick={onClose}
              aria-label="Close settings"
            >
              <X className="size-4" />
            </Button>
          </div>
        </div>

        {fileDragActive && (
          <div className="shrink-0 border-b border-[#1d9bf0]/40 bg-[#1d9bf0]/12 px-6 py-2.5 text-xs font-medium text-[#58b8f8]">
            Drop a .txt / .md resume file to import into Candidate Profile
          </div>
        )}

        {/* Two-Column X-Style Body using real coss.com/ui Tabs */}
        <Tabs
          value={activeTab}
          onValueChange={(val) => {
            const nextTab = val as SettingsTab;
            setActiveTab(nextTab);
            if (nextTab === 'logs') onRefreshLogs?.();
          }}
          orientation="vertical"
          className="flex flex-1 min-h-0 flex-row gap-0 overflow-hidden"
        >
          <aside className="flex w-56 shrink-0 flex-col border-r border-[#2f3336] bg-[#000000] p-4">
            <TabsList
              variant="underline"
              className="flex w-full flex-col items-stretch gap-1 bg-transparent p-0"
            >
              {navItems.map(({ id, label, icon: Icon }) => (
                <TabsTab
                  key={id}
                  value={id}
                  className={cn(
                    'w-full justify-start gap-3 rounded-xl px-3.5 py-2.5 text-[13px] font-medium text-[#71767b] hover:bg-[#1d1f23] hover:text-[#e7e9ea] data-active:bg-[#16181c] data-active:text-white data-active:font-semibold'
                  )}
                >
                  <Icon className="size-4 shrink-0" />
                  <span>{label}</span>
                </TabsTab>
              ))}
            </TabsList>

            <div className="mt-auto space-y-2 rounded-2xl border border-[#202327] bg-[#0a0a0a] p-3.5 text-[11px] text-[#71767b]">
              <div className="font-semibold text-[#e7e9ea]">Unified Failover</div>
              <p className="leading-relaxed">
                Enabled local harnesses and APIs share one ordered priority chain. Use{' '}
                <span className="text-[#e7e9ea]">↑ ↓</span> to reorder.
              </p>
            </div>
          </aside>

          <div className="relative flex-1 min-w-0 overflow-y-auto hud-scroll bg-[#000000] p-7">
            {/* Local Harnesses Tab */}
            <TabsPanel value="harnesses" className="space-y-5">
              <div className="flex items-start justify-between gap-4">
                <div className="space-y-1">
                  <h2 className="text-lg font-bold tracking-tight text-white">
                    Local Agent Harnesses
                  </h2>
                  <p className="text-xs leading-relaxed text-[#71767b]">
                    Use your installed CLI logins (like T3 Code / Zed ACP / Hermes) as local proxies alongside external APIs — zero extra API keys required.
                  </p>
                </div>
                <Button
                  variant="outline"
                  size="sm"
                  className="rounded-full border-[#2f3336] bg-[#16181c] shrink-0"
                  loading={refreshingHarnesses}
                  onClick={() => void handleRefreshHarnesses()}
                >
                  <RefreshCw className="size-3.5" />
                  <span>Rescan</span>
                </Button>
              </div>

              <Card className="border-[#2f3336] bg-[#0a0a0a]">
                <CardPanel className="flex items-center justify-between gap-6 p-5">
                  <div className="space-y-0.5">
                    <div className="text-xs font-semibold text-white">
                      Harness Timeout ({draft.harnessTimeoutSecs}s)
                    </div>
                    <div className="text-[11px] text-[#71767b]">
                      Maximum wait time per local CLI or ACP turn before failing over.
                    </div>
                  </div>
                  <div className="w-48">
                    <Slider
                      value={[draft.harnessTimeoutSecs]}
                      min={15}
                      max={180}
                      step={5}
                      onValueChange={(val) => {
                        const secs = Array.isArray(val) ? val[0] : val;
                        const next = clonePlain(draft);
                        next.harnessTimeoutSecs = secs;
                        commit(next);
                      }}
                    />
                  </div>
                </CardPanel>
              </Card>

              <div className="space-y-3.5">
                {harnessRoutes.map(({ route, idx }) => {
                  const preset = HARNESS_PRESETS.find((p) => p.id === route.provider)!;
                  const detected = harnesses.find((h) => h.id === route.provider);
                  const installed = detected?.installed ?? false;
                  const models = modelSuggestions[route.provider] ?? [];
                  return (
                    <Card
                      key={route.provider}
                      className={cn(
                        'border-[#2f3336] bg-[#16181c]/70 transition-colors',
                        route.enabled && 'border-[#1d9bf0]/55 bg-[#16181c]'
                      )}
                    >
                      <CardPanel className="space-y-4 p-5">
                        <div className="flex items-start justify-between gap-4">
                          <div className="space-y-1 min-w-0">
                            <div className="flex items-center gap-2 flex-wrap">
                              <span className="text-sm font-semibold text-white">
                                {preset.name}
                              </span>
                              {route.provider !== 'custom_harness' && (
                                <Badge
                                  variant={installed ? 'success' : 'outline'}
                                  size="sm"
                                  className="font-mono"
                                >
                                  {installed
                                    ? `Installed${detected?.version ? ` · ${detected.version}` : ''}`
                                    : 'Not found'}
                                </Badge>
                              )}
                              <Badge variant="info" size="sm" className="font-mono">
                                #{idx + 1}
                              </Badge>
                            </div>
                            <p className="text-xs text-[#71767b]">{preset.hint}</p>
                            {detected?.resolvedPath && (
                              <p className="truncate font-mono text-[11px] text-[#71767b]">
                                {detected.resolvedPath}
                              </p>
                            )}
                          </div>

                          <div className="flex items-center gap-2 shrink-0">
                            <Button
                              variant="ghost"
                              size="icon-xs"
                              onClick={() => moveRoute(idx, -1)}
                              disabled={idx === 0}
                              title="Higher priority"
                            >
                              <ArrowUp className="size-3.5" />
                            </Button>
                            <Button
                              variant="ghost"
                              size="icon-xs"
                              onClick={() => moveRoute(idx, 1)}
                              disabled={idx === draft.routes.length - 1}
                              title="Lower priority"
                            >
                              <ArrowDown className="size-3.5" />
                            </Button>
                            <Switch
                              checked={route.enabled}
                              onCheckedChange={(checked) => {
                                const next = clonePlain(draft);
                                next.routes[idx].enabled = checked;
                                commit(next);
                              }}
                              aria-label={`Enable ${preset.name}`}
                            />
                          </div>
                        </div>

                        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                          <div className="space-y-1">
                            <div className="text-[11px] font-medium text-[#71767b]">Protocol</div>
                            <HudSelect
                              compact={false}
                              value={route.harnessProtocol ?? preset.defaultProtocol}
                              options={[
                                { id: 'stream_json', label: 'Stream-JSON CLI' },
                                { id: 'acp_stdio', label: 'ACP stdio (JSON-RPC)' },
                                { id: 'plain_text', label: 'Plain Text CLI' },
                              ]}
                              onSelect={(val) => {
                                const next = clonePlain(draft);
                                next.routes[idx].harnessProtocol = val as HarnessProtocol;
                                commit(next);
                              }}
                              className="w-full"
                            />
                          </div>

                          <div className="space-y-1 sm:col-span-2">
                            <div className="text-[11px] font-medium text-[#71767b]">
                              Model override (optional)
                            </div>
                            <div className="flex items-center gap-2">
                              <Input
                                value={route.model}
                                list={`models-${route.provider}`}
                                onChange={(e) => {
                                  const next = clonePlain(draft);
                                  next.routes[idx].model = e.target.value;
                                  commit(next);
                                }}
                                placeholder="Use CLI default model"
                                className="font-mono text-xs bg-black border-[#2f3336]"
                              />
                              {models.length > 0 && (
                                <datalist id={`models-${route.provider}`}>
                                  {models.map((m) => (
                                    <option key={m} value={m} />
                                  ))}
                                </datalist>
                              )}
                              {['agy', 'opencode', 'grok_cli'].includes(route.provider) &&
                                onListHarnessModels && (
                                  <Button
                                    variant="outline"
                                    size="sm"
                                    className="rounded-full border-[#2f3336] bg-black shrink-0"
                                    onClick={() => void discoverModels(route.provider)}
                                  >
                                    Models
                                  </Button>
                                )}
                              <Button
                                variant="default"
                                size="sm"
                                className="rounded-full px-3.5 shrink-0"
                                loading={testingId === route.provider}
                                onClick={() => void testRoute(idx, preset.name)}
                              >
                                Test
                              </Button>
                            </div>
                          </div>
                        </div>

                        {route.provider === 'custom_harness' && (
                          <div className="grid grid-cols-1 gap-3 border-t border-[#2f3336] pt-4 sm:grid-cols-2">
                            <div className="space-y-1">
                              <div className="text-[11px] font-medium text-[#71767b]">
                                Binary / Command
                              </div>
                              <Input
                                value={route.command ?? ''}
                                onChange={(e) => {
                                  const next = clonePlain(draft);
                                  next.routes[idx].command = e.target.value;
                                  commit(next);
                                }}
                                placeholder="e.g. hermes, dusk, aider, /path/to/agent"
                                className="font-mono text-xs bg-black border-[#2f3336]"
                              />
                            </div>
                            <div className="space-y-1">
                              <div className="text-[11px] font-medium text-[#71767b]">
                                Args (supports {'{prompt}'}, {'{model}'}, {'{image}'})
                              </div>
                              <Input
                                value={route.cliArgs ?? ''}
                                onChange={(e) => {
                                  const next = clonePlain(draft);
                                  next.routes[idx].cliArgs = e.target.value;
                                  commit(next);
                                }}
                                placeholder='e.g. acp --stdio  or  -z "{prompt}"'
                                className="font-mono text-xs bg-black border-[#2f3336]"
                              />
                            </div>
                          </div>
                        )}
                      </CardPanel>
                    </Card>
                  );
                })}
              </div>
            </TabsPanel>

            {/* External APIs Tab */}
            <TabsPanel value="models" className="space-y-5">
              <div className="space-y-1">
                <h2 className="text-lg font-bold tracking-tight text-white">AI Models &amp; APIs</h2>
                <p className="text-xs leading-relaxed text-[#71767b]">
                  Configure external BYOK providers or local HTTP servers (Ollama / LM Studio). Keys stay strictly local on your machine.
                </p>
              </div>

              <div className="space-y-3.5">
                {apiRoutes.map(({ route, idx }) => {
                  const preset = PROVIDER_PRESETS.find((p) => p.id === route.provider)!;
                  const hasStoredKey = apiKeysConfigured[route.provider] ?? false;
                  return (
                    <Card
                      key={route.provider}
                      className={cn(
                        'border-[#2f3336] bg-[#16181c]/70',
                        route.enabled && 'border-[#1d9bf0]/55 bg-[#16181c]'
                      )}
                    >
                      <CardPanel className="space-y-4 p-5">
                        <div className="flex items-start justify-between gap-4">
                          <div className="space-y-1">
                            <div className="flex items-center gap-2">
                              <span className="text-sm font-semibold text-white">
                                {preset.name}
                              </span>
                              {hasStoredKey && (
                                <Badge variant="success" size="sm" className="font-mono">
                                  <Check className="size-3" /> Key Stored
                                </Badge>
                              )}
                              <Badge variant="outline" size="sm" className="font-mono">
                                #{idx + 1}
                              </Badge>
                            </div>
                            <p className="text-xs text-[#71767b]">{preset.hint}</p>
                          </div>

                          <div className="flex items-center gap-2 shrink-0">
                            <Button
                              variant="ghost"
                              size="icon-xs"
                              onClick={() => moveRoute(idx, -1)}
                              disabled={idx === 0}
                              title="Higher priority"
                            >
                              <ArrowUp className="size-3.5" />
                            </Button>
                            <Button
                              variant="ghost"
                              size="icon-xs"
                              onClick={() => moveRoute(idx, 1)}
                              disabled={idx === draft.routes.length - 1}
                              title="Lower priority"
                            >
                              <ArrowDown className="size-3.5" />
                            </Button>
                            <Switch
                              checked={route.enabled}
                              onCheckedChange={(checked) => {
                                const next = clonePlain(draft);
                                next.routes[idx].enabled = checked;
                                commit(next);
                              }}
                              aria-label={`Enable ${preset.name}`}
                            />
                          </div>
                        </div>

                        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                          <Input
                            value={route.model}
                            onChange={(e) => {
                              const next = clonePlain(draft);
                              next.routes[idx].model = e.target.value.trim();
                              commit(next);
                            }}
                            placeholder="Model ID"
                            className="font-mono text-xs bg-black border-[#2f3336]"
                          />
                          {route.provider === 'ollama' || route.provider === 'custom' ? (
                            <div className="flex items-center gap-2">
                              <Input
                                value={route.baseUrl ?? preset.defaultBaseUrl ?? ''}
                                onChange={(e) => {
                                  const next = clonePlain(draft);
                                  next.routes[idx].baseUrl = e.target.value.trim();
                                  commit(next);
                                }}
                                placeholder="Base URL"
                                className="font-mono text-xs bg-black border-[#2f3336]"
                              />
                              <Button
                                variant="default"
                                size="sm"
                                className="rounded-full shrink-0"
                                loading={testingId === route.provider}
                                onClick={() => void testRoute(idx, preset.name)}
                              >
                                Test
                              </Button>
                            </div>
                          ) : (
                            <div className="flex items-center gap-2">
                              <Input
                                type="password"
                                value={keyInputs[route.provider] ?? ''}
                                onChange={(e) =>
                                  setKeyInputs((prev) => ({
                                    ...prev,
                                    [route.provider]: e.target.value,
                                  }))
                                }
                                onKeyDown={(e) => {
                                  if (e.key === 'Enter') saveKeyInput(route.provider, preset.name);
                                }}
                                placeholder={
                                  hasStoredKey
                                    ? '•••••••••••• (replace key)'
                                    : 'Paste API Key'
                                }
                                className="font-mono text-xs bg-black border-[#2f3336]"
                              />
                              <Button
                                variant="outline"
                                size="sm"
                                className="rounded-full border-[#2f3336] bg-black shrink-0"
                                onClick={() => saveKeyInput(route.provider, preset.name)}
                              >
                                Save
                              </Button>
                              {onVerifyRoute && (
                                <Button
                                  variant="default"
                                  size="sm"
                                  className="rounded-full shrink-0"
                                  loading={testingId === route.provider}
                                  onClick={() => void testRoute(idx, preset.name)}
                                >
                                  Test
                                </Button>
                              )}
                            </div>
                          )}
                        </div>

                        {route.provider === 'custom' && (
                          <div className="flex items-center gap-2">
                            <Input
                              type="password"
                              value={keyInputs.custom ?? ''}
                              onChange={(e) =>
                                setKeyInputs((prev) => ({ ...prev, custom: e.target.value }))
                              }
                              placeholder={
                                hasStoredKey
                                  ? '•••••••••••• (replace key)'
                                  : 'Optional Bearer API Key'
                              }
                              className="font-mono text-xs bg-black border-[#2f3336]"
                            />
                            <Button
                              variant="outline"
                              size="sm"
                              className="rounded-full border-[#2f3336] bg-black"
                              onClick={() => saveKeyInput('custom', 'OpenAI-Compatible')}
                            >
                              Save
                            </Button>
                          </div>
                        )}
                      </CardPanel>
                    </Card>
                  );
                })}
              </div>
            </TabsPanel>

            {/* Audio & Whisper Tab */}
            <TabsPanel value="voice" className="space-y-5">
              <div className="space-y-1">
                <h2 className="text-lg font-bold tracking-tight text-white">Audio &amp; Whisper</h2>
                <p className="text-xs text-[#71767b]">
                  Capture mic and system speaker audio locally via Whisper or cloud STT providers.
                </p>
              </div>

              <Card className="border-[#2f3336] bg-[#16181c]/70">
                <CardPanel className="space-y-5 p-6">
                  <div className="flex items-center justify-between gap-4">
                    <div>
                      <div className="text-sm font-medium text-white">
                        Voice Recognition Engine
                      </div>
                      <div className="text-xs text-[#71767b]">
                        Free offline transcription or cloud API
                      </div>
                    </div>
                    <HudSelect
                      compact={false}
                      align="right"
                      value={draft.sttEngine}
                      options={[
                        { id: 'local_whisper', label: 'Offline Voice (No API Key)' },
                        { id: 'groq_whisper', label: 'Groq Cloud Voice' },
                        { id: 'deepgram', label: 'Deepgram Nova-3' },
                        { id: 'azure_rest', label: 'Azure Speech' },
                      ]}
                      onSelect={(id) => {
                        const next = clonePlain(draft);
                        next.sttEngine = id as AppSettings['sttEngine'];
                        commit(next);
                      }}
                    />
                  </div>

                  <Separator className="bg-[#2f3336]" />

                  <div className="flex items-center justify-between gap-4">
                    <div>
                      <div className="text-sm font-medium text-white">Sound Input Source</div>
                      <div className="text-xs text-[#71767b]">
                        Listen to your mic, computer audio, or both
                      </div>
                    </div>
                    <HudSelect
                      compact={false}
                      align="right"
                      value={draft.audioSourceMode}
                      options={[
                        { id: 'dual', label: 'Both (You + Speaker Audio)' },
                        { id: 'loopback', label: 'Computer Speaker Only' },
                        { id: 'mic', label: 'Your Microphone Only' },
                      ]}
                      onSelect={(id) => {
                        const next = clonePlain(draft);
                        next.audioSourceMode = id as AppSettings['audioSourceMode'];
                        commit(next);
                      }}
                    />
                  </div>

                  <Separator className="bg-[#2f3336]" />

                  <div className="flex items-center justify-between gap-6">
                    <div>
                      <div className="text-sm font-medium text-white">
                        Pause Wait Time ({draft.vadSilenceMs} ms)
                      </div>
                      <div className="text-xs text-[#71767b]">
                        How long to wait after speech stops before finalizing a turn
                      </div>
                    </div>
                    <div className="w-44">
                      <Slider
                        value={[draft.vadSilenceMs]}
                        min={700}
                        max={3200}
                        step={100}
                        onValueChange={(val) => {
                          const ms = Array.isArray(val) ? val[0] : val;
                          const next = clonePlain(draft);
                          next.vadSilenceMs = ms;
                          commit(next);
                        }}
                      />
                    </div>
                  </div>
                </CardPanel>
              </Card>

              <Card className="border-[#2f3336] bg-[#16181c]/70">
                <CardPanel className="space-y-3.5 p-6">
                  <div className="text-sm font-semibold text-white">
                    Offline Voice Models (No Key Needed)
                  </div>
                  {whisperModels.map((model) => (
                    <div
                      key={model.id}
                      className="flex items-center justify-between rounded-xl border border-[#2f3336] bg-black px-4 py-3"
                    >
                      <div>
                        <div className="font-mono text-xs text-white">
                          {model.id}{' '}
                          <span className="text-[#71767b]">· ~{model.approxMb} MB</span>
                        </div>
                        <div className="text-[11px] text-[#71767b]">{model.filename}</div>
                      </div>
                      <div className="flex items-center gap-2">
                        <Button
                          variant={draft.whisperModel === model.id ? 'default' : 'outline'}
                          size="xs"
                          className="rounded-full"
                          onClick={() => {
                            const next = clonePlain(draft);
                            next.whisperModel = model.id;
                            commit(next);
                          }}
                        >
                          {draft.whisperModel === model.id ? 'Selected' : 'Select'}
                        </Button>
                        {model.installed ? (
                          <Badge variant="success" size="sm" className="font-mono">
                            Ready
                          </Badge>
                        ) : (
                          <Button
                            variant="outline"
                            size="xs"
                            className="rounded-full border-[#1d9bf0]/40 text-[#58b8f8]"
                            onClick={() => onDownloadWhisper(model.id)}
                          >
                            <Download className="size-3" />
                            <span>Download</span>
                          </Button>
                        )}
                      </div>
                    </div>
                  ))}

                  {downloadProgress &&
                    (!downloadProgress.done ||
                      downloadProgress.status === 'error' ||
                      downloadProgress.status === 'cancelled') && (
                      <div className="space-y-2.5 rounded-xl border border-[#2f3336] bg-black p-4">
                        <div className="flex items-center justify-between gap-2 font-mono text-xs">
                          <span
                            className={cn(
                              downloadProgress.status === 'error'
                                ? 'text-[#f4212e]'
                                : downloadProgress.status === 'paused'
                                  ? 'text-[#ffd400]'
                                  : 'text-[#1d9bf0]'
                            )}
                          >
                            {downloadProgress.status === 'error'
                              ? `Download failed (${downloadProgress.modelId}): ${downloadProgress.error ?? 'Unknown error'}`
                              : downloadProgress.status === 'cancelled'
                                ? `Cancelled ${downloadProgress.modelId}`
                                : downloadProgress.status === 'paused'
                                  ? `Paused ${downloadProgress.modelId} · ${downloadProgress.percent}%`
                                  : `Downloading ${downloadProgress.modelId}... ${downloadProgress.percent}%`}
                          </span>

                          {!downloadProgress.done && (
                            <div className="flex items-center gap-1.5 shrink-0">
                              {downloadProgress.status === 'paused' ? (
                                <Button
                                  variant="outline"
                                  size="xs"
                                  className="rounded-full"
                                  onClick={onResumeDownload}
                                >
                                  <Play className="size-3" /> Resume
                                </Button>
                              ) : (
                                <Button
                                  variant="outline"
                                  size="xs"
                                  className="rounded-full"
                                  onClick={onPauseDownload}
                                >
                                  <Pause className="size-3" /> Pause
                                </Button>
                              )}
                              <Button
                                variant="destructive-outline"
                                size="xs"
                                className="rounded-full"
                                onClick={onCancelDownload}
                              >
                                <X className="size-3" /> Cancel
                              </Button>
                            </div>
                          )}
                        </div>
                        {!downloadProgress.done && (
                          <div className="h-1.5 w-full overflow-hidden rounded-full bg-[#2f3336]">
                            <div
                              className={cn(
                                'h-full transition-all',
                                downloadProgress.status === 'paused'
                                  ? 'bg-[#ffd400]'
                                  : 'bg-[#1d9bf0]'
                              )}
                              style={{ width: `${downloadProgress.percent}%` }}
                            />
                          </div>
                        )}
                      </div>
                    )}
                </CardPanel>
              </Card>
            </TabsPanel>

            {/* Skills & Profile Tab */}
            <TabsPanel value="skills" className="space-y-5">
              <div className="space-y-1">
                <h2 className="text-lg font-bold tracking-tight text-white">
                  Skills &amp; Profile
                </h2>
                <p className="text-xs text-[#71767b]">
                  Customize answer style, coding language, OCR fast-path, auto-typing, and resume context.
                </p>
              </div>

              <Card className="border-[#2f3336] bg-[#16181c]/70">
                <CardPanel className="space-y-5 p-6">
                  <div className="flex items-center justify-between">
                    <div>
                      <div className="text-sm font-medium text-white">Default Answer Style</div>
                      <div className="text-xs text-[#71767b]">
                        Tailors how OpenCluely formats solutions
                      </div>
                    </div>
                    <HudSelect
                      compact={false}
                      align="right"
                      value={draft.activeSkill}
                      options={BUILTIN_SKILLS.map((s) => ({ id: s.id, label: s.name }))}
                      onSelect={(id) => {
                        const next = clonePlain(draft);
                        next.activeSkill = id;
                        commit(next);
                      }}
                    />
                  </div>

                  <Separator className="bg-[#2f3336]" />

                  <div className="flex items-center justify-between">
                    <div>
                      <div className="text-sm font-medium text-white">
                        Preferred Coding Language
                      </div>
                      <div className="text-xs text-[#71767b]">14 languages supported</div>
                    </div>
                    <HudSelect
                      compact={false}
                      align="right"
                      value={draft.codingLanguage}
                      options={CODING_LANGUAGES.map((l) => ({ id: l.id, label: l.label }))}
                      onSelect={(id) => {
                        const next = clonePlain(draft);
                        next.codingLanguage = id;
                        commit(next);
                      }}
                    />
                  </div>

                  <Separator className="bg-[#2f3336]" />

                  <div className="flex items-center justify-between">
                    <div>
                      <div className="text-sm font-medium text-white">
                        Fast Local Screen Reader
                      </div>
                      <div className="text-xs text-[#71767b]">
                        Reads screen text locally before uploading images
                      </div>
                    </div>
                    <Switch
                      checked={draft.ocrPreferTextFastPath}
                      onCheckedChange={(checked) => {
                        const next = clonePlain(draft);
                        next.ocrPreferTextFastPath = checked;
                        commit(next);
                      }}
                    />
                  </div>

                  <Separator className="bg-[#2f3336]" />

                  <div className="flex items-center justify-between">
                    <div>
                      <div className="text-sm font-medium text-white">
                        Auto-Watch Screen Changes
                      </div>
                      <div className="text-xs text-[#71767b]">
                        Automatically solves when screen content changes
                      </div>
                    </div>
                    <Switch
                      checked={draft.liveWatchEnabled}
                      onCheckedChange={(checked) => {
                        const next = clonePlain(draft);
                        next.liveWatchEnabled = checked;
                        commit(next);
                      }}
                    />
                  </div>

                  <Separator className="bg-[#2f3336]" />

                  <div className="flex items-center justify-between gap-6">
                    <div>
                      <div className="text-sm font-medium text-white">
                        Auto-Type Speed ({draft.typerWpm} WPM)
                      </div>
                      <div className="text-xs text-[#71767b]">
                        Typing cadence when pressing Type in Code Sidebar
                      </div>
                    </div>
                    <div className="w-44">
                      <Slider
                        value={[draft.typerWpm]}
                        min={40}
                        max={180}
                        step={4}
                        onValueChange={(val) => {
                          const wpm = Array.isArray(val) ? val[0] : val;
                          const next = clonePlain(draft);
                          next.typerWpm = wpm;
                          commit(next);
                        }}
                      />
                    </div>
                  </div>
                </CardPanel>
              </Card>

              <Card className="border-[#2f3336] bg-[#16181c]/70">
                <CardPanel className="space-y-4 p-6">
                  <div className="text-sm font-semibold text-white">
                    Your Resume &amp; Role Context (Optional)
                  </div>
                  <Input
                    value={profileDraft.targetRole}
                    onChange={(e) =>
                      setProfileDraft((p) => ({ ...p, targetRole: e.target.value }))
                    }
                    placeholder="Target Role (e.g. Senior Systems Engineer)"
                    className="bg-black border-[#2f3336]"
                  />
                  <Textarea
                    rows={4}
                    value={profileDraft.resumeSummary}
                    onChange={(e) =>
                      setProfileDraft((p) => ({ ...p, resumeSummary: e.target.value }))
                    }
                    placeholder="Paste key resume highlights / projects (stored locally)..."
                    className="bg-black border-[#2f3336]"
                  />
                  <Button
                    variant="default"
                    size="sm"
                    className="rounded-full px-5 font-semibold"
                    onClick={() => {
                      onSaveProfile(clonePlain(profileDraft));
                      toastStore.success('profile', 'Saved local candidate profile');
                    }}
                  >
                    Save Local Profile
                  </Button>
                </CardPanel>
              </Card>
            </TabsPanel>

            {/* Stealth & Keys Tab */}
            <TabsPanel value="stealth" className="space-y-5">
              <div className="space-y-1">
                <h2 className="text-lg font-bold tracking-tight text-white">
                  Stealth &amp; Global Shortcuts
                </h2>
                <p className="text-xs text-[#71767b]">
                  Control screen-share visibility, focus protection, glass opacity, and hotkeys.
                </p>
              </div>

              <Card className="border-[#2f3336] bg-[#16181c]/70">
                <CardPanel className="space-y-5 p-6">
                  <div className="flex items-center justify-between">
                    <div>
                      <div className="text-sm font-medium text-white">
                        Hide from Screen Share &amp; Recording
                      </div>
                      <div className="text-xs text-[#71767b]">
                        Uses OS capture exclusion where supported (Windows)
                      </div>
                    </div>
                    <Switch
                      checked={draft.stealth.excludeFromCapture}
                      onCheckedChange={(checked) => {
                        const next = clonePlain(draft);
                        next.stealth.excludeFromCapture = checked;
                        commit(next);
                      }}
                    />
                  </div>

                  <Separator className="bg-[#2f3336]" />

                  <div className="flex items-center justify-between">
                    <div>
                      <div className="text-sm font-medium text-white">
                        Solid Pitch-Black Background
                      </div>
                      <div className="text-xs text-[#71767b]">
                        Disables frosted transparency for maximum X contrast
                      </div>
                    </div>
                    <Switch
                      checked={draft.stealth.opaqueMode}
                      onCheckedChange={(checked) => {
                        const next = clonePlain(draft);
                        next.stealth.opaqueMode = checked;
                        commit(next);
                      }}
                    />
                  </div>

                  <Separator className="bg-[#2f3336]" />

                  <div className="flex items-center justify-between">
                    <div>
                      <div className="text-sm font-medium text-white">
                        Never Steal Keyboard Focus
                      </div>
                      <div className="text-xs text-[#71767b]">
                        Prevents browser tab-switch alerts when clicking controls
                      </div>
                    </div>
                    <Switch
                      checked={draft.stealth.nonActivating}
                      onCheckedChange={(checked) => {
                        const next = clonePlain(draft);
                        next.stealth.nonActivating = checked;
                        commit(next);
                      }}
                    />
                  </div>

                  <Separator className="bg-[#2f3336]" />

                  <div className="flex items-center justify-between">
                    <div>
                      <div className="text-sm font-medium text-white">Click Through Overlay</div>
                      <div className="text-xs text-[#71767b]">
                        Clicks pass through Pill &amp; Answer Box (Alt+A toggles)
                      </div>
                    </div>
                    <Switch
                      checked={draft.stealth.clickThrough}
                      onCheckedChange={(checked) => {
                        const next = clonePlain(draft);
                        next.stealth.clickThrough = checked;
                        commit(next);
                      }}
                    />
                  </div>

                  {!draft.stealth.opaqueMode && (
                    <>
                      <Separator className="bg-[#2f3336]" />
                      <div className="flex items-center justify-between gap-6">
                        <div className="flex items-center gap-2 text-sm font-medium text-white">
                          <Eye className="size-4 text-[#71767b]" />
                          <span>
                            Window Opacity ({Math.round(draft.stealth.opacity * 100)}%)
                          </span>
                        </div>
                        <div className="w-44">
                          <Slider
                            value={[draft.stealth.opacity]}
                            min={0.45}
                            max={0.98}
                            step={0.02}
                            onValueChange={(val) => {
                              const opacity = Array.isArray(val) ? val[0] : val;
                              const next = clonePlain(draft);
                              next.stealth.opacity = opacity;
                              commit(next);
                            }}
                          />
                        </div>
                      </div>
                    </>
                  )}
                </CardPanel>
              </Card>

              <Card className="border-[#2f3336] bg-[#16181c]/70">
                <CardPanel className="space-y-4 p-6">
                  <div className="text-xs font-semibold uppercase tracking-wider text-[#71767b]">
                    Global Shortcuts
                  </div>
                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                    {GLOBAL_SHORTCUTS.map((sc) => (
                      <div
                        key={sc.keys}
                        className="flex items-center justify-between gap-2 text-xs"
                      >
                        <span className="text-[#e7e9ea]">{sc.action}</span>
                        <Kbd className="border-[#2f3336] bg-black text-[#e7e9ea]">
                          {sc.keys}
                        </Kbd>
                      </div>
                    ))}
                  </div>
                </CardPanel>
              </Card>
            </TabsPanel>

            {/* Guide & Logs Tab */}
            <TabsPanel value="logs" className="space-y-5">
              <Card className="border-[#2f3336] bg-[#16181c]/70">
                <CardPanel className="space-y-3 p-6">
                  <div className="text-xs font-semibold uppercase tracking-wider text-[#1d9bf0]">
                    Quick Start
                  </div>
                  <ol className="list-decimal list-inside space-y-2 text-xs leading-relaxed text-[#e7e9ea]">
                    <li>
                      Enable a local CLI harness (<span className="font-mono">agy</span>,{' '}
                      <span className="font-mono">opencode</span>,{' '}
                      <span className="font-mono">grok</span>) or add an external API key and click{' '}
                      <strong>Test</strong>.
                    </li>
                    <li>
                      Press <Kbd>Ctrl+Shift+S</Kbd> (whole screen) or <Kbd>Ctrl+Shift+A</Kbd> (region snip) to stream answers with clean code in the right sidebar.
                    </li>
                    <li>
                      Errors pop up as toasts with a one-click <strong>Copy</strong> button so you can inspect or share full diagnostics immediately.
                    </li>
                  </ol>
                  <div className="flex items-center gap-2 pt-2">
                    {onRestartOnboarding && (
                      <Button
                        variant="default"
                        size="sm"
                        className="rounded-full"
                        onClick={onRestartOnboarding}
                      >
                        <Sparkles className="size-3.5" />
                        <span>Start from Onboarding</span>
                      </Button>
                    )}
                    {onResetDefaults && (
                      <Button
                        variant="outline"
                        size="sm"
                        className="rounded-full border-[#2f3336] bg-black"
                        onClick={() => {
                          onResetDefaults();
                          toastStore.success('settings', 'All settings reset to defaults');
                        }}
                      >
                        <RotateCcw className="size-3.5" />
                        <span>Reset All Settings</span>
                      </Button>
                    )}
                  </div>
                </CardPanel>
              </Card>

              <Card className="border-[#2f3336] bg-[#16181c]/70">
                <CardPanel className="space-y-4 p-6">
                  <div className="flex items-center justify-between gap-2 flex-wrap">
                    <div className="text-xs font-semibold uppercase tracking-wider text-[#71767b]">
                      Diagnostics Logger ({filteredLogs.length})
                    </div>
                    <div className="flex items-center gap-1.5">
                      {(['ALL', 'ERROR', 'WARN', 'INFO'] as const).map((lvl) => (
                        <Button
                          key={lvl}
                          variant={logFilter === lvl ? 'default' : 'outline'}
                          size="xs"
                          className="rounded-full font-mono"
                          onClick={() => setLogFilter(lvl)}
                        >
                          {lvl}
                        </Button>
                      ))}
                      <Button
                        variant="ghost"
                        size="icon-xs"
                        onClick={onRefreshLogs}
                        title="Refresh logs"
                      >
                        <RefreshCw className="size-3.5" />
                      </Button>
                      <Button
                        variant="outline"
                        size="xs"
                        className="rounded-full border-[#2f3336] bg-black"
                        onClick={() => {
                          const dump = filteredLogs
                            .map(
                              (l) =>
                                `[${new Date(l.timestampMs).toISOString()}] [${l.level}] [${l.source}] ${l.message}`
                            )
                            .join('\n');
                          onCopyText?.(dump || 'No logs recorded');
                          toastStore.success('logs', 'Copied logs to clipboard');
                        }}
                      >
                        Copy
                      </Button>
                      <Button
                        variant="destructive-outline"
                        size="icon-xs"
                        onClick={onClearLogs}
                        title="Clear logs"
                      >
                        <Trash2 className="size-3.5" />
                      </Button>
                    </div>
                  </div>

                  <div className="max-h-64 overflow-y-auto hud-scroll rounded-xl border border-[#2f3336] bg-black p-4 font-mono text-[11px] space-y-1.5 select-text">
                    {filteredLogs.length === 0 ? (
                      <div className="py-6 text-center text-[#71767b]">
                        No diagnostic entries matching filter.
                      </div>
                    ) : (
                      filteredLogs
                        .slice()
                        .reverse()
                        .map((log) => (
                          <div key={log.id} className="break-all leading-relaxed">
                            <span className="text-[#71767b]">
                              {new Date(log.timestampMs).toLocaleTimeString()}
                            </span>{' '}
                            <span
                              className={
                                log.level === 'ERROR'
                                  ? 'text-[#f4212e]'
                                  : log.level === 'WARN'
                                    ? 'text-[#ffd400]'
                                    : 'text-[#00ba7c]'
                              }
                            >
                              [{log.level}]
                            </span>{' '}
                            <span className="text-[#71767b]">{log.source}:</span>{' '}
                            <span className="text-[#e7e9ea]">{log.message}</span>
                          </div>
                        ))
                    )}
                  </div>
                </CardPanel>
              </Card>
            </TabsPanel>

            {/* About Tab */}
            <TabsPanel value="about" className="space-y-5">
              <Card className="border-[#2f3336] bg-[#16181c]/70">
                <CardPanel className="space-y-4 p-6">
                  <div className="flex items-start justify-between gap-4 flex-wrap">
                    <div className="flex items-center gap-3.5">
                      <div className="flex size-12 items-center justify-center rounded-2xl border border-[#2f3336] bg-black">
                        <Sparkles className="size-6 text-[#1d9bf0]" />
                      </div>
                      <div>
                        <h2 className="text-base font-bold text-white">@OpenCluely V2</h2>
                        <p className="text-xs text-[#71767b]">
                          React 19 · coss.com/ui · Tauri v2 · Local Agent Harnesses + BYOK APIs
                        </p>
                      </div>
                    </div>
                    {githubStats && (
                      <Button
                        variant="outline"
                        size="xs"
                        className="rounded-full border-[#2f3336] bg-black font-mono"
                        onClick={() => onOpenUrl?.(githubStats.repoUrl)}
                      >
                        <Star className="size-3 fill-[#ffd400] text-[#ffd400]" />
                        {githubStats.stars.toLocaleString()} stars ·{' '}
                        {githubStats.downloads.toLocaleString()} downloads
                      </Button>
                    )}
                  </div>
                  <Separator className="bg-[#2f3336]" />
                  <div className="flex flex-wrap items-center gap-2">
                    <Button
                      variant="outline"
                      size="sm"
                      className="rounded-full border-[#2f3336] bg-black"
                      onClick={() =>
                        onOpenUrl?.('https://github.com/basharkhan7776/OpenCluely')
                      }
                    >
                      OpenCluely Repo
                    </Button>
                  </div>
                </CardPanel>
              </Card>
            </TabsPanel>

            {/* Floating error toast viewport inside Settings */}
            <div className="pointer-events-none fixed bottom-6 right-8 z-50 w-[360px]">
              <ErrorToastStack />
            </div>
          </div>
        </Tabs>

        {/* Footer */}
        <div className="flex shrink-0 items-center justify-between border-t border-[#2f3336] bg-black px-6 py-3 text-[11px] text-[#71767b]">
          <span>@OpenCluely V2 · Local-first &amp; Private</span>
        </div>
      </div>
    </div>
  );
}
