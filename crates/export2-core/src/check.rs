//! Declarative creative-asset policy linting & auto-fix (`export2 check [--fix]`).

#[cfg(feature = "native")]
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(feature = "native")]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
#[cfg(feature = "native")]
use walkdir::WalkDir;

#[cfg(feature = "native")]
use crate::error::Error;
use crate::error::Result;
use crate::format::Format;
use crate::inspect::AssetInspection;
use crate::pipeline::{inspect_bytes, process_bytes};
use crate::recipe::{LayerTarget, Operation, ResizeMode};

/// Creative asset budget & hygiene constraints enforced by [`check_path`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[expect(clippy::struct_excessive_bools, reason = "declarative asset policy toggles map 1:1 to CLI/MCP flags")]
pub struct AssetPolicy {
    /// Maximum allowed file size in bytes.
    #[serde(default)]
    pub max_bytes: Option<usize>,
    /// Maximum allowed pixel width (raster, PSD, SVG, Lottie).
    #[serde(default)]
    pub max_width: Option<u32>,
    /// Maximum allowed pixel height.
    #[serde(default)]
    pub max_height: Option<u32>,
    /// Flag assets that contain hidden layers (`visible == false`).
    #[serde(default)]
    pub forbid_hidden_layers: bool,
    /// Flag assets that contain animations or 3D animation clips.
    #[serde(default)]
    pub forbid_animations: bool,
    /// Maximum allowed 3D triangle count.
    #[serde(default)]
    pub max_triangles: Option<usize>,
    /// Maximum allowed document page/slide/chapter count.
    #[serde(default)]
    pub max_pages: Option<usize>,
    /// Flag documents that still contain author/creator metadata.
    #[serde(default)]
    pub forbid_author_metadata: bool,
    /// Maximum allowed dataset row count.
    #[serde(default)]
    pub max_rows: Option<usize>,
    /// Flag spreadsheets/datasets that contain unmasked PII (emails, phones, SSNs, IPs, secrets).
    #[serde(default)]
    pub forbid_pii: bool,
    /// Flag localization catalogs that have empty / missing translations.
    #[serde(default)]
    pub forbid_missing_translations: bool,
    /// Flag localization catalogs with mismatched placeholders (`%s`, `%@`, `{name}`) across locales.
    #[serde(default)]
    pub forbid_placeholder_mismatches: bool,
    /// Flag `.env` / config / localization files containing unmasked secrets or credentials.
    #[serde(default)]
    pub forbid_secrets: bool,
    /// Maximum allowed coordinate vertex count across geospatial features.
    #[serde(default)]
    pub max_vertices: Option<usize>,
    /// Flag geospatial files containing out-of-range WGS84 coordinates, non-finite values, or unclosed polygon rings.
    #[serde(default)]
    pub forbid_invalid_coords: bool,
    /// Maximum allowed coordinate fractional decimal places (RFC 7946 recommends `6`).
    #[serde(default)]
    pub max_coord_decimals: Option<u8>,
    /// Minimum mean Phred quality (`FASTQ`) or variant QUAL (`BioVCF`).
    #[serde(default)]
    pub min_bio_quality: Option<u8>,
    /// Maximum allowed ambiguous base (`N`/`X`) percentage (`0..=100`) in `FASTA`/`FASTQ`.
    #[serde(default)]
    pub max_ambiguous_pct: Option<u8>,
    /// Flag `PDB`/`mmCIF` structures containing solvent water (`HOH`) or `HETATM` ligands.
    #[serde(default)]
    pub forbid_water_hetatm: bool,
    /// Maximum allowed geometric entity count in 2D CAD, PCB, or CAM files.
    #[serde(default)]
    pub max_cad_entities: Option<usize>,
    /// Maximum allowed workpiece width or height in millimeters (machine bed limit).
    #[serde(default)]
    pub max_cad_width_mm: Option<f64>,
    /// Minimum allowed trace width, aperture, or drill diameter in millimeters (PCB/CNC DRC).
    #[serde(default)]
    pub min_cad_feature_mm: Option<f64>,
    /// Maximum allowed simultaneous polyphony in music/MIDI files (e.g. `16` for hardware synths).
    #[serde(default)]
    pub max_music_polyphony: Option<usize>,
    /// Maximum allowed total note count in music/MIDI files.
    #[serde(default)]
    pub max_music_notes: Option<usize>,
    /// Flag archive/package files containing path traversal (`..`), absolute roots, backslashes, or symlinks.
    #[serde(default)]
    pub forbid_unsafe_archive_paths: bool,
    /// Flag archive/package files containing OS junk (`.DS_Store`, `__MACOSX/`, `Thumbs.db`, `._*`).
    #[serde(default)]
    pub forbid_archive_junk: bool,
    /// Maximum allowed entry count inside an archive or package.
    #[serde(default)]
    pub max_archive_entries: Option<usize>,
    /// Flag archive/package files containing executable permission bits (`mode & 0o111 != 0`).
    #[serde(default)]
    pub forbid_archive_executables: bool,
    /// Maximum allowed decompression expansion ratio (`uncompressed / compressed`, zip-bomb guard).
    #[serde(default)]
    pub max_archive_expansion_ratio: Option<f64>,
    /// Flag email, feed, or web capture files containing unredacted PII (emails, tokens, cookies, IPs).
    #[serde(default)]
    pub forbid_web_pii: bool,
    /// Flag email, feed, or web capture files containing tracking headers or `utm_*`/`fbclid`/`gclid` parameters.
    #[serde(default)]
    pub forbid_web_tracking: bool,
    /// Maximum allowed messages, feed items, or HTTP capture entries.
    #[serde(default)]
    pub max_web_items: Option<usize>,
    /// Flag emails whose SPF/DKIM/DMARC authentication headers report `fail`.
    #[serde(default)]
    pub forbid_web_auth_fail: bool,
    /// Maximum allowed P95 HTTP request latency in milliseconds (HAR/WARC captures).
    #[serde(default)]
    pub max_web_p95_ms: Option<f64>,
    /// Flag log, trace, or metric files containing unredacted PII (emails, secret tokens, `IPv4s`).
    #[serde(default)]
    pub forbid_log_pii: bool,
    /// Maximum allowed `ERROR` + `FATAL` entries in a log or trace file.
    #[serde(default)]
    pub max_log_errors: Option<usize>,
    /// Maximum allowed P95 span/request latency in milliseconds in log or trace files.
    #[serde(default)]
    pub max_log_p95_ms: Option<f64>,
    /// Maximum allowed entry count in a log, trace, flamegraph, or metric file.
    #[serde(default)]
    pub max_log_entries: Option<usize>,
    /// Flag PEM/JWK/SSH/PGP files containing exposed private key blocks or secret JWK components.
    #[serde(default)]
    pub forbid_private_keys: bool,
    /// Flag expired X.509 certificates or JWTs.
    #[serde(default)]
    pub forbid_expired_certs: bool,
    /// Flag weak cryptographic algorithms (`alg=none`, `MD5`, `SHA1`, `<2048`-bit RSA).
    #[serde(default)]
    pub forbid_weak_alg: bool,
    /// Flag SBOM components carrying strong copyleft licenses (`GPL`, `AGPL`, `SSPL`, `EUPL`, `CPAL`).
    #[serde(default)]
    pub forbid_copyleft: bool,
    /// Flag X.509 PEM certificate bundles whose issuer->subject chain linkage is broken or unordered.
    #[serde(default)]
    pub require_valid_chain: bool,
    /// Flag insecure cleartext ports (`21`, `23`, `80`) in packet captures, firewalls, or proxy configs.
    #[serde(default)]
    pub forbid_insecure_ports: bool,
    /// Flag unmasked `IPv4` addresses in network captures, flows, DNS, or proxy files.
    #[serde(default)]
    pub forbid_net_ips: bool,
    /// Maximum allowed record count in a network capture, flow, DNS, or config file.
    #[serde(default)]
    pub max_net_records: Option<usize>,
    /// Flag unpinned `:latest` / tagless container images or `@main`/`@master` `GitHub` Actions refs.
    #[serde(default)]
    pub forbid_unpinned_images: bool,
    /// Flag hardcoded secrets or credentials in `DevOps`, `K8s`, Compose, Terraform, or CI workflow files.
    #[serde(default)]
    pub forbid_devops_secrets: bool,
    /// Flag unhardened `DevOps` files (root containers, `privileged: true`, `0.0.0.0/0`, missing limits, `write-all`).
    #[serde(default)]
    pub require_hardened_devops: bool,
    /// Flag circular dependency chains across stages, Compose services, Terraform resources, CI jobs, or schemas.
    #[serde(default)]
    pub forbid_cyclic_devops_deps: bool,
    /// Flag unmasked IBANs, account/routing numbers, PANs, or SSNs in financial statements, payments, or ledgers.
    #[serde(default)]
    pub forbid_fin_pii: bool,
    /// Flag unbalanced double-entry postings or opening/closing statement balance mismatches.
    #[serde(default)]
    pub require_balanced_ledger: bool,
    /// Flag duplicate financial transactions sharing `FITID` or `(date, amount, payee)`.
    #[serde(default)]
    pub forbid_fin_duplicates: bool,
    /// Flag invalid ISO 13616 IBAN MOD-97 or US ABA 9-digit routing check digits in financial files.
    #[serde(default)]
    pub forbid_fin_invalid_ids: bool,
    /// Flag invalid DOI syntax, ORCID ISO 7064 MOD 11-2, ISBN-10/13, or ISSN check digits in academic files.
    #[serde(default)]
    pub forbid_acad_invalid_ids: bool,
    /// Flag unstripped `LaTeX` `\todo`/`\fixme`/`\draft` markers, Org `TODO`/`COMMENT` sections, or draft comments.
    #[serde(default)]
    pub forbid_acad_drafts: bool,
    /// Flag citations missing a DOI or manuscripts containing unresolved `\cite{key}` references.
    #[serde(default)]
    pub forbid_acad_missing_doi: bool,
    /// Flag manuscripts containing unresolved `\cite{key}` or `[cite:@key]` references (auto-fixable via `--fix`).
    #[serde(default)]
    pub forbid_acad_broken_citations: bool,
    /// Flag AI/ML datasets, model cards, or weight metadata containing unmasked PII or API keys (auto-fixable via `--fix`).
    #[serde(default)]
    pub forbid_ml_pii: bool,
    /// Flag tensor weight files (`Safetensors`, `NumPy`, `ONNX`) containing `NaN` or `Inf` values (auto-fixable via `--fix`).
    #[serde(default)]
    pub forbid_ml_nan: bool,
    /// Flag AI/ML weight artifacts containing unsafe Python pickle headers or `data.pkl` signatures.
    #[serde(default)]
    pub forbid_ml_pickle: bool,
    /// Maximum allowed estimated inference VRAM footprint in megabytes for AI/ML weight files.
    #[serde(default)]
    pub max_ml_vram_mb: Option<f64>,
    /// Flag clinical, biosignal, or medical imaging files containing unredacted HIPAA Safe Harbor PHI (auto-fixable via `--fix`).
    #[serde(default)]
    pub forbid_hipaa_phi: bool,
    /// Flag clinical records containing abnormal or critical laboratory/vital observations.
    #[serde(default)]
    pub forbid_med_abnormal: bool,
    /// Flag DICOM imaging files containing odd-group vendor private tags (auto-fixable via `--fix`).
    #[serde(default)]
    pub forbid_dicom_private_tags: bool,
    /// Flag Tiled `.tmx`, `LDtk`, or `Aseprite` game assets containing hidden layers (auto-fixable via `--fix`).
    #[serde(default)]
    pub forbid_game_hidden_layers: bool,
    /// Flag game assets with broken Yarn jumps, out-of-bounds atlas regions, or non-portable MTL texture paths.
    #[serde(default)]
    pub forbid_game_missing_refs: bool,
    /// Maximum allowed animation/mocap frame count in `BVH` or `Aseprite` assets (auto-fixable via `--fix`).
    #[serde(default)]
    pub max_game_frames: Option<usize>,
    /// Flag CAN `ErrorFrame` entries, corrupt NMEA checksums, or non-finite `IoT` samples (auto-fixable via `--fix`).
    #[serde(default)]
    pub forbid_telem_errors: bool,
    /// Flag high-precision (`>= 4` dp) unmasked GPS coordinates in NMEA or `MAVLink` waypoints (auto-fixable via `--fix`).
    #[serde(default)]
    pub forbid_telem_gps_pii: bool,
    /// Flag URDF/SDF links missing inertial mass or revolute/prismatic joints missing `<limit>` bounds (auto-fixable via `--fix`).
    #[serde(default)]
    pub forbid_robot_invalid_joints: bool,
}

