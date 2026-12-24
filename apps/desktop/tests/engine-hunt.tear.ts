import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import type { AssetInspection, Format, Operation } from "../src/types";
import { callWasm, makeTestWavBase64, utf8ToB64 } from "./wasmHarness";

interface SlotState {
  base64: string;
  format: Format;
  name: string;
  hops: number;
}

function makeSeed(kind: "svg" | "wav" | "pcd" | "gpl"): SlotState {
  if (kind === "svg") {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><g id="hidden" display="none"><rect width="8" height="8" fill="#00ff00"/></g><rect x="2" y="2" width="28" height="28" fill="#e11d48"/></svg>`;
    return { base64: utf8ToB64(svg), format: "svg", name: "seed.svg", hops: 0 };
  }
  if (kind === "wav") {
    return { base64: makeTestWavBase64(8000, 320, 440), format: "wav", name: "tone.wav", hops: 0 };
  }
  if (kind === "pcd") {
    const pcd = `# .PCD v0.7\nVERSION 0.7\nFIELDS x y z\nSIZE 4 4 4\nTYPE F F F\nCOUNT 1 1 1\nWIDTH 4\nHEIGHT 1\nPOINTS 4\nDATA ascii\n0 0 0\n1 0 0\n0 1 0\n0 0 1\n`;
    return { base64: utf8ToB64(pcd), format: "pcd", name: "scan.pcd", hops: 0 };
  }
  const gpl = `GIMP Palette\nName: Hunt\n#\n225 29 72 Red\n37 99 235 Blue\n16 185 129 Green\n`;
  return { base64: utf8ToB64(gpl), format: "gpl", name: "pal.gpl", hops: 0 };
}

// Two-slot stateful multi-hop conversion & audit-autofix hunter against real export2_wasm.wasm.
// Each slot maintains its own independent asset chain so concurrency: 2 tests interleaved WASM calls
// without slot-0 resets clobbering slot-1 hops.
class MultiHopAssetHost {
  slots: [SlotState, SlotState] = [makeSeed("svg"), makeSeed("wav")];

  resetSlot(slot: 0 | 1, kind: "svg" | "wav" | "pcd" | "gpl"): { slot: number; format: Format } {
    this.slots[slot] = makeSeed(kind);
    return { slot, format: this.slots[slot].format };
  }

  hopSlot(
    slot: 0 | 1,
    expectedSource: Format,
    target: Format,
    ops: Operation[],
  ): {
    skipped?: boolean;
    source: Format;
    format: Format;
    bytes: number;
    inspectedFormat: Format;
    sniffedWithoutHint: Format | null;
  } {
    const s = this.slots[slot];
    // If another concurrent action on the same slot already moved it to a different format, skip cleanly.
    if (s.format !== expectedSource) {
      return {
        skipped: true,
        source: s.format,
        format: s.format,
        bytes: s.base64.length,
        inspectedFormat: s.format,
        sniffedWithoutHint: s.format,
      };
    }
    const res = callWasm<{
      outputFormat: Format;
      outputBase64: string;
      outputBytes: number;
    }>("export2_process", {
      bytesBase64: s.base64,
      fileName: s.name,
      ops,
      targetFormat: target,
    });
    const insp = callWasm<{ inspection: AssetInspection }>("export2_inspect", {
      bytesBase64: res.outputBase64,
      fileName: `hop.${target}`,
    });
    let sniffedWithoutHint: Format | null = null;
    try {
      const bare = callWasm<{ inspection: AssetInspection }>("export2_inspect", {
        bytesBase64: res.outputBase64,
      });
      sniffedWithoutHint = bare.inspection.format;
    } catch {
      sniffedWithoutHint = null;
    }
    this.slots[slot] = {
      base64: res.outputBase64,
      format: res.outputFormat,
      name: `hop.${target}`,
      hops: s.hops + 1,
    };
    return {
      source: expectedSource,
      format: res.outputFormat,
      bytes: res.outputBytes,
      inspectedFormat: insp.inspection.format,
      sniffedWithoutHint,
    };
  }

  auditAutoFix(slot: 0 | 1): {
    format: Format;
    beforeViolations: number;
    afterViolations: number;
    fixed: boolean;
  } {
    const s = this.slots[slot];
    const policy = {
      max_width: 24,
      max_height: 24,
      forbid_hidden_layers: true,
      forbid_animations: false,
    };
    const res = callWasm<{
      results: {
        violations: { rule: string }[];
        fixed: boolean;
        fixedBase64?: string | null;
      }[];
    }>("export2_check", {
      items: [{ name: s.name, bytesBase64: s.base64 }],
      policy,
      fix: true,
    });
    const item = res.results[0];
    if (item.fixed && item.fixedBase64) {
      this.slots[slot] = { ...s, base64: item.fixedBase64 };
      const recheck = callWasm<{ results: { violations: { rule: string }[] }[] }>("export2_check", {
        items: [{ name: s.name, bytesBase64: item.fixedBase64 }],
        policy,
        fix: false,
      });
      return {
        format: s.format,
        beforeViolations: item.violations.length,
        afterViolations: recheck.results[0].violations.length,
        fixed: true,
      };
    }
    return {
      format: s.format,
      beforeViolations: item.violations.length,
      afterViolations: item.violations.length,
      fixed: false,
    };
  }
}

type Act =
  | { op: "reset"; slot: 0 | 1; kind: "svg" | "wav" | "pcd" | "gpl" }
  | { op: "hop"; slot: 0 | 1; source: Format; target: Format; withOps: boolean }
  | { op: "audit-fix"; slot: 0 | 1 };

