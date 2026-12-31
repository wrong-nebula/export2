//! Pure-Rust Data, Spreadsheets & Structured Formats Engine (Wave 10).
//!
//! Handles schema inference, PII detection/redaction, filtering, sorting, deduplication,
//! column selection, cross-conversion, multi-sheet explosion, and rendered table previews across:
//! - Spreadsheets & Delimited Tables: `CSV`, `TSV`, `XLSX` (pure-Rust Excel OOXML DEFLATE ZIP + XML)
//! - Structured Records & Configs: `JSON`, `JSONL` (`NDJSON`), `YAML`, `TOML`, `XML`, `SQL`
//! - Cross-Domain Publishing: `Markdown` GFM table, `HTML` table, `PDF` report, `SVG`/`PNG`/`WebP`/`JPEG` table card, and aligned `ASCII` table.

#![expect(
    clippy::too_many_lines,
    reason = "spreadsheet XML, SQL, TOML parsers and 2D table preview renderers use cohesive sequential loops"
)]

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::Path;

use image::{Rgba as ImgRgba, RgbaImage};
use quick_xml::Reader;
use quick_xml::events::Event;
use serde_json::{Map, Value};

use crate::bundle::{BundleEntry, encode_zip_deflated, read_zip_entries};
use crate::color::Rgba;
use crate::engines::raster;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, DataColumnInfo, DataInfo};
use crate::recipe::Operation;

const MAX_DATA_ROWS: usize = 50_000;
const MAX_DATA_COLS: usize = 256;

/// Single tabular sheet or record collection.
#[derive(Debug, Clone)]
struct DataSheet {
    name: String,
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl DataSheet {
    fn normalize(&mut self) {
        let max_cols = self
            .rows
            .iter()
            .map(Vec::len)
            .fold(self.headers.len(), usize::max)
            .min(MAX_DATA_COLS);
        while self.headers.len() < max_cols {
            self.headers.push(format!("col_{}", self.headers.len() + 1));
        }
        self.headers.truncate(max_cols);
        for (idx, h) in self.headers.iter_mut().enumerate() {
            if h.trim().is_empty() {
                *h = format!("col_{}", idx + 1);
            }
        }
        for row in &mut self.rows {
            row.truncate(max_cols);
            while row.len() < max_cols {
                row.push(String::new());
            }
        }
    }

    fn find_col(&self, query: &str) -> Option<usize> {
        let q = query.trim();
        self.headers
            .iter()
            .position(|h| h == q)
            .or_else(|| self.headers.iter().position(|h| h.eq_ignore_ascii_case(q)))
    }
}

/// Workbook holding one or more sheets (Excel workbooks may contain multiple sheets).
#[derive(Debug, Clone)]
struct DataWorkbook {
    sheets: Vec<DataSheet>,
}

impl DataWorkbook {
    fn single(name: &str, headers: Vec<String>, rows: Vec<Vec<String>>) -> Self {
        let mut sheet = DataSheet {
            name: name.to_owned(),
            headers,
            rows,
        };
        sheet.normalize();
        Self {
            sheets: vec![sheet],
        }
    }

    fn primary(&self) -> &DataSheet {
        &self.sheets[0]
    }

    fn primary_mut(&mut self) -> &mut DataSheet {
        &mut self.sheets[0]
    }

    fn to_data_info(&self) -> DataInfo {
        let sheet = self.primary();
        let mut columns = Vec::with_capacity(sheet.headers.len());
        let mut pii_columns = Vec::new();

        for (ci, name) in sheet.headers.iter().enumerate() {
            let mut null_count = 0usize;
            let mut sample: Option<String> = None;
            let mut int_count = 0usize;
            let mut num_count = 0usize;
            let mut bool_count = 0usize;
            let mut email_count = 0usize;
            let mut phone_count = 0usize;
            let mut ip_count = 0usize;
            let mut date_count = 0usize;
            let mut non_empty = 0usize;
            let mut has_unmasked_pii = false;

            let name_sensitive = is_sensitive_col_name(name);

            for row in &sheet.rows {
                let cell = row.get(ci).map_or("", String::as_str).trim();
                if cell.is_empty() || cell.eq_ignore_ascii_case("null") {
                    null_count += 1;
                    continue;
                }
                non_empty += 1;
                if sample.is_none() {
                    let s: String = cell.chars().take(48).collect();
                    sample = Some(s);
                }
                if cell.parse::<i64>().is_ok() {
                    int_count += 1;
                    num_count += 1;
                } else if cell.parse::<f64>().is_ok_and(f64::is_finite) {
                    num_count += 1;
                } else if cell.eq_ignore_ascii_case("true") || cell.eq_ignore_ascii_case("false") {
                    bool_count += 1;
                } else if looks_like_email(cell) {
                    email_count += 1;
                    if !is_masked_value(cell) {
                        has_unmasked_pii = true;
                    }
                } else if looks_like_ipv4(cell) {
                    ip_count += 1;
                    if !is_masked_value(cell) {
                        has_unmasked_pii = true;
                    }
                } else if looks_like_ssn(cell) || looks_like_secret_token(cell) {
                    if !is_masked_value(cell) {
                        has_unmasked_pii = true;
                    }
                } else if looks_like_phone(cell) {
                    phone_count += 1;
                    if !is_masked_value(cell) {
                        has_unmasked_pii = true;
                    }
                } else if looks_like_iso_date(cell) {
                    date_count += 1;
                }
                if name_sensitive && !is_masked_value(cell) {
                    has_unmasked_pii = true;
                }
            }

            let data_type = if non_empty == 0 {
                "empty"
            } else if email_count * 2 >= non_empty {
                "email"
            } else if phone_count * 2 >= non_empty {
                "phone"
            } else if ip_count * 2 >= non_empty {
                "ip"
            } else if int_count == non_empty {
                "integer"
            } else if num_count == non_empty {
                "number"
            } else if bool_count == non_empty {
                "boolean"
            } else if date_count * 2 >= non_empty {
                "date"
            } else {
                "string"
            };

            if has_unmasked_pii {
                pii_columns.push(name.clone());
            }

            columns.push(DataColumnInfo {
                name: name.clone(),
                data_type: data_type.to_owned(),
                null_count,
                sample,
            });
        }

        let preview_rows: Vec<Vec<String>> = sheet
            .rows
            .iter()
            .take(5)
            .map(|r| r.iter().take(12).map(|c| c.chars().take(40).collect()).collect())
            .collect();

        DataInfo {
            row_count: sheet.rows.len(),
            column_count: sheet.headers.len(),
            sheet_names: self.sheets.iter().map(|s| s.name.clone()).collect(),
            columns,
            pii_columns,
            preview_rows,
        }
    }
}

// ============================================================================
// 1. Public Engine Entry Points (inspect, process, explode)
// ============================================================================

/// Inspects a spreadsheet or structured dataset (`CSV`, `TSV`, `XLSX`, `JSON`, `JSONL`, `YAML`, `TOML`, `XML`, `SQL`).
pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let wb = parse_data(format, bytes)?;
    let data_info = wb.to_data_info();
    let mut info = AssetInspection::new(format, bytes.len());
    info.kind = MediaKind::Data;
    info.width = Some(720);
    info.height = Some(480);
    info.colors = vec![
        "#0f172a".to_owned(),
        "#059669".to_owned(),
        "#f8fafc".to_owned(),
    ];
    let has_wkt = data_info.columns.iter().any(|c| {
        matches!(
            c.name.trim().to_ascii_lowercase().as_str(),
            "wkt" | "geometry" | "geom"
        )
    });
    let has_lat = data_info.columns.iter().any(|c| {
        matches!(
            c.name.trim().to_ascii_lowercase().as_str(),
            "lat" | "latitude" | "y" | "gps_lat"
        )
    });
    let has_lon = data_info.columns.iter().any(|c| {
        matches!(
            c.name.trim().to_ascii_lowercase().as_str(),
            "lon" | "lng" | "long" | "longitude" | "x" | "gps_lon"
        )
    });
    if has_wkt || (has_lat && has_lon) {
        for geo_fmt in [Format::Geojson, Format::Kml, Format::Gpx, Format::Wkt] {
            if !info.export_targets.contains(&geo_fmt) {
                info.export_targets.push(geo_fmt);
            }
        }
    }
    info.data = Some(data_info);
    Ok(info)
}

