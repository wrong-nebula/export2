import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { DocumentInfo, Format, Operation } from "../src/types";
import { bytesToB64, callWasm, utf8ToB64 } from "./wasmHarness";

const DOC_FORMATS: Format[] = ["pdf", "markdown", "docx", "pptx", "epub", "rtf"];

// 1. Cross-converting Markdown across all 6 document formats + HTML/SVG/PNG preserves text & structure
propTest(
  "Markdown cross-converts cleanly across PDF, DOCX, PPTX, EPUB 3.0, RTF, HTML, SVG, and PNG",
  { maxRuns: 50 },
  property(
    gen.constantFrom<Format>("pdf", "docx", "pptx", "epub", "rtf", "html", "svg", "png"),
    gen.constantFrom("Launch Handbook", "Q4 Architecture Review", "Field Notes & Specs"),
    (target, title) => {
      const md = `# ${title}\n\nDeterministic local publishing in pure Rust.\n\n- Fast\n- Private\n\n---\n\n## Page Two\n\nSecond section content here.\n`;
      const out = callWasm<{
        outputBase64: string;
        outputFormat: Format;
        previewPngBase64?: string | null;
        after: { format: Format; document?: DocumentInfo | null };
      }>("export2_process", {
        bytesBase64: utf8ToB64(md),
        fileName: "guide.md",
        ops: [],
        targetFormat: target,
      });
      expect(out.outputFormat).toBe(target);
      expect(out.outputBase64.length).toBeGreaterThan(32);

      if (DOC_FORMATS.includes(target)) {
        expect(out.previewPngBase64?.length ?? 0).toBeGreaterThan(40);
        const reinsp = callWasm<{
          inspection: { format: Format; document?: DocumentInfo | null };
        }>("export2_inspect", {
          bytesBase64: out.outputBase64,
          fileName: `out.${target === "markdown" ? "md" : target}`,
        });
        expect(reinsp.inspection.format).toBe(target);
        expect(reinsp.inspection.document?.page_count ?? 0).toBeGreaterThanOrEqual(1);
        expect(reinsp.inspection.document?.word_count ?? 0).toBeGreaterThanOrEqual(5);
      }
    },
  ),
);

// 2. DocPageRange, DocWatermark, and DocStripMetadata invariants on multi-page documents
propTest(
  "doc-page-range, doc-watermark, and doc-strip-metadata produce valid sliced & watermarked PDFs",
  { maxRuns: 45 },
  property(
    gen.int({ min: 1, max: 3 }),
    gen.constantFrom("CONFIDENTIAL", "DRAFT COPY", "INTERNAL REVIEW"),
    gen.int({ min: 10, max: 90 }).map((n) => n / 100),
    (pageIdx, wmText, opacity) => {
      const sampleMd = getSampleAssets().find((s) => s.id === "sample-md")!;
      const res = callWasm<{
        outputBase64: string;
        after: { document?: DocumentInfo | null };
      }>("export2_process", {
        bytesBase64: sampleMd.bytesBase64,
        fileName: "product-handbook.md",
        ops: [
          { op: "doc-page-range", start: pageIdx, end: pageIdx },
          { op: "doc-watermark", text: wmText, opacity, angle_deg: 35, color: "#64748b" },
          { op: "doc-strip-metadata" },
        ] satisfies Operation[],
        targetFormat: "pdf",
      });
      const pdfStr = Buffer.from(res.outputBase64, "base64").toString("latin1");
      expect(pdfStr.startsWith("%PDF-1.4")).toBe(true);
      expect(pdfStr).toContain(wmText);
      expect(res.after.document?.page_count).toBe(1);
      expect(res.after.document?.author ?? null).toBeNull();
    },
  ),
);

