//! Zero-import WebAssembly core bridge exposing `export2-core`
//! (`inspect`, `process`, `diff`, `atlas`, `contact_sheet`, `gif`)
//! for browser and edge runtimes using the same zero-glue C-ABI buffer pattern
//! as `wrong.systems/stack` (`hullyeah.wasm`, `sculta.wasm`, `clipen_wasm.wasm`).

#![warn(missing_docs, clippy::all, clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::module_name_repetitions,
    clippy::cast_possible_truncation
)]

use std::cell::RefCell;
use std::path::Path;

use base64::Engine as _;
use export2_core::{
    AssetInspection, AssetPolicy, BundleEntry, CombineInput, Format, Operation, Rgba,
    assemble_apng_bytes, assemble_gif_bytes, check_bytes, compile_natural_language_recipe,
    contact_sheet_bytes, create_zip_bundle, diff_bytes, explode_bytes, inspect_bytes,
    merge_academic, merge_archives, merge_bio, merge_cad, merge_data_to_xlsx, merge_devops,
    merge_documents_to_pdf, merge_finance, merge_game, merge_geo, merge_localizations, merge_logs,
    merge_med, merge_ml, merge_music, merge_network, merge_security, merge_telemetry, merge_web,
    pack_atlas_bytes, process_bytes,
};
use serde::{Deserialize, Serialize};

/// Metadata-only request payload for [`export2_inspect_bin`] (raw file bytes passed separately).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmInspectBinMeta {
    /// Optional filename hint (e.g. `"logo.svg"`).
    #[serde(default)]
    pub file_name: Option<String>,
}

/// Metadata-only request payload for [`export2_process_bin`] (raw file bytes passed separately).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmProcessBinMeta {
    /// Optional filename hint.
    #[serde(default)]
    pub file_name: Option<String>,
    /// Ordered transformation operations.
    #[serde(default)]
    pub ops: Vec<Operation>,
    /// Optional target export format.
    #[serde(default)]
    pub target_format: Option<Format>,
    /// Optional JPEG/WebP quality (`1..=100`).
    #[serde(default)]
    pub quality: Option<u8>,
}

/// Metadata-only request payload for [`export2_diff_bin`] (raw before/after bytes passed separately).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmDiffBinMeta {
    /// Optional `before` filename hint.
    #[serde(default)]
    pub before_name: Option<String>,
    /// Optional `after` filename hint.
    #[serde(default)]
    pub after_name: Option<String>,
}

/// JSON request payload for [`inspect_json`].
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmInspectRequest {
    /// Base64-encoded input file bytes.
    pub bytes_base64: String,
    /// Optional filename hint (e.g. `"logo.svg"`).
    #[serde(default)]
    pub file_name: Option<String>,
}

/// JSON request payload for [`process_json`].
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmProcessRequest {
    /// Base64-encoded input file bytes.
    pub bytes_base64: String,
    /// Optional filename hint.
    #[serde(default)]
    pub file_name: Option<String>,
    /// Ordered transformation operations.
    #[serde(default)]
    pub ops: Vec<Operation>,
    /// Optional target export format.
    #[serde(default)]
    pub target_format: Option<Format>,
    /// Optional JPEG/WebP quality (`1..=100`).
    #[serde(default)]
    pub quality: Option<u8>,
}

/// JSON response payload from [`process_json`].
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmProcessResponse {
    /// Source format detected.
    pub source_format: Format,
    /// Output format produced.
    pub output_format: Format,
    /// Full inspection snapshot before processing.
    pub before: AssetInspection,
    /// Full inspection snapshot after processing.
    pub after: AssetInspection,
    /// Base64-encoded output bytes.
    pub output_base64: String,
    /// Optional preview PNG base64 when output is a non-browser-native raster (e.g. PSD/ICNS/TIFF/TGA).
    pub preview_png_base64: Option<String>,
    /// Input byte length.
    pub input_bytes: usize,
    /// Output byte length.
    pub output_bytes: usize,
    /// Applied operation summary log.
    pub applied_ops: Vec<String>,
}

/// JSON request payload for [`diff_json`].
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmDiffRequest {
    /// Base64-encoded `before` file bytes.
    pub before_base64: String,
    /// Base64-encoded `after` file bytes.
    pub after_base64: String,
    /// Optional `before` filename hint.
    #[serde(default)]
    pub before_name: Option<String>,
    /// Optional `after` filename hint.
    #[serde(default)]
    pub after_name: Option<String>,
}

/// Single asset item for WASM N-to-1 combinators.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmCombineItem {
    /// Asset name / filename hint.
    pub name: String,
    /// Base64-encoded file bytes.
    pub bytes_base64: String,
}

/// JSON request payload for [`atlas_json`].
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmAtlasRequest {
    /// Input assets to pack.
    pub items: Vec<WasmCombineItem>,
    /// Pixel padding between sprites (default 4).
    #[serde(default = "default_padding")]
    pub padding: u32,
    /// Maximum atlas width in pixels (default 2048).
    #[serde(default = "default_max_width")]
    pub max_width: u32,
}

/// JSON request payload for [`contact_sheet_json`].
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmContactSheetRequest {
    /// Input assets to arrange.
    pub items: Vec<WasmCombineItem>,
    /// Number of columns (default 3).
    #[serde(default = "default_columns")]
    pub columns: u32,
    /// Square cell size in pixels (default 220).
    #[serde(default = "default_cell_size")]
    pub cell_size: u32,
    /// Gap between cells in pixels (default 14).
    #[serde(default = "default_gap")]
    pub gap: u32,
    /// Sheet backdrop hex color.
    #[serde(default = "default_bg")]
    pub background: String,
    /// Optional output format (`png`, `webp`, `jpeg`, `pdf`).
    #[serde(default)]
    pub format: Option<Format>,
}

/// Single file item for [`bundle_zip_json`].
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmBundleItem {
    /// Relative path inside the `.zip`.
    pub path: String,
    /// Base64-encoded file bytes.
    pub bytes_base64: String,
    /// Original input byte count for receipt savings.
    #[serde(default)]
    pub input_bytes: usize,
    /// Format string.
    #[serde(default)]
    pub format: String,
}

/// JSON request payload for [`bundle_zip_json`].
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmBundleRequest {
    /// Files to pack into the `.zip` alongside `export2-receipt.json`.
    pub items: Vec<WasmBundleItem>,
}

/// JSON request payload for [`compile_nl_json`].
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmCompileNlRequest {
    /// Plain-English automation prompt.
    pub prompt: String,
}

/// JSON request payload for [`check_json`].
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmCheckRequest {
    /// Input assets to audit against `policy`.
    pub items: Vec<WasmCombineItem>,
    /// Policy budgets to enforce.
    pub policy: AssetPolicy,
    /// When `true`, automatically repairs fixable violations and returns updated base64 payloads.
    #[serde(default)]
    pub fix: bool,
}

/// JSON request payload for [`gif_json`].
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmGifRequest {
    /// Input frame assets.
    pub items: Vec<WasmCombineItem>,
    /// Frames per second (`1..=60`, default 8).
    #[serde(default = "default_fps")]
    pub fps: u32,
}

const fn default_padding() -> u32 {
    4
}
const fn default_max_width() -> u32 {
    2048
}
const fn default_columns() -> u32 {
    3
}
const fn default_cell_size() -> u32 {
    220
}
const fn default_gap() -> u32 {
    14
}
const fn default_fps() -> u32 {
    8
}
fn default_bg() -> String {
    "#f5f4f0".to_owned()
}

