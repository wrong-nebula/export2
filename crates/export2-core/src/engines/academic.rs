//! Pure-Rust Academic, Citations, LaTeX & Knowledge Graphs engine (`#![forbid(unsafe_code)]`).
//!
//! Supports 9 scholarly publishing, bibliography, manuscript, and linked-data formats (`MediaKind::Academic`) with zero new dependencies:
//! - **BibTeX / BibLaTeX** (`.bib`, `.bibtex`): `@article{key, author={...}, title={...}, doi={...}}`
//! - **RIS** (`.ris`): Research Information Systems tagged citations (`TY  - JOUR`, `AU  -`, `TI  -`, `DO  -`, `ER  -`)
//! - **CSL-JSON** (`.csljson`, `.csl.json`): Citation Style Language JSON reference arrays
//! - **`EndNote`** (`.enw`): `EndNote` Refer tagged citations (`%0`, `%A`, `%T`, `%D`, `%R`) and `EndNote` XML
//! - **LaTeX** (`.tex`, `.ltx`): Scholarly manuscripts (`\title`, `\author`, `\section`, `\cite`, `\todo`, `\bibitem`)
//! - **Org-mode** (`.org`): Emacs Org structured documents (`#+TITLE:`, `* Heading`, `TODO`/`COMMENT`, `[cite:@key]`)
//! - **RDF Turtle** (`.ttl`, `.nt`): W3C Linked Data triples (`@prefix`, CURIEs, IRIs, typed literals)
//! - **JSON-LD** (`.jsonld`): W3C JSON Linked Data (`@context`, `@graph`, `@id`, `@type`)
//! - **`GraphML`** (`.graphml`): W3C XML citation and knowledge graphs (`<graphml>`, `<node>`, `<edge>`)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::{Map as JsonMap, Value as JsonValue, json};

use crate::bundle::BundleEntry;
use crate::diff::AcademicDiff;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AcademicInfo, AcademicItemPreview, AssetInspection};
use crate::recipe::Operation;

const MAX_ACAD_ITEMS: usize = 8_192;

#[derive(Debug, Clone, Default)]
pub(crate) struct Citation {
    pub(crate) key: String,
    pub(crate) entry_type: String,
    pub(crate) title: String,
    pub(crate) authors: Vec<String>,
    pub(crate) year: Option<i32>,
    pub(crate) venue: Option<String>,
    pub(crate) volume: Option<String>,
    pub(crate) issue: Option<String>,
    pub(crate) pages: Option<String>,
    pub(crate) doi: Option<String>,
    pub(crate) isbn: Option<String>,
    pub(crate) issn: Option<String>,
    pub(crate) orcid: Option<String>,
    pub(crate) url: Option<String>,
    pub(crate) abstract_text: Option<String>,
    pub(crate) keywords: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct AcademicSection {
    pub(crate) level: u8,
    pub(crate) heading: String,
    pub(crate) body: String,
    pub(crate) citations_used: Vec<String>,
    pub(crate) is_draft: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct RdfTriple {
    pub(crate) subject: String,
    pub(crate) predicate: String,
    pub(crate) object: String,
    pub(crate) is_literal: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct GraphNode {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) kind: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct GraphEdge {
    pub(crate) source: String,
    pub(crate) target: String,
    pub(crate) label: String,
    pub(crate) weight: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct AcademicDoc {
    pub(crate) acad_kind: String,
    pub(crate) title: Option<String>,
    pub(crate) authors: Vec<String>,
    pub(crate) date: Option<String>,
    pub(crate) abstract_text: Option<String>,
    pub(crate) citations: Vec<Citation>,
    pub(crate) sections: Vec<AcademicSection>,
    pub(crate) prefixes: Vec<(String, String)>,
    pub(crate) triples: Vec<RdfTriple>,
    pub(crate) graph_nodes: Vec<GraphNode>,
    pub(crate) graph_edges: Vec<GraphEdge>,
    pub(crate) comments_count: usize,
    pub(crate) draft_markers_count: usize,
    pub(crate) citation_style: Option<String>,
}

impl AcademicDoc {
    fn new(kind: &str) -> Self {
        Self {
            acad_kind: kind.to_owned(),
            title: None,
            authors: Vec::new(),
            date: None,
            abstract_text: None,
            citations: Vec::new(),
            sections: Vec::new(),
            prefixes: default_prefixes(),
            triples: Vec::new(),
            graph_nodes: Vec::new(),
            graph_edges: Vec::new(),
            comments_count: 0,
            draft_markers_count: 0,
            citation_style: None,
        }
    }
}

fn default_prefixes() -> Vec<(String, String)> {
    vec![
        ("schema".to_owned(), "https://schema.org/".to_owned()),
        ("dc".to_owned(), "http://purl.org/dc/terms/".to_owned()),
        ("cito".to_owned(), "http://purl.org/spar/cito/".to_owned()),
        ("rdf".to_owned(), "http://www.w3.org/1999/02/22-rdf-syntax-ns#".to_owned()),
        ("rdfs".to_owned(), "http://www.w3.org/2000/01/rdf-schema#".to_owned()),
        ("ex".to_owned(), "https://example.org/kg/".to_owned()),
    ]
}

fn acad_kind_for_format(format: Format) -> &'static str {
    match format {
        Format::Bibtex => "BibTeX",
        Format::Ris => "RIS",
        Format::CslJson => "CSL-JSON",
        Format::Endnote => "EndNote",
        Format::Latex => "LaTeX",
        Format::OrgMode => "Org-mode",
        Format::Turtle => "RDF Turtle",
        Format::JsonLd => "JSON-LD",
        Format::Graphml => "GraphML",
        _ => "Academic",
    }
}

pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_academic(format, bytes)?;
    let info = build_academic_info(&doc);
    let mut inspection = AssetInspection::new(format, bytes.len());
    inspection.kind = MediaKind::Academic;
    inspection.width = Some(960);
    inspection.height = Some(560);
    inspection.academic = Some(info);
    inspection.export_targets = format.export_targets().to_vec();
    Ok(inspection)
}

pub(crate) fn process(
    format: Format,
    bytes: &[u8],
    ops: &[Operation],
    target: Format,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_academic(format, bytes)?;
    let mut applied = Vec::new();

    for op in ops {
        match op {
            Operation::AcadDedupe => {
                let removed = apply_dedupe(&mut doc);
                applied.push(format!("acad-dedupe ({removed} duplicates removed)"));
            }
            Operation::AcadNormalize => {
                let norm = apply_normalize(&mut doc);
                applied.push(format!("acad-normalize ({norm} fields normalized)"));
            }
            Operation::AcadStripDrafts => {
                let stripped = apply_strip_drafts(&mut doc);
                applied.push(format!("acad-strip-drafts ({stripped} draft/comment items removed)"));
            }
            Operation::AcadFilterYear { min_year, max_year } => {
                let before = doc.citations.len();
                apply_filter_year(&mut doc, *min_year, *max_year);
                applied.push(format!(
                    "acad-filter-year ({before} -> {} citations)",
                    doc.citations.len()
                ));
            }
            Operation::AcadFilterType { entry_type } => {
                let before_c = doc.citations.len();
                let before_t = doc.triples.len();
                apply_filter_type(&mut doc, entry_type);
                applied.push(format!(
                    "acad-filter-type ({entry_type}: {before_c}->{} citations, {before_t}->{} triples)",
                    doc.citations.len(),
                    doc.triples.len()
                ));
            }
            Operation::AcadSort { by, descending } => {
                apply_sort(&mut doc, by, *descending);
                applied.push(format!(
                    "acad-sort ({by}, {})",
                    if *descending { "desc" } else { "asc" }
                ));
            }
            Operation::AcadRedactAuthors => {
                let masked = apply_redact_authors(&mut doc);
                applied.push(format!("acad-redact-authors ({masked} author identities masked)"));
            }
            Operation::AcadCompactGraph => {
                let pruned = apply_compact_graph(&mut doc);
                applied.push(format!("acad-compact-graph ({pruned} redundant graph items pruned)"));
            }
            Operation::AcadFormatStyle { style } => {
                let norm = apply_format_style(&mut doc, style);
                applied.push(format!("acad-format-style ({norm})"));
            }
            Operation::AcadPruneBrokenCites => {
                let pruned = apply_prune_broken_cites(&mut doc);
                applied.push(format!(
                    "acad-prune-broken-cites ({pruned} unresolved citation references removed)"
                ));
            }
            _ => {}
        }
    }

    let out = encode_academic(&doc, target)?;
    Ok((out, applied))
}

/// Merges multiple academic bibliographies, manuscripts, or knowledge graphs into one target format.
pub fn merge_academic(inputs: &[(&str, &[u8])], target: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec(
            "academic",
            "merge_academic requires at least one input",
        ));
    }
    let mut merged = AcademicDoc::new(acad_kind_for_format(target));
    merged.title = Some("Merged Academic Collection".to_owned());

    let mut seen_prefixes: BTreeMap<String, String> = merged.prefixes.iter().cloned().collect();
    for (idx, (name, bytes)) in inputs.iter().enumerate() {
        let fmt = Format::detect(Some(std::path::Path::new(name)), bytes)?;
        let doc = parse_academic(fmt, bytes)?;
        if idx == 0 {
            if let Some(t) = doc.title {
                merged.title = Some(t);
            }
            if let Some(d) = doc.date {
                merged.date = Some(d);
            }
            if let Some(a) = doc.abstract_text {
                merged.abstract_text = Some(a);
            }
        }
        for a in doc.authors {
            if !merged.authors.contains(&a) {
                merged.authors.push(a);
            }
        }
        for (p, iri) in doc.prefixes {
            seen_prefixes.entry(p).or_insert(iri);
        }
        for c in doc.citations {
            if merged.citations.len() < MAX_ACAD_ITEMS {
                merged.citations.push(c);
            }
        }
        for s in doc.sections {
            if merged.sections.len() < MAX_ACAD_ITEMS {
                merged.sections.push(s);
            }
        }
        for t in doc.triples {
            if merged.triples.len() < MAX_ACAD_ITEMS {
                merged.triples.push(t);
            }
        }
        for n in doc.graph_nodes {
            if merged.graph_nodes.len() < MAX_ACAD_ITEMS {
                merged.graph_nodes.push(n);
            }
        }
        for e in doc.graph_edges {
            if merged.graph_edges.len() < MAX_ACAD_ITEMS {
                merged.graph_edges.push(e);
            }
        }
        merged.comments_count += doc.comments_count;
        merged.draft_markers_count += doc.draft_markers_count;
    }
    merged.prefixes = seen_prefixes.into_iter().collect();
    apply_dedupe(&mut merged);
    encode_academic(&merged, target)
}

/// Computes a semantic diff between two academic bibliographies, manuscripts, or knowledge graphs.
pub(crate) fn diff_academic(
    before_fmt: Format,
    before_bytes: &[u8],
    after_fmt: Format,
    after_bytes: &[u8],
) -> Option<AcademicDiff> {
    let doc_a = parse_academic(before_fmt, before_bytes).ok()?;
    let doc_b = parse_academic(after_fmt, after_bytes).ok()?;
    let info_a = build_academic_info(&doc_a);
    let info_b = build_academic_info(&doc_b);

    let map_a: BTreeMap<String, String> = doc_a
        .citations
        .iter()
        .map(|c| {
            (
                citation_identity_key(c),
                format!("{}|{}|{}", c.title, c.authors.join(";"), c.doi.as_deref().unwrap_or("")),
            )
        })
        .collect();
    let map_b: BTreeMap<String, String> = doc_b
        .citations
        .iter()
        .map(|c| {
            (
                citation_identity_key(c),
                format!("{}|{}|{}", c.title, c.authors.join(";"), c.doi.as_deref().unwrap_or("")),
            )
        })
        .collect();

    let mut added_citations = Vec::new();
    let mut removed_citations = Vec::new();
    let mut changed_citations = 0usize;

    for (k, v) in &map_b {
        match map_a.get(k) {
            None => added_citations.push(k.clone()),
            Some(old) if old != v => changed_citations += 1,
            _ => {}
        }
    }
    for k in map_a.keys() {
        if !map_b.contains_key(k) {
            removed_citations.push(k.clone());
        }
    }

    let triples_a: BTreeSet<&RdfTriple> = doc_a.triples.iter().collect();
    let triples_b: BTreeSet<&RdfTriple> = doc_b.triples.iter().collect();
    let triples_added = triples_b.difference(&triples_a).count();
    let triples_removed = triples_a.difference(&triples_b).count();

    let citations_added_count = added_citations.len();
    let citations_removed_count = removed_citations.len();
    added_citations.truncate(16);
    removed_citations.truncate(16);

    Some(AcademicDiff {
        citations_before: info_a.citation_count,
        citations_after: info_b.citation_count,
        citations_added: citations_added_count,
        citations_removed: citations_removed_count,
        citations_changed: changed_citations,
        triples_added,
        triples_removed,
        nodes_delta: (info_b.node_count as i64) - (info_a.node_count as i64),
        edges_delta: (info_b.edge_count as i64) - (info_a.edge_count as i64),
        sections_delta: (info_b.section_count as i64) - (info_a.section_count as i64),
        doi_delta: (info_b.doi_count as i64) - (info_a.doi_count as i64),
        added_keys: added_citations,
        removed_keys: removed_citations,
    })
}

/// Explodes an academic file into per-entry-type bibliography slices or graph partitions plus `academic-audit.json`.
pub(crate) fn explode_academic(
    format: Format,
    bytes: &[u8],
    stem: &str,
) -> Result<Vec<BundleEntry>> {
    let doc = parse_academic(format, bytes)?;
    let info = build_academic_info(&doc);
    let mut entries = Vec::new();

    if !doc.citations.is_empty() {
        let mut by_type: BTreeMap<String, Vec<Citation>> = BTreeMap::new();
        for c in &doc.citations {
            let ty = if c.entry_type.is_empty() {
                "misc".to_owned()
            } else {
                c.entry_type.to_ascii_lowercase()
            };
            by_type.entry(ty).or_default().push(c.clone());
        }
        for (ty, cits) in by_type {
            let mut sub = AcademicDoc::new(acad_kind_for_format(format));
            sub.title = Some(format!("{stem} ({ty})"));
            sub.citations = cits;
            let data = encode_bibtex(&sub);
            entries.push(BundleEntry {
                path: format!("{stem}_{}.bib", sanitize_slug(&ty)),
                bytes: data,
                input_bytes: bytes.len(),
                format: "bib".to_owned(),
            });
        }
    } else if !doc.sections.is_empty() {
        for (idx, sec) in doc.sections.iter().enumerate() {
            let mut sub = AcademicDoc::new("Org-mode");
            sub.title = Some(sec.heading.clone());
            sub.sections.push(sec.clone());
            entries.push(BundleEntry {
                path: format!("{stem}_sec{:02}_{}.org", idx + 1, sanitize_slug(&sec.heading)),
                bytes: encode_org(&sub),
                input_bytes: bytes.len(),
                format: "org".to_owned(),
            });
        }
    } else {
        entries.push(BundleEntry {
            path: format!("{stem}_graph.graphml"),
            bytes: encode_graphml(&doc),
            input_bytes: bytes.len(),
            format: "graphml".to_owned(),
        });
        entries.push(BundleEntry {
            path: format!("{stem}_triples.ttl"),
            bytes: encode_turtle(&doc),
            input_bytes: bytes.len(),
            format: "ttl".to_owned(),
        });
    }

    entries.push(BundleEntry {
        path: format!("{stem}_diagram.svg"),
        bytes: render_academic_svg(&doc, &info).into_bytes(),
        input_bytes: bytes.len(),
        format: "svg".to_owned(),
    });
    entries.push(BundleEntry {
        path: "academic-audit.json".to_owned(),
        bytes: encode_json_report(&doc, &info).into_bytes(),
        input_bytes: bytes.len(),
        format: "jsondata".to_owned(),
    });
    Ok(entries)
}

// ---------------------------------------------------------------------------
// Standards Checksum Validators (DOI, ORCID ISO 7064 MOD 11-2, ISBN-10/13, ISSN)
// ---------------------------------------------------------------------------

/// Validates DOI syntax per ISO 26324 (`10.\d{4,9}/\S+`, optional `https://doi.org/` prefix).
pub(crate) fn is_valid_doi(raw: &str) -> bool {
    let s = strip_doi_prefix(raw.trim());
    let Some(rest) = s.strip_prefix("10.") else {
        return false;
    };
    let Some((registrant, suffix)) = rest.split_once('/') else {
        return false;
    };
    if registrant.len() < 4 || registrant.len() > 9 || suffix.is_empty() {
        return false;
    }
    if !registrant.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return false;
    }
    !suffix.chars().any(char::is_whitespace)
}

