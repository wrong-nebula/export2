import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { getSampleAssets } from "../src/samples";
import type { AssetInspection, Format, Operation } from "../src/types";
import { callWasm, makeTestWavBase64, utf8ToB64 } from "./wasmHarness";

// Build a clean minimal valid 16x16 PNG via export2_wasm itself from SVG (since Bun has no DOM canvas)
function makePngBase64(w: number, h: number, fill = "#e11d48"): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><rect x="1" y="1" width="${Math.max(1, w - 2)}" height="${Math.max(1, h - 2)}" fill="${fill}"/></svg>`;
  const res = callWasm<{ outputBase64: string }>("export2_process", {
    bytesBase64: utf8ToB64(svg),
    fileName: "seed.svg",
    ops: [],
    targetFormat: "png",
  });
  return res.outputBase64;
}

const ALL_SAMPLES = [
  ...getSampleAssets(),
  {
    id: "sample-png-synth",
    label: "Synth PNG",
    name: "synth-badge.png",
    kindLabel: "PNG · 32x32",
    bytesBase64: makePngBase64(32, 32, "#e11d48"),
  },
];

// HUNT 1: Every single format advertised by `inspection.export_targets` MUST succeed in `export2_process`!
propTest(
  "every advertised export_target for every studio fixture converts cleanly in export2-wasm",
  { maxRuns: 150 },
  property(
    gen.int({ min: 0, max: ALL_SAMPLES.length - 1 }),
    gen.int({ min: 0, max: 60 }),
    (sampleIdx, targetPick, cx) => {
      const sample = ALL_SAMPLES[sampleIdx];
      const insp = callWasm<{ inspection: AssetInspection }>("export2_inspect", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
      });
      const targets = insp.inspection.export_targets;
      expect(targets.length).toBeGreaterThan(0);
      const target = targets[targetPick % targets.length];
      cx.collect(`${insp.inspection.format}->${target}`);

      const res = callWasm<{
        sourceFormat: Format;
        outputFormat: Format;
        outputBytes: number;
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [],
        targetFormat: target,
      });
      expect(res.outputFormat).toBe(target);
      expect(res.outputBytes).toBeGreaterThan(0);
    },
  ),
);

// HUNT 2: Tiny/extreme raster dimensions (1x1 up to 17x3) under aggressive shader + geometry ops!
propTest(
  "extreme tiny rasters (1x1..17x17) survive every raster op combination without error or NaN",
  { maxRuns: 100 },
  property(
    gen.int({ min: 1, max: 17 }),
    gen.int({ min: 1, max: 17 }),
    gen.constantFrom<Operation>(
      { op: "trim", tolerance: 0 },
      { op: "remove-bg", tolerance: 32, feather: 12, background: null },
      { op: "pad", width: 8, height: 8, background: "#ffffff", margin: 2 },
      { op: "aspect-frame", ratio_w: 16, ratio_h: 9, width: 32, mode: "smart-crop" },
      { op: "aspect-frame", ratio_w: 1, ratio_h: 1, width: 24, mode: "blur-fill" },
      { op: "tonemap", mode: "aces", exposure: 1.5 },
      { op: "tonemap", mode: "agx", exposure: -1.0 },
      { op: "normal-map", strength: 4.0, invert_y: true },
      { op: "channel-pack", mode: "orm" },
      { op: "tile-seamless", blend_pct: 0.45 },
      { op: "dither", mode: "floyd-steinberg", colors: 2 },
      { op: "dither", mode: "gameboy", colors: 4 },
      { op: "pixelate", block_size: 16 },
      { op: "halftone", cell_size: 12 },
      { op: "qr-stamp", data: "https://export2.dev", anchor: "bottom-right", scale: 0.35 },
      { op: "stamp", text: "TEST {width}x{height}", anchor: "center", color: "#ffffff", opacity: 0.8, scale: 2 },
      { op: "lut-3d", preset: "kodak-2383", intensity: 1.0 },
      { op: "target-size", max_kb: 1, min_quality: 20 },
    ),
    gen.constantFrom<Format>("png", "webp", "jpeg", "qoi", "ff", "pgm", "pbm", "xbm", "xpm", "cur", "sgi", "ras", "exr", "pcx", "fits"),
    (w, h, op, outFmt, cx) => {
      cx.collect(op.op);
      const pngB64 = makePngBase64(w, h, "#dc2626");
      const res = callWasm<{ outputFormat: Format; outputBytes: number }>("export2_process", {
        bytesBase64: pngB64,
        fileName: "tiny.png",
        ops: [op],
        targetFormat: outFmt,
      });
      expect(res.outputFormat).toBe(outFmt);
      expect(res.outputBytes).toBeGreaterThan(0);
    },
  ),
);

// HUNT 3: Self-diff invariant & perceptual diff bounds on real transformed pairs
propTest(
  "diff_bytes(x, x) is always 0% changed and diff_bytes(x, inverted(x)) has valid finite bounds",
  { maxRuns: 40 },
  property(
    gen.int({ min: 8, max: 32 }),
    gen.int({ min: 8, max: 32 }),
    (w, h, cx) => {
      cx.collect(w === h ? "square" : "rect");
      const a = makePngBase64(w, h, "#2563eb");
      const same = callWasm<{ diff: { changed_pixel_pct: number; rmse: number } }>("export2_diff", {
        beforeBase64: a,
        afterBase64: a,
        beforeName: "a.png",
        afterName: "a.png",
      });
      expect(same.diff.changed_pixel_pct).toBe(0);
      expect(same.diff.rmse).toBe(0);

      const inv = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: a,
        fileName: "a.png",
        ops: [{ op: "invert" }],
        targetFormat: "png",
      });
      const changed = callWasm<{ diff: { changed_pixel_pct: number; rmse: number } }>("export2_diff", {
        beforeBase64: a,
        afterBase64: inv.outputBase64,
        beforeName: "a.png",
        afterName: "b.png",
      });
      expect(changed.diff.changed_pixel_pct).toBeGreaterThan(0);
      expect(changed.diff.changed_pixel_pct).toBeLessThanOrEqual(100);
      expect(Number.isFinite(changed.diff.rmse)).toBe(true);
    },
  ),
);

// HUNT 4: Extreme audio DSP edge cases (very short clips, extreme trim/speed/fade combos)
propTest(
  "extreme audio DSP parameter combinations never crash or emit invalid outputs",
  { maxRuns: 60 },
  property(
    gen.int({ min: 1, max: 120 }),
    gen.float64({ min: 0, max: 5, noNaN: true, noDefaultInfinity: true }),
    gen.float64({ min: 0.01, max: 6, noNaN: true, noDefaultInfinity: true }),
    gen.constantFrom<Format>("wav", "aiff", "au", "caf", "flac", "midi", "svg", "png", "lottie", "vue", "svelte", "html"),
    (frames, trimStart, speed, target, cx) => {
      cx.collect(target);
      const wavB64 = makeTestWavBase64(8000, frames, 440);
      const ops: Operation[] = [
        { op: "audio-trim", start_secs: trimStart, duration_secs: 0.1 },
        { op: "audio-fade", fade_in_secs: 2.0, fade_out_secs: 2.0 },
        { op: "audio-speed", factor: speed },
        { op: "audio-normalize", target_db: -3 },
        { op: "audio-reverse" },
        { op: "audio-mono" },
      ];
      const res = callWasm<{ outputFormat: Format; outputBytes: number }>("export2_process", {
        bytesBase64: wavB64,
        fileName: "edge.wav",
        ops,
        targetFormat: target,
      });
      expect(res.outputFormat).toBe(target);
      expect(res.outputBytes).toBeGreaterThan(0);
    },
  ),
);