/// Inspects an asset encoded as JSON (`WasmInspectRequest`) and returns JSON.
#[must_use]
pub fn inspect_json(request_json: &str) -> String {
    match inspect_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

/// Processes an asset encoded as JSON (`WasmProcessRequest`) and returns JSON.
#[must_use]
pub fn process_json(request_json: &str) -> String {
    match process_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

/// Compares two assets encoded as JSON (`WasmDiffRequest`) and returns JSON.
#[must_use]
pub fn diff_json(request_json: &str) -> String {
    match diff_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

/// Packs multiple assets into a texture atlas PNG + JSON manifest.
#[must_use]
pub fn atlas_json(request_json: &str) -> String {
    match atlas_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

/// Renders multiple assets into a studio contact sheet PNG/PDF.
#[must_use]
pub fn contact_sheet_json(request_json: &str) -> String {
    match contact_sheet_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

/// Packs multiple files + `export2-receipt.json` (SHA-256) into a single `.zip` archive.
#[must_use]
pub fn bundle_zip_json(request_json: &str) -> String {
    match bundle_zip_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

/// Compiles a plain-English automation goal into a validated Export² recipe + YAML.
#[must_use]
pub fn compile_nl_json(request_json: &str) -> String {
    match compile_nl_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

/// Audits multiple assets against an [`AssetPolicy`] and optionally returns auto-fixed payloads.
#[must_use]
pub fn check_json(request_json: &str) -> String {
    match check_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

/// Assembles multiple frames into a looping animated GIF.
#[must_use]
pub fn gif_json(request_json: &str) -> String {
    match gif_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

#[expect(clippy::too_many_lines, reason = "dispatches PNG preview generation across all non-browser-native formats")]
fn preview_png_for_inspect(format: Format, bytes: &[u8], hint: Option<&Path>) -> Option<Vec<u8>> {
    match format {
        Format::Psd
        | Format::Icns
        | Format::Tiff
        | Format::Tga
        | Format::Bmp
        | Format::Qoi
        | Format::Ppm
        | Format::Hdr
        | Format::Exr
        | Format::Pcx
        | Format::Fits
        | Format::Dds
        | Format::Ktx2
        | Format::Ttf
        | Format::Otf
        | Format::Woff
        | Format::Ff
        | Format::Pgm
        | Format::Pbm
        | Format::Xbm
        | Format::Xpm
        | Format::Sgi
        | Format::Ras
        | Format::Cur
        | Format::Heic
        | Format::Jp2
        | Format::Avif
        | Format::Jxl
        | Format::Dng
        | Format::Cr2
        | Format::Nef
        | Format::Arw
        | Format::Ply
        | Format::Off
        | Format::Xyz
        | Format::Pcd
        | Format::Obj
        | Format::Stl
        | Format::Wav
        | Format::Aiff
        | Format::Au
        | Format::Caf
        | Format::Flac
        | Format::Midi
        | Format::M4a
        | Format::Ase
        | Format::Gpl
        | Format::Aco
        | Format::Cube
        | Format::Y4m
        | Format::Mjpeg
        | Format::Avi
        | Format::Pdf
        | Format::Markdown
        | Format::Docx
        | Format::Pptx
        | Format::Epub
        | Format::Rtf
        | Format::Csv
        | Format::Tsv
        | Format::Xlsx
        | Format::JsonData
        | Format::Jsonl
        | Format::Yaml
        | Format::Toml
        | Format::XmlData
        | Format::Sql
        | Format::Xcstrings
        | Format::AppleStrings
        | Format::AndroidXml
        | Format::Arb
        | Format::Po
        | Format::Xliff
        | Format::Properties
        | Format::Ini
        | Format::Dotenv
        | Format::Ics
        | Format::Vcf
        | Format::Geojson
        | Format::GeojsonSeq
        | Format::Kml
        | Format::Kmz
        | Format::Gpx
        | Format::Topojson
        | Format::Wkt
        | Format::Polyline
        | Format::Shp
        | Format::Fasta
        | Format::Fastq
        | Format::Genbank
        | Format::Gff3
        | Format::Bed
        | Format::BioVcf
        | Format::Pdb
        | Format::Mmcif
        | Format::Sdf
        | Format::Dxf
        | Format::Gcode
        | Format::Hpgl
        | Format::Gerber
        | Format::Excellon
        | Format::KicadPcb
        | Format::Step
        | Format::Iges
        | Format::Dst
        | Format::MusicXml
        | Format::Mxl
        | Format::Abc
        | Format::LilyPond
        | Format::ChordPro
        | Format::Rtttl
        | Format::Mml
        | Format::MidCsv
        | Format::Zip
        | Format::Tar
        | Format::TarGz
        | Format::Gzip
        | Format::Cpio
        | Format::Ar
        | Format::Deb
        | Format::Whl
        | Format::Jar
        | Format::Eml
        | Format::Mbox
        | Format::Har
        | Format::Warc
        | Format::Rss
        | Format::Atom
        | Format::JsonFeed
        | Format::Opml
        | Format::Mhtml
        | Format::Syslog
        | Format::Cef
        | Format::Leef
        | Format::Clf
        | Format::Logfmt
        | Format::Otlp
        | Format::ChromeTrace
        | Format::Folded
        | Format::Prom
        | Format::Pem
        | Format::Der
        | Format::Csr
        | Format::Jwk
        | Format::Jwks
        | Format::Jwt
        | Format::SshKey
        | Format::Pgp
        | Format::Sbom
        | Format::Pcap
        | Format::Pcapng
        | Format::DnsZone
        | Format::Hosts
        | Format::Netflow
        | Format::Zeek
        | Format::Iptables
        | Format::Haproxy
        | Format::Nginx
        | Format::Dockerfile
        | Format::Compose
        | Format::K8s
        | Format::Terraform
        | Format::OpenApi
        | Format::Graphql
        | Format::Protobuf
        | Format::GhActions
        | Format::Helm
        | Format::Ofx
        | Format::Qif
        | Format::Mt940
        | Format::Camt053
        | Format::Pain001
        | Format::Nacha
        | Format::Beancount
        | Format::Ledger
        | Format::Xbrl
        | Format::Bibtex
        | Format::Ris
        | Format::CslJson
        | Format::Endnote
        | Format::Latex
        | Format::OrgMode
        | Format::Turtle
        | Format::JsonLd
        | Format::Graphml
        | Format::Gguf
        | Format::Safetensors
        | Format::Onnx
        | Format::Npy
        | Format::HfTokenizer
        | Format::ChatJsonl
        | Format::ModelCard
        | Format::MlEval
        | Format::PeftConfig
        | Format::Dicom
        | Format::Hl7
        | Format::FhirJson
        | Format::FhirNdjson
        | Format::Cda
        | Format::Edf
        | Format::Nifti
        | Format::Wfdb
        | Format::Astm
        | Format::Vox
        | Format::Bvh
        | Format::Tmx
        | Format::Ldtk
        | Format::Aseprite
        | Format::Bmfont
        | Format::Atlas
        | Format::Mtl
        | Format::Yarn
        | Format::Dbc
        | Format::CanAsc
        | Format::Candump
        | Format::Mcap
        | Format::Urdf
        | Format::GazeboSdf
        | Format::Nmea
        | Format::InfluxLp
        | Format::Waypoints => {
            let fallback = format!("preview.{}", format.extension());
            let effective_hint = hint.unwrap_or_else(|| Path::new(&fallback));
            process_bytes(bytes, Some(effective_hint), &[], Some(Format::Png), None)
                .ok()
                .map(|p| p.bytes)
        }
        _ => None,
    }
}

#[expect(clippy::too_many_lines, reason = "dispatches PNG preview generation for exported non-browser-native formats")]
fn preview_png_for_output(format: Format, bytes: &[u8]) -> Option<Vec<u8>> {
    match format {
        Format::Icns
        | Format::Tiff
        | Format::Tga
        | Format::Bmp
        | Format::Qoi
        | Format::Ppm
        | Format::Hdr
        | Format::Exr
        | Format::Pcx
        | Format::Fits
        | Format::Dds
        | Format::Ktx2
        | Format::Ff
        | Format::Pgm
        | Format::Pbm
        | Format::Xbm
        | Format::Xpm
        | Format::Sgi
        | Format::Ras
        | Format::Cur
        | Format::Heic
        | Format::Jp2
        | Format::Avif
        | Format::Jxl
        | Format::Dng
        | Format::Cr2
        | Format::Nef
        | Format::Arw
        | Format::Wav
        | Format::Aiff
        | Format::Au
        | Format::Caf
        | Format::Flac
        | Format::Midi
        | Format::M4a
        | Format::Ase
        | Format::Gpl
        | Format::Aco
        | Format::Y4m
        | Format::Mjpeg
        | Format::Avi
        | Format::Mp4
        | Format::Mov
        | Format::Pdf
        | Format::Markdown
        | Format::Docx
        | Format::Pptx
        | Format::Epub
        | Format::Rtf
        | Format::Csv
        | Format::Tsv
        | Format::Xlsx
        | Format::JsonData
        | Format::Jsonl
        | Format::Yaml
        | Format::Toml
        | Format::XmlData
        | Format::Sql
        | Format::Xcstrings
        | Format::AppleStrings
        | Format::AndroidXml
        | Format::Arb
        | Format::Po
        | Format::Xliff
        | Format::Properties
        | Format::Ini
        | Format::Dotenv
        | Format::Ics
        | Format::Vcf
        | Format::Geojson
        | Format::GeojsonSeq
        | Format::Kml
        | Format::Kmz
        | Format::Gpx
        | Format::Topojson
        | Format::Wkt
        | Format::Polyline
        | Format::Shp
        | Format::Fasta
        | Format::Fastq
        | Format::Genbank
        | Format::Gff3
        | Format::Bed
        | Format::BioVcf
        | Format::Pdb
        | Format::Mmcif
        | Format::Sdf
        | Format::Dxf
        | Format::Gcode
        | Format::Hpgl
        | Format::Gerber
        | Format::Excellon
        | Format::KicadPcb
        | Format::Step
        | Format::Iges
        | Format::Dst
        | Format::MusicXml
        | Format::Mxl
        | Format::Abc
        | Format::LilyPond
        | Format::ChordPro
        | Format::Rtttl
        | Format::Mml
        | Format::MidCsv
        | Format::Zip
        | Format::Tar
        | Format::TarGz
        | Format::Gzip
        | Format::Cpio
        | Format::Ar
        | Format::Deb
        | Format::Whl
        | Format::Jar
        | Format::Eml
        | Format::Mbox
        | Format::Har
        | Format::Warc
        | Format::Rss
        | Format::Atom
        | Format::JsonFeed
        | Format::Opml
        | Format::Mhtml
        | Format::Syslog
        | Format::Cef
        | Format::Leef
        | Format::Clf
        | Format::Logfmt
        | Format::Otlp
        | Format::ChromeTrace
        | Format::Folded
        | Format::Prom
        | Format::Pem
        | Format::Der
        | Format::Csr
        | Format::Jwk
        | Format::Jwks
        | Format::Jwt
        | Format::SshKey
        | Format::Pgp
        | Format::Sbom
        | Format::Pcap
        | Format::Pcapng
        | Format::DnsZone
        | Format::Hosts
        | Format::Netflow
        | Format::Zeek
        | Format::Iptables
        | Format::Haproxy
        | Format::Nginx
        | Format::Dockerfile
        | Format::Compose
        | Format::K8s
        | Format::Terraform
        | Format::OpenApi
        | Format::Graphql
        | Format::Protobuf
        | Format::GhActions
        | Format::Helm
        | Format::Ofx
        | Format::Qif
        | Format::Mt940
        | Format::Camt053
        | Format::Pain001
        | Format::Nacha
        | Format::Beancount
        | Format::Ledger
        | Format::Xbrl
        | Format::Bibtex
        | Format::Ris
        | Format::CslJson
        | Format::Endnote
        | Format::Latex
        | Format::OrgMode
        | Format::Turtle
        | Format::JsonLd
        | Format::Graphml
        | Format::Gguf
        | Format::Safetensors
        | Format::Onnx
        | Format::Npy
        | Format::HfTokenizer
        | Format::ChatJsonl
        | Format::ModelCard
        | Format::MlEval
        | Format::PeftConfig
        | Format::Dicom
        | Format::Hl7
        | Format::FhirJson
        | Format::FhirNdjson
        | Format::Cda
        | Format::Edf
        | Format::Nifti
        | Format::Wfdb
        | Format::Astm
        | Format::Vox
        | Format::Bvh
        | Format::Tmx
        | Format::Ldtk
        | Format::Aseprite
        | Format::Bmfont
        | Format::Atlas
        | Format::Mtl
        | Format::Yarn
        | Format::Dbc
        | Format::CanAsc
        | Format::Candump
        | Format::Mcap
        | Format::Urdf
        | Format::GazeboSdf
        | Format::Nmea
        | Format::InfluxLp
        | Format::Waypoints => {
            let fallback = format!("preview.{}", format.extension());
            process_bytes(
                bytes,
                Some(Path::new(&fallback)),
                &[],
                Some(Format::Png),
                None,
            )
            .ok()
            .map(|p| p.bytes)
        }
        _ => None,
    }
}

fn inspect_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmInspectRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid request JSON: {e}"))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(req.bytes_base64.trim())
        .map_err(|e| format!("invalid base64: {e}"))?;
    let hint = req.file_name.as_deref().map(Path::new);
    let info = inspect_bytes(&bytes, hint).map_err(|e| e.to_string())?;
    let preview_png_base64 = preview_png_for_inspect(info.format, &bytes, hint)
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p));
    Ok(serde_json::json!({
        "inspection": info,
        "previewPngBase64": preview_png_base64,
    }))
}

fn inspect_bin_inner(meta_json: &str, bytes: &[u8]) -> Result<(serde_json::Value, Vec<u8>), String> {
    let req: WasmInspectBinMeta = if meta_json.trim().is_empty() {
        WasmInspectBinMeta { file_name: None }
    } else {
        serde_json::from_str(meta_json).map_err(|e| format!("invalid meta JSON: {e}"))?
    };
    let hint = req.file_name.as_deref().map(Path::new);
    let info = inspect_bytes(bytes, hint).map_err(|e| e.to_string())?;
    let preview_png = preview_png_for_inspect(info.format, bytes, hint);
    let has_preview_png = preview_png.is_some();
    Ok((
        serde_json::json!({
            "inspection": info,
            "hasPreviewPng": has_preview_png,
        }),
        preview_png.unwrap_or_default(),
    ))
}

fn process_inner(request_json: &str) -> Result<WasmProcessResponse, String> {
    let req: WasmProcessRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid request JSON: {e}"))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(req.bytes_base64.trim())
        .map_err(|e| format!("invalid base64: {e}"))?;
    let hint = req.file_name.as_deref().map(Path::new);
    let res = process_bytes(&bytes, hint, &req.ops, req.target_format, req.quality)
        .map_err(|e| e.to_string())?;
    let preview_png_base64 = preview_png_for_output(res.output_format, &res.bytes)
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p));
    Ok(WasmProcessResponse {
        source_format: res.source_format,
        output_format: res.output_format,
        input_bytes: res.before.byte_size,
        output_bytes: res.after.byte_size,
        before: res.before,
        after: res.after,
        output_base64: base64::engine::general_purpose::STANDARD.encode(&res.bytes),
        preview_png_base64,
        applied_ops: res.applied_ops,
    })
}

fn process_bin_inner(meta_json: &str, bytes: &[u8]) -> Result<(serde_json::Value, Vec<u8>), String> {
    let req: WasmProcessBinMeta =
        serde_json::from_str(meta_json).map_err(|e| format!("invalid meta JSON: {e}"))?;
    let hint = req.file_name.as_deref().map(Path::new);
    let res = process_bytes(bytes, hint, &req.ops, req.target_format, req.quality)
        .map_err(|e| e.to_string())?;
    let preview_png_base64 = preview_png_for_output(res.output_format, &res.bytes)
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p));
    let meta = serde_json::json!({
        "sourceFormat": res.source_format,
        "outputFormat": res.output_format,
        "before": res.before,
        "after": res.after,
        "previewPngBase64": preview_png_base64,
        "inputBytes": res.before.byte_size,
        "outputBytes": res.after.byte_size,
        "appliedOps": res.applied_ops,
    });
    Ok((meta, res.bytes))
}

fn diff_bin_inner(
    meta_json: &str,
    before: &[u8],
    after: &[u8],
) -> Result<(serde_json::Value, Vec<u8>), String> {
    let req: WasmDiffBinMeta = if meta_json.trim().is_empty() {
        WasmDiffBinMeta {
            before_name: None,
            after_name: None,
        }
    } else {
        serde_json::from_str(meta_json).map_err(|e| format!("invalid diff meta JSON: {e}"))?
    };
    let res = diff_bytes(
        before,
        req.before_name.as_deref().map(Path::new),
        after,
        req.after_name.as_deref().map(Path::new),
    )
    .map_err(|e| e.to_string())?;
    let has_heatmap_png = res.heatmap_png.is_some();
    Ok((
        serde_json::json!({
            "diff": res.diff,
            "hasHeatmapPng": has_heatmap_png,
        }),
        res.heatmap_png.unwrap_or_default(),
    ))
}

fn diff_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmDiffRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid request JSON: {e}"))?;
    let before = base64::engine::general_purpose::STANDARD
        .decode(req.before_base64.trim())
        .map_err(|e| format!("invalid before base64: {e}"))?;
    let after = base64::engine::general_purpose::STANDARD
        .decode(req.after_base64.trim())
        .map_err(|e| format!("invalid after base64: {e}"))?;
    let res = diff_bytes(
        &before,
        req.before_name.as_deref().map(Path::new),
        &after,
        req.after_name.as_deref().map(Path::new),
    )
    .map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "diff": res.diff,
        "heatmapPngBase64": res.heatmap_png.map(|b| base64::engine::general_purpose::STANDARD.encode(b)),
    }))
}

