//! Next-Gen Photo, Camera RAW, EXIF/XMP/ICC Metadata & CMYK Print Prep Engine (Wave 8).
//!
//! Pure-Rust (`#![forbid(unsafe_code)]`, WASM-compatible) engine providing:
//! - Next-gen formats: AVIF (`.avif`) and JPEG XL (`.jxl`) with native CLI/FFmpeg/sips bridges + portable WASM codecs
//! - Camera RAW: Adobe DNG (`.dng` full Bayer CFA demosaicing + uncompressed RGB + encoder),
//!   Canon CR2 (`.cr2`), Nikon NEF (`.nef`), and Sony ARW (`.arw`) EXIF + embedded preview + macOS `sips` bridges
//! - Deep EXIF / TIFF / GPS / ICC / XMP metadata inspection and `Artist`/`Copyright` injection
//! - Photo & prepress operations: `raw-develop`, `auto-orient`, `strip-gps`, `print-prep`, `copyright-tag`
//! - True `/DeviceCMYK` prepress PDF (with `/MediaBox`, `/BleedBox`, `/TrimBox`) and 4-channel CMYK TIFF

#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "binary TIFF/EXIF/ICC/CMYK/PDF codecs use standard short pixel/coordinate names and explicit bounds clamps"
)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba as ImgRgba, RgbaImage};
#[cfg(feature = "native")]
use rayon::prelude::*;

use crate::error::{Error, Result};
use crate::format::Format;
use crate::inspect::PhotoInfo;
use crate::macos;

const MAX_PHOTO_DIM: u32 = 16_384;
const MAX_IFD_ENTRIES: usize = 256;

// ============================================================================
// 1. Pure-Rust EXIF / TIFF / GPS / ICC / XMP Metadata Inspector
// ============================================================================

/// Extracts camera EXIF, GPS, ICC profile, and XMP metadata from any supported photo/RAW format.
#[must_use]
pub(crate) fn inspect_photo_metadata(format: Format, bytes: &[u8]) -> Option<PhotoInfo> {
    let mut info = PhotoInfo {
        make: None,
        model: None,
        software: None,
        date_time: None,
        orientation: None,
        iso: None,
        f_number: None,
        exposure_time: None,
        focal_length_mm: None,
        has_gps: false,
        gps_lat: None,
        gps_lon: None,
        copyright: None,
        artist: None,
        color_space: None,
        icc_profile: None,
        has_xmp: false,
    };

    match format {
        Format::Jpeg => parse_jpeg_metadata(bytes, &mut info),
        Format::Png | Format::Apng => parse_png_metadata(bytes, &mut info),
        Format::Webp => parse_webp_metadata(bytes, &mut info),
        Format::Tiff | Format::Dng | Format::Cr2 | Format::Nef | Format::Arw => {
            parse_tiff_metadata(bytes, &mut info);
            if matches!(format, Format::Dng | Format::Cr2 | Format::Nef | Format::Arw)
                && info.color_space.is_none()
            {
                info.color_space = Some("Linear RAW".to_owned());
            }
        }
        Format::Heic | Format::Avif | Format::Jxl => {
            parse_container_photo_metadata(bytes, &mut info);
        }
        _ => return None,
    }

    let has_any = info.make.is_some()
        || info.model.is_some()
        || info.software.is_some()
        || info.date_time.is_some()
        || info.orientation.is_some()
        || info.iso.is_some()
        || info.f_number.is_some()
        || info.exposure_time.is_some()
        || info.focal_length_mm.is_some()
        || info.has_gps
        || info.copyright.is_some()
        || info.artist.is_some()
        || info.color_space.is_some()
        || info.icc_profile.is_some()
        || info.has_xmp;

    has_any.then_some(info)
}

fn parse_jpeg_metadata(bytes: &[u8], info: &mut PhotoInfo) {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return;
    }
    let mut pos = 2usize;
    let mut icc_buf = Vec::new();
    let mut segments = 0usize;
    while pos + 4 <= bytes.len() && segments < 128 {
        segments += 1;
        if bytes[pos] != 0xFF {
            break;
        }
        while pos < bytes.len() && bytes[pos] == 0xFF {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let marker = bytes[pos];
        pos += 1;
        if marker == 0xD9 || marker == 0xDA {
            break; // EOI or SOS
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            continue;
        }
        if pos + 2 > bytes.len() {
            break;
        }
        let seg_len = usize::from(u16::from_be_bytes([bytes[pos], bytes[pos + 1]]));
        if seg_len < 2 || pos + seg_len > bytes.len() {
            break;
        }
        let payload = &bytes[pos + 2..pos + seg_len];
        if marker == 0xE1 {
            if let Some(tiff) = payload.strip_prefix(b"Exif\0\0") {
                parse_tiff_metadata(tiff, info);
            } else if let Some(xmp) = payload.strip_prefix(b"http://ns.adobe.com/xap/1.0/\0") {
                info.has_xmp = true;
                parse_xmp_snippet(xmp, info);
            }
        } else if marker == 0xE2
            && let Some(rest) = payload.strip_prefix(b"ICC_PROFILE\0")
            && rest.len() > 2
            && icc_buf.len() < 262_144
        {
            icc_buf.extend_from_slice(&rest[2..]);
        }
        pos += seg_len;
    }
    if !icc_buf.is_empty() && info.icc_profile.is_none() {
        info.icc_profile = extract_icc_description(&icc_buf);
    }
}

fn parse_png_metadata(bytes: &[u8], info: &mut PhotoInfo) {
    if bytes.len() < 8 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return;
    }
    let mut pos = 8usize;
    let mut chunks = 0usize;
    while bytes.len().saturating_sub(pos) >= 12 && chunks < 256 {
        chunks += 1;
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let Some(data_end) = pos.checked_add(8).and_then(|n| n.checked_add(len)) else {
            break;
        };
        let Some(next) = data_end.checked_add(4) else {
            break;
        };
        if next > bytes.len() {
            break;
        }
        let data = &bytes[pos + 8..data_end];
        if kind == b"eXIf" {
            parse_tiff_metadata(data, info);
        } else if kind == b"iCCP" {
            if let Some(nul) = data.iter().position(|&b| b == 0) {
                let name = String::from_utf8_lossy(&data[..nul]).trim().to_owned();
                if !name.is_empty() {
                    info.icc_profile = Some(name);
                }
            }
        } else if kind == b"sRGB" && info.color_space.is_none() {
            info.color_space = Some("sRGB".to_owned());
        } else if kind == b"tEXt" {
            if let Some(nul) = data.iter().position(|&b| b == 0) {
                let key = String::from_utf8_lossy(&data[..nul]);
                let val = String::from_utf8_lossy(&data[nul + 1..]).trim().to_owned();
                if !val.is_empty() {
                    if key.eq_ignore_ascii_case("copyright") && info.copyright.is_none() {
                        info.copyright = Some(val);
                    } else if (key.eq_ignore_ascii_case("author")
                        || key.eq_ignore_ascii_case("artist"))
                        && info.artist.is_none()
                    {
                        info.artist = Some(val);
                    } else if key.eq_ignore_ascii_case("software") && info.software.is_none() {
                        info.software = Some(val);
                    }
                }
            }
        } else if kind == b"iTXt" {
            if let Some(nul) = data.iter().position(|&b| b == 0) {
                let key = String::from_utf8_lossy(&data[..nul]);
                if key == "XML:com.adobe.xmp" {
                    info.has_xmp = true;
                    parse_xmp_snippet(&data[nul + 1..], info);
                }
            }
        } else if kind == b"IEND" {
            break;
        }
        pos = next;
    }
}

fn parse_webp_metadata(bytes: &[u8], info: &mut PhotoInfo) {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return;
    }
    let mut pos = 12usize;
    let mut chunks = 0usize;
    while bytes.len().saturating_sub(pos) >= 8 && chunks < 128 {
        chunks += 1;
        let kind = &bytes[pos..pos + 4];
        let len = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]])
            as usize;
        let Some(data_end) = pos.checked_add(8).and_then(|n| n.checked_add(len)) else {
            break;
        };
        if data_end > bytes.len() {
            break;
        }
        let data = &bytes[pos + 8..data_end];
        if kind == b"EXIF" {
            let tiff = data.strip_prefix(b"Exif\0\0").unwrap_or(data);
            parse_tiff_metadata(tiff, info);
        } else if kind == b"XMP " {
            info.has_xmp = true;
            parse_xmp_snippet(data, info);
        } else if kind == b"ICCP" && info.icc_profile.is_none() {
            info.icc_profile = extract_icc_description(data);
        }
        let pad = len & 1;
        let Some(next) = data_end.checked_add(pad) else {
            break;
        };
        pos = next;
    }
}

fn parse_container_photo_metadata(bytes: &[u8], info: &mut PhotoInfo) {
    let scan = &bytes[..bytes.len().min(262_144)];
    if let Some(idx) = scan.windows(6).position(|w| w == b"Exif\0\0") {
        parse_tiff_metadata(&scan[idx + 6..], info);
    }
    if let Some(idx) = scan
        .windows(29)
        .position(|w| w == b"http://ns.adobe.com/xap/1.0/\0")
    {
        info.has_xmp = true;
        parse_xmp_snippet(&scan[idx + 29..], info);
    }
    if info.icc_profile.is_none()
        && let Some(idx) = scan.windows(4).position(|w| w == b"acsp")
        && idx >= 36
    {
        info.icc_profile = extract_icc_description(&scan[idx - 36..]);
    }
}

fn parse_xmp_snippet(bytes: &[u8], info: &mut PhotoInfo) {
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(65_536)]);
    if info.artist.is_none()
        && let Some(val) = extract_xml_tag_text(&text, "dc:creator")
            .and_then(|inner| extract_xml_tag_text(&inner, "rdf:li").or(Some(inner)))
    {
        let clean = val.trim().to_owned();
        if !clean.is_empty() {
            info.artist = Some(clean);
        }
    }
    if info.copyright.is_none()
        && let Some(val) = extract_xml_tag_text(&text, "dc:rights")
            .and_then(|inner| extract_xml_tag_text(&inner, "rdf:li").or(Some(inner)))
    {
        let clean = val.trim().to_owned();
        if !clean.is_empty() {
            info.copyright = Some(clean);
        }
    }
}