/// Validates ORCID iD per ISO 7064 MOD 11-2 (`XXXX-XXXX-XXXX-XXX[0-9X]`).
pub(crate) fn is_valid_orcid(raw: &str) -> bool {
    let trimmed = raw
        .trim()
        .strip_prefix("https://orcid.org/")
        .or_else(|| raw.trim().strip_prefix("http://orcid.org/"))
        .unwrap_or(raw.trim());
    let digits: Vec<char> = trimmed.chars().filter(|&c| c != '-').collect();
    if digits.len() != 16 {
        return false;
    }
    let mut total: u32 = 0;
    for &ch in &digits[..15] {
        let Some(d) = ch.to_digit(10) else {
            return false;
        };
        total = (total + d) * 2;
    }
    let remainder = total % 11;
    let result = (12 - remainder) % 11;
    let expected = if result == 10 {
        'X'
    } else {
        char::from_digit(result, 10).unwrap_or('?')
    };
    digits[15].to_ascii_uppercase() == expected
}

/// Validates ISBN-10 (weighted mod-11) or ISBN-13 (alternating 1/3 mod-10).
pub(crate) fn is_valid_isbn(raw: &str) -> bool {
    let clean: Vec<char> = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == 'X' || *c == 'x')
        .collect();
    match clean.len() {
        10 => {
            let mut sum: u32 = 0;
            for (idx, &ch) in clean.iter().enumerate() {
                let val = if idx == 9 && (ch == 'X' || ch == 'x') {
                    10
                } else if let Some(d) = ch.to_digit(10) {
                    d
                } else {
                    return false;
                };
                sum += val * (10 - idx as u32);
            }
            sum % 11 == 0
        }
        13 => {
            let mut sum: u32 = 0;
            for (idx, &ch) in clean.iter().enumerate() {
                let Some(d) = ch.to_digit(10) else {
                    return false;
                };
                let weight = if idx % 2 == 0 { 1 } else { 3 };
                sum += d * weight;
            }
            sum % 10 == 0
        }
        _ => false,
    }
}

/// Validates ISSN per ISO 3297 (`NNNN-NNN[0-9X]`, weighted mod-11).
pub(crate) fn is_valid_issn(raw: &str) -> bool {
    let clean: Vec<char> = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == 'X' || *c == 'x')
        .collect();
    if clean.len() != 8 {
        return false;
    }
    let mut sum: u32 = 0;
    for (idx, &ch) in clean.iter().enumerate() {
        let val = if idx == 7 && (ch == 'X' || ch == 'x') {
            10
        } else if let Some(d) = ch.to_digit(10) {
            d
        } else {
            return false;
        };
        sum += val * (8 - idx as u32);
    }
    sum % 11 == 0
}

fn strip_doi_prefix(s: &str) -> &str {
    s.strip_prefix("https://doi.org/")
        .or_else(|| s.strip_prefix("http://doi.org/"))
        .or_else(|| s.strip_prefix("https://dx.doi.org/"))
        .or_else(|| s.strip_prefix("http://dx.doi.org/"))
        .or_else(|| s.strip_prefix("doi:"))
        .or_else(|| s.strip_prefix("DOI:"))
        .unwrap_or(s)
        .trim()
}

// ---------------------------------------------------------------------------
// Parsers Across All 9 Academic / Knowledge-Graph Formats
// ---------------------------------------------------------------------------

fn parse_academic(format: Format, bytes: &[u8]) -> Result<AcademicDoc> {
    let text = String::from_utf8_lossy(bytes);
    let mut doc = match format {
        Format::Bibtex => parse_bibtex(&text)?,
        Format::Ris => parse_ris(&text)?,
        Format::CslJson => parse_csl_json(&text)?,
        Format::Endnote => parse_endnote(&text)?,
        Format::Latex => parse_latex(&text),
        Format::OrgMode => parse_org(&text),
        Format::Turtle => parse_turtle(&text),
        Format::JsonLd => parse_jsonld(&text)?,
        Format::Graphml => parse_graphml(&text),
        _ => {
            return Err(Error::codec(
                format.extension(),
                format!("unsupported academic source format {format}"),
            ));
        }
    };
    synthesize_graph_if_empty(&mut doc);
    Ok(doc)
}

#[expect(clippy::too_many_lines, reason = "BibTeX state-machine parser handles nested braces, @string macros, and all standard fields")]
fn parse_bibtex(text: &str) -> Result<AcademicDoc> {
    let mut doc = AcademicDoc::new("BibTeX");
    let mut macros: BTreeMap<String, String> = BTreeMap::new();
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    for line in text.lines() {
        if line.trim_start().starts_with('%') {
            doc.comments_count += 1;
        }
    }

    while i < len && doc.citations.len() < MAX_ACAD_ITEMS {
        if bytes[i] != b'@' {
            i += 1;
            continue;
        }
        i += 1;
        let type_start = i;
        while i < len && bytes[i].is_ascii_alphanumeric() {
            i += 1;
        }
        let entry_type = text[type_start..i].to_ascii_lowercase();
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len || (bytes[i] != b'{' && bytes[i] != b'(') {
            continue;
        }
        let open = bytes[i];
        let close = if open == b'{' { b'}' } else { b')' };
        i += 1;
        let body_start = i;
        let mut depth = 1usize;
        while i < len && depth > 0 {
            if bytes[i] == open {
                depth += 1;
            } else if bytes[i] == close {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            i += 1;
        }
        let body = &text[body_start..i.min(len)];
        if i < len {
            i += 1;
        }

        if entry_type == "comment" || entry_type == "preamble" || entry_type == "string" {
            if entry_type == "comment" {
                doc.comments_count += 1;
            } else if entry_type == "string" {
                for (mk, mv) in parse_bibtex_fields(body) {
                    let expanded = expand_bibtex_value(&mv, &macros);
                    macros.insert(mk, expanded);
                }
            }
            continue;
        }

        let Some((raw_key, fields_str)) = body.split_once(',') else {
            continue;
        };
        let key = raw_key.trim().to_owned();
        if key.is_empty() {
            continue;
        }
        let fields = parse_bibtex_fields(fields_str);
        let mut cit = Citation {
            key,
            entry_type: if entry_type.is_empty() {
                "misc".to_owned()
            } else {
                entry_type
            },
            ..Citation::default()
        };

        for (k, raw_v) in fields {
            let v = expand_bibtex_value(&raw_v, &macros);
            match k.as_str() {
                "title" => cit.title = clean_tex_braces(&v),
                "author" | "editor" => {
                    for a in v.split(" and ") {
                        let cleaned = clean_tex_braces(a).trim().to_owned();
                        if !cleaned.is_empty() {
                            cit.authors.push(cleaned);
                        }
                    }
                }
                "year" | "date" => {
                    cit.year = extract_year(&v);
                }
                "journal" | "journaltitle" | "booktitle" | "publisher" => {
                    if cit.venue.is_none() {
                        cit.venue = Some(clean_tex_braces(&v));
                    }
                }
                "volume" => cit.volume = Some(v),
                "number" | "issue" => cit.issue = Some(v),
                "pages" => cit.pages = Some(v.replace("--", "-")),
                "doi" => cit.doi = Some(v),
                "isbn" => cit.isbn = Some(v),
                "issn" => cit.issn = Some(v),
                "orcid" => cit.orcid = Some(v),
                "url" => cit.url = Some(v),
                "abstract" => cit.abstract_text = Some(clean_tex_braces(&v)),
                "keywords" => {
                    for kw in v.split([',', ';']) {
                        let ktrim = kw.trim();
                        if !ktrim.is_empty() {
                            cit.keywords.push(ktrim.to_owned());
                        }
                    }
                }
                _ => {}
            }
        }
        if cit.title.is_empty() {
            cit.title.clone_from(&cit.key);
        }
        doc.citations.push(cit);
    }

    if doc.citations.is_empty() && !text.trim().is_empty() {
        return Err(Error::codec("bib", "no valid BibTeX entries found"));
    }
    Ok(doc)
}

fn parse_bibtex_fields(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        while i < len && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        if i >= len {
            break;
        }
        let k_start = i;
        while i < len
            && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
        {
            i += 1;
        }
        let key = s[k_start..i].to_ascii_lowercase();
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len || bytes[i] != b'=' {
            while i < len && bytes[i] != b',' {
                i += 1;
            }
            continue;
        }
        i += 1; // skip '='
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }

        let val = if bytes[i] == b'{' {
            i += 1;
            let v_start = i;
            let mut depth = 1usize;
            while i < len && depth > 0 {
                if bytes[i] == b'{' {
                    depth += 1;
                } else if bytes[i] == b'}' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                i += 1;
            }
            let slice = &s[v_start..i.min(len)];
            if i < len {
                i += 1;
            }
            slice.trim().to_owned()
        } else if bytes[i] == b'"' {
            i += 1;
            let v_start = i;
            while i < len {
                if bytes[i] == b'"' && (i == v_start || bytes[i - 1] != b'\\') {
                    break;
                }
                i += 1;
            }
            let slice = &s[v_start..i.min(len)];
            if i < len {
                i += 1;
            }
            slice.trim().to_owned()
        } else {
            let v_start = i;
            while i < len && bytes[i] != b',' && bytes[i] != b'\n' && bytes[i] != b'\r' {
                i += 1;
            }
            s[v_start..i].trim().to_owned()
        };

        if !key.is_empty() && !val.is_empty() {
            out.push((key, collapse_ws(&val)));
        }
    }
    out
}

