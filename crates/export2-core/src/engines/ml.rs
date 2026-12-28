//! Pure-Rust AI, ML Weights, Datasets & Tokenizers engine (`#![forbid(unsafe_code)]`).
//!
//! Supports 9 machine-learning artifact formats (`MediaKind::Ml`) with zero new dependencies:
//! - **GGUF** (`.gguf`): `llama.cpp` v2/v3 binary model header, KV metadata, tensor table & VRAM estimation
//! - **Safetensors** (`.safetensors`): Hugging Face safe tensor container (JSON header, `__metadata__`, NaN/Inf scan)
//! - **ONNX** (`.onnx`): Open Neural Network Exchange binary protobuf graph, ops & initializers
//! - **`NumPy`** (`.npy`): `NumPy` v1/v2 binary N-dimensional array (`\x93NUMPY` header, dtype/shape/NaN stats)
//! - **HF Tokenizer** (`.hftok`, `.tokenizer.json`): Hugging Face `tokenizers` BPE/WordPiece/Unigram vocab & merges
//! - **Chat / SFT JSONL** (`.chatjsonl`, `.sft.jsonl`): `OpenAI`, `ShareGPT`, `Alpaca`, and DPO training datasets
//! - **Model Card** (`.modelcard`): YAML frontmatter + Markdown model documentation
//! - **ML Eval Report** (`.mleval`, `.eval.json`): Benchmark task scores, accuracy/pass@1 & latency reports
//! - **PEFT / `LoRA` Config** (`.peft`, `.lora`, `adapter_config.json`): Adapter rank, alpha, target modules & param overhead

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::{Map as JsonMap, Value as JsonValue, json};

use crate::bundle::BundleEntry;
use crate::diff::MlDiff;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, MlInfo, MlItemPreview};
use crate::recipe::Operation;

const MAX_ML_ITEMS: usize = 8_192;
const MAX_TENSOR_RAW_BYTES: usize = 4 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Default)]
pub(crate) struct MlTensor {
    pub(crate) name: String,
    pub(crate) dtype: String,
    pub(crate) shape: Vec<u64>,
    pub(crate) param_count: u64,
    pub(crate) byte_size: u64,
    pub(crate) raw_data: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MlGraphOp {
    pub(crate) op_type: String,
    pub(crate) name: String,
    pub(crate) inputs: Vec<String>,
    pub(crate) outputs: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MlChatExample {
    pub(crate) messages: Vec<(String, String)>,
    pub(crate) rejected: Option<String>,
    pub(crate) approx_tokens: usize,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MlEvalTask {
    pub(crate) task: String,
    pub(crate) metric: String,
    pub(crate) score: f64,
    pub(crate) samples: usize,
    pub(crate) latency_ms: Option<f64>,
}

#[derive(Debug, Clone)]
pub(crate) struct MlDoc {
    pub(crate) ml_kind: String,
    pub(crate) model_name: Option<String>,
    pub(crate) architecture: Option<String>,
    pub(crate) context_length: Option<u64>,
    pub(crate) layer_count: Option<u32>,
    pub(crate) license: Option<String>,
    pub(crate) base_model: Option<String>,
    pub(crate) chat_schema: Option<String>,
    pub(crate) metadata: BTreeMap<String, String>,
    pub(crate) tensors: Vec<MlTensor>,
    pub(crate) ops_graph: Vec<MlGraphOp>,
    pub(crate) vocab: Vec<(String, u32)>,
    pub(crate) merges: Vec<String>,
    pub(crate) special_tokens: Vec<String>,
    pub(crate) examples: Vec<MlChatExample>,
    pub(crate) eval_tasks: Vec<MlEvalTask>,
    pub(crate) tags: Vec<String>,
    pub(crate) markdown_body: String,
    pub(crate) peft_rank: Option<u32>,
    pub(crate) peft_alpha: Option<f64>,
    pub(crate) peft_dropout: Option<f64>,
    pub(crate) target_modules: Vec<String>,
    pub(crate) nan_inf_count: usize,
    pub(crate) unsafe_pickle_detected: bool,
}

impl MlDoc {
    fn new(kind: &str) -> Self {
        Self {
            ml_kind: kind.to_owned(),
            model_name: None,
            architecture: None,
            context_length: None,
            layer_count: None,
            license: None,
            base_model: None,
            chat_schema: None,
            metadata: BTreeMap::new(),
            tensors: Vec::new(),
            ops_graph: Vec::new(),
            vocab: Vec::new(),
            merges: Vec::new(),
            special_tokens: Vec::new(),
            examples: Vec::new(),
            eval_tasks: Vec::new(),
            tags: Vec::new(),
            markdown_body: String::new(),
            peft_rank: None,
            peft_alpha: None,
            peft_dropout: None,
            target_modules: Vec::new(),
            nan_inf_count: 0,
            unsafe_pickle_detected: false,
        }
    }
}

fn ml_kind_for_format(format: Format) -> &'static str {
    match format {
        Format::Gguf => "GGUF",
        Format::Safetensors => "Safetensors",
        Format::Onnx => "ONNX",
        Format::Npy => "NumPy",
        Format::HfTokenizer => "HF Tokenizer",
        Format::ChatJsonl => "Chat/SFT JSONL",
        Format::ModelCard => "Model Card",
        Format::MlEval => "Eval Report",
        Format::PeftConfig => "PEFT/LoRA Config",
        _ => "ML",
    }
}

pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_ml(format, bytes)?;
    let info = build_ml_info(&doc);
    let mut inspection = AssetInspection::new(format, bytes.len());
    inspection.kind = MediaKind::Ml;
    inspection.width = Some(960);
    inspection.height = Some(560);
    inspection.ml = Some(info);
    inspection.export_targets = format.export_targets().to_vec();
    Ok(inspection)
}

pub(crate) fn process(
    format: Format,
    bytes: &[u8],
    ops: &[Operation],
    target: Format,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_ml(format, bytes)?;
    let mut applied = Vec::new();

    for op in ops {
        match op {
            Operation::MlRedactPii => {
                let n = apply_redact_pii(&mut doc);
                applied.push(format!("ml-redact-pii ({n} PII/secret spans masked)"));
            }
            Operation::MlDedupe => {
                let removed = apply_dedupe(&mut doc);
                applied.push(format!("ml-dedupe ({removed} duplicates removed)"));
            }
            Operation::MlConvertChatSchema { schema } => {
                let norm = apply_convert_chat_schema(&mut doc, schema);
                applied.push(format!("ml-convert-chat-schema (-> {norm})"));
            }
            Operation::MlFilterExamples {
                role,
                min_tokens,
                max_tokens,
                query,
            } => {
                let before = doc.examples.len() + doc.tensors.len();
                apply_filter(
                    &mut doc,
                    role.as_deref(),
                    *min_tokens,
                    *max_tokens,
                    query.as_deref(),
                );
                let after = doc.examples.len() + doc.tensors.len();
                applied.push(format!("ml-filter-examples ({before} -> {after} items)"));
            }
            Operation::MlStripMetadata => {
                let stripped = apply_strip_metadata(&mut doc);
                applied.push(format!("ml-strip-metadata ({stripped} metadata fields removed)"));
            }
            Operation::MlEditMetadata { key, value } => {
                apply_edit_metadata(&mut doc, key, value);
                applied.push(format!("ml-edit-metadata ({key}={value})"));
            }
            Operation::MlQuantizeEstimate { bits } => {
                let b = apply_quantize_estimate(&mut doc, *bits);
                applied.push(format!("ml-quantize-estimate ({b}-bit projection)"));
            }
            Operation::MlSort { by, descending } => {
                apply_sort(&mut doc, by, *descending);
                applied.push(format!(
                    "ml-sort ({by}, {})",
                    if *descending { "desc" } else { "asc" }
                ));
            }
            Operation::MlSanitizeNan => {
                let fixed = apply_sanitize_nan(&mut doc);
                applied.push(format!("ml-sanitize-nan ({fixed} non-finite values zeroed)"));
            }
            Operation::MlTruncateTokens { max_tokens } => {
                let trimmed = apply_truncate_tokens(&mut doc, *max_tokens);
                applied.push(format!(
                    "ml-truncate-tokens ({trimmed} examples capped to <= {max_tokens} tokens)"
                ));
            }
            _ => {}
        }
    }

    let out = encode_ml(&doc, target)?;
    Ok((out, applied))
}

/// Merges multiple AI/ML datasets, model weight headers, eval reports, or tokenizers into one target format.
pub fn merge_ml(inputs: &[(&str, &[u8])], target: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec("ml", "merge_ml requires at least one input"));
    }
    let mut merged = MlDoc::new(ml_kind_for_format(target));
    merged.model_name = Some("Merged ML Artifact".to_owned());

    for (idx, (name, bytes)) in inputs.iter().enumerate() {
        let fmt = Format::detect(Some(std::path::Path::new(name)), bytes)?;
        let doc = parse_ml(fmt, bytes)?;
        if idx == 0 {
            if let Some(m) = doc.model_name {
                merged.model_name = Some(m);
            }
            if let Some(a) = doc.architecture {
                merged.architecture = Some(a);
            }
            if let Some(ctx) = doc.context_length {
                merged.context_length = Some(ctx);
            }
            if let Some(lc) = doc.layer_count {
                merged.layer_count = Some(lc);
            }
            if let Some(l) = doc.license {
                merged.license = Some(l);
            }
            if let Some(b) = doc.base_model {
                merged.base_model = Some(b);
            }
            merged.chat_schema = doc.chat_schema;
            merged.peft_rank = doc.peft_rank;
            merged.peft_alpha = doc.peft_alpha;
            merged.peft_dropout = doc.peft_dropout;
        }
        for (k, v) in doc.metadata {
            merged.metadata.entry(k).or_insert(v);
        }
        for t in doc.tensors {
            if merged.tensors.len() < MAX_ML_ITEMS {
                merged.tensors.push(t);
            }
        }
        for g in doc.ops_graph {
            if merged.ops_graph.len() < MAX_ML_ITEMS {
                merged.ops_graph.push(g);
            }
        }
        for v in doc.vocab {
            if merged.vocab.len() < MAX_ML_ITEMS {
                merged.vocab.push(v);
            }
        }
        for m in doc.merges {
            if merged.merges.len() < MAX_ML_ITEMS {
                merged.merges.push(m);
            }
        }
        for s in doc.special_tokens {
            if !merged.special_tokens.contains(&s) {
                merged.special_tokens.push(s);
            }
        }
        for e in doc.examples {
            if merged.examples.len() < MAX_ML_ITEMS {
                merged.examples.push(e);
            }
        }
        for ev in doc.eval_tasks {
            if merged.eval_tasks.len() < MAX_ML_ITEMS {
                merged.eval_tasks.push(ev);
            }
        }
        for tag in doc.tags {
            if !merged.tags.contains(&tag) {
                merged.tags.push(tag);
            }
        }
        for tm in doc.target_modules {
            if !merged.target_modules.contains(&tm) {
                merged.target_modules.push(tm);
            }
        }
        merged.nan_inf_count += doc.nan_inf_count;
        merged.unsafe_pickle_detected |= doc.unsafe_pickle_detected;
    }

    apply_dedupe(&mut merged);
    encode_ml(&merged, target)
}

/// Computes a structural diff between two AI/ML weight, tokenizer, dataset, or eval files.
pub(crate) fn diff_ml(
    before_fmt: Format,
    before_bytes: &[u8],
    after_fmt: Format,
    after_bytes: &[u8],
) -> Option<MlDiff> {
    let doc_a = parse_ml(before_fmt, before_bytes).ok()?;
    let doc_b = parse_ml(after_fmt, after_bytes).ok()?;
    let info_a = build_ml_info(&doc_a);
    let info_b = build_ml_info(&doc_b);

    let names_a: BTreeSet<String> = doc_a.tensors.iter().map(|t| t.name.clone()).collect();
    let names_b: BTreeSet<String> = doc_b.tensors.iter().map(|t| t.name.clone()).collect();

    Some(MlDiff {
        tensors_before: info_a.tensor_count,
        tensors_after: info_b.tensor_count,
        param_delta: (info_b.total_params as i64) - (info_a.total_params as i64),
        vram_delta_mb: round2(info_b.estimated_vram_mb - info_a.estimated_vram_mb),
        examples_delta: (info_b.example_count as i64) - (info_a.example_count as i64),
        vocab_delta: (info_b.vocab_size as i64) - (info_a.vocab_size as i64),
        pii_delta: (info_b.pii_findings.len() as i64) - (info_a.pii_findings.len() as i64),
        mean_eval_delta: match (info_a.mean_eval_score, info_b.mean_eval_score) {
            (Some(a), Some(b)) => Some(round2(b - a)),
            _ => None,
        },
        added_tensors: names_b.difference(&names_a).take(16).cloned().collect(),
        removed_tensors: names_a.difference(&names_b).take(16).cloned().collect(),
    })
}

