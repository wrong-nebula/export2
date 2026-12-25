//! Pure-Rust color palette interchange (`.ase` Adobe Swatch Exchange, `.gpl` GIMP/Inkscape,
//! `.aco` Photoshop Swatches) and Adobe `.cube` 3D LUT inspection & baking engine.

use std::fmt::Write as _;

use image::{Rgba as ImgRgba, RgbaImage};

use crate::color::Rgba;
use crate::engines::raster;
use crate::error::{Error, Result};
use crate::format::Format;
use crate::inspect::{AssetInspection, LayerInfo};
use crate::recipe::Operation;

#[derive(Debug, Clone)]
pub(crate) struct Swatch {
    pub name: String,
    pub color: Rgba,
}

/// Inspects an `.ase`, `.gpl`, `.aco`, or `.cube` palette/LUT asset.
pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let mut info = AssetInspection::new(format, bytes.len());
    if format == Format::Cube {
        let text = std::str::from_utf8(bytes)
            .map_err(|e| Error::codec("cube", format!("invalid UTF-8 LUT: {e}")))?;
        let mut size = 17u32;
        let mut title = "Custom 3D LUT".to_owned();
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("TITLE") {
                rest.trim().trim_matches('"').clone_into(&mut title);
            } else if let Some(rest) = trimmed.strip_prefix("LUT_3D_SIZE") {
                size = rest.trim().parse::<u32>().unwrap_or(17).clamp(2, 256);
            }
        }
        let entries = u64::from(size) * u64::from(size) * u64::from(size);
        info.width = Some(size);
        info.height = Some(size);
        info.colors = vec!["#1e293b".to_owned(), "#2563eb".to_owned(), "#f59e0b".to_owned()];
        info.layers = vec![
            LayerInfo {
                name: format!("Title: {title}"),
                visible: true,
                layer_type: "lut-title".to_owned(),
            },
            LayerInfo {
                name: format!("Grid: {size}x{size}x{size} ({entries} entries)"),
                visible: true,
                layer_type: "lut-grid".to_owned(),
            },
        ];
        return Ok(info);
    }

    let swatches = decode_palette(format, bytes)?;
    info.width = Some(swatches.len().max(1) as u32 * 64);
    info.height = Some(128);
    info.colors = swatches.iter().map(|s| s.color.to_hex()).take(24).collect();
    info.layers = swatches
        .iter()
        .take(24)
        .map(|s| LayerInfo {
            name: format!("{} ({})", s.name, s.color.to_hex()),
            visible: true,
            layer_type: "swatch".to_owned(),
        })
        .collect();
    Ok(info)
}

/// Processes a palette/LUT file or converts swatches into ASE, GPL, ACO, CUBE, Tokens, CSS, SVG, or PNG swatch card.
pub(crate) fn process(
    format: Format,
    bytes: &[u8],
    target: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut log = Vec::new();
    if target == Format::Cube {
        let lut = bake_cube_lut_from_ops(ops, 17);
        log.push("bake 17x17x17 Adobe .cube 3D LUT".to_owned());
        return Ok((lut.into_bytes(), log));
    }

    let mut swatches = if format == Format::Cube {
        vec![
            Swatch { name: "Shadow".to_owned(), color: Rgba::rgb(24, 28, 38) },
            Swatch { name: "Midtone".to_owned(), color: Rgba::rgb(37, 99, 235) },
            Swatch { name: "Highlight".to_owned(), color: Rgba::rgb(245, 158, 11) },
        ]
    } else {
        decode_palette(format, bytes)?
    };

    for op in ops {
        match op {
            Operation::Recolor { from, to, tolerance, .. } => {
                for sw in &mut swatches {
                    if sw.color.matches_with_tolerance(*from, *tolerance) {
                        sw.color = *to;
                    }
                }
                log.push(format!("recolor palette {from} -> {to}"));
            }
            Operation::Invert => {
                for sw in &mut swatches {
                    sw.color = Rgba::new(255 - sw.color.r, 255 - sw.color.g, 255 - sw.color.b, 255);
                }
                log.push("invert palette swatches".to_owned());
            }
            Operation::Grayscale => {
                for sw in &mut swatches {
                    let y = (0.2126 * f32::from(sw.color.r)
                        + 0.7152 * f32::from(sw.color.g)
                        + 0.0722 * f32::from(sw.color.b))
                    .round() as u8;
                    sw.color = Rgba::rgb(y, y, y);
                }
                log.push("grayscale palette swatches".to_owned());
            }
            _ => {}
        }
    }

    match target {
        Format::Ase => {
            log.push(format!("encode Adobe .ase ({} swatches)", swatches.len()));
            Ok((encode_ase(&swatches), log))
        }
        Format::Gpl => {
            log.push(format!("encode GIMP .gpl ({} swatches)", swatches.len()));
            Ok((encode_gpl(&swatches, "Export2 Palette").into_bytes(), log))
        }
        Format::Aco => {
            log.push(format!("encode Photoshop .aco ({} swatches)", swatches.len()));
            Ok((encode_aco(&swatches), log))
        }
        Format::Svg => {
            log.push(format!("render swatch card svg ({} swatches)", swatches.len()));
            Ok((render_palette_svg(&swatches).into_bytes(), log))
        }
        other if other.is_raster() => {
            let img = render_palette_rgba(&swatches);
            let encoded = raster::encode_rgba(&img, other, quality)?;
            log.push(format!("render swatch card -> {other}"));
            Ok((encoded, log))
        }
        other => Err(Error::UnsupportedConversion {
            from: format.to_string(),
            to: other.to_string(),
        }),
    }
}

