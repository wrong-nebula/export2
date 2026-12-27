//! Pure-Rust Email, Messaging, Syndication Feeds & Web Captures engine (Wave 17).
//!
//! Supports deterministic inspection, PII & tracking-header auditing, multi-source merging,
//! attachment/article explosion, visual waterfall/timeline SVG/PNG rendering, and lossless
//! cross-conversion across 9 pure-Rust formats with zero new external dependencies:
//!
//! - **EML** (`.eml`): RFC 5322 / MIME internet email (headers, multipart, Base64/QP, attachments)
//! - **MBOX** (`.mbox`): Unix mailbox archive (multi-message `From ` streams + threading)
//! - **HAR** (`.har`): HTTP Archive 1.2 JSON (requests, responses, headers, waterfall timings)
//! - **WARC** (`.warc`): ISO 28500 Web `ARChive` (`WARC/1.0` & `WARC/1.1` records + HTTP payloads)
//! - **RSS** (`.rss`): RSS 2.0 XML syndication feeds
//! - **ATOM** (`.atom`): RFC 4287 Atom 1.0 XML syndication feeds
//! - **JSONFEED** (`.jsonfeed`): JSON Feed v1.1 structured web feeds
//! - **OPML** (`.opml`): OPML 2.0 feed subscription lists & hierarchical outlines
//! - **MHTML** (`.mhtml`, `.mht`): RFC 2557 MIME aggregate HTML web page snapshots

use std::collections::BTreeSet;
use std::fmt::Write as _;

use base64::Engine as _;

use crate::bundle::BundleEntry;
use crate::diff::WebDiff;
use crate::error::{Error, Result};
use crate::format::Format;
use crate::inspect::{AssetInspection, WebInfo, WebItemPreview};
use crate::recipe::Operation;

const MAX_WEB_ITEMS: usize = 2_048;
const MAX_ATTACHMENTS_PER_ITEM: usize = 64;

/// A MIME attachment or embedded resource inside an EML, MBOX, or MHTML document.
#[derive(Debug, Clone)]
pub(crate) struct WebAttachment {
    /// Filename or resource path.
    pub filename: String,
    /// MIME type (e.g. `"application/pdf"`, `"image/png"`).
    pub mime_type: String,
    /// Raw decoded bytes.
    pub data: Vec<u8>,
}

/// Unified record representing an email message, HTTP capture entry, feed article, or OPML outline.
#[derive(Debug, Clone, Default)]
pub(crate) struct WebItem {
    /// Unique identifier (`Message-ID`, `<guid>`, Atom `<id>`, WARC-Record-ID, or URL).
    pub id: String,
    /// Subject line, article title, outline text, or HTTP request summary (`GET /api`).
    pub title: String,
    /// Primary URL (`request.url`, `<link>`, `WARC-Target-URI`, `Content-Location`, `htmlUrl`).
    pub url: Option<String>,
    /// Optional syndication XML feed URL (OPML `xmlUrl`).
    pub feed_url: Option<String>,
    /// Sender (`From`), feed author, or HTTP host.
    pub author: Option<String>,
    /// Recipient (`To`) for email items.
    pub recipient: Option<String>,
    /// Reply-to / parent `Message-ID` for email threading.
    pub in_reply_to: Option<String>,
    /// Timestamp string (RFC 2822 / ISO 8601).
    pub date: Option<String>,
    /// HTTP method (`GET`, `POST`, etc.) for HAR/WARC captures.
    pub method: Option<String>,
    /// HTTP status code (`200`, `404`, `500`, etc.) for HAR/WARC captures.
    pub status: Option<u16>,
    /// Primary content MIME type.
    pub mime_type: Option<String>,
    /// Request/response latency in milliseconds (HAR).
    pub duration_ms: Option<f64>,
    /// Plain-text body or decoded payload text.
    pub body_text: String,
    /// Optional HTML body.
    pub body_html: Option<String>,
    /// Category / tag labels.
    pub tags: Vec<String>,
    /// Ordered HTTP or RFC 5322 headers (`(name, value)`).
    pub headers: Vec<(String, String)>,
    /// Embedded MIME attachments or subresources.
    pub attachments: Vec<WebAttachment>,
}

/// Unified in-memory representation of an email, feed, outline, or web capture container.
#[derive(Debug, Clone, Default)]
pub(crate) struct WebDoc {
    /// Subdomain category (`"mail"`, `"capture"`, `"feed"`, `"outline"`).
    pub web_kind: String,
    /// Feed title, mailbox label, capture page title, or OPML title.
    pub title: Option<String>,
    /// Optional home/site URL.
    pub site_url: Option<String>,
    /// Optional description / subtitle.
    pub description: Option<String>,
    /// Items in document order.
    pub items: Vec<WebItem>,
}

/// Inspects any of the 9 supported email, feed, outline, or web capture formats.
pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_web(format, bytes)?;
    let info = build_web_info(&doc);
    let mut insp = AssetInspection::new(format, bytes.len());
    insp.width = Some(960);
    insp.height = Some(560);
    insp.web = Some(info);
    insp.colors = vec![
        "#38bdf8".to_owned(),
        "#34d399".to_owned(),
        "#a78bfa".to_owned(),
        "#fbbf24".to_owned(),
        "#f87171".to_owned(),
    ];
    Ok(insp)
}

/// Processes an email, feed, outline, or web capture through symbolic `web-*` ops and exports to `target`.
pub(crate) fn process(
    source_format: Format,
    bytes: &[u8],
    target: Format,
    ops: &[Operation],
    _quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_web(source_format, bytes)?;
    let mut applied = Vec::new();

    for op in ops {
        match op {
            Operation::WebRedactPii {
                redact_emails,
                redact_tokens,
                redact_ips,
            } => {
                let hits = apply_redact_pii(&mut doc, *redact_emails, *redact_tokens, *redact_ips);
                applied.push(format!("web-redact-pii ({hits} redactions)"));
            }
            Operation::WebStripHeaders {
                headers,
                strip_tracking,
            } => {
                let removed = apply_strip_headers(&mut doc, headers, *strip_tracking);
                applied.push(format!(
                    "web-strip-headers ({removed} headers/params stripped)"
                ));
            }
            Operation::WebStripAttachments { keep_mime } => {
                let removed = apply_strip_attachments(&mut doc, keep_mime);
                applied.push(format!("web-strip-attachments ({removed} removed)"));
            }
            Operation::WebFilter {
                query,
                sender_or_domain,
                min_status,
                max_status,
            } => {
                let before = doc.items.len();
                apply_filter(
                    &mut doc,
                    query.as_deref(),
                    sender_or_domain.as_deref(),
                    *min_status,
                    *max_status,
                );
                applied.push(format!(
                    "web-filter ({before} -> {} items)",
                    doc.items.len()
                ));
            }
            Operation::WebDedupe { by_url_or_id } => {
                let before = doc.items.len();
                apply_dedupe(&mut doc, *by_url_or_id);
                applied.push(format!(
                    "web-dedupe ({before} -> {} items)",
                    doc.items.len()
                ));
            }
            Operation::WebSort { by, descending } => {
                apply_sort(&mut doc, by, *descending);
                applied.push(format!(
                    "web-sort ({by}, {})",
                    if *descending { "desc" } else { "asc" }
                ));
            }
            Operation::WebStripHtml => {
                let stripped = apply_strip_html(&mut doc);
                applied.push(format!("web-strip-html ({stripped} items converted)"));
            }
            Operation::WebLimit { limit } => {
                let before = doc.items.len();
                doc.items.truncate((*limit).max(1));
                applied.push(format!(
                    "web-limit ({before} -> {} items)",
                    doc.items.len()
                ));
            }
            Operation::WebCanonicalizeUrls {
                strip_fragments,
                force_https,
            } => {
                let rewritten = apply_canonicalize_urls(&mut doc, *strip_fragments, *force_https);
                applied.push(format!("web-canonicalize-urls ({rewritten} URLs normalized)"));
            }
            Operation::WebExtractLinks { unique_only } => {
                let count = apply_extract_links(&mut doc, *unique_only);
                applied.push(format!("web-extract-links ({count} links extracted)"));
            }
            _ => {}
        }
    }

    let out = encode_web(&doc, target)?;
    Ok((out, applied))
}

/// Merges multiple email, feed, outline, or web capture inputs into one unified container.
pub fn merge_web(inputs: &[(&str, &[u8])], target: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec("web", "merge_web requires at least one input"));
    }
    let mut merged = WebDoc {
        web_kind: web_kind_for_format(target).to_owned(),
        title: Some("Merged Collection".to_owned()),
        ..WebDoc::default()
    };

    for (name, bytes) in inputs {
        let fmt = Format::detect(Some(std::path::Path::new(name)), bytes)?;
        let doc = parse_web(fmt, bytes)?;
        if merged.title.as_deref() == Some("Merged Collection") && doc.title.is_some() {
            merged.title = doc.title;
        }
        if merged.site_url.is_none() {
            merged.site_url = doc.site_url;
        }
        if merged.description.is_none() {
            merged.description = doc.description;
        }
        for item in doc.items {
            if merged.items.len() >= MAX_WEB_ITEMS {
                break;
            }
            merged.items.push(item);
        }
    }

    apply_dedupe(&mut merged, true);
    encode_web(&merged, target)
}

/// Computes a cross-format structural, privacy, and latency regression diff between two web/mail assets.
pub(crate) fn diff_web(
    before_fmt: Format,
    before_bytes: &[u8],
    after_fmt: Format,
    after_bytes: &[u8],
) -> Option<WebDiff> {
    let doc_a = parse_web(before_fmt, before_bytes).ok()?;
    let doc_b = parse_web(after_fmt, after_bytes).ok()?;
    let info_a = build_web_info(&doc_a);
    let info_b = build_web_info(&doc_b);

    let key_for = |item: &WebItem| -> String {
        if let Some(u) = item.url.as_deref().filter(|s| !s.is_empty()) {
            u.to_owned()
        } else if !item.id.is_empty() {
            item.id.clone()
        } else {
            item.title.clone()
        }
    };
    let keys_a: BTreeSet<String> = doc_a.items.iter().map(key_for).collect();
    let keys_b: BTreeSet<String> = doc_b.items.iter().map(key_for).collect();

    let added_items: Vec<String> = keys_b.difference(&keys_a).take(64).cloned().collect();
    let removed_items: Vec<String> = keys_a.difference(&keys_b).take(64).cloned().collect();
    let p95_delta_ms = match (info_a.p95_ms, info_b.p95_ms) {
        (Some(a), Some(b)) => Some(((b - a) * 100.0).round() / 100.0),
        _ => None,
    };

    Some(WebDiff {
        item_count_before: info_a.item_count,
        item_count_after: info_b.item_count,
        added_items,
        removed_items,
        pii_delta: (info_b.pii_findings as i64) - (info_a.pii_findings as i64),
        tracking_delta: (info_b.tracking_findings as i64) - (info_a.tracking_findings as i64),
        error_count_delta: (info_b.error_status_count as i64) - (info_a.error_status_count as i64),
        p95_ms_before: info_a.p95_ms,
        p95_ms_after: info_b.p95_ms,
        p95_delta_ms,
    })
}

