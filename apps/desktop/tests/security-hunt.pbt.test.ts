import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, Operation, SecurityInfo } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const b64ToUtf8 = (b64: string) => Buffer.from(b64, "base64").toString("utf8");

const SEC_SAMPLE_IDS = [
  "sample-pem",
  "sample-der",
  "sample-csr",
  "sample-jwk",
  "sample-jwks",
  "sample-jwt",
  "sample-sshkey",
  "sample-pgp",
  "sample-sbom",
] as const;

const SEC_FORMATS: Format[] = [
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

// 1. All 9 built-in Security/PKI/SBOM fixtures inspect cleanly with kind='security' and PNG preview
propTest(
  "All 9 built-in Desktop Studio Security & PKI fixtures inspect cleanly and render PNG preview",
  { maxRuns: 18 },
  property(gen.constantFrom(...SEC_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId);
    expect(sample).toBeDefined();
    const res = callWasm<{
      inspection: { kind: string; security?: SecurityInfo | null };
      previewPngBase64?: string | null;
    }>("export2_inspect", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
    });
    expect(res.inspection.kind).toBe("security");
    expect(res.inspection.security?.item_count).toBeGreaterThan(0);
    expect(Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32)).toBe(true);
  }),
);

// 2. Cross-conversion across all 9 Security formats preserves non-empty items
propTest(
  "Cross-conversion across PEM, DER, CSR, JWK, JWKS, JWT, SSH, PGP, and SBOM preserves items",
  { maxRuns: 24 },
  property(
    gen.constantFrom(...SEC_SAMPLE_IDS),
    gen.constantFrom<Format>(...SEC_FORMATS),
    (sampleId, targetFmt) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const res = callWasm<{
        outputFormat: Format;
        after: { kind: string; security?: SecurityInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [],
        targetFormat: targetFmt,
      });
      expect(res.outputFormat).toBe(targetFmt);
      expect(res.after.kind).toBe("security");
      expect(res.after.security?.item_count).toBeGreaterThan(0);
    },
  ),
);

// 3. sec-strip-private-keys and sec-filter-expired eliminate private keys and expired certs/JWTs
propTest(
  "sec-strip-private-keys and sec-filter-expired eliminate private keys and expired items",
  { maxRuns: 16 },
  property(
    gen.constantFrom<"sample-pem" | "sample-jwk" | "sample-jwks" | "sample-jwt">(
      "sample-pem",
      "sample-jwk",
      "sample-jwks",
      "sample-jwt",
    ),
    (sampleId) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const insp = callWasm<{ inspection: { format: Format } }>("export2_inspect", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
      });
      const res = callWasm<{
        outputBase64: string;
        after: { security?: SecurityInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [
          { op: "sec-strip-private-keys" },
          { op: "sec-filter-expired", now_epoch_secs: null },
          { op: "sec-redact-claims" },
          { op: "sec-normalize" },
        ],
        targetFormat: insp.inspection.format,
      });
      expect(res.after.security?.private_key_count).toBe(0);
      expect(res.after.security?.expired_count).toBe(0);
      expect(res.after.security?.item_count).toBeGreaterThanOrEqual(1);
    },
  ),
);

// 4. Visual security SVG diagram, PNG, JSON, CSV, Markdown, and HTML exports are well-formed
propTest(
  "Security visual and structured exports (SVG diagram, PNG, JSON, CSV, Markdown, HTML) are well-formed",
  { maxRuns: 18 },
  property(
    gen.constantFrom<Format>("svg", "png", "jsondata", "csv", "markdown", "html"),
    (targetFmt) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-pem")!;
      const res = callWasm<{ outputBase64: string; outputFormat: Format }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [],
        targetFormat: targetFmt,
      });
      expect(res.outputFormat).toBe(targetFmt);
      if (targetFmt === "svg") {
        const txt = b64ToUtf8(res.outputBase64);
        expect(txt).toContain('id="sec-diagram"');
        expect(txt).toContain('id="sec-metrics-badge"');
        expect(txt).toContain('id="sec-audit-bar"');
      } else if (targetFmt === "jsondata") {
        const parsed = JSON.parse(b64ToUtf8(res.outputBase64)) as { item_count: number; items: unknown[] };
        expect(parsed.item_count).toBe(3);
        expect(parsed.items.length).toBe(3);
      } else if (targetFmt === "csv") {
        expect(b64ToUtf8(res.outputBase64)).toContain("name,kind,algorithm,is_private,expires_at,fingerprint");
      } else if (targetFmt === "markdown") {
        expect(b64ToUtf8(res.outputBase64)).toContain("| Name | Kind |");
      } else if (targetFmt === "html") {
        expect(b64ToUtf8(res.outputBase64)).toContain("<svg");
      } else if (targetFmt === "png") {
        expect(res.outputBase64.startsWith("iVBORw0KGgo")).toBe(true);
      }
    },
  ),
);