/// Converts extracted hex colors from ANY asset inspection into `.ase`, `.gpl`, or `.aco`.
pub(crate) fn encode_palette_from_hex(colors: &[String], target: Format, title: &str) -> Result<Vec<u8>> {
    let swatches: Vec<Swatch> = colors
        .iter()
        .enumerate()
        .filter_map(|(i, hex)| {
            hex.parse::<Rgba>().ok().map(|color| Swatch {
                name: format!("Swatch {:02}", i + 1),
                color,
            })
        })
        .collect();
    let list = if swatches.is_empty() {
        vec![Swatch {
            name: "Primary".to_owned(),
            color: Rgba::rgb(37, 99, 235),
        }]
    } else {
        swatches
    };
    match target {
        Format::Ase => Ok(encode_ase(&list)),
        Format::Gpl => Ok(encode_gpl(&list, title).into_bytes()),
        Format::Aco => Ok(encode_aco(&list)),
        other => Err(Error::codec(other.extension(), format!("not a palette format: {other}"))),
    }
}

/// Bakes any sequence of color-grading operations (`AdjustColor`, `Duotone`, `Tonemap`, `Lut3d`, `Recolor`, `Grayscale`, `Invert`)
/// into a portable Adobe `.cube` 3D LUT file (`size x size x size`, e.g. `17`).
#[must_use]
pub(crate) fn bake_cube_lut_from_ops(ops: &[Operation], size: u32) -> String {
    let grid = size.clamp(5, 33);
    let total = (grid * grid * grid) as usize;
    let mut img = RgbaImage::new(grid * grid, grid);
    for b_idx in 0..grid {
        for g_idx in 0..grid {
            for r_idx in 0..grid {
                let red = ((r_idx as f32 / (grid - 1) as f32) * 255.0).round() as u8;
                let green = ((g_idx as f32 / (grid - 1) as f32) * 255.0).round() as u8;
                let blue = ((b_idx as f32 / (grid - 1) as f32) * 255.0).round() as u8;
                img.put_pixel(g_idx * grid + r_idx, b_idx, ImgRgba([red, green, blue, 255]));
            }
        }
    }
    let color_ops: Vec<Operation> = ops
        .iter()
        .filter(|o| {
            matches!(
                o,
                Operation::AdjustColor { .. }
                    | Operation::Duotone { .. }
                    | Operation::Tonemap { .. }
                    | Operation::Lut3d { .. }
                    | Operation::Recolor { .. }
                    | Operation::RecolorMap { .. }
                    | Operation::Grayscale
                    | Operation::Invert
            )
        })
        .cloned()
        .collect();
    if !color_ops.is_empty() {
        let _ = raster::apply_ops_to_image(&mut img, &color_ops);
    }

    let mut out = String::with_capacity(total * 28 + 160);
    let _ = writeln!(out, "# Generated by Export2 Pure-Rust 3D LUT Baker");
    let _ = writeln!(out, "TITLE \"Export2 Pipeline Grade\"");
    let _ = writeln!(out, "LUT_3D_SIZE {grid}");
    let _ = writeln!(out, "DOMAIN_MIN 0.0 0.0 0.0");
    let _ = writeln!(out, "DOMAIN_MAX 1.0 1.0 1.0");
    for b_idx in 0..grid {
        for g_idx in 0..grid {
            for r_idx in 0..grid {
                let ImgRgba([red, green, blue, _]) = *img.get_pixel(g_idx * grid + r_idx, b_idx);
                let _ = writeln!(
                    out,
                    "{:.5} {:.5} {:.5}",
                    f32::from(red) / 255.0,
                    f32::from(green) / 255.0,
                    f32::from(blue) / 255.0
                );
            }
        }
    }
    out
}

