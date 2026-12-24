import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { decodeRecipeShareHash, encodeRecipeShareHash } from "../src/api";
import type { Format, Operation } from "../src/types";
import { callWasm, makeTestWavBase64, utf8ToB64 } from "./wasmHarness";

const hexColorGen = gen
  .tuple(
    gen.int({ min: 0, max: 255 }),
    gen.int({ min: 0, max: 255 }),
    gen.int({ min: 0, max: 255 }),
  )
  .map(
    ([r, g, b]) =>
      `#${r.toString(16).padStart(2, "0")}${g.toString(16).padStart(2, "0")}${b.toString(16).padStart(2, "0")}`,
  );

// 1. Recipe share URL codec round-trip property
propTest(
  "encodeRecipeShareHash / decodeRecipeShareHash round-trips all fields",
  { maxRuns: 80 },
  property(
    gen.constantFrom<Format>("png", "webp", "svg", "glb", "caf", "heic", "vue", "plist"),
    gen.int({ min: 10, max: 100 }),
    gen.bool(),
    hexColorGen,
    (targetFormat, quality, hasHiddenLayers, color, cx) => {
      cx.collect(targetFormat);
      const ops: Operation[] = [
        { op: "recolor", from: "#ff0000", to: color, tolerance: 0.25 },
        { op: "coreml", model: "RealESRGAN.mlpackage", compute: "ane" },
      ];
      const payload = {
        v: 1 as const,
        ops,
        targetFormat,
        quality,
        when: {
          hasHiddenLayers,
          minWidth: hasHiddenLayers ? 1024 : null,
          hasAnimations: false,
          containsColor: color,
        },
        fanout: [
          {
            id: "b1",
            label: "Thumb",
            format: "webp" as Format,
            suffix: "-thumb",
            width: 512,
            quality: 80,
          },
        ],
      };
      const hash = encodeRecipeShareHash(payload);
      expect(hash.startsWith("#recipe=")).toBe(true);
      const decoded = decodeRecipeShareHash(hash);
      expect(decoded).not.toBeNull();
      expect(decoded?.targetFormat).toBe(targetFormat);
      expect(decoded?.quality).toBe(quality);
      expect(decoded?.when?.hasHiddenLayers).toBe(hasHiddenLayers);
      expect(decoded?.ops.length).toBe(2);
      expect(decoded?.fanout?.length).toBe(1);
    },
  ),
);

// 2. Real export2_wasm.wasm deterministic multi-format raster round-trip
propTest(
  "SVG -> extended raster format -> PNG via export2-wasm is deterministic and non-empty",
  { maxRuns: 40 },
  property(
    hexColorGen,
    gen.int({ min: 16, max: 48 }),
    gen.constantFrom<Format>("ff", "pgm", "pbm", "qoi", "xbm", "xpm", "sgi", "ras", "cur"),
    (fill, size, midFmt, cx) => {
      cx.collect(midFmt);
      const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}"><rect x="2" y="2" width="${size - 4}" height="${size - 4}" fill="${fill}"/></svg>`;
      const first = callWasm<{
        outputFormat: Format;
        outputBase64: string;
        outputBytes: number;
      }>("export2_process", {
        bytesBase64: utf8ToB64(svg),
        fileName: "prop.svg",
        ops: [],
        targetFormat: midFmt,
      });
      const second = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: utf8ToB64(svg),
        fileName: "prop.svg",
        ops: [],
        targetFormat: midFmt,
      });
      expect(first.outputFormat).toBe(midFmt);
      expect(first.outputBytes).toBeGreaterThan(0);
      // Determinism invariant: identical input produces identical output bytes
      expect(first.outputBase64).toBe(second.outputBase64);

      const roundtrip = callWasm<{ outputFormat: Format; outputBytes: number }>(
        "export2_process",
        {
          bytesBase64: first.outputBase64,
          fileName: `mid.${midFmt}`,
          ops: [],
          targetFormat: "png",
        },
      );
      expect(roundtrip.outputFormat).toBe("png");
      expect(roundtrip.outputBytes).toBeGreaterThan(20);
    },
  ),
);

// 3. Real export2_wasm.wasm Audio DSP + Apple CAF / FLAC / SVG Waveform property
propTest(
  "WAV audio DSP ops convert cleanly to WAV, AIFF, CAF, FLAC, MIDI, or SVG waveform",
  { maxRuns: 40 },
  property(
    gen.constantFrom(8000, 16000, 22050),
    gen.int({ min: 120, max: 600 }),
    gen.constantFrom<Format>("wav", "aiff", "au", "caf", "flac", "midi", "svg"),
    gen.bool(),
    (sr, frames, target, reverse, cx) => {
      cx.collect(target);
      const wavB64 = makeTestWavBase64(sr, frames, 440);
      const ops: Operation[] = [
        { op: "audio-normalize", target_db: -1 },
        ...(reverse ? ([{ op: "audio-reverse" }] as Operation[]) : []),
        { op: "audio-fade", fade_in_secs: 0.005, fade_out_secs: 0.005 },
      ];
      const res = callWasm<{ outputFormat: Format; outputBytes: number }>("export2_process", {
        bytesBase64: wavB64,
        fileName: "tone.wav",
        ops,
        targetFormat: target,
      });
      expect(res.outputFormat).toBe(target);
      expect(res.outputBytes).toBeGreaterThan(16);
    },
  ),
);

// 4. Real export2_wasm.wasm ZIP Bundle + SHA-256 receipt integrity property
propTest(
  "bundle_zip always produces a valid PK ZIP and 64-hex SHA-256 receipt for every item",
  { maxRuns: 50 },
  property(
    gen.int({ min: 1, max: 5 }),
    gen.string({ minLength: 1, maxLength: 40 }),
    (count, body, cx) => {
      cx.collect(count === 1 ? "single" : "multi");
      const items = Array.from({ length: count }, (_, idx) => ({
        path: `asset_${idx}.txt`,
        bytesBase64: utf8ToB64(`${body}-${idx}`),
        inputBytes: body.length + 2,
        format: "ascii",
      }));
      const res = callWasm<{
        zipBase64: string;
        zipBytes: number;
        receipt: {
          file_count: number;
          files: { path: string; sha256: string; output_bytes: number }[];
        };
      }>("export2_bundle_zip", { items });

      const raw = Buffer.from(res.zipBase64, "base64");
      expect(raw[0]).toBe(0x50); // 'P'
      expect(raw[1]).toBe(0x4b); // 'K'
      expect(res.receipt.file_count).toBe(count);
      expect(res.receipt.files.length).toBe(count);
      for (const f of res.receipt.files) {
        expect(f.sha256).toMatch(/^[0-9a-f]{64}$/);
      }
    },
  ),
);
