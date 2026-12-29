//! Pure-Rust logs, telemetry, traces, flamegraphs & metrics engine (`#![forbid(unsafe_code)]`).
//!
//! Supports 9 observability formats (`MediaKind::Log`) with zero external dependencies:
//! - **Syslog** (`.syslog`): RFC 5424 & RFC 3164 structured syslog streams
//! - **CEF** (`.cef`): `ArcSight` Common Event Format (`CEF:0|Vendor|Product|...`)
//! - **LEEF** (`.leef`): IBM `QRadar` Log Event Extended Format (`LEEF:1.0|...`)
//! - **CLF** (`.clf`, `.accesslog`): Apache/Nginx Common & Combined HTTP access logs
//! - **Logfmt** (`.logfmt`): Structured `key=value` logs (Go, Heroku, Kubernetes)
//! - **OTLP** (`.otlp`): OpenTelemetry Protocol JSON (`resourceSpans` / `resourceLogs` / `resourceMetrics`)
//! - **Chrome Trace** (`.ctrace`, `.trace`): Chrome Trace Event JSON (`traceEvents` / array)
//! - **Folded** (`.folded`): Brendan Gregg Flamegraph collapsed stacks (`a;b;c 42`)
//! - **Prom** (`.prom`, `.openmetrics`): Prometheus / `OpenMetrics` exposition format

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::bundle::BundleEntry;
use crate::diff::LogDiff;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, LogEntryPreview, LogInfo};
use crate::recipe::Operation;

const MAX_LOG_ENTRIES: usize = 16_384;
const MAX_FIELDS_PER_ENTRY: usize = 64;

#[derive(Debug, Clone, Default)]
pub(crate) struct LogEntry {
    pub(crate) timestamp_ms: Option<i64>,
    pub(crate) timestamp_str: Option<String>,
    pub(crate) severity: String,
    pub(crate) service: String,
    pub(crate) host: Option<String>,
    pub(crate) message: String,
    pub(crate) status: Option<u16>,
    pub(crate) duration_ms: Option<f64>,
    pub(crate) value: Option<f64>,
    pub(crate) trace_id: Option<String>,
    pub(crate) span_id: Option<String>,
    pub(crate) parent_span_id: Option<String>,
    pub(crate) fields: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct LogDoc {
    pub(crate) log_kind: String,
    pub(crate) title: Option<String>,
    pub(crate) entries: Vec<LogEntry>,
}

// ---------------------------------------------------------------------------
// Public entrypoints
// ---------------------------------------------------------------------------

pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_logs(format, bytes)?;
    let info = build_log_info(&doc);
    Ok(AssetInspection {
        format,
        kind: MediaKind::Log,
        byte_size: bytes.len(),
        width: Some(960),
        height: Some(560),
        layers: Vec::new(),
        colors: Vec::new(),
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
        log: Some(info),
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
    })
}

#[expect(clippy::too_many_lines, reason = "dispatches all 11 symbolic log, trace, flamegraph, and metric ops")]
pub(crate) fn process(
    format: Format,
    bytes: &[u8],
    ops: &[Operation],
    target: Format,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_logs(format, bytes)?;
    let mut applied = Vec::new();

    for op in ops {
        match op {
            Operation::LogFilter {
                min_severity,
                service,
                query,
                min_status,
                max_status,
            } => {
                let before = doc.entries.len();
                apply_filter(
                    &mut doc,
                    min_severity.as_deref(),
                    service.as_deref(),
                    query.as_deref(),
                    *min_status,
                    *max_status,
                );
                applied.push(format!(
                    "log-filter ({before} -> {} entries)",
                    doc.entries.len()
                ));
            }
            Operation::LogRedactPii {
                redact_emails,
                redact_tokens,
                redact_ips,
            } => {
                let hits = apply_redact_pii(&mut doc, *redact_emails, *redact_tokens, *redact_ips);
                applied.push(format!("log-redact-pii ({hits} findings redacted)"));
            }
            Operation::LogDedupe => {
                let before = doc.entries.len();
                apply_dedupe(&mut doc);
                applied.push(format!(
                    "log-dedupe ({before} -> {} entries)",
                    doc.entries.len()
                ));
            }
            Operation::LogSort { by, descending } => {
                apply_sort(&mut doc, by, *descending);
                applied.push(format!(
                    "log-sort ({by}, {})",
                    if *descending { "desc" } else { "asc" }
                ));
            }
            Operation::LogTimeShift { offset_ms } => {
                let shifted = apply_time_shift(&mut doc, *offset_ms);
                applied.push(format!("log-time-shift ({offset_ms:+} ms, {shifted} entries)"));
            }
            Operation::LogExtractFields { keep_fields } => {
                let extracted = apply_extract_fields(&mut doc, keep_fields);
                applied.push(format!("log-extract-fields ({extracted} fields updated)"));
            }
            Operation::LogSample {
                every_n,
                keep_errors,
            } => {
                let before = doc.entries.len();
                apply_sample(&mut doc, (*every_n).max(1), *keep_errors);
                applied.push(format!(
                    "log-sample (1/{}, {before} -> {} entries)",
                    (*every_n).max(1),
                    doc.entries.len()
                ));
            }
            Operation::LogLimit { limit } => {
                let before = doc.entries.len();
                doc.entries.truncate((*limit).max(1));
                applied.push(format!(
                    "log-limit ({before} -> {} entries)",
                    doc.entries.len()
                ));
            }
            Operation::LogAnonymizeIp { ipv4_prefix_bits } => {
                let prefix = match ipv4_prefix_bits {
                    8 => 8,
                    16 => 16,
                    _ => 24,
                };
                let masked = apply_anonymize_ip(&mut doc, prefix);
                applied.push(format!("log-anonymize-ip (/{prefix}, {masked} IPs masked)"));
            }
            Operation::LogCorrelateTrace { trace_id } => {
                let before = doc.entries.len();
                apply_correlate_trace(&mut doc, trace_id.as_deref());
                applied.push(format!(
                    "log-correlate-trace ({before} -> {} entries)",
                    doc.entries.len()
                ));
            }
            Operation::LogClusterPatterns { min_count } => {
                let before = doc.entries.len();
                apply_cluster_patterns(&mut doc, (*min_count).max(1));
                applied.push(format!(
                    "log-cluster-patterns ({before} -> {} templates)",
                    doc.entries.len()
                ));
            }
            _ => {}
        }
    }

    let out = encode_logs(&doc, target)?;
    Ok((out, applied))
}

/// Merges multiple log, trace, metric, or flamegraph files into one unified target format.
pub fn merge_logs(inputs: &[(&str, &[u8])], target: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec("logs", "merge_logs requires at least one input"));
    }
    let mut merged = LogDoc {
        log_kind: log_kind_for_format(target).to_owned(),
        title: Some("Merged Telemetry Stream".to_owned()),
        entries: Vec::new(),
    };

    for (name, bytes) in inputs {
        let fmt = Format::detect(Some(std::path::Path::new(name)), bytes)?;
        let doc = parse_logs(fmt, bytes)?;
        for entry in doc.entries {
            if merged.entries.len() >= MAX_LOG_ENTRIES {
                break;
            }
            merged.entries.push(entry);
        }
    }

    if target == Format::Folded {
        apply_dedupe(&mut merged);
    } else {
        apply_sort(&mut merged, "timestamp", false);
    }
    encode_logs(&merged, target)
}

/// Computes a cross-format structural, severity, privacy, and P95 latency diff between two log/telemetry files.
pub(crate) fn diff_logs(
    before_fmt: Format,
    before_bytes: &[u8],
    after_fmt: Format,
    after_bytes: &[u8],
) -> Option<LogDiff> {
    let doc_a = parse_logs(before_fmt, before_bytes).ok()?;
    let doc_b = parse_logs(after_fmt, after_bytes).ok()?;
    let info_a = build_log_info(&doc_a);
    let info_b = build_log_info(&doc_b);

    let svc_a: BTreeSet<String> = info_a.services.iter().cloned().collect();
    let svc_b: BTreeSet<String> = info_b.services.iter().cloned().collect();
    let added_services: Vec<String> = svc_b.difference(&svc_a).cloned().collect();
    let removed_services: Vec<String> = svc_a.difference(&svc_b).cloned().collect();
    let p95_delta_ms = match (info_a.p95_ms, info_b.p95_ms) {
        (Some(a), Some(b)) => Some(((b - a) * 100.0).round() / 100.0),
        _ => None,
    };
    let pat_a: BTreeSet<String> = info_a
        .pattern_clusters
        .iter()
        .map(|(p, _)| p.clone())
        .collect();
    let pat_b: BTreeSet<String> = info_b
        .pattern_clusters
        .iter()
        .map(|(p, _)| p.clone())
        .collect();
    let new_patterns: Vec<String> = pat_b.difference(&pat_a).take(8).cloned().collect();
    let resolved_patterns: Vec<String> = pat_a.difference(&pat_b).take(8).cloned().collect();

    Some(LogDiff {
        entry_count_before: info_a.entry_count,
        entry_count_after: info_b.entry_count,
        error_delta: (info_b.error_count as i64) - (info_a.error_count as i64),
        warn_delta: (info_b.warn_count as i64) - (info_a.warn_count as i64),
        pii_delta: (info_b.pii_findings as i64) - (info_a.pii_findings as i64),
        added_services,
        removed_services,
        p95_ms_before: info_a.p95_ms,
        p95_ms_after: info_b.p95_ms,
        p95_delta_ms,
        new_patterns,
        resolved_patterns,
    })
}

/// Explodes a log/telemetry file by service into per-service files plus a JSON index.
pub(crate) fn explode_logs(format: Format, bytes: &[u8], stem: &str) -> Result<Vec<BundleEntry>> {
    let doc = parse_logs(format, bytes)?;
    let info = build_log_info(&doc);
    let mut by_service: BTreeMap<String, Vec<LogEntry>> = BTreeMap::new();
    for entry in &doc.entries {
        let key = if entry.service.is_empty() {
            "default".to_owned()
        } else {
            entry.service.clone()
        };
        by_service.entry(key).or_default().push(entry.clone());
    }

    let ext = format.extension();
    let mut entries = Vec::new();
    for (svc, group) in by_service.into_iter().take(64) {
        let sub_doc = LogDoc {
            log_kind: doc.log_kind.clone(),
            title: Some(svc.clone()),
            entries: group,
        };
        let encoded = encode_logs(&sub_doc, format)?;
        let slug = sanitize_slug(&svc);
        entries.push(BundleEntry {
            path: format!("{stem}/services/{slug}.{ext}"),
            bytes: encoded,
            input_bytes: bytes.len(),
            format: format.to_string(),
        });
    }

    let index_json = encode_json_report(&doc, &info);
    entries.push(BundleEntry {
        path: format!("{stem}/log-index.json"),
        bytes: index_json.into_bytes(),
        input_bytes: bytes.len(),
        format: "jsondata".to_owned(),
    });
    Ok(entries)
}

fn log_kind_for_format(format: Format) -> &'static str {
    match format {
        Format::Clf => "access",
        Format::Otlp | Format::ChromeTrace => "trace",
        Format::Folded => "flamegraph",
        Format::Prom => "metrics",
        _ => "logs",
    }
}

// ---------------------------------------------------------------------------
// Parsers across all 9 formats
// ---------------------------------------------------------------------------

fn parse_logs(format: Format, bytes: &[u8]) -> Result<LogDoc> {
    let text = String::from_utf8_lossy(bytes);
    if text.trim().is_empty() {
        return Err(Error::codec(format.extension(), "empty log/telemetry input"));
    }
    let doc = match format {
        Format::Syslog => parse_syslog(&text)?,
        Format::Cef => parse_cef(&text)?,
        Format::Leef => parse_leef(&text)?,
        Format::Clf => parse_clf(&text)?,
        Format::Logfmt => parse_logfmt(&text)?,
        Format::Otlp => parse_otlp(&text)?,
        Format::ChromeTrace => parse_chrome_trace(&text)?,
        Format::Folded => parse_folded(&text)?,
        Format::Prom => parse_prom(&text)?,
        _ => {
            return Err(Error::codec(
                "logs",
                format!("unsupported log/telemetry format: {format}"),
            ));
        }
    };
    if doc.entries.is_empty() {
        return Err(Error::codec(
            format.extension(),
            "no valid entries parsed from input",
        ));
    }
    Ok(doc)
}

// 1. Syslog (RFC 5424 & RFC 3164)
fn parse_syslog(text: &str) -> Result<LogDoc> {
    let mut entries = Vec::new();
    for raw_line in text.lines() {
        if entries.len() >= MAX_LOG_ENTRIES {
            break;
        }
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let mut severity = "INFO".to_owned();
        let mut rest = line;
        if let Some(after_lt) = rest.strip_prefix('<')
            && let Some(gt) = after_lt.find('>')
            && let Ok(pri) = after_lt[..gt].parse::<u16>()
        {
            syslog_sev_from_code((pri % 8) as u8).clone_into(&mut severity);
            rest = &after_lt[gt + 1..];
        } else if !line.contains(": ") && !line.contains(" - ") {
            continue;
        }

        // RFC 5424: VERSION SP TIMESTAMP SP HOSTNAME SP APP-NAME SP PROCID SP MSGID SP SD SP MSG
        let parts: Vec<&str> = rest.splitn(7, ' ').collect();
        if parts.len() >= 6 && parts[0].len() == 1 && parts[0].bytes().all(|b| b.is_ascii_digit()) {
            let ts_str = if parts[1] == "-" {
                None
            } else {
                Some(parts[1].to_owned())
            };
            let ts_ms = ts_str.as_deref().and_then(parse_iso_timestamp_ms);
            let host = if parts[2] == "-" {
                None
            } else {
                Some(parts[2].to_owned())
            };
            let app = if parts[3] == "-" {
                "syslog".to_owned()
            } else {
                parts[3].to_owned()
            };
            let tail = parts.get(6).copied().unwrap_or("");
            let (fields, msg) = parse_syslog_sd_and_msg(tail);
            entries.push(LogEntry {
                timestamp_ms: ts_ms,
                timestamp_str: ts_str,
                severity,
                service: app,
                host,
                message: msg,
                fields,
                ..LogEntry::default()
            });
        } else {
            // RFC 3164 fallback: `Mon DD HH:MM:SS host app[pid]: message`
            let (head, msg) = rest.split_once(": ").unwrap_or((rest, ""));
            let toks: Vec<&str> = head.split_whitespace().collect();
            let (host, service) = if toks.len() >= 5 {
                let svc = toks[4].split('[').next().unwrap_or(toks[4]);
                (Some(toks[3].to_owned()), svc.to_owned())
            } else if toks.len() >= 2 {
                let svc = toks[toks.len() - 1]
                    .split('[')
                    .next()
                    .unwrap_or("syslog");
                (Some(toks[0].to_owned()), svc.to_owned())
            } else {
                (None, "syslog".to_owned())
            };
            let msg_text = if msg.is_empty() { rest } else { msg };
            entries.push(LogEntry {
                severity: infer_severity_from_text(&severity, msg_text),
                service,
                host,
                message: msg_text.to_owned(),
                ..LogEntry::default()
            });
        }
    }
    if entries.is_empty() {
        return Err(Error::codec("syslog", "no valid RFC 5424/3164 syslog lines found"));
    }
    Ok(LogDoc {
        log_kind: "logs".to_owned(),
        title: Some("Syslog Stream".to_owned()),
        entries,
    })
}

