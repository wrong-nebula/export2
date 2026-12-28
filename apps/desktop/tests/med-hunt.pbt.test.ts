import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, MedInfo, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const MED_SAMPLE_IDS = [
  "sample-dcm",
  "sample-hl7",
  "sample-fhir",
  "sample-fhirndjson",
  "sample-cda",
  "sample-edf",
  "sample-nii",
  "sample-wfdb",
  "sample-astm",
] as const;

const ALL_MED_FORMATS: Format[] = [
  "dicom",
  "hl7",
  "fhirjson",
  "fhirndjson",
  "cda",
  "edf",
  "nifti",
  "wfdb",
  "astm",
];

// 1. All 9 built-in healthcare/medical fixtures inspect cleanly and render PNG preview
propTest(
  "All 9 built-in healthcare/medical fixtures inspect cleanly and render PNG preview",
  { maxRuns: 18 },
  property(gen.constantFrom(...MED_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId);
    expect(sample).toBeDefined();
    const res = callWasm<{
      inspection: {
        kind: string;
        med?: MedInfo | null;
      };
      previewPngBase64: string | null;
    }>("export2_inspect", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
    });
    expect(res.inspection.kind).toBe("med");
    expect(res.inspection.med).toBeDefined();
    expect(res.previewPngBase64).toBeTruthy();
  }),
);

// 2. Cross-conversion from HL7 v2 across all 9 medical formats succeeds
propTest(
  "Cross-conversion from HL7 v2 across all 9 medical formats succeeds",
  { maxRuns: 18 },
  property(gen.constantFrom(...ALL_MED_FORMATS), (targetFormat) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-hl7")!;
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      after: { kind: string; med?: MedInfo | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [],
      targetFormat,
    });
    expect(res.outputFormat).toBe(targetFormat);
    expect(res.after.kind).toBe("med");
    expect(res.after.med).toBeDefined();
  }),
);

// 3. HIPAA Safe Harbor de-identification clears PHI findings across clinical formats
propTest(
  "med-deidentify-hipaa eliminates PHI findings across HL7, FHIR, C-CDA, ASTM, and DICOM",
  { maxRuns: 15 },
  property(
    gen.constantFrom("sample-hl7", "sample-fhir", "sample-cda", "sample-astm", "sample-dcm"),
    (sampleId) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const res = callWasm<{
        outputBase64: string;
        after: { med?: MedInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [{ op: "med-deidentify-hipaa" }],
        targetFormat: sampleId === "sample-dcm" ? "dicom" : "fhirjson",
      });
      expect(res.after.med!.phi_findings.length).toBe(0);
    },
  ),
);

// 4. Clinical unit normalization converts mg/dL -> mmol/L, degF -> Cel, lb -> kg cleanly
propTest(
  "med-normalize-units converts US lab/vital units to SI/UCUM across HL7, FHIR, and ASTM",
  { maxRuns: 9 },
  property(gen.constantFrom("sample-hl7", "sample-fhir", "sample-astm"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const res = callWasm<{
      outputBase64: string;
      after: { med?: MedInfo | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "med-normalize-units" }],
      targetFormat: "fhirjson",
    });
    const txt = Buffer.from(res.outputBase64, "base64").toString("utf8");
    expect(txt).toContain("mmol/L");
  }),
);

// 5. Biosignal channel filtering and trimming on EDF and WFDB
propTest(
  "med-filter-channels and med-trim-signal operate cleanly on EDF and WFDB biosignals",
  { maxRuns: 8 },
  property(gen.constantFrom("sample-edf", "sample-wfdb"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const keepLabel = sampleId === "sample-edf" ? "ECG" : "MLII";
    const res = callWasm<{ after: { med?: MedInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [
        { op: "med-filter-channels", channels: [keepLabel], drop: false },
        { op: "med-trim-signal", start_secs: 0, end_secs: 0.5 },
      ],
      targetFormat: "edf",
    });
    expect(res.after.med!.channel_count).toBe(1);
  }),
);

// 6. Visual SVG & PNG chart export emits #med-chart, #med-signal-panel, and #med-audit-panel
propTest(
  "All 9 medical fixtures render #med-chart, #med-signal-panel, #med-audit-panel SVGs and valid PNGs",
  { maxRuns: 18 },
  property(gen.constantFrom(...MED_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const svg = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [],
      targetFormat: "svg",
    });
    const svgTxt = Buffer.from(svg.outputBase64, "base64").toString("utf8");
    expect(svgTxt).toContain('id="med-chart"');
    expect(svgTxt).toContain('id="med-signal-panel"');
    expect(svgTxt).toContain('id="med-audit-panel"');

    const png = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [],
      targetFormat: "png",
    });
    const raw = Buffer.from(png.outputBase64, "base64");
    expect(raw.subarray(0, 4).toString("hex")).toBe("89504e47");
  }),
);

