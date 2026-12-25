import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildMultiRuleYaml } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, GeoInfo, Operation } from "../src/types";
import { bytesToB64, callWasm, utf8ToB64 } from "./wasmHarness";

const GEO_FORMATS: Format[] = [
  "geojson",
  "geojsonl",
  "kml",
  "kmz",
  "gpx",
  "topojson",
  "wkt",
  "polyline",
  "shp",
];

// 1. Cross-converting GeoJSON across all 9 geospatial formats + SVG/PNG/HTML/CSV/XLSX/Markdown/PDF
propTest(
  "GeoJSON cross-converts cleanly across all 9 geospatial formats plus SVG, PNG, HTML, CSV, XLSX, Markdown, and PDF",
  { maxRuns: 48 },
  property(
    gen.constantFrom<Format>(
      "geojson",
      "geojsonl",
      "kml",
      "kmz",
      "gpx",
      "topojson",
      "wkt",
      "polyline",
      "shp",
      "svg",
      "png",
      "html",
      "csv",
      "xlsx",
      "markdown",
      "pdf",
    ),
    (target) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-geojson")!;
      const out = callWasm<{
        outputBase64: string;
        outputFormat: Format;
        previewPngBase64?: string | null;
        after: { format: Format; geo?: GeoInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: "bay-trail.geojson",
        ops: [{ op: "geo-rewind" }] satisfies Operation[],
        targetFormat: target,
      });
      expect(out.outputFormat).toBe(target);
      expect(out.outputBase64.length).toBeGreaterThan(24);

      if (GEO_FORMATS.includes(target)) {
        expect(out.previewPngBase64?.length ?? 0).toBeGreaterThan(80);
        const reinsp = callWasm<{
          inspection: { format: Format; geo?: GeoInfo | null };
        }>("export2_inspect", {
          bytesBase64: out.outputBase64,
          fileName: `out.${target}`,
        });
        expect(reinsp.inspection.format).toBe(target);
        expect(reinsp.inspection.geo?.feature_count ?? 0).toBeGreaterThanOrEqual(1);
      }
    },
  ),
);

// 2. RDP simplification, coordinate precision rounding, and property stripping preserve spatial invariants
propTest(
  "geo-simplify, geo-round-precision, geo-rewind, and geo-strip-properties enforce exact spatial invariants",
  { maxRuns: 36 },
  property(
    gen.constantFrom(5, 20, 60),
    gen.constantFrom(3, 4, 5, 6),
    (tolMeters, decimals) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-gpx")!;
      const beforeInsp = callWasm<{
        inspection: { geo?: GeoInfo | null };
      }>("export2_inspect", {
        bytesBase64: sample.bytesBase64,
        fileName: "ridge-run.gpx",
      });
      const beforeVerts = beforeInsp.inspection.geo?.vertex_count ?? 0;

      const res = callWasm<{
        outputBase64: string;
        after: { geo?: GeoInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: "ridge-run.gpx",
        ops: [
          { op: "geo-rewind" },
          { op: "geo-simplify", tolerance_m: tolMeters },
          { op: "geo-round-precision", decimals },
          { op: "geo-strip-properties", keep_keys: ["name"] },
        ] satisfies Operation[],
        targetFormat: "geojson",
      });
      const geo = res.after.geo;
      expect(geo).toBeTruthy();
      expect(geo!.feature_count).toBeGreaterThanOrEqual(1);
      expect(geo!.vertex_count).toBeLessThanOrEqual(beforeVerts);
      expect(geo!.max_precision_decimals).toBeLessThanOrEqual(decimals);
      expect(geo!.invalid_coord_count).toBe(0);
    },
  ),
);