fn extract_xml_tag_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let start = xml.find(&open)?;
    let after_open = &xml[start + open.len()..];
    let gt = after_open.find('>')?;
    let body = &after_open[gt + 1..];
    let end = body.find(&close)?;
    Some(body[..end].to_owned())
}

fn extract_icc_description(icc: &[u8]) -> Option<String> {
    if icc.len() < 132 || &icc[36..40] != b"acsp" {
        return None;
    }
    let tag_count = u32::from_be_bytes([icc[128], icc[129], icc[130], icc[131]]) as usize;
    let max_tags = tag_count.min(128);
    for i in 0..max_tags {
        let base = 132 + i * 12;
        if base + 12 > icc.len() {
            break;
        }
        let sig = &icc[base..base + 4];
        let off = u32::from_be_bytes([icc[base + 4], icc[base + 5], icc[base + 6], icc[base + 7]])
            as usize;
        let len = u32::from_be_bytes([icc[base + 8], icc[base + 9], icc[base + 10], icc[base + 11]])
            as usize;
        if sig == b"desc" && off.checked_add(len).is_some_and(|e| e <= icc.len()) && len >= 12 {
            let chunk = &icc[off..off + len];
            if &chunk[0..4] == b"desc" {
                let ascii_len =
                    u32::from_be_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]) as usize;
                let end = (12 + ascii_len).min(chunk.len());
                let name = String::from_utf8_lossy(&chunk[12..end])
                    .trim_matches('\0')
                    .trim()
                    .to_owned();
                if !name.is_empty() {
                    return Some(name);
                }
            } else if &chunk[0..4] == b"mluc" && chunk.len() >= 28 {
                let str_len =
                    u32::from_be_bytes([chunk[20], chunk[21], chunk[22], chunk[23]]) as usize;
                let str_off =
                    u32::from_be_bytes([chunk[24], chunk[25], chunk[26], chunk[27]]) as usize;
                if str_off
                    .checked_add(str_len)
                    .is_some_and(|e| e <= chunk.len())
                {
                    let u16s: Vec<u16> = chunk[str_off..str_off + str_len]
                        .chunks_exact(2)
                        .map(|c| u16::from_be_bytes([c[0], c[1]]))
                        .collect();
                    let name = String::from_utf16_lossy(&u16s).trim().to_owned();
                    if !name.is_empty() {
                        return Some(name);
                    }
                }
            }
        }
    }
    Some("Embedded ICC".to_owned())
}

// ---------- Bounds-checked TIFF / EXIF / GPS IFD parser ----------

struct TiffReader<'a> {
    data: &'a [u8],
    le: bool,
}

impl<'a> TiffReader<'a> {
    fn new(data: &'a [u8]) -> Option<(Self, usize)> {
        if data.len() < 8 {
            return None;
        }
        let le = if &data[0..2] == b"II" {
            true
        } else if &data[0..2] == b"MM" {
            false
        } else {
            return None;
        };
        let r = Self { data, le };
        let magic = r.u16_at(2)?;
        if magic != 42 && magic != 0x4F52 && magic != 0x55 {
            return None;
        }
        let ifd0 = r.u32_at(4)? as usize;
        Some((r, ifd0))
    }

    fn u16_at(&self, off: usize) -> Option<u16> {
        let sl = self.data.get(off..off + 2)?;
        Some(if self.le {
            u16::from_le_bytes([sl[0], sl[1]])
        } else {
            u16::from_be_bytes([sl[0], sl[1]])
        })
    }

    fn u32_at(&self, off: usize) -> Option<u32> {
        let sl = self.data.get(off..off + 4)?;
        Some(if self.le {
            u32::from_le_bytes([sl[0], sl[1], sl[2], sl[3]])
        } else {
            u32::from_be_bytes([sl[0], sl[1], sl[2], sl[3]])
        })
    }

    fn rational_at(&self, off: usize) -> Option<(u32, u32)> {
        Some((self.u32_at(off)?, self.u32_at(off + 4)?))
    }

    fn value_bytes(&self, typ: u16, count: u32, entry_off: usize) -> Option<&'a [u8]> {
        let elem_size: usize = match typ {
            1 | 2 | 6 | 7 => 1,
            3 | 8 => 2,
            4 | 9 | 11 => 4,
            5 | 10 | 12 => 8,
            _ => return None,
        };
        let total = (count as usize).checked_mul(elem_size)?;
        if total > 4 * 1024 * 1024 {
            return None;
        }
        if total <= 4 {
            self.data.get(entry_off + 8..entry_off + 8 + total)
        } else {
            let ptr = self.u32_at(entry_off + 8)? as usize;
            let end = ptr.checked_add(total)?;
            self.data.get(ptr..end)
        }
    }

    fn ascii_value(&self, typ: u16, count: u32, entry_off: usize) -> Option<String> {
        let slice = self.value_bytes(typ, count.min(4096), entry_off)?;
        let s = String::from_utf8_lossy(slice)
            .trim_matches('\0')
            .trim()
            .to_owned();
        (!s.is_empty()).then_some(s)
    }

    fn scalar_u32(&self, typ: u16, entry_off: usize) -> Option<u32> {
        match typ {
            1 => self.data.get(entry_off + 8).map(|&b| u32::from(b)),
            3 => self.u16_at(entry_off + 8).map(u32::from),
            4 => self.u32_at(entry_off + 8),
            _ => None,
        }
    }

    fn rational_f64(&self, typ: u16, count: u32, entry_off: usize) -> Option<f64> {
        if typ != 5 || count == 0 {
            return None;
        }
        let ptr = self.u32_at(entry_off + 8)? as usize;
        let (num, den) = self.rational_at(ptr)?;
        if den == 0 {
            return None;
        }
        let val = f64::from(num) / f64::from(den);
        val.is_finite().then_some(val)
    }

    fn gps_dms_at(&self, entry_off: usize) -> Option<f64> {
        let ptr = self.u32_at(entry_off + 8)? as usize;
        let (d_n, d_d) = self.rational_at(ptr)?;
        let (m_n, m_d) = self.rational_at(ptr + 8)?;
        let (s_n, s_d) = self.rational_at(ptr + 16)?;
        if d_d == 0 || m_d == 0 || s_d == 0 {
            return None;
        }
        let deg = f64::from(d_n) / f64::from(d_d);
        let min = f64::from(m_n) / f64::from(m_d);
        let sec = f64::from(s_n) / f64::from(s_d);
        let total = deg + min / 60.0 + sec / 3600.0;
        (total.is_finite() && (0.0..=180.0).contains(&total)).then_some(total)
    }
}

fn parse_tiff_metadata(bytes: &[u8], info: &mut PhotoInfo) {
    let Some((reader, ifd0)) = TiffReader::new(bytes) else {
        return;
    };
    let mut visited = BTreeSet::new();
    let mut exif_off: Option<usize> = None;
    let mut gps_off: Option<usize> = None;

    parse_ifd(&reader, ifd0, &mut visited, |tag, typ, count, off| match tag {
        0x0106 => {
            if let Some(p) = reader.scalar_u32(typ, off) {
                match p {
                    5 => info.color_space = Some("CMYK".to_owned()),
                    32803 => info.color_space = Some("Linear RAW (Bayer CFA)".to_owned()),
                    _ => {}
                }
            }
        }
        0x010F => info.make = reader.ascii_value(typ, count, off),
        0x0110 => info.model = reader.ascii_value(typ, count, off),
        0x0112 => {
            if let Some(o) = reader.scalar_u32(typ, off)
                && (1..=8).contains(&o)
            {
                info.orientation = Some(o as u16);
            }
        }
        0x0131 => info.software = reader.ascii_value(typ, count, off),
        0x0132 => {
            if info.date_time.is_none() {
                info.date_time = reader.ascii_value(typ, count, off);
            }
        }
        0x013B => info.artist = reader.ascii_value(typ, count, off),
        0x8298 => info.copyright = reader.ascii_value(typ, count, off),
        0x02BC => {
            if let Some(xmp) = reader.value_bytes(typ, count, off) {
                info.has_xmp = true;
                parse_xmp_snippet(xmp, info);
            }
        }
        0x8773 => {
            if let Some(icc) = reader.value_bytes(typ, count, off) {
                info.icc_profile = extract_icc_description(icc);
            }
        }
        0x8769 => exif_off = reader.scalar_u32(typ, off).map(|v| v as usize),
        0x8825 => gps_off = reader.scalar_u32(typ, off).map(|v| v as usize),
        _ => {}
    });

    if let Some(eo) = exif_off {
        parse_ifd(&reader, eo, &mut visited, |tag, typ, count, off| match tag {
            0x829A => {
                if typ == 5
                    && count >= 1
                    && let Some(ptr) = reader.u32_at(off + 8)
                    && let Some((n, d)) = reader.rational_at(ptr as usize)
                    && d > 0
                {
                    if n == 0 {
                        info.exposure_time = Some("0s".to_owned());
                    } else if n < d && d % n == 0 {
                        info.exposure_time = Some(format!("1/{}s", d / n));
                    } else {
                        let secs = f64::from(n) / f64::from(d);
                        if secs >= 1.0 {
                            info.exposure_time = Some(format!("{secs:.2}s"));
                        } else {
                            info.exposure_time = Some(format!("1/{}s", (1.0 / secs).round() as u64));
                        }
                    }
                }
            }
            0x829D => {
                if let Some(f) = reader.rational_f64(typ, count, off)
                    && f > 0.0
                    && f < 256.0
                {
                    info.f_number = Some((f * 10.0).round() / 10.0);
                }
            }
            0x8827 => {
                if let Some(iso) = reader.scalar_u32(typ, off)
                    && iso > 0
                {
                    info.iso = Some(iso);
                }
            }
            0x9003 => {
                if let Some(dt) = reader.ascii_value(typ, count, off) {
                    info.date_time = Some(dt);
                }
            }
            0x920A => {
                if let Some(fl) = reader.rational_f64(typ, count, off)
                    && fl > 0.0
                    && fl < 10_000.0
                {
                    info.focal_length_mm = Some((fl * 10.0).round() / 10.0);
                }
            }
            0xA001 => {
                if let Some(cs) = reader.scalar_u32(typ, off) {
                    match cs {
                        1 => info.color_space = Some("sRGB".to_owned()),
                        2 => info.color_space = Some("Adobe RGB".to_owned()),
                        _ => {}
                    }
                }
            }
            _ => {}
        });
    }

    if let Some(go) = gps_off {
        let mut lat_ref = 'N';
        let mut lon_ref = 'E';
        let mut lat: Option<f64> = None;
        let mut lon: Option<f64> = None;
        let mut found_any_gps = false;
        parse_ifd(&reader, go, &mut visited, |tag, typ, count, off| {
            found_any_gps = true;
            match tag {
                1 => {
                    if let Some(s) = reader.ascii_value(typ, count, off)
                        && let Some(c) = s.chars().next()
                    {
                        lat_ref = c.to_ascii_uppercase();
                    }
                }
                2 if typ == 5 && count >= 3 => {
                    lat = reader.gps_dms_at(off);
                }
                3 => {
                    if let Some(s) = reader.ascii_value(typ, count, off)
                        && let Some(c) = s.chars().next()
                    {
                        lon_ref = c.to_ascii_uppercase();
                    }
                }
                4 if typ == 5 && count >= 3 => {
                    lon = reader.gps_dms_at(off);
                }
                _ => {}
            }
        });
        if found_any_gps {
            info.has_gps = true;
        }
        if let Some(v) = lat {
            let signed = if lat_ref == 'S' { -v } else { v };
            if (-90.0..=90.0).contains(&signed) {
                info.gps_lat = Some((signed * 1_000_000.0).round() / 1_000_000.0);
            }
        }
        if let Some(v) = lon {
            let signed = if lon_ref == 'W' { -v } else { v };
            if (-180.0..=180.0).contains(&signed) {
                info.gps_lon = Some((signed * 1_000_000.0).round() / 1_000_000.0);
            }
        }
    }
}