/// Processes a spreadsheet or structured dataset through data operations and encodes into the target format.
pub(crate) fn process(
    source_format: Format,
    bytes: &[u8],
    target_format: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut wb = parse_data(source_format, bytes)?;
    let mut log = Vec::new();

    for op in ops {
        match op {
            Operation::DataSelectColumns { columns } => {
                apply_select_columns(wb.primary_mut(), columns);
                log.push(format!("data-select-columns ({} cols)", wb.primary().headers.len()));
            }
            Operation::DataFilter { column, cmp, value } => {
                let before = wb.primary().rows.len();
                apply_filter(wb.primary_mut(), column, cmp, value);
                let after = wb.primary().rows.len();
                log.push(format!("data-filter `{column}` {cmp} `{value}` ({before} -> {after} rows)"));
            }
            Operation::DataSort { column, descending } => {
                apply_sort(wb.primary_mut(), column, *descending);
                let dir = if *descending { "desc" } else { "asc" };
                log.push(format!("data-sort `{column}` ({dir})"));
            }
            Operation::DataDedupe { columns } => {
                let before = wb.primary().rows.len();
                apply_dedupe(wb.primary_mut(), columns.as_deref());
                let after = wb.primary().rows.len();
                log.push(format!("data-dedupe ({before} -> {after} rows)"));
            }
            Operation::DataLimit { offset, limit } => {
                let before = wb.primary().rows.len();
                let sheet = wb.primary_mut();
                let start = (*offset).min(sheet.rows.len());
                let end = start.saturating_add(*limit).min(sheet.rows.len());
                sheet.rows = sheet.rows[start..end].to_vec();
                log.push(format!("data-limit ({start}..{end} of {before} rows)"));
            }
            Operation::DataMaskPii { columns } => {
                let masked = apply_mask_pii(wb.primary_mut(), columns.as_deref());
                log.push(format!("data-mask-pii ({masked} cells redacted)"));
            }
            Operation::StripMetadata | Operation::DocStripMetadata | Operation::StripGps => {
                let masked = apply_mask_pii(wb.primary_mut(), None);
                log.push(format!("data-mask-pii ({masked} cells redacted)"));
            }
            Operation::Optimize => {
                let before = wb.primary().rows.len();
                wb.primary_mut()
                    .rows
                    .retain(|r| r.iter().any(|c| !c.trim().is_empty()));
                let after = wb.primary().rows.len();
                if after < before {
                    log.push(format!("optimize (removed {} blank rows)", before - after));
                }
            }
            _ => {}
        }
    }

    let out = match target_format {
        Format::Csv => encode_delimited(wb.primary(), ',').into_bytes(),
        Format::Tsv => encode_delimited(wb.primary(), '\t').into_bytes(),
        Format::Xlsx => encode_xlsx(&wb),
        Format::JsonData => encode_json_data(wb.primary()).into_bytes(),
        Format::Jsonl => encode_jsonl(wb.primary()).into_bytes(),
        Format::Yaml => encode_yaml_data(wb.primary())?.into_bytes(),
        Format::Toml => encode_toml_data(wb.primary()).into_bytes(),
        Format::XmlData => encode_xml_data(wb.primary()).into_bytes(),
        Format::Sql => encode_sql_data(wb.primary()).into_bytes(),
        Format::Markdown => encode_markdown_table(wb.primary()).into_bytes(),
        Format::Html => encode_html_table(wb.primary()).into_bytes(),
        Format::Ascii => encode_ascii_table(wb.primary()).into_bytes(),
        Format::Pdf => encode_pdf_table(&wb),
        Format::Svg => render_table_svg(&wb, source_format).into_bytes(),
        Format::Png | Format::Webp | Format::Jpeg => {
            let img = render_table_raster(&wb, source_format);
            raster::encode_rgba(&img, target_format, quality)?
        }
        other => {
            return Err(Error::UnsupportedConversion {
                from: source_format.to_string(),
                to: other.to_string(),
            });
        }
    };

    if source_format != target_format {
        log.push(format!("convert {source_format} -> {target_format}"));
    } else if log.is_empty() {
        log.push(format!("re-encode {target_format}"));
    }
    Ok((out, log))
}

/// Merges one or more datasets (`CSV`, `TSV`, `XLSX`, `JSON`, `JSONL`, `YAML`, `TOML`, `XML`, `SQL`)
/// into a single multi-sheet Excel `.xlsx` workbook in pure Rust.
///
/// # Errors
///
/// Returns an error if `inputs` is empty or any input cannot be detected or parsed as a dataset.
pub fn merge_data_to_xlsx(inputs: &[(&[u8], Option<&Path>)]) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::InvalidRecipe {
            detail: "merge_data_to_xlsx requires at least one input dataset".to_owned(),
        });
    }
    let mut sheets: Vec<DataSheet> = Vec::new();
    let mut used_names: HashSet<String> = HashSet::new();

    for (idx, (bytes, hint)) in inputs.iter().enumerate() {
        let format = Format::detect(*hint, bytes)?;
        if !format.is_data() {
            return Err(Error::InvalidRecipe {
                detail: format!("cannot merge non-data format `{format}` into XLSX workbook"),
            });
        }
        let wb = parse_data(format, bytes)?;
        let stem = hint
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let single_sheet = wb.sheets.len() == 1;
        for (si, mut sheet) in wb.sheets.into_iter().enumerate() {
            let base = if single_sheet
                && let Some(st) = stem
            {
                st.to_owned()
            } else if sheet.name.trim().is_empty() || sheet.name == "Sheet1" {
                stem.map_or_else(|| format!("Sheet{}", idx + si + 1), ToOwned::to_owned)
            } else {
                sheet.name.clone()
            };
            let cleaned: String = base
                .chars()
                .filter(|c| !matches!(c, ':' | '\\' | '/' | '?' | '*' | '[' | ']'))
                .take(28)
                .collect();
            let root = if cleaned.trim().is_empty() {
                format!("Sheet{}", sheets.len() + 1)
            } else {
                cleaned
            };
            let mut candidate = root.clone();
            let mut suffix = 2usize;
            while !used_names.insert(candidate.to_ascii_lowercase()) {
                let root_trunc: String = root.chars().take(24).collect();
                candidate = format!("{root_trunc}_{suffix}");
                suffix += 1;
            }
            sheet.name = candidate;
            sheets.push(sheet);
            if sheets.len() >= 64 {
                break;
            }
        }
        if sheets.len() >= 64 {
            break;
        }
    }

    if sheets.is_empty() {
        return Err(Error::codec("xlsx", "no sheets produced during merge"));
    }
    Ok(encode_xlsx(&DataWorkbook { sheets }))
}

/// Explodes a workbook or dataset into per-sheet CSVs, JSON schema, and Markdown summary.
pub(crate) fn explode_data(
    format: Format,
    bytes: &[u8],
    stem: &str,
) -> Result<Vec<BundleEntry>> {
    let wb = parse_data(format, bytes)?;
    let info = wb.to_data_info();
    let mut entries = Vec::new();

    for (idx, sheet) in wb.sheets.iter().enumerate() {
        let safe_name: String = sheet
            .name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        let slug = if safe_name.trim_matches('_').is_empty() {
            format!("sheet_{:02}", idx + 1)
        } else {
            safe_name
        };
        entries.push(BundleEntry {
            path: format!("{stem}/sheets/{slug}.csv"),
            input_bytes: bytes.len(),
            bytes: encode_delimited(sheet, ',').into_bytes(),
            format: "csv".to_owned(),
        });
    }

    let schema_json = serde_json::to_vec_pretty(&info)
        .map_err(|e| Error::codec(format.extension(), e.to_string()))?;
    entries.push(BundleEntry {
        path: format!("{stem}/schema.json"),
        input_bytes: bytes.len(),
        bytes: schema_json,
        format: "jsondata".to_owned(),
    });
    entries.push(BundleEntry {
        path: format!("{stem}/table.md"),
        input_bytes: bytes.len(),
        bytes: encode_markdown_table(wb.primary()).into_bytes(),
        format: "markdown".to_owned(),
    });
    Ok(entries)
}

// ============================================================================
// 2. Data Operations (select, filter, sort, dedupe, mask-pii)
// ============================================================================

fn apply_select_columns(sheet: &mut DataSheet, columns: &[String]) {
    if columns.is_empty() {
        return;
    }
    let indices: Vec<usize> = columns
        .iter()
        .filter_map(|name| sheet.find_col(name))
        .collect();
    if indices.is_empty() {
        return;
    }
    sheet.headers = indices.iter().map(|&i| sheet.headers[i].clone()).collect();
    for row in &mut sheet.rows {
        let next: Vec<String> = indices
            .iter()
            .map(|&i| row.get(i).cloned().unwrap_or_default())
            .collect();
        *row = next;
    }
}

fn apply_filter(sheet: &mut DataSheet, column: &str, op: &str, value: &str) {
    let Some(ci) = sheet.find_col(column) else {
        return;
    };
    let cmp = op.trim().to_ascii_lowercase();
    let needle = value.trim();
    let needle_lower = needle.to_ascii_lowercase();
    let needle_num = needle.parse::<f64>().ok().filter(|v| v.is_finite());

    sheet.rows.retain(|row| {
        let cell = row.get(ci).map_or("", String::as_str).trim();
        let cell_lower = cell.to_ascii_lowercase();
        let cell_num = cell.parse::<f64>().ok().filter(|v| v.is_finite());

        match cmp.as_str() {
            "neq" | "!=" => {
                if let (Some(a), Some(b)) = (cell_num, needle_num) {
                    (a - b).abs() > f64::EPSILON
                } else {
                    cell_lower != needle_lower
                }
            }
            "contains" => cell_lower.contains(&needle_lower),
            "starts_with" | "startswith" => cell_lower.starts_with(&needle_lower),
            "gt" | ">" => match (cell_num, needle_num) {
                (Some(a), Some(b)) => a > b,
                _ => cell_lower > needle_lower,
            },
            "gte" | ">=" => match (cell_num, needle_num) {
                (Some(a), Some(b)) => a >= b,
                _ => cell_lower >= needle_lower,
            },
            "lt" | "<" => match (cell_num, needle_num) {
                (Some(a), Some(b)) => a < b,
                _ => cell_lower < needle_lower,
            },
            "lte" | "<=" => match (cell_num, needle_num) {
                (Some(a), Some(b)) => a <= b,
                _ => cell_lower <= needle_lower,
            },
            "non_empty" | "nonempty" => !cell.is_empty(),
            _ => {
                if let (Some(a), Some(b)) = (cell_num, needle_num) {
                    (a - b).abs() <= f64::EPSILON
                } else {
                    cell_lower == needle_lower
                }
            }
        }
    });
}

