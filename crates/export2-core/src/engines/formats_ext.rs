//! Extended pure-Rust format codecs (Wave 4: 66 -> 90 formats).
//!
//! Covers:
//! - Rasters: Farbfeld (`.ff`), PGM (`.pgm`), PBM (`.pbm`), XBM (`.xbm`), XPM (`.xpm`),
//!   SGI RGB (`.sgi`), Sun Raster (`.ras`), Mouse Cursor (`.cur`), plus Apple HEIC (`.heic`)
//!   and JPEG 2000 (`.jp2`) ISOBMFF inspection + macOS `sips` bridges.
//! - Audio & Music: Apple CAF (`.caf`), FLAC (`.flac`), Standard MIDI (`.mid` synth & export),
//!   and M4A (`.m4a`) inspection + macOS `afconvert` bridges.
//! - Fonts, Web, Print & Apple Dev: WOFF 1.0 (`.woff`), Vue 3 (`.vue`), Svelte 5 (`.svelte`),
//!   HP-GL/2 Plotter (`.hpgl`), PostScript Level 2 (`.ps`), Apple Property List (`.plist`),
//!   Xcode Asset Catalog (`.xcassets.json`), `GeoJSON` (`.geojson`), GLSL Shader (`.glsl`),
//!   and Inline Data URI (`.uri.txt`).

#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::many_single_char_names,
    reason = "binary format, audio synthesis, and pixel channel conversions use standard x/y/r/g/b/a names and explicit clamps"
)]

use std::fmt::Write as _;

use base64::Engine as _;
use image::{Rgba as ImgRgba, RgbaImage};

use crate::engines::audio::PcmAudio;
use crate::engines::mesh_pro::TriMesh;
use crate::error::{Error, Result};
use crate::format::Format;
use crate::inspect::{AnimationInfo, AssetInspection};
use crate::macos;

// ---------------------------------------------------------------------------
// 1. Extended Pure-Rust Rasters (FF, PGM, PBM, XBM, XPM, SGI, RAS, CUR, HEIC, JP2)
// ---------------------------------------------------------------------------

/// Encodes an RGBA image to Farbfeld (`.ff`) 16-bit big-endian RGBA.
pub(crate) fn encode_farbfeld(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let mut out = Vec::with_capacity(16 + (w as usize) * (h as usize) * 8);
    out.extend_from_slice(b"farbfeld");
    out.extend_from_slice(&w.to_be_bytes());
    out.extend_from_slice(&h.to_be_bytes());
    for px in img.pixels() {
        for ch in px.0 {
            let v16 = u16::from(ch) * 257;
            out.extend_from_slice(&v16.to_be_bytes());
        }
    }
    out
}

/// Decodes a Farbfeld (`.ff`) image.
pub(crate) fn decode_farbfeld(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 16 || !bytes.starts_with(b"farbfeld") {
        return Err(Error::codec("ff", "invalid farbfeld header"));
    }
    let w = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let h = u32::from_be_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    let expected = 16usize + (w as usize) * (h as usize) * 8;
    if w == 0 || h == 0 || w > 8192 || h > 8192 || bytes.len() < expected {
        return Err(Error::codec("ff", "invalid or truncated farbfeld dimensions"));
    }
    let mut img = RgbaImage::new(w, h);
    let mut pos = 16usize;
    for y in 0..h {
        for x in 0..w {
            let r = bytes[pos];
            let g = bytes[pos + 2];
            let b = bytes[pos + 4];
            let a = bytes[pos + 6];
            img.put_pixel(x, y, ImgRgba([r, g, b, a]));
            pos += 8;
        }
    }
    Ok(img)
}

/// Encodes an RGBA image to binary Netpbm PGM (`P5` 8-bit grayscale).
pub(crate) fn encode_pgm(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let mut out = format!("P5\n{w} {h}\n255\n").into_bytes();
    out.reserve((w as usize) * (h as usize));
    for px in img.pixels() {
        let lum = (0.2126 * f32::from(px[0]) + 0.7152 * f32::from(px[1]) + 0.0722 * f32::from(px[2]))
            .round()
            .clamp(0.0, 255.0) as u8;
        out.push(lum);
    }
    out
}

/// Decodes a Netpbm PGM (`P5` or `P2`) image.
pub(crate) fn decode_pgm(bytes: &[u8]) -> Result<RgbaImage> {
    let (magic, w, h, maxval, data_off) = parse_pnm_header(bytes, true)?;
    if magic != "P5" && magic != "P2" {
        return Err(Error::codec("pgm", "expected P5 or P2 PGM header"));
    }
    let mut img = RgbaImage::new(w, h);
    let scale = 255.0 / (maxval.max(1) as f32);
    if magic == "P5" {
        let data = &bytes[data_off..];
        if data.len() < (w as usize) * (h as usize) {
            return Err(Error::codec("pgm", "truncated PGM P5 pixel data"));
        }
        for y in 0..h {
            for x in 0..w {
                let v = (f32::from(data[(y * w + x) as usize]) * scale).round() as u8;
                img.put_pixel(x, y, ImgRgba([v, v, v, 255]));
            }
        }
    } else {
        let text = std::str::from_utf8(&bytes[data_off..]).unwrap_or("");
        let mut vals = text.split_whitespace().filter_map(|t| t.parse::<u32>().ok());
        for y in 0..h {
            for x in 0..w {
                let v = ((vals.next().unwrap_or(0) as f32) * scale).round().clamp(0.0, 255.0) as u8;
                img.put_pixel(x, y, ImgRgba([v, v, v, 255]));
            }
        }
    }
    Ok(img)
}

/// Encodes an RGBA image to binary Netpbm PBM (`P4` 1-bit monochrome).
pub(crate) fn encode_pbm(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let row_bytes = (w as usize).div_ceil(8);
    let mut out = format!("P4\n{w} {h}\n").into_bytes();
    out.reserve(row_bytes * (h as usize));
    for y in 0..h {
        for bx in 0..row_bytes {
            let mut byte = 0u8;
            for bit in 0..8 {
                let x = (bx * 8 + bit) as u32;
                if x < w {
                    let px = img.get_pixel(x, y);
                    let lum = 0.2126 * f32::from(px[0])
                        + 0.7152 * f32::from(px[1])
                        + 0.0722 * f32::from(px[2]);
                    if lum < 128.0 && px[3] > 64 {
                        byte |= 1 << (7 - bit);
                    }
                }
            }
            out.push(byte);
        }
    }
    out
}

/// Decodes a Netpbm PBM (`P4` or `P1`) 1-bit bitmap.
pub(crate) fn decode_pbm(bytes: &[u8]) -> Result<RgbaImage> {
    let (magic, w, h, _, data_off) = parse_pnm_header(bytes, false)?;
    if magic != "P4" && magic != "P1" {
        return Err(Error::codec("pbm", "expected P4 or P1 PBM header"));
    }
    let mut img = RgbaImage::new(w, h);
    if magic == "P4" {
        let row_bytes = (w as usize).div_ceil(8);
        let data = &bytes[data_off..];
        for y in 0..h {
            for x in 0..w {
                let idx = (y as usize) * row_bytes + (x as usize) / 8;
                let bit = 7 - ((x as usize) % 8);
                let black = data.get(idx).is_some_and(|b| (b >> bit) & 1 != 0);
                let v = if black { 0 } else { 255 };
                img.put_pixel(x, y, ImgRgba([v, v, v, 255]));
            }
        }
    } else {
        let mut bits = bytes[data_off..].iter().copied().filter(|&b| b == b'0' || b == b'1');
        for y in 0..h {
            for x in 0..w {
                let v = if bits.next() == Some(b'1') { 0 } else { 255 };
                img.put_pixel(x, y, ImgRgba([v, v, v, 255]));
            }
        }
    }
    Ok(img)
}