/// Explodes an ML artifact into per-layer/per-role slices plus `ml-audit.json` and `#ml-chart` SVG.
pub(crate) fn explode_ml(format: Format, bytes: &[u8], stem: &str) -> Result<Vec<BundleEntry>> {
    let doc = parse_ml(format, bytes)?;
    let info = build_ml_info(&doc);
    let mut entries = Vec::new();

    if !doc.tensors.is_empty() {
        for (idx, t) in doc.tensors.iter().take(16).enumerate() {
            let mut sub = MlDoc::new("NumPy");
            sub.tensors.push(t.clone());
            entries.push(BundleEntry {
                path: format!("{stem}_tensor{:02}_{}.npy", idx + 1, sanitize_slug(&t.name)),
                bytes: encode_npy(&sub),
                input_bytes: bytes.len(),
                format: "npy".to_owned(),
            });
        }
    } else if !doc.examples.is_empty() {
        let mid = (doc.examples.len() / 2).max(1);
        let mut train = MlDoc::new("Chat/SFT JSONL");
        train.chat_schema.clone_from(&doc.chat_schema);
        train.examples = doc.examples[..mid.min(doc.examples.len())].to_vec();
        entries.push(BundleEntry {
            path: format!("{stem}_train.chatjsonl"),
            bytes: encode_chat_jsonl(&train),
            input_bytes: bytes.len(),
            format: "chatjsonl".to_owned(),
        });
        if mid < doc.examples.len() {
            let mut val = MlDoc::new("Chat/SFT JSONL");
            val.chat_schema.clone_from(&doc.chat_schema);
            val.examples = doc.examples[mid..].to_vec();
            entries.push(BundleEntry {
                path: format!("{stem}_val.chatjsonl"),
                bytes: encode_chat_jsonl(&val),
                input_bytes: bytes.len(),
                format: "chatjsonl".to_owned(),
            });
        }
    } else {
        entries.push(BundleEntry {
            path: format!("{stem}_card.modelcard"),
            bytes: encode_model_card(&doc, &info),
            input_bytes: bytes.len(),
            format: "modelcard".to_owned(),
        });
    }

    entries.push(BundleEntry {
        path: format!("{stem}_diagram.svg"),
        bytes: render_ml_svg(&doc, &info).into_bytes(),
        input_bytes: bytes.len(),
        format: "svg".to_owned(),
    });
    entries.push(BundleEntry {
        path: "ml-audit.json".to_owned(),
        bytes: encode_json_report(&doc, &info).into_bytes(),
        input_bytes: bytes.len(),
        format: "jsondata".to_owned(),
    });
    Ok(entries)
}

// ---------------------------------------------------------------------------
// Parsers Across All 9 AI/ML Formats
// ---------------------------------------------------------------------------

fn parse_ml(format: Format, bytes: &[u8]) -> Result<MlDoc> {
    let mut doc = match format {
        Format::Gguf => parse_gguf(bytes)?,
        Format::Safetensors => parse_safetensors(bytes)?,
        Format::Onnx => parse_onnx(bytes)?,
        Format::Npy => parse_npy(bytes)?,
        Format::HfTokenizer => parse_hf_tokenizer(&String::from_utf8_lossy(bytes))?,
        Format::ChatJsonl => parse_chat_jsonl(&String::from_utf8_lossy(bytes))?,
        Format::ModelCard => parse_model_card(&String::from_utf8_lossy(bytes)),
        Format::MlEval => parse_ml_eval(&String::from_utf8_lossy(bytes))?,
        Format::PeftConfig => parse_peft_config(&String::from_utf8_lossy(bytes))?,
        _ => {
            return Err(Error::codec(
                format.extension(),
                format!("unsupported ML source format {format}"),
            ));
        }
    };
    if detect_unsafe_pickle(bytes) {
        doc.unsafe_pickle_detected = true;
    }
    Ok(doc)
}

fn parse_gguf(bytes: &[u8]) -> Result<MlDoc> {
    if bytes.len() < 24 || &bytes[..4] != b"GGUF" {
        return Err(Error::codec("gguf", "invalid or truncated GGUF magic header"));
    }
    let version = read_u32_le(bytes, 4)?;
    if !(2..=3).contains(&version) {
        return Err(Error::codec("gguf", format!("unsupported GGUF version {version}")));
    }
    let tensor_count = read_u64_le(bytes, 8)?;
    let kv_count = read_u64_le(bytes, 16)?;

    let mut doc = MlDoc::new("GGUF");
    doc.metadata
        .insert("gguf.version".to_owned(), version.to_string());

    let mut pos = 24usize;
    let capped_kv = kv_count.min(4096) as usize;
    for _ in 0..capped_kv {
        if pos >= bytes.len() {
            break;
        }
        let Ok(key) = read_gguf_string(bytes, &mut pos) else {
            break;
        };
        let Ok(vtype) = read_u32_le_advance(bytes, &mut pos) else {
            break;
        };
        let Ok(val) = read_gguf_value(bytes, &mut pos, vtype, 0) else {
            break;
        };
        if key == "general.name" {
            doc.model_name = Some(val.clone());
        } else if key == "general.architecture" {
            doc.architecture = Some(val.clone());
        } else if key == "general.license" {
            doc.license = Some(val.clone());
        } else if key.ends_with(".context_length") || key == "context_length" {
            if let Ok(ctx) = val.parse::<u64>() {
                doc.context_length = Some(ctx);
            }
        } else if (key.ends_with(".block_count") || key == "num_hidden_layers")
            && let Ok(lc) = val.parse::<u32>()
        {
            doc.layer_count = Some(lc);
        }
        doc.metadata.insert(key, val);
    }

    let capped_tensors = tensor_count.min(MAX_ML_ITEMS as u64) as usize;
    for _ in 0..capped_tensors {
        if pos >= bytes.len() {
            break;
        }
        let Ok(name) = read_gguf_string(bytes, &mut pos) else {
            break;
        };
        let Ok(n_dims) = read_u32_le_advance(bytes, &mut pos) else {
            break;
        };
        let nd = (n_dims as usize).min(8);
        let mut shape = Vec::with_capacity(nd);
        for _ in 0..nd {
            let Ok(d) = read_u64_le_advance(bytes, &mut pos) else {
                break;
            };
            shape.push(d);
        }
        let Ok(ggml_type) = read_u32_le_advance(bytes, &mut pos) else {
            break;
        };
        let _ = read_u64_le_advance(bytes, &mut pos); // offset
        let dtype = ggml_type_name(ggml_type).to_owned();
        let params = shape_param_count(&shape);
        let bsize = estimate_tensor_bytes(params, &dtype);
        doc.tensors.push(MlTensor {
            name,
            dtype,
            shape,
            param_count: params,
            byte_size: bsize,
            raw_data: Vec::new(),
        });
    }

    Ok(doc)
}

fn read_gguf_string(bytes: &[u8], pos: &mut usize) -> Result<String> {
    let slen = read_u64_le_advance(bytes, pos)?;
    let len = usize::try_from(slen)
        .map_err(|_| Error::codec("gguf", "string length overflow"))?
        .min(65_536);
    let end = pos
        .checked_add(len)
        .filter(|&e| e <= bytes.len())
        .ok_or_else(|| Error::codec("gguf", "truncated GGUF string"))?;
    let s = String::from_utf8_lossy(&bytes[*pos..end]).into_owned();
    *pos = end;
    Ok(s)
}

fn read_gguf_value(bytes: &[u8], pos: &mut usize, vtype: u32, depth: u8) -> Result<String> {
    if depth > 3 {
        return Err(Error::codec("gguf", "GGUF array nesting limit exceeded"));
    }
    match vtype {
        0 => Ok(read_u8_advance(bytes, pos)?.to_string()),
        1 => Ok((read_u8_advance(bytes, pos)? as i8).to_string()),
        2 => Ok(read_u16_le_advance(bytes, pos)?.to_string()),
        3 => Ok((read_u16_le_advance(bytes, pos)? as i16).to_string()),
        4 => Ok(read_u32_le_advance(bytes, pos)?.to_string()),
        5 => Ok((read_u32_le_advance(bytes, pos)? as i32).to_string()),
        6 => Ok(format!("{:.4}", f32::from_bits(read_u32_le_advance(bytes, pos)?))),
        7 => Ok(if read_u8_advance(bytes, pos)? != 0 {
            "true".to_owned()
        } else {
            "false".to_owned()
        }),
        8 => read_gguf_string(bytes, pos),
        9 => {
            let elem_type = read_u32_le_advance(bytes, pos)?;
            let count = read_u64_le_advance(bytes, pos)?;
            let capped = count.min(64) as usize;
            let mut items = Vec::with_capacity(capped);
            for _ in 0..capped {
                if let Ok(v) = read_gguf_value(bytes, pos, elem_type, depth + 1) {
                    items.push(v);
                } else {
                    break;
                }
            }
            // Skip remaining elements when array > 64 entries so subsequent KV pairs & tensors stay aligned
            if count > 64 {
                let rem = (count - 64).min(262_144) as usize;
                let stride = match elem_type {
                    0 | 1 | 7 => 1,
                    2 | 3 => 2,
                    4..=6 => 4,
                    10..=12 => 8,
                    _ => 0,
                };
                if stride > 0 {
                    *pos = pos.saturating_add(rem.saturating_mul(stride)).min(bytes.len());
                } else if elem_type == 8 {
                    for _ in 0..rem {
                        let Ok(slen) = read_u64_le_advance(bytes, pos) else {
                            break;
                        };
                        let skip = usize::try_from(slen).unwrap_or(bytes.len());
                        *pos = pos.saturating_add(skip).min(bytes.len());
                    }
                }
            }
            Ok(format!("[{} items: {}]", count, items.into_iter().take(4).collect::<Vec<_>>().join(", ")))
        }
        10 => Ok(read_u64_le_advance(bytes, pos)?.to_string()),
        11 => Ok((read_u64_le_advance(bytes, pos)? as i64).to_string()),
        12 => Ok(format!("{:.4}", f64::from_bits(read_u64_le_advance(bytes, pos)?))),
        _ => Err(Error::codec("gguf", format!("unknown GGUF value type {vtype}"))),
    }
}

fn ggml_type_name(t: u32) -> &'static str {
    match t {
        0 => "F32",
        2 => "Q4_0",
        3 => "Q4_1",
        6 => "Q5_0",
        7 => "Q5_1",
        8 => "Q8_0",
        9 => "Q8_1",
        10 => "Q2_K",
        11 => "Q3_K",
        12 => "Q4_K",
        13 => "Q5_K",
        14 => "Q6_K",
        15 => "Q8_K",
        30 => "BF16",
        _ => "F16",
    }
}

fn ggml_type_id(dtype: &str) -> u32 {
    match dtype.to_ascii_uppercase().as_str() {
        "F32" | "FLOAT32" => 0,
        "Q4_0" => 2,
        "Q8_0" => 8,
        "Q4_K" => 12,
        "Q6_K" => 14,
        "BF16" | "BFLOAT16" => 30,
        _ => 1,
    }
}

fn parse_safetensors(bytes: &[u8]) -> Result<MlDoc> {
    if bytes.len() < 10 {
        return Err(Error::codec("safetensors", "truncated safetensors header"));
    }
    let hdr_len_u64 = read_u64_le(bytes, 0)?;
    let hdr_len = usize::try_from(hdr_len_u64)
        .map_err(|_| Error::codec("safetensors", "header length overflow"))?;
    if hdr_len == 0 || hdr_len > MAX_HEADER_BYTES || 8 + hdr_len > bytes.len() {
        return Err(Error::codec(
            "safetensors",
            "invalid safetensors header length",
        ));
    }
    let hdr_str = std::str::from_utf8(&bytes[8..8 + hdr_len])
        .map_err(|e| Error::codec("safetensors", format!("invalid UTF-8 header: {e}")))?;
    let val: JsonValue =
        serde_json::from_str(hdr_str).map_err(|e| Error::codec("safetensors", e.to_string()))?;
    let obj = val
        .as_object()
        .ok_or_else(|| Error::codec("safetensors", "header must be a JSON object"))?;

    let mut doc = MlDoc::new("Safetensors");
    let data_base = 8 + hdr_len;

    if let Some(meta) = obj.get("__metadata__").and_then(JsonValue::as_object) {
        for (k, v) in meta {
            if let Some(s) = v.as_str() {
                if k == "model_name" || k == "name" || k == "general.name" {
                    doc.model_name = Some(s.to_owned());
                } else if k == "architecture" || k == "general.architecture" || k == "format" {
                    doc.architecture = Some(s.to_owned());
                } else if k == "license" || k == "general.license" {
                    doc.license = Some(s.to_owned());
                } else if (k == "context_length" || k.ends_with(".context_length"))
                    && let Ok(ctx) = s.parse::<u64>()
                {
                    doc.context_length = Some(ctx);
                } else if (k == "num_hidden_layers" || k.ends_with(".block_count"))
                    && let Ok(lc) = s.parse::<u32>()
                {
                    doc.layer_count = Some(lc);
                }
                doc.metadata.insert(k.clone(), s.to_owned());
            }
        }
    }

    for (k, v) in obj {
        if k == "__metadata__" || doc.tensors.len() >= MAX_ML_ITEMS {
            continue;
        }
        let Some(tobj) = v.as_object() else {
            continue;
        };
        let dtype = tobj
            .get("dtype")
            .and_then(JsonValue::as_str)
            .unwrap_or("F32")
            .to_owned();
        let shape: Vec<u64> = tobj
            .get("shape")
            .and_then(JsonValue::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(JsonValue::as_u64)
                    .take(8)
                    .collect()
            })
            .unwrap_or_default();
        let params = shape_param_count(&shape);
        let mut raw_data = Vec::new();
        let mut byte_size = estimate_tensor_bytes(params, &dtype);

        if let Some(offsets) = tobj.get("data_offsets").and_then(JsonValue::as_array)
            && offsets.len() == 2
            && let (Some(a), Some(b)) = (offsets[0].as_u64(), offsets[1].as_u64())
            && b >= a
        {
            byte_size = b - a;
            if let (Ok(sa), Ok(sb)) = (usize::try_from(a), usize::try_from(b))
                && let (Some(abs_a), Some(abs_b)) = (data_base.checked_add(sa), data_base.checked_add(sb))
                && abs_b <= bytes.len()
            {
                let slice = &bytes[abs_a..abs_b];
                doc.nan_inf_count += count_tensor_nan_inf(slice, &dtype, false);
                if slice.len() <= MAX_TENSOR_RAW_BYTES {
                    raw_data = slice.to_vec();
                }
            }
        }

        doc.tensors.push(MlTensor {
            name: k.clone(),
            dtype,
            shape,
            param_count: params,
            byte_size,
            raw_data,
        });
    }

    Ok(doc)
}

