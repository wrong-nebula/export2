import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { bytesToB64, callWasm, utf8ToB64 } from "./wasmHarness";

const VIDEO_HEADERS: [string, Uint8Array][] = [
  ["mp4", new Uint8Array([0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70, 0x69, 0x73, 0x6f, 0x6d, 0, 0, 0, 0, 0x69, 0x73, 0x6f, 0x6d])],
  ["mkv", new Uint8Array([0x1a, 0x45, 0xdf, 0xa3, 0x9f, 0x42, 0x86, 0x81, 0x01, 0x18, 0x53, 0x80, 0x67, 0xff])],
  ["webm", new Uint8Array([0x1a, 0x45, 0xdf, 0xa3, 0x84, 0x77, 0x65, 0x62, 0x6d, 0x15, 0x49, 0xa9, 0x66, 0x88, 0x44, 0x89, 0x84, 0x7f, 0xc0, 0x00, 0x00])],
  ["avi", new Uint8Array([0x52, 0x49, 0x46, 0x46, 0x24, 0, 0, 0, 0x41, 0x56, 0x49, 0x20, 0x61, 0x76, 0x69, 0x68])],
  ["y4m", new TextEncoder().encode("YUV4MPEG2 W999999 H999999 F0:0 C420\nFRAME\n")],
  ["flv", new Uint8Array([0x46, 0x4c, 0x56, 0x01, 0x05, 0, 0, 0, 9, 0, 0, 0, 0])],
  ["ogv", new TextEncoder().encode("OggS\x00\x02\x80theora\x03\x02\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00")],
  ["m3u8", new TextEncoder().encode("#EXTM3U\n#EXTINF:NaN,\n#EXT-X-STREAM-INF:RESOLUTION=99999x0,FRAME-RATE=Infinity\nseg.ts\n")],
];

propTest(
  "adversarial malformed video containers (MP4/MKV/AVI/Y4M/FLV/OGV/M3U8) never trap WASM or emit NaN",
  { iterations: 80 },
  property(
    gen.int(0, VIDEO_HEADERS.length - 1),
    gen.array(gen.int(0, 255), { minLength: 0, maxLength: 96 }),
    (idx, tail) => {
      const [ext, head] = VIDEO_HEADERS[idx];
      const buf = new Uint8Array(head.length + tail.length);
      buf.set(head, 0);
      for (let i = 0; i < tail.length; i++) buf[head.length + i] = tail[i];
      const b64 = bytesToB64(buf);
      try {
        const res = callWasm<{
          inspection: {
            video?: { duration_secs?: number | null; fps?: number | null } | null;
          };
        }>("export2_inspect", { bytesBase64: b64, fileName: `fuzz.${ext}` });
        const dur = res.inspection.video?.duration_secs;
        const fps = res.inspection.video?.fps;
        if (dur != null) expect(Number.isFinite(dur)).toBe(true);
        if (fps != null) expect(Number.isFinite(fps)).toBe(true);
      } catch (e) {
        expect(e instanceof WebAssembly.RuntimeError).toBe(false);
      }
    },
  ),
);

const SUB_TARGETS = ["vtt", "srt", "ass", "sbv", "ttml", "scc"] as const;

propTest(
  "adversarial subtitle formats with tight overlaps, SDH tags, and arbitrary shifts clean to 0 overlaps",
  { iterations: 40 },
  property(
    gen.int(0, 5000),
    gen.int(1, 120),
    gen.int(-3000, 3000),
    gen.int(16, 64),
    gen.int(0, SUB_TARGETS.length - 1),
    (t0, gap, shift, wrap, targetIdx) => {
      const targetFormat = SUB_TARGETS[targetIdx];
      const t1 = t0 + gap;
      const fmtMs = (ms: number) => {
        const sec = Math.floor(ms / 1000);
        const rem = ms % 1000;
        return `00:00:${String(sec).padStart(2, "0")},${String(rem).padStart(3, "0")}`;
      };
      const srt = [
        "1",
        `${fmtMs(t0)} --> ${fmtMs(t0 + 9000)}`,
        "[music] <i>Export once and ship every single subtitle format cleanly without glitches.</i>",
        "",
        "2",
        `${fmtMs(t1)} --> ${fmtMs(t1 + 8000)}`,
        "(applause) Second tight cue.",
        "",
      ].join("\n");
      const res = callWasm<{
        outputBase64: string;
        after: { subtitle?: { overlapping_cues: number; max_line_chars: number; cue_count: number } | null };
      }>("export2_process", {
        bytesBase64: utf8ToB64(srt),
        fileName: "fuzz.srt",
        ops: [
          { op: "sub-clean", strip_sdh: true, fix_overlaps: true, strip_formatting: true },
          { op: "sub-shift", offset_ms: shift },
          { op: "sub-wrap", max_chars: wrap },
        ],
        targetFormat,
      });
      expect(res.after.subtitle?.cue_count).toBeGreaterThanOrEqual(2);
      expect(res.after.subtitle?.overlapping_cues).toBe(0);
      if (targetFormat === "vtt" || targetFormat === "srt") {
        expect(res.after.subtitle!.max_line_chars).toBeLessThanOrEqual(wrap);
        const text = Buffer.from(res.outputBase64, "base64").toString("utf8");
        expect(text.includes("[music]")).toBe(false);
        expect(text.includes("(applause)")).toBe(false);
        expect(text.includes("<i>")).toBe(false);
      }
    },
  ),
);

propTest(
  "huge overflow timestamps and single-quoted multi-line TTML never panic WASM",
  { iterations: 20 },
  property(
    gen.int(1, 999_999),
    (hours) => {
      const srt = `1\n${hours}999999:59:59,999 --> ${hours}999999:59:59,999\nOverflow test\n`;
      const resSrt = callWasm<{ after: { subtitle?: { cue_count: number } | null } }>("export2_process", {
        bytesBase64: utf8ToB64(srt),
        fileName: "overflow.srt",
        ops: [{ op: "sub-clean", strip_sdh: true, fix_overlaps: true, strip_formatting: true }],
        targetFormat: "vtt",
      });
      expect(resSrt.after.subtitle?.cue_count).toBe(1);

      const ttml = `<tt><body><div><p\n begin='1500ms' end='3500ms'>Single-quoted cue</p></div></body></tt>`;
      const resTtml = callWasm<{ after: { subtitle?: { cue_count: number } | null } }>("export2_process", {
        bytesBase64: utf8ToB64(ttml),
        fileName: "single.ttml",
        ops: [],
        targetFormat: "srt",
      });
      expect(resTtml.after.subtitle?.cue_count).toBe(1);
    },
  ),
);