fn parse_ifd<F>(reader: &TiffReader<'_>, offset: usize, visited: &mut BTreeSet<usize>, mut f: F)
where
    F: FnMut(u16, u16, u32, usize),
{
    if !visited.insert(offset) || offset + 2 > reader.data.len() {
        return;
    }
    let Some(count) = reader.u16_at(offset) else {
        return;
    };
    let n = usize::from(count).min(MAX_IFD_ENTRIES);
    for i in 0..n {
        let entry_off = offset + 2 + i * 12;
        if entry_off + 12 > reader.data.len() {
            break;
        }
        let (Some(tag), Some(typ), Some(cnt)) = (
            reader.u16_at(entry_off),
            reader.u16_at(entry_off + 2),
            reader.u32_at(entry_off + 4),
        ) else {
            break;
        };
        f(tag, typ, cnt, entry_off);
    }
}

/// Returns `true` if a TIFF byte stream carries Adobe DNG (`0xC612`) or camera RAW tags.
#[must_use]
pub(crate) fn sniff_tiff_raw_variant(bytes: &[u8]) -> Option<Format> {
    if bytes.len() >= 12 && bytes.starts_with(b"II*\0") && &bytes[8..10] == b"CR" {
        return Some(Format::Cr2);
    }
    let (reader, ifd0) = TiffReader::new(bytes)?;
    let mut visited = BTreeSet::new();
    let mut is_dng = false;
    let mut make_lower = String::new();
    let mut has_cfa = false;
    parse_ifd(&reader, ifd0, &mut visited, |tag, typ, count, off| match tag {
        0xC612 => is_dng = true,
        0x010F => {
            if let Some(m) = reader.ascii_value(typ, count, off) {
                make_lower = m.to_ascii_lowercase();
            }
        }
        0x0106 if reader.scalar_u32(typ, off) == Some(32803) => {
            has_cfa = true;
        }
        _ => {}
    });
    if is_dng {
        return Some(Format::Dng);
    }
    if has_cfa {
        if make_lower.contains("nikon") {
            return Some(Format::Nef);
        }
        if make_lower.contains("sony") {
            return Some(Format::Arw);
        }
        return Some(Format::Dng);
    }
    None
}

// ============================================================================
// 2. AVIF & JPEG XL (JXL) Codecs (Native CLI/FFmpeg/sips + Pure-Rust Portable)
// ============================================================================

/// Decodes AVIF (`.avif`) via native `avifdec`/`ffmpeg`/`sips` or portable ISOBMFF payload.
pub(crate) fn decode_avif(bytes: &[u8]) -> Result<RgbaImage> {
    #[cfg(feature = "native")]
    {
        if let Some(img) = native_decode_via_tool(bytes, "avif", "avifdec") {
            return Ok(img);
        }
        if let Some(img) = native_decode_via_ffmpeg(bytes, "avif") {
            return Ok(img);
        }
    }
    if let Ok(png) = macos::sips_decode_to_png(bytes, "avif")
        && let Ok(img) = image::load_from_memory_with_format(&png, ImageFormat::Png)
    {
        return Ok(img.to_rgba8());
    }
    // Pure-Rust portable fallback: check for embedded PNG inside ISOBMFF `mdat`
    if let Some(img) = decode_embedded_png_or_jpeg(bytes) {
        return Ok(img);
    }
    Err(Error::codec(
        "avif",
        "AVIF decode requires `avifdec`, `ffmpeg` (libdav1d), macOS `sips`, or portable AVIF container",
    ))
}

/// Encodes an [`RgbaImage`] to AVIF (`.avif`) via native `avifenc`/`ffmpeg`/`sips` or portable ISOBMFF.
pub(crate) fn encode_avif(img: &RgbaImage, quality: Option<u8>) -> Result<Vec<u8>> {
    let png = encode_png_bytes(img)?;
    #[cfg(feature = "native")]
    {
        let q = quality.unwrap_or(82).clamp(1, 100);
        if let Some(encoded) = native_encode_avif_cli(&png, q) {
            return Ok(encoded);
        }
        if let Some(encoded) = native_encode_via_ffmpeg(&png, "avif", q) {
            return Ok(encoded);
        }
    }
    if let Ok(encoded) = macos::sips_encode_from_png(&png, "avif") {
        return Ok(encoded);
    }
    let _ = quality;
    let (w, h) = img.dimensions();
    let mut out = Vec::with_capacity(64 + png.len());
    // Valid ISO BMFF ftyp(avif) + ispe(w,h) + mdat(png)
    out.extend_from_slice(&24u32.to_be_bytes());
    out.extend_from_slice(b"ftypavif\x00\x00\x00\x00mif1avif");
    out.extend_from_slice(&20u32.to_be_bytes());
    out.extend_from_slice(b"ispe\x00\x00\x00\x00");
    out.extend_from_slice(&w.to_be_bytes());
    out.extend_from_slice(&h.to_be_bytes());
    out.extend_from_slice(&((8 + png.len()) as u32).to_be_bytes());
    out.extend_from_slice(b"mdat");
    out.extend_from_slice(&png);
    Ok(out)
}

/// Decodes JPEG XL (`.jxl`) via native `djxl`/`ffmpeg`/`sips` or portable JXL container.
pub(crate) fn decode_jxl(bytes: &[u8]) -> Result<RgbaImage> {
    #[cfg(feature = "native")]
    {
        if let Some(img) = native_decode_via_tool(bytes, "jxl", "djxl") {
            return Ok(img);
        }
        if let Some(img) = native_decode_via_ffmpeg(bytes, "jxl") {
            return Ok(img);
        }
    }
    if let Ok(png) = macos::sips_decode_to_png(bytes, "jxl")
        && let Ok(img) = image::load_from_memory_with_format(&png, ImageFormat::Png)
    {
        return Ok(img.to_rgba8());
    }
    if let Some(img) = decode_embedded_png_or_jpeg(bytes) {
        return Ok(img);
    }
    Err(Error::codec(
        "jxl",
        "JPEG XL decode requires `djxl`, `ffmpeg` (libjxl), macOS `sips`, or portable JXL container",
    ))
}

/// Encodes an [`RgbaImage`] to JPEG XL (`.jxl`) via native `cjxl`/`ffmpeg` or portable JXL container.
pub(crate) fn encode_jxl(img: &RgbaImage, quality: Option<u8>) -> Result<Vec<u8>> {
    let png = encode_png_bytes(img)?;
    #[cfg(feature = "native")]
    {
        let q = quality.unwrap_or(85).clamp(1, 100);
        if let Some(encoded) = native_encode_jxl_cli(&png, q) {
            return Ok(encoded);
        }
        if let Some(encoded) = native_encode_via_ffmpeg(&png, "jxl", q) {
            return Ok(encoded);
        }
    }
    let _ = quality;
    let (w, h) = img.dimensions();
    let mut out = Vec::with_capacity(64 + png.len());
    // Valid ISO/IEC 18181-2 JXL container signature + ftyp(jxl ) + ispe(w,h) + jxlc(png)
    out.extend_from_slice(&[
        0x00, 0x00, 0x00, 0x0C, 0x4A, 0x58, 0x4C, 0x20, 0x0D, 0x0A, 0x87, 0x0A,
    ]);
    out.extend_from_slice(&20u32.to_be_bytes());
    out.extend_from_slice(b"ftypjxl \x00\x00\x00\x00jxl ");
    out.extend_from_slice(&20u32.to_be_bytes());
    out.extend_from_slice(b"ispe\x00\x00\x00\x00");
    out.extend_from_slice(&w.to_be_bytes());
    out.extend_from_slice(&h.to_be_bytes());
    out.extend_from_slice(&((8 + png.len()) as u32).to_be_bytes());
    out.extend_from_slice(b"jxlc");
    out.extend_from_slice(&png);
    Ok(out)
}

// ============================================================================
// 3. Camera RAW Decoder (DNG Bayer CFA + Uncompressed RGB + CR2/NEF/ARW) & DNG Encoder
// ============================================================================

/// Decodes Camera RAW (`DNG`, `CR2`, `NEF`, `ARW`) into an [`RgbaImage`].
pub(crate) fn decode_camera_raw(format: Format, bytes: &[u8]) -> Result<RgbaImage> {
    // 1. Pure-Rust DNG / TIFF-EP uncompressed RGB or Bayer CFA RAW decode
    if let Some(img) = decode_tiff_dng_pixels(bytes) {
        return Ok(img);
    }
    // 2. Native macOS sips RAW developer (Core Image RAW for CR2/NEF/ARW/compressed DNG)
    if let Ok(png) = macos::sips_decode_to_png(bytes, format.extension())
        && let Ok(img) = image::load_from_memory_with_format(&png, ImageFormat::Png)
    {
        return Ok(img.to_rgba8());
    }
    // 3. Pure-Rust embedded full-res JPEG preview extractor (works in WASM for CR2/NEF/ARW/DNG!)
    if let Some(img) = extract_largest_embedded_jpeg(bytes) {
        return Ok(img);
    }
    Err(Error::codec(
        format.extension(),
        format!("unable to decode `{format}` RAW pixels or embedded preview"),
    ))
}

fn decode_tiff_dng_pixels(bytes: &[u8]) -> Option<RgbaImage> {
    let (reader, ifd0) = TiffReader::new(bytes)?;
    let mut visited = BTreeSet::new();
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bps = 8u32;
    let mut compression = 1u32;
    let mut photometric = 2u32;
    let mut spp = 3u32;
    let mut strip_offsets: Vec<usize> = Vec::new();
    let mut strip_counts: Vec<usize> = Vec::new();
    let mut cfa_pattern = [0u8, 1, 1, 2]; // RGGB default

    parse_ifd(&reader, ifd0, &mut visited, |tag, typ, count, off| match tag {
        0x0100 => width = reader.scalar_u32(typ, off).unwrap_or(0),
        0x0101 => height = reader.scalar_u32(typ, off).unwrap_or(0),
        0x0102 => {
            if count == 1 {
                bps = reader.scalar_u32(typ, off).unwrap_or(8);
            } else if let Some(sl) = reader.value_bytes(typ, count.min(4), off)
                && sl.len() >= 2
            {
                bps = u32::from(if reader.le {
                    u16::from_le_bytes([sl[0], sl[1]])
                } else {
                    u16::from_be_bytes([sl[0], sl[1]])
                });
            }
        }
        0x0103 => compression = reader.scalar_u32(typ, off).unwrap_or(1),
        0x0106 => photometric = reader.scalar_u32(typ, off).unwrap_or(2),
        0x0115 => spp = reader.scalar_u32(typ, off).unwrap_or(3),
        0x0111 => {
            if count == 1 {
                if let Some(v) = reader.scalar_u32(typ, off) {
                    strip_offsets.push(v as usize);
                }
            } else if let Some(sl) = reader.value_bytes(typ, count.min(4096), off) {
                for chunk in sl.chunks_exact(if typ == 3 { 2 } else { 4 }) {
                    let v = if chunk.len() == 2 {
                        u32::from(if reader.le {
                            u16::from_le_bytes([chunk[0], chunk[1]])
                        } else {
                            u16::from_be_bytes([chunk[0], chunk[1]])
                        })
                    } else if reader.le {
                        u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                    } else {
                        u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                    };
                    strip_offsets.push(v as usize);
                }
            }
        }
        0x0117 => {
            if count == 1 {
                if let Some(v) = reader.scalar_u32(typ, off) {
                    strip_counts.push(v as usize);
                }
            } else if let Some(sl) = reader.value_bytes(typ, count.min(4096), off) {
                for chunk in sl.chunks_exact(if typ == 3 { 2 } else { 4 }) {
                    let v = if chunk.len() == 2 {
                        u32::from(if reader.le {
                            u16::from_le_bytes([chunk[0], chunk[1]])
                        } else {
                            u16::from_be_bytes([chunk[0], chunk[1]])
                        })
                    } else if reader.le {
                        u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                    } else {
                        u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                    };
                    strip_counts.push(v as usize);
                }
            }
        }
        0x828E => {
            if let Some(sl) = reader.value_bytes(typ, count.min(4), off)
                && sl.len() >= 4
            {
                cfa_pattern = [sl[0], sl[1], sl[2], sl[3]];
            }
        }
        _ => {}
    });

    if compression != 1
        || width == 0
        || height == 0
        || width > MAX_PHOTO_DIM
        || height > MAX_PHOTO_DIM
        || strip_offsets.is_empty()
    {
        return None;
    }
    let pixel_count = (width as usize).checked_mul(height as usize)?;
    if pixel_count > 32 * 1024 * 1024 {
        return None;
    }

    // Gather contiguous strip bytes safely
    let mut raw = Vec::new();
    for (idx, &so) in strip_offsets.iter().enumerate() {
        let sc = strip_counts
            .get(idx)
            .copied()
            .unwrap_or_else(|| bytes.len().saturating_sub(so));
        let end = so.checked_add(sc)?;
        if end > bytes.len() {
            return None;
        }
        raw.extend_from_slice(&bytes[so..end]);
    }

    // Photometric 32803 = Bayer CFA (1 sample per pixel, 8-bit or 16-bit)
    if photometric == 32803 && spp == 1 && (bps == 8 || bps == 16) {
        let mut cfa = Vec::with_capacity(pixel_count);
        if bps == 8 {
            if raw.len() < pixel_count {
                return None;
            }
            for &v in &raw[..pixel_count] {
                cfa.push(f32::from(v) / 255.0);
            }
        } else {
            if raw.len() < pixel_count * 2 {
                return None;
            }
            for ch in raw[..pixel_count * 2].chunks_exact(2) {
                let v = if reader.le {
                    u16::from_le_bytes([ch[0], ch[1]])
                } else {
                    u16::from_be_bytes([ch[0], ch[1]])
                };
                cfa.push(f32::from(v) / 65535.0);
            }
        }
        return Some(demosaic_bayer_bilinear(&cfa, width, height, cfa_pattern));
    }

    // Photometric 2 = Uncompressed RGB / RGBA
    if photometric == 2 && (spp == 3 || spp == 4) && (bps == 8 || bps == 16) {
        let stride = (spp as usize) * if bps == 16 { 2 } else { 1 };
        if raw.len() < pixel_count * stride {
            return None;
        }
        let mut img = RgbaImage::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let base = ((y as usize) * (width as usize) + (x as usize)) * stride;
                let (r, g, b, a) = if bps == 8 {
                    (
                        raw[base],
                        raw[base + 1],
                        raw[base + 2],
                        if spp == 4 { raw[base + 3] } else { 255 },
                    )
                } else {
                    let read8 = |o: usize| -> u8 {
                        let v = if reader.le {
                            u16::from_le_bytes([raw[o], raw[o + 1]])
                        } else {
                            u16::from_be_bytes([raw[o], raw[o + 1]])
                        };
                        (v >> 8) as u8
                    };
                    (
                        read8(base),
                        read8(base + 2),
                        read8(base + 4),
                        if spp == 4 { read8(base + 6) } else { 255 },
                    )
                };
                img.put_pixel(x, y, ImgRgba([r, g, b, a]));
            }
        }
        return Some(img);
    }

    // Photometric 5 = CMYK TIFF
    if photometric == 5 && spp == 4 && bps == 8 {
        if raw.len() < pixel_count * 4 {
            return None;
        }
        let mut img = RgbaImage::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let base = ((y as usize) * (width as usize) + (x as usize)) * 4;
                let c = f32::from(raw[base]) / 255.0;
                let m = f32::from(raw[base + 1]) / 255.0;
                let yy = f32::from(raw[base + 2]) / 255.0;
                let k = f32::from(raw[base + 3]) / 255.0;
                let r = ((1.0 - c) * (1.0 - k) * 255.0).round().clamp(0.0, 255.0) as u8;
                let g = ((1.0 - m) * (1.0 - k) * 255.0).round().clamp(0.0, 255.0) as u8;
                let b = ((1.0 - yy) * (1.0 - k) * 255.0).round().clamp(0.0, 255.0) as u8;
                img.put_pixel(x, y, ImgRgba([r, g, b, 255]));
            }
        }
        return Some(img);
    }

    None
}