fn parse_syslog_sd_and_msg(tail: &str) -> (Vec<(String, String)>, String) {
    let trimmed = tail.trim_start();
    if let Some(after_dash) = trimmed.strip_prefix("- ") {
        return (Vec::new(), after_dash.trim().to_owned());
    }
    if trimmed == "-" {
        return (Vec::new(), String::new());
    }
    if trimmed.starts_with('[')
        && let Some(close) = trimmed.find(']')
    {
        let sd = &trimmed[1..close];
        let mut fields = Vec::new();
        for tok in sd.split_whitespace().skip(1) {
            if fields.len() >= MAX_FIELDS_PER_ENTRY {
                break;
            }
            if let Some((k, v)) = tok.split_once('=') {
                fields.push((k.to_owned(), v.trim_matches('"').to_owned()));
            }
        }
        let msg = trimmed[close + 1..].trim().to_owned();
        return (fields, msg);
    }
    (Vec::new(), trimmed.to_owned())
}

// 2. CEF (ArcSight Common Event Format)
fn parse_cef(text: &str) -> Result<LogDoc> {
    let mut entries = Vec::new();
    for raw_line in text.lines() {
        if entries.len() >= MAX_LOG_ENTRIES {
            break;
        }
        let line = raw_line.trim();
        let Some(pos) = line.find("CEF:") else {
            continue;
        };
        let cef_part = &line[pos..];
        let parts: Vec<&str> = cef_part.splitn(8, '|').collect();
        if parts.len() < 7 {
            continue;
        }
        let vendor = parts[1].trim();
        let product = parts[2].trim();
        let sig_id = parts[4].trim();
        let name = parts[5].trim();
        let sev_raw = parts[6].trim();
        let ext = parts.get(7).copied().unwrap_or("");
        let fields = parse_kv_pairs(ext, ' ');
        let severity = cef_severity_to_level(sev_raw);
        let host = find_field(&fields, "dhost")
            .or_else(|| find_field(&fields, "shost"))
            .or_else(|| find_field(&fields, "src"))
            .map(str::to_owned);
        let ts_str = find_field(&fields, "rt")
            .or_else(|| find_field(&fields, "end"))
            .map(str::to_owned);
        let ts_ms = ts_str.as_deref().and_then(parse_iso_timestamp_ms);
        let status = find_field(&fields, "status").and_then(|s| s.parse::<u16>().ok());
        let duration_ms = find_field(&fields, "dur")
            .or_else(|| find_field(&fields, "duration_ms"))
            .and_then(|s| s.parse::<f64>().ok());
        let service = if product.is_empty() {
            vendor.to_owned()
        } else {
            product.to_owned()
        };
        let msg = if let Some(m) = find_field(&fields, "msg") {
            format!("{name}: {m}")
        } else if !sig_id.is_empty() {
            format!("[{sig_id}] {name}")
        } else {
            name.to_owned()
        };
        entries.push(LogEntry {
            timestamp_ms: ts_ms,
            timestamp_str: ts_str,
            severity: severity.to_owned(),
            service: if service.is_empty() { "cef".to_owned() } else { service },
            host,
            message: msg,
            status,
            duration_ms,
            fields,
            ..LogEntry::default()
        });
    }
    if entries.is_empty() {
        return Err(Error::codec("cef", "missing CEF:0| header lines"));
    }
    Ok(LogDoc {
        log_kind: "logs".to_owned(),
        title: Some("CEF Security Events".to_owned()),
        entries,
    })
}

// 3. LEEF (IBM QRadar Log Event Extended Format)
fn parse_leef(text: &str) -> Result<LogDoc> {
    let mut entries = Vec::new();
    for raw_line in text.lines() {
        if entries.len() >= MAX_LOG_ENTRIES {
            break;
        }
        let line = raw_line.trim();
        let Some(pos) = line.find("LEEF:") else {
            continue;
        };
        let leef_part = &line[pos..];
        let parts: Vec<&str> = leef_part.splitn(6, '|').collect();
        if parts.len() < 5 {
            continue;
        }
        let vendor = parts[1].trim();
        let product = parts[2].trim();
        let event_id = parts[4].trim();
        let ext = parts.get(5).copied().unwrap_or("");
        let delim = if ext.contains('\t') { '\t' } else { ' ' };
        let fields = parse_kv_pairs(ext, delim);
        let sev_raw = find_field(&fields, "sev")
            .or_else(|| find_field(&fields, "severity"))
            .unwrap_or("4");
        let severity = cef_severity_to_level(sev_raw);
        let host = find_field(&fields, "src")
            .or_else(|| find_field(&fields, "dst"))
            .map(str::to_owned);
        let ts_str = find_field(&fields, "devTime").map(str::to_owned);
        let ts_ms = ts_str.as_deref().and_then(parse_iso_timestamp_ms);
        let msg = find_field(&fields, "msg")
            .map_or_else(|| event_id.to_owned(), |m| format!("{event_id}: {m}"));
        let service = if product.is_empty() { vendor } else { product };
        entries.push(LogEntry {
            timestamp_ms: ts_ms,
            timestamp_str: ts_str,
            severity: severity.to_owned(),
            service: if service.is_empty() { "leef".to_owned() } else { service.to_owned() },
            host,
            message: msg,
            fields,
            ..LogEntry::default()
        });
    }
    if entries.is_empty() {
        return Err(Error::codec("leef", "missing LEEF:1.0| or LEEF:2.0| header lines"));
    }
    Ok(LogDoc {
        log_kind: "logs".to_owned(),
        title: Some("LEEF QRadar Events".to_owned()),
        entries,
    })
}

// 4. CLF (Apache/Nginx Common & Combined Log Format)
fn parse_clf(text: &str) -> Result<LogDoc> {
    let mut entries = Vec::new();
    for raw_line in text.lines() {
        if entries.len() >= MAX_LOG_ENTRIES {
            break;
        }
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(lb) = line.find(" [").map(|p| p + 1) else {
            continue;
        };
        let Some(rb_rel) = line[lb + 1..].find(']') else {
            continue;
        };
        let rb = lb + 1 + rb_rel;
        let prefix: Vec<&str> = line[..lb].split_whitespace().collect();
        let host = prefix.first().copied().unwrap_or("-").to_owned();
        let user = prefix.get(2).copied().filter(|u| *u != "-");
        let ts_str = line[lb + 1..rb].trim().to_owned();
        let after_ts = line[rb + 1..].trim();
        let Some(after_q1) = after_ts.strip_prefix('"') else {
            continue;
        };
        let Some(q2) = after_q1.find('"') else {
            continue;
        };
        let req_line = &after_q1[..q2];
        let tail = after_q1[q2 + 1..].trim();
        let mut tail_toks = tail.split_whitespace();
        let status = tail_toks.next().and_then(|s| s.parse::<u16>().ok());
        let bytes_sent = tail_toks.next().and_then(|s| s.parse::<f64>().ok());

        let mut fields = Vec::new();
        if let Some(u) = user {
            fields.push(("user".to_owned(), u.to_owned()));
        }
        if let Some(b) = bytes_sent {
            fields.push(("bytes".to_owned(), format!("{b:.0}")));
        }
        let mut req_parts = req_line.split_whitespace();
        if let Some(m) = req_parts.next() {
            fields.push(("method".to_owned(), m.to_owned()));
        }
        if let Some(p) = req_parts.next() {
            fields.push(("path".to_owned(), p.to_owned()));
        }

        let severity = match status {
            Some(s) if s >= 500 => "ERROR",
            Some(s) if s >= 400 => "WARN",
            _ => "INFO",
        };
        entries.push(LogEntry {
            timestamp_ms: parse_iso_timestamp_ms(&ts_str),
            timestamp_str: Some(ts_str),
            severity: severity.to_owned(),
            service: "http-access".to_owned(),
            host: Some(host),
            message: req_line.to_owned(),
            status,
            value: bytes_sent,
            fields,
            ..LogEntry::default()
        });
    }
    if entries.is_empty() {
        return Err(Error::codec("clf", "no valid Common/Combined Log Format lines found"));
    }
    Ok(LogDoc {
        log_kind: "access".to_owned(),
        title: Some("HTTP Access Log".to_owned()),
        entries,
    })
}

// 5. Logfmt (`key=value key2="quoted value"`)
fn parse_logfmt(text: &str) -> Result<LogDoc> {
    let mut entries = Vec::new();
    for raw_line in text.lines() {
        if entries.len() >= MAX_LOG_ENTRIES {
            break;
        }
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let pairs = parse_kv_pairs(line, ' ');
        if pairs.is_empty() {
            continue;
        }
        let ts_str = find_field(&pairs, "ts")
            .or_else(|| find_field(&pairs, "time"))
            .or_else(|| find_field(&pairs, "timestamp"))
            .map(str::to_owned);
        let ts_ms = ts_str.as_deref().and_then(parse_iso_timestamp_ms);
        let sev = find_field(&pairs, "level")
            .or_else(|| find_field(&pairs, "lvl"))
            .or_else(|| find_field(&pairs, "severity"))
            .map_or_else(|| "INFO".to_owned(), normalize_severity);
        let service = find_field(&pairs, "service")
            .or_else(|| find_field(&pairs, "app"))
            .or_else(|| find_field(&pairs, "component"))
            .unwrap_or("app")
            .to_owned();
        let host = find_field(&pairs, "host")
            .or_else(|| find_field(&pairs, "ip"))
            .map(str::to_owned);
        let msg = find_field(&pairs, "msg")
            .or_else(|| find_field(&pairs, "message"))
            .unwrap_or(line)
            .to_owned();
        let status = find_field(&pairs, "status").and_then(|s| s.parse::<u16>().ok());
        let duration_ms = find_field(&pairs, "duration_ms")
            .or_else(|| find_field(&pairs, "latency_ms"))
            .or_else(|| find_field(&pairs, "dur"))
            .and_then(|s| s.trim_end_matches("ms").parse::<f64>().ok());
        let trace_id = find_field(&pairs, "trace_id")
            .or_else(|| find_field(&pairs, "traceId"))
            .map(str::to_owned);
        let span_id = find_field(&pairs, "span_id")
            .or_else(|| find_field(&pairs, "spanId"))
            .map(str::to_owned);
        let parent_span_id = find_field(&pairs, "parent_span_id")
            .or_else(|| find_field(&pairs, "parentSpanId"))
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        entries.push(LogEntry {
            timestamp_ms: ts_ms,
            timestamp_str: ts_str,
            severity: sev,
            service,
            host,
            message: msg,
            status,
            duration_ms,
            trace_id,
            span_id,
            parent_span_id,
            fields: pairs,
            ..LogEntry::default()
        });
    }
    if entries.is_empty() {
        return Err(Error::codec("logfmt", "no valid key=value logfmt lines found"));
    }
    Ok(LogDoc {
        log_kind: "logs".to_owned(),
        title: Some("Logfmt Stream".to_owned()),
        entries,
    })
}

