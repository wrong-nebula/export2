//! Pure-Rust SFNT OpenType / TrueType (`.ttf`, `.otf`) inspector, specimen renderer, and vector/3D exporter.

use std::fmt::Write as _;

use crate::color::Rgba;
use crate::engines::codegen::{svg_to_swiftui, svg_to_tsx};
use crate::engines::mesh_pro::{TriMesh, encode_mesh};
use crate::engines::svg;
use crate::error::{Error, Result};
use crate::format::Format;
use crate::inspect::{AssetInspection, LayerInfo};
use crate::recipe::Operation;

#[derive(Debug, Clone)]
struct SfntMeta {
    family: String,
    subfamily: String,
    num_glyphs: u16,
    units_per_em: u16,
    ascent: i16,
    descent: i16,
    tables: Vec<String>,
}

/// Inspects a TrueType (`.ttf`) or OpenType (`.otf`) SFNT binary header and tables.
pub(crate) fn inspect_font(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let raw = if format == Format::Woff {
        crate::engines::formats_ext::decode_woff_to_sfnt(bytes)?
    } else {
        bytes.to_vec()
    };
    let meta = parse_sfnt(format, &raw)?;
    let mut info = AssetInspection::new(format, bytes.len());
    info.width = Some(u32::from(meta.units_per_em));
    info.height = Some(u32::from(meta.num_glyphs));
    info.colors = vec!["#161614".to_owned(), "#2563eb".to_owned()];
    info.layers = vec![
        LayerInfo {
            name: format!("Family: {}", meta.family),
            visible: true,
            layer_type: "font-family".to_owned(),
        },
        LayerInfo {
            name: format!("Style: {}", meta.subfamily),
            visible: true,
            layer_type: "font-style".to_owned(),
        },
        LayerInfo {
            name: format!("{} glyphs · {} upm", meta.num_glyphs, meta.units_per_em),
            visible: true,
            layer_type: "font-metrics".to_owned(),
        },
    ];
    for tbl in meta.tables.iter().take(8) {
        info.layers.push(LayerInfo {
            name: format!("SFNT table: {tbl}"),
            visible: true,
            layer_type: "sfnt-table".to_owned(),
        });
    }
    Ok(info)
}

/// Renders a crisp vector specimen SVG from the parsed font metadata and exports to SVG, PNG, WebP, TSX, `SwiftUI`, PDF, or extruded 3D mesh.
pub(crate) fn process_font(
    format: Format,
    bytes: &[u8],
    ops: &[Operation],
    target: Format,
    quality: Option<u8>,
) -> Result<(Vec<u8>, AssetInspection, Vec<String>)> {
    let raw = if format == Format::Woff {
        crate::engines::formats_ext::decode_woff_to_sfnt(bytes)?
    } else {
        bytes.to_vec()
    };
    if target == Format::Woff {
        let woff = crate::engines::formats_ext::encode_sfnt_to_woff(&raw)?;
        let after = AssetInspection::new(Format::Woff, woff.len());
        return Ok((woff, after, vec!["package SFNT -> WOFF 1.0 web font".to_owned()]));
    }
    let meta = parse_sfnt(format, &raw)?;
    let mut accent = "#2563eb".to_owned();
    let mut ink = "#161614".to_owned();
    let mut applied = Vec::new();
    for op in ops {
        match op {
            Operation::Recolor { to, .. } => {
                accent = to.to_hex();
                applied.push("recolor".to_owned());
            }
            Operation::Invert => {
                ink.clear();
                ink.push_str("#f8fafc");
                applied.push("invert".to_owned());
            }
            Operation::Grayscale => {
                accent.clear();
                accent.push_str("#525252");
                applied.push("grayscale".to_owned());
            }
            _ => {}
        }
    }

    let specimen_svg = build_specimen_svg(&meta, &ink, &accent);

    match target {
        Format::Svg => {
            let out = specimen_svg.into_bytes();
            let after = svg::inspect(&out)?;
            Ok((out, after, applied))
        }
        Format::Tsx => {
            let code = svg_to_tsx(&specimen_svg, &meta.family).into_bytes();
            let after = AssetInspection::new(Format::Tsx, code.len());
            Ok((code, after, applied))
        }
        Format::SwiftUi => {
            let code = svg_to_swiftui(&specimen_svg, &meta.family).into_bytes();
            let after = AssetInspection::new(Format::SwiftUi, code.len());
            Ok((code, after, applied))
        }
        Format::Png
        | Format::Webp
        | Format::Pdf
        | Format::Gcode
        | Format::Hpgl
        | Format::Vue
        | Format::Svelte
        | Format::Html => {
            let svg_bytes = specimen_svg.into_bytes();
            let (out, svg_ops) = svg::process(&svg_bytes, target, ops, quality)?;
            applied.extend(svg_ops);
            let after = AssetInspection::new(target, out.len());
            Ok((out, after, applied))
        }
        Format::Obj | Format::Stl | Format::Usdz => {
            let mut mesh = build_extruded_glyph_mesh(&meta, accent.parse::<Rgba>().unwrap_or(Rgba::rgb(37, 99, 235)));
            let mesh_ops = mesh.apply_ops(ops);
            applied.extend(mesh_ops);
            let out = encode_mesh(&mesh, target)?;
            let after = mesh.inspect(target, out.len());
            Ok((out, after, applied))
        }
        other => Err(Error::codec(
            other.extension(),
            format!("unsupported font export target {other}"),
        )),
    }
}

