//! Wave 13: Pure-Rust Scientific, Bioinformatics, Genomics & Molecular Structure Engine.
//!
//! Supports full bidirectional inspection, transformation, publication-grade SVG/PNG visualization,
//! 3D mesh export (OBJ/STL/PLY/XYZ), tabular bridging, multi-file merging, and bursting across
//! 9 scientific & bioinformatics formats:
//! - FASTA nucleotide & protein sequences (`.fasta`, `.fa`, `.fna`, `.faa`)
//! - FASTQ sequencing reads with Phred+33 quality scores (`.fastq`, `.fq`)
//! - NCBI `GenBank` annotated sequence flatfiles (`.gb`, `.gbk`, `.genbank`)
//! - Generic Feature Format v3 / GTF genomic annotations (`.gff3`, `.gff`, `.gtf`)
//! - UCSC Browser Extensible Data genomic intervals (`.bed`)
//! - Variant Call Format 4.2 genomic variants (`.bio.vcf`, `.gvcf`, or sniffed `.vcf`)
//! - Protein Data Bank 3D atomic coordinates (`.pdb`, `.ent`)
//! - Macromolecular Crystallographic Information Files (`.cif`, `.mmcif`)
//! - MDL V2000/V3000 Molecular Structure-Data Files (`.sdf`, `.mol`)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use crate::bundle::BundleEntry;
use crate::engines::{data, document, formats_ext, raster};
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, BioInfo, BioRecordPreview};
use crate::recipe::Operation;

const MAX_BIO_RECORDS: usize = 100_000;
const MAX_BIO_BASES: usize = 4_000_000;
const MAX_BIO_ATOMS: usize = 200_000;
const MAX_BIO_BONDS: usize = 400_000;

#[derive(Debug, Clone)]
pub(crate) struct BioSequence {
    pub(crate) id: String,
    pub(crate) description: String,
    pub(crate) seq: String,
    pub(crate) qual: Option<String>,
    pub(crate) features: Vec<GenomicFeature>,
}

#[derive(Debug, Clone)]
pub(crate) struct GenomicFeature {
    pub(crate) seqid: String,
    pub(crate) source: String,
    pub(crate) feature_type: String,
    pub(crate) start: u64, // 1-based inclusive
    pub(crate) end: u64,   // 1-based inclusive
    pub(crate) score: Option<f64>,
    pub(crate) strand: char,
    pub(crate) phase: Option<u8>,
    pub(crate) attributes: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub(crate) struct GenomicVariant {
    pub(crate) chrom: String,
    pub(crate) pos: u64,
    pub(crate) id: String,
    pub(crate) reference: String,
    pub(crate) alt: String,
    pub(crate) qual: Option<f64>,
    pub(crate) filter: String,
    pub(crate) info: String,
    pub(crate) extra_cols: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct BioAtom {
    pub(crate) serial: u32,
    pub(crate) name: String,
    pub(crate) res_name: String,
    pub(crate) chain: String,
    pub(crate) res_seq: i32,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) z: f64,
    pub(crate) occupancy: f64,
    pub(crate) b_factor: f64,
    pub(crate) element: String,
    pub(crate) is_hetatm: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BioBond {
    pub(crate) a: usize,
    pub(crate) b: usize,
    pub(crate) order: u8,
}

#[derive(Debug, Clone)]
pub(crate) struct BioMolecule {
    pub(crate) title: String,
    pub(crate) header_lines: Vec<String>,
    pub(crate) atoms: Vec<BioAtom>,
    pub(crate) bonds: Vec<BioBond>,
    pub(crate) properties: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub(crate) enum BioPayload {
    Sequences(Vec<BioSequence>),
    Features(Vec<GenomicFeature>),
    Variants(Vec<GenomicVariant>),
    Molecules(Vec<BioMolecule>),
}

#[derive(Debug, Clone)]
pub(crate) struct BioDocument {
    pub(crate) source_format: Format,
    pub(crate) payload: BioPayload,
}

// ============================================================================
// Public Engine Entrypoints
// ============================================================================

/// Inspects any of the 9 scientific/bio formats and populates [`AssetInspection::bio`].
pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_bio(format, bytes)?;
    let mut inspection = AssetInspection::new(format, bytes.len());
    inspection.kind = MediaKind::Bio;
    inspection.bio = Some(doc.inspect_info());
    inspection.colors = match &doc.payload {
        BioPayload::Molecules(_) => vec![
            "#374151".to_owned(),
            "#2563eb".to_owned(),
            "#dc2626".to_owned(),
            "#ca8a04".to_owned(),
            "#16a34a".to_owned(),
        ],
        BioPayload::Variants(_) => vec![
            "#16a34a".to_owned(),
            "#dc2626".to_owned(),
            "#2563eb".to_owned(),
            "#d97706".to_owned(),
        ],
        _ => vec![
            "#0f766e".to_owned(),
            "#2563eb".to_owned(),
            "#d97706".to_owned(),
            "#7c3aed".to_owned(),
        ],
    };
    Ok(inspection)
}

/// Applies scientific/bio operations and encodes into `target_format`.
pub(crate) fn process(
    source_format: Format,
    bytes: &[u8],
    target_format: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_bio(source_format, bytes)?;
    let mut log = apply_ops(&mut doc, ops);
    let out = encode_target(&doc, target_format, quality)?;
    if target_format != source_format {
        log.push(format!("convert {source_format} -> {target_format}"));
    } else if log.is_empty() {
        log.push(format!("normalize {source_format}"));
    }
    Ok((out, log))
}

/// Merges multiple scientific/bio files into a single unified target format.
pub fn merge_bio(inputs: &[(&[u8], Option<&Path>)], target_format: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::InvalidRecipe {
            detail: "bio-merge requires at least one scientific or bioinformatics input".to_owned(),
        });
    }
    let mut seqs: Vec<BioSequence> = Vec::new();
    let mut feats: Vec<GenomicFeature> = Vec::new();
    let mut vars: Vec<GenomicVariant> = Vec::new();
    let mut mols: Vec<BioMolecule> = Vec::new();
    let mut first_fmt = Format::Fasta;

    for (idx, (bytes, hint)) in inputs.iter().enumerate() {
        let fmt = Format::detect(*hint, bytes)?;
        if !fmt.is_bio() {
            return Err(Error::codec(
                fmt.extension(),
                format!("bio-merge only accepts scientific/bio inputs (got {fmt})"),
            ));
        }
        if idx == 0 {
            first_fmt = fmt;
        }
        let doc = parse_bio(fmt, bytes)?;
        match doc.payload {
            BioPayload::Sequences(mut s) => seqs.append(&mut s),
            BioPayload::Features(mut f) => feats.append(&mut f),
            BioPayload::Variants(mut v) => vars.append(&mut v),
            BioPayload::Molecules(mut m) => {
                // Ensure distinct chain IDs when merging multiple structures.
                let fallback_chain = char::from(b'A' + (idx % 26) as u8).to_string();
                for mol in &mut m {
                    if idx > 0 {
                        for atom in &mut mol.atoms {
                            if atom.chain.is_empty() || atom.chain == "A" {
                                atom.chain.clone_from(&fallback_chain);
                            }
                        }
                    }
                }
                mols.append(&mut m);
            }
        }
    }

    let merged_doc = if target_format.is_bio_molecule()
        || matches!(target_format, Format::Obj | Format::Stl | Format::Ply | Format::Xyz)
        || (!mols.is_empty() && seqs.is_empty() && feats.is_empty() && vars.is_empty())
    {
        if mols.is_empty() {
            return Err(Error::codec(
                target_format.extension(),
                "cannot merge non-molecular bio records into a 3D molecular format",
            ));
        }
        BioDocument {
            source_format: first_fmt,
            payload: BioPayload::Molecules(mols),
        }
    } else if !seqs.is_empty() {
        // Fold any genomic features into the first sequence if present.
        if !feats.is_empty()
            && let Some(first) = seqs.first_mut()
        {
            first.features.append(&mut feats);
        }
        if !mols.is_empty() {
            for mol in &mols {
                seqs.extend(molecule_to_fasta_sequences(mol));
            }
        }
        BioDocument {
            source_format: first_fmt,
            payload: BioPayload::Sequences(seqs),
        }
    } else if !vars.is_empty() {
        BioDocument {
            source_format: first_fmt,
            payload: BioPayload::Variants(vars),
        }
    } else {
        BioDocument {
            source_format: first_fmt,
            payload: BioPayload::Features(feats),
        }
    };

    encode_target(&merged_doc, target_format, None)
}

/// Bursts a multi-record bio/molecular file into per-record/per-chain files + summary JSON + SVG.
#[expect(clippy::too_many_lines, reason = "bursts sequences, genomic features, variants, and molecular chains")]
pub(crate) fn explode_bio(
    format: Format,
    bytes: &[u8],
    stem: &str,
) -> Result<Vec<BundleEntry>> {
    let doc = parse_bio(format, bytes)?;
    let mut entries = Vec::new();

    match &doc.payload {
        BioPayload::Sequences(seqs) => {
            let ext = if format == Format::Fastq {
                "fastq"
            } else {
                "fasta"
            };
            for (idx, seq) in seqs.iter().take(64).enumerate() {
                let single = BioDocument {
                    source_format: format,
                    payload: BioPayload::Sequences(vec![seq.clone()]),
                };
                let encoded = if format == Format::Fastq {
                    encode_fastq(&single)
                } else {
                    encode_fasta(&single)
                };
                entries.push(BundleEntry {
                    path: format!("{stem}/{:02}_{}.{ext}", idx + 1, sanitize_piece(&seq.id)),
                    input_bytes: bytes.len(),
                    bytes: encoded.into_bytes(),
                    format: ext.to_owned(),
                });
            }
        }
        BioPayload::Features(feats) => {
            let mut by_seqid: BTreeMap<String, Vec<GenomicFeature>> = BTreeMap::new();
            for f in feats {
                by_seqid.entry(f.seqid.clone()).or_default().push(f.clone());
            }
            let ext = if format == Format::Bed { "bed" } else { "gff3" };
            for (idx, (seqid, group)) in by_seqid.into_iter().take(64).enumerate() {
                let single = BioDocument {
                    source_format: format,
                    payload: BioPayload::Features(group),
                };
                let encoded = if format == Format::Bed {
                    encode_bed(&single)
                } else {
                    encode_gff3(&single)
                };
                entries.push(BundleEntry {
                    path: format!("{stem}/{:02}_{}.{ext}", idx + 1, sanitize_piece(&seqid)),
                    input_bytes: bytes.len(),
                    bytes: encoded.into_bytes(),
                    format: ext.to_owned(),
                });
            }
        }
        BioPayload::Variants(vars) => {
            let mut by_chrom: BTreeMap<String, Vec<GenomicVariant>> = BTreeMap::new();
            for v in vars {
                by_chrom.entry(v.chrom.clone()).or_default().push(v.clone());
            }
            for (idx, (chrom, group)) in by_chrom.into_iter().take(64).enumerate() {
                let single = BioDocument {
                    source_format: Format::BioVcf,
                    payload: BioPayload::Variants(group),
                };
                let encoded = encode_biovcf(&single);
                entries.push(BundleEntry {
                    path: format!("{stem}/{:02}_{}.bio.vcf", idx + 1, sanitize_piece(&chrom)),
                    input_bytes: bytes.len(),
                    bytes: encoded.into_bytes(),
                    format: "biovcf".to_owned(),
                });
            }
        }
        BioPayload::Molecules(mols) => {
            if mols.len() > 1 {
                let ext = if format == Format::Sdf { "sdf" } else { "pdb" };
                for (idx, mol) in mols.iter().take(64).enumerate() {
                    let single = BioDocument {
                        source_format: format,
                        payload: BioPayload::Molecules(vec![mol.clone()]),
                    };
                    let encoded = if format == Format::Sdf {
                        encode_sdf(&single)
                    } else {
                        encode_pdb(&single)
                    };
                    entries.push(BundleEntry {
                        path: format!("{stem}/{:02}_{}.{ext}", idx + 1, sanitize_piece(&mol.title)),
                        input_bytes: bytes.len(),
                        bytes: encoded.into_bytes(),
                        format: ext.to_owned(),
                    });
                }
            } else if let Some(mol) = mols.first() {
                let mut by_chain: BTreeMap<String, Vec<BioAtom>> = BTreeMap::new();
                for atom in &mol.atoms {
                    let key = if atom.chain.is_empty() {
                        "A".to_owned()
                    } else {
                        atom.chain.clone()
                    };
                    by_chain.entry(key).or_default().push(atom.clone());
                }
                for (idx, (chain, atoms)) in by_chain.into_iter().take(64).enumerate() {
                    let bonds = infer_covalent_bonds(&atoms);
                    let sub = BioMolecule {
                        title: format!("{}_{chain}", mol.title),
                        header_lines: Vec::new(),
                        atoms,
                        bonds,
                        properties: mol.properties.clone(),
                    };
                    let single = BioDocument {
                        source_format: format,
                        payload: BioPayload::Molecules(vec![sub]),
                    };
                    let encoded = if format == Format::Sdf {
                        encode_sdf(&single)
                    } else {
                        encode_pdb(&single)
                    };
                    let ext = if format == Format::Sdf { "sdf" } else { "pdb" };
                    entries.push(BundleEntry {
                        path: format!("{stem}/{:02}_chain_{}.{ext}", idx + 1, sanitize_piece(&chain)),
                        input_bytes: bytes.len(),
                        bytes: encoded.into_bytes(),
                        format: ext.to_owned(),
                    });
                }
                let fasta = encode_fasta(&doc);
                entries.push(BundleEntry {
                    path: format!("{stem}/sequence.fasta"),
                    input_bytes: bytes.len(),
                    bytes: fasta.into_bytes(),
                    format: "fasta".to_owned(),
                });
            }
        }
    }

    let summary_json = serde_json::to_vec_pretty(&doc.inspect_info()).unwrap_or_default();
    entries.push(BundleEntry {
        path: format!("{stem}/summary.json"),
        input_bytes: bytes.len(),
        bytes: summary_json,
        format: "json".to_owned(),
    });
    let svg = render_bio_svg(&doc, 960, 560);
    entries.push(BundleEntry {
        path: format!("{stem}/overview.svg"),
        input_bytes: bytes.len(),
        bytes: svg.into_bytes(),
        format: "svg".to_owned(),
    });
    Ok(entries)
}

// ============================================================================
// Inspection Metrics
// ============================================================================

