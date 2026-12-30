import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, Operation, TelemetryInfo } from "../src/types";
import { callWasm } from "./wasmHarness";

const TELEM_SAMPLE_IDS = [
  "sample-dbc",
  "sample-canasc",
  "sample-candump",
  "sample-mcap",
  "sample-urdf",
  "sample-gsdf",
  "sample-nmea",
  "sample-influxlp",
  "sample-waypoints",
] as const;

const ALL_TELEM_FORMATS: Format[] = [
  "dbc",
  "canasc",
  "candump",
  "mcap",
  "urdf",
  "gsdf",
  "nmea",
  "influxlp",
  "waypoints",
];

// 1. All 9 built-in automotive/robotics/IoT telemetry fixtures inspect cleanly and render PNG preview
propTest(
  "All 9 built-in telemetry fixtures inspect cleanly and render PNG preview",
  { maxRuns: 18 },
  property(gen.constantFrom(...TELEM_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId);
    expect(sample).toBeDefined();
    const res = callWasm<{
      inspection: {
        kind: string;
        telemetry?: TelemetryInfo | null;
      };
      previewPngBase64: string | null;
    }>("export2_inspect", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
    });
    expect(res.inspection.kind).toBe("telemetry");
    expect(res.inspection.telemetry).toBeDefined();
    expect(res.previewPngBase64).toBeTruthy();
  }),
);

// 2. Cross-conversion from SocketCAN candump across all 9 telemetry formats succeeds
propTest(
  "Cross-conversion from SocketCAN candump across all 9 telemetry formats succeeds",
  { maxRuns: 18 },
  property(gen.constantFrom(...ALL_TELEM_FORMATS), (targetFormat) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-candump")!;
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      after: { kind: string; telemetry?: TelemetryInfo | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "telem-strip-errors" }],
      targetFormat,
    });
    expect(res.outputFormat).toBe(targetFormat);
    expect(res.after.kind).toBe("telemetry");
    expect(res.after.telemetry).toBeDefined();
  }),
);

// 3. telem-strip-errors eliminates CAN ErrorFrame, SocketCAN CAN_ERR_FLAG, and corrupt NMEA checksums
propTest(
  "telem-strip-errors removes error frames and bad NMEA checksums cleanly",
  { maxRuns: 9 },
  property(gen.constantFrom("sample-canasc", "sample-candump", "sample-nmea"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const targetFormat: Format =
      sampleId === "sample-canasc" ? "canasc" : sampleId === "sample-candump" ? "candump" : "nmea";
    const res = callWasm<{ after: { telemetry?: TelemetryInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "telem-strip-errors" }],
      targetFormat,
    });
    expect(res.after.telemetry!.error_count).toBe(0);
  }),
);

// 4. telem-anonymize-gps masks high-precision GPS PII in NMEA and MAVLink waypoints
propTest(
  "telem-anonymize-gps masks high-precision GPS PII in NMEA and Waypoints",
  { maxRuns: 6 },
  property(gen.constantFrom("sample-nmea", "sample-waypoints"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const targetFormat: Format = sampleId === "sample-nmea" ? "nmea" : "waypoints";
    const res = callWasm<{ after: { telemetry?: TelemetryInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [
        { op: "telem-strip-errors" },
        { op: "telem-anonymize-gps", precision_decimals: 2, shift_lat: 0, shift_lon: 0 },
      ],
      targetFormat,
    });
    expect(res.after.telemetry!.gps_pii_count).toBe(0);
  }),
);

// 5. telem-audit-robot repairs missing URDF link mass and revolute joint limits
propTest(
  "telem-audit-robot repairs URDF link mass and revolute joint limits",
  { maxRuns: 4 },
  property(gen.constantFrom("urdf", "gsdf") as ReturnType<typeof gen.constantFrom<Format>>, (targetFormat) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-urdf")!;
    const res = callWasm<{ after: { telemetry?: TelemetryInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "telem-audit-robot" }],
      targetFormat,
    });
    expect(res.after.telemetry!.robot_issues.length).toBe(0);
  }),
);

// 6. All 9 telemetry fixtures render #telem-chart, #telem-stage-panel, #telem-audit-panel SVGs and PNGs
propTest(
  "All 9 telemetry fixtures render #telem-chart SVGs and valid PNGs",
  { maxRuns: 18 },
  property(gen.constantFrom(...TELEM_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const svg = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [],
      targetFormat: "svg",
    });
    const svgTxt = Buffer.from(svg.outputBase64, "base64").toString("utf8");
    expect(svgTxt).toContain('id="telem-chart"');
    expect(svgTxt).toContain('id="telem-stage-panel"');
    expect(svgTxt).toContain('id="telem-audit-panel"');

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

// 7. telem-normalize-units converts mph/degF to SI in DBC and InfluxDB LP
propTest(
  "telem-normalize-units converts imperial units to SI in DBC and InfluxDB LP",
  { maxRuns: 6 },
  property(gen.constantFrom("sample-dbc", "sample-influxlp"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const targetFormat: Format = sampleId === "sample-dbc" ? "dbc" : "influxlp";
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "telem-normalize-units" }],
      targetFormat,
    });
    const txt = Buffer.from(res.outputBase64, "base64").toString("utf8");
    expect(txt).not.toContain("degF");
    expect(txt).not.toContain('"mph"');
  }),
);

