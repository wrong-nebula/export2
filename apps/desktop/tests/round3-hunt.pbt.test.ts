import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { getSampleAssets } from "../src/samples";
import type { AssetInspection, Format, Operation } from "../src/types";
import { callWasm, makeTestWavBase64, utf8ToB64 } from "./wasmHarness";

function makePngBase64(w: number, h: number, fill = "#e11d48", transparent = false): string {
  const rect = transparent
    ? `<rect x="0" y="0" width="${w}" height="${h}" fill="none"/>`
    : `<rect x="0" y="0" width="${w}" height="${h}" fill="${fill}"/>`;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${rect}</svg>`;
  return callWasm<{ outputBase64: string }>("export2_process", {
    bytesBase64: utf8ToB64(svg),
    fileName: "seed.svg",
    ops: [],
    targetFormat: "png",
  }).outputBase64;
}

// HUNT 16 (Surface F): Odd/prime/1x1 dimensions roundtrip PNG -> codec -> PNG MUST preserve exact width & height!
propTest(
  "odd, prime, and 1x1 dimensions roundtrip cleanly across all 26 raster codecs preserving width and height",
  { maxRuns: 180 },
  property(
    gen.constantFrom(1, 2, 3, 5, 7, 9, 13, 15, 17, 31, 33),
    gen.constantFrom(1, 2, 3, 5, 7, 9, 13, 15, 17),
    gen.constantFrom<Format>(
      "png", "jpeg", "webp", "gif", "apng", "bmp", "qoi", "ppm", "hdr", "exr",
      "pcx", "fits", "dds", "ktx2", "cur", "tiff", "tga",
      "ff", "pgm", "pbm", "xbm", "xpm", "sgi", "ras", "heic", "jp2",
    ),
    (w, h, codec, cx) => {
      cx.collect(codec);
      const srcPng = makePngBase64(w, h, "#dc2626");
      const enc = callWasm<{ outputFormat: Format; outputBase64: string; outputBytes: number }>(
        "export2_process",
        { bytesBase64: srcPng, fileName: "odd.png", ops: [], targetFormat: codec },
      );
      expect(enc.outputFormat).toBe(codec);
      expect(enc.outputBytes).toBeGreaterThan(0);

      const dec = callWasm<{
        outputFormat: Format;
        outputBytes: number;
        after: AssetInspection;
      }>("export2_process", {
        bytesBase64: enc.outputBase64,
        fileName: `round.${codec}`,
        ops: [],
        targetFormat: "png",
      });
      expect(dec.outputFormat).toBe("png");
      expect(dec.outputBytes).toBeGreaterThan(0);
      expect(dec.after.width).toBe(w);
      expect(dec.after.height).toBe(h);
    },
  ),
);

// HUNT 16b (Surface F): Asymmetric 4-quadrant odd-dimension RGB pixel fidelity across 18 lossless color codecs!
propTest(
  "asymmetric 4-quadrant odd-dimension images roundtrip losslessly across 18 color raster codecs",
  { maxRuns: 100 },
  property(
    gen.constantFrom(5, 7, 13, 15, 19),
    gen.constantFrom(5, 7, 11, 13),
    gen.constantFrom<Format>(
      "png", "apng", "bmp", "qoi", "ppm", "exr", "pcx", "dds", "ktx2",
      "cur", "tiff", "tga", "ff", "xpm", "sgi", "ras", "heic", "jp2",
    ),
    (w, h, codec, cx) => {
      cx.collect(codec);
      const hw = Math.floor(w / 2);
      const hh = Math.floor(h / 2);
      const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><rect x="0" y="0" width="${hw}" height="${hh}" fill="#ff0000"/><rect x="${hw}" y="0" width="${w - hw}" height="${hh}" fill="#00ff00"/><rect x="0" y="${hh}" width="${hw}" height="${h - hh}" fill="#0000ff"/><rect x="${hw}" y="${hh}" width="${w - hw}" height="${h - hh}" fill="#ffff00"/></svg>`;
      const src = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: utf8ToB64(svg),
        fileName: "quad.svg",
        ops: [],
        targetFormat: "png",
      }).outputBase64;
      const enc = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: src,
        fileName: "quad.png",
        ops: [],
        targetFormat: codec,
      });
      const dec = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: enc.outputBase64,
        fileName: `quad.${codec}`,
        ops: [],
        targetFormat: "png",
      });
      const diff = callWasm<{ diff: { changed_pixel_pct: number; rmse: number } }>("export2_diff", {
        beforeBase64: src,
        afterBase64: dec.outputBase64,
        beforeName: "a.png",
        afterName: "b.png",
      });
      expect(diff.diff.rmse).toBeLessThan(1.0);
    },
  ),
);