// 3. export2_check catches invalid WGS84 / open rings and excess decimals, then auto-fixes cleanly
propTest(
  "export2_check detects and auto-fixes open polygon rings and excess coordinate precision without false max-width errors",
  { maxRuns: 20 },
  property(gen.constantFrom(4, 5, 6), (maxDec) => {
    const noisyGeo = utf8ToB64(
      JSON.stringify({
        type: "FeatureCollection",
        features: [
          {
            type: "Feature",
            properties: { name: "Noisy Open Ring" },
            geometry: {
              type: "Polygon",
              coordinates: [
                [
                  [-122.471234567891, 37.801234567891],
                  [-122.451234567891, 37.801234567891],
                  [-122.451234567891, 37.781234567891],
                ],
              ],
            },
          },
        ],
      }),
    );
    const report = callWasm<{
      results: {
        violations: { code: string }[];
        fixed: boolean;
      }[];
    }>("export2_check", {
      items: [{ name: "noisy.geojson", bytesBase64: noisyGeo }],
      policy: {
        max_width: 64,
        max_height: 64,
        forbid_hidden_layers: false,
        forbid_animations: false,
        forbid_invalid_coords: true,
        max_coord_decimals: maxDec,
      },
      fix: true,
    });
    expect(report.results.length).toBe(1);
    expect(report.results[0].fixed).toBe(true);
    expect(report.results[0].violations.length).toBe(0);
  }),
);

// 4. export2_geo_merge combines GeoJSON + GPX + lat/lon CSV and explodes with SHA-256 receipt
propTest(
  "export2_geo_merge combines multi-format geospatial layers and explodes with SHA-256 receipt",
  { maxRuns: 24 },
  property(gen.constantFrom<Format>("geojson", "kml", "kmz", "gpx", "topojson", "svg"), (target) => {
    const gj = getSampleAssets().find((s) => s.id === "sample-geojson")!;
    const gpx = getSampleAssets().find((s) => s.id === "sample-gpx")!;
    const csv = utf8ToB64("name,lat,lon\nGolden Gate,37.8199,-122.4783\n");

    const merged = callWasm<{
      format: Format;
      outputBase64: string;
      previewPngBase64?: string | null;
      featureCount: number;
      vertexCount: number;
    }>("export2_geo_merge", {
      items: [
        { name: gj.name, bytesBase64: gj.bytesBase64 },
        { name: gpx.name, bytesBase64: gpx.bytesBase64 },
        { name: "landmarks.csv", bytesBase64: csv },
      ],
      targetFormat: target,
    });
    expect(merged.format).toBe(target);
    expect(merged.previewPngBase64?.length ?? 0).toBeGreaterThan(80);
    if (target === "geojson") {
      expect(merged.featureCount).toBe(7);
      const exploded = callWasm<{
        sourceFormat: Format;
        receipt: { file_count: number; files: { path: string; sha256: string }[] };
      }>("export2_explode", {
        bytesBase64: merged.outputBase64,
        fileName: "merged.geojson",
      });
      expect(exploded.sourceFormat).toBe("geojson");
      expect(exploded.receipt.file_count).toBeGreaterThanOrEqual(5);
      expect(exploded.receipt.files.some((f) => f.path.endsWith("map.svg"))).toBe(true);
      expect(exploded.receipt.files.some((f) => f.path.endsWith("features.csv"))).toBe(true);
    }
  }),
);

// 5. Malformed geospatial payloads fail cleanly without trapping WASM
propTest(
  "malformed geospatial payloads fail cleanly without trapping WASM",
  { maxRuns: 72 },
  property(
    gen.constantFrom(
      "bad.geojson",
      "bad.geojsonl",
      "bad.kml",
      "bad.kmz",
      "bad.gpx",
      "bad.topojson",
      "bad.wkt",
      "bad.polyline",
      "bad.shp",
    ),
    gen.array(gen.int({ min: 0, max: 255 }), { minLength: 0, maxLength: 180 }),
    (fileName, raw) => {
      const b64 = bytesToB64(new Uint8Array(raw));
      try {
        callWasm("export2_inspect", { bytesBase64: b64, fileName });
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        expect(msg.toLowerCase()).not.toContain("unreachable");
        expect(msg.toLowerCase()).not.toContain("out of bounds");
      }
    },
  ),
);

