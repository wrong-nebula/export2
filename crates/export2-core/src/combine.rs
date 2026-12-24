//! N-to-1 multi-asset combinators: texture atlas packing, contact sheets, and animated GIF assembly.

#[cfg(feature = "native")]
use std::fs;
use std::path::Path;
#[cfg(feature = "native")]
use std::path::PathBuf;

use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::color::Rgba;
use crate::engines::raster;
use crate::error::{Error, Result};
use crate::format::Format;
use crate::pipeline::process_bytes;
use crate::recipe::ResizeMode;

/// Placement record for a single sprite inside a packed atlas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AtlasSprite {
    /// Source asset filename stem.
    pub name: String,
    /// Horizontal offset in pixels.
    pub x: u32,
    /// Vertical offset in pixels.
    pub y: u32,
    /// Sprite width in pixels.
    pub width: u32,
    /// Sprite height in pixels.
    pub height: u32,
}

/// Manifest generated alongside a packed spritesheet / texture atlas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AtlasManifest {
    /// Total atlas width in pixels.
    pub width: u32,
    /// Total atlas height in pixels.
    pub height: u32,
    /// Packed sprite coordinates.
    pub sprites: Vec<AtlasSprite>,
}

/// In-memory input item for byte-based combinators (WASM and native).
#[derive(Debug, Clone)]
pub struct CombineInput<'a> {
    /// Asset name or filename hint.
    pub name: &'a str,
    /// Raw file bytes (PNG, JPEG, WebP, SVG, PSD, Lottie, GLB, etc.).
    pub bytes: &'a [u8],
}