fn apply_sort(sheet: &mut DataSheet, column: &str, descending: bool) {
    let Some(ci) = sheet.find_col(column) else {
        return;
    };
    sheet.rows.sort_by(|a, b| {
        let sa = a.get(ci).map_or("", String::as_str).trim();
        let sb = b.get(ci).map_or("", String::as_str).trim();
        let ord = match (
            sa.parse::<f64>().ok().filter(|v| v.is_finite()),
            sb.parse::<f64>().ok().filter(|v| v.is_finite()),
        ) {
            (Some(na), Some(nb)) => na.total_cmp(&nb),
            _ => sa.to_ascii_lowercase().cmp(&sb.to_ascii_lowercase()),
        };
        if descending { ord.reverse() } else { ord }
    });
}

fn apply_dedupe(sheet: &mut DataSheet, columns: Option<&[String]>) {
    let key_indices: Vec<usize> = match columns {
        Some(cols) if !cols.is_empty() => {
            let found: Vec<usize> = cols.iter().filter_map(|c| sheet.find_col(c)).collect();
            if found.is_empty() {
                (0..sheet.headers.len()).collect()
            } else {
                found
            }
        }
        _ => (0..sheet.headers.len()).collect(),
    };
    let mut seen: HashSet<Vec<String>> = HashSet::new();
    sheet.rows.retain(|row| {
        let key: Vec<String> = key_indices
            .iter()
            .map(|&i| row.get(i).cloned().unwrap_or_default())
            .collect();
        seen.insert(key)
    });
}

fn apply_mask_pii(sheet: &mut DataSheet, columns: Option<&[String]>) -> usize {
    let explicit: Option<HashSet<usize>> = columns.filter(|c| !c.is_empty()).map(|cols| {
        cols.iter()
            .filter_map(|c| sheet.find_col(c))
            .collect::<HashSet<_>>()
    });
    let mut masked_cells = 0usize;
    for (ci, header) in sheet.headers.iter().enumerate() {
        let force_col = explicit.as_ref().map_or_else(
            || is_sensitive_col_name(header),
            |set| set.contains(&ci),
        );
        for row in &mut sheet.rows {
            let Some(cell) = row.get_mut(ci) else {
                continue;
            };
            let trimmed = cell.trim();
            if trimmed.is_empty() || is_masked_value(trimmed) {
                continue;
            }
            if let Some(redacted) = redact_pii_cell(trimmed, force_col) {
                *cell = redacted;
                masked_cells += 1;
            }
        }
    }
    masked_cells
}

fn is_sensitive_col_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "email"
            | "e-mail"
            | "phone"
            | "mobile"
            | "tel"
            | "telephone"
            | "ssn"
            | "social_security"
            | "password"
            | "passwd"
            | "secret"
            | "token"
            | "api_key"
            | "apikey"
            | "credit_card"
            | "card_number"
            | "ip"
            | "ip_address"
            | "ipaddress"
    ) {
        return true;
    }
    // Split on non-alphanumeric delimiters and camelCase boundaries so words like
    // `description`, `ship_date`, `hotel`, or `zip_code` never false-positive on `ip`/`tel`.
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in name.chars() {
        if !ch.is_ascii_alphanumeric() {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
        } else if ch.is_ascii_uppercase() && !cur.is_empty() {
            tokens.push(std::mem::take(&mut cur));
            cur.push(ch.to_ascii_lowercase());
        } else {
            cur.push(ch.to_ascii_lowercase());
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "email"
                | "phone"
                | "mobile"
                | "tel"
                | "telephone"
                | "ssn"
                | "password"
                | "passwd"
                | "secret"
                | "token"
                | "apikey"
                | "ip"
                | "ipv4"
                | "ipv6"
        )
    })
}

fn is_masked_value(s: &str) -> bool {
    s.contains("***") || s == "[REDACTED]" || s.contains(".*.*")
}

fn redact_pii_cell(val: &str, force_col: bool) -> Option<String> {
    if looks_like_email(val) {
        if let Some((local, domain)) = val.split_once('@') {
            let first = local.chars().next().unwrap_or('*');
            return Some(format!("{first}***@{domain}"));
        }
    }
    if looks_like_ssn(val) {
        let digits: String = val.chars().filter(char::is_ascii_digit).collect();
        let tail = &digits[digits.len().saturating_sub(4)..];
        return Some(format!("***-**-{tail}"));
    }
    if looks_like_ipv4(val) {
        let parts: Vec<&str> = val.split('.').collect();
        if parts.len() == 4 {
            return Some(format!("{}.{}.*.*", parts[0], parts[1]));
        }
    }
    if looks_like_phone(val) {
        let digits: String = val.chars().filter(char::is_ascii_digit).collect();
        let tail = &digits[digits.len().saturating_sub(4)..];
        return Some(format!("***-***-{tail}"));
    }
    if looks_like_secret_token(val) || force_col {
        return Some("[REDACTED]".to_owned());
    }
    None
}

fn looks_like_email(s: &str) -> bool {
    let Some((local, domain)) = s.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !local.contains(char::is_whitespace)
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains(char::is_whitespace)
}

fn looks_like_ssn(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 11
        && b[3] == b'-'
        && b[6] == b'-'
        && b[0..3].iter().all(u8::is_ascii_digit)
        && b[4..6].iter().all(u8::is_ascii_digit)
        && b[7..11].iter().all(u8::is_ascii_digit)
}

fn looks_like_ipv4(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 4 && parts.iter().all(|p| p.parse::<u8>().is_ok())
}

fn looks_like_phone(s: &str) -> bool {
    let mut digits = 0usize;
    let mut has_sep = false;
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            digits += 1;
        } else if matches!(ch, '-' | ' ' | '(' | ')' | '+' | '.') {
            has_sep = true;
        } else {
            return false;
        }
    }
    has_sep && (7..=15).contains(&digits) && !looks_like_iso_date(s)
}

fn looks_like_secret_token(s: &str) -> bool {
    s.len() >= 16
        && (s.starts_with("sk_")
            || s.starts_with("pk_")
            || s.starts_with("ghp_")
            || s.starts_with("AKIA")
            || s.starts_with("Bearer "))
}

fn looks_like_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[0..4].iter().all(u8::is_ascii_digit)
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[8..10].iter().all(u8::is_ascii_digit)
}

// ============================================================================
// 3. Parsers (CSV, TSV, XLSX, JSON, JSONL, YAML, TOML, XML, SQL)
// ============================================================================

fn parse_data(format: Format, bytes: &[u8]) -> Result<DataWorkbook> {
    if bytes.is_empty() {
        return Err(Error::codec(format.extension(), "empty data payload"));
    }
    match format {
        Format::Csv => parse_delimited(bytes, ','),
        Format::Tsv => parse_delimited(bytes, '\t'),
        Format::Xlsx => parse_xlsx(bytes),
        Format::JsonData => parse_json_data(bytes),
        Format::Jsonl => parse_jsonl(bytes),
        Format::Yaml => parse_yaml_data(bytes),
        Format::Toml => parse_toml_data(bytes),
        Format::XmlData => parse_xml_data(bytes),
        Format::Sql => parse_sql_data(bytes),
        other => Err(Error::codec(
            other.extension(),
            format!("format `{other}` is not handled by data engine"),
        )),
    }
}

fn parse_delimited(bytes: &[u8], delim: char) -> Result<DataWorkbook> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec("csv", format!("invalid UTF-8: {e}")))?
        .trim_start_matches('\u{feff}');

    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_field = String::new();
    let mut in_quotes = false;
    let mut has_field_syntax = false;
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur_field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cur_field.push(ch);
            }
        } else if ch == '"' && cur_field.is_empty() {
            in_quotes = true;
            has_field_syntax = true;
        } else if ch == delim {
            has_field_syntax = true;
            if cur_row.len() < MAX_DATA_COLS {
                cur_row.push(std::mem::take(&mut cur_field));
            } else {
                cur_field.clear();
            }
        } else if ch == '\r' || ch == '\n' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            if cur_row.len() < MAX_DATA_COLS {
                cur_row.push(std::mem::take(&mut cur_field));
            } else {
                cur_field.clear();
            }
            // The first nonblank record supplies the headers. Delimiters or quotes
            // distinguish empty records from blank lines in the data that follows.
            if (has_field_syntax && !rows.is_empty())
                || cur_row.iter().any(|c| !c.trim().is_empty())
            {
                rows.push(std::mem::take(&mut cur_row));
                if rows.len() > MAX_DATA_ROWS {
                    break;
                }
            } else {
                cur_row.clear();
            }
            has_field_syntax = false;
        } else {
            cur_field.push(ch);
        }
    }

    if (has_field_syntax || !cur_field.is_empty()) && rows.len() < MAX_DATA_ROWS + 1 {
        if cur_row.len() < MAX_DATA_COLS {
            cur_row.push(cur_field);
        }
        if (has_field_syntax && !rows.is_empty()) || cur_row.iter().any(|c| !c.trim().is_empty()) {
            rows.push(cur_row);
        }
    }

    if rows.is_empty() {
        return Err(Error::codec("csv", "no rows found in delimited data"));
    }
    let headers = rows.remove(0);
    Ok(DataWorkbook::single("Sheet1", headers, rows))
}

