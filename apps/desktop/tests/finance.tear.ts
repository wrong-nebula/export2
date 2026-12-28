import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { getSampleAssets } from "../src/samples";
import type { FinanceInfo, Format, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const FIN_TARGETS: Format[] = [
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

class FinanceHost {
  format: Format = "ofx";
  bytesBase64 = "";
  txnCount = 4;

  constructor() {
    this.resetFinance();
  }

  resetFinance(): { format: Format; txnCount: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-ofx")!;
    const insp = callWasm<{ inspection: { finance?: FinanceInfo | null } }>("export2_inspect", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
    });
    this.format = "ofx";
    this.bytesBase64 = sample.bytesBase64;
    this.txnCount = insp.inspection.finance?.transaction_count ?? 0;
    return { format: this.format, txnCount: this.txnCount };
  }

  convert(target: Format): { format: Format; txnCount: number; hasPreview: boolean } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { finance?: FinanceInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `books.${this.format}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.txnCount = res.after.finance?.transaction_count ?? 0;
    return {
      format: res.outputFormat,
      txnCount: this.txnCount,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  reconcileAndRedact(): {
    txnCount: number;
    pii: number;
    unbalanced: number;
    dupes: number;
  } {
    const ops: Operation[] = [
      { op: "fin-redact-pii" },
      { op: "fin-dedupe" },
      { op: "fin-reconcile" },
      { op: "fin-categorize" },
    ];
    const res = callWasm<{
      outputBase64: string;
      after: { finance?: FinanceInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `books.${this.format}`,
      ops,
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.txnCount = res.after.finance?.transaction_count ?? 0;
    return {
      txnCount: this.txnCount,
      pii: res.after.finance?.pii_findings.length ?? -1,
      unbalanced: res.after.finance?.unbalanced_count ?? -1,
      dupes: res.after.finance?.duplicate_count ?? -1,
    };
  }

  renderChart(): { hasChart: boolean } {
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `books.${this.format}`,
      ops: [],
      targetFormat: "svg",
    });
    const svg = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return {
      hasChart:
        svg.includes("id=\"fin-chart\"") &&
        svg.includes("id=\"fin-balance-curve\"") &&
        svg.includes("id=\"fin-audit-bar\""),
    };
  }

  trialBalance(): { txnCount: number } {
    const res = callWasm<{
      after: { finance?: FinanceInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `books.${this.format}`,
      ops: [{ op: "fin-trial-balance" }],
      targetFormat: "beancount",
    });
    return { txnCount: res.after.finance?.transaction_count ?? 0 };
  }

  splitTax(): { txnCount: number } {
    const res = callWasm<{
      after: { finance?: FinanceInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `books.${this.format}`,
      ops: [{ op: "fin-split-tax", rate_pct: 20, tax_account: "Expenses:VAT" }],
      targetFormat: "beancount",
    });
    return { txnCount: res.after.finance?.transaction_count ?? 0 };
  }

  mergeStatements(): { txnCount: number; hasPreview: boolean } {
    const qif = getSampleAssets().find((s) => s.id === "sample-qif")!;
    const merged = callWasm<{
      transactionCount: number;
      previewPngBase64: string | null;
    }>("export2_fin_merge", {
      items: [
        { name: `books.${this.format}`, bytesBase64: this.bytesBase64 },
        { name: qif.name, bytesBase64: qif.bytesBase64 },
      ],
      targetFormat: "beancount",
    });
    return {
      txnCount: merged.transactionCount,
      hasPreview: Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32),
    };
  }

  explodeByCategory(): { fileCount: number } {
    const exp = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: this.bytesBase64,
      fileName: `books.${this.format}`,
    });
    return { fileCount: exp.receipt.file_count };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "reconcile" }
  | { op: "trialBalance" }
  | { op: "splitTax" }
  | { op: "chart" }
  | { op: "merge" }
  | { op: "explode" };

const sut = host({
  open: () => new FinanceHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.resetFinance();
      case "convert":
        return app.convert(a.target);
      case "reconcile":
        return app.reconcileAndRedact();
      case "trialBalance":
        return app.trialBalance();
      case "splitTax":
        return app.splitTax();
      case "chart":
        return app.renderChart();
      case "merge":
        return app.mergeStatements();
      case "explode":
        return app.explodeByCategory();
    }
  },
  observe: (app) => ({
    format: app.format,
    txnCount: app.txnCount,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-finance-accounting-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "reconcile" }, 2),
      choice<Act>({ op: "trialBalance" }, 1),
      choice<Act>({ op: "splitTax" }, 1),
      choice<Act>({ op: "chart" }, 1),
      choice<Act>({ op: "merge" }, 1),
      choice<Act>({ op: "explode" }, 1),
    ];
    for (const fmt of FIN_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; txnCount: number; hasPreview: boolean };
      assert(r.format === sent.action.target, "fin-format-preserved", `got ${r.format}`);
      assert(r.txnCount >= 1, "fin-nonempty-after-convert", `0 txns for ${r.format}`);
      assert(r.hasPreview, "fin-preview-png", `missing preview for ${r.format}`);
    } else if (sent.action.op === "reconcile") {
      const r = reply as { txnCount: number; pii: number; unbalanced: number; dupes: number };
      assert(r.txnCount >= 1, "fin-nonempty-after-reconcile", "0 txns after reconcile");
      assert(r.pii === 0, "fin-zero-pii", `left ${r.pii} PII findings`);
      assert(r.unbalanced === 0, "fin-zero-unbalanced", `left ${r.unbalanced} unbalanced`);
      assert(r.dupes === 0, "fin-zero-dupes", `left ${r.dupes} duplicates`);
    } else if (sent.action.op === "trialBalance") {
      const r = reply as { txnCount: number };
      assert(r.txnCount >= 1, "fin-trial-balance-nonempty", "0 rollup entries");
    } else if (sent.action.op === "splitTax") {
      const r = reply as { txnCount: number };
      assert(r.txnCount >= 1, "fin-split-tax-nonempty", "0 entries after split-tax");
    } else if (sent.action.op === "chart") {
      const r = reply as { hasChart: boolean };
      assert(r.hasChart, "fin-svg-chart", "missing fin-chart SVG IDs");
    } else if (sent.action.op === "merge") {
      const r = reply as { txnCount: number; hasPreview: boolean };
      assert(r.txnCount >= 3, "fin-merge-txns", `got ${r.txnCount}`);
      assert(r.hasPreview, "fin-merge-preview", "missing merge preview");
    } else if (sent.action.op === "explode") {
      const r = reply as { fileCount: number };
      assert(r.fileCount >= 2, "fin-explode-files", `got ${r.fileCount}`);
    }
  },
  check(w) {
    assert(w.snapshots.sut.txnCount >= 1, "fin-live-txns", "expected >= 1 txn");
    w.collect(w.snapshots.sut.format, "fin-format");
  },
});
