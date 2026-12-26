//! Wave 14: Pure-Rust 2D CAD, Technical Drawings, PCB Artwork & CAM Engine.
//!
//! Supports full bidirectional inspection, transformation, DRC linting, blueprint SVG/PNG/PDF
//! rendering, 3D mesh extrusion (OBJ/STL/PLY/GLB), manufacturing BOM reports, multi-file PCB/CAD
//! stackup merging, and per-layer bursting across 9 pure-Rust formats:
//! - `AutoCAD` DXF ASCII 2D CAD drawings (`.dxf`)
//! - CNC / Laser / Plotter G-Code toolpaths (`.gcode`, `.nc`, `.ngc`, `.tap`, `.cnc`)
//! - HP-GL/2 pen plotter vector toolpaths (`.hpgl`, `.hpg`, `.plt`)
//! - RS-274X / Gerber X2 PCB artwork (`.gbr`, `.gtl`, `.gbl`, `.gts`, `.gbs`, `.gto`, `.gbo`, `.gko`, `.gm1`)
//! - Excellon NC PCB drill & routed slot files (`.drl`, `.xln`, `.exc`)
//! - `KiCad` S-expression PCB layouts (`.kicad_pcb`)
//! - ISO 10303-21 STEP AP214 CAD geometry (`.step`, `.stp`)
//! - ANSI / ISO IGES 5.3 CAD exchange (`.igs`, `.iges`)
//! - Tajima DST binary embroidery stitch CAM (`.dst`)

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;
use std::fmt::Write as _;
use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageFormat, RgbaImage};
use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use crate::bundle::BundleEntry;
use crate::color::Rgba;
use crate::engines::{document, formats_ext, mesh_pro, raster};
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, CadInfo, CadLayerPreview, LayerInfo};
use crate::recipe::{Operation, compile_glob, name_matches_glob};

const MAX_CAD_ENTITIES: usize = 200_000;
const MAX_POLYLINE_POINTS: usize = 200_000;
const MM_PER_INCH: f64 = 25.4;
const HPGL_UNITS_PER_MM: f64 = 40.0;
const DEFAULT_FEED_MM_MIN: f64 = 800.0;
const DEFAULT_RAPID_MM_MIN: f64 = 3000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CadUnit {
    Millimeters,
    Inches,
}

