//! Perceptual pixel and structural diffing across creative formats (`export2 diff`).

use std::borrow::Cow;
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

/// Entry-level SHA-256 structural diff between two archive or package containers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveDiff {
    /// File paths added in `after`.
    pub added_entries: Vec<String>,
    /// File paths removed from `before`.
    pub removed_entries: Vec<String>,
    /// File paths present in both archives whose SHA-256 payload changed.
    pub modified_entries: Vec<String>,
    /// Number of entries with identical SHA-256 content in both archives.
    pub unchanged_count: usize,
    /// Whether the deterministic Merkle `root_sha256` matches across both containers.
    pub root_hash_matches: bool,
}

/// Structural, privacy, and latency regression diff between two email, feed, or web capture assets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WebDiff {
    /// Item count in `before`.
    pub item_count_before: usize,
    /// Item count in `after`.
    pub item_count_after: usize,
    /// Item keys (URL, Message-ID, or title) added in `after`.
    pub added_items: Vec<String>,
    /// Item keys removed from `before`.
    pub removed_items: Vec<String>,
    /// Change in detected PII findings (`after - before`).
    pub pii_delta: i64,
    /// Change in detected tracking findings (`after - before`).
    pub tracking_delta: i64,
    /// Change in HTTP `>= 400` error responses (`after - before`).
    pub error_count_delta: i64,
    /// P95 latency in milliseconds for `before` (when timing data is present).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p95_ms_before: Option<f64>,
    /// P95 latency in milliseconds for `after` (when timing data is present).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p95_ms_after: Option<f64>,
    /// P95 latency delta in milliseconds (`after - before`), positive = slower.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p95_delta_ms: Option<f64>,
}

/// Structural, severity, privacy, and latency regression diff between two log/telemetry streams.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogDiff {
    /// Entry count in `before`.
    pub entry_count_before: usize,
    /// Entry count in `after`.
    pub entry_count_after: usize,
    /// Change in `ERROR` + `FATAL` entries (`after - before`).
    pub error_delta: i64,
    /// Change in `WARN` entries (`after - before`).
    pub warn_delta: i64,
    /// Change in detected PII findings (`after - before`).
    pub pii_delta: i64,
    /// Services present in `after` but not `before`.
    pub added_services: Vec<String>,
    /// Services present in `before` but not `after`.
    pub removed_services: Vec<String>,
    /// P95 duration in milliseconds for `before` (when timing data is present).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p95_ms_before: Option<f64>,
    /// P95 duration in milliseconds for `after` (when timing data is present).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p95_ms_after: Option<f64>,
    /// P95 duration delta in milliseconds (`after - before`), positive = slower.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p95_delta_ms: Option<f64>,
    /// Normalized log message patterns present in `after` but not `before` (up to 8).
    #[serde(default)]
    pub new_patterns: Vec<String>,
    /// Normalized log message patterns present in `before` but not `after` (up to 8).
    #[serde(default)]
    pub resolved_patterns: Vec<String>,
}

/// Structural, expiry, and private-key leak diff between two PKI, key, token, or SBOM files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityDiff {
    /// Item count in `before`.
    pub item_count_before: usize,
    /// Item count in `after`.
    pub item_count_after: usize,
    /// Change in private-key findings (`after - before`).
    pub private_key_delta: i64,
    /// Change in expired items (`after - before`).
    pub expired_delta: i64,
    /// Change in weak-algorithm findings (`after - before`).
    pub weak_findings_delta: i64,
    /// Items added in `after` (up to 16).
    #[serde(default)]
    pub added_items: Vec<String>,
    /// Items removed from `before` (up to 16).
    #[serde(default)]
    pub removed_items: Vec<String>,
}