/// Explodes an email, mailbox, web capture, or feed into individual items/attachments plus JSON index.
pub(crate) fn explode_web(format: Format, bytes: &[u8], stem: &str) -> Result<Vec<BundleEntry>> {
    let doc = parse_web(format, bytes)?;
    let info = build_web_info(&doc);
    let mut entries = Vec::new();

    for (idx, item) in doc.items.iter().take(256).enumerate() {
        let slug = sanitize_slug(if item.title.is_empty() {
            "item"
        } else {
            &item.title
        });
        match format {
            Format::Mbox | Format::Eml => {
                let single = WebDoc {
                    web_kind: "mail".to_owned(),
                    title: Some(item.title.clone()),
                    items: vec![item.clone()],
                    ..WebDoc::default()
                };
                let eml_bytes = encode_eml(&single);
                entries.push(BundleEntry {
                    path: format!("{stem}/msg_{:03}_{slug}.eml", idx + 1),
                    bytes: eml_bytes,
                    input_bytes: bytes.len(),
                    format: "eml".to_owned(),
                });
                for (aidx, att) in item.attachments.iter().enumerate() {
                    let aname = sanitize_slug(&att.filename);
                    let ext = att
                        .filename
                        .rsplit_once('.')
                        .map_or("bin", |(_, e)| e)
                        .to_ascii_lowercase();
                    entries.push(BundleEntry {
                        path: format!("{stem}/attachments/msg_{:03}_{:02}_{aname}.{ext}", idx + 1, aidx + 1),
                        bytes: att.data.clone(),
                        input_bytes: bytes.len(),
                        format: ext,
                    });
                }
            }
            Format::Har | Format::Warc | Format::Mhtml => {
                let body = item
                    .body_html
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&item.body_text);
                let ext = if item.mime_type.as_deref().is_some_and(|m| m.contains("html")) {
                    "html"
                } else if item.mime_type.as_deref().is_some_and(|m| m.contains("json")) {
                    "json"
                } else {
                    "txt"
                };
                entries.push(BundleEntry {
                    path: format!("{stem}/entry_{:03}_{slug}.{ext}", idx + 1),
                    bytes: body.as_bytes().to_vec(),
                    input_bytes: bytes.len(),
                    format: ext.to_owned(),
                });
            }
            _ => {
                let md = format!(
                    "# {}\n\n- **Author:** {}\n- **Date:** {}\n- **URL:** {}\n\n{}\n",
                    item.title,
                    item.author.as_deref().unwrap_or("unknown"),
                    item.date.as_deref().unwrap_or("n/a"),
                    item.url.as_deref().unwrap_or("n/a"),
                    item.body_text
                );
                entries.push(BundleEntry {
                    path: format!("{stem}/item_{:03}_{slug}.md", idx + 1),
                    bytes: md.into_bytes(),
                    input_bytes: bytes.len(),
                    format: "md".to_owned(),
                });
            }
        }
    }

    entries.push(BundleEntry {
        path: format!("{stem}/web-index.json"),
        bytes: encode_json_report(&doc, &info).into_bytes(),
        input_bytes: bytes.len(),
        format: "json".to_owned(),
    });
    Ok(entries)
}

// ---------------------------------------------------------------------------
// Unified parser dispatch
// ---------------------------------------------------------------------------

fn web_kind_for_format(format: Format) -> &'static str {
    match format {
        Format::Eml | Format::Mbox => "mail",
        Format::Har | Format::Warc | Format::Mhtml => "capture",
        Format::Opml => "outline",
        _ => "feed",
    }
}

pub(crate) fn parse_web(format: Format, bytes: &[u8]) -> Result<WebDoc> {
    let text = std::str::from_utf8(bytes)
        .map_or_else(|_| String::from_utf8_lossy(bytes).into_owned(), str::to_owned);
    match format {
        Format::Eml => parse_eml(&text),
        Format::Mbox => parse_mbox(&text),
        Format::Har => parse_har(&text),
        Format::Warc => parse_warc(bytes),
        Format::Rss => parse_rss(&text),
        Format::Atom => parse_atom(&text),
        Format::JsonFeed => parse_json_feed(&text),
        Format::Opml => parse_opml(&text),
        Format::Mhtml => parse_mhtml(&text),
        other => Err(Error::codec(
            other.extension(),
            format!("unsupported web/mail format: {other}"),
        )),
    }
}

// ---------------------------------------------------------------------------
// 1. EML & 2. MBOX & 9. MHTML (RFC 5322 + MIME multipart + QP/Base64)
// ---------------------------------------------------------------------------

fn split_headers_body(raw: &str) -> (Vec<(String, String)>, &str) {
    let normalized_sep = raw
        .find("\r\n\r\n")
        .map(|i| (i, 4))
        .or_else(|| raw.find("\n\n").map(|i| (i, 2)));
    let (hdr_part, body) = match normalized_sep {
        Some((idx, skip)) => (&raw[..idx], &raw[idx + skip..]),
        None => (raw, ""),
    };

    let mut headers: Vec<(String, String)> = Vec::new();
    for line in hdr_part.lines() {
        let line = line.trim_end_matches('\r');
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some((_, val)) = headers.last_mut() {
                val.push(' ');
                val.push_str(line.trim());
            }
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            if !key.is_empty() && key.bytes().all(|b| b.is_ascii_graphic()) {
                headers.push((key.to_owned(), v.trim().to_owned()));
            }
        }
    }
    (headers, body)
}

fn find_header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn extract_mime_param(header_val: &str, param: &str) -> Option<String> {
    let lower = header_val.to_ascii_lowercase();
    let needle = format!("{}=", param.to_ascii_lowercase());
    let pos = lower.find(&needle)?;
    let rest = header_val[pos + needle.len()..].trim_start();
    if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"').unwrap_or(quoted.len());
        Some(quoted[..end].to_owned())
    } else {
        let end = rest
            .find(|c: char| c == ';' || c.is_ascii_whitespace())
            .unwrap_or(rest.len());
        Some(rest[..end].to_owned())
    }
}

fn decode_quoted_printable(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'=' {
            if i + 2 < bytes.len() && bytes[i + 1] == b'\r' && bytes[i + 2] == b'\n' {
                i += 3;
                continue;
            }
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 2;
                continue;
            }
            if i + 2 < bytes.len()
                && let (Some(h), Some(l)) = (
                    (bytes[i + 1] as char).to_digit(16),
                    (bytes[i + 2] as char).to_digit(16),
                )
            {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

fn decode_mime_payload(body: &str, encoding: Option<&str>) -> Vec<u8> {
    match encoding.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("base64") => {
            let compact: String = body.chars().filter(|c| !c.is_ascii_whitespace()).collect();
            base64::engine::general_purpose::STANDARD
                .decode(compact.as_bytes())
                .unwrap_or_else(|_| body.as_bytes().to_vec())
        }
        Some("quoted-printable") => decode_quoted_printable(body),
        _ => body.as_bytes().to_vec(),
    }
}

/// Decodes RFC 2047 MIME encoded-word headers (`=?charset?B?...?=` and `=?charset?Q?...?=`).
fn decode_rfc2047_words(input: &str) -> String {
    if !input.contains("=?") {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    let mut prev_was_encoded = false;

    while let Some(start) = rest.find("=?") {
        let prefix = &rest[..start];
        // RFC 2047 Section 6.2: linear whitespace solely between adjacent encoded words is ignored.
        if !(prev_was_encoded && prefix.bytes().all(|b| b.is_ascii_whitespace())) {
            out.push_str(prefix);
        }
        let after_open = &rest[start + 2..];
        let Some(q1) = after_open.find('?') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let charset = &after_open[..q1];
        let after_cs = &after_open[q1 + 1..];
        let Some(q2) = after_cs.find('?') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let enc_kind = &after_cs[..q2];
        let after_enc = &after_cs[q2 + 1..];
        let Some(end) = after_enc.find("?=") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let payload = &after_enc[..end];
        let decoded_bytes: Option<Vec<u8>> = if enc_kind.eq_ignore_ascii_case("B") {
            base64::engine::general_purpose::STANDARD
                .decode(payload.as_bytes())
                .ok()
        } else if enc_kind.eq_ignore_ascii_case("Q") {
            let spaces_restored = payload.replace('_', " ");
            Some(decode_quoted_printable(&spaces_restored))
        } else {
            None
        };

        if let Some(raw_bytes) = decoded_bytes {
            let is_latin1 = charset.eq_ignore_ascii_case("iso-8859-1")
                || charset.eq_ignore_ascii_case("latin1")
                || charset.eq_ignore_ascii_case("latin-1");
            if is_latin1 {
                for b in raw_bytes {
                    out.push(char::from(b));
                }
            } else {
                out.push_str(&String::from_utf8_lossy(&raw_bytes));
            }
            prev_was_encoded = true;
            rest = &after_enc[end + 2..];
        } else {
            out.push_str(&rest[start..start + 2 + q1 + 1 + q2 + 1 + end + 2]);
            prev_was_encoded = false;
            rest = &after_enc[end + 2..];
        }
    }
    out.push_str(rest);
    out
}

fn parse_mime_entity(headers: &[(String, String)], body: &str, item: &mut WebItem, depth: u8) {
    if depth > 4 {
        return;
    }
    let ct = find_header(headers, "Content-Type").unwrap_or("text/plain; charset=utf-8");
    let ct_lower = ct.to_ascii_lowercase();
    let cte = find_header(headers, "Content-Transfer-Encoding");
    let disp = find_header(headers, "Content-Disposition").unwrap_or("");

    if ct_lower.starts_with("multipart/")
        && let Some(boundary) = extract_mime_param(ct, "boundary")
        && !boundary.is_empty()
    {
        let delim = format!("--{boundary}");
        for part in body.split(&delim).skip(1) {
            let trimmed = part.trim_start_matches(['\r', '\n']);
            if trimmed.starts_with("--") || trimmed.is_empty() {
                continue;
            }
            let (p_headers, p_body) = split_headers_body(trimmed);
            parse_mime_entity(&p_headers, p_body, item, depth + 1);
        }
        return;
    }

    let decoded = decode_mime_payload(body, cte);
    let mime_base = ct
        .split(';')
        .next()
        .unwrap_or("text/plain")
        .trim()
        .to_ascii_lowercase();
    let is_attachment = disp.to_ascii_lowercase().contains("attachment")
        || (!mime_base.starts_with("text/") && !mime_base.is_empty());

    if is_attachment {
        if item.attachments.len() < MAX_ATTACHMENTS_PER_ITEM {
            let filename = extract_mime_param(disp, "filename")
                .or_else(|| extract_mime_param(ct, "name"))
                .or_else(|| {
                    find_header(headers, "Content-Location")
                        .and_then(|loc| loc.rsplit('/').next().map(str::to_owned))
                })
                .map(|s| decode_rfc2047_words(&s))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("attachment_{}.bin", item.attachments.len() + 1));
            item.attachments.push(WebAttachment {
                filename,
                mime_type: mime_base,
                data: decoded,
            });
        }
    } else if mime_base == "text/html" {
        let html_str = String::from_utf8_lossy(&decoded).trim().to_owned();
        if item.body_text.is_empty() {
            item.body_text = html_to_plain_text(&html_str);
        }
        item.body_html = Some(html_str);
    } else {
        let txt = String::from_utf8_lossy(&decoded).trim().to_owned();
        if !txt.is_empty() {
            if !item.body_text.is_empty() {
                item.body_text.push('\n');
            }
            item.body_text.push_str(&txt);
        }
    }
}

fn parse_rfc5322_message(raw: &str, idx: usize) -> Option<WebItem> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (headers, body) = split_headers_body(trimmed);
    if headers.is_empty() {
        return None;
    }
    let subject = find_header(&headers, "Subject")
        .map_or_else(|| "(No Subject)".to_owned(), decode_rfc2047_words);
    let from = find_header(&headers, "From").map(decode_rfc2047_words);
    let to = find_header(&headers, "To").map(decode_rfc2047_words);
    let date = find_header(&headers, "Date").map(str::to_owned);
    let msg_id = find_header(&headers, "Message-ID")
        .or_else(|| find_header(&headers, "Content-Location"))
        .map_or_else(|| format!("msg-{}", idx + 1), str::to_owned);
    let in_reply_to = find_header(&headers, "In-Reply-To").map(str::to_owned);
    let content_loc = find_header(&headers, "Content-Location")
        .or_else(|| find_header(&headers, "Snapshot-Content-Location"))
        .map(str::to_owned);
    let mime = find_header(&headers, "Content-Type")
        .and_then(|s| s.split(';').next())
        .map(|s| s.trim().to_ascii_lowercase());

    let mut item = WebItem {
        id: msg_id,
        title: subject,
        url: content_loc,
        author: from,
        recipient: to,
        in_reply_to,
        date,
        mime_type: mime,
        headers: headers.clone(),
        ..WebItem::default()
    };
    parse_mime_entity(&headers, body, &mut item, 0);
    Some(item)
}

fn parse_eml(text: &str) -> Result<WebDoc> {
    let item = parse_rfc5322_message(text, 0)
        .ok_or_else(|| Error::codec("eml", "missing RFC 5322 email headers"))?;
    let title = Some(item.title.clone());
    Ok(WebDoc {
        web_kind: "mail".to_owned(),
        title,
        items: vec![item],
        ..WebDoc::default()
    })
}

fn parse_mbox(text: &str) -> Result<WebDoc> {
    let mut raw_messages: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut saw_from = false;

    for line in text.lines() {
        let clean_line = line.trim_end_matches('\r');
        if clean_line.starts_with("From ") && clean_line.len() > 8 {
            saw_from = true;
            if !current.trim().is_empty() {
                raw_messages.push(std::mem::take(&mut current));
            }
            continue;
        }
        // Unescape mboxrd/mboxo `>From ` quoting
        if let Some(rest) = clean_line.strip_prefix(">From ") {
            current.push_str("From ");
            current.push_str(rest);
        } else {
            current.push_str(clean_line);
        }
        current.push('\n');
    }
    if !current.trim().is_empty() {
        raw_messages.push(current);
    }

    if !saw_from && raw_messages.is_empty() {
        return Err(Error::codec("mbox", "no valid MBOX messages found"));
    }

    let mut items = Vec::new();
    for (idx, raw) in raw_messages.iter().take(MAX_WEB_ITEMS).enumerate() {
        if let Some(msg) = parse_rfc5322_message(raw, idx) {
            items.push(msg);
        }
    }
    if items.is_empty() {
        return Err(Error::codec("mbox", "MBOX contained no parseable RFC 5322 messages"));
    }
    Ok(WebDoc {
        web_kind: "mail".to_owned(),
        title: Some(format!("Mailbox ({} messages)", items.len())),
        items,
        ..WebDoc::default()
    })
}

