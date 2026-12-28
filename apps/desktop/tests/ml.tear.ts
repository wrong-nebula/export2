import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { getSampleAssets } from "../src/samples";
import type { Format, MlInfo, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const ML_WEIGHT_TARGETS: Format[] = [
  "gguf",
  "safetensors",
  "onnx",
  "npy",
  "modelcard",
];

class MlHost {
  format: Format = "safetensors";
  bytesBase64 = "";
  tensorCount = 2;

  constructor() {
    this.resetWeights();
  }

  resetWeights(): { format: Format; tensorCount: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-safetensors")!;
    const insp = callWasm<{ inspection: { ml?: MlInfo | null } }>("export2_inspect", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
    });
    this.format = "safetensors";
    this.bytesBase64 = sample.bytesBase64;
    this.tensorCount = insp.inspection.ml?.tensor_count ?? 0;
    return { format: this.format, tensorCount: this.tensorCount };
  }

  convertWeights(target: Format): { format: Format; hasPreview: boolean; mlKind: string } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { ml?: MlInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `model.${this.format}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.tensorCount = res.after.ml?.tensor_count ?? 0;
    return {
      format: res.outputFormat,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
      mlKind: res.after.ml?.ml_kind ?? "",
    };
  }

  quantizeAndEditMeta(bits: number): { license: string | null; vramMb: number } {
    const ops: Operation[] = [
      { op: "ml-strip-metadata" },
      { op: "ml-edit-metadata", key: "general.license", value: "apache-2.0" },
      { op: "ml-quantize-estimate", bits },
    ];
    const res = callWasm<{
      outputBase64: string;
      after: { ml?: MlInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `model.${this.format}`,
      ops,
      targetFormat: "gguf",
    });
    this.format = "gguf";
    this.bytesBase64 = res.outputBase64;
    this.tensorCount = res.after.ml?.tensor_count ?? 0;
    return {
      license: res.after.ml?.license ?? null,
      vramMb: res.after.ml?.estimated_vram_mb ?? 0,
    };
  }

  cleanChatDataset(schema: string): { examples: number; piiCount: number; leaksEmail: boolean } {
    const sft = getSampleAssets().find((s) => s.id === "sample-chatjsonl")!;
    const res = callWasm<{
      outputBase64: string;
      after: { ml?: MlInfo | null };
    }>("export2_process", {
      bytesBase64: sft.bytesBase64,
      fileName: sft.name,
      ops: [
        { op: "ml-redact-pii" },
        { op: "ml-dedupe" },
        { op: "ml-convert-chat-schema", schema },
      ],
      targetFormat: "chatjsonl",
    });
    const decoded = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return {
      examples: res.after.ml?.example_count ?? 0,
      piiCount: res.after.ml?.pii_findings.length ?? 0,
      leaksEmail: decoded.includes("alice@example.com") || decoded.includes("sk-proj-"),
    };
  }

  renderDiagram(): { hasChart: boolean; hasAudit: boolean; hasVram: boolean } {
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `model.${this.format}`,
      ops: [],
      targetFormat: "svg",
    });
    const svg = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return {
      hasChart: svg.includes('id="ml-chart"'),
      hasAudit: svg.includes('id="ml-audit-panel"'),
      hasVram: svg.includes('id="ml-vram-breakdown"'),
    };
  }

  sanitizeNanAndTruncate(): { nanCount: number; totalTokens: number } {
    const w = callWasm<{ after: { ml?: MlInfo | null } }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `model.${this.format}`,
      ops: [{ op: "ml-sanitize-nan" }],
      targetFormat: "safetensors",
    });
    const sft = getSampleAssets().find((s) => s.id === "sample-chatjsonl")!;
    const d = callWasm<{ after: { ml?: MlInfo | null } }>("export2_process", {
      bytesBase64: sft.bytesBase64,
      fileName: sft.name,
      ops: [{ op: "ml-redact-pii" }, { op: "ml-truncate-tokens", max_tokens: 12 }],
      targetFormat: "chatjsonl",
    });
    return {
      nanCount: w.after.ml?.nan_inf_count ?? 0,
      totalTokens: d.after.ml?.total_tokens ?? 0,
    };
  }

  mergeArtifacts(): { inputCount: number; byteSize: number; hasPreview: boolean } {
    const evals = getSampleAssets().find((s) => s.id === "sample-mleval")!;
    const res = callWasm<{
      inputCount: number;
      byteSize: number;
      previewPngBase64?: string | null;
    }>("export2_ml_merge", {
      items: [
        { name: `model.${this.format}`, bytesBase64: this.bytesBase64 },
        { name: evals.name, bytesBase64: evals.bytesBase64 },
      ],
      targetFormat: "modelcard",
    });
    return {
      inputCount: res.inputCount,
      byteSize: res.byteSize,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  explodeSlices(): { fileCount: number } {
    const exp = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: this.bytesBase64,
      fileName: `model.${this.format}`,
    });
    return { fileCount: exp.receipt.file_count };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "quantize"; bits: number }
  | { op: "cleanChat"; schema: string }
  | { op: "diagram" }
  | { op: "sanitizeTruncate" }
  | { op: "merge" }
  | { op: "explode" };

const sut = host({
  open: () => new MlHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.resetWeights();
      case "convert":
        return app.convertWeights(a.target);
      case "quantize":
        return app.quantizeAndEditMeta(a.bits);
      case "cleanChat":
        return app.cleanChatDataset(a.schema);
      case "diagram":
        return app.renderDiagram();
      case "sanitizeTruncate":
        return app.sanitizeNanAndTruncate();
      case "merge":
        return app.mergeArtifacts();
      case "explode":
        return app.explodeSlices();
    }
  },
  observe: (app) => ({
    format: app.format,
    tensorCount: app.tensorCount,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-ai-ml-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "quantize", bits: 4 }, 1),
      choice<Act>({ op: "quantize", bits: 8 }, 1),
      choice<Act>({ op: "quantize", bits: 16 }, 1),
      choice<Act>({ op: "cleanChat", schema: "openai" }, 1),
      choice<Act>({ op: "cleanChat", schema: "sharegpt" }, 1),
      choice<Act>({ op: "cleanChat", schema: "alpaca" }, 1),
      choice<Act>({ op: "cleanChat", schema: "dpo" }, 1),
      choice<Act>({ op: "diagram" }, 1),
      choice<Act>({ op: "sanitizeTruncate" }, 1),
      choice<Act>({ op: "merge" }, 1),
      choice<Act>({ op: "explode" }, 1),
    ];
    for (const fmt of ML_WEIGHT_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; hasPreview: boolean; mlKind: string };
      assert(r.format === sent.action.target, "ml-format-preserved", `got ${r.format}`);
      assert(r.hasPreview, "ml-preview-png", `missing preview for ${r.format}`);
      assert(r.mlKind.length > 0, "ml-kind-nonempty", `empty mlKind for ${r.format}`);
    } else if (sent.action.op === "quantize") {
      const r = reply as { license: string | null; vramMb: number };
      assert(r.license === "apache-2.0", "ml-license-edited", `got ${r.license}`);
      assert(r.vramMb >= 0, "ml-vram-nonnegative", `got ${r.vramMb}`);
    } else if (sent.action.op === "cleanChat") {
      const r = reply as { examples: number; piiCount: number; leaksEmail: boolean };
      assert(r.examples === 2, "ml-dedupe-count", `got ${r.examples}`);
      assert(r.piiCount === 0, "ml-zero-pii", `got ${r.piiCount}`);
      assert(!r.leaksEmail, "ml-no-pii-leak", "PII leaked after ml-redact-pii");
    } else if (sent.action.op === "diagram") {
      const r = reply as { hasChart: boolean; hasAudit: boolean; hasVram: boolean };
      assert(r.hasChart, "ml-svg-chart", "missing #ml-chart");
      assert(r.hasAudit, "ml-svg-audit", "missing #ml-audit-panel");
      assert(r.hasVram, "ml-svg-vram", "missing #ml-vram-breakdown");
    } else if (sent.action.op === "sanitizeTruncate") {
      const r = reply as { nanCount: number; totalTokens: number };
      assert(r.nanCount === 0, "ml-nan-sanitized", `got ${r.nanCount}`);
      assert(r.totalTokens <= 36, "ml-tokens-capped", `got ${r.totalTokens}`);
    } else if (sent.action.op === "merge") {
      const r = reply as { inputCount: number; byteSize: number; hasPreview: boolean };
      assert(r.inputCount === 2, "ml-merge-count", `got ${r.inputCount}`);
      assert(r.byteSize > 20, "ml-merge-size", `got ${r.byteSize}`);
      assert(r.hasPreview, "ml-merge-preview", "missing merge preview");
    } else if (sent.action.op === "explode") {
      const r = reply as { fileCount: number };
      assert(r.fileCount >= 3, "ml-explode-files", `got ${r.fileCount}`);
    }
  },
  check(w) {
    assert(w.snapshots.sut.format.length > 0, "ml-live-format", "empty format");
    w.collect(w.snapshots.sut.format, "ml-format");
  },
});
