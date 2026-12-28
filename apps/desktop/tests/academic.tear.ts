import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { getSampleAssets } from "../src/samples";
import type { AcademicInfo, Format, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const ACAD_TARGETS: Format[] = [
  "bib",
  "ris",
  "csljson",
  "enw",
  "tex",
  "org",
  "ttl",
  "jsonld",
  "graphml",
];

class AcademicHost {
  format: Format = "bib";
  bytesBase64 = "";
  nodeCount = 2;

  constructor() {
    this.resetAcademic();
  }

  resetAcademic(): { format: Format; nodeCount: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-bib")!;
    const insp = callWasm<{ inspection: { academic?: AcademicInfo | null } }>("export2_inspect", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
    });
    this.format = "bib";
    this.bytesBase64 = sample.bytesBase64;
    this.nodeCount = insp.inspection.academic?.node_count ?? 0;
    return { format: this.format, nodeCount: this.nodeCount };
  }

  convert(target: Format): { format: Format; nodeCount: number; hasPreview: boolean } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { academic?: AcademicInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `scholarly.${this.format}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.nodeCount = res.after.academic?.node_count ?? 0;
    return {
      format: res.outputFormat,
      nodeCount: this.nodeCount,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  dedupeAndNormalize(): { nodeCount: number; warnings: number } {
    const ops: Operation[] = [{ op: "acad-dedupe" }, { op: "acad-normalize" }];
    const res = callWasm<{
      outputBase64: string;
      after: { academic?: AcademicInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `scholarly.${this.format}`,
      ops,
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.nodeCount = res.after.academic?.node_count ?? 0;
    return {
      nodeCount: this.nodeCount,
      warnings: res.after.academic?.validation_warnings.length ?? 0,
    };
  }

  redactAuthors(): { leaksVaswani: boolean; nodeCount: number } {
    const res = callWasm<{
      outputBase64: string;
      after: { academic?: AcademicInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `scholarly.${this.format}`,
      ops: [{ op: "acad-redact-authors" }],
      targetFormat: "bib",
    });
    this.format = "bib";
    this.bytesBase64 = res.outputBase64;
    this.nodeCount = res.after.academic?.node_count ?? 0;
    const text = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return {
      leaksVaswani: text.includes("Vaswani"),
      nodeCount: this.nodeCount,
    };
  }

  stripDraftsAndCompact(): { drafts: number; comments: number; nodeCount: number } {
    const res = callWasm<{
      outputBase64: string;
      after: { academic?: AcademicInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `scholarly.${this.format}`,
      ops: [{ op: "acad-strip-drafts" }, { op: "acad-compact-graph" }],
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.nodeCount = res.after.academic?.node_count ?? 0;
    return {
      drafts: res.after.academic?.draft_markers ?? 0,
      comments: res.after.academic?.comments_count ?? 0,
      nodeCount: this.nodeCount,
    };
  }

  renderDiagram(): { hasGraph: boolean; hasHubs: boolean } {
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `scholarly.${this.format}`,
      ops: [],
      targetFormat: "svg",
    });
    const svg = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return {
      hasGraph: svg.includes('id="acad-graph"'),
      hasHubs: svg.includes('id="acad-hubs"'),
    };
  }

  formatStyleAndPrune(): { hasRefs: boolean } {
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `scholarly.${this.format}`,
      ops: [
        { op: "acad-prune-broken-cites" },
        { op: "acad-format-style", style: "ieee" },
      ],
      targetFormat: "markdown",
    });
    const md = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return { hasRefs: md.includes("# ") };
  }

  mergeWithTurtle(): { nodeCount: number; hasPreview: boolean } {
    const ttl = getSampleAssets().find((s) => s.id === "sample-ttl")!;
    const res = callWasm<{ nodeCount: number; previewPngBase64?: string | null }>(
      "export2_acad_merge",
      {
        items: [
          { name: `cur.${this.format}`, bytesBase64: this.bytesBase64 },
          { name: ttl.name, bytesBase64: ttl.bytesBase64 },
        ],
        targetFormat: "ttl",
      },
    );
    return {
      nodeCount: res.nodeCount,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  explodeSlices(): { fileCount: number } {
    const exp = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: this.bytesBase64,
      fileName: `scholarly.${this.format}`,
    });
    return { fileCount: exp.receipt.file_count };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "dedupeNormalize" }
  | { op: "redactAuthors" }
  | { op: "stripCompact" }
  | { op: "diagram" }
  | { op: "formatStyle" }
  | { op: "merge" }
  | { op: "explode" };

const sut = host({
  open: () => new AcademicHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.resetAcademic();
      case "convert":
        return app.convert(a.target);
      case "dedupeNormalize":
        return app.dedupeAndNormalize();
      case "redactAuthors":
        return app.redactAuthors();
      case "stripCompact":
        return app.stripDraftsAndCompact();
      case "diagram":
        return app.renderDiagram();
      case "formatStyle":
        return app.formatStyleAndPrune();
      case "merge":
        return app.mergeWithTurtle();
      case "explode":
        return app.explodeSlices();
    }
  },
  observe: (app) => ({
    format: app.format,
    nodeCount: app.nodeCount,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-academic-kg-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "dedupeNormalize" }, 2),
      choice<Act>({ op: "redactAuthors" }, 1),
      choice<Act>({ op: "stripCompact" }, 1),
      choice<Act>({ op: "diagram" }, 1),
      choice<Act>({ op: "formatStyle" }, 1),
      choice<Act>({ op: "merge" }, 1),
      choice<Act>({ op: "explode" }, 1),
    ];
    for (const fmt of ACAD_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; nodeCount: number; hasPreview: boolean };
      assert(r.format === sent.action.target, "acad-format-preserved", `got ${r.format}`);
      assert(r.nodeCount >= 1, "acad-nonempty-after-convert", `0 nodes for ${r.format}`);
      assert(r.hasPreview, "acad-preview-png", `missing preview for ${r.format}`);
    } else if (sent.action.op === "dedupeNormalize") {
      const r = reply as { nodeCount: number; warnings: number };
      assert(r.nodeCount >= 1, "acad-nonempty-after-dedupe", "0 nodes after dedupe");
      assert(r.warnings === 0, "acad-zero-warnings", `got ${r.warnings} warnings`);
    } else if (sent.action.op === "redactAuthors") {
      const r = reply as { leaksVaswani: boolean };
      assert(!r.leaksVaswani, "acad-no-author-leak", "Vaswani leaked after double-blind redact");
    } else if (sent.action.op === "stripCompact") {
      const r = reply as { drafts: number; comments: number };
      assert(r.drafts === 0, "acad-zero-drafts", `left ${r.drafts} draft markers`);
      assert(r.comments === 0, "acad-zero-comments", `left ${r.comments} comments`);
    } else if (sent.action.op === "diagram") {
      const r = reply as { hasGraph: boolean; hasHubs: boolean };
      assert(r.hasGraph, "acad-svg-graph", "missing #acad-graph SVG ID");
      assert(r.hasHubs, "acad-svg-hubs", "missing #acad-hubs SVG ID");
    } else if (sent.action.op === "formatStyle") {
      const r = reply as { hasRefs: boolean };
      assert(r.hasRefs, "acad-style-markdown", "missing Markdown output after acad-format-style");
    } else if (sent.action.op === "merge") {
      const r = reply as { nodeCount: number; hasPreview: boolean };
      assert(r.nodeCount >= 2, "acad-merge-nodes", `got ${r.nodeCount}`);
      assert(r.hasPreview, "acad-merge-preview", "missing merge preview");
    } else if (sent.action.op === "explode") {
      const r = reply as { fileCount: number };
      assert(r.fileCount >= 3, "acad-explode-files", `got ${r.fileCount}`);
    }
  },
  check(w) {
    assert(w.snapshots.sut.nodeCount >= 1, "acad-live-nodes", "expected >= 1 node");
    w.collect(w.snapshots.sut.format, "acad-format");
  },
});
