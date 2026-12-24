import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { bytesToB64, callWasm } from "./wasmHarness";

function buildMaliciousRas(w: number, h: number, mapLen: number): Uint8Array {
  const buf = new Uint8Array(64);
  const v = new DataView(buf.buffer);
  v.setUint32(0, 0x59a66a95, false); // magic
  v.setUint32(4, w >>> 0, false);
  v.setUint32(8, h >>> 0, false);
  v.setUint32(12, 24, false); // depth
  v.setUint32(16, 32, false); // length
  v.setUint32(20, 3, false); // RT_FORMAT_RGB
  v.setUint32(24, 0, false);
  v.setUint32(28, mapLen >>> 0, false);
  return buf;
}

function buildMaliciousSgi(w: number, h: number, z: number): Uint8Array {
  const buf = new Uint8Array(540);
  const v = new DataView(buf.buffer);
  v.setUint16(0, 474, false);
  buf[2] = 0; // uncompressed
  buf[3] = 1;
  v.setUint16(4, 3, false);
  v.setUint16(6, w & 0xffff, false);
  v.setUint16(8, h & 0xffff, false);
  v.setUint16(10, z & 0xffff, false);
  return buf;
}

function buildMaliciousFf(w: number, h: number): Uint8Array {
  const buf = new Uint8Array(32);
  buf.set(new TextEncoder().encode("farbfeld"), 0);
  const v = new DataView(buf.buffer);
  v.setUint32(8, w >>> 0, false);
  v.setUint32(12, h >>> 0, false);
  return buf;
}

function buildMaliciousExr(x0: number, x1: number, lineOffLo: number): Uint8Array {
  const parts: number[] = [0x76, 0x2f, 0x31, 0x01, 2, 0, 0, 0];
  const pushStr = (s: string) => {
    for (const c of s) parts.push(c.charCodeAt(0));
    parts.push(0);
  };
  const pushI32 = (n: number) => {
    const b = new ArrayBuffer(4);
    new DataView(b).setInt32(0, n, true);
    parts.push(...new Uint8Array(b));
  };
  const pushU32 = (n: number) => {
    const b = new ArrayBuffer(4);
    new DataView(b).setUint32(0, n >>> 0, true);
    parts.push(...new Uint8Array(b));
  };
  // dataWindow box2i
  pushStr("dataWindow");
  pushStr("box2i");
  pushU32(16);
  pushI32(x0);
  pushI32(0);
  pushI32(x1);
  pushI32(0);
  // compression = 0
  pushStr("compression");
  pushStr("compression");
  pushU32(1);
  parts.push(0);
  // channels: R float32
  pushStr("channels");
  pushStr("chlist");
  pushU32(19);
  pushStr("R");
  pushI32(2); // FLOAT
  parts.push(0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0);
  parts.push(0); // end of chlist
  parts.push(0); // end of header
  // offset table: 1 scanline pointing to malicious lineOffLo
  pushU32(lineOffLo);
  pushU32(0);
  // padding
  for (let i = 0; i < 32; i++) parts.push(0);
  return new Uint8Array(parts);
}

function buildMaliciousCaf(sampleRateBitsHi: number, sampleRateBitsLo: number): Uint8Array {
  const buf = new Uint8Array(80);
  const v = new DataView(buf.buffer);
  buf.set(new TextEncoder().encode("caff"), 0);
  v.setUint16(4, 1, false);
  v.setUint16(6, 0, false);
  // desc chunk
  buf.set(new TextEncoder().encode("desc"), 8);
  v.setUint32(12, 0, false);
  v.setUint32(16, 32, false);
  v.setUint32(20, sampleRateBitsHi >>> 0, false);
  v.setUint32(24, sampleRateBitsLo >>> 0, false);
  buf.set(new TextEncoder().encode("lpcm"), 28);
  v.setUint32(44, 1, false); // channels
  v.setUint32(48, 16, false); // bits
  // data chunk
  buf.set(new TextEncoder().encode("data"), 52);
  v.setUint32(56, 0, false);
  v.setUint32(60, 12, false);
  return buf;
}

function buildMaliciousPcx(x1: number, y1: number, bpl: number): Uint8Array {
  const b = new Uint8Array(140);
  const v = new DataView(b.buffer);
  b[0] = 0x0a;
  b[1] = 5;
  b[2] = 1;
  b[3] = 8;
  v.setUint16(8, x1, true);
  v.setUint16(10, y1, true);
  b[65] = 3;
  v.setUint16(66, bpl, true);
  return b;
}

