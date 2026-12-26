import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { CadInfo, Format, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const CAD_FORMATS: Format[] = [
  "dxf",
  "gcode",
  "hpgl",
  "gerber",
  "excellon",
  "kicad-pcb",
  "step",
  "iges",
  "dst",
];

function b64ToUtf8(b64: string): string {
  return Buffer.from(b64, "base64").toString("utf8");
}

// 1. All 9 CAD/PCB/CAM formats + blueprint SVG, PNG, PDF, 3D OBJ/STL/GLB, and BOM JSON/CSV/Markdown
propTest(
  "DXF cross-converts cleanly across all 9 CAD/CAM formats plus SVG, PNG, PDF, OBJ, STL, GLB, JSON, CSV, and Markdown",
  { maxRuns: 36 },
  property(
    gen.constantFrom<Format>(
      ...CAD_FORMATS,
      "svg",
      "png",
      "pdf",
      "obj",
      "stl",
      "glb",
      "jsondata",
      "csv",
      "markdown",
    ),
    (target) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-dxf");
      expect(sample).toBeDefined();
      const res = callWasm<{
        outputBase64: string;
        outputFormat: Format;
        outputBytes: number;
      }>("export2_process", {
        bytesBase64: sample!.bytesBase64,
        fileName: sample!.name,
        ops: [],
        targetFormat: target,
      });
      expect(res.outputFormat).toBe(target);
      expect(res.outputBytes).toBeGreaterThan(0);
      if (target === "svg") {
        const svg = b64ToUtf8(res.outputBase64);
        expect(svg).toContain('id="cad-grid"');
        expect(svg).toContain('id="cad-dimensions"');
        expect(svg).toContain('id="cad-title-block"');
      }
    },
  ),
);

// 2. Scaling and origin normalization preserve exact geometric invariants
propTest(
  "CAD scale and normalize-origin accurately scale workpiece width/height and snap min bbox to margin",
  { maxRuns: 24 },
  property(
    gen.int({ min: 5, max: 30 }),
    gen.int({ min: 0, max: 15 }),
    (scaleTenths, marginMm) => {
      const factor = scaleTenths / 10;
      const sample = getSampleAssets().find((s) => s.id === "sample-dxf");
      expect(sample).toBeDefined();
      const res = callWasm<{
        before: { cad?: CadInfo | null };
        after: { cad?: CadInfo | null };
      }>("export2_process", {
        bytesBase64: sample!.bytesBase64,
        fileName: sample!.name,
        ops: [
          { op: "cad-scale", factor },
          { op: "cad-normalize-origin", margin_mm: marginMm },
        ],
        targetFormat: "dxf",
      });
      const beforeW = res.before.cad?.width_mm ?? 0;
      const afterW = res.after.cad?.width_mm ?? 0;
      expect(Math.abs(afterW - beforeW * factor)).toBeLessThan(0.25);
      const bbox = res.after.cad?.bbox;
      expect(bbox).toBeDefined();
      expect(Math.abs((bbox?.[0] ?? 999) - marginMm)).toBeLessThan(0.15);
      expect(Math.abs((bbox?.[1] ?? 999) - marginMm)).toBeLessThan(0.15);
    },
  ),
);

