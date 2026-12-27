import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { ArchiveInfo, Format, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const b64ToUtf8 = (b64: string) => Buffer.from(b64, "base64").toString("utf8");

const ARCHIVE_SAMPLE_IDS = [
  "sample-zip",
  "sample-tar",
  "sample-targz",
  "sample-gzip",
  "sample-cpio",
  "sample-ar",
  "sample-deb",
  "sample-whl",
  "sample-jar",
] as const;

const PURE_MULTI_FORMATS: Format[] = ["zip", "tar", "tar.gz", "cpio", "ar", "deb"];

// 1. All 9 built-in Desktop Studio archive/package fixtures inspect with kind='archive' and render treemap PNG
propTest(
  "All 9 built-in Desktop Studio archive and package fixtures inspect cleanly and render PNG preview",
  { maxRuns: 18 },
  property(gen.constantFrom(...ARCHIVE_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId);
    expect(sample).toBeDefined();
    const res = callWasm<{
      inspection: { kind: string; archive?: ArchiveInfo | null };
      previewPngBase64?: string | null;
    }>("export2_inspect", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
    });
    expect(res.inspection.kind).toBe("archive");
    expect(res.inspection.archive?.entry_count).toBeGreaterThan(0);
    expect(res.inspection.archive?.root_sha256.length).toBe(64);
    expect(Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32)).toBe(true);
  }),
);

// 2. Lossless Merkle root_sha256 parity across ZIP, TAR, TAR.GZ, CPIO, AR, and DEB cross-conversion
propTest(
  "Archive cross-conversion across ZIP, TAR, TAR.GZ, CPIO, AR, and DEB preserves exact Merkle root_sha256",
  { maxRuns: 18 },
  property(
    gen.constantFrom<Format>("zip", "tar", "tar.gz", "cpio", "ar", "deb"),
    gen.constantFrom<Format>(...PURE_MULTI_FORMATS),
    (srcFmt, dstFmt) => {
      const sampleId = srcFmt === "tar.gz" ? "sample-targz" : `sample-${srcFmt}`;
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      // Normalize source first so junk/dups are clean and comparable
      const clean = callWasm<{
        outputBase64: string;
        after: { archive?: ArchiveInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [
          { op: "archive-filter", include: [], exclude: [], strip_junk: true },
          { op: "archive-normalize", sort_entries: true, zero_timestamps: true, sanitize_paths: true },
        ],
        targetFormat: srcFmt,
      });
      const rootBefore = clean.after.archive?.root_sha256;
      expect(rootBefore?.length).toBe(64);

      const conv = callWasm<{
        outputBase64: string;
        outputFormat: Format;
        after: { archive?: ArchiveInfo | null };
      }>("export2_process", {
        bytesBase64: clean.outputBase64,
        fileName: `clean.${srcFmt}`,
        ops: [],
        targetFormat: dstFmt,
      });
      expect(conv.outputFormat).toBe(dstFmt);
      expect(conv.after.archive?.root_sha256).toBe(rootBefore);
    },
  ),
);

// 3. Reproducible normalization produces byte-identical archives on repeated runs
propTest(
  "archive-normalize produces byte-identical deterministic outputs across ZIP, TAR, TAR.GZ, CPIO, and AR",
  { maxRuns: 15 },
  property(gen.constantFrom<Format>("zip", "tar", "tar.gz", "cpio", "ar"), (targetFmt) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-zip")!;
    const ops: Operation[] = [
      { op: "archive-filter", include: [], exclude: [], strip_junk: true },
      { op: "archive-dedupe", by_content: true },
      { op: "archive-normalize", sort_entries: true, zero_timestamps: true, sanitize_paths: true },
      { op: "archive-recompress", level: 6 },
    ];
    const run1 = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops,
      targetFormat: targetFmt,
    });
    const run2 = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops,
      targetFormat: targetFmt,
    });
    expect(run1.outputBase64).toBe(run2.outputBase64);
  }),
);

