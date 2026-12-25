//! Wave 11: Pure-Rust Localization, App Configs, Calendar & Contacts engine.
//!
//! Supports 11 formats (`Xcstrings`, `AppleStrings`, `AndroidXml`, `Arb`, `Po`,
//! `Xliff`, `Properties`, `Ini`, `Dotenv`, `Ics`, `Vcf`), 6 structural operations
//! (`LocSortKeys`, `LocFilter`, `LocFillMissing`, `LocNormalizePlaceholders`,
//! `LocRedactSecrets`, `LocDedupeKeys`), multi-locale merging, placeholder &
//! secret auditing, 1-to-N explode, spreadsheet/data bridges, and pure-Rust
//! typographic PNG preview rendering.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageFormat, Rgba as ImgRgba, RgbaImage};
use quick_xml::Reader;
use quick_xml::events::Event;

use crate::bundle::BundleEntry;
use crate::color::Rgba;
use crate::engines::{data, raster};
use crate::error::{Error, Result};
use crate::format::Format;
use crate::inspect::{AssetInspection, CatalogPreviewRow, LocalizationInfo};
use crate::recipe::Operation;

const MAX_CATALOG_ENTRIES: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CatalogKind {
    Localization,
    Config,
    Calendar,
    Contacts,
}

impl CatalogKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Localization => "localization",
            Self::Config => "config",
            Self::Calendar => "calendar",
            Self::Contacts => "contacts",
        }
    }
}

#[derive(Debug, Clone, Default)]
struct CatalogEntry {
    key: String,
    section: Option<String>,
    source: String,
    translations: Vec<(String, String)>,
    comment: Option<String>,
    extra: Vec<(String, String)>,
}

impl CatalogEntry {
    fn translation_for(&self, locale: &str) -> Option<&str> {
        self.translations
            .iter()
            .find(|(loc, _)| loc.eq_ignore_ascii_case(locale))
            .map(|(_, val)| val.as_str())
    }

    fn set_translation(&mut self, locale: &str, value: String) {
        if let Some((_, existing)) = self
            .translations
            .iter_mut()
            .find(|(loc, _)| loc.eq_ignore_ascii_case(locale))
        {
            *existing = value;
        } else {
            self.translations.push((locale.to_owned(), value));
        }
    }

    fn extra_val(&self, name: &str) -> Option<&str> {
        self.extra
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone)]
struct Catalog {
    kind: CatalogKind,
    source_locale: String,
    locales: Vec<String>,
    entries: Vec<CatalogEntry>,
    duplicate_keys: usize,
}

impl Catalog {
    fn new(kind: CatalogKind, source_locale: &str) -> Self {
        Self {
            kind,
            source_locale: source_locale.to_owned(),
            locales: vec![source_locale.to_owned()],
            entries: Vec::new(),
            duplicate_keys: 0,
        }
    }

    fn ensure_locale(&mut self, locale: &str) {
        let trimmed = locale.trim();
        if trimmed.is_empty() {
            return;
        }
        if !self.locales.iter().any(|l| l.eq_ignore_ascii_case(trimmed)) {
            self.locales.push(trimmed.to_owned());
        }
    }

    fn recount_duplicates(&mut self) {
        let mut seen: HashSet<String> = HashSet::new();
        let mut dupes = 0usize;
        for entry in &self.entries {
            let full = entry.section.as_deref().map_or_else(
                || entry.key.clone(),
                |s| format!("{s}::{}", entry.key),
            );
            if !seen.insert(full) {
                dupes += 1;
            }
        }
        self.duplicate_keys = dupes;
    }

    fn to_info(&self) -> LocalizationInfo {
        let target_locales: Vec<&str> = self
            .locales
            .iter()
            .map(String::as_str)
            .filter(|l| !l.eq_ignore_ascii_case(&self.source_locale))
            .collect();

        let mut missing_translations = 0usize;
        let mut placeholder_mismatches = Vec::new();
        let mut secret_keys = Vec::new();
        let mut seen_mismatch = HashSet::new();
        let mut seen_secret = HashSet::new();

        for entry in &self.entries {
            if self.kind == CatalogKind::Localization {
                if target_locales.is_empty() {
                    if !entry.translations.is_empty()
                        && entry.translations.iter().all(|(_, v)| v.trim().is_empty())
                    {
                        missing_translations += 1;
                    }
                } else {
                    for loc in &target_locales {
                        let val = entry.translation_for(loc).unwrap_or("");
                        if val.trim().is_empty() {
                            missing_translations += 1;
                        }
                    }
                }
                let src_ph = extract_placeholders(&entry.source);
                for (_, tr) in &entry.translations {
                    if tr.trim().is_empty() {
                        continue;
                    }
                    let tr_ph = extract_placeholders(tr);
                    if !placeholders_compatible(&src_ph, &tr_ph)
                        && seen_mismatch.insert(entry.key.clone())
                        && placeholder_mismatches.len() < 64
                    {
                        placeholder_mismatches.push(entry.key.clone());
                    }
                }
            }

            if matches!(self.kind, CatalogKind::Config | CatalogKind::Localization)
                && is_unmasked_secret_entry(&entry.key, &entry.source)
                && seen_secret.insert(entry.key.clone())
                && secret_keys.len() < 64
            {
                secret_keys.push(entry.key.clone());
            }
        }

        let primary_target = target_locales.first().copied();
        let preview_entries = self
            .entries
            .iter()
            .take(12)
            .map(|e| {
                let translation = primary_target
                    .and_then(|loc| e.translation_for(loc))
                    .or_else(|| e.translations.first().map(|(_, v)| v.as_str()))
                    .map(|s| truncate_str(s, 72));
                CatalogPreviewRow {
                    key: truncate_str(&e.key, 48),
                    value: truncate_str(&e.source, 72),
                    translation,
                    section: e.section.as_deref().map(|s| truncate_str(s, 32)),
                    note: e.comment.as_deref().map(|s| truncate_str(s, 64)),
                }
            })
            .collect();

        LocalizationInfo {
            kind: self.kind.as_str().to_owned(),
            entry_count: self.entries.len(),
            locales: self.locales.clone(),
            missing_translations,
            placeholder_mismatches,
            duplicate_keys: self.duplicate_keys,
            secret_keys,
            preview_entries,
        }
    }
}

// ============================================================================
// 1. Public Entrypoints (Inspect, Process, Merge, Explode, Preview)
// ============================================================================

/// Inspects any localization, app config, calendar, or contact asset.
pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let catalog = parse_catalog(format, bytes)?;
    let info = catalog.to_info();
    let mut inspection = AssetInspection::new(format, bytes.len());
    inspection.localization = Some(info);
    Ok(inspection)
}

/// Processes a localization, app config, calendar, or contact asset with Wave 11 ops
/// and exports to any localization, config, spreadsheet/data, document, or image target.
pub(crate) fn process(
    source_format: Format,
    bytes: &[u8],
    target: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut catalog = parse_catalog(source_format, bytes)?;
    let mut applied = Vec::new();

    for op in ops {
        match op {
            Operation::LocSortKeys { descending } => {
                catalog.entries.sort_by(|a, b| {
                    let ord = a
                        .section
                        .as_deref()
                        .unwrap_or("")
                        .cmp(b.section.as_deref().unwrap_or(""))
                        .then_with(|| a.key.to_ascii_lowercase().cmp(&b.key.to_ascii_lowercase()))
                        .then_with(|| a.key.cmp(&b.key));
                    if *descending { ord.reverse() } else { ord }
                });
                applied.push(format!(
                    "loc-sort-keys ({})",
                    if *descending { "desc" } else { "asc" }
                ));
            }
            Operation::LocDedupeKeys => {
                let before = catalog.entries.len();
                dedupe_catalog(&mut catalog);
                applied.push(format!(
                    "loc-dedupe-keys ({before} -> {})",
                    catalog.entries.len()
                ));
            }
            Operation::LocFilter {
                locale,
                missing_only,
                prefix,
            } => {
                let before = catalog.entries.len();
                apply_loc_filter(
                    &mut catalog,
                    locale.as_deref(),
                    *missing_only,
                    prefix.as_deref(),
                );
                applied.push(format!(
                    "loc-filter ({before} -> {} entries)",
                    catalog.entries.len()
                ));
            }
            Operation::LocFillMissing { fallback } => {
                let filled = apply_fill_missing(&mut catalog, fallback.as_deref());
                applied.push(format!("loc-fill-missing ({filled} filled)"));
            }
            Operation::LocNormalizePlaceholders { style } => {
                let normalized = apply_normalize_placeholders(&mut catalog, style);
                applied.push(format!("loc-normalize-placeholders ({style}, {normalized} updated)"));
            }
            Operation::LocRedactSecrets => {
                let redacted = apply_redact_secrets(&mut catalog);
                applied.push(format!("loc-redact-secrets ({redacted} redacted)"));
            }
            _ => {}
        }
    }

    catalog.recount_duplicates();
    let out = encode_catalog(&catalog, target, quality)?;
    if target != source_format {
        applied.push(format!("convert {source_format} -> {target}"));
    }
    Ok((out, applied))
}

/// Converts a spreadsheet/tabular dataset (`CSV`, `TSV`, `XLSX`, `JSON`, `YAML`, `TOML`)
/// into a localization, config, calendar, or contact format.
pub(crate) fn process_from_data(
    source_format: Format,
    bytes: &[u8],
    target: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let (csv_bytes, _) = data::process(source_format, bytes, Format::Csv, &[], None)?;
    let csv_text = String::from_utf8_lossy(&csv_bytes);
    let mut catalog = parse_catalog_from_csv(&csv_text, target)?;
    let mut applied = vec![format!("import {source_format} -> catalog")];
    for op in ops {
        match op {
            Operation::LocSortKeys { descending } => {
                catalog.entries.sort_by(|a, b| {
                    let ord = a.key.to_ascii_lowercase().cmp(&b.key.to_ascii_lowercase());
                    if *descending { ord.reverse() } else { ord }
                });
                applied.push("loc-sort-keys".to_owned());
            }
            Operation::LocDedupeKeys => {
                dedupe_catalog(&mut catalog);
                applied.push("loc-dedupe-keys".to_owned());
            }
            Operation::LocFillMissing { fallback } => {
                let filled = apply_fill_missing(&mut catalog, fallback.as_deref());
                applied.push(format!("loc-fill-missing ({filled} filled)"));
            }
            Operation::LocNormalizePlaceholders { style } => {
                let n = apply_normalize_placeholders(&mut catalog, style);
                applied.push(format!("loc-normalize-placeholders ({style}, {n} updated)"));
            }
            Operation::LocRedactSecrets => {
                let n = apply_redact_secrets(&mut catalog);
                applied.push(format!("loc-redact-secrets ({n} redacted)"));
            }
            _ => {}
        }
    }
    catalog.recount_duplicates();
    let out = encode_catalog(&catalog, target, quality)?;
    applied.push(format!("convert {source_format} -> {target}"));
    Ok((out, applied))
}

/// Merges multiple localization, config, calendar, or contact files into one unified
/// target catalog (`.xcstrings`, `.xliff`, `.xlsx`, `.csv`, `.env`, `.ics`, `.vcf`, etc.).
///
/// # Errors
///
/// Returns an error if `inputs` is empty or any input cannot be decoded.
pub fn merge_localizations(
    inputs: &[(&[u8], Option<&Path>)],
    target: Format,
) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::InvalidRecipe {
            detail: "merge_localizations requires at least one input file".to_owned(),
        });
    }

    let mut merged: Option<Catalog> = None;
    let mut key_index: HashMap<String, usize> = HashMap::new();

    for (bytes, hint) in inputs {
        let fmt = Format::detect(*hint, bytes)?;
        let cat = if fmt.is_localization() {
            parse_catalog(fmt, bytes)?
        } else if fmt.is_data() {
            let (csv_bytes, _) = data::process(fmt, bytes, Format::Csv, &[], None)?;
            parse_catalog_from_csv(&String::from_utf8_lossy(&csv_bytes), target)?
        } else {
            return Err(Error::InvalidRecipe {
                detail: format!("cannot merge non-localization format `{fmt}`"),
            });
        };

        let inferred_locale = infer_locale_from_hint(*hint)
            .or_else(|| {
                cat.locales
                    .iter()
                    .find(|l| !l.eq_ignore_ascii_case(&cat.source_locale))
                    .cloned()
            })
            .unwrap_or_else(|| cat.source_locale.clone());

        let dst = merged.get_or_insert_with(|| Catalog::new(cat.kind, &cat.source_locale));
        for loc in &cat.locales {
            dst.ensure_locale(loc);
        }
        if cat.kind == CatalogKind::Localization {
            dst.ensure_locale(&inferred_locale);
        }

        for entry in cat.entries {
            if dst.entries.len() >= MAX_CATALOG_ENTRIES {
                break;
            }
            let lookup = entry.section.as_deref().map_or_else(
                || entry.key.clone(),
                |s| format!("{s}::{}", entry.key),
            );
            if let Some(&idx) = key_index.get(&lookup) {
                let existing = &mut dst.entries[idx];
                if existing.source.is_empty() && !entry.source.is_empty() {
                    existing.source = entry.source.clone();
                }
                if existing.comment.is_none() && entry.comment.is_some() {
                    existing.comment = entry.comment.clone();
                }
                for (loc, val) in entry.translations {
                    if !val.is_empty() {
                        existing.set_translation(&loc, val);
                    }
                }
                if cat.kind == CatalogKind::Localization
                    && !inferred_locale.eq_ignore_ascii_case(&dst.source_locale)
                    && !entry.source.is_empty()
                    && existing.translation_for(&inferred_locale).is_none()
                {
                    existing.set_translation(&inferred_locale, entry.source);
                } else if cat.kind != CatalogKind::Localization && !entry.source.is_empty() {
                    existing.source = entry.source;
                }
            } else {
                let mut new_entry = entry;
                if cat.kind == CatalogKind::Localization
                    && !inferred_locale.eq_ignore_ascii_case(&dst.source_locale)
                    && new_entry.translation_for(&inferred_locale).is_none()
                    && !new_entry.source.is_empty()
                {
                    let val = new_entry.source.clone();
                    new_entry.set_translation(&inferred_locale, val);
                }
                let idx = dst.entries.len();
                key_index.insert(lookup, idx);
                dst.entries.push(new_entry);
            }
        }
    }

    let mut final_cat = merged.ok_or_else(|| {
        Error::codec("xcstrings", "no localization entries produced during merge")
    })?;
    final_cat.recount_duplicates();
    encode_catalog(&final_cat, target, None)
}

