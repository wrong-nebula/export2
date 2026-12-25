//! Wave 12: Pure-Rust Geospatial, GIS, GPS Tracks & Cartography Engine.
//!
//! Supports full bidirectional inspection, spatial transformation, cartographic rendering,
//! tabular bridging, multi-layer merging, and per-layer bursting across 9 geospatial formats:
//! - RFC 7946 `GeoJSON` (`.geojson`)
//! - RFC 8142 Newline-Delimited `GeoJSONSeq` (`.geojsonl`, `.geojsons`)
//! - OGC KML 2.2 (`.kml`)
//! - Compressed Google Earth KMZ (`.kmz`)
//! - GPS Exchange Format GPX 1.1 (`.gpx`)
//! - Quantized Shared-Arc `TopoJSON` v1 (`.topojson`)
//! - OGC Well-Known Text / EWKT (`.wkt`)
//! - Google / Mapbox / Strava Encoded Polyline (`.polyline`)
//! - ESRI Binary Shapefile geometry (`.shp`)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use quick_xml::events::Event;
use quick_xml::Reader;
use resvg::tiny_skia::Pixmap;
use resvg::usvg;
use serde_json::{Map, Value, json};

use crate::bundle::{BundleEntry, encode_deflated_zip, read_zip_entries};
use crate::engines::{data, document, formats_ext, raster};
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, GeoFeaturePreview, GeoInfo};
use crate::recipe::Operation;

const EARTH_RADIUS_M: f64 = 6_371_008.8;
const MAX_GEO_FEATURES: usize = 100_000;
const MAX_GEO_VERTICES: usize = 500_000;

/// Geographic coordinate in WGS84 (`lon`, `lat`) with optional elevation in meters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Coord {
    pub(crate) lon: f64,
    pub(crate) lat: f64,
    pub(crate) ele: Option<f64>,
}

impl Coord {
    const fn new(lon: f64, lat: f64, ele: Option<f64>) -> Self {
        Self { lon, lat, ele }
    }

    fn is_valid_wgs84(self) -> bool {
        self.lon.is_finite()
            && self.lat.is_finite()
            && (-180.0..=180.0).contains(&self.lon)
            && (-90.0..=90.0).contains(&self.lat)
            && self.ele.is_none_or(f64::is_finite)
    }

    fn clamped(self) -> Self {
        let lon = if self.lon.is_finite() {
            self.lon.clamp(-180.0, 180.0)
        } else {
            0.0
        };
        let lat = if self.lat.is_finite() {
            self.lat.clamp(-90.0, 90.0)
        } else {
            0.0
        };
        let ele = self.ele.filter(|z| z.is_finite());
        Self { lon, lat, ele }
    }

    fn rounded(self, decimals: u8) -> Self {
        let d = decimals.min(10);
        let factor = 10_f64.powi(i32::from(d));
        let round_val = |v: f64| {
            if v.is_finite() {
                let r = (v * factor).round() / factor;
                if r == 0.0 { 0.0 } else { r }
            } else {
                0.0
            }
        };
        Self {
            lon: round_val(self.lon),
            lat: round_val(self.lat),
            ele: self.ele.map(|z| {
                if z.is_finite() {
                    let r = (z * 100.0).round() / 100.0;
                    if r == 0.0 { 0.0 } else { r }
                } else {
                    0.0
                }
            }),
        }
    }

    fn same_xy(self, other: Self) -> bool {
        (self.lon - other.lon).abs() <= 1e-11 && (self.lat - other.lat).abs() <= 1e-11
    }
}

/// Core simple-feature geometry representation.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Geometry {
    Point(Coord),
    MultiPoint(Vec<Coord>),
    LineString(Vec<Coord>),
    MultiLineString(Vec<Vec<Coord>>),
    Polygon(Vec<Vec<Coord>>),
    MultiPolygon(Vec<Vec<Vec<Coord>>>),
}

impl Geometry {
    const fn type_name(&self) -> &'static str {
        match self {
            Self::Point(_) => "Point",
            Self::MultiPoint(_) => "MultiPoint",
            Self::LineString(_) => "LineString",
            Self::MultiLineString(_) => "MultiLineString",
            Self::Polygon(_) => "Polygon",
            Self::MultiPolygon(_) => "MultiPolygon",
        }
    }

    fn for_each_coord(&self, f: &mut impl FnMut(Coord)) {
        match self {
            Self::Point(c) => f(*c),
            Self::MultiPoint(pts) | Self::LineString(pts) => {
                for &c in pts {
                    f(c);
                }
            }
            Self::MultiLineString(lines) | Self::Polygon(lines) => {
                for line in lines {
                    for &c in line {
                        f(c);
                    }
                }
            }
            Self::MultiPolygon(polys) => {
                for poly in polys {
                    for ring in poly {
                        for &c in ring {
                            f(c);
                        }
                    }
                }
            }
        }
    }

    fn vertex_count(&self) -> usize {
        let mut count = 0usize;
        self.for_each_coord(&mut |_| count += 1);
        count
    }

    fn first_coord(&self) -> Option<Coord> {
        let mut first = None;
        self.for_each_coord(&mut |c| {
            if first.is_none() {
                first = Some(c);
            }
        });
        first
    }

    fn length_km(&self) -> f64 {
        match self {
            Self::Point(_) | Self::MultiPoint(_) => 0.0,
            Self::LineString(pts) => polyline_length_m(pts) / 1000.0,
            Self::MultiLineString(lines) => {
                lines.iter().map(|l| polyline_length_m(l)).sum::<f64>() / 1000.0
            }
            Self::Polygon(rings) => rings.iter().map(|r| polyline_length_m(r)).sum::<f64>() / 1000.0,
            Self::MultiPolygon(polys) => {
                polys
                    .iter()
                    .flat_map(|p| p.iter())
                    .map(|r| polyline_length_m(r))
                    .sum::<f64>()
                    / 1000.0
            }
        }
    }

    fn area_km2(&self) -> f64 {
        match self {
            Self::Polygon(rings) => polygon_area_km2(rings),
            Self::MultiPolygon(polys) => polys.iter().map(|p| polygon_area_km2(p)).sum(),
            _ => 0.0,
        }
    }

    fn unclosed_ring_count(&self) -> usize {
        let check_ring = |ring: &[Coord]| -> usize {
            if ring.len() < 4 {
                return 1;
            }
            usize::from(!ring[0].same_xy(ring[ring.len() - 1]))
        };
        match self {
            Self::Polygon(rings) => rings.iter().map(|r| check_ring(r)).sum(),
            Self::MultiPolygon(polys) => polys
                .iter()
                .flat_map(|p| p.iter())
                .map(|r| check_ring(r))
                .sum(),
            _ => 0,
        }
    }

    fn is_empty(&self) -> bool {
        match self {
            Self::Point(_) => false,
            Self::MultiPoint(pts) | Self::LineString(pts) => pts.is_empty(),
            Self::MultiLineString(lines) | Self::Polygon(lines) => {
                lines.is_empty() || lines.iter().all(Vec::is_empty)
            }
            Self::MultiPolygon(polys) => {
                polys.is_empty() || polys.iter().all(|p| p.is_empty() || p.iter().all(Vec::is_empty))
            }
        }
    }
}

/// A geospatial feature with geometry and structured attributes.
#[derive(Debug, Clone)]
pub(crate) struct GeoFeature {
    pub(crate) id: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) timestamp: Option<String>,
    pub(crate) properties: BTreeMap<String, Value>,
    pub(crate) geometry: Geometry,
}

/// Canonical geospatial document container.
#[derive(Debug, Clone, Default)]
pub(crate) struct GeoDocument {
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) srid: Option<u32>,
    pub(crate) features: Vec<GeoFeature>,
}

impl GeoDocument {
    fn bbox(&self) -> Option<[f64; 4]> {
        let mut min_lon = f64::INFINITY;
        let mut min_lat = f64::INFINITY;
        let mut max_lon = f64::NEG_INFINITY;
        let mut max_lat = f64::NEG_INFINITY;
        let mut found = false;
        for feat in &self.features {
            feat.geometry.for_each_coord(&mut |c| {
                if c.lon.is_finite() && c.lat.is_finite() {
                    found = true;
                    min_lon = min_lon.min(c.lon);
                    min_lat = min_lat.min(c.lat);
                    max_lon = max_lon.max(c.lon);
                    max_lat = max_lat.max(c.lat);
                }
            });
        }
        found.then_some([min_lon, min_lat, max_lon, max_lat])
    }

    fn inspect_info(&self) -> GeoInfo {
        let mut vertex_count = 0usize;
        let mut geom_types = BTreeSet::new();
        let mut prop_keys = BTreeSet::new();
        let mut min_ele = f64::INFINITY;
        let mut max_ele = f64::NEG_INFINITY;
        let mut has_elevation = false;
        let mut invalid_coord_count = 0usize;
        let mut max_precision_decimals = 0usize;
        let mut total_length_km = 0.0f64;
        let mut total_area_km2 = 0.0f64;
        let mut preview_features = Vec::new();

        for (idx, feat) in self.features.iter().enumerate() {
            geom_types.insert(feat.geometry.type_name().to_owned());
            for k in feat.properties.keys() {
                prop_keys.insert(k.clone());
            }
            let vcount = feat.geometry.vertex_count();
            vertex_count += vcount;
            let len_km = feat.geometry.length_km();
            total_length_km += len_km;
            total_area_km2 += feat.geometry.area_km2();
            invalid_coord_count += feat.geometry.unclosed_ring_count();

            feat.geometry.for_each_coord(&mut |c| {
                if !c.is_valid_wgs84() {
                    invalid_coord_count += 1;
                }
                max_precision_decimals = max_precision_decimals
                    .max(decimal_places(c.lon))
                    .max(decimal_places(c.lat));
                if let Some(z) = c.ele
                    && z.is_finite()
                {
                    has_elevation = true;
                    min_ele = min_ele.min(z);
                    max_ele = max_ele.max(z);
                }
            });

            if preview_features.len() < 12 {
                let label = feat
                    .name
                    .clone()
                    .or_else(|| {
                        feat.properties
                            .get("name")
                            .or_else(|| feat.properties.get("title"))
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned)
                    })
                    .unwrap_or_else(|| format!("{} #{}", feat.geometry.type_name(), idx + 1));
                let summary = if let Some(first) = feat.geometry.first_coord() {
                    if let Some(ele) = first.ele {
                        format!("{:.4}, {:.4} ({:.0}m)", first.lat, first.lon, ele)
                    } else {
                        format!("{:.4}, {:.4}", first.lat, first.lon)
                    }
                } else {
                    "empty".to_owned()
                };
                preview_features.push(GeoFeaturePreview {
                    name: truncate_display(&label, 48),
                    geometry_type: feat.geometry.type_name().to_owned(),
                    vertex_count: vcount,
                    length_km: round3(len_km),
                    summary,
                });
            }
        }

        GeoInfo {
            feature_count: self.features.len(),
            vertex_count,
            geometry_types: geom_types.into_iter().collect(),
            bbox: self.bbox().map(|b| [round6(b[0]), round6(b[1]), round6(b[2]), round6(b[3])]),
            has_elevation,
            min_elevation_m: has_elevation.then(|| round2(min_ele)),
            max_elevation_m: has_elevation.then(|| round2(max_ele)),
            total_length_km: round3(total_length_km),
            total_area_km2: round3(total_area_km2),
            invalid_coord_count,
            max_precision_decimals,
            property_keys: prop_keys.into_iter().take(24).collect(),
            preview_features,
        }
    }
}

/// Inspects any Wave 12 geospatial format into a structured [`AssetInspection`].
pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_geo(format, bytes)?;
    let info = doc.inspect_info();
    let mut inspection = AssetInspection::new(format, bytes.len());
    inspection.kind = MediaKind::Geo;
    inspection.width = Some(720);
    inspection.height = Some(460);
    inspection.colors = vec![
        "#0B1017".to_owned(),
        "#38BDF8".to_owned(),
        "#22D3EE".to_owned(),
        "#10B981".to_owned(),
        "#FACC15".to_owned(),
    ];
    inspection.geo = Some(info);
    Ok(inspection)
}

/// Processes a geospatial asset through spatial operations and encodes into `target_format`.
pub(crate) fn process(
    source_format: Format,
    bytes: &[u8],
    target_format: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_geo(source_format, bytes)?;
    let mut log = apply_ops(&mut doc, ops);
    let out_bytes = encode_target(&doc, target_format, quality)?;
    if source_format != target_format {
        log.push(format!("convert {source_format} -> {target_format}"));
    } else if log.is_empty() {
        log.push(format!("re-encode {target_format}"));
    }
    Ok((out_bytes, log))
}

/// Bridges tabular/structured data (`CSV`, `TSV`, `XLSX`, `JSON`, `JSONL`, `YAML`, `TOML`, `XML`, `SQL`)
/// containing `lat`/`lon` or `wkt` columns directly into any geospatial format.
pub(crate) fn process_from_data(
    source_format: Format,
    bytes: &[u8],
    target_format: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let (csv_bytes, mut log) = data::process(source_format, bytes, Format::Csv, &[], quality)?;
    let csv_text = std::str::from_utf8(&csv_bytes)
        .map_err(|e| Error::codec("geo", format!("invalid UTF-8 tabular export: {e}")))?;
    let mut doc = parse_geo_csv(csv_text)?;
    log.extend(apply_ops(&mut doc, ops));
    let out_bytes = encode_target(&doc, target_format, quality)?;
    log.push(format!("bridge {source_format} -> {target_format}"));
    Ok((out_bytes, log))
}

/// Merges multiple geospatial datasets into a single combined `GeoJSON`, `KML`, `KMZ`, `GPX`, `TopoJSON`, `WKT`, or `SVG` map.
///
/// # Errors
///
/// Returns an error if `inputs` is empty, any input fails to parse, or `target_format` is unsupported.
pub fn merge_geo(
    inputs: &[(&[u8], Option<&Path>)],
    target_format: Format,
) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec("geo", "at least one geospatial file is required to merge"));
    }
    let mut merged = GeoDocument {
        name: Some("Merged Geospatial Layer".to_owned()),
        description: Some(format!("Combined {} layers via Export²", inputs.len())),
        srid: Some(4326),
        features: Vec::new(),
    };
    for (idx, (raw, hint)) in inputs.iter().enumerate() {
        let fmt = Format::detect(*hint, raw)?;
        let doc = if fmt.is_geo() {
            parse_geo(fmt, raw)?
        } else if fmt.is_data() {
            let (csv_bytes, _) = data::process(fmt, raw, Format::Csv, &[], None)?;
            let text = std::str::from_utf8(&csv_bytes)
                .map_err(|e| Error::codec("geo", format!("invalid UTF-8 tabular input: {e}")))?;
            parse_geo_csv(text)?
        } else {
            return Err(Error::codec(
                "geo",
                format!("unsupported merge input format: {fmt}"),
            ));
        };
        let layer_name = hint
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .map_or_else(|| format!("layer_{}", idx + 1), ToOwned::to_owned);
        for mut feat in doc.features {
            feat.properties
                .entry("_layer".to_owned())
                .or_insert_with(|| Value::String(layer_name.clone()));
            merged.features.push(feat);
            if merged.features.len() >= MAX_GEO_FEATURES {
                break;
            }
        }
    }
    encode_target(&merged, target_format, Some(90))
}

/// Explodes a geospatial file into per-geometry-type `.geojson` layers, `features.csv`, and `map.svg`.
pub(crate) fn explode_geo(
    format: Format,
    bytes: &[u8],
    stem: &str,
) -> Result<Vec<BundleEntry>> {
    let doc = parse_geo(format, bytes)?;
    let mut by_type: BTreeMap<String, Vec<GeoFeature>> = BTreeMap::new();
    for feat in &doc.features {
        let key = feat.geometry.type_name().to_ascii_lowercase();
        by_type.entry(key).or_default().push(feat.clone());
    }

    let mut entries = Vec::new();
    for (geom_kind, feats) in by_type {
        let sub = GeoDocument {
            name: Some(format!("{stem}-{geom_kind}")),
            description: doc.description.clone(),
            srid: doc.srid,
            features: feats,
        };
        let encoded = encode_geojson(&sub);
        entries.push(BundleEntry {
            path: format!("{stem}/layers/{geom_kind}.geojson"),
            input_bytes: bytes.len(),
            bytes: encoded.into_bytes(),
            format: "geojson".to_owned(),
        });
    }

    let csv = encode_features_csv(&doc);
    entries.push(BundleEntry {
        path: format!("{stem}/features.csv"),
        input_bytes: bytes.len(),
        bytes: csv.into_bytes(),
        format: "csv".to_owned(),
    });

    let svg = render_map_svg(&doc, 960, 600);
    entries.push(BundleEntry {
        path: format!("{stem}/map.svg"),
        input_bytes: bytes.len(),
        bytes: svg.into_bytes(),
        format: "svg".to_owned(),
    });

    let summary = serde_json::to_vec_pretty(&doc.inspect_info()).unwrap_or_default();
    entries.push(BundleEntry {
        path: format!("{stem}/manifest.json"),
        input_bytes: bytes.len(),
        bytes: summary,
        format: "json".to_owned(),
    });
    Ok(entries)
}

/// Renders a crisp 720x460 cartographic preview PNG directly for WASM / Studio viewers.
#[expect(dead_code, reason = "helper for direct preview callers")]
pub(crate) fn render_preview_png(format: Format, bytes: &[u8]) -> Result<Vec<u8>> {
    let doc = parse_geo(format, bytes)?;
    render_map_png(&doc, 720, 460)
}

// ============================================================================
// Operations
// ============================================================================