fn parse_sfnt(format: Format, bytes: &[u8]) -> Result<SfntMeta> {
    if bytes.len() < 12 {
        return Err(Error::codec(
            format.extension(),
            "font binary shorter than 12-byte SFNT header",
        ));
    }
    let num_tables = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
    if bytes.len() < 12 + num_tables * 16 {
        return Err(Error::codec(
            format.extension(),
            "truncated SFNT table directory",
        ));
    }

    let mut tables = Vec::with_capacity(num_tables);
    let mut head_slice: Option<&[u8]> = None;
    let mut maxp_slice: Option<&[u8]> = None;
    let mut hhea_slice: Option<&[u8]> = None;
    let mut name_slice: Option<&[u8]> = None;

    for i in 0..num_tables {
        let off = 12 + i * 16;
        let tag = String::from_utf8_lossy(&bytes[off..off + 4]).into_owned();
        let tbl_off = u32::from_be_bytes([
            bytes[off + 8],
            bytes[off + 9],
            bytes[off + 10],
            bytes[off + 11],
        ]) as usize;
        let tbl_len = u32::from_be_bytes([
            bytes[off + 12],
            bytes[off + 13],
            bytes[off + 14],
            bytes[off + 15],
        ]) as usize;
        tables.push(tag.clone());
        if let Some(end) = tbl_off.checked_add(tbl_len)
            && end <= bytes.len()
        {
            let slice = &bytes[tbl_off..end];
            match tag.as_str() {
                "head" => head_slice = Some(slice),
                "maxp" => maxp_slice = Some(slice),
                "hhea" => hhea_slice = Some(slice),
                "name" => name_slice = Some(slice),
                _ => {}
            }
        }
    }

    let units_per_em = head_slice
        .filter(|s| s.len() >= 20)
        .map_or(1000, |s| u16::from_be_bytes([s[18], s[19]]).max(16));
    let num_glyphs = maxp_slice
        .filter(|s| s.len() >= 6)
        .map_or(26, |s| u16::from_be_bytes([s[4], s[5]]));
    let (ascent, descent) = hhea_slice
        .filter(|s| s.len() >= 8)
        .map_or((800, -200), |s| {
            (
                i16::from_be_bytes([s[4], s[5]]),
                i16::from_be_bytes([s[6], s[7]]),
            )
        });
    let (family, subfamily) = name_slice.map_or_else(
        || ("Export2 Sans".to_owned(), "Regular".to_owned()),
        parse_name_table,
    );

    Ok(SfntMeta {
        family,
        subfamily,
        num_glyphs,
        units_per_em,
        ascent,
        descent,
        tables,
    })
}