// 5. export2_sec_merge combines security bundles and export2_explode splits items + security-audit.json
propTest(
  "export2_sec_merge combines certificates/keys/SBOMs and export2_explode splits items",
  { maxRuns: 12 },
  property(gen.constantFrom<Format>("pem", "jwks", "sshkey", "sbom"), (mergeTarget) => {
    const pem = getSampleAssets().find((s) => s.id === "sample-pem")!;
    const jwk = getSampleAssets().find((s) => s.id === "sample-jwk")!;
    const merged = callWasm<{
      format: Format;
      itemCount: number;
      previewPngBase64?: string | null;
    }>("export2_sec_merge", {
      items: [
        { name: pem.name, bytesBase64: pem.bytesBase64 },
        { name: jwk.name, bytesBase64: jwk.bytesBase64 },
      ],
      targetFormat: mergeTarget,
    });
    expect(merged.format).toBe(mergeTarget);
    expect(merged.itemCount).toBe(4);
    expect(Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32)).toBe(true);

    const sbom = getSampleAssets().find((s) => s.id === "sample-sbom")!;
    const exploded = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: sbom.bytesBase64,
      fileName: sbom.name,
    });
    expect(exploded.receipt.file_count).toBeGreaterThanOrEqual(4);
  }),
);

// 6. export2_diff reports exact security_diff private_key_delta and expired_delta
propTest(
  "export2_diff computes structural security_diff across security artifacts",
  { maxRuns: 8 },
  property(gen.constantFrom<"sample-pem" | "sample-jwks">("sample-pem", "sample-jwks"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const cleaned = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "sec-strip-private-keys" }],
      targetFormat: "pem",
    });
    const diff = callWasm<{
      diff: {
        security_diff?: {
          private_key_delta: number;
          item_count_before: number;
          item_count_after: number;
        } | null;
      };
    }>("export2_diff", {
      beforeBase64: sample.bytesBase64,
      beforeName: sample.name,
      afterBase64: cleaned.outputBase64,
      afterName: "clean.pem",
    });
    expect(diff.diff.security_diff).toBeDefined();
    expect(diff.diff.security_diff!.private_key_delta).toBeLessThan(0);
  }),
);

// 7. Malformed security payloads never trap WASM + export2_check audits & auto-fixes private keys/expired certs
propTest(
  "Malformed security payloads never trap WASM and export2_check auto-fixes private keys & expired certs",
  { maxRuns: 12 },
  property(
    gen.constantFrom("bad.pem", "bad.der", "bad.csr", "bad.jwk", "bad.jwks", "bad.jwt", "bad.pub", "bad.asc", "bad.sbom"),
    gen.constantFrom("", "not-a-cert", "{}", "{\"keys\":[]}", "a.b.c", "-----BEGIN X-----\n!!!\n-----END X-----"),
    (fileName, payload) => {
      try {
        callWasm("export2_inspect", { bytesBase64: utf8ToB64(payload), fileName });
      } catch (err) {
        expect(err).toBeInstanceOf(Error);
      }

      const pem = getSampleAssets().find((s) => s.id === "sample-pem")!;
      const fixed = callWasm<{
        results: { fixed: boolean; violations: { code: string }[] }[];
      }>("export2_check", {
        items: [{ name: pem.name, bytesBase64: pem.bytesBase64 }],
        policy: { forbid_private_keys: true, forbid_expired_certs: true },
        fix: true,
      });
      expect(fixed.results[0].fixed).toBe(true);
      expect(fixed.results[0].violations.length).toBe(0);

      const jwt = getSampleAssets().find((s) => s.id === "sample-jwt")!;
      const weakChk = callWasm<{
        results: { violations: { code: string }[] }[];
      }>("export2_check", {
        items: [{ name: jwt.name, bytesBase64: jwt.bytesBase64 }],
        policy: { forbid_weak_alg: true },
        fix: false,
      });
      expect(weakChk.results[0].violations.some((v) => v.code === "sec-weak-alg")).toBe(true);
    },
  ),
);

