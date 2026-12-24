import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { bytesToB64, utf8ToB64 } from "./wasmHarness";

const wasmPath = fileURLToPath(new URL("../public/wasm/export2_wasm.wasm", import.meta.url));
const wasmMod = new WebAssembly.Module(readFileSync(wasmPath));
const enc = new TextEncoder();
const dec = new TextDecoder();

function callFreshWasm(
  fnName:
    | "export2_inspect"
    | "export2_process"
    | "export2_explode"
    | "export2_atlas"
    | "export2_contact_sheet"
    | "export2_gif"
    | "export2_apng",
  payload: unknown,
): { isErr: boolean; data: Record<string, unknown> } {
  const inst = new WebAssembly.Instance(wasmMod, {});
  const ex = inst.exports as Record<string, (...args: number[]) => number> & {
    memory: WebAssembly.Memory;
  };
  const input = enc.encode(JSON.stringify(payload));
  const ptr = ex.export2_alloc(input.length);
  new Uint8Array(ex.memory.buffer, ptr, input.length).set(input);
  ex[fnName](ptr, input.length);
  const rPtr = ex.export2_result_ptr();
  const rLen = ex.export2_result_len();
  const isErr = ex.export2_result_is_err() !== 0;
  const out = new Uint8Array(ex.memory.buffer, rPtr, rLen).slice();
  return { isErr, data: JSON.parse(dec.decode(out)) as Record<string, unknown> };
}

function buildPsd(w: number, h: number, channels: number, depth: number): Uint8Array {
  const b = new Uint8Array(64);
  const v = new DataView(b.buffer);
  b.set(enc.encode("8BPS"), 0);
  v.setUint16(4, 1, false); // version
  v.setUint16(12, channels & 0xffff, false);
  v.setUint32(14, h >>> 0, false);
  v.setUint32(18, w >>> 0, false);
  v.setUint16(22, depth & 0xffff, false);
  v.setUint16(24, 3, false); // RGB
  return b;
}

function buildBadGlb(jsonObj: unknown, binBytes: Uint8Array): Uint8Array {
  const jsonRaw = enc.encode(JSON.stringify(jsonObj));
  const jsonPad = (4 - (jsonRaw.length % 4)) % 4;
  const binPad = (4 - (binBytes.length % 4)) % 4;
  const total = 12 + 8 + jsonRaw.length + jsonPad + 8 + binBytes.length + binPad;
  const out = new Uint8Array(total);
  const v = new DataView(out.buffer);
  out.set(enc.encode("glTF"), 0);
  v.setUint32(4, 2, true);
  v.setUint32(8, total, true);
  v.setUint32(12, jsonRaw.length + jsonPad, true);
  v.setUint32(16, 0x4e4f534a, true);
  out.set(jsonRaw, 20);
  for (let i = 0; i < jsonPad; i++) out[20 + jsonRaw.length + i] = 0x20;
  const binOff = 20 + jsonRaw.length + jsonPad;
  v.setUint32(binOff, binBytes.length + binPad, true);
  v.setUint32(binOff + 4, 0x004e4942, true);
  out.set(binBytes, binOff + 8);
  return out;
}

function buildBadWoff(numTables: number, off: number, compLen: number, origLen: number): Uint8Array {
  const b = new Uint8Array(44 + 20);
  const v = new DataView(b.buffer);
  b.set(enc.encode("wOFF"), 0);
  v.setUint32(4, 0x00010000, false);
  v.setUint32(8, b.length, false);
  v.setUint16(12, numTables & 0xffff, false);
  b.set(enc.encode("head"), 44);
  v.setUint32(48, off >>> 0, false);
  v.setUint32(52, compLen >>> 0, false);
  v.setUint32(56, origLen >>> 0, false);
  return b;
}

const TINY_PNG_B64 = String(
  callFreshWasm("export2_process", {
    bytesBase64: utf8ToB64(`<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#e11d48"/></svg>`),
    fileName: "t.svg",
    ops: [],
    targetFormat: "png",
  }).data.outputBase64,
);