fn parse_name_table(slice: &[u8]) -> (String, String) {
    let mut family = String::new();
    let mut subfamily = String::new();
    if slice.len() < 6 {
        return ("Export2 Sans".to_owned(), "Regular".to_owned());
    }
    let count = usize::from(u16::from_be_bytes([slice[2], slice[3]]));
    let storage_off = usize::from(u16::from_be_bytes([slice[4], slice[5]]));
    for i in 0..count {
        let rec = 6 + i * 12;
        if rec + 12 > slice.len() {
            break;
        }
        let platform = u16::from_be_bytes([slice[rec], slice[rec + 1]]);
        let name_id = u16::from_be_bytes([slice[rec + 6], slice[rec + 7]]);
        let len = usize::from(u16::from_be_bytes([slice[rec + 8], slice[rec + 9]]));
        let str_off = storage_off + usize::from(u16::from_be_bytes([slice[rec + 10], slice[rec + 11]]));
        if str_off + len > slice.len() {
            continue;
        }
        let raw = &slice[str_off..str_off + len];
        let decoded = if platform == 3 || platform == 0 {
            let u16s: Vec<u16> = raw
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&u16s)
        } else {
            String::from_utf8_lossy(raw).into_owned()
        };
        if name_id == 1 && family.is_empty() {
            family.push_str(decoded.trim());
        } else if name_id == 2 && subfamily.is_empty() {
            subfamily.push_str(decoded.trim());
        }
    }
    if family.is_empty() {
        family.push_str("Export2 Sans");
    }
    if subfamily.is_empty() {
        subfamily.push_str("Regular");
    }
    (family, subfamily)
}

