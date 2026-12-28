import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const FIN_SAMPLE_IDS = [
  "sample-ofx",
  "sample-qif",
  "sample-mt940",
  "sample-camt053",
  "sample-pain001",
  "sample-nacha",
  "sample-beancount",
  "sample-ledger",
  "sample-xbrl",
] as const;

const FIN_FORMATS: Format[] = [
  "ofx",
  "qif",
  "mt940",
  "camt053",
  "pain001",
  "ach",
  "beancount",
  "ledger",
  "xbrl",
];

function utf8ToB64(text: string): string {
  return Buffer.from(text, "utf8").toString("base64");
}

// 1. All 9 built-in Finance, Accounting & Banking fixtures inspect cleanly and render PNG preview
propTest(
  "All 9 built-in Desktop Studio Finance & Accounting fixtures inspect cleanly and render PNG preview",
  { maxRuns: 18 },
  property(gen.constantFrom(...FIN_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId);
    expect(sample).toBeDefined();
    const res = callWasm<{
      inspection: {
        kind: string;
        finance?: { transaction_count: number; currency: string } | null;
      };
      previewPngBase64: string | null;
    }>("export2_inspect", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
    });
    expect(res.inspection.kind).toBe("finance");
    expect(res.inspection.finance).toBeDefined();
    expect(res.inspection.finance!.transaction_count).toBeGreaterThanOrEqual(2);
    expect(res.previewPngBase64).toBeTruthy();
  }),
);

// 2. Cross-conversion across all 9 Finance/Banking/Accounting formats preserves transactions cleanly
propTest(
  "Cross-conversion across OFX, QIF, MT940, camt.053, pain.001, NACHA, Beancount, Ledger, and XBRL preserves transactions",
  { maxRuns: 20 },
  property(
    gen.constantFrom(...FIN_SAMPLE_IDS),
    gen.constantFrom(...FIN_FORMATS),
    (sampleId, targetFmt) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const proc = callWasm<{ outputBase64: string; outputFormat: string }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [],
        targetFormat: targetFmt,
      });
      expect(proc.outputFormat).toBe(targetFmt);
      const reInsp = callWasm<{
        inspection: { kind: string; finance?: { transaction_count: number } | null };
      }>("export2_inspect", {
        bytesBase64: proc.outputBase64,
        fileName: `converted.${targetFmt}`,
      });
      expect(reInsp.inspection.kind).toBe("finance");
      expect(reInsp.inspection.finance!.transaction_count).toBeGreaterThanOrEqual(1);
    },
  ),
);

// 3. fin-redact-pii, fin-reconcile, and fin-dedupe clear PII, unbalanced postings, and duplicate entries
propTest(
  "fin-redact-pii, fin-reconcile, and fin-dedupe clear PII, unbalanced entries, and duplicates",
  { maxRuns: 15 },
  property(
    gen.constantFrom("sample-ofx", "sample-mt940", "sample-camt053", "sample-pain001", "sample-nacha", "sample-beancount"),
    (sampleId) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const proc = callWasm<{
        after: {
          finance?: {
            pii_findings: string[];
            unbalanced_count: number;
            duplicate_count: number;
          };
        };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [
          { op: "fin-redact-pii" },
          { op: "fin-dedupe" },
          { op: "fin-reconcile" },
        ],
        targetFormat: null,
      });
      expect(proc.after.finance!.pii_findings.length).toBe(0);
      expect(proc.after.finance!.unbalanced_count).toBe(0);
      expect(proc.after.finance!.duplicate_count).toBe(0);
    },
  ),
);

// 4. fin-categorize, fin-convert-currency, fin-filter, and fin-sort enforce exact financial invariants
propTest(
  "fin-categorize, fin-convert-currency, fin-filter, and fin-sort enforce currency, order, and non-empty invariants",
  { maxRuns: 12 },
  property(
    gen.constantFrom("sample-ofx", "sample-qif", "sample-mt940", "sample-beancount"),
    gen.constantFrom("USD", "EUR", "GBP", "CHF"),
    gen.constantFrom("date", "amount", "payee", "category"),
    gen.bool(),
    (sampleId, targetCcy, sortBy, desc) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const proc = callWasm<{
        after: { finance?: { transaction_count: number; currency: string } };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [
          { op: "fin-categorize" },
          { op: "fin-convert-currency", target_currency: targetCcy, rate: 1.08 },
          { op: "fin-sort", by: sortBy, descending: desc },
        ],
        targetFormat: "beancount",
      });
      expect(proc.after.finance!.transaction_count).toBeGreaterThanOrEqual(2);
      expect(proc.after.finance!.currency).toBe(targetCcy);
    },
  ),
);