// 6. OTLP JSON (OpenTelemetry resourceSpans / resourceLogs / resourceMetrics)
#[expect(clippy::too_many_lines, reason = "parses OTLP resourceSpans, resourceLogs, and resourceMetrics in one pass")]
fn parse_otlp(text: &str) -> Result<LogDoc> {
    let val: serde_json::Value =
        serde_json::from_str(text).map_err(|e| Error::codec("otlp", format!("invalid OTLP JSON: {e}")))?;
    let mut entries = Vec::new();
    let mut kind = "trace";

    // resourceSpans
    if let Some(rs_arr) = val.get("resourceSpans").and_then(serde_json::Value::as_array) {
        for rs in rs_arr {
            let svc = extract_otlp_service(rs);
            if let Some(ss_arr) = rs.get("scopeSpans").and_then(serde_json::Value::as_array) {
                for ss in ss_arr {
                    if let Some(spans) = ss.get("spans").and_then(serde_json::Value::as_array) {
                        for sp in spans {
                            if entries.len() >= MAX_LOG_ENTRIES {
                                break;
                            }
                            let name = sp
                                .get("name")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("span")
                                .to_owned();
                            let start_ns = parse_json_u64(sp.get("startTimeUnixNano")).unwrap_or(0);
                            let end_ns = parse_json_u64(sp.get("endTimeUnixNano")).unwrap_or(start_ns);
                            let dur_ms = (end_ns.saturating_sub(start_ns) as f64) / 1_000_000.0;
                            let ts_ms = if start_ns > 0 {
                                Some((start_ns / 1_000_000) as i64)
                            } else {
                                None
                            };
                            let status_code = sp
                                .get("status")
                                .and_then(|s| s.get("code"))
                                .and_then(serde_json::Value::as_u64)
                                .unwrap_or(1);
                            let sev = if status_code == 2 { "ERROR" } else { "INFO" };
                            let fields = extract_otlp_attrs(sp.get("attributes"));
                            let http_status = find_field(&fields, "http.status_code")
                                .or_else(|| find_field(&fields, "http.response.status_code"))
                                .and_then(|s| s.parse::<u16>().ok());
                            entries.push(LogEntry {
                                timestamp_ms: ts_ms,
                                timestamp_str: ts_ms.map(format_epoch_ms_iso),
                                severity: sev.to_owned(),
                                service: svc.clone(),
                                message: name,
                                status: http_status,
                                duration_ms: Some((dur_ms * 100.0).round() / 100.0),
                                trace_id: sp
                                    .get("traceId")
                                    .and_then(serde_json::Value::as_str)
                                    .map(str::to_owned),
                                span_id: sp
                                    .get("spanId")
                                    .and_then(serde_json::Value::as_str)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_owned),
                                parent_span_id: sp
                                    .get("parentSpanId")
                                    .and_then(serde_json::Value::as_str)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_owned),
                                fields,
                                ..LogEntry::default()
                            });
                        }
                    }
                }
            }
        }
    }

    // resourceLogs
    if let Some(rl_arr) = val.get("resourceLogs").and_then(serde_json::Value::as_array) {
        if entries.is_empty() {
            kind = "logs";
        }
        for rl in rl_arr {
            let svc = extract_otlp_service(rl);
            if let Some(sl_arr) = rl.get("scopeLogs").and_then(serde_json::Value::as_array) {
                for sl in sl_arr {
                    if let Some(recs) = sl.get("logRecords").and_then(serde_json::Value::as_array) {
                        for rec in recs {
                            if entries.len() >= MAX_LOG_ENTRIES {
                                break;
                            }
                            let time_nanos = parse_json_u64(rec.get("timeUnixNano")).unwrap_or(0);
                            let epoch_ms = if time_nanos > 0 {
                                Some((time_nanos / 1_000_000) as i64)
                            } else {
                                None
                            };
                            let sev = rec
                                .get("severityText")
                                .and_then(serde_json::Value::as_str)
                                .map_or_else(|| "INFO".to_owned(), normalize_severity);
                            let body = rec
                                .get("body")
                                .and_then(|b| b.get("stringValue").or(Some(b)))
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("")
                                .to_owned();
                            let fields = extract_otlp_attrs(rec.get("attributes"));
                            entries.push(LogEntry {
                                timestamp_ms: epoch_ms,
                                timestamp_str: epoch_ms.map(format_epoch_ms_iso),
                                severity: sev,
                                service: svc.clone(),
                                message: body,
                                trace_id: rec
                                    .get("traceId")
                                    .and_then(serde_json::Value::as_str)
                                    .map(str::to_owned),
                                span_id: rec
                                    .get("spanId")
                                    .and_then(serde_json::Value::as_str)
                                    .map(str::to_owned),
                                fields,
                                ..LogEntry::default()
                            });
                        }
                    }
                }
            }
        }
    }

    // resourceMetrics
    if let Some(rm_arr) = val.get("resourceMetrics").and_then(serde_json::Value::as_array) {
        if entries.is_empty() {
            kind = "metrics";
        }
        parse_otlp_resource_metrics(rm_arr, &mut entries);
    }

    if entries.is_empty() {
        return Err(Error::codec(
            "otlp",
            "missing resourceSpans, resourceLogs, or resourceMetrics records in OTLP JSON",
        ));
    }
    Ok(LogDoc {
        log_kind: kind.to_owned(),
        title: Some("OpenTelemetry OTLP".to_owned()),
        entries,
    })
}

fn parse_otlp_resource_metrics(rm_arr: &[serde_json::Value], entries: &mut Vec<LogEntry>) {
    for rm in rm_arr {
        let svc = extract_otlp_service(rm);
        let Some(sm_arr) = rm.get("scopeMetrics").and_then(serde_json::Value::as_array) else {
            continue;
        };
        for sm in sm_arr {
            let Some(metrics) = sm.get("metrics").and_then(serde_json::Value::as_array) else {
                continue;
            };
            for metric in metrics {
                let name = metric
                    .get("name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("metric");
                let (kind_lbl, dps) = if let Some(arr) = metric
                    .get("gauge")
                    .and_then(|g| g.get("dataPoints"))
                    .and_then(serde_json::Value::as_array)
                {
                    ("gauge", arr)
                } else if let Some(arr) = metric
                    .get("sum")
                    .and_then(|s| s.get("dataPoints"))
                    .and_then(serde_json::Value::as_array)
                {
                    ("counter", arr)
                } else if let Some(arr) = metric
                    .get("histogram")
                    .and_then(|h| h.get("dataPoints"))
                    .and_then(serde_json::Value::as_array)
                {
                    ("histogram", arr)
                } else {
                    continue;
                };
                for dp in dps {
                    if entries.len() >= MAX_LOG_ENTRIES {
                        return;
                    }
                    let time_nanos = parse_json_u64(dp.get("timeUnixNano")).unwrap_or(0);
                    let epoch_ms = if time_nanos > 0 {
                        Some((time_nanos / 1_000_000) as i64)
                    } else {
                        None
                    };
                    let val = dp
                        .get("asDouble")
                        .and_then(serde_json::Value::as_f64)
                        .or_else(|| {
                            dp.get("asInt")
                                .and_then(|n| {
                                    n.as_f64()
                                        .or_else(|| n.as_str().and_then(|s| s.parse::<f64>().ok()))
                                })
                        })
                        .or_else(|| dp.get("sum").and_then(serde_json::Value::as_f64))
                        .or_else(|| {
                            dp.get("count")
                                .and_then(|n| {
                                    n.as_f64()
                                        .or_else(|| n.as_str().and_then(|s| s.parse::<f64>().ok()))
                                })
                        })
                        .unwrap_or(0.0);
                    let mut fields = extract_otlp_attrs(dp.get("attributes"));
                    fields.push(("metric_type".to_owned(), kind_lbl.to_owned()));
                    fields.push(("metric_name".to_owned(), name.to_owned()));
                    let dur_ms = if name.contains("duration") || name.contains("latency") {
                        Some(if name.contains("seconds") {
                            (val * 1000.0 * 100.0).round() / 100.0
                        } else {
                            (val * 100.0).round() / 100.0
                        })
                    } else {
                        None
                    };
                    entries.push(LogEntry {
                        timestamp_ms: epoch_ms,
                        timestamp_str: epoch_ms.map(format_epoch_ms_iso),
                        severity: "INFO".to_owned(),
                        service: svc.clone(),
                        message: format!("{name}={val}"),
                        duration_ms: dur_ms,
                        value: Some(val),
                        fields,
                        ..LogEntry::default()
                    });
                }
            }
        }
    }
}

fn extract_otlp_service(resource_wrapper: &serde_json::Value) -> String {
    let attrs = resource_wrapper
        .get("resource")
        .and_then(|r| r.get("attributes"));
    let parsed = extract_otlp_attrs(attrs);
    find_field(&parsed, "service.name")
        .unwrap_or("otlp-service")
        .to_owned()
}

fn extract_otlp_attrs(attrs: Option<&serde_json::Value>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(arr) = attrs.and_then(serde_json::Value::as_array) else {
        return out;
    };
    for kv in arr.iter().take(MAX_FIELDS_PER_ENTRY) {
        let Some(k) = kv.get("key").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let v = kv
            .get("value")
            .and_then(|vo| {
                vo.get("stringValue")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| {
                        vo.get("intValue")
                            .and_then(|n| n.as_str().map(str::to_owned).or_else(|| n.as_i64().map(|x| x.to_string())))
                    })
                    .or_else(|| vo.get("doubleValue").and_then(serde_json::Value::as_f64).map(|x| x.to_string()))
                    .or_else(|| vo.get("boolValue").and_then(serde_json::Value::as_bool).map(|b| b.to_string()))
            })
            .unwrap_or_default();
        out.push((k.to_owned(), v));
    }
    out
}

fn parse_json_u64(v: Option<&serde_json::Value>) -> Option<u64> {
    let v = v?;
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
}

// 7. Chrome Trace Event JSON (`{"traceEvents":[...]}` or `[...]`)
fn parse_chrome_trace(text: &str) -> Result<LogDoc> {
    let val: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| Error::codec("ctrace", format!("invalid Chrome Trace JSON: {e}")))?;
    let arr = val
        .get("traceEvents")
        .and_then(serde_json::Value::as_array)
        .or_else(|| val.as_array())
        .ok_or_else(|| Error::codec("ctrace", "expected `traceEvents` array or top-level JSON array"))?;

    let mut entries = Vec::new();
    for ev in arr.iter().take(MAX_LOG_ENTRIES) {
        let Some(obj) = ev.as_object() else {
            continue;
        };
        let name = obj
            .get("name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("event")
            .to_owned();
        let cat = obj
            .get("cat")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("trace")
            .to_owned();
        let ts_us = obj.get("ts").and_then(serde_json::Value::as_f64).unwrap_or(0.0);
        let raw_micros = obj.get("dur").and_then(serde_json::Value::as_f64);
        let elapsed_ms = raw_micros.map(|d| ((d / 1000.0) * 100.0).round() / 100.0);
        let mut fields = Vec::new();
        if let Some(ph) = obj.get("ph").and_then(serde_json::Value::as_str) {
            fields.push(("ph".to_owned(), ph.to_owned()));
        }
        if let Some(pid) = obj.get("pid").and_then(serde_json::Value::as_i64) {
            fields.push(("pid".to_owned(), pid.to_string()));
        }
        if let Some(tid) = obj.get("tid").and_then(serde_json::Value::as_i64) {
            fields.push(("tid".to_owned(), tid.to_string()));
        }
        if let Some(args) = obj.get("args").and_then(serde_json::Value::as_object) {
            for (k, v) in args.iter().take(MAX_FIELDS_PER_ENTRY.saturating_sub(fields.len())) {
                let sv = v
                    .as_str()
                    .map_or_else(|| v.to_string(), str::to_owned);
                fields.push((k.clone(), sv));
            }
        }
        let sev = if name.to_ascii_lowercase().contains("err") || name.to_ascii_lowercase().contains("fail") {
            "ERROR"
        } else {
            "INFO"
        };
        entries.push(LogEntry {
            timestamp_ms: Some((ts_us / 1000.0).round() as i64),
            timestamp_str: Some(format!("{ts_us:.0}us")),
            severity: sev.to_owned(),
            service: cat,
            message: name,
            duration_ms: elapsed_ms,
            fields,
            ..LogEntry::default()
        });
    }
    if entries.is_empty() {
        return Err(Error::codec("ctrace", "no trace events found in Chrome Trace JSON"));
    }
    Ok(LogDoc {
        log_kind: "trace".to_owned(),
        title: Some("Chrome Trace Profile".to_owned()),
        entries,
    })
}

// 8. Folded Flamegraph Stacks (`main;worker;parse 140`)
fn parse_folded(text: &str) -> Result<LogDoc> {
    let mut entries = Vec::new();
    for raw_line in text.lines() {
        if entries.len() >= MAX_LOG_ENTRIES {
            break;
        }
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((stack, count_str)) = line.rsplit_once(' ') else {
            continue;
        };
        let Ok(samples) = count_str.trim().parse::<f64>() else {
            continue;
        };
        if !samples.is_finite() || samples < 0.0 {
            continue;
        }
        let root = stack
            .split(';')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("root")
            .to_owned();
        let depth = stack.split(';').count();
        entries.push(LogEntry {
            severity: "INFO".to_owned(),
            service: root,
            message: stack.trim().to_owned(),
            duration_ms: Some(samples),
            value: Some(samples),
            fields: vec![
                ("samples".to_owned(), format!("{samples:.0}")),
                ("depth".to_owned(), depth.to_string()),
            ],
            ..LogEntry::default()
        });
    }
    if entries.is_empty() {
        return Err(Error::codec("folded", "no valid collapsed flamegraph stack lines found"));
    }
    Ok(LogDoc {
        log_kind: "flamegraph".to_owned(),
        title: Some("CPU Flamegraph Stacks".to_owned()),
        entries,
    })
}

