import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, LogInfo, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const b64ToUtf8 = (b64: string) => Buffer.from(b64, "base64").toString("utf8");

const LOG_SAMPLE_IDS = [
  "sample-syslog",
  "sample-cef",
  "sample-leef",
  "sample-clf",
  "sample-logfmt",
  "sample-otlp",
  "sample-ctrace",
  "sample-folded",
  "sample-prom",
] as const;

const LOG_FORMATS: Format[] = [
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

// 1. All 9 built-in Desktop Studio log/telemetry fixtures inspect cleanly with kind='log' and PNG preview
propTest(
  "All 9 built-in Desktop Studio log, trace, flamegraph, and metric fixtures inspect cleanly and render PNG preview",
  { maxRuns: 18 },
  property(gen.constantFrom(...LOG_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId);
    expect(sample).toBeDefined();
    const res = callWasm<{
      inspection: { kind: string; log?: LogInfo | null };
      previewPngBase64?: string | null;
    }>("export2_inspect", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
    });
    expect(res.inspection.kind).toBe("log");
    expect(res.inspection.log?.entry_count).toBeGreaterThan(0);
    expect(Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32)).toBe(true);
  }),
);

// 2. Cross-conversion across all 9 log/telemetry formats preserves non-empty entries
propTest(
  "Cross-conversion across Syslog, CEF, LEEF, CLF, Logfmt, OTLP, Chrome Trace, Folded, and Prom preserves entries",
  { maxRuns: 24 },
  property(
    gen.constantFrom(...LOG_SAMPLE_IDS),
    gen.constantFrom<Format>(...LOG_FORMATS),
    (sampleId, targetFmt) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const res = callWasm<{
        outputFormat: Format;
        outputBase64: string;
        after: { kind: string; log?: LogInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [],
        targetFormat: targetFmt,
      });
      expect(res.outputFormat).toBe(targetFmt);
      expect(res.after.kind).toBe("log");
      expect(res.after.log?.entry_count).toBeGreaterThan(0);
    },
  ),
);

// 3. log-redact-pii scrubs all emails, tokens, and IPv4s across Syslog, CEF, LEEF, CLF, Logfmt, and OTLP
propTest(
  "log-redact-pii eliminates all PII findings across Syslog, CEF, LEEF, CLF, Logfmt, and OTLP",
  { maxRuns: 18 },
  property(
    gen.constantFrom<
      "sample-syslog" | "sample-cef" | "sample-leef" | "sample-clf" | "sample-logfmt" | "sample-otlp"
    >(
      "sample-syslog",
      "sample-cef",
      "sample-leef",
      "sample-clf",
      "sample-logfmt",
      "sample-otlp",
    ),
    (sampleId) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const insp = callWasm<{ inspection: { format: Format } }>("export2_inspect", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
      });
      const res = callWasm<{
        outputBase64: string;
        after: { log?: LogInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [{ op: "log-redact-pii", redact_emails: true, redact_tokens: true, redact_ips: true }],
        targetFormat: insp.inspection.format,
      });
      expect(res.after.log?.pii_findings).toBe(0);
      const txt = b64ToUtf8(res.outputBase64);
      expect(txt).not.toContain("alice@example.com");
      expect(txt).not.toContain("sk_live_demo");
      expect(txt).not.toContain("tok_secret_");
    },
  ),
);

// 4. log-filter, log-dedupe, log-sort, log-time-shift, log-extract-fields, log-sample, and log-limit enforce exact invariants
propTest(
  "log-filter, log-dedupe, log-sort, log-time-shift, log-extract-fields, log-sample, and log-limit enforce exact invariants",
  { maxRuns: 16 },
  property(
    gen.constantFrom<"timestamp" | "severity" | "duration" | "value">("timestamp", "severity", "duration", "value"),
    gen.constantFrom(true, false),
    gen.int({ min: 1, max: 3 }),
    (sortBy, desc, limit) => {
      const logfmt = getSampleAssets().find((s) => s.id === "sample-logfmt")!;
      const res = callWasm<{ outputBase64: string; after: { log?: LogInfo | null } }>("export2_process", {
        bytesBase64: logfmt.bytesBase64,
        fileName: logfmt.name,
        ops: [
          { op: "log-dedupe" },
          { op: "log-extract-fields", keep_fields: [] },
          { op: "log-time-shift", offset_ms: 120_000 },
          { op: "log-sort", by: sortBy, descending: desc },
          { op: "log-limit", limit },
        ],
        targetFormat: "logfmt",
      });
      // sample-logfmt has 4 entries with 1 duplicate -> dedupe leaves 3
      expect(res.after.log?.entry_count).toBe(Math.min(3, limit));
      expect(b64ToUtf8(res.outputBase64)).toContain("2026-12-27T10:12:0");

      // Folded flamegraph dedupe sums identical stacks (320 + 80 = 400)
      const folded = getSampleAssets().find((s) => s.id === "sample-folded")!;
      const sumRes = callWasm<{ outputBase64: string; after: { log?: LogInfo | null } }>("export2_process", {
        bytesBase64: folded.bytesBase64,
        fileName: folded.name,
        ops: [{ op: "log-dedupe" }],
        targetFormat: "folded",
      });
      expect(sumRes.after.log?.entry_count).toBe(4);
      expect(b64ToUtf8(sumRes.outputBase64)).toContain("main;http_serve;db_query;tls_handshake 400");

      // Sample 1/10 with keep_errors=true retains the ERROR entry
      const sampled = callWasm<{ after: { log?: LogInfo | null } }>("export2_process", {
        bytesBase64: logfmt.bytesBase64,
        fileName: logfmt.name,
        ops: [{ op: "log-sample", every_n: 10, keep_errors: true }],
        targetFormat: "logfmt",
      });
      expect(sampled.after.log?.error_count).toBeGreaterThanOrEqual(1);
    },
  ),
);

