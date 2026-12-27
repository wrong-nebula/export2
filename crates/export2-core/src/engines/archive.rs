//! Pure-Rust Archives, Packages & Container Bundles engine (Wave 16).
//!
//! Supports deterministic inspection, security auditing, reproducible normalization,
//! multi-archive merging, explosion, visual treemap SVG/PNG rendering, and lossless
//! cross-conversion across 9 pure-Rust archive and software package formats:
//!
//! - **ZIP** (`.zip`): Universal PKZIP Store + DEFLATE container
//! - **TAR** (`.tar`): POSIX USTAR / PAX / GNU longname tape archive
//! - **TAR.GZ / TGZ** (`.tar.gz`, `.tgz`): Gzip-compressed POSIX TAR archive
//! - **GZIP** (`.gz`): RFC 1952 single-stream Gzip with `FNAME`/`MTIME` header support
//! - **CPIO** (`.cpio`): SVR4 `newc` (`070701`), `crc` (`070702`), and `odc` (`070707`) archive
//! - **AR** (`.ar`, `.a`): Unix `ar` archive with GNU `//` and BSD `#1/` long filenames
//! - **DEB** (`.deb`): Debian binary package (`debian-binary` + `control.tar.gz` + `data.tar.gz`)
//! - **WHL** (`.whl`): Python Wheel PEP 427 binary package (`*.dist-info/METADATA`, `WHEEL`, `RECORD`)
//! - **JAR** (`.jar`): Java Archive (`META-INF/MANIFEST.MF` + payload)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::{Read as _, Write as _};

use base64::Engine as _;

use crate::bundle::{BundleEntry, crc32_ieee, sha256_hex};
use crate::error::{Error, Result};
use crate::format::Format;
use crate::inspect::{ArchiveEntryPreview, ArchiveInfo, AssetInspection};
use crate::recipe::Operation;

const MAX_ARCHIVE_ENTRIES: usize = 2_048;
const MAX_ENTRY_BYTES: usize = 32 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;

/// A single entry inside an archive or software package.
#[derive(Debug, Clone)]
pub(crate) struct ArchiveEntry {
    /// Entry path inside the container (may be raw/unsanitized until normalized).
    pub path: String,
    /// Uncompressed file contents (empty for directory or symlink entries).
    pub data: Vec<u8>,
    /// POSIX permission bits (e.g. `0o644`, `0o755`).
    pub mode: u32,
    /// Last modification time as Unix epoch seconds.
    pub mtime: u64,
    /// Whether this entry represents a directory.
    pub is_dir: bool,
    /// Whether this entry is a symbolic link.
    pub is_symlink: bool,
    /// Optional symlink target path.
    pub link_target: Option<String>,
}

/// Unified in-memory representation of an archive or package container.
#[derive(Debug, Clone, Default)]
pub(crate) struct ArchiveDoc {
    /// Detected source container format.
    pub source_format: Option<Format>,
    /// Package name when present (DEB `Package`, WHL `Name`, JAR `Implementation-Title`).
    pub package_name: Option<String>,
    /// Package version when present (DEB `Version`, WHL `Version`, JAR `Implementation-Version`).
    pub package_version: Option<String>,
    /// Additional package metadata key-value pairs.
    pub package_meta: Vec<(String, String)>,
    /// Archive entries in original or normalized order.
    pub entries: Vec<ArchiveEntry>,
    /// Compressed container size in bytes (from input buffer).
    pub compressed_bytes: u64,
}

/// Checks whether a byte slice looks like a valid POSIX USTAR/V7 TAR header block.
#[must_use]
pub(crate) fn is_tar_header(bytes: &[u8]) -> bool {
    if bytes.len() < 512 {
        return false;
    }
    if &bytes[257..262] == b"ustar" {
        return true;
    }
    // Check V7 TAR header checksum (non-zero block with valid octal checksum at 148..156)
    if bytes[..512].iter().all(|&b| b == 0) {
        return false;
    }
    let Some(stored) = parse_octal(&bytes[148..156]) else {
        return false;
    };
    let mut unsigned_sum = 0u64;
    for (idx, &b) in bytes[..512].iter().enumerate() {
        if (148..156).contains(&idx) {
            unsigned_sum += u64::from(b' ');
        } else {
            unsigned_sum += u64::from(b);
        }
    }
    stored == unsigned_sum && stored > 256
}

/// Checks whether a Gzip stream decompresses to a TAR archive header (used by `Format::detect`).
#[must_use]
pub(crate) fn is_gzip_tar(bytes: &[u8]) -> bool {
    if bytes.len() < 10 || bytes[0] != 0x1f || bytes[1] != 0x8b {
        return false;
    }
    let mut decoder = flate2::read::GzDecoder::new(bytes);
    let mut head = [0u8; 512];
    let mut filled = 0usize;
    while filled < 512 {
        match decoder.read(&mut head[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(_) => return false,
        }
    }
    filled == 512 && is_tar_header(&head)
}

/// Checks whether an `ar` archive begins with a `debian-binary` member (`.deb` package).
#[must_use]
pub(crate) fn is_deb_ar(bytes: &[u8]) -> bool {
    if !bytes.starts_with(b"!<arch>\n") || bytes.len() < 68 {
        return false;
    }
    let first_name = String::from_utf8_lossy(&bytes[8..24]);
    let trimmed = first_name.trim().trim_end_matches('/');
    trimmed == "debian-binary"
}

/// Inspects any of the 9 supported archive / package formats.
pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_archive(format, bytes)?;
    let info = build_archive_info(format, &doc);
    let mut insp = AssetInspection::new(format, bytes.len());
    insp.width = Some(960);
    insp.height = Some(560);
    insp.archive = Some(info);
    insp.colors = vec![
        "#38bdf8".to_owned(),
        "#34d399".to_owned(),
        "#a78bfa".to_owned(),
        "#fbbf24".to_owned(),
        "#f472b6".to_owned(),
    ];
    Ok(insp)
}

/// Processes an archive through symbolic archive operations and exports to `target`.
pub(crate) fn process(
    source_format: Format,
    bytes: &[u8],
    target: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_archive(source_format, bytes)?;
    let mut applied = Vec::new();
    let mut comp_level: u8 = quality.map_or(6, |q| ((u16::from(q) * 9) / 100).min(9) as u8);
    let mut deterministic = false;

    for op in ops {
        match op {
            Operation::ArchiveFilter {
                include,
                exclude,
                strip_junk,
            } => {
                let before = doc.entries.len();
                apply_filter(&mut doc, include, exclude, *strip_junk);
                applied.push(format!(
                    "archive-filter ({before} -> {} entries)",
                    doc.entries.len()
                ));
            }
            Operation::ArchiveStripPrefix { prefix, levels } => {
                apply_strip_prefix(&mut doc, prefix.as_deref(), *levels);
                if let Some(p) = prefix {
                    applied.push(format!("archive-strip-prefix ({p})"));
                } else {
                    applied.push(format!("archive-strip-prefix (levels={levels})"));
                }
            }
            Operation::ArchiveAddPrefix { prefix } => {
                apply_add_prefix(&mut doc, prefix);
                applied.push(format!("archive-add-prefix ({prefix})"));
            }
            Operation::ArchiveDedupe { by_content } => {
                let before = doc.entries.len();
                apply_dedupe(&mut doc, *by_content);
                applied.push(format!(
                    "archive-dedupe ({before} -> {} entries, by_content={by_content})",
                    doc.entries.len()
                ));
            }
            Operation::ArchiveNormalize {
                sort_entries,
                zero_timestamps,
                sanitize_paths,
            } => {
                apply_normalize(&mut doc, *sort_entries, *zero_timestamps, *sanitize_paths);
                if *zero_timestamps {
                    deterministic = true;
                }
                applied.push(format!(
                    "archive-normalize (sort={sort_entries}, zero_ts={zero_timestamps}, sanitize={sanitize_paths})"
                ));
            }
            Operation::ArchiveRecompress { level } => {
                comp_level = (*level).min(9);
                applied.push(format!("archive-recompress (level={comp_level})"));
            }
            Operation::ArchiveFlatten { separator } => {
                apply_flatten(&mut doc, separator.as_deref());
                applied.push("archive-flatten".to_owned());
            }
            Operation::ArchiveManifest { include_sha256 } => {
                apply_manifest(&mut doc, *include_sha256);
                applied.push(format!("archive-manifest (sha256={include_sha256})"));
            }
            Operation::ArchiveRename { from, to } => {
                let renamed = apply_rename(&mut doc, from, to);
                applied.push(format!("archive-rename ({from} -> {to}, {renamed} entries)"));
            }
            Operation::ArchiveChmod { pattern, mode } => {
                let updated = apply_chmod(&mut doc, pattern.as_deref(), *mode);
                applied.push(format!("archive-chmod ({mode:04o}, {updated} entries)"));
            }
            _ => {}
        }
    }

    let out = encode_archive(&doc, source_format, target, comp_level, deterministic)?;
    Ok((out, applied))
}

/// Merges multiple archive or package inputs into one combined archive in `target`.
pub fn merge_archives(inputs: &[(&str, &[u8])], target: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec("archive", "merge_archives requires at least one input"));
    }
    let mut merged = ArchiveDoc {
        source_format: Some(target),
        ..ArchiveDoc::default()
    };
    let mut seen_paths: BTreeMap<String, usize> = BTreeMap::new();

    for (name, bytes) in inputs {
        let fmt = Format::detect(Some(std::path::Path::new(name)), bytes)?;
        let doc = parse_archive(fmt, bytes)?;
        if merged.package_name.is_none() {
            merged.package_name = doc.package_name;
        }
        if merged.package_version.is_none() {
            merged.package_version = doc.package_version;
        }
        for (k, v) in doc.package_meta {
            if !merged.package_meta.iter().any(|(ek, _)| ek == &k) {
                merged.package_meta.push((k, v));
            }
        }
        for entry in doc.entries {
            if merged.entries.len() >= MAX_ARCHIVE_ENTRIES {
                break;
            }
            let norm = sanitize_archive_path(&entry.path);
            if norm.is_empty() {
                continue;
            }
            let mut clean = entry;
            clean.path.clone_from(&norm);
            if let Some(&idx) = seen_paths.get(&norm) {
                merged.entries[idx] = clean;
            } else {
                seen_paths.insert(norm, merged.entries.len());
                merged.entries.push(clean);
            }
        }
    }

    encode_archive(&merged, target, target, 6, true)
}

/// Explodes an archive or package into individual sanitized [`BundleEntry`] items for ZIP receipt bundling.
pub(crate) fn explode_archive(format: Format, bytes: &[u8], stem: &str) -> Result<Vec<BundleEntry>> {
    let doc = parse_archive(format, bytes)?;
    let info = build_archive_info(format, &doc);
    let mut out = Vec::new();
    let mut used = BTreeSet::new();

    for entry in &doc.entries {
        if entry.is_dir || entry.is_symlink {
            continue;
        }
        let clean = sanitize_archive_path(&entry.path);
        if clean.is_empty() {
            continue;
        }
        let mut rel = format!("{stem}/{clean}");
        if !used.insert(rel.clone()) {
            for n in 2usize.. {
                let cand = format!("{stem}/dup_{n}_{clean}");
                if used.insert(cand.clone()) {
                    rel = cand;
                    break;
                }
            }
        }
        let ext = path_extension(&clean).unwrap_or("bin").to_owned();
        out.push(BundleEntry {
            path: rel,
            bytes: entry.data.clone(),
            input_bytes: bytes.len(),
            format: ext,
        });
    }

    // Always include a structured JSON manifest alongside unpacked entries
    let manifest_json = encode_json_manifest(&doc, &info);
    out.push(BundleEntry {
        path: format!("{stem}/archive-manifest.json"),
        bytes: manifest_json.into_bytes(),
        input_bytes: bytes.len(),
        format: "json".to_owned(),
    });
    Ok(out)
}

// ---------------------------------------------------------------------------
// Unified parser dispatch
// ---------------------------------------------------------------------------

pub(crate) fn parse_archive(format: Format, bytes: &[u8]) -> Result<ArchiveDoc> {
    let mut doc = match format {
        Format::Zip => parse_zip(bytes)?,
        Format::Tar => parse_tar(bytes)?,
        Format::TarGz => parse_tar_gz(bytes)?,
        Format::Gzip => parse_gzip(bytes)?,
        Format::Cpio => parse_cpio(bytes)?,
        Format::Ar => parse_ar(bytes)?,
        Format::Deb => parse_deb(bytes)?,
        Format::Whl => parse_whl(bytes)?,
        Format::Jar => parse_jar(bytes)?,
        other => {
            return Err(Error::codec(
                other.extension(),
                format!("unsupported archive format: {other}"),
            ));
        }
    };
    doc.source_format = Some(format);
    doc.compressed_bytes = bytes.len() as u64;
    Ok(doc)
}

