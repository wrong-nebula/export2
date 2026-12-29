//! Raster image engine (PNG, JPEG, WebP, GIF).

use std::collections::{BTreeMap, VecDeque};
use std::io::Cursor;

use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, ImageEncoder as _, ImageFormat, RgbaImage};
#[cfg(feature = "native")]
use rayon::prelude::*;

use crate::color::{ColorShifter, Rgba};
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::AssetInspection;
use crate::recipe::{Anchor, AspectFrameMode, Operation, ResizeMode};

/// Decodes raster image bytes into an [`RgbaImage`].
pub(crate) fn decode_rgba(bytes: &[u8], format: Format) -> Result<RgbaImage> {
    match format {
        Format::Ico => return decode_png_in_ico(bytes),
        Format::Icns => return decode_png_in_icns(bytes),
        Format::Tga => return decode_tga(bytes),
        Format::Tiff => return decode_tiff(bytes),
        Format::Bmp
        | Format::Qoi
        | Format::Ppm
        | Format::Hdr
        | Format::Dds
        | Format::Ktx2
        | Format::Apng => return crate::engines::raster_pro::decode_extended_raster(format, bytes),
        Format::Exr | Format::Pcx | Format::Fits => {
            return crate::engines::raster_vfx::decode_vfx_raster(format, bytes);
        }
        Format::Ff => return crate::engines::formats_ext::decode_farbfeld(bytes),
        Format::Pgm => return crate::engines::formats_ext::decode_pgm(bytes),
        Format::Pbm => return crate::engines::formats_ext::decode_pbm(bytes),
        Format::Xbm => return crate::engines::formats_ext::decode_xbm(bytes),
        Format::Xpm => return crate::engines::formats_ext::decode_xpm(bytes),
        Format::Sgi => return crate::engines::formats_ext::decode_sgi(bytes),
        Format::Ras => return crate::engines::formats_ext::decode_ras(bytes),
        Format::Cur => return crate::engines::formats_ext::decode_cur(bytes),
        Format::Heic | Format::Jp2 => {
            return crate::engines::formats_ext::decode_apple_raster(format, bytes);
        }
        Format::Avif => return crate::engines::photo::decode_avif(bytes),
        Format::Jxl => return crate::engines::photo::decode_jxl(bytes),
        Format::Dng | Format::Cr2 | Format::Nef | Format::Arw => {
            return crate::engines::photo::decode_camera_raw(format, bytes);
        }
        _ => {}
    }
    let img_fmt = to_image_format(format)?;
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), img_fmt);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader
        .decode()
        .map_err(|err| Error::codec(format.extension(), err.to_string()))?;
    Ok(decoded.to_rgba8())
}

/// Encodes an [`RgbaImage`] into the requested raster [`Format`], PDF, or traced SVG.
pub(crate) fn encode_rgba(img: &RgbaImage, format: Format, quality: Option<u8>) -> Result<Vec<u8>> {
    match format {
        Format::Png => {
            let mut out = Vec::new();
            image::codecs::png::PngEncoder::new(&mut out)
                .write_image(img.as_raw(), img.width(), img.height(), ExtendedColorType::Rgba8)
                .map_err(|err| Error::codec("png", err.to_string()))?;
            Ok(out)
        }
        Format::Jpeg => {
            let raw = img.as_raw();
            let mut rgb = Vec::with_capacity((raw.len() / 4) * 3);
            for px in raw.chunks_exact(4) {
                rgb.push(px[0]);
                rgb.push(px[1]);
                rgb.push(px[2]);
            }
            let q = quality.unwrap_or(88).clamp(1, 100);
            let mut out = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, q)
                .write_image(&rgb, img.width(), img.height(), ExtendedColorType::Rgb8)
                .map_err(|err| Error::codec("jpeg", err.to_string()))?;
            Ok(out)
        }
        Format::Webp => {
            let mut out = Vec::new();
            image::codecs::webp::WebPEncoder::new_lossless(&mut out)
                .write_image(img.as_raw(), img.width(), img.height(), ExtendedColorType::Rgba8)
                .map_err(|err| Error::codec("webp", err.to_string()))?;
            Ok(out)
        }
        Format::Gif => {
            let mut out = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(img.clone())
                .write_to(&mut out, ImageFormat::Gif)
                .map_err(|err| Error::codec("gif", err.to_string()))?;
            Ok(out.into_inner())
        }
        Format::Ico => encode_png_in_ico(img),
        Format::Icns => encode_png_in_icns(img),
        Format::Tga => Ok(encode_tga(img)),
        Format::Tiff => Ok(encode_tiff(img)),
        Format::Pdf => encode_pdf(img, quality),
        Format::Svg => Ok(raster_to_svg(img).into_bytes()),
        Format::Bmp
        | Format::Qoi
        | Format::Ppm
        | Format::Hdr
        | Format::Dds
        | Format::Ktx2
        | Format::Eps
        | Format::Apng => crate::engines::raster_pro::encode_extended_raster(img, format),
        Format::Exr
        | Format::Pcx
        | Format::Fits
        | Format::Ascii
        | Format::Ansi
        | Format::Html
        | Format::Smil => crate::engines::raster_vfx::encode_vfx_raster(img, format),
        Format::Ff => Ok(crate::engines::formats_ext::encode_farbfeld(img)),
        Format::Pgm => Ok(crate::engines::formats_ext::encode_pgm(img)),
        Format::Pbm => Ok(crate::engines::formats_ext::encode_pbm(img)),
        Format::Xbm => Ok(crate::engines::formats_ext::encode_xbm(img, "export2").into_bytes()),
        Format::Xpm => Ok(crate::engines::formats_ext::encode_xpm(img).into_bytes()),
        Format::Sgi => Ok(crate::engines::formats_ext::encode_sgi(img)),
        Format::Ras => Ok(crate::engines::formats_ext::encode_ras(img)),
        Format::Cur => crate::engines::formats_ext::encode_cur(img),
        Format::Heic | Format::Jp2 => crate::engines::formats_ext::encode_apple_raster(format, img),
        Format::Avif => crate::engines::photo::encode_avif(img, quality),
        Format::Jxl => crate::engines::photo::encode_jxl(img, quality),
        Format::Dng => Ok(crate::engines::photo::encode_dng(img, None, None)),
        Format::Ps => crate::engines::formats_ext::encode_postscript(img),
        other => Err(Error::UnsupportedConversion {
            from: "raster".to_owned(),
            to: other.to_string(),
        }),
    }
}

fn encode_png_in_icns(img: &RgbaImage) -> Result<Vec<u8>> {
    // Emit a multi-resolution macOS .icns bundle (512px if source > 256, plus 256px and 128px).
    let mut entries: Vec<([u8; 4], u32)> = Vec::new();
    if img.width().max(img.height()) > 256 {
        entries.push((*b"ic09", 512));
    }
    entries.push((*b"ic08", 256));
    entries.push((*b"ic07", 128));

    let mut chunks: Vec<([u8; 4], Vec<u8>)> = Vec::with_capacity(entries.len());
    let mut body_len = 0usize;
    for (tag, side) in entries {
        let square = pad_image(img, side, side, None, 0);
        let png = encode_rgba(&square, Format::Png, None)?;
        body_len += 8 + png.len();
        chunks.push((tag, png));
    }

    let total_len = (8 + body_len) as u32;
    let mut out = Vec::with_capacity(total_len as usize);
    out.extend_from_slice(b"icns");
    out.extend_from_slice(&total_len.to_be_bytes());
    for (tag, png) in chunks {
        let chunk_len = (8 + png.len()) as u32;
        out.extend_from_slice(&tag);
        out.extend_from_slice(&chunk_len.to_be_bytes());
        out.extend_from_slice(&png);
    }
    Ok(out)
}

fn decode_png_in_icns(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 16 || !bytes.starts_with(b"icns") {
        return Err(Error::codec("icns", "invalid ICNS header"));
    }
    let mut cursor = 8usize;
    while bytes.len().saturating_sub(cursor) >= 8 {
        let len = u32::from_be_bytes([
            bytes[cursor + 4],
            bytes[cursor + 5],
            bytes[cursor + 6],
            bytes[cursor + 7],
        ]) as usize;
        let Some(end) = cursor.checked_add(len) else {
            break;
        };
        if len < 8 || end > bytes.len() {
            break;
        }
        let payload = &bytes[cursor + 8..end];
        if payload.starts_with(b"\x89PNG\r\n\x1a\n") {
            return decode_rgba(payload, Format::Png);
        }
        cursor = end;
    }
    Err(Error::codec(
        "icns",
        "only PNG-embedded ICNS chunks (ic07/ic08/ic09/ic10) are supported",
    ))
}

fn encode_png_in_ico(img: &RgbaImage) -> Result<Vec<u8>> {
    // Pack multi-resolution PNG frames inside one ICO bundle (largest first so decode picks sharpest).
    let max_side = img.width().max(img.height()).clamp(16, 256);
    let mut sizes: Vec<u32> = [256u32, 128, 64, 32, 16]
        .into_iter()
        .filter(|&s| s <= max_side)
        .collect();
    if sizes.is_empty() {
        sizes.push(max_side);
    }

    let mut frames: Vec<(u32, Vec<u8>)> = Vec::with_capacity(sizes.len());
    for side in sizes {
        let sq = pad_image(img, side, side, None, 0);
        frames.push((side, encode_rgba(&sq, Format::Png, None)?));
    }

    let header_len = 6 + frames.len() * 16;
    let total_payload: usize = frames.iter().map(|(_, b)| b.len()).sum();
    let mut ico = Vec::with_capacity(header_len + total_payload);
    ico.extend_from_slice(&[0x00, 0x00, 0x01, 0x00]);
    ico.extend_from_slice(&(frames.len() as u16).to_le_bytes());

    let mut offset = header_len as u32;
    for (side, png) in &frames {
        let dim_byte = if *side >= 256 { 0u8 } else { *side as u8 };
        ico.push(dim_byte);
        ico.push(dim_byte);
        ico.push(0);
        ico.push(0);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset = offset.saturating_add(png.len() as u32);
    }
    for (_, png) in frames {
        ico.extend_from_slice(&png);
    }
    Ok(ico)
}

