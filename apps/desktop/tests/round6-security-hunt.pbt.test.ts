import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { utf8ToB64 } from "./wasmHarness";

const wasmPath = fileURLToPath(new URL("../public/wasm/export2_wasm.wasm", import.meta.url));
const wasmMod = new WebAssembly.Module(readFileSync(wasmPath));
const enc = new TextEncoder();
const dec = new TextDecoder();

function callFreshWasm(fnName: "export2_inspect" | "export2_process", payload: unknown): {
  isErr: boolean;
  data: Record<string, unknown>;
} {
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

// HUNT 26: Out-of-bounds 3D face indices in OBJ, PLY, and OFF must NEVER panic when exporting to HPGL, GeoJSON, or any 3D target!
propTest(
  "out-of-bounds face indices in OBJ, PLY, and OFF never panic WASM when exporting to HPGL, GeoJSON, STL, or GLB",
  { maxRuns: 60 },
  property(
    gen.constantFrom(
      { name: "oob.obj", text: "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 999 1 2\nf 1 2 3\n" },
      { name: "oob.ply", text: "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 99 100 101\n" },
      { name: "oob.off", text: "OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 500 501 502\n" },
    ),
    gen.constantFrom("hpgl", "geojson", "obj", "stl", "ply", "off", "glb", "gltf", "dae", "x3d", "wrl", "gcode", "scad", "mjcf", "fbx"),
    (mesh, target, cx) => {
      cx.collect(`${mesh.name}->${target}`);
      try {
        callFreshWasm("export2_process", {
          bytesBase64: utf8ToB64(mesh.text),
          fileName: mesh.name,
          ops: [],
          targetFormat: target,
        });
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
    },
  ),
);

// HUNT 27: 102-byte SVG / Lottie decompression bombs (20000x20000) must clamp safely (<= 16 MP) without allocating gigabytes!
propTest(
  "huge SVG and Lottie canvas dimensions clamp safely without multi-gigabyte Pixmap bombs",
  { maxRuns: 12, slowCaseMs: 10000 },
  property(
    gen.constantFrom(
      { name: "bomb.svg", text: `<svg xmlns="http://www.w3.org/2000/svg" width="20000" height="20000"><rect width="10" height="10" fill="#e11d48"/></svg>` },
      { name: "bomb-vb.svg", text: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20000 20000"><rect width="10" height="10" fill="#e11d48"/></svg>` },
      { name: "bomb.json", text: JSON.stringify({ v: "5.7.0", fr: 60, ip: 0, op: 60, w: 20000, h: 20000, layers: [{ nm: "L1", ty: 4 }] }) },
    ),
    (bomb, cx) => {
      cx.collect(bomb.name);
      const t0 = performance.now();
      const res = callFreshWasm("export2_process", {
        bytesBase64: utf8ToB64(bomb.text),
        fileName: bomb.name,
        ops: [],
        targetFormat: "qoi",
      });
      const dt = performance.now() - t0;
      expect(dt).toBeLessThan(3000);
      if (!res.isErr) {
        const after = res.data.after as { width?: number; height?: number };
        expect((after.width ?? 0) * (after.height ?? 0)).toBeLessThanOrEqual(16_777_216);
      }
    },
  ),
);
