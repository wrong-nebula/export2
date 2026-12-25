//! Pure-Rust Documents, Office Decks & Publishing Engine (Wave 9).
//!
//! Handles inspection, cross-conversion, in-place image compression, metadata stripping,
//! page/slide slicing, watermarking, PDF merging, and asset explosion across:
//! - PDF (`.pdf`): pure-Rust PDF 1.x inspector, `/FlateDecode` text extractor, embedded JPEG `XObject`
//!   extractor, multi-page typographic PDF 1.4 writer with vector watermarks, and multi-PDF merge
//! - Microsoft Word (`.docx`) & `PowerPoint` (`.pptx`): OOXML ZIP + XML parser/writer + in-place media slimming
//! - EPUB 3.0 (`.epub`): OPF/XHTML e-book reader/writer (uncompressed `mimetype` first) + media slimming
//! - Markdown (`.md`) & Rich Text Format (`.rtf`): full block parser & writer

#![expect(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::cast_precision_loss,
    reason = "document XML/RTF/PDF parsers and typographic PDF writers use concise coordinate and state names"
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::Path;

use image::{Rgba as ImgRgba, RgbaImage};
use quick_xml::Reader;
use quick_xml::events::Event;

use crate::bundle::{BundleEntry, encode_zip_deflated, read_zip_entries};
use crate::color::Rgba;
use crate::engines::raster;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, DocumentInfo};
use crate::recipe::{Operation, ResizeMode};

const MAX_PDF_INFLATE_BYTES: usize = 16 * 1024 * 1024;
const MAX_DOC_SECTIONS: usize = 512;

/// Semantic block inside a document page, slide, or chapter.
#[derive(Debug, Clone)]
enum DocBlock {
    Heading { level: u8, text: String },
    Paragraph(String),
    Bullet(String),
    Quote(String),
    Code(String),
}

/// Logical page, slide, or chapter inside a [`DocumentModel`].
#[derive(Debug, Clone, Default)]
struct DocSection {
    title: Option<String>,
    blocks: Vec<DocBlock>,
}

/// Embedded raster asset extracted from a document container.
#[derive(Debug, Clone)]
struct DocImage {
    name: String,
    format: Format,
    bytes: Vec<u8>,
}

/// Watermark overlay configuration applied during rendering.
#[derive(Debug, Clone)]
struct WatermarkSpec {
    text: String,
    opacity: f32,
    angle_deg: f32,
    color: Rgba,
}

/// Format-independent document intermediate representation.
#[derive(Debug, Clone, Default)]
struct DocumentModel {
    title: Option<String>,
    author: Option<String>,
    pdf_version: Option<String>,
    sections: Vec<DocSection>,
    images: Vec<DocImage>,
}

impl DocumentModel {
    fn all_headings(&self) -> Vec<String> {
        let mut out = Vec::new();
        for sec in &self.sections {
            if let Some(t) = &sec.title
                && !t.trim().is_empty()
                && !out.contains(t)
            {
                out.push(t.trim().to_owned());
            }
            for b in &sec.blocks {
                if let DocBlock::Heading { text, .. } = b {
                    let clean = text.trim();
                    if !clean.is_empty() && !out.iter().any(|h| h == clean) {
                        out.push(clean.to_owned());
                    }
                }
                if out.len() >= 12 {
                    return out;
                }
            }
            if out.len() >= 12 {
                return out;
            }
        }
        out
    }

    fn plain_text(&self) -> String {
        let mut buf = String::new();
        for (idx, sec) in self.sections.iter().enumerate() {
            if idx > 0 {
                buf.push_str("\n\n");
            }
            if let Some(t) = &sec.title
                && !sec.blocks.iter().any(|b| matches!(b, DocBlock::Heading { text, .. } if text == t))
            {
                buf.push_str(t);
                buf.push('\n');
            }
            for b in &sec.blocks {
                match b {
                    DocBlock::Heading { text, .. }
                    | DocBlock::Paragraph(text)
                    | DocBlock::Quote(text)
                    | DocBlock::Code(text) => {
                        buf.push_str(text);
                        buf.push('\n');
                    }
                    DocBlock::Bullet(text) => {
                        buf.push_str("- ");
                        buf.push_str(text);
                        buf.push('\n');
                    }
                }
            }
        }
        buf.trim().to_owned()
    }

    fn word_count(&self) -> usize {
        self.plain_text().split_whitespace().count()
    }

    fn effective_title(&self) -> String {
        self.title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                self.sections
                    .first()
                    .and_then(|s| s.title.as_deref())
                    .filter(|s| !s.trim().is_empty())
            })
            .or_else(|| {
                self.sections.iter().find_map(|s| {
                    s.blocks.iter().find_map(|b| match b {
                        DocBlock::Heading { text, .. } if !text.trim().is_empty() => {
                            Some(text.as_str())
                        }
                        _ => None,
                    })
                })
            })
            .unwrap_or("Untitled Document")
            .trim()
            .to_owned()
    }

    fn to_document_info(&self) -> DocumentInfo {
        let plain = self.plain_text();
        let preview_text = if plain.is_empty() {
            None
        } else {
            let mut excerpt: String = plain.chars().take(280).collect();
            if plain.chars().count() > 280 {
                excerpt.push_str("...");
            }
            Some(excerpt)
        };
        DocumentInfo {
            title: self.title.clone().or_else(|| {
                let t = self.effective_title();
                (t != "Untitled Document").then_some(t)
            }),
            author: self.author.clone(),
            page_count: self.sections.len().max(1),
            word_count: plain.split_whitespace().count(),
            embedded_images: self.images.len(),
            pdf_version: self.pdf_version.clone(),
            headings: self.all_headings(),
            preview_text,
        }
    }
}

// ============================================================================
// 1. Public Engine Entry Points (inspect, process, explode, merge_pdfs)
// ============================================================================

/// Inspects a document, presentation, or e-book asset (`PDF`, `DOCX`, `PPTX`, `EPUB`, `Markdown`, `RTF`).
pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let model = parse_document(format, bytes)?;
    let doc_info = model.to_document_info();
    let mut info = AssetInspection::new(format, bytes.len());
    info.kind = MediaKind::Document;
    info.width = Some(612);
    info.height = Some(792);
    info.colors = vec![
        "#18181b".to_owned(),
        "#2563eb".to_owned(),
        "#f8fafc".to_owned(),
    ];
    info.document = Some(doc_info);
    Ok(info)
}

/// Processes a document through document operations and encodes into the requested target format.
pub(crate) fn process(
    source_format: Format,
    bytes: &[u8],
    target_format: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut log = Vec::new();

    let page_range = ops.iter().rev().find_map(|op| match op {
        Operation::DocPageRange { start, end } => Some((*start, *end)),
        _ => None,
    });
    let watermark = ops.iter().rev().find_map(|op| match op {
        Operation::DocWatermark {
            text,
            opacity,
            angle_deg,
            color,
        } if !text.trim().is_empty() => Some(WatermarkSpec {
            text: text.trim().to_owned(),
            opacity: if opacity.is_finite() {
                opacity.clamp(0.05, 1.0)
            } else {
                0.22
            },
            angle_deg: if angle_deg.is_finite() {
                angle_deg.clamp(-180.0, 180.0)
            } else {
                38.0
            },
            color: color.unwrap_or(Rgba::rgb(100, 116, 139)),
        }),
        _ => None,
    });
    let compress_spec = ops.iter().rev().find_map(|op| match op {
        Operation::DocCompressImages { max_width, quality } => Some((*max_width, *quality)),
        _ => None,
    });
    let strip_meta = ops.iter().any(|op| {
        matches!(
            op,
            Operation::DocStripMetadata | Operation::StripMetadata | Operation::StripGps
        )
    });
    let wants_optimize = ops.iter().any(|op| matches!(op, Operation::Optimize));

    // Fast path: in-place OOXML / EPUB container image compression & metadata stripping!
    if source_format == target_format
        && matches!(source_format, Format::Docx | Format::Pptx | Format::Epub)
        && page_range.is_none()
        && watermark.is_none()
        && (compress_spec.is_some() || strip_meta || wants_optimize)
    {
        let (max_w, q) = compress_spec.unwrap_or((1600, quality.unwrap_or(78)));
        let (repacked, stats) =
            optimize_zip_document_in_place(source_format, bytes, max_w, q, strip_meta)?;
        if compress_spec.is_some() || wants_optimize {
            log.push(format!(
                "doc-compress-images ({} images processed, saved {} bytes)",
                stats.images_processed, stats.bytes_saved
            ));
        }
        if strip_meta {
            log.push("doc-strip-metadata (removed author/creator metadata)".to_owned());
        }
        return Ok((repacked, log));
    }

    // Fast path: in-place PDF JPEG stream recompression when only compressing/stripping without page edits
    if source_format == Format::Pdf
        && target_format == Format::Pdf
        && page_range.is_none()
        && watermark.is_none()
        && (compress_spec.is_some() || strip_meta)
    {
        let mut working = bytes.to_vec();
        if let Some((max_w, q)) = compress_spec {
            let (compressed, count, saved) = compress_pdf_jpeg_streams(&working, max_w, q);
            working = compressed;
            log.push(format!(
                "doc-compress-images (PDF: {count} JPEG streams processed, saved {saved} bytes)"
            ));
        }
        if strip_meta {
            working = strip_pdf_info_bytes(&working);
            log.push("doc-strip-metadata (scrubbed PDF /Info fields)".to_owned());
        }
        return Ok((working, log));
    }

    let mut model = parse_document(source_format, bytes)?;

    if let Some((start, end)) = page_range {
        let total = model.sections.len().max(1);
        let lo = start.max(1).min(total);
        let hi = end.unwrap_or(total).clamp(lo, total);
        if !model.sections.is_empty() {
            model.sections = model.sections[lo - 1..hi].to_vec();
        }
        log.push(format!("doc-page-range ({lo}..={hi} of {total})"));
    }

    if let Some((max_w, q)) = compress_spec {
        let mut saved = 0usize;
        let count = model.images.len();
        for img in &mut model.images {
            if let Some(smaller) = recompress_embedded_image(&img.bytes, img.format, max_w, q)
                && smaller.len() < img.bytes.len()
            {
                saved += img.bytes.len() - smaller.len();
                img.bytes = smaller;
                img.format = Format::Jpeg;
            }
        }
        log.push(format!(
            "doc-compress-images ({count} images, saved {saved} bytes)"
        ));
    }

    if strip_meta {
        model.author = None;
        log.push("doc-strip-metadata (cleared author & editorial metadata)".to_owned());
    }

    if let Some(ref wm) = watermark {
        log.push(format!("doc-watermark `{}`", wm.text));
    }

    let out = match target_format {
        Format::Markdown => encode_markdown(&model, watermark.as_ref()).into_bytes(),
        Format::Html => encode_html(&model, watermark.as_ref()).into_bytes(),
        Format::Rtf => encode_rtf(&model, watermark.as_ref()).into_bytes(),
        Format::Docx => encode_docx(&model),
        Format::Pptx => encode_pptx(&model),
        Format::Epub => encode_epub(&model, watermark.as_ref()),
        Format::Pdf => encode_pdf(&model, watermark.as_ref(), strip_meta),
        Format::Ascii => model.plain_text().into_bytes(),
        Format::Svg => render_preview_svg(&model, source_format, watermark.as_ref()).into_bytes(),
        Format::Png | Format::Webp | Format::Jpeg => {
            let preview_img = render_preview_raster(&model, source_format, watermark.as_ref());
            raster::encode_rgba(&preview_img, target_format, quality)?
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

/// Merges two or more PDF documents into a single multi-page PDF 1.4 in pure Rust.
///
/// # Errors
///
/// Returns an error if `inputs` is empty or any input cannot be parsed as a PDF.
pub fn merge_pdfs(inputs: &[&[u8]]) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::InvalidRecipe {
            detail: "merge_pdfs requires at least one input PDF".to_owned(),
        });
    }
    let mut merged = DocumentModel {
        title: None,
        author: None,
        pdf_version: Some("1.4".to_owned()),
        sections: Vec::new(),
        images: Vec::new(),
    };
    for (idx, bytes) in inputs.iter().enumerate() {
        let doc = parse_pdf(bytes)?;
        if idx == 0 {
            merged.title = doc.title;
            merged.author = doc.author;
        }
        for sec in doc.sections {
            if merged.sections.len() < MAX_DOC_SECTIONS {
                merged.sections.push(sec);
            }
        }
        merged.images.extend(doc.images);
    }
    if merged.sections.is_empty() {
        merged.sections.push(DocSection::default());
    }
    Ok(encode_pdf(&merged, None, false))
}