/// A single budget violation detected on an asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyViolation {
    /// Machine-readable rule identifier (e.g. `max-bytes`, `hidden-layers`).
    pub code: String,
    /// Human-readable explanation.
    pub message: String,
    /// Whether `--fix` can automatically remediate this violation.
    pub fixable: bool,
}

/// Per-file check outcome.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckedFile {
    /// Path to the inspected asset.
    pub path: PathBuf,
    /// Detected format.
    pub format: Format,
    /// Violations remaining after optional auto-fix.
    pub violations: Vec<PolicyViolation>,
    /// Whether auto-fix modified this file in place.
    pub fixed: bool,
    /// Operations applied during auto-fix, if any.
    pub applied_fixes: Vec<String>,
}

/// Aggregate report returned by [`check_path`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CheckReport {
    /// Total supported assets checked.
    pub checked_files: usize,
    /// Files passing all policy constraints.
    pub passed_files: usize,
    /// Files modified by `--fix`.
    pub fixed_files: usize,
    /// Per-file details for files with violations or applied fixes.
    pub results: Vec<CheckedFile>,
}

impl CheckReport {
    /// Returns `true` when zero policy violations remain across all checked files.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.results.iter().all(|r| r.violations.is_empty())
    }
}

/// Outcome of checking (and optionally auto-fixing) an in-memory asset against [`AssetPolicy`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckedBytesResult {
    /// Asset name hint.
    pub name: String,
    /// Detected format.
    pub format: Format,
    /// Input byte length.
    pub before_bytes: usize,
    /// Output byte length (equals `before_bytes` if not fixed).
    pub after_bytes: usize,
    /// Violations remaining after optional auto-fix.
    pub violations: Vec<PolicyViolation>,
    /// Whether auto-fix modified this asset.
    pub fixed: bool,
    /// Operations applied during auto-fix.
    pub applied_fixes: Vec<String>,
    /// Fixed output bytes when `fixed == true`.
    #[serde(skip)]
    pub fixed_bytes: Option<Vec<u8>>,
}