fn parse_mhtml(text: &str) -> Result<WebDoc> {
    let (headers, body) = split_headers_body(text.trim());
    if headers.is_empty() {
        return Err(Error::codec("mhtml", "invalid MHTML MIME header"));
    }
    let mut item = parse_rfc5322_message(text, 0)
        .ok_or_else(|| Error::codec("mhtml", "failed to parse MHTML snapshot"))?;
    if item.url.is_none() {
        item.url = find_header(&headers, "Snapshot-Content-Location")
            .or_else(|| find_header(&headers, "Content-Location"))
            .map(str::to_owned);
    }
    if item.mime_type.is_none() {
        item.mime_type = Some("text/html".to_owned());
    }
    // If body is raw HTML with no multipart boundary, preserve it
    if item.body_html.is_none() && body.contains('<') {
        item.body_html = Some(body.trim().to_owned());
    }
    let title = Some(item.title.clone());
    let site_url = item.url.clone();
    Ok(WebDoc {
        web_kind: "capture".to_owned(),
        title,
        site_url,
        items: vec![item],
        ..WebDoc::default()
    })
}

// ---------------------------------------------------------------------------
// 3. HAR (HTTP Archive 1.2 JSON)
// ---------------------------------------------------------------------------

fn parse_har(text: &str) -> Result<WebDoc> {
    let val: serde_json::Value =
        serde_json::from_str(text).map_err(|e| Error::codec("har", format!("invalid HAR JSON: {e}")))?;
    let log = val
        .get("log")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| Error::codec("har", "missing top-level `log` object in HAR"))?;
    let raw_entries = log
        .get("entries")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| Error::codec("har", "missing `log.entries` array in HAR"))?;

    let page_title = log
        .get("pages")
        .and_then(serde_json::Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|p| p.get("title"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);

    let mut items = Vec::with_capacity(raw_entries.len().min(MAX_WEB_ITEMS));
    for (idx, ent) in raw_entries.iter().take(MAX_WEB_ITEMS).enumerate() {
        let req = ent.get("request").and_then(serde_json::Value::as_object);
        let resp = ent.get("response").and_then(serde_json::Value::as_object);
        let method = req
            .and_then(|r| r.get("method"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("GET")
            .to_owned();
        let url = req
            .and_then(|r| r.get("url"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned();
        let status = resp
            .and_then(|r| r.get("status"))
            .and_then(serde_json::Value::as_u64)
            .and_then(|n| u16::try_from(n).ok());
        let duration_ms = ent.get("time").and_then(serde_json::Value::as_f64);
        let date = ent
            .get("startedDateTime")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);

        let content = resp.and_then(|r| r.get("content")).and_then(serde_json::Value::as_object);
        let mime_type = content
            .and_then(|c| c.get("mimeType"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let body_text = content
            .and_then(|c| c.get("text"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned();

        let mut headers = Vec::new();
        for src in [req, resp].into_iter().flatten() {
            if let Some(arr) = src.get("headers").and_then(serde_json::Value::as_array) {
                for h in arr {
                    if let (Some(n), Some(v)) = (
                        h.get("name").and_then(serde_json::Value::as_str),
                        h.get("value").and_then(serde_json::Value::as_str),
                    ) {
                        headers.push((n.to_owned(), v.to_owned()));
                    }
                }
            }
        }

        let host = extract_domain(&url);
        let short_path = url_path_only(&url);
        items.push(WebItem {
            id: format!("har-{}", idx + 1),
            title: format!("{method} {short_path}"),
            url: if url.is_empty() { None } else { Some(url) },
            author: host,
            date,
            method: Some(method),
            status,
            mime_type: mime_type.clone(),
            duration_ms,
            body_html: if mime_type.as_deref().is_some_and(|m| m.contains("html")) {
                Some(body_text.clone())
            } else {
                None
            },
            body_text,
            headers,
            ..WebItem::default()
        });
    }

    let first_url = items.first().and_then(|i| i.url.clone());
    Ok(WebDoc {
        web_kind: "capture".to_owned(),
        title: page_title.or_else(|| Some(format!("HAR Capture ({} requests)", items.len()))),
        site_url: first_url,
        items,
        ..WebDoc::default()
    })
}

// ---------------------------------------------------------------------------
// 4. WARC (ISO 28500 Web ARChive 1.0 / 1.1)
// ---------------------------------------------------------------------------

#[expect(clippy::too_many_lines, reason = "parses WARC/1.0-1.1 records and embedded HTTP responses sequentially")]
fn parse_warc(bytes: &[u8]) -> Result<WebDoc> {
    let text = String::from_utf8_lossy(bytes);
    if !text.trim_start().starts_with("WARC/") {
        return Err(Error::codec("warc", "missing WARC/1.0 or WARC/1.1 record magic"));
    }

    let mut items = Vec::new();
    let mut pos = 0usize;
    let raw = text.as_bytes();

    while pos < raw.len() && items.len() < MAX_WEB_ITEMS {
        // Skip leading CRLF/LF between records
        while pos < raw.len() && matches!(raw[pos], b'\r' | b'\n' | b' ') {
            pos += 1;
        }
        if pos >= raw.len() {
            break;
        }
        if !raw[pos..].starts_with(b"WARC/") {
            break;
        }
        let rest_str = &text[pos..];
        let sep = rest_str
            .find("\r\n\r\n")
            .map(|i| (i, 4))
            .or_else(|| rest_str.find("\n\n").map(|i| (i, 2)));
        let Some((hdr_end, sep_len)) = sep else {
            break;
        };
        let hdr_block = &rest_str[..hdr_end];
        let mut warc_headers: Vec<(String, String)> = Vec::new();
        for line in hdr_block.lines().skip(1) {
            if let Some((k, v)) = line.trim_end_matches('\r').split_once(':') {
                warc_headers.push((k.trim().to_owned(), v.trim().to_owned()));
            }
        }
        let content_len = find_header(&warc_headers, "Content-Length")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(0);
        let payload_start = pos + hdr_end + sep_len;
        let payload_end = payload_start.saturating_add(content_len).min(raw.len());
        let payload = &text[payload_start..payload_end];
        pos = payload_end.max(pos + 1);

        let rec_type = find_header(&warc_headers, "WARC-Type")
            .unwrap_or("response")
            .to_ascii_lowercase();
        if rec_type == "warcinfo" {
            continue;
        }
        let uri = find_header(&warc_headers, "WARC-Target-URI").map(str::to_owned);
        let date = find_header(&warc_headers, "WARC-Date").map(str::to_owned);
        let rec_id = find_header(&warc_headers, "WARC-Record-ID")
            .map_or_else(|| format!("warc-{}", items.len() + 1), str::to_owned);

        // Parse embedded HTTP response status/headers/body when `response`
        let mut status: Option<u16> = None;
        let mut method: Option<String> = None;
        let mut http_headers = warc_headers.clone();
        let mut body_str = payload.to_owned();
        if rec_type == "response" && payload.starts_with("HTTP/") {
            let (hh, hb) = split_headers_body(payload);
            if let Some(first_line) = payload.lines().next() {
                status = first_line
                    .split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse::<u16>().ok());
            }
            http_headers.extend(hh);
            hb.clone_into(&mut body_str);
            method = Some("GET".to_owned());
        } else if rec_type == "request" {
            continue; // Prefer response records; keep request only if no responses exist
        }

        let mime = find_header(&http_headers, "Content-Type")
            .and_then(|s| s.split(';').next())
            .map(|s| s.trim().to_ascii_lowercase());
        let host = uri.as_deref().and_then(extract_domain);
        let path_lbl = uri.as_deref().map_or_else(|| rec_type.clone(), url_path_only);
        items.push(WebItem {
            id: rec_id,
            title: format!("{} {path_lbl}", method.as_deref().unwrap_or("GET")),
            url: uri,
            author: host,
            date,
            method,
            status: status.or(Some(200)),
            mime_type: mime.clone(),
            body_html: if mime.as_deref().is_some_and(|m| m.contains("html")) {
                Some(body_str.clone())
            } else {
                None
            },
            body_text: if mime.as_deref().is_some_and(|m| m.contains("html")) {
                html_to_plain_text(&body_str)
            } else {
                body_str
            },
            headers: http_headers,
            ..WebItem::default()
        });
    }

    if items.is_empty() {
        return Err(Error::codec("warc", "no WARC response/resource records found"));
    }
    let first_url = items.first().and_then(|i| i.url.clone());
    Ok(WebDoc {
        web_kind: "capture".to_owned(),
        title: Some(format!("WARC Archive ({} records)", items.len())),
        site_url: first_url,
        items,
        ..WebDoc::default()
    })
}

// ---------------------------------------------------------------------------
// 5. RSS 2.0, 6. Atom 1.0, 7. JSON Feed 1.1, 8. OPML 2.0
// ---------------------------------------------------------------------------

fn parse_rss(text: &str) -> Result<WebDoc> {
    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut in_item = false;
    let mut cur_tag = String::new();
    let mut doc = WebDoc {
        web_kind: "feed".to_owned(),
        ..WebDoc::default()
    };
    let mut cur_item = WebItem::default();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase();
                if name == "item" {
                    in_item = true;
                    cur_item = WebItem::default();
                } else {
                    cur_tag = name;
                }
            }
            Ok(quick_xml::events::Event::End(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase();
                if name == "item" && in_item {
                    in_item = false;
                    if cur_item.id.is_empty() {
                        cur_item.id = cur_item
                            .url
                            .clone()
                            .unwrap_or_else(|| format!("rss-{}", doc.items.len() + 1));
                    }
                    if doc.items.len() < MAX_WEB_ITEMS {
                        doc.items.push(std::mem::take(&mut cur_item));
                    }
                }
                cur_tag.clear();
            }
            Ok(quick_xml::events::Event::Text(e)) => {
                let val = e.unescape().map_or_else(
                    |_| String::from_utf8_lossy(e.as_ref()).into_owned(),
                    std::borrow::Cow::into_owned,
                );
                assign_rss_text(&mut doc, &mut cur_item, in_item, &cur_tag, val);
            }
            Ok(quick_xml::events::Event::CData(e)) => {
                let val = String::from_utf8_lossy(e.as_ref()).into_owned();
                assign_rss_text(&mut doc, &mut cur_item, in_item, &cur_tag, val);
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Err(e) => return Err(Error::codec("rss", format!("RSS XML parse error: {e}"))),
            _ => {}
        }
        buf.clear();
    }

    if doc.items.is_empty() && doc.title.is_none() {
        return Err(Error::codec("rss", "not a valid RSS 2.0 feed"));
    }
    Ok(doc)
}

fn assign_rss_text(
    doc: &mut WebDoc,
    item: &mut WebItem,
    in_item: bool,
    tag: &str,
    val: String,
) {
    if val.is_empty() {
        return;
    }
    if in_item {
        match tag {
            "title" => item.title = val,
            "link" => item.url = Some(val),
            "guid" => item.id = val,
            "pubdate" | "date" => item.date = Some(val),
            "author" | "creator" => item.author = Some(val),
            "category" => item.tags.push(val),
            "description" | "encoded" => {
                if val.contains('<') {
                    item.body_text = html_to_plain_text(&val);
                    item.body_html = Some(val);
                } else {
                    item.body_text = val;
                }
            }
            _ => {}
        }
    } else {
        match tag {
            "title" if doc.title.is_none() => doc.title = Some(val),
            "link" if doc.site_url.is_none() => doc.site_url = Some(val),
            "description" if doc.description.is_none() => doc.description = Some(val),
            _ => {}
        }
    }
}

fn parse_atom(text: &str) -> Result<WebDoc> {
    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut in_entry = false;
    let mut in_author = false;
    let mut cur_tag = String::new();
    let mut doc = WebDoc {
        web_kind: "feed".to_owned(),
        ..WebDoc::default()
    };
    let mut cur_item = WebItem::default();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase();
                if name == "entry" {
                    in_entry = true;
                    cur_item = WebItem::default();
                } else if name == "author" {
                    in_author = true;
                } else if name == "link" {
                    extract_atom_link(&e, &mut doc, &mut cur_item, in_entry);
                } else if name == "category" && in_entry {
                    if let Some(term) = get_xml_attr(&e, "term") {
                        cur_item.tags.push(term);
                    }
                } else {
                    cur_tag = name;
                }
            }
            Ok(quick_xml::events::Event::Empty(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase();
                if name == "link" {
                    extract_atom_link(&e, &mut doc, &mut cur_item, in_entry);
                } else if name == "category"
                    && in_entry
                    && let Some(term) = get_xml_attr(&e, "term")
                {
                    cur_item.tags.push(term);
                }
            }
            Ok(quick_xml::events::Event::End(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase();
                if name == "entry" && in_entry {
                    in_entry = false;
                    if cur_item.id.is_empty() {
                        cur_item.id = cur_item
                            .url
                            .clone()
                            .unwrap_or_else(|| format!("atom-{}", doc.items.len() + 1));
                    }
                    if doc.items.len() < MAX_WEB_ITEMS {
                        doc.items.push(std::mem::take(&mut cur_item));
                    }
                } else if name == "author" {
                    in_author = false;
                }
                cur_tag.clear();
            }
            Ok(quick_xml::events::Event::Text(e)) => {
                let val = e.unescape().map_or_else(
                    |_| String::from_utf8_lossy(e.as_ref()).into_owned(),
                    std::borrow::Cow::into_owned,
                );
                assign_atom_text(&mut doc, &mut cur_item, in_entry, in_author, &cur_tag, val);
            }
            Ok(quick_xml::events::Event::CData(e)) => {
                let val = String::from_utf8_lossy(e.as_ref()).into_owned();
                assign_atom_text(&mut doc, &mut cur_item, in_entry, in_author, &cur_tag, val);
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Err(e) => return Err(Error::codec("atom", format!("Atom XML parse error: {e}"))),
            _ => {}
        }
        buf.clear();
    }

    if doc.items.is_empty() && doc.title.is_none() {
        return Err(Error::codec("atom", "not a valid Atom 1.0 feed"));
    }
    Ok(doc)
}

fn get_xml_attr(e: &quick_xml::events::BytesStart<'_>, attr_name: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref());
        if key.eq_ignore_ascii_case(attr_name) {
            return Some(attr.unescape_value().map_or_else(
                |_| String::from_utf8_lossy(&attr.value).into_owned(),
                std::borrow::Cow::into_owned,
            ));
        }
    }
    None
}

fn extract_atom_link(
    e: &quick_xml::events::BytesStart<'_>,
    doc: &mut WebDoc,
    item: &mut WebItem,
    in_entry: bool,
) {
    let Some(href) = get_xml_attr(e, "href") else {
        return;
    };
    let rel = get_xml_attr(e, "rel").unwrap_or_else(|| "alternate".to_owned());
    if in_entry {
        if item.url.is_none() || rel.eq_ignore_ascii_case("alternate") {
            item.url = Some(href);
        }
    } else if doc.site_url.is_none() || rel.eq_ignore_ascii_case("alternate") {
        doc.site_url = Some(href);
    }
}

fn assign_atom_text(
    doc: &mut WebDoc,
    item: &mut WebItem,
    in_entry: bool,
    in_author: bool,
    tag: &str,
    val: String,
) {
    if val.is_empty() {
        return;
    }
    if in_entry {
        match tag {
            "title" => item.title = val,
            "id" => item.id = val,
            "updated" | "published" => {
                if item.date.is_none() || tag == "published" {
                    item.date = Some(val);
                }
            }
            "name" | "email" if in_author => {
                if item.author.is_none() || tag == "name" {
                    item.author = Some(val);
                }
            }
            "summary" | "content" => {
                if val.contains('<') {
                    item.body_text = html_to_plain_text(&val);
                    item.body_html = Some(val);
                } else {
                    item.body_text = val;
                }
            }
            _ => {}
        }
    } else {
        match tag {
            "title" if doc.title.is_none() => doc.title = Some(val),
            "subtitle" if doc.description.is_none() => doc.description = Some(val),
            _ => {}
        }
    }
}

fn parse_json_feed(text: &str) -> Result<WebDoc> {
    let val: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| Error::codec("jsonfeed", format!("invalid JSON Feed: {e}")))?;
    let obj = val
        .as_object()
        .ok_or_else(|| Error::codec("jsonfeed", "JSON Feed root must be an object"))?;
    let version = obj
        .get("version")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    if !version.contains("jsonfeed.org") && obj.get("items").is_none() {
        return Err(Error::codec("jsonfeed", "missing JSON Feed `version` or `items`"));
    }

    let mut doc = WebDoc {
        web_kind: "feed".to_owned(),
        title: obj
            .get("title")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        site_url: obj
            .get("home_page_url")
            .or_else(|| obj.get("feed_url"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        description: obj
            .get("description")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        items: Vec::new(),
    };

    if let Some(arr) = obj.get("items").and_then(serde_json::Value::as_array) {
        for (idx, it) in arr.iter().take(MAX_WEB_ITEMS).enumerate() {
            let id = it
                .get("id")
                .and_then(serde_json::Value::as_str)
                .map_or_else(|| format!("jf-{}", idx + 1), str::to_owned);
            let title = it
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("(Untitled)")
                .to_owned();
            let url = it
                .get("url")
                .or_else(|| it.get("external_url"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            let date = it
                .get("date_published")
                .or_else(|| it.get("date_modified"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            let author = it
                .get("authors")
                .and_then(serde_json::Value::as_array)
                .and_then(|a| a.first())
                .and_then(|a| a.get("name"))
                .and_then(serde_json::Value::as_str)
                .or_else(|| {
                    it.get("author")
                        .and_then(|a| a.get("name"))
                        .and_then(serde_json::Value::as_str)
                })
                .map(str::to_owned);
            let html = it
                .get("content_html")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            let body_text = it
                .get("content_text")
                .or_else(|| it.get("summary"))
                .and_then(serde_json::Value::as_str)
                .map_or_else(
                    || html.as_deref().map(html_to_plain_text).unwrap_or_default(),
                    str::to_owned,
                );
            let tags: Vec<String> = it
                .get("tags")
                .and_then(serde_json::Value::as_array)
                .map(|t| {
                    t.iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();

            doc.items.push(WebItem {
                id,
                title,
                url,
                author,
                date,
                body_text,
                body_html: html,
                tags,
                ..WebItem::default()
            });
        }
    }
    Ok(doc)
}

fn parse_opml(text: &str) -> Result<WebDoc> {
    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut doc = WebDoc {
        web_kind: "outline".to_owned(),
        ..WebDoc::default()
    };
    let mut in_title = false;
    let mut folder_stack: Vec<String> = Vec::new();

    let push_outline = |e: &quick_xml::events::BytesStart<'_>,
                        doc: &mut WebDoc,
                        folders: &[String]| {
        let text_attr = get_xml_attr(e, "text")
            .or_else(|| get_xml_attr(e, "title"))
            .unwrap_or_default();
        let xml_url = get_xml_attr(e, "xmlUrl");
        let html_url = get_xml_attr(e, "htmlUrl").or_else(|| get_xml_attr(e, "url"));
        let desc = get_xml_attr(e, "description").unwrap_or_default();
        if (xml_url.is_some() || html_url.is_some()) && doc.items.len() < MAX_WEB_ITEMS {
            let id = xml_url
                .clone()
                .or_else(|| html_url.clone())
                .unwrap_or_else(|| format!("opml-{}", doc.items.len() + 1));
            doc.items.push(WebItem {
                id,
                title: if text_attr.is_empty() {
                    "Subscription".to_owned()
                } else {
                    text_attr
                },
                url: html_url.or_else(|| xml_url.clone()),
                feed_url: xml_url,
                author: folders.last().cloned(),
                body_text: desc,
                tags: folders.to_vec(),
                ..WebItem::default()
            });
        }
    };

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase();
                if name == "title" {
                    in_title = true;
                } else if name == "outline" {
                    let has_url =
                        get_xml_attr(&e, "xmlUrl").is_some() || get_xml_attr(&e, "htmlUrl").is_some();
                    if has_url {
                        push_outline(&e, &mut doc, &folder_stack);
                        folder_stack.push(String::new());
                    } else {
                        let folder = get_xml_attr(&e, "text")
                            .or_else(|| get_xml_attr(&e, "title"))
                            .unwrap_or_else(|| "Folder".to_owned());
                        folder_stack.push(folder);
                    }
                }
            }
            Ok(quick_xml::events::Event::Empty(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase();
                if name == "outline" {
                    push_outline(&e, &mut doc, &folder_stack);
                }
            }
            Ok(quick_xml::events::Event::End(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase();
                if name == "title" {
                    in_title = false;
                } else if name == "outline" {
                    folder_stack.pop();
                }
            }
            Ok(quick_xml::events::Event::Text(e)) if in_title => {
                let val = e.unescape().map_or_else(
                    |_| String::from_utf8_lossy(e.as_ref()).into_owned(),
                    std::borrow::Cow::into_owned,
                );
                if !val.is_empty() && doc.title.is_none() {
                    doc.title = Some(val);
                }
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Err(e) => return Err(Error::codec("opml", format!("OPML XML parse error: {e}"))),
            _ => {}
        }
        buf.clear();
    }

    if doc.items.is_empty() && doc.title.is_none() {
        return Err(Error::codec("opml", "not a valid OPML 2.0 document"));
    }
    Ok(doc)
}

// ---------------------------------------------------------------------------
// Symbolic operations (8 ops)
// ---------------------------------------------------------------------------

fn redact_emails_in_str(s: &str) -> (String, usize) {
    let mut out = String::with_capacity(s.len());
    let mut hits = 0usize;
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if let Some((end, is_email)) = scan_email_at(s, i)
            && is_email
        {
            out.push_str("[REDACTED_EMAIL]");
            hits += 1;
            i = end;
            continue;
        }
        let ch = s[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, hits)
}

fn scan_email_at(s: &str, start: usize) -> Option<(usize, bool)> {
    let bytes = s.as_bytes();
    if start > 0 {
        let prev = bytes[start - 1];
        if prev.is_ascii_alphanumeric() || matches!(prev, b'.' | b'_' | b'%' | b'+' | b'-') {
            return None;
        }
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
    let mut has_dot = false;
    while i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'.' | b'-'))
    {
        if bytes[i] == b'.' {
            has_dot = true;
        }
        i += 1;
    }
    // Trim trailing punctuation dots
    while i > dom_start && bytes[i - 1] == b'.' {
        i -= 1;
    }
    let domain = &s[dom_start..i];
    if has_dot
        && domain.len() >= 4
        && let Some((_, tld)) = domain.rsplit_once('.')
        && tld.len() >= 2
        && tld.bytes().all(|b| b.is_ascii_alphabetic())
    {
        return Some((i, true));
    }
    None
}

fn redact_ipv4_in_str(s: &str) -> (String, usize) {
    let mut out = String::with_capacity(s.len());
    let mut hits = 0usize;
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit()
            && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'.'))
            && let Some(end) = scan_ipv4_at(s, i)
        {
            out.push_str("[REDACTED_IP]");
            hits += 1;
            i = end;
            continue;
        }
        let ch = s[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, hits)
}

fn scan_ipv4_at(s: &str, start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = start;
    for oct in 0..4 {
        let d_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() && i - d_start < 3 {
            i += 1;
        }
        if i == d_start {
            return None;
        }
        let val = s[d_start..i].parse::<u16>().ok()?;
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
    for marker in ["Bearer ", "bearer ", "token=", "api_key=", "apikey=", "secret="] {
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
                rest = &after[end..];
            } else {
                out.push_str(&after[..end]);
                rest = &after[end..];
            }
        }
        out.push_str(rest);
        current = out;
    }
    (current, hits)
}

fn is_secret_header_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "authorization"
            | "proxy-authorization"
            | "cookie"
            | "set-cookie"
            | "x-api-key"
            | "x-auth-token"
    )
}

fn is_tracking_header_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "received"
            | "x-originating-ip"
            | "x-forwarded-for"
            | "x-real-ip"
            | "x-mailer"
            | "user-agent"
            | "referer"
            | "cookie"
            | "set-cookie"
            | "x-request-id"
            | "x-client-data"
    )
}

fn strip_tracking_query_params(url: &str) -> (String, usize) {
    let Some((base, query)) = url.split_once('?') else {
        return (url.to_owned(), 0);
    };
    let (q_part, frag) = match query.split_once('#') {
        Some((q, f)) => (q, Some(f)),
        None => (query, None),
    };
    let mut kept = Vec::new();
    let mut removed = 0usize;
    for raw_pair in q_part.split('&') {
        if raw_pair.is_empty() {
            continue;
        }
        let pair = raw_pair.strip_prefix("amp;").unwrap_or(raw_pair);
        let key = pair.split('=').next().unwrap_or("").to_ascii_lowercase();
        if key.starts_with("utm_")
            || matches!(key.as_str(), "fbclid" | "gclid" | "mc_cid" | "mc_eid" | "ref_src")
        {
            removed += 1;
        } else {
            kept.push(raw_pair);
        }
    }
    let mut out = base.to_owned();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    (out, removed)
}

fn find_http_scheme(s: &str) -> Option<usize> {
    let lower = s.to_ascii_lowercase();
    match (lower.find("http://"), lower.find("https://")) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn strip_tracking_urls_in_text(text: &str) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut removed = 0usize;
    let mut rest = text;
    while let Some(earliest) = find_http_scheme(rest) {
        out.push_str(&rest[..earliest]);
        let after = &rest[earliest..];
        let end = after
            .find(|c: char| c.is_ascii_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')'))
            .unwrap_or(after.len());
        let url = &after[..end];
        let (clean, n) = strip_tracking_query_params(url);
        out.push_str(&clean);
        removed += n;
        rest = &after[end..];
    }
    out.push_str(rest);
    (out, removed)
}

fn apply_redact_pii(
    doc: &mut WebDoc,
    redact_emails: bool,
    redact_tokens: bool,
    redact_ips: bool,
) -> usize {
    let mut total = 0usize;
    let scrub = |text: &str, count: &mut usize| -> String {
        let mut s = text.to_owned();
        if redact_emails {
            let (next, h) = redact_emails_in_str(&s);
            s = next;
            *count += h;
        }
        if redact_tokens {
            let (next, h) = redact_tokens_in_str(&s);
            s = next;
            *count += h;
        }
        if redact_ips {
            let (next, h) = redact_ipv4_in_str(&s);
            s = next;
            *count += h;
        }
        s
    };

    if let Some(site_url) = doc.site_url.as_mut() {
        *site_url = scrub(site_url, &mut total);
    }

    for item in &mut doc.items {
        item.title = scrub(&item.title, &mut total);
        item.body_text = scrub(&item.body_text, &mut total);
        if let Some(html) = item.body_html.as_mut() {
            *html = scrub(html, &mut total);
        }
        if let Some(a) = item.author.as_mut() {
            *a = scrub(a, &mut total);
        }
        if let Some(r) = item.recipient.as_mut() {
            *r = scrub(r, &mut total);
        }
        if let Some(u) = item.url.as_mut() {
            *u = scrub(u, &mut total);
        }
        for (k, v) in &mut item.headers {
            if redact_tokens && is_secret_header_name(k) && v != "[REDACTED_TOKEN]" {
                "[REDACTED_TOKEN]".clone_into(v);
                total += 1;
            } else {
                *v = scrub(v, &mut total);
            }
        }
    }
    total
}

fn apply_strip_headers(doc: &mut WebDoc, headers: &[String], strip_tracking: bool) -> usize {
    let mut removed = 0usize;
    let targets: Vec<String> = headers
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .filter(|h| !h.is_empty())
        .collect();

    if strip_tracking
        && let Some(site_url) = doc.site_url.as_mut()
    {
        let (clean, n) = strip_tracking_query_params(site_url);
        *site_url = clean;
        removed += n;
    }

    for item in &mut doc.items {
        let before = item.headers.len();
        item.headers.retain(|(k, _)| {
            let kl = k.to_ascii_lowercase();
            if targets.iter().any(|t| t == &kl) {
                return false;
            }
            if strip_tracking && is_tracking_header_name(&kl) {
                return false;
            }
            true
        });
        removed += before.saturating_sub(item.headers.len());
        if strip_tracking {
            for (_, val) in &mut item.headers {
                let (clean_v, vn) = strip_tracking_urls_in_text(val);
                if vn > 0 {
                    *val = clean_v;
                    removed += vn;
                }
            }
            if let Some(url) = item.url.as_mut() {
                let (clean, n) = strip_tracking_query_params(url);
                *url = clean;
                removed += n;
            }
            if let Some(furl) = item.feed_url.as_mut() {
                let (clean, n) = strip_tracking_query_params(furl);
                *furl = clean;
                removed += n;
            }
            let (clean_body, bn) = strip_tracking_urls_in_text(&item.body_text);
            if bn > 0 {
                item.body_text = clean_body;
                removed += bn;
            }
            if let Some(html) = item.body_html.as_mut() {
                let (clean_html, hn) = strip_tracking_urls_in_text(html);
                if hn > 0 {
                    *html = clean_html;
                    removed += hn;
                }
            }
        }
    }
    removed
}

fn apply_strip_attachments(doc: &mut WebDoc, keep_mime: &[String]) -> usize {
    let mut removed = 0usize;
    let keep: Vec<String> = keep_mime
        .iter()
        .map(|m| m.trim().to_ascii_lowercase())
        .filter(|m| !m.is_empty())
        .collect();
    for item in &mut doc.items {
        let before = item.attachments.len();
        if keep.is_empty() {
            item.attachments.clear();
        } else {
            item.attachments
                .retain(|a| keep.iter().any(|k| a.mime_type.to_ascii_lowercase().starts_with(k)));
        }
        removed += before.saturating_sub(item.attachments.len());
    }
    removed
}

fn apply_filter(
    doc: &mut WebDoc,
    query: Option<&str>,
    sender_or_domain: Option<&str>,
    min_status: Option<u16>,
    max_status: Option<u16>,
) {
    let q = query.map(str::to_ascii_lowercase);
    let sd = sender_or_domain.map(str::to_ascii_lowercase);

    doc.items.retain(|item| {
        if let Some(ref needle) = q
            && !needle.is_empty()
        {
            let hit = item.title.to_ascii_lowercase().contains(needle)
                || item.body_text.to_ascii_lowercase().contains(needle)
                || item
                    .url
                    .as_deref()
                    .is_some_and(|u| u.to_ascii_lowercase().contains(needle))
                || item
                    .tags
                    .iter()
                    .any(|t| t.to_ascii_lowercase().contains(needle));
            if !hit {
                return false;
            }
        }
        if let Some(ref needle) = sd
            && !needle.is_empty()
        {
            let hit = item
                .author
                .as_deref()
                .is_some_and(|a| a.to_ascii_lowercase().contains(needle))
                || item
                    .url
                    .as_deref()
                    .is_some_and(|u| u.to_ascii_lowercase().contains(needle));
            if !hit {
                return false;
            }
        }
        if let Some(min_s) = min_status
            && item.status.is_some_and(|s| s < min_s)
        {
            return false;
        }
        if let Some(max_s) = max_status
            && item.status.is_some_and(|s| s > max_s)
        {
            return false;
        }
        true
    });
}

fn apply_dedupe(doc: &mut WebDoc, by_url_or_id: bool) {
    let mut seen = BTreeSet::new();
    doc.items.retain(|item| {
        let key = if by_url_or_id {
            item.url
                .as_deref()
                .filter(|s| !s.is_empty())
                .or(if item.id.is_empty() {
                    None
                } else {
                    Some(item.id.as_str())
                })
                .unwrap_or(&item.title)
                .to_ascii_lowercase()
        } else {
            format!(
                "{}|{}",
                item.title.to_ascii_lowercase(),
                item.date.as_deref().unwrap_or("")
            )
        };
        seen.insert(key)
    });
}

fn apply_sort(doc: &mut WebDoc, by: &str, descending: bool) {
    match by.trim().to_ascii_lowercase().as_str() {
        "title" | "subject" => doc.items.sort_by(|a, b| a.title.cmp(&b.title)),
        "duration" | "time" => doc.items.sort_by(|a, b| {
            a.duration_ms
                .unwrap_or(0.0)
                .total_cmp(&b.duration_ms.unwrap_or(0.0))
        }),
        "size" => doc.items.sort_by_key(|a| a.body_text.len()),
        _ => doc
            .items
            .sort_by(|a, b| a.date.as_deref().unwrap_or("").cmp(b.date.as_deref().unwrap_or(""))),
    }
    if descending {
        doc.items.reverse();
    }
}

fn apply_strip_html(doc: &mut WebDoc) -> usize {
    let mut converted = 0usize;
    for item in &mut doc.items {
        if let Some(html) = item.body_html.take() {
            item.body_text = html_to_plain_text(&html);
            converted += 1;
        } else if item.body_text.contains('<') && item.body_text.contains('>') {
            item.body_text = html_to_plain_text(&item.body_text);
            converted += 1;
        }
    }
    converted
}

fn canonicalize_single_url(url: &str, strip_fragments: bool, force_https: bool) -> String {
    let trimmed = url.trim();
    let Some((raw_scheme, after_scheme)) = trimmed.split_once("://") else {
        return trimmed.to_owned();
    };
    let orig_scheme = raw_scheme.to_ascii_lowercase();
    let mut scheme = orig_scheme.clone();
    if force_https && scheme == "http" {
        "https".clone_into(&mut scheme);
    }

    let (without_frag, frag) = match after_scheme.split_once('#') {
        Some((before, f)) => (before, Some(f)),
        None => (after_scheme, None),
    };
    let (authority_and_path, raw_query) = match without_frag.split_once('?') {
        Some((ap, q)) => (ap, Some(q)),
        None => (without_frag, None),
    };
    let (raw_authority, raw_path) = match authority_and_path.split_once('/') {
        Some((a, p)) => (a, format!("/{p}")),
        None => (authority_and_path, String::new()),
    };

    let mut host_port = raw_authority.to_ascii_lowercase();
    if orig_scheme == "http" {
        if let Some(stripped) = host_port.strip_suffix(":80") {
            host_port = stripped.to_owned();
        }
    } else if orig_scheme == "https"
        && let Some(stripped) = host_port.strip_suffix(":443")
    {
        host_port = stripped.to_owned();
    }

    let mut out = format!("{scheme}://{host_port}{raw_path}");
    if let Some(q) = raw_query {
        let mut pairs: Vec<String> = q
            .split('&')
            .filter_map(|raw_pair| {
                if raw_pair.is_empty() {
                    return None;
                }
                let clean = raw_pair.strip_prefix("amp;").unwrap_or(raw_pair);
                let key = clean.split('=').next().unwrap_or("").to_ascii_lowercase();
                if key.starts_with("utm_")
                    || matches!(key.as_str(), "fbclid" | "gclid" | "mc_cid" | "mc_eid" | "ref_src")
                {
                    None
                } else {
                    Some(clean.to_owned())
                }
            })
            .collect();
        pairs.sort();
        if !pairs.is_empty() {
            out.push('?');
            out.push_str(&pairs.join("&"));
        }
    }
    if !strip_fragments && let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    out
}

fn canonicalize_urls_in_text(
    text: &str,
    strip_fragments: bool,
    force_https: bool,
) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut changed = 0usize;
    let mut rest = text;
    while let Some(earliest) = find_http_scheme(rest) {
        out.push_str(&rest[..earliest]);
        let after = &rest[earliest..];
        let end = after
            .find(|c: char| c.is_ascii_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')'))
            .unwrap_or(after.len());
        let orig = &after[..end];
        let canon = canonicalize_single_url(orig, strip_fragments, force_https);
        if canon != orig {
            changed += 1;
        }
        out.push_str(&canon);
        rest = &after[end..];
    }
    out.push_str(rest);
    (out, changed)
}