impl CadUnit {
    const fn label(self) -> &'static str {
        match self {
            Self::Millimeters => "mm",
            Self::Inches => "in",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PadShape {
    Circle,
    Rect,
    Obround,
}

#[derive(Debug, Clone)]
pub(crate) struct CadTool {
    pub(crate) id: String,
    pub(crate) diameter_mm: f64,
    #[expect(dead_code, reason = "retained for tool table inspection and future aperture export")]
    pub(crate) shape: PadShape,
}

#[derive(Debug, Clone)]
pub(crate) enum CadEntity {
    Line {
        x1: f64,
        y1: f64,
        z1: f64,
        x2: f64,
        y2: f64,
        z2: f64,
        layer: String,
        width_mm: f64,
        is_rapid: bool,
    },
    Polyline {
        points: Vec<[f64; 3]>,
        closed: bool,
        layer: String,
        width_mm: f64,
        is_rapid: bool,
        is_filled: bool,
    },
    Circle {
        cx: f64,
        cy: f64,
        z: f64,
        r: f64,
        layer: String,
        width_mm: f64,
        is_filled: bool,
    },
    Arc {
        cx: f64,
        cy: f64,
        z: f64,
        r: f64,
        start_deg: f64,
        end_deg: f64,
        ccw: bool,
        layer: String,
        width_mm: f64,
    },
    Pad {
        cx: f64,
        cy: f64,
        width_mm: f64,
        height_mm: f64,
        drill_mm: Option<f64>,
        shape: PadShape,
        layer: String,
        #[expect(dead_code, reason = "retained from KiCad net metadata")]
        net: Option<String>,
    },
    Drill {
        cx: f64,
        cy: f64,
        diameter_mm: f64,
        #[expect(dead_code, reason = "retained from Excellon tool definitions")]
        tool_id: String,
        layer: String,
        slot_end: Option<[f64; 2]>,
    },
    Text {
        x: f64,
        y: f64,
        text: String,
        height_mm: f64,
        layer: String,
    },
}

impl CadEntity {
    fn layer(&self) -> &str {
        match self {
            Self::Line { layer, .. }
            | Self::Polyline { layer, .. }
            | Self::Circle { layer, .. }
            | Self::Arc { layer, .. }
            | Self::Pad { layer, .. }
            | Self::Drill { layer, .. }
            | Self::Text { layer, .. } => layer,
        }
    }

    fn set_layer(&mut self, new_layer: String) {
        match self {
            Self::Line { layer, .. }
            | Self::Polyline { layer, .. }
            | Self::Circle { layer, .. }
            | Self::Arc { layer, .. }
            | Self::Pad { layer, .. }
            | Self::Drill { layer, .. }
            | Self::Text { layer, .. } => *layer = new_layer,
        }
    }

    fn is_rapid(&self) -> bool {
        match self {
            Self::Line { is_rapid, .. } | Self::Polyline { is_rapid, .. } => *is_rapid,
            _ => false,
        }
    }

    fn start_xy(&self) -> Option<[f64; 2]> {
        match self {
            Self::Line { x1, y1, .. } => Some([*x1, *y1]),
            Self::Polyline { points, .. } => points.first().map(|p| [p[0], p[1]]),
            Self::Circle { cx, cy, r, .. } => Some([cx + r, *cy]),
            Self::Arc {
                cx,
                cy,
                r,
                start_deg,
                ..
            } => {
                let rad = start_deg.to_radians();
                Some([cx + r * rad.cos(), cy + r * rad.sin()])
            }
            Self::Pad { cx, cy, .. } | Self::Drill { cx, cy, .. } => Some([*cx, *cy]),
            Self::Text { x, y, .. } => Some([*x, *y]),
        }
    }

    fn end_xy(&self) -> Option<[f64; 2]> {
        match self {
            Self::Line { x2, y2, .. } => Some([*x2, *y2]),
            Self::Polyline { points, closed, .. } => {
                if *closed {
                    points.first().map(|p| [p[0], p[1]])
                } else {
                    points.last().map(|p| [p[0], p[1]])
                }
            }
            Self::Circle { cx, cy, r, .. } => Some([cx + r, *cy]),
            Self::Arc {
                cx, cy, r, end_deg, ..
            } => {
                let rad = end_deg.to_radians();
                Some([cx + r * rad.cos(), cy + r * rad.sin()])
            }
            Self::Pad { cx, cy, .. } => Some([*cx, *cy]),
            Self::Drill {
                cx, cy, slot_end, ..
            } => Some(slot_end.unwrap_or([*cx, *cy])),
            Self::Text { x, y, .. } => Some([*x, *y]),
        }
    }

    fn reverse_in_place(&mut self) {
        match self {
            Self::Line {
                x1,
                y1,
                z1,
                x2,
                y2,
                z2,
                ..
            } => {
                std::mem::swap(x1, x2);
                std::mem::swap(y1, y2);
                std::mem::swap(z1, z2);
            }
            Self::Polyline { points, closed, .. } if !*closed => {
                points.reverse();
            }
            Self::Arc {
                start_deg,
                end_deg,
                ccw,
                ..
            } => {
                std::mem::swap(start_deg, end_deg);
                *ccw = !*ccw;
            }
            _ => {}
        }
    }

    fn path_length(&self) -> f64 {
        match self {
            Self::Line {
                x1,
                y1,
                z1,
                x2,
                y2,
                z2,
                ..
            } => ((x2 - x1).powi(2) + (y2 - y1).powi(2) + (z2 - z1).powi(2)).sqrt(),
            Self::Polyline { points, closed, .. } => {
                if points.len() < 2 {
                    return 0.0;
                }
                let mut sum = 0.0;
                for w in points.windows(2) {
                    let dx = w[1][0] - w[0][0];
                    let dy = w[1][1] - w[0][1];
                    let dz = w[1][2] - w[0][2];
                    sum += (dx * dx + dy * dy + dz * dz).sqrt();
                }
                if *closed
                    && let (Some(a), Some(b)) = (points.last(), points.first())
                {
                    let dx = b[0] - a[0];
                    let dy = b[1] - a[1];
                    let dz = b[2] - a[2];
                    sum += (dx * dx + dy * dy + dz * dz).sqrt();
                }
                sum
            }
            Self::Circle { r, .. } => 2.0 * PI * r.abs(),
            Self::Arc {
                r,
                start_deg,
                end_deg,
                ccw,
                ..
            } => {
                let sweep = arc_sweep_deg(*start_deg, *end_deg, *ccw);
                r.abs() * sweep.to_radians()
            }
            Self::Drill {
                cx, cy, slot_end, ..
            } => slot_end.map_or(0.0, |[ex, ey]| ((ex - cx).powi(2) + (ey - cy).powi(2)).sqrt()),
            Self::Pad { .. } | Self::Text { .. } => 0.0,
        }
    }

    fn feature_size_mm(&self) -> Option<f64> {
        match self {
            Self::Line {
                width_mm, is_rapid, ..
            }
            | Self::Polyline {
                width_mm, is_rapid, ..
            } if !*is_rapid && *width_mm > 0.0 => Some(*width_mm),
            Self::Circle { width_mm, .. } | Self::Arc { width_mm, .. } if *width_mm > 0.0 => {
                Some(*width_mm)
            }
            Self::Pad {
                width_mm,
                height_mm,
                drill_mm,
                ..
            } => {
                let base = width_mm.min(*height_mm);
                let val = drill_mm.map_or(base, |d| if d > 0.0 { base.min(d) } else { base });
                (val > 0.0).then_some(val)
            }
            Self::Drill { diameter_mm, .. } if *diameter_mm > 0.0 => Some(*diameter_mm),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct CadDocument {
    pub(crate) source_format: Format,
    pub(crate) title: Option<String>,
    pub(crate) units: CadUnit,
    pub(crate) tools: Vec<CadTool>,
    pub(crate) entities: Vec<CadEntity>,
    pub(crate) feed_rate_mm_min: f64,
    pub(crate) rapid_rate_mm_min: f64,
    pub(crate) extrude_depth_mm: f64,
}

impl CadDocument {
    fn new(source_format: Format) -> Self {
        Self {
            source_format,
            title: None,
            units: CadUnit::Millimeters,
            tools: Vec::new(),
            entities: Vec::new(),
            feed_rate_mm_min: DEFAULT_FEED_MM_MIN,
            rapid_rate_mm_min: DEFAULT_RAPID_MM_MIN,
            extrude_depth_mm: 1.6,
        }
    }

    fn bounds_xy(&self) -> Option<[f64; 4]> {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;

        let mut push_xy = |x: f64, y: f64| {
            if x.is_finite() && y.is_finite() {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        };

        for e in &self.entities {
            match e {
                CadEntity::Line { x1, y1, x2, y2, .. } => {
                    push_xy(*x1, *y1);
                    push_xy(*x2, *y2);
                }
                CadEntity::Polyline { points, .. } => {
                    for p in points {
                        push_xy(p[0], p[1]);
                    }
                }
                CadEntity::Circle { cx, cy, r, .. } => {
                    let rr = r.abs();
                    push_xy(cx - rr, cy - rr);
                    push_xy(cx + rr, cy + rr);
                }
                CadEntity::Arc {
                    cx,
                    cy,
                    r,
                    start_deg,
                    end_deg,
                    ccw,
                    ..
                } => {
                    for [x, y] in sample_arc(*cx, *cy, *r, *start_deg, *end_deg, *ccw, 24) {
                        push_xy(x, y);
                    }
                }
                CadEntity::Pad {
                    cx,
                    cy,
                    width_mm,
                    height_mm,
                    ..
                } => {
                    let hw = width_mm.abs() * 0.5;
                    let hh = height_mm.abs() * 0.5;
                    push_xy(cx - hw, cy - hh);
                    push_xy(cx + hw, cy + hh);
                }
                CadEntity::Drill {
                    cx,
                    cy,
                    diameter_mm,
                    slot_end,
                    ..
                } => {
                    let r = diameter_mm.abs() * 0.5;
                    push_xy(cx - r, cy - r);
                    push_xy(cx + r, cy + r);
                    if let Some([ex, ey]) = slot_end {
                        push_xy(ex - r, ey - r);
                        push_xy(ex + r, ey + r);
                    }
                }
                CadEntity::Text { x, y, .. } => push_xy(*x, *y),
            }
        }

        if min_x.is_finite() && min_y.is_finite() {
            Some([min_x, min_y, max_x, max_y])
        } else {
            None
        }
    }

    fn bounds_z(&self) -> Option<(f64, f64)> {
        let mut min_z = f64::INFINITY;
        let mut max_z = f64::NEG_INFINITY;
        let mut has_nonzero = false;

        let mut push_z = |z: f64| {
            if z.is_finite() {
                if z.abs() > 1e-6 {
                    has_nonzero = true;
                }
                min_z = min_z.min(z);
                max_z = max_z.max(z);
            }
        };

        for e in &self.entities {
            match e {
                CadEntity::Line { z1, z2, .. } => {
                    push_z(*z1);
                    push_z(*z2);
                }
                CadEntity::Polyline { points, .. } => {
                    for p in points {
                        push_z(p[2]);
                    }
                }
                CadEntity::Circle { z, .. } | CadEntity::Arc { z, .. } => push_z(*z),
                _ => {}
            }
        }

        (has_nonzero && min_z.is_finite()).then_some((min_z, max_z))
    }
}

// ============================================================================
// Public Engine Entrypoints
// ============================================================================

/// Inspects a 2D CAD, PCB, CNC, plotter, or stitch CAM file and populates `AssetInspection::cad`.
pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_cad(format, bytes)?;
    Ok(build_inspection(&doc, format, bytes.len()))
}

/// Applies CAD/CAM/PCB operations and exports to any target in `CAD_EXPORT_TARGETS`.
pub(crate) fn process(
    source_format: Format,
    bytes: &[u8],
    target_format: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_cad(source_format, bytes)?;
    let log = apply_ops(&mut doc, ops)?;
    let out = encode_target(&doc, target_format, quality)?;
    Ok((out, log))
}

/// Combines multiple CAD, PCB, Gerber, Excellon, DXF, or G-Code files into one unified stackup.
pub fn merge_cad(inputs: &[(String, Vec<u8>)], target_format: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec(
            target_format.extension(),
            "merge_cad requires at least one input file",
        ));
    }

    let mut merged = CadDocument::new(target_format);
    let mut seen_tools: BTreeSet<String> = BTreeSet::new();

    for (idx, (name, bytes)) in inputs.iter().enumerate() {
        let hint = Path::new(name);
        let fmt = Format::detect(Some(hint), bytes)?;
        if !fmt.is_cad() {
            return Err(Error::codec(
                fmt.extension(),
                format!("input `{name}` is {fmt}, expected a CAD/PCB/CAM format"),
            ));
        }
        let doc = parse_cad(fmt, bytes)?;
        let stem = hint
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("layer")
            .to_owned();
        if merged.title.is_none() {
            merged.title.clone_from(&doc.title);
        }
        for tool in doc.tools {
            if seen_tools.insert(tool.id.clone()) {
                merged.tools.push(tool);
            }
        }
        for mut entity in doc.entities {
            if merged.entities.len() >= MAX_CAD_ENTITIES {
                break;
            }
            if inputs.len() > 1 && (entity.layer() == "0" || entity.layer() == "Default") {
                entity.set_layer(if stem.is_empty() {
                    format!("Layer_{}", idx + 1)
                } else {
                    stem.clone()
                });
            }
            merged.entities.push(entity);
        }
    }

    if merged.title.is_none() {
        merged.title = Some(format!("Merged CAD Stackup ({} files)", inputs.len()));
    }
    encode_target(&merged, target_format, None)
}

/// Bursts a multi-layer CAD/PCB/CAM file into per-layer files plus an SVG blueprint and JSON BOM.
pub(crate) fn explode_cad(
    format: Format,
    bytes: &[u8],
    stem: &str,
) -> Result<Vec<BundleEntry>> {
    let doc = parse_cad(format, bytes)?;
    let mut by_layer: BTreeMap<String, Vec<CadEntity>> = BTreeMap::new();
    for entity in &doc.entities {
        by_layer
            .entry(entity.layer().to_owned())
            .or_default()
            .push(entity.clone());
    }

    let mut entries = Vec::new();
    let layer_ext = if format == Format::Dst {
        "dxf"
    } else {
        format.extension()
    };
    let layer_fmt = if format == Format::Dst {
        Format::Dxf
    } else {
        format
    };

    for (idx, (layer_name, entities)) in by_layer.into_iter().take(64).enumerate() {
        let single = CadDocument {
            source_format: layer_fmt,
            title: Some(format!("{stem}:{layer_name}")),
            units: doc.units,
            tools: doc.tools.clone(),
            entities,
            feed_rate_mm_min: doc.feed_rate_mm_min,
            rapid_rate_mm_min: doc.rapid_rate_mm_min,
            extrude_depth_mm: doc.extrude_depth_mm,
        };
        let encoded = encode_target(&single, layer_fmt, None)?;
        entries.push(BundleEntry {
            path: format!(
                "{stem}/{:02}_{}.{layer_ext}",
                idx + 1,
                sanitize_piece(&layer_name)
            ),
            input_bytes: bytes.len(),
            bytes: encoded,
            format: layer_fmt.to_string(),
        });
    }

    let svg = render_blueprint_svg(&doc);
    entries.push(BundleEntry {
        path: format!("{stem}/blueprint.svg"),
        input_bytes: bytes.len(),
        bytes: svg.into_bytes(),
        format: "svg".to_owned(),
    });

    let bom = encode_bom_json(&doc);
    entries.push(BundleEntry {
        path: format!("{stem}/manifest.json"),
        input_bytes: bytes.len(),
        bytes: bom.into_bytes(),
        format: "jsondata".to_owned(),
    });

    Ok(entries)
}

// ============================================================================
// Inspection & Manufacturing Metrics
// ============================================================================

#[expect(
    clippy::too_many_lines,
    reason = "computes full CAD/PCB/CAM bounding, cut/rapid travel, DRC min feature, and layer summary"
)]
fn build_inspection(doc: &CadDocument, format: Format, byte_size: usize) -> AssetInspection {
    let mut layer_counts: BTreeMap<String, (usize, f64, usize, usize)> = BTreeMap::new();
    let mut drill_count = 0usize;
    let mut pad_count = 0usize;
    let mut rapid_move_count = 0usize;
    let mut open_contour_count = 0usize;
    let mut cut_length_mm = 0.0f64;
    let mut rapid_length_mm = 0.0f64;
    let mut min_feature_mm: Option<f64> = None;
    let mut prev_end: Option<[f64; 2]> = None;

    for e in &doc.entities {
        let len = e.path_length();
        let entry = layer_counts
            .entry(e.layer().to_owned())
            .or_insert((0, 0.0, 0, 0));
        entry.0 += 1;

        if e.is_rapid() {
            rapid_move_count += 1;
            rapid_length_mm += len;
        } else {
            cut_length_mm += len;
            entry.1 += len;
            if let (Some(prev), Some(start)) = (prev_end, e.start_xy()) {
                let jump = ((start[0] - prev[0]).powi(2) + (start[1] - prev[1]).powi(2)).sqrt();
                if jump > 1e-4 {
                    rapid_length_mm += jump;
                    rapid_move_count += 1;
                }
            }
        }
        if let Some(end) = e.end_xy() {
            prev_end = Some(end);
        }

        match e {
            CadEntity::Drill { .. } => {
                drill_count += 1;
                entry.2 += 1;
            }
            CadEntity::Pad { drill_mm, .. } => {
                pad_count += 1;
                entry.3 += 1;
                if drill_mm.is_some_and(|d| d > 0.0) {
                    drill_count += 1;
                    entry.2 += 1;
                }
            }
            CadEntity::Polyline {
                closed: false,
                is_rapid: false,
                points,
                ..
            } if points.len() >= 2 => {
                open_contour_count += 1;
            }
            _ => {}
        }

        if let Some(feat) = e.feature_size_mm() {
            min_feature_mm = Some(min_feature_mm.map_or(feat, |cur| cur.min(feat)));
        }
    }

    let bbox = doc.bounds_xy();
    let (width_mm, height_mm) = bbox.map_or((0.0, 0.0), |[min_x, min_y, max_x, max_y]| {
        (round3((max_x - min_x).max(0.0)), round3((max_y - min_y).max(0.0)))
    });
    let (min_z_mm, max_z_mm) = match doc.bounds_z() {
        Some((lo, hi)) => (Some(round3(lo)), Some(round3(hi))),
        None => (None, None),
    };

    let feed = doc.feed_rate_mm_min.max(1.0);
    let rapid = doc.rapid_rate_mm_min.max(1.0);
    let estimated_time_secs = round2(
        (cut_length_mm / feed) * 60.0
            + (rapid_length_mm / rapid) * 60.0
            + (drill_count as f64) * 0.45,
    );

    let cad_kind = match format {
        Format::Gcode | Format::Hpgl => "toolpath",
        Format::Gerber | Format::KicadPcb => "pcb",
        Format::Excellon => "drill",
        Format::Dst => "embroidery",
        Format::Step => "step",
        Format::Iges => "iges",
        _ => "drawing",
    };

    let layers: Vec<String> = layer_counts.keys().take(32).cloned().collect();
    let layer_infos: Vec<LayerInfo> = layers
        .iter()
        .map(|name| LayerInfo {
            name: name.clone(),
            visible: true,
            layer_type: cad_kind.to_owned(),
        })
        .collect();

    let preview_layers: Vec<CadLayerPreview> = layer_counts
        .iter()
        .take(12)
        .map(|(name, &(count, cut_len, drills, pads))| {
            let metric = if drills > 0 && pads > 0 {
                format!("{pads} pads, {drills} drills")
            } else if drills > 0 {
                format!("{drills} drills")
            } else if pads > 0 {
                format!("{pads} pads")
            } else if format == Format::Dst {
                format!("{count} stitches")
            } else {
                format!("{cut_len:.1} mm path")
            };
            CadLayerPreview {
                name: name.clone(),
                entity_count: count,
                cut_length_mm: round3(cut_len),
                metric,
            }
        })
        .collect();

    let colors: Vec<String> = layers
        .iter()
        .enumerate()
        .take(8)
        .map(|(i, name)| layer_color_hex(name, i).to_owned())
        .collect();

    let mut info = AssetInspection::new(format, byte_size);
    info.kind = MediaKind::Cad;
    info.layers = layer_infos;
    info.colors = colors;
    info.cad = Some(CadInfo {
        cad_kind: cad_kind.to_owned(),
        units: doc.units.label().to_owned(),
        entity_count: doc.entities.len(),
        layer_count: layer_counts.len(),
        layers,
        tool_count: doc.tools.len(),
        drill_count,
        pad_count,
        rapid_move_count,
        width_mm,
        height_mm,
        min_z_mm,
        max_z_mm,
        bbox: bbox.map(|[a, b, c, d]| [round3(a), round3(b), round3(c), round3(d)]),
        cut_length_mm: round3(cut_length_mm),
        rapid_length_mm: round3(rapid_length_mm),
        estimated_time_secs,
        min_feature_mm: min_feature_mm.map(round4),
        open_contour_count,
        preview_layers,
    });
    info
}

// ============================================================================
// Operations Engine (All 9 CAD/CAM Operations + Optimize)
// ============================================================================

fn apply_ops(doc: &mut CadDocument, ops: &[Operation]) -> Result<Vec<String>> {
    let mut log = Vec::new();
    for op in ops {
        match op {
            Operation::CadScale { factor } => {
                if !factor.is_finite() || *factor <= 0.0 {
                    continue;
                }
                scale_doc(doc, *factor);
                log.push(format!("cad-scale x{factor:.4}"));
            }
            Operation::CadNormalizeOrigin { margin_mm } => {
                if let Some([min_x, min_y, _, _]) = doc.bounds_xy() {
                    let dx = *margin_mm - min_x;
                    let dy = *margin_mm - min_y;
                    translate_doc(doc, dx, dy);
                    log.push(format!(
                        "cad-normalize-origin margin={margin_mm:.2}mm (dx={dx:.2}, dy={dy:.2})"
                    ));
                }
            }
            Operation::CadFilterLayer { pattern, keep } => {
                let glob = compile_glob(pattern)?;
                let needle = pattern.to_ascii_lowercase();
                let before = doc.entities.len();
                doc.entities.retain(|e| {
                    let layer = e.layer();
                    let hit = name_matches_glob(layer, &glob)
                        || layer.to_ascii_lowercase().contains(&needle);
                    if *keep { hit } else { !hit }
                });
                let after = doc.entities.len();
                log.push(format!(
                    "cad-filter-layer pattern='{pattern}' keep={keep} ({before}->{after})"
                ));
            }
            Operation::CadFlattenLayers { layer_name } => {
                let target = if layer_name.trim().is_empty() {
                    "0".to_owned()
                } else {
                    layer_name.trim().to_owned()
                };
                for e in &mut doc.entities {
                    e.set_layer(target.clone());
                }
                log.push(format!("cad-flatten-layers -> '{target}'"));
            }
            Operation::CadOptimizeToolpath => {
                let (before_rapid, after_rapid) = optimize_toolpath_tsp(doc);
                log.push(format!(
                    "cad-optimize-toolpath rapid {before_rapid:.1}mm -> {after_rapid:.1}mm"
                ));
            }
            Operation::CadSimplify { tolerance_mm } => {
                let (before_pts, after_pts) = simplify_doc(doc, *tolerance_mm);
                log.push(format!(
                    "cad-simplify tol={tolerance_mm:.3}mm ({before_pts}->{after_pts} pts)"
                ));
            }
            Operation::CadOffset { distance_mm } => {
                let count = offset_doc(doc, *distance_mm);
                log.push(format!(
                    "cad-offset {distance_mm:+.3}mm ({count} contours)"
                ));
            }
            Operation::CadPanelize {
                cols,
                rows,
                spacing_mm,
            } => {
                let before = doc.entities.len();
                panelize_doc(doc, *cols, *rows, *spacing_mm);
                log.push(format!(
                    "cad-panelize {cols}x{rows} gap={spacing_mm:.1}mm ({before}->{} entities)",
                    doc.entities.len()
                ));
            }
            Operation::CadExtrude { depth_mm } => {
                doc.extrude_depth_mm = *depth_mm;
                log.push(format!("cad-extrude depth={depth_mm:.2}mm"));
            }
            Operation::CadMirror { axis } => {
                let horiz = !axis.trim().eq_ignore_ascii_case("y");
                mirror_doc(doc, horiz);
                log.push(format!("cad-mirror axis={}", if horiz { "x" } else { "y" }));
            }
            Operation::CadRotate { angle_deg } => {
                rotate_doc(doc, *angle_deg);
                log.push(format!("cad-rotate {angle_deg:.1}deg"));
            }
            Operation::Optimize => {
                let _ = simplify_doc(doc, 0.02);
                let _ = optimize_toolpath_tsp(doc);
                log.push("optimize cad toolpath & geometry".to_owned());
            }
            _ => {}
        }
    }
    Ok(log)
}

fn scale_doc(doc: &mut CadDocument, factor: f64) {
    for tool in &mut doc.tools {
        tool.diameter_mm *= factor;
    }
    for e in &mut doc.entities {
        match e {
            CadEntity::Line {
                x1,
                y1,
                z1,
                x2,
                y2,
                z2,
                width_mm,
                ..
            } => {
                *x1 *= factor;
                *y1 *= factor;
                *z1 *= factor;
                *x2 *= factor;
                *y2 *= factor;
                *z2 *= factor;
                *width_mm *= factor;
            }
            CadEntity::Polyline {
                points, width_mm, ..
            } => {
                for p in points {
                    p[0] *= factor;
                    p[1] *= factor;
                    p[2] *= factor;
                }
                *width_mm *= factor;
            }
            CadEntity::Circle {
                cx,
                cy,
                z,
                r,
                width_mm,
                ..
            }
            | CadEntity::Arc {
                cx,
                cy,
                z,
                r,
                width_mm,
                ..
            } => {
                *cx *= factor;
                *cy *= factor;
                *z *= factor;
                *r *= factor;
                *width_mm *= factor;
            }
            CadEntity::Pad {
                cx,
                cy,
                width_mm,
                height_mm,
                drill_mm,
                ..
            } => {
                *cx *= factor;
                *cy *= factor;
                *width_mm *= factor;
                *height_mm *= factor;
                if let Some(d) = drill_mm {
                    *d *= factor;
                }
            }
            CadEntity::Drill {
                cx,
                cy,
                diameter_mm,
                slot_end,
                ..
            } => {
                *cx *= factor;
                *cy *= factor;
                *diameter_mm *= factor;
                if let Some(end) = slot_end {
                    end[0] *= factor;
                    end[1] *= factor;
                }
            }
            CadEntity::Text {
                x, y, height_mm, ..
            } => {
                *x *= factor;
                *y *= factor;
                *height_mm *= factor;
            }
        }
    }
}

fn translate_doc(doc: &mut CadDocument, dx: f64, dy: f64) {
    for e in &mut doc.entities {
        match e {
            CadEntity::Line { x1, y1, x2, y2, .. } => {
                *x1 += dx;
                *y1 += dy;
                *x2 += dx;
                *y2 += dy;
            }
            CadEntity::Polyline { points, .. } => {
                for p in points {
                    p[0] += dx;
                    p[1] += dy;
                }
            }
            CadEntity::Circle { cx, cy, .. }
            | CadEntity::Arc { cx, cy, .. }
            | CadEntity::Pad { cx, cy, .. } => {
                *cx += dx;
                *cy += dy;
            }
            CadEntity::Drill {
                cx, cy, slot_end, ..
            } => {
                *cx += dx;
                *cy += dy;
                if let Some(end) = slot_end {
                    end[0] += dx;
                    end[1] += dy;
                }
            }
            CadEntity::Text { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
        }
    }
}

fn total_inter_entity_rapid(entities: &[CadEntity]) -> f64 {
    let mut sum = 0.0;
    let mut prev: Option<[f64; 2]> = None;
    for e in entities {
        if e.is_rapid() {
            sum += e.path_length();
        } else if let (Some(p), Some(s)) = (prev, e.start_xy()) {
            sum += ((s[0] - p[0]).powi(2) + (s[1] - p[1]).powi(2)).sqrt();
        }
        if let Some(end) = e.end_xy() {
            prev = Some(end);
        }
    }
    sum
}

/// Greedy nearest-neighbor TSP reordering of cutting entities with open-path reversal.
fn optimize_toolpath_tsp(doc: &mut CadDocument) -> (f64, f64) {
    let before = total_inter_entity_rapid(&doc.entities);
    // Drop explicit rapid-only connectors (they will be regenerated cleanly on output).
    let mut remaining: Vec<CadEntity> = doc
        .entities
        .drain(..)
        .filter(|e| !e.is_rapid())
        .collect();
    if remaining.len() <= 2 {
        doc.entities = remaining;
        let after = total_inter_entity_rapid(&doc.entities);
        return (before, after);
    }

    let mut ordered = Vec::with_capacity(remaining.len());
    let mut cur = [0.0f64, 0.0f64];

    // Pick closest entity to origin first.
    while !remaining.is_empty() {
        let mut best_idx = 0usize;
        let mut best_dist = f64::INFINITY;
        let mut best_reverse = false;

        for (i, e) in remaining.iter().enumerate() {
            if let Some(s) = e.start_xy() {
                let d = (s[0] - cur[0]).hypot(s[1] - cur[1]);
                if d < best_dist {
                    best_dist = d;
                    best_idx = i;
                    best_reverse = false;
                }
            }
            let reversible = matches!(
                e,
                CadEntity::Line { .. }
                    | CadEntity::Polyline { closed: false, .. }
                    | CadEntity::Arc { .. }
            );
            if reversible && let Some(end) = e.end_xy() {
                let d = (end[0] - cur[0]).hypot(end[1] - cur[1]);
                if d < best_dist {
                    best_dist = d;
                    best_idx = i;
                    best_reverse = true;
                }
            }
        }

        let mut next = remaining.swap_remove(best_idx);
        if best_reverse {
            next.reverse_in_place();
        }
        if let Some(end) = next.end_xy() {
            cur = end;
        }
        ordered.push(next);
    }

    doc.entities = ordered;
    // Bounded 2-opt local refinement to eliminate crossing rapid moves.
    let n = doc.entities.len();
    if (4..=512).contains(&n) {
        let mut improved = true;
        let mut passes = 0usize;
        while improved && passes < 6 {
            improved = false;
            passes += 1;
            for i in 0..(n - 2) {
                for j in (i + 2)..n {
                    let before_seg = rapid_gap(&doc.entities, i, j);
                    doc.entities[i + 1..=j].reverse();
                    for item in &mut doc.entities[i + 1..=j] {
                        item.reverse_in_place();
                    }
                    let after_seg = rapid_gap(&doc.entities, i, j);
                    if after_seg + 1e-4 < before_seg {
                        improved = true;
                    } else {
                        for item in &mut doc.entities[i + 1..=j] {
                            item.reverse_in_place();
                        }
                        doc.entities[i + 1..=j].reverse();
                    }
                }
            }
        }
    }
    let after = total_inter_entity_rapid(&doc.entities);
    (before, after)
}

fn rapid_gap(entities: &[CadEntity], i: usize, j: usize) -> f64 {
    let mut d = 0.0;
    if let (Some(a), Some(b)) = (entities[i].end_xy(), entities[i + 1].start_xy()) {
        d += (b[0] - a[0]).hypot(b[1] - a[1]);
    }
    if j + 1 < entities.len()
        && let (Some(a), Some(b)) = (entities[j].end_xy(), entities[j + 1].start_xy())
    {
        d += (b[0] - a[0]).hypot(b[1] - a[1]);
    }
    d
}

fn mirror_doc(doc: &mut CadDocument, horizontal_x: bool) {
    let Some([min_x, min_y, max_x, max_y]) = doc.bounds_xy() else {
        return;
    };
    let center_x = f64::midpoint(min_x, max_x);
    let center_y = f64::midpoint(min_y, max_y);
    let mx = |x: f64| if horizontal_x { 2.0 * center_x - x } else { x };
    let my = |y: f64| if horizontal_x { y } else { 2.0 * center_y - y };

    for e in &mut doc.entities {
        match e {
            CadEntity::Line { x1, y1, x2, y2, .. } => {
                *x1 = mx(*x1);
                *y1 = my(*y1);
                *x2 = mx(*x2);
                *y2 = my(*y2);
            }
            CadEntity::Polyline { points, .. } => {
                for p in points {
                    p[0] = mx(p[0]);
                    p[1] = my(p[1]);
                }
            }
            CadEntity::Circle { cx, cy, .. } | CadEntity::Pad { cx, cy, .. } => {
                *cx = mx(*cx);
                *cy = my(*cy);
            }
            CadEntity::Arc {
                cx,
                cy,
                start_deg,
                end_deg,
                ccw,
                ..
            } => {
                *cx = mx(*cx);
                *cy = my(*cy);
                if horizontal_x {
                    *start_deg = (180.0 - *start_deg).rem_euclid(360.0);
                    *end_deg = (180.0 - *end_deg).rem_euclid(360.0);
                } else {
                    *start_deg = (-*start_deg).rem_euclid(360.0);
                    *end_deg = (-*end_deg).rem_euclid(360.0);
                }
                *ccw = !*ccw;
            }
            CadEntity::Drill {
                cx, cy, slot_end, ..
            } => {
                *cx = mx(*cx);
                *cy = my(*cy);
                if let Some(end) = slot_end {
                    end[0] = mx(end[0]);
                    end[1] = my(end[1]);
                }
            }
            CadEntity::Text { x, y, .. } => {
                *x = mx(*x);
                *y = my(*y);
            }
        }
    }
}

fn rotate_doc(doc: &mut CadDocument, angle_deg: f64) {
    let Some([min_x, min_y, max_x, max_y]) = doc.bounds_xy() else {
        return;
    };
    let center_x = f64::midpoint(min_x, max_x);
    let center_y = f64::midpoint(min_y, max_y);
    let (sin_a, cos_a) = angle_deg.to_radians().sin_cos();
    let rot_xy = |x: f64, y: f64| -> (f64, f64) {
        let dx = x - center_x;
        let dy = y - center_y;
        (center_x + dx * cos_a - dy * sin_a, center_y + dx * sin_a + dy * cos_a)
    };
    let quarter_swap = (angle_deg.rem_euclid(180.0) - 90.0).abs() < 1e-3;

    for e in &mut doc.entities {
        match e {
            CadEntity::Line { x1, y1, x2, y2, .. } => {
                (*x1, *y1) = rot_xy(*x1, *y1);
                (*x2, *y2) = rot_xy(*x2, *y2);
            }
            CadEntity::Polyline { points, .. } => {
                for p in points {
                    (p[0], p[1]) = rot_xy(p[0], p[1]);
                }
            }
            CadEntity::Circle { cx, cy, .. } => {
                (*cx, *cy) = rot_xy(*cx, *cy);
            }
            CadEntity::Arc {
                cx,
                cy,
                start_deg,
                end_deg,
                ..
            } => {
                (*cx, *cy) = rot_xy(*cx, *cy);
                *start_deg = (*start_deg + angle_deg).rem_euclid(360.0);
                *end_deg = (*end_deg + angle_deg).rem_euclid(360.0);
            }
            CadEntity::Pad {
                cx,
                cy,
                width_mm,
                height_mm,
                ..
            } => {
                (*cx, *cy) = rot_xy(*cx, *cy);
                if quarter_swap {
                    std::mem::swap(width_mm, height_mm);
                }
            }
            CadEntity::Drill {
                cx, cy, slot_end, ..
            } => {
                (*cx, *cy) = rot_xy(*cx, *cy);
                if let Some(end) = slot_end {
                    (end[0], end[1]) = rot_xy(end[0], end[1]);
                }
            }
            CadEntity::Text { x, y, .. } => {
                (*x, *y) = rot_xy(*x, *y);
            }
        }
    }
}

fn simplify_doc(doc: &mut CadDocument, tolerance_mm: f64) -> (usize, usize) {
    let mut before_pts = 0usize;
    let mut after_pts = 0usize;

    doc.entities.retain_mut(|e| match e {
        CadEntity::Line {
            x1, y1, x2, y2, ..
        } => {
            before_pts += 2;
            let keep = (*x2 - *x1).hypot(*y2 - *y1) > 1e-6;
            if keep {
                after_pts += 2;
            }
            keep
        }
        CadEntity::Polyline { points, closed, .. } => {
            before_pts += points.len();
            if points.len() <= 2 {
                after_pts += points.len();
                return points.len() >= 2;
            }
            let simplified = rdp_3d(points, tolerance_mm);
            let min_req = if *closed { 3 } else { 2 };
            if simplified.len() >= min_req {
                *points = simplified;
            }
            after_pts += points.len();
            points.len() >= 2
        }
        _ => true,
    });

    (before_pts, after_pts)
}

fn rdp_3d(pts: &[[f64; 3]], eps: f64) -> Vec<[f64; 3]> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let a = pts[0];
    let b = pts[pts.len() - 1];
    let mut max_d = 0.0f64;
    let mut max_idx = 0usize;

    for (i, p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d = point_segment_dist_2d(p[0], p[1], a[0], a[1], b[0], b[1]);
        if d > max_d {
            max_d = d;
            max_idx = i;
        }
    }

    if max_d > eps {
        let mut left = rdp_3d(&pts[..=max_idx], eps);
        let right = rdp_3d(&pts[max_idx..], eps);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![a, b]
    }
}

fn point_segment_dist_2d(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let dx = bx - ax;
    let dy = by - ay;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1e-12 {
        return (px - ax).hypot(py - ay);
    }
    let t = (((px - ax) * dx + (py - ay) * dy) / len_sq).clamp(0.0, 1.0);
    let proj_x = ax + t * dx;
    let proj_y = ay + t * dy;
    (px - proj_x).hypot(py - proj_y)
}

/// Applies kerf / cutter-radius offset to circles, arcs, and closed polylines.
fn offset_doc(doc: &mut CadDocument, distance_mm: f64) -> usize {
    let mut count = 0usize;
    for e in &mut doc.entities {
        match e {
            CadEntity::Circle { r, .. } | CadEntity::Arc { r, .. } => {
                *r = (*r + distance_mm).max(0.05);
                count += 1;
            }
            CadEntity::Polyline {
                points,
                closed: true,
                ..
            } if points.len() >= 3 => {
                // Compute signed area to orient outward normal consistently.
                let mut area2 = 0.0;
                for i in 0..points.len() {
                    let p0 = points[i];
                    let p1 = points[(i + 1) % points.len()];
                    area2 += p0[0] * p1[1] - p1[0] * p0[1];
                }
                let sign = if area2 >= 0.0 { 1.0 } else { -1.0 };
                let n = points.len();
                let mut next = Vec::with_capacity(n);
                for i in 0..n {
                    let prev = points[(i + n - 1) % n];
                    let curr = points[i];
                    let after = points[(i + 1) % n];
                    let e1x = curr[0] - prev[0];
                    let e1y = curr[1] - prev[1];
                    let l1 = e1x.hypot(e1y).max(1e-9);
                    let n1x = sign * (e1y / l1);
                    let n1y = sign * (-e1x / l1);

                    let e2x = after[0] - curr[0];
                    let e2y = after[1] - curr[1];
                    let l2 = e2x.hypot(e2y).max(1e-9);
                    let n2x = sign * (e2y / l2);
                    let n2y = sign * (-e2x / l2);

                    let mut bx = n1x + n2x;
                    let mut by = n1y + n2y;
                    let bl = bx.hypot(by);
                    if bl > 1e-6 {
                        bx /= bl;
                        by /= bl;
                        let cos_half = (bx * n1x + by * n1y).max(0.35);
                        let miter = distance_mm / cos_half;
                        next.push([curr[0] + bx * miter, curr[1] + by * miter, curr[2]]);
                    } else {
                        next.push([
                            curr[0] + n1x * distance_mm,
                            curr[1] + n1y * distance_mm,
                            curr[2],
                        ]);
                    }
                }
                *points = next;
                count += 1;
            }
            _ => {}
        }
    }
    count
}

fn panelize_doc(doc: &mut CadDocument, cols: usize, rows: usize, spacing_mm: f64) {
    if cols <= 1 && rows <= 1 {
        return;
    }
    let Some([min_x, min_y, max_x, max_y]) = doc.bounds_xy() else {
        return;
    };
    let step_x = (max_x - min_x).max(1.0) + spacing_mm;
    let step_y = (max_y - min_y).max(1.0) + spacing_mm;
    let base = doc.entities.clone();
    let mut paneled = Vec::with_capacity((base.len() * cols * rows).min(MAX_CAD_ENTITIES));

    for r in 0..rows {
        for c in 0..cols {
            let ox = (c as f64) * step_x;
            let oy = (r as f64) * step_y;
            for entity in &base {
                if paneled.len() >= MAX_CAD_ENTITIES {
                    break;
                }
                let mut clone = entity.clone();
                shift_entity(&mut clone, ox, oy);
                paneled.push(clone);
            }
        }
    }
    doc.entities = paneled;
}

fn shift_entity(e: &mut CadEntity, dx: f64, dy: f64) {
    match e {
        CadEntity::Line { x1, y1, x2, y2, .. } => {
            *x1 += dx;
            *y1 += dy;
            *x2 += dx;
            *y2 += dy;
        }
        CadEntity::Polyline { points, .. } => {
            for p in points {
                p[0] += dx;
                p[1] += dy;
            }
        }
        CadEntity::Circle { cx, cy, .. }
        | CadEntity::Arc { cx, cy, .. }
        | CadEntity::Pad { cx, cy, .. } => {
            *cx += dx;
            *cy += dy;
        }
        CadEntity::Drill {
            cx, cy, slot_end, ..
        } => {
            *cx += dx;
            *cy += dy;
            if let Some(end) = slot_end {
                end[0] += dx;
                end[1] += dy;
            }
        }
        CadEntity::Text { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
    }
}

// ============================================================================
// Parsers (All 9 CAD, PCB & CAM Formats)
// ============================================================================

fn parse_cad(format: Format, bytes: &[u8]) -> Result<CadDocument> {
    if format == Format::Dst {
        return parse_dst(bytes);
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec(format.extension(), format!("invalid UTF-8 CAD text: {e}")))?;
    let trimmed = text.trim_start_matches('\u{feff}');
    match format {
        Format::Dxf => parse_dxf(trimmed),
        Format::Gcode => parse_gcode(trimmed),
        Format::Hpgl => parse_hpgl(trimmed),
        Format::Gerber => parse_gerber(trimmed),
        Format::Excellon => parse_excellon(trimmed),
        Format::KicadPcb => parse_kicad_pcb(trimmed),
        Format::Step => parse_step(trimmed),
        Format::Iges => parse_iges(trimmed),
        other => Err(Error::codec(
            other.extension(),
            format!("not a CAD/PCB/CAM format: {other}"),
        )),
    }
}

/// Parses ASCII `AutoCAD` DXF (HEADER `$INSUNITS` + ENTITIES section).
#[expect(
    clippy::too_many_lines,
    reason = "parses all primary 2D DXF entities in a single pair-streaming pass"
)]
fn parse_dxf(text: &str) -> Result<CadDocument> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut pairs: Vec<(i32, &str)> = Vec::with_capacity(lines.len() / 2);
    let mut line_idx = 0usize;
    while line_idx + 1 < lines.len() {
        if let Ok(code) = lines[line_idx].parse::<i32>() {
            pairs.push((code, lines[line_idx + 1]));
            line_idx += 2;
        } else {
            line_idx += 1;
        }
    }

    let mut doc = CadDocument::new(Format::Dxf);
    let mut unit_scale = 1.0f64;

    // Scan HEADER for $INSUNITS (1=in, 4=mm)
    for w in pairs.windows(2) {
        if w[0].0 == 9 && w[0].1.eq_ignore_ascii_case("$INSUNITS") && w[1].0 == 70 {
            if w[1].1 == "1" {
                doc.units = CadUnit::Inches;
                unit_scale = MM_PER_INCH;
            } else {
                doc.units = CadUnit::Millimeters;
                unit_scale = 1.0;
            }
        }
    }

    // Walk BLOCKS and ENTITIES sections
    let mut blocks: BTreeMap<String, (f64, f64, Vec<CadEntity>)> = BTreeMap::new();
    let mut active_block: Option<(String, f64, f64, Vec<CadEntity>)> = None;
    let mut idx = 0usize;
    while idx < pairs.len() && doc.entities.len() < MAX_CAD_ENTITIES {
        if pairs[idx].0 != 0 {
            idx += 1;
            continue;
        }
        let kind = pairs[idx].1.to_ascii_uppercase();
        idx += 1;
        if kind == "BLOCK" {
            let mut bname = String::new();
            let (mut bx, mut by) = (0.0, 0.0);
            while idx < pairs.len() && pairs[idx].0 != 0 {
                match pairs[idx].0 {
                    2 => pairs[idx].1.clone_into(&mut bname),
                    10 => bx = pairs[idx].1.parse().unwrap_or(0.0) * unit_scale,
                    20 => by = pairs[idx].1.parse().unwrap_or(0.0) * unit_scale,
                    _ => {}
                }
                idx += 1;
            }
            active_block = Some((bname, bx, by, Vec::new()));
            continue;
        }
        if kind == "ENDBLK" {
            if let Some((bname, bx, by, ents)) = active_block.take()
                && !bname.is_empty()
            {
                blocks.insert(bname, (bx, by, ents));
            }
            while idx < pairs.len() && pairs[idx].0 != 0 {
                idx += 1;
            }
            continue;
        }
        let target_vec: &mut Vec<CadEntity> = match &mut active_block {
            Some((_, _, _, ents)) => ents,
            None => &mut doc.entities,
        };
        match kind.as_str() {
            "LINE" => {
                let mut layer = "0".to_owned();
                let (mut x1, mut y1, mut z1) = (0.0, 0.0, 0.0);
                let (mut x2, mut y2, mut z2) = (0.0, 0.0, 0.0);
                while idx < pairs.len() && pairs[idx].0 != 0 {
                    let (c, v) = pairs[idx];
                    match c {
                        8 => v.clone_into(&mut layer),
                        10 => x1 = v.parse().unwrap_or(0.0) * unit_scale,
                        20 => y1 = v.parse().unwrap_or(0.0) * unit_scale,
                        30 => z1 = v.parse().unwrap_or(0.0) * unit_scale,
                        11 => x2 = v.parse().unwrap_or(0.0) * unit_scale,
                        21 => y2 = v.parse().unwrap_or(0.0) * unit_scale,
                        31 => z2 = v.parse().unwrap_or(0.0) * unit_scale,
                        _ => {}
                    }
                    idx += 1;
                }
                target_vec.push(CadEntity::Line {
                    x1,
                    y1,
                    z1,
                    x2,
                    y2,
                    z2,
                    layer,
                    width_mm: 0.25,
                    is_rapid: false,
                });
            }
            "LWPOLYLINE" => {
                let mut layer = "0".to_owned();
                let mut closed = false;
                let mut points: Vec<[f64; 3]> = Vec::new();
                let mut cur_x: Option<f64> = None;
                let mut cur_z = 0.0f64;
                while idx < pairs.len() && pairs[idx].0 != 0 {
                    let (c, v) = pairs[idx];
                    match c {
                        8 => v.clone_into(&mut layer),
                        70 => closed = (v.parse::<i32>().unwrap_or(0) & 1) != 0,
                        38 => cur_z = v.parse().unwrap_or(0.0) * unit_scale,
                        10 => cur_x = Some(v.parse().unwrap_or(0.0) * unit_scale),
                        20 => {
                            if let Some(x) = cur_x.take()
                                && points.len() < MAX_POLYLINE_POINTS
                            {
                                let y = v.parse().unwrap_or(0.0) * unit_scale;
                                points.push([x, y, cur_z]);
                            }
                        }
                        _ => {}
                    }
                    idx += 1;
                }
                if points.len() >= 2 {
                    target_vec.push(CadEntity::Polyline {
                        points,
                        closed,
                        layer,
                        width_mm: 0.25,
                        is_rapid: false,
                        is_filled: false,
                    });
                }
            }
            "POLYLINE" => {
                let mut layer = "0".to_owned();
                let mut closed = false;
                while idx < pairs.len() && pairs[idx].0 != 0 {
                    let (c, v) = pairs[idx];
                    match c {
                        8 => v.clone_into(&mut layer),
                        70 => closed = (v.parse::<i32>().unwrap_or(0) & 1) != 0,
                        _ => {}
                    }
                    idx += 1;
                }
                let mut points = Vec::new();
                while idx < pairs.len() {
                    if pairs[idx].0 == 0 && pairs[idx].1.eq_ignore_ascii_case("VERTEX") {
                        idx += 1;
                        let (mut vx, mut vy, mut vz) = (0.0, 0.0, 0.0);
                        while idx < pairs.len() && pairs[idx].0 != 0 {
                            match pairs[idx].0 {
                                10 => vx = pairs[idx].1.parse().unwrap_or(0.0) * unit_scale,
                                20 => vy = pairs[idx].1.parse().unwrap_or(0.0) * unit_scale,
                                30 => vz = pairs[idx].1.parse().unwrap_or(0.0) * unit_scale,
                                _ => {}
                            }
                            idx += 1;
                        }
                        if points.len() < MAX_POLYLINE_POINTS {
                            points.push([vx, vy, vz]);
                        }
                    } else if pairs[idx].0 == 0 && pairs[idx].1.eq_ignore_ascii_case("SEQEND") {
                        idx += 1;
                        break;
                    } else {
                        break;
                    }
                }
                if points.len() >= 2 {
                    target_vec.push(CadEntity::Polyline {
                        points,
                        closed,
                        layer,
                        width_mm: 0.25,
                        is_rapid: false,
                        is_filled: false,
                    });
                }
            }
            "CIRCLE" => {
                let mut layer = "0".to_owned();
                let (mut cx, mut cy, mut z, mut r) = (0.0, 0.0, 0.0, 1.0);
                while idx < pairs.len() && pairs[idx].0 != 0 {
                    let (c, v) = pairs[idx];
                    match c {
                        8 => v.clone_into(&mut layer),
                        10 => cx = v.parse().unwrap_or(0.0) * unit_scale,
                        20 => cy = v.parse().unwrap_or(0.0) * unit_scale,
                        30 => z = v.parse().unwrap_or(0.0) * unit_scale,
                        40 => r = v.parse().unwrap_or(1.0) * unit_scale,
                        _ => {}
                    }
                    idx += 1;
                }
                if r > 0.0 {
                    target_vec.push(CadEntity::Circle {
                        cx,
                        cy,
                        z,
                        r,
                        layer,
                        width_mm: 0.25,
                        is_filled: false,
                    });
                }
            }
            "ARC" => {
                let mut layer = "0".to_owned();
                let (mut cx, mut cy, mut z, mut r, mut a0, mut a1) =
                    (0.0, 0.0, 0.0, 1.0, 0.0, 180.0);
                while idx < pairs.len() && pairs[idx].0 != 0 {
                    let (c, v) = pairs[idx];
                    match c {
                        8 => v.clone_into(&mut layer),
                        10 => cx = v.parse().unwrap_or(0.0) * unit_scale,
                        20 => cy = v.parse().unwrap_or(0.0) * unit_scale,
                        30 => z = v.parse().unwrap_or(0.0) * unit_scale,
                        40 => r = v.parse().unwrap_or(1.0) * unit_scale,
                        50 => a0 = v.parse().unwrap_or(0.0),
                        51 => a1 = v.parse().unwrap_or(180.0),
                        _ => {}
                    }
                    idx += 1;
                }
                if r > 0.0 {
                    target_vec.push(CadEntity::Arc {
                        cx,
                        cy,
                        z,
                        r,
                        start_deg: a0,
                        end_deg: a1,
                        ccw: true,
                        layer,
                        width_mm: 0.25,
                    });
                }
            }
            "ELLIPSE" => {
                let mut layer = "0".to_owned();
                let (mut cx, mut cy, mut cz) = (0.0, 0.0, 0.0);
                let (mut mx, mut my) = (1.0, 0.0);
                let mut ratio = 0.5f64;
                let mut t0 = 0.0f64;
                let mut t1 = 2.0 * PI;
                while idx < pairs.len() && pairs[idx].0 != 0 {
                    let (c, v) = pairs[idx];
                    match c {
                        8 => v.clone_into(&mut layer),
                        10 => cx = v.parse().unwrap_or(0.0) * unit_scale,
                        20 => cy = v.parse().unwrap_or(0.0) * unit_scale,
                        30 => cz = v.parse().unwrap_or(0.0) * unit_scale,
                        11 => mx = v.parse().unwrap_or(1.0) * unit_scale,
                        21 => my = v.parse().unwrap_or(0.0) * unit_scale,
                        40 => ratio = v.parse::<f64>().unwrap_or(0.5).clamp(0.01, 10.0),
                        41 => t0 = v.parse().unwrap_or(0.0),
                        42 => t1 = v.parse().unwrap_or(2.0 * PI),
                        _ => {}
                    }
                    idx += 1;
                }
                let major = mx.hypot(my);
                if major > 1e-5 {
                    let rot = my.atan2(mx);
                    let (sin_r, cos_r) = rot.sin_cos();
                    let minor = major * ratio;
                    let sweep = if (t1 - t0).abs() < 1e-6 {
                        2.0 * PI
                    } else {
                        t1 - t0
                    };
                    let closed = (sweep.abs() - 2.0 * PI).abs() < 0.02;
                    let steps = 32usize;
                    let mut pts = Vec::with_capacity(steps + 1);
                    let end_step = if closed { steps } else { steps + 1 };
                    for k in 0..end_step {
                        let ang = t0 + sweep * (k as f64 / steps as f64);
                        let lx = major * ang.cos();
                        let ly = minor * ang.sin();
                        pts.push([
                            cx + lx * cos_r - ly * sin_r,
                            cy + lx * sin_r + ly * cos_r,
                            cz,
                        ]);
                    }
                    target_vec.push(CadEntity::Polyline {
                        points: pts,
                        closed,
                        layer,
                        width_mm: 0.25,
                        is_rapid: false,
                        is_filled: false,
                    });
                }
            }
            "INSERT" => {
                let mut layer = String::new();
                let mut bname = String::new();
                let (mut ix, mut iy) = (0.0, 0.0);
                let (mut sx, mut sy) = (1.0, 1.0);
                let mut rot_deg = 0.0f64;
                while idx < pairs.len() && pairs[idx].0 != 0 {
                    match pairs[idx].0 {
                        2 => pairs[idx].1.clone_into(&mut bname),
                        8 => pairs[idx].1.clone_into(&mut layer),
                        10 => ix = pairs[idx].1.parse().unwrap_or(0.0) * unit_scale,
                        20 => iy = pairs[idx].1.parse().unwrap_or(0.0) * unit_scale,
                        41 => sx = pairs[idx].1.parse().unwrap_or(1.0),
                        42 => sy = pairs[idx].1.parse().unwrap_or(1.0),
                        50 => rot_deg = pairs[idx].1.parse().unwrap_or(0.0),
                        _ => {}
                    }
                    idx += 1;
                }
                if let Some((bx, by, block_ents)) = blocks.get(&bname) {
                    let (sin_r, cos_r) = rot_deg.to_radians().sin_cos();
                    let xform = |x: f64, y: f64| -> (f64, f64) {
                        let lx = (x - *bx) * sx;
                        let ly = (y - *by) * sy;
                        (ix + lx * cos_r - ly * sin_r, iy + lx * sin_r + ly * cos_r)
                    };
                    let r_scale = sx.abs().midpoint(sy.abs()).max(1e-4);
                    for proto in block_ents {
                        if target_vec.len() >= MAX_CAD_ENTITIES {
                            break;
                        }
                        let mut inst = proto.clone();
                        if !layer.is_empty() && inst.layer() == "0" {
                            inst.set_layer(layer.clone());
                        }
                        match &mut inst {
                            CadEntity::Line { x1, y1, x2, y2, .. } => {
                                (*x1, *y1) = xform(*x1, *y1);
                                (*x2, *y2) = xform(*x2, *y2);
                            }
                            CadEntity::Polyline { points, .. } => {
                                for p in points {
                                    (p[0], p[1]) = xform(p[0], p[1]);
                                }
                            }
                            CadEntity::Circle { cx, cy, r, .. } => {
                                (*cx, *cy) = xform(*cx, *cy);
                                *r *= r_scale;
                            }
                            CadEntity::Arc {
                                cx,
                                cy,
                                r,
                                start_deg,
                                end_deg,
                                ..
                            } => {
                                (*cx, *cy) = xform(*cx, *cy);
                                *r *= r_scale;
                                *start_deg = (*start_deg + rot_deg).rem_euclid(360.0);
                                *end_deg = (*end_deg + rot_deg).rem_euclid(360.0);
                            }
                            CadEntity::Drill { cx, cy, .. } | CadEntity::Pad { cx, cy, .. } => {
                                (*cx, *cy) = xform(*cx, *cy);
                            }
                            CadEntity::Text { x, y, .. } => {
                                (*x, *y) = xform(*x, *y);
                            }
                        }
                        target_vec.push(inst);
                    }
                }
            }
            "SPLINE" => {
                let mut layer = "0".to_owned();
                let mut points = Vec::new();
                let mut cur_x: Option<f64> = None;
                while idx < pairs.len() && pairs[idx].0 != 0 {
                    let (c, v) = pairs[idx];
                    match c {
                        8 => v.clone_into(&mut layer),
                        10 => cur_x = Some(v.parse().unwrap_or(0.0) * unit_scale),
                        20 => {
                            if let Some(x) = cur_x.take()
                                && points.len() < MAX_POLYLINE_POINTS
                            {
                                points.push([x, v.parse().unwrap_or(0.0) * unit_scale, 0.0]);
                            }
                        }
                        _ => {}
                    }
                    idx += 1;
                }
                if points.len() >= 2 {
                    target_vec.push(CadEntity::Polyline {
                        points,
                        closed: false,
                        layer,
                        width_mm: 0.25,
                        is_rapid: false,
                        is_filled: false,
                    });
                }
            }
            "POINT" => {
                let mut layer = "0".to_owned();
                let (mut x, mut y) = (0.0, 0.0);
                while idx < pairs.len() && pairs[idx].0 != 0 {
                    match pairs[idx].0 {
                        8 => pairs[idx].1.clone_into(&mut layer),
                        10 => x = pairs[idx].1.parse().unwrap_or(0.0) * unit_scale,
                        20 => y = pairs[idx].1.parse().unwrap_or(0.0) * unit_scale,
                        _ => {}
                    }
                    idx += 1;
                }
                target_vec.push(CadEntity::Drill {
                    cx: x,
                    cy: y,
                    diameter_mm: 0.5,
                    tool_id: "P1".to_owned(),
                    layer,
                    slot_end: None,
                });
            }
            "TEXT" | "MTEXT" => {
                let mut layer = "0".to_owned();
                let (mut x, mut y, mut h) = (0.0, 0.0, 2.5);
                let mut content = String::new();
                while idx < pairs.len() && pairs[idx].0 != 0 {
                    match pairs[idx].0 {
                        8 => pairs[idx].1.clone_into(&mut layer),
                        10 => x = pairs[idx].1.parse().unwrap_or(0.0) * unit_scale,
                        20 => y = pairs[idx].1.parse().unwrap_or(0.0) * unit_scale,
                        40 => h = pairs[idx].1.parse().unwrap_or(2.5) * unit_scale,
                        1 => pairs[idx].1.clone_into(&mut content),
                        _ => {}
                    }
                    idx += 1;
                }
                if !content.is_empty() {
                    target_vec.push(CadEntity::Text {
                        x,
                        y,
                        text: content,
                        height_mm: h.max(0.5),
                        layer,
                    });
                }
            }
            _ => {}
        }
    }

    if doc.entities.is_empty() {
        return Err(Error::codec("dxf", "no valid DXF entities found"));
    }
    Ok(doc)
}