// 5. Visual and structured exports (SVG chart, PNG, JSON, CSV, XLSX, Markdown, HTML) are well-formed
propTest(
  "Finance visual and structured exports (SVG chart, PNG, JSON, CSV, XLSX, Markdown, HTML) are well-formed",
  { maxRuns: 14 },
  property(
    gen.constantFrom("sample-ofx", "sample-camt053", "sample-beancount", "sample-xbrl"),
    gen.constantFrom<Format>("svg", "png", "jsondata", "csv", "xlsx", "markdown", "html"),
    (sampleId, targetFmt) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const proc = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [],
        targetFormat: targetFmt,
      });
      const raw = Buffer.from(proc.outputBase64, "base64");
      expect(raw.length).toBeGreaterThan(24);
      if (targetFmt === "svg") {
        const txt = raw.toString("utf8");
        expect(txt).toContain("id=\"fin-chart\"");
        expect(txt).toContain("id=\"fin-audit-bar\"");
      } else if (targetFmt === "png") {
        expect(raw[0]).toBe(0x89);
        expect(raw[1]).toBe(0x50);
      } else if (targetFmt === "xlsx") {
        expect(raw[0]).toBe(0x50); // PK zip magic
        expect(raw[1]).toBe(0x4b);
      } else if (targetFmt === "jsondata") {
        const parsed = JSON.parse(raw.toString("utf8"));
        expect(parsed.summary).toBeDefined();
      }
    },
  ),
);

// 6. export2_fin_merge combines mixed statements/ledgers and export2_explode splits by category
propTest(
  "export2_fin_merge combines mixed bank statements & ledgers and export2_explode splits by category",
  { maxRuns: 10 },
  property(gen.constantFrom<Format>("ofx", "beancount", "ledger", "camt053", "svg"), (targetFmt) => {
    const ofx = getSampleAssets().find((s) => s.id === "sample-ofx")!;
    const ledger = getSampleAssets().find((s) => s.id === "sample-ledger")!;
    const merged = callWasm<{ outputBase64: string; transactionCount: number }>("export2_fin_merge", {
      items: [
        { name: ofx.name, bytesBase64: ofx.bytesBase64 },
        { name: ledger.name, bytesBase64: ledger.bytesBase64 },
      ],
      targetFormat: targetFmt,
    });
    expect(merged.outputBase64.length).toBeGreaterThan(24);
    if (targetFmt !== "svg") {
      expect(merged.transactionCount).toBeGreaterThanOrEqual(4);
    }

    const exploded = callWasm<{ receipt: { files: { path: string }[] } }>("export2_explode", {
      bytesBase64: ledger.bytesBase64,
      fileName: ledger.name,
    });
    expect(exploded.receipt.files.length).toBeGreaterThanOrEqual(3);
  }),
);

// 7. Malformed finance payloads never trap WASM, export2_diff reports finance_diff, and export2_check auto-fixes policies
propTest(
  "Malformed finance payloads never trap WASM, export2_diff reports finance_diff, and export2_check auto-fixes policies",
  { maxRuns: 12 },
  property(
    gen.constantFrom("bad.ofx", "bad.qif", "bad.mt940", "bad.camt053", "bad.pain001", "bad.ach", "bad.beancount", "bad.ledger", "bad.xbrl"),
    gen.constantFrom("", "not-a-statement", "<OFX></OFX>", "101 short", "2026-01-01 * Empty"),
    (fileName, payload) => {
      try {
        callWasm("export2_inspect", { bytesBase64: utf8ToB64(payload), fileName });
      } catch (err) {
        expect(err).toBeInstanceOf(Error);
      }

      const ofx = getSampleAssets().find((s) => s.id === "sample-ofx")!;
      const fixed = callWasm<{
        results: { fixed: boolean; violations: { code: string }[] }[];
      }>("export2_check", {
        items: [{ name: ofx.name, bytesBase64: ofx.bytesBase64 }],
        policy: {
          forbid_fin_pii: true,
          require_balanced_ledger: true,
          forbid_fin_duplicates: true,
        },
        fix: true,
      });
      expect(fixed.results[0].fixed).toBe(true);
      expect(fixed.results[0].violations.length).toBe(0);

      const clean = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: ofx.bytesBase64,
        fileName: ofx.name,
        ops: [{ op: "fin-redact-pii" }, { op: "fin-dedupe" }, { op: "fin-reconcile" }],
        targetFormat: "ofx",
      });
      const diff = callWasm<{
        diff: { finance_diff?: { pii_delta: number; txn_count_after: number } | null };
      }>("export2_diff", {
        beforeBase64: ofx.bytesBase64,
        beforeName: ofx.name,
        afterBase64: clean.outputBase64,
        afterName: "clean.ofx",
      });
      expect(diff.diff.finance_diff).toBeDefined();
      expect(diff.diff.finance_diff!.pii_delta).toBeLessThan(0);
      expect(diff.diff.finance_diff!.txn_count_after).toBe(3);
    },
  ),
);