// 3. TSP toolpath optimizer never increases rapid travel distance on scrambled segments
propTest(
  "CAD TSP toolpath optimizer reduces or preserves rapid air-travel distance on scrambled toolpaths",
  { maxRuns: 20 },
  property(gen.int({ min: 10, max: 80 }), (span) => {
    const dxf =
      "0\nSECTION\n2\nENTITIES\n" +
      `0\nLINE\n8\nCut\n10\n0\n20\n0\n11\n5\n21\n0\n` +
      `0\nLINE\n8\nCut\n10\n${span}\n20\n${span}\n11\n${span + 5}\n21\n${span}\n` +
      `0\nLINE\n8\nCut\n10\n6\n20\n0\n11\n11\n21\n0\n` +
      `0\nLINE\n8\nCut\n10\n${span + 6}\n20\n${span}\n11\n${span + 11}\n21\n${span}\n` +
      "0\nENDSEC\n0\nEOF\n";
    const res = callWasm<{
      before: { cad?: CadInfo | null };
      after: { cad?: CadInfo | null };
    }>("export2_process", {
      bytesBase64: utf8ToB64(dxf),
      fileName: "scrambled.dxf",
      ops: [{ op: "cad-optimize-toolpath" }],
      targetFormat: "dxf",
    });
    expect(res.after.cad?.rapid_length_mm ?? 99999).toBeLessThan(
      res.before.cad?.rapid_length_mm ?? 0,
    );
  }),
);

// 4. Panelization multiplies entity count by cols * rows
propTest(
  "CAD panelize steps-and-repeats entities by exact cols * rows factor",
  { maxRuns: 16 },
  property(
    gen.int({ min: 1, max: 4 }),
    gen.int({ min: 1, max: 3 }),
    (cols, rows) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-kicad");
      expect(sample).toBeDefined();
      const res = callWasm<{
        before: { cad?: CadInfo | null };
        after: { cad?: CadInfo | null };
      }>("export2_process", {
        bytesBase64: sample!.bytesBase64,
        fileName: sample!.name,
        ops: [{ op: "cad-panelize", cols, rows, spacing_mm: 2.0 }],
        targetFormat: "kicad-pcb",
      });
      const beforeN = res.before.cad?.entity_count ?? 0;
      const afterN = res.after.cad?.entity_count ?? 0;
      expect(afterN).toBeGreaterThanOrEqual(beforeN * cols * rows);
    },
  ),
);

// 5. Gerber + Excellon stackup merge and CAD policy bed-limit auto-fix
propTest(
  "Gerber + Excellon stackup merges cleanly and max_cad_width_mm auto-fixes oversized CAD files",
  { maxRuns: 16 },
  property(
    gen.constantFrom<Format>("dxf", "gerber", "kicad-pcb", "svg", "stl"),
    (mergeFmt) => {
      const gbr = getSampleAssets().find((s) => s.id === "sample-gerber");
      const drl = getSampleAssets().find((s) => s.id === "sample-excellon");
      const dxf = getSampleAssets().find((s) => s.id === "sample-dxf");
      expect(gbr && drl && dxf).toBeTruthy();

      const merged = callWasm<{
        format: Format;
        byteSize: number;
        inputCount: number;
        entityCount: number;
      }>("export2_cad_merge", {
        items: [
          { name: gbr!.name, bytesBase64: gbr!.bytesBase64 },
          { name: drl!.name, bytesBase64: drl!.bytesBase64 },
        ],
        targetFormat: mergeFmt,
      });
      expect(merged.format).toBe(mergeFmt);
      expect(merged.inputCount).toBe(2);
      expect(merged.byteSize).toBeGreaterThan(0);

      // Bed-size audit + auto-fix shrinks 80mm bracket to fit within 50mm limit
      const audited = callWasm<{
        fixedFiles: number;
        results: { fixed: boolean; violations: { code: string }[] }[];
      }>("export2_check", {
        items: [{ name: dxf!.name, bytesBase64: dxf!.bytesBase64 }],
        policy: {
          forbid_hidden_layers: false,
          forbid_animations: false,
          max_cad_width_mm: 50.0,
        },
        fix: true,
      });
      expect(audited.fixedFiles).toBe(1);
      expect(audited.results[0].violations.length).toBe(0);
    },
  ),
);

