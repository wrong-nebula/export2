import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { getSampleAssets } from "../src/samples";
import type { Format, Operation, SecurityInfo } from "../src/types";
import { callWasm } from "./wasmHarness";

const SEC_TARGETS: Format[] = [
  "pem",
  "der",
  "csr",
  "jwk",
  "jwks",
  "jwt",
  "sshkey",
  "pgp",
  "sbom",
];

class SecurityHost {
  format: Format = "pem";
  bytesBase64 = "";
  itemCount = 3;
  privateKeyCount = 1;

  constructor() {
    this.resetSecurity();
  }

  resetSecurity(): { format: Format; itemCount: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-pem")!;
    const insp = callWasm<{ inspection: { security?: SecurityInfo | null } }>("export2_inspect", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
    });
    this.format = "pem";
    this.bytesBase64 = sample.bytesBase64;
    this.itemCount = insp.inspection.security?.item_count ?? 0;
    this.privateKeyCount = insp.inspection.security?.private_key_count ?? 0;
    return { format: this.format, itemCount: this.itemCount };
  }

  convert(target: Format): { format: Format; itemCount: number; hasPreview: boolean } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { security?: SecurityInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `bundle.${this.format}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.itemCount = res.after.security?.item_count ?? 0;
    this.privateKeyCount = res.after.security?.private_key_count ?? 0;
    return {
      format: res.outputFormat,
      itemCount: this.itemCount,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  sanitizeKeys(): { itemCount: number; privateKeyCount: number } {
    const ops: Operation[] = [
      { op: "sec-strip-private-keys" },
      { op: "sec-redact-claims" },
      { op: "sec-normalize" },
    ];
    const res = callWasm<{
      outputBase64: string;
      after: { security?: SecurityInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `bundle.${this.format}`,
      ops,
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.itemCount = res.after.security?.item_count ?? 0;
    this.privateKeyCount = res.after.security?.private_key_count ?? 0;
    return { itemCount: this.itemCount, privateKeyCount: this.privateKeyCount };
  }

  renderDiagram(): { hasDiagram: boolean } {
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `bundle.${this.format}`,
      ops: [],
      targetFormat: "svg",
    });
    const svg = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return {
      hasDiagram:
        svg.includes('id="sec-diagram"') &&
        svg.includes('id="sec-metrics-badge"') &&
        svg.includes('id="sec-audit-bar"'),
    };
  }

  mergeBundles(): { itemCount: number; hasPreview: boolean } {
    const other = getSampleAssets().find((s) => s.id === "sample-jwk")!;
    const merged = callWasm<{
      itemCount: number;
      previewPngBase64?: string | null;
    }>("export2_sec_merge", {
      items: [
        { name: `left.${this.format}`, bytesBase64: this.bytesBase64 },
        { name: other.name, bytesBase64: other.bytesBase64 },
      ],
      targetFormat: "pem",
    });
    return {
      itemCount: merged.itemCount,
      hasPreview: Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32),
    };
  }

  explodeBundle(): { fileCount: number } {
    const exp = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: this.bytesBase64,
      fileName: `bundle.${this.format}`,
    });
    return { fileCount: exp.receipt.file_count };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "sanitize" }
  | { op: "diagram" }
  | { op: "merge" }
  | { op: "explode" };

const sut = host({
  open: () => new SecurityHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.resetSecurity();
      case "convert":
        return app.convert(a.target);
      case "sanitize":
        return app.sanitizeKeys();
      case "diagram":
        return app.renderDiagram();
      case "merge":
        return app.mergeBundles();
      case "explode":
        return app.explodeBundle();
    }
  },
  observe: (app) => ({
    format: app.format,
    itemCount: app.itemCount,
    privateKeyCount: app.privateKeyCount,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-security-pki-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "sanitize" }, 2),
      choice<Act>({ op: "diagram" }, 1),
      choice<Act>({ op: "merge" }, 1),
      choice<Act>({ op: "explode" }, 1),
    ];
    for (const fmt of SEC_TARGETS) {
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
      assert(r.format === sent.action.target, "sec-format-preserved", `got ${r.format}`);
      assert(r.itemCount >= 1, "sec-nonempty-after-convert", `0 items for ${r.format}`);
      assert(r.hasPreview, "sec-preview-png", `missing preview for ${r.format}`);
    } else if (sent.action.op === "sanitize") {
      const r = reply as { itemCount: number; privateKeyCount: number };
      assert(r.itemCount >= 1, "sec-nonempty-after-sanitize", "0 items after sanitize");
      assert(r.privateKeyCount === 0, "sec-zero-privkeys-after-sanitize", `priv=${r.privateKeyCount}`);
    } else if (sent.action.op === "diagram") {
      const r = reply as { hasDiagram: boolean };
      assert(r.hasDiagram, "sec-svg-diagram", "missing sec-diagram SVG IDs");
    } else if (sent.action.op === "merge") {
      const r = reply as { itemCount: number; hasPreview: boolean };
      assert(r.itemCount >= 2, "sec-merge-items", `got ${r.itemCount}`);
      assert(r.hasPreview, "sec-merge-preview", "missing merge preview");
    } else if (sent.action.op === "explode") {
      const r = reply as { fileCount: number };
      assert(r.fileCount >= 2, "sec-explode-files", `got ${r.fileCount}`);
    }
  },
  check(w) {
    assert(w.snapshots.sut.itemCount >= 1, "sec-live-items", "expected >= 1 security item");
    w.collect(w.snapshots.sut.format, "sec-format");
  },
});
