import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { bytesToB64, callWasm, utf8ToB64 } from "./wasmHarness";

// Helper: parse local file headers directly from a stored ZIP buffer to inspect actual ZIP entry names
function parseZipEntryNames(zipBytes: Uint8Array): string[] {
  const names: string[] = [];
  const dv = new DataView(zipBytes.buffer, zipBytes.byteOffset, zipBytes.byteLength);
  let pos = 0;
  while (pos + 30 <= zipBytes.length) {
    const sig = dv.getUint32(pos, true);
    if (sig !== 0x04034b50) break;
    const compSize = dv.getUint32(pos + 18, true);
    const nameLen = dv.getUint16(pos + 26, true);
    const extraLen = dv.getUint16(pos + 28, true);
    const nameStart = pos + 30;
    const dataStart = nameStart + nameLen + extraLen;
    if (dataStart + compSize > zipBytes.length) break;
    names.push(new TextDecoder().decode(zipBytes.subarray(nameStart, nameStart + nameLen)));
    pos = dataStart + compSize;
  }
  return names;
}

// PASS 3 HUNT 1: ZIP-Slip traversal bypasses (`....//`, trailing `/..`, `C:\`, NUL) & duplicate/receipt clobber!
propTest(
  "bundle_zip blocks all ZIP-slip path traversal variants, drive letters, and duplicate/receipt collisions",
  { maxRuns: 80 },
  property(
    gen.constantFrom(
      "....//....//etc/passwd",
      "../../../etc/shadow",
      "foo/..",
      "a/b/../../c.png",
      "C:\\Windows\\System32\\cmd.exe",
      "D:/secret/key.pem",
      "/leading/slash.png",
      "export2-receipt.json",
      "sub/\0evil.png",
      "..",
      ".",
    ),
    (evilPath, cx) => {
      cx.collect(evilPath);
      const payload = utf8ToB64("hello");
      const res = callWasm<{
        zipBase64: string;
        receipt: { file_count: number; files: { path: string }[] };
      }>("export2_bundle_zip", {
        items: [
          { path: evilPath, bytesBase64: payload, inputBytes: 5, format: "png" },
          { path: evilPath, bytesBase64: payload, inputBytes: 5, format: "png" },
        ],
      });
      const zipBytes = Uint8Array.from(Buffer.from(res.zipBase64, "base64"));
      const entryNames = parseZipEntryNames(zipBytes);
      expect(entryNames.length).toBe(3); // 2 items + 1 export2-receipt.json

      // 1. Every entry name MUST be strictly unique (no clobbering sibling files or export2-receipt.json!)
      expect(new Set(entryNames).size).toBe(entryNames.length);

      // 2. Zero ZIP-slip components (`..`, leading `/`, backslashes, drive prefixes `C:`, NUL bytes)
      for (const name of entryNames) {
        expect(name.startsWith("/")).toBe(false);
        expect(name.includes("\\")).toBe(false);
        expect(name.includes("\0")).toBe(false);
        expect(/^[A-Za-z]:/.test(name)).toBe(false);
        for (const seg of name.split("/")) {
          expect(seg).not.toBe("..");
          expect(seg).not.toBe(".");
          expect(seg.length).toBeGreaterThan(0);
        }
      }
    },
  ),
);