fn apply_canonicalize_urls(doc: &mut WebDoc, strip_fragments: bool, force_https: bool) -> usize {
    let mut count = 0usize;
    if let Some(site_url) = doc.site_url.as_mut() {
        let canon = canonicalize_single_url(site_url, strip_fragments, force_https);
        if &canon != site_url {
            *site_url = canon;
            count += 1;
        }
    }
    for item in &mut doc.items {
        if let Some(url) = item.url.as_mut() {
            let canon = canonicalize_single_url(url, strip_fragments, force_https);
            if &canon != url {
                *url = canon;
                count += 1;
            }
        }
        if let Some(furl) = item.feed_url.as_mut() {
            let canon = canonicalize_single_url(furl, strip_fragments, force_https);
            if &canon != furl {
                *furl = canon;
                count += 1;
            }
        }
        let (clean_body, bn) = canonicalize_urls_in_text(&item.body_text, strip_fragments, force_https);
        if bn > 0 {
            item.body_text = clean_body;
            count += bn;
        }
        if let Some(html) = item.body_html.as_mut() {
            let (clean_html, hn) = canonicalize_urls_in_text(html, strip_fragments, force_https);
            if hn > 0 {
                *html = clean_html;
                count += hn;
            }
        }
        for (_, val) in &mut item.headers {
            let (clean_val, vn) = canonicalize_urls_in_text(val, strip_fragments, force_https);
            if vn > 0 {
                *val = clean_val;
                count += vn;
            }
        }
    }
    count
}

