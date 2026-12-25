import { useEffect, useMemo, useRef, useState } from "react";
import { Badge, Button } from "@export2/ui";
import { compileNaturalLanguage } from "../api";
import type { CompiledIntent, Operation, SavedRecipePreset } from "../types";
import { CloseIcon, CodeIcon, LayersIcon, PlusIcon, SparklesIcon, WorkbenchIcon } from "./Icons";

export interface PaletteAction {
  id: string;
  group: "Action" | "Operation" | "Fixture" | "Preset";
  label: string;
  desc: string;
  badge?: string;
  onRun: () => void;
}

const EXAMPLE_PROMPTS = [
  "make all PNGs 1:1 smart-crop WebP under 150KB with Kodak 2383",
  "develop DNG warmer, lift shadows, strip GPS, export AVIF",
  "300 dpi CMYK print prep with 3mm bleed and crop marks as PDF",
  "compress images in PPTX deck, strip doc metadata, export PDF with confidential watermark",
  "convert markdown guide to EPUB 3.0 or DOCX",
];

function looksLikeNaturalLanguage(q: string): boolean {
  const t = q.trim();
  if (t.length < 8) return false;
  return (
    t.includes(" ") ||
    /webp|avif|jxl|dng|cmyk|bleed|gps|print|pdf|docx|pptx|epub|markdown|rtf|watermark|png|svg|glb|step|kodak|crop|recolor|decimate|under/i.test(t)
  );
}