/// Explodes a localization/config/calendar/contact file into per-locale exports, `catalog.csv`,
/// `audit.json`, and `summary.md`.
pub(crate) fn explode_localization(
    format: Format,
    bytes: &[u8],
    stem: &str,
) -> Result<Vec<BundleEntry>> {
    let catalog = parse_catalog(format, bytes)?;
    let info = catalog.to_info();
    let mut entries = Vec::new();

    if catalog.kind == CatalogKind::Localization {
        for loc in &catalog.locales {
            let safe_loc = sanitize_slug(loc);
            let single = single_locale_slice(&catalog, loc);
            entries.push(BundleEntry {
                path: format!("{stem}/locales/{safe_loc}.strings"),
                input_bytes: bytes.len(),
                bytes: encode_apple_strings(&single).into_bytes(),
                format: "strings".to_owned(),
            });
            entries.push(BundleEntry {
                path: format!("{stem}/locales/{safe_loc}.arb"),
                input_bytes: bytes.len(),
                bytes: encode_arb(&single, loc)?.into_bytes(),
                format: "arb".to_owned(),
            });
            entries.push(BundleEntry {
                path: format!("{stem}/locales/{safe_loc}.xml"),
                input_bytes: bytes.len(),
                bytes: encode_android_xml(&single).into_bytes(),
                format: "android-xml".to_owned(),
            });
        }
    }

    let csv_bytes = encode_catalog_csv(&catalog).into_bytes();
    entries.push(BundleEntry {
        path: format!("{stem}/catalog.csv"),
        input_bytes: bytes.len(),
        bytes: csv_bytes,
        format: "csv".to_owned(),
    });
    let audit_json = serde_json::to_vec_pretty(&info)
        .map_err(|e| Error::codec(format.extension(), e.to_string()))?;
    entries.push(BundleEntry {
        path: format!("{stem}/audit.json"),
        input_bytes: bytes.len(),
        bytes: audit_json,
        format: "jsondata".to_owned(),
    });
    entries.push(BundleEntry {
        path: format!("{stem}/summary.md"),
        input_bytes: bytes.len(),
        bytes: encode_markdown(&catalog).into_bytes(),
        format: "markdown".to_owned(),
    });
    Ok(entries)
}

// ============================================================================
// 2. Operations (Dedupe, Filter, FillMissing, NormalizePlaceholders, Redact)
// ============================================================================

fn dedupe_catalog(catalog: &mut Catalog) {
    let mut last_idx: HashMap<String, usize> = HashMap::new();
    for (idx, entry) in catalog.entries.iter().enumerate() {
        let full = entry.section.as_deref().map_or_else(
            || entry.key.clone(),
            |s| format!("{s}::{}", entry.key),
        );
        last_idx.insert(full, idx);
    }
    let mut kept = Vec::with_capacity(last_idx.len());
    for (idx, entry) in catalog.entries.drain(..).enumerate() {
        let full = entry.section.as_deref().map_or_else(
            || entry.key.clone(),
            |s| format!("{s}::{}", entry.key),
        );
        if last_idx.get(&full).copied() == Some(idx) {
            kept.push(entry);
        }
    }
    catalog.entries = kept;
}

fn apply_loc_filter(
    catalog: &mut Catalog,
    locale: Option<&str>,
    missing_only: bool,
    prefix: Option<&str>,
) {
    if let Some(pfx) = prefix.map(str::trim).filter(|s| !s.is_empty()) {
        catalog.entries.retain(|e| e.key.starts_with(pfx));
    }
    if let Some(loc) = locale.map(str::trim).filter(|s| !s.is_empty()) {
        let src = catalog.source_locale.clone();
        catalog.locales.retain(|l| {
            l.eq_ignore_ascii_case(&src) || l.eq_ignore_ascii_case(loc)
        });
        catalog.ensure_locale(loc);
        for entry in &mut catalog.entries {
            entry
                .translations
                .retain(|(l, _)| l.eq_ignore_ascii_case(loc));
        }
    }
    if missing_only {
        let targets: Vec<String> = catalog
            .locales
            .iter()
            .filter(|l| !l.eq_ignore_ascii_case(&catalog.source_locale))
            .cloned()
            .collect();
        catalog.entries.retain(|e| {
            if targets.is_empty() {
                e.translations.iter().any(|(_, v)| v.trim().is_empty())
            } else {
                targets
                    .iter()
                    .any(|loc| e.translation_for(loc).is_none_or(|v| v.trim().is_empty()))
            }
        });
    }
}

fn apply_fill_missing(catalog: &mut Catalog, fallback: Option<&str>) -> usize {
    let targets: Vec<String> = catalog
        .locales
        .iter()
        .filter(|l| !l.eq_ignore_ascii_case(&catalog.source_locale))
        .cloned()
        .collect();
    let mut filled = 0usize;
    let prefix = fallback.map(str::trim).filter(|s| !s.is_empty());

    for entry in &mut catalog.entries {
        if targets.is_empty() {
            for (_, val) in &mut entry.translations {
                if val.trim().is_empty() && !entry.source.is_empty() {
                    *val = prefix.map_or_else(
                        || entry.source.clone(),
                        |p| format!("{p}{}", entry.source),
                    );
                    filled += 1;
                }
            }
        } else {
            for loc in &targets {
                let is_empty = entry
                    .translation_for(loc)
                    .is_none_or(|v| v.trim().is_empty());
                if is_empty && !entry.source.is_empty() {
                    let val = prefix.map_or_else(
                        || entry.source.clone(),
                        |p| format!("{p}{}", entry.source),
                    );
                    entry.set_translation(loc, val);
                    filled += 1;
                }
            }
        }
    }
    filled
}

fn apply_normalize_placeholders(catalog: &mut Catalog, style: &str) -> usize {
    let target_style = style.trim().to_ascii_lowercase();
    let mut updated = 0usize;
    for entry in &mut catalog.entries {
        let new_src = rewrite_placeholders(&entry.source, &target_style);
        if new_src != entry.source {
            entry.source = new_src;
            updated += 1;
        }
        for (_, val) in &mut entry.translations {
            let new_val = rewrite_placeholders(val, &target_style);
            if new_val != *val {
                *val = new_val;
                updated += 1;
            }
        }
    }
    updated
}

fn apply_redact_secrets(catalog: &mut Catalog) -> usize {
    let mut redacted = 0usize;
    for entry in &mut catalog.entries {
        if is_unmasked_secret_entry(&entry.key, &entry.source) {
            "REDACTED".clone_into(&mut entry.source);
            redacted += 1;
        }
        for (_, val) in &mut entry.translations {
            if is_unmasked_secret_entry(&entry.key, val) {
                "REDACTED".clone_into(val);
                redacted += 1;
            }
        }
    }
    redacted
}

// ============================================================================
// 3. Placeholders & Secret Auditing
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
struct PlaceholderToken {
    kind: &'static str, // "s" (string/object), "d" (int), "f" (float), "named"
    name: Option<String>,
}

fn extract_placeholders(s: &str) -> Vec<PlaceholderToken> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'%' {
                i += 2;
                continue;
            }
            let mut j = i + 1;
            // Optional positional prefix like `1$`
            let num_start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > num_start && j < bytes.len() && bytes[j] == b'$' {
                j += 1;
            } else {
                j = i + 1;
            }
            // Optional flags/precision
            while j < bytes.len() && matches!(bytes[j], b'-' | b'+' | b'0'..=b'9' | b'.' | b'l') {
                j += 1;
            }
            if j < bytes.len() {
                let spec = bytes[j];
                let kind = match spec {
                    b'@' | b's' => Some("s"),
                    b'd' | b'i' | b'u' | b'x' | b'X' => Some("d"),
                    b'f' | b'g' => Some("f"),
                    _ => None,
                };
                if let Some(k) = kind {
                    out.push(PlaceholderToken {
                        kind: k,
                        name: None,
                    });
                    i = j + 1;
                    continue;
                }
            }
        } else if bytes[i] == b'{' {
            // Mustache {{name}} or ICU {name} / {0}
            let is_double = i + 1 < bytes.len() && bytes[i + 1] == b'{';
            let start = if is_double { i + 2 } else { i + 1 };
            let mut j = start;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'_' | b'-' | b'.'))
            {
                j += 1;
            }
            let closed = if is_double {
                j > start && j + 1 < bytes.len() && bytes[j] == b'}' && bytes[j + 1] == b'}'
            } else {
                j > start && j < bytes.len() && bytes[j] == b'}'
            };
            if closed {
                let inner = &s[start..j];
                let is_index = inner.bytes().all(|b| b.is_ascii_digit());
                out.push(PlaceholderToken {
                    kind: if is_index { "s" } else { "named" },
                    name: if is_index {
                        None
                    } else {
                        Some(inner.to_owned())
                    },
                });
                i = if is_double { j + 2 } else { j + 1 };
                continue;
            }
        }
        i += 1;
    }
    out
}

fn placeholders_compatible(src: &[PlaceholderToken], tr: &[PlaceholderToken]) -> bool {
    if src.len() != tr.len() {
        return false;
    }
    let mut src_named: Vec<&str> = src.iter().filter_map(|p| p.name.as_deref()).collect();
    let mut tr_named: Vec<&str> = tr.iter().filter_map(|p| p.name.as_deref()).collect();
    src_named.sort_unstable();
    tr_named.sort_unstable();
    src_named == tr_named
}

