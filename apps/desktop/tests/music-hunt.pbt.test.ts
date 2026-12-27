import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, MusicInfo, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const MUSIC_FORMATS: Format[] = [
  "midi",
  "musicxml",
  "mxl",
  "abc",
  "lilypond",
  "chordpro",
  "rtttl",
  "mml",
  "midcsv",
];

function b64ToUtf8(b64: string): string {
  return Buffer.from(b64, "base64").toString("utf8");
}

// 1. All 9 music formats + Piano-Roll SVG/PNG/PDF, WAV/FLAC synth, LRC/SRT lyrics, CSV/JSON/Markdown
propTest(
  "MusicXML cross-converts cleanly across all 9 music formats plus SVG, PNG, WAV, FLAC, LRC, SRT, CSV, JSON, and Markdown",
  { maxRuns: 36 },
  property(
    gen.constantFrom<Format>(
      ...MUSIC_FORMATS,
      "svg",
      "png",
      "wav",
      "flac",
      "lrc",
      "srt",
      "csv",
      "jsondata",
      "markdown",
    ),
    (target) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-musicxml");
      expect(sample).toBeDefined();
      const res = callWasm<{
        outputBase64: string;
        outputFormat: Format;
        outputBytes: number;
      }>("export2_process", {
        bytesBase64: sample!.bytesBase64,
        fileName: sample!.name,
        ops: [],
        targetFormat: target,
      });
      expect(res.outputFormat).toBe(target);
      expect(res.outputBytes).toBeGreaterThan(0);
      if (target === "svg") {
        expect(b64ToUtf8(res.outputBase64)).toContain('id="piano-roll-notes"');
      }
      if (target === "wav") {
        expect(b64ToUtf8(res.outputBase64).slice(0, 4)).toBe("RIFF");
      }
    },
  ),
);

// 2. Transpose involution (+k then -k restores pitch range) and BPM tempo scaling
propTest(
  "Music transpose is an exact involution and doubling BPM halves playback duration",
  { maxRuns: 24 },
  property(gen.int({ min: -12, max: 12 }), gen.int({ min: 80, max: 180 }), (shift, bpm) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-musicxml")!;
    const upDown = callWasm<{
      before: { music?: MusicInfo | null };
      after: { music?: MusicInfo | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [
        { op: "music-transpose", semitones: shift },
        { op: "music-transpose", semitones: -shift },
      ],
      targetFormat: "midi",
    });
    expect(upDown.after.music?.min_pitch).toBe(upDown.before.music?.min_pitch);
    expect(upDown.after.music?.max_pitch).toBe(upDown.before.music?.max_pitch);
    expect(upDown.after.music?.note_count).toBe(upDown.before.music?.note_count);

    const fast = callWasm<{ after: { music?: MusicInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "music-tempo", bpm, scale: null }],
      targetFormat: "midi",
    });
    const doubleFast = callWasm<{ after: { music?: MusicInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "music-tempo", bpm: Math.min(360, bpm * 2), scale: null }],
      targetFormat: "midi",
    });
    expect(fast.after.music?.tempo_bpm).toBeCloseTo(bpm, 0);
    if (bpm * 2 <= 360) {
      expect(doubleFast.after.music?.duration_secs ?? 0).toBeLessThan(
        (fast.after.music?.duration_secs ?? 999) * 0.6,
      );
    }
  }),
);

// 3. Deterministic humanize, quantize, velocity normalize, trim, and track merge
propTest(
  "Music humanize is 100% deterministic and quantize/merge preserve valid note metadata",
  { maxRuns: 18 },
  property(
    gen.constantFrom(4, 8, 12, 16, 32),
    gen.int({ min: 4, max: 20 }),
    (grid, jitterMs) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-mml")!;
      const ops: Operation[] = [
        { op: "music-quantize", grid_divisions: grid, strength: 1.0 },
        { op: "music-velocity-normalize", target: 96, min_vel: 40, max_vel: 120 },
        { op: "music-humanize", timing_ms: jitterMs, velocity_range: 8 },
        { op: "music-merge" },
      ];
      const run1 = callWasm<{ outputBase64: string; after: { music?: MusicInfo | null } }>(
        "export2_process",
        {
          bytesBase64: sample.bytesBase64,
          fileName: sample.name,
          ops,
          targetFormat: "midi",
        },
      );
      const run2 = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops,
        targetFormat: "midi",
      });
      expect(run1.outputBase64).toBe(run2.outputBase64);
      expect(run1.after.music?.track_count).toBe(1);
      expect(run1.after.music?.note_count).toBeGreaterThan(0);
    },
  ),
);

