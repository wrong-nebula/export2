//! Pure-Rust VFX & scientific rasters (`EXR`, `PCX`, `FITS`), terminal art (`ASCII`, `ANSI`),
//! self-contained `HTML` cards, and zero-JS `SMIL` animated SVG exporters.

use std::fmt::Write as _;

use base64::Engine as _;
use image::{Rgba as ImgRgba, RgbaImage};

use crate::engines::raster;
use crate::error::{Error, Result};
use crate::format::Format;

/// Decodes `EXR` (uncompressed FLOAT RGBA scanlines), `PCX` (24-bit RLE), or `FITS` (16-bit scientific) into `RgbaImage`.
pub(crate) fn decode_vfx_raster(format: Format, bytes: &[u8]) -> Result<RgbaImage> {
    match format {
        Format::Exr => decode_exr(bytes),
        Format::Pcx => decode_pcx(bytes),
        Format::Fits => decode_fits(bytes),
        other => Err(Error::codec(
            other.extension(),
            format!("unsupported VFX raster decode format {other}"),
        )),
    }
}

/// Encodes `RgbaImage` into `EXR`, `PCX`, `FITS`, `ASCII`, `ANSI`, `HTML`, or `SMIL`.
pub(crate) fn encode_vfx_raster(img: &RgbaImage, target: Format) -> Result<Vec<u8>> {
    match target {
        Format::Exr => Ok(encode_exr(img)),
        Format::Pcx => Ok(encode_pcx(img)),
        Format::Fits => Ok(encode_fits(img)),
        Format::Ascii => Ok(encode_ascii_art(img, 72).into_bytes()),
        Format::Ansi => Ok(encode_ansi_art(img, 60).into_bytes()),
        Format::Html => encode_html_card(img),
        Format::Smil => encode_smil_from_raster(img),
        other => Err(Error::codec(
            other.extension(),
            format!("unsupported VFX raster encode format {other}"),
        )),
    }
}

// ---------------------------------------------------------------------------
// 1. OpenEXR 2.0 (Uncompressed FLOAT RGBA scanlines, zero dependencies)
// ---------------------------------------------------------------------------

pub(crate) fn encode_exr(img: &RgbaImage) -> Vec<u8> {
    let (width, height) = img.dimensions();
    let mut header = Vec::new();
    // Magic (0x01312f76 LE) + version 2
    header.extend_from_slice(&[0x76, 0x2F, 0x31, 0x01, 0x02, 0x00, 0x00, 0x00]);

    // channels attribute (A, B, G, R sorted alphabetically as required by OpenEXR spec)
    let mut chlist = Vec::new();
    for ch_name in ["A", "B", "G", "R"] {
        chlist.extend_from_slice(ch_name.as_bytes());
        chlist.push(0);
        chlist.extend_from_slice(&2i32.to_le_bytes()); // FLOAT (32-bit IEEE)
        chlist.push(0); // pLinear
        chlist.extend_from_slice(&[0, 0, 0]); // reserved
        chlist.extend_from_slice(&1i32.to_le_bytes()); // xSampling
        chlist.extend_from_slice(&1i32.to_le_bytes()); // ySampling
    }
    chlist.push(0); // end of chlist
    write_exr_attr(&mut header, "channels", "chlist", &chlist);

    write_exr_attr(&mut header, "compression", "compression", &[0]); // NO_COMPRESSION
    let mut box2i = Vec::with_capacity(16);
    box2i.extend_from_slice(&0i32.to_le_bytes());
    box2i.extend_from_slice(&0i32.to_le_bytes());
    box2i.extend_from_slice(&((width.saturating_sub(1)) as i32).to_le_bytes());
    box2i.extend_from_slice(&((height.saturating_sub(1)) as i32).to_le_bytes());
    write_exr_attr(&mut header, "dataWindow", "box2i", &box2i);
    write_exr_attr(&mut header, "displayWindow", "box2i", &box2i);
    write_exr_attr(&mut header, "lineOrder", "lineOrder", &[0]); // INCREASING_Y
    write_exr_attr(&mut header, "pixelAspectRatio", "float", &1.0f32.to_le_bytes());
    write_exr_attr(&mut header, "screenWindowCenter", "v2f", &[0u8; 8]);
    write_exr_attr(&mut header, "screenWindowWidth", "float", &1.0f32.to_le_bytes());
    header.push(0); // end of header

    let line_payload = (width as usize) * 4 * 4; // 4 channels * 4 bytes/float
    let line_record_size = 8 + line_payload;
    let table_offset = header.len() + (height as usize) * 8;
    let mut out = Vec::with_capacity(table_offset + (height as usize) * line_record_size);
    out.extend_from_slice(&header);

    for y in 0..height as usize {
        let off = (table_offset + y * line_record_size) as u64;
        out.extend_from_slice(&off.to_le_bytes());
    }

    for y in 0..height {
        out.extend_from_slice(&(y as i32).to_le_bytes());
        out.extend_from_slice(&(line_payload as i32).to_le_bytes());
        // Channel order: A, B, G, R
        for chan_idx in [3usize, 2, 1, 0] {
            for x in 0..width {
                let raw = img.get_pixel(x, y).0[chan_idx];
                let val = if chan_idx == 3 {
                    f32::from(raw) / 255.0
                } else {
                    srgb_to_linear(raw)
                };
                out.extend_from_slice(&val.to_le_bytes());
            }
        }
    }
    out
}

