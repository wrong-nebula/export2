import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, LocalizationInfo, Operation } from "../src/types";
import { bytesToB64, callWasm, utf8ToB64 } from "./wasmHarness";

const LOC_FORMATS: Format[] = [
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

function extForLoc(fmt: Format): string {
  if (fmt === "android-xml") return "android.xml";
  return fmt;
}

// 1. Cross-converting xcstrings across all 11 localization/config formats + CSV/XLSX/MD/HTML/PDF/PNG
propTest(
  "xcstrings cross-converts cleanly across all 11 localization/config formats plus CSV, XLSX, Markdown, HTML, PDF, and PNG",
  { maxRuns: 55 },
  property(
    gen.constantFrom<Format>(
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
      "csv",
      "xlsx",
      "markdown",
      "html",
      "pdf",
      "png",
    ),
    (target) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-xcstrings")!;
      const out = callWasm<{
        outputBase64: string;
        outputFormat: Format;
        previewPngBase64?: string | null;
        after: { format: Format; localization?: LocalizationInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: "app-catalog.xcstrings",
        ops: [
          { op: "loc-fill-missing", fallback: null },
          { op: "loc-sort-keys", descending: false },
        ] satisfies Operation[],
        targetFormat: target,
      });
      expect(out.outputFormat).toBe(target);
      expect(out.outputBase64.length).toBeGreaterThan(24);

      if (LOC_FORMATS.includes(target)) {
        expect(out.previewPngBase64?.length ?? 0).toBeGreaterThan(80);
        const reinsp = callWasm<{
          inspection: { format: Format; localization?: LocalizationInfo | null };
        }>("export2_inspect", {
          bytesBase64: out.outputBase64,
          fileName: `out.${extForLoc(target)}`,
        });
        expect(reinsp.inspection.format).toBe(target);
        expect(reinsp.inspection.localization?.entry_count).toBe(4);
      }
    },
  ),
);

// 2. Placeholder normalization & missing-translation fill preserve invariants across styles
propTest(
  "loc-fill-missing, loc-normalize-placeholders, loc-dedupe-keys, and loc-sort-keys enforce exact invariants",
  { maxRuns: 40 },
  property(
    gen.constantFrom("icu", "printf", "apple", "mustache"),
    gen.constantFrom(true, false),
    (style, descending) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-xcstrings")!;
      const res = callWasm<{
        outputBase64: string;
        after: { localization?: LocalizationInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: "app-catalog.xcstrings",
        ops: [
          { op: "loc-dedupe-keys" },
          { op: "loc-fill-missing", fallback: null },
          { op: "loc-normalize-placeholders", style },
          { op: "loc-sort-keys", descending },
        ] satisfies Operation[],
        targetFormat: "xcstrings",
      });
      const loc = res.after.localization;
      expect(loc).toBeTruthy();
      expect(loc!.entry_count).toBe(4);
      expect(loc!.missing_translations).toBe(0);
      expect(loc!.duplicate_keys).toBe(0);
      const decoded = Buffer.from(res.outputBase64, "base64").toString("utf8");
      if (style === "icu") expect(decoded).toContain("{0}");
      if (style === "printf") expect(decoded).toContain("%s");
      if (style === "apple") expect(decoded).toContain("%@");
      if (style === "mustache") expect(decoded).toContain("{{0}}");
    },
  ),
);

