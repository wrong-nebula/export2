//! Deterministic single-file and parallel batch execution engine.

#[cfg(feature = "native")]
use std::fs;
use std::path::Path;
#[cfg(feature = "native")]
use std::path::PathBuf;
#[cfg(feature = "native")]
use std::process::Command;
#[cfg(feature = "native")]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(feature = "native")]
use std::time::Instant;

#[cfg(feature = "native")]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
#[cfg(feature = "native")]
use walkdir::WalkDir;

use crate::engines::{
    academic, archive, audio, bio, cad, codegen, data, devops, document, finance, font,
    formats_ext, game, geo, glb, localization, logs, lottie, med, mesh_pro, ml, music, network,
    palette, photo, psd, raster, security, subtitle, svg, telemetry, video, web,
};
use crate::error::{Error, Result};
use crate::format::Format;
use crate::inspect::AssetInspection;
#[cfg(feature = "native")]
use crate::recipe::{OutputSpec, Recipe};
use crate::recipe::Operation;

#[cfg(feature = "native")]
static EXEC_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Execution options controlling opt-in features, concurrency bounds, timeouts, and atomic writes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProcessOptions {
    /// Whether `exec` plugin steps are permitted to spawn external binaries.
    pub allow_exec: bool,
    /// Optional concurrency cap (`--jobs N`) for parallel batch recipe runs.
    pub max_jobs: Option<usize>,
    /// Skip files whose resolved output already exists on disk with non-zero bytes.
    pub skip_existing: bool,
    /// Write outputs to a sibling temp file and atomically rename into place on success.
    pub atomic_write: bool,
    /// Optional per-transcode wall-clock timeout in seconds for native video jobs.
    pub timeout_secs: Option<u64>,
    /// Optional per-process `FFmpeg` thread cap (`-threads N`).
    pub video_threads: Option<u32>,
}

/// Controls whether a batch run writes output files or only simulates execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExecutionMode {
    /// Execute transformations and write output files to disk.
    Apply,
    /// Discover matching files and report planned outputs without writing files.
    DryRun,
}

/// Output of transforming a single in-memory asset.
#[derive(Debug, Clone)]
pub struct ProcessedAsset {
    /// Source format detected before processing.
    pub source_format: Format,
    /// Output format produced.
    pub output_format: Format,
    /// Encoded output file bytes.
    pub bytes: Vec<u8>,
    /// Inspection snapshot of the input asset.
    pub before: AssetInspection,
    /// Inspection snapshot of the output asset.
    pub after: AssetInspection,
    /// Human-readable log of operations applied.
    pub applied_ops: Vec<String>,
    /// Processing duration in milliseconds.
    pub elapsed_ms: u64,
}

/// Per-file outcome record from a batch or watch run.
#[cfg(feature = "native")]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileReport {
    /// Input file path.
    pub input: PathBuf,
    /// Output file path.
    pub output: PathBuf,
    /// Rule name that matched this file.
    pub rule: String,
    /// Source format.
    pub source_format: Format,
    /// Output format.
    pub output_format: Format,
    /// Input byte length.
    pub input_bytes: usize,
    /// Output byte length (`0` on dry-run).
    pub output_bytes: usize,
    /// Operations applied (or planned on dry-run).
    pub applied_ops: Vec<String>,
    /// Elapsed processing time in milliseconds.
    pub elapsed_ms: u64,
    /// Whether this record was produced in dry-run mode.
    pub dry_run: bool,
}

/// Summary report returned after running a [`Recipe`] over a path or directory.
#[cfg(feature = "native")]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BatchReport {
    /// Successfully processed (or dry-run matched) files.
    pub processed: Vec<FileReport>,
    /// Files skipped because they were unsupported or matched no rule.
    pub skipped: Vec<PathBuf>,
    /// Files that failed processing along with their error message.
    pub failed: Vec<FileFailure>,
}

/// Failure details for a single file during a batch run.
#[cfg(feature = "native")]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileFailure {
    /// Input file path that failed.
    pub input: PathBuf,
    /// Error message explaining the failure.
    pub error: String,
}

/// Inspects an asset from raw bytes and an optional filename hint.
///
/// # Errors
///
/// Returns [`Error::UnsupportedFormat`] or [`Error::Codec`] if the asset cannot be decoded.
pub fn inspect_bytes(bytes: &[u8], path_hint: Option<&Path>) -> Result<AssetInspection> {
    let format = Format::detect(path_hint, bytes)?;
    inspect_bytes_as(format, bytes)
}

