import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { getSampleAssets } from "../src/samples";
import type { Format, Operation } from "../src/types";
import { bytesToB64, callWasm, makeTestWavBase64, utf8ToB64 } from "./wasmHarness";

function makePngBase64(w: number, h: number, fill = "#e11d48"): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><rect width="${w}" height="${h}" fill="${fill}"/></svg>`;
  return callWasm<{ outputBase64: string }>("export2_process", {
    bytesBase64: utf8ToB64(svg),
    fileName: "seed.svg",
    ops: [],
    targetFormat: "png",
  }).outputBase64;
}

// Build a rich corpus of real valid encoded bytes across 30+ binary & text codecs!
function buildCodecCorpus(): { name: string; bytes: Uint8Array }[] {
  const corpus: { name: string; bytes: Uint8Array }[] = getSampleAssets().map((s) => ({
    name: s.name,
    bytes: new Uint8Array(Buffer.from(s.bytesBase64, "base64")),
  }));

  const seedPng = makePngBase64(16, 16, "#2563eb");
  const rasterTargets: Format[] = [
    "qoi", "ff", "pgm", "pbm", "xbm", "xpm", "sgi", "ras", "cur", "ico", "icns",
    "bmp", "tga", "tiff", "exr", "pcx", "fits", "dds", "ktx2", "heic", "jp2",
  ];
  for (const fmt of rasterTargets) {
    const out = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: seedPng,
      fileName: "seed.png",
      ops: [],
      targetFormat: fmt,
    });
    corpus.push({
      name: `gen.${fmt}`,
      bytes: new Uint8Array(Buffer.from(out.outputBase64, "base64")),
    });
  }

  const seedWav = makeTestWavBase64(8000, 128, 440);
  for (const fmt of ["wav", "aiff", "au", "caf", "flac", "midi", "m4a"] as Format[]) {
    const out = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: seedWav,
      fileName: "seed.wav",
      ops: [],
      targetFormat: fmt,
    });
    corpus.push({
      name: `gen.${fmt}`,
      bytes: new Uint8Array(Buffer.from(out.outputBase64, "base64")),
    });
  }

  const seedTtf = getSampleAssets().find((s) => s.name.endsWith(".ttf"));
  if (seedTtf) {
    const woff = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: seedTtf.bytesBase64,
      fileName: seedTtf.name,
      ops: [],
      targetFormat: "woff",
    });
    corpus.push({
      name: "gen.woff",
      bytes: new Uint8Array(Buffer.from(woff.outputBase64, "base64")),
    });
  }

  return corpus;
}

const CODEC_CORPUS = buildCodecCorpus();

// HUNT 5: Combinators (atlas, contact_sheet, gif, apng) under extreme zero / boundary params
propTest(
  "atlas, contact_sheet, gif, and apng handle extreme zero/tiny/large parameters cleanly without trapping WASM",
  { maxRuns: 80 },
  property(
    gen.int({ min: 1, max: 4 }),
    gen.int({ min: 0, max: 16 }),
    gen.int({ min: 0, max: 64 }),
    gen.int({ min: 0, max: 120 }),
    gen.constantFrom<Format>("png", "webp", "jpeg", "pdf"),
    (count, padOrGap, maxWOrCell, fps, sheetFmt, cx) => {
      cx.collect(sheetFmt);
      const items = Array.from({ length: count }, (_, i) => ({
        name: `frame-${i}.png`,
        bytesBase64: makePngBase64(4 + i * 3, 4 + ((i * 5) % 9), i % 2 === 0 ? "#e11d48" : "#2563eb"),
      }));

      try {
        const atlas = callWasm<{ imageBase64: string; manifest: { width: number; height: number; sprites: unknown[] } }>(
          "export2_atlas",
          { items, padding: padOrGap, maxWidth: maxWOrCell },
        );
        expect(atlas.manifest.sprites.length).toBe(count);
        expect(atlas.manifest.width).toBeGreaterThan(0);
        expect(atlas.manifest.height).toBeGreaterThan(0);
        expect(atlas.imageBase64.length).toBeGreaterThan(0);
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }

      try {
        const sheet = callWasm<{ imageBase64: string; width: number; height: number }>(
          "export2_contact_sheet",
          {
            items,
            columns: padOrGap % 5,
            cellSize: maxWOrCell,
            gap: padOrGap,
            background: "#f5f4f0",
            format: sheetFmt,
          },
        );
        expect(sheet.width).toBeGreaterThan(0);
        expect(sheet.height).toBeGreaterThan(0);
        expect(sheet.imageBase64.length).toBeGreaterThan(0);
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }

      try {
        const gif = callWasm<{ gifBase64: string; frames: number }>("export2_gif", { items, fps });
        expect(gif.frames).toBe(count);
        expect(gif.gifBase64.length).toBeGreaterThan(0);
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }

      try {
        const apng = callWasm<{ apngBase64: string; frames: number }>("export2_apng", { items, fps });
        expect(apng.frames).toBe(count);
        expect(apng.apngBase64.length).toBeGreaterThan(0);
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
    },
  ),
);

// HUNT 6: Natural-Language Recipe Compiler -> Execute compiled recipe ops on real PNG without error or panic!
propTest(
  "compile_nl produces executable ops and valid targets for adversarial prompt combinations",
  { maxRuns: 100 },
  property(
    gen.constantFrom(
      "resize to 0x0 and export webp",
      "resize to 999999x999999 png",
      "turn #ff0000 to #0000ff, trim, dither gameboy, export smil",
      "normalize audio to -14dB, speed 0x, fade 10s, export midi",
      "remove background, pad to 64x64, halftone, pixelate 0, export qoi",
      "crop to 16:9, smart crop, target size 0kb, export jpeg",
      "flatten layers, optimize, strip metadata, export farbfeld",
      "convert to glsl shader and minify",
      "make an xcassets icon set at 64px",
      "export as data-uri and plist",
      "",
      "   \n\t  ",
      "resize -50px width 0 height -1 to webp @ 999% quality",
    ),
    gen.string({ minLength: 0, maxLength: 32 }),
    (basePrompt, noise, cx) => {
      const prompt = noise.length % 3 === 0 ? `${basePrompt} ${noise}` : basePrompt;
      const compiled = callWasm<{
        recipe: { rules: { ops: Operation[]; output?: { format?: Format | null } }[] };
        yaml: string;
        summary: string;
      }>("export2_compile_nl", { prompt });

      expect(typeof compiled.yaml).toBe("string");
      expect(compiled.yaml.length).toBeGreaterThan(0);
      const rule = compiled.recipe.rules[0];
      expect(rule).toBeDefined();
      cx.collect(rule.output?.format ?? "none");

      if (rule.ops.length > 0) {
        const pngB64 = makePngBase64(16, 16, "#ff0000");
        const res = callWasm<{ outputBytes: number }>("export2_process", {
          bytesBase64: pngB64,
          fileName: "nl-test.png",
          ops: rule.ops,
          targetFormat: "png",
        });
        expect(res.outputBytes).toBeGreaterThan(0);
      }
    },
  ),
);

// HUNT 7: Structure-aware mutation fuzzing across 42 real encoded codecs -> WASM must NEVER trap!
propTest(
  "truncated and byte-mutated real codecs across 42 formats never panic or trap export2-wasm",
  { maxRuns: 500 },
  property(
    gen.int({ min: 0, max: CODEC_CORPUS.length - 1 }),
    gen.int({ min: 0, max: 100 }),
    gen.int({ min: 0, max: 8 }),
    gen.int({ min: 0, max: 255 }),
    gen.int({ min: 0, max: 4096 }),
    (sampleIdx, truncPct, mutations, byteVal, offsetSeed, cx) => {
      const s = CODEC_CORPUS[sampleIdx];
      cx.collect(s.name);
      const cutLen = Math.floor((s.bytes.length * truncPct) / 100);
      const mutated = s.bytes.slice(0, cutLen);
      for (let i = 0; i < mutations && mutated.length > 0; i++) {
        const pos = (offsetSeed + i * 17) % mutated.length;
        mutated[pos] = (byteVal + i * 31) & 0xff;
      }
      const b64 = bytesToB64(mutated);

      try {
        callWasm("export2_inspect", { bytesBase64: b64, fileName: s.name });
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }

      const fastTarget: Format = /\.(wav|aiff|au|caf|flac|mid|midi|m4a)$/.test(s.name) ? "wav" : "qoi";
      try {
        callWasm("export2_process", {
          bytesBase64: b64,
          fileName: s.name,
          ops: [{ op: "optimize" }],
          targetFormat: fastTarget,
        });
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
    },
  ),
);
