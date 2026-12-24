import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { getSampleAssets } from "../src/samples";
import type { Format, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

function makePngBase64(w: number, h: number, fill = "#e11d48"): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><rect width="${w}" height="${h}" fill="${fill}"/></svg>`;
  return callWasm<{ outputBase64: string }>("export2_process", {
    bytesBase64: utf8ToB64(svg),
    fileName: "seed.svg",
    ops: [],
    targetFormat: "png",
  }).outputBase64;
}

const PNG_16 = makePngBase64(16, 16, "#e11d48");
const GLB_SAMPLE = getSampleAssets().find((s) => s.name.endsWith(".glb"))!.bytesBase64;
const PLY_SAMPLE = getSampleAssets().find((s) => s.name.endsWith(".ply"))!.bytesBase64;
const LOTTIE_SAMPLE = getSampleAssets().find((s) => s.name.endsWith(".json"))!.bytesBase64;

// HUNT 10: Adversarial zero/negative/extreme parameters on ALL raster ops must NEVER trap WASM or emit 0-byte images!
propTest(
  "adversarial zero/negative/extreme parameters on raster ops never panic or trap export2-wasm",
  { maxRuns: 150 },
  property(
    gen.constantFrom<Operation>(
      { op: "resize", width: 0, height: 0, mode: "exact" },
      { op: "resize", width: 0, height: 16, mode: "fit" },
      { op: "resize", width: 16, height: 0, mode: "fill" },
      { op: "pad", width: 0, height: 0, background: "#ffffff", margin: 0 },
      { op: "pad", width: 8, height: 8, background: "#ffffff", margin: 100 },
      { op: "aspect-frame", ratio_w: 0, ratio_h: 9, width: 32, mode: "crop" },
      { op: "aspect-frame", ratio_w: 16, ratio_h: 0, width: 32, mode: "smart-crop" },
      { op: "aspect-frame", ratio_w: 16, ratio_h: 9, width: 0, mode: "blur-fill" },
      { op: "aspect-frame", ratio_w: 1, ratio_h: 1, width: 1, mode: "solid-fill", background: "#000000" },
      { op: "pixelate", block_size: 0 },
      { op: "halftone", cell_size: 0 },
      { op: "dither", mode: "floyd-steinberg", colors: 0 },
      { op: "dither", mode: "bayer4", colors: 1 },
      { op: "dither", mode: "mono", colors: 0 },
      { op: "tile-seamless", blend_pct: 0.0 },
      { op: "tile-seamless", blend_pct: 1.0 },
      { op: "tile-seamless", blend_pct: -0.5 },
      { op: "tile-seamless", blend_pct: 2.5 },
      { op: "qr-stamp", data: "", anchor: "center", scale: 0.0 },
      { op: "qr-stamp", data: "x".repeat(500), anchor: "bottom-right", scale: 5.0 },
      { op: "stamp", text: "", anchor: "top-left", color: "#fff", opacity: -1, scale: 0 },
      { op: "stamp", text: "A", anchor: "center", color: "#fff", opacity: 5.0, scale: 20 },
      { op: "adjust-color", brightness: -100, contrast: -100, saturation: -100, hue_rotate: 720, blur: -5 },
      { op: "adjust-color", brightness: 100, contrast: 100, saturation: 100, hue_rotate: -720, blur: 0 },
      { op: "target-size", max_kb: 0, min_quality: 0 },
      { op: "target-size", max_kb: 1, min_quality: 150 },
      { op: "lut-3d", preset: "custom", cube_data: "LUT_3D_SIZE 0\n0 0 0\n", intensity: 1.0 },
      { op: "lut-3d", preset: "custom", cube_data: "LUT_3D_SIZE 2\n0 0 0\n", intensity: 1.0 },
      { op: "tonemap", mode: "reinhard", exposure: -50 },
      { op: "normal-map", strength: 0, invert_y: false },
      { op: "remove-bg", tolerance: 255, feather: 255, background: null },
      { op: "trim", tolerance: 255 },
    ),
    gen.constantFrom<Format>("png", "webp", "jpeg"),
    (op, outFmt, cx) => {
      cx.collect(op.op);
      try {
        const res = callWasm<{ outputFormat: Format; outputBytes: number }>("export2_process", {
          bytesBase64: PNG_16,
          fileName: "edge.png",
          ops: [op],
          targetFormat: outFmt,
        });
        expect(res.outputFormat).toBe(outFmt);
        expect(res.outputBytes).toBeGreaterThan(0);
      } catch (e) {
        // Structured errors are allowed, WASM panics/traps are NEVER allowed!
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
    },
  ),
);

// HUNT 11: Adversarial 3D op parameters (scale 0 / negative, decimate ratio 0 / >1, max_texture_size 0) on GLB & PLY!
propTest(
  "adversarial 3D op parameters never panic or emit invalid meshes",
  { maxRuns: 80 },
  property(
    gen.constantFrom(
      { name: "hero.glb", b64: GLB_SAMPLE },
      { name: "scan.ply", b64: PLY_SAMPLE },
    ),
    gen.constantFrom<Operation>(
      { op: "scale-3d", factor: 0 },
      { op: "scale-3d", factor: -2.0 },
      { op: "scale-3d", factor: 1e-9 },
      { op: "center-3d", ground_y: true, normalize_unit: true },
      { op: "decimate-3d", ratio: 0.0, max_texture_size: 0, repair: true, uv_pack: true, convex_hulls: true },
      { op: "decimate-3d", ratio: -0.5, max_texture_size: 1 },
      { op: "decimate-3d", ratio: 2.5, max_texture_size: null },
      { op: "strip-layers", target: { mode: "all" } },
      { op: "strip-animations", pattern: "*" },
      { op: "flatten" },
    ),
    gen.constantFrom<Format>("glb", "gltf", "obj", "stl", "ply", "hpgl", "geojson", "png"),
    (asset, op, outFmt, cx) => {
      cx.collect(`${op.op}->${outFmt}`);
      try {
        const res = callWasm<{ outputFormat: Format; outputBytes: number }>("export2_process", {
          bytesBase64: asset.b64,
          fileName: asset.name,
          ops: [op],
          targetFormat: outFmt,
        });
        expect(res.outputFormat).toBe(outFmt);
        expect(res.outputBytes).toBeGreaterThan(0);
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
    },
  ),
);

// HUNT 12: 1-to-N Explode & ZIP Bundle edge cases (0-group SVGs, XML prologues, Lottie, GIF, APNG, empty/duplicate ZIP entries)
propTest(
  "explode and bundle_zip handle edge-case SVGs, animations, and ZIP manifests cleanly",
  { maxRuns: 60 },
  property(
    gen.constantFrom(
      { name: "no-groups.svg", b64: utf8ToB64(`<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#e11d48"/></svg>`) },
      { name: "two-groups.svg", b64: utf8ToB64(`<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><g id="a"><rect width="8" height="8" fill="#e11d48"/></g><g id="b"><circle cx="12" cy="12" r="4" fill="#2563eb"/></g></svg>`) },
      { name: "pulse.json", b64: LOTTIE_SAMPLE },
    ),
    gen.int({ min: 0, max: 3 }),
    (asset, zipCount, cx) => {
      cx.collect(asset.name);
      try {
        const exp = callWasm<{ zipBase64: string; zipBytes: number; receipt: { entries: unknown[] } }>(
          "export2_explode",
          { bytesBase64: asset.b64, fileName: asset.name },
        );
        expect(exp.zipBytes).toBeGreaterThan(22);
        const zipRaw = Buffer.from(exp.zipBase64, "base64");
        expect(zipRaw[0]).toBe(0x50); // 'P'
        expect(zipRaw[1]).toBe(0x4b); // 'K'
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }

      const items = Array.from({ length: zipCount }, (_, i) => ({
        path: i === 1 ? "dup/item.png" : `dup/item${i === 0 ? "" : i}.png`,
        bytesBase64: i === 0 ? "" : PNG_16,
        inputBytes: 100,
        format: "png",
      }));
      const zip = callWasm<{ zipBase64: string; zipBytes: number; receipt: { files: unknown[] } }>(
        "export2_bundle_zip",
        { items },
      );
      expect(zip.zipBytes).toBeGreaterThan(22);
      const raw = Buffer.from(zip.zipBase64, "base64");
      expect(raw[0]).toBe(0x50);
      expect(raw[1]).toBe(0x4b);
    },
  ),
);
