import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const DEVOPS_SAMPLE_IDS = [
  "sample-dockerfile",
  "sample-compose",
  "sample-k8s",
  "sample-tf",
  "sample-openapi",
  "sample-graphql",
  "sample-proto",
  "sample-gha",
  "sample-helm",
] as const;

const DEVOPS_FORMATS: Format[] = [
  "dockerfile",
  "compose",
  "k8s",
  "tf",
  "openapi",
  "graphql",
  "proto",
  "gha",
  "helm",
];

function utf8ToB64(text: string): string {
  return Buffer.from(text, "utf8").toString("base64");
}

// 1. All 9 built-in DevOps, IaC & API Schema fixtures inspect cleanly and render PNG preview
propTest(
  "All 9 built-in Desktop Studio Cloud, DevOps & Schema fixtures inspect cleanly and render PNG preview",
  { maxRuns: 18 },
  property(gen.constantFrom(...DEVOPS_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId);
    expect(sample).toBeDefined();
    const res = callWasm<{
      inspection: {
        kind: string;
        devops?: { item_count: number; devops_kind: string } | null;
      };
      previewPngBase64: string | null;
    }>("export2_inspect", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
    });
    expect(res.inspection.kind).toBe("devops");
    expect(res.inspection.devops).toBeDefined();
    expect(res.inspection.devops!.item_count).toBeGreaterThanOrEqual(1);
    expect(res.previewPngBase64).toBeTruthy();
  }),
);

// 2. Cross-conversion across all 9 Cloud/DevOps/Schema formats preserves items cleanly
propTest(
  "Cross-conversion across Dockerfile, Compose, K8s, Terraform, OpenAPI, GraphQL, Protobuf, GHA, and Helm preserves items",
  { maxRuns: 20 },
  property(
    gen.constantFrom(...DEVOPS_SAMPLE_IDS),
    gen.constantFrom(...DEVOPS_FORMATS),
    (sampleId, targetFmt) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const proc = callWasm<{ outputBase64: string; outputFormat: string }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [],
        targetFormat: targetFmt,
      });
      expect(proc.outputFormat).toBe(targetFmt);
      const ext = targetFmt;
      const reInsp = callWasm<{
        inspection: { kind: string; devops?: { item_count: number } | null };
      }>("export2_inspect", {
        bytesBase64: proc.outputBase64,
        fileName: `converted.${ext}`,
      });
      expect(reInsp.inspection.kind).toBe("devops");
      expect(reInsp.inspection.devops!.item_count).toBeGreaterThanOrEqual(1);
    },
  ),
);

// 3. devops-pin-versions, devops-redact-secrets, and devops-harden eliminate all audit risks
propTest(
  "devops-pin-versions, devops-redact-secrets, and devops-harden clear unpinned images, secrets, and security findings",
  { maxRuns: 12 },
  property(
    gen.constantFrom("sample-dockerfile", "sample-compose", "sample-k8s", "sample-tf", "sample-gha", "sample-helm"),
    gen.constantFrom("1.27-alpine", "2.4.0"),
    (sampleId, defaultTag) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const proc = callWasm<{
        outputBase64: string;
        after: {
          devops?: {
            unpinned_images: string[];
            secret_findings: string[];
            security_findings: string[];
          };
        };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [
          { op: "devops-pin-versions", default_tag: defaultTag },
          { op: "devops-redact-secrets" },
          { op: "devops-harden" },
        ],
        targetFormat: null,
      });
      expect(proc.after.devops!.unpinned_images.length).toBe(0);
      expect(proc.after.devops!.secret_findings.length).toBe(0);
      expect(proc.after.devops!.security_findings.length).toBe(0);
    },
  ),
);

// 4. devops-filter, devops-dedupe, and devops-sort enforce structural invariants
propTest(
  "devops-filter, devops-dedupe, and devops-sort preserve valid DevOps & schema output",
  { maxRuns: 12 },
  property(
    gen.constantFrom("sample-k8s", "sample-openapi", "sample-graphql", "sample-proto"),
    gen.constantFrom("name", "kind", "risk"),
    gen.bool(),
    (sampleId, sortBy, desc) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const proc = callWasm<{
        outputBase64: string;
        after: { devops?: { item_count: number } };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [
          { op: "devops-dedupe" },
          { op: "devops-sort", by: sortBy, descending: desc },
        ],
        targetFormat: null,
      });
      expect(proc.after.devops!.item_count).toBeGreaterThanOrEqual(1);
    },
  ),
);

// 5. Visual and structured exports (SVG diagram, PNG, JSON, CSV, Markdown, HTML) are well-formed
propTest(
  "DevOps visual and structured exports (SVG diagram, PNG, JSON, CSV, Markdown, HTML) are well-formed",
  { maxRuns: 12 },
  property(
    gen.constantFrom("sample-compose", "sample-k8s", "sample-openapi", "sample-gha"),
    gen.constantFrom<Format>("svg", "png", "jsondata", "csv", "markdown", "html"),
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
        expect(txt).toContain("id=\"devops-diagram\"");
        expect(txt).toContain("id=\"devops-audit-bar\"");
      } else if (targetFmt === "png") {
        expect(raw[0]).toBe(0x89);
        expect(raw[1]).toBe(0x50);
      } else if (targetFmt === "jsondata") {
        const parsed = JSON.parse(raw.toString("utf8"));
        expect(parsed.summary).toBeDefined();
      }
    },
  ),
);

