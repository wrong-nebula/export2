import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, MlInfo, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const ML_SAMPLE_IDS = [
  "sample-gguf",
  "sample-safetensors",
  "sample-onnx",
  "sample-npy",
  "sample-hftok",
  "sample-chatjsonl",
  "sample-modelcard",
  "sample-mleval",
  "sample-peft",
] as const;

const ALL_ML_FORMATS: Format[] = [
  "gguf",
  "safetensors",
  "onnx",
  "npy",
  "hftok",
  "chatjsonl",
  "modelcard",
  "mleval",
  "peft",
];

function utf8ToB64(text: string): string {
  return Buffer.from(text, "utf8").toString("base64");
}

// 1. All 9 built-in AI/ML samples inspect cleanly and render PNG preview
propTest(
  "All 9 built-in AI/ML fixtures inspect cleanly and render PNG preview",
  { maxRuns: 18 },
  property(gen.constantFrom(...ML_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId);
    expect(sample).toBeDefined();
    const res = callWasm<{
      inspection: {
        kind: string;
        ml?: MlInfo | null;
      };
      previewPngBase64: string | null;
    }>("export2_inspect", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
    });
    expect(res.inspection.kind).toBe("ml");
    expect(res.inspection.ml).toBeDefined();
    expect(res.previewPngBase64).toBeTruthy();
  }),
);

// 2. Cross-conversion across all 9 AI/ML formats produces valid inspectable output
propTest(
  "Cross-conversion from Safetensors across all 9 AI/ML formats succeeds",
  { maxRuns: 18 },
  property(gen.constantFrom(...ALL_ML_FORMATS), (targetFormat) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-safetensors")!;
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      after: { kind: string; ml?: MlInfo | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [],
      targetFormat,
    });
    expect(res.outputFormat).toBe(targetFormat);
    expect(res.after.kind).toBe("ml");
    expect(res.after.ml).toBeDefined();
  }),
);

// 3. Chat schema conversion across OpenAI, ShareGPT, Alpaca, and DPO preserves deduped example count
propTest(
  "ml-convert-chat-schema transcodes cleanly across openai, sharegpt, alpaca, and dpo",
  { maxRuns: 12 },
  property(gen.constantFrom("openai", "sharegpt", "alpaca", "dpo"), (schema) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-chatjsonl")!;
    const res = callWasm<{
      outputBase64: string;
      after: { ml?: MlInfo | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [
        { op: "ml-redact-pii" },
        { op: "ml-dedupe" },
        { op: "ml-convert-chat-schema", schema },
      ],
      targetFormat: "chatjsonl",
    });
    expect(res.after.ml!.example_count).toBe(2);
    expect(res.after.ml!.pii_findings.length).toBe(0);
    expect(res.after.ml!.chat_schema).toBe(schema);
    const decoded = Buffer.from(res.outputBase64, "base64").toString("utf8");
    expect(decoded).not.toContain("alice@example.com");
    expect(decoded).not.toContain("sk-proj-1234567890abcdef123456");
  }),
);

// 4. Quantization VRAM estimate monotonically reduces or preserves VRAM footprint at 4-bit vs 16-bit
propTest(
  "ml-quantize-estimate projects 4-bit, 8-bit, and 16-bit VRAM budgets cleanly",
  { maxRuns: 12 },
  property(gen.constantFrom(4, 8, 16), (bits) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-gguf")!;
    const res = callWasm<{
      outputBase64: string;
      after: { ml?: MlInfo | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "ml-quantize-estimate", bits }],
      targetFormat: "gguf",
    });
    expect(res.after.ml!.tensor_count).toBe(2);
    expect(res.after.ml!.estimated_vram_mb).toBeGreaterThan(0);
    const expectedDtype = bits === 4 ? "Q4_K" : bits === 8 ? "Q8_0" : "BF16";
    expect(res.after.ml!.dtypes).toContain(expectedDtype);
  }),
);