/// Merges any mix of document assets (`PDF`, `DOCX`, `PPTX`, `EPUB`, `Markdown`, `RTF`) into a
/// single multi-page PDF 1.4 in pure Rust.
///
/// # Errors
///
/// Returns an error if `inputs` is empty or any input cannot be detected or parsed as a document.
pub fn merge_documents_to_pdf(inputs: &[(&[u8], Option<&Path>)]) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::InvalidRecipe {
            detail: "merge_documents_to_pdf requires at least one input document".to_owned(),
        });
    }
    let mut merged = DocumentModel {
        title: None,
        author: None,
        pdf_version: Some("1.4".to_owned()),
        sections: Vec::new(),
        images: Vec::new(),
    };
    for (idx, (bytes, hint)) in inputs.iter().enumerate() {
        let format = Format::detect(*hint, bytes)?;
        if !format.is_document() {
            return Err(Error::InvalidRecipe {
                detail: format!("cannot merge non-document format `{format}` into PDF"),
            });
        }
        let doc = parse_document(format, bytes)?;
        if idx == 0 {
            let eff = doc.effective_title();
            merged.title = doc.title.or_else(|| (eff != "Untitled Document").then_some(eff));
            merged.author = doc.author;
        }
        for sec in doc.sections {
            if merged.sections.len() < MAX_DOC_SECTIONS {
                merged.sections.push(sec);
            }
        }
        merged.images.extend(doc.images);
    }
    if merged.sections.is_empty() {
        merged.sections.push(DocSection::default());
    }
    Ok(encode_pdf(&merged, None, false))
}

/// Explodes a `PDF`, `DOCX`, `PPTX`, or `EPUB` into extracted markdown sections + embedded images.
pub(crate) fn explode_document(
    format: Format,
    bytes: &[u8],
    stem: &str,
) -> Result<Vec<BundleEntry>> {
    let model = parse_document(format, bytes)?;
    let mut entries = Vec::new();

    let full_md = encode_markdown(&model, None).into_bytes();
    entries.push(BundleEntry {
        path: format!("{stem}/content.md"),
        input_bytes: bytes.len(),
        bytes: full_md,
        format: "markdown".to_owned(),
    });

    if model.sections.len() > 1 {
        let label = match format {
            Format::Pptx => "slide",
            Format::Epub => "chapter",
            _ => "page",
        };
        for (idx, sec) in model.sections.iter().enumerate() {
            let single = DocumentModel {
                title: sec.title.clone(),
                author: None,
                pdf_version: None,
                sections: vec![sec.clone()],
                images: Vec::new(),
            };
            entries.push(BundleEntry {
                path: format!("{stem}/{label}s/{label}_{:02}.md", idx + 1),
                input_bytes: bytes.len(),
                bytes: encode_markdown(&single, None).into_bytes(),
                format: "markdown".to_owned(),
            });
        }
    }

    for (idx, img) in model.images.iter().enumerate() {
        let ext = img.format.extension();
        let base = img
            .name
            .rsplit('/')
            .next()
            .unwrap_or(&img.name)
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                    c
                } else {
                    '_'
                }
            })
            .collect::<String>();
        let filename = if base.is_empty() {
            format!("image_{:02}.{ext}", idx + 1)
        } else {
            base
        };
        entries.push(BundleEntry {
            path: format!("{stem}/images/{filename}"),
            input_bytes: img.bytes.len(),
            bytes: img.bytes.clone(),
            format: img.format.to_string(),
        });
    }

    Ok(entries)
}

// ============================================================================
// 2. Parsers (Markdown, RTF, DOCX, PPTX, EPUB, PDF)
// ============================================================================

fn parse_document(format: Format, bytes: &[u8]) -> Result<DocumentModel> {
    match format {
        Format::Markdown => Ok(parse_markdown(bytes)),
        Format::Rtf => parse_rtf(bytes),
        Format::Docx => parse_docx(bytes),
        Format::Pptx => parse_pptx(bytes),
        Format::Epub => parse_epub(bytes),
        Format::Pdf => parse_pdf(bytes),
        other => Err(Error::UnsupportedFormat {
            detail: format!("not a document format: {other}"),
        }),
    }
}

fn parse_markdown(bytes: &[u8]) -> DocumentModel {
    let text = String::from_utf8_lossy(bytes);
    let mut model = DocumentModel::default();
    let mut current = DocSection::default();
    let mut in_code = false;
    let mut code_buf = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim();

        if trimmed.starts_with("```") {
            if in_code {
                current.blocks.push(DocBlock::Code(code_buf.join("\n")));
                code_buf.clear();
                in_code = false;
            } else {
                in_code = true;
            }
            continue;
        }
        if in_code {
            code_buf.push(line.to_owned());
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        if (trimmed == "---" || trimmed == "***" || trimmed == "___")
            && !current.blocks.is_empty()
            && model.sections.len() + 1 < MAX_DOC_SECTIONS
        {
            model.sections.push(std::mem::take(&mut current));
            continue;
        }
        if let Some(level) = count_heading_hashes(trimmed) {
            let heading = trimmed[usize::from(level)..].trim().trim_end_matches('#').trim();
            if !heading.is_empty() {
                if level == 1 && model.title.is_none() {
                    model.title = Some(heading.to_owned());
                }
                if current.title.is_none() {
                    current.title = Some(heading.to_owned());
                }
                current.blocks.push(DocBlock::Heading {
                    level,
                    text: heading.to_owned(),
                });
            }
            continue;
        }
        if let Some(quote) = trimmed.strip_prefix("> ") {
            current
                .blocks
                .push(DocBlock::Quote(strip_inline_md(quote.trim())));
            continue;
        }
        if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
        {
            current
                .blocks
                .push(DocBlock::Bullet(strip_inline_md(item.trim())));
            continue;
        }
        current
            .blocks
            .push(DocBlock::Paragraph(strip_inline_md(trimmed)));
    }
    if in_code && !code_buf.is_empty() {
        current.blocks.push(DocBlock::Code(code_buf.join("\n")));
    }
    if !current.blocks.is_empty() || model.sections.is_empty() {
        model.sections.push(current);
    }
    model
}

fn count_heading_hashes(line: &str) -> Option<u8> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && line.as_bytes().get(hashes) == Some(&b' ') {
        Some(hashes as u8)
    } else {
        None
    }
}

fn strip_inline_md(s: &str) -> String {
    let mut out = s.replace("**", "").replace("__", "").replace('`', "");
    // Simplify `[label](url)` -> `label`
    while let Some(open) = out.find('[') {
        if let Some(mid) = out[open..].find("](").map(|p| open + p)
            && let Some(close) = out[mid + 2..].find(')').map(|p| mid + 2 + p)
        {
            let label = out[open + 1..mid].to_owned();
            out.replace_range(open..=close, &label);
            continue;
        }
        break;
    }
    out
}

fn parse_rtf(bytes: &[u8]) -> Result<DocumentModel> {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim_start();
    if !trimmed.starts_with("{\\rtf") {
        return Err(Error::codec("rtf", "missing {\\rtf header"));
    }

    let chars: Vec<char> = trimmed.chars().collect();
    let mut i = 0usize;
    let mut depth = 0usize;
    let mut skip_depth: Option<usize> = None;
    let mut in_info_field: Option<&'static str> = None;
    let mut info_depth = 0usize;
    let mut title_buf = String::new();
    let mut author_buf = String::new();
    let mut current_para = String::new();
    let mut model = DocumentModel::default();
    let mut section = DocSection::default();

    let flush_para = |para: &mut String, sec: &mut DocSection| {
        let clean = para.trim();
        if !clean.is_empty() {
            if sec.blocks.is_empty() && clean.len() <= 80 && !clean.contains('.') {
                if sec.title.is_none() {
                    sec.title = Some(clean.to_owned());
                }
                sec.blocks.push(DocBlock::Heading {
                    level: 1,
                    text: clean.to_owned(),
                });
            } else {
                sec.blocks.push(DocBlock::Paragraph(clean.to_owned()));
            }
        }
        para.clear();
    };

    while i < chars.len() {
        let ch = chars[i];
        match ch {
            '{' => {
                depth += 1;
                i += 1;
            }
            '}' => {
                if skip_depth == Some(depth) {
                    skip_depth = None;
                }
                if in_info_field.is_some() && depth <= info_depth {
                    in_info_field = None;
                }
                depth = depth.saturating_sub(1);
                i += 1;
            }
            '\\' => {
                i += 1;
                if i >= chars.len() {
                    break;
                }
                let next = chars[i];
                if matches!(next, '\\' | '{' | '}') {
                    if skip_depth.is_none() {
                        current_para.push(next);
                    }
                    i += 1;
                } else if next == '\'' && i + 2 < chars.len() {
                    let hex: String = chars[i + 1..i + 3].iter().collect();
                    if let Ok(byte) = u8::from_str_radix(&hex, 16)
                        && skip_depth.is_none()
                    {
                        current_para.push(char::from(byte));
                    }
                    i += 3;
                } else if next == '*' {
                    // Ignorable destination group `{\*\...}`
                    if skip_depth.is_none() {
                        skip_depth = Some(depth);
                    }
                    i += 1;
                } else if next.is_ascii_alphabetic() {
                    let start = i;
                    while i < chars.len() && chars[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let word: String = chars[start..i].iter().collect();
                    let neg = if i < chars.len() && chars[i] == '-' {
                        i += 1;
                        true
                    } else {
                        false
                    };
                    let num_start = i;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                    let param: Option<i32> = if i > num_start {
                        let s: String = chars[num_start..i].iter().collect();
                        s.parse::<i32>().ok().map(|v| if neg { -v } else { v })
                    } else {
                        None
                    };
                    if i < chars.len() && chars[i] == ' ' {
                        i += 1;
                    }
                    match word.as_str() {
                        "fonttbl" | "colortbl" | "stylesheet" | "pict" | "header" | "footer"
                        | "info" => {
                            if skip_depth.is_none() {
                                skip_depth = Some(depth);
                            }
                        }
                        "title" if skip_depth.is_some() => {
                            in_info_field = Some("title");
                            info_depth = depth;
                        }
                        "author" if skip_depth.is_some() => {
                            in_info_field = Some("author");
                            info_depth = depth;
                        }
                        "par" | "line" if skip_depth.is_none() => {
                            flush_para(&mut current_para, &mut section);
                        }
                        "page" if skip_depth.is_none() => {
                            flush_para(&mut current_para, &mut section);
                            if !section.blocks.is_empty()
                                && model.sections.len() + 1 < MAX_DOC_SECTIONS
                            {
                                model.sections.push(std::mem::take(&mut section));
                            }
                        }
                        "tab" if skip_depth.is_none() => current_para.push(' '),
                        "u" if skip_depth.is_none() => {
                            if let Some(code) = param {
                                let cp = if code < 0 {
                                    (code + 65_536) as u32
                                } else {
                                    code as u32
                                };
                                if let Some(c) = char::from_u32(cp) {
                                    current_para.push(c);
                                }
                                // Skip standard replacement char (e.g. `?`)
                                if i < chars.len() && chars[i] == '?' {
                                    i += 1;
                                }
                            }
                        }
                        _ => {}
                    }
                } else {
                    i += 1;
                }
            }
            '\r' | '\n' => {
                i += 1;
            }
            other => {
                if let Some(field) = in_info_field {
                    if field == "title" {
                        title_buf.push(other);
                    } else if field == "author" {
                        author_buf.push(other);
                    }
                } else if skip_depth.is_none() {
                    current_para.push(other);
                }
                i += 1;
            }
        }
    }

    flush_para(&mut current_para, &mut section);
    if !section.blocks.is_empty() || model.sections.is_empty() {
        model.sections.push(section);
    }
    if !title_buf.trim().is_empty() {
        model.title = Some(title_buf.trim().to_owned());
    }
    if !author_buf.trim().is_empty() {
        model.author = Some(author_buf.trim().to_owned());
    }
    Ok(model)
}

fn parse_ooxml_core_props(xml: &[u8]) -> (Option<String>, Option<String>) {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut field: Option<&'static str> = None;
    let mut title = None;
    let mut author = None;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let local = local_xml_name(e.name().as_ref());
                if local.eq_ignore_ascii_case("title") {
                    field = Some("title");
                } else if local.eq_ignore_ascii_case("creator") {
                    field = Some("author");
                }
            }
            Ok(Event::Text(t)) => {
                if let Some(f) = field
                    && let Ok(val) = t.unescape()
                {
                    let clean = val.trim();
                    if !clean.is_empty() {
                        if f == "title" {
                            title = Some(clean.to_owned());
                        } else if f == "author" {
                            author = Some(clean.to_owned());
                        }
                    }
                }
            }
            Ok(Event::End(_)) => field = None,
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    (title, author)
}