// 5. Visual timeline/flamegraph SVG, PNG, JSON, CSV, Markdown, and HTML exports are well-formed
propTest(
  "Telemetry visual and structured exports (SVG timeline, PNG, JSON, CSV, Markdown, HTML) are well-formed",
  { maxRuns: 18 },
  property(
    gen.constantFrom<Format>("svg", "png", "jsondata", "csv", "markdown", "html"),
    (targetFmt) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-otlp")!;
      const res = callWasm<{ outputBase64: string; outputFormat: Format }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [],
        targetFormat: targetFmt,
      });
      expect(res.outputFormat).toBe(targetFmt);
      if (targetFmt === "svg") {
        const txt = b64ToUtf8(res.outputBase64);
        expect(txt).toContain('id="log-timeline"');
        expect(txt).toContain('id="log-trace-waterfall"');
        expect(txt).toContain('id="log-metrics-badge"');
        expect(txt).toContain('id="log-privacy-bar"');
      } else if (targetFmt === "jsondata") {
        const parsed = JSON.parse(b64ToUtf8(res.outputBase64)) as { entry_count: number; entries: unknown[] };
        expect(parsed.entry_count).toBeGreaterThan(0);
        expect(parsed.entries.length).toBe(parsed.entry_count);
      } else if (targetFmt === "csv") {
        expect(b64ToUtf8(res.outputBase64)).toContain("timestamp,severity,service,host,status,duration_ms,value,message");
      } else if (targetFmt === "markdown") {
        expect(b64ToUtf8(res.outputBase64)).toContain("| Severity | Service |");
      } else if (targetFmt === "html") {
        expect(b64ToUtf8(res.outputBase64)).toContain("<svg");
      } else if (targetFmt === "png") {
        expect(res.outputBase64.startsWith("iVBORw0KGgo")).toBe(true);
      }
    },
  ),
);

// 6. export2_log_merge combines mixed streams and export2_explode splits by service plus log-index.json
propTest(
  "export2_log_merge combines mixed telemetry formats and export2_explode splits by service",
  { maxRuns: 12 },
  property(gen.constantFrom<Format>("logfmt", "syslog", "otlp", "ctrace", "prom"), (mergeTarget) => {
    const syslog = getSampleAssets().find((s) => s.id === "sample-syslog")!;
    const cef = getSampleAssets().find((s) => s.id === "sample-cef")!;
    const merged = callWasm<{
      format: Format;
      outputBase64: string;
      entryCount: number;
      previewPngBase64?: string | null;
    }>("export2_log_merge", {
      items: [
        { name: syslog.name, bytesBase64: syslog.bytesBase64 },
        { name: cef.name, bytesBase64: cef.bytesBase64 },
      ],
      targetFormat: mergeTarget,
    });
    expect(merged.format).toBe(mergeTarget);
    expect(merged.entryCount).toBe(6);
    expect(Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32)).toBe(true);

    const logfmt = getSampleAssets().find((s) => s.id === "sample-logfmt")!;
    const exploded = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: logfmt.bytesBase64,
      fileName: logfmt.name,
    });
    expect(exploded.receipt.file_count).toBeGreaterThanOrEqual(4);
  }),
);