#[expect(clippy::too_many_lines, reason = "dispatches all geospatial transformation operations")]
fn apply_ops(doc: &mut GeoDocument, ops: &[Operation]) -> Vec<String> {
    let mut log = Vec::new();
    for op in ops {
        match op {
            Operation::GeoSimplify { tolerance_m } => {
                let tol = if tolerance_m.is_finite() {
                    tolerance_m.max(0.0)
                } else {
                    0.0
                };
                if tol > 0.0 {
                    let before_v: usize = doc.features.iter().map(|f| f.geometry.vertex_count()).sum();
                    for feat in &mut doc.features {
                        simplify_geometry(&mut feat.geometry, tol);
                    }
                    let after_v: usize = doc.features.iter().map(|f| f.geometry.vertex_count()).sum();
                    log.push(format!("geo-simplify ({tol:.1}m: {before_v} -> {after_v} vertices)"));
                }
            }
            Operation::GeoRoundPrecision { decimals } => {
                let d = (*decimals).min(10);
                for feat in &mut doc.features {
                    round_geometry(&mut feat.geometry, d);
                }
                log.push(format!("geo-round-precision ({d} decimals)"));
            }
            Operation::GeoClipBbox {
                min_lon,
                min_lat,
                max_lon,
                max_lat,
            } => {
                let lo_x = min_lon.min(*max_lon);
                let hi_x = min_lon.max(*max_lon);
                let lo_y = min_lat.min(*max_lat);
                let hi_y = min_lat.max(*max_lat);
                if lo_x.is_finite() && hi_x.is_finite() && lo_y.is_finite() && hi_y.is_finite() {
                    let before_f = doc.features.len();
                    doc.features.retain_mut(|feat| {
                        clip_geometry_bbox(&mut feat.geometry, lo_x, lo_y, hi_x, hi_y)
                            && !feat.geometry.is_empty()
                    });
                    log.push(format!(
                        "geo-clip-bbox ([{lo_x:.3},{lo_y:.3},{hi_x:.3},{hi_y:.3}]: {before_f} -> {} features)",
                        doc.features.len()
                    ));
                }
            }
            Operation::GeoRewind => {
                for feat in &mut doc.features {
                    rewind_and_repair_geometry(&mut feat.geometry);
                }
                doc.features.retain(|f| !f.geometry.is_empty());
                log.push("geo-rewind (RFC 7946 winding & WGS84 repair)".to_owned());
            }
            Operation::GeoFilter {
                geometry_type,
                property_key,
                property_value,
            } => {
                let before_f = doc.features.len();
                let gtype = geometry_type.as_deref().map(str::trim).filter(|s| !s.is_empty());
                let pkey = property_key.as_deref().map(str::trim).filter(|s| !s.is_empty());
                let pval = property_value.as_deref().map(str::trim).filter(|s| !s.is_empty());
                doc.features.retain(|feat| {
                    if let Some(gt) = gtype
                        && !feat.geometry.type_name().eq_ignore_ascii_case(gt)
                    {
                        return false;
                    }
                    if let Some(k) = pkey {
                        let matched_val = if k.eq_ignore_ascii_case("name") {
                            feat.name
                                .clone()
                                .or_else(|| feat.properties.get(k).map(value_to_string))
                        } else {
                            feat.properties
                                .iter()
                                .find(|(pk, _)| pk.eq_ignore_ascii_case(k))
                                .map(|(_, v)| value_to_string(v))
                        };
                        let Some(actual) = matched_val else {
                            return false;
                        };
                        if let Some(want) = pval
                            && !actual.to_ascii_lowercase().contains(&want.to_ascii_lowercase())
                        {
                            return false;
                        }
                    }
                    true
                });
                log.push(format!(
                    "geo-filter ({before_f} -> {} features)",
                    doc.features.len()
                ));
            }
            Operation::GeoStripProperties { keep_keys } => {
                let keep_set: Option<BTreeSet<String>> = keep_keys.as_ref().map(|ks| {
                    ks.iter()
                        .map(|k| k.trim().to_ascii_lowercase())
                        .filter(|k| !k.is_empty())
                        .collect()
                });
                for feat in &mut doc.features {
                    if let Some(keep) = &keep_set {
                        feat.properties
                            .retain(|k, _| keep.contains(&k.to_ascii_lowercase()));
                        if !keep.contains("name") {
                            feat.name = None;
                        }
                        if !keep.contains("description") {
                            feat.description = None;
                        }
                        if !keep.contains("timestamp") && !keep.contains("time") {
                            feat.timestamp = None;
                        }
                    } else {
                        feat.properties.clear();
                        feat.description = None;
                        feat.timestamp = None;
                    }
                }
                log.push(match keep_keys {
                    Some(k) if !k.is_empty() => format!("geo-strip-properties (keep {})", k.join(", ")),
                    _ => "geo-strip-properties (all)".to_owned(),
                });
            }
            Operation::StripMetadata => {
                doc.description = None;
                for feat in &mut doc.features {
                    feat.timestamp = None;
                    feat.description = None;
                    feat.properties.retain(|k, _| {
                        let kl = k.to_ascii_lowercase();
                        !matches!(
                            kl.as_str(),
                            "author" | "creator" | "email" | "phone" | "user" | "device" | "software" | "time" | "timestamp"
                        )
                    });
                }
                log.push("strip-metadata (timestamps & author tags removed)".to_owned());
            }
            Operation::Optimize => {
                for feat in &mut doc.features {
                    rewind_and_repair_geometry(&mut feat.geometry);
                    round_geometry(&mut feat.geometry, 6);
                    feat.properties.retain(|_, v| !v.is_null());
                }
                doc.features.retain(|f| !f.geometry.is_empty());
                log.push("optimize (rewind + 6-decimal precision + null strip)".to_owned());
            }
            _ => {}
        }
    }
    log
}

fn simplify_geometry(geom: &mut Geometry, tolerance_m: f64) {
    match geom {
        Geometry::Point(_) | Geometry::MultiPoint(_) => {}
        Geometry::LineString(pts) => {
            *pts = rdp_simplify_line(pts, tolerance_m, false);
        }
        Geometry::MultiLineString(lines) => {
            for line in lines {
                *line = rdp_simplify_line(line, tolerance_m, false);
            }
        }
        Geometry::Polygon(rings) => {
            for ring in rings {
                *ring = rdp_simplify_line(ring, tolerance_m, true);
            }
        }
        Geometry::MultiPolygon(polys) => {
            for poly in polys {
                for ring in poly {
                    *ring = rdp_simplify_line(ring, tolerance_m, true);
                }
            }
        }
    }
}

fn rdp_simplify_line(pts: &[Coord], tolerance_m: f64, closed_ring: bool) -> Vec<Coord> {
    let min_keep = if closed_ring { 4 } else { 2 };
    if pts.len() <= min_keep {
        return pts.to_vec();
    }
    if closed_ring {
        // Keep closure anchor while simplifying the open vertex sequence.
        let open = if pts[0].same_xy(pts[pts.len() - 1]) {
            &pts[..pts.len() - 1]
        } else {
            pts
        };
        if open.len() <= 3 {
            let mut out = open.to_vec();
            if let Some(&first) = out.first() {
                out.push(first);
            }
            return out;
        }
        // Split at farthest vertex from open[0] so closed ring simplification is symmetric.
        let mut far_idx = 1usize;
        let mut far_dist = -1.0f64;
        for (i, &c) in open.iter().enumerate().skip(1) {
            let d = haversine_m(open[0], c);
            if d > far_dist {
                far_dist = d;
                far_idx = i;
            }
        }
        let mut left = rdp_recursive(&open[..=far_idx], tolerance_m);
        let mut right_slice = open[far_idx..].to_vec();
        right_slice.push(open[0]);
        let right = rdp_recursive(&right_slice, tolerance_m);
        left.pop();
        left.extend(right);
        if left.len() < 4 {
            return pts.to_vec();
        }
        return left;
    }
    rdp_recursive(pts, tolerance_m)
}

fn rdp_recursive(pts: &[Coord], tolerance_m: f64) -> Vec<Coord> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let first = pts[0];
    let last = pts[pts.len() - 1];
    let mut max_dist = 0.0f64;
    let mut max_idx = 0usize;
    for (i, &p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d = point_to_segment_m(p, first, last);
        if d > max_dist {
            max_dist = d;
            max_idx = i;
        }
    }
    if max_dist > tolerance_m && max_idx > 0 && max_idx + 1 < pts.len() {
        let mut left = rdp_recursive(&pts[..=max_idx], tolerance_m);
        let right = rdp_recursive(&pts[max_idx..], tolerance_m);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![first, last]
    }
}

fn round_geometry(geom: &mut Geometry, decimals: u8) {
    let round_seq = |pts: &mut Vec<Coord>, closed: bool| {
        let mut out: Vec<Coord> = Vec::with_capacity(pts.len());
        for &c in pts.iter() {
            let r = c.rounded(decimals);
            if out.last().is_none_or(|prev| !prev.same_xy(r)) {
                out.push(r);
            }
        }
        if closed && out.len() >= 3 && !out[0].same_xy(out[out.len() - 1]) {
            out.push(out[0]);
        }
        if out.len() >= if closed { 4 } else { 1 } {
            *pts = out;
        } else {
            for c in pts.iter_mut() {
                *c = c.rounded(decimals);
            }
        }
    };
    match geom {
        Geometry::Point(c) => *c = c.rounded(decimals),
        Geometry::MultiPoint(pts) => {
            for c in pts {
                *c = c.rounded(decimals);
            }
        }
        Geometry::LineString(pts) => round_seq(pts, false),
        Geometry::MultiLineString(lines) => {
            for line in lines {
                round_seq(line, false);
            }
        }
        Geometry::Polygon(rings) => {
            for ring in rings {
                round_seq(ring, true);
            }
        }
        Geometry::MultiPolygon(polys) => {
            for poly in polys {
                for ring in poly {
                    round_seq(ring, true);
                }
            }
        }
    }
}

fn rewind_and_repair_geometry(geom: &mut Geometry) {
    let repair_ring = |ring: &mut Vec<Coord>, want_ccw: bool| {
        ring.retain(|c| c.lon.is_finite() && c.lat.is_finite());
        for c in ring.iter_mut() {
            *c = c.clamped();
        }
        if ring.len() < 3 {
            ring.clear();
            return;
        }
        if !ring[0].same_xy(ring[ring.len() - 1]) {
            ring.push(ring[0]);
        }
        let area = signed_ring_area_deg2(ring);
        let is_ccw = area > 0.0;
        if (want_ccw && !is_ccw) || (!want_ccw && is_ccw) {
            ring.reverse();
        }
    };
    match geom {
        Geometry::Point(c) => *c = c.clamped(),
        Geometry::MultiPoint(pts) | Geometry::LineString(pts) => {
            pts.retain(|c| c.lon.is_finite() && c.lat.is_finite());
            for c in pts {
                *c = c.clamped();
            }
        }
        Geometry::MultiLineString(lines) => {
            for line in lines.iter_mut() {
                line.retain(|c| c.lon.is_finite() && c.lat.is_finite());
                for c in line.iter_mut() {
                    *c = c.clamped();
                }
            }
            lines.retain(|l| !l.is_empty());
        }
        Geometry::Polygon(rings) => {
            for (idx, ring) in rings.iter_mut().enumerate() {
                repair_ring(ring, idx == 0);
            }
            rings.retain(|r| r.len() >= 4);
        }
        Geometry::MultiPolygon(polys) => {
            for poly in polys.iter_mut() {
                for (idx, ring) in poly.iter_mut().enumerate() {
                    repair_ring(ring, idx == 0);
                }
                poly.retain(|r| r.len() >= 4);
            }
            polys.retain(|p| !p.is_empty());
        }
    }
}