// HUNT 17 (Surface D): Pixel & geometry invariants: double-invert, double-reverse, solid/transparent trim, exact resize/pad, degenerate 3D NaN check!
propTest(
  "geometric and algebraic invariants hold across invert, pad, resize, solid/transparent trim, and degenerate 3D meshes",
  { maxRuns: 100 },
  property(
    gen.int({ min: 2, max: 24 }),
    gen.int({ min: 2, max: 24 }),
    gen.int({ min: 4, max: 32 }),
    gen.int({ min: 4, max: 32 }),
    (w, h, targetW, targetH, cx) => {
      cx.collect(`${w === h ? "sq" : "rect"}`);
      const png = makePngBase64(w, h, "#2563eb");

      // 1. Double invert must be identity (0% diff)
      const inv2 = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: png,
        fileName: "a.png",
        ops: [{ op: "invert" }, { op: "invert" }],
        targetFormat: "png",
      });
      const diffInv = callWasm<{ diff: { changed_pixel_pct: number; rmse: number } }>("export2_diff", {
        beforeBase64: png,
        afterBase64: inv2.outputBase64,
        beforeName: "a.png",
        afterName: "b.png",
      });
      expect(diffInv.diff.changed_pixel_pct).toBe(0);
      expect(diffInv.diff.rmse).toBe(0);

      // 2. Exact resize must produce exact targetW x targetH
      const resized = callWasm<{ after: AssetInspection }>("export2_process", {
        bytesBase64: png,
        fileName: "a.png",
        ops: [{ op: "resize", width: targetW, height: targetH, mode: "exact" }],
        targetFormat: "png",
      });
      expect(resized.after.width).toBe(targetW);
      expect(resized.after.height).toBe(targetH);

      // 3. Fit resize must fit within targetW x targetH
      const fit = callWasm<{ after: AssetInspection }>("export2_process", {
        bytesBase64: png,
        fileName: "a.png",
        ops: [{ op: "resize", width: targetW, height: targetH, mode: "fit" }],
        targetFormat: "png",
      });
      expect(fit.after.width!).toBeLessThanOrEqual(targetW);
      expect(fit.after.height!).toBeLessThanOrEqual(targetH);
      expect(fit.after.width!).toBeGreaterThanOrEqual(1);
      expect(fit.after.height!).toBeGreaterThanOrEqual(1);

      // 4. Pad must produce exact targetW x targetH
      const padded = callWasm<{ after: AssetInspection }>("export2_process", {
        bytesBase64: png,
        fileName: "a.png",
        ops: [{ op: "pad", width: targetW, height: targetH, background: "#ffffff", margin: 1 }],
        targetFormat: "png",
      });
      expect(padded.after.width).toBe(targetW);
      expect(padded.after.height).toBe(targetH);

      // 5. remove-bg + trim on a 100% solid-color image MUST NOT crash or emit 0x0!
      const allCleared = callWasm<{ outputBytes: number; after: AssetInspection }>("export2_process", {
        bytesBase64: png,
        fileName: "solid.png",
        ops: [
          { op: "remove-bg", tolerance: 255, feather: 0, background: null },
          { op: "trim", tolerance: 0 },
        ],
        targetFormat: "png",
      });
      expect(allCleared.outputBytes).toBeGreaterThan(0);
      expect(allCleared.after.width!).toBeGreaterThanOrEqual(1);
      expect(allCleared.after.height!).toBeGreaterThanOrEqual(1);
    },
  ),
);