impl BioDocument {
    #[expect(clippy::too_many_lines, reason = "computes domain metrics across sequences, features, variants, and molecules")]
    fn inspect_info(&self) -> BioInfo {
        match &self.payload {
            BioPayload::Sequences(seqs) => {
                let record_count = seqs.len();
                let mut total_len = 0usize;
                let mut gc = 0usize;
                let mut acgtu = 0usize;
                let mut ambiguous = 0usize;
                let mut has_u = false;
                let mut non_nuc = 0usize;
                let mut phred_sum = 0u64;
                let mut phred_count = 0u64;
                let mut preview = Vec::new();
                let mut chains = Vec::new();

                for s in seqs {
                    total_len += s.seq.len();
                    if chains.len() < 16 {
                        chains.push(s.id.clone());
                    }
                    let mut s_gc = 0usize;
                    let mut s_acgtu = 0usize;
                    for b in s.seq.bytes() {
                        match b.to_ascii_uppercase() {
                            b'G' | b'C' => {
                                gc += 1;
                                s_gc += 1;
                                acgtu += 1;
                                s_acgtu += 1;
                            }
                            b'A' | b'T' => {
                                acgtu += 1;
                                s_acgtu += 1;
                            }
                            b'U' => {
                                has_u = true;
                                acgtu += 1;
                                s_acgtu += 1;
                            }
                            b'N' | b'X' => {
                                ambiguous += 1;
                            }
                            b'R' | b'Y' | b'S' | b'W' | b'K' | b'M' | b'B' | b'D' | b'H'
                            | b'V' | b'-' => {}
                            c if c.is_ascii_alphabetic() || c == b'*' => {
                                non_nuc += 1;
                            }
                            _ => {}
                        }
                    }
                    let seq_mean_q = s.qual.as_deref().and_then(mean_phred_str);
                    if let Some(q) = &s.qual {
                        for qb in q.bytes() {
                            phred_sum += u64::from(qb.saturating_sub(33));
                            phred_count += 1;
                        }
                    }
                    if preview.len() < 12 {
                        let metric = if let Some(mq) = seq_mean_q {
                            format!("Q{mq:.1}")
                        } else if s_acgtu > 0 && non_nuc == 0 {
                            format!("GC {:.1}%", (s_gc as f64 / s_acgtu as f64) * 100.0)
                        } else {
                            format!("{} aa", s.seq.len())
                        };
                        let label = if s.description.is_empty() {
                            s.seq.chars().take(28).collect()
                        } else {
                            s.description.chars().take(48).collect()
                        };
                        preview.push(BioRecordPreview {
                            id: s.id.clone(),
                            label,
                            length: s.seq.len(),
                            metric,
                        });
                    }
                }

                let is_protein = non_nuc > total_len / 20 && total_len > 0;
                let molecule_type = if is_protein {
                    "protein"
                } else if has_u {
                    "rna"
                } else {
                    "dna"
                };
                let gc_content_pct = if !is_protein && acgtu > 0 {
                    Some(round2((gc as f64 / acgtu as f64) * 100.0))
                } else {
                    None
                };
                let mean_phred_quality = if phred_count > 0 {
                    Some(round2(phred_sum as f64 / phred_count as f64))
                } else {
                    None
                };
                let ambiguous_pct = if total_len > 0 {
                    Some(round2((ambiguous as f64 / total_len as f64) * 100.0))
                } else {
                    None
                };
                let mw = if is_protein && total_len > 0 {
                    Some(round2(protein_mw_da(seqs)))
                } else {
                    None
                };
                let melting_temp_c = if is_protein {
                    None
                } else {
                    seqs.first().and_then(|s| compute_melting_temp_c(&s.seq))
                };

                BioInfo {
                    domain: "sequence".to_owned(),
                    molecule_type: molecule_type.to_owned(),
                    record_count,
                    total_bp_or_aa: total_len,
                    gc_content_pct,
                    mean_phred_quality,
                    ambiguous_pct,
                    atom_count: 0,
                    bond_count: 0,
                    residue_count: if is_protein { total_len } else { 0 },
                    chains,
                    elements: Vec::new(),
                    molecular_formula: None,
                    molecular_weight_da: mw,
                    has_water_or_hetatm: false,
                    melting_temp_c,
                    ring_count: None,
                    secondary_structure_summary: None,
                    preview_records: preview,
                }
            }
            BioPayload::Features(feats) => {
                let mut total_span = 0usize;
                let mut seqids = BTreeSet::new();
                let mut score_sum = 0.0f64;
                let mut score_n = 0usize;
                let mut preview = Vec::new();
                for f in feats {
                    let span = f.end.saturating_sub(f.start).saturating_add(1) as usize;
                    total_span = total_span.saturating_add(span);
                    seqids.insert(f.seqid.clone());
                    if let Some(sc) = f.score
                        && sc.is_finite()
                    {
                        score_sum += sc;
                        score_n += 1;
                    }
                    if preview.len() < 12 {
                        let name = f
                            .attributes
                            .get("Name")
                            .or_else(|| f.attributes.get("gene_name"))
                            .or_else(|| f.attributes.get("ID"))
                            .cloned()
                            .unwrap_or_else(|| f.feature_type.clone());
                        preview.push(BioRecordPreview {
                            id: format!("{}:{}-{}", f.seqid, f.start, f.end),
                            label: format!("{} ({})", name, f.feature_type),
                            length: span,
                            metric: format!("strand {}", f.strand),
                        });
                    }
                }
                BioInfo {
                    domain: "genomics".to_owned(),
                    molecule_type: "genomic".to_owned(),
                    record_count: feats.len(),
                    total_bp_or_aa: total_span,
                    gc_content_pct: None,
                    mean_phred_quality: if score_n > 0 {
                        Some(round2(score_sum / score_n as f64))
                    } else {
                        None
                    },
                    ambiguous_pct: None,
                    atom_count: 0,
                    bond_count: 0,
                    residue_count: 0,
                    chains: seqids.into_iter().take(24).collect(),
                    elements: Vec::new(),
                    molecular_formula: None,
                    molecular_weight_da: None,
                    has_water_or_hetatm: false,
                    melting_temp_c: None,
                    ring_count: None,
                    secondary_structure_summary: None,
                    preview_records: preview,
                }
            }
            BioPayload::Variants(vars) => {
                let mut chroms = BTreeSet::new();
                let mut qual_sum = 0.0f64;
                let mut qual_n = 0usize;
                let mut total_bp = 0usize;
                let mut preview = Vec::new();
                for v in vars {
                    chroms.insert(v.chrom.clone());
                    let span = v.reference.len().max(v.alt.len());
                    total_bp += span;
                    if let Some(q) = v.qual
                        && q.is_finite()
                    {
                        qual_sum += q;
                        qual_n += 1;
                    }
                    if preview.len() < 12 {
                        let q_str = v
                            .qual
                            .map_or_else(|| v.filter.clone(), |q| format!("Q{q:.0} {}", v.filter));
                        preview.push(BioRecordPreview {
                            id: if v.id == "." || v.id.is_empty() {
                                format!("{}:{}", v.chrom, v.pos)
                            } else {
                                v.id.clone()
                            },
                            label: format!("{}:{} {}>{}", v.chrom, v.pos, v.reference, v.alt),
                            length: span,
                            metric: q_str,
                        });
                    }
                }
                BioInfo {
                    domain: "variant".to_owned(),
                    molecule_type: "variant".to_owned(),
                    record_count: vars.len(),
                    total_bp_or_aa: total_bp,
                    gc_content_pct: None,
                    mean_phred_quality: if qual_n > 0 {
                        Some(round2(qual_sum / qual_n as f64))
                    } else {
                        None
                    },
                    ambiguous_pct: None,
                    atom_count: 0,
                    bond_count: 0,
                    residue_count: 0,
                    chains: chroms.into_iter().take(24).collect(),
                    elements: Vec::new(),
                    molecular_formula: None,
                    molecular_weight_da: None,
                    has_water_or_hetatm: false,
                    melting_temp_c: None,
                    ring_count: None,
                    secondary_structure_summary: None,
                    preview_records: preview,
                }
            }
            BioPayload::Molecules(mols) => {
                let mut atom_count = 0usize;
                let mut bond_count = 0usize;
                let mut elem_counts: BTreeMap<String, usize> = BTreeMap::new();
                let mut chains = BTreeSet::new();
                let mut residues = BTreeSet::new();
                let mut has_water_or_hetatm = false;
                let mut mw = 0.0f64;
                let mut preview = Vec::new();

                for mol in mols {
                    atom_count += mol.atoms.len();
                    bond_count += mol.bonds.len();
                    let mut mol_elems: BTreeMap<String, usize> = BTreeMap::new();
                    let mut mol_mw = 0.0f64;
                    for atom in &mol.atoms {
                        let el = normalize_element(&atom.element);
                        *elem_counts.entry(el.clone()).or_insert(0) += 1;
                        *mol_elems.entry(el.clone()).or_insert(0) += 1;
                        let w = atomic_weight(&el);
                        mw += w;
                        mol_mw += w;
                        if !atom.chain.is_empty() {
                            chains.insert(atom.chain.clone());
                        }
                        if !atom.is_hetatm && !atom.res_name.is_empty() && atom.res_name != "MOL" {
                            residues.insert((atom.chain.clone(), atom.res_seq, atom.res_name.clone()));
                        }
                        if atom.is_hetatm
                            || atom.res_name.eq_ignore_ascii_case("HOH")
                            || atom.res_name.eq_ignore_ascii_case("WAT")
                        {
                            has_water_or_hetatm = true;
                        }
                    }
                    if preview.len() < 12 {
                        let formula = format_hill_formula(&mol_elems);
                        preview.push(BioRecordPreview {
                            id: mol.title.clone(),
                            label: if formula.is_empty() {
                                "Structure".to_owned()
                            } else {
                                formula
                            },
                            length: mol.atoms.len(),
                            metric: format!("{mol_mw:.1} Da"),
                        });
                    }
                }

                let is_macro = !residues.is_empty();
                let formula = format_hill_formula(&elem_counts);
                let elements: Vec<String> = elem_counts.keys().cloned().collect();
                let total_rings: usize = mols.iter().map(compute_ring_count).sum();
                let ring_count = if atom_count > 0 { Some(total_rings) } else { None };
                let rama_angles: Vec<(f64, f64)> = mols
                    .iter()
                    .flat_map(compute_ramachandran_angles)
                    .collect();
                let secondary_structure_summary = summarize_secondary_structure(&rama_angles);

                BioInfo {
                    domain: "structure".to_owned(),
                    molecule_type: if is_macro {
                        "macromolecule".to_owned()
                    } else {
                        "small-molecule".to_owned()
                    },
                    record_count: mols.len(),
                    total_bp_or_aa: residues.len(),
                    gc_content_pct: None,
                    mean_phred_quality: None,
                    ambiguous_pct: None,
                    atom_count,
                    bond_count,
                    residue_count: residues.len(),
                    chains: chains.into_iter().take(24).collect(),
                    elements,
                    molecular_formula: if formula.is_empty() { None } else { Some(formula) },
                    molecular_weight_da: if mw > 0.0 { Some(round2(mw)) } else { None },
                    has_water_or_hetatm,
                    melting_temp_c: None,
                    ring_count,
                    secondary_structure_summary,
                    preview_records: preview,
                }
            }
        }
    }
}

// ============================================================================
// Operations Pipeline
// ============================================================================

#[expect(clippy::too_many_lines, reason = "applies all 9 bioinformatics and molecular operations")]
fn apply_ops(doc: &mut BioDocument, ops: &[Operation]) -> Vec<String> {
    let mut log = Vec::new();
    for op in ops {
        match op {
            Operation::BioReverseComplement => {
                if let BioPayload::Sequences(seqs) = &mut doc.payload {
                    for s in seqs.iter_mut() {
                        let is_rna = s.seq.bytes().any(|b| matches!(b, b'U' | b'u'));
                        s.seq = reverse_complement(&s.seq, is_rna);
                        if let Some(q) = &mut s.qual {
                            *q = q.chars().rev().collect();
                        }
                    }
                    log.push(format!("bio-reverse-complement ({} sequences)", seqs.len()));
                }
            }
            Operation::BioTranscribe { to_rna } => {
                if let BioPayload::Sequences(seqs) = &mut doc.payload {
                    for s in seqs.iter_mut() {
                        s.seq = if *to_rna {
                            s.seq.replace('T', "U").replace('t', "u")
                        } else {
                            s.seq.replace('U', "T").replace('u', "t")
                        };
                    }
                    log.push(if *to_rna {
                        "bio-transcribe (DNA -> RNA)".to_owned()
                    } else {
                        "bio-transcribe (RNA -> DNA)".to_owned()
                    });
                }
            }
            Operation::BioTranslate { frame } => {
                let offset = usize::from((*frame).clamp(1, 3) - 1);
                if let BioPayload::Sequences(seqs) = &mut doc.payload {
                    for s in seqs.iter_mut() {
                        s.seq = translate_dna_or_rna(&s.seq, offset);
                        s.qual = None;
                    }
                    log.push(format!("bio-translate (frame {frame}, NCBI table 1)"));
                }
            }
            Operation::BioTrimQuality { min_phred } => {
                if let BioPayload::Sequences(seqs) = &mut doc.payload {
                    let threshold = *min_phred;
                    let mut trimmed_bases = 0usize;
                    let before_n = seqs.len();
                    seqs.retain_mut(|s| {
                        let Some(qual) = &s.qual else {
                            return true;
                        };
                        let qbytes = qual.as_bytes();
                        let sbytes = s.seq.as_bytes();
                        let len = sbytes.len().min(qbytes.len());
                        let mut start = 0usize;
                        while start < len && qbytes[start].saturating_sub(33) < threshold {
                            start += 1;
                        }
                        let mut end = len;
                        while end > start && qbytes[end - 1].saturating_sub(33) < threshold {
                            end -= 1;
                        }
                        trimmed_bases += len.saturating_sub(end.saturating_sub(start));
                        if end <= start {
                            return false;
                        }
                        s.seq = String::from_utf8_lossy(&sbytes[start..end]).into_owned();
                        s.qual = Some(String::from_utf8_lossy(&qbytes[start..end]).into_owned());
                        true
                    });
                    log.push(format!(
                        "bio-trim-quality (Q>={threshold}, trimmed {trimmed_bases} bp, {before_n} -> {} reads)",
                        seqs.len()
                    ));
                }
            }
            Operation::BioFilterLength { min_len, max_len } => {
                let min_l = *min_len;
                let max_l = *max_len;
                match &mut doc.payload {
                    BioPayload::Sequences(seqs) => {
                        let before = seqs.len();
                        seqs.retain(|s| {
                            s.seq.len() >= min_l && max_l.is_none_or(|m| s.seq.len() <= m)
                        });
                        log.push(format!(
                            "bio-filter-length ({min_l}..{:?}, {before} -> {})",
                            max_l,
                            seqs.len()
                        ));
                    }
                    BioPayload::Features(feats) => {
                        let before = feats.len();
                        feats.retain(|f| {
                            let span = f.end.saturating_sub(f.start).saturating_add(1) as usize;
                            span >= min_l && max_l.is_none_or(|m| span <= m)
                        });
                        log.push(format!(
                            "bio-filter-length ({min_l}..{:?}, {before} -> {})",
                            max_l,
                            feats.len()
                        ));
                    }
                    BioPayload::Variants(vars) => {
                        let before = vars.len();
                        vars.retain(|v| {
                            let span = v.reference.len().max(v.alt.len());
                            span >= min_l && max_l.is_none_or(|m| span <= m)
                        });
                        log.push(format!(
                            "bio-filter-length ({min_l}..{:?}, {before} -> {})",
                            max_l,
                            vars.len()
                        ));
                    }
                    BioPayload::Molecules(mols) => {
                        let before = mols.len();
                        mols.retain(|m| {
                            m.atoms.len() >= min_l && max_l.is_none_or(|mx| m.atoms.len() <= mx)
                        });
                        log.push(format!(
                            "bio-filter-length ({min_l}..{:?}, {before} -> {})",
                            max_l,
                            mols.len()
                        ));
                    }
                }
            }
            Operation::BioFilterQuality { min_qual } => {
                let min_q = *min_qual;
                match &mut doc.payload {
                    BioPayload::Sequences(seqs) => {
                        let before = seqs.len();
                        seqs.retain(|s| {
                            s.qual
                                .as_deref()
                                .and_then(mean_phred_str)
                                .is_none_or(|q| q >= min_q)
                        });
                        log.push(format!(
                            "bio-filter-quality (Q>={min_q:.1}, {before} -> {})",
                            seqs.len()
                        ));
                    }
                    BioPayload::Variants(vars) => {
                        let before = vars.len();
                        vars.retain(|v| v.qual.is_none_or(|q| q >= min_q));
                        log.push(format!(
                            "bio-filter-quality (QUAL>={min_q:.1}, {before} -> {})",
                            vars.len()
                        ));
                    }
                    BioPayload::Features(feats) => {
                        let before = feats.len();
                        feats.retain(|f| f.score.is_none_or(|s| s >= min_q));
                        log.push(format!(
                            "bio-filter-quality (score>={min_q:.1}, {before} -> {})",
                            feats.len()
                        ));
                    }
                    BioPayload::Molecules(_) => {}
                }
            }
            Operation::BioStripHetatm => {
                if let BioPayload::Molecules(mols) = &mut doc.payload {
                    let mut removed = 0usize;
                    for mol in mols.iter_mut() {
                        let before = mol.atoms.len();
                        let mut old_to_new: Vec<Option<usize>> = vec![None; before];
                        let mut kept = Vec::with_capacity(before);
                        for (old_idx, atom) in mol.atoms.iter().enumerate() {
                            let is_water_or_het = atom.is_hetatm
                                || atom.res_name.eq_ignore_ascii_case("HOH")
                                || atom.res_name.eq_ignore_ascii_case("WAT");
                            if !is_water_or_het {
                                old_to_new[old_idx] = Some(kept.len());
                                let mut a = atom.clone();
                                a.serial = (kept.len() + 1) as u32;
                                kept.push(a);
                            }
                        }
                        if kept.is_empty() && !mol.atoms.is_empty() {
                            // Keep small-molecule SDF atoms if every atom was marked HETATM, only drop explicit water.
                            old_to_new.fill(None);
                            for (old_idx, atom) in mol.atoms.iter().enumerate() {
                                if !atom.res_name.eq_ignore_ascii_case("HOH")
                                    && !atom.res_name.eq_ignore_ascii_case("WAT")
                                {
                                    old_to_new[old_idx] = Some(kept.len());
                                    let mut a = atom.clone();
                                    a.is_hetatm = false;
                                    a.serial = (kept.len() + 1) as u32;
                                    kept.push(a);
                                }
                            }
                        }
                        removed += before.saturating_sub(kept.len());
                        let mut new_bonds = Vec::new();
                        for b in &mol.bonds {
                            if let (Some(na), Some(nb)) = (
                                old_to_new.get(b.a).copied().flatten(),
                                old_to_new.get(b.b).copied().flatten(),
                            ) {
                                new_bonds.push(BioBond {
                                    a: na,
                                    b: nb,
                                    order: b.order,
                                });
                            }
                        }
                        mol.atoms = kept;
                        mol.bonds = new_bonds;
                    }
                    log.push(format!("bio-strip-hetatm (removed {removed} solvent/HETATM atoms)"));
                }
            }
            Operation::BioCenterMolecule => {
                if let BioPayload::Molecules(mols) = &mut doc.payload {
                    for mol in mols.iter_mut() {
                        if mol.atoms.is_empty() {
                            continue;
                        }
                        let n = mol.atoms.len() as f64;
                        let cx = mol.atoms.iter().map(|a| a.x).sum::<f64>() / n;
                        let cy = mol.atoms.iter().map(|a| a.y).sum::<f64>() / n;
                        let cz = mol.atoms.iter().map(|a| a.z).sum::<f64>() / n;
                        for atom in &mut mol.atoms {
                            atom.x -= cx;
                            atom.y -= cy;
                            atom.z -= cz;
                        }
                    }
                    log.push(format!("bio-center-molecule ({} structures)", mols.len()));
                }
            }
            Operation::BioStripMetadata | Operation::StripMetadata => {
                match &mut doc.payload {
                    BioPayload::Sequences(seqs) => {
                        for s in seqs.iter_mut() {
                            s.description.clear();
                        }
                    }
                    BioPayload::Features(feats) => {
                        for f in feats.iter_mut() {
                            f.attributes.retain(|k, _| matches!(k.as_str(), "ID" | "Name" | "gene_id"));
                        }
                    }
                    BioPayload::Variants(vars) => {
                        for v in vars.iter_mut() {
                            ".".clone_into(&mut v.info);
                        }
                    }
                    BioPayload::Molecules(mols) => {
                        for m in mols.iter_mut() {
                            m.header_lines.clear();
                            m.properties.clear();
                        }
                    }
                }
                log.push("bio-strip-metadata".to_owned());
            }
            Operation::BioFindOrfs { min_aa } => {
                if let BioPayload::Sequences(seqs) = &mut doc.payload {
                    let found = find_six_frame_orfs(seqs, (*min_aa).max(1));
                    let count = found.len();
                    if !found.is_empty() {
                        *seqs = found;
                    }
                    log.push(format!("bio-find-orfs (6-frame, min {min_aa} aa -> {count} ORFs)"));
                }
            }
            Operation::Optimize => {
                match &mut doc.payload {
                    BioPayload::Sequences(seqs) => {
                        for s in seqs.iter_mut() {
                            s.seq = s.seq.to_ascii_uppercase();
                        }
                    }
                    BioPayload::Molecules(mols) => {
                        for m in mols.iter_mut() {
                            for a in &mut m.atoms {
                                a.x = (a.x * 1000.0).round() / 1000.0;
                                a.y = (a.y * 1000.0).round() / 1000.0;
                                a.z = (a.z * 1000.0).round() / 1000.0;
                            }
                        }
                    }
                    _ => {}
                }
                log.push("optimize bio representation".to_owned());
            }
            _ => {}
        }
    }
    log
}

