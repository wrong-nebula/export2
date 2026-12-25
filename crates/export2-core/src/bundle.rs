//! Pure-Rust zero-dependency ZIP archive bundler and SHA-256 build receipt generator.
//!
//! Packages multi-output fan-out and batch exports into a single `.zip` archive containing
//! every generated artifact plus an `export2-receipt.json` manifest with SHA-256 digests.

use serde::{Deserialize, Serialize};

/// A single file entry to pack into a ZIP bundle.
#[derive(Debug, Clone)]
pub struct BundleEntry {
    /// Relative path inside the `.zip` archive (forward slashes, e.g. `"icons/logo@2x.png"`).
    pub path: String,
    /// Raw output file bytes.
    pub bytes: Vec<u8>,
    /// Original input byte size (for savings telemetry in the receipt).
    pub input_bytes: usize,
    /// Output format label (e.g. `"png"`, `"glb"`).
    pub format: String,
}

/// Per-file build receipt entry recorded inside `export2-receipt.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReceiptFile {
    /// Relative path inside the bundle.
    pub path: String,
    /// Format string.
    pub format: String,
    /// Input byte count.
    pub input_bytes: usize,
    /// Output byte count.
    pub output_bytes: usize,
    /// Lowercase hex SHA-256 digest of `bytes`.
    pub sha256: String,
}

/// Build receipt embedded as `export2-receipt.json` inside every Export² ZIP bundle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleReceipt {
    /// Generator signature.
    pub generator: String,
    /// Total files bundled (excluding the receipt itself).
    pub file_count: usize,
    /// Combined input bytes.
    pub total_input_bytes: usize,
    /// Combined output bytes.
    pub total_output_bytes: usize,
    /// Per-file SHA-256 and size records.
    pub files: Vec<ReceiptFile>,
}

/// Bundles `entries` plus an embedded `export2-receipt.json` into a valid `.zip` archive.
#[must_use]
pub fn create_zip_bundle(entries: &[BundleEntry]) -> (Vec<u8>, BundleReceipt) {
    let mut receipt_files = Vec::with_capacity(entries.len());
    let mut total_in = 0usize;
    let mut total_out = 0usize;
    let mut used_paths = std::collections::BTreeSet::new();
    // Reserve the manifest path so user-supplied filenames can never clobber it.
    used_paths.insert("export2-receipt.json".to_owned());

    let mut unique_paths = Vec::with_capacity(entries.len());
    for e in entries {
        let base = sanitize_zip_path(&e.path);
        let final_path = deduplicate_zip_path(&base, &mut used_paths);
        total_in += e.input_bytes;
        total_out += e.bytes.len();
        receipt_files.push(ReceiptFile {
            path: final_path.clone(),
            format: e.format.clone(),
            input_bytes: e.input_bytes,
            output_bytes: e.bytes.len(),
            sha256: sha256_hex(&e.bytes),
        });
        unique_paths.push(final_path);
    }

    let receipt = BundleReceipt {
        generator: "Export²".to_owned(),
        file_count: entries.len(),
        total_input_bytes: total_in,
        total_output_bytes: total_out,
        files: receipt_files,
    };

    let receipt_bytes = serde_json::to_vec_pretty(&receipt).unwrap_or_default();

    let mut all_files: Vec<(String, &[u8])> = Vec::with_capacity(entries.len() + 1);
    for (path, e) in unique_paths.into_iter().zip(entries.iter()) {
        all_files.push((path, e.bytes.as_slice()));
    }
    all_files.push(("export2-receipt.json".to_owned(), receipt_bytes.as_slice()));

    let zip = encode_stored_zip(&all_files);
    (zip, receipt)
}

/// Computes a lowercase hex SHA-256 digest in pure Rust with zero dependencies.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    use std::fmt::Write as _;
    let digest = sha256(data);
    let mut hex = String::with_capacity(64);
    for b in digest {
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

fn sanitize_zip_path(raw: &str) -> String {
    let normalized = raw.replace('\\', "/");
    // Strip Windows drive prefix (e.g. `C:/...`) before segment sanitization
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
        // Reject empty, dot, parent-traversal, and dot-only segments (`..`, `....`, etc.)
        if trimmed.is_empty() || trimmed.chars().all(|c| c == '.') {
            continue;
        }
        parts.push(trimmed.to_owned());
    }
    if parts.is_empty() {
        "asset.bin".to_owned()
    } else {
        parts.join("/")
    }
}

