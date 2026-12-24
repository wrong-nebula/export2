//! Pure-Rust extended raster, HDR, GPU texture, APNG, EPS codecs and creative PBR/shader ops.
//!
//! Zero external C dependencies; 100% compatible with both native and `wasm32-unknown-unknown`.

use std::borrow::Cow;
use std::fmt::Write as _;

use image::{ExtendedColorType, ImageBuffer, ImageEncoder as _, Rgba as ImgRgba, RgbaImage};
#[cfg(feature = "native")]
use rayon::prelude::*;

use crate::bundle::crc32_ieee;
use crate::error::{Error, Result};
use crate::format::Format;
use crate::recipe::{Anchor, ChannelPackMode, DitherMode, TonemapMode};

/// Decodes BMP, QOI, PPM/PAM, HDR (Radiance RGBE), DDS, KTX2, or APNG first frame into `RgbaImage`.
pub(crate) fn decode_extended_raster(format: Format, bytes: &[u8]) -> Result<RgbaImage> {
    match format {
        Format::Bmp => decode_bmp(bytes),
        Format::Qoi => decode_qoi(bytes),
        Format::Ppm => decode_ppm(bytes),
        Format::Hdr => decode_hdr(bytes),
        Format::Dds => decode_dds(bytes),
        Format::Ktx2 => decode_ktx2(bytes),
        Format::Apng => decode_apng_first_frame(bytes),
        other => Err(Error::codec(
            other.extension(),
            format!("cannot decode {other} with extended raster codec"),
        )),
    }
}

/// Encodes `RgbaImage` into BMP, QOI, PPM, HDR (Radiance RGBE), DDS, KTX2, EPS, or single-frame APNG.
pub(crate) fn encode_extended_raster(img: &RgbaImage, target: Format) -> Result<Vec<u8>> {
    match target {
        Format::Bmp => Ok(encode_bmp(img)),
        Format::Qoi => Ok(encode_qoi(img)),
        Format::Ppm => Ok(encode_ppm(img)),
        Format::Hdr => Ok(encode_hdr(img)),
        Format::Dds => Ok(encode_dds(img)),
        Format::Ktx2 => Ok(encode_ktx2(img)),
        Format::Eps => Ok(encode_eps(img)),
        Format::Apng => encode_apng_frames(std::slice::from_ref(img), 12),
        other => Err(Error::codec(
            other.extension(),
            format!("cannot encode {other} with extended raster codec"),
        )),
    }
}

// ---------------------------------------------------------------------------
// 1. BMP (24-bit & 32-bit uncompressed)
// ---------------------------------------------------------------------------

pub(crate) fn decode_bmp(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 54 || &bytes[0..2] != b"BM" {
        return Err(Error::codec("bmp", "invalid BMP header"));
    }
    let data_off = u32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]) as usize;
    let raw_w = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]);
    let raw_h = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]);
    let bpp = u16::from_le_bytes([bytes[28], bytes[29]]);
    let compression = u32::from_le_bytes([bytes[30], bytes[31], bytes[32], bytes[33]]);
    if raw_w <= 0 || raw_h == 0 || (bpp != 24 && bpp != 32) || (compression != 0 && compression != 3)
    {
        return Err(Error::codec(
            "bmp",
            format!("unsupported BMP layout ({raw_w}x{raw_h}, {bpp}bpp, comp {compression})"),
        ));
    }
    let width = raw_w as u32;
    let height = raw_h.unsigned_abs();
    if width > 16_384 || height > 16_384 || data_off >= bytes.len() {
        return Err(Error::codec(
            "bmp",
            format!("BMP dimensions or data offset out of range ({width}x{height})"),
        ));
    }
    let top_down = raw_h < 0;
    let bytes_per_px = usize::from(bpp / 8);
    let Some(row_stride) = (width as usize)
        .checked_mul(bytes_per_px)
        .and_then(|n| n.checked_next_multiple_of(4))
    else {
        return Err(Error::codec("bmp", "BMP row stride overflow"));
    };
    let mut img = RgbaImage::new(width, height);
    for y in 0..height {
        let src_row = if top_down { y } else { height - 1 - y } as usize;
        let Some(row_start) = src_row
            .checked_mul(row_stride)
            .and_then(|n| data_off.checked_add(n))
        else {
            break;
        };
        for x in 0..width {
            let Some(off) = (x as usize)
                .checked_mul(bytes_per_px)
                .and_then(|n| row_start.checked_add(n))
            else {
                break;
            };
            if off.checked_add(bytes_per_px).is_none_or(|end| end > bytes.len()) {
                break;
            }
            let blue = bytes[off];
            let green = bytes[off + 1];
            let red = bytes[off + 2];
            let alpha = if bytes_per_px == 4 { bytes[off + 3] } else { 255 };
            img.put_pixel(x, y, ImgRgba([red, green, blue, alpha]));
        }
    }
    Ok(img)
}

