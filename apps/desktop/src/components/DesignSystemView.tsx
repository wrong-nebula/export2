import { useMemo, useState } from "react";
import {
  Badge,
  Button,
  ColorPicker,
  Input,
  Kbd,
  MorphButton,
  NEN_ICON_CATALOG,
  NEN_ICON_CATEGORIES,
  Pill,
  Popover,
  SegmentedControl,
  Select,
  Slider,
  STUDIO_COLOR_TILES,
  STUDIO_ICON_MOTION,
  StudioIcon,
  Tooltip,
  type StudioIconAnimate,
  type StudioIconName,
  type StudioIconVariant,
} from "@export2/ui";

const EXPORT2_ACTIVE_ICONS: StudioIconName[] = [
  "modifier-stack",
  "outliner",
  "ungroup",
  "base-color",
  "color-wheels",
  "eyedropper",
  "solid",
  "image-texture",
  "keyframe",
  "collection",
  "planner",
  "component",
  "import",
  "export",
  "duplicate",
  "apply",
  "split-viewport",
  "edge-slide",
  "scale",
  "render-region",
  "denoise-quality",
  "visibility",
  "delete",
  "sun-light",
];

const BEHAVIORS: {
  name: string;
  role: string;
  icon: StudioIconName;
  signature: string;
  summary: string;
}[] = [
  {
    name: "usePopup",
    role: "Overlay",
    icon: "overlays",
    signature: "usePopup({ align, estimatedWidth, estimatedHeight })",
    summary:
      "Viewport-clamped fixed portal with auto vertical/horizontal flip, origin-aware transform-origin, Escape dismissal, and trigger focus restoration.",
  },
  {
    name: "usePointerDrag",
    role: "Gesture",
    icon: "move",
    signature: "usePointerDrag(({ x, y }) => void)",
    summary:
      "Multi-touch-safe 1D/2D pointer capture powering ColorPicker SV/Hue pads, Sliders, Comparison Slider, and 3D Orbit viewport.",
  },
  {
    name: "createRovingKeyHandler",
    role: "Keyboard",
    icon: "hotkeys",
    signature: "createRovingKeyHandler(count, active, onSelect)",
    summary:
      "Arrow, Home, and End keyboard roving across SegmentedControl tabs, custom Select listboxes, and toolbar groups.",
  },
  {
    name: "useToastQueue",
    role: "Feedback",
    icon: "annotate",
    signature: "toast.push(text, { tone, actionLabel, onAction })",
    summary:
      "Sonner-inspired toast stack with hover pause, tab-visibility pause, invisible gap bridge, and reversible Undo snapshots.",
  },
];

const SURFACE_LADDER = [
  { token: "--e2-bg-canvas", label: "Canvas", role: "App backdrop" },
  { token: "--e2-bg-rail", label: "Rail", role: "Sidebars" },
  { token: "--e2-bg-surface", label: "Surface", role: "Cards & chrome" },
  { token: "--e2-bg-subtle", label: "Subtle", role: "Tracks & wells" },
  { token: "--e2-bg-elevated", label: "Elevated", role: "Active pills" },
];

const SEMANTIC_TOKENS = [
  { token: "--e2-ink", label: "Ink", role: "Primary text" },
  { token: "--e2-ink-secondary", label: "Secondary", role: "Labels" },
  { token: "--e2-ink-muted", label: "Muted", role: "Captions" },
  { token: "--e2-border", label: "Border", role: "1px hairlines" },
  { token: "--e2-border-strong", label: "Border Strong", role: "Controls" },
  { token: "--e2-accent", label: "Accent", role: "Primary CTA" },
  { token: "--e2-ok", label: "Success", role: "Delta / live" },
  { token: "--e2-danger", label: "Danger", role: "Destructive" },
  { token: "--e2-accent-soft", label: "Accent Soft", role: "Selection fill" },
];

const MOTION_TOKENS = [
  { token: "--e2-ease-out", value: "cubic-bezier(0.23, 1, 0.32, 1)", use: "Entrances, pills, presses" },
  { token: "--e2-ease-in-out", value: "cubic-bezier(0.77, 0, 0.175, 1)", use: "On-screen morphs" },
  { token: "--e2-ease-drawer", value: "cubic-bezier(0.32, 0.72, 0, 1)", use: "Sheets & popovers" },
];