/// Parses CNC / laser / 3D printer G-Code (`G0`, `G1`, `G2`, `G3`, `G20`/`G21`, `G90`/`G91`, `F`, `T`).
#[expect(
    clippy::too_many_lines,
    reason = "interprets modal G-code state machine across linear, arc, rapid, and layer directives"
)]
fn parse_gcode(text: &str) -> Result<CadDocument> {
    let mut doc = CadDocument::new(Format::Gcode);
    let mut unit_scale = 1.0f64;
    let mut absolute = true;
    let mut modal_motion: u8 = 0; // 0=G0, 1=G1, 2=G2(CW), 3=G3(CCW)
    let mut cur_x = 0.0f64;
    let mut cur_y = 0.0f64;
    let mut cur_z = 0.0f64;
    let mut cur_layer = "Toolpath".to_owned();
    let mut seen_tools: BTreeSet<String> = BTreeSet::new();

    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Extract layer comment hints
        if let Some(rest) = trimmed.strip_prefix(';') {
            let note = rest.trim();
            if let Some(lbl) = note
                .strip_prefix("LAYER:")
                .or_else(|| note.strip_prefix("Layer:"))
            {
                let clean = lbl.trim();
                if !clean.is_empty() {
                    clean.clone_into(&mut cur_layer);
                }
            } else if doc.title.is_none() && !note.is_empty() {
                doc.title = Some(note.to_owned());
            }
            continue;
        }

        // Strip inline comments after `;` and inside `(...)`
        let code_part = strip_gcode_comments(trimmed);
        if code_part.is_empty() {
            continue;
        }

        let words = parse_gcode_words(&code_part);
        if words.is_empty() {
            continue;
        }

        let mut next_x: Option<f64> = None;
        let mut next_y: Option<f64> = None;
        let mut next_z: Option<f64> = None;
        let mut i_off: Option<f64> = None;
        let mut j_off: Option<f64> = None;
        let mut arc_r: Option<f64> = None;

        for (letter, val) in words {
            match letter {
                'G' => {
                    let g = val.round() as i32;
                    match g {
                        0 => modal_motion = 0,
                        1 => modal_motion = 1,
                        2 => modal_motion = 2,
                        3 => modal_motion = 3,
                        20 => {
                            doc.units = CadUnit::Inches;
                            unit_scale = MM_PER_INCH;
                        }
                        21 => {
                            doc.units = CadUnit::Millimeters;
                            unit_scale = 1.0;
                        }
                        90 => absolute = true,
                        91 => absolute = false,
                        _ => {}
                    }
                }
                'T' => {
                    let tid = format!("T{:02}", val.round().max(0.0) as u32);
                    cur_layer.clone_from(&tid);
                    if seen_tools.insert(tid.clone()) {
                        doc.tools.push(CadTool {
                            id: tid,
                            diameter_mm: 1.0,
                            shape: PadShape::Circle,
                        });
                    }
                }
                'F' if val > 0.0 => {
                    doc.feed_rate_mm_min = val * unit_scale;
                }
                'X' => next_x = Some(val * unit_scale),
                'Y' => next_y = Some(val * unit_scale),
                'Z' => next_z = Some(val * unit_scale),
                'I' => i_off = Some(val * unit_scale),
                'J' => j_off = Some(val * unit_scale),
                'R' => arc_r = Some(val * unit_scale),
                _ => {}
            }
        }

        if next_x.is_none() && next_y.is_none() && next_z.is_none() {
            continue;
        }
        let tx = match (absolute, next_x) {
            (true, Some(v)) => v,
            (false, Some(v)) => cur_x + v,
            (_, None) => cur_x,
        };
        let ty = match (absolute, next_y) {
            (true, Some(v)) => v,
            (false, Some(v)) => cur_y + v,
            (_, None) => cur_y,
        };
        let tz = match (absolute, next_z) {
            (true, Some(v)) => v,
            (false, Some(v)) => cur_z + v,
            (_, None) => cur_z,
        };

        let moved_xy = (tx - cur_x).hypot(ty - cur_y) > 1e-6;
        if doc.entities.len() < MAX_CAD_ENTITIES {
            match modal_motion {
                0 if moved_xy => {
                    doc.entities.push(CadEntity::Line {
                        x1: cur_x,
                        y1: cur_y,
                        z1: cur_z,
                        x2: tx,
                        y2: ty,
                        z2: tz,
                        layer: cur_layer.clone(),
                        width_mm: 0.2,
                        is_rapid: true,
                    });
                }
                1 if moved_xy => {
                    doc.entities.push(CadEntity::Line {
                        x1: cur_x,
                        y1: cur_y,
                        z1: cur_z,
                        x2: tx,
                        y2: ty,
                        z2: tz,
                        layer: cur_layer.clone(),
                        width_mm: 0.3,
                        is_rapid: false,
                    });
                }
                2 | 3 if i_off.is_some() || j_off.is_some() || arc_r.is_some() => {
                    let ccw = modal_motion == 3;
                    let center = if i_off.is_some() || j_off.is_some() {
                        let cx = cur_x + i_off.unwrap_or(0.0);
                        let cy = cur_y + j_off.unwrap_or(0.0);
                        Some((cx, cy, (cur_x - cx).hypot(cur_y - cy)))
                    } else if let Some(r_signed) = arc_r {
                        let r_abs = r_signed.abs();
                        let dx = tx - cur_x;
                        let dy = ty - cur_y;
                        let chord = dx.hypot(dy);
                        if chord > 1e-6 && r_abs * 2.0 >= chord - 1e-4 {
                            let h = (r_abs * r_abs - (chord * 0.5).powi(2)).max(0.0).sqrt();
                            let mx = f64::midpoint(cur_x, tx);
                            let my = f64::midpoint(cur_y, ty);
                            // Left perpendicular of chord: (-dy/chord, dx/chord)
                            let side = if (ccw && r_signed > 0.0) || (!ccw && r_signed < 0.0) {
                                1.0
                            } else {
                                -1.0
                            };
                            Some((mx + side * (-dy / chord) * h, my + side * (dx / chord) * h, r_abs))
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some((cx, cy, r)) = center
                        && r > 1e-5
                    {
                        let start_deg = (cur_y - cy).atan2(cur_x - cx).to_degrees();
                        let end_deg = (ty - cy).atan2(tx - cx).to_degrees();
                        doc.entities.push(CadEntity::Arc {
                            cx,
                            cy,
                            z: tz,
                            r,
                            start_deg,
                            end_deg,
                            ccw,
                            layer: cur_layer.clone(),
                            width_mm: 0.3,
                        });
                    }
                }
                1 if !moved_xy && tz < cur_z - 0.1 => {
                    // Pure Z plunge drill hit
                    doc.entities.push(CadEntity::Drill {
                        cx: tx,
                        cy: ty,
                        diameter_mm: 0.8,
                        tool_id: cur_layer.clone(),
                        layer: cur_layer.clone(),
                        slot_end: None,
                    });
                }
                _ => {}
            }
        }

        cur_x = tx;
        cur_y = ty;
        cur_z = tz;
    }

    if doc.entities.is_empty() {
        return Err(Error::codec("gcode", "no G-Code motion commands found"));
    }
    Ok(doc)
}

/// Parses HP-GL / HP-GL/2 pen plotter commands (`IN`, `SP`, `PU`, `PD`, `PA`, `PR`, `CI`, `AA`, `EA`, `LB`).
#[expect(clippy::too_many_lines, reason = "parses all HP-GL/2 pen, polyline, circle, arc, rect, and label commands")]
fn parse_hpgl(text: &str) -> Result<CadDocument> {
    let mut doc = CadDocument::new(Format::Hpgl);
    let mut pen_down = false;
    let mut relative = false;
    let mut cur_x = 0.0f64;
    let mut cur_y = 0.0f64;
    let mut cur_pen = "Pen_1".to_owned();
    let mut seen_pens: BTreeSet<String> = BTreeSet::new();

    for raw_cmd in text.split(';') {
        let cmd = raw_cmd.trim();
        if cmd.len() < 2 {
            continue;
        }
        let op = cmd[..2].to_ascii_uppercase();
        let args_str = cmd[2..].trim();
        let nums: Vec<f64> = args_str
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse::<f64>().ok())
            .collect();

        match op.as_str() {
            "IN" => {
                pen_down = false;
                relative = false;
            }
            "PA" => {
                relative = false;
                apply_hpgl_coords(
                    &mut doc,
                    &nums,
                    pen_down,
                    relative,
                    &mut cur_x,
                    &mut cur_y,
                    &cur_pen,
                );
            }
            "PR" => {
                relative = true;
                apply_hpgl_coords(
                    &mut doc,
                    &nums,
                    pen_down,
                    relative,
                    &mut cur_x,
                    &mut cur_y,
                    &cur_pen,
                );
            }
            "PU" => {
                pen_down = false;
                apply_hpgl_coords(
                    &mut doc,
                    &nums,
                    false,
                    relative,
                    &mut cur_x,
                    &mut cur_y,
                    &cur_pen,
                );
            }
            "PD" => {
                pen_down = true;
                apply_hpgl_coords(
                    &mut doc,
                    &nums,
                    true,
                    relative,
                    &mut cur_x,
                    &mut cur_y,
                    &cur_pen,
                );
            }
            "SP" => {
                let p = nums.first().copied().unwrap_or(1.0).round() as i32;
                if p > 0 {
                    cur_pen = format!("Pen_{p}");
                    if seen_pens.insert(cur_pen.clone()) {
                        doc.tools.push(CadTool {
                            id: cur_pen.clone(),
                            diameter_mm: 0.35,
                            shape: PadShape::Circle,
                        });
                    }
                }
            }
            "CI" if !nums.is_empty() && doc.entities.len() < MAX_CAD_ENTITIES => {
                let r = (nums[0] / HPGL_UNITS_PER_MM).abs();
                if r > 0.0 {
                    doc.entities.push(CadEntity::Circle {
                        cx: cur_x,
                        cy: cur_y,
                        z: 0.0,
                        r,
                        layer: cur_pen.clone(),
                        width_mm: 0.35,
                        is_filled: false,
                    });
                }
            }
            "EA" | "RA" if nums.len() >= 2 && doc.entities.len() < MAX_CAD_ENTITIES => {
                let x2 = nums[0] / HPGL_UNITS_PER_MM;
                let y2 = nums[1] / HPGL_UNITS_PER_MM;
                doc.entities.push(CadEntity::Polyline {
                    points: vec![
                        [cur_x, cur_y, 0.0],
                        [x2, cur_y, 0.0],
                        [x2, y2, 0.0],
                        [cur_x, y2, 0.0],
                    ],
                    closed: true,
                    layer: cur_pen.clone(),
                    width_mm: 0.35,
                    is_rapid: false,
                    is_filled: op == "RA",
                });
            }
            "LB" if !args_str.is_empty() && doc.entities.len() < MAX_CAD_ENTITIES => {
                let clean = args_str.trim_end_matches('\x03').trim();
                if !clean.is_empty() {
                    doc.entities.push(CadEntity::Text {
                        x: cur_x,
                        y: cur_y,
                        text: clean.to_owned(),
                        height_mm: 3.0,
                        layer: cur_pen.clone(),
                    });
                }
            }
            _ => {}
        }
    }

    if doc.entities.is_empty() {
        return Err(Error::codec("hpgl", "no HP-GL vector commands found"));
    }
    Ok(doc)
}