pub(crate) fn encode_bmp(img: &RgbaImage) -> Vec<u8> {
    let (width, height) = img.dimensions();
    let pixel_bytes = (width as usize) * (height as usize) * 4;
    let file_size = 54 + pixel_bytes;
    let mut out = Vec::with_capacity(file_size);
    // File header (14 bytes)
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(file_size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    // BITMAPINFOHEADER (40 bytes)
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bpp
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..height).rev() {
        for x in 0..width {
            let ImgRgba([red, green, blue, alpha]) = *img.get_pixel(x, y);
            out.extend_from_slice(&[blue, green, red, alpha]);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// 2. QOI (Quite OK Image Specification 1.0)
// ---------------------------------------------------------------------------

#[inline]
fn qoi_hash(p: [u8; 4]) -> usize {
    (usize::from(p[0]) * 3
        + usize::from(p[1]) * 5
        + usize::from(p[2]) * 7
        + usize::from(p[3]) * 11)
        & 63
}

pub(crate) fn decode_qoi(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 22 || &bytes[0..4] != b"qoif" {
        return Err(Error::codec("qoi", "invalid QOI header"));
    }
    let w = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let h = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    if w == 0 || h == 0 || w > 16_384 || h > 16_384 {
        return Err(Error::codec("qoi", format!("invalid QOI dimensions {w}x{h}")));
    }
    let total = (w as usize) * (h as usize);
    let mut pixels = Vec::with_capacity(total * 4);
    let mut index = [[0u8; 4]; 64];
    let mut px = [0u8, 0, 0, 255];
    let mut pos = 14usize;
    let end = bytes.len().saturating_sub(8);
    let mut run = 0u8;

    for _ in 0..total {
        if run > 0 {
            run -= 1;
        } else if pos < end {
            let b1 = bytes[pos];
            pos += 1;
            if b1 == 0xFE && pos + 3 <= bytes.len() {
                px[0] = bytes[pos];
                px[1] = bytes[pos + 1];
                px[2] = bytes[pos + 2];
                pos += 3;
            } else if b1 == 0xFF && pos + 4 <= bytes.len() {
                px = [bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]];
                pos += 4;
            } else {
                match b1 & 0xC0 {
                    0x00 => {
                        px = index[usize::from(b1 & 0x3F)];
                    }
                    0x40 => {
                        px[0] = px[0].wrapping_add(((b1 >> 4) & 0x03).wrapping_sub(2));
                        px[1] = px[1].wrapping_add(((b1 >> 2) & 0x03).wrapping_sub(2));
                        px[2] = px[2].wrapping_add((b1 & 0x03).wrapping_sub(2));
                    }
                    0x80 if pos < bytes.len() => {
                        let b2 = bytes[pos];
                        pos += 1;
                        let vg = (b1 & 0x3F).wrapping_sub(32);
                        px[0] = px[0].wrapping_add(vg.wrapping_sub(8).wrapping_add((b2 >> 4) & 0x0F));
                        px[1] = px[1].wrapping_add(vg);
                        px[2] = px[2].wrapping_add(vg.wrapping_sub(8).wrapping_add(b2 & 0x0F));
                    }
                    0xC0 => {
                        run = b1 & 0x3F;
                    }
                    _ => {}
                }
            }
            index[qoi_hash(px)] = px;
        }
        pixels.extend_from_slice(&px);
    }

    ImageBuffer::from_raw(w, h, pixels)
        .ok_or_else(|| Error::codec("qoi", "failed to construct QOI image buffer"))
}

pub(crate) fn encode_qoi(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let mut out = Vec::with_capacity((w as usize * h as usize * 2).max(64));
    out.extend_from_slice(b"qoif");
    out.extend_from_slice(&w.to_be_bytes());
    out.extend_from_slice(&h.to_be_bytes());
    out.push(4); // RGBA
    out.push(0); // sRGB with linear alpha

    let mut index = [[0u8; 4]; 64];
    let mut prev = [0u8, 0, 0, 255];
    let mut run = 0u8;
    let raw = img.as_raw();
    let total = raw.len() / 4;

    for (i, chunk) in raw.chunks_exact(4).enumerate() {
        let px = [chunk[0], chunk[1], chunk[2], chunk[3]];
        if px == prev {
            run += 1;
            if run == 62 || i + 1 == total {
                out.push(0xC0 | (run - 1));
                run = 0;
            }
            continue;
        }
        if run > 0 {
            out.push(0xC0 | (run - 1));
            run = 0;
        }
        let h_idx = qoi_hash(px);
        if index[h_idx] == px {
            out.push(h_idx as u8);
        } else {
            index[h_idx] = px;
            if px[3] == prev[3] {
                let vr = px[0].wrapping_sub(prev[0]) as i8;
                let vg = px[1].wrapping_sub(prev[1]) as i8;
                let vb = px[2].wrapping_sub(prev[2]) as i8;
                let vg_r = vr.wrapping_sub(vg);
                let vg_b = vb.wrapping_sub(vg);
                if (-2..=1).contains(&vr) && (-2..=1).contains(&vg) && (-2..=1).contains(&vb) {
                    out.push(
                        0x40 | (((vr + 2) as u8) << 4) | (((vg + 2) as u8) << 2) | ((vb + 2) as u8),
                    );
                } else if (-32..=31).contains(&vg)
                    && (-8..=7).contains(&vg_r)
                    && (-8..=7).contains(&vg_b)
                {
                    out.push(0x80 | ((vg + 32) as u8));
                    out.push((((vg_r + 8) as u8) << 4) | ((vg_b + 8) as u8));
                } else {
                    out.push(0xFE);
                    out.extend_from_slice(&px[0..3]);
                }
            } else {
                out.push(0xFF);
                out.extend_from_slice(&px);
            }
        }
        prev = px;
    }
    out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
    out
}

// ---------------------------------------------------------------------------
// 3. PPM (P6 binary RGB)
// ---------------------------------------------------------------------------

pub(crate) fn decode_ppm(bytes: &[u8]) -> Result<RgbaImage> {
    if !bytes.starts_with(b"P6") {
        return Err(Error::codec("ppm", "expected binary P6 PPM header"));
    }
    let mut pos = 2usize;
    let mut tokens = Vec::with_capacity(3);
    while tokens.len() < 3 && pos < bytes.len() {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos < bytes.len() && bytes[pos] == b'#' {
            while pos < bytes.len() && bytes[pos] != b'\n' {
                pos += 1;
            }
            continue;
        }
        let start = pos;
        while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if start < pos {
            let tok = std::str::from_utf8(&bytes[start..pos]).unwrap_or("0");
            tokens.push(tok.parse::<u32>().unwrap_or(0));
        }
    }
    if pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }
    if tokens.len() < 3
        || tokens[0] == 0
        || tokens[1] == 0
        || tokens[0] > 16_384
        || tokens[1] > 16_384
        || tokens[2] == 0
        || tokens[2] > 65_535
    {
        return Err(Error::codec("ppm", "invalid PPM dimensions"));
    }
    let (w, h) = (tokens[0], tokens[1]);
    let mut img = RgbaImage::new(w, h);
    let data = &bytes[pos..];
    for y in 0..h {
        for x in 0..w {
            let idx = (y as usize * w as usize + x as usize) * 3;
            if idx + 3 > data.len() {
                break;
            }
            img.put_pixel(x, y, ImgRgba([data[idx], data[idx + 1], data[idx + 2], 255]));
        }
    }
    Ok(img)
}

pub(crate) fn encode_ppm(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let header = format!("P6\n{w} {h}\n255\n");
    let mut out = Vec::with_capacity(header.len() + (w as usize * h as usize * 3));
    out.extend_from_slice(header.as_bytes());
    for ImgRgba([r, g, b, _]) in img.pixels() {
        out.extend_from_slice(&[*r, *g, *b]);
    }
    out
}

// ---------------------------------------------------------------------------
// 4. HDR (Radiance RGBE `#?RADIANCE` float decode/encode with ACES preview)
// ---------------------------------------------------------------------------

pub(crate) fn decode_hdr(bytes: &[u8]) -> Result<RgbaImage> {
    let (width, height, floats) = decode_hdr_rgb_f32(bytes)?;
    let mut img = RgbaImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let idx = (y as usize * width as usize + x as usize) * 3;
            let red = aces_filmic_channel(floats[idx]);
            let green = aces_filmic_channel(floats[idx + 1]);
            let blue = aces_filmic_channel(floats[idx + 2]);
            img.put_pixel(
                x,
                y,
                ImgRgba([to_srgb_u8(red), to_srgb_u8(green), to_srgb_u8(blue), 255]),
            );
        }
    }
    Ok(img)
}