#[expect(
    clippy::too_many_lines,
    reason = "parses OpenEXR header attributes, channel table, and scanlines in one pass"
)]
pub(crate) fn decode_exr(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 32 || !bytes.starts_with(&[0x76, 0x2F, 0x31, 0x01]) {
        return Err(Error::codec("exr", "invalid OpenEXR magic header"));
    }
    let mut pos = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut channels: Vec<(String, i32)> = Vec::new();
    let mut compression = 0u8;

    while pos < bytes.len() && bytes[pos] != 0 {
        let (name, next) = read_cstr(bytes, pos)?;
        let (ty, next) = read_cstr(bytes, next)?;
        if next + 4 > bytes.len() {
            return Err(Error::codec("exr", "truncated EXR attribute size"));
        }
        let sz = u32::from_le_bytes([bytes[next], bytes[next + 1], bytes[next + 2], bytes[next + 3]])
            as usize;
        let val_start = next + 4;
        let val_end = val_start.saturating_add(sz).min(bytes.len());
        let val = &bytes[val_start..val_end];
        if name == "dataWindow" && ty == "box2i" && val.len() >= 16 {
            let x0 = i32::from_le_bytes([val[0], val[1], val[2], val[3]]);
            let y0 = i32::from_le_bytes([val[4], val[5], val[6], val[7]]);
            let x1 = i32::from_le_bytes([val[8], val[9], val[10], val[11]]);
            let y1 = i32::from_le_bytes([val[12], val[13], val[14], val[15]]);
            let dw = i64::from(x1) - i64::from(x0) + 1;
            let dh = i64::from(y1) - i64::from(y0) + 1;
            width = u32::try_from(dw).unwrap_or(0);
            height = u32::try_from(dh).unwrap_or(0);
        } else if name == "compression" && !val.is_empty() {
            compression = val[0];
        } else if name == "channels" {
            let mut cp = 0usize;
            while cp < val.len() && val[cp] != 0 {
                let (cname, after) = read_cstr(val, cp)?;
                if after + 16 > val.len() {
                    break;
                }
                let ptype = i32::from_le_bytes([val[after], val[after + 1], val[after + 2], val[after + 3]]);
                channels.push((cname, ptype));
                cp = after + 16;
            }
        }
        pos = val_end;
    }
    if compression != 0 || width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err(Error::codec(
            "exr",
            format!("only uncompressed OpenEXR scanlines supported (got comp={compression}, {width}x{height})"),
        ));
    }
    let table_start = pos + 1;
    let mut rows: Vec<[Vec<f32>; 4]> = Vec::with_capacity(height as usize);
    let mut has_hdr = false;
    for row in 0..height as usize {
        let Some(entry_pos) = row.checked_mul(8).and_then(|o| table_start.checked_add(o)) else {
            break;
        };
        if entry_pos.checked_add(8).is_none_or(|end| end > bytes.len()) {
            break;
        }
        let raw_line_off = u64::from_le_bytes([
            bytes[entry_pos],
            bytes[entry_pos + 1],
            bytes[entry_pos + 2],
            bytes[entry_pos + 3],
            bytes[entry_pos + 4],
            bytes[entry_pos + 5],
            bytes[entry_pos + 6],
            bytes[entry_pos + 7],
        ]);
        let Ok(line_off) = usize::try_from(raw_line_off) else {
            break;
        };
        let Some(mut cursor) = line_off.checked_add(8) else {
            break;
        };
        if cursor > bytes.len() {
            break;
        }
        let mut r_row = vec![0.0f32; width as usize];
        let mut g_row = vec![0.0f32; width as usize];
        let mut b_row = vec![0.0f32; width as usize];
        let mut a_row = vec![1.0f32; width as usize];

        for (cname, ptype) in &channels {
            let bpp = if *ptype == 1 { 2usize } else { 4usize };
            for x in 0..width as usize {
                if cursor.checked_add(bpp).is_none_or(|end| end > bytes.len()) {
                    break;
                }
                let f = if *ptype == 1 {
                    f16_to_f32(u16::from_le_bytes([bytes[cursor], bytes[cursor + 1]]))
                } else {
                    f32::from_le_bytes([
                        bytes[cursor],
                        bytes[cursor + 1],
                        bytes[cursor + 2],
                        bytes[cursor + 3],
                    ])
                };
                cursor += bpp;
                let safe_f = if f.is_finite() { f } else { 0.0 };
                match cname.as_str() {
                    "R" => {
                        if safe_f > 1.0 {
                            has_hdr = true;
                        }
                        r_row[x] = safe_f;
                    }
                    "G" => {
                        if safe_f > 1.0 {
                            has_hdr = true;
                        }
                        g_row[x] = safe_f;
                    }
                    "B" => {
                        if safe_f > 1.0 {
                            has_hdr = true;
                        }
                        b_row[x] = safe_f;
                    }
                    "A" => a_row[x] = safe_f,
                    _ => {}
                }
            }
        }
        rows.push([r_row, g_row, b_row, a_row]);
    }
    let mut img = RgbaImage::new(width, height);
    for (row, [r_row, g_row, b_row, a_row]) in rows.into_iter().enumerate() {
        for x in 0..width as usize {
            let map_ch = |v: f32| {
                if has_hdr {
                    linear_to_srgb(aces_tonemap(v))
                } else {
                    linear_to_srgb(v)
                }
            };
            img.put_pixel(
                x as u32,
                row as u32,
                ImgRgba([
                    map_ch(r_row[x]),
                    map_ch(g_row[x]),
                    map_ch(b_row[x]),
                    (a_row[x].clamp(0.0, 1.0) * 255.0).round() as u8,
                ]),
            );
        }
    }
    Ok(img)
}

