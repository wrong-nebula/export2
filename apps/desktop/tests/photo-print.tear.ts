import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import type { Format, Operation, PhotoInfo } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const PHOTO_FORMATS: Format[] = ["png", "jpeg", "webp", "avif", "jxl", "dng", "tiff"];

class PhotoPrintHost {
  format: Format = "png";
  bytesBase64: string;
  width = 32;
  height = 24;
  lastArtist: string | null = null;
  lastCopyright: string | null = null;

  constructor() {
    this.bytesBase64 = this.seedPng();
  }

  private seedPng(): string {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="24" viewBox="0 0 32 24"><rect width="32" height="24" fill="#0f766e"/><circle cx="16" cy="12" r="8" fill="#f59e0b"/></svg>`;
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: utf8ToB64(svg),
      fileName: "seed.svg",
      ops: [],
      targetFormat: "png",
    });
    return res.outputBase64;
  }

  reset(): { format: Format; width: number; height: number } {
    this.format = "png";
    this.bytesBase64 = this.seedPng();
    this.width = 32;
    this.height = 24;
    this.lastArtist = null;
    this.lastCopyright = null;
    return { format: this.format, width: this.width, height: this.height };
  }

  transcode(target: Format): { format: Format; width: number; height: number } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      after: { width: number | null; height: number | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `photo.${this.format}`,
      ops: [],
      targetFormat: target,
      quality: 88,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.width = res.after.width ?? 0;
    this.height = res.after.height ?? 0;
    return { format: this.format, width: this.width, height: this.height };
  }

  develop(ev: number, temp: number): { width: number; height: number } {
    const res = callWasm<{
      outputBase64: string;
      after: { width: number | null; height: number | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `photo.${this.format}`,
      ops: [
        {
          op: "raw-develop",
          exposure_ev: ev,
          temperature: temp,
          tint: 0,
          highlights: -0.15,
          shadows: 0.2,
          vibrance: 0.15,
        },
        { op: "strip-gps" },
      ] satisfies Operation[],
      targetFormat: "png",
    });
    this.format = "png";
    this.bytesBase64 = res.outputBase64;
    this.width = res.after.width ?? 0;
    this.height = res.after.height ?? 0;
    return { width: this.width, height: this.height };
  }

  tagCopyright(
    target: "jpeg" | "png" | "dng",
    artist: string,
    copyright: string,
  ): { artist: string | null; copyright: string | null } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      after: { width: number | null; height: number | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `photo.${this.format}`,
      ops: [{ op: "copyright-tag", artist, copyright }] satisfies Operation[],
      targetFormat: target,
      quality: 90,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.width = res.after.width ?? this.width;
    this.height = res.after.height ?? this.height;
    const insp = callWasm<{ inspection: { photo?: PhotoInfo | null } }>("export2_inspect", {
      bytesBase64: this.bytesBase64,
      fileName: `tagged.${target}`,
    });
    this.lastArtist = insp.inspection.photo?.artist ?? null;
    this.lastCopyright = insp.inspection.photo?.copyright ?? null;
    return { artist: this.lastArtist, copyright: this.lastCopyright };
  }

  printPrepCmyk(target: "tiff" | "pdf"): {
    target: "tiff" | "pdf";
    cmykVerified: boolean;
    grewCanvas: boolean;
  } {
    const prevW = this.width;
    const prevH = this.height;
    const res = callWasm<{
      outputBase64: string;
      after: { width: number | null; height: number | null; photo?: PhotoInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `photo.${this.format}`,
      ops: [
        {
          op: "print-prep",
          dpi: 150,
          bleed_mm: 2.0,
          crop_marks: true,
          cmyk_softproof: true,
          ink_limit_pct: 300,
        },
      ] satisfies Operation[],
      targetFormat: target,
    });
    if (target === "tiff") {
      const insp = callWasm<{
        inspection: { width: number | null; height: number | null; photo?: PhotoInfo | null };
      }>("export2_inspect", {
        bytesBase64: res.outputBase64,
        fileName: "press.tiff",
      });
      const grewCanvas = (insp.inspection.width ?? 0) > prevW && (insp.inspection.height ?? 0) > prevH;
      const cmykVerified = insp.inspection.photo?.color_space === "CMYK";
      return { target, cmykVerified, grewCanvas };
    }
    const pdfStr = Buffer.from(res.outputBase64, "base64").toString("latin1");
    const cmykVerified =
      pdfStr.startsWith("%PDF-1.4") &&
      pdfStr.includes("/DeviceCMYK") &&
      pdfStr.includes("/BleedBox") &&
      pdfStr.includes("/TrimBox");
    return { target, cmykVerified, grewCanvas: true };
  }
}

type Act =
  | { op: "reset" }
  | { op: "transcode"; target: Format }
  | { op: "develop"; ev: number; temp: number }
  | { op: "tag-copyright"; target: "jpeg" | "png" | "dng"; artist: string; copyright: string }
  | { op: "print-prep"; target: "tiff" | "pdf" };

const sut = host({
  open: () => new PhotoPrintHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.reset();
      case "transcode":
        return app.transcode(a.target);
      case "develop":
        return app.develop(a.ev, a.temp);
      case "tag-copyright":
        return app.tagCopyright(a.target, a.artist, a.copyright);
      case "print-prep":
        return app.printPrepCmyk(a.target);
    }
  },
  observe: (app) => ({
    format: app.format,
    dims: `${app.width}x${app.height}`,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-photo-raw-print-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "develop", ev: 0.6, temp: 0.25 }, 2),
      choice<Act>({ op: "develop", ev: -0.5, temp: -0.25 }, 2),
      choice<Act>({ op: "tag-copyright", target: "jpeg", artist: "Studio North", copyright: "Copyright 2026 Studio" }, 2),
      choice<Act>({ op: "tag-copyright", target: "png", artist: "Alex Lens", copyright: "CC-BY-4.0" }, 2),
      choice<Act>({ op: "tag-copyright", target: "dng", artist: "Studio North", copyright: "Copyright 2026 Studio" }, 2),
      choice<Act>({ op: "print-prep", target: "tiff" }, 2),
      choice<Act>({ op: "print-prep", target: "pdf" }, 2),
    ];
    for (const fmt of PHOTO_FORMATS) {
      out.push(choice<Act>({ op: "transcode", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "transcode") {
      const r = reply as { format: Format; width: number; height: number };
      assert(r.format === sent.action.target, "photo-format-preserved", `got ${r.format} expected ${sent.action.target}`);
      assert(r.width === 32 && r.height === 24, "photo-dims-preserved", `got ${r.width}x${r.height}`);
    }
    if (sent.action.op === "develop") {
      const r = reply as { width: number; height: number };
      assert(r.width === 32 && r.height === 24, "develop-dims-preserved", `got ${r.width}x${r.height}`);
    }
    if (sent.action.op === "tag-copyright") {
      const r = reply as { artist: string | null; copyright: string | null };
      assert(
        r.artist === sent.action.artist && r.copyright === sent.action.copyright,
        "copyright-roundtrip-exact",
        `got artist=${r.artist} copyright=${r.copyright}`,
      );
    }
    if (sent.action.op === "print-prep") {
      const r = reply as { cmykVerified: boolean; grewCanvas: boolean };
      assert(r.cmykVerified, "cmyk-prepress-verified", `CMYK prepress failed for ${sent.action.target}`);
      assert(r.grewCanvas, "print-bleed-grew-canvas", `bleed/crop marks did not expand canvas`);
    }
  },
  check(w) {
    w.collect(w.snapshots.sut.format, "photo-format");
    w.collect(w.snapshots.sut.dims, "photo-dims");
  },
});