fn rewrite_placeholders(s: &str, style: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    let mut ordinal = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'%' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'%' {
                out.push_str("%%");
                i += 2;
                continue;
            }
            let mut j = i + 1;
            let num_start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > num_start && j < bytes.len() && bytes[j] == b'$' {
                j += 1;
            } else {
                j = i + 1;
            }
            while j < bytes.len() && matches!(bytes[j], b'-' | b'+' | b'0'..=b'9' | b'.' | b'l') {
                j += 1;
            }
            if j < bytes.len() && matches!(bytes[j], b'@' | b's' | b'd' | b'i' | b'u' | b'f' | b'g')
            {
                let spec = bytes[j];
                let replacement = format_placeholder(style, spec, None, ordinal);
                out.push_str(&replacement);
                ordinal += 1;
                i = j + 1;
                continue;
            }
        } else if bytes[i] == b'{' {
            let is_double = i + 1 < bytes.len() && bytes[i + 1] == b'{';
            let start = if is_double { i + 2 } else { i + 1 };
            let mut j = start;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'_' | b'-' | b'.'))
            {
                j += 1;
            }
            let closed = if is_double {
                j > start && j + 1 < bytes.len() && bytes[j] == b'}' && bytes[j + 1] == b'}'
            } else {
                j > start && j < bytes.len() && bytes[j] == b'}'
            };
            if closed {
                let inner = &s[start..j];
                let name = if inner.bytes().all(|b| b.is_ascii_digit()) {
                    None
                } else {
                    Some(inner)
                };
                let replacement = format_placeholder(style, b's', name, ordinal);
                out.push_str(&replacement);
                ordinal += 1;
                i = if is_double { j + 2 } else { j + 1 };
                continue;
            }
        }
        if let Some(ch) = s[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn format_placeholder(style: &str, spec: u8, name: Option<&str>, ordinal: usize) -> String {
    match style {
        "apple" | "objc" | "swift" => match spec {
            b'd' | b'i' | b'u' => "%lld".to_owned(),
            b'f' | b'g' => "%f".to_owned(),
            _ => "%@".to_owned(),
        },
        "printf" | "android" | "c" => match spec {
            b'd' | b'i' | b'u' => "%d".to_owned(),
            b'f' | b'g' => "%f".to_owned(),
            _ => "%s".to_owned(),
        },
        "mustache" | "handlebars" => name.map_or_else(
            || format!("{{{{{ordinal}}}}}"),
            |n| format!("{{{{{n}}}}}"),
        ),
        _ => name.map_or_else(|| format!("{{{ordinal}}}"), |n| format!("{{{n}}}")),
    }
}

fn split_ident_tokens(name: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut prev_lower = false;
    for ch in name.chars() {
        if !ch.is_ascii_alphanumeric() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            prev_lower = false;
            continue;
        }
        if ch.is_ascii_uppercase() && prev_lower && !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
        current.push(ch.to_ascii_lowercase());
        prev_lower = ch.is_ascii_lowercase();
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn is_redacted_secret(val: &str) -> bool {
    let t = val.trim();
    if t.is_empty() {
        return true;
    }
    let up = t.to_ascii_uppercase();
    up == "REDACTED"
        || up == "REPLACE_ME"
        || up == "CHANGE_ME"
        || up.starts_with("YOUR_")
        || (t.starts_with('<') && t.ends_with('>'))
        || (t.starts_with("${") && t.ends_with('}'))
        || t.contains("***")
}

fn is_unmasked_secret_entry(key: &str, value: &str) -> bool {
    let val = value.trim();
    if is_redacted_secret(val) {
        return false;
    }
    // Well-known high-confidence token prefixes
    if val.starts_with("sk_live_")
        || val.starts_with("sk_test_")
        || val.starts_with("ghp_")
        || val.starts_with("gho_")
        || val.starts_with("AKIA")
        || val.starts_with("xoxb-")
        || val.starts_with("xoxp-")
        || val.starts_with("-----BEGIN ")
    {
        return true;
    }
    // Connection string with embedded credentials (`scheme://user:pass@host`)
    if let Some((_, rest)) = val.split_once("://")
        && let Some((auth, _)) = rest.split_once('@')
        && auth.contains(':')
    {
        return true;
    }

    let tokens = split_ident_tokens(key);
    if tokens.is_empty() {
        return false;
    }

    // Ignore non-secret metadata suffixes like `TOKEN_TTL_SECS=3600` or `AUTH_ENABLED=true`
    if let Some(last) = tokens.last().map(String::as_str)
        && matches!(
            last,
            "ttl"
                | "timeout"
                | "secs"
                | "seconds"
                | "ms"
                | "count"
                | "limit"
                | "enabled"
                | "flag"
                | "header"
                | "name"
                | "type"
                | "mode"
                | "format"
                | "expiry"
                | "region"
                | "host"
                | "port"
                | "level"
        )
        && (val.eq_ignore_ascii_case("true")
            || val.eq_ignore_ascii_case("false")
            || val.chars().all(|c| c.is_ascii_digit()))
    {
        return false;
    }

    let has_direct_secret_token = tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "secret"
                | "password"
                | "passwd"
                | "pwd"
                | "token"
                | "apikey"
                | "bearer"
                | "jwt"
                | "passphrase"
                | "credential"
                | "credentials"
                | "dsn"
        )
    });
    if has_direct_secret_token {
        return true;
    }

    // Compound tokens: `api_key`, `private_key`, `access_key`, `signing_key`, `auth_key`, `database_url`
    tokens.windows(2).any(|w| {
        matches!(
            (w[0].as_str(), w[1].as_str()),
            (
                "api" | "private" | "access" | "signing" | "auth" | "encryption" | "master",
                "key"
            ) | ("database" | "db" | "redis" | "mongo", "url" | "uri")
                | ("connection", "string")
        )
    })
}

// ============================================================================
// 4. Parsers (All 11 Formats + CSV Bridge)
// ============================================================================

fn parse_catalog(format: Format, bytes: &[u8]) -> Result<Catalog> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec(format.extension(), format!("invalid UTF-8: {e}")))?;
    let trimmed = text.strip_prefix('\u{feff}').unwrap_or(text);

    let mut cat = match format {
        Format::Xcstrings => parse_xcstrings(trimmed)?,
        Format::AppleStrings => parse_apple_strings(trimmed)?,
        Format::AndroidXml => parse_android_xml(trimmed)?,
        Format::Arb => parse_arb(trimmed)?,
        Format::Po => parse_po(trimmed)?,
        Format::Xliff => parse_xliff(trimmed)?,
        Format::Properties => parse_properties(trimmed),
        Format::Ini => parse_ini(trimmed),
        Format::Dotenv => parse_dotenv(trimmed),
        Format::Ics => parse_ics(trimmed)?,
        Format::Vcf => parse_vcf(trimmed)?,
        other => {
            return Err(Error::UnsupportedFormat {
                detail: format!("format `{other}` is not a localization/config format"),
            });
        }
    };
    cat.recount_duplicates();
    Ok(cat)
}

fn is_plural_quantity(qty: &str) -> bool {
    matches!(qty, "zero" | "one" | "two" | "few" | "many" | "other")
}

fn split_plural_key(key: &str) -> Option<(&str, &str)> {
    let (base, qty) = key.rsplit_once('#')?;
    if !base.is_empty() && is_plural_quantity(qty) {
        Some((base, qty))
    } else {
        None
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "parses Apple Xcode String Catalog stringUnit and variations.plural entries"
)]
fn parse_xcstrings(text: &str) -> Result<Catalog> {
    let val: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| Error::codec("xcstrings", format!("invalid JSON: {e}")))?;
    let obj = val
        .as_object()
        .ok_or_else(|| Error::codec("xcstrings", "expected JSON object"))?;
    let source_lang = obj
        .get("sourceLanguage")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("en");
    let strings_map = obj
        .get("strings")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| Error::codec("xcstrings", "missing `strings` object"))?;

    let mut cat = Catalog::new(CatalogKind::Localization, source_lang);
    for (key, item) in strings_map {
        if cat.entries.len() >= MAX_CATALOG_ENTRIES {
            break;
        }
        let comment = item
            .get("comment")
            .and_then(serde_json::Value::as_str)
            .map(ToOwned::to_owned);

        let locs_opt = item
            .get("localizations")
            .and_then(serde_json::Value::as_object);

        // Check if any locale uses Apple `variations.plural`
        let mut plural_qtys: Vec<String> = Vec::new();
        if let Some(locs) = locs_opt {
            for (loc, loc_val) in locs {
                cat.ensure_locale(loc);
                if let Some(pmap) = loc_val
                    .get("variations")
                    .and_then(|v| v.get("plural"))
                    .and_then(serde_json::Value::as_object)
                {
                    for qty in pmap.keys() {
                        if !plural_qtys.iter().any(|q| q == qty) {
                            plural_qtys.push(qty.clone());
                        }
                    }
                }
            }
        }

        if !plural_qtys.is_empty()
            && let Some(locs) = locs_opt
        {
            for qty in &plural_qtys {
                if cat.entries.len() >= MAX_CATALOG_ENTRIES {
                    break;
                }
                let mut entry = CatalogEntry {
                    key: format!("{key}#{qty}"),
                    section: None,
                    source: String::new(),
                    translations: Vec::new(),
                    comment: comment.clone(),
                    extra: Vec::new(),
                };
                for (loc, loc_val) in locs {
                    let val_str = loc_val
                        .get("variations")
                        .and_then(|v| v.get("plural"))
                        .and_then(|p| p.get(qty))
                        .and_then(|q| q.get("stringUnit"))
                        .and_then(|su| su.get("value"))
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    if loc.eq_ignore_ascii_case(source_lang) {
                        val_str.clone_into(&mut entry.source);
                    } else {
                        entry.set_translation(loc, val_str.to_owned());
                    }
                }
                if entry.source.is_empty() {
                    entry.source.clone_from(&entry.key);
                }
                cat.entries.push(entry);
            }
            continue;
        }

        let mut entry = CatalogEntry {
            key: key.clone(),
            section: None,
            source: String::new(),
            translations: Vec::new(),
            comment,
            extra: Vec::new(),
        };
        if let Some(locs) = locs_opt {
            for (loc, loc_val) in locs {
                let text_val = loc_val
                    .get("stringUnit")
                    .and_then(|su| su.get("value"))
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                if loc.eq_ignore_ascii_case(source_lang) {
                    text_val.clone_into(&mut entry.source);
                } else {
                    entry.set_translation(loc, text_val.to_owned());
                }
            }
        }
        if entry.source.is_empty() {
            entry.source.clone_from(&entry.key);
        }
        cat.entries.push(entry);
    }
    Ok(cat)
}

fn parse_apple_strings(text: &str) -> Result<Catalog> {
    let mut cat = Catalog::new(CatalogKind::Localization, "en");
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    let mut pending_comment: Option<String> = None;

    while i < chars.len() && cat.entries.len() < MAX_CATALOG_ENTRIES {
        skip_ws(&chars, &mut i);
        if i >= chars.len() {
            break;
        }
        // Block comment /* ... */
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            let start = i;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            let note: String = chars[start..i].iter().collect();
            let trimmed = note.trim();
            if !trimmed.is_empty() {
                pending_comment = Some(trimmed.to_owned());
            }
            i = (i + 2).min(chars.len());
            continue;
        }
        // Line comment // ...
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            i += 2;
            let start = i;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            let note: String = chars[start..i].iter().collect();
            let trimmed = note.trim();
            if !trimmed.is_empty() {
                pending_comment = Some(trimmed.to_owned());
            }
            continue;
        }
        if chars[i] == '"' {
            let key = read_quoted_string(&chars, &mut i)?;
            skip_ws(&chars, &mut i);
            if i < chars.len() && chars[i] == '=' {
                i += 1;
                skip_ws(&chars, &mut i);
                if i < chars.len() && chars[i] == '"' {
                    let value = read_quoted_string(&chars, &mut i)?;
                    skip_ws(&chars, &mut i);
                    if i < chars.len() && chars[i] == ';' {
                        i += 1;
                    }
                    cat.entries.push(CatalogEntry {
                        key,
                        section: None,
                        source: value,
                        translations: Vec::new(),
                        comment: pending_comment.take(),
                        extra: Vec::new(),
                    });
                    continue;
                }
            }
        }
        i += 1;
    }

    if cat.entries.is_empty() && !text.trim().is_empty() {
        return Err(Error::codec(
            "strings",
            "no valid \"key\" = \"value\"; entries found",
        ));
    }
    Ok(cat)
}