// PASS 3 HUNT 2: explode_svg_groups MUST handle nested <g> groups and non-<g> tags like <glyph>/<gpath> cleanly!
propTest(
  "explode_bytes on nested <g> SVGs and <glyph>-bearing SVGs emits well-formed, inspectable SVGs",
  { maxRuns: 40 },
  property(
    gen.constantFrom(
      `<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><g id="outer"><g id="inner"><rect width="16" height="16" fill="#e11d48"/></g></g><g id="badge"><circle cx="32" cy="32" r="10" fill="#2563eb"/></g></svg>`,
      `<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><defs><font><glyph unicode="a" d="M0 0h10v10z"/></font></defs><g id="layer1"><rect width="20" height="20" fill="#10b981"/></g></svg>`,
    ),
    gen.constantFrom("hero.svg", "....//evil.svg"),
    (svgText, fileName) => {
      const res = callWasm<{
        zipBase64: string;
        receipt: { file_count: number; files: { path: string }[] };
      }>("export2_explode", {
        bytesBase64: utf8ToB64(svgText),
        fileName,
      });
      const zipBytes = Uint8Array.from(Buffer.from(res.zipBase64, "base64"));
      const names = parseZipEntryNames(zipBytes);
      expect(res.receipt.file_count).toBeGreaterThanOrEqual(1);
      for (const name of names) {
        expect(name.split("/").includes("..")).toBe(false);
      }
      // Extract every .svg entry from the ZIP and verify balanced <g> / </g> tags AND valid rasterization via WASM!
      const dv = new DataView(zipBytes.buffer, zipBytes.byteOffset, zipBytes.byteLength);
      let pos = 0;
      let checkedSvgs = 0;
      while (pos + 30 <= zipBytes.length) {
        if (dv.getUint32(pos, true) !== 0x04034b50) break;
        const compSize = dv.getUint32(pos + 18, true);
        const nameLen = dv.getUint16(pos + 26, true);
        const extraLen = dv.getUint16(pos + 28, true);
        const nameStart = pos + 30;
        const dataStart = nameStart + nameLen + extraLen;
        const name = new TextDecoder().decode(zipBytes.subarray(nameStart, nameStart + nameLen));
        const body = zipBytes.subarray(dataStart, dataStart + compSize);
        if (name.endsWith(".svg")) {
          checkedSvgs += 1;
          const xml = new TextDecoder().decode(body);
          const openGs = (xml.match(/<g(?=[\s>])/g) ?? []).length;
          const closeGs = (xml.match(/<\/g>/g) ?? []).length;
          expect(openGs).toBe(closeGs);
          // Must also parse & rasterize cleanly in resvg/export2-wasm!
          const png = callWasm<{ outputBytes: number }>("export2_process", {
            bytesBase64: bytesToB64(body),
            fileName: "part.svg",
            ops: [],
            targetFormat: "png",
          });
          expect(png.outputBytes).toBeGreaterThan(20);
        }
        pos = dataStart + compSize;
      }
      expect(checkedSvgs).toBeGreaterThanOrEqual(1);
    },
  ),
);

// PASS 3 HUNT 3: Pure-Rust multi-resolution MJPEG stream + VideoCrop/VideoTrim/VideoRotate never traps WASM!
propTest(
  "mixed-resolution MJPEG frames survive VideoCrop, VideoTrim, VideoRotate, and GIF export without trapping WASM",
  { maxRuns: 40 },
  property(
    gen.int({ min: 0, max: 32 }),
    gen.int({ min: 0, max: 32 }),
    gen.int({ min: 1, max: 16 }),
    gen.int({ min: 1, max: 16 }),
    (cx, cy, cw, ch) => {
      // Build two real JPEGs of DIFFERENT dimensions (12x12 and 4x4) using WASM itself!
      const svg12 = `<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"><rect width="12" height="12" fill="#e11d48"/></svg>`;
      const svg4 = `<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4" fill="#2563eb"/></svg>`;
      const j1 = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: utf8ToB64(svg12),
        fileName: "f1.svg",
        ops: [],
        targetFormat: "jpeg",
      });
      const j2 = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: utf8ToB64(svg4),
        fileName: "f2.svg",
        ops: [],
        targetFormat: "jpeg",
      });
      const b1 = Buffer.from(j1.outputBase64, "base64");
      const b2 = Buffer.from(j2.outputBase64, "base64");
      const mjpeg = new Uint8Array(b1.length + b2.length);
      mjpeg.set(b1, 0);
      mjpeg.set(b2, b1.length);

      const res = callWasm<{ outputBytes: number; outputFormat: string }>("export2_process", {
        bytesBase64: bytesToB64(mjpeg),
        fileName: "mixed.mjpeg",
        ops: [
          { op: "video-crop", x: cx, y: cy, width: cw, height: ch },
          { op: "video-rotate", degrees: 90, flip_h: true, flip_v: false },
          { op: "video-trim", start_secs: 0, end_secs: null, duration_secs: 1e15 },
        ],
        targetFormat: "mjpeg",
      });
      expect(res.outputBytes).toBeGreaterThan(0);
      expect(res.outputFormat).toBe("mjpeg");
    },
  ),
);