fn parse_xlsx(bytes: &[u8]) -> Result<DataWorkbook> {
    let entries = read_zip_entries(bytes);
    if entries.is_empty() {
        return Err(Error::codec("xlsx", "invalid or empty XLSX ZIP archive"));
    }
    let shared_strings = entries
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("xl/sharedStrings.xml"))
        .map(|(_, d)| parse_xlsx_shared_strings(d))
        .unwrap_or_default();

    let sheet_names = entries
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("xl/workbook.xml"))
        .map(|(_, d)| parse_xlsx_sheet_names(d))
        .unwrap_or_default();

    let mut worksheet_entries: Vec<(usize, String, &[u8])> = entries
        .iter()
        .filter_map(|(name, data)| {
            let lower = name.to_ascii_lowercase();
            if lower.starts_with("xl/worksheets/sheet")
                && std::path::Path::new(&lower)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
            {
                let num_str = lower
                    .trim_start_matches("xl/worksheets/sheet")
                    .trim_end_matches(".xml");
                let num = num_str.parse::<usize>().unwrap_or(999);
                Some((num, name.clone(), data.as_slice()))
            } else {
                None
            }
        })
        .collect();
    worksheet_entries.sort_by_key(|(num, _, _)| *num);

    if worksheet_entries.is_empty() {
        return Err(Error::codec("xlsx", "missing xl/worksheets/sheet*.xml"));
    }

    let mut sheets = Vec::new();
    for (idx, (_, _, xml_bytes)) in worksheet_entries.into_iter().enumerate() {
        let sheet_name = sheet_names
            .get(idx)
            .cloned()
            .unwrap_or_else(|| format!("Sheet{}", idx + 1));
        let mut all_rows = parse_xlsx_worksheet(xml_bytes, &shared_strings);
        if all_rows.is_empty() {
            continue;
        }
        let headers = all_rows.remove(0);
        let mut s = DataSheet {
            name: sheet_name,
            headers,
            rows: all_rows,
        };
        s.normalize();
        sheets.push(s);
    }

    if sheets.is_empty() {
        return Err(Error::codec("xlsx", "no readable rows in XLSX workbook"));
    }
    Ok(DataWorkbook { sheets })
}

fn parse_xlsx_shared_strings(xml: &[u8]) -> Vec<String> {
    let mut reader = Reader::from_reader(xml);
    let mut strings = Vec::new();
    let mut in_si = false;
    let mut in_t = false;
    let mut cur = String::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = local_xml_name(e.name().as_ref());
                if name == "si" {
                    in_si = true;
                    cur.clear();
                } else if in_si && name == "t" {
                    in_t = true;
                }
            }
            Ok(Event::Text(e)) if in_si && in_t => {
                if let Ok(t) = e.unescape() {
                    cur.push_str(&t);
                }
            }
            Ok(Event::End(ref e)) => {
                let name = local_xml_name(e.name().as_ref());
                if name == "t" {
                    in_t = false;
                } else if name == "si" {
                    in_si = false;
                    strings.push(std::mem::take(&mut cur));
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    strings
}

fn parse_xlsx_sheet_names(xml: &[u8]) -> Vec<String> {
    let mut reader = Reader::from_reader(xml);
    let mut names = Vec::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e) | Event::Empty(ref e)) => {
                if local_xml_name(e.name().as_ref()) == "sheet" {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == b"name" {
                            names.push(String::from_utf8_lossy(&attr.value).into_owned());
                        }
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    names
}

fn parse_xlsx_worksheet(xml: &[u8], shared_strings: &[String]) -> Vec<Vec<String>> {
    let mut reader = Reader::from_reader(xml);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cell_type = String::new();
    let mut cell_col: Option<usize> = None;
    let mut in_val = false;
    let mut in_t = false;
    let mut cell_text = String::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = local_xml_name(e.name().as_ref());
                if name == "row" {
                    cur_row.clear();
                } else if name == "c" {
                    cell_type.clear();
                    cell_col = None;
                    cell_text.clear();
                    for attr in e.attributes().flatten() {
                        match attr.key.as_ref() {
                            b"t" => {
                                cell_type = String::from_utf8_lossy(&attr.value).into_owned();
                            }
                            b"r" => {
                                let r_str = String::from_utf8_lossy(&attr.value);
                                cell_col = parse_col_ref(&r_str);
                            }
                            _ => {}
                        }
                    }
                } else if name == "v" {
                    in_val = true;
                } else if name == "t" {
                    in_t = true;
                }
            }
            Ok(Event::Empty(ref e)) => {
                if local_xml_name(e.name().as_ref()) == "c" {
                    let mut empty_col = None;
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == b"r" {
                            let r_str = String::from_utf8_lossy(&attr.value);
                            empty_col = parse_col_ref(&r_str);
                        }
                    }
                    let target_col = empty_col.unwrap_or(cur_row.len()).min(MAX_DATA_COLS - 1);
                    if cur_row.len() <= target_col {
                        cur_row.resize(target_col + 1, String::new());
                    }
                }
            }
            Ok(Event::Text(e)) if in_val || in_t => {
                if let Ok(t) = e.unescape() {
                    cell_text.push_str(&t);
                }
            }
            Ok(Event::End(ref e)) => {
                let name = local_xml_name(e.name().as_ref());
                if name == "v" {
                    in_val = false;
                } else if name == "t" {
                    in_t = false;
                } else if name == "c" {
                    let resolved = if cell_type == "s" {
                        cell_text
                            .trim()
                            .parse::<usize>()
                            .ok()
                            .and_then(|idx| shared_strings.get(idx))
                            .cloned()
                            .unwrap_or_default()
                    } else if cell_type == "b" {
                        if cell_text.trim() == "1" {
                            "true".to_owned()
                        } else {
                            "false".to_owned()
                        }
                    } else {
                        std::mem::take(&mut cell_text)
                    };
                    let target_col = cell_col.unwrap_or(cur_row.len()).min(MAX_DATA_COLS - 1);
                    if cur_row.len() <= target_col {
                        cur_row.resize(target_col + 1, String::new());
                    }
                    cur_row[target_col] = resolved;
                } else if name == "row" {
                    if cur_row.iter().any(|c| !c.trim().is_empty()) {
                        rows.push(std::mem::take(&mut cur_row));
                        if rows.len() > MAX_DATA_ROWS {
                            break;
                        }
                    } else {
                        cur_row.clear();
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    rows
}

fn parse_col_ref(r: &str) -> Option<usize> {
    let mut col = 0usize;
    let mut seen = false;
    for b in r.bytes() {
        if b.is_ascii_alphabetic() {
            seen = true;
            col = col.checked_mul(26)?.checked_add(usize::from(b.to_ascii_uppercase() - b'A') + 1)?;
        } else {
            break;
        }
    }
    seen.then(|| col.saturating_sub(1))
}

fn col_index_to_letters(mut idx: usize) -> String {
    let mut chars = Vec::new();
    loop {
        let rem = idx % 26;
        chars.push((b'A' + rem as u8) as char);
        if idx < 26 {
            break;
        }
        idx = idx / 26 - 1;
    }
    chars.into_iter().rev().collect()
}

fn parse_json_data(bytes: &[u8]) -> Result<DataWorkbook> {
    let val: Value = serde_json::from_slice(bytes)
        .map_err(|e| Error::codec("jsondata", format!("invalid JSON: {e}")))?;
    json_value_to_workbook(&val, "jsondata")
}

fn parse_yaml_data(bytes: &[u8]) -> Result<DataWorkbook> {
    let val: Value = serde_yaml::from_slice(bytes)
        .map_err(|e| Error::codec("yaml", format!("invalid YAML: {e}")))?;
    json_value_to_workbook(&val, "yaml")
}

fn json_value_to_workbook(val: &Value, fmt: &'static str) -> Result<DataWorkbook> {
    match val {
        Value::Array(items) => json_array_to_workbook("Sheet1", items, fmt),
        Value::Object(map) => {
            // If object wraps a primary array (e.g. `{ "rows": [...] }` or `{ "users": [...] }`), unwrap it!
            if let Some((k, Value::Array(arr))) =
                map.iter().find(|(_, v)| matches!(v, Value::Array(a) if !a.is_empty()))
            {
                return json_array_to_workbook(k, arr, fmt);
            }
            // Otherwise treat flat key/value object as a single-row record
            let headers: Vec<String> = map.keys().take(MAX_DATA_COLS).cloned().collect();
            let row: Vec<String> = headers
                .iter()
                .map(|k| json_scalar_to_string(map.get(k).unwrap_or(&Value::Null)))
                .collect();
            Ok(DataWorkbook::single("Sheet1", headers, vec![row]))
        }
        _ => Err(Error::codec(fmt, "expected JSON/YAML array or object")),
    }
}

fn json_array_to_workbook(name: &str, items: &[Value], fmt: &'static str) -> Result<DataWorkbook> {
    if items.is_empty() {
        return Err(Error::codec(fmt, "empty data array"));
    }
    // Case A: Array of objects
    if items.iter().any(Value::is_object) {
        let mut headers: Vec<String> = Vec::new();
        for item in items.iter().take(MAX_DATA_ROWS) {
            if let Value::Object(obj) = item {
                for k in obj.keys() {
                    if headers.len() < MAX_DATA_COLS && !headers.contains(k) {
                        headers.push(k.clone());
                    }
                }
            }
        }
        let mut rows = Vec::with_capacity(items.len().min(MAX_DATA_ROWS));
        for item in items.iter().take(MAX_DATA_ROWS) {
            if let Value::Object(obj) = item {
                rows.push(
                    headers
                        .iter()
                        .map(|h| json_scalar_to_string(obj.get(h).unwrap_or(&Value::Null)))
                        .collect(),
                );
            }
        }
        return Ok(DataWorkbook::single(name, headers, rows));
    }
    // Case B: Array of arrays (first row headers)
    if let Some(Value::Array(first)) = items.first() {
        let headers: Vec<String> = first
            .iter()
            .take(MAX_DATA_COLS)
            .map(json_scalar_to_string)
            .collect();
        let rows: Vec<Vec<String>> = items
            .iter()
            .skip(1)
            .take(MAX_DATA_ROWS)
            .filter_map(Value::as_array)
            .map(|r| r.iter().take(MAX_DATA_COLS).map(json_scalar_to_string).collect())
            .collect();
        return Ok(DataWorkbook::single(name, headers, rows));
    }
    // Case C: Array of scalars
    let rows: Vec<Vec<String>> = items
        .iter()
        .take(MAX_DATA_ROWS)
        .map(|v| vec![json_scalar_to_string(v)])
        .collect();
    Ok(DataWorkbook::single(name, vec!["value".to_owned()], rows))
}

fn json_scalar_to_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn parse_jsonl(bytes: &[u8]) -> Result<DataWorkbook> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec("jsonl", format!("invalid UTF-8: {e}")))?
        .trim_start_matches('\u{feff}');
    let mut vals = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let val: Value = serde_json::from_str(trimmed)
            .map_err(|e| Error::codec("jsonl", format!("invalid JSONL line: {e}")))?;
        vals.push(val);
        if vals.len() >= MAX_DATA_ROWS {
            break;
        }
    }
    if vals.is_empty() {
        return Err(Error::codec("jsonl", "no JSONL records found"));
    }
    json_array_to_workbook("records", &vals, "jsonl")
}

