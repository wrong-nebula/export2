//! Adobe Photoshop Document (`.psd`) inspection, layer stripping, flattening, and raster export.

use image::RgbaImage;
use psd::Psd;

use crate::engines::raster;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, LayerInfo};
use crate::recipe::{LayerTarget, Operation, compile_glob, name_matches_glob};

/// Inspects a `.psd` file's dimensions, layer tree, and dominant palette.
pub(crate) fn inspect(bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_psd_safe(bytes)?;
    let layers = doc
        .layers()
        .iter()
        .map(|layer| LayerInfo {
            name: layer.name().to_owned(),
            visible: layer.visible(),
            layer_type: "layer".to_owned(),
        })
        .collect();

    let rgba = doc.rgba();
    let img = RgbaImage::from_raw(doc.width(), doc.height(), rgba).ok_or_else(|| {
        Error::codec(
            "psd",
            "decoded composite buffer dimensions did not match header",
        )
    })?;
    let colors = raster::sample_dominant_colors(&img, 8);

    Ok(AssetInspection {
        format: Format::Psd,
        kind: MediaKind::Design,
        byte_size: bytes.len(),
        width: Some(doc.width()),
        height: Some(doc.height()),
        layers,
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
        export_targets: Format::Psd.export_targets().to_vec(),
    })
}

/// Processes a `.psd` file by stripping/flattening layers, applying raster ops, and exporting.
pub(crate) fn process(
    bytes: &[u8],
    target_format: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let out_format = if target_format == Format::Psd {
        Format::Png
    } else if target_format.is_raster()
        || matches!(
            target_format,
            Format::Svg
                | Format::Smil
                | Format::Html
                | Format::Ascii
                | Format::Ansi
                | Format::Pdf
                | Format::Eps
                | Format::Ps
        )
    {
        target_format
    } else {
        return Err(Error::UnsupportedConversion {
            from: Format::Psd.to_string(),
            to: target_format.to_string(),
        });
    };

    let doc = parse_psd_safe(bytes)?;
    let width = doc.width();
    let height = doc.height();
    let mut log = Vec::new();

    // Determine whether selective layer filtering is requested.
    let mut kept: Vec<bool> = vec![true; doc.layers().len()];
    let mut filtered_layers = false;
    let mut flattened = false;

    for op in ops {
        match op {
            Operation::StripLayers { target } => match target {
                LayerTarget::All => {
                    flattened = true;
                    log.push(format!(
                        "strip-layers all -> flattened {} layers to {out_format}",
                        doc.layers().len()
                    ));
                }
                LayerTarget::Hidden => {
                    filtered_layers = true;
                    let mut removed = 0usize;
                    for (idx, layer) in doc.layers().iter().enumerate() {
                        if !layer.visible() && kept[idx] {
                            kept[idx] = false;
                            removed += 1;
                        }
                    }
                    log.push(format!("strip-layers hidden (removed {removed})"));
                }
                LayerTarget::Matching { pattern } => {
                    filtered_layers = true;
                    let matcher = compile_glob(pattern)?;
                    let mut removed = 0usize;
                    for (idx, layer) in doc.layers().iter().enumerate() {
                        if kept[idx] && name_matches_glob(layer.name(), &matcher) {
                            kept[idx] = false;
                            removed += 1;
                        }
                    }
                    log.push(format!(
                        "strip-layers matching `{pattern}` (removed {removed})"
                    ));
                }
            },
            Operation::Flatten => {
                flattened = true;
                log.push(format!("flatten {} layers", doc.layers().len()));
            }
            _ => {}
        }
    }

    let mut canvas = if filtered_layers && !doc.layers().is_empty() {
        composite_selected_layers(&doc, &kept)
    } else {
        let rgba = doc.rgba();
        RgbaImage::from_raw(width, height, rgba).ok_or_else(|| {
            Error::codec(
                "psd",
                "decoded composite buffer dimensions did not match header",
            )
        })?
    };

    if !flattened && !filtered_layers {
        log.push(format!("composite psd ({width}x{height})"));
    }

    let raster_log = raster::apply_ops_to_image(&mut canvas, ops);
    log.extend(raster_log);

    let encoded = raster::encode_rgba_with_ops(&canvas, out_format, ops, quality, &mut log)?;
    Ok((encoded, log))
}