fn in_bbox(c: Coord, min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> bool {
    c.lon >= min_x && c.lon <= max_x && c.lat >= min_y && c.lat <= max_y
}

fn clip_geometry_bbox(
    geom: &mut Geometry,
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
) -> bool {
    match geom {
        Geometry::Point(c) => in_bbox(*c, min_x, min_y, max_x, max_y),
        Geometry::MultiPoint(pts) => {
            pts.retain(|&c| in_bbox(c, min_x, min_y, max_x, max_y));
            !pts.is_empty()
        }
        Geometry::LineString(pts) => {
            let clipped = clip_line_to_bbox(pts, min_x, min_y, max_x, max_y);
            if clipped.len() >= 2 {
                *pts = clipped;
                true
            } else {
                false
            }
        }
        Geometry::MultiLineString(lines) => {
            let mut kept = Vec::new();
            for line in lines.iter() {
                let c = clip_line_to_bbox(line, min_x, min_y, max_x, max_y);
                if c.len() >= 2 {
                    kept.push(c);
                }
            }
            *lines = kept;
            !lines.is_empty()
        }
        Geometry::Polygon(rings) => {
            let clipped = clip_polygon_rings_bbox(rings, min_x, min_y, max_x, max_y);
            if clipped.is_empty() {
                false
            } else {
                *rings = clipped;
                true
            }
        }
        Geometry::MultiPolygon(polys) => {
            polys.retain_mut(|poly| {
                let clipped = clip_polygon_rings_bbox(poly, min_x, min_y, max_x, max_y);
                if clipped.is_empty() {
                    false
                } else {
                    *poly = clipped;
                    true
                }
            });
            !polys.is_empty()
        }
    }
}

/// Sutherland-Hodgman 4-half-plane exact polygon clipper for axis-aligned WGS84 bounding boxes.
fn clip_polygon_rings_bbox(
    rings: &[Vec<Coord>],
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
) -> Vec<Vec<Coord>> {
    let mut out = Vec::new();
    for (idx, ring) in rings.iter().enumerate() {
        let clipped = clip_ring_sutherland_hodgman(ring, min_x, min_y, max_x, max_y);
        if clipped.len() >= 4 && signed_ring_area_deg2(&clipped).abs() > 1e-12 {
            out.push(clipped);
        } else if idx == 0 {
            // Exterior ring clipped completely outside bbox.
            return Vec::new();
        }
    }
    out
}

#[expect(clippy::too_many_lines, reason = "4-half-plane Sutherland-Hodgman polygon clipper")]
fn clip_ring_sutherland_hodgman(
    ring: &[Coord],
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
) -> Vec<Coord> {
    if ring.len() < 3 {
        return Vec::new();
    }
    let mut subject: Vec<Coord> = if ring.len() >= 2 && ring[0].same_xy(ring[ring.len() - 1]) {
        ring[..ring.len() - 1].to_vec()
    } else {
        ring.to_vec()
    };

    let clip_edge = |pts: &[Coord],
                     inside: &dyn Fn(Coord) -> bool,
                     intersect: &dyn Fn(Coord, Coord) -> Coord|
     -> Vec<Coord> {
        if pts.is_empty() {
            return Vec::new();
        }
        let mut res = Vec::with_capacity(pts.len() + 2);
        let mut prev = pts[pts.len() - 1];
        let mut prev_in = inside(prev);
        for &curr in pts {
            let curr_in = inside(curr);
            if curr_in {
                if !prev_in {
                    res.push(intersect(prev, curr));
                }
                res.push(curr);
            } else if prev_in {
                res.push(intersect(prev, curr));
            }
            prev = curr;
            prev_in = curr_in;
        }
        res
    };

    let lerp_coord = |a: Coord, b: Coord, t: f64| -> Coord {
        let tc = t.clamp(0.0, 1.0);
        let ele = match (a.ele, b.ele) {
            (Some(ea), Some(eb)) => Some(ea + (eb - ea) * tc),
            (Some(ea), None) => Some(ea),
            (None, Some(eb)) => Some(eb),
            (None, None) => None,
        };
        Coord::new(a.lon + (b.lon - a.lon) * tc, a.lat + (b.lat - a.lat) * tc, ele)
    };

    subject = clip_edge(
        &subject,
        &|c| c.lon >= min_x,
        &|a, b| {
            let denom = b.lon - a.lon;
            let t = if denom.abs() < 1e-15 { 0.0 } else { (min_x - a.lon) / denom };
            let mut p = lerp_coord(a, b, t);
            p.lon = min_x;
            p
        },
    );
    subject = clip_edge(
        &subject,
        &|c| c.lon <= max_x,
        &|a, b| {
            let denom = b.lon - a.lon;
            let t = if denom.abs() < 1e-15 { 0.0 } else { (max_x - a.lon) / denom };
            let mut p = lerp_coord(a, b, t);
            p.lon = max_x;
            p
        },
    );
    subject = clip_edge(
        &subject,
        &|c| c.lat >= min_y,
        &|a, b| {
            let denom = b.lat - a.lat;
            let t = if denom.abs() < 1e-15 { 0.0 } else { (min_y - a.lat) / denom };
            let mut p = lerp_coord(a, b, t);
            p.lat = min_y;
            p
        },
    );
    subject = clip_edge(
        &subject,
        &|c| c.lat <= max_y,
        &|a, b| {
            let denom = b.lat - a.lat;
            let t = if denom.abs() < 1e-15 { 0.0 } else { (max_y - a.lat) / denom };
            let mut p = lerp_coord(a, b, t);
            p.lat = max_y;
            p
        },
    );

    if subject.len() < 3 {
        return Vec::new();
    }
    let mut deduped: Vec<Coord> = Vec::with_capacity(subject.len() + 1);
    for c in subject {
        if deduped.last().is_none_or(|prev| !prev.same_xy(c)) {
            deduped.push(c);
        }
    }
    if deduped.len() < 3 {
        return Vec::new();
    }
    if !deduped[0].same_xy(deduped[deduped.len() - 1]) {
        deduped.push(deduped[0]);
    }
    deduped
}

fn clip_line_to_bbox(
    pts: &[Coord],
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
) -> Vec<Coord> {
    let mut out = Vec::new();
    for pair in pts.windows(2) {
        if let Some((a, b)) = liang_barsky_clip(pair[0], pair[1], min_x, min_y, max_x, max_y) {
            if out.last().is_none_or(|prev: &Coord| !prev.same_xy(a)) {
                out.push(a);
            }
            if out.last().is_none_or(|prev: &Coord| !prev.same_xy(b)) {
                out.push(b);
            }
        }
    }
    out
}

fn liang_barsky_clip(
    start: Coord,
    end: Coord,
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
) -> Option<(Coord, Coord)> {
    let dx = end.lon - start.lon;
    let dy = end.lat - start.lat;
    let slopes = [-dx, dx, -dy, dy];
    let margins = [
        start.lon - min_x,
        max_x - start.lon,
        start.lat - min_y,
        max_y - start.lat,
    ];
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    for i in 0..4 {
        if slopes[i].abs() < 1e-15 {
            if margins[i] < 0.0 {
                return None;
            }
        } else {
            let ratio = margins[i] / slopes[i];
            if slopes[i] < 0.0 {
                if ratio > t1 {
                    return None;
                }
                if ratio > t0 {
                    t0 = ratio;
                }
            } else {
                if ratio < t0 {
                    return None;
                }
                if ratio < t1 {
                    t1 = ratio;
                }
            }
        }
    }
    let lerp_ele = |t: f64| match (start.ele, end.ele) {
        (Some(ea), Some(eb)) => Some(ea + (eb - ea) * t),
        (Some(ea), None) => Some(ea),
        (None, Some(eb)) => Some(eb),
        (None, None) => None,
    };
    let c0 = Coord::new(start.lon + t0 * dx, start.lat + t0 * dy, lerp_ele(t0));
    let c1 = Coord::new(start.lon + t1 * dx, start.lat + t1 * dy, lerp_ele(t1));
    Some((c0, c1))
}

// ============================================================================
// Geodesy Math
// ============================================================================

fn haversine_m(a: Coord, b: Coord) -> f64 {
    if !a.lon.is_finite() || !a.lat.is_finite() || !b.lon.is_finite() || !b.lat.is_finite() {
        return 0.0;
    }
    let dlat = (b.lat - a.lat).to_radians();
    let dlon = (b.lon - a.lon).to_radians();
    let lat1 = a.lat.to_radians();
    let lat2 = b.lat.to_radians();
    let s1 = (dlat * 0.5).sin();
    let s2 = (dlon * 0.5).sin();
    let h = (s1 * s1 + lat1.cos() * lat2.cos() * s2 * s2).clamp(0.0, 1.0);
    2.0 * EARTH_RADIUS_M * h.sqrt().asin()
}

fn polyline_length_m(pts: &[Coord]) -> f64 {
    pts.windows(2).map(|w| haversine_m(w[0], w[1])).sum()
}

fn point_to_segment_m(p: Coord, a: Coord, b: Coord) -> f64 {
    let mean_lat = f64::midpoint(a.lat, b.lat).to_radians().cos().max(0.01);
    let m_per_deg_lat = 111_132.92;
    let m_per_deg_lon = 111_319.49 * mean_lat;
    let px = (p.lon - a.lon) * m_per_deg_lon;
    let py = (p.lat - a.lat) * m_per_deg_lat;
    let bx = (b.lon - a.lon) * m_per_deg_lon;
    let by = (b.lat - a.lat) * m_per_deg_lat;
    let len_sq = bx * bx + by * by;
    if len_sq <= 1e-12 {
        return (px * px + py * py).sqrt();
    }
    let t = ((px * bx + py * by) / len_sq).clamp(0.0, 1.0);
    let dx = px - t * bx;
    let dy = py - t * by;
    (dx * dx + dy * dy).sqrt()
}

fn signed_ring_area_deg2(ring: &[Coord]) -> f64 {
    if ring.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0f64;
    for i in 0..ring.len() {
        let j = (i + 1) % ring.len();
        sum += ring[i].lon * ring[j].lat - ring[j].lon * ring[i].lat;
    }
    0.5 * sum
}

fn ring_area_km2(ring: &[Coord]) -> f64 {
    if ring.len() < 3 {
        return 0.0;
    }
    let mean_lat = ring.iter().map(|c| c.lat).sum::<f64>() / (ring.len() as f64);
    let km_per_deg_lat = 111.132_92;
    let km_per_deg_lon = 111.319_49 * mean_lat.to_radians().cos().abs().max(0.001);
    signed_ring_area_deg2(ring).abs() * km_per_deg_lat * km_per_deg_lon
}

fn polygon_area_km2(rings: &[Vec<Coord>]) -> f64 {
    let Some(outer) = rings.first() else {
        return 0.0;
    };
    let mut total = ring_area_km2(outer);
    for hole in rings.iter().skip(1) {
        total = (total - ring_area_km2(hole)).max(0.0);
    }
    total
}

fn decimal_places(v: f64) -> usize {
    if !v.is_finite() {
        return 0;
    }
    let s = format!("{v}");
    let Some((_, frac)) = s.split_once('.') else {
        return 0;
    };
    frac.trim_end_matches('0').len()
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn round6(v: f64) -> f64 {
    (v * 1_000_000.0).round() / 1_000_000.0
}

// ============================================================================
// Parsing Dispatch (9 Geospatial Formats)
// ============================================================================

pub(crate) fn parse_geo(format: Format, bytes: &[u8]) -> Result<GeoDocument> {
    match format {
        Format::Geojson => parse_geojson(bytes),
        Format::GeojsonSeq => parse_geojson_seq(bytes),
        Format::Kml => parse_kml(bytes),
        Format::Kmz => parse_kmz(bytes),
        Format::Gpx => parse_gpx(bytes),
        Format::Topojson => parse_topojson(bytes),
        Format::Wkt => parse_wkt(bytes),
        Format::Polyline => parse_polyline(bytes),
        Format::Shp => parse_shp(bytes),
        other => Err(Error::codec(
            other.extension(),
            format!("unsupported geospatial input format: {other}"),
        )),
    }
}

// --- 1. GeoJSON ---

fn parse_geojson(bytes: &[u8]) -> Result<GeoDocument> {
    let val: Value = serde_json::from_slice(bytes)
        .map_err(|e| Error::codec("geojson", format!("invalid GeoJSON: {e}")))?;
    let mut doc = GeoDocument {
        name: val.get("name").and_then(Value::as_str).map(ToOwned::to_owned),
        description: None,
        srid: Some(4326),
        features: Vec::new(),
    };
    parse_geojson_value(&val, &mut doc.features)?;
    Ok(doc)
}

fn parse_geojson_value(val: &Value, out: &mut Vec<GeoFeature>) -> Result<()> {
    if out.len() >= MAX_GEO_FEATURES {
        return Ok(());
    }
    let kind = val
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::codec("geojson", "missing GeoJSON `type` field"))?;
    match kind {
        "FeatureCollection" => {
            let feats = val
                .get("features")
                .and_then(Value::as_array)
                .ok_or_else(|| Error::codec("geojson", "FeatureCollection missing `features` array"))?;
            for item in feats {
                parse_geojson_feature(item, out)?;
                if out.len() >= MAX_GEO_FEATURES {
                    break;
                }
            }
            Ok(())
        }
        "Feature" => parse_geojson_feature(val, out),
        "GeometryCollection" => {
            if let Some(geoms) = val.get("geometries").and_then(Value::as_array) {
                for g in geoms {
                    parse_geojson_geometry(g, &BTreeMap::new(), None, out)?;
                }
            }
            Ok(())
        }
        _ => parse_geojson_geometry(val, &BTreeMap::new(), None, out),
    }
}

fn parse_geojson_feature(val: &Value, out: &mut Vec<GeoFeature>) -> Result<()> {
    let id = val.get("id").map(value_to_string);
    let mut props = BTreeMap::new();
    if let Some(obj) = val.get("properties").and_then(Value::as_object) {
        for (k, v) in obj {
            props.insert(k.clone(), v.clone());
        }
    }
    let Some(geom_val) = val.get("geometry") else {
        return Ok(());
    };
    if geom_val.is_null() {
        return Ok(());
    }
    parse_geojson_geometry(geom_val, &props, id, out)
}

fn parse_geojson_geometry(
    val: &Value,
    props: &BTreeMap<String, Value>,
    id: Option<String>,
    out: &mut Vec<GeoFeature>,
) -> Result<()> {
    let kind = val
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::codec("geojson", "geometry missing `type`"))?;
    if kind == "GeometryCollection" {
        if let Some(geoms) = val.get("geometries").and_then(Value::as_array) {
            for g in geoms {
                parse_geojson_geometry(g, props, id.clone(), out)?;
            }
        }
        return Ok(());
    }
    let coords = val
        .get("coordinates")
        .ok_or_else(|| Error::codec("geojson", format!("{kind} missing `coordinates`")))?;
    let geometry = match kind {
        "Point" => Geometry::Point(parse_json_coord(coords)?),
        "MultiPoint" => Geometry::MultiPoint(parse_json_coord_list(coords)?),
        "LineString" => Geometry::LineString(parse_json_coord_list(coords)?),
        "MultiLineString" => Geometry::MultiLineString(parse_json_coord_rings(coords)?),
        "Polygon" => Geometry::Polygon(parse_json_coord_rings(coords)?),
        "MultiPolygon" => {
            let arr = coords
                .as_array()
                .ok_or_else(|| Error::codec("geojson", "MultiPolygon coordinates must be array"))?;
            let mut polys = Vec::with_capacity(arr.len());
            for p in arr {
                polys.push(parse_json_coord_rings(p)?);
            }
            Geometry::MultiPolygon(polys)
        }
        other => {
            return Err(Error::codec(
                "geojson",
                format!("unsupported geometry type `{other}`"),
            ));
        }
    };
    let name = props
        .get("name")
        .or_else(|| props.get("title"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let description = props
        .get("description")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let timestamp = props
        .get("timestamp")
        .or_else(|| props.get("time"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    out.push(GeoFeature {
        id,
        name,
        description,
        timestamp,
        properties: props.clone(),
        geometry,
    });
    Ok(())
}

fn parse_json_coord(val: &Value) -> Result<Coord> {
    let arr = val
        .as_array()
        .ok_or_else(|| Error::codec("geojson", "coordinate must be an array"))?;
    if arr.len() < 2 {
        return Err(Error::codec("geojson", "coordinate needs at least [lon, lat]"));
    }
    let lon = arr[0]
        .as_f64()
        .ok_or_else(|| Error::codec("geojson", "invalid longitude"))?;
    let lat = arr[1]
        .as_f64()
        .ok_or_else(|| Error::codec("geojson", "invalid latitude"))?;
    let ele = arr.get(2).and_then(Value::as_f64);
    Ok(Coord::new(lon, lat, ele))
}

fn parse_json_coord_list(val: &Value) -> Result<Vec<Coord>> {
    let arr = val
        .as_array()
        .ok_or_else(|| Error::codec("geojson", "coordinate list must be an array"))?;
    let mut pts = Vec::with_capacity(arr.len().min(MAX_GEO_VERTICES));
    for item in arr.iter().take(MAX_GEO_VERTICES) {
        pts.push(parse_json_coord(item)?);
    }
    Ok(pts)
}

fn parse_json_coord_rings(val: &Value) -> Result<Vec<Vec<Coord>>> {
    let arr = val
        .as_array()
        .ok_or_else(|| Error::codec("geojson", "rings/lines must be an array"))?;
    let mut rings = Vec::with_capacity(arr.len());
    for item in arr {
        rings.push(parse_json_coord_list(item)?);
    }
    Ok(rings)
}

// --- 2. GeoJSONSeq (RFC 8142 ND-GeoJSON) ---

fn parse_geojson_seq(bytes: &[u8]) -> Result<GeoDocument> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec("geojsonl", format!("invalid UTF-8 GeoJSONSeq: {e}")))?;
    let mut doc = GeoDocument {
        srid: Some(4326),
        ..GeoDocument::default()
    };
    for raw_line in text.lines() {
        let line = raw_line.trim_matches(|c: char| c.is_whitespace() || c == '\u{001e}');
        if line.is_empty() {
            continue;
        }
        let val: Value = serde_json::from_str(line)
            .map_err(|e| Error::codec("geojsonl", format!("invalid GeoJSONSeq record: {e}")))?;
        parse_geojson_value(&val, &mut doc.features)?;
        if doc.features.len() >= MAX_GEO_FEATURES {
            break;
        }
    }
    Ok(doc)
}

// --- 3. KML 2.2 ---

#[expect(clippy::too_many_lines, reason = "streaming XML parser for KML 2.2 Placemarks and MultiGeometry")]
fn parse_kml(bytes: &[u8]) -> Result<GeoDocument> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec("kml", format!("invalid UTF-8 KML: {e}")))?;
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);

    let mut doc = GeoDocument {
        srid: Some(4326),
        ..GeoDocument::default()
    };

    let mut stack: Vec<String> = Vec::new();
    let mut in_placemark = false;
    let mut pm_name: Option<String> = None;
    let mut pm_desc: Option<String> = None;
    let mut pm_time: Option<String> = None;
    let mut pm_props: BTreeMap<String, Value> = BTreeMap::new();
    let mut pm_geoms: Vec<Geometry> = Vec::new();
    let mut cur_data_key: Option<String> = None;
    let mut cur_poly_rings: Vec<Vec<Coord>> = Vec::new();
    let mut cur_gx_track: Vec<Coord> = Vec::new();
    let mut in_outer_boundary = false;
    let mut in_inner_boundary = false;
    let mut buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = local_xml_name(e.name().as_ref());
                buf.clear();
                if tag == "Placemark" {
                    in_placemark = true;
                    pm_name = None;
                    pm_desc = None;
                    pm_time = None;
                    pm_props.clear();
                    pm_geoms.clear();
                } else if tag == "Polygon" {
                    cur_poly_rings.clear();
                } else if tag == "Track" {
                    cur_gx_track.clear();
                } else if tag == "outerBoundaryIs" {
                    in_outer_boundary = true;
                } else if tag == "innerBoundaryIs" {
                    in_inner_boundary = true;
                } else if (tag == "Data" || tag == "SimpleData") && in_placemark {
                    cur_data_key = xml_attr(&e, "name");
                }
                stack.push(tag);
            }
            Ok(Event::Text(e)) => {
                if let Ok(t) = e.unescape() {
                    buf.push_str(&t);
                }
            }
            Ok(Event::CData(e)) => {
                if let Ok(t) = std::str::from_utf8(e.as_ref()) {
                    buf.push_str(t);
                }
            }
            Ok(Event::End(e)) => {
                let tag = local_xml_name(e.name().as_ref());
                let val_str = buf.trim().to_owned();
                if in_placemark {
                    match tag.as_str() {
                        "name" if stack.len() >= 2 && stack[stack.len() - 2] == "Placemark" => {
                            if !val_str.is_empty() {
                                pm_name = Some(val_str.clone());
                            }
                        }
                        "description" if stack.len() >= 2 && stack[stack.len() - 2] == "Placemark" => {
                            if !val_str.is_empty() {
                                pm_desc = Some(val_str.clone());
                            }
                        }
                        "when" => {
                            if !val_str.is_empty() && pm_time.is_none() {
                                pm_time = Some(val_str.clone());
                            }
                        }
                        "coord" => {
                            // Google Earth `<gx:Track><gx:coord>lon lat [alt]</gx:coord>`
                            let nums: Vec<f64> = val_str
                                .split_whitespace()
                                .filter_map(|t| t.parse::<f64>().ok())
                                .collect();
                            if nums.len() >= 2 && cur_gx_track.len() < MAX_GEO_VERTICES {
                                cur_gx_track.push(Coord::new(nums[0], nums[1], nums.get(2).copied()));
                            }
                        }
                        "Track" => {
                            if cur_gx_track.len() >= 2 {
                                pm_geoms.push(Geometry::LineString(std::mem::take(&mut cur_gx_track)));
                            } else if let Some(pt) = cur_gx_track.pop() {
                                pm_geoms.push(Geometry::Point(pt));
                            }
                        }
                        "value" | "SimpleData" => {
                            if let Some(k) = cur_data_key.take() {
                                pm_props.insert(k, Value::String(val_str.clone()));
                            }
                        }
                        "coordinates" => {
                            let coords = parse_kml_coords(&val_str);
                            let parent = stack
                                .len()
                                .checked_sub(2)
                                .and_then(|i| stack.get(i))
                                .map(String::as_str)
                                .unwrap_or_default();
                            match parent {
                                "Point" => {
                                    if let Some(&pt) = coords.first() {
                                        pm_geoms.push(Geometry::Point(pt));
                                    }
                                }
                                "LineString" if !coords.is_empty() => {
                                    pm_geoms.push(Geometry::LineString(coords));
                                }
                                "LinearRing" if !coords.is_empty() => {
                                    if in_outer_boundary {
                                        cur_poly_rings.insert(0, coords);
                                    } else if in_inner_boundary {
                                        cur_poly_rings.push(coords);
                                    } else {
                                        pm_geoms.push(Geometry::Polygon(vec![coords]));
                                    }
                                }
                                _ => {}
                            }
                        }
                        "outerBoundaryIs" => in_outer_boundary = false,
                        "innerBoundaryIs" => in_inner_boundary = false,
                        "Polygon" => {
                            if !cur_poly_rings.is_empty() {
                                pm_geoms.push(Geometry::Polygon(std::mem::take(&mut cur_poly_rings)));
                            }
                        }
                        "Placemark" => {
                            for geom in pm_geoms.drain(..) {
                                let mut props = pm_props.clone();
                                if let Some(n) = &pm_name {
                                    props.entry("name".to_owned()).or_insert_with(|| Value::String(n.clone()));
                                }
                                doc.features.push(GeoFeature {
                                    id: None,
                                    name: pm_name.clone(),
                                    description: pm_desc.clone(),
                                    timestamp: pm_time.clone(),
                                    properties: props,
                                    geometry: geom,
                                });
                            }
                            in_placemark = false;
                        }
                        _ => {}
                    }
                } else if tag == "name" && doc.name.is_none() && !val_str.is_empty() {
                    doc.name = Some(val_str.clone());
                } else if tag == "description" && doc.description.is_none() && !val_str.is_empty() {
                    doc.description = Some(val_str.clone());
                }
                buf.clear();
                stack.pop();
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(Error::codec("kml", format!("KML parse error: {err}"))),
            _ => {}
        }
    }
    Ok(doc)
}