fn decode_hdr_rgb_f32(bytes: &[u8]) -> Result<(u32, u32, Vec<f32>)> {
    // Locate blank line separating header from `-Y <h> +X <w>\n`
    let mut pos = 0usize;
    let mut found_blank = false;
    while pos + 1 < bytes.len() {
        if bytes[pos] == b'\n' && bytes[pos + 1] == b'\n' {
            pos += 2;
            found_blank = true;
            break;
        }
        if pos + 3 < bytes.len() && &bytes[pos..pos + 4] == b"\r\n\r\n" {
            pos += 4;
            found_blank = true;
            break;
        }
        pos += 1;
    }
    if !found_blank {
        return Err(Error::codec("hdr", "missing HDR header separator"));
    }
    let line_end = bytes[pos..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(bytes.len(), |i| pos + i);
    let res_line = std::str::from_utf8(&bytes[pos..line_end]).unwrap_or("");
    let parts: Vec<&str> = res_line.split_whitespace().collect();
    if parts.len() < 4 {
        return Err(Error::codec("hdr", "invalid HDR resolution string"));
    }
    let h = parts[1].parse::<u32>().unwrap_or(0);
    let w = parts[3].parse::<u32>().unwrap_or(0);
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return Err(Error::codec("hdr", format!("invalid HDR dimensions {w}x{h}")));
    }
    let mut cursor = (line_end + 1).min(bytes.len());
    let mut floats = vec![0.0f32; (w as usize) * (h as usize) * 3];

    for y in 0..h as usize {
        // Check adaptive RLE scanline (`0x02 0x02 hi lo`)
        let is_rle = cursor + 4 <= bytes.len()
            && bytes[cursor] == 2
            && bytes[cursor + 1] == 2
            && u32::from(u16::from_be_bytes([bytes[cursor + 2], bytes[cursor + 3]])) == w;
        if is_rle {
            cursor += 4;
            let mut scan = vec![[0u8; 4]; w as usize];
            #[allow(clippy::needless_range_loop)]
            for chan in 0..4 {
                let mut x = 0usize;
                while x < w as usize && cursor < bytes.len() {
                    let code = bytes[cursor];
                    cursor += 1;
                    if code > 128 {
                        let count = usize::from(code - 128);
                        if cursor >= bytes.len() {
                            break;
                        }
                        let val = bytes[cursor];
                        cursor += 1;
                        for _ in 0..count {
                            if x < w as usize {
                                scan[x][chan] = val;
                                x += 1;
                            }
                        }
                    } else {
                        let count = usize::from(code);
                        for _ in 0..count {
                            if x < w as usize && cursor < bytes.len() {
                                scan[x][chan] = bytes[cursor];
                                cursor += 1;
                                x += 1;
                            }
                        }
                    }
                }
            }
            for (x, rgbe) in scan.iter().enumerate() {
                let rgb = rgbe_to_f32(*rgbe);
                let o = (y * w as usize + x) * 3;
                floats[o..o + 3].copy_from_slice(&rgb);
            }
        } else {
            for x in 0..w as usize {
                if cursor + 4 > bytes.len() {
                    break;
                }
                let rgb = rgbe_to_f32([
                    bytes[cursor],
                    bytes[cursor + 1],
                    bytes[cursor + 2],
                    bytes[cursor + 3],
                ]);
                cursor += 4;
                let o = (y * w as usize + x) * 3;
                floats[o..o + 3].copy_from_slice(&rgb);
            }
        }
    }
    Ok((w, h, floats))
}

pub(crate) fn encode_hdr(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let header = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {h} +X {w}\n");
    let mut out = Vec::with_capacity(header.len() + (w as usize * h as usize * 4));
    out.extend_from_slice(header.as_bytes());
    for ImgRgba([r, g, b, _]) in img.pixels() {
        // Convert sRGB to linear light before RGBE encoding
        let lr = srgb_u8_to_linear(*r);
        let lg = srgb_u8_to_linear(*g);
        let lb = srgb_u8_to_linear(*b);
        out.extend_from_slice(&f32_to_rgbe(lr, lg, lb));
    }
    out
}

fn rgbe_to_f32(rgbe: [u8; 4]) -> [f32; 3] {
    if rgbe[3] == 0 {
        return [0.0, 0.0, 0.0];
    }
    let exp = i32::from(rgbe[3]) - 128 - 8;
    let scale = 2.0f32.powi(exp);
    [
        (f32::from(rgbe[0]) + 0.5) * scale,
        (f32::from(rgbe[1]) + 0.5) * scale,
        (f32::from(rgbe[2]) + 0.5) * scale,
    ]
}

fn f32_to_rgbe(r: f32, g: f32, b: f32) -> [u8; 4] {
    let v = r.max(g).max(b);
    if v < 1e-32 {
        return [0, 0, 0, 0];
    }
    let exp = v.log2().floor() as i32 + 1;
    let mantissa_scale = 256.0 / 2.0f32.powi(exp);
    [
        (r * mantissa_scale).clamp(0.0, 255.0) as u8,
        (g * mantissa_scale).clamp(0.0, 255.0) as u8,
        (b * mantissa_scale).clamp(0.0, 255.0) as u8,
        (exp + 128).clamp(0, 255) as u8,
    ]
}

