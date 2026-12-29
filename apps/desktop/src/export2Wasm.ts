import type {
  AssetDiff,
  AssetInspection,
  AssetPolicy,
  AtlasManifest,
  AuditReport,
  BundleZipResult,
  CompiledIntent,
  ExplodeZipResult,
  Format,
  Operation,
} from "./types";

interface Export2WasmExports extends WebAssembly.Exports {
  memory: WebAssembly.Memory;
  export2_alloc(len: number): number;
  export2_dealloc(ptr: number, len: number): void;
  export2_result_ptr(): number;
  export2_result_len(): number;
  export2_result_is_err(): number;
  export2_out_bytes_ptr(): number;
  export2_out_bytes_len(): number;
  export2_inspect(ptr: number, len: number): void;
  export2_process(ptr: number, len: number): void;
  export2_diff(ptr: number, len: number): void;
  export2_inspect_bin(metaPtr: number, metaLen: number, dataPtr: number, dataLen: number): void;
  export2_process_bin(metaPtr: number, metaLen: number, dataPtr: number, dataLen: number): void;
  export2_diff_bin(
    metaPtr: number,
    metaLen: number,
    beforePtr: number,
    beforeLen: number,
    afterPtr: number,
    afterLen: number,
  ): void;
  export2_atlas(ptr: number, len: number): void;
  export2_contact_sheet(ptr: number, len: number): void;
  export2_gif(ptr: number, len: number): void;
  export2_apng(ptr: number, len: number): void;
  export2_check(ptr: number, len: number): void;
  export2_bundle_zip(ptr: number, len: number): void;
  export2_compile_nl(ptr: number, len: number): void;
  export2_explode(ptr: number, len: number): void;
  export2_doc_merge(ptr: number, len: number): void;
  export2_data_merge(ptr: number, len: number): void;
  export2_loc_merge(ptr: number, len: number): void;
  export2_geo_merge(ptr: number, len: number): void;
  export2_bio_merge(ptr: number, len: number): void;
  export2_cad_merge(ptr: number, len: number): void;
  export2_music_merge(ptr: number, len: number): void;
  export2_archive_merge(ptr: number, len: number): void;
  export2_web_merge(ptr: number, len: number): void;
  export2_log_merge(ptr: number, len: number): void;
  export2_sec_merge(ptr: number, len: number): void;
  export2_net_merge(ptr: number, len: number): void;
  export2_devops_merge(ptr: number, len: number): void;
  export2_fin_merge(ptr: number, len: number): void;
  export2_acad_merge(ptr: number, len: number): void;
  export2_ml_merge(ptr: number, len: number): void;
  export2_med_merge(ptr: number, len: number): void;
  export2_game_merge(ptr: number, len: number): void;
  export2_telemetry_merge(ptr: number, len: number): void;
}

type JsonFnName =
  | "export2_inspect"
  | "export2_process"
  | "export2_diff"
  | "export2_atlas"
  | "export2_contact_sheet"
  | "export2_gif"
  | "export2_apng"
  | "export2_check"
  | "export2_bundle_zip"
  | "export2_compile_nl"
  | "export2_explode"
  | "export2_doc_merge"
  | "export2_data_merge"
  | "export2_loc_merge"
  | "export2_geo_merge"
  | "export2_bio_merge"
  | "export2_cad_merge"
  | "export2_music_merge"
  | "export2_archive_merge"
  | "export2_web_merge"
  | "export2_log_merge"
  | "export2_sec_merge"
  | "export2_net_merge"
  | "export2_devops_merge"
  | "export2_fin_merge"
  | "export2_acad_merge"
  | "export2_ml_merge"
  | "export2_med_merge"
  | "export2_game_merge"
  | "export2_telemetry_merge";

interface WorkerResponse {
  id: number;
  ok: boolean;
  data?: unknown;
  outBytes?: Uint8Array;
  error?: string;
}

const enc = new TextEncoder();
const dec = new TextDecoder();

