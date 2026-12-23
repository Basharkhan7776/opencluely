import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { AnchoredToastProvider, ToastProvider } from '@/components/ui/toast';
import { TooltipProvider } from '@/components/ui/tooltip';
import { clonePlain } from '@/lib/clone';
import { createHudClient, defaultSettings } from '@/stores/appClient';
import { copyTextSafely, toastStore } from '@/stores/toast';
import { AnswerDeck } from '@/windows/AnswerDeck';
import { CommandPill } from '@/windows/CommandPill';
import { Onboarding } from '@/windows/Onboarding';
import { SettingsDrawer } from '@/windows/SettingsDrawer';
import { SnipperOverlay } from '@/windows/SnipperOverlay';
import { ToastOverlay } from '@/windows/ToastOverlay';
import type {
  AnswerEntry,
  AppSettings,
  CandidateProfile,
  CaptureRect,
  ChatSession,
  GitHubRepoStats,
  HarnessInfo,
  HudWindowLabel,
  LlmProviderId,
  LogEntry,
  ModelDownloadProgress,
  MonitorInfo,
  PersonMdPayload,
  StealthStatus,
  StreamDelta,
  TranscriptLine,
  TyperStatusPayload,
  WhisperModelId,
  WhisperModelSpec,
} from '@/lib/types';

function resolveSurface(): HudWindowLabel {
  try {
    const label = getCurrentWindow().label;
    if (
      label === 'answer' ||
      label === 'snipper' ||
      label === 'settings' ||
      label === 'onboarding' ||
      label === 'toast'
    ) {
      return label;
    }
  } catch {
    const hash = window.location.hash.replace('#', '');
    if (
      hash === 'answer' ||
      hash === 'snipper' ||
      hash === 'settings' ||
      hash === 'onboarding' ||
      hash === 'toast'
    ) {
      return hash;
    }
  }
  return 'pill';
}

