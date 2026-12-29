export interface SampleAsset {
  id: string;
  label: string;
  name: string;
  kindLabel: string;
  bytesBase64: string;
}

function utf8ToBase64(text: string): string {
  const bytes = new TextEncoder().encode(text);
  return bytesToBase64(bytes);
}

function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary);
}

const SAMPLE_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="240" viewBox="0 0 320 240">
  <!-- Export² sample vector asset -->
  <metadata>Export2 Demo Vector</metadata>
  <g id="guides" data-name="guides">
    <line x1="0" y1="120" x2="320" y2="120" stroke="#94a3b8" stroke-dasharray="4 4" stroke-width="1"/>
    <line x1="160" y1="0" x2="160" y2="240" stroke="#94a3b8" stroke-dasharray="4 4" stroke-width="1"/>
  </g>
  <g id="hidden-draft" display="none">
    <rect x="16" y="16" width="60" height="60" fill="#ff0000"/>
  </g>
  <g id="brand-mark">
    <rect x="44" y="42" width="112" height="112" rx="22" fill="#e11d48"/>
    <circle cx="206" cy="134" r="62" fill="#ff2424" fill-opacity="0.92"/>
    <path d="M98 168 L174 68 L244 168 Z" fill="none" stroke="#111827" stroke-width="8" stroke-linejoin="round"/>
  </g>
</svg>`;

const SAMPLE_LOTTIE = JSON.stringify(
  {
    v: "5.10.2",
    fr: 60,
    ip: 0,
    op: 90,
    w: 400,
    h: 400,
    meta: { g: "Export2 Studio Sample" },
    layers: [
      { ind: 1, ty: 4, nm: "WatermarkOverlay", hd: false, shapes: [] },
      { ind: 2, ty: 4, nm: "HiddenNotes", hd: true, shapes: [] },
      {
        ind: 3,
        ty: 4,
        nm: "PulseRing",
        hd: false,
        shapes: [
          { ty: "fl", nm: "CoreFill", c: { a: 0, k: [0.94, 0.14, 0.18, 1] } },
          {
            ty: "st",
            nm: "OuterStroke",
            c: {
              a: 1,
              k: [{ t: 0, s: [1, 0.08, 0.12, 1], e: [0.09, 0.09, 0.11, 1] }],
            },
          },
        ],
      },
    ],
  },
  null,
  2,
);

function buildSampleGlbBase64(): string {
  // Real 3D Octahedron crystal (6 vertices, 8 triangles) for live GLB/OBJ/STL preview & export
  const positions = new Float32Array([
    0, 1.05, 0, // top
    0.85, 0, 0, // +X
    0, 0, 0.85, // +Z
    -0.85, 0, 0, // -X
    0, 0, -0.85, // -Z
    0, -1.05, 0, // bottom
  ]);
  const indices = new Uint16Array([
    0, 2, 1,
    0, 3, 2,
    0, 4, 3,
    0, 1, 4,
    5, 1, 2,
    5, 2, 3,
    5, 3, 4,
    5, 4, 1,
  ]);
  const posBytes = new Uint8Array(positions.buffer.slice(0));
  const idxBytes = new Uint8Array(indices.buffer.slice(0));
  const idxOffset = posBytes.length; // 72 (4-byte aligned)
  const rawLen = posBytes.length + idxBytes.length;
  const binPad = (4 - (rawLen % 4)) % 4;
  const bin = new Uint8Array(rawLen + binPad);
  bin.set(posBytes, 0);
  bin.set(idxBytes, idxOffset);

  const root = {
    asset: { version: "2.0", generator: "Export2 Sample Builder" },
    extras: { pipeline: "draft" },
    scene: 0,
    scenes: [{ nodes: [0, 1] }],
    nodes: [
      { name: "HeroBadgeMesh", mesh: 0 },
      { name: "HelperRig" },
    ],
    meshes: [
      {
        name: "BadgeCrystal",
        primitives: [{ attributes: { POSITION: 0 }, indices: 1, material: 0 }],
      },
    ],
    materials: [
      {
        name: "SignalRed",
        pbrMetallicRoughness: {
          baseColorFactor: [0.92, 0.02, 0.04, 1.0],
          metallicFactor: 0.15,
          roughnessFactor: 0.45,
        },
      },
    ],
    animations: [{ name: "IdleSpin", channels: [], samplers: [] }],
    buffers: [{ byteLength: rawLen }],
    bufferViews: [
      { buffer: 0, byteOffset: 0, byteLength: posBytes.length, target: 34962 },
      { buffer: 0, byteOffset: idxOffset, byteLength: idxBytes.length, target: 34963 },
    ],
    accessors: [
      {
        bufferView: 0,
        componentType: 5126,
        count: 6,
        type: "VEC3",
        min: [-0.85, -1.05, -0.85],
        max: [0.85, 1.05, 0.85],
      },
      {
        bufferView: 1,
        componentType: 5123,
        count: 24,
        type: "SCALAR",
        min: [0],
        max: [5],
      },
    ],
  };

  const jsonRaw = new TextEncoder().encode(JSON.stringify(root));
  const jsonPad = (4 - (jsonRaw.length % 4)) % 4;
  const jsonBytes = new Uint8Array(jsonRaw.length + jsonPad);
  jsonBytes.set(jsonRaw);
  jsonBytes.fill(0x20, jsonRaw.length);

  const totalLen = 12 + 8 + jsonBytes.length + 8 + bin.length;
  const out = new Uint8Array(totalLen);
  const view = new DataView(out.buffer);
  out.set([0x67, 0x6c, 0x54, 0x46], 0);
  view.setUint32(4, 2, true);
  view.setUint32(8, totalLen, true);
  view.setUint32(12, jsonBytes.length, true);
  view.setUint32(16, 0x4e4f534a, true);
  out.set(jsonBytes, 20);
  const binOff = 20 + jsonBytes.length;
  view.setUint32(binOff, bin.length, true);
  view.setUint32(binOff + 4, 0x004e4942, true);
  out.set(bin, binOff + 8);
  return bytesToBase64(out);
}

function buildSamplePngBase64(): string {
  if (typeof document === "undefined") {
    return "";
  }
  const canvas = document.createElement("canvas");
  canvas.width = 256;
  canvas.height = 256;
  const ctx = canvas.getContext("2d");
  if (!ctx) return "";

  // Leave a 28px transparent margin so Trim visibly crops!
  ctx.fillStyle = "#dc2626";
  ctx.beginPath();
  ctx.roundRect(36, 36, 128, 128, 24);
  ctx.fill();

  // Warm shaded highlight inside red square
  const grad = ctx.createLinearGradient(36, 36, 164, 164);
  grad.addColorStop(0, "rgba(255, 160, 160, 0.35)");
  grad.addColorStop(1, "rgba(120, 0, 16, 0.35)");
  ctx.fillStyle = grad;
  ctx.beginPath();
  ctx.roundRect(36, 36, 128, 128, 24);
  ctx.fill();

  // Emerald circle accent that should remain untouched when recoloring red -> blue
  ctx.fillStyle = "#16a34a";
  ctx.beginPath();
  ctx.arc(172, 168, 48, 0, Math.PI * 2);
  ctx.fill();

  // Crisp inner white ring
  ctx.strokeStyle = "#ffffff";
  ctx.lineWidth = 6;
  ctx.beginPath();
  ctx.arc(100, 100, 30, 0, Math.PI * 2);
  ctx.stroke();

  const dataUrl = canvas.toDataURL("image/png");
  const idx = dataUrl.indexOf(",");
  return idx >= 0 ? dataUrl.slice(idx + 1) : dataUrl;
}

function buildSampleHdrBase64(): string {
  // Procedural 128x64 Radiance RGBE HDRI studio skybox with hot specular sun disc
  const w = 128;
  const h = 64;
  const header = new TextEncoder().encode(`#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y ${h} +X ${w}\n`);
  const body = new Uint8Array(w * h * 4);
  let p = 0;
  for (let y = 0; y < h; y++) {
    const v = y / (h - 1);
    for (let x = 0; x < w; x++) {
      const u = x / (w - 1);
      // Warm sunset horizon -> deep studio zenith + bright HDR sun (values > 4.0)
      const dx = (u - 0.68) * 2.0;
      const dy = v - 0.34;
      const dist = Math.sqrt(dx * dx + dy * dy);
      const sun = Math.max(0, 1 - dist / 0.16) ** 2 * 7.5;
      const skyR = (0.14 + (1 - v) * 0.25 + Math.exp(-((v - 0.56) ** 2) * 32) * 1.4) + sun * 1.1;
      const skyG = (0.22 + (1 - v) * 0.42 + Math.exp(-((v - 0.56) ** 2) * 32) * 0.65) + sun * 0.85;
      const skyB = (0.48 + (1 - v) * 0.72 + Math.exp(-((v - 0.56) ** 2) * 32) * 0.25) + sun * 0.5;
      const maxC = Math.max(skyR, skyG, skyB);
      if (maxC < 1e-32) {
        body[p++] = 0;
        body[p++] = 0;
        body[p++] = 0;
        body[p++] = 0;
      } else {
        const exp = Math.floor(Math.log2(maxC)) + 1;
        const scale = 256 / 2 ** exp;
        body[p++] = Math.min(255, Math.max(0, Math.floor(skyR * scale)));
        body[p++] = Math.min(255, Math.max(0, Math.floor(skyG * scale)));
        body[p++] = Math.min(255, Math.max(0, Math.floor(skyB * scale)));
        body[p++] = Math.min(255, Math.max(0, exp + 128));
      }
    }
  }
  const out = new Uint8Array(header.length + body.length);
  out.set(header, 0);
  out.set(body, header.length);
  return bytesToBase64(out);
}

const SAMPLE_PLY = `ply
format ascii 1.0
comment Export2 Studio 3D Scan Pyramid
element vertex 5
property float x
property float y
property float z
element face 6
property list uchar int vertex_indices
end_header
0.0 1.2 0.0
-0.9 0.0 -0.9
0.9 0.0 -0.9
0.9 0.0 0.9
-0.9 0.0 0.9
3 0 1 2
3 0 2 3
3 0 3 4
3 0 4 1
3 1 4 3
3 1 3 2
`;

function buildSampleTtfBase64(): string {
  // Minimal valid SFNT TrueType binary containing head, hhea, maxp, and name tables ("Export2 Display" / "Bold", 128 glyphs, 1000 upm)
  const familyBytes = new TextEncoder().encode("Export2 Display");
  const styleBytes = new TextEncoder().encode("Bold");

  const head = new Uint8Array(54);
  const headV = new DataView(head.buffer);
  headV.setUint32(0, 0x00010000, false);
  headV.setUint16(18, 1000, false); // unitsPerEm

  const hhea = new Uint8Array(36);
  const hheaV = new DataView(hhea.buffer);
  hheaV.setUint32(0, 0x00010000, false);
  hheaV.setInt16(4, 820, false); // ascent
  hheaV.setInt16(6, -180, false); // descent

  const maxp = new Uint8Array(6);
  const maxpV = new DataView(maxp.buffer);
  maxpV.setUint32(0, 0x00005000, false);
  maxpV.setUint16(4, 128, false); // numGlyphs

  const storageOff = 6 + 2 * 12;
  const name = new Uint8Array(storageOff + familyBytes.length + styleBytes.length);
  const nameV = new DataView(name.buffer);
  nameV.setUint16(0, 0, false);
  nameV.setUint16(2, 2, false); // count = 2
  nameV.setUint16(4, storageOff, false);
  // Record 0: Macintosh Roman family (nameID = 1)
  nameV.setUint16(6, 1, false);
  nameV.setUint16(12, 1, false);
  nameV.setUint16(14, familyBytes.length, false);
  nameV.setUint16(16, 0, false);
  // Record 1: Macintosh Roman style (nameID = 2)
  nameV.setUint16(18, 1, false);
  nameV.setUint16(24, 2, false);
  nameV.setUint16(26, styleBytes.length, false);
  nameV.setUint16(28, familyBytes.length, false);
  name.set(familyBytes, storageOff);
  name.set(styleBytes, storageOff + familyBytes.length);

  const tables: [string, Uint8Array][] = [
    ["head", head],
    ["hhea", hhea],
    ["maxp", maxp],
    ["name", name],
  ];
  const headerLen = 12 + tables.length * 16;
  let total = headerLen;
  for (const [, data] of tables) total += (data.length + 3) & ~3;
  const out = new Uint8Array(total);
  const v = new DataView(out.buffer);
  v.setUint32(0, 0x00010000, false);
  v.setUint16(4, tables.length, false);
  v.setUint16(6, 64, false);
  v.setUint16(8, 2, false);
  v.setUint16(10, 0, false);

  let dataCursor = headerLen;
  tables.forEach(([tag, data], i) => {
    const rec = 12 + i * 16;
    for (let k = 0; k < 4; k++) out[rec + k] = tag.charCodeAt(k);
    v.setUint32(rec + 8, dataCursor, false);
    v.setUint32(rec + 12, data.length, false);
    out.set(data, dataCursor);
    dataCursor += (data.length + 3) & ~3;
  });
  return bytesToBase64(out);
}

function buildSampleWavBase64(): string {
  // Real 0.65s 16-bit PCM mono 22050 Hz synth chord (C4 + E4 + G4 + C5 with soft ADSR envelope)
  const sr = 22050;
  const frames = Math.round(sr * 0.65);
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
  v.setUint16(20, 1, true); // PCM
  v.setUint16(22, 1, true); // mono
  v.setUint32(24, sr, true);
  v.setUint32(28, sr * 2, true);
  v.setUint16(32, 2, true);
  v.setUint16(34, 16, true);
  writeStr(36, "data");
  v.setUint32(40, dataLen, true);

  const freqs = [261.63, 329.63, 392.0, 523.25];
  for (let i = 0; i < frames; i++) {
    const t = i / sr;
    const env = Math.min(1, t / 0.04) * Math.exp(-t * 2.4);
    let sample = 0;
    for (const f of freqs) sample += Math.sin(2 * Math.PI * f * t);
    const val = Math.max(-1, Math.min(1, (sample / freqs.length) * env * 0.85));
    v.setInt16(44 + i * 2, Math.round(val * 32767), true);
  }
  return bytesToBase64(buf);
}

function buildSampleAseBase64(): string {
  // Real Adobe Swatch Exchange (.ase) binary with 5 studio brand swatches
  const swatches: [string, number, number, number][] = [
    ["Signal Red", 0.882, 0.114, 0.282],
    ["Studio Blue", 0.145, 0.388, 0.922],
    ["Amber Glow", 0.961, 0.62, 0.043],
    ["Mint Leaf", 0.063, 0.725, 0.506],
    ["Obsidian Ink", 0.059, 0.09, 0.165],
  ];
  const chunks: number[] = [];
  const pushU16 = (n: number) => chunks.push((n >> 8) & 0xff, n & 0xff);
  const pushU32 = (n: number) =>
    chunks.push((n >>> 24) & 0xff, (n >>> 16) & 0xff, (n >>> 8) & 0xff, n & 0xff);
  const pushF32 = (f: number) => {
    const tmp = new ArrayBuffer(4);
    new DataView(tmp).setFloat32(0, f, false);
    const b = new Uint8Array(tmp);
    chunks.push(b[0], b[1], b[2], b[3]);
  };
  // Header: "ASEF", version 1.0, block count
  chunks.push(0x41, 0x53, 0x45, 0x46);
  pushU16(1);
  pushU16(0);
  pushU32(swatches.length);
  for (const [label, r, g, b] of swatches) {
    const block: number[] = [];
    const nameLen = label.length + 1;
    block.push((nameLen >> 8) & 0xff, nameLen & 0xff);
    for (let i = 0; i < label.length; i++) {
      const code = label.charCodeAt(i);
      block.push((code >> 8) & 0xff, code & 0xff);
    }
    block.push(0, 0);
    // "RGB " color model
    block.push(0x52, 0x47, 0x42, 0x20);
    const pushBlockF32 = (f: number) => {
      const tmp = new ArrayBuffer(4);
      new DataView(tmp).setFloat32(0, f, false);
      const bytes = new Uint8Array(tmp);
      block.push(bytes[0], bytes[1], bytes[2], bytes[3]);
    };
    pushBlockF32(r);
    pushBlockF32(g);
    pushBlockF32(b);
    block.push(0, 0); // Global color type
    pushU16(0x0001);
    pushU32(block.length);
    for (const byte of block) chunks.push(byte);
  }
  void pushF32;
  return bytesToBase64(new Uint8Array(chunks));
}

function buildSamplePcdText(): string {
  const pts: string[] = [];
  const rings = 6;
  const segs = 10;
  for (let r = 0; r < rings; r++) {
    const phi = (r / (rings - 1)) * (Math.PI * 0.48);
    const y = Math.cos(phi);
    const rad = Math.sin(phi);
    for (let s = 0; s < segs; s++) {
      const theta = (s / segs) * Math.PI * 2;
      const x = Math.cos(theta) * rad;
      const z = Math.sin(theta) * rad;
      pts.push(`${x.toFixed(4)} ${y.toFixed(4)} ${z.toFixed(4)}`);
    }
  }
  return [
    "# .PCD v0.7 - Export2 LiDAR Hemisphere",
    "VERSION 0.7",
    "FIELDS x y z",
    "SIZE 4 4 4",
    "TYPE F F F",
    "COUNT 1 1 1",
    `WIDTH ${pts.length}`,
    "HEIGHT 1",
    `POINTS ${pts.length}`,
    "DATA ascii",
    ...pts,
    "",
  ].join("\n");
}

function buildSampleFitsBase64(): string {
  // Real 2880-byte FITS header + 64x64 16-bit big-endian synthetic nebula + starfield
  const w = 64;
  const h = 64;
  const padCard = (k: string, v: string) => `${k.padEnd(8, " ")}= ${v}`.padEnd(80, " ");
  const cards = [
    padCard("SIMPLE", "                   T"),
    padCard("BITPIX", "                  16"),
    padCard("NAXIS", "                   2"),
    padCard("NAXIS1", `                  ${w}`),
    padCard("NAXIS2", `                  ${h}`),
    padCard("BZERO", "               32768"),
    padCard("BSCALE", "                   1"),
    "END".padEnd(80, " "),
  ].join("");
  const header = new Uint8Array(2880);
  header.fill(0x20);
  header.set(new TextEncoder().encode(cards), 0);

  const rawDataBytes = w * h * 2;
  const paddedDataLen = Math.ceil(rawDataBytes / 2880) * 2880;
  const data = new Uint8Array(paddedDataLen);
  const dv = new DataView(data.buffer);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const dx = (x - w * 0.5) / (w * 0.5);
      const dy = (y - h * 0.5) / (h * 0.5);
      const r2 = dx * dx + dy * dy;
      const nebula = Math.exp(-r2 * 4.5) * 42000 + Math.exp(-((dx + 0.35) ** 2 + (dy - 0.25) ** 2) * 18) * 18000;
      const star = (x * 37 + y * 91) % 137 === 0 ? 58000 : 0;
      const u16 = Math.max(0, Math.min(65535, Math.round(1200 + nebula + star)));
      dv.setInt16((y * w + x) * 2, u16 - 32768, false);
    }
  }
  const out = new Uint8Array(header.length + data.length);
  out.set(header, 0);
  out.set(data, header.length);
  return bytesToBase64(out);
}

function buildSampleMidiBase64(): string {
  // Real Standard MIDI File (C-major synth arpeggio: C4, E4, G4, C5, G4, E4)
  const notes = [60, 64, 67, 72, 67, 64, 60];
  const track: number[] = [];
  for (const n of notes) {
    track.push(0x00, 0x90, n, 100);
    track.push(0x78, 0x80, n, 64);
  }
  track.push(0x00, 0xff, 0x2f, 0x00);
  const out = new Uint8Array(22 + track.length);
  const v = new DataView(out.buffer);
  out.set([0x4d, 0x54, 0x68, 0x64], 0); // MThd
  v.setUint32(4, 6, false);
  v.setUint16(8, 0, false);
  v.setUint16(10, 1, false);
  v.setUint16(12, 480, false);
  out.set([0x4d, 0x54, 0x72, 0x6b], 14); // MTrk
  v.setUint32(18, track.length, false);
  out.set(track, 22);
  return bytesToBase64(out);
}

function buildSampleCafBase64(): string {
  // Real Apple Core Audio Format (.caf) 0.45s 16-bit BE PCM chime
  const sr = 22050;
  const frames = Math.round(sr * 0.45);
  const pcmBytes = frames * 2;
  const out = new Uint8Array(8 + 44 + 16 + pcmBytes);
  const v = new DataView(out.buffer);
  const writeStr = (off: number, s: string) => {
    for (let i = 0; i < s.length; i++) out[off + i] = s.charCodeAt(i);
  };
  writeStr(0, "caff");
  v.setUint16(4, 1, false);
  v.setUint16(6, 0, false);
  writeStr(8, "desc");
  v.setBigInt64(12, BigInt(32), false);
  v.setFloat64(20, sr, false);
  writeStr(28, "lpcm");
  v.setUint32(32, 0, false);
  v.setUint32(36, 2, false);
  v.setUint32(40, 1, false);
  v.setUint32(44, 1, false);
  v.setUint32(48, 16, false);
  writeStr(52, "data");
  v.setBigInt64(56, BigInt(4 + pcmBytes), false);
  v.setUint32(64, 0, false);
  for (let i = 0; i < frames; i++) {
    const t = i / sr;
    const env = Math.min(1, t / 0.015) * Math.exp(-t * 5.2);
    const val = (Math.sin(2 * Math.PI * 523.25 * t) * 0.6 + Math.sin(2 * Math.PI * 783.99 * t) * 0.4) * env;
    v.setInt16(68 + i * 2, Math.round(val * 30000), false);
  }
  return bytesToBase64(out);
}

const SAMPLE_XBM = `#define cursor_width 16
#define cursor_height 16
static unsigned char cursor_bits[] = {
  0x03, 0x00, 0x07, 0x00, 0x0f, 0x00, 0x1f, 0x00,
  0x3f, 0x00, 0x7f, 0x00, 0xff, 0x00, 0xff, 0x01,
  0xff, 0x03, 0xff, 0x07, 0x7f, 0x00, 0x77, 0x00,
  0xe3, 0x00, 0xe0, 0x00, 0xc0, 0x01, 0x80, 0x01
};
`;

function buildSampleY4mBase64(): string {
  const w = 160;
  const h = 96;
  const cw = w / 2;
  const ch = h / 2;
  const frames = 10;
  const header = new TextEncoder().encode(`YUV4MPEG2 W${w} H${h} F12:1 Ip A1:1 C420jpeg\n`);
  const frameTag = new TextEncoder().encode("FRAME\n");
  const frameSize = w * h + cw * ch * 2;
  const out = new Uint8Array(header.length + frames * (frameTag.length + frameSize));
  out.set(header, 0);
  let off = header.length;
  for (let f = 0; f < frames; f++) {
    out.set(frameTag, off);
    off += frameTag.length;
    const t = f / frames;
    const cx = Math.round(32 + t * 96);
    const cy = Math.round(48 + Math.sin(t * Math.PI * 2) * 20);
    const yStart = off;
    const uStart = yStart + w * h;
    const vStart = uStart + cw * ch;
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const dx = x - cx;
        const dy = y - cy;
        const inOrb = dx * dx + dy * dy < 22 * 22;
        const r = inOrb ? 249 : Math.round(14 + (x / w) * 32);
        const g = inOrb ? 115 : Math.round(18 + (y / h) * 44);
        const b = inOrb ? 22 : Math.round(34 + ((x + y) / (w + h)) * 78);
        const yv = Math.max(0, Math.min(255, Math.round(0.299 * r + 0.587 * g + 0.114 * b)));
        out[yStart + y * w + x] = yv;
        if ((y & 1) === 0 && (x & 1) === 0) {
          const ci = (y >> 1) * cw + (x >> 1);
          out[uStart + ci] = Math.max(0, Math.min(255, Math.round(-0.1687 * r - 0.3313 * g + 0.5 * b + 128)));
          out[vStart + ci] = Math.max(0, Math.min(255, Math.round(0.5 * r - 0.4187 * g - 0.0813 * b + 128)));
        }
      }
    }
    off += frameSize;
  }
  return bytesToBase64(out);
}

const SAMPLE_SRT = `1
00:00:00,400 --> 00:00:02,600
[upbeat synth] Export once. Ship every format.

2
00:00:02,400 --> 00:00:05,200
<i>Pure Rust video, audio, 3D, vector, and broadcast subtitles with zero boilerplate.</i>

3
00:00:05,500 --> 00:00:08,100
Convert SRT, WebVTT, ASS, TTML, and CEA-608 SCC in milliseconds.
`;

const SAMPLE_MARKDOWN = `# Export2 Launch Handbook

Deterministic local media and publishing pipelines in pure Rust and WebAssembly.

- 120 core formats across photo, video, audio, 3D, vector, and documents
- Zero unsafe Rust, zero cloud upload, instant Web Worker execution

---

## Prepress & Photo Workflows

Develop Camera RAW files, strip private GPS tags while keeping copyright rights, and export CMYK PDF/TIFF.

> Tip: Slice pages, stamp watermarks, or convert this guide directly to PDF, EPUB 3.0, DOCX, PPTX, or RTF.

---

## Automation CLI

\`\`\`bash
export2 doc product-handbook.md -o handbook.pdf --watermark "DRAFT"
export2 doc deck.pptx -o slim.pptx --compress-images --strip-metadata
\`\`\`
`;