fn collect_zip_images(entries: &[(String, Vec<u8>)], prefixes: &[&str]) -> Vec<DocImage> {
    let mut images = Vec::new();
    for (name, data) in entries {
        let lower = name.to_ascii_lowercase();
        let in_dir = prefixes.is_empty() || prefixes.iter().any(|p| lower.starts_with(p));
        if !in_dir || data.len() < 12 {
            continue;
        }
        if let Some(fmt) = Format::sniff_bytes(data)
            && fmt.is_raster()
        {
            images.push(DocImage {
                name: name.clone(),
                format: fmt,
                bytes: data.clone(),
            });
        }
    }
    images
}

fn parse_docx(bytes: &[u8]) -> Result<DocumentModel> {
    let entries = read_zip_entries(bytes);
    let doc_xml = entries
        .iter()
        .find(|(n, _)| n == "word/document.xml")
        .map(|(_, d)| d.as_slice())
        .ok_or_else(|| Error::codec("docx", "missing word/document.xml in DOCX archive"))?;

    let mut model = DocumentModel::default();
    if let Some((_, core)) = entries.iter().find(|(n, _)| n == "docProps/core.xml") {
        let (title, author) = parse_ooxml_core_props(core);
        model.title = title;
        model.author = author;
    }

    let mut reader = Reader::from_reader(doc_xml);
    let mut buf = Vec::new();
    let mut section = DocSection::default();
    let mut in_para = false;
    let mut in_text = false;
    let mut para_buf = String::new();
    let mut heading_level: Option<u8> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let local = local_xml_name(e.name().as_ref());
                if local == "p" {
                    in_para = true;
                    para_buf.clear();
                    heading_level = None;
                } else if local == "t" && in_para {
                    in_text = true;
                } else if local == "pStyle" && in_para {
                    heading_level = detect_docx_heading_level(&e);
                }
            }
            Ok(Event::Empty(e)) => {
                let local = local_xml_name(e.name().as_ref());
                if local == "pStyle" && in_para {
                    heading_level = detect_docx_heading_level(&e);
                } else if local == "br" && in_para {
                    let is_page = e.attributes().flatten().any(|a| {
                        local_xml_name(a.key.as_ref()) == "type" && a.value.as_ref() == b"page"
                    });
                    if is_page && !section.blocks.is_empty() && model.sections.len() + 1 < MAX_DOC_SECTIONS {
                        model.sections.push(std::mem::take(&mut section));
                    }
                }
            }
            Ok(Event::Text(t)) => {
                if in_text
                    && let Ok(val) = t.unescape()
                {
                    para_buf.push_str(&val);
                }
            }
            Ok(Event::End(e)) => {
                let local = local_xml_name(e.name().as_ref());
                if local == "t" {
                    in_text = false;
                } else if local == "p" {
                    in_para = false;
                    let clean = para_buf.trim();
                    if !clean.is_empty() {
                        if let Some(lvl) = heading_level {
                            if section.title.is_none() {
                                section.title = Some(clean.to_owned());
                            }
                            if lvl == 1 && model.title.is_none() {
                                model.title = Some(clean.to_owned());
                            }
                            section.blocks.push(DocBlock::Heading {
                                level: lvl,
                                text: clean.to_owned(),
                            });
                        } else {
                            section.blocks.push(DocBlock::Paragraph(clean.to_owned()));
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(Error::codec("docx", format!("XML parse error: {err}"))),
            _ => {}
        }
        buf.clear();
    }

    if !section.blocks.is_empty() || model.sections.is_empty() {
        model.sections.push(section);
    }
    model.images = collect_zip_images(&entries, &["word/media/"]);
    Ok(model)
}

fn detect_docx_heading_level(e: &quick_xml::events::BytesStart<'_>) -> Option<u8> {
    for attr in e.attributes().flatten() {
        if local_xml_name(attr.key.as_ref()) == "val" {
            let v = String::from_utf8_lossy(&attr.value).to_ascii_lowercase();
            if v == "title" {
                return Some(1);
            }
            if let Some(rest) = v.strip_prefix("heading")
                && let Ok(lvl) = rest.trim().parse::<u8>()
            {
                return Some(lvl.clamp(1, 6));
            }
        }
    }
    None
}

fn parse_pptx(bytes: &[u8]) -> Result<DocumentModel> {
    let entries = read_zip_entries(bytes);
    if !entries.iter().any(|(n, _)| n == "ppt/presentation.xml") {
        return Err(Error::codec(
            "pptx",
            "missing ppt/presentation.xml in PPTX archive",
        ));
    }

    let mut model = DocumentModel::default();
    if let Some((_, core)) = entries.iter().find(|(n, _)| n == "docProps/core.xml") {
        let (title, author) = parse_ooxml_core_props(core);
        model.title = title;
        model.author = author;
    }

    let mut slides: Vec<(usize, &[u8])> = entries
        .iter()
        .filter_map(|(name, data)| {
            let rest = name.strip_prefix("ppt/slides/slide")?.strip_suffix(".xml")?;
            let num = rest.parse::<usize>().ok()?;
            Some((num, data.as_slice()))
        })
        .collect();
    slides.sort_by_key(|(num, _)| *num);

    for (slide_num, xml) in slides.into_iter().take(MAX_DOC_SECTIONS) {
        let mut reader = Reader::from_reader(xml);
        let mut buf = Vec::new();
        let mut section = DocSection::default();
        let mut in_p = false;
        let mut in_t = false;
        let mut p_buf = String::new();

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => {
                    let local = local_xml_name(e.name().as_ref());
                    if local == "p" {
                        in_p = true;
                        p_buf.clear();
                    } else if local == "t" && in_p {
                        in_t = true;
                    }
                }
                Ok(Event::Text(t)) => {
                    if in_t
                        && let Ok(val) = t.unescape()
                    {
                        p_buf.push_str(&val);
                    }
                }
                Ok(Event::End(e)) => {
                    let local = local_xml_name(e.name().as_ref());
                    if local == "t" {
                        in_t = false;
                    } else if local == "p" {
                        in_p = false;
                        let clean = p_buf.trim();
                        if !clean.is_empty() {
                            if section.title.is_none() {
                                section.title = Some(clean.to_owned());
                                if slide_num == 1 && model.title.is_none() {
                                    model.title = Some(clean.to_owned());
                                }
                                section.blocks.push(DocBlock::Heading {
                                    level: 2,
                                    text: clean.to_owned(),
                                });
                            } else {
                                section.blocks.push(DocBlock::Bullet(clean.to_owned()));
                            }
                        }
                    }
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
            buf.clear();
        }
        if section.title.is_none() {
            section.title = Some(format!("Slide {slide_num}"));
        }
        model.sections.push(section);
    }

    if model.sections.is_empty() {
        model.sections.push(DocSection {
            title: Some("Slide 1".to_owned()),
            blocks: Vec::new(),
        });
    }
    model.images = collect_zip_images(&entries, &["ppt/media/"]);
    Ok(model)
}

fn parse_epub(bytes: &[u8]) -> Result<DocumentModel> {
    let entries = read_zip_entries(bytes);
    if entries.is_empty() {
        return Err(Error::codec("epub", "invalid or empty EPUB ZIP archive"));
    }

    let mut model = DocumentModel::default();
    let mut opf_path = entries
        .iter()
        .find(|(n, _)| {
            std::path::Path::new(n)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("opf"))
        })
        .map(|(n, _)| n.clone());

    if let Some((_, container)) = entries.iter().find(|(n, _)| n == "META-INF/container.xml") {
        let mut reader = Reader::from_reader(container.as_slice());
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Empty(e) | Event::Start(e))
                    if local_xml_name(e.name().as_ref()) == "rootfile" =>
                {
                    for attr in e.attributes().flatten() {
                        if local_xml_name(attr.key.as_ref()) == "full-path" {
                            opf_path = Some(String::from_utf8_lossy(&attr.value).into_owned());
                        }
                    }
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
            buf.clear();
        }
    }

    let mut spine_files: Vec<String> = Vec::new();
    if let Some(ref opf) = opf_path
        && let Some((_, opf_bytes)) = entries.iter().find(|(n, _)| n == opf)
    {
        let opf_dir = opf
            .rsplit_once('/')
            .map_or("", |(dir, _)| dir);
        let mut reader = Reader::from_reader(opf_bytes.as_slice());
        let mut buf = Vec::new();
        let mut manifest: BTreeMap<String, String> = BTreeMap::new();
        let mut field: Option<&'static str> = None;

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => {
                    let local = local_xml_name(e.name().as_ref());
                    if local == "title" {
                        field = Some("title");
                    } else if local == "creator" {
                        field = Some("author");
                    }
                }
                Ok(Event::Text(t)) => {
                    if let Some(f) = field
                        && let Ok(val) = t.unescape()
                    {
                        let clean = val.trim();
                        if !clean.is_empty() {
                            if f == "title" && model.title.is_none() {
                                model.title = Some(clean.to_owned());
                            } else if f == "author" && model.author.is_none() {
                                model.author = Some(clean.to_owned());
                            }
                        }
                    }
                }
                Ok(Event::End(_)) => field = None,
                Ok(Event::Empty(e)) => {
                    let local = local_xml_name(e.name().as_ref());
                    if local == "item" {
                        let (mut id, mut href) = (None, None);
                        for attr in e.attributes().flatten() {
                            let k = local_xml_name(attr.key.as_ref());
                            let v = String::from_utf8_lossy(&attr.value).into_owned();
                            if k == "id" {
                                id = Some(v);
                            } else if k == "href" {
                                href = Some(v);
                            }
                        }
                        if let (Some(i), Some(h)) = (id, href) {
                            let full = if opf_dir.is_empty() {
                                h
                            } else {
                                format!("{opf_dir}/{h}")
                            };
                            manifest.insert(i, full);
                        }
                    } else if local == "itemref" {
                        for attr in e.attributes().flatten() {
                            if local_xml_name(attr.key.as_ref()) == "idref" {
                                let idref = String::from_utf8_lossy(&attr.value);
                                if let Some(path) = manifest.get(idref.as_ref()) {
                                    spine_files.push(path.clone());
                                }
                            }
                        }
                    }
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
            buf.clear();
        }
    }

    if spine_files.is_empty() {
        spine_files = entries
            .iter()
            .filter(|(n, _)| {
                let l = n.to_ascii_lowercase();
                let is_html = std::path::Path::new(&l).extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("xhtml")
                        || ext.eq_ignore_ascii_case("html")
                        || ext.eq_ignore_ascii_case("htm")
                });
                is_html && !l.ends_with("nav.xhtml")
            })
            .map(|(n, _)| n.clone())
            .collect();
    }

    for path in spine_files.into_iter().take(MAX_DOC_SECTIONS) {
        if let Some((_, xhtml)) = entries.iter().find(|(n, _)| n == &path) {
            let sec = parse_xhtml_section(xhtml);
            if !sec.blocks.is_empty() || sec.title.is_some() {
                model.sections.push(sec);
            }
        }
    }
    if model.sections.is_empty() {
        model.sections.push(DocSection::default());
    }
    model.images = collect_zip_images(&entries, &[]);
    Ok(model)
}

fn parse_xhtml_section(xhtml: &[u8]) -> DocSection {
    let mut reader = Reader::from_reader(xhtml);
    let mut buf = Vec::new();
    let mut sec = DocSection::default();
    let mut current_tag: Option<String> = None;
    let mut text_buf = String::new();
    let mut skip_tag = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let local = local_xml_name(e.name().as_ref()).to_ascii_lowercase();
                if matches!(local.as_str(), "style" | "script" | "head") {
                    skip_tag = true;
                } else if matches!(
                    local.as_str(),
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "li" | "blockquote" | "pre"
                ) {
                    current_tag = Some(local);
                    text_buf.clear();
                }
            }
            Ok(Event::Text(t)) => {
                if !skip_tag
                    && current_tag.is_some()
                    && let Ok(val) = t.unescape()
                {
                    text_buf.push_str(&val);
                }
            }
            Ok(Event::End(e)) => {
                let local = local_xml_name(e.name().as_ref()).to_ascii_lowercase();
                if matches!(local.as_str(), "style" | "script" | "head") {
                    skip_tag = false;
                } else if current_tag.as_deref() == Some(local.as_str()) {
                    let clean = text_buf.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !clean.is_empty() {
                        match local.as_str() {
                            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                                let lvl = local.as_bytes()[1].saturating_sub(b'0').clamp(1, 6);
                                if sec.title.is_none() {
                                    sec.title = Some(clean.clone());
                                }
                                sec.blocks.push(DocBlock::Heading {
                                    level: lvl,
                                    text: clean,
                                });
                            }
                            "li" => sec.blocks.push(DocBlock::Bullet(clean)),
                            "blockquote" => sec.blocks.push(DocBlock::Quote(clean)),
                            "pre" => sec.blocks.push(DocBlock::Code(text_buf.trim().to_owned())),
                            _ => sec.blocks.push(DocBlock::Paragraph(clean)),
                        }
                    }
                    current_tag = None;
                    text_buf.clear();
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    sec
}

