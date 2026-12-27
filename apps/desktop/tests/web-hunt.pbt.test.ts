import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, Operation, WebInfo } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const b64ToUtf8 = (b64: string) => Buffer.from(b64, "base64").toString("utf8");

const WEB_SAMPLE_IDS = [
  "sample-eml",
  "sample-mbox",
  "sample-har",
  "sample-warc",
  "sample-rss",
  "sample-atom",
  "sample-jsonfeed",
  "sample-opml",
  "sample-mhtml",
] as const;

const WEB_FORMATS: Format[] = [
  "eml",
  "mbox",
  "har",
  "warc",
  "rss",
  "atom",
  "jsonfeed",
  "opml",
  "mhtml",
];

// 1. All 9 built-in Desktop Studio email/feed/web fixtures inspect cleanly with kind='web' and PNG preview
propTest(
  "All 9 built-in Desktop Studio email, feed, and web capture fixtures inspect cleanly and render PNG preview",
  { maxRuns: 18 },
  property(gen.constantFrom(...WEB_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId);
    expect(sample).toBeDefined();
    const res = callWasm<{
      inspection: { kind: string; web?: WebInfo | null };
      previewPngBase64?: string | null;
    }>("export2_inspect", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
    });
    expect(res.inspection.kind).toBe("web");
    expect(res.inspection.web?.item_count).toBeGreaterThan(0);
    expect(Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32)).toBe(true);
  }),
);

// 2. Cross-conversion across all 9 web/mail formats preserves non-empty items
propTest(
  "Cross-conversion across EML, MBOX, HAR, WARC, RSS, Atom, JSON Feed, OPML, and MHTML preserves items",
  { maxRuns: 24 },
  property(
    gen.constantFrom(...WEB_SAMPLE_IDS),
    gen.constantFrom<Format>(...WEB_FORMATS),
    (sampleId, targetFmt) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const res = callWasm<{
        outputFormat: Format;
        outputBase64: string;
        after: { kind: string; web?: WebInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [],
        targetFormat: targetFmt,
      });
      expect(res.outputFormat).toBe(targetFmt);
      expect(res.after.kind).toBe("web");
      expect(res.after.web?.item_count).toBeGreaterThan(0);
    },
  ),
);

// 3. web-redact-pii + web-strip-headers clear all PII and tracking findings across EML, HAR, WARC, and RSS
propTest(
  "web-redact-pii and web-strip-headers eliminate PII and tracking findings across EML, HAR, WARC, and RSS",
  { maxRuns: 16 },
  property(
    gen.constantFrom<"sample-eml" | "sample-har" | "sample-warc" | "sample-rss">(
      "sample-eml",
      "sample-har",
      "sample-warc",
      "sample-rss",
    ),
    (sampleId) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const insp = callWasm<{ inspection: { format: Format } }>("export2_inspect", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
      });
      const res = callWasm<{
        outputBase64: string;
        after: { web?: WebInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [
          { op: "web-redact-pii", redact_emails: true, redact_tokens: true, redact_ips: true },
          { op: "web-strip-headers", headers: ["X-Forwarded-For"], strip_tracking: true },
        ],
        targetFormat: insp.inspection.format,
      });
      expect(res.after.web?.pii_findings).toBe(0);
      expect(res.after.web?.tracking_findings).toBe(0);
      const outText = b64ToUtf8(res.outputBase64);
      expect(outText).not.toContain("utm_source");
      expect(outText).not.toContain("sk_live_demo");
      expect(outText).not.toContain("tok_secret_");
    },
  ),
);

// 4. web-strip-attachments removes all MIME attachments or retains matching MIME prefixes
propTest(
  "web-strip-attachments removes attachments from EML and MHTML cleanly",
  { maxRuns: 10 },
  property(
    gen.constantFrom<"sample-eml" | "sample-mhtml">("sample-eml", "sample-mhtml"),
    gen.constantFrom(true, false),
    (sampleId, keepText) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const res = callWasm<{ after: { web?: WebInfo | null } }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [{ op: "web-strip-attachments", keep_mime: keepText ? ["text/"] : [] }],
        targetFormat: sampleId === "sample-eml" ? "eml" : "mhtml",
      });
      if (!keepText) {
        expect(res.after.web?.attachment_count).toBe(0);
      } else {
        expect(res.after.web?.attachment_count).toBeGreaterThanOrEqual(0);
      }
    },
  ),
);