function buildSampleDngBase64(): string {
  // Valid little-endian Adobe DNG (96x64 RGB) with real EXIF Make/Model/ISO/f-stop/shutter/focal + GPS tags
  const w = 96;
  const h = 64;
  const rgb = new Uint8Array(w * h * 3);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 3;
      const nx = x / (w - 1);
      const ny = y / (h - 1);
      const sun = Math.hypot(nx - 0.68, ny - 0.32);
      const ridge = 0.56 + 0.1 * Math.sin(nx * 9.0) + 0.05 * Math.cos(nx * 21.0);
      if (ny > ridge) {
        const shade = 0.25 + 0.35 * (1 - (ny - ridge) / (1 - ridge));
        rgb[i] = Math.round(28 * shade);
        rgb[i + 1] = Math.round(42 * shade);
        rgb[i + 2] = Math.round(64 * shade);
      } else {
        const glow = Math.max(0, 1 - sun * 2.4);
        rgb[i] = Math.min(255, Math.round(42 + ny * 175 + glow * 130));
        rgb[i + 1] = Math.min(255, Math.round(68 + ny * 92 + glow * 110));
        rgb[i + 2] = Math.min(255, Math.round(138 - ny * 52 + glow * 40));
      }
    }
  }

  const enc = new TextEncoder();
  const zStr = (s: string) => enc.encode(`${s}\0`);
  const makeB = zStr("Leica");
  const modelB = zStr("Q3");
  const swB = zStr("Export2 Sample DNG");
  const dtB = zStr("2026:05:14 18:42:10");
  const artistB = zStr("Studio Lens");
  const copyB = zStr("Copyright 2026 Studio");

  // Main IFD0 (20 entries), Exif Sub-IFD (4 entries), GPS Sub-IFD (4 entries)
  const ifd0Off = 8;
  const ifd0Count = 20;
  const ifd0Size = 2 + ifd0Count * 12 + 4;
  const exifCount = 4;
  const exifOff = ifd0Off + ifd0Size;
  const exifSize = 2 + exifCount * 12 + 4;
  const gpsCount = 4;
  const gpsOff = exifOff + exifSize;
  const gpsSize = 2 + gpsCount * 12 + 4;
  const extraBase = gpsOff + gpsSize;

  const extraChunks: Uint8Array[] = [];
  let extraLen = 0;
  const pushExtra = (chunk: Uint8Array): number => {
    const off = extraBase + extraLen;
    extraChunks.push(chunk);
    extraLen += chunk.length;
    if (extraLen % 2 === 1) {
      extraChunks.push(new Uint8Array([0]));
      extraLen += 1;
    }
    return off;
  };
  const pushRat = (num: number, den: number): number => {
    const b = new Uint8Array(8);
    const dv = new DataView(b.buffer);
    dv.setUint32(0, num, true);
    dv.setUint32(4, den, true);
    return pushExtra(b);
  };
  const pushDms = (deg: number, min: number, sec100: number): number => {
    const b = new Uint8Array(24);
    const dv = new DataView(b.buffer);
    dv.setUint32(0, deg, true);
    dv.setUint32(4, 1, true);
    dv.setUint32(8, min, true);
    dv.setUint32(12, 1, true);
    dv.setUint32(16, sec100, true);
    dv.setUint32(20, 100, true);
    return pushExtra(b);
  };

  const bpsOff = pushExtra(new Uint8Array([8, 0, 8, 0, 8, 0]));
  const makeOff = pushExtra(makeB);
  const swOff = pushExtra(swB);
  const dtOff = pushExtra(dtB);
  const artistOff = pushExtra(artistB);
  const copyOff = pushExtra(copyB);
  const expOff = pushRat(1, 250);
  const fnumOff = pushRat(20, 10);
  const flOff = pushRat(280, 10);
  const latOff = pushDms(37, 46, 2964);
  const lonOff = pushDms(122, 25, 984);
  const pixelOff = extraBase + extraLen;

  const total = pixelOff + rgb.length;
  const buf = new Uint8Array(total);
  const dv = new DataView(buf.buffer);
  buf[0] = 0x49;
  buf[1] = 0x49;
  dv.setUint16(2, 42, true);
  dv.setUint32(4, ifd0Off, true);

  let pos = ifd0Off;
  const writeIfd = (entries: [number, number, number, number][]) => {
    dv.setUint16(pos, entries.length, true);
    pos += 2;
    for (const [tag, typ, cnt, val] of entries) {
      dv.setUint16(pos, tag, true);
      dv.setUint16(pos + 2, typ, true);
      dv.setUint32(pos + 4, cnt, true);
      dv.setUint32(pos + 8, val, true);
      pos += 12;
    }
    dv.setUint32(pos, 0, true);
    pos += 4;
  };

  const inlineStr = (b: Uint8Array) =>
    (b[0] ?? 0) | ((b[1] ?? 0) << 8) | ((b[2] ?? 0) << 16) | ((b[3] ?? 0) << 24);

  // IFD0 (20 entries, strictly ascending tags)
  writeIfd([
    [0x00fe, 4, 1, 0],
    [0x0100, 4, 1, w],
    [0x0101, 4, 1, h],
    [0x0102, 3, 3, bpsOff],
    [0x0103, 3, 1, 1],
    [0x0106, 3, 1, 2],
    [0x010f, 2, makeB.length, makeOff],
    [0x0110, 2, modelB.length, inlineStr(modelB)],
    [0x0111, 4, 1, pixelOff],
    [0x0112, 3, 1, 1],
    [0x0115, 3, 1, 3],
    [0x0116, 4, 1, h],
    [0x0117, 4, 1, rgb.length],
    [0x0131, 2, swB.length, swOff],
    [0x0132, 2, dtB.length, dtOff],
    [0x013b, 2, artistB.length, artistOff],
    [0x8298, 2, copyB.length, copyOff],
    [0x8769, 4, 1, exifOff],
    [0x8825, 4, 1, gpsOff],
    [0xc612, 1, 4, 1 | (4 << 8)], // DNGVersion 1.4.0.0
  ]);

  // Exif Sub-IFD (4 entries)
  writeIfd([
    [0x829a, 5, 1, expOff], // ExposureTime 1/250s
    [0x829d, 5, 1, fnumOff], // FNumber f/2.0
    [0x8827, 3, 1, 200], // ISO 200
    [0x920a, 5, 1, flOff], // FocalLength 28mm
  ]);

  // GPS Sub-IFD (4 entries: 37.7749 N, 122.4194 W)
  writeIfd([
    [0x0001, 2, 2, inlineStr(zStr("N"))],
    [0x0002, 5, 3, latOff],
    [0x0003, 2, 2, inlineStr(zStr("W"))],
    [0x0004, 5, 3, lonOff],
  ]);

  let cursor = extraBase;
  for (const chunk of extraChunks) {
    buf.set(chunk, cursor);
    cursor += chunk.length;
  }
  buf.set(rgb, pixelOff);
  return bytesToBase64(buf);
}

let cachedSamples: SampleAsset[] | null = null;