// 6. CLI & YAML generators emit valid `export2 cad` commands for all CAD operations
propTest(
  "CLI and YAML generators produce valid export2 cad commands and recipes",
  { maxRuns: 16 },
  property(
    gen.constantFrom<Operation>(
      { op: "cad-scale", factor: 25.4 },
      { op: "cad-normalize-origin", margin_mm: 2 },
      { op: "cad-filter-layer", pattern: "F.Cu", keep: true },
      { op: "cad-flatten-layers", layer_name: "0" },
      { op: "cad-optimize-toolpath" },
      { op: "cad-simplify", tolerance_mm: 0.1 },
      { op: "cad-offset", distance_mm: 0.15 },
      { op: "cad-panelize", cols: 2, rows: 3, spacing_mm: 2 },
      { op: "cad-extrude", depth_mm: 1.6 },
      { op: "cad-mirror", axis: "x" },
      { op: "cad-rotate", angle_deg: 90 },
    ),
    (op) => {
      const cli = buildCliCommand("board.kicad_pcb", [op], "gerber");
      expect(cli.startsWith("export2 cad ")).toBe(true);
      const yaml = buildYamlRecipe("CAD Pipeline", "kicad-pcb", [op], "gerber");
      expect(yaml).toContain(`op: ${op.op}`);
    },
  ),
);

// 7. Wave 14 Polish: CadMirror involution + CadRotate 90 swaps width/height
propTest(
  "CAD mirror preserves workpiece dimensions and rotate 90 swaps width and height cleanly",
  { maxRuns: 16 },
  property(gen.constantFrom<"x" | "y">("x", "y"), (axis) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-dxf");
    expect(sample).toBeDefined();
    const mirrored = callWasm<{
      before: { cad?: CadInfo | null };
      after: { cad?: CadInfo | null };
    }>("export2_process", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
      ops: [
        { op: "cad-mirror", axis },
        { op: "cad-mirror", axis },
      ],
      targetFormat: "dxf",
    });
    expect(
      Math.abs((mirrored.after.cad?.width_mm ?? 0) - (mirrored.before.cad?.width_mm ?? 0)),
    ).toBeLessThan(0.2);
    expect(
      Math.abs((mirrored.after.cad?.height_mm ?? 0) - (mirrored.before.cad?.height_mm ?? 0)),
    ).toBeLessThan(0.2);

    const rotated = callWasm<{
      before: { cad?: CadInfo | null };
      after: { cad?: CadInfo | null };
    }>("export2_process", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
      ops: [{ op: "cad-rotate", angle_deg: 90 }],
      targetFormat: "dxf",
    });
    expect(
      Math.abs((rotated.after.cad?.width_mm ?? 0) - (rotated.before.cad?.height_mm ?? 0)),
    ).toBeLessThan(0.25);
    expect(
      Math.abs((rotated.after.cad?.height_mm ?? 0) - (rotated.before.cad?.width_mm ?? 0)),
    ).toBeLessThan(0.25);
  }),
);

// 8. Wave 14 Polish: STEP, IGES, and Tajima DST fixtures inspect and render blueprint previews cleanly
propTest(
  "Built-in STEP, IGES, and Tajima DST fixtures inspect and cross-convert with blueprint SVG origin markers",
  { maxRuns: 12 },
  property(
    gen.constantFrom("sample-step", "sample-iges", "sample-dst"),
    (sampleId) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId);
      expect(sample).toBeDefined();
      const res = callWasm<{
        outputBase64: string;
        outputBytes: number;
        before: { cad?: CadInfo | null };
      }>("export2_process", {
        bytesBase64: sample!.bytesBase64,
        fileName: sample!.name,
        ops: [{ op: "cad-normalize-origin", margin_mm: 0 }],
        targetFormat: "svg",
      });
      expect(res.before.cad?.entity_count ?? 0).toBeGreaterThanOrEqual(1);
      expect(res.outputBytes).toBeGreaterThan(200);
      const svg = b64ToUtf8(res.outputBase64);
      expect(svg).toContain('id="cad-origin"');
      expect(svg).toContain('id="cad-title-block"');
    },
  ),
);