fn parse_kml_coords(raw: &str) -> Vec<Coord> {
    let mut coords = Vec::new();
    for token in raw.split_whitespace() {
        let mut parts = token.split(',');
        let Some(lon_s) = parts.next() else { continue };
        let Some(lat_s) = parts.next() else { continue };
        let (Ok(lon), Ok(lat)) = (lon_s.trim().parse::<f64>(), lat_s.trim().parse::<f64>()) else {
            continue;
        };
        let ele = parts.next().and_then(|s| s.trim().parse::<f64>().ok());
        coords.push(Coord::new(lon, lat, ele));
        if coords.len() >= MAX_GEO_VERTICES {
            break;
        }
    }
    coords
}

// --- 4. KMZ (Compressed Google Earth ZIP) ---

fn parse_kmz(bytes: &[u8]) -> Result<GeoDocument> {
    let entries = read_zip_entries(bytes);
    let kml_entry = entries
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("doc.kml"))
        .or_else(|| {
            entries.iter().find(|(name, _)| {
                Path::new(name)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("kml"))
            })
        })
        .ok_or_else(|| Error::codec("kmz", "KMZ archive contains no .kml document"))?;
    parse_kml(&kml_entry.1)
}

// --- 5. GPX 1.1 ---

#[derive(Clone, Copy, PartialEq, Eq)]
enum GpxScope {
    Root,
    Metadata,
    Wpt,
    Trk,
    TrkSeg,
    TrkPt,
    Rte,
    RtePt,
}

#[expect(clippy::too_many_lines, reason = "streaming XML parser for GPX 1.1 waypoints, tracks, and routes")]
fn parse_gpx(bytes: &[u8]) -> Result<GeoDocument> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec("gpx", format!("invalid UTF-8 GPX: {e}")))?;
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);

    let mut doc = GeoDocument {
        srid: Some(4326),
        ..GeoDocument::default()
    };

    let mut scopes = vec![GpxScope::Root];
    let mut cur_pt: Option<Coord> = None;
    let mut cur_pt_name: Option<String> = None;
    let mut cur_pt_desc: Option<String> = None;
    let mut cur_pt_time: Option<String> = None;
    let mut cur_trk_name: Option<String> = None;
    let mut cur_trk_desc: Option<String> = None;
    let mut cur_trk_time: Option<String> = None;
    let mut cur_trk_segs: Vec<Vec<Coord>> = Vec::new();
    let mut cur_seg: Vec<Coord> = Vec::new();
    let mut cur_rte_name: Option<String> = None;
    let mut cur_rte_desc: Option<String> = None;
    let mut cur_rte_pts: Vec<Coord> = Vec::new();
    let mut buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = local_xml_name(e.name().as_ref());
                buf.clear();
                match tag.as_str() {
                    "metadata" => scopes.push(GpxScope::Metadata),
                    "wpt" => {
                        let lat = xml_attr(&e, "lat").and_then(|v| v.parse::<f64>().ok());
                        let lon = xml_attr(&e, "lon").and_then(|v| v.parse::<f64>().ok());
                        cur_pt = lat.zip(lon).map(|(la, lo)| Coord::new(lo, la, None));
                        cur_pt_name = None;
                        cur_pt_desc = None;
                        cur_pt_time = None;
                        scopes.push(GpxScope::Wpt);
                    }
                    "trk" => {
                        cur_trk_name = None;
                        cur_trk_desc = None;
                        cur_trk_time = None;
                        cur_trk_segs.clear();
                        scopes.push(GpxScope::Trk);
                    }
                    "trkseg" => {
                        cur_seg.clear();
                        scopes.push(GpxScope::TrkSeg);
                    }
                    "trkpt" => {
                        let lat = xml_attr(&e, "lat").and_then(|v| v.parse::<f64>().ok());
                        let lon = xml_attr(&e, "lon").and_then(|v| v.parse::<f64>().ok());
                        cur_pt = lat.zip(lon).map(|(la, lo)| Coord::new(lo, la, None));
                        scopes.push(GpxScope::TrkPt);
                    }
                    "rte" => {
                        cur_rte_name = None;
                        cur_rte_desc = None;
                        cur_rte_pts.clear();
                        scopes.push(GpxScope::Rte);
                    }
                    "rtept" => {
                        let lat = xml_attr(&e, "lat").and_then(|v| v.parse::<f64>().ok());
                        let lon = xml_attr(&e, "lon").and_then(|v| v.parse::<f64>().ok());
                        cur_pt = lat.zip(lon).map(|(la, lo)| Coord::new(lo, la, None));
                        scopes.push(GpxScope::RtePt);
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let tag = local_xml_name(e.name().as_ref());
                if let (Some(lat), Some(lon)) = (
                    xml_attr(&e, "lat").and_then(|v| v.parse::<f64>().ok()),
                    xml_attr(&e, "lon").and_then(|v| v.parse::<f64>().ok()),
                ) {
                    let pt = Coord::new(lon, lat, None);
                    match tag.as_str() {
                        "wpt" => doc.features.push(GeoFeature {
                            id: None,
                            name: None,
                            description: None,
                            timestamp: None,
                            properties: BTreeMap::from([("gpx_type".to_owned(), json!("wpt"))]),
                            geometry: Geometry::Point(pt),
                        }),
                        "trkpt" => cur_seg.push(pt),
                        "rtept" => cur_rte_pts.push(pt),
                        _ => {}
                    }
                }
            }
            Ok(Event::Text(e)) => {
                if let Ok(t) = e.unescape() {
                    buf.push_str(&t);
                }
            }
            Ok(Event::End(e)) => {
                let tag = local_xml_name(e.name().as_ref());
                let val_str = buf.trim().to_owned();
                let scope = scopes.last().copied().unwrap_or(GpxScope::Root);
                match tag.as_str() {
                    "name" if !val_str.is_empty() => match scope {
                        GpxScope::Metadata => doc.name = Some(val_str),
                        GpxScope::Wpt => cur_pt_name = Some(val_str),
                        GpxScope::Trk => cur_trk_name = Some(val_str),
                        GpxScope::Rte => cur_rte_name = Some(val_str),
                        _ => {}
                    },
                    "desc" if !val_str.is_empty() => match scope {
                        GpxScope::Metadata => doc.description = Some(val_str),
                        GpxScope::Wpt => cur_pt_desc = Some(val_str),
                        GpxScope::Trk => cur_trk_desc = Some(val_str),
                        GpxScope::Rte => cur_rte_desc = Some(val_str),
                        _ => {}
                    },
                    "ele" => {
                        if let Ok(z) = val_str.parse::<f64>()
                            && let Some(pt) = &mut cur_pt
                        {
                            pt.ele = Some(z);
                        }
                    }
                    "time" if !val_str.is_empty() => match scope {
                        GpxScope::Wpt => cur_pt_time = Some(val_str),
                        GpxScope::TrkPt | GpxScope::Trk if cur_trk_time.is_none() => {
                            cur_trk_time = Some(val_str);
                        }
                        _ => {}
                    },
                    "wpt" => {
                        if let Some(pt) = cur_pt.take() {
                            let mut props = BTreeMap::from([("gpx_type".to_owned(), json!("wpt"))]);
                            if let Some(n) = &cur_pt_name {
                                props.insert("name".to_owned(), Value::String(n.clone()));
                            }
                            doc.features.push(GeoFeature {
                                id: None,
                                name: cur_pt_name.take(),
                                description: cur_pt_desc.take(),
                                timestamp: cur_pt_time.take(),
                                properties: props,
                                geometry: Geometry::Point(pt),
                            });
                        }
                        scopes.pop();
                    }
                    "trkpt" => {
                        if let Some(pt) = cur_pt.take() {
                            cur_seg.push(pt);
                        }
                        scopes.pop();
                    }
                    "trkseg" => {
                        if !cur_seg.is_empty() {
                            cur_trk_segs.push(std::mem::take(&mut cur_seg));
                        }
                        scopes.pop();
                    }
                    "trk" => {
                        if !cur_trk_segs.is_empty() {
                            let geom = if cur_trk_segs.len() == 1 {
                                Geometry::LineString(cur_trk_segs.remove(0))
                            } else {
                                Geometry::MultiLineString(std::mem::take(&mut cur_trk_segs))
                            };
                            let mut props = BTreeMap::from([("gpx_type".to_owned(), json!("trk"))]);
                            if let Some(n) = &cur_trk_name {
                                props.insert("name".to_owned(), Value::String(n.clone()));
                            }
                            doc.features.push(GeoFeature {
                                id: None,
                                name: cur_trk_name.take(),
                                description: cur_trk_desc.take(),
                                timestamp: cur_trk_time.take(),
                                properties: props,
                                geometry: geom,
                            });
                        }
                        scopes.pop();
                    }
                    "rtept" => {
                        if let Some(pt) = cur_pt.take() {
                            cur_rte_pts.push(pt);
                        }
                        scopes.pop();
                    }
                    "rte" => {
                        if !cur_rte_pts.is_empty() {
                            let mut props = BTreeMap::from([("gpx_type".to_owned(), json!("rte"))]);
                            if let Some(n) = &cur_rte_name {
                                props.insert("name".to_owned(), Value::String(n.clone()));
                            }
                            doc.features.push(GeoFeature {
                                id: None,
                                name: cur_rte_name.take(),
                                description: cur_rte_desc.take(),
                                timestamp: None,
                                properties: props,
                                geometry: Geometry::LineString(std::mem::take(&mut cur_rte_pts)),
                            });
                        }
                        scopes.pop();
                    }
                    "metadata" => {
                        scopes.pop();
                    }
                    _ => {}
                }
                buf.clear();
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(Error::codec("gpx", format!("GPX parse error: {err}"))),
            _ => {}
        }
    }
    Ok(doc)
}

// --- 6. TopoJSON v1 ---

#[expect(clippy::too_many_lines, reason = "full TopoJSON v1 transform + delta arc decoder")]
fn parse_topojson(bytes: &[u8]) -> Result<GeoDocument> {
    let val: Value = serde_json::from_slice(bytes)
        .map_err(|e| Error::codec("topojson", format!("invalid TopoJSON: {e}")))?;
    if val.get("type").and_then(Value::as_str) != Some("Topology") {
        return Err(Error::codec("topojson", "expected `type: \"Topology\"`"));
    }

    let transform = val.get("transform").and_then(|t| {
        let scale = t.get("scale")?.as_array()?;
        let trans = t.get("translate")?.as_array()?;
        Some((
            [scale.first()?.as_f64()?, scale.get(1)?.as_f64()?],
            [trans.first()?.as_f64()?, trans.get(1)?.as_f64()?],
        ))
    });

    let mut decoded_arcs: Vec<Vec<Coord>> = Vec::new();
    if let Some(arcs) = val.get("arcs").and_then(Value::as_array) {
        for arc in arcs {
            let mut pts = Vec::new();
            let mut acc_x = 0.0f64;
            let mut acc_y = 0.0f64;
            if let Some(positions) = arc.as_array() {
                for pos in positions {
                    let Some(pair) = pos.as_array() else { continue };
                    let (Some(x), Some(y)) = (
                        pair.first().and_then(Value::as_f64),
                        pair.get(1).and_then(Value::as_f64),
                    ) else {
                        continue;
                    };
                    let ele = pair.get(2).and_then(Value::as_f64);
                    let coord = if let Some((scale, trans)) = transform {
                        acc_x += x;
                        acc_y += y;
                        Coord::new(acc_x * scale[0] + trans[0], acc_y * scale[1] + trans[1], ele)
                    } else {
                        Coord::new(x, y, ele)
                    };
                    pts.push(coord);
                }
            }
            decoded_arcs.push(pts);
        }
    }

    let decode_point_coord = |v: &Value| -> Option<Coord> {
        let pair = v.as_array()?;
        let x = pair.first()?.as_f64()?;
        let y = pair.get(1)?.as_f64()?;
        let ele = pair.get(2).and_then(Value::as_f64);
        Some(if let Some((scale, trans)) = transform {
            Coord::new(x * scale[0] + trans[0], y * scale[1] + trans[1], ele)
        } else {
            Coord::new(x, y, ele)
        })
    };

    let stitch_arc_ring = |indices: &[Value]| -> Vec<Coord> {
        let mut ring = Vec::new();
        for idx_v in indices {
            let Some(raw_idx) = idx_v.as_i64() else {
                continue;
            };
            let (arc_idx, rev) = if raw_idx < 0 {
                (usize::try_from(!raw_idx).unwrap_or(usize::MAX), true)
            } else {
                (usize::try_from(raw_idx).unwrap_or(usize::MAX), false)
            };
            let Some(arc) = decoded_arcs.get(arc_idx) else {
                continue;
            };
            let iter_pts: Vec<Coord> = if rev {
                arc.iter().rev().copied().collect()
            } else {
                arc.clone()
            };
            for (i, c) in iter_pts.into_iter().enumerate() {
                if i == 0 && !ring.is_empty() {
                    continue;
                }
                ring.push(c);
            }
        }
        ring
    };

    let mut doc = GeoDocument {
        srid: Some(4326),
        ..GeoDocument::default()
    };

    let visit_obj = |obj: &Value, layer_name: &str, out: &mut Vec<GeoFeature>| {
        let mut queue = vec![obj];
        while let Some(cur) = queue.pop() {
            let Some(gtype) = cur.get("type").and_then(Value::as_str) else {
                continue;
            };
            if gtype == "GeometryCollection" {
                if let Some(geoms) = cur.get("geometries").and_then(Value::as_array) {
                    for g in geoms.iter().rev() {
                        queue.push(g);
                    }
                }
                continue;
            }
            let mut props = BTreeMap::new();
            if let Some(pobj) = cur.get("properties").and_then(Value::as_object) {
                for (k, v) in pobj {
                    props.insert(k.clone(), v.clone());
                }
            }
            props
                .entry("_object".to_owned())
                .or_insert_with(|| Value::String(layer_name.to_owned()));

            let geom = match gtype {
                "Point" => cur
                    .get("coordinates")
                    .and_then(decode_point_coord)
                    .map(Geometry::Point),
                "MultiPoint" => cur.get("coordinates").and_then(Value::as_array).map(|arr| {
                    Geometry::MultiPoint(arr.iter().filter_map(decode_point_coord).collect())
                }),
                "LineString" => cur
                    .get("arcs")
                    .and_then(Value::as_array)
                    .map(|a| Geometry::LineString(stitch_arc_ring(a))),
                "MultiLineString" => cur.get("arcs").and_then(Value::as_array).map(|arr| {
                    Geometry::MultiLineString(
                        arr.iter()
                            .filter_map(Value::as_array)
                            .map(|a| stitch_arc_ring(a))
                            .collect(),
                    )
                }),
                "Polygon" => cur.get("arcs").and_then(Value::as_array).map(|arr| {
                    Geometry::Polygon(
                        arr.iter()
                            .filter_map(Value::as_array)
                            .map(|a| stitch_arc_ring(a))
                            .collect(),
                    )
                }),
                "MultiPolygon" => cur.get("arcs").and_then(Value::as_array).map(|polys| {
                    Geometry::MultiPolygon(
                        polys
                            .iter()
                            .filter_map(Value::as_array)
                            .map(|rings| {
                                rings
                                    .iter()
                                    .filter_map(Value::as_array)
                                    .map(|a| stitch_arc_ring(a))
                                    .collect()
                            })
                            .collect(),
                    )
                }),
                _ => None,
            };
            if let Some(geometry) = geom {
                let name = props
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let id = cur.get("id").map(value_to_string);
                out.push(GeoFeature {
                    id,
                    name,
                    description: None,
                    timestamp: None,
                    properties: props,
                    geometry,
                });
            }
        }
    };

    if let Some(objects) = val.get("objects").and_then(Value::as_object) {
        for (layer_name, obj) in objects {
            visit_obj(obj, layer_name, &mut doc.features);
        }
    }
    Ok(doc)
}

// --- 7. OGC WKT / EWKT ---

fn parse_wkt(bytes: &[u8]) -> Result<GeoDocument> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec("wkt", format!("invalid UTF-8 WKT: {e}")))?;
    let mut doc = GeoDocument {
        srid: Some(4326),
        ..GeoDocument::default()
    };
    for raw_line in text.lines() {
        let mut line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("--") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("SRID=").or_else(|| line.strip_prefix("srid="))
            && let Some((srid_str, geom_part)) = rest.split_once(';')
        {
            if let Ok(srid) = srid_str.trim().parse::<u32>() {
                doc.srid = Some(srid);
            }
            line = geom_part.trim();
        }
        let geoms = parse_wkt_geometry(line)?;
        for g in geoms {
            doc.features.push(GeoFeature {
                id: None,
                name: None,
                description: None,
                timestamp: None,
                properties: BTreeMap::new(),
                geometry: g,
            });
        }
    }
    if doc.features.is_empty() {
        return Err(Error::codec("wkt", "no valid WKT geometries found"));
    }
    Ok(doc)
}