let workerInstance: Worker | null = null;
let workerFailed = false;
let nextRequestId = 1;
const pendingWorker = new Map<
  number,
  {
    resolve: (res: { data: unknown; outBytes?: Uint8Array }) => void;
    reject: (err: Error) => void;
  }
>();

let enginePromise: Promise<Export2WasmExports> | null = null;

function getWasmWorker(): Worker | null {
  if (workerFailed || typeof Worker === "undefined") {
    return null;
  }
  if (!workerInstance) {
    try {
      const worker = new Worker(new URL("./wasm.worker.ts", import.meta.url), {
        type: "module",
      });
      worker.onmessage = (event: MessageEvent<WorkerResponse>) => {
        const msg = event.data;
        const entry = pendingWorker.get(msg.id);
        if (!entry) return;
        pendingWorker.delete(msg.id);
        if (msg.ok) {
          entry.resolve({ data: msg.data, outBytes: msg.outBytes });
        } else {
          entry.reject(new Error(msg.error || "export2-wasm worker error"));
        }
      };
      worker.onerror = () => {
        workerFailed = true;
        workerInstance = null;
        for (const [, entry] of pendingWorker) {
          entry.reject(new Error("export2-wasm worker crashed"));
        }
        pendingWorker.clear();
      };
      workerInstance = worker;
    } catch {
      workerFailed = true;
      return null;
    }
  }
  return workerInstance;
}

function callWorker(
  message: Record<string, unknown>,
  transfer: Transferable[] = [],
): Promise<{ data: unknown; outBytes?: Uint8Array }> {
  const worker = getWasmWorker();
  if (!worker) {
    return Promise.reject(new Error("worker-unavailable"));
  }
  const id = nextRequestId++;
  return new Promise((resolve, reject) => {
    pendingWorker.set(id, { resolve, reject });
    worker.postMessage({ ...message, id }, transfer);
  });
}

async function getExport2Wasm(): Promise<Export2WasmExports> {
  if (!enginePromise) {
    enginePromise = (async () => {
      const res = await fetch("/wasm/export2_wasm.wasm");
      if (!res.ok) {
        throw new Error(`Failed to fetch export2_wasm.wasm (${res.status})`);
      }
      if (typeof WebAssembly.instantiateStreaming === "function") {
        try {
          const { instance } = await WebAssembly.instantiateStreaming(res.clone(), {});
          return instance.exports as Export2WasmExports;
        } catch {
          // Fall back to ArrayBuffer instantiate if server MIME type is not application/wasm
        }
      }
      const bytes = await res.arrayBuffer();
      const { instance } = await WebAssembly.instantiate(bytes, {});
      return instance.exports as Export2WasmExports;
    })().catch((err) => {
      enginePromise = null;
      throw err;
    });
  }
  return enginePromise;
}

