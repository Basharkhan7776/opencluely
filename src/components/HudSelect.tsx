import { useEffect, useRef, useState } from 'react';
import { Check, ChevronDown } from 'lucide-react';
import { cn } from '@/lib/utils';

export interface SelectOption {
  id: string;
  label: string;
  shortLabel?: string;
  description?: string;
}

interface HudSelectProps {
  value: string;
  options: readonly SelectOption[];
  compact?: boolean;
  align?: 'left' | 'right';
  maxHeightClass?: string;
  collapseSignal?: number;
  className?: string;
  onSelect: (id: string) => void;
  onOpenChange?: (open: boolean) => void;
}

export function HudSelect({
  value,
  options,
  compact = true,
  align = 'left',
  maxHeightClass = 'max-h-[228px]',
  collapseSignal = 0,
  className,
  onSelect,
  onOpenChange,
}: HudSelectProps) {
  const [open, setOpen] = useState(false);
  const [highlightIdx, setHighlightIdx] = useState(0);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const lastCollapseRef = useRef(collapseSignal);
  const openRef = useRef(open);
  openRef.current = open;

  const selected = options.find((o) => o.id === value) ?? options[0];

  const updateOpen = (next: boolean) => {
    if (openRef.current === next) return;
    openRef.current = next;
    setOpen(next);
    if (next) {
      const idx = Math.max(0, options.findIndex((o) => o.id === value));
      setHighlightIdx(idx);
    }
    onOpenChange?.(next);
  };

  useEffect(() => {
    if (collapseSignal !== lastCollapseRef.current) {
      lastCollapseRef.current = collapseSignal;
      if (openRef.current) {
        updateOpen(false);
      }
    }
  });

  useEffect(() => {
    return () => {
      if (openRef.current) {
        openRef.current = false;
        onOpenChange?.(false);
      }
    };
  }, [onOpenChange]);

  useEffect(() => {
    const onPointerDown = (e: PointerEvent) => {
      if (!openRef.current || !rootRef.current) return;
      if (e.target instanceof Node && !rootRef.current.contains(e.target)) {
        updateOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (!openRef.current) return;
      if (e.key === 'Escape') {
        e.stopPropagation();
        e.preventDefault();
        updateOpen(false);
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        setHighlightIdx((i) => (i + 1) % options.length);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        setHighlightIdx((i) => (i - 1 + options.length) % options.length);
      } else if (e.key === 'Home') {
        e.preventDefault();
        setHighlightIdx(0);
      } else if (e.key === 'End') {
        e.preventDefault();
        setHighlightIdx(Math.max(0, options.length - 1));
      } else if (e.key === 'Enter' || e.key === ' ') {
        const picked = options[highlightIdx];
        if (picked && e.target instanceof Node && rootRef.current?.contains(e.target)) {
          e.preventDefault();
          onSelect(picked.id);
          updateOpen(false);
        }
      }
    };
    document.addEventListener('pointerdown', onPointerDown);
    document.addEventListener('keydown', onKeyDown, true);
    return () => {
      document.removeEventListener('pointerdown', onPointerDown);
      document.removeEventListener('keydown', onKeyDown, true);
    };
  }, [highlightIdx, onSelect, options]);

  return (
    <div
      ref={rootRef}
      onMouseDown={(e) => e.stopPropagation()}
      className={cn('relative inline-block text-left', className)}
      data-no-drag
      data-tauri-drag-region="false"
    >
      <button
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => updateOpen(!open)}
        className={cn(
          'inline-flex items-center gap-1.5 rounded-full border border-transparent px-2.5 py-1.5 text-xs font-medium text-[#e7e9ea] transition-colors cursor-pointer hover:bg-[#1d1f23] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#1d9bf0]',
          open && 'bg-[#1d1f23] border-[#2f3336]'
        )}
      >
        <span className={compact ? 'truncate max-w-[92px]' : 'truncate max-w-[240px]'}>
          {compact ? (selected?.shortLabel ?? selected?.label) : selected?.label}
        </span>
        <ChevronDown
          className={cn(
            'size-3.5 text-[#71767b] transition-transform',
            open && 'rotate-180 text-[#e7e9ea]'
          )}
        />
      </button>

      {open && (
        <div
          role="listbox"
          className={cn(
            'absolute z-50 mt-2 min-w-[228px] overflow-y-auto hud-scroll rounded-2xl border border-[#2f3336] bg-black/98 p-1.5 shadow-[0_16px_48px_rgba(0,0,0,0.9)] backdrop-blur-2xl',
            align === 'right' ? 'right-0' : 'left-0',
            maxHeightClass
          )}
        >
          {options.map((option, idx) => {
            const active = option.id === value;
            const highlighted = idx === highlightIdx;
            return (
              <button
                key={option.id}
                type="button"
                role="option"
                aria-selected={active}
                onMouseEnter={() => setHighlightIdx(idx)}
                onClick={() => {
                  onSelect(option.id);
                  updateOpen(false);
                }}
                className={cn(
                  'flex w-full items-center justify-between gap-3 rounded-xl px-3 py-2 text-left text-xs transition-colors cursor-pointer',
                  active
                    ? 'bg-[#1d9bf0]/14 text-[#e7e9ea]'
                    : highlighted
                      ? 'bg-[#1d1f23] text-[#e7e9ea]'
                      : 'text-[#e7e9ea]/90 hover:bg-[#1d1f23]'
                )}
              >
                <span className="flex flex-col gap-0.5 min-w-0">
                  <span className="font-medium truncate">{option.label}</span>
                  {option.description && (
                    <span className="text-[11px] leading-snug text-[#71767b]">
                      {option.description}
                    </span>
                  )}
                </span>
                {active && <Check className="size-3.5 shrink-0 text-[#1d9bf0]" />}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