fn decode_combine_items(items: &[WasmCombineItem]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        out.push((item.name.clone(), bytes));
    }
    Ok(out)
}

fn atlas_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmAtlasRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid atlas JSON: {e}"))?;
    let decoded = decode_combine_items(&req.items)?;
    let refs: Vec<CombineInput<'_>> = decoded
        .iter()
        .map(|(name, bytes)| CombineInput { name, bytes })
        .collect();
    let (png, manifest) = pack_atlas_bytes(&refs, Format::Png, req.padding, req.max_width)
        .map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "imageBase64": base64::engine::general_purpose::STANDARD.encode(png),
        "manifest": manifest,
    }))
}

fn contact_sheet_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmContactSheetRequest = serde_json::from_str(request_json)
        .map_err(|e| format!("invalid contact sheet JSON: {e}"))?;
    let decoded = decode_combine_items(&req.items)?;
    let refs: Vec<CombineInput<'_>> = decoded
        .iter()
        .map(|(name, bytes)| CombineInput { name, bytes })
        .collect();
    let bg = req
        .background
        .parse::<Rgba>()
        .unwrap_or_else(|_| Rgba::rgb(245, 244, 240));
    let fmt = req.format.unwrap_or(Format::Png);
    let (bytes, width, height) =
        contact_sheet_bytes(&refs, fmt, req.columns, req.cell_size, req.gap, bg)
            .map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "imageBase64": base64::engine::general_purpose::STANDARD.encode(bytes),
        "format": fmt,
        "width": width,
        "height": height,
    }))
}