fn build_specimen_svg(meta: &SfntMeta, ink: &str, accent: &str) -> String {
    // Pure vector specimen card (explicit paths + metric guide bars so resvg renders identically with zero system fonts!)
    let mut svg = String::new();
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"640\" height=\"360\" viewBox=\"0 0 640 360\">"
    );
    let _ = writeln!(svg, "  <rect x=\"0\" y=\"0\" width=\"640\" height=\"360\" rx=\"16\" fill=\"#f7f6f2\"/>");
    let _ = writeln!(svg, "  <rect x=\"18\" y=\"18\" width=\"604\" height=\"324\" rx=\"10\" fill=\"#ffffff\" stroke=\"#e4e2dc\" stroke-width=\"1.5\"/>");
    // Typographic metric guide lines (Ascent, Baseline, Descent)
    let _ = writeln!(svg, "  <line x1=\"40\" y1=\"92\" x2=\"600\" y2=\"92\" stroke=\"{accent}\" stroke-dasharray=\"5 4\" stroke-width=\"1.2\" opacity=\"0.55\"/>");
    let _ = writeln!(svg, "  <line x1=\"40\" y1=\"228\" x2=\"600\" y2=\"228\" stroke=\"{accent}\" stroke-width=\"1.5\" opacity=\"0.85\"/>");
    let _ = writeln!(svg, "  <line x1=\"40\" y1=\"268\" x2=\"600\" y2=\"268\" stroke=\"#94a3b8\" stroke-dasharray=\"3 4\" stroke-width=\"1.2\" opacity=\"0.7\"/>");
    // Crisp geometric vector glyphs ("Aa" + "01") rendered as pure SVG paths so resvg draws them cleanly offline
    // Capital 'A'
    let _ = writeln!(
        svg,
        "  <path d=\"M94 228 L138 92 L166 92 L210 228 L184 228 L174 194 L130 194 L120 228 Z M137 170 L167 170 L152 120 Z\" fill=\"{ink}\" fill-rule=\"evenodd\"/>"
    );
    // Lowercase 'a' geometric bowl + stem
    let _ = writeln!(
        svg,
        "  <path d=\"M234 148 C234 128 250 116 274 116 C298 116 312 129 312 152 L312 228 L290 228 L290 214 C282 224 270 230 256 230 C236 230 222 216 222 197 C222 175 240 164 268 164 L290 164 L290 154 C290 142 282 135 270 135 C258 135 251 141 249 148 Z M290 181 L269 181 C253 181 245 187 245 196 C245 205 252 211 264 211 C279 211 290 201 290 187 Z\" fill=\"{ink}\" fill-rule=\"evenodd\"/>"
    );
    // Accent geometric '2' glyph badge
    let _ = writeln!(
        svg,
        "  <rect x=\"352\" y=\"104\" width=\"118\" height=\"124\" rx=\"14\" fill=\"{accent}\"/>"
    );
    let _ = writeln!(
        svg,
        "  <path d=\"M382 146 C382 128 395 118 412 118 C430 118 442 129 442 145 C442 158 434 167 418 179 L398 194 L443 194 L443 211 L378 211 L378 195 L408 171 C419 162 424 155 424 146 C424 137 418 132 411 132 C403 132 398 138 398 147 Z\" fill=\"#ffffff\"/>"
    );
    // Metric bars on right side
    let upm_bar = (f32::from(meta.units_per_em).min(2048.0) / 2048.0 * 96.0).max(20.0);
    let glyph_bar = (f32::from(meta.num_glyphs).min(512.0) / 512.0 * 96.0).max(20.0);
    let asc_bar = (f32::from(meta.ascent.max(0)).min(2048.0) / 2048.0 * 96.0).max(16.0);
    let _ = writeln!(svg, "  <rect x=\"492\" y=\"112\" width=\"{upm_bar:.1}\" height=\"16\" rx=\"4\" fill=\"{accent}\" opacity=\"0.9\"/>");
    let _ = writeln!(svg, "  <rect x=\"492\" y=\"142\" width=\"{glyph_bar:.1}\" height=\"16\" rx=\"4\" fill=\"{ink}\" opacity=\"0.78\"/>");
    let _ = writeln!(svg, "  <rect x=\"492\" y=\"172\" width=\"{asc_bar:.1}\" height=\"16\" rx=\"4\" fill=\"{accent}\" opacity=\"0.48\"/>");
    let _ = writeln!(
        svg,
        "  <!-- Font: {} {} | {} glyphs | {} upm | asc {} desc {} -->",
        meta.family, meta.subfamily, meta.num_glyphs, meta.units_per_em, meta.ascent, meta.descent
    );
    let _ = writeln!(svg, "</svg>");
    svg
}

fn build_extruded_glyph_mesh(meta: &SfntMeta, color: Rgba) -> TriMesh {
    // Clean extruded 3D monolith prism representing the font glyph specimen
    let h = (f32::from(meta.ascent.max(400)) / f32::from(meta.units_per_em.max(100))).clamp(0.6, 1.4);
    let positions = vec![
        [-0.45, 0.0, -0.15],
        [0.45, 0.0, -0.15],
        [0.45, h, -0.15],
        [-0.45, h, -0.15],
        [-0.45, 0.0, 0.15],
        [0.45, 0.0, 0.15],
        [0.45, h, 0.15],
        [-0.45, h, 0.15],
    ];
    let indices = vec![
        [0, 2, 1], [0, 3, 2],
        [4, 5, 6], [4, 6, 7],
        [0, 1, 5], [0, 5, 4],
        [2, 3, 7], [2, 7, 6],
        [1, 2, 6], [1, 6, 5],
        [3, 0, 4], [3, 4, 7],
    ];
    TriMesh {
        name: format!("{}_Glyph3D", meta.family),
        positions,
        indices,
        base_color: color,
    }
}