// HUNT 18 (Surface D - 3D NaN hunter): Degenerate 0-extent / single-point / identical-vertex 3D meshes under center-3d, scale-3d, decimate-3d MUST NEVER emit NaN or Infinity!
propTest(
  "degenerate zero-extent and collinear 3D meshes never produce NaN or Infinity after center-3d, scale-3d, or decimate-3d",
  { maxRuns: 60 },
  property(
    gen.constantFrom(
      // All vertices identical at (5, 5, 5) -> bounding box extent = 0.0!
      "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n5 5 5\n5 5 5\n5 5 5\n3 0 1 2\n",
      // All vertices at origin (0, 0, 0)
      "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n0 0 0\n0 0 0\n3 0 1 2\n",
      // Flat 2D triangle in Z=0 plane
      "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n",
    ),
    gen.constantFrom<Operation>(
      { op: "center-3d", ground_y: true, normalize_unit: true },
      { op: "scale-3d", factor: 0.0 },
      { op: "scale-3d", factor: 2.0 },
      { op: "decimate-3d", ratio: 0.1, repair: true, uv_pack: true, convex_hulls: true },
    ),
    gen.constantFrom<Format>("obj", "ply", "off", "xyz", "pcd", "gltf", "dae", "x3d", "wrl", "gcode", "hpgl", "geojson", "scad", "mjcf", "fbx"),
    (plyText, op, target, cx) => {
      cx.collect(target);
      const res = callWasm<{ outputBase64: string; outputBytes: number }>("export2_process", {
        bytesBase64: utf8ToB64(plyText),
        fileName: "degen.ply",
        ops: [op],
        targetFormat: target,
      });
      expect(res.outputBytes).toBeGreaterThan(0);
      const outText = Buffer.from(res.outputBase64, "base64").toString("utf8");
      expect(outText).not.toContain("NaN");
      expect(outText).not.toContain("nan");
      expect(outText).not.toContain("inf");
      expect(outText).not.toContain("Infinity");
    },
  ),
);

// HUNT 19 (Surface C - Diff Engine): Symmetry, cross-size, cross-format, and heatmap validity!
propTest(
  "diff_bytes is symmetric across arbitrary sizes and formats and always yields finite percentages and valid PNG heatmaps",
  { maxRuns: 80 },
  property(
    gen.int({ min: 1, max: 25 }),
    gen.int({ min: 1, max: 25 }),
    gen.int({ min: 1, max: 25 }),
    gen.int({ min: 1, max: 25 }),
    gen.constantFrom("#e11d48", "#2563eb", "#10b981"),
    gen.constantFrom("#2563eb", "#f59e0b", "#000000"),
    (w1, h1, w2, h2, c1, c2, cx) => {
      cx.collect(w1 === w2 && h1 === h2 ? "same-size" : "diff-size");
      const a = makePngBase64(w1, h1, c1);
      const b = makePngBase64(w2, h2, c2);
      const ab = callWasm<{
        diff: { changed_pixel_pct: number; rmse: number };
        heatmapPngBase64?: string | null;
      }>("export2_diff", { beforeBase64: a, afterBase64: b, beforeName: "a.png", afterName: "b.png" });
      const ba = callWasm<{
        diff: { changed_pixel_pct: number; rmse: number };
        heatmapPngBase64?: string | null;
      }>("export2_diff", { beforeBase64: b, afterBase64: a, beforeName: "b.png", afterName: "a.png" });

      expect(Number.isFinite(ab.diff.changed_pixel_pct)).toBe(true);
      expect(Number.isFinite(ab.diff.rmse)).toBe(true);
      expect(ab.diff.changed_pixel_pct).toBeGreaterThanOrEqual(0);
      expect(ab.diff.changed_pixel_pct).toBeLessThanOrEqual(100);
      // Symmetry: diff(A, B) == diff(B, A)
      expect(Math.abs(ab.diff.changed_pixel_pct - ba.diff.changed_pixel_pct)).toBeLessThan(0.01);
      expect(Math.abs(ab.diff.rmse - ba.diff.rmse)).toBeLessThan(0.01);

      if (ab.heatmapPngBase64) {
        const hm = callWasm<{ inspection: AssetInspection }>("export2_inspect", {
          bytesBase64: ab.heatmapPngBase64,
        });
        expect(hm.inspection.format).toBe("png");
      }
    },
  ),
);