// ============================================================================
// Parsers (All 9 Scientific & Bio Formats)
// ============================================================================

fn parse_bio(format: Format, bytes: &[u8]) -> Result<BioDocument> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec(format.extension(), format!("invalid UTF-8 text: {e}")))?;
    let trimmed = text.trim_start_matches('\u{feff}');
    match format {
        Format::Fasta => parse_fasta(trimmed),
        Format::Fastq => parse_fastq(trimmed),
        Format::Genbank => parse_genbank(trimmed),
        Format::Gff3 => parse_gff3(trimmed),
        Format::Bed => parse_bed(trimmed),
        Format::BioVcf => parse_biovcf(trimmed),
        Format::Pdb => parse_pdb(trimmed),
        Format::Mmcif => parse_mmcif(trimmed),
        Format::Sdf => parse_sdf(trimmed),
        other => Err(Error::codec(
            other.extension(),
            format!("not a scientific/bio format: {other}"),
        )),
    }
}

fn parse_fasta(text: &str) -> Result<BioDocument> {
    let mut seqs: Vec<BioSequence> = Vec::new();
    let mut cur_id = String::new();
    let mut cur_desc = String::new();
    let mut cur_seq = String::new();
    let mut total_bases = 0usize;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if let Some(header) = line.strip_prefix('>') {
            if !cur_id.is_empty() {
                seqs.push(BioSequence {
                    id: std::mem::take(&mut cur_id),
                    description: std::mem::take(&mut cur_desc),
                    seq: std::mem::take(&mut cur_seq),
                    qual: None,
                    features: Vec::new(),
                });
                if seqs.len() >= MAX_BIO_RECORDS {
                    break;
                }
            }
            let header = header.trim();
            let mut parts = header.splitn(2, char::is_whitespace);
            parts
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("seq")
                .clone_into(&mut cur_id);
            parts
                .next()
                .unwrap_or_default()
                .trim()
                .clone_into(&mut cur_desc);
        } else if !cur_id.is_empty() {
            for ch in line.chars() {
                if (ch.is_ascii_alphabetic() || matches!(ch, '-' | '*'))
                    && total_bases < MAX_BIO_BASES
                {
                    cur_seq.push(ch.to_ascii_uppercase());
                    total_bases += 1;
                }
            }
        }
    }
    if !cur_id.is_empty() && seqs.len() < MAX_BIO_RECORDS {
        seqs.push(BioSequence {
            id: cur_id,
            description: cur_desc,
            seq: cur_seq,
            qual: None,
            features: Vec::new(),
        });
    }
    if seqs.is_empty() {
        return Err(Error::codec("fasta", "no FASTA sequence records found"));
    }
    Ok(BioDocument {
        source_format: Format::Fasta,
        payload: BioPayload::Sequences(seqs),
    })
}

fn parse_fastq(text: &str) -> Result<BioDocument> {
    let mut seqs: Vec<BioSequence> = Vec::new();
    let lines: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.is_empty()).collect();
    let mut i = 0usize;
    let mut total_bases = 0usize;

    while i + 3 < lines.len() && seqs.len() < MAX_BIO_RECORDS {
        let h = lines[i];
        let seq_line = lines[i + 1].trim();
        let plus = lines[i + 2];
        let qual_line = lines[i + 3].trim();
        if !h.starts_with('@') || !plus.starts_with('+') {
            return Err(Error::codec(
                "fastq",
                format!("malformed FASTQ record at line {}", i + 1),
            ));
        }
        let header = h[1..].trim();
        let mut parts = header.splitn(2, char::is_whitespace);
        let id = parts
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("read")
            .to_owned();
        let description = parts.next().unwrap_or_default().trim().to_owned();
        let seq_clean: String = seq_line
            .chars()
            .filter(|c| c.is_ascii_alphabetic() || *c == '-')
            .map(|c| c.to_ascii_uppercase())
            .collect();
        let len = seq_clean.len().min(qual_line.len());
        if len == 0 {
            return Err(Error::codec(
                "fastq",
                format!("empty sequence or quality string in read {id}"),
            ));
        }
        let take_len = len.min(MAX_BIO_BASES.saturating_sub(total_bases));
        total_bases += take_len;
        seqs.push(BioSequence {
            id,
            description,
            seq: seq_clean[..take_len].to_owned(),
            qual: Some(qual_line.as_bytes()[..take_len].iter().map(|&b| char::from(b.clamp(33, 126))).collect()),
            features: Vec::new(),
        });
        i += 4;
    }

    if seqs.is_empty() {
        return Err(Error::codec("fastq", "no FASTQ read records found"));
    }
    Ok(BioDocument {
        source_format: Format::Fastq,
        payload: BioPayload::Sequences(seqs),
    })
}

#[expect(clippy::too_many_lines, reason = "parses multi-record GenBank LOCUS, DEFINITION, FEATURES, and ORIGIN blocks")]
fn parse_genbank(text: &str) -> Result<BioDocument> {
    let mut seqs = Vec::new();
    let mut cur_id = String::new();
    let mut cur_desc = String::new();
    let mut cur_seq = String::new();
    let mut cur_feats: Vec<GenomicFeature> = Vec::new();
    let mut in_origin = false;
    let mut in_features = false;
    let mut total_bases = 0usize;

    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed == "//" {
            if !cur_id.is_empty() && !cur_seq.is_empty() {
                seqs.push(BioSequence {
                    id: std::mem::take(&mut cur_id),
                    description: std::mem::take(&mut cur_desc),
                    seq: std::mem::take(&mut cur_seq),
                    qual: None,
                    features: std::mem::take(&mut cur_feats),
                });
            }
            in_origin = false;
            in_features = false;
            continue;
        }
        if let Some(rest) = raw.strip_prefix("LOCUS") {
            let locus = rest.split_whitespace().next().unwrap_or("locus");
            locus.clone_into(&mut cur_id);
            in_origin = false;
            in_features = false;
            continue;
        }
        if let Some(rest) = raw.strip_prefix("DEFINITION") {
            rest.trim().trim_end_matches('.').clone_into(&mut cur_desc);
            in_origin = false;
            in_features = false;
            continue;
        }
        if raw.starts_with("FEATURES") {
            in_features = true;
            in_origin = false;
            continue;
        }
        if raw.starts_with("ORIGIN") {
            in_origin = true;
            in_features = false;
            continue;
        }
        if !raw.starts_with(' ') && !raw.is_empty() {
            in_features = false;
            in_origin = false;
        }

        if in_origin {
            for ch in raw.chars() {
                if ch.is_ascii_alphabetic() && total_bases < MAX_BIO_BASES {
                    cur_seq.push(ch.to_ascii_uppercase());
                    total_bases += 1;
                }
            }
        } else if in_features && cur_feats.len() < MAX_BIO_RECORDS {
            if raw.starts_with("     ") && !raw.starts_with("      ") {
                let mut parts = trimmed.split_whitespace();
                if let (Some(ftype), Some(loc)) = (parts.next(), parts.next())
                    && let Some((start, end, strand)) = parse_genbank_location(loc)
                {
                    cur_feats.push(GenomicFeature {
                        seqid: if cur_id.is_empty() {
                            "locus".to_owned()
                        } else {
                            cur_id.clone()
                        },
                        source: "GenBank".to_owned(),
                        feature_type: ftype.to_owned(),
                        start,
                        end,
                        score: None,
                        strand,
                        phase: None,
                        attributes: BTreeMap::new(),
                    });
                }
            } else if let Some(qual) = trimmed.strip_prefix('/')
                && let Some(last) = cur_feats.last_mut()
                && let Some((k, v)) = qual.split_once('=')
            {
                let clean_v = v.trim().trim_matches('"').to_owned();
                let key = match k {
                    "gene" => "Name",
                    "locus_tag" => "ID",
                    other => other,
                };
                last.attributes.insert(key.to_owned(), clean_v);
            }
        }
    }

    if !cur_id.is_empty() && !cur_seq.is_empty() && seqs.len() < MAX_BIO_RECORDS {
        seqs.push(BioSequence {
            id: cur_id,
            description: cur_desc,
            seq: cur_seq,
            qual: None,
            features: cur_feats,
        });
    }
    if seqs.is_empty() {
        return Err(Error::codec("gbk", "no GenBank LOCUS/ORIGIN records found"));
    }
    Ok(BioDocument {
        source_format: Format::Genbank,
        payload: BioPayload::Sequences(seqs),
    })
}

fn parse_genbank_location(loc: &str) -> Option<(u64, u64, char)> {
    let (strand, inner) = if let Some(rest) = loc.strip_prefix("complement(") {
        ('-', rest.trim_end_matches(')'))
    } else {
        ('+', loc)
    };
    let inner = inner
        .strip_prefix("join(")
        .map_or(inner, |r| r.trim_end_matches(')'));
    let first = inner.split(',').next()?;
    let last = inner.split(',').next_back()?;
    let start_str = first.split("..").next()?.trim_matches(|c: char| !c.is_ascii_digit());
    let end_str = last
        .rsplit("..")
        .next()?
        .trim_matches(|c: char| !c.is_ascii_digit());
    let start = start_str.parse::<u64>().ok()?;
    let end = end_str.parse::<u64>().ok()?.max(start);
    Some((start.max(1), end.max(1), strand))
}

fn parse_gff3(text: &str) -> Result<BioDocument> {
    let mut feats = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "##FASTA" {
            break;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 8 {
            continue;
        }
        let Ok(start) = cols[3].trim().parse::<u64>() else {
            continue;
        };
        let Ok(end) = cols[4].trim().parse::<u64>() else {
            continue;
        };
        let score = cols[5].trim().parse::<f64>().ok().filter(|v| v.is_finite());
        let strand = cols[6].trim().chars().next().filter(|c| matches!(c, '+' | '-' | '.')).unwrap_or('.');
        let phase = cols[7].trim().parse::<u8>().ok().filter(|p| *p <= 2);
        let mut attributes = BTreeMap::new();
        if let Some(attr_col) = cols.get(8) {
            for part in attr_col.split(';') {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                if let Some((k, v)) = part.split_once('=') {
                    attributes.insert(k.trim().to_owned(), v.trim().trim_matches('"').to_owned());
                } else if let Some((k, v)) = part.split_once(' ') {
                    attributes.insert(k.trim().to_owned(), v.trim().trim_matches('"').to_owned());
                }
            }
        }
        feats.push(GenomicFeature {
            seqid: cols[0].trim().to_owned(),
            source: cols[1].trim().to_owned(),
            feature_type: cols[2].trim().to_owned(),
            start: start.max(1),
            end: end.max(start.max(1)),
            score,
            strand,
            phase,
            attributes,
        });
        if feats.len() >= MAX_BIO_RECORDS {
            break;
        }
    }
    if feats.is_empty() {
        return Err(Error::codec("gff3", "no valid GFF3/GTF genomic features found"));
    }
    Ok(BioDocument {
        source_format: Format::Gff3,
        payload: BioPayload::Features(feats),
    })
}

fn parse_bed(text: &str) -> Result<BioDocument> {
    let mut feats = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty()
            || line.starts_with('#')
            || line.starts_with("track ")
            || line.starts_with("browser ")
        {
            continue;
        }
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        let Ok(start0) = cols[1].parse::<u64>() else {
            continue;
        };
        let Ok(end) = cols[2].parse::<u64>() else {
            continue;
        };
        let mut attributes = BTreeMap::new();
        if let Some(name) = cols.get(3)
            && *name != "."
        {
            attributes.insert("Name".to_owned(), (*name).to_owned());
            attributes.insert("ID".to_owned(), (*name).to_owned());
        }
        let score = cols
            .get(4)
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite());
        let strand = cols
            .get(5)
            .and_then(|s| s.chars().next())
            .filter(|c| matches!(c, '+' | '-' | '.'))
            .unwrap_or('.');
        let start1 = start0.saturating_add(1);
        feats.push(GenomicFeature {
            seqid: cols[0].to_owned(),
            source: "BED".to_owned(),
            feature_type: "region".to_owned(),
            start: start1,
            end: end.max(start1),
            score,
            strand,
            phase: None,
            attributes,
        });
        if feats.len() >= MAX_BIO_RECORDS {
            break;
        }
    }
    if feats.is_empty() {
        return Err(Error::codec("bed", "no valid BED genomic intervals found"));
    }
    Ok(BioDocument {
        source_format: Format::Bed,
        payload: BioPayload::Features(feats),
    })
}

fn parse_biovcf(text: &str) -> Result<BioDocument> {
    let mut vars = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 5 {
            continue;
        }
        let Ok(pos) = cols[1].trim().parse::<u64>() else {
            continue;
        };
        let id = cols[2].trim().to_owned();
        let reference = cols[3].trim().to_ascii_uppercase();
        let alt = cols[4].trim().to_ascii_uppercase();
        let qual = cols
            .get(5)
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite());
        let filter = cols
            .get(6)
            .map_or("PASS", |s| s.trim())
            .to_owned();
        let info = cols
            .get(7)
            .map_or(".", |s| s.trim())
            .to_owned();
        let extra_cols: Vec<String> = cols
            .iter()
            .skip(8)
            .map(|s| s.trim().to_owned())
            .collect();
        vars.push(GenomicVariant {
            chrom: cols[0].trim().to_owned(),
            pos: pos.max(1),
            id,
            reference,
            alt,
            qual,
            filter,
            info,
            extra_cols,
        });
        if vars.len() >= MAX_BIO_RECORDS {
            break;
        }
    }
    if vars.is_empty() {
        return Err(Error::codec("biovcf", "no valid BioVCF variant records found"));
    }
    Ok(BioDocument {
        source_format: Format::BioVcf,
        payload: BioPayload::Variants(vars),
    })
}

#[expect(clippy::too_many_lines, reason = "parses fixed-width PDB HEADER, ATOM, HETATM, and CONECT records")]
fn parse_pdb(text: &str) -> Result<BioDocument> {
    let mut title = String::new();
    let mut header_lines = Vec::new();
    let mut atoms = Vec::new();
    let mut serial_to_idx: BTreeMap<u32, usize> = BTreeMap::new();
    let mut raw_conect: Vec<(u32, u32)> = Vec::new();

    for line in text.lines() {
        if line.starts_with("TITLE ") || line.starts_with("HEADER") {
            header_lines.push(line.to_owned());
            if title.is_empty() && line.len() > 10 {
                line[10..].trim().clone_into(&mut title);
            }
            continue;
        }
        if line.starts_with("REMARK") || line.starts_with("AUTHOR") || line.starts_with("COMPND") {
            if header_lines.len() < 32 {
                header_lines.push(line.to_owned());
            }
            continue;
        }
        if (line.starts_with("ATOM  ") || line.starts_with("HETATM")) && atoms.len() < MAX_BIO_ATOMS {
            let is_hetatm = line.starts_with("HETATM");
            let serial = slice_str(line, 6, 11)
                .trim()
                .parse::<u32>()
                .unwrap_or((atoms.len() + 1) as u32);
            let name = slice_str(line, 12, 16).trim().to_owned();
            let res_name = slice_str(line, 17, 20).trim().to_owned();
            let chain = slice_str(line, 21, 22).trim().to_owned();
            let res_seq = slice_str(line, 22, 26).trim().parse::<i32>().unwrap_or(1);
            let Ok(x) = slice_str(line, 30, 38).trim().parse::<f64>() else {
                continue;
            };
            let Ok(y) = slice_str(line, 38, 46).trim().parse::<f64>() else {
                continue;
            };
            let Ok(z) = slice_str(line, 46, 54).trim().parse::<f64>() else {
                continue;
            };
            if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                continue;
            }
            let occupancy = slice_str(line, 54, 60).trim().parse::<f64>().unwrap_or(1.0);
            let b_factor = slice_str(line, 60, 66).trim().parse::<f64>().unwrap_or(0.0);
            let raw_el = slice_str(line, 76, 78).trim();
            let element = if raw_el.is_empty() {
                infer_element_from_atom_name(&name)
            } else {
                normalize_element(raw_el)
            };
            let idx = atoms.len();
            serial_to_idx.insert(serial, idx);
            atoms.push(BioAtom {
                serial,
                name,
                res_name,
                chain: if chain.is_empty() { "A".to_owned() } else { chain },
                res_seq,
                x,
                y,
                z,
                occupancy,
                b_factor,
                element,
                is_hetatm,
            });
        } else if line.starts_with("CONECT") && raw_conect.len() < MAX_BIO_BONDS {
            let nums: Vec<u32> = line[6..]
                .split_whitespace()
                .filter_map(|t| t.parse::<u32>().ok())
                .collect();
            if nums.len() >= 2 {
                let a = nums[0];
                for &b in &nums[1..] {
                    if a < b {
                        raw_conect.push((a, b));
                    }
                }
            }
        }
    }

    if atoms.is_empty() {
        return Err(Error::codec("pdb", "no ATOM or HETATM coordinates found in PDB"));
    }

    let mut bonds: Vec<BioBond> = Vec::new();
    let mut seen = BTreeSet::new();
    for (sa, sb) in raw_conect {
        if let (Some(&ia), Some(&ib)) = (serial_to_idx.get(&sa), serial_to_idx.get(&sb)) {
            let pair = if ia < ib { (ia, ib) } else { (ib, ia) };
            if pair.0 != pair.1 && seen.insert(pair) {
                bonds.push(BioBond {
                    a: pair.0,
                    b: pair.1,
                    order: 1,
                });
            }
        }
    }
    if bonds.is_empty() {
        bonds = infer_covalent_bonds(&atoms);
    }

    if title.is_empty() {
        "PDB_Structure".clone_into(&mut title);
    }
    Ok(BioDocument {
        source_format: Format::Pdb,
        payload: BioPayload::Molecules(vec![BioMolecule {
            title,
            header_lines,
            atoms,
            bonds,
            properties: BTreeMap::new(),
        }]),
    })
}