/// Structural, volume, endpoint, and security-finding diff between two packet, flow, DNS, or proxy files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkDiff {
    /// Record count in `before`.
    pub record_count_before: usize,
    /// Record count in `after`.
    pub record_count_after: usize,
    /// Change in total observed bytes (`after - before`).
    pub bytes_delta: i64,
    /// Change in detected unmasked `IPv4` findings (`after - before`).
    pub ip_findings_delta: i64,
    /// Change in insecure port/rule findings (`after - before`).
    pub insecure_delta: i64,
    /// Endpoints present in `after` but not `before` (up to 16).
    #[serde(default)]
    pub added_endpoints: Vec<String>,
    /// Endpoints present in `before` but not `after` (up to 16).
    #[serde(default)]
    pub removed_endpoints: Vec<String>,
}

/// Structural, pinning, secret-leak, and hardening diff between two `DevOps`, `IaC`, or API schema files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevopsDiff {
    /// Item count in `before`.
    pub item_count_before: usize,
    /// Item count in `after`.
    pub item_count_after: usize,
    /// Change in unpinned image/action references (`after - before`).
    pub unpinned_delta: i64,
    /// Change in hardcoded secret findings (`after - before`).
    pub secrets_delta: i64,
    /// Change in security hardening findings (`after - before`).
    pub security_delta: i64,
    /// Resources, endpoints, or schema types added in `after` (up to 16).
    #[serde(default)]
    pub added_items: Vec<String>,
    /// Resources, endpoints, or schema types removed from `before` (up to 16).
    #[serde(default)]
    pub removed_items: Vec<String>,
    /// Items whose image, ports, fields, or schema types changed between `before` and `after` (up to 16).
    #[serde(default)]
    pub modified_items: Vec<String>,
    /// API schema breaking changes detected across `OpenAPI`, `GraphQL`, or `Protobuf` (removed endpoints/types/fields or type changes, up to 16).
    #[serde(default)]
    pub breaking_changes: Vec<String>,
}

/// Structural, cashflow, balance, and PII diff between two financial statements, payment batches, ledgers, or XBRL filings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinanceDiff {
    /// Transaction count in `before`.
    pub txn_count_before: usize,
    /// Transaction count in `after`.
    pub txn_count_after: usize,
    /// Change in net cashflow (`after - before`).
    pub net_cashflow_delta: f64,
    /// Change in total inflows (`after - before`).
    #[serde(default)]
    pub inflow_delta: f64,
    /// Change in total outflows (`after - before`).
    #[serde(default)]
    pub outflow_delta: f64,
    /// Change in unmasked PII findings (`after - before`).
    pub pii_delta: i64,
    /// Change in unbalanced entries/mismatches (`after - before`).
    pub unbalanced_delta: i64,
    /// Top per-category cashflow deltas (`(category, after - before)` sorted by absolute change, up to 12).
    #[serde(default)]
    pub category_deltas: Vec<(String, f64)>,
    /// Transactions present in `after` but not `before` (up to 16).
    #[serde(default)]
    pub added_txns: Vec<String>,
    /// Transactions present in `before` but not `after` (up to 16).
    #[serde(default)]
    pub removed_txns: Vec<String>,
}

/// Structural bibliography, citation, and knowledge-graph diff between two academic files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcademicDiff {
    /// Citation count in `before`.
    pub citations_before: usize,
    /// Citation count in `after`.
    pub citations_after: usize,
    /// Citations newly added in `after`.
    pub citations_added: usize,
    /// Citations removed from `before`.
    pub citations_removed: usize,
    /// Citations present in both whose metadata changed.
    pub citations_changed: usize,
    /// RDF triples added in `after`.
    pub triples_added: usize,
    /// RDF triples removed from `before`.
    pub triples_removed: usize,
    /// Change in knowledge-graph node count (`after - before`).
    pub nodes_delta: i64,
    /// Change in knowledge-graph edge count (`after - before`).
    pub edges_delta: i64,
    /// Change in manuscript section count (`after - before`).
    pub sections_delta: i64,
    /// Change in citations carrying a DOI (`after - before`).
    pub doi_delta: i64,
    /// Added citation keys (up to 16).
    #[serde(default)]
    pub added_keys: Vec<String>,
    /// Removed citation keys (up to 16).
    #[serde(default)]
    pub removed_keys: Vec<String>,
}