#[expect(clippy::too_many_lines, reason = "RIS tagged citation parser maps all standard tags")]
fn parse_ris(text: &str) -> Result<AcademicDoc> {
    let mut doc = AcademicDoc::new("RIS");
    let mut cur: Option<Citation> = None;
    let mut sp: Option<String> = None;
    let mut ep: Option<String> = None;

    for raw_line in text.lines() {
        let line = raw_line.trim_end();
        if line.len() < 5 {
            continue;
        }
        let bytes = line.as_bytes();
        if !(bytes[0].is_ascii_alphanumeric()
            && bytes[1].is_ascii_alphanumeric()
            && line[2..].starts_with("  -"))
        {
            continue;
        }
        let tag = &line[..2];
        let val = line.get(5..).unwrap_or("").trim();

        match tag {
            "TY" => {
                if let Some(mut c) = cur.take() {
                    finalize_ris_citation(&mut c, &mut sp, &mut ep, doc.citations.len());
                    if doc.citations.len() < MAX_ACAD_ITEMS {
                        doc.citations.push(c);
                    }
                }
                let entry_type = match val {
                    "JOUR" | "JFULL" => "article",
                    "CONF" | "CPAPER" => "inproceedings",
                    "BOOK" | "CHAP" => "book",
                    "THES" => "phdthesis",
                    "RPRT" => "techreport",
                    "DATA" => "dataset",
                    _ => "misc",
                };
                cur = Some(Citation {
                    entry_type: entry_type.to_owned(),
                    ..Citation::default()
                });
            }
            "ER" => {
                if let Some(mut c) = cur.take() {
                    finalize_ris_citation(&mut c, &mut sp, &mut ep, doc.citations.len());
                    if doc.citations.len() < MAX_ACAD_ITEMS {
                        doc.citations.push(c);
                    }
                }
            }
            _ => {
                if let Some(c) = cur.as_mut() {
                    match tag {
                        "ID" => val.clone_into(&mut c.key),
                        "TI" | "T1" => {
                            if c.title.is_empty() {
                                val.clone_into(&mut c.title);
                            }
                        }
                        "AU" | "A1" => {
                            if !val.is_empty() {
                                c.authors.push(val.to_owned());
                            }
                        }
                        "PY" | "Y1" | "DA" => {
                            if c.year.is_none() {
                                c.year = extract_year(val);
                            }
                        }
                        "JO" | "JF" | "T2" | "PB" => {
                            if c.venue.is_none() && !val.is_empty() {
                                c.venue = Some(val.to_owned());
                            }
                        }
                        "VL" => c.volume = Some(val.to_owned()),
                        "IS" => c.issue = Some(val.to_owned()),
                        "SP" => sp = Some(val.to_owned()),
                        "EP" => ep = Some(val.to_owned()),
                        "DO" => c.doi = Some(val.to_owned()),
                        "SN" => {
                            let clean_len = val.chars().filter(char::is_ascii_alphanumeric).count();
                            if clean_len == 8 {
                                c.issn = Some(val.to_owned());
                            } else {
                                c.isbn = Some(val.to_owned());
                            }
                        }
                        "UR" | "L1" => c.url = Some(val.to_owned()),
                        "AB" | "N2" => c.abstract_text = Some(val.to_owned()),
                        "KW" => {
                            if !val.is_empty() {
                                c.keywords.push(val.to_owned());
                            }
                        }
                        "N1" => {
                            if let Some(orc) = extract_orcid_from_text(val) {
                                c.orcid = Some(orc);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    if let Some(mut c) = cur.take() {
        finalize_ris_citation(&mut c, &mut sp, &mut ep, doc.citations.len());
        if doc.citations.len() < MAX_ACAD_ITEMS {
            doc.citations.push(c);
        }
    }
    if doc.citations.is_empty() && !text.trim().is_empty() {
        return Err(Error::codec("ris", "no valid RIS records found"));
    }
    Ok(doc)
}

fn finalize_ris_citation(
    c: &mut Citation,
    sp: &mut Option<String>,
    ep: &mut Option<String>,
    idx: usize,
) {
    match (sp.take(), ep.take()) {
        (Some(s), Some(e)) => c.pages = Some(format!("{s}-{e}")),
        (Some(s), None) => c.pages = Some(s),
        _ => {}
    }
    if c.key.is_empty() {
        c.key = synthesize_citation_key(c, idx);
    }
    if c.title.is_empty() {
        c.title.clone_from(&c.key);
    }
}

#[expect(clippy::too_many_lines, reason = "CSL-JSON parser extracts structured authors, dates, and identifiers")]
fn parse_csl_json(text: &str) -> Result<AcademicDoc> {
    let val: JsonValue =
        serde_json::from_str(text).map_err(|e| Error::codec("csljson", e.to_string()))?;
    let mut doc = AcademicDoc::new("CSL-JSON");
    let items: Vec<&JsonValue> = match &val {
        JsonValue::Array(arr) => arr.iter().collect(),
        JsonValue::Object(obj) => {
            if let Some(JsonValue::Array(arr)) = obj.get("references").or_else(|| obj.get("items"))
            {
                arr.iter().collect()
            } else {
                vec![&val]
            }
        }
        _ => return Err(Error::codec("csljson", "expected JSON array or object")),
    };

    for (idx, item) in items.into_iter().take(MAX_ACAD_ITEMS).enumerate() {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let csl_type = obj
            .get("type")
            .and_then(JsonValue::as_str)
            .unwrap_or("article-journal");
        let entry_type = match csl_type {
            "article-journal" | "article" => "article",
            "paper-conference" => "inproceedings",
            "book" | "chapter" => "book",
            "thesis" => "phdthesis",
            "report" => "techreport",
            "dataset" => "dataset",
            _ => "misc",
        };
        let mut cit = Citation {
            key: obj
                .get("id")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_owned(),
            entry_type: entry_type.to_owned(),
            title: obj
                .get("title")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_owned(),
            venue: obj
                .get("container-title")
                .or_else(|| obj.get("publisher"))
                .and_then(JsonValue::as_str)
                .map(ToOwned::to_owned),
            volume: json_scalar_to_string(obj.get("volume")),
            issue: json_scalar_to_string(obj.get("issue")),
            pages: json_scalar_to_string(obj.get("page")),
            doi: obj
                .get("DOI")
                .or_else(|| obj.get("doi"))
                .and_then(JsonValue::as_str)
                .map(ToOwned::to_owned),
            isbn: obj
                .get("ISBN")
                .or_else(|| obj.get("isbn"))
                .and_then(JsonValue::as_str)
                .map(ToOwned::to_owned),
            issn: obj
                .get("ISSN")
                .or_else(|| obj.get("issn"))
                .and_then(JsonValue::as_str)
                .map(ToOwned::to_owned),
            orcid: obj
                .get("ORCID")
                .or_else(|| obj.get("orcid"))
                .and_then(JsonValue::as_str)
                .map(ToOwned::to_owned),
            url: obj
                .get("URL")
                .or_else(|| obj.get("url"))
                .and_then(JsonValue::as_str)
                .map(ToOwned::to_owned),
            abstract_text: obj
                .get("abstract")
                .and_then(JsonValue::as_str)
                .map(ToOwned::to_owned),
            ..Citation::default()
        };

        if let Some(JsonValue::Array(authors)) = obj.get("author") {
            for a in authors {
                if let Some(ao) = a.as_object() {
                    if let Some(lit) = ao.get("literal").and_then(JsonValue::as_str) {
                        cit.authors.push(lit.to_owned());
                    } else {
                        let fam = ao.get("family").and_then(JsonValue::as_str).unwrap_or("");
                        let giv = ao.get("given").and_then(JsonValue::as_str).unwrap_or("");
                        let full = match (fam.is_empty(), giv.is_empty()) {
                            (false, false) => format!("{fam}, {giv}"),
                            (false, true) => fam.to_owned(),
                            (true, false) => giv.to_owned(),
                            (true, true) => String::new(),
                        };
                        if !full.is_empty() {
                            cit.authors.push(full);
                        }
                    }
                    if cit.orcid.is_none()
                        && let Some(o) = ao.get("ORCID").or_else(|| ao.get("orcid")).and_then(JsonValue::as_str)
                    {
                        cit.orcid = Some(o.to_owned());
                    }
                } else if let Some(s) = a.as_str() {
                    cit.authors.push(s.to_owned());
                }
            }
        }

        if let Some(issued) = obj.get("issued") {
            if let Some(parts) = issued
                .get("date-parts")
                .and_then(JsonValue::as_array)
                .and_then(|a| a.first())
                .and_then(JsonValue::as_array)
                .and_then(|a| a.first())
            {
                if let Some(n) = parts.as_i64() {
                    cit.year = i32::try_from(n).ok();
                } else if let Some(s) = parts.as_str() {
                    cit.year = extract_year(s);
                }
            } else if let Some(raw) = issued.get("raw").and_then(JsonValue::as_str) {
                cit.year = extract_year(raw);
            }
        }

        if let Some(kw) = obj.get("keyword").and_then(JsonValue::as_str) {
            for part in kw.split([',', ';']) {
                let t = part.trim();
                if !t.is_empty() {
                    cit.keywords.push(t.to_owned());
                }
            }
        }

        if cit.key.is_empty() {
            cit.key = synthesize_citation_key(&cit, idx);
        }
        if cit.title.is_empty() {
            cit.title.clone_from(&cit.key);
        }
        doc.citations.push(cit);
    }

    Ok(doc)
}

#[expect(clippy::too_many_lines, reason = "EndNote parser handles both XML and Refer tagged variants")]
fn parse_endnote(text: &str) -> Result<AcademicDoc> {
    let mut doc = AcademicDoc::new("EndNote");
    if text.contains("<records>") && text.contains("<record>") {
        // Parse EndNote XML variant cleanly without external XML crates.
        for chunk in text.split("<record>").skip(1) {
            let rec = chunk.split("</record>").next().unwrap_or(chunk);
            let mut cit = Citation {
                entry_type: "article".to_owned(),
                ..Citation::default()
            };
            if let Some(t) = extract_xml_tag(rec, "title") {
                cit.title = xml_unescape(&t);
            }
            for auth in extract_all_xml_tags(rec, "author") {
                let clean = xml_unescape(&auth);
                if !clean.is_empty() {
                    cit.authors.push(clean);
                }
            }
            if let Some(y) = extract_xml_tag(rec, "year") {
                cit.year = extract_year(&y);
            }
            if let Some(j) = extract_xml_tag(rec, "secondary-title")
                .or_else(|| extract_xml_tag(rec, "periodical"))
            {
                cit.venue = Some(xml_unescape(&j));
            }
            if let Some(d) = extract_xml_tag(rec, "electronic-resource-num") {
                cit.doi = Some(xml_unescape(&d));
            }
            if let Some(p) = extract_xml_tag(rec, "pages") {
                cit.pages = Some(xml_unescape(&p));
            }
            if let Some(v) = extract_xml_tag(rec, "volume") {
                cit.volume = Some(xml_unescape(&v));
            }
            if let Some(u) = extract_xml_tag(rec, "url") {
                cit.url = Some(xml_unescape(&u));
            }
            if let Some(a) = extract_xml_tag(rec, "abstract") {
                cit.abstract_text = Some(xml_unescape(&a));
            }
            cit.key = synthesize_citation_key(&cit, doc.citations.len());
            if cit.title.is_empty() {
                cit.title.clone_from(&cit.key);
            }
            if doc.citations.len() < MAX_ACAD_ITEMS {
                doc.citations.push(cit);
            }
        }
        return Ok(doc);
    }

    // Standard EndNote Refer tagged format (%0, %A, %T, %D, %J, %V, %N, %P, %R, %@, %U, %X, %K, %F)
    let mut cur: Option<Citation> = None;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            if let Some(mut c) = cur.take() {
                if c.key.is_empty() {
                    c.key = synthesize_citation_key(&c, doc.citations.len());
                }
                if c.title.is_empty() {
                    c.title.clone_from(&c.key);
                }
                if doc.citations.len() < MAX_ACAD_ITEMS {
                    doc.citations.push(c);
                }
            }
            continue;
        }
        if !line.starts_with('%') || line.len() < 3 || !line.is_char_boundary(2) {
            continue;
        }
        let code = line.as_bytes()[1];
        let val = line.get(2..).unwrap_or("").trim();
        if code == b'0' {
            if let Some(mut c) = cur.take() {
                if c.key.is_empty() {
                    c.key = synthesize_citation_key(&c, doc.citations.len());
                }
                if c.title.is_empty() {
                    c.title.clone_from(&c.key);
                }
                if doc.citations.len() < MAX_ACAD_ITEMS {
                    doc.citations.push(c);
                }
            }
            let lower = val.to_ascii_lowercase();
            let entry_type = if lower.contains("journal") {
                "article"
            } else if lower.contains("conference") || lower.contains("proceeding") {
                "inproceedings"
            } else if lower.contains("book") {
                "book"
            } else if lower.contains("thesis") {
                "phdthesis"
            } else if lower.contains("report") {
                "techreport"
            } else if lower.contains("dataset") {
                "dataset"
            } else {
                "misc"
            };
            cur = Some(Citation {
                entry_type: entry_type.to_owned(),
                ..Citation::default()
            });
            continue;
        }
        let c = cur.get_or_insert_with(|| Citation {
            entry_type: "article".to_owned(),
            ..Citation::default()
        });
        match code {
            b'F' => val.clone_into(&mut c.key),
            b'A' => c.authors.push(val.to_owned()),
            b'T' => val.clone_into(&mut c.title),
            b'D' => c.year = extract_year(val),
            b'J' | b'B' | b'I' => {
                if c.venue.is_none() {
                    c.venue = Some(val.to_owned());
                }
            }
            b'V' => c.volume = Some(val.to_owned()),
            b'N' => c.issue = Some(val.to_owned()),
            b'P' => c.pages = Some(val.to_owned()),
            b'R' => c.doi = Some(val.to_owned()),
            b'@' => {
                let clean_len = val.chars().filter(char::is_ascii_alphanumeric).count();
                if clean_len == 8 {
                    c.issn = Some(val.to_owned());
                } else {
                    c.isbn = Some(val.to_owned());
                }
            }
            b'U' => c.url = Some(val.to_owned()),
            b'X' => c.abstract_text = Some(val.to_owned()),
            b'K' => {
                for kw in val.split([',', ';']) {
                    let t = kw.trim();
                    if !t.is_empty() {
                        c.keywords.push(t.to_owned());
                    }
                }
            }
            b'Z' => {
                if let Some(orc) = extract_orcid_from_text(val) {
                    c.orcid = Some(orc);
                }
            }
            _ => {}
        }
    }
    if let Some(mut c) = cur.take() {
        if c.key.is_empty() {
            c.key = synthesize_citation_key(&c, doc.citations.len());
        }
        if c.title.is_empty() {
            c.title.clone_from(&c.key);
        }
        if doc.citations.len() < MAX_ACAD_ITEMS {
            doc.citations.push(c);
        }
    }
    if doc.citations.is_empty() && !text.trim().is_empty() {
        return Err(Error::codec("enw", "no valid EndNote records found"));
    }
    Ok(doc)
}

#[expect(clippy::too_many_lines, reason = "LaTeX parser extracts preamble metadata, sections, citations, and bibliography")]
fn parse_latex(text: &str) -> AcademicDoc {
    let mut doc = AcademicDoc::new("LaTeX");
    doc.title = extract_tex_command(text, "\\title").map(|s| clean_tex_braces(&s));
    if let Some(auth_raw) = extract_tex_command(text, "\\author") {
        for part in auth_raw.split("\\and") {
            let clean = clean_tex_braces(part).trim().to_owned();
            if !clean.is_empty() {
                doc.authors.push(clean);
            }
        }
    }
    doc.date = extract_tex_command(text, "\\date").map(|s| clean_tex_braces(&s));

    if let Some(start) = text.find("\\begin{abstract}")
        && let Some(end) = text[start..].find("\\end{abstract}")
    {
        let body = &text[start + "\\begin{abstract}".len()..start + end];
        doc.abstract_text = Some(collapse_ws(body));
    }

    let mut cur_section: Option<AcademicSection> = None;
    let mut in_bib = false;

    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with('%') {
            doc.comments_count += 1;
            let lower = trimmed.to_ascii_lowercase();
            if lower.contains("todo") || lower.contains("fixme") || lower.contains("draft") {
                doc.draft_markers_count += 1;
            }
            continue;
        }
        if trimmed.contains("\\todo{")
            || trimmed.contains("\\fixme{")
            || trimmed.contains("\\draft{")
        {
            doc.draft_markers_count += 1;
        }
        if trimmed.contains("\\begin{thebibliography}") {
            in_bib = true;
            continue;
        }
        if trimmed.contains("\\end{thebibliography}") {
            in_bib = false;
            continue;
        }
        if in_bib {
            if let Some(key) = extract_tex_command(trimmed, "\\bibitem") {
                let after = trimmed
                    .split_once(&format!("{{{key}}}"))
                    .map_or("", |(_, r)| r.trim());
                let cleaned_after = clean_tex_braces(after);
                let (authors, title) = split_formatted_reference(&cleaned_after);
                let mut cit = Citation {
                    key: key.trim().to_owned(),
                    entry_type: "article".to_owned(),
                    title,
                    authors,
                    year: extract_year(after),
                    doi: extract_doi_from_text(after),
                    orcid: extract_orcid_from_text(after),
                    ..Citation::default()
                };
                if cit.title.is_empty() {
                    cit.title.clone_from(&cit.key);
                }
                if doc.citations.len() < MAX_ACAD_ITEMS {
                    doc.citations.push(cit);
                }
            }
            continue;
        }

        let heading_opt = if let Some(h) = extract_tex_command(trimmed, "\\subsubsection") {
            Some((3u8, h))
        } else if let Some(h) = extract_tex_command(trimmed, "\\subsection") {
            Some((2u8, h))
        } else {
            extract_tex_command(trimmed, "\\section").map(|h| (1u8, h))
        };

        if let Some((lvl, heading)) = heading_opt {
            if let Some(sec) = cur_section.take() {
                doc.sections.push(sec);
            }
            let h_clean = clean_tex_braces(&heading);
            let is_draft = h_clean.to_ascii_uppercase().contains("TODO")
                || h_clean.to_ascii_uppercase().contains("DRAFT");
            if is_draft {
                doc.draft_markers_count += 1;
            }
            cur_section = Some(AcademicSection {
                level: lvl,
                heading: h_clean,
                body: String::new(),
                citations_used: Vec::new(),
                is_draft,
            });
            continue;
        }

        if let Some(sec) = cur_section.as_mut() {
            if trimmed.starts_with("\\end{document}") {
                continue;
            }
            for ckey in extract_tex_citations(trimmed) {
                if !sec.citations_used.contains(&ckey) {
                    sec.citations_used.push(ckey);
                }
            }
            if !trimmed.is_empty() {
                if !sec.body.is_empty() {
                    sec.body.push('\n');
                }
                sec.body.push_str(trimmed);
            }
        }
    }
    if let Some(sec) = cur_section.take() {
        doc.sections.push(sec);
    }

    // If manuscript had no explicit \bibitem entries but has a title, emit self-reference citation for cross-format export.
    if doc.citations.is_empty()
        && let Some(t) = &doc.title
    {
        let key = sanitize_slug(t);
        doc.citations.push(Citation {
            key: if key.is_empty() { "manuscript".to_owned() } else { key },
            entry_type: "article".to_owned(),
            title: t.clone(),
            authors: doc.authors.clone(),
            year: doc.date.as_deref().and_then(extract_year),
            abstract_text: doc.abstract_text.clone(),
            ..Citation::default()
        });
    }

    doc
}

#[expect(clippy::too_many_lines, reason = "Org-mode parser handles metadata, headings, draft flags, and references")]
fn parse_org(text: &str) -> AcademicDoc {
    let mut doc = AcademicDoc::new("Org-mode");
    let mut cur_section: Option<AcademicSection> = None;

    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        let upper = trimmed.to_ascii_uppercase();
        if let Some(rest) = strip_prefix_ci(trimmed, "#+TITLE:") {
            doc.title = Some(rest.trim().to_owned());
            continue;
        }
        if let Some(rest) = strip_prefix_ci(trimmed, "#+AUTHOR:") {
            for a in rest.split([',', ';']) {
                let s = a.trim();
                if !s.is_empty() {
                    doc.authors.push(s.to_owned());
                }
            }
            continue;
        }
        if let Some(rest) = strip_prefix_ci(trimmed, "#+DATE:") {
            doc.date = Some(rest.trim().to_owned());
            continue;
        }
        if trimmed.starts_with('#') && !trimmed.starts_with("#+") {
            doc.comments_count += 1;
            if upper.contains("TODO") || upper.contains("FIXME") || upper.contains("DRAFT") {
                doc.draft_markers_count += 1;
            }
            continue;
        }

        // Heading: `* `, `** `, etc.
        let stars = trimmed.bytes().take_while(|&b| b == b'*').count();
        if stars > 0 && stars <= 6 && trimmed.as_bytes().get(stars) == Some(&b' ') {
            if let Some(sec) = cur_section.take() {
                doc.sections.push(sec);
            }
            let heading = trimmed[stars + 1..].trim().to_owned();
            let h_up = heading.to_ascii_uppercase();
            let is_draft = h_up.starts_with("TODO ")
                || h_up.starts_with("DRAFT ")
                || h_up.starts_with("COMMENT ");
            if is_draft {
                doc.draft_markers_count += 1;
            }
            cur_section = Some(AcademicSection {
                level: stars as u8,
                heading,
                body: String::new(),
                citations_used: Vec::new(),
                is_draft,
            });
            continue;
        }

        // Reference list line: `- [@key] Author (2024). Title. doi:10.xxxx/yyy`
        if let Some(rest) = trimmed.strip_prefix("- [@")
            && let Some((key, body)) = rest.split_once(']')
        {
            let body = body.trim();
            let (authors, title) = split_formatted_reference(body);
            let mut cit = Citation {
                key: key.trim().to_owned(),
                entry_type: "article".to_owned(),
                title,
                authors,
                year: extract_year(body),
                doi: extract_doi_from_text(body),
                orcid: extract_orcid_from_text(body),
                ..Citation::default()
            };
            if cit.title.is_empty() {
                cit.title.clone_from(&cit.key);
            }
            if doc.citations.len() < MAX_ACAD_ITEMS {
                doc.citations.push(cit);
            }
            continue;
        }

        if let Some(sec) = cur_section.as_mut() {
            for ckey in extract_org_citations(trimmed) {
                if !sec.citations_used.contains(&ckey) {
                    sec.citations_used.push(ckey);
                }
            }
            if !trimmed.is_empty() {
                if !sec.body.is_empty() {
                    sec.body.push('\n');
                }
                sec.body.push_str(trimmed);
            }
        }
    }
    if let Some(sec) = cur_section.take() {
        doc.sections.push(sec);
    }
    if doc.citations.is_empty()
        && let Some(t) = &doc.title
    {
        let key = sanitize_slug(t);
        doc.citations.push(Citation {
            key: if key.is_empty() { "orgdoc".to_owned() } else { key },
            entry_type: "article".to_owned(),
            title: t.clone(),
            authors: doc.authors.clone(),
            year: doc.date.as_deref().and_then(extract_year),
            ..Citation::default()
        });
    }
    doc
}

fn parse_turtle(text: &str) -> AcademicDoc {
    let mut doc = AcademicDoc::new("RDF Turtle");
    let mut prefix_map: BTreeMap<String, String> = default_prefixes().into_iter().collect();
    let mut cleaned_lines = Vec::new();

    for raw_line in text.lines() {
        let stripped = strip_turtle_comment(raw_line, &mut doc.comments_count);
        let trimmed = stripped.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("@prefix ")
            .or_else(|| strip_prefix_ci(trimmed, "PREFIX "))
        {
            if let Some((pfx, iri_part)) = rest.split_once(':') {
                let pfx_clean = pfx.trim().to_owned();
                if let Some(start) = iri_part.find('<')
                    && let Some(end) = iri_part[start + 1..].find('>')
                {
                    let iri = iri_part[start + 1..start + 1 + end].to_owned();
                    prefix_map.insert(pfx_clean, iri);
                }
            }
            continue;
        }
        cleaned_lines.push(trimmed.to_owned());
    }
    doc.prefixes = prefix_map.into_iter().collect();

    let joined = cleaned_lines.join(" ");
    let statements = split_turtle_outside_quotes(&joined, '.');
    let mut bnode_counter = 0usize;

    for stmt in statements {
        let s = stmt.trim();
        if s.is_empty() {
            continue;
        }
        let tokens = tokenize_turtle(s);
        if tokens.len() < 3 {
            continue;
        }
        let subject = tokens[0].clone();
        parse_turtle_pred_obj_list(
            &subject,
            &tokens,
            1,
            &mut bnode_counter,
            &mut doc.triples,
        );
    }

    reconstruct_citations_from_triples(&mut doc);
    doc
}

fn parse_turtle_pred_obj_list(
    subject: &str,
    tokens: &[String],
    mut idx: usize,
    bnode_counter: &mut usize,
    triples: &mut Vec<RdfTriple>,
) -> usize {
    while idx < tokens.len() && triples.len() < MAX_ACAD_ITEMS {
        if tokens[idx] == "]" {
            return idx + 1;
        }
        let pred = tokens[idx].clone();
        idx += 1;
        if pred == ";" {
            continue;
        }
        while idx < tokens.len() && triples.len() < MAX_ACAD_ITEMS {
            let obj_tok = &tokens[idx];
            if obj_tok == ";" {
                idx += 1;
                break;
            }
            if obj_tok == "]" {
                return idx + 1;
            }
            if obj_tok == "," {
                idx += 1;
                continue;
            }
            let (obj, is_lit) = if obj_tok == "[" {
                *bnode_counter += 1;
                let bnode_id = format!("_:b{bnode_counter}");
                idx = parse_turtle_pred_obj_list(
                    &bnode_id,
                    tokens,
                    idx + 1,
                    bnode_counter,
                    triples,
                );
                (bnode_id, false)
            } else {
                idx += 1;
                unquote_turtle_object(obj_tok)
            };
            triples.push(RdfTriple {
                subject: subject.to_owned(),
                predicate: if pred == "a" {
                    "rdf:type".to_owned()
                } else {
                    pred.clone()
                },
                object: obj,
                is_literal: is_lit,
            });
            if idx < tokens.len() && tokens[idx] == "," {
                idx += 1;
            } else if idx < tokens.len() && tokens[idx] == ";" {
                idx += 1;
                break;
            } else if idx < tokens.len() && tokens[idx] == "]" {
                return idx + 1;
            } else {
                break;
            }
        }
    }
    idx
}

fn parse_jsonld(text: &str) -> Result<AcademicDoc> {
    let val: JsonValue =
        serde_json::from_str(text).map_err(|e| Error::codec("jsonld", e.to_string()))?;
    let mut doc = AcademicDoc::new("JSON-LD");
    let mut prefix_map: BTreeMap<String, String> = default_prefixes().into_iter().collect();

    if let Some(ctx) = val.get("@context").and_then(JsonValue::as_object) {
        for (k, v) in ctx {
            if let Some(s) = v.as_str() {
                prefix_map.insert(k.clone(), s.to_owned());
            }
        }
    }
    doc.prefixes = prefix_map.into_iter().collect();

    let nodes: Vec<&JsonValue> = if let Some(JsonValue::Array(g)) = val.get("@graph") {
        g.iter().collect()
    } else if let Some(arr) = val.as_array() {
        arr.iter().collect()
    } else {
        vec![&val]
    };

    for (idx, node) in nodes.into_iter().take(MAX_ACAD_ITEMS).enumerate() {
        let Some(obj) = node.as_object() else {
            continue;
        };
        let subj = obj
            .get("@id")
            .and_then(JsonValue::as_str)
            .map_or_else(|| format!("ex:node{}", idx + 1), ToOwned::to_owned);
        for (k, v) in obj {
            if k == "@context" || k == "@id" {
                continue;
            }
            let pred = if k == "@type" {
                "rdf:type".to_owned()
            } else if k.contains(':') {
                k.clone()
            } else {
                format!("schema:{k}")
            };
            push_jsonld_value(&subj, &pred, v, &mut doc.triples);
        }
    }

    reconstruct_citations_from_triples(&mut doc);
    Ok(doc)
}

fn push_jsonld_value(subj: &str, pred: &str, v: &JsonValue, triples: &mut Vec<RdfTriple>) {
    if triples.len() >= MAX_ACAD_ITEMS {
        return;
    }
    match v {
        JsonValue::String(s) => {
            let is_iri = pred == "rdf:type" || s.starts_with("http://") || s.starts_with("https://") || s.starts_with("ex:");
            triples.push(RdfTriple {
                subject: subj.to_owned(),
                predicate: pred.to_owned(),
                object: s.clone(),
                is_literal: !is_iri,
            });
        }
        JsonValue::Number(n) => {
            triples.push(RdfTriple {
                subject: subj.to_owned(),
                predicate: pred.to_owned(),
                object: n.to_string(),
                is_literal: true,
            });
        }
        JsonValue::Bool(b) => {
            triples.push(RdfTriple {
                subject: subj.to_owned(),
                predicate: pred.to_owned(),
                object: b.to_string(),
                is_literal: true,
            });
        }
        JsonValue::Object(o) => {
            if let Some(id) = o.get("@id").and_then(JsonValue::as_str) {
                triples.push(RdfTriple {
                    subject: subj.to_owned(),
                    predicate: pred.to_owned(),
                    object: id.to_owned(),
                    is_literal: false,
                });
            } else if let Some(val) = o.get("@value").and_then(JsonValue::as_str) {
                triples.push(RdfTriple {
                    subject: subj.to_owned(),
                    predicate: pred.to_owned(),
                    object: val.to_owned(),
                    is_literal: true,
                });
            } else if let Some(name) = o.get("name").and_then(JsonValue::as_str) {
                triples.push(RdfTriple {
                    subject: subj.to_owned(),
                    predicate: pred.to_owned(),
                    object: name.to_owned(),
                    is_literal: true,
                });
            }
        }
        JsonValue::Array(arr) => {
            for item in arr {
                push_jsonld_value(subj, pred, item, triples);
            }
        }
        JsonValue::Null => {}
    }
}

#[expect(clippy::too_many_lines, reason = "GraphML parser handles XML nodes/edges and DOT fallback")]
fn parse_graphml(text: &str) -> AcademicDoc {
    let mut doc = AcademicDoc::new("GraphML");

    // Also accept Graphviz DOT syntax gracefully when routed here.
    if !text.contains("<graphml") && (text.contains("digraph") || text.contains("graph ")) {
        for raw_line in text.lines() {
            let line = raw_line.trim().trim_end_matches(';');
            if let Some((lhs, rhs)) = line.split_once("->").or_else(|| line.split_once("--")) {
                let src = lhs.trim().trim_matches('"').to_owned();
                let tgt_part = rhs.split('[').next().unwrap_or(rhs).trim().trim_matches('"').to_owned();
                let lbl = extract_attr(rhs, "label").unwrap_or_else(|| "cites".to_owned());
                if !src.is_empty() && !tgt_part.is_empty() {
                    ensure_node(&mut doc.graph_nodes, &src, &src, "entity");
                    ensure_node(&mut doc.graph_nodes, &tgt_part, &tgt_part, "entity");
                    doc.graph_edges.push(GraphEdge {
                        source: src.clone(),
                        target: tgt_part.clone(),
                        label: lbl.clone(),
                        weight: 1.0,
                    });
                    doc.triples.push(RdfTriple {
                        subject: format!("ex:{}", sanitize_slug(&src)),
                        predicate: format!("cito:{}", sanitize_slug(&lbl)),
                        object: format!("ex:{}", sanitize_slug(&tgt_part)),
                        is_literal: false,
                    });
                }
            }
        }
        return doc;
    }

    // Parse GraphML <node id="...">...</node> and <edge source="..." target="...">...</edge>
    let mut rest = text;
    while let Some(pos) = rest.find("<node ") {
        rest = &rest[pos..];
        let Some(tag_end) = rest.find('>') else {
            break;
        };
        let open_tag = &rest[..tag_end];
        let self_closing = open_tag.ends_with('/');
        let id = extract_attr(open_tag, "id").unwrap_or_default();
        let inner = if self_closing {
            rest = &rest[tag_end + 1..];
            ""
        } else if let Some(rel_close) = rest[tag_end + 1..].find("</node>") {
            let content = &rest[tag_end + 1..tag_end + 1 + rel_close];
            rest = &rest[tag_end + 1 + rel_close + "</node>".len()..];
            content
        } else {
            rest = &rest[tag_end + 1..];
            ""
        };
        if id.is_empty() {
            continue;
        }
        let data_map = parse_graphml_data_tags(inner);
        let label = data_map
            .get("label")
            .or_else(|| data_map.get("title"))
            .cloned()
            .unwrap_or_else(|| id.clone());
        let kind = data_map
            .get("kind")
            .or_else(|| data_map.get("type"))
            .cloned()
            .unwrap_or_else(|| "paper".to_owned());
        if doc.graph_nodes.len() < MAX_ACAD_ITEMS {
            doc.graph_nodes.push(GraphNode {
                id: id.clone(),
                label: label.clone(),
                kind: kind.clone(),
            });
        }
        if kind.eq_ignore_ascii_case("paper") || kind.eq_ignore_ascii_case("article") {
            let mut cit = Citation {
                key: id.clone(),
                entry_type: "article".to_owned(),
                title: label.clone(),
                year: data_map.get("year").and_then(|y| extract_year(y)),
                doi: data_map.get("doi").cloned(),
                venue: data_map.get("venue").cloned(),
                ..Citation::default()
            };
            if let Some(a) = data_map.get("author") {
                for part in a.split(';') {
                    let s = part.trim();
                    if !s.is_empty() {
                        cit.authors.push(s.to_owned());
                    }
                }
            }
            if doc.citations.len() < MAX_ACAD_ITEMS {
                doc.citations.push(cit);
            }
        }
        doc.triples.push(RdfTriple {
            subject: format!("ex:{}", sanitize_slug(&id)),
            predicate: "rdfs:label".to_owned(),
            object: label,
            is_literal: true,
        });
    }

    let mut edge_rest = text;
    while let Some(pos) = edge_rest.find("<edge ") {
        edge_rest = &edge_rest[pos..];
        let Some(tag_end) = edge_rest.find('>') else {
            break;
        };
        let open_tag = &edge_rest[..tag_end];
        let self_closing = open_tag.ends_with('/');
        let source = extract_attr(open_tag, "source").unwrap_or_default();
        let target = extract_attr(open_tag, "target").unwrap_or_default();
        let inner = if self_closing {
            edge_rest = &edge_rest[tag_end + 1..];
            ""
        } else if let Some(rel_close) = edge_rest[tag_end + 1..].find("</edge>") {
            let content = &edge_rest[tag_end + 1..tag_end + 1 + rel_close];
            edge_rest = &edge_rest[tag_end + 1 + rel_close + "</edge>".len()..];
            content
        } else {
            edge_rest = &edge_rest[tag_end + 1..];
            ""
        };
        if source.is_empty() || target.is_empty() {
            continue;
        }
        let data_map = parse_graphml_data_tags(inner);
        let label = data_map
            .get("label")
            .or_else(|| data_map.get("relation"))
            .cloned()
            .unwrap_or_else(|| "cites".to_owned());
        let weight = data_map
            .get("weight")
            .and_then(|w| w.parse::<f64>().ok())
            .unwrap_or(1.0);
        if doc.graph_edges.len() < MAX_ACAD_ITEMS {
            doc.graph_edges.push(GraphEdge {
                source: source.clone(),
                target: target.clone(),
                label: label.clone(),
                weight,
            });
        }
        doc.triples.push(RdfTriple {
            subject: format!("ex:{}", sanitize_slug(&source)),
            predicate: format!("cito:{}", sanitize_slug(&label)),
            object: format!("ex:{}", sanitize_slug(&target)),
            is_literal: false,
        });
    }

    doc
}

fn parse_graphml_data_tags(inner: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut rest = inner;
    while let Some(pos) = rest.find("<data ") {
        rest = &rest[pos..];
        let Some(tag_end) = rest.find('>') else {
            break;
        };
        let open = &rest[..tag_end];
        let key = extract_attr(open, "key").unwrap_or_default();
        if let Some(rel_close) = rest[tag_end + 1..].find("</data>") {
            let val = xml_unescape(rest[tag_end + 1..tag_end + 1 + rel_close].trim());
            if !key.is_empty() && !val.is_empty() {
                map.insert(key, val);
            }
            rest = &rest[tag_end + 1 + rel_close + "</data>".len()..];
        } else {
            break;
        }
    }
    map
}

fn reconstruct_citations_from_triples(doc: &mut AcademicDoc) {
    let mut by_subj: BTreeMap<String, Vec<&RdfTriple>> = BTreeMap::new();
    for t in &doc.triples {
        by_subj.entry(t.subject.clone()).or_default().push(t);
    }
    for (subj, list) in by_subj {
        let local_key = subj.rsplit([':', '/']).next().unwrap_or(&subj);
        if local_key.starts_with("author_") || local_key.starts_with("venue_") {
            continue;
        }
        let mut cit = Citation {
            key: local_key.to_owned(),
            entry_type: "article".to_owned(),
            ..Citation::default()
        };
        let mut looks_scholarly = false;
        let mut is_non_paper = false;
        for t in list {
            let pl = t.predicate.to_ascii_lowercase();
            if pl.ends_with("type") {
                if t.object.contains("Person") || t.object.contains("Organization") {
                    is_non_paper = true;
                } else if t.object.contains("ScholarlyArticle")
                    || t.object.contains("Article")
                    || t.object.contains("Book")
                    || t.object.contains("Publication")
                {
                    looks_scholarly = true;
                    if t.object.contains("Book") {
                        "book".clone_into(&mut cit.entry_type);
                    }
                }
            } else if pl.ends_with("title") || pl.ends_with("name") || pl.ends_with("label") {
                if cit.title.is_empty() {
                    cit.title.clone_from(&t.object);
                }
                looks_scholarly = true;
            } else if pl.ends_with("author") || pl.ends_with("creator") {
                cit.authors.push(t.object.clone());
                looks_scholarly = true;
            } else if pl.ends_with("datepublished") || pl.ends_with("issued") || pl.ends_with("year")
            {
                cit.year = extract_year(&t.object);
            } else if pl.ends_with("doi") || pl.ends_with("identifier") {
                if t.object.contains("10.") {
                    cit.doi = Some(t.object.clone());
                } else if t.object.contains("0000-") {
                    cit.orcid = Some(t.object.clone());
                }
            } else if pl.ends_with("isbn") {
                cit.isbn = Some(t.object.clone());
            } else if pl.ends_with("issn") {
                cit.issn = Some(t.object.clone());
            } else if pl.ends_with("orcid") {
                cit.orcid = Some(t.object.clone());
            } else if pl.ends_with("ispartof") || pl.ends_with("venue") || pl.ends_with("publisher")
            {
                cit.venue = Some(t.object.clone());
            }
        }
        if looks_scholarly
            && !is_non_paper
            && !cit.title.is_empty()
            && doc.citations.len() < MAX_ACAD_ITEMS
        {
            doc.citations.push(cit);
        }
    }
}

/// Ensures `triples`, `graph_nodes`, and `graph_edges` are populated from `citations` and `sections`
/// when parsing bibliography/manuscript formats, so any source can convert to Turtle/JSON-LD/GraphML/SVG.
#[expect(clippy::too_many_lines, reason = "projects citations, authors, venues, and manuscript links into RDF and graph models")]
fn synthesize_graph_if_empty(doc: &mut AcademicDoc) {
    if doc.triples.is_empty() && !doc.citations.is_empty() {
        for c in &doc.citations {
            let subj = format!("ex:{}", sanitize_slug(&c.key));
            doc.triples.push(RdfTriple {
                subject: subj.clone(),
                predicate: "rdf:type".to_owned(),
                object: "schema:ScholarlyArticle".to_owned(),
                is_literal: false,
            });
            doc.triples.push(RdfTriple {
                subject: subj.clone(),
                predicate: "dc:title".to_owned(),
                object: c.title.clone(),
                is_literal: true,
            });
            for a in &c.authors {
                doc.triples.push(RdfTriple {
                    subject: subj.clone(),
                    predicate: "dc:creator".to_owned(),
                    object: a.clone(),
                    is_literal: true,
                });
            }
            if let Some(y) = c.year {
                doc.triples.push(RdfTriple {
                    subject: subj.clone(),
                    predicate: "schema:datePublished".to_owned(),
                    object: y.to_string(),
                    is_literal: true,
                });
            }
            if let Some(v) = &c.venue {
                doc.triples.push(RdfTriple {
                    subject: subj.clone(),
                    predicate: "schema:isPartOf".to_owned(),
                    object: v.clone(),
                    is_literal: true,
                });
            }
            if let Some(d) = &c.doi {
                doc.triples.push(RdfTriple {
                    subject: subj.clone(),
                    predicate: "schema:identifier".to_owned(),
                    object: d.clone(),
                    is_literal: true,
                });
            }
        }
        for sec in &doc.sections {
            let doc_subj = format!(
                "ex:{}",
                sanitize_slug(doc.title.as_deref().unwrap_or("manuscript"))
            );
            for ck in &sec.citations_used {
                doc.triples.push(RdfTriple {
                    subject: doc_subj.clone(),
                    predicate: "cito:cites".to_owned(),
                    object: format!("ex:{}", sanitize_slug(ck)),
                    is_literal: false,
                });
            }
        }
    }

    if doc.graph_nodes.is_empty() {
        if doc.citations.is_empty() {
            for t in &doc.triples {
                ensure_node(&mut doc.graph_nodes, &t.subject, &t.subject, "entity");
                if !t.is_literal {
                    ensure_node(&mut doc.graph_nodes, &t.object, &t.object, "entity");
                    doc.graph_edges.push(GraphEdge {
                        source: t.subject.clone(),
                        target: t.object.clone(),
                        label: t.predicate.clone(),
                        weight: 1.0,
                    });
                }
            }
        } else {
            for c in &doc.citations {
                ensure_node(&mut doc.graph_nodes, &c.key, &c.title, "paper");
                for a in &c.authors {
                    let aid = format!("author_{}", sanitize_slug(a));
                    ensure_node(&mut doc.graph_nodes, &aid, a, "author");
                    doc.graph_edges.push(GraphEdge {
                        source: aid,
                        target: c.key.clone(),
                        label: "authored".to_owned(),
                        weight: 1.0,
                    });
                }
                if let Some(v) = &c.venue {
                    let vid = format!("venue_{}", sanitize_slug(v));
                    ensure_node(&mut doc.graph_nodes, &vid, v, "venue");
                    doc.graph_edges.push(GraphEdge {
                        source: c.key.clone(),
                        target: vid,
                        label: "published_in".to_owned(),
                        weight: 1.0,
                    });
                }
            }
            for sec in &doc.sections {
                let m_id = sanitize_slug(doc.title.as_deref().unwrap_or("manuscript"));
                ensure_node(
                    &mut doc.graph_nodes,
                    &m_id,
                    doc.title.as_deref().unwrap_or("Manuscript"),
                    "paper",
                );
                for ck in &sec.citations_used {
                    ensure_node(&mut doc.graph_nodes, ck, ck, "paper");
                    doc.graph_edges.push(GraphEdge {
                        source: m_id.clone(),
                        target: ck.clone(),
                        label: "cites".to_owned(),
                        weight: 1.0,
                    });
                }
            }
            // Also project non-literal RDF relation triples (e.g. cito:cites) onto the graph.
            let known_ids: BTreeSet<String> = doc.graph_nodes.iter().map(|n| n.id.clone()).collect();
            for t in &doc.triples {
                if t.is_literal || t.predicate == "rdf:type" {
                    continue;
                }
                let src_short = t.subject.rsplit([':', '/']).next().unwrap_or(&t.subject);
                let tgt_short = t.object.rsplit([':', '/']).next().unwrap_or(&t.object);
                let src_id = if known_ids.contains(src_short) {
                    src_short
                } else {
                    &t.subject
                };
                let tgt_id = if known_ids.contains(tgt_short) {
                    tgt_short
                } else {
                    &t.object
                };
                ensure_node(&mut doc.graph_nodes, src_id, src_id, "entity");
                ensure_node(&mut doc.graph_nodes, tgt_id, tgt_id, "entity");
                let already = doc
                    .graph_edges
                    .iter()
                    .any(|e| e.source == src_id && e.target == tgt_id);
                if !already && doc.graph_edges.len() < MAX_ACAD_ITEMS {
                    doc.graph_edges.push(GraphEdge {
                        source: src_id.to_owned(),
                        target: tgt_id.to_owned(),
                        label: t.predicate.clone(),
                        weight: 1.0,
                    });
                }
            }
        }
    }
}

fn ensure_node(nodes: &mut Vec<GraphNode>, id: &str, label: &str, kind: &str) {
    if nodes.len() >= MAX_ACAD_ITEMS {
        return;
    }
    if !nodes.iter().any(|n| n.id == id) {
        nodes.push(GraphNode {
            id: id.to_owned(),
            label: label.to_owned(),
            kind: kind.to_owned(),
        });
    }
}

// ---------------------------------------------------------------------------
// 8 Structural Academic & Knowledge-Graph Operations
// ---------------------------------------------------------------------------

fn citation_identity_key(c: &Citation) -> String {
    if let Some(d) = &c.doi {
        let norm = strip_doi_prefix(d).to_ascii_lowercase();
        if !norm.is_empty() {
            return format!("doi:{norm}");
        }
    }
    format!(
        "title:{}|{}",
        c.title.trim().to_ascii_lowercase(),
        c.year.unwrap_or(0)
    )
}

fn apply_dedupe(doc: &mut AcademicDoc) -> usize {
    let mut removed = 0usize;

    let mut seen_c = BTreeSet::new();
    let before_c = doc.citations.len();
    doc.citations.retain(|c| seen_c.insert(citation_identity_key(c)));
    removed += before_c.saturating_sub(doc.citations.len());

    let mut seen_t = BTreeSet::new();
    let before_t = doc.triples.len();
    doc.triples.retain(|t| seen_t.insert(t.clone()));
    removed += before_t.saturating_sub(doc.triples.len());

    let mut seen_e = BTreeSet::new();
    let before_e = doc.graph_edges.len();
    doc.graph_edges
        .retain(|e| seen_e.insert((e.source.clone(), e.target.clone(), e.label.clone())));
    removed += before_e.saturating_sub(doc.graph_edges.len());

    let mut seen_n = BTreeSet::new();
    let before_n = doc.graph_nodes.len();
    doc.graph_nodes.retain(|n| seen_n.insert(n.id.clone()));
    removed += before_n.saturating_sub(doc.graph_nodes.len());

    removed
}

fn apply_normalize(doc: &mut AcademicDoc) -> usize {
    let mut changed = 0usize;
    for (idx, c) in doc.citations.iter_mut().enumerate() {
        let slug_key = sanitize_slug(&c.key);
        let new_key = if slug_key.is_empty() {
            synthesize_citation_key(c, idx)
        } else {
            slug_key
        };
        if new_key != c.key {
            c.key = new_key;
            changed += 1;
        }
        let lower_ty = c.entry_type.trim().to_ascii_lowercase();
        if lower_ty != c.entry_type {
            c.entry_type = lower_ty;
            changed += 1;
        }
        let trimmed_title = collapse_ws(&c.title);
        if trimmed_title != c.title {
            c.title = trimmed_title;
            changed += 1;
        }
        if let Some(d) = &c.doi {
            let norm = strip_doi_prefix(d).to_owned();
            if norm != *d {
                c.doi = Some(norm);
                changed += 1;
            }
        }
        if let Some(o) = &c.orcid {
            let norm = o
                .trim()
                .strip_prefix("https://orcid.org/")
                .or_else(|| o.trim().strip_prefix("http://orcid.org/"))
                .unwrap_or(o.trim())
                .to_ascii_uppercase();
            if norm != *o {
                c.orcid = Some(norm);
                changed += 1;
            }
        }
        for a in &mut c.authors {
            let norm = normalize_author_name(a);
            if norm != *a {
                *a = norm;
                changed += 1;
            }
        }
        let mut kw_set: BTreeSet<String> = BTreeSet::new();
        let before_kw = c.keywords.len();
        c.keywords.retain(|k| {
            let lc = k.trim().to_ascii_lowercase();
            !lc.is_empty() && kw_set.insert(lc)
        });
        if c.keywords.len() != before_kw {
            changed += 1;
        }
    }
    doc.prefixes.sort_by(|a, b| a.0.cmp(&b.0));
    doc.prefixes.dedup_by(|a, b| a.0 == b.0);
    changed
}

fn normalize_author_name(raw: &str) -> String {
    let s = collapse_ws(raw);
    if s.contains(',') {
        s
    } else {
        let parts: Vec<&str> = s.split_whitespace().collect();
        if parts.len() >= 2 {
            let last = parts[parts.len() - 1];
            let first = parts[..parts.len() - 1].join(" ");
            format!("{last}, {first}")
        } else {
            s
        }
    }
}

fn apply_strip_drafts(doc: &mut AcademicDoc) -> usize {
    let mut removed = doc.comments_count;
    doc.comments_count = 0;

    let before_secs = doc.sections.len();
    doc.sections.retain(|s| !s.is_draft);
    removed += before_secs.saturating_sub(doc.sections.len());

    for sec in &mut doc.sections {
        let cleaned = strip_draft_macros(&sec.body);
        if cleaned != sec.body {
            removed += 1;
            sec.body = cleaned;
        }
    }
    if let Some(abs) = &mut doc.abstract_text {
        let cleaned = strip_draft_macros(abs);
        if cleaned != *abs {
            removed += 1;
            *abs = cleaned;
        }
    }
    removed += doc.draft_markers_count;
    doc.draft_markers_count = 0;
    removed
}

fn strip_draft_macros(input: &str) -> String {
    let mut s = input.to_owned();
    for macro_name in ["\\todo{", "\\fixme{", "\\draft{"] {
        while let Some(start) = s.find(macro_name) {
            let mut depth = 1usize;
            let mut end = start + macro_name.len();
            let bytes = s.as_bytes();
            while end < bytes.len() && depth > 0 {
                if bytes[end] == b'{' {
                    depth += 1;
                } else if bytes[end] == b'}' {
                    depth -= 1;
                }
                end += 1;
            }
            s.replace_range(start..end, "");
        }
    }
    let lines: Vec<&str> = s
        .lines()
        .filter(|l| {
            let t = l.trim();
            !t.starts_with('%') && !t.starts_with("TODO:") && !t.starts_with("FIXME:")
        })
        .collect();
    lines.join("\n")
}

fn apply_filter_year(doc: &mut AcademicDoc, min_year: Option<i32>, max_year: Option<i32>) {
    doc.citations.retain(|c| {
        let Some(y) = c.year else {
            return min_year.is_none() && max_year.is_none();
        };
        if let Some(min) = min_year
            && y < min
        {
            return false;
        }
        if let Some(max) = max_year
            && y > max
        {
            return false;
        }
        true
    });
    rebuild_graph_from_citations_if_bib(doc);
}

fn apply_filter_type(doc: &mut AcademicDoc, query: &str) {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return;
    }
    if doc.citations.is_empty() {
        doc.triples.retain(|t| {
            t.predicate.to_ascii_lowercase().contains(&q)
                || t.object.to_ascii_lowercase().contains(&q)
        });
        doc.graph_edges
            .retain(|e| e.label.to_ascii_lowercase().contains(&q));
    } else {
        doc.citations
            .retain(|c| c.entry_type.to_ascii_lowercase().contains(&q));
        rebuild_graph_from_citations_if_bib(doc);
    }
}

fn rebuild_graph_from_citations_if_bib(doc: &mut AcademicDoc) {
    if matches!(
        doc.acad_kind.as_str(),
        "BibTeX" | "RIS" | "CSL-JSON" | "EndNote"
    ) {
        doc.triples.clear();
        doc.graph_nodes.clear();
        doc.graph_edges.clear();
        synthesize_graph_if_empty(doc);
    }
}

fn apply_sort(doc: &mut AcademicDoc, by: &str, descending: bool) {
    match by.to_ascii_lowercase().as_str() {
        "year" | "date" => {
            doc.citations.sort_by_key(|a| a.year.unwrap_or(0));
        }
        "author" => {
            doc.citations.sort_by(|a, b| {
                let fa = a.authors.first().map_or("", String::as_str);
                let fb = b.authors.first().map_or("", String::as_str);
                fa.to_ascii_lowercase().cmp(&fb.to_ascii_lowercase())
            });
        }
        "title" => {
            doc.citations.sort_by_key(|a| a.title.to_ascii_lowercase());
        }
        _ => {
            doc.citations.sort_by_key(|a| a.key.to_ascii_lowercase());
        }
    }
    doc.triples.sort();
    doc.graph_edges
        .sort_by(|a, b| (&a.source, &a.target, &a.label).cmp(&(&b.source, &b.target, &b.label)));
    if descending {
        doc.citations.reverse();
        doc.triples.reverse();
        doc.graph_edges.reverse();
    }
}

fn apply_redact_authors(doc: &mut AcademicDoc) -> usize {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    let mut counter = 0usize;
    let mut masked = 0usize;

    let mut mask_name = |name: &str| -> String {
        let key = name.trim().to_ascii_lowercase();
        if let Some(existing) = map.get(&key) {
            return existing.clone();
        }
        counter += 1;
        let anon = format!("Anonymous Author {counter}");
        map.insert(key, anon.clone());
        anon
    };

    for a in &mut doc.authors {
        *a = mask_name(a);
        masked += 1;
    }
    let mut key_map: BTreeMap<String, String> = BTreeMap::new();
    for (idx, c) in doc.citations.iter_mut().enumerate() {
        let anon_key = format!("anon_ref_{}", idx + 1);
        key_map.insert(c.key.clone(), anon_key.clone());
        key_map.insert(format!("ex:{}", sanitize_slug(&c.key)), format!("ex:{anon_key}"));
        c.key = anon_key;
        for a in &mut c.authors {
            *a = mask_name(a);
            masked += 1;
        }
        if c.orcid.is_some() {
            c.orcid = Some("0000-0000-0000-0001".to_owned());
            masked += 1;
        }
    }
    for sec in &mut doc.sections {
        for ck in &mut sec.citations_used {
            if let Some(nk) = key_map.get(ck) {
                nk.clone_into(ck);
            }
        }
    }
    for t in &mut doc.triples {
        let subj_local = t.subject.rsplit([':', '/']).next().unwrap_or(&t.subject);
        let is_author_subj = subj_local.starts_with("author_");
        if is_author_subj {
            let anon_subj = if let Some(existing) = key_map.get(&t.subject) {
                existing.clone()
            } else {
                let anon = mask_name(subj_local);
                let next_id = format!("ex:author_{}", sanitize_slug(&anon));
                key_map.insert(t.subject.clone(), next_id.clone());
                next_id
            };
            t.subject = anon_subj;
        } else if let Some(ns) = key_map.get(&t.subject) {
            ns.clone_into(&mut t.subject);
        }
        if !t.is_literal
            && let Some(no) = key_map.get(&t.object)
        {
            no.clone_into(&mut t.object);
        }
        let pl = t.predicate.to_ascii_lowercase();
        if pl.ends_with("creator")
            || pl.ends_with("author")
            || (is_author_subj && (pl.ends_with("label") || pl.ends_with("name")))
        {
            t.object = mask_name(&t.object);
            masked += 1;
        } else if pl.ends_with("orcid") {
            "0000-0000-0000-0001".clone_into(&mut t.object);
            masked += 1;
        }
    }
    for n in &mut doc.graph_nodes {
        if let Some(nk) = key_map.get(&n.id) {
            nk.clone_into(&mut n.id);
        }
        if n.kind.eq_ignore_ascii_case("author") {
            let anon = mask_name(&n.label);
            let old_id = n.id.clone();
            let new_id = format!("author_{}", sanitize_slug(&anon));
            key_map.insert(old_id, new_id.clone());
            n.id = new_id;
            n.label = anon;
            masked += 1;
        }
    }
    for e in &mut doc.graph_edges {
        if let Some(ns) = key_map.get(&e.source) {
            ns.clone_into(&mut e.source);
        }
        if let Some(nt) = key_map.get(&e.target) {
            nt.clone_into(&mut e.target);
        }
    }
    masked
}

fn apply_compact_graph(doc: &mut AcademicDoc) -> usize {
    let mut pruned = 0usize;
    let before_e = doc.graph_edges.len();
    // Drop self-loops and duplicate parallel edges
    let mut seen_edges = BTreeSet::new();
    doc.graph_edges.retain(|e| {
        e.source != e.target
            && seen_edges.insert((e.source.clone(), e.target.clone(), e.label.clone()))
    });
    pruned += before_e.saturating_sub(doc.graph_edges.len());

    // Prune isolated orphan nodes when edges exist, tracking pruned IDs for triple cleanup
    let mut pruned_ids: BTreeSet<String> = BTreeSet::new();
    if !doc.graph_edges.is_empty() {
        let mut connected: BTreeSet<String> = BTreeSet::new();
        for e in &doc.graph_edges {
            connected.insert(e.source.clone());
            connected.insert(e.target.clone());
        }
        let before_n = doc.graph_nodes.len();
        for n in &doc.graph_nodes {
            if !connected.contains(&n.id) {
                pruned_ids.insert(n.id.clone());
                pruned_ids.insert(format!("ex:{}", sanitize_slug(&n.id)));
            }
        }
        doc.graph_nodes.retain(|n| connected.contains(&n.id));
        pruned += before_n.saturating_sub(doc.graph_nodes.len());
    }

    // Drop self-loop triples, orphan-node triples, duplicates, and prune unused RDF prefixes
    let before_t = doc.triples.len();
    let mut seen_t = BTreeSet::new();
    doc.triples.retain(|t| {
        let is_self_loop = !t.is_literal && t.subject == t.object;
        let refs_pruned = pruned_ids.contains(&t.subject)
            || (!t.is_literal && pruned_ids.contains(&t.object));
        !is_self_loop && !refs_pruned && seen_t.insert(t.clone())
    });
    pruned += before_t.saturating_sub(doc.triples.len());

    if !doc.triples.is_empty() {
        let before_p = doc.prefixes.len();
        doc.prefixes.retain(|(pfx, _)| {
            let needle = format!("{pfx}:");
            doc.triples.iter().any(|t| {
                t.subject.starts_with(&needle)
                    || t.predicate.starts_with(&needle)
                    || (!t.is_literal && t.object.starts_with(&needle))
            })
        });
        pruned += before_p.saturating_sub(doc.prefixes.len());
    }
    pruned
}

fn apply_format_style(doc: &mut AcademicDoc, style: &str) -> String {
    let norm = match style.trim().to_ascii_lowercase().as_str() {
        "ieee" => "ieee",
        "chicago" => "chicago",
        _ => "apa",
    };
    doc.citation_style = Some(norm.to_owned());
    norm.to_owned()
}

fn apply_prune_broken_cites(doc: &mut AcademicDoc) -> usize {
    let defined_keys: BTreeSet<String> = doc.citations.iter().map(|c| c.key.clone()).collect();
    let mut pruned = 0usize;
    for sec in &mut doc.sections {
        let before = sec.citations_used.len();
        sec.citations_used.retain(|k| defined_keys.contains(k));
        pruned += before.saturating_sub(sec.citations_used.len());
        sec.body = prune_broken_cite_tokens(&sec.body, &defined_keys);
    }
    pruned
}

fn prune_broken_cite_tokens(body: &str, defined: &BTreeSet<String>) -> String {
    let mut s = body.to_owned();
    for pat in ["\\cite{", "\\citep{", "\\citet{", "\\autocite{"] {
        let mut out = String::with_capacity(s.len());
        let mut rest = s.as_str();
        while let Some(pos) = rest.find(pat) {
            out.push_str(&rest[..pos]);
            let after = &rest[pos + pat.len()..];
            if let Some(end) = after.find('}') {
                let kept: Vec<&str> = after[..end]
                    .split(',')
                    .map(str::trim)
                    .filter(|k| !k.is_empty() && defined.contains(*k))
                    .collect();
                if !kept.is_empty() {
                    out.push_str(pat);
                    out.push_str(&kept.join(","));
                    out.push('}');
                }
                rest = &after[end + 1..];
            } else {
                out.push_str(pat);
                rest = after;
                break;
            }
        }
        out.push_str(rest);
        s = out;
    }
    // Also prune Org-mode `[cite:@broken]` blocks.
    let mut org_out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(pos) = rest.find("[cite:") {
        org_out.push_str(&rest[..pos]);
        let after = &rest[pos + 6..];
        if let Some(end) = after.find(']') {
            let kept: Vec<String> = after[..end]
                .split(';')
                .filter_map(|part| {
                    let at = part.find('@')?;
                    let k = part[at + 1..].split_whitespace().next().unwrap_or("").trim();
                    if defined.contains(k) {
                        Some(format!("@{k}"))
                    } else {
                        None
                    }
                })
                .collect();
            if !kept.is_empty() {
                org_out.push_str("[cite:");
                org_out.push_str(&kept.join(";"));
                org_out.push(']');
            }
            rest = &after[end + 1..];
        } else {
            org_out.push_str("[cite:");
            rest = after;
            break;
        }
    }
    org_out.push_str(rest);
    org_out
}

fn compute_graph_analytics(doc: &AcademicDoc) -> (usize, Vec<(String, usize)>) {
    let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut labels: BTreeMap<String, String> = BTreeMap::new();
    for n in &doc.graph_nodes {
        adj.entry(n.id.clone()).or_default();
        labels.insert(n.id.clone(), n.label.clone());
    }
    let mut deg: BTreeMap<String, usize> = BTreeMap::new();
    for e in &doc.graph_edges {
        adj.entry(e.source.clone()).or_default().insert(e.target.clone());
        adj.entry(e.target.clone()).or_default().insert(e.source.clone());
        *deg.entry(e.source.clone()).or_insert(0) += 1;
        *deg.entry(e.target.clone()).or_insert(0) += 1;
    }

    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut components = 0usize;
    for node_id in adj.keys() {
        if visited.contains(node_id) {
            continue;
        }
        components += 1;
        let mut stack = vec![node_id.clone()];
        while let Some(cur) = stack.pop() {
            if !visited.insert(cur.clone()) {
                continue;
            }
            if let Some(neighbors) = adj.get(&cur) {
                for nb in neighbors {
                    if !visited.contains(nb) {
                        stack.push(nb.clone());
                    }
                }
            }
        }
    }

    let mut hubs: Vec<(String, usize)> = deg
        .into_iter()
        .map(|(id, d)| {
            let lbl = labels.get(&id).cloned().unwrap_or(id);
            (truncate_str(&lbl, 28), d)
        })
        .collect();
    hubs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    hubs.truncate(6);
    (components, hubs)
}

// ---------------------------------------------------------------------------
// Inspection & Validation Diagnostics
// ---------------------------------------------------------------------------

#[expect(clippy::too_many_lines, reason = "computes citation statistics, checksum diagnostics, and preview records")]
pub(crate) fn build_academic_info(doc: &AcademicDoc) -> AcademicInfo {
    let mut unique_authors: BTreeSet<String> = BTreeSet::new();
    for a in &doc.authors {
        unique_authors.insert(a.to_ascii_lowercase());
    }
    let mut year_min: Option<i32> = None;
    let mut year_max: Option<i32> = None;
    let mut doi_count = 0usize;
    let mut missing_doi_count = 0usize;
    let mut validation_warnings = Vec::new();
    let mut entry_type_set: BTreeSet<String> = BTreeSet::new();
    let mut defined_keys: BTreeSet<String> = BTreeSet::new();
    let mut preview_items = Vec::new();

    for c in &doc.citations {
        defined_keys.insert(c.key.clone());
        if !c.entry_type.is_empty() {
            entry_type_set.insert(c.entry_type.clone());
        }
        for a in &c.authors {
            unique_authors.insert(a.to_ascii_lowercase());
        }
        if let Some(y) = c.year {
            year_min = Some(year_min.map_or(y, |m| m.min(y)));
            year_max = Some(year_max.map_or(y, |m| m.max(y)));
        }
        if let Some(d) = &c.doi {
            doi_count += 1;
            if !is_valid_doi(d) && validation_warnings.len() < 16 {
                validation_warnings.push(format!("invalid DOI syntax on '{}': {d}", c.key));
            }
        } else {
            missing_doi_count += 1;
        }
        if let Some(o) = &c.orcid
            && !is_valid_orcid(o)
            && validation_warnings.len() < 16
        {
            validation_warnings.push(format!("invalid ORCID MOD 11-2 check digit on '{}': {o}", c.key));
        }
        if let Some(isbn) = &c.isbn
            && !is_valid_isbn(isbn)
            && validation_warnings.len() < 16
        {
            validation_warnings.push(format!("invalid ISBN checksum on '{}': {isbn}", c.key));
        }
        if let Some(issn) = &c.issn
            && !is_valid_issn(issn)
            && validation_warnings.len() < 16
        {
            validation_warnings.push(format!("invalid ISSN checksum on '{}': {issn}", c.key));
        }

        if preview_items.len() < 24 {
            preview_items.push(AcademicItemPreview {
                key: c.key.clone(),
                entry_type: c.entry_type.clone(),
                title: truncate_str(&c.title, 60),
                authors: c.authors.first().cloned().unwrap_or_default(),
                year: c.year,
                doi: c.doi.clone(),
            });
        }
    }

    // Check for unresolved \cite{key} / [cite:@key] references
    let mut broken_citations = Vec::new();
    for sec in &doc.sections {
        for ck in &sec.citations_used {
            if !defined_keys.contains(ck) && !broken_citations.contains(ck) {
                broken_citations.push(ck.clone());
            }
        }
    }

    // If pure RDF/GraphML with no citations, populate preview_items from triples/nodes
    if preview_items.is_empty() {
        for t in doc.triples.iter().take(24) {
            preview_items.push(AcademicItemPreview {
                key: t.subject.clone(),
                entry_type: t.predicate.clone(),
                title: truncate_str(&t.object, 60),
                authors: String::new(),
                year: None,
                doi: None,
            });
        }
    }

    let (connected_components, top_hubs) = compute_graph_analytics(doc);

    AcademicInfo {
        acad_kind: doc.acad_kind.clone(),
        title: doc.title.clone(),
        citation_count: doc.citations.len(),
        unique_authors: unique_authors.len(),
        section_count: doc.sections.len(),
        triple_count: doc.triples.len(),
        node_count: doc.graph_nodes.len(),
        edge_count: doc.graph_edges.len(),
        year_min,
        year_max,
        doi_count,
        missing_doi_count,
        broken_citations,
        draft_markers: doc.draft_markers_count,
        comments_count: doc.comments_count,
        validation_warnings,
        entry_types: entry_type_set.into_iter().collect(),
        connected_components,
        top_hubs,
        preview_items,
    }
}

// ---------------------------------------------------------------------------
// Encoders Across All 9 Formats + JSON, CSV, Markdown, HTML, SVG, PNG
// ---------------------------------------------------------------------------

fn encode_academic(doc: &AcademicDoc, target: Format) -> Result<Vec<u8>> {
    let info = build_academic_info(doc);
    match target {
        Format::Bibtex => Ok(encode_bibtex(doc)),
        Format::Ris => Ok(encode_ris(doc)),
        Format::CslJson => Ok(encode_csl_json(doc)),
        Format::Endnote => Ok(encode_endnote(doc)),
        Format::Latex => Ok(encode_latex(doc)),
        Format::OrgMode => Ok(encode_org(doc)),
        Format::Turtle => Ok(encode_turtle(doc)),
        Format::JsonLd => Ok(encode_jsonld(doc)),
        Format::Graphml => Ok(encode_graphml(doc)),
        Format::JsonData => Ok(encode_json_report(doc, &info).into_bytes()),
        Format::Csv => Ok(encode_csv_report(doc).into_bytes()),
        Format::Markdown => Ok(encode_markdown_report(doc, &info).into_bytes()),
        Format::Html => Ok(encode_html_report(doc, &info).into_bytes()),
        Format::Svg => Ok(render_academic_svg(doc, &info).into_bytes()),
        Format::Png => {
            let svg = render_academic_svg(doc, &info);
            let res = crate::engines::svg::process(svg.as_bytes(), Format::Png, &[], None)?;
            Ok(res.0)
        }
        _ => Err(Error::UnsupportedConversion {
            from: doc.acad_kind.clone(),
            to: target.to_string(),
        }),
    }
}

fn encode_bibtex(doc: &AcademicDoc) -> Vec<u8> {
    let mut out = String::new();
    for c in &doc.citations {
        let ty = if c.entry_type.is_empty() {
            "misc"
        } else {
            &c.entry_type
        };
        let _ = writeln!(out, "@{ty}{{{},", c.key);
        let _ = writeln!(out, "  title = {{{}}},", c.title);
        if !c.authors.is_empty() {
            let _ = writeln!(out, "  author = {{{}}},", c.authors.join(" and "));
        }
        if let Some(y) = c.year {
            let _ = writeln!(out, "  year = {{{y}}},");
        }
        if let Some(v) = &c.venue {
            let field = if ty == "inproceedings" {
                "booktitle"
            } else if ty == "book" {
                "publisher"
            } else {
                "journal"
            };
            let _ = writeln!(out, "  {field} = {{{v}}},");
        }
        if let Some(v) = &c.volume {
            let _ = writeln!(out, "  volume = {{{v}}},");
        }
        if let Some(i) = &c.issue {
            let _ = writeln!(out, "  number = {{{i}}},");
        }
        if let Some(p) = &c.pages {
            let _ = writeln!(out, "  pages = {{{p}}},");
        }
        if let Some(d) = &c.doi {
            let _ = writeln!(out, "  doi = {{{d}}},");
        }
        if let Some(i) = &c.isbn {
            let _ = writeln!(out, "  isbn = {{{i}}},");
        }
        if let Some(i) = &c.issn {
            let _ = writeln!(out, "  issn = {{{i}}},");
        }
        if let Some(o) = &c.orcid {
            let _ = writeln!(out, "  orcid = {{{o}}},");
        }
        if let Some(u) = &c.url {
            let _ = writeln!(out, "  url = {{{u}}},");
        }
        if let Some(a) = &c.abstract_text {
            let _ = writeln!(out, "  abstract = {{{a}}},");
        }
        if !c.keywords.is_empty() {
            let _ = writeln!(out, "  keywords = {{{}}},", c.keywords.join(", "));
        }
        out.push_str("}\n\n");
    }
    if out.is_empty() {
        out.push_str("% Empty BibTeX bibliography\n");
    }
    out.into_bytes()
}

fn encode_ris(doc: &AcademicDoc) -> Vec<u8> {
    let mut out = String::new();
    for c in &doc.citations {
        let ty = match c.entry_type.as_str() {
            "article" => "JOUR",
            "inproceedings" => "CONF",
            "book" => "BOOK",
            "phdthesis" => "THES",
            "techreport" => "RPRT",
            "dataset" => "DATA",
            _ => "GEN",
        };
        let _ = writeln!(out, "TY  - {ty}");
        let _ = writeln!(out, "ID  - {}", c.key);
        let _ = writeln!(out, "TI  - {}", c.title);
        for a in &c.authors {
            let _ = writeln!(out, "AU  - {a}");
        }
        if let Some(y) = c.year {
            let _ = writeln!(out, "PY  - {y}");
        }
        if let Some(v) = &c.venue {
            let _ = writeln!(out, "JO  - {v}");
        }
        if let Some(v) = &c.volume {
            let _ = writeln!(out, "VL  - {v}");
        }
        if let Some(i) = &c.issue {
            let _ = writeln!(out, "IS  - {i}");
        }
        if let Some(p) = &c.pages {
            if let Some((sp, ep)) = p.split_once('-') {
                let _ = writeln!(out, "SP  - {}", sp.trim());
                let _ = writeln!(out, "EP  - {}", ep.trim());
            } else {
                let _ = writeln!(out, "SP  - {p}");
            }
        }
        if let Some(d) = &c.doi {
            let _ = writeln!(out, "DO  - {d}");
        }
        if let Some(sn) = c.issn.as_deref().or(c.isbn.as_deref()) {
            let _ = writeln!(out, "SN  - {sn}");
        }
        if let Some(u) = &c.url {
            let _ = writeln!(out, "UR  - {u}");
        }
        if let Some(a) = &c.abstract_text {
            let _ = writeln!(out, "AB  - {a}");
        }
        for kw in &c.keywords {
            let _ = writeln!(out, "KW  - {kw}");
        }
        if let Some(o) = &c.orcid {
            let _ = writeln!(out, "N1  - ORCID: {o}");
        }
        out.push_str("ER  - \n\n");
    }
    out.into_bytes()
}

fn encode_csl_json(doc: &AcademicDoc) -> Vec<u8> {
    let arr: Vec<JsonValue> = doc
        .citations
        .iter()
        .map(|c| {
            let mut obj = JsonMap::new();
            obj.insert("id".to_owned(), json!(c.key));
            let csl_type = match c.entry_type.as_str() {
                "article" => "article-journal",
                "inproceedings" => "paper-conference",
                "book" => "book",
                "phdthesis" => "thesis",
                "techreport" => "report",
                "dataset" => "dataset",
                _ => "document",
            };
            obj.insert("type".to_owned(), json!(csl_type));
            obj.insert("title".to_owned(), json!(c.title));
            if !c.authors.is_empty() {
                let authors: Vec<JsonValue> = c
                    .authors
                    .iter()
                    .map(|a| {
                        if let Some((fam, giv)) = a.split_once(',') {
                            json!({"family": fam.trim(), "given": giv.trim()})
                        } else {
                            json!({"literal": a})
                        }
                    })
                    .collect();
                obj.insert("author".to_owned(), JsonValue::Array(authors));
            }
            if let Some(y) = c.year {
                obj.insert("issued".to_owned(), json!({"date-parts": [[y]]}));
            }
            if let Some(v) = &c.venue {
                obj.insert("container-title".to_owned(), json!(v));
            }
            if let Some(v) = &c.volume {
                obj.insert("volume".to_owned(), json!(v));
            }
            if let Some(i) = &c.issue {
                obj.insert("issue".to_owned(), json!(i));
            }
            if let Some(p) = &c.pages {
                obj.insert("page".to_owned(), json!(p));
            }
            if let Some(d) = &c.doi {
                obj.insert("DOI".to_owned(), json!(d));
            }
            if let Some(i) = &c.isbn {
                obj.insert("ISBN".to_owned(), json!(i));
            }
            if let Some(i) = &c.issn {
                obj.insert("ISSN".to_owned(), json!(i));
            }
            if let Some(o) = &c.orcid {
                obj.insert("ORCID".to_owned(), json!(o));
            }
            if let Some(u) = &c.url {
                obj.insert("URL".to_owned(), json!(u));
            }
            if let Some(a) = &c.abstract_text {
                obj.insert("abstract".to_owned(), json!(a));
            }
            if !c.keywords.is_empty() {
                obj.insert("keyword".to_owned(), json!(c.keywords.join(", ")));
            }
            JsonValue::Object(obj)
        })
        .collect();
    serde_json::to_string_pretty(&arr)
        .unwrap_or_else(|_| "[]".to_owned())
        .into_bytes()
}

fn encode_endnote(doc: &AcademicDoc) -> Vec<u8> {
    let mut out = String::new();
    for c in &doc.citations {
        let ty = match c.entry_type.as_str() {
            "article" => "Journal Article",
            "inproceedings" => "Conference Paper",
            "book" => "Book",
            "phdthesis" => "Thesis",
            "techreport" => "Report",
            "dataset" => "Dataset",
            _ => "Generic",
        };
        let _ = writeln!(out, "%0 {ty}");
        let _ = writeln!(out, "%F {}", c.key);
        let _ = writeln!(out, "%T {}", c.title);
        for a in &c.authors {
            let _ = writeln!(out, "%A {a}");
        }
        if let Some(y) = c.year {
            let _ = writeln!(out, "%D {y}");
        }
        if let Some(v) = &c.venue {
            let _ = writeln!(out, "%J {v}");
        }
        if let Some(v) = &c.volume {
            let _ = writeln!(out, "%V {v}");
        }
        if let Some(i) = &c.issue {
            let _ = writeln!(out, "%N {i}");
        }
        if let Some(p) = &c.pages {
            let _ = writeln!(out, "%P {p}");
        }
        if let Some(d) = &c.doi {
            let _ = writeln!(out, "%R {d}");
        }
        if let Some(sn) = c.issn.as_deref().or(c.isbn.as_deref()) {
            let _ = writeln!(out, "%@ {sn}");
        }
        if let Some(u) = &c.url {
            let _ = writeln!(out, "%U {u}");
        }
        if let Some(a) = &c.abstract_text {
            let _ = writeln!(out, "%X {a}");
        }
        if !c.keywords.is_empty() {
            let _ = writeln!(out, "%K {}", c.keywords.join(", "));
        }
        if let Some(o) = &c.orcid {
            let _ = writeln!(out, "%Z ORCID: {o}");
        }
        out.push('\n');
    }
    out.into_bytes()
}

fn encode_latex(doc: &AcademicDoc) -> Vec<u8> {
    let title = doc.title.as_deref().unwrap_or("Bibliography");
    let mut out = String::from("\\documentclass{article}\n");
    let _ = writeln!(out, "\\title{{{title}}}");
    if !doc.authors.is_empty() {
        let _ = writeln!(out, "\\author{{{}}}", doc.authors.join(" \\and "));
    }
    if let Some(d) = &doc.date {
        let _ = writeln!(out, "\\date{{{d}}}");
    }
    out.push_str("\\begin{document}\n\\maketitle\n\n");
    if let Some(abs) = &doc.abstract_text {
        let _ = writeln!(out, "\\begin{{abstract}}\n{abs}\n\\end{{abstract}}\n");
    }
    for sec in &doc.sections {
        let cmd = match sec.level {
            1 => "\\section",
            2 => "\\subsection",
            _ => "\\subsubsection",
        };
        let _ = writeln!(out, "{cmd}{{{}}}", sec.heading);
        if !sec.body.is_empty() {
            let _ = writeln!(out, "{}\n", sec.body);
        }
    }
    if !doc.citations.is_empty() {
        out.push_str("\\begin{thebibliography}{99}\n");
        for c in &doc.citations {
            let auth = if c.authors.is_empty() {
                "Unknown".to_owned()
            } else {
                c.authors.join("; ")
            };
            let yr = c.year.map_or_else(String::new, |y| format!(" ({y})"));
            let doi_str = c
                .doi
                .as_deref()
                .map_or_else(String::new, |d| format!(" doi:{d}"));
            let _ = writeln!(out, "\\bibitem{{{}}} {auth}{yr}. {}.{}", c.key, c.title, doi_str);
        }
        out.push_str("\\end{thebibliography}\n");
    }
    out.push_str("\\end{document}\n");
    out.into_bytes()
}

fn encode_org(doc: &AcademicDoc) -> Vec<u8> {
    let mut out = String::new();
    let title = doc.title.as_deref().unwrap_or("Academic Document");
    let _ = writeln!(out, "#+TITLE: {title}");
    if !doc.authors.is_empty() {
        let _ = writeln!(out, "#+AUTHOR: {}", doc.authors.join(", "));
    }
    if let Some(d) = &doc.date {
        let _ = writeln!(out, "#+DATE: {d}");
    }
    out.push('\n');
    if let Some(abs) = &doc.abstract_text {
        let _ = writeln!(out, "* Abstract\n{abs}\n");
    }
    for sec in &doc.sections {
        let stars = "*".repeat(usize::from(sec.level.clamp(1, 6)));
        let _ = writeln!(out, "{stars} {}", sec.heading);
        if !sec.body.is_empty() {
            let _ = writeln!(out, "{}\n", sec.body);
        }
    }
    if !doc.citations.is_empty() {
        out.push_str("* References\n");
        for c in &doc.citations {
            let auth = c.authors.join("; ");
            let yr = c.year.map_or_else(String::new, |y| format!(" ({y})"));
            let doi_str = c
                .doi
                .as_deref()
                .map_or_else(String::new, |d| format!(" doi:{d}"));
            let _ = writeln!(out, "- [@{}] {auth}{yr}. {}.{}", c.key, c.title, doi_str);
        }
    }
    out.into_bytes()
}

fn encode_turtle(doc: &AcademicDoc) -> Vec<u8> {
    let mut out = String::new();
    for (pfx, iri) in &doc.prefixes {
        let _ = writeln!(out, "@prefix {pfx}: <{iri}> .");
    }
    out.push('\n');
    for t in &doc.triples {
        let obj = if t.is_literal {
            format!("\"{}\"", escape_turtle_literal(&t.object))
        } else {
            format_turtle_term(&t.object)
        };
        let _ = writeln!(
            out,
            "{} {} {} .",
            format_turtle_term(&t.subject),
            format_turtle_term(&t.predicate),
            obj
        );
    }
    out.into_bytes()
}

fn encode_jsonld(doc: &AcademicDoc) -> Vec<u8> {
    let mut ctx = JsonMap::new();
    for (pfx, iri) in &doc.prefixes {
        ctx.insert(pfx.clone(), json!(iri));
    }
    let mut by_subj: BTreeMap<String, JsonMap<String, JsonValue>> = BTreeMap::new();
    for t in &doc.triples {
        let entry = by_subj.entry(t.subject.clone()).or_insert_with(|| {
            let mut m = JsonMap::new();
            m.insert("@id".to_owned(), json!(t.subject));
            m
        });
        let key = if t.predicate == "rdf:type" {
            "@type".to_owned()
        } else {
            t.predicate.clone()
        };
        let val = if t.is_literal || key == "@type" {
            json!(t.object)
        } else {
            json!({"@id": t.object})
        };
        match entry.get_mut(&key) {
            None => {
                entry.insert(key, val);
            }
            Some(JsonValue::Array(arr)) => arr.push(val),
            Some(existing) => {
                let prev = existing.take();
                *existing = JsonValue::Array(vec![prev, val]);
            }
        }
    }
    let graph: Vec<JsonValue> = by_subj.into_values().map(JsonValue::Object).collect();
    let root = json!({
        "@context": JsonValue::Object(ctx),
        "@graph": graph
    });
    serde_json::to_string_pretty(&root)
        .unwrap_or_else(|_| "{}".to_owned())
        .into_bytes()
}

fn encode_graphml(doc: &AcademicDoc) -> Vec<u8> {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<graphml xmlns=\"http://graphml.graphdrawing.org/xmlns\">\n  <key id=\"label\" for=\"all\" attr.name=\"label\" attr.type=\"string\"/>\n  <key id=\"kind\" for=\"node\" attr.name=\"kind\" attr.type=\"string\"/>\n  <key id=\"weight\" for=\"edge\" attr.name=\"weight\" attr.type=\"double\"/>\n  <graph id=\"G\" edgedefault=\"directed\">\n",
    );
    for n in &doc.graph_nodes {
        let _ = writeln!(
            out,
            "    <node id=\"{}\"><data key=\"label\">{}</data><data key=\"kind\">{}</data></node>",
            xml_escape(&n.id),
            xml_escape(&n.label),
            xml_escape(&n.kind)
        );
    }
    for (idx, e) in doc.graph_edges.iter().enumerate() {
        let _ = writeln!(
            out,
            "    <edge id=\"e{idx}\" source=\"{}\" target=\"{}\"><data key=\"label\">{}</data><data key=\"weight\">{:.2}</data></edge>",
            xml_escape(&e.source),
            xml_escape(&e.target),
            xml_escape(&e.label),
            e.weight
        );
    }
    out.push_str("  </graph>\n</graphml>\n");
    out.into_bytes()
}

fn encode_json_report(doc: &AcademicDoc, info: &AcademicInfo) -> String {
    let payload = json!({
        "summary": info,
        "citations": doc.citations.iter().map(|c| json!({
            "key": c.key,
            "type": c.entry_type,
            "title": c.title,
            "authors": c.authors,
            "year": c.year,
            "venue": c.venue,
            "doi": c.doi,
            "isbn": c.isbn,
            "issn": c.issn,
            "orcid": c.orcid,
        })).collect::<Vec<_>>(),
        "triples": doc.triples.iter().take(256).map(|t| json!({
            "subject": t.subject,
            "predicate": t.predicate,
            "object": t.object,
            "is_literal": t.is_literal,
        })).collect::<Vec<_>>(),
    });
    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_owned())
}