fn encode_tga(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let mut out = Vec::with_capacity(18 + (w as usize) * (h as usize) * 4 + 26);
    // 18-byte uncompressed true-color 32-bit BGRA header, top-left origin (descriptor 0x28).
    out.extend_from_slice(&[0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    out.push(32);
    out.push(0x28);
    for px in img.pixels() {
        out.push(px[2]);
        out.push(px[1]);
        out.push(px[0]);
        out.push(px[3]);
    }
    // TGA 2.0 footer for reliable magic detection.
    out.extend_from_slice(&[0u8; 8]);
    out.extend_from_slice(b"TRUEVISION-XFILE.\0");
    out
}

fn decode_tga(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 18 {
        return Err(Error::codec("tga", "truncated TGA header"));
    }
    let id_len = usize::from(bytes[0]);
    let img_type = bytes[2];
    let width = u32::from(u16::from_le_bytes([bytes[12], bytes[13]]));
    let height = u32::from(u16::from_le_bytes([bytes[14], bytes[15]]));
    let bpp = bytes[16];
    let desc = bytes[17];
    if img_type != 2 || !matches!(bpp, 24 | 32) || width == 0 || height == 0 {
        return Err(Error::codec(
            "tga",
            "only uncompressed 24/32-bit true-color TGA is supported",
        ));
    }
    let bpp_bytes = usize::from(bpp / 8);
    let start = 18 + id_len;
    let needed = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(bpp_bytes))
        .ok_or_else(|| Error::codec("tga", "dimensions overflow"))?;
    let data = bytes
        .get(start..start.saturating_add(needed))
        .ok_or_else(|| Error::codec("tga", "truncated TGA pixel buffer"))?;
    let top_origin = (desc & 0x20) != 0;
    let mut out = RgbaImage::new(width, height);
    for y in 0..height {
        let dst_y = if top_origin { y } else { height - 1 - y };
        for x in 0..width {
            let idx = ((y as usize) * (width as usize) + (x as usize)) * bpp_bytes;
            let blue = data[idx];
            let green = data[idx + 1];
            let red = data[idx + 2];
            let alpha = if bpp_bytes == 4 { data[idx + 3] } else { 255 };
            out.put_pixel(x, dst_y, image::Rgba([red, green, blue, alpha]));
        }
    }
    Ok(out)
}

fn encode_tiff(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let pixels = img.as_raw();
    let bps_offset = 8u32;
    let pixel_offset = 16u32;
    let ifd_offset = pixel_offset + pixels.len() as u32;
    let mut out = Vec::with_capacity(ifd_offset as usize + 160);
    // Little-endian TIFF header ("II", 42, IFD offset).
    out.extend_from_slice(b"II");
    out.extend_from_slice(&42u16.to_le_bytes());
    out.extend_from_slice(&ifd_offset.to_le_bytes());
    // BitsPerSample array: [8, 8, 8, 8] (8 bytes at offset 8).
    for _ in 0..4 {
        out.extend_from_slice(&8u16.to_le_bytes());
    }
    // Raw RGBA strip at offset 16.
    out.extend_from_slice(pixels);

    // 10-entry baseline IFD (sorted ascending by tag ID).
    let push_tag = |buf: &mut Vec<u8>, tag: u16, ty: u16, count: u32, val: u32| {
        buf.extend_from_slice(&tag.to_le_bytes());
        buf.extend_from_slice(&ty.to_le_bytes());
        buf.extend_from_slice(&count.to_le_bytes());
        buf.extend_from_slice(&val.to_le_bytes());
    };
    out.extend_from_slice(&10u16.to_le_bytes());
    push_tag(&mut out, 256, 4, 1, w); // ImageWidth
    push_tag(&mut out, 257, 4, 1, h); // ImageLength
    push_tag(&mut out, 258, 3, 4, bps_offset); // BitsPerSample
    push_tag(&mut out, 259, 3, 1, 1); // Compression = None
    push_tag(&mut out, 262, 3, 1, 2); // PhotometricInterpretation = RGB
    push_tag(&mut out, 273, 4, 1, pixel_offset); // StripOffsets
    push_tag(&mut out, 277, 3, 1, 4); // SamplesPerPixel = 4
    push_tag(&mut out, 278, 4, 1, h); // RowsPerStrip
    push_tag(&mut out, 279, 4, 1, pixels.len() as u32); // StripByteCounts
    push_tag(&mut out, 338, 3, 1, 2); // ExtraSamples = Unassociated Alpha
    out.extend_from_slice(&0u32.to_le_bytes()); // Next IFD = 0
    out
}

fn decode_tiff(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 16 {
        return Err(Error::codec("tiff", "truncated TIFF header"));
    }
    let le = match &bytes[0..4] {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return Err(Error::codec("tiff", "invalid TIFF byte order header")),
    };
    let rd16 = |off: usize| -> Result<u16> {
        let s = bytes
            .get(off..off.saturating_add(2))
            .ok_or_else(|| Error::codec("tiff", "unexpected EOF"))?;
        Ok(if le {
            u16::from_le_bytes([s[0], s[1]])
        } else {
            u16::from_be_bytes([s[0], s[1]])
        })
    };
    let rd32 = |off: usize| -> Result<u32> {
        let s = bytes
            .get(off..off.saturating_add(4))
            .ok_or_else(|| Error::codec("tiff", "unexpected EOF"))?;
        Ok(if le {
            u32::from_le_bytes([s[0], s[1], s[2], s[3]])
        } else {
            u32::from_be_bytes([s[0], s[1], s[2], s[3]])
        })
    };

    let ifd = rd32(4)? as usize;
    let count = usize::from(rd16(ifd)?);
    let (mut w, mut h, mut spp, mut compression, mut photometric, mut strip_off, mut strip_len) =
        (0u32, 0u32, 4u32, 1u32, 2u32, 0usize, 0usize);
    for i in 0..count {
        let e = ifd + 2 + i * 12;
        let tag = rd16(e)?;
        let ty = rd16(e + 2)?;
        let val = if ty == 3 {
            u32::from(rd16(e + 8)?)
        } else {
            rd32(e + 8)?
        };
        match tag {
            256 => w = val,
            257 => h = val,
            259 => compression = val,
            262 => photometric = val,
            273 => strip_off = val as usize,
            277 => spp = val,
            279 => strip_len = val as usize,
            _ => {}
        }
    }
    if photometric == 5 || compression != 1 || !matches!(spp, 3 | 4) {
        if let Ok(decoded) = crate::engines::photo::decode_camera_raw(Format::Tiff, bytes) {
            return Ok(decoded);
        }
    }
    if compression != 1 || w == 0 || h == 0 || !matches!(spp, 3 | 4) {
        return Err(Error::codec(
            "tiff",
            "only uncompressed 8-bit RGB/RGBA/CMYK baseline TIFF is supported",
        ));
    }
    let needed = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(spp as usize))
        .ok_or_else(|| Error::codec("tiff", "dimensions overflow"))?;
    let available = strip_len.min(bytes.len().saturating_sub(strip_off));
    if available < needed {
        return Err(Error::codec("tiff", "truncated TIFF pixel strip"));
    }
    let strip = &bytes[strip_off..strip_off + needed];
    if spp == 4 {
        RgbaImage::from_raw(w, h, strip.to_vec())
            .ok_or_else(|| Error::codec("tiff", "invalid RGBA buffer dimensions"))
    } else {
        let mut out = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let i = ((y as usize) * (w as usize) + (x as usize)) * 3;
                out.put_pixel(x, y, image::Rgba([strip[i], strip[i + 1], strip[i + 2], 255]));
            }
        }
        Ok(out)
    }
}

fn encode_pdf(img: &RgbaImage, quality: Option<u8>) -> Result<Vec<u8>> {
    // Flatten transparent pixels onto clean white before DCT JPEG embedding inside PDF 1.4.
    let mut flat = img.clone();
    for px in flat.pixels_mut() {
        let a = f32::from(px[3]) / 255.0;
        px[0] = (f32::from(px[0]) * a + 255.0 * (1.0 - a)).round() as u8;
        px[1] = (f32::from(px[1]) * a + 255.0 * (1.0 - a)).round() as u8;
        px[2] = (f32::from(px[2]) * a + 255.0 * (1.0 - a)).round() as u8;
        px[3] = 255;
    }
    let jpeg = encode_rgba(&flat, Format::Jpeg, Some(quality.unwrap_or(92)))?;
    let (w, h) = flat.dimensions();
    let max_pt = 595.0f32;
    let scale = (max_pt / (w.max(h).max(1) as f32)).min(1.0);
    let pw = ((w as f32) * scale).max(1.0);
    let ph = ((h as f32) * scale).max(1.0);

    let mut pdf = Vec::with_capacity(jpeg.len() + 1024);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = Vec::with_capacity(6);

    offsets.push(pdf.len());
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    offsets.push(pdf.len());
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");

    offsets.push(pdf.len());
    pdf.extend_from_slice(
        format!(
            "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.2} {ph:.2}] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>\nendobj\n"
        )
        .as_bytes(),
    );

    offsets.push(pdf.len());
    pdf.extend_from_slice(
        format!(
            "4 0 obj\n<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            jpeg.len()
        )
        .as_bytes(),
    );
    pdf.extend_from_slice(&jpeg);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");

    let content = format!("q\n{pw:.2} 0 0 {ph:.2} 0 0 cm\n/Im0 Do\nQ\n");
    offsets.push(pdf.len());
    pdf.extend_from_slice(
        format!(
            "5 0 obj\n<< /Length {} >>\nstream\n{content}endstream\nendobj\n",
            content.len()
        )
        .as_bytes(),
    );

    let xref_pos = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for off in offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n"
        )
        .as_bytes(),
    );
    Ok(pdf)
}

fn decode_png_in_ico(bytes: &[u8]) -> Result<RgbaImage> {
    if bytes.len() < 22 || !bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Err(Error::codec("ico", "invalid ICO header"));
    }
    let count = usize::from(u16::from_le_bytes([bytes[4], bytes[5]]));
    for idx in 0..count {
        let entry = 6 + idx * 16;
        if entry + 16 > bytes.len() {
            break;
        }
        let size = u32::from_le_bytes([
            bytes[entry + 8],
            bytes[entry + 9],
            bytes[entry + 10],
            bytes[entry + 11],
        ]) as usize;
        let offset = u32::from_le_bytes([
            bytes[entry + 12],
            bytes[entry + 13],
            bytes[entry + 14],
            bytes[entry + 15],
        ]) as usize;
        if let Some(payload) = bytes.get(offset..offset.saturating_add(size))
            && payload.starts_with(b"\x89PNG\r\n\x1a\n")
        {
            return decode_rgba(payload, Format::Png);
        }
    }
    Err(Error::codec(
        "ico",
        "only PNG-encoded ICO payloads are supported",
    ))
}

/// Builds an [`AssetInspection`] directly from an already-decoded [`RgbaImage`].
pub(crate) fn inspect_rgba(img: &RgbaImage, format: Format, byte_size: usize) -> AssetInspection {
    let (width, height) = img.dimensions();
    let colors = sample_dominant_colors(img, 8);

    AssetInspection {
        format,
        kind: MediaKind::Raster,
        byte_size,
        width: Some(width),
        height: Some(height),
        layers: Vec::new(),
        colors,
        animation: None,
        scene3d: None,
        video: None,
        subtitle: None,
        photo: None,
        document: None,
        data: None,
        localization: None,
        geo: None,
        bio: None,
        cad: None,
        music: None,
        archive: None,
        web: None,
        log: None,
        security: None,
        network: None,
        devops: None,
        finance: None,
        academic: None,
        ml: None,
        med: None,
        game: None,
        telemetry: None,
        export_targets: format.export_targets().to_vec(),
    }
}

/// Inspects a raster image for dimensions, dominant palette colors, and EXIF/ICC/XMP metadata.
pub(crate) fn inspect(bytes: &[u8], format: Format) -> Result<AssetInspection> {
    let img = decode_rgba(bytes, format)?;
    let mut info = inspect_rgba(&img, format, bytes.len());
    info.photo = crate::engines::photo::inspect_photo_metadata(format, bytes);
    Ok(info)
}

/// Executes raster operations on an already-decoded [`RgbaImage`] in place and encodes to `target_format`.
pub(crate) fn process_rgba(
    img: &mut RgbaImage,
    source_format: Format,
    target_format: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    if !target_format.is_raster()
        && !matches!(
            target_format,
            Format::Svg
                | Format::Pdf
                | Format::Eps
                | Format::Ps
                | Format::Ascii
                | Format::Ansi
                | Format::Html
                | Format::Smil
                | Format::Gcode
        )
    {
        return Err(Error::UnsupportedConversion {
            from: source_format.to_string(),
            to: target_format.to_string(),
        });
    }
    let mut log = apply_ops_to_image(img, ops);
    if target_format == Format::Gcode {
        let traced = raster_to_svg(img);
        log.push("trace raster -> svg -> gcode toolpath".to_owned());
        return Ok((crate::engines::spatial_fab::encode_gcode_from_svg(&traced), log));
    }
    if target_format == Format::Svg {
        log.push(format!("trace raster {}x{} -> svg", img.width(), img.height()));
    }
    let encoded = encode_rgba_with_ops(img, target_format, ops, quality, &mut log)?;
    Ok((encoded, log))
}

/// Executes raster operations and encodes to `target_format` (including traced SVG).
pub(crate) fn process(
    bytes: &[u8],
    source_format: Format,
    target_format: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut img = decode_rgba(bytes, source_format)?;
    process_rgba(&mut img, source_format, target_format, ops, quality)
}