fn parse_wkt_geometry(input: &str) -> Result<Vec<Geometry>> {
    let trimmed = input.trim();
    let upper = trimmed.to_ascii_uppercase();
    let Some(open_idx) = trimmed.find('(') else {
        if upper.ends_with("EMPTY") {
            return Ok(Vec::new());
        }
        return Err(Error::codec("wkt", format!("malformed WKT: `{trimmed}`")));
    };
    let head = upper[..open_idx].trim();
    let geom_kind = head.split_whitespace().next().unwrap_or_default();
    let body = trimmed[open_idx + 1..]
        .trim()
        .strip_suffix(')')
        .ok_or_else(|| Error::codec("wkt", "unclosed WKT parenthesis"))?
        .trim();

    match geom_kind {
        "POINT" => {
            let pts = parse_wkt_coord_seq(body)?;
            let pt = *pts
                .first()
                .ok_or_else(|| Error::codec("wkt", "empty POINT"))?;
            Ok(vec![Geometry::Point(pt)])
        }
        "MULTIPOINT" => {
            let cleaned = body.replace(['(', ')'], "");
            Ok(vec![Geometry::MultiPoint(parse_wkt_coord_seq(&cleaned)?)])
        }
        "LINESTRING" => Ok(vec![Geometry::LineString(parse_wkt_coord_seq(body)?)]),
        "MULTILINESTRING" => {
            let groups = split_paren_groups(body)?;
            let mut lines = Vec::with_capacity(groups.len());
            for g in groups {
                lines.push(parse_wkt_coord_seq(g)?);
            }
            Ok(vec![Geometry::MultiLineString(lines)])
        }
        "POLYGON" => {
            let groups = split_paren_groups(body)?;
            let mut rings = Vec::with_capacity(groups.len());
            for g in groups {
                rings.push(parse_wkt_coord_seq(g)?);
            }
            Ok(vec![Geometry::Polygon(rings)])
        }
        "MULTIPOLYGON" => {
            let poly_groups = split_paren_groups(body)?;
            let mut polys = Vec::with_capacity(poly_groups.len());
            for pg in poly_groups {
                let ring_groups = split_paren_groups(pg)?;
                let mut rings = Vec::with_capacity(ring_groups.len());
                for rg in ring_groups {
                    rings.push(parse_wkt_coord_seq(rg)?);
                }
                polys.push(rings);
            }
            Ok(vec![Geometry::MultiPolygon(polys)])
        }
        "GEOMETRYCOLLECTION" => {
            let parts = split_top_level_commas(body);
            let mut all = Vec::new();
            for part in parts {
                all.extend(parse_wkt_geometry(part)?);
            }
            Ok(all)
        }
        other => Err(Error::codec(
            "wkt",
            format!("unsupported WKT geometry type `{other}`"),
        )),
    }
}

fn parse_wkt_coord_seq(s: &str) -> Result<Vec<Coord>> {
    let mut coords = Vec::new();
    for pair in s.split(',') {
        let nums: Vec<f64> = pair
            .split_whitespace()
            .filter_map(|t| t.parse::<f64>().ok())
            .collect();
        if nums.len() >= 2 {
            coords.push(Coord::new(nums[0], nums[1], nums.get(2).copied()));
        }
    }
    if coords.is_empty() {
        return Err(Error::codec("wkt", "coordinate sequence is empty"));
    }
    Ok(coords)
}

fn split_paren_groups(s: &str) -> Result<Vec<&str>> {
    let mut groups = Vec::new();
    let mut depth = 0usize;
    let mut start = None;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => {
                if depth == 0 {
                    start = Some(idx + 1);
                }
                depth += 1;
            }
            ')' => {
                if depth == 0 {
                    return Err(Error::codec("wkt", "unmatched `)` in WKT"));
                }
                depth -= 1;
                if depth == 0
                    && let Some(st) = start.take()
                {
                    groups.push(s[st..idx].trim());
                }
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err(Error::codec("wkt", "unclosed `(` in WKT"));
    }
    Ok(groups)
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(s[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

// --- 8. Google Encoded Polyline (.polyline) ---

fn parse_polyline(bytes: &[u8]) -> Result<GeoDocument> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec("polyline", format!("invalid UTF-8 polyline: {e}")))?;
    let mut doc = GeoDocument {
        srid: Some(4326),
        ..GeoDocument::default()
    };
    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let coords = decode_encoded_polyline(trimmed)?;
        let geom = if coords.len() == 1 {
            Geometry::Point(coords[0])
        } else {
            Geometry::LineString(coords)
        };
        doc.features.push(GeoFeature {
            id: None,
            name: Some(format!("Route {}", idx + 1)),
            description: None,
            timestamp: None,
            properties: BTreeMap::new(),
            geometry: geom,
        });
    }
    if doc.features.is_empty() {
        return Err(Error::codec("polyline", "no encoded polyline coordinates found"));
    }
    Ok(doc)
}

fn decode_encoded_polyline(encoded: &str) -> Result<Vec<Coord>> {
    let raw = encoded.as_bytes();
    let mut idx = 0usize;
    let mut lat = 0i64;
    let mut lon = 0i64;
    let mut coords = Vec::new();

    while idx < raw.len() {
        let dlat = decode_polyline_varint(raw, &mut idx)?;
        let dlon = decode_polyline_varint(raw, &mut idx)?;
        lat = lat.saturating_add(dlat);
        lon = lon.saturating_add(dlon);
        coords.push(Coord::new((lon as f64) / 1e5, (lat as f64) / 1e5, None));
        if coords.len() >= MAX_GEO_VERTICES {
            break;
        }
    }
    if coords.is_empty() {
        return Err(Error::codec("polyline", "empty encoded polyline"));
    }
    Ok(coords)
}

fn decode_polyline_varint(raw: &[u8], idx: &mut usize) -> Result<i64> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        let byte = *raw
            .get(*idx)
            .ok_or_else(|| Error::codec("polyline", "truncated encoded polyline varint"))?;
        *idx += 1;
        if byte < 63 {
            return Err(Error::codec("polyline", "invalid encoded polyline character"));
        }
        let chunk = u64::from(byte - 63);
        if shift < 60 {
            result |= (chunk & 0x1F) << shift;
        }
        shift += 5;
        if (chunk & 0x20) == 0 {
            break;
        }
        if shift > 64 {
            return Err(Error::codec("polyline", "overflow in encoded polyline varint"));
        }
    }
    let signed = if (result & 1) != 0 {
        !((result >> 1) as i64)
    } else {
        (result >> 1) as i64
    };
    Ok(signed)
}

fn encode_polyline_varint(delta: i64, out: &mut String) {
    let shifted = if delta < 0 {
        !((delta << 1) as u64)
    } else {
        (delta << 1) as u64
    };
    let mut v = shifted;
    while v >= 0x20 {
        let ch = (((v & 0x1F) | 0x20) + 63) as u8 as char;
        out.push(ch);
        v >>= 5;
    }
    out.push(((v + 63) as u8) as char);
}

fn encode_single_polyline(coords: &[Coord]) -> String {
    let mut out = String::new();
    let mut prev_lat = 0i64;
    let mut prev_lon = 0i64;
    for &c in coords {
        let lat = (c.lat.clamp(-90.0, 90.0) * 1e5).round() as i64;
        let lon = (c.lon.clamp(-180.0, 180.0) * 1e5).round() as i64;
        encode_polyline_varint(lat - prev_lat, &mut out);
        encode_polyline_varint(lon - prev_lon, &mut out);
        prev_lat = lat;
        prev_lon = lon;
    }
    out
}

// --- 9. ESRI Binary Shapefile (.shp) ---

#[expect(clippy::too_many_lines, reason = "ESRI Shapefile binary header + Point/PolyLine/Polygon/MultiPoint record decoder")]
fn parse_shp(bytes: &[u8]) -> Result<GeoDocument> {
    if bytes.len() < 100 {
        return Err(Error::codec("shp", "Shapefile shorter than 100-byte header"));
    }
    let magic = i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if magic != 9994 {
        return Err(Error::codec("shp", format!("invalid Shapefile magic {magic} (expected 9994)")));
    }
    let version = i32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]);
    if version != 1000 {
        return Err(Error::codec("shp", format!("unsupported Shapefile version {version}")));
    }

    let mut doc = GeoDocument {
        srid: Some(4326),
        ..GeoDocument::default()
    };

    let mut pos = 100usize;
    let mut rec_idx = 0usize;
    while pos + 8 <= bytes.len() && doc.features.len() < MAX_GEO_FEATURES {
        let rec_num = i32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]);
        let content_words =
            i32::from_be_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]);
        pos += 8;
        if content_words < 2 {
            break;
        }
        let content_len = usize::try_from(content_words).unwrap_or(0).saturating_mul(2);
        if pos + content_len > bytes.len() {
            break;
        }
        let rec = &bytes[pos..pos + content_len];
        pos += content_len;
        rec_idx += 1;

        let shape_type = i32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]);
        let geom = match shape_type {
            1 | 11 | 21 => {
                // Point / PointZ / PointM
                if rec.len() < 20 {
                    None
                } else {
                    let x = read_f64_le(rec, 4);
                    let y = read_f64_le(rec, 12);
                    let z = (shape_type == 11 && rec.len() >= 28).then(|| read_f64_le(rec, 20));
                    Some(Geometry::Point(Coord::new(x, y, z)))
                }
            }
            8 | 18 | 28 => {
                // MultiPoint / MultiPointZ / MultiPointM
                if rec.len() < 40 {
                    None
                } else {
                    let num_pts = usize::try_from(read_i32_le(rec, 36)).unwrap_or(0);
                    let pts_end = 40usize.saturating_add(num_pts.saturating_mul(16));
                    if pts_end > rec.len() {
                        None
                    } else {
                        let z_start = pts_end + 16;
                        let has_z = shape_type == 18 && z_start + num_pts * 8 <= rec.len();
                        let mut pts = Vec::with_capacity(num_pts.min(MAX_GEO_VERTICES));
                        for i in 0..num_pts.min(MAX_GEO_VERTICES) {
                            let x = read_f64_le(rec, 40 + i * 16);
                            let y = read_f64_le(rec, 48 + i * 16);
                            let z = has_z.then(|| read_f64_le(rec, z_start + i * 8));
                            pts.push(Coord::new(x, y, z));
                        }
                        Some(Geometry::MultiPoint(pts))
                    }
                }
            }
            3 | 5 | 13 | 15 | 23 | 25 => {
                // PolyLine / Polygon (+ Z / M)
                if rec.len() < 44 {
                    None
                } else {
                    let is_poly = matches!(shape_type, 5 | 15 | 25);
                    let has_z_type = matches!(shape_type, 13 | 15);
                    let num_parts = usize::try_from(read_i32_le(rec, 36)).unwrap_or(0);
                    let num_pts = usize::try_from(read_i32_le(rec, 40)).unwrap_or(0);
                    let parts_end = 44usize.saturating_add(num_parts.saturating_mul(4));
                    let pts_end = parts_end.saturating_add(num_pts.saturating_mul(16));
                    if pts_end > rec.len() || num_parts == 0 || num_pts == 0 {
                        None
                    } else {
                        let mut part_starts = Vec::with_capacity(num_parts);
                        for i in 0..num_parts {
                            part_starts.push(usize::try_from(read_i32_le(rec, 44 + i * 4)).unwrap_or(0));
                        }
                        let z_start = pts_end + 16;
                        let has_z = has_z_type && z_start + num_pts * 8 <= rec.len();
                        let mut all_pts = Vec::with_capacity(num_pts.min(MAX_GEO_VERTICES));
                        for i in 0..num_pts.min(MAX_GEO_VERTICES) {
                            let x = read_f64_le(rec, parts_end + i * 16);
                            let y = read_f64_le(rec, parts_end + i * 16 + 8);
                            let z = has_z.then(|| read_f64_le(rec, z_start + i * 8));
                            all_pts.push(Coord::new(x, y, z));
                        }
                        let mut parts: Vec<Vec<Coord>> = Vec::with_capacity(num_parts);
                        for i in 0..num_parts {
                            let st = part_starts[i].min(all_pts.len());
                            let en = part_starts
                                .get(i + 1)
                                .copied()
                                .unwrap_or(all_pts.len())
                                .min(all_pts.len());
                            if st < en {
                                parts.push(all_pts[st..en].to_vec());
                            }
                        }
                        if parts.is_empty() {
                            None
                        } else if is_poly {
                            // ESRI Shapefile polygons: CW rings (area < 0) are exteriors, CCW rings (area > 0) are holes.
                            // Group multiple exteriors into MultiPolygon and normalize every ring to RFC 7946 (CCW exterior, CW hole).
                            let mut polys: Vec<Vec<Vec<Coord>>> = Vec::new();
                            for mut ring in parts {
                                let area = signed_ring_area_deg2(&ring);
                                if area <= 0.0 || polys.is_empty() {
                                    // Exterior ring: reverse CW -> CCW for RFC 7946
                                    if area < 0.0 {
                                        ring.reverse();
                                    }
                                    polys.push(vec![ring]);
                                } else {
                                    // Hole ring: reverse CCW -> CW for RFC 7946
                                    ring.reverse();
                                    if let Some(last) = polys.last_mut() {
                                        last.push(ring);
                                    }
                                }
                            }
                            if polys.len() == 1 {
                                Some(Geometry::Polygon(polys.remove(0)))
                            } else {
                                Some(Geometry::MultiPolygon(polys))
                            }
                        } else if parts.len() == 1 {
                            Some(Geometry::LineString(parts.remove(0)))
                        } else {
                            Some(Geometry::MultiLineString(parts))
                        }
                    }
                }
            }
            _ => None,
        };

        if let Some(geometry) = geom {
            doc.features.push(GeoFeature {
                id: Some(rec_num.to_string()),
                name: Some(format!("Shape #{rec_idx}")),
                description: None,
                timestamp: None,
                properties: BTreeMap::from([("record".to_owned(), json!(rec_num))]),
                geometry,
            });
        }
    }

    Ok(doc)
}

fn read_i32_le(buf: &[u8], off: usize) -> i32 {
    i32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn read_f64_le(buf: &[u8], off: usize) -> f64 {
    f64::from_le_bytes([
        buf[off],
        buf[off + 1],
        buf[off + 2],
        buf[off + 3],
        buf[off + 4],
        buf[off + 5],
        buf[off + 6],
        buf[off + 7],
    ])
}

// --- Tabular CSV -> GeoDocument Bridge ---

fn parse_geo_csv(csv_text: &str) -> Result<GeoDocument> {
    let mut rows = parse_simple_csv_rows(csv_text);
    if rows.is_empty() {
        return Err(Error::codec("geo", "empty tabular input"));
    }
    let headers: Vec<String> = rows.remove(0);
    let find_col = |candidates: &[&str]| -> Option<usize> {
        headers.iter().position(|h| {
            let hl = h.trim().to_ascii_lowercase();
            candidates.iter().any(|&c| hl == c)
        })
    };
    let wkt_col = find_col(&["wkt", "geometry", "geom"]);
    let lat_col = find_col(&["lat", "latitude", "y", "gps_lat"]);
    let lon_col = find_col(&["lon", "lng", "long", "longitude", "x", "gps_lon"]);
    let ele_col = find_col(&["ele", "elevation", "elevation_m", "alt", "altitude", "z"]);
    let name_col = find_col(&["name", "title", "label", "id"]);

    if wkt_col.is_none() && (lat_col.is_none() || lon_col.is_none()) {
        return Err(Error::codec(
            "geo",
            "tabular dataset needs `lat` + `lon` (or `wkt`) columns to convert to geospatial",
        ));
    }

    let mut doc = GeoDocument {
        srid: Some(4326),
        ..GeoDocument::default()
    };

    for row in rows.into_iter().take(MAX_GEO_FEATURES) {
        let mut props = BTreeMap::new();
        for (i, h) in headers.iter().enumerate() {
            if let Some(cell) = row.get(i)
                && !cell.is_empty()
            {
                props.insert(h.clone(), Value::String(cell.clone()));
            }
        }
        let name = name_col
            .and_then(|i| row.get(i))
            .filter(|s| !s.is_empty())
            .cloned();

        let geom = if let Some(wc) = wkt_col
            && let Some(raw_wkt) = row.get(wc).filter(|s| !s.trim().is_empty())
            && let Ok(mut gs) = parse_wkt_geometry(raw_wkt)
            && !gs.is_empty()
        {
            Some(gs.remove(0))
        } else if let (Some(lac), Some(loc)) = (lat_col, lon_col)
            && let (Some(lat), Some(lon)) = (
                row.get(lac).and_then(|s| s.trim().parse::<f64>().ok()),
                row.get(loc).and_then(|s| s.trim().parse::<f64>().ok()),
            )
        {
            let ele = ele_col.and_then(|ec| row.get(ec).and_then(|s| s.trim().parse::<f64>().ok()));
            Some(Geometry::Point(Coord::new(lon, lat, ele)))
        } else {
            None
        };

        if let Some(geometry) = geom {
            doc.features.push(GeoFeature {
                id: None,
                name,
                description: None,
                timestamp: None,
                properties: props,
                geometry,
            });
        }
    }

    Ok(doc)
}

fn parse_simple_csv_rows(input: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut cur_row = Vec::new();
    let mut cur_cell = String::new();
    let mut in_quotes = false;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if in_quotes {
            if ch == '"' {
                if chars.get(i + 1) == Some(&'"') {
                    cur_cell.push('"');
                    i += 2;
                    continue;
                }
                in_quotes = false;
            } else {
                cur_cell.push(ch);
            }
        } else {
            match ch {
                '"' => in_quotes = true,
                ',' => {
                    cur_row.push(std::mem::take(&mut cur_cell));
                }
                '\r' => {}
                '\n' => {
                    cur_row.push(std::mem::take(&mut cur_cell));
                    if cur_row.iter().any(|c| !c.is_empty()) {
                        rows.push(std::mem::take(&mut cur_row));
                    } else {
                        cur_row.clear();
                    }
                }
                other => cur_cell.push(other),
            }
        }
        i += 1;
    }
    if !cur_cell.is_empty() || !cur_row.is_empty() {
        cur_row.push(cur_cell);
        rows.push(cur_row);
    }
    rows
}

