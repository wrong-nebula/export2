import { useCallback, useEffect, useState } from "react";

export interface ToastItem {
  id: string;
  text: string;
  tone: "neutral" | "ok" | "error";
  actionLabel?: string;
  onAction?: () => void;
}

/**
 * Sonner-inspired toast queue:
 * - Pauses auto-dismiss while hovered or while the browser tab is hidden
 * - Supports reversible action callbacks (e.g. Undo)
 */
export function useToastQueue(durationMs = 3400, maxVisible = 3) {
  const [items, setItems] = useState<ToastItem[]>([]);
  const [paused, setPaused] = useState(false);

  const push = useCallback(
    (
      text: string,
      options?: {
        tone?: ToastItem["tone"];
        actionLabel?: string;
        onAction?: () => void;
      },
    ) => {
      const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      setItems((prev) =>
        [
          {
            id,
            text,
            tone: options?.tone ?? "neutral",
            actionLabel: options?.actionLabel,
            onAction: options?.onAction,
          },
          ...prev,
        ].slice(0, maxVisible),
      );
      return id;
    },
    [maxVisible],
  );

  const dismiss = useCallback((id: string) => {
    setItems((prev) => prev.filter((item) => item.id !== id));
  }, []);

  useEffect(() => {
    if (items.length === 0 || paused) return;
    let hidden = document.hidden;
    const onVisibility = () => {
      hidden = document.hidden;
    };
    document.addEventListener("visibilitychange", onVisibility);
    const timer = window.setInterval(() => {
      if (!hidden) {
        setItems((prev) => prev.slice(0, -1));
      }
    }, durationMs);
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      window.clearInterval(timer);
    };
  }, [items.length, paused, durationMs]);

  return { items, push, dismiss, paused, setPaused };
}