fn parse_pdf(bytes: &[u8]) -> Result<DocumentModel> {
    if !bytes.starts_with(b"%PDF-") {
        return Err(Error::codec("pdf", "missing %PDF- header"));
    }
    let version = bytes
        .get(5..8)
        .and_then(|s| std::str::from_utf8(s).ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let title = extract_pdf_info_field_bytes(bytes, b"/Title");
    let author = extract_pdf_info_field_bytes(bytes, b"/Author");

    // Count `/Type /Page` dictionaries (excluding `/Type /Pages`) directly on raw bytes
    let mut page_count = 0usize;
    let mut search = 0usize;
    while let Some(rel) = find_bytes(&bytes[search..], b"/Type") {
        let mut p = search + rel + 5;
        while p < bytes.len() && bytes[p].is_ascii_whitespace() {
            p += 1;
        }
        if bytes.get(p..p + 5) == Some(b"/Page") {
            let next_b = bytes.get(p + 5).copied().unwrap_or(b' ');
            if !next_b.is_ascii_alphanumeric() {
                page_count += 1;
            }
        }
        search = p.max(search + rel + 5);
    }

    // Scan streams for: (a) embedded JPEG XObjects (/DCTDecode), (b) text content streams (BT..ET)
    let mut images = Vec::new();
    let mut page_texts: Vec<Vec<String>> = Vec::new();
    let mut pos = 0usize;
    let mut stream_idx = 0usize;

    while pos < bytes.len() && stream_idx < 1024 {
        let Some(rel) = find_bytes(&bytes[pos..], b"stream") else {
            break;
        };
        stream_idx += 1;
        let kw_pos = pos + rel;
        let dict_start = kw_pos.saturating_sub(512);
        let dict_slice = String::from_utf8_lossy(&bytes[dict_start..kw_pos]);

        let mut data_start = kw_pos + 6;
        if bytes.get(data_start) == Some(&b'\r') {
            data_start += 1;
        }
        if bytes.get(data_start) == Some(&b'\n') {
            data_start += 1;
        } else {
            pos = kw_pos + 6;
            continue;
        }

        let Some(end_rel) = find_bytes(&bytes[data_start..], b"endstream") else {
            break;
        };
        let mut data_end = data_start + end_rel;
        while data_end > data_start && matches!(bytes[data_end - 1], b'\n' | b'\r') {
            data_end -= 1;
        }
        let stream_bytes = &bytes[data_start..data_end];

        if dict_slice.contains("/DCTDecode") && stream_bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            images.push(DocImage {
                name: format!("pdf_image_{:02}.jpg", images.len() + 1),
                format: Format::Jpeg,
                bytes: stream_bytes.to_vec(),
            });
        } else if !dict_slice.contains("/Subtype /Image") && !dict_slice.contains("/Subtype/Image")
        {
            let decoded_buf: Option<Vec<u8>> = if dict_slice.contains("/FlateDecode") {
                inflate_zlib_bounded(stream_bytes, MAX_PDF_INFLATE_BYTES)
            } else {
                Some(stream_bytes.to_vec())
            };
            if let Some(content) = decoded_buf {
                let extracted = extract_pdf_text_ops(&content);
                if !extracted.is_empty() {
                    page_texts.push(extracted);
                }
            }
        }

        pos = data_start + end_rel + 9;
    }

    let mut sections = Vec::new();
    for (idx, lines) in page_texts.into_iter().take(MAX_DOC_SECTIONS).enumerate() {
        let mut sec = DocSection::default();
        for (line_idx, line) in lines.into_iter().enumerate() {
            if line_idx == 0 && line.len() <= 80 {
                sec.title = Some(line.clone());
                sec.blocks.push(DocBlock::Heading {
                    level: if idx == 0 { 1 } else { 2 },
                    text: line,
                });
            } else {
                sec.blocks.push(DocBlock::Paragraph(line));
            }
        }
        sections.push(sec);
    }

    let target_pages = page_count.max(sections.len()).clamp(1, MAX_DOC_SECTIONS);
    while sections.len() < target_pages {
        let pno = sections.len() + 1;
        sections.push(DocSection {
            title: Some(format!("Page {pno}")),
            blocks: Vec::new(),
        });
    }

    Ok(DocumentModel {
        title,
        author,
        pdf_version: version,
        sections,
        images,
    })
}

fn inflate_zlib_bounded(raw: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut dec = flate2::read::ZlibDecoder::new(raw);
    let mut out = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match dec.read(&mut chunk) {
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

fn extract_pdf_info_field_bytes(bytes: &[u8], key: &[u8]) -> Option<String> {
    let idx = find_bytes(bytes, key)?;
    let mut p = idx + key.len();
    while p < bytes.len() && bytes[p].is_ascii_whitespace() {
        p += 1;
    }
    if bytes.get(p) != Some(&b'(') {
        return None;
    }
    p += 1;
    let mut out = String::new();
    let mut esc = false;
    let mut depth = 1usize;
    while p < bytes.len() && out.len() < 512 {
        let ch = char::from(bytes[p]);
        p += 1;
        if esc {
            match ch {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => out.push(other),
            }
            esc = false;
            continue;
        }
        match ch {
            '\\' => esc = true,
            '(' => {
                depth += 1;
                out.push('(');
            }
            ')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                out.push(')');
            }
            c if (' '..='~').contains(&c) => out.push(c),
            _ => {}
        }
    }
    let clean = out.trim();
    (!clean.is_empty()).then(|| clean.to_owned())
}

fn extract_pdf_text_ops(stream: &[u8]) -> Vec<String> {
    let text = stream.iter().map(|&b| char::from(b)).collect::<String>();
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut i = 0usize;
    let chars: Vec<char> = text.chars().collect();

    while i < chars.len() {
        if chars[i] == '(' {
            i += 1;
            let mut literal = String::new();
            let mut esc = false;
            let mut depth = 1usize;
            while i < chars.len() && depth > 0 {
                let c = chars[i];
                i += 1;
                if esc {
                    match c {
                        'n' | 't' => literal.push(' '),
                        other => literal.push(other),
                    }
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == '(' {
                    depth += 1;
                    literal.push('(');
                } else if c == ')' {
                    depth -= 1;
                    if depth > 0 {
                        literal.push(')');
                    }
                } else if c >= ' ' && c != '\u{7f}' {
                    literal.push(c);
                }
            }
            // Look ahead past optional whitespace/array for `Tj` or `TJ`
            let mut j = i;
            while j < chars.len() && (chars[j].is_ascii_whitespace() || chars[j] == ']') {
                j += 1;
            }
            let is_text_op = (j + 1 < chars.len()
                && chars[j] == 'T'
                && (chars[j + 1] == 'j' || chars[j + 1] == 'J'))
                || (j < chars.len() && (chars[j] == '\'' || chars[j] == '"'));
            if is_text_op && !literal.trim().is_empty() {
                if !current.is_empty() {
                    current.push(' ');
                }
                current.push_str(literal.trim());
            }
        } else if i + 2 <= chars.len()
            && ((chars[i] == 'T' && (chars[i + 1] == 'd' || chars[i + 1] == 'D' || chars[i + 1] == '*'))
                || (chars[i] == 'E' && chars[i + 1] == 'T'))
        {
            let clean = current.trim();
            if !clean.is_empty() {
                lines.push(clean.to_owned());
            }
            current.clear();
            i += 2;
        } else {
            i += 1;
        }
    }
    let clean = current.trim();
    if !clean.is_empty() {
        lines.push(clean.to_owned());
    }
    lines
}

// ============================================================================
// 3. In-Place Image Compression & Metadata Stripping (OOXML / EPUB / PDF)
// ============================================================================

struct ZipOptStats {
    images_processed: usize,
    bytes_saved: usize,
}

fn recompress_embedded_image(
    bytes: &[u8],
    format: Format,
    max_width: u32,
    quality: u8,
) -> Option<Vec<u8>> {
    let mut img = raster::decode_rgba(bytes, format).ok()?;
    let safe_max = max_width.clamp(64, 4096);
    if img.width() > safe_max {
        let new_h = ((u64::from(img.height()) * u64::from(safe_max)) / u64::from(img.width().max(1)))
            .max(1) as u32;
        img = raster::resize_image(&img, safe_max, new_h, ResizeMode::Fit);
    }
    let q = quality.clamp(30, 96);
    raster::encode_rgba(&img, Format::Jpeg, Some(q)).ok()
}

fn optimize_zip_document_in_place(
    format: Format,
    bytes: &[u8],
    max_width: u32,
    quality: u8,
    strip_meta: bool,
) -> Result<(Vec<u8>, ZipOptStats)> {
    let mut entries = read_zip_entries(bytes);
    if entries.is_empty() {
        return Err(Error::codec(
            format.extension(),
            "cannot read ZIP entries from document container",
        ));
    }

    let mut stats = ZipOptStats {
        images_processed: 0,
        bytes_saved: 0,
    };

    for (name, data) in &mut entries {
        let lower = name.to_ascii_lowercase();
        if strip_meta && lower == "docprops/core.xml" {
            // Preserve <dc:title> while stripping personal/author/editorial metadata cleanly.
            let txt = String::from_utf8_lossy(data);
            let mut scrubbed = strip_xml_element(&txt, "dc:creator");
            for tag in [
                "cp:lastModifiedBy",
                "dc:subject",
                "dc:description",
                "cp:keywords",
                "dcterms:created",
                "dcterms:modified",
            ] {
                scrubbed = strip_xml_element(&scrubbed, tag);
            }
            *data = scrubbed.into_bytes();
            continue;
        }
        if strip_meta && lower == "docprops/app.xml" {
            let txt = String::from_utf8_lossy(data);
            let scrubbed = strip_xml_element(&strip_xml_element(&txt, "Company"), "Manager");
            *data = scrubbed.into_bytes();
            continue;
        }
        if strip_meta
            && std::path::Path::new(&lower)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("opf"))
        {
            let txt = String::from_utf8_lossy(data);
            let scrubbed = strip_xml_element(&txt, "dc:creator");
            *data = scrubbed.into_bytes();
            continue;
        }
        let is_media = lower.starts_with("word/media/")
            || lower.starts_with("ppt/media/")
            || std::path::Path::new(&lower).extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("jpg")
                    || ext.eq_ignore_ascii_case("jpeg")
                    || ext.eq_ignore_ascii_case("png")
            });
        if is_media
            && let Some(img_fmt) = Format::sniff_bytes(data)
            && matches!(img_fmt, Format::Jpeg | Format::Png | Format::Webp | Format::Bmp)
        {
            stats.images_processed += 1;
            // Preserve PNG format if filename ends with .png so OOXML/EPUB content-types stay valid;
            // recompress JPEGs in place with JPEG encoder.
            if img_fmt == Format::Jpeg {
                if let Some(smaller) = recompress_embedded_image(data, img_fmt, max_width, quality)
                    && smaller.len() < data.len()
                {
                    stats.bytes_saved += data.len() - smaller.len();
                    *data = smaller;
                }
            } else if let Ok(mut rgba) = raster::decode_rgba(data, img_fmt) {
                let safe_max = max_width.clamp(64, 4096);
                if rgba.width() > safe_max {
                    let nh = ((u64::from(rgba.height()) * u64::from(safe_max))
                        / u64::from(rgba.width().max(1)))
                    .max(1) as u32;
                    rgba = raster::resize_image(&rgba, safe_max, nh, ResizeMode::Fit);
                    if let Ok(re_enc) = raster::encode_rgba(&rgba, img_fmt, Some(quality))
                        && re_enc.len() < data.len()
                    {
                        stats.bytes_saved += data.len() - re_enc.len();
                        *data = re_enc;
                    }
                }
            }
        }
    }

    // Ensure EPUB keeps `mimetype` as entry 0 uncompressed!
    if format == Format::Epub
        && let Some(pos) = entries.iter().position(|(n, _)| n == "mimetype")
        && pos > 0
    {
        let mt = entries.remove(pos);
        entries.insert(0, mt);
    }

    let refs: Vec<(String, &[u8])> = entries
        .iter()
        .map(|(n, d)| (n.clone(), d.as_slice()))
        .collect();
    let out = encode_zip_deflated(&refs, format == Format::Epub);
    Ok((out, stats))
}

