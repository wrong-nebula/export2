import type { ReactNode } from "react";
import { createPortal } from "react-dom";
import { usePopup, type UsePopupOptions } from "../behaviors/usePopup";

export interface PopoverProps extends UsePopupOptions {
  trigger: (props: {
    ref: React.RefObject<HTMLButtonElement | null>;
    open: boolean;
    toggle: () => void;
  }) => ReactNode;
  children: (props: { close: () => void }) => ReactNode;
  role?: "dialog" | "menu" | "listbox";
  ariaLabel?: string;
  className?: string;
}

/**
 * Origin-aware portal popover backed by `usePopup`.
 * Escapes overflow containers via `document.body` portal and scales from its trigger edge.
 */
export function Popover({
  trigger,
  children,
  role = "dialog",
  ariaLabel,
  className = "",
  ...popupOpts
}: PopoverProps) {
  const popup = usePopup<HTMLButtonElement, HTMLDivElement>(popupOpts);

  return (
    <>
      {trigger({
        ref: popup.triggerRef,
        open: popup.open,
        toggle: popup.toggle,
      })}
      {popup.open &&
        createPortal(
          <div
            ref={popup.contentRef}
            role={role}
            aria-label={ariaLabel}
            className={`e2-popover ${className}`.trim()}
            style={{
              top: popup.position.top,
              left: popup.position.left,
              transformOrigin: popup.position.transformOrigin,
            }}
          >
            {children({ close: popup.close })}
          </div>,
          document.body,
        )}
    </>
  );
}