// 4. Package metadata preservation on DEB, WHL, and JAR fixtures
propTest(
  "DEB, WHL, and JAR fixtures expose package name, version, and metadata and roundtrip cleanly",
  { maxRuns: 12 },
  property(gen.constantFrom<"sample-deb" | "sample-whl" | "sample-jar">("sample-deb", "sample-whl", "sample-jar"), (id) => {
    const sample = getSampleAssets().find((s) => s.id === id)!;
    const insp = callWasm<{ inspection: { format: Format; archive?: ArchiveInfo | null } }>("export2_inspect", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
    });
    expect(Boolean(insp.inspection.archive?.package_name)).toBe(true);
    expect(Boolean(insp.inspection.archive?.package_version)).toBe(true);

    const roundtrip = callWasm<{ after: { archive?: ArchiveInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "archive-manifest", include_sha256: true }],
      targetFormat: insp.inspection.format,
    });
    expect(roundtrip.after.archive?.entries.some((e) => e.path.endsWith("export2-manifest.json"))).toBe(true);
  }),
);

// 5. archive-strip-prefix, archive-add-prefix, and archive-flatten enforce exact path invariants
propTest(
  "archive-add-prefix, archive-strip-prefix, and archive-flatten preserve entry count and enforce path layout",
  { maxRuns: 18 },
  property(
    gen.constantFrom("v1", "release-2026", "bundle"),
    gen.constantFrom<string | null>(null, "__", "-"),
    (prefix, sep) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-tar")!;
      const added = callWasm<{
        outputBase64: string;
        after: { archive?: ArchiveInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [{ op: "archive-add-prefix", prefix }],
        targetFormat: "tar",
      });
      expect(added.after.archive?.entries.every((e) => e.path.startsWith(`${prefix}/`))).toBe(true);

      const stripped = callWasm<{
        outputBase64: string;
        after: { archive?: ArchiveInfo | null };
      }>("export2_process", {
        bytesBase64: added.outputBase64,
        fileName: "prefixed.tar",
        ops: [{ op: "archive-strip-prefix", prefix, levels: 1 }],
        targetFormat: "tar",
      });
      expect(stripped.after.archive?.entries.every((e) => !e.path.startsWith(`${prefix}/`))).toBe(true);

      const flat = callWasm<{
        after: { archive?: ArchiveInfo | null };
      }>("export2_process", {
        bytesBase64: added.outputBase64,
        fileName: "prefixed.tar",
        ops: [{ op: "archive-flatten", separator: sep }],
        targetFormat: "zip",
      });
      expect(flat.after.archive?.entries.every((e) => !e.path.includes("/"))).toBe(true);
      expect(flat.after.archive?.entry_count).toBe(added.after.archive?.entry_count);
    },
  ),
);

// 6. Visual treemap SVG, PNG, JSON, CSV, Markdown, and HTML exports succeed for all archive formats
propTest(
  "Archive visual and structured exports (SVG treemap, PNG, JSON, CSV, Markdown, HTML) are well-formed",
  { maxRuns: 18 },
  property(
    gen.constantFrom<Format>("svg", "png", "jsondata", "csv", "markdown", "html"),
    (targetFmt) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-targz")!;
      const res = callWasm<{ outputBase64: string; outputFormat: Format }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [],
        targetFormat: targetFmt,
      });
      expect(res.outputFormat).toBe(targetFmt);
      if (targetFmt === "svg") {
        const txt = b64ToUtf8(res.outputBase64);
        expect(txt).toContain('id="archive-treemap"');
        expect(txt).toContain('id="archive-tree"');
      } else if (targetFmt === "jsondata") {
        const parsed = JSON.parse(b64ToUtf8(res.outputBase64)) as { root_sha256: string; entries: unknown[] };
        expect(parsed.root_sha256.length).toBe(64);
        expect(parsed.entries.length).toBeGreaterThan(0);
      } else if (targetFmt === "csv") {
        expect(b64ToUtf8(res.outputBase64)).toContain("path,size,mode,mtime,type,ext,sha256");
      } else if (targetFmt === "markdown") {
        expect(b64ToUtf8(res.outputBase64)).toContain("## Entries");
      } else if (targetFmt === "html") {
        expect(b64ToUtf8(res.outputBase64)).toContain("<svg");
      } else if (targetFmt === "png") {
        expect(res.outputBase64.startsWith("iVBORw0KGgo")).toBe(true);
      }
    },
  ),
);