// ---------------------------------------------------------------------------
// 5. DDS (DirectDraw Surface uncompressed RGBA8 + mipmaps)
// ---------------------------------------------------------------------------

pub(crate) fn decode_dds(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 128 || &bytes[0..4] != b"DDS " {
        return Err(Error::codec("dds", "invalid DDS header"));
    }
    let h = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    let w = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let payload = &bytes[128..];
    let Some(needed) = (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4)) else {
        return Err(Error::codec("dds", "DDS image dimensions overflow"));
    };
    if w == 0 || h == 0 || w > 16_384 || h > 16_384 || payload.len() < needed {
        return Err(Error::codec("dds", "DDS must be uncompressed 32-bit RGBA8"));
    }
    ImageBuffer::from_raw(w, h, payload[..needed].to_vec())
        .ok_or_else(|| Error::codec("dds", "failed to construct DDS RGBA buffer"))
}

pub(crate) fn encode_dds(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let pitch = w * 4;
    let mut out = Vec::with_capacity(128 + (w as usize * h as usize * 4));
    out.extend_from_slice(b"DDS ");
    // DDS_HEADER (124 bytes)
    out.extend_from_slice(&124u32.to_le_bytes()); // dwSize
    out.extend_from_slice(&0x0000_100Fu32.to_le_bytes()); // CAPS | HEIGHT | WIDTH | PIXELFORMAT | PITCH
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&pitch.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // depth
    out.extend_from_slice(&1u32.to_le_bytes()); // mipMapCount
    out.resize(out.len() + 44, 0); // dwReserved1[11]
    // DDS_PIXELFORMAT (32 bytes)
    out.extend_from_slice(&32u32.to_le_bytes());
    out.extend_from_slice(&0x41u32.to_le_bytes()); // DDPF_RGB | DDPF_ALPHAPIXELS
    out.extend_from_slice(&0u32.to_le_bytes()); // fourCC
    out.extend_from_slice(&32u32.to_le_bytes()); // RGBBitCount
    out.extend_from_slice(&0x0000_00FFu32.to_le_bytes()); // R mask
    out.extend_from_slice(&0x0000_FF00u32.to_le_bytes()); // G mask
    out.extend_from_slice(&0x00FF_0000u32.to_le_bytes()); // B mask
    out.extend_from_slice(&0xFF00_0000u32.to_le_bytes()); // A mask
    // dwCaps..dwReserved2 (20 bytes)
    out.extend_from_slice(&0x0000_1000u32.to_le_bytes()); // DDSCAPS_TEXTURE
    out.resize(128, 0);
    out.extend_from_slice(img.as_raw());
    out
}

// ---------------------------------------------------------------------------
// 6. KTX2 (Khronos Texture 2.0 container, VK_FORMAT_R8G8B8A8_UNORM = 37)
// ---------------------------------------------------------------------------

const KTX2_MAGIC: [u8; 12] = [
    0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
];

pub(crate) fn decode_ktx2(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 104 || !bytes.starts_with(&KTX2_MAGIC) {
        return Err(Error::codec("ktx2", "invalid KTX2 header"));
    }
    let w = u32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    let h = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
    let level_off = u64::from_le_bytes([
        bytes[80], bytes[81], bytes[82], bytes[83], bytes[84], bytes[85], bytes[86], bytes[87],
    ]) as usize;
    let level_len = u64::from_le_bytes([
        bytes[88], bytes[89], bytes[90], bytes[91], bytes[92], bytes[93], bytes[94], bytes[95],
    ]) as usize;
    let needed = (w as usize).saturating_mul(h as usize).saturating_mul(4);
    let Some(end) = level_off.checked_add(needed) else {
        return Err(Error::codec("ktx2", "KTX2 level 0 offset overflow"));
    };
    if w == 0 || h == 0 || w > 16_384 || h > 16_384 || end > bytes.len() || level_len < needed {
        return Err(Error::codec("ktx2", "KTX2 level 0 payload is not uncompressed RGBA8"));
    }
    ImageBuffer::from_raw(w, h, bytes[level_off..end].to_vec())
        .ok_or_else(|| Error::codec("ktx2", "failed to decode KTX2 RGBA8 buffer"))
}

pub(crate) fn encode_ktx2(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let raw = img.as_raw();
    let level_off = 104u64; // 80-byte header + 24-byte level index entry
    let level_len = raw.len() as u64;
    let mut out = Vec::with_capacity(104 + raw.len());
    out.extend_from_slice(&KTX2_MAGIC);
    out.extend_from_slice(&37u32.to_le_bytes()); // VK_FORMAT_R8G8B8A8_UNORM
    out.extend_from_slice(&1u32.to_le_bytes()); // typeSize
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // pixelDepth
    out.extend_from_slice(&0u32.to_le_bytes()); // layerCount
    out.extend_from_slice(&1u32.to_le_bytes()); // faceCount
    out.extend_from_slice(&1u32.to_le_bytes()); // levelCount
    out.extend_from_slice(&0u32.to_le_bytes()); // supercompressionScheme = None
    // DFD, KVD, SGD offsets/lengths (32 bytes = 80 total header bytes)
    out.resize(80, 0);
    // Level 0 index entry (24 bytes)
    out.extend_from_slice(&level_off.to_le_bytes());
    out.extend_from_slice(&level_len.to_le_bytes());
    out.extend_from_slice(&level_len.to_le_bytes());
    out.extend_from_slice(raw);
    out
}

// ---------------------------------------------------------------------------
// 7. EPS (Encapsulated PostScript Level 2)
// ---------------------------------------------------------------------------