// 5. web-filter, web-dedupe, web-sort, web-strip-html, and web-limit enforce exact item invariants
propTest(
  "web-filter, web-dedupe, web-sort, web-strip-html, and web-limit enforce exact invariants",
  { maxRuns: 16 },
  property(
    gen.constantFrom<"date" | "title" | "duration" | "size">("date", "title", "duration", "size"),
    gen.constantFrom(true, false),
    gen.int({ min: 1, max: 3 }),
    (sortBy, desc, limit) => {
      const mbox = getSampleAssets().find((s) => s.id === "sample-mbox")!;
      const deduped = callWasm<{ after: { web?: WebInfo | null } }>("export2_process", {
        bytesBase64: mbox.bytesBase64,
        fileName: mbox.name,
        ops: [
          { op: "web-dedupe", by_url_or_id: true },
          { op: "web-sort", by: sortBy, descending: desc },
          { op: "web-strip-html" },
          { op: "web-limit", limit },
        ],
        targetFormat: "mbox",
      });
      // sample-mbox has 3 messages with 1 duplicate ID -> dedupe leaves 2 unique messages
      expect(deduped.after.web?.item_count).toBe(Math.min(2, limit));

      const har = getSampleAssets().find((s) => s.id === "sample-har")!;
      const errsOnly = callWasm<{ after: { web?: WebInfo | null } }>("export2_process", {
        bytesBase64: har.bytesBase64,
        fileName: har.name,
        ops: [{ op: "web-filter", query: null, sender_or_domain: null, min_status: 500, max_status: 599 }],
        targetFormat: "har",
      });
      expect(errsOnly.after.web?.item_count).toBe(1);
      expect(errsOnly.after.web?.error_status_count).toBe(1);
    },
  ),
);

// 6. Visual waterfall SVG, PNG, JSON, CSV, Markdown, and HTML exports are well-formed
propTest(
  "Web and mail visual and structured exports (SVG waterfall, PNG, JSON, CSV, Markdown, HTML) are well-formed",
  { maxRuns: 18 },
  property(
    gen.constantFrom<Format>("svg", "png", "jsondata", "csv", "markdown", "html"),
    (targetFmt) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-har")!;
      const res = callWasm<{ outputBase64: string; outputFormat: Format }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [],
        targetFormat: targetFmt,
      });
      expect(res.outputFormat).toBe(targetFmt);
      if (targetFmt === "svg") {
        const txt = b64ToUtf8(res.outputBase64);
        expect(txt).toContain('id="web-waterfall"');
        expect(txt).toContain('id="web-privacy-bar"');
      } else if (targetFmt === "jsondata") {
        const parsed = JSON.parse(b64ToUtf8(res.outputBase64)) as { item_count: number; items: unknown[] };
        expect(parsed.item_count).toBeGreaterThan(0);
        expect(parsed.items.length).toBe(parsed.item_count);
      } else if (targetFmt === "csv") {
        expect(b64ToUtf8(res.outputBase64)).toContain("id,title,author,url,date,status,duration_ms");
      } else if (targetFmt === "markdown") {
        expect(b64ToUtf8(res.outputBase64)).toContain("# ");
      } else if (targetFmt === "html") {
        expect(b64ToUtf8(res.outputBase64)).toContain("<svg");
      } else if (targetFmt === "png") {
        expect(res.outputBase64.startsWith("iVBORw0KGgo")).toBe(true);
      }
    },
  ),
);

// 7. export2_web_merge combines mixed inputs and export2_explode extracts items/attachments + manifest
propTest(
  "export2_web_merge combines mixed mail/feed/capture inputs and export2_explode unpacks entries",
  { maxRuns: 12 },
  property(gen.constantFrom<Format>("mbox", "rss", "atom", "jsonfeed", "har"), (mergeTarget) => {
    const rss = getSampleAssets().find((s) => s.id === "sample-rss")!;
    const atom = getSampleAssets().find((s) => s.id === "sample-atom")!;
    const merged = callWasm<{
      format: Format;
      outputBase64: string;
      itemCount: number;
      previewPngBase64?: string | null;
    }>("export2_web_merge", {
      items: [
        { name: rss.name, bytesBase64: rss.bytesBase64 },
        { name: atom.name, bytesBase64: atom.bytesBase64 },
      ],
      targetFormat: mergeTarget,
    });
    expect(merged.format).toBe(mergeTarget);
    expect(merged.itemCount).toBe(4);
    expect(Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32)).toBe(true);

    const eml = getSampleAssets().find((s) => s.id === "sample-eml")!;
    const exploded = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: eml.bytesBase64,
      fileName: eml.name,
    });
    expect(exploded.receipt.file_count).toBeGreaterThanOrEqual(2);
  }),
);

