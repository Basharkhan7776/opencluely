import { useCallback } from 'react';
import { ErrorToastStack } from '@/components/ErrorToastStack';

interface ToastOverlayProps {
  onOpenSettings?: () => void;
  onEmptyChange?: (isEmpty: boolean) => void;
}

export function ToastOverlay({ onOpenSettings, onEmptyChange }: ToastOverlayProps) {
  const handleCountChange = useCallback(
    (count: number) => {
      onEmptyChange?.(count === 0);
    },
    [onEmptyChange]
  );

  return (
    <div className="flex h-full max-h-full w-full flex-col justify-end overflow-y-auto hud-scroll p-2.5 bg-transparent">
      <ErrorToastStack
        onOpenSettings={onOpenSettings}
        onCountChange={handleCountChange}
      />
    </div>
  );
}