/// Checks an in-memory asset against `policy` and optionally returns repaired bytes (WASM-safe).
pub fn check_bytes(
    name: &str,
    bytes: &[u8],
    policy: &AssetPolicy,
    fix: bool,
) -> Result<CheckedBytesResult> {
    let hint = Path::new(name);
    let info = inspect_bytes(bytes, Some(hint))?;
    let mut violations = evaluate_policy(&info, policy);
    let mut fixed = false;
    let mut applied_fixes = Vec::new();
    let mut fixed_bytes = None;
    let mut after_bytes = info.byte_size;

    if fix && !violations.is_empty() && info.format != Format::Psd {
        let fix_ops = build_fix_ops(&info, policy, &violations);
        if !fix_ops.is_empty()
            && let Ok(processed) = process_bytes(bytes, Some(hint), &fix_ops, Some(info.format), Some(86))
        {
            fixed = true;
            applied_fixes = processed.applied_ops;
            after_bytes = processed.bytes.len();
            violations = evaluate_policy(&processed.after, policy);
            fixed_bytes = Some(processed.bytes);
        }
    }

    Ok(CheckedBytesResult {
        name: name.to_owned(),
        format: info.format,
        before_bytes: info.byte_size,
        after_bytes,
        violations,
        fixed,
        applied_fixes,
        fixed_bytes,
    })
}

/// Checks a single file or recursively scans a directory against `policy`.
///
/// When `fix` is `true`, automatically repairs fixable violations (strips hidden layers,
/// strips animations, resizes oversized assets, optimizes SVGs/Lotties, compresses rasters) in place.
///
/// # Errors
///
/// Returns [`Error::Io`] if `input` does not exist.
#[cfg(feature = "native")]
pub fn check_path(input: &Path, policy: &AssetPolicy, fix: bool) -> Result<CheckReport> {
    if !input.exists() {
        return Err(Error::io(
            input,
            std::io::Error::new(std::io::ErrorKind::NotFound, "input path does not exist"),
        ));
    }

    let files: Vec<PathBuf> = if input.is_file() {
        vec![input.to_path_buf()]
    } else {
        WalkDir::new(input)
            .into_iter()
            .filter_map(std::result::Result::ok)
            .filter(|e| e.file_type().is_file())
            .map(|e| e.path().to_path_buf())
            .collect()
    };

    let outcomes: Vec<Option<CheckedFile>> = files
        .par_iter()
        .map(|path| check_single_file(path, policy, fix))
        .collect();

    let mut report = CheckReport::default();
    for item in outcomes.into_iter().flatten() {
        report.checked_files += 1;
        if item.fixed {
            report.fixed_files += 1;
        }
        if item.violations.is_empty() {
            report.passed_files += 1;
            if item.fixed {
                report.results.push(item);
            }
        } else {
            report.results.push(item);
        }
    }
    report.results.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(report)
}

#[cfg(feature = "native")]
fn check_single_file(path: &Path, policy: &AssetPolicy, fix: bool) -> Option<CheckedFile> {
    let bytes = fs::read(path).ok()?;
    let info = inspect_bytes(&bytes, Some(path)).ok()?;
    let mut violations = evaluate_policy(&info, policy);
    let mut fixed = false;
    let mut applied_fixes = Vec::new();

    if fix && !violations.is_empty() && info.format != Format::Psd {
        let fix_ops = build_fix_ops(&info, policy, &violations);
        if !fix_ops.is_empty()
            && let Ok(processed) = process_bytes(&bytes, Some(path), &fix_ops, Some(info.format), Some(86))
            && fs::write(path, &processed.bytes).is_ok()
        {
            fixed = true;
            applied_fixes = processed.applied_ops;
            violations = evaluate_policy(&processed.after, policy);
        }
    }

    Some(CheckedFile {
        path: path.to_path_buf(),
        format: info.format,
        violations,
        fixed,
        applied_fixes,
    })
}