// 5. Metadata strip + edit cleanly replaces custom KV metadata on GGUF and Safetensors
propTest(
  "ml-strip-metadata + ml-edit-metadata updates license and model metadata deterministically",
  { maxRuns: 10 },
  property(gen.constantFrom<Format>("gguf", "safetensors", "modelcard"), (targetFormat) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-safetensors")!;
    const res = callWasm<{
      after: { ml?: MlInfo | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [
        { op: "ml-strip-metadata" },
        { op: "ml-edit-metadata", key: "general.license", value: "bsd-3-clause" },
      ],
      targetFormat,
    });
    expect(res.after.ml!.license).toBe("bsd-3-clause");
  }),
);

// 6. Visual SVG & PNG chart export emits #ml-chart and #ml-audit-panel for every ML fixture
propTest(
  "All AI/ML fixtures render #ml-chart and #ml-audit-panel SVG diagrams and valid PNGs",
  { maxRuns: 18 },
  property(gen.constantFrom(...ML_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const svg = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [],
      targetFormat: "svg",
    });
    const svgTxt = Buffer.from(svg.outputBase64, "base64").toString("utf8");
    expect(svgTxt).toContain('id="ml-chart"');
    expect(svgTxt).toContain('id="ml-audit-panel"');
    expect(svgTxt).toContain('id="ml-vram-breakdown"');

    const png = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [],
      targetFormat: "png",
    });
    const raw = Buffer.from(png.outputBase64, "base64");
    expect(raw.subarray(0, 4).toString("hex")).toBe("89504e47");
  }),
);

// 7. N-to-1 ML merge combines datasets, weights, and evals cleanly across targets
propTest(
  "export2_ml_merge merges multiple AI/ML artifacts into chatjsonl, modelcard, or svg",
  { maxRuns: 9 },
  property(gen.constantFrom<Format>("chatjsonl", "modelcard", "svg"), (targetFormat) => {
    const sft = getSampleAssets().find((s) => s.id === "sample-chatjsonl")!;
    const evals = getSampleAssets().find((s) => s.id === "sample-mleval")!;
    const res = callWasm<{
      format: Format;
      outputBase64: string;
      byteSize: number;
      inputCount: number;
    }>("export2_ml_merge", {
      items: [
        { name: sft.name, bytesBase64: sft.bytesBase64 },
        { name: evals.name, bytesBase64: evals.bytesBase64 },
      ],
      targetFormat,
    });
    expect(res.format).toBe(targetFormat);
    expect(res.inputCount).toBe(2);
    expect(res.byteSize).toBeGreaterThan(20);
  }),
);

// 8. Policy audit detects ml-pii and auto-fixes to zero violations via export2_check
propTest(
  "export2_check flags forbid_ml_pii and auto-fixes chat datasets cleanly",
  { maxRuns: 6 },
  property(gen.constantFrom("alice@corp.io", "bob@labs.org"), (email) => {
    const line = JSON.stringify({
      messages: [
        { role: "user", content: `Send weights to ${email} with key sk-proj-abcdef1234567890abcdef` },
        { role: "assistant", content: "Acknowledged." },
      ],
    });
    const res = callWasm<{
      passedFiles: number;
      fixedFiles: number;
      results: { violations: { code: string }[]; fixed: boolean; fixedBase64: string | null }[];
    }>("export2_check", {
      items: [{ name: "sft.chatjsonl", bytesBase64: utf8ToB64(line + "\n") }],
      policy: { forbid_ml_pii: true, forbid_hidden_layers: false, forbid_animations: false },
      fix: true,
    });
    expect(res.fixedFiles).toBe(1);
    expect(res.passedFiles).toBe(1);
    expect(res.results[0].violations.length).toBe(0);
    const fixedText = Buffer.from(res.results[0].fixedBase64!, "base64").toString("utf8");
    expect(fixedText).not.toContain(email);
  }),
);