/// Structural tensor, parameter, VRAM, dataset, vocabulary, PII, and eval diff between two AI/ML files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MlDiff {
    /// Tensor count in `before`.
    pub tensors_before: usize,
    /// Tensor count in `after`.
    pub tensors_after: usize,
    /// Change in total parameter count (`after - before`).
    pub param_delta: i64,
    /// Change in estimated inference VRAM in megabytes (`after - before`).
    pub vram_delta_mb: f64,
    /// Change in dataset example count (`after - before`).
    pub examples_delta: i64,
    /// Change in tokenizer vocabulary size (`after - before`).
    pub vocab_delta: i64,
    /// Change in detected PII/secret findings (`after - before`).
    pub pii_delta: i64,
    /// Change in mean benchmark evaluation score (`after - before`) when both carry eval tasks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean_eval_delta: Option<f64>,
    /// Tensor names present in `after` but not `before` (up to 16).
    #[serde(default)]
    pub added_tensors: Vec<String>,
    /// Tensor names present in `before` but not `after` (up to 16).
    #[serde(default)]
    pub removed_tensors: Vec<String>,
}

/// Structural clinical, biosignal, and HIPAA PHI diff between two medical files.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MedDiff {
    /// Change in patient record count (`after - before`).
    pub patients_delta: i64,
    /// Change in clinical observation count (`after - before`).
    pub observations_delta: i64,
    /// Change in abnormal/critical observation count (`after - before`).
    pub abnormal_delta: i64,
    /// Change in biosignal channel count (`after - before`).
    pub channels_delta: i64,
    /// Change in detected HIPAA PHI findings (`after - before`).
    pub phi_delta: i64,
    /// Observation codes present in `after` but not `before` (up to 16).
    #[serde(default)]
    pub added_codes: Vec<String>,
    /// Observation codes present in `before` but not `after` (up to 16).
    #[serde(default)]
    pub removed_codes: Vec<String>,
}

/// Structural diff between two game dev, voxel, mocap, level, atlas, material, or dialogue files.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameDiff {
    /// Change in layer count (`after - before`).
    pub layers_delta: i64,
    /// Change in frame count (`after - before`).
    pub frames_delta: i64,
    /// Change in voxel count (`after - before`).
    pub voxels_delta: i64,
    /// Change in region/glyph/entity count (`after - before`).
    pub regions_delta: i64,
    /// Change in broken-reference issue count (`after - before`).
    pub issues_delta: i64,
    /// Named items present in `after` but not `before` (up to 16).
    #[serde(default)]
    pub added_items: Vec<String>,
    /// Named items present in `before` but not `after` (up to 16).
    #[serde(default)]
    pub removed_items: Vec<String>,
}