/// Encodes `img` honoring [`Operation::TargetSize`], CMYK [`Operation::PrintPrep`], and [`Operation::CopyrightTag`].
pub(crate) fn encode_rgba_with_ops(
    img: &RgbaImage,
    target_format: Format,
    ops: &[Operation],
    quality: Option<u8>,
    log: &mut Vec<String>,
) -> Result<Vec<u8>> {
    let print_cmyk = ops.iter().rev().find_map(|op| match op {
        Operation::PrintPrep {
            dpi,
            bleed_mm,
            crop_marks,
            cmyk_softproof: true,
            ink_limit_pct,
        } => Some((*dpi, *bleed_mm, *crop_marks, *ink_limit_pct)),
        _ => None,
    });
    let copyright_tag = ops.iter().rev().find_map(|op| match op {
        Operation::CopyrightTag { artist, copyright } => {
            Some((artist.as_deref(), copyright.as_deref()))
        }
        _ => None,
    });
    let target_budget = ops.iter().rev().find_map(|op| match op {
        Operation::TargetSize {
            max_kb,
            min_quality,
        } => Some((*max_kb, *min_quality)),
        _ => None,
    });

    let mut out = if let Some((max_kb, min_q)) = target_budget {
        let (bytes_out, note) =
            encode_under_budget(img, target_format, quality, max_kb, min_q)?;
        log.push(note);
        bytes_out
    } else if let Some((dpi, _bleed_mm, _crop_marks, ink_limit_pct)) = print_cmyk
        && target_format == Format::Tiff
    {
        log.push(format!(
            "encode 4-channel CMYK TIFF ({dpi} DPI, TAC {ink_limit_pct}%)"
        ));
        crate::engines::photo::encode_tiff_cmyk(img, dpi, ink_limit_pct)
    } else if let Some((dpi, bleed_mm, crop_marks, ink_limit_pct)) = print_cmyk
        && target_format == Format::Pdf
    {
        log.push(format!(
            "encode /DeviceCMYK prepress PDF ({dpi} DPI, bleed {bleed_mm:.1}mm)"
        ));
        crate::engines::photo::encode_pdf_cmyk(img, dpi, bleed_mm, crop_marks, ink_limit_pct)
    } else if let Some((artist, copyright)) = copyright_tag
        && target_format == Format::Dng
    {
        crate::engines::photo::encode_dng(img, artist, copyright)
    } else {
        encode_rgba(img, target_format, quality)?
    };

    let has_strip_gps_only = ops.iter().any(|o| matches!(o, Operation::StripGps))
        && !ops.iter().any(|o| matches!(o, Operation::StripMetadata));
    if !has_strip_gps_only
        && let Some((artist, copyright)) = copyright_tag
        && matches!(target_format, Format::Jpeg | Format::Png)
    {
        out = crate::engines::photo::inject_copyright_metadata(
            target_format,
            out,
            artist,
            copyright,
        );
    }

    Ok(out)
}