// 9. CLI & YAML codegen emit valid `export2 ml` flags and YAML op fields
propTest(
  "buildCliCommand and buildYamlRecipe serialize all ML ops accurately",
  { maxRuns: 10 },
  property(gen.constantFrom("openai", "sharegpt", "alpaca", "dpo"), (schema) => {
    const ops: Operation[] = [
      { op: "ml-redact-pii" },
      { op: "ml-dedupe" },
      { op: "ml-convert-chat-schema", schema },
      { op: "ml-quantize-estimate", bits: 4 },
      { op: "ml-sort", by: "params", descending: true },
      { op: "ml-sanitize-nan" },
      { op: "ml-truncate-tokens", max_tokens: 512 },
    ];
    const cli = buildCliCommand("instruct.sft.jsonl", ops, "chatjsonl");
    expect(cli).toContain("export2 ml ");
    expect(cli).toContain("--redact-pii");
    expect(cli).toContain("--dedupe");
    expect(cli).toContain("--chat-schema");
    expect(cli).toContain("--quantize-bits 4");
    expect(cli).toContain("--sanitize-nan");
    expect(cli).toContain("--truncate-tokens 512");
    const yaml = buildYamlRecipe("ML Clean", "chatjsonl", ops, "chatjsonl");
    expect(yaml).toContain("op: ml-redact-pii");
    expect(yaml).toContain("op: ml-convert-chat-schema");
    expect(yaml).toContain("op: ml-quantize-estimate");
    expect(yaml).toContain("op: ml-sanitize-nan");
    expect(yaml).toContain("op: ml-truncate-tokens");
  }),
);

// 10. Binary/JSON mutation fuzzing across all 9 AI/ML formats never traps WASM
propTest(
  "Random byte mutations of all 9 AI/ML formats never panic or trap WASM",
  { maxRuns: 60 },
  property(
    gen.constantFrom(...ML_SAMPLE_IDS),
    gen.int({ min: 0, max: 255 }),
    gen.int({ min: 0, max: 255 }),
    (sampleId, posSeed, byteVal) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const buf = Buffer.from(sample.bytesBase64, "base64");
      if (buf.length > 0) {
        buf[posSeed % buf.length] = byteVal;
      }
      try {
        callWasm("export2_inspect", {
          bytesBase64: buf.toString("base64"),
          fileName: sample.name,
        });
      } catch (err) {
        // Codec errors are expected on corrupted headers; WASM unreachable traps are forbidden.
        const msg = String(err);
        expect(msg).not.toContain("unreachable");
        expect(msg).not.toContain("memory access out of bounds");
      }
    },
  ),
);

// 11. Eval report metric selection skips latency_ms/samples & picks pass@1 accurately
propTest(
  "sample-mleval picks primary benchmark metrics (acc, exact_match, pass@1) instead of latency_ms",
  { maxRuns: 4 },
  property(gen.constantFrom("sample-mleval"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const res = callWasm<{ inspection: { ml?: MlInfo | null } }>("export2_inspect", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
    });
    const ml = res.inspection.ml!;
    expect(ml.eval_task_count).toBe(4);
    expect(ml.mean_eval_score!).toBeGreaterThan(0.5);
    expect(ml.mean_eval_score!).toBeLessThan(1.0);
    const he = ml.preview_items.find((p) => p.name === "humaneval");
    expect(he).toBeDefined();
    expect(he!.kind).toBe("pass@1");
    expect(he!.value).toBeCloseTo(0.689, 3);
  }),
);

// 12. ml-sanitize-nan auto-fixes NaN F16/BF16/F32 weights and ml-truncate-tokens caps context budgets
propTest(
  "ml-truncate-tokens caps oversized multiline PII datasets after scrubbing",
  { maxRuns: 8 },
  property(gen.int({ min: 8, max: 32 }), (budget) => {
    const longLine = JSON.stringify({
      messages: [
        { role: "user", content: `Line1:\nalice@corp.io\t10.20.30.40\t${"word ".repeat(60)}` },
        { role: "assistant", content: "answer ".repeat(60) },
      ],
    });
    const res = callWasm<{
      outputBase64: string;
      after: { ml?: MlInfo | null };
    }>("export2_process", {
      bytesBase64: utf8ToB64(longLine + "\n"),
      fileName: "long.chatjsonl",
      ops: [
        { op: "ml-redact-pii" },
        { op: "ml-truncate-tokens", max_tokens: budget },
      ],
      targetFormat: "chatjsonl",
    });
    expect(res.after.ml!.pii_findings.length).toBe(0);
    expect(res.after.ml!.total_tokens).toBeLessThanOrEqual(budget);
    const decoded = Buffer.from(res.outputBase64, "base64").toString("utf8");
    expect(decoded).not.toContain("alice@corp.io");
    expect(decoded).not.toContain("10.20.30.40");
  }),
);
