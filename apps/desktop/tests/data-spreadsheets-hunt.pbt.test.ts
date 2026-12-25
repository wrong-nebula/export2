import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { DataInfo, Format, Operation } from "../src/types";
import { bytesToB64, callWasm, utf8ToB64 } from "./wasmHarness";

const DATA_FORMATS: Format[] = [
  "csv",
  "tsv",
  "xlsx",
  "jsondata",
  "jsonl",
  "yaml",
  "toml",
  "xmldata",
  "sql",
];

function extForData(fmt: Format): string {
  if (fmt === "jsondata") return "json";
  if (fmt === "xmldata") return "xml";
  return fmt;
}

// 1. Cross-converting CSV across all 9 data formats + Markdown/HTML/PDF/SVG/PNG preserves rows & schema
propTest(
  "CSV cross-converts cleanly across XLSX, TSV, JSON, JSONL, YAML, TOML, XML, SQL, Markdown, HTML, PDF, SVG, and PNG",
  { maxRuns: 55 },
  property(
    gen.constantFrom<Format>(
      "csv",
      "tsv",
      "xlsx",
      "jsondata",
      "jsonl",
      "yaml",
      "toml",
      "xmldata",
      "sql",
      "markdown",
      "html",
      "pdf",
      "svg",
      "png",
    ),
    (target) => {
      const sampleCsv = getSampleAssets().find((s) => s.id === "sample-csv")!;
      const out = callWasm<{
        outputBase64: string;
        outputFormat: Format;
        previewPngBase64?: string | null;
        after: { format: Format; data?: DataInfo | null };
      }>("export2_process", {
        bytesBase64: sampleCsv.bytesBase64,
        fileName: "sales-metrics.csv",
        ops: [],
        targetFormat: target,
      });
      expect(out.outputFormat).toBe(target);
      expect(out.outputBase64.length).toBeGreaterThan(24);

      if (DATA_FORMATS.includes(target)) {
        expect(out.previewPngBase64?.length ?? 0).toBeGreaterThan(80);
        const reinsp = callWasm<{
          inspection: { format: Format; data?: DataInfo | null };
        }>("export2_inspect", {
          bytesBase64: out.outputBase64,
          fileName: `out.${extForData(target)}`,
        });
        expect(reinsp.inspection.format).toBe(target);
        expect(reinsp.inspection.data?.row_count).toBe(6);
        expect(reinsp.inspection.data?.column_count).toBe(6);
      }
    },
  ),
);

// 2. Data ops (dedupe, filter, sort, select, limit, mask-pii) enforce exact row/col/PII invariants
propTest(
  "data ops dedupe, filter, sort, select, limit, and mask PII cleanly across XLSX/JSONL/SQL",
  { maxRuns: 45 },
  property(
    gen.constantFrom<Format>("xlsx", "jsonl", "csv", "sql", "yaml"),
    gen.constantFrom(true, false),
    gen.int({ min: 1, max: 4 }),
    (target, descending, limit) => {
      const sampleCsv = getSampleAssets().find((s) => s.id === "sample-csv")!;
      const res = callWasm<{
        outputBase64: string;
        after: { data?: DataInfo | null };
      }>("export2_process", {
        bytesBase64: sampleCsv.bytesBase64,
        fileName: "sales-metrics.csv",
        ops: [
          { op: "data-dedupe", columns: null },
          { op: "data-filter", column: "revenue", cmp: "gte", value: "2000" },
          { op: "data-sort", column: "revenue", descending },
          { op: "data-mask-pii", columns: null },
          { op: "data-select-columns", columns: ["customer", "email", "revenue"] },
          { op: "data-limit", offset: 0, limit },
        ] satisfies Operation[],
        targetFormat: target,
      });
      const data = res.after.data;
      expect(data).toBeTruthy();
      expect(data!.column_count).toBe(3);
      expect(data!.row_count).toBeLessThanOrEqual(limit);
      expect(data!.row_count).toBeGreaterThanOrEqual(1);
      expect(data!.pii_columns.length).toBe(0);
      expect(data!.preview_rows[0][1]).toContain("***@");
    },
  ),
);

// 3. Data-aware export2_check detects unmasked PII and auto-repairs cleanly without false max_width errors
propTest(
  "export2_check detects PII & row limits on datasets and auto-fixes without false max-width errors",
  { maxRuns: 24 },
  property(gen.int({ min: 1, max: 4 }), (maxRows) => {
    const sampleCsv = getSampleAssets().find((s) => s.id === "sample-csv")!;
    const report = callWasm<{
      results: {
        violations: { code: string }[];
        fixed: boolean;
      }[];
    }>("export2_check", {
      items: [{ name: "sales-metrics.csv", bytesBase64: sampleCsv.bytesBase64 }],
      policy: {
        max_width: 64,
        max_height: 64,
        forbid_hidden_layers: false,
        forbid_animations: false,
        max_rows: maxRows,
        forbid_pii: true,
      },
      fix: true,
    });
    expect(report.results.length).toBe(1);
    expect(report.results[0].fixed).toBe(true);
    expect(report.results[0].violations.length).toBe(0);
  }),
);

