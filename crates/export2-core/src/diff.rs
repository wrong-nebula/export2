//! Perceptual pixel and structural diffing across creative formats (`export2 diff`).

use std::collections::BTreeSet;
use std::path::Path;

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::engines::raster;
use crate::error::Result;
use crate::format::Format;
use crate::inspect::AssetInspection;
use crate::pipeline::{inspect_bytes, process_bytes};
use crate::recipe::ResizeMode;

/// Structural and perceptual pixel diff between two assets.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetDiff {
    /// Format of the `before` asset.
    pub before_format: Format,
    /// Format of the `after` asset.
    pub after_format: Format,
    /// Byte size delta (`after - before`).
    pub byte_delta: i64,
    /// Percentage byte size change.
    pub byte_delta_pct: f64,
    /// Dimensions before (`[w, h]`), if applicable.
    pub before_dimensions: Option<[u32; 2]>,
    /// Dimensions after (`[w, h]`), if applicable.
    pub after_dimensions: Option<[u32; 2]>,
    /// Layer/node names added in `after`.
    pub added_layers: Vec<String>,
    /// Layer/node names removed from `before`.
    pub removed_layers: Vec<String>,
    /// Palette colors added in `after`.
    pub added_colors: Vec<String>,
    /// Palette colors removed from `before`.
    pub removed_colors: Vec<String>,
    /// 3D triangle count delta (`after - before`), when comparing 3D scenes.
    pub triangle_delta: Option<i64>,
    /// Percentage of pixels differing above noise floor (`0.0..=100.0`).
    pub changed_pixel_pct: f64,
    /// Root-mean-square per-channel error (`0.0..=255.0`).
    pub rmse: f64,
    /// Maximum single-channel absolute difference (`0..=255`).
    pub max_channel_delta: u8,
}

/// Output of [`diff_bytes`], containing the structured report and an optional PNG heatmap.
#[derive(Debug, Clone)]
pub struct DiffResult {
    /// Structured visual + metadata diff metrics.
    pub diff: AssetDiff,
    /// Highlighted PNG heatmap visualizing changed pixels (when both assets can be rasterized).
    pub heatmap_png: Option<Vec<u8>>,
}

/// Compares two in-memory creative assets structurally and perceptually.
///
/// Works across PNG, JPEG, WebP, GIF, ICO, ICNS, PSD, SVG, Lottie, and 3D GLB/glTF.
///
/// # Errors
///
/// Returns an error if either asset cannot be inspected.
pub fn diff_bytes(
    before_bytes: &[u8],
    before_hint: Option<&Path>,
    after_bytes: &[u8],
    after_hint: Option<&Path>,
) -> Result<DiffResult> {
    let before = inspect_bytes(before_bytes, before_hint)?;
    let after = inspect_bytes(after_bytes, after_hint)?;

    let before_layers = collect_structure_names(&before);
    let after_layers = collect_structure_names(&after);
    let added_layers = after_layers.difference(&before_layers).cloned().collect();
    let removed_layers = before_layers.difference(&after_layers).cloned().collect();

    let before_colors: BTreeSet<String> = before.colors.iter().cloned().collect();
    let after_colors: BTreeSet<String> = after.colors.iter().cloned().collect();
    let added_colors = after_colors.difference(&before_colors).cloned().collect();
    let removed_colors = before_colors.difference(&after_colors).cloned().collect();

    let byte_delta = (after.byte_size as i64) - (before.byte_size as i64);
    let byte_delta_pct = if before.byte_size == 0 {
        0.0
    } else {
        ((byte_delta as f64) / (before.byte_size as f64) * 1000.0).round() / 10.0
    };

    let triangle_delta = match (&before.scene3d, &after.scene3d) {
        (Some(a), Some(b)) => Some((b.triangle_count as i64) - (a.triangle_count as i64)),
        _ => None,
    };

    let (changed_pixel_pct, rmse, max_channel_delta, heatmap_png) =
        match (
            render_to_rgba(before_bytes, before_hint, before.format),
            render_to_rgba(after_bytes, after_hint, after.format),
        ) {
            (Ok(img_a), Ok(img_b)) => compute_pixel_diff(&img_a, &img_b),
            _ => (0.0, 0.0, 0, None),
        };

    Ok(DiffResult {
        diff: AssetDiff {
            before_format: before.format,
            after_format: after.format,
            byte_delta,
            byte_delta_pct,
            before_dimensions: before.width.zip(before.height).map(|(w, h)| [w, h]),
            after_dimensions: after.width.zip(after.height).map(|(w, h)| [w, h]),
            added_layers,
            removed_layers,
            added_colors,
            removed_colors,
            triangle_delta,
            changed_pixel_pct,
            rmse,
            max_channel_delta,
        },
        heatmap_png,
    })
}

