import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import type { Format, GeoInfo, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const GEO_TARGETS: Format[] = [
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

class GeospatialHost {
  format: Format = "geojson";
  bytesBase64: string;
  features = 2;
  vertices = 9;

  constructor() {
    this.bytesBase64 = this.seedMap();
  }

  private seedMap(): string {
    return utf8ToB64(
      JSON.stringify({
        type: "FeatureCollection",
        name: "Bay Trail MBT",
        features: [
          {
            type: "Feature",
            properties: { name: "Waterfront Path", category: "trail" },
            geometry: {
              type: "LineString",
              coordinates: [
                [-122.4771, 37.8085],
                [-122.4642, 37.8069],
                [-122.4488, 37.8058],
                [-122.4325, 37.8062],
                [-122.4162, 37.8074],
              ],
            },
          },
          {
            type: "Feature",
            properties: { name: "Park Zone", category: "park" },
            geometry: {
              type: "Polygon",
              coordinates: [
                [
                  [-122.478, 37.801],
                  [-122.456, 37.804],
                  [-122.452, 37.789],
                  [-122.478, 37.801],
                ],
              ],
            },
          },
        ],
      }),
    );
  }

  reset(): { format: Format; features: number } {
    this.format = "geojson";
    this.bytesBase64 = this.seedMap();
    this.features = 2;
    this.vertices = 9;
    return { format: this.format, features: this.features };
  }

  convert(target: Format): { format: Format; features: number; hasPreview: boolean } {
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { geo?: GeoInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `map.${this.format}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.bytesBase64 = res.outputBase64;
    this.features = res.after.geo?.feature_count ?? 0;
    this.vertices = res.after.geo?.vertex_count ?? 0;
    return {
      format: this.format,
      features: this.features,
      hasPreview: (res.previewPngBase64?.length ?? 0) > 80,
    };
  }

  rewindRoundSimplify(decimals: number): {
    features: number;
    invalid: number;
    maxDec: number;
  } {
    const res = callWasm<{
      outputBase64: string;
      after: { geo?: GeoInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `map.${this.format}`,
      ops: [
        { op: "geo-rewind" },
        { op: "geo-simplify", tolerance_m: 15 },
        { op: "geo-round-precision", decimals },
      ] satisfies Operation[],
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.features = res.after.geo?.feature_count ?? 0;
    this.vertices = res.after.geo?.vertex_count ?? 0;
    return {
      features: this.features,
      invalid: res.after.geo?.invalid_coord_count ?? 0,
      maxDec: res.after.geo?.max_precision_decimals ?? 0,
    };
  }

  mergeLayer(): { features: number; hasPreview: boolean } {
    const extraGpx = utf8ToB64(
      '<?xml version="1.0"?><gpx version="1.1"><wpt lat="37.8199" lon="-122.4783"><name>Bridge</name></wpt></gpx>',
    );
    const res = callWasm<{
      outputBase64: string;
      previewPngBase64?: string | null;
      featureCount: number;
      vertexCount: number;
    }>("export2_geo_merge", {
      items: [
        { name: `map.${this.format}`, bytesBase64: this.bytesBase64 },
        { name: "bridge.gpx", bytesBase64: extraGpx },
      ],
      targetFormat: "geojson",
    });
    this.format = "geojson";
    this.bytesBase64 = res.outputBase64;
    this.features = res.featureCount;
    this.vertices = res.vertexCount;
    return {
      features: this.features,
      hasPreview: (res.previewPngBase64?.length ?? 0) > 80,
    };
  }
}

type Act =
  | { op: "reset" }
  | { op: "convert"; target: Format }
  | { op: "rewind-round-simplify"; decimals: number }
  | { op: "merge-layer" };

const sut = host({
  open: () => new GeospatialHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset":
        return app.reset();
      case "convert":
        return app.convert(a.target);
      case "rewind-round-simplify":
        return app.rewindRoundSimplify(a.decimals);
      case "merge-layer":
        return app.mergeLayer();
    }
  },
  observe: (app) => ({
    format: app.format,
    features: app.features,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-geospatial-gis-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset" }, 2),
      choice<Act>({ op: "rewind-round-simplify", decimals: 5 }, 2),
      choice<Act>({ op: "rewind-round-simplify", decimals: 6 }, 1),
      choice<Act>({ op: "merge-layer" }, 2),
    ];
    for (const fmt of GEO_TARGETS) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; features: number; hasPreview: boolean };
      assert(r.format === sent.action.target, "geo-format-preserved", `got ${r.format} expected ${sent.action.target}`);
      assert(r.features >= 1, "geo-features-preserved", `got ${r.features} features`);
      assert(r.hasPreview, "geo-preview-generated", `missing previewPngBase64 for ${r.format}`);
    }
    if (sent.action.op === "rewind-round-simplify") {
      const r = reply as { features: number; invalid: number; maxDec: number };
      assert(r.features >= 1, "geo-op-features", `got ${r.features} features`);
      assert(r.invalid === 0, "geo-op-valid-wgs84", `got ${r.invalid} invalid coords`);
    }
    if (sent.action.op === "merge-layer") {
      const r = reply as { features: number; hasPreview: boolean };
      assert(r.features >= 2, "geo-merge-features", `expected >= 2 features, got ${r.features}`);
      assert(r.hasPreview, "geo-merge-preview", "missing previewPngBase64 for merged geojson");
    }
  },
  check(w) {
    w.collect(w.snapshots.sut.format, "geo-format");
  },
});