fn collect_urls_from_text(text: &str, out: &mut Vec<String>) {
    let mut rest = text;
    while let Some(earliest) = find_http_scheme(rest) {
        let after = &rest[earliest..];
        let end = after
            .find(|c: char| c.is_ascii_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')'))
            .unwrap_or(after.len());
        let candidate = after[..end].trim_end_matches(['.', ',', ';']);
        if candidate.len() > 8 {
            out.push(candidate.to_owned());
        }
        rest = &after[end..];
    }
}

fn apply_extract_links(doc: &mut WebDoc, unique_only: bool) -> usize {
    let mut extracted = Vec::new();
    let mut seen = BTreeSet::new();

    for item in &doc.items {
        let mut urls = Vec::new();
        if let Some(u) = item.url.as_deref().filter(|s| s.starts_with("http")) {
            urls.push(u.to_owned());
        }
        if let Some(f) = item.feed_url.as_deref().filter(|s| s.starts_with("http")) {
            urls.push(f.to_owned());
        }
        collect_urls_from_text(&item.body_text, &mut urls);
        if let Some(html) = item.body_html.as_deref() {
            collect_urls_from_text(html, &mut urls);
        }

        for link in urls {
            if extracted.len() >= MAX_WEB_ITEMS {
                break;
            }
            if unique_only && !seen.insert(link.clone()) {
                continue;
            }
            let dom = extract_domain(&link);
            extracted.push(WebItem {
                id: format!("link-{}", extracted.len() + 1),
                title: dom
                    .as_deref()
                    .map_or_else(|| link.clone(), |d| format!("{d} ({})", url_path_only(&link))),
                url: Some(link.clone()),
                feed_url: Some(link.clone()),
                author: dom,
                date: item.date.clone(),
                body_text: format!("Source: {}", item.title),
                tags: item.tags.clone(),
                ..WebItem::default()
            });
        }
    }

    let count = extracted.len();
    if count > 0 {
        doc.items = extracted;
    }
    count
}

