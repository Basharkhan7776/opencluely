// @vitest-environment jsdom
import '@testing-library/jest-dom/vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ErrorToastStack } from '@/components/ErrorToastStack';
import { formatToastForCopy, redactTokens, toastStore } from '@/stores/toast';

vi.mock('@tauri-apps/plugin-clipboard-manager', () => ({
  writeText: vi.fn().mockRejectedValue(new Error('not in tauri')),
}));

const writeClipboard = vi.fn().mockResolvedValue(undefined);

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
  vi.useRealTimers();
  toastStore.clear();
});

describe('toastStore', () => {
  it('redacts sensitive API tokens in titles and details', () => {
    expect(
      redactTokens('Failed with AIzaSyAbc123 sk-proj-999 gsk_xyz bearer=secret123 ok')
    ).toBe('Failed with [REDACTED] [REDACTED] [REDACTED] [REDACTED] ok');
  });

  it('deduplicates repeated toasts by id and increments count', () => {
    toastStore.error('ai:router', 'Connection refused', 'Router error', 'dup-1');
    toastStore.error('ai:router', 'Connection refused', 'Router error', 'dup-1');

    const items = toastStore.getSnapshot();
    expect(items).toHaveLength(1);
    expect(items[0].count).toBe(2);
  });

  it('pins error toasts while auto-dismissing success toasts', () => {
    vi.useFakeTimers();
    toastStore.error('capture', 'Portal unavailable', 'Capture failed');
    toastStore.success('settings', 'Saved preferences');

    expect(toastStore.getSnapshot()).toHaveLength(2);
    vi.advanceTimersByTime(10_000);

    const remaining = toastStore.getSnapshot();
    expect(remaining).toHaveLength(1);
    expect(remaining[0].level).toBe('error');
  });

  it('formats copy text cleanly with timestamp, level, source, title, and details', () => {
    const out = formatToastForCopy({
      id: 'x',
      level: 'error',
      source: 'harness:agy',
      title: 'Binary missing',
      detail: 'spawn ENOENT',
      timestampMs: Date.UTC(2026, 0, 1, 12, 0, 0),
    });
    expect(out).toBe(
      '[2026-01-01T12:00:00.000Z] [ERROR] [harness:agy] Binary missing\nDetails: spawn ENOENT'
    );
  });
});

describe('ErrorToastStack', () => {
  it('renders error details, duplicate badge, Copy button, and dismisses cleanly', async () => {
    const onCountChange = vi.fn();
    toastStore.error(
      'ai:router',
      'Auth failed with sk-secret-12345',
      'All AI routes failed',
      'err-key'
    );
    toastStore.error(
      'ai:router',
      'Auth failed with sk-secret-12345',
      'All AI routes failed',
      'err-key'
    );

    render(<ErrorToastStack onCountChange={onCountChange} />);

    expect(screen.getByRole('alert')).toBeInTheDocument();
    expect(screen.getByText('All AI routes failed')).toBeInTheDocument();
    expect(screen.getByText('×2')).toBeInTheDocument();
    expect(screen.getByText(/\[REDACTED\]/)).toBeInTheDocument();
    expect(screen.queryByText(/sk-secret-12345/)).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Copy/i }));
    await waitFor(() => {
      expect(writeClipboard).toHaveBeenCalledTimes(1);
      expect(screen.getByText('Copied')).toBeInTheDocument();
    });
    expect(writeClipboard.mock.calls[0][0]).toContain('[ERROR] [ai:router] All AI routes failed');
    expect(writeClipboard.mock.calls[0][0]).toContain('[REDACTED]');

    fireEvent.click(screen.getByRole('button', { name: 'Dismiss notification' }));
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(onCountChange).toHaveBeenLastCalledWith(0);
  });
});