/// Compares two files on disk and optionally writes a PNG diff heatmap to `heatmap_out`.
#[cfg(feature = "native")]
pub fn diff_files(
    before_path: &Path,
    after_path: &Path,
    heatmap_out: Option<&Path>,
) -> Result<AssetDiff> {
    let before = std::fs::read(before_path).map_err(|e| crate::error::Error::io(before_path, e))?;
    let after = std::fs::read(after_path).map_err(|e| crate::error::Error::io(after_path, e))?;
    let res = diff_bytes(&before, Some(before_path), &after, Some(after_path))?;
    if let (Some(out), Some(png)) = (heatmap_out, res.heatmap_png) {
        if let Some(parent) = out.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| crate::error::Error::io(parent, e))?;
        }
        std::fs::write(out, png).map_err(|e| crate::error::Error::io(out, e))?;
    }
    Ok(res.diff)
}

fn collect_structure_names(info: &AssetInspection) -> BTreeSet<String> {
    let mut set: BTreeSet<String> = info.layers.iter().map(|l| l.name.clone()).collect();
    if let Some(scene) = &info.scene3d {
        for n in &scene.nodes {
            set.insert(n.clone());
        }
    }
    set
}

fn render_to_rgba(bytes: &[u8], hint: Option<&Path>, format: Format) -> Result<RgbaImage> {
    if format.is_raster() {
        return raster::decode_rgba(bytes, format);
    }
    let rendered = process_bytes(bytes, hint, &[], Some(Format::Png), None)?;
    raster::decode_rgba(&rendered.bytes, Format::Png)
}

fn compute_pixel_diff(img_a: &RgbaImage, img_b: &RgbaImage) -> (f64, f64, u8, Option<Vec<u8>>) {
    let w = img_a.width().max(img_b.width()).max(1);
    let h = img_a.height().max(img_b.height()).max(1);
    let a = if img_a.dimensions() == (w, h) {
        img_a.clone()
    } else {
        raster::resize_image(img_a, w, h, ResizeMode::Exact)
    };
    let b = if img_b.dimensions() == (w, h) {
        img_b.clone()
    } else {
        raster::resize_image(img_b, w, h, ResizeMode::Exact)
    };

    let mut heatmap = RgbaImage::new(w, h);
    let total_pixels = (w as usize) * (h as usize);
    let mut changed_pixels = 0usize;
    let mut sq_err_sum = 0.0_f64;
    let mut max_delta = 0u8;

    for y in 0..h {
        for x in 0..w {
            let pa = a.get_pixel(x, y);
            let pb = b.get_pixel(x, y);
            let dr = pa[0].abs_diff(pb[0]);
            let dg = pa[1].abs_diff(pb[1]);
            let db = pa[2].abs_diff(pb[2]);
            let da = pa[3].abs_diff(pb[3]);
            let peak = dr.max(dg).max(db).max(da);
            max_delta = max_delta.max(peak);

            sq_err_sum += f64::from(dr).powi(2)
                + f64::from(dg).powi(2)
                + f64::from(db).powi(2)
                + f64::from(da).powi(2);

            if peak > 4 {
                changed_pixels += 1;
                let intensity = peak.max(140);
                heatmap.put_pixel(x, y, image::Rgba([intensity, 28, 48, 255]));
            } else {
                let luma = (0.2126 * f32::from(pb[0])
                    + 0.7152 * f32::from(pb[1])
                    + 0.0722 * f32::from(pb[2]))
                .round() as u8;
                let muted = luma / 2 + 64;
                heatmap.put_pixel(x, y, image::Rgba([muted, muted, muted, pb[3].max(90)]));
            }
        }
    }

    let changed_pct = ((changed_pixels as f64 / total_pixels as f64) * 10_000.0).round() / 100.0;
    let rmse = ((sq_err_sum / (total_pixels as f64 * 4.0)).sqrt() * 100.0).round() / 100.0;
    let heatmap_png = raster::encode_rgba(&heatmap, Format::Png, None).ok();
    (changed_pct, rmse, max_delta, heatmap_png)
}
