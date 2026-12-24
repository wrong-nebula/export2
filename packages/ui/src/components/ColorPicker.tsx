import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { usePointerDrag } from "../behaviors/usePointerDrag";
import { usePopup } from "../behaviors/usePopup";
import { NenIcon } from "../icons";

export const STUDIO_COLOR_TILES: { name: string; hex: string }[] = [
  { name: "Signal Red", hex: "#e11d48" },
  { name: "Coral", hex: "#f97316" },
  { name: "Amber", hex: "#d97706" },
  { name: "Gold", hex: "#eab308" },
  { name: "Emerald", hex: "#16a34a" },
  { name: "Teal", hex: "#0d9488" },
  { name: "Sky", hex: "#0284c7" },
  { name: "Cobalt", hex: "#1d4ed8" },
  { name: "Indigo", hex: "#4f46e5" },
  { name: "Violet", hex: "#7c3aed" },
  { name: "Fuchsia", hex: "#c026d3" },
  { name: "Rose", hex: "#fb7185" },
  { name: "Ink", hex: "#161614" },
  { name: "Slate", hex: "#475569" },
  { name: "Stone", hex: "#a8a29e" },
  { name: "White", hex: "#ffffff" },
];

type ColorMode = "hex" | "rgb" | "hsl";

const STORAGE_KEY = "export2.customColorTiles";

function loadSavedTiles(): string[] {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (Array.isArray(parsed)) {
      return parsed
        .filter((x): x is string => typeof x === "string" && /^#[0-9a-f]{6}$/i.test(x))
        .slice(0, 12);
    }
  } catch {
    // ignore
  }
  return [];
}

function saveCustomTiles(tiles: string[]): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(tiles.slice(0, 12)));
  } catch {
    // ignore
  }
}

interface Hsv {
  h: number;
  s: number;
  v: number;
}

function clamp(n: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, n));
}

function parseColorToRgb(raw: string): [number, number, number] {
  const s = raw.trim().toLowerCase();
  const named: Record<string, [number, number, number]> = {
    red: [255, 0, 0],
    blue: [0, 0, 255],
    green: [0, 128, 0],
    white: [255, 255, 255],
    black: [0, 0, 0],
    yellow: [255, 255, 0],
    cyan: [0, 255, 255],
    magenta: [255, 0, 255],
    orange: [255, 165, 0],
    purple: [128, 0, 128],
  };
  if (named[s]) return named[s];
  const hex = s.replace(/^#/, "");
  if (hex.length === 3 && /^[0-9a-f]{3}$/.test(hex)) {
    return [
      Number.parseInt(hex[0] + hex[0], 16),
      Number.parseInt(hex[1] + hex[1], 16),
      Number.parseInt(hex[2] + hex[2], 16),
    ];
  }
  if (hex.length >= 6 && /^[0-9a-f]{6}/.test(hex)) {
    return [
      Number.parseInt(hex.slice(0, 2), 16),
      Number.parseInt(hex.slice(2, 4), 16),
      Number.parseInt(hex.slice(4, 6), 16),
    ];
  }
  return [29, 78, 216];
}

function rgbToHex(r: number, g: number, b: number): string {
  const to2 = (n: number) =>
    clamp(Math.round(n), 0, 255).toString(16).padStart(2, "0");
  return `#${to2(r)}${to2(g)}${to2(b)}`;
}

function rgbToHsv(r: number, g: number, b: number): Hsv {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const d = max - min;
  let h = 0;
  if (d > 1e-5) {
    if (max === rn) h = ((gn - bn) / d) % 6;
    else if (max === gn) h = (bn - rn) / d + 2;
    else h = (rn - gn) / d + 4;
    h *= 60;
    if (h < 0) h += 360;
  }
  return { h, s: max <= 1e-5 ? 0 : d / max, v: max };
}

function hsvToRgb(h: number, s: number, v: number): [number, number, number] {
  const hh = ((h % 360) + 360) % 360;
  const c = v * s;
  const x = c * (1 - Math.abs(((hh / 60) % 2) - 1));
  const m = v - c;
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  if (hh < 60) [r1, g1, b1] = [c, x, 0];
  else if (hh < 120) [r1, g1, b1] = [x, c, 0];
  else if (hh < 180) [r1, g1, b1] = [0, c, x];
  else if (hh < 240) [r1, g1, b1] = [0, x, c];
  else if (hh < 300) [r1, g1, b1] = [x, 0, c];
  else [r1, g1, b1] = [c, 0, x];
  return [
    Math.round((r1 + m) * 255),
    Math.round((g1 + m) * 255),
    Math.round((b1 + m) * 255),
  ];
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const d = max - min;
  const l = (max + min) / 2;
  if (d < 1e-5) return [0, 0, Math.round(l * 100)];
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h =
    max === rn ? ((gn - bn) / d) % 6 : max === gn ? (bn - rn) / d + 2 : (rn - gn) / d + 4;
  h *= 60;
  if (h < 0) h += 360;
  return [Math.round(h), Math.round(s * 100), Math.round(l * 100)];
}

function hslToRgb(h: number, sPct: number, lPct: number): [number, number, number] {
  const hh = ((h % 360) + 360) % 360;
  const s = clamp(sPct / 100, 0, 1);
  const l = clamp(lPct / 100, 0, 1);
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((hh / 60) % 2) - 1));
  const m = l - c / 2;
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  if (hh < 60) [r1, g1, b1] = [c, x, 0];
  else if (hh < 120) [r1, g1, b1] = [x, c, 0];
  else if (hh < 180) [r1, g1, b1] = [0, c, x];
  else if (hh < 240) [r1, g1, b1] = [0, x, c];
  else if (hh < 300) [r1, g1, b1] = [x, 0, c];
  else [r1, g1, b1] = [c, 0, x];
  return [
    Math.round((r1 + m) * 255),
    Math.round((g1 + m) * 255),
    Math.round((b1 + m) * 255),
  ];
}