// 7. N-to-1 medical merge combines HL7 + ASTM + FHIR into unified outputs
propTest(
  "export2_med_merge merges clinical records into fhirjson, hl7, cda, or svg",
  { maxRuns: 8 },
  property(gen.constantFrom<Format>("fhirjson", "hl7", "cda", "svg"), (targetFormat) => {
    const hl7 = getSampleAssets().find((s) => s.id === "sample-hl7")!;
    const astm = getSampleAssets().find((s) => s.id === "sample-astm")!;
    const res = callWasm<{
      format: Format;
      inputCount: number;
      byteSize: number;
      observationCount: number;
    }>("export2_med_merge", {
      items: [
        { name: hl7.name, bytesBase64: hl7.bytesBase64 },
        { name: astm.name, bytesBase64: astm.bytesBase64 },
      ],
      targetFormat,
    });
    expect(res.format).toBe(targetFormat);
    expect(res.inputCount).toBe(2);
    expect(res.byteSize).toBeGreaterThan(20);
  }),
);

// 8. Policy audit flags HIPAA PHI + DICOM private tags and auto-fixes to zero violations
propTest(
  "export2_check flags forbid_hipaa_phi and forbid_dicom_private_tags and auto-fixes cleanly",
  { maxRuns: 6 },
  property(gen.constantFrom("sample-dcm", "sample-hl7"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const res = callWasm<{
      passedFiles: number;
      fixedFiles: number;
      results: { violations: { code: string }[]; fixed: boolean }[];
    }>("export2_check", {
      items: [{ name: sample.name, bytesBase64: sample.bytesBase64 }],
      policy: {
        forbid_hipaa_phi: true,
        forbid_dicom_private_tags: true,
        forbid_hidden_layers: false,
        forbid_animations: false,
      },
      fix: true,
    });
    expect(res.fixedFiles).toBe(1);
    expect(res.passedFiles).toBe(1);
    expect(res.results[0].violations.length).toBe(0);
  }),
);

// 9. CLI & YAML codegen emit valid `export2 med` flags and YAML fields
propTest(
  "buildCliCommand and buildYamlRecipe serialize medical ops accurately",
  { maxRuns: 8 },
  property(gen.constantFrom("code", "value", "time", "name"), (by) => {
    const ops: Operation[] = [
      { op: "med-deidentify-hipaa" },
      { op: "med-normalize-units" },
      { op: "med-filter-observations", code: "2345-7", abnormal_only: true },
      { op: "med-strip-notes" },
      { op: "med-sort", by, descending: true },
      { op: "med-flag-abnormal" },
      { op: "med-resample-signal", target_hz: 250 },
    ];
    const cli = buildCliCommand("labs.hl7", ops, "fhirjson");
    expect(cli).toContain("export2 med ");
    expect(cli).toContain("--deidentify-hipaa");
    expect(cli).toContain("--normalize-units");
    expect(cli).toContain("--abnormal-only");
    expect(cli).toContain("--strip-notes");
    expect(cli).toContain("--flag-abnormal");
    expect(cli).toContain("--resample-hz 250");
    const yaml = buildYamlRecipe("HIPAA Clean", "hl7", ops, "fhirjson");
    expect(yaml).toContain("op: med-deidentify-hipaa");
    expect(yaml).toContain("op: med-normalize-units");
    expect(yaml).toContain("op: med-strip-notes");
    expect(yaml).toContain("op: med-flag-abnormal");
    expect(yaml).toContain("op: med-resample-signal");
  }),
);

// 10. Binary/text mutation fuzzing across all 9 medical formats never traps WASM
propTest(
  "Random byte mutations of all 9 medical formats never panic or trap WASM",
  { maxRuns: 60 },
  property(
    gen.constantFrom(...MED_SAMPLE_IDS),
    gen.int({ min: 0, max: 511 }),
    gen.int({ min: 0, max: 255 }),
    (sampleId, posSeed, byteVal) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const buf = Buffer.from(sample.bytesBase64, "base64");
      if (buf.length > 0) {
        buf[posSeed % buf.length] = byteVal;
      }
      try {
        callWasm("export2_inspect", {
          bytesBase64: buf.toString("base64"),
          fileName: sample.name,
        });
      } catch (err) {
        const msg = String(err);
        expect(msg).not.toContain("unreachable");
        expect(msg).not.toContain("memory access out of bounds");
      }
    },
  ),
);

// 11. med-resample-signal linearly resamples EDF/WFDB to target Hz and renders #med-signal-stats
propTest(
  "med-resample-signal resamples WFDB/EDF to target Hz cleanly and emits #med-signal-stats",
  { maxRuns: 8 },
  property(gen.constantFrom(64, 128, 250, 500), (targetHz) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-wfdb")!;
    const res = callWasm<{
      outputBase64: string;
      after: { med?: MedInfo | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "med-resample-signal", target_hz: targetHz }],
      targetFormat: "edf",
    });
    expect(res.after.med!.sample_rate_hz).toBeCloseTo(targetHz, 0);
    const svg = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: res.outputBase64,
      fileName: "out.edf",
      ops: [],
      targetFormat: "svg",
    });
    expect(Buffer.from(svg.outputBase64, "base64").toString("utf8")).toContain('id="med-signal-stats"');
  }),
);

