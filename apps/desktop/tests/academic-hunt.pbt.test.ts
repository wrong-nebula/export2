import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const ACAD_SAMPLE_IDS = [
  "sample-bib",
  "sample-tex",
  "sample-ttl",
  "sample-graphml",
] as const;

const BIB_FORMATS: Format[] = ["bib", "ris", "csljson", "enw"];
const ALL_ACAD_FORMATS: Format[] = [
  "bib",
  "ris",
  "csljson",
  "enw",
  "tex",
  "org",
  "ttl",
  "jsonld",
  "graphml",
];

function utf8ToB64(text: string): string {
  return Buffer.from(text, "utf8").toString("base64");
}

// 1. All built-in Academic & Knowledge Graph samples inspect cleanly and render PNG preview
propTest(
  "All built-in Academic & Knowledge Graph fixtures inspect cleanly and render PNG preview",
  { maxRuns: 12 },
  property(gen.constantFrom(...ACAD_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId);
    expect(sample).toBeDefined();
    const res = callWasm<{
      inspection: {
        kind: string;
        academic?: { citation_count: number; triple_count: number; node_count: number } | null;
      };
      previewPngBase64: string | null;
    }>("export2_inspect", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
    });
    expect(res.inspection.kind).toBe("academic");
    expect(res.inspection.academic).toBeDefined();
    expect(res.inspection.academic!.node_count).toBeGreaterThanOrEqual(1);
    expect(res.previewPngBase64).toBeTruthy();
  }),
);

// 2. Cross-conversion across all 9 Academic & Knowledge Graph formats produces valid inspectable output
propTest(
  "Cross-conversion across BibTeX, RIS, CSL-JSON, EndNote, LaTeX, Org-mode, Turtle, JSON-LD, and GraphML succeeds",
  { maxRuns: 18 },
  property(gen.constantFrom(...ALL_ACAD_FORMATS), (targetFormat) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-bib")!;
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      after: { academic?: { node_count: number; triple_count: number } | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "acad-dedupe" }, { op: "acad-normalize" }],
      targetFormat,
    });
    expect(res.outputFormat).toBe(targetFormat);
    expect(res.after.academic).toBeDefined();
    expect(res.after.academic!.node_count).toBeGreaterThanOrEqual(2);
  }),
);

// 3. Dedupe + Normalize across bibliography formats preserves exact 2 unique citations and strips DOI URL prefixes
propTest(
  "Dedupe and normalize preserve exact unique citation count and strip DOI URL prefixes across bibliography formats",
  { maxRuns: 12 },
  property(gen.constantFrom(...BIB_FORMATS), (targetFormat) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-bib")!;
    const res = callWasm<{
      outputBase64: string;
      after: { academic?: { citation_count: number; validation_warnings: string[] } | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "acad-dedupe" }, { op: "acad-normalize" }],
      targetFormat,
    });
    expect(res.after.academic!.citation_count).toBe(2);
    expect(res.after.academic!.validation_warnings.length).toBe(0);
    const decoded = Buffer.from(res.outputBase64, "base64").toString("utf8");
    expect(decoded).toContain("10.48550/arXiv.1706.03762");
    expect(decoded).not.toContain("https://doi.org/");
  }),
);

// 4. Double-blind author anonymization masks all original author names and ORCIDs
propTest(
  "acad-redact-authors masks author identities and ORCIDs across BibTeX, RIS, CSL-JSON, and Turtle",
  { maxRuns: 12 },
  property(gen.constantFrom<Format>("bib", "ris", "csljson", "ttl"), (targetFormat) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-bib")!;
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "acad-dedupe" }, { op: "acad-redact-authors" }],
      targetFormat,
    });
    const decoded = Buffer.from(res.outputBase64, "base64").toString("utf8");
    expect(decoded).toContain("Anonymous Author 1");
    expect(decoded).not.toContain("Vaswani");
    expect(decoded).not.toContain("LeCun");
    expect(decoded).not.toContain("0000-0002-1825-0097");
  }),
);

// 5. LaTeX draft stripping and policy auto-fix eliminate all draft markers and comments
propTest(
  "acad-strip-drafts and check --fix forbid_acad_drafts eliminate comments, todo macros, and draft sections",
  { maxRuns: 8 },
  property(gen.constantFrom<Format>("tex", "org"), (targetFormat) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-tex")!;
    const stripped = callWasm<{
      outputBase64: string;
      after: { academic?: { draft_markers: number; comments_count: number } | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "acad-strip-drafts" }],
      targetFormat,
    });
    expect(stripped.after.academic!.draft_markers).toBe(0);
    expect(stripped.after.academic!.comments_count).toBe(0);
    const txt = Buffer.from(stripped.outputBase64, "base64").toString("utf8");
    expect(txt).not.toContain("\\todo{");
    expect(txt).not.toContain("TODO Notes");

    const checked = callWasm<{
      results: { fixed: boolean; violations: { code: string }[] }[];
    }>("export2_check", {
      items: [{ name: sample.name, bytesBase64: sample.bytesBase64 }],
      policy: { forbid_hidden_layers: false, forbid_animations: false, forbid_acad_drafts: true },
      fix: true,
    });
    expect(checked.results[0].fixed).toBe(true);
    expect(checked.results[0].violations.length).toBe(0);
  }),
);