fn deduplicate_zip_path(base: &str, used: &mut std::collections::BTreeSet<String>) -> String {
    if used.insert(base.to_owned()) {
        return base.to_owned();
    }
    let (prefix, ext) = match base.rsplit_once('.') {
        Some((p, e)) if !e.contains('/') && !p.is_empty() => (p, Some(e)),
        _ => (base, None),
    };
    for n in 2usize.. {
        let candidate = match ext {
            Some(e) => format!("{prefix}_{n}.{e}"),
            None => format!("{prefix}_{n}"),
        };
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
    unreachable!("unbounded counter always finds a unique path")
}

pub(crate) fn encode_stored_zip(files: &[(String, &[u8])]) -> Vec<u8> {
    encode_stored_zip_aligned(files, 1)
}

/// Encodes a standard DEFLATE-compressed ZIP archive (method 8, falling back to Store when smaller).
pub(crate) fn encode_deflated_zip(files: &[(String, &[u8])]) -> Vec<u8> {
    use std::io::Write as _;

    let mut out = Vec::new();
    let mut central = Vec::new();

    for (name, data) in files {
        let name_bytes = name.as_bytes();
        let crc = crc32_ieee(data);
        let raw_size = data.len() as u32;

        let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        let deflated = if encoder.write_all(data).is_ok() {
            encoder.finish().ok()
        } else {
            None
        };
        let (method, payload): (u16, &[u8]) = match &deflated {
            Some(buf) if buf.len() < data.len() => (8, buf.as_slice()),
            _ => (0, *data),
        };
        let comp_size = payload.len() as u32;
        let local_offset = out.len() as u32;

        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0x0800u16.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0x5421u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&comp_size.to_le_bytes());
        out.extend_from_slice(&raw_size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(payload);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0x0800u16.to_le_bytes());
        central.extend_from_slice(&method.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0x5421u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&comp_size.to_le_bytes());
        central.extend_from_slice(&raw_size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    let count = files.len() as u16;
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

/// Encodes an uncompressed ZIP archive where every file payload starts at a multiple of `align` bytes
/// (e.g. `align = 64` for Apple `.usdz` specification compliance).
pub(crate) fn encode_stored_zip_aligned(files: &[(String, &[u8])], align: usize) -> Vec<u8> {
    let align = align.max(1);
    let mut out = Vec::new();
    let mut central = Vec::new();

    for (name, data) in files {
        let name_bytes = name.as_bytes();
        let crc = crc32_ieee(data);
        let size = data.len() as u32;
        let local_offset = out.len() as u32;

        // Calculate optional extra padding field to align file data offset to `align` bytes.
        let header_end = out.len() + 30 + name_bytes.len();
        let extra_len = if align > 1 {
            let rem = header_end % align;
            if rem == 0 {
                0
            } else {
                let mut pad = align - rem;
                // ZIP extra field header needs at least 4 bytes (header ID + data size)
                if pad < 4 {
                    pad += align;
                }
                pad
            }
        } else {
            0
        };

        // Local File Header (30 bytes + filename + optional extra field)
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 filename flag
        out.extend_from_slice(&0u16.to_le_bytes()); // method = Store
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0x5421u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&(extra_len as u16).to_le_bytes());
        out.extend_from_slice(name_bytes);
        if extra_len >= 4 {
            out.extend_from_slice(&0x1986u16.to_le_bytes()); // USDZ alignment extra ID
            out.extend_from_slice(&((extra_len - 4) as u16).to_le_bytes());
            out.resize(out.len() + (extra_len - 4), 0);
        }
        out.extend_from_slice(data);

        // Central Directory File Header (46 bytes + filename)
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
        central.extend_from_slice(&0u16.to_le_bytes()); // method = Store
        central.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central.extend_from_slice(&0x5421u16.to_le_bytes()); // mod date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0u16.to_le_bytes()); // disk number
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    let count = files.len() as u16;
    out.extend_from_slice(&central);

    // End of Central Directory Record (22 bytes)
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // disk num
    out.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len
    out
}

/// Reads stored (method 0) file entries from a ZIP archive (used for `.lottie` and `.usdz`).
pub(crate) fn read_stored_zip(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    read_zip_entries(bytes)
}

const MAX_ZIP_ENTRIES: usize = 2_048;
const MAX_ZIP_ENTRY_BYTES: usize = 32 * 1024 * 1024;
const MAX_ZIP_TOTAL_BYTES: usize = 64 * 1024 * 1024;

/// Reads stored (method 0) and DEFLATE-compressed (method 8) file entries from a ZIP archive.
///
/// Parses the Central Directory first so archives written with streaming bit-3 data descriptors
/// (standard for `.docx`, `.pptx`, `.epub`, and macOS `zip`) decode reliably with bounded memory.
#[allow(clippy::too_many_lines)]
pub(crate) fn read_zip_entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    use std::io::Read as _;

    let inflate = |raw: &[u8], limit: usize| -> Option<Vec<u8>> {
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
    };

    // 1. Locate End of Central Directory (EOCD: 0x06054b50) scanning backwards in the last 66 KiB
    let min_eocd = bytes.len().saturating_sub(65_557);
    if bytes.len() >= 22 {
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
                    let mut entries = Vec::new();
                    let mut total_uncomp = 0usize;
                    let mut pos = cd_off;
                    for _ in 0..cd_count.min(MAX_ZIP_ENTRIES) {
                        if pos.saturating_add(46) > cd_off + cd_size
                            || bytes[pos..pos + 4] != [0x50, 0x4b, 0x01, 0x02]
                        {
                            break;
                        }
                        let method = u16::from_le_bytes([bytes[pos + 10], bytes[pos + 11]]);
                        let comp_size = u32::from_le_bytes([
                            bytes[pos + 20],
                            bytes[pos + 21],
                            bytes[pos + 22],
                            bytes[pos + 23],
                        ]) as usize;
                        let name_len = usize::from(u16::from_le_bytes([bytes[pos + 28], bytes[pos + 29]]));
                        let extra_len = usize::from(u16::from_le_bytes([bytes[pos + 30], bytes[pos + 31]]));
                        let comment_len = usize::from(u16::from_le_bytes([bytes[pos + 32], bytes[pos + 33]]));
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
                        if local_off.saturating_add(30) > bytes.len()
                            || bytes[local_off..local_off + 4] != [0x50, 0x4b, 0x03, 0x04]
                        {
                            continue;
                        }
                        let l_name_len =
                            usize::from(u16::from_le_bytes([bytes[local_off + 26], bytes[local_off + 27]]));
                        let l_extra_len =
                            usize::from(u16::from_le_bytes([bytes[local_off + 28], bytes[local_off + 29]]));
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
                        let remaining = MAX_ZIP_TOTAL_BYTES.saturating_sub(total_uncomp);
                        let cap = remaining.min(MAX_ZIP_ENTRY_BYTES);
                        let payload = match method {
                            0 if comp_size <= cap => Some(bytes[data_start..data_end].to_vec()),
                            8 => inflate(&bytes[data_start..data_end], cap),
                            _ => None,
                        };
                        if let Some(data) = payload {
                            total_uncomp = total_uncomp.saturating_add(data.len());
                            entries.push((name, data));
                        }
                    }
                    if !entries.is_empty() {
                        return entries;
                    }
                }
            }
            if eocd == min_eocd {
                break;
            }
            eocd -= 1;
        }
    }

    // 2. Fallback: sequential Local File Header scan
    let mut entries = Vec::new();
    let mut total_uncomp = 0usize;
    let mut pos = 0usize;
    while bytes.len().saturating_sub(pos) >= 30 && entries.len() < MAX_ZIP_ENTRIES {
        let sig = u32::from_le_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]);
        if sig != 0x0403_4b50 {
            break;
        }
        let method = u16::from_le_bytes([bytes[pos + 8], bytes[pos + 9]]);
        let comp_size = u32::from_le_bytes([
            bytes[pos + 18],
            bytes[pos + 19],
            bytes[pos + 20],
            bytes[pos + 21],
        ]) as usize;
        let name_len = usize::from(u16::from_le_bytes([bytes[pos + 26], bytes[pos + 27]]));
        let extra_len = usize::from(u16::from_le_bytes([bytes[pos + 28], bytes[pos + 29]]));
        let name_start = pos + 30;
        let Some(data_start) = name_start.checked_add(name_len).and_then(|n| n.checked_add(extra_len)) else {
            break;
        };
        let Some(data_end) = data_start.checked_add(comp_size) else {
            break;
        };
        if data_end > bytes.len() {
            break;
        }
        let name = String::from_utf8_lossy(&bytes[name_start..name_start + name_len]).into_owned();
        let cap = MAX_ZIP_TOTAL_BYTES
            .saturating_sub(total_uncomp)
            .min(MAX_ZIP_ENTRY_BYTES);
        let payload = match method {
            0 if comp_size <= cap => Some(bytes[data_start..data_end].to_vec()),
            8 => inflate(&bytes[data_start..data_end], cap),
            _ => None,
        };
        if let Some(data) = payload {
            total_uncomp = total_uncomp.saturating_add(data.len());
            entries.push((name, data));
        }
        pos = data_end;
    }
    entries
}