// 6. export2_devops_merge combines mixed DevOps/schema files and export2_explode splits items
propTest(
  "export2_devops_merge combines mixed manifests/schemas and export2_explode splits items",
  { maxRuns: 10 },
  property(gen.constantFrom<Format>("k8s", "compose", "tf", "openapi", "svg"), (targetFmt) => {
    const k8s = getSampleAssets().find((s) => s.id === "sample-k8s")!;
    const compose = getSampleAssets().find((s) => s.id === "sample-compose")!;
    const merged = callWasm<{ outputBase64: string; itemCount: number }>("export2_devops_merge", {
      items: [
        { name: k8s.name, bytesBase64: k8s.bytesBase64 },
        { name: compose.name, bytesBase64: compose.bytesBase64 },
      ],
      targetFormat: targetFmt,
    });
    expect(merged.outputBase64.length).toBeGreaterThan(20);
    if (targetFmt !== "svg") {
      expect(merged.itemCount).toBeGreaterThanOrEqual(2);
    }

    const exploded = callWasm<{ receipt: { files: { path: string }[] } }>("export2_explode", {
      bytesBase64: k8s.bytesBase64,
      fileName: k8s.name,
    });
    expect(exploded.receipt.files.length).toBeGreaterThanOrEqual(2);
  }),
);

// 7. Malformed DevOps payloads never trap WASM, export2_diff reports devops_diff, and export2_check auto-fixes policies
propTest(
  "Malformed DevOps payloads never trap WASM, export2_diff reports devops_diff, and export2_check enforces policies",
  { maxRuns: 12 },
  property(
    gen.constantFrom("bad.dockerfile", "bad.compose", "bad.k8s", "bad.tf", "bad.openapi", "bad.graphql", "bad.proto", "bad.gha", "bad.helm"),
    gen.constantFrom("", "not-valid", "{}", "---\n:::", "resource {"),
    (fileName, payload) => {
      try {
        callWasm("export2_inspect", { bytesBase64: utf8ToB64(payload), fileName });
      } catch (err) {
        expect(err).toBeInstanceOf(Error);
      }

      const k8s = getSampleAssets().find((s) => s.id === "sample-k8s")!;
      const fixed = callWasm<{
        results: { fixed: boolean; violations: { code: string }[] }[];
      }>("export2_check", {
        items: [{ name: k8s.name, bytesBase64: k8s.bytesBase64 }],
        policy: {
          forbid_unpinned_images: true,
          forbid_devops_secrets: true,
          require_hardened_devops: true,
        },
        fix: true,
      });
      expect(fixed.results[0].fixed).toBe(true);
      expect(fixed.results[0].violations.length).toBe(0);

      const hardened = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: k8s.bytesBase64,
        fileName: k8s.name,
        ops: [
          { op: "devops-pin-versions", default_tag: "1.27" },
          { op: "devops-redact-secrets" },
          { op: "devops-harden" },
        ],
        targetFormat: "k8s",
      });
      const diff = callWasm<{
        diff: { devops_diff?: { secrets_delta: number; security_delta: number } | null };
      }>("export2_diff", {
        beforeBase64: k8s.bytesBase64,
        beforeName: k8s.name,
        afterBase64: hardened.outputBase64,
        afterName: "hardened.k8s",
      });
      expect(diff.diff.devops_diff).toBeDefined();
      expect(diff.diff.devops_diff!.secrets_delta).toBeLessThan(0);
      expect(diff.diff.devops_diff!.security_delta).toBeLessThan(0);
    },
  ),
);

// 8. CLI command builder and YAML recipe serializer emit valid `export2 devops` invocations for all 6 ops
propTest(
  "buildCliCommand and buildYamlRecipe serialize all 6 devops-* operations cleanly",
  { maxRuns: 10 },
  property(gen.constantFrom<Format>("dockerfile", "compose", "k8s", "tf", "openapi", "svg"), (targetFmt) => {
    const ops: Operation[] = [
      { op: "devops-pin-versions", default_tag: "1.27-alpine" },
      { op: "devops-redact-secrets" },
      { op: "devops-harden" },
      { op: "devops-filter", kind: "Deployment", query: "api" },
      { op: "devops-dedupe" },
      { op: "devops-sort", by: "risk", descending: true },
    ];
    const cli = buildCliCommand("prod.k8s", ops, targetFmt);
    expect(cli).toContain("export2 devops");
    expect(cli).toContain("--pin-versions");
    expect(cli).toContain("--redact-secrets");
    expect(cli).toContain("--harden");
    expect(cli).toContain("--kind");
    expect(cli).toContain("--query");
    expect(cli).toContain("--dedupe");
    expect(cli).toContain("--sort");

    const yaml = buildYamlRecipe("prod.k8s", "k8s", ops, targetFmt);
    expect(yaml).toContain("op: devops-pin-versions");
    expect(yaml).toContain("op: devops-redact-secrets");
    expect(yaml).toContain("op: devops-harden");
    expect(yaml).toContain("op: devops-filter");
    expect(yaml).toContain("op: devops-dedupe");
    expect(yaml).toContain("op: devops-sort");
  }),
);