fn compress_pdf_jpeg_streams(pdf: &[u8], max_width: u32, quality: u8) -> (Vec<u8>, usize, usize) {
    // Recompress embedded JPEG `/DCTDecode` streams; when the PDF uses a standard `xref` table,
    // shrink streams in place, update `/Length`, and rebuild `xref` byte offsets so file size
    // genuinely decreases on disk! Fall back to space-padding only for compressed xref streams.
    let can_rebuild_xref = find_bytes(pdf, b"\nxref\n").is_some()
        || find_bytes(pdf, b"\r\nxref\r\n").is_some();

    let mut out = Vec::with_capacity(pdf.len());
    let mut cursor = 0usize;
    let mut count = 0usize;
    let mut saved = 0usize;

    while cursor < pdf.len() {
        let Some(rel) = find_bytes(&pdf[cursor..], b"stream") else {
            out.extend_from_slice(&pdf[cursor..]);
            break;
        };
        let kw_pos = cursor + rel;
        let mut data_start = kw_pos + 6;
        if pdf.get(data_start) == Some(&b'\r') {
            data_start += 1;
        }
        if pdf.get(data_start) == Some(&b'\n') {
            data_start += 1;
        } else {
            out.extend_from_slice(&pdf[cursor..kw_pos + 6]);
            cursor = kw_pos + 6;
            continue;
        }
        let Some(end_rel) = find_bytes(&pdf[data_start..], b"endstream") else {
            out.extend_from_slice(&pdf[cursor..]);
            break;
        };
        let mut data_end = data_start + end_rel;
        while data_end > data_start && matches!(pdf[data_end - 1], b'\n' | b'\r') {
            data_end -= 1;
        }
        let stream_bytes = &pdf[data_start..data_end];
        if stream_bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            count += 1;
            if let Some(smaller) =
                recompress_embedded_image(stream_bytes, Format::Jpeg, max_width, quality)
                && smaller.len() < stream_bytes.len()
            {
                saved += stream_bytes.len() - smaller.len();
                let header_slice = &pdf[cursor..data_start];
                if can_rebuild_xref {
                    let updated_header = update_pdf_length_in_dict(header_slice, smaller.len());
                    out.extend_from_slice(&updated_header);
                    out.extend_from_slice(&smaller);
                } else {
                    out.extend_from_slice(header_slice);
                    out.extend_from_slice(&smaller);
                    let pad = stream_bytes.len() - smaller.len();
                    out.resize(out.len() + pad, b' ');
                }
                out.extend_from_slice(&pdf[data_end..data_start + end_rel + 9]);
                cursor = data_start + end_rel + 9;
                continue;
            }
        }
        out.extend_from_slice(&pdf[cursor..data_start + end_rel + 9]);
        cursor = data_start + end_rel + 9;
    }

    if can_rebuild_xref && saved > 0
        && let Some(rebuilt) = rebuild_standard_pdf_xref(&out)
    {
        return (rebuilt, count, saved);
    }
    (out, count, saved)
}

fn update_pdf_length_in_dict(header: &[u8], new_len: usize) -> Vec<u8> {
    // Locate the last `/Length <digits>` before `stream` and replace the digit run.
    let needle = b"/Length";
    let mut last_pos = None;
    let mut scan = 0usize;
    while let Some(rel) = find_bytes(&header[scan..], needle) {
        last_pos = Some(scan + rel);
        scan += rel + needle.len();
    }
    let Some(pos) = last_pos else {
        return header.to_vec();
    };
    let mut p = pos + needle.len();
    while p < header.len() && header[p].is_ascii_whitespace() {
        p += 1;
    }
    let digits_start = p;
    while p < header.len() && header[p].is_ascii_digit() {
        p += 1;
    }
    if p == digits_start {
        return header.to_vec();
    }
    let mut out = Vec::with_capacity(header.len());
    out.extend_from_slice(&header[..digits_start]);
    out.extend_from_slice(new_len.to_string().as_bytes());
    out.extend_from_slice(&header[p..]);
    out
}

fn rebuild_standard_pdf_xref(pdf: &[u8]) -> Option<Vec<u8>> {
    let xref_idx = find_bytes(pdf, b"\nxref\n")
        .map(|i| i + 1)
        .or_else(|| find_bytes(pdf, b"\r\nxref\r\n").map(|i| i + 2))?;
    let trailer_rel = find_bytes(&pdf[xref_idx..], b"trailer")?;
    let trailer_pos = xref_idx + trailer_rel;
    let startxref_rel = find_bytes(&pdf[trailer_pos..], b"startxref")?;
    let trailer_dict = &pdf[trailer_pos..trailer_pos + startxref_rel];

    // Scan `<id> 0 obj` headers in the body before `xref`
    let body = &pdf[..xref_idx];
    let mut obj_offsets: BTreeMap<usize, usize> = BTreeMap::new();
    let mut i = 0usize;
    while i < body.len() {
        let line_start = i;
        while i < body.len() && body[i] != b'\n' {
            i += 1;
        }
        let line = std::str::from_utf8(&body[line_start..i]).unwrap_or("").trim();
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() == 3
            && parts[1] == "0"
            && parts[2] == "obj"
            && let Ok(id) = parts[0].parse::<usize>()
            && id > 0
        {
            obj_offsets.insert(id, line_start);
        }
        i += 1;
    }
    let max_id = *obj_offsets.keys().next_back()?;
    let mut rebuilt = Vec::with_capacity(pdf.len());
    rebuilt.extend_from_slice(body);
    let new_xref_pos = rebuilt.len();
    rebuilt.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", max_id + 1).as_bytes());
    for id in 1..=max_id {
        if let Some(&off) = obj_offsets.get(&id) {
            rebuilt.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        } else {
            rebuilt.extend_from_slice(b"0000000000 65535 f \n");
        }
    }
    rebuilt.extend_from_slice(trailer_dict);
    rebuilt.extend_from_slice(format!("startxref\n{new_xref_pos}\n%%EOF\n").as_bytes());
    Some(rebuilt)
}

fn strip_pdf_info_bytes(pdf: &[u8]) -> Vec<u8> {
    let mut out = pdf.to_vec();
    for key in [b"/Author" as &[u8], b"/Creator", b"/Producer", b"/Subject"] {
        let mut pos = 0usize;
        while let Some(rel) = find_bytes(&out[pos..], key) {
            let start = pos + rel + key.len();
            let mut p = start;
            while p < out.len() && out[p].is_ascii_whitespace() {
                p += 1;
            }
            if out.get(p) == Some(&b'(') {
                p += 1;
                while p < out.len() && out[p] != b')' {
                    if out[p] == b'\\' && p + 1 < out.len() {
                        out[p] = b' ';
                        out[p + 1] = b' ';
                        p += 2;
                    } else {
                        out[p] = b' ';
                        p += 1;
                    }
                }
            }
            pos = p.max(start + 1);
        }
    }
    out
}

// ============================================================================
// 4. Encoders (Markdown, HTML, RTF, DOCX, PPTX, EPUB 3.0, Multi-Page PDF 1.4, SVG Preview)
// ============================================================================

fn encode_markdown(model: &DocumentModel, watermark: Option<&WatermarkSpec>) -> String {
    let mut out = String::new();
    if let Some(wm) = watermark {
        let _ = writeln!(out, "<!-- Watermark: {} -->\n", wm.text);
    }
    for (idx, sec) in model.sections.iter().enumerate() {
        if idx > 0 {
            out.push_str("\n---\n\n");
        }
        for b in &sec.blocks {
            match b {
                DocBlock::Heading { level, text } => {
                    let hashes = "#".repeat(usize::from((*level).clamp(1, 6)));
                    let _ = writeln!(out, "{hashes} {text}\n");
                }
                DocBlock::Paragraph(text) => {
                    let _ = writeln!(out, "{text}\n");
                }
                DocBlock::Bullet(text) => {
                    let _ = writeln!(out, "- {text}");
                }
                DocBlock::Quote(text) => {
                    let _ = writeln!(out, "> {text}\n");
                }
                DocBlock::Code(text) => {
                    let _ = writeln!(out, "```\n{text}\n```\n");
                }
            }
        }
    }
    out.trim().to_owned() + "\n"
}