/// Applies all raster-compatible operations to an in-memory [`RgbaImage`].
#[expect(
    clippy::too_many_lines,
    reason = "single dispatch switch over all Operation variants"
)]
pub(crate) fn apply_ops_to_image(img: &mut RgbaImage, ops: &[Operation]) -> Vec<String> {
    let mut log = Vec::new();
    for op in ops {
        match op {
            Operation::Recolor {
                from,
                to,
                tolerance,
                ..
            } => {
                let shifter = ColorShifter::new(*from, *to, *tolerance);
                let raw = img.as_mut();
                #[cfg(feature = "native")]
                let changed: usize = raw
                    .par_chunks_exact_mut(4 * 4096)
                    .map(|chunk| {
                        let mut local = 0usize;
                        for px in chunk.chunks_exact_mut(4) {
                            let cur = Rgba::new(px[0], px[1], px[2], px[3]);
                            let next = shifter.shift(cur);
                            if next != cur {
                                px[0] = next.r;
                                px[1] = next.g;
                                px[2] = next.b;
                                px[3] = next.a;
                                local += 1;
                            }
                        }
                        local
                    })
                    .sum::<usize>()
                    + {
                        let rem = raw.len() % (4 * 4096);
                        let start = raw.len() - rem;
                        let mut local = 0usize;
                        for px in raw[start..].chunks_exact_mut(4) {
                            let cur = Rgba::new(px[0], px[1], px[2], px[3]);
                            let next = shifter.shift(cur);
                            if next != cur {
                                px[0] = next.r;
                                px[1] = next.g;
                                px[2] = next.b;
                                px[3] = next.a;
                                local += 1;
                            }
                        }
                        local
                    };
                #[cfg(not(feature = "native"))]
                let changed: usize = {
                    let mut local = 0usize;
                    for px in raw.chunks_exact_mut(4) {
                        let cur = Rgba::new(px[0], px[1], px[2], px[3]);
                        let next = shifter.shift(cur);
                        if next != cur {
                            px[0] = next.r;
                            px[1] = next.g;
                            px[2] = next.b;
                            px[3] = next.a;
                            local += 1;
                        }
                    }
                    local
                };
                log.push(format!("recolor {from} -> {to} ({changed} px)"));
            }
            Operation::RecolorMap {
                pairs, tolerance, ..
            } => {
                let shifters: Vec<ColorShifter> = pairs
                    .iter()
                    .map(|swap| ColorShifter::new(swap.from, swap.to, *tolerance))
                    .collect();
                let raw = img.as_mut();
                let apply_chunk = |chunk: &mut [u8]| -> usize {
                    let mut local = 0usize;
                    for px in chunk.chunks_exact_mut(4) {
                        let cur = Rgba::new(px[0], px[1], px[2], px[3]);
                        for shifter in &shifters {
                            let next = shifter.shift(cur);
                            if next != cur {
                                px[0] = next.r;
                                px[1] = next.g;
                                px[2] = next.b;
                                px[3] = next.a;
                                local += 1;
                                break;
                            }
                        }
                    }
                    local
                };
                #[cfg(feature = "native")]
                let changed: usize = {
                    let rem = raw.len() % (4 * 4096);
                    let split = raw.len() - rem;
                    let (head, tail) = raw.split_at_mut(split);
                    head.par_chunks_exact_mut(4 * 4096)
                        .map(apply_chunk)
                        .sum::<usize>()
                        + apply_chunk(tail)
                };
                #[cfg(not(feature = "native"))]
                let changed: usize = apply_chunk(raw);
                log.push(format!(
                    "recolor-map ({} rules, {changed} px)",
                    pairs.len()
                ));
            }
            Operation::Resize {
                width,
                height,
                mode,
            } => {
                if let Some((w, h)) = resolve_resize(img.width(), img.height(), *width, *height) {
                    *img = resize_image(img, w, h, *mode);
                    log.push(format!("resize -> {w}x{h} ({mode:?})"));
                }
            }
            Operation::Pad {
                width,
                height,
                background,
                margin,
            } => {
                *img = pad_image(img, *width, *height, *background, *margin);
                log.push(format!("pad -> {width}x{height} (margin {margin}px)"));
            }
            Operation::Trim { tolerance } => {
                let before = (img.width(), img.height());
                *img = trim_image(img, *tolerance);
                let after = (img.width(), img.height());
                log.push(format!(
                    "trim {}x{} -> {}x{}",
                    before.0, before.1, after.0, after.1
                ));
            }
            Operation::RemoveBg {
                tolerance,
                feather,
                background,
            } => {
                let cleared = remove_background(img, *tolerance, *feather, *background);
                log.push(format!(
                    "remove-bg (tol={tolerance}, feather={feather}, {cleared} px cleared)"
                ));
            }
            Operation::Composite {
                overlay_path,
                anchor,
                scale,
                opacity,
                margin,
            } => {
                if let Ok(applied) =
                    composite_from_path(img, overlay_path, *anchor, *scale, *opacity, *margin)
                    && applied
                {
                    log.push(format!("composite `{overlay_path}` ({anchor:?})"));
                }
            }
            Operation::Grayscale => {
                let apply_gray = |chunk: &mut [u8]| {
                    for px in chunk.chunks_exact_mut(4) {
                        let luma = (0.2126 * f32::from(px[0])
                            + 0.7152 * f32::from(px[1])
                            + 0.0722 * f32::from(px[2]))
                        .round() as u8;
                        px[0] = luma;
                        px[1] = luma;
                        px[2] = luma;
                    }
                };
                let raw = img.as_mut();
                #[cfg(feature = "native")]
                if raw.len() >= 262_144 {
                    raw.par_chunks_mut(4 * 4096).for_each(apply_gray);
                } else {
                    apply_gray(raw);
                }
                #[cfg(not(feature = "native"))]
                apply_gray(raw);
                log.push("grayscale".to_owned());
            }
            Operation::Invert => {
                for px in img.as_mut().chunks_exact_mut(4) {
                    px[0] = 255 - px[0];
                    px[1] = 255 - px[1];
                    px[2] = 255 - px[2];
                }
                log.push("invert".to_owned());
            }
            Operation::AdjustColor {
                brightness,
                contrast,
                saturation,
                hue_rotate,
                blur,
            } => {
                adjust_color_image(img, *brightness, *contrast, *saturation, *hue_rotate, *blur);
                log.push(format!(
                    "adjust-color (b={brightness:+.2}, c={contrast:+.2}, s={saturation:+.2}, h={hue_rotate:+.0}, blur={blur:.1})"
                ));
            }
            Operation::Duotone { shadow, highlight } => {
                let sr = f32::from(shadow.r);
                let sg = f32::from(shadow.g);
                let sb = f32::from(shadow.b);
                let dr = f32::from(highlight.r) - sr;
                let dg = f32::from(highlight.g) - sg;
                let db = f32::from(highlight.b) - sb;
                let apply_duo = |chunk: &mut [u8]| {
                    for px in chunk.chunks_exact_mut(4) {
                        let t = (0.2126 * f32::from(px[0])
                            + 0.7152 * f32::from(px[1])
                            + 0.0722 * f32::from(px[2]))
                            / 255.0;
                        px[0] = (sr + dr * t).round() as u8;
                        px[1] = (sg + dg * t).round() as u8;
                        px[2] = (sb + db * t).round() as u8;
                    }
                };
                let raw = img.as_mut();
                #[cfg(feature = "native")]
                if raw.len() >= 262_144 {
                    raw.par_chunks_mut(4 * 4096).for_each(apply_duo);
                } else {
                    apply_duo(raw);
                }
                #[cfg(not(feature = "native"))]
                apply_duo(raw);
                log.push(format!("duotone {shadow} -> {highlight}"));
            }
            Operation::AspectFrame {
                ratio_w,
                ratio_h,
                width,
                mode,
                background,
            } => {
                let target_w = (*width).clamp(16, 4096);
                let target_h =
                    ((u64::from(target_w) * u64::from(*ratio_h)) / u64::from((*ratio_w).max(1)))
                        .clamp(16, 4096) as u32;
                let mut used_vision = false;
                if *mode == AspectFrameMode::SmartCrop
                    && let Ok(src_png) = encode_rgba(img, Format::Png, None)
                    && let Ok(cropped_png) =
                        crate::macos::vision_smart_crop_png(&src_png, *ratio_w, *ratio_h, target_w)
                    && let Ok(decoded) = decode_rgba(&cropped_png, Format::Png)
                {
                    *img = decoded;
                    used_vision = true;
                }
                if !used_vision {
                    *img = aspect_frame_image(img, target_w, target_h, *mode, *background);
                }
                log.push(format!(
                    "aspect-frame {ratio_w}:{ratio_h} -> {target_w}x{target_h} ({mode:?}{})",
                    if used_vision { ", Apple Vision" } else { "" }
                ));
            }
            Operation::Stamp {
                text,
                anchor,
                color,
                opacity,
                scale,
            } => {
                let resolved = text.replace("{width}x{height}", &format!("{}x{}", img.width(), img.height()));
                stamp_text(img, &resolved, *anchor, *color, *opacity, *scale);
                log.push(format!("stamp `{resolved}` ({anchor:?})"));
            }
            Operation::Lut3d {
                preset,
                cube_data,
                intensity,
            } => {
                let applied = apply_lut3d(img, preset, cube_data.as_deref(), *intensity);
                log.push(format!("lut-3d `{applied}` ({:.0}%)", intensity * 100.0));
            }
            Operation::TargetSize { max_kb, .. } => {
                log.push(format!("target-size <= {max_kb} KB"));
            }
            Operation::StripMetadata => {
                log.push("strip-metadata (clean re-encode)".to_owned());
            }
            Operation::RawDevelop {
                exposure_ev,
                temperature,
                tint,
                highlights,
                shadows,
                vibrance,
            } => {
                crate::engines::photo::apply_raw_develop(
                    img,
                    *exposure_ev,
                    *temperature,
                    *tint,
                    *highlights,
                    *shadows,
                    *vibrance,
                );
                log.push(format!(
                    "raw-develop (ev={exposure_ev:+.2}, temp={temperature:+.2}, tint={tint:+.2}, hi={highlights:+.2}, sh={shadows:+.2}, vib={vibrance:+.2})"
                ));
            }
            Operation::StripGps => {
                log.push("strip-gps (GPS & location tags removed on re-encode)".to_owned());
            }
            Operation::PrintPrep {
                dpi,
                bleed_mm,
                crop_marks,
                cmyk_softproof,
                ink_limit_pct,
            } => {
                crate::engines::photo::apply_print_prep(
                    img,
                    *dpi,
                    *bleed_mm,
                    *crop_marks,
                    *cmyk_softproof,
                    *ink_limit_pct,
                );
                log.push(format!(
                    "print-prep ({dpi} DPI, bleed={bleed_mm:.1}mm, crop_marks={crop_marks}, cmyk={cmyk_softproof}, tac={ink_limit_pct}%)"
                ));
            }
            Operation::CopyrightTag { artist, copyright } => {
                log.push(format!(
                    "copyright-tag (artist={}, copyright={})",
                    artist.as_deref().unwrap_or("-"),
                    copyright.as_deref().unwrap_or("-")
                ));
            }
            Operation::Tonemap { mode, exposure } => {
                crate::engines::raster_pro::apply_tonemap(img, *mode, *exposure);
                log.push(format!("tonemap {mode:?} (ev={exposure:+.1})"));
            }
            Operation::NormalMap { strength, invert_y } => {
                *img = crate::engines::raster_pro::apply_normal_map(img, *strength, *invert_y);
                log.push(format!("normal-map (strength={strength:.1}, invert_y={invert_y})"));
            }
            Operation::ChannelPack { mode } => {
                crate::engines::raster_pro::apply_channel_pack(img, *mode);
                log.push(format!("channel-pack ({mode:?})"));
            }
            Operation::TileSeamless { blend_pct } => {
                *img = crate::engines::raster_pro::apply_tile_seamless(img, *blend_pct);
                log.push(format!("tile-seamless (blend={:.0}%)", blend_pct * 100.0));
            }
            Operation::Dither { mode, colors } => {
                crate::engines::raster_pro::apply_dither(img, *mode, *colors);
                log.push(format!("dither {mode:?} ({colors} levels)"));
            }
            Operation::Pixelate { block_size } => {
                *img = crate::engines::raster_pro::apply_pixelate(img, *block_size);
                log.push(format!("pixelate ({block_size}px blocks)"));
            }
            Operation::Halftone { cell_size } => {
                *img = crate::engines::raster_pro::apply_halftone(img, *cell_size);
                log.push(format!("halftone ({cell_size}px screen)"));
            }
            Operation::QrStamp {
                data,
                anchor,
                scale,
            } => {
                crate::engines::raster_pro::apply_qr_stamp(img, data, *anchor, *scale);
                log.push(format!("qr-stamp `{data}` ({anchor:?})"));
            }
            Operation::VisionCutout => {
                if let Ok(src_png) = encode_rgba(img, Format::Png, None)
                    && let Ok(cut_png) = crate::macos::vision_cutout_png(&src_png)
                    && let Ok(decoded) = decode_rgba(&cut_png, Format::Png)
                {
                    *img = decoded;
                    log.push("vision-cutout (Apple Vision ANE foreground mask)".to_owned());
                } else {
                    let cleared = remove_background(img, 28, 14, None);
                    log.push(format!(
                        "vision-cutout (edge fallback, {cleared} px cleared)"
                    ));
                }
            }
            Operation::VisionRedact {
                faces,
                text,
                blur_radius,
            } => {
                if let Ok(src_png) = encode_rgba(img, Format::Png, None)
                    && let Ok(out_png) =
                        crate::macos::vision_redact_png(&src_png, *faces, *text, *blur_radius)
                    && let Ok(decoded) = decode_rgba(&out_png, Format::Png)
                {
                    *img = decoded;
                    log.push(format!(
                        "vision-redact (Apple Vision faces={faces}, text={text})"
                    ));
                } else {
                    log.push("vision-redact (requires macOS Apple Vision helper)".to_owned());
                }
            }
            Operation::VisionDeskew => {
                if let Ok(src_png) = encode_rgba(img, Format::Png, None)
                    && let Ok(out_png) = crate::macos::vision_deskew_png(&src_png)
                    && let Ok(decoded) = decode_rgba(&out_png, Format::Png)
                {
                    *img = decoded;
                    log.push("vision-deskew (Apple Vision document rectification)".to_owned());
                } else {
                    *img = trim_image(img, 8);
                    log.push("vision-deskew (trim fallback)".to_owned());
                }
            }
            Operation::CoreMl { model, compute } => {
                if let Ok(src_png) = encode_rgba(img, Format::Png, None)
                    && let Ok((out_png, meta)) =
                        crate::macos::ane_infer_png(model, &src_png, compute)
                    && let Ok(decoded) = decode_rgba(&out_png, Format::Png)
                {
                    *img = decoded;
                    log.push(format!(
                        "coreml `{}` ({}, {} ms)",
                        meta.model, meta.compute_units, meta.elapsed_ms
                    ));
                } else {
                    log.push(format!("coreml `{model}` (requires macOS ANE + model file)"));
                }
            }
            Operation::Flatten
            | Operation::StripLayers { .. }
            | Operation::StripAnimations { .. }
            | Operation::Scale3d { .. }
            | Operation::Center3d { .. }
            | Operation::Decimate3d { .. }
            | Operation::AudioNormalize { .. }
            | Operation::AudioTrim { .. }
            | Operation::AudioFade { .. }
            | Operation::AudioGain { .. }
            | Operation::AudioReverse
            | Operation::AudioMono
            | Operation::AudioSpeed { .. }
            | Operation::VideoPreset { .. }
            | Operation::VideoCodec { .. }
            | Operation::VideoTrim { .. }
            | Operation::VideoFps { .. }
            | Operation::VideoSpeed { .. }
            | Operation::VideoMute
            | Operation::VideoFaststart
            | Operation::VideoDeinterlace
            | Operation::VideoAutocrop
            | Operation::VideoExtractFrame { .. }
            | Operation::VideoContactSheet { .. }
            | Operation::VideoBurnSubtitles { .. }
            | Operation::VideoTracks { .. }
            | Operation::VideoMuxSubtitle { .. }
            | Operation::VideoHdrToSdr { .. }
            | Operation::VideoEncodeOpts { .. }
            | Operation::VideoRotate { .. }
            | Operation::VideoCrop { .. }
            | Operation::VideoFade { .. }
            | Operation::VideoCleanup { .. }
            | Operation::VideoReverse { .. }
            | Operation::VideoReplaceAudio { .. }
            | Operation::VideoOverlay { .. }
            | Operation::VideoLoudnorm { .. }
            | Operation::VideoTrimSilence { .. }
            | Operation::SubShift { .. }
            | Operation::SubSpeed { .. }
            | Operation::SubClean { .. }
            | Operation::SubWrap { .. }
            | Operation::SubStyle { .. }
            | Operation::AutoOrient
            | Operation::DocPageRange { .. }
            | Operation::DocWatermark { .. }
            | Operation::DocCompressImages { .. }
            | Operation::DocStripMetadata
            | Operation::DataSelectColumns { .. }
            | Operation::DataFilter { .. }
            | Operation::DataSort { .. }
            | Operation::DataDedupe { .. }
            | Operation::DataLimit { .. }
            | Operation::DataMaskPii { .. }
            | Operation::LocSortKeys { .. }
            | Operation::LocDedupeKeys
            | Operation::LocFilter { .. }
            | Operation::LocFillMissing { .. }
            | Operation::LocNormalizePlaceholders { .. }
            | Operation::LocRedactSecrets
            | Operation::GeoSimplify { .. }
            | Operation::GeoRoundPrecision { .. }
            | Operation::GeoClipBbox { .. }
            | Operation::GeoRewind
            | Operation::GeoFilter { .. }
            | Operation::GeoStripProperties { .. }
            | Operation::BioReverseComplement
            | Operation::BioTranscribe { .. }
            | Operation::BioTranslate { .. }
            | Operation::BioTrimQuality { .. }
            | Operation::BioFilterLength { .. }
            | Operation::BioFilterQuality { .. }
            | Operation::BioStripHetatm
            | Operation::BioCenterMolecule
            | Operation::BioStripMetadata
            | Operation::BioFindOrfs { .. }
            | Operation::CadScale { .. }
            | Operation::CadNormalizeOrigin { .. }
            | Operation::CadFilterLayer { .. }
            | Operation::CadFlattenLayers { .. }
            | Operation::CadOptimizeToolpath
            | Operation::CadSimplify { .. }
            | Operation::CadOffset { .. }
            | Operation::CadPanelize { .. }
            | Operation::CadExtrude { .. }
            | Operation::CadMirror { .. }
            | Operation::CadRotate { .. }
            | Operation::MusicTranspose { .. }
            | Operation::MusicTempo { .. }
            | Operation::MusicQuantize { .. }
            | Operation::MusicVelocityNormalize { .. }
            | Operation::MusicFilterTracks { .. }
            | Operation::MusicTrim { .. }
            | Operation::MusicHumanize { .. }
            | Operation::MusicMerge
            | Operation::MusicSwing { .. }
            | Operation::MusicArpeggiate { .. }
            | Operation::ArchiveFilter { .. }
            | Operation::ArchiveStripPrefix { .. }
            | Operation::ArchiveAddPrefix { .. }
            | Operation::ArchiveDedupe { .. }
            | Operation::ArchiveNormalize { .. }
            | Operation::ArchiveRecompress { .. }
            | Operation::ArchiveFlatten { .. }
            | Operation::ArchiveManifest { .. }
            | Operation::ArchiveRename { .. }
            | Operation::ArchiveChmod { .. }
            | Operation::WebRedactPii { .. }
            | Operation::WebStripHeaders { .. }
            | Operation::WebStripAttachments { .. }
            | Operation::WebFilter { .. }
            | Operation::WebDedupe { .. }
            | Operation::WebSort { .. }
            | Operation::WebStripHtml
            | Operation::WebLimit { .. }
            | Operation::WebCanonicalizeUrls { .. }
            | Operation::WebExtractLinks { .. }
            | Operation::LogFilter { .. }
            | Operation::LogRedactPii { .. }
            | Operation::LogDedupe
            | Operation::LogSort { .. }
            | Operation::LogTimeShift { .. }
            | Operation::LogExtractFields { .. }
            | Operation::LogSample { .. }
            | Operation::LogLimit { .. }
            | Operation::LogAnonymizeIp { .. }
            | Operation::LogCorrelateTrace { .. }
            | Operation::LogClusterPatterns { .. }
            | Operation::SecStripPrivateKeys
            | Operation::SecFilterExpired { .. }
            | Operation::SecRedactClaims
            | Operation::SecDedupe
            | Operation::SecSort { .. }
            | Operation::SecNormalize
            | Operation::SecOrderChain
            | Operation::SecFilterLicense { .. }
            | Operation::NetFilter { .. }
            | Operation::NetAnonymizeIp { .. }
            | Operation::NetDedupe
            | Operation::NetSort { .. }
            | Operation::NetStripPayload
            | Operation::NetLimit { .. }
            | Operation::NetFilterBpf { .. }
            | Operation::NetExtractDns
            | Operation::DevopsPinVersions { .. }
            | Operation::DevopsRedactSecrets
            | Operation::DevopsHarden
            | Operation::DevopsFilter { .. }
            | Operation::DevopsDedupe
            | Operation::DevopsSort { .. }
            | Operation::DevopsExtractImages
            | Operation::DevopsValidateRefs
            | Operation::FinRedactPii
            | Operation::FinReconcile
            | Operation::FinCategorize
            | Operation::FinConvertCurrency { .. }
            | Operation::FinFilter { .. }
            | Operation::FinDedupe
            | Operation::FinSort { .. }
            | Operation::FinTrialBalance
            | Operation::FinSplitTax { .. }
            | Operation::AcadDedupe
            | Operation::AcadNormalize
            | Operation::AcadStripDrafts
            | Operation::AcadFilterYear { .. }
            | Operation::AcadFilterType { .. }
            | Operation::AcadSort { .. }
            | Operation::AcadRedactAuthors
            | Operation::AcadCompactGraph
            | Operation::AcadFormatStyle { .. }
            | Operation::AcadPruneBrokenCites
            | Operation::MlRedactPii
            | Operation::MlDedupe
            | Operation::MlConvertChatSchema { .. }
            | Operation::MlFilterExamples { .. }
            | Operation::MlStripMetadata
            | Operation::MlEditMetadata { .. }
            | Operation::MlQuantizeEstimate { .. }
            | Operation::MlSort { .. }
            | Operation::MlSanitizeNan
            | Operation::MlTruncateTokens { .. }
            | Operation::MedDeidentifyHipaa
            | Operation::MedFilterObservations { .. }
            | Operation::MedFilterChannels { .. }
            | Operation::MedTrimSignal { .. }
            | Operation::MedNormalizeUnits
            | Operation::MedWindowLevel { .. }
            | Operation::MedStripNotes
            | Operation::MedSort { .. }
            | Operation::MedFlagAbnormal
            | Operation::MedResampleSignal { .. }
            | Operation::GameStripHiddenLayers
            | Operation::GameScaleVoxels { .. }
            | Operation::GameTrimMocap { .. }
            | Operation::GameResampleMocap { .. }
            | Operation::GamePruneUnused
            | Operation::GameQuantizePalette { .. }
            | Operation::GameFilterRegions { .. }
            | Operation::GameNormalizePbr
            | Operation::GameStripComments
            | Operation::GameSort { .. }
            | Operation::TelemFilterIds { .. }
            | Operation::TelemResample { .. }
            | Operation::TelemRebaseTime { .. }
            | Operation::TelemAnonymizeGps { .. }
            | Operation::TelemClampLimits { .. }
            | Operation::TelemStripErrors
            | Operation::TelemNormalizeUnits
            | Operation::TelemAuditRobot
            | Operation::TelemStripMetadata
            | Operation::TelemSort { .. }
            | Operation::Optimize
            | Operation::Exec { .. } => {}
        }
    }
    log
}