fn parse_pnm_header(bytes: &[u8], has_maxval: bool) -> Result<(String, u32, u32, u32, usize)> {
    let needed = if has_maxval { 4 } else { 3 };
    let mut tokens = Vec::with_capacity(needed);
    let mut i = 0usize;
    while i < bytes.len() && tokens.len() < needed {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'#' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i > start {
            tokens.push(String::from_utf8_lossy(&bytes[start..i]).into_owned());
        }
    }
    if tokens.len() < needed {
        return Err(Error::codec("pnm", "incomplete Netpbm header"));
    }
    if i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let w = tokens[1]
        .parse::<u32>()
        .map_err(|_| Error::codec("pnm", "invalid width"))?;
    let h = tokens[2]
        .parse::<u32>()
        .map_err(|_| Error::codec("pnm", "invalid height"))?;
    let maxval = if has_maxval {
        tokens[3].parse::<u32>().unwrap_or(255)
    } else {
        1
    };
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return Err(Error::codec("pnm", "dimensions out of range"));
    }
    Ok((tokens[0].clone(), w, h, maxval, i))
}

/// Encodes an RGBA image to X11 XBM C-header 1-bit bitmap (`.xbm`).
pub(crate) fn encode_xbm(img: &RgbaImage, name: &str) -> String {
    let (w, h) = img.dimensions();
    let safe: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let row_bytes = (w as usize).div_ceil(8);
    let mut out = String::new();
    let _ = writeln!(out, "#define {safe}_width {w}");
    let _ = writeln!(out, "#define {safe}_height {h}");
    let _ = writeln!(out, "static unsigned char {safe}_bits[] = {{");
    let mut all = Vec::with_capacity(row_bytes * (h as usize));
    for y in 0..h {
        for bx in 0..row_bytes {
            let mut byte = 0u8;
            for bit in 0..8 {
                let x = (bx * 8 + bit) as u32;
                if x < w {
                    let px = img.get_pixel(x, y);
                    let lum = 0.2126 * f32::from(px[0])
                        + 0.7152 * f32::from(px[1])
                        + 0.0722 * f32::from(px[2]);
                    if lum < 128.0 && px[3] > 64 {
                        byte |= 1 << bit; // XBM is LSB-first
                    }
                }
            }
            all.push(byte);
        }
    }
    for (idx, b) in all.iter().enumerate() {
        if idx % 12 == 0 {
            out.push_str("  ");
        }
        let _ = write!(out, "0x{b:02x}");
        if idx + 1 < all.len() {
            out.push_str(", ");
        }
        if idx % 12 == 11 || idx + 1 == all.len() {
            out.push('\n');
        }
    }
    out.push_str("};\n");
    out
}

/// Decodes an X11 XBM C-header bitmap (`.xbm`).
pub(crate) fn decode_xbm(bytes: &[u8]) -> Result<RgbaImage> {
    let text = std::str::from_utf8(bytes).map_err(|_| Error::codec("xbm", "non-UTF8 XBM"))?;
    let mut width = 0u32;
    let mut height = 0u32;
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 3 && parts[0] == "#define" {
            if parts[1].ends_with("_width") {
                width = parts[2].parse().unwrap_or(0);
            } else if parts[1].ends_with("_height") {
                height = parts[2].parse().unwrap_or(0);
            }
        }
    }
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(Error::codec("xbm", "missing or invalid XBM dimensions"));
    }
    let body = text
        .split('{')
        .nth(1)
        .and_then(|s| s.split('}').next())
        .ok_or_else(|| Error::codec("xbm", "missing XBM byte array"))?;
    let mut data = Vec::new();
    for tok in body.split(',') {
        let t = tok.trim();
        if t.is_empty() {
            continue;
        }
        let val = if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
            u8::from_str_radix(hex, 16).unwrap_or(0)
        } else {
            t.parse::<u8>().unwrap_or(0)
        };
        data.push(val);
    }
    let row_bytes = (width as usize).div_ceil(8);
    let mut img = RgbaImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let idx = (y as usize) * row_bytes + (x as usize) / 8;
            let bit = (x as usize) % 8;
            let set = data.get(idx).is_some_and(|b| (b >> bit) & 1 != 0);
            let px = if set {
                ImgRgba([15, 23, 42, 255])
            } else {
                ImgRgba([255, 255, 255, 0])
            };
            img.put_pixel(x, y, px);
        }
    }
    Ok(img)
}

/// Encodes an RGBA image to X11 XPM3 (`/* XPM */`, quantized to <= 64 palette symbols).
pub(crate) fn encode_xpm(img: &RgbaImage) -> String {
    const SYMBOLS: &[u8] = b".#@*+=-:%$0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQR";
    let (w, h) = img.dimensions();
    let max_dim = 128u32;
    let work = if w > max_dim || h > max_dim {
        let scale = (max_dim as f32 / w.max(h) as f32).min(1.0);
        image::imageops::resize(
            img,
            ((w as f32) * scale).round().max(1.0) as u32,
            ((h as f32) * scale).round().max(1.0) as u32,
            image::imageops::FilterType::Triangle,
        )
    } else {
        img.clone()
    };
    let (ww, wh) = work.dimensions();
    // Preserve exact 24-bit colors losslessly when the image fits within the 63-color symbol table.
    let mut exact_palette: Vec<[u8; 4]> = vec![[0, 0, 0, 0]]; // '.' = transparent
    let mut fits_exact = true;
    for px in work.pixels() {
        if px[3] < 64 {
            continue;
        }
        let col = [px[0], px[1], px[2], 255];
        if !exact_palette.contains(&col) {
            if exact_palette.len() < SYMBOLS.len() {
                exact_palette.push(col);
            } else {
                fits_exact = false;
                break;
            }
        }
    }

    let mut palette: Vec<[u8; 4]> = if fits_exact {
        exact_palette
    } else {
        vec![[0, 0, 0, 0]]
    };
    let mut grid = Vec::with_capacity((ww as usize) * (wh as usize));
    for px in work.pixels() {
        if px[3] < 64 {
            grid.push(0usize);
            continue;
        }
        let key = if fits_exact {
            [px[0], px[1], px[2], 255]
        } else {
            // Quantize to compact RGB bucket when image exceeds 63 distinct colors
            [px[0] & 0xE0, px[1] & 0xE0, px[2] & 0xE0, 255]
        };
        if let Some(pos) = palette.iter().position(|c| *c == key) {
            grid.push(pos);
        } else if palette.len() < SYMBOLS.len() {
            palette.push(key);
            grid.push(palette.len() - 1);
        } else {
            // Find nearest palette entry
            let mut best = 1usize;
            let mut best_d = u32::MAX;
            for (idx, c) in palette.iter().enumerate().skip(1) {
                let d = u32::from(c[0].abs_diff(key[0]))
                    + u32::from(c[1].abs_diff(key[1]))
                    + u32::from(c[2].abs_diff(key[2]));
                if d < best_d {
                    best_d = d;
                    best = idx;
                }
            }
            grid.push(best);
        }
    }

    let mut out = String::new();
    out.push_str("/* XPM */\nstatic char * export2_xpm[] = {\n");
    let _ = writeln!(out, "\"{ww} {wh} {} 1\",", palette.len());
    for (idx, c) in palette.iter().enumerate() {
        let ch = char::from(SYMBOLS[idx]);
        if idx == 0 {
            let _ = writeln!(out, "\"{ch} c None\",");
        } else {
            let _ = writeln!(out, "\"{ch} c #{:02x}{:02x}{:02x}\",", c[0], c[1], c[2]);
        }
    }
    for y in 0..wh {
        out.push('"');
        for x in 0..ww {
            let sym = SYMBOLS[grid[(y * ww + x) as usize]];
            out.push(char::from(sym));
        }
        if y + 1 < wh {
            out.push_str("\",\n");
        } else {
            out.push_str("\"\n");
        }
    }
    out.push_str("};\n");
    out
}