// ---------------------------------------------------------------------------
// 1. ZIP reader & writer
// ---------------------------------------------------------------------------

fn inflate_bounded(raw: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut decoder = flate2::read::DeflateDecoder::new(raw);
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match decoder.read(&mut chunk) {
            Ok(0) => return Some(out),
            Ok(n) => {
                if out.len().saturating_add(n) > limit {
                    return None;
                }
                out.extend_from_slice(&chunk[..n]);
            }
            Err(_) => return None,
        }
    }
}

fn dos_datetime_to_unix(dos_date: u16, dos_time: u16) -> u64 {
    if dos_date == 0 && dos_time == 0 {
        return 0;
    }
    let year = i64::from((dos_date >> 9) & 0x7f) + 1980;
    let month = i64::from((dos_date >> 5) & 0x0f).clamp(1, 12);
    let day = i64::from(dos_date & 0x1f).clamp(1, 31);
    let hour = i64::from((dos_time >> 11) & 0x1f).min(23);
    let min = i64::from((dos_time >> 5) & 0x3f).min(59);
    let sec = i64::from((dos_time & 0x1f) * 2).min(59);
    // Approximate days from 1970-01-01 (civil_to_days)
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = month;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + hour * 3_600 + min * 60 + sec;
    u64::try_from(secs).unwrap_or(0)
}

fn unix_to_dos_datetime(unix: u64) -> (u16, u16) {
    if unix == 0 {
        // Deterministic DOS epoch 2022-01-01 00:00:00 (matches bundle.rs 0x5421)
        return (0x5421, 0);
    }
    let secs_of_day = (unix % 86_400) as u32;
    let days = (unix / 86_400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = (y + i64::from(m <= 2)).clamp(1980, 2107) as u16;
    let month = m.clamp(1, 12) as u16;
    let day = d.clamp(1, 31) as u16;
    let hour = ((secs_of_day / 3600) as u16).min(23);
    let min = (((secs_of_day % 3600) / 60) as u16).min(59);
    let sec = (((secs_of_day % 60) / 2) as u16).min(29);
    let dos_date = ((year - 1980) << 9) | (month << 5) | day;
    let dos_time = (hour << 11) | (min << 5) | sec;
    (dos_date, dos_time)
}

#[allow(clippy::too_many_lines)]
fn parse_zip(bytes: &[u8]) -> Result<ArchiveDoc> {
    if bytes.len() < 22
        || (!bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04])
            && !bytes.starts_with(&[0x50, 0x4b, 0x05, 0x06]))
    {
        return Err(Error::codec("zip", "invalid ZIP archive header"));
    }

    let mut entries = Vec::new();
    let mut total_uncomp = 0usize;

    // 1. Scan backwards for End of Central Directory (0x06054b50)
    let min_eocd = bytes.len().saturating_sub(65_557);
    let mut found_cd = false;
    let mut eocd = bytes.len() - 22;
    loop {
        if bytes[eocd..eocd + 4] == [0x50, 0x4b, 0x05, 0x06] {
            let cd_count = usize::from(u16::from_le_bytes([bytes[eocd + 10], bytes[eocd + 11]]));
            let cd_size = u32::from_le_bytes([
                bytes[eocd + 12],
                bytes[eocd + 13],
                bytes[eocd + 14],
                bytes[eocd + 15],
            ]) as usize;
            let cd_off = u32::from_le_bytes([
                bytes[eocd + 16],
                bytes[eocd + 17],
                bytes[eocd + 18],
                bytes[eocd + 19],
            ]) as usize;
            if cd_off.checked_add(cd_size).is_some_and(|end| end <= bytes.len()) {
                found_cd = true;
                let mut pos = cd_off;
                for _ in 0..cd_count.min(MAX_ARCHIVE_ENTRIES) {
                    if pos.saturating_add(46) > cd_off + cd_size
                        || bytes[pos..pos + 4] != [0x50, 0x4b, 0x01, 0x02]
                    {
                        break;
                    }
                    let method = u16::from_le_bytes([bytes[pos + 10], bytes[pos + 11]]);
                    let dos_time = u16::from_le_bytes([bytes[pos + 12], bytes[pos + 13]]);
                    let dos_date = u16::from_le_bytes([bytes[pos + 14], bytes[pos + 15]]);
                    let comp_size = u32::from_le_bytes([
                        bytes[pos + 20],
                        bytes[pos + 21],
                        bytes[pos + 22],
                        bytes[pos + 23],
                    ]) as usize;
                    let name_len = usize::from(u16::from_le_bytes([bytes[pos + 28], bytes[pos + 29]]));
                    let extra_len = usize::from(u16::from_le_bytes([bytes[pos + 30], bytes[pos + 31]]));
                    let comment_len =
                        usize::from(u16::from_le_bytes([bytes[pos + 32], bytes[pos + 33]]));
                    let ext_attr = u32::from_le_bytes([
                        bytes[pos + 38],
                        bytes[pos + 39],
                        bytes[pos + 40],
                        bytes[pos + 41],
                    ]);
                    let local_off = u32::from_le_bytes([
                        bytes[pos + 42],
                        bytes[pos + 43],
                        bytes[pos + 44],
                        bytes[pos + 45],
                    ]) as usize;
                    let name_end = pos + 46 + name_len;
                    if name_end > bytes.len() {
                        break;
                    }
                    let name = String::from_utf8_lossy(&bytes[pos + 46..name_end]).into_owned();
                    pos = match name_end
                        .checked_add(extra_len)
                        .and_then(|n| n.checked_add(comment_len))
                    {
                        Some(next) => next,
                        None => break,
                    };

                    let unix_mode_full = (ext_attr >> 16) & 0xFFFF;
                    let is_symlink = (unix_mode_full & 0o170_000) == 0o120_000;
                    let is_dir = name.ends_with('/') || (unix_mode_full & 0o170_000) == 0o040_000;
                    let mode = if unix_mode_full & 0o777 != 0 {
                        unix_mode_full & 0o777
                    } else if is_dir {
                        0o755
                    } else {
                        0o644
                    };
                    let mtime = dos_datetime_to_unix(dos_date, dos_time);

                    if local_off.saturating_add(30) > bytes.len()
                        || bytes[local_off..local_off + 4] != [0x50, 0x4b, 0x03, 0x04]
                    {
                        continue;
                    }
                    let l_name_len = usize::from(u16::from_le_bytes([
                        bytes[local_off + 26],
                        bytes[local_off + 27],
                    ]));
                    let l_extra_len = usize::from(u16::from_le_bytes([
                        bytes[local_off + 28],
                        bytes[local_off + 29],
                    ]));
                    let Some(data_start) = local_off
                        .checked_add(30)
                        .and_then(|n| n.checked_add(l_name_len))
                        .and_then(|n| n.checked_add(l_extra_len))
                    else {
                        continue;
                    };
                    let Some(data_end) = data_start.checked_add(comp_size) else {
                        continue;
                    };
                    if data_end > bytes.len() {
                        continue;
                    }
                    let cap = MAX_TOTAL_BYTES
                        .saturating_sub(total_uncomp)
                        .min(MAX_ENTRY_BYTES);
                    let payload = if is_dir {
                        Some(Vec::new())
                    } else {
                        match method {
                            0 if comp_size <= cap => Some(bytes[data_start..data_end].to_vec()),
                            8 => inflate_bounded(&bytes[data_start..data_end], cap),
                            _ => None,
                        }
                    };
                    if let Some(data) = payload {
                        total_uncomp = total_uncomp.saturating_add(data.len());
                        let link_target = if is_symlink {
                            Some(String::from_utf8_lossy(&data).into_owned())
                        } else {
                            None
                        };
                        entries.push(ArchiveEntry {
                            path: name,
                            data: if is_symlink { Vec::new() } else { data },
                            mode,
                            mtime,
                            is_dir,
                            is_symlink,
                            link_target,
                        });
                    }
                }
                break;
            }
        }
        if eocd == min_eocd {
            break;
        }
        eocd -= 1;
    }

    // 2. Fallback: sequential Local File Header scan if no Central Directory found
    if !found_cd {
        let mut pos = 0usize;
        while bytes.len().saturating_sub(pos) >= 30 && entries.len() < MAX_ARCHIVE_ENTRIES {
            if bytes[pos..pos + 4] != [0x50, 0x4b, 0x03, 0x04] {
                break;
            }
            let method = u16::from_le_bytes([bytes[pos + 8], bytes[pos + 9]]);
            let dos_time = u16::from_le_bytes([bytes[pos + 10], bytes[pos + 11]]);
            let dos_date = u16::from_le_bytes([bytes[pos + 12], bytes[pos + 13]]);
            let comp_size = u32::from_le_bytes([
                bytes[pos + 18],
                bytes[pos + 19],
                bytes[pos + 20],
                bytes[pos + 21],
            ]) as usize;
            let name_len = usize::from(u16::from_le_bytes([bytes[pos + 26], bytes[pos + 27]]));
            let extra_len = usize::from(u16::from_le_bytes([bytes[pos + 28], bytes[pos + 29]]));
            let name_start = pos + 30;
            let Some(data_start) = name_start
                .checked_add(name_len)
                .and_then(|n| n.checked_add(extra_len))
            else {
                break;
            };
            let Some(data_end) = data_start.checked_add(comp_size) else {
                break;
            };
            if data_end > bytes.len() {
                break;
            }
            let name = String::from_utf8_lossy(&bytes[name_start..name_start + name_len]).into_owned();
            let is_dir = name.ends_with('/');
            let cap = MAX_TOTAL_BYTES
                .saturating_sub(total_uncomp)
                .min(MAX_ENTRY_BYTES);
            let payload = if is_dir {
                Some(Vec::new())
            } else {
                match method {
                    0 if comp_size <= cap => Some(bytes[data_start..data_end].to_vec()),
                    8 => inflate_bounded(&bytes[data_start..data_end], cap),
                    _ => None,
                }
            };
            if let Some(data) = payload {
                total_uncomp = total_uncomp.saturating_add(data.len());
                entries.push(ArchiveEntry {
                    path: name,
                    data,
                    mode: if is_dir { 0o755 } else { 0o644 },
                    mtime: dos_datetime_to_unix(dos_date, dos_time),
                    is_dir,
                    is_symlink: false,
                    link_target: None,
                });
            }
            pos = data_end;
        }
    }

    Ok(ArchiveDoc {
        entries,
        ..ArchiveDoc::default()
    })
}

fn encode_zip(entries: &[ArchiveEntry], level: u8, deterministic: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    let mut count = 0u16;

    for entry in entries.iter().take(MAX_ARCHIVE_ENTRIES) {
        if count == u16::MAX {
            break;
        }
        let mut name = entry.path.clone();
        if entry.is_dir && !name.ends_with('/') {
            name.push('/');
        }
        let name_bytes = name.as_bytes();
        if name_bytes.len() > u16::MAX as usize {
            continue;
        }
        let data: &[u8] = if entry.is_dir {
            &[]
        } else {
            entry.data.as_slice()
        };
        let crc = crc32_ieee(data);
        let raw_size = data.len() as u32;
        let (dos_date, dos_time) = if deterministic {
            (0x5421, 0)
        } else {
            unix_to_dos_datetime(entry.mtime)
        };

        let deflated = if level > 0 && !entry.is_dir && data.len() >= 16 {
            let mut enc = flate2::write::DeflateEncoder::new(
                Vec::new(),
                flate2::Compression::new(u32::from(level.min(9))),
            );
            if enc.write_all(data).is_ok() {
                enc.finish().ok()
            } else {
                None
            }
        } else {
            None
        };

        let (method, payload): (u16, &[u8]) = match &deflated {
            Some(buf) if buf.len() < data.len() => (8, buf.as_slice()),
            _ => (0, data),
        };
        let comp_size = payload.len() as u32;
        let local_offset = out.len() as u32;

        // Unix external file attributes in upper 16 bits
        let ftype = if entry.is_dir {
            0o040_000u32
        } else if entry.is_symlink {
            0o120_000u32
        } else {
            0o100_000u32
        };
        let ext_attr = ((ftype | (entry.mode & 0o777)) << 16) | if entry.is_dir { 0x10 } else { 0 };

        // Local File Header
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0x0800u16.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&dos_time.to_le_bytes());
        out.extend_from_slice(&dos_date.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&comp_size.to_le_bytes());
        out.extend_from_slice(&raw_size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(payload);

        // Central Directory Header
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&((0x0003_u16 << 8) | 0x0014_u16).to_le_bytes()); // UNIX made-by
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0x0800u16.to_le_bytes());
        central.extend_from_slice(&method.to_le_bytes());
        central.extend_from_slice(&dos_time.to_le_bytes());
        central.extend_from_slice(&dos_date.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&comp_size.to_le_bytes());
        central.extend_from_slice(&raw_size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&ext_attr.to_le_bytes());
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
        count += 1;
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);

    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