fn apply_hpgl_coords(
    doc: &mut CadDocument,
    nums: &[f64],
    pen_down: bool,
    relative: bool,
    cur_x: &mut f64,
    cur_y: &mut f64,
    layer: &str,
) {
    let mut pts = Vec::new();
    if pen_down {
        pts.push([*cur_x, *cur_y, 0.0]);
    }
    for pair in nums.chunks_exact(2) {
        let nx = if relative {
            *cur_x + pair[0] / HPGL_UNITS_PER_MM
        } else {
            pair[0] / HPGL_UNITS_PER_MM
        };
        let ny = if relative {
            *cur_y + pair[1] / HPGL_UNITS_PER_MM
        } else {
            pair[1] / HPGL_UNITS_PER_MM
        };
        if pen_down && pts.len() < MAX_POLYLINE_POINTS {
            pts.push([nx, ny, 0.0]);
        } else if !pen_down
            && doc.entities.len() < MAX_CAD_ENTITIES
            && (nx - *cur_x).hypot(ny - *cur_y) > 1e-4
        {
            doc.entities.push(CadEntity::Line {
                x1: *cur_x,
                y1: *cur_y,
                z1: 0.0,
                x2: nx,
                y2: ny,
                z2: 0.0,
                layer: layer.to_owned(),
                width_mm: 0.2,
                is_rapid: true,
            });
        }
        *cur_x = nx;
        *cur_y = ny;
    }
    if pen_down && pts.len() >= 2 && doc.entities.len() < MAX_CAD_ENTITIES {
        doc.entities.push(CadEntity::Polyline {
            points: pts,
            closed: false,
            layer: layer.to_owned(),
            width_mm: 0.35,
            is_rapid: false,
            is_filled: false,
        });
    }
}

/// Parses RS-274X / Gerber X2 PCB artwork (`%FSLA`, `%MOMM`/`%MOIN`, `%ADD`, `D01`/`D02`/`D03`, `G36`/`G37`).
#[expect(
    clippy::too_many_lines,
    reason = "parses Gerber extended parameters, aperture definitions, draws, flashes, and copper pours"
)]
fn parse_gerber(text: &str) -> Result<CadDocument> {
    #[derive(Clone)]
    struct Aperture {
        shape: PadShape,
        w_mm: f64,
        h_mm: f64,
        hole_mm: Option<f64>,
    }

    let mut doc = CadDocument::new(Format::Gerber);
    let mut x_dec: u32 = 4;
    let mut y_dec: u32 = 4;
    let mut unit_scale = 1.0f64;
    let mut layer_name = "Copper".to_owned();
    let mut apertures: BTreeMap<u32, Aperture> = BTreeMap::new();
    let mut active_ap: u32 = 10;
    let mut cur_x = 0.0f64;
    let mut cur_y = 0.0f64;
    let mut in_region = false;
    let mut region_pts: Vec<[f64; 3]> = Vec::new();
    let mut interp_mode: u8 = 1; // 1=linear, 2=CW, 3=CCW
    let mut polarity_dark = true; // %LPD*% dark vs %LPC*% clear

    // Tokenize extended commands `%...%` and standard commands ending in `*`
    let mut chars = text.chars().peekable();
    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        if ch == '%' {
            chars.next();
            let mut ext = String::new();
            for c in chars.by_ref() {
                if c == '%' {
                    break;
                }
                ext.push(c);
            }
            for param in ext.split('*').map(str::trim).filter(|s| !s.is_empty()) {
                if let Some(rest) = param.strip_prefix("FS") {
                    if let Some(x_pos) = rest.find('X')
                        && rest.len() >= x_pos + 3
                    {
                        x_dec = u32::from(
                            rest.as_bytes()[x_pos + 2]
                                .saturating_sub(b'0')
                                .clamp(1, 7),
                        );
                    }
                    if let Some(y_pos) = rest.find('Y')
                        && rest.len() >= y_pos + 3
                    {
                        y_dec = u32::from(
                            rest.as_bytes()[y_pos + 2]
                                .saturating_sub(b'0')
                                .clamp(1, 7),
                        );
                    }
                } else if param == "MOMM" {
                    doc.units = CadUnit::Millimeters;
                    unit_scale = 1.0;
                } else if param == "MOIN" {
                    doc.units = CadUnit::Inches;
                    unit_scale = MM_PER_INCH;
                } else if param == "LPD" {
                    polarity_dark = true;
                } else if param == "LPC" {
                    polarity_dark = false;
                } else if let Some(rest) = param.strip_prefix("TF.FileFunction,") {
                    let clean = rest.split(',').next().unwrap_or("Copper").trim();
                    if !clean.is_empty() {
                        clean.clone_into(&mut layer_name);
                    }
                } else if let Some(rest) = param.strip_prefix("ADD") {
                    let num_end = rest
                        .find(|c: char| !c.is_ascii_digit())
                        .unwrap_or(rest.len());
                    if let Ok(code) = rest[..num_end].parse::<u32>() {
                        let tail = &rest[num_end..];
                        let (shape_tag, dims_str) =
                            tail.split_once(',').unwrap_or((tail, "0.25"));
                        let dims: Vec<f64> = dims_str
                            .split('X')
                            .filter_map(|s| s.parse::<f64>().ok())
                            .map(|v| v * unit_scale)
                            .collect();
                        let ap = match shape_tag {
                            "R" => Aperture {
                                shape: PadShape::Rect,
                                w_mm: dims.first().copied().unwrap_or(1.0),
                                h_mm: dims
                                    .get(1)
                                    .copied()
                                    .unwrap_or_else(|| dims.first().copied().unwrap_or(1.0)),
                                hole_mm: dims.get(2).copied(),
                            },
                            "O" => Aperture {
                                shape: PadShape::Obround,
                                w_mm: dims.first().copied().unwrap_or(1.0),
                                h_mm: dims
                                    .get(1)
                                    .copied()
                                    .unwrap_or_else(|| dims.first().copied().unwrap_or(1.0)),
                                hole_mm: dims.get(2).copied(),
                            },
                            _ => Aperture {
                                shape: PadShape::Circle,
                                w_mm: dims.first().copied().unwrap_or(0.25),
                                h_mm: dims.first().copied().unwrap_or(0.25),
                                hole_mm: dims.get(1).copied(),
                            },
                        };
                        doc.tools.push(CadTool {
                            id: format!("D{code}"),
                            diameter_mm: ap.w_mm,
                            shape: ap.shape,
                        });
                        apertures.insert(code, ap);
                    }
                }
            }
            continue;
        }

        let mut stmt = String::new();
        for c in chars.by_ref() {
            if c == '*' {
                break;
            }
            if !c.is_control() {
                stmt.push(c);
            }
        }
        let s = stmt.trim();
        if s.is_empty() || s.starts_with("G04") || s == "M02" || s == "M00" {
            continue;
        }
        if s == "G36" {
            in_region = true;
            region_pts.clear();
            continue;
        }
        if s == "G37" {
            if in_region && polarity_dark && region_pts.len() >= 3 && doc.entities.len() < MAX_CAD_ENTITIES {
                doc.entities.push(CadEntity::Polyline {
                    points: std::mem::take(&mut region_pts),
                    closed: true,
                    layer: layer_name.clone(),
                    width_mm: 0.2,
                    is_rapid: false,
                    is_filled: true,
                });
            } else {
                region_pts.clear();
            }
            in_region = false;
            continue;
        }

        // Parse coordinate & command tokens within statement
        let mut x_raw: Option<f64> = None;
        let mut y_raw: Option<f64> = None;
        let mut i_raw: Option<f64> = None;
        let mut j_raw: Option<f64> = None;
        let mut d_code: Option<u32> = None;

        let bytes = s.as_bytes();
        let mut pos = 0usize;
        while pos < bytes.len() {
            let letter = bytes[pos] as char;
            pos += 1;
            let start = pos;
            while pos < bytes.len()
                && (bytes[pos].is_ascii_digit() || matches!(bytes[pos], b'+' | b'-' | b'.'))
            {
                pos += 1;
            }
            let num_str = &s[start..pos];
            match letter {
                'G' => {
                    if let Ok(g) = num_str.parse::<u32>() {
                        match g {
                            1 => interp_mode = 1,
                            2 => interp_mode = 2,
                            3 => interp_mode = 3,
                            _ => {}
                        }
                    }
                }
                'D' => {
                    if let Ok(d) = num_str.parse::<u32>() {
                        if d >= 10 {
                            active_ap = d;
                        } else {
                            d_code = Some(d);
                        }
                    }
                }
                'X' => {
                    if let Ok(v) = num_str.parse::<f64>() {
                        x_raw = Some((v / 10f64.powi(x_dec as i32)) * unit_scale);
                    }
                }
                'Y' => {
                    if let Ok(v) = num_str.parse::<f64>() {
                        y_raw = Some((v / 10f64.powi(y_dec as i32)) * unit_scale);
                    }
                }
                'I' => {
                    if let Ok(v) = num_str.parse::<f64>() {
                        i_raw = Some((v / 10f64.powi(x_dec as i32)) * unit_scale);
                    }
                }
                'J' => {
                    if let Ok(v) = num_str.parse::<f64>() {
                        j_raw = Some((v / 10f64.powi(y_dec as i32)) * unit_scale);
                    }
                }
                _ => {}
            }
        }

        let nx = x_raw.unwrap_or(cur_x);
        let ny = y_raw.unwrap_or(cur_y);
        let ap = apertures.get(&active_ap);
        let trace_w = ap.map_or(0.25, |a| a.w_mm.max(0.05));

        match d_code {
            Some(1) if polarity_dark => {
                if in_region {
                    if region_pts.is_empty() {
                        region_pts.push([cur_x, cur_y, 0.0]);
                    }
                    if region_pts.len() < MAX_POLYLINE_POINTS {
                        region_pts.push([nx, ny, 0.0]);
                    }
                } else if doc.entities.len() < MAX_CAD_ENTITIES {
                    if (interp_mode == 2 || interp_mode == 3)
                        && (i_raw.is_some() || j_raw.is_some())
                    {
                        let cx = cur_x + i_raw.unwrap_or(0.0);
                        let cy = cur_y + j_raw.unwrap_or(0.0);
                        let r = (cur_x - cx).hypot(cur_y - cy);
                        if r > 1e-5 {
                            doc.entities.push(CadEntity::Arc {
                                cx,
                                cy,
                                z: 0.0,
                                r,
                                start_deg: (cur_y - cy).atan2(cur_x - cx).to_degrees(),
                                end_deg: (ny - cy).atan2(nx - cx).to_degrees(),
                                ccw: interp_mode == 3,
                                layer: layer_name.clone(),
                                width_mm: trace_w,
                            });
                        }
                    } else if (nx - cur_x).hypot(ny - cur_y) > 1e-6 {
                        doc.entities.push(CadEntity::Line {
                            x1: cur_x,
                            y1: cur_y,
                            z1: 0.0,
                            x2: nx,
                            y2: ny,
                            z2: 0.0,
                            layer: layer_name.clone(),
                            width_mm: trace_w,
                            is_rapid: false,
                        });
                    }
                }
            }
            Some(2) => {
                if in_region && region_pts.len() >= 3 && doc.entities.len() < MAX_CAD_ENTITIES {
                    doc.entities.push(CadEntity::Polyline {
                        points: std::mem::take(&mut region_pts),
                        closed: true,
                        layer: layer_name.clone(),
                        width_mm: 0.2,
                        is_rapid: false,
                        is_filled: true,
                    });
                }
                if in_region {
                    region_pts.push([nx, ny, 0.0]);
                }
            }
            Some(3) if polarity_dark && doc.entities.len() < MAX_CAD_ENTITIES => {
                let (shape, w, h, hole) = ap.map_or((PadShape::Circle, 1.0, 1.0, None), |a| {
                    (a.shape, a.w_mm, a.h_mm, a.hole_mm)
                });
                doc.entities.push(CadEntity::Pad {
                    cx: nx,
                    cy: ny,
                    width_mm: w,
                    height_mm: h,
                    drill_mm: hole,
                    shape,
                    layer: layer_name.clone(),
                    net: None,
                });
            }
            _ => {}
        }

        cur_x = nx;
        cur_y = ny;
    }

    if doc.entities.is_empty() {
        return Err(Error::codec("gerber", "no Gerber traces, pads, or regions found"));
    }
    Ok(doc)
}

/// Parses Excellon NC PCB drill & routed slot files (`M48`, `METRIC`/`INCH`, `T01C...`, `X...Y...`, `G85`).
fn parse_excellon(text: &str) -> Result<CadDocument> {
    let mut doc = CadDocument::new(Format::Excellon);
    let mut unit_scale = 1.0f64;
    let mut implicit_div = 1000.0f64; // 3.3 metric default; 10000 for 2.4 inch
    let mut tools: BTreeMap<String, f64> = BTreeMap::new();
    let mut active_tool = "T01".to_owned();

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line == "M48" || line == "%" || line == "M30"
        {
            continue;
        }
        let upper = line.to_ascii_uppercase();
        if upper.starts_with("METRIC") {
            doc.units = CadUnit::Millimeters;
            unit_scale = 1.0;
            implicit_div = 1000.0;
            continue;
        }
        if upper.starts_with("INCH") {
            doc.units = CadUnit::Inches;
            unit_scale = MM_PER_INCH;
            implicit_div = 10_000.0;
            continue;
        }
        // Tool definition: T01C0.800
        if upper.starts_with('T') && upper.contains('C') {
            if let Some((tid_raw, dia_raw)) = upper.split_once('C') {
                let tid = tid_raw.trim().to_owned();
                let dia_str: String = dia_raw
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                if let Ok(d) = dia_str.parse::<f64>() {
                    let dia_mm = (d * unit_scale).max(0.05);
                    tools.insert(tid.clone(), dia_mm);
                    doc.tools.push(CadTool {
                        id: tid,
                        diameter_mm: dia_mm,
                        shape: PadShape::Circle,
                    });
                }
            }
            continue;
        }
        // Tool selection: T01
        if upper.starts_with('T') && upper[1..].chars().all(|c| c.is_ascii_digit()) {
            if upper != "T0" && upper != "T00" {
                active_tool = upper;
            }
            continue;
        }
        // Drill hit or G85 slot
        if (upper.contains('X') || upper.contains('Y')) && doc.entities.len() < MAX_CAD_ENTITIES {
            let dia_mm = tools.get(&active_tool).copied().unwrap_or(0.8);
            if let Some((start_part, end_part)) = upper.split_once("G85") {
                let (x1, y1) = parse_excellon_xy(start_part, unit_scale, implicit_div);
                let (x2, y2) = parse_excellon_xy(end_part, unit_scale, implicit_div);
                doc.entities.push(CadEntity::Drill {
                    cx: x1,
                    cy: y1,
                    diameter_mm: dia_mm,
                    tool_id: active_tool.clone(),
                    layer: format!("Drill_{active_tool}"),
                    slot_end: Some([x2, y2]),
                });
            } else {
                let (x, y) = parse_excellon_xy(&upper, unit_scale, implicit_div);
                doc.entities.push(CadEntity::Drill {
                    cx: x,
                    cy: y,
                    diameter_mm: dia_mm,
                    tool_id: active_tool.clone(),
                    layer: format!("Drill_{active_tool}"),
                    slot_end: None,
                });
            }
        }
    }

    if doc.entities.is_empty() {
        return Err(Error::codec("excellon", "no Excellon drill coordinates found"));
    }
    Ok(doc)
}

fn parse_excellon_xy(s: &str, unit_scale: f64, implicit_div: f64) -> (f64, f64) {
    let mut x = 0.0f64;
    let mut y = 0.0f64;
    if let Some(xi) = s.find('X') {
        let rest = &s[xi + 1..];
        let tok: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.'))
            .collect();
        if let Ok(v) = tok.parse::<f64>() {
            x = if tok.contains('.') {
                v * unit_scale
            } else {
                (v / implicit_div) * unit_scale
            };
        }
    }
    if let Some(yi) = s.find('Y') {
        let rest = &s[yi + 1..];
        let tok: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.'))
            .collect();
        if let Ok(v) = tok.parse::<f64>() {
            y = if tok.contains('.') {
                v * unit_scale
            } else {
                (v / implicit_div) * unit_scale
            };
        }
    }
    (x, y)
}

