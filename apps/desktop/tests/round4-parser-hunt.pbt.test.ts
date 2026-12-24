import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { bytesToB64 } from "./wasmHarness";
import { buildCliCommand, matchRuleForAsset } from "../src/api";
import type { QueuedAsset, WorkbenchRule } from "../src/types";

const wasmPath = fileURLToPath(new URL("../public/wasm/export2_wasm.wasm", import.meta.url));
const wasmMod = new WebAssembly.Module(readFileSync(wasmPath));
const enc = new TextEncoder();
const dec = new TextDecoder();

// Use a fresh WASM instance so a single trap in one test case never poisons RefCell state for subsequent cases.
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

function buildQoi(w: number, h: number): Uint8Array {
  const b = new Uint8Array(24);
  const v = new DataView(b.buffer);
  b.set(enc.encode("qoif"), 0);
  v.setUint32(4, w >>> 0, false);
  v.setUint32(8, h >>> 0, false);
  b[12] = 4;
  b[13] = 0;
  return b;
}

function buildHdr(w: number, h: number): Uint8Array {
  return enc.encode(`#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y ${h} +X ${w}\n\x02\x02\x00\x04\xff\x00`);
}

function buildPpm(w: number, h: number): Uint8Array {
  return enc.encode(`P6\n${w} ${h}\n255\nABC`);
}

function buildIcns(chunkLen: number): Uint8Array {
  const b = new Uint8Array(32);
  const v = new DataView(b.buffer);
  b.set(enc.encode("icns"), 0);
  v.setUint32(4, 32, false);
  b.set(enc.encode("ic07"), 8);
  v.setUint32(12, chunkLen >>> 0, false);
  return b;
}

function buildWav(ch: number, sr: number, bps: number, chunkSz: number): Uint8Array {
  const b = new Uint8Array(64);
  const v = new DataView(b.buffer);
  b.set(enc.encode("RIFF"), 0);
  v.setUint32(4, 56, true);
  b.set(enc.encode("WAVE"), 8);
  b.set(enc.encode("fmt "), 12);
  v.setUint32(16, chunkSz >>> 0, true);
  v.setUint16(20, 1, true);
  v.setUint16(22, ch & 0xffff, true);
  v.setUint32(24, sr >>> 0, true);
  v.setUint16(34, bps & 0xffff, true);
  b.set(enc.encode("data"), 36);
  v.setUint32(40, 16, true);
  return b;
}

function buildAiff(ch: number, frames: number, bps: number, srExp: number): Uint8Array {
  const b = new Uint8Array(64);
  const v = new DataView(b.buffer);
  b.set(enc.encode("FORM"), 0);
  v.setUint32(4, 56, false);
  b.set(enc.encode("AIFF"), 8);
  b.set(enc.encode("COMM"), 12);
  v.setUint32(16, 18, false);
  v.setUint16(20, ch & 0xffff, false);
  v.setUint32(22, frames >>> 0, false);
  v.setUint16(26, bps & 0xffff, false);
  v.setUint16(28, srExp & 0xffff, false);
  b.set(enc.encode("SSND"), 38);
  v.setUint32(42, 16, false);
  return b;
}

function buildAu(dataOff: number, encCode: number, sr: number, ch: number): Uint8Array {
  const b = new Uint8Array(48);
  const v = new DataView(b.buffer);
  b.set(enc.encode(".snd"), 0);
  v.setUint32(4, dataOff >>> 0, false);
  v.setUint32(8, 16, false);
  v.setUint32(12, encCode >>> 0, false);
  v.setUint32(16, sr >>> 0, false);
  v.setUint32(20, ch >>> 0, false);
  return b;
}

function buildMidi(tpq: number, trackLen: number, trackBytes: number[]): Uint8Array {
  const b = new Uint8Array(22 + trackBytes.length);
  const v = new DataView(b.buffer);
  b.set(enc.encode("MThd"), 0);
  v.setUint32(4, 6, false);
  v.setUint16(8, 0, false);
  v.setUint16(10, 1, false);
  v.setUint16(12, tpq & 0xffff, false);
  b.set(enc.encode("MTrk"), 14);
  v.setUint32(18, trackLen >>> 0, false);
  b.set(trackBytes, 22);
  return b;
}

function buildFlac(blockSz: number, sr: number, ch: number, bps: number): Uint8Array {
  const b = new Uint8Array(56);
  b.set(enc.encode("fLaC"), 0);
  b[4] = 0x80; // last metadata block, STREAMINFO
  b[5] = 0;
  b[6] = 0;
  b[7] = 34;
  const v = new DataView(b.buffer);
  v.setUint16(8, blockSz & 0xffff, false);
  v.setUint16(10, blockSz & 0xffff, false);
  // 20-bit sample rate, 3-bit (ch-1), 5-bit (bps-1)
  b[18] = (sr >> 12) & 0xff;
  b[19] = (sr >> 4) & 0xff;
  b[20] = ((sr & 0x0f) << 4) | (((ch & 7) << 1) & 0x0e) | ((bps >> 4) & 1);
  b[21] = (bps & 0x0f) << 4;
  return b;
}