#[expect(clippy::too_many_lines, reason = "dispatches inspection across all 109 core formats")]
fn inspect_bytes_as(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    match format {
        Format::Png
        | Format::Jpeg
        | Format::Webp
        | Format::Gif
        | Format::Apng
        | Format::Bmp
        | Format::Qoi
        | Format::Ppm
        | Format::Hdr
        | Format::Exr
        | Format::Pcx
        | Format::Fits
        | Format::Dds
        | Format::Ktx2
        | Format::Ico
        | Format::Cur
        | Format::Icns
        | Format::Tiff
        | Format::Tga
        | Format::Ff
        | Format::Pgm
        | Format::Pbm
        | Format::Xbm
        | Format::Xpm
        | Format::Sgi
        | Format::Ras
        | Format::Heic
        | Format::Jp2
        | Format::Avif
        | Format::Jxl
        | Format::Dng
        | Format::Cr2
        | Format::Nef
        | Format::Arw => raster::inspect(bytes, format),
        Format::Pdf
        | Format::Markdown
        | Format::Docx
        | Format::Pptx
        | Format::Epub
        | Format::Rtf => document::inspect(format, bytes),
        Format::Csv
        | Format::Tsv
        | Format::Xlsx
        | Format::JsonData
        | Format::Jsonl
        | Format::Yaml
        | Format::Toml
        | Format::XmlData
        | Format::Sql => data::inspect(format, bytes),
        Format::Xcstrings
        | Format::AppleStrings
        | Format::AndroidXml
        | Format::Arb
        | Format::Po
        | Format::Xliff
        | Format::Properties
        | Format::Ini
        | Format::Dotenv
        | Format::Ics
        | Format::Vcf => localization::inspect(format, bytes),
        Format::Geojson
        | Format::GeojsonSeq
        | Format::Kml
        | Format::Kmz
        | Format::Gpx
        | Format::Topojson
        | Format::Wkt
        | Format::Polyline
        | Format::Shp => geo::inspect(format, bytes),
        Format::Fasta
        | Format::Fastq
        | Format::Genbank
        | Format::Gff3
        | Format::Bed
        | Format::BioVcf
        | Format::Pdb
        | Format::Mmcif
        | Format::Sdf => bio::inspect(format, bytes),
        Format::Dxf
        | Format::Gcode
        | Format::Hpgl
        | Format::Gerber
        | Format::Excellon
        | Format::KicadPcb
        | Format::Step
        | Format::Iges
        | Format::Dst => cad::inspect(format, bytes),
        Format::Midi
        | Format::MusicXml
        | Format::Mxl
        | Format::Abc
        | Format::LilyPond
        | Format::ChordPro
        | Format::Rtttl
        | Format::Mml
        | Format::MidCsv => music::inspect(format, bytes),
        Format::Zip
        | Format::Tar
        | Format::TarGz
        | Format::Gzip
        | Format::Cpio
        | Format::Ar
        | Format::Deb
        | Format::Whl
        | Format::Jar => archive::inspect(format, bytes),
        Format::Eml
        | Format::Mbox
        | Format::Har
        | Format::Warc
        | Format::Rss
        | Format::Atom
        | Format::JsonFeed
        | Format::Opml
        | Format::Mhtml => web::inspect(format, bytes),
        Format::Syslog
        | Format::Cef
        | Format::Leef
        | Format::Clf
        | Format::Logfmt
        | Format::Otlp
        | Format::ChromeTrace
        | Format::Folded
        | Format::Prom => logs::inspect(format, bytes),
        Format::Pem
        | Format::Der
        | Format::Csr
        | Format::Jwk
        | Format::Jwks
        | Format::Jwt
        | Format::SshKey
        | Format::Pgp
        | Format::Sbom => security::inspect(format, bytes),
        Format::Pcap
        | Format::Pcapng
        | Format::DnsZone
        | Format::Hosts
        | Format::Netflow
        | Format::Zeek
        | Format::Iptables
        | Format::Haproxy
        | Format::Nginx => network::inspect(format, bytes),
        Format::Dockerfile
        | Format::Compose
        | Format::K8s
        | Format::Terraform
        | Format::OpenApi
        | Format::Graphql
        | Format::Protobuf
        | Format::GhActions
        | Format::Helm => devops::inspect(format, bytes),
        Format::Ofx
        | Format::Qif
        | Format::Mt940
        | Format::Camt053
        | Format::Pain001
        | Format::Nacha
        | Format::Beancount
        | Format::Ledger
        | Format::Xbrl => finance::inspect(format, bytes),
        Format::Bibtex
        | Format::Ris
        | Format::CslJson
        | Format::Endnote
        | Format::Latex
        | Format::OrgMode
        | Format::Turtle
        | Format::JsonLd
        | Format::Graphml => academic::inspect(format, bytes),
        Format::Gguf
        | Format::Safetensors
        | Format::Onnx
        | Format::Npy
        | Format::HfTokenizer
        | Format::ChatJsonl
        | Format::ModelCard
        | Format::MlEval
        | Format::PeftConfig => ml::inspect(format, bytes),
        Format::Dicom
        | Format::Hl7
        | Format::FhirJson
        | Format::FhirNdjson
        | Format::Cda
        | Format::Edf
        | Format::Nifti
        | Format::Wfdb
        | Format::Astm => med::inspect(format, bytes),
        Format::Vox
        | Format::Bvh
        | Format::Tmx
        | Format::Ldtk
        | Format::Aseprite
        | Format::Bmfont
        | Format::Atlas
        | Format::Mtl
        | Format::Yarn => game::inspect(format, bytes),
        Format::Dbc
        | Format::CanAsc
        | Format::Candump
        | Format::Mcap
        | Format::Urdf
        | Format::GazeboSdf
        | Format::Nmea
        | Format::InfluxLp
        | Format::Waypoints => telemetry::inspect(format, bytes),
        Format::Eps
        | Format::Ps
        | Format::Tsx
        | Format::Vue
        | Format::Svelte
        | Format::VectorDrawable
        | Format::SwiftUi
        | Format::Html
        | Format::Tres
        | Format::Ascii
        | Format::Ansi
        | Format::Plist
        | Format::Xcassets
        | Format::Glsl
        | Format::DataUri
        | Format::Css
        | Format::Usdz
        | Format::Fbx
        | Format::Dae
        | Format::X3d
        | Format::Wrl
        | Format::Mjcf
        | Format::Scad => Ok(AssetInspection::new(format, bytes.len())),
        Format::Tokens => Ok(codegen::inspect_w3c_tokens(bytes)),
        Format::Psd => psd::inspect(bytes),
        Format::Svg => svg::inspect(bytes),
        Format::Smil => {
            let mut info = svg::inspect(bytes)?;
            info.format = Format::Smil;
            info.kind = crate::format::MediaKind::Animation;
            info.export_targets = Format::Smil.export_targets().to_vec();
            Ok(info)
        }
        Format::Lottie => lottie::inspect(bytes),
        Format::DotLottie => {
            let json = codegen::decode_dotlottie_json(bytes)?;
            let mut info = lottie::inspect(&json)?;
            info.format = Format::DotLottie;
            info.byte_size = bytes.len();
            info.export_targets = Format::DotLottie.export_targets().to_vec();
            Ok(info)
        }
        Format::Glb | Format::Gltf => glb::inspect(bytes, format),
        Format::Obj | Format::Stl | Format::Ply | Format::Off | Format::Xyz | Format::Pcd => {
            let mesh = mesh_pro::decode_mesh(format, bytes)?;
            Ok(mesh.inspect(format, bytes.len()))
        }
        Format::Ttf | Format::Otf | Format::Woff => font::inspect_font(format, bytes),
        Format::Wav
        | Format::Aiff
        | Format::Au
        | Format::Caf
        | Format::Flac
        | Format::M4a
        | Format::Mp3
        | Format::Ogg
        | Format::Opus => audio::inspect(format, bytes),
        Format::Ase | Format::Gpl | Format::Aco | Format::Cube => palette::inspect(format, bytes),
        Format::Mp4
        | Format::Mov
        | Format::Mkv
        | Format::Webm
        | Format::Avi
        | Format::M4v
        | Format::ThreeGp
        | Format::Flv
        | Format::Ts
        | Format::Ogv
        | Format::Y4m
        | Format::Mjpeg
        | Format::M3u8 => Ok(video::inspect(format, bytes)),
        Format::Srt
        | Format::Vtt
        | Format::Ass
        | Format::Ssa
        | Format::Sbv
        | Format::Sub
        | Format::Lrc
        | Format::Ttml
        | Format::Scc
        | Format::SubJson => subtitle::inspect(format, bytes),
    }
}