fn encode_html(model: &DocumentModel, watermark: Option<&WatermarkSpec>) -> String {
    let title = xml_escape(&model.effective_title());
    let mut html = format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\"/>\n\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"/>\n\
         <title>{title}</title>\n\
         <style>\n\
         body{{font-family:-apple-system,BlinkMacSystemFont,'Inter',sans-serif;max-width:740px;margin:48px auto;padding:0 24px;color:#18181b;line-height:1.65;background:#fff}}\n\
         section{{padding:28px 0;border-bottom:1px solid #e4e4e7;position:relative}}\n\
         section:last-of-type{{border-bottom:none}}\n\
         h1,h2,h3{{letter-spacing:-0.02em;line-height:1.2}}\n\
         blockquote{{border-left:3px solid #2563eb;margin:16px 0;padding:4px 16px;color:#52525b}}\n\
         pre{{background:#f4f4f5;padding:14px 16px;border-radius:8px;overflow-x:auto;font-size:13px}}\n\
         .wm{{position:fixed;inset:0;display:flex;align-items:center;justify-content:center;pointer-events:none;font-size:64px;font-weight:700;letter-spacing:0.12em;text-transform:uppercase;}}\n\
         </style>\n</head>\n<body>\n"
    );
    if let Some(wm) = watermark {
        let _ = writeln!(
            html,
            "<div class=\"wm\" style=\"color:rgba({},{},{},{:.2});transform:rotate(-{:.0}deg)\">{}</div>",
            wm.color.r,
            wm.color.g,
            wm.color.b,
            wm.opacity,
            wm.angle_deg,
            xml_escape(&wm.text)
        );
    }
    for sec in &model.sections {
        html.push_str("<section>\n");
        let mut in_list = false;
        for b in &sec.blocks {
            if !matches!(b, DocBlock::Bullet(_)) && in_list {
                html.push_str("</ul>\n");
                in_list = false;
            }
            match b {
                DocBlock::Heading { level, text } => {
                    let lvl = (*level).clamp(1, 6);
                    let _ = writeln!(html, "<h{lvl}>{}</h{lvl}>", xml_escape(text));
                }
                DocBlock::Paragraph(text) => {
                    let _ = writeln!(html, "<p>{}</p>", xml_escape(text));
                }
                DocBlock::Bullet(text) => {
                    if !in_list {
                        html.push_str("<ul>\n");
                        in_list = true;
                    }
                    let _ = writeln!(html, "  <li>{}</li>", xml_escape(text));
                }
                DocBlock::Quote(text) => {
                    let _ = writeln!(html, "<blockquote>{}</blockquote>", xml_escape(text));
                }
                DocBlock::Code(text) => {
                    let _ = writeln!(html, "<pre><code>{}</code></pre>", xml_escape(text));
                }
            }
        }
        if in_list {
            html.push_str("</ul>\n");
        }
        html.push_str("</section>\n");
    }
    html.push_str("</body>\n</html>\n");
    html
}

fn encode_rtf(model: &DocumentModel, watermark: Option<&WatermarkSpec>) -> String {
    let mut out = String::from("{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Helvetica;}}\n");
    if model.title.is_some() || model.author.is_some() {
        out.push_str("{\\info");
        if let Some(t) = &model.title {
            let _ = write!(out, "{{\\title {}}}", rtf_escape(t));
        }
        if let Some(a) = &model.author {
            let _ = write!(out, "{{\\author {}}}", rtf_escape(a));
        }
        out.push_str("}\n");
    }
    if let Some(wm) = watermark {
        let _ = writeln!(out, "{{\\i [{}]}}\\par", rtf_escape(&wm.text));
    }
    for (idx, sec) in model.sections.iter().enumerate() {
        if idx > 0 {
            out.push_str("\\page\n");
        }
        for b in &sec.blocks {
            match b {
                DocBlock::Heading { level, text } => {
                    let fs = match level {
                        1 => 36,
                        2 => 28,
                        _ => 24,
                    };
                    let _ = writeln!(out, "{{\\b\\fs{fs} {}}}\\par", rtf_escape(text));
                }
                DocBlock::Paragraph(text) | DocBlock::Quote(text) | DocBlock::Code(text) => {
                    let _ = writeln!(out, "\\fs22 {}\\par", rtf_escape(text));
                }
                DocBlock::Bullet(text) => {
                    let _ = writeln!(out, "\\fs22 - {}\\par", rtf_escape(text));
                }
            }
        }
    }
    out.push('}');
    out
}

fn rtf_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\line "),
            c if c.is_ascii() => out.push(c),
            c => {
                let code = c as u32;
                if code <= 65_535 {
                    let signed = if code > 32_767 {
                        (code as i32) - 65_536
                    } else {
                        code as i32
                    };
                    let _ = write!(out, "\\u{signed}?");
                }
            }
        }
    }
    out
}

fn encode_docx(model: &DocumentModel) -> Vec<u8> {
    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
        <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
        <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
        <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
        </Types>";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
        <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
        </Relationships>";
    let core = build_ooxml_core_xml(model.title.as_deref(), model.author.as_deref());

    let mut body = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>",
    );
    for (idx, sec) in model.sections.iter().enumerate() {
        if idx > 0 {
            body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
        }
        for b in &sec.blocks {
            match b {
                DocBlock::Heading { level, text } => {
                    let lvl = (*level).clamp(1, 6);
                    let _ = write!(
                        body,
                        "<w:p><w:pPr><w:pStyle w:val=\"Heading{lvl}\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                        xml_escape(text)
                    );
                }
                DocBlock::Bullet(text) => {
                    let _ = write!(
                        body,
                        "<w:p><w:r><w:t xml:space=\"preserve\">- {}</w:t></w:r></w:p>",
                        xml_escape(text)
                    );
                }
                DocBlock::Paragraph(text) | DocBlock::Quote(text) | DocBlock::Code(text) => {
                    let _ = write!(
                        body,
                        "<w:p><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                        xml_escape(text)
                    );
                }
            }
        }
    }
    body.push_str("</w:body></w:document>");

    let files: Vec<(String, &[u8])> = vec![
        ("[Content_Types].xml".to_owned(), content_types.as_bytes()),
        ("_rels/.rels".to_owned(), rels.as_bytes()),
        ("docProps/core.xml".to_owned(), core.as_bytes()),
        ("word/document.xml".to_owned(), body.as_bytes()),
    ];
    encode_zip_deflated(&files, false)
}

fn encode_pptx(model: &DocumentModel) -> Vec<u8> {
    let mut slide_xmls: Vec<(String, Vec<u8>)> = Vec::new();
    let mut ct_slides = String::new();
    let mut pres_sld_ids = String::new();
    let mut pres_rels = String::new();

    for (idx, sec) in model.sections.iter().enumerate() {
        let num = idx + 1;
        let _ = write!(
            ct_slides,
            "<Override PartName=\"/ppt/slides/slide{num}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
        );
        let _ = write!(
            pres_sld_ids,
            "<p:sldId id=\"{}\" r:id=\"rId{num}\"/>",
            256 + idx
        );
        let _ = write!(
            pres_rels,
            "<Relationship Id=\"rId{num}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{num}.xml\"/>"
        );

        let mut slide = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
             <p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
             xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\
             <p:cSld><p:spTree><p:sp><p:txBody><a:bodyPr/>",
        );
        if sec.blocks.is_empty() {
            let t = sec.title.as_deref().unwrap_or("Slide");
            let _ = write!(slide, "<a:p><a:r><a:t>{}</a:t></a:r></a:p>", xml_escape(t));
        } else {
            for b in &sec.blocks {
                let txt = match b {
                    DocBlock::Heading { text, .. }
                    | DocBlock::Paragraph(text)
                    | DocBlock::Bullet(text)
                    | DocBlock::Quote(text)
                    | DocBlock::Code(text) => text,
                };
                let _ = write!(slide, "<a:p><a:r><a:t>{}</a:t></a:r></a:p>", xml_escape(txt));
            }
        }
        slide.push_str("</p:txBody></p:sp></p:spTree></p:cSld></p:sld>");
        slide_xmls.push((format!("ppt/slides/slide{num}.xml"), slide.into_bytes()));
    }

    let content_types = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>\
         <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
         {ct_slides}</Types>"
    );
    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/>\
        <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
        </Relationships>";
    let presentation = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
         <p:sldIdLst>{pres_sld_ids}</p:sldIdLst></p:presentation>"
    );
    let ppt_rels = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{pres_rels}</Relationships>"
    );
    let core = build_ooxml_core_xml(model.title.as_deref(), model.author.as_deref());

    let mut owned: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".to_owned(), content_types.into_bytes()),
        ("_rels/.rels".to_owned(), root_rels.as_bytes().to_vec()),
        ("docProps/core.xml".to_owned(), core.into_bytes()),
        ("ppt/presentation.xml".to_owned(), presentation.into_bytes()),
        ("ppt/_rels/presentation.xml.rels".to_owned(), ppt_rels.into_bytes()),
    ];
    owned.extend(slide_xmls);
    let refs: Vec<(String, &[u8])> = owned
        .iter()
        .map(|(n, d)| (n.clone(), d.as_slice()))
        .collect();
    encode_zip_deflated(&refs, false)
}

fn encode_epub(model: &DocumentModel, watermark: Option<&WatermarkSpec>) -> Vec<u8> {
    let title = xml_escape(&model.effective_title());
    let author_tag = model.author.as_deref().map_or_else(String::new, |a| {
        format!("<dc:creator>{}</dc:creator>", xml_escape(a))
    });

    let container = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
        <container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\
        <rootfiles><rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles>\
        </container>";

    let mut manifest = String::new();
    let mut spine = String::new();
    let mut nav_items = String::new();
    let mut chapters: Vec<(String, Vec<u8>)> = Vec::new();

    for (idx, sec) in model.sections.iter().enumerate() {
        let num = idx + 1;
        let href = format!("ch{num:02}.xhtml");
        let ch_title = xml_escape(sec.title.as_deref().unwrap_or(&format!("Chapter {num}")));
        let _ = write!(
            manifest,
            "<item id=\"ch{num}\" href=\"{href}\" media-type=\"application/xhtml+xml\"/>"
        );
        let _ = write!(spine, "<itemref idref=\"ch{num}\"/>");
        let _ = write!(nav_items, "<li><a href=\"{href}\">{ch_title}</a></li>");

        let mut xhtml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\">\n\
             <head><title>{ch_title}</title></head>\n<body>\n"
        );
        if let Some(wm) = watermark {
            let _ = writeln!(xhtml, "<p><em>[{}]</em></p>", xml_escape(&wm.text));
        }
        for b in &sec.blocks {
            match b {
                DocBlock::Heading { level, text } => {
                    let lvl = (*level).clamp(1, 6);
                    let _ = writeln!(xhtml, "<h{lvl}>{}</h{lvl}>", xml_escape(text));
                }
                DocBlock::Paragraph(text) => {
                    let _ = writeln!(xhtml, "<p>{}</p>", xml_escape(text));
                }
                DocBlock::Bullet(text) => {
                    let _ = writeln!(xhtml, "<p>- {}</p>", xml_escape(text));
                }
                DocBlock::Quote(text) => {
                    let _ = writeln!(xhtml, "<blockquote><p>{}</p></blockquote>", xml_escape(text));
                }
                DocBlock::Code(text) => {
                    let _ = writeln!(xhtml, "<pre>{}</pre>", xml_escape(text));
                }
            }
        }
        xhtml.push_str("</body>\n</html>\n");
        chapters.push((format!("OEBPS/{href}"), xhtml.into_bytes()));
    }

    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"uid\">\
         <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
         <dc:identifier id=\"uid\">urn:export2:doc</dc:identifier>\
         <dc:title>{title}</dc:title>{author_tag}<dc:language>en</dc:language>\
         </metadata>\
         <manifest><item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>{manifest}</manifest>\
         <spine>{spine}</spine></package>"
    );
    let nav = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <!DOCTYPE html><html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\">\
         <head><title>{title}</title></head><body><nav epub:type=\"toc\"><ol>{nav_items}</ol></nav></body></html>"
    );

    let mut owned: Vec<(String, Vec<u8>)> = vec![
        ("mimetype".to_owned(), b"application/epub+zip".to_vec()),
        ("META-INF/container.xml".to_owned(), container.as_bytes().to_vec()),
        ("OEBPS/content.opf".to_owned(), opf.into_bytes()),
        ("OEBPS/nav.xhtml".to_owned(), nav.into_bytes()),
    ];
    owned.extend(chapters);
    let refs: Vec<(String, &[u8])> = owned
        .iter()
        .map(|(n, d)| (n.clone(), d.as_slice()))
        .collect();
    // EPUB 3.0 requires entry 0 (`mimetype`) stored uncompressed!
    encode_zip_deflated(&refs, true)
}