#[expect(clippy::too_many_lines, reason = "parses mmCIF data blocks and _atom_site loops")]
fn parse_mmcif(text: &str) -> Result<BioDocument> {
    let mut title = String::new();
    let mut atoms = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i].trim();
        if let Some(rest) = line.strip_prefix("data_")
            && title.is_empty()
        {
            rest.trim().clone_into(&mut title);
        }
        if line == "loop_" {
            let mut cols: Vec<String> = Vec::new();
            i += 1;
            while i < lines.len() {
                let l = lines[i].trim();
                if l.starts_with('_') {
                    cols.push(l.to_owned());
                    i += 1;
                } else {
                    break;
                }
            }
            let is_atom_site = cols.iter().any(|c| c.starts_with("_atom_site."));
            if is_atom_site && !cols.is_empty() {
                let col_idx = |name: &str| cols.iter().position(|c| c == name);
                let idx_group = col_idx("_atom_site.group_PDB");
                let idx_id = col_idx("_atom_site.id");
                let idx_el = col_idx("_atom_site.type_symbol");
                let idx_atom = col_idx("_atom_site.label_atom_id").or_else(|| col_idx("_atom_site.auth_atom_id"));
                let idx_res = col_idx("_atom_site.label_comp_id").or_else(|| col_idx("_atom_site.auth_comp_id"));
                let idx_chain = col_idx("_atom_site.auth_asym_id").or_else(|| col_idx("_atom_site.label_asym_id"));
                let idx_seq = col_idx("_atom_site.auth_seq_id").or_else(|| col_idx("_atom_site.label_seq_id"));
                let idx_x = col_idx("_atom_site.Cartn_x");
                let idx_y = col_idx("_atom_site.Cartn_y");
                let idx_z = col_idx("_atom_site.Cartn_z");
                let idx_occ = col_idx("_atom_site.occupancy");
                let idx_b = col_idx("_atom_site.B_iso_or_equiv");

                while i < lines.len() && atoms.len() < MAX_BIO_ATOMS {
                    let row = lines[i].trim();
                    if row.is_empty() || row.starts_with('#') || row == "loop_" || row.starts_with('_') || row.starts_with("data_") {
                        break;
                    }
                    let toks = split_cif_tokens(row);
                    if toks.len() >= cols.len() {
                        let get = |opt: Option<usize>| opt.and_then(|k| toks.get(k)).map_or("", String::as_str);
                        if let (Ok(x), Ok(y), Ok(z)) = (
                            get(idx_x).parse::<f64>(),
                            get(idx_y).parse::<f64>(),
                            get(idx_z).parse::<f64>(),
                        ) && x.is_finite()
                            && y.is_finite()
                            && z.is_finite()
                        {
                            let name = get(idx_atom).to_owned();
                            let raw_el = get(idx_el);
                            let element = if raw_el.is_empty() || raw_el == "?" || raw_el == "." {
                                infer_element_from_atom_name(&name)
                            } else {
                                normalize_element(raw_el)
                            };
                            let chain_raw = get(idx_chain);
                            let chain = if chain_raw.is_empty() || chain_raw == "." || chain_raw == "?" {
                                "A".to_owned()
                            } else {
                                chain_raw.to_owned()
                            };
                            atoms.push(BioAtom {
                                serial: get(idx_id).parse::<u32>().unwrap_or((atoms.len() + 1) as u32),
                                name: if name.is_empty() { element.clone() } else { name },
                                res_name: {
                                    let r = get(idx_res);
                                    if r.is_empty() { "UNK".to_owned() } else { r.to_owned() }
                                },
                                chain,
                                res_seq: get(idx_seq).parse::<i32>().unwrap_or(1),
                                x,
                                y,
                                z,
                                occupancy: get(idx_occ).parse::<f64>().unwrap_or(1.0),
                                b_factor: get(idx_b).parse::<f64>().unwrap_or(0.0),
                                element,
                                is_hetatm: get(idx_group).eq_ignore_ascii_case("HETATM"),
                            });
                        }
                    }
                    i += 1;
                }
                continue;
            }
        }
        i += 1;
    }

    if atoms.is_empty() {
        return Err(Error::codec("mmcif", "no _atom_site coordinates found in mmCIF"));
    }
    let bonds = infer_covalent_bonds(&atoms);
    if title.is_empty() {
        "mmCIF_Structure".clone_into(&mut title);
    }
    Ok(BioDocument {
        source_format: Format::Mmcif,
        payload: BioPayload::Molecules(vec![BioMolecule {
            title,
            header_lines: Vec::new(),
            atoms,
            bonds,
            properties: BTreeMap::new(),
        }]),
    })
}

fn split_cif_tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b'\'' || bytes[i] == b'"' {
            let quote = bytes[i];
            i += 1;
            let start = i;
            while i < bytes.len() && bytes[i] != quote {
                i += 1;
            }
            out.push(line[start..i].to_owned());
            if i < bytes.len() {
                i += 1;
            }
        } else {
            let start = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push(line[start..i].to_owned());
        }
    }
    out
}

#[expect(clippy::too_many_lines, reason = "parses both MDL V2000 and V3000 multi-molecule SDF/MOL blocks")]
fn parse_sdf(text: &str) -> Result<BioDocument> {
    let mut mols = Vec::new();
    let mut total_atoms = 0usize;

    for raw_block in text.split("$$$$") {
        let lines: Vec<&str> = raw_block.lines().collect();
        // Skip leading completely empty blocks after final $$$$.
        if lines.iter().all(|l| l.trim().is_empty()) {
            continue;
        }
        let first_non_empty = lines.iter().position(|l| !l.trim().is_empty()).unwrap_or(0);
        // Keep exact 3-line header alignment if title line is blank before counts line.
        let base = if first_non_empty >= 3 && lines[first_non_empty].contains("V2000") {
            first_non_empty.saturating_sub(3)
        } else {
            0
        };
        if lines.len() < base + 4 {
            continue;
        }
        let title = lines[base].trim().to_owned();
        let counts_line = lines[base + 3];
        let mut atoms = Vec::new();
        let mut bonds = Vec::new();
        let mut properties = BTreeMap::new();

        if counts_line.contains("V3000") {
            let mut in_atom = false;
            let mut in_bond = false;
            for line in &lines[base + 4..] {
                let t = line.trim();
                if t.starts_with("M  V30 BEGIN ATOM") {
                    in_atom = true;
                    continue;
                }
                if t.starts_with("M  V30 END ATOM") {
                    in_atom = false;
                    continue;
                }
                if t.starts_with("M  V30 BEGIN BOND") {
                    in_bond = true;
                    continue;
                }
                if t.starts_with("M  V30 END BOND") {
                    in_bond = false;
                    continue;
                }
                if in_atom && let Some(rest) = t.strip_prefix("M  V30 ") {
                    let toks: Vec<&str> = rest.split_whitespace().collect();
                    if toks.len() >= 6
                        && total_atoms < MAX_BIO_ATOMS
                        && let (Ok(x), Ok(y), Ok(z)) = (
                            toks[2].parse::<f64>(),
                            toks[3].parse::<f64>(),
                            toks[4].parse::<f64>(),
                        )
                        && x.is_finite()
                        && y.is_finite()
                        && z.is_finite()
                    {
                        let el = normalize_element(toks[1]);
                        atoms.push(BioAtom {
                            serial: (atoms.len() + 1) as u32,
                            name: el.clone(),
                            res_name: "MOL".to_owned(),
                            chain: "A".to_owned(),
                            res_seq: 1,
                            x,
                            y,
                            z,
                            occupancy: 1.0,
                            b_factor: 0.0,
                            element: el,
                            is_hetatm: false,
                        });
                        total_atoms += 1;
                    }
                } else if in_bond && let Some(rest) = t.strip_prefix("M  V30 ") {
                    let toks: Vec<&str> = rest.split_whitespace().collect();
                    if toks.len() >= 4
                        && let (Ok(ord), Ok(a), Ok(b)) = (
                            toks[1].parse::<u8>(),
                            toks[2].parse::<usize>(),
                            toks[3].parse::<usize>(),
                        )
                        && a >= 1
                        && b >= 1
                        && a <= atoms.len()
                        && b <= atoms.len()
                        && a != b
                    {
                        bonds.push(BioBond {
                            a: a - 1,
                            b: b - 1,
                            order: ord.clamp(1, 4),
                        });
                    }
                }
            }
        } else {
            let n_atoms = slice_str(counts_line, 0, 3)
                .trim()
                .parse::<usize>()
                .or_else(|_| {
                    counts_line
                        .split_whitespace()
                        .next()
                        .unwrap_or("0")
                        .parse::<usize>()
                })
                .unwrap_or(0)
                .min(MAX_BIO_ATOMS.saturating_sub(total_atoms));
            let n_bonds = slice_str(counts_line, 3, 6)
                .trim()
                .parse::<usize>()
                .or_else(|_| {
                    counts_line
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or("0")
                        .parse::<usize>()
                })
                .unwrap_or(0)
                .min(MAX_BIO_BONDS);

            let atom_start = base + 4;
            for line in lines.iter().skip(atom_start).take(n_atoms) {
                let toks: Vec<&str> = line.split_whitespace().collect();
                if toks.len() < 4 {
                    continue;
                }
                if let (Ok(x), Ok(y), Ok(z)) = (
                    toks[0].parse::<f64>(),
                    toks[1].parse::<f64>(),
                    toks[2].parse::<f64>(),
                ) && x.is_finite()
                    && y.is_finite()
                    && z.is_finite()
                {
                    let el = normalize_element(toks[3]);
                    atoms.push(BioAtom {
                        serial: (atoms.len() + 1) as u32,
                        name: el.clone(),
                        res_name: "MOL".to_owned(),
                        chain: "A".to_owned(),
                        res_seq: 1,
                        x,
                        y,
                        z,
                        occupancy: 1.0,
                        b_factor: 0.0,
                        element: el,
                        is_hetatm: false,
                    });
                    total_atoms += 1;
                }
            }
            let bond_start = atom_start + n_atoms;
            for line in lines.iter().skip(bond_start).take(n_bonds) {
                let a = slice_str(line, 0, 3)
                    .trim()
                    .parse::<usize>()
                    .or_else(|_| line.split_whitespace().next().unwrap_or("0").parse::<usize>())
                    .unwrap_or(0);
                let b = slice_str(line, 3, 6)
                    .trim()
                    .parse::<usize>()
                    .or_else(|_| line.split_whitespace().nth(1).unwrap_or("0").parse::<usize>())
                    .unwrap_or(0);
                let ord = slice_str(line, 6, 9)
                    .trim()
                    .parse::<u8>()
                    .or_else(|_| line.split_whitespace().nth(2).unwrap_or("1").parse::<u8>())
                    .unwrap_or(1);
                if a >= 1 && b >= 1 && a <= atoms.len() && b <= atoms.len() && a != b {
                    bonds.push(BioBond {
                        a: a - 1,
                        b: b - 1,
                        order: ord.clamp(1, 4),
                    });
                }
            }
        }

        // Parse <TAG> data properties after M  END.
        let mut idx = base + 4;
        while idx < lines.len() {
            let t = lines[idx].trim();
            if (t.starts_with("> <") || t.starts_with(">  <"))
                && let Some(start) = t.find('<')
                && let Some(end) = t[start + 1..].find('>')
            {
                let tag = t[start + 1..start + 1 + end].trim().to_owned();
                let mut val_lines = Vec::new();
                idx += 1;
                while idx < lines.len() && !lines[idx].trim().is_empty() {
                    val_lines.push(lines[idx].trim());
                    idx += 1;
                }
                if !tag.is_empty() {
                    properties.insert(tag, val_lines.join(" "));
                }
                continue;
            }
            idx += 1;
        }

        if !atoms.is_empty() {
            mols.push(BioMolecule {
                title: if title.is_empty() {
                    format!("Molecule_{}", mols.len() + 1)
                } else {
                    title
                },
                header_lines: Vec::new(),
                atoms,
                bonds,
                properties,
            });
            if mols.len() >= MAX_BIO_RECORDS {
                break;
            }
        }
    }

    if mols.is_empty() {
        return Err(Error::codec("sdf", "no valid V2000/V3000 molecules found in SDF/MOL"));
    }
    Ok(BioDocument {
        source_format: Format::Sdf,
        payload: BioPayload::Molecules(mols),
    })
}

// ============================================================================
// Encoding Dispatch
// ============================================================================

fn encode_target(doc: &BioDocument, target: Format, quality: Option<u8>) -> Result<Vec<u8>> {
    match target {
        Format::Fasta => Ok(encode_fasta(doc).into_bytes()),
        Format::Fastq => Ok(encode_fastq(doc).into_bytes()),
        Format::Genbank => Ok(encode_genbank(doc).into_bytes()),
        Format::Gff3 => Ok(encode_gff3(doc).into_bytes()),
        Format::Bed => Ok(encode_bed(doc).into_bytes()),
        Format::BioVcf => Ok(encode_biovcf(doc).into_bytes()),
        Format::Pdb => Ok(encode_pdb(doc).into_bytes()),
        Format::Mmcif => Ok(encode_mmcif(doc).into_bytes()),
        Format::Sdf => Ok(encode_sdf(doc).into_bytes()),
        Format::Obj => encode_mol_obj(doc),
        Format::Stl => encode_mol_stl(doc),
        Format::Ply => encode_mol_ply(doc),
        Format::Xyz => encode_mol_xyz(doc),
        Format::Svg => Ok(render_bio_svg(doc, 960, 560).into_bytes()),
        Format::Png => render_bio_png(doc, 960, 560),
        Format::Webp | Format::Jpeg => {
            let png = render_bio_png(doc, 960, 560)?;
            let (out, _) = raster::process(&png, Format::Png, target, &[], quality)?;
            Ok(out)
        }
        Format::Html => Ok(encode_bio_html(doc).into_bytes()),
        Format::Markdown | Format::Pdf => {
            let md = encode_bio_markdown(doc);
            if target == Format::Markdown {
                Ok(md.into_bytes())
            } else {
                let (pdf, _) = document::process(Format::Markdown, md.as_bytes(), Format::Pdf, &[], quality)?;
                Ok(pdf)
            }
        }
        Format::Csv
        | Format::Tsv
        | Format::Xlsx
        | Format::JsonData
        | Format::Jsonl
        | Format::Yaml
        | Format::Toml
        | Format::XmlData
        | Format::Sql => {
            let csv = encode_bio_csv(doc);
            if target == Format::Csv {
                Ok(csv.into_bytes())
            } else {
                let (out, _) = data::process(Format::Csv, csv.as_bytes(), target, &[], quality)?;
                Ok(out)
            }
        }
        Format::Ascii => Ok(encode_bio_ascii(doc).into_bytes()),
        Format::Plist => {
            let mut info = AssetInspection::new(doc.source_format, 0);
            info.bio = Some(doc.inspect_info());
            Ok(formats_ext::encode_plist(&info).into_bytes())
        }
        Format::DataUri => {
            let raw = match &doc.payload {
                BioPayload::Molecules(_) => encode_pdb(doc),
                _ => encode_fasta(doc),
            };
            Ok(formats_ext::encode_data_uri(doc.source_format, raw.as_bytes()).into_bytes())
        }
        other => Err(Error::codec(
            other.extension(),
            format!("scientific/bio engine cannot export to {other}"),
        )),
    }
}

fn doc_as_sequences(doc: &BioDocument) -> Vec<BioSequence> {
    match &doc.payload {
        BioPayload::Sequences(seqs) => seqs.clone(),
        BioPayload::Features(feats) => feats
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let name = f
                    .attributes
                    .get("Name")
                    .or_else(|| f.attributes.get("ID"))
                    .cloned()
                    .unwrap_or_else(|| format!("{}_{}", f.feature_type, i + 1));
                let span = (f.end.saturating_sub(f.start).saturating_add(1) as usize).clamp(1, 240);
                BioSequence {
                    id: name,
                    description: format!("{}:{}-{} ({})", f.seqid, f.start, f.end, f.strand),
                    seq: "N".repeat(span),
                    qual: None,
                    features: vec![f.clone()],
                }
            })
            .collect(),
        BioPayload::Variants(vars) => vars
            .iter()
            .map(|v| BioSequence {
                id: if v.id == "." || v.id.is_empty() {
                    format!("{}_{}", v.chrom, v.pos)
                } else {
                    v.id.clone()
                },
                description: format!("{}:{} ref={} alt={} filter={}", v.chrom, v.pos, v.reference, v.alt, v.filter),
                seq: if v.alt.is_empty() || v.alt == "." {
                    v.reference.clone()
                } else {
                    v.alt.split(',').next().unwrap_or(&v.reference).to_owned()
                },
                qual: None,
                features: Vec::new(),
            })
            .collect(),
        BioPayload::Molecules(mols) => mols
            .iter()
            .flat_map(molecule_to_fasta_sequences)
            .collect(),
    }
}