// 3. Explode on PPTX, DOCX, EPUB, and PDF always emits a valid ZIP with receipt + content.md
propTest(
  "export2_explode splits PPTX, DOCX, EPUB, and PDF into markdown content and SHA-256 receipt",
  { maxRuns: 30 },
  property(gen.constantFrom<Format>("pptx", "docx", "epub", "pdf"), (docFmt) => {
    const sampleMd = getSampleAssets().find((s) => s.id === "sample-md")!;
    const converted = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sampleMd.bytesBase64,
      fileName: "handbook.md",
      ops: [],
      targetFormat: docFmt,
    });
    const exploded = callWasm<{
      sourceFormat: Format;
      zipBase64: string;
      receipt: { file_count: number; files: { path: string; sha256: string }[] };
    }>("export2_explode", {
      bytesBase64: converted.outputBase64,
      fileName: `handbook.${docFmt}`,
    });
    expect(exploded.sourceFormat).toBe(docFmt);
    expect(exploded.receipt.file_count).toBeGreaterThanOrEqual(1);
    expect(exploded.receipt.files.some((f) => f.path.endsWith("content.md"))).toBe(true);
    for (const f of exploded.receipt.files) {
      expect(f.sha256.length).toBe(64);
    }
  }),
);

// 4. Adversarial malformed PDF / DOCX / PPTX / EPUB / RTF inputs never trap WASM
propTest(
  "malformed PDF, DOCX, PPTX, EPUB, and RTF payloads fail cleanly without trapping WASM",
  { maxRuns: 80 },
  property(
    gen.constantFrom("bad.pdf", "bad.docx", "bad.pptx", "bad.epub", "bad.rtf"),
    gen.array(gen.int({ min: 0, max: 255 }), { minLength: 4, maxLength: 96 }),
    (fileName, rawBytes) => {
      const buf = new Uint8Array(rawBytes);
      if (fileName.endsWith(".pdf") && buf.length >= 8) {
        buf.set(Buffer.from("%PDF-1.7"), 0);
      } else if (fileName.endsWith(".rtf") && buf.length >= 6) {
        buf.set(Buffer.from("{\\rtf1"), 0);
      } else if (buf.length >= 4) {
        buf.set([0x50, 0x4b, 0x03, 0x04], 0);
      }
      try {
        callWasm("export2_inspect", {
          bytesBase64: bytesToB64(buf),
          fileName,
        });
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        expect(msg.toLowerCase()).not.toContain("unreachable");
        expect(msg.toLowerCase()).not.toContain("out of bounds");
      }
    },
  ),
);

// 5. buildCliCommand & buildYamlRecipe parity for `export2 doc`
propTest(
  "buildCliCommand emits strictly valid `export2 doc` flags and buildYamlRecipe serializes doc ops",
  { maxRuns: 40 },
  property(
    gen.constantFrom("CONFIDENTIAL: DO NOT SHARE", "DRAFT", "123"),
    gen.constantFrom<Format>("pdf", "epub", "docx", "pptx", "markdown", "rtf"),
    (wmText, target) => {
      const ops: Operation[] = [
        { op: "doc-page-range", start: 1, end: 2 },
        { op: "doc-watermark", text: wmText, opacity: 0.3, angle_deg: 45, color: "#64748b" },
        { op: "doc-compress-images", max_width: 1200, quality: 72 },
        { op: "doc-strip-metadata" },
      ];
      const cmd = buildCliCommand("deck.pptx", ops, target, 85);
      expect(cmd).toContain("export2 doc ");
      expect(cmd).toContain("--pages ");
      expect(cmd).toContain("--watermark ");
      expect(cmd).toContain("--compress-images");
      expect(cmd).toContain("--strip-metadata");

      const yaml = buildYamlRecipe("Publish Deck", "pptx", ops, target, 85);
      expect(yaml).toContain("op: doc-page-range");
      expect(yaml).toContain("op: doc-watermark");
      expect(yaml).toContain("op: doc-compress-images");
      expect(yaml).toContain("op: doc-strip-metadata");
    },
  ),
);