// ---------------------------------------------------------------------------
// 2. TAR & 3. TAR.GZ reader & writer (POSIX USTAR + PAX + GNU longname)
// ---------------------------------------------------------------------------

fn parse_octal(field: &[u8]) -> Option<u64> {
    // Support GNU base-256 binary encoding when MSB is set
    if let Some(&first) = field.first()
        && (first & 0x80) != 0
    {
        let mut val = u64::from(first & 0x7f);
        for &b in &field[1..] {
            val = val.checked_shl(8)?.checked_add(u64::from(b))?;
        }
        return Some(val);
    }
    let s = std::str::from_utf8(field).ok()?;
    let trimmed = s.trim_matches(|c: char| c == '\0' || c.is_ascii_whitespace());
    if trimmed.is_empty() {
        return Some(0);
    }
    u64::from_str_radix(trimmed, 8).ok()
}

fn cstr_from_field(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

fn parse_pax_records(data: &[u8]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut pos = 0usize;
    while pos < data.len() {
        let Some(sp) = data[pos..].iter().position(|&b| b == b' ') else {
            break;
        };
        let len_str = std::str::from_utf8(&data[pos..pos + sp]).unwrap_or("");
        let Ok(rec_len) = len_str.parse::<usize>() else {
            break;
        };
        if rec_len <= sp + 1 || pos.saturating_add(rec_len) > data.len() {
            break;
        }
        let body = &data[pos + sp + 1..pos + rec_len];
        let trimmed = body.strip_suffix(b"\n").unwrap_or(body);
        if let Some(eq) = trimmed.iter().position(|&b| b == b'=') {
            let k = String::from_utf8_lossy(&trimmed[..eq]).into_owned();
            let v = String::from_utf8_lossy(&trimmed[eq + 1..]).into_owned();
            map.insert(k, v);
        }
        pos += rec_len;
    }
    map
}

#[allow(clippy::too_many_lines)]
fn parse_tar(bytes: &[u8]) -> Result<ArchiveDoc> {
    if bytes.len() < 512 {
        return Err(Error::codec("tar", "TAR archive is smaller than one 512-byte block"));
    }
    if !bytes[..512].iter().all(|&b| b == 0) && !is_tar_header(bytes) {
        return Err(Error::codec("tar", "invalid TAR header magic or checksum"));
    }

    let mut entries = Vec::new();
    let mut total_uncomp = 0usize;
    let mut pos = 0usize;
    let mut next_long_name: Option<String> = None;
    let mut next_long_link: Option<String> = None;
    let mut next_pax: BTreeMap<String, String> = BTreeMap::new();

    while pos.saturating_add(512) <= bytes.len() && entries.len() < MAX_ARCHIVE_ENTRIES {
        let hdr = &bytes[pos..pos + 512];
        pos += 512;

        if hdr.iter().all(|&b| b == 0) {
            // End-of-archive zero block
            break;
        }
        let raw_size = parse_octal(&hdr[124..136]).unwrap_or(0);
        let size = next_pax
            .get("size")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(raw_size);
        let Ok(size_usize) = usize::try_from(size) else {
            break;
        };
        if size_usize > MAX_ENTRY_BYTES {
            return Err(Error::codec("tar", "TAR entry exceeds 32 MiB safety limit"));
        }
        let Some(data_end) = pos.checked_add(size_usize) else {
            break;
        };
        if data_end > bytes.len() {
            break;
        }
        let payload = &bytes[pos..data_end];
        let padded = (size_usize.saturating_add(511) / 512) * 512;
        pos = match pos.checked_add(padded) {
            Some(next) if next <= bytes.len() => next,
            _ => bytes.len(),
        };

        let typeflag = hdr[156];
        match typeflag {
            b'L' => {
                // GNU LongName
                let end = payload.iter().position(|&b| b == 0).unwrap_or(payload.len());
                next_long_name = Some(String::from_utf8_lossy(&payload[..end]).into_owned());
                continue;
            }
            b'K' => {
                // GNU LongLink
                let end = payload.iter().position(|&b| b == 0).unwrap_or(payload.len());
                next_long_link = Some(String::from_utf8_lossy(&payload[..end]).into_owned());
                continue;
            }
            b'x' => {
                next_pax = parse_pax_records(payload);
                continue;
            }
            b'g' => {
                // Global PAX header: skip metadata-only record
                continue;
            }
            _ => {}
        }

        let name = if let Some(pax_path) = next_pax.remove("path") {
            pax_path
        } else if let Some(gnu_name) = next_long_name.take() {
            gnu_name
        } else {
            let base = cstr_from_field(&hdr[0..100]);
            let prefix = if &hdr[257..262] == b"ustar" {
                cstr_from_field(&hdr[345..500])
            } else {
                String::new()
            };
            if prefix.is_empty() {
                base
            } else {
                format!("{prefix}/{base}")
            }
        };
        let linkname = next_pax
            .remove("linkpath")
            .or_else(|| next_long_link.take())
            .unwrap_or_else(|| cstr_from_field(&hdr[157..257]));
        next_pax.clear();
        next_long_name = None;
        next_long_link = None;

        if name.is_empty() {
            continue;
        }

        let mode = (parse_octal(&hdr[100..108]).unwrap_or(0o644) as u32) & 0o777;
        let mtime = parse_octal(&hdr[136..148]).unwrap_or(0);
        let is_dir = typeflag == b'5' || name.ends_with('/');
        let is_symlink = typeflag == b'2';

        if !is_dir && !is_symlink {
            if total_uncomp.saturating_add(payload.len()) > MAX_TOTAL_BYTES {
                return Err(Error::codec("tar", "TAR archive exceeds 64 MiB uncompressed limit"));
            }
            total_uncomp += payload.len();
        }

        entries.push(ArchiveEntry {
            path: name,
            data: if is_dir || is_symlink {
                Vec::new()
            } else {
                payload.to_vec()
            },
            mode: if mode == 0 {
                if is_dir { 0o755 } else { 0o644 }
            } else {
                mode
            },
            mtime,
            is_dir,
            is_symlink,
            link_target: if is_symlink && !linkname.is_empty() {
                Some(linkname)
            } else {
                None
            },
        });
    }

    Ok(ArchiveDoc {
        entries,
        ..ArchiveDoc::default()
    })
}

fn write_tar_header_block(
    name: &str,
    mode: u32,
    size: usize,
    mtime: u64,
    typeflag: u8,
    linkname: &str,
) -> [u8; 512] {
    let mut hdr = [0u8; 512];
    let (prefix, short_name) = split_ustar_path(name);
    let nb = short_name.as_bytes();
    hdr[..nb.len().min(100)].copy_from_slice(&nb[..nb.len().min(100)]);

    write_octal(&mut hdr[100..108], u64::from(mode & 0o7777));
    write_octal(&mut hdr[108..116], 0); // uid
    write_octal(&mut hdr[116..124], 0); // gid
    write_octal(&mut hdr[124..136], size as u64);
    write_octal(&mut hdr[136..148], mtime);
    hdr[148..156].fill(b' ');
    hdr[156] = typeflag;

    let lb = linkname.as_bytes();
    hdr[157..157 + lb.len().min(100)].copy_from_slice(&lb[..lb.len().min(100)]);

    hdr[257..263].copy_from_slice(b"ustar\0");
    hdr[263..265].copy_from_slice(b"00");
    hdr[265..269].copy_from_slice(b"root");
    hdr[297..301].copy_from_slice(b"root");
    write_octal(&mut hdr[329..337], 0);
    write_octal(&mut hdr[337..345], 0);

    let pb = prefix.as_bytes();
    hdr[345..345 + pb.len().min(155)].copy_from_slice(&pb[..pb.len().min(155)]);

    let sum: u64 = hdr.iter().map(|&b| u64::from(b)).sum();
    let cksum = format!("{sum:06o}\0 ");
    hdr[148..156].copy_from_slice(cksum.as_bytes());
    hdr
}

fn write_octal(dst: &mut [u8], val: u64) {
    let width = dst.len().saturating_sub(1);
    let formatted = format!("{val:0width$o}");
    let bytes = formatted.as_bytes();
    let copy_len = bytes.len().min(width);
    let start = bytes.len().saturating_sub(copy_len);
    dst[..copy_len].copy_from_slice(&bytes[start..]);
    if copy_len < dst.len() {
        dst[copy_len] = 0;
    }
}

fn split_ustar_path(path: &str) -> (String, String) {
    if path.len() <= 100 {
        return (String::new(), path.to_owned());
    }
    // Find a '/' split where prefix <= 155 and suffix <= 100
    for (idx, ch) in path.char_indices() {
        if ch == '/' && idx <= 155 && path.len() - idx - 1 <= 100 {
            return (path[..idx].to_owned(), path[idx + 1..].to_owned());
        }
    }
    let truncated: String = path.chars().take(100).collect();
    (String::new(), truncated)
}

fn format_pax_record(key: &str, value: &str) -> Vec<u8> {
    let body = format!(" {key}={value}\n");
    let mut total = body.len() + 1;
    loop {
        let len_str = total.to_string();
        let actual = len_str.len() + body.len();
        if actual == total {
            return format!("{len_str}{body}").into_bytes();
        }
        total = actual;
    }
}

fn encode_tar(entries: &[ArchiveEntry], deterministic: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for entry in entries.iter().take(MAX_ARCHIVE_ENTRIES) {
        let mut path = entry.path.clone();
        if entry.is_dir && !path.ends_with('/') {
            path.push('/');
        }
        let mtime = if deterministic { 0 } else { entry.mtime };

        // Emit PAX extended header if path cannot fit cleanly in USTAR fields
        let (prefix, short_name) = split_ustar_path(&path);
        let needs_pax = (prefix.is_empty() && short_name != path) || !path.is_ascii();
        if needs_pax {
            let pax_data = format_pax_record("path", &path);
            let pax_hdr = write_tar_header_block("PaxHeader", 0o644, pax_data.len(), 0, b'x', "");
            out.extend_from_slice(&pax_hdr);
            out.extend_from_slice(&pax_data);
            let pad = (512 - (pax_data.len() % 512)) % 512;
            out.resize(out.len() + pad, 0);
        }

        let typeflag = if entry.is_dir {
            b'5'
        } else if entry.is_symlink {
            b'2'
        } else {
            b'0'
        };
        let payload: &[u8] = if entry.is_dir || entry.is_symlink {
            &[]
        } else {
            entry.data.as_slice()
        };
        let hdr = write_tar_header_block(
            &path,
            entry.mode,
            payload.len(),
            mtime,
            typeflag,
            entry.link_target.as_deref().unwrap_or(""),
        );
        out.extend_from_slice(&hdr);
        out.extend_from_slice(payload);
        let pad = (512 - (payload.len() % 512)) % 512;
        out.resize(out.len() + pad, 0);
    }
    // Two 512-byte zero blocks terminate a POSIX TAR stream
    out.resize(out.len() + 1024, 0);
    out
}

fn gunzip_bounded(bytes: &[u8], limit: usize) -> Result<Vec<u8>> {
    if bytes.len() < 10 || bytes[0] != 0x1f || bytes[1] != 0x8b {
        return Err(Error::codec("gzip", "invalid Gzip magic bytes"));
    }
    let mut decoder = flate2::read::GzDecoder::new(bytes);
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match decoder.read(&mut buf) {
            Ok(0) => return Ok(out),
            Ok(n) => {
                if out.len().saturating_add(n) > limit {
                    return Err(Error::codec("gzip", "decompressed Gzip stream exceeds 64 MiB safety limit"));
                }
                out.extend_from_slice(&buf[..n]);
            }
            Err(e) => return Err(Error::codec("gzip", format!("Gzip decode error: {e}"))),
        }
    }
}