/// Parses `KiCad` S-expression `.kicad_pcb` layouts (segments, vias, `gr_line/rect/circle/arc`, footprints & pads).
#[expect(
    clippy::too_many_lines,
    reason = "parses KiCad S-expression tree across graphic primitives, copper traces, vias, and footprints"
)]
fn parse_kicad_pcb(text: &str) -> Result<CadDocument> {
    let nodes = parse_sexpr_list(text);
    let root = nodes
        .iter()
        .find(|n| n.head() == Some("kicad_pcb"))
        .ok_or_else(|| Error::codec("kicad-pcb", "missing `(kicad_pcb ...)` root"))?;

    let mut doc = CadDocument::new(Format::KicadPcb);
    let mut seen_drills: BTreeSet<String> = BTreeSet::new();

    if let Some(children) = root.children() {
        for child in children {
            if doc.entities.len() >= MAX_CAD_ENTITIES {
                break;
            }
            match child.head() {
                Some("title_block") => {
                    if let Some(t) = child.find_child("title").and_then(|n| n.arg_str(1)) {
                        doc.title = Some(t.to_owned());
                    }
                }
                Some("segment") => {
                    let s = child.find_child("start").and_then(SExpr::arg_xy);
                    let e = child.find_child("end").and_then(SExpr::arg_xy);
                    let w = child
                        .find_child("width")
                        .and_then(|n| n.arg_f64(1))
                        .unwrap_or(0.25);
                    let layer = child
                        .find_child("layer")
                        .and_then(|n| n.arg_str(1))
                        .unwrap_or("F.Cu")
                        .to_owned();
                    if let (Some([x1, y1]), Some([x2, y2])) = (s, e) {
                        doc.entities.push(CadEntity::Line {
                            x1,
                            y1,
                            z1: 0.0,
                            x2,
                            y2,
                            z2: 0.0,
                            layer,
                            width_mm: w,
                            is_rapid: false,
                        });
                    }
                }
                Some("via") => {
                    if let Some([cx, cy]) = child.find_child("at").and_then(SExpr::arg_xy) {
                        let size = child
                            .find_child("size")
                            .and_then(|n| n.arg_f64(1))
                            .unwrap_or(0.8);
                        let drill = child
                            .find_child("drill")
                            .and_then(|n| n.arg_f64(1))
                            .unwrap_or(0.4);
                        let tid = format!("V{drill:.2}");
                        if seen_drills.insert(tid.clone()) {
                            doc.tools.push(CadTool {
                                id: tid,
                                diameter_mm: drill,
                                shape: PadShape::Circle,
                            });
                        }
                        doc.entities.push(CadEntity::Pad {
                            cx,
                            cy,
                            width_mm: size,
                            height_mm: size,
                            drill_mm: Some(drill),
                            shape: PadShape::Circle,
                            layer: "Via".to_owned(),
                            net: child
                                .find_child("net")
                                .and_then(|n| n.arg_str(1))
                                .map(str::to_owned),
                        });
                    }
                }
                Some("gr_line") => {
                    let s = child.find_child("start").and_then(SExpr::arg_xy);
                    let e = child.find_child("end").and_then(SExpr::arg_xy);
                    let layer = child
                        .find_child("layer")
                        .and_then(|n| n.arg_str(1))
                        .unwrap_or("Edge.Cuts")
                        .to_owned();
                    let w = child
                        .find_child("width")
                        .and_then(|n| n.arg_f64(1))
                        .or_else(|| {
                            child
                                .find_child("stroke")
                                .and_then(|st| st.find_child("width"))
                                .and_then(|n| n.arg_f64(1))
                        })
                        .unwrap_or(0.15);
                    if let (Some([x1, y1]), Some([x2, y2])) = (s, e) {
                        doc.entities.push(CadEntity::Line {
                            x1,
                            y1,
                            z1: 0.0,
                            x2,
                            y2,
                            z2: 0.0,
                            layer,
                            width_mm: w,
                            is_rapid: false,
                        });
                    }
                }
                Some("gr_rect") => {
                    let s = child.find_child("start").and_then(SExpr::arg_xy);
                    let e = child.find_child("end").and_then(SExpr::arg_xy);
                    let layer = child
                        .find_child("layer")
                        .and_then(|n| n.arg_str(1))
                        .unwrap_or("Edge.Cuts")
                        .to_owned();
                    if let (Some([x1, y1]), Some([x2, y2])) = (s, e) {
                        doc.entities.push(CadEntity::Polyline {
                            points: vec![
                                [x1, y1, 0.0],
                                [x2, y1, 0.0],
                                [x2, y2, 0.0],
                                [x1, y2, 0.0],
                            ],
                            closed: true,
                            layer,
                            width_mm: 0.15,
                            is_rapid: false,
                            is_filled: false,
                        });
                    }
                }
                Some("gr_circle") => {
                    let c = child.find_child("center").and_then(SExpr::arg_xy);
                    let e = child.find_child("end").and_then(SExpr::arg_xy);
                    let layer = child
                        .find_child("layer")
                        .and_then(|n| n.arg_str(1))
                        .unwrap_or("Edge.Cuts")
                        .to_owned();
                    if let (Some([cx, cy]), Some([ex, ey])) = (c, e) {
                        let r = (ex - cx).hypot(ey - cy);
                        if r > 0.0 {
                            doc.entities.push(CadEntity::Circle {
                                cx,
                                cy,
                                z: 0.0,
                                r,
                                layer,
                                width_mm: 0.15,
                                is_filled: false,
                            });
                        }
                    }
                }
                Some("gr_text") => {
                    if let Some(txt) = child.arg_str(1)
                        && let Some([x, y]) = child.find_child("at").and_then(SExpr::arg_xy)
                    {
                        let layer = child
                            .find_child("layer")
                            .and_then(|n| n.arg_str(1))
                            .unwrap_or("F.SilkS")
                            .to_owned();
                        doc.entities.push(CadEntity::Text {
                            x,
                            y,
                            text: txt.to_owned(),
                            height_mm: 1.2,
                            layer,
                        });
                    }
                }
                Some("footprint" | "module") => {
                    let [fx, fy] = child
                        .find_child("at")
                        .and_then(SExpr::arg_xy)
                        .unwrap_or([0.0, 0.0]);
                    let rot_deg = child
                        .find_child("at")
                        .and_then(|n| n.arg_f64(3))
                        .unwrap_or(0.0);
                    let rad = rot_deg.to_radians();
                    let (sin_r, cos_r) = rad.sin_cos();
                    if let Some(fp_children) = child.children() {
                        for fp_item in fp_children {
                            if fp_item.head() == Some("pad") && doc.entities.len() < MAX_CAD_ENTITIES
                            {
                                let shape = match fp_item.arg_str(3) {
                                    Some("rect" | "roundrect") => PadShape::Rect,
                                    Some("oval") => PadShape::Obround,
                                    _ => PadShape::Circle,
                                };
                                let [px, py] = fp_item
                                    .find_child("at")
                                    .and_then(SExpr::arg_xy)
                                    .unwrap_or([0.0, 0.0]);
                                let wx = fx + px * cos_r - py * sin_r;
                                let wy = fy + px * sin_r + py * cos_r;
                                let [sx, sy] = fp_item
                                    .find_child("size")
                                    .and_then(SExpr::arg_xy)
                                    .unwrap_or([1.2, 1.2]);
                                let drill = fp_item
                                    .find_child("drill")
                                    .and_then(|n| n.arg_f64(1));
                                let layer = fp_item
                                    .find_child("layers")
                                    .and_then(|n| n.arg_str(1))
                                    .unwrap_or("F.Cu")
                                    .to_owned();
                                let net = fp_item
                                    .find_child("net")
                                    .and_then(|n| n.arg_str(2).or_else(|| n.arg_str(1)))
                                    .map(str::to_owned);
                                doc.entities.push(CadEntity::Pad {
                                    cx: wx,
                                    cy: wy,
                                    width_mm: sx,
                                    height_mm: sy,
                                    drill_mm: drill,
                                    shape,
                                    layer,
                                    net,
                                });
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    if doc.entities.is_empty() {
        return Err(Error::codec(
            "kicad-pcb",
            "no KiCad segments, pads, vias, or graphic outlines found",
        ));
    }
    Ok(doc)
}

/// Parses ISO 10303-21 STEP (`CARTESIAN_POINT`, `VERTEX_POINT`, `LINE`, `CIRCLE`, `EDGE_CURVE`, `POLYLINE`).
#[expect(
    clippy::too_many_lines,
    reason = "resolves STEP entity references (#id) across points, placements, circles, edges, and polylines"
)]
fn parse_step(text: &str) -> Result<CadDocument> {
    let mut doc = CadDocument::new(Format::Step);
    let mut points: BTreeMap<u32, [f64; 3]> = BTreeMap::new();
    let mut vertices: BTreeMap<u32, u32> = BTreeMap::new();
    let mut placements: BTreeMap<u32, u32> = BTreeMap::new();
    let mut circles: Vec<(u32, f64)> = Vec::new();
    let mut edges: Vec<(u32, u32)> = Vec::new();
    let mut polylines: Vec<Vec<u32>> = Vec::new();

    for stmt in text.split(';') {
        let s = stmt.trim();
        if s.is_empty() {
            continue;
        }
        if let Some(rest) = s.strip_prefix("FILE_NAME")
            && let Some(first_q) = rest.find('\'')
            && let Some(second_q) = rest[first_q + 1..].find('\'')
        {
            let title = &rest[first_q + 1..first_q + 1 + second_q];
            if !title.is_empty() {
                doc.title = Some(title.to_owned());
            }
            continue;
        }
        if !s.starts_with('#') {
            continue;
        }
        let Some((id_str, rhs)) = s[1..].split_once('=') else {
            continue;
        };
        let Ok(id) = id_str.trim().parse::<u32>() else {
            continue;
        };
        let rhs = rhs.trim();
        let Some(open) = rhs.find('(') else {
            continue;
        };
        let entity_type = rhs[..open].trim().to_ascii_uppercase();
        let after_open = &rhs[open + 1..];
        let body = after_open.strip_suffix(')').unwrap_or(after_open).trim();

        match entity_type.as_str() {
            "CARTESIAN_POINT" => {
                if let Some(p_open) = body.find('(')
                    && let Some(p_close) = body[p_open + 1..].find(')')
                {
                    let coords: Vec<f64> = body[p_open + 1..p_open + 1 + p_close]
                        .split(',')
                        .filter_map(|v| v.trim().parse::<f64>().ok())
                        .collect();
                    if coords.len() >= 2 {
                        points.insert(
                            id,
                            [coords[0], coords[1], coords.get(2).copied().unwrap_or(0.0)],
                        );
                    }
                }
            }
            "VERTEX_POINT" => {
                let refs = extract_step_refs(body);
                if let Some(&pt_id) = refs.first() {
                    vertices.insert(id, pt_id);
                }
            }
            "AXIS2_PLACEMENT_3D" | "AXIS2_PLACEMENT_2D" => {
                let refs = extract_step_refs(body);
                if let Some(&pt_id) = refs.first() {
                    placements.insert(id, pt_id);
                }
            }
            "CIRCLE" => {
                let refs = extract_step_refs(body);
                let r = body
                    .rsplit(',')
                    .next()
                    .and_then(|v| v.trim().parse::<f64>().ok())
                    .unwrap_or(0.0);
                if let Some(&place_id) = refs.first()
                    && r > 0.0
                {
                    circles.push((place_id, r));
                }
            }
            "EDGE_CURVE" => {
                let refs = extract_step_refs(body);
                if refs.len() >= 2 {
                    edges.push((refs[0], refs[1]));
                }
            }
            "POLYLINE" => {
                let refs = extract_step_refs(body);
                if refs.len() >= 2 {
                    polylines.push(refs);
                }
            }
            _ => {}
        }
    }

    for (v1, v2) in edges {
        if doc.entities.len() >= MAX_CAD_ENTITIES {
            break;
        }
        let p1 = vertices
            .get(&v1)
            .and_then(|pid| points.get(pid))
            .or_else(|| points.get(&v1));
        let p2 = vertices
            .get(&v2)
            .and_then(|pid| points.get(pid))
            .or_else(|| points.get(&v2));
        if let (Some(&a), Some(&b)) = (p1, p2)
            && (b[0] - a[0]).hypot(b[1] - a[1]) > 1e-6
        {
            doc.entities.push(CadEntity::Line {
                x1: a[0],
                y1: a[1],
                z1: a[2],
                x2: b[0],
                y2: b[1],
                z2: b[2],
                layer: "STEP_Edges".to_owned(),
                width_mm: 0.25,
                is_rapid: false,
            });
        }
    }

    for (place_id, r) in circles {
        if doc.entities.len() >= MAX_CAD_ENTITIES {
            break;
        }
        let center = placements
            .get(&place_id)
            .and_then(|pid| points.get(pid))
            .or_else(|| points.get(&place_id));
        if let Some(&c) = center {
            doc.entities.push(CadEntity::Circle {
                cx: c[0],
                cy: c[1],
                z: c[2],
                r,
                layer: "STEP_Circles".to_owned(),
                width_mm: 0.25,
                is_filled: false,
            });
        }
    }

    for poly_refs in polylines {
        if doc.entities.len() >= MAX_CAD_ENTITIES {
            break;
        }
        let pts: Vec<[f64; 3]> = poly_refs
            .iter()
            .filter_map(|id| points.get(id).copied())
            .collect();
        if pts.len() >= 2 {
            doc.entities.push(CadEntity::Polyline {
                points: pts,
                closed: false,
                layer: "STEP_Curves".to_owned(),
                width_mm: 0.25,
                is_rapid: false,
                is_filled: false,
            });
        }
    }

    // Fallback: if file had CARTESIAN_POINTs without explicit EDGE_CURVEs, connect them as a polyline.
    if doc.entities.is_empty() && points.len() >= 2 {
        let pts: Vec<[f64; 3]> = points.values().copied().take(MAX_POLYLINE_POINTS).collect();
        doc.entities.push(CadEntity::Polyline {
            points: pts,
            closed: false,
            layer: "STEP_Points".to_owned(),
            width_mm: 0.25,
            is_rapid: false,
            is_filled: false,
        });
    }

    if doc.entities.is_empty() {
        return Err(Error::codec("step", "no STEP geometric entities found"));
    }
    Ok(doc)
}

fn extract_step_refs(s: &str) -> Vec<u32> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            i += 1;
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if let Ok(id) = s[start..i].parse::<u32>() {
                out.push(id);
            }
        } else {
            i += 1;
        }
    }
    out
}

/// Parses ANSI/ISO IGES 5.3 fixed-width 80-column CAD files (Types 100 Arc, 106 Polyline, 110 Line, 116 Point).
#[expect(clippy::too_many_lines, reason = "parses IGES 5.3 parameter records for lines, arcs, polylines, and points")]
fn parse_iges(text: &str) -> Result<CadDocument> {
    let mut doc = CadDocument::new(Format::Iges);
    let mut param_buf: BTreeMap<usize, String> = BTreeMap::new();

    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if line.len() < 73 {
            continue;
        }
        let sec = line.as_bytes()[72];
        if sec == b'P' {
            let de_ptr = line[64..72].trim().parse::<usize>().unwrap_or(0);
            let data = line[..64].trim();
            param_buf.entry(de_ptr).or_default().push_str(data);
        }
    }

    for raw_rec in param_buf.values() {
        if doc.entities.len() >= MAX_CAD_ENTITIES {
            break;
        }
        let rec = raw_rec.trim().trim_end_matches(';');
        let fields: Vec<&str> = rec.split(',').map(str::trim).collect();
        let Some(etype) = fields.first().and_then(|f| f.parse::<u32>().ok()) else {
            continue;
        };
        let f = |idx: usize| -> f64 {
            fields
                .get(idx)
                .and_then(|s| s.replace('D', "E").parse::<f64>().ok())
                .unwrap_or(0.0)
        };
        match etype {
            110 if fields.len() >= 7 => {
                doc.entities.push(CadEntity::Line {
                    x1: f(1),
                    y1: f(2),
                    z1: f(3),
                    x2: f(4),
                    y2: f(5),
                    z2: f(6),
                    layer: "IGES_Lines".to_owned(),
                    width_mm: 0.25,
                    is_rapid: false,
                });
            }
            100 if fields.len() >= 8 => {
                let z = f(1);
                let cx = f(2);
                let cy = f(3);
                let sx = f(4);
                let sy = f(5);
                let ex = f(6);
                let ey = f(7);
                let r = (sx - cx).hypot(sy - cy);
                if r > 1e-6 {
                    if (sx - ex).hypot(sy - ey) < 1e-4 {
                        doc.entities.push(CadEntity::Circle {
                            cx,
                            cy,
                            z,
                            r,
                            layer: "IGES_Arcs".to_owned(),
                            width_mm: 0.25,
                            is_filled: false,
                        });
                    } else {
                        doc.entities.push(CadEntity::Arc {
                            cx,
                            cy,
                            z,
                            r,
                            start_deg: (sy - cy).atan2(sx - cx).to_degrees(),
                            end_deg: (ey - cy).atan2(ex - cx).to_degrees(),
                            ccw: true,
                            layer: "IGES_Arcs".to_owned(),
                            width_mm: 0.25,
                        });
                    }
                }
            }
            106 if fields.len() >= 6 => {
                let ip = fields.get(1).and_then(|s| s.parse::<u32>().ok()).unwrap_or(1);
                let n = fields
                    .get(2)
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0)
                    .min(MAX_POLYLINE_POINTS);
                let mut pts = Vec::with_capacity(n);
                if ip == 1 {
                    let z = f(3);
                    for k in 0..n {
                        let base = 4 + k * 2;
                        if base + 1 < fields.len() {
                            pts.push([f(base), f(base + 1), z]);
                        }
                    }
                } else {
                    for k in 0..n {
                        let base = 3 + k * 3;
                        if base + 2 < fields.len() {
                            pts.push([f(base), f(base + 1), f(base + 2)]);
                        }
                    }
                }
                if pts.len() >= 2 {
                    doc.entities.push(CadEntity::Polyline {
                        points: pts,
                        closed: false,
                        layer: "IGES_Polylines".to_owned(),
                        width_mm: 0.25,
                        is_rapid: false,
                        is_filled: false,
                    });
                }
            }
            116 if fields.len() >= 4 => {
                doc.entities.push(CadEntity::Drill {
                    cx: f(1),
                    cy: f(2),
                    diameter_mm: 0.5,
                    tool_id: "P1".to_owned(),
                    layer: "IGES_Points".to_owned(),
                    slot_end: None,
                });
            }
            _ => {}
        }
    }

    if doc.entities.is_empty() {
        return Err(Error::codec("iges", "no IGES geometry entities found"));
    }
    Ok(doc)
}

/// Parses Tajima DST binary embroidery stitch CAM files (512-byte header + 3-byte balanced-ternary packets).
fn parse_dst(bytes: &[u8]) -> Result<CadDocument> {
    if bytes.len() < 515 {
        return Err(Error::codec("dst", "DST file shorter than 512-byte header + 1 stitch"));
    }
    let header = String::from_utf8_lossy(&bytes[..512]);
    let mut doc = CadDocument::new(Format::Dst);
    if let Some(la_pos) = header.find("LA:") {
        let label: String = header[la_pos + 3..]
            .split(['\r', '\n', '\x1a'])
            .next()
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            .collect();
        let trimmed = label.trim();
        if !trimmed.is_empty() {
            doc.title = Some(trimmed.to_owned());
        }
    }

    let mut cur_x = 0.0f64;
    let mut cur_y = 0.0f64;
    let mut thread_idx = 1usize;
    let mut cur_pts: Vec<[f64; 3]> = vec![[0.0, 0.0, 0.0]];
    doc.tools.push(CadTool {
        id: "Thread_1".to_owned(),
        diameter_mm: 0.25,
        shape: PadShape::Circle,
    });

    let body = &bytes[512..];
    for chunk in body.chunks_exact(3) {
        let [b0, b1, b2] = [chunk[0], chunk[1], chunk[2]];
        if b0 == 0x00 && b1 == 0x00 && b2 == 0xF3 {
            break;
        }
        let (horiz_units, vert_units) = decode_dst_delta(b0, b1, b2);
        let delta_horiz_mm = f64::from(horiz_units) * 0.1;
        let delta_vert_mm = f64::from(vert_units) * 0.1;
        let is_jump = (b2 & 0x80) != 0;
        let is_color_change = (b2 & 0xC0) == 0xC0;

        cur_x += delta_horiz_mm;
        cur_y += delta_vert_mm;

        if is_color_change {
            if cur_pts.len() >= 2 && doc.entities.len() < MAX_CAD_ENTITIES {
                doc.entities.push(CadEntity::Polyline {
                    points: std::mem::take(&mut cur_pts),
                    closed: false,
                    layer: format!("Thread_{thread_idx}"),
                    width_mm: 0.25,
                    is_rapid: false,
                    is_filled: false,
                });
            }
            thread_idx += 1;
            doc.tools.push(CadTool {
                id: format!("Thread_{thread_idx}"),
                diameter_mm: 0.25,
                shape: PadShape::Circle,
            });
            cur_pts = vec![[cur_x, cur_y, 0.0]];
        } else if is_jump {
            if cur_pts.len() >= 2 && doc.entities.len() < MAX_CAD_ENTITIES {
                doc.entities.push(CadEntity::Polyline {
                    points: std::mem::take(&mut cur_pts),
                    closed: false,
                    layer: format!("Thread_{thread_idx}"),
                    width_mm: 0.25,
                    is_rapid: false,
                    is_filled: false,
                });
            }
            cur_pts = vec![[cur_x, cur_y, 0.0]];
        } else if cur_pts.len() < MAX_POLYLINE_POINTS {
            cur_pts.push([cur_x, cur_y, 0.0]);
        }
    }

    if cur_pts.len() >= 2 && doc.entities.len() < MAX_CAD_ENTITIES {
        doc.entities.push(CadEntity::Polyline {
            points: cur_pts,
            closed: false,
            layer: format!("Thread_{thread_idx}"),
            width_mm: 0.25,
            is_rapid: false,
            is_filled: false,
        });
    }

    if doc.entities.is_empty() {
        return Err(Error::codec("dst", "no Tajima DST stitches found"));
    }
    Ok(doc)
}

fn decode_dst_delta(b0: u8, b1: u8, b2: u8) -> (i32, i32) {
    let mut x = 0i32;
    let mut y = 0i32;
    if (b0 & 0x01) != 0 {
        x += 1;
    }
    if (b0 & 0x02) != 0 {
        x -= 1;
    }
    if (b0 & 0x04) != 0 {
        x += 9;
    }
    if (b0 & 0x08) != 0 {
        x -= 9;
    }
    if (b0 & 0x80) != 0 {
        y += 1;
    }
    if (b0 & 0x40) != 0 {
        y -= 1;
    }
    if (b0 & 0x20) != 0 {
        y += 9;
    }
    if (b0 & 0x10) != 0 {
        y -= 9;
    }

    if (b1 & 0x01) != 0 {
        x += 3;
    }
    if (b1 & 0x02) != 0 {
        x -= 3;
    }
    if (b1 & 0x04) != 0 {
        x += 27;
    }
    if (b1 & 0x08) != 0 {
        x -= 27;
    }
    if (b1 & 0x80) != 0 {
        y += 3;
    }
    if (b1 & 0x40) != 0 {
        y -= 3;
    }
    if (b1 & 0x20) != 0 {
        y += 27;
    }
    if (b1 & 0x10) != 0 {
        y -= 27;
    }

    if (b2 & 0x04) != 0 {
        x += 81;
    }
    if (b2 & 0x08) != 0 {
        x -= 81;
    }
    if (b2 & 0x20) != 0 {
        y += 81;
    }
    if (b2 & 0x10) != 0 {
        y -= 81;
    }
    (x, y)
}

fn encode_dst_delta(mut dx: i32, mut dy: i32, flags: u8) -> [u8; 3] {
    let mut b0 = 0u8;
    let mut b1 = 0u8;
    let mut b2 = flags | 0x03;

    if dx >= 41 {
        b2 |= 0x04;
        dx -= 81;
    } else if dx <= -41 {
        b2 |= 0x08;
        dx += 81;
    }
    if dx >= 14 {
        b1 |= 0x04;
        dx -= 27;
    } else if dx <= -14 {
        b1 |= 0x08;
        dx += 27;
    }
    if dx >= 5 {
        b0 |= 0x04;
        dx -= 9;
    } else if dx <= -5 {
        b0 |= 0x08;
        dx += 9;
    }
    if dx >= 2 {
        b1 |= 0x01;
        dx -= 3;
    } else if dx <= -2 {
        b1 |= 0x02;
        dx += 3;
    }
    if dx >= 1 {
        b0 |= 0x01;
    } else if dx <= -1 {
        b0 |= 0x02;
    }

    if dy >= 41 {
        b2 |= 0x20;
        dy -= 81;
    } else if dy <= -41 {
        b2 |= 0x10;
        dy += 81;
    }
    if dy >= 14 {
        b1 |= 0x20;
        dy -= 27;
    } else if dy <= -14 {
        b1 |= 0x10;
        dy += 27;
    }
    if dy >= 5 {
        b0 |= 0x20;
        dy -= 9;
    } else if dy <= -5 {
        b0 |= 0x10;
        dy += 9;
    }
    if dy >= 2 {
        b1 |= 0x80;
        dy -= 3;
    } else if dy <= -2 {
        b1 |= 0x40;
        dy += 3;
    }
    if dy >= 1 {
        b0 |= 0x80;
    } else if dy <= -1 {
        b0 |= 0x40;
    }

    [b0, b1, b2]
}

// ============================================================================
// Encoders (All 9 CAD/PCB/CAM Formats + Blueprint SVG, Raster, PDF, 3D, BOM)
// ============================================================================

fn encode_target(doc: &CadDocument, target: Format, quality: Option<u8>) -> Result<Vec<u8>> {
    match target {
        Format::Dxf => Ok(encode_dxf(doc).into_bytes()),
        Format::Gcode => Ok(encode_gcode(doc).into_bytes()),
        Format::Hpgl => Ok(encode_hpgl(doc).into_bytes()),
        Format::Gerber => Ok(encode_gerber(doc).into_bytes()),
        Format::Excellon => Ok(encode_excellon(doc).into_bytes()),
        Format::KicadPcb => Ok(encode_kicad_pcb(doc).into_bytes()),
        Format::Step => Ok(encode_step(doc).into_bytes()),
        Format::Iges => Ok(encode_iges(doc).into_bytes()),
        Format::Dst => Ok(encode_dst(doc)),
        Format::Svg => Ok(render_blueprint_svg(doc).into_bytes()),
        Format::Png | Format::Webp | Format::Jpeg => {
            let svg = render_blueprint_svg(doc);
            render_svg_to_raster(&svg, target, quality)
        }
        Format::Pdf => {
            let md = encode_bom_markdown(doc);
            document::process(Format::Markdown, md.as_bytes(), Format::Pdf, &[], quality)
                .map(|(b, _)| b)
        }
        Format::Html => Ok(render_cad_html(doc).into_bytes()),
        Format::Obj | Format::Stl | Format::Ply | Format::Glb => {
            let mesh = build_cad_extruded_mesh(doc);
            mesh_pro::encode_mesh(&mesh, target)
        }
        Format::JsonData => Ok(encode_bom_json(doc).into_bytes()),
        Format::Csv => Ok(encode_bom_csv(doc).into_bytes()),
        Format::Markdown | Format::Ascii => Ok(encode_bom_markdown(doc).into_bytes()),
        Format::Plist => {
            let info = build_inspection(doc, doc.source_format, 0);
            let plist = formats_ext::encode_plist(&info);
            Ok(plist.into_bytes())
        }
        Format::DataUri => {
            let svg = render_blueprint_svg(doc);
            let uri = formats_ext::encode_data_uri(Format::Svg, svg.as_bytes());
            Ok(uri.into_bytes())
        }
        other => Err(Error::codec(
            other.extension(),
            format!("unsupported CAD export target {other}"),
        )),
    }
}

#[expect(clippy::too_many_lines, reason = "emits complete R12 DXF HEADER, TABLES, and ENTITIES sections")]
fn encode_dxf(doc: &CadDocument) -> String {
    let mut out = String::with_capacity(doc.entities.len() * 64 + 512);
    out.push_str("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n");

    let layers: BTreeSet<&str> = doc.entities.iter().map(CadEntity::layer).collect();
    out.push_str("0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n");
    for (idx, layer) in layers.iter().enumerate() {
        let aci = ((idx % 6) + 1) as u32;
        let _ = write!(out, "0\nLAYER\n2\n{layer}\n70\n0\n62\n{aci}\n6\nCONTINUOUS\n");
    }
    out.push_str("0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");

    for e in &doc.entities {
        if e.is_rapid() {
            continue;
        }
        match e {
            CadEntity::Line {
                x1,
                y1,
                z1,
                x2,
                y2,
                z2,
                layer,
                ..
            } => {
                let _ = write!(
                    out,
                    "0\nLINE\n8\n{layer}\n10\n{x1:.4}\n20\n{y1:.4}\n30\n{z1:.4}\n11\n{x2:.4}\n21\n{y2:.4}\n31\n{z2:.4}\n"
                );
            }
            CadEntity::Polyline {
                points,
                closed,
                layer,
                ..
            } => {
                let flag = i32::from(*closed);
                let _ = write!(
                    out,
                    "0\nLWPOLYLINE\n8\n{layer}\n90\n{}\n70\n{flag}\n",
                    points.len()
                );
                for p in points {
                    let _ = write!(out, "10\n{:.4}\n20\n{:.4}\n", p[0], p[1]);
                }
            }
            CadEntity::Circle {
                cx, cy, z, r, layer, ..
            } => {
                let _ = write!(
                    out,
                    "0\nCIRCLE\n8\n{layer}\n10\n{cx:.4}\n20\n{cy:.4}\n30\n{z:.4}\n40\n{r:.4}\n"
                );
            }
            CadEntity::Arc {
                cx,
                cy,
                z,
                r,
                start_deg,
                end_deg,
                ccw,
                layer,
                ..
            } => {
                let (a0, a1) = if *ccw {
                    (*start_deg, *end_deg)
                } else {
                    (*end_deg, *start_deg)
                };
                let _ = write!(
                    out,
                    "0\nARC\n8\n{layer}\n10\n{cx:.4}\n20\n{cy:.4}\n30\n{z:.4}\n40\n{r:.4}\n50\n{a0:.3}\n51\n{a1:.3}\n"
                );
            }
            CadEntity::Pad {
                cx,
                cy,
                width_mm,
                height_mm,
                drill_mm,
                shape,
                layer,
                ..
            } => {
                if *shape == PadShape::Circle {
                    let _ = write!(
                        out,
                        "0\nCIRCLE\n8\n{layer}\n10\n{cx:.4}\n20\n{cy:.4}\n30\n0.0\n40\n{:.4}\n",
                        width_mm * 0.5
                    );
                } else {
                    let hw = width_mm * 0.5;
                    let hh = height_mm * 0.5;
                    let _ = write!(
                        out,
                        "0\nLWPOLYLINE\n8\n{layer}\n90\n4\n70\n1\n10\n{:.4}\n20\n{:.4}\n10\n{:.4}\n20\n{:.4}\n10\n{:.4}\n20\n{:.4}\n10\n{:.4}\n20\n{:.4}\n",
                        cx - hw,
                        cy - hh,
                        cx + hw,
                        cy - hh,
                        cx + hw,
                        cy + hh,
                        cx - hw,
                        cy + hh
                    );
                }
                if let Some(d) = drill_mm
                    && *d > 0.0
                {
                    let _ = write!(
                        out,
                        "0\nCIRCLE\n8\nDrill\n10\n{cx:.4}\n20\n{cy:.4}\n30\n0.0\n40\n{:.4}\n",
                        d * 0.5
                    );
                }
            }
            CadEntity::Drill {
                cx,
                cy,
                diameter_mm,
                layer,
                ..
            } => {
                let _ = write!(
                    out,
                    "0\nCIRCLE\n8\n{layer}\n10\n{cx:.4}\n20\n{cy:.4}\n30\n0.0\n40\n{:.4}\n",
                    diameter_mm * 0.5
                );
            }
            CadEntity::Text {
                x,
                y,
                text,
                height_mm,
                layer,
            } => {
                let _ = write!(
                    out,
                    "0\nTEXT\n8\n{layer}\n10\n{x:.4}\n20\n{y:.4}\n30\n0.0\n40\n{height_mm:.3}\n1\n{text}\n"
                );
            }
        }
    }

    out.push_str("0\nENDSEC\n0\nEOF\n");
    out
}