/// Resizes an image using the requested [`ResizeMode`].
/// Clamps target raster dimensions to safe bounds (`<= 8192px` per side and `<= 16 MP` total area)
/// while preserving aspect ratio when shrinking oversized inputs.
#[must_use]
pub(crate) fn clamp_safe_dims(w: u32, h: u32) -> (u32, u32) {
    const MAX_SIDE: u32 = 8_192;
    const MAX_PIXELS: f64 = 16_777_216.0; // 4096x4096 (64 MiB RGBA cap)
    let mut cw = w.clamp(1, MAX_SIDE);
    let mut ch = h.clamp(1, MAX_SIDE);
    let pixels = f64::from(cw) * f64::from(ch);
    if pixels > MAX_PIXELS {
        let scale = (MAX_PIXELS / pixels).sqrt();
        cw = ((f64::from(cw) * scale).floor() as u32).max(1);
        ch = ((f64::from(ch) * scale).floor() as u32).max(1);
    }
    (cw, ch)
}

pub(crate) fn resize_image(
    img: &RgbaImage,
    target_w: u32,
    target_h: u32,
    mode: ResizeMode,
) -> RgbaImage {
    let (target_w, target_h) = clamp_safe_dims(target_w, target_h);
    let (w, h) = img.dimensions();
    if w == target_w && h == target_h {
        return img.clone();
    }
    match mode {
        ResizeMode::Exact => image::imageops::resize(img, target_w, target_h, FilterType::Lanczos3),
        ResizeMode::Fit => {
            let wratio = f64::from(target_w) / f64::from(w.max(1));
            let hratio = f64::from(target_h) / f64::from(h.max(1));
            let ratio = wratio.min(hratio);
            let nw = ((f64::from(w) * ratio).round() as u32).max(1);
            let nh = ((f64::from(h) * ratio).round() as u32).max(1);
            if nw == w && nh == h {
                img.clone()
            } else {
                image::imageops::resize(img, nw, nh, FilterType::Lanczos3)
            }
        }
        ResizeMode::Fill => {
            let ratio = u64::from(w) * u64::from(target_h);
            let nratio = u64::from(target_w) * u64::from(h);
            let use_width = nratio <= ratio;
            let intermediate = if use_width {
                let cw = ((u64::from(h) * u64::from(target_w)) / u64::from(target_h.max(1))) as u32;
                let cw = cw.clamp(1, w);
                let x = (w - cw) / 2;
                image::imageops::crop_imm(img, x, 0, cw, h)
            } else {
                let ch = ((u64::from(w) * u64::from(target_h)) / u64::from(target_w.max(1))) as u32;
                let ch = ch.clamp(1, h);
                let y = (h - ch) / 2;
                image::imageops::crop_imm(img, 0, y, w, ch)
            };
            image::imageops::resize(&intermediate.to_image(), target_w, target_h, FilterType::Lanczos3)
        }
    }
}

/// Computes target `(width, height)` preserving aspect ratio when only one side is specified.
#[must_use]
pub(crate) fn resolve_resize(
    cur_w: u32,
    cur_h: u32,
    width: Option<u32>,
    height: Option<u32>,
) -> Option<(u32, u32)> {
    if cur_w == 0 || cur_h == 0 {
        return None;
    }
    match (width, height) {
        (Some(w), Some(h)) => Some((w.max(1), h.max(1))),
        (Some(w), None) => {
            let ratio = f64::from(w) / f64::from(cur_w);
            let h = (f64::from(cur_h) * ratio).round().max(1.0) as u32;
            Some((w.max(1), h))
        }
        (None, Some(h)) => {
            let ratio = f64::from(h) / f64::from(cur_h);
            let w = (f64::from(cur_w) * ratio).round().max(1.0) as u32;
            Some((w, h.max(1)))
        }
        (None, None) => None,
    }
}

/// Fits and centers `img` inside a fixed `width x height` canvas with optional margin and background.
pub(crate) fn pad_image(
    img: &RgbaImage,
    width: u32,
    height: u32,
    background: Option<Rgba>,
    margin: u32,
) -> RgbaImage {
    let (w, h) = clamp_safe_dims(width, height);
    let bg = background.map_or(image::Rgba([0, 0, 0, 0]), |c| {
        image::Rgba([c.r, c.g, c.b, c.a])
    });
    let mut canvas = RgbaImage::from_pixel(w, h, bg);
    let inner_w = w.saturating_sub(margin.saturating_mul(2)).max(1);
    let inner_h = h.saturating_sub(margin.saturating_mul(2)).max(1);
    let fitted = resize_image(img, inner_w, inner_h, ResizeMode::Fit);
    let off_x = i64::from(w.saturating_sub(fitted.width()) / 2);
    let off_y = i64::from(h.saturating_sub(fitted.height()) / 2);
    image::imageops::overlay(&mut canvas, &fitted, off_x, off_y);
    canvas
}

/// Edge-seeded BFS background removal with soft alpha feathering.
pub(crate) fn remove_background(
    img: &mut RgbaImage,
    tolerance: u8,
    feather: u8,
    background: Option<Rgba>,
) -> usize {
    #[inline]
    fn dist_sq3(raw: &[u8], idx: usize, bg_r: f32, bg_g: f32, bg_b: f32) -> f32 {
        let off = idx * 4;
        let dr = f32::from(raw[off]) - bg_r;
        let dg = f32::from(raw[off + 1]) - bg_g;
        let db = f32::from(raw[off + 2]) - bg_b;
        dr * dr + dg * dg + db * db
    }

    let (width, height) = img.dimensions();
    if width == 0 || height == 0 {
        return 0;
    }
    let wu = width as usize;
    let hu = height as usize;
    let raw = img.as_mut();
    let bg = background.unwrap_or_else(|| Rgba::new(raw[0], raw[1], raw[2], raw[3]));
    let bg_r = f32::from(bg.r);
    let bg_g = f32::from(bg.g);
    let bg_b = f32::from(bg.b);

    let max_dist = f32::from(tolerance) + f32::from(feather);
    let max_dist_sq_3 = max_dist * max_dist * 3.0;
    let tol_f = f32::from(tolerance);
    let tol_sq_3 = tol_f * tol_f * 3.0;
    let inv_feather = 1.0 / f32::from(feather).max(1.0);

    let mut visited = vec![false; wu * hu];
    let mut queue: VecDeque<u32> = VecDeque::with_capacity((wu + hu) * 4);

    // Seed from all 4 image edges.
    for x in 0..wu {
        for y in [0usize, hu - 1] {
            let idx = y * wu + x;
            if !visited[idx] && dist_sq3(raw, idx, bg_r, bg_g, bg_b) <= max_dist_sq_3 {
                visited[idx] = true;
                queue.push_back(idx as u32);
            }
        }
    }
    for y in 0..hu {
        for x in [0usize, wu - 1] {
            let idx = y * wu + x;
            if !visited[idx] && dist_sq3(raw, idx, bg_r, bg_g, bg_b) <= max_dist_sq_3 {
                visited[idx] = true;
                queue.push_back(idx as u32);
            }
        }
    }

    let mut cleared = 0usize;
    while let Some(u_idx) = queue.pop_front() {
        let idx = u_idx as usize;
        let d_sq = dist_sq3(raw, idx, bg_r, bg_g, bg_b);
        let off = idx * 4;
        if d_sq <= tol_sq_3 {
            raw[off + 3] = 0;
            cleared += 1;
        } else if d_sq <= max_dist_sq_3 {
            let dist = (d_sq / 3.0).sqrt();
            if dist <= tol_f {
                raw[off + 3] = 0;
                cleared += 1;
            } else if dist <= max_dist {
                let ratio = ((dist - tol_f) * inv_feather).clamp(0.0, 1.0);
                raw[off + 3] = (f32::from(raw[off + 3]) * ratio).round() as u8;
                cleared += 1;
                continue; // Do not flood past feathered fringe pixels.
            }
        }

        let px_x = idx % wu;
        let px_y = idx / wu;
        if px_x > 0 {
            let nidx = idx - 1;
            if !visited[nidx] && dist_sq3(raw, nidx, bg_r, bg_g, bg_b) <= max_dist_sq_3 {
                visited[nidx] = true;
                queue.push_back(nidx as u32);
            }
        }
        if px_x + 1 < wu {
            let nidx = idx + 1;
            if !visited[nidx] && dist_sq3(raw, nidx, bg_r, bg_g, bg_b) <= max_dist_sq_3 {
                visited[nidx] = true;
                queue.push_back(nidx as u32);
            }
        }
        if px_y > 0 {
            let nidx = idx - wu;
            if !visited[nidx] && dist_sq3(raw, nidx, bg_r, bg_g, bg_b) <= max_dist_sq_3 {
                visited[nidx] = true;
                queue.push_back(nidx as u32);
            }
        }
        if px_y + 1 < hu {
            let nidx = idx + wu;
            if !visited[nidx] && dist_sq3(raw, nidx, bg_r, bg_g, bg_b) <= max_dist_sq_3 {
                visited[nidx] = true;
                queue.push_back(nidx as u32);
            }
        }
    }
    cleared
}

#[cfg(feature = "native")]
fn composite_from_path(
    base: &mut RgbaImage,
    overlay_path: &str,
    anchor: Anchor,
    scale: f32,
    opacity: f32,
    margin: u32,
) -> Result<bool> {
    let path = std::path::Path::new(overlay_path);
    let raw = std::fs::read(path).map_err(|err| Error::io(path, err))?;
    let fmt = Format::detect(Some(path), &raw)?;
    let overlay_img = if fmt == Format::Svg {
        let (png_bytes, _) = crate::engines::svg::process(&raw, Format::Png, &[], None)?;
        decode_rgba(&png_bytes, Format::Png)?
    } else if fmt.is_raster() {
        decode_rgba(&raw, fmt)?
    } else {
        return Ok(false);
    };
    composite_overlay(base, &overlay_img, anchor, scale, opacity, margin);
    Ok(true)
}

#[cfg(not(feature = "native"))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "matches native composite_from_path signature returning Result<bool>"
)]
fn composite_from_path(
    _base: &mut RgbaImage,
    _overlay_path: &str,
    _anchor: Anchor,
    _scale: f32,
    _opacity: f32,
    _margin: u32,
) -> Result<bool> {
    Ok(false)
}