fn encode_pdf(
    model: &DocumentModel,
    watermark: Option<&WatermarkSpec>,
    strip_meta: bool,
) -> Vec<u8> {
    // Emit a genuine multi-page typographic PDF 1.4 (Letter 612x792 pt) with Helvetica & Helvetica-Bold.
    let mut page_streams: Vec<String> = Vec::new();
    for sec in &model.sections {
        let mut pages_for_sec = layout_section_to_pdf_streams(sec);
        page_streams.append(&mut pages_for_sec);
    }
    if page_streams.is_empty() {
        page_streams.push(String::new());
    }
    let total_pages = page_streams.len();
    for (idx, stream) in page_streams.iter_mut().enumerate() {
        if let Some(wm) = watermark {
            let rad = f64::from(wm.angle_deg).to_radians();
            let c = rad.cos();
            let s = rad.sin();
            let r = f32::from(wm.color.r) / 255.0;
            let g = f32::from(wm.color.g) / 255.0;
            let b = f32::from(wm.color.b) / 255.0;
            // Blend toward white according to opacity for PDF 1.4 compatibility without ExtGState
            let blend = |ch: f32| (1.0 - wm.opacity) + ch * wm.opacity;
            let _ = writeln!(
                stream,
                "q\n{:.3} {:.3} {:.3} rg\nBT\n/F2 48 Tf\n{c:.4} {s:.4} {:.4} {c:.4} 145 340 Tm\n({}) Tj\nET\nQ",
                blend(r),
                blend(g),
                blend(b),
                -s,
                pdf_escape_str(&wm.text)
            );
        }
        // Subtle page number footer
        let _ = writeln!(
            stream,
            "0.45 0.45 0.48 rg\nBT\n/F1 9 Tf\n286 34 Td\n({} / {}) Tj\nET",
            idx + 1,
            total_pages
        );
    }

    // Prepare embedded JPEG XObjects (up to 4) so DOCX/PPTX/EPUB -> PDF and merge_pdfs preserve images!
    let mut embedded_jpegs: Vec<(u32, u32, Vec<u8>)> = Vec::new();
    for img in model.images.iter().take(4) {
        if let Ok(rgba) = raster::decode_rgba(&img.bytes, img.format) {
            let jpeg_bytes = if img.format == Format::Jpeg {
                img.bytes.clone()
            } else if let Ok(enc) = raster::encode_rgba(&rgba, Format::Jpeg, Some(82)) {
                enc
            } else {
                continue;
            };
            embedded_jpegs.push((rgba.width().max(1), rgba.height().max(1), jpeg_bytes));
        }
    }

    // Object numbering:
    // 1 = Catalog, 2 = Pages, 3 = Font F1 (Helvetica), 4 = Font F2 (Helvetica-Bold),
    // 5 = Info, then pairs (page_obj, content_obj) starting at 6, then image XObjects.
    let img_base_id = 6 + total_pages * 2;
    if !embedded_jpegs.is_empty()
        && let Some(first_stream) = page_streams.first_mut()
    {
        let (iw, ih, _) = &embedded_jpegs[0];
        let max_w = 200.0f32;
        let max_h = 130.0f32;
        let aspect = (*iw as f32) / (*ih as f32).max(1.0);
        let (dw, dh) = if aspect >= max_w / max_h {
            (max_w, (max_w / aspect).max(24.0))
        } else {
            ((max_h * aspect).max(24.0), max_h)
        };
        let dx = 554.0 - dw;
        let dy = 72.0;
        let _ = writeln!(
            first_stream,
            "q\n{dw:.1} 0 0 {dh:.1} {dx:.1} {dy:.1} cm\n/Im1 Do\nQ"
        );
    }

    let mut pdf = Vec::with_capacity(4096);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets: Vec<usize> = Vec::new();

    // 1: Catalog
    offsets.push(pdf.len());
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    // 2: Pages
    let mut kids = String::new();
    for i in 0..total_pages {
        let page_id = 6 + i * 2;
        let _ = write!(kids, "{page_id} 0 R ");
    }
    offsets.push(pdf.len());
    pdf.extend_from_slice(
        format!("2 0 obj\n<< /Type /Pages /Kids [{kids}] /Count {total_pages} >>\nendobj\n")
            .as_bytes(),
    );

    // 3: Font F1
    offsets.push(pdf.len());
    pdf.extend_from_slice(
        b"3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
    );

    // 4: Font F2
    offsets.push(pdf.len());
    pdf.extend_from_slice(
        b"4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>\nendobj\n",
    );

    // 5: Info dictionary
    offsets.push(pdf.len());
    if strip_meta {
        pdf.extend_from_slice(b"5 0 obj\n<< >>\nendobj\n");
    } else {
        let mut info_dict = String::from("5 0 obj\n<< /Producer (Export2)");
        if let Some(t) = &model.title {
            let _ = write!(info_dict, " /Title ({})", pdf_escape_str(t));
        }
        if let Some(a) = &model.author {
            let _ = write!(info_dict, " /Author ({})", pdf_escape_str(a));
        }
        info_dict.push_str(" >>\nendobj\n");
        pdf.extend_from_slice(info_dict.as_bytes());
    }

    let mut xobj_res = String::new();
    if !embedded_jpegs.is_empty() {
        xobj_res.push_str(" /XObject <<");
        for idx in 0..embedded_jpegs.len() {
            let _ = write!(xobj_res, " /Im{} {} 0 R", idx + 1, img_base_id + idx);
        }
        xobj_res.push_str(" >>");
    }

    for (i, stream) in page_streams.iter().enumerate() {
        let page_id = 6 + i * 2;
        let content_id = page_id + 1;
        offsets.push(pdf.len());
        pdf.extend_from_slice(
            format!(
                "{page_id} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
                 /Resources << /Font << /F1 3 0 R /F2 4 0 R >>{xobj_res} >> /Contents {content_id} 0 R >>\nendobj\n"
            )
            .as_bytes(),
        );
        offsets.push(pdf.len());
        pdf.extend_from_slice(
            format!(
                "{content_id} 0 obj\n<< /Length {} >>\nstream\n{stream}endstream\nendobj\n",
                stream.len()
            )
            .as_bytes(),
        );
    }

    for (idx, (iw, ih, jpeg)) in embedded_jpegs.iter().enumerate() {
        let img_id = img_base_id + idx;
        offsets.push(pdf.len());
        pdf.extend_from_slice(
            format!(
                "{img_id} 0 obj\n<< /Type /XObject /Subtype /Image /Width {iw} /Height {ih} \
                 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
                jpeg.len()
            )
            .as_bytes(),
        );
        pdf.extend_from_slice(jpeg);
        pdf.extend_from_slice(b"\nendstream\nendobj\n");
    }

    let xref_pos = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    let info_ref = if strip_meta { "" } else { " /Info 5 0 R" };
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R{info_ref} >>\nstartxref\n{xref_pos}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

fn layout_section_to_pdf_streams(sec: &DocSection) -> Vec<String> {
    let mut pages = Vec::new();
    let mut cur = String::from("0.09 0.09 0.11 rg\n");
    let mut y = 730.0f32;

    let push_line = |pages: &mut Vec<String>,
                     cur: &mut String,
                     y: &mut f32,
                     font: &str,
                     size: f32,
                     x: f32,
                     line: &str,
                     leading: f32| {
        if *y < 68.0 {
            pages.push(std::mem::replace(cur, String::from("0.09 0.09 0.11 rg\n")));
            *y = 730.0;
        }
        let _ = writeln!(
            cur,
            "BT\n/{font} {size:.0} Tf\n{x:.1} {:.1} Td\n({}) Tj\nET",
            *y,
            pdf_escape_str(line)
        );
        *y -= leading;
    };

    for b in &sec.blocks {
        match b {
            DocBlock::Heading { level, text } => {
                let (size, lead, max_ch) = match level {
                    1 => (20.0, 26.0, 44),
                    2 => (15.0, 21.0, 56),
                    _ => (12.5, 18.0, 68),
                };
                y -= 4.0;
                for line in wrap_text(text, max_ch) {
                    push_line(&mut pages, &mut cur, &mut y, "F2", size, 58.0, &line, lead);
                }
                y -= 6.0;
            }
            DocBlock::Paragraph(text) => {
                for line in wrap_text(text, 78) {
                    push_line(&mut pages, &mut cur, &mut y, "F1", 11.0, 58.0, &line, 15.5);
                }
                y -= 6.0;
            }
            DocBlock::Bullet(text) => {
                for (i, line) in wrap_text(text, 74).into_iter().enumerate() {
                    let prefix = if i == 0 { "- " } else { "  " };
                    push_line(
                        &mut pages,
                        &mut cur,
                        &mut y,
                        "F1",
                        11.0,
                        68.0,
                        &format!("{prefix}{line}"),
                        15.0,
                    );
                }
                y -= 3.0;
            }
            DocBlock::Quote(text) => {
                for line in wrap_text(text, 72) {
                    push_line(&mut pages, &mut cur, &mut y, "F1", 10.5, 76.0, &line, 15.0);
                }
                y -= 6.0;
            }
            DocBlock::Code(text) => {
                for raw in text.lines() {
                    for line in wrap_text(raw, 76) {
                        push_line(&mut pages, &mut cur, &mut y, "F1", 9.5, 68.0, &line, 13.5);
                    }
                }
                y -= 6.0;
            }
        }
    }

    pages.push(cur);
    pages
}

fn format_accent_rgb(format: Format) -> (Rgba, &'static str, &'static str) {
    match format {
        Format::Pdf => (Rgba::rgb(220, 38, 38), "#dc2626", "PDF"),
        Format::Docx => (Rgba::rgb(37, 99, 235), "#2563eb", "DOCX"),
        Format::Pptx => (Rgba::rgb(234, 88, 12), "#ea580c", "PPTX"),
        Format::Epub => (Rgba::rgb(5, 150, 105), "#059669", "EPUB"),
        Format::Rtf => (Rgba::rgb(124, 58, 237), "#7c3aed", "RTF"),
        _ => (Rgba::rgb(24, 24, 27), "#18181b", "MD"),
    }
}

fn render_preview_svg(
    model: &DocumentModel,
    source_format: Format,
    watermark: Option<&WatermarkSpec>,
) -> String {
    let title = xml_escape(&model.effective_title());
    let pages = model.sections.len().max(1);
    let words = model.word_count();
    let imgs = model.images.len();
    let (_, accent_hex, badge) = format_accent_rgb(source_format);

    let mut svg = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"640\" height=\"820\" viewBox=\"0 0 640 820\">\n\
         <rect width=\"640\" height=\"820\" fill=\"#f1f3f5\"/>\n",
    );
    if pages > 1 {
        svg.push_str(
            "<rect x=\"48\" y=\"44\" width=\"560\" height=\"748\" rx=\"10\" fill=\"#e4e4e7\" stroke=\"#d4d4d8\" stroke-width=\"1\"/>\n",
        );
    }
    let _ = writeln!(
        svg,
        "<rect x=\"40\" y=\"36\" width=\"560\" height=\"748\" rx=\"10\" fill=\"#ffffff\" stroke=\"#d4d4d8\" stroke-width=\"1.5\"/>\n\
         <rect x=\"40\" y=\"36\" width=\"560\" height=\"6\" rx=\"3\" fill=\"{accent_hex}\"/>\n\
         <rect x=\"508\" y=\"64\" width=\"60\" height=\"24\" rx=\"6\" fill=\"{accent_hex}\"/>\n\
         <text x=\"538\" y=\"80\" text-anchor=\"middle\" font-family=\"Helvetica,Arial,sans-serif\" font-size=\"11\" font-weight=\"700\" fill=\"#ffffff\">{badge}</text>\n\
         <text x=\"76\" y=\"96\" font-family=\"Helvetica,Arial,sans-serif\" font-size=\"22\" font-weight=\"700\" fill=\"#18181b\">{title}</text>"
    );
    let mut meta = format!(
        "{pages} page{}  |  {words} words  |  {imgs} image{}",
        if pages == 1 { "" } else { "s" },
        if imgs == 1 { "" } else { "s" }
    );
    if let Some(a) = &model.author {
        let _ = write!(meta, "  |  {}", xml_escape(a));
    }
    let _ = writeln!(
        svg,
        "<text x=\"76\" y=\"122\" font-family=\"Helvetica,Arial,sans-serif\" font-size=\"12\" fill=\"#71717a\">{meta}</text>\n\
         <line x1=\"76\" y1=\"142\" x2=\"564\" y2=\"142\" stroke=\"#e4e4e7\" stroke-width=\"1\"/>"
    );

    let mut y = 176u32;
    if let Some(sec) = model.sections.first() {
        for b in &sec.blocks {
            if y > 724 {
                break;
            }
            match b {
                DocBlock::Heading { text, .. } => {
                    for l in wrap_text(text, 44).into_iter().take(2) {
                        let _ = writeln!(
                            svg,
                            "<text x=\"76\" y=\"{y}\" font-family=\"Helvetica,Arial,sans-serif\" font-size=\"15\" font-weight=\"700\" fill=\"#18181b\">{}</text>",
                            xml_escape(&l)
                        );
                        y += 26;
                    }
                    y += 4;
                }
                DocBlock::Paragraph(text) => {
                    for l in wrap_text(text, 58).into_iter().take(3) {
                        let _ = writeln!(
                            svg,
                            "<text x=\"76\" y=\"{y}\" font-family=\"Helvetica,Arial,sans-serif\" font-size=\"13\" fill=\"#3f3f46\">{}</text>",
                            xml_escape(&l)
                        );
                        y += 21;
                    }
                    y += 6;
                }
                DocBlock::Bullet(text) => {
                    for (i, l) in wrap_text(text, 54).into_iter().take(2).enumerate() {
                        if i == 0 {
                            let _ = writeln!(
                                svg,
                                "<circle cx=\"82\" cy=\"{}\" r=\"2.5\" fill=\"{accent_hex}\"/>",
                                y - 4
                            );
                        }
                        let _ = writeln!(
                            svg,
                            "<text x=\"94\" y=\"{y}\" font-family=\"Helvetica,Arial,sans-serif\" font-size=\"13\" fill=\"#3f3f46\">{}</text>",
                            xml_escape(&l)
                        );
                        y += 21;
                    }
                }
                DocBlock::Quote(text) => {
                    let qlines: Vec<String> = wrap_text(text, 52).into_iter().take(2).collect();
                    let bh = (qlines.len() as u32) * 20 + 12;
                    let _ = writeln!(
                        svg,
                        "<rect x=\"76\" y=\"{}\" width=\"488\" height=\"{bh}\" rx=\"4\" fill=\"#f8fafc\"/>\n\
                         <rect x=\"76\" y=\"{}\" width=\"3\" height=\"{bh}\" rx=\"1\" fill=\"{accent_hex}\"/>",
                        y - 14,
                        y - 14
                    );
                    for l in qlines {
                        let _ = writeln!(
                            svg,
                            "<text x=\"90\" y=\"{y}\" font-family=\"Helvetica,Arial,sans-serif\" font-size=\"12\" font-style=\"italic\" fill=\"#475569\">{}</text>",
                            xml_escape(&l)
                        );
                        y += 20;
                    }
                    y += 10;
                }
                DocBlock::Code(text) => {
                    let clines: Vec<String> = text.lines().take(3).map(|l| l.chars().take(54).collect()).collect();
                    let bh = (clines.len().max(1) as u32) * 18 + 14;
                    let _ = writeln!(
                        svg,
                        "<rect x=\"76\" y=\"{}\" width=\"488\" height=\"{bh}\" rx=\"6\" fill=\"#f4f4f5\" stroke=\"#e4e4e7\" stroke-width=\"1\"/>",
                        y - 14
                    );
                    for l in clines {
                        let _ = writeln!(
                            svg,
                            "<text x=\"88\" y=\"{y}\" font-family=\"ui-monospace,Menlo,monospace\" font-size=\"11\" fill=\"#18181b\">{}</text>",
                            xml_escape(&l)
                        );
                        y += 18;
                    }
                    y += 12;
                }
            }
        }
    }

    if let Some(wm) = watermark {
        let _ = writeln!(
            svg,
            "<g transform=\"translate(320 410) rotate(-{:.0})\">\
             <text x=\"0\" y=\"0\" text-anchor=\"middle\" font-family=\"Helvetica,Arial,sans-serif\" font-size=\"44\" font-weight=\"700\" fill=\"rgb({},{},{})\" fill-opacity=\"{:.2}\">{}</text>\
             </g>",
            wm.angle_deg,
            wm.color.r,
            wm.color.g,
            wm.color.b,
            wm.opacity,
            xml_escape(&wm.text)
        );
    }

    let _ = writeln!(
        svg,
        "<text x=\"320\" y=\"764\" text-anchor=\"middle\" font-family=\"Helvetica,Arial,sans-serif\" font-size=\"11\" fill=\"#a1a1aa\">Page 1 / {pages}</text>\n</svg>"
    );
    svg
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "2D raster preview rendering uses explicit coordinate bounds and clamped channel math"
)]
fn render_preview_raster(
    model: &DocumentModel,
    source_format: Format,
    watermark: Option<&WatermarkSpec>,
) -> RgbaImage {
    const W: u32 = 640;
    const H: u32 = 820;

    let mut img = RgbaImage::from_pixel(W, H, ImgRgba([241, 243, 245, 255]));
    let pages = model.sections.len().max(1);
    let words = model.word_count();
    let imgs = model.images.len();
    let (accent, _, badge) = format_accent_rgb(source_format);

    // Subtle stacked page shadow when multi-page
    if pages > 1 {
        fill_rect(&mut img, 50, 46, 560, 746, Rgba::rgb(220, 223, 228));
        stroke_rect(&mut img, 50, 46, 560, 746, Rgba::rgb(203, 208, 214));
    }
    // Soft outer shadow + crisp white studio page sheet
    fill_rect(&mut img, 42, 40, 560, 746, Rgba::rgb(228, 230, 234));
    fill_rect(&mut img, 38, 34, 560, 748, Rgba::rgb(255, 255, 255));
    stroke_rect(&mut img, 38, 34, 560, 748, Rgba::rgb(212, 212, 216));
    // Format-colored top accent bar
    fill_rect(&mut img, 38, 34, 560, 7, accent);

    // Format badge pill top-right
    fill_rect(&mut img, 508, 62, 62, 24, accent);
    let badge_w = (badge.len() as u32) * 6;
    draw_bitmap_text(
        &mut img,
        badge,
        508 + (62u32.saturating_sub(badge_w)) / 2,
        70,
        1,
        Rgba::rgb(255, 255, 255),
    );

    // Title (scale 2)
    let title_lines = wrap_text(&model.effective_title(), 34);
    let mut y = 66u32;
    for line in title_lines.into_iter().take(2) {
        draw_bitmap_text(&mut img, &line, 74, y, 2, Rgba::rgb(24, 24, 27));
        y += 22;
    }

    // Metadata line
    let mut meta = format!(
        "{pages} PAGE{} | {words} WORDS | {imgs} IMG",
        if pages == 1 { "" } else { "S" }
    );
    if let Some(a) = &model.author {
        let _ = write!(meta, " | {a}");
    }
    draw_bitmap_text(&mut img, &meta.chars().take(72).collect::<String>(), 74, y + 6, 1, Rgba::rgb(113, 113, 122));
    y += 24;
    fill_rect(&mut img, 74, y, 492, 1, Rgba::rgb(228, 228, 231));
    y += 18;

    // Document body blocks from first section
    let max_body_y = if model.images.is_empty() { 724 } else { 570 };
    if let Some(sec) = model.sections.first() {
        for b in &sec.blocks {
            if y >= max_body_y {
                break;
            }
            match b {
                DocBlock::Heading { level, text } => {
                    let scale = if *level <= 1 { 2 } else { 1 };
                    let limit = if scale == 2 { 38 } else { 72 };
                    y += 4;
                    for line in wrap_text(text, limit).into_iter().take(2) {
                        if y >= max_body_y {
                            break;
                        }
                        draw_bitmap_text(&mut img, &line, 74, y, scale, Rgba::rgb(24, 24, 27));
                        if scale == 1 {
                            // Subtle faux-bold double pass for H2/H3 at scale 1
                            draw_bitmap_text(&mut img, &line, 75, y, 1, Rgba::rgb(24, 24, 27));
                        }
                        y += if scale == 2 { 20 } else { 14 };
                    }
                    y += 6;
                }
                DocBlock::Paragraph(text) => {
                    for line in wrap_text(text, 76).into_iter().take(4) {
                        if y >= max_body_y {
                            break;
                        }
                        draw_bitmap_text(&mut img, &line, 74, y, 1, Rgba::rgb(63, 63, 70));
                        y += 13;
                    }
                    y += 8;
                }
                DocBlock::Bullet(text) => {
                    for (idx, line) in wrap_text(text, 72).into_iter().take(2).enumerate() {
                        if y >= max_body_y {
                            break;
                        }
                        if idx == 0 {
                            fill_rect(&mut img, 78, y + 2, 4, 4, accent);
                        }
                        draw_bitmap_text(&mut img, &line, 90, y, 1, Rgba::rgb(63, 63, 70));
                        y += 13;
                    }
                    y += 4;
                }
                DocBlock::Quote(text) => {
                    let lines: Vec<String> = wrap_text(text, 68).into_iter().take(3).collect();
                    let bh = (lines.len().max(1) as u32) * 13 + 12;
                    fill_rect(&mut img, 74, y, 492, bh, Rgba::rgb(248, 250, 252));
                    fill_rect(&mut img, 74, y, 3, bh, accent);
                    let mut qy = y + 6;
                    for line in lines {
                        draw_bitmap_text(&mut img, &line, 86, qy, 1, Rgba::rgb(71, 85, 105));
                        qy += 13;
                    }
                    y += bh + 8;
                }
                DocBlock::Code(text) => {
                    let lines: Vec<String> = text
                        .lines()
                        .take(4)
                        .map(|l| l.chars().take(72).collect())
                        .collect();
                    let bh = (lines.len().max(1) as u32) * 12 + 12;
                    fill_rect(&mut img, 74, y, 492, bh, Rgba::rgb(244, 244, 245));
                    stroke_rect(&mut img, 74, y, 492, bh, Rgba::rgb(228, 228, 231));
                    let mut cy = y + 6;
                    for line in lines {
                        draw_bitmap_text(&mut img, &line, 84, cy, 1, Rgba::rgb(24, 24, 27));
                        cy += 12;
                    }
                    y += bh + 8;
                }
            }
        }
    }

    // Embedded image thumbnail preview card when document carries images
    if let Some(first_img) = model.images.first()
        && let Ok(decoded) = raster::decode_rgba(&first_img.bytes, first_img.format)
    {
        let thumb = raster::resize_image(&decoded, 210, 126, ResizeMode::Fit);
        let tw = thumb.width();
        let th = thumb.height();
        let bx = 566u32.saturating_sub(tw + 16);
        let by = 724u32.saturating_sub(th + 26);
        fill_rect(&mut img, bx, by, tw + 16, th + 24, Rgba::rgb(248, 250, 252));
        stroke_rect(&mut img, bx, by, tw + 16, th + 24, Rgba::rgb(212, 212, 216));
        image::imageops::overlay(&mut img, &thumb, i64::from(bx + 8), i64::from(by + 6));
        draw_bitmap_text(
            &mut img,
            &format!("EMBEDDED MEDIA ({imgs})"),
            bx + 8,
            by + th + 12,
            1,
            Rgba::rgb(113, 113, 122),
        );
    }

    // Diagonal semi-transparent watermark rasterized directly onto page
    if let Some(wm) = watermark {
        draw_rotated_watermark(&mut img, wm);
    }

    // Footer page stamp
    let footer = format!("PAGE 1 / {pages}");
    let fw = (footer.len() as u32) * 6;
    draw_bitmap_text(
        &mut img,
        &footer,
        (W.saturating_sub(fw)) / 2,
        754,
        1,
        Rgba::rgb(161, 161, 170),
    );
    img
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

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "inverse-rotation watermark sampling uses clamped float-to-pixel indices"
)]
fn draw_rotated_watermark(img: &mut RgbaImage, wm: &WatermarkSpec) {
    let text: String = wm.text.trim().chars().take(28).collect();
    if text.is_empty() {
        return;
    }
    let scale = 4i32;
    let char_adv = 6 * scale;
    let txt_w = (text.chars().count() as i32) * char_adv;
    let txt_h = 7 * scale;
    let cx = (img.width() as f32) * 0.5;
    let cy = (img.height() as f32) * 0.5;
    let rad = wm.angle_deg.to_radians();
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let chars: Vec<char> = text.chars().collect();
    let alpha = wm.opacity.clamp(0.08, 0.85);
    let inv = 1.0 - alpha;

    for y in 42..776u32 {
        let dy = (y as f32) - cy;
        for x in 46..590u32 {
            let dx = (x as f32) - cx;
            // Inverse rotate into watermark local text coordinates
            let lx = dx * cos_a - dy * sin_a + (txt_w as f32) * 0.5;
            let ly = dx * sin_a + dy * cos_a + (txt_h as f32) * 0.5;
            if lx < 0.0 || ly < 0.0 || lx >= (txt_w as f32) || ly >= (txt_h as f32) {
                continue;
            }
            let lxi = lx as i32;
            let lyi = ly as i32;
            let char_idx = (lxi / char_adv) as usize;
            let local_x = (lxi % char_adv) / scale;
            let local_y = lyi / scale;
            if local_x >= 5 || local_y >= 7 || char_idx >= chars.len() {
                continue;
            }
            let rows = doc_glyph_5x7(chars[char_idx]);
            if (rows[local_y as usize] >> (4 - local_x)) & 1 != 0 {
                let dst = img.get_pixel_mut(x, y);
                dst[0] = (f32::from(dst[0]) * inv + f32::from(wm.color.r) * alpha).round() as u8;
                dst[1] = (f32::from(dst[1]) * inv + f32::from(wm.color.g) * alpha).round() as u8;
                dst[2] = (f32::from(dst[2]) * inv + f32::from(wm.color.b) * alpha).round() as u8;
            }
        }
    }
}

