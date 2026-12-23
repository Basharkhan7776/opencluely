import type React from 'react';
import { Kbd } from '@/components/ui/kbd';
import { Tooltip, TooltipPopup, TooltipTrigger } from '@/components/ui/tooltip';

interface ShortcutTooltipProps {
  label: string;
  keys?: string;
  side?: 'top' | 'bottom' | 'left' | 'right';
  children: React.ReactElement;
}

/** Wraps an interactive control in a @coss/ui tooltip displaying its action and shortcut key chip. */
export function ShortcutTooltip({
  label,
  keys,
  side = 'top',
  children,
}: ShortcutTooltipProps) {
  return (
    <Tooltip>
      <TooltipTrigger render={children} />
      <TooltipPopup
        side={side}
        sideOffset={6}
        className="rounded-xl border-[#2f3336] bg-black px-2.5 py-1.5 text-[11px] text-[#e7e9ea] shadow-[0_12px_32px_rgba(0,0,0,0.9)]"
      >
        <span className="inline-flex items-center gap-2 whitespace-nowrap">
          <span>{label}</span>
          {keys && (
            <Kbd className="border-[#2f3336] bg-[#16181c] px-1.5 py-0.5 text-[10px] text-[#58b8f8]">
              {keys}
            </Kbd>
          )}
        </span>
      </TooltipPopup>
    </Tooltip>
  );
}