/// Inspects an asset stored on disk (or a network stream URL for native video).
///
/// For video files, this reads at most 256 KiB of header bytes and queries `ffprobe` when
/// available, avoiding multi-gigabyte RAM buffering.
///
/// # Errors
///
/// Returns [`Error::Io`], [`Error::UnsupportedFormat`], or [`Error::Codec`].
#[cfg(feature = "native")]
pub fn inspect_file(path: &Path) -> Result<AssetInspection> {
    let path_str = path.to_string_lossy();
    if crate::engines::video_native::is_stream_url(&path_str) {
        let fmt = path
            .extension()
            .and_then(|e| e.to_str())
            .and_then(|e| e.parse::<Format>().ok())
            .unwrap_or(Format::Mp4);
        if let Some(info) = crate::engines::video_native::inspect_video_file_native(path, fmt) {
            return Ok(info);
        }
        return Err(Error::codec("video", "failed to inspect stream URL via ffprobe"));
    }

    let (head, file_len) = peek_file_head(path, 262_144)?;
    let fmt = Format::detect(Some(path), &head)?;
    if fmt.is_video() {
        if let Some(info) = crate::engines::video_native::inspect_video_file_native(path, fmt) {
            return Ok(info);
        }
        let mut info = inspect_bytes_as(fmt, &head)?;
        info.byte_size = usize::try_from(file_len).unwrap_or(usize::MAX);
        return Ok(info);
    }

    let bytes = if file_len <= 262_144 {
        head
    } else {
        fs::read(path).map_err(|err| Error::io(path, err))?
    };
    inspect_bytes(&bytes, Some(path))
}

/// Transforms an in-memory asset through `ops` and encodes it into `target_format`.
///
/// External [`Operation::Exec`] steps are rejected by default; use [`process_bytes_with_options`]
/// with `allow_exec: true` to enable them explicitly.
pub fn process_bytes(
    bytes: &[u8],
    path_hint: Option<&Path>,
    ops: &[Operation],
    target_format: Option<Format>,
    quality: Option<u8>,
) -> Result<ProcessedAsset> {
    process_bytes_with_options(
        bytes,
        path_hint,
        ops,
        target_format,
        quality,
        ProcessOptions::default(),
    )
}

