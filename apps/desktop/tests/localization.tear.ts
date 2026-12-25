import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import type { Format, LocalizationInfo, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const LOC_TARGETS: Format[] = [
  "xcstrings",
  "strings",
  "android-xml",
  "arb",
  "po",
  "xliff",
  "properties",
  "ini",
  "env",
  "ics",
  "vcf",
];

function extFor(fmt: Format): string {
  if (fmt === "android-xml") return "android.xml";
  return fmt;
}

class LocalizationHost {
  format: Format = "xcstrings";
  bytesBase64: string;
  entries = 3;
  missing = 1;

  constructor() {
    this.bytesBase64 = this.seedCatalog();
  }

  private seedCatalog(): string {
    return utf8ToB64(
      JSON.stringify({
        sourceLanguage: "en",
        version: "1.0",
        strings: {
          "nav.home": {
            localizations: {
              en: { stringUnit: { state: "translated", value: "Home" } },
              fr: { stringUnit: { state: "translated", value: "Accueil" } },
            },
          },
          "welcome.user": {
            localizations: {
              en: { stringUnit: { state: "translated", value: "Hello %@!" } },
              fr: { stringUnit: { state: "new", value: "" } },
            },
          },
          "action.save": {
            localizations: {
              en: { stringUnit: { state: "translated", value: "Save" } },
              fr: { stringUnit: { state: "translated", value: "Enregistrer" } },
            },
          },
        },
      }),
    );
  }

  reset(): { format: Format; entries: number } {
    this.format = "xcstrings";
    this.bytesBase64 = this.seedCatalog();
    this.entries = 3;
    this.missing = 1;
    return { format: this.format, entries: this.entries };
  }

  convert(target: Format): { format: Format; entries: number; hasPreview: boolean } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { localization?: LocalizationInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `catalog.${extFor(this.format)}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.entries = res.after.localization?.entry_count ?? 0;
    this.missing = res.after.localization?.missing_translations ?? 0;
    return {
      format: this.format,
      entries: this.entries,
      hasPreview: (res.previewPngBase64?.length ?? 0) > 80,
    };
  }

  fillSortDedupe(): { entries: number; missing: number; dupes: number } {
    const res = callWasm<{
      outputBase64: string;
      after: { localization?: LocalizationInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `catalog.${extFor(this.format)}`,
      ops: [
        { op: "loc-dedupe-keys" },
        { op: "loc-fill-missing", fallback: null },
        { op: "loc-sort-keys", descending: false },
      ] satisfies Operation[],
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.entries = res.after.localization?.entry_count ?? 0;
    this.missing = res.after.localization?.missing_translations ?? 0;
    return {
      entries: this.entries,
      missing: this.missing,
      dupes: res.after.localization?.duplicate_keys ?? 0,
    };
  }

  normalizePlaceholders(style: string): { entries: number } {
    const res = callWasm<{
      outputBase64: string;
      after: { localization?: LocalizationInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `catalog.${extFor(this.format)}`,
      ops: [{ op: "loc-normalize-placeholders", style }] satisfies Operation[],
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.entries = res.after.localization?.entry_count ?? 0;
    return { entries: this.entries };
  }

  mergeLocales(): { locales: number; entries: number; hasPreview: boolean } {
    const deArb = utf8ToB64(
      JSON.stringify({
        "@@locale": "de",
        "nav.home": "Startseite",
        "welcome.user": "Hallo %@!",
        "action.save": "Speichern",
      }),
    );
    const res = callWasm<{
      outputBase64: string;
      previewPngBase64?: string | null;
      entryCount: number;
      locales: string[];
    }>("export2_loc_merge", {
      items: [
        { name: `catalog.${extFor(this.format)}`, bytesBase64: this.bytesBase64 },
        { name: "de.arb", bytesBase64: deArb },
      ],
      targetFormat: "xcstrings",
    });
    this.format = "xcstrings";
    this.bytesBase64 = res.outputBase64;
    this.entries = res.entryCount;
    return {
      locales: res.locales.length,
      entries: this.entries,
      hasPreview: (res.previewPngBase64?.length ?? 0) > 80,
    };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "fill-sort-dedupe" }
  | { op: "normalize"; style: string }
  | { op: "merge-locales" };

const sut = host({
  open: () => new LocalizationHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.reset();
      case "convert":
        return app.convert(a.target);
      case "fill-sort-dedupe":
        return app.fillSortDedupe();
      case "normalize":
        return app.normalizePlaceholders(a.style);
      case "merge-locales":
        return app.mergeLocales();
    }
  },
  observe: (app) => ({
    format: app.format,
    entries: app.entries,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-localization-configs-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 2),
      choice<Act>({ op: "fill-sort-dedupe" }, 2),
      choice<Act>({ op: "normalize", style: "icu" }, 1),
      choice<Act>({ op: "normalize", style: "printf" }, 1),
      choice<Act>({ op: "merge-locales" }, 2),
    ];
    for (const fmt of LOC_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; entries: number; hasPreview: boolean };
      assert(r.format === sent.action.target, "loc-format-preserved", `got ${r.format} expected ${sent.action.target}`);
      assert(r.entries >= 3, "loc-entries-preserved", `got ${r.entries} entries`);
      assert(r.hasPreview, "loc-preview-generated", `missing previewPngBase64 for ${r.format}`);
    }
    if (sent.action.op === "fill-sort-dedupe") {
      const r = reply as { entries: number; missing: number; dupes: number };
      assert(r.entries >= 3, "loc-fill-entries", `got ${r.entries} entries`);
      assert(r.missing === 0, "loc-missing-filled", `expected 0 missing, got ${r.missing}`);
      assert(r.dupes === 0, "loc-dupes-cleared", `expected 0 dupes, got ${r.dupes}`);
    }
    if (sent.action.op === "merge-locales") {
      const r = reply as { locales: number; entries: number; hasPreview: boolean };
      assert(r.locales >= 2, "loc-merge-locales", `expected >= 2 locales, got ${r.locales}`);
      assert(r.entries >= 3, "loc-merge-entries", `got ${r.entries} entries`);
      assert(r.hasPreview, "loc-merge-preview", "missing previewPngBase64 for merged xcstrings");
    }
  },
  check(w) {
    w.collect(w.snapshots.sut.format, "loc-format");
  },
});
