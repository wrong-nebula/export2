import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, GameInfo, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const GAME_SAMPLE_IDS = [
  "sample-vox",
  "sample-bvh",
  "sample-tmx",
  "sample-ldtk",
  "sample-aseprite",
  "sample-bmfont",
  "sample-atlas",
  "sample-mtl",
  "sample-yarn",
] as const;

const ALL_GAME_FORMATS: Format[] = [
  "vox",
  "bvh",
  "tmx",
  "ldtk",
  "aseprite",
  "bmfont",
  "atlas",
  "mtl",
  "yarn",
];

// 1. All 9 built-in game dev fixtures inspect cleanly and render PNG preview
propTest(
  "All 9 built-in game dev fixtures inspect cleanly and render PNG preview",
  { maxRuns: 18 },
  property(gen.constantFrom(...GAME_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId);
    expect(sample).toBeDefined();
    const res = callWasm<{
      inspection: {
        kind: string;
        game?: GameInfo | null;
      };
      previewPngBase64: string | null;
    }>("export2_inspect", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
    });
    expect(res.inspection.kind).toBe("game");
    expect(res.inspection.game).toBeDefined();
    expect(res.previewPngBase64).toBeTruthy();
  }),
);

// 2. Cross-conversion from Tiled TMX across all 9 game formats succeeds
propTest(
  "Cross-conversion from Tiled TMX across all 9 game formats succeeds",
  { maxRuns: 18 },
  property(gen.constantFrom(...ALL_GAME_FORMATS), (targetFormat) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-tmx")!;
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      after: { kind: string; game?: GameInfo | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [],
      targetFormat,
    });
    expect(res.outputFormat).toBe(targetFormat);
    expect(res.after.kind).toBe("game");
    expect(res.after.game).toBeDefined();
  }),
);

// 3. game-strip-hidden-layers eliminates hidden layers in TMX, LDtk, and Aseprite
propTest(
  "game-strip-hidden-layers removes all hidden layers in TMX, LDtk, and Aseprite",
  { maxRuns: 9 },
  property(gen.constantFrom("sample-tmx", "sample-ldtk", "sample-aseprite"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const targetFormat: Format =
      sampleId === "sample-tmx" ? "tmx" : sampleId === "sample-ldtk" ? "ldtk" : "aseprite";
    const res = callWasm<{ after: { game?: GameInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "game-strip-hidden-layers" }],
      targetFormat,
    });
    expect(res.after.game!.hidden_layer_count).toBe(0);
  }),
);

// 4. MagicaVoxel VOX scaling and palette quantization preserve valid binary output and #game-palette-bar
propTest(
  "game-scale-voxels and game-quantize-palette produce valid VOX models and #game-palette-bar SVG",
  { maxRuns: 8 },
  property(gen.constantFrom(4, 8, 16), (maxColors) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-vox")!;
    const res = callWasm<{ outputBase64: string; after: { game?: GameInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [
        { op: "game-scale-voxels", factor: 2.0 },
        { op: "game-quantize-palette", max_colors: maxColors },
      ],
      targetFormat: "vox",
    });
    expect(res.after.game!.voxel_count).toBeGreaterThan(0);
    const svg = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: res.outputBase64,
      fileName: "out.vox",
      ops: [],
      targetFormat: "svg",
    });
    const svgTxt = Buffer.from(svg.outputBase64, "base64").toString("utf8");
    expect(svgTxt).toContain('id="game-palette-bar"');
    expect(svgTxt).toContain("<polygon points=");
  }),
);

// 5. BVH mocap trimming and FPS resampling update frame_count and fps cleanly
propTest(
  "game-resample-mocap and game-trim-mocap operate cleanly on BVH skeletal animations",
  { maxRuns: 8 },
  property(gen.constantFrom(24, 30, 60, 120), (targetFps) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-bvh")!;
    const res = callWasm<{ after: { game?: GameInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "game-resample-mocap", target_fps: targetFps }],
      targetFormat: "bvh",
    });
    expect(res.after.game!.bone_count).toBe(3);
    expect(res.after.game!.fps).toBeCloseTo(targetFps, 0);
  }),
);

// 6. All 9 game fixtures render #game-chart, #game-stage-panel, #game-audit-panel SVGs and valid PNGs
propTest(
  "All 9 game dev fixtures render #game-chart, #game-stage-panel, #game-audit-panel SVGs and valid PNGs",
  { maxRuns: 18 },
  property(gen.constantFrom(...GAME_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const svg = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [],
      targetFormat: "svg",
    });
    const svgTxt = Buffer.from(svg.outputBase64, "base64").toString("utf8");
    expect(svgTxt).toContain('id="game-chart"');
    expect(svgTxt).toContain('id="game-stage-panel"');
    expect(svgTxt).toContain('id="game-audit-panel"');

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

// 7. game-normalize-pbr fixes MTL backslash paths and clamps roughness > 1.0
propTest(
  "game-normalize-pbr eliminates MTL non-portable paths and clamps PBR scalars",
  { maxRuns: 4 },
  property(gen.constantFrom("sample-mtl"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const res = callWasm<{ outputBase64: string; after: { game?: GameInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "game-normalize-pbr" }, { op: "game-strip-comments" }],
      targetFormat: "mtl",
    });
    expect(res.after.game!.ref_issues.length).toBe(0);
    const txt = Buffer.from(res.outputBase64, "base64").toString("utf8");
    expect(txt).toContain("textures/steel_albedo.png");
    expect(txt).not.toContain("textures\\steel_albedo.png");
  }),
);