#[expect(
    clippy::too_many_lines,
    reason = "parses Android <string>, <plurals>, and <string-array> elements in one XML pass"
)]
fn parse_android_xml(text: &str) -> Result<Catalog> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut cat = Catalog::new(CatalogKind::Localization, "en");
    let mut pending_comment: Option<String> = None;
    let mut current_key: Option<String> = None;
    let mut current_val = String::new();
    let mut active_plurals: Option<String> = None;
    let mut active_array: Option<(String, usize)> = None;
    let mut saw_resources = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = xml_local_name(e.name().as_ref());
                if name.eq_ignore_ascii_case("resources") {
                    saw_resources = true;
                } else if name.eq_ignore_ascii_case("string") {
                    for attr in e.attributes().flatten() {
                        if xml_local_name(attr.key.as_ref()).eq_ignore_ascii_case("name") {
                            current_key =
                                Some(String::from_utf8_lossy(attr.value.as_ref()).into_owned());
                        }
                    }
                    current_val.clear();
                } else if name.eq_ignore_ascii_case("plurals") {
                    for attr in e.attributes().flatten() {
                        if xml_local_name(attr.key.as_ref()).eq_ignore_ascii_case("name") {
                            active_plurals =
                                Some(String::from_utf8_lossy(attr.value.as_ref()).into_owned());
                        }
                    }
                } else if name.eq_ignore_ascii_case("string-array") {
                    for attr in e.attributes().flatten() {
                        if xml_local_name(attr.key.as_ref()).eq_ignore_ascii_case("name") {
                            active_array = Some((
                                String::from_utf8_lossy(attr.value.as_ref()).into_owned(),
                                0,
                            ));
                        }
                    }
                } else if name.eq_ignore_ascii_case("item") {
                    if let Some(base) = &active_plurals {
                        let mut qty = "other".to_owned();
                        for attr in e.attributes().flatten() {
                            if xml_local_name(attr.key.as_ref()).eq_ignore_ascii_case("quantity") {
                                qty = String::from_utf8_lossy(attr.value.as_ref()).into_owned();
                            }
                        }
                        current_key = Some(format!("{base}#{qty}"));
                        current_val.clear();
                    } else if let Some((base, idx)) = &mut active_array {
                        current_key = Some(format!("{base}[{idx}]"));
                        *idx += 1;
                        current_val.clear();
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                let name = xml_local_name(e.name().as_ref());
                if name.eq_ignore_ascii_case("string") {
                    for attr in e.attributes().flatten() {
                        if xml_local_name(attr.key.as_ref()).eq_ignore_ascii_case("name")
                            && cat.entries.len() < MAX_CATALOG_ENTRIES
                        {
                            cat.entries.push(CatalogEntry {
                                key: String::from_utf8_lossy(attr.value.as_ref()).into_owned(),
                                section: None,
                                source: String::new(),
                                translations: Vec::new(),
                                comment: pending_comment.take(),
                                extra: Vec::new(),
                            });
                        }
                    }
                }
            }
            Ok(Event::Text(t)) => {
                if current_key.is_some()
                    && let Ok(s) = t.unescape()
                {
                    current_val.push_str(&s);
                }
            }
            Ok(Event::CData(c)) => {
                if current_key.is_some() {
                    current_val.push_str(&String::from_utf8_lossy(c.as_ref()));
                }
            }
            Ok(Event::Comment(c)) => {
                let note = String::from_utf8_lossy(c.as_ref()).trim().to_owned();
                if !note.is_empty() {
                    pending_comment = Some(note);
                }
            }
            Ok(Event::End(e)) => {
                let name = xml_local_name(e.name().as_ref());
                if (name.eq_ignore_ascii_case("string") || name.eq_ignore_ascii_case("item"))
                    && let Some(key) = current_key.take()
                    && cat.entries.len() < MAX_CATALOG_ENTRIES
                {
                    cat.entries.push(CatalogEntry {
                        key,
                        section: None,
                        source: unescape_android_string(&current_val),
                        translations: Vec::new(),
                        comment: pending_comment.take(),
                        extra: Vec::new(),
                    });
                    current_val.clear();
                } else if name.eq_ignore_ascii_case("plurals") {
                    active_plurals = None;
                } else if name.eq_ignore_ascii_case("string-array") {
                    active_array = None;
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::codec("android-xml", format!("XML parse error: {e}"))),
            _ => {}
        }
    }
    if !saw_resources && cat.entries.is_empty() {
        return Err(Error::codec(
            "android-xml",
            "missing <resources> root element",
        ));
    }
    Ok(cat)
}

fn parse_arb(text: &str) -> Result<Catalog> {
    let val: serde_json::Value =
        serde_json::from_str(text).map_err(|e| Error::codec("arb", format!("invalid JSON: {e}")))?;
    let obj = val
        .as_object()
        .ok_or_else(|| Error::codec("arb", "expected JSON object"))?;
    let locale = obj
        .get("@@locale")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("en");
    let mut cat = Catalog::new(CatalogKind::Localization, locale);

    for (key, value) in obj {
        if key.starts_with('@') || cat.entries.len() >= MAX_CATALOG_ENTRIES {
            continue;
        }
        let Some(text_val) = value.as_str() else {
            continue;
        };
        let meta_key = format!("@{key}");
        let comment = obj
            .get(&meta_key)
            .and_then(|m| m.get("description"))
            .and_then(serde_json::Value::as_str)
            .map(ToOwned::to_owned);
        cat.entries.push(CatalogEntry {
            key: key.clone(),
            section: None,
            source: text_val.to_owned(),
            translations: Vec::new(),
            comment,
            extra: Vec::new(),
        });
    }
    Ok(cat)
}

#[expect(
    clippy::too_many_lines,
    reason = "stateful GNU Gettext PO/POT parser covering headers, msgctxt, fuzzy, msgid_plural, and msgstr[n]"
)]
fn parse_po(text: &str) -> Result<Catalog> {
    let mut cat = Catalog::new(CatalogKind::Localization, "en");
    let mut target_locale = "tr".to_owned();
    let mut has_explicit_target = false;

    let mut pending_comment: Vec<String> = Vec::new();
    let mut current_ctx: Option<String> = None;
    let mut current_id: Option<String> = None;
    let mut current_plural_id: Option<String> = None;
    let mut current_str: Option<String> = None;
    let mut current_plural_strs: Vec<(usize, String)> = Vec::new();
    let mut active_field: u8 = 0; // 1=msgctxt, 2=msgid, 3=msgstr, 4=msgid_plural, 5=msgstr[n]

    let flush = |cat: &mut Catalog,
                 target_locale: &mut String,
                 has_explicit_target: &mut bool,
                 pending_comment: &mut Vec<String>,
                 current_ctx: &mut Option<String>,
                 current_id: &mut Option<String>,
                 current_plural_id: &mut Option<String>,
                 current_str: &mut Option<String>,
                 current_plural_strs: &mut Vec<(usize, String)>| {
        if let Some(id) = current_id.take() {
            let plural_id = current_plural_id.take();
            let msgstr = current_str.take().unwrap_or_default();
            let plural_strs = std::mem::take(current_plural_strs);
            let ctx = current_ctx.take();
            let note = if pending_comment.is_empty() {
                None
            } else {
                Some(pending_comment.join(" "))
            };
            pending_comment.clear();

            if id.is_empty() {
                for line in msgstr.lines() {
                    if let Some((k, v)) = line.split_once(':')
                        && k.trim().eq_ignore_ascii_case("Language")
                    {
                        let lang = v.trim();
                        if !lang.is_empty() {
                            lang.clone_into(target_locale);
                            *has_explicit_target = true;
                        }
                    }
                }
                return;
            }
            if let Some(pid) = plural_id {
                let singular_tr = plural_strs
                    .iter()
                    .find(|(idx, _)| *idx == 0)
                    .map(|(_, s)| s.clone())
                    .unwrap_or_default();
                let plural_tr = plural_strs
                    .iter()
                    .find(|(idx, _)| *idx == 1)
                    .map(|(_, s)| s.clone())
                    .unwrap_or_default();
                if cat.entries.len() < MAX_CATALOG_ENTRIES {
                    let mut one_entry = CatalogEntry {
                        key: format!("{id}#one"),
                        section: ctx.clone(),
                        source: id.clone(),
                        translations: Vec::new(),
                        comment: note.clone(),
                        extra: Vec::new(),
                    };
                    one_entry.set_translation(target_locale, singular_tr);
                    cat.entries.push(one_entry);
                }
                if cat.entries.len() < MAX_CATALOG_ENTRIES {
                    let mut other_entry = CatalogEntry {
                        key: format!("{id}#other"),
                        section: ctx,
                        source: pid,
                        translations: Vec::new(),
                        comment: note,
                        extra: Vec::new(),
                    };
                    other_entry.set_translation(target_locale, plural_tr);
                    cat.entries.push(other_entry);
                }
                return;
            }
            if cat.entries.len() < MAX_CATALOG_ENTRIES {
                let mut entry = CatalogEntry {
                    key: id.clone(),
                    section: ctx,
                    source: id,
                    translations: Vec::new(),
                    comment: note,
                    extra: Vec::new(),
                };
                entry.set_translation(target_locale, msgstr);
                cat.entries.push(entry);
            }
        }
    };

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            flush(
                &mut cat,
                &mut target_locale,
                &mut has_explicit_target,
                &mut pending_comment,
                &mut current_ctx,
                &mut current_id,
                &mut current_plural_id,
                &mut current_str,
                &mut current_plural_strs,
            );
            active_field = 0;
            continue;
        }
        if let Some(rest) = line.strip_prefix("#.") {
            let t = rest.trim();
            if !t.is_empty() {
                pending_comment.push(t.to_owned());
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("#,") {
            if rest.contains("fuzzy") {
                pending_comment.push("[fuzzy]".to_owned());
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("msgctxt") {
            flush(
                &mut cat,
                &mut target_locale,
                &mut has_explicit_target,
                &mut pending_comment,
                &mut current_ctx,
                &mut current_id,
                &mut current_plural_id,
                &mut current_str,
                &mut current_plural_strs,
            );
            current_ctx = Some(parse_c_quoted_fragment(rest.trim()));
            active_field = 1;
        } else if let Some(rest) = line.strip_prefix("msgid_plural") {
            current_plural_id = Some(parse_c_quoted_fragment(rest.trim()));
            active_field = 4;
        } else if let Some(rest) = line.strip_prefix("msgid")
            && !rest.starts_with('_')
        {
            if current_id.is_some() {
                flush(
                    &mut cat,
                    &mut target_locale,
                    &mut has_explicit_target,
                    &mut pending_comment,
                    &mut current_ctx,
                    &mut current_id,
                    &mut current_plural_id,
                    &mut current_str,
                    &mut current_plural_strs,
                );
            }
            current_id = Some(parse_c_quoted_fragment(rest.trim()));
            active_field = 2;
        } else if let Some(rest) = line.strip_prefix("msgstr") {
            let trimmed = rest.trim();
            if let Some(bracketed) = trimmed.strip_prefix('[')
                && let Some((idx_str, after)) = bracketed.split_once(']')
            {
                let idx = idx_str.trim().parse::<usize>().unwrap_or(0);
                let frag = parse_c_quoted_fragment(after.trim());
                current_plural_strs.push((idx, frag));
                active_field = 5;
            } else {
                current_str = Some(parse_c_quoted_fragment(trimmed));
                active_field = 3;
            }
        } else if line.starts_with('"') {
            let frag = parse_c_quoted_fragment(line);
            match active_field {
                1 => {
                    if let Some(s) = &mut current_ctx {
                        s.push_str(&frag);
                    }
                }
                2 => {
                    if let Some(s) = &mut current_id {
                        s.push_str(&frag);
                    }
                }
                3 => {
                    if let Some(s) = &mut current_str {
                        s.push_str(&frag);
                    }
                }
                4 => {
                    if let Some(s) = &mut current_plural_id {
                        s.push_str(&frag);
                    }
                }
                5 => {
                    if let Some((_, last)) = current_plural_strs.last_mut() {
                        last.push_str(&frag);
                    }
                }
                _ => {}
            }
        }
    }

    flush(
        &mut cat,
        &mut target_locale,
        &mut has_explicit_target,
        &mut pending_comment,
        &mut current_ctx,
        &mut current_id,
        &mut current_plural_id,
        &mut current_str,
        &mut current_plural_strs,
    );

    if has_explicit_target || !cat.entries.is_empty() {
        cat.ensure_locale(&target_locale);
    }
    if cat.entries.is_empty() && !text.trim().is_empty() {
        return Err(Error::codec("po", "no msgid/msgstr entries found"));
    }
    Ok(cat)
}

#[expect(
    clippy::too_many_lines,
    reason = "XLIFF 1.2 and 2.0 XML streaming parser"
)]
fn parse_xliff(text: &str) -> Result<Catalog> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut cat = Catalog::new(CatalogKind::Localization, "en");
    let mut target_locale: Option<String> = None;
    let mut saw_xliff = false;

    let mut cur_id: Option<String> = None;
    let mut cur_source = String::new();
    let mut cur_target = String::new();
    let mut cur_note = String::new();
    let mut active_tag: u8 = 0; // 1=source, 2=target, 3=note

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = xml_local_name(e.name().as_ref());
                if name.eq_ignore_ascii_case("xliff") || name.eq_ignore_ascii_case("file") {
                    if name.eq_ignore_ascii_case("xliff") {
                        saw_xliff = true;
                    }
                    for attr in e.attributes().flatten() {
                        let k = xml_local_name(attr.key.as_ref());
                        let v = String::from_utf8_lossy(attr.value.as_ref()).into_owned();
                        if k.eq_ignore_ascii_case("source-language")
                            || k.eq_ignore_ascii_case("srcLang")
                        {
                            cat.source_locale.clone_from(&v);
                            cat.locales = vec![v];
                        } else if k.eq_ignore_ascii_case("target-language")
                            || k.eq_ignore_ascii_case("trgLang")
                        {
                            target_locale = Some(v.clone());
                            cat.ensure_locale(&v);
                        }
                    }
                } else if name.eq_ignore_ascii_case("trans-unit")
                    || name.eq_ignore_ascii_case("unit")
                {
                    cur_id = None;
                    cur_source.clear();
                    cur_target.clear();
                    cur_note.clear();
                    for attr in e.attributes().flatten() {
                        if xml_local_name(attr.key.as_ref()).eq_ignore_ascii_case("id") {
                            cur_id =
                                Some(String::from_utf8_lossy(attr.value.as_ref()).into_owned());
                        }
                    }
                } else if name.eq_ignore_ascii_case("source") {
                    active_tag = 1;
                } else if name.eq_ignore_ascii_case("target") {
                    active_tag = 2;
                } else if name.eq_ignore_ascii_case("note") {
                    active_tag = 3;
                }
            }
            Ok(Event::Text(t)) => {
                if let Ok(s) = t.unescape() {
                    match active_tag {
                        1 => cur_source.push_str(&s),
                        2 => cur_target.push_str(&s),
                        3 => cur_note.push_str(&s),
                        _ => {}
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = xml_local_name(e.name().as_ref());
                if name.eq_ignore_ascii_case("source")
                    || name.eq_ignore_ascii_case("target")
                    || name.eq_ignore_ascii_case("note")
                {
                    active_tag = 0;
                } else if (name.eq_ignore_ascii_case("trans-unit")
                    || name.eq_ignore_ascii_case("unit"))
                    && let Some(id) = cur_id.take()
                    && cat.entries.len() < MAX_CATALOG_ENTRIES
                {
                    let mut entry = CatalogEntry {
                        key: id,
                        section: None,
                        source: cur_source.trim().to_owned(),
                        translations: Vec::new(),
                        comment: if cur_note.trim().is_empty() {
                            None
                        } else {
                            Some(cur_note.trim().to_owned())
                        },
                        extra: Vec::new(),
                    };
                    if let Some(tl) = &target_locale {
                        entry.set_translation(tl, cur_target.trim().to_owned());
                    } else if !cur_target.trim().is_empty() {
                        cat.ensure_locale("target");
                        entry.set_translation("target", cur_target.trim().to_owned());
                    }
                    cat.entries.push(entry);
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::codec("xliff", format!("XML parse error: {e}"))),
            _ => {}
        }
    }
    if !saw_xliff && cat.entries.is_empty() {
        return Err(Error::codec("xliff", "missing <xliff> root element"));
    }
    Ok(cat)
}

