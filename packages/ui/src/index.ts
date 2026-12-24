// Headless interaction behaviors (ui-sdk.dev inspired)
export { usePopup, type PopupPosition, type UsePopupOptions } from "./behaviors/usePopup";
export { usePointerDrag, type DragPoint } from "./behaviors/usePointerDrag";
export { createRovingKeyHandler, type RovingOptions } from "./behaviors/useRovingFocus";
export { useToastQueue, type ToastItem } from "./behaviors/useToastQueue";

// Styled studio components
export { Button, MorphButton, type ButtonProps } from "./components/Button";
export { SegmentedControl, type SegmentOption } from "./components/SegmentedControl";
export { Popover, type PopoverProps } from "./components/Popover";
export { Select, type SelectOption } from "./components/Select";
export { Slider } from "./components/Slider";
export { ColorPicker, STUDIO_COLOR_TILES } from "./components/ColorPicker";
export { FolderPicker, type FolderPickerProps } from "./components/FolderPicker";
export { Tooltip, TooltipGroup } from "./components/Tooltip";
export { ToastViewport } from "./components/ToastViewport";
export { Badge, Input, Kbd, Pill, type InputProps, type PillProps } from "./components/Primitives";

// NEN Studio Icons (wrong-nebula/nen-icons, MIT: 256 icons × Rounded & Sharp)
export {
  CustomNenIcon,
  IconVariantProvider,
  NEN_ICON_CATALOG,
  NEN_ICON_CATEGORIES,
  NenIcon,
  STUDIO_ICON_MOTION,
  StudioIcon,
  useIconVariant,
  type CustomNenIconName,
  type CustomNenIconProps,
  type NenIconCatalogItem,
  type StudioIconAnimate,
  type StudioIconName,
  type StudioIconProps,
  type StudioIconVariant,
} from "./icons";