// 4. ChordPro voicing, LRC/SRT lyric extraction, and polyphonic WAV synthesis
propTest(
  "ChordPro lead sheets voice chords into polyphonic notes, timed lyrics, and WAV audio",
  { maxRuns: 12 },
  property(gen.constantFrom<Format>("lrc", "srt", "vtt", "wav", "midi", "svg"), (target) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-chordpro")!;
    const res = callWasm<{ outputBase64: string; outputBytes: number }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "music-transpose", semitones: 2 }],
      targetFormat: target,
    });
    expect(res.outputBytes).toBeGreaterThan(16);
    if (target === "vtt") {
      expect(b64ToUtf8(res.outputBase64)).toContain("WEBVTT");
    }
    if (target === "lrc") {
      expect(b64ToUtf8(res.outputBase64)).toContain("[00:");
    }
  }),
);

// 5. Multi-score merge (export2_music_merge) and per-track explode (export2_explode)
propTest(
  "music_merge combines multiple formats into a multi-track score and explode splits tracks into ZIP",
  { maxRuns: 12 },
  property(gen.constantFrom<Format>("midi", "musicxml", "mxl", "midcsv", "abc"), (target) => {
    const abc = getSampleAssets().find((s) => s.id === "sample-abc")!;
    const rtttl = getSampleAssets().find((s) => s.id === "sample-rtttl")!;
    const merged = callWasm<{
      format: Format;
      trackCount: number;
      noteCount: number;
      outputBase64: string;
      previewPngBase64?: string | null;
    }>("export2_music_merge", {
      items: [
        { name: abc.name, bytesBase64: abc.bytesBase64 },
        { name: rtttl.name, bytesBase64: rtttl.bytesBase64 },
      ],
      targetFormat: target,
    });
    expect(merged.format).toBe(target);
    expect(merged.trackCount).toBeGreaterThanOrEqual(2);
    expect(merged.noteCount).toBeGreaterThanOrEqual(10);
    expect(Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32)).toBe(true);

    const exp = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: merged.outputBase64,
      fileName: `merged.${target === "lilypond" ? "ly" : target === "chordpro" ? "cho" : target}`,
    });
    expect(exp.receipt.file_count).toBeGreaterThanOrEqual(3);
  }),
);

// 6. Adversarial / corrupted / truncated inputs across all 9 music formats never trap WASM
propTest(
  "adversarial and malformed music inputs never panic or trap export2-wasm",
  { maxRuns: 40 },
  property(
    gen.constantFrom(
      "bad.mid",
      "bad.musicxml",
      "bad.mxl",
      "bad.abc",
      "bad.ly",
      "bad.cho",
      "bad.rtttl",
      "bad.mml",
      "bad.midcsv",
    ),
    gen.string({ minLength: 0, maxLength: 180 }),
    (fileName, junk) => {
      try {
        callWasm("export2_inspect", {
          bytesBase64: utf8ToB64(junk),
          fileName,
        });
      } catch (err) {
        // Expected structured codec error; must never be a WASM unreachable trap
        expect(String(err)).not.toContain("unreachable");
        expect(String(err)).not.toContain("RuntimeError");
      }
    },
  ),
);

// 7. Desktop CLI command builder & YAML recipe serializer cover every music-* operation
propTest(
  "buildCliCommand and buildYamlRecipe serialize every Wave 15 music op cleanly",
  { maxRuns: 16 },
  property(gen.constantFrom<Format>(...MUSIC_FORMATS, "wav", "svg"), (target) => {
    const ops: Operation[] = [
      { op: "music-transpose", semitones: -3 },
      { op: "music-tempo", bpm: 136, scale: null },
      { op: "music-quantize", grid_divisions: 16, strength: 0.8 },
      { op: "music-velocity-normalize", target: 96, min_vel: 32, max_vel: 120 },
      { op: "music-filter-tracks", keep_tracks: ["Piano"], strip_tracks: [], strip_percussion: true },
      { op: "music-trim", start_beats: 1, end_beats: 8 },
      { op: "music-humanize", timing_ms: 10, velocity_range: 12 },
      { op: "music-merge" },
      { op: "music-swing", amount: 0.33, grid_divisions: 8 },
      { op: "music-arpeggiate", step_divisions: 16, direction: "up-down" },
    ];
    const cli = buildCliCommand("prelude.musicxml", ops, target);
    expect(cli).toContain("export2 music");
    expect(cli).toContain("--transpose -3");
    expect(cli).toContain("--bpm 136");
    expect(cli).toContain("--quantize 16");
    expect(cli).toContain("--strip-percussion");
    expect(cli).toContain("--merge-tracks");
    expect(cli).toContain("--swing 0.33");
    expect(cli).toContain("--arpeggiate up-down");

    const yaml = buildYamlRecipe("Music Pipeline", "musicxml", ops, target);
    expect(yaml).toContain("op: music-transpose");
    expect(yaml).toContain("op: music-quantize");
    expect(yaml).toContain("op: music-humanize");
    expect(yaml).toContain("op: music-merge");
    expect(yaml).toContain("op: music-swing");
    expect(yaml).toContain("op: music-arpeggiate");
  }),
);