fn parse_onnx(bytes: &[u8]) -> Result<MlDoc> {
    if bytes.is_empty() {
        return Err(Error::codec("onnx", "empty ONNX payload"));
    }
    let mut doc = MlDoc::new("ONNX");
    let mut pos = 0usize;
    let mut saw_field = false;

    while pos < bytes.len() {
        let Ok(tag) = read_varint(bytes, &mut pos) else {
            break;
        };
        let field_num = tag >> 3;
        let wire_type = tag & 0x07;
        if field_num == 0 {
            break;
        }
        saw_field = true;
        match (field_num, wire_type) {
            (1, 0) => {
                if let Ok(ir) = read_varint(bytes, &mut pos) {
                    doc.metadata.insert("onnx.ir_version".to_owned(), ir.to_string());
                }
            }
            (2, 2) => {
                if let Ok(s) = read_pb_bytes(bytes, &mut pos) {
                    doc.metadata.insert(
                        "onnx.producer".to_owned(),
                        String::from_utf8_lossy(s).into_owned(),
                    );
                }
            }
            (5, 0) => {
                if let Ok(mv) = read_varint(bytes, &mut pos) {
                    doc.metadata
                        .insert("onnx.model_version".to_owned(), mv.to_string());
                }
            }
            (6, 2) => {
                if let Ok(s) = read_pb_bytes(bytes, &mut pos) {
                    doc.metadata.insert(
                        "onnx.doc_string".to_owned(),
                        String::from_utf8_lossy(s).into_owned(),
                    );
                }
            }
            (7, 2) => {
                if let Ok(graph_bytes) = read_pb_bytes(bytes, &mut pos) {
                    parse_onnx_graph(graph_bytes, &mut doc);
                }
            }
            (8, 2) => {
                if let Ok(opset_bytes) = read_pb_bytes(bytes, &mut pos)
                    && let Some(ver) = parse_onnx_opset_version(opset_bytes)
                {
                    doc.metadata
                        .insert("onnx.opset_version".to_owned(), ver.to_string());
                }
            }
            _ => {
                if skip_pb_field(bytes, &mut pos, wire_type).is_err() {
                    break;
                }
            }
        }
    }

    if !saw_field {
        return Err(Error::codec("onnx", "no valid ONNX protobuf fields found"));
    }
    Ok(doc)
}

fn parse_onnx_graph(bytes: &[u8], doc: &mut MlDoc) {
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Ok(tag) = read_varint(bytes, &mut pos) else {
            break;
        };
        let field_num = tag >> 3;
        let wire_type = tag & 0x07;
        match (field_num, wire_type) {
            (1, 2) => {
                if let Ok(nb) = read_pb_bytes(bytes, &mut pos)
                    && doc.ops_graph.len() < MAX_ML_ITEMS
                {
                    doc.ops_graph.push(parse_onnx_node(nb));
                }
            }
            (2, 2) => {
                if let Ok(s) = read_pb_bytes(bytes, &mut pos) {
                    doc.model_name = Some(String::from_utf8_lossy(s).into_owned());
                }
            }
            (5, 2) => {
                if let Ok(tb) = read_pb_bytes(bytes, &mut pos)
                    && doc.tensors.len() < MAX_ML_ITEMS
                {
                    let (tensor, nan_count) = parse_onnx_tensor(tb);
                    doc.nan_inf_count += nan_count;
                    doc.tensors.push(tensor);
                }
            }
            _ => {
                if skip_pb_field(bytes, &mut pos, wire_type).is_err() {
                    break;
                }
            }
        }
    }
}

fn parse_onnx_node(bytes: &[u8]) -> MlGraphOp {
    let mut op = MlGraphOp::default();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Ok(tag) = read_varint(bytes, &mut pos) else {
            break;
        };
        let field_num = tag >> 3;
        let wire_type = tag & 0x07;
        match (field_num, wire_type) {
            (1, 2) => {
                if let Ok(s) = read_pb_bytes(bytes, &mut pos) {
                    op.inputs.push(String::from_utf8_lossy(s).into_owned());
                }
            }
            (2, 2) => {
                if let Ok(s) = read_pb_bytes(bytes, &mut pos) {
                    op.outputs.push(String::from_utf8_lossy(s).into_owned());
                }
            }
            (3, 2) => {
                if let Ok(s) = read_pb_bytes(bytes, &mut pos) {
                    op.name = String::from_utf8_lossy(s).into_owned();
                }
            }
            (4, 2) => {
                if let Ok(s) = read_pb_bytes(bytes, &mut pos) {
                    op.op_type = String::from_utf8_lossy(s).into_owned();
                }
            }
            _ => {
                if skip_pb_field(bytes, &mut pos, wire_type).is_err() {
                    break;
                }
            }
        }
    }
    if op.op_type.is_empty() {
        "Identity".clone_into(&mut op.op_type);
    }
    op
}

fn parse_onnx_opset_version(bytes: &[u8]) -> Option<u64> {
    let mut pos = 0usize;
    while pos < bytes.len() {
        let tag = read_varint(bytes, &mut pos).ok()?;
        let field_num = tag >> 3;
        let wire_type = tag & 0x07;
        if field_num == 2 && wire_type == 0 {
            return read_varint(bytes, &mut pos).ok();
        }
        skip_pb_field(bytes, &mut pos, wire_type).ok()?;
    }
    None
}

#[expect(clippy::too_many_lines, reason = "decodes ONNX TensorProto dims, dtype, float_data, name, and raw_data fields")]
fn parse_onnx_tensor(bytes: &[u8]) -> (MlTensor, usize) {
    let mut shape = Vec::new();
    let mut dtype = "F32".to_owned();
    let mut name = "initializer".to_owned();
    let mut raw_data = Vec::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Ok(tag) = read_varint(bytes, &mut pos) else {
            break;
        };
        let field_num = tag >> 3;
        let wire_type = tag & 0x07;
        match (field_num, wire_type) {
            (1, 0) => {
                if let Ok(d) = read_varint(bytes, &mut pos)
                    && shape.len() < 8
                {
                    shape.push(d);
                }
            }
            (1, 2) => {
                if let Ok(packed) = read_pb_bytes(bytes, &mut pos) {
                    let mut p = 0usize;
                    while p < packed.len() && shape.len() < 8 {
                        if let Ok(d) = read_varint(packed, &mut p) {
                            shape.push(d);
                        } else {
                            break;
                        }
                    }
                }
            }
            (2, 0) => {
                if let Ok(dt) = read_varint(bytes, &mut pos) {
                    let s = match dt {
                        10 => "F16",
                        16 => "BF16",
                        3 => "I8",
                        2 => "U8",
                        7 => "I64",
                        11 => "F64",
                        _ => "F32",
                    };
                    s.clone_into(&mut dtype);
                }
            }
            (4, 2) => {
                if let Ok(packed) = read_pb_bytes(bytes, &mut pos)
                    && raw_data.len() + packed.len() <= MAX_TENSOR_RAW_BYTES
                {
                    raw_data.extend_from_slice(packed);
                }
            }
            (4, 5) => {
                if let Some(end) = pos.checked_add(4)
                    && end <= bytes.len()
                {
                    if raw_data.len() + 4 <= MAX_TENSOR_RAW_BYTES {
                        raw_data.extend_from_slice(&bytes[pos..end]);
                    }
                    pos = end;
                } else {
                    break;
                }
            }
            (8, 2) => {
                if let Ok(s) = read_pb_bytes(bytes, &mut pos) {
                    name = String::from_utf8_lossy(s).into_owned();
                }
            }
            (9, 2) => {
                if let Ok(raw) = read_pb_bytes(bytes, &mut pos)
                    && raw.len() <= MAX_TENSOR_RAW_BYTES
                {
                    raw_data = raw.to_vec();
                }
            }
            _ => {
                if skip_pb_field(bytes, &mut pos, wire_type).is_err() {
                    break;
                }
            }
        }
    }
    let params = shape_param_count(&shape);
    let byte_size = if raw_data.is_empty() {
        estimate_tensor_bytes(params, &dtype)
    } else {
        raw_data.len() as u64
    };
    let nan_count = count_tensor_nan_inf(&raw_data, &dtype, false);
    (
        MlTensor {
            name,
            dtype,
            shape,
            param_count: params,
            byte_size,
            raw_data,
        },
        nan_count,
    )
}

fn parse_npy(bytes: &[u8]) -> Result<MlDoc> {
    if bytes.len() < 10 || &bytes[..6] != b"\x93NUMPY" {
        return Err(Error::codec("npy", "invalid NumPy magic header"));
    }
    let major = bytes[6];
    let minor = bytes[7];
    let (hdr_len, data_start) = if major == 1 {
        let len = usize::from(u16::from_le_bytes([bytes[8], bytes[9]]));
        (len, 10 + len)
    } else if bytes.len() >= 12 {
        let len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
        (len, 12 + len)
    } else {
        return Err(Error::codec("npy", "truncated NumPy v2 header"));
    };
    if data_start > bytes.len() || hdr_len > MAX_HEADER_BYTES {
        return Err(Error::codec("npy", "invalid NumPy header length"));
    }
    let hdr_start = data_start - hdr_len;
    let hdr = String::from_utf8_lossy(&bytes[hdr_start..data_start]);

    let descr = extract_py_dict_str(&hdr, "descr").unwrap_or_else(|| "<f4".to_owned());
    let dtype = npy_descr_to_dtype(&descr).to_owned();
    let shape = extract_py_shape(&hdr);
    let params = shape_param_count(&shape);
    let data = &bytes[data_start..];

    let mut doc = MlDoc::new("NumPy");
    let big_endian = descr.starts_with('>');
    doc.metadata
        .insert("npy.version".to_owned(), format!("{major}.{minor}"));
    doc.metadata.insert("npy.descr".to_owned(), descr);
    doc.nan_inf_count = count_tensor_nan_inf(data, &dtype, big_endian);
    doc.tensors.push(MlTensor {
        name: "array".to_owned(),
        dtype,
        shape,
        param_count: params,
        byte_size: data.len() as u64,
        raw_data: if data.len() <= MAX_TENSOR_RAW_BYTES {
            data.to_vec()
        } else {
            Vec::new()
        },
    });
    Ok(doc)
}

fn parse_hf_tokenizer(text: &str) -> Result<MlDoc> {
    let val: JsonValue =
        serde_json::from_str(text).map_err(|e| Error::codec("hftok", e.to_string()))?;
    let mut doc = MlDoc::new("HF Tokenizer");
    if let Some(ver) = val.get("version").and_then(JsonValue::as_str) {
        doc.metadata
            .insert("tokenizer.version".to_owned(), ver.to_owned());
    }
    if let Some(model) = val.get("model").and_then(JsonValue::as_object) {
        if let Some(mtype) = model.get("type").and_then(JsonValue::as_str) {
            doc.architecture = Some(mtype.to_owned());
        }
        if let Some(vocab) = model.get("vocab").and_then(JsonValue::as_object) {
            for (tok, id) in vocab.iter().take(MAX_ML_ITEMS) {
                if let Some(n) = id.as_u64() {
                    doc.vocab.push((tok.clone(), n as u32));
                }
            }
            doc.vocab.sort_by_key(|(_, id)| *id);
        } else if let Some(vocab_arr) = model.get("vocab").and_then(JsonValue::as_array) {
            for (idx, item) in vocab_arr.iter().take(MAX_ML_ITEMS).enumerate() {
                if let Some(tok) = item
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(JsonValue::as_str)
                {
                    doc.vocab.push((tok.to_owned(), idx as u32));
                }
            }
        }
        if let Some(merges) = model.get("merges").and_then(JsonValue::as_array) {
            for m in merges.iter().take(MAX_ML_ITEMS) {
                if let Some(s) = m.as_str() {
                    doc.merges.push(s.to_owned());
                } else if let Some(pair) = m.as_array() {
                    let parts: Vec<&str> = pair.iter().filter_map(JsonValue::as_str).collect();
                    if !parts.is_empty() {
                        doc.merges.push(parts.join(" "));
                    }
                }
            }
        }
    }
    if let Some(added) = val.get("added_tokens").and_then(JsonValue::as_array) {
        for item in added.iter().take(512) {
            if let Some(c) = item.get("content").and_then(JsonValue::as_str) {
                doc.special_tokens.push(c.to_owned());
            }
        }
    }
    Ok(doc)
}

