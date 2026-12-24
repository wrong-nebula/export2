import { useRef, useState } from "react";

export interface DragPoint {
  /** Normalized horizontal ratio in `[0, 1]`. */
  x: number;
  /** Normalized vertical ratio in `[0, 1]`. */
  y: number;
}

function clamp01(n: number): number {
  return Math.max(0, Math.min(1, n));
}

/**
 * Headless 1D/2D pointer-captured drag behavior:
 * - Multi-touch safe (ignores secondary pointer IDs while active)
 * - Captures pointer events so dragging outside bounds stays smooth and clamped
 */
export function usePointerDrag<T extends HTMLElement = HTMLDivElement>(
  onMove: (point: DragPoint) => void,
) {
  const ref = useRef<T>(null);
  const activePointer = useRef<number | null>(null);
  const [dragging, setDragging] = useState(false);

  const emitFromEvent = (clientX: number, clientY: number) => {
    const rect = ref.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0 || rect.height <= 0) return;
    onMove({
      x: clamp01((clientX - rect.left) / rect.width),
      y: clamp01((clientY - rect.top) / rect.height),
    });
  };

  const handlers = {
    onPointerDown: (e: React.PointerEvent<T>) => {
      if (activePointer.current !== null) return;
      activePointer.current = e.pointerId;
      setDragging(true);
      e.currentTarget.setPointerCapture(e.pointerId);
      emitFromEvent(e.clientX, e.clientY);
    },
    onPointerMove: (e: React.PointerEvent<T>) => {
      if (activePointer.current !== e.pointerId) return;
      emitFromEvent(e.clientX, e.clientY);
    },
    onPointerUp: (e: React.PointerEvent<T>) => {
      if (activePointer.current === e.pointerId) {
        activePointer.current = null;
        setDragging(false);
      }
    },
    onPointerCancel: () => {
      activePointer.current = null;
      setDragging(false);
    },
  };

  return { ref, dragging, handlers };
}