#[expect(clippy::too_many_lines, reason = "emits G-Code header, rapids, linear/arc cuts, and drill cycles")]
fn encode_gcode(doc: &CadDocument) -> String {
    let mut out = String::with_capacity(doc.entities.len() * 48 + 256);
    let title = doc.title.as_deref().unwrap_or("CAD Toolpath");
    let _ = writeln!(out, "; Export2 G-Code - {title}");
    let _ = writeln!(out, "G21 ; Millimeters");
    let _ = writeln!(out, "G90 ; Absolute positioning");
    let _ = writeln!(out, "G0 Z5.000 ; Safe retract");
    let _ = writeln!(out, "M3 S12000");

    let feed = doc.feed_rate_mm_min.max(100.0);
    let mut active_layer = String::new();

    for e in &doc.entities {
        if e.is_rapid() {
            continue;
        }
        if e.layer() != active_layer {
            e.layer().clone_into(&mut active_layer);
            let _ = writeln!(out, ";LAYER:{active_layer}");
        }
        match e {
            CadEntity::Line {
                x1,
                y1,
                z1,
                x2,
                y2,
                z2,
                ..
            } => {
                let cut_z = if z1.abs() > 1e-4 { *z1 } else { -1.0 };
                let end_z = if z2.abs() > 1e-4 { *z2 } else { cut_z };
                let _ = writeln!(out, "G0 Z5.000");
                let _ = writeln!(out, "G0 X{x1:.3} Y{y1:.3}");
                let _ = writeln!(out, "G1 Z{cut_z:.3} F{:.0}", feed * 0.5);
                let _ = writeln!(out, "G1 X{x2:.3} Y{y2:.3} Z{end_z:.3} F{feed:.0}");
            }
            CadEntity::Polyline { points, closed, .. } if points.len() >= 2 => {
                let first = points[0];
                let cut_z = if first[2].abs() > 1e-4 {
                    first[2]
                } else {
                    -1.0
                };
                let _ = writeln!(out, "G0 Z5.000");
                let _ = writeln!(out, "G0 X{:.3} Y{:.3}", first[0], first[1]);
                let _ = writeln!(out, "G1 Z{cut_z:.3} F{:.0}", feed * 0.5);
                for p in &points[1..] {
                    let _ = writeln!(out, "G1 X{:.3} Y{:.3} F{feed:.0}", p[0], p[1]);
                }
                if *closed {
                    let _ = writeln!(out, "G1 X{:.3} Y{:.3} F{feed:.0}", first[0], first[1]);
                }
            }
            CadEntity::Circle { cx, cy, r, .. } => {
                let sx = cx + r;
                let _ = writeln!(out, "G0 Z5.000");
                let _ = writeln!(out, "G0 X{sx:.3} Y{cy:.3}");
                let _ = writeln!(out, "G1 Z-1.000 F{:.0}", feed * 0.5);
                let _ = writeln!(out, "G3 X{sx:.3} Y{cy:.3} I{:.3} J0.000 F{feed:.0}", -r);
            }
            CadEntity::Arc {
                cx,
                cy,
                r,
                start_deg,
                end_deg,
                ccw,
                ..
            } => {
                let sr = start_deg.to_radians();
                let er = end_deg.to_radians();
                let sx = cx + r * sr.cos();
                let sy = cy + r * sr.sin();
                let ex = cx + r * er.cos();
                let ey = cy + r * er.sin();
                let cmd = if *ccw { "G3" } else { "G2" };
                let _ = writeln!(out, "G0 Z5.000");
                let _ = writeln!(out, "G0 X{sx:.3} Y{sy:.3}");
                let _ = writeln!(out, "G1 Z-1.000 F{:.0}", feed * 0.5);
                let _ = writeln!(
                    out,
                    "{cmd} X{ex:.3} Y{ey:.3} I{:.3} J{:.3} F{feed:.0}",
                    cx - sx,
                    cy - sy
                );
            }
            CadEntity::Drill {
                cx, cy, slot_end, ..
            } => {
                let _ = writeln!(out, "G0 Z5.000");
                let _ = writeln!(out, "G0 X{cx:.3} Y{cy:.3}");
                let _ = writeln!(out, "G1 Z-2.000 F{:.0}", feed * 0.35);
                if let Some([ex, ey]) = slot_end {
                    let _ = writeln!(out, "G1 X{ex:.3} Y{ey:.3} F{:.0}", feed * 0.5);
                }
                let _ = writeln!(out, "G0 Z5.000");
            }
            CadEntity::Pad {
                cx, cy, width_mm, ..
            } => {
                let r = (width_mm * 0.5).max(0.1);
                let _ = writeln!(out, "G0 Z5.000");
                let _ = writeln!(out, "G0 X{:.3} Y{cy:.3}", cx + r);
                let _ = writeln!(out, "G1 Z-0.200 F{:.0}", feed * 0.5);
                let _ = writeln!(
                    out,
                    "G3 X{:.3} Y{cy:.3} I{:.3} J0.000 F{feed:.0}",
                    cx + r,
                    -r
                );
            }
            _ => {}
        }
    }

    out.push_str("G0 Z5.000\nM5\nM30\n");
    out
}

#[expect(clippy::too_many_lines, reason = "emits HP-GL/2 pen changes, polylines, circles, arcs, rectangles, and labels")]
fn encode_hpgl(doc: &CadDocument) -> String {
    let mut out = String::with_capacity(doc.entities.len() * 32 + 64);
    out.push_str("IN;SP1;");

    let mut layer_pen: BTreeMap<&str, usize> = BTreeMap::new();
    let mut current_pen = 1usize;

    for e in &doc.entities {
        if e.is_rapid() {
            continue;
        }
        let next_pen_idx = layer_pen.len() + 1;
        let pen = *layer_pen.entry(e.layer()).or_insert(((next_pen_idx - 1) % 8) + 1);
        if pen != current_pen {
            let _ = write!(out, "SP{pen};");
            current_pen = pen;
        }
        match e {
            CadEntity::Line { x1, y1, x2, y2, .. } => {
                let _ = write!(
                    out,
                    "PU{},{};PD{},{};",
                    (x1 * HPGL_UNITS_PER_MM).round() as i64,
                    (y1 * HPGL_UNITS_PER_MM).round() as i64,
                    (x2 * HPGL_UNITS_PER_MM).round() as i64,
                    (y2 * HPGL_UNITS_PER_MM).round() as i64
                );
            }
            CadEntity::Polyline { points, closed, .. } if points.len() >= 2 => {
                let f = points[0];
                let _ = write!(
                    out,
                    "PU{},{};PD",
                    (f[0] * HPGL_UNITS_PER_MM).round() as i64,
                    (f[1] * HPGL_UNITS_PER_MM).round() as i64
                );
                for (i, p) in points.iter().skip(1).enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    let _ = write!(
                        out,
                        "{},{}",
                        (p[0] * HPGL_UNITS_PER_MM).round() as i64,
                        (p[1] * HPGL_UNITS_PER_MM).round() as i64
                    );
                }
                if *closed {
                    let _ = write!(
                        out,
                        ",{},{}",
                        (f[0] * HPGL_UNITS_PER_MM).round() as i64,
                        (f[1] * HPGL_UNITS_PER_MM).round() as i64
                    );
                }
                out.push(';');
            }
            CadEntity::Circle { cx, cy, r, .. } => {
                let _ = write!(
                    out,
                    "PU{},{};CI{};",
                    (cx * HPGL_UNITS_PER_MM).round() as i64,
                    (cy * HPGL_UNITS_PER_MM).round() as i64,
                    (r * HPGL_UNITS_PER_MM).round().max(1.0) as i64
                );
            }
            CadEntity::Arc {
                cx,
                cy,
                r,
                start_deg,
                end_deg,
                ccw,
                ..
            } => {
                let pts = sample_arc(*cx, *cy, *r, *start_deg, *end_deg, *ccw, 24);
                if let Some(f) = pts.first() {
                    let _ = write!(
                        out,
                        "PU{},{};PD",
                        (f[0] * HPGL_UNITS_PER_MM).round() as i64,
                        (f[1] * HPGL_UNITS_PER_MM).round() as i64
                    );
                    for (i, p) in pts.iter().skip(1).enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        let _ = write!(
                            out,
                            "{},{}",
                            (p[0] * HPGL_UNITS_PER_MM).round() as i64,
                            (p[1] * HPGL_UNITS_PER_MM).round() as i64
                        );
                    }
                    out.push(';');
                }
            }
            CadEntity::Pad {
                cx,
                cy,
                width_mm,
                height_mm,
                shape,
                ..
            } => {
                if *shape == PadShape::Circle {
                    let _ = write!(
                        out,
                        "PU{},{};CI{};",
                        (cx * HPGL_UNITS_PER_MM).round() as i64,
                        (cy * HPGL_UNITS_PER_MM).round() as i64,
                        (width_mm * 0.5 * HPGL_UNITS_PER_MM).round().max(1.0) as i64
                    );
                } else {
                    let hw = width_mm * 0.5;
                    let hh = height_mm * 0.5;
                    let _ = write!(
                        out,
                        "PU{},{};EA{},{};",
                        ((cx - hw) * HPGL_UNITS_PER_MM).round() as i64,
                        ((cy - hh) * HPGL_UNITS_PER_MM).round() as i64,
                        ((cx + hw) * HPGL_UNITS_PER_MM).round() as i64,
                        ((cy + hh) * HPGL_UNITS_PER_MM).round() as i64
                    );
                }
            }
            CadEntity::Drill {
                cx,
                cy,
                diameter_mm,
                ..
            } => {
                let _ = write!(
                    out,
                    "PU{},{};CI{};",
                    (cx * HPGL_UNITS_PER_MM).round() as i64,
                    (cy * HPGL_UNITS_PER_MM).round() as i64,
                    (diameter_mm * 0.5 * HPGL_UNITS_PER_MM).round().max(1.0) as i64
                );
            }
            CadEntity::Text { x, y, text, .. } => {
                let _ = write!(
                    out,
                    "PU{},{};LB{}\x03;",
                    (x * HPGL_UNITS_PER_MM).round() as i64,
                    (y * HPGL_UNITS_PER_MM).round() as i64,
                    text.replace(';', "")
                );
            }
            CadEntity::Polyline { .. } => {}
        }
    }

    out.push_str("PU;SP0;\n");
    out
}

#[expect(clippy::too_many_lines, reason = "emits RS-274X / Gerber X2 aperture definitions, traces, pads, and regions")]
fn encode_gerber(doc: &CadDocument) -> String {
    let mut out = String::with_capacity(doc.entities.len() * 48 + 256);
    out.push_str("G04 Generated by Export2 CAD/CAM Engine*\n");
    out.push_str("%TF.FileFunction,Copper,L1,Top*%\n");
    out.push_str("%FSLAX46Y46*%\n");
    out.push_str("%MOMM*%\n");

    // Collect distinct aperture specs (shape, width, height) -> D-code >= 10
    let mut ap_map: BTreeMap<(u8, i64, i64), u32> = BTreeMap::new();
    let mut next_d = 10u32;
    let ap_key = |shape: PadShape, w: f64, h: f64| -> (u8, i64, i64) {
        let sk = match shape {
            PadShape::Circle => 0u8,
            PadShape::Rect => 1u8,
            PadShape::Obround => 2u8,
        };
        (
            sk,
            (w.max(0.05) * 1000.0).round() as i64,
            (h.max(0.05) * 1000.0).round() as i64,
        )
    };
    let mut register_ap = |shape: PadShape, w: f64, h: f64| {
        let key = ap_key(shape, w, h);
        ap_map.entry(key).or_insert_with(|| {
            let d = next_d;
            next_d += 1;
            d
        });
    };

    // Pre-pass to register apertures
    for e in &doc.entities {
        if e.is_rapid() {
            continue;
        }
        match e {
            CadEntity::Line { width_mm, .. }
            | CadEntity::Polyline { width_mm, .. }
            | CadEntity::Circle { width_mm, .. }
            | CadEntity::Arc { width_mm, .. } => {
                register_ap(PadShape::Circle, *width_mm, *width_mm);
            }
            CadEntity::Pad {
                shape,
                width_mm,
                height_mm,
                ..
            } => {
                register_ap(*shape, *width_mm, *height_mm);
            }
            CadEntity::Drill { diameter_mm, .. } => {
                register_ap(PadShape::Circle, *diameter_mm, *diameter_mm);
            }
            CadEntity::Text { .. } => {}
        }
    }
    drop(register_ap);
    if ap_map.is_empty() {
        ap_map.insert(ap_key(PadShape::Circle, 0.25, 0.25), 10);
    }

    for (&(sk, wk, hk), &d) in &ap_map {
        let w = (wk as f64) / 1000.0;
        let h = (hk as f64) / 1000.0;
        match sk {
            1 => {
                let _ = writeln!(out, "%ADD{d}R,{w:.4}X{h:.4}*%");
            }
            2 => {
                let _ = writeln!(out, "%ADD{d}O,{w:.4}X{h:.4}*%");
            }
            _ => {
                let _ = writeln!(out, "%ADD{d}C,{w:.4}*%");
            }
        }
    }

    let lookup_ap = |shape: PadShape, w: f64, h: f64| -> u32 {
        ap_map.get(&ap_key(shape, w, h)).copied().unwrap_or(10)
    };

    let mut cur_d = 0u32;
    let g_coord = |v: f64| -> i64 { (v * 1_000_000.0).round() as i64 };

    out.push_str("G01*\n");
    for e in &doc.entities {
        if e.is_rapid() {
            continue;
        }
        match e {
            CadEntity::Line {
                x1,
                y1,
                x2,
                y2,
                width_mm,
                ..
            } => {
                let d = lookup_ap(PadShape::Circle, *width_mm, *width_mm);
                if d != cur_d {
                    let _ = writeln!(out, "D{d}*");
                    cur_d = d;
                }
                let _ = writeln!(out, "X{}Y{}D02*", g_coord(*x1), g_coord(*y1));
                let _ = writeln!(out, "X{}Y{}D01*", g_coord(*x2), g_coord(*y2));
            }
            CadEntity::Polyline {
                points,
                closed,
                width_mm,
                is_filled,
                ..
            } if points.len() >= 2 => {
                if *is_filled && *closed && points.len() >= 3 {
                    out.push_str("G36*\n");
                    let _ = writeln!(out, "X{}Y{}D02*", g_coord(points[0][0]), g_coord(points[0][1]));
                    for p in &points[1..] {
                        let _ = writeln!(out, "X{}Y{}D01*", g_coord(p[0]), g_coord(p[1]));
                    }
                    let _ = writeln!(out, "X{}Y{}D01*", g_coord(points[0][0]), g_coord(points[0][1]));
                    out.push_str("G37*\n");
                } else {
                    let d = lookup_ap(PadShape::Circle, *width_mm, *width_mm);
                    if d != cur_d {
                        let _ = writeln!(out, "D{d}*");
                        cur_d = d;
                    }
                    let _ = writeln!(out, "X{}Y{}D02*", g_coord(points[0][0]), g_coord(points[0][1]));
                    for p in &points[1..] {
                        let _ = writeln!(out, "X{}Y{}D01*", g_coord(p[0]), g_coord(p[1]));
                    }
                    if *closed {
                        let _ =
                            writeln!(out, "X{}Y{}D01*", g_coord(points[0][0]), g_coord(points[0][1]));
                    }
                }
            }
            CadEntity::Circle {
                cx,
                cy,
                r,
                width_mm,
                ..
            } => {
                let d = lookup_ap(PadShape::Circle, *width_mm, *width_mm);
                if d != cur_d {
                    let _ = writeln!(out, "D{d}*");
                    cur_d = d;
                }
                let pts = sample_arc(*cx, *cy, *r, 0.0, 360.0, true, 32);
                if let Some(f) = pts.first() {
                    let _ = writeln!(out, "X{}Y{}D02*", g_coord(f[0]), g_coord(f[1]));
                    for p in &pts[1..] {
                        let _ = writeln!(out, "X{}Y{}D01*", g_coord(p[0]), g_coord(p[1]));
                    }
                }
            }
            CadEntity::Arc {
                cx,
                cy,
                r,
                start_deg,
                end_deg,
                ccw,
                width_mm,
                ..
            } => {
                let d = lookup_ap(PadShape::Circle, *width_mm, *width_mm);
                if d != cur_d {
                    let _ = writeln!(out, "D{d}*");
                    cur_d = d;
                }
                let pts = sample_arc(*cx, *cy, *r, *start_deg, *end_deg, *ccw, 24);
                if let Some(f) = pts.first() {
                    let _ = writeln!(out, "X{}Y{}D02*", g_coord(f[0]), g_coord(f[1]));
                    for p in &pts[1..] {
                        let _ = writeln!(out, "X{}Y{}D01*", g_coord(p[0]), g_coord(p[1]));
                    }
                }
            }
            CadEntity::Pad {
                cx,
                cy,
                shape,
                width_mm,
                height_mm,
                ..
            } => {
                let d = lookup_ap(*shape, *width_mm, *height_mm);
                if d != cur_d {
                    let _ = writeln!(out, "D{d}*");
                    cur_d = d;
                }
                let _ = writeln!(out, "X{}Y{}D03*", g_coord(*cx), g_coord(*cy));
            }
            CadEntity::Drill {
                cx,
                cy,
                diameter_mm,
                ..
            } => {
                let d = lookup_ap(PadShape::Circle, *diameter_mm, *diameter_mm);
                if d != cur_d {
                    let _ = writeln!(out, "D{d}*");
                    cur_d = d;
                }
                let _ = writeln!(out, "X{}Y{}D03*", g_coord(*cx), g_coord(*cy));
            }
            _ => {}
        }
    }

    out.push_str("M02*\n");
    out
}

fn encode_excellon(doc: &CadDocument) -> String {
    type DrillHit = (f64, f64, Option<[f64; 2]>);
    let mut drills_by_dia: BTreeMap<i64, Vec<DrillHit>> = BTreeMap::new();
    for e in &doc.entities {
        match e {
            CadEntity::Drill {
                cx,
                cy,
                diameter_mm,
                slot_end,
                ..
            } => {
                let key = (diameter_mm.max(0.1) * 1000.0).round() as i64;
                drills_by_dia
                    .entry(key)
                    .or_default()
                    .push((*cx, *cy, *slot_end));
            }
            CadEntity::Pad {
                cx,
                cy,
                drill_mm,
                width_mm,
                ..
            } => {
                let dia = drill_mm.unwrap_or(*width_mm * 0.5).max(0.3);
                let key = (dia * 1000.0).round() as i64;
                drills_by_dia.entry(key).or_default().push((*cx, *cy, None));
            }
            CadEntity::Circle { cx, cy, r, .. } => {
                let key = ((r * 2.0).max(0.2) * 1000.0).round() as i64;
                drills_by_dia.entry(key).or_default().push((*cx, *cy, None));
            }
            _ => {}
        }
    }
    // Fallback: emit vertices of cutting paths as pilot holes when source has no circles/drills.
    if drills_by_dia.is_empty() {
        for e in &doc.entities {
            if !e.is_rapid()
                && let Some([x, y]) = e.start_xy()
            {
                drills_by_dia.entry(800).or_default().push((x, y, None));
            }
        }
    }

    let mut out = String::from("M48\n; Export2 Excellon NC Drill\nMETRIC,TZ\n");
    let keys: Vec<i64> = drills_by_dia.keys().copied().collect();
    for (idx, &k) in keys.iter().enumerate() {
        let _ = writeln!(out, "T{:02}C{:.3}", idx + 1, (k as f64) / 1000.0);
    }
    out.push_str("%\nG90\nG05\n");

    for (idx, &k) in keys.iter().enumerate() {
        let _ = writeln!(out, "T{:02}", idx + 1);
        if let Some(hits) = drills_by_dia.get(&k) {
            for &(x, y, slot) in hits {
                if let Some([ex, ey]) = slot {
                    let _ = writeln!(out, "X{x:.3}Y{y:.3}G85X{ex:.3}Y{ey:.3}");
                } else {
                    let _ = writeln!(out, "X{x:.3}Y{y:.3}");
                }
            }
        }
    }
    out.push_str("T0\nM30\n");
    out
}

#[expect(clippy::too_many_lines, reason = "emits KiCad S-expression PCB with traces, vias, footprints, and outlines")]
fn encode_kicad_pcb(doc: &CadDocument) -> String {
    let mut out = String::with_capacity(doc.entities.len() * 72 + 256);
    out.push_str("(kicad_pcb (version 20240108) (generator \"export2\")\n");
    if let Some(title) = &doc.title {
        let _ = writeln!(
            out,
            "  (title_block (title \"{}\"))",
            title.replace('"', "'")
        );
    }
    out.push_str(
        "  (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user) (37 \"F.SilkS\" user))\n",
    );
    out.push_str("  (net 0 \"\")\n");

    for e in &doc.entities {
        if e.is_rapid() {
            continue;
        }
        let layer = e.layer().replace('"', "");
        match e {
            CadEntity::Line {
                x1,
                y1,
                x2,
                y2,
                width_mm,
                ..
            } => {
                if layer.contains("Cu") {
                    let _ = writeln!(
                        out,
                        "  (segment (start {x1:.3} {y1:.3}) (end {x2:.3} {y2:.3}) (width {width_mm:.3}) (layer \"{layer}\") (net 0))"
                    );
                } else {
                    let _ = writeln!(
                        out,
                        "  (gr_line (start {x1:.3} {y1:.3}) (end {x2:.3} {y2:.3}) (layer \"{layer}\") (width {width_mm:.3}))"
                    );
                }
            }
            CadEntity::Polyline {
                points,
                closed,
                width_mm,
                ..
            } if points.len() >= 2 => {
                for w in points.windows(2) {
                    let _ = writeln!(
                        out,
                        "  (gr_line (start {:.3} {:.3}) (end {:.3} {:.3}) (layer \"{layer}\") (width {width_mm:.3}))",
                        w[0][0], w[0][1], w[1][0], w[1][1]
                    );
                }
                if *closed
                    && let (Some(a), Some(b)) = (points.last(), points.first())
                {
                    let _ = writeln!(
                        out,
                        "  (gr_line (start {:.3} {:.3}) (end {:.3} {:.3}) (layer \"{layer}\") (width {width_mm:.3}))",
                        a[0], a[1], b[0], b[1]
                    );
                }
            }
            CadEntity::Circle {
                cx,
                cy,
                r,
                width_mm,
                ..
            } => {
                let _ = writeln!(
                    out,
                    "  (gr_circle (center {cx:.3} {cy:.3}) (end {:.3} {cy:.3}) (layer \"{layer}\") (width {width_mm:.3}))",
                    cx + r
                );
            }
            CadEntity::Arc {
                cx,
                cy,
                r,
                start_deg,
                end_deg,
                ccw,
                width_mm,
                ..
            } => {
                let pts = sample_arc(*cx, *cy, *r, *start_deg, *end_deg, *ccw, 16);
                for w in pts.windows(2) {
                    let _ = writeln!(
                        out,
                        "  (gr_line (start {:.3} {:.3}) (end {:.3} {:.3}) (layer \"{layer}\") (width {width_mm:.3}))",
                        w[0][0], w[0][1], w[1][0], w[1][1]
                    );
                }
            }
            CadEntity::Pad {
                cx,
                cy,
                width_mm,
                height_mm,
                drill_mm,
                shape,
                ..
            } => {
                let shape_s = match shape {
                    PadShape::Circle => "circle",
                    PadShape::Rect => "rect",
                    PadShape::Obround => "oval",
                };
                if let Some(d) = drill_mm {
                    let _ = writeln!(
                        out,
                        "  (via (at {cx:.3} {cy:.3}) (size {:.3}) (drill {d:.3}) (layers \"F.Cu\" \"B.Cu\") (net 0))",
                        width_mm.max(*height_mm)
                    );
                } else {
                    let _ = writeln!(
                        out,
                        "  (footprint \"Pad\" (layer \"F.Cu\") (at {cx:.3} {cy:.3}) (pad \"1\" smd {shape_s} (at 0 0) (size {width_mm:.3} {height_mm:.3}) (layers \"F.Cu\")))"
                    );
                }
            }
            CadEntity::Drill {
                cx,
                cy,
                diameter_mm,
                ..
            } => {
                let _ = writeln!(
                    out,
                    "  (via (at {cx:.3} {cy:.3}) (size {:.3}) (drill {diameter_mm:.3}) (layers \"F.Cu\" \"B.Cu\") (net 0))",
                    diameter_mm * 1.6
                );
            }
            CadEntity::Text { x, y, text, .. } => {
                let _ = writeln!(
                    out,
                    "  (gr_text \"{}\" (at {x:.3} {y:.3}) (layer \"{layer}\"))",
                    text.replace('"', "'")
                );
            }
            CadEntity::Polyline { .. } => {}
        }
    }

    out.push_str(")\n");
    out
}