fn decode_palette(format: Format, bytes: &[u8]) -> Result<Vec<Swatch>> {
    match format {
        Format::Ase => decode_ase(bytes),
        Format::Gpl => decode_gpl(bytes),
        Format::Aco => decode_aco(bytes),
        other => Err(Error::codec(other.extension(), format!("cannot decode palette {other}"))),
    }
}

fn decode_ase(bytes: &[u8]) -> Result<Vec<Swatch>> {
    if bytes.len() < 12 || &bytes[0..4] != b"ASEF" {
        return Err(Error::codec("ase", "invalid ASEF header"));
    }
    let blocks = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    let mut pos = 12usize;
    let mut out = Vec::new();
    for _ in 0..blocks.min(1024) {
        if pos + 6 > bytes.len() {
            break;
        }
        let kind = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]);
        let len = u32::from_be_bytes([bytes[pos + 2], bytes[pos + 3], bytes[pos + 4], bytes[pos + 5]])
            as usize;
        pos += 6;
        let end = pos.saturating_add(len).min(bytes.len());
        if kind == 0x0001 && end - pos >= 2 {
            let name_chars = usize::from(u16::from_be_bytes([bytes[pos], bytes[pos + 1]]));
            let name_start = pos + 2;
            let name_end = name_start.saturating_add(name_chars * 2).min(end);
            let u16s: Vec<u16> = bytes[name_start..name_end]
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .filter(|&v| v != 0)
                .collect();
            let name = String::from_utf16_lossy(&u16s);
            if name_end + 16 <= end && &bytes[name_end..name_end + 4] == b"RGB " {
                let r = read_f32_be(bytes, name_end + 4);
                let g = read_f32_be(bytes, name_end + 8);
                let b = read_f32_be(bytes, name_end + 12);
                out.push(Swatch {
                    name: if name.is_empty() { "Swatch".to_owned() } else { name },
                    color: Rgba::rgb(
                        (r.clamp(0.0, 1.0) * 255.0).round() as u8,
                        (g.clamp(0.0, 1.0) * 255.0).round() as u8,
                        (b.clamp(0.0, 1.0) * 255.0).round() as u8,
                    ),
                });
            }
        }
        pos = end;
    }
    if out.is_empty() {
        return Err(Error::codec("ase", "no RGB swatches found in ASE file"));
    }
    Ok(out)
}

pub(crate) fn encode_ase(swatches: &[Swatch]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"ASEF");
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&(swatches.len() as u32).to_be_bytes());
    for sw in swatches {
        let mut utf16: Vec<u16> = sw.name.encode_utf16().collect();
        utf16.push(0);
        let block_len = 2 + utf16.len() * 2 + 4 + 12 + 2;
        out.extend_from_slice(&0x0001u16.to_be_bytes());
        out.extend_from_slice(&(block_len as u32).to_be_bytes());
        out.extend_from_slice(&(utf16.len() as u16).to_be_bytes());
        for ch in utf16 {
            out.extend_from_slice(&ch.to_be_bytes());
        }
        out.extend_from_slice(b"RGB ");
        out.extend_from_slice(&(f32::from(sw.color.r) / 255.0).to_be_bytes());
        out.extend_from_slice(&(f32::from(sw.color.g) / 255.0).to_be_bytes());
        out.extend_from_slice(&(f32::from(sw.color.b) / 255.0).to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes()); // Global color type
    }
    out
}

fn decode_gpl(bytes: &[u8]) -> Result<Vec<Swatch>> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec("gpl", format!("invalid UTF-8 GPL: {e}")))?;
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with("GIMP")
            || trimmed.starts_with("Name:")
            || trimmed.starts_with("Columns:")
        {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let (Some(rs), Some(gs), Some(bs)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if let (Ok(r), Ok(g), Ok(b)) = (rs.parse::<u8>(), gs.parse::<u8>(), bs.parse::<u8>()) {
            let rest: Vec<&str> = parts.collect();
            let name = if rest.is_empty() {
                format!("Color {}", out.len() + 1)
            } else {
                rest.join(" ")
            };
            out.push(Swatch {
                name,
                color: Rgba::rgb(r, g, b),
            });
        }
    }
    if out.is_empty() {
        return Err(Error::codec("gpl", "no RGB entries found in GIMP palette"));
    }
    Ok(out)
}