// 7. archive_merge combines mixed archive containers and explode unpacks sanitized files + manifest
propTest(
  "export2_archive_merge combines mixed containers and export2_explode emits sanitized entries plus manifest",
  { maxRuns: 12 },
  property(gen.constantFrom<Format>("zip", "tar", "tar.gz", "cpio"), (mergeTarget) => {
    const zip = getSampleAssets().find((s) => s.id === "sample-tar")!;
    const cpio = getSampleAssets().find((s) => s.id === "sample-cpio")!;
    const merged = callWasm<{
      format: Format;
      outputBase64: string;
      entryCount: number;
      previewPngBase64?: string | null;
      rootSha256: string;
    }>("export2_archive_merge", {
      items: [
        { name: zip.name, bytesBase64: zip.bytesBase64 },
        { name: cpio.name, bytesBase64: cpio.bytesBase64 },
      ],
      targetFormat: mergeTarget,
    });
    expect(merged.format).toBe(mergeTarget);
    expect(merged.entryCount).toBeGreaterThanOrEqual(6);
    expect(merged.rootSha256.length).toBe(64);
    expect(Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32)).toBe(true);

    const exploded = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: merged.outputBase64,
      fileName: `merged.${mergeTarget}`,
    });
    expect(exploded.receipt.file_count).toBeGreaterThanOrEqual(7); // 6+ files + archive-manifest.json
  }),
);

// 8. Adversarial and malformed archive bytes never panic or trap export2-wasm
propTest(
  "adversarial and truncated archive bytes across all 9 extensions never trap export2-wasm",
  { maxRuns: 45 },
  property(
    gen.constantFrom("zip", "tar", "tar.gz", "gz", "cpio", "ar", "deb", "whl", "jar"),
    gen.constantFrom("", "PK\x03\x04", "\x1f\x8b\x08\x00", "!<arch>\n", "070701", "070707"),
    gen.string({ minLength: 0, maxLength: 320 }),
    (ext, magicPrefix, junk) => {
      const b64 = Buffer.from(magicPrefix + junk, "latin1").toString("base64");
      try {
        callWasm("export2_inspect", { bytesBase64: b64, fileName: `fuzz.${ext}` });
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        expect(msg).not.toContain("unreachable");
        expect(msg).not.toContain("RuntimeError");
      }
      // Also check policy check auto-fix on OS junk archive
      const sample = getSampleAssets().find((s) => s.id === "sample-zip")!;
      const chk = callWasm<{ results: { fixed: boolean; violations: unknown[] }[] }>("export2_check", {
        items: [{ name: sample.name, bytesBase64: sample.bytesBase64 }],
        policy: { forbid_archive_junk: true, forbid_unsafe_archive_paths: true },
        fix: true,
      });
      expect(chk.results[0].fixed).toBe(true);
      expect(chk.results[0].violations.length).toBe(0);
    },
  ),
);

// 9. CLI & YAML recipe serializer support all 8 Wave 16 archive operations
propTest(
  "buildCliCommand and buildYamlRecipe serialize every Wave 16 archive operation cleanly",
  { maxRuns: 10 },
  property(gen.constantFrom<Format>("zip", "tar.gz", "cpio", "deb", "whl", "jar"), (target) => {
    const ops: Operation[] = [
      { op: "archive-filter", include: ["*.json"], exclude: ["*.tmp"], strip_junk: true },
      { op: "archive-strip-prefix", prefix: "release", levels: 1 },
      { op: "archive-add-prefix", prefix: "dist" },
      { op: "archive-dedupe", by_content: true },
      { op: "archive-normalize", sort_entries: true, zero_timestamps: true, sanitize_paths: true },
      { op: "archive-recompress", level: 9 },
      { op: "archive-flatten", separator: "__" },
      { op: "archive-manifest", include_sha256: true },
    ];
    const cli = buildCliCommand("bundle.zip", ops, target);
    expect(cli).toContain("export2 archive ");
    expect(cli).toContain("--strip-junk");
    expect(cli).toContain("--strip-prefix");
    expect(cli).toContain("--add-prefix");
    expect(cli).toContain("--dedupe-content");
    expect(cli).toContain("--normalize");
    expect(cli).toContain("--level 9");
    expect(cli).toContain("--flatten-sep");
    expect(cli).toContain("--manifest");

    const yaml = buildYamlRecipe("Archive Release", "zip", ops, target);
    expect(yaml).toContain("op: archive-filter");
    expect(yaml).toContain("op: archive-normalize");
    expect(yaml).toContain("op: archive-manifest");
    expect(utf8ToB64(yaml).length).toBeGreaterThan(20);
  }),
);