#[expect(clippy::too_many_lines, reason = "emits ISO 10303-21 STEP AP214 header and geometry entities")]
fn encode_step(doc: &CadDocument) -> String {
    let title = doc
        .title
        .as_deref()
        .unwrap_or("export2_cad")
        .replace('\'', "");
    let mut out = String::with_capacity(doc.entities.len() * 120 + 512);
    out.push_str("ISO-10303-21;\nHEADER;\n");
    out.push_str("FILE_DESCRIPTION(('Export2 Pure-Rust STEP AP214 Wireframe'),'2;1');\n");
    let _ = writeln!(
        out,
        "FILE_NAME('{title}.step','2026-01-01T00:00:00',('Export2'),('Export2'),'export2-core','','');"
    );
    out.push_str("FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n");

    let mut id = 1u32;
    let mut alloc = || {
        let cur = id;
        id += 1;
        cur
    };

    let dir_z = alloc();
    let _ = writeln!(out, "#{dir_z}=DIRECTION('',(0.,0.,1.));");
    let dir_x = alloc();
    let _ = writeln!(out, "#{dir_x}=DIRECTION('',(1.,0.,0.));");

    for e in &doc.entities {
        if e.is_rapid() {
            continue;
        }
        match e {
            CadEntity::Line {
                x1,
                y1,
                z1,
                x2,
                y2,
                z2,
                ..
            } => {
                let p1 = alloc();
                let p2 = alloc();
                let v1 = alloc();
                let v2 = alloc();
                let edge = alloc();
                let _ = writeln!(out, "#{p1}=CARTESIAN_POINT('',({x1:.4},{y1:.4},{z1:.4}));");
                let _ = writeln!(out, "#{p2}=CARTESIAN_POINT('',({x2:.4},{y2:.4},{z2:.4}));");
                let _ = writeln!(out, "#{v1}=VERTEX_POINT('',#{p1});");
                let _ = writeln!(out, "#{v2}=VERTEX_POINT('',#{p2});");
                let _ = writeln!(out, "#{edge}=EDGE_CURVE('',#{v1},#{v2},$,.T.);");
            }
            CadEntity::Polyline { points, closed, .. } if points.len() >= 2 => {
                let mut pt_ids = Vec::with_capacity(points.len() + usize::from(*closed));
                for p in points {
                    let pid = alloc();
                    let _ = writeln!(
                        out,
                        "#{pid}=CARTESIAN_POINT('',({:.4},{:.4},{:.4}));",
                        p[0], p[1], p[2]
                    );
                    pt_ids.push(pid);
                }
                if *closed && let Some(&first) = pt_ids.first() {
                    pt_ids.push(first);
                }
                let poly = alloc();
                let refs: Vec<String> = pt_ids.iter().map(|i| format!("#{i}")).collect();
                let _ = writeln!(out, "#{poly}=POLYLINE('',({}));", refs.join(","));
            }
            CadEntity::Circle { cx, cy, z, r, .. } => {
                let p = alloc();
                let ax = alloc();
                let c = alloc();
                let _ = writeln!(out, "#{p}=CARTESIAN_POINT('',({cx:.4},{cy:.4},{z:.4}));");
                let _ = writeln!(out, "#{ax}=AXIS2_PLACEMENT_3D('',#{p},#{dir_z},#{dir_x});");
                let _ = writeln!(out, "#{c}=CIRCLE('',#{ax},{r:.4});");
            }
            CadEntity::Arc {
                cx,
                cy,
                z,
                r,
                start_deg,
                end_deg,
                ccw,
                ..
            } => {
                let pts = sample_arc(*cx, *cy, *r, *start_deg, *end_deg, *ccw, 16);
                let mut pt_ids = Vec::with_capacity(pts.len());
                for p in pts {
                    let pid = alloc();
                    let _ = writeln!(
                        out,
                        "#{pid}=CARTESIAN_POINT('',({:.4},{:.4},{z:.4}));",
                        p[0], p[1]
                    );
                    pt_ids.push(pid);
                }
                let poly = alloc();
                let refs: Vec<String> = pt_ids.iter().map(|i| format!("#{i}")).collect();
                let _ = writeln!(out, "#{poly}=POLYLINE('',({}));", refs.join(","));
            }
            CadEntity::Pad {
                cx, cy, width_mm, ..
            } => {
                let p = alloc();
                let ax = alloc();
                let c = alloc();
                let _ = writeln!(out, "#{p}=CARTESIAN_POINT('',({cx:.4},{cy:.4},0.));");
                let _ = writeln!(out, "#{ax}=AXIS2_PLACEMENT_3D('',#{p},#{dir_z},#{dir_x});");
                let _ = writeln!(out, "#{c}=CIRCLE('',#{ax},{:.4});", width_mm * 0.5);
            }
            CadEntity::Drill {
                cx,
                cy,
                diameter_mm,
                ..
            } => {
                let p = alloc();
                let ax = alloc();
                let c = alloc();
                let _ = writeln!(out, "#{p}=CARTESIAN_POINT('',({cx:.4},{cy:.4},0.));");
                let _ = writeln!(out, "#{ax}=AXIS2_PLACEMENT_3D('',#{p},#{dir_z},#{dir_x});");
                let _ = writeln!(out, "#{c}=CIRCLE('',#{ax},{:.4});", diameter_mm * 0.5);
            }
            _ => {}
        }
    }

    out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    out
}

#[expect(clippy::too_many_lines, reason = "emits strictly formatted 80-column IGES 5.3 S/G/D/P/T sections")]
fn encode_iges(doc: &CadDocument) -> String {
    let mut start_lines = Vec::new();
    let mut global_lines = Vec::new();
    let mut dir_lines = Vec::new();
    let mut param_lines = Vec::new();

    start_lines.push(format_iges_line("Export2 IGES 5.3 CAD Export", 'S', 1));
    let global_body = "1H,,1H;,7HExport2,11Hexport2.igs,7HExport2,7HExport2,32,38,6,308,15,,1.0,2,2HMM,1,0.0,15H20260101.000000,0.001,1000.0,,,11,0;";
    for (idx, chunk) in global_body.as_bytes().chunks(72).enumerate() {
        let s = std::str::from_utf8(chunk).unwrap_or("");
        global_lines.push(format_iges_line(s, 'G', idx + 1));
    }

    let mut de_seq = 1usize;
    let mut p_seq = 1usize;
    let mut emit_entity = |etype: u32, params: &str| {
        let p_start = p_seq;
        let chunks: Vec<&[u8]> = params.as_bytes().chunks(64).collect();
        let line_count = chunks.len().max(1);
        for chunk in chunks {
            let body = std::str::from_utf8(chunk).unwrap_or("");
            let line = format!("{body:<64}{de_seq:>8}P{p_seq:>7}\n");
            param_lines.push(line);
            p_seq += 1;
        }
        let d1 = format!(
            "{etype:>8}{p_start:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}00000000D{:>7}\n",
            0, 0, 0, 0, 0, 0, de_seq
        );
        let d2 = format!(
            "{etype:>8}{:>8}{:>8}{line_count:>8}{:>8}{:>8}{:>8}{:>8}{:>8}D{:>7}\n",
            0,
            0,
            0,
            "",
            "",
            "",
            0,
            de_seq + 1
        );
        dir_lines.push(d1);
        dir_lines.push(d2);
        de_seq += 2;
    };

    for e in &doc.entities {
        if e.is_rapid() {
            continue;
        }
        match e {
            CadEntity::Line {
                x1,
                y1,
                z1,
                x2,
                y2,
                z2,
                ..
            } => {
                let p = format!("110,{x1:.4},{y1:.4},{z1:.4},{x2:.4},{y2:.4},{z2:.4};");
                emit_entity(110, &p);
            }
            CadEntity::Circle { cx, cy, z, r, .. } => {
                let sx = cx + r;
                let p = format!("100,{z:.4},{cx:.4},{cy:.4},{sx:.4},{cy:.4},{sx:.4},{cy:.4};");
                emit_entity(100, &p);
            }
            CadEntity::Arc {
                cx,
                cy,
                z,
                r,
                start_deg,
                end_deg,
                ..
            } => {
                let sx = cx + r * start_deg.to_radians().cos();
                let sy = cy + r * start_deg.to_radians().sin();
                let ex = cx + r * end_deg.to_radians().cos();
                let ey = cy + r * end_deg.to_radians().sin();
                let p = format!("100,{z:.4},{cx:.4},{cy:.4},{sx:.4},{sy:.4},{ex:.4},{ey:.4};");
                emit_entity(100, &p);
            }
            CadEntity::Polyline { points, closed, .. } if points.len() >= 2 => {
                let mut pts = points.clone();
                if *closed && let Some(&f) = points.first() {
                    pts.push(f);
                }
                let mut p = format!("106,1,{},{:.4}", pts.len(), pts[0][2]);
                for pt in &pts {
                    let _ = write!(p, ",{:.4},{:.4}", pt[0], pt[1]);
                }
                p.push(';');
                emit_entity(106, &p);
            }
            CadEntity::Drill { cx, cy, .. } | CadEntity::Pad { cx, cy, .. } => {
                let p = format!("116,{cx:.4},{cy:.4},0.0,0;");
                emit_entity(116, &p);
            }
            _ => {}
        }
    }

    let term = format!(
        "S{:>7}G{:>7}D{:>7}P{:>7}{:>40}T{:>7}\n",
        start_lines.len(),
        global_lines.len(),
        dir_lines.len(),
        param_lines.len(),
        "",
        1
    );

    let mut out = String::new();
    for l in start_lines {
        out.push_str(&l);
    }
    for l in global_lines {
        out.push_str(&l);
    }
    for l in dir_lines {
        out.push_str(&l);
    }
    for l in param_lines {
        out.push_str(&l);
    }
    out.push_str(&term);
    out
}

fn format_iges_line(body: &str, sec: char, seq: usize) -> String {
    let trimmed = if body.len() > 72 { &body[..72] } else { body };
    format!("{trimmed:<72}{sec}{seq:>7}\n")
}

#[expect(
    clippy::too_many_lines,
    reason = "emits Tajima DST 512-byte header and 3-byte balanced-ternary stitch stream"
)]
fn encode_dst(doc: &CadDocument) -> Vec<u8> {
    let mut stitches: Vec<[u8; 3]> = Vec::new();
    let mut cur_x = 0i32; // in 0.1 mm units
    let mut cur_y = 0i32;
    let mut min_x = 0i32;
    let mut max_x = 0i32;
    let mut min_y = 0i32;
    let mut max_y = 0i32;
    let mut color_changes = 0usize;
    let mut active_layer = String::new();

    let mut move_to = |tx: i32, ty: i32, is_jump: bool, stitches: &mut Vec<[u8; 3]>| {
        let mut rx = tx - cur_x;
        let mut ry = ty - cur_y;
        while rx != 0 || ry != 0 {
            let step_x = rx.clamp(-121, 121);
            let step_y = ry.clamp(-121, 121);
            let flags = if is_jump { 0x80 } else { 0x00 };
            stitches.push(encode_dst_delta(step_x, step_y, flags));
            cur_x += step_x;
            cur_y += step_y;
            min_x = min_x.min(cur_x);
            max_x = max_x.max(cur_x);
            min_y = min_y.min(cur_y);
            max_y = max_y.max(cur_y);
            rx -= step_x;
            ry -= step_y;
        }
    };

    for e in &doc.entities {
        if e.is_rapid() {
            continue;
        }
        if !active_layer.is_empty() && e.layer() != active_layer {
            stitches.push([0x00, 0x00, 0xC3]);
            color_changes += 1;
        }
        e.layer().clone_into(&mut active_layer);

        let pts: Vec<[f64; 2]> = match e {
            CadEntity::Line { x1, y1, x2, y2, .. } => vec![[*x1, *y1], [*x2, *y2]],
            CadEntity::Polyline { points, closed, .. } => {
                let mut v: Vec<[f64; 2]> = points.iter().map(|p| [p[0], p[1]]).collect();
                if *closed && let Some(&f) = v.first() {
                    v.push(f);
                }
                v
            }
            CadEntity::Circle { cx, cy, r, .. } => sample_arc(*cx, *cy, *r, 0.0, 360.0, true, 24),
            CadEntity::Arc {
                cx,
                cy,
                r,
                start_deg,
                end_deg,
                ccw,
                ..
            } => sample_arc(*cx, *cy, *r, *start_deg, *end_deg, *ccw, 16),
            CadEntity::Pad {
                cx, cy, width_mm, ..
            } => sample_arc(*cx, *cy, (width_mm * 0.5).max(0.4), 0.0, 360.0, true, 8),
            CadEntity::Drill {
                cx,
                cy,
                diameter_mm,
                ..
            } => sample_arc(*cx, *cy, (diameter_mm * 0.5).max(0.4), 0.0, 360.0, true, 8),
            CadEntity::Text { .. } => Vec::new(),
        };

        if let Some(&first) = pts.first() {
            let fx = (first[0] * 10.0).round() as i32;
            let fy = (first[1] * 10.0).round() as i32;
            move_to(fx, fy, true, &mut stitches);
            for &p in &pts[1..] {
                let px = (p[0] * 10.0).round() as i32;
                let py = (p[1] * 10.0).round() as i32;
                move_to(px, py, false, &mut stitches);
            }
        }
    }

    stitches.push([0x00, 0x00, 0xF3]);

    let label = doc.title.as_deref().unwrap_or("EXPORT2_CAD");
    let safe_label: String = label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
        .take(16)
        .collect();
    let header_text = format!(
        "LA:{safe_label:<16}\rST:{:>7}\rCO:{:>3}\r+X:{:>5}\r-X:{:>5}\r+Y:{:>5}\r-Y:{:>5}\rAX:+00000\rAY:+00000\rMX:+00000\rMY:+00000\rPD:******\r\x1a",
        stitches.len(),
        color_changes,
        max_x.max(0),
        (-min_x).max(0),
        max_y.max(0),
        (-min_y).max(0),
    );
    let mut bytes = vec![b' '; 512];
    let hdr_b = header_text.as_bytes();
    let copy_len = hdr_b.len().min(512);
    bytes[..copy_len].copy_from_slice(&hdr_b[..copy_len]);
    for s in stitches {
        bytes.extend_from_slice(&s);
    }
    bytes
}

// ============================================================================
// Technical Blueprint SVG, Raster, HTML, 3D Extruded Mesh & BOM Reports
// ============================================================================