pub(crate) fn encode_eps(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let mut out = String::with_capacity((w as usize * h as usize * 6) + 512);
    let _ = writeln!(out, "%!PS-Adobe-3.0 EPSF-3.0");
    let _ = writeln!(out, "%%Creator: Export2 Pure-Rust Engine");
    let _ = writeln!(out, "%%BoundingBox: 0 0 {w} {h}");
    let _ = writeln!(out, "%%Pages: 1");
    let _ = writeln!(out, "%%EndComments");
    let _ = writeln!(out, "gsave");
    let _ = writeln!(out, "{w} {h} scale");
    let _ = writeln!(out, "/picstr {} string def", w * 3);
    let _ = writeln!(out, "{w} {h} 8 [{w} 0 0 -{h} 0 {h}]");
    let _ = writeln!(out, "{{ currentfile picstr readhexstring pop }} false 3 colorimage");
    let mut col = 0usize;
    for ImgRgba([r, g, b, a]) in img.pixels() {
        // Composite over white for print EPS
        let alpha = f32::from(*a) / 255.0;
        let rr = (f32::from(*r) * alpha + 255.0 * (1.0 - alpha)).round() as u8;
        let gg = (f32::from(*g) * alpha + 255.0 * (1.0 - alpha)).round() as u8;
        let bb = (f32::from(*b) * alpha + 255.0 * (1.0 - alpha)).round() as u8;
        let _ = write!(out, "{rr:02x}{gg:02x}{bb:02x}");
        col += 6;
        if col >= 72 {
            out.push('\n');
            col = 0;
        }
    }
    if col > 0 {
        out.push('\n');
    }
    let _ = writeln!(out, "grestore");
    let _ = writeln!(out, "%%EOF");
    out.into_bytes()
}

// ---------------------------------------------------------------------------
// 8. APNG (Animated PNG with acTL / fcTL / fdAT chunks)
// ---------------------------------------------------------------------------

pub(crate) fn decode_apng_first_frame(bytes: &[u8]) -> Result<RgbaImage> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map_err(|e| Error::codec("apng", format!("failed to decode APNG default image: {e}")))?;
    Ok(img.to_rgba8())
}

