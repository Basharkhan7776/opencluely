import { useEffect, useRef, useState } from 'react';
import type { PointerEvent as ReactPointerEvent } from 'react';

interface SnipperOverlayProps {
  openTick?: number;
  onConfirmRegion: (rect: { x: number; y: number; width: number; height: number }) => void;
  onCancel: () => void;
}

export function SnipperOverlay({
  openTick = 0,
  onConfirmRegion,
  onCancel,
}: SnipperOverlayProps) {
  const [dragging, setDragging] = useState(false);
  const [captured, setCaptured] = useState(false);
  const [start, setStart] = useState({ x: 0, y: 0 });
  const [current, setCurrent] = useState({ x: 0, y: 0 });
  const overlayRef = useRef<HTMLDivElement | null>(null);
  const activePointerRef = useRef<number | null>(null);

  useEffect(() => {
    setCaptured(false);
    setDragging(false);
    activePointerRef.current = null;
  }, [openTick]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        releasePointer();
        setDragging(false);
        setCaptured(false);
        onCancel();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [onCancel]);

  const releasePointer = () => {
    if (overlayRef.current && activePointerRef.current !== null) {
      try {
        if (overlayRef.current.hasPointerCapture(activePointerRef.current)) {
          overlayRef.current.releasePointerCapture(activePointerRef.current);
        }
      } catch {
        // Ignore synthetic release errors
      }
    }
    activePointerRef.current = null;
  };

  const cancelOverlay = () => {
    releasePointer();
    setDragging(false);
    setCaptured(false);
    onCancel();
  };

  const selection = {
    x: Math.min(start.x, current.x),
    y: Math.min(start.y, current.y),
    width: Math.abs(current.x - start.x),
    height: Math.abs(current.y - start.y),
  };

  const badgeNearBottom =
    typeof window !== 'undefined' &&
    selection.y + selection.height > window.innerHeight - 36;

  const handlePointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
      activePointerRef.current = e.pointerId;
    } catch {
      // Ignore synthetic capture rejection in jsdom tests
    }
    setCaptured(false);
    setDragging(true);
    setStart({ x: e.clientX, y: e.clientY });
    setCurrent({ x: e.clientX, y: e.clientY });
  };

  const handlePointerMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!dragging) return;
    setCurrent({ x: e.clientX, y: e.clientY });
  };

  const handlePointerUp = () => {
    if (!dragging) return;
    setDragging(false);
    releasePointer();
    if (selection.width >= 12 && selection.height >= 12) {
      setCaptured(true);
      onConfirmRegion({
        x: Math.round(selection.x),
        y: Math.round(selection.y),
        width: Math.round(selection.width),
        height: Math.round(selection.height),
      });
    } else {
      setCaptured(false);
      onCancel();
    }
  };

  if (captured) return null;

  return (
    <div
      ref={overlayRef}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={cancelOverlay}
      onContextMenu={(e) => {
        e.preventDefault();
        cancelOverlay();
      }}
      className="fixed inset-0 cursor-crosshair select-none touch-none bg-black/40"
    >
      <div className="pointer-events-none fixed left-1/2 top-6 -translate-x-1/2 rounded-full border border-[#2f3336] bg-black/95 px-5 py-2 text-xs font-medium text-[#e7e9ea] shadow-2xl">
        Drag across a region to capture &amp; solve · <span className="text-[#71767b]">Esc or Right-Click to cancel</span>
      </div>

      {dragging && selection.width > 4 && selection.height > 4 && (
        <div
          className="pointer-events-none fixed border-2 border-[#1d9bf0] bg-[#1d9bf0]/10 shadow-[0_0_0_9999px_rgba(0,0,0,0.5)]"
          style={{
            left: `${selection.x}px`,
            top: `${selection.y}px`,
            width: `${selection.width}px`,
            height: `${selection.height}px`,
          }}
        >
          <span
            className={`absolute left-0 rounded-full border border-[#2f3336] bg-black/95 px-2.5 py-0.5 font-mono text-[11px] text-[#58b8f8] ${
              badgeNearBottom ? '-top-8' : '-bottom-8'
            }`}
          >
            {Math.round(selection.width)} × {Math.round(selection.height)}
          </span>
        </div>
      )}
    </div>
  );
}
