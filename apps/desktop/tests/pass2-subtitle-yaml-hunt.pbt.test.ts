import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import {
  buildCliCommand,
  buildMultiRuleYaml,
  buildYamlRecipe,
  matchRuleForAsset,
} from "../src/api";
import type { Format, Operation, QueuedAsset, WorkbenchRule } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

// PASS 2 HUNT 1: TTML XML entity round-trip must NOT double-unescape literal `&lt;` / `&amp;` / `&quot;`!
propTest(
  "TTML round-trip preserves literal XML entities (&lt;, &gt;, &amp;, &quot;) without double-unescaping",
  { maxRuns: 60 },
  property(
    gen.constantFrom(
      "Use &lt;b&gt;bold&lt;/b&gt; tags",
      "R&amp;D &lt; 50% &amp; &gt; 10%",
      "Quote: &quot;hello&quot; &amp; &apos;world&apos;",
      "Literal <angle> & \"quotes\"",
      "A & B -> C",
    ),
    (cueText) => {
      const subJson = JSON.stringify({
        title: "Entity Test",
        fps: 24,
        styles: ["Default"],
        cues: [{ start_ms: 1000, end_ms: 4000, text: cueText }],
      });
      const toTtml = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: utf8ToB64(subJson),
        fileName: "in.subjson",
        ops: [],
        targetFormat: "ttml",
      });
      const back = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: toTtml.outputBase64,
        fileName: "mid.ttml",
        ops: [],
        targetFormat: "subjson",
      });
      const parsed = JSON.parse(Buffer.from(back.outputBase64, "base64").toString("utf8")) as {
        cues: { text: string }[];
      };
      expect(parsed.cues.length).toBe(1);
      expect(parsed.cues[0].text).toBe(cueText);
    },
  ),
);

// PASS 2 HUNT 2: sub-wrap MUST enforce max_line_chars <= max_chars even for long tokens / CJK / URLs!
propTest(
  "sub-wrap enforces max_line_chars <= max_chars for long URLs, CJK, and emoji tokens without panicking",
  { maxRuns: 60 },
  property(
    gen.constantFrom(
      "https://export2.wrong.systems/docs/headless-video/streaming-pipelines/cmaf-fmp4",
      "日本語の字幕テスト文字列でスペースがない長い文章を正しく折り返す必要があります",
      "🚀🔥✨🎉🚀🔥✨🎉🚀🔥✨🎉🚀🔥✨🎉🚀🔥✨🎉🚀🔥✨🎉",
      "supercalifragilisticexpialidocious_and_more_chars_without_breaks",
    ),
    gen.int({ min: 12, max: 32 }),
    (longLine, maxChars) => {
      const srt = `1\n00:00:01,000 --> 00:00:05,000\n${longLine}\n`;
      const res = callWasm<{
        after: { subtitle?: { max_line_chars: number; cue_count: number } | null };
      }>("export2_process", {
        bytesBase64: utf8ToB64(srt),
        fileName: "long.srt",
        ops: [{ op: "sub-wrap", max_chars: maxChars }],
        targetFormat: "srt",
      });
      expect(res.after.subtitle?.cue_count).toBe(1);
      expect(res.after.subtitle?.max_line_chars).toBeLessThanOrEqual(maxChars);
    },
  ),
);

// PASS 2 HUNT 3: SRT / VTT / ASS / SSA round-trips survive blank lines, `-->`, and commas in speakers!
propTest(
  "SRT, VTT, ASS, and SSA round-trips preserve cue count on blank lines, arrows, and speaker commas",
  { maxRuns: 60 },
  property(
    gen.constantFrom<Format>("srt", "vtt", "ass", "ssa"),
    gen.constantFrom(
      "Line 1\n\nLine 2 after blank",
      "Before\n00:00:01.000 --> 00:00:02.000\nAfter",
      "Plain cue, with commas, and {braces}",
    ),
    gen.constantFrom("Alice", "Dr. Smith, PhD", "Host\nLine2"),
    (targetFmt, cueText, speaker, cx) => {
      cx.collect(targetFmt);
      const subJson = JSON.stringify({
        title: "Roundtrip, Test",
        fps: 24,
        styles: ["Default"],
        cues: [
          { start_ms: 500, end_ms: 2500, text: cueText, speaker },
          { start_ms: 3000, end_ms: 5000, text: "Second cue", speaker: "Bob" },
        ],
      });
      const encoded = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: utf8ToB64(subJson),
        fileName: "in.subjson",
        ops: [],
        targetFormat: targetFmt,
      });
      const inspected = callWasm<{ inspection: { subtitle?: { cue_count: number } | null } }>(
        "export2_inspect",
        {
          bytesBase64: encoded.outputBase64,
          fileName: `out.${targetFmt}`,
        },
      );
      expect(inspected.inspection.subtitle?.cue_count).toBe(2);
    },
  ),
);