// 10. Wave 16 Polish: archive-rename, archive-chmod, CycloneDX SBOM manifest, security bar & cross-format export2_diff
propTest(
  "archive-rename and archive-chmod enforce exact permissions and export2_diff reports entry-level SHA-256 deltas",
  { maxRuns: 15 },
  property(
    gen.constantFrom<Format>("zip", "tar", "tar.gz"),
    gen.constantFrom("v2/", "dist/"),
    (targetFmt, newPrefix) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-tar")!;
      const mutated = callWasm<{
        outputBase64: string;
        after: { archive?: ArchiveInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [
          { op: "archive-rename", from: "app/", to: newPrefix },
          { op: "archive-chmod", pattern: "*.sh", mode: 0o755 },
          { op: "archive-manifest", include_sha256: true },
        ],
        targetFormat: targetFmt,
      });
      expect(mutated.after.archive?.executable_count).toBeGreaterThanOrEqual(1);
      expect(mutated.after.archive?.entries.some((e) => e.path === `${newPrefix}run.sh` && e.mode === "0755")).toBe(true);

      // Cross-format archive structural diff
      const diffRes = callWasm<{
        diff: {
          archive_diff?: {
            added_entries: string[];
            removed_entries: string[];
            modified_entries: string[];
            unchanged_count: number;
            root_hash_matches: boolean;
          } | null;
        };
      }>("export2_diff", {
        beforeBase64: sample.bytesBase64,
        afterBase64: mutated.outputBase64,
        beforeName: sample.name,
        afterName: `mutated.${targetFmt}`,
      });
      const ad = diffRes.diff.archive_diff;
      expect(ad).toBeDefined();
      expect(ad?.root_hash_matches).toBe(false);
      expect(ad?.added_entries).toContain(`${newPrefix}run.sh`);
      expect(ad?.added_entries).toContain("export2-manifest.json");
      expect(ad?.removed_entries).toContain("app/run.sh");

      // Treemap SVG includes archive-security-bar
      const svgRes = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: mutated.outputBase64,
        fileName: `mutated.${targetFmt}`,
        ops: [],
        targetFormat: "svg",
      });
      expect(b64ToUtf8(svgRes.outputBase64)).toContain('id="archive-security-bar"');
    },
  ),
);

// 11. Wave 16 Polish: export2_check auto-fixes archive-executables and validates CLI/YAML for rename + chmod
propTest(
  "export2_check strips executable permission bits via auto-fix and CLI/YAML serialize rename and chmod",
  { maxRuns: 10 },
  property(gen.constantFrom<"sample-tar" | "sample-cpio" | "sample-deb">("sample-tar", "sample-cpio", "sample-deb"), (id) => {
    const sample = getSampleAssets().find((s) => s.id === id)!;
    const chk = callWasm<{
      results: { fixed: boolean; violations: { code: string }[] }[];
    }>("export2_check", {
      items: [{ name: sample.name, bytesBase64: sample.bytesBase64 }],
      policy: { forbid_archive_executables: true },
      fix: true,
    });
    expect(chk.results[0].fixed).toBe(true);
    expect(chk.results[0].violations.length).toBe(0);

    const ops: Operation[] = [
      { op: "archive-rename", from: "app/", to: "dist/" },
      { op: "archive-chmod", pattern: "*.sh", mode: 0o755 },
    ];
    const cli = buildCliCommand(sample.name, ops, "tar.gz");
    expect(cli).toContain("--rename");
    expect(cli).toContain("--chmod 755");
    expect(cli).toContain("--chmod-pattern");
    const yaml = buildYamlRecipe("Polish Archive", "tar", ops, "tar.gz");
    expect(yaml).toContain("op: archive-rename");
    expect(yaml).toContain("op: archive-chmod");
  }),
);