/// Transforms an in-memory asset through `ops` with explicit [`ProcessOptions`].
///
/// # Errors
///
/// Returns an error if the source format is unsupported, the conversion pair is invalid,
/// `exec` is encountered without `options.allow_exec`, or decoding/encoding fails.
#[expect(
    clippy::too_many_lines,
    reason = "single top-level format dispatch across all 38 pure-Rust engines"
)]
pub fn process_bytes_with_options(
    bytes: &[u8],
    path_hint: Option<&Path>,
    ops: &[Operation],
    target_format: Option<Format>,
    quality: Option<u8>,
    options: ProcessOptions,
) -> Result<ProcessedAsset> {
    #[cfg(feature = "native")]
    let started = Instant::now();
    let source_format = Format::detect(path_hint, bytes)?;
    // Decode raster inputs once and reuse the RgbaImage across before-inspection, processing, and after-inspection.
    let mut cached_raster = if source_format.is_raster() {
        Some(raster::decode_rgba(bytes, source_format)?)
    } else {
        None
    };
    let before = if let Some(ref img) = cached_raster {
        let mut info = raster::inspect_rgba(img, source_format, bytes.len());
        info.photo = photo::inspect_photo_metadata(source_format, bytes);
        info
    } else {
        inspect_bytes(bytes, path_hint)?
    };

    let exec_ops: Vec<(&str, &[String])> = ops
        .iter()
        .filter_map(|op| match op {
            Operation::Exec { program, args } => Some((program.as_str(), args.as_slice())),
            _ => None,
        })
        .collect();
    if !exec_ops.is_empty() && !options.allow_exec {
        return Err(Error::InvalidRecipe {
            detail: "exec operation requires explicit opt-in (--allow-exec)".to_owned(),
        });
    }

    let output_format = target_format.unwrap_or(match source_format {
        Format::Psd => Format::Png,
        Format::Ttf | Format::Otf => Format::Svg,
        other => other,
    });

    // Universal design-token, CSS variable, palette swatch (.ase/.gpl/.aco), and .cube 3D LUT extraction!
    if matches!(output_format, Format::Tokens | Format::Css) && output_format != source_format {
        let asset_name = path_hint
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("asset");
        let out_bytes = if output_format == Format::Tokens {
            codegen::inspection_to_w3c_tokens(&before, asset_name)
        } else {
            codegen::inspection_to_css_tokens(&before, asset_name)
        };
        let after = AssetInspection::new(output_format, out_bytes.len());
        #[cfg(feature = "native")]
        let elapsed_ms = started.elapsed().as_millis() as u64;
        #[cfg(not(feature = "native"))]
        let elapsed_ms = 0u64;
        return Ok(ProcessedAsset {
            source_format,
            output_format,
            bytes: out_bytes,
            before,
            after,
            applied_ops: vec![format!("extract {output_format} design tokens")],
            elapsed_ms,
        });
    }

    if matches!(output_format, Format::Ase | Format::Gpl | Format::Aco)
        && !matches!(source_format, Format::Ase | Format::Gpl | Format::Aco | Format::Cube)
    {
        let asset_name = path_hint
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .unwrap_or("Export2 Palette");
        let out_bytes = palette::encode_palette_from_hex(&before.colors, output_format, asset_name)?;
        let after = inspect_bytes(&out_bytes, None)
            .unwrap_or_else(|_| AssetInspection::new(output_format, out_bytes.len()));
        #[cfg(feature = "native")]
        let elapsed_ms = started.elapsed().as_millis() as u64;
        #[cfg(not(feature = "native"))]
        let elapsed_ms = 0u64;
        return Ok(ProcessedAsset {
            source_format,
            output_format,
            bytes: out_bytes,
            before,
            after,
            applied_ops: vec![format!("extract {output_format} color palette")],
            elapsed_ms,
        });
    }

    if output_format == Format::Cube && source_format != Format::Cube {
        let out_bytes = palette::bake_cube_lut_from_ops(ops, 17).into_bytes();
        let after = inspect_bytes(&out_bytes, None)
            .unwrap_or_else(|_| AssetInspection::new(Format::Cube, out_bytes.len()));
        #[cfg(feature = "native")]
        let elapsed_ms = started.elapsed().as_millis() as u64;
        #[cfg(not(feature = "native"))]
        let elapsed_ms = 0u64;
        return Ok(ProcessedAsset {
            source_format,
            output_format,
            bytes: out_bytes,
            before,
            after,
            applied_ops: vec!["bake 17x17x17 Adobe .cube 3D LUT from pipeline".to_owned()],
            elapsed_ms,
        });
    }

    // Universal Apple Plist, Xcode Asset Catalog, GLSL Shader, and Inline Data URI exports
    if matches!(
        output_format,
        Format::Plist | Format::Xcassets | Format::Glsl | Format::DataUri
    ) && output_format != source_format
        && !(source_format.is_localization() && matches!(output_format, Format::Plist | Format::DataUri))
        && !(source_format.is_geo() && matches!(output_format, Format::Plist | Format::DataUri))
        && !(source_format.is_bio() && matches!(output_format, Format::Plist | Format::DataUri))
    {
        let (out_bytes, op_desc) = match output_format {
            Format::Plist => (
                formats_ext::encode_plist(&before).into_bytes(),
                "export Apple XML Property List (.plist)".to_owned(),
            ),
            Format::Xcassets => (
                formats_ext::encode_xcassets_json(&before).into_bytes(),
                "export Apple Xcode Asset Catalog (Contents.json)".to_owned(),
            ),
            Format::Glsl => (
                formats_ext::encode_glsl_shader(&before.colors).into_bytes(),
                "generate GLSL 3.00 palette fragment shader".to_owned(),
            ),
            _ => (
                formats_ext::encode_data_uri(source_format, bytes).into_bytes(),
                "encode inline Base64 data URI".to_owned(),
            ),
        };
        let after = AssetInspection::new(output_format, out_bytes.len());
        #[cfg(feature = "native")]
        let elapsed_ms = started.elapsed().as_millis() as u64;
        #[cfg(not(feature = "native"))]
        let elapsed_ms = 0u64;
        return Ok(ProcessedAsset {
            source_format,
            output_format,
            bytes: out_bytes,
            before,
            after,
            applied_ops: vec![op_desc],
            elapsed_ms,
        });
    }

    let mut post_raster: Option<image::RgbaImage> = None;
    #[allow(unused_mut)]
    let (mut out_bytes, mut applied_ops) = match source_format {
        Format::Png
        | Format::Jpeg
        | Format::Webp
        | Format::Gif
        | Format::Apng
        | Format::Bmp
        | Format::Qoi
        | Format::Ppm
        | Format::Hdr
        | Format::Exr
        | Format::Pcx
        | Format::Fits
        | Format::Dds
        | Format::Ktx2
        | Format::Ico
        | Format::Cur
        | Format::Icns
        | Format::Tiff
        | Format::Tga
        | Format::Ff
        | Format::Pgm
        | Format::Pbm
        | Format::Xbm
        | Format::Xpm
        | Format::Sgi
        | Format::Ras
        | Format::Heic
        | Format::Jp2
        | Format::Avif
        | Format::Jxl
        | Format::Dng
        | Format::Cr2
        | Format::Nef
        | Format::Arw => {
            let mut img = if let Some(img) = cached_raster.take() {
                img
            } else {
                raster::decode_rgba(bytes, source_format)?
            };
            let mut pre_log = Vec::new();
            if ops.iter().any(|op| matches!(op, Operation::AutoOrient)) {
                if let Some(ori) = before.photo.as_ref().and_then(|p| p.orientation)
                    && photo::apply_auto_orient(&mut img, ori)
                {
                    pre_log.push(format!("auto-orient (EXIF orientation {ori} -> 1)"));
                } else {
                    pre_log.push("auto-orient (already upright)".to_owned());
                }
            }
            let (mut encoded, mut rlog) =
                raster::process_rgba(&mut img, source_format, output_format, ops, quality)?;
            // Non-destructive StripGps: preserve safe non-location camera EXIF/copyright while dropping GPS.
            let wants_strip_gps = ops.iter().any(|op| matches!(op, Operation::StripGps))
                && !ops.iter().any(|op| matches!(op, Operation::StripMetadata));
            if wants_strip_gps {
                let (artist_ov, copy_ov) = ops
                    .iter()
                    .rev()
                    .find_map(|op| match op {
                        Operation::CopyrightTag { artist, copyright } => {
                            Some((artist.as_deref(), copyright.as_deref()))
                        }
                        _ => None,
                    })
                    .unwrap_or((None, None));
                let auto_oriented = ops.iter().any(|op| matches!(op, Operation::AutoOrient));
                if output_format == Format::Dng {
                    let src_p = before.photo.as_ref();
                    encoded = photo::encode_dng_with_meta(
                        &img,
                        src_p.and_then(|p| p.make.as_deref()),
                        src_p.and_then(|p| p.model.as_deref()),
                        artist_ov.or_else(|| src_p.and_then(|p| p.artist.as_deref())),
                        copy_ov.or_else(|| src_p.and_then(|p| p.copyright.as_deref())),
                    );
                } else if matches!(output_format, Format::Jpeg | Format::Png) {
                    encoded = photo::preserve_safe_photo_metadata(
                        output_format,
                        encoded,
                        before.photo.as_ref(),
                        artist_ov,
                        copy_ov,
                        auto_oriented,
                    );
                }
            }
            pre_log.append(&mut rlog);
            post_raster = Some(img);
            (encoded, pre_log)
        }
        Format::Pdf
        | Format::Markdown
        | Format::Docx
        | Format::Pptx
        | Format::Epub
        | Format::Rtf => document::process(source_format, bytes, output_format, ops, quality)?,
        Format::Csv
        | Format::Tsv
        | Format::Xlsx
        | Format::JsonData
        | Format::Jsonl
        | Format::Yaml
        | Format::Toml
        | Format::XmlData
        | Format::Sql => {
            if output_format.is_localization() {
                localization::process_from_data(source_format, bytes, output_format, ops, quality)?
            } else if output_format.is_geo() {
                geo::process_from_data(source_format, bytes, output_format, ops, quality)?
            } else {
                data::process(source_format, bytes, output_format, ops, quality)?
            }
        }
        Format::Xcstrings
        | Format::AppleStrings
        | Format::AndroidXml
        | Format::Arb
        | Format::Po
        | Format::Xliff
        | Format::Properties
        | Format::Ini
        | Format::Dotenv
        | Format::Ics
        | Format::Vcf => localization::process(source_format, bytes, output_format, ops, quality)?,
        Format::Geojson
        | Format::GeojsonSeq
        | Format::Kml
        | Format::Kmz
        | Format::Gpx
        | Format::Topojson
        | Format::Wkt
        | Format::Polyline
        | Format::Shp => geo::process(source_format, bytes, output_format, ops, quality)?,
        Format::Fasta
        | Format::Fastq
        | Format::Genbank
        | Format::Gff3
        | Format::Bed
        | Format::BioVcf
        | Format::Pdb
        | Format::Mmcif
        | Format::Sdf => bio::process(source_format, bytes, output_format, ops, quality)?,
        Format::Dxf
        | Format::Gcode
        | Format::Hpgl
        | Format::Gerber
        | Format::Excellon
        | Format::KicadPcb
        | Format::Step
        | Format::Iges
        | Format::Dst => cad::process(source_format, bytes, output_format, ops, quality)?,
        Format::Midi
        | Format::MusicXml
        | Format::Mxl
        | Format::Abc
        | Format::LilyPond
        | Format::ChordPro
        | Format::Rtttl
        | Format::Mml
        | Format::MidCsv => music::process(source_format, bytes, output_format, ops, quality)?,
        Format::Zip
        | Format::Tar
        | Format::TarGz
        | Format::Gzip
        | Format::Cpio
        | Format::Ar
        | Format::Deb
        | Format::Whl
        | Format::Jar => archive::process(source_format, bytes, output_format, ops, quality)?,
        Format::Eml
        | Format::Mbox
        | Format::Har
        | Format::Warc
        | Format::Rss
        | Format::Atom
        | Format::JsonFeed
        | Format::Opml
        | Format::Mhtml => web::process(source_format, bytes, output_format, ops, quality)?,
        Format::Syslog
        | Format::Cef
        | Format::Leef
        | Format::Clf
        | Format::Logfmt
        | Format::Otlp
        | Format::ChromeTrace
        | Format::Folded
        | Format::Prom => logs::process(source_format, bytes, ops, output_format)?,
        Format::Pem
        | Format::Der
        | Format::Csr
        | Format::Jwk
        | Format::Jwks
        | Format::Jwt
        | Format::SshKey
        | Format::Pgp
        | Format::Sbom => security::process(source_format, bytes, ops, output_format)?,
        Format::Pcap
        | Format::Pcapng
        | Format::DnsZone
        | Format::Hosts
        | Format::Netflow
        | Format::Zeek
        | Format::Iptables
        | Format::Haproxy
        | Format::Nginx => network::process(source_format, bytes, ops, output_format)?,
        Format::Dockerfile
        | Format::Compose
        | Format::K8s
        | Format::Terraform
        | Format::OpenApi
        | Format::Graphql
        | Format::Protobuf
        | Format::GhActions
        | Format::Helm => devops::process(source_format, bytes, ops, output_format)?,
        Format::Ofx
        | Format::Qif
        | Format::Mt940
        | Format::Camt053
        | Format::Pain001
        | Format::Nacha
        | Format::Beancount
        | Format::Ledger
        | Format::Xbrl => finance::process(source_format, bytes, ops, output_format)?,
        Format::Bibtex
        | Format::Ris
        | Format::CslJson
        | Format::Endnote
        | Format::Latex
        | Format::OrgMode
        | Format::Turtle
        | Format::JsonLd
        | Format::Graphml => academic::process(source_format, bytes, ops, output_format)?,
        Format::Gguf
        | Format::Safetensors
        | Format::Onnx
        | Format::Npy
        | Format::HfTokenizer
        | Format::ChatJsonl
        | Format::ModelCard
        | Format::MlEval
        | Format::PeftConfig => ml::process(source_format, bytes, ops, output_format)?,
        Format::Dicom
        | Format::Hl7
        | Format::FhirJson
        | Format::FhirNdjson
        | Format::Cda
        | Format::Edf
        | Format::Nifti
        | Format::Wfdb
        | Format::Astm => med::process(source_format, bytes, ops, output_format)?,
        Format::Vox
        | Format::Bvh
        | Format::Tmx
        | Format::Ldtk
        | Format::Aseprite
        | Format::Bmfont
        | Format::Atlas
        | Format::Mtl
        | Format::Yarn => game::process(source_format, bytes, ops, output_format)?,
        Format::Dbc
        | Format::CanAsc
        | Format::Candump
        | Format::Mcap
        | Format::Urdf
        | Format::GazeboSdf
        | Format::Nmea
        | Format::InfluxLp
        | Format::Waypoints => telemetry::process(source_format, bytes, ops, output_format)?,
        Format::Eps
        | Format::Ps
        | Format::Tsx
        | Format::Vue
        | Format::Svelte
        | Format::VectorDrawable
        | Format::SwiftUi
        | Format::Html
        | Format::Tres
        | Format::Ascii
        | Format::Ansi
        | Format::Plist
        | Format::Xcassets
        | Format::Glsl
        | Format::DataUri
        | Format::Tokens
        | Format::Css
        | Format::Usdz
        | Format::Fbx
        | Format::Dae
        | Format::X3d
        | Format::Wrl
        | Format::Mjcf
        | Format::Scad => (bytes.to_vec(), vec![format!("pass-through {source_format}")]),
        Format::Psd => psd::process(bytes, output_format, ops, quality)?,
        Format::Svg | Format::Smil => svg::process(bytes, output_format, ops, quality)?,
        Format::Lottie => lottie::process(bytes, output_format, ops, quality)?,
        Format::DotLottie => {
            let json = codegen::decode_dotlottie_json(bytes)?;
            lottie::process(&json, output_format, ops, quality)?
        }
        Format::Glb | Format::Gltf => {
            glb::process(bytes, source_format, output_format, ops, quality)?
        }
        Format::Obj | Format::Stl | Format::Ply | Format::Off | Format::Xyz | Format::Pcd => {
            let mut mesh = mesh_pro::decode_mesh(source_format, bytes)?;
            let mut log = mesh.apply_ops(ops);
            if output_format.is_raster()
                || matches!(
                    output_format,
                    Format::Pdf | Format::Html | Format::Ascii | Format::Ansi
                )
            {
                let glb_bytes = mesh_pro::encode_minimal_glb(&mesh)?;
                let (rendered, rlog) =
                    glb::process(&glb_bytes, Format::Glb, output_format, ops, quality)?;
                log.extend(rlog);
                (rendered, log)
            } else {
                let encoded = mesh_pro::encode_mesh(&mesh, output_format)?;
                log.push(format!("convert {source_format} -> {output_format}"));
                (encoded, log)
            }
        }
        Format::Ttf | Format::Otf | Format::Woff => {
            let (out, _after, log) =
                font::process_font(source_format, bytes, ops, output_format, quality)?;
            (out, log)
        }
        Format::Wav
        | Format::Aiff
        | Format::Au
        | Format::Caf
        | Format::Flac
        | Format::M4a
        | Format::Mp3
        | Format::Ogg
        | Format::Opus => {
            // Multi-hop cross-domain chains: Audio/MIDI -> SVG Waveform -> TSX/Vue/Svelte/SwiftUI/VectorDrawable/GCode, or Audio -> Spectrogram -> HTML/ASCII/ANSI!
            if matches!(
                output_format,
                Format::Tsx
                    | Format::Vue
                    | Format::Svelte
                    | Format::SwiftUi
                    | Format::VectorDrawable
                    | Format::Gcode
                    | Format::Hpgl
            ) {
                let (wave_svg, mut log) = audio::process(source_format, bytes, Format::Svg, ops, quality)?;
                let (code, code_log) = svg::process(&wave_svg, output_format, &[], quality)?;
                log.extend(code_log);
                (code, log)
            } else if matches!(output_format, Format::Html | Format::Ascii | Format::Ansi) {
                let (spec_png, mut log) = audio::process(source_format, bytes, Format::Png, ops, quality)?;
                let (out, rlog) = raster::process(&spec_png, Format::Png, output_format, &[], quality)?;
                log.extend(rlog);
                (out, log)
            } else {
                audio::process(source_format, bytes, output_format, ops, quality)?
            }
        }
        Format::Ase | Format::Gpl | Format::Aco | Format::Cube => {
            if output_format == Format::Html {
                let (png, mut log) = palette::process(source_format, bytes, Format::Png, ops, quality)?;
                let (html, hlog) = raster::process(&png, Format::Png, Format::Html, &[], quality)?;
                log.extend(hlog);
                (html, log)
            } else {
                palette::process(source_format, bytes, output_format, ops, quality)?
            }
        }
        Format::Mp4
        | Format::Mov
        | Format::Mkv
        | Format::Webm
        | Format::Avi
        | Format::M4v
        | Format::ThreeGp
        | Format::Flv
        | Format::Ts
        | Format::Ogv
        | Format::Y4m
        | Format::Mjpeg
        | Format::M3u8 => video::process(source_format, bytes, output_format, ops, quality)?,
        Format::Srt
        | Format::Vtt
        | Format::Ass
        | Format::Ssa
        | Format::Sbv
        | Format::Sub
        | Format::Lrc
        | Format::Ttml
        | Format::Scc
        | Format::SubJson => {
            subtitle::process(source_format, bytes, output_format, ops, quality)?
        }
    };

    #[cfg(feature = "native")]
    for (program, args) in &exec_ops {
        out_bytes = run_exec_step(program, args, &out_bytes, output_format)?;
        applied_ops.push(format!("exec `{program}`"));
    }
    #[cfg(not(feature = "native"))]
    if !exec_ops.is_empty() {
        return Err(Error::InvalidRecipe {
            detail: "exec operations are unavailable in WASM builds".to_owned(),
        });
    }

    let can_reuse_post_raster = exec_ops.is_empty()
        && output_format.is_raster()
        && !matches!(
            output_format,
            Format::Ico
                | Format::Cur
                | Format::Icns
                | Format::Xpm
                | Format::Pbm
                | Format::Pgm
                | Format::Xbm
                | Format::Gif
        )
        && !ops
            .iter()
            .any(|op| matches!(op, Operation::TargetSize { .. }));

    let after = if can_reuse_post_raster
        && let Some(ref img) = post_raster
    {
        let mut info = raster::inspect_rgba(img, output_format, out_bytes.len());
        info.photo = photo::inspect_photo_metadata(output_format, &out_bytes);
        info
    } else if exec_ops.is_empty() {
        inspect_bytes_as(output_format, &out_bytes)
            .unwrap_or_else(|_| AssetInspection::new(output_format, out_bytes.len()))
    } else {
        let hint_name = format!("output.{}", output_format.extension());
        inspect_bytes(&out_bytes, Some(Path::new(&hint_name)))
            .unwrap_or_else(|_| AssetInspection::new(output_format, out_bytes.len()))
    };
    #[cfg(feature = "native")]
    let elapsed_ms = started.elapsed().as_millis() as u64;
    #[cfg(not(feature = "native"))]
    let elapsed_ms = 0u64;

    Ok(ProcessedAsset {
        source_format,
        output_format: after.format,
        bytes: out_bytes,
        before,
        after,
        applied_ops,
        elapsed_ms,
    })
}

