import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import type { Format, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

// Stateful Tear MBT host modeling Export2's Video Studio preview + trim scrubber + recipe/CLI/WASM export
class VideoStudioHost {
  durationSecs = 10;
  fps = 24;
  currentTime = 0;
  inPt = 0;
  outPt = 10;
  targetFormat: Format = "mp4";
  ops: Operation[] = [];
  private readonly y4mB64 = utf8ToB64(
    "YUV4MPEG2 W8 H8 F12:1 C420\nFRAME\n" + "\x80".repeat(96) + "FRAME\n" + "\x50".repeat(96),
  );

  private effectiveDuration(): number {
    return Math.max(0.1, Number.isFinite(this.durationSecs) && this.durationSecs > 0 ? this.durationSecs : 5);
  }

  private clampTrim(): { clampedIn: number; clampedOut: number } {
    const dur = this.effectiveDuration();
    const clampedIn = Math.max(0, Math.min(this.inPt, dur - 0.05));
    const clampedOut = Math.max(clampedIn + 0.05, Math.min(this.outPt, dur));
    return { clampedIn, clampedOut };
  }

  loadClip(durationSecs: number, fps: number): { duration: number; clampedIn: number; clampedOut: number } {
    this.durationSecs = durationSecs;
    this.fps = Math.max(1, fps);
    this.currentTime = 0;
    this.inPt = 0;
    this.outPt = this.effectiveDuration();
    return { duration: this.effectiveDuration(), ...this.clampTrim() };
  }

  scrubRatio(ratio: number): { currentTime: number; duration: number } {
    const dur = this.effectiveDuration();
    const r = Math.max(0, Math.min(1, ratio));
    this.currentTime = r * dur;
    return { currentTime: this.currentTime, duration: dur };
  }

  stepFrame(delta: -1 | 1): { currentTime: number; duration: number } {
    const dur = this.effectiveDuration();
    this.currentTime = Math.max(0, Math.min(dur, this.currentTime + delta / this.fps));
    return { currentTime: this.currentTime, duration: dur };
  }

  markInAtPlayhead(): { clampedIn: number; clampedOut: number; duration: number } {
    const dur = this.effectiveDuration();
    const { clampedOut } = this.clampTrim();
    this.inPt = Math.min(this.currentTime, clampedOut - 0.05);
    if (this.inPt < 0) this.inPt = 0;
    return { ...this.clampTrim(), duration: dur };
  }

  markOutAtPlayhead(): { clampedIn: number; clampedOut: number; duration: number } {
    const dur = this.effectiveDuration();
    const { clampedIn } = this.clampTrim();
    this.outPt = Math.max(this.currentTime, clampedIn + 0.05);
    return { ...this.clampTrim(), duration: dur };
  }

  addOp(op: Operation): { opCount: number } {
    this.ops.push(op);
    return { opCount: this.ops.length };
  }

  clearOps(): { opCount: number } {
    this.ops = [];
    return { opCount: 0 };
  }

  setTarget(fmt: Format): { target: Format } {
    this.targetFormat = fmt;
    return { target: fmt };
  }

  exportCliAndYaml(): { cli: string; yaml: string; opCount: number } {
    const { clampedIn, clampedOut } = this.clampTrim();
    const fullOps: Operation[] = [
      ...this.ops,
      { op: "video-trim", start_secs: Number(clampedIn.toFixed(2)), end_secs: Number(clampedOut.toFixed(2)), duration_secs: null },
    ];
    const cli = buildCliCommand("studio clip.mp4", fullOps, this.targetFormat, 82);
    const yaml = buildYamlRecipe("Video Studio Pipeline", "mp4", fullOps, this.targetFormat, 82);
    return { cli, yaml, opCount: fullOps.length };
  }

  wasmPreview(fmt: "y4m" | "mjpeg" | "gif" | "png"): { outputBytes: number; outputFormat: Format } {
    const { clampedIn, clampedOut } = this.clampTrim();
    const fullOps: Operation[] = [
      ...this.ops,
      { op: "video-trim", start_secs: clampedIn, end_secs: clampedOut, duration_secs: null },
    ];
    const res = callWasm<{ outputBytes: number; outputFormat: Format }>("export2_process", {
      bytesBase64: this.y4mB64,
      fileName: "studio.y4m",
      ops: fullOps,
      targetFormat: fmt,
    });
    return { outputBytes: res.outputBytes, outputFormat: res.outputFormat };
  }

  snapshot() {
    const dur = this.effectiveDuration();
    const { clampedIn, clampedOut } = this.clampTrim();
    return {
      duration: dur,
      currentTime: this.currentTime,
      clampedIn,
      clampedOut,
      opCount: this.ops.length,
      targetFormat: this.targetFormat,
    };
  }
}

type Act =
  | { op: "load-clip"; duration: number; fps: number }
  | { op: "scrub"; ratio: number }
  | { op: "step"; delta: -1 | 1 }
  | { op: "mark-in" }
  | { op: "mark-out" }
  | { op: "add-op"; payload: Operation }
  | { op: "clear-ops" }
  | { op: "set-target"; format: Format }
  | { op: "export-cli-yaml" }
  | { op: "wasm-preview"; format: "y4m" | "mjpeg" | "gif" | "png" };

interface Snap {
  duration: number;
  currentTime: number;
  clampedIn: number;
  clampedOut: number;
  opCount: number;
  targetFormat: Format;
}

const VALID_VIDEO_FLAGS = new Set([
  "-o", "--output", "--preset", "--codec", "-q", "--quality", "--target-size",
  "--two-pass", "--hwaccel", "--ten-bit", "--pix-fmt", "--gop", "--cfr", "--tune", "--lossless",
  "--hdr-to-sdr", "--fps", "--width", "--height", "--start", "--end", "--duration", "--speed",
  "--rotate", "--flip-h", "--flip-v", "--crop", "--fade-in", "--fade-out",
  "--denoise", "--sharpen", "--stabilize", "--reverse", "--boomerang",
  "--mute", "--faststart", "--deinterlace", "--autocrop",
  "--burn-subtitles", "--mux-subtitle", "--sub-lang",
  "--audio-track", "--subtitle-track", "--keep-all-audio", "--no-chapters",
  "--audio-codec", "--audio-bitrate", "--stereo",
  "--replace-audio", "--mix-audio",
  "--overlay", "--overlay-anchor", "--overlay-scale", "--overlay-opacity",
  "--storyboard", "--split-secs", "--hls", "--hls-segment-secs", "--cmaf",
  "--loudnorm", "--target-lufs", "--true-peak",
  "--trim-silence", "--silence-db", "--min-silence",
  "--scenes-dir", "--scene-threshold", "--max-scenes",
  "--sprites-dir", "--sprite-interval", "--sprite-cols", "--sprite-width",
  "--chunked-secs", "--jobs", "--threads", "--timeout", "--atomic",
  "--live-duration", "--transcribe-cmd", "--progress-json", "--json", "--quiet",
]);

const studio = host<VideoStudioHost, Act, unknown, Snap>({
  open: () => new VideoStudioHost(),
  act(app, a) {
    switch (a.op) {
      case "load-clip":
        return app.loadClip(a.duration, a.fps);
      case "scrub":
        return app.scrubRatio(a.ratio);
      case "step":
        return app.stepFrame(a.delta);
      case "mark-in":
        return app.markInAtPlayhead();
      case "mark-out":
        return app.markOutAtPlayhead();
      case "add-op":
        return app.addOp(a.payload);
      case "clear-ops":
        return app.clearOps();
      case "set-target":
        return app.setTarget(a.format);
      case "export-cli-yaml":
        return app.exportCliAndYaml();
      case "wasm-preview":
        return app.wasmPreview(a.format);
    }
  },
  observe: (app) => app.snapshot(),
});

export default test<Act, Record<string, never>, { studio: typeof studio }>({
  id: "export2-video-studio-mbt",
  maxSteps: 14,
  concurrency: 2,
  hosts: { studio },
  state: () => ({}),
  choices(w): Choice<Act>[] {
    const snap = w.snapshots.studio;
    const list: Choice<Act>[] = [
      choice<Act>({ op: "load-clip", duration: 0.2, fps: 60 }, 1),
      choice<Act>({ op: "load-clip", duration: 12.5, fps: 24 }, 1),
      choice<Act>({ op: "scrub", ratio: 0 }, 2),
      choice<Act>({ op: "scrub", ratio: 0.35 }, 2),
      choice<Act>({ op: "scrub", ratio: 0.85 }, 2),
      choice<Act>({ op: "scrub", ratio: 1 }, 2),
      choice<Act>({ op: "step", delta: 1 }, 2),
      choice<Act>({ op: "step", delta: -1 }, 2),
      choice<Act>({ op: "mark-in" }, 2),
      choice<Act>({ op: "mark-out" }, 2),
      choice<Act>({ op: "set-target", format: "mp4" }, 1),
      choice<Act>({ op: "set-target", format: "webm" }, 1),
      choice<Act>({ op: "set-target", format: "gif" }, 1),
      choice<Act>({ op: "export-cli-yaml" }, 3),
      choice<Act>({ op: "wasm-preview", format: "y4m" }, 2),
      choice<Act>({ op: "wasm-preview", format: "gif" }, 2),
      choice<Act>({ op: "wasm-preview", format: "png" }, 1),
    ];
    if (snap.opCount < 4) {
      list.push(
        choice<Act>({ op: "add-op", payload: { op: "video-preset", preset: "web-1080p" } }, 2),
        choice<Act>({ op: "add-op", payload: { op: "video-loudnorm", target_lufs: -14, true_peak_db: -1.5, lra: 11 } }, 2),
        choice<Act>({ op: "add-op", payload: { op: "video-trim-silence", noise_db: -35, min_silence_secs: 0.5 } }, 2),
        choice<Act>({ op: "add-op", payload: { op: "target-size", max_kb: 8000, min_quality: 45 } }, 2),
        choice<Act>({ op: "add-op", payload: { op: "optimize" } }, 2),
        choice<Act>({ op: "add-op", payload: { op: "resize", width: 1280, height: null, mode: "fit" } }, 2),
      );
    } else {
      list.push(choice<Act>({ op: "clear-ops" }, 2));
    }
    return list;
  },
  act(w, a) {
    w.hosts.studio.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "export-cli-yaml") {
      const r = reply as { cli: string; yaml: string; opCount: number };
      const parsed = Bun.YAML.parse(r.yaml) as { rules: { ops: unknown[] }[] };
      assert(
        parsed.rules[0].ops.length === r.opCount,
        "yaml-op-count",
        `YAML op count ${parsed.rules[0].ops.length} != expected ${r.opCount}`,
      );
      // Every emitted CLI flag for `export2 video` must be valid!
      const flat = r.cli.replace(/\\\n\s*/g, " ");
      const flags = flat.split(/\s+/).filter((t) => /^--?[a-zA-Z]/.test(t));
      for (const f of flags) {
        assert(
          VALID_VIDEO_FLAGS.has(f),
          "cli-video-flag-valid",
          `Invalid flag "${f}" emitted for \`export2 video\`: ${r.cli}`,
        );
      }
    }
    if (sent.action.op === "wasm-preview") {
      const r = reply as { outputBytes: number; outputFormat: Format };
      assert(r.outputBytes > 0, "wasm-video-non-empty", "WASM preview returned 0 bytes");
      assert(
        r.outputFormat === sent.action.format,
        "wasm-video-format-match",
        `expected ${sent.action.format}, got ${r.outputFormat}`,
      );
    }
  },
  check(w) {
    const s = w.snapshots.studio;
    w.collect(s.targetFormat, "target");
    assert(
      Number.isFinite(s.currentTime) && s.currentTime >= 0 && s.currentTime <= s.duration + 1e-6,
      "playhead-in-bounds",
      `playhead ${s.currentTime} outside [0, ${s.duration}]`,
    );
    assert(
      s.clampedIn >= 0 && s.clampedOut <= s.duration + 1e-6 && s.clampedIn + 0.049 <= s.clampedOut,
      "trim-range-valid",
      `invalid trim [${s.clampedIn}, ${s.clampedOut}] for duration ${s.duration}`,
    );
  },
});
