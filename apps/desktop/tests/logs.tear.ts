import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { getSampleAssets } from "../src/samples";
import type { Format, LogInfo, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const LOG_TARGETS: Format[] = [
  "syslog",
  "cef",
  "leef",
  "clf",
  "logfmt",
  "otlp",
  "ctrace",
  "folded",
  "prom",
];

class LogsHost {
  format: Format = "logfmt";
  bytesBase64: string;
  entryCount = 4;
  piiFindings = 0;

  constructor() {
    this.bytesBase64 = "";
    this.resetLogs();
  }

  resetLogs(): { format: Format; entryCount: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-logfmt")!;
    const insp = callWasm<{ inspection: { log?: LogInfo | null } }>("export2_inspect", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
    });
    this.format = "logfmt";
    this.bytesBase64 = sample.bytesBase64;
    this.entryCount = insp.inspection.log?.entry_count ?? 0;
    this.piiFindings = insp.inspection.log?.pii_findings ?? 0;
    return { format: this.format, entryCount: this.entryCount };
  }

  convert(target: Format): { format: Format; entryCount: number; hasPreview: boolean } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { log?: LogInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `stream.${this.format}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.entryCount = res.after.log?.entry_count ?? 0;
    this.piiFindings = res.after.log?.pii_findings ?? 0;
    return {
      format: res.outputFormat,
      entryCount: this.entryCount,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  sanitizePii(): { entryCount: number; piiFindings: number } {
    const ops: Operation[] = [
      { op: "log-redact-pii", redact_emails: true, redact_tokens: true, redact_ips: true },
      { op: "log-dedupe" },
    ];
    const res = callWasm<{
      outputBase64: string;
      after: { log?: LogInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `stream.${this.format}`,
      ops,
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.entryCount = res.after.log?.entry_count ?? 0;
    this.piiFindings = res.after.log?.pii_findings ?? 0;
    return {
      entryCount: this.entryCount,
      piiFindings: this.piiFindings,
    };
  }

  renderTimeline(): { hasTimeline: boolean } {
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `stream.${this.format}`,
      ops: [],
      targetFormat: "svg",
    });
    const svg = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return {
      hasTimeline:
        svg.includes('id="log-timeline"') &&
        svg.includes('id="log-metrics-badge"') &&
        svg.includes('id="log-privacy-bar"'),
    };
  }

  mergeStreams(): { entryCount: number; hasPreview: boolean } {
    const other = getSampleAssets().find((s) => s.id === "sample-syslog")!;
    const merged = callWasm<{
      entryCount: number;
      previewPngBase64?: string | null;
    }>("export2_log_merge", {
      items: [
        { name: `left.${this.format}`, bytesBase64: this.bytesBase64 },
        { name: other.name, bytesBase64: other.bytesBase64 },
      ],
      targetFormat: "logfmt",
    });
    return {
      entryCount: merged.entryCount,
      hasPreview: Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32),
    };
  }

  explodeStream(): { fileCount: number } {
    const exp = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: this.bytesBase64,
      fileName: `stream.${this.format}`,
    });
    return { fileCount: exp.receipt.file_count };
  }

  anonymizeSubnets(bits: number): { entryCount: number } {
    const res = callWasm<{
      outputBase64: string;
      after: { log?: LogInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `stream.${this.format}`,
      ops: [{ op: "log-anonymize-ip", ipv4_prefix_bits: bits }],
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.entryCount = res.after.log?.entry_count ?? 0;
    this.piiFindings = res.after.log?.pii_findings ?? 0;
    return { entryCount: this.entryCount };
  }

  correlateAndCluster(): { entryCount: number } {
    const res = callWasm<{
      outputBase64: string;
      after: { log?: LogInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `stream.${this.format}`,
      ops: [
        { op: "log-correlate-trace", trace_id: null },
        { op: "log-cluster-patterns", min_count: 1 },
      ],
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.entryCount = res.after.log?.entry_count ?? 0;
    this.piiFindings = res.after.log?.pii_findings ?? 0;
    return { entryCount: this.entryCount };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "sanitize" }
  | { op: "anonymize"; bits: number }
  | { op: "cluster" }
  | { op: "timeline" }
  | { op: "merge" }
  | { op: "explode" };

const sut = host({
  open: () => new LogsHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.resetLogs();
      case "convert":
        return app.convert(a.target);
      case "sanitize":
        return app.sanitizePii();
      case "anonymize":
        return app.anonymizeSubnets(a.bits);
      case "cluster":
        return app.correlateAndCluster();
      case "timeline":
        return app.renderTimeline();
      case "merge":
        return app.mergeStreams();
      case "explode":
        return app.explodeStream();
    }
  },
  observe: (app) => ({
    format: app.format,
    entryCount: app.entryCount,
    piiFindings: app.piiFindings,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-logs-telemetry-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "sanitize" }, 2),
      choice<Act>({ op: "anonymize", bits: 24 }, 1),
      choice<Act>({ op: "anonymize", bits: 16 }, 1),
      choice<Act>({ op: "cluster" }, 1),
      choice<Act>({ op: "timeline" }, 1),
      choice<Act>({ op: "merge" }, 1),
      choice<Act>({ op: "explode" }, 1),
    ];
    for (const fmt of LOG_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; entryCount: number; hasPreview: boolean };
      assert(
        r.format === sent.action.target,
        "log-format-preserved",
        `got ${r.format} expected ${sent.action.target}`,
      );
      assert(r.entryCount >= 1, "log-nonempty-after-convert", `0 entries for ${r.format}`);
      assert(r.hasPreview, "log-timeline-preview", `missing preview PNG for ${r.format}`);
    } else if (sent.action.op === "sanitize") {
      const r = reply as { entryCount: number; piiFindings: number };
      assert(r.entryCount >= 1, "log-nonempty-after-sanitize", "0 entries after sanitize");
      assert(r.piiFindings === 0, "log-zero-pii-after-sanitize", `piiFindings=${r.piiFindings}`);
    } else if (sent.action.op === "anonymize" || sent.action.op === "cluster") {
      const r = reply as { entryCount: number };
      assert(r.entryCount >= 1, "log-nonempty-after-polish-op", "0 entries after polish op");
    } else if (sent.action.op === "timeline") {
      const r = reply as { hasTimeline: boolean };
      assert(
        r.hasTimeline,
        "log-svg-timeline",
        "missing log-timeline / log-metrics-badge / log-privacy-bar SVG IDs",
      );
    } else if (sent.action.op === "merge") {
      const r = reply as { entryCount: number; hasPreview: boolean };
      assert(r.entryCount >= 4, "log-merge-entries", `got ${r.entryCount} entries`);
      assert(r.hasPreview, "log-merge-preview", "missing merge preview PNG");
    } else if (sent.action.op === "explode") {
      const r = reply as { fileCount: number };
      assert(r.fileCount >= 2, "log-explode-files", `got ${r.fileCount} files`);
    }
  },
  check(w) {
    assert(
      w.snapshots.sut.entryCount >= 1,
      "log-live-entries",
      `expected >= 1 entry in ${w.snapshots.sut.format}`,
    );
    w.collect(w.snapshots.sut.format, "log-format");
  },
});