#[cfg(feature = "native")]
fn run_exec_step(
    program: &str,
    args: &[String],
    input_bytes: &[u8],
    format: Format,
) -> Result<Vec<u8>> {
    let seq = EXEC_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("export2-exec-{pid}-{seq}"));
    fs::create_dir_all(&dir).map_err(|err| Error::io(&dir, err))?;

    let ext = format.extension();
    let in_path = dir.join(format!("in.{ext}"));
    let out_path = dir.join(format!("out.{ext}"));
    fs::write(&in_path, input_bytes).map_err(|err| Error::io(&in_path, err))?;

    let in_str = in_path.to_string_lossy().into_owned();
    let out_str = out_path.to_string_lossy().into_owned();
    let resolved_args: Vec<String> = args
        .iter()
        .map(|a| a.replace("{input}", &in_str).replace("{output}", &out_str))
        .collect();

    let output = Command::new(program)
        .args(&resolved_args)
        .output()
        .map_err(|err| Error::codec("exec", format!("failed to launch `{program}`: {err}")))?;

    let result = if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(Error::codec(
            "exec",
            format!(
                "`{program}` exited with {}: {}",
                output.status,
                stderr.trim()
            ),
        ))
    } else if out_path.exists() {
        fs::read(&out_path).map_err(|err| Error::io(&out_path, err))
    } else if !output.stdout.is_empty() {
        Ok(output.stdout)
    } else {
        fs::read(&in_path).map_err(|err| Error::io(&in_path, err))
    };

    let _ = fs::remove_dir_all(&dir);
    result
}