fn write_exr_attr(out: &mut Vec<u8>, name: &str, ty: &str, data: &[u8]) {
    out.extend_from_slice(name.as_bytes());
    out.push(0);
    out.extend_from_slice(ty.as_bytes());
    out.push(0);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
}

fn read_cstr(bytes: &[u8], start: usize) -> Result<(String, usize)> {
    let rel = bytes[start..]
        .iter()
        .position(|&b| b == 0)
        .ok_or_else(|| Error::codec("exr", "unterminated EXR C string"))?;
    let s = String::from_utf8_lossy(&bytes[start..start + rel]).into_owned();
    Ok((s, start + rel + 1))
}

fn f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from((bits >> 15) & 1);
    let exp = i32::from((bits >> 10) & 0x1F);
    let mant = u32::from(bits & 0x3FF);
    if exp == 0 {
        let v = (mant as f32) * 2.0f32.powi(-24);
        if sign == 1 { -v } else { v }
    } else if exp == 31 {
        0.0
    } else {
        let f_bits = (sign << 31) | (((exp + 112) as u32) << 23) | (mant << 13);
        f32::from_bits(f_bits)
    }
}

// ---------------------------------------------------------------------------
// 2. ZSoft PCX (24-bit planar RGB RLE)
// ---------------------------------------------------------------------------

pub(crate) fn encode_pcx(img: &RgbaImage) -> Vec<u8> {
    let (width, height) = img.dimensions();
    let bytes_per_line = (width as usize).next_multiple_of(2) as u16;
    let mut out = vec![0u8; 128];
    out[0] = 0x0A; // ZSoft manufacturer
    out[1] = 5; // PCX version 5 (24-bit RGB)
    out[2] = 1; // RLE encoding
    out[3] = 8; // bits per plane
    out[8..10].copy_from_slice(&((width.saturating_sub(1)) as u16).to_le_bytes());
    out[10..12].copy_from_slice(&((height.saturating_sub(1)) as u16).to_le_bytes());
    out[65] = 3; // 3 color planes (R, G, B)
    out[66..68].copy_from_slice(&bytes_per_line.to_le_bytes());
    out[68..70].copy_from_slice(&1u16.to_le_bytes());

    let mut line = vec![0u8; usize::from(bytes_per_line)];
    for y in 0..height {
        for plane in 0..3 {
            line.fill(0);
            for (x, slot) in line.iter_mut().enumerate().take(width as usize) {
                *slot = img.get_pixel(x as u32, y).0[plane];
            }
            let mut idx = 0usize;
            while idx < line.len() {
                let val = line[idx];
                let mut run = 1u8;
                while idx + usize::from(run) < line.len() && line[idx + usize::from(run)] == val && run < 63 {
                    run += 1;
                }
                if run > 1 || val >= 0xC0 {
                    out.push(0xC0 | run);
                    out.push(val);
                } else {
                    out.push(val);
                }
                idx += usize::from(run);
            }
        }
    }
    out
}