// ============================================================================
// Encoding Dispatch
// ============================================================================

fn encode_target(doc: &GeoDocument, target: Format, quality: Option<u8>) -> Result<Vec<u8>> {
    match target {
        Format::Geojson => Ok(encode_geojson(doc).into_bytes()),
        Format::GeojsonSeq => Ok(encode_geojson_seq(doc).into_bytes()),
        Format::Kml => Ok(encode_kml(doc).into_bytes()),
        Format::Kmz => {
            let kml = encode_kml(doc);
            Ok(encode_deflated_zip(&[("doc.kml".to_owned(), kml.as_bytes())]))
        }
        Format::Gpx => Ok(encode_gpx(doc).into_bytes()),
        Format::Topojson => Ok(encode_topojson(doc).into_bytes()),
        Format::Wkt => Ok(encode_wkt(doc).into_bytes()),
        Format::Polyline => Ok(encode_polyline(doc).into_bytes()),
        Format::Shp => Ok(encode_shp(doc)),
        Format::Svg => Ok(render_map_svg(doc, 960, 600).into_bytes()),
        Format::Png => render_map_png(doc, 960, 600),
        Format::Webp | Format::Jpeg => {
            let png = render_map_png(doc, 960, 600)?;
            let (out, _) = raster::process(&png, Format::Png, target, &[], quality)?;
            Ok(out)
        }
        Format::Html => Ok(encode_interactive_html(doc).into_bytes()),
        Format::Markdown | Format::Pdf => {
            let md = encode_markdown_report(doc);
            if target == Format::Markdown {
                Ok(md.into_bytes())
            } else {
                let (pdf, _) = document::process(Format::Markdown, md.as_bytes(), Format::Pdf, &[], quality)?;
                Ok(pdf)
            }
        }
        Format::Csv
        | Format::Tsv
        | Format::Xlsx
        | Format::JsonData
        | Format::Jsonl
        | Format::Yaml
        | Format::Toml
        | Format::XmlData
        | Format::Sql => {
            let csv = encode_features_csv(doc);
            if target == Format::Csv {
                Ok(csv.into_bytes())
            } else {
                let (out, _) = data::process(Format::Csv, csv.as_bytes(), target, &[], quality)?;
                Ok(out)
            }
        }
        Format::Ascii => Ok(encode_ascii_summary(doc).into_bytes()),
        Format::Plist => {
            let mut info = AssetInspection::new(Format::Geojson, 0);
            info.geo = Some(doc.inspect_info());
            Ok(formats_ext::encode_plist(&info).into_bytes())
        }
        Format::DataUri => {
            let gj = encode_geojson(doc);
            Ok(formats_ext::encode_data_uri(Format::Geojson, gj.as_bytes()).into_bytes())
        }
        other => Err(Error::codec(
            other.extension(),
            format!("geospatial engine cannot export to {other}"),
        )),
    }
}

fn coord_to_json(c: Coord) -> Value {
    if let Some(ele) = c.ele {
        json!([c.lon, c.lat, ele])
    } else {
        json!([c.lon, c.lat])
    }
}

fn geometry_to_json(g: &Geometry) -> Value {
    match g {
        Geometry::Point(c) => json!({ "type": "Point", "coordinates": coord_to_json(*c) }),
        Geometry::MultiPoint(pts) => json!({
            "type": "MultiPoint",
            "coordinates": pts.iter().copied().map(coord_to_json).collect::<Vec<_>>(),
        }),
        Geometry::LineString(pts) => json!({
            "type": "LineString",
            "coordinates": pts.iter().copied().map(coord_to_json).collect::<Vec<_>>(),
        }),
        Geometry::MultiLineString(lines) => json!({
            "type": "MultiLineString",
            "coordinates": lines
                .iter()
                .map(|l| l.iter().copied().map(coord_to_json).collect::<Vec<_>>())
                .collect::<Vec<_>>(),
        }),
        Geometry::Polygon(rings) => json!({
            "type": "Polygon",
            "coordinates": rings
                .iter()
                .map(|r| r.iter().copied().map(coord_to_json).collect::<Vec<_>>())
                .collect::<Vec<_>>(),
        }),
        Geometry::MultiPolygon(polys) => json!({
            "type": "MultiPolygon",
            "coordinates": polys
                .iter()
                .map(|p| {
                    p.iter()
                        .map(|r| r.iter().copied().map(coord_to_json).collect::<Vec<_>>())
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>(),
        }),
    }
}

fn feature_to_json(feat: &GeoFeature) -> Value {
    let mut props = Map::new();
    for (k, v) in &feat.properties {
        props.insert(k.clone(), v.clone());
    }
    if let Some(n) = &feat.name {
        props
            .entry("name".to_owned())
            .or_insert_with(|| Value::String(n.clone()));
    }
    if let Some(d) = &feat.description {
        props
            .entry("description".to_owned())
            .or_insert_with(|| Value::String(d.clone()));
    }
    if let Some(t) = &feat.timestamp {
        props
            .entry("timestamp".to_owned())
            .or_insert_with(|| Value::String(t.clone()));
    }
    let mut obj = Map::new();
    obj.insert("type".to_owned(), json!("Feature"));
    if let Some(id) = &feat.id {
        obj.insert("id".to_owned(), Value::String(id.clone()));
    }
    obj.insert("properties".to_owned(), Value::Object(props));
    obj.insert("geometry".to_owned(), geometry_to_json(&feat.geometry));
    Value::Object(obj)
}

fn encode_geojson(doc: &GeoDocument) -> String {
    let mut root = Map::new();
    root.insert("type".to_owned(), json!("FeatureCollection"));
    if let Some(name) = &doc.name {
        root.insert("name".to_owned(), Value::String(name.clone()));
    }
    if let Some(bbox) = doc.bbox() {
        root.insert(
            "bbox".to_owned(),
            json!([round6(bbox[0]), round6(bbox[1]), round6(bbox[2]), round6(bbox[3])]),
        );
    }
    let features: Vec<Value> = doc.features.iter().map(feature_to_json).collect();
    root.insert("features".to_owned(), Value::Array(features));
    serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_else(|_| "{}".to_owned()) + "\n"
}

fn encode_geojson_seq(doc: &GeoDocument) -> String {
    let mut out = String::new();
    for feat in &doc.features {
        if let Ok(line) = serde_json::to_string(&feature_to_json(feat)) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

fn encode_kml(doc: &GeoDocument) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<kml xmlns=\"http://www.opengis.net/kml/2.2\">\n<Document>\n",
    );
    if let Some(name) = &doc.name {
        let _ = writeln!(out, "  <name>{}</name>", xml_escape(name));
    }
    if let Some(desc) = &doc.description {
        let _ = writeln!(out, "  <description>{}</description>", xml_escape(desc));
    }
    out.push_str(
        "  <Style id=\"export2-style\">\n    <LineStyle><color>fff8bd38</color><width>3</width></LineStyle>\n    <PolyStyle><color>44f8bd38</color></PolyStyle>\n  </Style>\n",
    );
    for (idx, feat) in doc.features.iter().enumerate() {
        out.push_str("  <Placemark>\n");
        let name = feat
            .name
            .clone()
            .unwrap_or_else(|| format!("{} {}", feat.geometry.type_name(), idx + 1));
        let _ = writeln!(out, "    <name>{}</name>", xml_escape(&name));
        if let Some(desc) = &feat.description {
            let _ = writeln!(out, "    <description>{}</description>", xml_escape(desc));
        }
        if let Some(ts) = &feat.timestamp {
            let _ = writeln!(out, "    <TimeStamp><when>{}</when></TimeStamp>", xml_escape(ts));
        }
        out.push_str("    <styleUrl>#export2-style</styleUrl>\n");
        if !feat.properties.is_empty() {
            out.push_str("    <ExtendedData>\n");
            for (k, v) in &feat.properties {
                if k == "name" || k == "description" {
                    continue;
                }
                let _ = writeln!(
                    out,
                    "      <Data name=\"{}\"><value>{}</value></Data>",
                    xml_escape(k),
                    xml_escape(&value_to_string(v))
                );
            }
            out.push_str("    </ExtendedData>\n");
        }
        write_kml_geometry(&mut out, &feat.geometry);
        out.push_str("  </Placemark>\n");
    }
    out.push_str("</Document>\n</kml>\n");
    out
}

fn write_kml_coords(out: &mut String, coords: &[Coord]) {
    out.push_str("<coordinates>");
    for (i, c) in coords.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        if let Some(ele) = c.ele {
            let _ = write!(out, "{},{},{}", c.lon, c.lat, ele);
        } else {
            let _ = write!(out, "{},{}", c.lon, c.lat);
        }
    }
    out.push_str("</coordinates>");
}

fn write_kml_geometry(out: &mut String, geom: &Geometry) {
    match geom {
        Geometry::Point(c) => {
            out.push_str("    <Point>");
            write_kml_coords(out, &[*c]);
            out.push_str("</Point>\n");
        }
        Geometry::MultiPoint(pts) => {
            out.push_str("    <MultiGeometry>\n");
            for &c in pts {
                out.push_str("      <Point>");
                write_kml_coords(out, &[c]);
                out.push_str("</Point>\n");
            }
            out.push_str("    </MultiGeometry>\n");
        }
        Geometry::LineString(pts) => {
            out.push_str("    <LineString><tessellate>1</tessellate>");
            write_kml_coords(out, pts);
            out.push_str("</LineString>\n");
        }
        Geometry::MultiLineString(lines) => {
            out.push_str("    <MultiGeometry>\n");
            for line in lines {
                out.push_str("      <LineString><tessellate>1</tessellate>");
                write_kml_coords(out, line);
                out.push_str("</LineString>\n");
            }
            out.push_str("    </MultiGeometry>\n");
        }
        Geometry::Polygon(rings) => {
            write_kml_polygon(out, rings, "    ");
        }
        Geometry::MultiPolygon(polys) => {
            out.push_str("    <MultiGeometry>\n");
            for rings in polys {
                write_kml_polygon(out, rings, "      ");
            }
            out.push_str("    </MultiGeometry>\n");
        }
    }
}

fn write_kml_polygon(out: &mut String, rings: &[Vec<Coord>], indent: &str) {
    let _ = writeln!(out, "{indent}<Polygon>");
    for (i, ring) in rings.iter().enumerate() {
        let tag = if i == 0 {
            "outerBoundaryIs"
        } else {
            "innerBoundaryIs"
        };
        let _ = write!(out, "{indent}  <{tag}><LinearRing>");
        write_kml_coords(out, ring);
        let _ = writeln!(out, "</LinearRing></{tag}>");
    }
    let _ = writeln!(out, "{indent}</Polygon>");
}

fn encode_gpx(doc: &GeoDocument) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gpx version=\"1.1\" creator=\"Export2\" xmlns=\"http://www.topografix.com/GPX/1/1\">\n",
    );
    if doc.name.is_some() || doc.description.is_some() {
        out.push_str("  <metadata>\n");
        if let Some(n) = &doc.name {
            let _ = writeln!(out, "    <name>{}</name>", xml_escape(n));
        }
        if let Some(d) = &doc.description {
            let _ = writeln!(out, "    <desc>{}</desc>", xml_escape(d));
        }
        out.push_str("  </metadata>\n");
    }
    for (idx, feat) in doc.features.iter().enumerate() {
        let label = feat
            .name
            .clone()
            .unwrap_or_else(|| format!("Feature {}", idx + 1));
        match &feat.geometry {
            Geometry::Point(c) => write_gpx_wpt(&mut out, *c, &label, feat.description.as_deref(), feat.timestamp.as_deref()),
            Geometry::MultiPoint(pts) => {
                for (i, &c) in pts.iter().enumerate() {
                    write_gpx_wpt(
                        &mut out,
                        c,
                        &format!("{label} #{}", i + 1),
                        feat.description.as_deref(),
                        feat.timestamp.as_deref(),
                    );
                }
            }
            Geometry::LineString(pts) => {
                write_gpx_trk(&mut out, std::slice::from_ref(pts), &label, feat.description.as_deref(), feat.timestamp.as_deref());
            }
            Geometry::MultiLineString(lines) | Geometry::Polygon(lines) => {
                write_gpx_trk(&mut out, lines, &label, feat.description.as_deref(), feat.timestamp.as_deref());
            }
            Geometry::MultiPolygon(polys) => {
                let all_rings: Vec<Vec<Coord>> = polys.iter().flatten().cloned().collect();
                write_gpx_trk(&mut out, &all_rings, &label, feat.description.as_deref(), feat.timestamp.as_deref());
            }
        }
    }
    out.push_str("</gpx>\n");
    out
}

fn write_gpx_wpt(
    out: &mut String,
    c: Coord,
    name: &str,
    desc: Option<&str>,
    ts: Option<&str>,
) {
    let _ = writeln!(out, "  <wpt lat=\"{}\" lon=\"{}\">", c.lat, c.lon);
    if let Some(ele) = c.ele {
        let _ = writeln!(out, "    <ele>{ele}</ele>");
    }
    if let Some(t) = ts {
        let _ = writeln!(out, "    <time>{}</time>", xml_escape(t));
    }
    let _ = writeln!(out, "    <name>{}</name>", xml_escape(name));
    if let Some(d) = desc {
        let _ = writeln!(out, "    <desc>{}</desc>", xml_escape(d));
    }
    out.push_str("  </wpt>\n");
}

fn write_gpx_trk(
    out: &mut String,
    segs: &[Vec<Coord>],
    name: &str,
    desc: Option<&str>,
    ts: Option<&str>,
) {
    out.push_str("  <trk>\n");
    let _ = writeln!(out, "    <name>{}</name>", xml_escape(name));
    if let Some(d) = desc {
        let _ = writeln!(out, "    <desc>{}</desc>", xml_escape(d));
    }
    for seg in segs {
        out.push_str("    <trkseg>\n");
        for &c in seg {
            if c.ele.is_none() && ts.is_none() {
                let _ = writeln!(out, "      <trkpt lat=\"{}\" lon=\"{}\" />", c.lat, c.lon);
            } else {
                let _ = writeln!(out, "      <trkpt lat=\"{}\" lon=\"{}\">", c.lat, c.lon);
                if let Some(ele) = c.ele {
                    let _ = writeln!(out, "        <ele>{ele}</ele>");
                }
                if let Some(t) = ts {
                    let _ = writeln!(out, "        <time>{}</time>", xml_escape(t));
                }
                out.push_str("      </trkpt>\n");
            }
        }
        out.push_str("    </trkseg>\n");
    }
    out.push_str("  </trk>\n");
}

#[expect(clippy::too_many_lines, reason = "quantized delta-encoded TopoJSON v1 encoder")]
fn encode_topojson(doc: &GeoDocument) -> String {
    let [min_x, min_y, max_x, max_y] = doc.bbox().unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let q = 100_000.0f64;
    let span_x = (max_x - min_x).max(1e-6);
    let span_y = (max_y - min_y).max(1e-6);
    let scale_x = span_x / q;
    let scale_y = span_y / q;

    let quantize = |c: Coord| -> [i64; 2] {
        [
            ((c.lon - min_x) / scale_x).round() as i64,
            ((c.lat - min_y) / scale_y).round() as i64,
        ]
    };

    let mut arcs: Vec<Vec<[i64; 2]>> = Vec::new();
    let mut arc_lookup: BTreeMap<Vec<[i64; 2]>, usize> = BTreeMap::new();

    let mut intern_arc = |pts: &[Coord]| -> i64 {
        let qpts: Vec<[i64; 2]> = pts.iter().copied().map(quantize).collect();
        if let Some(&idx) = arc_lookup.get(&qpts) {
            return idx as i64;
        }
        let rev: Vec<[i64; 2]> = qpts.iter().rev().copied().collect();
        if let Some(&idx) = arc_lookup.get(&rev) {
            return !(idx as i64);
        }
        let mut delta_arc = Vec::with_capacity(qpts.len());
        let mut prev = [0i64, 0i64];
        for (i, &p) in qpts.iter().enumerate() {
            if i == 0 {
                delta_arc.push(p);
            } else {
                delta_arc.push([p[0] - prev[0], p[1] - prev[1]]);
            }
            prev = p;
        }
        let idx = arcs.len();
        arcs.push(delta_arc);
        arc_lookup.insert(qpts, idx);
        idx as i64
    };

    let mut geometries = Vec::with_capacity(doc.features.len());
    for feat in &doc.features {
        let mut props = Map::new();
        for (k, v) in &feat.properties {
            props.insert(k.clone(), v.clone());
        }
        if let Some(n) = &feat.name {
            props
                .entry("name".to_owned())
                .or_insert_with(|| Value::String(n.clone()));
        }
        let mut obj = Map::new();
        if let Some(id) = &feat.id {
            obj.insert("id".to_owned(), Value::String(id.clone()));
        }
        obj.insert("properties".to_owned(), Value::Object(props));
        match &feat.geometry {
            Geometry::Point(c) => {
                obj.insert("type".to_owned(), json!("Point"));
                obj.insert("coordinates".to_owned(), json!(quantize(*c)));
            }
            Geometry::MultiPoint(pts) => {
                obj.insert("type".to_owned(), json!("MultiPoint"));
                let qpts: Vec<[i64; 2]> = pts.iter().copied().map(quantize).collect();
                obj.insert("coordinates".to_owned(), json!(qpts));
            }
            Geometry::LineString(pts) => {
                obj.insert("type".to_owned(), json!("LineString"));
                obj.insert("arcs".to_owned(), json!([intern_arc(pts)]));
            }
            Geometry::MultiLineString(lines) => {
                obj.insert("type".to_owned(), json!("MultiLineString"));
                let a: Vec<Vec<i64>> = lines.iter().map(|l| vec![intern_arc(l)]).collect();
                obj.insert("arcs".to_owned(), json!(a));
            }
            Geometry::Polygon(rings) => {
                obj.insert("type".to_owned(), json!("Polygon"));
                let a: Vec<Vec<i64>> = rings.iter().map(|r| vec![intern_arc(r)]).collect();
                obj.insert("arcs".to_owned(), json!(a));
            }
            Geometry::MultiPolygon(polys) => {
                obj.insert("type".to_owned(), json!("MultiPolygon"));
                let a: Vec<Vec<Vec<i64>>> = polys
                    .iter()
                    .map(|p| p.iter().map(|r| vec![intern_arc(r)]).collect())
                    .collect();
                obj.insert("arcs".to_owned(), json!(a));
            }
        }
        geometries.push(Value::Object(obj));
    }

    let topo = json!({
        "type": "Topology",
        "bbox": [round6(min_x), round6(min_y), round6(max_x), round6(max_y)],
        "transform": {
            "scale": [scale_x, scale_y],
            "translate": [min_x, min_y]
        },
        "objects": {
            "features": {
                "type": "GeometryCollection",
                "geometries": geometries
            }
        },
        "arcs": arcs
    });
    serde_json::to_string_pretty(&topo).unwrap_or_else(|_| "{}".to_owned()) + "\n"
}