/// Processes a single file on disk using explicit operations and output specification.
///
/// For native video pipelines, this streams directly file-to-file (`input_path -> output_path`)
/// without buffering multi-gigabyte videos in RAM.
#[cfg(feature = "native")]
pub fn process_file(
    input_path: &Path,
    output_path: &Path,
    ops: &[Operation],
    target_format: Option<Format>,
    quality: Option<u8>,
) -> Result<ProcessedAsset> {
    process_file_with_progress(input_path, output_path, ops, target_format, quality, None)
}

/// Processes a single file on disk while emitting live [`crate::VideoProgress`] updates for
/// native streaming video transcodes.
#[cfg(feature = "native")]
pub fn process_file_with_progress(
    input_path: &Path,
    output_path: &Path,
    ops: &[Operation],
    target_format: Option<Format>,
    quality: Option<u8>,
    on_progress: Option<&mut dyn FnMut(crate::engines::video_native::VideoProgress)>,
) -> Result<ProcessedAsset> {
    process_file_with_options_and_progress(
        input_path,
        output_path,
        ops,
        target_format,
        quality,
        ProcessOptions::default(),
        on_progress,
    )
}

/// Processes a single file (or network URL / pipe) with explicit [`ProcessOptions`] and optional
/// live [`crate::VideoProgress`] callback.
#[cfg(feature = "native")]
#[expect(
    clippy::too_many_lines,
    reason = "top-level streaming file/URL dispatch with fallback to in-memory pipeline"
)]
pub fn process_file_with_options_and_progress(
    input_path: &Path,
    output_path: &Path,
    ops: &[Operation],
    target_format: Option<Format>,
    quality: Option<u8>,
    options: ProcessOptions,
    on_progress: Option<&mut dyn FnMut(crate::engines::video_native::VideoProgress)>,
) -> Result<ProcessedAsset> {
    let started = Instant::now();
    let in_str = input_path.to_string_lossy();
    let is_stream = crate::engines::video_native::is_stream_url(&in_str);
    let out_is_pipe = output_path.as_os_str() == "-";

    let (head, in_len, source_format) = if is_stream {
        let fmt = input_path
            .extension()
            .and_then(|e| e.to_str())
            .and_then(|e| e.parse::<Format>().ok())
            .unwrap_or(Format::Mp4);
        (Vec::new(), 0u64, fmt)
    } else {
        let (h, len) = peek_file_head(input_path, 262_144)?;
        let fmt = Format::detect(Some(input_path), &h)?;
        (h, len, fmt)
    };

    let inferred_target = target_format.or_else(|| {
        output_path
            .extension()
            .and_then(|e| e.to_str())
            .and_then(|e| e.parse::<Format>().ok())
    });
    let output_format = inferred_target.unwrap_or(match source_format {
        Format::Psd => Format::Png,
        Format::Ttf | Format::Otf => Format::Svg,
        other => other,
    });

    let has_exec = ops.iter().any(|op| matches!(op, Operation::Exec { .. }));
    let is_meta_export = matches!(
        output_format,
        Format::Tokens
            | Format::Css
            | Format::Ase
            | Format::Gpl
            | Format::Aco
            | Format::Cube
            | Format::Plist
            | Format::Xcassets
            | Format::Glsl
            | Format::DataUri
    );
    let only_pure_faststart = !is_stream
        && !out_is_pipe
        && output_format == source_format
        && matches!(
            source_format,
            Format::Mp4 | Format::Mov | Format::M4v | Format::ThreeGp
        )
        && !ops.is_empty()
        && ops
            .iter()
            .all(|op| matches!(op, Operation::VideoFaststart | Operation::Optimize));

    if (is_stream || source_format.is_video())
        && !has_exec
        && !is_meta_export
        && !only_pure_faststart
        && crate::engines::video_native::should_use_native(source_format, output_format, ops)
    {
        let mut before = if is_stream {
            crate::engines::video_native::inspect_video_file_native(input_path, source_format)
                .unwrap_or_else(|| AssetInspection::new(source_format, 0))
        } else {
            crate::engines::video_native::inspect_video_file_native(input_path, source_format)
                .or_else(|| inspect_bytes_as(source_format, &head).ok())
                .unwrap_or_else(|| AssetInspection::new(source_format, in_len as usize))
        };
        if !is_stream {
            before.byte_size = in_len as usize;
        }

        let exec_cfg = crate::engines::video_native::VideoExecConfig {
            timeout_secs: options.timeout_secs,
            threads: options.video_threads,
            atomic_write: options.atomic_write,
        };
        let applied_ops = crate::engines::video_native::process_video_file_native_with_config(
            input_path,
            output_path,
            source_format,
            output_format,
            ops,
            quality,
            exec_cfg,
            on_progress,
        )?;

        let after = if out_is_pipe {
            AssetInspection::new(output_format, 0)
        } else {
            let (out_head, out_len) =
                peek_file_head(output_path, 262_144).unwrap_or_else(|_| (Vec::new(), 0));
            let mut a = if output_format.is_video() {
                crate::engines::video_native::inspect_video_file_native(output_path, output_format)
                    .or_else(|| inspect_bytes_as(output_format, &out_head).ok())
                    .unwrap_or_else(|| AssetInspection::new(output_format, out_len as usize))
            } else {
                inspect_bytes_as(output_format, &out_head)
                    .unwrap_or_else(|_| AssetInspection::new(output_format, out_len as usize))
            };
            a.byte_size = out_len as usize;
            a
        };

        return Ok(ProcessedAsset {
            source_format,
            output_format,
            bytes: Vec::new(),
            before,
            after,
            applied_ops,
            elapsed_ms: started.elapsed().as_millis() as u64,
        });
    }

    let bytes = fs::read(input_path).map_err(|err| Error::io(input_path, err))?;
    let result =
        process_bytes_with_options(&bytes, Some(input_path), ops, inferred_target, quality, options)?;

    write_file_output(output_path, &result.bytes, options.atomic_write)?;
    Ok(result)
}