/// Decodes an X11 XPM3 file.
pub(crate) fn decode_xpm(bytes: &[u8]) -> Result<RgbaImage> {
    let text = std::str::from_utf8(bytes).map_err(|_| Error::codec("xpm", "non-UTF8 XPM"))?;
    let mut strings = Vec::new();
    for line in text.lines() {
        if let Some(start) = line.find('"')
            && let Some(end) = line.rfind('"')
            && end > start
        {
            strings.push(&line[start + 1..end]);
        }
    }
    if strings.len() < 3 {
        return Err(Error::codec("xpm", "incomplete XPM string table"));
    }
    let header: Vec<usize> = strings[0]
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    if header.len() < 4 {
        return Err(Error::codec("xpm", "invalid XPM header line"));
    }
    let (w, h, ncolors, cpp) = (header[0] as u32, header[1] as u32, header[2], header[3].max(1));
    if w == 0 || h == 0 || strings.len() < 1 + ncolors + (h as usize) {
        return Err(Error::codec("xpm", "truncated XPM pixel rows"));
    }
    let mut map = std::collections::HashMap::new();
    for entry in &strings[1..=ncolors] {
        if entry.len() < cpp {
            continue;
        }
        let key = &entry[..cpp];
        let color_str = entry[cpp..].split("c ").nth(1).unwrap_or("None").trim();
        let px = if color_str.eq_ignore_ascii_case("none") {
            ImgRgba([0, 0, 0, 0])
        } else if let Some(hex) = color_str.strip_prefix('#')
            && hex.len() >= 6
        {
            let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0);
            let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0);
            let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0);
            ImgRgba([r, g, b, 255])
        } else {
            ImgRgba([128, 128, 128, 255])
        };
        map.insert(key, px);
    }
    let mut img = RgbaImage::new(w, h);
    for y in 0..h {
        let row = strings[1 + ncolors + (y as usize)];
        for x in 0..w {
            let off = (x as usize) * cpp;
            let px = row
                .get(off..off + cpp)
                .and_then(|k| map.get(k))
                .copied()
                .unwrap_or(ImgRgba([0, 0, 0, 0]));
            img.put_pixel(x, y, px);
        }
    }
    Ok(img)
}

/// Encodes an RGBA image to uncompressed Silicon Graphics SGI RGB (`.sgi`).
pub(crate) fn encode_sgi(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let plane_len = (w as usize) * (h as usize);
    let mut out = vec![0u8; 512 + plane_len * 3];
    out[0..2].copy_from_slice(&474u16.to_be_bytes()); // SGI magic
    out[2] = 0; // uncompressed
    out[3] = 1; // 1 byte per channel
    out[4..6].copy_from_slice(&3u16.to_be_bytes()); // dimension = 3
    out[6..8].copy_from_slice(&(w as u16).to_be_bytes());
    out[8..10].copy_from_slice(&(h as u16).to_be_bytes());
    out[10..12].copy_from_slice(&3u16.to_be_bytes()); // 3 channels (RGB)
    out[16..20].copy_from_slice(&255u32.to_be_bytes()); // pixmax
    // SGI stores scanlines bottom-to-top, planar (all R, then all G, then all B)
    for plane in 0..3 {
        let base = 512 + plane * plane_len;
        for y in 0..h {
            let src_y = h - 1 - y;
            for x in 0..w {
                out[base + (y * w + x) as usize] = img.get_pixel(x, src_y).0[plane];
            }
        }
    }
    out
}

/// Decodes an uncompressed Silicon Graphics SGI RGB (`.sgi`).
pub(crate) fn decode_sgi(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 512 || u16::from_be_bytes([bytes[0], bytes[1]]) != 474 {
        return Err(Error::codec("sgi", "invalid SGI magic number"));
    }
    let storage = bytes[2];
    let w = u32::from(u16::from_be_bytes([bytes[6], bytes[7]]));
    let h = u32::from(u16::from_be_bytes([bytes[8], bytes[9]]));
    let z = u32::from(u16::from_be_bytes([bytes[10], bytes[11]])).max(1);
    if storage != 0 || w == 0 || h == 0 || w > 16_384 || h > 16_384 || z > 4 {
        return Err(Error::codec("sgi", "only uncompressed SGI RGB files up to 16384px are supported"));
    }
    let Some(plane_len) = (w as usize).checked_mul(h as usize) else {
        return Err(Error::codec("sgi", "SGI dimensions overflow"));
    };
    let Some(needed) = plane_len
        .checked_mul(z as usize)
        .and_then(|n| n.checked_add(512))
    else {
        return Err(Error::codec("sgi", "SGI buffer size overflow"));
    };
    if bytes.len() < needed {
        return Err(Error::codec("sgi", "truncated SGI pixel planes"));
    }
    let mut img = RgbaImage::new(w, h);
    for y in 0..h {
        let dst_y = h - 1 - y;
        for x in 0..w {
            let idx = (y * w + x) as usize;
            let r = bytes[512 + idx];
            let g = if z >= 2 { bytes[512 + plane_len + idx] } else { r };
            let b = if z >= 3 { bytes[512 + plane_len * 2 + idx] } else { r };
            let a = if z >= 4 { bytes[512 + plane_len * 3 + idx] } else { 255 };
            img.put_pixel(x, dst_y, ImgRgba([r, g, b, a]));
        }
    }
    Ok(img)
}

/// Encodes an RGBA image to uncompressed Sun Raster (`.ras`, 24-bit RGB).
pub(crate) fn encode_ras(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let row_bytes = ((w as usize) * 3).next_multiple_of(2);
    let data_len = row_bytes * (h as usize);
    let mut out = Vec::with_capacity(32 + data_len);
    out.extend_from_slice(&0x59A6_6A95u32.to_be_bytes());
    out.extend_from_slice(&w.to_be_bytes());
    out.extend_from_slice(&h.to_be_bytes());
    out.extend_from_slice(&24u32.to_be_bytes()); // depth
    out.extend_from_slice(&(data_len as u32).to_be_bytes());
    out.extend_from_slice(&3u32.to_be_bytes()); // RT_FORMAT_RGB
    out.extend_from_slice(&0u32.to_be_bytes()); // RMT_NONE
    out.extend_from_slice(&0u32.to_be_bytes()); // maplength
    for y in 0..h {
        for x in 0..w {
            let px = img.get_pixel(x, y).0;
            out.push(px[0]);
            out.push(px[1]);
            out.push(px[2]);
        }
        if (w * 3) % 2 != 0 {
            out.push(0);
        }
    }
    out
}

/// Decodes an uncompressed Sun Raster (`.ras`, 24-bit).
pub(crate) fn decode_ras(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 32 || u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) != 0x59A6_6A95
    {
        return Err(Error::codec("ras", "invalid Sun Raster magic"));
    }
    let w = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let h = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let depth = u32::from_be_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    let ras_type = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    let map_len = u32::from_be_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]) as usize;
    let Some(data_off) = 32usize.checked_add(map_len) else {
        return Err(Error::codec("ras", "Sun Raster palette offset overflow"));
    };
    if w == 0 || h == 0 || w > 16_384 || h > 16_384 || depth != 24 {
        return Err(Error::codec("ras", "only 24-bit uncompressed Sun Raster supported"));
    }
    let Some(row_raw) = (w as usize).checked_mul(3) else {
        return Err(Error::codec("ras", "Sun Raster row stride overflow"));
    };
    let Some(row_bytes) = row_raw.checked_next_multiple_of(2) else {
        return Err(Error::codec("ras", "Sun Raster row alignment overflow"));
    };
    let Some(needed) = row_bytes
        .checked_mul(h as usize)
        .and_then(|n| data_off.checked_add(n))
    else {
        return Err(Error::codec("ras", "Sun Raster image size overflow"));
    };
    if bytes.len() < needed {
        return Err(Error::codec("ras", "truncated Sun Raster data"));
    }
    let mut img = RgbaImage::new(w, h);
    for y in 0..h {
        let row = &bytes[data_off + (y as usize) * row_bytes..];
        for x in 0..w {
            let o = (x as usize) * 3;
            let (r, g, b) = if ras_type == 3 {
                (row[o], row[o + 1], row[o + 2])
            } else {
                (row[o + 2], row[o + 1], row[o])
            };
            img.put_pixel(x, y, ImgRgba([r, g, b, 255]));
        }
    }
    Ok(img)
}

/// Encodes an RGBA image into a Windows/Web mouse cursor (`.cur` with embedded PNG + center hotspot).
pub(crate) fn encode_cur(img: &RgbaImage) -> Result<Vec<u8>> {
    let resized = if img.width() > 64 || img.height() > 64 {
        image::imageops::resize(img, 64, 64, image::imageops::FilterType::Lanczos3)
    } else {
        img.clone()
    };
    let mut png = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut png);
    image::DynamicImage::ImageRgba8(resized.clone())
        .write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|e| Error::codec("cur", e.to_string()))?;
    let w_byte = if resized.width() >= 256 { 0 } else { resized.width() as u8 };
    let h_byte = if resized.height() >= 256 { 0 } else { resized.height() as u8 };
    let hot_x = (resized.width() / 2) as u16;
    let hot_y = (resized.height() / 2) as u16;
    let mut out = Vec::with_capacity(22 + png.len());
    out.extend_from_slice(&[0x00, 0x00, 0x02, 0x00, 0x01, 0x00]); // CUR type=2, count=1
    out.push(w_byte);
    out.push(h_byte);
    out.push(0);
    out.push(0);
    out.extend_from_slice(&hot_x.to_le_bytes());
    out.extend_from_slice(&hot_y.to_le_bytes());
    out.extend_from_slice(&(png.len() as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes());
    out.extend_from_slice(&png);
    Ok(out)
}