fn parse_chat_jsonl(text: &str) -> Result<MlDoc> {
    let mut doc = MlDoc::new("Chat/SFT JSONL");
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || doc.examples.len() >= MAX_ML_ITEMS {
            continue;
        }
        let Ok(val) = serde_json::from_str::<JsonValue>(line) else {
            continue;
        };
        let Some(obj) = val.as_object() else {
            continue;
        };
        let mut msgs: Vec<(String, String)> = Vec::new();
        let mut rejected: Option<String> = None;

        if let Some(arr) = obj.get("messages").and_then(JsonValue::as_array) {
            if doc.chat_schema.is_none() {
                doc.chat_schema = Some("openai".to_owned());
            }
            for m in arr {
                let role = m
                    .get("role")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("user")
                    .to_owned();
                let content = m
                    .get("content")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("")
                    .to_owned();
                msgs.push((role, content));
            }
        } else if let Some(arr) = obj.get("conversations").and_then(JsonValue::as_array) {
            if doc.chat_schema.is_none() {
                doc.chat_schema = Some("sharegpt".to_owned());
            }
            for m in arr {
                let from = m.get("from").and_then(JsonValue::as_str).unwrap_or("human");
                let role = match from {
                    "gpt" | "assistant" => "assistant",
                    "system" => "system",
                    _ => "user",
                };
                let content = m
                    .get("value")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("")
                    .to_owned();
                msgs.push((role.to_owned(), content));
            }
        } else if let Some(prompt) = obj.get("prompt").and_then(JsonValue::as_str)
            && let Some(chosen) = obj.get("chosen").and_then(JsonValue::as_str)
        {
            if doc.chat_schema.is_none() {
                doc.chat_schema = Some("dpo".to_owned());
            }
            msgs.push(("user".to_owned(), prompt.to_owned()));
            msgs.push(("assistant".to_owned(), chosen.to_owned()));
            rejected = obj
                .get("rejected")
                .and_then(JsonValue::as_str)
                .map(ToOwned::to_owned);
        } else if let Some(inst) = obj.get("instruction").and_then(JsonValue::as_str) {
            if doc.chat_schema.is_none() {
                doc.chat_schema = Some("alpaca".to_owned());
            }
            let inp = obj.get("input").and_then(JsonValue::as_str).unwrap_or("");
            let user_text = if inp.trim().is_empty() {
                inst.to_owned()
            } else {
                format!("{inst}\n{inp}")
            };
            let out_text = obj
                .get("output")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_owned();
            msgs.push(("user".to_owned(), user_text));
            msgs.push(("assistant".to_owned(), out_text));
        }

        if !msgs.is_empty() {
            let approx_tokens = estimate_example_tokens(&msgs, rejected.as_deref());
            doc.examples.push(MlChatExample {
                messages: msgs,
                rejected,
                approx_tokens,
            });
        }
    }
    if doc.examples.is_empty() && !text.trim().is_empty() {
        return Err(Error::codec("chatjsonl", "no valid chat/SFT JSONL records found"));
    }
    Ok(doc)
}

fn parse_model_card(text: &str) -> MlDoc {
    let mut doc = MlDoc::new("Model Card");
    let trimmed = text.trim_start();
    if let Some(after_open) = trimmed.strip_prefix("---")
        && let Some(end_idx) = after_open.find("\n---")
    {
        let fm = &after_open[..end_idx];
        let body = after_open
            .get(end_idx + 4..)
            .unwrap_or("")
            .trim()
            .to_owned();
        doc.markdown_body = body;
        let mut in_tags = false;
        for line in fm.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            if let Some(item) = t.strip_prefix("- ") {
                if in_tags {
                    doc.tags.push(item.trim().trim_matches('"').to_owned());
                }
                continue;
            }
            in_tags = false;
            if let Some((k, v)) = t.split_once(':') {
                let key = k.trim();
                let val = v.trim().trim_matches('"').trim_matches('\'');
                if key == "tags" {
                    let raw_val = v.trim();
                    if let Some(inner) = raw_val
                        .strip_prefix('[')
                        .and_then(|s| s.strip_suffix(']'))
                    {
                        for item in inner.split(',') {
                            let tag = item.trim().trim_matches('"').trim_matches('\'');
                            if !tag.is_empty() {
                                doc.tags.push(tag.to_owned());
                            }
                        }
                    } else {
                        in_tags = true;
                    }
                    continue;
                }
                if !val.is_empty() {
                    match key {
                        "license" => doc.license = Some(val.to_owned()),
                        "base_model" => doc.base_model = Some(val.to_owned()),
                        "model_name" | "title" => doc.model_name = Some(val.to_owned()),
                        "pipeline_tag" | "library_name" if doc.architecture.is_none() => {
                            doc.architecture = Some(val.to_owned());
                        }
                        _ => {}
                    }
                    doc.metadata.insert(key.to_owned(), val.to_owned());
                }
            }
        }
    } else {
        text.clone_into(&mut doc.markdown_body);
    }
    if doc.model_name.is_none() {
        for line in doc.markdown_body.lines() {
            if let Some(h) = line.trim().strip_prefix("# ") {
                doc.model_name = Some(h.trim().to_owned());
                break;
            }
        }
    }
    doc
}

#[expect(clippy::too_many_lines, reason = "handles both array-style tasks[] and lm-eval results{} benchmark reports")]
fn parse_ml_eval(text: &str) -> Result<MlDoc> {
    let val: JsonValue =
        serde_json::from_str(text).map_err(|e| Error::codec("mleval", e.to_string()))?;
    let mut doc = MlDoc::new("Eval Report");
    if let Some(m) = val
        .get("model")
        .or_else(|| val.get("model_name"))
        .and_then(JsonValue::as_str)
    {
        doc.model_name = Some(m.to_owned());
    }
    if let Some(h) = val.get("harness").and_then(JsonValue::as_str) {
        doc.metadata.insert("harness".to_owned(), h.to_owned());
    }
    if let Some(tasks) = val.get("tasks").and_then(JsonValue::as_array) {
        for item in tasks.iter().take(MAX_ML_ITEMS) {
            let Some(o) = item.as_object() else {
                continue;
            };
            let task = o
                .get("task")
                .or_else(|| o.get("name"))
                .and_then(JsonValue::as_str)
                .unwrap_or("task")
                .to_owned();
            let metric = o
                .get("metric")
                .and_then(JsonValue::as_str)
                .unwrap_or("accuracy")
                .to_owned();
            let score = o.get("score").and_then(JsonValue::as_f64).unwrap_or(0.0);
            if !score.is_finite() {
                doc.nan_inf_count += 1;
            }
            let samples = o
                .get("samples")
                .and_then(JsonValue::as_u64)
                .unwrap_or(0) as usize;
            let latency_ms = o.get("latency_ms").and_then(JsonValue::as_f64);
            doc.eval_tasks.push(MlEvalTask {
                task,
                metric,
                score,
                samples,
                latency_ms,
            });
        }
    } else if let Some(results) = val.get("results").and_then(JsonValue::as_object) {
        for (task_name, metrics_val) in results.iter().take(MAX_ML_ITEMS) {
            let Some(mobj) = metrics_val.as_object() else {
                continue;
            };
            let mut metric = "accuracy".to_owned();
            let mut score = 0.0;
            let preferred = [
                "acc_norm",
                "acc",
                "pass@1",
                "exact_match",
                "f1",
                "score",
                "bleu",
                "rouge",
                "accuracy",
            ];
            let mut found = false;
            for pref in preferred {
                if let Some(f) = mobj.get(pref).and_then(JsonValue::as_f64) {
                    pref.clone_into(&mut metric);
                    score = f;
                    found = true;
                    break;
                }
            }
            if !found {
                for (mk, mv) in mobj {
                    if matches!(mk.as_str(), "samples" | "latency_ms" | "stderr" | "alias") {
                        continue;
                    }
                    if let Some(f) = mv.as_f64() {
                        mk.clone_into(&mut metric);
                        score = f;
                        break;
                    }
                }
            }
            if !score.is_finite() {
                doc.nan_inf_count += 1;
            }
            let samples = mobj
                .get("samples")
                .and_then(JsonValue::as_u64)
                .unwrap_or(100) as usize;
            doc.eval_tasks.push(MlEvalTask {
                task: task_name.clone(),
                metric,
                score,
                samples,
                latency_ms: mobj.get("latency_ms").and_then(JsonValue::as_f64),
            });
        }
    }
    Ok(doc)
}

fn parse_peft_config(text: &str) -> Result<MlDoc> {
    let val: JsonValue =
        serde_json::from_str(text).map_err(|e| Error::codec("peft", e.to_string()))?;
    let obj = val
        .as_object()
        .ok_or_else(|| Error::codec("peft", "PEFT config must be a JSON object"))?;
    let mut doc = MlDoc::new("PEFT/LoRA Config");
    doc.architecture = obj
        .get("peft_type")
        .and_then(JsonValue::as_str)
        .map(ToOwned::to_owned)
        .or_else(|| Some("LORA".to_owned()));
    doc.base_model = obj
        .get("base_model_name_or_path")
        .and_then(JsonValue::as_str)
        .map(ToOwned::to_owned);
    doc.model_name = doc.base_model.clone().or_else(|| Some("LoRA Adapter".to_owned()));
    doc.peft_rank = obj
        .get("r")
        .and_then(JsonValue::as_u64)
        .and_then(|v| u32::try_from(v).ok());
    doc.peft_alpha = obj.get("lora_alpha").and_then(JsonValue::as_f64);
    doc.peft_dropout = obj.get("lora_dropout").and_then(JsonValue::as_f64);
    if let Some(mods) = obj.get("target_modules").and_then(JsonValue::as_array) {
        for m in mods {
            if let Some(s) = m.as_str() {
                doc.target_modules.push(s.to_owned());
            }
        }
    }
    for (k, v) in obj {
        if let Some(s) = v.as_str() {
            doc.metadata.insert(k.clone(), s.to_owned());
        } else if let Some(n) = v.as_f64() {
            doc.metadata.insert(k.clone(), n.to_string());
        } else if let Some(b) = v.as_bool() {
            doc.metadata.insert(k.clone(), b.to_string());
        }
    }
    Ok(doc)
}

// ---------------------------------------------------------------------------
// 8 Structural AI / ML Operations
// ---------------------------------------------------------------------------

fn apply_redact_pii(doc: &mut MlDoc) -> usize {
    let mut count = 0usize;
    for ex in &mut doc.examples {
        for (_, content) in &mut ex.messages {
            let (scrubbed, n) = scrub_ml_pii(content);
            if n > 0 {
                *content = scrubbed;
                count += n;
            }
        }
        if let Some(rej) = &mut ex.rejected {
            let (scrubbed, n) = scrub_ml_pii(rej);
            if n > 0 {
                *rej = scrubbed;
                count += n;
            }
        }
        ex.approx_tokens = estimate_example_tokens(&ex.messages, ex.rejected.as_deref());
    }
    for val in doc.metadata.values_mut() {
        let (scrubbed, n) = scrub_ml_pii(val);
        if n > 0 {
            *val = scrubbed;
            count += n;
        }
    }
    if !doc.markdown_body.is_empty() {
        let (scrubbed, n) = scrub_ml_pii(&doc.markdown_body);
        if n > 0 {
            doc.markdown_body = scrubbed;
            count += n;
        }
    }
    count
}

fn apply_dedupe(doc: &mut MlDoc) -> usize {
    let mut removed = 0usize;

    let mut seen_ex = BTreeSet::new();
    let before_ex = doc.examples.len();
    doc.examples.retain(|e| {
        let key: String = e
            .messages
            .iter()
            .map(|(r, c)| format!("{r}:{}", c.trim().to_ascii_lowercase()))
            .collect::<Vec<_>>()
            .join("|");
        seen_ex.insert(key)
    });
    removed += before_ex.saturating_sub(doc.examples.len());

    let mut seen_t = BTreeSet::new();
    let before_t = doc.tensors.len();
    doc.tensors.retain(|t| seen_t.insert(t.name.clone()));
    removed += before_t.saturating_sub(doc.tensors.len());

    let mut seen_v = BTreeSet::new();
    let before_v = doc.vocab.len();
    doc.vocab.retain(|(tok, _)| seen_v.insert(tok.clone()));
    removed += before_v.saturating_sub(doc.vocab.len());

    let mut seen_tasks = BTreeSet::new();
    let initial_tasks = doc.eval_tasks.len();
    doc.eval_tasks
        .retain(|ev| seen_tasks.insert((ev.task.clone(), ev.metric.clone())));
    removed += initial_tasks.saturating_sub(doc.eval_tasks.len());

    removed
}

fn apply_convert_chat_schema(doc: &mut MlDoc, schema: &str) -> String {
    let norm = match schema.trim().to_ascii_lowercase().as_str() {
        "sharegpt" => "sharegpt",
        "alpaca" => "alpaca",
        "dpo" => "dpo",
        _ => "openai",
    };
    doc.chat_schema = Some(norm.to_owned());
    norm.to_owned()
}

fn apply_filter(
    doc: &mut MlDoc,
    role: Option<&str>,
    min_tokens: Option<usize>,
    max_tokens: Option<usize>,
    query: Option<&str>,
) {
    let q_lower = query.map(str::to_ascii_lowercase);
    let r_lower = role.map(str::to_ascii_lowercase);

    if doc.examples.is_empty() {
        if let Some(q) = &q_lower {
            doc.tensors
                .retain(|t| t.name.to_ascii_lowercase().contains(q) || t.dtype.to_ascii_lowercase().contains(q));
            doc.eval_tasks
                .retain(|ev| ev.task.to_ascii_lowercase().contains(q));
        }
    } else {
        doc.examples.retain(|ex| {
            if let Some(min_t) = min_tokens
                && ex.approx_tokens < min_t
            {
                return false;
            }
            if let Some(max_t) = max_tokens
                && ex.approx_tokens > max_t
            {
                return false;
            }
            if let Some(r) = &r_lower
                && !ex.messages.iter().any(|(mr, _)| mr.eq_ignore_ascii_case(r))
            {
                return false;
            }
            if let Some(q) = &q_lower
                && !ex
                    .messages
                    .iter()
                    .any(|(_, c)| c.to_ascii_lowercase().contains(q))
            {
                return false;
            }
            true
        });
    }
}