fn parse_toml_data(bytes: &[u8]) -> Result<DataWorkbook> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec("toml", format!("invalid UTF-8: {e}")))?
        .trim_start_matches('\u{feff}');

    // Preserve exact column insertion order across `[[table]]` records instead of sorting keys.
    let mut records: Vec<Vec<(String, String)>> = Vec::new();
    let mut current: Option<Vec<(String, String)>> = None;
    let mut root_kv: Vec<(String, String)> = Vec::new();
    let mut sheet_name = "records".to_owned();
    let mut in_array_table = false;
    let mut table_prefix = String::new();

    for raw_line in text.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("[[") && line.ends_with("]]") {
            if let Some(rec) = current.take() {
                records.push(rec);
                if records.len() >= MAX_DATA_ROWS {
                    break;
                }
            }
            let name = line[2..line.len() - 2].trim();
            if !name.is_empty() {
                name.clone_into(&mut sheet_name);
            }
            current = Some(Vec::new());
            in_array_table = true;
            table_prefix.clear();
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if let Some(rec) = current.take() {
                records.push(rec);
            }
            in_array_table = false;
            line[1..line.len() - 1].trim().clone_into(&mut table_prefix);
            continue;
        }
        if let Some((raw_k, raw_v)) = line.split_once('=') {
            let key = raw_k.trim().trim_matches('"').trim_matches('\'').to_owned();
            let val = parse_toml_value(raw_v.trim());
            if in_array_table {
                if let Some(rec) = current.as_mut() {
                    if let Some(slot) = rec.iter_mut().find(|(k, _)| k == &key) {
                        slot.1 = val;
                    } else {
                        rec.push((key, val));
                    }
                }
            } else {
                let full_k = if table_prefix.is_empty() {
                    key
                } else {
                    format!("{table_prefix}.{key}")
                };
                if let Some(slot) = root_kv.iter_mut().find(|(k, _)| k == &full_k) {
                    slot.1 = val;
                } else {
                    root_kv.push((full_k, val));
                }
            }
        }
    }
    if let Some(rec) = current.take() {
        records.push(rec);
    }

    if !records.is_empty() {
        let mut headers = Vec::new();
        for rec in &records {
            for (k, _) in rec {
                if headers.len() < MAX_DATA_COLS && !headers.contains(k) {
                    headers.push(k.clone());
                }
            }
        }
        let rows: Vec<Vec<String>> = records
            .iter()
            .map(|r| {
                headers
                    .iter()
                    .map(|h| {
                        r.iter()
                            .find(|(k, _)| k == h)
                            .map_or_else(String::new, |(_, v)| v.clone())
                    })
                    .collect()
            })
            .collect();
        return Ok(DataWorkbook::single(&sheet_name, headers, rows));
    }

    if root_kv.is_empty() {
        return Err(Error::codec("toml", "no key/value entries or tables found in TOML"));
    }
    let rows: Vec<Vec<String>> = root_kv.into_iter().map(|(k, v)| vec![k, v]).collect();
    Ok(DataWorkbook::single(
        "config",
        vec!["key".to_owned(), "value".to_owned()],
        rows,
    ))
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut esc = false;
    for (idx, ch) in line.char_indices() {
        if esc {
            esc = false;
            continue;
        }
        if in_double {
            if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else if ch == '"' {
            in_double = true;
        } else if ch == '\'' {
            in_single = true;
        } else if ch == '#' {
            return &line[..idx];
        }
    }
    line
}

fn parse_toml_value(raw: &str) -> String {
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        let inner = &raw[1..raw.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => out.push(other),
                    None => {}
                }
            } else {
                out.push(c);
            }
        }
        return out;
    }
    if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        return raw[1..raw.len() - 1].to_owned();
    }
    raw.to_owned()
}

fn parse_xml_data(bytes: &[u8]) -> Result<DataWorkbook> {
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().trim_text(true);
    let mut depth = 0usize;
    let mut records: Vec<Vec<(String, String)>> = Vec::new();
    let mut cur_record: Vec<(String, String)> = Vec::new();
    let mut cur_field: Option<String> = None;
    let mut cur_text = String::new();
    let mut root_name = "rows".to_owned();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                depth += 1;
                let tag = local_xml_name(e.name().as_ref());
                if depth == 1 {
                    root_name = tag;
                } else if depth == 2 {
                    cur_record.clear();
                    for attr in e.attributes().flatten() {
                        let k = local_xml_name(attr.key.as_ref());
                        let v = String::from_utf8_lossy(&attr.value).into_owned();
                        cur_record.push((k, v));
                    }
                } else if depth == 3 {
                    cur_field = Some(tag);
                    cur_text.clear();
                }
            }
            Ok(Event::Empty(ref e)) => {
                let tag = local_xml_name(e.name().as_ref());
                if depth == 1 {
                    // Self-closing row with attributes: `<row a="1" b="2"/>`
                    let mut rec = Vec::new();
                    for attr in e.attributes().flatten() {
                        rec.push((
                            local_xml_name(attr.key.as_ref()),
                            String::from_utf8_lossy(&attr.value).into_owned(),
                        ));
                    }
                    if !rec.is_empty() && records.len() < MAX_DATA_ROWS {
                        records.push(rec);
                    }
                } else if depth == 2 {
                    cur_record.push((tag, String::new()));
                }
            }
            Ok(Event::Text(e)) if depth >= 3 => {
                if let Ok(t) = e.unescape() {
                    cur_text.push_str(&t);
                }
            }
            Ok(Event::End(_)) => {
                if depth == 3 {
                    if let Some(field) = cur_field.take() {
                        cur_record.push((field, std::mem::take(&mut cur_text)));
                    }
                } else if depth == 2 && !cur_record.is_empty() && records.len() < MAX_DATA_ROWS {
                    records.push(std::mem::take(&mut cur_record));
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::codec("xmldata", format!("invalid XML: {e}"))),
            _ => {}
        }
        buf.clear();
    }

    if records.is_empty() {
        return Err(Error::codec("xmldata", "no repeating record elements found in XML"));
    }

    let mut headers = Vec::new();
    for rec in &records {
        for (k, _) in rec {
            if headers.len() < MAX_DATA_COLS && !headers.contains(k) {
                headers.push(k.clone());
            }
        }
    }
    let rows: Vec<Vec<String>> = records
        .iter()
        .map(|rec| {
            headers
                .iter()
                .map(|h| {
                    rec.iter()
                        .find(|(k, _)| k == h)
                        .map_or_else(String::new, |(_, v)| v.clone())
                })
                .collect()
        })
        .collect();
    Ok(DataWorkbook::single(&root_name, headers, rows))
}

fn parse_sql_data(bytes: &[u8]) -> Result<DataWorkbook> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec("sql", format!("invalid UTF-8: {e}")))?
        .trim_start_matches('\u{feff}');

    // Strip full-line `--` comments and collapse statements split across lines cleanly.
    let mut cleaned = String::with_capacity(text.len());
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("--") {
            continue;
        }
        cleaned.push_str(line);
        cleaned.push('\n');
    }

    let mut table_name = "records".to_owned();
    let mut headers: Vec<String> = Vec::new();
    let mut rows: Vec<Vec<String>> = Vec::new();

    for stmt in split_sql_statements(&cleaned) {
        let trimmed = stmt.trim();
        let upper = trimmed.to_ascii_uppercase();
        if !upper.starts_with("INSERT INTO ") {
            continue;
        }
        let rest = &trimmed[12..];
        let Some(open_cols) = rest.find('(') else {
            continue;
        };
        let tname = rest[..open_cols]
            .trim()
            .trim_matches('"')
            .trim_matches('`');
        if !tname.is_empty() {
            tname.clone_into(&mut table_name);
        }
        let Some(close_cols_rel) = rest[open_cols + 1..].find(')') else {
            continue;
        };
        let cols_slice = &rest[open_cols + 1..open_cols + 1 + close_cols_rel];
        if headers.is_empty() {
            headers = cols_slice
                .split(',')
                .map(|c| c.trim().trim_matches('"').trim_matches('`').to_owned())
                .filter(|c| !c.is_empty())
                .take(MAX_DATA_COLS)
                .collect();
        }
        let after_cols = &rest[open_cols + 1 + close_cols_rel + 1..];
        let after_upper = after_cols.to_ascii_uppercase();
        let Some(vals_idx) = after_upper.find("VALUES") else {
            continue;
        };
        let vals_part = &after_cols[vals_idx + 6..];
        for tuple in extract_sql_tuples(vals_part) {
            let parsed_vals = parse_sql_value_list(tuple);
            if !parsed_vals.is_empty() && rows.len() < MAX_DATA_ROWS {
                rows.push(parsed_vals);
            }
        }
    }

    if headers.is_empty() || rows.is_empty() {
        return Err(Error::codec("sql", "no INSERT INTO ... VALUES (...) rows found"));
    }
    Ok(DataWorkbook::single(&table_name, headers, rows))
}

