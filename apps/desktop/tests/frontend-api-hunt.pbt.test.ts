import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import {
  buildMultiRuleYaml,
  buildYamlRecipe,
  decodeRecipeShareHash,
  encodeRecipeShareHash,
  type SharedRecipePayload,
} from "../src/api";
import type { Format, Operation } from "../src/types";

// HUNT 13: buildYamlRecipe must ALWAYS produce valid, parseable YAML whose fields match the input ops!
propTest(
  "buildYamlRecipe emits valid YAML that roundtrips names, quotes, colons, and op parameters accurately",
  { maxRuns: 100 },
  property(
    gen.constantFrom(
      "Clean Pipeline",
      "Hero: Export #1",
      'Quoted "Brand" Pack',
      "Multi\nLine\tName",
      "null",
      "true",
    ),
    gen.constantFrom<Operation>(
      { op: "remove-bg", tolerance: 1, feather: 1, background: null },
      { op: "remove-bg", tolerance: 0, feather: 0, background: "#ffffff" },
      { op: "remove-bg", tolerance: 28, feather: 16, background: null },
      { op: "trim", tolerance: 12 },
      { op: "stamp", text: 'Hello "World": #1\nLine2', anchor: "center", color: "#ffffff", opacity: 0.8, scale: 2 },
      { op: "qr-stamp", data: 'https://example.com/?a=1&b="x"#top', anchor: "bottom-right", scale: 0.25 },
      { op: "strip-layers", target: { mode: "matching", pattern: 'temp:* "draft"' } },
      { op: "strip-animations", pattern: "intro_*" },
      { op: "coreml", model: '/opt/models/My "Model":v1.mlpackage', compute: "ane" },
      { op: "recolor", from: "#e11d48", to: "#2563eb", tolerance: 0.25, target_name: 'mat: "red"' },
      { op: "decimate-3d", ratio: 0.5, max_texture_size: 512, repair: true, uv_pack: true, convex_hulls: true },
    ),
    gen.constantFrom<Format>("png", "webp", "svg", "glb"),
    (recipeName, op, target, cx) => {
      cx.collect(op.op);
      const yaml = buildYamlRecipe(recipeName, "png", [op], target, 85);
      const parsed = Bun.YAML.parse(yaml) as {
        name: unknown;
        rules: { ops: Record<string, unknown>[]; export?: { format: string } }[];
      };
      expect(parsed.name).toBe(recipeName);
      expect(parsed.rules.length).toBe(1);
      expect(parsed.rules[0].ops.length).toBe(1);
      const parsedOp = parsed.rules[0].ops[0];
      expect(parsedOp.op).toBe(op.op);

      if (op.op === "remove-bg") {
        // u8 tolerances (0, 1, 28) must NOT be multiplied by 255 when integer!
        expect(parsedOp.tolerance).toBe(op.tolerance);
        expect(parsedOp.feather).toBe(op.feather);
      }
      if (op.op === "trim") {
        expect(parsedOp.tolerance).toBe(op.tolerance);
      }
      if (op.op === "stamp") {
        expect(parsedOp.text).toBe(op.text);
      }
      if (op.op === "qr-stamp") {
        expect(parsedOp.data).toBe(op.data);
      }
      if (op.op === "strip-animations") {
        expect(parsedOp.pattern).toBe(op.pattern);
      }
      if (op.op === "coreml") {
        expect(parsedOp.model).toBe(op.model);
      }
      if (op.op === "recolor") {
        expect(parsedOp.target_name).toBe(op.target_name);
      }
      if (op.op === "decimate-3d") {
        expect(parsedOp.repair).toBe(true);
        expect(parsedOp.uv_pack).toBe(true);
        expect(parsedOp.convex_hulls).toBe(true);
      }
    },
  ),
);

// HUNT 14: buildMultiRuleYaml must also emit valid YAML for special characters in rule names!
propTest(
  "buildMultiRuleYaml produces valid YAML across special rule names",
  { maxRuns: 40 },
  property(
    gen.constantFrom("Studio: Pipeline #1", 'Rules "A/B"', "Line1\nLine2"),
    gen.constantFrom("Rule: PNG -> WebP", 'Rule "Icons" #2'),
    (suiteName, ruleName) => {
      const yaml = buildMultiRuleYaml(suiteName, [
        {
          id: "r1",
          name: ruleName,
          enabled: true,
          formats: ["png"],
          when: { hasHiddenLayers: false, minWidth: null, hasAnimations: false, containsColor: null },
          steps: [{ id: "s1", enabled: true, op: { op: "optimize" } }],
          targetFormat: "webp",
          quality: 85,
          fanout: [],
        },
      ]);
      const parsed = Bun.YAML.parse(yaml) as { name: unknown; rules: { name: unknown }[] };
      expect(parsed.name).toBe(suiteName);
      expect(parsed.rules[0].name).toBe(ruleName);
    },
  ),
);

// HUNT 15: Shareable recipe URL hash roundtrips arbitrary Unicode & all op shapes losslessly!
propTest(
  "encodeRecipeShareHash and decodeRecipeShareHash roundtrip Unicode and special chars losslessly",
  { maxRuns: 100 },
  property(
    gen.string({ minLength: 0, maxLength: 80 }),
    gen.int({ min: 1, max: 100 }),
    gen.constantFrom<Format | null>("png", "webp", "smil", "midi", null),
    (text, quality, targetFormat) => {
      const payload: SharedRecipePayload = {
        v: 1,
        ops: [
          { op: "stamp", text, anchor: "center", color: "#ffffff", opacity: 0.9, scale: 2 },
          { op: "optimize" },
        ],
        targetFormat,
        quality,
      };
      const hash = encodeRecipeShareHash(payload);
      expect(hash.startsWith("#recipe=")).toBe(true);
      const decoded = decodeRecipeShareHash(hash);
      expect(decoded).toEqual(payload);
    },
  ),
);
