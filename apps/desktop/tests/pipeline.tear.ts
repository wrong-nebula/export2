import { assert, choice, expect, host, test, type Choice } from "@anomaly/tear/mbt";
import type { Format, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

// Stateful Export2 Workbench Pipeline Session wrapping real export2_wasm.wasm
interface SessionStep {
  id: string;
  enabled: boolean;
  op: Operation;
}

interface PreviewRecord {
  revision: number;
  targetFormat: Format;
  outputBytes: number;
  outputFormat: Format;
  opsCount: number;
}

class WorkbenchPipelineSession {
  revision = 0;
  steps: SessionStep[] = [];
  targetFormat: Format = "png";
  lastPreview: PreviewRecord | null = null;
  bundleCount = 0;
  private stepSeq = 0;
  private readonly plantStaleOverwriteBug: boolean;
  private readonly svgB64 = utf8ToB64(
    `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><g id="hidden" display="none"><rect width="8" height="8" fill="#00ff00"/></g><rect x="2" y="2" width="28" height="28" fill="#ff0000"/></svg>`,
  );

  constructor(plantStaleOverwriteBug: boolean) {
    this.plantStaleOverwriteBug = plantStaleOverwriteBug;
  }

  addOp(op: Operation): { revision: number; stepCount: number } {
    this.revision += 1;
    this.stepSeq += 1;
    this.steps.push({ id: `s${this.stepSeq}`, enabled: true, op });
    return { revision: this.revision, stepCount: this.steps.length };
  }

  toggleLast(): { revision: number } {
    if (this.steps.length > 0) {
      this.revision += 1;
      const last = this.steps[this.steps.length - 1];
      last.enabled = !last.enabled;
    }
    return { revision: this.revision };
  }

  setTarget(fmt: Format): { revision: number; targetFormat: Format } {
    this.revision += 1;
    this.targetFormat = fmt;
    return { revision: this.revision, targetFormat: this.targetFormat };
  }

  async mutateAndPreview(kind: "target" | "recolor" | "coreml", delayTicks: number, fmt?: Format): Promise<PreviewRecord> {
    this.revision += 1;
    if (kind === "target" && fmt) {
      this.targetFormat = fmt;
    } else if (kind === "recolor") {
      this.stepSeq += 1;
      this.steps.push({
        id: `s${this.stepSeq}`,
        enabled: true,
        op: { op: "recolor", from: "#ff0000", to: "#1d4ed8", tolerance: 0.28 },
      });
    } else if (kind === "coreml") {
      this.stepSeq += 1;
      this.steps.push({
        id: `s${this.stepSeq}`,
        enabled: true,
        op: { op: "coreml", model: "RealESRGAN.mlpackage", compute: "ane" },
      });
    }
    return this.runPreview(delayTicks);
  }

  async runPreview(delayTicks: number): Promise<PreviewRecord> {
    const startRev = this.revision;
    const activeOps = this.steps.filter((s) => s.enabled).map((s) => s.op);
    const fmt = this.targetFormat;

    // Yield microtasks so concurrent actions in the same tear round can mutate revision mid-flight
    for (let i = 0; i < delayTicks; i++) {
      await Promise.resolve();
    }

    const res = callWasm<{ outputFormat: Format; outputBytes: number }>("export2_process", {
      bytesBase64: this.svgB64,
      fileName: "brand.svg",
      ops: activeOps,
      targetFormat: fmt,
    });

    const rec: PreviewRecord = {
      revision: startRev,
      targetFormat: fmt,
      outputBytes: res.outputBytes,
      outputFormat: res.outputFormat,
      opsCount: activeOps.length,
    };

    // Guard against stale async preview overwriting a newer pipeline revision!
    if (this.plantStaleOverwriteBug) {
      // Planted bug: blindly overwrites lastPreview without checking monotonic revision
      this.lastPreview = rec;
    } else if (!this.lastPreview || rec.revision >= this.lastPreview.revision) {
      this.lastPreview = rec;
    }

    return rec;
  }

  bundleZip(): { fileCount: number; zipBytes: number } {
    const res = callWasm<{
      zipBytes: number;
      receipt: { file_count: number };
    }>("export2_bundle_zip", {
      items: [
        {
          path: "brand.svg",
          bytesBase64: this.svgB64,
          inputBytes: 180,
          format: "svg",
        },
      ],
    });
    this.bundleCount += 1;
    return { fileCount: res.receipt.file_count, zipBytes: res.zipBytes };
  }
}

type Act =
  | { op: "add-recolor"; delay: number }
  | { op: "add-coreml"; delay: number }
  | { op: "toggle-last" }
  | { op: "set-target"; format: Format; delay: number }
  | { op: "preview"; delay: number }
  | { op: "bundle-zip" };

type Reply = unknown;

interface Snap {
  revision: number;
  stepCount: number;
  targetFormat: Format;
  previewRevision: number | null;
  previewFormat: Format | null;
  previewBytes: number;
  bundleCount: number;
}

interface State {
  highestCommittedPreviewRev: number;
  expectedBundles: number;
}

const workbench = host<WorkbenchPipelineSession, Act, Reply, Snap>({
  open: (ctx) => new WorkbenchPipelineSession(ctx.bug === "stale-preview-overwrite"),
  async act(app, a) {
    switch (a.op) {
      case "add-recolor":
        return app.mutateAndPreview("recolor", a.delay);
      case "add-coreml":
        return app.mutateAndPreview("coreml", a.delay);
      case "toggle-last":
        return app.toggleLast();
      case "set-target":
        return app.mutateAndPreview("target", a.delay, a.format);
      case "preview":
        return app.runPreview(a.delay);
      case "bundle-zip":
        return app.bundleZip();
    }
  },
  observe: (app) => ({
    revision: app.revision,
    stepCount: app.steps.length,
    targetFormat: app.targetFormat,
    previewRevision: app.lastPreview?.revision ?? null,
    previewFormat: app.lastPreview?.outputFormat ?? null,
    previewBytes: app.lastPreview?.outputBytes ?? 0,
    bundleCount: app.bundleCount,
  }),
});

export default test<Act, State, { workbench: typeof workbench }>({
  id: "export2-workbench-pipeline",
  bug: "stale-preview-overwrite",
  maxSteps: 14,
  concurrency: 2,
  hosts: { workbench },
  state: () => ({
    highestCommittedPreviewRev: -1,
    expectedBundles: 0,
  }),
  choices(w): Choice<Act>[] {
    const snap = w.snapshots.workbench;
    const list: Choice<Act>[] = [
      choice<Act>({ op: "set-target", format: "png", delay: 0 }, 2),
      choice<Act>({ op: "set-target", format: "webp", delay: 3 }, 2),
      choice<Act>({ op: "set-target", format: "vue", delay: 0 }, 2),
      choice<Act>({ op: "set-target", format: "plist", delay: 2 }, 1),
      choice<Act>({ op: "preview", delay: 0 }, 2),
      choice<Act>({ op: "bundle-zip" }, 1),
    ];
    if (snap.stepCount < 4) {
      list.push(choice<Act>({ op: "add-recolor", delay: 2 }, 2));
      list.push(choice<Act>({ op: "add-coreml", delay: 0 }, 1));
    }
    if (snap.stepCount > 0) {
      list.push(choice<Act>({ op: "toggle-last" }, 2));
    }
    return list;
  },
  act(w, a) {
    if (a.op === "bundle-zip") {
      w.state.expectedBundles += 1;
    }
    w.hosts.workbench.send(a);
  },
  reply(w, sent, reply) {
    if (
      sent.action.op === "preview" ||
      sent.action.op === "set-target" ||
      sent.action.op === "add-recolor" ||
      sent.action.op === "add-coreml"
    ) {
      const r = reply as PreviewRecord;
      assert(r.outputBytes > 0, "preview-non-empty", "WASM preview returned 0 bytes");
      assert(
        r.outputFormat === r.targetFormat,
        "preview-format-match",
        `expected ${r.targetFormat}, got ${r.outputFormat}`,
      );
      if (r.revision > w.state.highestCommittedPreviewRev) {
        w.state.highestCommittedPreviewRev = r.revision;
      }
    }
    if (sent.action.op === "bundle-zip") {
      const r = reply as { fileCount: number; zipBytes: number };
      assert(r.fileCount === 1 && r.zipBytes > 40, "bundle-valid", "ZIP bundle invalid");
    }
  },
  check(w) {
    const snap = w.snapshots.workbench;
    if (snap.previewRevision !== null) {
      w.collect(snap.previewFormat ?? "none", "format");
      assert(
        snap.previewRevision >= w.state.highestCommittedPreviewRev,
        "preview-revision-monotonic",
        `stale preview rev ${snap.previewRevision} overwrote newer rev ${w.state.highestCommittedPreviewRev}`,
      );
      assert(
        snap.previewRevision <= snap.revision,
        "preview-not-future",
        `preview rev ${snap.previewRevision} exceeded current rev ${snap.revision}`,
      );
      assert(snap.previewBytes > 0, "snap-preview-bytes", "snapshot previewBytes must be > 0");
    }
    expect(snap.bundleCount, "bundle-count").toEqual(w.state.expectedBundles);
  },
});