fn encode_wkt(doc: &GeoDocument) -> String {
    let mut out = String::new();
    for feat in &doc.features {
        out.push_str(&geometry_to_wkt(&feat.geometry));
        out.push('\n');
    }
    out
}

fn geometry_to_wkt(g: &Geometry) -> String {
    let fmt_coord = |c: Coord| -> String {
        if let Some(z) = c.ele {
            format!("{} {} {}", c.lon, c.lat, z)
        } else {
            format!("{} {}", c.lon, c.lat)
        }
    };
    let fmt_seq = |pts: &[Coord]| -> String {
        pts.iter().copied().map(fmt_coord).collect::<Vec<_>>().join(", ")
    };
    let has_z = |geom: &Geometry| -> bool {
        let mut z = false;
        geom.for_each_coord(&mut |c| {
            if c.ele.is_some() {
                z = true;
            }
        });
        z
    };
    let z_tag = if has_z(g) { " Z" } else { "" };
    match g {
        Geometry::Point(c) => format!("POINT{z_tag} ({})", fmt_coord(*c)),
        Geometry::MultiPoint(pts) => format!("MULTIPOINT{z_tag} ({})", fmt_seq(pts)),
        Geometry::LineString(pts) => format!("LINESTRING{z_tag} ({})", fmt_seq(pts)),
        Geometry::MultiLineString(lines) => {
            let body = lines
                .iter()
                .map(|l| format!("({})", fmt_seq(l)))
                .collect::<Vec<_>>()
                .join(", ");
            format!("MULTILINESTRING{z_tag} ({body})")
        }
        Geometry::Polygon(rings) => {
            let body = rings
                .iter()
                .map(|r| format!("({})", fmt_seq(r)))
                .collect::<Vec<_>>()
                .join(", ");
            format!("POLYGON{z_tag} ({body})")
        }
        Geometry::MultiPolygon(polys) => {
            let body = polys
                .iter()
                .map(|p| {
                    let inner = p
                        .iter()
                        .map(|r| format!("({})", fmt_seq(r)))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("({inner})")
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("MULTIPOLYGON{z_tag} ({body})")
        }
    }
}

fn encode_polyline(doc: &GeoDocument) -> String {
    let mut lines = Vec::new();
    for feat in &doc.features {
        match &feat.geometry {
            Geometry::Point(c) => lines.push(encode_single_polyline(&[*c])),
            Geometry::MultiPoint(pts) | Geometry::LineString(pts) => {
                lines.push(encode_single_polyline(pts));
            }
            Geometry::MultiLineString(ls) | Geometry::Polygon(ls) => {
                for l in ls {
                    lines.push(encode_single_polyline(l));
                }
            }
            Geometry::MultiPolygon(polys) => {
                for p in polys {
                    for r in p {
                        lines.push(encode_single_polyline(r));
                    }
                }
            }
        }
    }
    lines.join("\n") + "\n"
}

#[expect(clippy::too_many_lines, reason = "ESRI Shapefile 2D and 3D Z binary header and record encoder")]
fn encode_shp(doc: &GeoDocument) -> Vec<u8> {
    let mut has_z = false;
    let mut z_min = f64::INFINITY;
    let mut z_max = f64::NEG_INFINITY;
    for feat in &doc.features {
        feat.geometry.for_each_coord(&mut |c| {
            if let Some(z) = c.ele
                && z.is_finite()
            {
                has_z = true;
                z_min = z_min.min(z);
                z_max = z_max.max(z);
            }
        });
    }
    if !has_z {
        z_min = 0.0;
        z_max = 0.0;
    }

    // Choose dominant ESRI shape type: Polygon(5/15), PolyLine(3/13), or Point(1/11).
    let base_type: i32 = if doc
        .features
        .iter()
        .any(|f| matches!(f.geometry, Geometry::Polygon(_) | Geometry::MultiPolygon(_)))
    {
        5
    } else if doc
        .features
        .iter()
        .any(|f| matches!(f.geometry, Geometry::LineString(_) | Geometry::MultiLineString(_)))
    {
        3
    } else {
        1
    };
    let shape_type: i32 = if has_z { base_type + 10 } else { base_type };

    let mut records = Vec::new();
    let mut rec_num = 1i32;

    for feat in &doc.features {
        let mut payload = Vec::new();
        match (base_type, &feat.geometry) {
            (1, geom) => {
                let Some(c) = geom.first_coord() else {
                    continue;
                };
                payload.extend_from_slice(&shape_type.to_le_bytes());
                payload.extend_from_slice(&c.lon.to_le_bytes());
                payload.extend_from_slice(&c.lat.to_le_bytes());
                if has_z {
                    payload.extend_from_slice(&c.ele.unwrap_or(0.0).to_le_bytes());
                    payload.extend_from_slice(&0.0f64.to_le_bytes()); // M value
                }
            }
            (3 | 5, geom) => {
                // Pair each ring with whether it is an exterior ring (true) or a hole (false).
                let mut tagged_parts: Vec<(Vec<Coord>, bool)> = match geom {
                    Geometry::Point(c) => vec![(vec![*c, *c], true)],
                    Geometry::MultiPoint(pts) | Geometry::LineString(pts) => vec![(pts.clone(), true)],
                    Geometry::MultiLineString(ls) => ls.iter().cloned().map(|l| (l, true)).collect(),
                    Geometry::Polygon(rings) => rings
                        .iter()
                        .enumerate()
                        .map(|(i, r)| (r.clone(), i == 0))
                        .collect(),
                    Geometry::MultiPolygon(polys) => polys
                        .iter()
                        .flat_map(|p| p.iter().enumerate().map(|(i, r)| (r.clone(), i == 0)))
                        .collect(),
                };
                if base_type == 5 {
                    for (ring, is_outer) in &mut tagged_parts {
                        if ring.len() >= 3 && !ring[0].same_xy(ring[ring.len() - 1]) {
                            ring.push(ring[0]);
                        }
                        // ESRI Polygon exterior is CW (area < 0), holes are CCW (area > 0).
                        let area = signed_ring_area_deg2(ring);
                        if (*is_outer && area > 0.0) || (!*is_outer && area < 0.0) {
                            ring.reverse();
                        }
                    }
                }
                tagged_parts.retain(|(p, _)| !p.is_empty());
                if tagged_parts.is_empty() {
                    continue;
                }
                let mut bx = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
                let mut rz_min = f64::INFINITY;
                let mut rz_max = f64::NEG_INFINITY;
                let mut flat_pts = Vec::new();
                let mut part_offsets = Vec::with_capacity(tagged_parts.len());
                for (p, _) in &tagged_parts {
                    part_offsets.push(flat_pts.len() as i32);
                    for &c in p {
                        bx[0] = bx[0].min(c.lon);
                        bx[1] = bx[1].min(c.lat);
                        bx[2] = bx[2].max(c.lon);
                        bx[3] = bx[3].max(c.lat);
                        let zv = c.ele.unwrap_or(0.0);
                        rz_min = rz_min.min(zv);
                        rz_max = rz_max.max(zv);
                        flat_pts.push(c);
                    }
                }
                payload.extend_from_slice(&shape_type.to_le_bytes());
                for v in bx {
                    payload.extend_from_slice(&v.to_le_bytes());
                }
                payload.extend_from_slice(&(tagged_parts.len() as i32).to_le_bytes());
                payload.extend_from_slice(&(flat_pts.len() as i32).to_le_bytes());
                for off in part_offsets {
                    payload.extend_from_slice(&off.to_le_bytes());
                }
                for c in &flat_pts {
                    payload.extend_from_slice(&c.lon.to_le_bytes());
                    payload.extend_from_slice(&c.lat.to_le_bytes());
                }
                if has_z {
                    payload.extend_from_slice(&rz_min.to_le_bytes());
                    payload.extend_from_slice(&rz_max.to_le_bytes());
                    for c in &flat_pts {
                        payload.extend_from_slice(&c.ele.unwrap_or(0.0).to_le_bytes());
                    }
                }
            }
            _ => continue,
        }
        records.extend_from_slice(&rec_num.to_be_bytes());
        records.extend_from_slice(&((payload.len() / 2) as i32).to_be_bytes());
        records.extend_from_slice(&payload);
        rec_num += 1;
    }

    let total_bytes = 100 + records.len();
    let [min_x, min_y, max_x, max_y] = doc.bbox().unwrap_or([0.0, 0.0, 0.0, 0.0]);
    let mut header = Vec::with_capacity(total_bytes);
    header.extend_from_slice(&9994i32.to_be_bytes());
    header.extend_from_slice(&[0u8; 20]);
    header.extend_from_slice(&((total_bytes / 2) as i32).to_be_bytes());
    header.extend_from_slice(&1000i32.to_le_bytes());
    header.extend_from_slice(&shape_type.to_le_bytes());
    for v in [min_x, min_y, max_x, max_y, z_min, z_max, 0.0, 0.0] {
        header.extend_from_slice(&v.to_le_bytes());
    }
    header.extend_from_slice(&records);
    header
}

fn encode_features_csv(doc: &GeoDocument) -> String {
    let mut extra_keys = BTreeSet::new();
    for feat in &doc.features {
        for k in feat.properties.keys() {
            if !matches!(k.as_str(), "name" | "geometry_type" | "lon" | "lat" | "elevation_m" | "length_km" | "wkt") {
                extra_keys.insert(k.clone());
            }
        }
    }
    let extra: Vec<String> = extra_keys.into_iter().take(16).collect();
    let mut out = String::from("name,geometry_type,lon,lat,elevation_m,length_km,wkt");
    for k in &extra {
        out.push(',');
        out.push_str(&csv_escape(k));
    }
    out.push('\n');

    for (idx, feat) in doc.features.iter().enumerate() {
        let name = feat
            .name
            .clone()
            .unwrap_or_else(|| format!("Feature {}", idx + 1));
        let first = feat.geometry.first_coord();
        let lon_s = first.map_or_else(String::new, |c| format!("{:.6}", c.lon));
        let lat_s = first.map_or_else(String::new, |c| format!("{:.6}", c.lat));
        let ele_s = first
            .and_then(|c| c.ele)
            .map_or_else(String::new, |z| format!("{z:.2}"));
        let dist_km_s = format!("{:.3}", feat.geometry.length_km());
        let wkt = geometry_to_wkt(&feat.geometry);
        let _ = write!(
            out,
            "{},{},{},{},{},{},{}",
            csv_escape(&name),
            csv_escape(feat.geometry.type_name()),
            lon_s,
            lat_s,
            ele_s,
            dist_km_s,
            csv_escape(&wkt)
        );
        for k in &extra {
            out.push(',');
            if let Some(v) = feat.properties.get(k) {
                out.push_str(&csv_escape(&value_to_string(v)));
            }
        }
        out.push('\n');
    }
    out
}

fn encode_markdown_report(doc: &GeoDocument) -> String {
    let info = doc.inspect_info();
    let title = doc.name.as_deref().unwrap_or("Geospatial Dataset");
    let mut out = format!("# {title}\n\n");
    let _ = writeln!(
        out,
        "- **Features:** {}\n- **Vertices:** {}\n- **Geometry Types:** {}\n- **Total Length:** {:.3} km\n- **Total Area:** {:.3} km²",
        info.feature_count,
        info.vertex_count,
        if info.geometry_types.is_empty() {
            "None".to_owned()
        } else {
            info.geometry_types.join(", ")
        },
        info.total_length_km,
        info.total_area_km2
    );
    if let Some(b) = info.bbox {
        let _ = writeln!(
            out,
            "- **Bounding Box:** `[{:.5}, {:.5}, {:.5}, {:.5}]`",
            b[0], b[1], b[2], b[3]
        );
    }
    if let (Some(lo), Some(hi)) = (info.min_elevation_m, info.max_elevation_m) {
        let _ = writeln!(out, "- **Elevation Range:** {lo:.1}m to {hi:.1}m");
    }
    out.push_str("\n## Features\n\n| Name | Geometry | Vertices | Length (km) | Anchor |\n| --- | --- | ---: | ---: | --- |\n");
    for f in &info.preview_features {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {:.3} | {} |",
            f.name.replace('|', "\\|"),
            f.geometry_type,
            f.vertex_count,
            f.length_km,
            f.summary
        );
    }
    out
}

fn encode_ascii_summary(doc: &GeoDocument) -> String {
    let info = doc.inspect_info();
    let mut out = format!(
        "GEO SUMMARY: {} features | {} vertices | {:.3} km | {:.3} km2\n",
        info.feature_count, info.vertex_count, info.total_length_km, info.total_area_km2
    );
    if let Some(b) = info.bbox {
        let _ = writeln!(out, "BBOX: [{:.5}, {:.5}, {:.5}, {:.5}]", b[0], b[1], b[2], b[3]);
    }
    for f in &info.preview_features {
        let _ = writeln!(
            out,
            "  - [{}] {} ({} pts, {:.3} km) @ {}",
            f.geometry_type, f.name, f.vertex_count, f.length_km, f.summary
        );
    }
    out
}

// ============================================================================
// Cartographic SVG, PNG & Interactive HTML Map Rendering
// ============================================================================

fn mercator_y(lat_deg: f64) -> f64 {
    let clamped = lat_deg.clamp(-85.0511, 85.0511).to_radians();
    (std::f64::consts::FRAC_PI_4 + clamped * 0.5).tan().ln()
}

struct MapViewport {
    min_mx: f64,
    max_my: f64,
    scale: f64,
    off_x: f64,
    off_y: f64,
    bbox: [f64; 4],
}

impl MapViewport {
    fn from_doc(doc: &GeoDocument, w: u32, h: u32) -> Self {
        let [mut min_lon, mut min_lat, mut max_lon, mut max_lat] =
            doc.bbox().unwrap_or([-122.45, 37.75, -122.38, 37.81]);
        if (max_lon - min_lon).abs() < 1e-4 {
            min_lon -= 0.01;
            max_lon += 0.01;
        }
        if (max_lat - min_lat).abs() < 1e-4 {
            min_lat -= 0.01;
            max_lat += 0.01;
        }
        let west_rad = min_lon.to_radians();
        let east_rad = max_lon.to_radians();
        let south_merc = mercator_y(min_lat);
        let north_merc = mercator_y(max_lat);

        let pad_x = f64::from(w) * 0.09;
        let pad_top = 58.0;
        let pad_bot = 46.0;
        let avail_w = (f64::from(w) - pad_x * 2.0).max(64.0);
        let avail_h = (f64::from(h) - pad_top - pad_bot).max(64.0);
        let span_x = (east_rad - west_rad).max(1e-7);
        let span_y = (north_merc - south_merc).max(1e-7);
        let scale = (avail_w / span_x).min(avail_h / span_y);
        let draw_w = span_x * scale;
        let draw_h = span_y * scale;
        let off_x = pad_x + (avail_w - draw_w) * 0.5;
        let off_y = pad_top + (avail_h - draw_h) * 0.5;

        Self {
            min_mx: west_rad,
            max_my: north_merc,
            scale,
            off_x,
            off_y,
            bbox: [min_lon, min_lat, max_lon, max_lat],
        }
    }

    fn project(&self, c: Coord) -> (f64, f64) {
        let x = self.off_x + (c.lon.to_radians() - self.min_mx) * self.scale;
        let y = self.off_y + (self.max_my - mercator_y(c.lat)) * self.scale;
        (x, y)
    }
}

#[expect(clippy::too_many_lines, reason = "generates complete Mercator cartographic SVG map with graticule, polygons, tracks, waypoints, and scale bar")]
fn render_map_svg(doc: &GeoDocument, width: u32, height: u32) -> String {
    let vp = MapViewport::from_doc(doc, width, height);
    let info = doc.inspect_info();
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">\n"
    );
    let _ = writeln!(
        svg,
        "  <rect width=\"{width}\" height=\"{height}\" fill=\"#0B1017\" />"
    );
    // Subtle graticule grid
    svg.push_str("  <g id=\"graticule\" stroke=\"#1A2636\" stroke-width=\"1\" opacity=\"0.85\">\n");
    for i in 1..6 {
        let gx = (f64::from(width) * f64::from(i)) / 6.0;
        let _ = writeln!(svg, "    <line x1=\"{gx:.1}\" y1=\"48\" x2=\"{gx:.1}\" y2=\"{}\" />", height - 36);
    }
    for j in 1..5 {
        let gy = 48.0 + (f64::from(height - 84) * f64::from(j)) / 5.0;
        let _ = writeln!(svg, "    <line x1=\"24\" y1=\"{gy:.1}\" x2=\"{}\" y2=\"{gy:.1}\" />", width - 24);
    }
    svg.push_str("  </g>\n");

    let palette = ["#38BDF8", "#22D3EE", "#A78BFA", "#34D399", "#F59E0B", "#FB7185"];
    svg.push_str("  <g id=\"features\">\n");
    for (idx, feat) in doc.features.iter().enumerate() {
        let color = palette[idx % palette.len()];
        match &feat.geometry {
            Geometry::Polygon(rings) => {
                write_svg_polygon(&mut svg, rings, &vp, color);
            }
            Geometry::MultiPolygon(polys) => {
                for rings in polys {
                    write_svg_polygon(&mut svg, rings, &vp, color);
                }
            }
            Geometry::LineString(pts) => {
                write_svg_line(&mut svg, pts, &vp, color);
            }
            Geometry::MultiLineString(lines) => {
                for line in lines {
                    write_svg_line(&mut svg, line, &vp, color);
                }
            }
            Geometry::Point(c) => {
                let (x, y) = vp.project(*c);
                let _ = writeln!(
                    svg,
                    "    <circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"5.5\" fill=\"#FACC15\" stroke=\"#0B1017\" stroke-width=\"1.8\" />"
                );
                if let Some(n) = &feat.name {
                    let _ = writeln!(
                        svg,
                        "    <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#E2E8F0\" font-family=\"ui-monospace,SFMono-Regular,monospace\" font-size=\"11\">{}</text>",
                        x + 9.0,
                        y + 4.0,
                        xml_escape(&truncate_display(n, 24))
                    );
                }
            }
            Geometry::MultiPoint(pts) => {
                for &c in pts {
                    let (x, y) = vp.project(c);
                    let _ = writeln!(
                        svg,
                        "    <circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"4.2\" fill=\"#FACC15\" stroke=\"#0B1017\" stroke-width=\"1.4\" />"
                    );
                }
            }
        }
    }
    svg.push_str("  </g>\n");

    // Dynamic geodesic scale bar (bottom-right above HUD footer)
    let (bar_px, bar_label) = compute_scale_bar(&vp, width);
    let bar_x2 = f64::from(width) - 22.0;
    let bar_x1 = bar_x2 - bar_px;
    let bar_y = f64::from(height) - 44.0;
    svg.push_str("  <g id=\"scale-bar\">\n");
    let _ = writeln!(
        svg,
        "    <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"24\" rx=\"4\" fill=\"#0F172A\" fill-opacity=\"0.82\" stroke=\"#1E293B\" stroke-width=\"1\" />",
        bar_x1 - 10.0,
        bar_y - 16.0,
        bar_px + 20.0
    );
    let _ = writeln!(
        svg,
        "    <path d=\"M{bar_x1:.1},{:.1} L{bar_x1:.1},{bar_y:.1} L{bar_x2:.1},{bar_y:.1} L{bar_x2:.1},{:.1}\" fill=\"none\" stroke=\"#E2E8F0\" stroke-width=\"1.6\" />",
        bar_y - 4.0,
        bar_y - 4.0
    );
    let _ = writeln!(
        svg,
        "    <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"#CBD5E1\" font-family=\"ui-monospace,monospace\" font-size=\"10\">{}</text>",
        f64::midpoint(bar_x1, bar_x2),
        bar_y - 5.0,
        xml_escape(&bar_label)
    );
    svg.push_str("  </g>\n");

    // Optional elevation profile sparkline inset (bottom-left above footer when elevation samples exist)
    let elevations: Vec<f64> = collect_elevation_profile(doc);
    if elevations.len() >= 2 {
        let box_x = 18.0f64;
        let box_y = f64::from(height) - 92.0;
        let box_w = 184.0f64;
        let box_h = 52.0f64;
        let lo_e = elevations.iter().copied().fold(f64::INFINITY, f64::min);
        let hi_e = elevations.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let span_e = (hi_e - lo_e).max(1.0);
        let mut line_d = String::new();
        let mut fill_d = String::new();
        for (i, &e) in elevations.iter().enumerate() {
            let t = (i as f64) / ((elevations.len() - 1) as f64);
            let px = box_x + 8.0 + t * (box_w - 16.0);
            let py = box_y + box_h - 10.0 - ((e - lo_e) / span_e) * (box_h - 22.0);
            let cmd = if i == 0 { 'M' } else { 'L' };
            let _ = write!(line_d, "{cmd}{px:.1},{py:.1} ");
            let _ = write!(fill_d, "{cmd}{px:.1},{py:.1} ");
        }
        let _ = write!(
            fill_d,
            "L{:.1},{:.1} L{:.1},{:.1} Z",
            box_x + box_w - 8.0,
            box_y + box_h - 8.0,
            box_x + 8.0,
            box_y + box_h - 8.0
        );
        svg.push_str("  <g id=\"elevation-profile\">\n");
        let _ = writeln!(
            svg,
            "    <rect x=\"{box_x:.1}\" y=\"{box_y:.1}\" width=\"{box_w:.1}\" height=\"{box_h:.1}\" rx=\"6\" fill=\"#0F172A\" fill-opacity=\"0.86\" stroke=\"#1E293B\" stroke-width=\"1\" />"
        );
        let _ = writeln!(
            svg,
            "    <path d=\"{}\" fill=\"#10B981\" fill-opacity=\"0.22\" />",
            fill_d.trim()
        );
        let _ = writeln!(
            svg,
            "    <path d=\"{}\" fill=\"none\" stroke=\"#34D399\" stroke-width=\"1.8\" stroke-linejoin=\"round\" />",
            line_d.trim()
        );
        let _ = writeln!(
            svg,
            "    <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#94A3B8\" font-family=\"ui-monospace,monospace\" font-size=\"9.5\">ELEV {lo_e:.0}m..{hi_e:.0}m</text>",
            box_x + 8.0,
            box_y + 12.0
        );
        svg.push_str("  </g>\n");
    }

    // Top HUD bar + bottom scale/bbox strip (clean vector chrome for browsers/Illustrator)
    let title = doc.name.as_deref().unwrap_or("Export2 Cartographic Map");
    let _ = writeln!(
        svg,
        "  <rect x=\"0\" y=\"0\" width=\"{width}\" height=\"42\" fill=\"#0F172A\" fill-opacity=\"0.92\" />"
    );
    let _ = writeln!(
        svg,
        "  <text x=\"20\" y=\"26\" fill=\"#F8FAFC\" font-family=\"system-ui,-apple-system,sans-serif\" font-size=\"14\" font-weight=\"600\">{}</text>",
        xml_escape(&truncate_display(title, 44))
    );
    let stats = format!(
        "{} features  {} pts  {:.2} km  {:.2} km2",
        info.feature_count, info.vertex_count, info.total_length_km, info.total_area_km2
    );
    let _ = writeln!(
        svg,
        "  <text x=\"{}\" y=\"26\" text-anchor=\"end\" fill=\"#94A3B8\" font-family=\"ui-monospace,monospace\" font-size=\"11\">{}</text>",
        width - 20,
        xml_escape(&stats)
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"0\" y=\"{}\" width=\"{width}\" height=\"32\" fill=\"#0F172A\" fill-opacity=\"0.88\" />",
        height - 32
    );
    let bbox_label = format!(
        "WGS84 [{:.4}, {:.4}, {:.4}, {:.4}]",
        vp.bbox[0], vp.bbox[1], vp.bbox[2], vp.bbox[3]
    );
    let _ = writeln!(
        svg,
        "  <text x=\"20\" y=\"{}\" fill=\"#64748B\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\">{}</text>",
        height - 12,
        xml_escape(&bbox_label)
    );
    svg.push_str("</svg>\n");
    svg
}