function base64ToBytes(b64: string): Uint8Array {
  const clean = b64.includes(",") ? b64.split(",")[1] : b64;
  const bin = atob(clean.trim());
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

function readMainResultJson<T>(ex: Export2WasmExports, label: string): T {
  const rPtr = ex.export2_result_ptr();
  const rLen = ex.export2_result_len();
  const isErr = ex.export2_result_is_err() !== 0;
  const outBytes = new Uint8Array(ex.memory.buffer, rPtr, rLen).slice();
  const parsed = JSON.parse(dec.decode(outBytes)) as T & { error?: string };
  if (isErr || parsed?.error) {
    throw new Error(parsed?.error || `export2-wasm ${label} failed`);
  }
  return parsed;
}

function readMainOutBytes(ex: Export2WasmExports): Uint8Array {
  const oPtr = ex.export2_out_bytes_ptr();
  const oLen = ex.export2_out_bytes_len();
  return oLen > 0 ? new Uint8Array(ex.memory.buffer, oPtr, oLen).slice() : new Uint8Array(0);
}

async function callWasmJson<T>(fnName: JsonFnName, payload: unknown): Promise<T> {
  if (getWasmWorker()) {
    const res = await callWorker({ kind: "json", fnName, payload });
    return res.data as T;
  }
  const ex = await getExport2Wasm();
  const input = enc.encode(JSON.stringify(payload));
  const ptr = ex.export2_alloc(input.length);
  try {
    new Uint8Array(ex.memory.buffer, ptr, input.length).set(input);
    ex[fnName](ptr, input.length);
  } finally {
    ex.export2_dealloc(ptr, input.length);
  }
  return readMainResultJson<T>(ex, fnName);
}

async function callWasmBin<T>(
  kind: "inspect_bin" | "process_bin",
  meta: unknown,
  rawBytes: Uint8Array,
): Promise<{ meta: T; outBytes: Uint8Array }> {
  if (getWasmWorker()) {
    const copy = rawBytes.slice();
    const res = await callWorker({ kind, meta, bytes: copy }, [copy.buffer]);
    return { meta: res.data as T, outBytes: res.outBytes ?? new Uint8Array(0) };
  }
  const ex = await getExport2Wasm();
  const metaBytes = enc.encode(JSON.stringify(meta));
  const mPtr = ex.export2_alloc(metaBytes.length);
  const dPtr = ex.export2_alloc(rawBytes.length);
  try {
    if (metaBytes.length > 0) {
      new Uint8Array(ex.memory.buffer, mPtr, metaBytes.length).set(metaBytes);
    }
    if (rawBytes.length > 0) {
      new Uint8Array(ex.memory.buffer, dPtr, rawBytes.length).set(rawBytes);
    }
    if (kind === "inspect_bin") {
      ex.export2_inspect_bin(mPtr, metaBytes.length, dPtr, rawBytes.length);
    } else {
      ex.export2_process_bin(mPtr, metaBytes.length, dPtr, rawBytes.length);
    }
  } finally {
    ex.export2_dealloc(dPtr, rawBytes.length);
    ex.export2_dealloc(mPtr, metaBytes.length);
  }
  return {
    meta: readMainResultJson<T>(ex, kind),
    outBytes: readMainOutBytes(ex),
  };
}

async function callWasmDiffBin<T>(
  meta: unknown,
  before: Uint8Array,
  after: Uint8Array,
): Promise<{ meta: T; outBytes: Uint8Array }> {
  if (getWasmWorker()) {
    const aCopy = before.slice();
    const bCopy = after.slice();
    const res = await callWorker(
      { kind: "diff_bin", meta, before: aCopy, after: bCopy },
      [aCopy.buffer, bCopy.buffer],
    );
    return { meta: res.data as T, outBytes: res.outBytes ?? new Uint8Array(0) };
  }
  const ex = await getExport2Wasm();
  const metaBytes = enc.encode(JSON.stringify(meta));
  const mPtr = ex.export2_alloc(metaBytes.length);
  const aPtr = ex.export2_alloc(before.length);
  const bPtr = ex.export2_alloc(after.length);
  try {
    if (metaBytes.length > 0) {
      new Uint8Array(ex.memory.buffer, mPtr, metaBytes.length).set(metaBytes);
    }
    if (before.length > 0) {
      new Uint8Array(ex.memory.buffer, aPtr, before.length).set(before);
    }
    if (after.length > 0) {
      new Uint8Array(ex.memory.buffer, bPtr, after.length).set(after);
    }
    ex.export2_diff_bin(mPtr, metaBytes.length, aPtr, before.length, bPtr, after.length);
  } finally {
    ex.export2_dealloc(bPtr, after.length);
    ex.export2_dealloc(aPtr, before.length);
    ex.export2_dealloc(mPtr, metaBytes.length);
  }
  return {
    meta: readMainResultJson<T>(ex, "diff_bin"),
    outBytes: readMainOutBytes(ex),
  };
}

export interface WasmInspectResult {
  inspection: AssetInspection;
  previewPngBase64: string | null;
}

export interface WasmProcessResult {
  sourceFormat: Format;
  outputFormat: Format;
  before: AssetInspection;
  after: AssetInspection;
  outputBase64: string;
  previewPngBase64: string | null;
  inputBytes: number;
  outputBytes: number;
  appliedOps: string[];
}

export interface WasmDiffResult {
  diff: AssetDiff;
  heatmapPngBase64: string | null;
}

export interface WasmAtlasResult {
  imageBase64: string;
  manifest: AtlasManifest;
}

export interface WasmContactSheetResult {
  imageBase64: string;
  format: Format;
  width: number;
  height: number;
}

export interface WasmGifResult {
  gifBase64: string;
  frames: number;
}

export interface WasmApngResult {
  apngBase64: string;
  frames: number;
}

export async function wasmInspectBytes(
  bytes: Uint8Array,
  fileName?: string,
): Promise<{ inspection: AssetInspection; previewPng: Uint8Array | null }> {
  const { meta, outBytes } = await callWasmBin<{
    inspection: AssetInspection;
    hasPreviewPng: boolean;
  }>("inspect_bin", { fileName: fileName ?? null }, bytes);
  return {
    inspection: meta.inspection,
    previewPng: meta.hasPreviewPng && outBytes.length > 0 ? outBytes : null,
  };
}

export async function wasmProcessBytes(params: {
  bytes: Uint8Array;
  fileName?: string;
  ops: Operation[];
  targetFormat?: Format | null;
  quality?: number | null;
}): Promise<Omit<WasmProcessResult, "outputBase64"> & { outputBytesRaw: Uint8Array }> {
  const { meta, outBytes } = await callWasmBin<Omit<WasmProcessResult, "outputBase64">>(
    "process_bin",
    {
      fileName: params.fileName ?? null,
      ops: params.ops,
      targetFormat: params.targetFormat ?? null,
      quality: params.quality ?? null,
    },
    params.bytes,
  );
  return { ...meta, outputBytesRaw: outBytes };
}

export async function wasmDiffBytes(params: {
  before: Uint8Array;
  after: Uint8Array;
  beforeName?: string;
  afterName?: string;
}): Promise<{ diff: AssetDiff; heatmapPng: Uint8Array | null }> {
  const { meta, outBytes } = await callWasmDiffBin<{ diff: AssetDiff; hasHeatmapPng: boolean }>(
    {
      beforeName: params.beforeName ?? null,
      afterName: params.afterName ?? null,
    },
    params.before,
    params.after,
  );
  return {
    diff: meta.diff,
    heatmapPng: meta.hasHeatmapPng && outBytes.length > 0 ? outBytes : null,
  };
}

export async function wasmInspect(
  bytesBase64: string,
  fileName?: string,
): Promise<WasmInspectResult> {
  const res = await wasmInspectBytes(base64ToBytes(bytesBase64), fileName);
  return {
    inspection: res.inspection,
    previewPngBase64: res.previewPng ? bytesToBase64(res.previewPng) : null,
  };
}

export async function wasmProcess(params: {
  bytesBase64: string;
  fileName?: string;
  ops: Operation[];
  targetFormat?: Format | null;
  quality?: number | null;
}): Promise<WasmProcessResult> {
  const res = await wasmProcessBytes({
    bytes: base64ToBytes(params.bytesBase64),
    fileName: params.fileName,
    ops: params.ops,
    targetFormat: params.targetFormat,
    quality: params.quality,
  });
  return {
    sourceFormat: res.sourceFormat,
    outputFormat: res.outputFormat,
    before: res.before,
    after: res.after,
    outputBase64: bytesToBase64(res.outputBytesRaw),
    previewPngBase64: res.previewPngBase64,
    inputBytes: res.inputBytes,
    outputBytes: res.outputBytes,
    appliedOps: res.appliedOps,
  };
}

export async function wasmDiff(params: {
  beforeBase64: string;
  afterBase64: string;
  beforeName?: string;
  afterName?: string;
}): Promise<WasmDiffResult> {
  const res = await wasmDiffBytes({
    before: base64ToBytes(params.beforeBase64),
    after: base64ToBytes(params.afterBase64),
    beforeName: params.beforeName,
    afterName: params.afterName,
  });
  return {
    diff: res.diff,
    heatmapPngBase64: res.heatmapPng ? bytesToBase64(res.heatmapPng) : null,
  };
}

export function wasmPackAtlas(params: {
  items: { name: string; bytesBase64: string }[];
  padding?: number;
  maxWidth?: number;
}): Promise<WasmAtlasResult> {
  return callWasmJson<WasmAtlasResult>("export2_atlas", params);
}

export function wasmContactSheet(params: {
  items: { name: string; bytesBase64: string }[];
  columns?: number;
  cellSize?: number;
  gap?: number;
  background?: string;
  format?: Format;
}): Promise<WasmContactSheetResult> {
  return callWasmJson<WasmContactSheetResult>("export2_contact_sheet", params);
}

export function wasmAssembleGif(params: {
  items: { name: string; bytesBase64: string }[];
  fps?: number;
}): Promise<WasmGifResult> {
  return callWasmJson<WasmGifResult>("export2_gif", params);
}

export function wasmAssembleApng(params: {
  items: { name: string; bytesBase64: string }[];
  fps?: number;
}): Promise<WasmApngResult> {
  return callWasmJson<WasmApngResult>("export2_apng", params);
}

export function wasmExplodeAsset(
  bytesBase64: string,
  fileName?: string,
): Promise<ExplodeZipResult> {
  return callWasmJson<ExplodeZipResult>("export2_explode", {
    bytesBase64,
    fileName: fileName ?? null,
  });
}

export function wasmCheckAssets(params: {
  items: { name: string; bytesBase64: string }[];
  policy: AssetPolicy;
  fix: boolean;
}): Promise<AuditReport> {
  return callWasmJson<AuditReport>("export2_check", params);
}

export function wasmBundleZip(params: {
  items: { path: string; bytesBase64: string; inputBytes?: number; format?: string }[];
}): Promise<BundleZipResult> {
  return callWasmJson<BundleZipResult>("export2_bundle_zip", params);
}

export function wasmCompileNl(prompt: string): Promise<CompiledIntent> {
  return callWasmJson<CompiledIntent>("export2_compile_nl", { prompt });
}

export interface WasmDocMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  pageCount: number;
  wordCount: number;
  embeddedImages: number;
}

