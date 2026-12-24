# `@export2/ui`: Behavior-First Studio Design System

Inspired by Vercel Labs' **UI SDK (`ui-sdk.dev`)** (headless, composable interaction behaviors) paired with **Emil Kowalski's** motion & tactile craft.

## 3-Layer Architecture

1. **Headless Behaviors (`src/behaviors/`)**: Framework-clean hooks encapsulating pointer capture, viewport collision, focus restoration, ARIA roles, and keyboard navigation:
   - `usePopup`: Viewport-clamped fixed portal anchoring, computed `transform-origin`, `Escape` / outside-click dismissal, trigger focus restore.
   - `usePointerDrag`: 1D/2D `setPointerCapture` drag with multi-touch guard and keyboard stepping (`Arrow` / `Shift+Arrow`).
   - `useRovingFocus`: Arrow / `Home` / `End` keyboard navigation for tab lists, menus, and swatch grids.
   - `useToastQueue`: Sonner-style toast queue with hover-pause, `visibilitychange` pause, and undo snapshots.
2. **Semantic Tokens (`src/tokens.css`)**: Architectural warm-neutral light & charcoal dark surfaces, hairline borders, single cobalt accent, tabular numeric utility, and custom easing curves (`--e2-ease-out`, `--e2-ease-in-out`, `--e2-ease-drawer`).
3. **Styled Studio Components (`src/components/`)**: `Button`, `MorphButton`, `SegmentedControl`, `Popover`, `Select`, `Slider`, `ColorPicker`, `Tooltip`/`TooltipGroup`, `ToastViewport`, `Badge`, `Pill`, `Kbd`, `Input`.

## Core Rules

- Never animate keyboard-initiated high-frequency actions (`instant` prop on `SegmentedControl`).
- Every pressable control scales smoothly on `:active` (`scale(0.97)` in `140ms var(--e2-ease-out)`).
- Never animate entrances from `scale(0)`; start from `scale(0.95); opacity: 0` via `@starting-style`.
- All `:hover` rules are gated behind `@media (hover: hover) and (pointer: fine)`.
- `@media (prefers-reduced-motion: reduce)` removes transforms, blur, and clip movement while preserving `120ms` opacity/color feedback.