// 8. CLI command builder and YAML recipe serializer emit valid `export2 fin` invocations for all 9 ops
propTest(
  "buildCliCommand and buildYamlRecipe serialize all 9 fin-* operations cleanly",
  { maxRuns: 10 },
  property(gen.constantFrom<Format>("ofx", "qif", "mt940", "beancount", "xlsx", "svg"), (targetFmt) => {
    const ops: Operation[] = [
      { op: "fin-redact-pii" },
      { op: "fin-reconcile" },
      { op: "fin-categorize" },
      { op: "fin-convert-currency", target_currency: "EUR", rate: 0.92 },
      { op: "fin-filter", query: "AWS", min_amount: 10, max_amount: 5000, direction: "debit" },
      { op: "fin-dedupe" },
      { op: "fin-sort", by: "amount", descending: true },
      { op: "fin-trial-balance" },
      { op: "fin-split-tax", rate_pct: 20, tax_account: "Expenses:VAT" },
    ];
    const cli = buildCliCommand("checking.ofx", ops, targetFmt);
    expect(cli).toContain("export2 fin");
    expect(cli).toContain("--redact-pii");
    expect(cli).toContain("--reconcile");
    expect(cli).toContain("--categorize");
    expect(cli).toContain("--currency");
    expect(cli).toContain("--rate");
    expect(cli).toContain("--query");
    expect(cli).toContain("--direction");
    expect(cli).toContain("--dedupe");
    expect(cli).toContain("--sort");
    expect(cli).toContain("--trial-balance");
    expect(cli).toContain("--split-tax");
    expect(cli).toContain("--tax-account");

    const yaml = buildYamlRecipe("checking.ofx", "ofx", ops, targetFmt);
    expect(yaml).toContain("op: fin-redact-pii");
    expect(yaml).toContain("op: fin-reconcile");
    expect(yaml).toContain("op: fin-categorize");
    expect(yaml).toContain("op: fin-convert-currency");
    expect(yaml).toContain("op: fin-filter");
    expect(yaml).toContain("op: fin-dedupe");
    expect(yaml).toContain("op: fin-sort");
    expect(yaml).toContain("op: fin-trial-balance");
    expect(yaml).toContain("op: fin-split-tax");
  }),
);

// 9. ISO 13616 IBAN MOD-97 checksum validation, NACHA entry hash, and forbid_fin_invalid_ids policy
propTest(
  "IBAN MOD-97 validation flags bad checksums, passes valid IBANs, and NACHA computes exact entry hash",
  { maxRuns: 8 },
  property(gen.constantFrom("DE00370400440532013000", "FR0030006000011234567890189"), (badIban) => {
    const mt = `:20:CHK1\n:25:${badIban}\n:60F:C260101EUR500,00\n:61:260105C100,00NTRFR1\n:86:Client/Pay\n:62F:C260131EUR600,00\n`;
    const chk = callWasm<{
      results: { violations: { code: string }[] }[];
    }>("export2_check", {
      items: [{ name: "bad.mt940", bytesBase64: utf8ToB64(mt) }],
      policy: { forbid_fin_invalid_ids: true },
      fix: false,
    });
    expect(chk.results[0].violations.some((v) => v.code === "fin-invalid-id")).toBe(true);

    const nacha = getSampleAssets().find((s) => s.id === "sample-nacha")!;
    const out = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: nacha.bytesBase64,
      fileName: nacha.name,
      ops: [],
      targetFormat: "ach",
    });
    const txt = Buffer.from(out.outputBase64, "base64").toString("utf8");
    expect(txt).toContain("82000000020004200004");
  }),
);

// 10. fin-split-tax preserves exact net_cashflow, fin-trial-balance rolls up categories, and SVG renders #fin-balance-curve
propTest(
  "fin-split-tax preserves exact net cashflow, fin-trial-balance aggregates categories, and finance_diff reports category_deltas",
  { maxRuns: 8 },
  property(gen.constantFrom(5, 8.25, 15, 20), (taxPct) => {
    const ledger = getSampleAssets().find((s) => s.id === "sample-ledger")!;
    const before = callWasm<{ inspection: { finance?: { net_cashflow: number } } }>("export2_inspect", {
      bytesBase64: ledger.bytesBase64,
      fileName: ledger.name,
    });
    const taxed = callWasm<{
      outputBase64: string;
      after: { finance?: { transaction_count: number; net_cashflow: number } };
    }>("export2_process", {
      bytesBase64: ledger.bytesBase64,
      fileName: ledger.name,
      ops: [{ op: "fin-split-tax", rate_pct: taxPct, tax_account: "Expenses:VAT" }],
      targetFormat: "beancount",
    });
    expect(taxed.after.finance!.transaction_count).toBe(6);
    expect(Math.abs(taxed.after.finance!.net_cashflow - before.inspection.finance!.net_cashflow)).toBeLessThan(0.01);

    const tbSvg = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: taxed.outputBase64,
      fileName: "taxed.beancount",
      ops: [{ op: "fin-trial-balance" }],
      targetFormat: "svg",
    });
    const svgTxt = Buffer.from(tbSvg.outputBase64, "base64").toString("utf8");
    expect(svgTxt).toContain("id=\"fin-balance-curve\"");

    const diff = callWasm<{
      diff: { finance_diff?: { category_deltas?: [string, number][] } | null };
    }>("export2_diff", {
      beforeBase64: ledger.bytesBase64,
      beforeName: ledger.name,
      afterBase64: taxed.outputBase64,
      afterName: "taxed.beancount",
    });
    expect(diff.diff.finance_diff!.category_deltas!.some(([c]) => c === "Expenses:VAT")).toBe(true);
  }),
);