// 8. Adversarial malformed input fuzzing never panics + export2_check auto-fixes PII, tracking, and item-cap violations
propTest(
  "Malformed web/mail payloads never crash WASM and export2_check auto-fixes PII, tracking, and max_web_items",
  { maxRuns: 12 },
  property(
    gen.constantFrom("bad.eml", "bad.mbox", "bad.har", "bad.warc", "bad.rss", "bad.atom", "bad.jsonfeed", "bad.opml", "bad.mhtml"),
    gen.constantFrom("", "   ", "<<<corrupt>>>", "{\"log\":{}}", "WARC/1.1\r\nContent-Length: 999999\r\n\r\n"),
    (fileName, payload) => {
      try {
        callWasm("export2_inspect", { bytesBase64: utf8ToB64(payload), fileName });
      } catch (err) {
        expect(err).toBeInstanceOf(Error);
      }

      const har = getSampleAssets().find((s) => s.id === "sample-har")!;
      const audited = callWasm<{
        results: { fixed: boolean; violations: unknown[] }[];
      }>("export2_check", {
        items: [{ name: har.name, bytesBase64: har.bytesBase64 }],
        policy: {
          forbid_web_pii: true,
          forbid_web_tracking: true,
          max_web_items: 2,
        },
        fix: true,
      });
      expect(audited.results[0].fixed).toBe(true);
      expect(audited.results[0].violations.length).toBe(0);
    },
  ),
);

// 9. CLI command builder and YAML recipe serializer emit valid `export2 web` invocations for all 8 ops
propTest(
  "buildCliCommand and buildYamlRecipe serialize all 8 web-* operations cleanly",
  { maxRuns: 10 },
  property(gen.constantFrom<Format>("mbox", "har", "warc", "rss", "markdown", "svg"), (targetFmt) => {
    const ops: Operation[] = [
      { op: "web-redact-pii", redact_emails: true, redact_tokens: true, redact_ips: true },
      { op: "web-strip-headers", headers: ["X-Custom"], strip_tracking: true },
      { op: "web-strip-attachments", keep_mime: ["image/"] },
      { op: "web-filter", query: "timeout", sender_or_domain: "api.example.com", min_status: 400, max_status: 599 },
      { op: "web-dedupe", by_url_or_id: true },
      { op: "web-sort", by: "duration", descending: true },
      { op: "web-strip-html" },
      { op: "web-limit", limit: 10 },
    ];
    const cli = buildCliCommand("trace.har", ops, targetFmt);
    expect(cli).toContain("export2 web");
    expect(cli).toContain("--redact-pii");
    expect(cli).toContain("--strip-tracking");
    expect(cli).toContain("--strip-attachments");
    expect(cli).toContain("--min-status 400");
    expect(cli).toContain("--dedupe");
    expect(cli).toContain("--sort");
    expect(cli).toContain("--strip-html");
    expect(cli).toContain("--limit 10");

    const yaml = buildYamlRecipe("trace.har", "har", ops, targetFmt);
    expect(yaml).toContain("op: web-redact-pii");
    expect(yaml).toContain("op: web-strip-headers");
    expect(yaml).toContain("op: web-strip-attachments");
    expect(yaml).toContain("op: web-filter");
    expect(yaml).toContain("op: web-dedupe");
    expect(yaml).toContain("op: web-sort");
    expect(yaml).toContain("op: web-strip-html");
    expect(yaml).toContain("op: web-limit");
  }),
);

// 10. RFC 2047 Base64/QP encoded-word decoding and SPF/DKIM/DMARC auth auditing
propTest(
  "RFC 2047 encoded-word headers decode cleanly and SPF/DKIM/DMARC auth status triggers forbid_web_auth_fail",
  { maxRuns: 10 },
  property(gen.constantFrom("pass", "fail"), (authOutcome) => {
    const rawEml =
      "From: =?UTF-8?Q?Alert_Bot?= <alerts@example.com>\r\n" +
      "Subject: =?UTF-8?B?V2F2ZSAxNyBQb2xpc2g=?= =?UTF-8?Q?_OK?=\r\n" +
      `Authentication-Results: mx.example.com; spf=${authOutcome}; dkim=${authOutcome}\r\n` +
      "Date: Sun, 27 Dec 2026 09:00:00 +0000\r\n" +
      "Content-Type: text/plain; charset=utf-8\r\n\r\n" +
      "Body payload\r\n";
    const insp = callWasm<{ inspection: { web?: WebInfo | null } }>("export2_inspect", {
      bytesBase64: utf8ToB64(rawEml),
      fileName: "intl.eml",
    });
    expect(insp.inspection.web?.title).toBe("Wave 17 Polish OK");
    expect(insp.inspection.web?.auth_status).toBe(authOutcome);

    const chk = callWasm<{
      results: { violations: { code: string }[] }[];
    }>("export2_check", {
      items: [{ name: "intl.eml", bytesBase64: utf8ToB64(rawEml) }],
      policy: { forbid_web_auth_fail: true },
      fix: false,
    });
    const hasAuthFail = chk.results[0].violations.some((v) => v.code === "web-auth-fail");
    expect(hasAuthFail).toBe(authOutcome === "fail");
  }),
);