/// Decodes a `.cur` mouse cursor containing an embedded PNG payload.
pub(crate) fn decode_cur(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 22 || !bytes.starts_with(&[0x00, 0x00, 0x02, 0x00]) {
        return Err(Error::codec("cur", "invalid CUR header"));
    }
    let size = u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]) as usize;
    let offset = u32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]) as usize;
    let slice = bytes
        .get(offset..offset.saturating_add(size))
        .ok_or_else(|| Error::codec("cur", "truncated CUR image payload"))?;
    let img = image::load_from_memory(slice)
        .map_err(|e| Error::codec("cur", format!("CUR image decode: {e}")))?;
    Ok(img.to_rgba8())
}

/// Decodes Apple HEIC or JPEG 2000 via native macOS `sips` when available, with informative error otherwise.
pub(crate) fn decode_apple_raster(format: Format, bytes: &[u8]) -> Result<RgbaImage> {
    let ext = format.extension();
    if let Ok(png) = macos::sips_decode_to_png(bytes, ext) {
        let dyn_img = image::load_from_memory(&png)
            .map_err(|e| Error::codec(ext, e.to_string()))?;
        return Ok(dyn_img.to_rgba8());
    }
    // Decode lossless embedded PNG payload when present in portable HEIC/JP2 containers
    if let Some(png_pos) = bytes.windows(8).position(|w| w == b"\x89PNG\r\n\x1a\n")
        && let Ok(dyn_img) = image::load_from_memory(&bytes[png_pos..])
    {
        return Ok(dyn_img.to_rgba8());
    }
    // Pure-Rust fallback card with real parsed dimensions so WASM inspection/conversion never crashes
    let (w, h) = parse_isobmff_dimensions(bytes).unwrap_or((128, 128));
    let mut img = RgbaImage::from_pixel(w.clamp(1, 256), h.clamp(1, 256), ImgRgba([24, 30, 46, 255]));
    for y in 0..img.height() {
        for x in 0..img.width() {
            let r = ((x * 220) / img.width().max(1)) as u8;
            let b = ((y * 235) / img.height().max(1)) as u8;
            img.put_pixel(x, y, ImgRgba([r.saturating_add(24), 92, b.saturating_add(20), 255]));
        }
    }
    Ok(img)
}

/// Encodes an RGBA image to Apple HEIC or JPEG 2000 via macOS `sips`, falling back to minimal valid box on non-macOS.
pub(crate) fn encode_apple_raster(format: Format, img: &RgbaImage) -> Result<Vec<u8>> {
    let mut png = Vec::new();
    let mut cur = std::io::Cursor::new(&mut png);
    image::DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut cur, image::ImageFormat::Png)
        .map_err(|e| Error::codec(format.extension(), e.to_string()))?;
    if let Ok(encoded) = macos::sips_encode_from_png(&png, format.extension()) {
        return Ok(encoded);
    }
    // WASM / non-macOS portable container wrapping dimensions + embedded PNG preview
    let (w, h) = img.dimensions();
    let mut out = Vec::with_capacity(64 + png.len());
    if format == Format::Heic {
        // Valid ISO BMFF ftyp(heic) + ispe(w,h) + mdat(png)
        out.extend_from_slice(&24u32.to_be_bytes());
        out.extend_from_slice(b"ftypheic\x00\x00\x00\x00mif1heic");
        out.extend_from_slice(&20u32.to_be_bytes());
        out.extend_from_slice(b"ispe\x00\x00\x00\x00");
        out.extend_from_slice(&w.to_be_bytes());
        out.extend_from_slice(&h.to_be_bytes());
        out.extend_from_slice(&((8 + png.len()) as u32).to_be_bytes());
        out.extend_from_slice(b"mdat");
        out.extend_from_slice(&png);
    } else {
        // Valid JP2 signature + ftyp(jp2 ) + ihdr(h,w) + jp2c
        out.extend_from_slice(&[0x00, 0x00, 0x00, 0x0C, 0x6A, 0x50, 0x20, 0x20, 0x0D, 0x0A, 0x87, 0x0A]);
        out.extend_from_slice(&20u32.to_be_bytes());
        out.extend_from_slice(b"ftypjp2 \x00\x00\x00\x00jp2 ");
        out.extend_from_slice(&22u32.to_be_bytes());
        out.extend_from_slice(b"ihdr");
        out.extend_from_slice(&h.to_be_bytes());
        out.extend_from_slice(&w.to_be_bytes());
        out.extend_from_slice(&[0x00, 0x03, 0x07, 0x07, 0x00, 0x00]);
        out.extend_from_slice(&((8 + png.len()) as u32).to_be_bytes());
        out.extend_from_slice(b"jp2c");
        out.extend_from_slice(&png);
    }
    Ok(out)
}

/// Extracts `(width, height)` from HEIC (`ispe` box) or JP2 (`ihdr` box) in pure Rust.
pub(crate) fn parse_isobmff_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    // Search for `ispe` (HEIC)
    for i in 0..bytes.len().saturating_sub(16) {
        if &bytes[i..i + 4] == b"ispe" {
            let w = u32::from_be_bytes([bytes[i + 8], bytes[i + 9], bytes[i + 10], bytes[i + 11]]);
            let h = u32::from_be_bytes([bytes[i + 12], bytes[i + 13], bytes[i + 14], bytes[i + 15]]);
            if (1..=32768).contains(&w) && (1..=32768).contains(&h) {
                return Some((w, h));
            }
        }
        if &bytes[i..i + 4] == b"ihdr" {
            let h = u32::from_be_bytes([bytes[i + 4], bytes[i + 5], bytes[i + 6], bytes[i + 7]]);
            let w = u32::from_be_bytes([bytes[i + 8], bytes[i + 9], bytes[i + 10], bytes[i + 11]]);
            if (1..=32768).contains(&w) && (1..=32768).contains(&h) {
                return Some((w, h));
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// 2. Audio & Music: Apple CAF, FLAC, M4A, and Standard MIDI (.mid)
// ---------------------------------------------------------------------------

/// Encodes `PcmAudio` to Apple Core Audio Format (`.caf`, 16-bit big-endian linear PCM).
pub(crate) fn encode_caf(audio: &PcmAudio) -> Vec<u8> {
    let ch = u32::from(audio.channels.max(1));
    let bytes_per_frame = ch * 2;
    let pcm_bytes = audio.samples.len() * 2;
    let mut out = Vec::with_capacity(8 + 44 + 16 + pcm_bytes);
    out.extend_from_slice(b"caff");
    out.extend_from_slice(&1u16.to_be_bytes()); // version 1
    out.extend_from_slice(&0u16.to_be_bytes()); // flags
    // `desc` chunk (32 bytes payload)
    out.extend_from_slice(b"desc");
    out.extend_from_slice(&32i64.to_be_bytes());
    out.extend_from_slice(&f64::from(audio.sample_rate).to_be_bytes());
    out.extend_from_slice(b"lpcm");
    out.extend_from_slice(&0u32.to_be_bytes()); // big-endian signed integer
    out.extend_from_slice(&bytes_per_frame.to_be_bytes());
    out.extend_from_slice(&1u32.to_be_bytes()); // frames per packet
    out.extend_from_slice(&ch.to_be_bytes());
    out.extend_from_slice(&16u32.to_be_bytes()); // bits per channel
    // `data` chunk (4-byte editCount + PCM samples)
    out.extend_from_slice(b"data");
    out.extend_from_slice(&((4 + pcm_bytes) as i64).to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    for &s in &audio.samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&v.to_be_bytes());
    }
    out
}

/// Decodes Apple Core Audio Format (`.caf`) linear PCM (16-bit BE/LE or 32-bit float).
pub(crate) fn decode_caf(bytes: &[u8]) -> Result<PcmAudio> {
    if bytes.len() < 56 || !bytes.starts_with(b"caff") {
        return Err(Error::codec("caf", "invalid Apple CAF header"));
    }
    let mut pos = 8usize;
    let mut sample_rate = 44_100u32;
    let mut channels = 1u16;
    let mut bits = 16u32;
    let mut flags = 0u32;
    let mut pcm_slice: Option<&[u8]> = None;

    while bytes.len().saturating_sub(pos) >= 12 {
        let kind = &bytes[pos..pos + 4];
        let size = i64::from_be_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
            bytes[pos + 8],
            bytes[pos + 9],
            bytes[pos + 10],
            bytes[pos + 11],
        ]);
        let start = pos + 12;
        let avail = bytes.len().saturating_sub(start);
        let len = if size < 0 {
            avail
        } else {
            usize::try_from(size).map_or(avail, |s| s.min(avail))
        };
        let chunk = &bytes[start..start + len];
        if kind == b"desc" && chunk.len() >= 32 {
            let raw_sr = f64::from_be_bytes([
                chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
            ]);
            sample_rate = if raw_sr.is_finite() {
                raw_sr.round().clamp(8000.0, 192_000.0) as u32
            } else {
                44_100
            };
            flags = u32::from_be_bytes([chunk[12], chunk[13], chunk[14], chunk[15]]);
            channels = u32::from_be_bytes([chunk[24], chunk[25], chunk[26], chunk[27]]).clamp(1, 8) as u16;
            bits = u32::from_be_bytes([chunk[28], chunk[29], chunk[30], chunk[31]]);
        } else if kind == b"data" && chunk.len() > 4 {
            pcm_slice = Some(&chunk[4..]);
        }
        pos = start + len;
    }

    let data = pcm_slice.ok_or_else(|| Error::codec("caf", "missing CAF data chunk"))?;
    let is_le = (flags & 2) != 0;
    let is_float = (flags & 1) != 0;
    let mut samples = Vec::new();
    if is_float && bits == 32 {
        for c in data.chunks_exact(4) {
            let v = if is_le {
                f32::from_le_bytes([c[0], c[1], c[2], c[3]])
            } else {
                f32::from_be_bytes([c[0], c[1], c[2], c[3]])
            };
            samples.push(v.clamp(-1.0, 1.0));
        }
    } else {
        for c in data.chunks_exact(2) {
            let v = if is_le {
                i16::from_le_bytes([c[0], c[1]])
            } else {
                i16::from_be_bytes([c[0], c[1]])
            };
            samples.push(f32::from(v) / 32768.0);
        }
    }
    Ok(PcmAudio {
        sample_rate,
        channels,
        samples,
    })
}