// 3. Secret detection never false-positives on benign keys/TTLs while catching real secrets & redacting cleanly
propTest(
  ".env secret detector ignores benign keys and numeric TTLs while catching and redacting real secrets",
  { maxRuns: 30 },
  property(
    gen.constantFrom("APP_REGION", "LOG_LEVEL", "TOKEN_TTL_SECS", "AUTH_ENABLED", "PUBLIC_PORT"),
    gen.constantFrom("STRIPE_SECRET_KEY", "API_KEY", "DATABASE_URL", "ADMIN_PASSWORD", "GITHUB_TOKEN"),
    (benignKey, secretKey) => {
      const secretVal =
        secretKey === "DATABASE_URL"
          ? "postgres://admin:supersecret@db.internal:5432/app"
          : "sk_live_9876543210abcdef";
      const benignVal = benignKey.endsWith("ENABLED")
        ? "true"
        : benignKey.endsWith("SECS") || benignKey.endsWith("PORT")
          ? "3600"
          : "us-west-2";
      const envText = `${benignKey}=${benignVal}\n${secretKey}=${secretVal}\n`;

      const insp = callWasm<{
        inspection: { format: Format; localization?: LocalizationInfo | null };
      }>("export2_inspect", {
        bytesBase64: utf8ToB64(envText),
        fileName: ".env",
      });
      expect(insp.inspection.format).toBe("env");
      const secrets = insp.inspection.localization?.secret_keys ?? [];
      expect(secrets).not.toContain(benignKey);
      expect(secrets).toContain(secretKey);

      const redacted = callWasm<{
        outputBase64: string;
        after: { localization?: LocalizationInfo | null };
      }>("export2_process", {
        bytesBase64: utf8ToB64(envText),
        fileName: ".env",
        ops: [{ op: "loc-redact-secrets" }] satisfies Operation[],
        targetFormat: "env",
      });
      expect(redacted.after.localization?.secret_keys.length).toBe(0);
      const outText = Buffer.from(redacted.outputBase64, "base64").toString("utf8");
      expect(outText).toContain(`${secretKey}=REDACTED`);
      expect(outText).toContain(`${benignKey}=${benignVal}`);
    },
  ),
);

// 4. export2_check detects missing translations & config secrets and auto-fixes without false max-width errors
propTest(
  "export2_check detects and auto-fixes missing translations and .env secrets without false max-width errors",
  { maxRuns: 16 },
  property(gen.constantFrom("sample-xcstrings", "sample-env"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const report = callWasm<{
      results: {
        violations: { code: string }[];
        fixed: boolean;
      }[];
    }>("export2_check", {
      items: [{ name: sample.name, bytesBase64: sample.bytesBase64 }],
      policy: {
        max_width: 64,
        max_height: 64,
        forbid_hidden_layers: false,
        forbid_animations: false,
        forbid_missing_translations: true,
        forbid_secrets: true,
      },
      fix: true,
    });
    expect(report.results.length).toBe(1);
    expect(report.results[0].fixed).toBe(true);
    expect(report.results[0].violations.length).toBe(0);
  }),
);

// 5. export2_loc_merge merges multiple locale files into unified xcstrings/xliff and explodes cleanly
propTest(
  "export2_loc_merge combines multi-locale ARB/Strings files into unified catalog with preview and explode parity",
  { maxRuns: 18 },
  property(gen.constantFrom<Format>("xcstrings", "xliff", "xlsx", "csv"), (target) => {
    const enArb = utf8ToB64(JSON.stringify({ "@@locale": "en", hello: "Hello", save: "Save" }));
    const frArb = utf8ToB64(JSON.stringify({ "@@locale": "fr", hello: "Bonjour", save: "Enregistrer" }));
    const esStrings = utf8ToB64('"hello" = "Hola";\n"save" = "Guardar";\n');

    const merged = callWasm<{
      format: Format;
      outputBase64: string;
      previewPngBase64?: string | null;
      entryCount: number;
      locales: string[];
      missingTranslations: number;
    }>("export2_loc_merge", {
      items: [
        { name: "en.arb", bytesBase64: enArb },
        { name: "fr.arb", bytesBase64: frArb },
        { name: "es.strings", bytesBase64: esStrings },
      ],
      targetFormat: target,
    });
    expect(merged.format).toBe(target);
    expect(merged.previewPngBase64?.length ?? 0).toBeGreaterThan(80);
    if (target === "xcstrings") {
      expect(merged.entryCount).toBe(2);
      expect(merged.locales.length).toBe(3);
      expect(merged.missingTranslations).toBe(0);

      const exploded = callWasm<{
        sourceFormat: Format;
        receipt: { file_count: number; files: { path: string; sha256: string }[] };
      }>("export2_explode", {
        bytesBase64: merged.outputBase64,
        fileName: "merged.xcstrings",
      });
      expect(exploded.sourceFormat).toBe("xcstrings");
      expect(exploded.receipt.file_count).toBeGreaterThanOrEqual(12);
      expect(exploded.receipt.files.some((f) => f.path.endsWith("audit.json"))).toBe(true);
    }
  }),
);

