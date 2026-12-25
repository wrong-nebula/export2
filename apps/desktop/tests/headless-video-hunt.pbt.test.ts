import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import type { Format, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

// Exact long flags accepted by `export2 video` (crates/export2-cli/src/video.rs :: VideoArgs)
const VALID_VIDEO_FLAGS = new Set([
  "-o", "--output",
  "--preset", "--codec", "-q", "--quality", "--target-size",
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

// Exact long flags accepted by `export2 convert` (crates/export2-cli/src/main.rs)
const VALID_CONVERT_FLAGS = new Set([
  "-o", "--output", "-f", "--format", "-q", "--quality",
  "--strip-layers", "--flatten", "--recolor", "--tolerance", "--material",
  "--width", "--height", "--resize-mode", "--pad", "--pad-margin", "--pad-bg",
  "--remove-bg", "--bg-tolerance", "--bg-feather", "--bg-color",
  "--trim", "--grayscale", "--invert", "--brightness", "--contrast", "--saturation", "--hue", "--blur",
  "--duotone", "--aspect", "--aspect-width", "--aspect-mode", "--aspect-bg",
  "--stamp", "--stamp-anchor", "--stamp-color", "--stamp-opacity", "--stamp-scale",
  "--decimate", "--max-tex", "--max-kb", "--lut", "--lut-intensity",
  "--strip-animations", "--strip-metadata", "--scale-3d", "--center-3d", "--ground-y", "--normalize-3d",
  "--optimize", "--atomic", "--timeout", "--threads", "--json",
]);

function extractCliFlags(cmd: string): { subcmd: string; flags: string[] } {
  const flat = cmd.replace(/\\\n\s*/g, " ");
  // Simple shell-aware tokenizer respecting single and double quotes
  const tokens: string[] = [];
  let cur = "";
  let quote: "'" | '"' | null = null;
  for (let i = 0; i < flat.length; i++) {
    const ch = flat[i];
    if (quote) {
      if (ch === quote) {
        quote = null;
      } else {
        cur += ch;
      }
    } else if (ch === "'" || ch === '"') {
      quote = ch;
    } else if (/\s/.test(ch)) {
      if (cur.length > 0) {
        tokens.push(cur);
        cur = "";
      }
    } else {
      cur += ch;
    }
  }
  if (cur.length > 0) tokens.push(cur);
  const subcmd = tokens[1] ?? "";
  const flags = tokens.filter((t) => /^--?[a-zA-Z]/.test(t));
  return { subcmd, flags };
}

const VIDEO_OPS: Operation[] = [
  { op: "video-preset", preset: "web-1080p" },
  { op: "video-codec", codec: "h265", crf: 22, bitrate_kbps: null, hw_accel: true },
  { op: "video-trim", start_secs: 1.5, end_secs: 8.5, duration_secs: null },
  { op: "video-fps", fps: 30 },
  { op: "video-speed", factor: 1.5 },
  { op: "video-mute" },
  { op: "video-faststart" },
  { op: "video-deinterlace" },
  { op: "video-autocrop" },
  { op: "video-hdr-to-sdr", mode: "hable" },
  {
    op: "video-encode-opts",
    pix_fmt: "yuv420p10le",
    ten_bit: true,
    gop: 48,
    two_pass: true,
    hwaccel_decode: true,
    vsync_cfr: true,
    tune: "film",
    lossless_copy: false,
  },
  { op: "video-rotate", degrees: 90, flip_h: true, flip_v: false },
  { op: "video-crop", x: 10, y: 20, width: 640, height: 360 },
  { op: "video-fade", fade_in_secs: 0.5, fade_out_secs: 1.0, fade_audio: true },
  { op: "video-cleanup", denoise: 2.5, sharpen: 0.8, stabilize: true },
  { op: "video-reverse", boomerang: true },
  { op: "video-loudnorm", target_lufs: -14, true_peak_db: -1.5, lra: 11 },
  { op: "video-trim-silence", noise_db: -35, min_silence_secs: 0.5 },
  {
    op: "video-tracks",
    audio_track: 0,
    subtitle_track: null,
    keep_all_audio: true,
    keep_chapters: false,
    audio_codec: "opus",
    audio_bitrate_kbps: 192,
    downmix_stereo: true,
  },
];

const MIXED_OPS: Operation[] = [
  ...VIDEO_OPS,
  { op: "resize", width: 1280, height: 720, mode: "fit" },
  { op: "target-size", max_kb: 8000, min_quality: 45 },
  { op: "optimize" },
  { op: "grayscale" },
  { op: "strip-metadata" },
];

// HUNT 1: Every flag emitted by buildCliCommand MUST exist on the emitted export2 subcommand!
propTest(
  "buildCliCommand only emits flags valid for the chosen export2 subcommand (video vs convert)",
  { maxRuns: 120 },
  property(
    gen.constantFrom("clip.mp4", "my promo (final).mov", "clip's $HOME;rm.mkv", "hero.png"),
    gen.array(gen.constantFrom<Operation>(...MIXED_OPS), { minLength: 1, maxLength: 4 }),
    gen.constantFrom<Format>("mp4", "webm", "mov", "mkv", "gif", "webp", "png"),
    gen.int({ min: 40, max: 95 }),
    (fileName, ops, targetFormat, quality, cx) => {
      const cmd = buildCliCommand(fileName, ops, targetFormat, quality);
      const { subcmd, flags } = extractCliFlags(cmd);
      cx.collect(subcmd);
      const allowed = subcmd === "video" ? VALID_VIDEO_FLAGS : VALID_CONVERT_FLAGS;
      for (const f of flags) {
        expect(
          allowed.has(f),
          `Flag "${f}" is not accepted by \`export2 ${subcmd}\` in command:\n${cmd}`,
        ).toBe(true);
      }
      // Verify fileName with metacharacters is never left unquoted
      if (/[\s'$();]/.test(fileName)) {
        expect(cmd.includes("'") || cmd.includes('"')).toBe(true);
      }
    },
  ),
);

// HUNT 2: buildYamlRecipe + real export2_wasm.wasm serde parity for ALL Pro & Headless Video ops!
propTest(
  "buildYamlRecipe emits valid YAML and WASM core accepts every Pro & Headless Video op",
  { maxRuns: 80 },
  property(
    gen.array(gen.constantFrom<Operation>(...VIDEO_OPS), { minLength: 1, maxLength: 3 }),
    gen.constantFrom<Format>("y4m", "mjpeg", "gif", "png", "m3u8"),
    (ops, target, cx) => {
      cx.collect(target);
      const yaml = buildYamlRecipe("Headless Video: #1", "mp4", ops, target, 85);
      const parsed = Bun.YAML.parse(yaml) as {
        name: string;
        rules: { ops: Record<string, unknown>[]; export?: { format: string; quality?: number } }[];
      };
      expect(parsed.rules.length).toBe(1);
      expect(parsed.rules[0].ops.length).toBe(ops.length);
      for (let i = 0; i < ops.length; i++) {
        expect(parsed.rules[0].ops[i].op).toBe(ops[i].op);
      }

      // Send exact TS Operation objects to real Rust WASM export2_process on a tiny 4x4 Y4M video
      // to verify serde deserialization matches Rust Operation enum 100% with zero panics!
      const tinyY4m = "YUV4MPEG2 W4 H4 F10:1 C420\nFRAME\n" + "\x80".repeat(24);
      try {
        const res = callWasm<{ outputFormat: Format; outputBytes: number }>("export2_process", {
          bytesBase64: utf8ToB64(tinyY4m),
          fileName: "tiny.y4m",
          ops,
          targetFormat: target,
        });
        expect(res.outputBytes).toBeGreaterThan(0);
        expect(res.outputFormat).toBe(target);
      } catch (e) {
        // Serde deserialization errors or WASM traps are REAL bugs!
        const msg = e instanceof Error ? e.message : String(e);
        expect(e instanceof WebAssembly.RuntimeError, `WASM trap: ${msg}`).toBe(false);
        expect(msg.includes("unknown variant"), `Serde op mismatch: ${msg}`).toBe(false);
        expect(msg.includes("missing field"), `Serde missing field: ${msg}`).toBe(false);
        expect(msg.includes("invalid type"), `Serde type mismatch: ${msg}`).toBe(false);
      }
    },
  ),
);

// HUNT 3: Adversarial extreme numeric parameters in video ops never panic or trap WASM!
propTest(
  "extreme video op boundaries (inverted trim, zero fps/speed/crop, huge lufs) never trap WASM",
  { maxRuns: 60 },
  property(
    gen.constantFrom<Operation>(
      { op: "video-trim", start_secs: 50, end_secs: 1, duration_secs: null },
      { op: "video-trim", start_secs: -10, end_secs: -1, duration_secs: 0 },
      { op: "video-fps", fps: 0 },
      { op: "video-fps", fps: -5 },
      { op: "video-speed", factor: 0 },
      { op: "video-speed", factor: 999 },
      { op: "video-crop", x: 9999, y: 9999, width: 0, height: 0 },
      { op: "video-contact-sheet", cols: 0, rows: 0 },
      { op: "video-extract-frame", at_secs: -999 },
      { op: "video-fade", fade_in_secs: -5, fade_out_secs: 9999, fade_audio: true },
      { op: "video-cleanup", denoise: -1, sharpen: 999, stabilize: false },
      { op: "video-loudnorm", target_lufs: -999, true_peak_db: 50, lra: 0 },
      { op: "video-trim-silence", noise_db: 99, min_silence_secs: 0 },
      { op: "video-rotate", degrees: -720, flip_h: true, flip_v: true },
    ),
    gen.constantFrom<Format>("y4m", "mjpeg", "gif", "png"),
    (op, target) => {
      const tinyY4m = "YUV4MPEG2 W8 H8 F12:1 C420\nFRAME\n" + "\x80".repeat(96) + "FRAME\n" + "\x40".repeat(96);
      try {
        const res = callWasm<{ outputBytes: number; outputFormat: Format }>("export2_process", {
          bytesBase64: utf8ToB64(tinyY4m),
          fileName: "edge.y4m",
          ops: [op],
          targetFormat: target,
        });
        expect(res.outputBytes).toBeGreaterThan(0);
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
    },
  ),
);