fn bundle_zip_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmBundleRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid bundle JSON: {e}"))?;
    let mut entries = Vec::with_capacity(req.items.len());
    for item in &req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.path))?;
        entries.push(BundleEntry {
            path: item.path.clone(),
            input_bytes: if item.input_bytes > 0 {
                item.input_bytes
            } else {
                bytes.len()
            },
            bytes,
            format: item.format.clone(),
        });
    }
    let (zip_bytes, receipt) = create_zip_bundle(&entries);
    Ok(serde_json::json!({
        "zipBase64": base64::engine::general_purpose::STANDARD.encode(&zip_bytes),
        "zipBytes": zip_bytes.len(),
        "receipt": receipt,
    }))
}

fn compile_nl_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmCompileNlRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid prompt JSON: {e}"))?;
    let compiled = compile_natural_language_recipe(&req.prompt);
    serde_json::to_value(compiled).map_err(|e| e.to_string())
}

fn check_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmCheckRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid check JSON: {e}"))?;
    let mut results = Vec::with_capacity(req.items.len());
    let mut passed = 0usize;
    let mut fixed_count = 0usize;
    for item in &req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        let checked = check_bytes(&item.name, &bytes, &req.policy, req.fix)
            .map_err(|e| format!("{}: {e}", item.name))?;
        if checked.violations.is_empty() {
            passed += 1;
        }
        if checked.fixed {
            fixed_count += 1;
        }
        let fixed_base64 = checked
            .fixed_bytes
            .as_ref()
            .map(|b| base64::engine::general_purpose::STANDARD.encode(b));
        results.push(serde_json::json!({
            "name": checked.name,
            "format": checked.format,
            "beforeBytes": checked.before_bytes,
            "afterBytes": checked.after_bytes,
            "violations": checked.violations,
            "fixed": checked.fixed,
            "appliedFixes": checked.applied_fixes,
            "fixedBase64": fixed_base64,
        }));
    }
    Ok(serde_json::json!({
        "checkedFiles": results.len(),
        "passedFiles": passed,
        "fixedFiles": fixed_count,
        "results": results,
    }))
}

fn gif_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmGifRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid gif JSON: {e}"))?;
    let decoded = decode_combine_items(&req.items)?;
    let refs: Vec<CombineInput<'_>> = decoded
        .iter()
        .map(|(name, bytes)| CombineInput { name, bytes })
        .collect();
    let (gif, frames) = assemble_gif_bytes(&refs, req.fps).map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "gifBase64": base64::engine::general_purpose::STANDARD.encode(gif),
        "frames": frames,
    }))
}

