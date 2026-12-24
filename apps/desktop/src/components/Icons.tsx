import type { SVGProps } from "react";
import {
  CustomNenIcon,
  NenIcon,
  type StudioIconAnimate,
  type StudioIconName,
} from "@export2/ui";

type IconProps = Omit<SVGProps<SVGSVGElement>, "color" | "name"> & {
  size?: number;
  animate?: StudioIconAnimate;
};

function makeNen(name: StudioIconName, defaultSize: number) {
  return function MappedNenIcon({
    size = defaultSize,
    animate = "none",
    ...rest
  }: IconProps) {
    return <NenIcon name={name} size={size} animate={animate} {...rest} />;
  };
}

// Primary NEN Studio Icon mappings (wrong-nebula/nen-icons, 24×24, strokeWidth=2)
export const WorkbenchIcon = makeNen("modifier-stack", 15);
export const LayersIcon = makeNen("outliner", 15);
export const FlattenIcon = makeNen("ungroup", 15);
export const SwatchIcon = makeNen("base-color", 15);
export const ColorWheelsIcon = makeNen("color-wheels", 15);
export const CubeIcon = makeNen("solid", 15);
export const ImageIcon = makeNen("image-texture", 15);
export const FilmIcon = makeNen("keyframe", 15);
export const FolderWatchIcon = makeNen("collection", 15);
export const PlusIcon = makeNen("node-add", 15);
export const TrashIcon = makeNen("delete", 15);
export const CloseIcon = makeNen("clear", 14);
export const EyeIcon = makeNen("visibility", 15);
export const CopyIcon = makeNen("duplicate", 15);
export const CheckIcon = makeNen("apply", 15);
export const SplitIcon = makeNen("split-viewport", 15);
export const CompareSliderIcon = makeNen("edge-slide", 15);
export const UploadIcon = makeNen("import", 15);
export const ExportIcon = makeNen("export", 15);
export const PlayIcon = makeNen("play", 15);
export const SunMoonIcon = makeNen("sun-light", 15);
export const CodeIcon = makeNen("planner", 15);
export const ResizeIcon = makeNen("scale", 15);
export const TrimIcon = makeNen("render-region", 15);
export const SparklesIcon = makeNen("denoise-quality", 15);
export const UiKitIcon = makeNen("component", 15);
export const EyedropperIcon = makeNen("eyedropper", 15);
export const SwapIcon = makeNen("mirror", 15);

// NEN-contract companion glyphs (full Rounded & Sharp parity with NEN's visibility & arrows)
export function EyeOffIcon({ size = 15, animate = "none", ...rest }: IconProps) {
  return <CustomNenIcon name="visibility-off" size={size} animate={animate} {...rest} />;
}

export function ChevronUpIcon({ size = 14, animate = "none", ...rest }: IconProps) {
  return <CustomNenIcon name="chevron-up" size={size} animate={animate} {...rest} />;
}

export function ChevronDownIcon({ size = 14, animate = "none", ...rest }: IconProps) {
  return <CustomNenIcon name="chevron-down" size={size} animate={animate} {...rest} />;
}