fn parse_properties(text: &str) -> Catalog {
    let mut cat = Catalog::new(CatalogKind::Config, "default");
    let mut pending_comment: Option<String> = None;
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;

    while i < lines.len() && cat.entries.len() < MAX_CATALOG_ENTRIES {
        let trimmed = lines[i].trim();
        i += 1;
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('#').or_else(|| trimmed.strip_prefix('!')) {
            let note = rest.trim();
            if !note.is_empty() {
                pending_comment = Some(note.to_owned());
            }
            continue;
        }
        let mut combined = trimmed.to_owned();
        while combined.ends_with('\\') && i < lines.len() {
            combined.pop();
            combined.push_str(lines[i].trim_start());
            i += 1;
        }
        let split_pos = combined
            .char_indices()
            .find(|(_, c)| matches!(c, '=' | ':'))
            .map(|(idx, _)| idx);
        if let Some(pos) = split_pos {
            let key = combined[..pos].trim().to_owned();
            let val = unescape_backslash_escapes(combined[pos + 1..].trim());
            if !key.is_empty() {
                cat.entries.push(CatalogEntry {
                    key,
                    section: None,
                    source: val,
                    translations: Vec::new(),
                    comment: pending_comment.take(),
                    extra: Vec::new(),
                });
            }
        }
    }
    cat
}

fn parse_ini(text: &str) -> Catalog {
    let mut cat = Catalog::new(CatalogKind::Config, "default");
    let mut section: Option<String> = None;
    let mut pending_comment: Option<String> = None;

    for raw in text.lines() {
        if cat.entries.len() >= MAX_CATALOG_ENTRIES {
            break;
        }
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix(';').or_else(|| line.strip_prefix('#')) {
            let note = rest.trim();
            if !note.is_empty() {
                pending_comment = Some(note.to_owned());
            }
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.len() > 2 {
            section = Some(line[1..line.len() - 1].trim().to_owned());
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim().to_owned();
            let val = strip_matching_quotes(v.trim());
            if !key.is_empty() {
                cat.entries.push(CatalogEntry {
                    key,
                    section: section.clone(),
                    source: val,
                    translations: Vec::new(),
                    comment: pending_comment.take(),
                    extra: Vec::new(),
                });
            }
        }
    }
    cat
}

fn parse_dotenv(text: &str) -> Catalog {
    let mut cat = Catalog::new(CatalogKind::Config, "env");
    let mut pending_comment: Option<String> = None;

    for raw in text.lines() {
        if cat.entries.len() >= MAX_CATALOG_ENTRIES {
            break;
        }
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            let note = rest.trim();
            if !note.is_empty() {
                pending_comment = Some(note.to_owned());
            }
            continue;
        }
        let cleaned = line.strip_prefix("export ").map_or(line, str::trim_start);
        if let Some((k, v)) = cleaned.split_once('=') {
            let key = k.trim().to_owned();
            let raw_v = v.trim();
            let val = if (raw_v.starts_with('"') && raw_v.ends_with('"') && raw_v.len() >= 2)
                || (raw_v.starts_with('\'') && raw_v.ends_with('\'') && raw_v.len() >= 2)
            {
                let inner = &raw_v[1..raw_v.len() - 1];
                if raw_v.starts_with('"') {
                    unescape_backslash_escapes(inner)
                } else {
                    inner.to_owned()
                }
            } else {
                raw_v.split(" #").next().unwrap_or(raw_v).trim().to_owned()
            };
            if !key.is_empty() {
                cat.entries.push(CatalogEntry {
                    key,
                    section: None,
                    source: val,
                    translations: Vec::new(),
                    comment: pending_comment.take(),
                    extra: Vec::new(),
                });
            }
        }
    }
    cat
}

fn parse_ics(text: &str) -> Result<Catalog> {
    let unfolded = unfold_rfc_lines(text);
    let mut cat = Catalog::new(CatalogKind::Calendar, "utc");
    let mut in_event = false;
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut event_idx = 0usize;

    for line in unfolded {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("BEGIN:VEVENT") {
            in_event = true;
            fields.clear();
            continue;
        }
        if trimmed.eq_ignore_ascii_case("END:VEVENT") && in_event {
            in_event = false;
            event_idx += 1;
            if cat.entries.len() < MAX_CATALOG_ENTRIES {
                let find = |k: &str| {
                    fields
                        .iter()
                        .find(|(fk, _)| fk.eq_ignore_ascii_case(k))
                        .map(|(_, fv)| fv.clone())
                };
                let uid = find("UID").unwrap_or_else(|| format!("event-{event_idx}"));
                let summary = find("SUMMARY").unwrap_or_else(|| uid.clone());
                let dtstart = find("DTSTART").unwrap_or_default();
                let dtend = find("DTEND").unwrap_or_default();
                let location = find("LOCATION");
                let desc = find("DESCRIPTION");
                let organizer = find("ORGANIZER");
                let rrule = find("RRULE");
                let tzid = find("TZID");

                let mut extra = Vec::new();
                if !dtstart.is_empty() {
                    extra.push(("dtstart".to_owned(), dtstart.clone()));
                }
                if !dtend.is_empty() {
                    extra.push(("dtend".to_owned(), dtend));
                }
                if let Some(tz) = tzid {
                    extra.push(("tzid".to_owned(), tz));
                }
                if let Some(rr) = rrule {
                    extra.push(("rrule".to_owned(), rr));
                }
                if let Some(loc) = &location {
                    extra.push(("location".to_owned(), loc.clone()));
                }
                if let Some(org) = organizer {
                    extra.push(("organizer".to_owned(), org));
                }
                if let Some(d) = &desc {
                    extra.push(("description".to_owned(), d.clone()));
                }
                let note = location.or(desc);
                let mut entry = CatalogEntry {
                    key: uid,
                    section: Some("VEVENT".to_owned()),
                    source: summary,
                    translations: Vec::new(),
                    comment: note,
                    extra,
                };
                if !dtstart.is_empty() {
                    entry.set_translation("dtstart", dtstart);
                }
                cat.entries.push(entry);
            }
            continue;
        }
        if in_event && let Some((raw_k, v)) = trimmed.split_once(':') {
            let mut key_parts = raw_k.split(';');
            let prop_name = key_parts.next().unwrap_or(raw_k).trim().to_owned();
            for param in key_parts {
                if let Some((pk, pv)) = param.split_once('=')
                    && pk.trim().eq_ignore_ascii_case("TZID")
                    && !pv.trim().is_empty()
                {
                    fields.push(("TZID".to_owned(), pv.trim().to_owned()));
                }
            }
            fields.push((prop_name, unescape_ics_text(v.trim())));
        }
    }

    if cat.entries.is_empty() && !text.to_ascii_uppercase().contains("BEGIN:VCALENDAR") {
        return Err(Error::codec("ics", "missing BEGIN:VCALENDAR header"));
    }
    Ok(cat)
}

fn parse_vcf(text: &str) -> Result<Catalog> {
    let unfolded = unfold_rfc_lines(text);
    let mut cat = Catalog::new(CatalogKind::Contacts, "vcard");
    let mut in_card = false;
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut card_idx = 0usize;

    for line in unfolded {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("BEGIN:VCARD") {
            in_card = true;
            fields.clear();
            continue;
        }
        if trimmed.eq_ignore_ascii_case("END:VCARD") && in_card {
            in_card = false;
            card_idx += 1;
            if cat.entries.len() < MAX_CATALOG_ENTRIES {
                let find = |k: &str| {
                    fields
                        .iter()
                        .find(|(fk, _)| fk.eq_ignore_ascii_case(k))
                        .map(|(_, fv)| fv.clone())
                };
                let full_name = find("FN")
                    .or_else(|| find("N"))
                    .unwrap_or_else(|| format!("Contact {card_idx}"));
                let emails: Vec<String> = fields
                    .iter()
                    .filter(|(fk, fv)| fk.eq_ignore_ascii_case("EMAIL") && !fv.is_empty())
                    .map(|(_, fv)| fv.clone())
                    .collect();
                let tels: Vec<String> = fields
                    .iter()
                    .filter(|(fk, fv)| fk.eq_ignore_ascii_case("TEL") && !fv.is_empty())
                    .map(|(_, fv)| fv.clone())
                    .collect();
                let org = find("ORG");
                let title = find("TITLE");
                let note = find("NOTE").or_else(|| org.clone());

                let mut extra = Vec::new();
                for em in &emails {
                    extra.push(("email".to_owned(), em.clone()));
                }
                for tel in &tels {
                    extra.push(("tel".to_owned(), tel.clone()));
                }
                if let Some(o) = org {
                    extra.push(("org".to_owned(), o));
                }
                if let Some(t) = title {
                    extra.push(("title".to_owned(), t));
                }

                let primary_val = emails
                    .first()
                    .or_else(|| tels.first())
                    .cloned()
                    .unwrap_or_else(|| full_name.clone());
                let mut entry = CatalogEntry {
                    key: full_name,
                    section: Some("VCARD".to_owned()),
                    source: primary_val,
                    translations: Vec::new(),
                    comment: note,
                    extra,
                };
                if let Some(t) = tels.first() {
                    entry.set_translation("tel", t.clone());
                }
                cat.entries.push(entry);
            }
            continue;
        }
        if in_card && let Some((raw_k, v)) = trimmed.split_once(':') {
            let prop_name = raw_k.split(';').next().unwrap_or(raw_k).trim().to_owned();
            fields.push((prop_name, unescape_ics_text(v.trim())));
        }
    }

    if cat.entries.is_empty() && !text.to_ascii_uppercase().contains("BEGIN:VCARD") {
        return Err(Error::codec("vcf", "missing BEGIN:VCARD header"));
    }
    Ok(cat)
}

fn parse_catalog_from_csv(csv_text: &str, target: Format) -> Result<Catalog> {
    let rows = parse_simple_csv(csv_text);
    let Some((header_row, data_rows)) = rows.split_first() else {
        return Err(Error::codec(target.extension(), "empty CSV input"));
    };
    let headers: Vec<String> = header_row.iter().map(|s| s.trim().to_owned()).collect();
    let kind = match target {
        Format::Ics => CatalogKind::Calendar,
        Format::Vcf => CatalogKind::Contacts,
        Format::Ini | Format::Dotenv | Format::Properties => CatalogKind::Config,
        _ => CatalogKind::Localization,
    };

    let find_col = |names: &[&str]| -> Option<usize> {
        headers
            .iter()
            .position(|h| names.iter().any(|n| h.eq_ignore_ascii_case(n)))
    };

    let key_col = find_col(&["key", "id", "uid", "name", "fn", "msgid"]).unwrap_or(0);
    let src_col = find_col(&["source", "value", "en", "summary", "email", "default"])
        .unwrap_or_else(|| usize::from(headers.len() > 1));
    let section_col = find_col(&["section", "context", "msgctxt"]);
    let note_col = find_col(&["comment", "note", "description", "location"]);

    let src_locale = headers
        .get(src_col)
        .filter(|h| h.len() <= 5 && !h.eq_ignore_ascii_case("value"))
        .map_or("en", String::as_str);
    let mut cat = Catalog::new(kind, src_locale);

    let mut locale_cols: Vec<(usize, String)> = Vec::new();
    for (ci, h) in headers.iter().enumerate() {
        if ci == key_col
            || Some(ci) == Some(src_col)
            || Some(ci) == section_col
            || Some(ci) == note_col
        {
            continue;
        }
        if !h.is_empty() {
            cat.ensure_locale(h);
            locale_cols.push((ci, h.clone()));
        }
    }

    for row in data_rows.iter().take(MAX_CATALOG_ENTRIES) {
        let key = row.get(key_col).map_or("", String::as_str).trim().to_owned();
        if key.is_empty() {
            continue;
        }
        let source = row.get(src_col).map_or("", String::as_str).to_owned();
        let section = section_col
            .and_then(|c| row.get(c))
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let comment = note_col
            .and_then(|c| row.get(c))
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        let mut entry = CatalogEntry {
            key,
            section,
            source,
            translations: Vec::new(),
            comment,
            extra: Vec::new(),
        };
        for (ci, loc) in &locale_cols {
            let val = row.get(*ci).map_or("", String::as_str).to_owned();
            if matches!(kind, CatalogKind::Calendar | CatalogKind::Contacts) {
                entry.extra.push((loc.clone(), val.clone()));
            }
            entry.set_translation(loc, val);
        }
        cat.entries.push(entry);
    }
    Ok(cat)
}

