import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { getSampleAssets } from "../src/samples";
import type { Format, Operation, WebInfo } from "../src/types";
import { callWasm } from "./wasmHarness";

const WEB_TARGETS: Format[] = [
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

class WebHost {
  format: Format = "har";
  bytesBase64: string;
  itemCount = 3;
  piiFindings = 0;

  constructor() {
    this.bytesBase64 = "";
    this.resetWeb();
  }

  resetWeb(): { format: Format; itemCount: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-har")!;
    const insp = callWasm<{ inspection: { web?: WebInfo | null } }>("export2_inspect", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
    });
    this.format = "har";
    this.bytesBase64 = sample.bytesBase64;
    this.itemCount = insp.inspection.web?.item_count ?? 0;
    this.piiFindings = insp.inspection.web?.pii_findings ?? 0;
    return { format: this.format, itemCount: this.itemCount };
  }

  convert(target: Format): { format: Format; itemCount: number; hasPreview: boolean } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { web?: WebInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `capture.${this.format}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.itemCount = res.after.web?.item_count ?? 0;
    this.piiFindings = res.after.web?.pii_findings ?? 0;
    return {
      format: res.outputFormat,
      itemCount: this.itemCount,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  sanitizePrivacy(): { itemCount: number; piiFindings: number; trackingFindings: number } {
    const ops: Operation[] = [
      { op: "web-redact-pii", redact_emails: true, redact_tokens: true, redact_ips: true },
      { op: "web-strip-headers", headers: [], strip_tracking: true },
      { op: "web-canonicalize-urls", strip_fragments: true, force_https: true },
      { op: "web-dedupe", by_url_or_id: true },
    ];
    const res = callWasm<{
      outputBase64: string;
      after: { web?: WebInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `capture.${this.format}`,
      ops,
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.itemCount = res.after.web?.item_count ?? 0;
    this.piiFindings = res.after.web?.pii_findings ?? 0;
    return {
      itemCount: this.itemCount,
      piiFindings: this.piiFindings,
      trackingFindings: res.after.web?.tracking_findings ?? 0,
    };
  }

  renderWaterfall(): { hasWaterfall: boolean } {
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `capture.${this.format}`,
      ops: [],
      targetFormat: "svg",
    });
    const svg = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return {
      hasWaterfall:
        svg.includes('id="web-waterfall"') &&
        svg.includes('id="web-privacy-bar"') &&
        svg.includes('id="web-metrics-badge"'),
    };
  }

  mergeWebItems(): { itemCount: number; hasPreview: boolean } {
    const other = getSampleAssets().find((s) => s.id === "sample-rss")!;
    const merged = callWasm<{
      itemCount: number;
      previewPngBase64?: string | null;
    }>("export2_web_merge", {
      items: [
        { name: `left.${this.format}`, bytesBase64: this.bytesBase64 },
        { name: other.name, bytesBase64: other.bytesBase64 },
      ],
      targetFormat: "mbox",
    });
    return {
      itemCount: merged.itemCount,
      hasPreview: Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32),
    };
  }

  explodeWeb(): { fileCount: number } {
    const exp = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: this.bytesBase64,
      fileName: `capture.${this.format}`,
    });
    return { fileCount: exp.receipt.file_count };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "sanitize" }
  | { op: "waterfall" }
  | { op: "merge" }
  | { op: "explode" };

const sut = host({
  open: () => new WebHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.resetWeb();
      case "convert":
        return app.convert(a.target);
      case "sanitize":
        return app.sanitizePrivacy();
      case "waterfall":
        return app.renderWaterfall();
      case "merge":
        return app.mergeWebItems();
      case "explode":
        return app.explodeWeb();
    }
  },
  observe: (app) => ({
    format: app.format,
    itemCount: app.itemCount,
    piiFindings: app.piiFindings,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-web-mail-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "sanitize" }, 2),
      choice<Act>({ op: "waterfall" }, 1),
      choice<Act>({ op: "merge" }, 1),
      choice<Act>({ op: "explode" }, 1),
    ];
    for (const fmt of WEB_TARGETS) {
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
      assert(
        r.format === sent.action.target,
        "web-format-preserved",
        `got ${r.format} expected ${sent.action.target}`,
      );
      assert(r.itemCount >= 1, "web-nonempty-after-convert", `0 items for ${r.format}`);
      assert(r.hasPreview, "web-waterfall-preview", `missing preview PNG for ${r.format}`);
    } else if (sent.action.op === "sanitize") {
      const r = reply as { itemCount: number; piiFindings: number; trackingFindings: number };
      assert(r.itemCount >= 1, "web-nonempty-after-sanitize", "0 items after sanitize");
      assert(r.piiFindings === 0, "web-zero-pii-after-sanitize", `piiFindings=${r.piiFindings}`);
      assert(
        r.trackingFindings === 0,
        "web-zero-tracking-after-sanitize",
        `trackingFindings=${r.trackingFindings}`,
      );
    } else if (sent.action.op === "waterfall") {
      const r = reply as { hasWaterfall: boolean };
      assert(r.hasWaterfall, "web-svg-waterfall", "missing web-waterfall / web-privacy-bar SVG IDs");
    } else if (sent.action.op === "merge") {
      const r = reply as { itemCount: number; hasPreview: boolean };
      assert(r.itemCount >= 3, "web-merge-items", `got ${r.itemCount} items`);
      assert(r.hasPreview, "web-merge-preview", "missing merge preview PNG");
    } else if (sent.action.op === "explode") {
      const r = reply as { fileCount: number };
      assert(r.fileCount >= 2, "web-explode-files", `got ${r.fileCount} files`);
    }
  },
  check(w) {
    assert(
      w.snapshots.sut.itemCount >= 1,
      "web-live-items",
      `expected >= 1 item in ${w.snapshots.sut.format}`,
    );
    w.collect(w.snapshots.sut.format, "web-format");
  },
});