fn gzip_compress(data: &[u8], fname: Option<&str>, mtime: u32, level: u8) -> Result<Vec<u8>> {
    let mut builder = flate2::GzBuilder::new().mtime(mtime);
    if let Some(name) = fname
        && !name.is_empty()
    {
        builder = builder.filename(name.as_bytes());
    }
    let mut enc = builder.write(Vec::new(), flate2::Compression::new(u32::from(level.min(9))));
    enc.write_all(data)
        .map_err(|e| Error::codec("gzip", format!("Gzip encode error: {e}")))?;
    enc.finish()
        .map_err(|e| Error::codec("gzip", format!("Gzip finish error: {e}")))
}

fn parse_tar_gz(bytes: &[u8]) -> Result<ArchiveDoc> {
    let tar_bytes = gunzip_bounded(bytes, MAX_TOTAL_BYTES)?;
    parse_tar(&tar_bytes)
}

// ---------------------------------------------------------------------------
// 4. Standalone GZIP reader & writer (RFC 1952 with FNAME/MTIME)
// ---------------------------------------------------------------------------

fn parse_gzip(bytes: &[u8]) -> Result<ArchiveDoc> {
    if bytes.len() < 10 || bytes[0] != 0x1f || bytes[1] != 0x8b {
        return Err(Error::codec("gzip", "invalid Gzip header"));
    }
    let flags = bytes[3];
    let mtime = u64::from(u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]));
    let mut pos = 10usize;
    // FEXTRA
    if (flags & 0x04) != 0 {
        if pos + 2 > bytes.len() {
            return Err(Error::codec("gzip", "truncated Gzip FEXTRA header"));
        }
        let xlen = usize::from(u16::from_le_bytes([bytes[pos], bytes[pos + 1]]));
        pos = pos.saturating_add(2).saturating_add(xlen);
    }
    // FNAME (null-terminated original filename)
    let fname = if (flags & 0x08) != 0 && pos < bytes.len() {
        let end = bytes[pos..]
            .iter()
            .position(|&b| b == 0)
            .map_or(bytes.len(), |i| pos + i);
        let s = String::from_utf8_lossy(&bytes[pos..end]).into_owned();
        if s.is_empty() {
            "payload.bin".to_owned()
        } else {
            s
        }
    } else {
        "payload.bin".to_owned()
    };

    let data = gunzip_bounded(bytes, MAX_ENTRY_BYTES)?;
    Ok(ArchiveDoc {
        entries: vec![ArchiveEntry {
            path: fname,
            data,
            mode: 0o644,
            mtime,
            is_dir: false,
            is_symlink: false,
            link_target: None,
        }],
        ..ArchiveDoc::default()
    })
}

fn encode_gzip(doc: &ArchiveDoc, level: u8, deterministic: bool) -> Result<Vec<u8>> {
    let files: Vec<&ArchiveEntry> = doc
        .entries
        .iter()
        .filter(|e| !e.is_dir && !e.is_symlink)
        .collect();
    if files.len() == 1 {
        let f = files[0];
        let base = f.path.rsplit('/').next().unwrap_or("payload.bin");
        let mtime = if deterministic { 0 } else { f.mtime as u32 };
        // Guard: if the single file itself starts with TAR magic, still encode cleanly as Gzip
        return gzip_compress(&f.data, Some(base), mtime, level);
    }
    // Multi-file or empty archive exported to standalone `.gz`: pack clean JSON inventory bundle
    // so re-inspecting the output always identifies cleanly as `Format::Gzip` (not `TarGz`).
    let info = build_archive_info(Format::Gzip, doc);
    let manifest = encode_json_manifest(doc, &info);
    gzip_compress(manifest.as_bytes(), Some("archive-manifest.json"), 0, level)
}

// ---------------------------------------------------------------------------
// 5. CPIO reader & writer (SVR4 newc 070701, crc 070702, POSIX odc 070707)
// ---------------------------------------------------------------------------

fn parse_hex_u32(field: &[u8]) -> Option<u32> {
    let s = std::str::from_utf8(field).ok()?;
    u32::from_str_radix(s.trim(), 16).ok()
}

#[allow(clippy::too_many_lines)]
fn parse_cpio(bytes: &[u8]) -> Result<ArchiveDoc> {
    if bytes.len() < 6 {
        return Err(Error::codec("cpio", "CPIO archive is truncated"));
    }
    let mut entries = Vec::new();
    let mut total_uncomp = 0usize;
    let mut pos = 0usize;

    if bytes.starts_with(b"070701") || bytes.starts_with(b"070702") {
        while pos.saturating_add(110) <= bytes.len() && entries.len() < MAX_ARCHIVE_ENTRIES {
            let magic = &bytes[pos..pos + 6];
            if magic != b"070701" && magic != b"070702" {
                break;
            }
            let mode_full = parse_hex_u32(&bytes[pos + 14..pos + 22]).unwrap_or(0o100_644);
            let mtime = u64::from(parse_hex_u32(&bytes[pos + 46..pos + 54]).unwrap_or(0));
            let filesize = parse_hex_u32(&bytes[pos + 54..pos + 62]).unwrap_or(0) as usize;
            let namesize = parse_hex_u32(&bytes[pos + 94..pos + 102]).unwrap_or(0) as usize;
            if namesize == 0 || namesize > 4096 || filesize > MAX_ENTRY_BYTES {
                break;
            }
            let Some(name_end) = pos.checked_add(110).and_then(|n| n.checked_add(namesize)) else {
                break;
            };
            if name_end > bytes.len() {
                break;
            }
            let raw_name = &bytes[pos + 110..name_end];
            let trimmed_name = raw_name.strip_suffix(b"\0").unwrap_or(raw_name);
            let name = String::from_utf8_lossy(trimmed_name).into_owned();

            let data_start = (name_end + 3) & !3;
            let Some(data_end) = data_start.checked_add(filesize) else {
                break;
            };
            if data_end > bytes.len() {
                break;
            }
            let next_pos = (data_end + 3) & !3;
            pos = next_pos.min(bytes.len());

            if name == "TRAILER!!!" {
                break;
            }

            let is_dir = (mode_full & 0o170_000) == 0o040_000 || name.ends_with('/');
            let is_symlink = (mode_full & 0o170_000) == 0o120_000;
            let payload = &bytes[data_start..data_end];
            if !is_dir && !is_symlink {
                if total_uncomp.saturating_add(payload.len()) > MAX_TOTAL_BYTES {
                    return Err(Error::codec("cpio", "CPIO archive exceeds 64 MiB uncompressed limit"));
                }
                total_uncomp += payload.len();
            }
            let mode = if mode_full & 0o777 != 0 {
                mode_full & 0o777
            } else if is_dir {
                0o755
            } else {
                0o644
            };
            entries.push(ArchiveEntry {
                path: name,
                data: if is_dir || is_symlink {
                    Vec::new()
                } else {
                    payload.to_vec()
                },
                mode,
                mtime,
                is_dir,
                is_symlink,
                link_target: if is_symlink {
                    Some(String::from_utf8_lossy(payload).into_owned())
                } else {
                    None
                },
            });
        }
    } else if bytes.starts_with(b"070707") {
        // POSIX.1 odc ASCII format (76-byte header)
        while pos.saturating_add(76) <= bytes.len() && entries.len() < MAX_ARCHIVE_ENTRIES {
            if &bytes[pos..pos + 6] != b"070707" {
                break;
            }
            let mode_full = parse_octal(&bytes[pos + 18..pos + 24]).unwrap_or(0o100_644) as u32;
            let mtime = parse_octal(&bytes[pos + 48..pos + 59]).unwrap_or(0);
            let namesize = parse_octal(&bytes[pos + 59..pos + 65]).unwrap_or(0) as usize;
            let filesize = parse_octal(&bytes[pos + 65..pos + 76]).unwrap_or(0) as usize;
            if namesize == 0 || namesize > 4096 || filesize > MAX_ENTRY_BYTES {
                break;
            }
            let Some(name_end) = pos.checked_add(76).and_then(|n| n.checked_add(namesize)) else {
                break;
            };
            let Some(data_end) = name_end.checked_add(filesize) else {
                break;
            };
            if data_end > bytes.len() {
                break;
            }
            let raw_name = &bytes[pos + 76..name_end];
            let name = String::from_utf8_lossy(raw_name.strip_suffix(b"\0").unwrap_or(raw_name))
                .into_owned();
            let payload = &bytes[name_end..data_end];
            pos = data_end;
            if name == "TRAILER!!!" {
                break;
            }
            let is_dir = (mode_full & 0o170_000) == 0o040_000 || name.ends_with('/');
            let is_symlink = (mode_full & 0o170_000) == 0o120_000;
            if !is_dir && !is_symlink {
                if total_uncomp.saturating_add(payload.len()) > MAX_TOTAL_BYTES {
                    return Err(Error::codec("cpio", "CPIO archive exceeds 64 MiB uncompressed limit"));
                }
                total_uncomp += payload.len();
            }
            entries.push(ArchiveEntry {
                path: name,
                data: if is_dir || is_symlink {
                    Vec::new()
                } else {
                    payload.to_vec()
                },
                mode: (mode_full & 0o777).max(0o444),
                mtime,
                is_dir,
                is_symlink,
                link_target: if is_symlink {
                    Some(String::from_utf8_lossy(payload).into_owned())
                } else {
                    None
                },
            });
        }
    } else {
        return Err(Error::codec(
            "cpio",
            "unsupported CPIO magic (expected 070701, 070702, or 070707)",
        ));
    }

    Ok(ArchiveDoc {
        entries,
        ..ArchiveDoc::default()
    })
}