export function App() {
  const surface = useMemo(() => resolveSurface(), []);
  const hud = useMemo(() => createHudClient(), []);

  const [settings, setSettings] = useState<AppSettings>(() =>
    clonePlain(defaultSettings)
  );
  const [stealth, setStealth] = useState<StealthStatus>({
    captureExcluded: false,
    nonActivating: true,
    layeredStripped: true,
    summary: 'Initializing overlay...',
  });
  const [harnesses, setHarnesses] = useState<HarnessInfo[]>([]);
  const [apiKeysConfigured, setApiKeysConfigured] = useState<Record<string, boolean>>({});
  const [whisperModels, setWhisperModels] = useState<WhisperModelSpec[]>([]);
  const [downloadProgress, setDownloadProgress] = useState<ModelDownloadProgress | null>(null);
  const [appLogs, setAppLogs] = useState<LogEntry[]>([]);
  const [profile, setProfile] = useState<CandidateProfile>({
    resumeSummary: '',
    targetRole: '',
    jobDescription: '',
  });
  const [personMd, setPersonMd] = useState<PersonMdPayload | null>(null);
  const [monitors, setMonitors] = useState<MonitorInfo[]>([]);
  const [pillModels, setPillModels] = useState<Record<string, string[]>>({});
  const [loadingPillModelProvider, setLoadingPillModelProvider] = useState<string | null>(null);
  const requestedModelsRef = useRef<Set<string>>(new Set());
  const [listening, setListening] = useState(false);
  const [answerOpen, setAnswerOpen] = useState(false);
  const [chatSessions, setChatSessions] = useState<ChatSession[]>([
    {
      id: 'default-chat',
      title: 'Chat 1',
      createdAt: Date.now(),
      updatedAt: Date.now(),
      entries: [],
    },
  ]);
  const [activeChatId, setActiveChatId] = useState('default-chat');
  const [activeIndex, setActiveIndex] = useState(0);
  const [onboardingResetTick, setOnboardingResetTick] = useState(0);
  const [snipperOpenTick, setSnipperOpenTick] = useState(0);
  const [githubStats, setGithubStats] = useState<GitHubRepoStats | null>(null);
  const [liveTranscript, setLiveTranscript] = useState<TranscriptLine | null>(null);
  const [fileDragActive, setFileDragActive] = useState(false);
  const [collapsePopoversTick, setCollapsePopoversTick] = useState(0);
  const [globalSettingsHotkeyRegistered, setGlobalSettingsHotkeyRegistered] = useState(false);
  const [typerStatus, setTyperStatus] = useState<TyperStatusPayload>({
    state: 'idle',
    typedChars: 0,
    totalChars: 0,
  });

  const activeChatIdRef = useRef(activeChatId);
  activeChatIdRef.current = activeChatId;
  const listeningRef = useRef(listening);
  listeningRef.current = listening;
  const profileRef = useRef(profile);
  profileRef.current = profile;

  const activeSession =
    chatSessions.find((s) => s.id === activeChatId) ?? chatSessions[0] ?? null;
  const entries = activeSession?.entries ?? [];

  const reportError = useCallback(
    (source: string, err: unknown, title?: string) => {
      const msg = err instanceof Error ? err.message : String(err);
      const showsToastsLocally =
        surface === 'toast' ||
        surface === 'answer' ||
        surface === 'settings' ||
        surface === 'onboarding';
      if (showsToastsLocally) {
        toastStore.error(source, msg, title);
      }
      void hud.logFrontendEvent('ERROR', surface, `${source}: ${msg}`).catch(() => {});
      void hud
        .pushToast(
          {
            id: `${source}:${msg.slice(0, 48)}`,
            level: 'error',
            source,
            title: title ?? 'Something went wrong',
            detail: msg,
            timestampMs: Date.now(),
          },
          surface
        )
        .catch(() => {});
    },
    [hud, surface]
  );

  const refreshHarnesses = useCallback(async () => {
    const list = await hud.detectLocalHarnesses();
    setHarnesses(list);
  }, [hud]);

  const applyDelta = useCallback((delta: StreamDelta) => {
    const targetSessionId = delta.sessionId || activeChatIdRef.current;
    setChatSessions((prev) =>
      prev.map((session) => {
        if (session.id !== targetSessionId) return session;
        const idx = session.entries.findIndex((e) => e.id === delta.requestId);
        if (idx === -1) return session;
        const target = session.entries[idx];
        const next = { ...target };
        if (delta.kind === 'start') {
          next.provider = delta.provider;
          next.model = delta.model;
          next.streaming = true;
        } else if (delta.kind === 'status' && delta.status) {
          next.status = delta.status;
          next.streaming = true;
        } else if (delta.kind === 'sources' && delta.sources) {
          const existing = next.sources ?? [];
          const merged = [...existing];
          for (const src of delta.sources) {
            if (!merged.some((m) => m.url === src.url)) merged.push(src);
          }
          next.sources = merged;
          if (delta.researchMs !== undefined) next.researchMs = delta.researchMs;
        } else if (delta.kind === 'chunk' && delta.text) {
          next.content += delta.text;
          next.status = undefined;
          next.latencyMs = delta.latencyMs ?? next.latencyMs;
        } else if (delta.kind === 'done') {
          next.streaming = false;
          next.status = undefined;
          next.latencyMs = delta.latencyMs ?? next.latencyMs;
        } else if (delta.kind === 'error') {
          next.streaming = false;
          next.status = undefined;
          next.error = delta.error ?? 'Unknown AI error';
        }
        return {
          ...session,
          entries: session.entries.map((item, i) => (i === idx ? next : item)),
        };
      })
    );
  }, []);

  const toggleMicListening = useCallback(async () => {
    const next = !listeningRef.current;
    setListening(next);
    try {
      if (next) await hud.startListening();
      else await hud.stopListening();
    } catch (err) {
      setListening(false);
      reportError('audio', err, 'Voice capture error');
    }
  }, [hud, reportError]);

  const handleDroppedFiles = useCallback(
    async (paths: string[]) => {
      const firstPath = paths[0];
      if (!firstPath) return;
      try {
        if (surface === 'settings') {
          const text = await hud.readDroppedText(firstPath);
          const nextProfile: CandidateProfile = {
            ...profileRef.current,
            resumeSummary: text.trim(),
          };
          setProfile(nextProfile);
          await hud.saveCandidateProfile(nextProfile);
          const fileName = firstPath.split(/[/\\]/).pop() ?? 'file';
          toastStore.success('drop', `Loaded resume from ${fileName}`);
        } else if (surface === 'pill' || surface === 'answer') {
          await hud.solveDroppedFile(firstPath);
        }
      } catch (err) {
        reportError('drop', err, 'Dropped file error');
      }
    },
    [hud, reportError, surface]
  );

  const handleRequestPillModels = useCallback(
    (provider: LlmProviderId) => {
      if (requestedModelsRef.current.has(provider)) return;
      if (!['agy', 'opencode', 'grok_cli'].includes(provider)) return;
      requestedModelsRef.current.add(provider);
      setLoadingPillModelProvider(provider);
      void hud
        .listHarnessModels(provider)
        .then((list) => {
          if (list.length > 0) {
            setPillModels((prev) => ({ ...prev, [provider]: list }));
          }
        })
        .catch(() => {
          requestedModelsRef.current.delete(provider);
        })
        .finally(() => {
          setLoadingPillModelProvider((cur) => (cur === provider ? null : cur));
        });
    },
    [hud]
  );

  const saveSettings = useCallback(
    async (next: AppSettings) => {
      setSettings(next);
      try {
        const st = await hud.updateSettings(next);
        setStealth(st);
      } catch (err) {
        reportError('settings', err, 'Failed saving settings');
      }
    },
    [hud, reportError]
  );

  const handleSelectPillProvider = useCallback(
    (provider: LlmProviderId) => {
      const next = clonePlain(settings);
      const existingIdx = next.routes.findIndex((r) => r.provider === provider);
      if (existingIdx !== -1) {
        const [picked] = next.routes.splice(existingIdx, 1);
        picked.enabled = true;
        next.routes.unshift(picked);
      } else {
        next.routes.unshift({ provider, model: '', enabled: true });
      }
      void saveSettings(next);
      handleRequestPillModels(provider);
    },
    [handleRequestPillModels, saveSettings, settings]
  );

  const handleSelectPillModel = useCallback(
    (model: string) => {
      const next = clonePlain(settings);
      const primaryIdx = next.routes.findIndex((r) => r.enabled);
      const targetIdx = primaryIdx === -1 ? 0 : primaryIdx;
      if (next.routes[targetIdx]) {
        next.routes[targetIdx].model = model;
        void saveSettings(next);
      }
    },
    [saveSettings, settings]
  );

  const handleToastEmptyChange = useCallback(
    (isEmpty: boolean) => {
      void hud.setToastWindowVisible(!isEmpty).catch(() => {});
    },
    [hud]
  );

  const handleCopy = useCallback(async (text: string) => {
    await copyTextSafely(text);
  }, []);

  const handleDownloadWhisper = useCallback(
    async (modelId: WhisperModelId) => {
      setDownloadProgress({
        modelId,
        downloadedBytes: 0,
        percent: 0,
        done: false,
        status: 'downloading',
      });
      try {
        await hud.downloadWhisperModel(modelId, (prog) => {
          setDownloadProgress(prog);
        });
        const models = await hud.listWhisperModels();
        setWhisperModels(models);
        toastStore.success('whisper', `Downloaded ${modelId}`);
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        const cancelled = msg.toLowerCase().includes('cancel');
        setDownloadProgress({
          modelId,
          downloadedBytes: 0,
          percent: 0,
          done: true,
          status: cancelled ? 'cancelled' : 'error',
          error: cancelled ? null : msg,
        });
        if (!cancelled) {
          reportError('whisper', err, `Download failed (${modelId})`);
        }
      }
    },
    [hud, reportError]
  );

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.isComposing) return;
      if (
        e.altKey &&
        !e.ctrlKey &&
        !e.metaKey &&
        !e.shiftKey &&
        e.key.toLowerCase() === 'h'
      ) {
        e.preventDefault();
        void hud.toggleVisibility().catch((err) => reportError('window', err));
        return;
      }
      if (
        !globalSettingsHotkeyRegistered &&
        (e.ctrlKey || e.metaKey) &&
        !e.altKey &&
        !e.shiftKey &&
        e.key === ','
      ) {
        e.preventDefault();
        void hud.toggleSettings().catch((err) => reportError('window', err));
        return;
      }
      if (
        surface === 'settings' &&
        e.key === 'Escape' &&
        !(e.target instanceof HTMLSelectElement)
      ) {
        e.preventDefault();
        void hud.toggleSettings(false).catch(() => {});
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [globalSettingsHotkeyRegistered, hud, reportError, surface]);

  useEffect(() => {
    if (surface !== 'pill' || !settings.liveWatchEnabled) return;
    const ms = Math.max(1200, settings.liveWatchIntervalMs || 2500);
    const id = setInterval(() => {
      void hud.captureAndSolve(undefined, undefined, true).catch(() => {});
    }, ms);
    return () => clearInterval(id);
  }, [hud, settings.liveWatchEnabled, settings.liveWatchIntervalMs, surface]);

  useEffect(() => {
    if (
      surface !== 'pill' ||
      !settings.autoHideOnIdleSecs ||
      settings.autoHideOnIdleSecs <= 0 ||
      listening ||
      answerOpen
    ) {
      return;
    }
    let timer: ReturnType<typeof setTimeout>;
    const reset = () => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        void hud.toggleVisibility().catch(() => {});
      }, settings.autoHideOnIdleSecs * 1000);
    };
    reset();
    window.addEventListener('pointermove', reset, { passive: true });
    window.addEventListener('keydown', reset);
    return () => {
      clearTimeout(timer);
      window.removeEventListener('pointermove', reset);
      window.removeEventListener('keydown', reset);
    };
  }, [answerOpen, hud, listening, settings.autoHideOnIdleSecs, surface]);

  useEffect(() => {
    let cancelled = false;

    void (async () => {
      try {
        const boot = await hud.bootstrap();
        if (cancelled) return;
        setSettings(boot.settings);
        setStealth(boot.stealth);
        setAnswerOpen(boot.visibility.answerOpen);
        setApiKeysConfigured(boot.apiKeysConfigured);
        if (boot.chats && boot.chats.length > 0) {
          setChatSessions(boot.chats);
          setActiveChatId(boot.activeChatId || boot.chats[0].id);
        }
        const registered = await hud.isSettingsShortcutRegistered();
        if (cancelled) return;
        setGlobalSettingsHotkeyRegistered(registered);

        void hud
          .getCachedHarnessModels()
          .then((cached) => {
            if (!cancelled && Object.keys(cached).length > 0) {
              setPillModels((prev) => ({ ...prev, ...cached }));
            }
          })
          .catch(() => {});

        if (surface === 'pill') {
          const primary =
            boot.settings.routes.find((r) => r.enabled) ?? boot.settings.routes[0];
          if (primary && ['agy', 'opencode', 'grok_cli'].includes(primary.provider)) {
            void hud
              .listHarnessModels(primary.provider)
              .then((list) => {
                if (!cancelled && list.length > 0) {
                  requestedModelsRef.current.add(primary.provider);
                  setPillModels((prev) => ({ ...prev, [primary.provider]: list }));
                }
              })
              .catch(() => {});
          }
        }

        if (surface === 'settings' || surface === 'onboarding') {
          void hud
            .detectLocalHarnesses()
            .then((list) => {
              if (!cancelled) setHarnesses(list);
            })
            .catch(() => {});
          void hud
            .getGitHubStats()
            .then((stats) => {
              if (!cancelled) setGithubStats(stats);
            })
            .catch(() => {});
        }
        if (surface === 'settings') {
          void hud
            .listWhisperModels()
            .then((models) => {
              if (!cancelled) setWhisperModels(models);
            })
            .catch(() => {});
          void hud
            .getCandidateProfile()
            .then((loaded) => {
              if (!cancelled) setProfile(loaded);
            })
            .catch(() => {});
          void hud
            .getPersonMd()
            .then((loaded) => {
              if (!cancelled) setPersonMd(loaded);
            })
            .catch(() => {});
          void hud
            .listMonitors()
            .then((list) => {
              if (!cancelled) setMonitors(list);
            })
            .catch(() => {});
          void hud
            .getAppLogs()
            .then((entries) => {
              if (!cancelled) setAppLogs(entries);
            })
            .catch(() => {});
        }
      } catch {
        // Pure browser preview fallback
      }
    })();

    const onWindowError = (e: ErrorEvent) => {
      reportError(`ui:${surface}`, e.message, 'Frontend runtime error');
    };
    const onUnhandledRejection = (e: PromiseRejectionEvent) => {
      reportError(`ui:${surface}`, e.reason, 'Unhandled promise rejection');
    };
    window.addEventListener('error', onWindowError);
    window.addEventListener('unhandledrejection', onUnhandledRejection);

    const unlistenPromise = Promise.all([
      hud.onSettingsUpdated(setSettings),
      hud.onStealthChanged(setStealth),
      hud.onKeysUpdated(setApiKeysConfigured),
      hud.onListeningChanged(setListening),
      hud.onAudioError((msg) => {
        reportError('audio', msg, 'Audio stream error');
      }),
      hud.onToast((payload) => {
        if (
          surface === 'toast' ||
          surface === 'answer' ||
          surface === 'settings' ||
          surface === 'onboarding'
        ) {
          toastStore.upsert(payload);
        }
      }),
      hud.onVisibilityChanged((snap) => setAnswerOpen(snap.answerOpen)),
      hud.onSnipperOpened(() => setSnipperOpenTick((t) => t + 1)),
      hud.onHistoryCleared(() => setActiveIndex(0)),
      hud.onChatsUpdated((payload) => {
        if (payload.sessions.length > 0) {
          setChatSessions(payload.sessions);
          const nextActive = payload.activeSessionId || payload.sessions[0].id;
          setActiveChatId(nextActive);
          const active = payload.sessions.find((s) => s.id === nextActive);
          setActiveIndex(Math.max(0, (active?.entries.length ?? 1) - 1));
        }
      }),
      hud.onOnboardingReset(() => setOnboardingResetTick((t) => t + 1)),
      hud.onAnswerInit((init) => {
        const targetId = init.sessionId || activeChatIdRef.current;
        setChatSessions((prev) =>
          prev.map((session) => {
            if (session.id !== targetId) return session;
            const existingIdx = session.entries.findIndex(
              (e) => e.id === init.requestId
            );
            if (existingIdx !== -1) {
              setActiveIndex(existingIdx);
              return {
                ...session,
                entries: session.entries.map((item, i) =>
                  i === existingIdx
                    ? {
                        ...item,
                        prompt: init.prompt || item.prompt,
                        source: init.source,
                        skillId: init.skillId,
                        ocrElapsedMs: init.ocrElapsedMs ?? item.ocrElapsedMs,
                        streaming: true,
                      }
                    : item
                ),
              };
            }
            const entry: AnswerEntry = {
              id: init.requestId,
              prompt: init.prompt,
              source: init.source,
              skillId: init.skillId,
              ocrElapsedMs: init.ocrElapsedMs,
              content: '',
              streaming: true,
              createdAt: Date.now(),
            };
            const nextEntries = [...session.entries, entry];
            setActiveIndex(nextEntries.length - 1);
            return { ...session, entries: nextEntries };
          })
        );
        setAnswerOpen(true);
      }),
      hud.onAnswerDelta(applyDelta),
      hud.onTranscriptLine(setLiveTranscript),
      hud.onShortcutSnap(() => {
        if (surface === 'pill') {
          void hud
            .captureAndSolve(undefined, undefined, false)
            .catch((err) => reportError('capture', err, 'Screen snap failed'));
        }
      }),
      hud.onShortcutMic(() => {
        if (surface === 'pill') {
          void toggleMicListening();
        }
      }),
      hud.onPanicWipe(() => {
        setLiveTranscript(null);
        setListening(false);
        setAnswerOpen(false);
        setActiveIndex(0);
        toastStore.clear();
      }),
      hud.onCollapsePopovers(() => setCollapsePopoversTick((t) => t + 1)),
      hud.onTyperState((payload) => {
        if (payload.state === 'done' || payload.state === 'cancelled') {
          setTyperStatus({ state: 'idle', typedChars: 0, totalChars: 0 });
        } else {
          setTyperStatus((prev) => ({
            state: payload.state,
            typedChars: payload.typedChars || prev.typedChars,
            totalChars: payload.totalChars || prev.totalChars,
          }));
        }
      }),
      hud.onHarnessModelsUpdated(({ provider, models }) => {
        if (models.length > 0) {
          requestedModelsRef.current.add(provider);
          setPillModels((prev) => ({ ...prev, [provider]: models }));
        }
      }),
      hud
        .onDragDrop((payload) => {
          if (payload.type === 'enter' || payload.type === 'over') {
            setFileDragActive(true);
          } else if (payload.type === 'leave') {
            setFileDragActive(false);
          } else if (payload.type === 'drop') {
            setFileDragActive(false);
            void handleDroppedFiles(payload.paths);
          }
        })
        .catch(() => () => {}),
    ]);

    let unlistenFns: (() => void)[] = [];
    void unlistenPromise.then((fns) => {
      if (cancelled) {
        fns.forEach((u) => u());
      } else {
        unlistenFns = fns;
      }
    });

    return () => {
      cancelled = true;
      window.removeEventListener('error', onWindowError);
      window.removeEventListener('unhandledrejection', onUnhandledRejection);
      unlistenFns.forEach((u) => u());
    };
  }, [applyDelta, handleDroppedFiles, hud, reportError, surface, toggleMicListening]);

  const handleRegionSnip = async (rect: CaptureRect) => {
    await hud.closeSnipper().catch(() => {});
    await new Promise((resolve) => setTimeout(resolve, 90));
    try {
      await hud.captureAndSolve(rect, undefined, false);
    } catch (err) {
      reportError('snipper', err, 'Region snip capture failed');
    }
  };

  let content: React.ReactElement;
  if (surface === 'toast') {
    content = (
      <ToastOverlay
        onOpenSettings={() =>
          void hud.toggleSettings(true).catch((err) => reportError('window', err))
        }
        onEmptyChange={handleToastEmptyChange}
      />
    );
  } else if (surface === 'pill') {
    content = (
      <CommandPill
        settings={settings}
        stealth={stealth}
        listening={listening}
        answerOpen={answerOpen}
        fileDragActive={fileDragActive}
        collapsePopoversTick={collapsePopoversTick}
        providerModels={pillModels}
        modelsLoading={loadingPillModelProvider === ((settings.routes.find((r) => r.enabled) ?? settings.routes[0])?.provider)}
        onSnap={() =>
          void hud
            .captureAndSolve(undefined, undefined, false)
            .catch((err) => reportError('capture', err, 'Screen snap failed'))
        }
        onSnip={() =>
          void hud
            .openSnipper()
            .catch((err) => reportError('snipper', err, 'Failed opening snipper'))
        }
        onToggleMic={() => void toggleMicListening()}
        onCycleAudioMode={(mode) =>
          void saveSettings({ ...settings, audioSourceMode: mode })
        }
        onSelectProvider={handleSelectPillProvider}
        onSelectModel={handleSelectPillModel}
        onRequestProviderModels={handleRequestPillModels}
        onToggleAnswer={() => {
          const next = !answerOpen;
          setAnswerOpen(next);
          void (next ? hud.openAnswerDeck() : hud.closeAnswerDeck()).catch((err) =>
            reportError('window', err, 'Failed toggling answer window')
          );
        }}
        onToggleClickThrough={() =>
          void hud
            .toggleClickThrough()
            .catch((err) => reportError('stealth', err, 'Click-through error'))
        }
        onOpenSettings={() =>
          void hud
            .toggleSettings()
            .catch((err) => reportError('window', err, 'Failed opening settings'))
        }
        onHideAll={() =>
          void hud
            .toggleVisibility()
            .catch((err) => reportError('window', err, 'Failed toggling visibility'))
        }
        onPopoverStateChange={(open) =>
          void hud.setPillPopover(open).catch(() => {})
        }
      />
    );
  } else if (surface === 'answer') {
    content = (
      <AnswerDeck
        settings={settings}
        sessions={chatSessions}
        activeSessionId={activeChatId}
        entries={entries}
        activeIndex={activeIndex}
        liveTranscript={liveTranscript}
        listening={listening}
        typerStatus={typerStatus}
        fileDragActive={fileDragActive}
        onSelectSession={(sessionId) => {
          setActiveChatId(sessionId);
          const target = chatSessions.find((s) => s.id === sessionId);
          setActiveIndex(Math.max(0, (target?.entries.length ?? 1) - 1));
          void hud
            .selectChatSession(sessionId)
            .catch((err) => reportError('chats', err));
        }}
        onCreateSession={() =>
          void hud.createChatSession().catch((err) => reportError('chats', err))
        }
        onDeleteSession={(sessionId) =>
          void hud
            .deleteChatSession(sessionId)
            .catch((err) => reportError('chats', err))
        }
        onChangeIndex={setActiveIndex}
        onSubmitFollowUp={(prompt) =>
          void hud
            .askAiPrompt(prompt, 'chat')
            .catch((err) => reportError('ai:router', err, 'Prompt failed'))
        }
        onSolveTranscript={(text) =>
          void hud
            .askAiPrompt(text, 'voice')
            .catch((err) => reportError('ai:router', err, 'Voice prompt failed'))
        }
        onCancelStreaming={() => void hud.cancelActiveInference().catch(() => {})}
        onToggleMic={() => void toggleMicListening()}
        onOpenSettings={() =>
          void hud
            .toggleSettings(true)
            .catch((err) => reportError('window', err))
        }
        onOpenUrl={(url) =>
          void hud
            .openExternalUrl(url)
            .catch((err) => reportError('browser', err))
        }
        onCopyText={(t) => void handleCopy(t)}
        onAutoTypeText={(code) =>
          void hud.autoTypeText(code).catch((err) => {
            const msg = err instanceof Error ? err.message : String(err);
            if (!msg.includes('copied to clipboard')) {
              reportError('typer', err, 'Auto-type failed');
            }
          })
        }
        onPauseAutoType={() => void hud.pauseAutoType().catch(() => {})}
        onResumeAutoType={() => void hud.resumeAutoType().catch(() => {})}
        onStopAutoType={() => void hud.cancelAutoType().catch(() => {})}
        onClearHistory={() =>
          void hud.createChatSession().catch((err) => reportError('chats', err))
        }
        onClose={() => {
          setAnswerOpen(false);
          void hud.closeAnswerDeck().catch(() => {});
        }}
        onInputFocusChange={(focused) =>
          void hud.setFocusUnlock('answer', focused).catch(() => {})
        }
      />
    );
  } else if (surface === 'snipper') {
    content = (
      <SnipperOverlay
        openTick={snipperOpenTick}
        onConfirmRegion={(rect) => void handleRegionSnip(rect)}
        onCancel={() => void hud.closeSnipper().catch(() => {})}
      />
    );
  } else if (surface === 'settings') {
    content = (
      <SettingsDrawer
        settings={settings}
        stealth={stealth}
        harnesses={harnesses}
        apiKeysConfigured={apiKeysConfigured}
        whisperModels={whisperModels}
        downloadProgress={downloadProgress}
        profile={profile}
        personMd={personMd}
        monitors={monitors}
        githubStats={githubStats}
        logs={appLogs}
        fileDragActive={fileDragActive}
        onSave={(next) => void saveSettings(next)}
        onSaveKey={(provider, key) =>
          void hud
            .setProviderApiKey(provider, key)
            .then(setApiKeysConfigured)
            .catch((err) => reportError('secrets', err, 'Failed saving API key'))
        }
        onVerifyRoute={(provider, opts) =>
          hud.verifyProviderKey(
            provider,
            opts?.apiKey,
            opts?.baseUrl,
            opts?.command,
            opts?.cliArgs,
            opts?.harnessProtocol
          )
        }
        onRefreshHarnesses={refreshHarnesses}
        onListHarnessModels={(provider) => hud.listHarnessModels(provider)}
        onDownloadWhisper={(m) => void handleDownloadWhisper(m)}
        onPauseDownload={() => {
          setDownloadProgress((p) => (p ? { ...p, status: 'paused' } : p));
          void hud.pauseWhisperDownload().catch(() => {});
        }}
        onResumeDownload={() => {
          setDownloadProgress((p) => (p ? { ...p, status: 'downloading' } : p));
          void hud.resumeWhisperDownload().catch(() => {});
        }}
        onCancelDownload={() => void hud.cancelWhisperDownload().catch(() => {})}
        onRefreshLogs={() =>
          void hud.getAppLogs().then(setAppLogs).catch(() => {})
        }
        onClearLogs={() => {
          setAppLogs([]);
          void hud.clearAppLogs().catch(() => {});
        }}
        onCopyText={(t) => void handleCopy(t)}
        onOpenUrl={(url) =>
          void hud.openExternalUrl(url).catch((err) => reportError('browser', err))
        }
        onSaveProfile={(nextProfile) => {
          setProfile(nextProfile);
          void hud
            .saveCandidateProfile(nextProfile)
            .catch((err) => reportError('profile', err));
        }}
        onSavePersonMd={async (content) => {
          try {
            const saved = await hud.savePersonMd(content);
            setPersonMd(saved);
            return saved;
          } catch (err) {
            reportError('person.md', err, 'Failed saving person.md');
          }
        }}
        onOpenPersonMd={async () => {
          try {
            await hud.openPersonMdFile();
          } catch (err) {
            reportError('person.md', err, 'Failed opening person.md');
          }
        }}
        onSyncGithub={async (username) => {
          const res = await hud.syncPersonFromGithub(username);
          setPersonMd(res.person);
          return res;
        }}
        onPersonaBuilderTurn={async (mode, turns, rawInput) => {
          const res = await hud.personaBuilderTurn(mode, turns, rawInput);
          if (res.person) {
            setPersonMd(res.person);
          }
          return res;
        }}
        onMoveToMonitor={async (index) => {
          try {
            await hud.moveHudToMonitor(index);
            toastStore.success('monitor', `Moved HUD to Monitor ${index + 1}`);
          } catch (err) {
            reportError('monitor', err, 'Failed moving HUD to monitor');
          }
        }}
        onResetDefaults={() =>
          void hud
            .resetSettingsToDefaults()
            .then((boot) => {
              setSettings(boot.settings);
              setStealth(boot.stealth);
            })
            .catch((err) => reportError('settings', err))
        }
        onRestartOnboarding={() =>
          void hud.restartOnboarding().catch((err) => reportError('window', err))
        }
        onClose={() => void hud.toggleSettings(false).catch(() => {})}
        onQuit={() => void hud.quitApp().catch(() => {})}
      />
    );
  } else {
    content = (
      <Onboarding
        settings={settings}
        stealth={stealth}
        harnesses={harnesses}
        apiKeysConfigured={apiKeysConfigured}
        githubStats={githubStats}
        resetTick={onboardingResetTick}
        onSaveKey={(provider, key) =>
          void hud
            .setProviderApiKey(provider, key)
            .then(setApiKeysConfigured)
            .catch((err) => reportError('secrets', err, 'Failed saving API key'))
        }
        onVerifyRoute={(provider, opts) =>
          hud.verifyProviderKey(
            provider,
            opts?.apiKey,
            undefined,
            opts?.command,
            undefined,
            opts?.harnessProtocol
          )
        }
        onOpenUrl={(url) =>
          void hud.openExternalUrl(url).catch((err) => reportError('browser', err))
        }
        onFinish={(next) =>
          void hud
            .completeOnboarding(next)
            .catch((err) => reportError('onboarding', err))
        }
      />
    );
  }

  const uiOpacity =
    surface === 'snipper'
      ? 1
      : Math.max(0.15, Math.min(1, settings.stealth.opacity ?? 0.96));

  return (
    <TooltipProvider>
      <ToastProvider position="bottom-right">
        <AnchoredToastProvider>
          <div className="h-full w-full" style={{ opacity: uiOpacity }}>
            {content}
          </div>
        </AnchoredToastProvider>
      </ToastProvider>
    </TooltipProvider>
  );
}
export default App;