fn split_sql_statements(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut in_sq = false;
    let mut chars = s.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if in_sq {
            if ch == '\'' {
                if chars.peek().is_some_and(|(_, next)| *next == '\'') {
                    chars.next();
                } else {
                    in_sq = false;
                }
            }
        } else if ch == '\'' {
            in_sq = true;
        } else if ch == ';' {
            out.push(&s[start..idx]);
            start = idx + 1;
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

fn extract_sql_tuples(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut in_sq = false;
    let mut depth = 0usize;
    let mut tuple_start = 0usize;
    let mut chars = s.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if in_sq {
            if ch == '\'' {
                if chars.peek().is_some_and(|(_, next)| *next == '\'') {
                    chars.next();
                } else {
                    in_sq = false;
                }
            }
        } else if ch == '\'' {
            in_sq = true;
        } else if ch == '(' {
            if depth == 0 {
                tuple_start = idx + 1;
            }
            depth += 1;
        } else if ch == ')' && depth > 0 {
            depth -= 1;
            if depth == 0 && idx >= tuple_start {
                out.push(&s[tuple_start..idx]);
            }
        }
    }
    out
}

fn parse_sql_value_list(s: &str) -> Vec<String> {
    let mut vals = Vec::new();
    let mut cur = String::new();
    let mut in_sq = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if in_sq {
            if c == '\'' {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                    cur.push('\'');
                } else {
                    in_sq = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '\'' {
            in_sq = true;
        } else if c == ',' {
            let trimmed = cur.trim();
            vals.push(if trimmed.eq_ignore_ascii_case("NULL") {
                String::new()
            } else {
                trimmed.to_owned()
            });
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    let trimmed = cur.trim();
    if !trimmed.is_empty() || !vals.is_empty() {
        vals.push(if trimmed.eq_ignore_ascii_case("NULL") {
            String::new()
        } else {
            trimmed.to_owned()
        });
    }
    vals
}

// ============================================================================
// 4. Encoders (CSV, TSV, XLSX, JSON, JSONL, YAML, TOML, XML, SQL, MD, HTML, ASCII, PDF, SVG, Raster)
// ============================================================================

fn encode_delimited(sheet: &DataSheet, delim: char) -> String {
    let mut out = String::new();
    write_delimited_row(&mut out, &sheet.headers, delim);
    for row in &sheet.rows {
        write_delimited_row(&mut out, row, delim);
    }
    out
}

fn write_delimited_row(out: &mut String, cells: &[String], delim: char) {
    for (idx, cell) in cells.iter().enumerate() {
        if idx > 0 {
            out.push(delim);
        }
        let needs_quote = (cells.len() == 1 && cell.trim().is_empty())
            || cell.contains(delim)
            || cell.contains('"')
            || cell.contains('\n')
            || cell.contains('\r');
        if needs_quote {
            out.push('"');
            for ch in cell.chars() {
                if ch == '"' {
                    out.push_str("\"\"");
                } else {
                    out.push(ch);
                }
            }
            out.push('"');
        } else {
            out.push_str(cell);
        }
    }
    out.push('\n');
}

fn encode_xlsx(wb: &DataWorkbook) -> Vec<u8> {
    let mut sheet_overrides = String::new();
    let mut workbook_sheets = String::new();
    let mut workbook_rels = String::new();
    let mut worksheet_files: Vec<(String, Vec<u8>)> = Vec::new();

    for (idx, sheet) in wb.sheets.iter().enumerate() {
        let num = idx + 1;
        let safe_name = xml_escape(
            &sheet
                .name
                .chars()
                .filter(|c| !matches!(c, ':' | '\\' | '/' | '?' | '*' | '[' | ']'))
                .take(31)
                .collect::<String>(),
        );
        let title = if safe_name.is_empty() {
            format!("Sheet{num}")
        } else {
            safe_name
        };
        let _ = write!(
            sheet_overrides,
            "<Override PartName=\"/xl/worksheets/sheet{num}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        );
        let _ = write!(
            workbook_sheets,
            "<sheet name=\"{title}\" sheetId=\"{num}\" r:id=\"rId{num}\"/>"
        );
        let _ = write!(
            workbook_rels,
            "<Relationship Id=\"rId{num}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{num}.xml\"/>"
        );

        let mut ws = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
             <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>",
        );
        write_xlsx_row(&mut ws, 1, &sheet.headers, true);
        for (ri, row) in sheet.rows.iter().enumerate() {
            write_xlsx_row(&mut ws, ri + 2, row, false);
        }
        ws.push_str("</sheetData></worksheet>");
        worksheet_files.push((format!("xl/worksheets/sheet{num}.xml"), ws.into_bytes()));
    }

    let content_types = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
         {sheet_overrides}</Types>"
    );
    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
        </Relationships>";
    let workbook = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
         <sheets>{workbook_sheets}</sheets></workbook>"
    );
    let wb_rels = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{workbook_rels}</Relationships>"
    );

    let mut owned: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".to_owned(), content_types.into_bytes()),
        ("_rels/.rels".to_owned(), root_rels.as_bytes().to_vec()),
        ("xl/workbook.xml".to_owned(), workbook.into_bytes()),
        ("xl/_rels/workbook.xml.rels".to_owned(), wb_rels.into_bytes()),
    ];
    owned.extend(worksheet_files);
    let refs: Vec<(String, &[u8])> = owned
        .iter()
        .map(|(n, d)| (n.clone(), d.as_slice()))
        .collect();
    encode_zip_deflated(&refs, false)
}

fn write_xlsx_row(out: &mut String, row_num: usize, cells: &[String], force_string: bool) {
    let _ = write!(out, "<row r=\"{row_num}\">");
    for (ci, cell) in cells.iter().enumerate() {
        let cell_ref = format!("{}{row_num}", col_index_to_letters(ci));
        let trimmed = cell.trim();
        if !force_string && !trimmed.is_empty() && trimmed.parse::<f64>().is_ok_and(f64::is_finite)
        {
            let _ = write!(out, "<c r=\"{cell_ref}\"><v>{trimmed}</v></c>");
        } else {
            let _ = write!(
                out,
                "<c r=\"{cell_ref}\" t=\"inlineStr\"><is><t>{}</t></is></c>",
                xml_escape(cell)
            );
        }
    }
    out.push_str("</row>");
}

fn sheet_to_json_array(sheet: &DataSheet) -> Vec<Value> {
    sheet
        .rows
        .iter()
        .map(|row| {
            let mut obj = Map::new();
            for (ci, h) in sheet.headers.iter().enumerate() {
                let raw = row.get(ci).map_or("", String::as_str);
                obj.insert(h.clone(), string_to_typed_json(raw));
            }
            Value::Object(obj)
        })
        .collect()
}

fn string_to_typed_json(raw: &str) -> Value {
    let t = raw.trim();
    if t.is_empty() {
        return Value::Null;
    }
    if t.eq_ignore_ascii_case("true") {
        return Value::Bool(true);
    }
    if t.eq_ignore_ascii_case("false") {
        return Value::Bool(false);
    }
    if let Ok(i) = t.parse::<i64>() {
        return Value::Number(i.into());
    }
    if let Ok(f) = t.parse::<f64>()
        && f.is_finite()
        && let Some(n) = serde_json::Number::from_f64(f)
    {
        return Value::Number(n);
    }
    Value::String(raw.to_owned())
}

fn encode_json_data(sheet: &DataSheet) -> String {
    let arr = Value::Array(sheet_to_json_array(sheet));
    serde_json::to_string_pretty(&arr).unwrap_or_else(|_| "[]".to_owned())
}

