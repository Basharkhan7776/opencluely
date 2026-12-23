// @vitest-environment jsdom
import '@testing-library/jest-dom/vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { HudSelect } from '@/components/HudSelect';
import { clonePlain } from '@/lib/clone';
import type { AnswerEntry, HarnessInfo, StealthStatus } from '@/lib/types';
import { defaultSettings } from '@/stores/appClient';
import { toastStore } from '@/stores/toast';
import { AnswerDeck } from '@/windows/AnswerDeck';
import { CommandPill } from '@/windows/CommandPill';
import { Onboarding } from '@/windows/Onboarding';
import { SettingsDrawer } from '@/windows/SettingsDrawer';

vi.mock('@tauri-apps/plugin-clipboard-manager', () => ({
  writeText: vi.fn().mockRejectedValue(new Error('not in tauri')),
}));

const writeClipboard = vi.fn().mockResolvedValue(undefined);

const stealthOk: StealthStatus = {
  captureExcluded: false,
  nonActivating: true,
  layeredStripped: true,
  summary: 'Linux overlay ready (capture exclusion unavailable).',
};

const sampleHarnesses: HarnessInfo[] = [
  {
    id: 'agy',
    name: 'Antigravity (agy)',
    binary: 'agy',
    installed: true,
    resolvedPath: '/home/user/.local/bin/agy',
    version: '1.6.3',
    supportsAcp: true,
    supportsStreamJson: true,
    supportsImages: false,
    defaultProtocol: 'stream_json',
    hint: 'Local Antigravity CLI',
  },
  {
    id: 'claude_cli',
    name: 'Claude Code CLI',
    binary: 'claude',
    installed: false,
    resolvedPath: null,
    version: null,
    supportsAcp: false,
    supportsStreamJson: true,
    supportsImages: false,
    defaultProtocol: 'stream_json',
    hint: 'Anthropic Claude CLI',
  },
];

beforeEach(() => {
  toastStore.clear();
  writeClipboard.mockClear();
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: { writeText: writeClipboard },
  });
});

afterEach(() => {
  cleanup();
  toastStore.clear();
});

describe('HudSelect', () => {
  it('supports keyboard selection, Escape close, outside click close, and reopen', () => {
    const onSelect = vi.fn();
    const onOpenChange = vi.fn();
    render(
      <div>
        <div data-testid="outside">Outside</div>
        <HudSelect
          value="dsa"
          options={[
            { id: 'dsa', label: 'DSA Coding', shortLabel: 'DSA' },
            { id: 'sys', label: 'System Design', shortLabel: 'Sys' },
            { id: 'beh', label: 'Behavioral', shortLabel: 'Beh' },
          ]}
          onSelect={onSelect}
          onOpenChange={onOpenChange}
        />
      </div>
    );

    const trigger = screen.getByRole('button', { name: /DSA/i });
    fireEvent.click(trigger);
    expect(screen.getByRole('listbox')).toBeInTheDocument();
    expect(onOpenChange).toHaveBeenLastCalledWith(true);

    // ArrowDown -> System Design, Enter -> selects 'sys' & closes
    fireEvent.keyDown(trigger, { key: 'ArrowDown' });
    fireEvent.keyDown(trigger, { key: 'Enter' });
    expect(onSelect).toHaveBeenCalledWith('sys');
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument();

    // Reopen and close with Escape
    fireEvent.click(trigger);
    expect(screen.getByRole('listbox')).toBeInTheDocument();
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument();

    // Reopen and close with outside pointerdown
    fireEvent.click(trigger);
    expect(screen.getByRole('listbox')).toBeInTheDocument();
    fireEvent.pointerDown(screen.getByTestId('outside'));
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument();
  });
});

describe('CommandPill', () => {
  it('renders core actions and triggers callbacks', () => {
    const onSnap = vi.fn();
    const onSnip = vi.fn();
    const onToggleMic = vi.fn();
    const onCycleAudioMode = vi.fn();
    const onOpenSettings = vi.fn();
    const onHideAll = vi.fn();

    render(
      <CommandPill
        settings={clonePlain(defaultSettings)}
        stealth={stealthOk}
        listening={false}
        answerOpen={false}
        onSnap={onSnap}
        onSnip={onSnip}
        onToggleMic={onToggleMic}
        onCycleAudioMode={onCycleAudioMode}
        onSelectSkill={vi.fn()}
        onSelectLanguage={vi.fn()}
        onToggleAnswer={vi.fn()}
        onToggleClickThrough={vi.fn()}
        onOpenSettings={onOpenSettings}
        onHideAll={onHideAll}
        onPopoverStateChange={vi.fn()}
      />
    );

    fireEvent.click(screen.getByRole('button', { name: /Snap/i }));
    fireEvent.click(screen.getByTitle(/Select region snip/i));
    fireEvent.click(screen.getByTitle(/Toggle real-time speech listening/i));
    fireEvent.click(screen.getByRole('button', { name: 'DUAL' }));
    fireEvent.click(screen.getByTitle(/Settings & API Keys/i));
    fireEvent.click(screen.getByTitle(/Hide OpenCluely/i));

    expect(onSnap).toHaveBeenCalledTimes(1);
    expect(onSnip).toHaveBeenCalledTimes(1);
    expect(onToggleMic).toHaveBeenCalledTimes(1);
    expect(onCycleAudioMode).toHaveBeenCalledWith('loopback');
    expect(onOpenSettings).toHaveBeenCalledTimes(1);
    expect(onHideAll).toHaveBeenCalledTimes(1);
  });
});

