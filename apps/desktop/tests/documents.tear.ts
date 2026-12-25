import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import type { DocumentInfo, Format, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const DOC_TARGETS: Format[] = ["markdown", "pdf", "docx", "pptx", "epub", "rtf"];

class DocumentHost {
  format: Format = "markdown";
  bytesBase64: string;
  pages = 2;
  words = 14;

  constructor() {
    this.bytesBase64 = this.seedMarkdown();
  }

  private seedMarkdown(): string {
    return utf8ToB64(
      "# Launch Handbook\n\nDeterministic local document pipelines in pure Rust.\n\n---\n\n## Second Section\n\nMulti-page PDF, DOCX, PPTX, EPUB, and RTF.\n",
    );
  }

  reset(): { format: Format; pages: number; words: number } {
    this.format = "markdown";
    this.bytesBase64 = this.seedMarkdown();
    this.pages = 2;
    this.words = 14;
    return { format: this.format, pages: this.pages, words: this.words };
  }

  convert(target: Format): { format: Format; pages: number; words: number; hasPreview: boolean } {
    const ext = this.format === "markdown" ? "md" : this.format;
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { document?: DocumentInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `doc.${ext}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.pages = res.after.document?.page_count ?? 0;
    this.words = res.after.document?.word_count ?? 0;
    return {
      format: this.format,
      pages: this.pages,
      words: this.words,
      hasPreview: (res.previewPngBase64?.length ?? 0) > 40,
    };
  }

  sliceAndWatermark(text: string): { pages: number; authorStripped: boolean; hasWatermark: boolean } {
    const ext = this.format === "markdown" ? "md" : this.format;
    const res = callWasm<{
      outputBase64: string;
      after: { document?: DocumentInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `doc.${ext}`,
      ops: [
        { op: "doc-page-range", start: 1, end: 1 },
        { op: "doc-watermark", text, opacity: 0.25, angle_deg: 38, color: "#64748b" },
        { op: "doc-strip-metadata" },
      ] satisfies Operation[],
      targetFormat: "pdf",
    });
    this.format = "pdf";
    this.bytesBase64 = res.outputBase64;
    this.pages = res.after.document?.page_count ?? 0;
    this.words = res.after.document?.word_count ?? 0;
    const pdfStr = Buffer.from(res.outputBase64, "base64").toString("latin1");
    return {
      pages: this.pages,
      authorStripped: (res.after.document?.author ?? null) === null,
      hasWatermark: pdfStr.includes(text),
    };
  }

  inPlaceCompress(): { format: Format; valid: boolean } {
    const target = this.format === "docx" || this.format === "pptx" || this.format === "epub" ? this.format : "docx";
    if (this.format !== target) {
      this.convert(target);
    }
    const res = callWasm<{
      outputBase64: string;
      after: { format: Format; document?: DocumentInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `doc.${target}`,
      ops: [
        { op: "doc-compress-images", max_width: 1200, quality: 75 },
        { op: "doc-strip-metadata" },
      ] satisfies Operation[],
      targetFormat: target,
    });
    this.format = res.after.format;
    this.bytesBase64 = res.outputBase64;
    this.pages = res.after.document?.page_count ?? 0;
    this.words = res.after.document?.word_count ?? 0;
    return {
      format: this.format,
      valid: this.format === target && this.pages >= 1 && (res.after.document?.author ?? null) === null,
    };
  }

  mergeWithBrief(): { pageCount: number; hasPreview: boolean } {
    const ext = this.format === "markdown" ? "md" : this.format;
    const brief = utf8ToB64(
      "{\\rtf1\\ansi{\\info{\\title Appendix}{\\author Desk}}{\\b Appendix}\\par Additional release notes.\\par}",
    );
    const merged = callWasm<{
      outputBase64: string;
      previewPngBase64?: string | null;
      pageCount: number;
      wordCount: number;
    }>("export2_doc_merge", {
      items: [
        { name: `doc.${ext}`, bytesBase64: this.bytesBase64 },
        { name: "appendix.rtf", bytesBase64: brief },
      ],
    });
    this.format = "pdf";
    this.bytesBase64 = merged.outputBase64;
    this.pages = merged.pageCount;
    this.words = merged.wordCount;
    return {
      pageCount: merged.pageCount,
      hasPreview: (merged.previewPngBase64?.length ?? 0) > 100,
    };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "slice-watermark"; text: string }
  | { op: "compress-inplace" }
  | { op: "merge-pdf" };

const sut = host({
  open: () => new DocumentHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.reset();
      case "convert":
        return app.convert(a.target);
      case "slice-watermark":
        return app.sliceAndWatermark(a.text);
      case "compress-inplace":
        return app.inPlaceCompress();
      case "merge-pdf":
        return app.mergeWithBrief();
    }
  },
  observe: (app) => ({
    format: app.format,
    pages: app.pages,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-documents-publishing-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 2),
      choice<Act>({ op: "slice-watermark", text: "CONFIDENTIAL" }, 2),
      choice<Act>({ op: "slice-watermark", text: "DRAFT" }, 2),
      choice<Act>({ op: "compress-inplace" }, 2),
      choice<Act>({ op: "merge-pdf" }, 2),
    ];
    for (const fmt of DOC_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; pages: number; words: number; hasPreview: boolean };
      assert(r.format === sent.action.target, "doc-format-preserved", `got ${r.format} expected ${sent.action.target}`);
      assert(r.pages >= 1, "doc-pages-positive", `got ${r.pages} pages`);
      assert(r.words >= 3, "doc-words-preserved", `got ${r.words} words`);
      assert(r.hasPreview, "doc-preview-generated", `missing previewPngBase64 for ${r.format}`);
    }
    if (sent.action.op === "slice-watermark") {
      const r = reply as { pages: number; authorStripped: boolean; hasWatermark: boolean };
      assert(r.pages === 1, "doc-slice-single-page", `expected 1 page, got ${r.pages}`);
      assert(r.authorStripped, "doc-author-stripped", "author not stripped");
      assert(r.hasWatermark, "doc-watermark-stamped", `missing watermark ${sent.action.text}`);
    }
    if (sent.action.op === "compress-inplace") {
      const r = reply as { valid: boolean };
      assert(r.valid, "doc-inplace-compress-valid", "in-place compressed container invalid");
    }
    if (sent.action.op === "merge-pdf") {
      const r = reply as { pageCount: number; hasPreview: boolean };
      assert(r.pageCount >= 2, "doc-merge-pages", `expected >= 2 merged pages, got ${r.pageCount}`);
      assert(r.hasPreview, "doc-merge-preview", "merged PDF missing preview PNG");
    }
  },
  check(w) {
    w.collect(w.snapshots.sut.format, "doc-format");
  },
});
