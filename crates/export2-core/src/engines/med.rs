//! Pure-Rust Healthcare, Clinical & Medical Imaging engine (`#![forbid(unsafe_code)]`).
//!
//! Supports 9 clinical, biosignal, and medical imaging formats (`MediaKind::Med`) with zero new dependencies:
//! - **DICOM** (`.dcm`, `.dicom`): Part-10 binary tags, patient/study/series metadata, private tags, window/level & pixel slice preview
//! - **HL7 v2** (`.hl7`): Pipe-delimited clinical messages (`MSH`/`PID`/`PV1`/`OBR`/`OBX`/`DG1`/`AL1`/`NTE`)
//! - **FHIR R4 JSON** (`.fhir.json`, `.fhir`): `Bundle`, `Patient`, `Observation`, `DiagnosticReport`, `Condition`, `MedicationRequest`
//! - **FHIR R4 NDJSON** (`.fhir.ndjson`): Bulk line-delimited FHIR resources
//! - **C-CDA XML** (`.cda`, `.ccda`): HL7 Clinical Document Architecture XML (`<ClinicalDocument>`)
//! - **EDF / EDF+** (`.edf`): European Data Format binary 256-byte + per-channel header & 16-bit physiological waveforms (EEG/ECG/PSG)
//! - **NIfTI-1** (`.nii`): Neuroimaging 348-byte binary 3D/4D volume header (`n+1\0`/`ni1\0`), voxel spacing & axial slice preview
//! - **WFDB Header** (`.hea`): `PhysioNet` / MIT-BIH ECG & biosignal record header, lead gain/baseline & clinical comments
//! - **ASTM E1394** (`.astm`, `.lis`): Clinical laboratory analyzer records (`H|`/`P|`/`O|`/`R|`/`C|`/`L|`)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use quick_xml::Reader;
use quick_xml::events::Event;
use serde_json::{Value as JsonValue, json};

use crate::bundle::BundleEntry;
use crate::diff::MedDiff;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, MedInfo, MedItemPreview};
use crate::recipe::Operation;

const MAX_MED_ITEMS: usize = 8_192;
const MAX_SIGNAL_SAMPLES: usize = 4_096;
const MAX_PIXEL_SIDE: usize = 64;

#[derive(Debug, Clone, Default)]
pub(crate) struct MedPatient {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) birth_date: String,
    pub(crate) sex: String,
    pub(crate) address: String,
    pub(crate) phone: String,
    pub(crate) ssn: String,
    pub(crate) mrn: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MedObservation {
    pub(crate) code: String,
    pub(crate) display: String,
    pub(crate) value: String,
    pub(crate) numeric_value: Option<f64>,
    pub(crate) unit: String,
    pub(crate) reference_range: String,
    pub(crate) abnormal: bool,
    pub(crate) timestamp: String,
    pub(crate) category: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MedChannel {
    pub(crate) label: String,
    pub(crate) transducer: String,
    pub(crate) unit: String,
    pub(crate) sample_rate_hz: f64,
    pub(crate) samples: Vec<f64>,
    pub(crate) gain: f64,
    pub(crate) baseline: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct MedDoc {
    pub(crate) med_kind: String,
    pub(crate) modality: Option<String>,
    pub(crate) study_uid: Option<String>,
    pub(crate) accession: Option<String>,
    pub(crate) institution: Option<String>,
    pub(crate) physician: Option<String>,
    pub(crate) patients: Vec<MedPatient>,
    pub(crate) observations: Vec<MedObservation>,
    pub(crate) channels: Vec<MedChannel>,
    pub(crate) notes: Vec<String>,
    pub(crate) metadata: BTreeMap<String, String>,
    pub(crate) dicom_private_tags: Vec<(u16, u16)>,
    pub(crate) volume_dims: Vec<u32>,
    pub(crate) voxel_spacing_mm: Vec<f64>,
    pub(crate) window_center: Option<f64>,
    pub(crate) window_width: Option<f64>,
    pub(crate) pixel_rows: usize,
    pub(crate) pixel_cols: usize,
    pub(crate) pixel_values: Vec<f64>,
    pub(crate) duration_secs: f64,
}

impl MedDoc {
    fn new(kind: &str) -> Self {
        Self {
            med_kind: kind.to_owned(),
            modality: None,
            study_uid: None,
            accession: None,
            institution: None,
            physician: None,
            patients: Vec::new(),
            observations: Vec::new(),
            channels: Vec::new(),
            notes: Vec::new(),
            metadata: BTreeMap::new(),
            dicom_private_tags: Vec::new(),
            volume_dims: Vec::new(),
            voxel_spacing_mm: Vec::new(),
            window_center: None,
            window_width: None,
            pixel_rows: 0,
            pixel_cols: 0,
            pixel_values: Vec::new(),
            duration_secs: 0.0,
        }
    }
}

fn med_kind_for_format(format: Format) -> &'static str {
    match format {
        Format::Dicom => "DICOM",
        Format::Hl7 => "HL7 v2",
        Format::FhirJson => "FHIR R4 JSON",
        Format::FhirNdjson => "FHIR R4 NDJSON",
        Format::Cda => "C-CDA XML",
        Format::Edf => "EDF/EDF+",
        Format::Nifti => "NIfTI-1",
        Format::Wfdb => "WFDB ECG",
        Format::Astm => "ASTM E1394",
        _ => "Medical",
    }
}

pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_med(format, bytes)?;
    let info = build_med_info(&doc);
    let mut inspection = AssetInspection::new(format, bytes.len());
    inspection.kind = MediaKind::Med;
    inspection.width = Some(960);
    inspection.height = Some(560);
    inspection.med = Some(info);
    inspection.export_targets = format.export_targets().to_vec();
    Ok(inspection)
}

pub(crate) fn process(
    format: Format,
    bytes: &[u8],
    ops: &[Operation],
    target: Format,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_med(format, bytes)?;
    let mut applied = Vec::new();

    for op in ops {
        match op {
            Operation::MedDeidentifyHipaa => {
                let n = apply_deidentify_hipaa(&mut doc);
                applied.push(format!("med-deidentify-hipaa ({n} PHI fields redacted)"));
            }
            Operation::MedFilterObservations {
                code,
                abnormal_only,
                min_value,
                max_value,
                query,
            } => {
                let before = doc.observations.len();
                apply_filter_observations(
                    &mut doc,
                    code.as_deref(),
                    *abnormal_only,
                    *min_value,
                    *max_value,
                    query.as_deref(),
                );
                applied.push(format!(
                    "med-filter-observations ({before} -> {} observations)",
                    doc.observations.len()
                ));
            }
            Operation::MedFilterChannels { channels, drop } => {
                let before = doc.channels.len();
                apply_filter_channels(&mut doc, channels, *drop);
                applied.push(format!(
                    "med-filter-channels ({before} -> {} channels)",
                    doc.channels.len()
                ));
            }
            Operation::MedTrimSignal {
                start_secs,
                end_secs,
            } => {
                let dur = apply_trim_signal(&mut doc, *start_secs, *end_secs);
                applied.push(format!("med-trim-signal ({dur:.2}s window)"));
            }
            Operation::MedNormalizeUnits => {
                let converted = apply_normalize_units(&mut doc);
                applied.push(format!(
                    "med-normalize-units ({converted} observations normalized)"
                ));
            }
            Operation::MedWindowLevel { center, width } => {
                let w = width.abs().max(1.0);
                doc.window_center = Some(*center);
                doc.window_width = Some(w);
                applied.push(format!("med-window-level (WL={center:.1}, WW={w:.1})"));
            }
            Operation::MedStripNotes => {
                let removed = apply_strip_notes(&mut doc);
                applied.push(format!(
                    "med-strip-notes ({removed} notes/private tags removed)"
                ));
            }
            Operation::MedSort { by, descending } => {
                apply_sort(&mut doc, by, *descending);
                applied.push(format!(
                    "med-sort ({by}, {})",
                    if *descending { "desc" } else { "asc" }
                ));
            }
            Operation::MedFlagAbnormal => {
                let flagged = apply_flag_abnormal(&mut doc);
                applied.push(format!("med-flag-abnormal ({flagged} abnormal observations flagged)"));
            }
            Operation::MedResampleSignal { target_hz } => {
                let n = apply_resample_signal(&mut doc, *target_hz);
                applied.push(format!("med-resample-signal ({n} channels -> {target_hz:.1} Hz)"));
            }
            _ => {}
        }
    }

    let out = encode_med(&doc, target)?;
    Ok((out, applied))
}

/// Merges multiple clinical, biosignal, or imaging metadata files into one unified target format.
pub fn merge_med(inputs: &[(&str, &[u8])], target: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec("med", "merge_med requires at least one input"));
    }
    let mut merged = MedDoc::new(med_kind_for_format(target));

    for (idx, (name, bytes)) in inputs.iter().enumerate() {
        let fmt = Format::detect(Some(std::path::Path::new(name)), bytes)?;
        let doc = parse_med(fmt, bytes)?;
        if idx == 0 {
            merged.modality = doc.modality;
            merged.study_uid = doc.study_uid;
            merged.accession = doc.accession;
            merged.institution = doc.institution;
            merged.physician = doc.physician;
            merged.volume_dims = doc.volume_dims;
            merged.voxel_spacing_mm = doc.voxel_spacing_mm;
            merged.window_center = doc.window_center;
            merged.window_width = doc.window_width;
            merged.pixel_rows = doc.pixel_rows;
            merged.pixel_cols = doc.pixel_cols;
            merged.pixel_values = doc.pixel_values;
            merged.duration_secs = doc.duration_secs;
        }
        for (k, v) in doc.metadata {
            merged.metadata.entry(k).or_insert(v);
        }
        for p in doc.patients {
            if merged.patients.len() < MAX_MED_ITEMS {
                merged.patients.push(p);
            }
        }
        for o in doc.observations {
            if merged.observations.len() < MAX_MED_ITEMS {
                merged.observations.push(o);
            }
        }
        for c in doc.channels {
            if merged.channels.len() < MAX_MED_ITEMS {
                merged.channels.push(c);
            }
        }
        for n in doc.notes {
            if merged.notes.len() < MAX_MED_ITEMS {
                merged.notes.push(n);
            }
        }
        for tag in doc.dicom_private_tags {
            if !merged.dicom_private_tags.contains(&tag) {
                merged.dicom_private_tags.push(tag);
            }
        }
    }

    // Deduplicate identical patient IDs and observations
    let mut seen_pat = BTreeSet::new();
    merged.patients.retain(|p| {
        let key = format!("{}:{}", p.id.to_ascii_lowercase(), p.name.to_ascii_lowercase());
        seen_pat.insert(key)
    });
    let mut seen_obs = BTreeSet::new();
    merged.observations.retain(|o| {
        let key = format!(
            "{}:{}:{}:{}",
            o.code.to_ascii_lowercase(),
            o.value,
            o.unit,
            o.timestamp
        );
        seen_obs.insert(key)
    });

    encode_med(&merged, target)
}

/// Computes a structural clinical, biosignal, and HIPAA PHI diff between two medical files.
pub(crate) fn diff_med(
    before_fmt: Format,
    before_bytes: &[u8],
    after_fmt: Format,
    after_bytes: &[u8],
) -> Option<MedDiff> {
    let doc_a = parse_med(before_fmt, before_bytes).ok()?;
    let doc_b = parse_med(after_fmt, after_bytes).ok()?;
    let info_a = build_med_info(&doc_a);
    let info_b = build_med_info(&doc_b);

    let codes_a: BTreeSet<String> = doc_a
        .observations
        .iter()
        .map(|o| o.code.clone())
        .filter(|c| !c.is_empty())
        .collect();
    let codes_b: BTreeSet<String> = doc_b
        .observations
        .iter()
        .map(|o| o.code.clone())
        .filter(|c| !c.is_empty())
        .collect();

    Some(MedDiff {
        patients_delta: (info_b.patient_count as i64) - (info_a.patient_count as i64),
        observations_delta: (info_b.observation_count as i64) - (info_a.observation_count as i64),
        abnormal_delta: (info_b.abnormal_count as i64) - (info_a.abnormal_count as i64),
        channels_delta: (info_b.channel_count as i64) - (info_a.channel_count as i64),
        phi_delta: (info_b.phi_findings.len() as i64) - (info_a.phi_findings.len() as i64),
        added_codes: codes_b.difference(&codes_a).take(16).cloned().collect(),
        removed_codes: codes_a.difference(&codes_b).take(16).cloned().collect(),
    })
}

/// Explodes a medical artifact into per-channel CSVs or per-observation FHIR slices plus `med-audit.json` and `#med-chart` SVG.
pub(crate) fn explode_med(format: Format, bytes: &[u8], stem: &str) -> Result<Vec<BundleEntry>> {
    let doc = parse_med(format, bytes)?;
    let info = build_med_info(&doc);
    let mut entries = Vec::new();

    if !doc.channels.is_empty() {
        for (idx, ch) in doc.channels.iter().take(16).enumerate() {
            let mut csv = String::from("sample_index,time_secs,value\n");
            let sr = if ch.sample_rate_hz > 0.0 {
                ch.sample_rate_hz
            } else {
                1.0
            };
            for (si, v) in ch.samples.iter().take(1024).enumerate() {
                let _ = writeln!(csv, "{si},{:.4},{v:.4}", (si as f64) / sr);
            }
            entries.push(BundleEntry {
                path: format!(
                    "{stem}_ch{:02}_{}.csv",
                    idx + 1,
                    sanitize_slug(&ch.label)
                ),
                bytes: csv.into_bytes(),
                input_bytes: bytes.len(),
                format: "csv".to_owned(),
            });
        }
    } else if !doc.observations.is_empty() {
        for (idx, obs) in doc.observations.iter().take(16).enumerate() {
            let mut sub = MedDoc::new("FHIR R4 JSON");
            sub.patients = doc.patients.iter().take(1).cloned().collect();
            sub.observations.push(obs.clone());
            entries.push(BundleEntry {
                path: format!(
                    "{stem}_obs{:02}_{}.fhir.json",
                    idx + 1,
                    sanitize_slug(&obs.code)
                ),
                bytes: encode_fhir_json(&sub),
                input_bytes: bytes.len(),
                format: "fhirjson".to_owned(),
            });
        }
    } else {
        entries.push(BundleEntry {
            path: format!("{stem}_bundle.fhir.json"),
            bytes: encode_fhir_json(&doc),
            input_bytes: bytes.len(),
            format: "fhirjson".to_owned(),
        });
    }

    entries.push(BundleEntry {
        path: format!("{stem}_chart.svg"),
        bytes: render_med_svg(&doc, &info).into_bytes(),
        input_bytes: bytes.len(),
        format: "svg".to_owned(),
    });
    entries.push(BundleEntry {
        path: "med-audit.json".to_owned(),
        bytes: encode_json_report(&doc, &info).into_bytes(),
        input_bytes: bytes.len(),
        format: "jsondata".to_owned(),
    });
    Ok(entries)
}

// ---------------------------------------------------------------------------
// Parsers Across All 9 Healthcare / Clinical / Medical Imaging Formats
// ---------------------------------------------------------------------------