fn write_svg_polygon(svg: &mut String, rings: &[Vec<Coord>], vp: &MapViewport, color: &str) {
    let mut path = String::new();
    for ring in rings {
        if ring.len() < 3 {
            continue;
        }
        for (i, &c) in ring.iter().enumerate() {
            let (x, y) = vp.project(c);
            let cmd = if i == 0 { 'M' } else { 'L' };
            let _ = write!(path, "{cmd}{x:.2},{y:.2} ");
        }
        path.push_str("Z ");
    }
    if !path.is_empty() {
        let _ = writeln!(
            svg,
            "    <path d=\"{}\" fill=\"{color}\" fill-opacity=\"0.22\" fill-rule=\"evenodd\" stroke=\"{color}\" stroke-width=\"2\" stroke-linejoin=\"round\" />",
            path.trim()
        );
    }
}

fn write_svg_line(svg: &mut String, pts: &[Coord], vp: &MapViewport, color: &str) {
    if pts.len() < 2 {
        return;
    }
    let mut d = String::new();
    for (i, &c) in pts.iter().enumerate() {
        let (x, y) = vp.project(c);
        let cmd = if i == 0 { 'M' } else { 'L' };
        let _ = write!(d, "{cmd}{x:.2},{y:.2} ");
    }
    let _ = writeln!(
        svg,
        "    <path d=\"{}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"2.6\" stroke-linecap=\"round\" stroke-linejoin=\"round\" />",
        d.trim()
    );
    if let (Some(&start), Some(&end)) = (pts.first(), pts.last()) {
        let (sx, sy) = vp.project(start);
        let (ex, ey) = vp.project(end);
        let _ = writeln!(
            svg,
            "    <circle cx=\"{sx:.2}\" cy=\"{sy:.2}\" r=\"4.2\" fill=\"#10B981\" stroke=\"#0B1017\" stroke-width=\"1.4\" />"
        );
        let _ = writeln!(
            svg,
            "    <circle cx=\"{ex:.2}\" cy=\"{ey:.2}\" r=\"4.2\" fill=\"#F43F5E\" stroke=\"#0B1017\" stroke-width=\"1.4\" />"
        );
    }
}

fn render_map_png(doc: &GeoDocument, width: u32, height: u32) -> Result<Vec<u8>> {
    let svg = render_map_svg(doc, width, height);
    let mut img = rasterize_svg_to_rgba(&svg, width, height)?;

    // Stamp crisp fontless 5x7 bitmap HUD so WASM previews always show sharp telemetry without system fonts.
    let info = doc.inspect_info();
    let title = doc
        .name
        .as_deref()
        .unwrap_or("GEOGRAPHIC MAP")
        .to_ascii_uppercase();
    draw_bitmap_text(&mut img, 16, 15, &truncate_display(&title, 28), 2, Rgba([248, 250, 252, 255]));
    let right_stat = format!(
        "{} FEAT  {} PTS  {:.2} KM",
        info.feature_count, info.vertex_count, info.total_length_km
    );
    let stat_w = (right_stat.len() as u32) * 6;
    let stat_x = width.saturating_sub(stat_w + 16);
    draw_bitmap_text(&mut img, stat_x, 18, &right_stat, 1, Rgba([148, 163, 184, 255]));

    if let Some(b) = info.bbox {
        let bbox_txt = format!("WGS84 [{:.3}, {:.3}, {:.3}, {:.3}]", b[0], b[1], b[2], b[3]);
        draw_bitmap_text(&mut img, 16, height.saturating_sub(18), &bbox_txt, 1, Rgba([100, 116, 139, 255]));
    }
    if info.total_area_km2 > 0.0 {
        let area_txt = format!("AREA {:.2} KM2", info.total_area_km2);
        let aw = (area_txt.len() as u32) * 6;
        draw_bitmap_text(
            &mut img,
            width.saturating_sub(aw + 16),
            height.saturating_sub(18),
            &area_txt,
            1,
            Rgba([56, 189, 248, 255]),
        );
    } else {
        let (_, scale_lbl) = compute_scale_bar(&MapViewport::from_doc(doc, width, height), width);
        let scale_txt = format!("SCALE {}", scale_lbl.to_ascii_uppercase());
        let sw = (scale_txt.len() as u32) * 6;
        draw_bitmap_text(
            &mut img,
            width.saturating_sub(sw + 16),
            height.saturating_sub(18),
            &scale_txt,
            1,
            Rgba([203, 213, 225, 255]),
        );
    }

    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img)
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|e| Error::codec("png", format!("map PNG encode failed: {e}")))?;
    Ok(out.into_inner())
}

fn compute_scale_bar(vp: &MapViewport, width: u32) -> (f64, String) {
    let mean_lat = f64::midpoint(vp.bbox[1], vp.bbox[3]).to_radians().cos().max(0.05);
    let meters_per_rad = EARTH_RADIUS_M * mean_lat;
    let meters_per_px = (meters_per_rad / vp.scale.max(1e-6)).max(0.01);
    let target_m = meters_per_px * (f64::from(width) * 0.16).clamp(60.0, 150.0);
    let steps = [
        10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0, 25_000.0,
        50_000.0, 100_000.0, 250_000.0, 500_000.0, 1_000_000.0,
    ];
    let snapped = steps
        .iter()
        .copied()
        .min_by(|a, b| (a - target_m).abs().total_cmp(&(b - target_m).abs()))
        .unwrap_or(1_000.0);
    let bar_px = (snapped / meters_per_px).clamp(44.0, 160.0);
    let label = if snapped >= 1_000.0 {
        format!("{:.0} km", snapped / 1_000.0)
    } else {
        format!("{snapped:.0} m")
    };
    (bar_px, label)
}

fn collect_elevation_profile(doc: &GeoDocument) -> Vec<f64> {
    let mut vals = Vec::new();
    for feat in &doc.features {
        feat.geometry.for_each_coord(&mut |c| {
            if let Some(z) = c.ele
                && z.is_finite()
                && vals.len() < 96
            {
                vals.push(z);
            }
        });
    }
    vals
}

fn rasterize_svg_to_rgba(svg: &str, width: u32, height: u32) -> Result<RgbaImage> {
    let opts = usvg::Options::default();
    let tree = usvg::Tree::from_str(svg, &opts)
        .map_err(|e| Error::codec("svg", format!("map SVG parse failed: {e}")))?;
    let mut pixmap = Pixmap::new(width, height)
        .ok_or_else(|| Error::codec("png", "failed to allocate map pixmap"))?;
    resvg::render(&tree, usvg::Transform::identity(), &mut pixmap.as_mut());
    // Un-premultiply tiny_skia RGBA into straight RGBA8
    let mut raw = pixmap.take();
    for px in raw.chunks_exact_mut(4) {
        let a = px[3];
        if a > 0 && a < 255 {
            let af = f32::from(a) / 255.0;
            px[0] = ((f32::from(px[0]) / af).min(255.0)) as u8;
            px[1] = ((f32::from(px[1]) / af).min(255.0)) as u8;
            px[2] = ((f32::from(px[2]) / af).min(255.0)) as u8;
        }
    }
    RgbaImage::from_raw(width, height, raw)
        .ok_or_else(|| Error::codec("png", "invalid map RGBA buffer"))
}

fn encode_interactive_html(doc: &GeoDocument) -> String {
    let svg = render_map_svg(doc, 960, 560);
    let info = doc.inspect_info();
    let title = xml_escape(doc.name.as_deref().unwrap_or("Export2 Geospatial Map"));
    let mut rows = String::new();
    for f in &info.preview_features {
        let _ = writeln!(
            rows,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{:.3} km</td><td>{}</td></tr>",
            xml_escape(&f.name),
            xml_escape(&f.geometry_type),
            f.vertex_count,
            f.length_km,
            xml_escape(&f.summary)
        );
    }
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\" />\n<title>{title}</title>\n<style>\nbody{{margin:0;background:#070B11;color:#E2E8F0;font-family:system-ui,-apple-system,sans-serif;padding:24px;}}\n.card{{max-width:980px;margin:0 auto;background:#0F172A;border:1px solid #1E293B;border-radius:14px;overflow:hidden;}}\n.map svg{{display:block;width:100%;height:auto;}}\ntable{{width:100%;border-collapse:collapse;font-size:13px;}}\nth,td{{padding:10px 14px;border-top:1px solid #1E293B;text-align:left;}}\nth{{color:#94A3B8;font-weight:600;background:#0B1017;}}\n</style>\n</head>\n<body>\n<div class=\"card\">\n<div class=\"map\">{svg}</div>\n<table><thead><tr><th>Feature</th><th>Geometry</th><th>Vertices</th><th>Length</th><th>Anchor</th></tr></thead><tbody>\n{rows}</tbody></table>\n</div>\n</body>\n</html>\n"
    )
}

// ============================================================================
// Helpers & Compact 5x7 Font
// ============================================================================

fn local_xml_name(raw: &[u8]) -> String {
    let s = std::str::from_utf8(raw).unwrap_or_default();
    s.rsplit(':').next().unwrap_or(s).to_owned()
}

fn xml_attr(e: &quick_xml::events::BytesStart<'_>, target: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if local_xml_name(attr.key.as_ref()) == target
            && let Ok(v) = attr.unescape_value()
        {
            return Some(v.into_owned());
        }
    }
    None
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn truncate_display(s: &str, max_chars: usize) -> String {
    let mut iter = s.chars();
    let head: String = iter.by_ref().take(max_chars).collect();
    if iter.next().is_some() {
        format!("{head}...")
    } else {
        head
    }
}

fn draw_bitmap_text(
    img: &mut RgbaImage,
    x: u32,
    y: u32,
    text: &str,
    scale: u32,
    color: Rgba<u8>,
) {
    let mut cx = x;
    for ch in text.chars() {
        let glyph = glyph_5x7(ch.to_ascii_uppercase());
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5u32 {
                if (bits >> (4 - col)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = cx + col * scale + sx;
                            let py = y + (row as u32) * scale + sy;
                            if px < img.width() && py < img.height() {
                                img.put_pixel(px, py, color);
                            }
                        }
                    }
                }
            }
        }
        cx = cx.saturating_add(6 * scale);
    }
}

const fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        ']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '/' => [0b00001, 0b00010, 0b00100, 0b00100, 0b01000, 0b10000, 0b00000],
        _ => [0b00000; 7],
    }
}