#[expect(
    clippy::too_many_lines,
    reason = "renders full technical CAD/PCB blueprint SVG with grid, rulers, layers, pads, drills, and title block"
)]
fn render_blueprint_svg(doc: &CadDocument) -> String {
    let w = 960.0f64;
    let h = 640.0f64;
    let pad_l = 64.0f64;
    let pad_t = 60.0f64;
    let pad_r = 210.0f64;
    let pad_b = 76.0f64;
    let draw_w = w - pad_l - pad_r;
    let draw_h = h - pad_t - pad_b;

    let [min_x, min_y, max_x, max_y] = doc.bounds_xy().unwrap_or([0.0, 0.0, 100.0, 100.0]);
    let span_x = (max_x - min_x).max(1.0);
    let span_y = (max_y - min_y).max(1.0);
    let scale = (draw_w / span_x).min(draw_h / span_y) * 0.90;
    let ox = pad_l + (draw_w - span_x * scale) * 0.5;
    let oy = pad_t + (draw_h - span_y * scale) * 0.5;

    let screen_x = |x: f64| ox + (x - min_x) * scale;
    let screen_y = |y: f64| oy + (max_y - y) * scale;

    let info = build_inspection(doc, doc.source_format, 0);
    let cad = info.cad.as_ref();
    let layers: Vec<String> = cad.map_or_else(Vec::new, |c| c.layers.clone());
    let layer_idx: BTreeMap<&str, usize> = layers
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), i))
        .collect();

    let mut svg = String::with_capacity(doc.entities.len() * 80 + 2048);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\">"
    );
    svg.push_str("<rect width=\"100%\" height=\"100%\" fill=\"#0b111a\"/>\n");
    // Blueprint drafting frame + subtle grid
    let _ = writeln!(
        svg,
        "<rect x=\"{pad_l:.1}\" y=\"{pad_t:.1}\" width=\"{draw_w:.1}\" height=\"{draw_h:.1}\" fill=\"#0f1826\" stroke=\"#24364d\" stroke-width=\"1.2\" rx=\"4\"/>"
    );
    svg.push_str("<g id=\"cad-grid\" stroke=\"#182638\" stroke-width=\"0.7\">\n");
    for i in 1..10 {
        let gx = pad_l + draw_w * (f64::from(i) / 10.0);
        let _ = writeln!(
            svg,
            "  <line x1=\"{gx:.1}\" y1=\"{pad_t:.1}\" x2=\"{gx:.1}\" y2=\"{:.1}\"/>",
            pad_t + draw_h
        );
    }
    for j in 1..7 {
        let gy = pad_t + draw_h * (f64::from(j) / 7.0);
        let _ = writeln!(
            svg,
            "  <line x1=\"{pad_l:.1}\" y1=\"{gy:.1}\" x2=\"{:.1}\" y2=\"{gy:.1}\"/>",
            pad_l + draw_w
        );
    }
    svg.push_str("</g>\n");

    svg.push_str("<g id=\"cad-geometry\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n");
    for e in &doc.entities {
        let idx = layer_idx.get(e.layer()).copied().unwrap_or(0);
        let color = layer_color_hex(e.layer(), idx);
        match e {
            CadEntity::Line {
                x1,
                y1,
                x2,
                y2,
                width_mm,
                is_rapid,
                ..
            } => {
                let sw = (*width_mm * scale).clamp(1.1, 6.0);
                if *is_rapid {
                    let _ = writeln!(
                        svg,
                        "  <line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#f59e0b\" stroke-width=\"0.9\" stroke-dasharray=\"4 3\" opacity=\"0.55\"/>",
                        screen_x(*x1),
                        screen_y(*y1),
                        screen_x(*x2),
                        screen_y(*y2)
                    );
                } else {
                    let _ = writeln!(
                        svg,
                        "  <line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"{color}\" stroke-width=\"{sw:.2}\"/>",
                        screen_x(*x1),
                        screen_y(*y1),
                        screen_x(*x2),
                        screen_y(*y2)
                    );
                }
            }
            CadEntity::Polyline {
                points,
                closed,
                width_mm,
                is_rapid,
                is_filled,
                ..
            } if points.len() >= 2 => {
                let sw = (*width_mm * scale).clamp(1.1, 6.0);
                let mut d = String::new();
                for (i, p) in points.iter().enumerate() {
                    let cmd = if i == 0 { "M" } else { "L" };
                    let _ = write!(d, "{cmd}{:.2},{:.2} ", screen_x(p[0]), screen_y(p[1]));
                }
                if *closed {
                    d.push('Z');
                }
                let fill = if *is_filled { color } else { "none" };
                let fill_op = if *is_filled { "0.26" } else { "0" };
                let dash = if *is_rapid {
                    " stroke-dasharray=\"4 3\" opacity=\"0.55\""
                } else {
                    ""
                };
                let _ = writeln!(
                    svg,
                    "  <path d=\"{d}\" fill=\"{fill}\" fill-opacity=\"{fill_op}\" stroke=\"{color}\" stroke-width=\"{sw:.2}\"{dash}/>"
                );
            }
            CadEntity::Circle {
                cx,
                cy,
                r,
                width_mm,
                is_filled,
                ..
            } => {
                let sw = (*width_mm * scale).clamp(1.1, 5.0);
                let sr = (r * scale).max(1.2);
                let fill = if *is_filled { color } else { "none" };
                let _ = writeln!(
                    svg,
                    "  <circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{sr:.2}\" fill=\"{fill}\" fill-opacity=\"0.28\" stroke=\"{color}\" stroke-width=\"{sw:.2}\"/>",
                    screen_x(*cx),
                    screen_y(*cy)
                );
            }
            CadEntity::Arc {
                cx,
                cy,
                r,
                start_deg,
                end_deg,
                ccw,
                width_mm,
                ..
            } => {
                let pts = sample_arc(*cx, *cy, *r, *start_deg, *end_deg, *ccw, 28);
                if pts.len() >= 2 {
                    let sw = (*width_mm * scale).clamp(1.1, 5.0);
                    let mut d = String::new();
                    for (i, p) in pts.iter().enumerate() {
                        let cmd = if i == 0 { "M" } else { "L" };
                        let _ = write!(d, "{cmd}{:.2},{:.2} ", screen_x(p[0]), screen_y(p[1]));
                    }
                    let _ = writeln!(
                        svg,
                        "  <path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{sw:.2}\"/>"
                    );
                }
            }
            CadEntity::Pad {
                cx,
                cy,
                width_mm,
                height_mm,
                drill_mm,
                shape,
                ..
            } => {
                let sx = screen_x(*cx);
                let sy = screen_y(*cy);
                let pw = (width_mm * scale).max(4.0);
                let ph = (height_mm * scale).max(4.0);
                match shape {
                    PadShape::Circle => {
                        let _ = writeln!(
                            svg,
                            "  <circle cx=\"{sx:.2}\" cy=\"{sy:.2}\" r=\"{:.2}\" fill=\"{color}\" fill-opacity=\"0.85\" stroke=\"#fde68a\" stroke-width=\"0.8\"/>",
                            pw * 0.5
                        );
                    }
                    PadShape::Rect | PadShape::Obround => {
                        let rx = if *shape == PadShape::Obround {
                            pw.min(ph) * 0.5
                        } else {
                            1.5
                        };
                        let _ = writeln!(
                            svg,
                            "  <rect x=\"{:.2}\" y=\"{:.2}\" width=\"{pw:.2}\" height=\"{ph:.2}\" rx=\"{rx:.2}\" fill=\"{color}\" fill-opacity=\"0.85\" stroke=\"#fde68a\" stroke-width=\"0.8\"/>",
                            sx - pw * 0.5,
                            sy - ph * 0.5
                        );
                    }
                }
                if let Some(d) = drill_mm
                    && *d > 0.0
                {
                    let dr = (d * 0.5 * scale).max(1.5);
                    let _ = writeln!(
                        svg,
                        "  <circle cx=\"{sx:.2}\" cy=\"{sy:.2}\" r=\"{dr:.2}\" fill=\"#0b111a\" stroke=\"#38bdf8\" stroke-width=\"0.8\"/>"
                    );
                }
            }
            CadEntity::Drill {
                cx,
                cy,
                diameter_mm,
                slot_end,
                ..
            } => {
                let sx = screen_x(*cx);
                let sy = screen_y(*cy);
                let sr = (diameter_mm * 0.5 * scale).max(2.6);
                let _ = writeln!(
                    svg,
                    "  <circle cx=\"{sx:.2}\" cy=\"{sy:.2}\" r=\"{sr:.2}\" fill=\"#0b111a\" stroke=\"#38bdf8\" stroke-width=\"1.4\"/>"
                );
                let _ = writeln!(
                    svg,
                    "  <line x1=\"{:.2}\" y1=\"{sy:.2}\" x2=\"{:.2}\" y2=\"{sy:.2}\" stroke=\"#38bdf8\" stroke-width=\"0.8\"/>",
                    sx - sr - 2.5,
                    sx + sr + 2.5
                );
                let _ = writeln!(
                    svg,
                    "  <line x1=\"{sx:.2}\" y1=\"{:.2}\" x2=\"{sx:.2}\" y2=\"{:.2}\" stroke=\"#38bdf8\" stroke-width=\"0.8\"/>",
                    sy - sr - 2.5,
                    sy + sr + 2.5
                );
                if let Some([ex, ey]) = slot_end {
                    let _ = writeln!(
                        svg,
                        "  <line x1=\"{sx:.2}\" y1=\"{sy:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#38bdf8\" stroke-width=\"{:.2}\" opacity=\"0.7\"/>",
                        screen_x(*ex),
                        screen_y(*ey),
                        sr * 2.0
                    );
                }
            }
            CadEntity::Text { x, y, text, .. } => {
                let _ = writeln!(
                    svg,
                    "  <text x=\"{:.2}\" y=\"{:.2}\" fill=\"#cbd5e1\" font-family=\"monospace\" font-size=\"10\">{}</text>",
                    screen_x(*x),
                    screen_y(*y),
                    escape_xml(text)
                );
            }
            CadEntity::Polyline { .. } => {}
        }
    }
    svg.push_str("</g>\n");

    // Origin (0,0) datum crosshair when within or near workpiece bounds
    let datum_x = screen_x(0.0);
    let datum_y = screen_y(0.0);
    if datum_x >= pad_l - 8.0
        && datum_x <= pad_l + draw_w + 8.0
        && datum_y >= pad_t - 8.0
        && datum_y <= pad_t + draw_h + 8.0
    {
        let _ = writeln!(
            svg,
            "<g id=\"cad-origin\" stroke=\"#22d3ee\" stroke-width=\"1.1\" opacity=\"0.85\">\n  <line x1=\"{:.1}\" y1=\"{datum_y:.1}\" x2=\"{:.1}\" y2=\"{datum_y:.1}\"/>\n  <line x1=\"{datum_x:.1}\" y1=\"{:.1}\" x2=\"{datum_x:.1}\" y2=\"{:.1}\"/>\n  <circle cx=\"{datum_x:.1}\" cy=\"{datum_y:.1}\" r=\"3.5\" fill=\"none\"/>\n</g>",
            datum_x - 8.0,
            datum_x + 8.0,
            datum_y - 8.0,
            datum_y + 8.0
        );
    }

    // Dimension callout bars
    let dim_y = pad_t + draw_h + 24.0;
    let _ = writeln!(
        svg,
        "<g id=\"cad-dimensions\" stroke=\"#64748b\" stroke-width=\"1\" font-family=\"monospace\" font-size=\"11\" fill=\"#94a3b8\">\n  <line x1=\"{:.1}\" y1=\"{dim_y:.1}\" x2=\"{:.1}\" y2=\"{dim_y:.1}\"/>\n  <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\">{:.2} mm</text>\n  <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" transform=\"rotate(-90 {:.1} {:.1})\">{:.2} mm</text>\n</g>",
        screen_x(min_x),
        screen_x(max_x),
        f64::midpoint(screen_x(min_x), screen_x(max_x)),
        dim_y + 16.0,
        span_x,
        pad_l - 22.0,
        f64::midpoint(screen_y(min_y), screen_y(max_y)),
        pad_l - 22.0,
        f64::midpoint(screen_y(min_y), screen_y(max_y)),
        span_y,
    );

    // Header & Right Title Block
    let title = doc
        .title
        .as_deref()
        .unwrap_or("Export2 CAD / CAM Blueprint");
    let _ = writeln!(
        svg,
        "<text x=\"{pad_l:.1}\" y=\"36\" fill=\"#f8fafc\" font-family=\"system-ui, sans-serif\" font-size=\"16\" font-weight=\"600\">{}</text>",
        escape_xml(title)
    );
    let _ = writeln!(
        svg,
        "<text x=\"{:.1}\" y=\"36\" text-anchor=\"end\" fill=\"#38bdf8\" font-family=\"monospace\" font-size=\"12\">{} | {:.1} x {:.1} mm</text>",
        pad_l + draw_w,
        doc.source_format.to_string().to_ascii_uppercase(),
        span_x,
        span_y
    );

    let panel_x = pad_l + draw_w + 18.0;
    let _ = writeln!(
        svg,
        "<g id=\"cad-title-block\" font-family=\"monospace\" font-size=\"11\">\n  <rect x=\"{panel_x:.1}\" y=\"{pad_t:.1}\" width=\"174\" height=\"{draw_h:.1}\" fill=\"#0f1826\" stroke=\"#24364d\" rx=\"4\"/>"
    );
    if let Some(c) = cad {
        let total_travel = c.cut_length_mm + c.rapid_length_mm;
        let efficiency_pct = if total_travel > 1e-6 {
            (c.cut_length_mm / total_travel) * 100.0
        } else {
            100.0
        };
        let stats = [
            ("Entities", c.entity_count.to_string()),
            ("Layers", c.layer_count.to_string()),
            ("Cut Path", format!("{:.1} mm", c.cut_length_mm)),
            ("Rapid", format!("{:.1} mm", c.rapid_length_mm)),
            ("Efficiency", format!("{efficiency_pct:.0}% cut")),
            ("Est. Time", format!("{:.1} s", c.estimated_time_secs)),
            ("Pads/Drills", format!("{}/{}", c.pad_count, c.drill_count)),
            (
                "Min Feat",
                c.min_feature_mm
                    .map_or_else(|| "n/a".to_owned(), |v| format!("{v:.3} mm")),
            ),
        ];
        for (idx, (k, v)) in stats.iter().enumerate() {
            let y = pad_t + 26.0 + (idx as f64) * 24.0;
            let _ = writeln!(
                svg,
                "  <text x=\"{:.1}\" y=\"{y:.1}\" fill=\"#94a3b8\">{k}</text>\n  <text x=\"{:.1}\" y=\"{y:.1}\" text-anchor=\"end\" fill=\"#f8fafc\">{v}</text>",
                panel_x + 12.0,
                panel_x + 162.0
            );
        }
        let leg_top = pad_t + 236.0;
        let _ = writeln!(
            svg,
            "  <text x=\"{:.1}\" y=\"{leg_top:.1}\" fill=\"#38bdf8\" font-weight=\"600\">LAYERS</text>",
            panel_x + 12.0
        );
        for (i, lname) in c.layers.iter().take(10).enumerate() {
            let y = leg_top + 20.0 + (i as f64) * 20.0;
            let col = layer_color_hex(lname, i);
            let short = if lname.len() > 16 { &lname[..16] } else { lname };
            let _ = writeln!(
                svg,
                "  <rect x=\"{:.1}\" y=\"{:.1}\" width=\"9\" height=\"9\" rx=\"2\" fill=\"{col}\"/>\n  <text x=\"{:.1}\" y=\"{y:.1}\" fill=\"#cbd5e1\">{}</text>",
                panel_x + 12.0,
                y - 8.0,
                panel_x + 28.0,
                escape_xml(short)
            );
        }
    }
    svg.push_str("</g>\n</svg>\n");
    svg
}

fn render_svg_to_raster(svg: &str, target: Format, quality: Option<u8>) -> Result<Vec<u8>> {
    let opt = usvg::Options::default();
    let tree = usvg::Tree::from_str(svg, &opt)
        .map_err(|e| Error::codec("svg", format!("CAD blueprint SVG parse failed: {e}")))?;
    let size = tree.size().to_int_size();
    let mut pixmap = Pixmap::new(size.width(), size.height())
        .ok_or_else(|| Error::codec("svg", "failed to allocate CAD preview pixmap"))?;
    resvg::render(&tree, usvg::Transform::default(), &mut pixmap.as_mut());

    // Un-premultiply alpha for crisp PNG/WebP/JPEG output.
    let mut raw = pixmap.take();
    for px in raw.chunks_exact_mut(4) {
        let a = px[3];
        if a > 0 && a < 255 {
            let af = f32::from(a) / 255.0;
            px[0] = (f32::from(px[0]) / af).min(255.0) as u8;
            px[1] = (f32::from(px[1]) / af).min(255.0) as u8;
            px[2] = (f32::from(px[2]) / af).min(255.0) as u8;
        }
    }
    let img = RgbaImage::from_raw(size.width(), size.height(), raw)
        .ok_or_else(|| Error::codec("png", "invalid CAD pixmap buffer"))?;
    let dyn_img = DynamicImage::ImageRgba8(img);

    let mut buf = Cursor::new(Vec::new());
    dyn_img
        .write_to(&mut buf, ImageFormat::Png)
        .map_err(|e| Error::codec("png", format!("PNG encode failed: {e}")))?;
    let png_bytes = buf.into_inner();
    if target == Format::Png {
        return Ok(png_bytes);
    }
    raster::process(&png_bytes, Format::Png, target, &[], quality).map(|(b, _)| b)
}

fn render_cad_html(doc: &CadDocument) -> String {
    let svg = render_blueprint_svg(doc);
    let title = escape_xml(doc.title.as_deref().unwrap_or("Export2 CAD Blueprint"));
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"/><title>{title}</title><style>body{{margin:0;background:#0b111a;color:#e2e8f0;font-family:system-ui,sans-serif;display:grid;place-items:center;min-height:100vh}}svg{{max-width:96vw;height:auto;border-radius:8px;box-shadow:0 20px 50px rgba(0,0,0,.45)}}</style></head>\n<body>{svg}</body>\n</html>\n"
    )
}

/// Extrudes 2D CAD strokes, contours, pads, and drills into a 3D `TriMesh` (OBJ/STL/PLY/GLB).
#[expect(clippy::too_many_lines, reason = "extrudes all 2D CAD primitives into watertight 3D ribbons")]
fn build_cad_extruded_mesh(doc: &CadDocument) -> mesh_pro::TriMesh {
    let depth = doc.extrude_depth_mm.max(0.2) as f32;
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut indices: Vec<[u32; 3]> = Vec::new();

    let add_ribbon = |positions: &mut Vec<[f32; 3]>,
                      indices: &mut Vec<[u32; 3]>,
                      x1: f64,
                      y1: f64,
                      x2: f64,
                      y2: f64,
                      width: f64,
                      z0: f32,
                      z1: f32| {
        let dx = x2 - x1;
        let dy = y2 - y1;
        let len = dx.hypot(dy);
        if len < 1e-5 {
            return;
        }
        let hw = (width.max(0.25) * 0.5) as f32;
        let nx = (-dy / len) as f32 * hw;
        let ny = (dx / len) as f32 * hw;
        let ax = x1 as f32;
        let ay = y1 as f32;
        let bx = x2 as f32;
        let by = y2 as f32;

        let base = positions.len() as u32;
        positions.extend_from_slice(&[
            [ax - nx, ay - ny, z0],
            [ax + nx, ay + ny, z0],
            [bx + nx, by + ny, z0],
            [bx - nx, by - ny, z0],
            [ax - nx, ay - ny, z1],
            [ax + nx, ay + ny, z1],
            [bx + nx, by + ny, z1],
            [bx - nx, by - ny, z1],
        ]);
        // Top, bottom, and 4 side faces of the extruded bar
        indices.extend_from_slice(&[
            [base + 4, base + 5, base + 6],
            [base + 4, base + 6, base + 7],
            [base, base + 2, base + 1],
            [base, base + 3, base + 2],
            [base, base + 1, base + 5],
            [base, base + 5, base + 4],
            [base + 1, base + 2, base + 6],
            [base + 1, base + 6, base + 5],
            [base + 2, base + 3, base + 7],
            [base + 2, base + 7, base + 6],
            [base + 3, base, base + 4],
            [base + 3, base + 4, base + 7],
        ]);
    };

    for e in &doc.entities {
        if e.is_rapid() || positions.len() > 120_000 {
            continue;
        }
        match e {
            CadEntity::Line {
                x1,
                y1,
                x2,
                y2,
                width_mm,
                ..
            } => add_ribbon(
                &mut positions,
                &mut indices,
                *x1,
                *y1,
                *x2,
                *y2,
                *width_mm,
                0.0,
                depth,
            ),
            CadEntity::Polyline {
                points,
                closed,
                width_mm,
                ..
            } if points.len() >= 2 => {
                for w in points.windows(2) {
                    add_ribbon(
                        &mut positions,
                        &mut indices,
                        w[0][0],
                        w[0][1],
                        w[1][0],
                        w[1][1],
                        *width_mm,
                        0.0,
                        depth,
                    );
                }
                if *closed
                    && let (Some(a), Some(b)) = (points.last(), points.first())
                {
                    add_ribbon(
                        &mut positions,
                        &mut indices,
                        a[0],
                        a[1],
                        b[0],
                        b[1],
                        *width_mm,
                        0.0,
                        depth,
                    );
                }
            }
            CadEntity::Circle {
                cx,
                cy,
                r,
                width_mm,
                ..
            } => {
                let pts = sample_arc(*cx, *cy, *r, 0.0, 360.0, true, 16);
                for w in pts.windows(2) {
                    add_ribbon(
                        &mut positions,
                        &mut indices,
                        w[0][0],
                        w[0][1],
                        w[1][0],
                        w[1][1],
                        *width_mm,
                        0.0,
                        depth,
                    );
                }
            }
            CadEntity::Arc {
                cx,
                cy,
                r,
                start_deg,
                end_deg,
                ccw,
                width_mm,
                ..
            } => {
                let pts = sample_arc(*cx, *cy, *r, *start_deg, *end_deg, *ccw, 12);
                for w in pts.windows(2) {
                    add_ribbon(
                        &mut positions,
                        &mut indices,
                        w[0][0],
                        w[0][1],
                        w[1][0],
                        w[1][1],
                        *width_mm,
                        0.0,
                        depth,
                    );
                }
            }
            CadEntity::Pad {
                cx,
                cy,
                width_mm,
                height_mm,
                ..
            } => {
                let hw = width_mm * 0.5;
                add_ribbon(
                    &mut positions,
                    &mut indices,
                    cx - hw,
                    *cy,
                    cx + hw,
                    *cy,
                    *height_mm,
                    0.0,
                    depth * 0.25,
                );
            }
            CadEntity::Drill {
                cx,
                cy,
                diameter_mm,
                ..
            } => {
                let r = (diameter_mm * 0.5).max(0.2);
                let pts = sample_arc(*cx, *cy, r, 0.0, 360.0, true, 10);
                for w in pts.windows(2) {
                    add_ribbon(
                        &mut positions,
                        &mut indices,
                        w[0][0],
                        w[0][1],
                        w[1][0],
                        w[1][1],
                        0.2,
                        0.0,
                        depth,
                    );
                }
            }
            _ => {}
        }
    }

    if positions.is_empty() {
        add_ribbon(
            &mut positions,
            &mut indices,
            0.0,
            0.0,
            10.0,
            0.0,
            1.0,
            0.0,
            depth,
        );
    }

    mesh_pro::TriMesh {
        name: doc.title.clone().unwrap_or_else(|| "CadExtrusion".to_owned()),
        positions,
        indices,
        base_color: Rgba::rgb(56, 189, 248),
    }
}

fn encode_bom_json(doc: &CadDocument) -> String {
    let info = build_inspection(doc, doc.source_format, 0);
    serde_json::to_string_pretty(&info.cad).unwrap_or_else(|_| "{}".to_owned())
}

fn encode_bom_csv(doc: &CadDocument) -> String {
    let info = build_inspection(doc, doc.source_format, 0);
    let mut out = String::from("layer,entity_count,cut_length_mm,metric\n");
    if let Some(cad) = info.cad {
        for row in cad.preview_layers {
            let _ = writeln!(
                out,
                "\"{}\",{},{:.3},\"{}\"",
                row.name.replace('"', "\"\""),
                row.entity_count,
                row.cut_length_mm,
                row.metric.replace('"', "\"\"")
            );
        }
    }
    out
}

fn encode_bom_markdown(doc: &CadDocument) -> String {
    let info = build_inspection(doc, doc.source_format, 0);
    let title = doc.title.as_deref().unwrap_or("CAD / CAM Manufacturing Report");
    let mut out = format!("# {title}\n\n");
    if let Some(c) = info.cad {
        let _ = writeln!(out, "- **Format:** `{}` ({})", doc.source_format, c.cad_kind);
        let _ = writeln!(out, "- **Dimensions:** {:.2} x {:.2} mm", c.width_mm, c.height_mm);
        let _ = writeln!(
            out,
            "- **Entities:** {} across {} layers ({} pads, {} drills)",
            c.entity_count, c.layer_count, c.pad_count, c.drill_count
        );
        let _ = writeln!(
            out,
            "- **Toolpath:** {:.2} mm cut, {:.2} mm rapid (est. {:.1} s)",
            c.cut_length_mm, c.rapid_length_mm, c.estimated_time_secs
        );
        if let Some(mf) = c.min_feature_mm {
            let _ = writeln!(out, "- **Minimum Feature (DRC):** {mf:.3} mm");
        }
        out.push_str("\n## Layers & Tools\n\n| Layer | Entities | Cut Length (mm) | Summary |\n|---|---:|---:|---|\n");
        for row in c.preview_layers {
            let _ = writeln!(
                out,
                "| {} | {} | {:.3} | {} |",
                row.name, row.entity_count, row.cut_length_mm, row.metric
            );
        }
    }
    out
}

// ============================================================================
// Lightweight S-Expression Parser (for KiCad .kicad_pcb) & Geometry Helpers
// ============================================================================

#[derive(Debug, Clone)]
enum SExpr {
    Atom(String),
    List(Vec<SExpr>),
}

impl SExpr {
    fn head(&self) -> Option<&str> {
        match self {
            Self::List(items) => match items.first() {
                Some(Self::Atom(s)) => Some(s.as_str()),
                _ => None,
            },
            Self::Atom(_) => None,
        }
    }

    fn children(&self) -> Option<&[Self]> {
        match self {
            Self::List(items) => Some(items.as_slice()),
            Self::Atom(_) => None,
        }
    }

    fn find_child(&self, name: &str) -> Option<&Self> {
        self.children()?
            .iter()
            .find(|c| c.head() == Some(name))
    }

    fn arg_str(&self, idx: usize) -> Option<&str> {
        match self.children()?.get(idx) {
            Some(Self::Atom(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    fn arg_f64(&self, idx: usize) -> Option<f64> {
        self.arg_str(idx)?.parse::<f64>().ok()
    }

    fn arg_xy(&self) -> Option<[f64; 2]> {
        Some([self.arg_f64(1)?, self.arg_f64(2)?])
    }
}

fn parse_sexpr_list(input: &str) -> Vec<SExpr> {
    let bytes = input.as_bytes();
    let mut pos = 0usize;
    let mut roots = Vec::new();
    while pos < bytes.len() {
        skip_ws(bytes, &mut pos);
        if pos >= bytes.len() {
            break;
        }
        if let Some(expr) = parse_sexpr_node(input, bytes, &mut pos, 0) {
            roots.push(expr);
        } else {
            pos += 1;
        }
    }
    roots
}

fn parse_sexpr_node(input: &str, bytes: &[u8], pos: &mut usize, depth: usize) -> Option<SExpr> {
    if depth > 64 {
        return None;
    }
    skip_ws(bytes, pos);
    if *pos >= bytes.len() {
        return None;
    }
    if bytes[*pos] == b'(' {
        *pos += 1;
        let mut items = Vec::new();
        while *pos < bytes.len() {
            skip_ws(bytes, pos);
            if *pos >= bytes.len() {
                break;
            }
            if bytes[*pos] == b')' {
                *pos += 1;
                break;
            }
            if let Some(child) = parse_sexpr_node(input, bytes, pos, depth + 1) {
                items.push(child);
            } else {
                break;
            }
        }
        Some(SExpr::List(items))
    } else if bytes[*pos] == b'"' {
        *pos += 1;
        let mut s = String::new();
        while *pos < bytes.len() {
            let b = bytes[*pos];
            *pos += 1;
            if b == b'\\' && *pos < bytes.len() {
                s.push(bytes[*pos] as char);
                *pos += 1;
            } else if b == b'"' {
                break;
            } else {
                s.push(b as char);
            }
        }
        Some(SExpr::Atom(s))
    } else if bytes[*pos] == b')' {
        None
    } else {
        let start = *pos;
        while *pos < bytes.len()
            && !bytes[*pos].is_ascii_whitespace()
            && bytes[*pos] != b'('
            && bytes[*pos] != b')'
        {
            *pos += 1;
        }
        Some(SExpr::Atom(input[start..*pos].to_owned()))
    }
}

fn skip_ws(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
        *pos += 1;
    }
}

fn strip_gcode_comments(line: &str) -> String {
    let before_semi = line.split(';').next().unwrap_or("");
    let mut out = String::with_capacity(before_semi.len());
    let mut depth = 0usize;
    for ch in before_semi.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_owned()
}

fn parse_gcode_words(line: &str) -> Vec<(char, f64)> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphabetic() {
            let letter = (bytes[i] as char).to_ascii_uppercase();
            i += 1;
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_digit() || matches!(bytes[i], b'+' | b'-' | b'.'))
            {
                i += 1;
            }
            if let Ok(val) = line[start..i].parse::<f64>() {
                out.push((letter, val));
            }
        } else {
            i += 1;
        }
    }
    out
}

fn arc_sweep_deg(start_deg: f64, end_deg: f64, ccw: bool) -> f64 {
    let mut diff = if ccw {
        (end_deg - start_deg).rem_euclid(360.0)
    } else {
        (start_deg - end_deg).rem_euclid(360.0)
    };
    if diff < 1e-6 {
        diff = 360.0;
    }
    diff
}

fn sample_arc(
    cx: f64,
    cy: f64,
    r: f64,
    start_deg: f64,
    end_deg: f64,
    ccw: bool,
    steps: usize,
) -> Vec<[f64; 2]> {
    let sweep = arc_sweep_deg(start_deg, end_deg, ccw);
    let n = steps.max(4);
    let dir = if ccw { 1.0 } else { -1.0 };
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let deg = start_deg + dir * sweep * (i as f64 / n as f64);
        let rad = deg.to_radians();
        pts.push([cx + r * rad.cos(), cy + r * rad.sin()]);
    }
    pts
}

fn layer_color_hex(name: &str, idx: usize) -> &'static str {
    const PALETTE: &[&str] = &[
        "#38bdf8", "#34d399", "#f472b6", "#fbbf24", "#a78bfa", "#fb7185", "#2dd4bf", "#60a5fa",
    ];
    let lower = name.to_ascii_lowercase();
    if lower.contains("edge") || lower.contains("outline") || lower.contains("profile") {
        return "#facc15";
    }
    if lower.contains("f.cu") || lower.contains("top") || lower.contains("copper") {
        return "#ef4444";
    }
    if lower.contains("b.cu") || lower.contains("bottom") {
        return "#3b82f6";
    }
    if lower.contains("drill") || lower.contains("hole") || lower.contains("via") {
        return "#38bdf8";
    }
    if lower.contains("silk") || lower.contains("text") || lower.contains("dim") {
        return "#e2e8f0";
    }
    PALETTE[idx % PALETTE.len()]
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

fn sanitize_piece(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "layer".to_owned()
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}