function buildAse(blockLen: number): Uint8Array {
  const b = new Uint8Array(40);
  const v = new DataView(b.buffer);
  b.set(enc.encode("ASEF"), 0);
  v.setUint16(4, 1, false);
  v.setUint16(6, 0, false);
  v.setUint32(8, 1, false); // 1 block
  v.setUint16(12, 0x0001, false); // color entry
  v.setUint32(14, blockLen >>> 0, false);
  return b;
}

function buildGlb(jsonLen: number): Uint8Array {
  const b = new Uint8Array(32);
  const v = new DataView(b.buffer);
  b.set(enc.encode("glTF"), 0);
  v.setUint32(4, 2, true);
  v.setUint32(8, 32, true);
  v.setUint32(12, jsonLen >>> 0, true);
  v.setUint32(16, 0x4e4f534a, true);
  return b;
}

function buildZip(nameLen: number, extraLen: number, compSz: number): Uint8Array {
  const b = new Uint8Array(64);
  const v = new DataView(b.buffer);
  b.set([0x50, 0x4b, 0x03, 0x04], 0);
  v.setUint32(18, compSz >>> 0, true);
  v.setUint16(26, nameLen & 0xffff, true);
  v.setUint16(28, extraLen & 0xffff, true);
  return b;
}

const EVIL_CASES: { name: string; bytes: Uint8Array; target: string }[] = [
  { name: "oom.qoi", bytes: buildQoi(65536, 65536), target: "png" },
  { name: "zero.qoi", bytes: buildQoi(0, 10), target: "png" },
  { name: "oom.hdr", bytes: buildHdr(65536, 65536), target: "png" },
  { name: "oom.ppm", bytes: buildPpm(65536, 65536), target: "png" },
  { name: "loop0.icns", bytes: buildIcns(0), target: "png" },
  { name: "loop4.icns", bytes: buildIcns(4), target: "png" },
  { name: "wrap.icns", bytes: buildIcns(0xffffffff), target: "png" },
  { name: "zero-ch.wav", bytes: buildWav(0, 44100, 16, 16), target: "wav" },
  { name: "zero-sr.wav", bytes: buildWav(1, 0, 16, 16), target: "wav" },
  { name: "zero-bps.wav", bytes: buildWav(1, 44100, 0, 16), target: "wav" },
  { name: "wrap-fmt.wav", bytes: buildWav(1, 44100, 16, 0xffffffff), target: "wav" },
  { name: "zero-ch.aiff", bytes: buildAiff(0, 10, 16, 0x400e), target: "wav" },
  { name: "zero-sr.aiff", bytes: buildAiff(1, 10, 16, 0), target: "wav" },
  { name: "inf-sr.aiff", bytes: buildAiff(1, 10, 16, 0x7fff), target: "wav" },
  { name: "wrap-off.au", bytes: buildAu(0xffffffff, 3, 44100, 1), target: "wav" },
  { name: "zero-sr.au", bytes: buildAu(24, 3, 0, 1), target: "wav" },
  { name: "zero-ch.au", bytes: buildAu(24, 3, 44100, 0), target: "wav" },
  { name: "zero-tpq.mid", bytes: buildMidi(0, 8, [0x00, 0x90, 60, 100, 0x00, 0xff, 0x2f, 0x00]), target: "wav" },
  { name: "wrap-trk.mid", bytes: buildMidi(480, 0xffffffff, [0x00, 0x90, 60, 100]), target: "wav" },
  {
    name: "wrap-trk-loop.mid",
    bytes: buildMidi(480, 0xffffffff, [0x00, 0x90, 60, 100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    target: "wav",
  },
  { name: "bad-stat.mid", bytes: buildMidi(480, 6, [0x00, 0xf1, 0x00, 0xf2, 0x00, 0xf3]), target: "wav" },
  { name: "zero-sr.flac", bytes: buildFlac(0, 0, 0, 0), target: "wav" },
  { name: "wrap.ase", bytes: buildAse(0xffffffff), target: "gpl" },
  { name: "zero.ase", bytes: buildAse(0), target: "gpl" },
  { name: "wrap.glb", bytes: buildGlb(0xffffffff), target: "obj" },
  { name: "wrap.lottie", bytes: buildZip(0xffff, 0xffff, 0xffffffff), target: "png" },
  { name: "oom.ply", bytes: enc.encode("ply\nformat ascii 1.0\nelement vertex 999999999\nproperty float x\nproperty float y\nproperty float z\nend_header\n"), target: "obj" },
  { name: "bad-idx.obj", bytes: enc.encode("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 0 0 0\nf -1 -2 -3\nf 9999999 1 2\n"), target: "ply" },
  { name: "nan.obj", bytes: enc.encode("v NaN Inf -Inf\nv 1 0 0\nv 0 1 0\nf 1 2 3\n"), target: "glb" },
  { name: "oom.off", bytes: enc.encode("OFF\n999999999 999999999 0\n"), target: "obj" },
  { name: "oom.pcd", bytes: enc.encode("# .PCD v0.7\nVERSION 0.7\nFIELDS x y z\nPOINTS 999999999\nDATA ascii\n0 0 0\n"), target: "obj" },
];

propTest(
  "adversarial zero-chunk, div-by-zero, OOM, and NaN headers across 18 binary and text parsers never trap or hang WASM",
  { maxRuns: 120 },
  property(
    gen.int({ min: 0, max: EVIL_CASES.length - 1 }),
    (idx, cx) => {
      const c = EVIL_CASES[idx];
      cx.collect(c.name);
      const b64 = bytesToB64(c.bytes);

      const t0 = performance.now();
      let inspErr = false;
      try {
        const res = callFreshWasm("export2_inspect", { bytesBase64: b64, fileName: c.name });
        inspErr = res.isErr;
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
      expect(performance.now() - t0).toBeLessThan(1000);

      const t1 = performance.now();
      try {
        const res = callFreshWasm("export2_process", {
          bytesBase64: b64,
          fileName: c.name,
          ops: [],
          targetFormat: c.target,
        });
        if (!res.isErr && (c.name.includes("zero-sr") || c.name.includes("inf-sr"))) {
          const wav = Buffer.from(String(res.data.outputBase64 ?? ""), "base64");
          const sr = wav.readUInt32LE(24);
          expect(sr).toBeGreaterThanOrEqual(8000);
          expect(sr).toBeLessThanOrEqual(192000);
        }
        if (!res.isErr && c.name === "nan.obj") {
          const text = Buffer.from(String(res.data.outputBase64 ?? ""), "base64").toString("utf8");
          expect(text).not.toContain("NaN");
          expect(text).not.toContain("Infinity");
        }
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
      expect(performance.now() - t1).toBeLessThan(1500);
      expect(typeof inspErr).toBe("boolean");
    },
  ),
);

propTest(
  "buildCliCommand safely escapes shell metacharacters and matchRuleForAsset distinguishes SMIL animations from audio",
  { maxRuns: 60 },
  property(
    gen.constantFrom('hero "v2".png', "icon $(whoami).svg", "price `id` $HOME.png", "a\\b.webp"),
    gen.constantFrom('Sale: $100 "off"', "Tag `uname`", "Safe Label"),
    (fileName, stampText) => {
      const cmd = buildCliCommand(
        fileName,
        [{ op: "stamp", text: stampText, anchor: "center", color: "#fff", opacity: 0.9, scale: 2 }],
        "webp",
        85,
      );
      // No unescaped command substitution or bare backticks allowed in emitted shell command!
      expect(cmd).not.toMatch(/(?<!\\)\$\(/);
      expect(cmd).not.toMatch(/(?<!\\)`/);

      const animRule: WorkbenchRule = {
        id: "r-anim",
        name: "Anim Only",
        formats: [],
        when: { hasHiddenLayers: false, minWidth: null, hasAnimations: true, containsColor: null },
        steps: [],
        targetFormat: "png",
        quality: 85,
        fanout: [],
      };
      const smilAsset = {
        id: "a1",
        name: "mark.smil.svg",
        bytesBase64: "",
        inspection: {
          format: "smil",
          kind: "animation",
          byte_size: 100,
          width: 32,
          height: 32,
          layers: [],
          colors: [],
          animation: null,
          scene3d: null,
          export_targets: ["png"],
        },
      } as unknown as QueuedAsset;
      const wavAsset = {
        id: "a2",
        name: "tone.wav",
        bytesBase64: "",
        inspection: {
          format: "wav",
          kind: "audio",
          byte_size: 100,
          width: null,
          height: null,
          layers: [],
          colors: [],
          animation: { fps: null, frames: 8000, duration_secs: 1, clips: [] },
          scene3d: null,
          export_targets: ["wav"],
        },
      } as unknown as QueuedAsset;
      expect(matchRuleForAsset(smilAsset, [animRule])?.id).toBe("r-anim");
      expect(matchRuleForAsset(wavAsset, [animRule])).toBeNull();
    },
  ),
);
