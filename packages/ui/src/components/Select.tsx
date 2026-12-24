import { createPortal } from "react-dom";
import { usePopup } from "../behaviors/usePopup";
import { createRovingKeyHandler } from "../behaviors/useRovingFocus";
import { CustomNenIcon, NenIcon } from "../icons";

export interface SelectOption<T extends string> {
  value: T;
  label: string;
  hint?: string;
}

/**
 * Custom accessible Select replacing native OS `<select>` elements.
 * Built on `usePopup` + roving arrow keyboard navigation.
 */
export function Select<T extends string>({
  value,
  options,
  onChange,
  ariaLabel,
  className = "",
}: {
  value: T;
  options: SelectOption<T>[];
  onChange: (next: T) => void;
  ariaLabel?: string;
  className?: string;
}) {
  const popup = usePopup<HTMLButtonElement, HTMLDivElement>({
    align: "start",
    estimatedWidth: 180,
    estimatedHeight: options.length * 32 + 12,
  });

  const selected = options.find((o) => o.value === value) ?? options[0];
  const selectedIndex = Math.max(
    0,
    options.findIndex((o) => o.value === value),
  );

  const onKeyDown = createRovingKeyHandler(
    options.length,
    selectedIndex,
    (idx) => {
      const next = options[idx];
      if (next) onChange(next.value);
    },
    { orientation: "vertical" },
  );

  return (
    <>
      <button
        ref={popup.triggerRef}
        type="button"
        className={`e2-select-trigger ${className}`.trim()}
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={popup.open}
        onClick={popup.toggle}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            if (!popup.open) {
              e.preventDefault();
              popup.setOpen(true);
            } else {
              onKeyDown(e);
            }
          }
        }}
      >
        <span className="e2-select-value">{selected?.label ?? value}</span>
        <CustomNenIcon
          name="chevron-down"
          size={13}
          className={`e2-select-chevron ${popup.open ? "is-open" : ""}`}
        />
      </button>

      {popup.open &&
        createPortal(
          <div
            ref={popup.contentRef}
            role="listbox"
            className="e2-popover e2-select-list"
            style={{
              top: popup.position.top,
              left: popup.position.left,
              minWidth: popup.triggerRef.current?.offsetWidth ?? 160,
              transformOrigin: popup.position.transformOrigin,
            }}
            onKeyDown={onKeyDown}
          >
            {options.map((opt) => {
              const active = opt.value === value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  role="option"
                  aria-selected={active}
                  className={`e2-select-option ${active ? "is-active" : ""}`}
                  onClick={() => {
                    onChange(opt.value);
                    popup.close();
                  }}
                >
                  <span>{opt.label}</span>
                  {active && <NenIcon name="apply" size={14} />}
                </button>
              );
            })}
          </div>,
          document.body,
        )}
    </>
  );
}