fn encode_csv_report(doc: &AcademicDoc) -> String {
    let mut out = String::from("key,type,title,authors,year,venue,doi,orcid\n");
    for c in &doc.citations {
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{},{}",
            csv_cell(&c.key),
            csv_cell(&c.entry_type),
            csv_cell(&c.title),
            csv_cell(&c.authors.join("; ")),
            c.year.map_or_else(String::new, |y| y.to_string()),
            csv_cell(c.venue.as_deref().unwrap_or("")),
            csv_cell(c.doi.as_deref().unwrap_or("")),
            csv_cell(c.orcid.as_deref().unwrap_or("")),
        );
    }
    out
}

fn encode_markdown_report(doc: &AcademicDoc, info: &AcademicInfo) -> String {
    let title = doc.title.as_deref().unwrap_or("Academic & Knowledge Graph Report");
    let mut out = format!("# {title}\n\n");
    let _ = writeln!(
        out,
        "- **Format:** {}\n- **Citations:** {} ({} unique authors, {} with DOI)\n- **Knowledge Graph:** {} triples, {} nodes, {} edges\n- **Draft Markers / Comments:** {} / {}\n",
        info.acad_kind,
        info.citation_count,
        info.unique_authors,
        info.doi_count,
        info.triple_count,
        info.node_count,
        info.edge_count,
        info.draft_markers,
        info.comments_count
    );
    if !info.validation_warnings.is_empty() {
        out.push_str("\n## Validation Warnings\n");
        for w in &info.validation_warnings {
            let _ = writeln!(out, "- {w}");
        }
    }
    if !doc.citations.is_empty() {
        if let Some(style) = &doc.citation_style {
            let _ = writeln!(out, "\n## References ({})\n", style.to_ascii_uppercase());
            for (idx, c) in doc.citations.iter().take(100).enumerate() {
                let _ = writeln!(out, "- {}", format_citation_line(c, idx + 1, style));
            }
        } else {
            out.push_str("\n## Citations\n| Key | Year | Authors | Title | DOI |\n|---|---:|---|---|---|\n");
            for c in doc.citations.iter().take(100) {
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} | {} |",
                    c.key,
                    c.year.map_or_else(|| "-".to_owned(), |y| y.to_string()),
                    c.authors.join("; "),
                    c.title.replace('|', "/"),
                    c.doi.as_deref().unwrap_or("-")
                );
            }
        }
    }
    out
}

