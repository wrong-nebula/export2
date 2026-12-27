import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import type { Format, MusicInfo, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const MUSIC_TARGETS: Format[] = [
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

function extForMusic(fmt: Format): string {
  if (fmt === "midi") return "mid";
  if (fmt === "lilypond") return "ly";
  if (fmt === "chordpro") return "cho";
  return fmt;
}

class MusicHost {
  format: Format = "musicxml";
  bytesBase64: string;
  notes = 6;
  tempoBpm = 120;

  constructor() {
    this.bytesBase64 = this.seedMusicXml();
  }

  private seedMusicXml(): string {
    return utf8ToB64(
      '<?xml version="1.0" encoding="UTF-8"?>\n' +
        '<score-partwise version="4.0">\n' +
        "  <work><work-title>MBT Prelude</work-title></work>\n" +
        '  <part-list><score-part id="P1"><part-name>Piano</part-name></score-part></part-list>\n' +
        '  <part id="P1">\n' +
        '    <measure number="1">\n' +
        "      <attributes><divisions>2</divisions><key><fifths>0</fifths><mode>major</mode></key><time><beats>4</beats><beat-type>4</beat-type></time></attributes>\n" +
        '      <direction><sound tempo="120"/></direction>\n' +
        "      <note><pitch><step>C</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type></note>\n" +
        "      <note><pitch><step>E</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type></note>\n" +
        "      <note><pitch><step>G</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type></note>\n" +
        "      <note><pitch><step>C</step><octave>5</octave></pitch><duration>2</duration><type>quarter</type></note>\n" +
        "    </measure>\n" +
        '    <measure number="2">\n' +
        "      <note><pitch><step>A</step><octave>4</octave></pitch><duration>4</duration><type>half</type></note>\n" +
        "      <note><pitch><step>G</step><octave>4</octave></pitch><duration>4</duration><type>half</type></note>\n" +
        "    </measure>\n" +
        "  </part>\n" +
        "</score-partwise>\n",
    );
  }

  resetScore(): { format: Format; notes: number } {
    this.format = "musicxml";
    this.bytesBase64 = this.seedMusicXml();
    this.notes = 6;
    this.tempoBpm = 120;
    return { format: this.format, notes: this.notes };
  }

  convert(target: Format): { format: Format; notes: number; hasPreview: boolean } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { music?: MusicInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `score.${extForMusic(this.format)}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.notes = res.after.music?.note_count ?? 0;
    this.tempoBpm = res.after.music?.tempo_bpm ?? 120;
    return {
      format: res.outputFormat,
      notes: this.notes,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  transform(): { notes: number; tempoBpm: number } {
    const ops: Operation[] = [
      { op: "music-transpose", semitones: 2 },
      { op: "music-tempo", bpm: 132, scale: null },
      { op: "music-quantize", grid_divisions: 16, strength: 1.0 },
      { op: "music-velocity-normalize", target: 96, min_vel: 40, max_vel: 120 },
    ];
    const res = callWasm<{
      outputBase64: string;
      after: { music?: MusicInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `score.${extForMusic(this.format)}`,
      ops,
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.notes = res.after.music?.note_count ?? 0;
    this.tempoBpm = res.after.music?.tempo_bpm ?? 120;
    return { notes: this.notes, tempoBpm: this.tempoBpm };
  }

  synthWav(): { wavBytes: number } {
    const res = callWasm<{ outputBytes: number; outputBase64: string }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `score.${extForMusic(this.format)}`,
      ops: [],
      targetFormat: "wav",
    });
    return { wavBytes: res.outputBytes };
  }

  mergeScores(): { trackCount: number; noteCount: number; hasPreview: boolean } {
    const ext = extForMusic(this.format);
    const merged = callWasm<{
      trackCount: number;
      noteCount: number;
      previewPngBase64?: string | null;
    }>("export2_music_merge", {
      items: [
        { name: `part1.${ext}`, bytesBase64: this.bytesBase64 },
        { name: `part2.${ext}`, bytesBase64: this.bytesBase64 },
      ],
      targetFormat: "midi",
    });
    return {
      trackCount: merged.trackCount,
      noteCount: merged.noteCount,
      hasPreview: Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32),
    };
  }

  explodeScore(): { fileCount: number } {
    const ext = extForMusic(this.format);
    const exp = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: this.bytesBase64,
      fileName: `score.${ext}`,
    });
    return { fileCount: exp.receipt.file_count };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "transform" }
  | { op: "synthWav" }
  | { op: "merge" }
  | { op: "explode" };

const sut = host({
  open: () => new MusicHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.resetScore();
      case "convert":
        return app.convert(a.target);
      case "transform":
        return app.transform();
      case "synthWav":
        return app.synthWav();
      case "merge":
        return app.mergeScores();
      case "explode":
        return app.explodeScore();
    }
  },
  observe: (app) => ({
    format: app.format,
    notes: app.notes,
    tempoBpm: app.tempoBpm,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-music-midi-notation-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "transform" }, 2),
      choice<Act>({ op: "synthWav" }, 1),
      choice<Act>({ op: "merge" }, 1),
      choice<Act>({ op: "explode" }, 1),
    ];
    for (const fmt of MUSIC_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; notes: number; hasPreview: boolean };
      assert(
        r.format === sent.action.target,
        "music-format-preserved",
        `got ${r.format} expected ${sent.action.target}`,
      );
      assert(r.notes >= 1, "music-nonempty-after-convert", `0 notes for ${r.format}`);
      assert(r.hasPreview, "music-piano-roll-preview", `missing preview PNG for ${r.format}`);
    } else if (sent.action.op === "transform") {
      const r = reply as { notes: number; tempoBpm: number };
      assert(r.notes >= 1, "music-nonempty-after-transform", "0 notes after music ops");
      assert(r.tempoBpm >= 20 && r.tempoBpm <= 360, "music-valid-tempo", `tempo=${r.tempoBpm}`);
    } else if (sent.action.op === "synthWav") {
      const r = reply as { wavBytes: number };
      assert(r.wavBytes >= 1000, "music-wav-nonempty", `wavBytes=${r.wavBytes}`);
    } else if (sent.action.op === "merge") {
      const r = reply as { trackCount: number; noteCount: number; hasPreview: boolean };
      assert(r.trackCount >= 2, "music-merge-tracks", `got ${r.trackCount} tracks`);
      assert(r.noteCount >= 2, "music-merge-notes", `got ${r.noteCount} notes`);
      assert(r.hasPreview, "music-merge-preview", "missing merge preview PNG");
    } else if (sent.action.op === "explode") {
      const r = reply as { fileCount: number };
      assert(r.fileCount >= 2, "music-explode-files", `got ${r.fileCount} files`);
    }
  },
  check(w) {
    assert(
      w.snapshots.sut.notes >= 1,
      "music-live-notes",
      `expected >= 1 note in ${w.snapshots.sut.format}`,
    );
    w.collect(w.snapshots.sut.format, "music-format");
  },
});