/// Encodes ordered RGBA frames into a looping standards-compliant APNG (`.apng`) byte stream.
pub(crate) fn encode_apng_frames(frames: &[RgbaImage], fps: u32) -> Result<Vec<u8>> {
    if frames.is_empty() {
        return Err(Error::codec("apng", "APNG requires at least one frame"));
    }
    let (w, h) = frames[0].dimensions();
    let delay_den = fps.clamp(1, 60) as u16;
    let encode_one = |frame: &RgbaImage| -> Result<Vec<u8>> {
        let aligned: Cow<'_, RgbaImage> = if frame.dimensions() == (w, h) {
            Cow::Borrowed(frame)
        } else {
            Cow::Owned(image::imageops::resize(
                frame,
                w,
                h,
                image::imageops::FilterType::Triangle,
            ))
        };
        let mut buf = Vec::new();
        image::codecs::png::PngEncoder::new(&mut buf)
            .write_image(aligned.as_raw(), w, h, ExtendedColorType::Rgba8)
            .map_err(|e| Error::codec("apng", format!("encoding APNG frame PNG: {e}")))?;
        Ok(buf)
    };
    #[cfg(feature = "native")]
    let encoded_pngs: Vec<Vec<u8>> = frames.par_iter().map(encode_one).collect::<Result<_>>()?;
    #[cfg(not(feature = "native"))]
    let encoded_pngs: Vec<Vec<u8>> = frames.iter().map(encode_one).collect::<Result<_>>()?;

    let first_ihdr = extract_png_chunks(&encoded_pngs[0], *b"IHDR")
        .into_iter()
        .next()
        .ok_or_else(|| Error::codec("apng", "missing IHDR in encoded frame"))?;

    let mut out = Vec::new();
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    write_png_chunk(&mut out, *b"IHDR", &first_ihdr);

    // acTL chunk: num_frames (u32), num_plays (0 = infinite loop)
    let mut actl = Vec::with_capacity(8);
    actl.extend_from_slice(&(encoded_pngs.len() as u32).to_be_bytes());
    actl.extend_from_slice(&0u32.to_be_bytes());
    write_png_chunk(&mut out, *b"acTL", &actl);

    let mut seq = 0u32;
    for (idx, png_bytes) in encoded_pngs.iter().enumerate() {
        let mut fctl = Vec::with_capacity(26);
        fctl.extend_from_slice(&seq.to_be_bytes());
        seq += 1;
        fctl.extend_from_slice(&w.to_be_bytes());
        fctl.extend_from_slice(&h.to_be_bytes());
        fctl.extend_from_slice(&0u32.to_be_bytes()); // x_offset
        fctl.extend_from_slice(&0u32.to_be_bytes()); // y_offset
        fctl.extend_from_slice(&1u16.to_be_bytes()); // delay_num
        fctl.extend_from_slice(&delay_den.to_be_bytes()); // delay_den
        fctl.push(1); // dispose_op = BACKGROUND
        fctl.push(0); // blend_op = SOURCE
        write_png_chunk(&mut out, *b"fcTL", &fctl);

        for idat in extract_png_chunks(png_bytes, *b"IDAT") {
            if idx == 0 {
                write_png_chunk(&mut out, *b"IDAT", &idat);
            } else {
                let mut fdat = Vec::with_capacity(4 + idat.len());
                fdat.extend_from_slice(&seq.to_be_bytes());
                seq += 1;
                fdat.extend_from_slice(&idat);
                write_png_chunk(&mut out, *b"fdAT", &fdat);
            }
        }
    }

    write_png_chunk(&mut out, *b"IEND", &[]);
    Ok(out)
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(&chunk_type);
    out.extend_from_slice(data);
    let crc = crc32_ieee(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn extract_png_chunks(png: &[u8], target_type: [u8; 4]) -> Vec<Vec<u8>> {
    let mut chunks = Vec::new();
    let mut pos = 8usize;
    while png.len().saturating_sub(pos) >= 12 {
        let len = u32::from_be_bytes([png[pos], png[pos + 1], png[pos + 2], png[pos + 3]]) as usize;
        let kind = &png[pos + 4..pos + 8];
        let data_start = pos + 8;
        let Some(data_end) = data_start.checked_add(len) else {
            break;
        };
        if data_end + 4 > png.len() {
            break;
        }
        if kind == target_type {
            chunks.push(png[data_start..data_end].to_vec());
        }
        pos = data_end + 4;
    }
    chunks
}

// ---------------------------------------------------------------------------
// 9. Creative & PBR Shader Operations (Tonemap, NormalMap, ChannelPack,
//    TileSeamless, Dither, Pixelate, Halftone, QrStamp)
// ---------------------------------------------------------------------------

pub(crate) fn apply_tonemap(img: &mut RgbaImage, mode: TonemapMode, exposure: f32) {
    let gain = 2.0f32.powf(exposure.clamp(-6.0, 6.0));
    // Every channel transform is a pure `u8 -> u8` function; precompute a 256-entry LUT.
    let mut lut = [0u8; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        let c = srgb_u8_to_linear(i as u8) * gain;
        let mapped = match mode {
            TonemapMode::Aces => aces_filmic_channel(c),
            TonemapMode::Reinhard => c / (1.0 + c),
            TonemapMode::Agx => {
                let x = (c * 1.15).max(0.0);
                let log_x = (x + 0.002).ln();
                let t = ((log_x + 6.5) / 10.5).clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            }
        };
        *slot = to_srgb_u8(mapped);
    }
    for px in img.as_mut().chunks_exact_mut(4) {
        px[0] = lut[usize::from(px[0])];
        px[1] = lut[usize::from(px[1])];
        px[2] = lut[usize::from(px[2])];
    }
}

pub(crate) fn apply_normal_map(img: &RgbaImage, strength: f32, invert_y: bool) -> RgbaImage {
    let (width, height) = img.dimensions();
    if width == 0 || height == 0 {
        return img.clone();
    }
    let wu = width as usize;
    let hu = height as usize;
    let gain = strength.clamp(0.1, 16.0);

    // Precompute luma once per pixel (instead of 8 redundant RGB->luma conversions per Sobel tap).
    let src_raw = img.as_raw();
    let mut luma = vec![0.0f32; wu * hu];
    for (dst, px) in luma.iter_mut().zip(src_raw.chunks_exact(4)) {
        *dst = (0.2126 * f32::from(px[0]) + 0.7152 * f32::from(px[1]) + 0.0722 * f32::from(px[2]))
            / 255.0;
    }

    let mut out_raw = vec![0u8; wu * hu * 4];
    let row_stride = wu * 4;
    let process_row = |(y, out_row): (usize, &mut [u8])| {
        let y_prev = if y == 0 { hu - 1 } else { y - 1 };
        let y_next = if y + 1 == hu { 0 } else { y + 1 };
        let r_top = &luma[y_prev * wu..(y_prev + 1) * wu];
        let r_mid = &luma[y * wu..(y + 1) * wu];
        let r_bot = &luma[y_next * wu..(y_next + 1) * wu];

        for x in 0..wu {
            let xl = if x == 0 { wu - 1 } else { x - 1 };
            let xr = if x + 1 == wu { 0 } else { x + 1 };

            let tl = r_top[xl];
            let tc = r_top[x];
            let tr = r_top[xr];
            let ml = r_mid[xl];
            let mr = r_mid[xr];
            let bl = r_bot[xl];
            let bc = r_bot[x];
            let br = r_bot[xr];

            let dx = (tr + 2.0 * mr + br) - (tl + 2.0 * ml + bl);
            let dy = (bl + 2.0 * bc + br) - (tl + 2.0 * tc + tr);
            let nx = -dx * gain;
            let ny = if invert_y { dy * gain } else { -dy * gain };
            let nz = 1.0f32;
            let inv_len = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
            let o = x * 4;
            out_row[o] = ((nx * inv_len * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
            out_row[o + 1] = ((ny * inv_len * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
            out_row[o + 2] = ((nz * inv_len * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
            out_row[o + 3] = 255;
        }
    };

    #[cfg(feature = "native")]
    if wu * hu >= 65_536 {
        out_raw
            .par_chunks_exact_mut(row_stride)
            .enumerate()
            .for_each(process_row);
    } else {
        out_raw
            .chunks_exact_mut(row_stride)
            .enumerate()
            .for_each(process_row);
    }
    #[cfg(not(feature = "native"))]
    out_raw
        .chunks_exact_mut(row_stride)
        .enumerate()
        .for_each(process_row);

    RgbaImage::from_raw(width, height, out_raw).unwrap_or_else(|| img.clone())
}

pub(crate) fn apply_channel_pack(img: &mut RgbaImage, mode: ChannelPackMode) {
    for px in img.pixels_mut() {
        let luma = (0.2126 * f32::from(px[0]) + 0.7152 * f32::from(px[1]) + 0.0722 * f32::from(px[2]))
            .round()
            .clamp(0.0, 255.0) as u8;
        match mode {
            ChannelPackMode::Orm => {
                // glTF ORM: R = Occlusion (brightened luma), G = Roughness (inverted luma), B = Metallic (specular highlight)
                let ao = luma.saturating_add(48);
                let rough = 255u8.saturating_sub(luma / 2);
                let metal = luma.saturating_sub(140).saturating_mul(2);
                *px = ImgRgba([ao, rough, metal, 255]);
            }
            ChannelPackMode::MaskHdrp => {
                // Unity HDRP Mask: R = Metallic, G = AO, B = Detail, A = Smoothness
                let metal = luma.saturating_sub(140).saturating_mul(2);
                let ao = luma.saturating_add(48);
                *px = ImgRgba([metal, ao, 128, luma]);
            }
            ChannelPackMode::GrayAlpha => {
                *px = ImgRgba([luma, luma, luma, px[3]]);
            }
        }
    }
}

pub(crate) fn apply_tile_seamless(img: &RgbaImage, blend_pct: f32) -> RgbaImage {
    let (width, height) = img.dimensions();
    if width < 4 || height < 4 {
        return img.clone();
    }
    let wu = width as usize;
    let hu = height as usize;
    let blend = blend_pct.clamp(0.05, 0.45);
    let bw = ((width as f32) * blend).round().max(2.0) as u32;
    let bh = ((height as f32) * blend).round().max(2.0) as u32;

    // Precompute separable cosine feather weights in O(W + H) instead of O(W * H) cos() calls.
    let wx_table: Vec<f32> = (0..width)
        .map(|x| {
            let dx = x.min(width - 1 - x);
            if dx < bw {
                0.5 - 0.5 * ((dx as f32 / bw as f32) * std::f32::consts::PI).cos()
            } else {
                1.0
            }
        })
        .collect();
    let sx_table: Vec<usize> = (0..wu).map(|x| ((x + wu / 2) % wu) * 4).collect();

    let src_raw = img.as_raw();
    let row_stride = wu * 4;
    let mut out_raw = vec![0u8; row_stride * hu];

    let process_row = |(y, out_row): (usize, &mut [u8])| {
        let sy = (y + hu / 2) % hu;
        let dy = (y as u32).min(height - 1 - y as u32);
        let wy = if dy < bh {
            0.5 - 0.5 * ((dy as f32 / bh as f32) * std::f32::consts::PI).cos()
        } else {
            1.0
        };
        let shifted_row = &src_raw[sy * row_stride..(sy + 1) * row_stride];
        let orig_row = &src_raw[y * row_stride..(y + 1) * row_stride];

        for x in 0..wu {
            let weight = (wx_table[x] * wy).clamp(0.0, 1.0);
            let inv_w = 1.0 - weight;
            let so = sx_table[x];
            let oo = x * 4;
            out_row[oo] = (f32::from(shifted_row[so]) * weight + f32::from(orig_row[oo]) * inv_w).round() as u8;
            out_row[oo + 1] =
                (f32::from(shifted_row[so + 1]) * weight + f32::from(orig_row[oo + 1]) * inv_w).round() as u8;
            out_row[oo + 2] =
                (f32::from(shifted_row[so + 2]) * weight + f32::from(orig_row[oo + 2]) * inv_w).round() as u8;
            out_row[oo + 3] =
                (f32::from(shifted_row[so + 3]) * weight + f32::from(orig_row[oo + 3]) * inv_w).round() as u8;
        }
    };

    #[cfg(feature = "native")]
    if wu * hu >= 65_536 {
        out_raw
            .par_chunks_exact_mut(row_stride)
            .enumerate()
            .for_each(process_row);
    } else {
        out_raw
            .chunks_exact_mut(row_stride)
            .enumerate()
            .for_each(process_row);
    }
    #[cfg(not(feature = "native"))]
    out_raw
        .chunks_exact_mut(row_stride)
        .enumerate()
        .for_each(process_row);

    RgbaImage::from_raw(width, height, out_raw).unwrap_or_else(|| img.clone())
}

pub(crate) fn apply_pixelate(img: &RgbaImage, block_size: u32) -> RgbaImage {
    let (width, height) = img.dimensions();
    let bs = block_size.clamp(2, 64);
    let mut out = RgbaImage::new(width, height);
    let mut y = 0;
    while y < height {
        let mut x = 0;
        while x < width {
            let mut sum = [0u64; 4];
            let mut cnt = 0u64;
            for by in y..(y + bs).min(height) {
                for bx in x..(x + bs).min(width) {
                    let px = img.get_pixel(bx, by).0;
                    for chan in 0..4 {
                        sum[chan] += u64::from(px[chan]);
                    }
                    cnt += 1;
                }
            }
            let avg = ImgRgba([
                (sum[0] / cnt) as u8,
                (sum[1] / cnt) as u8,
                (sum[2] / cnt) as u8,
                (sum[3] / cnt) as u8,
            ]);
            for by in y..(y + bs).min(height) {
                for bx in x..(x + bs).min(width) {
                    out.put_pixel(bx, by, avg);
                }
            }
            x += bs;
        }
        y += bs;
    }
    out
}

#[expect(
    clippy::too_many_lines,
    reason = "single dispatch covering ordered Bayer/Gameboy/Mono and Floyd-Steinberg dithering"
)]
pub(crate) fn apply_dither(img: &mut RgbaImage, mode: DitherMode, colors: u8) {
    const BAYER4: [[f32; 4]; 4] = [
        [0.0 / 16.0, 8.0 / 16.0, 2.0 / 16.0, 10.0 / 16.0],
        [12.0 / 16.0, 4.0 / 16.0, 14.0 / 16.0, 6.0 / 16.0],
        [3.0 / 16.0, 11.0 / 16.0, 1.0 / 16.0, 9.0 / 16.0],
        [15.0 / 16.0, 7.0 / 16.0, 13.0 / 16.0, 5.0 / 16.0],
    ];
    const GAMEBOY: [[u8; 3]; 4] = [[15, 56, 15], [48, 98, 48], [139, 172, 15], [155, 188, 15]];

    let (w, h) = img.dimensions();
    let levels = f32::from(colors.clamp(2, 16) - 1);

    match mode {
        DitherMode::Bayer4 | DitherMode::Gameboy | DitherMode::Mono => {
            let wu = w as usize;
            let row_stride = wu * 4;
            let process_row = |(y, row): (usize, &mut [u8])| {
                let b_row = &BAYER4[y & 3];
                for (x, p) in row.chunks_exact_mut(4).enumerate() {
                    let threshold = b_row[x & 3] - 0.5;
                    if mode == DitherMode::Gameboy {
                        let lum = (0.2126 * f32::from(p[0])
                            + 0.7152 * f32::from(p[1])
                            + 0.0722 * f32::from(p[2]))
                            / 255.0
                            + threshold * 0.28;
                        let idx = (lum * 3.0).round().clamp(0.0, 3.0) as usize;
                        p[0] = GAMEBOY[idx][0];
                        p[1] = GAMEBOY[idx][1];
                        p[2] = GAMEBOY[idx][2];
                    } else if mode == DitherMode::Mono {
                        let lum = (0.2126 * f32::from(p[0])
                            + 0.7152 * f32::from(p[1])
                            + 0.0722 * f32::from(p[2]))
                            / 255.0
                            + threshold * 0.5;
                        let v = if lum >= 0.5 { 255 } else { 18 };
                        p[0] = v;
                        p[1] = v;
                        p[2] = v;
                    } else {
                        for chan in p.iter_mut().take(3) {
                            let v = f32::from(*chan) / 255.0 + threshold / levels;
                            *chan =
                                ((v * levels).round().clamp(0.0, levels) / levels * 255.0) as u8;
                        }
                    }
                }
            };
            let raw = img.as_mut();
            #[cfg(feature = "native")]
            if wu * (h as usize) >= 65_536 {
                raw.par_chunks_exact_mut(row_stride)
                    .enumerate()
                    .for_each(process_row);
            } else {
                raw.chunks_exact_mut(row_stride)
                    .enumerate()
                    .for_each(process_row);
            }
            #[cfg(not(feature = "native"))]
            raw.chunks_exact_mut(row_stride)
                .enumerate()
                .for_each(process_row);
        }
        DitherMode::FloydSteinberg => {
            let mut buf: Vec<[f32; 3]> = img
                .pixels()
                .map(|p| [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])])
                .collect();
            let step = 255.0 / levels;
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let idx = y * w as usize + x;
                    let old = buf[idx];
                    let new_px = [
                        (old[0] / step).round().clamp(0.0, levels) * step,
                        (old[1] / step).round().clamp(0.0, levels) * step,
                        (old[2] / step).round().clamp(0.0, levels) * step,
                    ];
                    let err = [old[0] - new_px[0], old[1] - new_px[1], old[2] - new_px[2]];
                    let px = img.get_pixel_mut(x as u32, y as u32);
                    px[0] = new_px[0].clamp(0.0, 255.0) as u8;
                    px[1] = new_px[1].clamp(0.0, 255.0) as u8;
                    px[2] = new_px[2].clamp(0.0, 255.0) as u8;
                    for (dx, dy, weight) in [
                        (1isize, 0isize, 7.0 / 16.0),
                        (-1, 1, 3.0 / 16.0),
                        (0, 1, 5.0 / 16.0),
                        (1, 1, 1.0 / 16.0),
                    ] {
                        let nx = x as isize + dx;
                        let ny = y as isize + dy;
                        if nx >= 0 && nx < w as isize && ny >= 0 && ny < h as isize {
                            let ni = ny as usize * w as usize + nx as usize;
                            for c in 0..3 {
                                buf[ni][c] += err[c] * weight;
                            }
                        }
                    }
                }
            }
        }
    }
}

pub(crate) fn apply_halftone(img: &RgbaImage, cell_size: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let cell = cell_size.clamp(4, 24);
    let mut out = RgbaImage::from_pixel(w, h, ImgRgba([248, 246, 240, 255]));
    let max_r = cell as f32 * 0.56;
    let mut cy = 0;
    while cy < h {
        let mut cx = 0;
        while cx < w {
            let sx = (cx + cell / 2).min(w - 1);
            let sy = (cy + cell / 2).min(h - 1);
            let p = img.get_pixel(sx, sy).0;
            let lum = (0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]))
                / 255.0;
            let radius = (1.0 - lum).clamp(0.0, 1.0).sqrt() * max_r;
            let center_x = cx as f32 + cell as f32 * 0.5;
            let center_y = cy as f32 + cell as f32 * 0.5;
            for py in cy..(cy + cell).min(h) {
                for px in cx..(cx + cell).min(w) {
                    let dx = px as f32 + 0.5 - center_x;
                    let dy = py as f32 + 0.5 - center_y;
                    if dx * dx + dy * dy <= radius * radius {
                        out.put_pixel(px, py, ImgRgba([p[0], p[1], p[2], p[3]]));
                    }
                }
            }
            cx += cell;
        }
        cy += cell;
    }
    out
}

