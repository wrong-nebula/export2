/**
 * wrong.systems/stack pure-Rust WASM engine adapters for Export²:
 * - Hullyeah (`hullyeah-3d`): 3D mesh repair, Garland-Heckbert QEM decimation, UV pack,
 *   convex collision hulls, 4-view studio clay PNG, and USDA/TSCN/URDF/MJCF export.
 * - Sculta (`sculta-3d`): 3D CAD export to analytic STEP, 3MF, and dimensioned SVG blueprints.
 * - Clipen (`clipen_wasm.wasm`): 2D NURBS/Bezier PNG tracing, native `.ai` import/export,
 *   vector auto-repair, Prepress PDF, CAD DXF, and 4x4 SSAA PNG rendering.
 */
import { loadHullyeah, type ExportFormat as HullyeahExportFormat, type HullyeahEngine } from "hullyeah-3d";
import { loadSculta, type ScultaEngine, type ScultaExportFormat } from "sculta-3d";

const enc = new TextEncoder();
const dec = new TextDecoder();

export function base64ToUint8Array(b64: string): Uint8Array {
  const bin = atob(b64.trim());
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

export function uint8ArrayToBase64(bytes: Uint8Array): string {
  let bin = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    bin += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(bin);
}

// ---------- Hullyeah WASM (hullyeah-3d) ----------

let hullyeahPromise: Promise<HullyeahEngine> | null = null;

async function getHullyeahEngine(): Promise<HullyeahEngine> {
  if (!hullyeahPromise) {
    hullyeahPromise = (async () => {
      const res = await fetch("/wasm/hullyeah.wasm");
      if (!res.ok) throw new Error(`Failed to fetch hullyeah.wasm (${res.status})`);
      return loadHullyeah(await res.arrayBuffer());
    })().catch((err) => {
      hullyeahPromise = null;
      throw err;
    });
  }
  return hullyeahPromise;
}

export interface HullyeahConditionOptions {
  repair?: boolean;
  decimateRatio?: number | null;
  uvPack?: boolean;
  convexHulls?: boolean;
  centerGround?: boolean;
}

export interface HullyeahResult {
  bytes: Uint8Array;
  previewPngBytes: Uint8Array | null;
  diagnostics: string;
}

export async function runHullyeahOn3d(
  inputBytes: Uint8Array,
  sourceExt: "glb" | "obj" | "stl",
  targetFormat: HullyeahExportFormat,
  opts: HullyeahConditionOptions,
): Promise<HullyeahResult> {
  const engine = await getHullyeahEngine();
  const session = engine.createSession();
  try {
    const loaded = session.loadMesh("asset", sourceExt, inputBytes);
    if (!loaded.ok) {
      throw new Error(`Hullyeah load failed: ${loaded.text}`);
    }
    const stages: string[] = ["asset"];
    if (opts.repair) {
      stages.push("weld(eps=1e-4)", "fix_normals()");
    }
    if (opts.centerGround) {
      stages.push("normalize(height=1.0, center=true, ground=true)");
    }
    if (opts.decimateRatio && opts.decimateRatio < 0.99) {
      const targetTris = Math.max(12, Math.round(256 * opts.decimateRatio));
      stages.push(`decimate(tris=${targetTris})`);
    }
    if (opts.uvPack) {
      stages.push("uv_pack(angle=45, margin=0.01)");
    }
    if (opts.convexHulls) {
      stages.push("decompose(max_hulls=6, concavity=0.05)");
    }
    let diagnostics = loaded.text;
    if (stages.length > 1) {
      const evalRes = session.eval(`asset = ${stages.join(" | ")}`, { strict: false });
      diagnostics = evalRes.text;
    }
    const bytes = session.exportBytes(targetFormat, { includeHulls: Boolean(opts.convexHulls) });
    let previewPngBytes: Uint8Array | null = null;
    if (targetFormat === "png" || targetFormat === "zebra_png" || targetFormat === "normal_png" || targetFormat === "ao_png" || targetFormat === "orm_png") {
      previewPngBytes = bytes;
    } else {
      try {
        previewPngBytes = session.exportBytes("png", { includeHulls: Boolean(opts.convexHulls) });
      } catch {
        previewPngBytes = null;
      }
    }
    return { bytes, previewPngBytes, diagnostics };
  } finally {
    session.free();
  }
}

// ---------- Sculta WASM (sculta-3d) ----------

let scultaPromise: Promise<ScultaEngine> | null = null;

async function getScultaEngine(): Promise<ScultaEngine> {
  if (!scultaPromise) {
    scultaPromise = (async () => {
      const res = await fetch("/wasm/sculta.wasm");
      if (!res.ok) throw new Error(`Failed to fetch sculta.wasm (${res.status})`);
      return loadSculta(await res.arrayBuffer());
    })().catch((err) => {
      scultaPromise = null;
      throw err;
    });
  }
  return scultaPromise;
}

export async function runScultaExport3d(
  inputBytes: Uint8Array,
  fileName: string,
  targetFormat: ScultaExportFormat,
): Promise<{ bytes: Uint8Array; previewPngBytes: Uint8Array | null }> {
  const engine = await getScultaEngine();
  const session = engine.createSession();
  try {
    const safeName = fileName.replace(/[^a-zA-Z0-9._-]/g, "_") || "mesh.glb";
    session.insertAsset(safeName, inputBytes);
    session.eval(`part = load("${safeName}")`, { strict: false });
    const bytes = session.exportBytes(targetFormat, { part: "part", size: 512 });
    let previewPngBytes: Uint8Array | null = null;
    if (targetFormat === "png") {
      previewPngBytes = bytes;
    } else {
      try {
        previewPngBytes = session.exportBytes("png", { part: "part", size: 384 });
      } catch {
        previewPngBytes = null;
      }
    }
    return { bytes, previewPngBytes };
  } finally {
    session.free();
  }
}

// ---------- Clipen WASM (wrong.systems/wasm/clipen_wasm.wasm) ----------

interface ClipenWasmExports extends WebAssembly.Exports {
  memory: WebAssembly.Memory;
  clipen_alloc(len: number): number;
  clipen_dealloc(ptr: number, len: number): void;
  clipen_import_svg(ptr: number, len: number): number;
  clipen_import_ai(ptr: number, len: number): number;
  clipen_trace_png(ptr: number, len: number, maxColors: number, detail: number): number;
  clipen_repair(): number;
  clipen_export(formatId: number, size: number, flags: number): number;
  clipen_out_ptr(): number;
  clipen_out_len(): number;
  clipen_reset(): void;
}

const CLIPEN_FORMAT_IDS: Record<string, number> = {
  svg: 0,
  svg_css: 1,
  pdf: 2,
  dxf: 3,
  forma: 5,
  png: 7,
  ai: 9,
};

let clipenPromise: Promise<ClipenWasmExports> | null = null;

async function getClipenEngine(): Promise<ClipenWasmExports> {
  if (!clipenPromise) {
    clipenPromise = (async () => {
      const res = await fetch("/wasm/clipen_wasm.wasm");
      if (!res.ok) throw new Error(`Failed to fetch clipen_wasm.wasm (${res.status})`);
      const { instance } = await WebAssembly.instantiate(await res.arrayBuffer(), {});
      return instance.exports as ClipenWasmExports;
    })().catch((err) => {
      clipenPromise = null;
      throw err;
    });
  }
  return clipenPromise;
}

function clipenWithBytes<T>(
  ex: ClipenWasmExports,
  bytes: Uint8Array,
  fn: (ptr: number, len: number) => T,
): T {
  const ptr = ex.clipen_alloc(bytes.length);
  try {
    new Uint8Array(ex.memory.buffer, ptr, bytes.length).set(bytes);
    return fn(ptr, bytes.length);
  } finally {
    ex.clipen_dealloc(ptr, bytes.length);
  }
}

function clipenReadOut(ex: ClipenWasmExports): Uint8Array {
  return new Uint8Array(ex.memory.buffer, ex.clipen_out_ptr(), ex.clipen_out_len()).slice();
}

export async function runClipenConvert(params: {
  sourceKind: "svg" | "ai" | "png";
  bytes: Uint8Array;
  targetFormat: "svg" | "ai" | "pdf" | "dxf" | "png" | "forma";
  repair?: boolean;
  traceColors?: number;
}): Promise<{ bytes: Uint8Array; previewSvg: string | null; diagnostics: string }> {
  const ex = await getClipenEngine();
  ex.clipen_reset();

  const impRc = clipenWithBytes(ex, params.bytes, (ptr, len) => {
    if (params.sourceKind === "ai") return ex.clipen_import_ai(ptr, len);
    if (params.sourceKind === "png") {
      return ex.clipen_trace_png(ptr, len, params.traceColors ?? 8, 1);
    }
    return ex.clipen_import_svg(ptr, len);
  });
  const diagnostics = dec.decode(clipenReadOut(ex));
  if (impRc !== 0) {
    throw new Error(`Clipen import failed: ${diagnostics}`);
  }
  if (params.repair) {
    ex.clipen_repair();
  }
  const fmtId = CLIPEN_FORMAT_IDS[params.targetFormat] ?? 0;
  const expRc = ex.clipen_export(fmtId, params.targetFormat === "png" ? 512 : 0, 0);
  const out = clipenReadOut(ex);
  if (expRc !== 0) {
    throw new Error(`Clipen export ${params.targetFormat} failed: ${dec.decode(out)}`);
  }

  let previewSvg: string | null = null;
  if (params.targetFormat === "svg") {
    previewSvg = dec.decode(out);
  } else if (params.targetFormat === "ai" || params.targetFormat === "pdf" || params.targetFormat === "dxf") {
    const svgRc = ex.clipen_export(CLIPEN_FORMAT_IDS.svg, 0, 0);
    if (svgRc === 0) {
      previewSvg = dec.decode(clipenReadOut(ex));
    }
  }
  return { bytes: out, previewSvg, diagnostics };
}

export function encodeUtf8(s: string): Uint8Array {
  return enc.encode(s);
}

/**
 * Cross-engine chain: 2D (SVG / AI / traced PNG) -> Clipen `.forma` 2D extrude profile ->
 * Sculta watertight 3D mesh (`.glb`, `.step`, `.3mf`) + isometric studio PNG render!
 */
export async function runClipenToSculta3d(params: {
  sourceKind: "svg" | "ai" | "png";
  bytes: Uint8Array;
  targetFormat: "glb" | "step" | "3mf";
  traceColors?: number;
}): Promise<{
  bytes: Uint8Array;
  previewPngBytes: Uint8Array;
  partsCount: number;
  formaScript: string;
}> {
  const clip = await runClipenConvert({
    sourceKind: params.sourceKind,
    bytes: params.bytes,
    targetFormat: "forma",
    repair: true,
    traceColors: params.traceColors ?? 6,
  });
  const formaScript = dec.decode(clip.bytes);
  const engine = await getScultaEngine();
  const session = engine.createSession();
  try {
    const obs = session.eval(formaScript, { strict: false });
    const partsCount = Object.keys(obs.parts ?? {}).length;
    const outBytes = session.exportSceneBytes(params.targetFormat);
    const previewPngBytes = session.exportScenePngBytes(440, "iso");
    return { bytes: outBytes, previewPngBytes, partsCount, formaScript };
  } finally {
    session.free();
  }
}

/**
 * Cross-engine chain: 3D (`.glb` / `.obj` / `.stl`) -> Sculta multi-view studio PNG frames
 * (`front`, `iso`, `right`, `back`, `left`, `top`) ready to assemble into a looping Turntable GIF!
 */
export async function renderScultaTurntableFrames(
  inputBytes: Uint8Array,
  fileName: string,
): Promise<{ name: string; bytesBase64: string }[]> {
  const engine = await getScultaEngine();
  const session = engine.createSession();
  try {
    const safeName = fileName.replace(/[^a-zA-Z0-9._-]/g, "_") || "mesh.glb";
    session.insertAsset(safeName, inputBytes);
    session.eval(`part = load("${safeName}")`, { strict: false });
    const views = ["front", "iso", "right", "back", "left"] as const;
    const frames: { name: string; bytesBase64: string }[] = [];
    for (const v of views) {
      const png = session.exportViewPngBytes({
        part: "part",
        size: 320,
        view: v,
        labels: false,
      });
      frames.push({
        name: `frame-${v}.png`,
        bytesBase64: uint8ArrayToBase64(png),
      });
    }
    return frames;
  } finally {
    session.free();
  }
}