fn apng_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmGifRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid apng JSON: {e}"))?;
    let decoded = decode_combine_items(&req.items)?;
    let refs: Vec<CombineInput<'_>> = decoded
        .iter()
        .map(|(name, bytes)| CombineInput { name, bytes })
        .collect();
    let (apng, frames) = assemble_apng_bytes(&refs, req.fps).map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "apngBase64": base64::engine::general_purpose::STANDARD.encode(apng),
        "frames": frames,
    }))
}

fn explode_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmInspectRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid explode JSON: {e}"))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(req.bytes_base64.trim())
        .map_err(|e| format!("invalid base64: {e}"))?;
    let hint = req.file_name.as_deref().map(Path::new);
    let exploded = explode_bytes(&bytes, hint).map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "sourceFormat": exploded.source_format,
        "zipBase64": base64::engine::general_purpose::STANDARD.encode(&exploded.zip_bytes),
        "zipBytes": exploded.zip_bytes.len(),
        "receipt": exploded.receipt,
    }))
}

fn error_json(message: &str) -> String {
    serde_json::json!({ "error": message }).to_string()
}

// ---------- Zero-import C-ABI WebAssembly exports (matches wrong.systems/stack ABI) ----------

thread_local! {
    static RESULT_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUT_BYTES: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static RESULT_ERR: RefCell<bool> = const { RefCell::new(false) };
}

fn set_result(s: String, is_err: bool) {
    RESULT_BUF.with(|buf| *buf.borrow_mut() = s.into_bytes());
    OUT_BYTES.with(|buf| buf.borrow_mut().clear());
    RESULT_ERR.with(|flag| *flag.borrow_mut() = is_err);
}

fn set_bin_result(meta_json: String, raw_bytes: Vec<u8>) {
    RESULT_BUF.with(|buf| *buf.borrow_mut() = meta_json.into_bytes());
    OUT_BYTES.with(|buf| *buf.borrow_mut() = raw_bytes);
    RESULT_ERR.with(|flag| *flag.borrow_mut() = false);
}

#[allow(unsafe_code)]
fn read_input_bytes<'a>(ptr: *const u8, len: usize) -> Result<&'a [u8], String> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err("null input pointer".to_owned());
    }
    // SAFETY: Caller allocated `[ptr, ptr+len)` via `export2_alloc` in linear memory.
    Ok(unsafe { std::slice::from_raw_parts(ptr, len) })
}

#[allow(unsafe_code)]
fn read_input_str(ptr: *const u8, len: usize) -> Result<String, String> {
    let slice = read_input_bytes(ptr, len)?;
    std::str::from_utf8(slice)
        .map(ToOwned::to_owned)
        .map_err(|e| format!("invalid UTF-8 input: {e}"))
}

/// Allocates a linear-memory byte buffer of length `len` for passing UTF-8 JSON requests into WASM.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// Releases a buffer previously allocated via [`export2_alloc`].
///
/// # Safety
///
/// `ptr` must have been returned by [`export2_alloc`] with the same `len` and must not be freed twice.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn export2_dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        // SAFETY: `ptr` and `len.max(1)` match the allocation made by `export2_alloc`.
        let _ = unsafe { Vec::from_raw_parts(ptr, 0, len.max(1)) };
    }
}

/// Returns a pointer to the last result payload in linear memory.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_result_ptr() -> *const u8 {
    RESULT_BUF.with(|buf| buf.borrow().as_ptr())
}

/// Returns the byte length of the last result payload.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_result_len() -> usize {
    RESULT_BUF.with(|buf| buf.borrow().len())
}

/// Returns a pointer to the raw binary output buffer produced by `*_bin` entrypoints.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_out_bytes_ptr() -> *const u8 {
    OUT_BYTES.with(|buf| buf.borrow().as_ptr())
}

/// Returns the byte length of the raw binary output buffer produced by `*_bin` entrypoints.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_out_bytes_len() -> usize {
    OUT_BYTES.with(|buf| buf.borrow().len())
}

/// Returns `1` if the last call produced an error, or `0` on success.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_result_is_err() -> i32 {
    RESULT_ERR.with(|flag| i32::from(*flag.borrow()))
}

fn dispatch_c_abi(ptr: *const u8, len: usize, f: impl FnOnce(&str) -> Result<String, String>) {
    match read_input_str(ptr, len).and_then(|s| f(&s)) {
        Ok(json) => set_result(json, false),
        Err(msg) => set_result(error_json(&msg), true),
    }
}

/// Zero-Base64 binary C-ABI entrypoint for `inspect`.
/// Metadata JSON is written to `RESULT_BUF`; optional preview PNG bytes are written to `OUT_BYTES`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_inspect_bin(
    meta_ptr: *const u8,
    meta_len: usize,
    data_ptr: *const u8,
    data_len: usize,
) {
    let run = || -> Result<(String, Vec<u8>), String> {
        let meta = read_input_str(meta_ptr, meta_len)?;
        let bytes = read_input_bytes(data_ptr, data_len)?;
        let (val, out_bytes) = inspect_bin_inner(&meta, bytes)?;
        let json = serde_json::to_string(&val).map_err(|e| e.to_string())?;
        Ok((json, out_bytes))
    };
    match run() {
        Ok((json, out_bytes)) => set_bin_result(json, out_bytes),
        Err(msg) => set_result(error_json(&msg), true),
    }
}

/// Zero-Base64 binary C-ABI entrypoint for `process`.
/// Response metadata JSON is written to `RESULT_BUF`; raw output asset bytes are written to `OUT_BYTES`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_process_bin(
    meta_ptr: *const u8,
    meta_len: usize,
    data_ptr: *const u8,
    data_len: usize,
) {
    let run = || -> Result<(String, Vec<u8>), String> {
        let meta = read_input_str(meta_ptr, meta_len)?;
        let bytes = read_input_bytes(data_ptr, data_len)?;
        let (val, out_bytes) = process_bin_inner(&meta, bytes)?;
        let json = serde_json::to_string(&val).map_err(|e| e.to_string())?;
        Ok((json, out_bytes))
    };
    match run() {
        Ok((json, out_bytes)) => set_bin_result(json, out_bytes),
        Err(msg) => set_result(error_json(&msg), true),
    }
}

/// Zero-Base64 binary C-ABI entrypoint for `diff`.
/// Diff metrics JSON is written to `RESULT_BUF`; optional heatmap PNG bytes are written to `OUT_BYTES`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_diff_bin(
    meta_ptr: *const u8,
    meta_len: usize,
    before_ptr: *const u8,
    before_len: usize,
    after_ptr: *const u8,
    after_len: usize,
) {
    let run = || -> Result<(String, Vec<u8>), String> {
        let meta = read_input_str(meta_ptr, meta_len)?;
        let before = read_input_bytes(before_ptr, before_len)?;
        let after = read_input_bytes(after_ptr, after_len)?;
        let (val, out_bytes) = diff_bin_inner(&meta, before, after)?;
        let json = serde_json::to_string(&val).map_err(|e| e.to_string())?;
        Ok((json, out_bytes))
    };
    match run() {
        Ok((json, out_bytes)) => set_bin_result(json, out_bytes),
        Err(msg) => set_result(error_json(&msg), true),
    }
}