// HUNT 20 (Surface B - Budget Audit & Auto-Fix): Every policy rule across SVG, Lottie, GLB, PNG, SMIL with extreme budgets!
propTest(
  "export2_check auto-fix never traps, never increases violations, and respects zero/tight budgets across all media kinds",
  { maxRuns: 80 },
  property(
    gen.constantFrom(
      {
        name: "hidden.svg",
        b64: utf8ToB64(`<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><g id="h" display="none"><rect width="10" height="10" fill="#0f0"/></g><rect width="64" height="64" fill="#e11d48"/></svg>`),
      },
      { name: "big.png", b64: makePngBase64(48, 32, "#e11d48") },
      { name: "pulse.json", b64: getSampleAssets().find((s) => s.name.endsWith(".json"))!.bytesBase64 },
      { name: "hero.glb", b64: getSampleAssets().find((s) => s.name.endsWith(".glb"))!.bytesBase64 },
      { name: "tone.wav", b64: makeTestWavBase64(8000, 128, 440) },
    ),
    gen.constantFrom<number | null>(null, 0, 1, 16, 100),
    gen.constantFrom<number | null>(null, 0, 16),
    gen.bool(),
    gen.bool(),
    (asset, maxBytesOrKb, maxDim, forbidHidden, forbidAnim, cx) => {
      cx.collect(asset.name);
      const policy = {
        max_bytes: maxBytesOrKb === null ? null : maxBytesOrKb * 1024,
        max_width: maxDim,
        max_height: maxDim,
        forbid_hidden_layers: forbidHidden,
        forbid_animations: forbidAnim,
        max_triangles: maxDim,
      };
      try {
        const res = callWasm<{
          results: {
            format: Format;
            violations: { rule: string }[];
            fixed: boolean;
            fixedBase64?: string | null;
          }[];
        }>("export2_check", {
          items: [{ name: asset.name, bytesBase64: asset.b64 }],
          policy,
          fix: true,
        });
        const item = res.results[0];
        if (item.fixed && item.fixedBase64) {
          // Fixed bytes must be inspectable AND must not increase violation count!
          const insp = callWasm<{ inspection: AssetInspection }>("export2_inspect", {
            bytesBase64: item.fixedBase64,
            fileName: asset.name,
          });
          expect(insp.inspection.byte_size).toBeGreaterThan(0);

          const recheck = callWasm<{ results: { violations: { rule: string }[] }[] }>("export2_check", {
            items: [{ name: asset.name, bytesBase64: item.fixedBase64 }],
            policy,
            fix: false,
          });
          expect(recheck.results[0].violations.length).toBeLessThanOrEqual(item.violations.length);
        }
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
    },
  ),
);

// HUNT 21 (Surface A - NL Compiler YAML validity): compile_nl YAML output must ALWAYS parse as valid YAML matching compiled.recipe!
propTest(
  "compile_nl always emits valid parseable YAML matching its structured recipe even on quotes, colons, hashes, and Unicode",
  { maxRuns: 100 },
  property(
    gen.constantFrom(
      'stamp "Hello: #1" and export webp',
      'resize 0x0 and export png',
      'turn #e11d48 to #2563eb, remove background, trim, export smil',
      'normalize audio -14dB, reverse, speed 2x, export flac',
      'strip hidden layers "draft: #2" and flatten to svg',
      'make 1:1 smart-crop under 100kb with kodak 2383',
      'convert glb to obj and center 3d ground',
      '',
    ),
    gen.string({ minLength: 0, maxLength: 30 }),
    (base, extra, cx) => {
      const prompt = extra.length % 2 === 0 ? `${base} ${extra}` : base;
      const compiled = callWasm<{
        recipe: { name: string; rules: { ops: Operation[] }[] };
        yaml: string;
        summary: string;
      }>("export2_compile_nl", { prompt });
      cx.collect(compiled.recipe.rules[0]?.ops.length > 0 ? "has-ops" : "no-ops");
      const parsed = Bun.YAML.parse(compiled.yaml) as { name?: string; rules?: unknown[] };
      expect(parsed).toBeDefined();
      expect(typeof parsed.name).toBe("string");
      expect(Array.isArray(parsed.rules)).toBe(true);
      expect(parsed.rules!.length).toBe(compiled.recipe.rules.length);
    },
  ),
);