/// Packs in-memory assets into a single texture atlas image and returns `(encoded_bytes, manifest)`.
pub fn pack_atlas_bytes(
    inputs: &[CombineInput<'_>],
    output_format: Format,
    padding: u32,
    max_width: u32,
) -> Result<(Vec<u8>, AtlasManifest)> {
    if inputs.is_empty() {
        return Err(Error::InvalidRecipe {
            detail: "pack-atlas requires at least one input".to_owned(),
        });
    }

    let mut decoded: Vec<(String, RgbaImage)> = Vec::with_capacity(inputs.len());
    for item in inputs {
        let img = load_bytes_as_rgba(item.name, item.bytes)?;
        let stem = Path::new(item.name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("sprite")
            .to_owned();
        decoded.push((stem, img));
    }
    decoded.sort_by(|a, b| b.1.height().cmp(&a.1.height()).then_with(|| a.0.cmp(&b.0)));

    let padding = padding.min(256);
    let max_sprite_w = decoded
        .iter()
        .map(|(_, im)| im.width().saturating_add(padding.saturating_mul(2)))
        .max()
        .unwrap_or(256);
    let limit_w = max_width.clamp(1, 16_384).max(max_sprite_w);

    let mut cur_x = padding;
    let mut cur_y = padding;
    let mut shelf_h = 0u32;
    let mut atlas_w = 0u32;
    let mut placements = Vec::with_capacity(decoded.len());

    for (name, img) in &decoded {
        let (w, h) = img.dimensions();
        if cur_x.saturating_add(w).saturating_add(padding) > limit_w && cur_x > padding {
            cur_x = padding;
            cur_y = cur_y.saturating_add(shelf_h).saturating_add(padding);
            shelf_h = 0;
        }
        placements.push((name.clone(), cur_x, cur_y, w, h));
        cur_x = cur_x.saturating_add(w).saturating_add(padding);
        atlas_w = atlas_w.max(cur_x);
        shelf_h = shelf_h.max(h);
    }
    let atlas_h = cur_y.saturating_add(shelf_h).saturating_add(padding).max(1);
    let atlas_w = atlas_w.max(1);
    if atlas_w > 16_384 || atlas_h > 16_384 {
        return Err(Error::InvalidRecipe {
            detail: format!("packed atlas dimensions {atlas_w}x{atlas_h} exceed 16384px safety limit"),
        });
    }

    let mut canvas = RgbaImage::from_pixel(atlas_w, atlas_h, image::Rgba([0, 0, 0, 0]));
    let mut sprites = Vec::with_capacity(placements.len());
    for ((_, img), (name, x, y, width, height)) in decoded.iter().zip(placements) {
        image::imageops::overlay(&mut canvas, img, i64::from(x), i64::from(y));
        sprites.push(AtlasSprite {
            name,
            x,
            y,
            width,
            height,
        });
    }

    let fmt = if output_format.is_raster() {
        output_format
    } else {
        Format::Png
    };
    let encoded = raster::encode_rgba(&canvas, fmt, Some(92))?;
    Ok((
        encoded,
        AtlasManifest {
            width: atlas_w,
            height: atlas_h,
            sprites,
        },
    ))
}

fn contact_sheet_dims(cols: u32, rows: u32, cell: u32, gap: u32) -> Result<(u32, u32)> {
    let total_w = cols
        .checked_mul(cell)
        .and_then(|w| cols.checked_add(1)?.checked_mul(gap)?.checked_add(w))
        .ok_or_else(|| Error::InvalidRecipe {
            detail: "contact sheet width overflow".to_owned(),
        })?;
    let total_h = rows
        .checked_mul(cell)
        .and_then(|h| rows.checked_add(1)?.checked_mul(gap)?.checked_add(h))
        .ok_or_else(|| Error::InvalidRecipe {
            detail: "contact sheet height overflow".to_owned(),
        })?;
    if total_w > 16_384 || total_h > 16_384 {
        return Err(Error::InvalidRecipe {
            detail: format!("contact sheet dimensions {total_w}x{total_h} exceed 16384px safety limit"),
        });
    }
    Ok((total_w, total_h))
}

/// Renders in-memory assets into a studio contact sheet grid and returns `(encoded_bytes, width, height)`.
pub fn contact_sheet_bytes(
    inputs: &[CombineInput<'_>],
    output_format: Format,
    columns: u32,
    cell_size: u32,
    gap: u32,
    background: Rgba,
) -> Result<(Vec<u8>, u32, u32)> {
    if inputs.is_empty() {
        return Err(Error::InvalidRecipe {
            detail: "contact-sheet requires at least one input".to_owned(),
        });
    }
    let cols = columns.max(1).min(inputs.len() as u32);
    let rows = (inputs.len() as u32).div_ceil(cols);
    let cell = cell_size.clamp(32, 2048);
    let gap = gap.min(256);
    let (total_w, total_h) = contact_sheet_dims(cols, rows, cell, gap)?;
    let mut canvas = RgbaImage::from_pixel(
        total_w,
        total_h,
        image::Rgba([background.r, background.g, background.b, background.a]),
    );

    let is_light_bg = f32::from(background.r) * 0.3 + f32::from(background.g) * 0.6 > 128.0;
    let card_bg = if is_light_bg {
        image::Rgba([255, 255, 255, 255])
    } else {
        image::Rgba([28, 28, 26, 255])
    };
    let border_col = if is_light_bg {
        image::Rgba([226, 224, 218, 255])
    } else {
        image::Rgba([54, 54, 50, 255])
    };
    let caption_col = if is_light_bg {
        Rgba::rgb(42, 42, 40)
    } else {
        Rgba::rgb(232, 230, 224)
    };
    let caption_h = (cell / 7).clamp(20, 34);

    for (idx, item) in inputs.iter().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let cx = gap + col * (cell + gap);
        let cy = gap + row * (cell + gap);

        for y in cy..cy + cell {
            for x in cx..cx + cell {
                let on_edge = x == cx || y == cy || x == cx + cell - 1 || y == cy + cell - 1;
                canvas.put_pixel(x, y, if on_edge { border_col } else { card_bg });
            }
        }

        let art_h = cell.saturating_sub(caption_h);
        let mut dim_label = String::new();
        if let Ok(img) = load_bytes_as_rgba(item.name, item.bytes) {
            dim_label = format!("{}x{}", img.width(), img.height());
            let pad = (art_h / 12).max(6);
            let inner_w = cell.saturating_sub(pad * 2).max(1);
            let inner_h = art_h.saturating_sub(pad * 2).max(1);
            let fitted = raster::resize_image(&img, inner_w, inner_h, ResizeMode::Fit);
            let ox = cx + (cell - fitted.width()) / 2;
            let oy = cy + (art_h - fitted.height()) / 2;
            image::imageops::overlay(&mut canvas, &fitted, i64::from(ox), i64::from(oy));
        }

        // Draw subtle caption separator and crisp filename + dimension caption strip.
        let sep_y = cy + art_h;
        if sep_y < cy + cell {
            for x in (cx + 1)..(cx + cell - 1) {
                canvas.put_pixel(x, sep_y, border_col);
            }
        }
        let stem = Path::new(item.name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(item.name);
        let caption = if dim_label.is_empty() {
            stem.to_owned()
        } else {
            format!("{stem} {dim_label}")
        };
        raster::draw_caption_text(
            &mut canvas,
            &caption,
            cx + 8,
            sep_y + caption_h.saturating_sub(9) / 2,
            cell.saturating_sub(16),
            caption_col,
        );
    }

    let fmt = if output_format.is_raster() || output_format == Format::Pdf {
        output_format
    } else {
        Format::Png
    };
    let encoded = raster::encode_rgba(&canvas, fmt, Some(92))?;
    Ok((encoded, total_w, total_h))
}

/// Assembles in-memory frames into a looping animated GIF and returns `(gif_bytes, frame_count)`.
pub fn assemble_gif_bytes(inputs: &[CombineInput<'_>], fps: u32) -> Result<(Vec<u8>, usize)> {
    if inputs.is_empty() {
        return Err(Error::InvalidRecipe {
            detail: "assemble-gif requires at least one frame".to_owned(),
        });
    }
    let mut frames_rgba = Vec::with_capacity(inputs.len());
    for item in inputs {
        frames_rgba.push(load_bytes_as_rgba(item.name, item.bytes)?);
    }
    let count = frames_rgba.len();
    let buf = assemble_gif_from_rgba(&frames_rgba, fps)?;
    Ok((buf, count))
}

/// Encodes already-decoded RGBA frames directly into a looping animated GIF without PNG round-trips.
pub(crate) fn assemble_gif_from_rgba(frames_rgba: &[RgbaImage], fps: u32) -> Result<Vec<u8>> {
    if frames_rgba.is_empty() {
        return Err(Error::InvalidRecipe {
            detail: "assemble-gif requires at least one frame".to_owned(),
        });
    }
    let target_w = frames_rgba.iter().map(RgbaImage::width).max().unwrap_or(64);
    let target_h = frames_rgba.iter().map(RgbaImage::height).max().unwrap_or(64);
    let delay_ms = (1000 / fps.clamp(1, 60)).max(16);

    let mut buf = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut buf);
        encoder
            .set_repeat(Repeat::Infinite)
            .map_err(|e| Error::codec("gif", e.to_string()))?;
        for raw in frames_rgba {
            let aligned = if raw.dimensions() == (target_w, target_h) {
                raw.clone()
            } else {
                raster::pad_image(raw, target_w, target_h, None, 0)
            };
            let frame = Frame::from_parts(aligned, 0, 0, Delay::from_numer_denom_ms(delay_ms, 1));
            encoder
                .encode_frame(frame)
                .map_err(|e| Error::codec("gif", e.to_string()))?;
        }
    }
    Ok(buf)
}

/// Assembles in-memory frames into a lossless looping Animated PNG (`.apng`).
pub fn assemble_apng_bytes(inputs: &[CombineInput<'_>], fps: u32) -> Result<(Vec<u8>, usize)> {
    if inputs.is_empty() {
        return Err(Error::InvalidRecipe {
            detail: "assemble-apng requires at least one frame".to_owned(),
        });
    }
    let mut frames_rgba = Vec::with_capacity(inputs.len());
    for item in inputs {
        frames_rgba.push(load_bytes_as_rgba(item.name, item.bytes)?);
    }
    let apng = crate::engines::raster_pro::encode_apng_frames(&frames_rgba, fps)?;
    Ok((apng, frames_rgba.len()))
}

/// Packs multiple creative assets (PNG, SVG, PSD, Lottie, GLB, etc.) into a single texture atlas
/// PNG/WebP and writes its JSON coordinate manifest.
#[cfg(feature = "native")]
pub fn pack_atlas(
    inputs: &[PathBuf],
    output_image: &Path,
    output_manifest: Option<&Path>,
    padding: u32,
    max_width: u32,
) -> Result<AtlasManifest> {
    let loaded = load_paths(inputs)?;
    let refs: Vec<CombineInput<'_>> = loaded
        .iter()
        .map(|(name, bytes)| CombineInput { name, bytes })
        .collect();
    let out_fmt = output_image
        .extension()
        .and_then(|e| e.to_str())
        .and_then(|e| e.parse::<Format>().ok())
        .filter(|f| f.is_raster())
        .unwrap_or(Format::Png);
    let (encoded, manifest) = pack_atlas_bytes(&refs, out_fmt, padding, max_width)?;
    write_with_parents(output_image, &encoded)?;
    if let Some(manifest_path) = output_manifest {
        let json = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| Error::codec("atlas", e.to_string()))?;
        write_with_parents(manifest_path, &json)?;
    }
    Ok(manifest)
}

/// Renders a list of mixed assets (2D, SVG, PSD, Lottie, 3D GLB) into a clean studio contact sheet grid.
#[cfg(feature = "native")]
pub fn contact_sheet(
    inputs: &[PathBuf],
    output_image: &Path,
    columns: u32,
    cell_size: u32,
    gap: u32,
    background: Rgba,
) -> Result<(u32, u32)> {
    let loaded = load_paths(inputs)?;
    let refs: Vec<CombineInput<'_>> = loaded
        .iter()
        .map(|(name, bytes)| CombineInput { name, bytes })
        .collect();
    let out_fmt = output_image
        .extension()
        .and_then(|e| e.to_str())
        .and_then(|e| e.parse::<Format>().ok())
        .filter(|f| f.is_raster() || *f == Format::Pdf)
        .unwrap_or(Format::Png);
    let (encoded, w, h) =
        contact_sheet_bytes(&refs, out_fmt, columns, cell_size, gap, background)?;
    write_with_parents(output_image, &encoded)?;
    Ok((w, h))
}

/// Assembles multiple frames (PNG, SVG, WebP, etc.) into a looping animated GIF.
#[cfg(feature = "native")]
pub fn assemble_gif(inputs: &[PathBuf], output_gif: &Path, fps: u32) -> Result<usize> {
    let loaded = load_paths(inputs)?;
    let refs: Vec<CombineInput<'_>> = loaded
        .iter()
        .map(|(name, bytes)| CombineInput { name, bytes })
        .collect();
    let (buf, count) = assemble_gif_bytes(&refs, fps)?;
    write_with_parents(output_gif, &buf)?;
    Ok(count)
}

#[cfg(feature = "native")]
fn load_paths(paths: &[PathBuf]) -> Result<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let bytes = fs::read(path).map_err(|e| Error::io(path, e))?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("asset")
            .to_owned();
        out.push((name, bytes));
    }
    Ok(out)
}

fn load_bytes_as_rgba(name: &str, bytes: &[u8]) -> Result<RgbaImage> {
    let hint = Path::new(name);
    let fmt = Format::detect(Some(hint), bytes)?;
    if fmt.is_raster() {
        return raster::decode_rgba(bytes, fmt);
    }
    let png = process_bytes(bytes, Some(hint), &[], Some(Format::Png), None)?;
    raster::decode_rgba(&png.bytes, Format::Png)
}

#[cfg(feature = "native")]
fn write_with_parents(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    fs::write(path, bytes).map_err(|e| Error::io(path, e))
}