fn molecule_to_fasta_sequences(mol: &BioMolecule) -> Vec<BioSequence> {
    let mut by_chain: BTreeMap<String, Vec<(i32, String)>> = BTreeMap::new();
    let mut seen_res = BTreeSet::new();
    for atom in &mol.atoms {
        if atom.is_hetatm || atom.res_name.eq_ignore_ascii_case("HOH") {
            continue;
        }
        if let Some(aa) = three_to_one_aa(&atom.res_name) {
            let key = (atom.chain.clone(), atom.res_seq);
            if seen_res.insert(key) {
                by_chain
                    .entry(atom.chain.clone())
                    .or_default()
                    .push((atom.res_seq, aa.to_string()));
            }
        }
    }
    if by_chain.is_empty() {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for a in &mol.atoms {
            *counts.entry(normalize_element(&a.element)).or_insert(0) += 1;
        }
        let formula = format_hill_formula(&counts);
        return vec![BioSequence {
            id: sanitize_piece(&mol.title),
            description: format!("molecule formula={formula} atoms={}", mol.atoms.len()),
            seq: if formula.is_empty() {
                "X".to_owned()
            } else {
                formula.chars().filter(char::is_ascii_alphabetic).collect()
            },
            qual: None,
            features: Vec::new(),
        }];
    }
    by_chain
        .into_iter()
        .map(|(chain, mut list)| {
            list.sort_by_key(|(seq, _)| *seq);
            let seq: String = list.into_iter().map(|(_, aa)| aa).collect();
            BioSequence {
                id: format!("{}_{chain}", sanitize_piece(&mol.title)),
                description: format!("chain {chain} extracted from {}", mol.title),
                seq,
                qual: None,
                features: Vec::new(),
            }
        })
        .collect()
}

fn encode_fasta(doc: &BioDocument) -> String {
    let seqs = doc_as_sequences(doc);
    let mut out = String::new();
    for s in seqs {
        if s.description.is_empty() {
            let _ = writeln!(out, ">{}", s.id);
        } else {
            let _ = writeln!(out, ">{} {}", s.id, s.description);
        }
        let bytes = s.seq.as_bytes();
        if bytes.is_empty() {
            out.push_str("N\n");
        } else {
            for chunk in bytes.chunks(60) {
                out.push_str(&String::from_utf8_lossy(chunk));
                out.push('\n');
            }
        }
    }
    out
}

fn encode_fastq(doc: &BioDocument) -> String {
    let seqs = doc_as_sequences(doc);
    let mut out = String::new();
    for s in seqs {
        if s.description.is_empty() {
            let _ = writeln!(out, "@{}", s.id);
        } else {
            let _ = writeln!(out, "@{} {}", s.id, s.description);
        }
        let seq = if s.seq.is_empty() { "N" } else { s.seq.as_str() };
        let _ = writeln!(out, "{seq}");
        out.push_str("+\n");
        if let Some(q) = &s.qual
            && q.len() == seq.len()
        {
            let _ = writeln!(out, "{q}");
        } else {
            let _ = writeln!(out, "{}", "I".repeat(seq.len()));
        }
    }
    out
}

fn encode_genbank(doc: &BioDocument) -> String {
    let seqs = doc_as_sequences(doc);
    let mut out = String::new();
    for s in seqs {
        let seq_lower = if s.seq.is_empty() {
            "n".to_owned()
        } else {
            s.seq.to_ascii_lowercase()
        };
        let locus = sanitize_piece(&s.id);
        let _ = writeln!(
            out,
            "LOCUS       {:<16} {:>7} bp    DNA     linear   UNA 01-JAN-2026",
            &locus[..locus.len().min(16)],
            seq_lower.len()
        );
        let def = if s.description.is_empty() {
            s.id.as_str()
        } else {
            s.description.as_str()
        };
        let _ = writeln!(out, "DEFINITION  {def}.");
        let _ = writeln!(out, "ACCESSION   {locus}");
        out.push_str("FEATURES             Location/Qualifiers\n");
        if s.features.is_empty() {
            let _ = writeln!(out, "     source          1..{}", seq_lower.len());
            let _ = writeln!(out, "                     /label=\"{}\"", s.id);
        } else {
            for f in &s.features {
                let loc = if f.strand == '-' {
                    format!("complement({}..{})", f.start, f.end)
                } else {
                    format!("{}..{}", f.start, f.end)
                };
                let _ = writeln!(out, "     {:<15} {loc}", f.feature_type);
                for (k, v) in &f.attributes {
                    let _ = writeln!(out, "                     /{k}=\"{v}\"");
                }
            }
        }
        out.push_str("ORIGIN\n");
        let bytes = seq_lower.as_bytes();
        for (row_idx, chunk) in bytes.chunks(60).enumerate() {
            let pos = row_idx * 60 + 1;
            let _ = write!(out, "{pos:>9}");
            for group in chunk.chunks(10) {
                out.push(' ');
                out.push_str(&String::from_utf8_lossy(group));
            }
            out.push('\n');
        }
        out.push_str("//\n");
    }
    out
}

fn doc_as_features(doc: &BioDocument) -> Vec<GenomicFeature> {
    match &doc.payload {
        BioPayload::Features(f) => f.clone(),
        BioPayload::Sequences(seqs) => {
            let mut out = Vec::new();
            for s in seqs {
                if s.features.is_empty() {
                    let mut attrs = BTreeMap::new();
                    attrs.insert("ID".to_owned(), s.id.clone());
                    attrs.insert("Name".to_owned(), s.id.clone());
                    if !s.description.is_empty() {
                        attrs.insert("Note".to_owned(), s.description.replace(';', ","));
                    }
                    out.push(GenomicFeature {
                        seqid: s.id.clone(),
                        source: "Export2".to_owned(),
                        feature_type: "region".to_owned(),
                        start: 1,
                        end: (s.seq.len() as u64).max(1),
                        score: s.qual.as_deref().and_then(mean_phred_str),
                        strand: '+',
                        phase: None,
                        attributes: attrs,
                    });
                } else {
                    out.extend(s.features.iter().cloned());
                }
            }
            out
        }
        BioPayload::Variants(vars) => vars
            .iter()
            .map(|v| {
                let mut attrs = BTreeMap::new();
                attrs.insert("ID".to_owned(), v.id.clone());
                attrs.insert("Ref".to_owned(), v.reference.clone());
                attrs.insert("Alt".to_owned(), v.alt.clone());
                attrs.insert("Filter".to_owned(), v.filter.clone());
                GenomicFeature {
                    seqid: v.chrom.clone(),
                    source: "BioVCF".to_owned(),
                    feature_type: if v.reference.len() == 1 && v.alt.len() == 1 {
                        "SNV".to_owned()
                    } else {
                        "INDEL".to_owned()
                    },
                    start: v.pos,
                    end: v.pos + (v.reference.len().saturating_sub(1) as u64),
                    score: v.qual,
                    strand: '+',
                    phase: None,
                    attributes: attrs,
                }
            })
            .collect(),
        BioPayload::Molecules(mols) => mols
            .iter()
            .map(|m| {
                let mut attrs = BTreeMap::new();
                attrs.insert("ID".to_owned(), m.title.clone());
                GenomicFeature {
                    seqid: sanitize_piece(&m.title),
                    source: "Structure".to_owned(),
                    feature_type: "polypeptide".to_owned(),
                    start: 1,
                    end: (m.atoms.len() as u64).max(1),
                    score: None,
                    strand: '+',
                    phase: None,
                    attributes: attrs,
                }
            })
            .collect(),
    }
}

fn encode_gff3(doc: &BioDocument) -> String {
    let feats = doc_as_features(doc);
    let mut out = String::from("##gff-version 3\n");
    for f in feats {
        let score = f
            .score
            .map_or_else(|| ".".to_owned(), |s| format!("{s:.2}"));
        let phase = f
            .phase
            .map_or_else(|| ".".to_owned(), |p| p.to_string());
        let attrs = if f.attributes.is_empty() {
            ".".to_owned()
        } else {
            f.attributes
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(";")
        };
        let _ = writeln!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{score}\t{}\t{phase}\t{attrs}",
            f.seqid, f.source, f.feature_type, f.start, f.end, f.strand
        );
    }
    out
}

fn encode_bed(doc: &BioDocument) -> String {
    let feats = doc_as_features(doc);
    let mut out = String::new();
    for f in feats {
        let start0 = f.start.saturating_sub(1);
        let name = f
            .attributes
            .get("Name")
            .or_else(|| f.attributes.get("ID"))
            .cloned()
            .unwrap_or_else(|| f.feature_type.clone())
            .replace(char::is_whitespace, "_");
        let score = f
            .score
            .map_or(0u32, |s| s.clamp(0.0, 1000.0).round() as u32);
        let _ = writeln!(
            out,
            "{}\t{start0}\t{}\t{name}\t{score}\t{}",
            f.seqid, f.end, f.strand
        );
    }
    out
}

fn encode_biovcf(doc: &BioDocument) -> String {
    let mut out = String::from("##fileformat=VCFv4.2\n##source=Export2\n#CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\n");
    match &doc.payload {
        BioPayload::Variants(vars) => {
            for v in vars {
                let q = v
                    .qual
                    .map_or_else(|| ".".to_owned(), |q| format!("{q:.1}"));
                let _ = write!(
                    out,
                    "{}\t{}\t{}\t{}\t{}\t{q}\t{}\t{}",
                    v.chrom, v.pos, v.id, v.reference, v.alt, v.filter, v.info
                );
                for extra in &v.extra_cols {
                    out.push('\t');
                    out.push_str(extra);
                }
                out.push('\n');
            }
        }
        BioPayload::Sequences(seqs) => {
            for s in seqs {
                let base = s
                    .seq
                    .chars()
                    .next()
                    .filter(|c| matches!(c, 'A' | 'C' | 'G' | 'T' | 'N'))
                    .unwrap_or('N');
                let qual = s
                    .qual
                    .as_deref()
                    .and_then(mean_phred_str)
                    .map_or_else(|| ".".to_owned(), |q| format!("{q:.1}"));
                let _ = writeln!(
                    out,
                    "{}\t1\t.\t{base}\t.\t{qual}\tPASS\tLEN={}",
                    s.id,
                    s.seq.len()
                );
            }
        }
        BioPayload::Features(feats) => {
            for f in feats {
                let id = f
                    .attributes
                    .get("ID")
                    .or_else(|| f.attributes.get("Name"))
                    .map_or(".", String::as_str);
                let qual = f
                    .score
                    .map_or_else(|| ".".to_owned(), |q| format!("{q:.1}"));
                let _ = writeln!(
                    out,
                    "{}\t{}\t{id}\tN\t<{}>\t{qual}\tPASS\tEND={}",
                    f.seqid, f.start, f.feature_type, f.end
                );
            }
        }
        BioPayload::Molecules(_) => {}
    }
    out
}

fn encode_pdb(doc: &BioDocument) -> String {
    let BioPayload::Molecules(mols) = &doc.payload else {
        return String::from("HEADER    EMPTY\nEND\n");
    };
    let mut out = String::new();
    let title = mols
        .first()
        .map_or("EXPORT2", |m| m.title.as_str());
    let _ = writeln!(out, "HEADER    {:<40}", &title[..title.len().min(40)]);
    let mut serial = 1u32;
    let mut serial_offset = 0usize;

    for (mol_idx, mol) in mols.iter().enumerate() {
        if mols.len() > 1 {
            let _ = writeln!(out, "MODEL     {:>4}", mol_idx + 1);
        }
        for atom in &mol.atoms {
            let rec = if atom.is_hetatm { "HETATM" } else { "ATOM  " };
            let name = format_pdb_atom_name(&atom.name);
            let res = if atom.res_name.is_empty() {
                "MOL"
            } else {
                &atom.res_name[..atom.res_name.len().min(3)]
            };
            let chain = atom.chain.chars().next().unwrap_or('A');
            let el = normalize_element(&atom.element);
            let _ = writeln!(
                out,
                "{rec}{:>5} {name} {:>3} {chain}{:>4}    {:>8.3}{:>8.3}{:>8.3}{:>6.2}{:>6.2}          {:>2}",
                serial.min(99_999),
                res,
                atom.res_seq.clamp(-999, 9999),
                atom.x.clamp(-999.999, 9999.999),
                atom.y.clamp(-999.999, 9999.999),
                atom.z.clamp(-999.999, 9999.999),
                atom.occupancy.clamp(0.0, 99.99),
                atom.b_factor.clamp(0.0, 999.99),
                &el[..el.len().min(2)]
            );
            serial = serial.saturating_add(1);
        }
        for b in &mol.bonds {
            let a_ser = serial_offset + b.a + 1;
            let b_ser = serial_offset + b.b + 1;
            if a_ser <= 99_999 && b_ser <= 99_999 {
                let _ = writeln!(out, "CONECT{a_ser:>5}{b_ser:>5}");
            }
        }
        serial_offset += mol.atoms.len();
        if mols.len() > 1 {
            out.push_str("ENDMDL\n");
        }
    }
    out.push_str("END\n");
    out
}

fn encode_mmcif(doc: &BioDocument) -> String {
    let BioPayload::Molecules(mols) = &doc.payload else {
        return String::from("data_empty\n#\n");
    };
    let name = sanitize_piece(mols.first().map_or("export2", |m| m.title.as_str()));
    let mut out = String::new();
    let _ = writeln!(out, "data_{name}");
    out.push_str("#\nloop_\n");
    out.push_str("_atom_site.group_PDB\n");
    out.push_str("_atom_site.id\n");
    out.push_str("_atom_site.type_symbol\n");
    out.push_str("_atom_site.label_atom_id\n");
    out.push_str("_atom_site.label_comp_id\n");
    out.push_str("_atom_site.auth_asym_id\n");
    out.push_str("_atom_site.auth_seq_id\n");
    out.push_str("_atom_site.Cartn_x\n");
    out.push_str("_atom_site.Cartn_y\n");
    out.push_str("_atom_site.Cartn_z\n");
    out.push_str("_atom_site.occupancy\n");
    out.push_str("_atom_site.B_iso_or_equiv\n");

    let mut serial = 1u32;
    for mol in mols {
        for atom in &mol.atoms {
            let group = if atom.is_hetatm { "HETATM" } else { "ATOM" };
            let el = normalize_element(&atom.element);
            let aname = if atom.name.is_empty() { el.as_str() } else { atom.name.as_str() };
            let res = if atom.res_name.is_empty() { "MOL" } else { atom.res_name.as_str() };
            let chain = if atom.chain.is_empty() { "A" } else { atom.chain.as_str() };
            let _ = writeln!(
                out,
                "{group} {serial} {el} {aname} {res} {chain} {} {:.3} {:.3} {:.3} {:.2} {:.2}",
                atom.res_seq, atom.x, atom.y, atom.z, atom.occupancy, atom.b_factor
            );
            serial = serial.saturating_add(1);
        }
    }
    out.push_str("#\n");
    out
}

fn encode_sdf(doc: &BioDocument) -> String {
    let BioPayload::Molecules(mols) = &doc.payload else {
        return String::new();
    };
    let mut out = String::new();
    for mol in mols {
        let n_atoms = mol.atoms.len().min(999);
        let valid_bonds: Vec<BioBond> = mol
            .bonds
            .iter()
            .copied()
            .filter(|b| b.a < n_atoms && b.b < n_atoms)
            .take(999)
            .collect();
        let _ = writeln!(out, "{}", mol.title);
        out.push_str("  Export2 3D\n\n");
        let _ = writeln!(
            out,
            "{:>3}{:>3}  0  0  0  0  0  0  0  0999 V2000",
            n_atoms,
            valid_bonds.len()
        );
        for atom in mol.atoms.iter().take(n_atoms) {
            let el = normalize_element(&atom.element);
            let _ = writeln!(
                out,
                "{:>10.4}{:>10.4}{:>10.4} {:<3} 0  0  0  0  0  0  0  0  0  0  0  0",
                atom.x,
                atom.y,
                atom.z,
                &el[..el.len().min(3)]
            );
        }
        for b in &valid_bonds {
            let _ = writeln!(out, "{:>3}{:>3}{:>3}  0  0  0  0", b.a + 1, b.b + 1, b.order);
        }
        out.push_str("M  END\n");
        for (k, v) in &mol.properties {
            let _ = writeln!(out, "> <{k}>\n{v}\n");
        }
        out.push_str("$$$$\n");
    }
    out
}

// ============================================================================
// 3D Mesh Exporters for Molecular Structures (OBJ, STL, PLY, XYZ)
// ============================================================================

type TriangleMesh = (Vec<[f32; 3]>, Vec<[usize; 3]>);

fn build_molecule_mesh(doc: &BioDocument) -> Result<TriangleMesh> {
    let BioPayload::Molecules(mols) = &doc.payload else {
        return Err(Error::codec("bio", "3D mesh export requires a molecular structure (PDB/mmCIF/SDF)"));
    };
    let mut verts: Vec<[f32; 3]> = Vec::new();
    let mut tris: Vec<[usize; 3]> = Vec::new();
    // Octahedron sphere approximation per atom (6 verts, 8 faces) for lightweight watertight 3D mesh.
    for mol in mols {
        for atom in mol.atoms.iter().take(4000) {
            let r = (covalent_radius(&atom.element) * 0.48) as f32;
            let cx = atom.x as f32;
            let cy = atom.y as f32;
            let cz = atom.z as f32;
            let base = verts.len();
            verts.push([cx + r, cy, cz]);
            verts.push([cx - r, cy, cz]);
            verts.push([cx, cy + r, cz]);
            verts.push([cx, cy - r, cz]);
            verts.push([cx, cy, cz + r]);
            verts.push([cx, cy, cz - r]);
            tris.extend_from_slice(&[
                [base, base + 2, base + 4],
                [base + 2, base + 1, base + 4],
                [base + 1, base + 3, base + 4],
                [base + 3, base, base + 4],
                [base + 2, base, base + 5],
                [base + 1, base + 2, base + 5],
                [base + 3, base + 1, base + 5],
                [base, base + 3, base + 5],
            ]);
        }
        // Connect covalent bonds as 6-sided 3D prisms for true ball-and-stick 3D-printable meshes.
        let atom_limit = mol.atoms.len().min(4000);
        for bond in mol.bonds.iter().take(6000) {
            if bond.a >= atom_limit || bond.b >= atom_limit {
                continue;
            }
            let p0 = [
                mol.atoms[bond.a].x as f32,
                mol.atoms[bond.a].y as f32,
                mol.atoms[bond.a].z as f32,
            ];
            let p1 = [
                mol.atoms[bond.b].x as f32,
                mol.atoms[bond.b].y as f32,
                mol.atoms[bond.b].z as f32,
            ];
            append_bond_prism(&mut verts, &mut tris, p0, p1, 0.14);
        }
    }
    if verts.is_empty() {
        return Err(Error::codec("bio", "no atoms available for 3D mesh export"));
    }
    Ok((verts, tris))
}

