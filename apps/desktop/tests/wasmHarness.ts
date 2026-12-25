import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

export interface Export2WasmExports extends WebAssembly.Exports {
  memory: WebAssembly.Memory;
  export2_alloc(len: number): number;
  export2_dealloc(ptr: number, len: number): void;
  export2_result_ptr(): number;
  export2_result_len(): number;
  export2_result_is_err(): number;
  export2_inspect(ptr: number, len: number): void;
  export2_process(ptr: number, len: number): void;
  export2_diff(ptr: number, len: number): void;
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
}

type WasmFn =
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
  | "export2_loc_merge";

const enc = new TextEncoder();
const dec = new TextDecoder();

let cachedExports: Export2WasmExports | null = null;

export function getWasmEngine(): Export2WasmExports {
  if (!cachedExports) {
    const wasmPath = fileURLToPath(new URL("../public/wasm/export2_wasm.wasm", import.meta.url));
    const bytes = readFileSync(wasmPath);
    const mod = new WebAssembly.Module(bytes);
    const inst = new WebAssembly.Instance(mod, {});
    cachedExports = inst.exports as Export2WasmExports;
  }
  return cachedExports;
}

export function callWasm<T>(fnName: WasmFn, payload: unknown): T {
  const ex = getWasmEngine();
  const input = enc.encode(JSON.stringify(payload));
  const ptr = ex.export2_alloc(input.length);
  try {
    new Uint8Array(ex.memory.buffer, ptr, input.length).set(input);
    ex[fnName](ptr, input.length);
  } finally {
    ex.export2_dealloc(ptr, input.length);
  }
  const rPtr = ex.export2_result_ptr();
  const rLen = ex.export2_result_len();
  const isErr = ex.export2_result_is_err() !== 0;
  const outBytes = new Uint8Array(ex.memory.buffer, rPtr, rLen).slice();
  const parsed = JSON.parse(dec.decode(outBytes)) as T & { error?: string };
  if (isErr || parsed?.error) {
    throw new Error(parsed?.error || `export2-wasm ${fnName} failed`);
  }
  return parsed;
}

export function utf8ToB64(text: string): string {
  return Buffer.from(text, "utf8").toString("base64");
}

export function bytesToB64(bytes: Uint8Array): string {
  return Buffer.from(bytes).toString("base64");
}

export function makeTestWavBase64(sampleRate: number, frames: number, freqHz: number): string {
  const dataLen = frames * 2;
  const buf = new Uint8Array(44 + dataLen);
  const v = new DataView(buf.buffer);
  const writeStr = (off: number, s: string) => {
    for (let i = 0; i < s.length; i++) buf[off + i] = s.charCodeAt(i);
  };
  writeStr(0, "RIFF");
  v.setUint32(4, 36 + dataLen, true);
  writeStr(8, "WAVE");
  writeStr(12, "fmt ");
  v.setUint32(16, 16, true);
  v.setUint16(20, 1, true);
  v.setUint16(22, 1, true);
  v.setUint32(24, sampleRate, true);
  v.setUint32(28, sampleRate * 2, true);
  v.setUint16(32, 2, true);
  v.setUint16(34, 16, true);
  writeStr(36, "data");
  v.setUint32(40, dataLen, true);
  for (let i = 0; i < frames; i++) {
    const sample = Math.sin((2 * Math.PI * freqHz * i) / sampleRate) * 0.7;
    v.setInt16(44 + i * 2, Math.round(sample * 32767), true);
  }
  return bytesToB64(buf);
}