// ============================================================================
// 5. Encoders (All 11 Formats + Cross-Domain Data / Document / Image)
// ============================================================================

fn encode_catalog(catalog: &Catalog, target: Format, quality: Option<u8>) -> Result<Vec<u8>> {
    match target {
        Format::Xcstrings => Ok(encode_xcstrings(catalog)?.into_bytes()),
        Format::AppleStrings => Ok(encode_apple_strings(catalog).into_bytes()),
        Format::AndroidXml => Ok(encode_android_xml(catalog).into_bytes()),
        Format::Arb => Ok(encode_arb(catalog, &catalog.source_locale)?.into_bytes()),
        Format::Po => Ok(encode_po(catalog).into_bytes()),
        Format::Xliff => Ok(encode_xliff(catalog).into_bytes()),
        Format::Properties => Ok(encode_properties(catalog).into_bytes()),
        Format::Ini => Ok(encode_ini(catalog).into_bytes()),
        Format::Dotenv => Ok(encode_dotenv(catalog).into_bytes()),
        Format::Ics => Ok(encode_ics(catalog).into_bytes()),
        Format::Vcf => Ok(encode_vcf(catalog).into_bytes()),
        // Spreadsheet & structured data bridge
        Format::Csv
        | Format::Tsv
        | Format::Xlsx
        | Format::JsonData
        | Format::Jsonl
        | Format::Yaml
        | Format::Toml
        | Format::XmlData
        | Format::Sql => {
            let csv = encode_catalog_csv(catalog);
            if target == Format::Csv {
                Ok(csv.into_bytes())
            } else {
                let (out, _) = data::process(Format::Csv, csv.as_bytes(), target, &[], quality)?;
                Ok(out)
            }
        }
        // Documents, publishing & web bridge
        Format::Markdown | Format::Ascii => Ok(encode_markdown(catalog).into_bytes()),
        Format::Html => Ok(encode_html(catalog).into_bytes()),
        Format::Pdf => {
            let csv = encode_catalog_csv(catalog);
            let (out, _) = data::process(Format::Csv, csv.as_bytes(), Format::Pdf, &[], quality)?;
            Ok(out)
        }
        Format::Svg => Ok(encode_svg_preview(catalog).into_bytes()),
        Format::Png | Format::Webp | Format::Jpeg => {
            let img = render_preview_rgba(catalog, target);
            let mut png = Vec::new();
            DynamicImage::ImageRgba8(img)
                .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
                .map_err(|e| Error::codec("png", format!("PNG encode failed: {e}")))?;
            if target == Format::Png {
                Ok(png)
            } else {
                let (out, _) = raster::process(&png, Format::Png, target, &[], quality)?;
                Ok(out)
            }
        }
        Format::Plist => Ok(encode_plist(catalog).into_bytes()),
        Format::DataUri => {
            use base64::Engine as _;
            let json = encode_xcstrings(catalog)?;
            let b64 = base64::engine::general_purpose::STANDARD.encode(json.as_bytes());
            Ok(format!("data:application/json;base64,{b64}").into_bytes())
        }
        other => Err(Error::UnsupportedFormat {
            detail: format!("cannot export localization/config catalog to `{other}`"),
        }),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "encodes Apple Xcode String Catalog stringUnit and grouped variations.plural entries"
)]
fn encode_xcstrings(catalog: &Catalog) -> Result<String> {
    let mut strings_obj = serde_json::Map::new();
    let src_loc = if catalog.source_locale.is_empty() {
        "en"
    } else {
        catalog.source_locale.as_str()
    };

    // Group `base#qty` plural entries into Xcode `variations.plural`
    let mut plural_groups: BTreeMap<String, Vec<(&str, &CatalogEntry)>> = BTreeMap::new();
    for entry in &catalog.entries {
        if let Some((base, qty)) = split_plural_key(&entry.key) {
            plural_groups
                .entry(base.to_owned())
                .or_default()
                .push((qty, entry));
            continue;
        }
        let mut entry_obj = serde_json::Map::new();
        if let Some(note) = &entry.comment {
            entry_obj.insert(
                "comment".to_owned(),
                serde_json::Value::String(note.clone()),
            );
        }
        let mut locs = serde_json::Map::new();
        locs.insert(
            src_loc.to_owned(),
            serde_json::json!({
                "stringUnit": {
                    "state": "translated",
                    "value": entry.source,
                }
            }),
        );
        for (loc, val) in &entry.translations {
            if loc.eq_ignore_ascii_case(src_loc) {
                continue;
            }
            let state = if val.trim().is_empty() {
                "new"
            } else {
                "translated"
            };
            locs.insert(
                loc.clone(),
                serde_json::json!({
                    "stringUnit": {
                        "state": state,
                        "value": val,
                    }
                }),
            );
        }
        entry_obj.insert("localizations".to_owned(), serde_json::Value::Object(locs));
        strings_obj.insert(entry.key.clone(), serde_json::Value::Object(entry_obj));
    }

    for (base, forms) in plural_groups {
        let mut entry_obj = serde_json::Map::new();
        if let Some(note) = forms.iter().find_map(|(_, e)| e.comment.as_ref()) {
            entry_obj.insert(
                "comment".to_owned(),
                serde_json::Value::String(note.clone()),
            );
        }
        let mut locs = serde_json::Map::new();
        let mut all_locs = vec![src_loc.to_owned()];
        for (_, e) in &forms {
            for (loc, _) in &e.translations {
                if !all_locs.iter().any(|l| l.eq_ignore_ascii_case(loc)) {
                    all_locs.push(loc.clone());
                }
            }
        }
        for loc in all_locs {
            let mut pmap = serde_json::Map::new();
            for (qty, e) in &forms {
                let val = if loc.eq_ignore_ascii_case(src_loc) {
                    e.source.as_str()
                } else {
                    e.translation_for(&loc).unwrap_or("")
                };
                let state = if val.trim().is_empty() {
                    "new"
                } else {
                    "translated"
                };
                pmap.insert(
                    (*qty).to_owned(),
                    serde_json::json!({
                        "stringUnit": {
                            "state": state,
                            "value": val,
                        }
                    }),
                );
            }
            locs.insert(
                loc,
                serde_json::json!({
                    "variations": {
                        "plural": pmap,
                    }
                }),
            );
        }
        entry_obj.insert("localizations".to_owned(), serde_json::Value::Object(locs));
        strings_obj.insert(base, serde_json::Value::Object(entry_obj));
    }

    let root = serde_json::json!({
        "sourceLanguage": src_loc,
        "strings": strings_obj,
        "version": "1.0",
    });
    serde_json::to_string_pretty(&root)
        .map_err(|e| Error::codec("xcstrings", format!("JSON encode failed: {e}")))
}

fn encode_apple_strings(catalog: &Catalog) -> String {
    let mut out = String::new();
    for entry in &catalog.entries {
        if let Some(note) = &entry.comment {
            let safe_note = note.replace("*/", "* /");
            let _ = writeln!(out, "/* {safe_note} */");
        }
        let _ = writeln!(
            out,
            "\"{}\" = \"{}\";",
            escape_c_string(&entry.key),
            escape_c_string(&entry.source)
        );
    }
    out
}

fn encode_android_xml(catalog: &Catalog) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n");
    let mut plurals: BTreeMap<String, Vec<(&str, &CatalogEntry)>> = BTreeMap::new();
    for entry in &catalog.entries {
        if let Some((base, qty)) = split_plural_key(&entry.key) {
            plurals
                .entry(base.to_owned())
                .or_default()
                .push((qty, entry));
            continue;
        }
        if let Some(note) = &entry.comment {
            let safe_note = note.replace("--", "- -");
            let _ = writeln!(out, "    <!-- {safe_note} -->");
        }
        let _ = writeln!(
            out,
            "    <string name=\"{}\">{}</string>",
            xml_escape(&entry.key),
            escape_android_string(&entry.source)
        );
    }
    for (base, forms) in plurals {
        if let Some(note) = forms.iter().find_map(|(_, e)| e.comment.as_ref()) {
            let safe_note = note.replace("--", "- -");
            let _ = writeln!(out, "    <!-- {safe_note} -->");
        }
        let _ = writeln!(out, "    <plurals name=\"{}\">", xml_escape(&base));
        for (qty, entry) in forms {
            let _ = writeln!(
                out,
                "        <item quantity=\"{}\">{}</item>",
                xml_escape(qty),
                escape_android_string(&entry.source)
            );
        }
        out.push_str("    </plurals>\n");
    }
    out.push_str("</resources>\n");
    out
}

fn encode_arb(catalog: &Catalog, locale: &str) -> Result<String> {
    let mut map = serde_json::Map::new();
    map.insert(
        "@@locale".to_owned(),
        serde_json::Value::String(locale.to_owned()),
    );
    for entry in &catalog.entries {
        map.insert(
            entry.key.clone(),
            serde_json::Value::String(entry.source.clone()),
        );
        let named_phs: Vec<String> = extract_placeholders(&entry.source)
            .into_iter()
            .filter_map(|p| p.name)
            .collect();
        if entry.comment.is_some() || !named_phs.is_empty() {
            let mut meta = serde_json::Map::new();
            if let Some(note) = &entry.comment {
                meta.insert(
                    "description".to_owned(),
                    serde_json::Value::String(note.clone()),
                );
            }
            if !named_phs.is_empty() {
                let mut ph_obj = serde_json::Map::new();
                for name in named_phs {
                    ph_obj.insert(name, serde_json::json!({ "type": "String" }));
                }
                meta.insert("placeholders".to_owned(), serde_json::Value::Object(ph_obj));
            }
            map.insert(format!("@{}", entry.key), serde_json::Value::Object(meta));
        }
    }
    serde_json::to_string_pretty(&serde_json::Value::Object(map))
        .map_err(|e| Error::codec("arb", format!("JSON encode failed: {e}")))
}

fn encode_po(catalog: &Catalog) -> String {
    let target_loc = catalog
        .locales
        .iter()
        .find(|l| !l.eq_ignore_ascii_case(&catalog.source_locale))
        .map_or(catalog.source_locale.as_str(), String::as_str);

    let mut out = String::new();
    out.push_str("msgid \"\"\n");
    out.push_str("msgstr \"\"\n");
    let _ = writeln!(out, "\"Language: {target_loc}\\n\"");
    out.push_str("\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n");

    for entry in &catalog.entries {
        if let Some(note) = &entry.comment {
            let _ = writeln!(out, "#. {}", note.replace('\n', " "));
        }
        if let Some(sec) = &entry.section {
            let _ = writeln!(out, "msgctxt \"{}\"", escape_c_string(sec));
        }
        let tr = entry
            .translation_for(target_loc)
            .or_else(|| entry.translations.first().map(|(_, v)| v.as_str()))
            .unwrap_or(&entry.source);
        let _ = writeln!(out, "msgid \"{}\"", escape_c_string(&entry.key));
        let _ = writeln!(out, "msgstr \"{}\"\n", escape_c_string(tr));
    }
    out
}