export function DesignSystemView({
  iconVariant,
  onChangeIconVariant,
  onTriggerToast,
}: {
  iconVariant: StudioIconVariant;
  onChangeIconVariant: (next: StudioIconVariant) => void;
  onTriggerToast: (text: string, tone: "neutral" | "ok" | "error") => void;
}) {
  const [demoColor, setDemoColor] = useState("#1d4ed8");
  const [demoMode, setDemoMode] = useState<"fit" | "fill" | "exact">("fit");
  const [demoSegment, setDemoSegment] = useState<"raster" | "vector" | "3d">("vector");
  const [demoSlider, setDemoSlider] = useState(64);
  const [morphed, setMorphed] = useState(false);

  const [iconQuery, setIconQuery] = useState("");
  const [iconCategory, setIconCategory] = useState<string>("Export² Set");
  const [iconSize, setIconSize] = useState<"16" | "20" | "24">("20");
  const [iconMotion, setIconMotion] = useState<StudioIconAnimate>("hover");

  const filteredIcons = useMemo(() => {
    const q = iconQuery.trim().toLowerCase();
    if (q) {
      return NEN_ICON_CATALOG.filter(
        (item) =>
          item.id.includes(q) ||
          item.label.toLowerCase().includes(q) ||
          item.category.toLowerCase().includes(q) ||
          item.apps.toLowerCase().includes(q),
      );
    }
    if (iconCategory === "Export² Set") {
      return EXPORT2_ACTIVE_ICONS.map(
        (id) =>
          NEN_ICON_CATALOG.find((item) => item.id === id) ?? {
            id,
            category: "Export²",
            apps: "Export²",
            label: id,
          },
      );
    }
    if (iconCategory === "All") {
      return NEN_ICON_CATALOG;
    }
    return NEN_ICON_CATALOG.filter((item) => item.category === iconCategory);
  }, [iconQuery, iconCategory]);

  const copySnippet = async (text: string, feedback: string) => {
    try {
      await navigator.clipboard.writeText(text);
      onTriggerToast(feedback, "ok");
    } catch {
      onTriggerToast(feedback, "neutral");
    }
  };

  return (
    <main className="single-page ds-page">
      {/* Header */}
      <header className="ds-hero">
        <div className="ds-hero-copy">
          <div className="ds-hero-title-row">
            <h1 className="page-title">@export2/ui</h1>
            <Badge tone="accent">v0.1.0</Badge>
            <Badge>Zero Runtime Deps</Badge>
            <Badge tone="ok">256 NEN Icons</Badge>
          </div>
        </div>

        <div className="ds-hero-controls">
          <span className="ds-control-caption">Global icon style</span>
          <SegmentedControl<StudioIconVariant>
            ariaLabel="Global icon corner style"
            value={iconVariant}
            onChange={(v) => onChangeIconVariant(v)}
            options={[
              {
                value: "rounded",
                label: "Rounded",
                icon: <StudioIcon name="component" variant="rounded" size={14} />,
              },
              {
                value: "sharp",
                label: "Sharp",
                icon: <StudioIcon name="component" variant="sharp" size={14} />,
              },
            ]}
          />
        </div>
      </header>

      {/* Section 1: NEN Studio Icons Specimen */}
      <section className="ds-section">
        <div className="ds-section-head">
          <div className="ds-section-title">
            <StudioIcon name="component" variant={iconVariant} size={15} />
            <h2>1. NEN Studio Icons</h2>
            <Badge>{filteredIcons.length} shown</Badge>
          </div>
          <span className="mono ds-section-path">
            packages/ui/src/icons · 24×24 · stroke 2 · currentColor
          </span>
        </div>

        <div className="ds-icon-specimen">
          <div className="ds-icon-toolbar">
            <div className="ds-icon-search">
              <StudioIcon name="search" variant={iconVariant} size={14} className="ds-icon-search-glyph" />
              <Input
                value={iconQuery}
                onChange={(e) => setIconQuery(e.target.value)}
                placeholder="Search 256 icons (e.g. extrude, eyedropper, keyframe, shader)…"
                aria-label="Search NEN icons"
              />
            </div>

            <div className="ds-icon-toolbar-controls">
              <SegmentedControl<StudioIconAnimate>
                ariaLabel="Icon motion mode"
                value={iconMotion}
                onChange={(v) => setIconMotion(v)}
                options={[
                  { value: "none", label: "Static" },
                  { value: "hover", label: "Hover" },
                  { value: "active", label: "Active" },
                ]}
              />
              <SegmentedControl<"16" | "20" | "24">
                ariaLabel="Icon preview size"
                value={iconSize}
                onChange={(v) => setIconSize(v)}
                options={[
                  { value: "16", label: "16" },
                  { value: "20", label: "20" },
                  { value: "24", label: "24" },
                ]}
              />
            </div>
          </div>

          <div className="ds-icon-cats" role="tablist" aria-label="Icon categories">
            {["Export² Set", "All", ...NEN_ICON_CATEGORIES].map((cat) => {
              const active = !iconQuery && iconCategory === cat;
              return (
                <button
                  key={cat}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  className={`ds-cat-pill ${active ? "is-active" : ""}`}
                  onClick={() => {
                    setIconQuery("");
                    setIconCategory(cat);
                  }}
                >
                  {cat === "All" ? `All (${NEN_ICON_CATALOG.length})` : cat}
                </button>
              );
            })}
          </div>

          {filteredIcons.length === 0 ? (
            <div className="ds-icon-empty">
              No icons match <code className="e2-inline-code">{iconQuery}</code>.
            </div>
          ) : (
            <div className="ds-icon-grid">
              {filteredIcons.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  className="ds-icon-cell"
                  title={`${item.label} (${item.apps}): ${STUDIO_ICON_MOTION[item.id] ?? "Click to copy JSX"}`}
                  onClick={() =>
                    void copySnippet(
                      `<StudioIcon name="${item.id}" variant="${iconVariant}" size={${iconSize}} />`,
                      `Copied <StudioIcon name="${item.id}" />`,
                    )
                  }
                >
                  <span className="ds-icon-glyph-box">
                    <StudioIcon
                      name={item.id}
                      variant={iconVariant}
                      size={Number(iconSize)}
                      animate={iconMotion}
                    />
                  </span>
                  <span className="ds-icon-name mono">{item.id}</span>
                </button>
              ))}
            </div>
          )}
        </div>
      </section>

      {/* Section 2: Interactive Primitives */}
      <section className="ds-section">
        <div className="ds-section-head">
          <div className="ds-section-title">
            <StudioIcon name="properties" variant={iconVariant} size={15} />
            <h2>2. Interactive Primitives</h2>
          </div>
          <span className="mono ds-section-path">packages/ui/src/components/*</span>
        </div>

        <div className="ds-demo-grid">
          {/* ColorPicker demo */}
          <div className="ds-card">
            <div className="ds-demo-title">
              <span>Studio ColorPicker</span>
              <Badge tone="accent">HEX · RGB · HSL</Badge>
            </div>
            <p className="ds-card-desc">
              2D SV pad, Hue bar, Previous|Current revert chip, asset palette, 16 presets, and removable saved tiles.
            </p>
            <div className="ds-demo-stage">
              <div style={{ maxWidth: 196 }}>
                <ColorPicker
                  label="Demo"
                  value={demoColor}
                  assetColors={["#e11d48", "#16a34a", "#d97706", "#111827"]}
                  onChange={setDemoColor}
                />
              </div>
              <div className="ds-swatch-strip">
                {STUDIO_COLOR_TILES.slice(0, 8).map((t) => (
                  <button
                    key={t.hex}
                    type="button"
                    className={`e2-cp-tile ${demoColor === t.hex ? "is-active" : ""}`}
                    style={{ background: t.hex, width: 22 }}
                    title={t.name}
                    onClick={() => setDemoColor(t.hex)}
                  />
                ))}
              </div>
            </div>
          </div>

          {/* SegmentedControl + Select */}
          <div className="ds-card">
            <div className="ds-demo-title">
              <span>Clip-Path Segmented &amp; Select</span>
              <Kbd>← →</Kbd>
            </div>
            <p className="ds-card-desc">
              Hardware-accelerated <code className="e2-inline-code">clip-path</code> wipe overlay paired with a portal listbox Select.
            </p>
            <div className="ds-demo-stage">
              <SegmentedControl
                ariaLabel="Demo media mode"
                value={demoSegment}
                onChange={(v) => setDemoSegment(v)}
                options={[
                  {
                    value: "raster",
                    label: "Raster",
                    icon: <StudioIcon name="image-texture" variant={iconVariant} size={14} />,
                  },
                  {
                    value: "vector",
                    label: "Vector",
                    icon: <StudioIcon name="pen-tool" variant={iconVariant} size={14} />,
                  },
                  {
                    value: "3d",
                    label: "3D GLB",
                    icon: <StudioIcon name="solid" variant={iconVariant} size={14} />,
                  },
                ]}
              />
              <div style={{ maxWidth: 220 }}>
                <Select
                  ariaLabel="Resize mode"
                  value={demoMode}
                  onChange={setDemoMode}
                  options={[
                    { value: "fit", label: "Fit (preserve ratio)" },
                    { value: "fill", label: "Fill (center crop)" },
                    { value: "exact", label: "Exact dimensions" },
                  ]}
                />
              </div>
            </div>
          </div>

          {/* Slider + Button Matrix */}
          <div className="ds-card">
            <div className="ds-demo-title">
              <span>Pointer Slider &amp; Button Matrix</span>
              <span className="num mono">{demoSlider}%</span>
            </div>
            <p className="ds-card-desc">
              Double-click slider to snap back to 50%; buttons compress to <code className="e2-inline-code">0.97</code> on press with blur-masked morphs.
            </p>
            <div className="ds-demo-stage">
              <Slider
                ariaLabel="Demo intensity"
                value={demoSlider}
                defaultValue={50}
                min={0}
                max={100}
                onChange={setDemoSlider}
              />
              <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                <Button
                  variant="primary"
                  size="sm"
                  onClick={() => onTriggerToast("Primary action confirmed", "ok")}
                >
                  <StudioIcon name="export" variant={iconVariant} size={13} animate="hover" />
                  Primary
                </Button>
                <Button size="sm" onClick={() => onTriggerToast("Saved state with undo", "neutral")}>
                  Default
                </Button>
                <Button variant="ghost" size="sm" onClick={() => onTriggerToast("Ghost trigger", "neutral")}>
                  Ghost
                </Button>
                <Button variant="danger" size="sm" onClick={() => onTriggerToast("Destructive warning", "error")}>
                  <StudioIcon name="delete" variant={iconVariant} size={13} />
                  Danger
                </Button>
                <MorphButton
                  size="sm"
                  active={morphed}
                  idleContent={
                    <>
                      <StudioIcon name="duplicate" variant={iconVariant} size={13} /> Copy
                    </>
                  }
                  activeContent={
                    <>
                      <StudioIcon name="apply" variant={iconVariant} size={13} /> Copied
                    </>
                  }
                  onClick={() => {
                    setMorphed(true);
                    window.setTimeout(() => setMorphed(false), 1400);
                  }}
                />
              </div>
            </div>
          </div>

          {/* Popover + Tooltips + Pills */}
          <div className="ds-card">
            <div className="ds-demo-title">
              <span>Origin-Aware Popover &amp; Warm Tooltips</span>
              <Badge>360ms → 0ms</Badge>
            </div>
            <p className="ds-card-desc">
              Popovers auto-flip on both axes from the anchor; adjacent tooltips open in 0ms once warm.
            </p>
            <div className="ds-demo-stage">
              <div style={{ display: "flex", flexWrap: "wrap", gap: 6, alignItems: "center" }}>
                <Popover
                  align="start"
                  estimatedWidth={224}
                  estimatedHeight={116}
                  trigger={({ ref, open, toggle }) => (
                    <Button ref={ref} size="sm" aria-expanded={open} onClick={toggle}>
                      <StudioIcon name="node-add" variant={iconVariant} size={13} animate="hover" />
                      Open Popover
                    </Button>
                  )}
                >
                  {({ close }) => (
                    <div style={{ padding: 10, display: "flex", flexDirection: "column", gap: 8 }}>
                      <div style={{ fontWeight: 600, fontSize: 12 }}>Portal Popover</div>
                      <div style={{ fontSize: 11.5, color: "var(--e2-ink-secondary)" }}>
                        Escapes scroll rails and restores focus to its trigger on Escape.
                      </div>
                      <Button size="sm" variant="primary" onClick={close}>
                        Done
                      </Button>
                    </div>
                  )}
                </Popover>

                <Tooltip label="First tooltip waits 360ms" shortcut="⌘K">
                  <Pill swatch={demoColor} mono>
                    {demoColor}
                  </Pill>
                </Tooltip>
                <Tooltip label="Adjacent tooltip opens in 0ms">
                  <Pill>
                    <StudioIcon name="outliner" variant={iconVariant} size={13} />
                    brand-mark
                  </Pill>
                </Tooltip>
              </div>
            </div>
          </div>
        </div>
      </section>

      {/* Section 3: Headless Behaviors */}
      <section className="ds-section">
        <div className="ds-section-head">
          <div className="ds-section-title">
            <StudioIcon name="planner" variant={iconVariant} size={15} />
            <h2>3. Headless Behaviors</h2>
          </div>
          <span className="mono ds-section-path">packages/ui/src/behaviors/*</span>
        </div>
        <div className="ds-behavior-grid">
          {BEHAVIORS.map((b) => (
            <div key={b.name} className="ds-card">
              <div className="ds-demo-title">
                <span style={{ display: "inline-flex", alignItems: "center", gap: 7 }}>
                  <StudioIcon name={b.icon} variant={iconVariant} size={15} />
                  <code className="mono" style={{ fontWeight: 650 }}>
                    {b.name}
                  </code>
                </span>
                <Badge>{b.role}</Badge>
              </div>
              <code className="ds-behavior-sig mono">{b.signature}</code>
              <p className="ds-card-desc">{b.summary}</p>
            </div>
          ))}
        </div>
      </section>

      {/* Section 4: Surface Ladder, Semantic Tokens & Motion */}
      <section className="ds-section">
        <div className="ds-section-head">
          <div className="ds-section-title">
            <StudioIcon name="color-wheels" variant={iconVariant} size={15} />
            <h2>4. Surface Ladder, Tokens &amp; Motion</h2>
          </div>
          <span className="mono ds-section-path">packages/ui/src/tokens.css</span>
        </div>

        {/* Surface Ladder strip */}
        <div className="ds-surface-ladder">
          {SURFACE_LADDER.map((s, idx) => (
            <button
              key={s.token}
              type="button"
              className="ds-ladder-step"
              style={{ background: `var(${s.token})` }}
              onClick={() => void copySnippet(`var(${s.token})`, `Copied var(${s.token})`)}
            >
              <span className="ds-ladder-num num">0{idx + 1}</span>
              <div className="ds-ladder-label">{s.label}</div>
              <div className="ds-ladder-role">{s.role}</div>
              <code className="mono ds-ladder-token">{s.token}</code>
            </button>
          ))}
        </div>

        {/* Ink, Borders & Semantic tokens */}
        <div className="ds-token-grid">
          {SEMANTIC_TOKENS.map((t) => (
            <button
              key={t.token}
              type="button"
              className="ds-token-tile"
              onClick={() => void copySnippet(`var(${t.token})`, `Copied var(${t.token})`)}
            >
              <span className="ds-token-swatch" style={{ background: `var(${t.token})` }} />
              <div style={{ minWidth: 0, textAlign: "left" }}>
                <div style={{ fontWeight: 600, fontSize: 12 }}>
                  {t.label}{" "}
                  <span style={{ fontWeight: 450, color: "var(--e2-ink-muted)", fontSize: 11 }}>
                    · {t.role}
                  </span>
                </div>
                <code className="mono" style={{ fontSize: 10.5, color: "var(--e2-ink-muted)" }}>
                  {t.token}
                </code>
              </div>
            </button>
          ))}
        </div>

        {/* Motion curves */}
        <div className="ds-motion-grid">
          {MOTION_TOKENS.map((m) => (
            <button
              key={m.token}
              type="button"
              className="ds-motion-tile"
              onClick={() => void copySnippet(`var(${m.token})`, `Copied var(${m.token})`)}
            >
              <div className="ds-demo-title">
                <code className="mono" style={{ fontSize: 11.5 }}>{m.token}</code>
                <span style={{ fontSize: 11, color: "var(--e2-ink-muted)" }}>{m.use}</span>
              </div>
              <code className="mono" style={{ fontSize: 11, color: "var(--e2-ink-secondary)" }}>
                {m.value}
              </code>
            </button>
          ))}
        </div>
      </section>
    </main>
  );
}