fn encode_html_report(doc: &AcademicDoc, info: &AcademicInfo) -> String {
    let svg = render_academic_svg(doc, info);
    let title = doc.title.as_deref().unwrap_or("Academic & Knowledge Graph");
    let mut refs_html = String::new();
    if let Some(style) = &doc.citation_style
        && !doc.citations.is_empty()
    {
        let _ = writeln!(
            refs_html,
            "<h2>References ({})</h2><ol>",
            xml_escape(&style.to_ascii_uppercase())
        );
        for (idx, c) in doc.citations.iter().take(100).enumerate() {
            let _ = writeln!(
                refs_html,
                "<li>{}</li>",
                xml_escape(&format_citation_line(c, idx + 1, style))
            );
        }
        refs_html.push_str("</ol>");
    }
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title><style>body{{font-family:system-ui,sans-serif;background:#0f172a;color:#e2e8f0;margin:24px}}table{{border-collapse:collapse;width:100%;margin-top:16px}}th,td{{border:1px solid #334155;padding:6px 10px;text-align:left;font-size:13px}}</style></head><body><h1>{}</h1>{svg}{refs_html}</body></html>",
        xml_escape(title),
        xml_escape(title)
    )
}

fn format_citation_line(c: &Citation, index: usize, style: &str) -> String {
    let authors = if c.authors.is_empty() {
        "Unknown".to_owned()
    } else {
        c.authors.join(", ")
    };
    let year = c.year.map_or_else(|| "n.d.".to_owned(), |y| y.to_string());
    let venue = c.venue.as_deref().unwrap_or("");
    let doi_part = c
        .doi
        .as_deref()
        .map_or_else(String::new, |d| format!(" https://doi.org/{}", strip_doi_prefix(d)));
    match style {
        "ieee" => {
            let v = if venue.is_empty() {
                String::new()
            } else {
                format!(" {venue},")
            };
            format!("[{index}] {authors}, \"{},\"{v} {year}.{doi_part}", c.title)
        }
        "chicago" => {
            let v = if venue.is_empty() {
                String::new()
            } else {
                format!(" {venue}.")
            };
            format!("{authors}. {year}. \"{}\".{v}{doi_part}", c.title)
        }
        _ => {
            let v = if venue.is_empty() {
                String::new()
            } else {
                format!(" {venue}.")
            };
            format!("{authors} ({year}). {}.{v}{doi_part}", c.title)
        }
    }
}

/// Renders a dark-slate citation & knowledge graph SVG (`#acad-graph`) with node layout,
/// directed relation edges, metrics header, publication-year histogram strip, and `#acad-hubs` inset.
#[expect(clippy::too_many_lines, reason = "renders graph canvas, year histogram, and top-hubs inset in one SVG pass")]
pub(crate) fn render_academic_svg(doc: &AcademicDoc, info: &AcademicInfo) -> String {
    let w = 960.0_f64;
    let h = 560.0_f64;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"960\" height=\"560\" id=\"acad-graph\">\n  <defs><marker id=\"arrow\" viewBox=\"0 0 10 10\" refX=\"10\" refY=\"5\" markerWidth=\"6\" markerHeight=\"6\" orient=\"auto-start-reverse\"><path d=\"M 0 0 L 10 5 L 0 10 z\" fill=\"#64748b\"/></marker></defs>\n  <rect width=\"960\" height=\"560\" rx=\"14\" fill=\"#0f172a\"/>\n"
    );

    let title = doc.title.as_deref().unwrap_or(&info.acad_kind);
    let _ = writeln!(
        svg,
        "  <text x=\"28\" y=\"38\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"20\" font-weight=\"700\">{}</text>",
        xml_escape(&truncate_str(title, 54))
    );
    let _ = writeln!(
        svg,
        "  <text x=\"28\" y=\"60\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"12\">{} citations | {} authors | {} triples | {} nodes | {} edges | {} components | {} warnings</text>",
        info.citation_count,
        info.unique_authors,
        info.triple_count,
        info.node_count,
        info.edge_count,
        info.connected_components,
        info.validation_warnings.len()
    );

    // Circular layout for up to 24 graph nodes on the left/center canvas
    let max_nodes = doc.graph_nodes.len().min(24);
    let cx = 340.0_f64;
    let cy = 305.0_f64;
    let radius = 175.0_f64;
    let mut coords: BTreeMap<String, (f64, f64)> = BTreeMap::new();

    for (idx, n) in doc.graph_nodes.iter().take(max_nodes).enumerate() {
        let angle = (idx as f64 / max_nodes.max(1) as f64) * std::f64::consts::TAU
            - std::f64::consts::FRAC_PI_2;
        let x = cx + radius * angle.cos();
        let y = cy + radius * angle.sin();
        coords.insert(n.id.clone(), (x, y));
    }

    // Draw edges
    for e in doc.graph_edges.iter().take(64) {
        if let (Some(&(x1, y1)), Some(&(x2, y2))) = (coords.get(&e.source), coords.get(&e.target)) {
            let _ = writeln!(
                svg,
                "  <line x1=\"{x1:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" stroke=\"#475569\" stroke-width=\"1.4\" opacity=\"0.85\" marker-end=\"url(#arrow)\"/>"
            );
        }
    }

    // Draw nodes color-coded by kind
    for n in doc.graph_nodes.iter().take(max_nodes) {
        if let Some(&(x, y)) = coords.get(&n.id) {
            let fill = match n.kind.to_ascii_lowercase().as_str() {
                "paper" | "article" => "#38bdf8",
                "author" => "#a78bfa",
                "venue" => "#34d399",
                _ => "#fbbf24",
            };
            let _ = writeln!(
                svg,
                "  <circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"10\" fill=\"{fill}\" stroke=\"#0f172a\" stroke-width=\"2\"/>"
            );
            let _ = writeln!(
                svg,
                "  <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#e2e8f0\" font-family=\"system-ui,sans-serif\" font-size=\"10\" text-anchor=\"middle\">{}</text>",
                x,
                y + 22.0,
                xml_escape(&truncate_str(&n.label, 18))
            );
        }
    }

    // Right sidebar: publication year histogram + #acad-hubs degree centrality inset
    svg.push_str("  <rect x=\"640\" y=\"88\" width=\"292\" height=\"236\" rx=\"10\" fill=\"#1e293b\"/>\n");
    svg.push_str("  <text x=\"658\" y=\"114\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"13\" font-weight=\"600\">Publication Years</text>\n");

    let mut year_counts: BTreeMap<i32, usize> = BTreeMap::new();
    for c in &doc.citations {
        if let Some(y) = c.year {
            *year_counts.entry(y).or_insert(0) += 1;
        }
    }
    let max_cnt = year_counts.values().copied().max().unwrap_or(1).max(1) as f64;
    for (idx, (yr, cnt)) in year_counts.iter().rev().take(6).enumerate() {
        let y = 132.0 + (idx as f64) * 28.0;
        let bar_w = ((*cnt as f64) / max_cnt) * 165.0;
        let _ = writeln!(
            svg,
            "  <text x=\"658\" y=\"{:.1}\" fill=\"#cbd5e1\" font-family=\"ui-monospace,monospace\" font-size=\"11\">{yr}</text>",
            y + 12.0
        );
        let _ = writeln!(
            svg,
            "  <rect x=\"704\" y=\"{y:.1}\" width=\"{bar_w:.1}\" height=\"16\" rx=\"3\" fill=\"#38bdf8\"/>"
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"11\">{cnt}</text>",
            710.0 + bar_w,
            y + 12.0
        );
    }

    svg.push_str("  <g id=\"acad-hubs\">\n");
    svg.push_str("    <rect x=\"640\" y=\"338\" width=\"292\" height=\"186\" rx=\"10\" fill=\"#1e293b\"/>\n");
    svg.push_str("    <text x=\"658\" y=\"362\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"13\" font-weight=\"600\">Top Graph Hubs (Degree)</text>\n");
    let max_deg = info.top_hubs.first().map_or(1, |(_, d)| (*d).max(1)) as f64;
    for (idx, (lbl, deg)) in info.top_hubs.iter().take(5).enumerate() {
        let y = 376.0 + (idx as f64) * 27.0;
        let bar_w = ((*deg as f64) / max_deg) * 110.0;
        let _ = writeln!(
            svg,
            "    <text x=\"658\" y=\"{:.1}\" fill=\"#cbd5e1\" font-family=\"system-ui,sans-serif\" font-size=\"10\">{}</text>",
            y + 11.0,
            xml_escape(&truncate_str(lbl, 16))
        );
        let _ = writeln!(
            svg,
            "    <rect x=\"772\" y=\"{y:.1}\" width=\"{bar_w:.1}\" height=\"14\" rx=\"3\" fill=\"#a78bfa\"/>"
        );
        let _ = writeln!(
            svg,
            "    <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"10\">{deg}</text>",
            778.0 + bar_w,
            y + 11.0
        );
    }
    svg.push_str("  </g>\n");

    svg.push_str("</svg>\n");
    svg
}