fn parse_med(format: Format, bytes: &[u8]) -> Result<MedDoc> {
    match format {
        Format::Dicom => parse_dicom(bytes),
        Format::Hl7 => parse_hl7(&String::from_utf8_lossy(bytes)),
        Format::FhirJson => parse_fhir_json(&String::from_utf8_lossy(bytes)),
        Format::FhirNdjson => parse_fhir_ndjson(&String::from_utf8_lossy(bytes)),
        Format::Cda => parse_cda(&String::from_utf8_lossy(bytes)),
        Format::Edf => parse_edf(bytes),
        Format::Nifti => parse_nifti(bytes),
        Format::Wfdb => parse_wfdb(&String::from_utf8_lossy(bytes)),
        Format::Astm => parse_astm(&String::from_utf8_lossy(bytes)),
        _ => Err(Error::codec(
            format.extension(),
            format!("unsupported medical source format {format}"),
        )),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "walks binary Part-10 DICOM tags, explicit/implicit VR lengths, private groups, and pixel data"
)]
fn parse_dicom(bytes: &[u8]) -> Result<MedDoc> {
    if bytes.len() < 136 || &bytes[128..132] != b"DICM" {
        return Err(Error::codec(
            "dicom",
            "invalid DICOM Part-10 header (missing DICM magic at offset 128)",
        ));
    }
    let mut doc = MedDoc::new("DICOM");
    let mut patient = MedPatient::default();
    let mut bits_allocated: u16 = 8;
    let mut pixel_representation: u16 = 0;
    let mut rescale_intercept = 0.0f64;
    let mut rescale_slope = 1.0f64;
    let mut orig_rows = 0usize;
    let mut orig_cols = 0usize;
    let mut pos = 132usize;
    let mut tags_parsed = 0usize;

    while pos + 8 <= bytes.len() && tags_parsed < MAX_MED_ITEMS {
        let group = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
        let elem = u16::from_le_bytes([bytes[pos + 2], bytes[pos + 3]]);
        pos += 4;
        tags_parsed += 1;

        let vr_bytes = [bytes[pos], bytes[pos + 1]];
        let explicit_vr = vr_bytes[0].is_ascii_uppercase() && vr_bytes[1].is_ascii_uppercase();
        let (vr, val_len) = if explicit_vr {
            let vr_str = [vr_bytes[0], vr_bytes[1]];
            let is_long = matches!(
                &vr_str,
                b"OB" | b"OD" | b"OF" | b"OL" | b"OW" | b"SQ" | b"UC" | b"UN" | b"UR" | b"UT"
            );
            if is_long {
                if pos + 8 > bytes.len() {
                    break;
                }
                let len = u32::from_le_bytes([
                    bytes[pos + 4],
                    bytes[pos + 5],
                    bytes[pos + 6],
                    bytes[pos + 7],
                ]);
                pos += 8;
                (vr_str, len)
            } else {
                let len = u32::from(u16::from_le_bytes([bytes[pos + 2], bytes[pos + 3]]));
                pos += 4;
                (vr_str, len)
            }
        } else {
            let len = u32::from_le_bytes([
                bytes[pos],
                bytes[pos + 1],
                bytes[pos + 2],
                bytes[pos + 3],
            ]);
            pos += 4;
            (*b"UN", len)
        };

        if val_len == 0xFFFF_FFFF {
            // Undefined length sequence/encapsulated payload; stop safely
            break;
        }
        let len_usize = usize::try_from(val_len).unwrap_or(usize::MAX);
        let Some(end) = pos.checked_add(len_usize).filter(|&e| e <= bytes.len()) else {
            break;
        };
        let val = &bytes[pos..end];
        pos = end;

        if (group & 1) == 1 && group != 0xFFFF {
            doc.dicom_private_tags.push((group, elem));
            continue;
        }

        let str_val = || {
            String::from_utf8_lossy(val)
                .trim_matches(|c: char| c == '\0' || c.is_whitespace())
                .to_owned()
        };

        match (group, elem) {
            (0x0008, 0x0020) => {
                let d = str_val();
                if !d.is_empty() {
                    doc.metadata.insert("dicom.study_date".to_owned(), d);
                }
            }
            (0x0008, 0x0050) => doc.accession = Some(str_val()),
            (0x0008, 0x0060) => doc.modality = Some(str_val()),
            (0x0008, 0x0080) => doc.institution = Some(str_val()),
            (0x0008, 0x0090) => doc.physician = Some(str_val()),
            (0x0008, 0x1030) => {
                doc.metadata.insert("StudyDescription".to_owned(), str_val());
            }
            (0x0010, 0x0010) => patient.name = str_val(),
            (0x0010, 0x0020) => {
                let id = str_val();
                patient.mrn.clone_from(&id);
                patient.id = id;
            }
            (0x0010, 0x0030) => patient.birth_date = str_val(),
            (0x0010, 0x0040) => patient.sex = str_val(),
            (0x0020, 0x000D) => doc.study_uid = Some(str_val()),
            (0x0028, 0x0010) if val.len() >= 2 => {
                orig_rows = usize::from(u16::from_le_bytes([val[0], val[1]]));
                doc.pixel_rows = orig_rows;
            }
            (0x0028, 0x0011) if val.len() >= 2 => {
                orig_cols = usize::from(u16::from_le_bytes([val[0], val[1]]));
                doc.pixel_cols = orig_cols;
            }
            (0x0028, 0x0030) => {
                let s = str_val();
                doc.voxel_spacing_mm = s
                    .split('\\')
                    .filter_map(|p| p.trim().parse::<f64>().ok())
                    .collect();
            }
            (0x0028, 0x0100) if val.len() >= 2 => {
                bits_allocated = u16::from_le_bytes([val[0], val[1]]);
            }
            (0x0028, 0x0103) if val.len() >= 2 => {
                pixel_representation = u16::from_le_bytes([val[0], val[1]]);
            }
            (0x0028, 0x1050) => {
                let s = str_val();
                if let Some(first) = s.split('\\').next()
                    && let Ok(v) = first.trim().parse::<f64>()
                {
                    doc.window_center = Some(v);
                }
            }
            (0x0028, 0x1051) => {
                let s = str_val();
                if let Some(first) = s.split('\\').next()
                    && let Ok(v) = first.trim().parse::<f64>()
                {
                    doc.window_width = Some(v.abs().max(1.0));
                }
            }
            (0x0028, 0x1052) => {
                if let Ok(v) = str_val().parse::<f64>()
                    && v.is_finite()
                {
                    rescale_intercept = v;
                    doc.metadata
                        .insert("dicom.rescale_intercept".to_owned(), format!("{v}"));
                }
            }
            (0x0028, 0x1053) => {
                if let Ok(v) = str_val().parse::<f64>()
                    && v.is_finite()
                    && v != 0.0
                {
                    rescale_slope = v;
                    doc.metadata
                        .insert("dicom.rescale_slope".to_owned(), format!("{v}"));
                }
            }
            (0x7FE0, 0x0010) => {
                let src_r = orig_rows.max(1);
                let src_c = orig_cols.max(1);
                let dst_r = src_r.min(MAX_PIXEL_SIDE);
                let dst_c = src_c.min(MAX_PIXEL_SIDE);
                let is_u16 = bits_allocated > 8 && vr != *b"OB";
                let mut pixels = Vec::with_capacity(dst_r * dst_c);
                for r in 0..dst_r {
                    let sr = (r * src_r) / dst_r;
                    for c in 0..dst_c {
                        let sc = (c * src_c) / dst_c;
                        let idx = sr.saturating_mul(src_c).saturating_add(sc);
                        let raw = if is_u16 {
                            let off = idx.saturating_mul(2);
                            if off + 2 <= val.len() {
                                if pixel_representation == 1 {
                                    f64::from(i16::from_le_bytes([val[off], val[off + 1]]))
                                } else {
                                    f64::from(u16::from_le_bytes([val[off], val[off + 1]]))
                                }
                            } else {
                                0.0
                            }
                        } else {
                            val.get(idx).copied().map_or(0.0, f64::from)
                        };
                        pixels.push(raw * rescale_slope + rescale_intercept);
                    }
                }
                doc.pixel_rows = dst_r;
                doc.pixel_cols = dst_c;
                doc.pixel_values = pixels;
            }
            _ => {}
        }
    }

    if orig_rows > 0 && orig_cols > 0 {
        doc.volume_dims = vec![orig_cols as u32, orig_rows as u32, 1];
    } else if doc.pixel_rows > 0 && doc.pixel_cols > 0 {
        doc.volume_dims = vec![doc.pixel_cols as u32, doc.pixel_rows as u32, 1];
    }
    if !patient.name.is_empty()
        || !patient.id.is_empty()
        || !patient.birth_date.is_empty()
        || !patient.sex.is_empty()
    {
        doc.patients.push(patient);
    }
    if doc.modality.is_none() {
        doc.modality = Some("OT".to_owned());
    }
    Ok(doc)
}

#[expect(clippy::too_many_lines, reason = "parses HL7 v2 MSH, PID, PV1, OBR, OBX, DG1, and NTE segments")]
fn parse_hl7(text: &str) -> Result<MedDoc> {
    let mut doc = MedDoc::new("HL7 v2");
    let mut saw_seg = false;

    for raw in text.split(['\r', '\n']) {
        let line = raw.trim();
        let fields: Vec<&str> = line.split('|').collect();
        let seg = fields.first().copied().unwrap_or("").trim();
        if seg.len() != 3 || !seg.is_ascii() {
            continue;
        }
        match seg {
            "MSH" => {
                saw_seg = true;
                if let Some(app) = fields.get(2)
                    && !app.is_empty()
                {
                    doc.metadata
                        .insert("hl7.sending_app".to_owned(), (*app).to_owned());
                }
                if let Some(fac) = fields.get(3)
                    && !fac.is_empty()
                {
                    doc.institution = Some((*fac).to_owned());
                }
                if let Some(msg_type) = fields.get(8)
                    && !msg_type.is_empty()
                {
                    doc.metadata
                        .insert("hl7.message_type".to_owned(), (*msg_type).to_owned());
                }
            }
            "PID" => {
                saw_seg = true;
                let id_raw = fields.get(3).copied().unwrap_or("");
                let id = id_raw.split('^').next().unwrap_or("").to_owned();
                let name = fields
                    .get(5)
                    .copied()
                    .unwrap_or("")
                    .replace('^', " ")
                    .trim()
                    .to_owned();
                let birth_date = fields.get(7).copied().unwrap_or("").to_owned();
                let sex = fields.get(8).copied().unwrap_or("").to_owned();
                let address = fields
                    .get(11)
                    .copied()
                    .unwrap_or("")
                    .replace('^', ", ")
                    .trim_matches(|c: char| c == ',' || c.is_whitespace())
                    .to_owned();
                let phone = fields.get(13).copied().unwrap_or("").to_owned();
                let ssn = fields.get(19).copied().unwrap_or("").to_owned();
                doc.patients.push(MedPatient {
                    mrn: id.clone(),
                    id,
                    name,
                    birth_date,
                    sex,
                    address,
                    phone,
                    ssn,
                });
            }
            "PV1" => {
                saw_seg = true;
                if let Some(doc_name) = fields.get(7)
                    && !doc_name.trim().is_empty()
                {
                    doc.physician = Some(doc_name.replace('^', " ").trim().to_owned());
                }
            }
            "OBR" => {
                saw_seg = true;
                if let Some(acc) = fields.get(3).or_else(|| fields.get(2))
                    && !acc.trim().is_empty()
                {
                    doc.accession = Some((*acc).trim().to_owned());
                }
            }
            "OBX" => {
                saw_seg = true;
                if doc.observations.len() >= MAX_MED_ITEMS {
                    continue;
                }
                let id_field = fields.get(3).copied().unwrap_or("");
                let mut parts = id_field.split('^');
                let code = parts.next().unwrap_or("OBS").trim().to_owned();
                let display = parts
                    .next()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(&code)
                    .trim()
                    .to_owned();
                let value = fields.get(5).copied().unwrap_or("").trim().to_owned();
                let numeric_value = value.parse::<f64>().ok();
                let unit = fields
                    .get(6)
                    .copied()
                    .unwrap_or("")
                    .split('^')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                let reference_range = fields.get(7).copied().unwrap_or("").trim().to_owned();
                let flag = fields.get(8).copied().unwrap_or("").trim();
                let abnormal = is_abnormal_flag(flag);
                let timestamp = fields.get(14).copied().unwrap_or("").trim().to_owned();
                doc.observations.push(MedObservation {
                    code,
                    display,
                    value,
                    numeric_value,
                    unit,
                    reference_range,
                    abnormal,
                    timestamp,
                    category: "laboratory".to_owned(),
                });
            }
            "DG1" => {
                saw_seg = true;
                let diag = fields.get(3).copied().unwrap_or("");
                if !diag.is_empty() {
                    let mut p = diag.split('^');
                    let code = p.next().unwrap_or("DX").to_owned();
                    let display = p.next().unwrap_or(&code).to_owned();
                    doc.observations.push(MedObservation {
                        code,
                        display: display.clone(),
                        value: display,
                        numeric_value: None,
                        unit: String::new(),
                        reference_range: String::new(),
                        abnormal: false,
                        timestamp: String::new(),
                        category: "diagnosis".to_owned(),
                    });
                }
            }
            "NTE" => {
                saw_seg = true;
                if let Some(note) = fields.get(3)
                    && !note.trim().is_empty()
                {
                    doc.notes.push((*note).trim().to_owned());
                }
            }
            _ => {}
        }
    }

    if !saw_seg {
        return Err(Error::codec("hl7", "no valid HL7 v2 segments found"));
    }
    Ok(doc)
}

fn parse_fhir_json(text: &str) -> Result<MedDoc> {
    let val: JsonValue =
        serde_json::from_str(text).map_err(|e| Error::codec("fhirjson", e.to_string()))?;
    let mut doc = MedDoc::new("FHIR R4 JSON");
    ingest_fhir_value(&val, &mut doc);
    if doc.patients.is_empty()
        && doc.observations.is_empty()
        && doc.notes.is_empty()
        && val.get("resourceType").is_none()
    {
        return Err(Error::codec("fhirjson", "missing FHIR resourceType"));
    }
    Ok(doc)
}

fn parse_fhir_ndjson(text: &str) -> Result<MedDoc> {
    let mut doc = MedDoc::new("FHIR R4 NDJSON");
    let mut parsed_any = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<JsonValue>(line)
            && val.get("resourceType").is_some()
        {
            parsed_any = true;
            ingest_fhir_value(&val, &mut doc);
        }
    }
    if !parsed_any {
        return Err(Error::codec(
            "fhirndjson",
            "no valid FHIR R4 NDJSON resources found",
        ));
    }
    Ok(doc)
}