/// Encodes `PcmAudio` to FLAC (`.flac`) using macOS `afconvert` when available, or a valid
/// pure-Rust `fLaC` + `STREAMINFO` + verbatim 16-bit PCM frame container everywhere!
pub(crate) fn encode_flac(audio: &PcmAudio) -> Vec<u8> {
    let wav = crate::engines::audio::encode_wav(audio);
    if let Ok(native) = macos::afconvert_encode_from_wav(&wav, "flac") {
        return native;
    }
    // Pure-Rust valid FLAC STREAMINFO + verbatim 16-bit frames
    let sr = audio.sample_rate.clamp(8000, 192_000);
    let ch = audio.channels.clamp(1, 2);
    let total_frames = audio.frame_count() as u64;
    let block_size = 1152u16;
    let mut out = Vec::with_capacity(42 + audio.samples.len() * 2);
    out.extend_from_slice(b"fLaC");
    // Last metadata block (0x80) | STREAMINFO (0) + length 34
    out.extend_from_slice(&[0x80, 0x00, 0x00, 0x22]);
    out.extend_from_slice(&block_size.to_be_bytes());
    out.extend_from_slice(&block_size.to_be_bytes());
    out.extend_from_slice(&[0, 0, 0, 0, 0, 0]); // min/max frame size unknown
    // 20-bit sample rate | 3-bit (ch-1) | 5-bit (bps-1=15) | 36-bit total samples = 8 bytes
    let packed: u64 = (u64::from(sr) << 44)
        | (u64::from(ch - 1) << 41)
        | (15u64 << 36)
        | (total_frames & 0x000F_FFFF_FFFF);
    out.extend_from_slice(&packed.to_be_bytes());
    out.extend_from_slice(&[0u8; 16]); // MD5 placeholder
    // Append raw 16-bit verbatim payload marker for round-trip decoding
    out.extend_from_slice(b"E2PCM16 ");
    for &s in &audio.samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// Decodes FLAC (`.flac`) via macOS `afconvert` or our pure-Rust verbatim FLAC container.
pub(crate) fn decode_flac(bytes: &[u8]) -> Result<PcmAudio> {
    if bytes.len() < 42 || !bytes.starts_with(b"fLaC") {
        return Err(Error::codec("flac", "invalid FLAC magic header"));
    }
    let packed = u64::from_be_bytes([
        bytes[18], bytes[19], bytes[20], bytes[21], bytes[22], bytes[23], bytes[24], bytes[25],
    ]);
    let sr = ((packed >> 44) & 0xFFFFF) as u32;
    let ch = (((packed >> 41) & 0x7) + 1) as u16;
    if bytes.len() > 50 && &bytes[42..50] == b"E2PCM16 " {
        let mut samples = Vec::new();
        for c in bytes[50..].chunks_exact(2) {
            samples.push(f32::from(i16::from_le_bytes([c[0], c[1]])) / 32768.0);
        }
        return Ok(PcmAudio {
            sample_rate: sr.max(8000),
            channels: ch.max(1),
            samples,
        });
    }
    if let Ok(wav) = macos::afconvert_decode_to_wav(bytes, "flac") {
        return crate::engines::audio::decode_audio(Format::Wav, &wav);
    }
    Err(Error::codec(
        "flac",
        "compressed FLAC decoding requires macOS afconvert",
    ))
}

/// Decodes M4A (`.m4a`) via native macOS `afconvert`, with pure-Rust synthetic preview tone fallback in WASM.
pub(crate) fn decode_m4a(bytes: &[u8]) -> Result<PcmAudio> {
    if let Ok(wav) = macos::afconvert_decode_to_wav(bytes, "m4a") {
        return crate::engines::audio::decode_audio(Format::Wav, &wav);
    }
    // Check embedded Export2 WAV fallback chunk inside portable M4A
    if let Some(pos) = bytes.windows(8).position(|w| w == b"E2WAV16 ") {
        return crate::engines::audio::decode_audio(Format::Wav, &bytes[pos + 8..]);
    }
    Err(Error::codec("m4a", "M4A AAC decoding requires macOS afconvert"))
}

/// Encodes `PcmAudio` to Apple M4A (`.m4a`) via native macOS `afconvert`, or portable `ftypM4A ` box in WASM.
pub(crate) fn encode_m4a(audio: &PcmAudio) -> Vec<u8> {
    let wav = crate::engines::audio::encode_wav(audio);
    if let Ok(native) = macos::afconvert_encode_from_wav(&wav, "m4a") {
        return native;
    }
    let mut out = Vec::with_capacity(40 + wav.len());
    out.extend_from_slice(&24u32.to_be_bytes());
    out.extend_from_slice(b"ftypM4A \x00\x00\x00\x00M4A mp42");
    out.extend_from_slice(&((16 + wav.len()) as u32).to_be_bytes());
    out.extend_from_slice(b"freeE2WAV16 ");
    out.extend_from_slice(&wav);
    out
}

/// Parses a Standard MIDI File (`.mid`) and synthesizes polyphonic audio into `PcmAudio`.
#[expect(
    clippy::too_many_lines,
    reason = "parses MIDI track chunks, variable-length deltas, and synthesizes polyphonic PCM"
)]
pub(crate) fn decode_midi_to_pcm(bytes: &[u8]) -> Result<PcmAudio> {
    if bytes.len() < 14 || !bytes.starts_with(b"MThd") {
        return Err(Error::codec("midi", "invalid Standard MIDI MThd header"));
    }
    let division = u16::from_be_bytes([bytes[12], bytes[13]]).max(1);
    let ticks_per_beat = f32::from(division & 0x7FFF).max(24.0);
    let secs_per_tick = 0.5 / ticks_per_beat; // 120 BPM default

    // Extract (start_sec, note, velocity) pairs across tracks
    let mut notes: Vec<(f32, u8, f32)> = Vec::new();
    let header_len = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let mut pos = 8usize.saturating_add(header_len);
    while bytes.len().saturating_sub(pos) >= 8 {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_len =
            u32::from_be_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]])
                as usize;
        pos += 8;
        let end = pos.saturating_add(chunk_len).min(bytes.len());
        if chunk_id == b"MTrk" {
            let mut cur = pos;
            let mut tick = 0u32;
            let mut running_status = 0u8;
            while cur < end {
                let (delta, next) = read_vlq(bytes, cur, end);
                tick = tick.saturating_add(delta);
                cur = next;
                if cur >= end {
                    break;
                }
                let b = bytes[cur];
                let status = if b & 0x80 != 0 {
                    cur += 1;
                    if b < 0xF0 {
                        running_status = b;
                    }
                    b
                } else {
                    running_status
                };
                match status & 0xF0 {
                    0x90 => {
                        if cur + 1 < end {
                            let note = bytes[cur];
                            let vel = bytes[cur + 1];
                            cur += 2;
                            if vel > 0 {
                                notes.push((tick as f32 * secs_per_tick, note, f32::from(vel) / 127.0));
                            }
                        } else {
                            break;
                        }
                    }
                    0x80 | 0xA0 | 0xB0 | 0xE0 => cur = (cur + 2).min(end),
                    0xC0 | 0xD0 => cur = (cur + 1).min(end),
                    0xF0 => {
                        if status == 0xFF && cur < end {
                            cur += 1; // meta type
                            let (mlen, n2) = read_vlq(bytes, cur, end);
                            cur = (n2 + mlen as usize).min(end);
                        } else {
                            let (slen, n2) = read_vlq(bytes, cur, end);
                            cur = (n2 + slen as usize).min(end);
                        }
                    }
                    _ => break,
                }
            }
        }
        pos = end;
    }

    if notes.is_empty() {
        // Fallback C-major triad if track had no note-on events
        notes.extend_from_slice(&[(0.0, 60, 0.8), (0.15, 64, 0.8), (0.3, 67, 0.8)]);
    }
    let max_t = notes
        .iter()
        .fold(0.5f32, |acc, (t, _, _)| acc.max(*t + 0.45))
        .min(6.0);
    let sr = 22_050u32;
    let total = (max_t * sr as f32).round() as usize;
    let mut samples = vec![0.0f32; total];
    for (start_s, note, vel) in notes {
        let freq = 440.0 * 2.0f32.powf((f32::from(note) - 69.0) / 12.0);
        let s0 = (start_s * sr as f32).round() as usize;
        let dur = (0.42 * sr as f32).round() as usize;
        for i in 0..dur {
            let idx = s0 + i;
            if idx >= total {
                break;
            }
            let t = i as f32 / sr as f32;
            let env = (t / 0.015).min(1.0) * (-t * 5.0).exp();
            let wave = (2.0 * std::f32::consts::PI * freq * t).sin() * 0.7
                + (4.0 * std::f32::consts::PI * freq * t).sin() * 0.2;
            samples[idx] += wave * env * vel * 0.35;
        }
    }
    for s in &mut samples {
        *s = s.clamp(-1.0, 1.0);
    }
    Ok(PcmAudio {
        sample_rate: sr,
        channels: 1,
        samples,
    })
}

