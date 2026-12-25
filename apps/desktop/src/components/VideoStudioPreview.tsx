import { useEffect, useMemo, useRef, useState } from "react";
import { Badge, Button } from "@export2/ui";
import {
  base64ToVideoObjectUrl,
  captureVideoElementFrame,
  probeWebCodecs,
  transcodeVideoLocally,
  type WebCodecsCapabilities,
} from "../webcodecs";
import type { Format, VideoInfo } from "../types";

const PLAYABLE_VIDEO_MIMES: Partial<Record<Format, string>> = {
  mp4: "video/mp4",
  mov: "video/quicktime",
  m4v: "video/mp4",
  webm: "video/webm",
  ogv: "video/ogg",
  "3gp": "video/3gpp",
};

interface VideoStudioPreviewProps {
  fileName: string;
  sourceFormat: Format;
  sourceBase64?: string;
  outputFormat?: Format;
  outputBase64?: string | null;
  afterDataUrl?: string | null;
  videoInfo?: VideoInfo | null;
  trimStart: number;
  trimEnd: number | null;
  onSyncTrim: (startSecs: number, endSecs: number) => void;
  onCaptureFrame: (atSecs: number, pngDataUrl: string | null) => void;
  onLocalExport?: (blob: Blob, suggestedName: string) => void;
}