// 9. Prometheus / OpenMetrics Exposition Format
#[expect(clippy::too_many_lines, reason = "parses Prometheus HELP/TYPE metadata and labeled metric samples")]
fn parse_prom(text: &str) -> Result<LogDoc> {
    let mut entries = Vec::new();
    let mut help_map: BTreeMap<String, String> = BTreeMap::new();
    let mut type_map: BTreeMap<String, String> = BTreeMap::new();

    for raw_line in text.lines() {
        if entries.len() >= MAX_LOG_ENTRIES {
            break;
        }
        let line = raw_line.trim();
        if line.is_empty() || line == "# EOF" {
            continue;
        }
        if let Some(rest) = line.strip_prefix("# HELP ") {
            if let Some((m, desc)) = rest.split_once(' ') {
                help_map.insert(m.trim().to_owned(), desc.trim().to_owned());
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("# TYPE ") {
            if let Some((m, kind)) = rest.split_once(' ') {
                type_map.insert(m.trim().to_owned(), kind.trim().to_owned());
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }

        // metric_name{label="val",...} value [timestamp]
        let (metric_name, labels_str, rest) = if let Some(lb) = line.find('{') {
            let Some(rb_rel) = line[lb + 1..].find('}') else {
                continue;
            };
            let rb = lb + 1 + rb_rel;
            (&line[..lb], Some(&line[lb + 1..rb]), line[rb + 1..].trim())
        } else {
            let Some((m, r)) = line.split_once(char::is_whitespace) else {
                continue;
            };
            (m, None, r.trim())
        };
        let mut rtoks = rest.split_whitespace();
        let Some(val_str) = rtoks.next() else {
            continue;
        };
        let Ok(num) = val_str.parse::<f64>() else {
            continue;
        };
        if !num.is_finite() {
            continue;
        }
        let ts_ms = rtoks.next().and_then(|t| t.parse::<i64>().ok());

        let mut fields = Vec::new();
        if let Some(lstr) = labels_str {
            for pair in parse_kv_pairs(lstr, ',') {
                fields.push(pair);
            }
        }
        let base_metric = metric_name
            .strip_suffix("_bucket")
            .or_else(|| metric_name.strip_suffix("_sum"))
            .or_else(|| metric_name.strip_suffix("_count"))
            .unwrap_or(metric_name);
        if let Some(tp) = type_map.get(metric_name).or_else(|| type_map.get(base_metric)) {
            fields.push(("metric_type".to_owned(), tp.clone()));
        }
        fields.push(("metric_name".to_owned(), metric_name.to_owned()));
        let service = find_field(&fields, "service")
            .or_else(|| find_field(&fields, "job"))
            .or_else(|| find_field(&fields, "instance"))
            .unwrap_or("prometheus")
            .to_owned();
        let status = find_field(&fields, "status")
            .or_else(|| find_field(&fields, "code"))
            .and_then(|s| s.parse::<u16>().ok());
        let sev = match status {
            Some(s) if s >= 500 => "ERROR",
            Some(s) if s >= 400 => "WARN",
            _ => "INFO",
        };
        let dur_ms = if metric_name.ends_with("_bucket") || metric_name.ends_with("_count") {
            None
        } else if metric_name.contains("duration_seconds") || metric_name.contains("latency_seconds") {
            Some((num * 1000.0 * 100.0).round() / 100.0)
        } else if metric_name.contains("_ms") {
            Some((num * 100.0).round() / 100.0)
        } else {
            None
        };
        let desc_suffix = help_map
            .get(metric_name)
            .or_else(|| help_map.get(base_metric))
            .map_or_else(String::new, |h| format!(" ({h})"));
        entries.push(LogEntry {
            timestamp_ms: ts_ms,
            timestamp_str: ts_ms.map(format_epoch_ms_iso),
            severity: sev.to_owned(),
            service,
            message: format!("{metric_name}={num}{desc_suffix}"),
            status,
            duration_ms: dur_ms,
            value: Some(num),
            fields,
            ..LogEntry::default()
        });
    }
    if entries.is_empty() {
        return Err(Error::codec("prom", "no valid Prometheus/OpenMetrics metric samples found"));
    }
    Ok(LogDoc {
        log_kind: "metrics".to_owned(),
        title: Some("Prometheus Metrics".to_owned()),
        entries,
    })
}

// ---------------------------------------------------------------------------
// 8 Symbolic Operations
// ---------------------------------------------------------------------------

fn severity_rank(sev: &str) -> u8 {
    match sev.trim().to_ascii_uppercase().as_str() {
        "TRACE" => 0,
        "DEBUG" => 1,
        "WARN" | "WARNING" => 3,
        "ERROR" | "ERR" => 4,
        "FATAL" | "CRIT" | "CRITICAL" | "ALERT" | "EMERG" => 5,
        _ => 2,
    }
}

fn normalize_severity(sev: &str) -> String {
    match sev.trim().to_ascii_uppercase().as_str() {
        "TRACE" => "TRACE",
        "DEBUG" | "DBG" => "DEBUG",
        "WARN" | "WARNING" => "WARN",
        "ERROR" | "ERR" => "ERROR",
        "FATAL" | "CRIT" | "CRITICAL" | "ALERT" | "EMERG" => "FATAL",
        _ => "INFO",
    }
    .to_owned()
}

fn apply_filter(
    doc: &mut LogDoc,
    min_severity: Option<&str>,
    service: Option<&str>,
    query: Option<&str>,
    min_status: Option<u16>,
    max_status: Option<u16>,
) {
    let min_rank = min_severity.map(severity_rank);
    let svc_q = service.map(str::to_ascii_lowercase);
    let txt_q = query.map(str::to_ascii_lowercase);

    doc.entries.retain(|e| {
        if let Some(r) = min_rank
            && severity_rank(&e.severity) < r
        {
            return false;
        }
        if let Some(sq) = &svc_q {
            let hit = e.service.to_ascii_lowercase().contains(sq)
                || e.host
                    .as_deref()
                    .is_some_and(|h| h.to_ascii_lowercase().contains(sq));
            if !hit {
                return false;
            }
        }
        if let Some(tq) = &txt_q {
            let hit = e.message.to_ascii_lowercase().contains(tq)
                || e.service.to_ascii_lowercase().contains(tq)
                || e.fields
                    .iter()
                    .any(|(k, v)| k.to_ascii_lowercase().contains(tq) || v.to_ascii_lowercase().contains(tq));
            if !hit {
                return false;
            }
        }
        if let Some(lo) = min_status
            && e.status.is_none_or(|s| s < lo)
        {
            return false;
        }
        if let Some(hi) = max_status
            && e.status.is_none_or(|s| s > hi)
        {
            return false;
        }
        true
    });
}

fn apply_redact_pii(
    doc: &mut LogDoc,
    redact_emails: bool,
    redact_tokens: bool,
    redact_ips: bool,
) -> usize {
    let mut hits = 0usize;
    let scrub = |text: &str, total: &mut usize| -> String {
        let mut s = text.to_owned();
        if redact_emails {
            let (next, h) = redact_emails_in_str(&s);
            s = next;
            *total += h;
        }
        if redact_tokens {
            let (next, h) = redact_tokens_in_str(&s);
            s = next;
            *total += h;
        }
        if redact_ips {
            let (next, h) = redact_ipv4_in_str(&s);
            s = next;
            *total += h;
        }
        s
    };

    for entry in &mut doc.entries {
        entry.message = scrub(&entry.message, &mut hits);
        if let Some(host) = entry.host.as_mut() {
            *host = scrub(host, &mut hits);
        }
        for (k, v) in &mut entry.fields {
            if redact_tokens && is_secret_field_name(k) && v != "[REDACTED_TOKEN]" {
                "[REDACTED_TOKEN]".clone_into(v);
                hits += 1;
            } else {
                *v = scrub(v, &mut hits);
            }
        }
    }
    hits
}

fn apply_dedupe(doc: &mut LogDoc) {
    if doc.log_kind == "flamegraph" {
        let mut sums: BTreeMap<String, LogEntry> = BTreeMap::new();
        for entry in doc.entries.drain(..) {
            sums.entry(entry.message.clone())
                .and_modify(|existing| {
                    let add = entry.value.unwrap_or(1.0);
                    let next = existing.value.unwrap_or(0.0) + add;
                    existing.value = Some(next);
                    existing.duration_ms = Some(next);
                })
                .or_insert(entry);
        }
        doc.entries = sums.into_values().collect();
        return;
    }

    let mut seen = BTreeSet::new();
    doc.entries.retain(|e| {
        let key = format!(
            "{}|{}|{}",
            e.service.to_ascii_lowercase(),
            e.severity,
            e.message.trim()
        );
        seen.insert(key)
    });
}

fn apply_sort(doc: &mut LogDoc, by: &str, descending: bool) {
    match by.trim().to_ascii_lowercase().as_str() {
        "severity" | "level" => doc.entries.sort_by_key(|e| severity_rank(&e.severity)),
        "duration" | "latency" => doc.entries.sort_by(|a, b| {
            a.duration_ms
                .unwrap_or(0.0)
                .total_cmp(&b.duration_ms.unwrap_or(0.0))
        }),
        "value" | "samples" => doc.entries.sort_by(|a, b| {
            a.value
                .unwrap_or(0.0)
                .total_cmp(&b.value.unwrap_or(0.0))
        }),
        _ => doc.entries.sort_by_key(|e| e.timestamp_ms.unwrap_or(0)),
    }
    if descending {
        doc.entries.reverse();
    }
}

fn apply_time_shift(doc: &mut LogDoc, offset_ms: i64) -> usize {
    let mut shifted = 0usize;
    for entry in &mut doc.entries {
        if let Some(ms) = entry.timestamp_ms {
            let next = ms.saturating_add(offset_ms);
            entry.timestamp_ms = Some(next);
            entry.timestamp_str = Some(format_epoch_ms_iso(next));
            shifted += 1;
        }
    }
    shifted
}

fn apply_extract_fields(doc: &mut LogDoc, keep_fields: &[String]) -> usize {
    let mut count = 0usize;
    let keep: Vec<String> = keep_fields
        .iter()
        .map(|k| k.trim().to_ascii_lowercase())
        .filter(|k| !k.is_empty())
        .collect();

    for entry in &mut doc.entries {
        let parsed = parse_kv_pairs(&entry.message, ' ');
        for (k, v) in parsed {
            if entry.fields.len() >= MAX_FIELDS_PER_ENTRY {
                break;
            }
            if !entry.fields.iter().any(|(ek, _)| ek.eq_ignore_ascii_case(&k)) {
                entry.fields.push((k, v));
                count += 1;
            }
        }
        if !keep.is_empty() {
            let before = entry.fields.len();
            entry
                .fields
                .retain(|(k, _)| keep.iter().any(|kf| kf == &k.to_ascii_lowercase()));
            count += before.saturating_sub(entry.fields.len());
        }
    }
    count
}

fn apply_sample(doc: &mut LogDoc, every_n: usize, keep_errors: bool) {
    let n = every_n.max(1);
    let mut idx = 0usize;
    doc.entries.retain(|e| {
        let cur = idx;
        idx += 1;
        if keep_errors && severity_rank(&e.severity) >= 4 {
            return true;
        }
        cur % n == 0
    });
}

fn apply_anonymize_ip(doc: &mut LogDoc, prefix_bits: u8) -> usize {
    let mut masked = 0usize;
    for entry in &mut doc.entries {
        let (next_msg, h1) = anonymize_ipv4_in_str(&entry.message, prefix_bits);
        entry.message = next_msg;
        masked += h1;
        if let Some(host) = entry.host.as_mut() {
            let (next_host, h2) = anonymize_ipv4_in_str(host, prefix_bits);
            *host = next_host;
            masked += h2;
        }
        for (_, v) in &mut entry.fields {
            let (next_v, h3) = anonymize_ipv4_in_str(v, prefix_bits);
            *v = next_v;
            masked += h3;
        }
    }
    masked
}

fn apply_correlate_trace(doc: &mut LogDoc, trace_filter: Option<&str>) {
    if let Some(tid) = trace_filter.map(str::trim).filter(|s| !s.is_empty()) {
        let needle = tid.to_ascii_lowercase();
        let matched: Vec<LogEntry> = doc
            .entries
            .iter()
            .filter(|e| {
                e.trace_id
                    .as_deref()
                    .is_some_and(|t| t.to_ascii_lowercase().contains(&needle))
            })
            .cloned()
            .collect();
        if !matched.is_empty() {
            doc.entries = matched;
        }
    }

    let ordered = order_trace_tree(&doc.entries);
    doc.entries = ordered
        .into_iter()
        .map(|(idx, depth)| {
            let mut e = doc.entries[idx].clone();
            if let Some((_, val)) = e
                .fields
                .iter_mut()
                .find(|(k, _)| k.eq_ignore_ascii_case("span_depth"))
            {
                *val = depth.to_string();
            } else if e.fields.len() < MAX_FIELDS_PER_ENTRY {
                e.fields.push(("span_depth".to_owned(), depth.to_string()));
            }
            e
        })
        .collect();
}

fn order_trace_tree(entries: &[LogEntry]) -> Vec<(usize, usize)> {
    let n = entries.len();
    if n == 0 {
        return Vec::new();
    }
    let mut span_index: BTreeMap<String, usize> = BTreeMap::new();
    for (i, e) in entries.iter().enumerate() {
        if let Some(sid) = e.span_id.as_deref().filter(|s| !s.is_empty()) {
            span_index.entry(sid.to_owned()).or_insert(i);
        }
    }

    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut roots: Vec<usize> = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        if let Some(pid) = e.parent_span_id.as_deref().filter(|s| !s.is_empty())
            && let Some(&parent_idx) = span_index.get(pid)
            && parent_idx != i
        {
            children[parent_idx].push(i);
            continue;
        }
        roots.push(i);
    }

    let cmp_entry = |a: &usize, b: &usize| {
        let ea = &entries[*a];
        let eb = &entries[*b];
        ea.trace_id
            .as_deref()
            .unwrap_or("")
            .cmp(eb.trace_id.as_deref().unwrap_or(""))
            .then_with(|| {
                ea.timestamp_ms
                    .unwrap_or(0)
                    .cmp(&eb.timestamp_ms.unwrap_or(0))
            })
            .then_with(|| a.cmp(b))
    };
    roots.sort_by(cmp_entry);
    for ch in &mut children {
        ch.sort_by(cmp_entry);
    }

    let mut visited = vec![false; n];
    let mut result = Vec::with_capacity(n);
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for &r in roots.iter().rev() {
        stack.push((r, 0));
    }
    while let Some((idx, depth)) = stack.pop() {
        if visited[idx] {
            continue;
        }
        visited[idx] = true;
        result.push((idx, depth));
        for &ch in children[idx].iter().rev() {
            if !visited[ch] {
                stack.push((ch, depth + 1));
            }
        }
    }
    for (idx, was_seen) in visited.iter().enumerate() {
        if !was_seen {
            result.push((idx, 0));
        }
    }
    result
}

fn apply_cluster_patterns(doc: &mut LogDoc, min_count: usize) {
    struct ClusterAcc {
        service: String,
        template: String,
        severity: String,
        count: usize,
        dur_sum: f64,
        dur_count: usize,
        first_ts: Option<i64>,
        first_ts_str: Option<String>,
        status: Option<u16>,
    }

    let mut groups: BTreeMap<(String, String), ClusterAcc> = BTreeMap::new();
    for e in &doc.entries {
        let tmpl = normalize_log_template(&e.message);
        let key = (e.service.to_ascii_lowercase(), tmpl.clone());
        let acc = groups.entry(key).or_insert_with(|| ClusterAcc {
            service: e.service.clone(),
            template: tmpl,
            severity: normalize_severity(&e.severity),
            count: 0,
            dur_sum: 0.0,
            dur_count: 0,
            first_ts: e.timestamp_ms,
            first_ts_str: e.timestamp_str.clone(),
            status: e.status,
        });
        acc.count += 1;
        let sev_n = normalize_severity(&e.severity);
        if severity_rank(&sev_n) > severity_rank(&acc.severity) {
            acc.severity = sev_n;
        }
        if let Some(d) = e.duration_ms
            && d.is_finite()
        {
            acc.dur_sum += d;
            acc.dur_count += 1;
        }
    }

    let mut list: Vec<ClusterAcc> = groups.into_values().collect();
    list.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.template.cmp(&b.template))
    });
    let filtered: Vec<ClusterAcc> = list
        .iter()
        .filter(|c| c.count >= min_count)
        .map(|c| ClusterAcc {
            service: c.service.clone(),
            template: c.template.clone(),
            severity: c.severity.clone(),
            count: c.count,
            dur_sum: c.dur_sum,
            dur_count: c.dur_count,
            first_ts: c.first_ts,
            first_ts_str: c.first_ts_str.clone(),
            status: c.status,
        })
        .collect();
    let chosen = if filtered.is_empty() {
        list.into_iter().take(1).collect()
    } else {
        filtered
    };

    doc.entries = chosen
        .into_iter()
        .map(|c| {
            let avg_dur = if c.dur_count > 0 {
                Some(((c.dur_sum / (c.dur_count as f64)) * 100.0).round() / 100.0)
            } else {
                None
            };
            LogEntry {
                timestamp_ms: c.first_ts,
                timestamp_str: c.first_ts_str,
                severity: c.severity,
                service: c.service,
                message: format!("[{}x] {}", c.count, c.template),
                status: c.status,
                duration_ms: avg_dur,
                value: Some(c.count as f64),
                fields: vec![
                    ("pattern_count".to_owned(), c.count.to_string()),
                    ("template".to_owned(), c.template),
                ],
                ..LogEntry::default()
            }
        })
        .collect();
}