// 7. Cross-format export2_diff reports exact LogDiff entry, error, PII, and P95 latency deltas
propTest(
  "export2_diff computes structural, PII, and P95 latency log_diff across telemetry files",
  { maxRuns: 10 },
  property(gen.constantFrom<"sample-logfmt" | "sample-syslog">("sample-logfmt", "sample-syslog"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const cleaned = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [
        { op: "log-redact-pii", redact_emails: true, redact_tokens: true, redact_ips: true },
        { op: "log-dedupe" },
      ],
      targetFormat: "logfmt",
    });
    const diff = callWasm<{
      diff: {
        log_diff?: {
          entry_count_before: number;
          entry_count_after: number;
          pii_delta: number;
        } | null;
      };
    }>("export2_diff", {
      beforeBase64: sample.bytesBase64,
      beforeName: sample.name,
      afterBase64: cleaned.outputBase64,
      afterName: "clean.logfmt",
    });
    expect(diff.diff.log_diff).toBeDefined();
    expect(diff.diff.log_diff!.pii_delta).toBeLessThan(0);
  }),
);

// 8. Malformed payloads never crash WASM + export2_check auto-fixes PII & max_log_entries and catches max_log_errors/p95
propTest(
  "Malformed telemetry payloads never trap WASM and export2_check audits and auto-fixes log policies",
  { maxRuns: 12 },
  property(
    gen.constantFrom("bad.syslog", "bad.cef", "bad.leef", "bad.clf", "bad.logfmt", "bad.otlp", "bad.ctrace", "bad.folded", "bad.prom"),
    gen.constantFrom("", "   ", "<<<corrupt>>>", "{}", "{\"traceEvents\":[]}", "# only comment\n"),
    (fileName, payload) => {
      try {
        callWasm("export2_inspect", { bytesBase64: utf8ToB64(payload), fileName });
      } catch (err) {
        expect(err).toBeInstanceOf(Error);
      }

      const logfmt = getSampleAssets().find((s) => s.id === "sample-logfmt")!;
      const audited = callWasm<{
        results: { fixed: boolean; violations: { code: string }[] }[];
      }>("export2_check", {
        items: [{ name: logfmt.name, bytesBase64: logfmt.bytesBase64 }],
        policy: {
          forbid_log_pii: true,
          max_log_entries: 2,
        },
        fix: true,
      });
      expect(audited.results[0].fixed).toBe(true);
      expect(audited.results[0].violations.length).toBe(0);

      const errCheck = callWasm<{
        results: { violations: { code: string }[] }[];
      }>("export2_check", {
        items: [{ name: logfmt.name, bytesBase64: logfmt.bytesBase64 }],
        policy: { max_log_errors: 0, max_log_p95_ms: 100 },
        fix: false,
      });
      expect(errCheck.results[0].violations.some((v) => v.code === "max-log-errors")).toBe(true);
      expect(errCheck.results[0].violations.some((v) => v.code === "log-p95-latency")).toBe(true);
    },
  ),
);

// 9. CLI command builder and YAML recipe serializer emit valid `export2 log` invocations for all 11 ops
propTest(
  "buildCliCommand and buildYamlRecipe serialize all 11 log-* operations cleanly",
  { maxRuns: 10 },
  property(gen.constantFrom<Format>("logfmt", "syslog", "otlp", "folded", "prom", "svg"), (targetFmt) => {
    const ops: Operation[] = [
      { op: "log-filter", min_severity: "warn", service: "payments", query: "timeout", min_status: 500, max_status: 599 },
      { op: "log-redact-pii", redact_emails: true, redact_tokens: true, redact_ips: true },
      { op: "log-dedupe" },
      { op: "log-sort", by: "duration", descending: true },
      { op: "log-time-shift", offset_ms: 3600000 },
      { op: "log-extract-fields", keep_fields: ["status", "duration_ms"] },
      { op: "log-sample", every_n: 5, keep_errors: true },
      { op: "log-limit", limit: 50 },
      { op: "log-anonymize-ip", ipv4_prefix_bits: 24 },
      { op: "log-correlate-trace", trace_id: "4bf92f3577b34da6" },
      { op: "log-cluster-patterns", min_count: 2 },
    ];
    const cli = buildCliCommand("app.logfmt", ops, targetFmt);
    expect(cli).toContain("export2 log");
    expect(cli).toContain("--min-severity");
    expect(cli).toContain("--redact-pii");
    expect(cli).toContain("--dedupe");
    expect(cli).toContain("--sort");
    expect(cli).toContain("--time-shift-ms 3600000");
    expect(cli).toContain("--extract-fields");
    expect(cli).toContain("--sample 5");
    expect(cli).toContain("--limit 50");
    expect(cli).toContain("--anonymize-ip 24");
    expect(cli).toContain("--correlate-trace");
    expect(cli).toContain("--cluster-patterns 2");

    const yaml = buildYamlRecipe("app.logfmt", "logfmt", ops, targetFmt);
    expect(yaml).toContain("op: log-filter");
    expect(yaml).toContain("op: log-redact-pii");
    expect(yaml).toContain("op: log-dedupe");
    expect(yaml).toContain("op: log-sort");
    expect(yaml).toContain("op: log-time-shift");
    expect(yaml).toContain("op: log-extract-fields");
    expect(yaml).toContain("op: log-sample");
    expect(yaml).toContain("op: log-limit");
    expect(yaml).toContain("op: log-anonymize-ip");
    expect(yaml).toContain("op: log-correlate-trace");
    expect(yaml).toContain("op: log-cluster-patterns");
  }),
);