/// Alpha-composites `overlay` onto `base` at `anchor` with relative `scale`, `opacity`, and `margin`.
#[cfg(feature = "native")]
pub(crate) fn composite_overlay(
    base: &mut RgbaImage,
    overlay: &RgbaImage,
    anchor: Anchor,
    scale: f32,
    opacity: f32,
    margin: u32,
) {
    let (bw, bh) = base.dimensions();
    if bw == 0 || bh == 0 || overlay.width() == 0 || overlay.height() == 0 {
        return;
    }
    let target_w = ((bw as f32) * scale.clamp(0.05, 1.0)).round().max(1.0) as u32;
    let target_h = resolve_resize(overlay.width(), overlay.height(), Some(target_w), None)
        .map_or(target_w, |(_, h)| h);
    let mut scaled = resize_image(overlay, target_w, target_h, ResizeMode::Fit);
    let op = opacity.clamp(0.0, 1.0);
    if (op - 1.0).abs() > 1e-3 {
        for px in scaled.pixels_mut() {
            px[3] = (f32::from(px[3]) * op).round() as u8;
        }
    }
    let (ow, oh) = scaled.dimensions();
    let (ox, oy) = match anchor {
        Anchor::TopLeft => (i64::from(margin), i64::from(margin)),
        Anchor::TopRight => (i64::from(bw.saturating_sub(ow + margin)), i64::from(margin)),
        Anchor::BottomLeft => (i64::from(margin), i64::from(bh.saturating_sub(oh + margin))),
        Anchor::BottomRight => (
            i64::from(bw.saturating_sub(ow + margin)),
            i64::from(bh.saturating_sub(oh + margin)),
        ),
        Anchor::Center => (
            i64::from(bw.saturating_sub(ow) / 2),
            i64::from(bh.saturating_sub(oh) / 2),
        ),
    };
    image::imageops::overlay(base, &scaled, ox, oy);
}

/// Traces a raster image into a compact, color-grouped vector SVG via quantized run-length spans.
pub(crate) fn raster_to_svg(img: &RgbaImage) -> String {
    use std::fmt::Write as _;
    let (orig_w, orig_h) = img.dimensions();
    let traced = if orig_w > 96 || orig_h > 96 {
        resize_image(img, 96, 96, ResizeMode::Fit)
    } else {
        img.clone()
    };
    let (tw, th) = traced.dimensions();
    let mut groups: BTreeMap<String, Vec<(u32, u32, u32)>> = BTreeMap::new();

    for y in 0..th {
        let mut x = 0u32;
        while x < tw {
            let px = traced.get_pixel(x, y);
            if px[3] < 32 {
                x += 1;
                continue;
            }
            let q = (px[0] & 0xE0, px[1] & 0xE0, px[2] & 0xE0);
            let mut run = 1u32;
            while x + run < tw {
                let np = traced.get_pixel(x + run, y);
                if np[3] >= 32 && (np[0] & 0xE0, np[1] & 0xE0, np[2] & 0xE0) == q {
                    run += 1;
                } else {
                    break;
                }
            }
            let hex = Rgba::rgb(q.0, q.1, q.2).to_hex();
            groups.entry(hex).or_default().push((x, y, run));
            x += run;
        }
    }

    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{orig_w}" height="{orig_h}" viewBox="0 0 {tw} {th}" shape-rendering="crispEdges">"#
    );
    for (hex, spans) in groups {
        let _ = write!(svg, r#"<g fill="{hex}">"#);
        for (x, y, w) in spans {
            let _ = write!(svg, r#"<rect x="{x}" y="{y}" width="{w}" height="1"/>"#);
        }
        svg.push_str("</g>");
    }
    svg.push_str("</svg>");
    svg
}

fn trim_image(img: &RgbaImage, tolerance: u8) -> RgbaImage {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return img.clone();
    }
    let raw = img.as_raw();
    let corner = [raw[0], raw[1], raw[2], raw[3]];
    let is_transparent_corner = corner[3] == 0;
    let is_bg = |px: &[u8]| -> bool {
        if is_transparent_corner {
            px[3] <= tolerance
        } else {
            px[0].abs_diff(corner[0]) <= tolerance
                && px[1].abs_diff(corner[1]) <= tolerance
                && px[2].abs_diff(corner[2]) <= tolerance
                && px[3].abs_diff(corner[3]) <= tolerance
        }
    };

    let wu = w as usize;
    let hu = h as usize;
    let row_bytes = wu * 4;

    // Scan inward from top and bottom edges first, skipping interior rows entirely.
    let mut min_y = hu;
    for y in 0..hu {
        let row = &raw[y * row_bytes..(y + 1) * row_bytes];
        if row.chunks_exact(4).any(|px| !is_bg(px)) {
            min_y = y;
            break;
        }
    }
    if min_y == hu {
        return img.clone();
    }
    let mut max_y = min_y;
    for y in (min_y..hu).rev() {
        let row = &raw[y * row_bytes..(y + 1) * row_bytes];
        if row.chunks_exact(4).any(|px| !is_bg(px)) {
            max_y = y;
            break;
        }
    }

    // Scan inward from left and right edges within [min_y..=max_y].
    let mut min_x = wu - 1;
    let mut max_x = 0usize;
    for y in min_y..=max_y {
        let row = &raw[y * row_bytes..(y + 1) * row_bytes];
        for x in 0..min_x {
            let o = x * 4;
            if !is_bg(&row[o..o + 4]) {
                min_x = x;
                break;
            }
        }
        for x in (max_x + 1..wu).rev() {
            let o = x * 4;
            if !is_bg(&row[o..o + 4]) {
                max_x = x;
                break;
            }
        }
        if min_x == 0 && max_x + 1 == wu {
            break;
        }
    }
    if min_x > max_x {
        // Single-column non-bg edge case: ensure max_x >= min_x.
        max_x = min_x;
    }

    let crop_w = (max_x - min_x + 1) as u32;
    let crop_h = (max_y - min_y + 1) as u32;
    if min_x == 0 && min_y == 0 && crop_w == w && crop_h == h {
        return img.clone();
    }
    image::imageops::crop_imm(img, min_x as u32, min_y as u32, crop_w, crop_h).to_image()
}

/// Samples dominant quantized hex colors from an image deterministically.
pub(crate) fn sample_dominant_colors(img: &RgbaImage, max_colors: usize) -> Vec<String> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let step_x = (w / 64).max(1);
    let step_y = (h / 64).max(1);
    let mut counts: BTreeMap<(u8, u8, u8), usize> = BTreeMap::new();

    for y in (0..h).step_by(step_y as usize) {
        for x in (0..w).step_by(step_x as usize) {
            let px = img.get_pixel(x, y);
            if px[3] < 24 {
                continue;
            }
            // Quantize to 16-step buckets to group anti-aliased shades.
            let key = (px[0] & 0xF0, px[1] & 0xF0, px[2] & 0xF0);
            *counts.entry(key).or_insert(0) += 1;
        }
    }

    let mut entries: Vec<((u8, u8, u8), usize)> = counts.into_iter().collect();
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    entries
        .into_iter()
        .take(max_colors)
        .map(|((r, g, b), _)| Rgba::rgb(r, g, b).to_hex())
        .collect()
}

fn to_image_format(format: Format) -> Result<ImageFormat> {
    match format {
        Format::Png => Ok(ImageFormat::Png),
        Format::Jpeg => Ok(ImageFormat::Jpeg),
        Format::Webp => Ok(ImageFormat::WebP),
        Format::Gif => Ok(ImageFormat::Gif),
        other => Err(Error::UnsupportedFormat {
            detail: other.to_string(),
        }),
    }
}

