import { useEffect, useMemo, useRef, useState } from 'react';
import {
  Check,
  ChevronLeft,
  ChevronRight,
  Clipboard,
  Code2,
  Copy,
  CornerDownLeft,
  ExternalLink,
  Globe,
  GripHorizontal,
  Keyboard,
  Mic,
  MicOff,
  PanelRightClose,
  PanelRightOpen,
  Pause,
  Play,
  Plus,
  Settings,
  Sparkles,
  Square,
  Trash2,
  X,
} from 'lucide-react';
import { ErrorToastStack } from '@/components/ErrorToastStack';
import { ShortcutTooltip } from '@/components/ShortcutTooltip';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Spinner } from '@/components/ui/spinner';
import { getProviderLabel, isHarnessProvider, shortcutFor } from '@/lib/catalog';
import { handleDragRegionMouseDown } from '@/lib/drag';
import { renderAssistantMarkdown } from '@/lib/markdown';
import { stripReasoningTags } from '@/lib/sanitizer';
import { cn } from '@/lib/utils';
import { copyTextSafely } from '@/stores/toast';
import type {
  AnswerEntry,
  AppSettings,
  ChatSession,
  LlmProviderId,
  TranscriptLine,
  TyperStatusPayload,
} from '@/lib/types';

interface AnswerDeckProps {
  settings: AppSettings;
  sessions?: ChatSession[];
  activeSessionId?: string;
  entries: AnswerEntry[];
  activeIndex: number;
  liveTranscript: TranscriptLine | null;
  listening?: boolean;
  typerStatus?: TyperStatusPayload;
  fileDragActive?: boolean;
  onSelectSession?: (sessionId: string) => void;
  onCreateSession?: () => void;
  onDeleteSession?: (sessionId: string) => void;
  onChangeIndex: (index: number) => void;
  onSubmitFollowUp: (prompt: string) => void;
  onSolveTranscript: (text: string) => void;
  onCancelStreaming?: () => void;
  onToggleMic?: () => void;
  onOpenSettings?: () => void;
  onOpenUrl?: (url: string) => void;
  onCopyText: (text: string) => void;
  onAutoTypeText: (text: string) => void;
  onPauseAutoType?: () => void;
  onResumeAutoType?: () => void;
  onStopAutoType?: () => void;
  onClearHistory: () => void;
  onClose: () => void;
  onInputFocusChange: (focused: boolean) => void;
}

