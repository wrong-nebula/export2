import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { buildMultiRuleYaml, matchRuleForAsset } from "../src/api";
import type { Format, Operation, QueuedAsset, WorkbenchRule } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const SUB_FORMATS: Format[] = ["srt", "vtt", "ass", "ssa", "sbv", "ttml", "subjson"];

class SubtitleAndRulesHost {
  subFormat: Format = "subjson";
  subBase64: string;
  cueCount = 2;
  rules: WorkbenchRule[] = [
    {
      id: "r1",
      name: "123",
      enabled: true,
      formats: ["png"],
      when: { hasHiddenLayers: false, minWidth: null, hasAnimations: false, containsColor: null },
      steps: [{ id: "s1", enabled: true, op: { op: "optimize" } }],
      targetFormat: "webp",
      quality: 85,
      fanout: [],
    },
    {
      id: "r2",
      name: "Fallback",
      enabled: true,
      formats: [],
      when: { hasHiddenLayers: false, minWidth: null, hasAnimations: false, containsColor: null },
      steps: [{ id: "s2", enabled: true, op: { op: "grayscale" } }],
      targetFormat: "png",
      quality: 85,
      fanout: [],
    },
  ];

  constructor() {
    this.subBase64 = this.seedSubJson();
  }

  private seedSubJson(): string {
    return utf8ToB64(
      JSON.stringify({
        title: "Pass2: Test",
        fps: 24,
        styles: ["Default"],
        cues: [
          {
            start_ms: 1000,
            end_ms: 3500,
            text: "Use &lt;b&gt;tags&lt;/b&gt;\n\nNext line",
            speaker: "Host, PhD",
          },
          {
            start_ms: 4000,
            end_ms: 7000,
            text: "https://export2.wrong.systems/headless-video/cmaf-fmp4-pipeline",
            speaker: "Guest",
          },
        ],
      }),
    );
  }

  resetSub(): { format: Format; cueCount: number } {
    this.subFormat = "subjson";
    this.subBase64 = this.seedSubJson();
    this.cueCount = 2;
    return { format: this.subFormat, cueCount: this.cueCount };
  }

  hopSub(target: Format, wrapChars: number | null): {
    source: Format;
    target: Format;
    cueCount: number;
    maxLineChars: number;
    overlaps: number;
  } {
    const ops: Operation[] = wrapChars ? [{ op: "sub-wrap", max_chars: wrapChars }] : [];
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      after: { subtitle?: { cue_count: number; max_line_chars: number; overlapping_cues: number } | null };
    }>("export2_process", {
      bytesBase64: this.subBase64,
      fileName: `doc.${this.subFormat}`,
      ops,
      targetFormat: target,
    });
    const source = this.subFormat;
    this.subFormat = res.outputFormat;
    this.subBase64 = res.outputBase64;
    this.cueCount = res.after.subtitle?.cue_count ?? 0;
    return {
      source,
      target: res.outputFormat,
      cueCount: this.cueCount,
      maxLineChars: res.after.subtitle?.max_line_chars ?? 0,
      overlaps: res.after.subtitle?.overlapping_cues ?? 0,
    };
  }

  toggleRule(idx: 0 | 1): { enabledStates: [boolean, boolean] } {
    this.rules[idx].enabled = !this.rules[idx].enabled;
    return { enabledStates: [this.rules[0].enabled, this.rules[1].enabled] };
  }

  renameRule(idx: 0 | 1, name: string): { name: string } {
    this.rules[idx].name = name;
    return { name };
  }

  evaluateRules(): {
    matchedId: string | null;
    yamlRuleCount: number;
    yamlNamesValid: boolean;
    enabledCount: number;
    expectedMatchId: string | null;
  } {
    const fakePng = {
      id: "a1",
      fileName: "hero.png",
      bytesBase64: "",
      inspection: {
        format: "png",
        kind: "raster",
        byte_size: 128,
        width: 512,
        height: 512,
        layers: [],
        colors: [],
        animation: null,
        scene3d: null,
        export_targets: ["png", "webp"],
      },
    } as unknown as QueuedAsset;

    const matched = matchRuleForAsset(fakePng, this.rules);
    const expectedMatch = this.rules.find((r) => r.enabled) ?? null;
    const enabledCount = this.rules.filter((r) => r.enabled).length;
    const yaml = buildMultiRuleYaml("Suite", this.rules);
    const parsed = Bun.YAML.parse(yaml) as { rules?: { name: unknown }[] };
    const parsedRules = Array.isArray(parsed?.rules) ? parsed.rules : [];
    const yamlNamesValid = parsedRules.every((r) => typeof r.name === "string");
    return {
      matchedId: matched?.id ?? null,
      yamlRuleCount: parsedRules.length,
      yamlNamesValid,
      enabledCount,
      expectedMatchId: expectedMatch?.id ?? null,
    };
  }
}