/**
 * Studio ColorPicker built on `usePopup` + `usePointerDrag`:
 * - Origin-aware portal popover (never clipped by scroll rails)
 * - 2D SV pad & rainbow Hue bar with pointer capture + keyboard arrow stepping
 * - Previous / Current split compare chip (click Previous to revert)
 * - HEX / RGB / HSL numeric mode switcher + Copy hex + Eyedropper
 * - Asset palette, 16 curated studio tiles, and persistent Saved tiles (add & remove)
 */
export function ColorPicker({
  value,
  label,
  assetColors = [],
  onChange,
  onRequestCanvasPick,
}: {
  value: string;
  label: string;
  assetColors?: string[];
  onChange: (hex: string) => void;
  onRequestCanvasPick?: () => void;
}) {
  const popup = usePopup<HTMLButtonElement, HTMLDivElement>({
    align: "end",
    estimatedWidth: 276,
    estimatedHeight: 416,
  });

  const [mode, setMode] = useState<ColorMode>("hex");
  const [copied, setCopied] = useState(false);
  const [openedColor, setOpenedColor] = useState<string>(value);
  const [savedTiles, setSavedTiles] = useState<string[]>(() => loadSavedTiles());
  const [hsv, setHsv] = useState<Hsv>(() => {
    const [r, g, b] = parseColorToRgb(value);
    return rgbToHsv(r, g, b);
  });

  useEffect(() => {
    const [r, g, b] = parseColorToRgb(value);
    const next = rgbToHsv(r, g, b);
    setHsv((prev) => ({
      h: next.s < 0.01 ? prev.h : next.h,
      s: next.s,
      v: next.v,
    }));
  }, [value]);

  const commitHsv = (next: Hsv) => {
    setHsv(next);
    const [r, g, b] = hsvToRgb(next.h, next.s, next.v);
    onChange(rgbToHex(r, g, b));
  };

  const svDrag = usePointerDrag<HTMLDivElement>(({ x, y }) => {
    commitHsv({ h: hsv.h, s: x, v: 1 - y });
  });

  const hueDrag = usePointerDrag<HTMLDivElement>(({ x }) => {
    commitHsv({ h: x * 360, s: hsv.s, v: hsv.v });
  });

  const [pr, pg, pb] = parseColorToRgb(value);
  const displayHex = rgbToHex(pr, pg, pb);
  const [hslH, hslS, hslL] = rgbToHsl(pr, pg, pb);
  const pureHueHex = (() => {
    const [r, g, b] = hsvToRgb(hsv.h, 1, 1);
    return rgbToHex(r, g, b);
  })();
  const prevRgb = parseColorToRgb(openedColor);
  const prevHex = rgbToHex(prevRgb[0], prevRgb[1], prevRgb[2]);

  const handleToggle = () => {
    if (!popup.open) {
      setOpenedColor(displayHex);
    }
    popup.toggle();
  };

  const handleEyedropper = async () => {
    type EyeDropperCtor = new () => { open: () => Promise<{ sRGBHex: string }> };
    const NativeEyeDropper = (window as unknown as { EyeDropper?: EyeDropperCtor }).EyeDropper;
    if (onRequestCanvasPick) {
      popup.close();
      onRequestCanvasPick();
      return;
    }
    if (NativeEyeDropper) {
      try {
        const result = await new NativeEyeDropper().open();
        onChange(result.sRGBHex.toLowerCase());
        popup.close();
      } catch {
        // cancelled
      }
    }
  };

  const handleCopyHex = async () => {
    try {
      await navigator.clipboard.writeText(displayHex);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1200);
    } catch {
      // ignore
    }
  };

  const handleSaveTile = () => {
    setSavedTiles((prev) => {
      if (prev.includes(displayHex)) return prev;
      const next = [displayHex, ...prev].slice(0, 8);
      saveCustomTiles(next);
      return next;
    });
  };

  const handleRemoveSavedTile = (hex: string) => {
    setSavedTiles((prev) => {
      const next = prev.filter((item) => item !== hex);
      saveCustomTiles(next);
      return next;
    });
  };

  const uniqueAssetColors = assetColors.slice(0, 8);

  return (
    <div className="e2-color-field">
      <button
        ref={popup.triggerRef}
        type="button"
        className="e2-color-trigger"
        aria-label={`${label} color picker (${displayHex})`}
        aria-expanded={popup.open}
        onClick={handleToggle}
      >
        <span className="e2-color-trigger-fill" style={{ background: displayHex }} />
      </button>
      <input
        className="e2-input e2-mono"
        aria-label={`${label} hex value`}
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />

      {popup.open &&
        createPortal(
          <div
            ref={popup.contentRef}
            className="e2-popover e2-color-popover"
            role="dialog"
            aria-label={`${label} color picker`}
            style={{
              top: popup.position.top,
              left: popup.position.left,
              transformOrigin: popup.position.transformOrigin,
            }}
          >
            {/* Header: Previous | Current compare chip + HEX/RGB/HSL mode */}
            <div className="e2-cp-header">
              <div className="e2-cp-compare" title="Click left half to revert to previous color">
                <button
                  type="button"
                  className="e2-cp-compare-half"
                  style={{ background: prevHex }}
                  aria-label={`Revert to previous color ${prevHex}`}
                  onClick={() => onChange(prevHex)}
                />
                <span
                  className="e2-cp-compare-half"
                  style={{ background: displayHex }}
                  aria-hidden="true"
                />
              </div>

              <div className="e2-cp-mode-group" role="group" aria-label="Color format">
                {(["hex", "rgb", "hsl"] as ColorMode[]).map((m) => (
                  <button
                    key={m}
                    type="button"
                    className={`e2-cp-mode-btn ${mode === m ? "is-active" : ""}`}
                    onClick={() => setMode(m)}
                  >
                    {m.toUpperCase()}
                  </button>
                ))}
              </div>
            </div>

            {/* 2D Saturation / Value pad */}
            <div
              ref={svDrag.ref}
              className={`e2-cp-sv-pad ${svDrag.dragging ? "is-dragging" : ""}`}
              style={{ backgroundColor: pureHueHex }}
              role="slider"
              tabIndex={0}
              aria-label="Saturation and brightness"
              aria-valuetext={`${Math.round(hsv.s * 100)}% saturation, ${Math.round(hsv.v * 100)}% brightness`}
              onKeyDown={(e) => {
                const step = e.shiftKey ? 0.1 : 0.02;
                if (e.key === "ArrowRight") {
                  e.preventDefault();
                  commitHsv({ ...hsv, s: clamp(hsv.s + step, 0, 1) });
                } else if (e.key === "ArrowLeft") {
                  e.preventDefault();
                  commitHsv({ ...hsv, s: clamp(hsv.s - step, 0, 1) });
                } else if (e.key === "ArrowUp") {
                  e.preventDefault();
                  commitHsv({ ...hsv, v: clamp(hsv.v + step, 0, 1) });
                } else if (e.key === "ArrowDown") {
                  e.preventDefault();
                  commitHsv({ ...hsv, v: clamp(hsv.v - step, 0, 1) });
                }
              }}
              {...svDrag.handlers}
            >
              <div className="e2-cp-sv-white" />
              <div className="e2-cp-sv-black" />
              <div
                className="e2-cp-sv-thumb"
                style={{
                  left: `${(hsv.s * 100).toFixed(2)}%`,
                  top: `${((1 - hsv.v) * 100).toFixed(2)}%`,
                  background: displayHex,
                }}
              />
            </div>

            {/* Rainbow Hue slider */}
            <div
              ref={hueDrag.ref}
              className={`e2-cp-hue-bar ${hueDrag.dragging ? "is-dragging" : ""}`}
              role="slider"
              tabIndex={0}
              aria-label="Hue"
              aria-valuemin={0}
              aria-valuemax={360}
              aria-valuenow={Math.round(hsv.h)}
              onKeyDown={(e) => {
                const step = e.shiftKey ? 15 : 3;
                if (e.key === "ArrowRight" || e.key === "ArrowUp") {
                  e.preventDefault();
                  commitHsv({ ...hsv, h: (hsv.h + step) % 360 });
                } else if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
                  e.preventDefault();
                  commitHsv({ ...hsv, h: (hsv.h - step + 360) % 360 });
                }
              }}
              {...hueDrag.handlers}
            >
              <div
                className="e2-cp-hue-thumb"
                style={{
                  left: `${((hsv.h / 360) * 100).toFixed(2)}%`,
                  background: pureHueHex,
                }}
              />
            </div>

            {/* Format-aware numeric inputs + Copy + Eyedropper + Save */}
            <div className="e2-cp-inputs-row">
              {mode === "hex" && (
                <input
                  className="e2-input e2-mono"
                  value={value}
                  onChange={(e) => onChange(e.target.value)}
                  aria-label="Hex color"
                />
              )}

              {mode === "rgb" && (
                <div className="e2-cp-triple">
                  {(
                    [
                      ["R", pr, (v: number) => onChange(rgbToHex(v, pg, pb))],
                      ["G", pg, (v: number) => onChange(rgbToHex(pr, v, pb))],
                      ["B", pb, (v: number) => onChange(rgbToHex(pr, pg, v))],
                    ] as const
                  ).map(([ch, num, set]) => (
                    <label key={ch} className="e2-cp-ch">
                      <span>{ch}</span>
                      <input
                        type="number"
                        min={0}
                        max={255}
                        className="e2-input e2-num"
                        value={num}
                        onChange={(e) => set(clamp(Number(e.target.value) || 0, 0, 255))}
                      />
                    </label>
                  ))}
                </div>
              )}

              {mode === "hsl" && (
                <div className="e2-cp-triple">
                  {(
                    [
                      [
                        "H",
                        hslH,
                        360,
                        (v: number) => {
                          const [r, g, b] = hslToRgb(v, hslS, hslL);
                          onChange(rgbToHex(r, g, b));
                        },
                      ],
                      [
                        "S",
                        hslS,
                        100,
                        (v: number) => {
                          const [r, g, b] = hslToRgb(hslH, v, hslL);
                          onChange(rgbToHex(r, g, b));
                        },
                      ],
                      [
                        "L",
                        hslL,
                        100,
                        (v: number) => {
                          const [r, g, b] = hslToRgb(hslH, hslS, v);
                          onChange(rgbToHex(r, g, b));
                        },
                      ],
                    ] as const
                  ).map(([ch, num, maxVal, set]) => (
                    <label key={ch} className="e2-cp-ch">
                      <span>{ch}</span>
                      <input
                        type="number"
                        min={0}
                        max={maxVal}
                        className="e2-input e2-num"
                        value={num}
                        onChange={(e) => set(clamp(Number(e.target.value) || 0, 0, maxVal))}
                      />
                    </label>
                  ))}
                </div>
              )}

              <div className="e2-cp-action-btns">
                <button
                  type="button"
                  className="e2-btn e2-btn--icon"
                  title={copied ? "Copied hex" : `Copy ${displayHex}`}
                  aria-label="Copy hex color"
                  onClick={() => void handleCopyHex()}
                >
                  {copied ? (
                    <NenIcon name="apply" size={14} color="var(--e2-ok)" />
                  ) : (
                    <NenIcon name="duplicate" size={14} animate="hover" />
                  )}
                </button>
                <button
                  type="button"
                  className="e2-btn e2-btn--icon"
                  title="Pick color from canvas"
                  aria-label="Pick color from canvas"
                  onClick={() => void handleEyedropper()}
                >
                  <NenIcon name="eyedropper" size={14} animate="hover" />
                </button>
                <button
                  type="button"
                  className="e2-btn e2-btn--icon"
                  title="Save color to custom tiles"
                  aria-label="Save color to custom tiles"
                  onClick={handleSaveTile}
                >
                  <NenIcon name="node-add" size={14} animate="hover" />
                </button>
              </div>
            </div>

            {uniqueAssetColors.length > 0 && (
              <div className="e2-cp-section">
                <div className="e2-cp-section-label">Asset palette</div>
                <div className="e2-cp-tile-grid">
                  {uniqueAssetColors.map((hex) => (
                    <button
                      key={hex}
                      type="button"
                      className={`e2-cp-tile ${displayHex === hex.toLowerCase() ? "is-active" : ""}`}
                      style={{ background: hex }}
                      title={hex}
                      aria-label={`Select asset color ${hex}`}
                      onClick={() => onChange(hex)}
                    />
                  ))}
                </div>
              </div>
            )}

            <div className="e2-cp-section">
              <div className="e2-cp-section-label">Color presets</div>
              <div className="e2-cp-tile-grid">
                {STUDIO_COLOR_TILES.map((tile) => (
                  <button
                    key={tile.hex}
                    type="button"
                    className={`e2-cp-tile ${displayHex === tile.hex ? "is-active" : ""}`}
                    style={{ background: tile.hex }}
                    title={`${tile.name} (${tile.hex})`}
                    aria-label={`${tile.name} ${tile.hex}`}
                    onClick={() => onChange(tile.hex)}
                  />
                ))}
              </div>
            </div>

            {savedTiles.length > 0 && (
              <div className="e2-cp-section">
                <div className="e2-cp-section-label">Saved tiles</div>
                <div className="e2-cp-tile-grid">
                  {savedTiles.map((hex) => (
                    <div key={hex} className="e2-cp-saved-wrap">
                      <button
                        type="button"
                        className={`e2-cp-tile ${displayHex === hex ? "is-active" : ""}`}
                        style={{ background: hex }}
                        title={`Saved ${hex}`}
                        aria-label={`Select saved color ${hex}`}
                        onClick={() => onChange(hex)}
                      />
                      <button
                        type="button"
                        className="e2-cp-saved-remove"
                        aria-label={`Remove saved color ${hex}`}
                        onClick={() => handleRemoveSavedTile(hex)}
                      >
                        ×
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>,
          document.body,
        )}
    </div>
  );
}