// 8. N-to-1 telemetry merge combines SocketCAN + MCAP cleanly
propTest(
  "export2_telemetry_merge merges CAN and ROS 2 MCAP recordings into target formats",
  { maxRuns: 8 },
  property(gen.constantFrom<Format>("candump", "mcap", "influxlp", "svg"), (targetFormat) => {
    const cd = getSampleAssets().find((s) => s.id === "sample-candump")!;
    const mcap = getSampleAssets().find((s) => s.id === "sample-mcap")!;
    const res = callWasm<{
      format: Format;
      inputCount: number;
      byteSize: number;
    }>("export2_telemetry_merge", {
      items: [
        { name: cd.name, bytesBase64: cd.bytesBase64 },
        { name: mcap.name, bytesBase64: mcap.bytesBase64 },
      ],
      targetFormat,
    });
    expect(res.format).toBe(targetFormat);
    expect(res.inputCount).toBe(2);
    expect(res.byteSize).toBeGreaterThan(20);
  }),
);

// 9. Policy check flags forbid_telem_errors, forbid_telem_gps_pii, and forbid_robot_invalid_joints and auto-fixes cleanly
propTest(
  "export2_check flags and auto-fixes telemetry errors, GPS PII, and invalid robot joints",
  { maxRuns: 9 },
  property(gen.constantFrom("sample-canasc", "sample-nmea", "sample-urdf"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const res = callWasm<{
      passedFiles: number;
      fixedFiles: number;
      results: { violations: { code: string }[]; fixed: boolean }[];
    }>("export2_check", {
      items: [{ name: sample.name, bytesBase64: sample.bytesBase64 }],
      policy: {
        forbid_telem_errors: true,
        forbid_telem_gps_pii: true,
        forbid_robot_invalid_joints: true,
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

// 10. CLI & YAML codegen emit valid `export2 telemetry` flags and YAML fields
propTest(
  "buildCliCommand and buildYamlRecipe serialize telemetry ops accurately",
  { maxRuns: 6 },
  property(gen.constantFrom("time", "id", "name"), (by) => {
    const ops: Operation[] = [
      { op: "telem-strip-errors" },
      { op: "telem-rebase-time", start_sec: 0 },
      { op: "telem-resample", target_hz: 20 },
      { op: "telem-anonymize-gps", precision_decimals: 2, shift_lat: 0.15, shift_lon: -0.25 },
      { op: "telem-clamp-limits", max_altitude_m: 120, max_speed_mps: 10, max_effort: 80 },
      { op: "telem-normalize-units" },
      { op: "telem-audit-robot" },
      { op: "telem-sort", by, descending: true },
    ];
    const cli = buildCliCommand("trace.candump", ops, "mcap");
    expect(cli).toContain("export2 telemetry ");
    expect(cli).toContain("--strip-errors");
    expect(cli).toContain("--rebase-time 0");
    expect(cli).toContain("--resample-hz 20");
    expect(cli).toContain("--anonymize-gps 2");
    expect(cli).toContain("--shift-lat 0.15");
    expect(cli).toContain("--shift-lon -0.25");
    expect(cli).toContain("--max-altitude-m 120");
    expect(cli).toContain("--normalize-units");
    expect(cli).toContain("--audit-robot");
    const yaml = buildYamlRecipe("Telemetry Ship", "candump", ops, "mcap");
    expect(yaml).toContain("op: telem-strip-errors");
    expect(yaml).toContain("op: telem-resample");
    expect(yaml).toContain("op: telem-audit-robot");
  }),
);

// 11. DBC filter-ids reduces signals cleanly & InfluxDB LP rebase preserves real duration
propTest(
  "telem-filter-ids filters DBC signals and InfluxDB LP rebase keeps duration accurate",
  { maxRuns: 6 },
  property(gen.constantFrom("0x100", "0x201"), (canId) => {
    const dbc = getSampleAssets().find((s) => s.id === "sample-dbc")!;
    const filt = callWasm<{ after: { telemetry?: TelemetryInfo | null } }>("export2_process", {
      bytesBase64: dbc.bytesBase64,
      fileName: dbc.name,
      ops: [{ op: "telem-filter-ids", can_ids: [canId], topics: [], query: null }],
      targetFormat: "dbc",
    });
    expect(filt.after.telemetry!.signal_count).toBeGreaterThan(0);
    expect(filt.after.telemetry!.signal_count).toBeLessThan(4);

    const lp = getSampleAssets().find((s) => s.id === "sample-influxlp")!;
    const rebased = callWasm<{ after: { telemetry?: TelemetryInfo | null } }>("export2_process", {
      bytesBase64: lp.bytesBase64,
      fileName: lp.name,
      ops: [{ op: "telem-rebase-time", start_sec: 0 }],
      targetFormat: "influxlp",
    });
    expect(rebased.after.telemetry!.duration_sec).toBeLessThan(1000);
  }),
);

// 12. Random byte mutations of all 9 telemetry formats never panic or trap WASM
propTest(
  "Random byte mutations of all 9 telemetry formats never panic or trap WASM",
  { maxRuns: 60 },
  property(
    gen.constantFrom(...TELEM_SAMPLE_IDS),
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