// HUNT 23: Adversarial SVG, Lottie, PSD, GLB, WOFF, CUBE 3D LUT, GPL, ACO inputs must NEVER trap WASM, OOM, or emit NaN!
const ADVERSARIAL_CONTAINERS: { name: string; bytes: Uint8Array; targets: string[] }[] = [
  // Cube 3D LUT edge cases
  { name: "size0.cube", bytes: enc.encode("LUT_3D_SIZE 0\n0 0 0\n"), targets: ["png", "svg", "gpl"] },
  { name: "size1.cube", bytes: enc.encode("LUT_3D_SIZE 1\n0.5 0.5 0.5\n"), targets: ["png", "svg", "gpl"] },
  { name: "oom.cube", bytes: enc.encode("LUT_3D_SIZE 999999\n0 0 0\n"), targets: ["png", "svg"] },
  { name: "nan.cube", bytes: enc.encode("LUT_3D_SIZE 2\nNaN Inf -Inf\n0 0 0\n0 0 0\n0 0 0\n0 0 0\n0 0 0\n0 0 0\n0 0 0\n"), targets: ["png", "gpl"] },
  // Empty / extreme GPL & ACO palettes
  { name: "empty.gpl", bytes: enc.encode("GIMP Palette\nName: Empty\n#\n"), targets: ["png", "svg", "ase", "aco", "tokens"] },
  { name: "wild.gpl", bytes: enc.encode("GIMP Palette\nName: Wild\n#\n-50 999 300 Bad\n"), targets: ["png", "ase", "aco"] },
  // Adversarial SVGs
  { name: "zero.svg", bytes: enc.encode(`<svg xmlns="http://www.w3.org/2000/svg" width="0" height="0" viewBox="0 0 0 0"></svg>`), targets: ["png", "smil", "tsx", "gcode", "hpgl", "geojson"] },
  { name: "huge.svg", bytes: enc.encode(`<svg xmlns="http://www.w3.org/2000/svg" width="999999" height="999999"><rect width="10" height="10" fill="#f00"/></svg>`), targets: ["png", "webp", "tsx"] },
  { name: "neg.svg", bytes: enc.encode(`<svg xmlns="http://www.w3.org/2000/svg" width="-10" height="-20" viewBox="0 0 -10 -20"><path d="M NaN Inf L 1e39 -1e39 Z" fill="#f00"/></svg>`), targets: ["png", "gcode", "hpgl", "geojson", "swiftui", "vectordrawable"] },
  { name: "empty.svg", bytes: enc.encode(`<svg xmlns="http://www.w3.org/2000/svg"/>`), targets: ["png", "smil", "tsx", "vue", "svelte", "gcode"] },
  // Adversarial Lotties
  { name: "zero.json", bytes: enc.encode(JSON.stringify({ v: "5.7.0", fr: 0, ip: 100, op: 10, w: 0, h: 0, layers: [] })), targets: ["png", "smil", "html", "pdf", "dotlottie"] },
  { name: "huge.json", bytes: enc.encode(JSON.stringify({ v: "5.7.0", fr: 60, ip: 0, op: 60, w: 999999, h: 999999, layers: [{ nm: "L1", ty: 4 }] })), targets: ["png", "smil", "lottie"] },
  // Adversarial PSDs
  { name: "oom.psd", bytes: buildPsd(30000, 30000, 4, 8), targets: ["png"] },
  { name: "zero.psd", bytes: buildPsd(0, 0, 0, 0), targets: ["png"] },
  // Adversarial GLBs
  {
    name: "oob.glb",
    bytes: buildBadGlb(
      {
        asset: { version: "2.0" },
        buffers: [{ byteLength: 16 }],
        bufferViews: [{ buffer: 0, byteOffset: 0xfffffff0, byteLength: 100 }],
        accessors: [{ bufferView: 0, componentType: 5126, count: 99999999, type: "VEC3" }],
        meshes: [{ primitives: [{ attributes: { POSITION: 0 } }] }],
        nodes: [{ mesh: 0 }],
        scenes: [{ nodes: [0] }],
      },
      new Uint8Array(16),
    ),
    targets: ["obj", "stl", "ply", "png", "glb"],
  },
  {
    name: "empty.glb",
    bytes: buildBadGlb({ asset: { version: "2.0" }, scenes: [{}] }, new Uint8Array(4)),
    targets: ["obj", "stl", "ply", "hpgl", "geojson", "png"],
  },
  // Adversarial WOFF
  { name: "oob.woff", bytes: buildBadWoff(1, 0xfffffff0, 0xffffffff, 0xffffffff), targets: ["svg", "png"] },
  { name: "many.woff", bytes: buildBadWoff(65535, 64, 4, 4), targets: ["svg"] },
];