export function wasmDocMerge(params: {
  items: { name: string; bytesBase64: string }[];
}): Promise<WasmDocMergeResult> {
  return callWasmJson<WasmDocMergeResult>("export2_doc_merge", params);
}

export interface WasmDataMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  sheetNames: string[];
  rowCount: number;
  columnCount: number;
}

export function wasmDataMerge(params: {
  items: { name: string; bytesBase64: string }[];
}): Promise<WasmDataMergeResult> {
  return callWasmJson<WasmDataMergeResult>("export2_data_merge", params);
}

export interface WasmLocMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  entryCount: number;
  locales: string[];
  missingTranslations: number;
}

export function wasmLocMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmLocMergeResult> {
  return callWasmJson<WasmLocMergeResult>("export2_loc_merge", params);
}

export interface WasmGeoMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  featureCount: number;
  vertexCount: number;
  totalLengthKm: number;
  totalAreaKm2: number;
}

export function wasmGeoMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmGeoMergeResult> {
  return callWasmJson<WasmGeoMergeResult>("export2_geo_merge", params);
}

export interface WasmBioMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  recordCount: number;
  totalBpOrAa: number;
  atomCount: number;
  molecularFormula: string | null;
}

export function wasmBioMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmBioMergeResult> {
  return callWasmJson<WasmBioMergeResult>("export2_bio_merge", params);
}