/// C-ABI WASM entrypoint for `inspect`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_inspect(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = inspect_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// C-ABI WASM entrypoint for `process`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_process(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = process_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// C-ABI WASM entrypoint for `diff`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_diff(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = diff_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// C-ABI WASM entrypoint for `pack_atlas`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_atlas(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = atlas_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// C-ABI WASM entrypoint for `contact_sheet`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_contact_sheet(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = contact_sheet_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// C-ABI WASM entrypoint for `assemble_gif`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_gif(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = gif_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// C-ABI WASM entrypoint for `check_bytes` (Asset Budget Linter + Auto-Fix).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_check(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = check_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// C-ABI WASM entrypoint for `create_zip_bundle` (ZIP + SHA-256 receipt).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_bundle_zip(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = bundle_zip_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// C-ABI WASM entrypoint for `compile_natural_language_recipe`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_compile_nl(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = compile_nl_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// C-ABI WASM entrypoint for `assemble_apng_bytes` (lossless Animated PNG).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_apng(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = apng_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// JSON request payload for [`doc_merge_json`].
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmDocMergeRequest {
    /// Input document assets (`PDF`, `DOCX`, `PPTX`, `EPUB`, `Markdown`, `RTF`) to merge into one PDF.
    pub items: Vec<WasmCombineItem>,
}

/// Merges multiple document assets into a single multi-page PDF 1.4 with a live preview PNG.
#[must_use]
pub fn doc_merge_json(request_json: &str) -> String {
    match doc_merge_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

fn doc_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmDocMergeRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid request JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("doc_merge requires at least one document item".to_owned());
    }
    let mut decoded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        decoded.push((item.name, bytes));
    }
    let refs: Vec<(&[u8], Option<&Path>)> = decoded
        .iter()
        .map(|(name, bytes)| (bytes.as_slice(), Some(Path::new(name.as_str()))))
        .collect();
    let pdf_bytes = merge_documents_to_pdf(&refs).map_err(|e| e.to_string())?;
    let info = inspect_bytes(&pdf_bytes, Some(Path::new("merged.pdf"))).map_err(|e| e.to_string())?;
    let preview_png = preview_png_for_output(Format::Pdf, &pdf_bytes)
        .map(|png| base64::engine::general_purpose::STANDARD.encode(png));
    let doc = info.document.as_ref();
    Ok(serde_json::json!({
        "format": "pdf",
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&pdf_bytes),
        "previewPngBase64": preview_png,
        "byteSize": pdf_bytes.len(),
        "inputCount": decoded.len(),
        "pageCount": doc.map_or(1, |d| d.page_count),
        "wordCount": doc.map_or(0, |d| d.word_count),
        "embeddedImages": doc.map_or(0, |d| d.embedded_images),
    }))
}

/// C-ABI WASM entrypoint for `explode_bytes` (1-to-N PSD/SVG/GIF/Lottie/document split into `.zip` + SHA-256 receipt).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_explode(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = explode_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// Merges multiple datasets into a single multi-sheet Excel `.xlsx` workbook with a live preview PNG.
#[must_use]
pub fn data_merge_json(request_json: &str) -> String {
    match data_merge_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

fn data_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmDocMergeRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid request JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("data_merge requires at least one dataset item".to_owned());
    }
    let mut decoded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        decoded.push((item.name, bytes));
    }
    let refs: Vec<(&[u8], Option<&Path>)> = decoded
        .iter()
        .map(|(name, bytes)| (bytes.as_slice(), Some(Path::new(name.as_str()))))
        .collect();
    let xlsx_bytes = merge_data_to_xlsx(&refs).map_err(|e| e.to_string())?;
    let info =
        inspect_bytes(&xlsx_bytes, Some(Path::new("merged.xlsx"))).map_err(|e| e.to_string())?;
    let preview_png = preview_png_for_output(Format::Xlsx, &xlsx_bytes)
        .map(|png| base64::engine::general_purpose::STANDARD.encode(png));
    let data = info.data.as_ref();
    Ok(serde_json::json!({
        "format": "xlsx",
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&xlsx_bytes),
        "previewPngBase64": preview_png,
        "byteSize": xlsx_bytes.len(),
        "inputCount": decoded.len(),
        "sheetNames": data.map_or_else(Vec::new, |d| d.sheet_names.clone()),
        "rowCount": data.map_or(0, |d| d.row_count),
        "columnCount": data.map_or(0, |d| d.column_count),
    }))
}

/// C-ABI WASM entrypoint for `merge_documents_to_pdf` (N-to-1 multi-document PDF merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_doc_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = doc_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// C-ABI WASM entrypoint for `merge_data_to_xlsx` (N-to-1 multi-sheet Excel `.xlsx` merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_data_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = data_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WasmLocMergeRequest {
    items: Vec<WasmCombineItem>,
    #[serde(default)]
    target_format: Option<Format>,
}

/// Merges multiple localization or config catalogs into one unified target catalog with live preview PNG.
#[must_use]
pub fn loc_merge_json(request_json: &str) -> String {
    match loc_merge_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

fn loc_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid request JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("loc_merge requires at least one catalog item".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::Xcstrings);
    let mut decoded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        decoded.push((item.name, bytes));
    }
    let refs: Vec<(&[u8], Option<&Path>)> = decoded
        .iter()
        .map(|(name, bytes)| (bytes.as_slice(), Some(Path::new(name.as_str()))))
        .collect();
    let merged_bytes = merge_localizations(&refs, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = preview_png_for_output(target, &merged_bytes)
        .map(|png| base64::engine::general_purpose::STANDARD.encode(png));
    let loc = info.localization.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": decoded.len(),
        "entryCount": loc.map_or(0, |l| l.entry_count),
        "locales": loc.map_or_else(Vec::new, |l| l.locales.clone()),
        "missingTranslations": loc.map_or(0, |l| l.missing_translations),
    }))
}

/// C-ABI WASM entrypoint for `merge_localizations` (N-to-1 multi-locale catalog merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_loc_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = loc_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// Merges multiple geospatial layers into one unified target map/layer with a live cartographic preview PNG.
#[must_use]
pub fn geo_merge_json(request_json: &str) -> String {
    match geo_merge_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

fn geo_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid request JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("geo_merge requires at least one geospatial item".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::Geojson);
    let mut decoded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        decoded.push((item.name, bytes));
    }
    let refs: Vec<(&[u8], Option<&Path>)> = decoded
        .iter()
        .map(|(name, bytes)| (bytes.as_slice(), Some(Path::new(name.as_str()))))
        .collect();
    let merged_bytes = merge_geo(&refs, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let geo = info.geo.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": decoded.len(),
        "featureCount": geo.map_or(0, |g| g.feature_count),
        "vertexCount": geo.map_or(0, |g| g.vertex_count),
        "totalLengthKm": geo.map_or(0.0, |g| g.total_length_km),
        "totalAreaKm2": geo.map_or(0.0, |g| g.total_area_km2),
    }))
}

/// C-ABI WASM entrypoint for `merge_geo` (N-to-1 multi-layer geospatial merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_geo_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = geo_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// Merges multiple scientific, bioinformatics, or molecular files into one unified output with a live preview PNG.
#[must_use]
pub fn bio_merge_json(request_json: &str) -> String {
    match bio_merge_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

fn bio_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid request JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("bio_merge requires at least one scientific/bio item".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::Fasta);
    let mut decoded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        decoded.push((item.name, bytes));
    }
    let refs: Vec<(&[u8], Option<&Path>)> = decoded
        .iter()
        .map(|(name, bytes)| (bytes.as_slice(), Some(Path::new(name.as_str()))))
        .collect();
    let merged_bytes = merge_bio(&refs, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let bio = info.bio.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": decoded.len(),
        "recordCount": bio.map_or(0, |b| b.record_count),
        "totalBpOrAa": bio.map_or(0, |b| b.total_bp_or_aa),
        "atomCount": bio.map_or(0, |b| b.atom_count),
        "molecularFormula": bio.and_then(|b| b.molecular_formula.clone()),
    }))
}