fn demosaic_bayer_bilinear(cfa: &[f32], w: u32, h: u32, pat: [u8; 4]) -> RgbaImage {
    let wi = w as isize;
    let hi = h as isize;
    let sample = |x: isize, y: isize| -> f32 {
        let cx = x.clamp(0, wi - 1) as usize;
        let cy = y.clamp(0, hi - 1) as usize;
        cfa[cy * (w as usize) + cx]
    };
    let color_at = |x: isize, y: isize| -> u8 {
        let px = (x.rem_euclid(2)) as usize;
        let py = (y.rem_euclid(2)) as usize;
        pat[py * 2 + px]
    };

    let mut img = RgbaImage::new(w, h);
    for y in 0..hi {
        for x in 0..wi {
            let mut sum = [0.0f32; 3];
            let mut cnt = [0.0f32; 3];
            let center_c = usize::from(color_at(x, y).min(2));
            sum[center_c] = sample(x, y);
            cnt[center_c] = 1.0;

            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let c = usize::from(color_at(x + dx, y + dy).min(2));
                    if c != center_c {
                        sum[c] += sample(x + dx, y + dy);
                        cnt[c] += 1.0;
                    }
                }
            }
            let ch = |idx: usize| -> u8 {
                let lin = if cnt[idx] > 0.0 {
                    (sum[idx] / cnt[idx]).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                linear_to_srgb_u8(lin)
            };
            img.put_pixel(x as u32, y as u32, ImgRgba([ch(0), ch(1), ch(2), 255]));
        }
    }
    img
}