export function getSampleAssets(): SampleAsset[] {
  if (cachedSamples) return cachedSamples;
  const pngB64 = buildSamplePngBase64();
  cachedSamples = [
    {
      id: "sample-svg",
      label: "Mark SVG",
      name: "brand-mark.svg",
      kindLabel: "SVG · 3 layers",
      bytesBase64: utf8ToBase64(SAMPLE_SVG),
    },
    ...(pngB64
      ? [
          {
            id: "sample-png",
            label: "Badge PNG",
            name: "product-badge.png",
            kindLabel: "PNG · 256×256",
            bytesBase64: pngB64,
          },
        ]
      : []),
    {
      id: "sample-lottie",
      label: "Lottie",
      name: "pulse-ring.json",
      kindLabel: "Lottie · 60 fps",
      bytesBase64: utf8ToBase64(SAMPLE_LOTTIE),
    },
    {
      id: "sample-glb",
      label: "Hero GLB",
      name: "hero-badge.glb",
      kindLabel: "GLB · 3D mesh",
      bytesBase64: buildSampleGlbBase64(),
    },
    {
      id: "sample-wav",
      label: "Synth WAV",
      name: "synth-chord.wav",
      kindLabel: "WAV · 0.65s PCM",
      bytesBase64: buildSampleWavBase64(),
    },
    {
      id: "sample-caf",
      label: "Apple CAF",
      name: "chime.caf",
      kindLabel: "CAF · Core Audio",
      bytesBase64: buildSampleCafBase64(),
    },
    {
      id: "sample-midi",
      label: "MIDI Synth",
      name: "melody.mid",
      kindLabel: "MID · 7 notes",
      bytesBase64: buildSampleMidiBase64(),
    },
    {
      id: "sample-ase",
      label: "Palette ASE",
      name: "studio-palette.ase",
      kindLabel: "ASE · 5 swatches",
      bytesBase64: buildSampleAseBase64(),
    },
    {
      id: "sample-pcd",
      label: "LiDAR PCD",
      name: "lidar-dome.pcd",
      kindLabel: "PCD · 60 pts",
      bytesBase64: utf8ToBase64(buildSamplePcdText()),
    },
    {
      id: "sample-fits",
      label: "Astro FITS",
      name: "nebula-16bit.fits",
      kindLabel: "FITS · 16-bit",
      bytesBase64: buildSampleFitsBase64(),
    },
    {
      id: "sample-xbm",
      label: "Cursor XBM",
      name: "cursor.xbm",
      kindLabel: "XBM · 16×16 1-bit",
      bytesBase64: utf8ToBase64(SAMPLE_XBM),
    },
    {
      id: "sample-hdr",
      label: "Skybox HDR",
      name: "studio-skybox.hdr",
      kindLabel: "HDR · 32-bit",
      bytesBase64: buildSampleHdrBase64(),
    },
    {
      id: "sample-ply",
      label: "Scan PLY",
      name: "pyramid-scan.ply",
      kindLabel: "PLY · 3D scan",
      bytesBase64: utf8ToBase64(SAMPLE_PLY),
    },
    {
      id: "sample-ttf",
      label: "Font TTF",
      name: "export2-display.ttf",
      kindLabel: "TTF · 128 glyphs",
      bytesBase64: buildSampleTtfBase64(),
    },
    {
      id: "sample-y4m",
      label: "Video Y4M",
      name: "motion-reel.y4m",
      kindLabel: "Y4M · 10 frames",
      bytesBase64: buildSampleY4mBase64(),
    },
    {
      id: "sample-srt",
      label: "Subtitles SRT",
      name: "launch-captions.srt",
      kindLabel: "SRT · 3 cues",
      bytesBase64: utf8ToBase64(SAMPLE_SRT),
    },
    {
      id: "sample-dng",
      label: "RAW DNG",
      name: "studio-shot.dng",
      kindLabel: "DNG · EXIF + GPS",
      bytesBase64: buildSampleDngBase64(),
    },
    {
      id: "sample-md",
      label: "Guide MD",
      name: "product-handbook.md",
      kindLabel: "MD · 3 pages",
      bytesBase64: utf8ToBase64(SAMPLE_MARKDOWN),
    },
    {
      id: "sample-rtf",
      label: "Brief RTF",
      name: "release-brief.rtf",
      kindLabel: "RTF · 2 pages + author",
      bytesBase64: utf8ToBase64(
        "{\\rtf1\\ansi\\deff0{\\info{\\title Export2 Release Brief}{\\author Editorial Desk}}\n" +
          "{\\b\\fs32 Export2 Release Brief}\\par\n" +
          "\\fs22 Pure-Rust publishing pipeline across PDF, DOCX, PPTX, EPUB 3.0, Markdown, and RTF.\\par\n" +
          "\\fs22 - Zero LibreOffice or headless browser dependencies\\par\n" +
          "\\fs22 - In-place OOXML and PDF JPEG stream slimming\\par\n" +
          "\\page\n" +
          "{\\b\\fs28 Distribution Checklist}\\par\n" +
          "\\fs22 Strip editorial author metadata and stamp diagonal review watermarks before sharing.\\par\n}",
      ),
    },
    {
      id: "sample-csv",
      label: "Sales CSV",
      name: "sales-metrics.csv",
      kindLabel: "CSV · 6 rows + PII",
      bytesBase64: utf8ToBase64(
        "id,customer,email,phone,region,revenue\n" +
          "101,Alice Park,alice@acme.io,+1-555-234-5678,US,4800\n" +
          "102,Bob Silva,bob@beta.dev,+1-555-876-5432,EU,2150\n" +
          "102,Bob Silva,bob@beta.dev,+1-555-876-5432,EU,2150\n" +
          "103,Cara Lin,cara@gamma.org,+1-555-345-6789,APAC,9420\n" +
          "104,David Cho,david@delta.ai,+1-555-901-2345,US,6310\n" +
          "105,Elena Cruz,elena@omega.co,+1-555-678-9012,EU,3890\n",
      ),
    },
    {
      id: "sample-jsonl",
      label: "Events JSONL",
      name: "events-feed.jsonl",
      kindLabel: "JSONL · 4 events + IP",
      bytesBase64: utf8ToBase64(
        '{"event_id":"ev_1","action":"signup","user_ip":"192.168.14.8","description":"organic","latency_ms":42}\n' +
          '{"event_id":"ev_2","action":"export","user_ip":"10.0.4.21","description":"xlsx_batch","latency_ms":19}\n' +
          '{"event_id":"ev_3","action":"export","user_ip":"172.16.8.4","description":"pdf_merge","latency_ms":31}\n' +
          '{"event_id":"ev_4","action":"audit","user_ip":"192.168.14.9","description":"pii_scan","latency_ms":12}\n',
      ),
    },
    {
      id: "sample-xcstrings",
      label: "Catalog XCSTRINGS",
      name: "app-catalog.xcstrings",
      kindLabel: "XCSTRINGS · 3 locales",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            sourceLanguage: "en",
            version: "1.0",
            strings: {
              "nav.home": {
                comment: "Primary home tab label",
                localizations: {
                  en: { stringUnit: { state: "translated", value: "Home" } },
                  fr: { stringUnit: { state: "translated", value: "Accueil" } },
                  es: { stringUnit: { state: "translated", value: "Inicio" } },
                },
              },
              "welcome.greeting": {
                comment: "Hero greeting banner",
                localizations: {
                  en: { stringUnit: { state: "translated", value: "Welcome back, %@!" } },
                  fr: { stringUnit: { state: "translated", value: "Bon retour, %@ !" } },
                  es: { stringUnit: { state: "new", value: "" } },
                },
              },
              "export.count": {
                comment: "Export summary badge",
                localizations: {
                  en: { stringUnit: { state: "translated", value: "Exported %lld files to %@" } },
                  fr: { stringUnit: { state: "translated", value: "%lld fichiers exportes" } },
                  es: { stringUnit: { state: "translated", value: "%lld archivos exportados a %@" } },
                },
              },
              "action.cancel": {
                comment: "Dismiss button",
                localizations: {
                  en: { stringUnit: { state: "translated", value: "Cancel" } },
                  fr: { stringUnit: { state: "translated", value: "Annuler" } },
                  es: { stringUnit: { state: "translated", value: "Cancelar" } },
                },
              },
            },
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-env",
      label: "Config ENV",
      name: "deploy.env",
      kindLabel: "ENV · secrets audit",
      bytesBase64: utf8ToBase64(
        "# Production deployment configuration\n" +
          "APP_NAME=export2-studio\n" +
          "APP_REGION=us-west-2\n" +
          "LOG_LEVEL=info\n" +
          "TOKEN_TTL_SECS=3600\n" +
          "STRIPE_SECRET_KEY=sk_live_demo9876543210abcdef\n" +
          "DATABASE_URL=postgres://admin:supersecret@db.internal:5432/export2\n",
      ),
    },
    {
      id: "sample-ics",
      label: "Schedule ICS",
      name: "release-schedule.ics",
      kindLabel: "ICS · recurring events",
      bytesBase64: utf8ToBase64(
        "BEGIN:VCALENDAR\r\n" +
          "VERSION:2.0\r\n" +
          "PRODID:-//Export2//Release Calendar//EN\r\n" +
          "BEGIN:VEVENT\r\n" +
          "UID:e2-standup@export2\r\n" +
          "DTSTART;TZID=America/New_York:20260601T093000\r\n" +
          "DTEND;TZID=America/New_York:20260601T100000\r\n" +
          "RRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR\r\n" +
          "SUMMARY:Export2 Release Sync\r\n" +
          "LOCATION:Studio Room A\r\n" +
          "END:VEVENT\r\n" +
          "BEGIN:VEVENT\r\n" +
          "UID:e2-launch@export2\r\n" +
          "DTSTART:20260615T160000Z\r\n" +
          "DTEND:20260615T173000Z\r\n" +
          "SUMMARY:Export2 v0.2 Public Ship\r\n" +
          "LOCATION:Global Livestream\r\n" +
          "END:VEVENT\r\n" +
          "END:VCALENDAR\r\n",
      ),
    },
    {
      id: "sample-geojson",
      label: "Map GeoJSON",
      name: "bay-trail.geojson",
      kindLabel: "GeoJSON · 4 features",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            type: "FeatureCollection",
            name: "SF Bay Trail & Parklands",
            features: [
              {
                type: "Feature",
                properties: { name: "Presidio Loop", category: "park", surface: "paved" },
                geometry: {
                  type: "Polygon",
                  coordinates: [
                    [
                      [-122.478212345678, 37.801234567891],
                      [-122.456112345678, 37.804834567891],
                      [-122.452412345678, 37.789534567891],
                      [-122.476512345678, 37.787934567891],
                      [-122.478212345678, 37.801234567891],
                    ],
                  ],
                },
              },
              {
                type: "Feature",
                properties: { name: "Embarcadero Bikeway", category: "trail", difficulty: "easy" },
                geometry: {
                  type: "LineString",
                  coordinates: [
                    [-122.4771, 37.8085, 8.0],
                    [-122.4642, 37.8069, 6.5],
                    [-122.4488, 37.8058, 5.2],
                    [-122.4325, 37.8062, 4.0],
                    [-122.4162, 37.8074, 3.8],
                    [-122.3936, 37.7955, 3.1],
                  ],
                },
              },
              {
                type: "Feature",
                properties: { name: "Crissy Field Overlook", category: "waypoint" },
                geometry: { type: "Point", coordinates: [-122.4648, 37.8041, 11.4] },
              },
              {
                type: "Feature",
                properties: { name: "Ferry Building", category: "waypoint" },
                geometry: { type: "Point", coordinates: [-122.3935, 37.7956, 4.2] },
              },
            ],
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-gpx",
      label: "Track GPX",
      name: "ridge-run.gpx",
      kindLabel: "GPX 1.1 · elevation",
      bytesBase64: utf8ToBase64(
        '<?xml version="1.0" encoding="UTF-8"?>\n' +
          '<gpx version="1.1" creator="Export2" xmlns="http://www.topografix.com/GPX/1/1">\n' +
          "  <metadata><name>Marin Headlands Ridge Run</name></metadata>\n" +
          '  <wpt lat="37.8271" lon="-122.4995"><ele>280.5</ele><name>Hawk Hill Summit</name></wpt>\n' +
          "  <trk>\n" +
          "    <name>Ridge Loop</name>\n" +
          "    <trkseg>\n" +
          '      <trkpt lat="37.8324" lon="-122.4796"><ele>62.0</ele><time>2026-06-15T07:00:00Z</time></trkpt>\n' +
          '      <trkpt lat="37.8301" lon="-122.4872"><ele>148.2</ele><time>2026-06-15T07:08:00Z</time></trkpt>\n' +
          '      <trkpt lat="37.8271" lon="-122.4995"><ele>280.5</ele><time>2026-06-15T07:19:00Z</time></trkpt>\n' +
          '      <trkpt lat="37.8235" lon="-122.5078"><ele>195.0</ele><time>2026-06-15T07:28:00Z</time></trkpt>\n' +
          '      <trkpt lat="37.8268" lon="-122.5224"><ele>44.0</ele><time>2026-06-15T07:40:00Z</time></trkpt>\n' +
          "    </trkseg>\n" +
          "  </trk>\n" +
          "</gpx>\n",
      ),
    },
    {
      id: "sample-kml",
      label: "Earth KML",
      name: "coastal-zones.kml",
      kindLabel: "KML 2.2 · gx:Track + hole",
      bytesBase64: utf8ToBase64(
        '<?xml version="1.0" encoding="UTF-8"?>\n' +
          '<kml xmlns="http://www.opengis.net/kml/2.2" xmlns:gx="http://www.google.com/kml/ext/2.2">\n' +
          "<Document>\n" +
          "  <name>Golden Gate Marine &amp; Trail Zones</name>\n" +
          "  <Placemark>\n" +
          "    <name>Coastal Sanctuary</name>\n" +
          '    <ExtendedData><Data name="zone"><value>protected</value></Data></ExtendedData>\n' +
          "    <Polygon>\n" +
          "      <outerBoundaryIs><LinearRing><coordinates>-122.52,37.80 -122.48,37.80 -122.48,37.84 -122.52,37.84 -122.52,37.80</coordinates></LinearRing></outerBoundaryIs>\n" +
          "      <innerBoundaryIs><LinearRing><coordinates>-122.51,37.81 -122.51,37.82 -122.49,37.82 -122.49,37.81 -122.51,37.81</coordinates></LinearRing></innerBoundaryIs>\n" +
          "    </Polygon>\n" +
          "  </Placemark>\n" +
          "  <Placemark>\n" +
          "    <name>Headlands Flight Track</name>\n" +
          "    <gx:Track>\n" +
          "      <when>2026-06-15T08:00:00Z</when>\n" +
          "      <gx:coord>-122.518 37.812 120.5</gx:coord>\n" +
          "      <gx:coord>-122.502 37.824 245.0</gx:coord>\n" +
          "      <gx:coord>-122.484 37.831 180.2</gx:coord>\n" +
          "    </gx:Track>\n" +
          "  </Placemark>\n" +
          "</Document>\n" +
          "</kml>\n",
      ),
    },
    {
      id: "sample-fasta",
      label: "DNA FASTA",
      name: "crispr-locus.fasta",
      kindLabel: "FASTA · 3 sequences",
      bytesBase64: utf8ToBase64(
        ">egfp_cds Enhanced GFP synthetic coding exon\n" +
          "ATGGTGAGCAAGGGCGAGGAGCTGTTCACCGGGGTGGTGCCCATCCTGGTCGAGCTGGAC\n" +
          "GGCGACGTAAACGGCCACAAGTTCAGCGTGTCCGGCGAGGGCGAGGGCGATGCCACCTAC\n" +
          ">crispr_gRNA_1 Cas9 target spacer locus\n" +
          "GGAATCCCTTCTGCAGCACCTGGTTTTAGAGCTAGAAATAGCAAGTTAAAATAAGGCTAG\n" +
          ">promoter_pCMV Minimal CMV promoter element\n" +
          "TAGGCGTGTACGGTGGGAGGTCTATATAAGCAGAGCTGGTTTAGTGAACCGTCAGATCCG\n",
      ),
    },
    {
      id: "sample-fastq",
      label: "Reads FASTQ",
      name: "illumina-reads.fastq",
      kindLabel: "FASTQ · Phred+33",
      bytesBase64: utf8ToBase64(
        "@READ_001 lane=1 tile=1101\n" +
          "ATGGTGAGCAAGGGCGAGGAGCTGTTCACCGGGGTGGTGCCCATNNNN\n" +
          "+\n" +
          "IIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIHHFFDD??55####\n" +
          "@READ_002 lane=1 tile=1102\n" +
          "GGAATCCCTTCTGCAGCACCTGGTTTTAGAGCTAGAAATAGCAAGTAA\n" +
          "+\n" +
          "##$$IIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIHHFF##\n" +
          "@READ_003 lane=1 tile=1103\n" +
          "TAGGCGTGTACGGTGGGAGGTCTATATAAGCAGAGCTGGTTTAGTGAA\n" +
          "+\n" +
          "IIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIIII\n",
      ),
    },
    {
      id: "sample-pdb",
      label: "Protein PDB",
      name: "mini-helix.pdb",
      kindLabel: "PDB · 3D structure + HOH",
      bytesBase64: utf8ToBase64(
        "HEADER    SYNTHETIC ALPHA HELIX PEPTIDE           25-DEC-26   E2HL\n" +
          "TITLE     MINI TRI-PEPTIDE ALA-GLY-CYS WITH SOLVENT WATER\n" +
          "ATOM      1  N   ALA A   1       0.000   0.000   0.000  1.00 12.00           N\n" +
          "ATOM      2  CA  ALA A   1       1.458   0.000   0.000  1.00 11.50           C\n" +
          "ATOM      3  C   ALA A   1       2.009   1.420   0.000  1.00 11.20           C\n" +
          "ATOM      4  O   ALA A   1       1.251   2.390   0.000  1.00 13.10           O\n" +
          "ATOM      5  CB  ALA A   1       1.986  -0.760  -1.215  1.00 14.00           C\n" +
          "ATOM      6  N   GLY A   2       3.328   1.540   0.000  1.00 10.80           N\n" +
          "ATOM      7  CA  GLY A   2       3.960   2.852   0.000  1.00 10.40           C\n" +
          "ATOM      8  C   GLY A   2       5.475   2.760   0.000  1.00 10.20           C\n" +
          "ATOM      9  O   GLY A   2       6.120   1.710   0.000  1.00 12.40           O\n" +
          "ATOM     10  N   CYS A   3       6.040   3.960   0.000  1.00 11.00           N\n" +
          "ATOM     11  CA  CYS A   3       7.492   4.060   0.000  1.00 11.30           C\n" +
          "ATOM     12  CB  CYS A   3       8.020   5.490   0.250  1.00 13.80           C\n" +
          "ATOM     13  SG  CYS A   3       9.810   5.620   0.410  1.00 15.20           S\n" +
          "HETATM   14  O   HOH A 101       3.200  -2.400   1.650  1.00 28.00           O\n" +
          "END\n",
      ),
    },
    {
      id: "sample-sdf",
      label: "Caffeine SDF",
      name: "caffeine.sdf",
      kindLabel: "SDF V2000 · C8H10N4O2",
      bytesBase64: utf8ToBase64(
        "Caffeine\n" +
          "  Export2 3D\n" +
          "\n" +
          " 14 15  0  0  0  0  0  0  0  0999 V2000\n" +
          "   -1.3180    0.5430    0.0000 N   0  0  0  0  0  0  0  0  0  0  0  0\n" +
          "   -0.0560    1.1320    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n" +
          "    1.0450    0.2640    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n" +
          "    0.8560   -1.1020    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n" +
          "   -0.4120   -1.6820    0.0000 N   0  0  0  0  0  0  0  0  0  0  0  0\n" +
          "   -1.5080   -0.8440    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n" +
          "    2.3920    0.5340    0.0000 N   0  0  0  0  0  0  0  0  0  0  0  0\n" +
          "    2.9780   -0.6740    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n" +
          "    2.0660   -1.6920    0.0000 N   0  0  0  0  0  0  0  0  0  0  0  0\n" +
          "    0.1020    2.3600    0.0000 O   0  0  0  0  0  0  0  0  0  0  0  0\n" +
          "   -2.6480   -1.3040    0.0000 O   0  0  0  0  0  0  0  0  0  0  0  0\n" +
          "   -2.4660    1.4480    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n" +
          "   -0.6020   -3.1360    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n" +
          "    3.0840    1.8160    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n" +
          "  1  2  1  0  0  0  0\n" +
          "  2  3  1  0  0  0  0\n" +
          "  3  4  2  0  0  0  0\n" +
          "  4  5  1  0  0  0  0\n" +
          "  5  6  1  0  0  0  0\n" +
          "  6  1  1  0  0  0  0\n" +
          "  3  7  1  0  0  0  0\n" +
          "  7  8  1  0  0  0  0\n" +
          "  8  9  2  0  0  0  0\n" +
          "  9  4  1  0  0  0  0\n" +
          "  2 10  2  0  0  0  0\n" +
          "  6 11  2  0  0  0  0\n" +
          "  1 12  1  0  0  0  0\n" +
          "  5 13  1  0  0  0  0\n" +
          "  7 14  1  0  0  0  0\n" +
          "M  END\n" +
          "> <PUBCHEM_CID>\n" +
          "2519\n\n" +
          "> <SMILES>\n" +
          "CN1C=NC2=C1C(=O)N(C(=O)N2C)C\n\n" +
          "$$$$\n",
      ),
    },
    {
      id: "sample-biovcf",
      label: "Variants VCF",
      name: "egfr-panel.bio.vcf",
      kindLabel: "BioVCF 4.2 · 4 variants",
      bytesBase64: utf8ToBase64(
        "##fileformat=VCFv4.2\n" +
          "##source=Export2ClinicalDemo\n" +
          "#CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\n" +
          "chr7\t55181378\trs121434568\tC\tT\t99.4\tPASS\tGENE=EGFR;AA=T790M;DP=148\n" +
          "chr7\t55191822\trs121434569\tT\tG\t87.2\tPASS\tGENE=EGFR;AA=L858R;DP=112\n" +
          "chr7\t55174772\tCOSM6223\tGGAATTAAGAGAAGC\tG\t64.0\tPASS\tGENE=EGFR;EXON=19DEL;DP=86\n" +
          "chr12\t25245350\trs121913529\tC\tA\t14.5\tLowQual\tGENE=KRAS;AA=G12C;DP=9\n",
      ),
    },
    {
      id: "sample-dxf",
      label: "CAD Bracket DXF",
      name: "servo-bracket.dxf",
      kindLabel: "DXF R12 · 3 layers",
      bytesBase64: utf8ToBase64(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n" +
          "0\nSECTION\n2\nENTITIES\n" +
          "0\nLWPOLYLINE\n8\nOutline\n90\n4\n70\n1\n10\n0\n20\n0\n10\n80\n20\n0\n10\n80\n20\n45\n10\n0\n20\n45\n" +
          "0\nCIRCLE\n8\nHoles\n10\n10\n20\n10\n40\n2.2\n" +
          "0\nCIRCLE\n8\nHoles\n10\n70\n20\n10\n40\n2.2\n" +
          "0\nCIRCLE\n8\nHoles\n10\n70\n20\n35\n40\n2.2\n" +
          "0\nCIRCLE\n8\nHoles\n10\n10\n20\n35\n40\n2.2\n" +
          "0\nCIRCLE\n8\nBore\n10\n40\n20\n22.5\n40\n12\n" +
          "0\nTEXT\n8\nNotes\n10\n14\n20\n41\n40\n2.5\n1\nM4 MOUNTING BRACKET (AL-6061)\n" +
          "0\nENDSEC\n0\nEOF\n",
      ),
    },
    {
      id: "sample-gcode",
      label: "CNC Toolpath",
      name: "pocket-mill.gcode",
      kindLabel: "G-Code · CNC 2.5D",
      bytesBase64: utf8ToBase64(
        "; Export2 G-Code - Aluminum Pocket Mill\n" +
          "G21\nG90\nM3 S14000\n" +
          ";LAYER:Roughing\n" +
          "G0 Z5.0\nG0 X60.0 Y40.0\nG1 Z-1.5 F400\nG1 X10.0 Y40.0 F900\nG1 X10.0 Y10.0\nG1 X60.0 Y10.0\nG1 X60.0 Y40.0\n" +
          ";LAYER:Boss\n" +
          "G0 Z5.0\nG0 X45.0 Y25.0\nG1 Z-1.5 F400\nG3 X45.0 Y25.0 I-10.0 J0.0 F800\n" +
          "G0 Z5.0\nG0 X15.0 Y15.0\nG1 Z-3.0 F300\nG0 Z5.0\nG0 X55.0 Y35.0\nG1 Z-3.0 F300\n" +
          "G0 Z5.0\nM5\nM30\n",
      ),
    },
    {
      id: "sample-gerber",
      label: "PCB Gerber",
      name: "sensor-top.gbr",
      kindLabel: "Gerber X2 · F.Cu",
      bytesBase64: utf8ToBase64(
        "G04 Export2 Demo PCB Top Copper*\n" +
          "%TF.FileFunction,Copper,L1,Top*%\n" +
          "%FSLAX46Y46*%\n%MOMM*%\n" +
          "%ADD10C,0.2500*%\n%ADD11R,1.6000X1.2000*%\n%ADD12C,1.4000*%\n" +
          "G36*\nX2000000Y2000000D02*\nX18000000Y2000000D01*\nX18000000Y10000000D01*\nX2000000Y10000000D01*\nX2000000Y2000000D01*\nG37*\n" +
          "D11*\nX5000000Y14000000D03*\nX10000000Y14000000D03*\nX15000000Y14000000D03*\n" +
          "D12*\nX5000000Y22000000D03*\nX15000000Y22000000D03*\n" +
          "D10*\nG01*\nX5000000Y14000000D02*\nX5000000Y22000000D01*\nX15000000Y22000000D01*\nX15000000Y14000000D01*\n" +
          "M02*\n",
      ),
    },
    {
      id: "sample-excellon",
      label: "PCB Drill",
      name: "sensor-board.drl",
      kindLabel: "Excellon · 6 holes",
      bytesBase64: utf8ToBase64(
        "M48\n; Sensor Board NC Drill\nMETRIC,TZ\n" +
          "T01C0.400\nT02C1.000\nT03C3.200\n%\nG90\nG05\n" +
          "T01\nX8.000Y16.000\nX12.000Y16.000\n" +
          "T02\nX5.000Y22.000\nX15.000Y22.000\n" +
          "T03\nX2.500Y2.500\nX17.500Y22.500\n" +
          "T0\nM30\n",
      ),
    },
    {
      id: "sample-kicad",
      label: "KiCad PCB",
      name: "esp-breakout.kicad_pcb",
      kindLabel: "KiCad · PCB Layout",
      bytesBase64: utf8ToBase64(
        "(kicad_pcb (version 20240108) (generator \"export2\")\n" +
          "  (title_block (title \"ESP32-S3 Sensor Breakout\"))\n" +
          "  (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))\n" +
          "  (gr_rect (start 0 0) (end 42 26) (layer \"Edge.Cuts\") (width 0.15))\n" +
          "  (segment (start 6 8) (end 18 8) (width 0.25) (layer \"F.Cu\") (net 1))\n" +
          "  (segment (start 18 8) (end 24 14) (width 0.25) (layer \"F.Cu\") (net 1))\n" +
          "  (segment (start 24 14) (end 36 14) (width 0.30) (layer \"B.Cu\") (net 1))\n" +
          "  (via (at 24 14) (size 0.8) (drill 0.4) (layers \"F.Cu\" \"B.Cu\") (net 1))\n" +
          "  (via (at 12 20) (size 0.8) (drill 0.4) (layers \"F.Cu\" \"B.Cu\") (net 2))\n" +
          "  (footprint \"Header_1x4\" (layer \"F.Cu\") (at 6 8)\n" +
          "    (pad \"1\" thru_hole circle (at 0 0) (size 1.7 1.7) (drill 1.0) (layers \"F.Cu\"))\n" +
          "    (pad \"2\" thru_hole circle (at 0 2.54) (size 1.7 1.7) (drill 1.0) (layers \"F.Cu\"))\n" +
          "    (pad \"3\" thru_hole circle (at 0 5.08) (size 1.7 1.7) (drill 1.0) (layers \"F.Cu\"))\n" +
          "    (pad \"4\" thru_hole circle (at 0 7.62) (size 1.7 1.7) (drill 1.0) (layers \"F.Cu\"))\n" +
          "  )\n" +
          "  (footprint \"QFN_Sensor\" (layer \"F.Cu\") (at 36 14)\n" +
          "    (pad \"1\" smd rect (at -1.5 -1.0) (size 0.9 0.5) (layers \"F.Cu\"))\n" +
          "    (pad \"2\" smd rect (at 1.5 -1.0) (size 0.9 0.5) (layers \"F.Cu\"))\n" +
          "    (pad \"3\" smd rect (at 1.5 1.0) (size 0.9 0.5) (layers \"F.Cu\"))\n" +
          "    (pad \"4\" smd rect (at -1.5 1.0) (size 0.9 0.5) (layers \"F.Cu\"))\n" +
          "  )\n" +
          ")\n",
      ),
    },
    {
      id: "sample-step",
      label: "STEP Flange",
      name: "flange.step",
      kindLabel: "STEP AP214 · CAD",
      bytesBase64: utf8ToBase64(
        "ISO-10303-21;\nHEADER;\n" +
          "FILE_DESCRIPTION(('Export2 Flange CAD Fixture'),'2;1');\n" +
          "FILE_NAME('flange.step','2026-01-01T00:00:00',('Export2'),('Export2'),'export2-core','','');\n" +
          "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n" +
          "#1=DIRECTION('',(0.,0.,1.));\n#2=DIRECTION('',(1.,0.,0.));\n" +
          "#3=CARTESIAN_POINT('',(0.,0.,0.));\n#4=AXIS2_PLACEMENT_3D('',#3,#1,#2);\n#5=CIRCLE('',#4,30.);\n" +
          "#6=CIRCLE('',#4,12.);\n" +
          "#7=CARTESIAN_POINT('',(21.,0.,0.));\n#8=AXIS2_PLACEMENT_3D('',#7,#1,#2);\n#9=CIRCLE('',#8,3.);\n" +
          "#10=CARTESIAN_POINT('',(-21.,0.,0.));\n#11=AXIS2_PLACEMENT_3D('',#10,#1,#2);\n#12=CIRCLE('',#11,3.);\n" +
          "#13=CARTESIAN_POINT('',(0.,21.,0.));\n#14=AXIS2_PLACEMENT_3D('',#13,#1,#2);\n#15=CIRCLE('',#14,3.);\n" +
          "#16=CARTESIAN_POINT('',(0.,-21.,0.));\n#17=AXIS2_PLACEMENT_3D('',#16,#1,#2);\n#18=CIRCLE('',#17,3.);\n" +
          "ENDSEC;\nEND-ISO-10303-21;\n",
      ),
    },
    {
      id: "sample-iges",
      label: "IGES Plate",
      name: "gear-plate.igs",
      kindLabel: "IGES 5.3 · 80-col",
      bytesBase64: utf8ToBase64(
        [
          `${"Export2 IGES 5.3 Mounting Plate".padEnd(72, " ")}S      1`,
          `${"1H,,1H;,7HExport2,14Hgear-plate.igs,7HExport2,7HExport2,32,38,6,308,15,,".padEnd(72, " ")}G      1`,
          `${"1.0,2,2HMM,1,0.0,15H20260101.000000,0.001,1000.0,,,11,0;".padEnd(72, " ")}G      2`,
          `${"     110       1       0       0       0       0       0       000000000"}D      1`,
          `${"     110       0       0       1       0                       0       0"}D      2`,
          `${"     110       2       0       0       0       0       0       000000000"}D      3`,
          `${"     110       0       0       1       0                       0       0"}D      4`,
          `${"     100       3       0       0       0       0       0       000000000"}D      5`,
          `${"     100       0       0       1       0                       0       0"}D      6`,
          `${"110,0.0,0.0,0.0,50.0,0.0,0.0;".padEnd(64, " ")}       1P      1`,
          `${"110,50.0,0.0,0.0,50.0,30.0,0.0;".padEnd(64, " ")}       3P      2`,
          `${"100,0.0,25.0,15.0,35.0,15.0,35.0,15.0;".padEnd(64, " ")}       5P      3`,
          `S      1G      2D      6P      3${"".padEnd(40, " ")}T      1`,
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-dst",
      label: "Embroidery DST",
      name: "emblem.dst",
      kindLabel: "Tajima DST · 2 threads",
      bytesBase64: buildSampleDstBase64(),
    },
    {
      id: "sample-musicxml",
      label: "MusicXML Score",
      name: "prelude.musicxml",
      kindLabel: "MusicXML 4.0 · Piano",
      bytesBase64: utf8ToBase64(
        '<?xml version="1.0" encoding="UTF-8"?>\n' +
          '<score-partwise version="4.0">\n' +
          "  <work><work-title>Studio Prelude in C</work-title></work>\n" +
          '  <identification><creator type="composer">Export2 Studio</creator></identification>\n' +
          '  <part-list><score-part id="P1"><part-name>Grand Piano</part-name></score-part></part-list>\n' +
          '  <part id="P1">\n' +
          '    <measure number="1">\n' +
          "      <attributes><divisions>2</divisions><key><fifths>0</fifths><mode>major</mode></key><time><beats>4</beats><beat-type>4</beat-type></time></attributes>\n" +
          '      <direction><sound tempo="116"/></direction>\n' +
          "      <note><pitch><step>C</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type><lyric><text>Dawn</text></lyric></note>\n" +
          "      <note><pitch><step>E</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type><lyric><text>light</text></lyric></note>\n" +
          "      <note><pitch><step>G</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type><lyric><text>o-</text></lyric></note>\n" +
          "      <note><pitch><step>C</step><octave>5</octave></pitch><duration>2</duration><type>quarter</type><lyric><text>ver</text></lyric></note>\n" +
          "    </measure>\n" +
          '    <measure number="2">\n' +
          "      <note><pitch><step>A</step><octave>4</octave></pitch><duration>4</duration><type>half</type></note>\n" +
          "      <note><chord/><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><type>half</type></note>\n" +
          "      <note><pitch><step>G</step><octave>4</octave></pitch><duration>4</duration><type>half</type></note>\n" +
          "      <note><chord/><pitch><step>B</step><octave>4</octave></pitch><duration>4</duration><type>half</type></note>\n" +
          "    </measure>\n" +
          "  </part>\n" +
          "</score-partwise>\n",
      ),
    },
    {
      id: "sample-abc",
      label: "ABC Folk Tune",
      name: "harbor-jig.abc",
      kindLabel: "ABC v2.1 · 6/8 Jig",
      bytesBase64: utf8ToBase64(
        "X:1\nT:Harbor Morning Jig\nC:Traditional\nM:6/8\nL:1/8\nQ:1/4=126\nK:G\n" +
          '"G" G2B d2g | "C" e2c A2G | "D" F2A d2c | "G" B3 G3 |\n' +
          '"Em" E2G B2e | "C" c2e g2e | "D" d2B A2F | "G" G3 G3 |]\n',
      ),
    },
    {
      id: "sample-lilypond",
      label: "LilyPond Etude",
      name: "etude.ly",
      kindLabel: "LilyPond · 2 Staves",
      bytesBase64: utf8ToBase64(
        '\\version "2.24.0"\n\\header {\n  title = "Arpeggio Etude"\n  composer = "Export2 Studio"\n}\n' +
          "\\score {\n  <<\n" +
          "    \\new Staff {\n      \\tempo 4 = 108 \\time 4/4 \\key d \\major\n" +
          "      d'8 fis'8 a'8 d''8 cis''4 a'4 | b'8 g'8 e'8 b'8 a'2 |\n    }\n" +
          "    \\new Staff {\n      \\time 4/4 \\key d \\major\n" +
          "      d2 a2 | g2 d2 |\n    }\n" +
          "  >>\n}\n",
      ),
    },
    {
      id: "sample-chordpro",
      label: "ChordPro Song",
      name: "campfire.cho",
      kindLabel: "ChordPro · Lead Sheet",
      bytesBase64: utf8ToBase64(
        "{title: Starlight Road}\n{artist: Acoustic Trio}\n{key: C}\n{tempo: 98}\n\n" +
          "[C]Walking down the [G]midnight lane\n" +
          "[Am]Listening to the [F]summer rain\n" +
          "[C]Chords are ringing [G]clear and bright\n" +
          "[F]Carrying us [G]through the [C]night\n",
      ),
    },
    {
      id: "sample-rtttl",
      label: "Retro RTTTL",
      name: "retro-beep.rtttl",
      kindLabel: "RTTTL · Ringtone",
      bytesBase64: utf8ToBase64(
        "ArcadeBeep:d=8,o=5,b=150:c,e,g,c6,p,g,e,c,4f,4a,4c6,2g\n",
      ),
    },
    {
      id: "sample-mml",
      label: "Chiptune MML",
      name: "chiptune-8bit.mml",
      kindLabel: "MML · 2-Ch Synth",
      bytesBase64: utf8ToBase64(
        "; Export2 MML\n#TITLE Neon Runner 8-Bit\n" +
          "t144 l8 o5 c e g > c < b g e d c e g > c < g4 r4;\n" +
          "t144 l4 o3 c g a f c g c2\n",
      ),
    },
    {
      id: "sample-mxl",
      label: "Compressed MXL",
      name: "canon.mxl",
      kindLabel: "MXL · Compressed Score",
      bytesBase64: buildSampleMxlBase64(),
    },
    {
      id: "sample-midcsv",
      label: "Midicsv Groove",
      name: "groove.midcsv",
      kindLabel: "Midicsv · Synth + Drums",
      bytesBase64: utf8ToBase64(
        "0, 0, Header, 1, 3, 480\n" +
          "1, 0, Start_track\n" +
          '1, 0, Title_t, "Studio Groove"\n' +
          "1, 0, Time_signature, 4, 2, 24, 8\n" +
          '1, 0, Key_signature, 0, "major"\n' +
          "1, 0, Tempo, 500000\n" +
          "1, 1920, End_track\n" +
          "2, 0, Start_track\n" +
          '2, 0, Title_t, "Electric Piano"\n' +
          "2, 0, Program_c, 0, 4\n" +
          "2, 0, Note_on_c, 0, 60, 96\n" +
          "2, 0, Note_on_c, 0, 64, 92\n" +
          "2, 0, Note_on_c, 0, 67, 94\n" +
          "2, 960, Note_off_c, 0, 60, 0\n" +
          "2, 960, Note_off_c, 0, 64, 0\n" +
          "2, 960, Note_off_c, 0, 67, 0\n" +
          "2, 960, Note_on_c, 0, 65, 98\n" +
          "2, 960, Note_on_c, 0, 69, 95\n" +
          "2, 960, Note_on_c, 0, 72, 100\n" +
          "2, 1920, Note_off_c, 0, 65, 0\n" +
          "2, 1920, Note_off_c, 0, 69, 0\n" +
          "2, 1920, Note_off_c, 0, 72, 0\n" +
          "2, 1920, End_track\n" +
          "3, 0, Start_track\n" +
          '3, 0, Title_t, "Drums"\n' +
          "3, 0, Note_on_c, 9, 36, 110\n" +
          "3, 240, Note_off_c, 9, 36, 0\n" +
          "3, 480, Note_on_c, 9, 38, 100\n" +
          "3, 720, Note_off_c, 9, 38, 0\n" +
          "3, 960, Note_on_c, 9, 36, 110\n" +
          "3, 1200, Note_off_c, 9, 36, 0\n" +
          "3, 1440, Note_on_c, 9, 38, 104\n" +
          "3, 1680, Note_off_c, 9, 38, 0\n" +
          "3, 1920, End_track\n" +
          "0, 0, End_of_file\n",
      ),
    },
    {
      id: "sample-zip",
      label: "Release ZIP",
      name: "release-bundle.zip",
      kindLabel: "ZIP · App + OS Junk",
      bytesBase64: buildSampleZipBase64(),
    },
    {
      id: "sample-tar",
      label: "POSIX TAR",
      name: "deploy-bundle.tar",
      kindLabel: "TAR · USTAR Archive",
      bytesBase64: buildSampleTarBase64(),
    },
    {
      id: "sample-targz",
      label: "Tarball TGZ",
      name: "service-release.tar.gz",
      kindLabel: "TAR.GZ · Compressed Tarball",
      bytesBase64: buildSampleTarGzBase64(),
    },
    {
      id: "sample-gzip",
      label: "Gzip Stream",
      name: "metrics-log.json.gz",
      kindLabel: "GZIP · RFC 1952 Single File",
      bytesBase64: buildSampleGzipBase64(),
    },
    {
      id: "sample-cpio",
      label: "Initramfs CPIO",
      name: "initramfs-mini.cpio",
      kindLabel: "CPIO · SVR4 newc",
      bytesBase64: buildSampleCpioBase64(),
    },
    {
      id: "sample-ar",
      label: "Unix AR",
      name: "libcore.ar",
      kindLabel: "AR · Static Archive",
      bytesBase64: buildSampleArBase64(),
    },
    {
      id: "sample-deb",
      label: "Debian Package",
      name: "export2-cli_1.0.0_all.deb",
      kindLabel: "DEB · Control + Data",
      bytesBase64: buildSampleDebBase64(),
    },
    {
      id: "sample-whl",
      label: "Python Wheel",
      name: "export2_sdk-1.2.0-py3-none-any.whl",
      kindLabel: "WHL · PEP 427 Package",
      bytesBase64: buildSampleWhlBase64(),
    },
    {
      id: "sample-jar",
      label: "Java JAR",
      name: "export2-runner-1.0.jar",
      kindLabel: "JAR · JVM Manifest Bundle",
      bytesBase64: buildSampleJarBase64(),
    },
    {
      id: "sample-eml",
      label: "MIME Email",
      name: "incident-report.eml",
      kindLabel: "EML · MIME + Attachment + PII",
      bytesBase64: utf8ToBase64(
        "From: ops-lead@example.com\r\n" +
          "To: security@example.com\r\n" +
          "Subject: Q4 Staging Incident Postmortem\r\n" +
          "Date: Fri, 26 Dec 2026 14:20:00 +0000\r\n" +
          "Message-ID: <inc-4041@example.com>\r\n" +
          "Authentication-Results: mx.example.com; spf=pass; dkim=pass; dmarc=pass\r\n" +
          "Received: from relay.internal (10.24.18.92) by mx.example.com\r\n" +
          "Authorization: Bearer sk_live_demo994411223344\r\n" +
          "MIME-Version: 1.0\r\n" +
          "Content-Type: multipart/mixed; boundary=\"e2-bound-1\"\r\n" +
          "\r\n" +
          "--e2-bound-1\r\n" +
          "Content-Type: text/html; charset=\"utf-8\"\r\n" +
          "\r\n" +
          "<html><body><h1>Postmortem Summary</h1><p>Contact alice.ops@example.com from 192.168.10.42. Details at <a href=\"https://status.example.com/inc/4041?utm_source=mail&utm_campaign=ops\">dashboard</a>.</p></body></html>\r\n" +
          "--e2-bound-1\r\n" +
          "Content-Type: text/plain; name=\"trace.log\"\r\n" +
          "Content-Disposition: attachment; filename=\"trace.log\"\r\n" +
          "Content-Transfer-Encoding: base64\r\n" +
          "\r\n" +
          "RVJST1IgNTAzIHVwc3RyZWFtIHRpbWVvdXQgb24gZWRnZS0wMgo=\r\n" +
          "--e2-bound-1--\r\n",
      ),
    },
    {
      id: "sample-mbox",
      label: "Mailbox MBOX",
      name: "release-thread.mbox",
      kindLabel: "MBOX · 3-Message Thread",
      bytesBase64: utf8ToBase64(
        "From release@example.com Thu Dec 25 09:00:00 2026\n" +
          "From: release@example.com\n" +
          "To: team@example.com\n" +
          "Subject: Release v2.4 Cut Ready\n" +
          "Date: Thu, 25 Dec 2026 09:00:00 +0000\n" +
          "Message-ID: <rel-1@example.com>\n" +
          "\n" +
          "Staging build green. All 190 formats verified.\n" +
          "\n" +
          "From qa@example.com Thu Dec 25 10:15:00 2026\n" +
          "From: qa@example.com\n" +
          "To: team@example.com\n" +
          "Subject: Re: Release v2.4 Cut Ready\n" +
          "Date: Thu, 25 Dec 2026 10:15:00 +0000\n" +
          "Message-ID: <rel-2@example.com>\n" +
          "\n" +
          ">From QA node 10.0.14.8: checksums match across macOS and Linux.\n" +
          "\n" +
          "From release@example.com Thu Dec 25 11:00:00 2026\n" +
          "From: release@example.com\n" +
          "To: team@example.com\n" +
          "Subject: Release v2.4 Cut Ready\n" +
          "Date: Thu, 25 Dec 2026 11:00:00 +0000\n" +
          "Message-ID: <rel-1@example.com>\n" +
          "\n" +
          "Duplicate delivery for dedupe testing.\n",
      ),
    },
    {
      id: "sample-har",
      label: "HTTP HAR Trace",
      name: "checkout-trace.har",
      kindLabel: "HAR · Waterfall + Auth + 500",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            log: {
              version: "1.2",
              creator: { name: "Export2 Studio", version: "0.2.0" },
              entries: [
                {
                  startedDateTime: "2026-12-26T10:00:00.000Z",
                  time: 42.5,
                  request: {
                    method: "GET",
                    url: "https://api.example.com/v1/catalog?utm_source=web&utm_medium=banner",
                    headers: [
                      { name: "Authorization", value: "Bearer tok_secret_88112233" },
                      { name: "Cookie", value: "session_id=abc999xyz" },
                      { name: "User-Agent", value: "Mozilla/5.0 Export2" },
                    ],
                  },
                  response: {
                    status: 200,
                    statusText: "OK",
                    headers: [{ name: "Content-Type", value: "application/json" }],
                    content: {
                      size: 128,
                      mimeType: "application/json",
                      text: "{\"items\":12,\"owner\":\"buyer@example.com\"}",
                    },
                  },
                },
                {
                  startedDateTime: "2026-12-26T10:00:00.120Z",
                  time: 218.4,
                  request: {
                    method: "POST",
                    url: "https://api.example.com/v1/checkout",
                    headers: [{ name: "X-Forwarded-For", value: "203.0.113.77" }],
                  },
                  response: {
                    status: 502,
                    statusText: "Bad Gateway",
                    headers: [{ name: "Content-Type", value: "application/json" }],
                    content: {
                      size: 64,
                      mimeType: "application/json",
                      text: "{\"error\":\"upstream timeout\"}",
                    },
                  },
                },
                {
                  startedDateTime: "2026-12-26T10:00:00.400Z",
                  time: 86.0,
                  request: {
                    method: "GET",
                    url: "https://cdn.example.com/assets/hero.webp",
                    headers: [],
                  },
                  response: {
                    status: 200,
                    statusText: "OK",
                    headers: [{ name: "Content-Type", value: "image/webp" }],
                    content: { size: 4096, mimeType: "image/webp", text: "binary-asset" },
                  },
                },
              ],
            },
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-warc",
      label: "Web Archive WARC",
      name: "docs-crawl.warc",
      kindLabel: "WARC · ISO 28500 Capture",
      bytesBase64: utf8ToBase64(
        "WARC/1.1\r\n" +
          "WARC-Type: response\r\n" +
          "WARC-Record-ID: <urn:uuid:11111111-2222-3333-4444-555555555555>\r\n" +
          "WARC-Date: 2026-12-26T12:00:00Z\r\n" +
          "WARC-Target-URI: https://docs.example.com/guide?utm_source=crawl\r\n" +
          "Content-Type: application/http; msgtype=response\r\n" +
          "Content-Length: 131\r\n" +
          "\r\n" +
          "HTTP/1.1 200 OK\r\n" +
          "Content-Type: text/html; charset=utf-8\r\n" +
          "\r\n" +
          "<html><body><h1>Export2 Guide</h1><p>Fast local file engine.</p></body></html>\r\n" +
          "\r\n" +
          "WARC/1.1\r\n" +
          "WARC-Type: response\r\n" +
          "WARC-Record-ID: <urn:uuid:66666666-7777-8888-9999-000000000000>\r\n" +
          "WARC-Date: 2026-12-26T12:00:01Z\r\n" +
          "WARC-Target-URI: https://docs.example.com/missing\r\n" +
          "Content-Type: application/http; msgtype=response\r\n" +
          "Content-Length: 82\r\n" +
          "\r\n" +
          "HTTP/1.1 404 Not Found\r\n" +
          "Content-Type: text/plain\r\n" +
          "\r\n" +
          "Page not found on origin server.\r\n\r\n",
      ),
    },
    {
      id: "sample-rss",
      label: "RSS 2.0 Feed",
      name: "engineering-blog.rss",
      kindLabel: "RSS · Syndication Feed",
      bytesBase64: utf8ToBase64(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n" +
          "<rss version=\"2.0\">\n" +
          "  <channel>\n" +
          "    <title>Systems Engineering Feed</title>\n" +
          "    <link>https://blog.example.com</link>\n" +
          "    <description>Pure-Rust file pipelines and zero-copy WASM notes</description>\n" +
          "    <item>\n" +
          "      <title>Zero-Dependency MIME and WARC Parsing</title>\n" +
          "      <link>https://blog.example.com/posts/mime-warc?utm_source=rss&amp;utm_medium=feed</link>\n" +
          "      <guid>post-101</guid>\n" +
          "      <pubDate>2026-12-26T08:00:00Z</pubDate>\n" +
          "      <author>eng@example.com</author>\n" +
          "      <description>&lt;p&gt;Deterministic &lt;b&gt;offline&lt;/b&gt; email and web capture transforms.&lt;/p&gt;</description>\n" +
          "      <category>rust</category>\n" +
          "    </item>\n" +
          "    <item>\n" +
          "      <title>Reproducible Archive Diffing with SHA-256</title>\n" +
          "      <link>https://blog.example.com/posts/archive-diff</link>\n" +
          "      <guid>post-102</guid>\n" +
          "      <pubDate>2026-12-25T16:30:00Z</pubDate>\n" +
          "      <description>Comparing ZIP, TAR.GZ, and Wheel containers locally.</description>\n" +
          "      <category>devops</category>\n" +
          "    </item>\n" +
          "  </channel>\n" +
          "</rss>\n",
      ),
    },
    {
      id: "sample-atom",
      label: "Atom 1.0 Feed",
      name: "changelog.atom",
      kindLabel: "ATOM · RFC 4287 Feed",
      bytesBase64: utf8ToBase64(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n" +
          "<feed xmlns=\"http://www.w3.org/2005/Atom\">\n" +
          "  <title>Release Changelog</title>\n" +
          "  <id>urn:example:changelog</id>\n" +
          "  <updated>2026-12-26T12:00:00Z</updated>\n" +
          "  <entry>\n" +
          "    <title>Wave 17: Email, Feeds &amp; Web Captures</title>\n" +
          "    <id>urn:example:wave17</id>\n" +
          "    <link href=\"https://releases.example.com/wave-17\"/>\n" +
          "    <updated>2026-12-26T12:00:00Z</updated>\n" +
          "    <author><name>Release Bot</name></author>\n" +
          "    <summary>Adds EML, MBOX, HAR, WARC, RSS, Atom, JSON Feed, OPML, and MHTML.</summary>\n" +
          "  </entry>\n" +
          "  <entry>\n" +
          "    <title>Wave 16: Archives &amp; Packages</title>\n" +
          "    <id>urn:example:wave16</id>\n" +
          "    <link href=\"https://releases.example.com/wave-16\"/>\n" +
          "    <updated>2026-12-25T18:00:00Z</updated>\n" +
          "    <author><name>Release Bot</name></author>\n" +
          "    <summary>Adds ZIP, TAR, TAR.GZ, GZIP, CPIO, AR, DEB, WHL, and JAR.</summary>\n" +
          "  </entry>\n" +
          "</feed>\n",
      ),
    },
    {
      id: "sample-jsonfeed",
      label: "JSON Feed 1.1",
      name: "dispatch.jsonfeed",
      kindLabel: "JSONFEED · v1.1 Syndication",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            version: "https://jsonfeed.org/version/1.1",
            title: "Local-First Dispatch",
            home_page_url: "https://dispatch.example.com",
            feed_url: "https://dispatch.example.com/feed.json",
            items: [
              {
                id: "jf-001",
                url: "https://dispatch.example.com/wasm-speed",
                title: "Sub-Millisecond WASM Format Conversions",
                content_text: "Running 190 formats inside one single-binary engine.",
                date_published: "2026-12-26T09:15:00Z",
                authors: [{ name: "Core Team" }],
                tags: ["wasm", "performance"],
              },
              {
                id: "jf-002",
                url: "https://dispatch.example.com/har-privacy",
                title: "Sanitizing HAR Captures Before Bug Reports",
                content_text: "Strip Authorization headers, cookies, and IPv4s automatically.",
                date_published: "2026-12-24T11:45:00Z",
                authors: [{ name: "Security Team" }],
                tags: ["privacy", "har"],
              },
            ],
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-opml",
      label: "OPML Subscriptions",
      name: "reading-list.opml",
      kindLabel: "OPML · 2.0 Feed Outline",
      bytesBase64: utf8ToBase64(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n" +
          "<opml version=\"2.0\">\n" +
          "  <head><title>Engineering Subscriptions</title></head>\n" +
          "  <body>\n" +
          "    <outline text=\"Systems\">\n" +
          "      <outline type=\"rss\" text=\"Rust Blog\" xmlUrl=\"https://blog.rust-lang.org/feed.xml\" htmlUrl=\"https://blog.rust-lang.org\"/>\n" +
          "      <outline type=\"rss\" text=\"WebAssembly Weekly\" xmlUrl=\"https://wasmweekly.example.com/rss\" htmlUrl=\"https://wasmweekly.example.com\"/>\n" +
          "    </outline>\n" +
          "    <outline text=\"Security\">\n" +
          "      <outline type=\"rss\" text=\"Privacy Engineering\" xmlUrl=\"https://sec.example.com/atom.xml\" htmlUrl=\"https://sec.example.com\"/>\n" +
          "    </outline>\n" +
          "  </body>\n" +
          "</opml>\n",
      ),
    },
    {
      id: "sample-mhtml",
      label: "MHTML Snapshot",
      name: "landing-snapshot.mhtml",
      kindLabel: "MHTML · RFC 2557 Web Page",
      bytesBase64: utf8ToBase64(
        "From: <Saved by Export2>\r\n" +
          "Snapshot-Content-Location: https://app.example.com/release\r\n" +
          "Subject: Release Notes Snapshot\r\n" +
          "Date: Fri, 26 Dec 2026 15:00:00 +0000\r\n" +
          "MIME-Version: 1.0\r\n" +
          "Content-Type: multipart/related; type=\"text/html\"; boundary=\"mhtml-e2-part\"\r\n" +
          "\r\n" +
          "--mhtml-e2-part\r\n" +
          "Content-Type: text/html; charset=\"utf-8\"\r\n" +
          "Content-Location: https://app.example.com/release\r\n" +
          "\r\n" +
          "<!doctype html><html><body><h1>Release Snapshot</h1><p>Archived offline page with inline CSS subresource.</p></body></html>\r\n" +
          "--mhtml-e2-part\r\n" +
          "Content-Type: text/css\r\n" +
          "Content-Location: https://app.example.com/styles.css\r\n" +
          "\r\n" +
          "body { font-family: system-ui; color: #111827; }\r\n" +
          "--mhtml-e2-part--\r\n",
      ),
    },
    {
      id: "sample-syslog",
      label: "Syslog RFC5424",
      name: "edge-cluster.syslog",
      kindLabel: "SYSLOG · RFC 5424 + PII",
      bytesBase64: utf8ToBase64(
        "<134>1 2026-12-27T08:00:00Z edge-01 auth-api 4102 - [meta env=\"prod\"] Login succeeded for alice@example.com from 198.51.100.14\n" +
          "<131>1 2026-12-27T08:00:02Z edge-01 payment-api 4109 - - Upstream gateway timeout token=sk_live_demo778899 on 10.42.0.19\n" +
          "<132>1 2026-12-27T08:00:05Z edge-02 cache-worker 4201 - - Eviction high watermark reached ratio=0.92\n",
      ),
    },
    {
      id: "sample-cef",
      label: "ArcSight CEF",
      name: "waf-events.cef",
      kindLabel: "CEF · SIEM Security Events",
      bytesBase64: utf8ToBase64(
        "CEF:0|Export2WAF|EdgeShield|2.1|1001|SQL Injection Blocked|8|src=203.0.113.45 dhost=api.example.com rt=2026-12-27T09:10:00Z status=403 dur=12.4 msg=Blocked suspicious payload\n" +
          "CEF:0|Export2WAF|EdgeShield|2.1|1002|Rate Limit Warn|5|src=198.51.100.22 dhost=api.example.com rt=2026-12-27T09:10:03Z status=429 dur=4.2 msg=Client exceeded burst quota\n" +
          "CEF:0|Export2WAF|EdgeShield|2.1|1003|Health Probe OK|2|src=10.0.0.5 dhost=api.example.com rt=2026-12-27T09:10:06Z status=200 dur=1.8 msg=Probe passed\n",
      ),
    },
    {
      id: "sample-leef",
      label: "QRadar LEEF",
      name: "qradar-audit.leef",
      kindLabel: "LEEF · 1.0 Audit Trail",
      bytesBase64: utf8ToBase64(
        "LEEF:1.0|Export2IAM|SSO|3.0|AUTH_FAIL|sev=8\tsrc=192.0.2.88\tdevTime=2026-12-27T09:15:00Z\tmsg=Invalid MFA code for bob@example.com\n" +
          "LEEF:1.0|Export2IAM|SSO|3.0|TOKEN_ISSUED|sev=3\tsrc=10.12.4.7\tdevTime=2026-12-27T09:15:05Z\tmsg=Session granted\n",
      ),
    },
    {
      id: "sample-clf",
      label: "HTTP Access CLF",
      name: "nginx-access.clf",
      kindLabel: "CLF · Combined Access Log",
      bytesBase64: utf8ToBase64(
        "203.0.113.10 - alice [27/Dec/2026:10:00:00 +0000] \"GET /api/v1/assets HTTP/1.1\" 200 4218 \"-\" \"curl/8.7\"\n" +
          "198.51.100.77 - - [27/Dec/2026:10:00:01 +0000] \"POST /api/v1/checkout HTTP/1.1\" 502 512 \"https://app.example.com\" \"Mozilla/5.0\"\n" +
          "192.0.2.44 - - [27/Dec/2026:10:00:02 +0000] \"GET /api/v1/missing HTTP/1.1\" 404 128 \"-\" \"Mozilla/5.0\"\n",
      ),
    },
    {
      id: "sample-logfmt",
      label: "Structured Logfmt",
      name: "checkout-svc.logfmt",
      kindLabel: "LOGFMT · Key-Value Stream",
      bytesBase64: utf8ToBase64(
        "ts=2026-12-27T10:10:00Z level=info service=checkout host=10.2.1.4 status=200 duration_ms=28.5 msg=\"order created\" user=buyer@example.com\n" +
          "ts=2026-12-27T10:10:01Z level=error service=payments host=10.2.1.9 status=503 duration_ms=412.0 msg=\"stripe timeout\" token=tok_secret_991122\n" +
          "ts=2026-12-27T10:10:02Z level=warn service=inventory host=10.2.1.6 status=200 duration_ms=94.2 msg=\"low stock sku=WIDGET-4\"\n" +
          "ts=2026-12-27T10:10:02Z level=warn service=inventory host=10.2.1.6 status=200 duration_ms=94.2 msg=\"low stock sku=WIDGET-4\"\n",
      ),
    },
    {
      id: "sample-otlp",
      label: "OpenTelemetry OTLP",
      name: "trace-checkout.otlp",
      kindLabel: "OTLP · Distributed Spans",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            resourceSpans: [
              {
                resource: {
                  attributes: [{ key: "service.name", value: { stringValue: "api-gateway" } }],
                },
                scopeSpans: [
                  {
                    scope: { name: "export2.otel" },
                    spans: [
                      {
                        traceId: "4bf92f3577b34da6a3ce929d0e0e4736",
                        spanId: "00f067aa0ba902b7",
                        name: "POST /v1/checkout",
                        startTimeUnixNano: "1766829600000000000",
                        endTimeUnixNano: "1766829600245000000",
                        status: { code: 2 },
                        attributes: [
                          { key: "http.status_code", value: { intValue: "502" } },
                          { key: "client.ip", value: { stringValue: "203.0.113.99" } },
                        ],
                      },
                      {
                        traceId: "4bf92f3577b34da6a3ce929d0e0e4736",
                        spanId: "b7ad6b7169203331",
                        parentSpanId: "00f067aa0ba902b7",
                        name: "SELECT orders_db",
                        startTimeUnixNano: "1766829600020000000",
                        endTimeUnixNano: "1766829600068000000",
                        status: { code: 1 },
                        attributes: [{ key: "db.system", value: { stringValue: "postgresql" } }],
                      },
                      {
                        traceId: "4bf92f3577b34da6a3ce929d0e0e4736",
                        spanId: "c9e12a448102ff10",
                        parentSpanId: "b7ad6b7169203331",
                        name: "PG wire_read",
                        startTimeUnixNano: "1766829600032000000",
                        endTimeUnixNano: "1766829600061000000",
                        status: { code: 1 },
                        attributes: [{ key: "net.peer.name", value: { stringValue: "pg-primary" } }],
                      },
                    ],
                  },
                ],
              },
            ],
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-ctrace",
      label: "Chrome Trace",
      name: "render-frame.ctrace",
      kindLabel: "CTRACE · Trace Events JSON",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            traceEvents: [
              { name: "DecodeWebP", cat: "codec", ph: "X", ts: 10000, dur: 4200, pid: 1, tid: 1, args: { width: 1024 } },
              { name: "ToneMapLUT", cat: "shader", ph: "X", ts: 14500, dur: 11800, pid: 1, tid: 2, args: { lut: "AgX" } },
              { name: "EncodeAVIF", cat: "codec", ph: "X", ts: 26500, dur: 29400, pid: 1, tid: 1, args: { quality: 85 } },
            ],
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-folded",
      label: "Flamegraph Folded",
      name: "cpu-profile.folded",
      kindLabel: "FOLDED · Collapsed CPU Stacks",
      bytesBase64: utf8ToBase64(
        "main;http_serve;json_parse 145\n" +
          "main;http_serve;db_query;tls_handshake 320\n" +
          "main;http_serve;db_query;tls_handshake 80\n" +
          "main;worker_pool;png_encode;deflate 510\n" +
          "main;worker_pool;svg_render;usvg_parse 215\n",
      ),
    },
    {
      id: "sample-prom",
      label: "Prometheus Metrics",
      name: "gateway-metrics.prom",
      kindLabel: "PROM · OpenMetrics Samples",
      bytesBase64: utf8ToBase64(
        "# HELP http_request_duration_seconds HTTP request latency histogram\n" +
          "# TYPE http_request_duration_seconds histogram\n" +
          "http_request_duration_seconds_bucket{service=\"gateway\",status=\"200\",le=\"0.05\"} 42\n" +
          "http_request_duration_seconds_bucket{service=\"gateway\",status=\"200\",le=\"0.1\"} 84\n" +
          "http_request_duration_seconds_bucket{service=\"gateway\",status=\"502\",le=\"0.5\"} 98\n" +
          "http_request_duration_seconds_bucket{service=\"gateway\",status=\"502\",le=\"+Inf\"} 100\n" +
          "# HELP queue_depth_total Pending background worker jobs\n" +
          "# TYPE queue_depth_total gauge\n" +
          "queue_depth_total{service=\"worker\"} 17\n" +
          "# EOF\n",
      ),
    },
    {
      id: "sample-pem",
      label: "PEM Cert + Key",
      name: "edge-tls.pem",
      kindLabel: "PEM · X.509 Chain + PrivKey",
      bytesBase64: utf8ToBase64(buildSamplePemText()),
    },
    {
      id: "sample-der",
      label: "DER X.509 Cert",
      name: "api-leaf.der",
      kindLabel: "DER · Binary ASN.1 X.509",
      bytesBase64: bytesToBase64(buildMinimalDerCert("api.export2.dev", "Export2 Root CA", "280101000000Z")),
    },
    {
      id: "sample-csr",
      label: "PKCS#10 CSR",
      name: "staging.csr",
      kindLabel: "CSR · Certificate Request",
      bytesBase64: utf8ToBase64(
        "-----BEGIN CERTIFICATE REQUEST-----\n" +
          bytesToBase64(buildMinimalDerCert("staging.export2.dev", "PKCS10 CSR", "280101000000Z")) +
          "\n-----END CERTIFICATE REQUEST-----\n",
      ),
    },
    {
      id: "sample-jwk",
      label: "JWK Key (Priv)",
      name: "signing-key.jwk",
      kindLabel: "JWK · Ed25519 + Private d",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            kty: "OKP",
            crv: "Ed25519",
            use: "sig",
            alg: "EdDSA",
            kid: "edge-sig-2026",
            x: "11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo",
            d: "nWGxne_9WmC6hEr0kuwsxERJxWl7MmkZcDusAxyuf2A",
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-jwks",
      label: "JWKS Key Set",
      name: "jwks.jwks",
      kindLabel: "JWKS · 2 Signing Keys",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            keys: [
              {
                kty: "OKP",
                crv: "Ed25519",
                use: "sig",
                alg: "EdDSA",
                kid: "key-2026-a",
                x: "11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo",
                d: "nWGxne_9WmC6hEr0kuwsxERJxWl7MmkZcDusAxyuf2A",
              },
              {
                kty: "EC",
                crv: "P-256",
                use: "sig",
                alg: "ES256",
                kid: "key-2026-b",
                x: "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU",
                y: "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0",
              },
            ],
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-jwt",
      label: "JWT Token",
      name: "session.jwt",
      kindLabel: "JWT · Claims + alg=none Audit",
      bytesBase64: utf8ToBase64(buildSampleJwtText()),
    },
    {
      id: "sample-sshkey",
      label: "SSH Public Key",
      name: "deploy_ed25519.pub",
      kindLabel: "SSH · OpenSSH Ed25519 Keys",
      bytesBase64: utf8ToBase64(
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl deploy@ci.export2.dev\n" +
          "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIE2xPort2StudIoEd25519FixtureKeyData01234567 ops@edge.export2.dev\n",
      ),
    },
    {
      id: "sample-pgp",
      label: "OpenPGP Armor",
      name: "release-key.asc",
      kindLabel: "PGP · ASCII Armor Key Block",
      bytesBase64: utf8ToBase64(
        "-----BEGIN PGP PUBLIC KEY BLOCK-----\n" +
          "Comment: Export2 Release Signing Key\n\n" +
          "mQENBF6export2SamplePublicKeyBlockPayload0123456789ABCDEF\n" +
          "=ABCD\n" +
          "-----END PGP PUBLIC KEY BLOCK-----\n",
      ),
    },
    {
      id: "sample-sbom",
      label: "CycloneDX SBOM",
      name: "service.sbom",
      kindLabel: "SBOM · CycloneDX 1.5 JSON",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            bomFormat: "CycloneDX",
            specVersion: "1.5",
            version: 1,
            metadata: { component: { type: "application", name: "export2-api" } },
            components: [
              {
                type: "library",
                name: "serde",
                version: "1.0.230",
                purl: "pkg:cargo/serde@1.0.230",
                licenses: [{ license: { id: "MIT" } }],
              },
              {
                type: "library",
                name: "flate2",
                version: "1.1.11",
                purl: "pkg:cargo/flate2@1.1.11",
                licenses: [{ license: { id: "Apache-2.0" } }],
              },
              {
                type: "library",
                name: "quick-xml",
                version: "0.37.5",
                purl: "pkg:cargo/quick-xml@0.37.5",
                licenses: [{ license: { id: "MIT" } }],
              },
            ],
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-pcap",
      label: "PCAP Capture",
      name: "edge-capture.pcap",
      kindLabel: "PCAP · Binary Ethernet/IPv4",
      bytesBase64: bytesToBase64(buildSamplePcapBytes()),
    },
    {
      id: "sample-pcapng",
      label: "PCAPNG Capture",
      name: "api-trace.pcapng",
      kindLabel: "PCAPNG · Next-Gen Capture",
      bytesBase64: bytesToBase64(buildSamplePcapngBytes()),
    },
    {
      id: "sample-zone",
      label: "DNS Zone File",
      name: "export2.zone",
      kindLabel: "ZONE · BIND RFC 1035",
      bytesBase64: utf8ToBase64(
        "$ORIGIN export2.dev.\n" +
          "$TTL 3600\n" +
          "@ 3600 IN SOA ns1.export2.dev. hostmaster.export2.dev. 2026122701 7200 900 1209600 300\n" +
          "@ 3600 IN NS ns1.export2.dev.\n" +
          "api 300 IN A 203.0.113.10\n" +
          "api 300 IN A 203.0.113.11\n" +
          "mail 3600 IN MX 10 mx1.export2.dev.\n" +
          "@ 3600 IN TXT \"v=spf1 include:_spf.export2.dev -all\"\n",
      ),
    },
    {
      id: "sample-hosts",
      label: "Hosts Table",
      name: "cluster.hosts",
      kindLabel: "HOSTS · /etc/hosts Mapping",
      bytesBase64: utf8ToBase64(
        "# Production edge hosts\n" +
          "203.0.113.10 api.internal edge-01\n" +
          "203.0.113.11 api.internal edge-02\n" +
          "10.0.4.20 db-primary.internal\n",
      ),
    },
    {
      id: "sample-netflow",
      label: "NetFlow JSON",
      name: "border-flows.netflow",
      kindLabel: "NETFLOW · IPFIX Flow Records",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            flows: [
              { ts_ms: 1766829600000, src_ip: "203.0.113.20", dst_ip: "10.0.1.5", src_port: 54120, dst_port: 443, proto: "TCP", bytes: 18420, packets: 16 },
              { ts_ms: 1766829601000, src_ip: "203.0.113.20", dst_ip: "10.0.1.5", src_port: 54120, dst_port: 443, proto: "TCP", bytes: 9210, packets: 8 },
              { ts_ms: 1766829602000, src_ip: "198.51.100.8", dst_ip: "10.0.1.8", src_port: 49200, dst_port: 80, proto: "TCP", bytes: 1420, packets: 4 },
              { ts_ms: 1766829603000, src_ip: "10.0.1.5", dst_ip: "1.1.1.1", src_port: 53100, dst_port: 53, proto: "UDP", bytes: 240, packets: 2 },
            ],
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-zeek",
      label: "Zeek Conn Log",
      name: "conn.zeek",
      kindLabel: "ZEEK · TSV Network Flows",
      bytesBase64: utf8ToBase64(
        "#separator \\x09\n" +
          "#fields\tts\tuid\tid.orig_h\tid.orig_p\tid.resp_h\tid.resp_p\tproto\torig_bytes\tresp_bytes\n" +
          "1766829600.120\tC0001\t203.0.113.42\t51234\t10.0.2.10\t443\ttcp\t1240\t8820\n" +
          "1766829601.450\tC0002\t198.51.100.19\t53210\t10.0.2.12\t53\tudp\t64\t180\n" +
          "1766829602.900\tC0003\t192.0.2.55\t44110\t10.0.2.15\t23\ttcp\t92\t0\n",
      ),
    },
    {
      id: "sample-iptables",
      label: "iptables Rules",
      name: "firewall.iptables",
      kindLabel: "IPTABLES · Firewall Ruleset",
      bytesBase64: utf8ToBase64(
        "*filter\n" +
          ":INPUT DROP [0:0]\n" +
          "-A INPUT -p tcp -s 203.0.113.0/24 --dport 443 -j ACCEPT\n" +
          "-A INPUT -p tcp -s 0.0.0.0/0 --dport 80 -j ACCEPT\n" +
          "-A INPUT -p tcp -s 198.51.100.5 --dport 23 -j DROP\n" +
          "COMMIT\n",
      ),
    },
    {
      id: "sample-haproxy",
      label: "HAProxy Config",
      name: "edge.haproxy",
      kindLabel: "HAPROXY · Load Balancer",
      bytesBase64: utf8ToBase64(
        "frontend https_in\n" +
          "    bind *:443 ssl crt /etc/ssl/edge.pem\n" +
          "    bind *:80\n" +
          "    default_backend api_pool\n\n" +
          "backend api_pool\n" +
          "    server api1 10.0.3.11:8080 check\n" +
          "    server api2 10.0.3.12:8080 check\n",
      ),
    },
    {
      id: "sample-nginx",
      label: "Nginx Proxy",
      name: "gateway.nginx",
      kindLabel: "NGINX · Reverse Proxy Config",
      bytesBase64: utf8ToBase64(
        "server {\n" +
          "    listen 443 ssl;\n" +
          "    listen 80;\n" +
          "    server_name api.export2.dev;\n" +
          "    location /v1 {\n" +
          "        proxy_pass http://10.0.5.20:8080;\n" +
          "    }\n" +
          "    location /metrics {\n" +
          "        proxy_pass http://10.0.5.21:9090;\n" +
          "    }\n" +
          "}\n",
      ),
    },
    {
      id: "sample-dockerfile",
      label: "Dockerfile",
      name: "app.dockerfile",
      kindLabel: "DOCKERFILE · Multi-Stage + Secrets",
      bytesBase64: utf8ToBase64(
        "FROM rust:latest AS builder\n" +
          "WORKDIR /app\n" +
          "ENV API_TOKEN=sk_live_demo994411223344\n" +
          "RUN cargo build --release\n\n" +
          "FROM debian:latest AS runtime\n" +
          "COPY --from=builder /app/target/release/app /usr/local/bin/app\n" +
          "EXPOSE 8080\n" +
          "CMD [\"app\"]\n",
      ),
    },
    {
      id: "sample-compose",
      label: "Docker Compose",
      name: "stack.compose",
      kindLabel: "COMPOSE · Multi-Service Stack",
      bytesBase64: utf8ToBase64(
        "services:\n" +
          "  api:\n" +
          "    image: ghcr.io/export2/api:latest\n" +
          "    ports:\n" +
          "      - \"8080:8080\"\n" +
          "    depends_on:\n" +
          "      - db\n" +
          "    environment:\n" +
          "      DB_PASSWORD: super_secret_pw\n" +
          "      NODE_ENV: production\n" +
          "  db:\n" +
          "    image: postgres:16-alpine\n" +
          "    ports:\n" +
          "      - \"5432:5432\"\n",
      ),
    },
    {
      id: "sample-k8s",
      label: "Kubernetes YAML",
      name: "prod.k8s",
      kindLabel: "K8S · Deployment + Service + Secret",
      bytesBase64: utf8ToBase64(
        "apiVersion: apps/v1\n" +
          "kind: Deployment\n" +
          "metadata:\n" +
          "  name: edge-api\n" +
          "spec:\n" +
          "  replicas: 3\n" +
          "  template:\n" +
          "    spec:\n" +
          "      containers:\n" +
          "        - name: api\n" +
          "          image: nginx:latest\n" +
          "          ports:\n" +
          "            - containerPort: 8080\n" +
          "          securityContext:\n" +
          "            privileged: true\n" +
          "---\n" +
          "apiVersion: v1\n" +
          "kind: Service\n" +
          "metadata:\n" +
          "  name: edge-api-svc\n" +
          "spec:\n" +
          "  ports:\n" +
          "    - port: 443\n" +
          "---\n" +
          "apiVersion: v1\n" +
          "kind: Secret\n" +
          "metadata:\n" +
          "  name: api-secrets\n" +
          "stringData:\n" +
          "  STRIPE_API_KEY: sk_live_demo11223344\n",
      ),
    },
    {
      id: "sample-tf",
      label: "Terraform HCL",
      name: "infra.tf",
      kindLabel: "TERRAFORM · Security Group + DB",
      bytesBase64: utf8ToBase64(
        "provider \"aws\" {\n" +
          "  region = \"us-east-1\"\n" +
          "}\n\n" +
          "resource \"aws_security_group\" \"web_sg\" {\n" +
          "  name = \"export2-web\"\n" +
          "  cidr_blocks = \"0.0.0.0/0\"\n" +
          "}\n\n" +
          "resource \"aws_db_instance\" \"primary\" {\n" +
          "  engine = \"postgres\"\n" +
          "  password = \"hardcoded_tf_pw_123\"\n" +
          "}\n",
      ),
    },
    {
      id: "sample-openapi",
      label: "OpenAPI 3.1 Spec",
      name: "export2.openapi",
      kindLabel: "OPENAPI · REST Endpoints + Schemas",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            openapi: "3.1.0",
            info: { title: "Export2 Cloud API", version: "1.0.0" },
            paths: {
              "/v1/convert": {
                post: { operationId: "convertAsset", summary: "Convert media or schema asset" },
              },
              "/v1/jobs/{id}": {
                get: { operationId: "getJob", summary: "Fetch job status" },
              },
            },
            components: {
              schemas: {
                JobStatus: {
                  type: "object",
                  properties: {
                    id: { type: "string" },
                    state: { type: "string" },
                    outputBytes: { type: "integer" },
                  },
                },
              },
            },
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-graphql",
      label: "GraphQL SDL",
      name: "schema.graphql",
      kindLabel: "GRAPHQL · Types + Inputs + Enums",
      bytesBase64: utf8ToBase64(
        "enum JobState {\n" +
          "  QUEUED\n" +
          "  RUNNING\n" +
          "  DONE\n" +
          "}\n\n" +
          "type AssetJob {\n" +
          "  id: ID!\n" +
          "  format: String!\n" +
          "  byteSize: Int!\n" +
          "  state: JobState!\n" +
          "}\n\n" +
          "type Query {\n" +
          "  job(id: ID!): AssetJob\n" +
          "  jobs: [AssetJob!]!\n" +
          "}\n",
      ),
    },
    {
      id: "sample-proto",
      label: "Protobuf v3 IDL",
      name: "pipeline.proto",
      kindLabel: "PROTOBUF · Messages + gRPC Service",
      bytesBase64: utf8ToBase64(
        "syntax = \"proto3\";\n" +
          "package export2.v1;\n\n" +
          "message ConvertRequest {\n" +
          "  string input_format = 1;\n" +
          "  string target_format = 2;\n" +
          "  int32 quality = 3;\n" +
          "}\n\n" +
          "message ConvertReply {\n" +
          "  bool ok = 1;\n" +
          "  int64 output_bytes = 2;\n" +
          "}\n\n" +
          "service Converter {\n" +
          "  rpc Convert (ConvertRequest) returns (ConvertReply);\n" +
          "}\n",
      ),
    },
    {
      id: "sample-gha",
      label: "GitHub Actions",
      name: "ci.gha",
      kindLabel: "GHA · CI Workflow + Supply Chain",
      bytesBase64: utf8ToBase64(
        "name: Release Pipeline\n" +
          "on:\n" +
          "  push:\n" +
          "    branches: [main]\n" +
          "permissions: write-all\n" +
          "jobs:\n" +
          "  build:\n" +
          "    runs-on: ubuntu-latest\n" +
          "    env:\n" +
          "      DEPLOY_TOKEN: ghp_demo1234567890abcdef\n" +
          "    steps:\n" +
          "      - uses: actions/checkout@main\n" +
          "      - run: cargo test --workspace\n" +
          "  deploy:\n" +
          "    runs-on: ubuntu-24.04\n" +
          "    needs: [build]\n" +
          "    steps:\n" +
          "      - uses: actions/upload-artifact@v4\n",
      ),
    },
    {
      id: "sample-helm",
      label: "Helm Values",
      name: "values.helm",
      kindLabel: "HELM · Chart Values + Image",
      bytesBase64: utf8ToBase64(
        "apiVersion: v2\n" +
          "name: export2-worker\n" +
          "version: 0.3.0\n" +
          "replicaCount: 3\n" +
          "image:\n" +
          "  repository: ghcr.io/export2/worker\n" +
          "  tag: latest\n" +
          "service:\n" +
          "  type: ClusterIP\n" +
          "  port: 8080\n" +
          "env:\n" +
          "  WEBHOOK_SECRET: secret_helm_token_99\n",
      ),
    },
    {
      id: "sample-ofx",
      label: "OFX Bank Statement",
      name: "checking.ofx",
      kindLabel: "OFX · Bank Statement + PII",
      bytesBase64: utf8ToBase64(
        "OFXHEADER:100\nDATA:OFXSGML\nVERSION:102\n\n<OFX>\n<BANKMSGSRSV1>\n<STMTTRNRS>\n<STMTRS>\n<CURDEF>USD</CURDEF>\n<BANKACCTFROM>\n<BANKID>021000021</BANKID>\n<ACCTID>9876543210</ACCTID>\n<ACCTTYPE>CHECKING</ACCTTYPE>\n</BANKACCTFROM>\n<BANKTRANLIST>\n" +
          "<STMTTRN>\n<TRNTYPE>CREDIT</TRNTYPE>\n<DTPOSTED>20260105</DTPOSTED>\n<TRNAMT>8500.00</TRNAMT>\n<FITID>FIT-1001</FITID>\n<NAME>Stripe Payout</NAME>\n<MEMO>January SaaS revenue</MEMO>\n</STMTTRN>\n" +
          "<STMTTRN>\n<TRNTYPE>DEBIT</TRNTYPE>\n<DTPOSTED>20260108</DTPOSTED>\n<TRNAMT>-420.50</TRNAMT>\n<FITID>FIT-1002</FITID>\n<NAME>AWS Cloud</NAME>\n<MEMO>Compute invoice card 4111111111111111</MEMO>\n</STMTTRN>\n" +
          "<STMTTRN>\n<TRNTYPE>DEBIT</TRNTYPE>\n<DTPOSTED>20260108</DTPOSTED>\n<TRNAMT>-420.50</TRNAMT>\n<FITID>FIT-1002</FITID>\n<NAME>AWS Cloud</NAME>\n<MEMO>Compute invoice duplicate</MEMO>\n</STMTTRN>\n" +
          "<STMTTRN>\n<TRNTYPE>DEBIT</TRNTYPE>\n<DTPOSTED>20260112</DTPOSTED>\n<TRNAMT>-24.75</TRNAMT>\n<FITID>FIT-1003</FITID>\n<NAME>Blue Bottle Coffee</NAME>\n<MEMO>Team espresso</MEMO>\n</STMTTRN>\n" +
          "</BANKTRANLIST>\n<LEDGERBAL>\n<BALAMT>7634.25</BALAMT>\n<DTASOF>20260131</DTASOF>\n</LEDGERBAL>\n</STMTRS>\n</STMTTRNRS>\n</BANKMSGSRSV1>\n</OFX>\n",
      ),
    },
    {
      id: "sample-qif",
      label: "QIF Checking",
      name: "bank.qif",
      kindLabel: "QIF · Quicken Statement",
      bytesBase64: utf8ToBase64(
        "!Type:Bank\n" +
          "D01/10/2026\nT5200.00\nPAcme Payroll\nMMonthly salary\nLIncome:Revenue\n^\n" +
          "D01/12/2026\nT-1850.00\nPMetro Office Lease\nMStudio rent\nLExpenses:Housing\n^\n" +
          "D01/14/2026\nT-89.40\nPWhole Foods Market\nMGroceries\nLExpenses:Dining\n^\n",
      ),
    },
    {
      id: "sample-mt940",
      label: "SWIFT MT940",
      name: "statement.mt940",
      kindLabel: "MT940 · SWIFT Bank Statement",
      bytesBase64: utf8ToBase64(
        ":20:STMT202601\n" +
          ":25:DE89370400440532013000\n" +
          ":28C:00012/001\n" +
          ":60F:C260101EUR10000,00\n" +
          ":61:260105C3400,00NTRFINV202601\n" +
          ":86:Enterprise Client GmbH/Invoice 2026-01\n" +
          ":61:260109D195,50NTRFAWS88\n" +
          ":86:Cloudflare Europe/CDN billing\n" +
          ":62F:C260131EUR13204,50\n",
      ),
    },
    {
      id: "sample-camt053",
      label: "ISO 20022 camt.053",
      name: "eu-bank.camt053",
      kindLabel: "CAMT.053 · ISO 20022 Statement",
      bytesBase64: utf8ToBase64(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n" +
          "<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:camt.053.001.08\">\n" +
          "  <BkToCstmrStmt><Stmt><Id>STMT-EU-01</Id>\n" +
          "    <Acct><Id><IBAN>DE89370400440532013000</IBAN></Id><Ccy>EUR</Ccy></Acct>\n" +
          "    <Bal><Tp><CdOrPrtry><Cd>OPBD</Cd></CdOrPrtry></Tp><Amt Ccy=\"EUR\">5000.00</Amt><CdtDbtInd>CRDT</CdtDbtInd></Bal>\n" +
          "    <Bal><Tp><CdOrPrtry><Cd>CLBD</Cd></CdOrPrtry></Tp><Amt Ccy=\"EUR\">6810.00</Amt><CdtDbtInd>CRDT</CdtDbtInd></Bal>\n" +
          "    <Ntry><Amt Ccy=\"EUR\">2100.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><BookgDt><Dt>2026-01-11</Dt></BookgDt><AcctSvcrRef>E2E-101</AcctSvcrRef><NtryDtls><TxDtls><RltdPties><Cdtr><Nm>Nordic SaaS AB</Nm></Cdtr></RltdPties><RmtInf><Ustrd>Annual license</Ustrd></RmtInf></TxDtls></NtryDtls></Ntry>\n" +
          "    <Ntry><Amt Ccy=\"EUR\">290.00</Amt><CdtDbtInd>DBIT</CdtDbtInd><BookgDt><Dt>2026-01-13</Dt></BookgDt><AcctSvcrRef>E2E-102</AcctSvcrRef><NtryDtls><TxDtls><RltdPties><Cdtr><Nm>Lufthansa Airline</Nm></Cdtr></RltdPties><RmtInf><Ustrd>Berlin flight</Ustrd></RmtInf></TxDtls></NtryDtls></Ntry>\n" +
          "  </Stmt></BkToCstmrStmt>\n</Document>\n",
      ),
    },
    {
      id: "sample-pain001",
      label: "SEPA pain.001",
      name: "sepa-batch.pain001",
      kindLabel: "PAIN.001 · SEPA Credit Transfer",
      bytesBase64: utf8ToBase64(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n" +
          "<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:pain.001.001.09\">\n" +
          "  <CstmrCdtTrfInitn>\n" +
          "    <GrpHdr><MsgId>SEPA-2026-01</MsgId><NbOfTxs>2</NbOfTxs><CtrlSum>1750.00</CtrlSum></GrpHdr>\n" +
          "    <PmtInf><PmtInfId>PMT-1</PmtInfId><ReqdExctnDt>2026-01-20</ReqdExctnDt><DbtrAcct><Id><IBAN>DE89370400440532013000</IBAN></Id></DbtrAcct>\n" +
          "      <CdtTrfTxInf><PmtId><EndToEndId>PAY-01</EndToEndId></PmtId><Amt><InstdAmt Ccy=\"EUR\">1250.00</InstdAmt></Amt><Cdtr><Nm>Design Studio Paris</Nm></Cdtr><CdtrAcct><Id><IBAN>FR7630006000011234567890189</IBAN></Id></CdtrAcct><RmtInf><Ustrd>Q1 brand sprint</Ustrd></RmtInf></CdtTrfTxInf>\n" +
          "      <CdtTrfTxInf><PmtId><EndToEndId>PAY-02</EndToEndId></PmtId><Amt><InstdAmt Ccy=\"EUR\">500.00</InstdAmt></Amt><Cdtr><Nm>Cloudflare EU</Nm></Cdtr><CdtrAcct><Id><IBAN>NL91ABNA0417164300</IBAN></Id></CdtrAcct><RmtInf><Ustrd>Workers enterprise</Ustrd></RmtInf></CdtTrfTxInf>\n" +
          "    </PmtInf>\n  </CstmrCdtTrfInitn>\n</Document>\n",
      ),
    },
    {
      id: "sample-nacha",
      label: "NACHA ACH Batch",
      name: "payroll.ach",
      kindLabel: "ACH · NACHA 94-Col Payment Batch",
      bytesBase64: utf8ToBase64(
        "101 021000021 1234567892601151200A094101FIRST EXAMPLE BANK     ACME LABS INC                  \n" +
          "5200ACME LABS INC                       1234567890PPDPAYROLL   260115260115   1021000020000001\n" +
          "622021000021123456789012     0000325000EMP001         JORDAN RIVERA           0021000020000001\n" +
          "627021000021987654321098     0000045000VND002         AWS CLOUD BILLING       0021000020000002\n" +
          "820000000200042000040000000450000000003250001234567890                         021000020000001\n" +
          "9000001000001000000020004200004000000045000000000325000                                       \n",
      ),
    },
    {
      id: "sample-beancount",
      label: "Beancount Ledger",
      name: "books.beancount",
      kindLabel: "BEANCOUNT · Double-Entry Ledger",
      bytesBase64: utf8ToBase64(
        "option \"operating_currency\" \"USD\"\n\n" +
          "2026-01-05 * \"Stripe Payout\" \"Monthly subscriptions\"\n" +
          "  Assets:Checking  4800.00 USD\n" +
          "  Income:Revenue  -4800.00 USD\n\n" +
          "2026-01-10 * \"AWS Cloud\" \"Unbalanced staging entry\"\n" +
          "  Assets:Checking  -312.40 USD\n" +
          "  Expenses:Cloud  300.00 USD\n\n" +
          "2026-01-14 * \"Blue Bottle Coffee\" \"Client meeting\"\n" +
          "  Assets:Checking  -18.50 USD\n" +
          "  Expenses:Dining  18.50 USD\n",
      ),
    },
    {
      id: "sample-ledger",
      label: "Ledger Journal",
      name: "studio.ledger",
      kindLabel: "LEDGER · hledger Double-Entry",
      bytesBase64: utf8ToBase64(
        "2026-01-04 * Client Retainer  ; January milestone\n" +
          "    Assets:Checking    6400.00 USD\n" +
          "    Income:Revenue    -6400.00 USD\n\n" +
          "2026-01-09 * Studio Office Lease  ; Monthly rent\n" +
          "    Assets:Checking   -2100.00 USD\n" +
          "    Expenses:Housing   2100.00 USD\n\n" +
          "2026-01-15 * GitHub Actions  ; CI runner minutes\n" +
          "    Assets:Checking     -48.00 USD\n" +
          "    Expenses:Cloud       48.00 USD\n",
      ),
    },
    {
      id: "sample-xbrl",
      label: "XBRL Filing",
      name: "fy2026.xbrl",
      kindLabel: "XBRL · US-GAAP Financial Filing",
      bytesBase64: utf8ToBase64(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n" +
          "<xbrl xmlns=\"http://www.xbrl.org/2003/instance\" xmlns:iso4217=\"http://www.xbrl.org/2003/iso4217\" xmlns:us-gaap=\"http://fasb.org/us-gaap/2026\">\n" +
          "  <context id=\"FY2026\"><entity><identifier scheme=\"http://www.sec.gov/CIK\">0001999999</identifier></entity><period><startDate>2026-01-01</startDate><endDate>2026-12-31</endDate></period></context>\n" +
          "  <unit id=\"U1\"><measure>iso4217:USD</measure></unit>\n" +
          "  <us-gaap:Revenues contextRef=\"FY2026\" unitRef=\"U1\" decimals=\"2\">1420000.00</us-gaap:Revenues>\n" +
          "  <us-gaap:OperatingExpenses contextRef=\"FY2026\" unitRef=\"U1\" decimals=\"2\">-890000.00</us-gaap:OperatingExpenses>\n" +
          "  <us-gaap:NetIncomeLoss contextRef=\"FY2026\" unitRef=\"U1\" decimals=\"2\">530000.00</us-gaap:NetIncomeLoss>\n" +
          "</xbrl>\n",
      ),
    },
    {
      id: "sample-bib",
      label: "Research BibTeX",
      name: "transformers.bib",
      kindLabel: "BibTeX · DOI + ORCID + Dupes",
      bytesBase64: utf8ToBase64(
        "% Core architecture references\n" +
          "@inproceedings{vaswani2017attention,\n" +
          "  title = {Attention Is All You Need},\n" +
          "  author = {Vaswani, Ashish and Shazeer, Noam and Parmar, Niki},\n" +
          "  year = {2017},\n" +
          "  booktitle = {NeurIPS},\n" +
          "  doi = {https://doi.org/10.48550/arXiv.1706.03762},\n" +
          "  orcid = {0000-0002-1825-0097},\n" +
          "  keywords = {transformers, attention, nlp}\n" +
          "}\n\n" +
          "@article{lecun2015deep,\n" +
          "  title = {Deep learning},\n" +
          "  author = {LeCun, Yann and Bengio, Yoshua and Hinton, Geoffrey},\n" +
          "  year = {2015},\n" +
          "  journal = {Nature},\n" +
          "  volume = {521},\n" +
          "  pages = {436--444},\n" +
          "  doi = {10.1038/nature14539},\n" +
          "  issn = {0028-0836}\n" +
          "}\n\n" +
          "@inproceedings{vaswani2017dup,\n" +
          "  title = {Attention Is All You Need},\n" +
          "  author = {Vaswani, Ashish},\n" +
          "  year = {2017},\n" +
          "  doi = {10.48550/arXiv.1706.03762}\n" +
          "}\n",
      ),
    },
    {
      id: "sample-tex",
      label: "Manuscript LaTeX",
      name: "paper-draft.tex",
      kindLabel: "LaTeX · Draft + \\cite + Bib",
      bytesBase64: utf8ToBase64(
        "% Draft submission notes\n" +
          "\\documentclass{article}\n" +
          "\\title{Deterministic Multi-Format Graph Pipelines}\n" +
          "\\author{Ada Lovelace \\and Alan Turing}\n" +
          "\\date{2026}\n" +
          "\\begin{document}\n" +
          "\\maketitle\n" +
          "\\begin{abstract}\n" +
          "Pure-Rust scholarly conversion with checksum validation. \\todo{Tighten abstract}\n" +
          "\\end{abstract}\n" +
          "\\section{Introduction}\n" +
          "Building on \\cite{vaswani2017attention}, we unify citation graphs.\n" +
          "\\section{TODO Notes}\n" +
          "Internal reviewer notes to strip before camera-ready.\n" +
          "\\begin{thebibliography}{99}\n" +
          "\\bibitem{vaswani2017attention} Vaswani et al. (2017). Attention Is All You Need. doi:10.48550/arXiv.1706.03762\n" +
          "\\end{thebibliography}\n" +
          "\\end{document}\n",
      ),
    },
    {
      id: "sample-ttl",
      label: "Knowledge RDF Turtle",
      name: "scholarly-kg.ttl",
      kindLabel: "RDF Turtle · Linked Data Graph",
      bytesBase64: utf8ToBase64(
        "@prefix schema: <https://schema.org/> .\n" +
          "@prefix dc: <http://purl.org/dc/terms/> .\n" +
          "@prefix cito: <http://purl.org/spar/cito/> .\n" +
          "@prefix ex: <https://example.org/kg/> .\n\n" +
          "ex:paper1 a schema:ScholarlyArticle ;\n" +
          "  dc:title \"Attention Is All You Need\" ;\n" +
          "  dc:creator \"Vaswani, Ashish\" ;\n" +
          "  schema:datePublished \"2017\" ;\n" +
          "  schema:identifier \"10.48550/arXiv.1706.03762\" ;\n" +
          "  cito:cites ex:paper2 .\n\n" +
          "ex:paper2 a schema:ScholarlyArticle ;\n" +
          "  dc:title \"Deep learning\" ;\n" +
          "  dc:creator \"LeCun, Yann\" ;\n" +
          "  schema:datePublished \"2015\" ;\n" +
          "  schema:identifier \"10.1038/nature14539\" .\n",
      ),
    },
    {
      id: "sample-graphml",
      label: "Citation GraphML",
      name: "citations.graphml",
      kindLabel: "GraphML · Citation Network",
      bytesBase64: utf8ToBase64(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n" +
          "<graphml xmlns=\"http://graphml.graphdrawing.org/xmlns\">\n" +
          "  <graph id=\"G\" edgedefault=\"directed\">\n" +
          "    <node id=\"p1\"><data key=\"label\">Transformers 2017</data><data key=\"kind\">paper</data></node>\n" +
          "    <node id=\"p2\"><data key=\"label\">Deep Learning 2015</data><data key=\"kind\">paper</data></node>\n" +
          "    <node id=\"orphan\"><data key=\"label\">Unused Draft Node</data><data key=\"kind\">topic</data></node>\n" +
          "    <edge source=\"p1\" target=\"p2\"><data key=\"label\">cites</data><data key=\"weight\">1.0</data></edge>\n" +
          "    <edge source=\"p1\" target=\"p1\"><data key=\"label\">self</data><data key=\"weight\">1.0</data></edge>\n" +
          "  </graph>\n" +
          "</graphml>\n",
      ),
    },
    {
      id: "sample-gguf",
      label: "LLM Weights GGUF",
      name: "tiny-llama-q4.gguf",
      kindLabel: "GGUF v3 · Q4_K + VRAM Audit",
      bytesBase64: buildSampleGgufBase64(),
    },
    {
      id: "sample-safetensors",
      label: "Weights Safetensors",
      name: "mini-model.safetensors",
      kindLabel: "Safetensors · F32 + Metadata",
      bytesBase64: buildSampleSafetensorsBase64(),
    },
    {
      id: "sample-onnx",
      label: "Graph ONNX",
      name: "mini-mlp.onnx",
      kindLabel: "ONNX · Protobuf Ops + Weights",
      bytesBase64: buildSampleOnnxBase64(),
    },
    {
      id: "sample-npy",
      label: "Tensor NumPy",
      name: "embeddings.npy",
      kindLabel: "NumPy .npy · 4x4 Float32",
      bytesBase64: buildSampleNpyBase64(),
    },
    {
      id: "sample-hftok",
      label: "HF Tokenizer",
      name: "bpe.tokenizer.json",
      kindLabel: "HF Tokenizer · BPE Vocab + Merges",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            version: "1.0",
            added_tokens: [
              { id: 0, content: "<|bos|>", special: true },
              { id: 1, content: "<|eos|>", special: true },
            ],
            model: {
              type: "BPE",
              vocab: {
                "<|bos|>": 0,
                "<|eos|>": 1,
                "export": 2,
                "rust": 3,
                "tensor": 4,
                "model": 5,
                "weights": 6,
                "token": 7,
              },
              merges: ["e x", "ex port", "t en", "ten sor"],
            },
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-chatjsonl",
      label: "SFT Chat JSONL",
      name: "instruct.sft.jsonl",
      kindLabel: "Chat JSONL · OpenAI + PII + Dupe",
      bytesBase64: utf8ToBase64(
        [
          JSON.stringify({
            messages: [
              { role: "system", content: "You are a concise Rust systems assistant." },
              { role: "user", content: "Contact alice@example.com with key sk-proj-1234567890abcdef123456." },
              { role: "assistant", content: "I have redacted the credential and verified the Safetensors header." },
            ],
          }),
          JSON.stringify({
            messages: [
              { role: "user", content: "How many bytes per parameter does Q4_K use?" },
              { role: "assistant", content: "Roughly 0.56 bytes per parameter plus block scale overhead." },
            ],
          }),
          JSON.stringify({
            messages: [
              { role: "user", content: "How many bytes per parameter does Q4_K use?" },
              { role: "assistant", content: "Roughly 0.56 bytes per parameter plus block scale overhead." },
            ],
          }),
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-modelcard",
      label: "HF Model Card",
      name: "release.modelcard.md",
      kindLabel: "Model Card · YAML + Markdown",
      bytesBase64: utf8ToBase64(
        "---\n" +
          "model_name: Export2-Nano-7B\n" +
          "base_model: Qwen/Qwen2.5-7B-Instruct\n" +
          "license: apache-2.0\n" +
          "pipeline_tag: text-generation\n" +
          "tags:\n" +
          "  - llm\n" +
          "  - safetensors\n" +
          "  - gguf\n" +
          "---\n\n" +
          "# Export2-Nano-7B\n\n" +
          "Deterministic local-first model card with audited quantization budgets.\n",
      ),
    },
    {
      id: "sample-mleval",
      label: "Benchmark Eval",
      name: "nano-7b.eval.json",
      kindLabel: "ML Eval · MMLU / HumanEval / GSM8K",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            model_name: "Export2-Nano-7B",
            harness: "lm-eval",
            results: {
              mmlu: { acc: 0.742, samples: 14042, latency_ms: 18.4 },
              humaneval: { "pass@1": 0.689, samples: 164, latency_ms: 42.1 },
              gsm8k: { exact_match: 0.815, samples: 1319, latency_ms: 35.0 },
              hellaswag: { acc_norm: 0.841, samples: 10042, latency_ms: 12.2 },
            },
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-peft",
      label: "LoRA Adapter",
      name: "adapter_config.json",
      kindLabel: "PEFT / LoRA · r=16 alpha=32",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            peft_type: "LORA",
            base_model_name_or_path: "Qwen/Qwen2.5-7B-Instruct",
            r: 16,
            lora_alpha: 32,
            lora_dropout: 0.05,
            target_modules: ["q_proj", "k_proj", "v_proj", "o_proj"],
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-dcm",
      label: "DICOM CT Slice",
      name: "phantom_ct.dcm",
      kindLabel: "DICOM Part-10 · CT 16x16 + PHI",
      bytesBase64: buildSampleDicomBase64(),
    },
    {
      id: "sample-hl7",
      label: "HL7 v2 Lab ORU",
      name: "lab_panel.hl7",
      kindLabel: "HL7 v2.5.1 · ORU^R01 + PHI",
      bytesBase64: utf8ToBase64(
        [
          "MSH|^~\\&|LABSYS|MERCY_HOSP|||202601151030||ORU^R01|MSG1001|P|2.5.1",
          "PID|1||MRN90210||DOE^JANE||19840512|F|||123 MAIN ST^BOSTON^MA^02115||555-014-9988||||||123-45-6789",
          "PV1|1|O|||||SMITH^ALICE^MD",
          "OBR|1||ACC-2026-44|BMP^Basic Metabolic Panel",
          "OBX|1|NM|2345-7^Glucose||148|mg/dL|70-99|H|||F|||202601151015",
          "OBX|2|NM|8310-5^Body Temp||99.5|degF|97-99|H|||F|||202601151015",
          "OBX|3|NM|718-7^Hemoglobin||13.8|g/dl|12-16|N|||F|||202601151015",
          "NTE|1|L|Follow-up emailed to jane.doe@clinic.org (555-014-9988).",
        ].join("\r") + "\r",
      ),
    },
    {
      id: "sample-fhir",
      label: "FHIR R4 Bundle",
      name: "patient_labs.fhir.json",
      kindLabel: "FHIR R4 JSON · Bundle + Labs",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            resourceType: "Bundle",
            type: "collection",
            entry: [
              {
                resource: {
                  resourceType: "Patient",
                  id: "pat-42",
                  identifier: [{ value: "MRN774411" }],
                  name: [{ text: "John Carter" }],
                  gender: "male",
                  birthDate: "1978-09-21",
                  telecom: [{ system: "phone", value: "555-019-2233" }],
                },
              },
              {
                resource: {
                  resourceType: "Observation",
                  id: "obs-glu",
                  status: "final",
                  code: { coding: [{ code: "2345-7", display: "Glucose" }] },
                  valueQuantity: { value: 180.18, unit: "mg/dL" },
                  referenceRange: [{ text: "70-99" }],
                  interpretation: [{ coding: [{ code: "H", display: "High" }] }],
                  effectiveDateTime: "2026-01-15T10:15:00Z",
                },
              },
              {
                resource: {
                  resourceType: "Observation",
                  id: "obs-hr",
                  status: "final",
                  code: { coding: [{ code: "8867-4", display: "Heart Rate" }] },
                  valueQuantity: { value: 72, unit: "bpm" },
                  effectiveDateTime: "2026-01-15T10:15:00Z",
                },
              },
            ],
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-fhirndjson",
      label: "FHIR Bulk NDJSON",
      name: "bulk_export.fhir.ndjson",
      kindLabel: "FHIR R4 NDJSON · Bulk Export",
      bytesBase64: utf8ToBase64(
        [
          JSON.stringify({
            resourceType: "Patient",
            id: "pat-88",
            name: [{ given: ["Elena"], family: "Vance" }],
            gender: "female",
            birthDate: "1990-03-11",
          }),
          JSON.stringify({
            resourceType: "Observation",
            id: "obs-chol",
            status: "final",
            code: { coding: [{ code: "2093-3", display: "Cholesterol" }] },
            valueQuantity: { value: 232.02, unit: "mg/dL" },
            interpretation: [{ coding: [{ code: "H" }] }],
          }),
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-cda",
      label: "C-CDA Summary",
      name: "discharge.cda",
      kindLabel: "HL7 C-CDA XML · Clinical Doc",
      bytesBase64: utf8ToBase64(
        `<?xml version="1.0" encoding="UTF-8"?>\n<ClinicalDocument xmlns="urn:hl7-org:v3">\n  <title>Discharge Lab Summary</title>\n  <recordTarget><patientRole>\n    <id extension="MRN551234"/>\n    <telecom value="tel:555-012-3456"/>\n    <patient>\n      <name><given>Clara</given><family>Oswald</family></name>\n      <administrativeGenderCode code="F"/>\n      <birthTime value="19861123"/>\n    </patient>\n  </patientRole></recordTarget>\n  <component><structuredBody><component><section>\n    <entry><observation classCode="OBS" moodCode="EVN">\n      <code code="2345-7" displayName="Glucose"/>\n      <value value="126.1" unit="mg/dL"/>\n      <interpretationCode code="H"/>\n    </observation></entry>\n    <text><paragraph>Patient discharged stable; notify clara@hospital.org.</paragraph></text>\n  </section></component></structuredBody></component>\n</ClinicalDocument>\n`,
      ),
    },
    {
      id: "sample-edf",
      label: "EDF+ EEG/ECG",
      name: "sleep_eeg.edf",
      kindLabel: "EDF+ Binary · 2ch 64 Hz",
      bytesBase64: buildSampleEdfBase64(),
    },
    {
      id: "sample-nii",
      label: "NIfTI-1 Brain MR",
      name: "brain_t1.nii",
      kindLabel: "NIfTI-1 · 16x16x1 MR Slice",
      bytesBase64: buildSampleNiftiBase64(),
    },
    {
      id: "sample-wfdb",
      label: "WFDB ECG Header",
      name: "mit100.hea",
      kindLabel: "PhysioNet WFDB · 2-Lead ECG",
      bytesBase64: utf8ToBase64(
        [
          "mit100 2 360 180",
          "mit100.dat 212 200/mV 11 1024 995 -22131 0 MLII",
          "mit100.dat 212 200/mV 11 1024 1011 20052 0 V5",
          "# 69 M 1085 1629 x1 contact nurse@cardio.org",
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-astm",
      label: "ASTM Lab Analyzer",
      name: "chem_panel.astm",
      kindLabel: "ASTM E1394 · Chemistry Panel",
      bytesBase64: utf8ToBase64(
        [
          "H|\\^&|||CHEM_ANALYZER||||||||1|20260115100000",
          "P|1|MRN33109|||MILLER^DAVID||19720704|M||45 OAK AVE||555-017-8899|",
          "O|1|SPEC-991||^^^CHEM|R",
          "R|1|^^^GLU|162.2|mg/dL|70-99|H||F||||20260115100100",
          "R|2|^^^WT|180|lb|120-200|N||F||||20260115100100",
          "C|1|L|Repeat fasting check for MRN33109|G",
          "L|1|N",
        ].join("\r") + "\r",
      ),
    },
    {
      id: "sample-vox",
      label: "Voxel Mech (VOX)",
      name: "mech_cube.vox",
      kindLabel: "MagicaVoxel VOX · 3D Voxel Model",
      bytesBase64: buildSampleVoxBase64(),
    },
    {
      id: "sample-bvh",
      label: "Walk Mocap (BVH)",
      name: "hero_walk.bvh",
      kindLabel: "BVH Mocap · Skeletal Animation",
      bytesBase64: utf8ToBase64(
        [
          "HIERARCHY",
          "ROOT Hips",
          "{",
          "  OFFSET 0.00 0.00 0.00",
          "  CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation",
          "  JOINT Spine",
          "  {",
          "    OFFSET 0.00 12.00 0.00",
          "    CHANNELS 3 Zrotation Xrotation Yrotation",
          "    JOINT Head",
          "    {",
          "      OFFSET 0.00 10.00 0.00",
          "      CHANNELS 3 Zrotation Xrotation Yrotation",
          "      End Site",
          "      {",
          "        OFFSET 0.00 6.00 0.00",
          "      }",
          "    }",
          "  }",
          "}",
          "MOTION",
          "Frames: 4",
          "Frame Time: 0.016667",
          "0.0 0.0 0.0 0.0 0.0 0.0 1.0 0.0 0.0 0.0 2.0 0.0",
          "0.0 1.0 0.5 0.0 2.0 0.0 2.0 1.0 0.0 0.0 4.0 0.0",
          "0.0 2.0 1.0 0.0 4.0 0.0 3.0 2.0 0.0 0.0 6.0 0.0",
          "0.0 1.0 1.5 0.0 2.0 0.0 2.0 1.0 0.0 0.0 4.0 0.0",
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-tmx",
      label: "Dungeon Map (TMX)",
      name: "dungeon_01.tmx",
      kindLabel: "Tiled TMX · 2D Tilemap",
      bytesBase64: utf8ToBase64(
        `<?xml version="1.0" encoding="UTF-8"?>\n` +
          `<map version="1.10" orientation="orthogonal" width="6" height="4" tilewidth="16" tileheight="16">\n` +
          `  <layer id="1" name="Ground" width="6" height="4">\n` +
          `    <data encoding="csv">\n1,1,1,1,1,1,\n1,2,2,2,2,1,\n1,2,3,3,2,1,\n1,1,1,1,1,1\n    </data>\n` +
          `  </layer>\n` +
          `  <layer id="2" name="DebugGrid" width="6" height="4" visible="0">\n` +
          `    <data encoding="csv">\n0,0,0,0,0,0,\n0,4,0,0,4,0,\n0,0,0,0,0,0,\n0,0,0,0,0,0\n    </data>\n` +
          `  </layer>\n` +
          `  <objectgroup id="3" name="Entities">\n` +
          `    <object id="10" name="PlayerSpawn" x="32" y="32" width="16" height="16"/>\n` +
          `    <object id="11" name="BossChest" x="64" y="32" width="16" height="16"/>\n` +
          `  </objectgroup>\n` +
          `</map>\n`,
      ),
    },
    {
      id: "sample-ldtk",
      label: "Cavern Level (LDtk)",
      name: "cavern.ldtk",
      kindLabel: "LDtk Level · Grid & Entities",
      bytesBase64: utf8ToBase64(
        JSON.stringify(
          {
            jsonVersion: "1.5.3",
            defaultGridSize: 16,
            levels: [
              {
                identifier: "Cavern_01",
                pxWid: 96,
                pxHei: 64,
                layerInstances: [
                  {
                    __identifier: "Collisions",
                    __type: "IntGrid",
                    __cWid: 6,
                    __cHei: 4,
                    __opacity: 1,
                    visible: true,
                    intGridCsv: [1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 0, 2, 2, 0, 1, 1, 1, 1, 1, 1, 1],
                    entityInstances: [],
                  },
                  {
                    __identifier: "ScratchNotes",
                    __type: "IntGrid",
                    __cWid: 6,
                    __cHei: 4,
                    __opacity: 0.5,
                    visible: false,
                    intGridCsv: [0, 0, 0, 0, 0, 0],
                    entityInstances: [],
                  },
                  {
                    __identifier: "Entities",
                    __type: "Entities",
                    __cWid: 6,
                    __cHei: 4,
                    __opacity: 1,
                    visible: true,
                    intGridCsv: [],
                    entityInstances: [
                      { __identifier: "Hero", px: [16, 32], width: 16, height: 16 },
                      { __identifier: "Torch", px: [64, 16], width: 16, height: 16 },
                    ],
                  },
                ],
              },
            ],
          },
          null,
          2,
        ),
      ),
    },
    {
      id: "sample-aseprite",
      label: "Hero Sprite (Aseprite)",
      name: "hero_idle.aseprite",
      kindLabel: "Aseprite · Animated Pixel Sprite",
      bytesBase64: buildSampleAsepriteBase64(),
    },
    {
      id: "sample-bmfont",
      label: "Pixel HUD Font (BMFont)",
      name: "hud_16.fnt",
      kindLabel: "BMFont · Bitmap Font Atlas",
      bytesBase64: utf8ToBase64(
        [
          'info face="Export2Pixel" size=16 bold=0 italic=0 unicode=1 padding=0,0,0,0 spacing=1,1',
          "common lineHeight=20 base=14 scaleW=128 scaleH=128 pages=1 packed=0",
          'page id=0 file="hud_16_0.png"',
          "chars count=4",
          "char id=65 x=2 y=2 width=12 height=16 xoffset=0 yoffset=0 xadvance=13 page=0 chnl=15",
          "char id=66 x=16 y=2 width=12 height=16 xoffset=0 yoffset=0 xadvance=13 page=0 chnl=15",
          "char id=67 x=30 y=2 width=12 height=16 xoffset=0 yoffset=0 xadvance=13 page=0 chnl=15",
          "char id=86 x=44 y=2 width=12 height=16 xoffset=0 yoffset=0 xadvance=12 page=0 chnl=15",
          "kernings count=2",
          "kerning first=65 second=86 amount=-1",
          "kerning first=66 second=67 amount=0",
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-atlas",
      label: "Sprite Sheet (Atlas)",
      name: "ui_icons.atlas",
      kindLabel: "Spine / libGDX · Texture Atlas",
      bytesBase64: utf8ToBase64(
        [
          "",
          "ui_icons.png",
          "size: 256,256",
          "format: RGBA8888",
          "filter: Linear,Linear",
          "repeat: none",
          "sword_idle",
          "  rotate: false",
          "  xy: 4, 4",
          "  size: 48, 48",
          "  orig: 48, 48",
          "  offset: 0, 0",
          "  index: -1",
          "shield_gold",
          "  rotate: false",
          "  xy: 60, 4",
          "  size: 48, 48",
          "  orig: 48, 48",
          "  offset: 0, 0",
          "  index: -1",
          "potion_red",
          "  rotate: true",
          "  xy: 116, 4",
          "  size: 24, 32",
          "  orig: 24, 32",
          "  offset: 0, 0",
          "  index: -1",
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-mtl",
      label: "PBR Armor Kit (MTL)",
      name: "armor_pbr.mtl",
      kindLabel: "Wavefront PBR · Material Library",
      bytesBase64: utf8ToBase64(
        [
          "# Exported from DCC pipeline",
          "newmtl SteelPlate",
          "Kd 0.72 0.76 0.82",
          "Ks 0.90 0.90 0.90",
          "Ns 250.0",
          "d 1.0",
          "Pr 0.25",
          "Pm 0.92",
          "map_Kd textures\\steel_albedo.png",
          "map_Bump textures\\steel_normal.png",
          "",
          "newmtl LeatherStrap",
          "Kd 0.42 0.24 0.14",
          "Ks 0.15 0.15 0.15",
          "Ns 32.0",
          "d 1.0",
          "Pr 1.35",
          "Pm 0.0",
          "map_Kd textures/leather_albedo.png",
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-yarn",
      label: "NPC Quest (Yarn)",
      name: "blacksmith.yarn",
      kindLabel: "Yarn Spinner · Dialogue Graph",
      bytesBase64: utf8ToBase64(
        [
          "// Quest intro dialogue",
          "title: Start",
          "tags: intro hub",
          "---",
          "Blacksmith: Need a sharper blade for the cavern?",
          "-> Forge Iron Sword",
          "  <<jump ForgeSword>>",
          "-> Leave",
          "  <<jump Farewell>>",
          "===",
          "",
          "title: ForgeSword",
          "tags: quest",
          "---",
          "Blacksmith: Hand over two ingots and stand back.",
          "===",
          "",
          "title: UnusedDebugNode",
          "tags: debug",
          "---",
          "Dev: Placeholder line.",
          "===",
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-dbc",
      label: "Powertrain CAN (DBC)",
      name: "powertrain.dbc",
      kindLabel: "CAN Database · Signals & ECUs",
      bytesBase64: utf8ToBase64(
        [
          'VERSION "1.0"',
          "",
          "NS_ :",
          "",
          "BS_:",
          "",
          "BU_: EngineECU BrakeECU DashECU",
          "",
          "BO_ 256 EngineStatus: 8 EngineECU",
          ' SG_ EngineRPM : 0|16@1+ (0.25,0) [0|8000] "rpm" DashECU',
          ' SG_ VehicleSpeed : 16|16@1+ (0.1,0) [0|200] "mph" DashECU',
          ' SG_ CoolantTemp : 32|8@1+ (1,-40) [-40|260] "degF" DashECU',
          "",
          'CM_ BO_ 256 "Primary powertrain telemetry frame";',
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-canasc",
      label: "CAN Bus Trace (ASC)",
      name: "road_test.canasc",
      kindLabel: "Vector CAN Trace · Frames & Errors",
      bytesBase64: utf8ToBase64(
        [
          "date Tue Dec 29 12:00:00.000 pm 2026",
          "base hex  timestamps absolute",
          "Begin Triggerblock Tue Dec 29 12:00:00.000 pm 2026",
          "// Bench capture with 1 error frame",
          "  10.000000 1  100             Rx   d 8 1A 2B 00 40 00 00 00 00",
          "  10.050000 1  201             Rx   d 8 05 00 12 34 00 00 00 00",
          "  10.080000 1  ErrorFrame",
          "  10.100000 1  100             Rx   d 8 1F 30 00 42 00 00 00 00",
          "  10.200000 1  100             Rx   d 8 24 35 00 45 00 00 00 00",
          "End TriggerBlock",
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-candump",
      label: "SocketCAN Stream (candump)",
      name: "can0_log.candump",
      kindLabel: "SocketCAN · Linux CAN Dump",
      bytesBase64: utf8ToBase64(
        [
          "# SocketCAN candump -L recording",
          "(1700000100.000000) can0 100#1A2B004000000000",
          "(1700000100.050000) can0 201#0500123400000000",
          "(1700000100.075000) can0 20000004#0000000000000000",
          "(1700000100.100000) can0 100#2231004400000000",
          "(1700000100.200000) can0 100#2837004800000000",
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-mcap",
      label: "ROS 2 Bag (MCAP)",
      name: "rover_nav.mcap",
      kindLabel: "Foxglove / ROS 2 · Binary MCAP",
      bytesBase64: buildSampleMcapBase64(),
    },
    {
      id: "sample-urdf",
      label: "6-DOF Arm (URDF)",
      name: "arm_robot.urdf",
      kindLabel: "ROS URDF · Robot Kinematics",
      bytesBase64: utf8ToBase64(
        [
          '<?xml version="1.0" encoding="UTF-8"?>',
          '<robot name="export2_arm">',
          '  <link name="base_link">',
          '    <inertial><mass value="4.500"/></inertial>',
          '    <visual><geometry><box size="0.3 0.3 0.1"/></geometry></visual>',
          "  </link>",
          '  <link name="shoulder_link">',
          '    <inertial><mass value="1.800"/></inertial>',
          '    <visual><geometry><cylinder size="0.1 0.1 0.4"/></geometry></visual>',
          "  </link>",
          '  <link name="wrist_link">',
          '    <visual><geometry><sphere size="0.08 0.08 0.08"/></geometry></visual>',
          "  </link>",
          '  <joint name="shoulder_pan" type="revolute">',
          '    <parent link="base_link"/>',
          '    <child link="shoulder_link"/>',
          '    <origin xyz="0 0 0.15" rpy="0 0 0"/>',
          '    <limit lower="-3.14" upper="3.14" effort="120.0" velocity="3.5"/>',
          "  </joint>",
          '  <joint name="wrist_pitch" type="revolute">',
          '    <parent link="shoulder_link"/>',
          '    <child link="wrist_link"/>',
          '    <origin xyz="0 0 0.40" rpy="0 0 0"/>',
          "  </joint>",
          "</robot>",
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-gsdf",
      label: "Gazebo Rover World (SDF)",
      name: "mars_yard.world",
      kindLabel: "Gazebo SDF · Simulation World",
      bytesBase64: utf8ToBase64(
        [
          '<?xml version="1.0" encoding="UTF-8"?>',
          '<sdf version="1.9">',
          '  <world name="mars_yard">',
          "    <gravity>0 0 -3.72</gravity>",
          '    <model name="rover_v2">',
          '      <link name="chassis"><inertial><mass>12.5</mass></inertial></link>',
          '      <link name="wheel_fl"><inertial><mass>1.2</mass></inertial></link>',
          '      <joint name="drive_fl" type="revolute">',
          "        <parent>chassis</parent>",
          "        <child>wheel_fl</child>",
          "        <axis><limit><lower>-3.14</lower><upper>3.14</upper><effort>80</effort><velocity>4.0</velocity></limit></axis>",
          "      </joint>",
          "    </model>",
          "  </world>",
          "</sdf>",
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-nmea",
      label: "GNSS Track (NMEA)",
      name: "flight_gps.nmea",
      kindLabel: "NMEA-0183 · GPS/IMU Sentences",
      bytesBase64: utf8ToBase64(
        [
          "$GPGGA,120000.00,3746.4940,N,12225.1640,W,1,09,0.8,42.5,M,0.0,M,,*75",
          "$GPGGA,120001.00,3746.5120,N,12225.1400,W,1,09,0.8,48.2,M,0.0,M,,*70",
          "$GPGGA,120002.00,3746.5300,N,12225.1120,W,1,08,0.9,55.0,M,0.0,M,,*00",
        ].join("\r\n") + "\r\n",
      ),
    },
    {
      id: "sample-influxlp",
      label: "IoT Sensors (Influx LP)",
      name: "fleet_metrics.lp",
      kindLabel: "InfluxDB LP · Time-Series Metrics",
      bytesBase64: utf8ToBase64(
        [
          "# Edge IoT telemetry batch",
          "motor_temp,rig=rover01,unit=degF temp=185.0 1700000000000000000",
          "motor_temp,rig=rover01,unit=degF temp=190.4 1700000000100000000",
          "battery_v,rig=rover01 voltage=48.2,current=12.4 1700000000200000000",
          "battery_v,rig=rover01 voltage=48.1,current=13.1 1700000000300000000",
        ].join("\n") + "\n",
      ),
    },
    {
      id: "sample-waypoints",
      label: "Drone Mission (Waypoints)",
      name: "survey_flight.waypoints",
      kindLabel: "MAVLink · QGC WPL 110 Mission",
      bytesBase64: utf8ToBase64(
        [
          "QGC WPL 110",
          "0\t1\t0\t16\t0\t0\t0\t0\t37.774929\t-122.419416\t15.0\t1",
          "1\t0\t3\t22\t0\t0\t0\t0\t37.775210\t-122.418900\t145.0\t1",
          "2\t0\t3\t16\t0\t0\t0\t0\t37.776100\t-122.417500\t160.0\t1",
          "3\t0\t3\t20\t0\t0\t0\t0\t37.774929\t-122.419416\t30.0\t1",
        ].join("\n") + "\n",
      ),
    },
  ];
  return cachedSamples;
}

function encodeDstStep(dxIn: number, dyIn: number, flags = 0): [number, number, number] {
  let dx = dxIn;
  let dy = dyIn;
  let b0 = 0;
  let b1 = 0;
  let b2 = flags | 0x03;
  if (dx >= 41) { b2 |= 0x04; dx -= 81; } else if (dx <= -41) { b2 |= 0x08; dx += 81; }
  if (dx >= 14) { b1 |= 0x04; dx -= 27; } else if (dx <= -14) { b1 |= 0x08; dx += 27; }
  if (dx >= 5) { b0 |= 0x04; dx -= 9; } else if (dx <= -5) { b0 |= 0x08; dx += 9; }
  if (dx >= 2) { b1 |= 0x01; dx -= 3; } else if (dx <= -2) { b1 |= 0x02; dx += 3; }
  if (dx >= 1) { b0 |= 0x01; } else if (dx <= -1) { b0 |= 0x02; }
  if (dy >= 41) { b2 |= 0x20; dy -= 81; } else if (dy <= -41) { b2 |= 0x10; dy += 81; }
  if (dy >= 14) { b1 |= 0x20; dy -= 27; } else if (dy <= -14) { b1 |= 0x10; dy += 27; }
  if (dy >= 5) { b0 |= 0x20; dy -= 9; } else if (dy <= -5) { b0 |= 0x10; dy += 9; }
  if (dy >= 2) { b1 |= 0x80; dy -= 3; } else if (dy <= -2) { b1 |= 0x40; dy += 3; }
  if (dy >= 1) { b0 |= 0x80; } else if (dy <= -1) { b0 |= 0x40; }
  return [b0, b1, b2];
}

function buildSampleDstBase64(): string {
  const packets: [number, number, number][] = [
    // Thread 1: 24x24mm diamond border (in 0.1mm units)
    encodeDstStep(120, 0),
    encodeDstStep(0, 120),
    encodeDstStep(-120, 0),
    encodeDstStep(0, -120),
    // Color change to Thread 2
    [0x00, 0x00, 0xc3],
    // Jump inside + inner star stitch
    encodeDstStep(30, 30, 0x80),
    encodeDstStep(60, 60),
    encodeDstStep(-60, 0),
    encodeDstStep(60, -60),
    [0x00, 0x00, 0xf3],
  ];
  const headerStr =
    "LA:EXPORT2_EMBLEM  \rST:     10\rCO:  1\r+X:  120\r-X:    0\r+Y:  120\r-Y:    0\rAX:+00000\rAY:+00000\rMX:+00000\rMY:+00000\rPD:******\r\x1a";
  const out = new Uint8Array(512 + packets.length * 3);
  out.fill(0x20, 0, 512);
  for (let i = 0; i < headerStr.length && i < 512; i++) {
    out[i] = headerStr.charCodeAt(i);
  }
  let off = 512;
  for (const [b0, b1, b2] of packets) {
    out[off++] = b0;
    out[off++] = b1;
    out[off++] = b2;
  }
  return bytesToBase64(out);
}

function buildSampleMxlBase64(): string {
  const containerXml =
    '<?xml version="1.0" encoding="UTF-8"?>\n' +
    '<container><rootfiles><rootfile full-path="score.musicxml" media-type="application/vnd.recordare.musicxml+xml"/></rootfiles></container>\n';
  const scoreXml =
    '<?xml version="1.0" encoding="UTF-8"?>\n' +
    '<score-partwise version="4.0">\n' +
    "  <work><work-title>Canon in D</work-title></work>\n" +
    '  <part-list><score-part id="P1"><part-name>Strings</part-name></score-part></part-list>\n' +
    '  <part id="P1"><measure number="1">\n' +
    "    <attributes><divisions>2</divisions><key><fifths>2</fifths><mode>major</mode></key><time><beats>4</beats><beat-type>4</beat-type></time></attributes>\n" +
    '    <direction><sound tempo="104"/></direction>\n' +
    '    <note><pitch><step>F</step><alter>1</alter><octave>4</octave></pitch><duration>2</duration><tie type="start"/><type>quarter</type></note>\n' +
    '    <note><pitch><step>F</step><alter>1</alter><octave>4</octave></pitch><duration>2</duration><tie type="stop"/><type>quarter</type></note>\n' +
    "    <note><pitch><step>E</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type></note>\n" +
    "    <note><pitch><step>D</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type></note>\n" +
    "  </measure></part>\n</score-partwise>\n";
  return bytesToBase64(
    buildStoredZip([
      { path: "META-INF/container.xml", data: new TextEncoder().encode(containerXml) },
      { path: "score.musicxml", data: new TextEncoder().encode(scoreXml) },
    ]),
  );
}

function crc32Bytes(data: Uint8Array): number {
  let crc = 0xffffffff;
  for (let i = 0; i < data.length; i++) {
    crc ^= data[i];
    for (let b = 0; b < 8; b++) {
      crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0);
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function buildStoredZip(files: { path: string; data: Uint8Array }[]): Uint8Array {
  const enc = new TextEncoder();
  const locals: Uint8Array[] = [];
  const centrals: Uint8Array[] = [];
  let offset = 0;
  for (const f of files) {
    const nameBytes = enc.encode(f.path);
    const crc = crc32Bytes(f.data);
    const lh = new Uint8Array(30 + nameBytes.length + f.data.length);
    const lv = new DataView(lh.buffer);
    lv.setUint32(0, 0x04034b50, true);
    lv.setUint16(4, 20, true);
    lv.setUint32(14, crc, true);
    lv.setUint32(18, f.data.length, true);
    lv.setUint32(22, f.data.length, true);
    lv.setUint16(26, nameBytes.length, true);
    lh.set(nameBytes, 30);
    lh.set(f.data, 30 + nameBytes.length);
    locals.push(lh);

    const ch = new Uint8Array(46 + nameBytes.length);
    const cv = new DataView(ch.buffer);
    cv.setUint32(0, 0x02014b50, true);
    cv.setUint16(4, 20, true);
    cv.setUint16(6, 20, true);
    cv.setUint32(16, crc, true);
    cv.setUint32(20, f.data.length, true);
    cv.setUint32(24, f.data.length, true);
    cv.setUint16(28, nameBytes.length, true);
    cv.setUint32(42, offset, true);
    ch.set(nameBytes, 46);
    centrals.push(ch);
    offset += lh.length;
  }
  const cdSize = centrals.reduce((a, b) => a + b.length, 0);
  const eocd = new Uint8Array(22);
  const ev = new DataView(eocd.buffer);
  ev.setUint32(0, 0x06054b50, true);
  ev.setUint16(8, files.length, true);
  ev.setUint16(10, files.length, true);
  ev.setUint32(12, cdSize, true);
  ev.setUint32(16, offset, true);

  const out = new Uint8Array(offset + cdSize + 22);
  let pos = 0;
  for (const l of locals) { out.set(l, pos); pos += l.length; }
  for (const c of centrals) { out.set(c, pos); pos += c.length; }
  out.set(eocd, pos);
  return out;
}

function buildUstarTar(files: { path: string; data: Uint8Array; mode?: number }[]): Uint8Array {
  const enc = new TextEncoder();
  const chunks: Uint8Array[] = [];
  for (const f of files) {
    const hdr = new Uint8Array(512);
    const nb = enc.encode(f.path);
    hdr.set(nb.subarray(0, 100), 0);
    const writeOct = (off: number, width: number, val: number) => {
      const s = val.toString(8).padStart(width - 1, "0");
      for (let i = 0; i < width - 1; i++) hdr[off + i] = s.charCodeAt(i);
      hdr[off + width - 1] = 0;
    };
    writeOct(100, 8, f.mode ?? 0o644);
    writeOct(108, 8, 0);
    writeOct(116, 8, 0);
    writeOct(124, 12, f.data.length);
    writeOct(136, 12, 1700000000);
    hdr.fill(0x20, 148, 156);
    hdr[156] = 0x30; // '0' regular file
    hdr.set(enc.encode("ustar\0"), 257);
    hdr.set(enc.encode("00"), 263);
    let sum = 0;
    for (let i = 0; i < 512; i++) sum += hdr[i];
    const cksum = `${sum.toString(8).padStart(6, "0")}\0 `;
    hdr.set(enc.encode(cksum), 148);
    chunks.push(hdr);

    const pad = (512 - (f.data.length % 512)) % 512;
    const body = new Uint8Array(f.data.length + pad);
    body.set(f.data, 0);
    chunks.push(body);
  }
  chunks.push(new Uint8Array(1024));
  const total = chunks.reduce((a, b) => a + b.length, 0);
  const out = new Uint8Array(total);
  let pos = 0;
  for (const c of chunks) { out.set(c, pos); pos += c.length; }
  return out;
}

function buildStoredGzip(data: Uint8Array, fname?: string): Uint8Array {
  const enc = new TextEncoder();
  const fnameBytes = fname ? enc.encode(fname) : null;
  const flg = fnameBytes ? 0x08 : 0x00;
  const headerLen = 10 + (fnameBytes ? fnameBytes.length + 1 : 0);
  // Raw DEFLATE stored blocks (max 65535 bytes per block)
  const blocks: Uint8Array[] = [];
  let offset = 0;
  do {
    const chunkLen = Math.min(65535, data.length - offset);
    const isFinal = offset + chunkLen >= data.length ? 1 : 0;
    const blk = new Uint8Array(5 + chunkLen);
    blk[0] = isFinal;
    blk[1] = chunkLen & 0xff;
    blk[2] = (chunkLen >>> 8) & 0xff;
    const nlen = (~chunkLen) & 0xffff;
    blk[3] = nlen & 0xff;
    blk[4] = (nlen >>> 8) & 0xff;
    blk.set(data.subarray(offset, offset + chunkLen), 5);
    blocks.push(blk);
    offset += chunkLen;
  } while (offset < data.length);

  const deflateLen = blocks.reduce((a, b) => a + b.length, 0);
  const out = new Uint8Array(headerLen + deflateLen + 8);
  out[0] = 0x1f;
  out[1] = 0x8b;
  out[2] = 0x08;
  out[3] = flg;
  out[9] = 0x03; // Unix OS
  let pos = 10;
  if (fnameBytes) {
    out.set(fnameBytes, pos);
    pos += fnameBytes.length;
    out[pos++] = 0;
  }
  for (const b of blocks) { out.set(b, pos); pos += b.length; }
  const dv = new DataView(out.buffer);
  dv.setUint32(pos, crc32Bytes(data), true);
  dv.setUint32(pos + 4, data.length >>> 0, true);
  return out;
}

function buildCpioNewc(files: { path: string; data: Uint8Array; mode?: number }[]): Uint8Array {
  const enc = new TextEncoder();
  const chunks: Uint8Array[] = [];
  const pushRec = (ino: number, modeFull: number, name: string, data: Uint8Array) => {
    const nb = enc.encode(name);
    const hex = (v: number) => (v >>> 0).toString(16).toUpperCase().padStart(8, "0");
    const hdrStr =
      `070701${hex(ino)}${hex(modeFull)}${hex(0)}${hex(0)}${hex(1)}${hex(0)}${hex(data.length)}` +
      `${hex(0)}${hex(0)}${hex(0)}${hex(0)}${hex(nb.length + 1)}${hex(0)}`;
    const hdr = enc.encode(hdrStr);
    const namePad = (4 - ((110 + nb.length + 1) % 4)) % 4;
    const dataPad = (4 - (data.length % 4)) % 4;
    const rec = new Uint8Array(110 + nb.length + 1 + namePad + data.length + dataPad);
    rec.set(hdr, 0);
    rec.set(nb, 110);
    rec.set(data, 110 + nb.length + 1 + namePad);
    chunks.push(rec);
  };
  files.forEach((f, idx) => pushRec(idx + 1, 0o100000 | (f.mode ?? 0o644), f.path, f.data));
  pushRec(0, 0, "TRAILER!!!", new Uint8Array(0));
  const total = chunks.reduce((a, b) => a + b.length, 0);
  const out = new Uint8Array(total);
  let pos = 0;
  for (const c of chunks) { out.set(c, pos); pos += c.length; }
  return out;
}

function buildUnixAr(files: { name: string; data: Uint8Array }[]): Uint8Array {
  const enc = new TextEncoder();
  const chunks: Uint8Array[] = [enc.encode("!<arch>\n")];
  for (const f of files) {
    const hdrStr =
      `${f.name.slice(0, 16).padEnd(16, " ")}` +
      `${"0".padEnd(12, " ")}${"0".padEnd(6, " ")}${"0".padEnd(6, " ")}` +
      `${"100644".padEnd(8, " ")}${String(f.data.length).padEnd(10, " ")}\`\n`;
    chunks.push(enc.encode(hdrStr));
    chunks.push(f.data);
    if (f.data.length % 2 === 1) chunks.push(new Uint8Array([0x0a]));
  }
  const total = chunks.reduce((a, b) => a + b.length, 0);
  const out = new Uint8Array(total);
  let pos = 0;
  for (const c of chunks) { out.set(c, pos); pos += c.length; }
  return out;
}

function buildSampleZipBase64(): string {
  const enc = new TextEncoder();
  const readme = enc.encode("# Release Bundle v1.4\nPackaged with Export2 pure-Rust archive engine.\n");
  const config = enc.encode('{"service":"export2-api","version":"1.4.0","workers":8}\n');
  const script = enc.encode("#!/bin/sh\necho 'Deploying release v1.4'\n");
  return bytesToBase64(
    buildStoredZip([
      { path: "release-v1.4/README.md", data: readme },
      { path: "release-v1.4/config/app.json", data: config },
      { path: "release-v1.4/bin/deploy.sh", data: script },
      { path: "release-v1.4/config/app-copy.json", data: config },
      { path: "__MACOSX/release-v1.4/._README.md", data: enc.encode("junk") },
      { path: "release-v1.4/.DS_Store", data: enc.encode("dsstore") },
    ]),
  );
}

function buildSampleTarBase64(): string {
  const enc = new TextEncoder();
  return bytesToBase64(
    buildUstarTar([
      { path: "app/index.html", data: enc.encode("<!doctype html><h1>Export2 Deploy</h1>\n") },
      { path: "app/styles.css", data: enc.encode("body { background: #0b1120; color: #f8fafc; }\n") },
      { path: "app/run.sh", data: enc.encode("#!/bin/sh\nexec ./server\n"), mode: 0o755 },
    ]),
  );
}

function buildSampleTarGzBase64(): string {
  const enc = new TextEncoder();
  const tar = buildUstarTar([
    { path: "service-2.0/server.rs", data: enc.encode("fn main() { println!(\"Export2 service ready\"); }\n") },
    { path: "service-2.0/Cargo.toml", data: enc.encode("[package]\nname = \"service\"\nversion = \"2.0.0\"\n") },
    { path: "service-2.0/README.md", data: enc.encode("# Service 2.0\nZero-dependency tarball.\n") },
  ]);
  return bytesToBase64(buildStoredGzip(tar));
}

function buildSampleGzipBase64(): string {
  const enc = new TextEncoder();
  const payload = enc.encode(
    '{"ts":"2026-12-27T00:00:00Z","requests":14820,"p99_ms":4.2,"status":"ok"}\n',
  );
  return bytesToBase64(buildStoredGzip(payload, "metrics-log.json"));
}

function buildSampleCpioBase64(): string {
  const enc = new TextEncoder();
  return bytesToBase64(
    buildCpioNewc([
      { path: "init", data: enc.encode("#!/bin/sh\nmount -t proc proc /proc\n"), mode: 0o755 },
      { path: "etc/hostname", data: enc.encode("export2-node\n") },
      { path: "etc/os-release", data: enc.encode("NAME=Export2OS\nVERSION=1.0\n") },
    ]),
  );
}

function buildSampleArBase64(): string {
  const enc = new TextEncoder();
  return bytesToBase64(
    buildUnixAr([
      { name: "hash.o/", data: enc.encode("ELF-OBJECT-HASH-STUB-0123456789ABCDEF") },
      { name: "codec.o/", data: enc.encode("ELF-OBJECT-CODEC-STUB-FEDCBA9876543210") },
      { name: "README.txt/", data: enc.encode("Static library archive fixture.\n") },
    ]),
  );
}

function buildSampleDebBase64(): string {
  const enc = new TextEncoder();
  const controlText =
    "Package: export2-cli\nVersion: 1.0.0\nArchitecture: all\nMaintainer: Export2 Team <pkg@example.com>\nInstalled-Size: 16\nDescription: Pure-Rust universal file pipeline\n";
  const ctrlTar = buildUstarTar([{ path: "./control", data: enc.encode(controlText) }]);
  const ctrlGz = buildStoredGzip(ctrlTar);
  const dataTar = buildUstarTar([
    { path: "./usr/bin/export2", data: enc.encode("#!/bin/sh\necho export2 1.0.0\n"), mode: 0o755 },
    { path: "./usr/share/doc/export2-cli/README.md", data: enc.encode("# export2-cli\n") },
  ]);
  const dataGz = buildStoredGzip(dataTar);
  return bytesToBase64(
    buildUnixAr([
      { name: "debian-binary", data: enc.encode("2.0\n") },
      { name: "control.tar.gz", data: ctrlGz },
      { name: "data.tar.gz", data: dataGz },
    ]),
  );
}

function buildSampleWhlBase64(): string {
  const enc = new TextEncoder();
  return bytesToBase64(
    buildStoredZip([
      {
        path: "export2_sdk/__init__.py",
        data: enc.encode('__version__ = "1.2.0"\ndef inspect(data: bytes) -> dict:\n    return {"size": len(data)}\n'),
      },
      {
        path: "export2_sdk-1.2.0.dist-info/METADATA",
        data: enc.encode(
          "Metadata-Version: 2.1\nName: export2-sdk\nVersion: 1.2.0\nSummary: Pure-Rust Export2 Python SDK\nRequires-Python: >=3.10\n",
        ),
      },
      {
        path: "export2_sdk-1.2.0.dist-info/WHEEL",
        data: enc.encode("Wheel-Version: 1.0\nGenerator: export2\nRoot-Is-Purelib: true\nTag: py3-none-any\n"),
      },
      {
        path: "export2_sdk-1.2.0.dist-info/RECORD",
        data: enc.encode("export2_sdk/__init__.py,,\nexport2_sdk-1.2.0.dist-info/RECORD,,\n"),
      },
    ]),
  );
}

function buildSampleJarBase64(): string {
  const enc = new TextEncoder();
  return bytesToBase64(
    buildStoredZip([
      {
        path: "META-INF/MANIFEST.MF",
        data: enc.encode(
          "Manifest-Version: 1.0\nCreated-By: Export2\nImplementation-Title: export2-runner\nImplementation-Version: 1.0.0\nMain-Class: com.export2.Runner\n\n",
        ),
      },
      {
        path: "com/export2/Runner.class",
        data: new Uint8Array([0xca, 0xfe, 0xba, 0xbe, 0x00, 0x00, 0x00, 0x41, 0x00, 0x01]),
      },
      {
        path: "application.properties",
        data: enc.encode("app.name=export2-runner\napp.port=8080\n"),
      },
    ]),
  );
}

function derTlv(tag: number, payload: Uint8Array): Uint8Array {
  const hdr =
    payload.length < 128
      ? new Uint8Array([tag, payload.length])
      : new Uint8Array([tag, 0x81, payload.length]);
  const out = new Uint8Array(hdr.length + payload.length);
  out.set(hdr, 0);
  out.set(payload, hdr.length);
  return out;
}

function concatBytes(parts: Uint8Array[]): Uint8Array {
  const total = parts.reduce((a, b) => a + b.length, 0);
  const out = new Uint8Array(total);
  let off = 0;
  for (const p of parts) {
    out.set(p, off);
    off += p.length;
  }
  return out;
}

function buildMinimalDerCert(cn: string, issuer: string, notAfterUtc: string): Uint8Array {
  const enc = new TextEncoder();
  const cnRdn = (val: string) =>
    derTlv(0x30, derTlv(0x31, derTlv(0x30, concatBytes([derTlv(0x06, new Uint8Array([0x55, 0x04, 0x03])), derTlv(0x0c, enc.encode(val))]))));
  const serial = derTlv(0x02, new Uint8Array([0x01, 0x02, 0x03, 0x04]));
  const alg = derTlv(0x30, derTlv(0x06, new Uint8Array([0x2b, 0x65, 0x70])));
  const validity = derTlv(0x30, concatBytes([derTlv(0x17, enc.encode("240101000000Z")), derTlv(0x17, enc.encode(notAfterUtc))]));
  const tbs = derTlv(0x30, concatBytes([serial, alg, cnRdn(issuer), validity, cnRdn(cn)]));
  return derTlv(0x30, concatBytes([tbs, alg, derTlv(0x03, new Uint8Array(33))]));
}

function buildSamplePemText(): string {
  const validDer = bytesToBase64(buildMinimalDerCert("api.export2.dev", "Export2 Root CA", "280101000000Z"));
  const expDer = bytesToBase64(buildMinimalDerCert("legacy.export2.dev", "Export2 Root CA", "250101000000Z"));
  const keyStub = bytesToBase64(new Uint8Array([0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70]));
  return (
    `-----BEGIN CERTIFICATE-----\n${validDer}\n-----END CERTIFICATE-----\n` +
    `-----BEGIN CERTIFICATE-----\n${expDer}\n-----END CERTIFICATE-----\n` +
    `-----BEGIN PRIVATE KEY-----\n${keyStub}\n-----END PRIVATE KEY-----\n`
  );
}

function buildSampleJwtText(): string {
  const b64url = (obj: object) =>
    utf8ToBase64(JSON.stringify(obj)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
  const t1 = `${b64url({ alg: "RS256", typ: "JWT" })}.${b64url({ iss: "auth.export2.dev", sub: "alice@example.com", exp: 1893456000 })}.sigValidDemo`;
  const t2 = `${b64url({ alg: "none", typ: "JWT" })}.${b64url({ iss: "legacy.export2.dev", sub: "bob@example.com", exp: 1700000000 })}.`;
  return `${t1}\n${t2}\n`;
}

function buildEthIpv4Frame(srcIp: [number, number, number, number], dstIp: [number, number, number, number], proto: number, sport: number, dport: number, payloadLen: number): Uint8Array {
  const frame = new Uint8Array(54 + payloadLen);
  frame[12] = 0x08;
  frame[13] = 0x00;
  frame[14] = 0x45;
  frame[22] = 64;
  frame[23] = proto;
  frame.set(srcIp, 26);
  frame.set(dstIp, 30);
  frame[34] = (sport >> 8) & 0xff;
  frame[35] = sport & 0xff;
  frame[36] = (dport >> 8) & 0xff;
  frame[37] = dport & 0xff;
  frame[46] = 0x50;
  return frame;
}

function buildSamplePcapBytes(): Uint8Array {
  const hdr = new Uint8Array(24);
  const dv = new DataView(hdr.buffer);
  hdr.set([0xd4, 0xc3, 0xb2, 0xa1], 0);
  dv.setUint16(4, 2, true);
  dv.setUint16(6, 4, true);
  dv.setUint32(16, 65535, true);
  dv.setUint32(20, 1, true);
  const frames = [
    buildEthIpv4Frame([203, 0, 113, 42], [10, 0, 1, 5], 6, 51200, 443, 64),
    buildEthIpv4Frame([198, 51, 100, 17], [10, 0, 1, 8], 6, 52300, 80, 48),
    buildEthIpv4Frame([10, 0, 1, 5], [1, 1, 1, 1], 17, 53100, 53, 24),
  ];
  const parts: Uint8Array[] = [hdr];
  frames.forEach((f, idx) => {
    const rec = new Uint8Array(16);
    const rdv = new DataView(rec.buffer);
    rdv.setUint32(0, 1766829600 + idx, true);
    rdv.setUint32(4, idx * 1000, true);
    rdv.setUint32(8, f.length, true);
    rdv.setUint32(12, f.length, true);
    parts.push(rec, f);
  });
  return concatBytes(parts);
}

function buildSamplePcapngBytes(): Uint8Array {
  const shb = new Uint8Array(28);
  const sdv = new DataView(shb.buffer);
  sdv.setUint32(0, 0x0a0d0d0a, true);
  sdv.setUint32(4, 28, true);
  sdv.setUint32(8, 0x1a2b3c4d, true);
  sdv.setUint16(12, 1, true);
  sdv.setUint32(16, 0xffffffff, true);
  sdv.setUint32(20, 0xffffffff, true);
  sdv.setUint32(24, 28, true);
  const idb = new Uint8Array(20);
  const idv = new DataView(idb.buffer);
  idv.setUint32(0, 1, true);
  idv.setUint32(4, 20, true);
  idv.setUint16(8, 1, true);
  idv.setUint32(12, 65535, true);
  idv.setUint32(16, 20, true);
  const f1 = buildEthIpv4Frame([203, 0, 113, 88], [10, 0, 2, 10], 6, 54000, 443, 60);
  const pad = (4 - (f1.length % 4)) % 4;
  const blen = 32 + f1.length + pad;
  const epb = new Uint8Array(blen);
  const edv = new DataView(epb.buffer);
  edv.setUint32(0, 6, true);
  edv.setUint32(4, blen, true);
  edv.setUint32(20, f1.length, true);
  edv.setUint32(24, f1.length, true);
  epb.set(f1, 28);
  edv.setUint32(blen - 4, blen, true);
  return concatBytes([shb, idb, epb]);
}

function buildSampleGgufBase64(): string {
  const te = new TextEncoder();
  const chunks: Uint8Array[] = [];
  const pushU32 = (v: number) => {
    const b = new Uint8Array(4);
    new DataView(b.buffer).setUint32(0, v, true);
    chunks.push(b);
  };
  const pushU64 = (v: number) => {
    const b = new Uint8Array(8);
    const dv = new DataView(b.buffer);
    dv.setUint32(0, v >>> 0, true);
    dv.setUint32(4, Math.floor(v / 0x1_0000_0000) >>> 0, true);
    chunks.push(b);
  };
  const pushStr = (s: string) => {
    const raw = te.encode(s);
    pushU64(raw.length);
    chunks.push(raw);
  };
  // Magic GGUF + v3 + 2 tensors + 3 KVs
  chunks.push(te.encode("GGUF"));
  pushU32(3);
  pushU64(2);
  pushU64(3);
  const kvs: [string, string][] = [
    ["general.name", "tiny-llama-q4"],
    ["general.architecture", "llama"],
    ["general.license", "apache-2.0"],
  ];
  for (const [k, v] of kvs) {
    pushStr(k);
    pushU32(8); // GGUF_TYPE_STRING
    pushStr(v);
  }
  // Tensor 1: blk.0.attn_q.weight [256, 256] Q4_K (12)
  pushStr("blk.0.attn_q.weight");
  pushU32(2);
  pushU64(256);
  pushU64(256);
  pushU32(12);
  pushU64(0);
  // Tensor 2: output.weight [512, 256] F16 (1)
  pushStr("output.weight");
  pushU32(2);
  pushU64(512);
  pushU64(256);
  pushU32(1);
  pushU64(32768);
  return bytesToBase64(concatBytes(chunks));
}

function buildSampleSafetensorsBase64(): string {
  const te = new TextEncoder();
  const headerObj = {
    __metadata__: {
      model_name: "export2-mini",
      architecture: "transformer",
      license: "mit",
    },
    "layer0.weight": { dtype: "F32", shape: [2, 4], data_offsets: [0, 32] },
    "layer0.bias": { dtype: "F32", shape: [4], data_offsets: [32, 48] },
  };
  const hdrBytes = te.encode(JSON.stringify(headerObj));
  const lenBuf = new Uint8Array(8);
  new DataView(lenBuf.buffer).setUint32(0, hdrBytes.length, true);
  const data = new Uint8Array(48);
  const dv = new DataView(data.buffer);
  for (let i = 0; i < 12; i++) {
    dv.setFloat32(i * 4, (i - 5) * 0.25, true);
  }
  return bytesToBase64(concatBytes([lenBuf, hdrBytes, data]));
}

function pbVarint(v: number): Uint8Array {
  const out: number[] = [];
  let n = v >>> 0;
  while (n >= 0x80) {
    out.push((n & 0x7f) | 0x80);
    n >>>= 7;
  }
  out.push(n);
  return new Uint8Array(out);
}

function pbBytes(fieldNum: number, payload: Uint8Array): Uint8Array {
  return concatBytes([pbVarint((fieldNum << 3) | 2), pbVarint(payload.length), payload]);
}

function pbStr(fieldNum: number, s: string): Uint8Array {
  return pbBytes(fieldNum, new TextEncoder().encode(s));
}

function pbInt(fieldNum: number, v: number): Uint8Array {
  return concatBytes([pbVarint((fieldNum << 3) | 0), pbVarint(v)]);
}

function buildSampleOnnxBase64(): string {
  const n1 = concatBytes([
    pbStr(1, "input"),
    pbStr(1, "w0"),
    pbStr(2, "h0"),
    pbStr(3, "matmul_0"),
    pbStr(4, "MatMul"),
  ]);
  const n2 = concatBytes([
    pbStr(1, "h0"),
    pbStr(2, "logits"),
    pbStr(3, "relu_0"),
    pbStr(4, "Relu"),
  ]);
  const init0 = concatBytes([
    pbInt(1, 16),
    pbInt(1, 16),
    pbInt(2, 1), // FLOAT
    pbStr(8, "w0"),
  ]);
  const graph = concatBytes([
    pbBytes(1, n1),
    pbBytes(1, n2),
    pbStr(2, "mini_mlp"),
    pbBytes(5, init0),
  ]);
  const model = concatBytes([
    pbInt(1, 8), // ir_version = 8
    pbStr(2, "export2"),
    pbBytes(7, graph),
  ]);
  return bytesToBase64(model);
}

function buildSampleNpyBase64(): string {
  const te = new TextEncoder();
  const baseDict = "{'descr': '<f4', 'fortran_order': False, 'shape': (4, 4), }";
  const padLen = (64 - ((10 + baseDict.length + 1) % 64)) % 64;
  const hdrText = baseDict + " ".repeat(padLen) + "\n";
  const hdrBytes = te.encode(hdrText);
  const pre = new Uint8Array(10);
  pre.set([0x93, 0x4e, 0x55, 0x4d, 0x50, 0x59, 0x01, 0x00]);
  new DataView(pre.buffer).setUint16(8, hdrBytes.length, true);
  const data = new Uint8Array(16 * 4);
  const dv = new DataView(data.buffer);
  for (let i = 0; i < 16; i++) {
    dv.setFloat32(i * 4, (i + 1) * 0.125, true);
  }
  return bytesToBase64(concatBytes([pre, hdrBytes, data]));
}

function buildSampleDicomBase64(): string {
  const te = new TextEncoder();
  const chunks: Uint8Array[] = [new Uint8Array(128), te.encode("DICM")];
  const pushStr = (g: number, e: number, vr: string, val: string) => {
    const raw = te.encode(val);
    const pad = raw.length % 2 === 0 ? 0 : 1;
    const buf = new Uint8Array(8 + raw.length + pad);
    const dv = new DataView(buf.buffer);
    dv.setUint16(0, g, true);
    dv.setUint16(2, e, true);
    buf[4] = vr.charCodeAt(0);
    buf[5] = vr.charCodeAt(1);
    dv.setUint16(6, raw.length + pad, true);
    buf.set(raw, 8);
    if (pad) buf[8 + raw.length] = vr === "UI" ? 0 : 0x20;
    chunks.push(buf);
  };
  const pushU16 = (g: number, e: number, val: number) => {
    const buf = new Uint8Array(10);
    const dv = new DataView(buf.buffer);
    dv.setUint16(0, g, true);
    dv.setUint16(2, e, true);
    buf[4] = 0x55; // 'U'
    buf[5] = 0x53; // 'S'
    dv.setUint16(6, 2, true);
    dv.setUint16(8, val, true);
    chunks.push(buf);
  };
  pushStr(0x0002, 0x0010, "UI", "1.2.840.10008.1.2.1");
  pushStr(0x0008, 0x0050, "SH", "ACC-CT-9001");
  pushStr(0x0008, 0x0060, "CS", "CT");
  pushStr(0x0008, 0x0080, "LO", "METRO RADIOLOGY");
  pushStr(0x0008, 0x0090, "PN", "HOUSE^GREGORY");
  pushStr(0x0010, 0x0010, "PN", "DOE^JANE");
  pushStr(0x0010, 0x0020, "LO", "MRN-CT-441");
  pushStr(0x0010, 0x0030, "DA", "19850412");
  pushStr(0x0010, 0x0040, "CS", "F");
  pushStr(0x0011, 0x0010, "LO", "VENDOR_PRIV_TAG");
  pushU16(0x0028, 0x0010, 16);
  pushU16(0x0028, 0x0011, 16);
  pushStr(0x0028, 0x0030, "DS", "0.75\\0.75");
  pushU16(0x0028, 0x0100, 8);
  pushStr(0x0028, 0x1050, "DS", "128");
  pushStr(0x0028, 0x1051, "DS", "256");

  const pixHdr = new Uint8Array(12);
  const pdv = new DataView(pixHdr.buffer);
  pdv.setUint16(0, 0x7fe0, true);
  pdv.setUint16(2, 0x0010, true);
  pixHdr[4] = 0x4f; // 'O'
  pixHdr[5] = 0x42; // 'B'
  pdv.setUint32(8, 256, true);
  const pix = new Uint8Array(256);
  for (let r = 0; r < 16; r++) {
    for (let c = 0; c < 16; c++) {
      const d = Math.hypot(c - 7.5, r - 7.5);
      pix[r * 16 + c] = Math.max(10, Math.min(245, Math.round(235 - d * 24)));
    }
  }
  chunks.push(pixHdr, pix);
  return bytesToBase64(concatBytes(chunks));
}

function buildSampleEdfBase64(): string {
  const te = new TextEncoder();
  const pad = (s: string, w: number) => {
    const out = new Uint8Array(w).fill(0x20);
    const b = te.encode(s);
    out.set(b.subarray(0, Math.min(b.length, w)));
    return out;
  };
  const ns = 2;
  const spr = 64;
  const hdrBytes = 256 + ns * 256;
  const parts: Uint8Array[] = [
    pad("0", 8),
    pad("MRN8821 F 12-MAY-1984 DOE_JANE", 80),
    pad("Startdate 15-JAN-2026 SLEEP_LAB_1", 80),
    pad("15.01.26", 8),
    pad("22.00.00", 8),
    pad(String(hdrBytes), 8),
    pad("EDF+C", 44),
    pad("1", 8),
    pad("1", 8),
    pad(String(ns), 4),
    pad("EEG Fp1-F7", 16),
    pad("ECG Lead II", 16),
    pad("AgAgCl", 80),
    pad("AgAgCl", 80),
    pad("uV", 8),
    pad("mV", 8),
    pad("-250", 8),
    pad("-5", 8),
    pad("250", 8),
    pad("5", 8),
    pad("-32768", 8),
    pad("-32768", 8),
    pad("32767", 8),
    pad("32767", 8),
    pad("", 80),
    pad("", 80),
    pad(String(spr), 8),
    pad(String(spr), 8),
    pad("", 32),
    pad("", 32),
  ];
  const samples = new Uint8Array(ns * spr * 2);
  const dv = new DataView(samples.buffer);
  let off = 0;
  for (let i = 0; i < spr; i++) {
    const v = Math.round(Math.sin((i / spr) * Math.PI * 6) * 14000);
    dv.setInt16(off, v, true);
    off += 2;
  }
  for (let i = 0; i < spr; i++) {
    const peak = i % 32 === 10 ? 26000 : i % 32 === 12 ? -8000 : Math.round(Math.sin(i * 0.4) * 2400);
    dv.setInt16(off, peak, true);
    off += 2;
  }
  parts.push(samples);
  return bytesToBase64(concatBytes(parts));
}

function buildSampleNiftiBase64(): string {
  const te = new TextEncoder();
  const hdr = new Uint8Array(352);
  const dv = new DataView(hdr.buffer);
  dv.setInt32(0, 348, true);
  dv.setInt16(40, 3, true); // ndim
  dv.setInt16(42, 16, true); // x
  dv.setInt16(44, 16, true); // y
  dv.setInt16(46, 1, true); // z
  dv.setInt16(70, 16, true); // FLOAT32
  dv.setInt16(72, 32, true); // bitpix
  dv.setFloat32(80, 1.0, true);
  dv.setFloat32(84, 1.0, true);
  dv.setFloat32(88, 2.5, true);
  dv.setFloat32(108, 352.0, true); // vox_offset
  hdr.set(te.encode("T1w Brain MR scan for MRN44102"), 148);
  hdr.set(te.encode("n+1\0"), 344);
  const data = new Uint8Array(256 * 4);
  const ddv = new DataView(data.buffer);
  for (let r = 0; r < 16; r++) {
    for (let c = 0; c < 16; c++) {
      const d = Math.hypot((c - 7.5) * 1.15, r - 7.5);
      const val = d < 6.5 ? 200 - Math.abs(d - 3.5) * 28 : 12;
      ddv.setFloat32((r * 16 + c) * 4, Math.max(0, val), true);
    }
  }
  return bytesToBase64(concatBytes([hdr, data]));
}

function buildSampleVoxBase64(): string {
  const te = new TextEncoder();
  const pushChunk = (id: string, content: Uint8Array, children: Uint8Array): Uint8Array => {
    const out = new Uint8Array(12 + content.length + children.length);
    const dv = new DataView(out.buffer);
    out.set(te.encode(id), 0);
    dv.setUint32(4, content.length, true);
    dv.setUint32(8, children.length, true);
    out.set(content, 12);
    out.set(children, 12 + content.length);
    return out;
  };
  const size = new Uint8Array(12);
  const sdv = new DataView(size.buffer);
  sdv.setUint32(0, 6, true);
  sdv.setUint32(4, 6, true);
  sdv.setUint32(8, 6, true);

  const voxels: [number, number, number, number][] = [];
  for (let x = 0; x < 4; x++) {
    for (let y = 0; y < 4; y++) {
      voxels.push([x, y, 0, 1]);
    }
  }
  for (let z = 1; z < 4; z++) {
    voxels.push([1, 1, z, 2], [2, 1, z, 3], [1, 2, z, 4], [2, 2, z, 5]);
  }
  const xyzi = new Uint8Array(4 + voxels.length * 4);
  new DataView(xyzi.buffer).setUint32(0, voxels.length, true);
  voxels.forEach(([x, y, z, c], i) => {
    xyzi[4 + i * 4] = x;
    xyzi[4 + i * 4 + 1] = y;
    xyzi[4 + i * 4 + 2] = z;
    xyzi[4 + i * 4 + 3] = c;
  });

  const children = concatBytes([
    pushChunk("SIZE", size, new Uint8Array(0)),
    pushChunk("XYZI", xyzi, new Uint8Array(0)),
  ]);
  const hdr = new Uint8Array(8);
  hdr.set(te.encode("VOX "), 0);
  new DataView(hdr.buffer).setUint32(4, 150, true);
  return bytesToBase64(concatBytes([hdr, pushChunk("MAIN", new Uint8Array(0), children)]));
}

function buildSampleAsepriteBase64(): string {
  const te = new TextEncoder();
  const makeLayerChunk = (name: string, visible: boolean): Uint8Array => {
    const nb = te.encode(name);
    const data = new Uint8Array(18 + nb.length);
    const dv = new DataView(data.buffer);
    dv.setUint16(0, visible ? 1 : 0, true);
    data[13] = 255;
    dv.setUint16(16, nb.length, true);
    data.set(nb, 18);
    const chunk = new Uint8Array(6 + data.length);
    const cdv = new DataView(chunk.buffer);
    cdv.setUint32(0, chunk.length, true);
    cdv.setUint16(4, 0x2004, true);
    chunk.set(data, 6);
    return chunk;
  };
  const palData = new Uint8Array(20 + 4 * 6);
  const pdv = new DataView(palData.buffer);
  pdv.setUint32(0, 4, true);
  pdv.setUint32(4, 0, true);
  pdv.setUint32(8, 3, true);
  const cols = [
    [15, 23, 42, 255],
    [56, 189, 248, 255],
    [52, 211, 153, 255],
    [251, 191, 36, 255],
  ];
  cols.forEach((c, idx) => {
    const off = 20 + idx * 6;
    palData[off + 2] = c[0];
    palData[off + 3] = c[1];
    palData[off + 4] = c[2];
    palData[off + 5] = c[3];
  });
  const palChunk = new Uint8Array(6 + palData.length);
  new DataView(palChunk.buffer).setUint32(0, palChunk.length, true);
  new DataView(palChunk.buffer).setUint16(4, 0x2019, true);
  palChunk.set(palData, 6);

  const chunksF0 = concatBytes([
    makeLayerChunk("Body", true),
    makeLayerChunk("GuideRef", false),
    palChunk,
  ]);
  const makeFrame = (durMs: number, chunks: Uint8Array, nChunks: number): Uint8Array => {
    const f = new Uint8Array(16 + chunks.length);
    const dv = new DataView(f.buffer);
    dv.setUint32(0, f.length, true);
    dv.setUint16(4, 0xf1fa, true);
    dv.setUint16(6, nChunks, true);
    dv.setUint16(8, durMs, true);
    dv.setUint32(12, nChunks, true);
    f.set(chunks, 16);
    return f;
  };
  const f0 = makeFrame(100, chunksF0, 3);
  const f1 = makeFrame(100, new Uint8Array(0), 0);
  const hdr = new Uint8Array(128);
  const hdv = new DataView(hdr.buffer);
  hdv.setUint32(0, 128 + f0.length + f1.length, true);
  hdv.setUint16(4, 0xa5e0, true);
  hdv.setUint16(6, 2, true);
  hdv.setUint16(8, 32, true);
  hdv.setUint16(10, 32, true);
  hdv.setUint16(12, 32, true);
  hdv.setUint16(18, 100, true);
  return bytesToBase64(concatBytes([hdr, f0, f1]));
}

function buildSampleMcapBase64(): string {
  const te = new TextEncoder();
  const magic = new Uint8Array([0x89, 0x4d, 0x43, 0x41, 0x50, 0x30, 0x0d, 0x0a]);
  const u16 = (v: number) => new Uint8Array([v & 0xff, (v >> 8) & 0xff]);
  const u32 = (v: number) => new Uint8Array([v & 0xff, (v >> 8) & 0xff, (v >> 16) & 0xff, (v >>> 24) & 0xff]);
  const u64 = (v: number) => {
    const out = new Uint8Array(8);
    const dv = new DataView(out.buffer);
    dv.setBigUint64(0, BigInt(v), true);
    return out;
  };
  const str = (s: string) => {
    const b = te.encode(s);
    return concatBytes([u32(b.length), b]);
  };
  const rec = (op: number, body: Uint8Array) => concatBytes([new Uint8Array([op]), u64(body.length), body]);

  const hdr = rec(0x01, concatBytes([str("ros2"), str("export2-sample")]));
  const ch1 = rec(0x04, concatBytes([u16(1), u16(0), str("/imu/data"), str("json"), u32(0)]));
  const ch2 = rec(0x04, concatBytes([u16(2), u16(0), str("/odom"), str("json"), u32(0)]));
  const mkMsg = (cid: number, seq: number, ns: number, obj: Record<string, number>) => {
    const body = te.encode(JSON.stringify(obj));
    return rec(0x05, concatBytes([u16(cid), u32(seq), u64(ns), u64(ns), body]));
  };
  const m1 = mkMsg(1, 1, 1_000_000_000, { ax: 0.12, az: 9.81 });
  const m2 = mkMsg(2, 2, 1_100_000_000, { vx: 1.45, yaw: 0.08 });
  const m3 = mkMsg(1, 3, 1_200_000_000, { ax: 0.15, az: 9.80 });
  const footer = rec(0x02, new Uint8Array(20));
  return bytesToBase64(concatBytes([magic, hdr, ch1, ch2, m1, m2, m3, footer, magic]));
}