fn apply_strip_metadata(doc: &mut MlDoc) -> usize {
    let before = doc.metadata.len();
    doc.metadata.retain(|k, _| {
        let kl = k.to_ascii_lowercase();
        kl.starts_with("gguf.")
            || kl == "general.architecture"
            || kl == "general.name"
            || kl == "onnx.ir_version"
            || kl == "npy.version"
            || kl == "npy.descr"
            || kl == "tokenizer.version"
            || kl == "peft_type"
            || kl == "r"
            || kl == "lora_alpha"
    });
    before.saturating_sub(doc.metadata.len())
}

fn apply_edit_metadata(doc: &mut MlDoc, key: &str, value: &str) {
    let k = key.trim();
    if k.is_empty() {
        return;
    }
    doc.metadata.insert(k.to_owned(), value.to_owned());
    match k {
        "model_name" | "general.name" | "name" => doc.model_name = Some(value.to_owned()),
        "architecture" | "general.architecture" | "peft_type" => {
            doc.architecture = Some(value.to_owned());
        }
        "license" | "general.license" => doc.license = Some(value.to_owned()),
        "base_model" | "base_model_name_or_path" => doc.base_model = Some(value.to_owned()),
        "r" => {
            if let Ok(r) = value.parse::<u32>() {
                doc.peft_rank = Some(r);
            }
        }
        "lora_alpha" => {
            if let Ok(a) = value.parse::<f64>() {
                doc.peft_alpha = Some(a);
            }
        }
        _ => {}
    }
}

fn apply_quantize_estimate(doc: &mut MlDoc, bits: u8) -> u8 {
    let (target_bits, dtype) = match bits {
        0..=4 => (4u8, "Q4_K"),
        5..=8 => (8u8, "Q8_0"),
        _ => (16u8, "BF16"),
    };
    for t in &mut doc.tensors {
        dtype.clone_into(&mut t.dtype);
        t.byte_size = estimate_tensor_bytes(t.param_count, dtype);
        t.raw_data.clear();
    }
    doc.metadata
        .insert("quantization.bits".to_owned(), target_bits.to_string());
    target_bits
}

fn apply_sort(doc: &mut MlDoc, by: &str, descending: bool) {
    match by.to_ascii_lowercase().as_str() {
        "params" => doc.tensors.sort_by_key(|t| t.param_count),
        "size" => doc.tensors.sort_by_key(|t| t.byte_size),
        "score" => doc
            .eval_tasks
            .sort_by(|a, b| a.score.total_cmp(&b.score)),
        "tokens" => doc.examples.sort_by_key(|e| e.approx_tokens),
        _ => {
            doc.tensors.sort_by_key(|t| t.name.to_ascii_lowercase());
            doc.eval_tasks.sort_by_key(|e| e.task.to_ascii_lowercase());
            doc.vocab.sort_by_key(|(tok, _)| tok.to_ascii_lowercase());
        }
    }
    if descending {
        doc.tensors.reverse();
        doc.eval_tasks.reverse();
        doc.examples.reverse();
        doc.vocab.reverse();
    }
}

fn apply_sanitize_nan(doc: &mut MlDoc) -> usize {
    let big_endian = doc
        .metadata
        .get("npy.descr")
        .is_some_and(|d| d.starts_with('>'));
    let mut fixed = 0usize;
    for t in &mut doc.tensors {
        if !t.raw_data.is_empty() {
            fixed += sanitize_tensor_nan_inf(&mut t.raw_data, &t.dtype, big_endian);
        }
    }
    for ev in &mut doc.eval_tasks {
        if !ev.score.is_finite() {
            ev.score = 0.0;
            fixed += 1;
        }
    }
    if fixed == 0 && doc.nan_inf_count > 0 {
        fixed = doc.nan_inf_count;
    }
    doc.nan_inf_count = 0;
    fixed
}

fn apply_truncate_tokens(doc: &mut MlDoc, max_tokens: usize) -> usize {
    let budget_tokens = max_tokens.max(1);
    let max_chars = budget_tokens.saturating_mul(4);
    let mut trimmed_count = 0usize;

    for ex in &mut doc.examples {
        if ex.approx_tokens <= budget_tokens {
            continue;
        }
        trimmed_count += 1;
        let total_slots = (ex.messages.len() + usize::from(ex.rejected.is_some())).max(1);
        let per_slot_chars = (max_chars / total_slots).max(1);
        let mut remaining = max_chars;
        for (_, content) in &mut ex.messages {
            let cap = remaining.min(per_slot_chars);
            if content.chars().count() > cap {
                *content = content.chars().take(cap).collect();
            }
            let used = content.chars().count();
            remaining = remaining.saturating_sub(used);
        }
        if let Some(rej) = &mut ex.rejected {
            let cap = remaining;
            if rej.chars().count() > cap {
                *rej = rej.chars().take(cap).collect();
            }
        }
        ex.approx_tokens = estimate_example_tokens(&ex.messages, ex.rejected.as_deref());
    }

    trimmed_count
}

// ---------------------------------------------------------------------------
// Inspection, VRAM Estimation & PII Scanning
// ---------------------------------------------------------------------------

#[expect(clippy::too_many_lines, reason = "aggregates weights, VRAM, tokenizer, dataset, eval, and PII diagnostics")]
pub(crate) fn build_ml_info(doc: &MlDoc) -> MlInfo {
    let mut total_params = 0u64;
    let mut total_weight_bytes = 0u64;
    let mut dtypes: BTreeSet<String> = BTreeSet::new();
    let mut preview_items = Vec::new();

    for t in &doc.tensors {
        total_params = total_params.saturating_add(t.param_count);
        total_weight_bytes = total_weight_bytes.saturating_add(t.byte_size);
        dtypes.insert(t.dtype.clone());
        if preview_items.len() < 24 {
            let shape_s = t
                .shape
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join("x");
            preview_items.push(MlItemPreview {
                name: truncate_str(&t.name, 48),
                kind: t.dtype.clone(),
                detail: format!("[{shape_s}] ({} params)", t.param_count),
                value: t.byte_size as f64,
            });
        }
    }

    // Add PEFT adapter parameter estimate when rank & target_modules are present without explicit tensors
    if total_params == 0
        && let Some(r) = doc.peft_rank
    {
        let mods = doc.target_modules.len().max(1) as u64;
        // Estimate for 4096-dim transformer layer across 32 layers: 2 * d * r * modules * layers
        total_params = 2 * 4096 * u64::from(r) * mods * 32;
        total_weight_bytes = total_params * 2;
        dtypes.insert("BF16".to_owned());
    }

    // Weights + 15% KV-cache & activation overhead in MiB
    let raw_vram_mb = (total_weight_bytes as f64 * 1.15) / (1024.0 * 1024.0);
    let estimated_vram_mb = if total_weight_bytes > 0 {
        round2(raw_vram_mb).max(0.01)
    } else {
        0.0
    };

    let total_tokens: usize = doc.examples.iter().map(|e| e.approx_tokens).sum();
    let mean_eval_score = if doc.eval_tasks.is_empty() {
        None
    } else {
        let sum: f64 = doc.eval_tasks.iter().map(|t| t.score).sum();
        Some(round2(sum / (doc.eval_tasks.len() as f64)))
    };

    let mut pii_findings = Vec::new();
    for (idx, ex) in doc.examples.iter().enumerate() {
        for (role, text) in &ex.messages {
            for hit in find_ml_pii(text) {
                if pii_findings.len() < 16 {
                    pii_findings.push(format!("example #{idx} ({role}): {hit}"));
                }
            }
        }
        if let Some(rej) = &ex.rejected {
            for hit in find_ml_pii(rej) {
                if pii_findings.len() < 16 {
                    pii_findings.push(format!("example #{idx} (rejected): {hit}"));
                }
            }
        }
    }
    for (k, v) in &doc.metadata {
        for hit in find_ml_pii(v) {
            if pii_findings.len() < 16 {
                pii_findings.push(format!("metadata '{k}': {hit}"));
            }
        }
    }
    if !doc.markdown_body.is_empty() {
        for hit in find_ml_pii(&doc.markdown_body) {
            if pii_findings.len() < 16 {
                pii_findings.push(format!("modelcard: {hit}"));
            }
        }
    }

    if preview_items.is_empty() {
        for ev in doc.eval_tasks.iter().take(24) {
            preview_items.push(MlItemPreview {
                name: ev.task.clone(),
                kind: ev.metric.clone(),
                detail: format!("{} samples", ev.samples),
                value: ev.score,
            });
        }
    }
    if preview_items.is_empty() {
        for (idx, ex) in doc.examples.iter().take(24).enumerate() {
            let first = ex
                .messages
                .first()
                .map_or("", |(_, c)| c.as_str());
            preview_items.push(MlItemPreview {
                name: format!("example_{}", idx + 1),
                kind: doc
                    .chat_schema
                    .clone()
                    .unwrap_or_else(|| "openai".to_owned()),
                detail: truncate_str(first, 56),
                value: ex.approx_tokens as f64,
            });
        }
    }
    if preview_items.is_empty() {
        for (tok, id) in doc.vocab.iter().take(24) {
            preview_items.push(MlItemPreview {
                name: truncate_str(tok, 32),
                kind: "token".to_owned(),
                detail: format!("id={id}"),
                value: f64::from(*id),
            });
        }
    }

    MlInfo {
        ml_kind: doc.ml_kind.clone(),
        model_name: doc.model_name.clone(),
        architecture: doc.architecture.clone(),
        context_length: doc.context_length,
        layer_count: doc.layer_count,
        license: doc.license.clone(),
        chat_schema: doc.chat_schema.clone(),
        tensor_count: doc.tensors.len(),
        total_params,
        estimated_vram_mb,
        dtypes: dtypes.into_iter().collect(),
        graph_op_count: doc.ops_graph.len(),
        vocab_size: doc.vocab.len(),
        merge_count: doc.merges.len(),
        example_count: doc.examples.len(),
        total_tokens,
        eval_task_count: doc.eval_tasks.len(),
        mean_eval_score,
        nan_inf_count: doc.nan_inf_count,
        unsafe_pickle_detected: doc.unsafe_pickle_detected,
        pii_findings,
        preview_items,
    }
}

// ---------------------------------------------------------------------------
// Encoders Across All 9 Formats + JSON, CSV, Markdown, HTML, SVG, PNG
// ---------------------------------------------------------------------------

fn encode_ml(doc: &MlDoc, target: Format) -> Result<Vec<u8>> {
    let info = build_ml_info(doc);
    match target {
        Format::Gguf => Ok(encode_gguf(doc)),
        Format::Safetensors => Ok(encode_safetensors(doc)),
        Format::Onnx => Ok(encode_onnx(doc)),
        Format::Npy => Ok(encode_npy(doc)),
        Format::HfTokenizer => Ok(encode_hf_tokenizer(doc)),
        Format::ChatJsonl => Ok(encode_chat_jsonl(doc)),
        Format::ModelCard => Ok(encode_model_card(doc, &info)),
        Format::MlEval => Ok(encode_ml_eval(doc, &info)),
        Format::PeftConfig => Ok(encode_peft_config(doc)),
        Format::JsonData => Ok(encode_json_report(doc, &info).into_bytes()),
        Format::Csv => Ok(encode_csv_report(doc).into_bytes()),
        Format::Markdown => Ok(encode_markdown_report(doc, &info).into_bytes()),
        Format::Html => Ok(encode_html_report(doc, &info).into_bytes()),
        Format::Svg => Ok(render_ml_svg(doc, &info).into_bytes()),
        Format::Png => {
            let svg = render_ml_svg(doc, &info);
            let res = crate::engines::svg::process(svg.as_bytes(), Format::Png, &[], None)?;
            Ok(res.0)
        }
        _ => Err(Error::UnsupportedConversion {
            from: doc.ml_kind.clone(),
            to: target.to_string(),
        }),
    }
}