// 4. Explode on XLSX / CSV / JSONL emits per-sheet CSV + schema.json + table.md + SHA-256 receipt
propTest(
  "export2_explode splits XLSX, CSV, JSONL, and YAML into sheet CSVs, schema.json, and SHA-256 receipt",
  { maxRuns: 24 },
  property(gen.constantFrom<Format>("xlsx", "csv", "jsonl", "yaml"), (fmt) => {
    const sampleCsv = getSampleAssets().find((s) => s.id === "sample-csv")!;
    const converted = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sampleCsv.bytesBase64,
      fileName: "sales.csv",
      ops: [],
      targetFormat: fmt,
    });
    const exploded = callWasm<{
      sourceFormat: Format;
      receipt: { file_count: number; files: { path: string; sha256: string }[] };
    }>("export2_explode", {
      bytesBase64: converted.outputBase64,
      fileName: `sales.${extForData(fmt)}`,
    });
    expect(exploded.sourceFormat).toBe(fmt);
    expect(exploded.receipt.file_count).toBeGreaterThanOrEqual(3);
    expect(exploded.receipt.files.some((f) => f.path.endsWith("schema.json"))).toBe(true);
    expect(exploded.receipt.files.some((f) => f.path.endsWith(".csv"))).toBe(true);
    for (const f of exploded.receipt.files) {
      expect(f.sha256.length).toBe(64);
    }
  }),
);

// 5. Malformed XLSX / CSV / JSON / JSONL / YAML / TOML / XML / SQL payloads fail cleanly without trapping WASM
propTest(
  "malformed data and spreadsheet payloads fail cleanly without trapping WASM",
  { maxRuns: 80 },
  property(
    gen.constantFrom("bad.xlsx", "bad.csv", "bad.jsonl", "bad.yaml", "bad.toml", "bad.sql"),
    gen.array(gen.int({ min: 0, max: 255 }), { minLength: 4, maxLength: 96 }),
    (fileName, rawBytes) => {
      const buf = new Uint8Array(rawBytes);
      if (fileName.endsWith(".xlsx") && buf.length >= 4) {
        buf.set([0x50, 0x4b, 0x03, 0x04], 0);
      }
      try {
        callWasm("export2_inspect", {
          bytesBase64: bytesToB64(buf),
          fileName,
        });
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        expect(msg.toLowerCase()).not.toContain("unreachable");
        expect(msg.toLowerCase()).not.toContain("out of bounds");
      }
    },
  ),
);

// 6. buildCliCommand & buildYamlRecipe parity for `export2 data`
propTest(
  "buildCliCommand emits strictly valid `export2 data` flags and buildYamlRecipe serializes data ops",
  { maxRuns: 40 },
  property(
    gen.constantFrom<Format>("xlsx", "csv", "tsv", "jsondata", "jsonl", "yaml", "toml", "sql"),
    gen.constantFrom(true, false),
    (target, descending) => {
      const ops: Operation[] = [
        { op: "data-select-columns", columns: ["customer", "email", "revenue"] },
        { op: "data-filter", column: "region", cmp: "eq", value: "US" },
        { op: "data-sort", column: "revenue", descending },
        { op: "data-dedupe", columns: ["email"] },
        { op: "data-limit", offset: 0, limit: 25 },
        { op: "data-mask-pii", columns: null },
      ];
      const cmd = buildCliCommand("sales.csv", ops, target, 85);
      expect(cmd).toContain("export2 data ");
      expect(cmd).toContain("--select ");
      expect(cmd).toContain("--filter ");
      expect(cmd).toContain("--sort ");
      expect(cmd).toContain("--dedupe ");
      expect(cmd).toContain("--limit ");
      expect(cmd).toContain("--mask-pii");

      const yaml = buildYamlRecipe("Clean Sales", "csv", ops, target, 85);
      expect(yaml).toContain("op: data-select-columns");
      expect(yaml).toContain("op: data-filter");
      expect(yaml).toContain("cmp: eq");
      expect(yaml).toContain("op: data-sort");
      expect(yaml).toContain("op: data-dedupe");
      expect(yaml).toContain("op: data-limit");
      expect(yaml).toContain("op: data-mask-pii");
    },
  ),
);
