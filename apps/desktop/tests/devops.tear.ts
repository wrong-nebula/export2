import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { getSampleAssets } from "../src/samples";
import type { DevopsInfo, Format, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const DEVOPS_TARGETS: Format[] = [
  "dockerfile",
  "compose",
  "k8s",
  "tf",
  "openapi",
  "graphql",
  "proto",
  "gha",
  "helm",
];

class DevopsHost {
  format: Format = "k8s";
  bytesBase64 = "";
  itemCount = 3;

  constructor() {
    this.resetDevops();
  }

  resetDevops(): { format: Format; itemCount: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-k8s")!;
    const insp = callWasm<{ inspection: { devops?: DevopsInfo | null } }>("export2_inspect", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
    });
    this.format = "k8s";
    this.bytesBase64 = sample.bytesBase64;
    this.itemCount = insp.inspection.devops?.item_count ?? 0;
    return { format: this.format, itemCount: this.itemCount };
  }

  convert(target: Format): { format: Format; itemCount: number; hasPreview: boolean } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { devops?: DevopsInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `stack.${this.format}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.itemCount = res.after.devops?.item_count ?? 0;
    return {
      format: res.outputFormat,
      itemCount: this.itemCount,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  hardenAndPin(): { itemCount: number; unpinned: number; secrets: number; risks: number } {
    const ops: Operation[] = [
      { op: "devops-pin-versions", default_tag: "1.27-alpine" },
      { op: "devops-redact-secrets" },
      { op: "devops-harden" },
      { op: "devops-dedupe" },
    ];
    const res = callWasm<{
      outputBase64: string;
      after: { devops?: DevopsInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `stack.${this.format}`,
      ops,
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.itemCount = res.after.devops?.item_count ?? 0;
    return {
      itemCount: this.itemCount,
      unpinned: res.after.devops?.unpinned_images.length ?? 0,
      secrets: res.after.devops?.secret_findings.length ?? 0,
      risks: res.after.devops?.security_findings.length ?? 0,
    };
  }

  renderDiagram(): { hasDiagram: boolean } {
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `stack.${this.format}`,
      ops: [],
      targetFormat: "svg",
    });
    const svg = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return {
      hasDiagram:
        svg.includes("id=\"devops-diagram\"") &&
        svg.includes("id=\"devops-dep-graph\"") &&
        svg.includes("id=\"devops-audit-bar\""),
    };
  }

  validateRefs(): { itemCount: number; circularCount: number } {
    const res = callWasm<{
      outputBase64: string;
      after: { devops?: DevopsInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `stack.${this.format}`,
      ops: [{ op: "devops-validate-refs" }],
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.itemCount = res.after.devops?.item_count ?? 0;
    return {
      itemCount: this.itemCount,
      circularCount: res.after.devops?.circular_deps?.length ?? 0,
    };
  }

  extractImages(): { itemCount: number } {
    const res = callWasm<{
      after: { devops?: DevopsInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `stack.${this.format}`,
      ops: [{ op: "devops-extract-images" }],
      targetFormat: "k8s",
    });
    return {
      itemCount: res.after.devops?.item_count ?? 0,
    };
  }

  mergeBundles(): { itemCount: number; hasPreview: boolean } {
    const compose = getSampleAssets().find((s) => s.id === "sample-compose")!;
    const merged = callWasm<{
      itemCount: number;
      previewPngBase64: string | null;
    }>("export2_devops_merge", {
      items: [
        { name: `stack.${this.format}`, bytesBase64: this.bytesBase64 },
        { name: compose.name, bytesBase64: compose.bytesBase64 },
      ],
      targetFormat: "k8s",
    });
    return {
      itemCount: merged.itemCount,
      hasPreview: Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32),
    };
  }

  explodeBundle(): { fileCount: number } {
    const exp = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: this.bytesBase64,
      fileName: `stack.${this.format}`,
    });
    return { fileCount: exp.receipt.file_count };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "harden" }
  | { op: "validateRefs" }
  | { op: "extractImages" }
  | { op: "diagram" }
  | { op: "merge" }
  | { op: "explode" };

const sut = host({
  open: () => new DevopsHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.resetDevops();
      case "convert":
        return app.convert(a.target);
      case "harden":
        return app.hardenAndPin();
      case "validateRefs":
        return app.validateRefs();
      case "extractImages":
        return app.extractImages();
      case "diagram":
        return app.renderDiagram();
      case "merge":
        return app.mergeBundles();
      case "explode":
        return app.explodeBundle();
    }
  },
  observe: (app) => ({
    format: app.format,
    itemCount: app.itemCount,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-devops-schemas-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "harden" }, 2),
      choice<Act>({ op: "validateRefs" }, 1),
      choice<Act>({ op: "extractImages" }, 1),
      choice<Act>({ op: "diagram" }, 1),
      choice<Act>({ op: "merge" }, 1),
      choice<Act>({ op: "explode" }, 1),
    ];
    for (const fmt of DEVOPS_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; itemCount: number; hasPreview: boolean };
      assert(r.format === sent.action.target, "devops-format-preserved", `got ${r.format}`);
      assert(r.itemCount >= 1, "devops-nonempty-after-convert", `0 items for ${r.format}`);
      assert(r.hasPreview, "devops-preview-png", `missing preview for ${r.format}`);
    } else if (sent.action.op === "harden") {
      const r = reply as { itemCount: number; unpinned: number; secrets: number; risks: number };
      assert(r.itemCount >= 1, "devops-nonempty-after-harden", "0 items after harden");
      assert(r.unpinned === 0, "devops-zero-unpinned", `left ${r.unpinned} unpinned`);
      assert(r.secrets === 0, "devops-zero-secrets", `left ${r.secrets} secrets`);
      assert(r.risks === 0, "devops-zero-risks", `left ${r.risks} security risks`);
    } else if (sent.action.op === "validateRefs") {
      const r = reply as { itemCount: number; circularCount: number };
      assert(r.itemCount >= 1, "devops-nonempty-after-validate-refs", "0 items after validate-refs");
      assert(r.circularCount === 0, "devops-zero-cycles", `left ${r.circularCount} cycles`);
    } else if (sent.action.op === "extractImages") {
      const r = reply as { itemCount: number };
      assert(r.itemCount >= 1, "devops-nonempty-after-extract-images", "0 items after extract-images");
    } else if (sent.action.op === "diagram") {
      const r = reply as { hasDiagram: boolean };
      assert(r.hasDiagram, "devops-svg-diagram", "missing devops-diagram SVG IDs");
    } else if (sent.action.op === "merge") {
      const r = reply as { itemCount: number; hasPreview: boolean };
      assert(r.itemCount >= 2, "devops-merge-items", `got ${r.itemCount}`);
      assert(r.hasPreview, "devops-merge-preview", "missing merge preview");
    } else if (sent.action.op === "explode") {
      const r = reply as { fileCount: number };
      assert(r.fileCount >= 2, "devops-explode-files", `got ${r.fileCount}`);
    }
  },
  check(w) {
    assert(w.snapshots.sut.itemCount >= 1, "devops-live-items", "expected >= 1 devops item");
    w.collect(w.snapshots.sut.format, "devops-format");
  },
});