#[cfg(feature = "native")]
fn write_file_output(output_path: &Path, bytes: &[u8], atomic: bool) -> Result<()> {
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
    }
    if atomic {
        let seq = EXEC_COUNTER.fetch_add(1, Ordering::Relaxed);
        let parent = output_path.parent().unwrap_or_else(|| Path::new("."));
        let fname = output_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("out");
        let tmp = parent.join(format!(".{fname}.export2.tmp.{}.{seq}", std::process::id()));
        fs::write(&tmp, bytes).map_err(|err| Error::io(&tmp, err))?;
        fs::rename(&tmp, output_path).map_err(|err| {
            let _ = fs::remove_file(&tmp);
            Error::io(output_path, err)
        })?;
    } else {
        fs::write(output_path, bytes).map_err(|err| Error::io(output_path, err))?;
    }
    Ok(())
}

#[cfg(feature = "native")]
fn peek_file_head(path: &Path, max_bytes: usize) -> Result<(Vec<u8>, u64)> {
    use std::io::Read as _;
    let file = fs::File::open(path).map_err(|err| Error::io(path, err))?;
    let len = file.metadata().map_err(|err| Error::io(path, err))?.len();
    let cap = usize::try_from(len).unwrap_or(max_bytes).min(max_bytes);
    let mut buf = Vec::with_capacity(cap);
    file.take(cap as u64)
        .read_to_end(&mut buf)
        .map_err(|err| Error::io(path, err))?;
    Ok((buf, len))
}

/// Evaluates `recipe` against a single file and writes its first output under `output_root`.
///
/// For rules with 1-to-N `exports` fan-out, use [`run_recipe_on_file_fanout`].
#[cfg(feature = "native")]
pub fn run_recipe_on_file(
    recipe: &Recipe,
    input_path: &Path,
    output_root: &Path,
    mode: ExecutionMode,
) -> Result<Option<FileReport>> {
    let reports = run_recipe_on_file_fanout(
        recipe,
        input_path,
        output_root,
        mode,
        ProcessOptions::default(),
    )?;
    Ok(reports.into_iter().next())
}

