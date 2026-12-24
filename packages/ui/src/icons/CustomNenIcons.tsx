import * as React from "react";
import { useIconVariant } from "./index";
import type { StudioIconAnimate, StudioIconVariant } from "./StudioIcons";

export type CustomNenIconName = "visibility-off" | "chevron-up" | "chevron-down";

export interface CustomNenIconProps
  extends Omit<React.SVGProps<SVGSVGElement>, "color" | "name"> {
  name: CustomNenIconName;
  variant?: StudioIconVariant;
  size?: number | string;
  color?: string;
  animate?: StudioIconAnimate;
}

/**
 * Hand-crafted NEN-contract companion glyphs matching wrong-nebula/nen-icons:
 * - viewBox="0 0 24 24", optical safe area 2..22, strokeWidth=2
 * - Pure currentColor monochrome (zero opacity/gray/dasharray hacks)
 * - Full Rounded (round/round) & Sharp (square/miter + butt ends) geometric parity
 * - Exact 1:1 contour alignment with NEN's `visibility` (y=6..18 almond vs hexagon)
 *   and `sort`/`export`/`import` arrowheads.
 */
const CUSTOM_ROUNDED: Record<CustomNenIconName, string> = {
  "visibility-off":
    '<path d="M10.3 6.2c.55-.13 1.12-.2 1.7-.2 5.5 0 9 6 9 6-.6.9-1.25 1.7-2 2.35" /><path d="M13.7 17.8c-.55.13-1.12.2-1.7.2-5.5 0-9-6-9-6 .6-.9 1.25-1.7 2-2.35" /><g data-part="slash"><path d="M4 4 20 20" /></g>',
  "chevron-up": '<g data-part="chev"><path d="m6 14.5 6-6 6 6" /></g>',
  "chevron-down": '<g data-part="chev"><path d="m6 9.5 6 6 6-6" /></g>',
};

const CUSTOM_SHARP: Record<CustomNenIconName, string> = {
  "visibility-off":
    '<path d="M10.2 6h6.3L21 12l-1.9 2.5" stroke-linecap="butt" /><path d="M4.9 9.5 3 12l4.5 6h6.3" stroke-linecap="butt" /><g data-part="slash"><path d="M4 4 20 20" /></g>',
  "chevron-up": '<g data-part="chev"><path d="m6 14.5 6-6 6 6" stroke-linecap="butt" /></g>',
  "chevron-down": '<g data-part="chev"><path d="m6 9.5 6 6 6-6" stroke-linecap="butt" /></g>',
};

export const CustomNenIcon = React.forwardRef<SVGSVGElement, CustomNenIconProps>(
  function CustomNenIcon(
    {
      name,
      variant,
      size = 24,
      color = "currentColor",
      animate = "none",
      className,
      style,
      ...rest
    },
    ref,
  ) {
    const ctxVariant = useIconVariant();
    const resolvedVariant = variant ?? ctxVariant;
    const isSharp = resolvedVariant === "sharp";
    const markup = isSharp ? CUSTOM_SHARP[name] : CUSTOM_ROUNDED[name];

    return (
      <svg
        ref={ref}
        xmlns="http://www.w3.org/2000/svg"
        width={size}
        height={size}
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth={2}
        strokeLinecap={isSharp ? "square" : "round"}
        strokeLinejoin={isSharp ? "miter" : "round"}
        data-icon={name}
        data-variant={resolvedVariant}
        data-animate={animate}
        className={className ? `si-icon ${className}` : "si-icon"}
        style={{ color, ...style }}
        aria-hidden={rest["aria-label"] ? undefined : true}
        dangerouslySetInnerHTML={{ __html: markup }}
        {...rest}
      />
    );
  },
);