/// C-ABI WASM entrypoint for `merge_bio` (N-to-1 scientific/bio merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_bio_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = bio_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// Merges multiple 2D CAD, PCB, or CAM files into one unified stackup with a live blueprint preview PNG.
#[must_use]
pub fn cad_merge_json(request_json: &str) -> String {
    match cad_merge_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

fn cad_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid cad merge JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("cad_merge requires at least one CAD/PCB/CAM item".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::Dxf);
    let mut decoded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        decoded.push((item.name, bytes));
    }
    let merged_bytes = merge_cad(&decoded, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let cad = info.cad.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": decoded.len(),
        "entityCount": cad.map_or(0, |c| c.entity_count),
        "layerCount": cad.map_or(0, |c| c.layer_count),
        "widthMm": cad.map_or(0.0, |c| c.width_mm),
        "heightMm": cad.map_or(0.0, |c| c.height_mm),
        "cutLengthMm": cad.map_or(0.0, |c| c.cut_length_mm),
    }))
}

/// C-ABI WASM entrypoint for `merge_cad` (N-to-1 CAD/PCB/CAM stackup merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_cad_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = cad_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

/// JSON bridge for `merge_music`: combines multiple music/MIDI/notation files into one score.
#[must_use]
pub fn music_merge_json(request_json: &str) -> String {
    match music_merge_inner(request_json) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| error_json(&e.to_string())),
        Err(msg) => error_json(&msg),
    }
}

fn music_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid music merge JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("music_merge requires at least one music item".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::Midi);
    let mut loaded: Vec<(Format, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        let fmt = Format::detect(Some(Path::new(&item.name)), &bytes).map_err(|e| e.to_string())?;
        loaded.push((fmt, bytes));
    }
    let slices: Vec<(Format, &[u8])> = loaded.iter().map(|(f, b)| (*f, b.as_slice())).collect();
    let merged_bytes = merge_music(&slices, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let music = info.music.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": loaded.len(),
        "trackCount": music.map_or(0, |m| m.track_count),
        "noteCount": music.map_or(0, |m| m.note_count),
        "durationSecs": music.map_or(0.0, |m| m.duration_secs),
        "tempoBpm": music.map_or(120.0, |m| m.tempo_bpm),
    }))
}

/// C-ABI WASM entrypoint for `merge_music` (N-to-1 music/MIDI multi-track merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_music_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = music_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

fn archive_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest = serde_json::from_str(request_json)
        .map_err(|e| format!("invalid archive merge JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("archive_merge requires at least one archive item".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::Zip);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        loaded.push((item.name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged_bytes = merge_archives(&slices, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let arch = info.archive.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": loaded.len(),
        "entryCount": arch.map_or(0, |a| a.entry_count),
        "uncompressedBytes": arch.map_or(0, |a| a.uncompressed_bytes),
        "rootSha256": arch.map_or_else(String::new, |a| a.root_sha256.clone()),
    }))
}

/// C-ABI WASM entrypoint for `merge_archives` (N-to-1 archive/package merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_archive_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = archive_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

fn web_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest = serde_json::from_str(request_json)
        .map_err(|e| format!("invalid web merge JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("web_merge requires at least one mail, feed, or web capture item".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::Mbox);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        loaded.push((item.name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged_bytes = merge_web(&slices, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let web = info.web.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": loaded.len(),
        "itemCount": web.map_or(0, |w| w.item_count),
        "attachmentCount": web.map_or(0, |w| w.attachment_count),
        "piiFindings": web.map_or(0, |w| w.pii_findings),
        "trackingFindings": web.map_or(0, |w| w.tracking_findings),
        "totalDurationMs": web.map_or(0.0, |w| w.total_duration_ms),
    }))
}

/// C-ABI WASM entrypoint for `merge_web` (N-to-1 email, feed, and web capture merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_web_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = web_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

fn log_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest = serde_json::from_str(request_json)
        .map_err(|e| format!("invalid log merge JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("log_merge requires at least one log, trace, metric, or flamegraph item".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::Logfmt);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        loaded.push((item.name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged_bytes = merge_logs(&slices, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let log = info.log.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": loaded.len(),
        "entryCount": log.map_or(0, |l| l.entry_count),
        "errorCount": log.map_or(0, |l| l.error_count),
        "piiFindings": log.map_or(0, |l| l.pii_findings),
        "p95Ms": log.and_then(|l| l.p95_ms),
    }))
}

/// C-ABI WASM entrypoint for `merge_logs` (N-to-1 logs, traces, flamegraphs, and metrics merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_log_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = log_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

fn sec_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest = serde_json::from_str(request_json)
        .map_err(|e| format!("invalid security merge JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("sec_merge requires at least one security artifact".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::Pem);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        loaded.push((item.name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged_bytes = merge_security(&slices, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let sec = info.security.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": loaded.len(),
        "itemCount": sec.map_or(0, |s| s.item_count),
        "privateKeyCount": sec.map_or(0, |s| s.private_key_count),
        "expiredCount": sec.map_or(0, |s| s.expired_count),
    }))
}

/// C-ABI WASM entrypoint for `merge_security` (N-to-1 cert chains, JWKS, SSH keys, or SBOM merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_sec_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = sec_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

fn net_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest = serde_json::from_str(request_json)
        .map_err(|e| format!("invalid network merge JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("net_merge requires at least one network file".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::Pcap);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        loaded.push((item.name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged_bytes = merge_network(&slices, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let net = info.network.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": loaded.len(),
        "recordCount": net.map_or(0, |n| n.record_count),
        "totalBytes": net.map_or(0, |n| n.total_bytes),
    }))
}

/// C-ABI WASM entrypoint for `merge_network` (N-to-1 packet captures, flows, DNS zones, or proxy merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_net_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = net_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

fn devops_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest = serde_json::from_str(request_json)
        .map_err(|e| format!("invalid devops merge JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("devops_merge requires at least one DevOps, IaC, or schema item".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::K8s);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        loaded.push((item.name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged_bytes = merge_devops(&slices, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let dev = info.devops.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": loaded.len(),
        "itemCount": dev.map_or(0, |d| d.item_count),
        "secretFindings": dev.map_or(0, |d| d.secret_findings.len()),
        "securityFindings": dev.map_or(0, |d| d.security_findings.len()),
    }))
}

/// C-ABI WASM entrypoint for `merge_devops` (N-to-1 `DevOps`, `K8s`, Compose, Terraform, or API schema merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_devops_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = devops_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

fn fin_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest = serde_json::from_str(request_json)
        .map_err(|e| format!("invalid finance merge JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("fin_merge requires at least one financial file".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::Ofx);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        loaded.push((item.name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged_bytes = merge_finance(&slices, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let fin = info.finance.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": loaded.len(),
        "transactionCount": fin.map_or(0, |f| f.transaction_count),
        "netCashflow": fin.map_or(0.0, |f| f.net_cashflow),
        "piiFindings": fin.map_or(0, |f| f.pii_findings.len()),
    }))
}

/// C-ABI WASM entrypoint for `merge_finance` (N-to-1 bank statement, payment batch, ledger, or XBRL merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_fin_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = fin_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