// 6. Malformed localization/config/ICS/VCF payloads fail cleanly without trapping WASM
propTest(
  "malformed localization, config, calendar, and vCard payloads fail cleanly without trapping WASM",
  { maxRuns: 80 },
  property(
    gen.constantFrom(
      "bad.xcstrings",
      "bad.strings",
      "strings.xml",
      "bad.arb",
      "bad.po",
      "bad.xliff",
      "bad.properties",
      "bad.ini",
      ".env",
      "bad.ics",
      "bad.vcf",
    ),
    gen.array(gen.int({ min: 0, max: 255 }), { minLength: 4, maxLength: 96 }),
    (fileName, rawBytes) => {
      try {
        callWasm("export2_inspect", {
          bytesBase64: bytesToB64(new Uint8Array(rawBytes)),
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

// 7. buildCliCommand & buildYamlRecipe parity for `export2 loc`
propTest(
  "buildCliCommand emits strictly valid `export2 loc` flags and buildYamlRecipe serializes all loc ops",
  { maxRuns: 36 },
  property(
    gen.constantFrom<Format>("xcstrings", "strings", "android-xml", "arb", "po", "xliff", "env", "xlsx"),
    gen.constantFrom("icu", "printf", "apple", "mustache"),
    gen.constantFrom(true, false),
    (target, style, descending) => {
      const ops: Operation[] = [
        { op: "loc-dedupe-keys" },
        { op: "loc-filter", locale: "fr", missing_only: true, prefix: "nav." },
        { op: "loc-fill-missing", fallback: "[TODO] " },
        { op: "loc-normalize-placeholders", style },
        { op: "loc-redact-secrets" },
        { op: "loc-sort-keys", descending },
      ];
      const cmd = buildCliCommand("app.xcstrings", ops, target, 90);
      expect(cmd).toContain("export2 loc ");
      expect(cmd).toContain("--dedupe");
      expect(cmd).toContain("--locale ");
      expect(cmd).toContain("--missing-only");
      expect(cmd).toContain("--prefix ");
      expect(cmd).toContain("--fill-missing ");
      expect(cmd).toContain("--placeholders ");
      expect(cmd).toContain("--redact-secrets");
      expect(cmd).toContain("--sort");

      const yaml = buildYamlRecipe("Ship Mobile Locales", "xcstrings", ops, target, 90);
      expect(yaml).toContain("op: loc-dedupe-keys");
      expect(yaml).toContain("op: loc-filter");
      expect(yaml).toContain("op: loc-fill-missing");
      expect(yaml).toContain("op: loc-normalize-placeholders");
      expect(yaml).toContain("op: loc-redact-secrets");
      expect(yaml).toContain("op: loc-sort-keys");
    },
  ),
);

// 8. Apple .strings \UXXXX and Java .properties \uXXXX Unicode escapes decode cleanly
propTest(
  "Apple .strings \\UXXXX and Java .properties \\uXXXX Unicode escapes decode cleanly to UTF-8",
  { maxRuns: 24 },
  property(
    gen.constantFrom(
      { hex: "00e9", expected: "é" },
      { hex: "00fc", expected: "ü" },
      { hex: "20ac", expected: "€" },
      { hex: "4e2d", expected: "中" },
    ),
    ({ hex, expected }) => {
      const stringsDoc = `"lbl" = "Item \\U${hex}";\n`;
      const sOut = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: utf8ToB64(stringsDoc),
        fileName: "en.strings",
        ops: [],
        targetFormat: "arb",
      });
      expect(Buffer.from(sOut.outputBase64, "base64").toString("utf8")).toContain(expected);

      const propsDoc = `lbl=Item \\u${hex}\n`;
      const pOut = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: utf8ToB64(propsDoc),
        fileName: "app.properties",
        ops: [],
        targetFormat: "arb",
      });
      expect(Buffer.from(pOut.outputBase64, "base64").toString("utf8")).toContain(expected);
    },
  ),
);

// 9. Xcode .xcstrings variations.plural <-> Android <plurals> lossless round-trip
propTest(
  "xcstrings variations.plural round-trips cleanly through Android <plurals> XML and back",
  { maxRuns: 16 },
  property(gen.constantFrom("items_count", "messages_unread", "files_ready"), (key) => {
    const xc = JSON.stringify({
      sourceLanguage: "en",
      version: "1.0",
      strings: {
        [key]: {
          localizations: {
            en: {
              variations: {
                plural: {
                  one: { stringUnit: { state: "translated", value: "%lld item" } },
                  other: { stringUnit: { state: "translated", value: "%lld items" } },
                },
              },
            },
          },
        },
      },
    });
    const android = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: utf8ToB64(xc),
      fileName: "plurals.xcstrings",
      ops: [],
      targetFormat: "android-xml",
    });
    const androidText = Buffer.from(android.outputBase64, "base64").toString("utf8");
    expect(androidText).toContain(`<plurals name="${key}">`);
    expect(androidText).toContain('quantity="one"');
    expect(androidText).toContain('quantity="other"');

    const back = callWasm<{ outputBase64: string; after: { localization?: LocalizationInfo | null } }>(
      "export2_process",
      {
        bytesBase64: android.outputBase64,
        fileName: "strings.xml",
        ops: [],
        targetFormat: "xcstrings",
      },
    );
    const backText = Buffer.from(back.outputBase64, "base64").toString("utf8");
    expect(backText).toContain('"variations"');
    expect(backText).toContain('"plural"');
    expect(back.after.localization?.entry_count).toBe(2);
  }),
);