fn encode_mol_obj(doc: &BioDocument) -> Result<Vec<u8>> {
    let (verts, tris) = build_molecule_mesh(doc)?;
    let mut out = String::from("# Export2 Wavefront OBJ (Molecular Structure)\n");
    for v in &verts {
        let _ = writeln!(out, "v {:.4} {:.4} {:.4}", v[0], v[1], v[2]);
    }
    for t in &tris {
        let _ = writeln!(out, "f {} {} {}", t[0] + 1, t[1] + 1, t[2] + 1);
    }
    Ok(out.into_bytes())
}

fn encode_mol_stl(doc: &BioDocument) -> Result<Vec<u8>> {
    let (verts, tris) = build_molecule_mesh(doc)?;
    let mut out = Vec::with_capacity(84 + tris.len() * 50);
    let mut header = [0u8; 80];
    let tag = b"Export2 Binary STL Molecule";
    header[..tag.len()].copy_from_slice(tag);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(tris.len() as u32).to_le_bytes());
    for t in &tris {
        let a = verts[t[0]];
        let b = verts[t[1]];
        let c = verts[t[2]];
        let ux = b[0] - a[0];
        let uy = b[1] - a[1];
        let uz = b[2] - a[2];
        let vx = c[0] - a[0];
        let vy = c[1] - a[1];
        let vz = c[2] - a[2];
        let nx = uy * vz - uz * vy;
        let ny = uz * vx - ux * vz;
        let nz = ux * vy - uy * vx;
        let norm = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
        for val in [nx / norm, ny / norm, nz / norm] {
            out.extend_from_slice(&val.to_le_bytes());
        }
        for pt in [a, b, c] {
            for coord in pt {
                out.extend_from_slice(&coord.to_le_bytes());
            }
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    Ok(out)
}

fn encode_mol_ply(doc: &BioDocument) -> Result<Vec<u8>> {
    let (verts, tris) = build_molecule_mesh(doc)?;
    let mut out = format!(
        "ply\nformat ascii 1.0\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\nelement face {}\nproperty list uchar int vertex_indices\nend_header\n",
        verts.len(),
        tris.len()
    );
    for v in &verts {
        let _ = writeln!(out, "{:.4} {:.4} {:.4}", v[0], v[1], v[2]);
    }
    for t in &tris {
        let _ = writeln!(out, "3 {} {} {}", t[0], t[1], t[2]);
    }
    Ok(out.into_bytes())
}

fn encode_mol_xyz(doc: &BioDocument) -> Result<Vec<u8>> {
    let BioPayload::Molecules(mols) = &doc.payload else {
        return Err(Error::codec("xyz", "XYZ export requires a molecular structure"));
    };
    let mut out = String::new();
    for mol in mols {
        for a in &mol.atoms {
            let _ = writeln!(out, "{:.4} {:.4} {:.4}", a.x, a.y, a.z);
        }
    }
    Ok(out.into_bytes())
}

// ============================================================================
// Tabular, Markdown, HTML, and ASCII Encoders
// ============================================================================

fn encode_bio_csv(doc: &BioDocument) -> String {
    let mut out = String::new();
    match &doc.payload {
        BioPayload::Sequences(seqs) => {
            out.push_str("id,description,length,gc_pct,mean_phred,sequence_preview\n");
            for s in seqs {
                let (gc_n, acgtu) = gc_counts(&s.seq);
                let gc_pct = if acgtu > 0 {
                    format!("{:.2}", (gc_n as f64 / acgtu as f64) * 100.0)
                } else {
                    String::new()
                };
                let q = s
                    .qual
                    .as_deref()
                    .and_then(mean_phred_str)
                    .map_or_else(String::new, |v| format!("{v:.2}"));
                let prev: String = s.seq.chars().take(60).collect();
                let _ = writeln!(
                    out,
                    "{},{},{},{gc_pct},{q},{}",
                    csv_cell(&s.id),
                    csv_cell(&s.description),
                    s.seq.len(),
                    csv_cell(&prev)
                );
            }
        }
        BioPayload::Features(feats) => {
            out.push_str("seqid,source,type,start,end,length,score,strand,name\n");
            for f in feats {
                let name = f
                    .attributes
                    .get("Name")
                    .or_else(|| f.attributes.get("ID"))
                    .map_or("", String::as_str);
                let sc = f
                    .score
                    .map_or_else(String::new, |v| format!("{v:.2}"));
                let _ = writeln!(
                    out,
                    "{},{},{},{},{},{},{sc},{},{}",
                    csv_cell(&f.seqid),
                    csv_cell(&f.source),
                    csv_cell(&f.feature_type),
                    f.start,
                    f.end,
                    f.end.saturating_sub(f.start).saturating_add(1),
                    f.strand,
                    csv_cell(name)
                );
            }
        }
        BioPayload::Variants(vars) => {
            out.push_str("chrom,pos,id,ref,alt,qual,filter,info\n");
            for v in vars {
                let q = v
                    .qual
                    .map_or_else(String::new, |val| format!("{val:.2}"));
                let _ = writeln!(
                    out,
                    "{},{},{},{},{},{q},{},{}",
                    csv_cell(&v.chrom),
                    v.pos,
                    csv_cell(&v.id),
                    csv_cell(&v.reference),
                    csv_cell(&v.alt),
                    csv_cell(&v.filter),
                    csv_cell(&v.info)
                );
            }
        }
        BioPayload::Molecules(mols) => {
            out.push_str("molecule,serial,atom,residue,chain,res_seq,element,x,y,z,hetatm\n");
            for mol in mols {
                for a in &mol.atoms {
                    let _ = writeln!(
                        out,
                        "{},{},{},{},{},{},{},{:.4},{:.4},{:.4},{}",
                        csv_cell(&mol.title),
                        a.serial,
                        csv_cell(&a.name),
                        csv_cell(&a.res_name),
                        csv_cell(&a.chain),
                        a.res_seq,
                        csv_cell(&a.element),
                        a.x,
                        a.y,
                        a.z,
                        a.is_hetatm
                    );
                }
            }
        }
    }
    out
}

fn encode_bio_markdown(doc: &BioDocument) -> String {
    let info = doc.inspect_info();
    let mut out = format!("# Scientific Bio Report ({})\n\n", doc.source_format);
    let _ = writeln!(out, "- **Domain:** {}", info.domain);
    let _ = writeln!(out, "- **Type:** {}", info.molecule_type);
    let _ = writeln!(out, "- **Records:** {}", info.record_count);
    if info.total_bp_or_aa > 0 {
        let _ = writeln!(out, "- **Total Length / Residues:** {}", info.total_bp_or_aa);
    }
    if let Some(gc) = info.gc_content_pct {
        let _ = writeln!(out, "- **GC Content:** {gc:.2}%");
    }
    if let Some(q) = info.mean_phred_quality {
        let _ = writeln!(out, "- **Mean Quality:** {q:.2}");
    }
    if let Some(formula) = &info.molecular_formula {
        let _ = writeln!(out, "- **Formula:** `{formula}`");
    }
    if let Some(mw) = info.molecular_weight_da {
        let _ = writeln!(out, "- **Molecular Weight:** {mw:.2} Da");
    }
    if info.atom_count > 0 {
        let _ = writeln!(
            out,
            "- **Atoms / Bonds:** {} atoms, {} bonds",
            info.atom_count, info.bond_count
        );
    }
    out.push_str("\n| ID | Details | Length / Atoms | Metric |\n| :--- | :--- | ---: | :--- |\n");
    for rec in &info.preview_records {
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} |",
            rec.id, rec.label, rec.length, rec.metric
        );
    }
    out
}