fn acad_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest = serde_json::from_str(request_json)
        .map_err(|e| format!("invalid academic merge JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("acad_merge requires at least one academic or knowledge-graph file".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::Bibtex);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        loaded.push((item.name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged_bytes = merge_academic(&slices, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let acad = info.academic.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": loaded.len(),
        "citationCount": acad.map_or(0, |a| a.citation_count),
        "tripleCount": acad.map_or(0, |a| a.triple_count),
        "nodeCount": acad.map_or(0, |a| a.node_count),
        "edgeCount": acad.map_or(0, |a| a.edge_count),
    }))
}

/// C-ABI WASM entrypoint for `merge_academic` (N-to-1 bibliography, manuscript, or knowledge-graph merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_acad_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = acad_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

fn ml_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest = serde_json::from_str(request_json)
        .map_err(|e| format!("invalid ML merge JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("ml_merge requires at least one AI/ML file".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::ChatJsonl);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        loaded.push((item.name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged_bytes = merge_ml(&slices, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let ml = info.ml.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": loaded.len(),
        "tensorCount": ml.map_or(0, |m| m.tensor_count),
        "totalParams": ml.map_or(0, |m| m.total_params),
        "exampleCount": ml.map_or(0, |m| m.example_count),
        "vocabSize": ml.map_or(0, |m| m.vocab_size),
    }))
}

/// C-ABI WASM entrypoint for `merge_ml` (N-to-1 AI/ML dataset, weight-header, tokenizer, or eval merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_ml_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = ml_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

fn med_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest = serde_json::from_str(request_json)
        .map_err(|e| format!("invalid medical merge JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("med_merge requires at least one medical file".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::FhirJson);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        loaded.push((item.name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged_bytes = merge_med(&slices, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let med = info.med.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": loaded.len(),
        "patientCount": med.map_or(0, |m| m.patient_count),
        "observationCount": med.map_or(0, |m| m.observation_count),
        "abnormalCount": med.map_or(0, |m| m.abnormal_count),
        "channelCount": med.map_or(0, |m| m.channel_count),
    }))
}

/// C-ABI WASM entrypoint for `merge_med` (N-to-1 clinical record, HL7/FHIR/ASTM, or imaging metadata merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_med_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = med_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

fn game_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest = serde_json::from_str(request_json)
        .map_err(|e| format!("invalid game merge JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("game_merge requires at least one game asset".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::Atlas);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        loaded.push((item.name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged_bytes = merge_game(&slices, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let game = info.game.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": loaded.len(),
        "layerCount": game.map_or(0, |g| g.layer_count),
        "regionCount": game.map_or(0, |g| g.region_count),
        "materialCount": game.map_or(0, |g| g.material_count),
        "nodeCount": game.map_or(0, |g| g.node_count),
    }))
}

/// C-ABI WASM entrypoint for `merge_game` (N-to-1 game atlas, material, tilemap, voxel, or dialogue merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_game_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = game_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

fn telemetry_merge_inner(request_json: &str) -> Result<serde_json::Value, String> {
    let req: WasmLocMergeRequest = serde_json::from_str(request_json)
        .map_err(|e| format!("invalid telemetry merge JSON: {e}"))?;
    if req.items.is_empty() {
        return Err("telemetry_merge requires at least one telemetry asset".to_owned());
    }
    let target = req.target_format.unwrap_or(Format::Candump);
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(req.items.len());
    for item in req.items {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(item.bytes_base64.trim())
            .map_err(|e| format!("invalid base64 for {}: {e}", item.name))?;
        loaded.push((item.name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged_bytes = merge_telemetry(&slices, target).map_err(|e| e.to_string())?;
    let fallback_name = format!("merged.{}", target.extension());
    let info = inspect_bytes(&merged_bytes, Some(Path::new(&fallback_name)))
        .map_err(|e| e.to_string())?;
    let preview_png = if target == Format::Png {
        Some(base64::engine::general_purpose::STANDARD.encode(&merged_bytes))
    } else if target == Format::Svg {
        process_bytes(
            &merged_bytes,
            Some(Path::new("merged.svg")),
            &[],
            Some(Format::Png),
            None,
        )
        .ok()
        .map(|p| base64::engine::general_purpose::STANDARD.encode(p.bytes))
    } else {
        preview_png_for_output(target, &merged_bytes)
            .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
    };
    let telem = info.telemetry.as_ref();
    Ok(serde_json::json!({
        "format": target,
        "outputBase64": base64::engine::general_purpose::STANDARD.encode(&merged_bytes),
        "previewPngBase64": preview_png,
        "byteSize": merged_bytes.len(),
        "inputCount": loaded.len(),
        "messageCount": telem.map_or(0, |t| t.message_count),
        "signalCount": telem.map_or(0, |t| t.signal_count),
        "linkCount": telem.map_or(0, |t| t.link_count),
        "errorCount": telem.map_or(0, |t| t.error_count),
    }))
}

/// C-ABI WASM entrypoint for `merge_telemetry` (N-to-1 CAN, ROS MCAP, URDF, NMEA, or Influx telemetry merge).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn export2_telemetry_merge(ptr: *const u8, len: usize) {
    dispatch_c_abi(ptr, len, |s| {
        let v = telemetry_merge_inner(s)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_bridge_inspects_recolors_and_combines() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><rect width="32" height="32" fill="#ff0000"/></svg>"##;
        let b64 = base64::engine::general_purpose::STANDARD.encode(svg.as_bytes());
        let proc_req = serde_json::json!({
            "bytesBase64": b64,
            "fileName": "icon.svg",
            "ops": [
                { "op": "recolor", "from": "#ff0000", "to": "#1d4ed8", "tolerance": 0.25 },
                { "op": "stamp", "text": "V2", "anchor": "bottom-right", "scale": 1 }
            ],
            "targetFormat": "icns"
        });
        let raw = process_json(&proc_req.to_string());
        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
        assert_eq!(parsed["outputFormat"], "icns");
        assert!(parsed["previewPngBase64"].is_string());

        let atlas_req = serde_json::json!({
            "items": [
                { "name": "a.svg", "bytesBase64": b64 },
                { "name": "b.svg", "bytesBase64": b64 }
            ],
            "padding": 4,
            "maxWidth": 256
        });
        let atlas_raw = atlas_json(&atlas_req.to_string());
        let atlas_val: serde_json::Value = serde_json::from_str(&atlas_raw).unwrap_or_default();
        assert_eq!(atlas_val["manifest"]["sprites"].as_array().map(Vec::len), Some(2));
    }

    #[test]
    fn binary_entrypoints_match_json_outputs() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><rect width="32" height="32" fill="#ff0000"/></svg>"##;
        let (insp_meta, insp_preview) =
            inspect_bin_inner(r#"{"fileName":"icon.svg"}"#, svg).unwrap_or_default();
        assert_eq!(insp_meta["inspection"]["format"], "svg");
        assert_eq!(insp_preview.len(), 0);

        let (proc_meta, png_bytes) = process_bin_inner(
            r#"{"fileName":"icon.svg","ops":[],"targetFormat":"png"}"#,
            svg,
        )
        .unwrap_or_default();
        assert_eq!(proc_meta["outputFormat"], "png");
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        let (diff_meta, heatmap_png) = diff_bin_inner(
            r#"{"beforeName":"a.png","afterName":"b.png"}"#,
            &png_bytes,
            &png_bytes,
        )
        .unwrap_or_default();
        assert_eq!(diff_meta["hasHeatmapPng"], true);
        assert!(heatmap_png.starts_with(b"\x89PNG\r\n\x1a\n"));
    }
}
