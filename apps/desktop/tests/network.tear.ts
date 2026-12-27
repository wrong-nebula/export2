import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { getSampleAssets } from "../src/samples";
import type { Format, NetworkInfo, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const NET_TARGETS: Format[] = [
  "pcap",
  "pcapng",
  "zone",
  "hosts",
  "netflow",
  "zeek",
  "iptables",
  "haproxy",
  "nginx",
];

class NetworkHost {
  format: Format = "pcap";
  bytesBase64 = "";
  recordCount = 3;

  constructor() {
    this.resetNet();
  }

  resetNet(): { format: Format; recordCount: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-pcap")!;
    const insp = callWasm<{ inspection: { network?: NetworkInfo | null } }>("export2_inspect", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
    });
    this.format = "pcap";
    this.bytesBase64 = sample.bytesBase64;
    this.recordCount = insp.inspection.network?.record_count ?? 0;
    return { format: this.format, recordCount: this.recordCount };
  }

  convert(target: Format): { format: Format; recordCount: number; hasPreview: boolean } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { network?: NetworkInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `capture.${this.format}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.recordCount = res.after.network?.record_count ?? 0;
    return {
      format: res.outputFormat,
      recordCount: this.recordCount,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  anonymizeAndStrip(): { recordCount: number } {
    const ops: Operation[] = [
      { op: "net-anonymize-ip", ipv4_prefix_bits: 24 },
      { op: "net-strip-payload" },
      { op: "net-dedupe" },
    ];
    const res = callWasm<{
      outputBase64: string;
      after: { network?: NetworkInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `capture.${this.format}`,
      ops,
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.recordCount = res.after.network?.record_count ?? 0;
    return { recordCount: this.recordCount };
  }

  renderDiagram(): { hasDiagram: boolean } {
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `capture.${this.format}`,
      ops: [],
      targetFormat: "svg",
    });
    const svg = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return {
      hasDiagram:
        svg.includes('id="net-diagram"') &&
        svg.includes('id="net-metrics-badge"') &&
        svg.includes('id="net-audit-bar"'),
    };
  }

  mergeCaptures(): { recordCount: number; hasPreview: boolean } {
    const other = getSampleAssets().find((s) => s.id === "sample-pcapng")!;
    const merged = callWasm<{
      recordCount: number;
      previewPngBase64?: string | null;
    }>("export2_net_merge", {
      items: [
        { name: `left.${this.format}`, bytesBase64: this.bytesBase64 },
        { name: other.name, bytesBase64: other.bytesBase64 },
      ],
      targetFormat: "pcap",
    });
    return {
      recordCount: merged.recordCount,
      hasPreview: Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32),
    };
  }

  explodeCapture(): { fileCount: number } {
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
  | { op: "anonymize" }
  | { op: "diagram" }
  | { op: "merge" }
  | { op: "explode" };

const sut = host({
  open: () => new NetworkHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.resetNet();
      case "convert":
        return app.convert(a.target);
      case "anonymize":
        return app.anonymizeAndStrip();
      case "diagram":
        return app.renderDiagram();
      case "merge":
        return app.mergeCaptures();
      case "explode":
        return app.explodeCapture();
    }
  },
  observe: (app) => ({
    format: app.format,
    recordCount: app.recordCount,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-network-packets-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "anonymize" }, 2),
      choice<Act>({ op: "diagram" }, 1),
      choice<Act>({ op: "merge" }, 1),
      choice<Act>({ op: "explode" }, 1),
    ];
    for (const fmt of NET_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; recordCount: number; hasPreview: boolean };
      assert(r.format === sent.action.target, "net-format-preserved", `got ${r.format}`);
      assert(r.recordCount >= 1, "net-nonempty-after-convert", `0 records for ${r.format}`);
      assert(r.hasPreview, "net-preview-png", `missing preview for ${r.format}`);
    } else if (sent.action.op === "anonymize") {
      const r = reply as { recordCount: number };
      assert(r.recordCount >= 1, "net-nonempty-after-anonymize", "0 records after anonymize");
    } else if (sent.action.op === "diagram") {
      const r = reply as { hasDiagram: boolean };
      assert(r.hasDiagram, "net-svg-diagram", "missing net-diagram SVG IDs");
    } else if (sent.action.op === "merge") {
      const r = reply as { recordCount: number; hasPreview: boolean };
      assert(r.recordCount >= 2, "net-merge-records", `got ${r.recordCount}`);
      assert(r.hasPreview, "net-merge-preview", "missing merge preview");
    } else if (sent.action.op === "explode") {
      const r = reply as { fileCount: number };
      assert(r.fileCount >= 2, "net-explode-files", `got ${r.fileCount}`);
    }
  },
  check(w) {
    assert(w.snapshots.sut.recordCount >= 1, "net-live-records", "expected >= 1 network record");
    w.collect(w.snapshots.sut.format, "net-format");
  },
});
