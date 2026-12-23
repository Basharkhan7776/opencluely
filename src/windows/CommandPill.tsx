import { useCallback, useEffect, useRef, useState } from 'react';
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
import { Badge } from '@/components/ui/badge';
import {
  BUILTIN_SKILLS,
  CODING_LANGUAGES,
  findSkill,
  getProviderLabel,
} from '@/lib/catalog';
import { handleDragRegionMouseDown } from '@/lib/drag';
import { cn } from '@/lib/utils';
import type { AppSettings, AudioSourceMode, StealthStatus } from '@/lib/types';

interface CommandPillProps {
  settings: AppSettings;
  stealth: StealthStatus;
  listening: boolean;
  answerOpen: boolean;
  fileDragActive?: boolean;
  collapsePopoversTick?: number;
  onSnap: () => void;
  onSnip: () => void;
  onToggleMic: () => void;
  onCycleAudioMode: (mode: AudioSourceMode) => void;
  onSelectSkill: (skillId: string) => void;
  onSelectLanguage: (langId: string) => void;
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
  onSnap,
  onSnip,
  onToggleMic,
  onCycleAudioMode,
  onSelectSkill,
  onSelectLanguage,
  onToggleAnswer,
  onToggleClickThrough,
  onOpenSettings,
  onHideAll,
  onPopoverStateChange,
}: CommandPillProps) {
  const [skillMenuOpen, setSkillMenuOpen] = useState(false);
  const [langMenuOpen, setLangMenuOpen] = useState(false);
  const [manualCollapseCount, setManualCollapseCount] = useState(0);
  const leaveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const lastNotifiedRef = useRef(false);

  const effectiveCollapseSignal = collapsePopoversTick + manualCollapseCount;
  const activeSkillMeta = findSkill(settings.activeSkill);
  const primaryRoute = settings.routes.find((r) => r.enabled) ?? settings.routes[0];
  const engineLabel = primaryRoute ? getProviderLabel(primaryRoute.provider) : 'ai';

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
    if (skillMenuOpen || langMenuOpen) {
      setManualCollapseCount((c) => c + 1);
      setSkillMenuOpen(false);
      setLangMenuOpen(false);
      notifyPopover(false);
    }
  };

  const scheduleLeaveCollapse = () => {
    if (!skillMenuOpen && !langMenuOpen) return;
    cancelLeave();
    leaveTimerRef.current = setTimeout(collapseAllMenus, 150);
  };

  const handleSkillOpen = useCallback(
    (open: boolean) => {
      cancelLeave();
      setSkillMenuOpen(open);
      notifyPopover(open || langMenuOpen);
    },
    [langMenuOpen, notifyPopover]
  );

  const handleLangOpen = useCallback(
    (open: boolean) => {
      cancelLeave();
      setLangMenuOpen(open);
      notifyPopover(open || skillMenuOpen);
    },
    [notifyPopover, skillMenuOpen]
  );

  const nextAudioMode = () => {
    const order: AudioSourceMode[] = ['dual', 'loopback', 'mic'];
    const idx = order.indexOf(settings.audioSourceMode);
    onCycleAudioMode(order[(idx + 1) % order.length]);
  };

  const surfaceStyle = settings.stealth.opaqueMode
    ? undefined
    : {
        background: `rgba(0, 0, 0, ${Math.max(0.45, Math.min(0.98, settings.stealth.opacity)).toFixed(2)})`,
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
          'hud-surface flex h-[44px] w-full items-center justify-between gap-2 rounded-full px-3 text-[#e7e9ea] select-none cursor-grab active:cursor-grabbing transition-shadow',
          settings.stealth.opaqueMode && 'opaque-mode',
          fileDragActive && 'ring-2 ring-[#1d9bf0]'
        )}
        style={surfaceStyle}
      >
        {/* Drag handle + status dot + active engine pill */}
        <div
          className="flex items-center gap-2 pl-1 pr-1 shrink-0"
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
          <Badge
            variant="outline"
            size="sm"
            className="hidden sm:inline-flex rounded-full border-[#2f3336] bg-[#16181c] px-2 font-mono text-[10px] text-[#b4b9bd] pointer-events-none"
          >
            {engineLabel}
          </Badge>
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
            title="Audio channel mode: Dual / Loopback / Mic"
          >
            {settings.audioSourceMode === 'dual'
              ? 'DUAL'
              : settings.audioSourceMode === 'loopback'
                ? 'SYS'
                : 'MIC'}
          </button>
        </div>

        <div className="h-4 w-px bg-[#2f3336] shrink-0" />

        {/* Skill & Language Selectors */}
        <div className="flex items-center gap-0.5">
          <HudSelect
            value={settings.activeSkill}
            collapseSignal={effectiveCollapseSignal}
            options={BUILTIN_SKILLS.map((s) => ({
              id: s.id,
              label: s.name,
              shortLabel: s.shortLabel,
              description: s.description,
            }))}
            onSelect={onSelectSkill}
            onOpenChange={handleSkillOpen}
          />

          {activeSkillMeta.requiresCodeLanguage !== false && (
            <HudSelect
              value={settings.codingLanguage}
              align="right"
              collapseSignal={effectiveCollapseSignal}
              options={CODING_LANGUAGES.map((l) => ({
                id: l.id,
                label: l.label,
                shortLabel: l.shortLabel,
              }))}
              onSelect={onSelectLanguage}
              onOpenChange={handleLangOpen}
            />
          )}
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
            title="Settings & API Keys (Ctrl+,)"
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
            title="Hide OpenCluely (Ctrl+Shift+V · Panic clear Ctrl+Alt+Q)"
          >
            <EyeOff className="size-4" />
          </button>
        </div>
      </div>
    </div>
  );
}
