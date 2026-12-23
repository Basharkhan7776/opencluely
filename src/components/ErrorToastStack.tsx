import { useEffect, useRef, useState } from 'react';
import {
  AlertCircle,
  AlertTriangle,
  Check,
  CheckCircle2,
  Copy,
  Info,
  X,
} from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { cn } from '@/lib/utils';
import {
  copyTextSafely,
  formatToastForCopy,
  toastStore,
  type ToastEntry,
} from '@/stores/toast';

interface ErrorToastStackProps {
  className?: string;
  onOpenSettings?: () => void;
  onCountChange?: (count: number) => void;
}

const LEVEL_STYLES = {
  error: {
    border: 'border-[#f4212e]/45',
    accent: 'bg-[#f4212e]',
    icon: AlertCircle,
    iconColor: 'text-[#f4212e]',
    badgeVariant: 'error' as const,
  },
  warning: {
    border: 'border-[#ffd400]/40',
    accent: 'bg-[#ffd400]',
    icon: AlertTriangle,
    iconColor: 'text-[#ffd400]',
    badgeVariant: 'warning' as const,
  },
  success: {
    border: 'border-[#00ba7c]/40',
    accent: 'bg-[#00ba7c]',
    icon: CheckCircle2,
    iconColor: 'text-[#00ba7c]',
    badgeVariant: 'success' as const,
  },
  info: {
    border: 'border-[#1d9bf0]/40',
    accent: 'bg-[#1d9bf0]',
    icon: Info,
    iconColor: 'text-[#1d9bf0]',
    badgeVariant: 'info' as const,
  },
} as const;

export function ErrorToastStack({
  className,
  onOpenSettings,
  onCountChange,
}: ErrorToastStackProps) {
  const [items, setItems] = useState<ToastEntry[]>(() => toastStore.getSnapshot());
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const onCountChangeRef = useRef(onCountChange);
  onCountChangeRef.current = onCountChange;

  useEffect(() => {
    return toastStore.subscribe((next) => {
      setItems(next);
      onCountChangeRef.current?.(next.length);
    });
  }, []);

  if (items.length === 0) return null;

  const handleCopy = async (toast: ToastEntry) => {
    await copyTextSafely(formatToastForCopy(toast));
    setCopiedId(toast.id);
    setTimeout(() => {
      setCopiedId((prev) => (prev === toast.id ? null : prev));
    }, 1500);
  };

  return (
    <div
      className={cn(
        'flex flex-col gap-2.5 w-full pointer-events-none',
        className
      )}
      role="region"
      aria-label="Notifications"
    >
      {items.map((toast) => {
        const meta = LEVEL_STYLES[toast.level];
        const Icon = meta.icon;
        const isCopied = copiedId === toast.id;
        const showSettingsHint =
          toast.level === 'error' &&
          onOpenSettings &&
          /api key|not found|login|auth|all ai routes/i.test(
            `${toast.title} ${toast.detail ?? ''}`
          );

        return (
          <div
            key={toast.id}
            role={toast.level === 'error' ? 'alert' : 'status'}
            className={cn(
              'pointer-events-auto relative overflow-hidden rounded-2xl border bg-[#000000]/96 p-4 text-[#e7e9ea] shadow-[0_16px_48px_rgba(0,0,0,0.92)] backdrop-blur-2xl',
              meta.border
            )}
          >
            <div className={cn('absolute inset-y-0 left-0 w-1', meta.accent)} />
            <div className="flex items-start justify-between gap-3 pl-1.5">
              <div className="flex items-start gap-2.5 min-w-0">
                <Icon className={cn('size-4 mt-0.5 shrink-0', meta.iconColor)} />
                <div className="min-w-0 flex flex-col gap-1.5">
                  <div className="flex items-center gap-2 flex-wrap">
                    <span className="text-[13px] font-semibold text-white leading-snug">
                      {toast.title}
                    </span>
                    <Badge variant={meta.badgeVariant} size="sm" className="font-mono">
                      {toast.source}
                    </Badge>
                    {toast.count > 1 && (
                      <Badge variant="outline" size="sm" className="font-mono">
                        ×{toast.count}
                      </Badge>
                    )}
                  </div>

                  {toast.detail && (
                    <div className="max-h-20 overflow-y-auto hud-scroll rounded-lg border border-[#202327] bg-[#0a0a0a] px-2.5 py-1.5 font-mono text-[11px] leading-relaxed text-[#b4b9bd] select-text break-words">
                      {toast.detail}
                    </div>
                  )}

                  <div className="flex items-center gap-2 pt-0.5">
                    <Button
                      variant="outline"
                      size="xs"
                      className="rounded-full border-[#2f3336] bg-[#16181c] text-[#e7e9ea] hover:bg-[#1d1f23]"
                      onClick={() => void handleCopy(toast)}
                    >
                      {isCopied ? (
                        <>
                          <Check className="size-3 text-[#00ba7c]" />
                          <span>Copied</span>
                        </>
                      ) : (
                        <>
                          <Copy className="size-3" />
                          <span>Copy</span>
                        </>
                      )}
                    </Button>
                    {showSettingsHint && (
                      <Button
                        variant="ghost"
                        size="xs"
                        className="rounded-full text-[#1d9bf0] hover:bg-[#1d9bf0]/12"
                        onClick={onOpenSettings}
                      >
                        Open Settings
                      </Button>
                    )}
                  </div>
                </div>
              </div>

              <button
                type="button"
                aria-label="Dismiss notification"
                onClick={() => toastStore.dismiss(toast.id)}
                className="rounded-full p-1 text-[#71767b] hover:bg-[#1d1f23] hover:text-white transition-colors cursor-pointer shrink-0"
              >
                <X className="size-3.5" />
              </button>
            </div>
          </div>
        );
      })}
    </div>
  );
}