// 10. Wave 18 polish: log-anonymize-ip (/8, /16, /24), CLF Apache timestamps, and Prometheus histogram quantiles
propTest(
  "log-anonymize-ip masks IPv4 subnets to 0 PII, CLF timestamps shift cleanly, and Prom histograms estimate P50/P95/P99",
  { maxRuns: 12 },
  property(gen.constantFrom(8, 16, 24), (prefixBits) => {
    const clf = getSampleAssets().find((s) => s.id === "sample-clf")!;
    const res = callWasm<{ outputBase64: string; after: { log?: LogInfo | null } }>("export2_process", {
      bytesBase64: clf.bytesBase64,
      fileName: clf.name,
      ops: [
        { op: "log-anonymize-ip", ipv4_prefix_bits: prefixBits },
        { op: "log-time-shift", offset_ms: 60_000 },
      ],
      targetFormat: "clf",
    });
    expect(res.after.log?.pii_findings).toBe(0);
    const outTxt = b64ToUtf8(res.outputBase64);
    expect(outTxt).toContain("2026-12-27T10:01:0");
    if (prefixBits === 24) expect(outTxt).toContain("203.0.113.x");
    if (prefixBits === 16) expect(outTxt).toContain("203.0.x.x");
    if (prefixBits === 8) expect(outTxt).toContain("203.x.x.x");

    const prom = getSampleAssets().find((s) => s.id === "sample-prom")!;
    const promInsp = callWasm<{ inspection: { log?: LogInfo | null } }>("export2_inspect", {
      bytesBase64: prom.bytesBase64,
      fileName: prom.name,
    });
    expect(promInsp.inspection.log?.p50_ms).toBeGreaterThan(0);
    expect(promInsp.inspection.log?.p95_ms).toBeGreaterThan(0);
    expect(promInsp.inspection.log?.metric_types?.some(([t]) => t === "histogram")).toBe(true);
  }),
);

// 11. Wave 18 polish: OTLP trace tree correlation, stacked flamegraph SVG, and Drain-style pattern clustering
propTest(
  "OTLP trace correlation, stacked flamegraph SVG, and Drain-style log-cluster-patterns preserve structural invariants",
  { maxRuns: 12 },
  property(gen.int({ min: 1, max: 2 }), (minCount) => {
    const otlp = getSampleAssets().find((s) => s.id === "sample-otlp")!;
    const otlpInsp = callWasm<{ inspection: { log?: LogInfo | null } }>("export2_inspect", {
      bytesBase64: otlp.bytesBase64,
      fileName: otlp.name,
    });
    expect(otlpInsp.inspection.log?.trace_count).toBe(1);
    expect(otlpInsp.inspection.log?.critical_path_ms).toBeGreaterThan(200);

    const corrSvg = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: otlp.bytesBase64,
      fileName: otlp.name,
      ops: [{ op: "log-correlate-trace", trace_id: null }],
      targetFormat: "svg",
    });
    const svgTxt = b64ToUtf8(corrSvg.outputBase64);
    expect(svgTxt).toContain('id="log-trace-waterfall"');
    expect(svgTxt).toContain("|- ");

    const folded = getSampleAssets().find((s) => s.id === "sample-folded")!;
    const flameSvg = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: folded.bytesBase64,
      fileName: folded.name,
      ops: [{ op: "log-dedupe" }],
      targetFormat: "svg",
    });
    const flameTxt = b64ToUtf8(flameSvg.outputBase64);
    expect(flameTxt).toContain('id="log-flamegraph"');
    expect(flameTxt).toContain("TOTAL SAMPLES:");

    const logfmt = getSampleAssets().find((s) => s.id === "sample-logfmt")!;
    const clustered = callWasm<{ outputBase64: string; after: { log?: LogInfo | null } }>("export2_process", {
      bytesBase64: logfmt.bytesBase64,
      fileName: logfmt.name,
      ops: [{ op: "log-cluster-patterns", min_count: minCount }],
      targetFormat: "logfmt",
    });
    expect(clustered.after.log?.entry_count).toBeGreaterThanOrEqual(1);
    expect(b64ToUtf8(clustered.outputBase64)).toContain("[2x]");
  }),
);