// 10. Flutter ARB emits @key.placeholders metadata for named ICU {var} placeholders
propTest(
  "Flutter ARB encoder emits gen-l10n @key.placeholders for named ICU placeholders",
  { maxRuns: 20 },
  property(gen.constantFrom("userName", "itemCount", "workspace"), (ph) => {
    const src = `"banner" = "Welcome {${ph}}!";\n`;
    const arb = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: utf8ToB64(src),
      fileName: "en.strings",
      ops: [],
      targetFormat: "arb",
    });
    const parsed = JSON.parse(Buffer.from(arb.outputBase64, "base64").toString("utf8")) as Record<
      string,
      unknown
    >;
    const meta = parsed["@banner"] as { placeholders?: Record<string, { type: string }> } | undefined;
    expect(meta?.placeholders?.[ph]?.type).toBe("String");
  }),
);

// 11. ICS RRULE + TZID and VCF multi-EMAIL/TEL survive round-trip cleanly
propTest(
  "ICS RRULE/TZID and VCF multi-EMAIL/TEL fields survive pure-Rust round-trips without data loss",
  { maxRuns: 16 },
  property(gen.constantFrom("America/New_York", "Europe/Zurich", "Asia/Tokyo"), (tz) => {
    const ics =
      "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:e-1\r\n" +
      `DTSTART;TZID=${tz}:20260601T090000\r\nDTEND;TZID=${tz}:20260601T100000\r\n` +
      "RRULE:FREQ=WEEKLY;BYDAY=MO\r\nSUMMARY:Sync\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    const icsOut = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: utf8ToB64(ics),
      fileName: "sync.ics",
      ops: [],
      targetFormat: "ics",
    });
    const icsText = Buffer.from(icsOut.outputBase64, "base64").toString("utf8");
    expect(icsText).toContain(`TZID=${tz}`);
    expect(icsText).toContain("RRULE:FREQ=WEEKLY;BYDAY=MO");

    const vcf =
      "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Ada Lovelace\r\n" +
      "EMAIL:ada@work.org\r\nEMAIL:ada@home.org\r\n" +
      "TEL:+1-555-0100\r\nTEL:+1-555-0200\r\nEND:VCARD\r\n";
    const vcfOut = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: utf8ToB64(vcf),
      fileName: "ada.vcf",
      ops: [],
      targetFormat: "vcf",
    });
    const vcfText = Buffer.from(vcfOut.outputBase64, "base64").toString("utf8");
    expect(vcfText).toContain("ada@work.org");
    expect(vcfText).toContain("ada@home.org");
    expect(vcfText).toContain("+1-555-0100");
    expect(vcfText).toContain("+1-555-0200");
  }),
);