function fmtTime(secs: number): string {
  if (!Number.isFinite(secs) || secs < 0) return "00:00.00";
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${String(m).padStart(2, "0")}:${s < 10 ? "0" : ""}${s.toFixed(2)}`;
}

export function VideoStudioPreview({
  fileName,
  sourceFormat,
  sourceBase64,
  outputFormat,
  outputBase64,
  afterDataUrl,
  videoInfo,
  trimStart,
  trimEnd,
  onSyncTrim,
  onCaptureFrame,
  onLocalExport,
}: VideoStudioPreviewProps) {
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const [viewMode, setViewMode] = useState<"before" | "after">("before");
  const [playing, setPlaying] = useState(false);
  const [muted, setMuted] = useState(true);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState<number>(videoInfo?.duration_secs ?? 0);
  const [inPt, setInPt] = useState<number>(trimStart);
  const [outPt, setOutPt] = useState<number>(trimEnd ?? videoInfo?.duration_secs ?? 5);
  const [caps, setCaps] = useState<WebCodecsCapabilities | null>(null);
  const [localPct, setLocalPct] = useState<number | null>(null);
  const [localError, setLocalError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    probeWebCodecs().then((c) => {
      if (active) setCaps(c);
    });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    setInPt(trimStart);
    if (trimEnd != null) {
      setOutPt(trimEnd);
    } else if (duration > 0) {
      setOutPt(duration);
    }
  }, [trimStart, trimEnd, duration]);

  const sourceMime = PLAYABLE_VIDEO_MIMES[sourceFormat];
  const outputMime = outputFormat ? PLAYABLE_VIDEO_MIMES[outputFormat] : undefined;

  const beforeUrl = useMemo(() => {
    if (!sourceBase64 || !sourceMime) return null;
    try {
      return base64ToVideoObjectUrl(sourceBase64, sourceMime);
    } catch {
      return null;
    }
  }, [sourceBase64, sourceMime]);

  const afterVideoUrl = useMemo(() => {
    if (!outputBase64 || !outputMime) return null;
    try {
      return base64ToVideoObjectUrl(outputBase64, outputMime);
    } catch {
      return null;
    }
  }, [outputBase64, outputMime]);

  useEffect(() => {
    return () => {
      if (beforeUrl) URL.revokeObjectURL(beforeUrl);
    };
  }, [beforeUrl]);

  useEffect(() => {
    return () => {
      if (afterVideoUrl) URL.revokeObjectURL(afterVideoUrl);
    };
  }, [afterVideoUrl]);

  const activeUrl = viewMode === "after" && afterVideoUrl ? afterVideoUrl : beforeUrl;
  const fps = Math.max(1, videoInfo?.fps ?? 24);
  const effectiveDuration = Math.max(0.1, duration || videoInfo?.duration_secs || 5);
  const clampedIn = Math.max(0, Math.min(inPt, effectiveDuration - 0.05));
  const clampedOut = Math.max(clampedIn + 0.05, Math.min(outPt, effectiveDuration));

  const togglePlay = () => {
    const el = videoRef.current;
    if (!el) return;
    if (el.paused) {
      if (el.currentTime < clampedIn || el.currentTime >= clampedOut) {
        el.currentTime = clampedIn;
      }
      el.play().catch(() => {});
    } else {
      el.pause();
    }
  };

  const stepFrame = (delta: number) => {
    const el = videoRef.current;
    if (!el) return;
    el.pause();
    const next = Math.max(0, Math.min(effectiveDuration, el.currentTime + delta / fps));
    el.currentTime = next;
    setCurrentTime(next);
  };

  const handleCapture = async () => {
    const el = videoRef.current;
    const t = el ? el.currentTime : currentTime;
    const png = el ? await captureVideoElementFrame(el) : null;
    onCaptureFrame(Number(t.toFixed(2)), png);
  };

  const handleLocalTranscode = async () => {
    if (!beforeUrl || !onLocalExport) return;
    setLocalError(null);
    setLocalPct(1);
    try {
      const { blob, mime } = await transcodeVideoLocally(
        beforeUrl,
        { startSecs: clampedIn, endSecs: clampedOut, mute: muted },
        (pct) => setLocalPct(Math.round(pct)),
      );
      const ext = mime.includes("mp4") ? "mp4" : "webm";
      const stem = fileName.replace(/\.[^.]+$/, "");
      onLocalExport(blob, `${stem}.trim.${ext}`);
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : "Local capture failed");
    } finally {
      setLocalPct(null);
    }
  };

  const inPct = (clampedIn / effectiveDuration) * 100;
  const outPct = (clampedOut / effectiveDuration) * 100;
  const headPct = (Math.min(currentTime, effectiveDuration) / effectiveDuration) * 100;

  const seekFromPointer = (clientX: number, rect: DOMRect) => {
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
    const next = ratio * effectiveDuration;
    setCurrentTime(next);
    if (videoRef.current) videoRef.current.currentTime = next;
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (
      e.target instanceof HTMLInputElement ||
      e.target instanceof HTMLTextAreaElement ||
      e.target instanceof HTMLButtonElement
    ) {
      return;
    }
    if (e.code === "Space") {
      e.preventDefault();
      togglePlay();
    } else if (e.key === "ArrowLeft") {
      e.preventDefault();
      stepFrame(-1);
    } else if (e.key === "ArrowRight") {
      e.preventDefault();
      stepFrame(1);
    } else if (e.key.toLowerCase() === "i") {
      e.preventDefault();
      setInPt(Math.min(currentTime, clampedOut - 0.05));
    } else if (e.key.toLowerCase() === "o") {
      e.preventDefault();
      setOutPt(Math.max(currentTime, clampedIn + 0.05));
    }
  };

  return (
    <div
      className="video-studio-card"
      tabIndex={0}
      onKeyDown={handleKeyDown}
      aria-label={`Video studio preview for ${fileName}`}
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 10,
        padding: 12,
        borderRadius: 10,
        border: "1px solid var(--border)",
        background: "var(--surface)",
        outline: "none",
      }}
    >
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, flexWrap: "wrap" }}>
        <div style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
          <Button
            size="sm"
            variant={viewMode === "before" ? "primary" : "default"}
            onClick={() => setViewMode("before")}
          >
            Original
          </Button>
          <Button
            size="sm"
            variant={viewMode === "after" ? "primary" : "default"}
            disabled={!afterVideoUrl && !afterDataUrl}
            onClick={() => setViewMode("after")}
          >
            Processed {outputFormat ? `(${outputFormat.toUpperCase()})` : ""}
          </Button>
        </div>
        <div style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
          {caps?.supported && (
            <Badge tone="accent">
              WebCodecs {caps.hardwareAccel ? "HW" : "SW"} · {caps.encoders.slice(0, 2).join("/")}
            </Badge>
          )}
          <span className="num" style={{ fontSize: 11.5, color: "var(--ink-muted)" }}>
            {fmtTime(currentTime)} / {fmtTime(effectiveDuration)}
          </span>
        </div>
      </div>

      <div
        style={{
          position: "relative",
          background: "#09090b",
          borderRadius: 8,
          overflow: "hidden",
          minHeight: 220,
          maxHeight: 360,
          display: "grid",
          placeItems: "center",
        }}
      >
        {viewMode === "after" && !afterVideoUrl && afterDataUrl ? (
          <img
            src={afterDataUrl}
            alt={`Processed ${fileName}`}
            style={{ maxWidth: "100%", maxHeight: 340, objectFit: "contain" }}
          />
        ) : activeUrl ? (
          <video
            ref={videoRef}
            src={activeUrl}
            muted={muted}
            playsInline
            onPlay={() => setPlaying(true)}
            onPause={() => setPlaying(false)}
            onLoadedMetadata={(e) => {
              const d = e.currentTarget.duration;
              if (Number.isFinite(d) && d > 0) {
                setDuration(d);
                if (trimEnd == null) setOutPt(d);
              }
            }}
            onTimeUpdate={(e) => {
              const t = e.currentTarget.currentTime;
              setCurrentTime(t);
              if (playing && t >= clampedOut && clampedOut < effectiveDuration - 0.05) {
                e.currentTarget.currentTime = clampedIn;
              }
            }}
            onClick={togglePlay}
            style={{ width: "100%", maxHeight: 340, display: "block", cursor: "pointer" }}
          />
        ) : (
          <div style={{ padding: 24, textAlign: "center", color: "#a1a1aa", fontSize: 12 }}>
            Container preview ({sourceFormat.toUpperCase()}) ready for hardware transcode, trim, or storyboard export
          </div>
        )}
      </div>

      {/* Interactive Click-to-Scrub Timeline + Dual-Handle In / Out Trim Scrubber */}
      <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
        <div
          role="slider"
          aria-label="Video playhead timeline"
          aria-valuemin={0}
          aria-valuemax={Number(effectiveDuration.toFixed(2))}
          aria-valuenow={Number(currentTime.toFixed(2))}
          onPointerDown={(e) => {
            e.currentTarget.setPointerCapture(e.pointerId);
            seekFromPointer(e.clientX, e.currentTarget.getBoundingClientRect());
          }}
          onPointerMove={(e) => {
            if (e.buttons === 1) {
              seekFromPointer(e.clientX, e.currentTarget.getBoundingClientRect());
            }
          }}
          style={{
            position: "relative",
            height: 24,
            borderRadius: 6,
            background: "var(--surface-raised)",
            border: "1px solid var(--border)",
            overflow: "hidden",
            cursor: "ew-resize",
            touchAction: "none",
          }}
        >
          <div
            style={{
              position: "absolute",
              left: `${inPct}%`,
              width: `${Math.max(1, outPct - inPct)}%`,
              top: 0,
              bottom: 0,
              background: "color-mix(in srgb, var(--accent) 24%, transparent)",
              borderLeft: "2px solid var(--accent)",
              borderRight: "2px solid var(--accent)",
              pointerEvents: "none",
            }}
          />
          <div
            style={{
              position: "absolute",
              left: `${headPct}%`,
              top: 0,
              bottom: 0,
              width: 2,
              background: "var(--ink)",
              pointerEvents: "none",
            }}
          />
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10, fontSize: 11.5 }}>
          <label style={{ display: "flex", alignItems: "center", gap: 6 }}>
            <span style={{ color: "var(--ink-muted)", minWidth: 28 }}>In</span>
            <input
              type="range"
              aria-label="Trim start seconds"
              min={0}
              max={Number(effectiveDuration.toFixed(2))}
              step={0.05}
              value={clampedIn}
              onChange={(e) => {
                const v = Math.min(Number(e.target.value), clampedOut - 0.05);
                setInPt(Math.max(0, v));
                if (videoRef.current) videoRef.current.currentTime = Math.max(0, v);
              }}
              style={{ flex: 1 }}
            />
            <span className="num" style={{ minWidth: 46, textAlign: "right" }}>
              {clampedIn.toFixed(2)}s
            </span>
          </label>

          <label style={{ display: "flex", alignItems: "center", gap: 6 }}>
            <span style={{ color: "var(--ink-muted)", minWidth: 28 }}>Out</span>
            <input
              type="range"
              aria-label="Trim end seconds"
              min={0.05}
              max={Number(effectiveDuration.toFixed(2))}
              step={0.05}
              value={clampedOut}
              onChange={(e) => {
                const v = Math.max(Number(e.target.value), clampedIn + 0.05);
                setOutPt(Math.min(effectiveDuration, v));
                if (videoRef.current) videoRef.current.currentTime = Math.min(effectiveDuration, v);
              }}
              style={{ flex: 1 }}
            />
            <span className="num" style={{ minWidth: 46, textAlign: "right" }}>
              {clampedOut.toFixed(2)}s
            </span>
          </label>
        </div>
      </div>

      {/* Transport & Quick Actions */}
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, flexWrap: "wrap" }}>
        <div style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
          <Button size="sm" variant="default" disabled={!activeUrl} onClick={togglePlay}>
            {playing ? "Pause" : "Play"}
          </Button>
          <Button size="sm" variant="ghost" disabled={!activeUrl} onClick={() => stepFrame(-1)}>
            -1f
          </Button>
          <Button size="sm" variant="ghost" disabled={!activeUrl} onClick={() => stepFrame(1)}>
            +1f
          </Button>
          <Button size="sm" variant="ghost" disabled={!activeUrl} onClick={() => setMuted((m) => !m)}>
            {muted ? "Unmute" : "Mute"}
          </Button>
        </div>
        <div style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
          <Button
            size="sm"
            variant="default"
            onClick={() => onSyncTrim(Number(clampedIn.toFixed(2)), Number(clampedOut.toFixed(2)))}
          >
            Sync Trim ({(clampedOut - clampedIn).toFixed(1)}s)
          </Button>
          <Button size="sm" variant="default" onClick={handleCapture}>
            Capture Frame
          </Button>
          {beforeUrl && onLocalExport && (
            <Button
              size="sm"
              variant="primary"
              disabled={localPct !== null}
              onClick={handleLocalTranscode}
            >
              {localPct !== null ? `Capturing ${localPct}%` : "WebCodecs Cut"}
            </Button>
          )}
        </div>
      </div>
      {localError && (
        <div style={{ fontSize: 11.5, color: "var(--danger)" }}>{localError}</div>
      )}
      <div style={{ fontSize: 10.5, color: "var(--ink-muted)", display: "flex", justifyContent: "space-between", gap: 8 }}>
        <span>Click or drag timeline to scrub</span>
        <span className="num">Space play · ←/→ frame · I/O set trim</span>
      </div>
    </div>
  );
}