propTest(
  "adversarial LUT, palette, SVG, Lottie, PSD, GLB, and WOFF inputs never trap WASM or return non-finite metadata",
  { maxRuns: 100, slowCaseMs: 10000 },
  property(
    gen.int({ min: 0, max: ADVERSARIAL_CONTAINERS.length - 1 }),
    gen.int({ min: 0, max: 10 }),
    (idx, tPick, cx) => {
      const c = ADVERSARIAL_CONTAINERS[idx];
      const target = c.targets[tPick % c.targets.length];
      cx.collect(`${c.name}->${target}`);
      const b64 = bytesToB64(c.bytes);

      try {
        const insp = callFreshWasm("export2_inspect", { bytesBase64: b64, fileName: c.name });
        if (!insp.isErr) {
          const info = insp.data.inspection as { animation?: { duration_secs?: number | null } | null };
          const dur = info?.animation?.duration_secs;
          if (dur != null) expect(Number.isFinite(dur)).toBe(true);
        }
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }

      try {
        callFreshWasm("export2_process", {
          bytesBase64: b64,
          fileName: c.name,
          ops: [{ op: "optimize" }],
          targetFormat: target,
        });
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }

      try {
        callFreshWasm("export2_explode", { bytesBase64: b64, fileName: c.name });
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
    },
  ),
);

// HUNT 24: Extreme Combinator OOM / Zero / Empty parameters (`export2_atlas`, `export2_contact_sheet`, `export2_gif`, `export2_apng`)
propTest(
  "combinators reject or safely clamp empty items and huge OOM dimensions without trapping WASM",
  { maxRuns: 50 },
  property(
    gen.constantFrom(
      { fn: "export2_atlas" as const, payload: { items: [], padding: 4, maxWidth: 256 } },
      { fn: "export2_atlas" as const, payload: { items: [{ name: "a.png", bytesBase64: TINY_PNG_B64 }], padding: 100000, maxWidth: 100000 } },
      { fn: "export2_contact_sheet" as const, payload: { items: [], columns: 3, cellSize: 64, gap: 4, background: "#fff" } },
      { fn: "export2_contact_sheet" as const, payload: { items: [{ name: "a.png", bytesBase64: TINY_PNG_B64 }], columns: 100000, cellSize: 100000, gap: 100000, background: "#fff" } },
      { fn: "export2_gif" as const, payload: { items: [], fps: 10 } },
      { fn: "export2_gif" as const, payload: { items: [{ name: "a.png", bytesBase64: TINY_PNG_B64 }], fps: 0 } },
      { fn: "export2_gif" as const, payload: { items: [{ name: "a.png", bytesBase64: TINY_PNG_B64 }], fps: 100000 } },
      { fn: "export2_apng" as const, payload: { items: [], fps: 10 } },
      { fn: "export2_apng" as const, payload: { items: [{ name: "a.png", bytesBase64: TINY_PNG_B64 }], fps: 0 } },
      {
        fn: "export2_process" as const,
        payload: {
          bytesBase64: TINY_PNG_B64,
          fileName: "a.png",
          ops: [{ op: "pad", width: 999999, height: 16, margin: 0 }],
          targetFormat: "qoi",
        },
      },
      {
        fn: "export2_process" as const,
        payload: {
          bytesBase64: TINY_PNG_B64,
          fileName: "a.png",
          ops: [{ op: "resize", width: 999999, height: 16, mode: "exact" }],
          targetFormat: "qoi",
        },
      },
    ),
    (tc, cx) => {
      cx.collect(tc.fn);
      try {
        callFreshWasm(tc.fn, tc.payload);
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
    },
  ),
);

// HUNT 25: Passing custom adversarial `cube_data` directly into `lut-3d` op on a real PNG!
propTest(
  "adversarial cube_data strings passed to lut-3d op never panic or trap WASM",
  { maxRuns: 40 },
  property(
    gen.constantFrom(
      "LUT_3D_SIZE 0\n",
      "LUT_3D_SIZE 1\n0.5 0.5 0.5\n",
      "LUT_3D_SIZE 999999\n0 0 0\n",
      "LUT_3D_SIZE 2\nNaN Inf -Inf\n0 0 0\n0 0 0\n0 0 0\n0 0 0\n0 0 0\n0 0 0\n0 0 0\n",
      "LUT_3D_SIZE -5\n",
      "",
    ),
    (cubeData, cx) => {
      cx.collect(cubeData.split("\n")[0] || "empty");
      try {
        callFreshWasm("export2_process", {
          bytesBase64: TINY_PNG_B64,
          fileName: "a.png",
          ops: [{ op: "lut-3d", preset: "custom", cube_data: cubeData, intensity: 1.0 }],
          targetFormat: "png",
        });
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
    },
  ),
);