// ---------------------------------------------------------------------------
// Text / XML / Turtle Helpers
// ---------------------------------------------------------------------------

fn expand_bibtex_value(raw: &str, macros: &BTreeMap<String, String>) -> String {
    if macros.is_empty() {
        return raw.to_owned();
    }
    let lower = raw.trim().to_ascii_lowercase();
    if let Some(expanded) = macros.get(&lower) {
        return expanded.clone();
    }
    if raw.contains('#') {
        let mut out = String::new();
        for part in raw.split('#') {
            let trimmed = part.trim();
            let stripped = trimmed
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .or_else(|| trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')));
            if let Some(lit) = stripped {
                out.push_str(lit);
            } else if let Some(val) = macros.get(&trimmed.to_ascii_lowercase()) {
                out.push_str(val);
            } else {
                out.push_str(trimmed);
            }
        }
        return out;
    }
    raw.to_owned()
}

fn clean_tex_braces(s: &str) -> String {
    const ACCENTS: &[(&str, &str)] = &[
        ("{\\\"a}", "ä"),
        ("\\\"{a}", "ä"),
        ("\\\"a", "ä"),
        ("{\\\"o}", "ö"),
        ("\\\"{o}", "ö"),
        ("\\\"o", "ö"),
        ("{\\\"u}", "ü"),
        ("\\\"{u}", "ü"),
        ("\\\"u", "ü"),
        ("{\\\"A}", "Ä"),
        ("{\\\"O}", "Ö"),
        ("{\\\"U}", "Ü"),
        ("{\\'e}", "é"),
        ("\\'{e}", "é"),
        ("\\'e", "é"),
        ("{\\'a}", "á"),
        ("\\'a", "á"),
        ("{\\'i}", "í"),
        ("\\'i", "í"),
        ("{\\'o}", "ó"),
        ("\\'o", "ó"),
        ("{\\'u}", "ú"),
        ("\\'u", "ú"),
        ("{\\`e}", "è"),
        ("\\`e", "è"),
        ("{\\`a}", "à"),
        ("\\`a", "à"),
        ("{\\^e}", "ê"),
        ("\\^e", "ê"),
        ("{\\^o}", "ô"),
        ("\\^o", "ô"),
        ("{\\~n}", "ñ"),
        ("\\~n", "ñ"),
        ("{\\c{c}}", "ç"),
        ("\\c{c}", "ç"),
        ("{\\ss}", "ß"),
        ("{\\aa}", "å"),
        ("{\\o}", "ø"),
    ];
    let mut decoded = s.to_owned();
    for &(pat, rep) in ACCENTS {
        if decoded.contains(pat) {
            decoded = decoded.replace(pat, rep);
        }
    }
    collapse_ws(&decoded.replace(['{', '}'], ""))
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn split_formatted_reference(raw: &str) -> (Vec<String>, String) {
    // Strip trailing ` doi:...` suffix before extracting title.
    let without_doi = raw.split(" doi:").next().unwrap_or(raw).trim();
    // Look for ` (YYYY). ` separating author(s) from title.
    let bytes = without_doi.as_bytes();
    if bytes.len() >= 9 {
        for i in 0..=bytes.len() - 9 {
            if bytes[i] == b' '
                && bytes[i + 1] == b'('
                && bytes[i + 2..i + 6].iter().all(u8::is_ascii_digit)
                && bytes[i + 6] == b')'
                && bytes[i + 7] == b'.'
                && bytes[i + 8] == b' '
            {
                let auth_str = without_doi[..i].trim();
                let title_str = without_doi[i + 9..].trim().trim_end_matches('.');
                let mut authors = Vec::new();
                if !auth_str.is_empty() && !auth_str.eq_ignore_ascii_case("unknown") {
                    for part in auth_str.split(';').flat_map(|p| p.split(" and ")) {
                        let a = part.trim();
                        if !a.is_empty() {
                            authors.push(a.to_owned());
                        }
                    }
                }
                return (authors, title_str.to_owned());
            }
        }
    }
    (Vec::new(), without_doi.trim_end_matches('.').to_owned())
}

fn sanitize_slug(s: &str) -> String {
    let mut out = String::new();
    let mut prev_us = false;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_us = false;
        } else if !prev_us && !out.is_empty() {
            out.push('_');
            prev_us = true;
        }
    }
    out.trim_matches('_').chars().take(48).collect()
}