fn audit_email_auth(headers: &[(String, String)]) -> Option<&'static str> {
    let mut saw_auth = false;
    let mut saw_warn = false;
    for (k, v) in headers {
        let kl = k.to_ascii_lowercase();
        let vl = v.to_ascii_lowercase();
        if kl == "authentication-results" || kl == "arc-authentication-results" {
            saw_auth = true;
            if vl.contains("spf=fail")
                || vl.contains("dkim=fail")
                || vl.contains("dmarc=fail")
                || vl.contains("spf=permerror")
                || vl.contains("dkim=permerror")
            {
                return Some("fail");
            }
            if vl.contains("softfail")
                || vl.contains("temperror")
                || vl.contains("neutral")
                || vl.contains("none")
            {
                saw_warn = true;
            }
        } else if kl == "received-spf" {
            saw_auth = true;
            let trimmed = vl.trim_start();
            if trimmed.starts_with("fail") || trimmed.starts_with("permerror") {
                return Some("fail");
            }
            if trimmed.starts_with("softfail") || trimmed.starts_with("neutral") {
                saw_warn = true;
            }
        } else if kl == "dkim-signature" {
            saw_auth = true;
        }
    }
    if !saw_auth {
        None
    } else if saw_warn {
        Some("warn")
    } else {
        Some("pass")
    }
}

fn compute_percentile(sorted: &[f64], pct: f64) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let idx = (((sorted.len() - 1) as f64) * pct).round() as usize;
    let val = sorted[idx.min(sorted.len() - 1)];
    Some((val * 100.0).round() / 100.0)
}

// ---------------------------------------------------------------------------
// Inspection builder
// ---------------------------------------------------------------------------

#[expect(clippy::too_many_lines, reason = "aggregates structural, privacy, email auth, and latency percentile telemetry")]
pub(crate) fn build_web_info(doc: &WebDoc) -> WebInfo {
    let mut attachment_count = 0usize;
    let mut total_body_bytes = 0u64;
    let mut total_duration_ms = 0.0f64;
    let mut durations: Vec<f64> = Vec::new();
    let mut error_status_count = 0usize;
    let mut pii_findings = 0usize;
    let mut tracking_findings = 0usize;
    let mut auth_status: Option<&'static str> = None;
    let mut domain_set = BTreeSet::new();
    let mut preview_items = Vec::new();

    for item in &doc.items {
        attachment_count += item.attachments.len();
        let body_len = item.body_text.len() as u64
            + item
                .attachments
                .iter()
                .map(|a| a.data.len() as u64)
                .sum::<u64>();
        total_body_bytes = total_body_bytes.saturating_add(body_len);
        if let Some(ms) = item.duration_ms
            && ms.is_finite()
            && ms > 0.0
        {
            total_duration_ms += ms;
            durations.push(ms);
        }
        if let Some(st) = audit_email_auth(&item.headers) {
            auth_status = match (auth_status, st) {
                (Some("fail"), _) | (_, "fail") => Some("fail"),
                (Some("warn"), _) | (_, "warn") => Some("warn"),
                _ => Some("pass"),
            };
        }
        if item.status.is_some_and(|s| s >= 400) {
            error_status_count += 1;
        }

        // Count unredacted PII (emails, tokens, IPv4)
        let (_, eh) = redact_emails_in_str(&item.body_text);
        let (_, th) = redact_tokens_in_str(&item.body_text);
        let (_, ih) = redact_ipv4_in_str(&item.body_text);
        pii_findings += eh + th + ih;
        for (k, v) in &item.headers {
            if is_secret_header_name(k) && v != "[REDACTED_TOKEN]" {
                pii_findings += 1;
            }
            if is_tracking_header_name(k) {
                tracking_findings += 1;
            }
        }
        if let Some(u) = &item.url {
            let (_, utm) = strip_tracking_query_params(u);
            tracking_findings += utm;
            if let Some(dom) = extract_domain(u) {
                domain_set.insert(dom);
            }
        }
        let (_, body_utm) = strip_tracking_urls_in_text(&item.body_text);
        tracking_findings += body_utm;
        if let Some(html) = &item.body_html {
            let (_, html_utm) = strip_tracking_urls_in_text(html);
            tracking_findings += html_utm;
        }
        if let Some(a) = &item.author
            && let Some((_, dom)) = a.split_once('@')
        {
            let clean = dom
                .trim_end_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-');
            if !clean.is_empty() {
                domain_set.insert(clean.to_ascii_lowercase());
            }
        }

        if preview_items.len() < 24 {
            preview_items.push(WebItemPreview {
                title: truncate_str(&item.title, 72),
                author_or_host: item
                    .author
                    .clone()
                    .or_else(|| item.url.as_deref().and_then(extract_domain)),
                date: item.date.clone(),
                status: item.status,
                duration_ms: item.duration_ms,
                size_bytes: body_len,
                attachments: item.attachments.len(),
            });
        }
    }

    durations.sort_by(f64::total_cmp);
    let p50_ms = compute_percentile(&durations, 0.50);
    let p95_ms = compute_percentile(&durations, 0.95);
    let p99_ms = compute_percentile(&durations, 0.99);

    WebInfo {
        web_kind: doc.web_kind.clone(),
        title: doc.title.clone(),
        item_count: doc.items.len(),
        attachment_count,
        total_body_bytes,
        total_duration_ms: (total_duration_ms * 100.0).round() / 100.0,
        error_status_count,
        pii_findings,
        tracking_findings,
        auth_status: auth_status.map(str::to_owned),
        p50_ms,
        p95_ms,
        p99_ms,
        domains: domain_set.into_iter().take(16).collect(),
        preview_items,
    }
}

// ---------------------------------------------------------------------------
// Encoders across all 9 web/mail formats + JSON, CSV, Markdown, HTML, SVG, PNG
// ---------------------------------------------------------------------------

fn encode_web(doc: &WebDoc, target: Format) -> Result<Vec<u8>> {
    let info = build_web_info(doc);
    match target {
        Format::Eml => Ok(encode_eml(doc)),
        Format::Mbox => Ok(encode_mbox(doc)),
        Format::Har => Ok(encode_har(doc)),
        Format::Warc => Ok(encode_warc(doc)),
        Format::Rss => Ok(encode_rss(doc)),
        Format::Atom => Ok(encode_atom(doc)),
        Format::JsonFeed => Ok(encode_json_feed(doc)),
        Format::Opml => Ok(encode_opml(doc)),
        Format::Mhtml => Ok(encode_mhtml(doc)),
        Format::JsonData => Ok(encode_json_report(doc, &info).into_bytes()),
        Format::Csv => Ok(encode_csv_report(doc).into_bytes()),
        Format::Markdown => Ok(encode_markdown_report(doc, &info).into_bytes()),
        Format::Html => Ok(encode_html_report(doc, &info).into_bytes()),
        Format::Svg => Ok(render_web_svg(doc, &info).into_bytes()),
        Format::Png => {
            let svg = render_web_svg(doc, &info);
            let (png, _) = crate::engines::svg::process(svg.as_bytes(), Format::Png, &[], None)?;
            Ok(png)
        }
        other => Err(Error::codec(
            other.extension(),
            format!("unsupported web/mail export target: {other}"),
        )),
    }
}

fn encode_single_eml(item: &WebItem) -> String {
    let mut out = String::new();
    let from = item.author.as_deref().unwrap_or("noreply@example.com");
    let to = item.recipient.as_deref().unwrap_or("inbox@example.com");
    let date = item
        .date
        .as_deref()
        .unwrap_or("Sun, 27 Dec 2026 00:00:00 +0000");
    let msg_id = if item.id.starts_with('<') {
        item.id.clone()
    } else {
        format!("<{}@export2.local>", sanitize_slug(&item.id))
    };
    let _ = writeln!(out, "From: {from}");
    let _ = writeln!(out, "To: {to}");
    let _ = writeln!(out, "Subject: {}", item.title);
    let _ = writeln!(out, "Date: {date}");
    let _ = writeln!(out, "Message-ID: {msg_id}");
    if let Some(ref reply) = item.in_reply_to {
        let _ = writeln!(out, "In-Reply-To: {reply}");
    }
    for (k, v) in &item.headers {
        let kl = k.to_ascii_lowercase();
        if !matches!(
            kl.as_str(),
            "from"
                | "to"
                | "subject"
                | "date"
                | "message-id"
                | "in-reply-to"
                | "mime-version"
                | "content-type"
                | "content-transfer-encoding"
        ) {
            let _ = writeln!(out, "{k}: {v}");
        }
    }
    out.push_str("MIME-Version: 1.0\n");

    if item.attachments.is_empty() && item.body_html.is_none() {
        out.push_str("Content-Type: text/plain; charset=utf-8\n\n");
        out.push_str(&item.body_text);
        if !out.ends_with('\n') {
            out.push('\n');
        }
    } else {
        let boundary = "export2-mime-boundary-v17";
        let _ = writeln!(out, "Content-Type: multipart/mixed; boundary=\"{boundary}\"\n");
        let _ = writeln!(out, "--{boundary}");
        out.push_str("Content-Type: text/plain; charset=utf-8\n\n");
        out.push_str(&item.body_text);
        out.push('\n');
        if let Some(ref html) = item.body_html {
            let _ = writeln!(out, "--{boundary}");
            out.push_str("Content-Type: text/html; charset=utf-8\n\n");
            out.push_str(html);
            out.push('\n');
        }
        for att in &item.attachments {
            let _ = writeln!(out, "--{boundary}");
            let _ = writeln!(out, "Content-Type: {}; name=\"{}\"", att.mime_type, att.filename);
            let _ = writeln!(
                out,
                "Content-Disposition: attachment; filename=\"{}\"",
                att.filename
            );
            out.push_str("Content-Transfer-Encoding: base64\n\n");
            out.push_str(&base64::engine::general_purpose::STANDARD.encode(&att.data));
            out.push('\n');
        }
        let _ = writeln!(out, "--{boundary}--");
    }
    out
}

fn encode_eml(doc: &WebDoc) -> Vec<u8> {
    if let Some(first) = doc.items.first() {
        encode_single_eml(first).into_bytes()
    } else {
        b"From: noreply@example.com\nTo: inbox@example.com\nSubject: Empty\n\n".to_vec()
    }
}