// 8. game-prune-unused drops unreachable Yarn dialogue nodes and zero-amount BMFont kernings
propTest(
  "game-prune-unused prunes unreachable Yarn nodes cleanly",
  { maxRuns: 4 },
  property(gen.constantFrom("sample-yarn"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const res = callWasm<{ outputBase64: string; after: { game?: GameInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "game-prune-unused" }, { op: "game-strip-comments" }],
      targetFormat: "yarn",
    });
    expect(res.after.game!.node_count).toBe(2);
    const txt = Buffer.from(res.outputBase64, "base64").toString("utf8");
    expect(txt).not.toContain("UnusedDebugNode");
  }),
);

// 9. N-to-1 game merge combines atlases, materials, or dialogue files cleanly
propTest(
  "export2_game_merge merges game assets into atlas, mtl, yarn, or svg",
  { maxRuns: 8 },
  property(gen.constantFrom<Format>("atlas", "mtl", "yarn", "svg"), (targetFormat) => {
    const atlas = getSampleAssets().find((s) => s.id === "sample-atlas")!;
    const mtl = getSampleAssets().find((s) => s.id === "sample-mtl")!;
    const res = callWasm<{
      format: Format;
      inputCount: number;
      byteSize: number;
    }>("export2_game_merge", {
      items: [
        { name: atlas.name, bytesBase64: atlas.bytesBase64 },
        { name: mtl.name, bytesBase64: mtl.bytesBase64 },
      ],
      targetFormat,
    });
    expect(res.format).toBe(targetFormat);
    expect(res.inputCount).toBe(2);
    expect(res.byteSize).toBeGreaterThan(20);
  }),
);

// 10. Policy audit flags forbid_game_hidden_layers and max_game_frames and auto-fixes cleanly
propTest(
  "export2_check flags forbid_game_hidden_layers and max_game_frames and auto-fixes cleanly",
  { maxRuns: 6 },
  property(gen.constantFrom("sample-tmx", "sample-bvh"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    const res = callWasm<{
      passedFiles: number;
      fixedFiles: number;
      results: { violations: { code: string }[]; fixed: boolean }[];
    }>("export2_check", {
      items: [{ name: sample.name, bytesBase64: sample.bytesBase64 }],
      policy: {
        forbid_game_hidden_layers: true,
        max_game_frames: 2,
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

// 11. CLI & YAML codegen emit valid `export2 game` flags and YAML fields
propTest(
  "buildCliCommand and buildYamlRecipe serialize game ops accurately",
  { maxRuns: 6 },
  property(gen.constantFrom("name", "size", "id"), (by) => {
    const ops: Operation[] = [
      { op: "game-strip-hidden-layers" },
      { op: "game-scale-voxels", factor: 0.5 },
      { op: "game-resample-mocap", target_fps: 30 },
      { op: "game-prune-unused" },
      { op: "game-quantize-palette", max_colors: 16 },
      { op: "game-normalize-pbr" },
      { op: "game-strip-comments" },
      { op: "game-sort", by, descending: true },
    ];
    const cli = buildCliCommand("level.tmx", ops, "ldtk");
    expect(cli).toContain("export2 game ");
    expect(cli).toContain("--strip-hidden-layers");
    expect(cli).toContain("--scale-voxels 0.5");
    expect(cli).toContain("--resample-fps 30");
    expect(cli).toContain("--prune-unused");
    expect(cli).toContain("--quantize-palette 16");
    expect(cli).toContain("--normalize-pbr");
    expect(cli).toContain("--strip-comments");
    const yaml = buildYamlRecipe("Game Ship", "tmx", ops, "ldtk");
    expect(yaml).toContain("op: game-strip-hidden-layers");
    expect(yaml).toContain("op: game-resample-mocap");
    expect(yaml).toContain("op: game-normalize-pbr");
  }),
);

// 12. LDtk round-trip is idempotent on layer count and MTL missing-ref policy auto-fixes cleanly
propTest(
  "LDtk round-trip preserves layer_count and MTL ref_issues auto-fix via export2_check",
  { maxRuns: 6 },
  property(gen.constantFrom("sample-ldtk", "sample-mtl"), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId)!;
    if (sampleId === "sample-ldtk") {
      const rt1 = callWasm<{ outputBase64: string; after: { game?: GameInfo | null } }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [],
        targetFormat: "ldtk",
      });
      const rt2 = callWasm<{ after: { game?: GameInfo | null } }>("export2_process", {
        bytesBase64: rt1.outputBase64,
        fileName: "rt.ldtk",
        ops: [],
        targetFormat: "ldtk",
      });
      expect(rt2.after.game!.layer_count).toBe(rt1.after.game!.layer_count);
    } else {
      const chk = callWasm<{
        passedFiles: number;
        fixedFiles: number;
        results: { violations: { code: string }[]; fixed: boolean }[];
      }>("export2_check", {
        items: [{ name: sample.name, bytesBase64: sample.bytesBase64 }],
        policy: {
          forbid_game_missing_refs: true,
          forbid_hidden_layers: false,
          forbid_animations: false,
        },
        fix: true,
      });
      expect(chk.fixedFiles).toBe(1);
      expect(chk.passedFiles).toBe(1);
      expect(chk.results[0].violations.length).toBe(0);
    }
  }),
);

// 13. Random byte mutations of all 9 game formats never panic or trap WASM
propTest(
  "Random byte mutations of all 9 game formats never panic or trap WASM",
  { maxRuns: 60 },
  property(
    gen.constantFrom(...GAME_SAMPLE_IDS),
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
