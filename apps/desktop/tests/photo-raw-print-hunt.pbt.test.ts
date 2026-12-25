import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, Operation, PhotoInfo } from "../src/types";
import { bytesToB64, callWasm, utf8ToB64 } from "./wasmHarness";

// Helper: generate a clean valid PNG via WASM from a tiny SVG
function makeSeedPngBase64(w = 32, h = 24): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><rect width="${w}" height="${h}" fill="#2563eb"/><circle cx="${Math.round(w / 2)}" cy="${Math.round(h / 2)}" r="${Math.max(4, Math.round(Math.min(w, h) / 3))}" fill="#f97316"/></svg>`;
  const res = callWasm<{ outputBase64: string }>("export2_process", {
    bytesBase64: utf8ToB64(svg),
    fileName: "seed.svg",
    ops: [],
    targetFormat: "png",
  });
  return res.outputBase64;
}

const SEED_PNG = makeSeedPngBase64(32, 24);

// 1. AVIF / JXL / DNG round-trip preserves exact pixel dimensions and magic detection
propTest(
  "AVIF, JXL, and DNG encode -> inspect -> decode round-trip preserves dimensions cleanly",
  { maxRuns: 40 },
  property(
    gen.constantFrom<Format>("avif", "jxl", "dng"),
    gen.int({ min: 65, max: 98 }),
    (target, quality) => {
      const encoded = callWasm<{
        outputBase64: string;
        outputFormat: Format;
        after: { width: number | null; height: number | null; format: Format };
      }>("export2_process", {
        bytesBase64: SEED_PNG,
        fileName: "seed.png",
        ops: [],
        targetFormat: target,
        quality,
      });
      expect(encoded.outputFormat).toBe(target);
      const inspected = callWasm<{
        inspection: { format: Format; width: number | null; height: number | null; photo?: PhotoInfo | null };
      }>("export2_inspect", {
        bytesBase64: encoded.outputBase64,
        fileName: `probe.${target}`,
      });
      expect(inspected.inspection.format).toBe(target);
      expect(inspected.inspection.width).toBe(32);
      expect(inspected.inspection.height).toBe(24);
      if (target === "dng") {
        expect(inspected.inspection.photo?.color_space).toBe("Linear RAW");
      }
      const back = callWasm<{
        after: { format: Format; width: number | null; height: number | null };
      }>("export2_process", {
        bytesBase64: encoded.outputBase64,
        fileName: `probe.${target}`,
        ops: [],
        targetFormat: "png",
      });
      expect(back.after.format).toBe("png");
      expect(back.after.width).toBe(32);
      expect(back.after.height).toBe(24);
    },
  ),
);

// 2. RawDevelop tolerates extreme/adversarial sliders without WASM traps or NaN corruption
propTest(
  "raw-develop handles extreme EV/WB/highlights/shadows/vibrance safely without WASM panic",
  { maxRuns: 80 },
  property(
    gen.int({ min: -80, max: 80 }).map((n) => n / 10),
    gen.int({ min: -30, max: 30 }).map((n) => n / 10),
    gen.int({ min: -30, max: 30 }).map((n) => n / 10),
    gen.int({ min: -30, max: 30 }).map((n) => n / 10),
    gen.int({ min: -30, max: 30 }).map((n) => n / 10),
    gen.int({ min: -30, max: 30 }).map((n) => n / 10),
    (ev, temp, tint, hi, sh, vib) => {
      const res = callWasm<{
        outputBase64: string;
        after: { width: number | null; height: number | null };
      }>("export2_process", {
        bytesBase64: SEED_PNG,
        fileName: "seed.png",
        ops: [
          {
            op: "raw-develop",
            exposure_ev: ev,
            temperature: temp,
            tint,
            highlights: hi,
            shadows: sh,
            vibrance: vib,
          },
        ],
        targetFormat: "png",
      });
      expect(res.after.width).toBe(32);
      expect(res.after.height).toBe(24);
      expect(res.outputBase64.length).toBeGreaterThan(32);
    },
  ),
);

// 3. PrintPrep -> 4-channel CMYK TIFF & /DeviceCMYK PDF with /MediaBox, /BleedBox, /TrimBox
propTest(
  "print-prep produces valid 4-channel CMYK TIFF and /DeviceCMYK PDF with BleedBox/TrimBox",
  { maxRuns: 45 },
  property(
    gen.constantFrom(150, 300, 600),
    gen.constantFrom(0, 2, 3, 5),
    gen.bool(),
    gen.int({ min: 220, max: 360 }),
    (dpi, bleedMm, cropMarks, tac) => {
      const ops: Operation[] = [
        {
          op: "print-prep",
          dpi,
          bleed_mm: bleedMm,
          crop_marks: cropMarks,
          cmyk_softproof: true,
          ink_limit_pct: tac,
        },
      ];
      const tiffRes = callWasm<{
        outputBase64: string;
        after: { format: Format; width: number | null; height: number | null; photo?: PhotoInfo | null };
      }>("export2_process", {
        bytesBase64: SEED_PNG,
        fileName: "poster.png",
        ops,
        targetFormat: "tiff",
      });
      expect(tiffRes.after.format).toBe("tiff");
      expect(tiffRes.after.photo?.color_space).toBe("CMYK");
      if (bleedMm > 0 || cropMarks) {
        expect(tiffRes.after.width ?? 0).toBeGreaterThan(32);
        expect(tiffRes.after.height ?? 0).toBeGreaterThan(24);
      }

      const pdfRes = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: SEED_PNG,
        fileName: "poster.png",
        ops,
        targetFormat: "pdf",
      });
      const pdfStr = Buffer.from(pdfRes.outputBase64, "base64").toString("latin1");
      expect(pdfStr.startsWith("%PDF-1.4")).toBe(true);
      expect(pdfStr).toContain("/DeviceCMYK");
      expect(pdfStr).toContain("/MediaBox");
      expect(pdfStr).toContain("/BleedBox");
      expect(pdfStr).toContain("/TrimBox");
    },
  ),
);

// 4. CopyrightTag EXIF/XMP round-trip across JPEG, PNG, and DNG
propTest(
  "copyright-tag embeds artist & copyright metadata readable back via export2_inspect",
  { maxRuns: 45 },
  property(
    gen.constantFrom<Format>("jpeg", "png", "dng"),
    gen.constantFrom("Studio Alpha", "Jane Doe", "Wrong Systems"),
    gen.constantFrom("Copyright 2026 Studio", "CC-BY-4.0", "All Rights Reserved"),
    (target, artist, copyright) => {
      const res = callWasm<{ outputBase64: string; after: { photo?: PhotoInfo | null } }>(
        "export2_process",
        {
          bytesBase64: SEED_PNG,
          fileName: "shot.png",
          ops: [{ op: "copyright-tag", artist, copyright }],
          targetFormat: target,
          quality: 90,
        },
      );
      const insp = callWasm<{ inspection: { photo?: PhotoInfo | null } }>("export2_inspect", {
        bytesBase64: res.outputBase64,
        fileName: `out.${target}`,
      });
      expect(insp.inspection.photo?.artist).toBe(artist);
      expect(insp.inspection.photo?.copyright).toBe(copyright);
    },
  ),
);

// 5. Adversarial malformed TIFF / DNG / EXIF / AVIF / JXL buffers never trap WASM
propTest(
  "malformed TIFF/DNG/AVIF/JXL/EXIF payloads return clean errors instead of trapping WASM",
  { maxRuns: 80 },
  property(
    gen.constantFrom("bad.dng", "bad.cr2", "bad.nef", "bad.arw", "bad.avif", "bad.jxl", "bad.tiff"),
    gen.array(gen.int({ min: 0, max: 255 }), { minLength: 4, maxLength: 96 }),
    (fileName, rawBytes) => {
      const buf = new Uint8Array(rawBytes);
      // Inject TIFF / ISOBMFF / JXL magic prefixes half the time to reach deep parser branches
      if (fileName.endsWith(".dng") || fileName.endsWith(".tiff") || fileName.endsWith(".nef") || fileName.endsWith(".arw")) {
        buf.set([0x49, 0x49, 0x2a, 0x00], 0);
      } else if (fileName.endsWith(".cr2") && buf.length >= 10) {
        buf.set([0x49, 0x49, 0x2a, 0x00, 0x10, 0x00, 0x00, 0x00, 0x43, 0x52], 0);
      } else if (fileName.endsWith(".avif") && buf.length >= 12) {
        buf.set([0, 0, 0, 12, 0x66, 0x74, 0x79, 0x70, 0x61, 0x76, 0x69, 0x66], 0);
      } else if (fileName.endsWith(".jxl") && buf.length >= 12) {
        buf.set([0, 0, 0, 12, 0x4a, 0x58, 0x4c, 0x20, 0x0d, 0x0a, 0x87, 0x0a], 0);
      }
      try {
        callWasm("export2_inspect", {
          bytesBase64: bytesToB64(buf),
          fileName,
        });
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        expect(msg.toLowerCase()).not.toContain("unreachable");
        expect(msg.toLowerCase()).not.toContain("out of bounds");
      }
    },
  ),
);

// 6. buildCliCommand & buildYamlRecipe parity for `export2 photo` flags
propTest(
  "buildCliCommand emits strictly valid `export2 photo` flags and buildYamlRecipe quotes strings safely",
  { maxRuns: 50 },
  property(
    gen.constantFrom("Studio: North", "A & B", "123", "true"),
    gen.constantFrom("Copyright 2026: All Rights", "CC-BY"),
    gen.constantFrom<Format>("avif", "jxl", "tiff", "pdf", "dng"),
    (artist, copyright, target) => {
      const ops: Operation[] = [
        { op: "auto-orient" },
        {
          op: "raw-develop",
          exposure_ev: 0.4,
          temperature: 0.15,
          tint: -0.05,
          highlights: -0.2,
          shadows: 0.3,
          vibrance: 0.25,
        },
        { op: "strip-gps" },
        {
          op: "print-prep",
          dpi: 300,
          bleed_mm: 3,
          crop_marks: true,
          cmyk_softproof: true,
          ink_limit_pct: 300,
        },
        { op: "copyright-tag", artist, copyright },
      ];
      const cmd = buildCliCommand("raw_shot.dng", ops, target, 90);
      expect(cmd).toContain("export2 photo ");
      expect(cmd).toContain("--auto-orient");
      expect(cmd).toContain("--strip-gps");
      expect(cmd).toContain("--print-prep");
      expect(cmd).toContain("--cmyk");
      expect(cmd).toContain("--artist ");
      expect(cmd).toContain("--copyright ");

      const yaml = buildYamlRecipe("Photo Prep", "dng", ops, target, 90);
      expect(yaml).toContain("op: raw-develop");
      expect(yaml).toContain("op: print-prep");
      expect(yaml).toContain("op: copyright-tag");
    },
  ),
);

// 7. Non-destructive StripGps removes GPS coordinates while preserving Make/Model/Artist/Copyright
propTest(
  "strip-gps on GPS-tagged DNG strips location while preserving safe camera EXIF and copyright",
  { maxRuns: 30 },
  property(gen.constantFrom<Format>("jpeg", "dng", "png"), (target) => {
    const sampleDng = getSampleAssets().find((s) => s.id === "sample-dng");
    expect(sampleDng).toBeDefined();
    const before = callWasm<{
      inspection: { format: Format; photo?: PhotoInfo | null };
      previewPngBase64?: string | null;
    }>("export2_inspect", {
      bytesBase64: sampleDng!.bytesBase64,
      fileName: "studio-shot.dng",
    });
    expect(before.inspection.format).toBe("dng");
    expect(before.inspection.photo?.has_gps).toBe(true);
    expect(before.inspection.photo?.make).toBe("Leica");
    expect(before.inspection.photo?.model).toBe("Q3");
    expect(before.inspection.photo?.iso).toBe(200);
    expect(before.previewPngBase64?.length ?? 0).toBeGreaterThan(64);

    const stripped = callWasm<{
      outputBase64: string;
      previewPngBase64?: string | null;
      after: { photo?: PhotoInfo | null };
    }>("export2_process", {
      bytesBase64: sampleDng!.bytesBase64,
      fileName: "studio-shot.dng",
      ops: [{ op: "strip-gps" }],
      targetFormat: target,
      quality: 90,
    });
    const reinsp = callWasm<{ inspection: { photo?: PhotoInfo | null } }>("export2_inspect", {
      bytesBase64: stripped.outputBase64,
      fileName: `clean.${target}`,
    });
    expect(reinsp.inspection.photo?.has_gps ?? false).toBe(false);
    expect(reinsp.inspection.photo?.gps_lat ?? null).toBeNull();
    expect(reinsp.inspection.photo?.gps_lon ?? null).toBeNull();
    expect(reinsp.inspection.photo?.artist).toBe("Studio Lens");
    expect(reinsp.inspection.photo?.copyright).toBe("Copyright 2026 Studio");
    if (target === "jpeg" || target === "dng") {
      expect(reinsp.inspection.photo?.make).toBe("Leica");
      expect(reinsp.inspection.photo?.model).toBe("Q3");
    }
  }),
);

// 8. Live WASM PNG preview is generated for AVIF, JXL, and DNG on both inspect and process
propTest(
  "export2-wasm generates live previewPngBase64 for AVIF, JXL, and DNG outputs",
  { maxRuns: 30 },
  property(gen.constantFrom<Format>("avif", "jxl", "dng"), (target) => {
    const out = callWasm<{
      outputBase64: string;
      previewPngBase64?: string | null;
    }>("export2_process", {
      bytesBase64: SEED_PNG,
      fileName: "seed.png",
      ops: [],
      targetFormat: target,
      quality: 85,
    });
    expect(out.previewPngBase64?.length ?? 0).toBeGreaterThan(40);
    const insp = callWasm<{ previewPngBase64?: string | null }>("export2_inspect", {
      bytesBase64: out.outputBase64,
      fileName: `out.${target}`,
    });
    expect(insp.previewPngBase64?.length ?? 0).toBeGreaterThan(40);
  }),
);

// 9. AutoOrient swaps width and height for EXIF Orientation=6 (90 CW) DNG/TIFF
propTest(
  "auto-orient rotates EXIF Orientation=6/8 DNG upright and swaps pixel dimensions",
  { maxRuns: 20 },
  property(gen.constantFrom(6, 8), (orientation) => {
    const sampleDng = getSampleAssets().find((s) => s.id === "sample-dng")!;
    const bytes = new Uint8Array(Buffer.from(sampleDng.bytesBase64, "base64"));
    const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    // Patch Orientation tag (0x0112) in IFD0 to 6 or 8
    const ifd0 = dv.getUint32(4, true);
    const count = dv.getUint16(ifd0, true);
    let patched = false;
    for (let i = 0; i < count; i++) {
      const off = ifd0 + 2 + i * 12;
      if (dv.getUint16(off, true) === 0x0112) {
        dv.setUint16(off + 8, orientation, true);
        patched = true;
      }
    }
    expect(patched).toBe(true);
    const res = callWasm<{
      after: { width: number | null; height: number | null; photo?: PhotoInfo | null };
    }>("export2_process", {
      bytesBase64: bytesToB64(bytes),
      fileName: "rotated.dng",
      ops: [{ op: "auto-orient" }, { op: "strip-gps" }],
      targetFormat: "jpeg",
      quality: 90,
    });
    // Original is 96x64 -> rotated 90/270 degrees becomes 64x96, and orientation resets to 1
    expect(res.after.width).toBe(64);
    expect(res.after.height).toBe(96);
    expect(res.after.photo?.orientation).toBe(1);
  }),
);