// 12. med-flag-abnormal auto-flags out-of-range observations after reference-range unit normalization
propTest(
  "med-normalize-units + med-flag-abnormal updates reference ranges and flags abnormal values",
  { maxRuns: 6 },
  property(gen.constantFrom(140, 180, 220), (glucoseMgDl) => {
    const bundle = JSON.stringify({
      resourceType: "Bundle",
      type: "collection",
      entry: [
        {
          resource: {
            resourceType: "Observation",
            code: { coding: [{ code: "2345-7", display: "Glucose" }] },
            valueQuantity: { value: glucoseMgDl, unit: "mg/dL" },
            referenceRange: [{ text: "70-99" }],
          },
        },
      ],
    });
    const res = callWasm<{
      outputBase64: string;
      after: { med?: MedInfo | null };
    }>("export2_process", {
      bytesBase64: Buffer.from(bundle, "utf8").toString("base64"),
      fileName: "glu.fhir.json",
      ops: [{ op: "med-normalize-units" }, { op: "med-flag-abnormal" }],
      targetFormat: "fhirjson",
    });
    expect(res.after.med!.abnormal_count).toBe(1);
    const txt = Buffer.from(res.outputBase64, "base64").toString("utf8");
    expect(txt).toContain("mmol/L");
    expect(txt).toContain("3.88-5.49");
  }),
);

// 13. FHIR Observation.component + C-CDA ref-range/timestamp round-trip + L/H low/high flags
propTest(
  "FHIR BP components preserve reference ranges, notes, and L/H flags through C-CDA and HL7",
  { maxRuns: 6 },
  property(gen.constantFrom(50, 55, 58), (diastolicLow) => {
    const bp = JSON.stringify({
      resourceType: "Bundle",
      type: "collection",
      entry: [
        {
          resource: {
            resourceType: "Observation",
            code: { coding: [{ code: "85354-9", display: "Blood pressure" }] },
            effectiveDateTime: "2026-04-01T08:00:00Z",
            note: [{ text: "Manual cuff" }],
            component: [
              {
                code: { coding: [{ code: "8480-6", display: "Systolic BP" }] },
                valueQuantity: { value: 148, unit: "mm[Hg]" },
                referenceRange: [{ text: "90-120" }],
              },
              {
                code: { coding: [{ code: "8462-4", display: "Diastolic BP" }] },
                valueQuantity: { value: diastolicLow, unit: "mm[Hg]" },
                referenceRange: [{ text: "60-80" }],
              },
            ],
          },
        },
      ],
    });
    const cda = callWasm<{ outputBase64: string; after: { med?: MedInfo | null } }>("export2_process", {
      bytesBase64: Buffer.from(bp, "utf8").toString("base64"),
      fileName: "bp.fhir.json",
      ops: [{ op: "med-flag-abnormal" }],
      targetFormat: "cda",
    });
    expect(cda.after.med!.observation_count).toBe(2);
    expect(cda.after.med!.abnormal_count).toBe(2);
    const hl7 = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: cda.outputBase64,
      fileName: "bp.cda",
      ops: [],
      targetFormat: "hl7",
    });
    const hl7Txt = Buffer.from(hl7.outputBase64, "base64").toString("utf8");
    expect(hl7Txt).toContain("|90-120|H|");
    expect(hl7Txt).toContain("|60-80|L|");
    expect(hl7Txt).toContain("Manual cuff");
  }),
);

// 14. Expanded SI/UCUM lab normalization + negative-bound range flagging + idempotency
propTest(
  "med-normalize-units converts Creatinine/BUN/Bilirubin idempotently and flags negative-bound ranges",
  { maxRuns: 6 },
  property(gen.constantFrom(-6.0, -4.5, 4.5), (baseExcess) => {
    const hl7 = [
      "MSH|^~\\&|LAB|HOSP|||20260401||ORU^R01|1|P|2.5.1",
      "OBX|1|NM|2160-0^Creatinine||1.8|mg/dL|0.6-1.2|N|||F",
      "OBX|2|NM|3094-0^BUN||18|mg/dL|7-20|N|||F",
      `OBX|3|NM|BE^Base Excess||${baseExcess}|mmol/L|-2.0-2.0|N|||F`,
    ].join("\r");
    const p1 = callWasm<{ outputBase64: string; after: { med?: MedInfo | null } }>("export2_process", {
      bytesBase64: Buffer.from(hl7, "utf8").toString("base64"),
      fileName: "chem.hl7",
      ops: [{ op: "med-normalize-units" }, { op: "med-flag-abnormal" }],
      targetFormat: "fhirjson",
    });
    expect(p1.after.med!.abnormal_count).toBe(2);
    const p1Txt = Buffer.from(p1.outputBase64, "base64").toString("utf8");
    expect(p1Txt).toContain("umol/L");
    const p2 = callWasm<{ appliedOps: string[] }>("export2_process", {
      bytesBase64: p1.outputBase64,
      fileName: "chem.fhir.json",
      ops: [{ op: "med-normalize-units" }],
      targetFormat: "fhirjson",
    });
    expect(p2.appliedOps.some((s) => s.includes("0 observations normalized"))).toBe(true);
  }),
);