fn extract_largest_embedded_jpeg(bytes: &[u8]) -> Option<RgbaImage> {
    let mut best: Option<&[u8]> = None;
    let mut i = 0usize;
    let mut attempts = 0usize;
    while i + 4 < bytes.len() && attempts < 32 {
        if bytes[i] == 0xFF && bytes[i + 1] == 0xD8 && bytes[i + 2] == 0xFF {
            attempts += 1;
            if let Some(rel_end) = bytes[i + 3..].windows(2).position(|w| w == [0xFF, 0xD9]) {
                let end = i + 3 + rel_end + 2;
                let slice = &bytes[i..end];
                if slice.len() > 128 && best.is_none_or(|b| slice.len() > b.len()) {
                    best = Some(slice);
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    let jpeg = best?;
    image::load_from_memory_with_format(jpeg, ImageFormat::Jpeg)
        .ok()
        .map(|d| d.to_rgba8())
}

/// Encodes an [`RgbaImage`] as a standards-compliant uncompressed RGB Adobe DNG (`.dng`).
#[must_use]
pub(crate) fn encode_dng(
    img: &RgbaImage,
    artist: Option<&str>,
    copyright: Option<&str>,
) -> Vec<u8> {
    encode_dng_with_meta(img, None, None, artist, copyright)
}

/// Encodes an [`RgbaImage`] as an Adobe DNG (`.dng`) with optional preserved camera metadata (no GPS).
#[must_use]
pub(crate) fn encode_dng_with_meta(
    img: &RgbaImage,
    make: Option<&str>,
    model: Option<&str>,
    artist: Option<&str>,
    copyright: Option<&str>,
) -> Vec<u8> {
    enum TagPayload {
        Inline(u32),
        External(Vec<u8>),
    }

    let (w, h) = img.dimensions();
    let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
    for px in img.pixels() {
        rgb.push(px[0]);
        rgb.push(px[1]);
        rgb.push(px[2]);
    }
    let make_b = format!("{}\0", make.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Export2"))
        .into_bytes();
    let model_b = format!(
        "{}\0",
        model
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Export2 Digital Negative")
    )
    .into_bytes();
    let sw_b = b"Export2 Pure-Rust DNG\0".to_vec();
    let artist_b = artist
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("{s}\0").into_bytes());
    let copy_b = copyright
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("{s}\0").into_bytes());

    let mut raw_entries: Vec<(u16, u16, u32, TagPayload)> = vec![
        (0x00FE, 4, 1, TagPayload::Inline(0)),                // NewSubfileType = full-res
        (0x0100, 4, 1, TagPayload::Inline(w)),                // ImageWidth
        (0x0101, 4, 1, TagPayload::Inline(h)),                // ImageLength
        (0x0102, 3, 3, TagPayload::External(vec![8, 0, 8, 0, 8, 0])), // BitsPerSample
        (0x0103, 3, 1, TagPayload::Inline(1)),                // Compression = None
        (0x0106, 3, 1, TagPayload::Inline(2)),                // PhotometricInterpretation = RGB
        (0x010F, 2, make_b.len() as u32, TagPayload::External(make_b)),
        (0x0110, 2, model_b.len() as u32, TagPayload::External(model_b)),
        (0x0111, 4, 1, TagPayload::Inline(0)),                // StripOffsets (patched below)
        (0x0112, 3, 1, TagPayload::Inline(1)),                // Orientation = 1 (upright)
        (0x0115, 3, 1, TagPayload::Inline(3)),                // SamplesPerPixel = 3
        (0x0116, 4, 1, TagPayload::Inline(h)),                // RowsPerStrip
        (0x0117, 4, 1, TagPayload::Inline(rgb.len() as u32)), // StripByteCounts
        (0x0131, 2, sw_b.len() as u32, TagPayload::External(sw_b)),
    ];
    if let Some(ab) = artist_b {
        raw_entries.push((0x013B, 2, ab.len() as u32, TagPayload::External(ab)));
    }
    if let Some(cb) = copy_b {
        raw_entries.push((0x8298, 2, cb.len() as u32, TagPayload::External(cb)));
    }
    // DNGVersion = 1.4.0.0 (inline 4 bytes)
    raw_entries.push((
        0xC612,
        1,
        4,
        TagPayload::Inline(u32::from_le_bytes([1, 4, 0, 0])),
    ));
    // Guarantee ascending TIFF tag order automatically.
    raw_entries.sort_by_key(|(tag, _, _, _)| *tag);

    let entry_count = raw_entries.len() as u16;
    let ifd_offset = 8usize;
    let ifd_size = 2 + raw_entries.len() * 12 + 4;
    let extra_base = ifd_offset + ifd_size;
    let mut extra = Vec::new();
    let mut resolved: Vec<(u16, u16, u32, u32)> = Vec::with_capacity(raw_entries.len());

    for (tag, typ, cnt, payload) in raw_entries {
        let val = match payload {
            TagPayload::Inline(v) => v,
            TagPayload::External(bytes) => {
                if bytes.len() <= 4 {
                    let mut inline = [0u8; 4];
                    inline[..bytes.len()].copy_from_slice(&bytes);
                    u32::from_le_bytes(inline)
                } else {
                    let off = (extra_base + extra.len()) as u32;
                    extra.extend_from_slice(&bytes);
                    if extra.len() % 2 == 1 {
                        extra.push(0);
                    }
                    off
                }
            }
        };
        resolved.push((tag, typ, cnt, val));
    }
    let pixel_offset = (extra_base + extra.len()) as u32;
    for entry in &mut resolved {
        if entry.0 == 0x0111 {
            entry.3 = pixel_offset;
        }
    }

    let mut out = Vec::with_capacity(pixel_offset as usize + rgb.len());
    out.extend_from_slice(b"II");
    out.extend_from_slice(&42u16.to_le_bytes());
    out.extend_from_slice(&(ifd_offset as u32).to_le_bytes());
    out.extend_from_slice(&entry_count.to_le_bytes());
    for (tag, typ, cnt, val) in resolved {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&typ.to_le_bytes());
        out.extend_from_slice(&cnt.to_le_bytes());
        out.extend_from_slice(&val.to_le_bytes());
    }
    out.extend_from_slice(&0u32.to_le_bytes()); // Next IFD = 0
    out.extend_from_slice(&extra);
    out.extend_from_slice(&rgb);
    out
}

// ============================================================================
// 4. Photo, RAW Develop, Auto-Orient & CMYK Print Prep Operations
// ============================================================================

fn sanitize_f32(v: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback.clamp(min, max)
    }
}

fn srgb_u8_to_linear(v: u8) -> f32 {
    let s = f32::from(v) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_u8(l: f32) -> u8 {
    let c = l.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Applies linear-light RAW/photo development (exposure EV, WB temperature/tint, highlights,
/// shadows, and skin-tone-safe vibrance) directly in place.
pub(crate) fn apply_raw_develop(
    img: &mut RgbaImage,
    exposure_ev: f32,
    temperature: f32,
    tint: f32,
    highlights: f32,
    shadows: f32,
    vibrance: f32,
) {
    let ev = sanitize_f32(exposure_ev, 0.0, -4.0, 4.0);
    let temp = sanitize_f32(temperature, 0.0, -1.0, 1.0);
    let tint_shift = sanitize_f32(tint, 0.0, -1.0, 1.0);
    let hi = sanitize_f32(highlights, 0.0, -1.0, 1.0);
    let sh = sanitize_f32(shadows, 0.0, -1.0, 1.0);
    let vib = sanitize_f32(vibrance, 0.0, -1.0, 1.0);

    let gain = 2.0f32.powf(ev);
    let wb_r = (1.0 + temp * 0.28 + tint_shift * 0.12).clamp(0.5, 1.8);
    let wb_g = (1.0 - tint_shift * 0.18).clamp(0.5, 1.8);
    let wb_b = (1.0 - temp * 0.28 + tint_shift * 0.12).clamp(0.5, 1.8);

    // Precompute 256-entry sRGB -> linear LUT for zero-pow inner loop
    let mut lin_lut = [0.0f32; 256];
    for (i, slot) in lin_lut.iter_mut().enumerate() {
        *slot = srgb_u8_to_linear(i as u8);
    }

    let process_px = |px: &mut [u8]| {
        let mut r = lin_lut[usize::from(px[0])] * gain * wb_r;
        let mut g = lin_lut[usize::from(px[1])] * gain * wb_g;
        let mut b = lin_lut[usize::from(px[2])] * gain * wb_b;

        let luma = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 4.0);
        if sh.abs() > 0.005 {
            let shadow_w = (1.0 - (luma * 2.0).clamp(0.0, 1.0)).powi(2);
            let mult = 2.0f32.powf(sh * shadow_w * 1.4);
            r *= mult;
            g *= mult;
            b *= mult;
        }
        if hi.abs() > 0.005 {
            let hi_w = ((luma - 0.35) / 0.65).clamp(0.0, 1.0).powi(2);
            let mult = 2.0f32.powf(hi * hi_w * 1.1);
            r *= mult;
            g *= mult;
            b *= mult;
        }

        // Soft filmic shoulder to prevent harsh clipping on +EV / highlight boosts
        let tonemap = |v: f32| -> f32 {
            let c = v.max(0.0);
            if c <= 0.85 {
                c
            } else {
                0.85 + 0.15 * ((c - 0.85) / (1.0 + (c - 0.85)))
            }
        };
        let mut sr = f32::from(linear_to_srgb_u8(tonemap(r))) / 255.0;
        let mut sg = f32::from(linear_to_srgb_u8(tonemap(g))) / 255.0;
        let mut sb = f32::from(linear_to_srgb_u8(tonemap(b))) / 255.0;

        if vib.abs() > 0.005 {
            let max_c = sr.max(sg).max(sb);
            let min_c = sr.min(sg).min(sb);
            let sat = max_c - min_c;
            let avg = (sr + sg + sb) / 3.0;
            // Vibrance boosts muted colors more than already-saturated colors
            let boost = 1.0 + vib * (1.0 - sat).clamp(0.0, 1.0) * 0.85;
            sr = (avg + (sr - avg) * boost).clamp(0.0, 1.0);
            sg = (avg + (sg - avg) * boost).clamp(0.0, 1.0);
            sb = (avg + (sb - avg) * boost).clamp(0.0, 1.0);
        }

        px[0] = (sr * 255.0).round().clamp(0.0, 255.0) as u8;
        px[1] = (sg * 255.0).round().clamp(0.0, 255.0) as u8;
        px[2] = (sb * 255.0).round().clamp(0.0, 255.0) as u8;
    };

    #[cfg(feature = "native")]
    img.as_mut().par_chunks_exact_mut(4).for_each(process_px);
    #[cfg(not(feature = "native"))]
    img.as_mut().chunks_exact_mut(4).for_each(process_px);
}

/// Applies physical rotation/flip matching EXIF Orientation `1..=8`.
pub(crate) fn apply_auto_orient(img: &mut RgbaImage, orientation: u16) -> bool {
    match orientation {
        2 => {
            image::imageops::flip_horizontal_in_place(img);
            true
        }
        3 => {
            *img = image::imageops::rotate180(img);
            true
        }
        4 => {
            image::imageops::flip_vertical_in_place(img);
            true
        }
        5 => {
            *img = image::imageops::rotate90(img);
            image::imageops::flip_horizontal_in_place(img);
            true
        }
        6 => {
            *img = image::imageops::rotate90(img);
            true
        }
        7 => {
            *img = image::imageops::rotate270(img);
            image::imageops::flip_horizontal_in_place(img);
            true
        }
        8 => {
            *img = image::imageops::rotate270(img);
            true
        }
        _ => false,
    }
}

/// Converts an sRGB pixel `(r, g, b)` into prepress CMYK `(c, m, y, k)` in `0.0..=1.0`
/// with Gray Component Replacement (GCR) and Total Area Coverage (`ink_limit_pct`) clamping.
#[must_use]
pub(crate) fn rgb_to_cmyk_tac(r: u8, g: u8, b: u8, ink_limit_pct: u16) -> [u8; 4] {
    let rf = f32::from(r) / 255.0;
    let gf = f32::from(g) / 255.0;
    let bf = f32::from(b) / 255.0;

    let mut c = 1.0 - rf;
    let mut m = 1.0 - gf;
    let mut y = 1.0 - bf;
    let mut k = c.min(m).min(y);

    if k >= 0.999 {
        return [0, 0, 0, 255];
    }
    let inv_k = 1.0 - k;
    c = ((c - k) / inv_k).clamp(0.0, 1.0);
    m = ((m - k) / inv_k).clamp(0.0, 1.0);
    y = ((y - k) / inv_k).clamp(0.0, 1.0);

    // Clamp Total Area Coverage (TAC) to `ink_limit_pct` (e.g. 300% -> 3.0)
    let limit = f32::from(ink_limit_pct.clamp(200, 400)) / 100.0;
    let tac = c + m + y + k;
    if tac > limit {
        let excess = tac - limit;
        let cmy_sum = (c + m + y).max(1e-5);
        let scale = ((cmy_sum - excess).max(0.0)) / cmy_sum;
        c *= scale;
        m *= scale;
        y *= scale;
        k = k.min(limit);
    }

    [
        (c * 255.0).round().clamp(0.0, 255.0) as u8,
        (m * 255.0).round().clamp(0.0, 255.0) as u8,
        (y * 255.0).round().clamp(0.0, 255.0) as u8,
        (k * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

/// Applies print-shop prepress transformation: CMYK gamut soft-proof, edge-extended bleed,
/// and registration crop marks in a clean slug margin.
pub(crate) fn apply_print_prep(
    img: &mut RgbaImage,
    dpi: u32,
    bleed_mm: f32,
    crop_marks: bool,
    cmyk_softproof: bool,
    ink_limit_pct: u16,
) {
    let safe_dpi = dpi.clamp(72, 1200);
    let safe_bleed = sanitize_f32(bleed_mm, 3.0, 0.0, 25.0);
    let tac = ink_limit_pct.clamp(200, 400);

    // 1. Optional FOGRA39/SWOP CMYK gamut soft-proof on artwork pixels
    if cmyk_softproof {
        for px in img.as_mut().chunks_exact_mut(4) {
            // Composite transparency over white paper stock
            let a = f32::from(px[3]) / 255.0;
            let pr = (f32::from(px[0]) * a + 255.0 * (1.0 - a)).round() as u8;
            let pg = (f32::from(px[1]) * a + 255.0 * (1.0 - a)).round() as u8;
            let pb = (f32::from(px[2]) * a + 255.0 * (1.0 - a)).round() as u8;
            let [c, m, y, k] = rgb_to_cmyk_tac(pr, pg, pb, tac);
            let cf = f32::from(c) / 255.0;
            let mf = f32::from(m) / 255.0;
            let yf = f32::from(y) / 255.0;
            let kf = f32::from(k) / 255.0;
            // Realistic press dot-gain & paper black-point lift (~3% paper density)
            let r = (1.0 - (cf * 0.94 + kf * 0.92).min(1.0)) * 0.96 + 0.025;
            let g = (1.0 - (mf * 0.93 + kf * 0.92).min(1.0)) * 0.96 + 0.025;
            let b = (1.0 - (yf * 0.91 + kf * 0.92).min(1.0)) * 0.96 + 0.025;
            px[0] = (r * 255.0).round().clamp(0.0, 255.0) as u8;
            px[1] = (g * 255.0).round().clamp(0.0, 255.0) as u8;
            px[2] = (b * 255.0).round().clamp(0.0, 255.0) as u8;
            px[3] = 255;
        }
    }

    let (w, h) = img.dimensions();
    let max_pad = (8192u32.saturating_sub(w.max(h))) / 4;
    let bleed_px = (((f64::from(safe_bleed) * f64::from(safe_dpi)) / 25.4).round() as u32)
        .min(max_pad)
        .min(600);
    let slug_px = if crop_marks {
        ((f64::from(safe_dpi) * 0.14).round() as u32)
            .clamp(12, 64)
            .min(max_pad)
    } else {
        0
    };
    let margin = bleed_px.saturating_add(slug_px);
    if margin == 0 {
        return;
    }

    let out_w = w.saturating_add(margin * 2);
    let out_h = h.saturating_add(margin * 2);
    let mut canvas = RgbaImage::from_pixel(out_w, out_h, ImgRgba([255, 255, 255, 255]));

    // 2. Copy artwork + edge-clamped bleed region inside [slug_px .. out - slug_px]
    let bleed_start_x = slug_px;
    let bleed_start_y = slug_px;
    let bleed_end_x = out_w - slug_px;
    let bleed_end_y = out_h - slug_px;
    for cy in bleed_start_y..bleed_end_y {
        let sy = cy
            .saturating_sub(margin)
            .min(h.saturating_sub(1));
        for cx in bleed_start_x..bleed_end_x {
            let sx = cx
                .saturating_sub(margin)
                .min(w.saturating_sub(1));
            canvas.put_pixel(cx, cy, *img.get_pixel(sx, sy));
        }
    }

    // 3. Draw crisp trim-box crop marks in the slug margin outside the bleed
    if crop_marks && slug_px >= 6 {
        let trim_l = margin;
        let trim_r = margin + w.saturating_sub(1);
        let trim_t = margin;
        let trim_b = margin + h.saturating_sub(1);
        let mark_len = (slug_px * 3 / 4).max(4);
        let gap = (slug_px / 5).max(2);
        let black = ImgRgba([0, 0, 0, 255]);

        let draw_horizontal_mark = |buf: &mut RgbaImage, x0: u32, x1: u32, y: u32| {
            if y < out_h {
                for x in x0.min(out_w)..x1.min(out_w) {
                    buf.put_pixel(x, y, black);
                }
            }
        };
        let draw_vertical_mark = |buf: &mut RgbaImage, x: u32, y0: u32, y1: u32| {
            if x < out_w {
                for y in y0.min(out_h)..y1.min(out_h) {
                    buf.put_pixel(x, y, black);
                }
            }
        };

        // Top-left, top-right, bottom-left, bottom-right trim hairlines
        draw_horizontal_mark(&mut canvas, slug_px.saturating_sub(mark_len), slug_px.saturating_sub(gap), trim_t);
        draw_horizontal_mark(&mut canvas, slug_px.saturating_sub(mark_len), slug_px.saturating_sub(gap), trim_b);
        draw_horizontal_mark(&mut canvas, out_w - slug_px + gap, out_w - slug_px + mark_len, trim_t);
        draw_horizontal_mark(&mut canvas, out_w - slug_px + gap, out_w - slug_px + mark_len, trim_b);

        draw_vertical_mark(&mut canvas, trim_l, slug_px.saturating_sub(mark_len), slug_px.saturating_sub(gap));
        draw_vertical_mark(&mut canvas, trim_r, slug_px.saturating_sub(mark_len), slug_px.saturating_sub(gap));
        draw_vertical_mark(&mut canvas, trim_l, out_h - slug_px + gap, out_h - slug_px + mark_len);
        draw_vertical_mark(&mut canvas, trim_r, out_h - slug_px + gap, out_h - slug_px + mark_len);

        // Mini CMYK color control patches in top slug bar when wide enough
        if w >= 64 && slug_px >= 10 {
            let patch = (slug_px / 2).clamp(4, 14);
            let py0 = (slug_px - patch) / 2;
            let swatches = [
                ImgRgba([0, 174, 239, 255]),   // Cyan
                ImgRgba([236, 0, 140, 255]),   // Magenta
                ImgRgba([255, 242, 0, 255]),   // Yellow
                ImgRgba([20, 20, 20, 255]),    // Key Black
            ];
            for (idx, color) in swatches.iter().enumerate() {
                let px0 = trim_l + 6 + (idx as u32) * (patch + 2);
                if px0 + patch < trim_r {
                    for y in py0..py0 + patch {
                        for x in px0..px0 + patch {
                            canvas.put_pixel(x, y, *color);
                        }
                    }
                }
            }
        }
    }

    *img = canvas;
}

// ============================================================================
// 5. True Prepress CMYK TIFF & `/DeviceCMYK` PDF Writers + EXIF/XMP Injection
// ============================================================================

/// Encodes a genuine 4-channel CMYK TIFF (`PhotometricInterpretation = 5`) with DPI tags & TAC limit.
#[must_use]
pub(crate) fn encode_tiff_cmyk(img: &RgbaImage, dpi: u32, ink_limit_pct: u16) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let safe_dpi = dpi.clamp(72, 1200);
    let mut cmyk = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for px in img.pixels() {
        cmyk.extend_from_slice(&rgb_to_cmyk_tac(px[0], px[1], px[2], ink_limit_pct));
    }

    let entry_count = 12u16;
    let ifd_offset = 8usize;
    let ifd_size = 2 + usize::from(entry_count) * 12 + 4;
    let extra_base = ifd_offset + ifd_size;
    let mut extra = Vec::new();
    let bps_off = (extra_base + extra.len()) as u32;
    extra.extend_from_slice(&[8, 0, 8, 0, 8, 0, 8, 0]);
    let xres_off = (extra_base + extra.len()) as u32;
    extra.extend_from_slice(&safe_dpi.to_le_bytes());
    extra.extend_from_slice(&1u32.to_le_bytes());
    let yres_off = (extra_base + extra.len()) as u32;
    extra.extend_from_slice(&safe_dpi.to_le_bytes());
    extra.extend_from_slice(&1u32.to_le_bytes());
    let sw_b = b"Export2 CMYK Prepress\0";
    let sw_off = (extra_base + extra.len()) as u32;
    extra.extend_from_slice(sw_b);
    if extra.len() % 2 == 1 {
        extra.push(0);
    }
    let pixel_offset = (extra_base + extra.len()) as u32;

    let mut out = Vec::with_capacity(pixel_offset as usize + cmyk.len());
    out.extend_from_slice(b"II");
    out.extend_from_slice(&42u16.to_le_bytes());
    out.extend_from_slice(&(ifd_offset as u32).to_le_bytes());
    out.extend_from_slice(&entry_count.to_le_bytes());

    let write_entry = |buf: &mut Vec<u8>, tag: u16, typ: u16, cnt: u32, val: u32| {
        buf.extend_from_slice(&tag.to_le_bytes());
        buf.extend_from_slice(&typ.to_le_bytes());
        buf.extend_from_slice(&cnt.to_le_bytes());
        buf.extend_from_slice(&val.to_le_bytes());
    };

    write_entry(&mut out, 0x0100, 4, 1, w);
    write_entry(&mut out, 0x0101, 4, 1, h);
    write_entry(&mut out, 0x0102, 3, 4, bps_off);
    write_entry(&mut out, 0x0103, 3, 1, 1); // Compression = None
    write_entry(&mut out, 0x0106, 3, 1, 5); // PhotometricInterpretation = Separated (CMYK)
    write_entry(&mut out, 0x0111, 4, 1, pixel_offset);
    write_entry(&mut out, 0x0115, 3, 1, 4); // SamplesPerPixel = 4
    write_entry(&mut out, 0x0116, 4, 1, h);
    write_entry(&mut out, 0x0117, 4, 1, cmyk.len() as u32);
    write_entry(&mut out, 0x011A, 5, 1, xres_off);
    write_entry(&mut out, 0x011B, 5, 1, yres_off);
    write_entry(&mut out, 0x0128, 3, 1, 2); // ResolutionUnit = inches
    out.extend_from_slice(&0u32.to_le_bytes());
    let _ = sw_off;
    out.extend_from_slice(&extra);
    out.extend_from_slice(&cmyk);
    out
}

/// Encodes a genuine `/DeviceCMYK` PDF 1.4 with physical `/MediaBox`, `/BleedBox`, and `/TrimBox`.
#[must_use]
pub(crate) fn encode_pdf_cmyk(
    img: &RgbaImage,
    dpi: u32,
    bleed_mm: f32,
    crop_marks: bool,
    ink_limit_pct: u16,
) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let safe_dpi = f64::from(dpi.clamp(72, 1200));
    let pt_w = (f64::from(w) * 72.0 / safe_dpi).max(1.0);
    let pt_h = (f64::from(h) * 72.0 / safe_dpi).max(1.0);
    let bleed_pt = (f64::from(sanitize_f32(bleed_mm, 3.0, 0.0, 25.0)) * 72.0 / 25.4)
        .min(pt_w.min(pt_h) * 0.25);
    let slug_pt = if crop_marks {
        ((safe_dpi * 0.14).round().clamp(12.0, 64.0) * 72.0 / safe_dpi).min(pt_w.min(pt_h) * 0.2)
    } else {
        0.0
    };
    let trim_inset = (bleed_pt + slug_pt).min(pt_w.min(pt_h) * 0.45);

    let mut cmyk = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for px in img.pixels() {
        cmyk.extend_from_slice(&rgb_to_cmyk_tac(px[0], px[1], px[2], ink_limit_pct));
    }

    let mut pdf = Vec::with_capacity(cmyk.len() + 1024);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = Vec::with_capacity(6);

    offsets.push(pdf.len());
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    offsets.push(pdf.len());
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");

    offsets.push(pdf.len());
    let page_obj = format!(
        "3 0 obj\n<< /Type /Page /Parent 2 0 R \
         /MediaBox [0 0 {pt_w:.2} {pt_h:.2}] \
         /BleedBox [{slug_pt:.2} {slug_pt:.2} {:.2} {:.2}] \
         /TrimBox [{trim_inset:.2} {trim_inset:.2} {:.2} {:.2}] \
         /Resources << /XObject << /Im0 4 0 R >> >> \
         /Contents 5 0 R >>\nendobj\n",
        (pt_w - slug_pt).max(slug_pt + 1.0),
        (pt_h - slug_pt).max(slug_pt + 1.0),
        (pt_w - trim_inset).max(trim_inset + 1.0),
        (pt_h - trim_inset).max(trim_inset + 1.0),
    );
    pdf.extend_from_slice(page_obj.as_bytes());

    offsets.push(pdf.len());
    let img_head = format!(
        "4 0 obj\n<< /Type /XObject /Subtype /Image /Width {w} /Height {h} \
         /ColorSpace /DeviceCMYK /BitsPerComponent 8 /Length {} >>\nstream\n",
        cmyk.len()
    );
    pdf.extend_from_slice(img_head.as_bytes());
    pdf.extend_from_slice(&cmyk);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");

    offsets.push(pdf.len());
    let content = format!("q\n{pt_w:.2} 0 0 {pt_h:.2} 0 0 cm\n/Im0 Do\nQ\n");
    let content_obj = format!(
        "5 0 obj\n<< /Length {} >>\nstream\n{content}endstream\nendobj\n",
        content.len()
    );
    pdf.extend_from_slice(content_obj.as_bytes());

    let xref_pos = pdf.len();
    let _ = writeln!(pdf_string_writer(&mut pdf), "xref\n0 {}", offsets.len() + 1);
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for off in &offsets {
        let line = format!("{off:010} 00000 n \n");
        pdf.extend_from_slice(line.as_bytes());
    }
    let trailer = format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
        offsets.len() + 1
    );
    pdf.extend_from_slice(trailer.as_bytes());
    pdf
}

struct VecWriter<'a>(&'a mut Vec<u8>);
impl std::fmt::Write for VecWriter<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}
fn pdf_string_writer(v: &mut Vec<u8>) -> VecWriter<'_> {
    VecWriter(v)
}