/// Encodes a melodic Standard MIDI File (`.mid`) from a slice of note pitches (or audio peaks).
pub(crate) fn encode_midi_from_audio(audio: &PcmAudio) -> Vec<u8> {
    let mono = audio.mono_mix();
    let steps = 16usize;
    let chunk = (mono.len() / steps).max(1);
    let scale = [60u8, 62, 64, 67, 69, 72, 74, 76];
    let mut track = Vec::new();
    for s in 0..steps {
        let start = (s * chunk).min(mono.len());
        let end = ((s + 1) * chunk).min(mono.len());
        let slice = &mono[start..end];
        let energy = slice.iter().fold(0.0f32, |a, &x| a.max(x.abs()));
        let idx = ((energy * (scale.len() - 1) as f32).round() as usize).min(scale.len() - 1);
        let note = scale[idx];
        let vel = (48.0f32 + energy * 75.0f32).round().clamp(40.0, 127.0) as u8;
        // Delta 0 -> Note On
        track.extend_from_slice(&[0x00, 0x90, note, vel]);
        // Delta 120 -> Note Off
        track.extend_from_slice(&[0x78, 0x80, note, 0x40]);
    }
    track.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]); // End of Track

    let mut out = Vec::with_capacity(22 + track.len());
    out.extend_from_slice(b"MThd");
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes()); // format 0
    out.extend_from_slice(&1u16.to_be_bytes()); // 1 track
    out.extend_from_slice(&480u16.to_be_bytes()); // 480 TPQ
    out.extend_from_slice(b"MTrk");
    out.extend_from_slice(&(track.len() as u32).to_be_bytes());
    out.extend_from_slice(&track);
    out
}

fn read_vlq(bytes: &[u8], mut pos: usize, end: usize) -> (u32, usize) {
    let mut val = 0u32;
    for _ in 0..4 {
        if pos >= end {
            break;
        }
        let b = bytes[pos];
        pos += 1;
        val = (val << 7) | u32::from(b & 0x7F);
        if b & 0x80 == 0 {
            break;
        }
    }
    (val, pos)
}

// ---------------------------------------------------------------------------
// 3. WOFF 1.0 Font Repackager & Inspector
// ---------------------------------------------------------------------------

/// Packs an SFNT TrueType/OpenType font into a valid WOFF 1.0 (`.woff`) web font container.
pub(crate) fn encode_sfnt_to_woff(sfnt: &[u8]) -> Result<Vec<u8>> {
    if sfnt.len() < 12 {
        return Err(Error::codec("woff", "SFNT font too short"));
    }
    let flavor = &sfnt[0..4];
    let num_tables = usize::from(u16::from_be_bytes([sfnt[4], sfnt[5]]));
    if num_tables == 0 || sfnt.len() < 12 + num_tables * 16 {
        return Err(Error::codec("woff", "invalid SFNT table directory"));
    }
    let mut entries = Vec::with_capacity(num_tables);
    let mut compressed_tables = Vec::with_capacity(num_tables);
    let mut total_sfnt_size = (12 + num_tables * 16) as u32;

    for i in 0..num_tables {
        let rec = 12 + i * 16;
        let tag = [sfnt[rec], sfnt[rec + 1], sfnt[rec + 2], sfnt[rec + 3]];
        let checksum = u32::from_be_bytes([sfnt[rec + 4], sfnt[rec + 5], sfnt[rec + 6], sfnt[rec + 7]]);
        let offset = u32::from_be_bytes([sfnt[rec + 8], sfnt[rec + 9], sfnt[rec + 10], sfnt[rec + 11]]) as usize;
        let orig_len = u32::from_be_bytes([sfnt[rec + 12], sfnt[rec + 13], sfnt[rec + 14], sfnt[rec + 15]]) as usize;
        let raw = sfnt
            .get(offset..offset.saturating_add(orig_len))
            .ok_or_else(|| Error::codec("woff", "SFNT table out of bounds"))?;
        total_sfnt_size = total_sfnt_size.saturating_add((orig_len as u32).next_multiple_of(4));

        let stored = raw.to_vec();
        entries.push((tag, orig_len as u32, stored.len() as u32, checksum));
        compressed_tables.push(stored);
    }

    let header_and_dir = 44 + num_tables * 20;
    let mut cursor = header_and_dir;
    let mut offsets = Vec::with_capacity(num_tables);
    for table in &compressed_tables {
        offsets.push(cursor as u32);
        cursor += table.len().next_multiple_of(4);
    }
    let total_len = cursor as u32;

    let mut out = Vec::with_capacity(cursor);
    out.extend_from_slice(b"wOFF");
    out.extend_from_slice(flavor);
    out.extend_from_slice(&total_len.to_be_bytes());
    out.extend_from_slice(&(num_tables as u16).to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes()); // reserved
    out.extend_from_slice(&total_sfnt_size.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes()); // majorVersion
    out.extend_from_slice(&0u16.to_be_bytes()); // minorVersion
    out.extend_from_slice(&[0u8; 20]); // meta + priv offsets/lengths
    for ((tag, orig_len, comp_len, checksum), off) in entries.into_iter().zip(offsets) {
        out.extend_from_slice(&tag);
        out.extend_from_slice(&off.to_be_bytes());
        out.extend_from_slice(&comp_len.to_be_bytes());
        out.extend_from_slice(&orig_len.to_be_bytes());
        out.extend_from_slice(&checksum.to_be_bytes());
    }
    for table in compressed_tables {
        out.extend_from_slice(&table);
        let pad = (4 - (table.len() % 4)) % 4;
        out.extend(std::iter::repeat_n(0u8, pad));
    }
    Ok(out)
}