#[expect(
    clippy::too_many_lines,
    reason = "maps FHIR R4 Bundle, Patient, Observation, Condition, and DiagnosticReport into MedDoc"
)]
fn ingest_fhir_value(val: &JsonValue, doc: &mut MedDoc) {
    let Some(rtype) = val.get("resourceType").and_then(JsonValue::as_str) else {
        return;
    };
    match rtype {
        "Bundle" => {
            if let Some(btype) = val.get("type").and_then(JsonValue::as_str) {
                doc.metadata
                    .insert("fhir.bundle_type".to_owned(), btype.to_owned());
            }
            if let Some(entries) = val.get("entry").and_then(JsonValue::as_array) {
                for entry in entries.iter().take(MAX_MED_ITEMS) {
                    if let Some(res) = entry.get("resource") {
                        ingest_fhir_value(res, doc);
                    }
                }
            }
        }
        "Patient" => {
            let id = val
                .get("id")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_owned();
            let mrn = val
                .get("identifier")
                .and_then(JsonValue::as_array)
                .and_then(|arr| arr.first())
                .and_then(|i| i.get("value"))
                .and_then(JsonValue::as_str)
                .unwrap_or(&id)
                .to_owned();
            let name = val
                .get("name")
                .and_then(JsonValue::as_array)
                .and_then(|arr| arr.first())
                .map(|n| {
                    if let Some(t) = n.get("text").and_then(JsonValue::as_str) {
                        return t.to_owned();
                    }
                    let given = n
                        .get("given")
                        .and_then(JsonValue::as_array)
                        .map(|g| {
                            g.iter()
                                .filter_map(JsonValue::as_str)
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .unwrap_or_default();
                    let fam = n.get("family").and_then(JsonValue::as_str).unwrap_or("");
                    format!("{given} {fam}").trim().to_owned()
                })
                .unwrap_or_default();
            let birth_date = val
                .get("birthDate")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_owned();
            let sex = val
                .get("gender")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_owned();
            let phone = val
                .get("telecom")
                .and_then(JsonValue::as_array)
                .and_then(|arr| {
                    arr.iter()
                        .find_map(|t| t.get("value").and_then(JsonValue::as_str))
                })
                .unwrap_or("")
                .to_owned();
            let address = val
                .get("address")
                .and_then(JsonValue::as_array)
                .and_then(|arr| arr.first())
                .map(|a| {
                    let line = a
                        .get("line")
                        .and_then(JsonValue::as_array)
                        .and_then(|l| l.first())
                        .and_then(JsonValue::as_str)
                        .unwrap_or("");
                    let city = a.get("city").and_then(JsonValue::as_str).unwrap_or("");
                    let zip = a.get("postalCode").and_then(JsonValue::as_str).unwrap_or("");
                    [line, city, zip]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            doc.patients.push(MedPatient {
                id,
                name,
                birth_date,
                sex,
                address,
                phone,
                ssn: String::new(),
                mrn,
            });
        }
        "Observation" => {
            if doc.observations.len() >= MAX_MED_ITEMS {
                return;
            }
            let coding = val
                .get("code")
                .and_then(|c| c.get("coding"))
                .and_then(JsonValue::as_array)
                .and_then(|a| a.first());
            let code = coding
                .and_then(|c| c.get("code"))
                .and_then(JsonValue::as_str)
                .unwrap_or("OBS")
                .to_owned();
            let display = coding
                .and_then(|c| c.get("display"))
                .and_then(JsonValue::as_str)
                .or_else(|| {
                    val.get("code")
                        .and_then(|c| c.get("text"))
                        .and_then(JsonValue::as_str)
                })
                .unwrap_or(&code)
                .to_owned();

            let (value, numeric_value, unit) =
                if let Some(vq) = val.get("valueQuantity").and_then(JsonValue::as_object) {
                    let num = vq.get("value").and_then(JsonValue::as_f64);
                    let s = num.map_or_else(String::new, |n| format!("{n}"));
                    let u = vq
                        .get("unit")
                        .or_else(|| vq.get("code"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("")
                        .to_owned();
                    (s, num, u)
                } else if let Some(vs) = val.get("valueString").and_then(JsonValue::as_str) {
                    (vs.to_owned(), vs.parse::<f64>().ok(), String::new())
                } else {
                    (String::new(), None, String::new())
                };

            let reference_range = val
                .get("referenceRange")
                .and_then(JsonValue::as_array)
                .and_then(|arr| arr.first())
                .map(|rr| {
                    if let Some(t) = rr.get("text").and_then(JsonValue::as_str) {
                        return t.to_owned();
                    }
                    let lo = rr
                        .get("low")
                        .and_then(|v| v.get("value"))
                        .and_then(JsonValue::as_f64);
                    let hi = rr
                        .get("high")
                        .and_then(|v| v.get("value"))
                        .and_then(JsonValue::as_f64);
                    match (lo, hi) {
                        (Some(a), Some(b)) => format!("{a}-{b}"),
                        (Some(a), None) => format!(">={a}"),
                        (None, Some(b)) => format!("<={b}"),
                        _ => String::new(),
                    }
                })
                .unwrap_or_default();

            let interp_code = val
                .get("interpretation")
                .and_then(JsonValue::as_array)
                .and_then(|a| a.first())
                .and_then(|i| i.get("coding"))
                .and_then(JsonValue::as_array)
                .and_then(|c| c.first())
                .and_then(|c| c.get("code"))
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            let abnormal = is_abnormal_flag(interp_code);
            let timestamp = val
                .get("effectiveDateTime")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_owned();

            if let Some(notes) = val.get("note").and_then(JsonValue::as_array) {
                for n in notes {
                    if let Some(t) = n.get("text").and_then(JsonValue::as_str) {
                        doc.notes.push(t.to_owned());
                    }
                }
            }

            let components = val.get("component").and_then(JsonValue::as_array);
            if !value.is_empty() || components.is_none_or(Vec::is_empty) {
                doc.observations.push(MedObservation {
                    code,
                    display,
                    value,
                    numeric_value,
                    unit,
                    reference_range,
                    abnormal,
                    timestamp: timestamp.clone(),
                    category: "laboratory".to_owned(),
                });
            }
            if let Some(comps) = components {
                for comp in comps {
                    if doc.observations.len() >= MAX_MED_ITEMS {
                        break;
                    }
                    let c_coding = comp
                        .get("code")
                        .and_then(|c| c.get("coding"))
                        .and_then(JsonValue::as_array)
                        .and_then(|a| a.first());
                    let c_code = c_coding
                        .and_then(|c| c.get("code"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("COMP")
                        .to_owned();
                    let c_display = c_coding
                        .and_then(|c| c.get("display"))
                        .and_then(JsonValue::as_str)
                        .or_else(|| {
                            comp.get("code")
                                .and_then(|c| c.get("text"))
                                .and_then(JsonValue::as_str)
                        })
                        .unwrap_or(&c_code)
                        .to_owned();
                    let (c_val, c_num, c_unit) =
                        if let Some(vq) = comp.get("valueQuantity").and_then(JsonValue::as_object) {
                            let num = vq.get("value").and_then(JsonValue::as_f64);
                            let s = num.map_or_else(String::new, |n| format!("{n}"));
                            let u = vq
                                .get("unit")
                                .or_else(|| vq.get("code"))
                                .and_then(JsonValue::as_str)
                                .unwrap_or("")
                                .to_owned();
                            (s, num, u)
                        } else if let Some(vs) = comp.get("valueString").and_then(JsonValue::as_str)
                        {
                            (vs.to_owned(), vs.parse::<f64>().ok(), String::new())
                        } else {
                            continue;
                        };
                    let c_rr = comp
                        .get("referenceRange")
                        .and_then(JsonValue::as_array)
                        .and_then(|arr| arr.first())
                        .and_then(|rr| rr.get("text"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let c_interp = comp
                        .get("interpretation")
                        .and_then(JsonValue::as_array)
                        .and_then(|a| a.first())
                        .and_then(|i| i.get("coding"))
                        .and_then(JsonValue::as_array)
                        .and_then(|c| c.first())
                        .and_then(|c| c.get("code"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("");
                    doc.observations.push(MedObservation {
                        code: c_code,
                        display: c_display,
                        value: c_val,
                        numeric_value: c_num,
                        unit: c_unit,
                        reference_range: c_rr,
                        abnormal: is_abnormal_flag(c_interp),
                        timestamp: timestamp.clone(),
                        category: "vital-signs".to_owned(),
                    });
                }
            }
        }
        "Condition" | "DiagnosticReport" | "MedicationRequest" => {
            if let Some(code_obj) = val.get("code") {
                let coding = code_obj
                    .get("coding")
                    .and_then(JsonValue::as_array)
                    .and_then(|a| a.first());
                let code = coding
                    .and_then(|c| c.get("code"))
                    .and_then(JsonValue::as_str)
                    .unwrap_or(rtype)
                    .to_owned();
                let display = coding
                    .and_then(|c| c.get("display"))
                    .and_then(JsonValue::as_str)
                    .or_else(|| code_obj.get("text").and_then(JsonValue::as_str))
                    .unwrap_or(&code)
                    .to_owned();
                doc.observations.push(MedObservation {
                    code,
                    display: display.clone(),
                    value: display,
                    numeric_value: None,
                    unit: String::new(),
                    reference_range: String::new(),
                    abnormal: false,
                    timestamp: val
                        .get("recordedDate")
                        .or_else(|| val.get("effectiveDateTime"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    category: rtype.to_ascii_lowercase(),
                });
            }
        }
        _ => {}
    }
}

#[expect(clippy::too_many_lines, reason = "parses C-CDA XML patientRole, observations, reference ranges, and narrative notes")]
fn parse_cda(text: &str) -> Result<MedDoc> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut doc = MedDoc::new("C-CDA XML");
    let mut pat = MedPatient::default();
    let mut in_patient = false;
    let mut in_obs = false;
    let mut in_ref_range = false;
    let mut ref_low: Option<String> = None;
    let mut ref_high: Option<String> = None;
    let mut cur_obs = MedObservation::default();
    let mut cur_tag = String::new();
    let mut saw_cda = false;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                cur_tag.clone_from(&name);
                if name == "ClinicalDocument" {
                    saw_cda = true;
                } else if name == "patientRole" {
                    in_patient = true;
                } else if name == "observation" {
                    in_obs = true;
                    in_ref_range = false;
                    ref_low = None;
                    ref_high = None;
                    cur_obs = MedObservation {
                        category: "clinical".to_owned(),
                        ..Default::default()
                    };
                } else if in_obs && (name == "referenceRange" || name == "observationRange") {
                    in_ref_range = true;
                }
                apply_cda_attrs(
                    &e,
                    &name,
                    in_patient,
                    in_obs,
                    in_ref_range,
                    &mut pat,
                    &mut cur_obs,
                    &mut ref_low,
                    &mut ref_high,
                );
            }
            Ok(Event::Empty(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                if name == "ClinicalDocument" {
                    saw_cda = true;
                }
                apply_cda_attrs(
                    &e,
                    &name,
                    in_patient,
                    in_obs,
                    in_ref_range,
                    &mut pat,
                    &mut cur_obs,
                    &mut ref_low,
                    &mut ref_high,
                );
            }
            Ok(Event::Text(t)) => {
                let content = t.unescape().unwrap_or_default().trim().to_owned();
                if content.is_empty() {
                    continue;
                }
                if in_patient {
                    match cur_tag.as_str() {
                        "given" | "family" => {
                            if !pat.name.is_empty() {
                                pat.name.push(' ');
                            }
                            pat.name.push_str(&content);
                        }
                        "streetAddressLine" | "city" | "postalCode" => {
                            if !pat.address.is_empty() {
                                pat.address.push_str(", ");
                            }
                            pat.address.push_str(&content);
                        }
                        _ => {}
                    }
                } else if in_obs && in_ref_range && cur_tag == "text" {
                    if cur_obs.reference_range.is_empty() {
                        cur_obs.reference_range = content;
                    }
                } else if cur_tag == "title" && !doc.metadata.contains_key("cda.title") {
                    doc.metadata.insert("cda.title".to_owned(), content);
                } else if cur_tag == "paragraph" || cur_tag == "note" {
                    doc.notes.push(content);
                }
            }
            Ok(Event::End(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                if name == "patientRole" {
                    in_patient = false;
                    if !pat.name.is_empty() || !pat.id.is_empty() {
                        doc.patients.push(pat.clone());
                        pat = MedPatient::default();
                    }
                } else if name == "referenceRange" || name == "observationRange" {
                    if cur_obs.reference_range.is_empty() {
                        match (&ref_low, &ref_high) {
                            (Some(lo), Some(hi)) => cur_obs.reference_range = format!("{lo}-{hi}"),
                            (Some(lo), None) => cur_obs.reference_range = format!(">={lo}"),
                            (None, Some(hi)) => cur_obs.reference_range = format!("<={hi}"),
                            (None, None) => {}
                        }
                    }
                    in_ref_range = false;
                } else if name == "observation" {
                    in_obs = false;
                    in_ref_range = false;
                    if !cur_obs.code.is_empty() || !cur_obs.value.is_empty() {
                        doc.observations.push(cur_obs.clone());
                    }
                }
                cur_tag.clear();
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::codec("cda", format!("malformed C-CDA XML: {e}"))),
            _ => {}
        }
        buf.clear();
    }

    if !saw_cda && doc.patients.is_empty() && doc.observations.is_empty() {
        return Err(Error::codec("cda", "missing ClinicalDocument root element"));
    }
    Ok(doc)
}

#[expect(clippy::too_many_arguments, reason = "maps C-CDA XML element attributes into patient, observation, and referenceRange state")]
fn apply_cda_attrs(
    e: &quick_xml::events::BytesStart<'_>,
    name: &str,
    in_patient: bool,
    in_obs: bool,
    in_ref_range: bool,
    pat: &mut MedPatient,
    obs: &mut MedObservation,
    ref_low: &mut Option<String>,
    ref_high: &mut Option<String>,
) {
    let mut attrs: BTreeMap<String, String> = BTreeMap::new();
    for a in e.attributes().flatten() {
        let k = String::from_utf8_lossy(a.key.as_ref()).into_owned();
        let v = String::from_utf8_lossy(&a.value).into_owned();
        attrs.insert(k, v);
    }
    if in_patient {
        match name {
            "id" => {
                if let Some(ext) = attrs.get("extension") {
                    pat.id.clone_from(ext);
                    pat.mrn.clone_from(ext);
                }
            }
            "birthTime" => {
                if let Some(v) = attrs.get("value") {
                    pat.birth_date.clone_from(v);
                }
            }
            "administrativeGenderCode" => {
                if let Some(c) = attrs.get("code") {
                    pat.sex.clone_from(c);
                }
            }
            "telecom" => {
                if let Some(v) = attrs.get("value") {
                    v.strip_prefix("tel:").unwrap_or(v).clone_into(&mut pat.phone);
                }
            }
            _ => {}
        }
    }
    if in_obs {
        if in_ref_range {
            if name == "low"
                && let Some(v) = attrs.get("value")
            {
                *ref_low = Some(v.clone());
            } else if name == "high"
                && let Some(v) = attrs.get("value")
            {
                *ref_high = Some(v.clone());
            }
            return;
        }
        match name {
            "code" => {
                if let Some(c) = attrs.get("code") {
                    obs.code.clone_from(c);
                }
                if let Some(d) = attrs.get("displayName") {
                    obs.display.clone_from(d);
                }
            }
            "value" => {
                if let Some(v) = attrs.get("value") {
                    obs.value.clone_from(v);
                    obs.numeric_value = v.parse::<f64>().ok();
                }
                if let Some(u) = attrs.get("unit") {
                    obs.unit.clone_from(u);
                }
            }
            "interpretationCode" => {
                if let Some(c) = attrs.get("code")
                    && is_abnormal_flag(c)
                {
                    obs.abnormal = true;
                }
            }
            "effectiveTime" => {
                if let Some(v) = attrs.get("value") {
                    obs.timestamp.clone_from(v);
                }
            }
            _ => {}
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "parses binary EDF/EDF+ 256-byte header, per-signal headers, and 16-bit LE biosignal records"
)]
fn parse_edf(bytes: &[u8]) -> Result<MedDoc> {
    if bytes.len() < 256 {
        return Err(Error::codec("edf", "truncated EDF header (< 256 bytes)"));
    }
    let version = ascii_trim(&bytes[0..8]);
    if version != "0" {
        return Err(Error::codec(
            "edf",
            format!("unexpected EDF version '{version}'"),
        ));
    }
    let mut doc = MedDoc::new("EDF/EDF+");
    doc.modality = Some("EEG".to_owned());

    let pat_field = ascii_trim(&bytes[8..88]);
    let rec_field = ascii_trim(&bytes[88..168]);
    let start_date = ascii_trim(&bytes[168..176]);
    let start_time = ascii_trim(&bytes[176..184]);
    let header_bytes: usize = ascii_trim(&bytes[184..192]).parse().unwrap_or(256);
    let reserved = ascii_trim(&bytes[192..236]);
    let num_records: i64 = ascii_trim(&bytes[236..244]).parse().unwrap_or(0);
    let record_dur: f64 = ascii_trim(&bytes[244..252]).parse().unwrap_or(1.0);
    let ns: usize = ascii_trim(&bytes[252..256]).parse().unwrap_or(0);

    if ns == 0 || ns > 256 || bytes.len() < 256 + ns * 256 {
        return Err(Error::codec("edf", "invalid EDF channel count or truncated signal headers"));
    }

    doc.metadata.insert("edf.patient".to_owned(), pat_field.clone());
    doc.metadata.insert("edf.recording".to_owned(), rec_field.clone());
    doc.metadata
        .insert("edf.start".to_owned(), format!("{start_date} {start_time}"));
    if !reserved.is_empty() {
        doc.metadata.insert("edf.reserved".to_owned(), reserved);
    }

    // Parse EDF+ space-separated patient subfields: code sex birthdate name
    let p_parts: Vec<&str> = pat_field.split_whitespace().collect();
    if !pat_field.is_empty() {
        doc.patients.push(MedPatient {
            id: p_parts.first().copied().unwrap_or("").to_owned(),
            mrn: p_parts.first().copied().unwrap_or("").to_owned(),
            sex: p_parts.get(1).copied().unwrap_or("").to_owned(),
            birth_date: p_parts.get(2).copied().unwrap_or("").to_owned(),
            name: p_parts
                .get(3)
                .copied()
                .unwrap_or(&pat_field)
                .replace('_', " "),
            ..Default::default()
        });
    }

    let mut offset = 256usize;
    let labels: Vec<String> = (0..ns)
        .map(|i| ascii_trim(&bytes[offset + i * 16..offset + (i + 1) * 16]))
        .collect();
    offset += ns * 16;
    let transducers: Vec<String> = (0..ns)
        .map(|i| ascii_trim(&bytes[offset + i * 80..offset + (i + 1) * 80]))
        .collect();
    offset += ns * 80;
    let units: Vec<String> = (0..ns)
        .map(|i| ascii_trim(&bytes[offset + i * 8..offset + (i + 1) * 8]))
        .collect();
    offset += ns * 8;
    let phys_mins: Vec<f64> = (0..ns)
        .map(|i| {
            ascii_trim(&bytes[offset + i * 8..offset + (i + 1) * 8])
                .parse()
                .unwrap_or(-100.0)
        })
        .collect();
    offset += ns * 8;
    let phys_maxs: Vec<f64> = (0..ns)
        .map(|i| {
            ascii_trim(&bytes[offset + i * 8..offset + (i + 1) * 8])
                .parse()
                .unwrap_or(100.0)
        })
        .collect();
    offset += ns * 8;
    let dig_mins: Vec<f64> = (0..ns)
        .map(|i| {
            ascii_trim(&bytes[offset + i * 8..offset + (i + 1) * 8])
                .parse()
                .unwrap_or(-32768.0)
        })
        .collect();
    offset += ns * 8;
    let dig_maxs: Vec<f64> = (0..ns)
        .map(|i| {
            ascii_trim(&bytes[offset + i * 8..offset + (i + 1) * 8])
                .parse()
                .unwrap_or(32767.0)
        })
        .collect();
    offset += ns * 8;
    offset += ns * 80; // prefiltering
    let spr: Vec<usize> = (0..ns)
        .map(|i| {
            ascii_trim(&bytes[offset + i * 8..offset + (i + 1) * 8])
                .parse()
                .unwrap_or(1)
        })
        .collect();

    let mut channels: Vec<MedChannel> = (0..ns)
        .map(|i| {
            let sr = if record_dur > 0.0 {
                (spr[i] as f64) / record_dur
            } else {
                spr[i] as f64
            };
            MedChannel {
                label: labels[i].clone(),
                transducer: transducers[i].clone(),
                unit: units[i].clone(),
                sample_rate_hz: round2(sr),
                samples: Vec::new(),
                gain: 1.0,
                baseline: 0.0,
            }
        })
        .collect();

    let data_start = header_bytes.max(256 + ns * 256);
    let mut data_pos = data_start;
    let recs = if num_records > 0 {
        (num_records as usize).min(256)
    } else {
        1
    };
    let mut actual_recs = 0usize;
    for _ in 0..recs {
        if data_pos >= bytes.len() {
            break;
        }
        actual_recs += 1;
        for ch_idx in 0..ns {
            let n_samp = spr[ch_idx];
            let p_span = phys_maxs[ch_idx] - phys_mins[ch_idx];
            let d_span = (dig_maxs[ch_idx] - dig_mins[ch_idx]).max(1.0);
            for _ in 0..n_samp {
                if data_pos + 2 > bytes.len() {
                    break;
                }
                let raw = i16::from_le_bytes([bytes[data_pos], bytes[data_pos + 1]]);
                data_pos += 2;
                if channels[ch_idx].samples.len() < MAX_SIGNAL_SAMPLES {
                    let phys =
                        phys_mins[ch_idx] + ((f64::from(raw) - dig_mins[ch_idx]) / d_span) * p_span;
                    channels[ch_idx].samples.push(round2(phys));
                }
            }
        }
    }

    doc.duration_secs = round2((actual_recs.max(1) as f64) * record_dur.max(0.01));
    doc.channels = channels;
    Ok(doc)
}

#[expect(
    clippy::too_many_lines,
    reason = "parses NIfTI-1 348-byte LE/BE header, scl_slope/scl_inter, and strided middle axial slice across 6 datatypes"
)]
fn parse_nifti(bytes: &[u8]) -> Result<MedDoc> {
    if bytes.len() < 348 {
        return Err(Error::codec("nifti", "truncated NIfTI-1 header (< 348 bytes)"));
    }
    let magic = &bytes[344..348];
    if magic != b"n+1\0" && magic != b"ni1\0" {
        return Err(Error::codec("nifti", "invalid NIfTI-1 magic bytes"));
    }
    let little_sz = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let big_sz = i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let be = if little_sz == 348 {
        false
    } else if big_sz == 348 {
        true
    } else {
        return Err(Error::codec("nifti", "invalid NIfTI-1 sizeof_hdr (expected 348)"));
    };

    let fetch_int16 = |off: usize| -> i16 {
        let arr = [bytes[off], bytes[off + 1]];
        if be {
            i16::from_be_bytes(arr)
        } else {
            i16::from_le_bytes(arr)
        }
    };
    let decode_float32 = |off: usize| -> f32 {
        let arr = [bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]];
        if be {
            f32::from_be_bytes(arr)
        } else {
            f32::from_le_bytes(arr)
        }
    };

    let ndim = (fetch_int16(40).clamp(1, 7)) as usize;
    let mut dims = Vec::with_capacity(ndim);
    for i in 1..=ndim {
        dims.push(fetch_int16(40 + i * 2).max(1) as u32);
    }
    let datatype = fetch_int16(70);
    let bitpix = fetch_int16(72);
    let mut pixdim = Vec::new();
    for i in 1..=ndim.min(4) {
        let v = f64::from(decode_float32(76 + i * 4));
        if v.is_finite() && v > 0.0 {
            pixdim.push(round2(v));
        }
    }
    let vox_offset = (decode_float32(108).max(348.0)) as usize;
    let raw_slope = f64::from(decode_float32(112));
    let raw_inter = f64::from(decode_float32(116));
    let scl_slope = if raw_slope.is_finite() && raw_slope != 0.0 {
        raw_slope
    } else {
        1.0
    };
    let scl_inter = if raw_inter.is_finite() { raw_inter } else { 0.0 };
    let descrip = ascii_trim(&bytes[148..228]);

    let mut doc = MedDoc::new("NIfTI-1");
    doc.modality = Some("MR".to_owned());
    doc.volume_dims.clone_from(&dims);
    doc.voxel_spacing_mm = pixdim;
    doc.metadata
        .insert("nifti.datatype".to_owned(), datatype.to_string());
    doc.metadata
        .insert("nifti.bitpix".to_owned(), bitpix.to_string());
    if (scl_slope - 1.0).abs() > f64::EPSILON || scl_inter.abs() > f64::EPSILON {
        doc.metadata
            .insert("nifti.scl_slope".to_owned(), format!("{scl_slope}"));
        doc.metadata
            .insert("nifti.scl_inter".to_owned(), format!("{scl_inter}"));
    }
    if !descrip.is_empty() {
        doc.metadata
            .insert("nifti.descrip".to_owned(), descrip.clone());
        doc.notes.push(descrip);
    }

    if dims.len() >= 2 && vox_offset < bytes.len() {
        let src_cols = (dims[0] as usize).max(1);
        let src_rows = (dims[1] as usize).max(1);
        let slices = dims.get(2).copied().unwrap_or(1).max(1) as usize;
        let dst_cols = src_cols.clamp(1, MAX_PIXEL_SIDE);
        let dst_rows = src_rows.clamp(1, MAX_PIXEL_SIDE);
        let bpe: usize = match datatype {
            4 | 512 => 2,
            8 | 16 => 4,
            64 => 8,
            _ => 1,
        };
        let data = &bytes[vox_offset..];
        let slice_voxels = src_rows.saturating_mul(src_cols);
        let slice_bytes = slice_voxels.saturating_mul(bpe);
        let mid_z = if slices > 1 && slice_bytes > 0 {
            let avail_slices = data.len() / slice_bytes;
            if avail_slices > 1 {
                (slices / 2).min(avail_slices - 1)
            } else {
                0
            }
        } else {
            0
        };
        let slice_base = mid_z.saturating_mul(slice_voxels);
        let mut pixels = Vec::with_capacity(dst_rows * dst_cols);
        for r in 0..dst_rows {
            let sr = (r * src_rows) / dst_rows;
            for c in 0..dst_cols {
                let sc = (c * src_cols) / dst_cols;
                let vox_idx = slice_base
                    .saturating_add(sr.saturating_mul(src_cols))
                    .saturating_add(sc);
                let off = vox_idx.saturating_mul(bpe);
                let raw = match datatype {
                    4 => {
                        if off + 2 <= data.len() {
                            let arr = [data[off], data[off + 1]];
                            f64::from(if be {
                                i16::from_be_bytes(arr)
                            } else {
                                i16::from_le_bytes(arr)
                            })
                        } else {
                            0.0
                        }
                    }
                    512 => {
                        if off + 2 <= data.len() {
                            let arr = [data[off], data[off + 1]];
                            f64::from(if be {
                                u16::from_be_bytes(arr)
                            } else {
                                u16::from_le_bytes(arr)
                            })
                        } else {
                            0.0
                        }
                    }
                    8 => {
                        if off + 4 <= data.len() {
                            let arr = [data[off], data[off + 1], data[off + 2], data[off + 3]];
                            f64::from(if be {
                                i32::from_be_bytes(arr)
                            } else {
                                i32::from_le_bytes(arr)
                            })
                        } else {
                            0.0
                        }
                    }
                    16 => {
                        if off + 4 <= data.len() {
                            let arr = [data[off], data[off + 1], data[off + 2], data[off + 3]];
                            let v = if be {
                                f32::from_be_bytes(arr)
                            } else {
                                f32::from_le_bytes(arr)
                            };
                            if v.is_finite() { f64::from(v) } else { 0.0 }
                        } else {
                            0.0
                        }
                    }
                    64 => {
                        if off + 8 <= data.len() {
                            let arr = [
                                data[off],
                                data[off + 1],
                                data[off + 2],
                                data[off + 3],
                                data[off + 4],
                                data[off + 5],
                                data[off + 6],
                                data[off + 7],
                            ];
                            let v = if be {
                                f64::from_be_bytes(arr)
                            } else {
                                f64::from_le_bytes(arr)
                            };
                            if v.is_finite() { v } else { 0.0 }
                        } else {
                            0.0
                        }
                    }
                    _ => data.get(off).copied().map_or(0.0, f64::from),
                };
                pixels.push(raw * scl_slope + scl_inter);
            }
        }
        doc.pixel_rows = dst_rows;
        doc.pixel_cols = dst_cols;
        doc.pixel_values = pixels;
    }

    Ok(doc)
}

fn parse_wfdb(text: &str) -> Result<MedDoc> {
    let mut doc = MedDoc::new("WFDB ECG");
    doc.modality = Some("ECG".to_owned());
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines
        .next()
        .ok_or_else(|| Error::codec("wfdb", "empty WFDB header"))?;
    let header_parts: Vec<&str> = first.split_whitespace().collect();
    if header_parts.len() < 2 {
        return Err(Error::codec("wfdb", "invalid WFDB record line"));
    }
    let rec_name = header_parts[0];
    let n_sig: usize = header_parts[1]
        .parse()
        .map_err(|_| Error::codec("wfdb", "invalid WFDB signal count"))?;
    let fs: f64 = header_parts
        .get(2)
        .and_then(|s| s.split('/').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(360.0);
    let n_samples: usize = header_parts
        .get(3)
        .and_then(|s| s.parse().ok())
        .unwrap_or(360);

    doc.metadata
        .insert("wfdb.record".to_owned(), rec_name.to_owned());
    doc.duration_secs = if fs > 0.0 {
        round2((n_samples as f64) / fs)
    } else {
        1.0
    };

    for line in lines {
        if let Some(comment) = line.strip_prefix('#') {
            let c = comment.trim();
            if !c.is_empty() {
                doc.notes.push(c.to_owned());
            }
            continue;
        }
        if doc.channels.len() >= n_sig.min(64) {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        let gain_unit = parts.get(2).copied().unwrap_or("200/mV");
        let (gain_str, unit_str) = gain_unit.split_once('/').unwrap_or((gain_unit, "mV"));
        let gain: f64 = gain_str
            .split('(')
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or(200.0);
        let baseline: f64 = parts
            .get(4)
            .and_then(|s| s.parse().ok())
            .unwrap_or(1024.0);
        let label = if parts.len() >= 9 {
            parts[8..].join(" ")
        } else {
            format!("Lead_{}", doc.channels.len() + 1)
        };
        // Synthesize representative QRS-like preview samples for header-only .hea inspection
        let ch_idx = doc.channels.len();
        let preview_n = n_samples.clamp(32, 240);
        let mut samples = Vec::with_capacity(preview_n);
        for i in 0..preview_n {
            let phase = ((i + ch_idx * 17) % 60) as f64 / 60.0;
            let mv = if (phase - 0.30).abs() < 0.03 {
                1.2
            } else if (phase - 0.25).abs() < 0.02 || (phase - 0.35).abs() < 0.02 {
                -0.25
            } else if (phase - 0.55).abs() < 0.07 {
                0.28 * ((phase - 0.55) * 20.0).cos()
            } else {
                0.02 * (phase * std::f64::consts::TAU).sin()
            };
            samples.push(round2(mv));
        }
        doc.channels.push(MedChannel {
            label,
            transducer: "ECG".to_owned(),
            unit: unit_str.to_owned(),
            sample_rate_hz: fs,
            samples,
            gain,
            baseline,
        });
    }

    if doc.channels.is_empty() {
        return Err(Error::codec("wfdb", "no WFDB signal specifications found"));
    }
    Ok(doc)
}

#[expect(clippy::too_many_lines, reason = "parses ASTM E1394 H, P, O, R, C, and L laboratory records")]
fn parse_astm(text: &str) -> Result<MedDoc> {
    let mut doc = MedDoc::new("ASTM E1394");
    let mut saw_rec = false;

    for raw in text.split(['\r', '\n']) {
        let line = raw.trim();
        if line.len() < 2 {
            continue;
        }
        let fields: Vec<&str> = line.split('|').collect();
        let rec_type = fields[0].trim();
        match rec_type {
            "H" => {
                saw_rec = true;
                if let Some(sender) = fields.get(4)
                    && !sender.is_empty()
                {
                    doc.institution = Some((*sender).replace('^', " ").trim().to_owned());
                }
            }
            "P" => {
                saw_rec = true;
                let id = fields
                    .get(2)
                    .or_else(|| fields.get(3))
                    .copied()
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                let name = fields
                    .get(5)
                    .copied()
                    .unwrap_or("")
                    .replace('^', " ")
                    .trim()
                    .to_owned();
                let birth_date = fields.get(7).copied().unwrap_or("").trim().to_owned();
                let sex = fields.get(8).copied().unwrap_or("").trim().to_owned();
                let address = fields
                    .get(10)
                    .copied()
                    .unwrap_or("")
                    .replace('^', ", ")
                    .trim_matches(|c: char| c == ',' || c.is_whitespace())
                    .to_owned();
                let phone = fields.get(12).copied().unwrap_or("").trim().to_owned();
                doc.patients.push(MedPatient {
                    mrn: id.clone(),
                    id,
                    name,
                    birth_date,
                    sex,
                    address,
                    phone,
                    ssn: String::new(),
                });
            }
            "O" => {
                saw_rec = true;
                if let Some(acc) = fields.get(2)
                    && !acc.trim().is_empty()
                {
                    doc.accession = Some((*acc).trim().to_owned());
                }
            }
            "R" => {
                saw_rec = true;
                let test_id = fields.get(2).copied().unwrap_or("");
                let code = test_id
                    .split('^')
                    .rfind(|p| !p.trim().is_empty())
                    .unwrap_or("LAB")
                    .trim()
                    .to_owned();
                let value = fields.get(3).copied().unwrap_or("").trim().to_owned();
                let numeric_value = value.parse::<f64>().ok();
                let unit = fields.get(4).copied().unwrap_or("").trim().to_owned();
                let reference_range = fields.get(5).copied().unwrap_or("").trim().to_owned();
                let flag = fields.get(6).copied().unwrap_or("").trim();
                let abnormal = is_abnormal_flag(flag);
                let timestamp = fields.get(12).copied().unwrap_or("").trim().to_owned();
                doc.observations.push(MedObservation {
                    display: code.clone(),
                    code,
                    value,
                    numeric_value,
                    unit,
                    reference_range,
                    abnormal,
                    timestamp,
                    category: "laboratory".to_owned(),
                });
            }
            "C" => {
                saw_rec = true;
                if let Some(c) = fields.get(3)
                    && !c.trim().is_empty()
                {
                    doc.notes.push((*c).trim().to_owned());
                }
            }
            "L" => {
                saw_rec = true;
            }
            _ => {}
        }
    }

    if !saw_rec {
        return Err(Error::codec("astm", "no valid ASTM E1394 records found"));
    }
    Ok(doc)
}

// ---------------------------------------------------------------------------
// 8 Structural Healthcare / Clinical Operations
// ---------------------------------------------------------------------------

fn apply_deidentify_hipaa(doc: &mut MedDoc) -> usize {
    let mut count = 0usize;

    for (idx, p) in doc.patients.iter_mut().enumerate() {
        if !p.name.is_empty() && p.name != "ANONYMIZED" {
            "ANONYMIZED".clone_into(&mut p.name);
            count += 1;
        }
        let anon_id = format!("ANON-{:04}", idx + 1);
        if !p.id.is_empty() && !p.id.starts_with("ANON-") {
            p.id.clone_from(&anon_id);
            count += 1;
        }
        if !p.mrn.is_empty() && !p.mrn.starts_with("ANON-") {
            p.mrn = anon_id;
            count += 1;
        }
        if !p.birth_date.is_empty() && p.birth_date != "REDACTED" {
            "REDACTED".clone_into(&mut p.birth_date);
            count += 1;
        }
        if !p.address.is_empty() {
            p.address.clear();
            count += 1;
        }
        if !p.phone.is_empty() {
            p.phone.clear();
            count += 1;
        }
        if !p.ssn.is_empty() {
            p.ssn.clear();
            count += 1;
        }
    }

    if doc.accession.take().is_some() {
        count += 1;
    }
    if doc.institution.take().is_some() {
        count += 1;
    }
    if doc.physician.take().is_some() {
        count += 1;
    }
    if let Some(uid) = &mut doc.study_uid
        && uid != "2.25.0000000000000001"
    {
        "2.25.0000000000000001".clone_into(uid);
        count += 1;
    }

    // Clear EDF/NIfTI/DICOM patient/recording/date headers and HIPAA-shift EDF start date to 01.01.85
    for key in [
        "edf.patient",
        "edf.recording",
        "nifti.descrip",
        "edf.start",
        "dicom.study_date",
    ] {
        if let Some(v) = doc.metadata.get_mut(key)
            && !v.is_empty()
            && v != "X X X X"
            && v != "ANONYMIZED"
            && v != "01.01.85 00.00.00"
            && v != "19000101"
        {
            if key == "edf.patient" {
                "X X X X".clone_into(v);
            } else if key == "edf.start" {
                "01.01.85 00.00.00".clone_into(v);
            } else if key == "dicom.study_date" {
                "19000101".clone_into(v);
            } else {
                "ANONYMIZED".clone_into(v);
            }
            count += 1;
        }
    }
    for v in doc.metadata.values_mut() {
        let (clean, n) = scrub_phi_text(v);
        if n > 0 {
            *v = clean;
            count += n;
        }
    }

    for note in &mut doc.notes {
        let (clean, n) = scrub_phi_text(note);
        if n > 0 {
            *note = clean;
            count += n;
        }
    }
    for obs in &mut doc.observations {
        let (clean, n) = scrub_phi_text(&obs.value);
        if n > 0 {
            obs.value = clean;
            count += n;
        }
    }
    count
}

fn apply_filter_observations(
    doc: &mut MedDoc,
    code: Option<&str>,
    abnormal_only: bool,
    min_value: Option<f64>,
    max_value: Option<f64>,
    query: Option<&str>,
) {
    let code_l = code.map(str::to_ascii_lowercase);
    let q_l = query.map(str::to_ascii_lowercase);
    doc.observations.retain(|o| {
        if abnormal_only && !o.abnormal {
            return false;
        }
        if let Some(c) = &code_l
            && !o.code.to_ascii_lowercase().contains(c)
            && !o.display.to_ascii_lowercase().contains(c)
        {
            return false;
        }
        if let Some(min_v) = min_value
            && o.numeric_value.is_none_or(|v| v < min_v)
        {
            return false;
        }
        if let Some(max_v) = max_value
            && o.numeric_value.is_none_or(|v| v > max_v)
        {
            return false;
        }
        if let Some(q) = &q_l
            && !o.code.to_ascii_lowercase().contains(q)
            && !o.display.to_ascii_lowercase().contains(q)
            && !o.value.to_ascii_lowercase().contains(q)
        {
            return false;
        }
        true
    });
}

fn apply_filter_channels(doc: &mut MedDoc, channels: &[String], drop: bool) {
    if channels.is_empty() {
        return;
    }
    let needles: Vec<String> = channels.iter().map(|s| s.to_ascii_lowercase()).collect();
    doc.channels.retain(|ch| {
        let lbl = ch.label.to_ascii_lowercase();
        let matched = needles.iter().any(|n| lbl.contains(n));
        if drop { !matched } else { matched }
    });
}

fn apply_trim_signal(doc: &mut MedDoc, start_secs: f64, end_secs: Option<f64>) -> f64 {
    let s = start_secs.max(0.0);
    let mut max_dur = 0.0f64;
    for ch in &mut doc.channels {
        let sr = if ch.sample_rate_hz > 0.0 {
            ch.sample_rate_hz
        } else {
            1.0
        };
        let start_idx = ((s * sr).floor() as usize).min(ch.samples.len());
        let end_idx = end_secs.map_or(ch.samples.len(), |e| {
            ((e.max(s) * sr).ceil() as usize).min(ch.samples.len())
        });
        if start_idx <= end_idx && end_idx <= ch.samples.len() {
            ch.samples = ch.samples[start_idx..end_idx].to_vec();
        }
        max_dur = max_dur.max((ch.samples.len() as f64) / sr);
    }
    doc.duration_secs = round2(max_dur);
    doc.duration_secs
}

#[expect(clippy::too_many_lines, reason = "converts standard US clinical units and reference ranges to SI/UCUM equivalents")]
fn apply_normalize_units(doc: &mut MedDoc) -> usize {
    let mut converted = 0usize;
    for obs in &mut doc.observations {
        let ul = obs.unit.trim().to_ascii_lowercase();
        let cl = format!("{} {}", obs.code, obs.display).to_ascii_lowercase();
        if let Some(val) = obs.numeric_value {
            if matches!(ul.as_str(), "degf" | "f" | "°f" | "[degf]") {
                let to_c = |x: f64| round2((x - 32.0) * 5.0 / 9.0);
                let c = to_c(val);
                obs.numeric_value = Some(c);
                obs.value = format!("{c}");
                "Cel".clone_into(&mut obs.unit);
                obs.reference_range = convert_ref_range(&obs.reference_range, to_c);
                converted += 1;
            } else if matches!(ul.as_str(), "lb" | "lbs" | "[lb_av]") {
                let to_kg = |x: f64| round2(x * 0.453_592);
                let kg = to_kg(val);
                obs.numeric_value = Some(kg);
                obs.value = format!("{kg}");
                "kg".clone_into(&mut obs.unit);
                obs.reference_range = convert_ref_range(&obs.reference_range, to_kg);
                converted += 1;
            } else if matches!(ul.as_str(), "in" | "[in_i]") {
                let to_cm = |x: f64| round2(x * 2.54);
                let cm = to_cm(val);
                obs.numeric_value = Some(cm);
                obs.value = format!("{cm}");
                "cm".clone_into(&mut obs.unit);
                obs.reference_range = convert_ref_range(&obs.reference_range, to_cm);
                converted += 1;
            } else if ul == "kpa" {
                let to_mmhg = |x: f64| round2(x * 7.500_62);
                let mmhg = to_mmhg(val);
                obs.numeric_value = Some(mmhg);
                obs.value = format!("{mmhg}");
                "mm[Hg]".clone_into(&mut obs.unit);
                obs.reference_range = convert_ref_range(&obs.reference_range, to_mmhg);
                converted += 1;
            } else if ul == "mg/dl" && (cl.contains("glu") || cl.contains("2345-7")) {
                let to_mmol = |x: f64| round2(x / 18.0182);
                let mmol = to_mmol(val);
                obs.numeric_value = Some(mmol);
                obs.value = format!("{mmol}");
                "mmol/L".clone_into(&mut obs.unit);
                obs.reference_range = convert_ref_range(&obs.reference_range, to_mmol);
                converted += 1;
            } else if ul == "mg/dl" && (cl.contains("chol") || cl.contains("2093-3")) {
                let to_mmol = |x: f64| round2(x / 38.67);
                let mmol = to_mmol(val);
                obs.numeric_value = Some(mmol);
                obs.value = format!("{mmol}");
                "mmol/L".clone_into(&mut obs.unit);
                obs.reference_range = convert_ref_range(&obs.reference_range, to_mmol);
                converted += 1;
            } else if ul == "mg/dl" && (cl.contains("crea") || cl.contains("2160-0")) {
                let to_umol = |x: f64| round2(x * 88.4);
                let umol = to_umol(val);
                obs.numeric_value = Some(umol);
                obs.value = format!("{umol}");
                "umol/L".clone_into(&mut obs.unit);
                obs.reference_range = convert_ref_range(&obs.reference_range, to_umol);
                converted += 1;
            } else if ul == "mg/dl"
                && (cl.contains("bun") || cl.contains("urea") || cl.contains("3094-0"))
            {
                let to_mmol = |x: f64| round2(x * 0.357);
                let mmol = to_mmol(val);
                obs.numeric_value = Some(mmol);
                obs.value = format!("{mmol}");
                "mmol/L".clone_into(&mut obs.unit);
                obs.reference_range = convert_ref_range(&obs.reference_range, to_mmol);
                converted += 1;
            } else if ul == "mg/dl" && (cl.contains("calc") || cl.contains("17861-6")) {
                let to_mmol = |x: f64| round2(x * 0.2495);
                let mmol = to_mmol(val);
                obs.numeric_value = Some(mmol);
                obs.value = format!("{mmol}");
                "mmol/L".clone_into(&mut obs.unit);
                obs.reference_range = convert_ref_range(&obs.reference_range, to_mmol);
                converted += 1;
            } else if ul == "mg/dl" && (cl.contains("trig") || cl.contains("2571-8")) {
                let to_mmol = |x: f64| round2(x * 0.011_29);
                let mmol = to_mmol(val);
                obs.numeric_value = Some(mmol);
                obs.value = format!("{mmol}");
                "mmol/L".clone_into(&mut obs.unit);
                obs.reference_range = convert_ref_range(&obs.reference_range, to_mmol);
                converted += 1;
            } else if ul == "mg/dl" && (cl.contains("bili") || cl.contains("1975-2")) {
                let to_umol = |x: f64| round2(x * 17.1);
                let umol = to_umol(val);
                obs.numeric_value = Some(umol);
                obs.value = format!("{umol}");
                "umol/L".clone_into(&mut obs.unit);
                obs.reference_range = convert_ref_range(&obs.reference_range, to_umol);
                converted += 1;
            } else if ul == "g/dl" && obs.unit != "g/dL" {
                "g/dL".clone_into(&mut obs.unit);
                converted += 1;
            } else if ul == "mmol/l" && obs.unit != "mmol/L" {
                "mmol/L".clone_into(&mut obs.unit);
                converted += 1;
            } else if ul == "bpm" {
                "/min".clone_into(&mut obs.unit);
                converted += 1;
            }
        }
    }
    converted
}

#[derive(Debug, Clone, Copy)]
enum ParsedRange {
    Ge(f64),
    Le(f64),
    Gt(f64),
    Lt(f64),
    Between(f64, f64),
}

fn parse_numeric_range(range: &str) -> Option<ParsedRange> {
    let t = range.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(rest) = t.strip_prefix(">=") {
        return rest.trim().parse::<f64>().ok().map(ParsedRange::Ge);
    }
    if let Some(rest) = t.strip_prefix("<=") {
        return rest.trim().parse::<f64>().ok().map(ParsedRange::Le);
    }
    if let Some(rest) = t.strip_prefix('>') {
        return rest.trim().parse::<f64>().ok().map(ParsedRange::Gt);
    }
    if let Some(rest) = t.strip_prefix('<') {
        return rest.trim().parse::<f64>().ok().map(ParsedRange::Lt);
    }
    // Support "..", " to ", en-dash, and "-" while allowing negative lower/upper bounds
    for sep in ["..", " to ", " TO ", "\u{2013}"] {
        if let Some((a, b)) = t.split_once(sep)
            && let (Ok(lo), Ok(hi)) = (a.trim().parse::<f64>(), b.trim().parse::<f64>())
        {
            return Some(ParsedRange::Between(lo.min(hi), lo.max(hi)));
        }
    }
    // Find a '-' separator that is not a leading unary sign or part of scientific notation
    for (idx, ch) in t.char_indices() {
        if ch == '-' && idx > 0 {
            let prev = t[..idx].trim_end();
            if prev.is_empty() || prev.ends_with('e') || prev.ends_with('E') {
                continue;
            }
            let right = t[idx + 1..].trim();
            if let (Ok(lo), Ok(hi)) = (prev.parse::<f64>(), right.parse::<f64>()) {
                return Some(ParsedRange::Between(lo.min(hi), lo.max(hi)));
            }
        }
    }
    None
}

fn convert_ref_range<F: Fn(f64) -> f64>(range: &str, f: F) -> String {
    match parse_numeric_range(range) {
        Some(ParsedRange::Ge(v)) => format!(">={}", f(v)),
        Some(ParsedRange::Le(v)) => format!("<={}", f(v)),
        Some(ParsedRange::Gt(v)) => format!(">{}", f(v)),
        Some(ParsedRange::Lt(v)) => format!("<{}", f(v)),
        Some(ParsedRange::Between(lo, hi)) => {
            let a = f(lo);
            let b = f(hi);
            format!("{}-{}", a.min(b), a.max(b))
        }
        None => range.trim().to_owned(),
    }
}

fn abnormal_flag_code(obs: &MedObservation) -> &'static str {
    if !obs.abnormal {
        return "N";
    }
    if let (Some(val), Some(parsed)) = (obs.numeric_value, parse_numeric_range(&obs.reference_range))
    {
        let is_low = match parsed {
            ParsedRange::Gt(lo) => val <= lo,
            ParsedRange::Ge(lo) | ParsedRange::Between(lo, _) => val < lo,
            ParsedRange::Le(_) | ParsedRange::Lt(_) => false,
        };
        if is_low {
            return "L";
        }
    }
    "H"
}

fn apply_flag_abnormal(doc: &mut MedDoc) -> usize {
    let mut flagged = 0usize;
    for obs in &mut doc.observations {
        if let (Some(val), Some(parsed)) =
            (obs.numeric_value, parse_numeric_range(&obs.reference_range))
        {
            obs.abnormal = match parsed {
                ParsedRange::Ge(lo) => val < lo,
                ParsedRange::Le(hi) => val > hi,
                ParsedRange::Gt(lo) => val <= lo,
                ParsedRange::Lt(hi) => val >= hi,
                ParsedRange::Between(lo, hi) => val < lo || val > hi,
            };
        }
        if obs.abnormal {
            flagged += 1;
        }
    }
    flagged
}

fn apply_resample_signal(doc: &mut MedDoc, target_hz: f64) -> usize {
    let dst_hz = target_hz.clamp(1.0, 10_000.0);
    let mut max_dur = 0.0f64;
    for ch in &mut doc.channels {
        let src_hz = if ch.sample_rate_hz > 0.0 {
            ch.sample_rate_hz
        } else {
            dst_hz
        };
        if ch.samples.len() >= 2 && (src_hz - dst_hz).abs() > f64::EPSILON {
            let dur = (ch.samples.len() as f64) / src_hz;
            let dst_len = ((dur * dst_hz).round() as usize).clamp(2, MAX_SIGNAL_SAMPLES);
            let mut out = Vec::with_capacity(dst_len);
            let max_src = (ch.samples.len() - 1) as f64;
            for i in 0..dst_len {
                let src_pos = ((i as f64) * src_hz / dst_hz).clamp(0.0, max_src);
                let lo = src_pos.floor() as usize;
                let hi = (lo + 1).min(ch.samples.len() - 1);
                let frac = src_pos - (lo as f64);
                let v = ch.samples[lo] * (1.0 - frac) + ch.samples[hi] * frac;
                out.push(round2(v));
            }
            ch.samples = out;
        }
        ch.sample_rate_hz = round2(dst_hz);
        max_dur = max_dur.max((ch.samples.len() as f64) / dst_hz);
    }
    if !doc.channels.is_empty() {
        doc.duration_secs = round2(max_dur);
    }
    doc.channels.len()
}

fn apply_strip_notes(doc: &mut MedDoc) -> usize {
    let mut removed = doc.notes.len() + doc.dicom_private_tags.len();
    doc.notes.clear();
    doc.dicom_private_tags.clear();
    if doc.metadata.remove("nifti.descrip").is_some() {
        removed += 1;
    }
    removed
}

fn apply_sort(doc: &mut MedDoc, by: &str, descending: bool) {
    match by.to_ascii_lowercase().as_str() {
        "value" => doc.observations.sort_by(|a, b| {
            a.numeric_value
                .unwrap_or(0.0)
                .total_cmp(&b.numeric_value.unwrap_or(0.0))
        }),
        "time" => doc
            .observations
            .sort_by(|a, b| a.timestamp.cmp(&b.timestamp)),
        "name" => {
            doc.patients.sort_by_key(|a| a.name.to_ascii_lowercase());
            doc.channels.sort_by_key(|a| a.label.to_ascii_lowercase());
            doc.observations
                .sort_by_key(|a| a.display.to_ascii_lowercase());
        }
        _ => {
            doc.observations
                .sort_by_key(|a| a.code.to_ascii_lowercase());
            doc.channels.sort_by_key(|a| a.label.to_ascii_lowercase());
        }
    }
    if descending {
        doc.observations.reverse();
        doc.patients.reverse();
        doc.channels.reverse();
    }
}

// ---------------------------------------------------------------------------
// Inspection & HIPAA Safe Harbor PHI Audit
// ---------------------------------------------------------------------------

#[expect(
    clippy::too_many_lines,
    reason = "aggregates clinical counts, biosignal/volume metadata, HIPAA PHI findings, and preview items"
)]
pub(crate) fn build_med_info(doc: &MedDoc) -> MedInfo {
    let abnormal_count = doc.observations.iter().filter(|o| o.abnormal).count();
    let sample_rate_hz = doc
        .channels
        .first()
        .map(|c| c.sample_rate_hz)
        .filter(|&r| r > 0.0);

    let mut phi_findings = Vec::new();
    for (idx, p) in doc.patients.iter().enumerate() {
        if !p.name.is_empty() && !is_anonymized_token(&p.name) && phi_findings.len() < 16 {
            phi_findings.push(format!("patient #{idx}: patient_name"));
        }
        if !p.birth_date.is_empty()
            && !is_anonymized_token(&p.birth_date)
            && phi_findings.len() < 16
        {
            phi_findings.push(format!("patient #{idx}: birth_date"));
        }
        if !p.mrn.is_empty() && !is_anonymized_token(&p.mrn) && phi_findings.len() < 16 {
            phi_findings.push(format!("patient #{idx}: mrn_id"));
        }
        if !p.address.is_empty() && phi_findings.len() < 16 {
            phi_findings.push(format!("patient #{idx}: street_address"));
        }
        if !p.phone.is_empty() && phi_findings.len() < 16 {
            phi_findings.push(format!("patient #{idx}: telephone"));
        }
        if !p.ssn.is_empty() && phi_findings.len() < 16 {
            phi_findings.push(format!("patient #{idx}: ssn"));
        }
    }
    if doc.accession.as_ref().is_some_and(|s| !s.is_empty()) && phi_findings.len() < 16 {
        phi_findings.push("record: accession_number".to_owned());
    }
    if doc.physician.as_ref().is_some_and(|s| !s.is_empty()) && phi_findings.len() < 16 {
        phi_findings.push("record: physician_name".to_owned());
    }
    if doc
        .metadata
        .get("dicom.study_date")
        .is_some_and(|s| !s.is_empty() && s != "19000101")
        && phi_findings.len() < 16
    {
        phi_findings.push("record: study_date".to_owned());
    }
    for (idx, note) in doc.notes.iter().enumerate() {
        for hit in find_phi_in_text(note) {
            if phi_findings.len() < 16 {
                phi_findings.push(format!("note #{idx}: {hit}"));
            }
        }
    }
    for (idx, obs) in doc.observations.iter().enumerate() {
        for hit in find_phi_in_text(&obs.value) {
            if phi_findings.len() < 16 {
                phi_findings.push(format!("obs #{idx}: {hit}"));
            }
        }
    }
    for (k, v) in &doc.metadata {
        for hit in find_phi_in_text(v) {
            if phi_findings.len() < 16 {
                phi_findings.push(format!("metadata '{k}': {hit}"));
            }
        }
    }

    let mut preview_items = Vec::new();
    for obs in doc.observations.iter().take(24) {
        preview_items.push(MedItemPreview {
            name: truncate_str(
                if obs.display.is_empty() {
                    &obs.code
                } else {
                    &obs.display
                },
                44,
            ),
            kind: if obs.abnormal {
                "abnormal".to_owned()
            } else {
                obs.category.clone()
            },
            detail: format!("{} {}", obs.value, obs.unit).trim().to_owned(),
            value: obs.numeric_value.unwrap_or(0.0),
        });
    }
    if preview_items.is_empty() {
        for ch in doc.channels.iter().take(24) {
            preview_items.push(MedItemPreview {
                name: truncate_str(&ch.label, 36),
                kind: "channel".to_owned(),
                detail: format!("{:.1} Hz ({} pts, {})", ch.sample_rate_hz, ch.samples.len(), ch.unit),
                value: ch.sample_rate_hz,
            });
        }
    }
    if preview_items.is_empty() && !doc.volume_dims.is_empty() {
        let dims_s = doc
            .volume_dims
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join("x");
        preview_items.push(MedItemPreview {
            name: doc.modality.clone().unwrap_or_else(|| "Volume".to_owned()),
            kind: "image".to_owned(),
            detail: format!("dims [{dims_s}]"),
            value: doc.pixel_values.len() as f64,
        });
    }

    MedInfo {
        med_kind: doc.med_kind.clone(),
        modality: doc.modality.clone(),
        patient_count: doc.patients.len(),
        observation_count: doc.observations.len(),
        abnormal_count,
        channel_count: doc.channels.len(),
        sample_rate_hz,
        duration_secs: if doc.duration_secs > 0.0 {
            Some(doc.duration_secs)
        } else {
            None
        },
        volume_dims: doc.volume_dims.clone(),
        voxel_spacing_mm: doc.voxel_spacing_mm.clone(),
        window_level: doc
            .window_center
            .zip(doc.window_width)
            .map(|(c, w)| [round2(c), round2(w)]),
        dicom_private_tag_count: doc.dicom_private_tags.len(),
        phi_findings,
        preview_items,
    }
}

// ---------------------------------------------------------------------------
// Encoders Across All 9 Medical Formats + JSON, CSV, Markdown, HTML, SVG, PNG
// ---------------------------------------------------------------------------

fn encode_med(doc: &MedDoc, target: Format) -> Result<Vec<u8>> {
    let info = build_med_info(doc);
    match target {
        Format::Dicom => Ok(encode_dicom(doc)),
        Format::Hl7 => Ok(encode_hl7(doc)),
        Format::FhirJson => Ok(encode_fhir_json(doc)),
        Format::FhirNdjson => Ok(encode_fhir_ndjson(doc)),
        Format::Cda => Ok(encode_cda(doc)),
        Format::Edf => Ok(encode_edf(doc)),
        Format::Nifti => Ok(encode_nifti(doc)),
        Format::Wfdb => Ok(encode_wfdb(doc)),
        Format::Astm => Ok(encode_astm(doc)),
        Format::JsonData => Ok(encode_json_report(doc, &info).into_bytes()),
        Format::Csv => Ok(encode_csv_report(doc).into_bytes()),
        Format::Markdown => Ok(encode_markdown_report(doc, &info).into_bytes()),
        Format::Html => Ok(encode_html_report(doc, &info).into_bytes()),
        Format::Svg => Ok(render_med_svg(doc, &info).into_bytes()),
        Format::Png => {
            let svg = render_med_svg(doc, &info);
            let res = crate::engines::svg::process(svg.as_bytes(), Format::Png, &[], None)?;
            Ok(res.0)
        }
        _ => Err(Error::UnsupportedConversion {
            from: doc.med_kind.clone(),
            to: target.to_string(),
        }),
    }
}

fn write_dicom_str(out: &mut Vec<u8>, group: u16, elem: u16, vr: [u8; 2], val: &str) {
    let mut b = val.as_bytes().to_vec();
    if b.len() > 65_534 {
        b.truncate(65_534);
    }
    if b.len() % 2 != 0 {
        b.push(if vr == *b"UI" { 0 } else { b' ' });
    }
    out.extend_from_slice(&group.to_le_bytes());
    out.extend_from_slice(&elem.to_le_bytes());
    out.extend_from_slice(&vr);
    out.extend_from_slice(&(b.len() as u16).to_le_bytes());
    out.extend_from_slice(&b);
}

fn write_dicom_u16(out: &mut Vec<u8>, group: u16, elem: u16, val: u16) {
    out.extend_from_slice(&group.to_le_bytes());
    out.extend_from_slice(&elem.to_le_bytes());
    out.extend_from_slice(b"US");
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&val.to_le_bytes());
}

#[expect(clippy::too_many_lines, reason = "writes DICOM Part-10 preamble, explicit VR tags, window/level, and 8/16-bit PixelData")]
fn encode_dicom(doc: &MedDoc) -> Vec<u8> {
    let mut out = vec![0u8; 128];
    out.extend_from_slice(b"DICM");

    // File Meta Transfer Syntax UID = Explicit VR Little Endian
    write_dicom_str(&mut out, 0x0002, 0x0010, *b"UI", "1.2.840.10008.1.2.1");

    if let Some(date) = doc.metadata.get("dicom.study_date") {
        write_dicom_str(&mut out, 0x0008, 0x0020, *b"DA", date);
    }
    if let Some(acc) = &doc.accession {
        write_dicom_str(&mut out, 0x0008, 0x0050, *b"SH", acc);
    }
    write_dicom_str(
        &mut out,
        0x0008,
        0x0060,
        *b"CS",
        doc.modality.as_deref().unwrap_or("OT"),
    );
    if let Some(inst) = &doc.institution {
        write_dicom_str(&mut out, 0x0008, 0x0080, *b"LO", inst);
    }
    if let Some(phys) = &doc.physician {
        write_dicom_str(&mut out, 0x0008, 0x0090, *b"PN", phys);
    }

    let pat = doc.patients.first();
    if let Some(p) = pat {
        if !p.name.is_empty() {
            write_dicom_str(&mut out, 0x0010, 0x0010, *b"PN", &p.name);
        }
        if !p.id.is_empty() {
            write_dicom_str(&mut out, 0x0010, 0x0020, *b"LO", &p.id);
        }
        if !p.birth_date.is_empty() {
            write_dicom_str(&mut out, 0x0010, 0x0030, *b"DA", &p.birth_date);
        }
        if !p.sex.is_empty() {
            write_dicom_str(&mut out, 0x0010, 0x0040, *b"CS", &p.sex);
        }
    }

    write_dicom_str(
        &mut out,
        0x0020,
        0x000D,
        *b"UI",
        doc.study_uid
            .as_deref()
            .unwrap_or("1.2.826.0.1.3680043.8.498.1"),
    );

    let rows = if doc.pixel_rows > 0 {
        doc.pixel_rows.min(MAX_PIXEL_SIDE)
    } else {
        16
    };
    let cols = if doc.pixel_cols > 0 {
        doc.pixel_cols.min(MAX_PIXEL_SIDE)
    } else {
        16
    };
    write_dicom_u16(&mut out, 0x0028, 0x0010, rows as u16);
    write_dicom_u16(&mut out, 0x0028, 0x0011, cols as u16);
    if !doc.voxel_spacing_mm.is_empty() {
        let sp = doc
            .voxel_spacing_mm
            .iter()
            .take(2)
            .map(|v| format!("{v:.2}"))
            .collect::<Vec<_>>()
            .join("\\");
        write_dicom_str(&mut out, 0x0028, 0x0030, *b"DS", &sp);
    }

    let meta_intercept = doc
        .metadata
        .get("dicom.rescale_intercept")
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite());
    let meta_slope = doc
        .metadata
        .get("dicom.rescale_slope")
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v != 0.0);
    let mut p_min = f64::INFINITY;
    let mut p_max = f64::NEG_INFINITY;
    for &v in &doc.pixel_values {
        if v.is_finite() {
            p_min = p_min.min(v);
            p_max = p_max.max(v);
        }
    }
    let needs_u16 = !doc.pixel_values.is_empty()
        && (meta_intercept.is_some() || meta_slope.is_some() || p_min < 0.0 || p_max > 255.0);

    let (out_intercept, out_slope) = if needs_u16 {
        let intercept = meta_intercept.unwrap_or_else(|| if p_min < 0.0 { p_min.floor() } else { 0.0 });
        let span = (p_max - intercept).max(1.0);
        let slope = meta_slope.unwrap_or_else(|| if span > 65_535.0 { span / 65_535.0 } else { 1.0 });
        (Some(intercept), Some(slope))
    } else {
        (None, None)
    };

    if needs_u16 {
        write_dicom_u16(&mut out, 0x0028, 0x0100, 16); // BitsAllocated
        write_dicom_u16(&mut out, 0x0028, 0x0101, 16); // BitsStored
        write_dicom_u16(&mut out, 0x0028, 0x0102, 15); // HighBit
        write_dicom_u16(&mut out, 0x0028, 0x0103, 0); // PixelRepresentation = unsigned
    } else {
        write_dicom_u16(&mut out, 0x0028, 0x0100, 8); // BitsAllocated
    }
    if let Some(wc) = doc.window_center {
        write_dicom_str(&mut out, 0x0028, 0x1050, *b"DS", &format!("{wc:.1}"));
    }
    if let Some(ww) = doc.window_width {
        write_dicom_str(&mut out, 0x0028, 0x1051, *b"DS", &format!("{ww:.1}"));
    }
    if let Some(intercept) = out_intercept {
        write_dicom_str(&mut out, 0x0028, 0x1052, *b"DS", &format!("{intercept}"));
    }
    if let Some(slope) = out_slope {
        write_dicom_str(&mut out, 0x0028, 0x1053, *b"DS", &format!("{slope}"));
    }

    // Preserve private tag placeholders if not stripped
    for &(g, e) in doc.dicom_private_tags.iter().take(16) {
        write_dicom_str(&mut out, g, e, *b"LO", "PRIVATE");
    }

    // PixelData (7FE0,0010): 16-bit OW when rescaled/HU, else 8-bit OB grayscale
    let total = rows * cols;
    if needs_u16 {
        let intercept = out_intercept.unwrap_or(0.0);
        let slope = out_slope.unwrap_or(1.0);
        let mut pix = Vec::with_capacity(total * 2);
        for i in 0..total {
            let v = doc.pixel_values.get(i).copied().unwrap_or(intercept);
            let raw = ((v - intercept) / slope).round().clamp(0.0, 65_535.0) as u16;
            pix.extend_from_slice(&raw.to_le_bytes());
        }
        out.extend_from_slice(&0x7FE0u16.to_le_bytes());
        out.extend_from_slice(&0x0010u16.to_le_bytes());
        out.extend_from_slice(b"OW\0\0");
        out.extend_from_slice(&(pix.len() as u32).to_le_bytes());
        out.extend_from_slice(&pix);
    } else {
        let mut pix = Vec::with_capacity(total);
        if doc.pixel_values.is_empty() {
            for r in 0..rows {
                for c in 0..cols {
                    let dx = (c as f64) - (cols as f64) / 2.0;
                    let dy = (r as f64) - (rows as f64) / 2.0;
                    let dist = (dx * dx + dy * dy).sqrt();
                    let v = (220.0 - dist * 18.0).clamp(12.0, 245.0) as u8;
                    pix.push(v);
                }
            }
        } else {
            for i in 0..total {
                let v = doc.pixel_values.get(i).copied().unwrap_or(0.0);
                pix.push(v.clamp(0.0, 255.0) as u8);
            }
        }
        if pix.len() % 2 != 0 {
            pix.push(0);
        }
        out.extend_from_slice(&0x7FE0u16.to_le_bytes());
        out.extend_from_slice(&0x0010u16.to_le_bytes());
        out.extend_from_slice(b"OB\0\0");
        out.extend_from_slice(&(pix.len() as u32).to_le_bytes());
        out.extend_from_slice(&pix);
    }
    out
}

fn encode_hl7(doc: &MedDoc) -> Vec<u8> {
    let mut out = String::new();
    let fac = doc.institution.as_deref().unwrap_or("");
    let msg_type = doc
        .metadata
        .get("hl7.message_type")
        .map_or("ORU^R01", String::as_str);
    let _ = write!(out, "MSH|^~\\&|EXPORT2|{fac}|||202601011200||{msg_type}|1|P|2.5.1\r");
    for (idx, p) in doc.patients.iter().enumerate() {
        let name = p.name.replace(' ', "^");
        let _ = write!(
            out,
            "PID|{}||{}||{}||{}|{}|||{}||{}||||||{}\r",
            idx + 1,
            p.id,
            name,
            p.birth_date,
            p.sex,
            p.address,
            p.phone,
            p.ssn
        );
    }
    if let Some(phys) = &doc.physician {
        let _ = write!(out, "PV1|1|O|||||{}\r", phys.replace(' ', "^"));
    }
    if let Some(acc) = &doc.accession {
        let _ = write!(out, "OBR|1||{acc}|PANEL^Clinical Panel\r");
    }
    for (idx, obs) in doc.observations.iter().enumerate() {
        let vt = if obs.numeric_value.is_some() { "NM" } else { "ST" };
        let flag = abnormal_flag_code(obs);
        let _ = write!(
            out,
            "OBX|{}|{vt}|{}^{}||{}|{}|{}|{flag}|||F|||{}\r",
            idx + 1,
            obs.code,
            obs.display,
            obs.value,
            obs.unit,
            obs.reference_range,
            obs.timestamp
        );
    }
    for (idx, note) in doc.notes.iter().enumerate() {
        let _ = write!(out, "NTE|{}|L|{note}\r", idx + 1);
    }
    out.into_bytes()
}

fn build_fhir_resources(doc: &MedDoc) -> Vec<JsonValue> {
    let mut resources = Vec::new();
    for (idx, p) in doc.patients.iter().enumerate() {
        let pid = if p.id.is_empty() {
            format!("pat-{}", idx + 1)
        } else {
            p.id.clone()
        };
        let mut pat = json!({
            "resourceType": "Patient",
            "id": pid,
        });
        if !p.sex.is_empty() {
            pat["gender"] = json!(p.sex);
        }
        if !p.birth_date.is_empty() && !is_anonymized_token(&p.birth_date) {
            pat["birthDate"] = json!(p.birth_date);
        }
        if !p.name.is_empty() {
            pat["name"] = json!([{ "text": p.name }]);
        }
        if !p.mrn.is_empty() {
            pat["identifier"] = json!([{ "value": p.mrn }]);
        }
        if !p.phone.is_empty() {
            pat["telecom"] = json!([{ "system": "phone", "value": p.phone }]);
        }
        if !p.address.is_empty() {
            pat["address"] = json!([{ "line": [p.address] }]);
        }
        resources.push(pat);
    }
    for (idx, o) in doc.observations.iter().enumerate() {
        let mut obs = json!({
            "resourceType": "Observation",
            "id": format!("obs-{}", idx + 1),
            "status": "final",
            "code": {
                "coding": [{ "code": o.code, "display": o.display }],
                "text": o.display
            }
        });
        if let Some(n) = o.numeric_value {
            obs["valueQuantity"] = json!({ "value": n, "unit": o.unit });
        } else {
            obs["valueString"] = json!(o.value);
        }
        if !o.reference_range.is_empty() {
            obs["referenceRange"] = json!([{ "text": o.reference_range }]);
        }
        if o.abnormal {
            let code = abnormal_flag_code(o);
            let disp = if code == "L" { "Low" } else { "High" };
            obs["interpretation"] = json!([{ "coding": [{ "code": code, "display": disp }] }]);
        }
        if !o.timestamp.is_empty() {
            obs["effectiveDateTime"] = json!(o.timestamp);
        }
        if idx == 0 && !doc.notes.is_empty() {
            obs["note"] = json!(
                doc.notes
                    .iter()
                    .map(|n| json!({ "text": n }))
                    .collect::<Vec<_>>()
            );
        }
        resources.push(obs);
    }
    if resources.is_empty() {
        let mut summary = json!({
            "resourceType": "Observation",
            "id": "obs-summary",
            "status": "final",
            "code": { "coding": [{ "code": "SUMMARY", "display": doc.med_kind }] },
            "valueString": format!("{} channels, {} dims", doc.channels.len(), doc.volume_dims.len())
        });
        if !doc.notes.is_empty() {
            summary["note"] = json!(
                doc.notes
                    .iter()
                    .map(|n| json!({ "text": n }))
                    .collect::<Vec<_>>()
            );
        }
        resources.push(summary);
    }
    resources
}

fn encode_fhir_json(doc: &MedDoc) -> Vec<u8> {
    let entries: Vec<JsonValue> = build_fhir_resources(doc)
        .into_iter()
        .map(|r| json!({ "resource": r }))
        .collect();
    let bundle = json!({
        "resourceType": "Bundle",
        "type": "collection",
        "total": entries.len(),
        "entry": entries
    });
    serde_json::to_string_pretty(&bundle)
        .unwrap_or_else(|_| "{}".to_owned())
        .into_bytes()
}

fn encode_fhir_ndjson(doc: &MedDoc) -> Vec<u8> {
    let mut out = String::new();
    for res in build_fhir_resources(doc) {
        if let Ok(line) = serde_json::to_string(&res) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out.into_bytes()
}

fn encode_cda(doc: &MedDoc) -> Vec<u8> {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ClinicalDocument xmlns=\"urn:hl7-org:v3\">\n",
    );
    let title = doc
        .metadata
        .get("cda.title")
        .map_or("Clinical Summary", String::as_str);
    let _ = writeln!(out, "  <title>{}</title>", xml_escape(title));
    for p in &doc.patients {
        out.push_str("  <recordTarget><patientRole>\n");
        let _ = writeln!(out, "    <id extension=\"{}\"/>", xml_escape(&p.id));
        if !p.address.is_empty() {
            let _ = writeln!(
                out,
                "    <addr><streetAddressLine>{}</streetAddressLine></addr>",
                xml_escape(&p.address)
            );
        }
        if !p.phone.is_empty() {
            let _ = writeln!(out, "    <telecom value=\"tel:{}\"/>", xml_escape(&p.phone));
        }
        out.push_str("    <patient>\n");
        let _ = writeln!(
            out,
            "      <name><given>{}</given></name>",
            xml_escape(&p.name)
        );
        let _ = writeln!(
            out,
            "      <administrativeGenderCode code=\"{}\"/>",
            xml_escape(&p.sex)
        );
        let _ = writeln!(
            out,
            "      <birthTime value=\"{}\"/>",
            xml_escape(&p.birth_date)
        );
        out.push_str("    </patient>\n  </patientRole></recordTarget>\n");
    }
    out.push_str("  <component><structuredBody><component><section>\n");
    for o in &doc.observations {
        out.push_str("    <entry><observation classCode=\"OBS\" moodCode=\"EVN\">\n");
        let _ = writeln!(
            out,
            "      <code code=\"{}\" displayName=\"{}\"/>",
            xml_escape(&o.code),
            xml_escape(&o.display)
        );
        let _ = writeln!(
            out,
            "      <value value=\"{}\" unit=\"{}\"/>",
            xml_escape(&o.value),
            xml_escape(&o.unit)
        );
        if !o.timestamp.is_empty() {
            let _ = writeln!(
                out,
                "      <effectiveTime value=\"{}\"/>",
                xml_escape(&o.timestamp)
            );
        }
        if !o.reference_range.is_empty() {
            let _ = writeln!(
                out,
                "      <referenceRange><observationRange><text>{}</text></observationRange></referenceRange>",
                xml_escape(&o.reference_range)
            );
        }
        if o.abnormal {
            let _ = writeln!(
                out,
                "      <interpretationCode code=\"{}\"/>",
                abnormal_flag_code(o)
            );
        }
        out.push_str("    </observation></entry>\n");
    }
    for note in &doc.notes {
        let _ = writeln!(out, "    <text><paragraph>{}</paragraph></text>", xml_escape(note));
    }
    out.push_str("  </section></component></structuredBody></component>\n</ClinicalDocument>\n");
    out.into_bytes()
}

fn pad_ascii(s: &str, width: usize) -> Vec<u8> {
    let mut b = vec![b' '; width];
    let src = s.as_bytes();
    let n = src.len().min(width);
    b[..n].copy_from_slice(&src[..n]);
    b
}

#[expect(clippy::too_many_lines, reason = "writes EDF 256-byte header, dynamic per-channel scaling headers, and 16-bit LE samples")]
fn encode_edf(doc: &MedDoc) -> Vec<u8> {
    let channels: Vec<MedChannel> = if doc.channels.is_empty() {
        vec![MedChannel {
            label: "EEG Fp1-F7".to_owned(),
            transducer: "AgAgCl".to_owned(),
            unit: "uV".to_owned(),
            sample_rate_hz: 64.0,
            samples: (0..64)
                .map(|i| round2(25.0 * (f64::from(i) * 0.25).sin()))
                .collect(),
            gain: 1.0,
            baseline: 0.0,
        }]
    } else {
        doc.channels.clone()
    };
    let ns = channels.len().min(64);
    let hdr_bytes = 256 + ns * 256;
    let pat_str = doc.metadata.get("edf.patient").cloned().unwrap_or_else(|| {
        doc.patients.first().map_or_else(
            || "X X X X".to_owned(),
            |p| {
                format!(
                    "{} {} {} {}",
                    if p.id.is_empty() { "X" } else { &p.id },
                    if p.sex.is_empty() { "X" } else { &p.sex },
                    if p.birth_date.is_empty() { "X" } else { &p.birth_date },
                    if p.name.is_empty() { "X" } else { &p.name }
                )
            },
        )
    });
    let rec_str = doc
        .metadata
        .get("edf.recording")
        .cloned()
        .unwrap_or_else(|| "Startdate X X X X".to_owned());

    let (edf_date, edf_time) = doc
        .metadata
        .get("edf.start")
        .and_then(|s| s.split_once(' '))
        .unwrap_or(("01.01.85", "00.00.00"));

    let mut out = Vec::with_capacity(hdr_bytes + ns * 128);
    out.extend_from_slice(&pad_ascii("0", 8));
    out.extend_from_slice(&pad_ascii(&pat_str, 80));
    out.extend_from_slice(&pad_ascii(&rec_str, 80));
    out.extend_from_slice(&pad_ascii(edf_date, 8));
    out.extend_from_slice(&pad_ascii(edf_time, 8));
    out.extend_from_slice(&pad_ascii(&hdr_bytes.to_string(), 8));
    out.extend_from_slice(&pad_ascii("EDF+C", 44));
    out.extend_from_slice(&pad_ascii("1", 8)); // 1 data record
    let dur = if doc.duration_secs > 0.0 {
        doc.duration_secs
    } else {
        1.0
    };
    out.extend_from_slice(&pad_ascii(&format!("{dur:.2}"), 8));
    out.extend_from_slice(&pad_ascii(&ns.to_string(), 4));

    let ch_slice = &channels[..ns];
    let ch_peaks: Vec<f64> = ch_slice
        .iter()
        .map(|c| {
            c.samples
                .iter()
                .map(|v| v.abs())
                .fold(1.0_f64, f64::max)
                .ceil()
                .max(1.0)
        })
        .collect();
    for c in ch_slice {
        out.extend_from_slice(&pad_ascii(&c.label, 16));
    }
    for c in ch_slice {
        out.extend_from_slice(&pad_ascii(&c.transducer, 80));
    }
    for c in ch_slice {
        out.extend_from_slice(&pad_ascii(if c.unit.is_empty() { "uV" } else { &c.unit }, 8));
    }
    for &pk in &ch_peaks {
        out.extend_from_slice(&pad_ascii(&format!("-{pk:.0}"), 8));
    }
    for &pk in &ch_peaks {
        out.extend_from_slice(&pad_ascii(&format!("{pk:.0}"), 8));
    }
    for _ in ch_slice {
        out.extend_from_slice(&pad_ascii("-32768", 8));
    }
    for _ in ch_slice {
        out.extend_from_slice(&pad_ascii("32767", 8));
    }
    for _ in ch_slice {
        out.extend_from_slice(&pad_ascii("", 80));
    }
    for c in ch_slice {
        let n = c.samples.len().clamp(1, MAX_SIGNAL_SAMPLES);
        out.extend_from_slice(&pad_ascii(&n.to_string(), 8));
    }
    for _ in ch_slice {
        out.extend_from_slice(&pad_ascii("", 32));
    }

    for (c, &pk) in ch_slice.iter().zip(&ch_peaks) {
        let n = c.samples.len().clamp(1, MAX_SIGNAL_SAMPLES);
        for i in 0..n {
            let v = c.samples.get(i).copied().unwrap_or(0.0);
            let dig = ((v / pk) * 32767.0).clamp(-32768.0, 32767.0) as i16;
            out.extend_from_slice(&dig.to_le_bytes());
        }
    }
    out
}

fn encode_nifti(doc: &MedDoc) -> Vec<u8> {
    let mut hdr = vec![0u8; 352];
    hdr[0..4].copy_from_slice(&348i32.to_le_bytes());
    let cols = if doc.pixel_cols > 0 {
        doc.pixel_cols.min(MAX_PIXEL_SIDE) as i16
    } else {
        16
    };
    let rows = if doc.pixel_rows > 0 {
        doc.pixel_rows.min(MAX_PIXEL_SIDE) as i16
    } else {
        16
    };
    let slices: i16 = 1;
    hdr[40..42].copy_from_slice(&3i16.to_le_bytes()); // ndim = 3
    hdr[42..44].copy_from_slice(&cols.to_le_bytes());
    hdr[44..46].copy_from_slice(&rows.to_le_bytes());
    hdr[46..48].copy_from_slice(&slices.to_le_bytes());
    hdr[70..72].copy_from_slice(&16i16.to_le_bytes()); // FLOAT32
    hdr[72..74].copy_from_slice(&32i16.to_le_bytes()); // bitpix = 32
    for i in 0..3 {
        let sp = doc.voxel_spacing_mm.get(i).copied().unwrap_or(1.0) as f32;
        let off = 80 + i * 4;
        hdr[off..off + 4].copy_from_slice(&sp.to_le_bytes());
    }
    hdr[108..112].copy_from_slice(&352.0f32.to_le_bytes()); // vox_offset
    if let Some(desc) = doc.metadata.get("nifti.descrip") {
        let b = desc.as_bytes();
        let n = b.len().min(80);
        hdr[148..148 + n].copy_from_slice(&b[..n]);
    }
    hdr[344..348].copy_from_slice(b"n+1\0");

    let count = (cols as usize) * (rows as usize);
    for i in 0..count {
        let v = doc.pixel_values.get(i).copied().unwrap_or((i % 256) as f64) as f32;
        hdr.extend_from_slice(&v.to_le_bytes());
    }
    hdr
}

fn encode_wfdb(doc: &MedDoc) -> Vec<u8> {
    let channels: Vec<MedChannel> = if doc.channels.is_empty() {
        vec![MedChannel {
            label: "MLII".to_owned(),
            transducer: "ECG".to_owned(),
            unit: "mV".to_owned(),
            sample_rate_hz: 360.0,
            samples: vec![0.0; 120],
            gain: 200.0,
            baseline: 1024.0,
        }]
    } else {
        doc.channels.clone()
    };
    let rec = doc
        .metadata
        .get("wfdb.record")
        .map_or("record100", String::as_str);
    let fs = channels[0].sample_rate_hz.max(1.0);
    let nsamp = channels[0].samples.len().max(1);
    let mut out = format!("{rec} {} {fs:.0} {nsamp}\n", channels.len());
    for c in &channels {
        let gain = if c.gain > 0.0 { c.gain } else { 200.0 };
        let unit = if c.unit.is_empty() { "mV" } else { &c.unit };
        let _ = writeln!(
            out,
            "{rec}.dat 212 {gain:.0}/{unit} 11 {:.0} 0 0 0 {}",
            c.baseline, c.label
        );
    }
    for note in &doc.notes {
        let _ = writeln!(out, "# {note}");
    }
    out.into_bytes()
}

fn encode_astm(doc: &MedDoc) -> Vec<u8> {
    let inst = doc.institution.as_deref().unwrap_or("EXPORT2-LAB");
    let mut out = format!("H|\\^&|||{inst}||||||||1|20260101120000\r");
    for (idx, p) in doc.patients.iter().enumerate() {
        let _ = write!(
            out,
            "P|{}|{}|||{}||{}|{}||{}||{}|\r",
            idx + 1,
            p.id,
            p.name.replace(' ', "^"),
            p.birth_date,
            p.sex,
            p.address,
            p.phone
        );
    }
    let acc = doc.accession.as_deref().unwrap_or("");
    let _ = write!(out, "O|1|{acc}||^^^PANEL|R\r");
    for (idx, o) in doc.observations.iter().enumerate() {
        let flag = abnormal_flag_code(o);
        let _ = write!(
            out,
            "R|{}|^^^{}|{}|{}|{}|{flag}||F||||{}\r",
            idx + 1,
            o.code,
            o.value,
            o.unit,
            o.reference_range,
            o.timestamp
        );
    }
    for (idx, note) in doc.notes.iter().enumerate() {
        let _ = write!(out, "C|{}|L|{note}|G\r", idx + 1);
    }
    out.push_str("L|1|N\r");
    out.into_bytes()
}

fn encode_json_report(doc: &MedDoc, info: &MedInfo) -> String {
    let payload = json!({
        "summary": info,
        "metadata": doc.metadata,
        "observations": doc.observations.iter().take(128).map(|o| json!({
            "code": o.code,
            "display": o.display,
            "value": o.value,
            "unit": o.unit,
            "abnormal": o.abnormal,
            "reference_range": o.reference_range,
        })).collect::<Vec<_>>(),
        "channels": doc.channels.iter().map(|c| json!({
            "label": c.label,
            "unit": c.unit,
            "sample_rate_hz": c.sample_rate_hz,
            "sample_count": c.samples.len(),
        })).collect::<Vec<_>>(),
    });
    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_owned())
}

fn encode_csv_report(doc: &MedDoc) -> String {
    if !doc.observations.is_empty() {
        let mut out = String::from("code,display,value,unit,reference_range,abnormal,timestamp\n");
        for o in &doc.observations {
            let _ = writeln!(
                out,
                "{},{},{},{},{},{},{}",
                csv_cell(&o.code),
                csv_cell(&o.display),
                csv_cell(&o.value),
                csv_cell(&o.unit),
                csv_cell(&o.reference_range),
                o.abnormal,
                csv_cell(&o.timestamp)
            );
        }
        return out;
    }
    let mut out = String::from("channel,unit,sample_rate_hz,sample_count\n");
    for c in &doc.channels {
        let _ = writeln!(
            out,
            "{},{},{:.2},{}",
            csv_cell(&c.label),
            csv_cell(&c.unit),
            c.sample_rate_hz,
            c.samples.len()
        );
    }
    out
}

fn encode_markdown_report(doc: &MedDoc, info: &MedInfo) -> String {
    let mut out = format!("# {} Clinical Report\n\n", info.med_kind);
    let _ = writeln!(
        out,
        "- **Modality:** {}\n- **Patients / Observations / Abnormal:** {} / {} / {}\n- **Channels / Sample Rate:** {} / {}\n- **HIPAA PHI Findings:** {}\n",
        info.modality.as_deref().unwrap_or("-"),
        info.patient_count,
        info.observation_count,
        info.abnormal_count,
        info.channel_count,
        info.sample_rate_hz
            .map_or_else(|| "-".to_owned(), |r| format!("{r:.1} Hz")),
        info.phi_findings.len()
    );
    if !doc.observations.is_empty() {
        out.push_str("\n## Observations\n| Code | Display | Value | Unit | Flag |\n|---|---|---:|---|---|\n");
        for o in doc.observations.iter().take(64) {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} |",
                o.code,
                o.display,
                o.value,
                o.unit,
                if o.abnormal { "ABNORMAL" } else { "Normal" }
            );
        }
    }
    out
}

fn encode_html_report(doc: &MedDoc, info: &MedInfo) -> String {
    let svg = render_med_svg(doc, info);
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title><style>body{{font-family:system-ui,sans-serif;background:#0f172a;color:#e2e8f0;margin:24px}}</style></head><body><h1>{} Report</h1>{svg}</body></html>",
        xml_escape(&info.med_kind),
        xml_escape(&info.med_kind)
    )
}

/// Renders a dark-slate medical imaging slice, ECG/EEG biosignal strip chart, or clinical lab dashboard (`#med-chart`).
#[expect(
    clippy::too_many_lines,
    reason = "renders imaging slice, multi-lead biosignal waveforms, or lab observation chart alongside HIPAA audit panel"
)]
pub(crate) fn render_med_svg(doc: &MedDoc, info: &MedInfo) -> String {
    let mut svg = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 560\" width=\"960\" height=\"560\" id=\"med-chart\">\n  <rect width=\"960\" height=\"560\" rx=\"14\" fill=\"#0f172a\"/>\n",
    );
    let _ = writeln!(
        svg,
        "  <text x=\"28\" y=\"38\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"20\" font-weight=\"700\">{} Clinical &amp; Signal Inspector</text>",
        xml_escape(&info.med_kind)
    );
    let _ = writeln!(
        svg,
        "  <text x=\"28\" y=\"60\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"12\">{} | {} patients | {} observations ({} abnormal) | {} channels | {} PHI findings</text>",
        xml_escape(info.modality.as_deref().unwrap_or(&info.med_kind)),
        info.patient_count,
        info.observation_count,
        info.abnormal_count,
        info.channel_count,
        info.phi_findings.len()
    );

    // Left visualization panel (#med-signal-panel)
    svg.push_str("  <g id=\"med-signal-panel\">\n");
    svg.push_str("    <rect x=\"28\" y=\"84\" width=\"600\" height=\"444\" rx=\"10\" fill=\"#1e293b\"/>\n");

    if !doc.pixel_values.is_empty() && doc.pixel_rows > 0 && doc.pixel_cols > 0 {
        svg.push_str("    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">Windowed Axial Slice Preview</text>\n");
        let rows = doc.pixel_rows.min(32);
        let cols = doc.pixel_cols.min(32);
        let mut p_min = f64::INFINITY;
        let mut p_max = f64::NEG_INFINITY;
        for &v in &doc.pixel_values {
            p_min = p_min.min(v);
            p_max = p_max.max(v);
        }
        let wc = doc.window_center.unwrap_or_else(|| f64::midpoint(p_min, p_max));
        let ww = doc.window_width.unwrap_or((p_max - p_min).max(1.0));
        let lo = wc - ww / 2.0;
        let cell = (360.0 / (rows.max(cols) as f64)).min(22.0);
        let ox = 46.0 + (564.0 - cell * (cols as f64)) / 2.0;
        let oy = 132.0 + (370.0 - cell * (rows as f64)) / 2.0;
        for r in 0..rows {
            for c in 0..cols {
                let src_r = (r * doc.pixel_rows) / rows;
                let src_c = (c * doc.pixel_cols) / cols;
                let v = doc
                    .pixel_values
                    .get(src_r * doc.pixel_cols + src_c)
                    .copied()
                    .unwrap_or(0.0);
                let g = (((v - lo) / ww).clamp(0.0, 1.0) * 255.0).round() as u8;
                let _ = writeln!(
                    svg,
                    "    <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"rgb({g},{g},{g})\"/>",
                    ox + (c as f64) * cell,
                    oy + (r as f64) * cell,
                    cell + 0.3,
                    cell + 0.3
                );
            }
        }
        // Grayscale Window/Level scale bar (#med-wl-bar)
        let _ = writeln!(
            svg,
            "    <g id=\"med-wl-bar\"><text x=\"46\" y=\"516\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"10\">WL: {:.1} | WW: {:.1} | Range: [{:.0}..{:.0}]</text></g>",
            wc, ww, lo, lo + ww
        );
    } else if !doc.channels.is_empty() {
        svg.push_str("    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">Physiological Waveform Strip Chart</text>\n");
        let n_ch = doc.channels.len().min(6);
        let lane_h = 356.0 / (n_ch as f64);
        let colors = ["#38bdf8", "#34d399", "#a78bfa", "#fbbf24", "#f472b6", "#2dd4bf"];
        // Vertical ECG/EEG clinical timing grid
        for gx in 0..=8 {
            let x = 132.0 + (f64::from(gx) * 476.0 / 8.0);
            let _ = writeln!(
                svg,
                "    <line x1=\"{x:.1}\" y1=\"126\" x2=\"{x:.1}\" y2=\"492\" stroke=\"#334155\" stroke-width=\"0.6\" opacity=\"0.55\"/>"
            );
        }
        let mut stats_summary = Vec::new();
        for (idx, ch) in doc.channels.iter().take(n_ch).enumerate() {
            let cy = 134.0 + (idx as f64) * lane_h + lane_h * 0.5;
            let _ = writeln!(
                svg,
                "    <line x1=\"132\" y1=\"{cy:.1}\" x2=\"608\" y2=\"{cy:.1}\" stroke=\"#334155\" stroke-width=\"1\" stroke-dasharray=\"3 3\"/>"
            );
            let _ = writeln!(
                svg,
                "    <text x=\"46\" y=\"{:.1}\" fill=\"#cbd5e1\" font-family=\"ui-monospace,monospace\" font-size=\"11\">{}</text>",
                cy + 4.0,
                xml_escape(&truncate_str(&ch.label, 11))
            );
            if ch.samples.len() >= 2 {
                let peak = ch
                    .samples
                    .iter()
                    .map(|v| v.abs())
                    .fold(0.001_f64, f64::max);
                stats_summary.push(format!(
                    "{}: +/-{:.1} {} @ {:.0}Hz",
                    truncate_str(&ch.label, 10),
                    peak,
                    ch.unit,
                    ch.sample_rate_hz
                ));
                let pts: Vec<String> = ch
                    .samples
                    .iter()
                    .take(180)
                    .enumerate()
                    .map(|(si, v)| {
                        let denom = (ch.samples.len().min(180) - 1).max(1) as f64;
                        let x = 132.0 + ((si as f64) / denom) * 476.0;
                        let y = cy - (v / peak) * (lane_h * 0.38);
                        format!("{x:.1},{y:.1}")
                    })
                    .collect();
                let _ = writeln!(
                    svg,
                    "    <polyline fill=\"none\" stroke=\"{}\" stroke-width=\"1.6\" points=\"{}\"/>",
                    colors[idx % colors.len()],
                    pts.join(" ")
                );
            }
        }
        let _ = writeln!(
            svg,
            "    <g id=\"med-signal-stats\"><text x=\"46\" y=\"516\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"10\">{}</text></g>",
            xml_escape(&truncate_str(&stats_summary.join(" | "), 74))
        );
    } else {
        svg.push_str("    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">Clinical Observations &amp; Lab Values</text>\n");
        let max_v = doc
            .observations
            .iter()
            .filter_map(|o| o.numeric_value.map(f64::abs))
            .fold(1.0_f64, f64::max)
            .max(1.0);
        for (idx, obs) in doc.observations.iter().take(12).enumerate() {
            let y = 132.0 + (idx as f64) * 31.0;
            let val = obs.numeric_value.unwrap_or(0.0);
            let w = ((val.abs() / max_v) * 230.0).max(6.0);
            let fill = if obs.abnormal { "#f87171" } else { "#34d399" };
            let _ = writeln!(
                svg,
                "    <text x=\"46\" y=\"{:.1}\" fill=\"#cbd5e1\" font-family=\"ui-monospace,monospace\" font-size=\"11\">{}</text>",
                y + 13.0,
                xml_escape(&truncate_str(&obs.display, 24))
            );
            let _ = writeln!(
                svg,
                "    <rect x=\"250\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"18\" rx=\"4\" fill=\"{fill}\"/>"
            );
            let ref_tag = if obs.reference_range.is_empty() {
                String::new()
            } else {
                format!(" [ref {}]", obs.reference_range)
            };
            let _ = writeln!(
                svg,
                "    <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"10\">{} {}{}</text>",
                256.0 + w,
                y + 13.0,
                xml_escape(&obs.value),
                xml_escape(&obs.unit),
                xml_escape(&truncate_str(&ref_tag, 20))
            );
        }
    }
    svg.push_str("  </g>\n");

    // Right sidebar: HIPAA & Clinical Audit (#med-audit-panel)
    svg.push_str("  <g id=\"med-audit-panel\">\n");
    svg.push_str("    <rect x=\"648\" y=\"84\" width=\"284\" height=\"444\" rx=\"10\" fill=\"#1e293b\"/>\n");
    svg.push_str("    <text x=\"668\" y=\"114\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">HIPAA &amp; Clinical Audit</text>\n");
    let dims_str = if info.volume_dims.is_empty() {
        "-".to_owned()
    } else {
        info.volume_dims
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join("x")
    };
    let rows = [
        ("Format", info.med_kind.clone()),
        ("Modality", info.modality.clone().unwrap_or_else(|| "-".to_owned())),
        ("Patients", info.patient_count.to_string()),
        ("Observations", info.observation_count.to_string()),
        ("Abnormal Flags", info.abnormal_count.to_string()),
        ("Channels", info.channel_count.to_string()),
        (
            "Sample Rate",
            info.sample_rate_hz
                .map_or_else(|| "-".to_owned(), |r| format!("{r:.1} Hz")),
        ),
        (
            "Duration",
            info.duration_secs
                .map_or_else(|| "-".to_owned(), |d| format!("{d:.2} s")),
        ),
        ("Volume Dims", dims_str),
        ("Private Tags", info.dicom_private_tag_count.to_string()),
        ("PHI Findings", info.phi_findings.len().to_string()),
        (
            "HIPAA Status",
            if info.phi_findings.is_empty() {
                "SAFE HARBOR".to_owned()
            } else {
                "PHI DETECTED".to_owned()
            },
        ),
    ];
    for (idx, (k, v)) in rows.iter().enumerate() {
        let y = 148.0 + (idx as f64) * 30.0;
        let _ = writeln!(
            svg,
            "    <text x=\"668\" y=\"{y:.1}\" fill=\"#94a3b8\" font-family=\"system-ui,sans-serif\" font-size=\"11\">{k}</text>"
        );
        let _ = writeln!(
            svg,
            "    <text x=\"914\" y=\"{y:.1}\" fill=\"#f8fafc\" font-family=\"ui-monospace,monospace\" font-size=\"11\" text-anchor=\"end\">{}</text>",
            xml_escape(&truncate_str(v, 18))
        );
    }
    svg.push_str("  </g>\n");
    svg.push_str("</svg>\n");
    svg
}

// ---------------------------------------------------------------------------
// HIPAA Safe Harbor PHI Detection & Scrubbing + Helpers
// ---------------------------------------------------------------------------

fn is_anonymized_token(s: &str) -> bool {
    let u = s.trim().to_ascii_uppercase();
    u.is_empty()
        || u == "X"
        || u == "X X X X"
        || u == "ANONYMIZED"
        || u == "REDACTED"
        || u.starts_with("ANON-")
}

fn is_abnormal_flag(flag: &str) -> bool {
    matches!(
        flag.trim().to_ascii_uppercase().as_str(),
        "H" | "HH" | "L" | "LL" | "A" | "AA" | "CRIT" | "POS" | "ABNORMAL"
    )
}

fn classify_phi_token(tok: &str) -> Option<(&'static str, &'static str)> {
    let clean = tok.trim_matches(|c: char| {
        matches!(
            c,
            ',' | ';' | '.' | '"' | '\'' | '(' | ')' | '<' | '>' | '[' | ']' | ':'
        )
    });
    if clean.contains('@') && clean.contains('.') && clean.len() >= 6 && !clean.starts_with('@') {
        Some(("email", "[REDACTED_EMAIL]"))
    } else if looks_like_ssn(clean) {
        Some(("ssn", "[REDACTED_SSN]"))
    } else if looks_like_phone(clean) {
        Some(("telephone", "[REDACTED_PHONE]"))
    } else if looks_like_ipv4(clean) {
        Some(("ip_address", "[REDACTED_IP]"))
    } else if clean.to_ascii_uppercase().starts_with("MRN") && clean.len() >= 6 {
        Some(("mrn", "[REDACTED_MRN]"))
    } else {
        None
    }
}

fn find_phi_in_text(text: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for tok in text.split_whitespace() {
        if let Some((kind, _)) = classify_phi_token(tok) {
            hits.push(kind.to_owned());
        }
    }
    hits
}

fn scrub_phi_text(text: &str) -> (String, usize) {
    let mut count = 0usize;
    let mut out = String::with_capacity(text.len());
    let mut start = 0usize;
    let mut prev_blank = false;

    for (idx, ch) in text.char_indices() {
        let cur_blank = ch.is_whitespace();
        if idx == 0 {
            prev_blank = cur_blank;
            continue;
        }
        if cur_blank != prev_blank {
            let seg = &text[start..idx];
            if prev_blank {
                out.push_str(seg);
            } else if let Some((_, mask)) = classify_phi_token(seg) {
                count += 1;
                out.push_str(mask);
            } else {
                out.push_str(seg);
            }
            start = idx;
            prev_blank = cur_blank;
        }
    }
    if start < text.len() {
        let seg = &text[start..];
        if prev_blank {
            out.push_str(seg);
        } else if let Some((_, mask)) = classify_phi_token(seg) {
            count += 1;
            out.push_str(mask);
        } else {
            out.push_str(seg);
        }
    }
    (out, count)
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

fn looks_like_phone(s: &str) -> bool {
    let digits = s.bytes().filter(u8::is_ascii_digit).count();
    (10..=11).contains(&digits) && (s.contains('-') || s.starts_with('+'))
}

fn looks_like_ipv4(s: &str) -> bool {
    if s == "0.0.0.0" || s == "127.0.0.1" {
        return false;
    }
    let mut count = 0usize;
    for part in s.split('.') {
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        if part.parse::<u8>().is_err() {
            return false;
        }
        count += 1;
    }
    count == 4
}

fn ascii_trim(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_matches(|c: char| c == '\0' || c.is_whitespace())
        .to_owned()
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
    out.trim_matches('_').chars().take(40).collect()
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push_str("...");
    }
    out
}