/// Normalizes a log message into a Drain-style template by replacing variable tokens
/// (emails, `IPv4s`, UUIDs, long hex IDs, and standalone numbers) with typed placeholders.
fn normalize_log_template(msg: &str) -> String {
    let (s1, _) = redact_emails_in_str(msg);
    let (s2, _) = redact_ipv4_in_str(&s1);
    let mut out = Vec::new();
    for raw_tok in s2.split_whitespace().take(40) {
        if raw_tok == "[REDACTED_EMAIL]" {
            out.push("<EMAIL>".to_owned());
        } else if raw_tok == "[REDACTED_IP]" {
            out.push("<IP>".to_owned());
        } else if is_uuid_token(raw_tok) {
            out.push("<UUID>".to_owned());
        } else if is_long_hex_token(raw_tok) {
            out.push("<HEX>".to_owned());
        } else if is_numeric_token(raw_tok) {
            out.push("<NUM>".to_owned());
        } else if let Some((k, v)) = raw_tok.split_once('=')
            && !k.is_empty()
            && (is_numeric_token(v) || is_long_hex_token(v) || is_uuid_token(v))
        {
            out.push(format!("{k}=<VAL>"));
        } else {
            out.push(raw_tok.to_owned());
        }
    }
    truncate_str(&out.join(" "), 96)
}

fn is_uuid_token(tok: &str) -> bool {
    let t = tok.trim_matches(|c: char| matches!(c, ',' | ';' | '"' | '\'' | '(' | ')'));
    let b = t.as_bytes();
    b.len() == 36
        && b[8] == b'-'
        && b[13] == b'-'
        && b[18] == b'-'
        && b[23] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| matches!(i, 8 | 13 | 18 | 23) || c.is_ascii_hexdigit())
}

fn is_long_hex_token(tok: &str) -> bool {
    let t = tok
        .trim_matches(|c: char| matches!(c, ',' | ';' | '"' | '\'' | '(' | ')'))
        .strip_prefix("0x")
        .unwrap_or(tok);
    t.len() >= 8 && t.bytes().all(|b| b.is_ascii_hexdigit()) && t.bytes().any(|b| b.is_ascii_digit())
}

fn is_numeric_token(tok: &str) -> bool {
    let t = tok
        .trim_matches(|c: char| matches!(c, ',' | ';' | '"' | '\'' | '(' | ')' | '[' | ']'))
        .trim_end_matches("ms")
        .trim_end_matches('%');
    !t.is_empty() && t.parse::<f64>().is_ok()
}

fn estimate_prom_histogram_quantiles(entries: &[LogEntry]) -> Option<(f64, f64, f64)> {
    let mut by_metric: BTreeMap<String, BTreeMap<String, (f64, f64)>> = BTreeMap::new();
    for e in entries {
        let Some(mname) = find_field(&e.fields, "metric_name") else {
            continue;
        };
        if !mname.ends_with("_bucket") {
            continue;
        }
        let Some(le_str) = find_field(&e.fields, "le") else {
            continue;
        };
        let Some(count) = e.value.filter(|v| v.is_finite() && *v >= 0.0) else {
            continue;
        };
        let bound = if le_str == "+Inf" || le_str.eq_ignore_ascii_case("inf") {
            f64::INFINITY
        } else if let Ok(v) = le_str.parse::<f64>() {
            v
        } else {
            continue;
        };
        by_metric
            .entry(mname.to_owned())
            .or_default()
            .entry(le_str.to_owned())
            .and_modify(|(_, c)| *c += count)
            .or_insert((bound, count));
    }
    let (mname, bucket_map) = by_metric.into_iter().next()?;
    let mut buckets: Vec<(f64, f64)> = bucket_map.into_values().collect();
    buckets.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total = buckets.last().map_or(0.0, |(_, c)| *c);
    if total <= 0.0 || buckets.len() < 2 {
        return None;
    }
    let mult = if mname.contains("_seconds") { 1000.0 } else { 1.0 };
    let interp = |q: f64| -> f64 {
        let rank = q * total;
        let mut prev_bound = 0.0f64;
        let mut prev_count = 0.0f64;
        for &(bound, count) in &buckets {
            if count >= rank {
                if !bound.is_finite() {
                    return (prev_bound * mult * 100.0).round() / 100.0;
                }
                let span = (count - prev_count).max(1e-9);
                let frac = ((rank - prev_count) / span).clamp(0.0, 1.0);
                let val = prev_bound + frac * (bound - prev_bound);
                return (val * mult * 100.0).round() / 100.0;
            }
            if bound.is_finite() {
                prev_bound = bound;
            }
            prev_count = count;
        }
        (prev_bound * mult * 100.0).round() / 100.0
    };
    Some((interp(0.50), interp(0.95), interp(0.99)))
}

fn compute_critical_path_ms(doc: &LogDoc, total_duration_ms: f64) -> Option<f64> {
    if doc.log_kind == "flamegraph" {
        return (total_duration_ms > 0.0).then_some((total_duration_ms * 100.0).round() / 100.0);
    }
    if doc.log_kind != "trace" {
        return None;
    }
    let mut by_trace: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    let mut max_dur = 0.0f64;
    for e in &doc.entries {
        let dur = e.duration_ms.filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.0);
        if dur > max_dur {
            max_dur = dur;
        }
        if let Some(ts) = e.timestamp_ms {
            let start = ts as f64;
            let end = start + dur;
            let tid = e.trace_id.as_deref().unwrap_or("default");
            by_trace
                .entry(tid)
                .and_modify(|(lo, hi)| {
                    if start < *lo {
                        *lo = start;
                    }
                    if end > *hi {
                        *hi = end;
                    }
                })
                .or_insert((start, end));
        }
    }
    let span_wall = by_trace
        .values()
        .map(|(lo, hi)| (hi - lo).max(0.0))
        .fold(0.0f64, f64::max);
    let best = span_wall.max(max_dur);
    (best > 0.0).then_some((best * 100.0).round() / 100.0)
}

// ---------------------------------------------------------------------------
// Inspection builder
// ---------------------------------------------------------------------------

pub(crate) fn build_log_info(doc: &LogDoc) -> LogInfo {
    let mut error_count = 0usize;
    let mut warn_count = 0usize;
    let mut pii_findings = 0usize;
    let mut total_duration_ms = 0.0f64;
    let mut durations = Vec::new();
    let mut services = BTreeSet::new();
    let mut trace_ids = BTreeSet::new();
    let mut sev_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut pattern_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut metric_type_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut preview_entries = Vec::new();

    for entry in &doc.entries {
        let sev_norm = normalize_severity(&entry.severity);
        *sev_counts.entry(sev_norm.clone()).or_insert(0) += 1;
        match sev_norm.as_str() {
            "ERROR" | "FATAL" => error_count += 1,
            "WARN" => warn_count += 1,
            _ => {}
        }
        if !entry.service.is_empty() {
            services.insert(entry.service.clone());
        }
        if let Some(tid) = entry.trace_id.as_deref().filter(|s| !s.is_empty()) {
            trace_ids.insert(tid.to_owned());
        }
        if !entry.message.trim().is_empty() {
            *pattern_counts
                .entry(normalize_log_template(&entry.message))
                .or_insert(0) += 1;
        }
        if let Some(mtype) = find_field(&entry.fields, "metric_type") {
            *metric_type_counts.entry(mtype.to_owned()).or_insert(0) += 1;
        }
        if let Some(ms) = entry.duration_ms
            && ms.is_finite()
            && ms > 0.0
        {
            total_duration_ms += ms;
            durations.push(ms);
        }

        let (_, eh) = redact_emails_in_str(&entry.message);
        let (_, th) = redact_tokens_in_str(&entry.message);
        let (_, ih) = redact_ipv4_in_str(&entry.message);
        pii_findings += eh + th + ih;
        if let Some(h) = &entry.host {
            let (_, hih) = redact_ipv4_in_str(h);
            pii_findings += hih;
        }
        for (k, v) in &entry.fields {
            if is_secret_field_name(k) && v != "[REDACTED_TOKEN]" {
                pii_findings += 1;
            } else {
                let (_, feh) = redact_emails_in_str(v);
                let (_, fth) = redact_tokens_in_str(v);
                let (_, fih) = redact_ipv4_in_str(v);
                pii_findings += feh + fth + fih;
            }
        }

        if preview_entries.len() < 24 {
            preview_entries.push(LogEntryPreview {
                timestamp: entry.timestamp_str.clone(),
                severity: sev_norm,
                service: truncate_str(&entry.service, 28),
                message: truncate_str(&entry.message, 96),
                status: entry.status,
                duration_ms: entry.duration_ms,
                value: entry.value,
            });
        }
    }

    durations.sort_by(f64::total_cmp);
    let hist_q = estimate_prom_histogram_quantiles(&doc.entries);
    let p50_ms = compute_percentile(&durations, 0.50).or_else(|| hist_q.map(|q| q.0));
    let p95_ms = compute_percentile(&durations, 0.95).or_else(|| hist_q.map(|q| q.1));
    let p99_ms = compute_percentile(&durations, 0.99).or_else(|| hist_q.map(|q| q.2));

    let mut pattern_clusters: Vec<(String, usize)> = pattern_counts.into_iter().collect();
    pattern_clusters.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    pattern_clusters.truncate(8);

    let critical_path_ms = compute_critical_path_ms(doc, total_duration_ms);

    LogInfo {
        log_kind: doc.log_kind.clone(),
        entry_count: doc.entries.len(),
        error_count,
        warn_count,
        pii_findings,
        total_duration_ms: (total_duration_ms * 100.0).round() / 100.0,
        p50_ms,
        p95_ms,
        p99_ms,
        services: services.into_iter().take(16).collect(),
        severities: sev_counts.into_iter().collect(),
        trace_count: trace_ids.len(),
        critical_path_ms,
        pattern_clusters,
        metric_types: metric_type_counts.into_iter().collect(),
        preview_entries,
    }
}

// ---------------------------------------------------------------------------
// Encoders across all 9 formats + JSON, CSV, Markdown, HTML, SVG, PNG
// ---------------------------------------------------------------------------

fn encode_logs(doc: &LogDoc, target: Format) -> Result<Vec<u8>> {
    let info = build_log_info(doc);
    match target {
        Format::Syslog => Ok(encode_syslog(doc)),
        Format::Cef => Ok(encode_cef(doc)),
        Format::Leef => Ok(encode_leef(doc)),
        Format::Clf => Ok(encode_clf(doc)),
        Format::Logfmt => Ok(encode_logfmt(doc)),
        Format::Otlp => Ok(encode_otlp(doc)),
        Format::ChromeTrace => Ok(encode_chrome_trace(doc)),
        Format::Folded => Ok(encode_folded(doc)),
        Format::Prom => Ok(encode_prom(doc)),
        Format::JsonData => Ok(encode_json_report(doc, &info).into_bytes()),
        Format::Csv => Ok(encode_csv_report(doc).into_bytes()),
        Format::Markdown => Ok(encode_markdown_report(doc, &info).into_bytes()),
        Format::Html => Ok(encode_html_report(doc, &info).into_bytes()),
        Format::Svg => Ok(render_log_svg(doc, &info).into_bytes()),
        Format::Png => {
            let svg = render_log_svg(doc, &info);
            let res = crate::engines::svg::process(svg.as_bytes(), Format::Png, &[], None)?;
            Ok(res.0)
        }
        _ => Err(Error::UnsupportedConversion {
            from: Format::Logfmt.to_string(),
            to: target.to_string(),
        }),
    }
}