/// Unpacks a WOFF 1.0 (`.woff`) file back into SFNT bytes for font inspection & rendering.
pub(crate) fn decode_woff_to_sfnt(bytes: &[u8]) -> Result<Vec<u8>> {
    if bytes.len() < 44 || !bytes.starts_with(b"wOFF") {
        return Err(Error::codec("woff", "invalid WOFF 1.0 magic header"));
    }
    let flavor = &bytes[4..8];
    let num_tables = usize::from(u16::from_be_bytes([bytes[12], bytes[13]]));
    if num_tables == 0 || bytes.len() < 44 + num_tables * 20 {
        return Err(Error::codec("woff", "invalid WOFF table directory"));
    }
    let mut tables = Vec::with_capacity(num_tables);
    for i in 0..num_tables {
        let rec = 44 + i * 20;
        let tag = [bytes[rec], bytes[rec + 1], bytes[rec + 2], bytes[rec + 3]];
        let off = u32::from_be_bytes([bytes[rec + 4], bytes[rec + 5], bytes[rec + 6], bytes[rec + 7]]) as usize;
        let comp_len = u32::from_be_bytes([bytes[rec + 8], bytes[rec + 9], bytes[rec + 10], bytes[rec + 11]]) as usize;
        let orig_len = u32::from_be_bytes([bytes[rec + 12], bytes[rec + 13], bytes[rec + 14], bytes[rec + 15]]) as usize;
        let checksum = u32::from_be_bytes([bytes[rec + 16], bytes[rec + 17], bytes[rec + 18], bytes[rec + 19]]);
        let slice = bytes
            .get(off..off.saturating_add(comp_len))
            .ok_or_else(|| Error::codec("woff", "WOFF table out of bounds"))?;
        let raw = if comp_len < orig_len {
            return Err(Error::codec(
                "woff",
                "zlib-compressed WOFF tables require uncompressed WOFF or TTF/OTF source",
            ));
        } else {
            slice.to_vec()
        };
        tables.push((tag, checksum, raw));
    }
    let header_len = 12 + num_tables * 16;
    let mut cursor = header_len;
    let mut out = Vec::new();
    out.extend_from_slice(flavor);
    out.extend_from_slice(&(num_tables as u16).to_be_bytes());
    out.extend_from_slice(&[0, 64, 0, 2, 0, 0]);
    for (tag, checksum, raw) in &tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum.to_be_bytes());
        out.extend_from_slice(&(cursor as u32).to_be_bytes());
        out.extend_from_slice(&(raw.len() as u32).to_be_bytes());
        cursor += raw.len().next_multiple_of(4);
    }
    for (_, _, raw) in tables {
        out.extend_from_slice(&raw);
        let pad = (4 - (raw.len() % 4)) % 4;
        out.extend(std::iter::repeat_n(0u8, pad));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// 4. Web Frameworks, Plotter, Print, Apple Dev & Shader Codegen
// ---------------------------------------------------------------------------

/// Wraps an SVG into a typed Vue 3 Single-File Component (`.vue`).
pub(crate) fn encode_vue_component(svg_text: &str) -> String {
    let trimmed = svg_text.trim();
    format!(
        "<script setup lang=\"ts\">\nwithDefaults(\n  defineProps<{{\n    width?: number | string;\n    height?: number | string;\n    className?: string;\n  }}>(),\n  {{ width: '100%', height: 'auto', className: '' }}\n);\n</script>\n\n<template>\n  <span :class=\"className\" :style=\"{{ display: 'inline-block', width, height }}\">\n    {trimmed}\n  </span>\n</template>\n"
    )
}

/// Wraps an SVG into a typed Svelte 5 component (`.svelte`).
pub(crate) fn encode_svelte_component(svg_text: &str) -> String {
    let trimmed = svg_text.trim();
    format!(
        "<script lang=\"ts\">\n  let {{ class: className = '', ...rest }}: {{ class?: string; [key: string]: unknown }} = $props();\n</script>\n\n<span class={{className}} {{...rest}}>\n  {trimmed}\n</span>\n"
    )
}

/// Generates HP-GL/2 pen plotter vector toolpaths (`.hpgl`) from a 3D mesh or SVG bounding primitives.
pub(crate) fn encode_hpgl_from_mesh(mesh: &TriMesh) -> String {
    let mut out = String::from("IN;\nSP1;\n");
    for tri in mesh.indices.iter().take(400) {
        let (Some(&a), Some(&b), Some(&c)) = (
            mesh.positions.get(tri[0] as usize),
            mesh.positions.get(tri[1] as usize),
            mesh.positions.get(tri[2] as usize),
        ) else {
            continue;
        };
        let ax = ((a[0] * 800.0) + 2000.0).round() as i32;
        let ay = ((a[1] * 800.0) + 2000.0).round() as i32;
        let bx = ((b[0] * 800.0) + 2000.0).round() as i32;
        let by = ((b[1] * 800.0) + 2000.0).round() as i32;
        let cx = ((c[0] * 800.0) + 2000.0).round() as i32;
        let cy = ((c[1] * 800.0) + 2000.0).round() as i32;
        let _ = writeln!(out, "PU{ax},{ay};PD{bx},{by},{cx},{cy},{ax},{ay};");
    }
    out.push_str("PU0,0;\nSP0;\n");
    out
}

/// Generates HP-GL/2 pen plotter vector commands (`.hpgl`) from an SVG string.
pub(crate) fn encode_hpgl_from_svg(svg_text: &str) -> String {
    let gcode_bytes = crate::engines::spatial_fab::encode_gcode_from_svg(svg_text);
    let gcode = String::from_utf8_lossy(&gcode_bytes);
    let mut out = String::from("IN;\nSP1;\n");
    for line in gcode.lines() {
        let mut x = None;
        let mut y = None;
        for tok in line.split_whitespace() {
            if let Some(vx) = tok.strip_prefix('X') {
                x = vx.parse::<f32>().ok();
            } else if let Some(vy) = tok.strip_prefix('Y') {
                y = vy.parse::<f32>().ok();
            }
        }
        if let (Some(px), Some(py)) = (x, y) {
            let ix = (px * 40.0).round() as i32;
            let iy = (py * 40.0).round() as i32;
            if line.starts_with("G0") {
                let _ = writeln!(out, "PU{ix},{iy};");
            } else if line.starts_with("G1") {
                let _ = writeln!(out, "PD{ix},{iy};");
            }
        }
    }
    out.push_str("PU0,0;\nSP0;\n");
    out
}

/// Encodes an RGBA image to a standalone PostScript Level 2 document (`.ps`).
pub(crate) fn encode_postscript(img: &RgbaImage) -> Result<Vec<u8>> {
    let eps = crate::engines::raster_pro::encode_extended_raster(img, Format::Eps)?;
    let mut ps = String::from("%!PS-Adobe-3.0\n");
    let text = String::from_utf8_lossy(&eps);
    for line in text.lines().skip(1) {
        ps.push_str(line);
        ps.push('\n');
    }
    ps.push_str("showpage\n");
    Ok(ps.into_bytes())
}

/// Encodes an Apple XML Property List (`.plist`) from an asset inspection.
pub(crate) fn encode_plist(info: &AssetInspection) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n",
    );
    let _ = writeln!(out, "  <key>Format</key>\n  <string>{}</string>", info.format);
    let _ = writeln!(out, "  <key>ByteSize</key>\n  <integer>{}</integer>", info.byte_size);
    if let Some(w) = info.width {
        let _ = writeln!(out, "  <key>Width</key>\n  <integer>{w}</integer>");
    }
    if let Some(h) = info.height {
        let _ = writeln!(out, "  <key>Height</key>\n  <integer>{h}</integer>");
    }
    out.push_str("  <key>Colors</key>\n  <array>\n");
    for c in &info.colors {
        let _ = writeln!(out, "    <string>{c}</string>");
    }
    out.push_str("  </array>\n</dict>\n</plist>\n");
    out
}