fn draw_bitmap_text(img: &mut RgbaImage, text: &str, x0: u32, y0: u32, scale: u32, color: Rgba) {
    let s = scale.clamp(1, 4);
    let adv = 6 * s;
    let px = ImgRgba([color.r, color.g, color.b, 255]);
    for (idx, ch) in text.chars().enumerate() {
        let rows = doc_glyph_5x7(ch);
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

const fn doc_glyph_5x7(ch: char) -> [u8; 7] {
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
        ';' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b01000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '|' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        ']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '=' => [0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '?' => [0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0b00000, 0b00100],
        '#' => [0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000],
        '&' => [0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        '\'' | '"' => [0b00100, 0b00100, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000],
        _ => [0b00000; 7],
    }
}

// ============================================================================
// 5. Shared XML / PDF / Text Helpers
// ============================================================================

fn build_ooxml_core_xml(title: Option<&str>, author: Option<&str>) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\">",
    );
    if let Some(t) = title {
        let _ = write!(out, "<dc:title>{}</dc:title>", xml_escape(t));
    }
    if let Some(a) = author {
        let _ = write!(out, "<dc:creator>{}</dc:creator>", xml_escape(a));
    }
    out.push_str("</cp:coreProperties>");
    out
}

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

fn strip_xml_element(xml: &str, tag: &str) -> String {
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let mut out = xml.to_owned();
    while let Some(start) = out.find(&open_pat) {
        if let Some(end) = out[start..].find(&close_pat).map(|p| start + p + close_pat.len()) {
            out.replace_range(start..end, "");
        } else {
            break;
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
            '\u{2013}' | '\u{2014}' => out.push('-'),
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201c}' | '\u{201d}' => out.push('"'),
            _ => out.push(' '),
        }
    }
    out
}

fn wrap_text(s: &str, max_chars: usize) -> Vec<String> {
    let limit = max_chars.max(8);
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let word_len = word.chars().count();
        if !cur.is_empty() && cur.chars().count() + 1 + word_len <= limit {
            cur.push(' ');
            cur.push_str(word);
        } else {
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
            }
            if word_len <= limit {
                cur.push_str(word);
            } else {
                let mut chunk = String::new();
                for ch in word.chars() {
                    if chunk.chars().count() >= limit {
                        lines.push(std::mem::take(&mut chunk));
                    }
                    chunk.push(ch);
                }
                cur = chunk;
            }
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}
