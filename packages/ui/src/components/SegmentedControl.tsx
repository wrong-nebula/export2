import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createRovingKeyHandler } from "../behaviors/useRovingFocus";
import { Tooltip } from "./Tooltip";

export interface SegmentOption<T extends string> {
  value: T;
  label: string;
  icon?: ReactNode;
  shortcut?: string;
}

/**
 * Duplicated `clip-path` segmented control:
 * - Renders an active-styled overlay clipped to the selected button so ink & background wipe seamlessly
 * - Supports roving arrow keys and `instant` mode (0ms) for keyboard-initiated switches
 */
export function SegmentedControl<T extends string>({
  options,
  value,
  onChange,
  instant = false,
  ariaLabel,
}: {
  options: SegmentOption<T>[];
  value: T;
  onChange: (next: T, viaKeyboard: boolean) => void;
  instant?: boolean;
  ariaLabel: string;
}) {
  const trackRef = useRef<HTMLDivElement>(null);
  const btnRefs = useRef<Record<string, HTMLButtonElement | null>>({});
  const [clipPath, setClipPath] = useState("inset(0 100% 0 0 round 6px)");

  useLayoutEffect(() => {
    const update = () => {
      const track = trackRef.current;
      const btn = btnRefs.current[value];
      if (!track || !btn) return;
      const trackRect = track.getBoundingClientRect();
      const btnRect = btn.getBoundingClientRect();
      if (trackRect.width <= 0) return;
      const leftPx = Math.max(0, btnRect.left - trackRect.left);
      const rightPx = Math.max(0, trackRect.right - btnRect.right);
      setClipPath(`inset(0 ${rightPx.toFixed(1)}px 0 ${leftPx.toFixed(1)}px round 6px)`);
    };
    update();
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, [value, options.length]);

  const activeIndex = Math.max(
    0,
    options.findIndex((o) => o.value === value),
  );
  const onKeyDown = createRovingKeyHandler(options.length, activeIndex, (idx) => {
    const target = options[idx];
    if (target) {
      onChange(target.value, true);
      btnRefs.current[target.value]?.focus();
    }
  });

  return (
    <nav className="e2-segmented" aria-label={ariaLabel} onKeyDown={onKeyDown}>
      <div className="e2-segmented-track" ref={trackRef}>
        {options.map((opt) => {
          const btn = (
            <button
              ref={(el) => {
                btnRefs.current[opt.value] = el;
              }}
              type="button"
              className="e2-segmented-btn"
              aria-pressed={value === opt.value}
              onClick={() => onChange(opt.value, false)}
            >
              {opt.icon}
              {opt.label}
            </button>
          );
          return opt.shortcut ? (
            <Tooltip key={opt.value} label={opt.label} shortcut={opt.shortcut}>
              {btn}
            </Tooltip>
          ) : (
            <span key={opt.value}>{btn}</span>
          );
        })}
      </div>
      <div
        className={`e2-segmented-overlay ${instant ? "is-instant" : ""}`}
        style={{ clipPath }}
        aria-hidden="true"
      >
        {options.map((opt) => (
          <span key={opt.value} className="e2-segmented-btn">
            {opt.icon}
            {opt.label}
          </span>
        ))}
      </div>
    </nav>
  );
}