// PASS 2 HUNT 4: yamlScalar & buildYamlRecipe & buildMultiRuleYaml MUST keep string names as strings (not numbers/arrays/broken YAML)!
propTest(
  "buildYamlRecipe and buildMultiRuleYaml keep numeric, dash, and document-marker names as YAML strings",
  { maxRuns: 80 },
  property(
    gen.constantFrom(
      "123",
      "-42",
      "1.5",
      "0x10",
      "---",
      "...",
      "- item",
      "2026-12-25",
      ".inf",
      ".nan",
      "yes",
      "NO",
      "Normal Name",
    ),
    (trickyName, cx) => {
      cx.collect(trickyName);
      const single = buildYamlRecipe(trickyName, "png", [{ op: "optimize" }], "webp", 85);
      const parsedSingle = Bun.YAML.parse(single) as { name: unknown };
      expect(typeof parsedSingle.name).toBe("string");
      expect(parsedSingle.name).toBe(trickyName);

      const multi = buildMultiRuleYaml(trickyName, [
        {
          id: "r1",
          name: trickyName,
          enabled: true,
          formats: ["png"],
          when: { hasHiddenLayers: false, minWidth: null, hasAnimations: false, containsColor: null },
          steps: [{ id: "s1", enabled: true, op: { op: "optimize" } }],
          targetFormat: "webp",
          quality: 85,
          fanout: [],
        },
      ]);
      const parsedMulti = Bun.YAML.parse(multi) as { name: unknown; rules: { name: unknown }[] };
      expect(typeof parsedMulti.name).toBe("string");
      expect(parsedMulti.name).toBe(trickyName);
      expect(typeof parsedMulti.rules[0].name).toBe("string");
      expect(parsedMulti.rules[0].name).toBe(trickyName);
    },
  ),
);

// PASS 2 HUNT 5: Disabled WorkbenchRules MUST be skipped by BOTH matchRuleForAsset and buildMultiRuleYaml!
propTest(
  "disabled WorkbenchRules are never matched by matchRuleForAsset or exported by buildMultiRuleYaml",
  { maxRuns: 60 },
  property(
    gen.bool(),
    gen.bool(),
    gen.constantFrom<Format>("png", "svg", "mp4"),
    (firstEnabled, secondEnabled, fmt) => {
      const rules: WorkbenchRule[] = [
        {
          id: "r1",
          name: "First Rule",
          enabled: firstEnabled,
          formats: [fmt],
          when: { hasHiddenLayers: false, minWidth: null, hasAnimations: false, containsColor: null },
          steps: [{ id: "s1", enabled: true, op: { op: "optimize" } }],
          targetFormat: "webp",
          quality: 80,
          fanout: [],
        },
        {
          id: "r2",
          name: "Second Rule",
          enabled: secondEnabled,
          formats: [fmt],
          when: { hasHiddenLayers: false, minWidth: null, hasAnimations: false, containsColor: null },
          steps: [{ id: "s2", enabled: true, op: { op: "grayscale" } }],
          targetFormat: "png",
          quality: 90,
          fanout: [],
        },
      ];
      const fakeAsset = {
        id: "a1",
        fileName: `test.${fmt}`,
        bytesBase64: "",
        inspection: {
          format: fmt,
          kind: fmt === "mp4" ? "video" : fmt === "svg" ? "vector" : "raster",
          byte_size: 100,
          width: 256,
          height: 256,
          layers: [],
          colors: [],
          animation: null,
          scene3d: null,
          export_targets: ["png", "webp"],
        },
      } as unknown as QueuedAsset;

      const matched = matchRuleForAsset(fakeAsset, rules);
      if (firstEnabled) {
        expect(matched?.id).toBe("r1");
      } else if (secondEnabled) {
        expect(matched?.id).toBe("r2");
      } else {
        expect(matched).toBeNull();
      }

      const yaml = buildMultiRuleYaml("Suite", rules);
      const parsed = Bun.YAML.parse(yaml) as { rules: { name: string }[] };
      const expectedCount = (firstEnabled ? 1 : 0) + (secondEnabled ? 1 : 0);
      expect(parsed.rules.length).toBe(expectedCount);
    },
  ),
);

// PASS 2 HUNT 6: compile_nl -> YAML parse + buildCliCommand validity across video & subtitle prompts!
propTest(
  "export2_compile_nl emits valid YAML and executable ops for video, subtitle, and mixed prompts",
  { maxRuns: 50 },
  property(
    gen.constantFrom(
      "convert all MP4 videos to 1080p web mp4 under 8mb",
      "transcode MOV to vertical reels 9:16 with faststart",
      "clean SRT subtitles strip SDH and wrap to 36 chars as VTT",
      "convert PNG to WebP under 150KB grayscale",
      "make all SVG icons 512px PNG strip hidden layers",
    ),
    (prompt) => {
      const compiled = callWasm<{
        yaml: string;
        recipe: { rules: { ops: Operation[]; export?: { format?: Format | null } }[] };
      }>("export2_compile_nl", { prompt });
      const parsed = Bun.YAML.parse(compiled.yaml) as { name: string; rules: unknown[] };
      expect(typeof parsed.name).toBe("string");
      expect(parsed.rules.length).toBeGreaterThanOrEqual(1);
      const rule = compiled.recipe.rules[0];
      const target = (rule.export?.format ?? "png") as Format;
      const cli = buildCliCommand("sample.mp4", rule.ops, target, 85);
      expect(cli.startsWith("export2 ")).toBe(true);
    },
  ),
);