fn push_cpio_newc_record(
    out: &mut Vec<u8>,
    ino: u32,
    mode_full: u32,
    mtime: u32,
    name: &str,
    data: &[u8],
) {
    let name_bytes = name.as_bytes();
    let namesize = name_bytes.len() + 1;
    let nlink = if (mode_full & 0o170_000) == 0o040_000 { 2u32 } else { 1u32 };
    let header = format!(
        "070701{ino:08X}{mode_full:08X}{:08X}{:08X}{nlink:08X}{mtime:08X}{:08X}{:08X}{:08X}{:08X}{:08X}{namesize:08X}{:08X}",
        0u32,
        0u32,
        data.len() as u32,
        0u32,
        0u32,
        0u32,
        0u32,
        0u32,
    );
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(name_bytes);
    out.push(0);
    while out.len() % 4 != 0 {
        out.push(0);
    }
    out.extend_from_slice(data);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn encode_cpio(entries: &[ArchiveEntry], deterministic: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for (idx, entry) in entries.iter().take(MAX_ARCHIVE_ENTRIES).enumerate() {
        let ftype = if entry.is_dir {
            0o040_000u32
        } else if entry.is_symlink {
            0o120_000u32
        } else {
            0o100_000u32
        };
        let mode_full = ftype | (entry.mode & 0o777);
        let mtime = if deterministic { 0 } else { entry.mtime as u32 };
        let data: &[u8] = if entry.is_dir {
            &[]
        } else if entry.is_symlink {
            entry.link_target.as_deref().unwrap_or("").as_bytes()
        } else {
            entry.data.as_slice()
        };
        push_cpio_newc_record(&mut out, (idx + 1) as u32, mode_full, mtime, &entry.path, data);
    }
    push_cpio_newc_record(&mut out, 0, 0, 0, "TRAILER!!!", &[]);
    out
}

// ---------------------------------------------------------------------------
// 6. Unix AR reader & writer (GNU `//` & BSD `#1/` long names)
// ---------------------------------------------------------------------------

fn parse_ar(bytes: &[u8]) -> Result<ArchiveDoc> {
    if !bytes.starts_with(b"!<arch>\n") {
        return Err(Error::codec("ar", "invalid AR archive magic (expected !<arch>\\n)"));
    }
    let mut pos = 8usize;
    let mut gnu_names: Vec<u8> = Vec::new();
    let mut entries = Vec::new();
    let mut total_uncomp = 0usize;

    while pos.saturating_add(60) <= bytes.len() && entries.len() < MAX_ARCHIVE_ENTRIES {
        let hdr = &bytes[pos..pos + 60];
        if &hdr[58..60] != b"`\n" {
            break;
        }
        let raw_name = String::from_utf8_lossy(&hdr[0..16]).into_owned();
        let mtime = std::str::from_utf8(&hdr[16..28])
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(0);
        let mode = std::str::from_utf8(&hdr[40..48])
            .ok()
            .and_then(|s| u32::from_str_radix(s.trim(), 8).ok())
            .map_or(0o644, |m| m & 0o777);
        let size = std::str::from_utf8(&hdr[48..58])
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(0);
        if size > MAX_ENTRY_BYTES {
            return Err(Error::codec("ar", "AR member exceeds 32 MiB safety limit"));
        }
        let data_start = pos + 60;
        let Some(data_end) = data_start.checked_add(size) else {
            break;
        };
        if data_end > bytes.len() {
            break;
        }
        let payload = &bytes[data_start..data_end];
        pos = data_end + (size % 2);

        let trimmed = raw_name.trim_end();
        if trimmed == "//" {
            gnu_names = payload.to_vec();
            continue;
        }
        if trimmed == "/" || trimmed == "/SYM64/" || trimmed == "__.SYMDEF" || trimmed == "__.SYMDEF SORTED" {
            continue;
        }

        let (name, file_bytes): (String, &[u8]) = if let Some(rest) = trimmed.strip_prefix("#1/") {
            let nlen = rest.trim().parse::<usize>().unwrap_or(0).min(payload.len());
            let name_slice = &payload[..nlen];
            let end = name_slice.iter().position(|&b| b == 0).unwrap_or(name_slice.len());
            (
                String::from_utf8_lossy(&name_slice[..end]).into_owned(),
                &payload[nlen..],
            )
        } else if let Some(off_str) = trimmed.strip_prefix('/') {
            let off = off_str.trim().parse::<usize>().unwrap_or(usize::MAX);
            let resolved = if off < gnu_names.len() {
                let slice = &gnu_names[off..];
                let end = slice
                    .iter()
                    .position(|&b| b == b'\n' || b == 0)
                    .unwrap_or(slice.len());
                let s = String::from_utf8_lossy(&slice[..end]).into_owned();
                s.trim_end_matches('/').to_owned()
            } else {
                trimmed.to_owned()
            };
            (resolved, payload)
        } else {
            (trimmed.trim_end_matches('/').to_owned(), payload)
        };

        if name.is_empty() {
            continue;
        }
        if total_uncomp.saturating_add(file_bytes.len()) > MAX_TOTAL_BYTES {
            return Err(Error::codec("ar", "AR archive exceeds 64 MiB uncompressed limit"));
        }
        total_uncomp += file_bytes.len();
        entries.push(ArchiveEntry {
            path: name,
            data: file_bytes.to_vec(),
            mode: if mode == 0 { 0o644 } else { mode },
            mtime,
            is_dir: false,
            is_symlink: false,
            link_target: None,
        });
    }

    Ok(ArchiveDoc {
        entries,
        ..ArchiveDoc::default()
    })
}

fn push_ar_member(out: &mut Vec<u8>, name_field: &str, mtime: u64, mode: u32, data: &[u8]) {
    let mut name_buf = [b' '; 16];
    let nb = name_field.as_bytes();
    name_buf[..nb.len().min(16)].copy_from_slice(&nb[..nb.len().min(16)]);
    out.extend_from_slice(&name_buf);
    let meta = format!(
        "{mtime:<12}{:<6}{:<6}{:<8o}{:<10}`\n",
        0u32,
        0u32,
        0o100_000u32 | (mode & 0o777),
        data.len()
    );
    out.extend_from_slice(meta.as_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(b'\n');
    }
}

fn encode_ar(entries: &[ArchiveEntry], deterministic: bool) -> Vec<u8> {
    let files: Vec<&ArchiveEntry> = entries
        .iter()
        .filter(|e| !e.is_dir && !e.is_symlink)
        .take(MAX_ARCHIVE_ENTRIES)
        .collect();

    let mut gnu_table = Vec::new();
    let mut name_fields: Vec<String> = Vec::with_capacity(files.len());
    for entry in &files {
        if entry.path.len() <= 15 && !entry.path.contains('/') {
            name_fields.push(format!("{}/", entry.path));
        } else {
            let offset = gnu_table.len();
            gnu_table.extend_from_slice(entry.path.as_bytes());
            gnu_table.extend_from_slice(b"/\n");
            name_fields.push(format!("/{offset}"));
        }
    }

    let mut out = Vec::from(b"!<arch>\n".as_slice());
    if !gnu_table.is_empty() {
        push_ar_member(&mut out, "//", 0, 0o644, &gnu_table);
    }
    for (entry, field) in files.iter().zip(name_fields.iter()) {
        let mtime = if deterministic { 0 } else { entry.mtime };
        push_ar_member(&mut out, field, mtime, entry.mode, &entry.data);
    }
    out
}

// ---------------------------------------------------------------------------
// 7. Debian .deb package reader & writer
// ---------------------------------------------------------------------------

fn parse_rfc822_fields(text: &str) -> Vec<(String, String)> {
    let mut fields: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        if line.is_empty() {
            break;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some((_, val)) = fields.last_mut() {
                val.push(' ');
                val.push_str(line.trim());
            }
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            fields.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }
    fields
}

fn parse_deb(bytes: &[u8]) -> Result<ArchiveDoc> {
    let outer = parse_ar(bytes)?;
    let mut doc = ArchiveDoc::default();

    for member in &outer.entries {
        let name = member.path.as_str();
        if name.starts_with("control.tar") {
            let ctrl_doc = if std::path::Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("gz"))
            {
                parse_tar_gz(&member.data).ok()
            } else if name == "control.tar" {
                parse_tar(&member.data).ok()
            } else {
                None
            };
            if let Some(cdoc) = ctrl_doc {
                for ce in &cdoc.entries {
                    let clean = ce.path.trim_start_matches("./");
                    if clean == "control" {
                        let text = String::from_utf8_lossy(&ce.data);
                        for (k, v) in parse_rfc822_fields(&text) {
                            match k.as_str() {
                                "Package" => doc.package_name = Some(v),
                                "Version" => doc.package_version = Some(v),
                                _ => doc.package_meta.push((k, v)),
                            }
                        }
                    }
                }
            }
        } else if name.starts_with("data.tar") {
            let data_doc = if std::path::Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("gz"))
            {
                parse_tar_gz(&member.data)?
            } else if name == "data.tar" {
                parse_tar(&member.data)?
            } else {
                return Err(Error::codec(
                    "deb",
                    format!("unsupported Debian data member compression: {name}"),
                ));
            };
            for mut de in data_doc.entries {
                while de.path.starts_with("./") {
                    de.path.drain(..2);
                }
                if !de.path.is_empty() {
                    doc.entries.push(de);
                }
            }
        }
    }

    if doc.entries.is_empty() && doc.package_name.is_none() {
        // Fallback: surface outer members if non-standard ar
        doc.entries = outer.entries;
    }
    Ok(doc)
}

fn encode_deb(doc: &ArchiveDoc, level: u8, deterministic: bool) -> Result<Vec<u8>> {
    let pkg_name = sanitize_pkg_token(doc.package_name.as_deref().unwrap_or("export2-pkg"));
    let pkg_ver = sanitize_pkg_version(doc.package_version.as_deref().unwrap_or("1.0.0"));
    let arch = doc
        .package_meta
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("Architecture"))
        .map_or("all", |(_, v)| v.as_str());
    let maintainer = doc
        .package_meta
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("Maintainer"))
        .map_or("Export2 Packager <pkg@example.com>", |(_, v)| v.as_str());
    let desc = doc
        .package_meta
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("Description") || k.eq_ignore_ascii_case("Summary"))
        .map_or("Package converted by Export2", |(_, v)| v.as_str());

    let total_kb: u64 = doc
        .entries
        .iter()
        .map(|e| e.data.len() as u64)
        .sum::<u64>()
        .div_ceil(1024)
        .max(1);

    let control_text = format!(
        "Package: {pkg_name}\nVersion: {pkg_ver}\nArchitecture: {arch}\nMaintainer: {maintainer}\nInstalled-Size: {total_kb}\nDescription: {desc}\n"
    );

    let ctrl_entries = vec![ArchiveEntry {
        path: "./control".to_owned(),
        data: control_text.into_bytes(),
        mode: 0o644,
        mtime: 0,
        is_dir: false,
        is_symlink: false,
        link_target: None,
    }];
    let control_tar = encode_tar(&ctrl_entries, true);
    let control_tar_gz = gzip_compress(&control_tar, None, 0, level)?;

    let data_entries: Vec<ArchiveEntry> = doc
        .entries
        .iter()
        .map(|e| {
            let clean = sanitize_archive_path(&e.path);
            let mut cloned = e.clone();
            cloned.path = if clean.is_empty() {
                "./payload.bin".to_owned()
            } else {
                format!("./{clean}")
            };
            cloned
        })
        .collect();
    let data_tar = encode_tar(&data_entries, deterministic);
    let data_tar_gz = gzip_compress(&data_tar, None, 0, level)?;

    let mut out = Vec::from(b"!<arch>\n".as_slice());
    push_ar_member(&mut out, "debian-binary", 0, 0o644, b"2.0\n");
    push_ar_member(&mut out, "control.tar.gz", 0, 0o644, &control_tar_gz);
    push_ar_member(&mut out, "data.tar.gz", 0, 0o644, &data_tar_gz);
    Ok(out)
}

// ---------------------------------------------------------------------------
// 8. Python Wheel (.whl) reader & writer (PEP 427)
// ---------------------------------------------------------------------------

fn parse_whl(bytes: &[u8]) -> Result<ArchiveDoc> {
    let mut doc = parse_zip(bytes)?;
    for entry in &doc.entries {
        if entry.path.ends_with(".dist-info/METADATA") {
            let text = String::from_utf8_lossy(&entry.data);
            for (k, v) in parse_rfc822_fields(&text) {
                match k.as_str() {
                    "Name" => doc.package_name = Some(v),
                    "Version" => doc.package_version = Some(v),
                    "Summary" | "Author" | "License" | "Requires-Python" => {
                        doc.package_meta.push((k, v));
                    }
                    _ => {}
                }
            }
        } else if entry.path.ends_with(".dist-info/WHEEL") {
            let text = String::from_utf8_lossy(&entry.data);
            for (k, v) in parse_rfc822_fields(&text) {
                if matches!(k.as_str(), "Wheel-Version" | "Tag" | "Root-Is-Purelib") {
                    doc.package_meta.push((k, v));
                }
            }
        }
    }
    Ok(doc)
}

fn encode_whl(doc: &ArchiveDoc, level: u8, deterministic: bool) -> Vec<u8> {
    let pkg_name = sanitize_pkg_token(doc.package_name.as_deref().unwrap_or("export2_pkg"))
        .replace('-', "_");
    let pkg_ver = sanitize_pkg_version(doc.package_version.as_deref().unwrap_or("1.0.0"));
    let dist_dir = format!("{pkg_name}-{pkg_ver}.dist-info");

    let mut entries: Vec<ArchiveEntry> = doc
        .entries
        .iter()
        .filter(|e| !e.path.ends_with(".dist-info/RECORD"))
        .cloned()
        .collect();

    let has_meta = entries.iter().any(|e| e.path.ends_with(".dist-info/METADATA"));
    if !has_meta {
        let summary = doc
            .package_meta
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("Summary") || k.eq_ignore_ascii_case("Description"))
            .map_or("Python wheel packaged by Export2", |(_, v)| v.as_str());
        let meta = format!(
            "Metadata-Version: 2.1\nName: {pkg_name}\nVersion: {pkg_ver}\nSummary: {summary}\n"
        );
        entries.push(ArchiveEntry {
            path: format!("{dist_dir}/METADATA"),
            data: meta.into_bytes(),
            mode: 0o644,
            mtime: 0,
            is_dir: false,
            is_symlink: false,
            link_target: None,
        });
    }

    let has_wheel = entries.iter().any(|e| e.path.ends_with(".dist-info/WHEEL"));
    if !has_wheel {
        let wheel_txt = "Wheel-Version: 1.0\nGenerator: export2\nRoot-Is-Purelib: true\nTag: py3-none-any\n";
        entries.push(ArchiveEntry {
            path: format!("{dist_dir}/WHEEL"),
            data: wheel_txt.as_bytes().to_vec(),
            mode: 0o644,
            mtime: 0,
            is_dir: false,
            is_symlink: false,
            link_target: None,
        });
    }

    // Build PEP 427 RECORD file with urlsafe base64 SHA-256 digests
    let record_path = format!("{dist_dir}/RECORD");
    let mut record = String::new();
    for e in &entries {
        if e.is_dir {
            continue;
        }
        let digest = sha256_bytes(&e.data);
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest);
        let _ = writeln!(record, "{},sha256={b64},{}", e.path, e.data.len());
    }
    let _ = writeln!(record, "{record_path},,");
    entries.push(ArchiveEntry {
        path: record_path,
        data: record.into_bytes(),
        mode: 0o644,
        mtime: 0,
        is_dir: false,
        is_symlink: false,
        link_target: None,
    });

    encode_zip(&entries, level, deterministic)
}