/// Evaluates `recipe` against a single file, checking inspected metadata triggers and producing
/// one [`FileReport`] per fan-out output branch.
///
/// Returns an empty vector when the file is unsupported or matches no rule.
#[cfg(feature = "native")]
pub fn run_recipe_on_file_fanout(
    recipe: &Recipe,
    input_path: &Path,
    output_root: &Path,
    mode: ExecutionMode,
    options: ProcessOptions,
) -> Result<Vec<FileReport>> {
    let Ok(inspection) = inspect_file(input_path) else {
        return Ok(Vec::new());
    };
    let source_format = inspection.format;

    let Some(rule) = recipe.matching_rule_for_inspection(input_path, &inspection) else {
        return Ok(Vec::new());
    };

    let targets = rule.resolved_targets();
    let mut reports = Vec::with_capacity(targets.len());

    // Only read full file into RAM for non-video assets; videos stream directly file-to-file.
    let cached_bytes = if source_format.is_video() || mode == ExecutionMode::DryRun {
        None
    } else {
        Some(fs::read(input_path).map_err(|err| Error::io(input_path, err))?)
    };

    for (ops, spec) in targets {
        let output_format = spec.format.unwrap_or(match source_format {
            Format::Psd => Format::Png,
            other => other,
        });
        let output_path = spec.resolve_output_path(input_path, output_root, output_format);

        if mode == ExecutionMode::DryRun {
            reports.push(FileReport {
                input: input_path.to_path_buf(),
                output: output_path,
                rule: rule.name.clone(),
                source_format,
                output_format,
                input_bytes: inspection.byte_size,
                output_bytes: 0,
                applied_ops: ops.iter().map(|op| format!("{op:?}")).collect(),
                elapsed_ms: 0,
                dry_run: true,
            });
            continue;
        }

        if options.skip_existing
            && fs::metadata(&output_path).is_ok_and(|m| m.is_file() && m.len() > 0)
        {
            let existing_len = fs::metadata(&output_path).map_or(0, |m| m.len() as usize);
            reports.push(FileReport {
                input: input_path.to_path_buf(),
                output: output_path,
                rule: rule.name.clone(),
                source_format,
                output_format,
                input_bytes: inspection.byte_size,
                output_bytes: existing_len,
                applied_ops: vec!["skipped (output already exists)".to_owned()],
                elapsed_ms: 0,
                dry_run: false,
            });
            continue;
        }

        if let Some(ref bytes) = cached_bytes {
            let processed = process_bytes_with_options(
                bytes,
                Some(input_path),
                &ops,
                Some(output_format),
                spec.quality,
                options,
            )?;
            write_file_output(&output_path, &processed.bytes, options.atomic_write)?;
            reports.push(FileReport {
                input: input_path.to_path_buf(),
                output: output_path,
                rule: rule.name.clone(),
                source_format,
                output_format: processed.output_format,
                input_bytes: bytes.len(),
                output_bytes: processed.bytes.len(),
                applied_ops: processed.applied_ops,
                elapsed_ms: processed.elapsed_ms,
                dry_run: false,
            });
        } else {
            let processed = process_file_with_options_and_progress(
                input_path,
                &output_path,
                &ops,
                Some(output_format),
                spec.quality,
                options,
                None,
            )?;
            reports.push(FileReport {
                input: input_path.to_path_buf(),
                output: output_path,
                rule: rule.name.clone(),
                source_format,
                output_format: processed.output_format,
                input_bytes: processed.before.byte_size,
                output_bytes: processed.after.byte_size,
                applied_ops: processed.applied_ops,
                elapsed_ms: processed.elapsed_ms,
                dry_run: false,
            });
        }
    }

    Ok(reports)
}

#[cfg(feature = "native")]
enum BatchOutcome {
    Processed(Vec<FileReport>),
    Skipped(PathBuf),
    Failed(FileFailure),
}

/// Runs `recipe` in parallel across a single file or recursively over a directory.
#[cfg(feature = "native")]
pub fn run_recipe(
    recipe: &Recipe,
    input: &Path,
    output_root: &Path,
    mode: ExecutionMode,
) -> Result<BatchReport> {
    run_recipe_with_options(recipe, input, output_root, mode, ProcessOptions::default())
}

/// Runs `recipe` in parallel across a single file or directory with explicit [`ProcessOptions`].
#[cfg(feature = "native")]
pub fn run_recipe_with_options(
    recipe: &Recipe,
    input: &Path,
    output_root: &Path,
    mode: ExecutionMode,
    options: ProcessOptions,
) -> Result<BatchReport> {
    recipe.validate()?;
    if !input.exists() {
        return Err(Error::io(
            input,
            std::io::Error::new(std::io::ErrorKind::NotFound, "input path does not exist"),
        ));
    }

    let canonical_out = fs::canonicalize(output_root).ok();
    let files: Vec<PathBuf> = if input.is_file() {
        vec![input.to_path_buf()]
    } else {
        WalkDir::new(input)
            .into_iter()
            .filter_map(std::result::Result::ok)
            .filter(|e| e.file_type().is_file())
            .map(|e| e.path().to_path_buf())
            .filter(|p| {
                // Avoid re-ingesting files already inside the output directory.
                if let (Some(out_dir), Ok(cand)) = (&canonical_out, fs::canonicalize(p)) {
                    !cand.starts_with(out_dir)
                } else {
                    true
                }
            })
            .collect()
    };

    let run_all = || {
        files
            .par_iter()
            .map(
                |path| match run_recipe_on_file_fanout(recipe, path, output_root, mode, options) {
                    Ok(reports) if !reports.is_empty() => BatchOutcome::Processed(reports),
                    Ok(_) => BatchOutcome::Skipped(path.clone()),
                    Err(err) => BatchOutcome::Failed(FileFailure {
                        input: path.clone(),
                        error: err.to_string(),
                    }),
                },
            )
            .collect::<Vec<BatchOutcome>>()
    };

    let outcomes: Vec<BatchOutcome> = if let Some(jobs) = options.max_jobs.filter(|n| *n > 0)
        && let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(jobs).build()
    {
        pool.install(run_all)
    } else {
        run_all()
    };

    let mut batch = BatchReport::default();
    for item in outcomes {
        match item {
            BatchOutcome::Processed(rs) => batch.processed.extend(rs),
            BatchOutcome::Skipped(p) => batch.skipped.push(p),
            BatchOutcome::Failed(f) => batch.failed.push(f),
        }
    }
    batch
        .processed
        .sort_by(|a, b| a.input.cmp(&b.input).then_with(|| a.output.cmp(&b.output)));
    batch.skipped.sort();
    batch.failed.sort_by(|a, b| a.input.cmp(&b.input));
    Ok(batch)
}

/// Convenience helper for converting a single file without writing a full recipe.
#[cfg(feature = "native")]
pub fn run_adhoc(
    input_path: &Path,
    output_root: &Path,
    ops: &[Operation],
    spec: &OutputSpec,
) -> Result<FileReport> {
    let before = inspect_file(input_path)?;
    let source_format = before.format;
    let output_format = spec.format.unwrap_or(match source_format {
        Format::Psd => Format::Png,
        other => other,
    });
    let output_path = spec.resolve_output_path(input_path, output_root, output_format);
    let processed = process_file(
        input_path,
        &output_path,
        ops,
        Some(output_format),
        spec.quality,
    )?;

    Ok(FileReport {
        input: input_path.to_path_buf(),
        output: output_path,
        rule: "ad-hoc".to_owned(),
        source_format,
        output_format: processed.output_format,
        input_bytes: processed.before.byte_size,
        output_bytes: processed.after.byte_size,
        applied_ops: processed.applied_ops,
        elapsed_ms: processed.elapsed_ms,
        dry_run: false,
    })
}
