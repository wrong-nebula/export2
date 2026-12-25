/**
 * Browser WebCodecs & local hardware video utilities.
 *
 * Probes native browser `VideoEncoder`/`VideoDecoder` hardware codec support,
 * extracts crisp frames at arbitrary timestamps, and performs local browser-side
 * video trim/rotate/filter re-encoding without server round-trips.
 */

export interface WebCodecsCapabilities {
  supported: boolean;
  hardwareAccel: boolean;
  encoders: string[];
}

let cachedCaps: WebCodecsCapabilities | null = null;

export async function probeWebCodecs(): Promise<WebCodecsCapabilities> {
  if (cachedCaps) return cachedCaps;
  if (
    typeof window === "undefined" ||
    typeof (window as unknown as { VideoEncoder?: unknown }).VideoEncoder !== "function"
  ) {
    cachedCaps = { supported: false, hardwareAccel: false, encoders: [] };
    return cachedCaps;
  }

  const VE = (
    window as unknown as {
      VideoEncoder: {
        isConfigSupported: (cfg: Record<string, unknown>) => Promise<{ supported?: boolean }>;
      };
    }
  ).VideoEncoder;

  const candidates: Array<{ label: string; codec: string }> = [
    { label: "H.264", codec: "avc1.42001E" },
    { label: "HEVC", codec: "hvc1.1.6.L93.B0" },
    { label: "VP9", codec: "vp09.00.10.08" },
    { label: "AV1", codec: "av01.0.04M.08" },
  ];

  const encoders: string[] = [];
  let hardwareAccel = false;

  for (const cand of candidates) {
    try {
      const hw = await VE.isConfigSupported({
        codec: cand.codec,
        width: 1280,
        height: 720,
        bitrate: 2_500_000,
        framerate: 30,
        hardwareAcceleration: "prefer-hardware",
      });
      if (hw.supported) {
        encoders.push(cand.label);
        hardwareAccel = true;
        continue;
      }
      const sw = await VE.isConfigSupported({
        codec: cand.codec,
        width: 1280,
        height: 720,
        bitrate: 2_500_000,
        framerate: 30,
      });
      if (sw.supported) {
        encoders.push(cand.label);
      }
    } catch {
      // Ignore unsupported codec strings on this browser engine
    }
  }

  cachedCaps = {
    supported: encoders.length > 0,
    hardwareAccel,
    encoders,
  };
  return cachedCaps;
}

export function base64ToVideoObjectUrl(base64: string, mime: string): string {
  const bin = atob(base64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) {
    bytes[i] = bin.charCodeAt(i);
  }
  const blob = new Blob([bytes], { type: mime });
  return URL.createObjectURL(blob);
}

export async function captureVideoElementFrame(video: HTMLVideoElement): Promise<string | null> {
  const w = video.videoWidth;
  const h = video.videoHeight;
  if (!w || !h) return null;
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;
  ctx.drawImage(video, 0, 0, w, h);
  return canvas.toDataURL("image/png");
}

export interface BrowserTranscodeOptions {
  startSecs: number;
  endSecs: number;
  rotateDegrees?: number;
  flipH?: boolean;
  flipV?: boolean;
  mute?: boolean;
}

/**
 * Browser-local trimmed/transformed clip capture via HTML5 video + offscreen canvas + MediaRecorder.
 * Returns a downloadable Blob (`video/webm` or `video/mp4`) with live progress callbacks.
 */
export async function transcodeVideoLocally(
  sourceUrl: string,
  opts: BrowserTranscodeOptions,
  onProgress?: (pct: number) => void,
): Promise<{ blob: Blob; mime: string }> {
  if (typeof MediaRecorder === "undefined") {
    throw new Error("MediaRecorder is unavailable in this browser runtime");
  }
  const preferredMimes = [
    "video/mp4;codecs=avc1",
    "video/webm;codecs=vp9",
    "video/webm;codecs=vp8",
    "video/webm",
  ];
  const mime =
    preferredMimes.find((m) => MediaRecorder.isTypeSupported(m)) ?? "video/webm";

  const video = document.createElement("video");
  video.src = sourceUrl;
  video.muted = true;
  video.playsInline = true;
  video.crossOrigin = "anonymous";

  await new Promise<void>((resolve, reject) => {
    video.onloadedmetadata = () => resolve();
    video.onerror = () => reject(new Error("Failed to load video stream for local transcode"));
  });

  const dur = Math.max(0.1, Number.isFinite(video.duration) ? video.duration : 5);
  const start = Math.max(0, Math.min(opts.startSecs, dur - 0.1));
  const end = Math.max(start + 0.1, Math.min(opts.endSecs || dur, dur));

  const rot = ((opts.rotateDegrees ?? 0) % 360 + 360) % 360;
  const swap = rot === 90 || rot === 270;
  const w = video.videoWidth || 640;
  const h = video.videoHeight || 360;
  const canvas = document.createElement("canvas");
  canvas.width = swap ? h : w;
  canvas.height = swap ? w : h;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("2D canvas context unavailable");

  const stream = canvas.captureStream(30);
  const recorder = new MediaRecorder(stream, { mimeType: mime, videoBitsPerSecond: 4_000_000 });
  const chunks: BlobPart[] = [];
  recorder.ondataavailable = (ev) => {
    if (ev.data.size > 0) chunks.push(ev.data);
  };

  const donePromise = new Promise<Blob>((resolve) => {
    recorder.onstop = () => resolve(new Blob(chunks, { type: mime }));
  });

  video.currentTime = start;
  await new Promise<void>((resolve) => {
    video.onseeked = () => resolve();
  });

  recorder.start(120);
  await video.play();

  await new Promise<void>((resolve) => {
    const draw = () => {
      if (video.paused || video.ended || video.currentTime >= end) {
        video.pause();
        onProgress?.(100);
        resolve();
        return;
      }
      ctx.save();
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      ctx.translate(canvas.width / 2, canvas.height / 2);
      if (rot) ctx.rotate((rot * Math.PI) / 180);
      ctx.scale(opts.flipH ? -1 : 1, opts.flipV ? -1 : 1);
      ctx.drawImage(video, -w / 2, -h / 2, w, h);
      ctx.restore();
      const pct = Math.min(99, Math.max(0, ((video.currentTime - start) / (end - start)) * 100));
      onProgress?.(pct);
      requestAnimationFrame(draw);
    };
    requestAnimationFrame(draw);
  });

  recorder.stop();
  const blob = await donePromise;
  video.src = "";
  return { blob, mime };
}