describe('AnswerDeck', () => {
  it('shows Code Sidebar, inline Copy Error, and active Auto-Type Pause/End controls', async () => {
    const onPauseAutoType = vi.fn();
    const onStopAutoType = vi.fn();
    const entries: AnswerEntry[] = [
      {
        id: 'e1',
        prompt: 'Two sum problem',
        source: 'screen',
        skillId: 'dsa',
        content: 'Use a hash map.\n\n```python\ndef two_sum(nums, target):\n    return [0, 1]\n```',
        streaming: false,
        createdAt: 1,
      },
      {
        id: 'e2',
        prompt: 'Follow up',
        source: 'chat',
        skillId: 'dsa',
        content: '',
        streaming: false,
        error: 'All AI routes failed: timeout',
        createdAt: 2,
      },
    ];

    render(
      <AnswerDeck
        settings={clonePlain(defaultSettings)}
        entries={entries}
        activeIndex={1}
        liveTranscript={null}
        typerStatus={{ state: 'typing', typedChars: 5, totalChars: 20 }}
        onChangeIndex={vi.fn()}
        onSubmitFollowUp={vi.fn()}
        onSolveTranscript={vi.fn()}
        onCopyText={vi.fn()}
        onAutoTypeText={vi.fn()}
        onPauseAutoType={onPauseAutoType}
        onResumeAutoType={vi.fn()}
        onStopAutoType={onStopAutoType}
        onClearHistory={vi.fn()}
        onClose={vi.fn()}
        onInputFocusChange={vi.fn()}
      />
    );

    expect(screen.getByText(/two_sum/)).toBeInTheDocument();
    expect(screen.getByText('All AI routes failed: timeout')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Copy Error/i }));
    await waitFor(() => {
      expect(writeClipboard).toHaveBeenCalledWith(
        '[OpenCluely Error] All AI routes failed: timeout'
      );
    });

    fireEvent.click(screen.getByTitle(/Pause auto-typing/i));
    fireEvent.click(screen.getByTitle(/End auto-typing/i));
    expect(onPauseAutoType).toHaveBeenCalledTimes(1);
    expect(onStopAutoType).toHaveBeenCalledTimes(1);
  });
});

describe('SettingsDrawer', () => {
  it('shows Local Harnesses, protocol selection, route priority reorder, API key save, Logs, and About tabs', () => {
    const onSave = vi.fn();
    const onSaveKey = vi.fn();

    render(
      <SettingsDrawer
        settings={clonePlain(defaultSettings)}
        stealth={stealthOk}
        harnesses={sampleHarnesses}
        apiKeysConfigured={{ gemini: true }}
        whisperModels={[]}
        downloadProgress={null}
        profile={{ resumeSummary: '', targetRole: '', jobDescription: '' }}
        logs={[
          { id: 1, timestampMs: 1700000000000, level: 'ERROR', source: 'router', message: 'Boom' },
          { id: 2, timestampMs: 1700000001000, level: 'INFO', source: 'app', message: 'Ready' },
        ]}
        onSave={onSave}
        onSaveKey={onSaveKey}
        onDownloadWhisper={vi.fn()}
        onSaveProfile={vi.fn()}
        onClose={vi.fn()}
        onQuit={vi.fn()}
      />
    );

    // Local Harnesses tab is active by default
    expect(screen.getByText('Installed · 1.6.3')).toBeInTheDocument();
    expect(screen.getAllByText('Not found').length).toBeGreaterThan(0);

    // Reorder second harness route up
    const upButtons = screen.getAllByTitle('Higher priority');
    fireEvent.click(upButtons[1]);
    expect(onSave).toHaveBeenCalled();

    // Switch to AI Models tab and save a key
    fireEvent.click(screen.getByRole('tab', { name: /AI Models/i }));
    const geminiInput = screen.getByPlaceholderText(/replace key/i);
    fireEvent.change(geminiInput, { target: { value: 'AIzaTestKey123456' } });
    fireEvent.click(screen.getAllByRole('button', { name: /^Save$/i })[0]);
    expect(onSaveKey).toHaveBeenCalledWith('gemini', 'AIzaTestKey123456');

    // Switch to Guide & Logs tab and filter errors
    fireEvent.click(screen.getByRole('tab', { name: /Guide & Logs/i }));
    expect(screen.getByText('Boom')).toBeInTheDocument();
    expect(screen.getByText('Ready')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'ERROR' }));
    expect(screen.getByText('Boom')).toBeInTheDocument();
    expect(screen.queryByText('Ready')).not.toBeInTheDocument();

    // Switch to About tab
    fireEvent.click(screen.getByRole('tab', { name: /About/i }));
    expect(screen.getByRole('button', { name: 'OpenCluely Repo' })).toBeInTheDocument();
  });
});

describe('Onboarding', () => {
  it('shows detected local harnesses on step 2 and saves an API key', () => {
    const onSaveKey = vi.fn();
    render(
      <Onboarding
        settings={clonePlain(defaultSettings)}
        stealth={stealthOk}
        harnesses={sampleHarnesses}
        apiKeysConfigured={{}}
        skipLoader={true}
        onSaveKey={onSaveKey}
        onFinish={vi.fn()}
      />
    );

    // Advance from step 1 (Privacy) to step 2 (Engine)
    fireEvent.click(screen.getByRole('button', { name: /Continue|Next/i }));

    expect(screen.getByText('Detected Local Harnesses')).toBeInTheDocument();
    expect(screen.getByText('Antigravity (agy)')).toBeInTheDocument();

    fireEvent.click(screen.getByText('Google Gemini'));
    fireEvent.change(screen.getByPlaceholderText(/Paste gemini API key/i), {
      target: { value: 'AIzaOnboardingKey123' },
    });
    fireEvent.click(screen.getByRole('button', { name: /Save Key/i }));
    expect(onSaveKey).toHaveBeenCalledWith('gemini', 'AIzaOnboardingKey123');
  });
});