fn encode_mbox(doc: &WebDoc) -> Vec<u8> {
    let mut out = String::new();
    let items: Vec<WebItem> = if doc.items.is_empty() {
        vec![WebItem {
            id: "empty-1".to_owned(),
            title: "(Empty)".to_owned(),
            ..WebItem::default()
        }]
    } else {
        doc.items.clone()
    };
    for item in &items {
        let sender = item
            .author
            .as_deref()
            .and_then(|a| a.split_whitespace().last())
            .map_or("mailer@example.com", |s| s.trim_matches(['<', '>']));
        let _ = writeln!(out, "From {sender} Sun Dec 27 00:00:00 2026");
        let eml = encode_single_eml(item);
        for line in eml.lines() {
            if line.starts_with("From ") {
                out.push('>');
            }
            out.push_str(line);
            out.push('\n');
        }
        out.push('\n');
    }
    out.into_bytes()
}

fn encode_har(doc: &WebDoc) -> Vec<u8> {
    let entries: Vec<serde_json::Value> = doc
        .items
        .iter()
        .map(|item| {
            let url = item
                .url
                .clone()
                .unwrap_or_else(|| format!("https://example.com/{}", sanitize_slug(&item.id)));
            let method = item.method.as_deref().unwrap_or("GET");
            let status = item.status.unwrap_or(200);
            let mime = item.mime_type.as_deref().unwrap_or("text/plain");
            let text = item.body_html.as_deref().unwrap_or(&item.body_text);
            let headers_json: Vec<serde_json::Value> = item
                .headers
                .iter()
                .map(|(k, v)| serde_json::json!({ "name": k, "value": v }))
                .collect();
            serde_json::json!({
                "startedDateTime": item.date.as_deref().unwrap_or("2026-12-27T00:00:00.000Z"),
                "time": item.duration_ms.unwrap_or(12.0),
                "request": {
                    "method": method,
                    "url": url,
                    "httpVersion": "HTTP/1.1",
                    "headers": headers_json,
                    "queryString": [],
                    "cookies": [],
                    "headersSize": -1,
                    "bodySize": 0
                },
                "response": {
                    "status": status,
                    "statusText": if status < 400 { "OK" } else { "Error" },
                    "httpVersion": "HTTP/1.1",
                    "headers": [],
                    "cookies": [],
                    "content": {
                        "size": text.len(),
                        "mimeType": mime,
                        "text": text
                    },
                    "redirectURL": "",
                    "headersSize": -1,
                    "bodySize": text.len()
                },
                "timings": {
                    "send": 1,
                    "wait": item.duration_ms.unwrap_or(10.0),
                    "receive": 1
                }
            })
        })
        .collect();

    let har = serde_json::json!({
        "log": {
            "version": "1.2",
            "creator": { "name": "Export2", "version": "0.2.0" },
            "pages": [{
                "startedDateTime": "2026-12-27T00:00:00.000Z",
                "id": "page_1",
                "title": doc.title.as_deref().unwrap_or("Export2 HAR Capture"),
                "pageTimings": { "onLoad": 100 }
            }],
            "entries": entries
        }
    });
    serde_json::to_vec_pretty(&har).unwrap_or_default()
}

fn encode_warc(doc: &WebDoc) -> Vec<u8> {
    let mut out = String::new();
    let info_body = "software: Export2/0.2.0\r\nformat: WARC File Format 1.1\r\n";
    let _ = write!(
        out,
        "WARC/1.1\r\nWARC-Type: warcinfo\r\nWARC-Date: 2026-12-27T00:00:00Z\r\nWARC-Record-ID: <urn:uuid:export2-warcinfo>\r\nContent-Type: application/warc-fields\r\nContent-Length: {}\r\n\r\n{}\r\n\r\n",
        info_body.len(),
        info_body
    );
    for (idx, item) in doc.items.iter().enumerate() {
        let uri = item
            .url
            .clone()
            .unwrap_or_else(|| format!("https://example.com/{}", sanitize_slug(&item.id)));
        let status = item.status.unwrap_or(200);
        let mime = item.mime_type.as_deref().unwrap_or("text/plain; charset=utf-8");
        let body = item.body_html.as_deref().unwrap_or(&item.body_text);
        let http_resp = format!(
            "HTTP/1.1 {status} OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let _ = write!(
            out,
            "WARC/1.1\r\nWARC-Type: response\r\nWARC-Target-URI: {uri}\r\nWARC-Date: {}\r\nWARC-Record-ID: <urn:uuid:export2-rec-{}>\r\nContent-Type: application/http; msgtype=response\r\nContent-Length: {}\r\n\r\n{}\r\n\r\n",
            item.date.as_deref().unwrap_or("2026-12-27T00:00:00Z"),
            idx + 1,
            http_resp.len(),
            http_resp
        );
    }
    out.into_bytes()
}

fn encode_rss(doc: &WebDoc) -> Vec<u8> {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rss version=\"2.0\">\n  <channel>\n");
    let _ = writeln!(
        out,
        "    <title>{}</title>",
        xml_escape(doc.title.as_deref().unwrap_or("Export2 Feed"))
    );
    let _ = writeln!(
        out,
        "    <link>{}</link>",
        xml_escape(doc.site_url.as_deref().unwrap_or("https://example.com/"))
    );
    let _ = writeln!(
        out,
        "    <description>{}</description>",
        xml_escape(doc.description.as_deref().unwrap_or("Converted by Export2"))
    );
    for item in &doc.items {
        out.push_str("    <item>\n");
        let _ = writeln!(out, "      <title>{}</title>", xml_escape(&item.title));
        if let Some(ref u) = item.url {
            let _ = writeln!(out, "      <link>{}</link>", xml_escape(u));
        }
        let _ = writeln!(out, "      <guid>{}</guid>", xml_escape(&item.id));
        if let Some(ref a) = item.author {
            let _ = writeln!(out, "      <author>{}</author>", xml_escape(a));
        }
        if let Some(ref d) = item.date {
            let _ = writeln!(out, "      <pubDate>{}</pubDate>", xml_escape(d));
        }
        for tag in &item.tags {
            let _ = writeln!(out, "      <category>{}</category>", xml_escape(tag));
        }
        let _ = writeln!(
            out,
            "      <description>{}</description>",
            xml_escape(&item.body_text)
        );
        out.push_str("    </item>\n");
    }
    out.push_str("  </channel>\n</rss>\n");
    out.into_bytes()
}

fn encode_atom(doc: &WebDoc) -> Vec<u8> {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<feed xmlns=\"http://www.w3.org/2005/Atom\">\n",
    );
    let _ = writeln!(
        out,
        "  <title>{}</title>",
        xml_escape(doc.title.as_deref().unwrap_or("Export2 Feed"))
    );
    let _ = writeln!(
        out,
        "  <id>{}</id>",
        xml_escape(doc.site_url.as_deref().unwrap_or("urn:export2:feed"))
    );
    out.push_str("  <updated>2026-12-27T00:00:00Z</updated>\n");
    if let Some(ref u) = doc.site_url {
        let _ = writeln!(out, "  <link href=\"{}\" rel=\"alternate\"/>", xml_escape(u));
    }
    for item in &doc.items {
        out.push_str("  <entry>\n");
        let _ = writeln!(out, "    <title>{}</title>", xml_escape(&item.title));
        let _ = writeln!(out, "    <id>{}</id>", xml_escape(&item.id));
        let _ = writeln!(
            out,
            "    <updated>{}</updated>",
            xml_escape(item.date.as_deref().unwrap_or("2026-12-27T00:00:00Z"))
        );
        if let Some(ref u) = item.url {
            let _ = writeln!(out, "    <link href=\"{}\" rel=\"alternate\"/>", xml_escape(u));
        }
        if let Some(ref a) = item.author {
            let _ = writeln!(out, "    <author><name>{}</name></author>", xml_escape(a));
        }
        for tag in &item.tags {
            let _ = writeln!(out, "    <category term=\"{}\"/>", xml_escape(tag));
        }
        let _ = writeln!(
            out,
            "    <summary>{}</summary>",
            xml_escape(&item.body_text)
        );
        out.push_str("  </entry>\n");
    }
    out.push_str("</feed>\n");
    out.into_bytes()
}

fn encode_json_feed(doc: &WebDoc) -> Vec<u8> {
    let items: Vec<serde_json::Value> = doc
        .items
        .iter()
        .map(|item| {
            let mut obj = serde_json::Map::new();
            obj.insert("id".to_owned(), serde_json::Value::String(item.id.clone()));
            obj.insert(
                "title".to_owned(),
                serde_json::Value::String(item.title.clone()),
            );
            if let Some(ref u) = item.url {
                obj.insert("url".to_owned(), serde_json::Value::String(u.clone()));
            }
            obj.insert(
                "content_text".to_owned(),
                serde_json::Value::String(item.body_text.clone()),
            );
            if let Some(ref html) = item.body_html {
                obj.insert(
                    "content_html".to_owned(),
                    serde_json::Value::String(html.clone()),
                );
            }
            if let Some(ref d) = item.date {
                obj.insert(
                    "date_published".to_owned(),
                    serde_json::Value::String(d.clone()),
                );
            }
            if let Some(ref a) = item.author {
                obj.insert(
                    "authors".to_owned(),
                    serde_json::json!([{ "name": a }]),
                );
            }
            if !item.tags.is_empty() {
                obj.insert(
                    "tags".to_owned(),
                    serde_json::Value::Array(
                        item.tags
                            .iter()
                            .map(|t| serde_json::Value::String(t.clone()))
                            .collect(),
                    ),
                );
            }
            serde_json::Value::Object(obj)
        })
        .collect();

    let feed = serde_json::json!({
        "version": "https://jsonfeed.org/version/1.1",
        "title": doc.title.as_deref().unwrap_or("Export2 JSON Feed"),
        "home_page_url": doc.site_url.as_deref().unwrap_or("https://example.com/"),
        "description": doc.description.as_deref().unwrap_or("Converted by Export2"),
        "items": items
    });
    serde_json::to_vec_pretty(&feed).unwrap_or_default()
}

fn encode_opml(doc: &WebDoc) -> Vec<u8> {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n  <head>\n",
    );
    let _ = writeln!(
        out,
        "    <title>{}</title>",
        xml_escape(doc.title.as_deref().unwrap_or("Export2 Subscriptions"))
    );
    out.push_str("  </head>\n  <body>\n");
    for item in &doc.items {
        let html_url = item
            .url
            .as_deref()
            .unwrap_or("https://example.com/");
        let xml_url = item.feed_url.as_deref().unwrap_or(html_url);
        let _ = writeln!(
            out,
            "    <outline text=\"{}\" title=\"{}\" type=\"rss\" xmlUrl=\"{}\" htmlUrl=\"{}\"/>",
            xml_escape(&item.title),
            xml_escape(&item.title),
            xml_escape(xml_url),
            xml_escape(html_url)
        );
    }
    out.push_str("  </body>\n</opml>\n");
    out.into_bytes()
}

fn encode_mhtml(doc: &WebDoc) -> Vec<u8> {
    let boundary = "export2-mhtml-boundary-v17";
    let title = doc.title.as_deref().unwrap_or("Export2 Web Snapshot");
    let loc = doc
        .site_url
        .as_deref()
        .or_else(|| doc.items.first().and_then(|i| i.url.as_deref()))
        .unwrap_or("https://example.com/");
    let info = build_web_info(doc);
    let html = doc
        .items
        .first()
        .and_then(|i| i.body_html.clone())
        .unwrap_or_else(|| encode_html_report(doc, &info));

    let mut out = String::new();
    let _ = writeln!(out, "From: <Saved by Export2>");
    let _ = writeln!(out, "Snapshot-Content-Location: {loc}");
    let _ = writeln!(out, "Subject: {title}");
    out.push_str("Date: Sun, 27 Dec 2026 00:00:00 +0000\n");
    out.push_str("MIME-Version: 1.0\n");
    let _ = writeln!(
        out,
        "Content-Type: multipart/related; type=\"text/html\"; boundary=\"{boundary}\"\n"
    );
    let _ = writeln!(out, "--{boundary}");
    out.push_str("Content-Type: text/html; charset=utf-8\n");
    let _ = writeln!(out, "Content-Location: {loc}\n");
    out.push_str(&html);
    out.push('\n');
    for item in &doc.items {
        for att in &item.attachments {
            let _ = writeln!(out, "--{boundary}");
            let _ = writeln!(out, "Content-Type: {}", att.mime_type);
            let _ = writeln!(out, "Content-Location: {}", att.filename);
            out.push_str("Content-Transfer-Encoding: base64\n\n");
            out.push_str(&base64::engine::general_purpose::STANDARD.encode(&att.data));
            out.push('\n');
        }
    }
    let _ = writeln!(out, "--{boundary}--");
    out.into_bytes()
}

