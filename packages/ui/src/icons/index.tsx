import { createContext, useContext, type ReactNode } from "react";
import catalogRaw from "./catalog.json";
import {
  StudioIcon,
  STUDIO_ICON_MOTION,
  type StudioIconAnimate,
  type StudioIconName,
  type StudioIconProps,
  type StudioIconVariant,
} from "./StudioIcons";

export {
  CustomNenIcon,
  type CustomNenIconName,
  type CustomNenIconProps,
} from "./CustomNenIcons";

export {
  StudioIcon,
  STUDIO_ICON_MOTION,
  type StudioIconAnimate,
  type StudioIconName,
  type StudioIconProps,
  type StudioIconVariant,
};

export interface NenIconCatalogItem {
  id: StudioIconName;
  category: string;
  apps: string;
  label: string;
}

export const NEN_ICON_CATALOG: NenIconCatalogItem[] = catalogRaw as NenIconCatalogItem[];

export const NEN_ICON_CATEGORIES: string[] = Array.from(
  new Set(NEN_ICON_CATALOG.map((item) => item.category)),
);

const IconVariantContext = createContext<StudioIconVariant>("rounded");

export function IconVariantProvider({
  variant,
  children,
}: {
  variant: StudioIconVariant;
  children: ReactNode;
}) {
  return (
    <IconVariantContext.Provider value={variant}>
      {children}
    </IconVariantContext.Provider>
  );
}

export function useIconVariant(): StudioIconVariant {
  return useContext(IconVariantContext);
}

/**
 * Context-aware NEN Studio Icon wrapper.
 * Inherits the active Rounded / Sharp style unless overridden via `variant`.
 */
export function NenIcon({ variant, ...props }: StudioIconProps) {
  const ctxVariant = useIconVariant();
  return <StudioIcon variant={variant ?? ctxVariant} {...props} />;
}
