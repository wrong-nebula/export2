import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import type { DataInfo, Format, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const DATA_TARGETS: Format[] = [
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

function extFor(fmt: Format): string {
  if (fmt === "jsondata") return "json";
  if (fmt === "xmldata") return "xml";
  return fmt;
}

class DataHost {
  format: Format = "csv";
  bytesBase64: string;
  rows = 4;
  cols = 4;
  piiCount = 1;

  constructor() {
    this.bytesBase64 = this.seedCsv();
  }

  private seedCsv(): string {
    return utf8ToB64(
      "id,name,email,revenue\n" +
        "1,Alice,alice@acme.io,4200\n" +
        "2,Bob,bob@beta.dev,1800\n" +
        "2,Bob,bob@beta.dev,1800\n" +
        "3,Cara,cara@gamma.org,9100\n",
    );
  }

  reset(): { format: Format; rows: number; cols: number } {
    this.format = "csv";
    this.bytesBase64 = this.seedCsv();
    this.rows = 4;
    this.cols = 4;
    this.piiCount = 1;
    return { format: this.format, rows: this.rows, cols: this.cols };
  }

  convert(target: Format): { format: Format; rows: number; cols: number; hasPreview: boolean } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { data?: DataInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `table.${extFor(this.format)}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.rows = res.after.data?.row_count ?? 0;
    this.cols = res.after.data?.column_count ?? 0;
    this.piiCount = res.after.data?.pii_columns.length ?? 0;
    return {
      format: this.format,
      rows: this.rows,
      cols: this.cols,
      hasPreview: (res.previewPngBase64?.length ?? 0) > 80,
    };
  }

  maskAndDedupe(): { rows: number; piiCols: number } {
    const res = callWasm<{
      outputBase64: string;
      after: { data?: DataInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `table.${extFor(this.format)}`,
      ops: [
        { op: "data-dedupe", columns: null },
        { op: "data-mask-pii", columns: null },
      ] satisfies Operation[],
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.rows = res.after.data?.row_count ?? 0;
    this.cols = res.after.data?.column_count ?? 0;
    this.piiCount = res.after.data?.pii_columns.length ?? 0;
    return { rows: this.rows, piiCols: this.piiCount };
  }

  sortAndLimit(): { rows: number } {
    const res = callWasm<{
      outputBase64: string;
      after: { data?: DataInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `table.${extFor(this.format)}`,
      ops: [
        { op: "data-sort", column: "revenue", descending: true },
        { op: "data-limit", offset: 0, limit: 2 },
      ] satisfies Operation[],
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.rows = res.after.data?.row_count ?? 0;
    this.cols = res.after.data?.column_count ?? 0;
    return { rows: this.rows };
  }

  mergeXlsx(): { sheetCount: number; hasPreview: boolean } {
    const eventsJsonl = utf8ToB64(
      '{"event_id":"evt-1","user_ip":"192.0.2.10","description":"Export run"}\n' +
        '{"event_id":"evt-2","user_ip":"198.51.100.4","description":"Audit pass"}\n',
    );
    const res = callWasm<{
      outputBase64: string;
      previewPngBase64?: string | null;
      sheetNames: string[];
      rowCount: number;
      columnCount: number;
    }>("export2_data_merge", {
      items: [
        { name: `table.${extFor(this.format)}`, bytesBase64: this.bytesBase64 },
        { name: "events-feed.jsonl", bytesBase64: eventsJsonl },
      ],
    });
    this.format = "xlsx";
    this.bytesBase64 = res.outputBase64;
    this.rows = res.rowCount;
    this.cols = res.columnCount;
    return {
      sheetCount: res.sheetNames.length,
      hasPreview: (res.previewPngBase64?.length ?? 0) > 80,
    };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "mask-dedupe" }
  | { op: "sort-limit" }
  | { op: "merge-xlsx" };

const sut = host({
  open: () => new DataHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.reset();
      case "convert":
        return app.convert(a.target);
      case "mask-dedupe":
        return app.maskAndDedupe();
      case "sort-limit":
        return app.sortAndLimit();
      case "merge-xlsx":
        return app.mergeXlsx();
    }
  },
  observe: (app) => ({
    format: app.format,
    rows: app.rows,
    cols: app.cols,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-data-spreadsheets-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 2),
      choice<Act>({ op: "mask-dedupe" }, 2),
      choice<Act>({ op: "sort-limit" }, 2),
      choice<Act>({ op: "merge-xlsx" }, 1),
    ];
    for (const fmt of DATA_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; rows: number; cols: number; hasPreview: boolean };
      assert(r.format === sent.action.target, "data-format-preserved", `got ${r.format} expected ${sent.action.target}`);
      assert(r.rows >= 1, "data-rows-positive", `got ${r.rows} rows`);
      assert(r.cols === 4, "data-cols-preserved", `got ${r.cols} cols`);
      assert(r.hasPreview, "data-preview-generated", `missing previewPngBase64 for ${r.format}`);
    }
    if (sent.action.op === "mask-dedupe") {
      const r = reply as { rows: number; piiCols: number };
      assert(r.rows >= 1 && r.rows <= 3, "data-dedupe-bounds", `got ${r.rows} rows`);
      assert(r.piiCols === 0, "data-pii-cleared", `expected 0 PII cols, got ${r.piiCols}`);
    }
    if (sent.action.op === "sort-limit") {
      const r = reply as { rows: number };
      assert(r.rows >= 1 && r.rows <= 2, "data-limit-bounds", `got ${r.rows} rows`);
    }
    if (sent.action.op === "merge-xlsx") {
      const r = reply as { sheetCount: number; hasPreview: boolean };
      assert(r.sheetCount >= 2, "data-merge-sheets", `expected >= 2 sheets, got ${r.sheetCount}`);
      assert(r.hasPreview, "data-merge-preview", "missing previewPngBase64 for merged xlsx");
    }
  },
  check(w) {
    w.collect(w.snapshots.sut.format, "data-format");
  },
});