fn adjust_color_image(
    img: &mut RgbaImage,
    brightness: f32,
    contrast: f32,
    saturation: f32,
    hue_rotate: f32,
    blur_radius: f32,
) {
    let b_off = brightness.clamp(-1.0, 1.0);
    let c_fac = (1.0 + contrast.clamp(-0.95, 1.5)).max(0.05);
    let s_fac = (1.0 + saturation.clamp(-1.0, 1.5)).max(0.0);
    let h_deg = hue_rotate;
    let needs_hsl = (s_fac - 1.0).abs() > 1e-3 || h_deg.abs() > 0.1;

    if needs_hsl {
        let mut bc_lut = [0.0f32; 256];
        for (i, slot) in bc_lut.iter_mut().enumerate() {
            *slot = ((i as f32 / 255.0 + b_off - 0.5) * c_fac + 0.5).clamp(0.0, 1.0);
        }
        let apply_hsl = |chunk: &mut [u8]| {
            for px in chunk.chunks_exact_mut(4) {
                let red = bc_lut[usize::from(px[0])];
                let green = bc_lut[usize::from(px[1])];
                let blue = bc_lut[usize::from(px[2])];
                let (mut hue, mut sat, lum) = rgb_f32_to_hsl(red, green, blue);
                hue = (hue + h_deg).rem_euclid(360.0);
                sat = (sat * s_fac).clamp(0.0, 1.0);
                let (nr, ng, nb) = hsl_to_rgb_f32(hue, sat, lum);
                px[0] = (nr.clamp(0.0, 1.0) * 255.0).round() as u8;
                px[1] = (ng.clamp(0.0, 1.0) * 255.0).round() as u8;
                px[2] = (nb.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        };
        let raw = img.as_mut();
        #[cfg(feature = "native")]
        if raw.len() >= 262_144 {
            raw.par_chunks_mut(4 * 4096).for_each(apply_hsl);
        } else {
            apply_hsl(raw);
        }
        #[cfg(not(feature = "native"))]
        apply_hsl(raw);
    } else {
        let mut lut = [0u8; 256];
        for (i, slot) in lut.iter_mut().enumerate() {
            let v = ((i as f32 / 255.0 + b_off - 0.5) * c_fac + 0.5).clamp(0.0, 1.0);
            *slot = (v * 255.0).round() as u8;
        }
        for px in img.as_mut().chunks_exact_mut(4) {
            px[0] = lut[usize::from(px[0])];
            px[1] = lut[usize::from(px[1])];
            px[2] = lut[usize::from(px[2])];
        }
    }

    let radius = (blur_radius.clamp(0.0, 24.0).round()) as u32;
    if radius > 0 {
        *img = fast_box_blur(img, radius);
    }
}

fn fast_box_blur(src: &RgbaImage, radius: u32) -> RgbaImage {
    let (w, h) = src.dimensions();
    if w == 0 || h == 0 || radius == 0 {
        return src.clone();
    }
    let r = radius.min(24) as i32;
    let win = (2 * r + 1) as u32;
    let wu = w as usize;
    let hu = h as usize;
    let row_bytes = wu * 4;
    let max_x = w as i32 - 1;
    let max_y = h as i32 - 1;

    // Horizontal O(1)-per-pixel sliding window over contiguous rows.
    let src_raw = src.as_raw();
    let mut horiz = vec![0u8; row_bytes * hu];
    for y in 0..hu {
        let s_row = &src_raw[y * row_bytes..(y + 1) * row_bytes];
        let h_row = &mut horiz[y * row_bytes..(y + 1) * row_bytes];
        let mut sr = u32::from(s_row[0]) * (r as u32 + 1);
        let mut sg = u32::from(s_row[1]) * (r as u32 + 1);
        let mut sb = u32::from(s_row[2]) * (r as u32 + 1);
        let mut sa = u32::from(s_row[3]) * (r as u32 + 1);
        for dx in 1..=r {
            let sx = (dx.min(max_x) as usize) * 4;
            sr += u32::from(s_row[sx]);
            sg += u32::from(s_row[sx + 1]);
            sb += u32::from(s_row[sx + 2]);
            sa += u32::from(s_row[sx + 3]);
        }
        for x in 0..wu {
            let dst = x * 4;
            h_row[dst] = (sr / win) as u8;
            h_row[dst + 1] = (sg / win) as u8;
            h_row[dst + 2] = (sb / win) as u8;
            h_row[dst + 3] = (sa / win) as u8;

            if x + 1 < wu {
                let leave = ((x as i32 - r).clamp(0, max_x) as usize) * 4;
                let enter = ((x as i32 + 1 + r).clamp(0, max_x) as usize) * 4;
                sr = sr + u32::from(s_row[enter]) - u32::from(s_row[leave]);
                sg = sg + u32::from(s_row[enter + 1]) - u32::from(s_row[leave + 1]);
                sb = sb + u32::from(s_row[enter + 2]) - u32::from(s_row[leave + 2]);
                sa = sa + u32::from(s_row[enter + 3]) - u32::from(s_row[leave + 3]);
            }
        }
    }

    // Vertical O(1)-per-pixel sliding window processed row-major for sequential cache locality.
    let mut acc = vec![0u32; row_bytes];
    let first_row = &horiz[0..row_bytes];
    let init_mult = r as u32 + 1;
    for (slot, &v) in acc.iter_mut().zip(first_row.iter()) {
        *slot = u32::from(v) * init_mult;
    }
    for dy in 1..=r {
        let sy = dy.min(max_y) as usize;
        let row = &horiz[sy * row_bytes..(sy + 1) * row_bytes];
        for (slot, &v) in acc.iter_mut().zip(row.iter()) {
            *slot += u32::from(v);
        }
    }

    let mut out_raw = vec![0u8; row_bytes * hu];
    for y in 0..hu {
        let dst_row = &mut out_raw[y * row_bytes..(y + 1) * row_bytes];
        for (dst, &sum) in dst_row.iter_mut().zip(acc.iter()) {
            *dst = (sum / win) as u8;
        }
        if y + 1 < hu {
            let leave_y = (y as i32 - r).clamp(0, max_y) as usize;
            let enter_y = (y as i32 + 1 + r).clamp(0, max_y) as usize;
            let leave_row = &horiz[leave_y * row_bytes..(leave_y + 1) * row_bytes];
            let enter_row = &horiz[enter_y * row_bytes..(enter_y + 1) * row_bytes];
            for i in 0..row_bytes {
                acc[i] = acc[i] + u32::from(enter_row[i]) - u32::from(leave_row[i]);
            }
        }
    }

    RgbaImage::from_raw(w, h, out_raw).unwrap_or_else(|| src.clone())
}

fn aspect_frame_image(
    src: &RgbaImage,
    target_w: u32,
    target_h: u32,
    mode: AspectFrameMode,
    background: Option<Rgba>,
) -> RgbaImage {
    let (target_w, target_h) = clamp_safe_dims(target_w, target_h);
    match mode {
        AspectFrameMode::Crop => resize_image(src, target_w, target_h, ResizeMode::Fill),
        AspectFrameMode::SmartCrop => smart_saliency_crop(src, target_w, target_h),
        AspectFrameMode::SolidFill => pad_image(
            src,
            target_w,
            target_h,
            Some(background.unwrap_or_else(|| Rgba::rgb(245, 244, 240))),
            ((target_w.min(target_h)) / 18).max(8),
        ),
        AspectFrameMode::BlurFill => {
            let small_bg = resize_image(src, (target_w / 4).max(16), (target_h / 4).max(16), ResizeMode::Fill);
            let blurred = fast_box_blur(&small_bg, 6);
            let mut canvas = resize_image(&blurred, target_w, target_h, ResizeMode::Exact);
            // Slightly dim blurred backdrop so foreground pops.
            for px in canvas.pixels_mut() {
                px[0] = (f32::from(px[0]) * 0.82) as u8;
                px[1] = (f32::from(px[1]) * 0.82) as u8;
                px[2] = (f32::from(px[2]) * 0.82) as u8;
                px[3] = 255;
            }
            let margin = (target_w.min(target_h) / 20).max(8);
            let fitted = resize_image(
                src,
                target_w.saturating_sub(margin * 2).max(1),
                target_h.saturating_sub(margin * 2).max(1),
                ResizeMode::Fit,
            );
            let ox = i64::from((target_w - fitted.width()) / 2);
            let oy = i64::from((target_h - fitted.height()) / 2);
            image::imageops::overlay(&mut canvas, &fitted, ox, oy);
            canvas
        }
    }
}

/// Draws crisp, softly anti-aliased caption text clipped to `max_width` pixels (used in contact sheets).
pub(crate) fn draw_caption_text(
    img: &mut RgbaImage,
    text: &str,
    x0: u32,
    y0: u32,
    max_width: u32,
    color: Rgba,
) {
    let max_chars = ((max_width / 6) as usize).max(1);
    let chars: Vec<char> = text.trim().to_ascii_uppercase().chars().take(max_chars).collect();
    for (idx, ch) in chars.iter().enumerate() {
        let rows = glyph_5x7(*ch);
        let gx = x0 + (idx as u32) * 6;
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5u32 {
                let lit = (bits >> (4 - rx)) & 1 != 0;
                let tx = gx + rx;
                let ty = y0 + (ry as u32);
                if tx >= img.width() || ty >= img.height() {
                    continue;
                }
                if lit {
                    let dst = img.get_pixel_mut(tx, ty);
                    dst[0] = (f32::from(dst[0]) * 0.12 + f32::from(color.r) * 0.88).round() as u8;
                    dst[1] = (f32::from(dst[1]) * 0.12 + f32::from(color.g) * 0.88).round() as u8;
                    dst[2] = (f32::from(dst[2]) * 0.12 + f32::from(color.b) * 0.88).round() as u8;
                    dst[3] = 255;
                } else {
                    // Subtle horizontal anti-aliasing fringe next to lit stroke pixels.
                    let adj_l = rx > 0 && ((bits >> (5 - rx)) & 1 != 0);
                    let adj_r = rx < 4 && ((bits >> (3 - rx)) & 1 != 0);
                    if adj_l && adj_r {
                        let dst = img.get_pixel_mut(tx, ty);
                        dst[0] = (f32::from(dst[0]) * 0.72 + f32::from(color.r) * 0.28).round() as u8;
                        dst[1] = (f32::from(dst[1]) * 0.72 + f32::from(color.g) * 0.28).round() as u8;
                        dst[2] = (f32::from(dst[2]) * 0.72 + f32::from(color.b) * 0.28).round() as u8;
                    }
                }
            }
        }
    }
}

fn stamp_text(
    img: &mut RgbaImage,
    text: &str,
    anchor: Anchor,
    color: Rgba,
    opacity: f32,
    scale: u32,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() || img.width() == 0 || img.height() == 0 {
        return;
    }
    let s = scale.clamp(1, 6);
    let chars: Vec<char> = trimmed.to_ascii_uppercase().chars().take(48).collect();
    let glyph_w = 5 * s;
    let glyph_h = 7 * s;
    let spacing = s;
    let text_w = (chars.len() as u32) * (glyph_w + spacing) - spacing;
    let pad_x = 4 * s;
    let pad_y = 3 * s;
    let pill_w = text_w + pad_x * 2;
    let pill_h = glyph_h + pad_y * 2;
    let margin = (img.width().min(img.height()) / 24).clamp(6, 28);

    let (px0, py0) = match anchor {
        Anchor::TopLeft => (margin, margin),
        Anchor::TopRight => (img.width().saturating_sub(pill_w + margin), margin),
        Anchor::BottomLeft => (margin, img.height().saturating_sub(pill_h + margin)),
        Anchor::BottomRight => (
            img.width().saturating_sub(pill_w + margin),
            img.height().saturating_sub(pill_h + margin),
        ),
        Anchor::Center => (
            img.width().saturating_sub(pill_w) / 2,
            img.height().saturating_sub(pill_h) / 2,
        ),
    };

    let op = opacity.clamp(0.05, 1.0);
    // Draw translucent dark backdrop pill for legibility.
    let pill_a = 0.62 * op;
    for y in py0..(py0 + pill_h).min(img.height()) {
        for x in px0..(px0 + pill_w).min(img.width()) {
            let dst = img.get_pixel_mut(x, y);
            dst[0] = (f32::from(dst[0]) * (1.0 - pill_a) + 18.0 * pill_a).round() as u8;
            dst[1] = (f32::from(dst[1]) * (1.0 - pill_a) + 18.0 * pill_a).round() as u8;
            dst[2] = (f32::from(dst[2]) * (1.0 - pill_a) + 20.0 * pill_a).round() as u8;
            dst[3] = dst[3].max((pill_a * 255.0).round() as u8);
        }
    }

    for (idx, ch) in chars.iter().enumerate() {
        let rows = glyph_5x7(*ch);
        let gx = px0 + pad_x + (idx as u32) * (glyph_w + spacing);
        let gy = py0 + pad_y;
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5u32 {
                if (bits >> (4 - rx)) & 1 == 0 {
                    continue;
                }
                for sy in 0..s {
                    for sx in 0..s {
                        let tx = gx + rx * s + sx;
                        let ty = gy + (ry as u32) * s + sy;
                        if tx < img.width() && ty < img.height() {
                            let dst = img.get_pixel_mut(tx, ty);
                            dst[0] = (f32::from(dst[0]) * (1.0 - op) + f32::from(color.r) * op)
                                .round() as u8;
                            dst[1] = (f32::from(dst[1]) * (1.0 - op) + f32::from(color.g) * op)
                                .round() as u8;
                            dst[2] = (f32::from(dst[2]) * (1.0 - op) + f32::from(color.b) * op)
                                .round() as u8;
                            dst[3] = dst[3].max((op * 255.0).round() as u8);
                        }
                    }
                }
            }
        }
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '#' => [0x0A, 0x1F, 0x0A, 0x0A, 0x1F, 0x0A, 0x00],
        '@' => [0x0E, 0x11, 0x17, 0x15, 0x17, 0x10, 0x0E],
        _ => [0x00; 7],
    }
}

fn rgb_f32_to_hsl(red: f32, green: f32, blue: f32) -> (f32, f32, f32) {
    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let delta = max - min;
    let lum = f32::midpoint(max, min);
    if delta < 1e-5 {
        return (0.0, 0.0, lum);
    }
    let sat = if lum > 0.5 {
        delta / (2.0 - max - min)
    } else {
        delta / (max + min)
    };
    let mut hue = if (max - red).abs() < 1e-5 {
        ((green - blue) / delta) % 6.0
    } else if (max - green).abs() < 1e-5 {
        (blue - red) / delta + 2.0
    } else {
        (red - green) / delta + 4.0
    };
    hue *= 60.0;
    if hue < 0.0 {
        hue += 360.0;
    }
    (hue, sat, lum)
}

fn hsl_to_rgb_f32(hue: f32, sat: f32, lum: f32) -> (f32, f32, f32) {
    let hh = hue.rem_euclid(360.0);
    let chroma = (1.0 - (2.0 * lum - 1.0).abs()) * sat;
    let second = chroma * (1.0 - ((hh / 60.0) % 2.0 - 1.0).abs());
    let match_val = lum - chroma / 2.0;
    let (r1, g1, b1) = if hh < 60.0 {
        (chroma, second, 0.0)
    } else if hh < 120.0 {
        (second, chroma, 0.0)
    } else if hh < 180.0 {
        (0.0, chroma, second)
    } else if hh < 240.0 {
        (0.0, second, chroma)
    } else if hh < 300.0 {
        (second, 0.0, chroma)
    } else {
        (chroma, 0.0, second)
    };
    (r1 + match_val, g1 + match_val, b1 + match_val)
}

/// Binary-searches quality and (if needed) progressively downscales until encoded output fits <= `max_kb` KB.
pub(crate) fn encode_under_budget(
    img: &RgbaImage,
    format: Format,
    initial_quality: Option<u8>,
    max_kb: u32,
    min_quality: u8,
) -> Result<(Vec<u8>, String)> {
    let budget = (max_kb as usize).saturating_mul(1024).max(1024);
    let q_floor = min_quality.clamp(10, 95);
    let q_ceil = initial_quality.unwrap_or(92).clamp(q_floor, 100);

    // 1. Try initial quality first.
    let first = encode_rgba(img, format, Some(q_ceil))?;
    if first.len() <= budget {
        return Ok((
            first,
            format!("fit-budget <= {max_kb} KB (q={q_ceil}, no resize needed)"),
        ));
    }

    // 2. For lossy JPEG, binary-search quality floor..ceil with early convergence (<=3 step window).
    if format == Format::Jpeg {
        let mut lo = q_floor;
        let mut hi = q_ceil;
        let mut best: Option<(u8, Vec<u8>)> = None;
        while lo <= hi {
            let mid = lo + (hi - lo) / 2;
            let cand = encode_rgba(img, format, Some(mid))?;
            if cand.len() <= budget {
                best = Some((mid, cand));
                if hi.saturating_sub(lo) <= 3 {
                    break;
                }
                lo = mid.saturating_add(1);
            } else if mid == 0 {
                break;
            } else {
                hi = mid - 1;
            }
        }
        if let Some((best_q, bytes)) = best {
            return Ok((
                bytes,
                format!("fit-budget <= {max_kb} KB (optimized q={best_q})"),
            ));
        }
    }

    // 3. Adaptive area-ratio downscale using Triangle filter to hit byte budget in 1-3 encodes.
    let mut cur = img.clone();
    let mut best_bytes = first;
    for _ in 0..6 {
        let ratio = ((budget as f32) / (best_bytes.len().max(1) as f32))
            .sqrt()
            .clamp(0.32, 0.86);
        let nw = ((cur.width() as f32) * ratio).round().max(32.0) as u32;
        let nh = ((cur.height() as f32) * ratio).round().max(32.0) as u32;
        if nw == cur.width() && nh == cur.height() {
            break;
        }
        cur = image::imageops::resize(&cur, nw, nh, FilterType::Triangle);
        let cand = encode_rgba(&cur, format, Some(q_floor))?;
        let fits = cand.len() <= budget;
        best_bytes = cand;
        if fits {
            return Ok((
                best_bytes,
                format!(
                    "fit-budget <= {max_kb} KB (scaled {}x{}, q={q_floor})",
                    cur.width(),
                    cur.height()
                ),
            ));
        }
    }
    Ok((
        best_bytes,
        format!(
            "fit-budget target {max_kb} KB (best {}x{}, q={q_floor})",
            cur.width(),
            cur.height()
        ),
    ))
}