export interface WasmCadMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  entityCount: number;
  layerCount: number;
  widthMm: number;
  heightMm: number;
  cutLengthMm: number;
}

export function wasmCadMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmCadMergeResult> {
  return callWasmJson<WasmCadMergeResult>("export2_cad_merge", params);
}

export interface WasmMusicMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  trackCount: number;
  noteCount: number;
  durationSecs: number;
  tempoBpm: number;
}

export function wasmMusicMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmMusicMergeResult> {
  return callWasmJson<WasmMusicMergeResult>("export2_music_merge", params);
}

export interface WasmArchiveMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  entryCount: number;
  uncompressedBytes: number;
  rootSha256: string;
}

export function wasmArchiveMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmArchiveMergeResult> {
  return callWasmJson<WasmArchiveMergeResult>("export2_archive_merge", params);
}

export interface WasmWebMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  itemCount: number;
  attachmentCount: number;
  piiFindings: number;
  trackingFindings: number;
  totalDurationMs: number;
}

export function wasmWebMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmWebMergeResult> {
  return callWasmJson<WasmWebMergeResult>("export2_web_merge", params);
}

export interface WasmLogMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  entryCount: number;
  errorCount: number;
  piiFindings: number;
  p95Ms?: number | null;
}

export function wasmLogMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmLogMergeResult> {
  return callWasmJson<WasmLogMergeResult>("export2_log_merge", params);
}