/// Structural diff between two automotive, robotics, CAN, ROS, GNSS, or `IoT` telemetry files.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryDiff {
    /// Change in message/frame count (`after - before`).
    pub messages_delta: i64,
    /// Change in signal definition count (`after - before`).
    pub signals_delta: i64,
    /// Change in robot link count (`after - before`).
    pub links_delta: i64,
    /// Change in bus error / bad checksum count (`after - before`).
    pub errors_delta: i64,
    /// Change in recording duration in seconds (`after - before`).
    pub duration_delta_sec: f64,
    /// Topics, CAN IDs, or links added in `after` (up to 16).
    #[serde(default)]
    pub added_channels: Vec<String>,
    /// Topics, CAN IDs, or links removed from `before` (up to 16).
    #[serde(default)]
    pub removed_channels: Vec<String>,
}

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
    /// Entry-level SHA-256 structural diff when comparing two archives or software packages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_diff: Option<ArchiveDiff>,
    /// Structural, privacy, and latency diff when comparing two email, feed, or web capture assets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_diff: Option<WebDiff>,
    /// Structural, severity, privacy, and latency diff when comparing two log, trace, or metric streams.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_diff: Option<LogDiff>,
    /// Structural, expiry, and private-key leak diff when comparing two security/PKI/SBOM files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub security_diff: Option<SecurityDiff>,
    /// Structural, volume, endpoint, and security diff when comparing two packet/flow/DNS/proxy files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_diff: Option<NetworkDiff>,
    /// Structural, pinning, secret-leak, and hardening diff when comparing two `DevOps`/`IaC`/schema files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub devops_diff: Option<DevopsDiff>,
    /// Structural, cashflow, reconciliation, and PII diff when comparing two finance/banking/accounting files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finance_diff: Option<FinanceDiff>,
    /// Structural citation, manuscript, and knowledge-graph diff when comparing two academic files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub academic_diff: Option<AcademicDiff>,
    /// Structural tensor, VRAM, dataset, vocabulary, PII, and eval diff when comparing two AI/ML files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ml_diff: Option<MlDiff>,
    /// Structural clinical, biosignal, and HIPAA PHI diff when comparing two medical files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub med_diff: Option<MedDiff>,
    /// Structural game dev diff when comparing two voxel, mocap, level, atlas, material, or dialogue files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_diff: Option<GameDiff>,
    /// Structural telemetry/robotics diff when comparing two CAN, ROS, URDF, GNSS, or `IoT` files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telemetry_diff: Option<TelemetryDiff>,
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
#[expect(clippy::too_many_lines, reason = "dispatches perceptual and domain-specific structural diffs")]
pub fn diff_bytes(
    before_bytes: &[u8],
    before_hint: Option<&Path>,
    after_bytes: &[u8],
    after_hint: Option<&Path>,
) -> Result<DiffResult> {
    // Decode raster inputs once and reuse the RGBA buffer for both inspection and pixel diff.
    let inspect_and_render =
        |bytes: &[u8], hint: Option<&Path>| -> Result<(AssetInspection, Option<RgbaImage>)> {
            let fmt = Format::detect(hint, bytes)?;
            if fmt.is_raster()
                && !matches!(fmt, Format::Gif | Format::Apng | Format::Ico | Format::Icns)
                && let Ok(img) = raster::decode_rgba(bytes, fmt)
            {
                let info = raster::inspect_rgba(&img, fmt, bytes.len());
                return Ok((info, Some(img)));
            }
            let info = inspect_bytes(bytes, hint)?;
            let rendered = render_to_rgba(bytes, hint, info.format).ok();
            Ok((info, rendered))
        };

    #[cfg(feature = "native")]
    let (before_res, after_res) = rayon::join(
        || inspect_and_render(before_bytes, before_hint),
        || inspect_and_render(after_bytes, after_hint),
    );
    #[cfg(not(feature = "native"))]
    let (before_res, after_res) = (
        inspect_and_render(before_bytes, before_hint),
        inspect_and_render(after_bytes, after_hint),
    );
    let (before, before_img) = before_res?;
    let (after, after_img) = after_res?;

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

    let archive_diff = if before.format.is_archive() && after.format.is_archive() {
        crate::engines::archive::diff_archives(before.format, before_bytes, after.format, after_bytes)
    } else {
        None
    };

    let web_diff = if before.format.is_web() && after.format.is_web() {
        crate::engines::web::diff_web(before.format, before_bytes, after.format, after_bytes)
    } else {
        None
    };

    let log_diff = if before.format.is_log() && after.format.is_log() {
        crate::engines::logs::diff_logs(before.format, before_bytes, after.format, after_bytes)
    } else {
        None
    };

    let security_diff = if before.format.is_security() && after.format.is_security() {
        crate::engines::security::diff_security(before.format, before_bytes, after.format, after_bytes)
    } else {
        None
    };

    let network_diff = if before.format.is_network() && after.format.is_network() {
        crate::engines::network::diff_network(before.format, before_bytes, after.format, after_bytes)
    } else {
        None
    };

    let devops_diff = if before.format.is_devops() && after.format.is_devops() {
        crate::engines::devops::diff_devops(before.format, before_bytes, after.format, after_bytes)
    } else {
        None
    };

    let finance_diff = if before.format.is_finance() && after.format.is_finance() {
        crate::engines::finance::diff_finance(before.format, before_bytes, after.format, after_bytes)
    } else {
        None
    };

    let academic_diff = if before.format.is_academic() && after.format.is_academic() {
        crate::engines::academic::diff_academic(
            before.format,
            before_bytes,
            after.format,
            after_bytes,
        )
    } else {
        None
    };

    let ml_diff = if before.format.is_ml() && after.format.is_ml() {
        crate::engines::ml::diff_ml(before.format, before_bytes, after.format, after_bytes)
    } else {
        None
    };

    let med_diff = if before.format.is_med() && after.format.is_med() {
        crate::engines::med::diff_med(before.format, before_bytes, after.format, after_bytes)
    } else {
        None
    };

    let game_diff = if before.format.is_game() && after.format.is_game() {
        crate::engines::game::diff_game(before.format, before_bytes, after.format, after_bytes)
    } else {
        None
    };

    let telemetry_diff = if before.format.is_telemetry() && after.format.is_telemetry() {
        crate::engines::telemetry::diff_telemetry(before.format, before_bytes, after.format, after_bytes)
    } else {
        None
    };

    let (changed_pixel_pct, rmse, max_channel_delta, heatmap_png) = match (before_img, after_img) {
        (Some(img_a), Some(img_b)) => compute_pixel_diff(&img_a, &img_b),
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
            archive_diff,
            web_diff,
            log_diff,
            security_diff,
            network_diff,
            devops_diff,
            finance_diff,
            academic_diff,
            ml_diff,
            med_diff,
            game_diff,
            telemetry_diff,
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
    if let Some(arch) = &info.archive {
        for e in &arch.entries {
            set.insert(e.path.clone());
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
    let a: Cow<'_, RgbaImage> = if img_a.dimensions() == (w, h) {
        Cow::Borrowed(img_a)
    } else {
        Cow::Owned(raster::resize_image(img_a, w, h, ResizeMode::Exact))
    };
    let b: Cow<'_, RgbaImage> = if img_b.dimensions() == (w, h) {
        Cow::Borrowed(img_b)
    } else {
        Cow::Owned(raster::resize_image(img_b, w, h, ResizeMode::Exact))
    };

    let total_pixels = (w as usize) * (h as usize);
    let a_raw = a.as_raw();
    let b_raw = b.as_raw();
    let mut heatmap_raw = vec![0u8; total_pixels * 4];
    let mut changed_pixels = 0usize;
    let mut sq_err_sum = 0u64;
    let mut max_delta = 0u8;

    for ((pa, pb), dst) in a_raw
        .chunks_exact(4)
        .zip(b_raw.chunks_exact(4))
        .zip(heatmap_raw.chunks_exact_mut(4))
    {
        let dr = pa[0].abs_diff(pb[0]);
        let dg = pa[1].abs_diff(pb[1]);
        let db = pa[2].abs_diff(pb[2]);
        let da = pa[3].abs_diff(pb[3]);
        let peak = dr.max(dg).max(db).max(da);
        max_delta = max_delta.max(peak);

        let sq = |delta: u8| -> u64 {
            let val = u64::from(delta);
            val * val
        };
        sq_err_sum += sq(dr) + sq(dg) + sq(db) + sq(da);

        if peak > 4 {
            changed_pixels += 1;
            dst[0] = peak.max(140);
            dst[1] = 28;
            dst[2] = 48;
            dst[3] = 255;
        } else {
            let luma = (0.2126 * f32::from(pb[0])
                + 0.7152 * f32::from(pb[1])
                + 0.0722 * f32::from(pb[2]))
            .round() as u8;
            let muted = luma / 2 + 64;
            dst[0] = muted;
            dst[1] = muted;
            dst[2] = muted;
            dst[3] = pb[3].max(90);
        }
    }

    let changed_pct = ((changed_pixels as f64 / total_pixels as f64) * 10_000.0).round() / 100.0;
    let rmse = ((sq_err_sum as f64 / (total_pixels as f64 * 4.0)).sqrt() * 100.0).round() / 100.0;
    let heatmap = RgbaImage::from_raw(w, h, heatmap_raw);
    let heatmap_png = heatmap.and_then(|img| raster::encode_rgba(&img, Format::Png, None).ok());
    (changed_pct, rmse, max_delta, heatmap_png)
}
