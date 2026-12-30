import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Badge,
  Button,
  ColorPicker,
  FolderPicker,
  IconVariantProvider,
  Input,
  MorphButton,
  Pill,
  Popover,
  SegmentedControl,
  Select,
  Slider,
  ToastViewport,
  Tooltip,
  TooltipGroup,
  useToastQueue,
  type StudioIconVariant,
} from "@export2/ui";
import {
  buildCliCommand,
  buildMultiRuleYaml,
  buildYamlRecipe,
  bundleOutputsZip,
  decodeRecipeShareHash,
  diffAssets,
  encodeRecipeShareHash,
  explodeAssetToZip,
  exportBatchFiles,
  exportSingleFile,
  inspectAsset,
  isTauriRuntime,
  matchRuleForAsset,
  pickFiles,
  pickFolder,
  pickFolderDetailed,
  previewPipeline,
  startWatchFolder,
  stopWatchFolder,
  subscribeWatchEvents,
  triggerBrowserDownload,
} from "./api";
import type { PaletteAction } from "./components/CommandPalette";
import type { FormatMatrixEntry } from "./components/FormatMatrixModal";

const AuditView = lazy(() =>
  import("./components/AuditView").then((m) => ({ default: m.AuditView })),
);
const BatchMatrixModal = lazy(() =>
  import("./components/BatchMatrixModal").then((m) => ({ default: m.BatchMatrixModal })),
);
const CombineView = lazy(() =>
  import("./components/CombineView").then((m) => ({ default: m.CombineView })),
);
const CommandPalette = lazy(() =>
  import("./components/CommandPalette").then((m) => ({ default: m.CommandPalette })),
);
const DesignSystemView = lazy(() =>
  import("./components/DesignSystemView").then((m) => ({ default: m.DesignSystemView })),
);
const VideoStudioPreview = lazy(() =>
  import("./components/VideoStudioPreview").then((m) => ({ default: m.VideoStudioPreview })),
);
const FormatMatrixModal = lazy(() =>
  import("./components/FormatMatrixModal").then((m) => ({ default: m.FormatMatrixModal })),
);
const MacOsStudioCard = lazy(() =>
  import("./components/MacOsStudioCard").then((m) => ({ default: m.MacOsStudioCard })),
);
const PipelineGraph = lazy(() =>
  import("./components/PipelineGraph").then((m) => ({ default: m.PipelineGraph })),
);
import {
  CheckIcon,
  ChevronDownIcon,
  ChevronUpIcon,
  CloseIcon,
  CodeIcon,
  ColorWheelsIcon,
  CompareSliderIcon,
  CopyIcon,
  CubeIcon,
  ExportIcon,
  EyedropperIcon,
  EyeIcon,
  EyeOffIcon,
  FilmIcon,
  FlattenIcon,
  FolderWatchIcon,
  ImageIcon,
  LayersIcon,
  PlusIcon,
  ResizeIcon,
  SparklesIcon,
  SplitIcon,
  SunMoonIcon,
  SwapIcon,
  SwatchIcon,
  TrashIcon,
  TrimIcon,
  UiKitIcon,
  UploadIcon,
  WorkbenchIcon,
} from "./components/Icons";
import {
  ComparisonSlider,
  LottieVisualStage,
  Model3dVisualStage,
  type CanvasBackdrop,
} from "./components/Previews";
import { getSampleAssets, type SampleAsset } from "./samples";
import type {
  Anchor,
  AspectFrameMode,
  ChannelPackMode,
  CompiledIntent,
  DiffResponse,
  DitherMode,
  ExportHistoryEntry,
  FanoutBranch,
  Format,
  MediaKind,
  Operation,
  PipelineStep,
  PreviewResponse,
  QueuedAsset,
  Recipe,
  SavedRecipePreset,
  TonemapMode,
  VideoCodec,
  VideoPreset,
  WatchLogEntry,
  WatchRuleBinding,
  WatchStatus,
  WhenTriggers,
  WorkbenchRule,
} from "./types";

type ActiveView = "workbench" | "combine" | "audit" | "watch" | "recipe" | "design-system";
type PreviewLayout = "split" | "compare" | "diff";

interface OpCatalogItem {
  key: Operation["op"];
  label: string;
  desc: string;
  group: "Structure" | "Color" | "Geometry" | "Photo & Print" | "Documents" | "Data" | "Localization" | "Geospatial" | "Scientific & Bio" | "CAD & CAM" | "Music & MIDI" | "Archives" | "Email & Web" | "Logs & Telemetry" | "Security & PKI" | "Networking & Packets" | "Cloud & DevOps" | "Finance & Accounting" | "Academic & Knowledge" | "AI & ML" | "Healthcare & Medical" | "Game Dev" | "Robotics & Telemetry" | "Video" | "Subtitles" | "Audio" | "Apple ML" | "Output";
  create: () => Operation;
}

const OP_CATALOG: OpCatalogItem[] = [
  {
    key: "strip-layers",
    label: "Strip Layers / Nodes",
    desc: "Remove hidden, all, or glob-matched layers",
    group: "Structure",
    create: () => ({ op: "strip-layers", target: { mode: "hidden" } }),
  },
  {
    key: "flatten",
    label: "Flatten Hierarchy",
    desc: "Merge PSD layers or unwrap SVG <g> groups",
    group: "Structure",
    create: () => ({ op: "flatten" }),
  },
  {
    key: "strip-animations",
    label: "Strip Animations",
    desc: "Remove GLB clips or freeze Lottie to frame 0",
    group: "Structure",
    create: () => ({ op: "strip-animations" }),
  },
  {
    key: "recolor",
    label: "Recolor",
    desc: "Swap colors across pixels, SVG, Lottie & PBR",
    group: "Color",
    create: () => ({ op: "recolor", from: "#ff0000", to: "#1d4ed8", tolerance: 0.28 }),
  },
  {
    key: "recolor-map",
    label: "Palette Map",
    desc: "Atomic multi-color theme swap (Light ↔ Dark)",
    group: "Color",
    create: () => ({
      op: "recolor-map",
      pairs: [
        { from: "#ff0000", to: "#1d4ed8" },
        { from: "#111827", to: "#0d9488" },
      ],
      tolerance: 0.28,
    }),
  },
  {
    key: "remove-bg",
    label: "Remove Background",
    desc: "Edge-seeded flood-fill background cutout with feathering",
    group: "Color",
    create: () => ({ op: "remove-bg", tolerance: 0.16, feather: 0.06, background: null }),
  },
  {
    key: "grayscale",
    label: "Grayscale",
    desc: "Convert color channels to luminance",
    group: "Color",
    create: () => ({ op: "grayscale" }),
  },
  {
    key: "invert",
    label: "Invert Colors",
    desc: "Invert RGB values across the asset",
    group: "Color",
    create: () => ({ op: "invert" }),
  },
  {
    key: "adjust-color",
    label: "Color Grade",
    desc: "Tune brightness, contrast, saturation, hue, and blur",
    group: "Color",
    create: () => ({
      op: "adjust-color",
      brightness: 0.06,
      contrast: 0.14,
      saturation: 0.18,
      hue_rotate: 0,
      blur: 0,
    }),
  },
  {
    key: "duotone",
    label: "Duotone",
    desc: "Map luminance smoothly between shadow and highlight colors",
    group: "Color",
    create: () => ({ op: "duotone", shadow: "#1e1b4b", highlight: "#38bdf8" }),
  },
  {
    key: "lut-3d",
    label: "3D LUT (.cube)",
    desc: "Filmic studio color grade or load any Adobe .cube LUT",
    group: "Color",
    create: () => ({ op: "lut-3d", preset: "kodak-2383", cube_data: null, intensity: 0.85 }),
  },
  {
    key: "resize",
    label: "Resize",
    desc: "Scale canvas, raster dimensions, or 3D textures",
    group: "Geometry",
    create: () => ({ op: "resize", width: 1024, height: null, mode: "fit" }),
  },
  {
    key: "aspect-frame",
    label: "Aspect Frame",
    desc: "Social & storefront ratios (1:1, 16:9, 9:16, OG) with blur fill",
    group: "Geometry",
    create: () => ({
      op: "aspect-frame",
      ratio_w: 16,
      ratio_h: 9,
      width: 640,
      mode: "blur-fill",
      background: "#f5f4f0",
    }),
  },
  {
    key: "pad",
    label: "Pad / Frame",
    desc: "Center on fixed W×H canvas with margin & fill",
    group: "Geometry",
    create: () => ({ op: "pad", width: 512, height: 512, background: "#ffffff", margin: 36 }),
  },
  {
    key: "trim",
    label: "Trim Borders",
    desc: "Crop transparent or uniform outer padding",
    group: "Geometry",
    create: () => ({ op: "trim", tolerance: 0 }),
  },
  {
    key: "stamp",
    label: "Text Stamp",
    desc: "Overlay crisp watermark or dimension badge ({width}x{height})",
    group: "Output",
    create: () => ({
      op: "stamp",
      text: "PROOF {width}x{height}",
      anchor: "bottom-right",
      color: "#ffffff",
      opacity: 0.9,
      scale: 2,
    }),
  },
  {
    key: "scale-3d",
    label: "Scale 3D",
    desc: "Uniformly multiply root 3D node scale",
    group: "Geometry",
    create: () => ({ op: "scale-3d", factor: 0.5 }),
  },
  {
    key: "center-3d",
    label: "Center & Ground 3D",
    desc: "Center mesh at origin, ground Y=0, normalize 1m",
    group: "Geometry",
    create: () => ({ op: "center-3d", ground_y: true, normalize_unit: true }),
  },
  {
    key: "decimate-3d",
    label: "3D Optimize (Hullyeah)",
    desc: "QEM mesh decimation, weld repair, UV pack & convex hulls",
    group: "Geometry",
    create: () => ({
      op: "decimate-3d",
      ratio: 0.5,
      max_texture_size: 1024,
      repair: true,
      uv_pack: true,
      convex_hulls: false,
    }),
  },
  {
    key: "strip-metadata",
    label: "Strip Metadata",
    desc: "Remove editor comments, EXIF, and glTF extras",
    group: "Output",
    create: () => ({ op: "strip-metadata" }),
  },
  {
    key: "optimize",
    label: "Optimize",
    desc: "Compact SVG/Lottie and strip unused overhead",
    group: "Output",
    create: () => ({ op: "optimize" }),
  },
  {
    key: "target-size",
    label: "Target Size (Max KB)",
    desc: "Auto-optimize quality/scale to stay strictly under a KB budget",
    group: "Output",
    create: () => ({ op: "target-size", max_kb: 150, min_quality: 40 }),
  },
  {
    key: "tonemap",
    label: "HDR Tonemap",
    desc: "ACES Filmic, AgX, or Reinhard exposure curve for HDRIs & rasters",
    group: "Color",
    create: () => ({ op: "tonemap", mode: "aces", exposure: 0.4 }),
  },
  {
    key: "normal-map",
    label: "Normal Map (Sobel)",
    desc: "Convert height/albedo into tangent-space PBR normal map",
    group: "Color",
    create: () => ({ op: "normal-map", strength: 2.5, invert_y: false }),
  },
  {
    key: "channel-pack",
    label: "Channel Pack (ORM)",
    desc: "Pack Occlusion/Roughness/Metallic or Unity HDRP Mask channels",
    group: "Color",
    create: () => ({ op: "channel-pack", mode: "orm" }),
  },
  {
    key: "tile-seamless",
    label: "Tile Seamless",
    desc: "Half-offset cosine cross-fade for seamless PBR textures",
    group: "Geometry",
    create: () => ({ op: "tile-seamless", blend_pct: 0.2 }),
  },
  {
    key: "dither",
    label: "Dither & Quantize",
    desc: "Floyd-Steinberg, Bayer 4x4, Gameboy 4-shade, or 1-bit mono",
    group: "Color",
    create: () => ({ op: "dither", mode: "floyd-steinberg", colors: 4 }),
  },
  {
    key: "pixelate",
    label: "Pixelate",
    desc: "Crisp retro mosaic block pixelation",
    group: "Geometry",
    create: () => ({ op: "pixelate", block_size: 8 }),
  },
  {
    key: "halftone",
    label: "Halftone Screen",
    desc: "Print-inspired dot screen halftone rendering",
    group: "Color",
    create: () => ({ op: "halftone", cell_size: 8 }),
  },
  {
    key: "qr-stamp",
    label: "QR Stamp",
    desc: "Embed deterministic high-contrast QR verification badge",
    group: "Output",
    create: () => ({ op: "qr-stamp", data: "https://export2.dev", anchor: "bottom-right", scale: 0.2 }),
  },
  {
    key: "audio-normalize",
    label: "Audio Normalize",
    desc: "Peak-normalize WAV/AIFF/AU to a target dBFS ceiling",
    group: "Audio",
    create: () => ({ op: "audio-normalize", target_db: -1 }),
  },
  {
    key: "audio-fade",
    label: "Audio Fade In/Out",
    desc: "Linear fade-in and fade-out ramps in seconds",
    group: "Audio",
    create: () => ({ op: "audio-fade", fade_in_secs: 0.08, fade_out_secs: 0.15 }),
  },
  {
    key: "audio-trim",
    label: "Audio Trim",
    desc: "Slice audio start time and duration in seconds",
    group: "Audio",
    create: () => ({ op: "audio-trim", start_secs: 0, duration_secs: 0.5 }),
  },
  {
    key: "audio-gain",
    label: "Audio Gain",
    desc: "Adjust audio loudness by +/- dB",
    group: "Audio",
    create: () => ({ op: "audio-gain", gain_db: 3 }),
  },
  {
    key: "audio-speed",
    label: "Audio Speed",
    desc: "Resample playback tempo and pitch (0.25x to 4.0x)",
    group: "Audio",
    create: () => ({ op: "audio-speed", factor: 1.25 }),
  },
  {
    key: "audio-reverse",
    label: "Audio Reverse",
    desc: "Reverse audio frames chronologically",
    group: "Audio",
    create: () => ({ op: "audio-reverse" }),
  },
  {
    key: "audio-mono",
    label: "Audio Mono Mixdown",
    desc: "Downmix stereo or multichannel PCM to mono",
    group: "Audio",
    create: () => ({ op: "audio-mono" }),
  },
  {
    key: "video-preset",
    label: "Video Preset",
    desc: "HandBrake/broadcast preset (1080p, HEVC, Discord 8MB, ProRes, Remux)",
    group: "Video",
    create: () => ({ op: "video-preset", preset: "web-1080p" }),
  },
  {
    key: "video-codec",
    label: "Video Codec & HW Accel",
    desc: "Choose H.264/HEVC/AV1/VP9/ProRes/Copy with GPU acceleration",
    group: "Video",
    create: () => ({ op: "video-codec", codec: "h264", crf: 22, bitrate_kbps: null, hw_accel: true }),
  },
  {
    key: "video-trim",
    label: "Video Trim",
    desc: "Slice clip start/end or duration in seconds",
    group: "Video",
    create: () => ({ op: "video-trim", start_secs: 0, end_secs: null, duration_secs: 5 }),
  },
  {
    key: "video-fps",
    label: "Video Frame Rate",
    desc: "Convert frame rate (15, 24, 30, 60 fps)",
    group: "Video",
    create: () => ({ op: "video-fps", fps: 24 }),
  },
  {
    key: "video-speed",
    label: "Video Speed",
    desc: "Timelapse or slow-motion with pitch-preserving audio",
    group: "Video",
    create: () => ({ op: "video-speed", factor: 2 }),
  },
  {
    key: "video-autocrop",
    label: "Autocrop Black Bars",
    desc: "Detect and remove letterbox / pillarbox bars automatically",
    group: "Video",
    create: () => ({ op: "video-autocrop" }),
  },
  {
    key: "video-faststart",
    label: "Web Fast-Start (moov)",
    desc: "Move MP4/MOV moov atom before mdat for instant streaming",
    group: "Video",
    create: () => ({ op: "video-faststart" }),
  },
  {
    key: "video-deinterlace",
    label: "Deinterlace (bwdif)",
    desc: "Remove broadcast interlacing comb artifacts",
    group: "Video",
    create: () => ({ op: "video-deinterlace" }),
  },
  {
    key: "video-mute",
    label: "Mute Audio Track",
    desc: "Strip audio cleanly from video container",
    group: "Video",
    create: () => ({ op: "video-mute" }),
  },
  {
    key: "video-contact-sheet",
    label: "Video Contact Sheet",
    desc: "Render a timestamped NxM storyboard PNG grid",
    group: "Video",
    create: () => ({ op: "video-contact-sheet", cols: 4, rows: 3 }),
  },
  {
    key: "video-extract-frame",
    label: "Extract Frame",
    desc: "Capture a crisp full-resolution frame at a timestamp",
    group: "Video",
    create: () => ({ op: "video-extract-frame", at_secs: 0 }),
  },
  {
    key: "video-burn-subtitles",
    label: "Burn-In Subtitles",
    desc: "Render SRT/VTT/ASS captions directly onto video frames",
    group: "Video",
    create: () => ({
      op: "video-burn-subtitles",
      subtitle_text: "1\n00:00:00,000 --> 00:00:05,000\nExport2 Video Studio\n",
      font_size: 2,
      color: "#ffffff",
    }),
  },
  {
    key: "video-mux-subtitle",
    label: "Mux Soft Subtitle",
    desc: "Embed selectable non-burned subtitle track (mov_text/SRT/WebVTT)",
    group: "Video",
    create: () => ({
      op: "video-mux-subtitle",
      subtitle_text: "1\n00:00:00,000 --> 00:00:04,000\nSelectable subtitle track\n",
      language: "eng",
      title: "English",
    }),
  },
  {
    key: "video-tracks",
    label: "Audio & Subtitle Tracks",
    desc: "Pick tracks, preserve chapters, configure audio codec or 5.1 -> stereo",
    group: "Video",
    create: () => ({
      op: "video-tracks",
      audio_track: 0,
      subtitle_track: null,
      keep_all_audio: false,
      keep_chapters: true,
      audio_codec: "aac",
      audio_bitrate_kbps: 192,
      downmix_stereo: false,
    }),
  },
  {
    key: "video-encode-opts",
    label: "Pro Encode Options",
    desc: "10-bit color, true 2-pass ABR, HW decode, GOP, CFR, or lossless copy",
    group: "Video",
    create: () => ({
      op: "video-encode-opts",
      pix_fmt: null,
      ten_bit: false,
      gop: null,
      two_pass: false,
      hwaccel_decode: true,
      vsync_cfr: false,
      tune: null,
      lossless_copy: false,
    }),
  },
  {
    key: "video-hdr-to-sdr",
    label: "HDR to SDR Tonemap",
    desc: "Convert HDR10/HLG BT.2020 footage to Rec.709 SDR (Hable/Mobius/Reinhard)",
    group: "Video",
    create: () => ({ op: "video-hdr-to-sdr", mode: "hable" }),
  },
  {
    key: "video-rotate",
    label: "Rotate & Flip Video",
    desc: "Rotate 90/180/270 degrees or mirror horizontally/vertically",
    group: "Video",
    create: () => ({ op: "video-rotate", degrees: 90, flip_h: false, flip_v: false }),
  },
  {
    key: "video-crop",
    label: "Crop Video Frame",
    desc: "Crop exact pixel rectangle (x, y, width, height)",
    group: "Video",
    create: () => ({ op: "video-crop", x: 0, y: 0, width: 1280, height: 720 }),
  },
  {
    key: "video-fade",
    label: "Fade In / Out",
    desc: "Smooth black video + audio fade ramps at clip start and end",
    group: "Video",
    create: () => ({ op: "video-fade", fade_in_secs: 0.5, fade_out_secs: 0.5, fade_audio: true }),
  },
  {
    key: "video-cleanup",
    label: "Denoise / Sharpen / Stabilize",
    desc: "Temporal denoise (hqdn3d), unsharp mask, and 2-pass camera stabilization",
    group: "Video",
    create: () => ({ op: "video-cleanup", denoise: 2, sharpen: 0.6, stabilize: false }),
  },
  {
    key: "video-reverse",
    label: "Reverse / Boomerang",
    desc: "Reverse video playback or build a seamless forward+reverse boomerang loop",
    group: "Video",
    create: () => ({ op: "video-reverse", boomerang: true }),
  },
  {
    key: "video-replace-audio",
    label: "Replace / Mix Audio",
    desc: "Swap soundtrack or duck original audio behind a new track",
    group: "Video",
    create: () => ({ op: "video-replace-audio", audio_path: "music.mp3", mix_original: 0 }),
  },
  {
    key: "video-overlay",
    label: "Watermark / PiP Overlay",
    desc: "Composite an image or video overlay at any corner with opacity & scale",
    group: "Video",
    create: () => ({
      op: "video-overlay",
      overlay_path: "logo.png",
      anchor: "bottom-right",
      scale: 0.22,
      opacity: 0.9,
      margin: 16,
    }),
  },
  {
    key: "video-loudnorm",
    label: "Broadcast Loudness (LUFS)",
    desc: "2-pass EBU R128 loudness normalization (-14 LUFS web / -24 LUFS broadcast)",
    group: "Video",
    create: () => ({ op: "video-loudnorm", target_lufs: -14, true_peak_db: -1.5, lra: 11 }),
  },
  {
    key: "video-trim-silence",
    label: "Trim Dead-Air Silence",
    desc: "Auto-detect quiet pauses and jump-cut dead air out of talks or recordings",
    group: "Video",
    create: () => ({ op: "video-trim-silence", noise_db: -35, min_silence_secs: 0.5 }),
  },
  {
    key: "sub-clean",
    label: "Clean Subtitles",
    desc: "Strip SDH brackets, inline tags, and repair overlapping cues",
    group: "Subtitles",
    create: () => ({ op: "sub-clean", strip_sdh: true, fix_overlaps: true, strip_formatting: true }),
  },
  {
    key: "sub-shift",
    label: "Shift Timing (ms)",
    desc: "Resync subtitle timestamps forward or backward",
    group: "Subtitles",
    create: () => ({ op: "sub-shift", offset_ms: 500 }),
  },
  {
    key: "sub-speed",
    label: "Subtitle Speed Sync",
    desc: "Fix PAL/NTSC framerate drift (e.g. 23.976 -> 25 fps)",
    group: "Subtitles",
    create: () => ({ op: "sub-speed", factor: 1.0427 }),
  },
  {
    key: "sub-wrap",
    label: "Broadcast Wrap (42ch)",
    desc: "Reflow long subtitle lines cleanly at word boundaries",
    group: "Subtitles",
    create: () => ({ op: "sub-wrap", max_chars: 42 }),
  },
  {
    key: "sub-style",
    label: "Style Subtitles",
    desc: "Set font, size, and color for ASS/VTT/TTML exports",
    group: "Subtitles",
    create: () => ({ op: "sub-style", font: "Inter", font_size: 22, color: "#ffffff", outline_color: "#0c0c10" }),
  },
  {
    key: "raw-develop",
    label: "RAW Develop",
    desc: "Linear-light EV, white balance, highlights, shadows, and vibrance",
    group: "Photo & Print",
    create: () => ({
      op: "raw-develop",
      exposure_ev: 0.25,
      temperature: 0.1,
      tint: 0.0,
      highlights: -0.2,
      shadows: 0.25,
      vibrance: 0.2,
    }),
  },
  {
    key: "print-prep",
    label: "Print Prep (300 DPI CMYK)",
    desc: "CMYK soft-proof, TAC ink limit, edge-extended bleed, and crop marks",
    group: "Photo & Print",
    create: () => ({
      op: "print-prep",
      dpi: 300,
      bleed_mm: 3.0,
      crop_marks: true,
      cmyk_softproof: true,
      ink_limit_pct: 300,
    }),
  },
  {
    key: "auto-orient",
    label: "Auto-Orient (EXIF)",
    desc: "Rotate and flip pixels upright using EXIF Orientation metadata",
    group: "Photo & Print",
    create: () => ({ op: "auto-orient" }),
  },
  {
    key: "strip-gps",
    label: "Strip GPS Location",
    desc: "Remove private GPS coordinates and location tags on export",
    group: "Photo & Print",
    create: () => ({ op: "strip-gps" }),
  },
  {
    key: "copyright-tag",
    label: "Copyright & Artist Tag",
    desc: "Embed EXIF/XMP Artist and Copyright rights metadata on JPEG/PNG/DNG",
    group: "Photo & Print",
    create: () => ({ op: "copyright-tag", artist: "Studio", copyright: "Copyright 2026" }),
  },
  {
    key: "doc-page-range",
    label: "Slice Pages / Slides",
    desc: "Keep a 1-based page, slide, or chapter range (PDF/PPTX/EPUB/DOCX/MD)",
    group: "Documents",
    create: () => ({ op: "doc-page-range", start: 1, end: 2 }),
  },
  {
    key: "doc-watermark",
    label: "Document Watermark",
    desc: "Stamp a diagonal text watermark across every page of PDF/HTML/EPUB/SVG",
    group: "Documents",
    create: () => ({ op: "doc-watermark", text: "CONFIDENTIAL", opacity: 0.22, angle_deg: 38, color: "#64748b" }),
  },
  {
    key: "doc-compress-images",
    label: "Compress Embedded Images",
    desc: "Recompress images inside DOCX, PPTX, EPUB, or PDF in place",
    group: "Documents",
    create: () => ({ op: "doc-compress-images", max_width: 1600, quality: 78 }),
  },
  {
    key: "doc-strip-metadata",
    label: "Strip Document Metadata",
    desc: "Scrub author, creator, and editorial metadata from PDF/DOCX/PPTX/EPUB/RTF",
    group: "Documents",
    create: () => ({ op: "doc-strip-metadata" }),
  },
  {
    key: "data-mask-pii",
    label: "Mask PII Columns",
    desc: "Auto-detect and redact emails, phones, SSNs, IPv4s, and API keys/tokens",
    group: "Data",
    create: () => ({ op: "data-mask-pii", columns: null }),
  },
  {
    key: "data-dedupe",
    label: "Deduplicate Rows",
    desc: "Remove duplicate rows across all columns or key columns",
    group: "Data",
    create: () => ({ op: "data-dedupe", columns: null }),
  },
  {
    key: "data-sort",
    label: "Sort Rows",
    desc: "Sort spreadsheet/dataset rows numerically or lexicographically",
    group: "Data",
    create: () => ({ op: "data-sort", column: "revenue", descending: true }),
  },
  {
    key: "data-filter",
    label: "Filter Rows",
    desc: "Keep rows matching a column predicate (eq, neq, contains, gt, gte, lt, lte)",
    group: "Data",
    create: () => ({ op: "data-filter", column: "region", cmp: "eq", value: "US" }),
  },
  {
    key: "data-select-columns",
    label: "Select Columns",
    desc: "Keep and reorder specific columns in a spreadsheet or structured dataset",
    group: "Data",
    create: () => ({ op: "data-select-columns", columns: ["name", "email", "revenue"] }),
  },
  {
    key: "data-limit",
    label: "Limit / Slice Rows",
    desc: "Slice dataset to offset..offset+limit rows for sampling or pagination",
    group: "Data",
    create: () => ({ op: "data-limit", offset: 0, limit: 25 }),
  },
  {
    key: "loc-redact-secrets",
    label: "Redact Config Secrets",
    desc: "Scrub unmasked API keys, passwords, tokens, and DSN credentials with REDACTED",
    group: "Localization",
    create: () => ({ op: "loc-redact-secrets" }),
  },
  {
    key: "loc-fill-missing",
    label: "Fill Missing Translations",
    desc: "Auto-fill empty target locale strings from source text (optional prefix)",
    group: "Localization",
    create: () => ({ op: "loc-fill-missing", fallback: null }),
  },
  {
    key: "loc-normalize-placeholders",
    label: "Normalize Placeholders",
    desc: "Convert format placeholders across Apple (%@), Android/printf (%s), ICU ({0}), and Mustache ({{0}})",
    group: "Localization",
    create: () => ({ op: "loc-normalize-placeholders", style: "icu" }),
  },
  {
    key: "loc-sort-keys",
    label: "Sort Catalog Keys",
    desc: "Deterministically sort localization or config keys alphabetically",
    group: "Localization",
    create: () => ({ op: "loc-sort-keys", descending: false }),
  },
  {
    key: "loc-dedupe-keys",
    label: "Deduplicate Catalog Keys",
    desc: "Remove repeated keys in a localization or config file (keeping last entry)",
    group: "Localization",
    create: () => ({ op: "loc-dedupe-keys" }),
  },
  {
    key: "loc-filter",
    label: "Filter Catalog Entries",
    desc: "Filter localization keys by locale, missing-only status, or key prefix",
    group: "Localization",
    create: () => ({ op: "loc-filter", locale: null, missing_only: true, prefix: null }),
  },
  {
    key: "geo-simplify",
    label: "Simplify Geometry (RDP)",
    desc: "Ramer-Douglas-Peucker line & polygon simplification with meter tolerance",
    group: "Geospatial",
    create: () => ({ op: "geo-simplify", tolerance_m: 25 }),
  },
  {
    key: "geo-round-precision",
    label: "Round Coordinates",
    desc: "Truncate coordinate precision (RFC 7946 recommends 6 decimals) & dedupe vertices",
    group: "Geospatial",
    create: () => ({ op: "geo-round-precision", decimals: 6 }),
  },
  {
    key: "geo-rewind",
    label: "Rewind & Repair Rings",
    desc: "Enforce RFC 7946 Right-Hand Rule winding, close open polygon rings & clamp WGS84 bounds",
    group: "Geospatial",
    create: () => ({ op: "geo-rewind" }),
  },
  {
    key: "geo-clip-bbox",
    label: "Clip to Bounding Box",
    desc: "Filter & clip geographic features to a WGS84 [min_lon, min_lat, max_lon, max_lat] box",
    group: "Geospatial",
    create: () => ({
      op: "geo-clip-bbox",
      min_lon: -122.52,
      min_lat: 37.78,
      max_lon: -122.38,
      max_lat: 37.84,
    }),
  },
  {
    key: "geo-filter",
    label: "Filter Geo Features",
    desc: "Filter features by geometry type (Point/LineString/Polygon) or property key/value",
    group: "Geospatial",
    create: () => ({
      op: "geo-filter",
      geometry_type: null,
      property_key: "category",
      property_value: null,
    }),
  },
  {
    key: "geo-strip-properties",
    label: "Strip Geo Properties",
    desc: "Remove non-whitelisted attributes to slim map payloads & protect privacy",
    group: "Geospatial",
    create: () => ({ op: "geo-strip-properties", keep_keys: ["name"] }),
  },
  {
    key: "bio-reverse-complement",
    label: "Reverse Complement (IUPAC)",
    desc: "Reverse-complement DNA/RNA sequences and reverse Phred quality strings",
    group: "Scientific & Bio",
    create: () => ({ op: "bio-reverse-complement" }),
  },
  {
    key: "bio-transcribe",
    label: "Transcribe DNA <-> RNA",
    desc: "Convert thymine (T) to uracil (U) or reverse-transcribe RNA to DNA",
    group: "Scientific & Bio",
    create: () => ({ op: "bio-transcribe", to_rna: true }),
  },
  {
    key: "bio-translate",
    label: "Translate to Protein",
    desc: "Translate nucleotide coding sequence into 1-letter amino acids (NCBI table 1)",
    group: "Scientific & Bio",
    create: () => ({ op: "bio-translate", frame: 1 }),
  },
  {
    key: "bio-trim-quality",
    label: "Trim FASTQ Quality",
    desc: "Trim low-quality Phred+33 bases from 5' and 3' read ends",
    group: "Scientific & Bio",
    create: () => ({ op: "bio-trim-quality", min_phred: 20 }),
  },
  {
    key: "bio-filter-length",
    label: "Filter Bio Length",
    desc: "Keep sequences, genomic intervals, or molecules within min/max bp or atoms",
    group: "Scientific & Bio",
    create: () => ({ op: "bio-filter-length", min_len: 20, max_len: null }),
  },
  {
    key: "bio-filter-quality",
    label: "Filter Bio Quality",
    desc: "Filter FASTQ reads by mean Phred or BioVCF/GFF3/BED by QUAL/score",
    group: "Scientific & Bio",
    create: () => ({ op: "bio-filter-quality", min_qual: 20 }),
  },
  {
    key: "bio-strip-hetatm",
    label: "Strip Water / HETATM",
    desc: "Remove solvent water (HOH) and non-polymer ligands from PDB/mmCIF structures",
    group: "Scientific & Bio",
    create: () => ({ op: "bio-strip-hetatm" }),
  },
  {
    key: "bio-center-molecule",
    label: "Center 3D Molecule",
    desc: "Translate atomic coordinates (PDB/mmCIF/SDF) so centroid sits at (0, 0, 0) A",
    group: "Scientific & Bio",
    create: () => ({ op: "bio-center-molecule" }),
  },
  {
    key: "bio-strip-metadata",
    label: "Strip Bio Metadata",
    desc: "Remove sequence descriptions, GenBank/PDB headers, and VCF INFO tags",
    group: "Scientific & Bio",
    create: () => ({ op: "bio-strip-metadata" }),
  },
  {
    key: "bio-find-orfs",
    label: "Find 6-Frame ORFs",
    desc: "Scan all 6 reading frames (+1..+3, -1..-3) and extract translated protein ORFs",
    group: "Scientific & Bio",
    create: () => ({ op: "bio-find-orfs", min_aa: 10 }),
  },
  {
    key: "cad-scale",
    label: "CAD Scale",
    desc: "Uniformly scale 2D CAD, PCB, or CNC coordinates, widths, and drills (e.g. 25.4 in->mm)",
    group: "CAD & CAM",
    create: () => ({ op: "cad-scale", factor: 1.0 }),
  },
  {
    key: "cad-normalize-origin",
    label: "Normalize CAD Origin",
    desc: "Translate lower-left workpiece bounding box to (margin, margin) mm",
    group: "CAD & CAM",
    create: () => ({ op: "cad-normalize-origin", margin_mm: 0 }),
  },
  {
    key: "cad-filter-layer",
    label: "Filter CAD Layer",
    desc: "Keep or strip CAD/PCB layers matching a glob or substring pattern",
    group: "CAD & CAM",
    create: () => ({ op: "cad-filter-layer", pattern: "F.Cu", keep: true }),
  },
  {
    key: "cad-flatten-layers",
    label: "Flatten CAD Layers",
    desc: "Merge all CAD/PCB layers into one single production layer",
    group: "CAD & CAM",
    create: () => ({ op: "cad-flatten-layers", layer_name: "0" }),
  },
  {
    key: "cad-optimize-toolpath",
    label: "Optimize Toolpath (TSP)",
    desc: "Greedy nearest-neighbor TSP reordering to minimize CNC/laser rapid air travel",
    group: "CAD & CAM",
    create: () => ({ op: "cad-optimize-toolpath" }),
  },
  {
    key: "cad-simplify",
    label: "Simplify CAD Polylines",
    desc: "Ramer-Douglas-Peucker polyline decimation in millimeters",
    group: "CAD & CAM",
    create: () => ({ op: "cad-simplify", tolerance_mm: 0.1 }),
  },
  {
    key: "cad-offset",
    label: "Kerf / Cutter Offset",
    desc: "Offset closed CAD contours and circles outward (+) or inward (-) in mm",
    group: "CAD & CAM",
    create: () => ({ op: "cad-offset", distance_mm: 0.1 }),
  },
  {
    key: "cad-panelize",
    label: "Panelize PCB / Part",
    desc: "Step-and-repeat a CAD/PCB layout into a cols x rows manufacturing panel",
    group: "CAD & CAM",
    create: () => ({ op: "cad-panelize", cols: 2, rows: 2, spacing_mm: 2.0 }),
  },
  {
    key: "cad-extrude",
    label: "Extrude CAD 3D Depth",
    desc: "Set board/part thickness in mm for 3D OBJ/STL/PLY/GLB exports",
    group: "CAD & CAM",
    create: () => ({ op: "cad-extrude", depth_mm: 1.6 }),
  },
  {
    key: "cad-mirror",
    label: "Mirror CAD / PCB",
    desc: "Flip 2D CAD, bottom-side PCB, or embroidery geometry horizontally (X) or vertically (Y)",
    group: "CAD & CAM",
    create: () => ({ op: "cad-mirror", axis: "x" }),
  },
  {
    key: "cad-rotate",
    label: "Rotate CAD / PCB",
    desc: "Rotate 2D CAD/CAM geometry CCW around its bounding-box center (degrees)",
    group: "CAD & CAM",
    create: () => ({ op: "cad-rotate", angle_deg: 90 }),
  },
  {
    key: "music-transpose",
    label: "Transpose Music",
    desc: "Shift non-percussion notes and chords by semitones (-48..+48) and update key signature",
    group: "Music & MIDI",
    create: () => ({ op: "music-transpose", semitones: 2 }),
  },
  {
    key: "music-tempo",
    label: "Set / Scale Tempo",
    desc: "Set absolute BPM (20..360) or multiply all tempo map events (0.25x..4.0x)",
    group: "Music & MIDI",
    create: () => ({ op: "music-tempo", bpm: 132, scale: null }),
  },
  {
    key: "music-quantize",
    label: "Quantize Rhythm",
    desc: "Snap note start ticks and durations to 1/4, 1/8, 1/12, 1/16, or 1/32 grid",
    group: "Music & MIDI",
    create: () => ({ op: "music-quantize", grid_divisions: 16, strength: 1.0 }),
  },
  {
    key: "music-velocity-normalize",
    label: "Normalize Velocity",
    desc: "Balance note dynamics toward a target velocity within min/max bounds (1..127)",
    group: "Music & MIDI",
    create: () => ({ op: "music-velocity-normalize", target: 96, min_vel: 32, max_vel: 120 }),
  },
  {
    key: "music-filter-tracks",
    label: "Filter Music Tracks",
    desc: "Keep or drop tracks by name/index, or strip MIDI channel 10 percussion",
    group: "Music & MIDI",
    create: () => ({
      op: "music-filter-tracks",
      keep_tracks: [],
      strip_tracks: [],
      strip_percussion: true,
    }),
  },
  {
    key: "music-trim",
    label: "Trim Beats",
    desc: "Extract a beat range [start, end] from a score or MIDI sequence and rebase to beat 0",
    group: "Music & MIDI",
    create: () => ({ op: "music-trim", start_beats: 0, end_beats: 8 }),
  },
  {
    key: "music-humanize",
    label: "Humanize Groove",
    desc: "Deterministic micro-timing (+/- ms) and velocity groove variation",
    group: "Music & MIDI",
    create: () => ({ op: "music-humanize", timing_ms: 12, velocity_range: 10 }),
  },
  {
    key: "music-merge",
    label: "Merge Music Tracks",
    desc: "Collapse all tracks into a single unified multi-voice score or MIDI track",
    group: "Music & MIDI",
    create: () => ({ op: "music-merge" }),
  },
  {
    key: "music-swing",
    label: "Swing / Shuffle Groove",
    desc: "Delay off-beat 1/8 or 1/16 subdivisions for jazz/funk swing feel (0.0..0.5)",
    group: "Music & MIDI",
    create: () => ({ op: "music-swing", amount: 0.33, grid_divisions: 8 }),
  },
  {
    key: "music-arpeggiate",
    label: "Arpeggiate Chords",
    desc: "Break simultaneous chord stacks into rhythmic up, down, or up-down arpeggios",
    group: "Music & MIDI",
    create: () => ({ op: "music-arpeggiate", step_divisions: 16, direction: "up" }),
  },
  {
    key: "archive-filter",
    label: "Filter Archive & Strip Junk",
    desc: "Filter entries by include/exclude globs and strip .DS_Store, __MACOSX/, Thumbs.db",
    group: "Archives",
    create: () => ({ op: "archive-filter", include: [], exclude: [], strip_junk: true }),
  },
  {
    key: "archive-strip-prefix",
    label: "Strip Archive Prefix",
    desc: "Remove a leading folder prefix or N path levels (like tar --strip-components)",
    group: "Archives",
    create: () => ({ op: "archive-strip-prefix", prefix: null, levels: 1 }),
  },
  {
    key: "archive-add-prefix",
    label: "Add Archive Prefix",
    desc: "Wrap all entries inside a clean top-level folder prefix",
    group: "Archives",
    create: () => ({ op: "archive-add-prefix", prefix: "release" }),
  },
  {
    key: "archive-dedupe",
    label: "Dedupe Archive Entries",
    desc: "Remove duplicate paths or byte-identical SHA-256 files",
    group: "Archives",
    create: () => ({ op: "archive-dedupe", by_content: true }),
  },
  {
    key: "archive-normalize",
    label: "Reproducible Normalize",
    desc: "Sanitize unsafe paths, sort entries, zero timestamps, normalize POSIX modes",
    group: "Archives",
    create: () => ({
      op: "archive-normalize",
      sort_entries: true,
      zero_timestamps: true,
      sanitize_paths: true,
    }),
  },
  {
    key: "archive-recompress",
    label: "Recompress Level",
    desc: "Repack ZIP/TAR.GZ/GZIP with compression level 0 (store) to 9 (max)",
    group: "Archives",
    create: () => ({ op: "archive-recompress", level: 9 }),
  },
  {
    key: "archive-flatten",
    label: "Flatten Archive Paths",
    desc: "Flatten nested directories into a single top-level directory",
    group: "Archives",
    create: () => ({ op: "archive-flatten", separator: null }),
  },
  {
    key: "archive-manifest",
    label: "Inject SHA-256 Manifest",
    desc: "Embed deterministic export2-manifest.json with per-file SHA-256 digests",
    group: "Archives",
    create: () => ({ op: "archive-manifest", include_sha256: true }),
  },
  {
    key: "archive-rename",
    label: "Rename Archive Paths",
    desc: "Rewrite matching path prefixes or substrings across all entries",
    group: "Archives",
    create: () => ({ op: "archive-rename", from: "src/", to: "dist/" }),
  },
  {
    key: "archive-chmod",
    label: "Set Archive Permissions",
    desc: "Set octal POSIX permissions (0644/0755) on matching entries or all files",
    group: "Archives",
    create: () => ({ op: "archive-chmod", pattern: "*.sh", mode: 0o755 }),
  },
  {
    key: "web-redact-pii",
    label: "Redact PII & Tokens",
    desc: "Scrub email addresses, Authorization/Cookie/Bearer/API tokens, and IPv4s",
    group: "Email & Web",
    create: () => ({
      op: "web-redact-pii",
      redact_emails: true,
      redact_tokens: true,
      redact_ips: true,
    }),
  },
  {
    key: "web-strip-headers",
    label: "Strip Headers & Trackers",
    desc: "Remove Received/Cookie/Referer headers and utm_*/fbclid/gclid params",
    group: "Email & Web",
    create: () => ({ op: "web-strip-headers", headers: [], strip_tracking: true }),
  },
  {
    key: "web-strip-attachments",
    label: "Strip MIME Attachments",
    desc: "Drop binary attachments from EML/MBOX/MHTML (or retain matching MIME prefixes)",
    group: "Email & Web",
    create: () => ({ op: "web-strip-attachments", keep_mime: [] }),
  },
  {
    key: "web-filter",
    label: "Filter Mail / Feed / HTTP",
    desc: "Keep matching messages, feed articles, or HTTP status code ranges",
    group: "Email & Web",
    create: () => ({
      op: "web-filter",
      query: null,
      sender_or_domain: null,
      min_status: null,
      max_status: null,
    }),
  },
  {
    key: "web-dedupe",
    label: "Dedupe Messages / Items",
    desc: "Remove duplicate emails, feed entries, or HTTP URLs by ID or title+date",
    group: "Email & Web",
    create: () => ({ op: "web-dedupe", by_url_or_id: true }),
  },
  {
    key: "web-sort",
    label: "Sort Mail / Feed / Capture",
    desc: "Order items by date, title, latency duration, or payload size",
    group: "Email & Web",
    create: () => ({ op: "web-sort", by: "date", descending: true }),
  },
  {
    key: "web-strip-html",
    label: "HTML to Plain Text",
    desc: "Strip HTML tags, scripts, and styles into clean readable text",
    group: "Email & Web",
    create: () => ({ op: "web-strip-html" }),
  },
  {
    key: "web-limit",
    label: "Limit Items",
    desc: "Keep only the first N messages, feed articles, or capture entries",
    group: "Email & Web",
    create: () => ({ op: "web-limit", limit: 20 }),
  },
  {
    key: "web-canonicalize-urls",
    label: "Canonicalize URLs",
    desc: "Lowercase scheme/host, strip default ports & trackers, sort query keys",
    group: "Email & Web",
    create: () => ({
      op: "web-canonicalize-urls",
      strip_fragments: true,
      force_https: true,
    }),
  },
  {
    key: "web-extract-links",
    label: "Extract Link Inventory",
    desc: "Pull all HTTP/HTTPS links from headers, HTML, and text into a flat list",
    group: "Email & Web",
    create: () => ({ op: "web-extract-links", unique_only: true }),
  },
  {
    key: "log-filter",
    label: "Filter Logs / Traces",
    desc: "Keep entries matching minimum severity, service/host, query, or HTTP status",
    group: "Logs & Telemetry",
    create: () => ({
      op: "log-filter",
      min_severity: "warn",
      service: null,
      query: null,
      min_status: null,
      max_status: null,
    }),
  },
  {
    key: "log-redact-pii",
    label: "Redact Log PII & Tokens",
    desc: "Scrub emails, Bearer/API/password tokens, and IPv4s across logs and attributes",
    group: "Logs & Telemetry",
    create: () => ({
      op: "log-redact-pii",
      redact_emails: true,
      redact_tokens: true,
      redact_ips: true,
    }),
  },
  {
    key: "log-dedupe",
    label: "Dedupe Logs / Collapse Stacks",
    desc: "Collapse duplicate log lines or sum identical flamegraph stack paths",
    group: "Logs & Telemetry",
    create: () => ({ op: "log-dedupe" }),
  },
  {
    key: "log-sort",
    label: "Sort Telemetry Entries",
    desc: "Order log lines, spans, or samples by timestamp, severity, duration, or value",
    group: "Logs & Telemetry",
    create: () => ({ op: "log-sort", by: "duration", descending: true }),
  },
  {
    key: "log-time-shift",
    label: "Shift Log Timestamps",
    desc: "Adjust parsed timestamps by signed milliseconds to align skewed clocks",
    group: "Logs & Telemetry",
    create: () => ({ op: "log-time-shift", offset_ms: 0 }),
  },
  {
    key: "log-extract-fields",
    label: "Extract KV Fields",
    desc: "Promote inline key=value tokens from messages into structured fields",
    group: "Logs & Telemetry",
    create: () => ({ op: "log-extract-fields", keep_fields: [] }),
  },
  {
    key: "log-sample",
    label: "Downsample Logs (1/N)",
    desc: "Deterministic stride sampling while optionally keeping all ERROR/FATAL entries",
    group: "Logs & Telemetry",
    create: () => ({ op: "log-sample", every_n: 5, keep_errors: true }),
  },
  {
    key: "log-limit",
    label: "Limit Log Entries",
    desc: "Retain at most N log lines, trace spans, stacks, or metric samples",
    group: "Logs & Telemetry",
    create: () => ({ op: "log-limit", limit: 100 }),
  },
  {
    key: "log-anonymize-ip",
    label: "Anonymize IPv4 Subnets",
    desc: "Mask host octets (/24, /16, or /8) while preserving subnet grouping for GDPR",
    group: "Logs & Telemetry",
    create: () => ({ op: "log-anonymize-ip", ipv4_prefix_bits: 24 }),
  },
  {
    key: "log-correlate-trace",
    label: "Correlate Trace Tree",
    desc: "Group spans by trace_id into parent-child hierarchy order and tag span_depth",
    group: "Logs & Telemetry",
    create: () => ({ op: "log-correlate-trace", trace_id: null }),
  },
  {
    key: "log-cluster-patterns",
    label: "Cluster Log Patterns",
    desc: "Collapse repetitive log messages into Drain-style templates sorted by frequency",
    group: "Logs & Telemetry",
    create: () => ({ op: "log-cluster-patterns", min_count: 1 }),
  },
  {
    key: "sec-strip-private-keys",
    label: "Strip Private Keys",
    desc: "Remove exposed PRIVATE KEY blocks and secret JWK parameters (d, p, q, k)",
    group: "Security & PKI",
    create: () => ({ op: "sec-strip-private-keys" }),
  },
  {
    key: "sec-filter-expired",
    label: "Filter Expired Certs / JWTs",
    desc: "Drop expired X.509 certificates and JWT tokens while preserving valid items",
    group: "Security & PKI",
    create: () => ({ op: "sec-filter-expired", now_epoch_secs: null }),
  },
  {
    key: "sec-redact-claims",
    label: "Redact Sensitive Claims",
    desc: "Scrub personal emails, subjects, and secrets from JWT claims and subjects",
    group: "Security & PKI",
    create: () => ({ op: "sec-redact-claims" }),
  },
  {
    key: "sec-dedupe",
    label: "Dedupe Keys / Components",
    desc: "Deduplicate repeated certificates, JWKs, SSH keys, or SBOM components by SHA-256",
    group: "Security & PKI",
    create: () => ({ op: "sec-dedupe" }),
  },
  {
    key: "sec-sort",
    label: "Sort Security Items",
    desc: "Order certificates, keys, or SBOM components by name, expiry, kind, or fingerprint",
    group: "Security & PKI",
    create: () => ({ op: "sec-sort", by: "name", descending: false }),
  },
  {
    key: "sec-normalize",
    label: "Normalize PEM / JWK / SBOM",
    desc: "Canonicalize PEM labels, line wrapping, deduplicate, and sort deterministically",
    group: "Security & PKI",
    create: () => ({ op: "sec-normalize" }),
  },
  {
    key: "sec-order-chain",
    label: "Order X.509 Cert Chain",
    desc: "Sort PEM certificate chain from leaf -> intermediate -> root by issuer/subject linkage",
    group: "Security & PKI",
    create: () => ({ op: "sec-order-chain" }),
  },
  {
    key: "sec-filter-license",
    label: "Filter SBOM Licenses",
    desc: "Keep allowed SPDX licenses or exclude strong copyleft (GPL/AGPL/SSPL) packages",
    group: "Security & PKI",
    create: () => ({ op: "sec-filter-license", allow: [], deny: ["GPL", "AGPL", "SSPL"] }),
  },
  {
    key: "net-filter",
    label: "Filter Packets / DNS / Rules",
    desc: "Keep network records matching protocol, port, IP/host substring, or action",
    group: "Networking & Packets",
    create: () => ({
      op: "net-filter",
      protocol: null,
      port: null,
      ip_or_host: null,
      action: null,
    }),
  },
  {
    key: "net-anonymize-ip",
    label: "Mask Network IPv4 Subnets",
    desc: "Subnet-preserving IPv4 anonymization (/24, /16, /8) across text and binary PCAP frames",
    group: "Networking & Packets",
    create: () => ({ op: "net-anonymize-ip", ipv4_prefix_bits: 24 }),
  },
  {
    key: "net-dedupe",
    label: "Dedupe / Aggregate Flows",
    desc: "Collapse duplicate DNS/firewall rules or sum bytes & packets for identical 5-tuple flows",
    group: "Networking & Packets",
    create: () => ({ op: "net-dedupe" }),
  },
  {
    key: "net-sort",
    label: "Sort Network Records",
    desc: "Order packets, flows, DNS records, or routes by timestamp, bytes, port, or name",
    group: "Networking & Packets",
    create: () => ({ op: "net-sort", by: "bytes", descending: true }),
  },
  {
    key: "net-strip-payload",
    label: "Strip L7 Packet Payloads",
    desc: "Truncate PCAP/PCAPNG packets to L3/L4 headers and scrub inline proxy secrets",
    group: "Networking & Packets",
    create: () => ({ op: "net-strip-payload" }),
  },
  {
    key: "net-limit",
    label: "Limit Network Records",
    desc: "Retain at most N packets, flows, DNS records, firewall rules, or routes",
    group: "Networking & Packets",
    create: () => ({ op: "net-limit", limit: 100 }),
  },
  {
    key: "net-filter-bpf",
    label: "BPF Packet Filter",
    desc: "Filter packets and flows with BPF expressions (e.g. tcp and port 443 and not icmp)",
    group: "Networking & Packets",
    create: () => ({ op: "net-filter-bpf", expr: "tcp and port 443" }),
  },
  {
    key: "net-extract-dns",
    label: "Extract DNS Queries",
    desc: "Extract dissected UDP/53 DNS queries or DNS zone records into normalized DNS entries",
    group: "Networking & Packets",
    create: () => ({ op: "net-extract-dns" }),
  },
  {
    key: "devops-pin-versions",
    label: "Pin Images & CI Actions",
    desc: "Replace :latest/tagless container images and @main GitHub Actions with pinned versions",
    group: "Cloud & DevOps",
    create: () => ({ op: "devops-pin-versions", default_tag: "1.0.0" }),
  },
  {
    key: "devops-redact-secrets",
    label: "Redact DevOps Secrets",
    desc: "Mask hardcoded PASSWORD, SECRET, API_KEY, TOKEN, and sk_live_ values with ${REDACTED}",
    group: "Cloud & DevOps",
    create: () => ({ op: "devops-redact-secrets" }),
  },
  {
    key: "devops-harden",
    label: "Harden Containers & IaC",
    desc: "Add non-root USER, drop privileged: true, inject K8s limits, narrow 0.0.0.0/0 & write-all",
    group: "Cloud & DevOps",
    create: () => ({ op: "devops-harden" }),
  },
  {
    key: "devops-filter",
    label: "Filter DevOps / Schema Items",
    desc: "Keep stages, K8s resources, TF blocks, API endpoints, schema types, or CI jobs matching kind/query",
    group: "Cloud & DevOps",
    create: () => ({ op: "devops-filter", kind: null, query: null }),
  },
  {
    key: "devops-dedupe",
    label: "Dedupe DevOps / Schemas",
    desc: "Remove duplicate resources, services, endpoints, types, messages, or CI jobs",
    group: "Cloud & DevOps",
    create: () => ({ op: "devops-dedupe" }),
  },
  {
    key: "devops-sort",
    label: "Sort DevOps / Schema Items",
    desc: "Order resources, endpoints, or schema types by name, kind, risk, or dependency order",
    group: "Cloud & DevOps",
    create: () => ({ op: "devops-sort", by: "name", descending: false }),
  },
  {
    key: "devops-extract-images",
    label: "Extract Image & Action BOM",
    desc: "Build a deduplicated supply-chain inventory of container images, CI runners, and GitHub Actions",
    group: "Cloud & DevOps",
    create: () => ({ op: "devops-extract-images" }),
  },
  {
    key: "devops-validate-refs",
    label: "Validate Refs & Topo-Sort",
    desc: "Prune dangling depends_on/needs/COPY --from refs, break cycles, and sort topologically",
    group: "Cloud & DevOps",
    create: () => ({ op: "devops-validate-refs" }),
  },
  {
    key: "fin-redact-pii",
    label: "Redact IBAN & Account PII",
    desc: "Mask IBANs, bank account/routing numbers, 13-19 digit PANs, and SSNs with ****",
    group: "Finance & Accounting",
    create: () => ({ op: "fin-redact-pii" }),
  },
  {
    key: "fin-reconcile",
    label: "Reconcile Ledger & Balances",
    desc: "Balance double-entry postings and recompute closing statement balances (opening + net)",
    group: "Finance & Accounting",
    create: () => ({ op: "fin-reconcile" }),
  },
  {
    key: "fin-categorize",
    label: "Auto-Categorize Transactions",
    desc: "Tag entries with Income:Revenue, Expenses:Cloud, Expenses:Dining, Housing, or Travel",
    group: "Finance & Accounting",
    create: () => ({ op: "fin-categorize" }),
  },
  {
    key: "fin-convert-currency",
    label: "Convert Currency (FX)",
    desc: "Convert transaction and balance amounts to a target ISO 4217 currency with a fixed FX rate",
    group: "Finance & Accounting",
    create: () => ({ op: "fin-convert-currency", target_currency: "USD", rate: 1.08 }),
  },
  {
    key: "fin-filter",
    label: "Filter Transactions",
    desc: "Keep entries matching payee/memo/category query, min/max amount, or credit/debit direction",
    group: "Finance & Accounting",
    create: () => ({ op: "fin-filter", query: null, min_amount: null, max_amount: null, direction: null }),
  },
  {
    key: "fin-dedupe",
    label: "Dedupe Transactions",
    desc: "Remove duplicate entries sharing FITID or (date, amount, payee)",
    group: "Finance & Accounting",
    create: () => ({ op: "fin-dedupe" }),
  },
  {
    key: "fin-sort",
    label: "Sort Transactions",
    desc: "Order bank statements, payments, or ledger entries by date, amount, payee, or category",
    group: "Finance & Accounting",
    create: () => ({ op: "fin-sort", by: "date", descending: false }),
  },
  {
    key: "fin-trial-balance",
    label: "Trial Balance Rollup",
    desc: "Aggregate all transactions by category into a reconciled double-entry trial balance",
    group: "Finance & Accounting",
    create: () => ({ op: "fin-trial-balance" }),
  },
  {
    key: "fin-split-tax",
    label: "Split VAT / Sales Tax",
    desc: "Split gross transactions into net + paired tax lines preserving exact net cashflow",
    group: "Finance & Accounting",
    create: () => ({ op: "fin-split-tax", rate_pct: 20, tax_account: "Expenses:Taxes" }),
  },
  {
    key: "acad-dedupe",
    label: "Dedupe Citations & Triples",
    desc: "Remove duplicate bibliography entries (by DOI or title+year), RDF triples, and graph edges",
    group: "Academic & Knowledge",
    create: () => ({ op: "acad-dedupe" }),
  },
  {
    key: "acad-normalize",
    label: "Normalize DOIs, Keys & Authors",
    desc: "Strip DOI URL prefixes, format authors as Last, First, slugify keys, and sort RDF prefixes",
    group: "Academic & Knowledge",
    create: () => ({ op: "acad-normalize" }),
  },
  {
    key: "acad-strip-drafts",
    label: "Strip LaTeX/Org Drafts",
    desc: "Remove % comments, \\todo/\\fixme/\\draft macros, and Org TODO/COMMENT draft headings",
    group: "Academic & Knowledge",
    create: () => ({ op: "acad-strip-drafts" }),
  },
  {
    key: "acad-filter-year",
    label: "Filter Publication Years",
    desc: "Keep citations within an inclusive min/max publication year range",
    group: "Academic & Knowledge",
    create: () => ({ op: "acad-filter-year", min_year: 2015, max_year: null }),
  },
  {
    key: "acad-filter-type",
    label: "Filter Entry Type / Predicate",
    desc: "Keep citations matching entry type (article, inproceedings, book) or RDF predicate",
    group: "Academic & Knowledge",
    create: () => ({ op: "acad-filter-type", entry_type: "article" }),
  },
  {
    key: "acad-sort",
    label: "Sort Citations & Graph",
    desc: "Deterministically order bibliography entries by year, author, title, or citation key",
    group: "Academic & Knowledge",
    create: () => ({ op: "acad-sort", by: "year", descending: true }),
  },
  {
    key: "acad-redact-authors",
    label: "Double-Blind Redact Authors",
    desc: "Mask author names and ORCIDs across citations, manuscripts, and graphs for peer review",
    group: "Academic & Knowledge",
    create: () => ({ op: "acad-redact-authors" }),
  },
  {
    key: "acad-compact-graph",
    label: "Compact RDF & Citation Graph",
    desc: "Prune self-loops, duplicate parallel edges, isolated orphan nodes, and unused RDF prefixes",
    group: "Academic & Knowledge",
    create: () => ({ op: "acad-compact-graph" }),
  },
  {
    key: "acad-format-style",
    label: "Format Citation Style (APA/IEEE/Chicago)",
    desc: "Render Markdown and HTML bibliographies in APA, IEEE, or Chicago scholarly citation style",
    group: "Academic & Knowledge",
    create: () => ({ op: "acad-format-style", style: "apa" }),
  },
  {
    key: "acad-prune-broken-cites",
    label: "Prune Broken Citations",
    desc: "Strip unresolved \\cite{key} and [cite:@key] references missing from the bibliography",
    group: "Academic & Knowledge",
    create: () => ({ op: "acad-prune-broken-cites" }),
  },
  {
    key: "ml-redact-pii",
    label: "Redact ML Dataset PII",
    desc: "Mask emails, API keys, secrets, SSNs, and IPs in SFT/DPO datasets, model cards, and tensor metadata",
    group: "AI & ML",
    create: () => ({ op: "ml-redact-pii" }),
  },
  {
    key: "ml-dedupe",
    label: "Dedupe ML Examples & Tensors",
    desc: "Remove duplicate chat/SFT examples, tensors, vocabulary entries, or benchmark eval tasks",
    group: "AI & ML",
    create: () => ({ op: "ml-dedupe" }),
  },
  {
    key: "ml-convert-chat-schema",
    label: "Convert Chat Schema (SFT/DPO)",
    desc: "Transcode conversational fine-tuning datasets between OpenAI, ShareGPT, Alpaca, and DPO",
    group: "AI & ML",
    create: () => ({ op: "ml-convert-chat-schema", schema: "sharegpt" }),
  },
  {
    key: "ml-filter-examples",
    label: "Filter ML Examples / Tensors",
    desc: "Filter chat/SFT examples by role, token budget, or substring query (or tensors by name)",
    group: "AI & ML",
    create: () => ({ op: "ml-filter-examples", role: null, min_tokens: null, max_tokens: null, query: "" }),
  },
  {
    key: "ml-strip-metadata",
    label: "Strip Tensor Metadata",
    desc: "Remove custom metadata KV pairs from GGUF, Safetensors __metadata__, ONNX, or model cards",
    group: "AI & ML",
    create: () => ({ op: "ml-strip-metadata" }),
  },
  {
    key: "ml-edit-metadata",
    label: "Edit ML Metadata KV",
    desc: "Insert or update a metadata key-value entry on GGUF, Safetensors, ONNX, or model cards",
    group: "AI & ML",
    create: () => ({ op: "ml-edit-metadata", key: "general.license", value: "apache-2.0" }),
  },
  {
    key: "ml-quantize-estimate",
    label: "Quantize VRAM Estimate",
    desc: "Project 4-bit, 8-bit, or 16-bit tensor quantization and recalculate estimated inference VRAM",
    group: "AI & ML",
    create: () => ({ op: "ml-quantize-estimate", bits: 4 }),
  },
  {
    key: "ml-sort",
    label: "Sort ML Tensors / Eval / Data",
    desc: "Deterministically order tensors, examples, eval tasks, or vocab by name, params, tokens, or score",
    group: "AI & ML",
    create: () => ({ op: "ml-sort", by: "params", descending: true }),
  },
  {
    key: "ml-sanitize-nan",
    label: "Sanitize NaN / Inf Weights",
    desc: "Zero non-finite F32/F64/F16/BF16 weights and NaN benchmark scores in place",
    group: "AI & ML",
    create: () => ({ op: "ml-sanitize-nan" }),
  },
  {
    key: "ml-truncate-tokens",
    label: "Truncate Context Tokens",
    desc: "Cap oversized chat/SFT/DPO example messages to fit within a maximum token budget",
    group: "AI & ML",
    create: () => ({ op: "ml-truncate-tokens", max_tokens: 2048 }),
  },
  {
    key: "med-deidentify-hipaa",
    label: "HIPAA Safe Harbor De-ID",
    desc: "Redact all 18 HIPAA Safe Harbor identifiers across patients, clinical notes, DICOM (0010,xxxx), EDF, and NIfTI",
    group: "Healthcare & Medical",
    create: () => ({ op: "med-deidentify-hipaa" }),
  },
  {
    key: "med-filter-observations",
    label: "Filter Clinical Observations",
    desc: "Filter lab results and vitals by LOINC code, abnormal/critical flag, value range, or query",
    group: "Healthcare & Medical",
    create: () => ({ op: "med-filter-observations", code: null, abnormal_only: true, min_value: null, max_value: null, query: "" }),
  },
  {
    key: "med-filter-channels",
    label: "Filter Biosignal Channels",
    desc: "Keep or drop EDF/WFDB physiological channels (EEG/ECG leads) by label",
    group: "Healthcare & Medical",
    create: () => ({ op: "med-filter-channels", channels: ["ECG", "MLII"], drop: false }),
  },
  {
    key: "med-trim-signal",
    label: "Trim Biosignal Window",
    desc: "Slice EDF or WFDB waveform recordings to a [start, end] time window in seconds",
    group: "Healthcare & Medical",
    create: () => ({ op: "med-trim-signal", start_secs: 0, end_secs: 2 }),
  },
  {
    key: "med-normalize-units",
    label: "Normalize Clinical Units (SI/UCUM)",
    desc: "Convert degF -> Cel, lb -> kg, and glucose/cholesterol mg/dL -> mmol/L",
    group: "Healthcare & Medical",
    create: () => ({ op: "med-normalize-units" }),
  },
  {
    key: "med-window-level",
    label: "Window / Level Slice (WL/WW)",
    desc: "Adjust DICOM or NIfTI axial slice grayscale contrast center (WL) and width (WW)",
    group: "Healthcare & Medical",
    create: () => ({ op: "med-window-level", center: 120, width: 220 }),
  },
  {
    key: "med-strip-notes",
    label: "Strip Notes & Private Tags",
    desc: "Remove clinical free-text notes (NTE, C|, WFDB #, NIfTI descrip) and odd-group DICOM private tags",
    group: "Healthcare & Medical",
    create: () => ({ op: "med-strip-notes" }),
  },
  {
    key: "med-sort",
    label: "Sort Clinical Records / Channels",
    desc: "Deterministically sort observations, patients, or channels by code, value, time, or name",
    group: "Healthcare & Medical",
    create: () => ({ op: "med-sort", by: "code", descending: false }),
  },
  {
    key: "med-flag-abnormal",
    label: "Flag Out-of-Range Labs",
    desc: "Evaluate every numeric lab/vital observation against its reference range and update abnormal flags",
    group: "Healthcare & Medical",
    create: () => ({ op: "med-flag-abnormal" }),
  },
  {
    key: "med-resample-signal",
    label: "Resample Biosignal Rate (Hz)",
    desc: "Linearly resample EDF or WFDB ECG/EEG waveform channels to a uniform target frequency",
    group: "Healthcare & Medical",
    create: () => ({ op: "med-resample-signal", target_hz: 250 }),
  },
  {
    key: "game-strip-hidden-layers",
    label: "Strip Hidden Game Layers",
    desc: "Remove hidden/invisible tile or sprite layers from Tiled TMX, LDtk, and Aseprite files",
    group: "Game Dev",
    create: () => ({ op: "game-strip-hidden-layers" }),
  },
  {
    key: "game-scale-voxels",
    label: "Scale Voxels / Skeleton",
    desc: "Uniformly scale MagicaVoxel .vox coordinates or BVH bone offsets (0.125x..4x)",
    group: "Game Dev",
    create: () => ({ op: "game-scale-voxels", factor: 0.5 }),
  },
  {
    key: "game-trim-mocap",
    label: "Trim Mocap / Sprite Frames",
    desc: "Slice BVH skeletal animation or Aseprite frame timelines to [start, end]",
    group: "Game Dev",
    create: () => ({ op: "game-trim-mocap", start_frame: 0, end_frame: 30 }),
  },
  {
    key: "game-resample-mocap",
    label: "Resample Mocap FPS",
    desc: "Linearly interpolate BVH pose channels or retime Aseprite frames to target FPS",
    group: "Game Dev",
    create: () => ({ op: "game-resample-mocap", target_fps: 30 }),
  },
  {
    key: "game-prune-unused",
    label: "Prune Unused Game Entries",
    desc: "Drop empty tile layers, zero-size atlas regions, zero kerning pairs, or unreachable Yarn nodes",
    group: "Game Dev",
    create: () => ({ op: "game-prune-unused" }),
  },
  {
    key: "game-quantize-palette",
    label: "Quantize Game Palette",
    desc: "Reduce MagicaVoxel or Aseprite palettes to N colors and remap indices",
    group: "Game Dev",
    create: () => ({ op: "game-quantize-palette", max_colors: 16 }),
  },
  {
    key: "game-filter-regions",
    label: "Filter Atlas / Entities / Nodes",
    desc: "Keep matching atlas sprites, BMFont glyphs, level entities, MTL materials, or Yarn nodes",
    group: "Game Dev",
    create: () => ({ op: "game-filter-regions", query: "", min_size: null }),
  },
  {
    key: "game-normalize-pbr",
    label: "Normalize PBR Materials (MTL)",
    desc: "Clamp Kd/Ks/Pr/Pm/d/Ns scalars and normalize Windows backslash texture paths",
    group: "Game Dev",
    create: () => ({ op: "game-normalize-pbr" }),
  },
  {
    key: "game-strip-comments",
    label: "Strip Game Comments",
    desc: "Remove Yarn // and Wavefront MTL # comments for cleaner production builds",
    group: "Game Dev",
    create: () => ({ op: "game-strip-comments" }),
  },
  {
    key: "game-sort",
    label: "Sort Game Assets",
    desc: "Deterministically sort atlas regions, materials, layers, or Yarn nodes by name, size, or id",
    group: "Game Dev",
    create: () => ({ op: "game-sort", by: "name", descending: false }),
  },
  {
    key: "telem-filter-ids",
    label: "Filter CAN IDs / ROS Topics",
    desc: "Keep matching hex CAN IDs, ROS 2 MCAP topics, Influx measurements, or URDF links",
    group: "Robotics & Telemetry",
    create: () => ({ op: "telem-filter-ids", can_ids: [], topics: [], query: "" }),
  },
  {
    key: "telem-resample",
    label: "Resample Telemetry (Hz)",
    desc: "Uniformly downsample CAN frames, MCAP messages, or GNSS tracks to target Hz",
    group: "Robotics & Telemetry",
    create: () => ({ op: "telem-resample", target_hz: 10 }),
  },
  {
    key: "telem-rebase-time",
    label: "Rebase Timestamps",
    desc: "Shift trace timestamps so recording starts cleanly at start_sec (e.g. 0.0s)",
    group: "Robotics & Telemetry",
    create: () => ({ op: "telem-rebase-time", start_sec: 0 }),
  },
  {
    key: "telem-anonymize-gps",
    label: "Anonymize GPS Coordinates",
    desc: "Mask high-precision NMEA/MAVLink coordinates to fewer decimal places or shift geofence",
    group: "Robotics & Telemetry",
    create: () => ({ op: "telem-anonymize-gps", precision_decimals: 2, shift_lat: 0, shift_lon: 0 }),
  },
  {
    key: "telem-clamp-limits",
    label: "Clamp Altitude / Joint Limits",
    desc: "Enforce max drone altitude (m), speed/velocity, and URDF/SDF joint effort caps",
    group: "Robotics & Telemetry",
    create: () => ({ op: "telem-clamp-limits", max_altitude_m: 120, max_speed_mps: null, max_effort: null }),
  },
  {
    key: "telem-strip-errors",
    label: "Strip CAN / NMEA Errors",
    desc: "Remove CAN ErrorFrame records, invalid NMEA XOR checksums, and non-finite samples",
    group: "Robotics & Telemetry",
    create: () => ({ op: "telem-strip-errors" }),
  },
  {
    key: "telem-normalize-units",
    label: "Normalize Telemetry Units (SI)",
    desc: "Convert mph/kmh/knots -> m/s, ft -> m, and degF -> C across DBC & Influx",
    group: "Robotics & Telemetry",
    create: () => ({ op: "telem-normalize-units" }),
  },
  {
    key: "telem-audit-robot",
    label: "Repair Robot URDF / SDF",
    desc: "Inject safe default inertial mass and revolute/prismatic joint <limit> safety bounds",
    group: "Robotics & Telemetry",
    create: () => ({ op: "telem-audit-robot" }),
  },
  {
    key: "telem-strip-metadata",
    label: "Strip Telemetry Metadata",
    desc: "Remove DBC CM_ comments, CAN trace comments, and non-essential headers",
    group: "Robotics & Telemetry",
    create: () => ({ op: "telem-strip-metadata" }),
  },
  {
    key: "telem-sort",
    label: "Sort Telemetry / Robot Items",
    desc: "Deterministically sort frames, signals, links, joints, or waypoints by time, id, or name",
    group: "Robotics & Telemetry",
    create: () => ({ op: "telem-sort", by: "time", descending: false }),
  },
  {
    key: "vision-cutout",
    label: "Vision Subject Cutout",
    desc: "Apple Vision neural foreground mask (fallback in WASM)",
    group: "Apple ML",
    create: () => ({ op: "vision-cutout" }),
  },
  {
    key: "vision-redact",
    label: "Vision Privacy Redact",
    desc: "Apple Vision auto-blur for faces and OCR text lines",
    group: "Apple ML",
    create: () => ({ op: "vision-redact", faces: true, text: true, blur_radius: 14 }),
  },
  {
    key: "vision-deskew",
    label: "Vision Document Deskew",
    desc: "Apple Vision document quadrilateral perspective correction",
    group: "Apple ML",
    create: () => ({ op: "vision-deskew" }),
  },
  {
    key: "coreml",
    label: "Core ML Model (ANE)",
    desc: "Run any .mlpackage or .mlmodelc on Apple Neural Engine",
    group: "Apple ML",
    create: () => ({ op: "coreml", model: "RealESRGAN.mlpackage", compute: "ane" }),
  },
];

const RECOLOR_PRESET_TILES: { name: string; to: string }[] = [
  { name: "Cobalt", to: "#1d4ed8" },
  { name: "Emerald", to: "#16a34a" },
  { name: "Amber", to: "#d97706" },
  { name: "Violet", to: "#7c3aed" },
  { name: "Teal", to: "#0d9488" },
  { name: "Noir", to: "#161614" },
];

const BUILTIN_RECIPES: SavedRecipePreset[] = [
  {
    id: "preset-rebrand",
    name: "Rebrand SVG & Lottie",
    description: "Strip hidden draft layers, swap signal red to brand cobalt, and compact output.",
    builtin: true,
    targetFormat: "svg",
    quality: 90,
    ops: [
      { op: "strip-layers", target: { mode: "hidden" } },
      { op: "recolor", from: "#ff0000", to: "#1d4ed8", tolerance: 0.28 },
      { op: "optimize" },
    ],
  },
  {
    id: "preset-psd-webp",
    name: "Clean PSD → WebP",
    description: "Flatten hidden layers, trim borders, resize to 1200px wide, and export WebP.",
    builtin: true,
    targetFormat: "webp",
    quality: 86,
    ops: [
      { op: "strip-layers", target: { mode: "hidden" } },
      { op: "trim", tolerance: 0 },
      { op: "resize", width: 1200, height: null, mode: "fit" },
    ],
  },
  {
    id: "preset-favicon",
    name: "App Icon (ICO / ICNS)",
    description: "Remove background, trim padding, fit to 256×256, and package icon container.",
    builtin: true,
    targetFormat: "icns",
    quality: 95,
    ops: [
      { op: "remove-bg", tolerance: 0.16, feather: 0.06, background: null },
      { op: "trim", tolerance: 0 },
      { op: "resize", width: 256, height: 256, mode: "fit" },
    ],
  },
  {
    id: "preset-glb-obj",
    name: "Optimize 3D GLB → OBJ",
    description: "Detach helper rigs, strip idle clips, scale 0.5×, and export Wavefront OBJ.",
    builtin: true,
    targetFormat: "obj",
    quality: 85,
    ops: [
      { op: "strip-layers", target: { mode: "matching", pattern: "*Helper*" } },
      { op: "strip-animations" },
      { op: "scale-3d", factor: 0.5 },
      { op: "strip-metadata" },
    ],
  },
  {
    id: "pack-app-icons",
    name: "App Store & macOS Icon Kit",
    description: "Cut out background, trim & square-pad to 1024px, then fan out .icns + .ico + @2x PNG.",
    builtin: true,
    targetFormat: "icns",
    quality: 95,
    ops: [
      { op: "remove-bg", tolerance: 0.16, feather: 0.06, background: null },
      { op: "trim", tolerance: 0 },
      { op: "pad", width: 1024, height: 1024, background: null, margin: 48 },
    ],
    fanout: [
      { id: "pack-ico", label: "Favicon ICO", format: "ico", suffix: "-favicon", width: 256, quality: 95 },
      { id: "pack-png2x", label: "App Icon PNG", format: "png", suffix: "@2x", width: 1024, quality: 95 },
    ],
  },
  {
    id: "pack-design-dark",
    name: "Design System Dark Mode Pack",
    description: "Strip hidden draft layers, atomically swap Light -> Dark tokens, and export SVG + @2x PNG.",
    builtin: true,
    targetFormat: "svg",
    quality: 92,
    ops: [
      { op: "strip-layers", target: { mode: "hidden" } },
      {
        op: "recolor-map",
        pairs: [
          { from: "#ff0000", to: "#38bdf8" },
          { from: "#111827", to: "#f8fafc" },
        ],
        tolerance: 0.3,
      },
      { op: "optimize" },
    ],
    fanout: [
      { id: "pack-dark-png", label: "Retina PNG", format: "png", suffix: "-dark@2x", width: 1024, quality: 95 },
    ],
  },
  {
    id: "pack-3d-game-ucx",
    name: "3D Game PBR + UCX Pack",
    description: "Clean helper rigs, ground Y=0, Hullyeah 50% QEM + UV + UCX hulls -> GLB + USDA + Clay PNG.",
    builtin: true,
    targetFormat: "glb",
    quality: 90,
    ops: [
      { op: "strip-layers", target: { mode: "matching", pattern: "*Helper*" } },
      { op: "strip-animations" },
      { op: "center-3d", ground_y: true, normalize_unit: true },
      { op: "decimate-3d", ratio: 0.5, max_texture_size: 1024, repair: true, uv_pack: true, convex_hulls: true },
    ],
    fanout: [
      { id: "pack-usda", label: "OpenUSD Scene", format: "usda", suffix: "-game", quality: 90 },
      { id: "pack-clay", label: "4-View Clay", format: "png", suffix: "-turntable", width: 1024, quality: 92 },
    ],
  },
  {
    id: "pack-social-launch",
    name: "Social & OG Launch Kit",
    description: "Kodak 2383 film LUT, 1:1 saliency smart-crop under 150 KB WebP + 1200px OG JPEG.",
    builtin: true,
    targetFormat: "webp",
    quality: 88,
    ops: [
      { op: "lut-3d", preset: "kodak-2383", cube_data: null, intensity: 0.85 },
      { op: "aspect-frame", ratio_w: 1, ratio_h: 1, width: 1024, mode: "smart-crop", background: null },
      { op: "target-size", max_kb: 150, min_quality: 35 },
    ],
    fanout: [
      { id: "pack-og-jpg", label: "OG Card JPEG", format: "jpeg", suffix: "-og", width: 1200, quality: 86 },
    ],
  },
  {
    id: "preset-raw-avif-privacy",
    name: "RAW → Web AVIF (Strip GPS)",
    description: "Auto-orient from EXIF, linear-light RAW develop, strip GPS while preserving camera rights, export AVIF + JXL.",
    builtin: true,
    targetFormat: "avif",
    quality: 86,
    ops: [
      { op: "auto-orient" },
      {
        op: "raw-develop",
        exposure_ev: 0.3,
        temperature: 0.12,
        tint: 0.0,
        highlights: -0.2,
        shadows: 0.25,
        vibrance: 0.2,
      },
      { op: "strip-gps" },
    ],
    fanout: [
      { id: "pack-jxl", label: "Archive JXL", format: "jxl", suffix: "-archive", quality: 92 },
    ],
  },
  {
    id: "preset-print-cmyk-pdf",
    name: "300 DPI CMYK Print Prep PDF",
    description: "FOGRA39/SWOP CMYK soft-proof, 300% TAC ink limit, 3mm bleed + crop marks -> /DeviceCMYK PDF + CMYK TIFF.",
    builtin: true,
    targetFormat: "pdf",
    quality: 95,
    ops: [
      { op: "auto-orient" },
      {
        op: "print-prep",
        dpi: 300,
        bleed_mm: 3.0,
        crop_marks: true,
        cmyk_softproof: true,
        ink_limit_pct: 300,
      },
    ],
    fanout: [
      { id: "pack-cmyk-tiff", label: "CMYK Press TIFF", format: "tiff", suffix: "-cmyk", quality: 100 },
    ],
  },
  {
    id: "preset-doc-publish-pdf-epub",
    name: "Publish Handbook (PDF + EPUB)",
    description: "Strip author privacy metadata, stamp draft watermark, and fan out multi-page PDF + EPUB 3.0 + DOCX.",
    builtin: true,
    targetFormat: "pdf",
    quality: 90,
    ops: [
      { op: "doc-strip-metadata" },
      { op: "doc-watermark", text: "DRAFT", opacity: 0.2, angle_deg: 38, color: "#64748b" },
    ],
    fanout: [
      { id: "pack-epub", label: "EPUB 3.0 Book", format: "epub", suffix: "-book", quality: 90 },
      { id: "pack-docx", label: "Word DOCX", format: "docx", suffix: "-doc", quality: 90 },
    ],
  },
  {
    id: "preset-data-clean-xlsx-sql",
    name: "Clean & Mask Data (XLSX + SQL)",
    description: "Deduplicate rows, redact PII (emails/phones/IPs/tokens), and fan out clean Excel XLSX + SQL + JSONL.",
    builtin: true,
    targetFormat: "xlsx",
    quality: 90,
    ops: [
      { op: "data-dedupe", columns: null },
      { op: "data-mask-pii", columns: null },
    ],
    fanout: [
      { id: "pack-sql", label: "SQL Script", format: "sql", suffix: "-clean", quality: 90 },
      { id: "pack-jsonl", label: "JSONL Feed", format: "jsonl", suffix: "-clean", quality: 90 },
    ],
  },
  {
    id: "preset-loc-ship-mobile",
    name: "Ship Mobile Locales (iOS + Android + Flutter)",
    description: "Sort keys, fill missing translations, normalize placeholders, and export Android XML + Flutter ARB + XLSX translator sheet.",
    builtin: true,
    targetFormat: "android-xml",
    quality: 90,
    ops: [
      { op: "loc-dedupe-keys" },
      { op: "loc-fill-missing", fallback: null },
      { op: "loc-normalize-placeholders", style: "printf" },
      { op: "loc-sort-keys", descending: false },
    ],
    fanout: [
      { id: "pack-arb", label: "Flutter ARB", format: "arb", suffix: "-flutter", quality: 90 },
      { id: "pack-xlsx", label: "Translator XLSX", format: "xlsx", suffix: "-l10n", quality: 90 },
    ],
  },
  {
    id: "preset-geo-web-map",
    name: "Web Map Pack (TopoJSON + KML + SVG)",
    description: "Rewind polygon rings, simplify to 20m, round to 5 decimals, and fan out TopoJSON + Google Earth KML + SVG map.",
    builtin: true,
    targetFormat: "topojson",
    quality: 90,
    ops: [
      { op: "geo-rewind" },
      { op: "geo-simplify", tolerance_m: 20 },
      { op: "geo-round-precision", decimals: 5 },
    ],
    fanout: [
      { id: "pack-kml", label: "Google Earth KML", format: "kml", suffix: "-earth", quality: 90 },
      { id: "pack-svg", label: "Cartographic SVG", format: "svg", suffix: "-map", quality: 90 },
    ],
  },
  {
    id: "preset-bio-fastq-qc",
    name: "FASTQ QC & FASTA Pack",
    description: "Trim Phred < Q20 ends, filter mean Q >= 25 and length >= 25 bp, and fan out clean FASTA + QC SVG figure.",
    builtin: true,
    targetFormat: "fastq",
    quality: 90,
    ops: [
      { op: "bio-trim-quality", min_phred: 20 },
      { op: "bio-filter-quality", min_qual: 25 },
      { op: "bio-filter-length", min_len: 25, max_len: null },
    ],
    fanout: [
      { id: "pack-fasta", label: "Clean FASTA", format: "fasta", suffix: "-clean", quality: 90 },
      { id: "pack-bio-svg", label: "QC Profile SVG", format: "svg", suffix: "-qc", quality: 90 },
    ],
  },
  {
    id: "preset-bio-pdb-clean",
    name: "Protein Docking Prep (mmCIF + STL + SVG)",
    description: "Strip solvent water (HOH) / HETATM ligands, center atomic centroid at (0,0,0), and fan out mmCIF + 3D STL + CPK SVG.",
    builtin: true,
    targetFormat: "mmcif",
    quality: 90,
    ops: [
      { op: "bio-strip-hetatm" },
      { op: "bio-center-molecule" },
    ],
    fanout: [
      { id: "pack-pdb-stl", label: "3D Printable STL", format: "stl", suffix: "-3d", quality: 90 },
      { id: "pack-pdb-svg", label: "CPK Diagram SVG", format: "svg", suffix: "-cpk", quality: 90 },
    ],
  },
];

const SAVED_RECIPES_KEY = "export2.savedRecipes";

function loadSavedRecipes(): SavedRecipePreset[] {
  try {
    const raw = window.localStorage.getItem(SAVED_RECIPES_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    return Array.isArray(parsed) ? (parsed as SavedRecipePreset[]) : [];
  } catch {
    return [];
  }
}

const MCP_CONFIG_SNIPPET = JSON.stringify(
  {
    mcpServers: {
      export2: {
        command: "export2",
        args: ["mcp"],
      },
    },
  },
  null,
  2,
);

const QUICK_OPS_BY_KIND: Record<MediaKind, Operation["op"][]> = {
  vector: ["strip-layers", "recolor", "duotone", "optimize"],
  design: ["strip-layers", "remove-bg", "adjust-color", "aspect-frame"],
  raster: ["raw-develop", "print-prep", "tonemap", "dither"],
  animation: ["strip-layers", "recolor", "duotone", "optimize"],
  model3d: ["decimate-3d", "recolor", "center-3d", "scale-3d"],
  font: ["recolor", "invert", "grayscale", "scale-3d"],
  audio: ["audio-normalize", "audio-fade", "audio-speed", "audio-reverse"],
  palette: ["recolor", "invert", "grayscale", "optimize"],
  video: ["video-preset", "video-contact-sheet", "video-autocrop", "video-faststart"],
  subtitle: ["sub-clean", "sub-wrap", "sub-shift", "sub-style"],
  document: ["doc-watermark", "doc-page-range", "doc-compress-images", "doc-strip-metadata"],
  data: ["data-mask-pii", "data-dedupe", "data-sort", "data-filter"],
  localization: ["loc-redact-secrets", "loc-fill-missing", "loc-normalize-placeholders", "loc-sort-keys"],
  geo: ["geo-simplify", "geo-round-precision", "geo-rewind", "geo-strip-properties"],
  bio: ["bio-reverse-complement", "bio-trim-quality", "bio-strip-hetatm", "bio-center-molecule"],
  cad: ["cad-normalize-origin", "cad-optimize-toolpath", "cad-panelize", "cad-offset"],
  music: ["music-transpose", "music-tempo", "music-quantize", "music-humanize"],
  archive: ["archive-filter", "archive-normalize", "archive-dedupe", "archive-manifest"],
  web: ["web-redact-pii", "web-strip-headers", "web-dedupe", "web-strip-html"],
  log: ["log-redact-pii", "log-filter", "log-dedupe", "log-sort"],
  security: ["sec-strip-private-keys", "sec-filter-expired", "sec-redact-claims", "sec-normalize"],
  network: ["net-anonymize-ip", "net-strip-payload", "net-dedupe", "net-sort"],
  devops: ["devops-pin-versions", "devops-redact-secrets", "devops-harden", "devops-sort"],
  finance: ["fin-redact-pii", "fin-reconcile", "fin-categorize", "fin-dedupe"],
  academic: ["acad-dedupe", "acad-normalize", "acad-strip-drafts", "acad-redact-authors"],
  ml: ["ml-redact-pii", "ml-dedupe", "ml-convert-chat-schema", "ml-quantize-estimate"],
  med: ["med-deidentify-hipaa", "med-normalize-units", "med-filter-observations", "med-strip-notes"],
  game: ["game-strip-hidden-layers", "game-scale-voxels", "game-prune-unused", "game-normalize-pbr"],
  telemetry: ["telem-strip-errors", "telem-anonymize-gps", "telem-audit-robot", "telem-normalize-units"],
};

const FANOUT_PRESETS: Omit<FanoutBranch, "id">[] = [
  { label: "@2x WebP", format: "webp", suffix: "@2x", width: 1024, quality: 86 },
  { label: "512px Thumb", format: "png", suffix: "-thumb", width: 512 },
  { label: "Favicon ICO", format: "ico", suffix: "-favicon", width: 256 },
  { label: "macOS ICNS", format: "icns", suffix: "-app", width: 512 },
  { label: "Traced SVG", format: "svg", suffix: "-vector" },
];

const DEFAULT_WHEN_TRIGGERS: WhenTriggers = {
  hasHiddenLayers: false,
  minWidth: null,
  hasAnimations: false,
  containsColor: null,
};

function opLabel(kind: Operation["op"]): string {
  return OP_CATALOG.find((c) => c.key === kind)?.label ?? kind;
}

function OpIcon({ kind }: { kind: Operation["op"] }) {
  switch (kind) {
    case "strip-layers":
      return <LayersIcon size={14} />;
    case "flatten":
      return <FlattenIcon size={14} />;
    case "recolor":
    case "recolor-map":
      return <ColorWheelsIcon size={14} />;
    case "grayscale":
    case "invert":
    case "adjust-color":
    case "duotone":
    case "lut-3d":
    case "tonemap":
    case "normal-map":
    case "channel-pack":
    case "dither":
    case "halftone":
      return <SwatchIcon size={14} />;
    case "resize":
    case "pad":
    case "aspect-frame":
      return <ResizeIcon size={14} />;
    case "trim":
      return <TrimIcon size={14} />;
    case "scale-3d":
    case "center-3d":
    case "decimate-3d":
      return <CubeIcon size={14} />;
    case "strip-animations":
      return <FilmIcon size={14} />;
    default:
      return <SparklesIcon size={14} />;
  }
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function readFileAsBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const result = String(reader.result ?? "");
      const idx = result.indexOf(",");
      resolve(idx >= 0 ? result.slice(idx + 1) : result);
    };
    reader.onerror = () => reject(new Error(`Failed to read ${file.name}`));
    reader.readAsDataURL(file);
  });
}

function makeStep(op: Operation): PipelineStep {
  return {
    id: `${op.op}-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    enabled: true,
    op,
  };
}

export function App() {
  const sampleAssets = useMemo(() => getSampleAssets(), []);
  const toast = useToastQueue();
  const [theme, setTheme] = useState<"light" | "dark">("light");
  const [iconVariant, setIconVariant] = useState<StudioIconVariant>("rounded");
  const [view, setView] = useState<ActiveView>("workbench");
  const [instantTab, setInstantTab] = useState(false);
  const [previewLayout, setPreviewLayout] = useState<PreviewLayout>("split");
  const [backdrop, setBackdrop] = useState<CanvasBackdrop>("checker");
  const [assets, setAssets] = useState<QueuedAsset[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [rules, setRules] = useState<WorkbenchRule[]>([
    {
      id: "rule-1",
      name: "Rule 1",
      formats: [],
      when: DEFAULT_WHEN_TRIGGERS,
      steps: [
        { id: "init-1", enabled: true, op: { op: "strip-layers", target: { mode: "hidden" } } },
        { id: "init-2", enabled: true, op: { op: "recolor", from: "#ff0000", to: "#1d4ed8", tolerance: 0.28 } },
      ],
      targetFormat: null,
      quality: 88,
      fanout: [],
    },
  ]);
  const [activeRuleId, setActiveRuleId] = useState<string>("rule-1");

  const activeRule = useMemo(
    () => rules.find((r) => r.id === activeRuleId) ?? rules[0],
    [rules, activeRuleId],
  );

  const patchActiveRule = useCallback(
    (updater: (rule: WorkbenchRule) => WorkbenchRule) => {
      setRules((prev) =>
        prev.map((r) => (r.id === activeRule.id ? updater(r) : r)),
      );
    },
    [activeRule.id],
  );

  const steps = activeRule.steps;
  const targetFormat = activeRule.targetFormat;
  const quality = activeRule.quality;
  const whenTriggers = activeRule.when;
  const fanoutBranches = activeRule.fanout;

  const setSteps = useCallback(
    (next: PipelineStep[] | ((prev: PipelineStep[]) => PipelineStep[])) => {
      patchActiveRule((r) => ({
        ...r,
        steps: typeof next === "function" ? next(r.steps) : next,
      }));
    },
    [patchActiveRule],
  );
  const setTargetFormat = useCallback(
    (fmt: Format | null) => patchActiveRule((r) => ({ ...r, targetFormat: fmt })),
    [patchActiveRule],
  );
  const setQuality = useCallback(
    (q: number) => patchActiveRule((r) => ({ ...r, quality: q })),
    [patchActiveRule],
  );
  const setWhenTriggers = useCallback(
    (next: WhenTriggers | ((prev: WhenTriggers) => WhenTriggers)) => {
      patchActiveRule((r) => ({
        ...r,
        when: typeof next === "function" ? next(r.when) : next,
      }));
    },
    [patchActiveRule],
  );
  const setFanoutBranches = useCallback(
    (next: FanoutBranch[] | ((prev: FanoutBranch[]) => FanoutBranch[])) => {
      patchActiveRule((r) => ({
        ...r,
        fanout: typeof next === "function" ? next(r.fanout) : next,
      }));
    },
    [patchActiveRule],
  );

  const addNewRule = () => {
    const idx = rules.length + 1;
    const id = `rule-${Date.now()}`;
    const created: WorkbenchRule = {
      id,
      name: `Rule ${idx}`,
      formats: selected ? [selected.inspection.format] : [],
      when: DEFAULT_WHEN_TRIGGERS,
      steps: [],
      targetFormat: null,
      quality: 88,
      fanout: [],
    };
    setRules((prev) => [...prev, created]);
    setActiveRuleId(id);
    toast.push(`Added ${created.name} to IFTTT Recipe`, { tone: "ok" });
  };

  const deleteActiveRule = () => {
    if (rules.length <= 1) return;
    const remaining = rules.filter((r) => r.id !== activeRule.id);
    setRules(remaining);
    setActiveRuleId(remaining[0].id);
    toast.push(`Removed ${activeRule.name}`);
  };

  const [undoStack, setUndoStack] = useState<PipelineStep[][]>([]);
  const [pickingColor, setPickingColor] = useState<{
    stepId: string;
    field: "from" | "to";
  } | null>(null);
  const [preview, setPreview] = useState<PreviewResponse | null>(null);
  const [diffMode, setDiffMode] = useState<"pipeline" | "two-files">("pipeline");
  const [diffFileAId, setDiffFileAId] = useState<string>("");
  const [diffFileBId, setDiffFileBId] = useState<string>("");
  const [diffResult, setDiffResult] = useState<DiffResponse | null>(null);
  const [diffBusy, setDiffBusy] = useState(false);
  const [busy, setBusy] = useState(false);
  const [batchBusy, setBatchBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [savedRecipes, setSavedRecipes] = useState<SavedRecipePreset[]>(() => loadSavedRecipes());
  const [newRecipeName, setNewRecipeName] = useState("");
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [matrixOpen, setMatrixOpen] = useState(false);
  const [batchMatrixOpen, setBatchMatrixOpen] = useState(false);
  const [recipeVars, setRecipeVars] = useState<{ key: string; value: string }[]>([
    { key: "brand", value: "#2563eb" },
    { key: "width", value: "1024" },
  ]);
  const [automationOpen, setAutomationOpen] = useState(false);
  const [formatQuery, setFormatQuery] = useState("");
  const [pipelineView, setPipelineView] = useState<"list" | "graph">("list");
  const [soloStepIndex, setSoloStepIndex] = useState<number | null>(null);
  const [exportHistory, setExportHistory] = useState<ExportHistoryEntry[]>([]);

  const [watchDir, setWatchDir] = useState<string>("");
  const [outputDir, setOutputDir] = useState<string>("");
  const [watchMeta, setWatchMeta] = useState<{
    source: "manual" | "tauri" | "fs-access" | "webkitdirectory";
    fileCount?: number;
    handle?: FileSystemDirectoryHandle;
  }>({ source: "manual" });
  const [outputMeta, setOutputMeta] = useState<{
    source: "manual" | "tauri" | "fs-access" | "webkitdirectory";
    handle?: FileSystemDirectoryHandle;
  }>({ source: "manual" });
  const [watchStatus, setWatchStatus] = useState<WatchStatus>({
    running: false,
    watchDir: null,
    outputDir: null,
  });
  const [watchLog, setWatchLog] = useState<WatchLogEntry[]>([]);
  const [watchBindings, setWatchBindings] = useState<WatchRuleBinding[]>([]);
  const seenBrowserFilesRef = useRef<Map<string, number>>(new Map());
  const hydratedHashRef = useRef(false);

  const fileInputRef = useRef<HTMLInputElement>(null);

  const activeOps = useMemo(
    () => steps.filter((s) => s.enabled).map((s) => s.op),
    [steps],
  );

  // Reset solo step inspection whenever rule switches or step list shrinks past solo index
  useEffect(() => {
    setSoloStepIndex((cur) => (cur !== null && cur >= steps.length ? null : cur));
  }, [steps.length, activeRuleId]);

  const previewOps = useMemo(() => {
    const slice = soloStepIndex !== null ? steps.slice(0, soloStepIndex + 1) : steps;
    return slice.filter((s) => s.enabled).map((s) => s.op);
  }, [steps, soloStepIndex]);

  const scale3dFactor = useMemo(() => {
    let f = 1;
    for (const op of activeOps) {
      if (op.op === "scale-3d") f *= op.factor;
    }
    return f;
  }, [activeOps]);

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", theme);
  }, [theme]);

  // Hydrate shared recipe from URL hash (#recipe=<base64url>) on mount
  useEffect(() => {
    if (hydratedHashRef.current) return;
    const decoded = decodeRecipeShareHash(window.location.hash);
    if (!decoded) return;
    hydratedHashRef.current = true;
    setSteps(decoded.ops.map((op) => makeStep(op)));
    if (decoded.targetFormat) setTargetFormat(decoded.targetFormat);
    if (typeof decoded.quality === "number") setQuality(decoded.quality);
    if (decoded.when) setWhenTriggers({ ...DEFAULT_WHEN_TRIGGERS, ...decoded.when });
    if (Array.isArray(decoded.fanout)) setFanoutBranches(decoded.fanout);
    toast.push(`Loaded shared recipe (${decoded.ops.length} ops) from URL`, { tone: "ok" });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!pickingColor) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setPickingColor(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [pickingColor]);

  // Keyboard shortcuts: Cmd/Ctrl+K (command palette), Cmd/Ctrl+1..6 (instant switch) & Cmd/Ctrl+Z (undo)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey)) return;
      if (e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((open) => !open);
        return;
      }
      const map: Record<string, ActiveView> = {
        "1": "workbench",
        "2": "combine",
        "3": "audit",
        "4": "watch",
        "5": "recipe",
        "6": "design-system",
      };
      if (map[e.key]) {
        e.preventDefault();
        setInstantTab(true);
        setView(map[e.key]);
      } else if (e.key.toLowerCase() === "z" && !e.shiftKey) {
        const tag = (e.target as HTMLElement | null)?.tagName;
        if (tag === "INPUT" || tag === "TEXTAREA") return;
        if (undoStack.length > 0) {
          e.preventDefault();
          const prev = undoStack[undoStack.length - 1];
          setUndoStack((s) => s.slice(0, -1));
          setSteps(prev);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [undoStack]);

  useEffect(() => {
    let cleanup = () => {};
    void subscribeWatchEvents((entry) => {
      setWatchLog((prev) => [entry, ...prev].slice(0, 100));
    }).then((unlisten) => {
      cleanup = unlisten;
    });
    return () => cleanup();
  }, []);

  const selected = useMemo(
    () => assets.find((a) => a.id === selectedId) ?? null,
    [assets, selectedId],
  );

  const effectiveTarget: Format = useMemo(() => {
    if (!selected) return "png";
    const valid = selected.inspection.export_targets;
    if (targetFormat && valid.includes(targetFormat)) return targetFormat;
    return valid[0] ?? selected.inspection.format;
  }, [selected, targetFormat]);

  // Live browser directory polling when watching via File System Access API
  useEffect(() => {
    if (isTauriRuntime() || !watchStatus.running || !watchMeta.handle) return;
    let cancelled = false;
    const inputHandle = watchMeta.handle;
    const outHandle = outputMeta.handle;
    const supportedRx = /\.(png|jpe?g|webp|gif|psd|svg|json|glb|gltf)$/i;

    const scanOnce = async () => {
      try {
        const iter = (
          inputHandle as unknown as {
            values: () => AsyncIterable<FileSystemHandle>;
          }
        ).values();
        for await (const entry of iter) {
          if (cancelled) return;
          if (entry.kind !== "file" || !supportedRx.test(entry.name)) continue;
          const file = await (entry as FileSystemFileHandle).getFile();
          const prevMtime = seenBrowserFilesRef.current.get(file.name);
          if (prevMtime === file.lastModified) continue;
          seenBrowserFilesRef.current.set(file.name, file.lastModified);

          try {
            const b64 = await readFileAsBase64(file);
            const res = await previewPipeline({
              bytesBase64: b64,
              fileName: file.name,
              ops: activeOps,
              targetFormat: effectiveTarget,
              quality,
            });
            let writtenName: string | null = null;
            if (outHandle && (res.afterDataUrl || res.afterTextSnippet)) {
              const stem = file.name.replace(/\.[^.]+$/, "");
              const ext =
                res.outputFormat === "jpeg"
                  ? "jpg"
                  : res.outputFormat === "lottie"
                    ? "json"
                    : res.outputFormat;
              writtenName = `${stem}.${ext}`;
              const outFile = await outHandle.getFileHandle(writtenName, {
                create: true,
              });
              const writable = await outFile.createWritable();
              if (res.afterDataUrl) {
                const blob = await (await fetch(res.afterDataUrl)).blob();
                await writable.write(blob);
              } else if (res.afterTextSnippet) {
                await writable.write(res.afterTextSnippet);
              }
              await writable.close();
            }
            if (!cancelled) {
              setWatchLog((prev) =>
                [
                  {
                    id: `${file.name}-${Date.now()}`,
                    timestamp: new Date().toLocaleTimeString(),
                    status: "ok" as const,
                    input: file.name,
                    output: writtenName,
                    detail: writtenName
                      ? `Exported ${res.outputFormat.toUpperCase()} (${formatBytes(res.after.byte_size)}) to ${outputDir}`
                      : `Processed ${res.outputFormat.toUpperCase()} (${formatBytes(res.after.byte_size)})`,
                    elapsedMs: res.elapsedMs,
                  },
                  ...prev,
                ].slice(0, 100),
              );
            }
          } catch (err) {
            if (!cancelled) {
              setWatchLog((prev) =>
                [
                  {
                    id: `${file.name}-${Date.now()}`,
                    timestamp: new Date().toLocaleTimeString(),
                    status: "error" as const,
                    input: file.name,
                    output: null,
                    detail: err instanceof Error ? err.message : String(err),
                    elapsedMs: null,
                  },
                  ...prev,
                ].slice(0, 100),
              );
            }
          }
        }
      } catch {
        // Ignore transient directory read errors
      }
    };

    void scanOnce();
    const timer = window.setInterval(() => void scanOnce(), 1800);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [watchStatus.running, watchMeta.handle, outputMeta.handle, outputDir, activeOps, effectiveTarget, quality]);

  useEffect(() => {
    if (!selected) {
      setPreview(null);
      return;
    }
    let cancelled = false;
    setBusy(true);
    setError(null);

    void previewPipeline({
      bytesBase64: selected.bytesBase64,
      filePath: selected.filePath,
      fileName: selected.name,
      ops: previewOps,
      targetFormat: effectiveTarget,
      quality,
    })
      .then((res) => {
        if (!cancelled) {
          setPreview(res);
          setBusy(false);
        }
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : String(err));
          setBusy(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [selected, previewOps, effectiveTarget, quality]);

  useEffect(() => {
    if (previewLayout !== "diff") return;
    let beforeB64: string | undefined;
    let afterB64: string | undefined;
    let beforeName: string | undefined;
    let afterName: string | undefined;

    if (diffMode === "two-files") {
      const fileA = assets.find((a) => a.id === diffFileAId) ?? selected ?? assets[0];
      const fileB =
        assets.find((a) => a.id === diffFileBId) ??
        assets.find((a) => a.id !== fileA?.id) ??
        fileA;
      beforeB64 = fileA?.bytesBase64;
      afterB64 = fileB?.bytesBase64;
      beforeName = fileA?.name;
      afterName = fileB?.name;
    } else {
      beforeB64 = selected?.bytesBase64;
      afterB64 = preview?.outputBase64 ?? undefined;
      beforeName = selected?.name;
      afterName = preview
        ? `${(selected?.name ?? "out").replace(/\.[^.]+$/, "")}.${preview.outputFormat}`
        : undefined;
    }

    if (!beforeB64 || !afterB64) return;
    let cancelled = false;
    setDiffBusy(true);
    void diffAssets({
      beforeBase64: beforeB64,
      afterBase64: afterB64,
      beforeName,
      afterName,
    })
      .then((res) => {
        if (!cancelled) {
          setDiffResult(res);
          setDiffBusy(false);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setDiffResult(null);
          setDiffBusy(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [previewLayout, diffMode, diffFileAId, diffFileBId, assets, selected, preview]);

  const handleApplyFixedAssets = useCallback(
    async (updates: { name: string; fixedBase64: string }[]) => {
      const updatedMap = new Map<string, { bytesBase64: string; inspection: QueuedAsset["inspection"]; previewDataUrl: string | null }>();
      for (const u of updates) {
        try {
          const inspected = await inspectAsset({ bytesBase64: u.fixedBase64, fileName: u.name });
          updatedMap.set(u.name, {
            bytesBase64: u.fixedBase64,
            inspection: inspected.inspection,
            previewDataUrl: inspected.previewDataUrl,
          });
        } catch {
          // keep original if re-inspect fails
        }
      }
      if (updatedMap.size > 0) {
        setAssets((prev) =>
          prev.map((a) => {
            const hit = updatedMap.get(a.name);
            return hit ? { ...a, ...hit, lastExportSummary: "Auto-fixed" } : a;
          }),
        );
      }
    },
    [],
  );

  const loadAllSamples = useCallback(async () => {
    setError(null);
    const loaded: QueuedAsset[] = [];
    for (const sample of sampleAssets) {
      if (assets.some((a) => a.name === sample.name)) continue;
      try {
        const inspected = await inspectAsset({
          bytesBase64: sample.bytesBase64,
          fileName: sample.name,
        });
        loaded.push({
          id: `${sample.id}-${Date.now()}-${Math.random().toString(36).slice(2, 5)}`,
          name: sample.name,
          bytesBase64: sample.bytesBase64,
          inspection: inspected.inspection,
          previewDataUrl: inspected.previewDataUrl,
        });
      } catch {
        // skip individual fixture error
      }
    }
    if (loaded.length > 0) {
      setAssets((prev) => [...loaded, ...prev]);
      if (!selectedId) setSelectedId(loaded[0].id);
      toast.push(`Loaded ${loaded.length} built-in fixtures`, { tone: "ok" });
    }
  }, [sampleAssets, assets, selectedId, toast]);

  const commitSteps = (updater: (prev: PipelineStep[]) => PipelineStep[]) => {
    setSteps((prev) => {
      setUndoStack((u) => [...u.slice(-19), prev]);
      return updater(prev);
    });
  };

  const addOp = (op: Operation) => {
    commitSteps((prev) => [...prev, makeStep(op)]);
  };

  const removeStep = (id: string) => {
    const snapshot = steps;
    const target = steps.find((s) => s.id === id);
    commitSteps((prev) => prev.filter((s) => s.id !== id));
    if (target) {
      toast.push(`Removed ${opLabel(target.op.op)}`, {
        actionLabel: "Undo",
        onAction: () => setSteps(snapshot),
      });
    }
  };

  const toggleStep = (id: string) => {
    commitSteps((prev) =>
      prev.map((s) => (s.id === id ? { ...s, enabled: !s.enabled } : s)),
    );
  };

  const moveStep = (index: number, delta: -1 | 1) => {
    const targetIdx = index + delta;
    if (targetIdx < 0 || targetIdx >= steps.length) return;
    commitSteps((prev) => {
      const copy = [...prev];
      const [moved] = copy.splice(index, 1);
      copy.splice(targetIdx, 0, moved);
      return copy;
    });
  };

  const updateStepOp = (id: string, next: Operation) => {
    setSteps((prev) => prev.map((s) => (s.id === id ? { ...s, op: next } : s)));
  };

  const clearSteps = () => {
    if (steps.length === 0) return;
    const snapshot = steps;
    commitSteps(() => []);
    toast.push(`Cleared ${snapshot.length} operations`, {
      actionLabel: "Undo",
      onAction: () => setSteps(snapshot),
    });
  };

  const sampleColorFromBeforeImage = (e: React.MouseEvent<HTMLImageElement>) => {
    if (!pickingColor) return;
    const img = e.currentTarget;
    const rect = img.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0 || img.naturalWidth === 0) return;

    const scale = Math.min(rect.width / img.naturalWidth, rect.height / img.naturalHeight);
    const drawW = img.naturalWidth * scale;
    const drawH = img.naturalHeight * scale;
    const offX = (rect.width - drawW) / 2;
    const offY = (rect.height - drawH) / 2;
    const pxX = Math.floor(((e.clientX - rect.left - offX) / drawW) * img.naturalWidth);
    const pxY = Math.floor(((e.clientY - rect.top - offY) / drawH) * img.naturalHeight);
    if (pxX < 0 || pxY < 0 || pxX >= img.naturalWidth || pxY >= img.naturalHeight) return;

    try {
      const canvas = document.createElement("canvas");
      canvas.width = img.naturalWidth;
      canvas.height = img.naturalHeight;
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      ctx.drawImage(img, 0, 0);
      const data = ctx.getImageData(pxX, pxY, 1, 1).data;
      if (data[3] < 10) {
        toast.push("Transparent pixel: click a colored region");
        return;
      }
      const hex = `#${[data[0], data[1], data[2]]
        .map((v) => v.toString(16).padStart(2, "0"))
        .join("")}`;
      const target = steps.find((s) => s.id === pickingColor.stepId);
      if (target && target.op.op === "recolor") {
        updateStepOp(target.id, {
          ...target.op,
          [pickingColor.field]: hex,
        });
      }
      setPickingColor(null);
      toast.push(`Picked ${hex} from canvas`, { tone: "ok" });
    } catch {
      setPickingColor(null);
    }
  };

  const loadSample = useCallback(async (sample: SampleAsset) => {
    setError(null);
    try {
      const inspected = await inspectAsset({
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
      });
      const item: QueuedAsset = {
        id: `${sample.id}-${Date.now()}`,
        name: sample.name,
        bytesBase64: sample.bytesBase64,
        inspection: inspected.inspection,
        previewDataUrl: inspected.previewDataUrl,
      };
      setAssets((prev) => [item, ...prev]);
      setSelectedId(item.id);
      const validTargets = inspected.inspection.export_targets;
      patchActiveRule((r) => ({
        ...r,
        targetFormat:
          r.targetFormat && validTargets.includes(r.targetFormat)
            ? r.targetFormat
            : (validTargets[0] ?? null),
      }));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  const ingestBrowserFiles = useCallback(async (files: FileList | File[]) => {
    setError(null);
    const added: QueuedAsset[] = [];
    for (const file of Array.from(files)) {
      try {
        const b64 = await readFileAsBase64(file);
        const inspected = await inspectAsset({ bytesBase64: b64, fileName: file.name });
        added.push({
          id: `${file.name}-${Date.now()}-${Math.random()}`,
          name: file.name,
          bytesBase64: b64,
          inspection: inspected.inspection,
          previewDataUrl: inspected.previewDataUrl,
        });
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
    }
    if (added.length > 0) {
      setAssets((prev) => [...added, ...prev]);
      setSelectedId(added[0].id);
      const validTargets = added[0].inspection.export_targets;
      patchActiveRule((r) => ({
        ...r,
        targetFormat:
          r.targetFormat && validTargets.includes(r.targetFormat)
            ? r.targetFormat
            : (validTargets[0] ?? null),
      }));
    }
  }, []);

  const removeAsset = (id: string) => {
    setAssets((prev) => {
      const next = prev.filter((a) => a.id !== id);
      if (selectedId === id) setSelectedId(next[0]?.id ?? null);
      return next;
    });
  };

  const handleAddFilesClick = async () => {
    if (isTauriRuntime()) {
      const paths = await pickFiles();
      if (paths.length === 0) return;
      const added: QueuedAsset[] = [];
      for (const filePath of paths) {
        try {
          const name = filePath.split(/[\\/]/).pop() ?? filePath;
          const inspected = await inspectAsset({ filePath, fileName: name });
          added.push({
            id: `${filePath}-${Date.now()}`,
            name,
            filePath,
            inspection: inspected.inspection,
            previewDataUrl: inspected.previewDataUrl,
          });
        } catch (err) {
          setError(err instanceof Error ? err.message : String(err));
        }
      }
      if (added.length > 0) {
        setAssets((prev) => [...added, ...prev]);
        setSelectedId(added[0].id);
        setTargetFormat(added[0].inspection.export_targets[0] ?? null);
      }
    } else {
      fileInputRef.current?.click();
    }
  };

  const extractOutputBase64 = (res: PreviewResponse): string | null => {
    if (res.outputBase64) return res.outputBase64;
    if (res.afterDataUrl && res.afterDataUrl.includes(";base64,")) {
      return res.afterDataUrl.split(";base64,")[1] ?? null;
    }
    if (res.afterTextSnippet != null) {
      const bytes = new TextEncoder().encode(res.afterTextSnippet);
      let bin = "";
      for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
      return btoa(bin);
    }
    return null;
  };

  const recordHistory = (entry: Omit<ExportHistoryEntry, "id" | "timestamp">) => {
    setExportHistory((prev) =>
      [
        {
          ...entry,
          id: `exp-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
          timestamp: new Date().toLocaleTimeString(),
        },
        ...prev,
      ].slice(0, 20),
    );
  };

  const handleExportSelected = async () => {
    if (!selected) return;
    if (isTauriRuntime() && selected.filePath) {
      const dest = await pickFolder("Select export destination folder");
      if (!dest) return;
      try {
        const res = await exportSingleFile({
          filePath: selected.filePath,
          outputDir: dest,
          ops: activeOps,
          spec: { format: effectiveTarget, quality },
        });
        setAssets((prev) =>
          prev.map((a) =>
            a.id === selected.id
              ? { ...a, lastExportSummary: `${effectiveTarget.toUpperCase()} · ${formatBytes(res.output_bytes)}` }
              : a,
          ),
        );
        toast.push(`Exported ${formatBytes(res.output_bytes)} in ${res.elapsed_ms} ms`, {
          tone: "ok",
        });
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        setError(msg);
        toast.push(msg, { tone: "error" });
      }
      return;
    }

    // Browser mode: single download or structured .zip bundle (with SHA-256 receipt) when fan-out is configured
    const res =
      soloStepIndex === null && preview
        ? preview
        : await previewPipeline({
            bytesBase64: selected.bytesBase64,
            fileName: selected.name,
            ops: activeOps,
            targetFormat: effectiveTarget,
            quality,
          });
    const stem = selected.name.replace(/\.[^.]+$/, "");
    const primaryExt = effectiveTarget === "jpeg" ? "jpg" : effectiveTarget === "lottie" ? "json" : effectiveTarget;

    if (fanoutBranches.length > 0) {
      const bundleItems: { path: string; bytesBase64: string; inputBytes: number; format: string }[] = [];
      const primaryB64 = extractOutputBase64(res);
      if (primaryB64) {
        bundleItems.push({
          path: `${stem}.${primaryExt}`,
          bytesBase64: primaryB64,
          inputBytes: selected.inspection.byte_size,
          format: effectiveTarget,
        });
      }
      for (const branch of fanoutBranches) {
        const branchOps: Operation[] = branch.width
          ? [...activeOps, { op: "resize", width: branch.width, height: null, mode: "fit" }]
          : activeOps;
        const bRes = await previewPipeline({
          bytesBase64: selected.bytesBase64,
          fileName: selected.name,
          ops: branchOps,
          targetFormat: branch.format,
          quality: branch.quality ?? quality,
        });
        const b64 = extractOutputBase64(bRes);
        if (b64) {
          const bExt = branch.format === "jpeg" ? "jpg" : branch.format === "lottie" ? "json" : branch.format;
          bundleItems.push({
            path: `${stem}${branch.suffix}.${bExt}`,
            bytesBase64: b64,
            inputBytes: selected.inspection.byte_size,
            format: branch.format,
          });
        }
      }

      const zipped = await bundleOutputsZip(bundleItems);
      const zipName = `${stem}-bundle`;
      triggerBrowserDownload(zipName, "zip", null, null, zipped.zipBase64);
      recordHistory({
        label: `${selected.name} (${bundleItems.length} outputs + receipt)`,
        kind: "zip",
        fileName: `${zipName}.zip`,
        format: "zip",
        inputBytes: zipped.receipt.total_input_bytes,
        outputBytes: zipped.zipBytes,
        zipBase64: zipped.zipBase64,
        receipt: zipped.receipt,
      });
      setAssets((prev) =>
        prev.map((a) =>
          a.id === selected.id
            ? {
                ...a,
                lastExportSummary: `ZIP (${bundleItems.length} files) · ${formatBytes(zipped.zipBytes)}`,
              }
            : a,
        ),
      );
      toast.push(
        `Packed ${bundleItems.length} fan-out files + SHA-256 receipt into ${zipName}.zip (${formatBytes(zipped.zipBytes)})`,
        { tone: "ok" },
      );
      return;
    }

    triggerBrowserDownload(
      selected.name,
      effectiveTarget,
      res.afterDataUrl,
      res.afterTextSnippet,
      res.outputBase64,
    );
    recordHistory({
      label: `${selected.name} -> ${effectiveTarget.toUpperCase()}`,
      kind: "single",
      fileName: `${stem}.${primaryExt}`,
      format: effectiveTarget,
      inputBytes: res.before.byte_size,
      outputBytes: res.after.byte_size,
      dataUrl: res.afterDataUrl,
      rawBase64: res.outputBase64,
      textSnippet: res.afterTextSnippet,
    });
    setAssets((prev) =>
      prev.map((a) =>
        a.id === selected.id
          ? {
              ...a,
              lastExportSummary: `${effectiveTarget.toUpperCase()} · ${formatBytes(res.after.byte_size)}`,
            }
          : a,
      ),
    );
    toast.push(
      `Downloaded ${stem}.${primaryExt} (${formatBytes(res.after.byte_size)})`,
      { tone: "ok" },
    );
  };

  const handleExportAll = async () => {
    if (assets.length === 0 || batchBusy) return;
    setBatchBusy(true);
    setError(null);
    try {
      if (isTauriRuntime()) {
        const dest = await pickFolder("Select batch export destination folder");
        if (!dest) {
          setBatchBusy(false);
          return;
        }
        const outcomes = await exportBatchFiles({
          items: assets.map((a) => ({
            id: a.id,
            fileName: a.name,
            filePath: a.filePath,
            bytesBase64: a.bytesBase64,
            targetFormat:
              targetFormat && a.inspection.export_targets.includes(targetFormat)
                ? targetFormat
                : a.inspection.export_targets[0] ?? a.inspection.format,
          })),
          outputDir: dest,
          ops: activeOps,
          quality,
        });
        const okCount = outcomes.filter((o) => !o.error).length;
        setAssets((prev) =>
          prev.map((a) => {
            const hit = outcomes.find((o) => o.id === a.id);
            if (!hit) return a;
            return {
              ...a,
              lastExportSummary: hit.error
                ? "Error"
                : `✓ ${formatBytes(hit.outputBytes)}`,
            };
          }),
        );
        toast.push(`Batch exported ${okCount}/${outcomes.length} assets in parallel`, {
          tone: okCount === outcomes.length ? "ok" : "error",
        });
      } else {
        const bundleItems: { path: string; bytesBase64: string; inputBytes: number; format: string }[] = [];
        const results = await Promise.all(
          assets.map(async (asset) => {
            const matched = rules.length > 1 ? matchRuleForAsset(asset, rules) ?? activeRule : activeRule;
            const ruleOps = matched.steps.filter((s) => s.enabled).map((s) => s.op);
            const fmt =
              matched.targetFormat && asset.inspection.export_targets.includes(matched.targetFormat)
                ? matched.targetFormat
                : asset.inspection.export_targets[0] ?? asset.inspection.format;
            const res = await previewPipeline({
              bytesBase64: asset.bytesBase64,
              fileName: asset.name,
              ops: ruleOps,
              targetFormat: fmt,
              quality: matched.quality,
            });
            const stem = asset.name.replace(/\.[^.]+$/, "");
            const ext = fmt === "jpeg" ? "jpg" : fmt === "lottie" ? "json" : fmt;
            const primaryB64 = extractOutputBase64(res);
            if (primaryB64) {
              bundleItems.push({
                path: `${stem}.${ext}`,
                bytesBase64: primaryB64,
                inputBytes: asset.inspection.byte_size,
                format: fmt,
              });
            }
            for (const branch of matched.fanout) {
              const branchOps: Operation[] = branch.width
                ? [...ruleOps, { op: "resize", width: branch.width, height: null, mode: "fit" }]
                : ruleOps;
              const bRes = await previewPipeline({
                bytesBase64: asset.bytesBase64,
                fileName: asset.name,
                ops: branchOps,
                targetFormat: branch.format,
                quality: branch.quality ?? matched.quality,
              });
              const bB64 = extractOutputBase64(bRes);
              if (bB64) {
                const bExt = branch.format === "jpeg" ? "jpg" : branch.format === "lottie" ? "json" : branch.format;
                bundleItems.push({
                  path: `${stem}${branch.suffix}.${bExt}`,
                  bytesBase64: bB64,
                  inputBytes: asset.inspection.byte_size,
                  format: branch.format,
                });
              }
            }
            return { id: asset.id, fmt, bytes: res.after.byte_size, ruleName: matched.name };
          }),
        );

        const zipped = await bundleOutputsZip(bundleItems);
        triggerBrowserDownload("export2-bundle", "zip", null, null, zipped.zipBase64);
        recordHistory({
          label: `Batch ZIP (${zipped.receipt.file_count} files + receipt)`,
          kind: "zip",
          fileName: "export2-bundle.zip",
          format: "zip",
          inputBytes: zipped.receipt.total_input_bytes,
          outputBytes: zipped.zipBytes,
          zipBase64: zipped.zipBase64,
          receipt: zipped.receipt,
        });
        setAssets((prev) =>
          prev.map((a) => {
            const hit = results.find((r) => r.id === a.id);
            return hit
              ? { ...a, lastExportSummary: `✓ ${hit.fmt.toUpperCase()} · ${formatBytes(hit.bytes)}` }
              : a;
          }),
        );
        toast.push(
          `Bundled ${zipped.receipt.file_count} files + SHA-256 receipt into export2-bundle.zip (${formatBytes(zipped.zipBytes)})`,
          { tone: "ok" },
        );
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setError(msg);
      toast.push(msg, { tone: "error" });
    } finally {
      setBatchBusy(false);
    }
  };

  const applyRecipePreset = (preset: SavedRecipePreset) => {
    const prevSnapshot = steps;
    commitSteps(() => preset.ops.map((op) => makeStep(op)));
    if (preset.targetFormat) setTargetFormat(preset.targetFormat);
    setQuality(preset.quality);
    setFanoutBranches(preset.fanout ? preset.fanout.map((b) => ({ ...b })) : []);
    setSoloStepIndex(null);
    setView("workbench");
    toast.push(
      preset.fanout && preset.fanout.length > 0
        ? `Loaded "${preset.name}" (+${preset.fanout.length} fan-out branches)`
        : `Loaded recipe "${preset.name}"`,
      {
        tone: "ok",
        actionLabel: "Undo",
        onAction: () => setSteps(prevSnapshot),
      },
    );
  };

  const applyCompiledIntent = (compiled: CompiledIntent) => {
    const rule = compiled.recipe.rules[0];
    if (!rule) return;
    const prevSnapshot = steps;
    commitSteps(() => rule.ops.map((op) => makeStep(op)));
    if (rule.export.format) setTargetFormat(rule.export.format);
    if (typeof rule.export.quality === "number") setQuality(rule.export.quality);
    setWhenTriggers({
      hasHiddenLayers: Boolean(rule.when.has_hidden_layers),
      minWidth: rule.when.min_width ?? null,
      hasAnimations: Boolean(rule.when.has_animations),
      containsColor: null,
    });
    if (rule.when.formats && rule.when.formats.length > 0) {
      patchActiveRule((r) => ({ ...r, formats: rule.when.formats ?? [] }));
    }
    const mappedFanout: FanoutBranch[] = (rule.exports ?? []).map((target, idx) => {
      const resizeOp = target.ops.find((o) => o.op === "resize");
      const width = resizeOp && resizeOp.op === "resize" ? resizeOp.width ?? null : null;
      const fmt = target.export.format ?? rule.export.format ?? "png";
      return {
        id: `nl-fan-${Date.now()}-${idx}`,
        label: `${fmt.toUpperCase()} branch ${idx + 1}`,
        format: fmt,
        suffix: width ? `-${width}w` : `-v${idx + 1}`,
        width,
        quality: target.export.quality ?? null,
      };
    });
    setFanoutBranches(mappedFanout);
    setSoloStepIndex(null);
    setView("workbench");
    toast.push(`Compiled: ${compiled.summary}`, {
      tone: "ok",
      actionLabel: "Undo",
      onAction: () => setSteps(prevSnapshot),
    });
  };

  const handleSaveCurrentRecipe = () => {
    const trimmed = newRecipeName.trim();
    if (!trimmed) return;
    const created: SavedRecipePreset = {
      id: `user-${Date.now()}`,
      name: trimmed,
      description: `${activeOps.length} ops → ${effectiveTarget.toUpperCase()}`,
      targetFormat: effectiveTarget,
      quality,
      ops: activeOps,
    };
    const next = [created, ...savedRecipes].slice(0, 24);
    setSavedRecipes(next);
    setNewRecipeName("");
    try {
      window.localStorage.setItem(SAVED_RECIPES_KEY, JSON.stringify(next));
    } catch {
      // ignore storage quota
    }
    toast.push(`Saved recipe "${trimmed}"`, { tone: "ok" });
  };

  const handleDeleteSavedRecipe = (id: string) => {
    const next = savedRecipes.filter((r) => r.id !== id);
    setSavedRecipes(next);
    try {
      window.localStorage.setItem(SAVED_RECIPES_KEY, JSON.stringify(next));
    } catch {
      // ignore
    }
    toast.push("Deleted saved recipe");
  };

  const currentRecipe: Recipe = useMemo(() => {
    const src = selected?.inspection.format ?? "svg";
    return {
      name: "Export² Active Pipeline",
      rules: [
        {
          name: `Transform ${src.toUpperCase()} -> ${effectiveTarget.toUpperCase()}`,
          when: { formats: [src] },
          ops: activeOps,
          export: { format: effectiveTarget, quality },
        },
      ],
    };
  }, [selected, effectiveTarget, activeOps, quality]);

  const cliCommand = useMemo(
    () => buildCliCommand(selected?.name ?? "input.svg", activeOps, effectiveTarget, quality),
    [selected, activeOps, effectiveTarget, quality],
  );

  const yamlText = useMemo(() => {
    const base =
      rules.length > 1
        ? buildMultiRuleYaml("Export² Multi-Rule Recipe", rules)
        : buildYamlRecipe(
            "Export² Active Pipeline",
            selected?.inspection.format ?? "svg",
            activeOps,
            effectiveTarget,
            quality,
            whenTriggers,
            fanoutBranches,
          );
    const activeVars = recipeVars.filter((v) => v.key.trim().length > 0);
    if (activeVars.length === 0) return base;
    const varLines = [
      "vars:",
      ...activeVars.map((v) => `  ${v.key.trim()}: "${v.value}"`),
    ].join("\n");
    return base.replace(/^rules:/m, `${varLines}\nrules:`);
  }, [rules, selected, activeOps, effectiveTarget, quality, whenTriggers, fanoutBranches, recipeVars]);

  const shareRecipeUrl = useMemo(() => {
    const hash = encodeRecipeShareHash({
      v: 1,
      ops: activeOps,
      targetFormat: effectiveTarget,
      quality,
      when: whenTriggers,
      fanout: fanoutBranches,
    });
    if (typeof window === "undefined") return hash;
    return `${window.location.origin}${window.location.pathname}${hash}`;
  }, [activeOps, effectiveTarget, quality, whenTriggers, fanoutBranches]);

  const activeWhenCount =
    (whenTriggers.hasHiddenLayers ? 1 : 0) +
    (whenTriggers.minWidth ? 1 : 0) +
    (whenTriggers.hasAnimations ? 1 : 0) +
    (whenTriggers.containsColor ? 1 : 0);

  const copyText = async (key: string, text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedKey(key);
      window.setTimeout(() => {
        setCopiedKey((cur) => (cur === key ? null : cur));
      }, 1500);
    } catch {
      toast.push("Clipboard permission unavailable", { tone: "error" });
    }
  };

  const handlePickWatchFolder = async () => {
    const picked = await pickFolderDetailed("Select folder to watch", "input");
    if (!picked) return;
    setWatchDir(picked.path);
    setWatchMeta({
      source: picked.source,
      fileCount: picked.fileCount,
      handle: picked.handle,
    });
    seenBrowserFilesRef.current.clear();
    if (!outputDir.trim() && picked.source === "tauri") {
      setOutputDir(`${picked.path.replace(/\/+$/, "")}/exported`);
    }
    toast.push(
      picked.fileCount != null
        ? `Selected "${picked.path}" (${picked.fileCount} matching assets)`
        : `Selected "${picked.path}"`,
      { tone: "ok" },
    );
  };

  const handlePickOutputFolder = async () => {
    const picked = await pickFolderDetailed("Select output folder", "output");
    if (!picked) return;
    setOutputDir(picked.path);
    setOutputMeta({
      source: picked.source,
      handle: picked.handle,
    });
    toast.push(`Output folder set to "${picked.path}"`, { tone: "ok" });
  };

  const toggleWatch = async () => {
    setError(null);
    if (watchStatus.running) {
      const next = await stopWatchFolder();
      setWatchStatus(next);
      toast.push("Stopped folder watcher");
      return;
    }
    if (!watchDir.trim() || !outputDir.trim()) {
      setError("Choose both an input folder and an output folder to start.");
      return;
    }
    try {
      seenBrowserFilesRef.current.clear();
      const next = await startWatchFolder({
        recipe: currentRecipe,
        watchDir: watchDir.trim(),
        outputDir: outputDir.trim(),
      });
      setWatchStatus(next);
      toast.push("Watching folder for incoming files", { tone: "ok" });
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const activeAutomationCount =
    (rules.length > 1 ? rules.length : 0) + activeWhenCount + fanoutBranches.length;

  const targetFormatPicker = useMemo(() => {
    const allTargets: Format[] = selected?.inspection.export_targets ?? [
      "png",
      "webp",
      "jpeg",
      "svg",
      "lottie",
      "glb",
    ];
    const popularByKind: Record<MediaKind, Format[]> = {
      raster: ["webp", "png", "exr", "qoi", "ktx2"],
      design: ["png", "webp", "svg", "pdf", "tokens"],
      vector: ["svg", "smil", "tsx", "gcode", "png"],
      animation: ["lottie", "dotlottie", "png", "apng", "webp"],
      model3d: ["glb", "usdz", "dae", "gcode", "obj"],
      font: ["svg", "png", "tsx", "gcode", "usdz"],
      audio: ["svg", "png", "lottie", "wav", "aiff"],
      palette: ["tokens", "css", "gpl", "svg", "png"],
      video: ["mp4", "gif", "png", "avi", "y4m"],
      subtitle: ["vtt", "ass", "srt", "html", "ttml"],
      document: ["pdf", "epub", "docx", "pptx", "markdown"],
      data: ["xlsx", "csv", "jsonl", "sql", "markdown"],
      localization: ["android-xml", "arb", "xcstrings", "xlsx", "env"],
      geo: ["svg", "kml", "gpx", "topojson", "geojson"],
      bio: ["svg", "fasta", "mmcif", "stl", "xlsx"],
      cad: ["svg", "dxf", "gcode", "gerber", "stl"],
      music: ["svg", "wav", "midi", "musicxml", "abc"],
      archive: ["zip", "tar.gz", "tar", "svg", "jsondata"],
      web: ["svg", "markdown", "jsondata", "rss", "mbox"],
      log: ["svg", "logfmt", "otlp", "csv", "jsondata"],
      security: ["svg", "pem", "jwks", "jsondata", "markdown"],
      network: ["svg", "pcapng", "netflow", "zeek", "jsondata"],
      devops: ["svg", "k8s", "compose", "openapi", "markdown"],
      finance: ["svg", "ofx", "beancount", "xlsx", "csv"],
      academic: ["svg", "bib", "csljson", "ttl", "graphml"],
      ml: ["svg", "safetensors", "gguf", "chatjsonl", "modelcard"],
      med: ["svg", "fhirjson", "hl7", "cda", "dicom"],
      game: ["svg", "tmx", "ldtk", "atlas", "mtl"],
      telemetry: ["svg", "mcap", "candump", "urdf", "waypoints"],
    };
    const preferred = popularByKind[selected?.inspection.kind ?? "raster"] ?? popularByKind.raster;
    const primary: Format[] = [];
    for (const f of preferred) {
      if (allTargets.includes(f) && primary.length < 4) primary.push(f);
    }
    for (const f of allTargets) {
      if (!primary.includes(f) && primary.length < 4) primary.push(f);
    }
    if (effectiveTarget && !primary.includes(effectiveTarget) && allTargets.includes(effectiveTarget)) {
      primary[primary.length - 1] = effectiveTarget;
    }
    const overflow = allTargets.filter((f) => !primary.includes(f));
    return { allTargets, primary, overflow };
  }, [selected, effectiveTarget]);

  const byteDeltaPct = useMemo(() => {
    if (!preview || preview.before.byte_size === 0) return null;
    return Math.round(
      ((preview.after.byte_size - preview.before.byte_size) / preview.before.byte_size) * 100,
    );
  }, [preview]);

  const hasVisualCompare = Boolean(
    (preview?.beforeDataUrl || selected?.previewDataUrl) && preview?.afterDataUrl,
  );

  const quickOps = useMemo(() => {
    const kind = selected?.inspection.kind ?? "vector";
    const keys = QUICK_OPS_BY_KIND[kind] ?? QUICK_OPS_BY_KIND.vector;
    return keys
      .map((k) => OP_CATALOG.find((item) => item.key === k))
      .filter((item): item is OpCatalogItem => Boolean(item));
  }, [selected]);

  const handleExplodeSelected = async () => {
    if (!selected?.bytesBase64) return;
    try {
      const exploded = await explodeAssetToZip(selected.bytesBase64, selected.name);
      const stem = selected.name.replace(/\.[^.]+$/, "");
      triggerBrowserDownload(`${stem}-exploded`, "zip", null, null, exploded.zipBase64);
      recordHistory({
        label: `Explode ${selected.name} (${exploded.receipt.file_count} items + receipt)`,
        kind: "zip",
        fileName: `${stem}-exploded.zip`,
        format: "zip",
        inputBytes: exploded.receipt.total_input_bytes,
        outputBytes: exploded.zipBytes,
        zipBase64: exploded.zipBase64,
        receipt: exploded.receipt,
      });
      toast.push(
        `Exploded ${selected.name} into ${exploded.receipt.file_count} files + SHA-256 receipt (${formatBytes(exploded.zipBytes)})`,
        { tone: "ok" },
      );
    } catch (err) {
      toast.push(err instanceof Error ? err.message : String(err), { tone: "error" });
    }
  };

  const handleTryMatrixFormat = async (entry: FormatMatrixEntry) => {
    setView("workbench");
    const sample = sampleAssets.find((s) => s.id === entry.sampleId) ?? sampleAssets[0];
    if (sample) {
      await loadSample(sample);
    }
    if (entry.io !== "Read Only") {
      setTargetFormat(entry.format);
    }
    toast.push(`Loaded ${entry.format.toUpperCase()} (${entry.engine}) in Workbench`, { tone: "ok" });
  };

  const paletteActions: PaletteAction[] = useMemo(() => {
    const viewActions: PaletteAction[] = [
      {
        id: "act-matrix",
        group: "Action",
        label: "Open 45-Format Compatibility Matrix",
        desc: "Browse all Raster, HDR, GPU, Vector, Code, Motion, 3D & Font formats",
        badge: "45",
        onRun: () => setMatrixOpen(true),
      },
      {
        id: "act-workbench",
        group: "Action",
        label: "Go to Workbench",
        desc: "Live preview, visual pipeline & 23-format export",
        badge: "⌘1",
        onRun: () => setView("workbench"),
      },
      {
        id: "act-combine",
        group: "Action",
        label: "Go to Combine & Video Clip Studio",
        desc: "Sprite Atlas, Captioned Contact Sheet, GIF & Video Clip",
        badge: "⌘2",
        onRun: () => setView("combine"),
      },
      {
        id: "act-audit",
        group: "Action",
        label: "Go to Audit & Auto-Fix",
        desc: "Check assets against budgets and auto-repair in WASM",
        badge: "⌘3",
        onRun: () => setView("audit"),
      },
      {
        id: "act-graph",
        group: "Action",
        label: pipelineView === "graph" ? "Switch Pipeline to List View" : "Switch Pipeline to Visual Graph DAG",
        desc: "Toggle interactive node graph and intermediate step solo inspection",
        badge: "DAG",
        onRun: () => {
          setView("workbench");
          setPipelineView((v) => (v === "list" ? "graph" : "list"));
        },
      },
      {
        id: "act-batch-matrix",
        group: "Action",
        label: "Open Live Batch Matrix Dry-Run",
        desc: "Preview every queued asset x branch size, delta, and engine before zipping",
        badge: "MATRIX",
        onRun: () => setBatchMatrixOpen(true),
      },
      {
        id: "act-export-zip",
        group: "Action",
        label: "Export All as ZIP Bundle + SHA-256 Receipt",
        desc: "Pack queued assets & export2-receipt.json into one archive",
        badge: "ZIP",
        onRun: () => void handleExportAll(),
      },
      {
        id: "act-theme",
        group: "Action",
        label: `Switch to ${theme === "light" ? "Dark" : "Light"} Theme`,
        desc: "Toggle Export² studio color mode",
        onRun: () => setTheme((t) => (t === "light" ? "dark" : "light")),
      },
    ];

    const opActions: PaletteAction[] = OP_CATALOG.map((item) => ({
      id: `op-${item.key}`,
      group: "Operation",
      label: `Add ${item.label}`,
      desc: item.desc,
      badge: item.group,
      onRun: () => {
        setView("workbench");
        addOp(item.create());
      },
    }));

    const fixtureActions: PaletteAction[] = sampleAssets.map((s) => ({
      id: `fix-${s.id}`,
      group: "Fixture",
      label: `Load fixture: ${s.name}`,
      desc: `Inspect and queue built-in ${s.label} sample`,
      badge: s.label,
      onRun: () => {
        setView("workbench");
        void loadSample(s);
      },
    }));

    const presetActions: PaletteAction[] = [...savedRecipes, ...BUILTIN_RECIPES].map((p) => ({
      id: `preset-${p.id}`,
      group: "Preset",
      label: p.name,
      desc: p.description,
      badge: p.targetFormat?.toUpperCase() ?? "AUTO",
      onRun: () => applyRecipePreset(p),
    }));

    return [...viewActions, ...presetActions, ...opActions, ...fixtureActions];
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pipelineView, theme, sampleAssets, savedRecipes, assets.length]);

  return (
    <IconVariantProvider variant={iconVariant}>
      <TooltipGroup>
        <div className="shell">
          <header className="topbar">
            <SegmentedControl<ActiveView>
              ariaLabel="Workspace views"
              value={view === "design-system" ? "workbench" : view}
              instant={instantTab}
              onChange={(next, viaKeyboard) => {
                setInstantTab(viaKeyboard);
                setView(next);
              }}
              options={[
                { value: "workbench", label: "Workbench", shortcut: "⌘1", icon: <WorkbenchIcon size={14} animate="hover" /> },
                { value: "combine", label: "Combine", shortcut: "⌘2", icon: <LayersIcon size={14} animate="hover" /> },
                { value: "audit", label: "Audit", shortcut: "⌘3", icon: <SparklesIcon size={14} animate="hover" /> },
                { value: "watch", label: "Watch", shortcut: "⌘4", icon: <FolderWatchIcon size={14} animate="hover" /> },
                { value: "recipe", label: "Recipes", shortcut: "⌘5", icon: <CodeIcon size={14} animate="hover" /> },
              ]}
            />

            <div className="topbar-actions">
              <Button
                size="sm"
                className="cmdk-trigger-btn"
                title="Command Palette & Plain-English Recipe Compiler (⌘K)"
                onClick={() => setPaletteOpen(true)}
                aria-label="Open Command Palette"
              >
                <SparklesIcon size={13} />
                <span>Command</span>
                <kbd className="topbar-kbd">⌘K</kbd>
              </Button>

              <Button
                size="sm"
                variant="ghost"
                title="Browse all 90 supported formats and engines"
                onClick={() => setMatrixOpen(true)}
              >
                <LayersIcon size={13} />
                <span>Formats</span>
                <Badge tone="accent">90</Badge>
              </Button>

              <Popover
                align="end"
                role="dialog"
                ariaLabel="Export history and SHA-256 receipts"
                estimatedWidth={340}
                estimatedHeight={320}
                className="history-popover"
                trigger={({ ref, open, toggle }) => (
                  <Button
                    ref={ref}
                    variant="ghost"
                    size="sm"
                    aria-expanded={open}
                    aria-haspopup="dialog"
                    onClick={toggle}
                  >
                    <span>History</span>
                    {exportHistory.length > 0 && (
                      <Badge tone="accent">{exportHistory.length}</Badge>
                    )}
                  </Button>
                )}
              >
                {({ close }) => (
                  <div className="history-popover-inner">
                    <div className="history-popover-head">
                      <span>Export History &amp; Receipts</span>
                      {exportHistory.length > 0 && (
                        <button
                          type="button"
                          className="watch-suggest-link"
                          onClick={() => setExportHistory([])}
                        >
                          Clear
                        </button>
                      )}
                    </div>
                    {exportHistory.length === 0 ? (
                      <div className="history-empty">
                        No exports yet. Click <strong>Export</strong> or{" "}
                        <strong>ZIP All</strong> in the pipeline footer to create files or a SHA-256 `.zip` bundle.
                      </div>
                    ) : (
                      <div className="history-list">
                        {exportHistory.map((item) => (
                          <div key={item.id} className="history-row">
                            <div className="history-row-top">
                              <span className="history-row-title">{item.label}</span>
                              <span className="mono num" style={{ fontSize: 10.5, color: "var(--e2-ink-muted)" }}>
                                {item.timestamp}
                              </span>
                            </div>
                            <div className="history-row-meta mono num">
                              <span>
                                {formatBytes(item.inputBytes)} -&gt; {formatBytes(item.outputBytes)}
                              </span>
                              <Button
                                size="sm"
                                variant="ghost"
                                onClick={() => {
                                  triggerBrowserDownload(
                                    item.fileName.replace(/\.[^.]+$/, ""),
                                    item.format,
                                    item.dataUrl ?? null,
                                    item.textSnippet ?? null,
                                    item.zipBase64 ?? item.rawBase64 ?? null,
                                  );
                                  toast.push(`Re-downloaded ${item.fileName}`, { tone: "ok" });
                                  close();
                                }}
                              >
                                <ExportIcon size={11} /> Download
                              </Button>
                            </div>
                            {item.receipt && (
                              <div className="history-receipt-list">
                                {item.receipt.files.slice(0, 4).map((rf) => (
                                  <div key={rf.path} className="history-receipt-item mono">
                                    <span>{rf.path}</span>
                                    <span title={rf.sha256}>sha256:{rf.sha256.slice(0, 10)}</span>
                                  </div>
                                ))}
                              </div>
                            )}
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                )}
              </Popover>

              <Tooltip label="UI Kit & Tokens (⌘6)">
                <Button
                  variant={view === "design-system" ? "default" : "ghost"}
                  className="e2-btn--icon-md"
                  onClick={() => setView((v) => (v === "design-system" ? "workbench" : "design-system"))}
                  aria-label="Toggle UI Kit"
                >
                  <UiKitIcon size={15} animate="hover" />
                </Button>
              </Tooltip>

              <Tooltip label={theme === "light" ? "Dark theme" : "Light theme"}>
                <Button
                  variant="ghost"
                  className="e2-btn--icon-md"
                  onClick={() => setTheme((t) => (t === "light" ? "dark" : "light"))}
                  aria-label="Toggle theme"
                >
                  <SunMoonIcon size={15} animate="hover" />
                </Button>
              </Tooltip>
            </div>
          </header>

        <input
          ref={fileInputRef}
          type="file"
          multiple
          accept=".png,.jpg,.jpeg,.webp,.avif,.jxl,.dng,.cr2,.nef,.arw,.gif,.apng,.bmp,.qoi,.ppm,.pam,.hdr,.exr,.pcx,.fits,.fit,.fts,.ff,.pgm,.pbm,.xbm,.xpm,.sgi,.ras,.cur,.heic,.heif,.jp2,.dds,.ktx2,.tif,.tiff,.tga,.ico,.icns,.psd,.svg,.ai,.pdf,.md,.markdown,.docx,.pptx,.epub,.rtf,.json,.lottie,.wav,.aiff,.aif,.au,.snd,.caf,.flac,.mid,.midi,.m4a,.mp3,.ogg,.opus,.mp4,.mov,.mkv,.webm,.avi,.m4v,.3gp,.flv,.ts,.ogv,.y4m,.mjpeg,.m3u8,.srt,.vtt,.ass,.ssa,.sbv,.sub,.lrc,.ttml,.scc,.ase,.gpl,.aco,.cube,.glb,.gltf,.obj,.stl,.ply,.off,.xyz,.pcd,.ttf,.otf,.woff"
          style={{ display: "none" }}
          onChange={(e) => {
            if (e.target.files) {
              void ingestBrowserFiles(e.target.files);
              e.target.value = "";
            }
          }}
        />

        {view === "workbench" && (
          <main className="workbench">
            {/* Left rail */}
            <aside
              className={`rail-left ${dragging ? "is-drag-target" : ""}`}
              onDragOver={(e) => {
                e.preventDefault();
                setDragging(true);
              }}
              onDragLeave={() => setDragging(false)}
              onDrop={(e) => {
                e.preventDefault();
                setDragging(false);
                if (e.dataTransfer.files.length > 0) {
                  void ingestBrowserFiles(e.dataTransfer.files);
                }
              }}
            >
              <div className="panel-header">
                <span>
                  Assets{" "}
                  <span className="num" style={{ color: "var(--e2-ink-muted)", fontWeight: 500 }}>
                    ({assets.length})
                  </span>
                </span>
                <div style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                  <Popover
                    align="start"
                    role="menu"
                    ariaLabel="Load built-in sample asset"
                    estimatedWidth={230}
                    estimatedHeight={280}
                    className="add-step-menu"
                    trigger={({ ref, open, toggle }) => (
                      <Button
                        ref={ref}
                        size="sm"
                        variant="ghost"
                        aria-expanded={open}
                        aria-haspopup="menu"
                        onClick={toggle}
                      >
                        Samples
                      </Button>
                    )}
                  >
                    {({ close }) => (
                      <div>
                        <div className="popover-group-title">Built-in Studio Fixtures</div>
                        {sampleAssets.map((sample) => (
                          <button
                            key={sample.id}
                            type="button"
                            role="menuitem"
                            className="popover-item"
                            onClick={() => {
                              void loadSample(sample);
                              close();
                            }}
                          >
                            <LayersIcon size={13} />
                            <div>
                              <div style={{ fontWeight: 550, fontSize: 12 }}>{sample.label}</div>
                              <div className="popover-item-desc mono">{sample.kindLabel}</div>
                            </div>
                          </button>
                        ))}
                      </div>
                    )}
                  </Popover>
                  <Button size="sm" onClick={handleAddFilesClick}>
                    <PlusIcon size={12} /> Add
                  </Button>
                </div>
              </div>

              <div
                className={`dropzone ${assets.length > 0 ? "is-compact" : ""} ${dragging ? "dragging" : ""}`}
                onClick={handleAddFilesClick}
                role="button"
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") void handleAddFilesClick();
                }}
              >
                <UploadIcon size={assets.length > 0 ? 14 : 17} style={{ color: "var(--e2-ink-secondary)" }} />
                {assets.length > 0 ? (
                  <span className="dropzone-compact-text">Drop files anywhere or click to add</span>
                ) : (
                  <>
                    <div className="dropzone-title">Drop any creative file</div>
                    <div className="dropzone-hint">116 formats · Video, Subtitles, Audio, SVG, 3D, VFX</div>
                  </>
                )}
              </div>

              {assets.length === 0 && (
                <div className="sample-strip">
                  <span className="sample-label">Try a fixture</span>
                  <div className="sample-buttons">
                    {sampleAssets.map((sample) => (
                      <Button key={sample.id} size="sm" onClick={() => void loadSample(sample)}>
                        {sample.label}
                      </Button>
                    ))}
                  </div>
                </div>
              )}

              <div className="asset-list">
                {assets.length === 0 ? (
                  <div style={{ padding: "16px 10px", fontSize: "12px", color: "var(--ink-muted)" }}>
                    Queue is empty. Drop an asset or load a fixture above.
                  </div>
                ) : (
                  assets.map((item) => (
                    <div key={item.id} className="asset-row-wrap">
                      <button
                        type="button"
                        className={`asset-row ${item.id === selectedId ? "selected" : ""}`}
                        onClick={() => {
                          setSelectedId(item.id);
                          const valid = item.inspection.export_targets;
                          patchActiveRule((r) => ({
                            ...r,
                            targetFormat:
                              r.targetFormat && valid.includes(r.targetFormat)
                                ? r.targetFormat
                                : (valid[0] ?? null),
                          }));
                        }}
                      >
                        <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}>
                          <span className="asset-thumb">
                            {item.previewDataUrl ? (
                              <img src={item.previewDataUrl} alt="" />
                            ) : item.inspection.kind === "model3d" ? (
                              <CubeIcon size={14} />
                            ) : item.inspection.kind === "animation" || item.inspection.kind === "video" ? (
                              <FilmIcon size={14} />
                            ) : (
                              <ImageIcon size={14} />
                            )}
                          </span>
                          <div style={{ minWidth: 0 }}>
                            <div className="asset-name">{item.name}</div>
                            <div className="asset-meta num">
                              {formatBytes(item.inspection.byte_size)}
                              {item.inspection.width && item.inspection.height
                                ? ` · ${item.inspection.width}×${item.inspection.height}`
                                : item.inspection.scene3d
                                  ? ` · ${item.inspection.scene3d.triangle_count} tris`
                                  : item.inspection.subtitle
                                    ? ` · ${item.inspection.subtitle.cue_count} cues`
                                    : ""}
                              {item.inspection.video?.duration_secs
                                ? ` · ${item.inspection.video.duration_secs.toFixed(1)}s`
                                : ""}
                              {rules.length > 1 && (() => {
                                const m = matchRuleForAsset(item, rules);
                                return (
                                  <span className="asset-rule-tag">
                                    {" "}· {m ? m.name : "No rule"}
                                  </span>
                                );
                              })()}
                              {item.lastExportSummary && (
                                <span className="asset-exported-tag"> · {item.lastExportSummary}</span>
                              )}
                            </div>
                          </div>
                        </div>
                        <Badge className="asset-format-badge">{item.inspection.format}</Badge>
                      </button>
                      <Button
                        variant="ghost"
                        size="icon"
                        className="asset-remove"
                        aria-label={`Remove ${item.name}`}
                        onClick={() => removeAsset(item.id)}
                      >
                        <CloseIcon size={12} />
                      </Button>
                    </div>
                  ))
                )}
              </div>
            </aside>

            {/* Center stage */}
            <section className="stage">
              {!selected ? (
                <div className="empty-stage">
                  <CubeIcon size={26} style={{ color: "var(--ink-muted)" }} />
                  <h2>Drop files to begin</h2>
                  <div style={{ display: "flex", gap: 8, marginTop: 4 }}>
                    <Button variant="primary" onClick={handleAddFilesClick}>
                      <UploadIcon size={13} /> Add Files
                    </Button>
                    <Button onClick={() => void loadAllSamples()}>
                      <SparklesIcon size={13} /> Load Starter Pack
                    </Button>
                  </div>
                </div>
              ) : (
                <>
                  <div className="stage-bar">
                    <div className="stage-stats num">
                      <span className="stage-filename" title={selected.name}>
                        {selected.name}
                      </span>
                      {selected.inspection.format !== effectiveTarget && (
                        <>
                          <span className="stage-sep">·</span>
                          <span>
                            {selected.inspection.format.toUpperCase()} →{" "}
                            {effectiveTarget.toUpperCase()}
                          </span>
                        </>
                      )}
                      {preview && (
                        <>
                          {byteDeltaPct !== null && (
                            <>
                              <span className="stage-sep">·</span>
                              <span className={byteDeltaPct <= 0 ? "delta-good" : ""}>
                                {byteDeltaPct > 0 ? `+${byteDeltaPct}%` : `${byteDeltaPct}%`}
                              </span>
                            </>
                          )}
                          <span className="stage-sep">·</span>
                          <span>{preview.elapsedMs} ms</span>
                        </>
                      )}
                    </div>

                    <div className="stage-tools">
                      <div className="mini-toggle" role="group" aria-label="Canvas backdrop">
                        {(["checker", "light", "dark"] as CanvasBackdrop[]).map((bg) => (
                          <Tooltip key={bg} label={`${bg[0].toUpperCase()}${bg.slice(1)} canvas`}>
                            <button
                              type="button"
                              className={backdrop === bg ? "active" : ""}
                              aria-label={`${bg} backdrop`}
                              onClick={() => setBackdrop(bg)}
                            >
                              <span className={`backdrop-dot ${bg}`} />
                            </button>
                          </Tooltip>
                        ))}
                      </div>

                      <div className="mini-toggle" role="group" aria-label="Preview layout">
                        <Tooltip label="Side-by-side preview">
                          <button
                            type="button"
                            className={previewLayout === "split" ? "active" : ""}
                            onClick={() => setPreviewLayout("split")}
                          >
                            <SplitIcon size={13} />
                            Split
                          </button>
                        </Tooltip>
                        {hasVisualCompare && (
                          <Tooltip label="Comparison slider (double-click to reset)">
                            <button
                              type="button"
                              className={previewLayout === "compare" ? "active" : ""}
                              onClick={() => setPreviewLayout("compare")}
                            >
                              <CompareSliderIcon size={13} />
                              Slider
                            </button>
                          </Tooltip>
                        )}
                        <Tooltip label="Perceptual pixel diff & structural delta heatmap">
                          <button
                            type="button"
                            className={previewLayout === "diff" ? "active" : ""}
                            onClick={() => setPreviewLayout("diff")}
                          >
                            <SparklesIcon size={13} />
                            Diff
                          </button>
                        </Tooltip>
                      </div>

                      {selected &&
                        ["psd", "svg", "gif", "lottie", "dotlottie"].includes(
                          selected.inspection.format,
                        ) && (
                          <Tooltip label="Explode layers, groups, or animation frames into individual files (.zip + SHA-256)">
                            <Button size="sm" onClick={() => void handleExplodeSelected()}>
                              <LayersIcon size={12} /> Explode ZIP
                            </Button>
                          </Tooltip>
                        )}

                      <MorphButton
                        size="sm"
                        active={copiedKey === "cli"}
                        idleContent={
                          <>
                            <CopyIcon size={12} /> CLI
                          </>
                        }
                        activeContent={
                          <>
                            <CheckIcon size={12} /> Copied
                          </>
                        }
                        onClick={() => void copyText("cli", cliCommand)}
                      />
                    </div>
                  </div>

                  {soloStepIndex !== null && (
                    <div className="solo-preview-banner">
                      <span>
                        <SparklesIcon size={12} /> Solo preview: inspecting pipeline output right
                        after <strong>Step {soloStepIndex + 1}</strong> ({steps[soloStepIndex]?.op.op})
                      </span>
                      <Button size="sm" variant="ghost" onClick={() => setSoloStepIndex(null)}>
                        Show full pipeline
                      </Button>
                    </div>
                  )}

                  {error && (
                    <div style={{ padding: "8px 16px 0" }}>
                      <div className="error-banner">{error}</div>
                    </div>
                  )}

                  {previewLayout === "diff" ? (
                    <div className="diff-stage-wrap">
                      <div className="diff-metrics-ribbon num">
                        <div className="mini-toggle" role="group" aria-label="Diff source mode">
                          <button
                            type="button"
                            className={diffMode === "pipeline" ? "active" : ""}
                            onClick={() => setDiffMode("pipeline")}
                          >
                            Pipeline
                          </button>
                          <button
                            type="button"
                            className={diffMode === "two-files" ? "active" : ""}
                            onClick={() => setDiffMode("two-files")}
                          >
                            2 Files
                          </button>
                        </div>
                        {diffMode === "two-files" && assets.length >= 1 && (
                          <div style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
                            <Select<string>
                              ariaLabel="Compare file A"
                              value={diffFileAId || selected?.id || assets[0].id}
                              options={assets.map((a) => ({ value: a.id, label: a.name }))}
                              onChange={setDiffFileAId}
                            />
                            <span style={{ color: "var(--e2-ink-muted)", fontSize: 11 }}>vs</span>
                            <Select<string>
                              ariaLabel="Compare file B"
                              value={
                                diffFileBId ||
                                assets.find((a) => a.id !== (diffFileAId || selected?.id))?.id ||
                                assets[0].id
                              }
                              options={assets.map((a) => ({ value: a.id, label: a.name }))}
                              onChange={setDiffFileBId}
                            />
                          </div>
                        )}
                        <div className="diff-metric-pill">
                          <span className="diff-metric-label">Pixels Changed</span>
                          <strong>
                            {diffBusy
                              ? "…"
                              : diffResult
                                ? `${diffResult.diff.changed_pixel_pct.toFixed(2)}%`
                                : "0.00%"}
                          </strong>
                        </div>
                        <div className="diff-metric-pill">
                          <span className="diff-metric-label">RMSE</span>
                          <strong>
                            {diffResult ? diffResult.diff.rmse.toFixed(2) : "-"}
                          </strong>
                        </div>
                        <div className="diff-metric-pill">
                          <span className="diff-metric-label">Max Channel Δ</span>
                          <strong>
                            {diffResult ? diffResult.diff.max_channel_delta : "-"}
                          </strong>
                        </div>
                        {diffResult && diffResult.diff.removed_layers.length > 0 && (
                          <Badge tone="danger">
                            -{diffResult.diff.removed_layers.length} layers (
                            {diffResult.diff.removed_layers.join(", ")})
                          </Badge>
                        )}
                        {diffResult && diffResult.diff.added_colors.length > 0 && (
                          <Badge tone="ok">
                            +{diffResult.diff.added_colors.length} colors
                          </Badge>
                        )}
                        {diffMode === "pipeline" && preview?.engineUsed && (
                          <Badge tone="accent">{preview.engineUsed}</Badge>
                        )}
                      </div>
                      <div className="preview-split" style={{ flex: 1, minHeight: 0 }}>
                        <div className="preview-pane">
                          <div className="preview-pane-head">
                            <span>
                              {diffMode === "two-files"
                                ? `File B: ${(assets.find((a) => a.id === diffFileBId) ?? assets.find((a) => a.id !== (diffFileAId || selected?.id)) ?? selected)?.name ?? "-"}`
                                : `After (${activeOps.length} ops)`}
                            </span>
                            <span className="num">
                              {diffMode === "two-files"
                                ? formatBytes(diffResult?.diff.after_bytes ?? 0)
                                : preview
                                  ? `${preview.outputFormat.toUpperCase()} · ${formatBytes(preview.after.byte_size)}`
                                  : "-"}
                            </span>
                          </div>
                          <div className={`checker-stage backdrop-${backdrop}`}>
                            {(() => {
                              const imgSrc =
                                diffMode === "two-files"
                                  ? (assets.find((a) => a.id === diffFileBId) ??
                                      assets.find((a) => a.id !== (diffFileAId || selected?.id)) ??
                                      selected)?.previewDataUrl
                                  : preview?.afterDataUrl;
                              return imgSrc ? (
                                <img src={imgSrc} alt="Comparison target" />
                              ) : (
                                <span style={{ color: "var(--e2-ink-muted)", fontSize: 12 }}>
                                  Structural diff only for this format pair
                                </span>
                              );
                            })()}
                          </div>
                        </div>
                        <div className="preview-pane">
                          <div className="preview-pane-head">
                            <span>Perceptual Diff Heatmap</span>
                            <Badge tone="danger">Red = Changed</Badge>
                          </div>
                          <div className={`checker-stage backdrop-${backdrop}`}>
                            {diffBusy ? (
                              <span style={{ color: "var(--e2-ink-muted)", fontSize: 12 }}>
                                Computing pixel diff via export2-wasm…
                              </span>
                            ) : diffResult?.heatmapDataUrl ? (
                              <img src={diffResult.heatmapDataUrl} alt="Visual diff heatmap" />
                            ) : (
                              <span style={{ color: "var(--e2-ink-muted)", fontSize: 12 }}>
                                No raster diff heatmap for this format pair
                              </span>
                            )}
                          </div>
                        </div>
                      </div>
                    </div>
                  ) : selected.inspection.kind === "video" ? (
                    <Suspense fallback={<div className="empty-stage">Loading video studio…</div>}>
                      {(() => {
                        const trimStep = steps.find((s) => s.op.op === "video-trim");
                        const trimOp =
                          trimStep?.op.op === "video-trim" ? trimStep.op : null;
                        return (
                          <VideoStudioPreview
                            fileName={selected.name}
                            sourceFormat={selected.inspection.format}
                            sourceBase64={selected.bytesBase64}
                            outputFormat={preview?.outputFormat}
                            outputBase64={preview?.outputBase64}
                            afterDataUrl={preview?.afterDataUrl}
                            videoInfo={selected.inspection.video}
                            trimStart={trimOp?.start_secs ?? 0}
                            trimEnd={
                              trimOp?.end_secs ??
                              (trimOp?.duration_secs != null
                                ? trimOp.start_secs + trimOp.duration_secs
                                : null)
                            }
                            onSyncTrim={(startSecs, endSecs) => {
                              const durationSecs = Math.max(0.1, Number((endSecs - startSecs).toFixed(2)));
                              if (trimStep) {
                                updateStepOp(trimStep.id, {
                                  op: "video-trim",
                                  start_secs: startSecs,
                                  end_secs: endSecs,
                                  duration_secs: durationSecs,
                                });
                              } else {
                                addOp({
                                  op: "video-trim",
                                  start_secs: startSecs,
                                  end_secs: endSecs,
                                  duration_secs: durationSecs,
                                });
                              }
                              toast.push(`Synced trim ${startSecs.toFixed(2)}s -> ${endSecs.toFixed(2)}s`, { tone: "ok" });
                            }}
                            onCaptureFrame={(atSecs) => {
                              addOp({ op: "video-extract-frame", at_secs: atSecs });
                              toast.push(`Added frame capture at ${atSecs.toFixed(2)}s`, { tone: "ok" });
                            }}
                            onLocalExport={(blob, suggestedName) => {
                              const url = URL.createObjectURL(blob);
                              const a = document.createElement("a");
                              a.href = url;
                              a.download = suggestedName;
                              document.body.appendChild(a);
                              a.click();
                              a.remove();
                              setTimeout(() => URL.revokeObjectURL(url), 4000);
                              toast.push(`Exported ${suggestedName} locally`, { tone: "ok" });
                            }}
                          />
                        );
                      })()}
                    </Suspense>
                  ) : hasVisualCompare && previewLayout === "compare" ? (
                    <ComparisonSlider
                      beforeSrc={preview?.beforeDataUrl ?? selected.previewDataUrl ?? ""}
                      afterSrc={preview?.afterDataUrl ?? ""}
                      beforeLabel={`Before · ${formatBytes(selected.inspection.byte_size)}`}
                      afterLabel={`After (${activeOps.length} ops) · ${formatBytes(preview?.after.byte_size ?? 0)}`}
                      alt={selected.name}
                      backdrop={backdrop}
                    />
                  ) : (
                    <div className="preview-split">
                      <div className="preview-pane">
                        <div className="preview-pane-head">
                          <span>Before</span>
                          <span className="num">
                            {selected.inspection.format.toUpperCase()} ·{" "}
                            {formatBytes(selected.inspection.byte_size)}
                          </span>
                        </div>
                        {preview?.beforeDataUrl || selected.previewDataUrl ? (
                          <div
                            className={`checker-stage backdrop-${backdrop} ${pickingColor ? "picking-color" : ""}`}
                          >
                            <img
                              src={preview?.beforeDataUrl ?? selected.previewDataUrl ?? ""}
                              alt={`Original ${selected.name}`}
                              onClick={sampleColorFromBeforeImage}
                            />
                            {pickingColor && (
                              <div className="picking-banner">
                                <EyedropperIcon size={13} />
                                Click image to pick {pickingColor.field} color · Esc to cancel
                              </div>
                            )}
                          </div>
                        ) : (
                          <StructuredAssetView
                            inspection={selected.inspection}
                            bytesBase64={selected.bytesBase64}
                            backdrop={backdrop}
                          />
                        )}
                      </div>

                      <div className="preview-pane">
                        <div className="preview-pane-head">
                          <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                            {activeOps.length > 0 && <span className="pane-live-dot" aria-hidden="true" />}
                            After ({activeOps.length} active)
                            {preview?.engineUsed && <Badge tone="accent">{preview.engineUsed}</Badge>}
                          </span>
                          <span className="num">
                            {preview
                              ? `${preview.outputFormat.toUpperCase()} · ${formatBytes(preview.after.byte_size)}`
                              : "-"}
                          </span>
                        </div>
                        {preview?.afterDataUrl ? (
                          <div className={`checker-stage backdrop-${backdrop}`}>
                            <img
                              className={busy ? "updating" : ""}
                              src={preview.afterDataUrl}
                              alt={`Processed ${selected.name}`}
                            />
                          </div>
                        ) : preview ? (
                          <StructuredAssetView
                            inspection={preview.after}
                            bytesBase64={selected.bytesBase64}
                            snippet={preview.afterTextSnippet}
                            scaleFactor={scale3dFactor}
                            backdrop={backdrop}
                          />
                        ) : (
                          <div className="empty-stage">Processing…</div>
                        )}
                      </div>
                    </div>
                  )}

                  {/* Clickable Structure Inspector Dock */}
                  <div className="inspector-dock">
                    {selected.inspection.layers.length > 0 && (
                      <div className="dock-row">
                        <span className="dock-label">Layers</span>
                        <div className="dock-row-main">
                          <div className="pill-list">
                            {selected.inspection.layers.map((layer, idx) => (
                              <Pill
                                key={`${layer.name}-${idx}`}
                                muted={!layer.visible}
                                title="Click to add a Strip Layers step for this layer"
                                onClick={() =>
                                  addOp({
                                    op: "strip-layers",
                                    target: { mode: "matching", pattern: layer.name },
                                  })
                                }
                              >
                                <LayersIcon size={12} />
                                {layer.name}
                              </Pill>
                            ))}
                          </div>
                          <span className="dock-hint">Click pill to add step</span>
                        </div>
                      </div>
                    )}

                    {selected.inspection.scene3d && (
                      <div className="dock-row">
                        <span className="dock-label">3D Nodes</span>
                        <div className="pill-list">
                          {selected.inspection.scene3d.nodes.map((node) => (
                            <Pill
                              key={node}
                              title="Click to strip this 3D node"
                              onClick={() =>
                                addOp({
                                  op: "strip-layers",
                                  target: { mode: "matching", pattern: node },
                                })
                              }
                            >
                              <CubeIcon size={12} />
                              {node}
                            </Pill>
                          ))}
                        </div>
                      </div>
                    )}

                    {selected.inspection.scene3d &&
                      selected.inspection.scene3d.materials.length > 0 && (
                        <div className="dock-row">
                          <span className="dock-label">Materials</span>
                          <div className="pill-list">
                            {selected.inspection.scene3d.materials.map((mat) => (
                              <Pill
                                key={mat.index}
                                swatch={mat.base_color}
                                title="Click to recolor this 3D material"
                                onClick={() =>
                                  addOp({
                                    op: "recolor",
                                    from: mat.base_color,
                                    to: "#1d4ed8",
                                    tolerance: 0.25,
                                    target_name: mat.name,
                                  })
                                }
                              >
                                {mat.name} ({mat.base_color})
                              </Pill>
                            ))}
                          </div>
                        </div>
                      )}

                    {selected.inspection.video && (
                      <div className="dock-row">
                        <span className="dock-label">Video</span>
                        <div className="pill-list">
                          <Pill>
                            <FilmIcon size={12} />
                            {(selected.inspection.video.video_codec ?? selected.inspection.video.container).toUpperCase()}
                            {selected.inspection.video.fps ? ` · ${selected.inspection.video.fps} fps` : ""}
                            {selected.inspection.video.duration_secs != null
                              ? ` · ${selected.inspection.video.duration_secs.toFixed(2)}s`
                              : ""}
                          </Pill>
                          {selected.inspection.video.has_audio && (
                            <Pill
                              title="Click to strip audio track"
                              onClick={() => addOp({ op: "video-mute" })}
                            >
                              Audio: {(selected.inspection.video.audio_codec ?? "yes").toUpperCase()}
                            </Pill>
                          )}
                          {selected.inspection.video.faststart === false && (
                            <Pill
                              title="Click to move moov atom before mdat"
                              onClick={() => addOp({ op: "video-faststart" })}
                            >
                              Add Fast-Start
                            </Pill>
                          )}
                          {selected.inspection.video.faststart === true && (
                            <Pill>Fast-Start OK</Pill>
                          )}
                          <Pill
                            title="Click to render a 4x3 storyboard PNG"
                            onClick={() => addOp({ op: "video-contact-sheet", cols: 4, rows: 3 })}
                          >
                            4×3 Storyboard
                          </Pill>
                        </div>
                      </div>
                    )}

                    {selected.inspection.subtitle && (
                      <div className="dock-row">
                        <span className="dock-label">Subtitles</span>
                        <div className="pill-list">
                          <Pill>
                            {selected.inspection.subtitle.cue_count} cues ·{" "}
                            {selected.inspection.subtitle.duration_secs.toFixed(1)}s
                          </Pill>
                          {selected.inspection.subtitle.overlapping_cues > 0 && (
                            <Pill
                              title="Click to repair overlapping cues and strip SDH/tags"
                              onClick={() =>
                                addOp({
                                  op: "sub-clean",
                                  strip_sdh: true,
                                  fix_overlaps: true,
                                  strip_formatting: true,
                                })
                              }
                            >
                              Fix {selected.inspection.subtitle.overlapping_cues} overlap
                              {selected.inspection.subtitle.overlapping_cues === 1 ? "" : "s"}
                            </Pill>
                          )}
                          {selected.inspection.subtitle.max_line_chars > 42 && (
                            <Pill
                              title="Click to reflow lines to 42-char broadcast standard"
                              onClick={() => addOp({ op: "sub-wrap", max_chars: 42 })}
                            >
                              Wrap {selected.inspection.subtitle.max_line_chars}→42 ch
                            </Pill>
                          )}
                          {selected.inspection.subtitle.styles.length > 0 && (
                            <Pill
                              title="Click to customize subtitle font and color"
                              onClick={() =>
                                addOp({
                                  op: "sub-style",
                                  font: "Inter",
                                  font_size: 22,
                                  color: "#ffffff",
                                  outline_color: "#0c0c10",
                                })
                              }
                            >
                              Style ({selected.inspection.subtitle.styles[0]})
                            </Pill>
                          )}
                        </div>
                      </div>
                    )}

                    {selected.inspection.photo && (
                      <div className="dock-row">
                        <span className="dock-label">Photo EXIF</span>
                        <div className="pill-list">
                          {(selected.inspection.photo.make || selected.inspection.photo.model) && (
                            <Pill>
                              {[selected.inspection.photo.make, selected.inspection.photo.model]
                                .filter(Boolean)
                                .join(" ")}
                            </Pill>
                          )}
                          {(selected.inspection.photo.focal_length_mm != null ||
                            selected.inspection.photo.f_number != null ||
                            selected.inspection.photo.exposure_time ||
                            selected.inspection.photo.iso != null) && (
                            <Pill mono>
                              {[
                                selected.inspection.photo.focal_length_mm != null
                                  ? `${Math.round(selected.inspection.photo.focal_length_mm)}mm`
                                  : null,
                                selected.inspection.photo.f_number != null
                                  ? `f/${selected.inspection.photo.f_number.toFixed(1)}`
                                  : null,
                                selected.inspection.photo.exposure_time ?? null,
                                selected.inspection.photo.iso != null
                                  ? `ISO ${selected.inspection.photo.iso}`
                                  : null,
                              ]
                                .filter(Boolean)
                                .join(" · ")}
                            </Pill>
                          )}
                          {(selected.inspection.photo.icc_profile || selected.inspection.photo.color_space) && (
                            <Pill>
                              {selected.inspection.photo.icc_profile ?? selected.inspection.photo.color_space}
                            </Pill>
                          )}
                          {selected.inspection.photo.orientation != null &&
                            selected.inspection.photo.orientation > 1 && (
                              <Pill
                                title="Click to auto-orient pixels upright from EXIF Orientation"
                                onClick={() => addOp({ op: "auto-orient" })}
                              >
                                Auto-Orient ({selected.inspection.photo.orientation}→1)
                              </Pill>
                            )}
                          {selected.inspection.photo.has_gps && (
                            <Pill
                              title="Private GPS coordinates detected. Click to strip GPS metadata."
                              onClick={() => addOp({ op: "strip-gps" })}
                            >
                              GPS Detected · Strip
                            </Pill>
                          )}
                          {(selected.inspection.photo.copyright || selected.inspection.photo.artist) && (
                            <Pill>
                              {selected.inspection.photo.copyright ?? selected.inspection.photo.artist}
                            </Pill>
                          )}
                        </div>
                      </div>
                    )}

                    {selected.inspection.document && (
                      <div className="dock-row">
                        <span className="dock-label">Document</span>
                        <div className="pill-list">
                          <Pill>
                            {selected.inspection.document.page_count} page
                            {selected.inspection.document.page_count === 1 ? "" : "s"} ·{" "}
                            {selected.inspection.document.word_count} words
                          </Pill>
                          {selected.inspection.document.embedded_images > 0 && (
                            <Pill
                              title="Click to compress embedded images in place"
                              onClick={() =>
                                addOp({ op: "doc-compress-images", max_width: 1600, quality: 78 })
                              }
                            >
                              {selected.inspection.document.embedded_images} image
                              {selected.inspection.document.embedded_images === 1 ? "" : "s"} · Slim
                            </Pill>
                          )}
                          {selected.inspection.document.author && (
                            <Pill
                              title="Click to strip author and editorial metadata"
                              onClick={() => addOp({ op: "doc-strip-metadata" })}
                            >
                              Author: {selected.inspection.document.author} · Strip
                            </Pill>
                          )}
                          {selected.inspection.document.pdf_version && (
                            <Pill mono>PDF {selected.inspection.document.pdf_version}</Pill>
                          )}
                          <Pill
                            title="Stamp a diagonal watermark across pages"
                            onClick={() =>
                              addOp({
                                op: "doc-watermark",
                                text: "CONFIDENTIAL",
                                opacity: 0.22,
                                angle_deg: 38,
                                color: "#64748b",
                              })
                            }
                          >
                            + Watermark
                          </Pill>
                        </div>
                      </div>
                    )}

                    {selected.inspection.data && (
                      <div className="dock-row">
                        <span className="dock-label">Data</span>
                        <div className="pill-list">
                          <Pill>
                            {selected.inspection.data.row_count} rows ·{" "}
                            {selected.inspection.data.column_count} cols
                          </Pill>
                          {selected.inspection.data.pii_columns.length > 0 && (
                            <Pill
                              title="Click to redact detected PII columns"
                              onClick={() => addOp({ op: "data-mask-pii", columns: null })}
                            >
                              PII: {selected.inspection.data.pii_columns.join(", ")} · Mask
                            </Pill>
                          )}
                          <Pill
                            title="Remove duplicate rows"
                            onClick={() => addOp({ op: "data-dedupe", columns: null })}
                          >
                            + Dedupe
                          </Pill>
                          {selected.inspection.data.columns.slice(0, 4).map((col) => (
                            <Pill
                              key={col.name}
                              mono
                              title={`Click to sort by ${col.name} (${col.data_type})`}
                              onClick={() =>
                                addOp({ op: "data-sort", column: col.name, descending: true })
                              }
                            >
                              {col.name}:{col.data_type}
                            </Pill>
                          ))}
                        </div>
                      </div>
                    )}

                    {selected.inspection.localization && (
                      <div className="dock-row">
                        <span className="dock-label">Catalog</span>
                        <div className="pill-list">
                          <Pill>
                            {selected.inspection.localization.entry_count} entries ·{" "}
                            {selected.inspection.localization.locales.join(", ")}
                          </Pill>
                          {selected.inspection.localization.secret_keys.length > 0 && (
                            <Pill
                              title="Click to redact unmasked config secrets"
                              onClick={() => addOp({ op: "loc-redact-secrets" })}
                            >
                              Secrets: {selected.inspection.localization.secret_keys.join(", ")} · Redact
                            </Pill>
                          )}
                          {selected.inspection.localization.missing_translations > 0 && (
                            <Pill
                              title="Click to auto-fill missing translations from source"
                              onClick={() => addOp({ op: "loc-fill-missing", fallback: null })}
                            >
                              Missing: {selected.inspection.localization.missing_translations} · Fill
                            </Pill>
                          )}
                          {selected.inspection.localization.placeholder_mismatches.length > 0 && (
                            <Pill
                              title="Click to normalize placeholders across platforms"
                              onClick={() => addOp({ op: "loc-normalize-placeholders", style: "icu" })}
                            >
                              Placeholders: {selected.inspection.localization.placeholder_mismatches.join(", ")}
                            </Pill>
                          )}
                          <Pill
                            title="Sort keys alphabetically"
                            onClick={() => addOp({ op: "loc-sort-keys", descending: false })}
                          >
                            + Sort Keys
                          </Pill>
                        </div>
                      </div>
                    )}

                    {selected.inspection.geo && (
                      <div className="dock-row">
                        <span className="dock-label">Geospatial</span>
                        <div className="pill-list">
                          <Pill>
                            {selected.inspection.geo.feature_count} features ·{" "}
                            {selected.inspection.geo.vertex_count} pts
                          </Pill>
                          {selected.inspection.geo.total_length_km > 0 && (
                            <Pill>{selected.inspection.geo.total_length_km.toFixed(2)} km</Pill>
                          )}
                          {selected.inspection.geo.total_area_km2 > 0 && (
                            <Pill>{selected.inspection.geo.total_area_km2.toFixed(2)} km²</Pill>
                          )}
                          {selected.inspection.geo.has_elevation &&
                            selected.inspection.geo.min_elevation_m != null &&
                            selected.inspection.geo.max_elevation_m != null && (
                              <Pill>
                                Elev {selected.inspection.geo.min_elevation_m.toFixed(0)}m..
                                {selected.inspection.geo.max_elevation_m.toFixed(0)}m
                              </Pill>
                            )}
                          {selected.inspection.geo.invalid_coord_count > 0 && (
                            <Pill
                              title="Click to repair invalid WGS84 coords and unclosed polygon rings"
                              onClick={() => addOp({ op: "geo-rewind" })}
                            >
                              Invalid: {selected.inspection.geo.invalid_coord_count} · Repair
                            </Pill>
                          )}
                          {selected.inspection.geo.max_precision_decimals > 6 && (
                            <Pill
                              title="Click to truncate coordinates to 6 decimals (RFC 7946)"
                              onClick={() => addOp({ op: "geo-round-precision", decimals: 6 })}
                            >
                              {selected.inspection.geo.max_precision_decimals} dec · Round 6
                            </Pill>
                          )}
                          {selected.inspection.geo.geometry_types.map((gt) => (
                            <Pill
                              key={gt}
                              title={`Click to filter only ${gt} features`}
                              onClick={() =>
                                addOp({
                                  op: "geo-filter",
                                  geometry_type: gt,
                                  property_key: null,
                                  property_value: null,
                                })
                              }
                            >
                              {gt}
                            </Pill>
                          ))}
                          {selected.inspection.geo.bbox && (
                            <Pill mono>
                              [{selected.inspection.geo.bbox[0].toFixed(2)},{" "}
                              {selected.inspection.geo.bbox[1].toFixed(2)},{" "}
                              {selected.inspection.geo.bbox[2].toFixed(2)},{" "}
                              {selected.inspection.geo.bbox[3].toFixed(2)}]
                            </Pill>
                          )}
                          <Pill
                            title="Simplify tracks & polygons by 25m (RDP)"
                            onClick={() => addOp({ op: "geo-simplify", tolerance_m: 25 })}
                          >
                            + Simplify 25m
                          </Pill>
                        </div>
                      </div>
                    )}

                    {selected.inspection.bio && (
                      <div className="dock-row">
                        <span className="dock-label">Scientific &amp; Bio</span>
                        <div className="pill-list">
                          <Pill mono>
                            {selected.inspection.bio.molecule_type} · {selected.inspection.bio.record_count}{" "}
                            {selected.inspection.bio.record_count === 1 ? "record" : "records"}
                          </Pill>
                          {selected.inspection.bio.total_bp_or_aa > 0 && (
                            <Pill mono>
                              {selected.inspection.bio.total_bp_or_aa}{" "}
                              {selected.inspection.bio.molecule_type === "protein" ? "aa" : "bp"}
                            </Pill>
                          )}
                          {selected.inspection.bio.gc_content_pct != null && (
                            <Pill mono>GC {selected.inspection.bio.gc_content_pct.toFixed(1)}%</Pill>
                          )}
                          {selected.inspection.bio.melting_temp_c != null && (
                            <Pill mono>Tm {selected.inspection.bio.melting_temp_c.toFixed(1)} °C</Pill>
                          )}
                          {selected.inspection.bio.mean_phred_quality != null && (
                            <Pill
                              mono
                              title="Click to trim low-quality Phred < Q20 ends"
                              onClick={() => addOp({ op: "bio-trim-quality", min_phred: 20 })}
                            >
                              Mean Q{selected.inspection.bio.mean_phred_quality.toFixed(1)} · Trim Q20
                            </Pill>
                          )}
                          {selected.inspection.bio.molecular_formula && (
                            <Pill mono>
                              {selected.inspection.bio.molecular_formula}
                              {selected.inspection.bio.molecular_weight_da != null
                                ? ` · ${selected.inspection.bio.molecular_weight_da.toFixed(1)} Da`
                                : ""}
                            </Pill>
                          )}
                          {selected.inspection.bio.ring_count != null && selected.inspection.bio.ring_count > 0 && (
                            <Pill mono>
                              {selected.inspection.bio.ring_count}{" "}
                              {selected.inspection.bio.ring_count === 1 ? "ring" : "rings"}
                            </Pill>
                          )}
                          {selected.inspection.bio.secondary_structure_summary && (
                            <Pill mono>{selected.inspection.bio.secondary_structure_summary}</Pill>
                          )}
                          {selected.inspection.bio.atom_count > 0 && (
                            <Pill mono>
                              {selected.inspection.bio.atom_count} atoms · {selected.inspection.bio.bond_count} bonds
                            </Pill>
                          )}
                          {selected.inspection.bio.has_water_or_hetatm && (
                            <Pill
                              title="Strip solvent water (HOH) and HETATM ligands"
                              onClick={() => addOp({ op: "bio-strip-hetatm" })}
                            >
                              HOH/HETATM · Strip
                            </Pill>
                          )}
                          {selected.inspection.bio.domain === "structure" ? (
                            <Pill
                              title="Center 3D molecular coordinates at (0, 0, 0) Angstroms"
                              onClick={() => addOp({ op: "bio-center-molecule" })}
                            >
                              + Center 3D
                            </Pill>
                          ) : (
                            <>
                              <Pill
                                title="Reverse-complement DNA/RNA sequences"
                                onClick={() => addOp({ op: "bio-reverse-complement" })}
                              >
                                + RevComp
                              </Pill>
                              {selected.inspection.bio.domain === "sequence" && (
                                <Pill
                                  title="Scan all 6 reading frames (+1..-3) for protein ORFs"
                                  onClick={() => addOp({ op: "bio-find-orfs", min_aa: 10 })}
                                >
                                  + Find ORFs
                                </Pill>
                              )}
                            </>
                          )}
                        </div>
                      </div>
                    )}

                    {selected.inspection.cad && (
                      <div className="dock-row">
                        <span className="dock-label">CAD / CAM</span>
                        <div className="pill-list">
                          <Pill mono>
                            {selected.inspection.cad.width_mm.toFixed(1)} ×{" "}
                            {selected.inspection.cad.height_mm.toFixed(1)} mm
                          </Pill>
                          <Pill mono>
                            {selected.inspection.cad.entity_count} entities ·{" "}
                            {selected.inspection.cad.layer_count} layers
                          </Pill>
                          <Pill mono>
                            Cut {selected.inspection.cad.cut_length_mm.toFixed(1)} mm · Rapid{" "}
                            {selected.inspection.cad.rapid_length_mm.toFixed(1)} mm
                          </Pill>
                          <Pill mono>
                            Est. {selected.inspection.cad.estimated_time_secs.toFixed(1)}s
                          </Pill>
                          {selected.inspection.cad.min_feature_mm != null && (
                            <Pill mono>
                              Min DRC {selected.inspection.cad.min_feature_mm.toFixed(3)} mm
                            </Pill>
                          )}
                          {(selected.inspection.cad.pad_count > 0 ||
                            selected.inspection.cad.drill_count > 0) && (
                            <Pill mono>
                              {selected.inspection.cad.pad_count} pads ·{" "}
                              {selected.inspection.cad.drill_count} drills
                            </Pill>
                          )}
                          <Pill
                            title="Snap workpiece lower-left corner to (0, 0)"
                            onClick={() => addOp({ op: "cad-normalize-origin", margin_mm: 0 })}
                          >
                            + Origin
                          </Pill>
                          <Pill
                            title="Minimize rapid air-travel distance via nearest-neighbor TSP"
                            onClick={() => addOp({ op: "cad-optimize-toolpath" })}
                          >
                            + Optimize TSP
                          </Pill>
                          <Pill
                            title="Step-and-repeat 2x2 manufacturing panel"
                            onClick={() =>
                              addOp({ op: "cad-panelize", cols: 2, rows: 2, spacing_mm: 2 })
                            }
                          >
                            + Panel 2×2
                          </Pill>
                          <Pill
                            title="Apply +0.1mm kerf compensation offset"
                            onClick={() => addOp({ op: "cad-offset", distance_mm: 0.1 })}
                          >
                            + Kerf 0.1mm
                          </Pill>
                          <Pill
                            title="Rotate workpiece 90 degrees CCW around center"
                            onClick={() => addOp({ op: "cad-rotate", angle_deg: 90 })}
                          >
                            + Rotate 90°
                          </Pill>
                          <Pill
                            title="Mirror workpiece horizontally (e.g. bottom copper or vinyl)"
                            onClick={() => addOp({ op: "cad-mirror", axis: "x" })}
                          >
                            + Mirror X
                          </Pill>
                        </div>
                      </div>
                    )}

                    {selected.inspection.music && (
                      <div className="dock-row">
                        <span className="dock-label">Music & MIDI</span>
                        <div className="pill-list">
                          <Pill mono>
                            {selected.inspection.music.tempo_bpm.toFixed(0)} BPM ·{" "}
                            {selected.inspection.music.time_signature} ·{" "}
                            {selected.inspection.music.key_signature}
                          </Pill>
                          <Pill mono>
                            {selected.inspection.music.track_count} tracks ·{" "}
                            {selected.inspection.music.note_count} notes · poly{" "}
                            {selected.inspection.music.max_polyphony}
                          </Pill>
                          {selected.inspection.music.pitch_range && (
                            <Pill mono>{selected.inspection.music.pitch_range}</Pill>
                          )}
                          {selected.inspection.music.detected_chords &&
                            selected.inspection.music.detected_chords.length > 0 && (
                              <Pill mono title="Auto-detected chord progression">
                                {selected.inspection.music.detected_chords.slice(0, 6).join(" -> ")}
                              </Pill>
                            )}
                          <Pill mono>{selected.inspection.music.duration_secs.toFixed(2)}s</Pill>
                          <Pill
                            title="Transpose non-percussion notes and chords up +2 semitones"
                            onClick={() => addOp({ op: "music-transpose", semitones: 2 })}
                          >
                            + Transpose +2
                          </Pill>
                          <Pill
                            title="Set tempo to 140 BPM"
                            onClick={() => addOp({ op: "music-tempo", bpm: 140, scale: null })}
                          >
                            + 140 BPM
                          </Pill>
                          <Pill
                            title="Snap notes to 1/16 rhythmic grid"
                            onClick={() =>
                              addOp({ op: "music-quantize", grid_divisions: 16, strength: 1.0 })
                            }
                          >
                            + Quantize 1/16
                          </Pill>
                          <Pill
                            title="Add deterministic +/-12ms groove humanization"
                            onClick={() =>
                              addOp({ op: "music-humanize", timing_ms: 12, velocity_range: 10 })
                            }
                          >
                            + Humanize
                          </Pill>
                          <Pill
                            title="Strip MIDI channel 10 percussion tracks"
                            onClick={() =>
                              addOp({
                                op: "music-filter-tracks",
                                keep_tracks: [],
                                strip_tracks: [],
                                strip_percussion: true,
                              })
                            }
                          >
                            + Strip Drums
                          </Pill>
                          <Pill
                            title="Collapse all tracks into one unified multi-voice track"
                            onClick={() => addOp({ op: "music-merge" })}
                          >
                            + Merge Tracks
                          </Pill>
                          <Pill
                            title="Apply 33% triplet jazz swing on eighth notes"
                            onClick={() =>
                              addOp({ op: "music-swing", amount: 0.33, grid_divisions: 8 })
                            }
                          >
                            + Swing 33%
                          </Pill>
                          <Pill
                            title="Arpeggiate simultaneous chords upward in 1/16 steps"
                            onClick={() =>
                              addOp({ op: "music-arpeggiate", step_divisions: 16, direction: "up" })
                            }
                          >
                            + Arp Up 1/16
                          </Pill>
                        </div>
                      </div>
                    )}

                    {selected.inspection.archive && (
                      <div className="dock-row">
                        <span className="dock-label">
                          Archive ({selected.inspection.archive.entry_count} files ·{" "}
                          {selected.inspection.archive.container_format.toUpperCase()}
                          {selected.inspection.archive.package_name
                            ? ` · ${selected.inspection.archive.package_name}`
                            : ""}
                          )
                        </span>
                        <div className="pill-list">
                          <Pill
                            title="Strip .DS_Store, __MACOSX/, Thumbs.db, and ._ files"
                            onClick={() =>
                              addOp({
                                op: "archive-filter",
                                include: [],
                                exclude: [],
                                strip_junk: true,
                              })
                            }
                          >
                            + Strip OS Junk
                          </Pill>
                          <Pill
                            title="Sanitize unsafe paths, sort entries, zero timestamps for reproducible builds"
                            onClick={() =>
                              addOp({
                                op: "archive-normalize",
                                sort_entries: true,
                                zero_timestamps: true,
                                sanitize_paths: true,
                              })
                            }
                          >
                            + Normalize
                          </Pill>
                          <Pill
                            title="Remove byte-identical duplicate files by SHA-256"
                            onClick={() => addOp({ op: "archive-dedupe", by_content: true })}
                          >
                            + Dedupe SHA-256
                          </Pill>
                          <Pill
                            title="Strip 1 leading directory level"
                            onClick={() =>
                              addOp({ op: "archive-strip-prefix", prefix: null, levels: 1 })
                            }
                          >
                            + Strip 1 Level
                          </Pill>
                          <Pill
                            title="Embed deterministic export2-manifest.json with SHA-256 hashes"
                            onClick={() =>
                              addOp({ op: "archive-manifest", include_sha256: true })
                            }
                          >
                            + SHA-256 Manifest
                          </Pill>
                          <Pill
                            title="Recompress at maximum level 9"
                            onClick={() => addOp({ op: "archive-recompress", level: 9 })}
                          >
                            + Max L9
                          </Pill>
                          <Pill
                            title="Strip executable bits from all files (chmod 0644)"
                            onClick={() =>
                              addOp({ op: "archive-chmod", pattern: null, mode: 0o644 })
                            }
                          >
                            + Chmod 644
                          </Pill>
                        </div>
                      </div>
                    )}

                    {selected.inspection.web && (
                      <div className="dock-row">
                        <span className="dock-label">
                          Email &amp; Web ({selected.inspection.web.item_count} items ·{" "}
                          {selected.inspection.web.web_kind.toUpperCase()}
                          {selected.inspection.web.pii_findings > 0
                            ? ` · ${selected.inspection.web.pii_findings} PII`
                            : ""}
                          {selected.inspection.web.tracking_findings > 0
                            ? ` · ${selected.inspection.web.tracking_findings} trackers`
                            : ""}
                          {selected.inspection.web.p95_ms != null
                            ? ` · P95 ${Math.round(selected.inspection.web.p95_ms)}ms`
                            : ""}
                          {selected.inspection.web.auth_status
                            ? ` · AUTH ${selected.inspection.web.auth_status.toUpperCase()}`
                            : ""}
                          )
                        </span>
                        <div className="pill-list">
                          <Pill
                            title="Redact emails, Authorization/Cookie/Bearer tokens, and IPv4s"
                            onClick={() =>
                              addOp({
                                op: "web-redact-pii",
                                redact_emails: true,
                                redact_tokens: true,
                                redact_ips: true,
                              })
                            }
                          >
                            + Redact PII
                          </Pill>
                          <Pill
                            title="Strip tracking headers (Received, Cookie, User-Agent) and utm_* params"
                            onClick={() =>
                              addOp({
                                op: "web-strip-headers",
                                headers: [],
                                strip_tracking: true,
                              })
                            }
                          >
                            + Strip Trackers
                          </Pill>
                          <Pill
                            title="Remove MIME attachments from EML/MBOX/MHTML"
                            onClick={() =>
                              addOp({ op: "web-strip-attachments", keep_mime: [] })
                            }
                          >
                            + Strip Attachments
                          </Pill>
                          <Pill
                            title="Deduplicate messages, feed items, or URLs"
                            onClick={() => addOp({ op: "web-dedupe", by_url_or_id: true })}
                          >
                            + Dedupe
                          </Pill>
                          <Pill
                            title="Convert HTML bodies to clean plain text"
                            onClick={() => addOp({ op: "web-strip-html" })}
                          >
                            + Strip HTML
                          </Pill>
                          <Pill
                            title="Sort slowest or largest items first"
                            onClick={() =>
                              addOp({
                                op: "web-sort",
                                by:
                                  selected.inspection.web?.web_kind === "capture"
                                    ? "duration"
                                    : "date",
                                descending: true,
                              })
                            }
                          >
                            + Sort
                          </Pill>
                          <Pill
                            title="Canonicalize URLs (lowercase host, force HTTPS, strip trackers & fragments)"
                            onClick={() =>
                              addOp({
                                op: "web-canonicalize-urls",
                                strip_fragments: true,
                                force_https: true,
                              })
                            }
                          >
                            + Canonicalize URLs
                          </Pill>
                          <Pill
                            title="Extract unique HTTP/HTTPS links into a flat link inventory"
                            onClick={() =>
                              addOp({ op: "web-extract-links", unique_only: true })
                            }
                          >
                            + Extract Links
                          </Pill>
                        </div>
                      </div>
                    )}

                    {selected.inspection.log && (
                      <div className="dock-row">
                        <span className="dock-label">
                          Logs &amp; Telemetry ({selected.inspection.log.entry_count} entries ·{" "}
                          {selected.inspection.log.log_kind.toUpperCase()}
                          {selected.inspection.log.error_count > 0
                            ? ` · ${selected.inspection.log.error_count} errors`
                            : ""}
                          {selected.inspection.log.pii_findings > 0
                            ? ` · ${selected.inspection.log.pii_findings} PII`
                            : ""}
                          {selected.inspection.log.p95_ms != null
                            ? ` · P95 ${Math.round(selected.inspection.log.p95_ms)}ms`
                            : ""}
                          {(selected.inspection.log.trace_count ?? 0) > 0
                            ? ` · ${selected.inspection.log.trace_count} traces`
                            : ""}
                          {selected.inspection.log.critical_path_ms != null &&
                          selected.inspection.log.log_kind === "trace"
                            ? ` · crit ${Math.round(selected.inspection.log.critical_path_ms)}ms`
                            : ""}
                          {(selected.inspection.log.pattern_clusters?.length ?? 0) > 0
                            ? ` · ${selected.inspection.log.pattern_clusters!.length} patterns`
                            : ""}
                          )
                        </span>
                        <div className="pill-list">
                          <Pill
                            title="Redact emails, Bearer/API/password tokens, and IPv4 addresses"
                            onClick={() =>
                              addOp({
                                op: "log-redact-pii",
                                redact_emails: true,
                                redact_tokens: true,
                                redact_ips: true,
                              })
                            }
                          >
                            + Redact PII
                          </Pill>
                          <Pill
                            title="Keep only ERROR and FATAL entries"
                            onClick={() =>
                              addOp({
                                op: "log-filter",
                                min_severity: "error",
                                service: null,
                                query: null,
                                min_status: null,
                                max_status: null,
                              })
                            }
                          >
                            + Errors Only
                          </Pill>
                          <Pill
                            title="Deduplicate repeated logs or sum identical flamegraph stacks"
                            onClick={() => addOp({ op: "log-dedupe" })}
                          >
                            + Dedupe / Collapse
                          </Pill>
                          <Pill
                            title="Sort slowest spans or hottest stacks first"
                            onClick={() =>
                              addOp({ op: "log-sort", by: "duration", descending: true })
                            }
                          >
                            + Slowest First
                          </Pill>
                          <Pill
                            title="Extract inline key=value tokens into structured fields"
                            onClick={() =>
                              addOp({ op: "log-extract-fields", keep_fields: [] })
                            }
                          >
                            + Extract Fields
                          </Pill>
                          <Pill
                            title="Downsample 1 in 5 entries while preserving all errors"
                            onClick={() =>
                              addOp({ op: "log-sample", every_n: 5, keep_errors: true })
                            }
                          >
                            + Sample 1/5
                          </Pill>
                          <Pill
                            title="Mask IPv4 host octets (/24) while keeping subnet correlation"
                            onClick={() =>
                              addOp({ op: "log-anonymize-ip", ipv4_prefix_bits: 24 })
                            }
                          >
                            + Mask /24 IPs
                          </Pill>
                          <Pill
                            title="Order trace spans by parent-child hierarchy"
                            onClick={() =>
                              addOp({ op: "log-correlate-trace", trace_id: null })
                            }
                          >
                            + Trace Tree
                          </Pill>
                          <Pill
                            title="Collapse noisy logs into Drain-style templates"
                            onClick={() =>
                              addOp({ op: "log-cluster-patterns", min_count: 1 })
                            }
                          >
                            + Cluster Patterns
                          </Pill>
                        </div>
                      </div>
                    )}

                    {selected.inspection.security && (
                      <div className="dock-row">
                        <span className="dock-label">
                          Security ({selected.inspection.security.sec_kind.toUpperCase()} ·{" "}
                          {selected.inspection.security.item_count} items
                          {selected.inspection.security.private_key_count > 0
                            ? ` · ${selected.inspection.security.private_key_count} priv`
                            : ""}
                          {selected.inspection.security.expired_count > 0
                            ? ` · ${selected.inspection.security.expired_count} expired`
                            : ""}
                          {selected.inspection.security.weak_findings.length > 0
                            ? ` · ${selected.inspection.security.weak_findings.length} weak`
                            : ""}
                          )
                        </span>
                        <div className="pill-list">
                          <Pill onClick={() => addOp({ op: "sec-strip-private-keys" })}>
                            + Strip Private Keys
                          </Pill>
                          <Pill onClick={() => addOp({ op: "sec-filter-expired", now_epoch_secs: null })}>
                            + Drop Expired
                          </Pill>
                          <Pill onClick={() => addOp({ op: "sec-redact-claims" })}>
                            + Redact Claims
                          </Pill>
                          <Pill onClick={() => addOp({ op: "sec-normalize" })}>
                            + Normalize
                          </Pill>
                        </div>
                      </div>
                    )}

                    {selected.inspection.network && (
                      <div className="dock-row">
                        <span className="dock-label">
                          Network ({selected.inspection.network.net_kind.toUpperCase()} ·{" "}
                          {selected.inspection.network.record_count} records
                          {selected.inspection.network.total_bytes > 0
                            ? ` · ${selected.inspection.network.total_bytes} B`
                            : ""}
                          {selected.inspection.network.ip_findings > 0
                            ? ` · ${selected.inspection.network.ip_findings} IPs`
                            : ""}
                          {selected.inspection.network.insecure_findings.length > 0
                            ? ` · ${selected.inspection.network.insecure_findings.length} insecure`
                            : ""}
                          )
                        </span>
                        <div className="pill-list">
                          <Pill onClick={() => addOp({ op: "net-anonymize-ip", ipv4_prefix_bits: 24 })}>
                            + Mask /24 IPs
                          </Pill>
                          <Pill onClick={() => addOp({ op: "net-strip-payload" })}>
                            + Strip L7 Payload
                          </Pill>
                          <Pill onClick={() => addOp({ op: "net-dedupe" })}>
                            + Aggregate Flows
                          </Pill>
                          <Pill onClick={() => addOp({ op: "net-sort", by: "bytes", descending: true })}>
                            + Largest First
                          </Pill>
                        </div>
                      </div>
                    )}

                    {selected.inspection.med && (
                      <div className="dock-row">
                        <span className="dock-label">
                          Healthcare ({selected.inspection.med.med_kind}
                          {selected.inspection.med.modality
                            ? ` · ${selected.inspection.med.modality}`
                            : ""}
                          {selected.inspection.med.patient_count > 0
                            ? ` · ${selected.inspection.med.patient_count} pat`
                            : ""}
                          {selected.inspection.med.observation_count > 0
                            ? ` · ${selected.inspection.med.observation_count} obs`
                            : ""}
                          {selected.inspection.med.abnormal_count > 0
                            ? ` (${selected.inspection.med.abnormal_count} abn)`
                            : ""}
                          {selected.inspection.med.channel_count > 0
                            ? ` · ${selected.inspection.med.channel_count} ch`
                            : ""}
                          {selected.inspection.med.sample_rate_hz != null
                            ? ` @ ${selected.inspection.med.sample_rate_hz.toFixed(0)}Hz`
                            : ""}
                          {selected.inspection.med.volume_dims.length > 0
                            ? ` · ${selected.inspection.med.volume_dims.join("x")}`
                            : ""}
                          {selected.inspection.med.window_level != null
                            ? ` · WL ${selected.inspection.med.window_level[0]}/${selected.inspection.med.window_level[1]}`
                            : ""}
                          {selected.inspection.med.dicom_private_tag_count > 0
                            ? ` · ${selected.inspection.med.dicom_private_tag_count} priv`
                            : ""}
                          {selected.inspection.med.phi_findings.length > 0
                            ? ` · ${selected.inspection.med.phi_findings.length} PHI`
                            : " · Safe Harbor"}
                          )
                        </span>
                        <div className="pill-list">
                          <Pill onClick={() => addOp({ op: "med-deidentify-hipaa" })}>
                            + HIPAA De-ID
                          </Pill>
                          {selected.inspection.med.observation_count > 0 && (
                            <>
                              <Pill onClick={() => addOp({ op: "med-normalize-units" })}>
                                + Normalize SI/UCUM
                              </Pill>
                              <Pill onClick={() => addOp({ op: "med-flag-abnormal" })}>
                                + Flag Abnormal
                              </Pill>
                            </>
                          )}
                          {selected.inspection.med.channel_count > 0 && (
                            <Pill onClick={() => addOp({ op: "med-resample-signal", target_hz: 250 })}>
                              + Resample 250Hz
                            </Pill>
                          )}
                          {selected.inspection.med.volume_dims.length > 0 && (
                            <Pill onClick={() => addOp({ op: "med-window-level", center: 40, width: 400 })}>
                              + Window/Level
                            </Pill>
                          )}
                          <Pill onClick={() => addOp({ op: "med-strip-notes" })}>
                            + Strip Private/Notes
                          </Pill>
                        </div>
                      </div>
                    )}

                    {selected.inspection.game && (
                      <div className="dock-row">
                        <span className="dock-label">
                          Game Dev ({selected.inspection.game.game_kind}
                          {selected.inspection.game.dimensions.length > 0
                            ? ` · ${selected.inspection.game.dimensions.join("x")}`
                            : ""}
                          {selected.inspection.game.voxel_count > 0
                            ? ` · ${selected.inspection.game.voxel_count} vox`
                            : ""}
                          {selected.inspection.game.bone_count > 0
                            ? ` · ${selected.inspection.game.bone_count} bones`
                            : ""}
                          {selected.inspection.game.frame_count > 0
                            ? ` · ${selected.inspection.game.frame_count}f`
                            : ""}
                          {selected.inspection.game.fps != null
                            ? ` @ ${selected.inspection.game.fps.toFixed(0)}fps`
                            : ""}
                          {selected.inspection.game.layer_count > 0
                            ? ` · ${selected.inspection.game.layer_count} layers`
                            : ""}
                          {selected.inspection.game.hidden_layer_count > 0
                            ? ` (${selected.inspection.game.hidden_layer_count} hidden)`
                            : ""}
                          {selected.inspection.game.region_count > 0
                            ? ` · ${selected.inspection.game.region_count} regions`
                            : ""}
                          {selected.inspection.game.material_count > 0
                            ? ` · ${selected.inspection.game.material_count} mats`
                            : ""}
                          {selected.inspection.game.node_count > 0
                            ? ` · ${selected.inspection.game.node_count} nodes`
                            : ""}
                          {selected.inspection.game.ref_issues.length > 0
                            ? ` · ${selected.inspection.game.ref_issues.length} ref warn`
                            : " · Ship Ready"}
                          )
                        </span>
                        <div className="pill-list">
                          {selected.inspection.game.hidden_layer_count > 0 && (
                            <Pill onClick={() => addOp({ op: "game-strip-hidden-layers" })}>
                              + Strip Hidden Layers
                            </Pill>
                          )}
                          {selected.inspection.game.voxel_count > 0 && (
                            <>
                              <Pill onClick={() => addOp({ op: "game-scale-voxels", factor: 0.5 })}>
                                + Scale 0.5x
                              </Pill>
                              <Pill onClick={() => addOp({ op: "game-quantize-palette", max_colors: 16 })}>
                                + Quantize 16c
                              </Pill>
                            </>
                          )}
                          {selected.inspection.game.frame_count > 0 && (
                            <Pill onClick={() => addOp({ op: "game-resample-mocap", target_fps: 30 })}>
                              + Resample 30fps
                            </Pill>
                          )}
                          {selected.inspection.game.material_count > 0 && (
                            <Pill onClick={() => addOp({ op: "game-normalize-pbr" })}>
                              + Normalize PBR
                            </Pill>
                          )}
                          <Pill onClick={() => addOp({ op: "game-prune-unused" })}>
                            + Prune Unused
                          </Pill>
                          <Pill onClick={() => addOp({ op: "game-sort", by: "name", descending: false })}>
                            + Sort
                          </Pill>
                        </div>
                      </div>
                    )}

                    {selected.inspection.telemetry && (
                      <div className="dock-row">
                        <span className="dock-label">
                          Robotics &amp; Telemetry ({selected.inspection.telemetry.telemetry_kind}
                          {selected.inspection.telemetry.message_count > 0
                            ? ` · ${selected.inspection.telemetry.message_count} msgs`
                            : ""}
                          {selected.inspection.telemetry.signal_count > 0
                            ? ` · ${selected.inspection.telemetry.signal_count} sigs`
                            : ""}
                          {selected.inspection.telemetry.link_count > 0
                            ? ` · ${selected.inspection.telemetry.link_count} links / ${selected.inspection.telemetry.joint_count} joints`
                            : ""}
                          {selected.inspection.telemetry.waypoint_count > 0
                            ? ` · ${selected.inspection.telemetry.waypoint_count} pts`
                            : ""}
                          {selected.inspection.telemetry.duration_sec > 0
                            ? ` · ${selected.inspection.telemetry.duration_sec.toFixed(2)}s`
                            : ""}
                          {selected.inspection.telemetry.sample_rate_hz != null
                            ? ` @ ${selected.inspection.telemetry.sample_rate_hz.toFixed(1)} Hz`
                            : ""}
                          {selected.inspection.telemetry.error_count > 0
                            ? ` · ${selected.inspection.telemetry.error_count} err`
                            : ""}
                          {selected.inspection.telemetry.gps_pii_count > 0
                            ? ` · ${selected.inspection.telemetry.gps_pii_count} gps pii`
                            : ""}
                          {selected.inspection.telemetry.robot_issues.length > 0
                            ? ` · ${selected.inspection.telemetry.robot_issues.length} safety warn`
                            : ""})
                        </span>
                        <div className="pill-list">
                          {selected.inspection.telemetry.error_count > 0 && (
                            <Pill onClick={() => addOp({ op: "telem-strip-errors" })}>
                              + Strip Errors
                            </Pill>
                          )}
                          {selected.inspection.telemetry.gps_pii_count > 0 && (
                            <Pill
                              onClick={() =>
                                addOp({
                                  op: "telem-anonymize-gps",
                                  precision_decimals: 2,
                                  shift_lat: 0,
                                  shift_lon: 0,
                                })
                              }
                            >
                              + Mask GPS PII
                            </Pill>
                          )}
                          {selected.inspection.telemetry.robot_issues.length > 0 && (
                            <Pill
                              title={selected.inspection.telemetry.robot_issues.join("; ")}
                              onClick={() => addOp({ op: "telem-audit-robot" })}
                            >
                              + Repair URDF/SDF
                            </Pill>
                          )}
                          {selected.inspection.telemetry.waypoint_count > 0 && (
                            <Pill
                              onClick={() =>
                                addOp({
                                  op: "telem-clamp-limits",
                                  max_altitude_m: 120,
                                  max_speed_mps: 12,
                                  max_effort: null,
                                })
                              }
                            >
                              + Clamp 120m
                            </Pill>
                          )}
                          <Pill onClick={() => addOp({ op: "telem-rebase-time", start_sec: 0 })}>
                            + Rebase t=0
                          </Pill>
                          <Pill onClick={() => addOp({ op: "telem-normalize-units" })}>
                            + SI Units
                          </Pill>
                          {selected.inspection.telemetry.preview_items.slice(0, 4).map((item, idx) => (
                            <Pill
                              key={`${item.name}-${idx}`}
                              mono
                              title={`Filter to ${item.name} (${item.detail})`}
                              onClick={() =>
                                addOp({
                                  op: "telem-filter-ids",
                                  can_ids: item.name.startsWith("0x") ? [item.name] : [],
                                  topics: item.name.startsWith("/") ? [item.name] : [],
                                  query:
                                    !item.name.startsWith("0x") && !item.name.startsWith("/")
                                      ? item.name
                                      : "",
                                })
                              }
                            >
                              {item.name}
                            </Pill>
                          ))}
                        </div>
                      </div>
                    )}

                    {selected.inspection.colors.length > 0 && (
                      <div className="dock-row">
                        <span className="dock-label">Colors</span>
                        <div className="pill-list">
                          {selected.inspection.colors.map((hex) => (
                            <Pill
                              key={hex}
                              mono
                              swatch={hex}
                              title={`Click to recolor ${hex} -> #1d4ed8`}
                              onClick={() =>
                                addOp({
                                  op: "recolor",
                                  from: hex,
                                  to: "#1d4ed8",
                                  tolerance: 0.25,
                                })
                              }
                            >
                              {hex}
                            </Pill>
                          ))}
                        </div>
                      </div>
                    )}
                  </div>
                </>
              )}
            </section>

            {/* Right rail: Pipeline */}
            <aside className="rail-right">
              <div className="panel-header">
                <span>
                  Pipeline{" "}
                  <span className="num" style={{ color: "var(--ink-muted)", fontWeight: 500 }}>
                    ({activeOps.length})
                  </span>
                </span>
                <div style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                  <div className="mini-toggle" role="group" aria-label="Pipeline display mode">
                    <button
                      type="button"
                      className={pipelineView === "list" ? "active" : ""}
                      onClick={() => setPipelineView("list")}
                    >
                      List
                    </button>
                    <button
                      type="button"
                      className={pipelineView === "graph" ? "active" : ""}
                      onClick={() => setPipelineView("graph")}
                    >
                      Graph
                    </button>
                  </div>
                  {steps.length > 0 && (
                    <Button variant="ghost" size="sm" onClick={clearSteps}>
                      Clear
                    </Button>
                  )}
                  <Popover
                    align="end"
                    role="menu"
                    ariaLabel="Add pipeline step"
                    estimatedWidth={256}
                    estimatedHeight={360}
                    className="add-step-menu"
                    trigger={({ ref, open, toggle }) => (
                      <Button ref={ref} size="sm" aria-expanded={open} aria-haspopup="menu" onClick={toggle}>
                        <PlusIcon size={12} />
                        Step
                      </Button>
                    )}
                  >
                    {({ close }) => (
                      <div>
                        {(["Structure", "Color", "Geometry", "Photo & Print", "Documents", "Data", "Localization", "Geospatial", "Scientific & Bio", "CAD & CAM", "AI & ML", "Healthcare & Medical", "Game Dev", "Robotics & Telemetry", "Video", "Subtitles", "Audio", "Apple ML", "Output"] as const).map((group) => (
                          <div key={group}>
                            <div className="popover-group-title">{group}</div>
                            {OP_CATALOG.filter((item) => item.group === group).map((item) => (
                              <button
                                key={item.key}
                                type="button"
                                role="menuitem"
                                className="popover-item"
                                onClick={() => {
                                  addOp(item.create());
                                  close();
                                }}
                              >
                                <OpIcon kind={item.key} />
                                <div>
                                  <div style={{ fontWeight: 550, fontSize: 12 }}>{item.label}</div>
                                  <div className="popover-item-desc">{item.desc}</div>
                                </div>
                              </button>
                            ))}
                          </div>
                        ))}
                      </div>
                    )}
                  </Popover>
                </div>
              </div>

              {/* Multi-Rule IFTTT Router Strip (shown automatically once 2+ rules exist) */}
              {rules.length > 1 && (
                <div className="rule-router-bar">
                  <div className="rule-tab-list" role="tablist" aria-label="Recipe rules">
                    {rules.map((r) => (
                      <button
                        key={r.id}
                        type="button"
                        role="tab"
                        aria-selected={r.id === activeRule.id}
                        className={`rule-tab-chip ${r.id === activeRule.id ? "active" : ""}`}
                        onClick={() => setActiveRuleId(r.id)}
                      >
                        <span>{r.name}</span>
                        {r.formats.length > 0 && (
                          <span className="mono" style={{ opacity: 0.72, fontSize: 9.5 }}>
                            {r.formats.map((f) => f.toUpperCase()).join("/")}
                          </span>
                        )}
                      </button>
                    ))}
                    <button
                      type="button"
                      className="rule-tab-add"
                      title="Add conditional IFTTT rule"
                      onClick={addNewRule}
                    >
                      + Rule
                    </button>
                  </div>
                  <div className="rule-fmt-strip">
                    <span style={{ fontSize: 10.5, color: "var(--e2-ink-muted)" }}>Match:</span>
                    {(["png", "svg", "glb", "lottie"] as Format[]).map((fmt) => {
                      const on = activeRule.formats.includes(fmt);
                      return (
                        <button
                          key={fmt}
                          type="button"
                          className={`when-chip ${on ? "active" : ""}`}
                          style={{ padding: "1px 6px", fontSize: 10 }}
                          onClick={() =>
                            patchActiveRule((r) => ({
                              ...r,
                              formats: on
                                ? r.formats.filter((x) => x !== fmt)
                                : [...r.formats, fmt],
                            }))
                          }
                        >
                          {fmt.toUpperCase()}
                        </button>
                      );
                    })}
                    <button
                      type="button"
                      className="watch-suggest-link"
                      style={{ marginLeft: "auto", fontSize: 10.5 }}
                      onClick={deleteActiveRule}
                    >
                      Delete
                    </button>
                  </div>
                </div>
              )}

              <div className="pipeline-body">
                {pipelineView === "graph" ? (
                  <Suspense fallback={<div className="pipeline-empty">Loading pipeline graph...</div>}>
                    <PipelineGraph
                      selected={selected}
                      ruleName={activeRule.name}
                      ruleFormats={activeRule.formats}
                      whenTriggers={whenTriggers}
                      steps={steps}
                      soloStepIndex={soloStepIndex}
                      onSelectSoloStep={setSoloStepIndex}
                      onToggleStep={toggleStep}
                      targetFormat={effectiveTarget}
                      fanoutBranches={fanoutBranches}
                      preview={preview}
                    />
                  </Suspense>
                ) : (
                  <div className="pipeline-stack">
                    {steps.length === 0 ? (
                      <div className="pipeline-empty">
                        Convert directly, or add an operation below / press <kbd className="topbar-kbd">⌘K</kbd>.
                      </div>
                    ) : (
                      steps.map((step, index) => (
                        <OperationEditor
                          key={step.id}
                          step={step}
                          index={index}
                          total={steps.length}
                          assetColors={selected?.inspection.colors ?? []}
                          canPickCanvas={Boolean(preview?.beforeDataUrl || selected?.previewDataUrl)}
                          onRequestCanvasPick={(field) => {
                            setPreviewLayout("split");
                            setPickingColor({ stepId: step.id, field });
                          }}
                          onChange={(next) => updateStepOp(step.id, next)}
                          onToggle={() => toggleStep(step.id)}
                          onMove={(delta) => moveStep(index, delta)}
                          onRemove={() => removeStep(step.id)}
                        />
                      ))
                    )}
                  </div>
                )}

                <div className="quick-add-section">
                  <span className="quick-add-label">
                    Quick add for {selected ? selected.inspection.format.toUpperCase() : "assets"}
                  </span>
                  <div className="add-op-grid">
                    {quickOps.map((item) => (
                      <Button key={item.key} size="sm" onClick={() => addOp(item.create())}>
                        <OpIcon kind={item.key} />
                        {item.label
                          .replace(" / Nodes", "")
                          .replace(" (Hullyeah)", "")
                          .replace(" (Sobel)", "")
                          .replace(" & Quantize", "")
                          .replace(" Screen", "")}
                      </Button>
                    ))}
                  </div>
                </div>

                {/* Progressive Disclosure: Automation (IFTTT rules, when triggers, fan-out) */}
                <div className="automation-disclosure">
                  <button
                    type="button"
                    className="automation-disclosure-trigger"
                    aria-expanded={automationOpen}
                    onClick={() => setAutomationOpen((open) => !open)}
                  >
                    <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                      <span>Automation (IFTTT)</span>
                      {activeAutomationCount > 0 && (
                        <Badge tone="accent">{activeAutomationCount} active</Badge>
                      )}
                    </span>
                    {automationOpen ? <ChevronUpIcon size={13} /> : <ChevronDownIcon size={13} />}
                  </button>

                  {automationOpen && (
                    <div className="automation-disclosure-body">
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
                        <span className="quick-add-label">When trigger</span>
                        <div style={{ display: "inline-flex", alignItems: "center", gap: 8 }}>
                          {activeWhenCount > 0 && (
                            <button
                              type="button"
                              className="watch-suggest-link"
                              onClick={() => setWhenTriggers(DEFAULT_WHEN_TRIGGERS)}
                            >
                              Reset
                            </button>
                          )}
                          <button
                            type="button"
                            className="watch-suggest-link"
                            onClick={addNewRule}
                          >
                            + Add Rule
                          </button>
                        </div>
                      </div>
                      <div className="when-chip-grid" role="group" aria-label="Metadata trigger conditions">
                        <button
                          type="button"
                          className={`when-chip ${whenTriggers.hasHiddenLayers ? "active" : ""}`}
                          onClick={() =>
                            setWhenTriggers((w) => ({ ...w, hasHiddenLayers: !w.hasHiddenLayers }))
                          }
                        >
                          Hidden layers
                        </button>
                        <button
                          type="button"
                          className={`when-chip ${whenTriggers.minWidth ? "active" : ""}`}
                          onClick={() =>
                            setWhenTriggers((w) => ({ ...w, minWidth: w.minWidth ? null : 1024 }))
                          }
                        >
                          Width ≥ 1024px
                        </button>
                        <button
                          type="button"
                          className={`when-chip ${whenTriggers.hasAnimations ? "active" : ""}`}
                          onClick={() =>
                            setWhenTriggers((w) => ({ ...w, hasAnimations: !w.hasAnimations }))
                          }
                        >
                          Animated
                        </button>
                        <button
                          type="button"
                          className={`when-chip ${whenTriggers.containsColor ? "active" : ""}`}
                          onClick={() =>
                            setWhenTriggers((w) => ({
                              ...w,
                              containsColor: w.containsColor
                                ? null
                                : (selected?.inspection.colors[0] ?? "#ff0000"),
                            }))
                          }
                        >
                          {whenTriggers.containsColor && (
                            <span
                              className="e2-swatch-dot"
                              style={{ background: whenTriggers.containsColor }}
                            />
                          )}
                          {whenTriggers.containsColor ? `Has ${whenTriggers.containsColor}` : "Has color"}
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              </div>

              <div className="export-footer">
                <div>
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      marginBottom: 6,
                    }}
                  >
                    <span className="field-label">Export format</span>
                    <Popover
                      align="end"
                      role="menu"
                      ariaLabel="Add fan-out output"
                      estimatedWidth={210}
                      estimatedHeight={220}
                      className="add-step-menu"
                      trigger={({ ref, open, toggle }) => (
                        <button
                          ref={ref}
                          type="button"
                          className="watch-suggest-link"
                          aria-expanded={open}
                          aria-haspopup="menu"
                          onClick={toggle}
                        >
                          {fanoutBranches.length > 0
                            ? `Fan-out (${1 + fanoutBranches.length})`
                            : "+ Fan-out"}
                        </button>
                      )}
                    >
                      {({ close }) => (
                        <div>
                          <div className="popover-group-title">Add multi-output branch</div>
                          {FANOUT_PRESETS.map((preset) => (
                            <button
                              key={preset.label}
                              type="button"
                              role="menuitem"
                              className="popover-item"
                              onClick={() => {
                                setFanoutBranches((prev) => [
                                  ...prev,
                                  { ...preset, id: `fo-${Date.now()}-${Math.random().toString(36).slice(2, 5)}` },
                                ]);
                                close();
                              }}
                            >
                              <ExportIcon size={13} />
                              <div>
                                <div style={{ fontWeight: 550, fontSize: 12 }}>{preset.label}</div>
                                <div className="popover-item-desc mono">
                                  {"{stem}"}
                                  {preset.suffix}.{preset.format}
                                  {preset.width ? ` · ${preset.width}px` : ""}
                                </div>
                              </div>
                            </button>
                          ))}
                        </div>
                      )}
                    </Popover>
                  </div>

                  {/* Smart 4-pill Format Picker + Searchable Overflow Popover */}
                  <div className="smart-format-bar">
                    {targetFormatPicker.primary.map((fmt) => (
                      <button
                        key={fmt}
                        type="button"
                        className={`smart-fmt-pill ${effectiveTarget === fmt ? "active" : ""}`}
                        onClick={() => setTargetFormat(fmt)}
                      >
                        {fmt.toUpperCase()}
                      </button>
                    ))}
                    {targetFormatPicker.overflow.length > 0 && (
                      <Popover
                        align="end"
                        role="dialog"
                        ariaLabel="All compatible target formats"
                        estimatedWidth={268}
                        estimatedHeight={290}
                        className="format-overflow-popover"
                        trigger={({ ref, open, toggle }) => (
                          <button
                            ref={ref}
                            type="button"
                            className="smart-fmt-more"
                            aria-expanded={open}
                            aria-haspopup="dialog"
                            onClick={() => {
                              setFormatQuery("");
                              toggle();
                            }}
                          >
                            +{targetFormatPicker.overflow.length} ▾
                          </button>
                        )}
                      >
                        {({ close }) => {
                          const q = formatQuery.trim().toLowerCase();
                          const list = targetFormatPicker.allTargets.filter(
                            (f) => !q || f.toLowerCase().includes(q),
                          );
                          return (
                            <div className="format-overflow-inner">
                              <Input
                                value={formatQuery}
                                placeholder="Search target format (e.g. ktx2, usdz, tsx)…"
                                style={{ height: 26, fontSize: 11.5 }}
                                onChange={(e) => setFormatQuery(e.target.value)}
                              />
                              <div className="format-overflow-grid">
                                {list.map((fmt) => (
                                  <button
                                    key={fmt}
                                    type="button"
                                    className={`smart-fmt-pill ${effectiveTarget === fmt ? "active" : ""}`}
                                    onClick={() => {
                                      setTargetFormat(fmt);
                                      close();
                                    }}
                                  >
                                    {fmt.toUpperCase()}
                                  </button>
                                ))}
                              </div>
                              <button
                                type="button"
                                className="watch-suggest-link"
                                style={{ alignSelf: "flex-start", fontSize: 11 }}
                                onClick={() => {
                                  close();
                                  setMatrixOpen(true);
                                }}
                              >
                                Browse all 116 formats →
                              </button>
                            </div>
                          );
                        }}
                      </Popover>
                    )}
                  </div>
                  {fanoutBranches.length > 0 && (
                    <div className="fanout-chip-list">
                      {fanoutBranches.map((branch) => (
                        <span key={branch.id} className="fanout-chip mono">
                          +{branch.format.toUpperCase()}
                          {branch.width ? ` ${branch.width}px` : ""}
                          <button
                            type="button"
                            aria-label={`Remove ${branch.label}`}
                            onClick={() =>
                              setFanoutBranches((prev) => prev.filter((b) => b.id !== branch.id))
                            }
                          >
                            <CloseIcon size={10} />
                          </button>
                        </span>
                      ))}
                    </div>
                  )}
                </div>

                {(effectiveTarget === "jpeg" || effectiveTarget === "webp") && (
                  <div className="field-group">
                    <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12 }}>
                      <span className="field-label">Quality</span>
                      <span className="num">{quality}</span>
                    </div>
                    <Slider
                      ariaLabel="Export quality"
                      min={10}
                      max={100}
                      step={1}
                      defaultValue={88}
                      value={quality}
                      onChange={setQuality}
                    />
                  </div>
                )}

                <div style={{ display: "flex", gap: 6 }}>
                  <Button
                    variant="primary"
                    style={{ flex: 1, justifyContent: "center" }}
                    disabled={!selected}
                    onClick={() => void handleExportSelected()}
                  >
                    <ExportIcon size={13} />
                    {fanoutBranches.length > 0
                      ? `Export ZIP (${1 + fanoutBranches.length})`
                      : `Export as ${effectiveTarget.toUpperCase()}`}
                  </Button>
                  {assets.length > 0 && (
                    <Button
                      onClick={() => setBatchMatrixOpen(true)}
                      title="Preview live batch output matrix (before/after bytes & engines)"
                    >
                      Matrix
                    </Button>
                  )}
                  {assets.length > 1 && (
                    <Button
                      disabled={batchBusy}
                      onClick={() => void handleExportAll()}
                      title="Export all queued assets as a single ZIP bundle with SHA-256 receipt"
                    >
                      {batchBusy ? "Zipping…" : `ZIP All (${assets.length})`}
                    </Button>
                  )}
                </div>
              </div>
            </aside>
          </main>
        )}

        {view === "combine" && (
          <Suspense fallback={<main className="single-page"><p className="muted">Loading Combine studio...</p></main>}>
            <CombineView
              assets={assets}
              onLoadAllSamples={loadAllSamples}
              onNotify={(text, tone) => toast.push(text, { tone })}
            />
          </Suspense>
        )}

        {view === "audit" && (
          <Suspense fallback={<main className="single-page"><p className="muted">Loading Audit view...</p></main>}>
            <AuditView
              assets={assets}
              onLoadAllSamples={loadAllSamples}
              onApplyFixedAssets={handleApplyFixedAssets}
              onNotify={(text, tone) => toast.push(text, { tone })}
            />
          </Suspense>
        )}

        {view === "watch" && (
          <main className="single-page">
            <div className="ds-hero">
              <h1 className="page-title">Watch Folder</h1>
            </div>

            {error && <div className="error-banner">{error}</div>}

            <div className="watch-flow">
              <FolderPicker
                id="watch-in"
                label="Input folder to watch"
                role="input"
                value={watchDir}
                placeholder="/path/to/incoming-assets"
                disabled={watchStatus.running}
                badge={
                  watchDir
                    ? watchMeta.fileCount != null
                      ? `${watchMeta.fileCount} assets`
                      : "Ready"
                    : "Not set"
                }
                badgeTone={watchDir ? "ok" : "neutral"}
                hint={
                  <span>
                    {watchMeta.source === "fs-access"
                      ? "Connected via Finder · live polling ready"
                      : watchMeta.source === "tauri"
                        ? "Native OS filesystem watch"
                        : "Choose a folder via Finder, drop files, or paste a path"}
                  </span>
                }
                onChange={(val) => {
                  setWatchDir(val);
                  setWatchMeta({ source: "manual" });
                }}
                onClear={() => {
                  setWatchDir("");
                  setWatchMeta({ source: "manual" });
                }}
                onPick={handlePickWatchFolder}
                onDropFolder={(files) => {
                  const first = files[0] as File & { webkitRelativePath?: string };
                  const rel = first?.webkitRelativePath ?? "";
                  const folderName = rel.includes("/") ? rel.split("/")[0] : first?.name ?? "dropped-folder";
                  setWatchDir(folderName);
                  setWatchMeta({ source: "webkitdirectory", fileCount: files.length });
                  toast.push(`Dropped "${folderName}" (${files.length} items)`, { tone: "ok" });
                }}
              />

              <div className="watch-flow-arrow" aria-hidden="true">
                →
              </div>

              <FolderPicker
                id="watch-out"
                label="Output folder"
                role="output"
                value={outputDir}
                placeholder="/path/to/exported-assets"
                disabled={watchStatus.running}
                badge={outputDir ? (outputMeta.source === "fs-access" ? "Writable" : "Ready") : "Not set"}
                badgeTone={outputDir ? "accent" : "neutral"}
                hint={
                  !outputDir && watchDir ? (
                    <>
                      <span>Where processed exports will be written</span>
                      <button
                        type="button"
                        className="watch-suggest-link"
                        onClick={() => {
                          setOutputDir(`${watchDir.replace(/\/+$/, "")}/exported`);
                          setOutputMeta({ source: "manual" });
                        }}
                      >
                        Use {watchDir.split(/[\\/]/).pop()}/exported
                      </button>
                    </>
                  ) : (
                    <span>
                      {outputMeta.source === "fs-access"
                        ? "Connected via Finder · direct file write enabled"
                        : `Exports as ${effectiveTarget.toUpperCase()} (${activeOps.length} active ops)`}
                    </span>
                  )
                }
                onChange={(val) => {
                  setOutputDir(val);
                  setOutputMeta({ source: "manual" });
                }}
                onClear={() => {
                  setOutputDir("");
                  setOutputMeta({ source: "manual" });
                }}
                onPick={handlePickOutputFolder}
              />
            </div>

            <div className={`status-banner ${watchStatus.running ? "live" : ""}`}>
              <div>
                <div className="status-title-row">
                  <span
                    className={`status-dot ${watchStatus.running ? "live" : ""}`}
                    aria-hidden="true"
                  />
                  <strong>{watchStatus.running ? "Watching live" : "Watcher idle"}</strong>
                </div>
                <div style={{ fontSize: 12, color: "var(--ink-secondary)", marginTop: 2 }}>
                  {watchStatus.running
                    ? `${watchStatus.watchDir} → ${watchStatus.outputDir}`
                    : `Active rule: ${activeOps.length} operations → ${effectiveTarget.toUpperCase()}`}
                </div>
              </div>
              <div style={{ display: "inline-flex", gap: 6 }}>
                <Button
                  disabled={!watchDir.trim() || !outputDir.trim()}
                  onClick={() => {
                    const entry: WatchRuleBinding = {
                      id: `wr-${Date.now()}`,
                      name: `${watchDir.split(/[\\/]/).pop() || "watch"} → ${effectiveTarget.toUpperCase()}`,
                      inputDir: watchDir.trim(),
                      outputDir: outputDir.trim(),
                      opsCount: activeOps.length,
                      targetFormat: effectiveTarget,
                    };
                    setWatchBindings((prev) => [entry, ...prev].slice(0, 12));
                    toast.push(`Added "${entry.name}" to Multi-Folder Watch`, { tone: "ok" });
                  }}
                >
                  <PlusIcon size={13} /> Add to Multi-Watch
                </Button>
                <Button variant={watchStatus.running ? "default" : "primary"} onClick={() => void toggleWatch()}>
                  {watchStatus.running ? "Stop Watching" : "Start Watching"}
                </Button>
              </div>
            </div>

            {watchBindings.length > 0 && (
              <section className="ds-section">
                <div className="ds-section-head">
                  <div className="ds-section-title">
                    <h2>Multi-Folder Watch Rules</h2>
                    <Badge tone="accent">{watchBindings.length}</Badge>
                  </div>
                  <MorphButton
                    size="sm"
                    active={copiedKey === "multi-watch"}
                    idleContent={
                      <>
                        <CopyIcon size={12} /> Copy watch-all YAML
                      </>
                    }
                    activeContent={
                      <>
                        <CheckIcon size={12} /> Copied
                      </>
                    }
                    onClick={() => {
                      const yml = [
                        "watchers:",
                        ...watchBindings.map(
                          (b) =>
                            `  - name: "${b.name}"\n    recipe: "./export2.yaml"\n    input: "${b.inputDir}"\n    output: "${b.outputDir}"`,
                        ),
                      ].join("\n");
                      void copyText("multi-watch", yml);
                    }}
                  />
                </div>
                <div className="multi-watch-list">
                  {watchBindings.map((b) => (
                    <div key={b.id} className="ds-card multi-watch-row">
                      <div>
                        <div style={{ fontWeight: 600, fontSize: 12.5 }}>{b.name}</div>
                        <div className="mono" style={{ fontSize: 11, color: "var(--e2-ink-muted)" }}>
                          {b.inputDir} → {b.outputDir}
                        </div>
                      </div>
                      <div style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                        <Badge>{b.opsCount} ops</Badge>
                        <Badge tone="ok">{b.targetFormat.toUpperCase()}</Badge>
                        <Button
                          variant="ghost"
                          size="icon"
                          aria-label={`Remove ${b.name}`}
                          onClick={() => setWatchBindings((prev) => prev.filter((x) => x.id !== b.id))}
                        >
                          <TrashIcon size={12} />
                        </Button>
                      </div>
                    </div>
                  ))}
                </div>
              </section>
            )}

            <table className="log-table">
              <colgroup>
                <col style={{ width: "100px" }} />
                <col style={{ width: "96px" }} />
                <col style={{ width: "22%" }} />
                <col />
                <col style={{ width: "92px" }} />
              </colgroup>
              <thead>
                <tr>
                  <th>Time</th>
                  <th>Status</th>
                  <th>File</th>
                  <th>Details</th>
                  <th>Duration</th>
                </tr>
              </thead>
              <tbody>
                {watchLog.length === 0 ? (
                  <tr>
                    <td colSpan={5} className="log-table-empty">
                      No events yet. Start watching and drop files into the input folder.
                    </td>
                  </tr>
                ) : (
                  watchLog.map((entry) => (
                    <tr key={entry.id}>
                      <td className="num">{entry.timestamp}</td>
                      <td>{entry.status.toUpperCase()}</td>
                      <td className="mono">{entry.input}</td>
                      <td>{entry.detail}</td>
                      <td className="num">
                        {entry.elapsedMs != null ? `${entry.elapsedMs} ms` : "-"}
                      </td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </main>
        )}

        {view === "recipe" && (
          <main className="single-page">
            <div className="ds-hero">
              <h1 className="page-title">Recipes &amp; CLI</h1>
            </div>

            <Suspense fallback={null}>
              <MacOsStudioCard
                yamlText={yamlText}
                watchDir={watchDir}
                outputDir={outputDir}
                onNotify={(text, tone) => toast.push(text, { tone })}
              />
            </Suspense>

            {/* Saved Recipes & Built-in Studio Presets */}
            <section className="ds-section">
              <div className="ds-section-head">
                <div className="ds-section-title">
                  <h2>Saved Recipes &amp; Studio Presets</h2>
                  <Badge>{BUILTIN_RECIPES.length + savedRecipes.length}</Badge>
                </div>
                <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                  <Input
                    value={newRecipeName}
                    placeholder="Name current pipeline…"
                    style={{ width: 200, height: 26, fontSize: 12 }}
                    onChange={(e) => setNewRecipeName(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") handleSaveCurrentRecipe();
                    }}
                  />
                  <Button
                    size="sm"
                    variant="primary"
                    disabled={!newRecipeName.trim()}
                    onClick={handleSaveCurrentRecipe}
                  >
                    <PlusIcon size={12} /> Save Current
                  </Button>
                </div>
              </div>

              <div className="recipe-preset-grid">
                {[...savedRecipes, ...BUILTIN_RECIPES].map((preset) => (
                  <div key={preset.id} className="ds-card recipe-card">
                    <div className="ds-demo-title">
                      <span>{preset.name}</span>
                      <div style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                        <Badge tone={preset.builtin ? "neutral" : "accent"}>
                          {preset.targetFormat?.toUpperCase() ?? "AUTO"}
                        </Badge>
                        {!preset.builtin && (
                          <Button
                            variant="ghost"
                            size="icon"
                            aria-label={`Delete ${preset.name}`}
                            onClick={() => handleDeleteSavedRecipe(preset.id)}
                          >
                            <TrashIcon size={12} />
                          </Button>
                        )}
                      </div>
                    </div>
                    <p className="ds-card-desc">{preset.description}</p>
                    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginTop: "auto" }}>
                      <span className="num mono" style={{ fontSize: 11, color: "var(--e2-ink-muted)" }}>
                        {preset.ops.length} ops
                        {preset.fanout && preset.fanout.length > 0
                          ? ` · +${preset.fanout.length} fan-out`
                          : ""}
                      </span>
                      <Button size="sm" onClick={() => applyRecipePreset(preset)}>
                        Load in Workbench
                      </Button>
                    </div>
                  </div>
                ))}
              </div>
            </section>

            <div className="field-group">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <span className="field-label" style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                  Recipe Template Variables (<code className="e2-inline-code">vars:</code>) <Badge tone="accent">{"{{key}}"}</Badge>
                </span>
                <Button
                  size="sm"
                  onClick={() =>
                    setRecipeVars((prev) => [
                      ...prev,
                      { key: `var_${prev.length + 1}`, value: "value" },
                    ])
                  }
                >
                  <PlusIcon size={12} /> Add Variable
                </Button>
              </div>
              <div className="vars-grid">
                {recipeVars.map((item, idx) => (
                  <div key={idx} className="vars-row">
                    <Input
                      mono
                      value={item.key}
                      placeholder="key"
                      style={{ width: 130, height: 28, fontSize: 12 }}
                      onChange={(e) =>
                        setRecipeVars((prev) =>
                          prev.map((v, i) => (i === idx ? { ...v, key: e.target.value } : v)),
                        )
                      }
                    />
                    <span className="mono" style={{ fontSize: 11.5, color: "var(--e2-ink-muted)" }}>
                      =
                    </span>
                    <Input
                      mono
                      value={item.value}
                      placeholder="default value"
                      style={{ flex: 1, height: 28, fontSize: 12 }}
                      onChange={(e) =>
                        setRecipeVars((prev) =>
                          prev.map((v, i) => (i === idx ? { ...v, value: e.target.value } : v)),
                        )
                      }
                    />
                    <Button
                      size="icon"
                      variant="ghost"
                      aria-label={`Remove variable ${item.key}`}
                      onClick={() => setRecipeVars((prev) => prev.filter((_, i) => i !== idx))}
                    >
                      <CloseIcon size={12} />
                    </Button>
                  </div>
                ))}
              </div>
              <pre className="code-box mono" style={{ marginTop: 6 }}>
                {`export2 run export2.yaml ./assets -o ./dist${recipeVars
                  .filter((v) => v.key.trim())
                  .map((v) => ` --var ${v.key.trim()}=${v.value}`)
                  .join("")}`}
              </pre>
            </div>

            <div className="field-group">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <span className="field-label" style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                  One-liner CLI command <Badge>Shell</Badge>
                </span>
                <MorphButton
                  size="sm"
                  active={copiedKey === "cli-tab"}
                  idleContent={
                    <>
                      <CopyIcon size={12} /> Copy
                    </>
                  }
                  activeContent={
                    <>
                      <CheckIcon size={12} /> Copied
                    </>
                  }
                  onClick={() => void copyText("cli-tab", cliCommand)}
                />
              </div>
              <pre className="code-box mono">{cliCommand}</pre>
            </div>

            <div className="field-group">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <span className="field-label" style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                  Portable Recipe YAML <Badge>YAML</Badge>
                </span>
                <div style={{ display: "inline-flex", gap: 6 }}>
                  <MorphButton
                    size="sm"
                    active={copiedKey === "share-url"}
                    idleContent={
                      <>
                        <SparklesIcon size={12} /> Copy Share Link
                      </>
                    }
                    activeContent={
                      <>
                        <CheckIcon size={12} /> Link Copied
                      </>
                    }
                    onClick={() => {
                      window.history.replaceState(null, "", shareRecipeUrl);
                      void copyText("share-url", shareRecipeUrl);
                      toast.push("Copied shareable #recipe= URL", { tone: "ok" });
                    }}
                  />
                  <Button
                    size="sm"
                    onClick={() =>
                      triggerBrowserDownload("export2-recipe.yaml", "yaml", null, yamlText)
                    }
                  >
                    <ExportIcon size={12} /> Download .yaml
                  </Button>
                  <MorphButton
                    size="sm"
                    active={copiedKey === "yaml-tab"}
                    idleContent={
                      <>
                        <CopyIcon size={12} /> Copy YAML
                      </>
                    }
                    activeContent={
                      <>
                        <CheckIcon size={12} /> Copied
                      </>
                    }
                    onClick={() => void copyText("yaml-tab", yamlText)}
                  />
                </div>
              </div>
              <pre className="code-box mono" style={{ maxHeight: 320 }}>
                {yamlText}
              </pre>
            </div>

            {/* Agent-Native MCP Server Card */}
            <div className="field-group">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <span className="field-label" style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                  AI Agent MCP Server <Badge tone="ok">stdio JSON-RPC 2.0</Badge>
                </span>
                <MorphButton
                  size="sm"
                  active={copiedKey === "mcp-tab"}
                  idleContent={
                    <>
                      <CopyIcon size={12} /> Copy MCP Config
                    </>
                  }
                  activeContent={
                    <>
                      <CheckIcon size={12} /> Copied
                    </>
                  }
                  onClick={() => void copyText("mcp-tab", MCP_CONFIG_SNIPPET)}
                />
              </div>
              <div className="pill-list" style={{ marginBottom: 4 }}>
                {[
                  "inspect_file",
                  "convert_file",
                  "batch_convert",
                  "run_recipe",
                  "check_assets",
                  "diff_assets",
                  "pack_atlas",
                  "contact_sheet",
                  "list_formats",
                ].map((tool) => (
                  <Badge key={tool}>{tool}</Badge>
                ))}
              </div>
              <pre className="code-box mono">{MCP_CONFIG_SNIPPET}</pre>
            </div>

            {/* CI Asset Linter & Stdin/Stdout Pipe */}
            <div className="field-group">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <span className="field-label" style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                  CI Asset Check &amp; Stdin/Stdout Pipe <Badge>CI / Pre-Commit</Badge>
                </span>
                <MorphButton
                  size="sm"
                  active={copiedKey === "check-tab"}
                  idleContent={
                    <>
                      <CopyIcon size={12} /> Copy
                    </>
                  }
                  activeContent={
                    <>
                      <CheckIcon size={12} /> Copied
                    </>
                  }
                  onClick={() =>
                    void copyText(
                      "check-tab",
                      `export2 check ./assets --forbid-hidden-layers --max-width 2048 --fix\ncat logo.svg | export2 convert - -o - -f png --recolor "#ff0000:#1d4ed8" > logo.png`,
                    )
                  }
                />
              </div>
              <pre className="code-box mono">
                {`# Lint & auto-fix asset budgets in CI\nexport2 check ./assets --forbid-hidden-layers --max-width 2048 --fix\n\n# Stream stdin -> stdout (zero temp files)\ncat logo.svg | export2 convert - -o - -f png --recolor "#ff0000:#1d4ed8" > logo.png`}
              </pre>
            </div>

            {/* N-to-1 Combinators, Visual Diff & Video Bridge */}
            <div className="field-group">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <span className="field-label" style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                  Visual Diff, N-to-1 Combinators &amp; Video Bridge <Badge tone="accent">CLI + WASM</Badge>
                </span>
                <MorphButton
                  size="sm"
                  active={copiedKey === "power-cli"}
                  idleContent={
                    <>
                      <CopyIcon size={12} /> Copy
                    </>
                  }
                  activeContent={
                    <>
                      <CheckIcon size={12} /> Copied
                    </>
                  }
                  onClick={() =>
                    void copyText(
                      "power-cli",
                      `export2 diff before.svg after.svg --heatmap diff.png --fail-over 1.0\nexport2 atlas ./icons/*.svg -o sprites.png --manifest sprites.json\nexport2 contact-sheet ./renders/*.glb -o review.png --columns 4\nexport2 gif ./frames/*.png -o preview.gif --fps 12\nexport2 video demo.mov -o demo.gif --fps 15 --width 640`,
                    )
                  }
                />
              </div>
              <pre className="code-box mono">
                {`# Perceptual + structural diff with red heatmap (CI regression gate)\nexport2 diff before.svg after.svg --heatmap diff.png --fail-over 1.0\n\n# N-to-1 combinators: sprite atlas, studio contact sheet, animated GIF\nexport2 atlas ./icons/*.svg -o sprites.png --manifest sprites.json\nexport2 contact-sheet ./renders/*.glb -o review.png --columns 4\nexport2 gif ./frames/*.png -o preview.gif --fps 12\n\n# Auto-detected ffmpeg bridge (MP4/MOV/WebM -> GIF/WebP/MP4/PNG)\nexport2 video demo.mov -o demo.gif --fps 15 --width 640`}
              </pre>
            </div>
            {/* OS, Shell & Team CI Scaffolding */}
            <div className="field-group">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <span className="field-label" style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                  Natural-Language Compiler, OS &amp; CI Scaffolding <Badge tone="ok">CLI v0.2</Badge>
                </span>
                <MorphButton
                  size="sm"
                  active={copiedKey === "os-scaffold-cli"}
                  idleContent={
                    <>
                      <CopyIcon size={12} /> Copy
                    </>
                  }
                  activeContent={
                    <>
                      <CheckIcon size={12} /> Copied
                    </>
                  }
                  onClick={() =>
                    void copyText(
                      "os-scaffold-cli",
                      `export2 make "make all PNGs 1:1 smart-crop WebP under 150KB with Kodak 2383" -o social.yaml\nexport2 ci-init --pre-commit\nexport2 completions zsh > ~/.zfunc/_export2\nexport2 quick-action social.yaml --name "Export2 Social Pack" -o ~/Library/Services\nexport2 bundle ./export2-out/* -o release-assets.zip`,
                    )
                  }
                />
              </div>
              <pre className="code-box mono">
                {`# Compile plain English into a deterministic YAML recipe offline\nexport2 make "make all PNGs 1:1 smart-crop WebP under 150KB with Kodak 2383" -o social.yaml\n\n# Scaffold GitHub Actions asset check workflow + Git pre-commit hook\nexport2 ci-init --pre-commit\n\n# Install shell completions (zsh, bash, or fish)\nexport2 completions zsh > ~/.zfunc/_export2\n\n# Generate a macOS Finder Quick Action (.workflow) for right-click automation\nexport2 quick-action social.yaml --name "Export2 Social Pack" -o ~/Library/Services\n\n# Package outputs + SHA-256 export2-receipt.json into a .zip bundle\nexport2 bundle ./export2-out/* -o release-assets.zip`}
              </pre>
            </div>
          </main>
        )}

        {view === "design-system" && (
          <Suspense fallback={<main className="single-page"><p className="muted">Loading UI Kit...</p></main>}>
            <DesignSystemView
              iconVariant={iconVariant}
              onChangeIconVariant={setIconVariant}
              onTriggerToast={(text, tone) => toast.push(text, { tone })}
            />
          </Suspense>
        )}

        {matrixOpen && (
          <Suspense fallback={null}>
            <FormatMatrixModal
              open={matrixOpen}
              onClose={() => setMatrixOpen(false)}
              onTryFormat={(entry) => void handleTryMatrixFormat(entry)}
            />
          </Suspense>
        )}

        {batchMatrixOpen && (
          <Suspense fallback={null}>
            <BatchMatrixModal
              open={batchMatrixOpen}
              onClose={() => setBatchMatrixOpen(false)}
              assets={assets}
              ops={activeOps}
              targetFormat={effectiveTarget}
              quality={quality}
              fanoutBranches={fanoutBranches}
              onDownloadZip={() => void handleExportAll()}
            />
          </Suspense>
        )}

        {paletteOpen && (
          <Suspense fallback={null}>
            <CommandPalette
              open={paletteOpen}
              onClose={() => setPaletteOpen(false)}
              actions={paletteActions}
              onApplyCompiled={applyCompiledIntent}
              presets={[...savedRecipes, ...BUILTIN_RECIPES]}
            />
          </Suspense>
        )}

        <ToastViewport
          items={toast.items}
          onDismiss={toast.dismiss}
          onPauseChange={toast.setPaused}
        />
        </div>
      </TooltipGroup>
    </IconVariantProvider>
  );
}

function StructuredAssetView({
  inspection,
  bytesBase64,
  snippet,
  scaleFactor = 1,
  backdrop,
}: {
  inspection: QueuedAsset["inspection"];
  bytesBase64?: string;
  snippet?: string | null;
  scaleFactor?: number;
  backdrop: CanvasBackdrop;
}) {
  return (
    <div className="structured-view">
      {inspection.kind === "animation" && (
        <LottieVisualStage inspection={inspection} backdrop={backdrop} />
      )}
      {inspection.kind === "model3d" && (
        <Model3dVisualStage
          inspection={inspection}
          bytesBase64={bytesBase64}
          scaleFactor={scaleFactor}
          backdrop={backdrop}
        />
      )}

      <div className="kv-grid num">
        <div className="kv-cell">
          <div className="kv-label">Format</div>
          <div className="kv-value">{inspection.format.toUpperCase()}</div>
        </div>
        <div className="kv-cell">
          <div className="kv-label">Size</div>
          <div className="kv-value">{formatBytes(inspection.byte_size)}</div>
        </div>
        {inspection.animation?.fps && (
          <div className="kv-cell">
            <div className="kv-label">Framerate</div>
            <div className="kv-value">
              {inspection.animation.fps} fps · {inspection.animation.frames ?? 0}f
            </div>
          </div>
        )}
        {inspection.layers.length > 0 && (
          <div className="kv-cell">
            <div className="kv-label">Layers</div>
            <div className="kv-value">{inspection.layers.length}</div>
          </div>
        )}
        {inspection.scene3d && (
          <>
            <div className="kv-cell">
              <div className="kv-label">Meshes / Triangles</div>
              <div className="kv-value">
                {inspection.scene3d.mesh_count} / {inspection.scene3d.triangle_count}
              </div>
            </div>
            <div className="kv-cell">
              <div className="kv-label">Animations / Textures</div>
              <div className="kv-value">
                {inspection.scene3d.animation_count} / {inspection.scene3d.texture_count}
              </div>
            </div>
          </>
        )}
      </div>

      {inspection.scene3d && inspection.scene3d.materials.length > 0 && (
        <div>
          <div className="field-label" style={{ marginBottom: 6 }}>
            PBR Materials
          </div>
          <div className="pill-list">
            {inspection.scene3d.materials.map((m) => (
              <span key={m.index} className="e2-pill e2-mono" style={{ cursor: "default" }}>
                <span className="e2-swatch-dot" style={{ background: m.base_color }} />
                {m.name}: {m.base_color}
              </span>
            ))}
          </div>
        </div>
      )}

      {inspection.layers.length > 0 && (
        <div>
          <div className="field-label" style={{ marginBottom: 6 }}>
            Layer Tree
          </div>
          <div className="pill-list">
            {inspection.layers.map((l, idx) => (
              <span
                key={`${l.name}-${idx}`}
                className={`e2-pill ${l.visible ? "" : "is-muted"}`}
                style={{ cursor: "default" }}
              >
                {l.name} ({l.layer_type})
              </span>
            ))}
          </div>
        </div>
      )}

      {snippet && <pre className="code-box mono">{snippet}</pre>}
    </div>
  );
}

function OperationEditor({
  step,
  index,
  total,
  assetColors,
  canPickCanvas,
  onRequestCanvasPick,
  onChange,
  onToggle,
  onMove,
  onRemove,
}: {
  step: PipelineStep;
  index: number;
  total: number;
  assetColors: string[];
  canPickCanvas: boolean;
  onRequestCanvasPick: (field: "from" | "to") => void;
  onChange: (next: Operation) => void;
  onToggle: () => void;
  onMove: (delta: -1 | 1) => void;
  onRemove: () => void;
}) {
  const { op } = step;
  return (
    <div className={`op-item ${step.enabled ? "" : "bypassed"}`}>
      <div className="op-item-head">
        <span className="op-title">
          <span className="op-step-num num">{index + 1}</span>
          <OpIcon kind={op.op} />
          <span>{opLabel(op.op)}</span>
        </span>
        <div className="op-actions">
          <Button
            variant="ghost"
            size="icon"
            disabled={index === 0}
            onClick={() => onMove(-1)}
            aria-label="Move step up"
          >
            <ChevronUpIcon size={13} />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            disabled={index === total - 1}
            onClick={() => onMove(1)}
            aria-label="Move step down"
          >
            <ChevronDownIcon size={13} />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            onClick={onToggle}
            aria-label={step.enabled ? "Bypass step" : "Enable step"}
            title={step.enabled ? "Bypass step" : "Enable step"}
          >
            {step.enabled ? <EyeIcon size={13} /> : <EyeOffIcon size={13} />}
          </Button>
          <Button
            variant="ghost"
            size="icon"
            onClick={onRemove}
            aria-label={`Remove ${op.op}`}
          >
            <TrashIcon size={13} />
          </Button>
        </div>
      </div>

      {op.op === "strip-layers" && (
        <div className={`op-row ${op.target.mode === "matching" ? "" : "is-single"}`}>
          <Select<"hidden" | "all" | "matching">
            ariaLabel="Layer target mode"
            value={op.target.mode}
            options={[
              { value: "hidden", label: "Hidden layers" },
              { value: "all", label: "All layers / groups" },
              { value: "matching", label: "Matching glob" },
            ]}
            onChange={(mode) => {
              if (mode === "all") {
                onChange({ op: "strip-layers", target: { mode: "all" } });
              } else if (mode === "hidden") {
                onChange({ op: "strip-layers", target: { mode: "hidden" } });
              } else {
                onChange({
                  op: "strip-layers",
                  target: { mode: "matching", pattern: "guide*" },
                });
              }
            }}
          />
          {op.target.mode === "matching" && (
            <Input
              mono
              value={op.target.pattern}
              placeholder="guide*"
              onChange={(e) =>
                onChange({
                  op: "strip-layers",
                  target: { mode: "matching", pattern: e.target.value },
                })
              }
            />
          )}
        </div>
      )}

      {op.op === "recolor" && (
        <>
          <div className="recolor-pair-row">
            <ColorPicker
              label="Source"
              value={op.from}
              assetColors={assetColors}
              onChange={(hex) => onChange({ ...op, from: hex })}
              onRequestCanvasPick={canPickCanvas ? () => onRequestCanvasPick("from") : undefined}
            />
            <Button
              variant="ghost"
              size="icon"
              title="Swap source and target colors"
              aria-label="Swap source and target colors"
              onClick={() => onChange({ ...op, from: op.to, to: op.from })}
            >
              <SwapIcon size={13} />
            </Button>
            <ColorPicker
              label="Target"
              value={op.to}
              assetColors={assetColors}
              onChange={(hex) => onChange({ ...op, to: hex })}
              onRequestCanvasPick={canPickCanvas ? () => onRequestCanvasPick("to") : undefined}
            />
          </div>
          <div className="preset-tiles-row" role="group" aria-label="Target color presets">
            {RECOLOR_PRESET_TILES.map((preset) => (
              <button
                key={preset.name}
                type="button"
                className={`preset-tile ${op.to.toLowerCase() === preset.to ? "active" : ""}`}
                onClick={() => onChange({ ...op, to: preset.to })}
              >
                <span className="preset-tile-chip" style={{ background: preset.to }} />
                {preset.name}
              </button>
            ))}
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
            <span style={{ color: "var(--ink-muted)" }}>Tolerance</span>
            <Slider
              ariaLabel="Color tolerance"
              min={0}
              max={100}
              step={5}
              defaultValue={25}
              value={Math.round(op.tolerance * 100)}
              onChange={(pct) => onChange({ ...op, tolerance: pct / 100 })}
            />
            <span className="num" style={{ minWidth: 30, textAlign: "right" }}>
              {Math.round(op.tolerance * 100)}%
            </span>
          </div>
          {op.target_name != null && (
            <Input
              mono
              value={op.target_name}
              placeholder="Material name glob (optional)"
              onChange={(e) =>
                onChange({
                  ...op,
                  target_name: e.target.value || null,
                })
              }
            />
          )}
        </>
      )}

      {op.op === "resize" && (
        <div className="op-row">
          <Input
            type="number"
            numeric
            placeholder="Width"
            value={op.width ?? ""}
            onChange={(e) =>
              onChange({
                ...op,
                width: e.target.value ? Number(e.target.value) : null,
              })
            }
          />
          <Input
            type="number"
            numeric
            placeholder="Height"
            value={op.height ?? ""}
            onChange={(e) =>
              onChange({
                ...op,
                height: e.target.value ? Number(e.target.value) : null,
              })
            }
          />
        </div>
      )}

      {op.op === "recolor-map" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          {op.pairs.map((pair, pairIdx) => (
            <div key={pairIdx} className="recolor-map-row">
              <ColorPicker
                label={`From ${pairIdx + 1}`}
                value={pair.from}
                assetColors={assetColors}
                onChange={(hex) => {
                  const next = op.pairs.map((p, i) => (i === pairIdx ? { ...p, from: hex } : p));
                  onChange({ ...op, pairs: next });
                }}
              />
              <span style={{ color: "var(--e2-ink-muted)", fontSize: 11 }}>→</span>
              <ColorPicker
                label={`To ${pairIdx + 1}`}
                value={pair.to}
                assetColors={assetColors}
                onChange={(hex) => {
                  const next = op.pairs.map((p, i) => (i === pairIdx ? { ...p, to: hex } : p));
                  onChange({ ...op, pairs: next });
                }}
              />
              <Button
                variant="ghost"
                size="icon"
                disabled={op.pairs.length <= 1}
                aria-label="Remove color pair"
                onClick={() =>
                  onChange({
                    ...op,
                    pairs: op.pairs.filter((_, i) => i !== pairIdx),
                  })
                }
              >
                <CloseIcon size={11} />
              </Button>
            </div>
          ))}
          <Button
            size="sm"
            onClick={() =>
              onChange({
                ...op,
                pairs: [...op.pairs, { from: "#16a34a", to: "#7c3aed" }],
              })
            }
          >
            <PlusIcon size={12} /> Add color pair
          </Button>
        </div>
      )}

      {op.op === "pad" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div className="op-row">
            <label className="op-mini-field">
              <span>W</span>
              <Input
                type="number"
                numeric
                placeholder="512"
                value={op.width}
                onChange={(e) => onChange({ ...op, width: Math.max(1, Number(e.target.value) || 512) })}
              />
            </label>
            <label className="op-mini-field">
              <span>H</span>
              <Input
                type="number"
                numeric
                placeholder="512"
                value={op.height}
                onChange={(e) => onChange({ ...op, height: Math.max(1, Number(e.target.value) || 512) })}
              />
            </label>
          </div>
          <div className="op-row">
            <label className="op-mini-field">
              <span>Margin</span>
              <Input
                type="number"
                numeric
                placeholder="36"
                value={op.margin}
                onChange={(e) => onChange({ ...op, margin: Math.max(0, Number(e.target.value) || 0) })}
              />
            </label>
            <ColorPicker
              label="Pad background"
              value={op.background ?? "#ffffff"}
              assetColors={assetColors}
              onChange={(hex) => onChange({ ...op, background: hex })}
            />
          </div>
        </div>
      )}

      {op.op === "remove-bg" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
            <span style={{ color: "var(--ink-muted)", minWidth: 56 }}>Tolerance</span>
            <Slider
              ariaLabel="Background tolerance"
              min={2}
              max={60}
              step={2}
              defaultValue={16}
              value={Math.round(op.tolerance * 100)}
              onChange={(pct) => onChange({ ...op, tolerance: pct / 100 })}
            />
            <span className="num" style={{ minWidth: 30, textAlign: "right" }}>
              {Math.round(op.tolerance * 100)}%
            </span>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
            <span style={{ color: "var(--ink-muted)", minWidth: 56 }}>Feather</span>
            <Slider
              ariaLabel="Edge feathering"
              min={0}
              max={30}
              step={2}
              defaultValue={6}
              value={Math.round(op.feather * 100)}
              onChange={(pct) => onChange({ ...op, feather: pct / 100 })}
            />
            <span className="num" style={{ minWidth: 30, textAlign: "right" }}>
              {Math.round(op.feather * 100)}%
            </span>
          </div>
        </div>
      )}

      {op.op === "center-3d" && (
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={op.ground_y}
              onChange={(e) => onChange({ ...op, ground_y: e.target.checked })}
            />
            Ground bottom to Y = 0
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={op.normalize_unit}
              onChange={(e) => onChange({ ...op, normalize_unit: e.target.checked })}
            />
            Normalize to 1.0m
          </label>
        </div>
      )}

      {op.op === "adjust-color" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          {(
            [
              ["Brightness", "brightness", -50, 50, 100],
              ["Contrast", "contrast", -50, 80, 100],
              ["Saturation", "saturation", -100, 100, 100],
              ["Hue", "hue_rotate", -180, 180, 1],
              ["Blur", "blur", 0, 12, 1],
            ] as const
          ).map(([label, key, min, max, scale]) => {
            const raw = op[key];
            const val = Math.round(raw * scale);
            return (
              <div key={key} style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
                <span style={{ color: "var(--ink-muted)", minWidth: 62 }}>{label}</span>
                <Slider
                  ariaLabel={label}
                  min={min}
                  max={max}
                  step={key === "hue_rotate" ? 5 : 1}
                  value={val}
                  onChange={(next) => onChange({ ...op, [key]: next / scale })}
                />
                <span className="num" style={{ minWidth: 34, textAlign: "right" }}>
                  {key === "hue_rotate" ? `${val}°` : key === "blur" ? `${val}px` : `${val > 0 ? `+${val}` : val}%`}
                </span>
              </div>
            );
          })}
        </div>
      )}

      {op.op === "duotone" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div className="recolor-pair-row">
            <ColorPicker
              label="Shadow"
              value={op.shadow}
              assetColors={assetColors}
              onChange={(hex) => onChange({ ...op, shadow: hex })}
            />
            <span style={{ color: "var(--e2-ink-muted)", fontSize: 11 }}>→</span>
            <ColorPicker
              label="Highlight"
              value={op.highlight}
              assetColors={assetColors}
              onChange={(hex) => onChange({ ...op, highlight: hex })}
            />
          </div>
          <div className="preset-tiles-row">
            {[
              { name: "Cobalt", s: "#1e1b4b", h: "#38bdf8" },
              { name: "Amber", s: "#291408", h: "#fbbf24" },
              { name: "Mint", s: "#052e16", h: "#4ade80" },
            ].map((p) => (
              <button
                key={p.name}
                type="button"
                className="preset-tile"
                onClick={() => onChange({ ...op, shadow: p.s, highlight: p.h })}
              >
                <span className="preset-tile-chip" style={{ background: `linear-gradient(135deg, ${p.s}, ${p.h})` }} />
                {p.name}
              </button>
            ))}
          </div>
        </div>
      )}

      {op.op === "aspect-frame" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div className="when-chip-grid">
            {[
              { label: "1:1", rw: 1, rh: 1, w: 512 },
              { label: "16:9", rw: 16, rh: 9, w: 640 },
              { label: "9:16", rw: 9, rh: 16, w: 450 },
              { label: "4:5", rw: 4, rh: 5, w: 480 },
              { label: "OG", rw: 1200, rh: 630, w: 600 },
            ].map((p) => (
              <button
                key={p.label}
                type="button"
                className={`when-chip ${op.ratio_w === p.rw && op.ratio_h === p.rh ? "active" : ""}`}
                onClick={() => onChange({ ...op, ratio_w: p.rw, ratio_h: p.rh, width: p.w })}
              >
                {p.label}
              </button>
            ))}
          </div>
          <div className="op-row">
            <Select<AspectFrameMode>
              ariaLabel="Aspect frame mode"
              value={op.mode}
              options={[
                { value: "smart-crop", label: "Smart crop" },
                { value: "blur-fill", label: "Blur fill" },
                { value: "crop", label: "Center crop" },
                { value: "solid-fill", label: "Solid pad" },
              ]}
              onChange={(mode) => onChange({ ...op, mode })}
            />
            <Input
              type="number"
              numeric
              value={op.width}
              placeholder="Width px"
              onChange={(e) => onChange({ ...op, width: Math.max(64, Number(e.target.value) || 640) })}
            />
          </div>
        </div>
      )}

      {op.op === "stamp" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <Input
            mono
            value={op.text}
            placeholder="PROOF {width}x{height}"
            onChange={(e) => onChange({ ...op, text: e.target.value })}
          />
          <div className="op-row">
            <Select<Anchor>
              ariaLabel="Stamp anchor"
              value={op.anchor}
              options={[
                { value: "bottom-right", label: "Bottom right" },
                { value: "bottom-left", label: "Bottom left" },
                { value: "top-right", label: "Top right" },
                { value: "top-left", label: "Top left" },
                { value: "center", label: "Center" },
              ]}
              onChange={(anchor) => onChange({ ...op, anchor })}
            />
            <ColorPicker
              label="Stamp color"
              value={op.color}
              assetColors={["#ffffff", "#161614", "#fbbf24", "#38bdf8"]}
              onChange={(hex) => onChange({ ...op, color: hex })}
            />
          </div>
        </div>
      )}

      {op.op === "lut-3d" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div className="when-chip-grid">
            {[
              { id: "kodak-2383", label: "Kodak 2383" },
              { id: "fuji-velvia", label: "Fuji Velvia" },
              { id: "bleach-bypass", label: "Bleach" },
              { id: "warm-film", label: "Warm Film" },
            ].map((p) => (
              <button
                key={p.id}
                type="button"
                className={`when-chip ${op.preset === p.id && !op.cube_data ? "active" : ""}`}
                onClick={() => onChange({ ...op, preset: p.id, cube_data: null })}
              >
                {p.label}
              </button>
            ))}
            <label className="when-chip" style={{ cursor: "pointer" }}>
              {op.cube_data ? "Custom .cube ✓" : "+ .cube"}
              <input
                type="file"
                accept=".cube"
                style={{ display: "none" }}
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  if (!file) return;
                  void file.text().then((text) => {
                    onChange({ ...op, preset: file.name, cube_data: text });
                  });
                  e.target.value = "";
                }}
              />
            </label>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
            <span style={{ color: "var(--ink-muted)", minWidth: 56 }}>Intensity</span>
            <Slider
              ariaLabel="LUT intensity"
              min={0}
              max={100}
              step={5}
              value={Math.round(op.intensity * 100)}
              onChange={(pct) => onChange({ ...op, intensity: pct / 100 })}
            />
            <span className="num" style={{ minWidth: 32, textAlign: "right" }}>
              {Math.round(op.intensity * 100)}%
            </span>
          </div>
        </div>
      )}

      {op.op === "target-size" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div className="when-chip-grid">
            {[50, 150, 500].map((kb) => (
              <button
                key={kb}
                type="button"
                className={`when-chip ${op.max_kb === kb ? "active" : ""}`}
                onClick={() => onChange({ ...op, max_kb: kb })}
              >
                ≤ {kb} KB
              </button>
            ))}
          </div>
          <div className="op-row">
            <label className="op-mini-field">
              <span>Max KB</span>
              <Input
                type="number"
                numeric
                value={op.max_kb}
                onChange={(e) =>
                  onChange({ ...op, max_kb: Math.max(1, Number(e.target.value) || 150) })
                }
              />
            </label>
            <label className="op-mini-field">
              <span>Min Quality</span>
              <Input
                type="number"
                numeric
                value={op.min_quality}
                onChange={(e) =>
                  onChange({
                    ...op,
                    min_quality: Math.max(10, Math.min(95, Number(e.target.value) || 40)),
                  })
                }
              />
            </label>
          </div>
        </div>
      )}

      {op.op === "decimate-3d" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
            <span style={{ color: "var(--ink-muted)", minWidth: 56 }}>Triangles</span>
            <Slider
              ariaLabel="Triangle retention ratio"
              min={10}
              max={100}
              step={5}
              value={Math.round(op.ratio * 100)}
              onChange={(pct) => onChange({ ...op, ratio: pct / 100 })}
            />
            <span className="num" style={{ minWidth: 34, textAlign: "right" }}>
              {Math.round(op.ratio * 100)}%
            </span>
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <label className="op-check-label">
              <input
                type="checkbox"
                checked={op.repair ?? true}
                onChange={(e) => onChange({ ...op, repair: e.target.checked })}
              />
              Weld &amp; Repair
            </label>
            <label className="op-check-label">
              <input
                type="checkbox"
                checked={op.uv_pack ?? true}
                onChange={(e) => onChange({ ...op, uv_pack: e.target.checked })}
              />
              UV Pack
            </label>
            <label className="op-check-label">
              <input
                type="checkbox"
                checked={op.convex_hulls ?? false}
                onChange={(e) => onChange({ ...op, convex_hulls: e.target.checked })}
              />
              UCX Hulls
            </label>
          </div>
        </div>
      )}

      {op.op === "tonemap" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <Select<TonemapMode>
            ariaLabel="Tonemap operator"
            value={op.mode}
            options={[
              { value: "aces", label: "ACES Filmic" },
              { value: "agx", label: "AgX Studio" },
              { value: "reinhard", label: "Reinhard" },
            ]}
            onChange={(mode) => onChange({ ...op, mode })}
          />
          <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
            <span style={{ color: "var(--ink-muted)", minWidth: 54 }}>Exposure</span>
            <Slider
              ariaLabel="Exposure EV"
              min={-30}
              max={30}
              step={2}
              value={Math.round(op.exposure * 10)}
              onChange={(v) => onChange({ ...op, exposure: v / 10 })}
            />
            <span className="num" style={{ minWidth: 38, textAlign: "right" }}>
              {op.exposure >= 0 ? "+" : ""}
              {op.exposure.toFixed(1)} EV
            </span>
          </div>
        </div>
      )}

      {op.op === "normal-map" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
            <span style={{ color: "var(--ink-muted)", minWidth: 54 }}>Strength</span>
            <Slider
              ariaLabel="Normal map strength"
              min={5}
              max={100}
              step={5}
              value={Math.round(op.strength * 10)}
              onChange={(v) => onChange({ ...op, strength: v / 10 })}
            />
            <span className="num" style={{ minWidth: 34, textAlign: "right" }}>
              {op.strength.toFixed(1)}
            </span>
          </div>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={op.invert_y}
              onChange={(e) => onChange({ ...op, invert_y: e.target.checked })}
            />
            Invert Green Channel (DirectX)
          </label>
        </div>
      )}

      {op.op === "channel-pack" && (
        <Select<ChannelPackMode>
          ariaLabel="PBR channel pack layout"
          value={op.mode}
          options={[
            { value: "orm", label: "glTF ORM (R=AO, G=Rough, B=Metal)" },
            { value: "mask-hdrp", label: "Unity HDRP Mask Map" },
            { value: "gray-alpha", label: "Grayscale + Alpha" },
          ]}
          onChange={(mode) => onChange({ ...op, mode })}
        />
      )}

      {op.op === "tile-seamless" && (
        <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
          <span style={{ color: "var(--ink-muted)", minWidth: 54 }}>Crossfade</span>
          <Slider
            ariaLabel="Seamless edge blend percent"
            min={5}
            max={45}
            step={5}
            value={Math.round(op.blend_pct * 100)}
            onChange={(pct) => onChange({ ...op, blend_pct: pct / 100 })}
          />
          <span className="num" style={{ minWidth: 34, textAlign: "right" }}>
            {Math.round(op.blend_pct * 100)}%
          </span>
        </div>
      )}

      {op.op === "dither" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <Select<DitherMode>
            ariaLabel="Dither mode"
            value={op.mode}
            options={[
              { value: "floyd-steinberg", label: "Floyd-Steinberg Diffusion" },
              { value: "bayer4", label: "Bayer 4x4 Ordered" },
              { value: "gameboy", label: "Retro Handheld (4-Shade)" },
              { value: "mono", label: "1-Bit Monochrome" },
            ]}
            onChange={(mode) => onChange({ ...op, mode })}
          />
          {op.mode !== "gameboy" && op.mode !== "mono" && (
            <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
              <span style={{ color: "var(--ink-muted)", minWidth: 54 }}>Levels</span>
              <Slider
                ariaLabel="Dither color levels"
                min={2}
                max={12}
                step={1}
                value={op.colors}
                onChange={(colors) => onChange({ ...op, colors })}
              />
              <span className="num" style={{ minWidth: 24, textAlign: "right" }}>
                {op.colors}
              </span>
            </div>
          )}
        </div>
      )}

      {op.op === "pixelate" && (
        <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
          <span style={{ color: "var(--ink-muted)", minWidth: 54 }}>Block</span>
          <Slider
            ariaLabel="Pixelate block size"
            min={2}
            max={32}
            step={2}
            value={op.block_size}
            onChange={(block_size) => onChange({ ...op, block_size })}
          />
          <span className="num" style={{ minWidth: 36, textAlign: "right" }}>
            {op.block_size} px
          </span>
        </div>
      )}

      {op.op === "halftone" && (
        <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
          <span style={{ color: "var(--ink-muted)", minWidth: 54 }}>Dot Pitch</span>
          <Slider
            ariaLabel="Halftone cell size"
            min={4}
            max={20}
            step={2}
            value={op.cell_size}
            onChange={(cell_size) => onChange({ ...op, cell_size })}
          />
          <span className="num" style={{ minWidth: 36, textAlign: "right" }}>
            {op.cell_size} px
          </span>
        </div>
      )}

      {op.op === "qr-stamp" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <Input
            mono
            value={op.data}
            placeholder="URL or verification text…"
            onChange={(e) => onChange({ ...op, data: e.target.value })}
          />
          <Select<Anchor>
            ariaLabel="QR badge anchor"
            value={op.anchor}
            options={[
              { value: "bottom-right", label: "Bottom Right" },
              { value: "bottom-left", label: "Bottom Left" },
              { value: "top-right", label: "Top Right" },
              { value: "top-left", label: "Top Left" },
              { value: "center", label: "Center" },
            ]}
            onChange={(anchor) => onChange({ ...op, anchor })}
          />
        </div>
      )}

      {op.op === "scale-3d" && (
        <Input
          type="number"
          step={0.1}
          min={0.01}
          numeric
          value={op.factor}
          onChange={(e) =>
            onChange({
              op: "scale-3d",
              factor: Math.max(0.01, Number(e.target.value) || 1),
            })
          }
        />
      )}

      {op.op === "audio-normalize" && (
        <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
          <span style={{ color: "var(--ink-muted)", minWidth: 54 }}>Target</span>
          <Slider
            ariaLabel="Audio normalize target dBFS"
            min={-18}
            max={0}
            step={0.5}
            value={op.target_db}
            onChange={(target_db) => onChange({ ...op, target_db })}
          />
          <span className="num" style={{ minWidth: 52, textAlign: "right" }}>
            {op.target_db.toFixed(1)} dB
          </span>
        </div>
      )}

      {op.op === "audio-gain" && (
        <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
          <span style={{ color: "var(--ink-muted)", minWidth: 54 }}>Gain</span>
          <Slider
            ariaLabel="Audio gain dB"
            min={-24}
            max={18}
            step={0.5}
            value={op.gain_db}
            onChange={(gain_db) => onChange({ ...op, gain_db })}
          />
          <span className="num" style={{ minWidth: 52, textAlign: "right" }}>
            {op.gain_db >= 0 ? "+" : ""}
            {op.gain_db.toFixed(1)} dB
          </span>
        </div>
      )}

      {op.op === "audio-speed" && (
        <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
          <span style={{ color: "var(--ink-muted)", minWidth: 54 }}>Speed</span>
          <Slider
            ariaLabel="Audio speed multiplier"
            min={25}
            max={250}
            step={5}
            value={Math.round(op.factor * 100)}
            onChange={(pct) => onChange({ ...op, factor: pct / 100 })}
          />
          <span className="num" style={{ minWidth: 42, textAlign: "right" }}>
            {op.factor.toFixed(2)}x
          </span>
        </div>
      )}

      {op.op === "video-preset" && (
        <Select
          ariaLabel="Video preset"
          value={op.preset}
          onChange={(preset) => onChange({ ...op, preset: preset as VideoPreset })}
          options={[
            { value: "web-1080p", label: "Web 1080p (H.264 +faststart)" },
            { value: "web-720p", label: "Web 720p Compact" },
            { value: "social-vertical", label: "Social Vertical 9:16" },
            { value: "x-twitter", label: "X / Twitter 1080p60" },
            { value: "discord-8mb", label: "Discord Auto < 8 MB" },
            { value: "apple-hevc", label: "Apple HEVC (hvc1 HW)" },
            { value: "prores-422", label: "Apple ProRes 422 MOV" },
            { value: "archive-av1", label: "Archive AV1 + Opus" },
            { value: "remux-fast", label: "Fast Stream Copy Remux" },
            { value: "gif-hq", label: "2-Pass Palette GIF HQ" },
            { value: "thumbnail-sheet", label: "4x4 Storyboard Sheet" },
          ]}
        />
      )}

      {op.op === "video-codec" && (
        <div className="op-row">
          <Select
            ariaLabel="Video codec"
            value={op.codec}
            onChange={(codec) => onChange({ ...op, codec: codec as VideoCodec })}
            options={[
              { value: "auto", label: "Auto (HW-First)" },
              { value: "h264", label: "H.264 / AVC" },
              { value: "h265", label: "H.265 / HEVC" },
              { value: "av1", label: "AV1" },
              { value: "vp9", label: "VP9 (WebM)" },
              { value: "prores", label: "ProRes 422" },
              { value: "mjpeg", label: "MJPEG" },
              { value: "copy", label: "Stream Copy" },
            ]}
          />
          <label className="op-mini-field">
            <span>CRF</span>
            <Input
              type="number"
              min={0}
              max={51}
              numeric
              value={op.crf ?? 22}
              onChange={(e) => onChange({ ...op, crf: Number(e.target.value) || 22 })}
            />
          </label>
        </div>
      )}

      {op.op === "video-fps" && (
        <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
          <span style={{ color: "var(--ink-muted)", minWidth: 54 }}>FPS</span>
          <Slider
            ariaLabel="Video frame rate"
            min={5}
            max={60}
            step={1}
            value={Math.round(op.fps)}
            onChange={(fps) => onChange({ ...op, fps })}
          />
          <span className="num" style={{ minWidth: 48, textAlign: "right" }}>
            {op.fps} fps
          </span>
        </div>
      )}

      {op.op === "video-speed" && (
        <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
          <span style={{ color: "var(--ink-muted)", minWidth: 54 }}>Speed</span>
          <Slider
            ariaLabel="Video speed multiplier"
            min={25}
            max={400}
            step={25}
            value={Math.round(op.factor * 100)}
            onChange={(pct) => onChange({ ...op, factor: pct / 100 })}
          />
          <span className="num" style={{ minWidth: 42, textAlign: "right" }}>
            {op.factor.toFixed(2)}x
          </span>
        </div>
      )}

      {op.op === "video-contact-sheet" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Cols</span>
            <Input
              type="number"
              min={1}
              max={12}
              numeric
              value={op.cols}
              onChange={(e) => onChange({ ...op, cols: Math.max(1, Math.min(12, Number(e.target.value) || 4)) })}
            />
          </label>
          <label className="op-mini-field">
            <span>Rows</span>
            <Input
              type="number"
              min={1}
              max={12}
              numeric
              value={op.rows}
              onChange={(e) => onChange({ ...op, rows: Math.max(1, Math.min(12, Number(e.target.value) || 3)) })}
            />
          </label>
        </div>
      )}

      {op.op === "video-trim" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Start (s)</span>
            <Input
              type="number"
              step={0.1}
              min={0}
              numeric
              value={op.start_secs}
              onChange={(e) =>
                onChange({ ...op, start_secs: Math.max(0, Number(e.target.value) || 0) })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Dur (s)</span>
            <Input
              type="number"
              step={0.1}
              min={0.1}
              numeric
              value={op.duration_secs ?? ""}
              placeholder="full"
              onChange={(e) => {
                const raw = e.target.value.trim();
                onChange({ ...op, duration_secs: raw ? Math.max(0.1, Number(raw) || 0.1) : null });
              }}
            />
          </label>
        </div>
      )}

      {op.op === "video-extract-frame" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>At (s)</span>
            <Input
              type="number"
              step={0.1}
              min={0}
              numeric
              value={op.at_secs}
              onChange={(e) =>
                onChange({ ...op, at_secs: Math.max(0, Number(e.target.value) || 0) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "video-burn-subtitles" && (
        <textarea
          className="e2-input mono"
          rows={3}
          aria-label="Subtitle text to burn onto video"
          placeholder={"1\n00:00:00,000 --> 00:00:03,000\nCaption text"}
          style={{ width: "100%", height: "auto", padding: "6px 8px", resize: "vertical", lineHeight: 1.45 }}
          value={op.subtitle_text}
          onChange={(e) => onChange({ ...op, subtitle_text: e.target.value })}
        />
      )}

      {op.op === "video-mux-subtitle" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div className="op-row">
            <label className="op-mini-field">
              <span>Lang</span>
              <Input
                value={op.language ?? "eng"}
                onChange={(e) => onChange({ ...op, language: e.target.value || "eng" })}
              />
            </label>
            <label className="op-mini-field">
              <span>Title</span>
              <Input
                value={op.title ?? ""}
                placeholder="English"
                onChange={(e) => onChange({ ...op, title: e.target.value || null })}
              />
            </label>
          </div>
          <textarea
            className="e2-input mono"
            rows={3}
            aria-label="Soft subtitle track text"
            style={{ width: "100%", height: "auto", padding: "6px 8px", resize: "vertical", lineHeight: 1.45 }}
            value={op.subtitle_text}
            onChange={(e) => onChange({ ...op, subtitle_text: e.target.value })}
          />
        </div>
      )}

      {op.op === "video-tracks" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div className="op-row">
            <label className="op-mini-field">
              <span>Audio #</span>
              <Input
                type="number"
                min={0}
                numeric
                value={op.audio_track ?? 0}
                onChange={(e) => onChange({ ...op, audio_track: Math.max(0, Number(e.target.value) || 0) })}
              />
            </label>
            <label className="op-mini-field">
              <span>Codec</span>
              <Input
                value={op.audio_codec ?? "aac"}
                onChange={(e) => onChange({ ...op, audio_codec: e.target.value || null })}
              />
            </label>
            <label className="op-mini-field">
              <span>kbps</span>
              <Input
                type="number"
                min={32}
                max={640}
                numeric
                value={op.audio_bitrate_kbps ?? 192}
                onChange={(e) => onChange({ ...op, audio_bitrate_kbps: Number(e.target.value) || 192 })}
              />
            </label>
          </div>
          <div className="pill-list" style={{ gap: 6 }}>
            <Button
              size="sm"
              variant={op.keep_all_audio ? "primary" : "default"}
              onClick={() => onChange({ ...op, keep_all_audio: !op.keep_all_audio })}
            >
              Keep All Audio
            </Button>
            <Button
              size="sm"
              variant={op.downmix_stereo ? "primary" : "default"}
              onClick={() => onChange({ ...op, downmix_stereo: !op.downmix_stereo })}
            >
              5.1 -&gt; Stereo
            </Button>
            <Button
              size="sm"
              variant={op.keep_chapters ? "primary" : "default"}
              onClick={() => onChange({ ...op, keep_chapters: !op.keep_chapters })}
            >
              Chapters
            </Button>
          </div>
        </div>
      )}

      {op.op === "video-encode-opts" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div className="pill-list" style={{ gap: 6 }}>
            <Button
              size="sm"
              variant={op.ten_bit ? "primary" : "default"}
              onClick={() => onChange({ ...op, ten_bit: !op.ten_bit })}
            >
              10-bit
            </Button>
            <Button
              size="sm"
              variant={op.two_pass ? "primary" : "default"}
              onClick={() => onChange({ ...op, two_pass: !op.two_pass })}
            >
              2-Pass ABR
            </Button>
            <Button
              size="sm"
              variant={op.hwaccel_decode ? "primary" : "default"}
              onClick={() => onChange({ ...op, hwaccel_decode: !op.hwaccel_decode })}
            >
              HW Decode
            </Button>
            <Button
              size="sm"
              variant={op.vsync_cfr ? "primary" : "default"}
              onClick={() => onChange({ ...op, vsync_cfr: !op.vsync_cfr })}
            >
              CFR
            </Button>
            <Button
              size="sm"
              variant={op.lossless_copy ? "primary" : "default"}
              onClick={() => onChange({ ...op, lossless_copy: !op.lossless_copy })}
            >
              Lossless Copy
            </Button>
          </div>
          <div className="op-row">
            <label className="op-mini-field">
              <span>GOP</span>
              <Input
                type="number"
                min={1}
                numeric
                placeholder="auto"
                value={op.gop ?? ""}
                onChange={(e) => {
                  const raw = e.target.value.trim();
                  onChange({ ...op, gop: raw ? Math.max(1, Number(raw) || 60) : null });
                }}
              />
            </label>
            <label className="op-mini-field">
              <span>Tune</span>
              <Input
                placeholder="film / animation"
                value={op.tune ?? ""}
                onChange={(e) => onChange({ ...op, tune: e.target.value.trim() || null })}
              />
            </label>
          </div>
        </div>
      )}

      {op.op === "video-hdr-to-sdr" && (
        <Select
          ariaLabel="HDR to SDR tonemap mode"
          value={op.mode}
          onChange={(mode) => onChange({ ...op, mode })}
          options={[
            { value: "hable", label: "Hable Filmic (Default)" },
            { value: "mobius", label: "Mobius Smooth" },
            { value: "reinhard", label: "Reinhard Soft" },
          ]}
        />
      )}

      {op.op === "video-rotate" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <Select
            ariaLabel="Video rotation degrees"
            value={String(op.degrees)}
            onChange={(v) => onChange({ ...op, degrees: Number(v) })}
            options={[
              { value: "0", label: "0 deg (No Rotate)" },
              { value: "90", label: "90 deg Clockwise" },
              { value: "180", label: "180 deg Upside Down" },
              { value: "270", label: "270 deg (90 CCW)" },
            ]}
          />
          <div className="pill-list" style={{ gap: 6 }}>
            <Button
              size="sm"
              variant={op.flip_h ? "primary" : "default"}
              onClick={() => onChange({ ...op, flip_h: !op.flip_h })}
            >
              Flip Horizontal
            </Button>
            <Button
              size="sm"
              variant={op.flip_v ? "primary" : "default"}
              onClick={() => onChange({ ...op, flip_v: !op.flip_v })}
            >
              Flip Vertical
            </Button>
          </div>
        </div>
      )}

      {op.op === "video-crop" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>X</span>
            <Input type="number" min={0} numeric value={op.x} onChange={(e) => onChange({ ...op, x: Math.max(0, Number(e.target.value) || 0) })} />
          </label>
          <label className="op-mini-field">
            <span>Y</span>
            <Input type="number" min={0} numeric value={op.y} onChange={(e) => onChange({ ...op, y: Math.max(0, Number(e.target.value) || 0) })} />
          </label>
          <label className="op-mini-field">
            <span>W</span>
            <Input type="number" min={2} numeric value={op.width} onChange={(e) => onChange({ ...op, width: Math.max(2, Number(e.target.value) || 2) })} />
          </label>
          <label className="op-mini-field">
            <span>H</span>
            <Input type="number" min={2} numeric value={op.height} onChange={(e) => onChange({ ...op, height: Math.max(2, Number(e.target.value) || 2) })} />
          </label>
        </div>
      )}

      {op.op === "video-fade" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>In (s)</span>
            <Input
              type="number"
              step={0.1}
              min={0}
              numeric
              value={op.fade_in_secs}
              onChange={(e) => onChange({ ...op, fade_in_secs: Math.max(0, Number(e.target.value) || 0) })}
            />
          </label>
          <label className="op-mini-field">
            <span>Out (s)</span>
            <Input
              type="number"
              step={0.1}
              min={0}
              numeric
              value={op.fade_out_secs}
              onChange={(e) => onChange({ ...op, fade_out_secs: Math.max(0, Number(e.target.value) || 0) })}
            />
          </label>
          <Button
            size="sm"
            variant={op.fade_audio ? "primary" : "default"}
            onClick={() => onChange({ ...op, fade_audio: !op.fade_audio })}
          >
            Audio
          </Button>
        </div>
      )}

      {op.op === "video-cleanup" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div className="op-row">
            <label className="op-mini-field">
              <span>Denoise</span>
              <Input
                type="number"
                step={0.5}
                min={0}
                max={10}
                numeric
                value={op.denoise}
                onChange={(e) => onChange({ ...op, denoise: Math.max(0, Math.min(10, Number(e.target.value) || 0)) })}
              />
            </label>
            <label className="op-mini-field">
              <span>Sharpen</span>
              <Input
                type="number"
                step={0.2}
                min={0}
                max={3}
                numeric
                value={op.sharpen}
                onChange={(e) => onChange({ ...op, sharpen: Math.max(0, Math.min(3, Number(e.target.value) || 0)) })}
              />
            </label>
            <Button
              size="sm"
              variant={op.stabilize ? "primary" : "default"}
              onClick={() => onChange({ ...op, stabilize: !op.stabilize })}
            >
              Stabilize
            </Button>
          </div>
        </div>
      )}

      {op.op === "video-reverse" && (
        <div className="pill-list" style={{ gap: 6 }}>
          <Button
            size="sm"
            variant={!op.boomerang ? "primary" : "default"}
            onClick={() => onChange({ ...op, boomerang: false })}
          >
            Reverse Clip
          </Button>
          <Button
            size="sm"
            variant={op.boomerang ? "primary" : "default"}
            onClick={() => onChange({ ...op, boomerang: true })}
          >
            Boomerang Loop
          </Button>
        </div>
      )}

      {op.op === "video-replace-audio" && (
        <div className="op-row">
          <label className="op-mini-field" style={{ flex: 2 }}>
            <span>Audio Path</span>
            <Input
              value={op.audio_path}
              onChange={(e) => onChange({ ...op, audio_path: e.target.value })}
            />
          </label>
          <label className="op-mini-field">
            <span>Mix Orig</span>
            <Input
              type="number"
              step={0.05}
              min={0}
              max={1}
              numeric
              value={op.mix_original}
              onChange={(e) => onChange({ ...op, mix_original: Math.max(0, Math.min(1, Number(e.target.value) || 0)) })}
            />
          </label>
        </div>
      )}

      {op.op === "video-overlay" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div className="op-row">
            <label className="op-mini-field" style={{ flex: 2 }}>
              <span>Overlay Path</span>
              <Input
                value={op.overlay_path}
                onChange={(e) => onChange({ ...op, overlay_path: e.target.value })}
              />
            </label>
            <Select
              ariaLabel="Overlay corner"
              value={op.anchor}
              onChange={(anchor) => onChange({ ...op, anchor: anchor as Anchor })}
              options={[
                { value: "top-left", label: "Top-Left" },
                { value: "top-right", label: "Top-Right" },
                { value: "bottom-left", label: "Bottom-Left" },
                { value: "bottom-right", label: "Bottom-Right" },
                { value: "center", label: "Center" },
              ]}
            />
          </div>
          <div className="op-row">
            <label className="op-mini-field">
              <span>Scale</span>
              <Input
                type="number"
                step={0.05}
                min={0.05}
                max={1}
                numeric
                value={op.scale}
                onChange={(e) => onChange({ ...op, scale: Math.max(0.05, Math.min(1, Number(e.target.value) || 0.2)) })}
              />
            </label>
            <label className="op-mini-field">
              <span>Opacity</span>
              <Input
                type="number"
                step={0.05}
                min={0.05}
                max={1}
                numeric
                value={op.opacity}
                onChange={(e) => onChange({ ...op, opacity: Math.max(0.05, Math.min(1, Number(e.target.value) || 0.9)) })}
              />
            </label>
          </div>
        </div>
      )}

      {op.op === "video-loudnorm" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>LUFS</span>
            <Input
              type="number"
              step={1}
              min={-70}
              max={-5}
              numeric
              value={op.target_lufs}
              onChange={(e) => onChange({ ...op, target_lufs: Math.max(-70, Math.min(-5, Number(e.target.value) || -14)) })}
            />
          </label>
          <label className="op-mini-field">
            <span>Peak dB</span>
            <Input
              type="number"
              step={0.5}
              min={-9}
              max={0}
              numeric
              value={op.true_peak_db}
              onChange={(e) => onChange({ ...op, true_peak_db: Math.max(-9, Math.min(0, Number(e.target.value) || -1.5)) })}
            />
          </label>
        </div>
      )}

      {op.op === "video-trim-silence" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Noise dB</span>
            <Input
              type="number"
              step={1}
              min={-90}
              max={0}
              numeric
              value={op.noise_db}
              onChange={(e) => onChange({ ...op, noise_db: Math.max(-90, Math.min(0, Number(e.target.value) || -35)) })}
            />
          </label>
          <label className="op-mini-field">
            <span>Min (s)</span>
            <Input
              type="number"
              step={0.1}
              min={0.05}
              max={30}
              numeric
              value={op.min_silence_secs}
              onChange={(e) => onChange({ ...op, min_silence_secs: Math.max(0.05, Math.min(30, Number(e.target.value) || 0.5)) })}
            />
          </label>
        </div>
      )}

      {op.op === "sub-shift" && (
        <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
          <span style={{ color: "var(--ink-muted)", minWidth: 54 }}>Offset</span>
          <Slider
            ariaLabel="Subtitle shift milliseconds"
            min={-5000}
            max={5000}
            step={100}
            value={op.offset_ms}
            onChange={(offset_ms) => onChange({ ...op, offset_ms })}
          />
          <span className="num" style={{ minWidth: 58, textAlign: "right" }}>
            {op.offset_ms >= 0 ? "+" : ""}
            {op.offset_ms}ms
          </span>
        </div>
      )}

      {op.op === "sub-speed" && (
        <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
          <span style={{ color: "var(--ink-muted)", minWidth: 54 }}>Speed</span>
          <Slider
            ariaLabel="Subtitle timing speed multiplier"
            min={50}
            max={200}
            step={1}
            value={Math.round(op.factor * 100)}
            onChange={(pct) => onChange({ ...op, factor: pct / 100 })}
          />
          <span className="num" style={{ minWidth: 48, textAlign: "right" }}>
            {op.factor.toFixed(2)}x
          </span>
        </div>
      )}

      {op.op === "sub-clean" && (
        <div className="pill-list" style={{ gap: 6 }}>
          <Button
            size="sm"
            variant={op.strip_sdh ? "primary" : "default"}
            onClick={() => onChange({ ...op, strip_sdh: !op.strip_sdh })}
          >
            Strip SDH
          </Button>
          <Button
            size="sm"
            variant={op.fix_overlaps ? "primary" : "default"}
            onClick={() => onChange({ ...op, fix_overlaps: !op.fix_overlaps })}
          >
            Fix Overlaps
          </Button>
          <Button
            size="sm"
            variant={op.strip_formatting ? "primary" : "default"}
            onClick={() => onChange({ ...op, strip_formatting: !op.strip_formatting })}
          >
            Strip Tags
          </Button>
        </div>
      )}

      {op.op === "sub-wrap" && (
        <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
          <span style={{ color: "var(--ink-muted)", minWidth: 54 }}>Width</span>
          <Slider
            ariaLabel="Subtitle wrap width"
            min={20}
            max={80}
            step={2}
            value={op.max_chars}
            onChange={(max_chars) => onChange({ ...op, max_chars })}
          />
          <span className="num" style={{ minWidth: 48, textAlign: "right" }}>
            {op.max_chars} ch
          </span>
        </div>
      )}

      {op.op === "sub-style" && (
        <>
          <div className="op-row">
            <label className="op-mini-field">
              <span>Font</span>
              <Input
                value={op.font ?? "Inter"}
                onChange={(e) => onChange({ ...op, font: e.target.value })}
              />
            </label>
            <label className="op-mini-field">
              <span>Size</span>
              <Input
                type="number"
                min={10}
                max={96}
                numeric
                value={op.font_size ?? 22}
                onChange={(e) => onChange({ ...op, font_size: Math.max(10, Number(e.target.value) || 22) })}
              />
            </label>
          </div>
          <div className="op-row">
            <ColorPicker
              label="Text"
              value={op.color ?? "#ffffff"}
              assetColors={assetColors}
              onChange={(hex) => onChange({ ...op, color: hex })}
            />
            <ColorPicker
              label="Outline"
              value={op.outline_color ?? "#0c0c10"}
              assetColors={assetColors}
              onChange={(hex) => onChange({ ...op, outline_color: hex })}
            />
          </div>
        </>
      )}

      {op.op === "raw-develop" && (
        <>
          <div className="op-row">
            <label className="op-mini-field">
              <span>EV ({op.exposure_ev >= 0 ? "+" : ""}{op.exposure_ev.toFixed(2)})</span>
              <Slider
                ariaLabel="Exposure EV"
                min={-3}
                max={3}
                step={0.1}
                value={op.exposure_ev}
                onChange={(exposure_ev) => onChange({ ...op, exposure_ev })}
              />
            </label>
            <label className="op-mini-field">
              <span>Temp ({Math.round(op.temperature * 100)})</span>
              <Slider
                ariaLabel="White balance temperature"
                min={-1}
                max={1}
                step={0.05}
                value={op.temperature}
                onChange={(temperature) => onChange({ ...op, temperature })}
              />
            </label>
          </div>
          <div className="op-row">
            <label className="op-mini-field">
              <span>Highlights ({Math.round(op.highlights * 100)})</span>
              <Slider
                ariaLabel="Highlights"
                min={-1}
                max={1}
                step={0.05}
                value={op.highlights}
                onChange={(highlights) => onChange({ ...op, highlights })}
              />
            </label>
            <label className="op-mini-field">
              <span>Shadows ({Math.round(op.shadows * 100)})</span>
              <Slider
                ariaLabel="Shadows"
                min={-1}
                max={1}
                step={0.05}
                value={op.shadows}
                onChange={(shadows) => onChange({ ...op, shadows })}
              />
            </label>
          </div>
          <div className="op-row">
            <label className="op-mini-field">
              <span>Tint ({Math.round(op.tint * 100)})</span>
              <Slider
                ariaLabel="White balance tint"
                min={-1}
                max={1}
                step={0.05}
                value={op.tint}
                onChange={(tint) => onChange({ ...op, tint })}
              />
            </label>
            <label className="op-mini-field">
              <span>Vibrance ({Math.round(op.vibrance * 100)})</span>
              <Slider
                ariaLabel="Vibrance"
                min={-1}
                max={1}
                step={0.05}
                value={op.vibrance}
                onChange={(vibrance) => onChange({ ...op, vibrance })}
              />
            </label>
          </div>
        </>
      )}

      {op.op === "print-prep" && (
        <>
          <div className="op-row">
            <label className="op-mini-field">
              <span>DPI</span>
              <Input
                type="number"
                min={72}
                max={1200}
                numeric
                value={op.dpi}
                onChange={(e) => onChange({ ...op, dpi: Math.max(72, Math.min(1200, Number(e.target.value) || 300)) })}
              />
            </label>
            <label className="op-mini-field">
              <span>Bleed (mm)</span>
              <Input
                type="number"
                min={0}
                max={25}
                step={0.5}
                numeric
                value={op.bleed_mm}
                onChange={(e) => onChange({ ...op, bleed_mm: Math.max(0, Math.min(25, Number(e.target.value) || 0)) })}
              />
            </label>
            <label className="op-mini-field">
              <span>TAC %</span>
              <Input
                type="number"
                min={200}
                max={400}
                step={10}
                numeric
                value={op.ink_limit_pct}
                onChange={(e) =>
                  onChange({ ...op, ink_limit_pct: Math.max(200, Math.min(400, Number(e.target.value) || 300)) })
                }
              />
            </label>
          </div>
          <div className="op-row">
            <label className="op-check">
              <input
                type="checkbox"
                checked={op.crop_marks}
                onChange={(e) => onChange({ ...op, crop_marks: e.target.checked })}
              />
              <span>Crop marks</span>
            </label>
            <label className="op-check">
              <input
                type="checkbox"
                checked={op.cmyk_softproof}
                onChange={(e) => onChange({ ...op, cmyk_softproof: e.target.checked })}
              />
              <span>CMYK soft-proof & prepress output</span>
            </label>
          </div>
        </>
      )}

      {op.op === "copyright-tag" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Artist</span>
            <Input
              value={op.artist ?? ""}
              placeholder="Photographer / Studio"
              onChange={(e) => onChange({ ...op, artist: e.target.value })}
            />
          </label>
          <label className="op-mini-field">
            <span>Copyright</span>
            <Input
              value={op.copyright ?? ""}
              placeholder="Copyright 2026 Studio"
              onChange={(e) => onChange({ ...op, copyright: e.target.value })}
            />
          </label>
        </div>
      )}

      {op.op === "doc-page-range" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Start page</span>
            <Input
              type="number"
              min={1}
              numeric
              value={op.start}
              onChange={(e) => onChange({ ...op, start: Math.max(1, Number(e.target.value) || 1) })}
            />
          </label>
          <label className="op-mini-field">
            <span>End page</span>
            <Input
              type="number"
              min={1}
              numeric
              value={op.end ?? ""}
              placeholder="End"
              onChange={(e) =>
                onChange({ ...op, end: e.target.value ? Math.max(1, Number(e.target.value) || 1) : null })
              }
            />
          </label>
        </div>
      )}

      {op.op === "doc-watermark" && (
        <>
          <div className="op-row">
            <label className="op-mini-field">
              <span>Watermark text</span>
              <Input
                value={op.text}
                placeholder="CONFIDENTIAL"
                onChange={(e) => onChange({ ...op, text: e.target.value })}
              />
            </label>
            <label className="op-mini-field">
              <span>Angle ({Math.round(op.angle_deg)} deg)</span>
              <Slider
                ariaLabel="Watermark angle"
                min={-90}
                max={90}
                step={2}
                value={op.angle_deg}
                onChange={(angle_deg) => onChange({ ...op, angle_deg })}
              />
            </label>
          </div>
          <div className="op-row">
            <label className="op-mini-field">
              <span>Opacity ({Math.round(op.opacity * 100)}%)</span>
              <Slider
                ariaLabel="Watermark opacity"
                min={0.05}
                max={1}
                step={0.05}
                value={op.opacity}
                onChange={(opacity) => onChange({ ...op, opacity })}
              />
            </label>
            <ColorPicker
              label="Color"
              value={op.color ?? "#64748b"}
              assetColors={assetColors}
              onChange={(hex) => onChange({ ...op, color: hex })}
            />
          </div>
        </>
      )}

      {op.op === "doc-compress-images" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Max width (px)</span>
            <Input
              type="number"
              min={128}
              max={4096}
              numeric
              value={op.max_width}
              onChange={(e) =>
                onChange({ ...op, max_width: Math.max(128, Math.min(4096, Number(e.target.value) || 1600)) })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>JPEG Quality ({op.quality})</span>
            <Slider
              ariaLabel="Embedded image quality"
              min={30}
              max={95}
              step={1}
              value={op.quality}
              onChange={(quality) => onChange({ ...op, quality })}
            />
          </label>
        </div>
      )}

      {op.op === "data-select-columns" && (
        <div className="op-row">
          <label className="op-mini-field" style={{ flex: 1 }}>
            <span>Columns (comma-separated)</span>
            <Input
              value={op.columns.join(", ")}
              placeholder="name, email, revenue"
              onChange={(e) =>
                onChange({
                  ...op,
                  columns: e.target.value
                    .split(",")
                    .map((s) => s.trim())
                    .filter(Boolean),
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "data-filter" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Column</span>
            <Input
              value={op.column}
              placeholder="region"
              onChange={(e) => onChange({ ...op, column: e.target.value })}
            />
          </label>
          <label className="op-mini-field">
            <span>Op</span>
            <Input
              value={op.cmp}
              placeholder="eq / contains / gte"
              onChange={(e) => onChange({ ...op, cmp: e.target.value })}
            />
          </label>
          <label className="op-mini-field">
            <span>Value</span>
            <Input
              value={op.value}
              placeholder="US"
              onChange={(e) => onChange({ ...op, value: e.target.value })}
            />
          </label>
        </div>
      )}

      {op.op === "data-sort" && (
        <div className="op-row">
          <label className="op-mini-field" style={{ flex: 1 }}>
            <span>Sort column</span>
            <Input
              value={op.column}
              placeholder="revenue"
              onChange={(e) => onChange({ ...op, column: e.target.value })}
            />
          </label>
          <label className="op-mini-field">
            <span>Order</span>
            <Button
              size="sm"
              onClick={() => onChange({ ...op, descending: !op.descending })}
            >
              {op.descending ? "Descending" : "Ascending"}
            </Button>
          </label>
        </div>
      )}

      {op.op === "data-limit" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Offset</span>
            <Input
              type="number"
              min={0}
              numeric
              value={op.offset}
              onChange={(e) => onChange({ ...op, offset: Math.max(0, Number(e.target.value) || 0) })}
            />
          </label>
          <label className="op-mini-field">
            <span>Limit</span>
            <Input
              type="number"
              min={1}
              numeric
              value={op.limit}
              onChange={(e) => onChange({ ...op, limit: Math.max(1, Number(e.target.value) || 25) })}
            />
          </label>
        </div>
      )}

      {op.op === "loc-sort-keys" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Order</span>
            <Button
              size="sm"
              onClick={() => onChange({ ...op, descending: !op.descending })}
            >
              {op.descending ? "Descending (Z-A)" : "Ascending (A-Z)"}
            </Button>
          </label>
        </div>
      )}

      {op.op === "loc-normalize-placeholders" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Placeholder Style</span>
            <div className="mini-toggle" role="group" aria-label="Placeholder style">
              {(["icu", "printf", "apple", "mustache"] as const).map((style) => (
                <button
                  key={style}
                  type="button"
                  className={op.style === style ? "active" : ""}
                  onClick={() => onChange({ ...op, style })}
                >
                  {style.toUpperCase()}
                </button>
              ))}
            </div>
          </label>
        </div>
      )}

      {op.op === "loc-fill-missing" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Optional Prefix</span>
            <Input
              type="text"
              value={op.fallback ?? ""}
              placeholder="[TODO] "
              onChange={(e) => onChange({ ...op, fallback: e.target.value || null })}
            />
          </label>
        </div>
      )}

      {op.op === "loc-filter" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Key Prefix</span>
            <Input
              type="text"
              value={op.prefix ?? ""}
              placeholder="nav."
              onChange={(e) => onChange({ ...op, prefix: e.target.value || null })}
            />
          </label>
          <label className="op-mini-field">
            <span>Locale</span>
            <Input
              type="text"
              value={op.locale ?? ""}
              placeholder="fr"
              onChange={(e) => onChange({ ...op, locale: e.target.value || null })}
            />
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={op.missing_only}
              onChange={(e) => onChange({ ...op, missing_only: e.target.checked })}
            />
            Missing only
          </label>
        </div>
      )}

      {op.op === "geo-simplify" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Tolerance (m)</span>
            <Input
              type="number"
              min={0}
              step={5}
              numeric
              value={op.tolerance_m}
              onChange={(e) =>
                onChange({ ...op, tolerance_m: Math.max(0, Number(e.target.value) || 0) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "geo-round-precision" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Decimals (0..10)</span>
            <Input
              type="number"
              min={0}
              max={10}
              step={1}
              numeric
              value={op.decimals}
              onChange={(e) =>
                onChange({
                  ...op,
                  decimals: Math.min(10, Math.max(0, Math.round(Number(e.target.value) || 0))),
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "geo-clip-bbox" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Min Lon</span>
            <Input
              type="number"
              step={0.01}
              numeric
              value={op.min_lon}
              onChange={(e) => onChange({ ...op, min_lon: Number(e.target.value) || 0 })}
            />
          </label>
          <label className="op-mini-field">
            <span>Min Lat</span>
            <Input
              type="number"
              step={0.01}
              numeric
              value={op.min_lat}
              onChange={(e) => onChange({ ...op, min_lat: Number(e.target.value) || 0 })}
            />
          </label>
          <label className="op-mini-field">
            <span>Max Lon</span>
            <Input
              type="number"
              step={0.01}
              numeric
              value={op.max_lon}
              onChange={(e) => onChange({ ...op, max_lon: Number(e.target.value) || 0 })}
            />
          </label>
          <label className="op-mini-field">
            <span>Max Lat</span>
            <Input
              type="number"
              step={0.01}
              numeric
              value={op.max_lat}
              onChange={(e) => onChange({ ...op, max_lat: Number(e.target.value) || 0 })}
            />
          </label>
        </div>
      )}

      {op.op === "geo-filter" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Geometry</span>
            <Input
              type="text"
              value={op.geometry_type ?? ""}
              placeholder="Point / LineString / Polygon"
              onChange={(e) => onChange({ ...op, geometry_type: e.target.value || null })}
            />
          </label>
          <label className="op-mini-field">
            <span>Property Key</span>
            <Input
              type="text"
              value={op.property_key ?? ""}
              placeholder="category"
              onChange={(e) => onChange({ ...op, property_key: e.target.value || null })}
            />
          </label>
          <label className="op-mini-field">
            <span>Contains</span>
            <Input
              type="text"
              value={op.property_value ?? ""}
              placeholder="trail"
              onChange={(e) => onChange({ ...op, property_value: e.target.value || null })}
            />
          </label>
        </div>
      )}

      {op.op === "geo-strip-properties" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Keep Keys (comma-separated, empty = strip all)</span>
            <Input
              type="text"
              value={(op.keep_keys ?? []).join(", ")}
              placeholder="name, category"
              onChange={(e) => {
                const keys = e.target.value
                  .split(",")
                  .map((s) => s.trim())
                  .filter(Boolean);
                onChange({ ...op, keep_keys: keys.length > 0 ? keys : null });
              }}
            />
          </label>
        </div>
      )}

      {op.op === "bio-transcribe" && (
        <div className="op-row">
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={op.to_rna}
              onChange={(e) => onChange({ ...op, to_rna: e.target.checked })}
            />
            Transcribe DNA -&gt; RNA (unchecked = RNA -&gt; DNA)
          </label>
        </div>
      )}

      {op.op === "bio-translate" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Reading Frame (1..3)</span>
            <Input
              type="number"
              min={1}
              max={3}
              step={1}
              numeric
              value={op.frame}
              onChange={(e) =>
                onChange({
                  ...op,
                  frame: Math.min(3, Math.max(1, Math.round(Number(e.target.value) || 1))),
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "bio-trim-quality" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Min Phred Q (0..93)</span>
            <Input
              type="number"
              min={0}
              max={93}
              step={1}
              numeric
              value={op.min_phred}
              onChange={(e) =>
                onChange({
                  ...op,
                  min_phred: Math.min(93, Math.max(0, Math.round(Number(e.target.value) || 0))),
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "bio-filter-length" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Min Length (bp/atoms)</span>
            <Input
              type="number"
              min={1}
              step={5}
              numeric
              value={op.min_len}
              onChange={(e) =>
                onChange({ ...op, min_len: Math.max(1, Math.round(Number(e.target.value) || 1)) })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Max Length (optional)</span>
            <Input
              type="number"
              min={1}
              step={10}
              numeric
              value={op.max_len ?? ""}
              placeholder="No max"
              onChange={(e) => {
                const n = Number(e.target.value);
                onChange({ ...op, max_len: n > 0 ? Math.round(n) : null });
              }}
            />
          </label>
        </div>
      )}

      {op.op === "bio-filter-quality" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Min Quality / QUAL</span>
            <Input
              type="number"
              min={0}
              step={5}
              numeric
              value={op.min_qual}
              onChange={(e) =>
                onChange({ ...op, min_qual: Math.max(0, Number(e.target.value) || 0) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "bio-find-orfs" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Min ORF Length (aa)</span>
            <Input
              type="number"
              min={1}
              step={5}
              numeric
              value={op.min_aa}
              onChange={(e) =>
                onChange({
                  ...op,
                  min_aa: Math.max(1, Math.round(Number(e.target.value) || 10)),
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "cad-scale" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Scale Factor (25.4 = in-&gt;mm)</span>
            <Input
              type="number"
              min={0.001}
              step={0.1}
              numeric
              value={op.factor}
              onChange={(e) =>
                onChange({ ...op, factor: Math.max(0.001, Number(e.target.value) || 1) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "cad-normalize-origin" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Origin Margin (mm)</span>
            <Input
              type="number"
              min={0}
              step={1}
              numeric
              value={op.margin_mm}
              onChange={(e) =>
                onChange({ ...op, margin_mm: Math.max(0, Number(e.target.value) || 0) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "cad-filter-layer" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Layer Pattern</span>
            <Input
              value={op.pattern}
              placeholder="F.Cu, Edge*"
              onChange={(e) => onChange({ ...op, pattern: e.target.value })}
            />
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={op.keep}
              onChange={(e) => onChange({ ...op, keep: e.target.checked })}
            />
            Keep matching (uncheck to strip)
          </label>
        </div>
      )}

      {op.op === "cad-flatten-layers" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Target Layer Name</span>
            <Input
              value={op.layer_name}
              placeholder="0"
              onChange={(e) => onChange({ ...op, layer_name: e.target.value })}
            />
          </label>
        </div>
      )}

      {op.op === "cad-simplify" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>RDP Tolerance (mm)</span>
            <Input
              type="number"
              min={0.001}
              step={0.05}
              numeric
              value={op.tolerance_mm}
              onChange={(e) =>
                onChange({ ...op, tolerance_mm: Math.max(0.001, Number(e.target.value) || 0.1) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "cad-offset" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Kerf Offset (mm)</span>
            <Input
              type="number"
              step={0.05}
              numeric
              value={op.distance_mm}
              onChange={(e) => onChange({ ...op, distance_mm: Number(e.target.value) || 0 })}
            />
          </label>
        </div>
      )}

      {op.op === "cad-panelize" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Cols</span>
            <Input
              type="number"
              min={1}
              max={32}
              numeric
              value={op.cols}
              onChange={(e) =>
                onChange({ ...op, cols: Math.max(1, Math.min(32, Math.round(Number(e.target.value) || 1))) })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Rows</span>
            <Input
              type="number"
              min={1}
              max={32}
              numeric
              value={op.rows}
              onChange={(e) =>
                onChange({ ...op, rows: Math.max(1, Math.min(32, Math.round(Number(e.target.value) || 1))) })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Gap (mm)</span>
            <Input
              type="number"
              min={0}
              step={0.5}
              numeric
              value={op.spacing_mm}
              onChange={(e) =>
                onChange({ ...op, spacing_mm: Math.max(0, Number(e.target.value) || 0) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "cad-extrude" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>3D Extrude Depth (mm)</span>
            <Input
              type="number"
              min={0.1}
              step={0.2}
              numeric
              value={op.depth_mm}
              onChange={(e) =>
                onChange({ ...op, depth_mm: Math.max(0.1, Number(e.target.value) || 1.6) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "cad-mirror" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Mirror Axis</span>
            <Select
              ariaLabel="Mirror axis"
              value={op.axis}
              options={[
                { value: "x", label: "Horizontal (X)" },
                { value: "y", label: "Vertical (Y)" },
              ]}
              onChange={(next) => onChange({ ...op, axis: next === "y" ? "y" : "x" })}
            />
          </label>
        </div>
      )}

      {op.op === "cad-rotate" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Angle (deg CCW)</span>
            <Input
              type="number"
              step={15}
              numeric
              value={op.angle_deg}
              onChange={(e) => onChange({ ...op, angle_deg: Number(e.target.value) || 0 })}
            />
          </label>
        </div>
      )}

      {op.op === "music-transpose" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Semitones (-48..48)</span>
            <Input
              type="number"
              min={-48}
              max={48}
              step={1}
              numeric
              value={op.semitones}
              onChange={(e) =>
                onChange({
                  ...op,
                  semitones: Math.max(-48, Math.min(48, Math.round(Number(e.target.value) || 0))),
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "music-tempo" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Target BPM</span>
            <Input
              type="number"
              min={20}
              max={360}
              step={2}
              numeric
              value={op.bpm ?? ""}
              placeholder="e.g. 128"
              onChange={(e) => {
                const raw = e.target.value.trim();
                onChange({
                  ...op,
                  bpm: raw ? Math.max(20, Math.min(360, Number(raw) || 120)) : null,
                });
              }}
            />
          </label>
          <label className="op-mini-field">
            <span>Or Scale (x)</span>
            <Input
              type="number"
              min={0.25}
              max={4}
              step={0.05}
              numeric
              value={op.scale ?? ""}
              placeholder="e.g. 1.2"
              onChange={(e) => {
                const raw = e.target.value.trim();
                onChange({
                  ...op,
                  scale: raw ? Math.max(0.25, Math.min(4, Number(raw) || 1)) : null,
                });
              }}
            />
          </label>
        </div>
      )}

      {op.op === "music-quantize" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Grid</span>
            <Select
              ariaLabel="Quantize grid"
              value={String(op.grid_divisions)}
              options={[
                { value: "4", label: "1/4 (Quarter)" },
                { value: "8", label: "1/8 (Eighth)" },
                { value: "12", label: "1/12 (Triplet)" },
                { value: "16", label: "1/16 (Sixteenth)" },
                { value: "32", label: "1/32 (Thirty-second)" },
              ]}
              onChange={(next) => onChange({ ...op, grid_divisions: Number(next) || 16 })}
            />
          </label>
          <label className="op-mini-field">
            <span>Strength (0..1)</span>
            <Input
              type="number"
              min={0}
              max={1}
              step={0.1}
              numeric
              value={op.strength}
              onChange={(e) =>
                onChange({
                  ...op,
                  strength: Math.max(0, Math.min(1, Number(e.target.value) || 0)),
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "music-velocity-normalize" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Target Vel</span>
            <Input
              type="number"
              min={1}
              max={127}
              numeric
              value={op.target}
              onChange={(e) =>
                onChange({
                  ...op,
                  target: Math.max(1, Math.min(127, Math.round(Number(e.target.value) || 96))),
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Min</span>
            <Input
              type="number"
              min={1}
              max={127}
              numeric
              value={op.min_vel}
              onChange={(e) =>
                onChange({
                  ...op,
                  min_vel: Math.max(1, Math.min(127, Math.round(Number(e.target.value) || 32))),
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Max</span>
            <Input
              type="number"
              min={1}
              max={127}
              numeric
              value={op.max_vel}
              onChange={(e) =>
                onChange({
                  ...op,
                  max_vel: Math.max(1, Math.min(127, Math.round(Number(e.target.value) || 120))),
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "music-filter-tracks" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Keep Tracks</span>
            <Input
              type="text"
              value={op.keep_tracks.join(", ")}
              placeholder="e.g. Piano, Lead"
              onChange={(e) =>
                onChange({
                  ...op,
                  keep_tracks: e.target.value
                    .split(",")
                    .map((s) => s.trim())
                    .filter(Boolean),
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Strip Drums</span>
            <Select
              ariaLabel="Strip percussion"
              value={op.strip_percussion ? "yes" : "no"}
              options={[
                { value: "yes", label: "Yes (Drop Ch 10)" },
                { value: "no", label: "Keep Drums" },
              ]}
              onChange={(next) => onChange({ ...op, strip_percussion: next === "yes" })}
            />
          </label>
        </div>
      )}

      {op.op === "music-trim" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Start Beat</span>
            <Input
              type="number"
              min={0}
              step={1}
              numeric
              value={op.start_beats}
              onChange={(e) =>
                onChange({ ...op, start_beats: Math.max(0, Number(e.target.value) || 0) })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>End Beat</span>
            <Input
              type="number"
              min={0.5}
              step={1}
              numeric
              value={op.end_beats ?? ""}
              placeholder="End"
              onChange={(e) => {
                const raw = e.target.value.trim();
                onChange({ ...op, end_beats: raw ? Math.max(0.5, Number(raw) || 8) : null });
              }}
            />
          </label>
        </div>
      )}

      {op.op === "music-humanize" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Timing (+/- ms)</span>
            <Input
              type="number"
              min={0}
              max={100}
              step={2}
              numeric
              value={op.timing_ms}
              onChange={(e) =>
                onChange({
                  ...op,
                  timing_ms: Math.max(0, Math.min(100, Number(e.target.value) || 12)),
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Vel Jitter (+/-)</span>
            <Input
              type="number"
              min={0}
              max={64}
              numeric
              value={op.velocity_range}
              onChange={(e) =>
                onChange({
                  ...op,
                  velocity_range: Math.max(0, Math.min(64, Math.round(Number(e.target.value) || 10))),
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "music-swing" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Swing Ratio (0..0.5)</span>
            <Input
              type="number"
              min={0}
              max={0.5}
              step={0.05}
              numeric
              value={op.amount}
              onChange={(e) =>
                onChange({
                  ...op,
                  amount: Math.max(0, Math.min(0.5, Number(e.target.value) || 0.33)),
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Grid</span>
            <Select
              ariaLabel="Swing grid"
              value={String(op.grid_divisions)}
              options={[
                { value: "8", label: "1/8 (Eighth)" },
                { value: "16", label: "1/16 (Sixteenth)" },
              ]}
              onChange={(next) => onChange({ ...op, grid_divisions: Number(next) === 16 ? 16 : 8 })}
            />
          </label>
        </div>
      )}

      {op.op === "music-arpeggiate" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Direction</span>
            <Select
              ariaLabel="Arpeggio direction"
              value={op.direction}
              options={[
                { value: "up", label: "Up" },
                { value: "down", label: "Down" },
                { value: "up-down", label: "Up-Down" },
              ]}
              onChange={(next) =>
                onChange({
                  ...op,
                  direction: next === "down" ? "down" : next === "up-down" ? "up-down" : "up",
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Step</span>
            <Select
              ariaLabel="Arpeggio step"
              value={String(op.step_divisions)}
              options={[
                { value: "8", label: "1/8" },
                { value: "16", label: "1/16" },
                { value: "32", label: "1/32" },
              ]}
              onChange={(next) => onChange({ ...op, step_divisions: Number(next) || 16 })}
            />
          </label>
        </div>
      )}

      {op.op === "archive-filter" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Include globs</span>
            <Input
              type="text"
              placeholder="*.json, src/*"
              value={op.include.join(", ")}
              onChange={(e) =>
                onChange({
                  ...op,
                  include: e.target.value
                    .split(",")
                    .map((s) => s.trim())
                    .filter(Boolean),
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Exclude globs</span>
            <Input
              type="text"
              placeholder="*.log, *.tmp"
              value={op.exclude.join(", ")}
              onChange={(e) =>
                onChange({
                  ...op,
                  exclude: e.target.value
                    .split(",")
                    .map((s) => s.trim())
                    .filter(Boolean),
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Strip OS Junk</span>
            <Select
              ariaLabel="Strip OS junk"
              value={op.strip_junk ? "true" : "false"}
              options={[
                { value: "true", label: "Yes" },
                { value: "false", label: "No" },
              ]}
              onChange={(next) => onChange({ ...op, strip_junk: next === "true" })}
            />
          </label>
        </div>
      )}

      {op.op === "archive-strip-prefix" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Prefix (optional)</span>
            <Input
              type="text"
              placeholder="release-v1.4"
              value={op.prefix ?? ""}
              onChange={(e) =>
                onChange({ ...op, prefix: e.target.value.trim() || null })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Levels</span>
            <Input
              type="number"
              min={1}
              max={8}
              numeric
              value={op.levels}
              onChange={(e) =>
                onChange({ ...op, levels: Math.max(1, Math.min(8, Number(e.target.value) || 1)) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "archive-add-prefix" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Root Prefix</span>
            <Input
              type="text"
              placeholder="release-v1.0"
              value={op.prefix}
              onChange={(e) => onChange({ ...op, prefix: e.target.value })}
            />
          </label>
        </div>
      )}

      {op.op === "archive-dedupe" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Mode</span>
            <Select
              ariaLabel="Archive dedupe mode"
              value={op.by_content ? "content" : "path"}
              options={[
                { value: "content", label: "By SHA-256 Content" },
                { value: "path", label: "By Path Only" },
              ]}
              onChange={(next) => onChange({ ...op, by_content: next === "content" })}
            />
          </label>
        </div>
      )}

      {op.op === "archive-normalize" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Sort</span>
            <Select
              ariaLabel="Sort entries"
              value={op.sort_entries ? "true" : "false"}
              options={[
                { value: "true", label: "Yes" },
                { value: "false", label: "No" },
              ]}
              onChange={(next) => onChange({ ...op, sort_entries: next === "true" })}
            />
          </label>
          <label className="op-mini-field">
            <span>Zero Timestamps</span>
            <Select
              ariaLabel="Zero timestamps"
              value={op.zero_timestamps ? "true" : "false"}
              options={[
                { value: "true", label: "Yes" },
                { value: "false", label: "No" },
              ]}
              onChange={(next) => onChange({ ...op, zero_timestamps: next === "true" })}
            />
          </label>
          <label className="op-mini-field">
            <span>Sanitize Paths</span>
            <Select
              ariaLabel="Sanitize paths"
              value={op.sanitize_paths ? "true" : "false"}
              options={[
                { value: "true", label: "Yes" },
                { value: "false", label: "No" },
              ]}
              onChange={(next) => onChange({ ...op, sanitize_paths: next === "true" })}
            />
          </label>
        </div>
      )}

      {op.op === "archive-recompress" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Level (0..9)</span>
            <Input
              type="number"
              min={0}
              max={9}
              numeric
              value={op.level}
              onChange={(e) =>
                onChange({ ...op, level: Math.max(0, Math.min(9, Number(e.target.value) || 0)) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "archive-flatten" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Separator (optional)</span>
            <Input
              type="text"
              placeholder="__"
              value={op.separator ?? ""}
              onChange={(e) =>
                onChange({ ...op, separator: e.target.value || null })
              }
            />
          </label>
        </div>
      )}

      {op.op === "archive-manifest" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Include SHA-256</span>
            <Select
              ariaLabel="Include SHA-256"
              value={op.include_sha256 ? "true" : "false"}
              options={[
                { value: "true", label: "Yes" },
                { value: "false", label: "No" },
              ]}
              onChange={(next) => onChange({ ...op, include_sha256: next === "true" })}
            />
          </label>
        </div>
      )}

      {op.op === "archive-rename" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>From</span>
            <Input
              type="text"
              placeholder="src/"
              value={op.from}
              onChange={(e) => onChange({ ...op, from: e.target.value })}
            />
          </label>
          <label className="op-mini-field">
            <span>To</span>
            <Input
              type="text"
              placeholder="dist/"
              value={op.to}
              onChange={(e) => onChange({ ...op, to: e.target.value })}
            />
          </label>
        </div>
      )}

      {op.op === "archive-chmod" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Glob Pattern (optional)</span>
            <Input
              type="text"
              placeholder="*.sh"
              value={op.pattern ?? ""}
              onChange={(e) =>
                onChange({ ...op, pattern: e.target.value.trim() || null })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>POSIX Mode</span>
            <Select
              ariaLabel="POSIX mode"
              value={op.mode.toString(8).padStart(3, "0")}
              options={[
                { value: "644", label: "0644 (rw-r--r--)" },
                { value: "755", label: "0755 (rwxr-xr-x)" },
                { value: "600", label: "0600 (rw-------)" },
                { value: "444", label: "0444 (r--r--r--)" },
              ]}
              onChange={(next) =>
                onChange({ ...op, mode: parseInt(next, 8) || 0o644 })
              }
            />
          </label>
        </div>
      )}

      {op.op === "web-redact-pii" && (
        <div className="op-row">
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.redact_emails}
              onChange={(e) => onChange({ ...op, redact_emails: e.target.checked })}
            />
            <span>Emails</span>
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.redact_tokens}
              onChange={(e) => onChange({ ...op, redact_tokens: e.target.checked })}
            />
            <span>Tokens / Cookies</span>
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.redact_ips}
              onChange={(e) => onChange({ ...op, redact_ips: e.target.checked })}
            />
            <span>IPv4s</span>
          </label>
        </div>
      )}

      {op.op === "web-strip-headers" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Headers (comma-separated)</span>
            <Input
              type="text"
              placeholder="X-Forwarded-For, X-Request-ID"
              value={op.headers.join(", ")}
              onChange={(e) =>
                onChange({
                  ...op,
                  headers: e.target.value
                    .split(",")
                    .map((s) => s.trim())
                    .filter(Boolean),
                })
              }
            />
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.strip_tracking}
              onChange={(e) => onChange({ ...op, strip_tracking: e.target.checked })}
            />
            <span>Strip Tracking &amp; utm_*</span>
          </label>
        </div>
      )}

      {op.op === "web-strip-attachments" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Keep MIME Prefixes (empty = strip all)</span>
            <Input
              type="text"
              placeholder="image/, application/pdf"
              value={op.keep_mime.join(", ")}
              onChange={(e) =>
                onChange({
                  ...op,
                  keep_mime: e.target.value
                    .split(",")
                    .map((s) => s.trim())
                    .filter(Boolean),
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "web-filter" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Query</span>
            <Input
              type="text"
              placeholder="timeout"
              value={op.query ?? ""}
              onChange={(e) => onChange({ ...op, query: e.target.value.trim() || null })}
            />
          </label>
          <label className="op-mini-field">
            <span>Sender / Domain</span>
            <Input
              type="text"
              placeholder="api.example.com"
              value={op.sender_or_domain ?? ""}
              onChange={(e) =>
                onChange({ ...op, sender_or_domain: e.target.value.trim() || null })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Min Status</span>
            <Input
              type="number"
              min={100}
              max={599}
              placeholder="400"
              value={op.min_status ?? ""}
              onChange={(e) =>
                onChange({
                  ...op,
                  min_status: e.target.value ? Number(e.target.value) : null,
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Max Status</span>
            <Input
              type="number"
              min={100}
              max={599}
              placeholder="599"
              value={op.max_status ?? ""}
              onChange={(e) =>
                onChange({
                  ...op,
                  max_status: e.target.value ? Number(e.target.value) : null,
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "web-dedupe" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Dedupe Strategy</span>
            <Select
              ariaLabel="Web dedupe mode"
              value={op.by_url_or_id ? "id" : "title"}
              options={[
                { value: "id", label: "By URL / GUID / Message-ID" },
                { value: "title", label: "By Title + Date" },
              ]}
              onChange={(next) => onChange({ ...op, by_url_or_id: next === "id" })}
            />
          </label>
        </div>
      )}

      {op.op === "web-sort" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Sort By</span>
            <Select
              ariaLabel="Web sort key"
              value={op.by}
              options={[
                { value: "date", label: "Date" },
                { value: "title", label: "Title / Subject" },
                { value: "duration", label: "Latency (ms)" },
                { value: "size", label: "Payload Size" },
              ]}
              onChange={(next) => onChange({ ...op, by: next })}
            />
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.descending}
              onChange={(e) => onChange({ ...op, descending: e.target.checked })}
            />
            <span>Descending</span>
          </label>
        </div>
      )}

      {op.op === "web-limit" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Max Items</span>
            <Input
              type="number"
              min={1}
              max={10000}
              value={op.limit}
              onChange={(e) =>
                onChange({ ...op, limit: Math.max(1, Number(e.target.value) || 1) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "web-canonicalize-urls" && (
        <div className="op-row">
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.force_https}
              onChange={(e) => onChange({ ...op, force_https: e.target.checked })}
            />
            <span>Force HTTPS</span>
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.strip_fragments}
              onChange={(e) => onChange({ ...op, strip_fragments: e.target.checked })}
            />
            <span>Strip #fragments</span>
          </label>
        </div>
      )}

      {op.op === "web-extract-links" && (
        <div className="op-row">
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.unique_only}
              onChange={(e) => onChange({ ...op, unique_only: e.target.checked })}
            />
            <span>Unique links only</span>
          </label>
        </div>
      )}

      {op.op === "log-filter" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Min Severity</span>
            <Select
              ariaLabel="Minimum log severity"
              value={op.min_severity ?? ""}
              options={[
                { value: "", label: "Any" },
                { value: "debug", label: "DEBUG+" },
                { value: "info", label: "INFO+" },
                { value: "warn", label: "WARN+" },
                { value: "error", label: "ERROR+" },
                { value: "fatal", label: "FATAL" },
              ]}
              onChange={(next) => onChange({ ...op, min_severity: next || null })}
            />
          </label>
          <label className="op-mini-field">
            <span>Service / Host</span>
            <Input
              type="text"
              placeholder="payments"
              value={op.service ?? ""}
              onChange={(e) => onChange({ ...op, service: e.target.value.trim() || null })}
            />
          </label>
          <label className="op-mini-field">
            <span>Query</span>
            <Input
              type="text"
              placeholder="timeout"
              value={op.query ?? ""}
              onChange={(e) => onChange({ ...op, query: e.target.value.trim() || null })}
            />
          </label>
          <label className="op-mini-field">
            <span>Min HTTP Status</span>
            <Input
              type="number"
              min={100}
              max={599}
              placeholder="500"
              value={op.min_status ?? ""}
              onChange={(e) =>
                onChange({
                  ...op,
                  min_status: e.target.value ? Number(e.target.value) : null,
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "log-redact-pii" && (
        <div className="op-row">
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.redact_emails}
              onChange={(e) => onChange({ ...op, redact_emails: e.target.checked })}
            />
            <span>Emails</span>
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.redact_tokens}
              onChange={(e) => onChange({ ...op, redact_tokens: e.target.checked })}
            />
            <span>Tokens / Passwords</span>
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.redact_ips}
              onChange={(e) => onChange({ ...op, redact_ips: e.target.checked })}
            />
            <span>IPv4s</span>
          </label>
        </div>
      )}

      {op.op === "log-sort" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Sort By</span>
            <Select
              ariaLabel="Log sort key"
              value={op.by}
              options={[
                { value: "timestamp", label: "Timestamp" },
                { value: "severity", label: "Severity" },
                { value: "duration", label: "Duration (ms)" },
                { value: "value", label: "Value / Samples" },
              ]}
              onChange={(next) => onChange({ ...op, by: next })}
            />
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.descending}
              onChange={(e) => onChange({ ...op, descending: e.target.checked })}
            />
            <span>Descending</span>
          </label>
        </div>
      )}

      {op.op === "log-time-shift" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Offset (ms)</span>
            <Input
              type="number"
              step={1000}
              value={op.offset_ms}
              onChange={(e) => onChange({ ...op, offset_ms: Number(e.target.value) || 0 })}
            />
          </label>
        </div>
      )}

      {op.op === "log-extract-fields" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Keep Fields (optional, comma-separated)</span>
            <Input
              type="text"
              placeholder="status, duration_ms, trace_id"
              value={op.keep_fields.join(", ")}
              onChange={(e) =>
                onChange({
                  ...op,
                  keep_fields: e.target.value
                    .split(",")
                    .map((s) => s.trim())
                    .filter(Boolean),
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "log-sample" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Keep Every N</span>
            <Input
              type="number"
              min={1}
              max={1000}
              value={op.every_n}
              onChange={(e) =>
                onChange({ ...op, every_n: Math.max(1, Number(e.target.value) || 1) })
              }
            />
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.keep_errors}
              onChange={(e) => onChange({ ...op, keep_errors: e.target.checked })}
            />
            <span>Always Keep Errors</span>
          </label>
        </div>
      )}

      {op.op === "log-limit" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Max Entries</span>
            <Input
              type="number"
              min={1}
              max={16384}
              value={op.limit}
              onChange={(e) =>
                onChange({ ...op, limit: Math.max(1, Number(e.target.value) || 1) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "log-anonymize-ip" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>IPv4 Prefix Bits</span>
            <Select
              ariaLabel="IPv4 subnet prefix length"
              value={String(op.ipv4_prefix_bits)}
              options={[
                { value: "24", label: "/24 (keep 3 octets)" },
                { value: "16", label: "/16 (keep 2 octets)" },
                { value: "8", label: "/8 (keep 1 octet)" },
              ]}
              onChange={(next) =>
                onChange({ ...op, ipv4_prefix_bits: Number(next) || 24 })
              }
            />
          </label>
        </div>
      )}

      {op.op === "log-correlate-trace" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Trace ID Filter (optional)</span>
            <Input
              type="text"
              placeholder="all traces"
              value={op.trace_id ?? ""}
              onChange={(e) =>
                onChange({ ...op, trace_id: e.target.value.trim() || null })
              }
            />
          </label>
        </div>
      )}

      {op.op === "log-cluster-patterns" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Min Occurrences</span>
            <Input
              type="number"
              min={1}
              max={10000}
              value={op.min_count}
              onChange={(e) =>
                onChange({ ...op, min_count: Math.max(1, Number(e.target.value) || 1) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "sec-sort" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Sort By</span>
            <Select
              ariaLabel="Security sort key"
              value={op.by}
              options={[
                { value: "name", label: "Name / Subject" },
                { value: "expiry", label: "Expiry" },
                { value: "kind", label: "Kind" },
                { value: "fingerprint", label: "Fingerprint" },
              ]}
              onChange={(next) => onChange({ ...op, by: next })}
            />
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.descending}
              onChange={(e) => onChange({ ...op, descending: e.target.checked })}
            />
            <span>Descending</span>
          </label>
        </div>
      )}

      {op.op === "net-filter" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Protocol / Type</span>
            <Input
              type="text"
              placeholder="tcp / a / mx"
              value={op.protocol ?? ""}
              onChange={(e) => onChange({ ...op, protocol: e.target.value.trim() || null })}
            />
          </label>
          <label className="op-mini-field">
            <span>Port</span>
            <Input
              type="number"
              min={1}
              max={65535}
              placeholder="443"
              value={op.port ?? ""}
              onChange={(e) =>
                onChange({ ...op, port: e.target.value ? Number(e.target.value) : null })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>IP / Host</span>
            <Input
              type="text"
              placeholder="203.0.113"
              value={op.ip_or_host ?? ""}
              onChange={(e) => onChange({ ...op, ip_or_host: e.target.value.trim() || null })}
            />
          </label>
        </div>
      )}

      {op.op === "net-anonymize-ip" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>IPv4 Prefix Bits</span>
            <Select
              ariaLabel="Network IPv4 prefix length"
              value={String(op.ipv4_prefix_bits)}
              options={[
                { value: "24", label: "/24 (keep 3 octets)" },
                { value: "16", label: "/16 (keep 2 octets)" },
                { value: "8", label: "/8 (keep 1 octet)" },
              ]}
              onChange={(next) => onChange({ ...op, ipv4_prefix_bits: Number(next) || 24 })}
            />
          </label>
        </div>
      )}

      {op.op === "net-sort" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Sort By</span>
            <Select
              ariaLabel="Network sort key"
              value={op.by}
              options={[
                { value: "bytes", label: "Bytes" },
                { value: "timestamp", label: "Timestamp" },
                { value: "port", label: "Port" },
                { value: "name", label: "Host / Source" },
              ]}
              onChange={(next) => onChange({ ...op, by: next })}
            />
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.descending}
              onChange={(e) => onChange({ ...op, descending: e.target.checked })}
            />
            <span>Descending</span>
          </label>
        </div>
      )}

      {op.op === "net-limit" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Max Records</span>
            <Input
              type="number"
              min={1}
              max={16384}
              value={op.limit}
              onChange={(e) =>
                onChange({ ...op, limit: Math.max(1, Number(e.target.value) || 1) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "sec-filter-license" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Allow Licenses</span>
            <Input
              value={op.allow.join(", ")}
              placeholder="MIT, Apache-2.0"
              onChange={(e) =>
                onChange({
                  ...op,
                  allow: e.target.value
                    .split(",")
                    .map((s) => s.trim())
                    .filter(Boolean),
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Deny Licenses</span>
            <Input
              value={op.deny.join(", ")}
              placeholder="GPL, AGPL, SSPL"
              onChange={(e) =>
                onChange({
                  ...op,
                  deny: e.target.value
                    .split(",")
                    .map((s) => s.trim())
                    .filter(Boolean),
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "net-filter-bpf" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>BPF Expression</span>
            <Input
              value={op.expr}
              placeholder="tcp and port 443 and not icmp"
              onChange={(e) => onChange({ ...op, expr: e.target.value })}
            />
          </label>
        </div>
      )}

      {op.op === "devops-pin-versions" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Default Tag</span>
            <Input
              value={op.default_tag}
              placeholder="1.0.0"
              onChange={(e) => onChange({ ...op, default_tag: e.target.value })}
            />
          </label>
        </div>
      )}

      {op.op === "devops-filter" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Kind</span>
            <Input
              value={op.kind ?? ""}
              placeholder="Deployment, resource, endpoint"
              onChange={(e) => onChange({ ...op, kind: e.target.value || null })}
            />
          </label>
          <label className="op-mini-field">
            <span>Query</span>
            <Input
              value={op.query ?? ""}
              placeholder="api, postgres"
              onChange={(e) => onChange({ ...op, query: e.target.value || null })}
            />
          </label>
        </div>
      )}

      {op.op === "devops-sort" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Sort By</span>
            <Select
              ariaLabel="Sort DevOps items by"
              value={op.by}
              options={[
                { value: "name", label: "Name" },
                { value: "kind", label: "Kind" },
                { value: "risk", label: "Security Risk" },
                { value: "deps", label: "Dependency Order (Topo)" },
              ]}
              onChange={(next) => onChange({ ...op, by: next })}
            />
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.descending}
              onChange={(e) => onChange({ ...op, descending: e.target.checked })}
            />
            <span>Descending</span>
          </label>
        </div>
      )}

      {op.op === "fin-convert-currency" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Currency</span>
            <Input
              value={op.target_currency}
              placeholder="USD"
              onChange={(e) => onChange({ ...op, target_currency: e.target.value.toUpperCase() || "USD" })}
            />
          </label>
          <label className="op-mini-field">
            <span>FX Rate</span>
            <Input
              type="number"
              step={0.01}
              min={0.0001}
              numeric
              value={op.rate}
              onChange={(e) => onChange({ ...op, rate: Math.max(0.0001, Number(e.target.value) || 1) })}
            />
          </label>
        </div>
      )}

      {op.op === "fin-filter" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Query</span>
            <Input
              value={op.query ?? ""}
              placeholder="AWS, Stripe"
              onChange={(e) => onChange({ ...op, query: e.target.value || null })}
            />
          </label>
          <label className="op-mini-field">
            <span>Direction</span>
            <Select
              ariaLabel="Transaction direction"
              value={op.direction ?? ""}
              options={[
                { value: "", label: "All" },
                { value: "credit", label: "Credits (+)" },
                { value: "debit", label: "Debits (-)" },
              ]}
              onChange={(next) => onChange({ ...op, direction: next || null })}
            />
          </label>
        </div>
      )}

      {op.op === "fin-sort" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Sort By</span>
            <Select
              ariaLabel="Sort transactions by"
              value={op.by}
              options={[
                { value: "date", label: "Date" },
                { value: "amount", label: "Amount" },
                { value: "payee", label: "Payee" },
                { value: "category", label: "Category" },
              ]}
              onChange={(next) => onChange({ ...op, by: next })}
            />
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.descending}
              onChange={(e) => onChange({ ...op, descending: e.target.checked })}
            />
            <span>Descending</span>
          </label>
        </div>
      )}

      {op.op === "fin-split-tax" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Tax %</span>
            <Input
              type="number"
              step={0.25}
              min={0.1}
              max={99}
              numeric
              value={op.rate_pct}
              onChange={(e) =>
                onChange({ ...op, rate_pct: Math.min(99, Math.max(0.1, Number(e.target.value) || 20)) })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Tax Account</span>
            <Input
              value={op.tax_account}
              placeholder="Expenses:Taxes"
              onChange={(e) => onChange({ ...op, tax_account: e.target.value || "Expenses:Taxes" })}
            />
          </label>
        </div>
      )}

      {op.op === "acad-filter-year" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Min Year</span>
            <Input
              type="number"
              numeric
              value={op.min_year ?? ""}
              placeholder="2015"
              onChange={(e) =>
                onChange({ ...op, min_year: e.target.value ? Number(e.target.value) : null })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Max Year</span>
            <Input
              type="number"
              numeric
              value={op.max_year ?? ""}
              placeholder="2026"
              onChange={(e) =>
                onChange({ ...op, max_year: e.target.value ? Number(e.target.value) : null })
              }
            />
          </label>
        </div>
      )}

      {op.op === "acad-filter-type" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Entry Type / Predicate</span>
            <Input
              value={op.entry_type}
              placeholder="article"
              onChange={(e) => onChange({ ...op, entry_type: e.target.value })}
            />
          </label>
        </div>
      )}

      {op.op === "acad-sort" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Sort By</span>
            <Select
              ariaLabel="Sort citations by"
              value={op.by}
              options={[
                { value: "year", label: "Year" },
                { value: "author", label: "Author" },
                { value: "title", label: "Title" },
                { value: "key", label: "Citation Key" },
              ]}
              onChange={(next) => onChange({ ...op, by: next })}
            />
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.descending}
              onChange={(e) => onChange({ ...op, descending: e.target.checked })}
            />
            <span>Descending</span>
          </label>
        </div>
      )}

      {op.op === "acad-format-style" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Citation Style</span>
            <Select
              ariaLabel="Citation bibliography style"
              value={op.style}
              options={[
                { value: "apa", label: "APA" },
                { value: "ieee", label: "IEEE" },
                { value: "chicago", label: "Chicago" },
              ]}
              onChange={(next) => onChange({ ...op, style: next })}
            />
          </label>
        </div>
      )}

      {op.op === "ml-convert-chat-schema" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Chat Schema</span>
            <Select
              ariaLabel="Target chat schema"
              value={op.schema}
              options={[
                { value: "openai", label: "OpenAI Messages" },
                { value: "sharegpt", label: "ShareGPT Conversations" },
                { value: "alpaca", label: "Alpaca Instruction" },
                { value: "dpo", label: "DPO Chosen/Rejected" },
              ]}
              onChange={(next) => onChange({ ...op, schema: next })}
            />
          </label>
        </div>
      )}

      {op.op === "ml-filter-examples" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Query</span>
            <Input
              value={op.query ?? ""}
              placeholder="substring..."
              onChange={(e) => onChange({ ...op, query: e.target.value || null })}
            />
          </label>
          <label className="op-mini-field">
            <span>Min Tok</span>
            <Input
              type="number"
              numeric
              value={op.min_tokens ?? ""}
              onChange={(e) =>
                onChange({ ...op, min_tokens: e.target.value ? Number(e.target.value) : null })
              }
            />
          </label>
        </div>
      )}

      {op.op === "ml-edit-metadata" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Key</span>
            <Input
              value={op.key}
              onChange={(e) => onChange({ ...op, key: e.target.value })}
            />
          </label>
          <label className="op-mini-field">
            <span>Value</span>
            <Input
              value={op.value}
              onChange={(e) => onChange({ ...op, value: e.target.value })}
            />
          </label>
        </div>
      )}

      {op.op === "ml-quantize-estimate" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Precision</span>
            <Select
              ariaLabel="Quantization bit width"
              value={String(op.bits)}
              options={[
                { value: "4", label: "4-bit (Q4_K)" },
                { value: "8", label: "8-bit (Q8_0)" },
                { value: "16", label: "16-bit (BF16)" },
              ]}
              onChange={(next) => onChange({ ...op, bits: Number(next) || 4 })}
            />
          </label>
        </div>
      )}

      {op.op === "ml-sort" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Sort ML By</span>
            <Select
              ariaLabel="Sort ML items by"
              value={op.by}
              options={[
                { value: "name", label: "Name" },
                { value: "params", label: "Parameters" },
                { value: "tokens", label: "Tokens" },
                { value: "score", label: "Eval Score" },
              ]}
              onChange={(next) => onChange({ ...op, by: next })}
            />
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.descending}
              onChange={(e) => onChange({ ...op, descending: e.target.checked })}
            />
            <span>Descending</span>
          </label>
        </div>
      )}

      {op.op === "ml-truncate-tokens" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Max Tokens</span>
            <Input
              type="number"
              min={16}
              max={131072}
              step={64}
              numeric
              value={op.max_tokens}
              onChange={(e) =>
                onChange({ ...op, max_tokens: Math.max(16, Number(e.target.value) || 2048) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "med-filter-observations" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Code</span>
            <Input
              type="text"
              placeholder="2345-7 / GLU"
              value={op.code ?? ""}
              onChange={(e) => onChange({ ...op, code: e.target.value || null })}
            />
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.abnormal_only}
              onChange={(e) => onChange({ ...op, abnormal_only: e.target.checked })}
            />
            <span>Abnormal Only</span>
          </label>
        </div>
      )}

      {op.op === "med-window-level" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Center (WL)</span>
            <Input
              type="number"
              numeric
              value={op.center}
              onChange={(e) => onChange({ ...op, center: Number(e.target.value) || 0 })}
            />
          </label>
          <label className="op-mini-field">
            <span>Width (WW)</span>
            <Input
              type="number"
              min={1}
              numeric
              value={op.width}
              onChange={(e) => onChange({ ...op, width: Math.max(1, Number(e.target.value) || 1) })}
            />
          </label>
        </div>
      )}

      {op.op === "med-sort" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Sort Clinical By</span>
            <Select
              ariaLabel="Sort clinical items by"
              value={op.by}
              options={[
                { value: "code", label: "Code" },
                { value: "value", label: "Value" },
                { value: "time", label: "Timestamp" },
                { value: "name", label: "Name" },
              ]}
              onChange={(next) => onChange({ ...op, by: next })}
            />
          </label>
          <label className="op-check">
            <input
              type="checkbox"
              checked={op.descending}
              onChange={(e) => onChange({ ...op, descending: e.target.checked })}
            />
            <span>Descending</span>
          </label>
        </div>
      )}

      {op.op === "med-resample-signal" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Target Rate (Hz)</span>
            <Input
              type="number"
              min={1}
              max={10000}
              step={10}
              numeric
              value={op.target_hz}
              onChange={(e) =>
                onChange({ ...op, target_hz: Math.max(1, Number(e.target.value) || 250) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "game-scale-voxels" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Scale Factor</span>
            <Input
              type="number"
              min={0.125}
              max={4}
              step={0.125}
              numeric
              value={op.factor}
              onChange={(e) =>
                onChange({ ...op, factor: Math.max(0.125, Number(e.target.value) || 0.5) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "game-trim-mocap" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Start Frame</span>
            <Input
              type="number"
              min={0}
              numeric
              value={op.start_frame}
              onChange={(e) =>
                onChange({ ...op, start_frame: Math.max(0, Number(e.target.value) || 0) })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>End Frame</span>
            <Input
              type="number"
              min={0}
              numeric
              value={op.end_frame ?? ""}
              placeholder="end"
              onChange={(e) =>
                onChange({ ...op, end_frame: e.target.value ? Number(e.target.value) : null })
              }
            />
          </label>
        </div>
      )}

      {op.op === "game-resample-mocap" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Target FPS</span>
            <Input
              type="number"
              min={1}
              max={240}
              numeric
              value={op.target_fps}
              onChange={(e) =>
                onChange({ ...op, target_fps: Math.max(1, Number(e.target.value) || 30) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "game-quantize-palette" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Max Colors</span>
            <Input
              type="number"
              min={2}
              max={256}
              numeric
              value={op.max_colors}
              onChange={(e) =>
                onChange({ ...op, max_colors: Math.max(2, Number(e.target.value) || 16) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "game-filter-regions" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Query</span>
            <Input
              type="text"
              value={op.query ?? ""}
              placeholder="sprite / node"
              onChange={(e) => onChange({ ...op, query: e.target.value || null })}
            />
          </label>
          <label className="op-mini-field">
            <span>Min Size (px)</span>
            <Input
              type="number"
              min={0}
              numeric
              value={op.min_size ?? ""}
              placeholder="any"
              onChange={(e) =>
                onChange({ ...op, min_size: e.target.value ? Number(e.target.value) : null })
              }
            />
          </label>
        </div>
      )}

      {op.op === "game-sort" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Sort By</span>
            <Select
              ariaLabel="Game sort key"
              value={op.by}
              onChange={(v) => onChange({ ...op, by: v })}
              options={[
                { value: "name", label: "Name" },
                { value: "size", label: "Size" },
                { value: "id", label: "ID" },
              ]}
            />
          </label>
          <label className="op-check-label" style={{ alignSelf: "flex-end", paddingBottom: 6 }}>
            <input
              type="checkbox"
              checked={op.descending}
              onChange={(e) => onChange({ ...op, descending: e.target.checked })}
            />
            <span>Descending</span>
          </label>
        </div>
      )}

      {op.op === "telem-filter-ids" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>CAN IDs</span>
            <Input
              type="text"
              value={op.can_ids.join(", ")}
              placeholder="0x100, 0x201"
              onChange={(e) =>
                onChange({
                  ...op,
                  can_ids: e.target.value
                    .split(",")
                    .map((s) => s.trim())
                    .filter(Boolean),
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Topics</span>
            <Input
              type="text"
              value={op.topics.join(", ")}
              placeholder="/imu/data, /odom"
              onChange={(e) =>
                onChange({
                  ...op,
                  topics: e.target.value
                    .split(",")
                    .map((s) => s.trim())
                    .filter(Boolean),
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Query</span>
            <Input
              type="text"
              value={op.query ?? ""}
              placeholder="substring..."
              onChange={(e) =>
                onChange({
                  ...op,
                  query: e.target.value || null,
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "telem-resample" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Target Rate (Hz)</span>
            <Input
              type="number"
              step={1}
              min={0.1}
              max={1000}
              numeric
              value={op.target_hz}
              onChange={(e) =>
                onChange({ ...op, target_hz: Math.max(0.1, Number(e.target.value) || 10) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "telem-rebase-time" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Start Time (s)</span>
            <Input
              type="number"
              step={0.1}
              numeric
              value={op.start_sec}
              onChange={(e) => onChange({ ...op, start_sec: Number(e.target.value) || 0 })}
            />
          </label>
        </div>
      )}

      {op.op === "telem-anonymize-gps" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Decimals (0..6)</span>
            <Input
              type="number"
              min={0}
              max={6}
              numeric
              value={op.precision_decimals}
              onChange={(e) =>
                onChange({
                  ...op,
                  precision_decimals: Math.min(6, Math.max(0, Math.round(Number(e.target.value) || 0))),
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Shift Lat (°)</span>
            <Input
              type="number"
              step={0.01}
              numeric
              value={op.shift_lat}
              onChange={(e) => onChange({ ...op, shift_lat: Number(e.target.value) || 0 })}
            />
          </label>
          <label className="op-mini-field">
            <span>Shift Lon (°)</span>
            <Input
              type="number"
              step={0.01}
              numeric
              value={op.shift_lon}
              onChange={(e) => onChange({ ...op, shift_lon: Number(e.target.value) || 0 })}
            />
          </label>
        </div>
      )}

      {op.op === "telem-clamp-limits" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Max Alt (m)</span>
            <Input
              type="number"
              min={1}
              numeric
              value={op.max_altitude_m ?? ""}
              placeholder="e.g. 120"
              onChange={(e) =>
                onChange({
                  ...op,
                  max_altitude_m: e.target.value ? Number(e.target.value) : null,
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Max Speed (m/s)</span>
            <Input
              type="number"
              min={0.1}
              step={0.5}
              numeric
              value={op.max_speed_mps ?? ""}
              placeholder="e.g. 12"
              onChange={(e) =>
                onChange({
                  ...op,
                  max_speed_mps: e.target.value ? Number(e.target.value) : null,
                })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Max Effort</span>
            <Input
              type="number"
              min={1}
              numeric
              value={op.max_effort ?? ""}
              placeholder="e.g. 80"
              onChange={(e) =>
                onChange({
                  ...op,
                  max_effort: e.target.value ? Number(e.target.value) : null,
                })
              }
            />
          </label>
        </div>
      )}

      {op.op === "telem-sort" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Sort By</span>
            <Select
              ariaLabel="Telemetry sort key"
              value={op.by}
              onChange={(v) => onChange({ ...op, by: v })}
              options={[
                { value: "time", label: "Time" },
                { value: "id", label: "ID" },
                { value: "name", label: "Name" },
              ]}
            />
          </label>
          <label className="op-check-label" style={{ alignSelf: "flex-end", paddingBottom: 6 }}>
            <input
              type="checkbox"
              checked={op.descending}
              onChange={(e) => onChange({ ...op, descending: e.target.checked })}
            />
            <span>Descending</span>
          </label>
        </div>
      )}

      {op.op === "audio-fade" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>In (s)</span>
            <Input
              type="number"
              step={0.05}
              min={0}
              numeric
              value={op.fade_in_secs}
              onChange={(e) =>
                onChange({ ...op, fade_in_secs: Math.max(0, Number(e.target.value) || 0) })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Out (s)</span>
            <Input
              type="number"
              step={0.05}
              min={0}
              numeric
              value={op.fade_out_secs}
              onChange={(e) =>
                onChange({ ...op, fade_out_secs: Math.max(0, Number(e.target.value) || 0) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "audio-trim" && (
        <div className="op-row">
          <label className="op-mini-field">
            <span>Start (s)</span>
            <Input
              type="number"
              step={0.05}
              min={0}
              numeric
              value={op.start_secs}
              onChange={(e) =>
                onChange({ ...op, start_secs: Math.max(0, Number(e.target.value) || 0) })
              }
            />
          </label>
          <label className="op-mini-field">
            <span>Dur (s)</span>
            <Input
              type="number"
              step={0.05}
              min={0.05}
              numeric
              value={op.duration_secs ?? 0.5}
              onChange={(e) =>
                onChange({ ...op, duration_secs: Math.max(0.05, Number(e.target.value) || 0.5) })
              }
            />
          </label>
        </div>
      )}

      {op.op === "vision-redact" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
            <label className="op-check-label">
              <input
                type="checkbox"
                checked={op.faces}
                onChange={(e) => onChange({ ...op, faces: e.target.checked })}
              />
              Faces
            </label>
            <label className="op-check-label">
              <input
                type="checkbox"
                checked={op.text}
                onChange={(e) => onChange({ ...op, text: e.target.checked })}
              />
              OCR Text
            </label>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11.5 }}>
            <span style={{ color: "var(--ink-muted)", minWidth: 44 }}>Blur</span>
            <Slider
              ariaLabel="Redaction blur radius"
              min={4}
              max={32}
              step={2}
              value={op.blur_radius}
              onChange={(blur_radius) => onChange({ ...op, blur_radius })}
            />
            <span className="num" style={{ minWidth: 34, textAlign: "right" }}>
              {op.blur_radius}px
            </span>
          </div>
        </div>
      )}

      {op.op === "coreml" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <Input
            mono
            value={op.model}
            placeholder="model.mlpackage or ~/.config/export2/models/..."
            onChange={(e) => onChange({ ...op, model: e.target.value })}
          />
          <Select<"ane" | "all" | "gpu" | "cpu">
            ariaLabel="Core ML compute units"
            value={op.compute}
            options={[
              { value: "ane", label: "Apple Neural Engine (ANE)" },
              { value: "all", label: "All (ANE + GPU + CPU)" },
              { value: "gpu", label: "Metal GPU" },
              { value: "cpu", label: "CPU Only" },
            ]}
            onChange={(compute) => onChange({ ...op, compute })}
          />
        </div>
      )}
    </div>
  );
}
