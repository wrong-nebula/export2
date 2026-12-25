import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { callWasm, makeTestWavBase64, utf8ToB64 } from "./wasmHarness";

// PASS 4 HUNT 1: AudioTrim with huge duration_secs on wasm32 (32-bit usize) wraps start_f + u32::MAX -> SLICE PANIC / WASM TRAP!
propTest(
  "AudioTrim with huge duration_secs or start_secs never overflows usize or traps WASM",
  { maxRuns: 60 },
  property(
    gen.constantFrom(0.01, 0.02, 0.5, 1e12, 1e30),
    gen.constantFrom(0.01, 1e10, 1e20, 1e30, 1e38),
    (startSecs, durSecs) => {
      const wavB64 = makeTestWavBase64(8000, 400, 440);
      const res = callWasm<{ outputBytes: number; outputFormat: string }>("export2_process", {
        bytesBase64: wavB64,
        fileName: "tone.wav",
        ops: [{ op: "audio-trim", start_secs: startSecs, duration_secs: durSecs }],
        targetFormat: "wav",
      });
      expect(res.outputBytes).toBeGreaterThan(40);
      expect(res.outputFormat).toBe("wav");
    },
  ),
);

// PASS 4 HUNT 2: SVG -> TSX must handle XML comments, DOCTYPE, and self-closing <svg .../> cleanly!
propTest(
  "svg_to_tsx produces valid JSX on comments, DOCTYPE, and self-closing <svg/> tags",
  { maxRuns: 50 },
  property(
    gen.constantFrom(
      `<!-- generated icon --><svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><rect width="24" height="24" fill="#e11d48"/></svg>`,
      `<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd"><svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><circle cx="12" cy="12" r="8" fill="#2563eb"/></svg>`,
      `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"/>`,
    ),
    (svg) => {
      const res = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: utf8ToB64(svg),
        fileName: "icon.svg",
        ops: [],
        targetFormat: "tsx",
      });
      const tsx = Buffer.from(res.outputBase64, "base64").toString("utf8");
      // Must NOT inject {...props} inside a comment, DOCTYPE, or after `/` of a self-closing tag!
      expect(tsx.includes("-- {...props}>")).toBe(false);
      expect(tsx.includes("/ {...props}>")).toBe(false);
      expect(tsx.includes("<!--")).toBe(false);
      expect(tsx.includes("<!DOCTYPE")).toBe(false);
      expect(/<svg\b[^>]*\{\.\.\.props\}\s*\/?>/.test(tsx)).toBe(true);
    },
  ),
);

// PASS 4 HUNT 3: SVG -> SwiftUI must never divide by 0.00 / negative / NaN viewport; CSS tokens must prevent comment breakout!
propTest(
  "svg_to_swiftui clamps degenerate viewports (> 0) and CSS tokens block `*/` comment injection",
  { maxRuns: 50 },
  property(
    gen.constantFrom("0", "-16", "NaN", "Infinity"),
    gen.constantFrom("evil */ body { color: red; } /*.svg", "brand.svg"),
    (badDim, fileName) => {
      const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${badDim}" height="${badDim}"><rect width="10" height="10" fill="#e11d48"/></svg>`;
      const swift = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: utf8ToB64(svg),
        fileName,
        ops: [],
        targetFormat: "swiftui",
      });
      const swiftCode = Buffer.from(swift.outputBase64, "base64").toString("utf8");
      expect(swiftCode.includes("/ 0.00")).toBe(false);
      expect(swiftCode.includes("/ -")).toBe(false);
      expect(swiftCode.includes("NaN")).toBe(false);
      expect(swiftCode.includes("inf")).toBe(false);

      const css = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: utf8ToB64(`<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#e11d48"/></svg>`),
        fileName,
        ops: [],
        targetFormat: "css",
      });
      const cssText = Buffer.from(css.outputBase64, "base64").toString("utf8");
      const firstLine = cssText.split("\n")[0] ?? "";
      // Exactly one `*/` closing the header comment (no comment breakout!)
      expect((firstLine.match(/\*\//g) ?? []).length).toBe(1);
    },
  ),
);

// PASS 4 HUNT 4: Huge LUT_3D_SIZE in .cube files must NOT overflow u32 (`size * size * size`)!
propTest(
  "inspecting .cube LUT with huge LUT_3D_SIZE never overflows u32 or reports wrapped grid counts",
  { maxRuns: 40 },
  property(
    gen.constantFrom(2000, 100000, 4294967295, 0),
    (badSize) => {
      const cube = `TITLE "Overflow"\nLUT_3D_SIZE ${badSize}\n0.0 0.0 0.0\n`;
      const res = callWasm<{
        inspection: { width?: number | null; layers: { name: string }[] };
      }>("export2_inspect", {
        bytesBase64: utf8ToB64(cube),
        fileName: "huge.cube",
      });
      const w = res.inspection.width ?? 0;
      expect(w).toBeGreaterThanOrEqual(2);
      expect(w).toBeLessThanOrEqual(256);
      const gridLayer = res.inspection.layers.find((l) => l.name.startsWith("Grid:"))?.name ?? "";
      expect(gridLayer.includes(`(${w * w * w} entries)`)).toBe(true);
    },
  ),
);