fn encode_json_report(doc: &WebDoc, info: &WebInfo) -> String {
    let items: Vec<serde_json::Value> = doc
        .items
        .iter()
        .map(|i| {
            serde_json::json!({
                "id": i.id,
                "title": i.title,
                "url": i.url,
                "author": i.author,
                "recipient": i.recipient,
                "date": i.date,
                "method": i.method,
                "status": i.status,
                "mime_type": i.mime_type,
                "duration_ms": i.duration_ms,
                "tags": i.tags,
                "attachment_count": i.attachments.len(),
                "body_text": i.body_text,
            })
        })
        .collect();
    let val = serde_json::json!({
        "web_kind": info.web_kind,
        "title": info.title,
        "item_count": info.item_count,
        "attachment_count": info.attachment_count,
        "total_body_bytes": info.total_body_bytes,
        "total_duration_ms": info.total_duration_ms,
        "error_status_count": info.error_status_count,
        "pii_findings": info.pii_findings,
        "tracking_findings": info.tracking_findings,
        "domains": info.domains,
        "items": items,
    });
    serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".to_owned())
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

fn encode_csv_report(doc: &WebDoc) -> String {
    let mut out = String::from("id,title,author,url,date,status,duration_ms,attachments,bytes\n");
    for item in &doc.items {
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{},{},{}",
            csv_escape(&item.id),
            csv_escape(&item.title),
            csv_escape(item.author.as_deref().unwrap_or("")),
            csv_escape(item.url.as_deref().unwrap_or("")),
            csv_escape(item.date.as_deref().unwrap_or("")),
            item.status.map_or_else(String::new, |s| s.to_string()),
            item.duration_ms
                .map_or_else(String::new, |ms| format!("{ms:.2}")),
            item.attachments.len(),
            item.body_text.len()
        );
    }
    out
}

fn encode_markdown_report(doc: &WebDoc, info: &WebInfo) -> String {
    let mut md = String::new();
    let _ = writeln!(
        md,
        "# {}\n",
        info.title.as_deref().unwrap_or("Web / Mail Export")
    );
    let _ = writeln!(md, "- **Kind:** {}", info.web_kind);
    let _ = writeln!(md, "- **Items:** {}", info.item_count);
    let _ = writeln!(md, "- **Attachments:** {}", info.attachment_count);
    let _ = writeln!(md, "- **PII Findings:** {}", info.pii_findings);
    let _ = writeln!(md, "- **Tracking Findings:** {}\n", info.tracking_findings);
    for item in &doc.items {
        let _ = writeln!(md, "## {}\n", item.title);
        if let Some(ref a) = item.author {
            let _ = writeln!(md, "- **From / Author:** {a}");
        }
        if let Some(ref u) = item.url {
            let _ = writeln!(md, "- **URL:** {u}");
        }
        if let Some(ref d) = item.date {
            let _ = writeln!(md, "- **Date:** {d}");
        }
        if let Some(st) = item.status {
            let _ = writeln!(
                md,
                "- **HTTP Status:** {st} ({:.1} ms)",
                item.duration_ms.unwrap_or(0.0)
            );
        }
        if !item.body_text.is_empty() {
            let _ = writeln!(md, "\n{}\n", item.body_text);
        }
    }
    md
}

fn encode_html_report(doc: &WebDoc, info: &WebInfo) -> String {
    let svg = render_web_svg(doc, info);
    let mut rows = String::new();
    for item in doc.items.iter().take(120) {
        let _ = writeln!(
            rows,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            xml_escape(&item.title),
            xml_escape(item.author.as_deref().unwrap_or("-")),
            item.status
                .map_or_else(|| "-".to_owned(), |s| format!("{s}")),
            xml_escape(&truncate_str(&item.body_text, 120))
        );
    }
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{}</title>\
<style>body{{margin:0;padding:24px;background:#0b1120;color:#e2e8f0;font-family:ui-sans-serif,system-ui,sans-serif;}}\
.wrap{{max-width:980px;margin:0 auto;}}table{{width:100%;border-collapse:collapse;margin-top:20px;font-size:13px;}}\
th,td{{padding:8px 10px;border-bottom:1px solid #1e293b;text-align:left;}}th{{color:#94a3b8;}}</style></head>\
<body><div class=\"wrap\">{svg}<table><thead><tr><th>Title / Request</th><th>Author / Host</th><th>Status</th><th>Excerpt</th></tr></thead><tbody>{rows}</tbody></table></div></body></html>",
        xml_escape(info.title.as_deref().unwrap_or("Export2 Web Report"))
    )
}

// ---------------------------------------------------------------------------
// Visual Timeline / Waterfall SVG renderer
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_lines)]
pub(crate) fn render_web_svg(doc: &WebDoc, info: &WebInfo) -> String {
    let mut svg = String::with_capacity(8192);
    svg.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 560\" width=\"960\" height=\"560\">");
    svg.push_str("<rect width=\"960\" height=\"560\" rx=\"14\" fill=\"#0b1120\"/>");
    svg.push_str("<rect x=\"1\" y=\"1\" width=\"958\" height=\"558\" rx=\"13\" fill=\"none\" stroke=\"#1e293b\" stroke-width=\"1.5\"/>");

    let kind_badge = info.web_kind.to_uppercase();
    let title = info.title.as_deref().unwrap_or("Web / Mail Document");
    let _ = writeln!(
        svg,
        "<rect x=\"24\" y=\"20\" width=\"92\" height=\"26\" rx=\"6\" fill=\"#0ea5e9\" fill-opacity=\"0.18\" stroke=\"#38bdf8\" stroke-width=\"1\"/>\
<text x=\"70\" y=\"37\" text-anchor=\"middle\" font-family=\"ui-monospace,monospace\" font-size=\"11.5\" font-weight=\"700\" fill=\"#38bdf8\">{}</text>",
        xml_escape(&kind_badge)
    );
    let _ = writeln!(
        svg,
        "<text x=\"128\" y=\"39\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"18\" font-weight=\"700\" fill=\"#f8fafc\">{}</text>",
        xml_escape(&truncate_str(title, 40))
    );

    let mut sub = format!(
        "{} items | {} attachments | {:.1} ms total | {} domains",
        info.item_count,
        info.attachment_count,
        info.total_duration_ms,
        info.domains.len()
    );
    if let (Some(p50), Some(p95), Some(p99)) = (info.p50_ms, info.p95_ms, info.p99_ms) {
        let _ = write!(sub, " | P50 {p50:.0}ms P95 {p95:.0}ms P99 {p99:.0}ms");
    } else if let Some(auth) = &info.auth_status {
        let _ = write!(sub, " | AUTH {}", auth.to_ascii_uppercase());
    }
    let _ = writeln!(
        svg,
        "<text id=\"web-metrics-badge\" x=\"24\" y=\"64\" font-family=\"ui-monospace,monospace\" font-size=\"11.5\" fill=\"#94a3b8\">{}</text>",
        xml_escape(&sub)
    );

    // Privacy / hygiene status pill
    let (pill_accent, pill_text_color, pill_txt) = if info.pii_findings > 0 {
        ("#ef4444", "#fca5a5", format!("{} PII FOUND", info.pii_findings))
    } else if info.tracking_findings > 0 {
        ("#f59e0b", "#fcd34d", format!("{} TRACKERS", info.tracking_findings))
    } else {
        ("#10b981", "#6ee7b7", "PRIVACY-CLEAN".to_owned())
    };
    let _ = writeln!(
        svg,
        "<rect x=\"784\" y=\"20\" width=\"152\" height=\"26\" rx=\"6\" fill=\"{pill_accent}\" fill-opacity=\"0.16\" stroke=\"{pill_accent}\" stroke-width=\"1\"/>\
<text x=\"860\" y=\"37\" text-anchor=\"middle\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"700\" fill=\"{pill_text_color}\">{}</text>",
        xml_escape(&pill_txt)
    );

    // Main timeline / waterfall panel (`id="web-waterfall"`)
    svg.push_str("<g id=\"web-waterfall\">");
    svg.push_str("<rect x=\"24\" y=\"82\" width=\"912\" height=\"424\" rx=\"10\" fill=\"#0f172a\" stroke=\"#1e293b\" stroke-width=\"1\"/>");
    let panel_hdr = match info.web_kind.as_str() {
        "capture" => "HTTP WATERFALL & SNAPSHOTS",
        "mail" => "MESSAGE THREAD & ATTACHMENTS",
        "outline" => "OPML SUBSCRIPTION OUTLINE",
        _ => "SYNDICATION FEED STREAM",
    };
    let _ = writeln!(
        svg,
        "<text x=\"40\" y=\"104\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"11\" font-weight=\"600\" fill=\"#94a3b8\">{}</text>",
        xml_escape(panel_hdr)
    );

    let max_metric = doc
        .items
        .iter()
        .take(12)
        .map(|i| {
            i.duration_ms
                .filter(|d| *d > 0.0)
                .unwrap_or((i.body_text.len() as f64).max(16.0))
        })
        .fold(1.0f64, f64::max);

    for (idx, item) in doc.items.iter().take(12).enumerate() {
        let y = 122.0 + (idx as f64) * 31.0;
        let metric = item
            .duration_ms
            .filter(|d| *d > 0.0)
            .unwrap_or((item.body_text.len() as f64).max(16.0));
        let bar_w = ((metric / max_metric) * 320.0).clamp(8.0, 320.0);
        let col = if item.status.is_some_and(|s| s >= 500) {
            "#f87171"
        } else if item.status.is_some_and(|s| s >= 400) {
            "#fbbf24"
        } else if item.attachments.is_empty() {
            "#38bdf8"
        } else {
            "#a78bfa"
        };
        let label = truncate_str(&item.title, 42);
        let right_txt = if let Some(st) = item.status {
            format!("{st} | {:.1} ms", item.duration_ms.unwrap_or(0.0))
        } else if !item.attachments.is_empty() {
            format!("{} att | {} B", item.attachments.len(), item.body_text.len())
        } else {
            format!("{} B", item.body_text.len())
        };
        let _ = writeln!(
            svg,
            "<text x=\"40\" y=\"{:.1}\" font-family=\"ui-monospace,monospace\" font-size=\"11\" fill=\"#f1f5f9\">{}</text>\
<rect x=\"420\" y=\"{:.1}\" width=\"{bar_w:.1}\" height=\"14\" rx=\"4\" fill=\"{col}\" fill-opacity=\"0.78\"/>\
<text x=\"920\" y=\"{:.1}\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">{}</text>",
            y + 11.0,
            xml_escape(&label),
            y,
            y + 11.0,
            xml_escape(&right_txt)
        );
    }
    svg.push_str("</g>");

    // Footer bar (`id="web-privacy-bar"`)
    svg.push_str("<g id=\"web-privacy-bar\">");
    let _ = writeln!(
        svg,
        "<text x=\"24\" y=\"536\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#64748b\">DOMAINS: {}</text>",
        xml_escape(&truncate_str(&info.domains.join(", "), 68))
    );
    let _ = writeln!(
        svg,
        "<text x=\"936\" y=\"536\" text-anchor=\"end\" font-family=\"ui-monospace,monospace\" font-size=\"10.5\" fill=\"#94a3b8\">PII {} | TRACKERS {} | ERR {}</text>",
        info.pii_findings, info.tracking_findings, info.error_status_count
    );
    svg.push_str("</g></svg>\n");
    svg
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn html_to_plain_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut in_skip_tag = false;
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'<' {
            if lower[i..].starts_with("<script") || lower[i..].starts_with("<style") {
                in_skip_tag = true;
            } else if lower[i..].starts_with("</script") || lower[i..].starts_with("</style") {
                in_skip_tag = false;
            }
            in_tag = true;
            i += 1;
            continue;
        }
        if bytes[i] == b'>' {
            in_tag = false;
            if !out.ends_with(' ') && !out.ends_with('\n') {
                out.push(' ');
            }
            i += 1;
            continue;
        }
        if !in_tag && !in_skip_tag {
            let ch = html[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        } else {
            i += 1;
        }
    }

    let decoded = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_domain(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let host = rest
        .split(['/', '?', '#', ':'])
        .next()?
        .trim()
        .to_ascii_lowercase();
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

fn url_path_only(url: &str) -> String {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    if let Some((_, path)) = rest.split_once('/') {
        let clean = format!("/{path}");
        truncate_str(&clean, 48)
    } else {
        truncate_str(rest, 48)
    }
}

fn sanitize_slug(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars().take(48) {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "item".to_owned()
    } else {
        trimmed.to_owned()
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