/// Encodes a DEFLATE-compressed ZIP archive. When `store_first` is `true`, entry 0 is stored
/// uncompressed (required for EPUB 3.0 `mimetype` entry).
pub(crate) fn encode_zip_deflated(files: &[(String, &[u8])], store_first: bool) -> Vec<u8> {
    use std::io::Write as _;

    let mut out = Vec::new();
    let mut central = Vec::new();

    for (idx, (name, data)) in files.iter().enumerate() {
        let name_bytes = name.as_bytes();
        let crc = crc32_ieee(data);
        let uncomp_size = data.len() as u32;
        let local_offset = out.len() as u32;

        let should_store = (store_first && idx == 0) || data.len() < 32;
        let (method, compressed_buf): (u16, Option<Vec<u8>>) = if should_store {
            (0, None)
        } else {
            let mut enc =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            if enc.write_all(data).is_ok()
                && let Ok(def) = enc.finish()
                && def.len() < data.len()
            {
                (8, Some(def))
            } else {
                (0, None)
            }
        };
        let payload: &[u8] = compressed_buf.as_deref().unwrap_or(data);
        let comp_size = payload.len() as u32;

        // Local File Header
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0x0800u16.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0x5421u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&comp_size.to_le_bytes());
        out.extend_from_slice(&uncomp_size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(payload);

        // Central Directory File Header
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0x0800u16.to_le_bytes());
        central.extend_from_slice(&method.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0x5421u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&comp_size.to_le_bytes());
        central.extend_from_slice(&uncomp_size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    let count = files.len() as u16;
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

const fn make_crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
}

const CRC32_TABLE: [u32; 256] = make_crc32_table();

pub(crate) fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc = (crc >> 8) ^ CRC32_TABLE[((crc ^ u32::from(byte)) & 0xFF) as usize];
    }
    !crc
}

#[expect(
    clippy::many_single_char_names,
    reason = "FIPS 180-4 SHA-256 working variables a..h follow the standard notation"
)]
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5, 0x3956_c25b, 0x59f1_11f1, 0x923f_82a4,
        0xab1c_5ed5, 0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3, 0x72be_5d74, 0x80de_b1fe,
        0x9bdc_06a7, 0xc19b_f174, 0xe49b_69c1, 0xefbe_4786, 0x0fc1_9dc6, 0x240c_a1cc, 0x2de9_2c6f,
        0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da, 0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7,
        0xc6e0_0bf3, 0xd5a7_9147, 0x06ca_6351, 0x1429_2967, 0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc,
        0x5338_0d13, 0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85, 0xa2bf_e8a1, 0xa81a_664b,
        0xc24b_8b70, 0xc76c_51a3, 0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070, 0x19a4_c116,
        0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5, 0x391c_0cb3, 0x4ed8_aa4a, 0x5b9c_ca4f, 0x682e_6ff3,
        0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208, 0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7,
        0xc671_78f2,
    ];

    let mut state: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut out = [0u8; 32];
    for (idx, word) in state.iter().enumerate() {
        out[idx * 4..idx * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}
