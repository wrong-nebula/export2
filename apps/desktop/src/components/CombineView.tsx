import { useEffect, useMemo, useRef, useState } from "react";
import {
  Badge,
  Button,
  ColorPicker,
  MorphButton,
  SegmentedControl,
  Slider,
} from "@export2/ui";
import {
  combineAssembleApng,
  combineAssembleGif,
  combineContactSheet,
  combineMergeArchives,
  combineMergeAcademic,
  combineMergeBio,
  combineMergeCad,
  combineMergeDevops,
  combineMergeFinance,
  combineMergeGeo,
  combineMergeLocales,
  combineMergeLogs,
  combineMergeMl,
  combineMergeMed,
  combineMergeGame,
  combineMergeTelemetry,
  combineMergeMusic,
  combineMergeNetwork,
  combineMergePdf,
  combineMergeSecurity,
  combineMergeWeb,
  combineMergeXlsx,
  combinePackAtlas,
  triggerBrowserDownload,
} from "../api";
import type { AtlasManifest, Format, QueuedAsset } from "../types";
import {
  CheckIcon,
  CopyIcon,
  ExportIcon,
  FilmIcon,
  LayersIcon,
  PlusIcon,
  SparklesIcon,
  UploadIcon,
} from "./Icons";

type CombineMode = "atlas" | "contact-sheet" | "gif" | "video" | "merge-pdf" | "merge-xlsx" | "merge-loc" | "merge-geo" | "merge-bio" | "merge-cad" | "merge-music" | "merge-archive" | "merge-web" | "merge-log" | "merge-sec" | "merge-net" | "merge-devops" | "merge-fin" | "merge-acad" | "merge-ml" | "merge-med" | "merge-game" | "merge-telemetry";
type VideoTargetMode = "gif" | "contact-sheet" | "atlas";

interface ExtractedFrame {
  name: string;
  bytesBase64: string;
  dataUrl: string;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function synthesizeDemoVideoFrames(frameCount: number, width: number): ExtractedFrame[] {
  const height = Math.max(96, Math.round((width * 9) / 16));
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) return [];

  const frames: ExtractedFrame[] = [];
  for (let i = 0; i < frameCount; i++) {
    const t = i / Math.max(1, frameCount);
    const angle = t * Math.PI * 2;

    // Studio backdrop gradient
    const grad = ctx.createLinearGradient(0, 0, width, height);
    grad.addColorStop(0, "#141418");
    grad.addColorStop(1, "#232533");
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, width, height);

    // Subtle grid lines
    ctx.strokeStyle = "rgba(255,255,255,0.06)";
    ctx.lineWidth = 1;
    const step = Math.max(16, Math.round(width / 10));
    for (let x = 0; x < width; x += step) {
      ctx.beginPath();
      ctx.moveTo(x, 0);
      ctx.lineTo(x, height);
      ctx.stroke();
    }

    // Orbiting studio accent orb
    const cx = width * 0.5 + Math.cos(angle) * width * 0.24;
    const cy = height * 0.5 + Math.sin(angle * 2) * height * 0.16;
    const r = Math.max(14, Math.round(height * 0.19));
    const orb = ctx.createRadialGradient(cx - r * 0.3, cy - r * 0.3, 2, cx, cy, r);
    orb.addColorStop(0, "#93c5fd");
    orb.addColorStop(0.55, "#2563eb");
    orb.addColorStop(1, "#1e3a8a");
    ctx.fillStyle = orb;
    ctx.beginPath();
    ctx.arc(cx, cy, r, 0, Math.PI * 2);
    ctx.fill();

    // Rotating crisp wireframe diamond in center
    ctx.save();
    ctx.translate(width * 0.5, height * 0.5);
    ctx.rotate(angle);
    const s = height * 0.24;
    ctx.strokeStyle = "#f59e0b";
    ctx.lineWidth = Math.max(2, width / 110);
    ctx.strokeRect(-s * 0.7, -s * 0.7, s * 1.4, s * 1.4);
    ctx.restore();

    // Progress timeline bar
    ctx.fillStyle = "rgba(255,255,255,0.16)";
    ctx.fillRect(14, height - 12, width - 28, 4);
    ctx.fillStyle = "#38bdf8";
    ctx.fillRect(14, height - 12, Math.round((width - 28) * ((i + 1) / frameCount)), 4);

    // Frame stamp
    ctx.fillStyle = "rgba(255,255,255,0.82)";
    ctx.font = `600 ${Math.max(10, Math.round(height * 0.085))}px ui-monospace, monospace`;
    ctx.fillText(`EXPORT2 CLIP  F${String(i + 1).padStart(2, "0")}/${frameCount}`, 14, 22);

    const dataUrl = canvas.toDataURL("image/png");
    const bytesBase64 = dataUrl.split(",")[1] ?? "";
    frames.push({
      name: `frame_${String(i + 1).padStart(2, "0")}.png`,
      bytesBase64,
      dataUrl,
    });
  }
  return frames;
}

async function extractVideoFramesFromUrl(
  videoUrl: string,
  startSec: number,
  durationSec: number,
  fps: number,
  targetWidth: number,
): Promise<{ frames: ExtractedFrame[]; totalDuration: number }> {
  const video = document.createElement("video");
  video.muted = true;
  video.playsInline = true;
  video.crossOrigin = "anonymous";
  video.src = videoUrl;

  await new Promise<void>((resolve, reject) => {
    video.onloadedmetadata = () => resolve();
    video.onerror = () => reject(new Error("Could not decode video metadata in browser"));
  });

  const totalDuration = Number.isFinite(video.duration) && video.duration > 0 ? video.duration : 3;
  const clampedStart = Math.max(0, Math.min(startSec, Math.max(0, totalDuration - 0.1)));
  const clampedDur = Math.max(0.2, Math.min(durationSec, totalDuration - clampedStart));
  const count = Math.max(2, Math.min(24, Math.round(clampedDur * fps)));

  const aspect =
    video.videoWidth > 0 && video.videoHeight > 0 ? video.videoHeight / video.videoWidth : 9 / 16;
  const width = Math.max(120, Math.min(640, targetWidth));
  const height = Math.max(68, Math.round(width * aspect));

  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas 2D context unavailable");

  const frames: ExtractedFrame[] = [];
  for (let i = 0; i < count; i++) {
    const t = clampedStart + (clampedDur * i) / Math.max(1, count - 1);
    await new Promise<void>((resolve) => {
      const done = () => {
        video.removeEventListener("seeked", done);
        resolve();
      };
      video.addEventListener("seeked", done);
      video.currentTime = Math.min(totalDuration - 0.02, Math.max(0, t));
    });
    ctx.drawImage(video, 0, 0, width, height);
    const dataUrl = canvas.toDataURL("image/png");
    frames.push({
      name: `clip_${String(i + 1).padStart(2, "0")}.png`,
      bytesBase64: dataUrl.split(",")[1] ?? "",
      dataUrl,
    });
  }
  return { frames, totalDuration };
}