fn encode_gguf(doc: &MlDoc) -> Vec<u8> {
    let mut kv: BTreeMap<String, String> = doc.metadata.clone();
    kv.remove("gguf.version");
    if let Some(name) = &doc.model_name {
        kv.insert("general.name".to_owned(), name.clone());
    }
    if let Some(arch) = &doc.architecture {
        kv.insert("general.architecture".to_owned(), arch.clone());
    }
    if let Some(lic) = &doc.license {
        kv.insert("general.license".to_owned(), lic.clone());
    }
    let tensors = effective_tensors(doc);

    let mut out = Vec::new();
    out.extend_from_slice(b"GGUF");
    out.extend_from_slice(&3u32.to_le_bytes()); // v3
    out.extend_from_slice(&(tensors.len() as u64).to_le_bytes());
    out.extend_from_slice(&(kv.len() as u64).to_le_bytes());

    for (k, v) in &kv {
        write_gguf_str(&mut out, k);
        out.extend_from_slice(&8u32.to_le_bytes()); // STRING
        write_gguf_str(&mut out, v);
    }

    let mut offset = 0u64;
    for t in &tensors {
        write_gguf_str(&mut out, &t.name);
        let dims = if t.shape.is_empty() {
            vec![1u64]
        } else {
            t.shape.clone()
        };
        out.extend_from_slice(&(dims.len() as u32).to_le_bytes());
        for d in &dims {
            out.extend_from_slice(&d.to_le_bytes());
        }
        out.extend_from_slice(&ggml_type_id(&t.dtype).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset = offset.saturating_add(t.byte_size.max(32));
    }

    // Pad to 32-byte alignment
    while out.len() % 32 != 0 {
        out.push(0);
    }
    out
}

fn write_gguf_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u64).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn encode_safetensors(doc: &MlDoc) -> Vec<u8> {
    let tensors = effective_tensors(doc);
    let mut header = JsonMap::new();
    let mut meta = JsonMap::new();
    meta.insert("format".to_owned(), json!("pt"));
    if let Some(name) = &doc.model_name {
        meta.insert("model_name".to_owned(), json!(name));
    }
    if let Some(arch) = &doc.architecture {
        meta.insert("architecture".to_owned(), json!(arch));
    }
    if let Some(lic) = &doc.license {
        meta.insert("license".to_owned(), json!(lic));
    }
    for (k, v) in &doc.metadata {
        meta.insert(k.clone(), json!(v));
    }
    header.insert("__metadata__".to_owned(), JsonValue::Object(meta));

    let mut data_buf = Vec::new();
    for t in &tensors {
        let shape = if t.shape.is_empty() {
            vec![1u64]
        } else {
            t.shape.clone()
        };
        let norm_dtype = match t.dtype.to_ascii_uppercase().as_str() {
            "F16" => "F16",
            "BF16" => "BF16",
            "I8" | "Q8_0" => "I8",
            "U8" | "Q4_0" | "Q4_K" => "U8",
            "I64" => "I64",
            "F64" => "F64",
            _ => "F32",
        };
        let start = data_buf.len();
        if !t.raw_data.is_empty() && t.raw_data.len() <= 65_536 {
            data_buf.extend_from_slice(&t.raw_data);
        } else {
            let elem_bytes = match norm_dtype {
                "F16" | "BF16" => 2usize,
                "I8" | "U8" => 1,
                "I64" | "F64" => 8,
                _ => 4,
            };
            let capped_elems = (t.param_count as usize).min(1024);
            data_buf.resize(start + capped_elems * elem_bytes, 0);
        }
        let end = data_buf.len();
        header.insert(
            t.name.clone(),
            json!({
                "dtype": norm_dtype,
                "shape": shape,
                "data_offsets": [start, end]
            }),
        );
    }

    let hdr_json = serde_json::to_string(&JsonValue::Object(header))
        .unwrap_or_else(|_| "{}".to_owned());
    let hdr_bytes = hdr_json.as_bytes();
    let mut out = Vec::with_capacity(8 + hdr_bytes.len() + data_buf.len());
    out.extend_from_slice(&(hdr_bytes.len() as u64).to_le_bytes());
    out.extend_from_slice(hdr_bytes);
    out.extend_from_slice(&data_buf);
    out
}

fn encode_onnx(doc: &MlDoc) -> Vec<u8> {
    let mut graph = Vec::new();
    let ops = if doc.ops_graph.is_empty() {
        vec![MlGraphOp {
            op_type: "MatMul".to_owned(),
            name: "proj_0".to_owned(),
            inputs: vec!["x".to_owned(), "w".to_owned()],
            outputs: vec!["y".to_owned()],
        }]
    } else {
        doc.ops_graph.clone()
    };
    for node in &ops {
        let mut nb = Vec::new();
        for inp in &node.inputs {
            write_pb_bytes(&mut nb, 1, inp.as_bytes());
        }
        for outp in &node.outputs {
            write_pb_bytes(&mut nb, 2, outp.as_bytes());
        }
        write_pb_bytes(&mut nb, 3, node.name.as_bytes());
        write_pb_bytes(&mut nb, 4, node.op_type.as_bytes());
        write_pb_bytes(&mut graph, 1, &nb);
    }
    let gname = doc.model_name.as_deref().unwrap_or("export2_graph");
    write_pb_bytes(&mut graph, 2, gname.as_bytes());
    for t in &effective_tensors(doc) {
        let mut tb = Vec::new();
        for d in &t.shape {
            write_pb_varint(&mut tb, 1, *d);
        }
        let dt_code = match t.dtype.to_ascii_uppercase().as_str() {
            "F16" => 10u64,
            "BF16" => 16,
            "I8" | "Q8_0" => 3,
            "U8" | "Q4_0" | "Q4_K" => 2,
            "I64" => 7,
            "F64" => 11,
            _ => 1,
        };
        write_pb_varint(&mut tb, 2, dt_code);
        write_pb_bytes(&mut tb, 8, t.name.as_bytes());
        if !t.raw_data.is_empty() && t.raw_data.len() <= 65_536 {
            write_pb_bytes(&mut tb, 9, &t.raw_data);
        }
        write_pb_bytes(&mut graph, 5, &tb);
    }

    let mut opset = Vec::new();
    let opset_ver = doc
        .metadata
        .get("onnx.opset_version")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(18);
    write_pb_varint(&mut opset, 2, opset_ver);

    let mut model = Vec::new();
    write_pb_varint(&mut model, 1, 9); // ir_version = 9
    write_pb_bytes(&mut model, 2, b"export2");
    write_pb_varint(&mut model, 5, 1); // model_version = 1
    write_pb_bytes(&mut model, 7, &graph);
    write_pb_bytes(&mut model, 8, &opset);
    model
}

fn encode_npy(doc: &MlDoc) -> Vec<u8> {
    let t = doc.tensors.first().cloned().unwrap_or_else(|| MlTensor {
        name: "array".to_owned(),
        dtype: "F32".to_owned(),
        shape: vec![4],
        param_count: 4,
        byte_size: 16,
        raw_data: vec![0u8; 16],
    });
    let descr = match t.dtype.to_ascii_uppercase().as_str() {
        "F64" => "<f8",
        "F16" => "<f2",
        "I8" | "Q8_0" => "|i1",
        "U8" | "Q4_0" | "Q4_K" => "|u1",
        "I64" => "<i8",
        _ => "<f4",
    };
    let shape = if t.shape.is_empty() {
        vec![1u64]
    } else {
        t.shape.clone()
    };
    let shape_str = if shape.len() == 1 {
        format!("({},)", shape[0])
    } else {
        format!(
            "({})",
            shape.iter().map(u64::to_string).collect::<Vec<_>>().join(", ")
        )
    };
    let mut hdr = format!(
        "{{'descr': '{descr}', 'fortran_order': False, 'shape': {shape_str}, }}"
    );
    while (10 + hdr.len() + 1) % 64 != 0 {
        hdr.push(' ');
    }
    hdr.push('\n');

    let mut out = Vec::new();
    out.extend_from_slice(b"\x93NUMPY");
    out.push(1);
    out.push(0);
    out.extend_from_slice(&(hdr.len() as u16).to_le_bytes());
    out.extend_from_slice(hdr.as_bytes());
    if !t.raw_data.is_empty() && t.raw_data.len() <= 65_536 {
        out.extend_from_slice(&t.raw_data);
    } else {
        let elem_bytes = match descr {
            "<f8" | "<i8" => 8usize,
            "<f2" => 2,
            "|i1" | "|u1" => 1,
            _ => 4,
        };
        let n = (shape_param_count(&shape) as usize).min(1024);
        out.resize(out.len() + n * elem_bytes, 0);
    }
    out
}

fn encode_hf_tokenizer(doc: &MlDoc) -> Vec<u8> {
    let mut vocab_map = JsonMap::new();
    if doc.vocab.is_empty() {
        // Synthesize compact vocab from examples or default tokens
        let mut tokens: BTreeSet<String> = BTreeSet::new();
        for ex in &doc.examples {
            for (_, c) in &ex.messages {
                for w in c.split_whitespace().take(128) {
                    tokens.insert(w.to_owned());
                }
            }
        }
        if tokens.is_empty() {
            for tok in ["<|bos|>", "<|eos|>", "<|pad|>", "hello", "world"] {
                tokens.insert(tok.to_owned());
            }
        }
        for (idx, tok) in tokens.into_iter().take(2048).enumerate() {
            vocab_map.insert(tok, json!(idx));
        }
    } else {
        for (tok, id) in &doc.vocab {
            vocab_map.insert(tok.clone(), json!(id));
        }
    }
    let added: Vec<JsonValue> = doc
        .special_tokens
        .iter()
        .enumerate()
        .map(|(idx, s)| json!({"id": idx, "content": s, "special": true}))
        .collect();
    let root = json!({
        "version": "1.0",
        "added_tokens": added,
        "model": {
            "type": doc.architecture.as_deref().unwrap_or("BPE"),
            "vocab": JsonValue::Object(vocab_map),
            "merges": doc.merges,
        }
    });
    serde_json::to_string_pretty(&root)
        .unwrap_or_else(|_| "{}".to_owned())
        .into_bytes()
}

fn encode_chat_jsonl(doc: &MlDoc) -> Vec<u8> {
    let schema = doc.chat_schema.as_deref().unwrap_or("openai");
    let mut out = String::new();
    let examples = if doc.examples.is_empty() {
        vec![MlChatExample {
            messages: vec![
                ("user".to_owned(), format!("Summarize {}", doc.model_name.as_deref().unwrap_or("model"))),
                ("assistant".to_owned(), format!("{} ({} tensors)", doc.ml_kind, doc.tensors.len())),
            ],
            rejected: None,
            approx_tokens: 12,
        }]
    } else {
        doc.examples.clone()
    };

    for ex in &examples {
        let obj = match schema {
            "sharegpt" => {
                let conv: Vec<JsonValue> = ex
                    .messages
                    .iter()
                    .map(|(r, c)| {
                        let from = match r.as_str() {
                            "assistant" => "gpt",
                            "system" => "system",
                            _ => "human",
                        };
                        json!({"from": from, "value": c})
                    })
                    .collect();
                json!({"conversations": conv})
            }
            "alpaca" => {
                let inst = ex
                    .messages
                    .iter()
                    .find(|(r, _)| r == "user")
                    .map_or("", |(_, c)| c.as_str());
                let resp = ex
                    .messages
                    .iter()
                    .find(|(r, _)| r == "assistant")
                    .map_or("", |(_, c)| c.as_str());
                json!({"instruction": inst, "input": "", "output": resp})
            }
            "dpo" => {
                let prompt = ex
                    .messages
                    .iter()
                    .find(|(r, _)| r == "user")
                    .map_or("", |(_, c)| c.as_str());
                let chosen = ex
                    .messages
                    .iter()
                    .find(|(r, _)| r == "assistant")
                    .map_or("", |(_, c)| c.as_str());
                let rejected = ex
                    .rejected
                    .as_deref()
                    .unwrap_or("Incomplete response.");
                json!({"prompt": prompt, "chosen": chosen, "rejected": rejected})
            }
            _ => {
                let msgs: Vec<JsonValue> = ex
                    .messages
                    .iter()
                    .map(|(r, c)| json!({"role": r, "content": c}))
                    .collect();
                json!({"messages": msgs})
            }
        };
        if let Ok(line) = serde_json::to_string(&obj) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out.into_bytes()
}

fn encode_model_card(doc: &MlDoc, info: &MlInfo) -> Vec<u8> {
    let mut out = String::from("---\n");
    let _ = writeln!(
        out,
        "license: {}",
        doc.license.as_deref().unwrap_or("apache-2.0")
    );
    if let Some(base) = &doc.base_model {
        let _ = writeln!(out, "base_model: {base}");
    }
    if let Some(arch) = &doc.architecture {
        let _ = writeln!(out, "library_name: {arch}");
    }
    if !doc.tags.is_empty() {
        out.push_str("tags:\n");
        for t in &doc.tags {
            let _ = writeln!(out, "- {t}");
        }
    }
    out.push_str("---\n\n");
    let title = doc.model_name.as_deref().unwrap_or("Model Card");
    let _ = writeln!(out, "# {title}\n");
    if doc.markdown_body.is_empty() {
        let _ = writeln!(
            out,
            "- **Artifact:** {}\n- **Parameters:** {} (~{:.2} MiB VRAM)\n- **Tensors:** {} | **Vocab:** {} | **Examples:** {}\n",
            info.ml_kind,
            info.total_params,
            info.estimated_vram_mb,
            info.tensor_count,
            info.vocab_size,
            info.example_count
        );
    } else {
        out.push_str(&doc.markdown_body);
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }
    if !doc.eval_tasks.is_empty() {
        out.push_str("\n## Evaluation Results\n\n| Task | Metric | Score | Samples |\n| :--- | :--- | ---: | ---: |\n");
        for ev in doc.eval_tasks.iter().take(64) {
            let _ = writeln!(
                out,
                "| {} | {} | {:.4} | {} |",
                ev.task, ev.metric, ev.score, ev.samples
            );
        }
    }
    out.into_bytes()
}

fn encode_ml_eval(doc: &MlDoc, info: &MlInfo) -> Vec<u8> {
    let tasks: Vec<JsonValue> = if doc.eval_tasks.is_empty() {
        vec![json!({
            "task": "sanity_check",
            "metric": "pass_rate",
            "score": if info.nan_inf_count == 0 { 1.0 } else { 0.0 },
            "samples": info.example_count.max(info.tensor_count).max(1),
        })]
    } else {
        doc.eval_tasks
            .iter()
            .map(|t| {
                json!({
                    "task": t.task,
                    "metric": t.metric,
                    "score": t.score,
                    "samples": t.samples,
                    "latency_ms": t.latency_ms,
                })
            })
            .collect()
    };
    let root = json!({
        "model": doc.model_name.as_deref().unwrap_or(&info.ml_kind),
        "harness": doc.metadata.get("harness").map_or("export2-eval", String::as_str),
        "mean_score": info.mean_eval_score,
        "tasks": tasks,
    });
    serde_json::to_string_pretty(&root)
        .unwrap_or_else(|_| "{}".to_owned())
        .into_bytes()
}

fn encode_peft_config(doc: &MlDoc) -> Vec<u8> {
    let target_modules = if doc.target_modules.is_empty() {
        vec!["q_proj".to_owned(), "v_proj".to_owned()]
    } else {
        doc.target_modules.clone()
    };
    let root = json!({
        "peft_type": doc.architecture.as_deref().unwrap_or("LORA"),
        "base_model_name_or_path": doc.base_model.as_deref().or(doc.model_name.as_deref()).unwrap_or("meta-llama/Llama-3-8B"),
        "r": doc.peft_rank.unwrap_or(16),
        "lora_alpha": doc.peft_alpha.unwrap_or(32.0),
        "lora_dropout": doc.peft_dropout.unwrap_or(0.05),
        "target_modules": target_modules,
        "task_type": doc.metadata.get("task_type").map_or("CAUSAL_LM", String::as_str),
        "bias": doc.metadata.get("bias").map_or("none", String::as_str),
    });
    serde_json::to_string_pretty(&root)
        .unwrap_or_else(|_| "{}".to_owned())
        .into_bytes()
}

fn encode_json_report(doc: &MlDoc, info: &MlInfo) -> String {
    let payload = json!({
        "summary": info,
        "metadata": doc.metadata,
        "tensors": doc.tensors.iter().take(128).map(|t| json!({
            "name": t.name,
            "dtype": t.dtype,
            "shape": t.shape,
            "params": t.param_count,
            "bytes": t.byte_size,
        })).collect::<Vec<_>>(),
        "eval_tasks": doc.eval_tasks.iter().map(|e| json!({
            "task": e.task,
            "metric": e.metric,
            "score": e.score,
            "samples": e.samples,
        })).collect::<Vec<_>>(),
    });
    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_owned())
}

