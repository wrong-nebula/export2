import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { getSampleAssets } from "../src/samples";
import type { Format, MedInfo, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const CLINICAL_TARGETS: Format[] = [
  "hl7",
  "fhirjson",
  "fhirndjson",
  "cda",
  "astm",
];

class MedHost {
  format: Format = "hl7";
  bytesBase64 = "";
  obsCount = 3;

  constructor() {
    this.resetClinical();
  }

  resetClinical(): { format: Format; obsCount: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-hl7")!;
    const insp = callWasm<{ inspection: { med?: MedInfo | null } }>("export2_inspect", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
    });
    this.format = "hl7";
    this.bytesBase64 = sample.bytesBase64;
    this.obsCount = insp.inspection.med?.observation_count ?? 0;
    return { format: this.format, obsCount: this.obsCount };
  }

  convertClinical(target: Format): { format: Format; hasPreview: boolean; medKind: string } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { med?: MedInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `record.${this.format}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.obsCount = res.after.med?.observation_count ?? 0;
    return {
      format: res.outputFormat,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
      medKind: res.after.med?.med_kind ?? "",
    };
  }

  deidentifyAndNormalize(): { phiCount: number; obsCount: number; hasMmol: boolean } {
    const ops: Operation[] = [
      { op: "med-deidentify-hipaa" },
      { op: "med-normalize-units" },
      { op: "med-flag-abnormal" },
      { op: "med-strip-notes" },
    ];
    const res = callWasm<{
      outputBase64: string;
      after: { med?: MedInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `record.${this.format}`,
      ops,
      targetFormat: "fhirjson",
    });
    this.format = "fhirjson";
    this.bytesBase64 = res.outputBase64;
    this.obsCount = res.after.med?.observation_count ?? 0;
    const txt = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return {
      phiCount: res.after.med?.phi_findings.length ?? 0,
      obsCount: this.obsCount,
      hasMmol: txt.includes("mmol/L"),
    };
  }

  cleanDicomSlice(center: number): { phiCount: number; privateTags: number; hasSliceSvg: boolean } {
    const dcm = getSampleAssets().find((s) => s.id === "sample-dcm")!;
    const clean = callWasm<{ outputBase64: string; after: { med?: MedInfo | null } }>("export2_process", {
      bytesBase64: dcm.bytesBase64,
      fileName: dcm.name,
      ops: [
        { op: "med-deidentify-hipaa" },
        { op: "med-strip-notes" },
        { op: "med-window-level", center, width: 200 },
      ],
      targetFormat: "dicom",
    });
    const svg = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: clean.outputBase64,
      fileName: "clean.dcm",
      ops: [],
      targetFormat: "svg",
    });
    const txt = Buffer.from(svg.outputBase64, "base64").toString("utf8");
    return {
      phiCount: clean.after.med?.phi_findings.length ?? 0,
      privateTags: clean.after.med?.dicom_private_tag_count ?? 0,
      hasSliceSvg:
        txt.includes('id="med-chart"') &&
        txt.includes('id="med-signal-panel"') &&
        txt.includes('id="med-wl-bar"'),
    };
  }

  trimBiosignal(): { channelCount: number; sampleRateHz: number } {
    const edf = getSampleAssets().find((s) => s.id === "sample-edf")!;
    const res = callWasm<{ after: { med?: MedInfo | null } }>("export2_process", {
      bytesBase64: edf.bytesBase64,
      fileName: edf.name,
      ops: [
        { op: "med-filter-channels", channels: ["ECG"], drop: false },
        { op: "med-resample-signal", target_hz: 128 },
        { op: "med-trim-signal", start_secs: 0, end_secs: 0.5 },
      ],
      targetFormat: "edf",
    });
    return {
      channelCount: res.after.med?.channel_count ?? 0,
      sampleRateHz: res.after.med?.sample_rate_hz ?? 0,
    };
  }

  renderDiagram(): { hasChart: boolean; hasSignal: boolean; hasAudit: boolean } {
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `record.${this.format}`,
      ops: [],
      targetFormat: "svg",
    });
    const svg = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return {
      hasChart: svg.includes('id="med-chart"'),
      hasSignal: svg.includes('id="med-signal-panel"'),
      hasAudit: svg.includes('id="med-audit-panel"'),
    };
  }

  mergeClinical(): { inputCount: number; byteSize: number; hasPreview: boolean } {
    const astm = getSampleAssets().find((s) => s.id === "sample-astm")!;
    const res = callWasm<{
      inputCount: number;
      byteSize: number;
      previewPngBase64?: string | null;
    }>("export2_med_merge", {
      items: [
        { name: `record.${this.format}`, bytesBase64: this.bytesBase64 },
        { name: astm.name, bytesBase64: astm.bytesBase64 },
      ],
      targetFormat: "fhirjson",
    });
    return {
      inputCount: res.inputCount,
      byteSize: res.byteSize,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  explodeRecord(): { fileCount: number } {
    const exp = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: this.bytesBase64,
      fileName: `record.${this.format}`,
    });
    return { fileCount: exp.receipt.file_count };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "deid" }
  | { op: "dicom"; center: number }
  | { op: "biosignal" }
  | { op: "diagram" }
  | { op: "merge" }
  | { op: "explode" };

const sut = host({
  open: () => new MedHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.resetClinical();
      case "convert":
        return app.convertClinical(a.target);
      case "deid":
        return app.deidentifyAndNormalize();
      case "dicom":
        return app.cleanDicomSlice(a.center);
      case "biosignal":
        return app.trimBiosignal();
      case "diagram":
        return app.renderDiagram();
      case "merge":
        return app.mergeClinical();
      case "explode":
        return app.explodeRecord();
    }
  },
  observe: (app) => ({
    format: app.format,
    obsCount: app.obsCount,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-healthcare-med-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "deid" }, 1),
      choice<Act>({ op: "dicom", center: 100 }, 1),
      choice<Act>({ op: "dicom", center: 140 }, 1),
      choice<Act>({ op: "biosignal" }, 1),
      choice<Act>({ op: "diagram" }, 1),
      choice<Act>({ op: "merge" }, 1),
      choice<Act>({ op: "explode" }, 1),
    ];
    for (const fmt of CLINICAL_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; hasPreview: boolean; medKind: string };
      assert(r.format === sent.action.target, "med-format-preserved", `got ${r.format}`);
      assert(r.hasPreview, "med-preview-png", `missing preview for ${r.format}`);
      assert(r.medKind.length > 0, "med-kind-nonempty", `empty medKind for ${r.format}`);
    } else if (sent.action.op === "deid") {
      const r = reply as { phiCount: number; obsCount: number; hasMmol: boolean };
      assert(r.phiCount === 0, "med-zero-phi", `got ${r.phiCount}`);
      assert(r.obsCount >= 1, "med-obs-kept", `got ${r.obsCount}`);
    } else if (sent.action.op === "dicom") {
      const r = reply as { phiCount: number; privateTags: number; hasSliceSvg: boolean };
      assert(r.phiCount === 0, "dicom-zero-phi", `got ${r.phiCount}`);
      assert(r.privateTags === 0, "dicom-zero-private", `got ${r.privateTags}`);
      assert(r.hasSliceSvg, "dicom-slice-svg", "missing slice SVG");
    } else if (sent.action.op === "biosignal") {
      const r = reply as { channelCount: number; sampleRateHz: number };
      assert(r.channelCount === 1, "edf-channel-filtered", `got ${r.channelCount}`);
      assert(Math.abs(r.sampleRateHz - 128) < 1, "edf-resampled-128hz", `got ${r.sampleRateHz}`);
    } else if (sent.action.op === "diagram") {
      const r = reply as { hasChart: boolean; hasSignal: boolean; hasAudit: boolean };
      assert(r.hasChart, "med-svg-chart", "missing #med-chart");
      assert(r.hasSignal, "med-svg-signal", "missing #med-signal-panel");
      assert(r.hasAudit, "med-svg-audit", "missing #med-audit-panel");
    } else if (sent.action.op === "merge") {
      const r = reply as { inputCount: number; byteSize: number; hasPreview: boolean };
      assert(r.inputCount === 2, "med-merge-count", `got ${r.inputCount}`);
      assert(r.byteSize > 20, "med-merge-size", `got ${r.byteSize}`);
      assert(r.hasPreview, "med-merge-preview", "missing merge preview");
    } else if (sent.action.op === "explode") {
      const r = reply as { fileCount: number };
      assert(r.fileCount >= 3, "med-explode-files", `got ${r.fileCount}`);
    }
  },
  check(w) {
    assert(w.snapshots.sut.format.length > 0, "med-live-format", "empty format");
    w.collect(w.snapshots.sut.format, "med-format");
  },
});