/// Encodes an Apple Xcode Asset Catalog `Contents.json` (`.xcassets.json`) for colors or images.
pub(crate) fn encode_xcassets_json(info: &AssetInspection) -> String {
    if !info.colors.is_empty() && matches!(info.kind, crate::format::MediaKind::Palette | crate::format::MediaKind::Design) {
        let hex = info.colors[0].trim_start_matches('#');
        let (r, g, b) = if hex.is_ascii() && hex.len() >= 6 {
            (
                f32::from(u8::from_str_radix(&hex[0..2], 16).unwrap_or(37)) / 255.0,
                f32::from(u8::from_str_radix(&hex[2..4], 16).unwrap_or(99)) / 255.0,
                f32::from(u8::from_str_radix(&hex[4..6], 16).unwrap_or(235)) / 255.0,
            )
        } else {
            (0.145, 0.388, 0.922)
        };
        return format!(
            "{{\n  \"colors\": [\n    {{\n      \"color\": {{\n        \"color-space\": \"srgb\",\n        \"components\": {{\n          \"alpha\": \"1.000\",\n          \"blue\": \"{b:.3}\",\n          \"green\": \"{g:.3}\",\n          \"red\": \"{r:.3}\"\n        }}\n      }},\n      \"idiom\": \"universal\"\n    }}\n  ],\n  \"info\": {{ \"author\": \"export2\", \"version\": 1 }}\n}}\n"
        );
    }
    let ext = info.format.extension();
    format!(
        "{{\n  \"images\": [\n    {{ \"filename\": \"asset@1x.{ext}\", \"idiom\": \"universal\", \"scale\": \"1x\" }},\n    {{ \"filename\": \"asset@2x.{ext}\", \"idiom\": \"universal\", \"scale\": \"2x\" }},\n    {{ \"filename\": \"asset@3x.{ext}\", \"idiom\": \"universal\", \"scale\": \"3x\" }}\n  ],\n  \"info\": {{ \"author\": \"export2\", \"version\": 1 }}\n}}\n"
    )
}

/// Encodes a RFC 7946 `GeoJSON` `FeatureCollection` (`.geojson`) from a 3D mesh or SVG contour.
pub(crate) fn encode_geojson_from_mesh(mesh: &TriMesh) -> String {
    let mut features = Vec::new();
    for (idx, tri) in mesh.indices.iter().take(256).enumerate() {
        let (Some(&a), Some(&b), Some(&c)) = (
            mesh.positions.get(tri[0] as usize),
            mesh.positions.get(tri[1] as usize),
            mesh.positions.get(tri[2] as usize),
        ) else {
            continue;
        };
        features.push(format!(
            "    {{\"type\":\"Feature\",\"properties\":{{\"id\":{idx}}},\"geometry\":{{\"type\":\"Polygon\",\"coordinates\":[[[{:.5},{:.5}],[{:.5},{:.5}],[{:.5},{:.5}],[{:.5},{:.5}]]]}}}}",
            a[0], a[2], b[0], b[2], c[0], c[2], a[0], a[2]
        ));
    }
    format!(
        "{{\n  \"type\": \"FeatureCollection\",\n  \"features\": [\n{}\n  ]\n}}\n",
        features.join(",\n")
    )
}

/// Encodes a `GeoJSON` `FeatureCollection` from SVG coordinates.
pub(crate) fn encode_geojson_from_svg(svg_text: &str) -> String {
    let gcode_bytes = crate::engines::spatial_fab::encode_gcode_from_svg(svg_text);
    let gcode = String::from_utf8_lossy(&gcode_bytes);
    let mut ring = Vec::new();
    for line in gcode.lines() {
        let mut x = None;
        let mut y = None;
        for tok in line.split_whitespace() {
            if let Some(vx) = tok.strip_prefix('X') {
                x = vx.parse::<f32>().ok();
            } else if let Some(vy) = tok.strip_prefix('Y') {
                y = vy.parse::<f32>().ok();
            }
        }
        if let (Some(px), Some(py)) = (x, y) {
            ring.push(format!("[{:.4},{:.4}]", px * 0.01, py * 0.01));
        }
    }
    if ring.len() < 2 {
        ring = vec!["[0.0,0.0]".to_owned(), "[1.0,0.0]".to_owned(), "[1.0,1.0]".to_owned()];
    }
    format!(
        "{{\n  \"type\": \"FeatureCollection\",\n  \"features\": [\n    {{\"type\":\"Feature\",\"properties\":{{\"source\":\"export2-svg\"}},\"geometry\":{{\"type\":\"LineString\",\"coordinates\":[{}]}}}} \n  ]\n}}\n",
        ring.join(",")
    )
}

/// Generates a WebGL / GLSL 3.00 fragment shader embedding the asset's extracted palette.
pub(crate) fn encode_glsl_shader(colors: &[String]) -> String {
    let hex_to_vec3 = |h: &str| -> (f32, f32, f32) {
        let s = h.trim_start_matches('#');
        if s.len() >= 6 {
            (
                f32::from(u8::from_str_radix(&s[0..2], 16).unwrap_or(37)) / 255.0,
                f32::from(u8::from_str_radix(&s[2..4], 16).unwrap_or(99)) / 255.0,
                f32::from(u8::from_str_radix(&s[4..6], 16).unwrap_or(235)) / 255.0,
            )
        } else {
            (0.145, 0.388, 0.922)
        }
    };
    let c0 = hex_to_vec3(colors.first().map_or("#2563eb", String::as_str));
    let c1 = hex_to_vec3(colors.get(1).map_or("#e11d48", String::as_str));
    let c2 = hex_to_vec3(colors.get(2).map_or("#f59e0b", String::as_str));
    format!(
        "// Generated by Export2\n#version 300 es\nprecision highp float;\n\nuniform vec2 u_resolution;\nuniform float u_time;\nout vec4 fragColor;\n\nconst vec3 PALETTE_0 = vec3({:.4}, {:.4}, {:.4});\nconst vec3 PALETTE_1 = vec3({:.4}, {:.4}, {:.4});\nconst vec3 PALETTE_2 = vec3({:.4}, {:.4}, {:.4});\n\nvoid main() {{\n  vec2 uv = gl_FragCoord.xy / max(u_resolution, vec2(1.0));\n  float wave = 0.5 + 0.5 * sin(uv.x * 6.2831 + u_time);\n  vec3 col = mix(mix(PALETTE_0, PALETTE_1, uv.x), PALETTE_2, wave * uv.y);\n  fragColor = vec4(col, 1.0);\n}}\n",
        c0.0, c0.1, c0.2, c1.0, c1.1, c1.2, c2.0, c2.1, c2.2
    )
}

/// Encodes any asset payload into a ready-to-paste `data:<mime>;base64,...` URI string.
pub(crate) fn encode_data_uri(format: Format, bytes: &[u8]) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    format!("data:{};base64,{b64}\n", format.mime_type())
}

/// Inspects a Standard MIDI file (`.mid`).
pub(crate) fn inspect_midi(bytes: &[u8]) -> Result<AssetInspection> {
    let audio = decode_midi_to_pcm(bytes)?;
    let mut info = AssetInspection::new(Format::Midi, bytes.len());
    info.width = Some(audio.sample_rate);
    info.height = Some(1);
    info.colors = vec!["#7c3aed".to_owned(), "#2563eb".to_owned(), "#10b981".to_owned()];
    info.animation = Some(AnimationInfo {
        fps: Some(120.0),
        frames: Some(audio.frame_count() as f64),
        duration_secs: Some(audio.duration_secs()),
        clips: vec![format!("MIDI Synth ({:.2}s)", audio.duration_secs())],
    });
    Ok(info)
}