fn encode_xliff(catalog: &Catalog) -> String {
    let src_loc = if catalog.source_locale.is_empty() {
        "en"
    } else {
        catalog.source_locale.as_str()
    };
    let trg_loc = catalog
        .locales
        .iter()
        .find(|l| !l.eq_ignore_ascii_case(src_loc))
        .map_or(src_loc, String::as_str);

    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <xliff version=\"1.2\" xmlns=\"urn:oasis:names:tc:xliff:document:1.2\">\n\
           <file original=\"catalog\" datatype=\"plaintext\" source-language=\"{}\" target-language=\"{}\">\n\
             <body>\n",
        xml_escape(src_loc),
        xml_escape(trg_loc)
    );
    for entry in &catalog.entries {
        let tr = entry.translation_for(trg_loc).unwrap_or("");
        let _ = writeln!(out, "      <trans-unit id=\"{}\">", xml_escape(&entry.key));
        let _ = writeln!(out, "        <source>{}</source>", xml_escape(&entry.source));
        let _ = writeln!(out, "        <target>{}</target>", xml_escape(tr));
        if let Some(note) = &entry.comment {
            let _ = writeln!(out, "        <note>{}</note>", xml_escape(note));
        }
        out.push_str("      </trans-unit>\n");
    }
    out.push_str("    </body>\n  </file>\n</xliff>\n");
    out
}

fn encode_properties(catalog: &Catalog) -> String {
    let mut out = String::new();
    for entry in &catalog.entries {
        if let Some(note) = &entry.comment {
            let _ = writeln!(out, "# {}", note.replace('\n', " "));
        }
        let full_key = entry
            .section
            .as_deref()
            .map_or_else(|| entry.key.clone(), |s| format!("{s}.{}", entry.key));
        let _ = writeln!(out, "{full_key}={}", escape_c_string(&entry.source));
    }
    out
}

fn encode_ini(catalog: &Catalog) -> String {
    let mut groups: BTreeMap<String, Vec<&CatalogEntry>> = BTreeMap::new();
    for entry in &catalog.entries {
        let sec = entry.section.clone().unwrap_or_default();
        groups.entry(sec).or_default().push(entry);
    }
    let mut out = String::new();
    for (sec, items) in groups {
        if !sec.is_empty() {
            let _ = writeln!(out, "[{sec}]");
        }
        for entry in items {
            if let Some(note) = &entry.comment {
                let _ = writeln!(out, "; {}", note.replace('\n', " "));
            }
            let _ = writeln!(out, "{} = {}", entry.key, entry.source);
        }
        out.push('\n');
    }
    out
}

fn encode_dotenv(catalog: &Catalog) -> String {
    let mut out = String::new();
    for entry in &catalog.entries {
        if let Some(note) = &entry.comment {
            let _ = writeln!(out, "# {}", note.replace('\n', " "));
        }
        let key = to_env_key(&entry.key, entry.section.as_deref());
        let needs_quotes = entry.source.is_empty()
            || entry
                .source
                .chars()
                .any(|c| c.is_whitespace() || matches!(c, '#' | '"' | '\'' | '$' | '='));
        if needs_quotes {
            let _ = writeln!(out, "{key}=\"{}\"", escape_c_string(&entry.source));
        } else {
            let _ = writeln!(out, "{key}={}", entry.source);
        }
    }
    out
}

fn encode_ics(catalog: &Catalog) -> String {
    let mut out = String::from(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Export2//Localization Engine//EN\r\n",
    );
    for (idx, entry) in catalog.entries.iter().enumerate() {
        let uid = if entry.key.is_empty() {
            format!("event-{}@export2", idx + 1)
        } else {
            entry.key.clone()
        };
        let dtstart = entry
            .extra_val("dtstart")
            .or_else(|| entry.translation_for("dtstart"))
            .unwrap_or("20260101T090000Z");
        let dtend = entry.extra_val("dtend").unwrap_or("20260101T100000Z");
        out.push_str("BEGIN:VEVENT\r\n");
        let _ = write!(out, "UID:{}\r\n", escape_ics_text(&uid));
        if let Some(tz) = entry.extra_val("tzid") {
            let _ = write!(out, "DTSTART;TZID={tz}:{dtstart}\r\n");
            let _ = write!(out, "DTEND;TZID={tz}:{dtend}\r\n");
        } else {
            let _ = write!(out, "DTSTART:{dtstart}\r\n");
            let _ = write!(out, "DTEND:{dtend}\r\n");
        }
        if let Some(rrule) = entry.extra_val("rrule") {
            let _ = write!(out, "RRULE:{rrule}\r\n");
        }
        let _ = write!(out, "SUMMARY:{}\r\n", escape_ics_text(&entry.source));
        if let Some(loc) = entry.extra_val("location") {
            let _ = write!(out, "LOCATION:{}\r\n", escape_ics_text(loc));
        }
        if let Some(org) = entry.extra_val("organizer") {
            let _ = write!(out, "ORGANIZER:{}\r\n", escape_ics_text(org));
        }
        if let Some(note) = entry.extra_val("description").or(entry.comment.as_deref()) {
            let _ = write!(out, "DESCRIPTION:{}\r\n", escape_ics_text(note));
        }
        out.push_str("END:VEVENT\r\n");
    }
    out.push_str("END:VCALENDAR\r\n");
    out
}

fn encode_vcf(catalog: &Catalog) -> String {
    let mut out = String::new();
    for entry in &catalog.entries {
        out.push_str("BEGIN:VCARD\r\nVERSION:3.0\r\n");
        let _ = write!(out, "FN:{}\r\n", escape_ics_text(&entry.key));
        let emails: Vec<&str> = entry
            .extra
            .iter()
            .filter(|(k, v)| k.eq_ignore_ascii_case("email") && !v.is_empty())
            .map(|(_, v)| v.as_str())
            .collect();
        if emails.is_empty() {
            if entry.source.contains('@') {
                let _ = write!(out, "EMAIL:{}\r\n", escape_ics_text(&entry.source));
            }
        } else {
            for em in emails {
                let _ = write!(out, "EMAIL:{}\r\n", escape_ics_text(em));
            }
        }
        let tels: Vec<&str> = entry
            .extra
            .iter()
            .filter(|(k, v)| k.eq_ignore_ascii_case("tel") && !v.is_empty())
            .map(|(_, v)| v.as_str())
            .collect();
        if tels.is_empty() {
            if let Some(tel) = entry.translation_for("tel") {
                let _ = write!(out, "TEL:{}\r\n", escape_ics_text(tel));
            }
        } else {
            for tel in tels {
                let _ = write!(out, "TEL:{}\r\n", escape_ics_text(tel));
            }
        }
        if let Some(org) = entry.extra_val("org") {
            let _ = write!(out, "ORG:{}\r\n", escape_ics_text(org));
        }
        if let Some(title) = entry.extra_val("title") {
            let _ = write!(out, "TITLE:{}\r\n", escape_ics_text(title));
        }
        if let Some(note) = &entry.comment {
            let _ = write!(out, "NOTE:{}\r\n", escape_ics_text(note));
        }
        out.push_str("END:VCARD\r\n");
    }
    out
}

fn encode_catalog_csv(catalog: &Catalog) -> String {
    let target_locales: Vec<&str> = catalog
        .locales
        .iter()
        .map(String::as_str)
        .filter(|l| !l.eq_ignore_ascii_case(&catalog.source_locale))
        .collect();

    let mut headers = vec!["key".to_owned(), catalog.source_locale.clone()];
    for loc in &target_locales {
        headers.push((*loc).to_owned());
    }
    let has_section = catalog.entries.iter().any(|e| e.section.is_some());
    if has_section {
        headers.push("section".to_owned());
    }
    headers.push("comment".to_owned());

    let mut out = headers
        .iter()
        .map(|h| csv_quote(h))
        .collect::<Vec<_>>()
        .join(",");
    out.push('\n');

    for entry in &catalog.entries {
        let mut row = vec![csv_quote(&entry.key), csv_quote(&entry.source)];
        for loc in &target_locales {
            row.push(csv_quote(entry.translation_for(loc).unwrap_or("")));
        }
        if has_section {
            row.push(csv_quote(entry.section.as_deref().unwrap_or("")));
        }
        row.push(csv_quote(entry.comment.as_deref().unwrap_or("")));
        out.push_str(&row.join(","));
        out.push('\n');
    }
    out
}

fn encode_markdown(catalog: &Catalog) -> String {
    let info = catalog.to_info();
    let mut out = format!(
        "# {} Catalog ({} entries)\n\n",
        capitalize(catalog.kind.as_str()),
        info.entry_count
    );
    let _ = writeln!(
        out,
        "- **Locales:** {}\n- **Missing translations:** {}\n- **Placeholder mismatches:** {}\n- **Unmasked secrets:** {}\n",
        info.locales.join(", "),
        info.missing_translations,
        info.placeholder_mismatches.len(),
        info.secret_keys.len()
    );
    out.push_str("| Key | Value | Translation | Note |\n| :--- | :--- | :--- | :--- |\n");
    for row in &info.preview_entries {
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} |",
            row.key.replace('|', "\\|"),
            row.value.replace('|', "\\|"),
            row.translation.as_deref().unwrap_or("").replace('|', "\\|"),
            row.note.as_deref().unwrap_or("").replace('|', "\\|")
        );
    }
    out
}