type Act =
  | { op: "reset-sub" }
  | { op: "hop-sub"; target: Format; wrapChars: number | null }
  | { op: "toggle-rule"; idx: 0 | 1 }
  | { op: "rename-rule"; idx: 0 | 1; name: string }
  | { op: "eval-rules" };

interface Snap {
  subFormat: Format;
  cueCount: number;
  enabledMask: string;
}

const sut = host<SubtitleAndRulesHost, Act, unknown, Snap>({
  open: () => new SubtitleAndRulesHost(),
  act(app, a) {
    switch (a.op) {
      case "reset-sub":
        return app.resetSub();
      case "hop-sub":
        return app.hopSub(a.target, a.wrapChars);
      case "toggle-rule":
        return app.toggleRule(a.idx);
      case "rename-rule":
        return app.renameRule(a.idx, a.name);
      case "eval-rules":
        return app.evaluateRules();
    }
  },
  observe: (app) => ({
    subFormat: app.subFormat,
    cueCount: app.cueCount,
    enabledMask: `${app.rules[0].enabled ? 1 : 0}${app.rules[1].enabled ? 1 : 0}`,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-subtitle-and-rules-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset-sub" }, 1),
      choice<Act>({ op: "toggle-rule", idx: 0 }, 2),
      choice<Act>({ op: "toggle-rule", idx: 1 }, 2),
      choice<Act>({ op: "rename-rule", idx: 0, name: "---" }, 2),
      choice<Act>({ op: "rename-rule", idx: 0, name: "123" }, 2),
      choice<Act>({ op: "rename-rule", idx: 1, name: "- dash" }, 2),
      choice<Act>({ op: "eval-rules" }, 4),
    ];
    for (const fmt of SUB_FORMATS) {
      out.push(choice<Act>({ op: "hop-sub", target: fmt, wrapChars: null }, 2));
      out.push(choice<Act>({ op: "hop-sub", target: fmt, wrapChars: 24 }, 1));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "hop-sub") {
      const r = reply as {
        source: Format;
        target: Format;
        cueCount: number;
        maxLineChars: number;
      };
      assert(
        r.cueCount === 2,
        "subtitle-cue-count-preserved",
        `${r.source} -> ${r.target}: expected 2 cues, got ${r.cueCount}`,
      );
      if (sent.action.wrapChars != null && (r.target === "srt" || r.target === "vtt")) {
        assert(
          r.maxLineChars <= sent.action.wrapChars,
          "subtitle-wrap-enforced",
          `${r.source} -> ${r.target}: maxLineChars ${r.maxLineChars} > ${sent.action.wrapChars}`,
        );
      }
    }
    if (sent.action.op === "eval-rules") {
      const r = reply as {
        matchedId: string | null;
        yamlRuleCount: number;
        yamlNamesValid: boolean;
        enabledCount: number;
        expectedMatchId: string | null;
      };
      assert(
        r.matchedId === r.expectedMatchId,
        "disabled-rule-not-matched",
        `matched ${r.matchedId} but expected ${r.expectedMatchId}`,
      );
      assert(
        r.yamlRuleCount === r.enabledCount,
        "yaml-only-enabled-rules",
        `YAML emitted ${r.yamlRuleCount} rules, expected ${r.enabledCount} enabled rules`,
      );
      assert(r.yamlNamesValid, "yaml-rule-names-are-strings", "YAML parsed a rule name as non-string");
    }
  },
  check(w) {
    w.collect(w.snapshots.sut.subFormat, "sub-format");
    w.collect(w.snapshots.sut.enabledMask, "rules-mask");
  },
});
