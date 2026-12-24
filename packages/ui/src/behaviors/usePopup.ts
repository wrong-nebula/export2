import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

export interface UsePopupOptions {
  /** Preferred width used for viewport clamping before first measure. */
  estimatedWidth?: number;
  /** Preferred height used for flip/clamp decisions before first measure. */
  estimatedHeight?: number;
  /** Horizontal alignment relative to trigger. */
  align?: "start" | "end";
  /** Gap in pixels between trigger and floating content. */
  offset?: number;
  /** Optional controlled open state. */
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
}

export interface PopupPosition {
  top: number;
  left: number;
  transformOrigin: string;
  placement: "top" | "bottom";
}

/**
 * Headless popup behavior (inspired by ui-sdk.dev `createPopup`):
 * - Viewport-clamped `position: fixed` placement that escapes overflow ancestors
 * - Automatic flip above/below trigger + origin-aware `transformOrigin`
 * - Escape key & outside-pointer dismissal with trigger focus restoration
 */
export function usePopup<
  TTrigger extends HTMLElement = HTMLButtonElement,
  TContent extends HTMLElement = HTMLDivElement,
>(options: UsePopupOptions = {}) {
  const {
    estimatedWidth = 256,
    estimatedHeight = 280,
    align = "end",
    offset = 6,
    open: controlledOpen,
    onOpenChange,
  } = options;

  const [uncontrolledOpen, setUncontrolledOpen] = useState(false);
  const open = controlledOpen ?? uncontrolledOpen;

  const triggerRef = useRef<TTrigger>(null);
  const contentRef = useRef<TContent>(null);
  const [position, setPosition] = useState<PopupPosition>({
    top: 0,
    left: 0,
    transformOrigin: align === "end" ? "top right" : "top left",
    placement: "bottom",
  });

  const setOpen = useCallback(
    (next: boolean | ((prev: boolean) => boolean)) => {
      const resolved = typeof next === "function" ? next(open) : next;
      if (controlledOpen === undefined) {
        setUncontrolledOpen(resolved);
      }
      onOpenChange?.(resolved);
    },
    [controlledOpen, onOpenChange, open],
  );

  const closeAndRestoreFocus = useCallback(() => {
    setOpen(false);
    triggerRef.current?.focus();
  }, [setOpen]);

  const updatePosition = useCallback(() => {
    const trigger = triggerRef.current;
    if (!trigger) return;
    const rect = trigger.getBoundingClientRect();
    const contentRect = contentRef.current?.getBoundingClientRect();
    const width = contentRect && contentRect.width > 0 ? contentRect.width : estimatedWidth;
    const height = contentRect && contentRect.height > 0 ? contentRect.height : estimatedHeight;
    const margin = 12;

    const spaceBelow = window.innerHeight - rect.bottom - margin;
    const spaceAbove = rect.top - margin;
    const placement: "top" | "bottom" =
      spaceBelow < height + offset && spaceAbove > spaceBelow ? "top" : "bottom";

    const rawTop =
      placement === "top" ? rect.top - height - offset : rect.bottom + offset;
    const top = Math.max(margin, Math.min(window.innerHeight - height - margin, rawTop));

    let resolvedAlign = align;
    if (align === "end" && rect.right - width < margin && rect.left + width <= window.innerWidth - margin) {
      resolvedAlign = "start";
    } else if (align === "start" && rect.left + width > window.innerWidth - margin && rect.right - width >= margin) {
      resolvedAlign = "end";
    }

    const rawLeft = resolvedAlign === "end" ? rect.right - width : rect.left;
    const left = Math.max(margin, Math.min(window.innerWidth - width - margin, rawLeft));

    const horizOrigin = resolvedAlign === "end" ? "right" : "left";
    const vertOrigin = placement === "top" ? "bottom" : "top";

    setPosition({
      top,
      left,
      transformOrigin: `${vertOrigin} ${horizOrigin}`,
      placement,
    });
  }, [align, estimatedHeight, estimatedWidth, offset]);

  useLayoutEffect(() => {
    if (!open) return;
    updatePosition();
    const raf = requestAnimationFrame(updatePosition);
    window.addEventListener("resize", updatePosition);
    window.addEventListener("scroll", updatePosition, true);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("resize", updatePosition);
      window.removeEventListener("scroll", updatePosition, true);
    };
  }, [open, updatePosition]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (
        contentRef.current?.contains(target) ||
        triggerRef.current?.contains(target)
      ) {
        return;
      }
      setOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        closeAndRestoreFocus();
      }
    };
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open, setOpen, closeAndRestoreFocus]);

  return {
    open,
    setOpen,
    toggle: useCallback(() => setOpen((o) => !o), [setOpen]),
    close: useCallback(() => setOpen(false), [setOpen]),
    triggerRef,
    contentRef,
    position,
  };
}