export interface WasmSecMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  itemCount: number;
  privateKeyCount: number;
  expiredCount: number;
}

export function wasmSecMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmSecMergeResult> {
  return callWasmJson<WasmSecMergeResult>("export2_sec_merge", params);
}

export interface WasmNetMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  recordCount: number;
  totalBytes: number;
}

export function wasmNetMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmNetMergeResult> {
  return callWasmJson<WasmNetMergeResult>("export2_net_merge", params);
}

export interface WasmDevopsMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  itemCount: number;
  secretFindings: number;
  securityFindings: number;
}

export function wasmDevopsMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmDevopsMergeResult> {
  return callWasmJson<WasmDevopsMergeResult>("export2_devops_merge", params);
}

export interface WasmFinMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  transactionCount: number;
  netCashflow: number;
  piiFindings: number;
}

export function wasmFinMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmFinMergeResult> {
  return callWasmJson<WasmFinMergeResult>("export2_fin_merge", params);
}

export interface WasmAcadMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  citationCount: number;
  tripleCount: number;
  nodeCount: number;
  edgeCount: number;
}

export function wasmAcadMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmAcadMergeResult> {
  return callWasmJson<WasmAcadMergeResult>("export2_acad_merge", params);
}

export interface WasmMlMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  tensorCount: number;
  totalParams: number;
  exampleCount: number;
  vocabSize: number;
}

export function wasmMlMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmMlMergeResult> {
  return callWasmJson<WasmMlMergeResult>("export2_ml_merge", params);
}

export interface WasmMedMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  patientCount: number;
  observationCount: number;
  abnormalCount: number;
  channelCount: number;
}

export function wasmMedMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmMedMergeResult> {
  return callWasmJson<WasmMedMergeResult>("export2_med_merge", params);
}

export interface WasmGameMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  layerCount: number;
  regionCount: number;
  materialCount: number;
  nodeCount: number;
}

export function wasmGameMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmGameMergeResult> {
  return callWasmJson<WasmGameMergeResult>("export2_game_merge", params);
}

export interface WasmTelemetryMergeResult {
  format: Format;
  outputBase64: string;
  previewPngBase64: string | null;
  byteSize: number;
  inputCount: number;
  messageCount: number;
  signalCount: number;
  linkCount: number;
  errorCount: number;
}

export function wasmTelemetryMerge(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<WasmTelemetryMergeResult> {
  return callWasmJson<WasmTelemetryMergeResult>("export2_telemetry_merge", params);
}