export function CommandPalette({
  open,
  onClose,
  actions,
  onApplyCompiled,
  presets,
}: {
  open: boolean;
  onClose: () => void;
  actions: PaletteAction[];
  onApplyCompiled: (compiled: CompiledIntent) => void;
  presets: SavedRecipePreset[];
}) {
  const [query, setQuery] = useState("");
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [compiled, setCompiled] = useState<CompiledIntent | null>(null);
  const [compileErr, setCompileErr] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    setQuery("");
    setSelectedIdx(0);
    setCompiled(null);
    setCompileErr(null);
    const id = window.setTimeout(() => inputRef.current?.focus(), 20);
    return () => window.clearTimeout(id);
  }, [open]);

  useEffect(() => {
    if (!open || !looksLikeNaturalLanguage(query)) {
      setCompiled(null);
      setCompileErr(null);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void compileNaturalLanguage(query)
        .then((res) => {
          if (!cancelled) {
            setCompiled(res);
            setCompileErr(null);
          }
        })
        .catch((err: unknown) => {
          if (!cancelled) {
            setCompiled(null);
            setCompileErr(err instanceof Error ? err.message : String(err));
          }
        });
    }, 90);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [open, query]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return actions.slice(0, 14);
    const tokens = q.split(/\s+/).filter(Boolean);
    return actions
      .filter((a) => {
        const hay = `${a.label} ${a.desc} ${a.group} ${a.badge ?? ""}`.toLowerCase();
        return tokens.every((tok) => hay.includes(tok));
      })
      .slice(0, 16);
  }, [actions, query]);

  useEffect(() => {
    setSelectedIdx(0);
  }, [query, compiled]);

  if (!open) return null;

  const hasCompiledRow = Boolean(compiled);
  const totalSelectable = (hasCompiledRow ? 1 : 0) + filtered.length;

  const executeSelection = (idx: number) => {
    if (hasCompiledRow && idx === 0 && compiled) {
      onApplyCompiled(compiled);
      onClose();
      return;
    }
    const item = filtered[hasCompiledRow ? idx - 1 : idx];
    if (item) {
      item.onRun();
      onClose();
    }
  };

  const compiledRule = compiled?.recipe.rules[0];
  const compiledOps: Operation[] = compiledRule?.ops ?? [];

  return (
    <div
      className="cmdk-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Export² Command Palette"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="cmdk-panel">
        <div className="cmdk-input-row">
          <SparklesIcon size={15} style={{ color: "var(--e2-accent)", flexShrink: 0 }} />
          <input
            ref={inputRef}
            className="cmdk-input"
            value={query}
            placeholder='Search ops, views, presets, or type a recipe: "make PNGs 1:1 smart-crop WebP under 150KB"'
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.preventDefault();
                onClose();
              } else if (e.key === "ArrowDown") {
                e.preventDefault();
                if (totalSelectable > 0) {
                  setSelectedIdx((i) => (i + 1) % totalSelectable);
                }
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                if (totalSelectable > 0) {
                  setSelectedIdx((i) => (i - 1 + totalSelectable) % totalSelectable);
                }
              } else if (e.key === "Enter") {
                e.preventDefault();
                executeSelection(selectedIdx);
              }
            }}
          />
          <kbd className="cmdk-kbd">ESC</kbd>
          <Button variant="ghost" size="icon" aria-label="Close palette" onClick={onClose}>
            <CloseIcon size={13} />
          </Button>
        </div>

        <div className="cmdk-body">
          {!query.trim() && (
            <div className="cmdk-prompt-examples">
              <div className="cmdk-section-label">
                Plain-English Recipe Compiler (offline export2-wasm)
              </div>
              <div className="cmdk-example-chips">
                {EXAMPLE_PROMPTS.map((sample) => (
                  <button
                    key={sample}
                    type="button"
                    className="cmdk-example-chip"
                    onClick={() => setQuery(sample)}
                  >
                    <CodeIcon size={11} />
                    <span>{sample}</span>
                  </button>
                ))}
              </div>
            </div>
          )}

          {compileErr && (
            <div style={{ padding: "6px 12px", fontSize: 11.5, color: "var(--e2-danger)" }}>
              {compileErr}
            </div>
          )}

          {compiled && (
            <button
              type="button"
              className={`cmdk-compiled-card ${selectedIdx === 0 ? "selected" : ""}`}
              onMouseEnter={() => setSelectedIdx(0)}
              onClick={() => executeSelection(0)}
            >
              <div className="cmdk-compiled-head">
                <span style={{ display: "inline-flex", alignItems: "center", gap: 6, fontWeight: 600 }}>
                  <SparklesIcon size={13} />
                  Apply Compiled Recipe
                </span>
                <div style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
                  {compiledRule?.export.format && (
                    <Badge tone="accent">{compiledRule.export.format.toUpperCase()}</Badge>
                  )}
                  {(compiledRule?.exports?.length ?? 0) > 0 && (
                    <Badge tone="ok">+{compiledRule?.exports?.length} fan-out</Badge>
                  )}
                  <kbd className="cmdk-kbd">↵</kbd>
                </div>
              </div>
              <div className="cmdk-compiled-summary">{compiled.summary}</div>
              <div className="cmdk-compiled-ops">
                {compiledOps.map((op, i) => (
                  <Badge key={`${op.op}-${i}`}>{op.op}</Badge>
                ))}
                {compiledOps.length === 0 && <Badge>pass-through</Badge>}
              </div>
            </button>
          )}

          {filtered.length > 0 && (
            <div className="cmdk-list" role="listbox" aria-label="Command palette results">
              <div className="cmdk-section-label">
                {query.trim()
                  ? `Matches (${filtered.length})`
                  : `Quick Actions, Operations & ${presets.length} Presets`}
              </div>
              {filtered.map((item, i) => {
                const flatIdx = hasCompiledRow ? i + 1 : i;
                const active = flatIdx === selectedIdx;
                return (
                  <button
                    key={item.id}
                    type="button"
                    role="option"
                    aria-selected={active}
                    className={`cmdk-item ${active ? "selected" : ""}`}
                    onMouseEnter={() => setSelectedIdx(flatIdx)}
                    onClick={() => executeSelection(flatIdx)}
                  >
                    <span className="cmdk-item-icon">
                      {item.group === "Operation" ? (
                        <PlusIcon size={12} />
                      ) : item.group === "Preset" ? (
                        <LayersIcon size={12} />
                      ) : (
                        <WorkbenchIcon size={12} />
                      )}
                    </span>
                    <span className="cmdk-item-copy">
                      <span className="cmdk-item-label">{item.label}</span>
                      <span className="cmdk-item-desc">{item.desc}</span>
                    </span>
                    <span className="cmdk-item-right">
                      {item.badge && <Badge>{item.badge}</Badge>}
                      <span className="cmdk-group-tag">{item.group}</span>
                    </span>
                  </button>
                );
              })}
            </div>
          )}

          {!compiled && filtered.length === 0 && (
            <div style={{ padding: "22px 14px", textAlign: "center", fontSize: 12, color: "var(--e2-ink-muted)" }}>
              No matching commands. Keep typing a sentence to compile a recipe directly via export2-wasm.
            </div>
          )}
        </div>

        <div className="cmdk-footer">
          <span>↑↓ navigate · ↵ run or apply · Esc close</span>
          <span className="mono">export2 make &quot;...&quot;</span>
        </div>
      </div>
    </div>
  );
}
