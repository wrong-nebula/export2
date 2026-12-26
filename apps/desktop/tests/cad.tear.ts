import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import type { CadInfo, Format, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const CAD_TARGETS: Format[] = [
  "dxf",
  "gcode",
  "hpgl",
  "gerber",
  "excellon",
  "kicad-pcb",
  "step",
  "iges",
  "dst",
];

function extForCad(fmt: Format): string {
  if (fmt === "gerber") return "gbr";
  if (fmt === "excellon") return "drl";
  if (fmt === "kicad-pcb") return "kicad_pcb";
  return fmt;
}

class CadHost {
  format: Format = "dxf";
  bytesBase64: string;
  entities = 4;

  constructor() {
    this.bytesBase64 = this.seedDxf();
  }

  private seedDxf(): string {
    return utf8ToB64(
      "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n" +
        "0\nSECTION\n2\nENTITIES\n" +
        "0\nLWPOLYLINE\n8\nOutline\n90\n4\n70\n1\n10\n10\n20\n10\n10\n60\n20\n10\n10\n60\n20\n40\n10\n10\n20\n40\n" +
        "0\nCIRCLE\n8\nHoles\n10\n20\n20\n20\n40\n2.0\n" +
        "0\nCIRCLE\n8\nHoles\n10\n50\n20\n30\n40\n2.0\n" +
        "0\nLINE\n8\nSlot\n10\n25\n20\n25\n11\n45\n21\n25\n" +
        "0\nENDSEC\n0\nEOF\n",
    );
  }

  resetDxf(): { format: Format; entities: number } {
    this.format = "dxf";
    this.bytesBase64 = this.seedDxf();
    this.entities = 4;
    return { format: this.format, entities: this.entities };
  }

  convert(target: Format): { format: Format; entities: number; hasPreview: boolean } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { cad?: CadInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `part.${extForCad(this.format)}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.entities = res.after.cad?.entity_count ?? 0;
    return {
      format: res.outputFormat,
      entities: this.entities,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  applyCadOps(): { entities: number; minX: number; minY: number } {
    const ops: Operation[] = [
      { op: "cad-normalize-origin", margin_mm: 0 },
      { op: "cad-optimize-toolpath" },
    ];
    const res = callWasm<{
      outputBase64: string;
      after: { cad?: CadInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `part.${extForCad(this.format)}`,
      ops,
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.entities = res.after.cad?.entity_count ?? 0;
    return {
      entities: this.entities,
      minX: res.after.cad?.bbox?.[0] ?? 0,
      minY: res.after.cad?.bbox?.[1] ?? 0,
    };
  }

  mergeCad(): { entities: number; hasPreview: boolean } {
    const ext = extForCad(this.format);
    const merged = callWasm<{
      entityCount: number;
      previewPngBase64?: string | null;
    }>("export2_cad_merge", {
      items: [
        { name: `top.${ext}`, bytesBase64: this.bytesBase64 },
        { name: `bot.${ext}`, bytesBase64: this.bytesBase64 },
      ],
      targetFormat: "dxf",
    });
    return {
      entities: merged.entityCount,
      hasPreview: Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32),
    };
  }

  explodeCad(): { fileCount: number } {
    const ext = extForCad(this.format);
    const exp = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: this.bytesBase64,
      fileName: `part.${ext}`,
    });
    return { fileCount: exp.receipt.file_count };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "transform" }
  | { op: "merge" }
  | { op: "explode" };

const sut = host({
  open: () => new CadHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.resetDxf();
      case "convert":
        return app.convert(a.target);
      case "transform":
        return app.applyCadOps();
      case "merge":
        return app.mergeCad();
      case "explode":
        return app.explodeCad();
    }
  },
  observe: (app) => ({
    format: app.format,
    entities: app.entities,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-cad-cam-pcb-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "transform" }, 2),
      choice<Act>({ op: "merge" }, 1),
      choice<Act>({ op: "explode" }, 1),
    ];
    for (const fmt of CAD_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; entities: number; hasPreview: boolean };
      assert(
        r.format === sent.action.target,
        "cad-format-preserved",
        `got ${r.format} expected ${sent.action.target}`,
      );
      assert(r.entities >= 1, "cad-nonempty-after-convert", `0 entities for ${r.format}`);
      assert(r.hasPreview, "cad-blueprint-preview", `missing preview PNG for ${r.format}`);
    } else if (sent.action.op === "transform") {
      const r = reply as { entities: number; minX: number; minY: number };
      assert(r.entities >= 1, "cad-nonempty-after-transform", "0 entities after CAD ops");
      assert(Math.abs(r.minX) < 1.5, "cad-origin-x", `minX=${r.minX}`);
      assert(Math.abs(r.minY) < 1.5, "cad-origin-y", `minY=${r.minY}`);
    } else if (sent.action.op === "merge") {
      const r = reply as { entities: number; hasPreview: boolean };
      assert(r.entities >= 2, "cad-merge-nonempty", `got ${r.entities} entities`);
      assert(r.hasPreview, "cad-merge-preview", "missing merge preview PNG");
    } else if (sent.action.op === "explode") {
      const r = reply as { fileCount: number };
      assert(r.fileCount >= 3, "cad-explode-files", `got ${r.fileCount} files`);
    }
  },
  check(w) {
    assert(
      w.snapshots.sut.entities >= 1,
      "cad-live-entities",
      `expected >= 1 entity in ${w.snapshots.sut.format}`,
    );
    w.collect(w.snapshots.sut.format, "cad-format");
  },
});