fn composite_selected_layers(doc: &Psd, kept: &[bool]) -> RgbaImage {
    let width = doc.width();
    let height = doc.height();
    let mut canvas = RgbaImage::from_pixel(width, height, image::Rgba([0, 0, 0, 0]));

    for (idx, layer) in doc.layers().iter().enumerate() {
        if !kept.get(idx).copied().unwrap_or(false) || !layer.visible() {
            continue;
        }
        let layer_rgba = layer.rgba();
        let opacity = f32::from(layer.opacity()) / 255.0;
        let expected = (width as usize) * (height as usize) * 4;
        if layer_rgba.len() != expected {
            continue;
        }
        for y in 0..height {
            for x in 0..width {
                let offset = ((y as usize) * (width as usize) + (x as usize)) * 4;
                let sr = f32::from(layer_rgba[offset]) / 255.0;
                let sg = f32::from(layer_rgba[offset + 1]) / 255.0;
                let sb = f32::from(layer_rgba[offset + 2]) / 255.0;
                let sa = (f32::from(layer_rgba[offset + 3]) / 255.0) * opacity;
                if sa <= 0.0 {
                    continue;
                }
                let dst = canvas.get_pixel_mut(x, y);
                let dr = f32::from(dst[0]) / 255.0;
                let dg = f32::from(dst[1]) / 255.0;
                let db = f32::from(dst[2]) / 255.0;
                let da = f32::from(dst[3]) / 255.0;

                let out_a = sa + da * (1.0 - sa);
                if out_a <= 1e-6 {
                    continue;
                }
                let out_r = (sr * sa + dr * da * (1.0 - sa)) / out_a;
                let out_g = (sg * sa + dg * da * (1.0 - sa)) / out_a;
                let out_b = (sb * sa + db * da * (1.0 - sa)) / out_a;

                dst[0] = (out_r.clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[1] = (out_g.clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[2] = (out_b.clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }

    canvas
}

/// Validates PSD header and section byte ranges before invoking `psd::Psd::from_bytes`,
/// preventing out-of-bounds panics in `psd 0.3` on truncated or corrupted files.
pub(crate) fn parse_psd_safe(bytes: &[u8]) -> Result<Psd> {
    validate_psd_bounds(bytes)?;
    Psd::from_bytes(bytes).map_err(|err| Error::codec("psd", err.to_string()))
}

fn validate_psd_bounds(bytes: &[u8]) -> Result<()> {
    const HEADER_LEN: usize = 26;
    const MAX_DIM: u32 = 16_384;

    if bytes.len() < HEADER_LEN || &bytes[0..4] != b"8BPS" {
        return Err(Error::codec("psd", "truncated or invalid PSD header"));
    }
    let version = read_be_u16(bytes, 4)?;
    if version != 1 {
        return Err(Error::codec(
            "psd",
            format!("unsupported PSD version {version}"),
        ));
    }
    let channels = read_be_u16(bytes, 12)?;
    let height = read_be_u32(bytes, 14)?;
    let width = read_be_u32(bytes, 18)?;
    let depth = read_be_u16(bytes, 22)?;
    let color_mode = read_be_u16(bytes, 24)?;

    if channels == 0 || channels > 56 {
        return Err(Error::codec(
            "psd",
            format!("invalid channel count {channels}"),
        ));
    }
    if width == 0 || height == 0 || width > MAX_DIM || height > MAX_DIM {
        return Err(Error::codec(
            "psd",
            format!("invalid dimensions {width}x{height}"),
        ));
    }
    if !matches!(depth, 8 | 16) {
        return Err(Error::codec(
            "psd",
            format!("unsupported bit depth {depth}"),
        ));
    }
    if color_mode != 3 {
        return Err(Error::codec(
            "psd",
            format!("unsupported color mode {color_mode} (only RGB mode 3 is supported)"),
        ));
    }
    if channels < 3 {
        return Err(Error::codec(
            "psd",
            format!("RGB PSD requires at least 3 channels, got {channels}"),
        ));
    }

    // Walk the three u32-length-prefixed sections: Color Mode, Image Resources, Layer & Mask.
    let mut cursor = HEADER_LEN;
    for section_name in ["color mode", "image resources", "layer and mask"] {
        let len = read_be_u32(bytes, cursor)? as usize;
        cursor = cursor
            .checked_add(4)
            .and_then(|c| c.checked_add(len))
            .filter(|&end| end <= bytes.len())
            .ok_or_else(|| {
                Error::codec(
                    "psd",
                    format!("{section_name} section length exceeds file size"),
                )
            })?;
    }

    // Image Data section must at least contain its 2-byte compression tag.
    let compression = read_be_u16(bytes, cursor)?;
    let data_start = cursor + 2;
    let remaining = bytes.len().saturating_sub(data_start);
    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| Error::codec("psd", "pixel count overflow"))?;
    match compression {
        0 => {
            let bytes_per_sample = usize::from(depth).div_ceil(8);
            let needed = pixel_count
                .checked_mul(usize::from(channels))
                .and_then(|n| n.checked_mul(bytes_per_sample))
                .ok_or_else(|| Error::codec("psd", "image data size overflow"))?;
            if remaining != needed {
                return Err(Error::codec(
                    "psd",
                    format!("raw PSD image data size mismatch: expected {needed}, got {remaining}"),
                ));
            }
        }
        1 => {
            let table_bytes = (height as usize)
                .checked_mul(usize::from(channels))
                .and_then(|n| n.checked_mul(2))
                .ok_or_else(|| Error::codec("psd", "RLE table size overflow"))?;
            if remaining < table_bytes {
                return Err(Error::codec("psd", "truncated RLE PSD row-length table"));
            }
        }
        other => {
            return Err(Error::codec(
                "psd",
                format!("unsupported PSD compression {other}"),
            ));
        }
    }

    Ok(())
}

fn read_be_u16(bytes: &[u8], offset: usize) -> Result<u16> {
    let slice = bytes
        .get(offset..offset.saturating_add(2))
        .ok_or_else(|| Error::codec("psd", "unexpected EOF reading u16"))?;
    Ok(u16::from_be_bytes([slice[0], slice[1]]))
}

fn read_be_u32(bytes: &[u8], offset: usize) -> Result<u32> {
    let slice = bytes
        .get(offset..offset.saturating_add(4))
        .ok_or_else(|| Error::codec("psd", "unexpected EOF reading u32"))?;
    Ok(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}