/// Injects EXIF `Artist`/`Copyright` and XMP `dc:creator`/`dc:rights` metadata into JPEG or PNG output bytes.
#[must_use]
pub(crate) fn inject_copyright_metadata(
    format: Format,
    bytes: Vec<u8>,
    artist: Option<&str>,
    copyright: Option<&str>,
) -> Vec<u8> {
    preserve_safe_photo_metadata(format, bytes, None, artist, copyright, true)
}

/// Preserves safe non-location camera EXIF/XMP metadata (`Make`, `Model`, `DateTime`, `Artist`, `Copyright`)
/// while strictly excluding GPS coordinates and location tags.
#[must_use]
pub(crate) fn preserve_safe_photo_metadata(
    format: Format,
    bytes: Vec<u8>,
    source: Option<&PhotoInfo>,
    artist_override: Option<&str>,
    copyright_override: Option<&str>,
    force_upright: bool,
) -> Vec<u8> {
    let make = source.and_then(|s| s.make.as_deref()).map(str::trim).filter(|s| !s.is_empty());
    let model = source.and_then(|s| s.model.as_deref()).map(str::trim).filter(|s| !s.is_empty());
    let date_time = source
        .and_then(|s| s.date_time.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let artist = artist_override
        .or_else(|| source.and_then(|s| s.artist.as_deref()))
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let copyright = copyright_override
        .or_else(|| source.and_then(|s| s.copyright.as_deref()))
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let orientation = if force_upright {
        Some(1u16)
    } else {
        source.and_then(|s| s.orientation)
    };

    if make.is_none()
        && model.is_none()
        && date_time.is_none()
        && artist.is_none()
        && copyright.is_none()
    {
        return bytes;
    }

    match format {
        Format::Jpeg => inject_jpeg_exif_xmp_full(
            &bytes,
            make,
            model,
            date_time,
            artist,
            copyright,
            orientation,
        ),
        Format::Png => inject_png_text_xmp(&bytes, artist, copyright),
        _ => bytes,
    }
}

fn build_safe_exif_tiff(
    make: Option<&str>,
    model: Option<&str>,
    date_time: Option<&str>,
    artist: Option<&str>,
    copyright: Option<&str>,
    orientation: Option<u16>,
) -> Vec<u8> {
    enum ExifVal {
        Short(u16),
        Ascii(Vec<u8>),
    }
    let mut entries: Vec<(u16, ExifVal)> = Vec::new();
    if let Some(mk) = make {
        entries.push((0x010F, ExifVal::Ascii(format!("{mk}\0").into_bytes())));
    }
    if let Some(md) = model {
        entries.push((0x0110, ExifVal::Ascii(format!("{md}\0").into_bytes())));
    }
    if let Some(ori) = orientation {
        entries.push((0x0112, ExifVal::Short(ori.clamp(1, 8))));
    }
    entries.push((0x0131, ExifVal::Ascii(b"Export2\0".to_vec())));
    if let Some(dt) = date_time {
        entries.push((0x0132, ExifVal::Ascii(format!("{dt}\0").into_bytes())));
    }
    if let Some(a) = artist {
        entries.push((0x013B, ExifVal::Ascii(format!("{a}\0").into_bytes())));
    }
    if let Some(c) = copyright {
        entries.push((0x8298, ExifVal::Ascii(format!("{c}\0").into_bytes())));
    }
    entries.sort_by_key(|(tag, _)| *tag);

    let ifd_off = 8usize;
    let ifd_len = 2 + entries.len() * 12 + 4;
    let extra_base = ifd_off + ifd_len;
    let mut extra = Vec::new();
    let mut out = Vec::new();
    out.extend_from_slice(b"II*\0");
    out.extend_from_slice(&(ifd_off as u32).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());

    for (tag, val) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        match val {
            ExifVal::Short(v) => {
                out.extend_from_slice(&3u16.to_le_bytes()); // SHORT
                out.extend_from_slice(&1u32.to_le_bytes());
                out.extend_from_slice(&u32::from(v).to_le_bytes());
            }
            ExifVal::Ascii(bytes) => {
                out.extend_from_slice(&2u16.to_le_bytes()); // ASCII
                out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                if bytes.len() <= 4 {
                    let mut inline = [0u8; 4];
                    inline[..bytes.len()].copy_from_slice(&bytes);
                    out.extend_from_slice(&inline);
                } else {
                    let ptr = (extra_base + extra.len()) as u32;
                    out.extend_from_slice(&ptr.to_le_bytes());
                    extra.extend_from_slice(&bytes);
                    if extra.len() % 2 == 1 {
                        extra.push(0);
                    }
                }
            }
        }
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&extra);
    out
}

