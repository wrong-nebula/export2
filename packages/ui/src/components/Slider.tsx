import { usePointerDrag } from "../behaviors/usePointerDrag";

/**
 * Pointer-captured range slider built on `usePointerDrag`.
 * Supports smooth click/drag outside bounds, Shift+Arrow coarse stepping, and double-click reset.
 */
export function Slider({
  value,
  min = 0,
  max = 100,
  step = 1,
  defaultValue,
  ariaLabel,
  onChange,
}: {
  value: number;
  min?: number;
  max?: number;
  step?: number;
  defaultValue?: number;
  ariaLabel: string;
  onChange: (next: number) => void;
}) {
  const span = Math.max(1e-6, max - min);
  const pct = Math.max(0, Math.min(100, ((value - min) / span) * 100));

  const snap = (raw: number) => {
    const stepped = Math.round((raw - min) / step) * step + min;
    const clamped = Math.max(min, Math.min(max, stepped));
    return Number(clamped.toFixed(6));
  };

  const drag = usePointerDrag<HTMLDivElement>(({ x }) => {
    onChange(snap(min + x * span));
  });

  return (
    <div
      ref={drag.ref}
      className={`e2-slider ${drag.dragging ? "is-dragging" : ""}`}
      role="slider"
      tabIndex={0}
      aria-label={ariaLabel}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      onDoubleClick={() => {
        if (defaultValue !== undefined) onChange(defaultValue);
      }}
      onKeyDown={(e) => {
        const mult = e.shiftKey ? 5 : 1;
        if (e.key === "ArrowRight" || e.key === "ArrowUp") {
          e.preventDefault();
          onChange(snap(value + step * mult));
        } else if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
          e.preventDefault();
          onChange(snap(value - step * mult));
        } else if (e.key === "Home") {
          e.preventDefault();
          onChange(min);
        } else if (e.key === "End") {
          e.preventDefault();
          onChange(max);
        }
      }}
      {...drag.handlers}
    >
      <div className="e2-slider-track">
        <div className="e2-slider-fill" style={{ width: `${pct.toFixed(2)}%` }} />
      </div>
      <div className="e2-slider-thumb" style={{ left: `${pct.toFixed(2)}%` }} />
    </div>
  );
}