interface Snap {
  formats: [Format, Format];
  bytesLens: [number, number];
}

const RASTER_CHAIN: Format[] = [
  "png", "webp", "qoi", "ff", "pgm", "pbm", "xbm", "xpm", "sgi", "ras", "cur", "bmp", "tga", "tiff", "exr", "pcx", "fits", "dds", "ktx2", "heic", "jp2",
];
const AUDIO_CHAIN: Format[] = ["wav", "aiff", "au", "caf", "flac", "midi", "m4a", "svg", "png"];
const MESH_CHAIN: Format[] = ["ply", "off", "obj", "stl", "xyz", "pcd", "glb", "gltf"];
const PALETTE_CHAIN: Format[] = ["gpl", "ase", "aco", "svg", "png"];

const engine = host<MultiHopAssetHost, Act, unknown, Snap>({
  open: () => new MultiHopAssetHost(),
  act(app, a) {
    if (a.op === "reset") return app.resetSlot(a.slot, a.kind);
    if (a.op === "audit-fix") return app.auditAutoFix(a.slot);
    const ops: Operation[] = a.withOps
      ? [
          { op: "recolor", from: "#e11d48", to: "#2563eb", tolerance: 0.3 },
          { op: "audio-normalize", target_db: -1 },
          { op: "center-3d", ground_y: true, normalize_unit: true },
          { op: "optimize" },
        ]
      : [];
    return app.hopSlot(a.slot, a.source, a.target, ops);
  },
  observe: (app) => ({
    formats: [app.slots[0].format, app.slots[1].format],
    bytesLens: [app.slots[0].base64.length, app.slots[1].base64.length],
  }),
});

export default test<Act, Record<string, never>, { engine: typeof engine }>({
  id: "export2-multihop-engine-hunt",
  maxSteps: 10,
  concurrency: 2,
  hosts: { engine },
  state: () => ({}),
  choices(w): Choice<Act>[] {
    const out: Choice<Act>[] = [];
    for (const slot of [0, 1] as const) {
      const fmt = w.snapshots.engine.formats[slot];
      out.push(
        choice<Act>({ op: "reset", slot, kind: "svg" }, 1),
        choice<Act>({ op: "reset", slot, kind: "wav" }, 1),
        choice<Act>({ op: "reset", slot, kind: "pcd" }, 1),
        choice<Act>({ op: "reset", slot, kind: "gpl" }, 1),
        choice<Act>({ op: "audit-fix", slot }, 1),
      );
      if (fmt === "svg") {
        for (const t of ["png", "webp", "qoi", "ff", "xbm", "smil", "svg"] as Format[]) {
          out.push(choice<Act>({ op: "hop", slot, source: fmt, target: t, withOps: true }, 2));
        }
      } else if (fmt === "smil") {
        for (const t of ["svg", "png", "smil"] as Format[]) {
          out.push(choice<Act>({ op: "hop", slot, source: fmt, target: t, withOps: false }, 2));
        }
      } else if (RASTER_CHAIN.includes(fmt)) {
        for (const t of RASTER_CHAIN) {
          out.push(choice<Act>({ op: "hop", slot, source: fmt, target: t, withOps: false }, 1));
        }
        out.push(choice<Act>({ op: "hop", slot, source: fmt, target: "svg", withOps: true }, 2));
      } else if (AUDIO_CHAIN.includes(fmt)) {
        for (const t of AUDIO_CHAIN) {
          out.push(choice<Act>({ op: "hop", slot, source: fmt, target: t, withOps: true }, 2));
        }
      } else if (MESH_CHAIN.includes(fmt)) {
        for (const t of MESH_CHAIN) {
          out.push(choice<Act>({ op: "hop", slot, source: fmt, target: t, withOps: true }, 2));
        }
      } else if (PALETTE_CHAIN.includes(fmt)) {
        for (const t of PALETTE_CHAIN) {
          out.push(choice<Act>({ op: "hop", slot, source: fmt, target: t, withOps: false }, 2));
        }
      }
    }
    return out;
  },
  act(w, a) {
    w.hosts.engine.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "hop") {
      const r = reply as {
        skipped?: boolean;
        source: Format;
        format: Format;
        bytes: number;
        inspectedFormat: Format;
        sniffedWithoutHint: Format | null;
      };
      if (r.skipped) return;
      assert(r.bytes > 0, "hop-non-empty", `${r.source} -> ${sent.action.target} returned 0 bytes`);
      assert(
        r.format === sent.action.target,
        "hop-target-match",
        `${r.source} -> ${sent.action.target}: expected outputFormat=${sent.action.target}, got ${r.format}`,
      );
      assert(
        r.inspectedFormat === sent.action.target,
        "hop-sniff-roundtrip",
        `${r.source} -> ${sent.action.target}: re-inspected as ${r.inspectedFormat}`,
      );
    }
    if (sent.action.op === "audit-fix") {
      const r = reply as {
        format: Format;
        beforeViolations: number;
        afterViolations: number;
        fixed: boolean;
      };
      if (r.fixed) {
        assert(
          r.afterViolations <= r.beforeViolations,
          "autofix-monotonic",
          `auto-fix on ${r.format} increased violations from ${r.beforeViolations} to ${r.afterViolations}`,
        );
      }
    }
  },
  check(w) {
    w.collect(w.snapshots.engine.formats[0], "slot0-format");
    w.collect(w.snapshots.engine.formats[1], "slot1-format");
    assert(w.snapshots.engine.bytesLens[0] > 0 && w.snapshots.engine.bytesLens[1] > 0, "state-non-empty", "asset bytes became empty");
  },
});
