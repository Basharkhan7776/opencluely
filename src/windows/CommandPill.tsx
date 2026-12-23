import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Camera,
  Crop,
  EyeOff,
  GripVertical,
  MessageSquare,
  Mic,
  MicOff,
  MousePointerClick,
  Settings,
  Shield,
} from 'lucide-react';
import { HudSelect } from '@/components/HudSelect';
import {
  DEFAULT_MODELS_BY_PROVIDER,
  HARNESS_PRESETS,
  PROVIDER_PRESETS,
  getProviderLabel,
  isHarnessProvider,
} from '@/lib/catalog';
import { handleDragRegionMouseDown } from '@/lib/drag';
import { cn } from '@/lib/utils';
import type {
  AppSettings,
  AudioSourceMode,
  LlmProviderId,
  StealthStatus,
} from '@/lib/types';

interface CommandPillProps {
  settings: AppSettings;
  stealth: StealthStatus;
  listening: boolean;
  answerOpen: boolean;
  fileDragActive?: boolean;
  collapsePopoversTick?: number;
  providerModels?: Record<string, string[]>;
  modelsLoading?: boolean;
  onSnap: () => void;
  onSnip: () => void;
  onToggleMic: () => void;
  onCycleAudioMode: (mode: AudioSourceMode) => void;
  onSelectProvider?: (provider: LlmProviderId) => void;
  onSelectModel?: (model: string) => void;
  onRequestProviderModels?: (provider: LlmProviderId) => void;
  onToggleAnswer: () => void;
  onToggleClickThrough: () => void;
  onOpenSettings: () => void;
  onHideAll: () => void;
  onPopoverStateChange: (open: boolean) => void;
}