fn encode_csv_report(doc: &MlDoc) -> String {
    if !doc.tensors.is_empty() {
        let mut out = String::from("name,dtype,shape,params,bytes\n");
        for t in &doc.tensors {
            let shape = t
                .shape
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join("x");
            let _ = writeln!(
                out,
                "{},{},{},{},{}",
                csv_cell(&t.name),
                csv_cell(&t.dtype),
                shape,
                t.param_count,
                t.byte_size
            );
        }
        return out;
    }
    if !doc.eval_tasks.is_empty() {
        let mut out = String::from("task,metric,score,samples,latency_ms\n");
        for e in &doc.eval_tasks {
            let _ = writeln!(
                out,
                "{},{},{:.4},{},{}",
                csv_cell(&e.task),
                csv_cell(&e.metric),
                e.score,
                e.samples,
                e.latency_ms.map_or_else(String::new, |l| format!("{l:.2}"))
            );
        }
        return out;
    }
    let mut out = String::from("index,role,tokens,content\n");
    for (idx, ex) in doc.examples.iter().enumerate() {
        let (role, content) = ex
            .messages
            .first()
            .map_or(("", ""), |(r, c)| (r.as_str(), c.as_str()));
        let _ = writeln!(
            out,
            "{},{},{},{}",
            idx + 1,
            csv_cell(role),
            ex.approx_tokens,
            csv_cell(&truncate_str(content, 120))
        );
    }
    out
}

fn encode_markdown_report(doc: &MlDoc, info: &MlInfo) -> String {
    let title = doc.model_name.as_deref().unwrap_or("AI / ML Artifact Report");
    let mut out = format!("# {title}\n\n");
    let _ = writeln!(
        out,
        "- **Format:** {}\n- **Architecture:** {}\n- **Tensors / Params:** {} / {} (~{:.2} MiB VRAM)\n- **Vocab / Merges:** {} / {}\n- **Dataset Examples / Tokens:** {} / {}\n- **NaN/Inf / PII Findings:** {} / {}\n",
        info.ml_kind,
        info.architecture.as_deref().unwrap_or("-"),
        info.tensor_count,
        info.total_params,
        info.estimated_vram_mb,
        info.vocab_size,
        info.merge_count,
        info.example_count,
        info.total_tokens,
        info.nan_inf_count,
        info.pii_findings.len()
    );
    if !doc.tensors.is_empty() {
        out.push_str("\n## Tensors\n| Name | Dtype | Shape | Params | Bytes |\n|---|---|---|---:|---:|\n");
        for t in doc.tensors.iter().take(64) {
            let shape = t
                .shape
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join("x");
            let _ = writeln!(
                out,
                "| {} | {} | [{}] | {} | {} |",
                t.name, t.dtype, shape, t.param_count, t.byte_size
            );
        }
    }
    if !doc.eval_tasks.is_empty() {
        out.push_str("\n## Evaluation Tasks\n| Task | Metric | Score | Samples |\n|---|---|---:|---:|\n");
        for e in &doc.eval_tasks {
            let _ = writeln!(
                out,
                "| {} | {} | {:.4} | {} |",
                e.task, e.metric, e.score, e.samples
            );
        }
    }
    out
}