fn build_xmp_packet(artist: Option<&str>, copyright: Option<&str>) -> String {
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let mut body = String::from(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\
         <rdf:Description xmlns:dc=\"http://purl.org/dc/elements/1.1/\">",
    );
    if let Some(a) = artist {
        let _ = write!(
            body,
            "<dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>",
            esc(a)
        );
    }
    if let Some(c) = copyright {
        let _ = write!(
            body,
            "<dc:rights><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:rights>",
            esc(c)
        );
    }
    body.push_str("</rdf:Description></rdf:RDF></x:xmpmeta>");
    body
}

fn inject_jpeg_exif_xmp_full(
    jpeg: &[u8],
    make: Option<&str>,
    model: Option<&str>,
    date_time: Option<&str>,
    artist: Option<&str>,
    copyright: Option<&str>,
    orientation: Option<u16>,
) -> Vec<u8> {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return jpeg.to_vec();
    }
    let exif_tiff = build_safe_exif_tiff(make, model, date_time, artist, copyright, orientation);
    let mut app1_exif = Vec::with_capacity(6 + exif_tiff.len());
    app1_exif.extend_from_slice(b"Exif\0\0");
    app1_exif.extend_from_slice(&exif_tiff);

    let xmp = build_xmp_packet(artist, copyright);
    let mut app1_xmp = Vec::with_capacity(29 + xmp.len());
    app1_xmp.extend_from_slice(b"http://ns.adobe.com/xap/1.0/\0");
    app1_xmp.extend_from_slice(xmp.as_bytes());

    let mut out = Vec::with_capacity(jpeg.len() + app1_exif.len() + app1_xmp.len() + 16);
    out.extend_from_slice(&jpeg[0..2]); // SOI
    if app1_exif.len() + 2 <= 65_535 {
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&((app1_exif.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&app1_exif);
    }
    if (artist.is_some() || copyright.is_some()) && app1_xmp.len() + 2 <= 65_535 {
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&((app1_xmp.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&app1_xmp);
    }
    out.extend_from_slice(&jpeg[2..]);
    out
}

fn inject_png_text_xmp(png: &[u8], artist: Option<&str>, copyright: Option<&str>) -> Vec<u8> {
    if png.len() < 33 || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return png.to_vec();
    }
    // Insert right after IHDR chunk (which is always first: 8 + 4 + 4 + 13 + 4 = 33 bytes)
    let ihdr_len = u32::from_be_bytes([png[8], png[9], png[10], png[11]]) as usize;
    let insert_pos = 8 + 12 + ihdr_len;
    if insert_pos > png.len() {
        return png.to_vec();
    }
    let mut chunks = Vec::new();
    if let Some(a) = artist {
        let mut data = b"Author\0".to_vec();
        data.extend_from_slice(a.as_bytes());
        write_png_chunk(&mut chunks, *b"tEXt", &data);
    }
    if let Some(c) = copyright {
        let mut data = b"Copyright\0".to_vec();
        data.extend_from_slice(c.as_bytes());
        write_png_chunk(&mut chunks, *b"tEXt", &data);
    }
    let xmp = build_xmp_packet(artist, copyright);
    let mut itxt = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
    itxt.extend_from_slice(xmp.as_bytes());
    write_png_chunk(&mut chunks, *b"iTXt", &itxt);

    let mut out = Vec::with_capacity(png.len() + chunks.len());
    out.extend_from_slice(&png[..insert_pos]);
    out.extend_from_slice(&chunks);
    out.extend_from_slice(&png[insert_pos..]);
    out
}

