import type React from "react";

export interface RovingOptions {
  orientation?: "horizontal" | "vertical";
  loop?: boolean;
}

/**
 * Headless roving keyboard navigation handler for tab lists, menus, and swatch grids.
 */
export function createRovingKeyHandler(
  count: number,
  currentIndex: number,
  onSelectIndex: (index: number) => void,
  options: RovingOptions = {},
) {
  const { orientation = "horizontal", loop = true } = options;

  return (e: React.KeyboardEvent) => {
    if (count <= 0) return;
    const prevKey = orientation === "horizontal" ? "ArrowLeft" : "ArrowUp";
    const nextKey = orientation === "horizontal" ? "ArrowRight" : "ArrowDown";

    let next: number | null = null;
    if (e.key === nextKey) {
      next = currentIndex + 1;
      if (next >= count) next = loop ? 0 : count - 1;
    } else if (e.key === prevKey) {
      next = currentIndex - 1;
      if (next < 0) next = loop ? count - 1 : 0;
    } else if (e.key === "Home") {
      next = 0;
    } else if (e.key === "End") {
      next = count - 1;
    }

    if (next !== null && next !== currentIndex) {
      e.preventDefault();
      onSelectIndex(next);
    }
  };
}