pub(crate) fn decode_pcx(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 128 || bytes[0] != 0x0A || bytes[65] != 3 {
        return Err(Error::codec("pcx", "expected 24-bit 3-plane PCX image"));
    }
    let x0 = u16::from_le_bytes([bytes[4], bytes[5]]);
    let y0 = u16::from_le_bytes([bytes[6], bytes[7]]);
    let x1 = u16::from_le_bytes([bytes[8], bytes[9]]);
    let y1 = u16::from_le_bytes([bytes[10], bytes[11]]);
    if x1 < x0 || y1 < y0 {
        return Err(Error::codec("pcx", "invalid PCX bounding box"));
    }
    let width = u32::from(x1 - x0) + 1;
    let height = u32::from(y1 - y0) + 1;
    let stride = usize::from(u16::from_le_bytes([bytes[66], bytes[67]]));
    if width == 0 || height == 0 || width > 16_384 || height > 16_384 || stride == 0 || stride > 32_768 {
        return Err(Error::codec("pcx", "invalid PCX header geometry"));
    }

    let mut img = RgbaImage::new(width, height);
    let mut pos = 128usize;
    let total_scan = stride * 3;
    let mut scan = vec![0u8; total_scan];

    for y in 0..height {
        scan.fill(0);
        let mut cursor = 0usize;
        while cursor < total_scan && pos < bytes.len() {
            let byte = bytes[pos];
            pos += 1;
            if byte >= 0xC0 {
                let count = usize::from(byte & 0x3F);
                let val = bytes.get(pos).copied().unwrap_or(0);
                pos = (pos + 1).min(bytes.len());
                for _ in 0..count {
                    if cursor < total_scan {
                        scan[cursor] = val;
                        cursor += 1;
                    }
                }
            } else {
                scan[cursor] = byte;
                cursor += 1;
            }
        }
        for x in 0..width as usize {
            let r = scan.get(x).copied().unwrap_or(0);
            let g = scan.get(stride + x).copied().unwrap_or(0);
            let b = scan.get(stride * 2 + x).copied().unwrap_or(0);
            img.put_pixel(x as u32, y, ImgRgba([r, g, b, 255]));
        }
    }
    Ok(img)
}

// ---------------------------------------------------------------------------
// 3. NASA FITS (2880-byte FITS header + 16-bit big-endian scientific image)
// ---------------------------------------------------------------------------

pub(crate) fn encode_fits(img: &RgbaImage) -> Vec<u8> {
    let (width, height) = img.dimensions();
    let mut hdr = Vec::with_capacity(2880);
    for card in [
        format!("{:<80}", "SIMPLE  =                    T / Export2 Pure-Rust FITS"),
        format!("{:<80}", "BITPIX  =                   16 / 16-bit signed integer"),
        format!("{:<80}", "NAXIS   =                    2 / 2D scientific raster"),
        format!("{:<80}", format!("NAXIS1  = {:>20}", width)),
        format!("{:<80}", format!("NAXIS2  = {:>20}", height)),
        format!("{:<80}", "BZERO   =                32768"),
        format!("{:<80}", "BSCALE  =                    1"),
        format!("{:<80}", "END"),
    ] {
        hdr.extend_from_slice(&card.as_bytes()[..80]);
    }
    hdr.resize(2880, b' ');

    let pixel_bytes = (width as usize) * (height as usize) * 2;
    let padded_data = pixel_bytes.div_ceil(2880) * 2880;
    let mut out = Vec::with_capacity(2880 + padded_data);
    out.extend_from_slice(&hdr);
    for y in 0..height {
        for x in 0..width {
            let ImgRgba([r, g, b, _]) = *img.get_pixel(x, y);
            let luma = (0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)) / 255.0;
            let u16_val = (luma * 65_535.0).round().clamp(0.0, 65_535.0) as u16;
            let stored = (i32::from(u16_val) - 32_768) as i16;
            out.extend_from_slice(&stored.to_be_bytes());
        }
    }
    out.resize(2880 + padded_data, 0);
    out
}

