import { createContext, useContext, useRef, useState, type ReactNode } from "react";

interface TooltipGroupCtx {
  warm: boolean;
  onOpen: () => void;
  onClose: () => void;
}

const GroupCtx = createContext<TooltipGroupCtx>({
  warm: false,
  onOpen: () => {},
  onClose: () => {},
});

/**
 * Warm-group tooltip provider: first hover waits 360 ms; subsequent sibling hovers open in 0 ms.
 */
export function TooltipGroup({ children }: { children: ReactNode }) {
  const [warm, setWarm] = useState(false);
  const cooldownRef = useRef<number | null>(null);

  const onOpen = () => {
    if (cooldownRef.current !== null) {
      window.clearTimeout(cooldownRef.current);
      cooldownRef.current = null;
    }
    setWarm(true);
  };

  const onClose = () => {
    cooldownRef.current = window.setTimeout(() => {
      setWarm(false);
      cooldownRef.current = null;
    }, 260);
  };

  return (
    <GroupCtx.Provider value={{ warm, onOpen, onClose }}>
      {children}
    </GroupCtx.Provider>
  );
}

export function Tooltip({
  label,
  shortcut,
  children,
}: {
  label: string;
  shortcut?: string;
  children: ReactNode;
}) {
  const group = useContext(GroupCtx);
  const [open, setOpen] = useState(false);
  const [instant, setInstant] = useState(false);
  const delayRef = useRef<number | null>(null);

  const handleEnter = () => {
    if (group.warm) {
      setInstant(true);
      setOpen(true);
      group.onOpen();
      return;
    }
    setInstant(false);
    delayRef.current = window.setTimeout(() => {
      setOpen(true);
      group.onOpen();
      delayRef.current = null;
    }, 360);
  };

  const handleLeave = () => {
    if (delayRef.current !== null) {
      window.clearTimeout(delayRef.current);
      delayRef.current = null;
    }
    if (open) {
      setOpen(false);
      group.onClose();
    }
  };

  return (
    <span
      className="e2-tooltip-anchor"
      onMouseEnter={handleEnter}
      onMouseLeave={handleLeave}
      onFocus={handleEnter}
      onBlur={handleLeave}
    >
      {children}
      {open && (
        <span
          role="tooltip"
          className="e2-tooltip-bubble"
          data-instant={instant ? "true" : undefined}
        >
          <span>{label}</span>
          {shortcut && <kbd className="e2-kbd e2-kbd--inverted">{shortcut}</kbd>}
        </span>
      )}
    </span>
  );
}