// ---------------------------------------------------------------------------
// 9. Java Archive (.jar) reader & writer
// ---------------------------------------------------------------------------

fn parse_jar(bytes: &[u8]) -> Result<ArchiveDoc> {
    let mut doc = parse_zip(bytes)?;
    if let Some(mf) = doc
        .entries
        .iter()
        .find(|e| e.path.eq_ignore_ascii_case("META-INF/MANIFEST.MF"))
    {
        let text = String::from_utf8_lossy(&mf.data);
        // Unfold RFC 822 JAR manifest 72-byte continuation lines (leading space joins directly)
        let mut unfolded = String::new();
        for line in text.lines() {
            if let Some(cont) = line.strip_prefix(' ') {
                unfolded.push_str(cont);
            } else {
                if !unfolded.is_empty() {
                    unfolded.push('\n');
                }
                unfolded.push_str(line);
            }
        }
        for line in unfolded.lines() {
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim();
                let val = v.trim();
                match key {
                    "Implementation-Title" | "Automatic-Module-Name" if doc.package_name.is_none() => {
                        doc.package_name = Some(val.to_owned());
                    }
                    "Implementation-Version" if doc.package_version.is_none() => {
                        doc.package_version = Some(val.to_owned());
                    }
                    "Main-Class" | "Created-By" | "Manifest-Version" | "Specification-Title" => {
                        doc.package_meta.push((key.to_owned(), val.to_owned()));
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(doc)
}

fn encode_jar(doc: &ArchiveDoc, level: u8, deterministic: bool) -> Vec<u8> {
    let mut entries = Vec::with_capacity(doc.entries.len() + 1);
    let existing_mf = doc
        .entries
        .iter()
        .find(|e| e.path.eq_ignore_ascii_case("META-INF/MANIFEST.MF"));

    if let Some(mf) = existing_mf {
        entries.push(mf.clone());
    } else {
        let mut mf = String::from("Manifest-Version: 1.0\nCreated-By: Export2\n");
        if let Some(name) = &doc.package_name {
            let _ = writeln!(mf, "Implementation-Title: {name}");
        }
        if let Some(ver) = &doc.package_version {
            let _ = writeln!(mf, "Implementation-Version: {ver}");
        }
        for (k, v) in &doc.package_meta {
            if k == "Main-Class" {
                let _ = writeln!(mf, "Main-Class: {v}");
            }
        }
        mf.push('\n');
        entries.push(ArchiveEntry {
            path: "META-INF/MANIFEST.MF".to_owned(),
            data: mf.into_bytes(),
            mode: 0o644,
            mtime: 0,
            is_dir: false,
            is_symlink: false,
            link_target: None,
        });
    }

    for e in &doc.entries {
        if !e.path.eq_ignore_ascii_case("META-INF/MANIFEST.MF") {
            entries.push(e.clone());
        }
    }

    encode_zip(&entries, level, deterministic)
}

// ---------------------------------------------------------------------------
// Symbolic archive operations (8 ops)
// ---------------------------------------------------------------------------

fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn pattern_matches_path(pattern: &str, path: &str) -> bool {
    let pat = pattern.trim();
    if pat.is_empty() {
        return false;
    }
    if pat.contains('*') || pat.contains('?') {
        glob_match(pat, path)
            || path
                .rsplit('/')
                .next()
                .is_some_and(|base| glob_match(pat, base))
    } else {
        path.contains(pat)
    }
}

pub(crate) fn is_os_junk_path(path: &str) -> bool {
    let norm = path.replace('\\', "/");
    if norm.starts_with("__MACOSX/") || norm.contains("/__MACOSX/") || norm == "__MACOSX" {
        return true;
    }
    let base = norm.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    matches!(base, ".DS_Store" | "Thumbs.db" | "desktop.ini" | "ehthumbs.db")
        || base.starts_with("._")
}

pub(crate) fn is_unsafe_archive_path(path: &str) -> bool {
    if path.is_empty() || path.contains('\0') || path.contains('\\') {
        return true;
    }
    let trimmed = path.trim_start_matches("./");
    if trimmed.starts_with('/') {
        return true;
    }
    if trimmed.len() >= 2
        && trimmed.as_bytes()[0].is_ascii_alphabetic()
        && trimmed.as_bytes()[1] == b':'
    {
        return true;
    }
    for seg in trimmed.split('/') {
        if seg == ".." || (seg.len() >= 2 && seg.chars().all(|c| c == '.')) {
            return true;
        }
    }
    false
}

pub(crate) fn sanitize_archive_path(raw: &str) -> String {
    let normalized = raw.replace('\\', "/");
    let without_drive = if normalized.len() >= 2
        && normalized.as_bytes()[0].is_ascii_alphabetic()
        && normalized.as_bytes()[1] == b':'
    {
        &normalized[2..]
    } else {
        normalized.as_str()
    };
    let mut parts = Vec::new();
    for seg in without_drive.split('/') {
        let clean: String = seg.chars().filter(|c| !c.is_control()).collect();
        let trimmed = clean.trim();
        if trimmed.is_empty() || trimmed.chars().all(|c| c == '.') {
            continue;
        }
        parts.push(trimmed.to_owned());
    }
    parts.join("/")
}

fn apply_filter(doc: &mut ArchiveDoc, include: &[String], exclude: &[String], strip_junk: bool) {
    doc.entries.retain(|e| {
        if strip_junk && is_os_junk_path(&e.path) {
            return false;
        }
        if !include.is_empty() && !include.iter().any(|pat| pattern_matches_path(pat, &e.path)) {
            return false;
        }
        if exclude.iter().any(|pat| pattern_matches_path(pat, &e.path)) {
            return false;
        }
        true
    });
}

fn apply_strip_prefix(doc: &mut ArchiveDoc, prefix: Option<&str>, levels: u8) {
    let norm_prefix = prefix.map(|p| {
        let trimmed = p.trim().trim_start_matches('/').trim_end_matches('/');
        format!("{trimmed}/")
    });

    doc.entries.retain_mut(|e| {
        let mut p = e.path.replace('\\', "/");
        if let Some(ref pref) = norm_prefix {
            if p.starts_with(pref.as_str()) {
                p.drain(..pref.len());
            } else if p.trim_end_matches('/') == pref.trim_end_matches('/') {
                return false;
            }
        } else if levels > 0 {
            let parts: Vec<&str> = p.split('/').filter(|s| !s.is_empty()).collect();
            if parts.len() <= usize::from(levels) {
                return false;
            }
            p = parts[usize::from(levels)..].join("/");
            if e.is_dir && !p.ends_with('/') {
                p.push('/');
            }
        }
        if p.is_empty() || p == "/" {
            return false;
        }
        e.path = p;
        true
    });
}

fn apply_add_prefix(doc: &mut ArchiveDoc, prefix: &str) {
    let clean_prefix = sanitize_archive_path(prefix);
    if clean_prefix.is_empty() {
        return;
    }
    for e in &mut doc.entries {
        let clean = e.path.trim_start_matches('/');
        e.path = format!("{clean_prefix}/{clean}");
    }
}

fn apply_dedupe(doc: &mut ArchiveDoc, by_content: bool) {
    let mut seen_paths = BTreeSet::new();
    let mut seen_hashes = BTreeSet::new();
    let mut kept = Vec::with_capacity(doc.entries.len());

    for e in doc.entries.drain(..) {
        let norm_path = e.path.trim_start_matches("./").to_owned();
        if !seen_paths.insert(norm_path) {
            continue;
        }
        if by_content && !e.is_dir && !e.is_symlink {
            let h = sha256_hex(&e.data);
            if !seen_hashes.insert(h) {
                continue;
            }
        }
        kept.push(e);
    }
    doc.entries = kept;
}

fn apply_normalize(
    doc: &mut ArchiveDoc,
    sort_entries: bool,
    zero_timestamps: bool,
    sanitize_paths: bool,
) {
    if sanitize_paths {
        doc.entries.retain_mut(|e| {
            if e.is_symlink {
                return false;
            }
            let clean = sanitize_archive_path(&e.path);
            if clean.is_empty() {
                return false;
            }
            e.path = if e.is_dir { format!("{clean}/") } else { clean };
            true
        });
    }
    if zero_timestamps {
        for e in &mut doc.entries {
            e.mtime = 0;
            e.mode = if e.is_dir || (e.mode & 0o111) != 0 {
                0o755
            } else {
                0o644
            };
        }
    }
    if sort_entries {
        doc.entries.sort_by(|a, b| a.path.cmp(&b.path));
    }
}

fn apply_flatten(doc: &mut ArchiveDoc, separator: Option<&str>) {
    let mut used = BTreeSet::new();
    let mut flat = Vec::new();
    for mut e in doc.entries.drain(..) {
        if e.is_dir {
            continue;
        }
        let clean = sanitize_archive_path(&e.path);
        if clean.is_empty() {
            continue;
        }
        let base = if let Some(sep) = separator {
            clean.replace('/', sep)
        } else {
            clean.rsplit('/').next().unwrap_or(&clean).to_owned()
        };
        let final_name = if used.insert(base.clone()) {
            base
        } else {
            let (stem, ext) = match base.rsplit_once('.') {
                Some((s, x)) if !s.is_empty() => (s, Some(x)),
                _ => (base.as_str(), None),
            };
            let mut chosen = base.clone();
            for n in 2usize.. {
                let cand = match ext {
                    Some(x) => format!("{stem}_{n}.{x}"),
                    None => format!("{stem}_{n}"),
                };
                if used.insert(cand.clone()) {
                    chosen = cand;
                    break;
                }
            }
            chosen
        };
        e.path = final_name;
        flat.push(e);
    }
    doc.entries = flat;
}

fn apply_rename(doc: &mut ArchiveDoc, from: &str, to: &str) -> usize {
    if from.is_empty() {
        return 0;
    }
    let mut changed = 0usize;
    for e in &mut doc.entries {
        if e.path.contains(from) {
            let next = e.path.replace(from, to);
            let clean = next.trim_start_matches('/');
            if !clean.is_empty() {
                clean.clone_into(&mut e.path);
                changed += 1;
            }
        }
    }
    changed
}

fn apply_chmod(doc: &mut ArchiveDoc, pattern: Option<&str>, mode: u32) -> usize {
    let clamped = mode & 0o7777;
    let mut changed = 0usize;
    for e in &mut doc.entries {
        if e.is_dir || e.is_symlink {
            continue;
        }
        let matches = match pattern {
            Some(pat) if !pat.trim().is_empty() => pattern_matches_path(pat, &e.path),
            _ => true,
        };
        if matches {
            e.mode = clamped;
            changed += 1;
        }
    }
    changed
}

/// Computes an entry-level SHA-256 structural diff between two archive or package containers.
#[must_use]
pub(crate) fn diff_archives(
    before_fmt: Format,
    before_bytes: &[u8],
    after_fmt: Format,
    after_bytes: &[u8],
) -> Option<crate::diff::ArchiveDiff> {
    let before_doc = parse_archive(before_fmt, before_bytes).ok()?;
    let after_doc = parse_archive(after_fmt, after_bytes).ok()?;
    let before_info = build_archive_info(before_fmt, &before_doc);
    let after_info = build_archive_info(after_fmt, &after_doc);

    let mut before_map: BTreeMap<String, String> = BTreeMap::new();
    for e in &before_doc.entries {
        if !e.is_dir {
            let norm = sanitize_archive_path(&e.path);
            if !norm.is_empty() {
                before_map.insert(norm, sha256_hex(&e.data));
            }
        }
    }
    let mut after_map: BTreeMap<String, String> = BTreeMap::new();
    for e in &after_doc.entries {
        if !e.is_dir {
            let norm = sanitize_archive_path(&e.path);
            if !norm.is_empty() {
                after_map.insert(norm, sha256_hex(&e.data));
            }
        }
    }

    let mut added_entries = Vec::new();
    let mut removed_entries = Vec::new();
    let mut modified_entries = Vec::new();
    let mut unchanged_count = 0usize;

    for (path, after_hash) in &after_map {
        match before_map.get(path) {
            None => added_entries.push(path.clone()),
            Some(before_hash) if before_hash != after_hash => modified_entries.push(path.clone()),
            Some(_) => unchanged_count += 1,
        }
    }
    for path in before_map.keys() {
        if !after_map.contains_key(path) {
            removed_entries.push(path.clone());
        }
    }

    Some(crate::diff::ArchiveDiff {
        added_entries,
        removed_entries,
        modified_entries,
        unchanged_count,
        root_hash_matches: before_info.root_sha256 == after_info.root_sha256,
    })
}

fn apply_manifest(doc: &mut ArchiveDoc, include_sha256: bool) {
    doc.entries
        .retain(|e| e.path.trim_start_matches("./") != "export2-manifest.json");
    let mut files = Vec::new();
    let mut merkle_lines = Vec::new();
    for e in &doc.entries {
        if e.is_dir {
            continue;
        }
        let h = sha256_hex(&e.data);
        let norm = sanitize_archive_path(&e.path);
        merkle_lines.push(format!("{norm}:{}:{h}", e.data.len()));

        let mut obj = serde_json::Map::new();
        obj.insert("path".to_owned(), serde_json::Value::String(e.path.clone()));
        obj.insert(
            "size".to_owned(),
            serde_json::Value::Number(serde_json::Number::from(e.data.len() as u64)),
        );
        obj.insert(
            "mode".to_owned(),
            serde_json::Value::String(format!("{:04o}", e.mode)),
        );
        if include_sha256 {
            obj.insert("sha256".to_owned(), serde_json::Value::String(h));
        }
        files.push(serde_json::Value::Object(obj));
    }
    merkle_lines.sort();
    let root_sha256 = sha256_hex(merkle_lines.join("\n").as_bytes());
    let manifest = serde_json::json!({
        "generator": "Export2",
        "sbom_format": "CycloneDX-1.5-lite",
        "package_name": doc.package_name,
        "package_version": doc.package_version,
        "root_sha256": root_sha256,
        "file_count": files.len(),
        "files": files,
    });
    let bytes = serde_json::to_vec_pretty(&manifest).unwrap_or_default();
    doc.entries.push(ArchiveEntry {
        path: "export2-manifest.json".to_owned(),
        data: bytes,
        mode: 0o644,
        mtime: 0,
        is_dir: false,
        is_symlink: false,
        link_target: None,
    });
}

// ---------------------------------------------------------------------------
// Inspection summary & Merkle root SHA-256
// ---------------------------------------------------------------------------

pub(crate) fn build_archive_info(format: Format, doc: &ArchiveDoc) -> ArchiveInfo {
    let mut entry_count = 0usize;
    let mut dir_count = 0usize;
    let mut uncompressed_bytes = 0u64;
    let mut unsafe_paths = Vec::new();
    let mut junk_files = Vec::new();
    let mut seen_hashes = BTreeSet::new();
    let mut duplicate_count = 0usize;
    let mut executable_count = 0usize;
    let mut merkle_lines: Vec<String> = Vec::new();
    let mut previews = Vec::new();

    for e in &doc.entries {
        if is_unsafe_archive_path(&e.path) || e.is_symlink {
            unsafe_paths.push(e.path.clone());
        }
        if is_os_junk_path(&e.path) {
            junk_files.push(e.path.clone());
        }
        if e.is_dir {
            dir_count += 1;
        } else {
            entry_count += 1;
            if (e.mode & 0o111) != 0 {
                executable_count += 1;
            }
            uncompressed_bytes = uncompressed_bytes.saturating_add(e.data.len() as u64);
            let h = sha256_hex(&e.data);
            if !e.data.is_empty() && !seen_hashes.insert(h.clone()) {
                duplicate_count += 1;
            }
            let norm = sanitize_archive_path(&e.path);
            merkle_lines.push(format!("{norm}:{}:{h}", e.data.len()));

            if previews.len() < 64 {
                previews.push(ArchiveEntryPreview {
                    path: e.path.clone(),
                    size: e.data.len() as u64,
                    sha256: h.chars().take(16).collect(),
                    mode: format!("{:04o}", e.mode),
                    is_dir: false,
                    ext: path_extension(&e.path).unwrap_or("file").to_owned(),
                });
            }
        }
    }

    merkle_lines.sort();
    let root_sha256 = sha256_hex(merkle_lines.join("\n").as_bytes());
    let compression_ratio = if uncompressed_bytes > 0 {
        ((doc.compressed_bytes as f64 / uncompressed_bytes as f64) * 1000.0).round() / 1000.0
    } else {
        1.0
    };
    let expansion_ratio = if doc.compressed_bytes > 0 {
        ((uncompressed_bytes as f64 / doc.compressed_bytes as f64) * 100.0).round() / 100.0
    } else {
        1.0
    };

    ArchiveInfo {
        container_format: format.extension().to_owned(),
        entry_count,
        dir_count,
        uncompressed_bytes,
        compressed_bytes: doc.compressed_bytes,
        compression_ratio,
        expansion_ratio,
        executable_count,
        duplicate_count,
        unsafe_paths,
        junk_files,
        package_name: doc.package_name.clone(),
        package_version: doc.package_version.clone(),
        package_meta: doc.package_meta.clone(),
        root_sha256,
        entries: previews,
    }
}

// ---------------------------------------------------------------------------
// Encoding & Structured / Visual Exports
// ---------------------------------------------------------------------------

fn encode_archive(
    doc: &ArchiveDoc,
    source_format: Format,
    target: Format,
    level: u8,
    deterministic: bool,
) -> Result<Vec<u8>> {
    let info = build_archive_info(source_format, doc);
    match target {
        Format::Zip => Ok(encode_zip(&doc.entries, level, deterministic)),
        Format::Tar => Ok(encode_tar(&doc.entries, deterministic)),
        Format::TarGz => {
            let tar = encode_tar(&doc.entries, deterministic);
            gzip_compress(&tar, None, 0, level)
        }
        Format::Gzip => encode_gzip(doc, level, deterministic),
        Format::Cpio => Ok(encode_cpio(&doc.entries, deterministic)),
        Format::Ar => Ok(encode_ar(&doc.entries, deterministic)),
        Format::Deb => encode_deb(doc, level, deterministic),
        Format::Whl => Ok(encode_whl(doc, level, deterministic)),
        Format::Jar => Ok(encode_jar(doc, level, deterministic)),
        Format::JsonData => Ok(encode_json_manifest(doc, &info).into_bytes()),
        Format::Csv => Ok(encode_csv_inventory(doc).into_bytes()),
        Format::Markdown => Ok(encode_markdown_report(doc, &info).into_bytes()),
        Format::Html => Ok(encode_html_report(doc, &info).into_bytes()),
        Format::Svg => Ok(render_archive_svg(doc, &info).into_bytes()),
        Format::Png => rasterize_svg(&render_archive_svg(doc, &info)),
        other => Err(Error::codec(
            other.extension(),
            format!("unsupported archive export target: {other}"),
        )),
    }
}

fn encode_json_manifest(doc: &ArchiveDoc, info: &ArchiveInfo) -> String {
    let files: Vec<serde_json::Value> = doc
        .entries
        .iter()
        .map(|e| {
            serde_json::json!({
                "path": e.path,
                "size": e.data.len(),
                "mode": format!("{:04o}", e.mode),
                "mtime": e.mtime,
                "is_dir": e.is_dir,
                "is_symlink": e.is_symlink,
                "sha256": if e.is_dir { String::new() } else { sha256_hex(&e.data) },
            })
        })
        .collect();
    let payload = serde_json::json!({
        "container_format": info.container_format,
        "entry_count": info.entry_count,
        "dir_count": info.dir_count,
        "uncompressed_bytes": info.uncompressed_bytes,
        "compressed_bytes": info.compressed_bytes,
        "compression_ratio": info.compression_ratio,
        "duplicate_count": info.duplicate_count,
        "unsafe_paths": info.unsafe_paths,
        "junk_files": info.junk_files,
        "package_name": info.package_name,
        "package_version": info.package_version,
        "package_meta": info.package_meta,
        "root_sha256": info.root_sha256,
        "entries": files,
    });
    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_owned())
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

fn encode_csv_inventory(doc: &ArchiveDoc) -> String {
    let mut out = String::from("path,size,mode,mtime,type,ext,sha256\n");
    for e in &doc.entries {
        let kind = if e.is_dir {
            "dir"
        } else if e.is_symlink {
            "symlink"
        } else {
            "file"
        };
        let ext = path_extension(&e.path).unwrap_or("");
        let h = if e.is_dir {
            String::new()
        } else {
            sha256_hex(&e.data)
        };
        let _ = writeln!(
            out,
            "{},{},{:04o},{},{},{},{}",
            csv_escape(&e.path),
            e.data.len(),
            e.mode,
            e.mtime,
            kind,
            ext,
            h
        );
    }
    out
}

fn encode_markdown_report(doc: &ArchiveDoc, info: &ArchiveInfo) -> String {
    let mut md = String::new();
    let title = match (&info.package_name, &info.package_version) {
        (Some(n), Some(v)) => format!("{n} {v} ({})", info.container_format.to_uppercase()),
        (Some(n), None) => format!("{n} ({})", info.container_format.to_uppercase()),
        _ => format!("Archive Inventory ({})", info.container_format.to_uppercase()),
    };
    let _ = writeln!(md, "# {title}\n");
    let _ = writeln!(md, "- **Files:** {}", info.entry_count);
    let _ = writeln!(md, "- **Directories:** {}", info.dir_count);
    let _ = writeln!(
        md,
        "- **Uncompressed Size:** {} ({} bytes)",
        human_bytes(info.uncompressed_bytes),
        info.uncompressed_bytes
    );
    let _ = writeln!(md, "- **Duplicates:** {}", info.duplicate_count);
    let _ = writeln!(md, "- **Unsafe Paths:** {}", info.unsafe_paths.len());
    let _ = writeln!(md, "- **OS Junk Files:** {}", info.junk_files.len());
    let _ = writeln!(md, "- **Root SHA-256:** `{}`\n", info.root_sha256);

    if !info.package_meta.is_empty() {
        md.push_str("## Package Metadata\n\n| Key | Value |\n| --- | --- |\n");
        for (k, v) in &info.package_meta {
            let _ = writeln!(md, "| {} | {} |", k.replace('|', "\\|"), v.replace('|', "\\|"));
        }
        md.push('\n');
    }

    md.push_str("## Entries\n\n| Path | Size | Mode | SHA-256 |\n| --- | ---: | :---: | --- |\n");
    for e in &doc.entries {
        if e.is_dir {
            continue;
        }
        let h: String = sha256_hex(&e.data).chars().take(16).collect();
        let _ = writeln!(
            md,
            "| `{}` | {} | `{:04o}` | `{h}` |",
            e.path.replace('|', "\\|"),
            human_bytes(e.data.len() as u64),
            e.mode
        );
    }
    md
}

fn encode_html_report(doc: &ArchiveDoc, info: &ArchiveInfo) -> String {
    let svg = render_archive_svg(doc, info);
    let mut rows = String::new();
    for e in doc.entries.iter().take(200) {
        if e.is_dir {
            continue;
        }
        let h: String = sha256_hex(&e.data).chars().take(16).collect();
        let _ = writeln!(
            rows,
            "<tr><td><code>{}</code></td><td style=\"text-align:right\">{}</td><td>{:04o}</td><td><code>{h}</code></td></tr>",
            xml_escape(&e.path),
            human_bytes(e.data.len() as u64),
            e.mode
        );
    }
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Archive Report ({})</title>\
<style>body{{margin:0;padding:24px;background:#0b1120;color:#e2e8f0;font-family:ui-sans-serif,system-ui,sans-serif;}}\
.wrap{{max-width:980px;margin:0 auto;}}table{{width:100%;border-collapse:collapse;margin-top:20px;font-size:13px;}}\
th,td{{padding:8px 10px;border-bottom:1px solid #1e293b;text-align:left;}}th{{color:#94a3b8;font-weight:600;}}\
code{{color:#38bdf8;}}</style></head><body><div class=\"wrap\">{svg}<table><thead><tr><th>Path</th>\
<th style=\"text-align:right\">Size</th><th>Mode</th><th>SHA-256</th></tr></thead><tbody>{rows}</tbody></table></div></body></html>",
        xml_escape(&info.container_format.to_uppercase())
    )
}

// ---------------------------------------------------------------------------
// Visual Treemap & Breakdown SVG + PNG renderer
// ---------------------------------------------------------------------------

fn category_color(ext: &str) -> &'static str {
    match ext {
        "rs" | "ts" | "tsx" | "js" | "py" | "java" | "class" | "go" | "c" | "h" | "sh" => "#38bdf8",
        "json" | "yaml" | "yml" | "toml" | "xml" | "csv" | "sql" | "ini" | "env" => "#a78bfa",
        "md" | "txt" | "html" | "css" | "pdf" | "rst" => "#34d399",
        "png" | "jpg" | "jpeg" | "svg" | "webp" | "gif" | "ico" | "wav" | "mp3" => "#f472b6",
        "so" | "dylib" | "dll" | "wasm" | "o" | "a" | "bin" | "exe" => "#fbbf24",
        _ => "#64748b",
    }
}

#[allow(clippy::too_many_lines)]
pub(crate) fn render_archive_svg(doc: &ArchiveDoc, info: &ArchiveInfo) -> String {
    let w = 960.0f64;
    let h = 560.0f64;
    let mut svg = String::with_capacity(8192);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w:.0} {h:.0}\" width=\"{w:.0}\" height=\"{h:.0}\">"
    );
    svg.push_str("<rect width=\"960\" height=\"560\" rx=\"14\" fill=\"#0b1120\"/>");
    svg.push_str("<rect x=\"1\" y=\"1\" width=\"958\" height=\"558\" rx=\"13\" fill=\"none\" stroke=\"#1e293b\" stroke-width=\"1.5\"/>");

    // Header
    let badge = info.container_format.to_uppercase();
    let title = match (&info.package_name, &info.package_version) {
        (Some(n), Some(v)) => format!("{n} v{v}"),
        (Some(n), None) => n.clone(),
        _ => format!("{badge} Archive"),
    };
    let _ = writeln!(
        svg,
        "<rect x=\"24\" y=\"20\" width=\"82\" height=\"26\" rx=\"6\" fill=\"#0ea5e9\" fill-opacity=\"0.18\" stroke=\"#38bdf8\" stroke-width=\"1\"/>\
<text x=\"65\" y=\"37\" text-anchor=\"middle\" font-family=\"ui-monospace,monospace\" font-size=\"12\" font-weight=\"700\" fill=\"#38bdf8\">{}</text>",
        xml_escape(&badge)
    );
    let _ = writeln!(
        svg,
        "<text x=\"118\" y=\"39\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"18\" font-weight=\"700\" fill=\"#f8fafc\">{}</text>",
        xml_escape(&truncate_str(&title, 36))
    );

    let subtitle = format!(
        "{} files | {} raw | {} packed | {:.0}% ratio",
        info.entry_count,
        human_bytes(info.uncompressed_bytes),
        human_bytes(info.compressed_bytes),
        info.compression_ratio * 100.0
    );
    let _ = writeln!(
        svg,
        "<text x=\"24\" y=\"64\" font-family=\"ui-monospace,monospace\" font-size=\"11.5\" fill=\"#94a3b8\">{}</text>",
        xml_escape(&subtitle)
    );

    // Security / hygiene status badge
    let (badge_bg, badge_text, badge_label) = if !info.unsafe_paths.is_empty() {
        ("#ef4444", "#fca5a5", format!("{} UNSAFE PATHS", info.unsafe_paths.len()))
    } else if !info.junk_files.is_empty() {
        ("#f59e0b", "#fcd34d", format!("{} OS JUNK", info.junk_files.len()))
    } else {
        ("#10b981", "#6ee7b7", "PATH-SAFE".to_owned())
    };
    let _ = writeln!(
        svg,
        "<rect x=\"792\" y=\"20\" width=\"144\" height=\"26\" rx=\"6\" fill=\"{badge_bg}\" fill-opacity=\"0.16\" stroke=\"{badge_bg}\" stroke-width=\"1\"/>\
<text x=\"864\" y=\"37\" text-anchor=\"middle\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"700\" fill=\"{badge_text}\">{}</text>",
        xml_escape(&badge_label)
    );

    // Left panel: proportional size treemap (`id="archive-treemap"`)
    svg.push_str("<g id=\"archive-treemap\">");
    svg.push_str("<rect x=\"24\" y=\"82\" width=\"540\" height=\"424\" rx=\"10\" fill=\"#0f172a\" stroke=\"#1e293b\" stroke-width=\"1\"/>");
    svg.push_str("<text x=\"38\" y=\"104\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"11\" font-weight=\"600\" fill=\"#94a3b8\">SIZE TREEMAP</text>");

    let mut files: Vec<&ArchiveEntry> = doc.entries.iter().filter(|e| !e.is_dir).collect();
    files.sort_by(|a, b| b.data.len().cmp(&a.data.len()).then_with(|| a.path.cmp(&b.path)));
    let top_files: Vec<&ArchiveEntry> = files.iter().copied().take(16).collect();
    let total_weight: f64 = top_files
        .iter()
        .map(|e| (e.data.len() as f64).max(16.0))
        .sum::<f64>()
        .max(1.0);

    // Simple deterministic recursive slice-and-dice treemap inside (36, 116, 516, 378)
    let mut rx = 36.0f64;
    let mut ry = 116.0f64;
    let mut rw = 516.0f64;
    let mut rh = 378.0f64;
    let mut rem_weight = total_weight;

    for (idx, file) in top_files.iter().enumerate() {
        let weight = (file.data.len() as f64).max(16.0);
        let frac = (weight / rem_weight).clamp(0.05, 1.0);
        rem_weight = (rem_weight - weight).max(1.0);

        let (bx, by, bw, bh) = if idx == top_files.len() - 1 {
            (rx, ry, rw, rh)
        } else if rw >= rh {
            let cut = (rw * frac).clamp(24.0, (rw - 12.0).max(24.0));
            let rect = (rx, ry, cut, rh);
            rx += cut + 3.0;
            rw = (rw - cut - 3.0).max(12.0);
            rect
        } else {
            let cut = (rh * frac).clamp(20.0, (rh - 12.0).max(20.0));
            let rect = (rx, ry, rw, cut);
            ry += cut + 3.0;
            rh = (rh - cut - 3.0).max(12.0);
            rect
        };

        let ext = path_extension(&file.path).unwrap_or("bin");
        let col = category_color(ext);
        let _ = writeln!(
            svg,
            "<rect x=\"{bx:.1}\" y=\"{by:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"5\" fill=\"{col}\" fill-opacity=\"0.22\" stroke=\"{col}\" stroke-width=\"1.2\"/>",
            bw.max(4.0),
            bh.max(4.0)
        );
        if bw >= 72.0 && bh >= 28.0 {
            let base = file.path.rsplit('/').next().unwrap_or(&file.path);
            let max_chars = ((bw - 12.0) / 6.8).floor().max(4.0) as usize;
            let _ = writeln!(
                svg,
                "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" font-weight=\"600\" fill=\"#f8fafc\">{}</text>",
                bx + 7.0,
                by + 16.0,
                xml_escape(&truncate_str(base, max_chars))
            );
            if bh >= 42.0 {
                let _ = writeln!(
                    svg,
                    "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"9.5\" fill=\"#cbd5e1\">{}</text>",
                    bx + 7.0,
                    by + 31.0,
                    human_bytes(file.data.len() as u64)
                );
            }
        }
    }
    svg.push_str("</g>");

    // Right panel: Extension breakdown + entry list (`id="archive-tree"`)
    svg.push_str("<g id=\"archive-tree\">");
    svg.push_str("<rect x=\"580\" y=\"82\" width=\"356\" height=\"424\" rx=\"10\" fill=\"#0f172a\" stroke=\"#1e293b\" stroke-width=\"1\"/>");
    svg.push_str("<text x=\"596\" y=\"104\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"11\" font-weight=\"600\" fill=\"#94a3b8\">BY EXTENSION</text>");

    let mut by_ext: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    for f in &files {
        let ext = path_extension(&f.path).unwrap_or("other").to_owned();
        let entry = by_ext.entry(ext).or_insert((0, 0));
        entry.0 += 1;
        entry.1 = entry.1.saturating_add(f.data.len() as u64);
    }
    let mut ext_rows: Vec<(String, usize, u64)> = by_ext
        .into_iter()
        .map(|(k, (c, b))| (k, c, b))
        .collect();
    ext_rows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));

    let max_ext_bytes = ext_rows.first().map_or(1, |r| r.2.max(1));
    for (idx, (ext, cnt, bytes)) in ext_rows.iter().take(5).enumerate() {
        let y = 118.0 + (idx as f64) * 24.0;
        let bar_w = ((*bytes as f64 / max_ext_bytes as f64) * 165.0).max(4.0);
        let col = category_color(ext);
        let _ = writeln!(
            svg,
            "<text x=\"596\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#e2e8f0\">.{}</text>\
<rect x=\"668\" y=\"{:.1}\" width=\"{bar_w:.1}\" height=\"10\" rx=\"3\" fill=\"{col}\" fill-opacity=\"0.78\"/>\
<text x=\"922\" y=\"{:.1}\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10\" fill=\"#94a3b8\">{cnt}x {}</text>",
            y + 9.0,
            xml_escape(&truncate_str(ext, 8)),
            y,
            y + 9.0,
            human_bytes(*bytes)
        );
    }

    svg.push_str("<line x1=\"596\" y1=\"248\" x2=\"920\" y2=\"248\" stroke=\"#1e293b\" stroke-width=\"1\"/>");
    svg.push_str("<text x=\"596\" y=\"268\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"11\" font-weight=\"600\" fill=\"#94a3b8\">ENTRIES &amp; SHA-256</text>");

    for (idx, prev) in info.entries.iter().take(10).enumerate() {
        let y = 290.0 + (idx as f64) * 21.0;
        let _ = writeln!(
            svg,
            "<text x=\"596\" y=\"{y:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"10\" fill=\"#e2e8f0\">{}</text>\
<text x=\"922\" y=\"{y:.1}\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"9.5\" fill=\"#64748b\">{} {}</text>",
            xml_escape(&truncate_str(&prev.path, 30)),
            human_bytes(prev.size),
            &prev.sha256[..prev.sha256.len().min(8)]
        );
    }
    svg.push_str("</g>");

    // Footer security strip & Merkle root SHA-256
    svg.push_str("<g id=\"archive-security-bar\">");
    let _ = writeln!(
        svg,
        "<text x=\"24\" y=\"536\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#64748b\">ROOT SHA-256: {}</text>",
        info.root_sha256
    );
    let _ = writeln!(
        svg,
        "<text x=\"936\" y=\"536\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">EXPAND {:.2}x | EXEC {} | DUP {}</text>",
        info.expansion_ratio,
        info.executable_count,
        info.duplicate_count
    );
    svg.push_str("</g>");

    svg.push_str("</svg>\n");
    svg
}

fn rasterize_svg(svg_str: &str) -> Result<Vec<u8>> {
    let (png, _) = crate::engines::svg::process(svg_str.as_bytes(), Format::Png, &[], None)?;
    Ok(png)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn path_extension(path: &str) -> Option<&str> {
    let base = path.trim_end_matches('/').rsplit('/').next()?;
    let (_, ext) = base.rsplit_once('.')?;
    if ext.is_empty() || ext.len() > 12 {
        None
    } else {
        Some(ext)
    }
}

fn human_bytes(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KiB", n as f64 / 1024.0)
    } else {
        format!("{:.2} MiB", n as f64 / (1024.0 * 1024.0))
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_owned()
    } else if max_chars <= 3 {
        chars[..max_chars].iter().collect()
    } else {
        let mut out: String = chars[..max_chars - 2].iter().collect();
        out.push_str("..");
        out
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn sanitize_pkg_token(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    if clean.is_empty() {
        "export2-pkg".to_owned()
    } else {
        clean.to_ascii_lowercase()
    }
}

fn sanitize_pkg_version(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '~'))
        .collect();
    if clean.is_empty() {
        "1.0.0".to_owned()
    } else {
        clean
    }
}

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let hex = sha256_hex(data);
    let mut out = [0u8; 32];
    for (i, chunk) in hex.as_bytes().chunks_exact(2).take(32).enumerate() {
        let hi = (chunk[0] as char).to_digit(16).unwrap_or(0) as u8;
        let lo = (chunk[1] as char).to_digit(16).unwrap_or(0) as u8;
        out[i] = (hi << 4) | lo;
    }
    out
}