// 6. DOI, ORCID ISO 7064 MOD 11-2, ISBN-10/13, and ISSN checksum validation flags bad IDs
propTest(
  "forbid_acad_invalid_ids flags invalid DOI, ORCID MOD 11-2, ISBN, and ISSN checksums",
  { maxRuns: 8 },
  property(
    gen.constantFrom(
      { field: "doi", bad: "invalid-doi-string" },
      { field: "orcid", bad: "0000-0002-1825-0099" },
      { field: "isbn", bad: "978-0-262-03561-0" },
      { field: "issn", bad: "0028-0830" },
    ),
    ({ field, bad }) => {
      const bib = `@article{badref,\n  title = {Checksum Probe},\n  author = {Tester, A.},\n  year = {2025},\n  ${field} = {${bad}}\n}\n`;
      const checked = callWasm<{
        results: { violations: { code: string }[] }[];
      }>("export2_check", {
        items: [{ name: "bad.bib", bytesBase64: utf8ToB64(bib) }],
        policy: {
          forbid_hidden_layers: false,
          forbid_animations: false,
          forbid_acad_invalid_ids: true,
        },
        fix: false,
      });
      expect(checked.results[0].violations.some((v) => v.code === "acad-invalid-id")).toBe(true);
    },
  ),
);

// 7. Graph compaction prunes self-loops and orphan nodes on GraphML
propTest(
  "acad-compact-graph prunes self-loops and isolated orphan nodes on GraphML",
  { maxRuns: 8 },
  property(gen.constantFrom<Format>("graphml", "ttl", "jsonld"), (targetFormat) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-graphml")!;
    const res = callWasm<{
      after: { academic?: { node_count: number; edge_count: number } | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "acad-compact-graph" }],
      targetFormat,
    });
    expect(res.after.academic!.node_count).toBe(2);
    expect(res.after.academic!.edge_count).toBe(1);
  }),
);

// 8. SVG #acad-graph diagram + PNG raster + explode + merge_academic all succeed
propTest(
  "Academic SVG diagram, PNG render, explode, and export2_acad_merge work end-to-end",
  { maxRuns: 8 },
  property(gen.constantFrom<Format>("bib", "csljson", "ttl", "graphml"), (mergeTarget) => {
    const bib = getSampleAssets().find((s) => s.id === "sample-bib")!;
    const ttl = getSampleAssets().find((s) => s.id === "sample-ttl")!;

    const svg = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: bib.bytesBase64,
      fileName: bib.name,
      ops: [{ op: "acad-dedupe" }],
      targetFormat: "svg",
    });
    expect(Buffer.from(svg.outputBase64, "base64").toString("utf8")).toContain('id="acad-graph"');

    const merged = callWasm<{
      format: Format;
      citationCount: number;
      nodeCount: number;
      previewPngBase64: string | null;
    }>("export2_acad_merge", {
      items: [
        { name: bib.name, bytesBase64: bib.bytesBase64 },
        { name: ttl.name, bytesBase64: ttl.bytesBase64 },
      ],
      targetFormat: mergeTarget,
    });
    expect(merged.format).toBe(mergeTarget);
    expect(merged.nodeCount).toBeGreaterThanOrEqual(2);
    expect(merged.previewPngBase64).toBeTruthy();

    const exploded = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: bib.bytesBase64,
      fileName: bib.name,
    });
    expect(exploded.receipt.file_count).toBeGreaterThanOrEqual(3);
  }),
);

// 9. Cross-format AcademicDiff reports exact citation additions/removals
propTest(
  "export2_diff returns accurate academic_diff when filtering citations by year",
  { maxRuns: 8 },
  property(gen.constantFrom(2016, 2017), (minYear) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-bib")!;
    const filtered = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "acad-dedupe" }, { op: "acad-filter-year", min_year: minYear, max_year: null }],
      targetFormat: "csljson",
    });
    const diff = callWasm<{
      diff: { academic_diff?: { citations_removed: number } | null };
    }>("export2_diff", {
      beforeBase64: sample.bytesBase64,
      beforeName: sample.name,
      afterBase64: filtered.outputBase64,
      afterName: "filtered.csljson",
    });
    expect(diff.diff.academic_diff).toBeDefined();
    expect(diff.diff.academic_diff!.citations_removed).toBe(1);
  }),
);

// 10. CLI & YAML serializers cover all 8 Wave 22 academic operations
propTest(
  "CLI and YAML serializers emit valid export2 acad flags and recipe blocks",
  { maxRuns: 8 },
  property(gen.constantFrom("year", "author", "title", "key"), (sortBy) => {
    const ops: Operation[] = [
      { op: "acad-dedupe" },
      { op: "acad-normalize" },
      { op: "acad-strip-drafts" },
      { op: "acad-filter-year", min_year: 2015, max_year: 2026 },
      { op: "acad-filter-type", entry_type: "article" },
      { op: "acad-sort", by: sortBy, descending: true },
      { op: "acad-redact-authors" },
      { op: "acad-compact-graph" },
    ];
    const cli = buildCliCommand("refs.bib", ops, "csljson");
    expect(cli).toContain("export2 acad ");
    expect(cli).toContain("--dedupe");
    expect(cli).toContain("--normalize");
    expect(cli).toContain("--strip-drafts");
    expect(cli).toContain("--min-year 2015");
    expect(cli).toContain("--redact-authors");
    expect(cli).toContain("--compact-graph");

    const yaml = buildYamlRecipe("Academic Clean", "bib", ops, "csljson");
    expect(yaml).toContain("op: acad-dedupe");
    expect(yaml).toContain("op: acad-redact-authors");
    expect(yaml).toContain(`by: "${sortBy}"`);
  }),
);