fn encode_bio_html(doc: &BioDocument) -> String {
    let svg = render_bio_svg(doc, 960, 560);
    let info = doc.inspect_info();
    let mut rows = String::new();
    for r in &info.preview_records {
        let _ = writeln!(
            rows,
            "<tr><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td></tr>",
            xml_escape(&r.id),
            xml_escape(&r.label),
            r.length,
            xml_escape(&r.metric)
        );
    }
    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Export2 Scientific Preview</title>\
<style>body{{font-family:-apple-system,BlinkMacSystemFont,'Inter',sans-serif;background:#f8fafc;color:#0f172a;max-width:1020px;margin:24px auto;padding:0 20px}}\
.card{{background:#fff;border:1px solid #e2e8f0;border-radius:14px;padding:18px;box-shadow:0 4px 16px rgba(15,23,42,.05);margin-bottom:18px}}\
table{{width:100%;border-collapse:collapse;font-size:13px}}th,td{{text-align:left;padding:8px 10px;border-bottom:1px solid #e2e8f0}}th{{color:#475569;font-size:11px;text-transform:uppercase}}</style></head>\
<body><div class=\"card\">{svg}</div><div class=\"card\"><table><thead><tr><th>ID</th><th>Details</th><th>Size</th><th>Metric</th></tr></thead><tbody>{rows}</tbody></table></div></body></html>"
    )
}

fn encode_bio_ascii(doc: &BioDocument) -> String {
    let info = doc.inspect_info();
    let mut out = format!(
        "EXPORT2 BIO SUMMARY [{} | {} | {} records]\n",
        doc.source_format, info.molecule_type, info.record_count
    );
    if let Some(gc) = info.gc_content_pct {
        let _ = writeln!(out, "GC Content: {gc:.2}%");
    }
    if let Some(q) = info.mean_phred_quality {
        let _ = writeln!(out, "Mean Quality: {q:.2}");
    }
    if let Some(f) = &info.molecular_formula {
        let _ = writeln!(
            out,
            "Formula: {f} ({:.2} Da) | {} atoms, {} bonds",
            info.molecular_weight_da.unwrap_or(0.0),
            info.atom_count,
            info.bond_count
        );
    }
    for r in &info.preview_records {
        let _ = writeln!(out, "  - {:<18} {:<32} len={:<6} {}", r.id, r.label, r.length, r.metric);
    }
    out
}

// ============================================================================
// Publication-Grade SVG & PNG Visualizations
// ============================================================================

#[expect(clippy::too_many_lines, clippy::similar_names, reason = "renders specialized scientific SVG figures for sequences, genomics tracks, variant plots, and 3D CPK molecules")]
fn render_bio_svg(doc: &BioDocument, width: u32, height: u32) -> String {
    let info = doc.inspect_info();
    let mut svg = String::with_capacity(8192);
    let _ = writeln!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">"#
    );
    svg.push_str(r##"<rect width="100%" height="100%" fill="#0b1120"/>"##);
    svg.push_str(r##"<rect x="16" y="16" width="928" height="528" rx="14" fill="#111827" stroke="#1e293b" stroke-width="1.5"/>"##);

    match &doc.payload {
        BioPayload::Molecules(mols) => {
            let title = mols.first().map_or("Molecule", |m| m.title.as_str());
            let formula = info.molecular_formula.as_deref().unwrap_or("Structure");
            let mw = info.molecular_weight_da.unwrap_or(0.0);
            let _ = writeln!(
                svg,
                r##"<text x="36" y="50" fill="#f8fafc" font-family="ui-sans-serif,system-ui,sans-serif" font-size="18" font-weight="700">{}</text>"##,
                xml_escape(title)
            );
            let _ = writeln!(
                svg,
                r##"<text x="36" y="72" fill="#94a3b8" font-family="ui-monospace,monospace" font-size="12">{formula} | {mw:.2} Da | {} atoms | {} bonds</text>"##,
                info.atom_count, info.bond_count
            );

            if let Some(mol) = mols.first() && !mol.atoms.is_empty() {
                // Orthographic 3D projection rotated by yaw=28 deg, pitch=18 deg for depth clarity.
                let (cyaw, syaw) = (28.0_f64.to_radians().cos(), 28.0_f64.to_radians().sin());
                let (cpit, spit) = (18.0_f64.to_radians().cos(), 18.0_f64.to_radians().sin());
                let n = mol.atoms.len() as f64;
                let mx = mol.atoms.iter().map(|a| a.x).sum::<f64>() / n;
                let my = mol.atoms.iter().map(|a| a.y).sum::<f64>() / n;
                let mz = mol.atoms.iter().map(|a| a.z).sum::<f64>() / n;

                let projected: Vec<(f64, f64, f64)> = mol
                    .atoms
                    .iter()
                    .map(|a| {
                        let dx = a.x - mx;
                        let dy = a.y - my;
                        let dz = a.z - mz;
                        let rx = dx * cyaw + dz * syaw;
                        let rz1 = -dx * syaw + dz * cyaw;
                        let ry = dy * cpit - rz1 * spit;
                        let rz = dy * spit + rz1 * cpit;
                        (rx, ry, rz)
                    })
                    .collect();

                let mut min_x = f64::INFINITY;
                let mut max_x = f64::NEG_INFINITY;
                let mut min_y = f64::INFINITY;
                let mut max_y = f64::NEG_INFINITY;
                let mut min_z = f64::INFINITY;
                let mut max_z = f64::NEG_INFINITY;
                for &(px, py, pz) in &projected {
                    min_x = min_x.min(px);
                    max_x = max_x.max(px);
                    min_y = min_y.min(py);
                    max_y = max_y.max(py);
                    min_z = min_z.min(pz);
                    max_z = max_z.max(pz);
                }
                let span_x = (max_x - min_x).max(2.0);
                let span_y = (max_y - min_y).max(2.0);
                let scale = (760.0 / span_x).min(360.0 / span_y).min(72.0);
                let cx_svg = 480.0;
                let cy_svg = 296.0;
                let mid_x = f64::midpoint(min_x, max_x);
                let mid_y = f64::midpoint(min_y, max_y);
                let z_span = (max_z - min_z).max(1.0);

                let to_xy = |idx: usize| -> (f64, f64, f64) {
                    let (px, py, pz) = projected[idx];
                    (
                        cx_svg + (px - mid_x) * scale,
                        cy_svg - (py - mid_y) * scale,
                        pz,
                    )
                };

                // Draw bonds sorted back-to-front.
                let mut bond_order: Vec<(f64, BioBond)> = mol
                    .bonds
                    .iter()
                    .copied()
                    .filter(|b| b.a < projected.len() && b.b < projected.len())
                    .map(|b| (f64::midpoint(projected[b.a].2, projected[b.b].2), b))
                    .collect();
                bond_order.sort_by(|a, b| a.0.total_cmp(&b.0));

                svg.push_str(r#"<g id="bio-bonds" stroke-linecap="round">"#);
                for (_, bond) in bond_order.iter().take(4000) {
                    let (x1, y1, _) = to_xy(bond.a);
                    let (x2, y2, _) = to_xy(bond.b);
                    let dx = x2 - x1;
                    let dy = y2 - y1;
                    let len = dx.hypot(dy).max(1e-3);
                    let nx = -dy / len;
                    let ny = dx / len;
                    let offsets: &[f64] = match bond.order {
                        2 => &[-2.8, 2.8],
                        3 => &[-4.2, 0.0, 4.2],
                        _ => &[0.0],
                    };
                    for &off in offsets {
                        let _ = writeln!(
                            svg,
                            r##"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="#64748b" stroke-width="{}"/>"##,
                            x1 + nx * off,
                            y1 + ny * off,
                            x2 + nx * off,
                            y2 + ny * off,
                            if bond.order >= 2 { "2.2" } else { "3.2" }
                        );
                    }
                }
                svg.push_str("</g>");

                // Draw atoms sorted back-to-front with CPK coloring.
                let mut atom_order: Vec<usize> = (0..mol.atoms.len()).collect();
                atom_order.sort_by(|&a, &b| projected[a].2.total_cmp(&projected[b].2));

                svg.push_str(r#"<g id="bio-atoms">"#);
                let show_labels = mol.atoms.len() <= 64;
                for idx in atom_order.into_iter().take(4000) {
                    let atom = &mol.atoms[idx];
                    let (sx, sy, pz) = to_xy(idx);
                    let depth_t = ((pz - min_z) / z_span).clamp(0.0, 1.0);
                    let base_r = (covalent_radius(&atom.element) * scale * 0.34).clamp(4.5, 20.0);
                    let r = base_r * (0.85 + 0.25 * depth_t);
                    let fill = cpk_color(&atom.element);
                    let _ = writeln!(
                        svg,
                        r##"<circle cx="{sx:.1}" cy="{sy:.1}" r="{r:.1}" fill="{fill}" stroke="#0f172a" stroke-width="1.3"/>"##
                    );
                    if show_labels && r >= 8.5 {
                        let text_col = if atom.element == "H" || atom.element == "S" {
                            "#0f172a"
                        } else {
                            "#f8fafc"
                        };
                        let _ = writeln!(
                            svg,
                            r#"<text x="{sx:.1}" y="{:.1}" text-anchor="middle" fill="{text_col}" font-family="ui-monospace,monospace" font-size="10" font-weight="700">{}</text>"#,
                            sy + 3.5,
                            xml_escape(&atom.element)
                        );
                    }
                }
                svg.push_str("</g>");

                // Scale bar (Angstroms) + CPK legend.
                let bar_ang = if scale >= 24.0 { 2.0 } else if scale >= 8.0 { 5.0 } else { 10.0 };
                let bar_px = (bar_ang * scale).clamp(36.0, 140.0);
                let _ = writeln!(
                    svg,
                    r##"<g id="bio-scale-bar"><line x1="36" y1="518" x2="{:.1}" y2="518" stroke="#e2e8f0" stroke-width="2.5"/><text x="36" y="510" fill="#cbd5e1" font-family="ui-monospace,monospace" font-size="11">{bar_ang:.0} A</text></g>"##,
                    36.0 + bar_px
                );
                let mut lx = 680.0;
                for el in info.elements.iter().take(6) {
                    let col = cpk_color(el);
                    let _ = writeln!(
                        svg,
                        r##"<circle cx="{lx:.1}" cy="514" r="5" fill="{col}"/><text x="{:.1}" y="518" fill="#cbd5e1" font-family="ui-monospace,monospace" font-size="11">{}</text>"##,
                        lx + 10.0,
                        xml_escape(el)
                    );
                    lx += 42.0;
                }

                // Mini Ramachandran (phi/psi) backbone scatter inset when polypeptide dihedrals exist.
                let rama = compute_ramachandran_angles(mol);
                if !rama.is_empty() {
                    let rx = 776.0;
                    let ry = 44.0;
                    let size = 140.0;
                    let half = size * 0.5;
                    svg.push_str(r#"<g id="bio-ramachandran">"#);
                    let _ = writeln!(
                        svg,
                        r##"<rect x="{rx:.0}" y="{ry:.0}" width="{size:.0}" height="{size:.0}" rx="8" fill="#0f172a" fill-opacity="0.92" stroke="#334155" stroke-width="1"/>"##
                    );
                    let _ = writeln!(
                        svg,
                        r##"<line x1="{:.1}" y1="{ry:.0}" x2="{:.1}" y2="{:.1}" stroke="#334155" stroke-dasharray="3 3"/><line x1="{rx:.0}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="#334155" stroke-dasharray="3 3"/>"##,
                        rx + half,
                        rx + half,
                        ry + size,
                        ry + half,
                        rx + size,
                        ry + half
                    );
                    let _ = writeln!(
                        svg,
                        r##"<text x="{:.1}" y="{:.1}" fill="#94a3b8" font-family="ui-monospace,monospace" font-size="9">Ramachandran phi/psi</text>"##,
                        rx + 8.0,
                        ry + 13.0
                    );
                    for &(phi, psi) in rama.iter().take(500) {
                        let px = rx + ((phi + 180.0) / 360.0).clamp(0.0, 1.0) * size;
                        let py = ry + (1.0 - ((psi + 180.0) / 360.0).clamp(0.0, 1.0)) * size;
                        let col = if (-90.0..=-35.0).contains(&phi) && (-70.0..=-10.0).contains(&psi) {
                            "#38bdf8"
                        } else if (-170.0..=-70.0).contains(&phi) && (90.0..=170.0).contains(&psi) {
                            "#34d399"
                        } else {
                            "#f59e0b"
                        };
                        let _ = writeln!(
                            svg,
                            r#"<circle cx="{px:.1}" cy="{py:.1}" r="2.8" fill="{col}" opacity="0.92"/>"#
                        );
                    }
                    svg.push_str("</g>");
                }
            }
        }
        BioPayload::Sequences(seqs) => {
            let gc_str = info
                .gc_content_pct
                .map_or_else(String::new, |g| format!(" | GC {g:.1}%"));
            let tm_str = info
                .melting_temp_c
                .map_or_else(String::new, |t| format!(" | Tm {t:.1} C"));
            let q_str = info
                .mean_phred_quality
                .map_or_else(String::new, |q| format!(" | Mean Q{q:.1}"));
            let _ = writeln!(
                svg,
                r##"<text x="36" y="50" fill="#f8fafc" font-family="ui-sans-serif,system-ui,sans-serif" font-size="18" font-weight="700">{} Sequence Profile ({})</text>"##,
                doc.source_format.to_string().to_ascii_uppercase(),
                info.molecule_type.to_ascii_uppercase()
            );
            let _ = writeln!(
                svg,
                r##"<text x="36" y="72" fill="#94a3b8" font-family="ui-monospace,monospace" font-size="12">{} records | {} bp/aa{gc_str}{tm_str}{q_str}</text>"##,
                info.record_count, info.total_bp_or_aa
            );

            // Sliding-window GC% or Phred quality chart.
            svg.push_str(r#"<g id="bio-chart">"#);
            svg.push_str(r##"<rect x="44" y="96" width="872" height="240" rx="8" fill="#0f172a" stroke="#1e293b"/>"##);
            svg.push_str(r##"<line x1="44" y1="216" x2="916" y2="216" stroke="#334155" stroke-dasharray="4 4"/>"##);
            if let Some(first) = seqs.first() && !first.seq.is_empty() {
                let bytes = first.seq.as_bytes();
                let bins = 48usize.min(bytes.len()).max(1);
                let step = (bytes.len() as f64) / (bins as f64);
                let bar_w = 840.0 / (bins as f64);
                let has_qual = first.qual.is_some();

                let mut poly_pts = String::new();
                for b_idx in 0..bins {
                    let s0 = (b_idx as f64 * step) as usize;
                    let s1 = (((b_idx + 1) as f64 * step).ceil() as usize).clamp(s0 + 1, bytes.len());
                    let slice = &bytes[s0..s1];
                    let (gc_n, tot) = gc_counts_bytes(slice);
                    let gc_frac = if tot > 0 { gc_n as f64 / tot as f64 } else { 0.5 };
                    let x = 60.0 + (b_idx as f64) * bar_w;
                    if let Some(qual) = &first.qual {
                        let qslice = &qual.as_bytes()[s0.min(qual.len())..s1.min(qual.len())];
                        let mean_q = if qslice.is_empty() {
                            30.0
                        } else {
                            qslice.iter().map(|&q| f64::from(q.saturating_sub(33))).sum::<f64>()
                                / (qslice.len() as f64)
                        };
                        let h = ((mean_q / 45.0).clamp(0.05, 1.0)) * 204.0;
                        let col = if mean_q >= 30.0 {
                            "#10b981"
                        } else if mean_q >= 20.0 {
                            "#f59e0b"
                        } else {
                            "#ef4444"
                        };
                        let _ = writeln!(
                            svg,
                            r#"<rect x="{x:.1}" y="{:.1}" width="{:.1}" height="{h:.1}" rx="2" fill="{col}" opacity="0.88"/>"#,
                            324.0 - h,
                            (bar_w - 2.0).max(2.0)
                        );
                    }
                    let py = 320.0 - gc_frac * 200.0;
                    let _ = write!(poly_pts, "{:.1},{py:.1} ", x + bar_w * 0.5);
                }
                if has_qual {
                    let _ = writeln!(
                        svg,
                        r##"<polyline fill="none" stroke="#38bdf8" stroke-width="2" opacity="0.9" points="{poly_pts}"/>"##
                    );
                } else {
                    let _ = writeln!(
                        svg,
                        r##"<polyline fill="none" stroke="#38bdf8" stroke-width="2.5" points="{poly_pts}"/>"##
                    );
                }
                let _ = writeln!(
                    svg,
                    r##"<text x="56" y="114" fill="#38bdf8" font-family="ui-monospace,monospace" font-size="11">{}</text>"##,
                    if has_qual {
                        "Phred Quality Bars (Green>=Q30, Amber>=Q20, Red<Q20) + GC% Curve"
                    } else {
                        "Sliding-Window GC% Profile (0% - 100%)"
                    }
                );

                // Nucleotide/amino-acid color ribbon for first 80 residues.
                svg.push_str(r#"<g id="bio-sequence-ribbon">"#);
                let preview_len = first.seq.len().min(72);
                let cell_w = 872.0 / (preview_len.max(1) as f64);
                for (i, ch) in first.seq.chars().take(preview_len).enumerate() {
                    let rx = 44.0 + (i as f64) * cell_w;
                    let col = base_color(ch);
                    let _ = writeln!(
                        svg,
                        r#"<rect x="{rx:.1}" y="356" width="{:.1}" height="28" rx="2" fill="{col}"/>"#,
                        (cell_w - 1.0).max(2.0)
                    );
                    if cell_w >= 9.0 {
                        let _ = writeln!(
                            svg,
                            r##"<text x="{:.1}" y="375" text-anchor="middle" fill="#0f172a" font-family="ui-monospace,monospace" font-size="10" font-weight="700">{ch}</text>"##,
                            rx + cell_w * 0.5
                        );
                    }
                }
                svg.push_str("</g>");
            }
            svg.push_str("</g>");

            // Summary list of leading sequences.
            let mut ry = 414.0;
            for rec in info.preview_records.iter().take(5) {
                let _ = writeln!(
                    svg,
                    r##"<text x="44" y="{ry:.0}" fill="#e2e8f0" font-family="ui-monospace,monospace" font-size="11">{} ({} bp/aa) - {}</text>"##,
                    xml_escape(&rec.id),
                    rec.length,
                    xml_escape(&rec.metric)
                );
                ry += 22.0;
            }
        }
        BioPayload::Features(feats) => {
            let _ = writeln!(
                svg,
                r##"<text x="36" y="50" fill="#f8fafc" font-family="ui-sans-serif,system-ui,sans-serif" font-size="18" font-weight="700">Genomic Annotation Track ({})</text>"##,
                doc.source_format.to_string().to_ascii_uppercase()
            );
            let _ = writeln!(
                svg,
                r##"<text x="36" y="72" fill="#94a3b8" font-family="ui-monospace,monospace" font-size="12">{} features | {} bp total span | {} contigs</text>"##,
                info.record_count,
                info.total_bp_or_aa,
                info.chains.len()
            );

            let min_pos = feats.iter().map(|f| f.start).min().unwrap_or(1);
            let max_pos = feats.iter().map(|f| f.end).max().unwrap_or(min_pos + 100);
            let span = max_pos.saturating_sub(min_pos).max(1) as f64;
            svg.push_str(r#"<g id="bio-genomic-track">"#);
            svg.push_str(r##"<line x1="44" y1="112" x2="916" y2="112" stroke="#475569" stroke-width="2"/>"##);
            let _ = writeln!(
                svg,
                r##"<text x="44" y="102" fill="#94a3b8" font-family="ui-monospace,monospace" font-size="10">{min_pos} bp</text><text x="916" y="102" text-anchor="end" fill="#94a3b8" font-family="ui-monospace,monospace" font-size="10">{max_pos} bp</text>"##
            );
            for (idx, f) in feats.iter().take(12).enumerate() {
                let x0 = 44.0 + ((f.start.saturating_sub(min_pos) as f64) / span) * 872.0;
                let x1 = 44.0 + ((f.end.saturating_sub(min_pos) as f64) / span) * 872.0;
                let w = (x1 - x0).max(8.0);
                let y = 132.0 + (idx as f64) * 32.0;
                let col = if f.strand == '-' { "#818cf8" } else { "#10b981" };
                let label = f
                    .attributes
                    .get("Name")
                    .or_else(|| f.attributes.get("ID"))
                    .map_or(f.feature_type.as_str(), String::as_str);
                let _ = writeln!(
                    svg,
                    r##"<rect x="{x0:.1}" y="{y:.1}" width="{w:.1}" height="20" rx="4" fill="{col}" opacity="0.88"/><text x="{:.1}" y="{:.1}" fill="#e2e8f0" font-family="ui-monospace,monospace" font-size="10">{} ({}:{})</text>"##,
                    (x0 + 6.0).min(780.0),
                    y + 14.0,
                    xml_escape(label),
                    xml_escape(&f.feature_type),
                    f.strand
                );
            }
            svg.push_str("</g>");
        }
        BioPayload::Variants(vars) => {
            let _ = writeln!(
                svg,
                r##"<text x="36" y="50" fill="#f8fafc" font-family="ui-sans-serif,system-ui,sans-serif" font-size="18" font-weight="700">Genomic Variant Call Plot (BioVCF)</text>"##
            );
            let _ = writeln!(
                svg,
                r##"<text x="36" y="72" fill="#94a3b8" font-family="ui-monospace,monospace" font-size="12">{} variants | Mean QUAL {:.1} | {} contigs</text>"##,
                info.record_count,
                info.mean_phred_quality.unwrap_or(0.0),
                info.chains.len()
            );

            svg.push_str(r#"<g id="bio-variant-plot">"#);
            svg.push_str(r##"<rect x="44" y="100" width="872" height="360" rx="8" fill="#0f172a" stroke="#1e293b"/>"##);
            let max_q = vars
                .iter()
                .filter_map(|v| v.qual)
                .fold(60.0_f64, f64::max)
                .max(10.0);
            let count = vars.len().clamp(1, 60);
            let step = 832.0 / (count as f64);
            for (idx, v) in vars.iter().take(count).enumerate() {
                let x = 64.0 + (idx as f64 + 0.5) * step;
                let q = v.qual.unwrap_or(20.0);
                let h = ((q / max_q).clamp(0.05, 1.0)) * 300.0;
                let y = 440.0 - h;
                let col = if v.filter.eq_ignore_ascii_case("PASS") {
                    if v.reference.len() == 1 && v.alt.len() == 1 {
                        "#10b981"
                    } else {
                        "#38bdf8"
                    }
                } else {
                    "#f97316"
                };
                let _ = writeln!(
                    svg,
                    r##"<line x1="{x:.1}" y1="440" x2="{x:.1}" y2="{y:.1}" stroke="{col}" stroke-width="2.5"/><circle cx="{x:.1}" cy="{y:.1}" r="5.5" fill="{col}" stroke="#0f172a" stroke-width="1.2"/>"##
                );
                if count <= 14 {
                    let _ = writeln!(
                        svg,
                        r##"<text x="{x:.1}" y="{:.1}" text-anchor="middle" fill="#cbd5e1" font-family="ui-monospace,monospace" font-size="9">{}>{}</text>"##,
                        y - 10.0,
                        xml_escape(&v.reference),
                        xml_escape(&v.alt)
                    );
                }
            }
            svg.push_str("</g>");
        }
    }

    svg.push_str("</svg>\n");
    svg
}

fn render_bio_png(doc: &BioDocument, width: u32, height: u32) -> Result<Vec<u8>> {
    let svg = render_bio_svg(doc, width, height);
    let opts = usvg::Options::default();
    if let Ok(tree) = usvg::Tree::from_str(&svg, &opts)
        && let Some(mut pixmap) = Pixmap::new(width, height)
    {
        resvg::render(&tree, usvg::Transform::identity(), &mut pixmap.as_mut());
        let rgba = pixmap.data();
        if let Some(img) = RgbaImage::from_raw(width, height, rgba.to_vec()) {
            let mut cursor = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(img)
                .write_to(&mut cursor, ImageFormat::Png)
                .map_err(|e| Error::codec("png", format!("bio PNG encode failed: {e}")))?;
            return Ok(cursor.into_inner());
        }
    }
    let img = RgbaImage::from_pixel(width, height, Rgba([11, 17, 32, 255]));
    let mut cursor = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img)
        .write_to(&mut cursor, ImageFormat::Png)
        .map_err(|e| Error::codec("png", format!("bio fallback PNG encode failed: {e}")))?;
    Ok(cursor.into_inner())
}

// ============================================================================
// Scientific Lookup Tables & Helpers
// ============================================================================

fn reverse_complement(seq: &str, is_rna: bool) -> String {
    seq.chars()
        .rev()
        .map(|c| match c.to_ascii_uppercase() {
            'A' => if is_rna { 'U' } else { 'T' },
            'T' | 'U' => 'A',
            'C' => 'G',
            'G' => 'C',
            'R' => 'Y',
            'Y' => 'R',
            'K' => 'M',
            'M' => 'K',
            'B' => 'V',
            'V' => 'B',
            'D' => 'H',
            'H' => 'D',
            other => other,
        })
        .collect()
}

fn translate_dna_or_rna(seq: &str, offset: usize) -> String {
    let dna: Vec<u8> = seq
        .bytes()
        .skip(offset)
        .filter(u8::is_ascii_alphabetic)
        .map(|b| match b.to_ascii_uppercase() {
            b'U' => b'T',
            other => other,
        })
        .collect();
    let mut out = String::with_capacity(dna.len() / 3);
    for codon in dna.chunks_exact(3) {
        let aa = match codon {
            b"TTT" | b"TTC" => 'F',
            b"TTA" | b"TTG" | b"CTT" | b"CTC" | b"CTA" | b"CTG" => 'L',
            b"ATT" | b"ATC" | b"ATA" => 'I',
            b"ATG" => 'M',
            b"GTT" | b"GTC" | b"GTA" | b"GTG" => 'V',
            b"TCT" | b"TCC" | b"TCA" | b"TCG" | b"AGT" | b"AGC" => 'S',
            b"CCT" | b"CCC" | b"CCA" | b"CCG" => 'P',
            b"ACT" | b"ACC" | b"ACA" | b"ACG" => 'T',
            b"GCT" | b"GCC" | b"GCA" | b"GCG" => 'A',
            b"TAT" | b"TAC" => 'Y',
            b"TAA" | b"TAG" | b"TGA" => '*',
            b"CAT" | b"CAC" => 'H',
            b"CAA" | b"CAG" => 'Q',
            b"AAT" | b"AAC" => 'N',
            b"AAA" | b"AAG" => 'K',
            b"GAT" | b"GAC" => 'D',
            b"GAA" | b"GAG" => 'E',
            b"TGT" | b"TGC" => 'C',
            b"TGG" => 'W',
            b"CGT" | b"CGC" | b"CGA" | b"CGG" | b"AGA" | b"AGG" => 'R',
            b"GGT" | b"GGC" | b"GGA" | b"GGG" => 'G',
            _ => 'X',
        };
        out.push(aa);
    }
    out
}

fn three_to_one_aa(code: &str) -> Option<char> {
    match code.trim().to_ascii_uppercase().as_str() {
        "ALA" => Some('A'),
        "ARG" => Some('R'),
        "ASN" => Some('N'),
        "ASP" => Some('D'),
        "CYS" => Some('C'),
        "GLN" => Some('Q'),
        "GLU" => Some('E'),
        "GLY" => Some('G'),
        "HIS" => Some('H'),
        "ILE" => Some('I'),
        "LEU" => Some('L'),
        "LYS" => Some('K'),
        "MET" | "MSE" => Some('M'),
        "PHE" => Some('F'),
        "PRO" => Some('P'),
        "SER" => Some('S'),
        "THR" => Some('T'),
        "TRP" => Some('W'),
        "TYR" => Some('Y'),
        "VAL" => Some('V'),
        _ => None,
    }
}

fn protein_mw_da(seqs: &[BioSequence]) -> f64 {
    let mut total = 0.0f64;
    for s in seqs {
        if s.seq.is_empty() {
            continue;
        }
        let mut mw = 18.015; // H2O terminal cap
        for b in s.seq.bytes() {
            mw += match b.to_ascii_uppercase() {
                b'G' => 57.05,
                b'A' => 71.08,
                b'S' => 87.08,
                b'P' => 97.12,
                b'V' => 99.13,
                b'T' => 101.11,
                b'C' => 103.14,
                b'I' | b'L' => 113.16,
                b'N' => 114.10,
                b'D' => 115.09,
                b'Q' => 128.13,
                b'K' => 128.17,
                b'E' => 129.12,
                b'M' => 131.20,
                b'H' => 137.14,
                b'F' => 147.18,
                b'R' => 156.19,
                b'Y' => 163.18,
                b'W' => 186.21,
                _ => 110.0,
            };
        }
        total += mw;
    }
    total
}

fn mean_phred_str(q: &str) -> Option<f64> {
    if q.is_empty() {
        return None;
    }
    let sum: u64 = q.bytes().map(|b| u64::from(b.saturating_sub(33))).sum();
    Some(sum as f64 / q.len() as f64)
}

fn gc_counts(s: &str) -> (usize, usize) {
    gc_counts_bytes(s.as_bytes())
}

fn gc_counts_bytes(bytes: &[u8]) -> (usize, usize) {
    let mut gc = 0usize;
    let mut tot = 0usize;
    for &b in bytes {
        match b.to_ascii_uppercase() {
            b'G' | b'C' => {
                gc += 1;
                tot += 1;
            }
            b'A' | b'T' | b'U' => {
                tot += 1;
            }
            _ => {}
        }
    }
    (gc, tot)
}

fn normalize_element(raw: &str) -> String {
    let letters: String = raw.chars().filter(char::is_ascii_alphabetic).collect();
    if letters.is_empty() {
        return "C".to_owned();
    }
    let mut chars = letters.chars();
    let first = chars.next().map_or('C', |c| c.to_ascii_uppercase());
    let rest: String = chars.take(1).map(|c| c.to_ascii_lowercase()).collect();
    format!("{first}{rest}")
}

fn infer_element_from_atom_name(name: &str) -> String {
    let t = name.trim().trim_start_matches(|c: char| c.is_ascii_digit());
    let upper = t.to_ascii_uppercase();
    for two in ["CL", "BR", "FE", "ZN", "MG", "CA", "NA", "MN", "CU", "SE", "SI"] {
        if upper == two {
            return normalize_element(two);
        }
    }
    match upper.chars().next() {
        Some('C') => "C".to_owned(),
        Some('N') => "N".to_owned(),
        Some('O') => "O".to_owned(),
        Some('S') => "S".to_owned(),
        Some('P') => "P".to_owned(),
        Some('H') => "H".to_owned(),
        Some('F') => "F".to_owned(),
        Some('I') => "I".to_owned(),
        Some('B') => "B".to_owned(),
        _ => normalize_element(t),
    }
}

fn atomic_weight(el: &str) -> f64 {
    match el {
        "H" => 1.008,
        "B" => 10.81,
        "N" => 14.007,
        "O" => 15.999,
        "F" => 18.998,
        "Na" => 22.990,
        "Mg" => 24.305,
        "Si" => 28.085,
        "P" => 30.974,
        "S" => 32.06,
        "Cl" => 35.45,
        "K" => 39.098,
        "Ca" => 40.078,
        "Mn" => 54.938,
        "Fe" => 55.845,
        "Cu" => 63.546,
        "Zn" => 65.38,
        "Se" => 78.971,
        "Br" => 79.904,
        "I" => 126.904,
        _ => 12.011,
    }
}

fn covalent_radius(el: &str) -> f64 {
    match el {
        "H" => 0.31,
        "C" => 0.76,
        "N" => 0.71,
        "O" => 0.66,
        "F" => 0.57,
        "P" => 1.07,
        "S" => 1.05,
        "Cl" => 1.02,
        "Br" => 1.20,
        "I" => 1.39,
        "Fe" => 1.32,
        "Zn" => 1.22,
        "Mg" => 1.41,
        "Ca" => 1.76,
        _ => 0.80,
    }
}

fn cpk_color(el: &str) -> &'static str {
    match el {
        "H" => "#e2e8f0",
        "C" => "#475569",
        "N" => "#3b82f6",
        "O" => "#ef4444",
        "S" => "#eab308",
        "P" => "#f97316",
        "F" | "Cl" => "#22c55e",
        "Br" => "#991b1b",
        "I" => "#7c3aed",
        "Fe" => "#ea580c",
        "Mg" | "Ca" => "#14b8a6",
        _ => "#a855f7",
    }
}

fn base_color(ch: char) -> &'static str {
    match ch.to_ascii_uppercase() {
        'A' => "#34d399",
        'T' | 'U' => "#fb7185",
        'G' => "#fbbf24",
        'C' => "#38bdf8",
        'N' | 'X' => "#94a3b8",
        _ => "#a78bfa",
    }
}

fn format_hill_formula(counts: &BTreeMap<String, usize>) -> String {
    let mut out = String::new();
    let append = |buf: &mut String, el: &str, n: usize| {
        buf.push_str(el);
        if n > 1 {
            let _ = write!(buf, "{n}");
        }
    };
    if let Some(&c) = counts.get("C") {
        append(&mut out, "C", c);
        if let Some(&h) = counts.get("H") {
            append(&mut out, "H", h);
        }
        for (el, &n) in counts {
            if el != "C" && el != "H" {
                append(&mut out, el, n);
            }
        }
    } else {
        for (el, &n) in counts {
            append(&mut out, el, n);
        }
    }
    out
}

fn infer_covalent_bonds(atoms: &[BioAtom]) -> Vec<BioBond> {
    let n = atoms.len().min(2000);
    let mut bonds = Vec::new();
    for i in 0..n {
        let a = &atoms[i];
        let ra = covalent_radius(&a.element);
        for (j, b) in atoms.iter().enumerate().take(n).skip(i + 1) {
            let dx = a.x - b.x;
            let dy = a.y - b.y;
            let dz = a.z - b.z;
            let max_d = ra + covalent_radius(&b.element) + 0.45;
            if dx.abs() > max_d || dy.abs() > max_d || dz.abs() > max_d {
                continue;
            }
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 >= 0.16 && d2 <= max_d * max_d {
                bonds.push(BioBond { a: i, b: j, order: 1 });
                if bonds.len() >= MAX_BIO_BONDS {
                    return bonds;
                }
            }
        }
    }
    bonds
}

fn format_pdb_atom_name(name: &str) -> String {
    let t = name.trim();
    if t.len() >= 4 {
        t[..4].to_owned()
    } else if t.len() == 3 {
        format!(" {t}")
    } else if t.len() == 2 {
        format!(" {t} ")
    } else if t.len() == 1 {
        format!(" {t}  ")
    } else {
        " C  ".to_owned()
    }
}

fn slice_str(s: &str, start: usize, end: usize) -> &str {
    if start >= s.len() {
        return "";
    }
    let e = end.min(s.len());
    let mut lo = start;
    while lo < s.len() && !s.is_char_boundary(lo) {
        lo += 1;
    }
    let mut hi = e;
    while hi > lo && !s.is_char_boundary(hi) {
        hi -= 1;
    }
    &s[lo..hi]
}

fn csv_cell(val: &str) -> String {
    if val.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", val.replace('"', "\"\""))
    } else {
        val.to_owned()
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn sanitize_piece(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "bio".to_owned()
    } else {
        trimmed[..trimmed.len().min(48)].to_owned()
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn compute_melting_temp_c(seq: &str) -> Option<f64> {
    let mut at = 0usize;
    let mut gc = 0usize;
    for b in seq.bytes() {
        match b.to_ascii_uppercase() {
            b'A' | b'T' | b'U' => at += 1,
            b'G' | b'C' => gc += 1,
            _ => {}
        }
    }
    let n = at + gc;
    if !(6..=200).contains(&n) {
        return None;
    }
    let tm = if n < 14 {
        (2 * at + 4 * gc) as f64
    } else {
        64.9 + 41.0 * (gc as f64 - 16.4) / (n as f64)
    };
    Some(round2(tm))
}

fn compute_ring_count(mol: &BioMolecule) -> usize {
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let v = mol.atoms.len();
    if v == 0 || mol.bonds.is_empty() {
        return 0;
    }
    let mut parent: Vec<usize> = (0..v).collect();
    let mut unique_edges = BTreeSet::new();
    for b in &mol.bonds {
        if b.a < v && b.b < v && b.a != b.b {
            let edge = if b.a < b.b { (b.a, b.b) } else { (b.b, b.a) };
            if unique_edges.insert(edge) {
                let ra = find(&mut parent, edge.0);
                let rb = find(&mut parent, edge.1);
                if ra != rb {
                    parent[rb] = ra;
                }
            }
        }
    }
    let mut roots = BTreeSet::new();
    for i in 0..v {
        roots.insert(find(&mut parent, i));
    }
    let e = unique_edges.len();
    let c = roots.len();
    (e + c).saturating_sub(v)
}

#[derive(Default, Clone, Copy)]
struct BackboneCoords {
    n: [f64; 3],
    ca: [f64; 3],
    c: [f64; 3],
    mask: u8,
}

fn compute_ramachandran_angles(mol: &BioMolecule) -> Vec<(f64, f64)> {
    // Group backbone N, CA, C coordinates by (chain, res_seq).
    let mut chains: BTreeMap<&str, BTreeMap<i32, BackboneCoords>> = BTreeMap::new();
    for atom in &mol.atoms {
        if atom.is_hetatm {
            continue;
        }
        let slot = match atom.name.trim() {
            "N" => 0u8,
            "CA" => 1u8,
            "C" => 2u8,
            _ => continue,
        };
        let entry = chains
            .entry(atom.chain.as_str())
            .or_default()
            .entry(atom.res_seq)
            .or_default();
        let pt = [atom.x, atom.y, atom.z];
        match slot {
            0 => {
                entry.n = pt;
                entry.mask |= 1;
            }
            1 => {
                entry.ca = pt;
                entry.mask |= 2;
            }
            _ => {
                entry.c = pt;
                entry.mask |= 4;
            }
        }
    }

    let mut out = Vec::new();
    for res_map in chains.values() {
        let list: Vec<(i32, BackboneCoords)> = res_map
            .iter()
            .filter(|(_, v)| v.mask == 7)
            .map(|(&seq, &bb)| (seq, bb))
            .collect();
        for win in list.windows(3) {
            if win[1].0 == win[0].0 + 1
                && win[2].0 == win[1].0 + 1
                && let (Some(phi), Some(psi)) = (
                    dihedral_deg(win[0].1.c, win[1].1.n, win[1].1.ca, win[1].1.c),
                    dihedral_deg(win[1].1.n, win[1].1.ca, win[1].1.c, win[2].1.n),
                )
            {
                out.push((phi, psi));
            }
        }
    }
    out
}

fn dihedral_deg(p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], p3: [f64; 3]) -> Option<f64> {
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let norm = |a: [f64; 3]| dot(a, a).sqrt();

    let b0 = sub(p0, p1);
    let b1 = sub(p2, p1);
    let b2 = sub(p3, p2);
    let b1_len = norm(b1);
    if b1_len < 1e-6 {
        return None;
    }
    let u1 = [b1[0] / b1_len, b1[1] / b1_len, b1[2] / b1_len];
    let v = sub(b0, [u1[0] * dot(b0, u1), u1[1] * dot(b0, u1), u1[2] * dot(b0, u1)]);
    let w = sub(b2, [u1[0] * dot(b2, u1), u1[1] * dot(b2, u1), u1[2] * dot(b2, u1)]);
    let x = dot(v, w);
    let y = dot(cross(u1, v), w);
    if x.abs() < 1e-9 && y.abs() < 1e-9 {
        return None;
    }
    Some(y.atan2(x).to_degrees())
}

fn summarize_secondary_structure(angles: &[(f64, f64)]) -> Option<String> {
    if angles.is_empty() {
        return None;
    }
    let mut alpha = 0usize;
    let mut beta = 0usize;
    for &(phi, psi) in angles {
        if (-90.0..=-35.0).contains(&phi) && (-70.0..=-10.0).contains(&psi) {
            alpha += 1;
        } else if (-170.0..=-70.0).contains(&phi) && (90.0..=170.0).contains(&psi) {
            beta += 1;
        }
    }
    let total = angles.len();
    let coil = total.saturating_sub(alpha + beta);
    let pct = |k: usize| ((k as f64 / total as f64) * 100.0).round() as usize;
    Some(format!(
        "alpha {}% / beta {}% / coil {}% ({total} dihedrals)",
        pct(alpha),
        pct(beta),
        pct(coil)
    ))
}

fn append_bond_prism(
    verts: &mut Vec<[f32; 3]>,
    tris: &mut Vec<[usize; 3]>,
    p0: [f32; 3],
    p1: [f32; 3],
    radius: f32,
) {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let dz = p1[2] - p0[2];
    let len = (dx * dx + dy * dy + dz * dz).sqrt();
    if len < 1e-4 {
        return;
    }
    let axis = [dx / len, dy / len, dz / len];
    let up = if axis[1].abs() < 0.9 {
        [0.0f32, 1.0, 0.0]
    } else {
        [1.0f32, 0.0, 0.0]
    };
    let u_raw = [
        axis[1] * up[2] - axis[2] * up[1],
        axis[2] * up[0] - axis[0] * up[2],
        axis[0] * up[1] - axis[1] * up[0],
    ];
    let u_len = (u_raw[0] * u_raw[0] + u_raw[1] * u_raw[1] + u_raw[2] * u_raw[2])
        .sqrt()
        .max(1e-6);
    let u = [u_raw[0] / u_len, u_raw[1] / u_len, u_raw[2] / u_len];
    let v = [
        axis[1] * u[2] - axis[2] * u[1],
        axis[2] * u[0] - axis[0] * u[2],
        axis[0] * u[1] - axis[1] * u[0],
    ];

    let sides = 6usize;
    let base = verts.len();
    for s in 0..sides {
        let ang = (s as f32) * std::f32::consts::TAU / (sides as f32);
        let (ca, sa) = (ang.cos() * radius, ang.sin() * radius);
        let ox = u[0] * ca + v[0] * sa;
        let oy = u[1] * ca + v[1] * sa;
        let oz = u[2] * ca + v[2] * sa;
        verts.push([p0[0] + ox, p0[1] + oy, p0[2] + oz]);
        verts.push([p1[0] + ox, p1[1] + oy, p1[2] + oz]);
    }
    for s in 0..sides {
        let next = (s + 1) % sides;
        let a0 = base + s * 2;
        let a1 = a0 + 1;
        let b0 = base + next * 2;
        let b1 = b0 + 1;
        tris.push([a0, b0, b1]);
        tris.push([a0, b1, a1]);
    }
}

fn find_six_frame_orfs(seqs: &[BioSequence], min_aa: usize) -> Vec<BioSequence> {
    let mut out = Vec::new();
    for s in seqs {
        let fwd = s.seq.to_ascii_uppercase();
        let rev = reverse_complement(&fwd, fwd.contains('U'));
        let strands = [('+', &fwd), ('-', &rev)];
        let mut orf_idx = 1usize;

        for (strand, strand_seq) in strands {
            let len_bp = strand_seq.len();
            for frame_off in 0..3usize {
                let translated = translate_dna_or_rna(strand_seq, frame_off);
                let aa_bytes = translated.as_bytes();
                let mut i = 0usize;
                while i < aa_bytes.len() {
                    if aa_bytes[i] == b'M' {
                        let mut end = i + 1;
                        while end < aa_bytes.len() && aa_bytes[end] != b'*' {
                            end += 1;
                        }
                        let orf_len = end - i;
                        if orf_len >= min_aa {
                            let nt_start = frame_off + i * 3 + 1;
                            let nt_end = (frame_off + end * 3).min(len_bp);
                            let prot = String::from_utf8_lossy(&aa_bytes[i..end]).into_owned();
                            out.push(BioSequence {
                                id: format!("{}_ORF{orf_idx}", s.id),
                                description: format!(
                                    "frame={strand}{} range={nt_start}..{nt_end} len={orf_len}aa",
                                    frame_off + 1
                                ),
                                seq: prot,
                                qual: None,
                                features: Vec::new(),
                            });
                            orf_idx += 1;
                        }
                        i = end + 1;
                    } else {
                        i += 1;
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| b.seq.len().cmp(&a.seq.len()).then_with(|| a.id.cmp(&b.id)));
    out
}
