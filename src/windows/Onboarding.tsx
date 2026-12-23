import { useEffect, useState } from 'react';
import {
  ArrowRight,
  AudioLines,
  Check,
  CheckCircle2,
  Cpu,
  Download,
  ExternalLink,
  EyeOff,
  GripHorizontal,
  Keyboard,
  KeyRound,
  Mic,
  Shield,
  Sparkles,
  Star,
  Terminal,
} from 'lucide-react';
import { ErrorToastStack } from '@/components/ErrorToastStack';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardPanel } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Kbd } from '@/components/ui/kbd';
import { Separator } from '@/components/ui/separator';
import { HARNESS_PRESETS, isHarnessProvider } from '@/lib/catalog';
import { clonePlain } from '@/lib/clone';
import { handleDragRegionMouseDown } from '@/lib/drag';
import { cn } from '@/lib/utils';
import { toastStore } from '@/stores/toast';
import type {
  AppSettings,
  GitHubRepoStats,
  HarnessInfo,
  HarnessProtocol,
  LlmProviderId,
  StealthStatus,
} from '@/lib/types';

interface OnboardingProps {
  settings: AppSettings;
  stealth: StealthStatus;
  harnesses?: HarnessInfo[];
  apiKeysConfigured?: Record<string, boolean>;
  githubStats?: GitHubRepoStats | null;
  resetTick?: number;
  skipLoader?: boolean;
  onSaveKey?: (provider: string, key: string) => void;
  onVerifyRoute?: (
    provider: LlmProviderId,
    opts?: {
      apiKey?: string;
      command?: string;
      harnessProtocol?: HarnessProtocol;
    }
  ) => Promise<string>;
  onOpenUrl?: (url: string) => void;
  onFinish: (next: AppSettings) => void;
}