#[allow(clippy::too_many_lines)]
fn evaluate_policy(info: &AssetInspection, policy: &AssetPolicy) -> Vec<PolicyViolation> {
    let mut out = Vec::new();
    if let Some(max_b) = policy.max_bytes
        && info.byte_size > max_b
    {
        out.push(PolicyViolation {
            code: "max-bytes".to_owned(),
            message: format!("file size {} B exceeds budget {} B", info.byte_size, max_b),
            fixable: matches!(
                info.format,
                Format::Svg
                    | Format::Lottie
                    | Format::Png
                    | Format::Jpeg
                    | Format::Webp
                    | Format::Gif
                    | Format::Glb
                    | Format::Pdf
                    | Format::Docx
                    | Format::Pptx
                    | Format::Epub
            ) || info.format.is_geo()
                || info.format.is_bio()
                || info.format.is_cad()
                || info.format.is_music()
                || info.format.is_archive()
                || info.format.is_web()
                || info.format.is_log()
                || info.format.is_game()
                || info.format.is_telemetry(),
        });
    }
    if !matches!(
        info.kind,
        crate::format::MediaKind::Document
            | crate::format::MediaKind::Data
            | crate::format::MediaKind::Localization
            | crate::format::MediaKind::Geo
            | crate::format::MediaKind::Bio
            | crate::format::MediaKind::Cad
            | crate::format::MediaKind::Music
            | crate::format::MediaKind::Archive
            | crate::format::MediaKind::Web
            | crate::format::MediaKind::Log
            | crate::format::MediaKind::Ml
            | crate::format::MediaKind::Med
            | crate::format::MediaKind::Game
            | crate::format::MediaKind::Telemetry
    )
        && let Some(max_w) = policy.max_width
        && let Some(w) = info.width
        && w > max_w
    {
        out.push(PolicyViolation {
            code: "max-width".to_owned(),
            message: format!("width {w}px exceeds limit {max_w}px"),
            fixable: true,
        });
    }
    if !matches!(
        info.kind,
        crate::format::MediaKind::Document
            | crate::format::MediaKind::Data
            | crate::format::MediaKind::Localization
            | crate::format::MediaKind::Geo
            | crate::format::MediaKind::Bio
            | crate::format::MediaKind::Cad
            | crate::format::MediaKind::Music
            | crate::format::MediaKind::Archive
            | crate::format::MediaKind::Web
            | crate::format::MediaKind::Log
            | crate::format::MediaKind::Ml
            | crate::format::MediaKind::Med
            | crate::format::MediaKind::Game
            | crate::format::MediaKind::Telemetry
    )
        && let Some(max_h) = policy.max_height
        && let Some(h) = info.height
        && h > max_h
    {
        out.push(PolicyViolation {
            code: "max-height".to_owned(),
            message: format!("height {h}px exceeds limit {max_h}px"),
            fixable: true,
        });
    }
    if policy.forbid_hidden_layers {
        let hidden_count = info.layers.iter().filter(|l| !l.visible).count();
        if hidden_count > 0 {
            out.push(PolicyViolation {
                code: "hidden-layers".to_owned(),
                message: format!("contains {hidden_count} hidden layer(s)"),
                fixable: true,
            });
        }
    }
    if policy.forbid_animations {
        let has_anim = info
            .animation
            .as_ref()
            .is_some_and(|a| a.frames.is_some_and(|f| f > 1.0) || !a.clips.is_empty())
            || info
                .scene3d
                .as_ref()
                .is_some_and(|s| s.animation_count > 0);
        if has_anim {
            out.push(PolicyViolation {
                code: "animations".to_owned(),
                message: "contains animation frames or 3D clips".to_owned(),
                fixable: true,
            });
        }
    }
    if let Some(max_t) = policy.max_triangles
        && let Some(scene) = &info.scene3d
        && scene.triangle_count > max_t
    {
        out.push(PolicyViolation {
            code: "max-triangles".to_owned(),
            message: format!(
                "triangle count {} exceeds budget {}",
                scene.triangle_count, max_t
            ),
            fixable: false,
        });
    }
    if let Some(max_p) = policy.max_pages
        && let Some(doc) = &info.document
        && doc.page_count > max_p
    {
        out.push(PolicyViolation {
            code: "max-pages".to_owned(),
            message: format!("page count {} exceeds budget {max_p}", doc.page_count),
            fixable: true,
        });
    }
    if policy.forbid_author_metadata
        && let Some(doc) = &info.document
        && doc.author.as_deref().is_some_and(|a| !a.trim().is_empty())
    {
        out.push(PolicyViolation {
            code: "author-metadata".to_owned(),
            message: "document contains author/creator metadata".to_owned(),
            fixable: true,
        });
    }
    if let Some(max_r) = policy.max_rows
        && let Some(data) = &info.data
        && data.row_count > max_r
    {
        out.push(PolicyViolation {
            code: "max-rows".to_owned(),
            message: format!("row count {} exceeds budget {max_r}", data.row_count),
            fixable: true,
        });
    }
    if policy.forbid_pii
        && let Some(data) = &info.data
        && !data.pii_columns.is_empty()
    {
        out.push(PolicyViolation {
            code: "data-pii".to_owned(),
            message: format!(
                "dataset contains unmasked PII in column(s): {}",
                data.pii_columns.join(", ")
            ),
            fixable: true,
        });
    }
    if policy.forbid_missing_translations
        && let Some(loc) = &info.localization
        && loc.missing_translations > 0
    {
        out.push(PolicyViolation {
            code: "missing-translations".to_owned(),
            message: format!(
                "catalog has {} missing translation(s)",
                loc.missing_translations
            ),
            fixable: true,
        });
    }
    if policy.forbid_placeholder_mismatches
        && let Some(loc) = &info.localization
        && !loc.placeholder_mismatches.is_empty()
    {
        out.push(PolicyViolation {
            code: "placeholder-mismatch".to_owned(),
            message: format!(
                "placeholder mismatch in key(s): {}",
                loc.placeholder_mismatches.join(", ")
            ),
            fixable: false,
        });
    }
    if policy.forbid_secrets
        && let Some(loc) = &info.localization
        && !loc.secret_keys.is_empty()
    {
        out.push(PolicyViolation {
            code: "config-secrets".to_owned(),
            message: format!(
                "contains unmasked secret(s) in key(s): {}",
                loc.secret_keys.join(", ")
            ),
            fixable: true,
        });
    }
    if let Some(max_v) = policy.max_vertices
        && let Some(geo) = &info.geo
        && geo.vertex_count > max_v
    {
        out.push(PolicyViolation {
            code: "max-vertices".to_owned(),
            message: format!(
                "vertex count {} exceeds geospatial budget {max_v}",
                geo.vertex_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_invalid_coords
        && let Some(geo) = &info.geo
        && geo.invalid_coord_count > 0
    {
        out.push(PolicyViolation {
            code: "invalid-coords".to_owned(),
            message: format!(
                "geospatial file has {} invalid WGS84 coordinate(s) or unclosed polygon ring(s)",
                geo.invalid_coord_count
            ),
            fixable: true,
        });
    }
    if let Some(max_dec) = policy.max_coord_decimals
        && let Some(geo) = &info.geo
        && geo.max_precision_decimals > usize::from(max_dec)
    {
        out.push(PolicyViolation {
            code: "max-coord-decimals".to_owned(),
            message: format!(
                "coordinate precision ({} decimals) exceeds limit ({max_dec})",
                geo.max_precision_decimals
            ),
            fixable: true,
        });
    }
    if let Some(min_q) = policy.min_bio_quality
        && let Some(bio) = &info.bio
        && let Some(mean_q) = bio.mean_phred_quality
        && mean_q < f64::from(min_q)
    {
        out.push(PolicyViolation {
            code: "low-bio-quality".to_owned(),
            message: format!(
                "mean scientific quality ({mean_q:.1}) is below threshold ({min_q})"
            ),
            fixable: true,
        });
    }
    if let Some(max_n) = policy.max_ambiguous_pct
        && let Some(bio) = &info.bio
        && let Some(amb) = bio.ambiguous_pct
        && amb > f64::from(max_n)
    {
        out.push(PolicyViolation {
            code: "high-ambiguous-bases".to_owned(),
            message: format!(
                "ambiguous base rate ({amb:.1}%) exceeds budget ({max_n}%)"
            ),
            fixable: false,
        });
    }
    if policy.forbid_water_hetatm
        && let Some(bio) = &info.bio
        && bio.has_water_or_hetatm
    {
        out.push(PolicyViolation {
            code: "bio-water-hetatm".to_owned(),
            message: "molecular structure contains solvent water (HOH) or HETATM ligands".to_owned(),
            fixable: true,
        });
    }
    if let Some(max_e) = policy.max_cad_entities
        && let Some(cad) = &info.cad
        && cad.entity_count > max_e
    {
        out.push(PolicyViolation {
            code: "max-cad-entities".to_owned(),
            message: format!(
                "CAD entity count ({}) exceeds budget ({max_e})",
                cad.entity_count
            ),
            fixable: true,
        });
    }
    if let Some(max_w) = policy.max_cad_width_mm
        && let Some(cad) = &info.cad
        && (cad.width_mm > max_w || cad.height_mm > max_w)
    {
        out.push(PolicyViolation {
            code: "max-cad-width-mm".to_owned(),
            message: format!(
                "CAD workpiece ({:.2} x {:.2} mm) exceeds machine bed limit ({max_w:.2} mm)",
                cad.width_mm, cad.height_mm
            ),
            fixable: true,
        });
    }
    if let Some(min_f) = policy.min_cad_feature_mm
        && let Some(cad) = &info.cad
        && let Some(feat) = cad.min_feature_mm
        && feat < min_f
    {
        out.push(PolicyViolation {
            code: "min-cad-feature-mm".to_owned(),
            message: format!(
                "CAD minimum feature ({feat:.3} mm) is below DRC threshold ({min_f:.3} mm)"
            ),
            fixable: false,
        });
    }
    if let Some(max_poly) = policy.max_music_polyphony
        && let Some(music) = &info.music
        && music.max_polyphony > max_poly
    {
        out.push(PolicyViolation {
            code: "max-music-polyphony".to_owned(),
            message: format!(
                "peak polyphony ({}) exceeds synth voice budget ({max_poly})",
                music.max_polyphony
            ),
            fixable: false,
        });
    }
    if let Some(max_notes) = policy.max_music_notes
        && let Some(music) = &info.music
        && music.note_count > max_notes
    {
        out.push(PolicyViolation {
            code: "max-music-notes".to_owned(),
            message: format!(
                "music note count ({}) exceeds budget ({max_notes})",
                music.note_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_unsafe_archive_paths
        && let Some(arch) = &info.archive
        && !arch.unsafe_paths.is_empty()
    {
        out.push(PolicyViolation {
            code: "archive-unsafe-path".to_owned(),
            message: format!(
                "archive contains {} unsafe path(s) or symlink(s)",
                arch.unsafe_paths.len()
            ),
            fixable: true,
        });
    }
    if policy.forbid_archive_junk
        && let Some(arch) = &info.archive
        && !arch.junk_files.is_empty()
    {
        out.push(PolicyViolation {
            code: "archive-os-junk".to_owned(),
            message: format!(
                "archive contains {} OS metadata junk file(s)",
                arch.junk_files.len()
            ),
            fixable: true,
        });
    }
    if let Some(max_entries) = policy.max_archive_entries
        && let Some(arch) = &info.archive
        && arch.entry_count > max_entries
    {
        out.push(PolicyViolation {
            code: "max-archive-entries".to_owned(),
            message: format!(
                "archive entry count ({}) exceeds budget ({max_entries})",
                arch.entry_count
            ),
            fixable: false,
        });
    }
    if policy.forbid_archive_executables
        && let Some(arch) = &info.archive
        && arch.executable_count > 0
    {
        out.push(PolicyViolation {
            code: "archive-executables".to_owned(),
            message: format!(
                "archive contains {} file(s) with executable permission bits",
                arch.executable_count
            ),
            fixable: true,
        });
    }
    if let Some(max_ratio) = policy.max_archive_expansion_ratio
        && let Some(arch) = &info.archive
        && arch.expansion_ratio > max_ratio
    {
        out.push(PolicyViolation {
            code: "archive-expansion-ratio".to_owned(),
            message: format!(
                "archive expansion ratio ({:.2}x) exceeds safety limit ({max_ratio:.2}x)",
                arch.expansion_ratio
            ),
            fixable: false,
        });
    }
    if policy.forbid_web_pii
        && let Some(web) = &info.web
        && web.pii_findings > 0
    {
        out.push(PolicyViolation {
            code: "web-pii".to_owned(),
            message: format!(
                "web/mail capture contains {} unredacted PII finding(s)",
                web.pii_findings
            ),
            fixable: true,
        });
    }
    if policy.forbid_web_tracking
        && let Some(web) = &info.web
        && web.tracking_findings > 0
    {
        out.push(PolicyViolation {
            code: "web-tracking".to_owned(),
            message: format!(
                "web/mail capture contains {} tracking header(s) or parameter(s)",
                web.tracking_findings
            ),
            fixable: true,
        });
    }
    if let Some(max_items) = policy.max_web_items
        && let Some(web) = &info.web
        && web.item_count > max_items
    {
        out.push(PolicyViolation {
            code: "max-web-items".to_owned(),
            message: format!(
                "web/mail item count ({}) exceeds budget ({max_items})",
                web.item_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_web_auth_fail
        && let Some(web) = &info.web
        && web.auth_status.as_deref() == Some("fail")
    {
        out.push(PolicyViolation {
            code: "web-auth-fail".to_owned(),
            message: "email SPF/DKIM/DMARC authentication headers report fail".to_owned(),
            fixable: false,
        });
    }
    if let Some(max_p95) = policy.max_web_p95_ms
        && let Some(web) = &info.web
        && let Some(p95) = web.p95_ms
        && p95 > max_p95
    {
        out.push(PolicyViolation {
            code: "web-p95-latency".to_owned(),
            message: format!("HTTP capture P95 latency ({p95:.1} ms) exceeds budget ({max_p95:.1} ms)"),
            fixable: false,
        });
    }
    if policy.forbid_log_pii
        && let Some(log) = &info.log
        && log.pii_findings > 0
    {
        out.push(PolicyViolation {
            code: "log-pii".to_owned(),
            message: format!(
                "log/telemetry stream contains {} unredacted PII finding(s)",
                log.pii_findings
            ),
            fixable: true,
        });
    }
    if let Some(max_err) = policy.max_log_errors
        && let Some(log) = &info.log
        && log.error_count > max_err
    {
        out.push(PolicyViolation {
            code: "max-log-errors".to_owned(),
            message: format!(
                "log/telemetry error count ({}) exceeds budget ({max_err})",
                log.error_count
            ),
            fixable: false,
        });
    }
    if let Some(max_p95) = policy.max_log_p95_ms
        && let Some(log) = &info.log
        && let Some(p95) = log.p95_ms
        && p95 > max_p95
    {
        out.push(PolicyViolation {
            code: "log-p95-latency".to_owned(),
            message: format!("telemetry P95 latency ({p95:.1} ms) exceeds budget ({max_p95:.1} ms)"),
            fixable: false,
        });
    }
    if let Some(max_ent) = policy.max_log_entries
        && let Some(log) = &info.log
        && log.entry_count > max_ent
    {
        out.push(PolicyViolation {
            code: "max-log-entries".to_owned(),
            message: format!(
                "log/telemetry entry count ({}) exceeds budget ({max_ent})",
                log.entry_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_private_keys
        && let Some(sec) = &info.security
        && sec.private_key_count > 0
    {
        out.push(PolicyViolation {
            code: "sec-private-key".to_owned(),
            message: format!(
                "security artifact exposes {} private/secret key(s)",
                sec.private_key_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_expired_certs
        && let Some(sec) = &info.security
        && sec.expired_count > 0
    {
        out.push(PolicyViolation {
            code: "sec-expired".to_owned(),
            message: format!(
                "security artifact contains {} expired certificate(s) or token(s)",
                sec.expired_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_weak_alg
        && let Some(sec) = &info.security
        && !sec.weak_findings.is_empty()
    {
        out.push(PolicyViolation {
            code: "sec-weak-alg".to_owned(),
            message: format!(
                "security artifact has {} weak algorithm finding(s): {}",
                sec.weak_findings.len(),
                sec.weak_findings.first().map_or("", String::as_str)
            ),
            fixable: false,
        });
    }
    if policy.forbid_copyleft
        && let Some(sec) = &info.security
        && !sec.copyleft_findings.is_empty()
    {
        out.push(PolicyViolation {
            code: "sec-copyleft".to_owned(),
            message: format!(
                "SBOM contains {} copyleft component(s): {}",
                sec.copyleft_findings.len(),
                sec.copyleft_findings.first().map_or("", String::as_str)
            ),
            fixable: true,
        });
    }
    if policy.require_valid_chain
        && let Some(sec) = &info.security
        && sec.chain_status.as_deref() == Some("broken")
    {
        out.push(PolicyViolation {
            code: "sec-broken-chain".to_owned(),
            message: "X.509 certificate chain is unordered or broken".to_owned(),
            fixable: true,
        });
    }
    if policy.forbid_insecure_ports
        && let Some(net) = &info.network
        && !net.insecure_findings.is_empty()
    {
        out.push(PolicyViolation {
            code: "net-insecure-ports".to_owned(),
            message: format!(
                "network artifact exposes {} insecure cleartext port finding(s)",
                net.insecure_findings.len()
            ),
            fixable: false,
        });
    }
    if policy.forbid_net_ips
        && let Some(net) = &info.network
        && net.ip_findings > 0
    {
        out.push(PolicyViolation {
            code: "net-unmasked-ips".to_owned(),
            message: format!(
                "network artifact contains {} unmasked IPv4 address(es)",
                net.ip_findings
            ),
            fixable: true,
        });
    }
    if let Some(max_rec) = policy.max_net_records
        && let Some(net) = &info.network
        && net.record_count > max_rec
    {
        out.push(PolicyViolation {
            code: "max-net-records".to_owned(),
            message: format!(
                "network record count ({}) exceeds budget ({max_rec})",
                net.record_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_unpinned_images
        && let Some(dev) = &info.devops
        && !dev.unpinned_images.is_empty()
    {
        out.push(PolicyViolation {
            code: "devops-unpinned".to_owned(),
            message: format!(
                "DevOps artifact has {} unpinned image/action ref(s): {}",
                dev.unpinned_images.len(),
                dev.unpinned_images.first().map_or("", String::as_str)
            ),
            fixable: true,
        });
    }
    if policy.forbid_devops_secrets
        && let Some(dev) = &info.devops
        && !dev.secret_findings.is_empty()
    {
        out.push(PolicyViolation {
            code: "devops-secrets".to_owned(),
            message: format!(
                "DevOps artifact exposes {} hardcoded secret(s): {}",
                dev.secret_findings.len(),
                dev.secret_findings.first().map_or("", String::as_str)
            ),
            fixable: true,
        });
    }
    if policy.require_hardened_devops
        && let Some(dev) = &info.devops
        && !dev.security_findings.is_empty()
    {
        out.push(PolicyViolation {
            code: "devops-unhardened".to_owned(),
            message: format!(
                "DevOps artifact has {} security hardening finding(s): {}",
                dev.security_findings.len(),
                dev.security_findings.first().map_or("", String::as_str)
            ),
            fixable: true,
        });
    }
    if policy.forbid_cyclic_devops_deps
        && let Some(dev) = &info.devops
        && !dev.circular_deps.is_empty()
    {
        out.push(PolicyViolation {
            code: "devops-cyclic-deps".to_owned(),
            message: format!(
                "DevOps artifact has {} circular dependency chain(s): {}",
                dev.circular_deps.len(),
                dev.circular_deps.first().map_or("", String::as_str)
            ),
            fixable: true,
        });
    }
    if policy.forbid_fin_pii
        && let Some(fin) = &info.finance
        && !fin.pii_findings.is_empty()
    {
        out.push(PolicyViolation {
            code: "fin-pii".to_owned(),
            message: format!(
                "financial file exposes {} unmasked PII identifier(s): {}",
                fin.pii_findings.len(),
                fin.pii_findings.first().map_or("", String::as_str)
            ),
            fixable: true,
        });
    }
    if policy.require_balanced_ledger
        && let Some(fin) = &info.finance
        && fin.unbalanced_count > 0
    {
        out.push(PolicyViolation {
            code: "fin-unbalanced".to_owned(),
            message: format!(
                "financial ledger/statement has {} unbalanced entry or balance mismatch(es)",
                fin.unbalanced_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_fin_duplicates
        && let Some(fin) = &info.finance
        && fin.duplicate_count > 0
    {
        out.push(PolicyViolation {
            code: "fin-duplicates".to_owned(),
            message: format!(
                "financial statement contains {} duplicate transaction(s)",
                fin.duplicate_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_fin_invalid_ids
        && let Some(fin) = &info.finance
        && !fin.validation_warnings.is_empty()
    {
        out.push(PolicyViolation {
            code: "fin-invalid-id".to_owned(),
            message: format!(
                "financial file has {} invalid IBAN/ABA checksum(s): {}",
                fin.validation_warnings.len(),
                fin.validation_warnings.first().map_or("", String::as_str)
            ),
            fixable: false,
        });
    }
    if policy.forbid_acad_invalid_ids
        && let Some(acad) = &info.academic
        && !acad.validation_warnings.is_empty()
    {
        out.push(PolicyViolation {
            code: "acad-invalid-id".to_owned(),
            message: format!(
                "academic file has {} invalid identifier checksum(s) (e.g. {})",
                acad.validation_warnings.len(),
                acad.validation_warnings.first().map_or("", String::as_str)
            ),
            fixable: false,
        });
    }
    if policy.forbid_acad_drafts
        && let Some(acad) = &info.academic
        && (acad.draft_markers > 0 || acad.comments_count > 0)
    {
        out.push(PolicyViolation {
            code: "acad-draft-content".to_owned(),
            message: format!(
                "academic file contains {} draft marker(s) and {} source comment(s)",
                acad.draft_markers, acad.comments_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_acad_missing_doi
        && let Some(acad) = &info.academic
        && (acad.missing_doi_count > 0 || !acad.broken_citations.is_empty())
    {
        out.push(PolicyViolation {
            code: "acad-missing-doi".to_owned(),
            message: format!(
                "academic file has {} citation(s) missing a DOI and {} broken citation reference(s)",
                acad.missing_doi_count,
                acad.broken_citations.len()
            ),
            fixable: false,
        });
    }
    if policy.forbid_acad_broken_citations
        && let Some(acad) = &info.academic
        && !acad.broken_citations.is_empty()
    {
        out.push(PolicyViolation {
            code: "acad-broken-citation".to_owned(),
            message: format!(
                "academic manuscript has {} unresolved citation key(s): {}",
                acad.broken_citations.len(),
                acad.broken_citations.join(", ")
            ),
            fixable: true,
        });
    }
    if policy.forbid_ml_pii
        && let Some(ml) = &info.ml
        && !ml.pii_findings.is_empty()
    {
        out.push(PolicyViolation {
            code: "ml-pii".to_owned(),
            message: format!(
                "AI/ML artifact exposes {} unredacted PII/secret finding(s): {}",
                ml.pii_findings.len(),
                ml.pii_findings.first().map_or("", String::as_str)
            ),
            fixable: true,
        });
    }
    if policy.forbid_ml_nan
        && let Some(ml) = &info.ml
        && ml.nan_inf_count > 0
    {
        out.push(PolicyViolation {
            code: "ml-nan-weights".to_owned(),
            message: format!(
                "tensor weights contain {} non-finite (NaN/Inf) value(s)",
                ml.nan_inf_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_ml_pickle
        && let Some(ml) = &info.ml
        && ml.unsafe_pickle_detected
    {
        out.push(PolicyViolation {
            code: "ml-unsafe-pickle".to_owned(),
            message: "AI/ML artifact contains unsafe Python pickle header or data.pkl payload".to_owned(),
            fixable: false,
        });
    }
    if let Some(max_vram) = policy.max_ml_vram_mb
        && let Some(ml) = &info.ml
        && ml.estimated_vram_mb > max_vram
    {
        out.push(PolicyViolation {
            code: "max-ml-vram".to_owned(),
            message: format!(
                "estimated VRAM ({:.1} MB) exceeds budget ({max_vram:.1} MB)",
                ml.estimated_vram_mb
            ),
            fixable: false,
        });
    }
    if policy.forbid_hipaa_phi
        && let Some(med) = &info.med
        && !med.phi_findings.is_empty()
    {
        out.push(PolicyViolation {
            code: "med-hipaa-phi".to_owned(),
            message: format!(
                "medical record exposes {} unredacted HIPAA Safe Harbor PHI finding(s): {}",
                med.phi_findings.len(),
                med.phi_findings.first().map_or("", String::as_str)
            ),
            fixable: true,
        });
    }
    if policy.forbid_med_abnormal
        && let Some(med) = &info.med
        && med.abnormal_count > 0
    {
        out.push(PolicyViolation {
            code: "med-abnormal-result".to_owned(),
            message: format!(
                "clinical record contains {} abnormal/critical observation(s)",
                med.abnormal_count
            ),
            fixable: false,
        });
    }
    if policy.forbid_dicom_private_tags
        && let Some(med) = &info.med
        && med.dicom_private_tag_count > 0
    {
        out.push(PolicyViolation {
            code: "med-dicom-private-tags".to_owned(),
            message: format!(
                "DICOM image contains {} odd-group vendor private tag(s)",
                med.dicom_private_tag_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_game_hidden_layers
        && let Some(game) = &info.game
        && game.hidden_layer_count > 0
    {
        out.push(PolicyViolation {
            code: "game-hidden-layer".to_owned(),
            message: format!(
                "game asset contains {} hidden layer(s)",
                game.hidden_layer_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_game_missing_refs
        && let Some(game) = &info.game
        && !game.ref_issues.is_empty()
    {
        out.push(PolicyViolation {
            code: "game-missing-ref".to_owned(),
            message: format!(
                "game asset has {} reference/bounds issue(s): {}",
                game.ref_issues.len(),
                game.ref_issues.first().map_or("", String::as_str)
            ),
            fixable: info.format == Format::Mtl,
        });
    }
    if let Some(max_f) = policy.max_game_frames
        && let Some(game) = &info.game
        && game.frame_count > max_f
    {
        out.push(PolicyViolation {
            code: "game-max-frames".to_owned(),
            message: format!(
                "game animation has {} frames exceeding limit {max_f}",
                game.frame_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_telem_errors
        && let Some(telem) = &info.telemetry
        && telem.error_count > 0
    {
        out.push(PolicyViolation {
            code: "telem-error-frame".to_owned(),
            message: format!(
                "telemetry asset contains {} error frame(s) or invalid checksum(s)",
                telem.error_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_telem_gps_pii
        && let Some(telem) = &info.telemetry
        && telem.gps_pii_count > 0
    {
        out.push(PolicyViolation {
            code: "telem-gps-pii".to_owned(),
            message: format!(
                "telemetry asset exposes {} high-precision unmasked GPS coordinate(s)",
                telem.gps_pii_count
            ),
            fixable: true,
        });
    }
    if policy.forbid_robot_invalid_joints
        && let Some(telem) = &info.telemetry
        && !telem.robot_issues.is_empty()
    {
        out.push(PolicyViolation {
            code: "telem-invalid-joint".to_owned(),
            message: format!(
                "robot model has {} safety/inertial issue(s): {}",
                telem.robot_issues.len(),
                telem.robot_issues.first().map_or("", String::as_str)
            ),
            fixable: true,
        });
    }
    out
}

#[allow(clippy::too_many_lines)]
fn build_fix_ops(
    info: &AssetInspection,
    policy: &AssetPolicy,
    violations: &[PolicyViolation],
) -> Vec<Operation> {
    let mut ops = Vec::new();
    let has = |code: &str| violations.iter().any(|v| v.code == code);

    if has("hidden-layers") {
        ops.push(Operation::StripLayers {
            target: LayerTarget::Hidden,
        });
    }
    if has("animations") {
        ops.push(Operation::StripAnimations { pattern: None });
    }
    if has("max-width") || has("max-height") {
        ops.push(Operation::Resize {
            width: policy.max_width,
            height: policy.max_height,
            mode: ResizeMode::Fit,
        });
    }
    if has("max-pages")
        && let Some(max_p) = policy.max_pages
    {
        ops.push(Operation::DocPageRange {
            start: 1,
            end: Some(max_p.max(1)),
        });
    }
    if has("author-metadata") {
        ops.push(Operation::DocStripMetadata);
    }
    if has("data-pii") {
        ops.push(Operation::DataMaskPii { columns: None });
    }
    if has("max-rows")
        && let Some(max_r) = policy.max_rows
    {
        ops.push(Operation::DataLimit {
            offset: 0,
            limit: max_r,
        });
    }
    if has("missing-translations") {
        ops.push(Operation::LocFillMissing { fallback: None });
    }
    if has("config-secrets") {
        ops.push(Operation::LocRedactSecrets);
    }
    if has("invalid-coords") {
        ops.push(Operation::GeoRewind);
    }
    if has("max-vertices") {
        ops.push(Operation::GeoSimplify { tolerance_m: 25.0 });
    }
    if has("max-coord-decimals")
        && let Some(max_dec) = policy.max_coord_decimals
    {
        ops.push(Operation::GeoRoundPrecision { decimals: max_dec });
    }
    if has("low-bio-quality")
        && let Some(min_q) = policy.min_bio_quality
    {
        if info.format == Format::Fastq {
            ops.push(Operation::BioTrimQuality { min_phred: min_q });
        }
        ops.push(Operation::BioFilterQuality {
            min_qual: f64::from(min_q),
        });
    }
    if has("bio-water-hetatm") {
        ops.push(Operation::BioStripHetatm);
    }
    if has("max-cad-entities") {
        ops.push(Operation::CadSimplify { tolerance_mm: 0.25 });
        ops.push(Operation::CadOptimizeToolpath);
    }
    if has("max-cad-width-mm")
        && let Some(max_w) = policy.max_cad_width_mm
        && let Some(cad) = &info.cad
    {
        let span = cad.width_mm.max(cad.height_mm);
        if span > max_w && span > 0.0 {
            ops.push(Operation::CadScale {
                factor: (max_w / span) * 0.99,
            });
            ops.push(Operation::CadNormalizeOrigin { margin_mm: 0.0 });
        }
    }
    if has("archive-os-junk") {
        ops.push(Operation::ArchiveFilter {
            include: Vec::new(),
            exclude: Vec::new(),
            strip_junk: true,
        });
    }
    if has("archive-unsafe-path") {
        ops.push(Operation::ArchiveNormalize {
            sort_entries: true,
            zero_timestamps: true,
            sanitize_paths: true,
        });
    }
    if has("archive-executables") {
        ops.push(Operation::ArchiveChmod {
            pattern: None,
            mode: 0o644,
        });
    }
    if has("web-pii") {
        ops.push(Operation::WebRedactPii {
            redact_emails: true,
            redact_tokens: true,
            redact_ips: true,
        });
    }
    if has("web-tracking") {
        ops.push(Operation::WebStripHeaders {
            headers: Vec::new(),
            strip_tracking: true,
        });
    }
    if has("max-web-items")
        && let Some(limit) = policy.max_web_items
    {
        ops.push(Operation::WebLimit { limit });
    }
    if has("log-pii") {
        ops.push(Operation::LogRedactPii {
            redact_emails: true,
            redact_tokens: true,
            redact_ips: true,
        });
    }
    if has("max-log-entries")
        && let Some(limit) = policy.max_log_entries
    {
        ops.push(Operation::LogLimit { limit });
    }
    if has("sec-private-key") {
        ops.push(Operation::SecStripPrivateKeys);
    }
    if has("sec-expired") {
        ops.push(Operation::SecFilterExpired {
            now_epoch_secs: None,
        });
    }
    if has("sec-copyleft") {
        ops.push(Operation::SecFilterLicense {
            allow: Vec::new(),
            deny: vec!["GPL".to_owned(), "AGPL".to_owned(), "SSPL".to_owned()],
        });
    }
    if has("sec-broken-chain") {
        ops.push(Operation::SecOrderChain);
    }
    if has("net-unmasked-ips") {
        ops.push(Operation::NetAnonymizeIp {
            ipv4_prefix_bits: 24,
        });
    }
    if has("max-net-records")
        && let Some(limit) = policy.max_net_records
    {
        ops.push(Operation::NetLimit { limit });
    }
    if has("devops-unpinned") {
        ops.push(Operation::DevopsPinVersions {
            default_tag: "1.0.0".to_owned(),
        });
    }
    if has("devops-secrets") {
        ops.push(Operation::DevopsRedactSecrets);
    }
    if has("devops-unhardened") {
        ops.push(Operation::DevopsHarden);
    }
    if has("devops-cyclic-deps") {
        ops.push(Operation::DevopsValidateRefs);
    }
    if has("fin-pii") {
        ops.push(Operation::FinRedactPii);
    }
    if has("fin-unbalanced") {
        ops.push(Operation::FinReconcile);
    }
    if has("fin-duplicates") {
        ops.push(Operation::FinDedupe);
    }
    if has("acad-draft-content") {
        ops.push(Operation::AcadStripDrafts);
    }
    if has("acad-broken-citation") {
        ops.push(Operation::AcadPruneBrokenCites);
    }
    if has("ml-pii") {
        ops.push(Operation::MlRedactPii);
    }
    if has("ml-nan-weights") {
        ops.push(Operation::MlSanitizeNan);
    }
    if has("med-hipaa-phi") {
        ops.push(Operation::MedDeidentifyHipaa);
    }
    if has("med-dicom-private-tags") {
        ops.push(Operation::MedStripNotes);
    }
    if has("game-hidden-layer") {
        ops.push(Operation::GameStripHiddenLayers);
    }
    if has("game-missing-ref") && info.format == Format::Mtl {
        ops.push(Operation::GameNormalizePbr);
    }
    if has("game-max-frames")
        && let Some(max_f) = policy.max_game_frames
    {
        ops.push(Operation::GameTrimMocap {
            start_frame: 0,
            end_frame: Some(max_f),
        });
    }
    if has("telem-error-frame") {
        ops.push(Operation::TelemStripErrors);
    }
    if has("telem-gps-pii") {
        ops.push(Operation::TelemAnonymizeGps {
            precision_decimals: 2,
            shift_lat: 0.0,
            shift_lon: 0.0,
        });
    }
    if has("telem-invalid-joint") {
        ops.push(Operation::TelemAuditRobot);
    }
    if has("max-bytes") {
        if matches!(info.format, Format::Svg | Format::Lottie | Format::Glb) {
            ops.push(Operation::StripMetadata);
            ops.push(Operation::Optimize);
        } else if info.format.is_archive() {
            ops.push(Operation::ArchiveFilter {
                include: Vec::new(),
                exclude: Vec::new(),
                strip_junk: true,
            });
            ops.push(Operation::ArchiveDedupe { by_content: true });
            ops.push(Operation::ArchiveRecompress { level: 9 });
        } else if info.format.is_geo() {
            ops.push(Operation::GeoSimplify { tolerance_m: 15.0 });
            ops.push(Operation::GeoRoundPrecision { decimals: 5 });
            ops.push(Operation::Optimize);
        } else if info.format.is_bio() {
            ops.push(Operation::BioStripMetadata);
            ops.push(Operation::Optimize);
        } else if info.format.is_cad() {
            ops.push(Operation::CadSimplify { tolerance_mm: 0.1 });
            ops.push(Operation::CadOptimizeToolpath);
        } else if info.format.is_music() {
            ops.push(Operation::Optimize);
        } else if info.format.is_game() {
            ops.push(Operation::GameStripHiddenLayers);
            ops.push(Operation::GameStripComments);
            ops.push(Operation::GamePruneUnused);
        } else if info.format.is_telemetry() {
            ops.push(Operation::TelemStripErrors);
            ops.push(Operation::TelemStripMetadata);
            ops.push(Operation::TelemResample { target_hz: 10.0 });
        } else if matches!(
            info.format,
            Format::Pdf | Format::Docx | Format::Pptx | Format::Epub
        ) {
            ops.push(Operation::DocStripMetadata);
            ops.push(Operation::DocCompressImages {
                max_width: 1280,
                quality: 74,
            });
        } else if info.format.is_raster()
            && let Some(max_b) = policy.max_bytes
        {
            ops.push(Operation::TargetSize {
                max_kb: ((max_b as u32) / 1024).max(1),
                min_quality: 35,
            });
        }
    }
    ops
}