fn encode_jsonl(sheet: &DataSheet) -> String {
    let mut out = String::new();
    for item in sheet_to_json_array(sheet) {
        if let Ok(line) = serde_json::to_string(&item) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

fn encode_yaml_data(sheet: &DataSheet) -> Result<String> {
    let arr = Value::Array(sheet_to_json_array(sheet));
    serde_yaml::to_string(&arr).map_err(|e| Error::codec("yaml", e.to_string()))
}

fn encode_toml_data(sheet: &DataSheet) -> String {
    let mut out = String::new();
    let table_id = sanitize_ident(&sheet.name, "records");
    for row in &sheet.rows {
        let _ = writeln!(out, "[[{table_id}]]");
        for (ci, h) in sheet.headers.iter().enumerate() {
            let key = format_toml_key(h);
            let raw = row.get(ci).map_or("", String::as_str);
            let trimmed = raw.trim();
            if trimmed.parse::<i64>().is_ok()
                || (trimmed.parse::<f64>().is_ok_and(f64::is_finite) && trimmed.contains('.'))
                || trimmed == "true"
                || trimmed == "false"
            {
                let _ = writeln!(out, "{key} = {trimmed}");
            } else {
                let _ = writeln!(out, "{key} = \"{}\"", toml_escape(raw));
            }
        }
        out.push('\n');
    }
    out
}

fn format_toml_key(key: &str) -> String {
    if !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        key.to_owned()
    } else {
        format!("\"{}\"", toml_escape(key))
    }
}

fn toml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn encode_xml_data(sheet: &DataSheet) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rows>\n");
    for row in &sheet.rows {
        out.push_str("  <row>\n");
        for (ci, h) in sheet.headers.iter().enumerate() {
            let tag = sanitize_xml_tag(h, ci);
            let cell = row.get(ci).map_or("", String::as_str);
            let _ = writeln!(out, "    <{tag}>{}</{tag}>", xml_escape(cell));
        }
        out.push_str("  </row>\n");
    }
    out.push_str("</rows>\n");
    out
}

fn sanitize_xml_tag(raw: &str, idx: usize) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() || !cleaned.as_bytes()[0].is_ascii_alphabetic() {
        format!("col_{}", idx + 1)
    } else {
        cleaned
    }
}