// 6. CLI & YAML recipe codegen for geospatial ops
propTest(
  "CLI and YAML codegen emit valid export2 geo commands and recipes",
  { maxRuns: 20 },
  property(
    gen.constantFrom<Format>("geojson", "kml", "kmz", "gpx", "topojson", "svg"),
    gen.constantFrom(10, 25, 50),
    (target, tol) => {
      const ops: Operation[] = [
        { op: "geo-rewind" },
        { op: "geo-simplify", tolerance_m: tol },
        { op: "geo-round-precision", decimals: 5 },
      ];
      const cli = buildCliCommand("ridge-run.gpx", ops, target);
      expect(cli).toContain("export2 geo ");
      expect(cli).toContain("--rewind");
      expect(cli).toContain(`--simplify-m ${tol}`);
      expect(cli).toContain("--decimals 5");

      const yaml = buildMultiRuleYaml("Geo Pack", [
        {
          id: "r1",
          name: "Simplify Tracks",
          formats: ["gpx", "geojson"],
          when: {
            hasHiddenLayers: false,
            minWidth: null,
            hasAnimations: false,
            containsColor: null,
          },
          steps: ops.map((op, i) => ({ id: `s${i}`, enabled: true, op })),
          targetFormat: target,
          quality: 90,
          fanout: [],
        },
      ]);
      expect(yaml).toContain("geo-simplify");
      expect(yaml).toContain("geo-round-precision");
      expect(yaml).toContain("geo-rewind");
    },
  ),
);

// 7. Wave 12 Polish: Sutherland-Hodgman exact polygon clipping keeps all output coordinates strictly inside bbox
propTest(
  "Sutherland-Hodgman geo-clip-bbox clips polygons cleanly within exact bbox bounds without invalid rings",
  { maxRuns: 24 },
  property(
    gen.constantFrom(0.25, 0.4, 0.6),
    gen.constantFrom(1.4, 1.6, 1.8),
    (lo, hi) => {
      const diamond = utf8ToB64(
        JSON.stringify({
          type: "FeatureCollection",
          features: [
            {
              type: "Feature",
              properties: { name: "Diamond" },
              geometry: {
                type: "Polygon",
                coordinates: [
                  [
                    [0.0, 1.0],
                    [1.0, 0.0],
                    [2.0, 1.0],
                    [1.0, 2.0],
                    [0.0, 1.0],
                  ],
                ],
              },
            },
          ],
        }),
      );
      const res = callWasm<{
        after: { geo?: GeoInfo | null };
      }>("export2_process", {
        bytesBase64: diamond,
        fileName: "diamond.geojson",
        ops: [
          { op: "geo-clip-bbox", min_lon: lo, min_lat: lo, max_lon: hi, max_lat: hi },
        ] satisfies Operation[],
        targetFormat: "geojson",
      });
      const geo = res.after.geo!;
      expect(geo.feature_count).toBe(1);
      expect(geo.invalid_coord_count).toBe(0);
      expect(geo.total_area_km2).toBeGreaterThan(0);
      expect(geo.bbox![0]).toBeGreaterThanOrEqual(lo - 1e-5);
      expect(geo.bbox![1]).toBeGreaterThanOrEqual(lo - 1e-5);
      expect(geo.bbox![2]).toBeLessThanOrEqual(hi + 1e-5);
      expect(geo.bbox![3]).toBeLessThanOrEqual(hi + 1e-5);
    },
  ),
);

// 8. Wave 12 Polish: KML gx:Track + DEFLATE KMZ + 3D Z Shapefile elevation preservation + SVG scale bar & elevation sparkline
propTest(
  "KML gx:Track, DEFLATE KMZ, 3D Z Shapefile, and cartographic SVG scale bar + elevation profile round-trip cleanly",
  { maxRuns: 16 },
  property(gen.constantFrom<Format>("shp", "kmz", "gpx", "svg"), (target) => {
    const kmlSample = getSampleAssets().find((s) => s.id === "sample-kml")!;
    const out = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      after: { geo?: GeoInfo | null };
    }>("export2_process", {
      bytesBase64: kmlSample.bytesBase64,
      fileName: kmlSample.name,
      ops: [],
      targetFormat: target,
    });
    expect(out.outputFormat).toBe(target);
    if (target === "svg") {
      const svg = Buffer.from(out.outputBase64, "base64").toString("utf8");
      expect(svg).toContain('id="scale-bar"');
      expect(svg).toContain('id="elevation-profile"');
    } else if (target === "kmz") {
      const raw = Buffer.from(out.outputBase64, "base64");
      // Local file header compression method (bytes 8..10) == 8 (DEFLATE)
      expect(raw[8] | (raw[9] << 8)).toBe(8);
    } else {
      expect(out.after.geo?.has_elevation).toBe(true);
      expect(out.after.geo?.feature_count ?? 0).toBeGreaterThanOrEqual(2);
    }
  }),
);
