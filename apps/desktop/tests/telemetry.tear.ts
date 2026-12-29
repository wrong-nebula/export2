import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { getSampleAssets } from "../src/samples";
import type { Format, Operation, TelemetryInfo } from "../src/types";
import { callWasm } from "./wasmHarness";

const TELEM_TARGETS: Format[] = ["candump", "canasc", "mcap", "influxlp", "dbc"];

class TelemetryHost {
  format: Format = "candump";
  bytesBase64 = "";
  messageCount = 0;

  constructor() {
    this.resetTrace();
  }

  resetTrace(): { format: Format; messageCount: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-candump")!;
    const insp = callWasm<{ inspection: { telemetry?: TelemetryInfo | null } }>("export2_inspect", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
    });
    this.format = "candump";
    this.bytesBase64 = sample.bytesBase64;
    this.messageCount = insp.inspection.telemetry?.message_count ?? 0;
    return { format: this.format, messageCount: this.messageCount };
  }

  convertTelemetry(target: Format): { format: Format; hasPreview: boolean; telemKind: string } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { telemetry?: TelemetryInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `trace.${this.format}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.messageCount = res.after.telemetry?.message_count ?? 0;
    return {
      format: res.outputFormat,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
      telemKind: res.after.telemetry?.telemetry_kind ?? "",
    };
  }

  cleanAndRebase(): { errorCount: number } {
    const ops: Operation[] = [
      { op: "telem-strip-errors" },
      { op: "telem-rebase-time", start_sec: 0 },
      { op: "telem-sort", by: "time", descending: false },
    ];
    const res = callWasm<{
      outputBase64: string;
      after: { telemetry?: TelemetryInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `trace.${this.format}`,
      ops,
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.messageCount = res.after.telemetry?.message_count ?? 0;
    return { errorCount: res.after.telemetry?.error_count ?? 0 };
  }

  auditUrdf(): { robotIssues: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-urdf")!;
    const res = callWasm<{ after: { telemetry?: TelemetryInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "telem-audit-robot" }],
      targetFormat: "gsdf",
    });
    return { robotIssues: res.after.telemetry?.robot_issues.length ?? 0 };
  }

  maskGps(): { gpsPii: number; errorCount: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-nmea")!;
    const res = callWasm<{ after: { telemetry?: TelemetryInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [
        { op: "telem-strip-errors" },
        { op: "telem-anonymize-gps", precision_decimals: 2, shift_lat: 0, shift_lon: 0 },
      ],
      targetFormat: "waypoints",
    });
    return {
      gpsPii: res.after.telemetry?.gps_pii_count ?? 0,
      errorCount: res.after.telemetry?.error_count ?? 0,
    };
  }

  renderDiagram(): { hasChart: boolean; hasStage: boolean; hasAudit: boolean } {
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `trace.${this.format}`,
      ops: [],
      targetFormat: "svg",
    });
    const svg = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return {
      hasChart: svg.includes('id="telem-chart"'),
      hasStage: svg.includes('id="telem-stage-panel"'),
      hasAudit: svg.includes('id="telem-audit-panel"'),
    };
  }

  mergeTraces(): { inputCount: number; byteSize: number; hasPreview: boolean } {
    const cd = getSampleAssets().find((s) => s.id === "sample-candump")!;
    const mcap = getSampleAssets().find((s) => s.id === "sample-mcap")!;
    const res = callWasm<{
      inputCount: number;
      byteSize: number;
      previewPngBase64?: string | null;
    }>("export2_telemetry_merge", {
      items: [
        { name: cd.name, bytesBase64: cd.bytesBase64 },
        { name: mcap.name, bytesBase64: mcap.bytesBase64 },
      ],
      targetFormat: "candump",
    });
    return {
      inputCount: res.inputCount,
      byteSize: res.byteSize,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  explodeTrace(): { fileCount: number } {
    const exp = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: this.bytesBase64,
      fileName: `trace.${this.format}`,
    });
    return { fileCount: exp.receipt.file_count };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "clean" }
  | { op: "urdf" }
  | { op: "gps" }
  | { op: "diagram" }
  | { op: "merge" }
  | { op: "explode" };

const sut = host({
  open: () => new TelemetryHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.resetTrace();
      case "convert":
        return app.convertTelemetry(a.target);
      case "clean":
        return app.cleanAndRebase();
      case "urdf":
        return app.auditUrdf();
      case "gps":
        return app.maskGps();
      case "diagram":
        return app.renderDiagram();
      case "merge":
        return app.mergeTraces();
      case "explode":
        return app.explodeTrace();
    }
  },
  observe: (app) => ({
    format: app.format,
    messageCount: app.messageCount,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-telemetry-robotics-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "clean" }, 1),
      choice<Act>({ op: "urdf" }, 1),
      choice<Act>({ op: "gps" }, 1),
      choice<Act>({ op: "diagram" }, 1),
      choice<Act>({ op: "merge" }, 1),
      choice<Act>({ op: "explode" }, 1),
    ];
    for (const fmt of TELEM_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; hasPreview: boolean; telemKind: string };
      assert(r.format === sent.action.target, "telem-format-preserved", `got ${r.format}`);
      assert(r.hasPreview, "telem-preview-png", `missing preview for ${r.format}`);
      assert(r.telemKind.length > 0, "telem-kind-nonempty", `empty telemKind for ${r.format}`);
    } else if (sent.action.op === "clean") {
      const r = reply as { errorCount: number };
      assert(r.errorCount === 0, "telem-zero-errors", `got ${r.errorCount}`);
    } else if (sent.action.op === "urdf") {
      const r = reply as { robotIssues: number };
      assert(r.robotIssues === 0, "urdf-zero-issues", `got ${r.robotIssues}`);
    } else if (sent.action.op === "gps") {
      const r = reply as { gpsPii: number; errorCount: number };
      assert(r.gpsPii === 0, "gps-pii-masked", `got ${r.gpsPii}`);
      assert(r.errorCount === 0, "gps-zero-errors", `got ${r.errorCount}`);
    } else if (sent.action.op === "diagram") {
      const r = reply as { hasChart: boolean; hasStage: boolean; hasAudit: boolean };
      assert(r.hasChart && r.hasStage && r.hasAudit, "telem-svg-panels", JSON.stringify(r));
    } else if (sent.action.op === "merge") {
      const r = reply as { inputCount: number; byteSize: number; hasPreview: boolean };
      assert(r.inputCount === 2, "telem-merge-count", `got ${r.inputCount}`);
      assert(r.byteSize > 20, "telem-merge-nonempty", `got ${r.byteSize}`);
      assert(r.hasPreview, "telem-merge-preview", "missing merge preview");
    } else if (sent.action.op === "explode") {
      const r = reply as { fileCount: number };
      assert(r.fileCount >= 2, "telem-explode-files", `got ${r.fileCount}`);
    }
  },
  label(_w, obs) {
    return [`telem-format/${obs.sut.format}`];
  },
});