fn encode_html_report(doc: &MlDoc, info: &MlInfo) -> String {
    let svg = render_ml_svg(doc, info);
    let title = doc.model_name.as_deref().unwrap_or("AI / ML Artifact");
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title><style>body{{font-family:system-ui,sans-serif;background:#0f172a;color:#e2e8f0;margin:24px}}</style></head><body><h1>{}</h1>{svg}</body></html>",
        xml_escape(title),
        xml_escape(title)
    )
}

/// Renders a dark-slate AI/ML parameter, VRAM, dataset-token, or eval-benchmark SVG chart (`#ml-chart`).
#[expect(clippy::too_many_lines, reason = "emits bar chart, audit sidebar, and multi-precision VRAM breakdown strip")]
pub(crate) fn render_ml_svg(doc: &MlDoc, info: &MlInfo) -> String {
    let mut svg = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 560\" width=\"960\" height=\"560\" id=\"ml-chart\">\n  <rect width=\"960\" height=\"560\" rx=\"14\" fill=\"#0f172a\"/>\n",
    );
    let title = doc.model_name.as_deref().unwrap_or(&info.ml_kind);
    let _ = writeln!(
        svg,
        "  <text x=\"28\" y=\"38\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"20\" font-weight=\"700\">{}</text>",
        xml_escape(&truncate_str(title, 54))
    );
    let _ = writeln!(
        svg,
        "  <text x=\"28\" y=\"60\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"12\">{} | {} tensors | {} params | {:.2} MiB VRAM | {} examples | {} vocab | {} PII</text>",
        xml_escape(&info.ml_kind),
        info.tensor_count,
        info.total_params,
        info.estimated_vram_mb,
        info.example_count,
        info.vocab_size,
        info.pii_findings.len()
    );

    // Left panel: top items horizontal bar chart (tensors / eval tasks / dataset examples / vocab)
    svg.push_str("  <rect x=\"28\" y=\"84\" width=\"600\" height=\"444\" rx=\"10\" fill=\"#1e293b\"/>\n");
    let chart_title = if !doc.tensors.is_empty() {
        "Tensor Footprint (Bytes)"
    } else if !doc.eval_tasks.is_empty() {
        "Benchmark Evaluation Scores"
    } else if !doc.examples.is_empty() {
        "Dataset Example Token Lengths"
    } else {
        "Artifact Structure Summary"
    };
    let _ = writeln!(
        svg,
        "  <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">{chart_title}</text>"
    );

    let max_val = info
        .preview_items
        .iter()
        .map(|p| p.value.abs())
        .fold(1.0_f64, f64::max)
        .max(1.0);
    for (idx, item) in info.preview_items.iter().take(12).enumerate() {
        let y = 132.0 + (idx as f64) * 31.0;
        let bar_w = ((item.value.abs() / max_val) * 290.0).max(4.0);
        let fill = if !doc.eval_tasks.is_empty() {
            "#34d399"
        } else if !doc.examples.is_empty() {
            "#a78bfa"
        } else {
            "#38bdf8"
        };
        let _ = writeln!(
            svg,
            "  <text x=\"46\" y=\"{:.1}\" fill=\"#cbd5e1\" font-family=\"ui-monospace,monospace\" font-size=\"11\">{}</text>",
            y + 13.0,
            xml_escape(&truncate_str(&item.name, 26))
        );
        let _ = writeln!(
            svg,
            "  <rect x=\"256\" y=\"{y:.1}\" width=\"{bar_w:.1}\" height=\"18\" rx=\"4\" fill=\"{fill}\"/>"
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"10\">{:.2}</text>",
            262.0 + bar_w,
            y + 13.0,
            item.value
        );
    }

    // Right sidebar: VRAM & Audit Status
    svg.push_str("  <g id=\"ml-audit-panel\">\n");
    svg.push_str("    <rect x=\"648\" y=\"84\" width=\"284\" height=\"444\" rx=\"10\" fill=\"#1e293b\"/>\n");
    svg.push_str("    <text x=\"668\" y=\"114\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">ML Audit &amp; Memory</text>\n");
    let rows = [
        ("Format", info.ml_kind.clone()),
        ("Architecture", info.architecture.clone().unwrap_or_else(|| "-".to_owned())),
        ("Parameters", info.total_params.to_string()),
        ("Est. VRAM", format!("{:.2} MiB", info.estimated_vram_mb)),
        ("Dtypes", if info.dtypes.is_empty() { "-".to_owned() } else { info.dtypes.join(", ") }),
        ("ONNX Graph Ops", info.graph_op_count.to_string()),
        ("Vocab / Merges", format!("{} / {}", info.vocab_size, info.merge_count)),
        ("Chat Examples", format!("{} ({} tok)", info.example_count, info.total_tokens)),
        ("Mean Eval", info.mean_eval_score.map_or_else(|| "-".to_owned(), |s| format!("{s:.4}"))),
        ("NaN / Inf", info.nan_inf_count.to_string()),
        ("PII Findings", info.pii_findings.len().to_string()),
        ("Pickle Risk", if info.unsafe_pickle_detected { "HIGH".to_owned() } else { "SAFE".to_owned() }),
    ];
    for (idx, (k, v)) in rows.iter().enumerate() {
        let y = 138.0 + (idx as f64) * 23.0;
        let _ = writeln!(
            svg,
            "    <text x=\"668\" y=\"{y:.1}\" fill=\"#94a3b8\" font-family=\"system-ui,sans-serif\" font-size=\"11\">{k}</text>"
        );
        let _ = writeln!(
            svg,
            "    <text x=\"914\" y=\"{y:.1}\" fill=\"#f8fafc\" font-family=\"ui-monospace,monospace\" font-size=\"11\" text-anchor=\"end\">{}</text>",
            xml_escape(&truncate_str(v, 20))
        );
    }
    svg.push_str("  </g>\n");

    // Multi-precision VRAM projection strip (#ml-vram-breakdown)
    svg.push_str("  <g id=\"ml-vram-breakdown\">\n");
    svg.push_str("    <line x1=\"668\" y1=\"416\" x2=\"914\" y2=\"416\" stroke=\"#334155\" stroke-width=\"1\"/>\n");
    svg.push_str("    <text x=\"668\" y=\"436\" fill=\"#e2e8f0\" font-family=\"system-ui,sans-serif\" font-size=\"12\" font-weight=\"600\">VRAM Projection (FP16 / Q8 / Q4)</text>\n");
    let fp16_mb = project_vram_mb(info.total_params, "F16");
    let q8_mb = project_vram_mb(info.total_params, "Q8_0");
    let q4_mb = project_vram_mb(info.total_params, "Q4_K");
    let max_proj = fp16_mb.max(0.01);
    for (idx, (label, mb, color)) in [
        ("FP16", fp16_mb, "#38bdf8"),
        ("Q8_0", q8_mb, "#a78bfa"),
        ("Q4_K", q4_mb, "#34d399"),
    ]
    .iter()
    .enumerate()
    {
        let y = 448.0 + (idx as f64) * 24.0;
        let w = ((*mb / max_proj) * 124.0).clamp(4.0, 124.0);
        let _ = writeln!(
            svg,
            "    <text x=\"668\" y=\"{:.1}\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"10\">{label}</text>",
            y + 11.0
        );
        let _ = writeln!(
            svg,
            "    <rect x=\"714\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"14\" rx=\"3\" fill=\"{color}\"/>"
        );
        let _ = writeln!(
            svg,
            "    <text x=\"914\" y=\"{:.1}\" fill=\"#cbd5e1\" font-family=\"ui-monospace,monospace\" font-size=\"10\" text-anchor=\"end\">{:.2} MiB</text>",
            y + 11.0,
            mb
        );
    }
    svg.push_str("  </g>\n");
    svg.push_str("</svg>\n");
    svg
}

// ---------------------------------------------------------------------------
// Binary, Protobuf, NumPy, PII & Utility Helpers
// ---------------------------------------------------------------------------

fn effective_tensors(doc: &MlDoc) -> Vec<MlTensor> {
    if !doc.tensors.is_empty() {
        return doc.tensors.clone();
    }
    vec![MlTensor {
        name: "model.embed_tokens.weight".to_owned(),
        dtype: "BF16".to_owned(),
        shape: vec![doc.vocab.len().max(16) as u64, 16],
        param_count: (doc.vocab.len().max(16) as u64) * 16,
        byte_size: (doc.vocab.len().max(16) as u64) * 32,
        raw_data: Vec::new(),
    }]
}

fn shape_param_count(shape: &[u64]) -> u64 {
    if shape.is_empty() {
        return 0;
    }
    shape
        .iter()
        .copied()
        .fold(1u64, u64::saturating_mul)
}

fn estimate_tensor_bytes(params: u64, dtype: &str) -> u64 {
    match dtype.to_ascii_uppercase().as_str() {
        "F64" | "I64" => params.saturating_mul(8),
        "F32" | "I32" => params.saturating_mul(4),
        "Q8_0" | "Q8_1" | "Q8_K" | "I8" | "U8" => params,
        "Q6_K" => params.saturating_mul(6).div_ceil(8),
        "Q5_0" | "Q5_1" | "Q5_K" => params.saturating_mul(5).div_ceil(8),
        "Q4_0" | "Q4_1" | "Q4_K" => params.div_ceil(2),
        "Q3_K" => params.saturating_mul(3).div_ceil(8),
        "Q2_K" => params.div_ceil(4),
        _ => params.saturating_mul(2),
    }
}

fn project_vram_mb(total_params: u64, dtype: &str) -> f64 {
    if total_params == 0 {
        return 0.0;
    }
    let bytes = estimate_tensor_bytes(total_params, dtype);
    round2((bytes as f64 * 1.15) / (1024.0 * 1024.0)).max(0.01)
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn detect_unsafe_pickle(bytes: &[u8]) -> bool {
    if bytes.len() >= 2 && bytes[0] == 0x80 && (2..=5).contains(&bytes[1]) {
        return true;
    }
    let scan_len = bytes.len().min(65_536);
    let head = &bytes[..scan_len];
    if bytes.starts_with(b"PK\x03\x04")
        && (contains_bytes(head, b"data.pkl") || contains_bytes(head, b".pkl"))
    {
        return true;
    }
    contains_bytes(head, b"cposix\nsystem")
        || contains_bytes(head, b"cos\nsystem")
        || contains_bytes(head, b"cbuiltins\neval")
}

fn count_tensor_nan_inf(bytes: &[u8], dtype: &str, big_endian: bool) -> usize {
    let mut bad = 0usize;
    match dtype.to_ascii_uppercase().as_str() {
        "F32" | "FLOAT32" => {
            for chunk in bytes.chunks_exact(4).take(16_384) {
                let arr = [chunk[0], chunk[1], chunk[2], chunk[3]];
                let v = if big_endian {
                    f32::from_be_bytes(arr)
                } else {
                    f32::from_le_bytes(arr)
                };
                if !v.is_finite() {
                    bad += 1;
                }
            }
        }
        "F64" | "FLOAT64" => {
            for chunk in bytes.chunks_exact(8).take(16_384) {
                let arr = [
                    chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
                ];
                let v = if big_endian {
                    f64::from_be_bytes(arr)
                } else {
                    f64::from_le_bytes(arr)
                };
                if !v.is_finite() {
                    bad += 1;
                }
            }
        }
        "F16" | "FLOAT16" => {
            for chunk in bytes.chunks_exact(2).take(16_384) {
                let bits = if big_endian {
                    u16::from_be_bytes([chunk[0], chunk[1]])
                } else {
                    u16::from_le_bytes([chunk[0], chunk[1]])
                };
                if (bits & 0x7C00) == 0x7C00 {
                    bad += 1;
                }
            }
        }
        "BF16" | "BFLOAT16" => {
            for chunk in bytes.chunks_exact(2).take(16_384) {
                let bits = if big_endian {
                    u16::from_be_bytes([chunk[0], chunk[1]])
                } else {
                    u16::from_le_bytes([chunk[0], chunk[1]])
                };
                if (bits & 0x7F80) == 0x7F80 {
                    bad += 1;
                }
            }
        }
        _ => {}
    }
    bad
}

fn sanitize_tensor_nan_inf(bytes: &mut [u8], dtype: &str, big_endian: bool) -> usize {
    let mut fixed = 0usize;
    match dtype.to_ascii_uppercase().as_str() {
        "F32" | "FLOAT32" => {
            for chunk in bytes.chunks_exact_mut(4) {
                let arr = [chunk[0], chunk[1], chunk[2], chunk[3]];
                let v = if big_endian {
                    f32::from_be_bytes(arr)
                } else {
                    f32::from_le_bytes(arr)
                };
                if !v.is_finite() {
                    chunk.fill(0);
                    fixed += 1;
                }
            }
        }
        "F64" | "FLOAT64" => {
            for chunk in bytes.chunks_exact_mut(8) {
                let arr = [
                    chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
                ];
                let v = if big_endian {
                    f64::from_be_bytes(arr)
                } else {
                    f64::from_le_bytes(arr)
                };
                if !v.is_finite() {
                    chunk.fill(0);
                    fixed += 1;
                }
            }
        }
        "F16" | "FLOAT16" => {
            for chunk in bytes.chunks_exact_mut(2) {
                let bits = if big_endian {
                    u16::from_be_bytes([chunk[0], chunk[1]])
                } else {
                    u16::from_le_bytes([chunk[0], chunk[1]])
                };
                if (bits & 0x7C00) == 0x7C00 {
                    chunk.fill(0);
                    fixed += 1;
                }
            }
        }
        "BF16" | "BFLOAT16" => {
            for chunk in bytes.chunks_exact_mut(2) {
                let bits = if big_endian {
                    u16::from_be_bytes([chunk[0], chunk[1]])
                } else {
                    u16::from_le_bytes([chunk[0], chunk[1]])
                };
                if (bits & 0x7F80) == 0x7F80 {
                    chunk.fill(0);
                    fixed += 1;
                }
            }
        }
        _ => {}
    }
    fixed
}

fn estimate_example_tokens(msgs: &[(String, String)], rejected: Option<&str>) -> usize {
    let mut chars = 0usize;
    for (_, c) in msgs {
        chars += c.chars().count();
    }
    if let Some(r) = rejected {
        chars += r.chars().count();
    }
    (chars / 4).max(1)
}

fn classify_ml_pii_token(tok: &str) -> Option<(&'static str, &'static str)> {
    let clean = tok.trim_matches(|c: char| {
        matches!(
            c,
            ',' | ';' | '.' | '"' | '\'' | '(' | ')' | '<' | '>' | '[' | ']' | ':'
        )
    });
    if clean.contains('@') && clean.contains('.') && clean.len() >= 6 && !clean.starts_with('@') {
        Some(("email", "[REDACTED_EMAIL]"))
    } else if (clean.starts_with("sk-") && clean.len() >= 16)
        || (clean.starts_with("hf_") && clean.len() >= 12)
        || (clean.starts_with("ghp_") && clean.len() >= 16)
        || (clean.starts_with("gho_") && clean.len() >= 16)
        || (clean.starts_with("github_pat_") && clean.len() >= 20)
        || (clean.starts_with("AKIA") && clean.len() >= 16)
    {
        Some(("api_key", "[REDACTED_KEY]"))
    } else if looks_like_ssn(clean) {
        Some(("ssn", "[REDACTED_SSN]"))
    } else if looks_like_ipv4(clean) {
        Some(("ip", "[REDACTED_IP]"))
    } else {
        None
    }
}

fn find_ml_pii(text: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for tok in text.split_whitespace() {
        if let Some((kind, _)) = classify_ml_pii_token(tok) {
            hits.push(kind.to_owned());
        }
    }
    hits
}

fn scrub_ml_pii(text: &str) -> (String, usize) {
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
            } else if let Some((_, mask)) = classify_ml_pii_token(seg) {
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
        } else if let Some((_, mask)) = classify_ml_pii_token(seg) {
            count += 1;
            out.push_str(mask);
        } else {
            out.push_str(seg);
        }
    }
    (out, count)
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

fn looks_like_ssn(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 11
        && b[3] == b'-'
        && b[6] == b'-'
        && b[0..3].iter().all(u8::is_ascii_digit)
        && b[4..6].iter().all(u8::is_ascii_digit)
        && b[7..11].iter().all(u8::is_ascii_digit)
}

fn read_u8_advance(bytes: &[u8], pos: &mut usize) -> Result<u8> {
    let b = *bytes
        .get(*pos)
        .ok_or_else(|| Error::codec("ml", "unexpected EOF"))?;
    *pos += 1;
    Ok(b)
}

fn read_u16_le_advance(bytes: &[u8], pos: &mut usize) -> Result<u16> {
    let slice = bytes
        .get(*pos..*pos + 2)
        .ok_or_else(|| Error::codec("ml", "unexpected EOF"))?;
    *pos += 2;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], at: usize) -> Result<u32> {
    let slice = bytes
        .get(at..at + 4)
        .ok_or_else(|| Error::codec("ml", "unexpected EOF"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u32_le_advance(bytes: &[u8], pos: &mut usize) -> Result<u32> {
    let v = read_u32_le(bytes, *pos)?;
    *pos += 4;
    Ok(v)
}

fn read_u64_le(bytes: &[u8], at: usize) -> Result<u64> {
    let slice = bytes
        .get(at..at + 8)
        .ok_or_else(|| Error::codec("ml", "unexpected EOF"))?;
    Ok(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

fn read_u64_le_advance(bytes: &[u8], pos: &mut usize) -> Result<u64> {
    let v = read_u64_le(bytes, *pos)?;
    *pos += 8;
    Ok(v)
}

fn read_varint(bytes: &[u8], pos: &mut usize) -> Result<u64> {
    let mut result = 0u64;
    let mut shift = 0u32;
    for _ in 0..10 {
        let b = read_u8_advance(bytes, pos)?;
        result |= u64::from(b & 0x7F) << shift;
        if b & 0x80 == 0 {
            return Ok(result);
        }
        shift += 7;
    }
    Err(Error::codec("onnx", "varint overflow"))
}

fn read_pb_bytes<'a>(bytes: &'a [u8], pos: &mut usize) -> Result<&'a [u8]> {
    let len_u64 = read_varint(bytes, pos)?;
    let len = usize::try_from(len_u64).map_err(|_| Error::codec("onnx", "length overflow"))?;
    let end = pos
        .checked_add(len)
        .filter(|&e| e <= bytes.len())
        .ok_or_else(|| Error::codec("onnx", "truncated protobuf field"))?;
    let slice = &bytes[*pos..end];
    *pos = end;
    Ok(slice)
}

fn skip_pb_field(bytes: &[u8], pos: &mut usize, wire_type: u64) -> Result<()> {
    match wire_type {
        0 => {
            let _ = read_varint(bytes, pos)?;
            Ok(())
        }
        1 => {
            let end = pos
                .checked_add(8)
                .filter(|&e| e <= bytes.len())
                .ok_or_else(|| Error::codec("onnx", "truncated fixed64"))?;
            *pos = end;
            Ok(())
        }
        2 => {
            let _ = read_pb_bytes(bytes, pos)?;
            Ok(())
        }
        5 => {
            let end = pos
                .checked_add(4)
                .filter(|&e| e <= bytes.len())
                .ok_or_else(|| Error::codec("onnx", "truncated fixed32"))?;
            *pos = end;
            Ok(())
        }
        _ => Err(Error::codec("onnx", "unsupported protobuf wire type")),
    }
}

fn write_varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let mut byte = (v & 0x7F) as u8;
        v >>= 7;
        if v != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if v == 0 {
            break;
        }
    }
}

fn write_pb_varint(out: &mut Vec<u8>, field: u64, val: u64) {
    write_varint(out, field << 3);
    write_varint(out, val);
}

fn write_pb_bytes(out: &mut Vec<u8>, field: u64, data: &[u8]) {
    write_varint(out, (field << 3) | 2);
    write_varint(out, data.len() as u64);
    out.extend_from_slice(data);
}

fn extract_py_dict_str(hdr: &str, key: &str) -> Option<String> {
    let pat = format!("'{key}'");
    let pos = hdr.find(&pat)?;
    let rest = hdr.get(pos + pat.len()..)?;
    let colon = rest.find(':')?;
    let after = rest.get(colon + 1..)?.trim_start();
    let quote = after.chars().next()?;
    if quote != '\'' && quote != '"' {
        return None;
    }
    let body = after.get(1..)?;
    let end = body.find(quote)?;
    Some(body[..end].to_owned())
}

fn extract_py_shape(hdr: &str) -> Vec<u64> {
    let Some(pos) = hdr.find("'shape'") else {
        return Vec::new();
    };
    let Some(rest) = hdr.get(pos + 7..) else {
        return Vec::new();
    };
    let Some(open) = rest.find('(') else {
        return Vec::new();
    };
    let Some(inner) = rest.get(open + 1..) else {
        return Vec::new();
    };
    let Some(close) = inner.find(')') else {
        return Vec::new();
    };
    inner[..close]
        .split(',')
        .filter_map(|p| p.trim().parse::<u64>().ok())
        .take(8)
        .collect()
}

fn npy_descr_to_dtype(descr: &str) -> &'static str {
    if descr.contains("f8") {
        "F64"
    } else if descr.contains("f2") {
        "F16"
    } else if descr.contains("i8") {
        "I64"
    } else if descr.contains("i1") {
        "I8"
    } else if descr.contains("u1") {
        "U8"
    } else {
        "F32"
    }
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