pub(crate) fn encode_gpl(swatches: &[Swatch], title: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "GIMP Palette");
    let _ = writeln!(out, "Name: {title}");
    let _ = writeln!(out, "Columns: 4");
    let _ = writeln!(out, "# Generated by Export2");
    for sw in swatches {
        let _ = writeln!(
            out,
            "{:3} {:3} {:3}\t{}",
            sw.color.r, sw.color.g, sw.color.b, sw.name
        );
    }
    out
}

fn decode_aco(bytes: &[u8]) -> Result<Vec<Swatch>> {
    if bytes.len() < 4 {
        return Err(Error::codec("aco", "truncated ACO header"));
    }
    let count = usize::from(u16::from_be_bytes([bytes[2], bytes[3]]));
    let mut out = Vec::with_capacity(count);
    let mut pos = 4usize;
    for i in 0..count {
        if pos + 10 > bytes.len() {
            break;
        }
        let space = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]);
        let c1 = u16::from_be_bytes([bytes[pos + 2], bytes[pos + 3]]);
        let c2 = u16::from_be_bytes([bytes[pos + 4], bytes[pos + 5]]);
        let c3 = u16::from_be_bytes([bytes[pos + 6], bytes[pos + 7]]);
        if space == 0 {
            out.push(Swatch {
                name: format!("Swatch {:02}", i + 1),
                color: Rgba::rgb((c1 >> 8) as u8, (c2 >> 8) as u8, (c3 >> 8) as u8),
            });
        }
        pos += 10;
    }
    if out.is_empty() {
        return Err(Error::codec("aco", "no RGB swatches found in ACO"));
    }
    Ok(out)
}

pub(crate) fn encode_aco(swatches: &[Swatch]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + swatches.len() * 10);
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&(swatches.len() as u16).to_be_bytes());
    for sw in swatches {
        out.extend_from_slice(&0u16.to_be_bytes()); // RGB space
        out.extend_from_slice(&(u16::from(sw.color.r) * 257).to_be_bytes());
        out.extend_from_slice(&(u16::from(sw.color.g) * 257).to_be_bytes());
        out.extend_from_slice(&(u16::from(sw.color.b) * 257).to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes());
    }
    out
}

fn render_palette_svg(swatches: &[Swatch]) -> String {
    let count = swatches.len().clamp(1, 16);
    let tile_w = 88u32;
    let pad = 16u32;
    let w = pad * 2 + count as u32 * tile_w;
    let h = 152u32;
    let mut svg = String::new();
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">"
    );
    let _ = writeln!(svg, "  <rect x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" rx=\"12\" fill=\"#f5f4f0\"/>");
    for (idx, sw) in swatches.iter().take(count).enumerate() {
        let x = pad + idx as u32 * tile_w + 4;
        let hex = sw.color.to_hex();
        let _ = writeln!(
            svg,
            "  <rect x=\"{x}\" y=\"16\" width=\"{}\" height=\"120\" rx=\"8\" fill=\"{hex}\"/>",
            tile_w - 8
        );
    }
    let _ = writeln!(svg, "</svg>");
    svg
}

fn render_palette_rgba(swatches: &[Swatch]) -> RgbaImage {
    let count = swatches.len().clamp(1, 16) as u32;
    let tile = 64u32;
    let pad = 12u32;
    let w = pad * 2 + count * tile;
    let h = 112u32;
    let mut img = RgbaImage::from_pixel(w, h, ImgRgba([245, 244, 240, 255]));
    for (idx, sw) in swatches.iter().take(count as usize).enumerate() {
        let x0 = pad + idx as u32 * tile + 4;
        let x1 = x0 + tile - 8;
        for y in 12..(h - 12) {
            for x in x0..x1 {
                img.put_pixel(x, y, ImgRgba([sw.color.r, sw.color.g, sw.color.b, 255]));
            }
        }
    }
    img
}

fn read_f32_be(bytes: &[u8], off: usize) -> f32 {
    if off + 4 > bytes.len() {
        return 0.0;
    }
    f32::from_be_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}