fn encode_sql_data(sheet: &DataSheet) -> String {
    let table = sanitize_ident(&sheet.name, "records");
    let mut out = String::new();
    let _ = writeln!(out, "CREATE TABLE {table} (");
    for (ci, h) in sheet.headers.iter().enumerate() {
        let col = sanitize_ident(h, &format!("col_{}", ci + 1));
        let sql_type = infer_sql_type(sheet, ci);
        let comma = if ci + 1 < sheet.headers.len() { "," } else { "" };
        let _ = writeln!(out, "  {col} {sql_type}{comma}");
    }
    out.push_str(");\n\n");

    let col_list: String = sheet
        .headers
        .iter()
        .enumerate()
        .map(|(ci, h)| sanitize_ident(h, &format!("col_{}", ci + 1)))
        .collect::<Vec<_>>()
        .join(", ");

    for row in &sheet.rows {
        let vals: String = sheet
            .headers
            .iter()
            .enumerate()
            .map(|(ci, _)| {
                let raw = row.get(ci).map_or("", String::as_str);
                let t = raw.trim();
                if t.is_empty() {
                    "NULL".to_owned()
                } else if t.parse::<i64>().is_ok() || t.parse::<f64>().is_ok_and(f64::is_finite) {
                    t.to_owned()
                } else if t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("false") {
                    t.to_ascii_uppercase()
                } else {
                    format!("'{}'", raw.replace('\'', "''"))
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(out, "INSERT INTO {table} ({col_list}) VALUES ({vals});");
    }
    out
}

fn infer_sql_type(sheet: &DataSheet, ci: usize) -> &'static str {
    let mut has_val = false;
    let mut all_int = true;
    let mut all_num = true;
    let mut all_bool = true;
    for row in &sheet.rows {
        let t = row.get(ci).map_or("", String::as_str).trim();
        if t.is_empty() {
            continue;
        }
        has_val = true;
        if t.parse::<i64>().is_err() {
            all_int = false;
        }
        if !t.parse::<f64>().is_ok_and(f64::is_finite) {
            all_num = false;
        }
        if !t.eq_ignore_ascii_case("true") && !t.eq_ignore_ascii_case("false") {
            all_bool = false;
        }
    }
    if !has_val {
        "TEXT"
    } else if all_int {
        "INTEGER"
    } else if all_num {
        "REAL"
    } else if all_bool {
        "BOOLEAN"
    } else {
        "TEXT"
    }
}

fn sanitize_ident(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() || trimmed.as_bytes()[0].is_ascii_digit() {
        fallback.to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn encode_markdown_table(sheet: &DataSheet) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# {}\n", sheet.name);
    let esc = |s: &str| s.replace('|', "\\|").replace('\n', " ");
    let header_line: String = sheet.headers.iter().map(|h| esc(h)).collect::<Vec<_>>().join(" | ");
    let sep_line: String = sheet.headers.iter().map(|_| "---").collect::<Vec<_>>().join(" | ");
    let _ = writeln!(out, "| {header_line} |");
    let _ = writeln!(out, "| {sep_line} |");
    for row in &sheet.rows {
        let cells: String = sheet
            .headers
            .iter()
            .enumerate()
            .map(|(i, _)| esc(row.get(i).map_or("", String::as_str)))
            .collect::<Vec<_>>()
            .join(" | ");
        let _ = writeln!(out, "| {cells} |");
    }
    out
}

fn encode_html_table(sheet: &DataSheet) -> String {
    let mut out = format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\"/>\n<title>{}</title>\n\
         <style>body{{font-family:system-ui,-apple-system,sans-serif;max-width:960px;margin:2rem auto;padding:0 1.25rem;color:#0f172a}}\
         table{{width:100%;border-collapse:collapse;font-size:13px}}th,td{{padding:8px 10px;border-bottom:1px solid #e2e8f0;text-align:left}}\
         th{{background:#f8fafc;font-weight:600;border-bottom:2px solid #cbd5e1}}tr:nth-child(even){{background:#f8fafc}}</style>\n\
         </head>\n<body>\n<h1>{}</h1>\n<table>\n<thead><tr>",
        xml_escape(&sheet.name),
        xml_escape(&sheet.name)
    );
    for h in &sheet.headers {
        let _ = write!(out, "<th>{}</th>", xml_escape(h));
    }
    out.push_str("</tr></thead>\n<tbody>\n");
    for row in &sheet.rows {
        out.push_str("<tr>");
        for (i, _) in sheet.headers.iter().enumerate() {
            let cell = row.get(i).map_or("", String::as_str);
            let _ = write!(out, "<td>{}</td>", xml_escape(cell));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</tbody>\n</table>\n</body>\n</html>\n");
    out
}

fn encode_ascii_table(sheet: &DataSheet) -> String {
    let cols = sheet.headers.len();
    if cols == 0 {
        return String::new();
    }
    let mut widths: Vec<usize> = sheet
        .headers
        .iter()
        .map(|h| h.chars().count().clamp(3, 28))
        .collect();
    for row in sheet.rows.iter().take(200) {
        for (ci, w) in widths.iter_mut().enumerate() {
            let len = row.get(ci).map_or(0, |c| c.chars().count());
            *w = (*w).max(len.min(28));
        }
    }
    let mut out = String::new();
    let sep = format!(
        "+{}+\n",
        widths
            .iter()
            .map(|w| "-".repeat(*w + 2))
            .collect::<Vec<_>>()
            .join("+")
    );
    out.push_str(&sep);
    write_ascii_row(&mut out, &sheet.headers, &widths);
    out.push_str(&sep);
    for row in &sheet.rows {
        write_ascii_row(&mut out, row, &widths);
    }
    out.push_str(&sep);
    out
}

fn write_ascii_row(out: &mut String, row: &[String], widths: &[usize]) {
    out.push('|');
    for (ci, w) in widths.iter().enumerate() {
        let cell: String = row
            .get(ci)
            .map_or("", String::as_str)
            .chars()
            .take(*w)
            .collect();
        let pad = w.saturating_sub(cell.chars().count());
        let _ = write!(out, " {cell}{} |", " ".repeat(pad));
    }
    out.push('\n');
}

fn encode_pdf_table(wb: &DataWorkbook) -> Vec<u8> {
    let sheet = wb.primary();
    let mut lines = Vec::new();
    lines.push(format!(
        "{} ({} rows x {} columns)",
        sheet.name,
        sheet.rows.len(),
        sheet.headers.len()
    ));
    let ascii = encode_ascii_table(sheet);
    for l in ascii.lines().take(42) {
        lines.push(l.chars().take(84).collect());
    }

    let mut stream = String::from("0.06 0.09 0.16 rg\n");
    let mut y = 740.0f32;
    for (idx, line) in lines.iter().enumerate() {
        let font = if idx == 0 { "F2" } else { "F1" };
        let size = if idx == 0 { 14 } else { 9 };
        let _ = writeln!(
            stream,
            "BT\n/{font} {size} Tf\n42 {y:.1} Td\n({}) Tj\nET",
            pdf_escape_str(line)
        );
        y -= if idx == 0 { 24.0 } else { 14.5 };
        if y < 48.0 {
            break;
        }
    }

    let mut pdf = Vec::with_capacity(2048);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = Vec::new();

    offsets.push(pdf.len());
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    offsets.push(pdf.len());
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [5 0 R] /Count 1 >>\nendobj\n");
    offsets.push(pdf.len());
    pdf.extend_from_slice(b"3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>\nendobj\n");
    offsets.push(pdf.len());
    pdf.extend_from_slice(
        b"4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>\nendobj\n",
    );
    offsets.push(pdf.len());
    pdf.extend_from_slice(
        b"5 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents 6 0 R >>\nendobj\n",
    );
    offsets.push(pdf.len());
    pdf.extend_from_slice(
        format!(
            "6 0 obj\n<< /Length {} >>\nstream\n{stream}endstream\nendobj\n",
            stream.len()
        )
        .as_bytes(),
    );

    let xref_pos = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

fn data_format_accent(format: Format) -> (Rgba, &'static str, &'static str) {
    match format {
        Format::Xlsx => (Rgba::rgb(22, 163, 74), "#16a34a", "XLSX"),
        Format::Csv => (Rgba::rgb(5, 150, 105), "#059669", "CSV"),
        Format::Tsv => (Rgba::rgb(13, 148, 136), "#0d9488", "TSV"),
        Format::JsonData => (Rgba::rgb(37, 99, 235), "#2563eb", "JSON"),
        Format::Jsonl => (Rgba::rgb(79, 70, 229), "#4f46e5", "JSONL"),
        Format::Yaml => (Rgba::rgb(147, 51, 234), "#9333ea", "YAML"),
        Format::Toml => (Rgba::rgb(234, 88, 12), "#ea580c", "TOML"),
        Format::XmlData => (Rgba::rgb(2, 132, 199), "#0284c7", "XML"),
        Format::Sql => (Rgba::rgb(220, 38, 38), "#dc2626", "SQL"),
        _ => (Rgba::rgb(15, 23, 42), "#0f172a", "DATA"),
    }
}

fn render_table_svg(wb: &DataWorkbook, source_format: Format) -> String {
    let sheet = wb.primary();
    let info = wb.to_data_info();
    let (_, accent_hex, badge) = data_format_accent(source_format);
    let cols_shown = sheet.headers.len().min(6);
    let col_w = 624usize.checked_div(cols_shown).unwrap_or(624);

    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"720\" height=\"480\" viewBox=\"0 0 720 480\">\n\
         <rect width=\"720\" height=\"480\" fill=\"#f1f5f9\"/>\n\
         <rect x=\"24\" y=\"20\" width=\"672\" height=\"440\" rx=\"10\" fill=\"#ffffff\" stroke=\"#cbd5e1\" stroke-width=\"1.5\"/>\n\
         <rect x=\"24\" y=\"20\" width=\"672\" height=\"6\" rx=\"3\" fill=\"{accent_hex}\"/>\n\
         <rect x=\"608\" y=\"42\" width=\"64\" height=\"24\" rx=\"6\" fill=\"{accent_hex}\"/>\n\
         <text x=\"640\" y=\"58\" text-anchor=\"middle\" font-family=\"Helvetica,Arial,sans-serif\" font-size=\"11\" font-weight=\"700\" fill=\"#ffffff\">{badge}</text>\n\
         <text x=\"48\" y=\"62\" font-family=\"Helvetica,Arial,sans-serif\" font-size=\"18\" font-weight=\"700\" fill=\"#0f172a\">{}</text>\n\
         <text x=\"48\" y=\"84\" font-family=\"Helvetica,Arial,sans-serif\" font-size=\"12\" fill=\"#64748b\">{} rows  |  {} columns  |  {} PII cols</text>\n",
        xml_escape(&sheet.name),
        info.row_count,
        info.column_count,
        info.pii_columns.len()
    );

    // Header row
    svg.push_str("<rect x=\"48\" y=\"104\" width=\"624\" height=\"30\" rx=\"4\" fill=\"#f8fafc\" stroke=\"#e2e8f0\"/>\n");
    for (ci, h) in sheet.headers.iter().take(cols_shown).enumerate() {
        let x = 56 + ci * col_w;
        let label: String = h.chars().take(14).collect();
        let _ = writeln!(
            svg,
            "<text x=\"{x}\" y=\"124\" font-family=\"Helvetica,Arial,sans-serif\" font-size=\"11\" font-weight=\"700\" fill=\"#0f172a\">{}</text>",
            xml_escape(&label)
        );
    }

    for (ri, row) in sheet.rows.iter().take(10).enumerate() {
        let y = 138 + ri * 28;
        if ri % 2 == 1 {
            let _ = writeln!(
                svg,
                "<rect x=\"48\" y=\"{y}\" width=\"624\" height=\"28\" fill=\"#f8fafc\"/>"
            );
        }
        for (ci, _) in sheet.headers.iter().take(cols_shown).enumerate() {
            let x = 56 + ci * col_w;
            let cell: String = row.get(ci).map_or("", String::as_str).chars().take(15).collect();
            let _ = writeln!(
                svg,
                "<text x=\"{x}\" y=\"{}\" font-family=\"ui-monospace,Menlo,monospace\" font-size=\"11\" fill=\"#334155\">{}</text>",
                y + 18,
                xml_escape(&cell)
            );
        }
    }
    svg.push_str("</svg>\n");
    svg
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "table raster preview uses fixed 720x480 canvas coordinates"
)]
fn render_table_raster(wb: &DataWorkbook, source_format: Format) -> RgbaImage {
    const W: u32 = 720;
    const H: u32 = 480;
    let sheet = wb.primary();
    let info = wb.to_data_info();
    let (accent, _, badge) = data_format_accent(source_format);

    let mut img = RgbaImage::from_pixel(W, H, ImgRgba([241, 245, 249, 255]));
    fill_rect(&mut img, 24, 20, 672, 440, Rgba::rgb(255, 255, 255));
    stroke_rect(&mut img, 24, 20, 672, 440, Rgba::rgb(203, 213, 225));
    fill_rect(&mut img, 24, 20, 672, 6, accent);

    // Format badge pill
    fill_rect(&mut img, 610, 40, 64, 24, accent);
    let bw = (badge.len() as u32) * 6;
    draw_bitmap_text(
        &mut img,
        badge,
        610 + (64u32.saturating_sub(bw)) / 2,
        48,
        1,
        Rgba::rgb(255, 255, 255),
    );

    // PII shield pill when unmasked PII exists
    if !info.pii_columns.is_empty() {
        fill_rect(&mut img, 488, 40, 114, 24, Rgba::rgb(254, 226, 226));
        stroke_rect(&mut img, 488, 40, 114, 24, Rgba::rgb(248, 113, 113));
        draw_bitmap_text(
            &mut img,
            &format!("PII: {} COLS", info.pii_columns.len()),
            498,
            48,
            1,
            Rgba::rgb(185, 28, 28),
        );
    }

    // Sheet title + metadata bar
    draw_bitmap_text(
        &mut img,
        &sheet.name.chars().take(32).collect::<String>(),
        48,
        42,
        2,
        Rgba::rgb(15, 23, 42),
    );
    draw_bitmap_text(
        &mut img,
        &format!(
            "{} ROWS | {} COLS | {} SHEET{}",
            info.row_count,
            info.column_count,
            wb.sheets.len(),
            if wb.sheets.len() == 1 { "" } else { "S" }
        ),
        48,
        68,
        1,
        Rgba::rgb(100, 116, 139),
    );

    // Column header band
    let cols_shown = sheet.headers.len().clamp(1, 6);
    let col_w = 624 / (cols_shown as u32);
    let max_ch = ((col_w.saturating_sub(14)) / 6).max(4) as usize;

    fill_rect(&mut img, 48, 92, 624, 28, Rgba::rgb(241, 245, 249));
    stroke_rect(&mut img, 48, 92, 624, 28, Rgba::rgb(203, 213, 225));
    for (ci, h) in sheet.headers.iter().take(cols_shown).enumerate() {
        let x = 56 + (ci as u32) * col_w;
        let label: String = h.chars().take(max_ch).collect();
        draw_bitmap_text(&mut img, &label, x, 102, 1, Rgba::rgb(15, 23, 42));
        draw_bitmap_text(&mut img, &label, x + 1, 102, 1, Rgba::rgb(15, 23, 42));
    }

    // Up to 10 zebra-striped rows
    for (ri, row) in sheet.rows.iter().take(10).enumerate() {
        let y = 122 + (ri as u32) * 30;
        let bg = if ri % 2 == 1 {
            Rgba::rgb(248, 250, 252)
        } else {
            Rgba::rgb(255, 255, 255)
        };
        fill_rect(&mut img, 48, y, 624, 30, bg);
        fill_rect(&mut img, 48, y + 29, 624, 1, Rgba::rgb(226, 232, 240));
        for (ci, _) in sheet.headers.iter().take(cols_shown).enumerate() {
            let x = 56 + (ci as u32) * col_w;
            let cell: String = row
                .get(ci)
                .map_or("", String::as_str)
                .chars()
                .take(max_ch)
                .collect();
            let ink = if is_masked_value(&cell) {
                Rgba::rgb(5, 150, 105)
            } else {
                Rgba::rgb(51, 65, 85)
            };
            draw_bitmap_text(&mut img, &cell, x, y + 11, 1, ink);
        }
    }

    // Outer grid border & vertical column dividers
    let grid_h = 28 + (sheet.rows.len().min(10) as u32) * 30;
    stroke_rect(&mut img, 48, 92, 624, grid_h, Rgba::rgb(203, 213, 225));
    for ci in 1..cols_shown {
        let x = 48 + (ci as u32) * col_w;
        fill_rect(&mut img, x, 92, 1, grid_h, Rgba::rgb(226, 232, 240));
    }

    img
}

// ============================================================================
// 5. Shared XML / PDF / Raster Helpers
// ============================================================================

fn local_xml_name(raw: &[u8]) -> String {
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

fn pdf_escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            c if c.is_ascii() && (' '..='~').contains(&c) => out.push(c),
            _ => out.push(' '),
        }
    }
    out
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
        let rows = data_glyph_5x7(ch);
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

const fn data_glyph_5x7(ch: char) -> [u8; 7] {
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
        '*' => [0b00000, 0b10101, 0b01110, 0b11111, 0b01110, 0b10101, 0b00000],
        '[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        ']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '$' => [0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100],
        _ => [0b00000; 7],
    }
}