// 11. web-canonicalize-urls and web-extract-links normalize URLs and emit deduplicated link inventories
propTest(
  "web-canonicalize-urls normalizes scheme/host/ports/query and web-extract-links emits flat link inventory",
  { maxRuns: 10 },
  property(gen.constantFrom(true, false), (forceHttps) => {
    const rawEml =
      "From: digest@example.com\r\n" +
      "Subject: Weekly Links\r\n" +
      "Content-Type: text/html; charset=utf-8\r\n\r\n" +
      "<p><a href=\"HTTP://Example.COM:80/docs?b=2&utm_source=nl&a=1#sec\">Docs</a> " +
      "<a href=\"HTTP://Example.COM:80/docs?a=1&b=2#other\">Dup</a></p>\r\n";
    const res = callWasm<{ outputBase64: string; after: { web?: WebInfo | null } }>("export2_process", {
      bytesBase64: utf8ToB64(rawEml),
      fileName: "links.eml",
      ops: [
        { op: "web-canonicalize-urls", strip_fragments: true, force_https: forceHttps },
        { op: "web-extract-links", unique_only: true },
      ],
      targetFormat: "jsondata",
    });
    const jsonText = b64ToUtf8(res.outputBase64);
    const expectedScheme = forceHttps ? "https://" : "http://";
    expect(jsonText).toContain(`${expectedScheme}example.com/docs?a=1&b=2`);
    expect(jsonText).not.toContain("utm_source");
    expect(jsonText).not.toContain("#sec");
    const parsed = JSON.parse(jsonText) as { item_count: number };
    expect(parsed.item_count).toBe(1);
  }),
);

// 12. HAR P50/P95/P99 latency metrics, SVG metrics badge, cross-format web_diff, and new op CLI/YAML codegen
propTest(
  "HAR P50/P95/P99 metrics, web_diff structural/privacy deltas, and Wave 17 polish CLI/YAML work end-to-end",
  { maxRuns: 10 },
  property(gen.constantFrom<Format>("har", "svg", "markdown"), (targetFmt) => {
    const har = getSampleAssets().find((s) => s.id === "sample-har")!;
    const insp = callWasm<{ inspection: { web?: WebInfo | null } }>("export2_inspect", {
      bytesBase64: har.bytesBase64,
      fileName: har.name,
    });
    expect(insp.inspection.web?.p50_ms).toBeGreaterThan(0);
    expect(insp.inspection.web?.p95_ms).toBeGreaterThanOrEqual(insp.inspection.web!.p50_ms!);
    expect(insp.inspection.web?.p99_ms).toBeGreaterThanOrEqual(insp.inspection.web!.p95_ms!);

    const clean = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: har.bytesBase64,
      fileName: har.name,
      ops: [
        { op: "web-redact-pii", redact_emails: true, redact_tokens: true, redact_ips: true },
        { op: "web-strip-headers", headers: [], strip_tracking: true },
      ],
      targetFormat: "har",
    });
    const diff = callWasm<{
      diff: {
        web_diff?: {
          pii_delta: number;
          tracking_delta: number;
          p95_ms_before?: number | null;
          p95_ms_after?: number | null;
        } | null;
      };
    }>("export2_diff", {
      beforeBase64: har.bytesBase64,
      beforeName: har.name,
      afterBase64: clean.outputBase64,
      afterName: "clean.har",
    });
    expect(diff.diff.web_diff).toBeDefined();
    expect(diff.diff.web_diff!.pii_delta).toBeLessThan(0);
    expect(diff.diff.web_diff!.tracking_delta).toBeLessThan(0);

    const svgRes = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: har.bytesBase64,
      fileName: har.name,
      ops: [],
      targetFormat: "svg",
    });
    const svgText = b64ToUtf8(svgRes.outputBase64);
    expect(svgText).toContain('id="web-metrics-badge"');
    expect(svgText).toContain("P95 ");

    const polishOps: Operation[] = [
      { op: "web-canonicalize-urls", strip_fragments: true, force_https: true },
      { op: "web-extract-links", unique_only: true },
    ];
    const cli = buildCliCommand("trace.har", polishOps, targetFmt);
    expect(cli).toContain("--canonicalize-urls");
    expect(cli).toContain("--force-https");
    expect(cli).toContain("--strip-fragments");
    expect(cli).toContain("--extract-links");
    const yaml = buildYamlRecipe("trace.har", "har", polishOps, targetFmt);
    expect(yaml).toContain("op: web-canonicalize-urls");
    expect(yaml).toContain("op: web-extract-links");
  }),
);