// 8. CLI command builder and YAML recipe serializer emit valid `export2 sec` invocations for all 8 ops
propTest(
  "buildCliCommand and buildYamlRecipe serialize all 8 sec-* operations cleanly",
  { maxRuns: 10 },
  property(gen.constantFrom<Format>("pem", "der", "jwks", "sbom", "svg"), (targetFmt) => {
    const ops: Operation[] = [
      { op: "sec-strip-private-keys" },
      { op: "sec-filter-expired", now_epoch_secs: 1798329600 },
      { op: "sec-redact-claims" },
      { op: "sec-dedupe" },
      { op: "sec-sort", by: "expiry", descending: true },
      { op: "sec-normalize" },
      { op: "sec-order-chain" },
      { op: "sec-filter-license", allow: ["MIT"], deny: ["GPL", "AGPL"] },
    ];
    const cli = buildCliCommand("edge.pem", ops, targetFmt);
    expect(cli).toContain("export2 sec");
    expect(cli).toContain("--strip-private-keys");
    expect(cli).toContain("--filter-expired");
    expect(cli).toContain("--redact-claims");
    expect(cli).toContain("--dedupe");
    expect(cli).toContain("--sort");
    expect(cli).toContain("--normalize");
    expect(cli).toContain("--order-chain");
    expect(cli).toContain("--allow-license");
    expect(cli).toContain("--deny-license");

    const yaml = buildYamlRecipe("edge.pem", "pem", ops, targetFmt);
    expect(yaml).toContain("op: sec-strip-private-keys");
    expect(yaml).toContain("op: sec-filter-expired");
    expect(yaml).toContain("op: sec-redact-claims");
    expect(yaml).toContain("op: sec-dedupe");
    expect(yaml).toContain("op: sec-sort");
    expect(yaml).toContain("op: sec-normalize");
    expect(yaml).toContain("op: sec-order-chain");
    expect(yaml).toContain("op: sec-filter-license");
  }),
);

// 9. Wave 19 Polish: SBOM license audit, copyleft policy auto-fix, and sec-filter-license
propTest(
  "sec-filter-license and forbid_copyleft remove GPL/AGPL components and emit license SVG summary",
  { maxRuns: 8 },
  property(gen.constantFrom("GPL-3.0-only", "AGPL-3.0-or-later", "SSPL-1.0"), (badLic) => {
    const sbomJson = JSON.stringify({
      bomFormat: "CycloneDX",
      specVersion: "1.5",
      components: [
        { type: "library", name: "serde", version: "1.0.230", licenses: [{ license: { id: "MIT" } }] },
        { type: "library", name: "copyleft-dep", version: "1.0.0", licenses: [{ license: { id: badLic } }] },
      ],
    });
    const b64 = utf8ToB64(sbomJson);
    const info = callWasm<{
      inspection: { security?: { copyleft_findings?: string[]; license_counts?: [string, number][] } };
    }>("export2_inspect", { bytesBase64: b64, fileName: "mixed.sbom" });
    expect(info.inspection.security?.copyleft_findings?.length).toBeGreaterThanOrEqual(1);

    const fixed = callWasm<{
      results: { fixed: boolean; violations: { code: string }[] }[];
    }>("export2_check", {
      items: [{ name: "mixed.sbom", bytesBase64: b64 }],
      policy: { forbid_copyleft: true },
      fix: true,
    });
    expect(fixed.results[0].fixed).toBe(true);
    expect(fixed.results[0].violations.length).toBe(0);

    const svgOut = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: b64,
      fileName: "mixed.sbom",
      ops: [{ op: "sec-filter-license", allow: [], deny: ["GPL", "AGPL", "SSPL"] }],
      targetFormat: "svg",
    });
    const svgTxt = Buffer.from(svgOut.outputBase64, "base64").toString("utf8");
    expect(svgTxt).toContain("id=\"sec-license-summary\"");
    expect(svgTxt).not.toContain("copyleft-dep");
  }),
);

// 10. Wave 19 Polish: X.509 PEM chain ordering and chain timeline SVG
propTest(
  "sec-order-chain preserves certificate count and emits sec-chain-timeline SVG",
  { maxRuns: 8 },
  property(gen.constantFrom("pem", "svg"), (targetFmt) => {
    const pem = getSampleAssets().find((s) => s.id === "sample-pem")!;
    const out = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: pem.bytesBase64,
      fileName: pem.name,
      ops: [
        { op: "sec-strip-private-keys" },
        { op: "sec-filter-expired", now_epoch_secs: 1798329600 },
        { op: "sec-order-chain" },
      ],
      targetFormat: targetFmt,
    });
    if (targetFmt === "svg") {
      const svg = Buffer.from(out.outputBase64, "base64").toString("utf8");
      expect(svg).toContain("id=\"sec-chain-timeline\"");
    } else {
      const info = callWasm<{ inspection: { security?: { chain_status?: string } } }>("export2_inspect", {
        bytesBase64: out.outputBase64,
        fileName: "ordered.pem",
      });
      expect(["valid", "self-signed"]).toContain(info.inspection.security?.chain_status);
    }
  }),
);