export function CommandPill({
  settings,
  stealth,
  listening,
  answerOpen,
  fileDragActive = false,
  collapsePopoversTick = 0,
  providerModels = {},
  modelsLoading = false,
  onSnap,
  onSnip,
  onToggleMic,
  onCycleAudioMode,
  onSelectProvider,
  onSelectModel,
  onRequestProviderModels,
  onToggleAnswer,
  onToggleClickThrough,
  onOpenSettings,
  onHideAll,
  onPopoverStateChange,
}: CommandPillProps) {
  const [providerOpen, setProviderOpen] = useState(false);
  const [modelOpen, setModelOpen] = useState(false);
  const [manualCollapseCount, setManualCollapseCount] = useState(0);
  const leaveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const lastNotifiedRef = useRef(false);

  const effectiveCollapseSignal = collapsePopoversTick + manualCollapseCount;
  const primaryRoute = settings.routes.find((r) => r.enabled) ?? settings.routes[0];
  const activeProvider = (primaryRoute?.provider ?? 'gemini') as LlmProviderId;
  const activeModel = primaryRoute?.model ?? '';

  const providerOptions = useMemo(() => {
    const seen = new Set<string>();
    const opts: { id: string; label: string; shortLabel: string; description?: string }[] = [];
    for (const h of HARNESS_PRESETS) {
      if (seen.has(h.id)) continue;
      seen.add(h.id);
      opts.push({
        id: h.id,
        label: h.name,
        shortLabel: h.shortName,
        description: 'Local CLI / ACP harness',
      });
    }
    for (const p of PROVIDER_PRESETS) {
      if (seen.has(p.id)) continue;
      seen.add(p.id);
      opts.push({
        id: p.id,
        label: p.name,
        shortLabel: getProviderLabel(p.id).replace('Google ', '').replace('Anthropic ', '').replace(' (Local)', ''),
        description: p.requiresKey ? 'BYOK API' : 'Local endpoint',
      });
    }
    return opts;
  }, []);

  const modelOptions = useMemo(() => {
    const list: string[] = [];
    const pushUnique = (val: string) => {
      if (!list.includes(val)) list.push(val);
    };
    const isHarness = isHarnessProvider(activeProvider);
    if (isHarness) {
      pushUnique('');
    }
    if (activeModel.trim()) {
      pushUnique(activeModel.trim());
    }
    for (const m of providerModels[activeProvider] ?? []) {
      if (m.trim()) pushUnique(m.trim());
    }
    for (const m of DEFAULT_MODELS_BY_PROVIDER[activeProvider] ?? []) {
      pushUnique(m);
    }
    const opts = list.map((m) => ({
      id: m,
      label: m === '' ? 'CLI default' : m,
      shortLabel:
        m === ''
          ? modelsLoading
            ? 'loading…'
            : 'default'
          : m.length > 16
            ? `${m.slice(0, 15)}…`
            : m,
    }));
    if (modelsLoading && isHarness && opts.length === 1) {
      opts.push({
        id: '__loading__',
        label: 'Fetching models…',
        shortLabel: 'loading…',
      });
    }
    return opts;
  }, [activeModel, activeProvider, modelsLoading, providerModels]);

  const notifyPopover = useCallback(
    (open: boolean) => {
      if (open === lastNotifiedRef.current) return;
      lastNotifiedRef.current = open;
      onPopoverStateChange(open);
    },
    [onPopoverStateChange]
  );

  const cancelLeave = () => {
    if (leaveTimerRef.current) {
      clearTimeout(leaveTimerRef.current);
      leaveTimerRef.current = null;
    }
  };

  useEffect(() => cancelLeave, []);

  const collapseAllMenus = () => {
    cancelLeave();
    if (providerOpen || modelOpen) {
      setManualCollapseCount((c) => c + 1);
      setProviderOpen(false);
      setModelOpen(false);
      notifyPopover(false);
    }
  };

  const scheduleLeaveCollapse = () => {
    if (!providerOpen && !modelOpen) return;
    cancelLeave();
    leaveTimerRef.current = setTimeout(collapseAllMenus, 180);
  };

  const handleProviderOpen = useCallback(
    (open: boolean) => {
      cancelLeave();
      setProviderOpen(open);
      notifyPopover(open || modelOpen);
    },
    [modelOpen, notifyPopover]
  );

  const handleModelOpen = useCallback(
    (open: boolean) => {
      cancelLeave();
      if (open && isHarnessProvider(activeProvider)) {
        onRequestProviderModels?.(activeProvider);
      }
      setModelOpen(open);
      notifyPopover(open || providerOpen);
    },
    [activeProvider, notifyPopover, onRequestProviderModels, providerOpen]
  );

  const nextAudioMode = () => {
    const order: AudioSourceMode[] = ['dual', 'loopback', 'mic'];
    const idx = order.indexOf(settings.audioSourceMode);
    onCycleAudioMode(order[(idx + 1) % order.length]);
  };

  const surfaceStyle = settings.stealth.opaqueMode
    ? undefined
    : {
        background: 'rgba(0, 0, 0, 0.86)',
      };

  return (
    <div
      className="flex h-full w-full flex-col items-stretch p-1.5"
      onMouseEnter={cancelLeave}
      onMouseLeave={scheduleLeaveCollapse}
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) collapseAllMenus();
      }}
    >
      <div
        onMouseDown={(e) => handleDragRegionMouseDown(e.nativeEvent)}
        className={cn(
          'hud-surface flex h-[44px] w-full shrink-0 items-center justify-between gap-2 rounded-full px-3 text-[#e7e9ea] select-none cursor-grab active:cursor-grabbing transition-shadow',
          settings.stealth.opaqueMode && 'opaque-mode',
          fileDragActive && 'ring-2 ring-[#1d9bf0]'
        )}
        style={surfaceStyle}
      >
        {/* Drag handle + status dot */}
        <div
          className="flex items-center gap-1.5 pl-1 shrink-0"
          title={stealth.summary}
        >
          <GripVertical className="size-3.5 text-[#71767b] pointer-events-none" />
          <span
            className={cn(
              'size-2 rounded-full pointer-events-none transition-colors',
              settings.stealth.clickThrough
                ? 'bg-[#ffd400] shadow-[0_0_8px_rgba(255,212,0,0.75)]'
                : stealth.captureExcluded
                  ? 'bg-[#00ba7c] shadow-[0_0_8px_rgba(0,186,124,0.75)]'
                  : 'bg-[#1d9bf0] shadow-[0_0_8px_rgba(29,155,240,0.75)]'
            )}
          />
        </div>

        {/* Capture controls */}
        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={() => {
              collapseAllMenus();
              onSnap();
            }}
            className="inline-flex items-center gap-1.5 rounded-full bg-[#eff3f4] px-3 py-1 text-xs font-semibold text-[#0f1419] hover:bg-white transition-colors cursor-pointer"
            title="Snap screen & solve (Ctrl+Shift+S)"
          >
            <Camera className="size-3.5" />
            <span>Snap</span>
          </button>

          <button
            type="button"
            onClick={() => {
              collapseAllMenus();
              onSnip();
            }}
            className="inline-flex items-center justify-center rounded-full p-1.5 text-[#e7e9ea] hover:bg-[#1d1f23] transition-colors cursor-pointer"
            title="Select region snip (Ctrl+Shift+A)"
          >
            <Crop className="size-4" />
          </button>
        </div>

        <div className="h-4 w-px bg-[#2f3336] shrink-0" />

        {/* Audio controls */}
        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={() => {
              collapseAllMenus();
              onToggleMic();
            }}
            className={cn(
              'inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium transition-colors cursor-pointer',
              listening
                ? 'bg-[#1d9bf0]/20 text-[#58b8f8] border border-[#1d9bf0]/40'
                : 'text-[#e7e9ea] hover:bg-[#1d1f23]'
            )}
            title="Toggle real-time speech listening (Alt+R)"
          >
            {listening ? (
              <>
                <Mic className="size-3.5 text-[#1d9bf0] led-pulse" />
                <span className="font-mono text-[10px]">LIVE</span>
              </>
            ) : (
              <MicOff className="size-3.5 text-[#71767b]" />
            )}
          </button>

          <button
            type="button"
            onClick={() => {
              collapseAllMenus();
              nextAudioMode();
            }}
            className="rounded-full px-2 py-0.5 font-mono text-[10px] uppercase tracking-wider text-[#71767b] hover:bg-[#1d1f23] hover:text-[#e7e9ea] transition-colors cursor-pointer"
            title="Audio channel mode: DUAL / SYS / MIC"
          >
            {settings.audioSourceMode === 'dual'
              ? 'DUAL'
              : settings.audioSourceMode === 'loopback'
                ? 'SYS'
                : 'MIC'}
          </button>
        </div>

        <div className="h-4 w-px bg-[#2f3336] shrink-0" />

        {/* Provider & Model Selectors */}
        <div className="flex items-center gap-0.5 min-w-0">
          <HudSelect
            value={activeProvider}
            collapseSignal={effectiveCollapseSignal}
            options={providerOptions}
            onSelect={(id) => onSelectProvider?.(id as LlmProviderId)}
            onOpenChange={handleProviderOpen}
          />
          <HudSelect
            value={activeModel}
            align="right"
            collapseSignal={effectiveCollapseSignal}
            options={modelOptions}
            onSelect={(model) => {
              if (model === '__loading__') return;
              onSelectModel?.(model);
            }}
            onOpenChange={handleModelOpen}
          />
        </div>

        <div className="h-4 w-px bg-[#2f3336] shrink-0" />

        {/* Right utility actions */}
        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={() => {
              collapseAllMenus();
              onToggleAnswer();
            }}
            className={cn(
              'rounded-full p-1.5 transition-colors cursor-pointer',
              answerOpen
                ? 'bg-[#1d9bf0]/20 text-[#1d9bf0]'
                : 'text-[#e7e9ea] hover:bg-[#1d1f23]'
            )}
            title="Open Answer & Chat window (Ctrl+Shift+C)"
          >
            <MessageSquare className="size-4" />
          </button>

          <button
            type="button"
            onClick={() => {
              collapseAllMenus();
              onOpenSettings();
            }}
            className="rounded-full p-1.5 text-[#e7e9ea] hover:bg-[#1d1f23] transition-colors cursor-pointer"
            title="Settings, person.md & Harnesses (Ctrl+,)"
          >
            {stealth.captureExcluded ? (
              <Settings className="size-4" />
            ) : (
              <Shield className="size-4 text-[#1d9bf0]" />
            )}
          </button>

          <button
            type="button"
            onClick={() => {
              collapseAllMenus();
              onToggleClickThrough();
            }}
            className={cn(
              'rounded-full p-1.5 transition-colors cursor-pointer',
              settings.stealth.clickThrough
                ? 'bg-[#ffd400]/20 text-[#ffd400]'
                : 'text-[#71767b] hover:bg-[#1d1f23] hover:text-[#e7e9ea]'
            )}
            title="Click through overlay (Alt+A)"
          >
            <MousePointerClick className="size-4" />
          </button>

          <button
            type="button"
            onClick={() => {
              collapseAllMenus();
              onHideAll();
            }}
            className="rounded-full p-1.5 text-[#71767b] hover:bg-[#1d1f23] hover:text-[#e7e9ea] transition-colors cursor-pointer"
            title="Hide / show everything (Alt+H or Ctrl+Shift+V · Panic Ctrl+Alt+Q)"
          >
            <EyeOff className="size-4" />
          </button>
        </div>
      </div>
    </div>
  );
}