/// Crops `src` to `target_w x target_h` centered on the highest edge-gradient + saturation saliency window.
fn smart_saliency_crop(src: &RgbaImage, target_w: u32, target_h: u32) -> RgbaImage {
    let (sw, sh) = src.dimensions();
    if sw == 0 || sh == 0 {
        return src.clone();
    }
    let scale = (target_w as f32 / sw as f32).max(target_h as f32 / sh as f32);
    let rw = ((sw as f32) * scale).ceil().max(target_w as f32) as u32;
    let rh = ((sh as f32) * scale).ceil().max(target_h as f32) as u32;
    let resized = resize_image(src, rw, rh, ResizeMode::Exact);

    let max_left = rw.saturating_sub(target_w);
    let max_top = rh.saturating_sub(target_h);
    if max_left == 0 && max_top == 0 {
        return resized;
    }

    // Score candidate offsets on a coarse saliency grid (Sobel gradient + chroma).
    let sample_step = (rw.max(rh) / 48).max(2);
    let mut best_score = -1.0f64;
    let mut best_left = max_left / 2;
    let mut best_top = max_top / 2;
    let steps_x = if max_left == 0 { 1 } else { 9 };
    let steps_y = if max_top == 0 { 1 } else { 9 };

    for sy in 0..steps_y {
        let top = if steps_y == 1 {
            0
        } else {
            (max_top * sy) / (steps_y - 1)
        };
        for sx in 0..steps_x {
            let left = if steps_x == 1 {
                0
            } else {
                (max_left * sx) / (steps_x - 1)
            };
            let mut score = 0.0f64;
            let mut y = top + 1;
            while y + 1 < top + target_h {
                let mut x = left + 1;
                while x + 1 < left + target_w {
                    let p = resized.get_pixel(x, y);
                    let pr = resized.get_pixel(x + 1, y);
                    let pd = resized.get_pixel(x, y + 1);
                    let alpha_w = f64::from(p[3]) / 255.0;
                    let dx = (i32::from(p[0]) - i32::from(pr[0])).abs()
                        + (i32::from(p[1]) - i32::from(pr[1])).abs()
                        + (i32::from(p[2]) - i32::from(pr[2])).abs();
                    let dy = (i32::from(p[0]) - i32::from(pd[0])).abs()
                        + (i32::from(p[1]) - i32::from(pd[1])).abs()
                        + (i32::from(p[2]) - i32::from(pd[2])).abs();
                    let chroma =
                        i32::from(p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]));
                    score += alpha_w * (f64::from(dx + dy) + f64::from(chroma) * 0.65);
                    x += sample_step;
                }
                y += sample_step;
            }
            if score > best_score {
                best_score = score;
                best_left = left;
                best_top = top;
            }
        }
    }

    image::imageops::crop_imm(&resized, best_left, best_top, target_w, target_h).to_image()
}

struct ParsedCubeLut {
    size: usize,
    table: Vec<[f32; 3]>,
}

fn parse_cube_lut(text: &str) -> Option<ParsedCubeLut> {
    let mut size = 0usize;
    let mut table = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("LUT_3D_SIZE") {
            size = rest.trim().parse::<usize>().ok()?;
            continue;
        }
        if line.starts_with("TITLE")
            || line.starts_with("DOMAIN_MIN")
            || line.starts_with("DOMAIN_MAX")
        {
            continue;
        }
        let mut parts = line.split_whitespace();
        if let (Some(rs), Some(gs), Some(bs)) = (parts.next(), parts.next(), parts.next())
            && let (Ok(rv), Ok(gv), Ok(bv)) = (rs.parse::<f32>(), gs.parse::<f32>(), bs.parse::<f32>())
        {
            table.push([rv.clamp(0.0, 1.0), gv.clamp(0.0, 1.0), bv.clamp(0.0, 1.0)]);
        }
    }
    let expected = size.checked_mul(size)?.checked_mul(size)?;
    if size >= 2 && table.len() == expected {
        Some(ParsedCubeLut { size, table })
    } else {
        None
    }
}

fn sample_cube_trilinear(lut: &ParsedCubeLut, red: f32, green: f32, blue: f32) -> [f32; 3] {
    let max_idx = (lut.size - 1) as f32;
    let rx = red.clamp(0.0, 1.0) * max_idx;
    let gy = green.clamp(0.0, 1.0) * max_idx;
    let bz = blue.clamp(0.0, 1.0) * max_idx;

    let r0 = (rx.floor() as usize).min(lut.size - 1);
    let g0 = (gy.floor() as usize).min(lut.size - 1);
    let b0 = (bz.floor() as usize).min(lut.size - 1);
    let r1 = (r0 + 1).min(lut.size - 1);
    let g1 = (g0 + 1).min(lut.size - 1);
    let b1 = (b0 + 1).min(lut.size - 1);
    let fr = rx - (r0 as f32);
    let fg = gy - (g0 as f32);
    let fb = bz - (b0 as f32);

    let at = |ri: usize, gi: usize, bi: usize| -> [f32; 3] {
        // Adobe .cube order: red changes fastest, then green, then blue.
        lut.table[bi * lut.size * lut.size + gi * lut.size + ri]
    };
    let lerp3 = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    };

    let c00 = lerp3(at(r0, g0, b0), at(r1, g0, b0), fr);
    let c10 = lerp3(at(r0, g1, b0), at(r1, g1, b0), fr);
    let c01 = lerp3(at(r0, g0, b1), at(r1, g0, b1), fr);
    let c11 = lerp3(at(r0, g1, b1), at(r1, g1, b1), fr);
    let c0 = lerp3(c00, c10, fg);
    let c1 = lerp3(c01, c11, fg);
    lerp3(c0, c1, fb)
}

#[derive(Clone, Copy)]
enum BuiltinLut {
    FujiVelvia,
    BleachBypass,
    WarmFilm,
    Kodak2383,
}

fn apply_lut3d(img: &mut RgbaImage, preset: &str, cube_data: Option<&str>, intensity: f32) -> String {
    let blend = intensity.clamp(0.0, 1.0);
    if let Some(raw_cube) = cube_data.filter(|s| !s.trim().is_empty())
        && let Some(lut) = parse_cube_lut(raw_cube)
    {
        let apply_cube = |chunk: &mut [u8]| {
            for px in chunk.chunks_exact_mut(4) {
                let sr = f32::from(px[0]) / 255.0;
                let sg = f32::from(px[1]) / 255.0;
                let sb = f32::from(px[2]) / 255.0;
                let mapped = sample_cube_trilinear(&lut, sr, sg, sb);
                px[0] = ((sr + (mapped[0] - sr) * blend).clamp(0.0, 1.0) * 255.0).round() as u8;
                px[1] = ((sg + (mapped[1] - sg) * blend).clamp(0.0, 1.0) * 255.0).round() as u8;
                px[2] = ((sb + (mapped[2] - sb) * blend).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        };
        let raw = img.as_mut();
        #[cfg(feature = "native")]
        if raw.len() >= 262_144 {
            raw.par_chunks_mut(4 * 4096).for_each(apply_cube);
        } else {
            apply_cube(raw);
        }
        #[cfg(not(feature = "native"))]
        apply_cube(raw);
        return format!("custom .cube ({}³)", lut.size);
    }

    let kind = match preset.trim().to_ascii_lowercase().as_str() {
        "fuji-velvia" => BuiltinLut::FujiVelvia,
        "bleach-bypass" => BuiltinLut::BleachBypass,
        "warm-film" => BuiltinLut::WarmFilm,
        _ => BuiltinLut::Kodak2383,
    };
    let mut sc_lut = [0.0f32; 256];
    for (i, slot) in sc_lut.iter_mut().enumerate() {
        let v = i as f32 / 255.0;
        *slot = (v * v * (3.0 - 2.0 * v)).clamp(0.0, 1.0);
    }
    let apply_builtin = |chunk: &mut [u8]| {
        for px in chunk.chunks_exact_mut(4) {
            let sr = f32::from(px[0]) / 255.0;
            let sg = f32::from(px[1]) / 255.0;
            let sb = f32::from(px[2]) / 255.0;
            let lum = 0.2126 * sr + 0.7152 * sg + 0.0722 * sb;
            let (tr, tg, tb) = match kind {
                BuiltinLut::FujiVelvia => {
                    let nr = ((sr - 0.5) * 1.18 + 0.5 + 0.02 * lum).clamp(0.0, 1.0);
                    let ng = ((sg - 0.5) * 1.22 + 0.5 + 0.03 * (1.0 - lum)).clamp(0.0, 1.0);
                    let nb = ((sb - 0.5) * 1.16 + 0.5 + 0.04 * (1.0 - lum)).clamp(0.0, 1.0);
                    (nr, ng, nb)
                }
                BuiltinLut::BleachBypass => {
                    let cr = ((sr * 0.55 + lum * 0.45) - 0.5) * 1.38 + 0.5;
                    let cg = ((sg * 0.55 + lum * 0.45) - 0.5) * 1.38 + 0.5;
                    let cb = ((sb * 0.55 + lum * 0.45) - 0.5) * 1.34 + 0.52;
                    (cr.clamp(0.0, 1.0), cg.clamp(0.0, 1.0), cb.clamp(0.0, 1.0))
                }
                BuiltinLut::WarmFilm => {
                    let nr = (0.04 + sr * 0.96 + 0.08 * lum).clamp(0.0, 1.0);
                    let ng = (0.03 + sg * 0.94 + 0.03 * lum).clamp(0.0, 1.0);
                    let nb = (0.02 + sb * 0.86).clamp(0.0, 1.0);
                    (nr, ng, nb)
                }
                BuiltinLut::Kodak2383 => {
                    let shadow_w = (1.0 - lum).powf(1.4);
                    let high_w = lum.powf(1.3);
                    let nr = (sc_lut[usize::from(px[0])] * 0.96 + 0.10 * high_w - 0.06 * shadow_w)
                        .clamp(0.0, 1.0);
                    let ng = (sc_lut[usize::from(px[1])] * 0.98 + 0.03 * high_w + 0.02 * shadow_w)
                        .clamp(0.0, 1.0);
                    let nb = (sc_lut[usize::from(px[2])] * 0.94 - 0.08 * high_w + 0.11 * shadow_w)
                        .clamp(0.0, 1.0);
                    (nr, ng, nb)
                }
            };
            px[0] = ((sr + (tr - sr) * blend).clamp(0.0, 1.0) * 255.0).round() as u8;
            px[1] = ((sg + (tg - sg) * blend).clamp(0.0, 1.0) * 255.0).round() as u8;
            px[2] = ((sb + (tb - sb) * blend).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    };
    let raw = img.as_mut();
    #[cfg(feature = "native")]
    if raw.len() >= 262_144 {
        raw.par_chunks_mut(4 * 4096).for_each(apply_builtin);
    } else {
        apply_builtin(raw);
    }
    #[cfg(not(feature = "native"))]
    apply_builtin(raw);
    preset.to_owned()
}