fn encode_syslog(doc: &LogDoc) -> Vec<u8> {
    let mut out = String::new();
    for (idx, e) in doc.entries.iter().enumerate() {
        let sev_code: u16 = match e.severity.as_str() {
            "FATAL" => 2,
            "ERROR" => 3,
            "WARN" => 4,
            "DEBUG" | "TRACE" => 7,
            _ => 6,
        };
        let pri = 16 * 8 + sev_code;
        let ts = e
            .timestamp_str
            .as_deref()
            .filter(|s| !s.is_empty() && !s.contains(' '))
            .unwrap_or("2026-12-27T00:00:00Z");
        let host = e
            .host
            .as_deref()
            .filter(|s| !s.is_empty() && !s.contains(' '))
            .unwrap_or("localhost");
        let svc = sanitize_token(&e.service, "app");
        let msg = e.message.replace(['\r', '\n'], " ");
        let _ = writeln!(out, "<{pri}>1 {ts} {host} {svc} {} - - {msg}", idx + 1);
    }
    out.into_bytes()
}

fn encode_cef(doc: &LogDoc) -> Vec<u8> {
    let mut out = String::new();
    for (idx, e) in doc.entries.iter().enumerate() {
        let sev_num = match e.severity.as_str() {
            "FATAL" => 10,
            "ERROR" => 8,
            "WARN" => 5,
            "DEBUG" | "TRACE" => 1,
            _ => 3,
        };
        let svc = e.service.replace('|', "_");
        let name = truncate_str(&e.message.replace(['|', '\r', '\n'], " "), 64);
        let mut ext_parts = Vec::new();
        if let Some(h) = &e.host {
            ext_parts.push(format!("shost={}", h.replace(' ', "_")));
        }
        if let Some(st) = e.status {
            ext_parts.push(format!("status={st}"));
        }
        if let Some(dur) = e.duration_ms {
            ext_parts.push(format!("dur={dur:.2}"));
        }
        if let Some(ts) = &e.timestamp_str {
            ext_parts.push(format!("rt={}", ts.replace(' ', "_")));
        }
        let clean_msg = e.message.replace(['\r', '\n'], " ");
        ext_parts.push(format!("msg={clean_msg}"));
        let _ = writeln!(
            out,
            "CEF:0|Export2|{svc}|1.0|EV{}|{name}|{sev_num}|{}",
            idx + 1,
            ext_parts.join(" ")
        );
    }
    out.into_bytes()
}

fn encode_leef(doc: &LogDoc) -> Vec<u8> {
    let mut out = String::new();
    for (idx, e) in doc.entries.iter().enumerate() {
        let sev_num = match e.severity.as_str() {
            "FATAL" => 10,
            "ERROR" => 8,
            "WARN" => 5,
            "DEBUG" | "TRACE" => 1,
            _ => 3,
        };
        let svc = e.service.replace('|', "_");
        let mut ext = vec![format!("sev={sev_num}")];
        if let Some(h) = &e.host {
            ext.push(format!("src={}", h.replace('\t', " ")));
        }
        if let Some(ts) = &e.timestamp_str {
            ext.push(format!("devTime={}", ts.replace('\t', " ")));
        }
        ext.push(format!("msg={}", e.message.replace(['\t', '\r', '\n'], " ")));
        let _ = writeln!(out, "LEEF:1.0|Export2|{svc}|1.0|EV{}|{}", idx + 1, ext.join("\t"));
    }
    out.into_bytes()
}

fn encode_clf(doc: &LogDoc) -> Vec<u8> {
    let mut out = String::new();
    for e in &doc.entries {
        let host = e
            .host
            .as_deref()
            .filter(|s| !s.is_empty() && !s.contains(' '))
            .unwrap_or("127.0.0.1");
        let ts = e
            .timestamp_str
            .as_deref()
            .unwrap_or("27/Dec/2026:00:00:00 +0000");
        let req = if e.message.contains("HTTP/") {
            e.message.replace(['"', '\r', '\n'], " ")
        } else {
            let path = sanitize_token(&e.message, "/");
            format!("GET /{path} HTTP/1.1")
        };
        let status = e.status.unwrap_or(match e.severity.as_str() {
            "ERROR" | "FATAL" => 500,
            "WARN" => 400,
            _ => 200,
        });
        let bytes = e.value.map_or(0u64, |v| v.max(0.0).round() as u64);
        let _ = writeln!(out, "{host} - - [{ts}] \"{req}\" {status} {bytes}");
    }
    out.into_bytes()
}

fn encode_logfmt(doc: &LogDoc) -> Vec<u8> {
    let mut out = String::new();
    for e in &doc.entries {
        let mut parts = Vec::new();
        if let Some(ts) = &e.timestamp_str {
            parts.push(format!("ts={}", quote_logfmt(ts)));
        }
        parts.push(format!("level={}", e.severity.to_ascii_lowercase()));
        parts.push(format!("service={}", quote_logfmt(&e.service)));
        if let Some(h) = &e.host {
            parts.push(format!("host={}", quote_logfmt(h)));
        }
        if let Some(st) = e.status {
            parts.push(format!("status={st}"));
        }
        if let Some(dur) = e.duration_ms {
            parts.push(format!("duration_ms={dur:.2}"));
        }
        if let Some(tid) = &e.trace_id {
            parts.push(format!("trace_id={}", quote_logfmt(tid)));
        }
        parts.push(format!("msg={}", quote_logfmt(&e.message)));
        for (k, v) in &e.fields {
            let kl = k.to_ascii_lowercase();
            if matches!(
                kl.as_str(),
                "ts" | "time" | "timestamp" | "level" | "lvl" | "severity" | "service" | "app"
                    | "host" | "status" | "duration_ms" | "trace_id" | "msg" | "message"
            ) {
                continue;
            }
            parts.push(format!("{}={}", sanitize_token(k, "k"), quote_logfmt(v)));
        }
        let _ = writeln!(out, "{}", parts.join(" "));
    }
    out.into_bytes()
}

fn encode_otlp(doc: &LogDoc) -> Vec<u8> {
    let mut by_svc: BTreeMap<&str, Vec<&LogEntry>> = BTreeMap::new();
    for e in &doc.entries {
        by_svc.entry(e.service.as_str()).or_default().push(e);
    }
    let resource_spans: Vec<serde_json::Value> = by_svc
        .into_iter()
        .map(|(svc, list)| {
            let spans: Vec<serde_json::Value> = list
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    let start_ns = e.timestamp_ms.unwrap_or(1_766_793_600_000).max(0) as u64 * 1_000_000;
                    let dur_ns = (e.duration_ms.unwrap_or(1.0).max(0.0) * 1_000_000.0) as u64;
                    let end_ns = start_ns.saturating_add(dur_ns);
                    let code = if severity_rank(&e.severity) >= 4 { 2 } else { 1 };
                    let mut attrs: Vec<serde_json::Value> = e
                        .fields
                        .iter()
                        .map(|(k, v)| serde_json::json!({ "key": k, "value": { "stringValue": v } }))
                        .collect();
                    if let Some(st) = e.status {
                        attrs.push(serde_json::json!({ "key": "http.status_code", "value": { "intValue": st.to_string() } }));
                    }
                    let mut span_obj = serde_json::json!({
                        "traceId": e.trace_id.clone().unwrap_or_else(|| format!("{:032x}", i + 1)),
                        "spanId": e.span_id.clone().unwrap_or_else(|| format!("{:016x}", i + 1)),
                        "name": e.message,
                        "startTimeUnixNano": start_ns.to_string(),
                        "endTimeUnixNano": end_ns.to_string(),
                        "status": { "code": code },
                        "attributes": attrs
                    });
                    if let Some(pid) = &e.parent_span_id
                        && let Some(map) = span_obj.as_object_mut()
                    {
                        map.insert("parentSpanId".to_owned(), serde_json::json!(pid));
                    }
                    span_obj
                })
                .collect();
            serde_json::json!({
                "resource": {
                    "attributes": [
                        { "key": "service.name", "value": { "stringValue": svc } }
                    ]
                },
                "scopeSpans": [
                    {
                        "scope": { "name": "export2" },
                        "spans": spans
                    }
                ]
            })
        })
        .collect();
    let payload = serde_json::json!({ "resourceSpans": resource_spans });
    serde_json::to_vec_pretty(&payload).unwrap_or_else(|_| b"{}".to_vec())
}

fn encode_chrome_trace(doc: &LogDoc) -> Vec<u8> {
    let events: Vec<serde_json::Value> = doc
        .entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let ts_us = e
                .timestamp_ms
                .map_or((i as f64) * 1000.0, |ms| (ms as f64) * 1000.0);
            let dur_us = e.duration_ms.unwrap_or(1.0).max(0.1) * 1000.0;
            let mut args = serde_json::Map::new();
            args.insert("severity".to_owned(), serde_json::json!(e.severity));
            if let Some(st) = e.status {
                args.insert("status".to_owned(), serde_json::json!(st));
            }
            for (k, v) in e.fields.iter().take(16) {
                args.insert(k.clone(), serde_json::json!(v));
            }
            serde_json::json!({
                "name": e.message,
                "cat": e.service,
                "ph": "X",
                "ts": ts_us,
                "dur": dur_us,
                "pid": 1,
                "tid": 1,
                "args": args
            })
        })
        .collect();
    let payload = serde_json::json!({ "traceEvents": events });
    serde_json::to_vec_pretty(&payload).unwrap_or_else(|_| b"{}".to_vec())
}

fn encode_folded(doc: &LogDoc) -> Vec<u8> {
    let mut out = String::new();
    for e in &doc.entries {
        let stack = if e.message.contains(';') {
            e.message.replace(['\r', '\n'], " ")
        } else {
            let svc = sanitize_token(&e.service, "root");
            let leaf = sanitize_token(&e.message, "frame");
            format!("{svc};{leaf}")
        };
        let count = e
            .value
            .or(e.duration_ms)
            .unwrap_or(1.0)
            .max(1.0)
            .round() as u64;
        let _ = writeln!(out, "{stack} {count}");
    }
    out.into_bytes()
}

fn encode_prom(doc: &LogDoc) -> Vec<u8> {
    let mut out = String::from(
        "# HELP export2_telemetry_event Exported telemetry event value or duration in ms\n# TYPE export2_telemetry_event gauge\n",
    );
    for (idx, e) in doc.entries.iter().enumerate() {
        let svc = escape_prom_label(&e.service);
        let sev = escape_prom_label(&e.severity);
        let msg = escape_prom_label(&truncate_str(&e.message, 48));
        let val = e.value.or(e.duration_ms).unwrap_or(1.0);
        let status_lbl = e
            .status
            .map_or_else(String::new, |s| format!(",status=\"{s}\""));
        let _ = writeln!(
            out,
            "export2_telemetry_event{{idx=\"{idx}\",service=\"{svc}\",severity=\"{sev}\"{status_lbl},event=\"{msg}\"}} {val:.2}"
        );
    }
    out.push_str("# EOF\n");
    out.into_bytes()
}

fn encode_json_report(doc: &LogDoc, info: &LogInfo) -> String {
    let items: Vec<serde_json::Value> = doc
        .entries
        .iter()
        .map(|e| {
            serde_json::json!({
                "timestamp": e.timestamp_str,
                "severity": e.severity,
                "service": e.service,
                "host": e.host,
                "message": e.message,
                "status": e.status,
                "duration_ms": e.duration_ms,
                "value": e.value,
                "trace_id": e.trace_id,
                "span_id": e.span_id,
                "parent_span_id": e.parent_span_id,
                "fields": e.fields,
            })
        })
        .collect();
    let val = serde_json::json!({
        "log_kind": info.log_kind,
        "entry_count": info.entry_count,
        "error_count": info.error_count,
        "warn_count": info.warn_count,
        "pii_findings": info.pii_findings,
        "total_duration_ms": info.total_duration_ms,
        "p50_ms": info.p50_ms,
        "p95_ms": info.p95_ms,
        "p99_ms": info.p99_ms,
        "trace_count": info.trace_count,
        "critical_path_ms": info.critical_path_ms,
        "pattern_clusters": info.pattern_clusters,
        "metric_types": info.metric_types,
        "services": info.services,
        "entries": items,
    });
    serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".to_owned())
}

fn encode_csv_report(doc: &LogDoc) -> String {
    let mut out = String::from("timestamp,severity,service,host,status,duration_ms,value,message\n");
    for e in &doc.entries {
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{},{}",
            csv_cell(e.timestamp_str.as_deref().unwrap_or("")),
            csv_cell(&e.severity),
            csv_cell(&e.service),
            csv_cell(e.host.as_deref().unwrap_or("")),
            e.status.map_or_else(String::new, |s| s.to_string()),
            e.duration_ms.map_or_else(String::new, |d| format!("{d:.2}")),
            e.value.map_or_else(String::new, |v| format!("{v:.2}")),
            csv_cell(&e.message),
        );
    }
    out
}

fn encode_markdown_report(doc: &LogDoc, info: &LogInfo) -> String {
    let mut out = String::new();
    let title = doc.title.as_deref().unwrap_or("Telemetry Report");
    let _ = writeln!(out, "# {title}\n");
    let _ = writeln!(
        out,
        "- **Kind:** `{}` | **Entries:** {} | **Errors:** {} | **Warnings:** {} | **PII findings:** {}",
        info.log_kind, info.entry_count, info.error_count, info.warn_count, info.pii_findings
    );
    if let (Some(p50), Some(p95), Some(p99)) = (info.p50_ms, info.p95_ms, info.p99_ms) {
        let _ = writeln!(out, "- **Latency:** P50 `{p50:.1} ms` | P95 `{p95:.1} ms` | P99 `{p99:.1} ms`");
    }
    if info.trace_count > 0 || info.critical_path_ms.is_some() {
        let cp = info
            .critical_path_ms
            .map_or_else(|| "-".to_owned(), |v| format!("{v:.1} ms"));
        let _ = writeln!(
            out,
            "- **Traces:** {} | **Critical Path:** `{cp}` | **Unique Patterns:** {}",
            info.trace_count,
            info.pattern_clusters.len()
        );
    }
    out.push_str("\n| Severity | Service | Duration / Value | Message |\n| :--- | :--- | ---: | :--- |\n");
    for e in doc.entries.iter().take(128) {
        let metric = if let Some(d) = e.duration_ms {
            format!("{d:.1} ms")
        } else if let Some(v) = e.value {
            format!("{v:.2}")
        } else {
            "-".to_owned()
        };
        let _ = writeln!(
            out,
            "| `{}` | `{}` | {} | {} |",
            e.severity,
            e.service.replace('|', "\\|"),
            metric,
            truncate_str(&e.message, 80).replace('|', "\\|")
        );
    }
    out
}