pub(crate) fn decode_fits(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 2880 || !bytes.starts_with(b"SIMPLE  =") {
        return Err(Error::codec("fits", "invalid FITS header"));
    }
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bitpix = 16i32;
    let mut bzero = 0.0f64;
    let mut data_start = 2880usize;

    let mut card_pos = 0usize;
    while card_pos + 80 <= bytes.len() {
        let card = std::str::from_utf8(&bytes[card_pos..card_pos + 80]).unwrap_or("");
        if card.starts_with("END     ") || card.trim() == "END" {
            data_start = ((card_pos + 80).div_ceil(2880)) * 2880;
            break;
        }
        if let Some(val) = card.split('=').nth(1) {
            let num_str = val.split('/').next().unwrap_or("").trim();
            if card.starts_with("NAXIS1") {
                width = num_str.parse::<u32>().unwrap_or(0);
            } else if card.starts_with("NAXIS2") {
                height = num_str.parse::<u32>().unwrap_or(0);
            } else if card.starts_with("BITPIX") {
                bitpix = num_str.parse::<i32>().unwrap_or(16);
            } else if card.starts_with("BZERO") {
                bzero = num_str.parse::<f64>().unwrap_or(0.0);
            }
        }
        card_pos += 80;
    }

    if width == 0 || height == 0 || width > 4096 || height > 4096 || data_start >= bytes.len() {
        return Err(Error::codec("fits", format!("invalid FITS image geometry {width}x{height}")));
    }

    let count = (width as usize) * (height as usize);
    let data = &bytes[data_start..];
    let mut vals = Vec::with_capacity(count);
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;

    for i in 0..count {
        let v = match bitpix {
            8 => f64::from(data.get(i).copied().unwrap_or(0)) + bzero,
            16 => {
                let off = i * 2;
                if off + 2 <= data.len() {
                    f64::from(i16::from_be_bytes([data[off], data[off + 1]])) + bzero
                } else {
                    0.0
                }
            }
            -32 => {
                let off = i * 4;
                if off + 4 <= data.len() {
                    f64::from(f32::from_be_bytes([
                        data[off],
                        data[off + 1],
                        data[off + 2],
                        data[off + 3],
                    ]))
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        let safe_v = if v.is_finite() { v } else { 0.0 };
        min_v = min_v.min(safe_v);
        max_v = max_v.max(safe_v);
        vals.push(safe_v);
    }

    let span = (max_v - min_v).max(1e-6);
    let mut img = RgbaImage::new(width, height);
    for (idx, &v) in vals.iter().enumerate() {
        let t = ((v - min_v) / span).clamp(0.0, 1.0) as f32;
        // Scientific astro false-color stretch (deep indigo -> cyan -> warm starlight)
        let r = (255.0 * t.powf(0.85)) as u8;
        let g = (255.0 * t.powf(1.05)) as u8;
        let b = (255.0 * (0.14 + 0.86 * t.powf(0.65)).min(1.0)) as u8;
        img.put_pixel((idx as u32) % width, (idx as u32) / width, ImgRgba([r, g, b, 255]));
    }
    Ok(img)
}

// ---------------------------------------------------------------------------
// 4. Terminal Art (ASCII & 24-bit TrueColor ANSI), Self-Contained HTML, & SMIL SVG
// ---------------------------------------------------------------------------

pub(crate) fn encode_ascii_art(img: &RgbaImage, cols: u32) -> String {
    const RAMP: &[u8] = b" .:-=+*#%@";
    let (src_w, src_h) = img.dimensions();
    let target_w = cols.clamp(16, 120);
    let target_h = ((src_h as f32 / src_w.max(1) as f32) * target_w as f32 * 0.5)
        .round()
        .max(8.0) as u32;
    let small = image::imageops::resize(img, target_w, target_h, image::imageops::FilterType::Triangle);
    let mut out = String::with_capacity((target_w as usize + 1) * target_h as usize);
    for y in 0..target_h {
        for x in 0..target_w {
            let ImgRgba([r, g, b, a]) = *small.get_pixel(x, y);
            let lum = (0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)) / 255.0
                * (f32::from(a) / 255.0);
            let idx = ((lum * (RAMP.len() - 1) as f32).round() as usize).min(RAMP.len() - 1);
            out.push(char::from(RAMP[idx]));
        }
        out.push('\n');
    }
    out
}

pub(crate) fn encode_ansi_art(img: &RgbaImage, cols: u32) -> String {
    let (w, h) = img.dimensions();
    let target_w = cols.clamp(16, 96);
    let target_h = (((h as f32 / w.max(1) as f32) * target_w as f32).round().max(8.0) as u32) & !1;
    let small = image::imageops::resize(img, target_w, target_h.max(2), image::imageops::FilterType::Triangle);
    let mut out = String::new();
    let mut y = 0;
    while y + 1 < small.height() {
        for x in 0..small.width() {
            let top = small.get_pixel(x, y).0;
            let bot = small.get_pixel(x, y + 1).0;
            let _ = write!(
                out,
                "\x1b[38;2;{};{};{};48;2;{};{};{}m\u{2580}",
                top[0], top[1], top[2], bot[0], bot[1], bot[2]
            );
        }
        out.push_str("\x1b[0m\n");
        y += 2;
    }
    out
}

pub(crate) fn encode_html_card(img: &RgbaImage) -> Result<Vec<u8>> {
    let png = raster::encode_rgba(img, Format::Png, None)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    let colors = raster::sample_dominant_colors(img, 6);
    let mut swatches = String::new();
    for hex in &colors {
        let _ = write!(
            swatches,
            "<span style=\"display:inline-flex;align-items:center;gap:6px;padding:4px 8px;border:1px solid #e4e2dc;border-radius:6px;font:500 11px ui-monospace,monospace\"><i style=\"width:10px;height:10px;border-radius:3px;background:{hex}\"></i>{hex}</span>"
        );
    }
    let html = format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><title>Export2 Asset Card</title></head>\n<body style=\"margin:0;min-height:100vh;display:grid;place-items:center;background:#f5f4f0;font-family:system-ui,sans-serif;color:#161614\">\n  <figure style=\"margin:24px;padding:20px;background:#fff;border:1px solid #e4e2dc;border-radius:14px;max-width:640px\">\n    <img src=\"data:image/png;base64,{b64}\" alt=\"Export2 Asset\" style=\"display:block;max-width:100%;border-radius:8px\"/>\n    <figcaption style=\"margin-top:12px;display:flex;flex-wrap:wrap;gap:6px;align-items:center\"><strong>{}x{} px</strong> {swatches}</figcaption>\n  </figure>\n</body>\n</html>\n",
        img.width(),
        img.height()
    );
    Ok(html.into_bytes())
}

pub(crate) fn encode_smil_from_raster(img: &RgbaImage) -> Result<Vec<u8>> {
    let png = raster::encode_rgba(img, Format::Png, None)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    let (w, h) = img.dimensions();
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n  <g>\n    <animateTransform attributeName=\"transform\" type=\"scale\" values=\"0.96;1.02;0.96\" dur=\"2.4s\" repeatCount=\"indefinite\" additive=\"sum\"/>\n    <image href=\"data:image/png;base64,{b64}\" width=\"{w}\" height=\"{h}\">\n      <animate attributeName=\"opacity\" values=\"0.88;1;0.88\" dur=\"2.4s\" repeatCount=\"indefinite\"/>\n    </image>\n  </g>\n</svg>\n"
    );
    Ok(svg.into_bytes())
}

pub(crate) fn wrap_svg_with_smil(svg: &str) -> String {
    let svg_start = svg.find("<svg").or_else(|| svg.find("<SVG")).unwrap_or(0);
    if let Some(rel_gt) = svg[svg_start..].find('>') {
        let insert_at = svg_start + rel_gt + 1;
        let mut out = svg.to_owned();
        let anim = "\n  <animate attributeName=\"opacity\" values=\"0.82;1;0.82\" dur=\"2.2s\" repeatCount=\"indefinite\"/>";
        out.insert_str(insert_at, anim);
        out
    } else {
        svg.to_owned()
    }
}

fn srgb_to_linear(v: u8) -> f32 {
    let s = f32::from(v) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(l: f32) -> u8 {
    let c = l.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

fn aces_tonemap(x: f32) -> f32 {
    let v = x.max(0.0);
    ((v * (2.51 * v + 0.03)) / (v * (2.43 * v + 0.59) + 0.14)).clamp(0.0, 1.0)
}