export function Onboarding({
  settings,
  stealth,
  harnesses = [],
  apiKeysConfigured = {},
  githubStats = null,
  resetTick = 0,
  skipLoader = false,
  onSaveKey,
  onVerifyRoute,
  onOpenUrl,
  onFinish,
}: OnboardingProps) {
  const [showLoader, setShowLoader] = useState(!skipLoader);
  const [loadProgress, setLoadProgress] = useState(skipLoader ? 100 : 14);
  const [step, setStep] = useState(1);
  const [draft, setDraft] = useState<AppSettings>(() => clonePlain(settings));
  const [apiKeyDraft, setApiKeyDraft] = useState('');
  const [verifying, setVerifying] = useState(false);

  const activeRoute = draft.routes.find((r) => r.enabled) ?? draft.routes[0];
  const activeProvider = (activeRoute?.provider ?? 'gemini') as LlmProviderId;
  const activeIsHarness = isHarnessProvider(activeProvider);

  useEffect(() => {
    if (skipLoader) {
      setShowLoader(false);
      setLoadProgress(100);
      return;
    }
    setShowLoader(true);
    setLoadProgress(14);
    const interval = setInterval(() => {
      setLoadProgress((p) => Math.min(96, p + 18));
    }, 150);
    const timer = setTimeout(() => {
      setLoadProgress(100);
      clearInterval(interval);
      setShowLoader(false);
    }, 1050);
    return () => {
      clearInterval(interval);
      clearTimeout(timer);
    };
  }, [resetTick, skipLoader]);

  const installedHarnesses = harnesses.filter((h) => h.installed);

  const selectProvider = (providerId: LlmProviderId) => {
    setDraft((prev) => {
      const next = clonePlain(prev);
      const exists = next.routes.some((r) => r.provider === providerId);
      if (!exists) {
        next.routes.unshift({ provider: providerId, model: '', enabled: true });
      }
      next.routes = next.routes.map((r) => ({
        ...r,
        enabled: r.provider === providerId,
      }));
      return next;
    });
    setApiKeyDraft('');
  };

  const saveInlineKey = () => {
    const trimmed = apiKeyDraft.trim();
    if (!trimmed || !onSaveKey) return;
    onSaveKey(activeProvider, trimmed);
    setApiKeyDraft('');
    toastStore.success('onboarding:key', `Saved ${activeProvider} API key`);
  };

  const testSelected = async () => {
    if (!onVerifyRoute) return;
    setVerifying(true);
    try {
      const msg = await onVerifyRoute(activeProvider, {
        apiKey: activeIsHarness ? undefined : apiKeyDraft.trim() || undefined,
        command: activeRoute?.command,
        harnessProtocol: activeRoute?.harnessProtocol,
      });
      toastStore.success('onboarding:test', `${activeProvider} verified`, msg);
    } catch (err) {
      toastStore.error('onboarding:test', err, `${activeProvider} test failed`);
    } finally {
      setVerifying(false);
    }
  };

  const stepsMeta = [
    { id: 1, label: 'Privacy' },
    { id: 2, label: 'Engine' },
    { id: 3, label: 'Voice & Ready' },
  ];

  return (
    <div className="h-full w-full p-2">
      <div className="hud-surface opaque-mode relative flex h-full w-full flex-col justify-between overflow-hidden rounded-2xl border-[#2f3336] bg-black text-[#e7e9ea]">
        {showLoader ? (
          <div className="flex flex-1 flex-col justify-between p-8">
            <div
              onMouseDown={(e) => handleDragRegionMouseDown(e.nativeEvent)}
              className="flex items-center justify-between select-none cursor-grab active:cursor-grabbing"
            >
              <div className="inline-flex items-center gap-2 font-mono text-xs text-[#71767b] pointer-events-none">
                <GripHorizontal className="size-4" />
                <span>@OpenCluely V2</span>
              </div>
              <Button
                variant="ghost"
                size="xs"
                className="rounded-full text-[#71767b] hover:text-white"
                onClick={() => {
                  setLoadProgress(100);
                  setShowLoader(false);
                }}
              >
                Skip →
              </Button>
            </div>

            <div className="my-auto flex flex-col items-center space-y-6 text-center">
              <div className="flex size-20 items-center justify-center rounded-3xl border border-[#2f3336] bg-[#16181c]">
                <Sparkles className="size-9 text-[#1d9bf0] led-pulse" />
              </div>

              <div className="space-y-2">
                <Badge variant="info" className="rounded-full px-3 py-1 font-mono">
                  @OpenCluely V2
                </Badge>
                <h1 className="text-2xl font-bold tracking-tight text-white">
                  Initializing Copilot
                </h1>
                <p className="mx-auto max-w-sm text-xs text-[#71767b]">
                  {loadProgress < 50
                    ? 'Preparing overlay surfaces & local secret store...'
                    : loadProgress < 90
                      ? 'Scanning local CLI harnesses & offline voice engine...'
                      : 'Workspace ready'}
                </p>
              </div>

              <div className="w-64 space-y-2">
                <div className="h-1.5 w-full overflow-hidden rounded-full bg-[#2f3336]">
                  <div
                    className="h-full rounded-full bg-[#1d9bf0] transition-all duration-150"
                    style={{ width: `${loadProgress}%` }}
                  />
                </div>
                <div className="font-mono text-[11px] text-[#71767b]">
                  {loadProgress}%
                </div>
              </div>

              {githubStats && (
                <button
                  type="button"
                  onClick={() => onOpenUrl?.(githubStats.repoUrl)}
                  className="inline-flex items-center gap-3 rounded-full border border-[#2f3336] bg-[#16181c] px-4 py-1.5 font-mono text-[11px] text-[#e7e9ea] hover:bg-[#1d1f23] transition-colors cursor-pointer"
                >
                  <span className="inline-flex items-center gap-1.5 text-[#ffd400]">
                    <Star className="size-3 fill-[#ffd400]" />
                    {githubStats.stars.toLocaleString()} stars
                  </span>
                  <span className="text-[#2f3336]">·</span>
                  <span className="inline-flex items-center gap-1.5 text-[#00ba7c]">
                    <Download className="size-3" />
                    {githubStats.downloads.toLocaleString()} downloads
                  </span>
                </button>
              )}
            </div>
          </div>
        ) : (
          <div className="flex flex-1 flex-col justify-between p-8 min-h-0">
            <div className="space-y-6 overflow-y-auto hud-scroll pr-1">
              {/* Top Stepper */}
              <div
                onMouseDown={(e) => handleDragRegionMouseDown(e.nativeEvent)}
                className="flex items-center justify-between gap-3 border-b border-[#202327] pb-4 select-none cursor-grab active:cursor-grabbing"
              >
                <div className="flex items-center gap-2.5 pointer-events-none">
                  <div className="flex size-8 items-center justify-center rounded-xl border border-[#2f3336] bg-[#16181c]">
                    <Sparkles className="size-4 text-[#1d9bf0]" />
                  </div>
                  <div>
                    <div className="text-sm font-bold text-white">@OpenCluely V2</div>
                    <div className="font-mono text-[10px] text-[#71767b]">Setup Wizard</div>
                  </div>
                </div>

                <div className="flex items-center gap-2">
                  {stepsMeta.map((item) => (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => {
                        if (item.id <= step) setStep(item.id);
                      }}
                      className={cn(
                        'inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-[11px] font-medium transition-colors cursor-pointer',
                        step === item.id
                          ? 'border-[#1d9bf0] bg-[#1d9bf0]/15 text-white'
                          : step > item.id
                            ? 'border-[#2f3336] bg-[#16181c] text-[#00ba7c]'
                            : 'border-[#202327] bg-transparent text-[#71767b]'
                      )}
                    >
                      {step > item.id ? (
                        <Check className="size-3" />
                      ) : (
                        <span className="font-mono">{item.id}</span>
                      )}
                      <span>{item.label}</span>
                    </button>
                  ))}
                </div>
              </div>

              {step === 1 && (
                <div className="space-y-5">
                  <Card className="border-[#2f3336] bg-[#16181c]/75">
                    <CardPanel className="space-y-3 p-6">
                      <div className="flex items-center justify-between gap-2 flex-wrap">
                        <Badge variant="info" className="rounded-full gap-1.5 px-3">
                          <Shield className="size-3" />
                          Local-First &amp; Private
                        </Badge>
                        <button
                          type="button"
                          onClick={() =>
                            onOpenUrl?.(
                              githubStats?.repoUrl ??
                                'https://github.com/basharkhan7776/OpenCluely'
                            )
                          }
                          className="inline-flex items-center gap-2 rounded-full border border-[#2f3336] bg-black px-3 py-1 font-mono text-[11px] text-[#e7e9ea] hover:bg-[#1d1f23] cursor-pointer"
                          title="Open repository on GitHub"
                        >
                          <Star className="size-3 fill-[#ffd400] text-[#ffd400]" />
                          {githubStats ? githubStats.stars.toLocaleString() : 'GitHub'}
                          {githubStats && (
                            <>
                              <span className="text-[#2f3336]">·</span>
                              <Download className="size-3 text-[#00ba7c]" />
                              {githubStats.downloads.toLocaleString()}
                            </>
                          )}
                          <ExternalLink className="size-3 text-[#71767b]" />
                        </button>
                      </div>
                      <h1 className="text-xl font-bold tracking-tight text-white">
                        A calmer, faster AI copilot for your desktop
                      </h1>
                      <p className="text-sm leading-relaxed text-[#71767b]">
                        General-purpose interview copilot — auto-detects coding, system design, SQL, MCQs, and behavioral questions. Connect local CLI agents (<span className="text-[#e7e9ea] font-mono">agy</span>,{' '}
                        <span className="text-[#e7e9ea] font-mono">opencode</span>,{' '}
                        <span className="text-[#e7e9ea] font-mono">grok</span>) or APIs, ground answers in <span className="text-[#e7e9ea] font-mono">person.md</span> + GitHub repos, and search the live web fast.
                      </p>
                    </CardPanel>
                  </Card>

                  <div className="grid grid-cols-3 gap-3.5">
                    <Card className="border-[#2f3336] bg-[#0a0a0a]">
                      <CardPanel className="space-y-2 p-5">
                        <AudioLines className="size-5 text-[#1d9bf0]" />
                        <div className="text-xs font-semibold text-white">Dual Audio</div>
                        <div className="text-[11px] leading-relaxed text-[#71767b]">
                          Offline Whisper capture for mic and system audio.
                        </div>
                      </CardPanel>
                    </Card>
                    <Card className="border-[#2f3336] bg-[#0a0a0a]">
                      <CardPanel className="space-y-2 p-5">
                        <EyeOff className="size-5 text-[#00ba7c]" />
                        <div className="text-xs font-semibold text-white">Stealth Surface</div>
                        <div className="text-[11px] leading-relaxed text-[#71767b]">
                          Non-focus controls and OS capture protection where supported.
                        </div>
                      </CardPanel>
                    </Card>
                    <Card className="border-[#2f3336] bg-[#0a0a0a]">
                      <CardPanel className="space-y-2 p-5">
                        <Keyboard className="size-5 text-[#e7e9ea]" />
                        <div className="text-xs font-semibold text-white">Code Sidebar</div>
                        <div className="text-[11px] leading-relaxed text-[#71767b]">
                          Clean comment-free snippets with Copy &amp; Auto-Type.
                        </div>
                      </CardPanel>
                    </Card>
                  </div>

                  <div className="flex items-center justify-between rounded-2xl border border-[#2f3336] bg-[#0a0a0a] px-5 py-3.5 text-xs">
                    <span className="text-[#e7e9ea]">{stealth.summary}</span>
                    <span className="inline-flex items-center gap-1.5 font-mono text-[11px] text-[#00ba7c]">
                      <CheckCircle2 className="size-3.5" /> Ready
                    </span>
                  </div>
                </div>
              )}

              {step === 2 && (
                <div className="space-y-5">
                  <div className="flex items-start justify-between gap-4">
                    <div>
                      <h1 className="text-xl font-bold text-white">
                        Choose Your AI Engine
                      </h1>
                      <p className="mt-1 text-xs text-[#71767b]">
                        Pick a detected local CLI harness (no API key needed) or connect an external BYOK provider.
                      </p>
                    </div>
                    <Cpu className="size-6 text-[#1d9bf0] shrink-0" />
                  </div>

                  {installedHarnesses.length > 0 && (
                    <div className="space-y-2.5">
                      <div className="flex items-center gap-2 font-mono text-[11px] uppercase tracking-wider text-[#00ba7c]">
                        <Terminal className="size-3.5" />
                        <span>Detected Local Harnesses</span>
                      </div>
                      <div className="grid grid-cols-2 gap-3">
                        {installedHarnesses.map((h) => {
                          const meta = HARNESS_PRESETS.find((p) => p.id === h.id);
                          const selected = activeProvider === h.id;
                          return (
                            <button
                              key={h.id}
                              type="button"
                              onClick={() => selectProvider(h.id)}
                              className={cn(
                                'rounded-2xl border p-4 text-left transition-colors cursor-pointer',
                                selected
                                  ? 'border-[#1d9bf0] bg-[#1d9bf0]/12'
                                  : 'border-[#2f3336] bg-[#16181c] hover:bg-[#1d1f23]'
                              )}
                            >
                              <div className="flex items-center justify-between gap-2">
                                <span className="text-xs font-semibold text-white">
                                  {meta?.name ?? h.name}
                                </span>
                                <Badge variant="success" size="sm" className="font-mono">
                                  {h.version ?? 'CLI'}
                                </Badge>
                              </div>
                              <div className="mt-1 truncate font-mono text-[10px] text-[#71767b]">
                                {h.resolvedPath ?? h.binary}
                              </div>
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  )}

                  <div className="space-y-2.5">
                    <div className="font-mono text-[11px] uppercase tracking-wider text-[#71767b]">
                      External APIs
                    </div>
                    <div className="grid grid-cols-2 gap-3">
                      {[
                        { id: 'gemini' as const, title: 'Google Gemini', sub: 'Fast multimodal · Free tier' },
                        { id: 'groq' as const, title: 'Groq', sub: 'Ultra-low latency Llama / Whisper' },
                        { id: 'openrouter' as const, title: 'OpenRouter', sub: 'All models via single key' },
                        { id: 'ollama' as const, title: 'Local Ollama', sub: '100% offline · No API key' },
                      ].map((item) => (
                        <button
                          key={item.id}
                          type="button"
                          onClick={() => selectProvider(item.id)}
                          className={cn(
                            'rounded-2xl border p-4 text-left transition-colors cursor-pointer',
                            activeProvider === item.id
                              ? 'border-[#1d9bf0] bg-[#1d9bf0]/12'
                              : 'border-[#2f3336] bg-[#16181c] hover:bg-[#1d1f23]'
                          )}
                        >
                          <div className="flex items-center justify-between gap-2">
                            <span className="text-xs font-semibold text-white">
                              {item.title}
                            </span>
                            {apiKeysConfigured[item.id] && (
                              <Badge variant="success" size="sm" className="font-mono">
                                Saved
                              </Badge>
                            )}
                          </div>
                          <div className="mt-1 text-[11px] text-[#71767b]">{item.sub}</div>
                        </button>
                      ))}
                    </div>
                  </div>

                  {activeIsHarness ? (
                    <div className="flex items-center justify-between rounded-2xl border border-[#2f3336] bg-[#0a0a0a] px-5 py-4 text-xs">
                      <span className="text-[#e7e9ea]">
                        Uses your existing local{' '}
                        <span className="font-mono text-[#1d9bf0]">{activeProvider}</span>{' '}
                        login directly. No API key needed.
                      </span>
                      {onVerifyRoute && (
                        <Button
                          variant="default"
                          size="xs"
                          className="rounded-full"
                          loading={verifying}
                          onClick={() => void testSelected()}
                        >
                          Test CLI
                        </Button>
                      )}
                    </div>
                  ) : activeProvider === 'ollama' ? (
                    <div className="rounded-2xl border border-[#2f3336] bg-[#0a0a0a] px-5 py-4 text-xs text-[#71767b]">
                      Connects directly to local Ollama at{' '}
                      <span className="font-mono text-[#1d9bf0]">http://127.0.0.1:11434</span>.
                    </div>
                  ) : (
                    <Card className="border-[#2f3336] bg-[#0a0a0a]">
                      <CardPanel className="space-y-3 p-5">
                        <div className="flex items-center justify-between text-xs">
                          <span className="inline-flex items-center gap-2 font-semibold text-white capitalize">
                            <KeyRound className="size-3.5 text-[#1d9bf0]" />
                            {activeProvider} API Key
                          </span>
                          {apiKeysConfigured[activeProvider] && (
                            <span className="font-mono text-[11px] text-[#00ba7c]">
                              Stored Securely
                            </span>
                          )}
                        </div>
                        <div className="flex items-center gap-2">
                          <Input
                            type="password"
                            value={apiKeyDraft}
                            onChange={(e) => setApiKeyDraft(e.target.value)}
                            onKeyDown={(e) => {
                              if (e.key === 'Enter') saveInlineKey();
                            }}
                            placeholder={
                              apiKeysConfigured[activeProvider]
                                ? '•••••••••••• (enter new to replace)'
                                : `Paste ${activeProvider} API key...`
                            }
                            className="font-mono text-xs bg-black border-[#2f3336] select-text"
                          />
                          <Button
                            variant="outline"
                            size="sm"
                            disabled={!apiKeyDraft.trim()}
                            className="rounded-full border-[#2f3336] bg-[#16181c]"
                            onClick={saveInlineKey}
                          >
                            Save Key
                          </Button>
                          {onVerifyRoute && (
                            <Button
                              variant="default"
                              size="sm"
                              disabled={
                                verifying ||
                                (!apiKeyDraft.trim() && !apiKeysConfigured[activeProvider])
                              }
                              className="rounded-full"
                              loading={verifying}
                              onClick={() => void testSelected()}
                            >
                              Test
                            </Button>
                          )}
                        </div>
                      </CardPanel>
                    </Card>
                  )}
                </div>
              )}

              {step === 3 && (
                <div className="space-y-5">
                  <div className="flex items-start justify-between gap-4">
                    <div>
                      <h1 className="text-xl font-bold text-white">
                        Offline Voice &amp; Quick Shortcuts
                      </h1>
                      <p className="mt-1 text-xs text-[#71767b]">
                        Pick your default offline speech model (no cloud key needed).
                      </p>
                    </div>
                    <Mic className="size-6 text-[#1d9bf0] shrink-0" />
                  </div>

                  <div className="space-y-3">
                    {[
                      {
                        id: 'base.en.q5_1' as const,
                        title: 'Base English · Instant (~60 MB)',
                        desc: 'Fastest startup and lowest memory usage on laptops.',
                      },
                      {
                        id: 'small.q5_0' as const,
                        title: 'Small Multilingual · Recommended (~190 MB)',
                        desc: 'High accuracy for technical terms & interviews.',
                      },
                    ].map((model) => (
                      <button
                        key={model.id}
                        type="button"
                        onClick={() =>
                          setDraft((prev) => ({ ...prev, whisperModel: model.id }))
                        }
                        className={cn(
                          'flex w-full items-center justify-between gap-4 rounded-2xl border p-4 text-left transition-colors cursor-pointer',
                          draft.whisperModel === model.id
                            ? 'border-[#1d9bf0] bg-[#1d9bf0]/12'
                            : 'border-[#2f3336] bg-[#16181c] hover:bg-[#1d1f23]'
                        )}
                      >
                        <div>
                          <div className="text-xs font-semibold text-white">
                            {model.title}
                          </div>
                          <div className="mt-1 text-[11px] text-[#71767b]">
                            {model.desc}
                          </div>
                        </div>
                        {draft.whisperModel === model.id && (
                          <CheckCircle2 className="size-4 text-[#1d9bf0] shrink-0" />
                        )}
                      </button>
                    ))}
                  </div>

                  <Separator className="bg-[#202327]" />

                  <div className="space-y-2 rounded-2xl border border-[#2f3336] bg-[#0a0a0a] p-5">
                    <div className="text-xs font-semibold text-white">
                      GitHub Username for `person.md` Repo Sync (Optional)
                    </div>
                    <Input
                      value={draft.githubUsername}
                      onChange={(e) =>
                        setDraft((prev) => ({
                          ...prev,
                          githubUsername: e.target.value,
                        }))
                      }
                      placeholder="e.g. basharkhan7776 (sync repos anytime in Settings)"
                      className="font-mono text-xs bg-black border-[#2f3336]"
                    />
                  </div>

                  <div className="grid grid-cols-2 gap-3 rounded-2xl border border-[#2f3336] bg-[#0a0a0a] p-5 text-xs">
                    <div className="flex items-center justify-between">
                      <span className="text-[#71767b]">Whole Screen</span>
                      <Kbd>Ctrl+Shift+S</Kbd>
                    </div>
                    <div className="flex items-center justify-between">
                      <span className="text-[#71767b]">Select Area</span>
                      <Kbd>Ctrl+Shift+A</Kbd>
                    </div>
                    <div className="flex items-center justify-between">
                      <span className="text-[#71767b]">Listen Audio</span>
                      <Kbd>Alt+R</Kbd>
                    </div>
                    <div className="flex items-center justify-between">
                      <span className="text-[#71767b]">Settings</span>
                      <Kbd>Ctrl+,</Kbd>
                    </div>
                  </div>
                </div>
              )}
            </div>

            <div className="flex shrink-0 items-center justify-between border-t border-[#202327] pt-5">
              <div className="flex items-center gap-4">
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={step === 1}
                  className={cn('rounded-full', step === 1 && 'opacity-0')}
                  onClick={() => setStep((s) => Math.max(1, s - 1))}
                >
                  Back
                </Button>
              </div>

              {step < 3 ? (
                <Button
                  variant="default"
                  size="sm"
                  className="rounded-full px-5 font-semibold"
                  onClick={() => setStep((s) => s + 1)}
                >
                  <span>Continue</span>
                  <ArrowRight className="size-3.5" />
                </Button>
              ) : (
                <Button
                  variant="default"
                  size="sm"
                  className="rounded-full bg-[#1d9bf0] px-5 font-semibold text-white hover:bg-[#1a8cd8]"
                  onClick={() => onFinish({ ...clonePlain(draft), onboardingCompleted: true })}
                >
                  <span>Launch OpenCluely</span>
                  <ArrowRight className="size-3.5" />
                </Button>
              )}
            </div>

            <div className="pointer-events-none absolute bottom-16 right-6 z-40 w-[340px]">
              <ErrorToastStack />
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