fn synthesize_citation_key(c: &Citation, idx: usize) -> String {
    let first = c
        .authors
        .first()
        .map_or("ref", |a| a.split([',', ' ']).next().unwrap_or("ref"));
    let slug = sanitize_slug(first);
    let yr = c.year.map_or_else(|| format!("{}", idx + 1), |y| y.to_string());
    if slug.is_empty() {
        format!("ref{yr}")
    } else {
        format!("{slug}{yr}")
    }
}

fn extract_year(s: &str) -> Option<i32> {
    let bytes = s.as_bytes();
    if bytes.len() < 4 {
        return None;
    }
    for i in 0..=bytes.len() - 4 {
        if bytes[i..i + 4].iter().all(u8::is_ascii_digit)
            && let Ok(y) = s[i..i + 4].parse::<i32>()
            && (1400..=2100).contains(&y)
        {
            return Some(y);
        }
    }
    None
}

fn extract_doi_from_text(s: &str) -> Option<String> {
    for tok in s.split_whitespace() {
        let cleaned = tok.trim_matches(|c: char| matches!(c, ',' | ';' | ')' | '(' | '[' | ']'));
        let stripped = strip_doi_prefix(cleaned).trim_end_matches('.');
        if is_valid_doi(stripped) {
            return Some(stripped.to_owned());
        }
    }
    None
}