function buildMaliciousDds(w: number, h: number): Uint8Array {
  const b = new Uint8Array(140);
  const v = new DataView(b.buffer);
  b.set(new TextEncoder().encode("DDS "), 0);
  v.setUint32(4, 124, true);
  v.setUint32(12, h >>> 0, true);
  v.setUint32(16, w >>> 0, true);
  v.setUint32(76, 32, true);
  v.setUint32(80, 0x41, true);
  v.setUint32(88, 32, true);
  return b;
}

// HUNT 22: Crafted integer-overflow / NaN / extreme-dimension binary headers MUST NEVER trap WASM or emit NaN/zero sample rates!
propTest(
  "adversarial integer-overflow and NaN binary headers never trap export2-wasm or produce invalid metadata",
  { maxRuns: 100 },
  property(
    gen.constantFrom(
      { name: "evil.ras", bytes: buildMaliciousRas(0x55555556, 4, 0), mustReject: true },
      { name: "evil2.ras", bytes: buildMaliciousRas(65536, 65536, 0), mustReject: true },
      { name: "evil3.ras", bytes: buildMaliciousRas(4, 4, 0xffffffe0), mustReject: true },
      { name: "evil.sgi", bytes: buildMaliciousSgi(65535, 65535, 2), mustReject: true },
      { name: "evil2.sgi", bytes: buildMaliciousSgi(65535, 65535, 4), mustReject: true },
      { name: "evil.ff", bytes: buildMaliciousFf(65536, 65536), mustReject: true },
      { name: "evil2.ff", bytes: buildMaliciousFf(0x40000000, 4), mustReject: true },
      { name: "evil.pcx", bytes: buildMaliciousPcx(65535, 65535, 65535), mustReject: true },
      { name: "evil.dds", bytes: buildMaliciousDds(65536, 65536), mustReject: true },
      { name: "evil.exr", bytes: buildMaliciousExr(-2147483648, 2147483647, 100), mustReject: true },
      { name: "evil2.exr", bytes: buildMaliciousExr(0, 3, 0xffffffff), mustReject: false },
      { name: "evil3.exr", bytes: buildMaliciousExr(0, 3, 0xfffffffc), mustReject: false },
      { name: "nan.caf", bytes: buildMaliciousCaf(0x7ff80000, 0x00000000), mustReject: false },
      { name: "inf.caf", bytes: buildMaliciousCaf(0x7ff00000, 0x00000000), mustReject: false },
      { name: "neg.caf", bytes: buildMaliciousCaf(0xfff00000, 0x00000000), mustReject: false },
    ),
    (sample, cx) => {
      cx.collect(sample.name);
      const b64 = bytesToB64(sample.bytes);

      // 1. Inspect must NEVER trap WASM or return NaN / Infinity
      let inspectSucceeded = false;
      try {
        const res = callWasm<{ inspection: { animation?: { duration_secs?: number | null } | null } }>(
          "export2_inspect",
          { bytesBase64: b64, fileName: sample.name },
        );
        inspectSucceeded = true;
        const dur = res.inspection.animation?.duration_secs;
        if (dur != null) {
          expect(Number.isFinite(dur)).toBe(true);
        }
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
      if (sample.mustReject) {
        expect(inspectSucceeded).toBe(false);
      }

      // 2. Process must NEVER trap WASM (no panic, no OOM, no unreachable)
      const target = sample.name.endsWith(".caf") ? "wav" : "png";
      let processSucceeded = false;
      try {
        const out = callWasm<{ outputBase64: string }>("export2_process", {
          bytesBase64: b64,
          fileName: sample.name,
          ops: [],
          targetFormat: target,
        });
        processSucceeded = true;
        if (sample.name.endsWith(".caf")) {
          // Decoded WAV from NaN/Inf CAF must still have a valid non-zero sample rate!
          const wav = Buffer.from(out.outputBase64, "base64");
          const sr = wav.readUInt32LE(24);
          expect(sr).toBeGreaterThanOrEqual(8000);
          expect(sr).toBeLessThanOrEqual(192000);
        }
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
      if (sample.mustReject) {
        expect(processSucceeded).toBe(false);
      }
    },
  ),
);
