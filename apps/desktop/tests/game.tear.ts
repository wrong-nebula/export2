import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { getSampleAssets } from "../src/samples";
import type { Format, GameInfo, Operation } from "../src/types";
import { callWasm } from "./wasmHarness";

const GAME_TARGETS: Format[] = ["tmx", "ldtk", "atlas", "mtl", "yarn"];

class GameHost {
  format: Format = "tmx";
  bytesBase64 = "";
  layerCount = 2;

  constructor() {
    this.resetLevel();
  }

  resetLevel(): { format: Format; layerCount: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-tmx")!;
    const insp = callWasm<{ inspection: { game?: GameInfo | null } }>("export2_inspect", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
    });
    this.format = "tmx";
    this.bytesBase64 = sample.bytesBase64;
    this.layerCount = insp.inspection.game?.layer_count ?? 0;
    return { format: this.format, layerCount: this.layerCount };
  }

  convertGame(target: Format): { format: Format; hasPreview: boolean; gameKind: string } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { game?: GameInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `asset.${this.format}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.layerCount = res.after.game?.layer_count ?? 0;
    return {
      format: res.outputFormat,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
      gameKind: res.after.game?.game_kind ?? "",
    };
  }

  stripAndPrune(): { hiddenCount: number } {
    const ops: Operation[] = [
      { op: "game-strip-hidden-layers" },
      { op: "game-prune-unused" },
      { op: "game-sort", by: "name", descending: false },
    ];
    const res = callWasm<{
      outputBase64: string;
      after: { game?: GameInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `asset.${this.format}`,
      ops,
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.layerCount = res.after.game?.layer_count ?? 0;
    return { hiddenCount: res.after.game?.hidden_layer_count ?? 0 };
  }

  voxelScaleAndQuantize(maxColors: number): { voxelCount: number; hasPaletteBar: boolean } {
    const sample = getSampleAssets().find((s) => s.id === "sample-vox")!;
    const res = callWasm<{
      outputBase64: string;
      after: { game?: GameInfo | null };
    }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [
        { op: "game-scale-voxels", factor: 2.0 },
        { op: "game-quantize-palette", max_colors: maxColors },
      ],
      targetFormat: "vox",
    });
    const svg = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: res.outputBase64,
      fileName: "out.vox",
      ops: [],
      targetFormat: "svg",
    });
    const svgTxt = Buffer.from(svg.outputBase64, "base64").toString("utf8");
    return {
      voxelCount: res.after.game?.voxel_count ?? 0,
      hasPaletteBar: svgTxt.includes('id="game-palette-bar"') && svgTxt.includes("<polygon points="),
    };
  }

  resampleMocap(): { boneCount: number; fps: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-bvh")!;
    const res = callWasm<{ after: { game?: GameInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "game-resample-mocap", target_fps: 30 }],
      targetFormat: "bvh",
    });
    return {
      boneCount: res.after.game?.bone_count ?? 0,
      fps: res.after.game?.fps ?? 0,
    };
  }

  normalizePbr(): { refIssues: number } {
    const sample = getSampleAssets().find((s) => s.id === "sample-mtl")!;
    const res = callWasm<{ after: { game?: GameInfo | null } }>("export2_process", {
      bytesBase64: sample.bytesBase64,
      fileName: sample.name,
      ops: [{ op: "game-normalize-pbr" }, { op: "game-strip-comments" }],
      targetFormat: "mtl",
    });
    return { refIssues: res.after.game?.ref_issues.length ?? 0 };
  }

  renderDiagram(): { hasChart: boolean; hasStage: boolean; hasAudit: boolean } {
    const res = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `asset.${this.format}`,
      ops: [],
      targetFormat: "svg",
    });
    const svg = Buffer.from(res.outputBase64, "base64").toString("utf8");
    return {
      hasChart: svg.includes('id="game-chart"'),
      hasStage: svg.includes('id="game-stage-panel"'),
      hasAudit: svg.includes('id="game-audit-panel"'),
    };
  }

  mergeAssets(): { inputCount: number; byteSize: number; hasPreview: boolean } {
    const atlas = getSampleAssets().find((s) => s.id === "sample-atlas")!;
    const mtl = getSampleAssets().find((s) => s.id === "sample-mtl")!;
    const res = callWasm<{
      inputCount: number;
      byteSize: number;
      previewPngBase64?: string | null;
    }>("export2_game_merge", {
      items: [
        { name: atlas.name, bytesBase64: atlas.bytesBase64 },
        { name: mtl.name, bytesBase64: mtl.bytesBase64 },
      ],
      targetFormat: "atlas",
    });
    return {
      inputCount: res.inputCount,
      byteSize: res.byteSize,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  explodeAsset(): { fileCount: number } {
    const exp = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: this.bytesBase64,
      fileName: `asset.${this.format}`,
    });
    return { fileCount: exp.receipt.file_count };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "strip" }
  | { op: "vox"; maxColors: number }
  | { op: "mocap" }
  | { op: "pbr" }
  | { op: "diagram" }
  | { op: "merge" }
  | { op: "explode" };

const sut = host({
  open: () => new GameHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.resetLevel();
      case "convert":
        return app.convertGame(a.target);
      case "strip":
        return app.stripAndPrune();
      case "vox":
        return app.voxelScaleAndQuantize(a.maxColors);
      case "mocap":
        return app.resampleMocap();
      case "pbr":
        return app.normalizePbr();
      case "diagram":
        return app.renderDiagram();
      case "merge":
        return app.mergeAssets();
      case "explode":
        return app.explodeAsset();
    }
  },
  observe: (app) => ({
    format: app.format,
    layerCount: app.layerCount,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-game-dev-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 1),
      choice<Act>({ op: "strip" }, 1),
      choice<Act>({ op: "vox", maxColors: 8 }, 1),
      choice<Act>({ op: "mocap" }, 1),
      choice<Act>({ op: "pbr" }, 1),
      choice<Act>({ op: "diagram" }, 1),
      choice<Act>({ op: "merge" }, 1),
      choice<Act>({ op: "explode" }, 1),
    ];
    for (const fmt of GAME_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; hasPreview: boolean; gameKind: string };
      assert(r.format === sent.action.target, "game-format-preserved", `got ${r.format}`);
      assert(r.hasPreview, "game-preview-png", `missing preview for ${r.format}`);
      assert(r.gameKind.length > 0, "game-kind-nonempty", `empty gameKind for ${r.format}`);
    } else if (sent.action.op === "strip") {
      const r = reply as { hiddenCount: number };
      assert(r.hiddenCount === 0, "game-zero-hidden", `got ${r.hiddenCount}`);
    } else if (sent.action.op === "vox") {
      const r = reply as { voxelCount: number; hasPaletteBar: boolean };
      assert(r.voxelCount > 0, "vox-nonempty", `got ${r.voxelCount}`);
      assert(r.hasPaletteBar, "vox-palette-bar", "missing #game-palette-bar");
    } else if (sent.action.op === "mocap") {
      const r = reply as { boneCount: number; fps: number };
      assert(r.boneCount === 3, "bvh-bones", `got ${r.boneCount}`);
      assert(Math.abs(r.fps - 30) < 1, "bvh-resampled-30fps", `got ${r.fps}`);
    } else if (sent.action.op === "pbr") {
      const r = reply as { refIssues: number };
      assert(r.refIssues === 0, "mtl-clean-paths", `got ${r.refIssues}`);
    } else if (sent.action.op === "diagram") {
      const r = reply as { hasChart: boolean; hasStage: boolean; hasAudit: boolean };
      assert(r.hasChart, "game-svg-chart", "missing #game-chart");
      assert(r.hasStage, "game-svg-stage", "missing #game-stage-panel");
      assert(r.hasAudit, "game-svg-audit", "missing #game-audit-panel");
    } else if (sent.action.op === "merge") {
      const r = reply as { inputCount: number; byteSize: number; hasPreview: boolean };
      assert(r.inputCount === 2, "game-merge-count", `got ${r.inputCount}`);
      assert(r.byteSize > 20, "game-merge-size", `got ${r.byteSize}`);
      assert(r.hasPreview, "game-merge-preview", "missing merge preview");
    } else if (sent.action.op === "explode") {
      const r = reply as { fileCount: number };
      assert(r.fileCount >= 3, "game-explode-files", `got ${r.fileCount}`);
    }
  },
  check(w) {
    assert(w.snapshots.sut.format.length > 0, "game-live-format", "empty format");
    w.collect(w.snapshots.sut.format, "game-format");
  },
});