fn encode_html_report(doc: &LogDoc, info: &LogInfo) -> String {
    let svg = render_log_svg(doc, info);
    let title = doc.title.as_deref().unwrap_or("Telemetry Report");
    let mut rows = String::new();
    for e in doc.entries.iter().take(128) {
        let _ = writeln!(
            rows,
            "<tr><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td></tr>",
            xml_escape(&e.severity),
            xml_escape(&e.service),
            e.duration_ms.map_or_else(|| "-".to_owned(), |d| format!("{d:.1} ms")),
            xml_escape(&truncate_str(&e.message, 96)),
        );
    }
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title>\
<style>body{{font-family:system-ui,sans-serif;background:#0b1120;color:#e2e8f0;margin:24px}}\
table{{width:100%;border-collapse:collapse;margin-top:16px}}th,td{{border-bottom:1px solid #1e293b;padding:8px;text-align:left;font-size:13px}}\
code{{color:#38bdf8}}</style></head><body>{svg}<table><thead><tr><th>Severity</th><th>Service</th><th>Duration</th><th>Message</th></tr></thead><tbody>{rows}</tbody></table></body></html>",
        xml_escape(title)
    )
}

// ---------------------------------------------------------------------------
// Dark-Slate Telemetry Timeline / Flamegraph / Metrics SVG Renderer
// ---------------------------------------------------------------------------

pub(crate) fn render_log_svg(doc: &LogDoc, info: &LogInfo) -> String {
    let mut svg = String::with_capacity(8192);
    svg.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 560\" width=\"960\" height=\"560\">");
    svg.push_str("<rect width=\"960\" height=\"560\" rx=\"14\" fill=\"#0b1120\"/>");
    svg.push_str("<rect x=\"1\" y=\"1\" width=\"958\" height=\"558\" rx=\"13\" fill=\"none\" stroke=\"#1e293b\" stroke-width=\"1.5\"/>");

    let kind_badge = info.log_kind.to_uppercase();
    let title = doc.title.as_deref().unwrap_or("Telemetry Stream");
    let _ = writeln!(
        svg,
        "<rect x=\"24\" y=\"20\" width=\"104\" height=\"26\" rx=\"6\" fill=\"#8b5cf6\" fill-opacity=\"0.20\" stroke=\"#a78bfa\" stroke-width=\"1\"/>\
<text x=\"76\" y=\"37\" text-anchor=\"middle\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"700\" fill=\"#c4b5fd\">{}</text>",
        xml_escape(&kind_badge)
    );
    let _ = writeln!(
        svg,
        "<text x=\"140\" y=\"39\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"18\" font-weight=\"700\" fill=\"#f8fafc\">{}</text>",
        xml_escape(&truncate_str(title, 38))
    );

    let mut sub = format!(
        "{} entries | {} errors | {} warns | {} services",
        info.entry_count,
        info.error_count,
        info.warn_count,
        info.services.len()
    );
    if let (Some(p50), Some(p95), Some(p99)) = (info.p50_ms, info.p95_ms, info.p99_ms) {
        let _ = write!(sub, " | P50 {p50:.0}ms P95 {p95:.0}ms P99 {p99:.0}ms");
    }
    if info.trace_count > 0 {
        let _ = write!(sub, " | {} traces", info.trace_count);
    }
    if let Some(cp) = info.critical_path_ms
        && info.log_kind == "trace"
    {
        let _ = write!(sub, " (crit {cp:.0}ms)");
    }
    let _ = writeln!(
        svg,
        "<text id=\"log-metrics-badge\" x=\"24\" y=\"64\" font-family=\"ui-monospace,monospace\" font-size=\"11.5\" fill=\"#94a3b8\">{}</text>",
        xml_escape(&sub)
    );

    // Status pill
    let (pill_accent, pill_text_color, pill_txt) = if info.pii_findings > 0 {
        ("#ef4444", "#fca5a5", format!("{} PII FOUND", info.pii_findings))
    } else if info.error_count > 0 {
        ("#f59e0b", "#fcd34d", format!("{} ERRORS", info.error_count))
    } else {
        ("#10b981", "#6ee7b7", "TELEMETRY OK".to_owned())
    };
    let _ = writeln!(
        svg,
        "<rect x=\"784\" y=\"20\" width=\"152\" height=\"26\" rx=\"6\" fill=\"{pill_accent}\" fill-opacity=\"0.16\" stroke=\"{pill_accent}\" stroke-width=\"1\"/>\
<text x=\"860\" y=\"37\" text-anchor=\"middle\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"700\" fill=\"{pill_text_color}\">{}</text>",
        xml_escape(&pill_txt)
    );

    // Main panel (`id="log-timeline"`)
    svg.push_str("<g id=\"log-timeline\">");
    svg.push_str("<rect x=\"24\" y=\"82\" width=\"912\" height=\"424\" rx=\"10\" fill=\"#0f172a\" stroke=\"#1e293b\" stroke-width=\"1\"/>");
    let panel_hdr = match info.log_kind.as_str() {
        "flamegraph" => "CPU FLAMEGRAPH CALL-STACK ICICLE CHART",
        "trace" => "DISTRIBUTED TRACE PARENT-CHILD WATERFALL",
        "metrics" => "PROMETHEUS / OPENMETRICS SAMPLES & HISTOGRAMS",
        "access" => "HTTP ACCESS LOG TIMELINE",
        _ => "STRUCTURED LOG STREAM & SEVERITY",
    };
    let _ = writeln!(
        svg,
        "<text x=\"40\" y=\"104\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"11\" font-weight=\"600\" fill=\"#94a3b8\">{}</text>",
        xml_escape(panel_hdr)
    );

    if info.log_kind == "flamegraph" {
        render_flamegraph_svg_body(&mut svg, doc);
    } else if info.log_kind == "trace" {
        render_trace_waterfall_svg_body(&mut svg, doc);
    } else {
        render_generic_log_bars_svg_body(&mut svg, doc, info);
    }
    svg.push_str("</g>");

    // Footer bar (`id="log-privacy-bar"`)
    svg.push_str("<g id=\"log-privacy-bar\">");
    let _ = writeln!(
        svg,
        "<text x=\"24\" y=\"536\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#64748b\">SERVICES: {}</text>",
        xml_escape(&truncate_str(&info.services.join(", "), 64))
    );
    let _ = writeln!(
        svg,
        "<text x=\"936\" y=\"536\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">PII {} | ERR {} | WARN {}</text>",
        info.pii_findings, info.error_count, info.warn_count
    );
    svg.push_str("</g></svg>\n");
    svg
}

fn render_flamegraph_svg_body(svg: &mut String, doc: &LogDoc) {
    svg.push_str("<g id=\"log-flamegraph\">");
    let mut stacks: Vec<(Vec<&str>, f64)> = doc
        .entries
        .iter()
        .map(|e| {
            let frames: Vec<&str> = e
                .message
                .split(';')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            let weight = e.value.or(e.duration_ms).unwrap_or(1.0).max(1.0);
            (frames, weight)
        })
        .collect();
    stacks.sort_by(|a, b| a.0.cmp(&b.0));

    let total_weight: f64 = stacks.iter().map(|(_, w)| *w).sum::<f64>().max(1.0);
    let max_depth = stacks
        .iter()
        .map(|(f, _)| f.len())
        .max()
        .unwrap_or(1)
        .clamp(1, 10);

    let plot_x = 40.0f64;
    let plot_w = 880.0f64;
    let base_y = 468.0f64;
    let row_h = ((340.0 / (max_depth as f64)).clamp(20.0, 32.0)).floor();
    let palette = ["#ea580c", "#f97316", "#fb923c", "#f59e0b", "#eab308", "#ef4444"];

    for depth in 0..max_depth {
        let y = base_y - ((depth + 1) as f64) * (row_h + 3.0);
        let mut cursor_w = 0.0f64;
        let mut run_label: Option<&str> = None;
        let mut run_start = 0.0f64;
        let mut run_weight = 0.0f64;

        let flush_run = |svg_out: &mut String, label: &str, start_w: f64, weight: f64| {
            let x = plot_x + (start_w / total_weight) * plot_w;
            let w = ((weight / total_weight) * plot_w - 1.5).max(3.0);
            let hash = label
                .bytes()
                .fold(depth, |acc, b| acc.wrapping_mul(31).wrapping_add(usize::from(b)));
            let fill = palette[hash % palette.len()];
            let pct = (weight / total_weight) * 100.0;
            let _ = writeln!(
                svg_out,
                "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{row_h:.1}\" rx=\"3\" fill=\"{fill}\" fill-opacity=\"0.86\" stroke=\"#0f172a\" stroke-width=\"1\"/>"
            );
            if w >= 54.0 {
                let max_ch = ((w - 10.0) / 6.5).floor().max(4.0) as usize;
                let txt = truncate_str(&format!("{label} ({pct:.0}%)"), max_ch);
                let _ = writeln!(
                    svg_out,
                    "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" font-weight=\"600\" fill=\"#0b1120\">{}</text>",
                    x + 5.0,
                    y + row_h * 0.66,
                    xml_escape(&txt)
                );
            }
        };

        for (frames, weight) in &stacks {
            let lbl = frames.get(depth).copied();
            match (run_label, lbl) {
                (Some(cur), Some(next)) if cur == next => {
                    run_weight += *weight;
                }
                (Some(cur), next_opt) => {
                    flush_run(svg, cur, run_start, run_weight);
                    run_label = next_opt;
                    run_start = cursor_w;
                    run_weight = *weight;
                }
                (None, Some(next)) => {
                    run_label = Some(next);
                    run_start = cursor_w;
                    run_weight = *weight;
                }
                (None, None) => {}
            }
            cursor_w += *weight;
        }
        if let Some(cur) = run_label {
            flush_run(svg, cur, run_start, run_weight);
        }
    }
    let _ = writeln!(
        svg,
        "<text x=\"40\" y=\"492\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">TOTAL SAMPLES: {:.0} | STACKS: {} | MAX DEPTH: {}</text>",
        total_weight,
        stacks.len(),
        max_depth
    );
    svg.push_str("</g>");
}

fn render_trace_waterfall_svg_body(svg: &mut String, doc: &LogDoc) {
    svg.push_str("<g id=\"log-trace-waterfall\">");
    let ordered = order_trace_tree(&doc.entries);
    let rows: Vec<(&LogEntry, usize)> = ordered
        .into_iter()
        .take(12)
        .map(|(idx, depth)| (&doc.entries[idx], depth))
        .collect();

    let min_ts = rows
        .iter()
        .filter_map(|(e, _)| e.timestamp_ms.map(|t| t as f64))
        .fold(f64::INFINITY, f64::min);
    let has_ts = min_ts.is_finite();
    let max_end = if has_ts {
        rows.iter()
            .map(|(e, _)| {
                let start = e.timestamp_ms.map_or(min_ts, |t| t as f64);
                let dur = e.duration_ms.unwrap_or(1.0).max(0.5);
                start + dur
            })
            .fold(min_ts + 1.0, f64::max)
    } else {
        rows.iter()
            .map(|(e, _)| e.duration_ms.unwrap_or(1.0).max(0.5))
            .fold(1.0f64, f64::max)
    };
    let total_span = if has_ts {
        (max_end - min_ts).max(1.0)
    } else {
        max_end.max(1.0)
    };

    for (row_idx, (entry, depth)) in rows.iter().enumerate() {
        let y = 122.0 + (row_idx as f64) * 31.0;
        let indent = if *depth > 0 {
            format!("{}|- ", "  ".repeat((*depth).min(4) - 1))
        } else {
            String::new()
        };
        let label = truncate_str(
            &format!("{indent}{}: {}", entry.service, entry.message),
            44,
        );
        let dur = entry.duration_ms.unwrap_or(1.0).max(0.5);
        let offset_px = if has_ts {
            let start = entry.timestamp_ms.map_or(min_ts, |t| t as f64);
            (((start - min_ts) / total_span) * 370.0).clamp(0.0, 360.0)
        } else {
            0.0
        };
        let bar_w = ((dur / total_span) * 370.0).clamp(8.0, 370.0 - offset_px);
        let col = match entry.severity.as_str() {
            "ERROR" | "FATAL" => "#f87171",
            "WARN" => "#fbbf24",
            _ => if *depth == 0 { "#38bdf8" } else { "#a78bfa" },
        };
        let right_txt = format!("{dur:.1} ms");
        let _ = writeln!(
            svg,
            "<text x=\"40\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"11\" fill=\"#f1f5f9\">{}</text>\
<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{bar_w:.1}\" height=\"14\" rx=\"4\" fill=\"{col}\" fill-opacity=\"0.85\"/>\
<text x=\"920\" y=\"{:.1}\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">{}</text>",
            y + 11.0,
            xml_escape(&label),
            430.0 + offset_px,
            y,
            y + 11.0,
            xml_escape(&right_txt)
        );
    }
    svg.push_str("</g>");
}

fn render_generic_log_bars_svg_body(svg: &mut String, doc: &LogDoc, info: &LogInfo) {
    let max_metric = doc
        .entries
        .iter()
        .take(12)
        .map(|e| {
            e.duration_ms
                .or(e.value)
                .filter(|v| *v > 0.0)
                .unwrap_or((e.message.len() as f64).max(16.0))
        })
        .fold(1.0f64, f64::max);

    for (idx, entry) in doc.entries.iter().take(12).enumerate() {
        let y = 122.0 + (idx as f64) * 31.0;
        let metric = entry
            .duration_ms
            .or(entry.value)
            .filter(|v| *v > 0.0)
            .unwrap_or((entry.message.len() as f64).max(16.0));
        let bar_w = ((metric / max_metric) * 320.0).clamp(8.0, 320.0);
        let col = match entry.severity.as_str() {
            "ERROR" | "FATAL" => "#f87171",
            "WARN" => "#fbbf24",
            "DEBUG" | "TRACE" => "#a78bfa",
            _ => if info.log_kind == "metrics" { "#34d399" } else { "#38bdf8" },
        };
        let label = truncate_str(
            &format!("[{}] {}: {}", entry.severity, entry.service, entry.message),
            44,
        );
        let right_txt = if let Some(dur) = entry.duration_ms {
            format!("{dur:.1} ms")
        } else if let Some(st) = entry.status {
            format!("HTTP {st}")
        } else if let Some(val) = entry.value {
            format!("{val:.2}")
        } else {
            entry.severity.clone()
        };
        let _ = writeln!(
            svg,
            "<text x=\"40\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"11\" fill=\"#f1f5f9\">{}</text>\
<rect x=\"430\" y=\"{:.1}\" width=\"{bar_w:.1}\" height=\"14\" rx=\"4\" fill=\"{col}\" fill-opacity=\"0.80\"/>\
<text x=\"920\" y=\"{:.1}\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">{}</text>",
            y + 11.0,
            xml_escape(&label),
            y,
            y + 11.0,
            xml_escape(&right_txt)
        );
    }
}

// ---------------------------------------------------------------------------
// Helpers (KV parser, PII scrubbers, timestamps, escaping)
// ---------------------------------------------------------------------------

fn syslog_sev_from_code(code: u8) -> &'static str {
    match code {
        0..=2 => "FATAL",
        3 => "ERROR",
        4 => "WARN",
        7 => "DEBUG",
        _ => "INFO",
    }
}

fn cef_severity_to_level(raw: &str) -> &'static str {
    if let Ok(n) = raw.parse::<u8>() {
        return match n {
            9..=10 => "FATAL",
            7..=8 => "ERROR",
            4..=6 => "WARN",
            0..=1 => "DEBUG",
            _ => "INFO",
        };
    }
    match raw.trim().to_ascii_lowercase().as_str() {
        "very-high" | "critical" | "fatal" => "FATAL",
        "high" | "error" => "ERROR",
        "medium" | "warn" | "warning" => "WARN",
        "low" | "debug" => "DEBUG",
        _ => "INFO",
    }
}

fn infer_severity_from_text(default_sev: &str, msg: &str) -> String {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("fatal") || lower.contains("panic") {
        "FATAL".to_owned()
    } else if lower.contains("error") || lower.contains("failed") || lower.contains("exception") {
        "ERROR".to_owned()
    } else if lower.contains("warn") || lower.contains("timeout") {
        "WARN".to_owned()
    } else {
        default_sev.to_owned()
    }
}

fn parse_kv_pairs(input: &str, delim: char) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && out.len() < MAX_FIELDS_PER_ENTRY {
        while i < bytes.len() && (bytes[i] as char == delim || bytes[i].is_ascii_whitespace()) {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let k_start = i;
        while i < bytes.len()
            && bytes[i] != b'='
            && bytes[i] as char != delim
            && !bytes[i].is_ascii_whitespace()
        {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            while i < bytes.len() && bytes[i] as char != delim && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            continue;
        }
        let key = input[k_start..i].trim().to_owned();
        i += 1; // skip '='
        if i >= bytes.len() {
            if !key.is_empty() {
                out.push((key, String::new()));
            }
            break;
        }
        let val = if bytes[i] == b'"' {
            i += 1;
            let mut v = String::new();
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    v.push(bytes[i + 1] as char);
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    v.push(bytes[i] as char);
                    i += 1;
                }
            }
            v
        } else {
            let v_start = i;
            while i < bytes.len() && bytes[i] as char != delim && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            input[v_start..i].to_owned()
        };
        if !key.is_empty() {
            out.push((key, val));
        }
    }
    out
}