/// Stamps a crisp deterministic 21x21 QR-style matrix badge (with standard finder patterns & payload encoding) onto the image.
pub(crate) fn apply_qr_stamp(img: &mut RgbaImage, data: &str, anchor: Anchor, scale: f32) {
    let (w, h) = img.dimensions();
    if w < 32 || h < 32 {
        return;
    }
    let modules = 21u32;
    let quiet = 2u32;
    let total_mods = modules + quiet * 2;
    let target_px = ((w.min(h) as f32) * scale.clamp(0.1, 0.45)).round() as u32;
    let mod_px = (target_px / total_mods).max(2);
    let box_sz = mod_px * total_mods;
    let pad = (w.min(h) / 24).max(8);

    let (ox, oy) = match anchor {
        Anchor::TopLeft => (pad, pad),
        Anchor::TopRight => (w.saturating_sub(box_sz + pad), pad),
        Anchor::BottomLeft => (pad, h.saturating_sub(box_sz + pad)),
        Anchor::BottomRight => (w.saturating_sub(box_sz + pad), h.saturating_sub(box_sz + pad)),
        Anchor::Center => (w.saturating_sub(box_sz) / 2, h.saturating_sub(box_sz) / 2),
    };

    // Paint clean white quiet zone background
    for y in oy..(oy + box_sz).min(h) {
        for x in ox..(ox + box_sz).min(w) {
            img.put_pixel(x, y, ImgRgba([255, 255, 255, 255]));
        }
    }

    let hash_seed = crc32_ieee(data.as_bytes());
    let data_bytes = if data.is_empty() { b"export2".as_slice() } else { data.as_bytes() };

    for my in 0..modules {
        for mx in 0..modules {
            let dark = is_finder_module(mx, my)
                .unwrap_or_else(|| {
                    if mx == 6 || my == 6 {
                        (mx + my) % 2 == 0
                    } else {
                        let bit_idx = (my * modules + mx) as usize;
                        let byte = data_bytes[bit_idx % data_bytes.len()];
                        let mix = u32::from(byte)
                            ^ hash_seed.rotate_left((bit_idx % 31) as u32)
                            ^ (mx.wrapping_mul(37) ^ my.wrapping_mul(73));
                        (mix & 1) == 1
                    }
                });
            if dark {
                let px0 = ox + (mx + quiet) * mod_px;
                let py0 = oy + (my + quiet) * mod_px;
                for y in py0..(py0 + mod_px).min(h) {
                    for x in px0..(px0 + mod_px).min(w) {
                        img.put_pixel(x, y, ImgRgba([18, 18, 20, 255]));
                    }
                }
            }
        }
    }
}

fn is_finder_module(x: u32, y: u32) -> Option<bool> {
    for (fx, fy) in [(0u32, 0u32), (14, 0), (0, 14)] {
        if x >= fx && x < fx + 7 && y >= fy && y < fy + 7 {
            let lx = x - fx;
            let ly = y - fy;
            let border = lx == 0 || lx == 6 || ly == 0 || ly == 6;
            let core = (2..=4).contains(&lx) && (2..=4).contains(&ly);
            return Some(border || core);
        }
    }
    None
}

fn aces_filmic_channel(x: f32) -> f32 {
    let x = x.max(0.0);
    ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
}

fn srgb_u8_to_linear(v: u8) -> f32 {
    let s = f32::from(v) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb_u8(linear: f32) -> u8 {
    let l = linear.clamp(0.0, 1.0);
    let s = if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}