// 8. Every built-in Desktop Studio music sample (including MXL and Midicsv) inspects cleanly and renders a Piano-Roll PNG preview
propTest(
  "All 9 built-in Desktop Studio music fixtures inspect with kind='music' and render preview PNG",
  { maxRuns: 18 },
  property(
    gen.constantFrom(
      "sample-midi",
      "sample-musicxml",
      "sample-abc",
      "sample-lilypond",
      "sample-chordpro",
      "sample-rtttl",
      "sample-mml",
      "sample-mxl",
      "sample-midcsv",
    ),
    (sampleId) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId);
      expect(sample).toBeDefined();
      const res = callWasm<{
        inspection: { kind: string; music?: MusicInfo | null };
        previewPngBase64?: string | null;
      }>("export2_inspect", {
        bytesBase64: sample!.bytesBase64,
        fileName: sample!.name,
      });
      expect(res.inspection.kind).toBe("music");
      expect(res.inspection.music?.note_count).toBeGreaterThan(0);
      expect(res.inspection.music?.duration_secs).toBeGreaterThan(0);
      expect(Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32)).toBe(true);
    },
  ),
);

// 9. Wave 15 Polish: music-arpeggiate reduces chord polyphony to 1 and music-swing preserves note count + renders velocity strip
propTest(
  "music-arpeggiate breaks simultaneous chords into rhythmic steps and music-swing preserves note count",
  { maxRuns: 18 },
  property(
    gen.constantFrom<"up" | "down" | "up-down">("up", "down", "up-down"),
    gen.constantFrom(8, 16, 32),
    gen.constantFrom(8, 16),
    (direction, stepDiv, swingGrid) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-midcsv")!;
      const arpRes = callWasm<{
        outputBase64: string;
        after: { music?: MusicInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [
          { op: "music-filter-tracks", keep_tracks: [], strip_tracks: [], strip_percussion: true },
          { op: "music-arpeggiate", step_divisions: stepDiv, direction },
        ],
        targetFormat: "midi",
      });
      expect(arpRes.after.music?.max_polyphony).toBe(1);
      const arpNoteCount = arpRes.after.music?.note_count ?? 0;
      expect(arpNoteCount).toBeGreaterThanOrEqual(6);
      expect((arpRes.after.music?.detected_chords?.length ?? 0)).toBeGreaterThan(0);

      const swingRes = callWasm<{
        outputBase64: string;
        after: { music?: MusicInfo | null };
      }>("export2_process", {
        bytesBase64: arpRes.outputBase64,
        fileName: "arp.mid",
        ops: [{ op: "music-swing", amount: 0.33, grid_divisions: swingGrid }],
        targetFormat: "midi",
      });
      expect(swingRes.after.music?.note_count).toBe(arpNoteCount);
      expect((swingRes.after.music?.detected_chords?.length ?? 0)).toBeGreaterThan(0);

      const svgRes = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: swingRes.outputBase64,
        fileName: "swung.mid",
        ops: [],
        targetFormat: "svg",
      });
      expect(b64ToUtf8(svgRes.outputBase64)).toContain('id="piano-roll-velocity"');
    },
  ),
);

// 10. MusicXML <tie> merging and LilyPond \relative pitch tracking invariants
propTest(
  "MusicXML <tie> merges consecutive identical pitches and LilyPond \\relative ascends smoothly across octave boundary",
  { maxRuns: 10 },
  property(gen.constantFrom("c'", "c''"), (refPitch) => {
    const ly = `\\version "2.24.0"\n\\score { \\relative ${refPitch} { c4 d e f g a b c } }\n`;
    const res = callWasm<{ inspection: { music?: MusicInfo | null } }>("export2_inspect", {
      bytesBase64: utf8ToB64(ly),
      fileName: "rel.ly",
    });
    const baseMidi = refPitch === "c'" ? 60 : 72;
    expect(res.inspection.music?.min_pitch).toBe(baseMidi);
    expect(res.inspection.music?.max_pitch).toBe(baseMidi + 12);

    const mxlSample = getSampleAssets().find((s) => s.id === "sample-mxl")!;
    const mxlRes = callWasm<{ inspection: { music?: MusicInfo | null } }>("export2_inspect", {
      bytesBase64: mxlSample.bytesBase64,
      fileName: mxlSample.name,
    });
    expect(mxlRes.inspection.music?.note_count).toBe(3); // 2 tied F#4 notes merge into 1 + E4 + D4
  }),
);