fn find_field<'a>(fields: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

fn is_secret_field_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "authorization"
            | "token"
            | "api_key"
            | "apikey"
            | "password"
            | "secret"
            | "cookie"
            | "auth_token"
            | "access_token"
    )
}

fn redact_emails_in_str(s: &str) -> (String, usize) {
    let mut out = String::with_capacity(s.len());
    let mut hits = 0usize;
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if let Some(end) = match_email_at(bytes, i) {
            out.push_str("[REDACTED_EMAIL]");
            hits += 1;
            i = end;
        } else {
            let ch = s[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    (out, hits)
}

fn match_email_at(bytes: &[u8], start: usize) -> Option<usize> {
    if start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        return None;
    }
    let mut i = start;
    while i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'.' | b'_' | b'%' | b'+' | b'-'))
    {
        i += 1;
    }
    if i == start || i >= bytes.len() || bytes[i] != b'@' {
        return None;
    }
    i += 1;
    let dom_start = i;
    let mut saw_dot = false;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'.' | b'-')) {
        if bytes[i] == b'.' {
            saw_dot = true;
        }
        i += 1;
    }
    while i > dom_start && bytes[i - 1] == b'.' {
        i -= 1;
    }
    if !saw_dot || i.saturating_sub(dom_start) < 4 {
        return None;
    }
    Some(i)
}

fn anonymize_ipv4_in_str(s: &str, prefix_bits: u8) -> (String, usize) {
    let mut out = String::with_capacity(s.len());
    let mut hits = 0usize;
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if let Some(end) = match_ipv4_at(bytes, i) {
            let ip_str = &s[i..end];
            let octs: Vec<&str> = ip_str.split('.').collect();
            if octs.len() == 4 {
                match prefix_bits {
                    8 => {
                        let _ = write!(out, "{}.x.x.x", octs[0]);
                    }
                    16 => {
                        let _ = write!(out, "{}.{}.x.x", octs[0], octs[1]);
                    }
                    _ => {
                        let _ = write!(out, "{}.{}.{}.x", octs[0], octs[1], octs[2]);
                    }
                }
            } else {
                out.push_str("[REDACTED_IP]");
            }
            hits += 1;
            i = end;
        } else {
            let ch = s[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    (out, hits)
}

fn redact_ipv4_in_str(s: &str) -> (String, usize) {
    let mut out = String::with_capacity(s.len());
    let mut hits = 0usize;
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if let Some(end) = match_ipv4_at(bytes, i) {
            out.push_str("[REDACTED_IP]");
            hits += 1;
            i = end;
        } else {
            let ch = s[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    (out, hits)
}

fn match_ipv4_at(bytes: &[u8], start: usize) -> Option<usize> {
    if start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'.') {
        return None;
    }
    let mut i = start;
    for oct in 0..4 {
        let d_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() && i - d_start < 3 {
            i += 1;
        }
        if i == d_start {
            return None;
        }
        let val = std::str::from_utf8(&bytes[d_start..i]).ok()?.parse::<u16>().ok()?;
        if val > 255 {
            return None;
        }
        if oct < 3 {
            if i >= bytes.len() || bytes[i] != b'.' {
                return None;
            }
            i += 1;
        }
    }
    if i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric()
            || (bytes[i] == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit)))
    {
        return None;
    }
    Some(i)
}

fn redact_tokens_in_str(s: &str) -> (String, usize) {
    let mut hits = 0usize;
    let mut current = s.to_owned();
    for marker in ["Bearer ", "bearer ", "token=", "api_key=", "apikey=", "secret=", "password="] {
        let mut out = String::with_capacity(current.len());
        let mut rest = current.as_str();
        while let Some(pos) = rest.find(marker) {
            out.push_str(&rest[..pos + marker.len()]);
            let after = &rest[pos + marker.len()..];
            let end = after
                .find(|c: char| c.is_ascii_whitespace() || matches!(c, '&' | '"' | '\'' | ';' | ',' | ')'))
                .unwrap_or(after.len());
            if end > 0 && &after[..end] != "[REDACTED_TOKEN]" {
                out.push_str("[REDACTED_TOKEN]");
                hits += 1;
            } else {
                out.push_str(&after[..end]);
            }
            rest = &after[end..];
        }
        out.push_str(rest);
        current = out;
    }
    (current, hits)
}

fn compute_percentile(sorted: &[f64], pct: f64) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let idx = (((sorted.len() - 1) as f64) * pct).round() as usize;
    let val = sorted[idx.min(sorted.len() - 1)];
    Some((val * 100.0).round() / 100.0)
}

/// Parses ISO-8601 (`YYYY-MM-DDTHH:MM:SS[.fff][Z|±HH:MM]`) and Apache/Nginx CLF
/// (`DD/Mon/YYYY:HH:MM:SS ±HHMM`) timestamps into UTC epoch milliseconds.
fn parse_iso_timestamp_ms(s: &str) -> Option<i64> {
    let trimmed = s.trim();
    if let Some(clf_ms) = parse_clf_timestamp_ms(trimmed) {
        return Some(clf_ms);
    }
    if trimmed.len() < 19 {
        return None;
    }
    let b = trimmed.as_bytes();
    if !b[..19].iter().all(u8::is_ascii)
        || b[4] != b'-'
        || b[7] != b'-'
        || !matches!(b[10], b'T' | b't' | b' ')
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let year: i64 = trimmed[0..4].parse().ok()?;
    let month: i64 = trimmed[5..7].parse().ok()?;
    let day: i64 = trimmed[8..10].parse().ok()?;
    let hour: i64 = trimmed[11..13].parse().ok()?;
    let min: i64 = trimmed[14..16].parse().ok()?;
    let sec: i64 = trimmed[17..19].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 60 {
        return None;
    }
    let mut ms = 0i64;
    let mut tail_idx = 19usize;
    if trimmed.len() > 20 && b[19] == b'.' && trimmed.is_char_boundary(20) {
        let mut digit_end = 20usize;
        while digit_end < b.len() && b[digit_end].is_ascii_digit() {
            digit_end += 1;
        }
        let frac = &trimmed[20..digit_end.min(23)];
        if !frac.is_empty() {
            let mut val: i64 = frac.parse().unwrap_or(0);
            if frac.len() == 1 {
                val *= 100;
            } else if frac.len() == 2 {
                val *= 10;
            }
            ms = val;
        }
        tail_idx = digit_end;
    }
    let tz_offset_ms = trimmed
        .get(tail_idx..)
        .and_then(parse_tz_offset_ms)
        .unwrap_or(0);
    let days = days_from_civil(year, month, day);
    Some((days * 86_400 + hour * 3600 + min * 60 + sec) * 1000 + ms - tz_offset_ms)
}

fn parse_clf_timestamp_ms(trimmed: &str) -> Option<i64> {
    // e.g. `27/Dec/2026:12:00:01 +0000`
    let b = trimmed.as_bytes();
    if b.len() < 20
        || !b[..20].iter().all(u8::is_ascii)
        || b[2] != b'/'
        || b[6] != b'/'
        || b[11] != b':'
        || b[14] != b':'
        || b[17] != b':'
    {
        return None;
    }
    let day: i64 = trimmed[0..2].parse().ok()?;
    let month: i64 = match trimmed[3..6].to_ascii_lowercase().as_str() {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    };
    let year: i64 = trimmed[7..11].parse().ok()?;
    let hour: i64 = trimmed[12..14].parse().ok()?;
    let min: i64 = trimmed[15..17].parse().ok()?;
    let sec: i64 = trimmed[18..20].parse().ok()?;
    if !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 60 {
        return None;
    }
    let tz_offset_ms = trimmed
        .get(20..)
        .map(str::trim)
        .and_then(parse_tz_offset_ms)
        .unwrap_or(0);
    let days = days_from_civil(year, month, day);
    Some((days * 86_400 + hour * 3600 + min * 60 + sec) * 1000 - tz_offset_ms)
}

fn parse_tz_offset_ms(s: &str) -> Option<i64> {
    let t = s.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("z") {
        return Some(0);
    }
    let b = t.as_bytes();
    let sign: i64 = match *b.first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    if b.len() >= 6 && b[3] == b':' && b[1..6].iter().all(u8::is_ascii) {
        let hh: i64 = t[1..3].parse().ok()?;
        let mm: i64 = t[4..6].parse().ok()?;
        return Some(sign * (hh * 3600 + mm * 60) * 1000);
    }
    if b.len() >= 5 && b[1..5].iter().all(u8::is_ascii) {
        let hh: i64 = t[1..3].parse().ok()?;
        let mm: i64 = t[3..5].parse().ok()?;
        return Some(sign * (hh * 3600 + mm * 60) * 1000);
    }
    None
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y_adj = y - i64::from(m <= 2);
    let era = y_adj.div_euclid(400);
    let yoe = y_adj.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn format_epoch_ms_iso(epoch_ms: i64) -> String {
    let total_secs = epoch_ms.div_euclid(1000);
    let ms = epoch_ms.rem_euclid(1000);
    let days = total_secs.div_euclid(86_400);
    let rem = total_secs.rem_euclid(86_400);
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    if ms > 0 {
        format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}.{ms:03}Z")
    } else {
        format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
    }
}

fn quote_logfmt(s: &str) -> String {
    if s.is_empty() || s.chars().any(|c| c.is_ascii_whitespace() || c == '"' || c == '=') {
        let escaped = s.replace('\\', "\\\\").replace('"', "\\\"").replace(['\r', '\n'], " ");
        format!("\"{escaped}\"")
    } else {
        s.to_owned()
    }
}

fn escape_prom_label(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\r', '\n'], " ")
}

fn csv_cell(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\"").replace(['\r', '\n'], " "))
    } else {
        s.to_owned()
    }
}

fn sanitize_token(s: &str, fallback: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/') {
                c
            } else {
                '_'
            }
        })
        .take(48)
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn sanitize_slug(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .take(36)
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "service".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in s.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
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
            c if c.is_control() && c != '\n' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}