fn encode_html(catalog: &Catalog) -> String {
    let info = catalog.to_info();
    let mut out = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Export2 {} Catalog</title>\
         <style>body{{font-family:system-ui,sans-serif;max-width:960px;margin:2rem auto;padding:0 1rem;color:#0f172a}}\
         table{{border-collapse:collapse;width:100%}}th,td{{border:1px solid #cbd5e1;padding:8px 10px;text-align:left}}\
         th{{background:#f1f5f9}}</style></head><body><h1>{} Catalog ({} entries)</h1><table>\
         <thead><tr><th>Key</th><th>Value</th><th>Translation</th><th>Note</th></tr></thead><tbody>",
        xml_escape(catalog.kind.as_str()),
        xml_escape(&capitalize(catalog.kind.as_str())),
        info.entry_count
    );
    for entry in catalog.entries.iter().take(200) {
        let tr = entry
            .translations
            .first()
            .map_or("", |(_, v)| v.as_str());
        let _ = write!(
            out,
            "<tr><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td></tr>",
            xml_escape(&entry.key),
            xml_escape(&entry.source),
            xml_escape(tr),
            xml_escape(entry.comment.as_deref().unwrap_or(""))
        );
    }
    out.push_str("</tbody></table></body></html>");
    out
}

fn encode_svg_preview(catalog: &Catalog) -> String {
    let info = catalog.to_info();
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"720\" height=\"420\" viewBox=\"0 0 720 420\">\
         <rect width=\"720\" height=\"420\" fill=\"#f8fafc\"/>\
         <rect x=\"24\" y=\"24\" width=\"672\" height=\"372\" rx=\"12\" fill=\"#ffffff\" stroke=\"#cbd5e1\"/>\
         <text x=\"44\" y=\"60\" font-family=\"monospace\" font-size=\"18\" font-weight=\"bold\" fill=\"#0f172a\">{} CATALOG ({} ENTRIES)</text>",
        xml_escape(&catalog.kind.as_str().to_ascii_uppercase()),
        info.entry_count
    );
    for (idx, row) in info.preview_entries.iter().take(10).enumerate() {
        let y = 96 + idx * 28;
        let _ = write!(
            out,
            "<text x=\"44\" y=\"{y}\" font-family=\"monospace\" font-size=\"12\" fill=\"#334155\">{} = {}</text>",
            xml_escape(&truncate_str(&row.key, 28)),
            xml_escape(&truncate_str(&row.value, 54))
        );
    }
    out.push_str("</svg>");
    out
}

fn encode_plist(catalog: &Catalog) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n",
    );
    for entry in &catalog.entries {
        let _ = writeln!(out, "  <key>{}</key>", xml_escape(&entry.key));
        let _ = writeln!(out, "  <string>{}</string>", xml_escape(&entry.source));
    }
    out.push_str("</dict>\n</plist>\n");
    out
}

// ============================================================================
// 6. Pure-Rust Typographic Preview Renderer
// ============================================================================

fn render_preview_rgba(catalog: &Catalog, format: Format) -> RgbaImage {
    let (w, h) = (720u32, 460u32);
    let mut img = RgbaImage::from_pixel(w, h, ImgRgba([244, 246, 250, 255]));
    let info = catalog.to_info();

    // Card surface
    fill_rect(&mut img, 24, 20, 672, 420, Rgba::rgb(255, 255, 255));
    stroke_rect(&mut img, 24, 20, 672, 420, Rgba::rgb(203, 213, 225));

    // Top format badge
    let badge = format.to_string().to_ascii_uppercase();
    fill_rect(&mut img, 594, 38, 82, 24, Rgba::rgb(15, 23, 42));
    draw_bitmap_text(&mut img, &truncate_str(&badge, 11), 604, 46, 1, Rgba::rgb(255, 255, 255));

    // Status / Audit pill
    let issues = info.missing_translations
        + info.placeholder_mismatches.len()
        + info.secret_keys.len();
    if issues > 0 {
        let label = if !info.secret_keys.is_empty() {
            format!("SECRETS: {}", info.secret_keys.len())
        } else if !info.placeholder_mismatches.is_empty() {
            format!("PH ERR: {}", info.placeholder_mismatches.len())
        } else {
            format!("MISSING: {}", info.missing_translations)
        };
        fill_rect(&mut img, 462, 38, 122, 24, Rgba::rgb(254, 226, 226));
        stroke_rect(&mut img, 462, 38, 122, 24, Rgba::rgb(248, 113, 113));
        draw_bitmap_text(&mut img, &label, 472, 46, 1, Rgba::rgb(185, 28, 28));
    } else {
        fill_rect(&mut img, 502, 38, 82, 24, Rgba::rgb(220, 252, 231));
        stroke_rect(&mut img, 502, 38, 82, 24, Rgba::rgb(74, 222, 128));
        draw_bitmap_text(&mut img, "CLEAN", 522, 46, 1, Rgba::rgb(21, 128, 61));
    }

    // Header title + metadata summary
    let title = format!("{} CATALOG", catalog.kind.as_str().to_ascii_uppercase());
    draw_bitmap_text(&mut img, &title, 44, 40, 2, Rgba::rgb(15, 23, 42));
    let meta = format!(
        "{} ENTRIES | LOCALES: {} | DUPES: {}",
        info.entry_count,
        truncate_str(&info.locales.join(","), 24),
        info.duplicate_keys
    );
    draw_bitmap_text(&mut img, &meta, 44, 66, 1, Rgba::rgb(100, 116, 139));

    // Table header
    fill_rect(&mut img, 44, 90, 632, 26, Rgba::rgb(241, 245, 249));
    stroke_rect(&mut img, 44, 90, 632, 26, Rgba::rgb(203, 213, 225));
    draw_bitmap_text(&mut img, "KEY", 54, 99, 1, Rgba::rgb(15, 23, 42));
    draw_bitmap_text(&mut img, "VALUE", 254, 99, 1, Rgba::rgb(15, 23, 42));
    draw_bitmap_text(&mut img, "TRANSLATION / NOTE", 470, 99, 1, Rgba::rgb(15, 23, 42));

    // Up to 10 preview rows
    let rows_shown = info.preview_entries.len().min(10);
    for (ri, row) in info.preview_entries.iter().take(rows_shown).enumerate() {
        let y = 118 + (ri as u32) * 30;
        let bg = if ri % 2 == 1 {
            Rgba::rgb(248, 250, 252)
        } else {
            Rgba::rgb(255, 255, 255)
        };
        fill_rect(&mut img, 44, y, 632, 30, bg);
        fill_rect(&mut img, 44, y + 29, 632, 1, Rgba::rgb(226, 232, 240));

        let is_secret = info.secret_keys.iter().any(|k| k == &row.key);
        let is_mismatch = info.placeholder_mismatches.iter().any(|k| k == &row.key);
        let key_ink = if is_secret || is_mismatch {
            Rgba::rgb(185, 28, 28)
        } else {
            Rgba::rgb(15, 23, 42)
        };
        let val_ink = if row.value == "REDACTED" {
            Rgba::rgb(5, 150, 105)
        } else {
            Rgba::rgb(51, 65, 85)
        };
        let right_txt = row
            .translation
            .as_deref()
            .filter(|s| !s.is_empty())
            .or(row.note.as_deref())
            .unwrap_or("-");

        draw_bitmap_text(&mut img, &truncate_str(&row.key, 30), 54, y + 11, 1, key_ink);
        draw_bitmap_text(&mut img, &truncate_str(&row.value, 33), 254, y + 11, 1, val_ink);
        draw_bitmap_text(
            &mut img,
            &truncate_str(right_txt, 31),
            470,
            y + 11,
            1,
            Rgba::rgb(100, 116, 139),
        );
    }

    let grid_h = 26 + (rows_shown as u32) * 30;
    stroke_rect(&mut img, 44, 90, 632, grid_h, Rgba::rgb(203, 213, 225));
    fill_rect(&mut img, 244, 90, 1, grid_h, Rgba::rgb(226, 232, 240));
    fill_rect(&mut img, 460, 90, 1, grid_h, Rgba::rgb(226, 232, 240));

    img
}

// ============================================================================
// 7. Utility Helpers
// ============================================================================

fn single_locale_slice(catalog: &Catalog, locale: &str) -> Catalog {
    let mut out = Catalog::new(catalog.kind, locale);
    for entry in &catalog.entries {
        let value = if locale.eq_ignore_ascii_case(&catalog.source_locale) {
            entry.source.clone()
        } else {
            entry
                .translation_for(locale)
                .map_or_else(|| entry.source.clone(), ToOwned::to_owned)
        };
        out.entries.push(CatalogEntry {
            key: entry.key.clone(),
            section: entry.section.clone(),
            source: value,
            translations: Vec::new(),
            comment: entry.comment.clone(),
            extra: entry.extra.clone(),
        });
    }
    out
}

fn infer_locale_from_hint(hint: Option<&Path>) -> Option<String> {
    let stem = hint?.file_stem()?.to_str()?.trim();
    if stem.is_empty() {
        return None;
    }
    // Match `fr`, `en-US`, `pt_BR`, or trailing `_fr` / `-ja`
    let candidate = stem
        .rsplit_once(['_', '-'])
        .map_or(stem, |(_, tail)| tail);
    let parts: Vec<&str> = candidate.split(['-', '_']).collect();
    if parts.len() == 1 && (parts[0].len() == 2 || parts[0].len() == 3)
        && parts[0].chars().all(|c| c.is_ascii_alphabetic())
    {
        return Some(parts[0].to_ascii_lowercase());
    }
    if parts.len() == 2
        && parts[0].len() == 2
        && parts[1].len() == 2
        && parts[0].chars().all(|c| c.is_ascii_alphabetic())
        && parts[1].chars().all(|c| c.is_ascii_alphabetic())
    {
        return Some(format!(
            "{}-{}",
            parts[0].to_ascii_lowercase(),
            parts[1].to_ascii_uppercase()
        ));
    }
    None
}

fn skip_ws(chars: &[char], i: &mut usize) {
    while *i < chars.len() && chars[*i].is_whitespace() {
        *i += 1;
    }
}

fn decode_u16_hex(chars: &[char], i: &mut usize) -> Option<u16> {
    if *i + 4 > chars.len() {
        return None;
    }
    let hex: String = chars[*i..*i + 4].iter().collect();
    let val = u16::from_str_radix(&hex, 16).ok()?;
    *i += 4;
    Some(val)
}

fn decode_unicode_escape(chars: &[char], i: &mut usize) -> Option<char> {
    let saved = *i;
    let first = decode_u16_hex(chars, i)?;
    if (0xD800..=0xDBFF).contains(&first)
        && *i + 2 <= chars.len()
        && chars[*i] == '\\'
        && matches!(chars[*i + 1], 'u' | 'U')
    {
        let pair_saved = *i;
        *i += 2;
        if let Some(second) = decode_u16_hex(chars, i)
            && (0xDC00..=0xDFFF).contains(&second)
        {
            let cp = 0x10000
                + ((u32::from(first) - 0xD800) << 10)
                + (u32::from(second) - 0xDC00);
            if let Some(ch) = char::from_u32(cp) {
                return Some(ch);
            }
        }
        *i = pair_saved;
    }
    if let Some(ch) = char::from_u32(u32::from(first)) {
        return Some(ch);
    }
    *i = saved;
    None
}

fn read_quoted_string(chars: &[char], i: &mut usize) -> Result<String> {
    if *i >= chars.len() || chars[*i] != '"' {
        return Err(Error::codec("strings", "expected opening quote"));
    }
    *i += 1;
    let mut out = String::new();
    while *i < chars.len() {
        let ch = chars[*i];
        *i += 1;
        if ch == '"' {
            return Ok(out);
        }
        if ch == '\\' && *i < chars.len() {
            let esc = chars[*i];
            *i += 1;
            match esc {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'u' | 'U' => {
                    if let Some(decoded) = decode_unicode_escape(chars, i) {
                        out.push(decoded);
                    } else {
                        out.push(esc);
                    }
                }
                other => out.push(other),
            }
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

fn parse_c_quoted_fragment(s: &str) -> String {
    let trimmed = s.trim();
    let inner = trimmed
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .unwrap_or(trimmed);
    unescape_backslash_escapes(inner)
}

fn unescape_backslash_escapes(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        i += 1;
        if ch == '\\' && i < chars.len() {
            let esc = chars[i];
            i += 1;
            match esc {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\'' => out.push('\''),
                '\\' => out.push('\\'),
                'u' | 'U' => {
                    if let Some(decoded) = decode_unicode_escape(&chars, &mut i) {
                        out.push(decoded);
                    } else {
                        out.push(esc);
                    }
                }
                other => out.push(other),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn escape_c_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn unescape_android_string(s: &str) -> String {
    s.replace("\\'", "'")
        .replace("\\\"", "\"")
        .replace("\\n", "\n")
}

fn escape_android_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\'' => out.push_str("\\'"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out
}

fn unfold_rfc_lines(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if (line.starts_with(' ') || line.starts_with('\t')) && !out.is_empty() {
            if let Some(last) = out.last_mut() {
                last.push_str(&line[1..]);
            }
        } else {
            out.push(line.to_owned());
        }
    }
    out
}

fn unescape_ics_text(s: &str) -> String {
    s.replace("\\n", "\n")
        .replace("\\N", "\n")
        .replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\\\", "\\")
}

fn escape_ics_text(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
        .replace('\r', "")
}

fn strip_matching_quotes(s: &str) -> String {
    if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
        || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
    {
        s[1..s.len() - 1].to_owned()
    } else {
        s.to_owned()
    }
}

fn to_env_key(key: &str, section: Option<&str>) -> String {
    let raw = section.map_or_else(|| key.to_owned(), |s| format!("{s}_{key}"));
    let mapped: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = mapped.trim_matches('_');
    if trimmed.is_empty() {
        "KEY".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn csv_quote(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

fn parse_simple_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cell.push(ch);
            }
        } else {
            match ch {
                '"' if cell.is_empty() => in_quotes = true,
                ',' => {
                    row.push(std::mem::take(&mut cell));
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(std::mem::take(&mut cell));
                    if row.iter().any(|c| !c.is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                '\n' => {
                    row.push(std::mem::take(&mut cell));
                    if row.iter().any(|c| !c.is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                _ => cell.push(ch),
            }
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

fn xml_local_name(raw: &[u8]) -> String {
    let s = std::str::from_utf8(raw).unwrap_or("");
    s.rsplit_once(':').map_or(s, |(_, local)| local).to_owned()
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && !matches!(c, '\n' | '\r' | '\t') => {}
            c => out.push(c),
        }
    }
    out
}

fn sanitize_slug(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "default".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let single: String = s
        .chars()
        .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
        .take(max_chars)
        .collect();
    single
}

fn fill_rect(img: &mut RgbaImage, x0: u32, y0: u32, w: u32, h: u32, color: Rgba) {
    let x1 = x0.saturating_add(w).min(img.width());
    let y1 = y0.saturating_add(h).min(img.height());
    let px = ImgRgba([color.r, color.g, color.b, 255]);
    for y in y0..y1 {
        for x in x0..x1 {
            img.put_pixel(x, y, px);
        }
    }
}

fn stroke_rect(img: &mut RgbaImage, x0: u32, y0: u32, w: u32, h: u32, color: Rgba) {
    if w == 0 || h == 0 {
        return;
    }
    fill_rect(img, x0, y0, w, 1, color);
    fill_rect(img, x0, y0 + h - 1, w, 1, color);
    fill_rect(img, x0, y0, 1, h, color);
    fill_rect(img, x0 + w - 1, y0, 1, h, color);
}

fn draw_bitmap_text(img: &mut RgbaImage, text: &str, x0: u32, y0: u32, scale: u32, color: Rgba) {
    let s = scale.clamp(1, 3);
    let adv = 6 * s;
    let px = ImgRgba([color.r, color.g, color.b, 255]);
    for (idx, ch) in text.chars().enumerate() {
        let rows = glyph_5x7(ch);
        let gx = x0.saturating_add((idx as u32) * adv);
        if gx >= img.width() {
            break;
        }
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5u32 {
                if (bits >> (4 - rx)) & 1 != 0 {
                    for sy in 0..s {
                        for sx in 0..s {
                            let tx = gx + rx * s + sx;
                            let ty = y0 + (ry as u32) * s + sy;
                            if tx < img.width() && ty < img.height() {
                                img.put_pixel(tx, ty, px);
                            }
                        }
                    }
                }
            }
        }
    }
}

const fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '|' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        '@' => [0b01110, 0b10001, 0b10111, 0b10101, 0b10110, 0b10000, 0b01110],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        '{' => [0b00110, 0b01000, 0b01000, 0b10000, 0b01000, 0b01000, 0b00110],
        '}' => [0b01100, 0b00010, 0b00010, 0b00001, 0b00010, 0b00010, 0b01100],
        '=' => [0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '$' => [0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100],
        _ => [0b00000; 7],
    }
}
