// @vitest-environment jsdom
import '@testing-library/jest-dom/vitest';
import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SnipperOverlay } from '@/windows/SnipperOverlay';

afterEach(() => {
  cleanup();
});

describe('SnipperOverlay', () => {
  it('confirms a rounded capture region on drag and hides overlay', () => {
    const onConfirmRegion = vi.fn();
    const onCancel = vi.fn();
    const { container, rerender } = render(
      <SnipperOverlay
        openTick={1}
        onConfirmRegion={onConfirmRegion}
        onCancel={onCancel}
      />
    );

    const surface = container.querySelector('.cursor-crosshair') as HTMLDivElement;
    expect(surface).toBeInTheDocument();

    fireEvent.pointerDown(surface, { button: 0, pointerId: 1, clientX: 20.4, clientY: 30.6 });
    fireEvent.pointerMove(surface, { pointerId: 1, clientX: 220.6, clientY: 180.4 });
    fireEvent.pointerUp(surface, { pointerId: 1 });

    expect(onConfirmRegion).toHaveBeenCalledTimes(1);
    expect(onConfirmRegion).toHaveBeenCalledWith({
      x: 20,
      y: 31,
      width: 200,
      height: 150,
    });
    expect(onCancel).not.toHaveBeenCalled();
    expect(container.querySelector('.cursor-crosshair')).not.toBeInTheDocument();

    // Incrementing openTick resets captured state so user can snip again.
    rerender(
      <SnipperOverlay
        openTick={2}
        onConfirmRegion={onConfirmRegion}
        onCancel={onCancel}
      />
    );
    expect(container.querySelector('.cursor-crosshair')).toBeInTheDocument();
  });

  it('cancels on tiny drag, Escape, or right-click', () => {
    const onConfirmRegion = vi.fn();
    const onCancel = vi.fn();
    const { container } = render(
      <SnipperOverlay
        openTick={1}
        onConfirmRegion={onConfirmRegion}
        onCancel={onCancel}
      />
    );

    const surface = container.querySelector('.cursor-crosshair') as HTMLDivElement;
    fireEvent.pointerDown(surface, { button: 0, pointerId: 1, clientX: 100, clientY: 100 });
    fireEvent.pointerMove(surface, { pointerId: 1, clientX: 104, clientY: 105 });
    fireEvent.pointerUp(surface, { pointerId: 1 });

    fireEvent.keyDown(window, { key: 'Escape' });
    fireEvent.contextMenu(surface);

    expect(onConfirmRegion).not.toHaveBeenCalled();
    expect(onCancel).toHaveBeenCalledTimes(3);
  });
});