export function CombineView({
  assets,
  onLoadAllSamples,
  onNotify,
}: {
  assets: QueuedAsset[];
  onLoadAllSamples: () => Promise<void>;
  onNotify: (text: string, tone?: "neutral" | "ok" | "error") => void;
}) {
  const [mode, setMode] = useState<CombineMode>("atlas");
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [padding, setPadding] = useState(6);
  const [maxWidth, setMaxWidth] = useState(1024);
  const [columns, setColumns] = useState(2);
  const [cellSize, setCellSize] = useState(220);
  const [gap, setGap] = useState(14);
  const [sheetBg, setSheetBg] = useState("#f5f4f0");
  const [sheetFmt, setSheetFmt] = useState<Format>("png");
  const [locMergeFmt, setLocMergeFmt] = useState<"xcstrings" | "xliff" | "xlsx" | "csv">("xcstrings");
  const [geoMergeFmt, setGeoMergeFmt] = useState<"geojson" | "kml" | "kmz" | "gpx" | "topojson" | "svg">("geojson");
  const [bioMergeFmt, setBioMergeFmt] = useState<"fasta" | "fastq" | "gff3" | "bed" | "pdb" | "sdf" | "svg">("fasta");
  const [cadMergeFmt, setCadMergeFmt] = useState<"dxf" | "gerber" | "kicad-pcb" | "gcode" | "svg" | "stl" | "glb">("dxf");
  const [musicMergeFmt, setMusicMergeFmt] = useState<"midi" | "musicxml" | "mxl" | "abc" | "lilypond" | "midcsv" | "svg">("midi");
  const [archiveMergeFmt, setArchiveMergeFmt] = useState<"zip" | "tar" | "tar.gz" | "cpio" | "ar" | "deb" | "whl" | "jar" | "svg">("zip");
  const [webMergeFmt, setWebMergeFmt] = useState<"mbox" | "eml" | "har" | "warc" | "rss" | "atom" | "jsonfeed" | "opml" | "svg">("mbox");
  const [logMergeFmt, setLogMergeFmt] = useState<"logfmt" | "syslog" | "cef" | "leef" | "clf" | "otlp" | "ctrace" | "folded" | "prom" | "svg">("logfmt");
  const [secMergeFmt, setSecMergeFmt] = useState<"pem" | "jwks" | "sshkey" | "sbom" | "svg">("pem");
  const [netMergeFmt, setNetMergeFmt] = useState<"pcap" | "pcapng" | "zone" | "hosts" | "netflow" | "zeek" | "svg">("pcap");
  const [devopsMergeFmt, setDevopsMergeFmt] = useState<"k8s" | "compose" | "tf" | "openapi" | "graphql" | "proto" | "svg">("k8s");
  const [finMergeFmt, setFinMergeFmt] = useState<"ofx" | "qif" | "mt940" | "camt053" | "beancount" | "ledger" | "xlsx" | "svg">("ofx");
  const [acadMergeFmt, setAcadMergeFmt] = useState<"bib" | "ris" | "csljson" | "enw" | "tex" | "ttl" | "jsonld" | "graphml" | "svg">("bib");
  const [mlMergeFmt, setMlMergeFmt] = useState<"chatjsonl" | "gguf" | "safetensors" | "hftok" | "mleval" | "modelcard" | "svg">("chatjsonl");
  const [medMergeFmt, setMedMergeFmt] = useState<"fhirjson" | "fhirndjson" | "hl7" | "cda" | "astm" | "svg">("fhirjson");
  const [gameMergeFmt, setGameMergeFmt] = useState<"atlas" | "mtl" | "yarn" | "tmx" | "ldtk" | "vox" | "svg">("atlas");
  const [telemMergeFmt, setTelemMergeFmt] = useState<"candump" | "dbc" | "mcap" | "urdf" | "nmea" | "influxlp" | "waypoints" | "svg">("candump");
  const [animFmt, setAnimFmt] = useState<"gif" | "apng">("gif");
  const [fps, setFps] = useState(4);

  // Video Clip Studio state
  const videoInputRef = useRef<HTMLInputElement>(null);
  const [videoFileName, setVideoFileName] = useState<string>("demo-orbit.mp4");
  const [videoObjectUrl, setVideoObjectUrl] = useState<string | null>(null);
  const [videoDuration, setVideoDuration] = useState<number>(3);
  const [videoStart, setVideoStart] = useState<number>(0);
  const [videoLength, setVideoLength] = useState<number>(2);
  const [videoFps, setVideoFps] = useState<number>(6);
  const [videoWidth, setVideoWidth] = useState<number>(320);
  const [videoTarget, setVideoTarget] = useState<VideoTargetMode>("gif");
  const [videoFrames, setVideoFrames] = useState<ExtractedFrame[]>([]);
  const [videoBusy, setVideoBusy] = useState(false);
  const [copiedCli, setCopiedCli] = useState(false);

  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);
  const [rawBase64, setRawBase64] = useState<string | null>(null);
  const [outFormat, setOutFormat] = useState<Format>("png");
  const [byteSize, setByteSize] = useState<number>(0);
  const [metaText, setMetaText] = useState<string>("");
  const [manifest, setManifest] = useState<AtlasManifest | null>(null);
  const [manifestFormat, setManifestFormat] = useState<"json" | "tres" | "css">("json");
  const [copied, setCopied] = useState(false);

  const manifestText = useMemo(() => {
    if (!manifest) return "";
    if (manifestFormat === "json") {
      return JSON.stringify(manifest, null, 2);
    }
    if (manifestFormat === "tres") {
      const lines = [
        `[gd_resource type="AtlasTexture" load_steps=2 format=3]`,
        `[ext_resource type="Texture2D" path="res://sprites-atlas.png" id="1"]`,
        "",
        ...manifest.sprites.flatMap((s, i) => [
          `[sub_resource type="AtlasTexture" id="sprite_${i}"]`,
          `atlas = ExtResource("1")`,
          `region = Rect2(${s.x}, ${s.y}, ${s.width}, ${s.height})`,
          `# name = "${s.name}"`,
          "",
        ]),
        "[resource]",
        `atlas = ExtResource("1")`,
        `region = Rect2(0, 0, ${manifest.width}, ${manifest.height})`,
      ];
      return lines.join("\n");
    }
    const cssLines = [
      `/* Export² CSS Sprite Sheet (${manifest.width}x${manifest.height}px) */`,
      `.e2-sprite { display: inline-block; background-image: url("./sprites-atlas.png"); background-repeat: no-repeat; }`,
      ...manifest.sprites.map((s) => {
        const cls = s.name
          .replace(/\.[^.]+$/, "")
          .toLowerCase()
          .replace(/[^a-z0-9]+/g, "-")
          .replace(/^-|-$/g, "");
        return `.e2-sprite--${cls || "item"} { width: ${s.width}px; height: ${s.height}px; background-position: -${s.x}px -${s.y}px; }`;
      }),
    ];
    return cssLines.join("\n");
  }, [manifest, manifestFormat]);

  // Auto-select newly queued assets that carry bytesBase64
  const eligible = useMemo(() => {
    const withBytes = assets.filter((a) => Boolean(a.bytesBase64));
    if (mode === "merge-pdf") {
      return withBytes.filter((a) => a.inspection.kind === "document");
    }
    if (mode === "merge-xlsx") {
      return withBytes.filter((a) => a.inspection.kind === "data");
    }
    if (mode === "merge-loc") {
      return withBytes.filter(
        (a) => a.inspection.kind === "localization" || a.inspection.kind === "data",
      );
    }
    if (mode === "merge-geo") {
      return withBytes.filter((a) => a.inspection.kind === "geo" || a.inspection.kind === "data");
    }
    return withBytes;
  }, [assets, mode]);
  const [knownIds, setKnownIds] = useState<Set<string>>(() => new Set());

  useEffect(() => {
    const newIds = eligible.map((a) => a.id).filter((id) => !knownIds.has(id));
    if (newIds.length > 0) {
      setKnownIds((prev) => new Set([...prev, ...newIds]));
      setSelectedIds((prev) => [
        ...prev.filter((id) => eligible.some((a) => a.id === id)),
        ...newIds,
      ]);
    } else {
      setSelectedIds((prev) => prev.filter((id) => eligible.some((a) => a.id === id)));
    }
  }, [eligible, knownIds]);

  useEffect(() => {
    return () => {
      if (videoObjectUrl) URL.revokeObjectURL(videoObjectUrl);
    };
  }, [videoObjectUrl]);

  const chosen = useMemo(
    () => eligible.filter((a) => selectedIds.includes(a.id)),
    [eligible, selectedIds],
  );

  // Extract frames automatically whenever video settings change and a source exists
  useEffect(() => {
    if (mode !== "video") return;
    if (!videoObjectUrl) return;
    let cancelled = false;
    setVideoBusy(true);
    setError(null);
    void extractVideoFramesFromUrl(videoObjectUrl, videoStart, videoLength, videoFps, videoWidth)
      .then(({ frames, totalDuration }) => {
        if (!cancelled) {
          setVideoDuration(Math.max(1, Math.round(totalDuration * 10) / 10));
          setVideoFrames(frames);
        }
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : String(err));
        }
      })
      .finally(() => {
        if (!cancelled) setVideoBusy(false);
      });
    return () => {
      cancelled = true;
    };
  }, [mode, videoObjectUrl, videoStart, videoLength, videoFps, videoWidth]);

  // Render live WASM output for Atlas / Contact Sheet / GIF / Video Clip frames
  useEffect(() => {
    const activeItems =
      mode === "video"
        ? videoFrames.map((f) => ({ name: f.name, bytesBase64: f.bytesBase64 }))
        : chosen.map((a) => ({ name: a.name, bytesBase64: a.bytesBase64! }));

    if (activeItems.length === 0) {
      setPreviewUrl(null);
      setRawBase64(null);
      setManifest(null);
      setByteSize(0);
      setMetaText("");
      return;
    }

    let cancelled = false;
    setBusy(true);
    setError(null);

    const effectiveMode: VideoTargetMode | "merge-pdf" | "merge-xlsx" | "merge-loc" | "merge-geo" | "merge-bio" | "merge-cad" | "merge-music" | "merge-archive" | "merge-web" | "merge-log" | "merge-sec" | "merge-net" | "merge-devops" | "merge-fin" | "merge-acad" | "merge-ml" | "merge-med" | "merge-game" | "merge-telemetry" =
      mode === "video" ? videoTarget : mode;
    const effectiveFps = mode === "video" ? videoFps : fps;

    const run = async () => {
      if (effectiveMode === "merge-telemetry") {
        const res = await combineMergeTelemetry({ items: activeItems, targetFormat: telemMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.messageCount} msgs · ${res.signalCount} sigs · ${res.linkCount} links · ${res.errorCount} errs · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-game") {
        const res = await combineMergeGame({ items: activeItems, targetFormat: gameMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.layerCount} layers · ${res.regionCount} regions · ${res.materialCount} mats · ${res.nodeCount} nodes · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-med") {
        const res = await combineMergeMed({ items: activeItems, targetFormat: medMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.patientCount} patients · ${res.observationCount} obs (${res.abnormalCount} abnormal) · ${res.channelCount} ch · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-ml") {
        const res = await combineMergeMl({ items: activeItems, targetFormat: mlMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.tensorCount} tensors · ${res.totalParams} params · ${res.exampleCount} examples · ${res.vocabSize} vocab · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-acad") {
        const res = await combineMergeAcademic({ items: activeItems, targetFormat: acadMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.citationCount} citations · ${res.tripleCount} triples · ${res.nodeCount} nodes / ${res.edgeCount} edges · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-fin") {
        const res = await combineMergeFinance({ items: activeItems, targetFormat: finMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.transactionCount} txns · net ${res.netCashflow >= 0 ? "+" : ""}${res.netCashflow.toFixed(2)} · ${res.piiFindings} PII · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-devops") {
        const res = await combineMergeDevops({ items: activeItems, targetFormat: devopsMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.itemCount} items · ${res.secretFindings} secrets · ${res.securityFindings} risks · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-net") {
        const res = await combineMergeNetwork({ items: activeItems, targetFormat: netMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.recordCount} records · ${res.totalBytes} bytes · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-sec") {
        const res = await combineMergeSecurity({ items: activeItems, targetFormat: secMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.itemCount} items · ${res.privateKeyCount} priv · ${res.expiredCount} exp · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-log") {
        const res = await combineMergeLogs({ items: activeItems, targetFormat: logMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.entryCount} entries · ${res.errorCount} errors · ${res.piiFindings} PII · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-web") {
        const res = await combineMergeWeb({ items: activeItems, targetFormat: webMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.itemCount} items · ${res.attachmentCount} attachments · ${res.piiFindings} PII · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-archive") {
        const res = await combineMergeArchives({ items: activeItems, targetFormat: archiveMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.entryCount} files · ${formatBytes(res.uncompressedBytes)} raw · ${res.format.toUpperCase()} · ${res.rootSha256.slice(0, 12)}`,
        );
      } else if (effectiveMode === "merge-music") {
        const res = await combineMergeMusic({ items: activeItems, targetFormat: musicMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.trackCount} tracks · ${res.noteCount} notes · ${res.tempoBpm.toFixed(0)} BPM · ${res.durationSecs.toFixed(2)}s · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-cad") {
        const res = await combineMergeCad({ items: activeItems, targetFormat: cadMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.entityCount} entities · ${res.layerCount} layers · ${res.widthMm.toFixed(1)}x${res.heightMm.toFixed(1)} mm · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-bio") {
        const res = await combineMergeBio({ items: activeItems, targetFormat: bioMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          res.atomCount > 0
            ? `${res.atomCount} atoms${res.molecularFormula ? ` · ${res.molecularFormula}` : ""} · ${res.format.toUpperCase()}`
            : `${res.recordCount} records · ${res.totalBpOrAa} bp/aa · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-geo") {
        const res = await combineMergeGeo({ items: activeItems, targetFormat: geoMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.featureCount} features · ${res.vertexCount} pts · ${res.totalLengthKm.toFixed(2)} km · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-loc") {
        const res = await combineMergeLocales({ items: activeItems, targetFormat: locMergeFmt });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.entryCount} entries · locales: ${res.locales.join(", ")} · ${res.format.toUpperCase()}`,
        );
      } else if (effectiveMode === "merge-xlsx") {
        const res = await combineMergeXlsx({ items: activeItems });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat("xlsx");
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.sheetNames.length} sheet${res.sheetNames.length === 1 ? "" : "s"} (${res.sheetNames.join(", ")}) · XLSX`,
        );
      } else if (effectiveMode === "merge-pdf") {
        const res = await combineMergePdf({ items: activeItems });
        if (cancelled) return;
        setPreviewUrl(res.previewDataUrl);
        setRawBase64(res.base64);
        setOutFormat("pdf");
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.pageCount} pages · ${res.wordCount} words · ${res.inputCount} doc${res.inputCount === 1 ? "" : "s"} (PDF-1.4)`,
        );
      } else if (effectiveMode === "atlas") {
        const res = await combinePackAtlas({ items: activeItems, padding, maxWidth });
        if (cancelled) return;
        setPreviewUrl(res.dataUrl);
        setRawBase64(null);
        setOutFormat("png");
        setByteSize(res.byteSize);
        setManifest(res.manifest);
        setMetaText(
          `${res.manifest.width}×${res.manifest.height} px · ${res.manifest.sprites.length} sprites`,
        );
      } else if (effectiveMode === "contact-sheet") {
        const res = await combineContactSheet({
          items: activeItems,
          columns: mode === "video" ? Math.min(4, activeItems.length) : columns,
          cellSize: mode === "video" ? 192 : cellSize,
          gap,
          background: sheetBg,
          format: sheetFmt,
        });
        if (cancelled) return;
        setPreviewUrl(res.format === "pdf" ? null : res.dataUrl);
        setRawBase64(res.base64);
        setOutFormat(res.format);
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(
          `${res.width}×${res.height} px · ${activeItems.length} tiles (${res.format.toUpperCase()})`,
        );
      } else if (animFmt === "apng") {
        const res = await combineAssembleApng({ items: activeItems, fps: effectiveFps });
        if (cancelled) return;
        setPreviewUrl(res.dataUrl);
        setRawBase64(res.base64);
        setOutFormat("apng");
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(`${res.frames} frames @ ${effectiveFps} fps (Lossless APNG)`);
      } else {
        const res = await combineAssembleGif({ items: activeItems, fps: effectiveFps });
        if (cancelled) return;
        setPreviewUrl(res.dataUrl);
        setRawBase64(null);
        setOutFormat("gif");
        setByteSize(res.byteSize);
        setManifest(null);
        setMetaText(`${res.frames} frames @ ${effectiveFps} fps`);
      }
    };

    void run()
      .catch((err: unknown) => {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : String(err));
        }
      })
      .finally(() => {
        if (!cancelled) setBusy(false);
      });

    return () => {
      cancelled = true;
    };
  }, [
    chosen,
    videoFrames,
    mode,
    videoTarget,
    videoFps,
    padding,
    maxWidth,
    columns,
    cellSize,
    gap,
    sheetBg,
    sheetFmt,
    locMergeFmt,
    geoMergeFmt,
    bioMergeFmt,
    cadMergeFmt,
    musicMergeFmt,
    archiveMergeFmt,
    webMergeFmt,
    logMergeFmt,
    secMergeFmt,
    netMergeFmt,
    devopsMergeFmt,
    finMergeFmt,
    acadMergeFmt,
    mlMergeFmt,
    medMergeFmt,
    gameMergeFmt,
    telemMergeFmt,
    animFmt,
    fps,
  ]);

  const toggleId = (id: string) => {
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id],
    );
  };

  const handleGenerateDemoClip = () => {
    if (videoObjectUrl) {
      URL.revokeObjectURL(videoObjectUrl);
      setVideoObjectUrl(null);
    }
    const count = Math.max(6, Math.min(18, Math.round(videoLength * videoFps)));
    const frames = synthesizeDemoVideoFrames(count, videoWidth);
    setVideoFileName("demo-orbit.mp4");
    setVideoDuration(3);
    setVideoFrames(frames);
    onNotify(`Synthesized ${frames.length} demo video frames (${videoWidth}px)`, "ok");
  };

  const handleUploadVideoFile = (file: File) => {
    if (videoObjectUrl) URL.revokeObjectURL(videoObjectUrl);
    const url = URL.createObjectURL(file);
    setVideoFileName(file.name);
    setVideoStart(0);
    setVideoObjectUrl(url);
    onNotify(`Loaded video clip "${file.name}"`, "ok");
  };

  const videoCliCommand = useMemo(() => {
    const outExt = videoTarget === "gif" ? "gif" : "png";
    const stem = videoFileName.replace(/\.[^.]+$/, "");
    return `export2 video ${videoFileName} -o ${stem}.${outExt} --start ${videoStart.toFixed(1)} --duration ${videoLength.toFixed(1)} --fps ${videoFps} --width ${videoWidth}`;
  }, [videoFileName, videoTarget, videoStart, videoLength, videoFps, videoWidth]);

  const canDownload = mode === "video" ? videoFrames.length > 0 && !busy : chosen.length > 0 && !busy;

  return (
    <main className="single-page">
      <div className="ds-hero">
        <div className="ds-hero-copy">
          <div className="ds-hero-title-row">
            <h1 className="page-title">Combine</h1>
          </div>
        </div>

        <SegmentedControl<CombineMode>
          ariaLabel="Combinator mode"
          value={mode}
          onChange={(next) => setMode(next)}
          options={[
            { value: "atlas", label: "Sprite Atlas" },
            { value: "contact-sheet", label: "Contact Sheet" },
            { value: "gif", label: "GIF / APNG" },
            { value: "video", label: "Video Clip" },
            { value: "merge-pdf", label: "Merge PDF" },
            { value: "merge-xlsx", label: "Merge XLSX" },
            { value: "merge-loc", label: "Merge Locales" },
            { value: "merge-geo", label: "Merge Maps" },
            { value: "merge-bio", label: "Merge Bio" },
            { value: "merge-cad", label: "Merge CAD" },
            { value: "merge-music", label: "Merge Music" },
            { value: "merge-archive", label: "Merge Archives" },
            { value: "merge-web", label: "Merge Web/Mail" },
            { value: "merge-log", label: "Merge Logs" },
            { value: "merge-sec", label: "Merge Security" },
            { value: "merge-net", label: "Merge Network" },
            { value: "merge-devops", label: "Merge DevOps" },
            { value: "merge-fin", label: "Merge Finance" },
            { value: "merge-acad", label: "Merge Academic" },
            { value: "merge-ml", label: "Merge AI/ML" },
            { value: "merge-med", label: "Merge Medical" },
            { value: "merge-game", label: "Merge Game" },
            { value: "merge-telemetry", label: "Merge Telemetry" },
          ]}
        />
      </div>

      {error && <div className="error-banner">{error}</div>}

      <input
        ref={videoInputRef}
        type="file"
        accept="video/mp4,video/quicktime,video/webm,.mp4,.mov,.webm"
        style={{ display: "none" }}
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) handleUploadVideoFile(f);
          e.target.value = "";
        }}
      />

      <div className="combine-layout">
        {/* Left: Input asset selector OR Video Clip controls */}
        <div className="combine-controls">
          {mode === "video" ? (
            <>
              <div className="ds-card">
                <div className="ds-demo-title">
                  <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                    <FilmIcon size={13} />
                    Video Source
                  </span>
                  <Badge tone="accent">{videoFileName}</Badge>
                </div>
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                  <Button size="sm" onClick={() => videoInputRef.current?.click()}>
                    <UploadIcon size={12} /> Load MP4 / MOV / WebM
                  </Button>
                  <Button size="sm" variant="primary" onClick={handleGenerateDemoClip}>
                    <SparklesIcon size={12} /> Generate Demo Clip
                  </Button>
                </div>

                {videoFrames.length > 0 && (
                  <div className="video-filmstrip" aria-label="Extracted video frames">
                    {videoFrames.slice(0, 8).map((f) => (
                      <img key={f.name} src={f.dataUrl} alt={f.name} className="video-thumb" />
                    ))}
                  </div>
                )}
              </div>

              <div className="ds-card">
                <div className="ds-demo-title">
                  <span>Trim &amp; Sampling</span>
                  <Badge>{videoFrames.length} frames</Badge>
                </div>

                <div className="combine-slider-row">
                  <span>Start</span>
                  <Slider
                    ariaLabel="Trim start seconds"
                    min={0}
                    max={Math.max(0.5, Number((videoDuration - 0.5).toFixed(1)))}
                    step={0.5}
                    value={videoStart}
                    onChange={setVideoStart}
                  />
                  <span className="num">{videoStart.toFixed(1)}s</span>
                </div>

                <div className="combine-slider-row">
                  <span>Length</span>
                  <Slider
                    ariaLabel="Clip duration seconds"
                    min={0.5}
                    max={Math.min(6, Math.max(1, videoDuration))}
                    step={0.5}
                    value={videoLength}
                    onChange={setVideoLength}
                  />
                  <span className="num">{videoLength.toFixed(1)}s</span>
                </div>

                <div className="combine-slider-row">
                  <span>FPS</span>
                  <Slider
                    ariaLabel="Sampling framerate"
                    min={2}
                    max={15}
                    step={1}
                    value={videoFps}
                    onChange={setVideoFps}
                  />
                  <span className="num">{videoFps} fps</span>
                </div>

                <div className="combine-slider-row">
                  <span>Width</span>
                  <Slider
                    ariaLabel="Output width"
                    min={160}
                    max={480}
                    step={32}
                    value={videoWidth}
                    onChange={setVideoWidth}
                  />
                  <span className="num">{videoWidth} px</span>
                </div>

                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                  <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>Output</span>
                  <div className="mini-toggle" role="group" aria-label="Video output mode">
                    {(
                      [
                        { id: "gif", label: "GIF" },
                        { id: "contact-sheet", label: "Sheet" },
                        { id: "atlas", label: "Atlas" },
                      ] as const
                    ).map((opt) => (
                      <button
                        key={opt.id}
                        type="button"
                        className={videoTarget === opt.id ? "active" : ""}
                        onClick={() => setVideoTarget(opt.id)}
                      >
                        {opt.label}
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              <div className="ds-card">
                <div className="ds-demo-title">
                  <span>CLI Equivalent (ffmpeg bridge)</span>
                  <MorphButton
                    size="sm"
                    active={copiedCli}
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
                    onClick={() => {
                      void navigator.clipboard.writeText(videoCliCommand);
                      setCopiedCli(true);
                      window.setTimeout(() => setCopiedCli(false), 1400);
                    }}
                  />
                </div>
                <pre className="code-box mono" style={{ fontSize: 11 }}>
                  {videoCliCommand}
                </pre>
              </div>
            </>
          ) : (
            <>
              <div className="ds-card">
                <div className="ds-demo-title">
                  <span>
                    Input Assets ({chosen.length}/{eligible.length})
                  </span>
                  <Button size="sm" onClick={() => void onLoadAllSamples()}>
                    <PlusIcon size={12} /> Load 4 Fixtures
                  </Button>
                </div>
                {eligible.length === 0 ? (
                  <p className="ds-card-desc">
                    {mode === "merge-pdf"
                      ? "Queue 1 or more documents (PDF, DOCX, PPTX, EPUB, MD, RTF) to merge."
                      : mode === "merge-xlsx"
                        ? "Queue 1 or more datasets (CSV, TSV, XLSX, JSON, JSONL, YAML, TOML, XML, SQL) to merge into workbook sheets."
                        : mode === "merge-geo"
                          ? "Queue 1 or more geospatial layers (GeoJSON, GPX, KML, KMZ, TopoJSON, WKT, Polyline, SHP) or lat/lon CSVs to merge."
                          : "No assets queued."}
                  </p>
                ) : (
                  <div className="combine-asset-checks">
                    {eligible.map((item) => {
                      const active = selectedIds.includes(item.id);
                      return (
                        <button
                          key={item.id}
                          type="button"
                          className={`when-chip ${active ? "active" : ""}`}
                          onClick={() => toggleId(item.id)}
                        >
                          <LayersIcon size={11} />
                          <span>{item.name}</span>
                          <Badge>{item.inspection.format}</Badge>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>

              <div className="ds-card">
                <div className="ds-demo-title">
                  <span>
                    {mode === "atlas"
                      ? "Atlas Packing Settings"
                      : mode === "contact-sheet"
                        ? "Contact Sheet Layout"
                        : mode === "merge-pdf"
                          ? "Multi-Document PDF Merge"
                          : mode === "merge-xlsx"
                            ? "Multi-Sheet Excel XLSX Merge"
                            : mode === "merge-loc"
                              ? "Multi-Locale Catalog Merge"
                              : mode === "merge-geo"
                                ? "Multi-Layer Geospatial Merge"
                                : "GIF Animation Settings"}
                  </span>
                  <Badge>{mode}</Badge>
                </div>

                {mode === "atlas" && (
                  <>
                    <div className="combine-slider-row">
                      <span>Padding</span>
                      <Slider
                        ariaLabel="Atlas padding"
                        min={0}
                        max={32}
                        step={2}
                        value={padding}
                        onChange={setPadding}
                      />
                      <span className="num">{padding} px</span>
                    </div>
                    <div className="combine-slider-row">
                      <span>Max Width</span>
                      <Slider
                        ariaLabel="Atlas max width"
                        min={256}
                        max={2048}
                        step={128}
                        value={maxWidth}
                        onChange={setMaxWidth}
                      />
                      <span className="num">{maxWidth} px</span>
                    </div>
                  </>
                )}

                {mode === "contact-sheet" && (
                  <>
                    <div className="combine-slider-row">
                      <span>Columns</span>
                      <Slider
                        ariaLabel="Grid columns"
                        min={1}
                        max={6}
                        step={1}
                        value={columns}
                        onChange={setColumns}
                      />
                      <span className="num">{columns}</span>
                    </div>
                    <div className="combine-slider-row">
                      <span>Tile Size</span>
                      <Slider
                        ariaLabel="Tile size"
                        min={128}
                        max={384}
                        step={32}
                        value={cellSize}
                        onChange={setCellSize}
                      />
                      <span className="num">{cellSize} px</span>
                    </div>
                    <div className="combine-slider-row">
                      <span>Gap</span>
                      <Slider
                        ariaLabel="Grid gap"
                        min={4}
                        max={32}
                        step={2}
                        value={gap}
                        onChange={setGap}
                      />
                      <span className="num">{gap} px</span>
                    </div>
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                      }}
                    >
                      <ColorPicker
                        label="Sheet backdrop"
                        value={sheetBg}
                        assetColors={["#f5f4f0", "#ffffff", "#161614", "#1e293b"]}
                        onChange={setSheetBg}
                      />
                      <div className="mini-toggle" role="group" aria-label="Sheet format">
                        {(["png", "pdf"] as Format[]).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={sheetFmt === f ? "active" : ""}
                            onClick={() => setSheetFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                  </>
                )}

                {mode === "merge-pdf" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                    <p className="ds-card-desc" style={{ margin: 0 }}>
                      Combines PDF, Markdown, DOCX, PPTX, EPUB, and RTF inputs in order into one
                      multi-page PDF 1.4 via pure-Rust WASM.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 doc-merge ${chosen.map((c) => c.name).join(" ")} -o merged.pdf`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-xlsx" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                    <p className="ds-card-desc" style={{ margin: 0 }}>
                      Packs CSV, TSV, XLSX, JSON, JSONL, YAML, TOML, XML, and SQL datasets into
                      separate named worksheet tabs inside one Excel `.xlsx` workbook via pure-Rust
                      WASM.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 data-merge ${chosen.map((c) => c.name).join(" ")} -o workbook.xlsx`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-loc" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                      }}
                    >
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>
                        Output Format
                      </span>
                      <div className="mini-toggle" role="group" aria-label="Merge locales format">
                        {(["xcstrings", "xliff", "xlsx", "csv"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={locMergeFmt === f ? "active" : ""}
                            onClick={() => setLocMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Merges all selected localization, config, or translator spreadsheet files into one unified <code>.{locMergeFmt}</code> catalog.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 loc-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${locMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-geo" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                      }}
                    >
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>
                        Output Format
                      </span>
                      <div className="mini-toggle" role="group" aria-label="Merge maps format">
                        {(["geojson", "kml", "kmz", "gpx", "topojson", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={geoMergeFmt === f ? "active" : ""}
                            onClick={() => setGeoMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Combines all selected geospatial tracks, layers, and lat/lon tables into one unified <code>.{geoMergeFmt}</code> layer or cartographic map.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 geo-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${geoMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-bio" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                      }}
                    >
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>
                        Output Format
                      </span>
                      <div className="mini-toggle" role="group" aria-label="Merge bio format">
                        {(["fasta", "fastq", "gff3", "bed", "pdb", "sdf", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={bioMergeFmt === f ? "active" : ""}
                            onClick={() => setBioMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Combines selected FASTA/FASTQ/GenBank/GFF3/BED/BioVCF sequences or PDB/mmCIF/SDF molecules into one unified <code>.{bioMergeFmt}</code> output.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 bio-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${bioMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-cad" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                      }}
                    >
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>
                        Output Format
                      </span>
                      <div className="mini-toggle" role="group" aria-label="Merge CAD format">
                        {(["dxf", "gerber", "kicad-pcb", "gcode", "svg", "stl", "glb"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={cadMergeFmt === f ? "active" : ""}
                            onClick={() => setCadMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Combines selected DXF, Gerber, Excellon drill, KiCad PCB, G-Code, STEP, or IGES layers into one unified <code>.{cadMergeFmt}</code> stackup or blueprint.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 cad-merge ${chosen.map((c) => c.name).join(" ")} -o stackup.${cadMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-music" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                      }}
                    >
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>
                        Output Format
                      </span>
                      <div className="mini-toggle" role="group" aria-label="Merge Music format">
                        {(["midi", "musicxml", "mxl", "abc", "lilypond", "midcsv", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={musicMergeFmt === f ? "active" : ""}
                            onClick={() => setMusicMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Combines selected MIDI, MusicXML, MXL, ABC, LilyPond, ChordPro, RTTTL, MML, or Midicsv scores into one multi-track <code>.{musicMergeFmt === "midi" ? "mid" : musicMergeFmt === "lilypond" ? "ly" : musicMergeFmt}</code> ensemble or Piano-Roll SVG.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 music-merge ${chosen.map((c) => c.name).join(" ")} -o ensemble.${musicMergeFmt === "midi" ? "mid" : musicMergeFmt === "lilypond" ? "ly" : musicMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-archive" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                      }}
                    >
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>
                        Output Format
                      </span>
                      <div className="mini-toggle" role="group" aria-label="Merge Archives format">
                        {(["zip", "tar", "tar.gz", "cpio", "ar", "deb", "whl", "jar", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={archiveMergeFmt === f ? "active" : ""}
                            onClick={() => setArchiveMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Combines selected ZIP, TAR, TAR.GZ, GZIP, CPIO, AR, DEB, WHL, or JAR bundles into one sanitized <code>.{archiveMergeFmt}</code> container or treemap SVG.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 archive-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${archiveMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-web" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                      }}
                    >
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>
                        Output Format
                      </span>
                      <div className="mini-toggle" role="group" aria-label="Merge Web and Mail format">
                        {(["mbox", "eml", "har", "warc", "rss", "atom", "jsonfeed", "opml", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={webMergeFmt === f ? "active" : ""}
                            onClick={() => setWebMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Combines selected EML, MBOX, HAR, WARC, RSS, Atom, JSON Feed, OPML, or MHTML items into one unified <code>.{webMergeFmt}</code> bundle or waterfall SVG.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 web-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${webMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-log" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                      }}
                    >
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>
                        Output Format
                      </span>
                      <div className="mini-toggle" role="group" aria-label="Merge Logs format">
                        {(["logfmt", "syslog", "cef", "leef", "clf", "otlp", "ctrace", "folded", "prom", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={logMergeFmt === f ? "active" : ""}
                            onClick={() => setLogMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Merges selected Syslog, CEF, LEEF, CLF, Logfmt, OTLP, Chrome Trace, Folded Flamegraph, or Prometheus streams chronologically into one <code>.{logMergeFmt}</code> output or timeline SVG.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 log-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${logMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-sec" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>Output Format</span>
                      <div className="mini-toggle" role="group" aria-label="Merge Security format">
                        {(["pem", "jwks", "sshkey", "sbom", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={secMergeFmt === f ? "active" : ""}
                            onClick={() => setSecMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Merges PEM cert chains, DER certs, JWKs, SSH keys, PGP blocks, or SBOMs into one deduplicated <code>.{secMergeFmt}</code> bundle.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 sec-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${secMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-net" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>Output Format</span>
                      <div className="mini-toggle" role="group" aria-label="Merge Network format">
                        {(["pcap", "pcapng", "zone", "hosts", "netflow", "zeek", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={netMergeFmt === f ? "active" : ""}
                            onClick={() => setNetMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Merges PCAP/PCAPNG captures, NetFlow/Zeek logs, DNS zones, hosts tables, or firewall/proxy configs into one <code>.{netMergeFmt}</code> file.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 net-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${netMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-devops" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>Output Format</span>
                      <div className="mini-toggle" role="group" aria-label="Merge DevOps format">
                        {(["k8s", "compose", "tf", "openapi", "graphql", "proto", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={devopsMergeFmt === f ? "active" : ""}
                            onClick={() => setDevopsMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Merges Dockerfiles, Compose stacks, Kubernetes manifests, Terraform configs, or OpenAPI/GraphQL/Protobuf schemas into one <code>.{devopsMergeFmt}</code> file.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 devops-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${devopsMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-fin" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>Output Format</span>
                      <div className="mini-toggle" role="group" aria-label="Merge Finance format">
                        {(["ofx", "qif", "mt940", "camt053", "beancount", "ledger", "xlsx", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={finMergeFmt === f ? "active" : ""}
                            onClick={() => setFinMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Merges bank statements, SEPA/ACH batches, Beancount/Ledger books, or XBRL filings into one reconciled <code>.{finMergeFmt}</code> file.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 fin-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${finMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-acad" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>Output Format</span>
                      <div className="mini-toggle" role="group" aria-label="Merge Academic format">
                        {(["bib", "ris", "csljson", "enw", "tex", "ttl", "jsonld", "graphml", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={acadMergeFmt === f ? "active" : ""}
                            onClick={() => setAcadMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Merges BibTeX, RIS, CSL-JSON, EndNote, LaTeX, Org-mode, RDF Turtle, JSON-LD, or GraphML files into one deduplicated <code>.{acadMergeFmt}</code> output.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 acad-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${acadMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-ml" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>Output Format</span>
                      <div className="mini-toggle" role="group" aria-label="Merge AI/ML format">
                        {(["chatjsonl", "gguf", "safetensors", "hftok", "mleval", "modelcard", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={mlMergeFmt === f ? "active" : ""}
                            onClick={() => setMlMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Merges GGUF, Safetensors, ONNX, NumPy, HF Tokenizer, Chat/SFT JSONL, Model Card, ML Eval, or PEFT/LoRA files into one deduplicated <code>.{mlMergeFmt}</code> output.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 ml-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${mlMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-med" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>Output Format</span>
                      <div className="mini-toggle" role="group" aria-label="Merge Medical format">
                        {(["fhirjson", "fhirndjson", "hl7", "cda", "astm", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={medMergeFmt === f ? "active" : ""}
                            onClick={() => setMedMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Merges DICOM, HL7 v2, FHIR R4 JSON/NDJSON, C-CDA, EDF, NIfTI-1, WFDB, or ASTM E1394 files into one deduplicated <code>.{medMergeFmt}</code> output.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 med-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${medMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-game" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>Output Format</span>
                      <div className="mini-toggle" role="group" aria-label="Merge Game format">
                        {(["atlas", "mtl", "yarn", "tmx", "ldtk", "vox", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={gameMergeFmt === f ? "active" : ""}
                            onClick={() => setGameMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Merges VOX, BVH, TMX, LDtk, Aseprite, BMFont, Texture Atlas, PBR MTL, or Yarn files into one deduplicated <code>.{gameMergeFmt}</code> output.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 game-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${gameMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "merge-telemetry" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>Output Format</span>
                      <div className="mini-toggle" role="group" aria-label="Merge Telemetry format">
                        {(["candump", "dbc", "mcap", "urdf", "nmea", "influxlp", "waypoints", "svg"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={telemMergeFmt === f ? "active" : ""}
                            onClick={() => setTelemMergeFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                    <p style={{ fontSize: 12, color: "var(--e2-ink-secondary)", margin: 0 }}>
                      Merges CAN DBC/ASC/SocketCAN, ROS 2 MCAP, URDF/SDF, NMEA, InfluxDB LP, or MAVLink waypoint files into one <code>.{telemMergeFmt}</code> output.
                    </p>
                    {chosen.length > 0 && (
                      <pre className="code-box mono" style={{ fontSize: 11, margin: 0 }}>
                        {`export2 telemetry-merge ${chosen.map((c) => c.name).join(" ")} -o merged.${telemMergeFmt}`}
                      </pre>
                    )}
                  </div>
                )}

                {mode === "gif" && (
                  <>
                    <div className="combine-slider-row">
                      <span>Framerate</span>
                      <Slider
                        ariaLabel="Animation framerate"
                        min={1}
                        max={24}
                        step={1}
                        value={fps}
                        onChange={setFps}
                      />
                      <span className="num">{fps} fps</span>
                    </div>
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 8,
                      }}
                    >
                      <span style={{ fontSize: 12, color: "var(--e2-ink-secondary)" }}>
                        Format
                      </span>
                      <div className="mini-toggle" role="group" aria-label="Animation format">
                        {(["gif", "apng"] as const).map((f) => (
                          <button
                            key={f}
                            type="button"
                            className={animFmt === f ? "active" : ""}
                            onClick={() => setAnimFmt(f)}
                          >
                            {f.toUpperCase()}
                          </button>
                        ))}
                      </div>
                    </div>
                  </>
                )}
              </div>
            </>
          )}

          {manifest && (
            <div className="ds-card">
              <div className="ds-demo-title">
                <span>Atlas Manifest</span>
                <div style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                  <div className="seg-group" role="tablist" aria-label="Manifest format">
                    {(["json", "tres", "css"] as const).map((fmt) => (
                      <button
                        key={fmt}
                        type="button"
                        role="tab"
                        aria-selected={manifestFormat === fmt}
                        className={manifestFormat === fmt ? "active" : ""}
                        style={{ whiteSpace: "nowrap" }}
                        onClick={() => setManifestFormat(fmt)}
                      >
                        {fmt === "tres" ? ".tres" : fmt === "css" ? "CSS" : "JSON"}
                      </button>
                    ))}
                  </div>
                  <MorphButton
                    size="sm"
                    active={copied}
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
                    onClick={() => {
                      void navigator.clipboard.writeText(manifestText);
                      setCopied(true);
                      window.setTimeout(() => setCopied(false), 1400);
                    }}
                  />
                </div>
              </div>
              <pre className="code-box mono" style={{ maxHeight: 200 }}>
                {manifestText}
              </pre>
            </div>
          )}
        </div>

        {/* Right: Live rendered output */}
        <div className="ds-card combine-preview-card">
          <div className="ds-demo-title">
            <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
              <SparklesIcon size={13} />
              Live Output {metaText ? `(${metaText})` : ""}
            </span>
            <div style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
              {byteSize > 0 && <Badge>{formatBytes(byteSize)}</Badge>}
              {manifest && (
                <Button
                  size="sm"
                  onClick={() => {
                    triggerBrowserDownload(
                      "export2-atlas",
                      manifestFormat === "json" ? "json" : manifestFormat,
                      null,
                      manifestText,
                    );
                    onNotify(`Downloaded atlas manifest (.${manifestFormat})`, "ok");
                  }}
                >
                  .{manifestFormat.toUpperCase()}
                </Button>
              )}
              <Button
                size="sm"
                variant="primary"
                disabled={!canDownload}
                onClick={() => {
                  triggerBrowserDownload(
                    mode === "atlas"
                      ? "sprites-atlas"
                      : mode === "contact-sheet"
                        ? "contact-sheet"
                        : mode === "merge-pdf"
                          ? "merged-document"
                          : mode === "merge-xlsx"
                            ? "merged-workbook"
                            : mode === "merge-loc"
                              ? "merged-catalog"
                              : mode === "merge-geo"
                                ? "merged-map"
                                : mode === "video"
                                ? videoFileName.replace(/\.[^.]+$/, "")
                                : "animation",
                    outFormat,
                    outFormat === "pdf" ||
                    outFormat === "xlsx" ||
                    outFormat === "xcstrings" ||
                    outFormat === "xliff" ||
                    outFormat === "csv" ||
                    outFormat === "geojson" ||
                    outFormat === "kml" ||
                    outFormat === "kmz" ||
                    outFormat === "gpx" ||
                    outFormat === "topojson" ||
                    outFormat === "svg"
                      ? null
                      : previewUrl,
                    null,
                    rawBase64,
                  );
                  onNotify(`Downloaded ${mode} (.${outFormat})`, "ok");
                }}
              >
                <ExportIcon size={12} /> Download .{outFormat.toUpperCase()}
              </Button>
            </div>
          </div>

          <div className="checker-stage backdrop-checker combine-stage">
            {busy || videoBusy ? (
              <span style={{ color: "var(--e2-ink-muted)", fontSize: 12 }}>
                {videoBusy ? "Extracting frames from clip…" : "Rendering via export2-wasm…"}
              </span>
            ) : previewUrl ? (
              <img src={previewUrl} alt={`Combined ${mode}`} />
            ) : rawBase64 && outFormat === "pdf" ? (
              <div style={{ textAlign: "center", padding: 24 }}>
                <Badge tone="ok">PDF-1.4 Ready</Badge>
                <p style={{ fontSize: 12.5, color: "var(--e2-ink-secondary)", marginTop: 8 }}>
                  Studio Contact Sheet PDF generated ({formatBytes(byteSize)}). Click Download .PDF
                  above.
                </p>
              </div>
            ) : (
              <span style={{ color: "var(--e2-ink-muted)", fontSize: 12 }}>
                {mode === "video"
                  ? 'Upload an MP4/MOV/WebM or click "Generate Demo Clip" to render live output.'
                  : "Select 1 or more assets to generate live output."}
              </span>
            )}
          </div>
        </div>
      </div>
    </main>
  );
}
