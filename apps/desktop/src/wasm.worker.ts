/// Dedicated Web Worker hosting the pure-Rust `export2_wasm.wasm` module off the UI thread.
/// Uses the zero-Base64 binary C-ABI (`export2_inspect_bin`, `export2_process_bin`, `export2_diff_bin`)
/// with transferable `ArrayBuffer`s to avoid main-thread stalls and reduce copy overhead.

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

type WorkerRequest =
  | { id: number; kind: "json"; fnName: JsonFnName; payload: unknown }
  | { id: number; kind: "inspect_bin"; meta: unknown; bytes: Uint8Array }
  | { id: number; kind: "process_bin"; meta: unknown; bytes: Uint8Array }
  | { id: number; kind: "diff_bin"; meta: unknown; before: Uint8Array; after: Uint8Array };

const enc = new TextEncoder();
const dec = new TextDecoder();

let enginePromise: Promise<Export2WasmExports> | null = null;

function getExport2Wasm(): Promise<Export2WasmExports> {
  if (!enginePromise) {
    enginePromise = (async () => {
      const wasmUrl = new URL("/wasm/export2_wasm.wasm", self.location.origin);
      const res = await fetch(wasmUrl);
      if (!res.ok) {
        throw new Error(`Failed to fetch export2_wasm.wasm (${res.status})`);
      }
      if (typeof WebAssembly.instantiateStreaming === "function") {
        try {
          const { instance } = await WebAssembly.instantiateStreaming(res.clone(), {});
          return instance.exports as Export2WasmExports;
        } catch {
          // Fall back to ArrayBuffer instantiate if MIME type is not application/wasm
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

function writeBuffer(ex: Export2WasmExports, data: Uint8Array): { ptr: number; len: number } {
  const len = data.length;
  const ptr = ex.export2_alloc(len);
  if (len > 0) {
    new Uint8Array(ex.memory.buffer, ptr, len).set(data);
  }
  return { ptr, len };
}

function readResultJson(ex: Export2WasmExports, label: string): unknown {
  const rPtr = ex.export2_result_ptr();
  const rLen = ex.export2_result_len();
  const isErr = ex.export2_result_is_err() !== 0;
  const outBytes = new Uint8Array(ex.memory.buffer, rPtr, rLen).slice();
  const parsed = JSON.parse(dec.decode(outBytes)) as { error?: string };
  if (isErr || parsed?.error) {
    throw new Error(parsed?.error || `export2-wasm ${label} failed`);
  }
  return parsed;
}

function readOutBytes(ex: Export2WasmExports): Uint8Array {
  const oPtr = ex.export2_out_bytes_ptr();
  const oLen = ex.export2_out_bytes_len();
  if (oLen === 0) {
    return new Uint8Array(0);
  }
  return new Uint8Array(ex.memory.buffer, oPtr, oLen).slice();
}

function replyWorker(message: unknown, transfer?: Transferable[]) {
  const scope = self as unknown as {
    postMessage(msg: unknown, transfer?: Transferable[]): void;
  };
  if (transfer && transfer.length > 0) {
    scope.postMessage(message, transfer);
  } else {
    scope.postMessage(message);
  }
}

self.onmessage = async (event: MessageEvent<WorkerRequest>) => {
  const req = event.data;
  try {
    const ex = await getExport2Wasm();
    if (req.kind === "json") {
      const input = enc.encode(JSON.stringify(req.payload));
      const buf = writeBuffer(ex, input);
      try {
        ex[req.fnName](buf.ptr, buf.len);
      } finally {
        ex.export2_dealloc(buf.ptr, buf.len);
      }
      const data = readResultJson(ex, req.fnName);
      replyWorker({ id: req.id, ok: true, data });
      return;
    }

    if (req.kind === "inspect_bin" || req.kind === "process_bin") {
      const metaBytes = enc.encode(JSON.stringify(req.meta));
      const mBuf = writeBuffer(ex, metaBytes);
      const dBuf = writeBuffer(ex, req.bytes);
      try {
        if (req.kind === "inspect_bin") {
          ex.export2_inspect_bin(mBuf.ptr, mBuf.len, dBuf.ptr, dBuf.len);
        } else {
          ex.export2_process_bin(mBuf.ptr, mBuf.len, dBuf.ptr, dBuf.len);
        }
      } finally {
        ex.export2_dealloc(dBuf.ptr, dBuf.len);
        ex.export2_dealloc(mBuf.ptr, mBuf.len);
      }
      const meta = readResultJson(ex, req.kind);
      const outBytes = readOutBytes(ex);
      const transfer: Transferable[] = outBytes.byteLength > 0 ? [outBytes.buffer] : [];
      replyWorker({ id: req.id, ok: true, data: meta, outBytes }, transfer);
      return;
    }

    if (req.kind === "diff_bin") {
      const metaBytes = enc.encode(JSON.stringify(req.meta));
      const mBuf = writeBuffer(ex, metaBytes);
      const aBuf = writeBuffer(ex, req.before);
      const bBuf = writeBuffer(ex, req.after);
      try {
        ex.export2_diff_bin(mBuf.ptr, mBuf.len, aBuf.ptr, aBuf.len, bBuf.ptr, bBuf.len);
      } finally {
        ex.export2_dealloc(bBuf.ptr, bBuf.len);
        ex.export2_dealloc(aBuf.ptr, aBuf.len);
        ex.export2_dealloc(mBuf.ptr, mBuf.len);
      }
      const meta = readResultJson(ex, "diff_bin");
      const outBytes = readOutBytes(ex);
      const transfer: Transferable[] = outBytes.byteLength > 0 ? [outBytes.buffer] : [];
      replyWorker({ id: req.id, ok: true, data: meta, outBytes }, transfer);
    }
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    replyWorker({ id: req.id, ok: false, error: message });
  }
};