export function AnswerDeck({
  settings,
  sessions = [],
  activeSessionId = '',
  entries,
  activeIndex,
  liveTranscript,
  listening = false,
  typerStatus = { state: 'idle', typedChars: 0, totalChars: 0 },
  fileDragActive = false,
  onSelectSession,
  onCreateSession,
  onDeleteSession,
  onChangeIndex,
  onSubmitFollowUp,
  onSolveTranscript,
  onCancelStreaming,
  onToggleMic,
  onOpenSettings,
  onOpenUrl,
  onCopyText,
  onAutoTypeText,
  onPauseAutoType,
  onResumeAutoType,
  onStopAutoType,
  onClearHistory,
  onClose,
  onInputFocusChange,
}: AnswerDeckProps) {
  const [followUp, setFollowUp] = useState('');
  const [copiedLatest, setCopiedLatest] = useState(false);
  const [sidebarCopied, setSidebarCopied] = useState(false);
  const [copiedErrId, setCopiedErrId] = useState<string | null>(null);
  const [showCodeSidebar, setShowCodeSidebar] = useState(true);
  const [selectedSnippetIndex, setSelectedSnippetIndex] = useState(0);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const lastDictatedIdRef = useRef('');
  const lastSnippetCountRef = useRef(0);

  const effectiveSessions = useMemo(
    () =>
      sessions.length > 0
        ? sessions
        : [
            {
              id: activeSessionId || 'default-chat',
              title: 'Chat 1',
              createdAt: 0,
              updatedAt: 0,
              entries,
            },
          ],
    [sessions, activeSessionId, entries]
  );

  const activeSessionIndex = Math.max(
    0,
    effectiveSessions.findIndex((s) => s.id === activeSessionId)
  );
  const activeChat = effectiveSessions[activeSessionIndex] ?? effectiveSessions[0];
  const latestEntry = entries[activeIndex] ?? entries[entries.length - 1] ?? null;
  const anyStreaming = entries.some((e) => e.streaming);

  const renderedEntries = useMemo(
    () =>
      entries.map((entry) => {
        const cleanedText = stripReasoningTags(entry.content);
        return {
          entry,
          cleanedText,
          rendered: renderAssistantMarkdown(cleanedText, {
            stripCodeBlocksToSidebar: showCodeSidebar,
          }),
        };
      }),
    [entries, showCodeSidebar]
  );

  const latestRendered = renderedEntries[renderedEntries.length - 1] ?? null;

  const allCodeSnippets = useMemo(() => {
    const out: {
      key: string;
      index: number;
      language: string;
      code: string;
      source: AnswerEntry['source'];
    }[] = [];
    renderedEntries.forEach((item) => {
      item.rendered.codeBlocks.forEach((block, bIdx) => {
        out.push({
          key: `${item.entry.id}-${bIdx}`,
          index: out.length,
          language: block.language || settings.codingLanguage || 'code',
          code: block.code,
          source: item.entry.source,
        });
      });
    });
    return out;
  }, [renderedEntries, settings.codingLanguage]);

  const activeSnippet =
    allCodeSnippets[selectedSnippetIndex] ??
    allCodeSnippets[allCodeSnippets.length - 1] ??
    null;

  useEffect(() => {
    const count = allCodeSnippets.length;
    if (count > lastSnippetCountRef.current) {
      setSelectedSnippetIndex(count - 1);
      setShowCodeSidebar(true);
    } else if (selectedSnippetIndex >= count && count > 0) {
      setSelectedSnippetIndex(count - 1);
    }
    lastSnippetCountRef.current = count;
  }, [allCodeSnippets.length, selectedSnippetIndex]);

  useEffect(() => {
    if (!liveTranscript || !liveTranscript.isFinal || liveTranscript.speaker !== 'you') {
      return;
    }
    if (liveTranscript.id === lastDictatedIdRef.current) return;
    lastDictatedIdRef.current = liveTranscript.id;
    const spoken = liveTranscript.text.trim();
    if (!spoken) return;
    setFollowUp((prev) => (prev.trim() ? `${prev.trim()} ${spoken}` : spoken));
  }, [liveTranscript]);

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [entries.length, latestEntry?.content.length]);

  const surfaceStyle = settings.stealth.opaqueMode
    ? undefined
    : {
        background: 'rgba(0, 0, 0, 0.86)',
      };

  const handleBodyClick = (event: React.MouseEvent<HTMLDivElement>) => {
    const btn = (event.target as HTMLElement | null)?.closest(
      'button[data-action]'
    ) as HTMLButtonElement | null;
    if (!btn) return;
    const action = btn.dataset.action;
    const idx = Number(btn.dataset.codeIndex ?? '-1');
    const turnAttr = btn.closest('[data-entry-idx]')?.getAttribute('data-entry-idx');
    const entryIdx =
      turnAttr !== null && turnAttr !== undefined
        ? Number(turnAttr)
        : renderedEntries.length - 1;
    const item = renderedEntries[entryIdx] ?? latestRendered;
    const block = item?.rendered.codeBlocks[idx];
    if (!block) return;

    if (action === 'copy-code') {
      onCopyText(block.code);
      btn.textContent = 'Copied';
      setTimeout(() => {
        btn.textContent = 'Copy';
      }, 1200);
    } else if (action === 'type-code') {
      onAutoTypeText(block.code);
    }
  };

  const handleCopyLatest = () => {
    const text = latestRendered?.cleanedText;
    if (!text) return;
    onCopyText(text);
    setCopiedLatest(true);
    setTimeout(() => setCopiedLatest(false), 1200);
  };

  const handleCopySidebarSnippet = () => {
    if (!activeSnippet) return;
    onCopyText(activeSnippet.code);
    setSidebarCopied(true);
    setTimeout(() => setSidebarCopied(false), 1200);
  };

  const handleCopyInlineError = async (id: string, errText: string) => {
    await copyTextSafely(`[OpenCluely Error] ${errText}`);
    setCopiedErrId(id);
    setTimeout(() => setCopiedErrId((cur) => (cur === id ? null : cur)), 1500);
  };

  const submitFollowUp = () => {
    const trimmed = followUp.trim();
    if (!trimmed) return;
    setFollowUp('');
    onSubmitFollowUp(trimmed);
  };

  const sourceBadgeLabel = (source: AnswerEntry['source']) => {
    if (source === 'snip') return 'Snip';
    if (source === 'screen') return 'Screen';
    if (source === 'voice') return 'Voice';
    return 'Chat';
  };

  const errorNeedsSettings = (err: string) =>
    /api key|all ai routes failed|401|403|not found|login|auth/i.test(err);

  return (
    <div className="h-full w-full p-2">
      <div
        className={cn(
          'hud-surface relative flex h-full w-full flex-col overflow-hidden rounded-2xl text-[#e7e9ea]',
          settings.stealth.opaqueMode && 'opaque-mode',
          fileDragActive && 'ring-2 ring-[#1d9bf0]'
        )}
        style={surfaceStyle}
      >
        {/* Spacious Header */}
        <div
          onMouseDown={(e) => handleDragRegionMouseDown(e.nativeEvent)}
          className="flex h-13 shrink-0 items-center justify-between gap-3 border-b border-[#2f3336] bg-black/80 px-5 select-none cursor-grab active:cursor-grabbing"
        >
          <div className="flex items-center gap-3 min-w-0">
            <GripHorizontal className="size-4 text-[#71767b] shrink-0 pointer-events-none" />
            <Sparkles className="size-4 text-[#1d9bf0] shrink-0 pointer-events-none" />

            <div className="flex items-center gap-1 rounded-full border border-[#2f3336] bg-[#16181c] px-1.5 py-0.5 shrink-0">
              <button
                type="button"
                disabled={activeSessionIndex <= 0}
                onClick={() => {
                  const prev = effectiveSessions[activeSessionIndex - 1];
                  if (prev) onSelectSession?.(prev.id);
                }}
                className="rounded-full p-1 text-[#e7e9ea] hover:bg-[#1d1f23] disabled:opacity-30 cursor-pointer"
                title="Previous saved chat"
              >
                <ChevronLeft className="size-3.5" />
              </button>
              <span
                className="max-w-[140px] truncate px-2 font-mono text-[11px] text-[#e7e9ea]"
                title={`${activeChat?.title ?? 'Chat'} (${activeSessionIndex + 1} of ${effectiveSessions.length})`}
              >
                {activeSessionIndex + 1}/{effectiveSessions.length} ·{' '}
                {activeChat?.title ?? 'Chat'}
              </span>
              <button
                type="button"
                disabled={activeSessionIndex >= effectiveSessions.length - 1}
                onClick={() => {
                  const next = effectiveSessions[activeSessionIndex + 1];
                  if (next) onSelectSession?.(next.id);
                }}
                className="rounded-full p-1 text-[#e7e9ea] hover:bg-[#1d1f23] disabled:opacity-30 cursor-pointer"
                title="Next saved chat"
              >
                <ChevronRight className="size-3.5" />
              </button>
            </div>

            {latestEntry && (
              <div className="hidden md:flex items-center gap-2 min-w-0 pointer-events-none">
                {latestEntry.provider && (
                  <Badge variant="outline" size="sm" className="font-mono border-[#2f3336] bg-[#16181c] text-[#b4b9bd]">
                    {getProviderLabel(latestEntry.provider)}
                    {isHarnessProvider(latestEntry.provider as LlmProviderId)
                      ? ' · local'
                      : ' · api'}
                  </Badge>
                )}
                <span className="truncate font-mono text-[11px] text-[#71767b]">
                  {latestEntry.model ?? 'Working...'}
                  {latestEntry.latencyMs ? ` · ${latestEntry.latencyMs}ms` : ''}
                  {latestEntry.ocrElapsedMs ? ` · ${latestEntry.ocrElapsedMs}ms read` : ''}
                </span>
              </div>
            )}
          </div>

          <div className="flex items-center gap-1.5 shrink-0">
            {anyStreaming && onCancelStreaming && (
              <ShortcutTooltip label="Stop generating" keys={shortcutFor('esc')}>
                <Button
                  variant="destructive-outline"
                  size="xs"
                  className="rounded-full"
                  onClick={onCancelStreaming}
                >
                  <Square className="size-3" />
                  <span>Stop</span>
                </Button>
              </ShortcutTooltip>
            )}

            {allCodeSnippets.length > 0 && (
              <ShortcutTooltip label="Toggle Code Sidebar">
                <Button
                  variant={showCodeSidebar ? 'secondary' : 'outline'}
                  size="xs"
                  className={cn(
                    'rounded-full border-[#2f3336]',
                    showCodeSidebar && 'bg-[#1d9bf0]/16 text-[#58b8f8] border-[#1d9bf0]/35'
                  )}
                  onClick={() => setShowCodeSidebar((v) => !v)}
                  title="Show/hide extracted code snippets sidebar"
                >
                  {showCodeSidebar ? (
                    <PanelRightClose className="size-3.5" />
                  ) : (
                    <PanelRightOpen className="size-3.5" />
                  )}
                  <span>Code ({allCodeSnippets.length})</span>
                </Button>
              </ShortcutTooltip>
            )}

            <ShortcutTooltip label="Copy latest answer">
              <Button
                variant="ghost"
                size="icon-sm"
                className="rounded-full"
                onClick={handleCopyLatest}
                disabled={!latestRendered?.cleanedText}
                title="Copy latest full answer"
              >
                {copiedLatest ? (
                  <Check className="size-3.5 text-[#00ba7c]" />
                ) : (
                  <Clipboard className="size-3.5" />
                )}
              </Button>
            </ShortcutTooltip>

            {typerStatus.state === 'typing' || typerStatus.state === 'paused' ? (
              <div className="flex items-center gap-1 rounded-full border border-[#1d9bf0]/35 bg-[#1d9bf0]/12 px-2 py-0.5">
                <span className="px-1 font-mono text-[10px] text-[#58b8f8]">
                  {typerStatus.state === 'paused'
                    ? 'Paused'
                    : `${typerStatus.typedChars}/${typerStatus.totalChars}`}
                </span>
                {typerStatus.state === 'paused' ? (
                  <button
                    type="button"
                    onClick={onResumeAutoType}
                    className="rounded-full p-1 text-[#00ba7c] hover:bg-[#1d1f23] cursor-pointer"
                    title="Resume auto-typing (Play)"
                  >
                    <Play className="size-3.5" />
                  </button>
                ) : (
                  <button
                    type="button"
                    onClick={onPauseAutoType}
                    className="rounded-full p-1 text-[#ffd400] hover:bg-[#1d1f23] cursor-pointer"
                    title="Pause auto-typing"
                  >
                    <Pause className="size-3.5" />
                  </button>
                )}
                <button
                  type="button"
                  onClick={onStopAutoType}
                  className="rounded-full p-1 text-[#f4212e] hover:bg-[#1d1f23] cursor-pointer"
                  title="End auto-typing (Esc)"
                >
                  <Square className="size-3" />
                </button>
              </div>
            ) : (
              activeSnippet && (
                <Button
                  variant="ghost"
                  size="icon-sm"
                  className="rounded-full text-[#1d9bf0]"
                  onClick={() => onAutoTypeText(activeSnippet.code)}
                  title="Auto-type selected code into your active editor (Esc stops)"
                >
                  <Keyboard className="size-4" />
                </Button>
              )
            )}

            <Button
              variant="default"
              size="xs"
              className="rounded-full px-3 font-semibold"
              onClick={() => {
                onChangeIndex(0);
                setSelectedSnippetIndex(0);
                if (onCreateSession) onCreateSession();
                else onClearHistory();
              }}
              title="Start a new saved chat"
            >
              <Plus className="size-3.5" />
              <span className="hidden sm:inline">New Chat</span>
            </Button>

            <Button
              variant="ghost"
              size="icon-sm"
              className="rounded-full text-[#71767b] hover:text-[#f4212e]"
              disabled={effectiveSessions.length <= 1 && entries.length === 0}
              onClick={() => {
                onChangeIndex(0);
                setSelectedSnippetIndex(0);
                if (onDeleteSession && activeChat) onDeleteSession(activeChat.id);
                else onClearHistory();
              }}
              title="Delete active chat"
            >
              <Trash2 className="size-3.5" />
            </Button>

            <Button
              variant="ghost"
              size="icon-sm"
              className="rounded-full text-[#71767b] hover:text-white"
              onClick={onClose}
              title="Hide Answer Box"
            >
              <X className="size-4" />
            </Button>
          </div>
        </div>

        {fileDragActive && (
          <div className="shrink-0 border-b border-[#1d9bf0]/40 bg-[#1d9bf0]/12 px-5 py-2 text-center text-xs font-medium text-[#58b8f8]">
            Drop image or text/code file to solve in this session
          </div>
        )}

        {(listening || liveTranscript) && (
          <div className="flex shrink-0 items-center justify-between gap-3 border-b border-[#202327] bg-[#0a0a0a] px-6 py-2.5 text-xs">
            <div className="flex items-center gap-2.5 min-w-0">
              <Badge
                variant="info"
                size="sm"
                className={cn('font-mono uppercase', listening && 'led-pulse')}
              >
                {liveTranscript
                  ? liveTranscript.speaker === 'you'
                    ? 'You'
                    : 'Speaker'
                  : `Mic · ${settings.audioSourceMode.toUpperCase()}`}
              </Badge>
              <span className="truncate text-[#e7e9ea]">
                {liveTranscript
                  ? liveTranscript.text
                  : 'Listening for speech... speak or play system audio.'}
              </span>
            </div>
            {liveTranscript?.isFinal && liveTranscript.text.trim() && (
              <Button
                variant="outline"
                size="xs"
                className="rounded-full border-[#1d9bf0]/40 text-[#58b8f8]"
                onClick={() => onSolveTranscript(liveTranscript.text)}
              >
                Answer
              </Button>
            )}
          </div>
        )}

        {/* Airy Split Workspace */}
        <div className="flex flex-1 min-h-0 overflow-hidden">
          <div
            ref={scrollRef}
            onClick={handleBodyClick}
            className="flex-1 min-w-0 overflow-y-auto hud-scroll px-7 py-6 space-y-6 select-text"
          >
            {renderedEntries.length === 0 ? (
              <div className="flex h-full flex-col items-center justify-center gap-3 text-center">
                <div className="flex size-12 items-center justify-center rounded-2xl border border-[#2f3336] bg-[#16181c]">
                  <Sparkles className="size-5 text-[#1d9bf0]" />
                </div>
                <p className="text-sm font-semibold text-white">
                  {activeChat?.title ?? 'Chat'} ready
                </p>
                <p className="max-w-md text-xs leading-relaxed text-[#71767b]">
                  Saved chats stay stored locally until deleted. Use{' '}
                  <span className="font-mono text-[#e7e9ea]">&lt; &gt;</span> to switch chats —
                  screen snaps, region snips, voice, dropped files, and follow-ups flow into the active chat.
                </p>
              </div>
            ) : (
              renderedEntries.map((item, idx) => (
                <article
                  key={item.entry.id}
                  data-entry-idx={idx}
                  className={cn(
                    'space-y-3',
                    idx > 0 && 'border-t border-[#202327] pt-6'
                  )}
                >
                  <div className="flex items-start gap-2.5">
                    <Badge
                      variant="outline"
                      size="sm"
                      className="mt-0.5 shrink-0 font-mono uppercase border-[#2f3336] bg-[#16181c] text-[#58b8f8]"
                    >
                      {sourceBadgeLabel(item.entry.source)}
                    </Badge>
                    {item.entry.prompt && (
                      <p className="line-clamp-2 border-l-2 border-[#2f3336] pl-3 text-xs leading-relaxed text-[#71767b]">
                        {item.entry.prompt}
                      </p>
                    )}
                  </div>

                  {item.entry.error ? (
                    <div className="space-y-3 rounded-2xl border border-[#f4212e]/40 bg-[#f4212e]/10 p-4 text-xs text-[#ffb4b8]">
                      <div className="font-mono leading-relaxed break-words select-text">
                        {item.entry.error}
                      </div>
                      <div className="flex items-center gap-2">
                        <Button
                          variant="outline"
                          size="xs"
                          className="rounded-full border-[#f4212e]/40 bg-black/50 text-[#e7e9ea]"
                          onClick={() =>
                            void handleCopyInlineError(item.entry.id, item.entry.error!)
                          }
                        >
                          {copiedErrId === item.entry.id ? (
                            <>
                              <Check className="size-3 text-[#00ba7c]" />
                              <span>Copied</span>
                            </>
                          ) : (
                            <>
                              <Copy className="size-3" />
                              <span>Copy Error</span>
                            </>
                          )}
                        </Button>
                        {onOpenSettings && errorNeedsSettings(item.entry.error) && (
                          <Button
                            variant="outline"
                            size="xs"
                            className="rounded-full border-[#2f3336] bg-[#16181c]"
                            onClick={onOpenSettings}
                          >
                            <Settings className="size-3" />
                            <span>Open Settings</span>
                          </Button>
                        )}
                      </div>
                    </div>
                  ) : item.entry.streaming && !item.cleanedText ? (
                    <div className="inline-flex items-center gap-2.5 rounded-2xl border border-[#2f3336] bg-[#16181c] px-4 py-3 text-xs text-[#e7e9ea]">
                      <Spinner className="size-3.5 text-[#1d9bf0]" />
                      <span>
                        {item.entry.status || 'Analyzing context & generating answer...'}
                      </span>
                    </div>
                  ) : (
                    <>
                      {item.rendered.html.trim() && (
                        <div
                          className="prose-hud"
                          dangerouslySetInnerHTML={{ __html: item.rendered.html }}
                        />
                      )}

                      {item.entry.sources && item.entry.sources.length > 0 && (
                        <div className="flex flex-wrap items-center gap-1.5 pt-1">
                          <span className="inline-flex items-center gap-1 pr-1 font-mono text-[10px] uppercase tracking-wider text-[#71767b]">
                            <Globe className="size-3" />
                            Sources
                          </span>
                          {item.entry.sources.slice(0, 6).map((src) => (
                            <button
                              key={`${item.entry.id}-${src.url}`}
                              type="button"
                              onClick={() => onOpenUrl?.(src.url)}
                              className="inline-flex max-w-[220px] items-center gap-1 rounded-full border border-[#2f3336] bg-[#16181c] px-2.5 py-0.5 font-mono text-[10px] text-[#58b8f8] hover:border-[#1d9bf0]/50 hover:bg-[#1d9bf0]/12 transition-colors cursor-pointer"
                              title={src.url}
                            >
                              <span className="truncate">{src.title}</span>
                              <ExternalLink className="size-2.5 shrink-0 opacity-75" />
                            </button>
                          ))}
                        </div>
                      )}

                      {showCodeSidebar && item.rendered.codeBlocks.length > 0 && (
                        <button
                          type="button"
                          onClick={() => {
                            const firstForTurn = allCodeSnippets.find(
                              (s) => s.key === `${item.entry.id}-0`
                            );
                            if (firstForTurn) setSelectedSnippetIndex(firstForTurn.index);
                          }}
                          className="inline-flex items-center gap-2 rounded-full border border-[#2f3336] bg-[#16181c] px-3.5 py-1.5 text-xs text-[#58b8f8] hover:border-[#1d9bf0]/50 hover:bg-[#1d9bf0]/10 transition-colors cursor-pointer"
                        >
                          <Code2 className="size-3.5" />
                          <span>
                            {item.rendered.codeBlocks.length === 1
                              ? `${item.rendered.codeBlocks[0].language} snippet shown in Code Sidebar →`
                              : `${item.rendered.codeBlocks.length} code snippets shown in Code Sidebar →`}
                          </span>
                        </button>
                      )}

                      {item.entry.streaming && (
                        <div className="inline-flex items-center gap-2 font-mono text-[11px] text-[#1d9bf0]">
                          <span className="size-1.5 rounded-full bg-[#1d9bf0] led-pulse" />
                          <span>streaming</span>
                        </div>
                      )}
                    </>
                  )}
                </article>
              ))
            )}
          </div>

          {showCodeSidebar && allCodeSnippets.length > 0 && activeSnippet && (
            <aside className="flex w-[340px] shrink-0 flex-col min-h-0 border-l border-[#2f3336] bg-[#0a0a0a]">
              <div className="flex shrink-0 items-center justify-between gap-2 border-b border-[#2f3336] px-4 py-3">
                <div className="inline-flex items-center gap-2 text-xs font-semibold text-white">
                  <Code2 className="size-4 text-[#1d9bf0]" />
                  <span>Code Sidebar</span>
                </div>
                <div className="flex items-center gap-1.5">
                  <Button
                    variant="default"
                    size="xs"
                    className="rounded-full px-3 font-semibold"
                    onClick={handleCopySidebarSnippet}
                    title="Copy snippet to clipboard"
                  >
                    {sidebarCopied ? 'Copied' : 'Copy'}
                  </Button>
                  <Button
                    variant="outline"
                    size="xs"
                    className="rounded-full border-[#1d9bf0]/40 bg-[#1d9bf0]/14 text-[#58b8f8] hover:bg-[#1d9bf0]/24"
                    onClick={() => onAutoTypeText(activeSnippet.code)}
                    title="Auto-type this snippet into your editor"
                  >
                    Type
                  </Button>
                </div>
              </div>

              {allCodeSnippets.length > 1 && (
                <div className="flex shrink-0 items-center gap-1.5 overflow-x-auto border-b border-[#202327] px-4 py-2.5">
                  {allCodeSnippets.map((snip) => (
                    <button
                      key={snip.key}
                      type="button"
                      onClick={() => setSelectedSnippetIndex(snip.index)}
                      className={cn(
                        'shrink-0 rounded-full border px-2.5 py-1 font-mono text-[10px] transition-colors cursor-pointer',
                        activeSnippet.index === snip.index
                          ? 'border-[#1d9bf0]/50 bg-[#1d9bf0]/16 text-[#58b8f8]'
                          : 'border-[#2f3336] bg-[#16181c] text-[#71767b] hover:text-[#e7e9ea]'
                      )}
                    >
                      #{snip.index + 1} · {snip.language}
                    </button>
                  ))}
                </div>
              )}

              <div className="flex-1 overflow-auto hud-scroll p-5 select-text">
                <div className="mb-3 font-mono text-[10px] uppercase tracking-wider text-[#71767b]">
                  {activeSnippet.language} · comment-free ready
                </div>
                <pre className="overflow-x-auto whitespace-pre font-mono text-xs leading-relaxed text-[#e7e9ea]">
                  <code>{activeSnippet.code}</code>
                </pre>
              </div>
            </aside>
          )}
        </div>

        {/* In-window Error Toasts overlay (top-right inside answer deck when open) */}
        <div className="pointer-events-none absolute right-5 top-16 z-40 w-[360px] max-w-[calc(100%-2.5rem)]">
          <ErrorToastStack onOpenSettings={onOpenSettings} />
        </div>

        {/* Spacious Composer Footer */}
        <div className="shrink-0 space-y-2.5 border-t border-[#2f3336] bg-black/90 px-6 py-4">
          <div className="flex items-center gap-2 rounded-full border border-[#2f3336] bg-[#16181c] px-3 py-1.5 focus-within:border-[#1d9bf0] transition-colors">
            <button
              type="button"
              onClick={() => onToggleMic?.()}
              className={cn(
                'rounded-full p-2 transition-colors cursor-pointer',
                listening
                  ? 'bg-[#1d9bf0]/20 text-[#1d9bf0] led-pulse'
                  : 'text-[#71767b] hover:bg-[#1d1f23] hover:text-[#e7e9ea]'
              )}
              title={listening ? 'Stop voice listening (Alt+R)' : 'Voice input into chat (Alt+R)'}
            >
              {listening ? <Mic className="size-4" /> : <MicOff className="size-4" />}
            </button>

            <input
              type="text"
              value={followUp}
              onChange={(e) => setFollowUp(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && !e.shiftKey) {
                  e.preventDefault();
                  submitFollowUp();
                }
              }}
              onFocus={() => onInputFocusChange(true)}
              onBlur={() => onInputFocusChange(false)}
              placeholder={
                listening
                  ? 'Listening... speak or type follow-up in this session...'
                  : 'Ask a follow-up in this session (text or mic)...'
              }
              className="flex-1 bg-transparent text-sm text-[#e7e9ea] placeholder:text-[#71767b] outline-none select-text"
            />

            <button
              type="button"
              onClick={submitFollowUp}
              disabled={!followUp.trim()}
              className="inline-flex size-8 items-center justify-center rounded-full bg-[#1d9bf0] text-white hover:bg-[#1a8cd8] disabled:opacity-35 transition-colors cursor-pointer"
              title="Send follow-up"
            >
              <CornerDownLeft className="size-4" />
            </button>
          </div>

          <div className="flex items-center justify-between px-2 text-[11px] text-[#71767b]">
            <div className="flex items-center gap-2 flex-wrap">
              <span className="inline-flex items-center gap-1 rounded-full border border-[#2f3336] bg-[#16181c] px-2 py-0.5 font-mono text-[10px] text-[#e7e9ea]">
                Auto
              </span>
              {latestEntry?.latencyMs !== undefined && (
                <span className="font-mono text-[10px] text-[#00ba7c]">
                  TTFB {latestEntry.latencyMs}ms
                </span>
              )}
              {latestEntry?.researchMs !== undefined && latestEntry.researchMs > 0 && (
                <span className="font-mono text-[10px] text-[#58b8f8]">
                  Research {latestEntry.researchMs}ms
                </span>
              )}
            </div>
            <span>Local-first · Private</span>
          </div>
        </div>
      </div>
    </div>
  );
}
