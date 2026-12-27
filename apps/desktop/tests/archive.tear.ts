import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { getSampleAssets } from "../src/samples";
import type { ArchiveInfo, Format, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const ARCHIVE_TARGETS: Format[] = [
  "zip",
  "tar",
  "tar.gz",
  "gzip",
  "cpio",
  "ar",
  "deb",
  "whl",
  "jar",
];

function extForArchive(fmt: Format): string {
  if (fmt === "gzip") return "gz";
  return fmt;
}

class ArchiveHost {
  format: Format = "zip";
  bytesBase64: string;
  entryCount = 2;
  rootSha256 = "";

  constructor() {
    this.bytesBase64 = "";
    this.resetArchive();
  }

  resetArchive(): { format: Format; entryCount: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-tar")!;
    const clean = callWasm<{
      outputBase64: string;
      after: { archive?: ArchiveInfo | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [
        { op: "archive-normalize", sort_entries: true, zero_timestamps: true, sanitize_paths: true },
      ],
      targetFormat: "zip",
    });
    this.format = "zip";
    this.bytesBase64 = clean.outputBase64;
    this.entryCount = clean.after.archive?.entry_count ?? 0;
    this.rootSha256 = clean.after.archive?.root_sha256 ?? "";
    return { format: this.format, entryCount: this.entryCount };
  }

  convert(target: Format): { format: Format; entryCount: number; hasPreview: boolean } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { archive?: ArchiveInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `bundle.${extForArchive(this.format)}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.entryCount = res.after.archive?.entry_count ?? 0;
    this.rootSha256 = res.after.archive?.root_sha256 ?? "";
    return {
      format: res.outputFormat,
      entryCount: this.entryCount,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  normalizeAndManifest(): { entryCount: number; unsafeCount: number } {
    const ops: Operation[] = [
      { op: "archive-filter", include: [], exclude: [], strip_junk: true },
      { op: "archive-dedupe", by_content: false },
      { op: "archive-normalize", sort_entries: true, zero_timestamps: true, sanitize_paths: true },
      { op: "archive-manifest", include_sha256: true },
    ];
    const res = callWasm<{
      outputBase64: string;
      after: { archive?: ArchiveInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `bundle.${extForArchive(this.format)}`,
      ops,
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.entryCount = res.after.archive?.entry_count ?? 0;
    this.rootSha256 = res.after.archive?.root_sha256 ?? "";
    return {
      entryCount: this.entryCount,
      unsafeCount: res.after.archive?.unsafe_paths.length ?? 0,
    };
  }

  renderTreemap(): { hasTreemap: boolean } {
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `bundle.${extForArchive(this.format)}`,
      ops: [],
      targetFormat: "svg",
    });
    const svg = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return { hasTreemap: svg.includes('id="archive-treemap"') && svg.includes('id="archive-tree"') };
  }

  mergeArchives(): { entryCount: number; hasPreview: boolean } {
    const ext = extForArchive(this.format);
    const other = getSampleAssets().find((s) => s.id === "sample-cpio")!;
    const merged = callWasm<{
      entryCount: number;
      previewPngBase64?: string | null;
    }>("export2_archive_merge", {
      items: [
        { name: `left.${ext}`, bytesBase64: this.bytesBase64 },
        { name: other.name, bytesBase64: other.bytesBase64 },
      ],
      targetFormat: "tar.gz",
    });
    return {
      entryCount: merged.entryCount,
      hasPreview: Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32),
    };
  }

  explodeArchive(): { fileCount: number } {
    const ext = extForArchive(this.format);
    const exp = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: this.bytesBase64,
      fileName: `bundle.${ext}`,
    });
    return { fileCount: exp.receipt.file_count };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "normalize" }
  | { op: "treemap" }
  | { op: "merge" }
  | { op: "explode" };

const sut = host({
  open: () => new ArchiveHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.resetArchive();
      case "convert":
        return app.convert(a.target);
      case "normalize":
        return app.normalizeAndManifest();
      case "treemap":
        return app.renderTreemap();
      case "merge":
        return app.mergeArchives();
      case "explode":
        return app.explodeArchive();
    }
  },
  observe: (app) => ({
    format: app.format,
    entryCount: app.entryCount,
    rootSha256: app.rootSha256,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-archives-packages-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "normalize" }, 2),
      choice<Act>({ op: "treemap" }, 1),
      choice<Act>({ op: "merge" }, 1),
      choice<Act>({ op: "explode" }, 1),
    ];
    for (const fmt of ARCHIVE_TARGETS) {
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
        "archive-format-preserved",
        `got ${r.format} expected ${sent.action.target}`,
      );
      assert(r.entryCount >= 1, "archive-nonempty-after-convert", `0 entries for ${r.format}`);
      assert(r.hasPreview, "archive-treemap-preview", `missing preview PNG for ${r.format}`);
    } else if (sent.action.op === "normalize") {
      const r = reply as { entryCount: number; unsafeCount: number };
      assert(r.entryCount >= 1, "archive-nonempty-after-normalize", "0 entries after normalize");
      assert(r.unsafeCount === 0, "archive-zero-unsafe-paths", `unsafeCount=${r.unsafeCount}`);
    } else if (sent.action.op === "treemap") {
      const r = reply as { hasTreemap: boolean };
      assert(r.hasTreemap, "archive-svg-treemap", "missing archive-treemap / archive-tree SVG IDs");
    } else if (sent.action.op === "merge") {
      const r = reply as { entryCount: number; hasPreview: boolean };
      assert(r.entryCount >= 3, "archive-merge-entries", `got ${r.entryCount} entries`);
      assert(r.hasPreview, "archive-merge-preview", "missing merge preview PNG");
    } else if (sent.action.op === "explode") {
      const r = reply as { fileCount: number };
      assert(r.fileCount >= 2, "archive-explode-files", `got ${r.fileCount} files`);
    }
  },
  check(w) {
    assert(
      w.snapshots.sut.entryCount >= 1,
      "archive-live-entries",
      `expected >= 1 entry in ${w.snapshots.sut.format}`,
    );
    assert(
      w.snapshots.sut.rootSha256.length === 64,
      "archive-valid-root-sha256",
      `invalid root_sha256 length=${w.snapshots.sut.rootSha256.length}`,
    );
    w.collect(w.snapshots.sut.format, "archive-format");
  },
});