fn extract_orcid_from_text(s: &str) -> Option<String> {
    for tok in s.split_whitespace() {
        let cleaned = tok.trim_matches(|c: char| matches!(c, ',' | ';' | ')' | '(' | '.' | '[' | ']'));
        let candidate = cleaned
            .strip_prefix("https://orcid.org/")
            .or_else(|| cleaned.strip_prefix("http://orcid.org/"))
            .unwrap_or(cleaned);
        if candidate.len() == 19
            && candidate.as_bytes().get(4) == Some(&b'-')
            && candidate.as_bytes().get(9) == Some(&b'-')
            && candidate.as_bytes().get(14) == Some(&b'-')
        {
            return Some(candidate.to_owned());
        }
    }
    None
}

fn extract_tex_command(text: &str, cmd: &str) -> Option<String> {
    let idx = text.find(cmd)?;
    let rest = &text[idx + cmd.len()..];
    let brace = rest.find('{')?;
    let bytes = rest.as_bytes();
    let mut i = brace + 1;
    let mut depth = 1usize;
    while i < bytes.len() && depth > 0 {
        if bytes[i] == b'{' {
            depth += 1;
        } else if bytes[i] == b'}' {
            depth -= 1;
            if depth == 0 {
                break;
            }
        }
        i += 1;
    }
    Some(rest[brace + 1..i.min(rest.len())].to_owned())
}

fn extract_tex_citations(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    for pat in ["\\cite{", "\\citep{", "\\citet{", "\\autocite{"] {
        let mut rest = line;
        while let Some(pos) = rest.find(pat) {
            let after = &rest[pos + pat.len()..];
            if let Some(end) = after.find('}') {
                for key in after[..end].split(',') {
                    let k = key.trim();
                    if !k.is_empty() {
                        out.push(k.to_owned());
                    }
                }
                rest = &after[end + 1..];
            } else {
                break;
            }
        }
    }
    out
}

fn extract_org_citations(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(pos) = rest.find("[cite:") {
        let after = &rest[pos + 6..];
        if let Some(end) = after.find(']') {
            for part in after[..end].split(';') {
                if let Some(at) = part.find('@') {
                    let k = part[at + 1..].split_whitespace().next().unwrap_or("").trim();
                    if !k.is_empty() {
                        out.push(k.to_owned());
                    }
                }
            }
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    out
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
    {
        s.get(prefix.len()..)
    } else {
        None
    }
}

fn strip_turtle_comment(line: &str, comments_count: &mut usize) -> String {
    let mut in_quotes = false;
    let mut in_iri = false;
    let bytes = line.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'"' && (i == 0 || bytes[i - 1] != b'\\') {
            in_quotes = !in_quotes;
        } else if !in_quotes && b == b'<' {
            in_iri = true;
        } else if !in_quotes && b == b'>' {
            in_iri = false;
        } else if !in_quotes && !in_iri && b == b'#' {
            *comments_count += 1;
            return line[..i].to_owned();
        }
    }
    line.to_owned()
}

fn split_turtle_outside_quotes(s: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    let mut in_quotes = false;
    let mut in_triple = false;
    let mut in_iri = false;
    let mut bracket_depth = 0usize;
    let mut prev_escape = false;
    while i < chars.len() {
        let ch = chars[i];
        if !in_iri
            && !prev_escape
            && ch == '"'
            && i + 2 < chars.len()
            && chars[i + 1] == '"'
            && chars[i + 2] == '"'
        {
            if in_triple {
                in_triple = false;
            } else if !in_quotes {
                in_triple = true;
            }
            cur.push_str("\"\"\"");
            i += 3;
            prev_escape = false;
            continue;
        }
        if ch == '"' && !prev_escape && !in_iri && !in_triple {
            in_quotes = !in_quotes;
            cur.push(ch);
        } else if !in_quotes && !in_triple && ch == '<' {
            in_iri = true;
            cur.push(ch);
        } else if !in_quotes && !in_triple && ch == '>' {
            in_iri = false;
            cur.push(ch);
        } else if !in_quotes && !in_triple && !in_iri && ch == '[' {
            bracket_depth += 1;
            cur.push(ch);
        } else if !in_quotes && !in_triple && !in_iri && ch == ']' {
            bracket_depth = bracket_depth.saturating_sub(1);
            cur.push(ch);
        } else if !in_quotes && !in_triple && !in_iri && bracket_depth == 0 && ch == sep {
            if cur.trim().is_empty() {
                cur.clear();
            } else {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
        prev_escape = ch == '\\' && !prev_escape;
        i += 1;
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

fn tokenize_turtle(s: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let ch = chars[i];
        if ch == ';' || ch == ',' || ch == '[' || ch == ']' {
            tokens.push(ch.to_string());
            i += 1;
            continue;
        }
        if ch == '"' && i + 2 < chars.len() && chars[i + 1] == '"' && chars[i + 2] == '"' {
            let mut tok = String::from("\"\"\"");
            i += 3;
            while i < chars.len() {
                if chars[i] == '"'
                    && i + 2 < chars.len()
                    && chars[i + 1] == '"'
                    && chars[i + 2] == '"'
                {
                    tok.push_str("\"\"\"");
                    i += 3;
                    break;
                }
                tok.push(chars[i]);
                i += 1;
            }
            while i < chars.len()
                && !chars[i].is_whitespace()
                && !matches!(chars[i], ';' | ',' | '[' | ']')
            {
                tok.push(chars[i]);
                i += 1;
            }
            tokens.push(tok);
            continue;
        }
        if ch == '"' {
            let mut tok = String::from("\"");
            i += 1;
            while i < chars.len() {
                let c = chars[i];
                tok.push(c);
                i += 1;
                if c == '"' && !tok.ends_with("\\\"") {
                    break;
                }
            }
            while i < chars.len()
                && !chars[i].is_whitespace()
                && !matches!(chars[i], ';' | ',' | '[' | ']')
            {
                tok.push(chars[i]);
                i += 1;
            }
            tokens.push(tok);
            continue;
        }
        if ch == '<' {
            let mut tok = String::from("<");
            i += 1;
            while i < chars.len() {
                let c = chars[i];
                tok.push(c);
                i += 1;
                if c == '>' {
                    break;
                }
            }
            tokens.push(tok);
            continue;
        }
        let mut tok = String::new();
        while i < chars.len()
            && !chars[i].is_whitespace()
            && !matches!(chars[i], ';' | ',' | '[' | ']')
        {
            tok.push(chars[i]);
            i += 1;
        }
        if !tok.is_empty() {
            tokens.push(tok);
        }
    }
    tokens
}

fn unquote_turtle_object(tok: &str) -> (String, bool) {
    if let Some(rest) = tok.strip_prefix("\"\"\"") {
        if let Some(end_q) = rest.rfind("\"\"\"") {
            return (rest[..end_q].replace("\\\"", "\""), true);
        }
        return (rest.to_owned(), true);
    }
    if let Some(rest) = tok.strip_prefix('"') {
        if let Some(end_q) = rest.rfind('"') {
            return (rest[..end_q].replace("\\\"", "\""), true);
        }
        return (rest.to_owned(), true);
    }
    if tok.starts_with('<') && tok.ends_with('>') && tok.len() >= 2 {
        return (tok[1..tok.len() - 1].to_owned(), false);
    }
    if tok.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-') {
        return (tok.to_owned(), true);
    }
    (tok.to_owned(), false)
}

fn format_turtle_term(term: &str) -> String {
    if term.starts_with("http://") || term.starts_with("https://") {
        format!("<{term}>")
    } else if term.contains(':') {
        term.to_owned()
    } else {
        format!("ex:{}", sanitize_slug(term))
    }
}

fn escape_turtle_literal(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let start = xml.find(&open)?;
    let after_open = &xml[start + open.len()..];
    let gt = after_open.find('>')?;
    let body = &after_open[gt + 1..];
    let end = body.find(&close)?;
    Some(strip_inner_xml_tags(&body[..end]).trim().to_owned())
}

fn extract_all_xml_tags(xml: &str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find(&open) {
        let after_open = &rest[start + open.len()..];
        let Some(gt) = after_open.find('>') else {
            break;
        };
        let body = &after_open[gt + 1..];
        let Some(end) = body.find(&close) else {
            break;
        };
        out.push(strip_inner_xml_tags(&body[..end]).trim().to_owned());
        rest = &body[end + close.len()..];
    }
    out
}

fn strip_inner_xml_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    if let Some(pos) = tag.find(&needle) {
        let rest = &tag[pos + needle.len()..];
        let end = rest.find('"')?;
        return Some(xml_unescape(&rest[..end]));
    }
    let needle_sq = format!("{attr}='");
    if let Some(pos) = tag.find(&needle_sq) {
        let rest = &tag[pos + needle_sq.len()..];
        let end = rest.find('\'')?;
        return Some(xml_unescape(&rest[..end]));
    }
    None
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn xml_unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}

fn csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

fn json_scalar_to_string(v: Option<&JsonValue>) -> Option<String> {
    match v? {
        JsonValue::String(s) => Some(s.clone()),
        JsonValue::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push_str("...");
    }
    out
}
