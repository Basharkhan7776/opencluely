import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import type { ToastLevel, ToastPayload } from '@/lib/types';

export interface ToastEntry extends ToastPayload {
  count: number;
}

const MAX_TOASTS = 4;

export function redactTokens(raw: string): string {
  return raw
    .split(/\s+/)
    .map((tok) => {
      const lower = tok.toLowerCase();
      if (
        tok.startsWith('AIza') ||
        tok.startsWith('sk-') ||
        tok.startsWith('gsk_') ||
        lower.startsWith('bearer=')
      ) {
        return '[REDACTED]';
      }
      return tok;
    })
    .join(' ');
}

export function formatToastForCopy(toast: ToastPayload): string {
  const iso = new Date(toast.timestampMs || Date.now()).toISOString();
  const header = `[${iso}] [${toast.level.toUpperCase()}] [${toast.source}] ${toast.title}`;
  if (toast.detail && toast.detail.trim()) {
    return `${header}\nDetails: ${toast.detail.trim()}`;
  }
  return header;
}

export async function copyTextSafely(text: string): Promise<void> {
  try {
    await writeText(text);
  } catch {
    await navigator.clipboard?.writeText(text);
  }
}

type Listener = (items: ToastEntry[]) => void;

class ToastStore {
  private items: ToastEntry[] = [];
  private listeners = new Set<Listener>();
  private timers = new Map<string, ReturnType<typeof setTimeout>>();

  subscribe(fn: Listener): () => void {
    this.listeners.add(fn);
    fn(this.items);
    return () => {
      this.listeners.delete(fn);
    };
  }

  getSnapshot(): ToastEntry[] {
    return this.items;
  }

  private emit() {
    const snap = [...this.items];
    this.listeners.forEach((fn) => fn(snap));
  }

  private scheduleAutoDismiss(id: string, level: ToastLevel) {
    const existing = this.timers.get(id);
    if (existing) clearTimeout(existing);
    if (level === 'error') {
      // Pin error toasts so users can always inspect and click Copy.
      return;
    }
    const ms = level === 'warning' ? 7500 : 4200;
    const t = setTimeout(() => {
      this.dismiss(id);
    }, ms);
    this.timers.set(id, t);
  }

  upsert(payload: ToastPayload): ToastEntry {
    const safeTitle = redactTokens(payload.title.trim() || 'Notification');
    const safeDetail = payload.detail ? redactTokens(payload.detail.trim()) : undefined;
    const id = payload.id || `${payload.source}:${safeTitle.slice(0, 48)}`;
    const existingIdx = this.items.findIndex((i) => i.id === id);

    let entry: ToastEntry;
    if (existingIdx !== -1) {
      const prev = this.items[existingIdx];
      entry = {
        ...prev,
        level: payload.level,
        source: payload.source,
        title: safeTitle,
        detail: safeDetail,
        timestampMs: payload.timestampMs || Date.now(),
        count: prev.count + 1,
      };
      this.items = [
        entry,
        ...this.items.filter((_, idx) => idx !== existingIdx),
      ].slice(0, MAX_TOASTS);
    } else {
      entry = {
        id,
        level: payload.level,
        source: payload.source,
        title: safeTitle,
        detail: safeDetail,
        timestampMs: payload.timestampMs || Date.now(),
        count: 1,
      };
      this.items = [entry, ...this.items].slice(0, MAX_TOASTS);
    }

    this.scheduleAutoDismiss(entry.id, entry.level);
    this.emit();
    return entry;
  }

  error(source: string, err: unknown, title?: string, id?: string): ToastEntry {
    const msg = err instanceof Error ? err.message : String(err);
    return this.upsert({
      id: id ?? `${source}:${msg.slice(0, 48)}`,
      level: 'error',
      source,
      title: title ?? 'Something went wrong',
      detail: msg,
      timestampMs: Date.now(),
    });
  }

  warning(source: string, title: string, detail?: string, id?: string): ToastEntry {
    return this.upsert({
      id: id ?? `${source}:${title.slice(0, 48)}`,
      level: 'warning',
      source,
      title,
      detail,
      timestampMs: Date.now(),
    });
  }

  success(source: string, title: string, detail?: string, id?: string): ToastEntry {
    return this.upsert({
      id: id ?? `${source}:${title.slice(0, 48)}`,
      level: 'success',
      source,
      title,
      detail,
      timestampMs: Date.now(),
    });
  }

  info(source: string, title: string, detail?: string, id?: string): ToastEntry {
    return this.upsert({
      id: id ?? `${source}:${title.slice(0, 48)}`,
      level: 'info',
      source,
      title,
      detail,
      timestampMs: Date.now(),
    });
  }

  dismiss(id: string) {
    const t = this.timers.get(id);
    if (t) {
      clearTimeout(t);
      this.timers.delete(id);
    }
    this.items = this.items.filter((i) => i.id !== id);
    this.emit();
  }

  clear() {
    this.timers.forEach((t) => clearTimeout(t));
    this.timers.clear();
    this.items = [];
    this.emit();
  }
}

export const toastStore = new ToastStore();