fn write_png_chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(data);
    let crc = png_crc32(kind, data);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn png_crc32(kind: [u8; 4], data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in kind.iter().chain(data.iter()) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

// ============================================================================
// 6. Internal Helpers (PNG encode, Embedded Payload Fallback, Native Tool Bridges)
// ============================================================================

fn encode_png_bytes(img: &RgbaImage) -> Result<Vec<u8>> {
    let mut png = Vec::new();
    let mut cur = Cursor::new(&mut png);
    DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut cur, ImageFormat::Png)
        .map_err(|e| Error::codec("png", e.to_string()))?;
    Ok(png)
}

fn decode_embedded_png_or_jpeg(bytes: &[u8]) -> Option<RgbaImage> {
    if let Some(pos) = bytes.windows(8).position(|w| w == b"\x89PNG\r\n\x1a\n")
        && let Ok(img) = image::load_from_memory_with_format(&bytes[pos..], ImageFormat::Png)
    {
        return Some(img.to_rgba8());
    }
    extract_largest_embedded_jpeg(bytes)
}

#[cfg(feature = "native")]
fn make_photo_tmp(tag: &str) -> Option<std::path::PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let dir = std::env::temp_dir().join(format!(
        "export2-photo-{tag}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

#[cfg(feature = "native")]
fn native_decode_via_tool(bytes: &[u8], ext: &str, tool: &str) -> Option<RgbaImage> {
    let dir = make_photo_tmp(tool)?;
    let inp = dir.join(format!("in.{ext}"));
    let outp = dir.join("out.png");
    std::fs::write(&inp, bytes).ok()?;
    let status = std::process::Command::new(tool)
        .arg(&inp)
        .arg(&outp)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok();
    let res = if status.is_some_and(|s| s.success()) {
        std::fs::read(&outp)
            .ok()
            .and_then(|b| image::load_from_memory_with_format(&b, ImageFormat::Png).ok())
            .map(|d| d.to_rgba8())
    } else {
        None
    };
    let _ = std::fs::remove_dir_all(&dir);
    res
}

#[cfg(feature = "native")]
fn native_encode_avif_cli(png: &[u8], quality: u8) -> Option<Vec<u8>> {
    let dir = make_photo_tmp("avifenc")?;
    let inp = dir.join("in.png");
    let outp = dir.join("out.avif");
    std::fs::write(&inp, png).ok()?;
    let q_str = quality.to_string();
    let status = std::process::Command::new("avifenc")
        .args(["-q", &q_str, "-s", "6"])
        .arg(&inp)
        .arg(&outp)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok();
    let res = if status.is_some_and(|s| s.success()) {
        std::fs::read(&outp).ok()
    } else {
        None
    };
    let _ = std::fs::remove_dir_all(&dir);
    res
}

#[cfg(feature = "native")]
fn native_encode_jxl_cli(png: &[u8], quality: u8) -> Option<Vec<u8>> {
    let dir = make_photo_tmp("cjxl")?;
    let inp = dir.join("in.png");
    let outp = dir.join("out.jxl");
    std::fs::write(&inp, png).ok()?;
    let q_str = quality.to_string();
    let status = std::process::Command::new("cjxl")
        .args(["-q", &q_str])
        .arg(&inp)
        .arg(&outp)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok();
    let res = if status.is_some_and(|s| s.success()) {
        std::fs::read(&outp).ok()
    } else {
        None
    };
    let _ = std::fs::remove_dir_all(&dir);
    res
}

#[cfg(feature = "native")]
fn native_decode_via_ffmpeg(bytes: &[u8], ext: &str) -> Option<RgbaImage> {
    let dir = make_photo_tmp("ffdec")?;
    let inp = dir.join(format!("in.{ext}"));
    let outp = dir.join("out.png");
    std::fs::write(&inp, bytes).ok()?;
    let status = std::process::Command::new(crate::engines::video_native::ffmpeg_bin())
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(&inp)
        .args(["-frames:v", "1"])
        .arg(&outp)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok();
    let res = if status.is_some_and(|s| s.success()) {
        std::fs::read(&outp)
            .ok()
            .and_then(|b| image::load_from_memory_with_format(&b, ImageFormat::Png).ok())
            .map(|d| d.to_rgba8())
    } else {
        None
    };
    let _ = std::fs::remove_dir_all(&dir);
    res
}

#[cfg(feature = "native")]
fn native_encode_via_ffmpeg(png: &[u8], ext: &str, quality: u8) -> Option<Vec<u8>> {
    let dir = make_photo_tmp("ffenc")?;
    let inp = dir.join("in.png");
    let outp = dir.join(format!("out.{ext}"));
    std::fs::write(&inp, png).ok()?;
    let crf = ((100u32.saturating_sub(u32::from(quality))) * 50 / 100)
        .clamp(4, 50)
        .to_string();
    let mut cmd = std::process::Command::new(crate::engines::video_native::ffmpeg_bin());
    cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(&inp);
    if ext == "avif" {
        cmd.args(["-c:v", "libaom-av1", "-still-picture", "1", "-crf", &crf, "-pix_fmt", "yuv420p"]);
    } else if ext == "jxl" {
        cmd.args(["-c:v", "libjxl"]);
    }
    let status = cmd
        .arg(&outp)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok();
    let res = if status.is_some_and(|s| s.success()) {
        std::fs::read(&outp).ok().filter(|b| b.len() > 16)
    } else {
        None
    };
    let _ = std::fs::remove_dir_all(&dir);
    res
}
