//! `export2`: CLI for Export², the IFTTT of visual, vector, animation, and 3D files.
#![recursion_limit = "256"]

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use anyhow::{Context, Result, anyhow, bail};
use clap::{Parser, Subcommand};
use export2_core::{
    Anchor, AspectFrameMode, AssetPolicy, BundleEntry, ColorSwap, DEFAULT_COLOR_TOLERANCE,
    ExecutionMode, Format, LayerTarget, MultiWatchConfig, Operation, OutputSpec, ProcessOptions,
    Recipe, ResizeMode, Rgba, VideoCodec, VideoPreset, WatchEvent, assemble_gif, check_path,
    compile_natural_language_recipe, contact_sheet, create_zip_bundle, diff_files, explode_bytes,
    inspect_file, merge_academic, merge_archives, merge_bio, merge_cad, merge_data_to_xlsx,
    merge_devops, merge_documents_to_pdf, merge_finance, merge_geo, merge_localizations,
    merge_logs, merge_med, merge_ml, merge_music, merge_network, merge_game,
    merge_security, merge_telemetry, merge_web, pack_atlas, probe_video_accel, process_bytes_with_options,
    process_file, run_recipe_with_options, watch_folder, watch_multiple,
};

mod mcp;
mod scaffold;
mod serve;
mod video;

#[derive(Debug, Parser)]
#[command(
    name = "export2",
    version,
    about = "Export²: programmable file automation for 2D, PSD, SVG, Lottie, and 3D (GLB/glTF)"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Inspect an asset's dimensions, layers, colors, animations, or 3D materials.
    Inspect {
        /// Path to the file to inspect.
        input: PathBuf,
        /// Emit machine-readable JSON instead of formatted summary.
        #[arg(long)]
        json: bool,
    },

    /// Transform and convert a single file with inline flags (no recipe file required).
    Convert(Box<ConvertArgs>),

    /// Execute a YAML/JSON recipe across a file or directory in parallel.
    Run {
        /// Path to the recipe file (`.yaml` or `.json`).
        recipe: PathBuf,
        /// Input file or directory to process.
        input: PathBuf,
        /// Output directory for exported files.
        #[arg(short, long, default_value = "./export2-out")]
        output: PathBuf,
        /// Simulate execution without writing files.
        #[arg(long)]
        dry_run: bool,
        /// Permit opt-in `exec` external plugin operations in the recipe.
        #[arg(long)]
        allow_exec: bool,
        /// Override recipe template variables (`--var key=val`). Repeatable.
        #[arg(long = "var")]
        vars: Vec<String>,
        /// Maximum concurrent batch workers (`--jobs N`, prevents OOM / GPU session exhaustion).
        #[arg(short = 'j', long)]
        jobs: Option<usize>,
        /// Skip files whose output already exists on disk (resumable batch runs).
        #[arg(long)]
        skip_existing: bool,
        /// Write outputs to sibling temp files and atomically rename into place.
        #[arg(long)]
        atomic: bool,
        /// Per-transcode wall-clock timeout in seconds for native video jobs.
        #[arg(long)]
        timeout: Option<u64>,
        /// Cap `FFmpeg` CPU threads per worker (`-threads N`).
        #[arg(long)]
        video_threads: Option<u32>,
        /// Emit report as JSON.
        #[arg(long)]
        json: bool,
    },

    /// Lint assets against size, dimension, hidden-layer, animation, or 3D triangle budgets (CI / pre-commit).
    Check {
        /// File or directory to check.
        input: PathBuf,
        /// Maximum file size in bytes.
        #[arg(long)]
        max_bytes: Option<usize>,
        /// Maximum pixel width.
        #[arg(long)]
        max_width: Option<u32>,
        /// Maximum pixel height.
        #[arg(long)]
        max_height: Option<u32>,
        /// Fail on hidden layers (SVG/PSD/Lottie).
        #[arg(long)]
        forbid_hidden_layers: bool,
        /// Fail on animations or 3D clips.
        #[arg(long)]
        forbid_animations: bool,
        /// Maximum 3D triangle count.
        #[arg(long)]
        max_triangles: Option<usize>,
        /// Maximum document page/slide/chapter count.
        #[arg(long)]
        max_pages: Option<usize>,
        /// Fail on documents containing author/creator metadata.
        #[arg(long)]
        forbid_author_metadata: bool,
        /// Maximum dataset row count.
        #[arg(long)]
        max_rows: Option<usize>,
        /// Fail on spreadsheets/datasets containing unmasked PII (emails, phones, SSNs, IPs, secrets).
        #[arg(long)]
        forbid_pii: bool,
        /// Flag localization catalogs with missing / empty translations (auto-fixable with `--fix`).
        #[arg(long)]
        forbid_missing_translations: bool,
        /// Flag localization catalogs with mismatched placeholders (`%s`, `%@`, `{name}`).
        #[arg(long)]
        forbid_placeholder_mismatches: bool,
        /// Flag `.env` / config / localization files containing unmasked secrets (auto-fixable with `--fix`).
        #[arg(long)]
        forbid_secrets: bool,
        /// Maximum allowed coordinate vertex count across geospatial features (auto-fixable via `--fix`).
        #[arg(long)]
        max_vertices: Option<usize>,
        /// Flag geospatial files with invalid WGS84 coordinates or unclosed polygon rings (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_invalid_coords: bool,
        /// Maximum allowed coordinate fractional decimal places (RFC 7946 recommends `6`; auto-fixable via `--fix`).
        #[arg(long)]
        max_coord_decimals: Option<u8>,
        /// Minimum mean Phred quality (`FASTQ`) or variant QUAL (`BioVCF`; auto-fixable via `--fix`).
        #[arg(long)]
        min_bio_quality: Option<u8>,
        /// Maximum allowed ambiguous base (`N`/`X`) percentage (`0..=100`) in `FASTA`/`FASTQ`.
        #[arg(long)]
        max_ambiguous_pct: Option<u8>,
        /// Flag `PDB`/`mmCIF` structures containing solvent water (`HOH`) or `HETATM` ligands (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_water_hetatm: bool,
        /// Maximum allowed geometric entity count in 2D CAD, PCB, or CAM files (auto-fixable via `--fix`).
        #[arg(long)]
        max_cad_entities: Option<usize>,
        /// Maximum allowed CAD/PCB workpiece width or height in mm (machine bed budget; auto-fixable via `--fix`).
        #[arg(long)]
        max_cad_width_mm: Option<f64>,
        /// Minimum allowed CAD/PCB trace width or drill diameter in mm (DRC check).
        #[arg(long)]
        min_cad_feature_mm: Option<f64>,
        /// Flag email, feed, or web capture files with unredacted PII (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_web_pii: bool,
        /// Flag email, feed, or web capture files with tracking headers or `utm_*` params (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_web_tracking: bool,
        /// Flag emails whose SPF/DKIM/DMARC authentication headers report `fail`.
        #[arg(long)]
        forbid_web_auth_fail: bool,
        /// Maximum allowed P95 HTTP request latency in milliseconds (HAR/WARC).
        #[arg(long)]
        max_web_p95_ms: Option<f64>,
        /// Flag log/telemetry files with unredacted PII (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_log_pii: bool,
        /// Maximum allowed ERROR/FATAL entries in a log or trace file.
        #[arg(long)]
        max_log_errors: Option<usize>,
        /// Maximum allowed P95 latency in milliseconds in log/trace files.
        #[arg(long)]
        max_log_p95_ms: Option<f64>,
        /// Flag exposed private key blocks or private JWK components (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_private_keys: bool,
        /// Flag expired X.509 certificates or JWTs (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_expired_certs: bool,
        /// Flag weak cryptographic algorithms (`alg=none`, `MD5`, `SHA1`, `<2048`-bit RSA).
        #[arg(long)]
        forbid_weak_alg: bool,
        /// Flag SBOM components carrying strong copyleft licenses (`GPL`, `AGPL`, `SSPL`; auto-fixable via `--fix`).
        #[arg(long)]
        forbid_copyleft: bool,
        /// Flag unordered or broken X.509 PEM certificate chains (auto-fixable via `--fix`).
        #[arg(long)]
        require_valid_chain: bool,
        /// Flag insecure cleartext ports (`21`, `23`, `80`) in captures, firewalls, or proxy configs.
        #[arg(long)]
        forbid_insecure_ports: bool,
        /// Flag unmasked IPv4 addresses in network files (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_net_ips: bool,
        /// Flag unpinned `:latest` / tagless images or `@main` `GitHub` Actions refs (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_unpinned_images: bool,
        /// Flag hardcoded credentials in `DevOps`, `K8s`, Compose, Terraform, or CI workflows (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_devops_secrets: bool,
        /// Flag unhardened `DevOps` configs (root user, `privileged: true`, `0.0.0.0/0`, missing limits; auto-fixable via `--fix`).
        #[arg(long)]
        require_hardened_devops: bool,
        /// Flag circular dependency chains across stages, Compose services, Terraform blocks, CI jobs, or schemas (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_cyclic_devops_deps: bool,
        /// Flag unmasked IBANs, bank account/routing numbers, PANs, or SSNs in financial files (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_fin_pii: bool,
        /// Flag unbalanced double-entry postings or opening/closing statement balance mismatches (auto-fixable via `--fix`).
        #[arg(long)]
        require_balanced_ledger: bool,
        /// Flag duplicate transactions sharing `FITID` or `(date, amount, payee)` (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_fin_duplicates: bool,
        /// Flag invalid ISO 13616 IBAN MOD-97 or US ABA routing checksums in financial files.
        #[arg(long)]
        forbid_fin_invalid_ids: bool,
        /// Flag invalid DOI syntax, ORCID MOD 11-2, ISBN-10/13, or ISSN check digits in academic files.
        #[arg(long)]
        forbid_acad_invalid_ids: bool,
        /// Flag unstripped `LaTeX` `\todo`/`\fixme`/`\draft` markers, Org `TODO`/`COMMENT` headings, or draft comments (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_acad_drafts: bool,
        /// Flag citations missing a DOI or manuscripts with unresolved `\cite{key}` references.
        #[arg(long)]
        forbid_acad_missing_doi: bool,
        /// Flag manuscripts with unresolved `\cite{key}` or `[cite:@key]` references (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_acad_broken_citations: bool,
        /// Flag AI/ML datasets, model cards, or tensor metadata containing unredacted PII or API keys (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_ml_pii: bool,
        /// Flag tensor weight files (`Safetensors`, `NumPy`, `ONNX`) containing `NaN` or `Inf` values (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_ml_nan: bool,
        /// Flag AI/ML weight artifacts containing unsafe Python pickle headers or `data.pkl` signatures.
        #[arg(long)]
        forbid_ml_pickle: bool,
        /// Maximum allowed estimated inference VRAM in megabytes for AI/ML model weights.
        #[arg(long)]
        max_ml_vram_mb: Option<f64>,
        /// Flag clinical, biosignal, or medical imaging files exposing unredacted HIPAA Safe Harbor PHI (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_hipaa_phi: bool,
        /// Flag clinical records containing abnormal or critical lab/vital observations.
        #[arg(long)]
        forbid_med_abnormal: bool,
        /// Flag DICOM imaging files containing odd-group vendor private tags (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_dicom_private_tags: bool,
        /// Flag Tiled `.tmx`, `LDtk`, or `Aseprite` game assets containing hidden layers (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_game_hidden_layers: bool,
        /// Flag game assets with broken Yarn jumps, out-of-bounds atlas regions, or non-portable MTL texture paths.
        #[arg(long)]
        forbid_game_missing_refs: bool,
        /// Maximum allowed animation/mocap frames in `BVH` or `Aseprite` assets (auto-fixable via `--fix`).
        #[arg(long)]
        max_game_frames: Option<usize>,
        /// Flag CAN `ErrorFrame` entries, bad NMEA checksums, or non-finite samples (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_telem_errors: bool,
        /// Flag high-precision (`>= 4` dp) unmasked GPS coordinates in NMEA or `MAVLink` files (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_telem_gps_pii: bool,
        /// Flag URDF/SDF links missing inertial mass or revolute/prismatic joints missing `<limit>` bounds (auto-fixable via `--fix`).
        #[arg(long)]
        forbid_robot_invalid_joints: bool,
        /// Automatically repair fixable violations in place.
        #[arg(long)]
        fix: bool,
        /// Emit report as JSON.
        #[arg(long)]
        json: bool,
    },

    /// Watch a folder and automatically run a recipe on new or modified files (IFTTT mode).
    Watch {
        /// Path to the recipe file (`.yaml` or `.json`).
        recipe: PathBuf,
        /// Directory to watch recursively.
        input: PathBuf,
        /// Output directory for exported files.
        #[arg(short, long, default_value = "./export2-out")]
        output: PathBuf,
    },

    /// Run multiple watched-folder rules concurrently from a YAML multi-watch config.
    WatchAll {
        /// Path to multi-watcher YAML config (`watchers: [{ name, recipe, input, output }]`).
        config: PathBuf,
    },

    /// Write a starter multi-format Export² YAML recipe to disk.
    Init {
        /// Destination recipe path.
        #[arg(default_value = "export2.yaml")]
        path: PathBuf,
    },

    /// Start the Export² Model Context Protocol (MCP) server over stdio for AI agents.
    Mcp,

    /// Diagnose host video accelerators, `FFmpeg`/`ffprobe` paths, CPU threads, and Apple ML availability.
    Doctor {
        /// Emit diagnostics as JSON.
        #[arg(long)]
        json: bool,
    },

    /// Start the headless HTTP/1.1 media job server (`GET /health`, `POST /jobs`, `GET /jobs/:id`, webhooks).
    Serve {
        /// Bind address (default `127.0.0.1`; use `0.0.0.0` in Docker).
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// Listening port (default `8080`).
        #[arg(short, long, default_value_t = 8080)]
        port: u16,
        /// Bounded concurrent media worker count (default `2`).
        #[arg(short, long, default_value_t = 2)]
        workers: usize,
        /// Default output directory for jobs without an explicit `output` path.
        #[arg(short, long, default_value = "./export2-jobs")]
        output_dir: PathBuf,
        /// Optional bearer/API key required on all routes except `/health` (or set `EXPORT2_API_KEY`).
        #[arg(long)]
        api_key: Option<String>,
    },

    /// Perceptual & structural diff between two assets with optional PNG heatmap.
    Diff {
        /// Original (`before`) asset path.
        before: PathBuf,
        /// Modified (`after`) asset path.
        after: PathBuf,
        /// Optional path to write a highlighted PNG diff heatmap.
        #[arg(long)]
        heatmap: Option<PathBuf>,
        /// Fail (exit non-zero) if changed pixel percentage exceeds this threshold (`0.0..=100.0`).
        #[arg(long)]
        threshold: Option<f64>,
        /// Emit report as JSON.
        #[arg(long)]
        json: bool,
    },

    /// Pack multiple assets (PNG, SVG, PSD, Lottie, GLB) into a single texture atlas + JSON manifest.
    Atlas {
        /// Input asset paths.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Output atlas image path (`.png` or `.webp`).
        #[arg(short, long, default_value = "atlas.png")]
        output: PathBuf,
        /// Optional JSON sprite manifest path.
        #[arg(long)]
        manifest: Option<PathBuf>,
        /// Padding in pixels between sprites.
        #[arg(long, default_value_t = 4)]
        padding: u32,
        /// Maximum atlas row width in pixels.
        #[arg(long, default_value_t = 2048)]
        max_width: u32,
    },

    /// Render mixed 2D/SVG/PSD/Lottie/3D assets into a studio contact sheet grid image.
    ContactSheet {
        /// Input asset paths.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Output image path.
        #[arg(short, long, default_value = "contact-sheet.png")]
        output: PathBuf,
        /// Number of columns in the grid.
        #[arg(long, default_value_t = 4)]
        columns: u32,
        /// Cell width & height in pixels.
        #[arg(long, default_value_t = 192)]
        cell_size: u32,
        /// Gap between cells in pixels.
        #[arg(long, default_value_t = 12)]
        gap: u32,
        /// Background hex/name color (default `#f5f4f0`).
        #[arg(long, default_value = "#f5f4f0")]
        background: String,
    },

    /// Assemble multiple frames (PNG/SVG/WebP) into a looping animated GIF.
    Gif {
        /// Ordered input frame paths.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Output `.gif` path.
        #[arg(short, long, default_value = "animation.gif")]
        output: PathBuf,
        /// Playback framerate (`1..=60`).
        #[arg(long, default_value_t = 12)]
        fps: u32,
    },

    /// Hardware-accelerated video transcoder (`HandBrake` + `FFmpeg` parity, streaming I/O, HLS, split, subtitles).
    Video(Box<video::VideoArgs>),

    /// Join multiple video clips losslessly (`-c copy`) or with smooth `xfade` transitions.
    VideoConcat {
        /// Ordered input video clips (at least 2).
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Output video file path.
        #[arg(short, long)]
        output: PathBuf,
        /// Optional `xfade` transition (e.g. `fade`, `wipeleft`, `slideleft`, `dissolve`); omit for lossless stream copy.
        #[arg(long)]
        transition: Option<String>,
        /// Transition overlap duration in seconds (default `0.5`).
        #[arg(long, default_value_t = 0.5)]
        duration: f32,
    },

    /// Measure objective perceptual video quality (PSNR, SSIM, and VMAF when supported) between two clips.
    VideoDiff {
        /// Original reference video path.
        reference: PathBuf,
        /// Transcoded / distorted video path.
        distorted: PathBuf,
        /// Emit metrics as JSON.
        #[arg(long)]
        json: bool,
    },

    /// Compile a plain-English automation goal into a deterministic Export² YAML recipe.
    Make {
        /// Plain-English description (e.g. "make all PNGs 1:1 smart-crop WebP under 150KB").
        prompt: String,
        /// Optional path to write the compiled YAML recipe.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Emit compiled intent as JSON instead of YAML.
        #[arg(long)]
        json: bool,
    },

    /// Package files into a `.zip` archive containing a SHA-256 `export2-receipt.json`.
    Bundle {
        /// Files to include in the archive.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Output `.zip` archive path.
        #[arg(short, long, default_value = "export2-bundle.zip")]
        output: PathBuf,
    },

    /// Scaffold a GitHub Actions asset-linting workflow and optional Git pre-commit hook.
    CiInit {
        /// Target repository directory (default: current directory).
        #[arg(default_value = ".")]
        root: PathBuf,
        /// Also install a `.git/hooks/pre-commit` script.
        #[arg(long)]
        pre_commit: bool,
    },

    /// Print shell completion script (`zsh`, `bash`, or `fish`).
    Completions {
        /// Target shell: `zsh`, `bash`, or `fish`.
        shell: String,
    },

    /// Generate a macOS Finder Quick Action `.workflow` bundle for any Export² recipe.
    QuickAction {
        /// Recipe YAML/JSON path invoked by Finder.
        recipe: PathBuf,
        /// Quick Action display name in Finder context menu.
        #[arg(short, long, default_value = "Export² Run Recipe")]
        name: String,
        /// Output directory for the `.workflow` bundle.
        #[arg(short, long, default_value = ".")]
        output_dir: PathBuf,
    },

    /// Explode a multi-layer (PSD/SVG/Lottie) or multi-frame (GIF) asset into individual files inside a `.zip` bundle.
    Explode {
        /// Input PSD, SVG, GIF, Lottie JSON, or dotLottie file.
        input: PathBuf,
        /// Output `.zip` archive path.
        #[arg(short, long, default_value = "exploded.zip")]
        output: PathBuf,
    },

    /// Native macOS integrations (Quick Actions, `launchd` `LaunchAgents`, Raycast, Folder Actions, Clipboard, `QuickLook`, Finder tags).
    Macos {
        #[command(subcommand)]
        action: MacosAction,
    },

    /// Photo, Camera RAW (`DNG`/`CR2`/`NEF`/`ARW`), Next-Gen (`AVIF`/`JXL`), and CMYK Print Prep pipeline.
    Photo(Box<PhotoArgs>),

    /// Document, Office Deck & Publishing pipeline (`PDF`, `DOCX`, `PPTX`, `EPUB`, `Markdown`, `RTF`).
    Doc(Box<DocArgs>),

    /// Merge two or more documents (`PDF`, `DOCX`, `PPTX`, `EPUB`, `MD`, `RTF`) into a single multi-page PDF.
    DocMerge {
        /// Ordered input document files to merge.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination merged PDF file path.
        #[arg(short, long)]
        output: PathBuf,
    },

    /// Data, Spreadsheets & Structured Formats pipeline (`CSV`, `TSV`, `XLSX`, `JSON`, `JSONL`, `YAML`, `TOML`, `XML`, `SQL`).
    Data(Box<DataArgs>),

    /// Merge multiple datasets (`CSV`, `TSV`, `XLSX`, `JSON`, `JSONL`, `YAML`, `TOML`, `XML`, `SQL`) into a multi-sheet Excel `.xlsx` workbook.
    DataMerge {
        /// Ordered input dataset files to pack as worksheets.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination multi-sheet Excel `.xlsx` path.
        #[arg(short, long)]
        output: PathBuf,
    },

    /// Localization, app configs, calendar & contacts: cross-convert `xcstrings`, `.strings`, Android `strings.xml`, `.arb`, `.po`, `.xliff`, `.properties`, `.ini`, `.env`, `.ics`, `.vcf`, `CSV`/`XLSX`.
    Loc(Box<LocArgs>),

    /// Merge multiple localization or config files (e.g. `en.arb`, `fr.arb`, `de.po`) into one unified `.xcstrings`, `.xliff`, `.xlsx`, or `.csv`.
    LocMerge {
        /// Ordered input localization/config files to merge.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination unified catalog path (`.xcstrings`, `.xliff`, `.xlsx`, `.csv`, `.env`, `.ics`, `.vcf`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// Geospatial, GIS, GPS tracks & cartography: cross-convert `geojson`, `geojsonl`, `kml`, `kmz`, `gpx`, `topojson`, `wkt`, `polyline`, `shp`, `svg`, `png`, `csv`/`xlsx`.
    Geo(Box<GeoArgs>),

    /// Merge multiple geospatial layers (`geojson`, `gpx`, `kml`, `kmz`, `topojson`, `wkt`, `polyline`, `shp`, `csv`) into one unified map or layer.
    GeoMerge {
        /// Ordered input geospatial layers to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination unified geospatial or map output path (`.geojson`, `.kml`, `.kmz`, `.gpx`, `.topojson`, `.wkt`, `.svg`, `.png`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// Scientific, bioinformatics, genomics & molecular structure pipeline (`fasta`, `fastq`, `gbk`, `gff3`, `bed`, `biovcf`, `pdb`, `mmcif`, `sdf`, `obj`/`stl`, `svg`/`png`).
    Bio(Box<BioArgs>),

    /// Merge multiple scientific/bio files (`fasta`, `fastq`, `gbk`, `gff3`, `bed`, `biovcf`, `pdb`, `mmcif`, `sdf`) into one unified output.
    BioMerge {
        /// Ordered input scientific/bio files to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination unified bio or molecular output path (`.fasta`, `.fastq`, `.gff3`, `.bed`, `.bio.vcf`, `.pdb`, `.cif`, `.sdf`, `.svg`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// 2D CAD, technical drawings, PCB artwork & CAM pipeline (`dxf`, `gcode`, `hpgl`, `gerber`, `excellon`, `kicad-pcb`, `step`, `iges`, `dst`, `svg`, `obj`/`stl`/`glb`).
    Cad(Box<CadArgs>),

    /// Merge multiple CAD/PCB/CAM layers (`dxf`, `gerber`, `excellon`, `kicad-pcb`, `gcode`, `hpgl`, `step`, `iges`, `dst`) into one unified stackup.
    CadMerge {
        /// Ordered input CAD/PCB/CAM files to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination unified stackup path (`.dxf`, `.gbr`, `.kicad_pcb`, `.svg`, `.obj`, `.stl`, `.glb`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// Music, MIDI, sheet notation, lead sheet & chiptune pipeline (`midi`, `musicxml`, `mxl`, `abc`, `lilypond`, `chordpro`, `rtttl`, `mml`, `midcsv`, `wav`, `svg`).
    Music(Box<MusicArgs>),

    /// Merge multiple music/MIDI/notation files into one multi-track score or MIDI sequence.
    MusicMerge {
        /// Ordered input music files to combine as tracks.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination merged file path (`.mid`, `.musicxml`, `.mxl`, `.abc`, `.ly`, `.midcsv`, `.wav`, `.svg`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// Archive & software package pipeline (`zip`, `tar`, `tar.gz`, `gz`, `cpio`, `ar`, `deb`, `whl`, `jar`, `json`, `csv`, `md`, `html`, `svg`, `png`).
    Archive(Box<ArchiveArgs>),

    /// Merge multiple archives or packages into one unified archive container.
    ArchiveMerge {
        /// Ordered input archive or package files to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination merged archive path (`.zip`, `.tar`, `.tar.gz`, `.cpio`, `.ar`, `.deb`, `.whl`, `.jar`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// Email, syndication feed & web capture pipeline (`eml`, `mbox`, `har`, `warc`, `rss`, `atom`, `jsonfeed`, `opml`, `mhtml`, `json`, `csv`, `md`, `html`, `svg`, `png`).
    Web(Box<WebArgs>),

    /// Merge multiple email threads, syndication feeds, or web captures into one unified container.
    WebMerge {
        /// Ordered input email, feed, or web capture files to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination merged output path (`.mbox`, `.eml`, `.har`, `.warc`, `.rss`, `.atom`, `.jsonfeed`, `.opml`, `.mhtml`, `.svg`, `.png`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// Logs, telemetry, traces, flamegraphs & metrics pipeline (`syslog`, `cef`, `leef`, `clf`, `logfmt`, `otlp`, `ctrace`, `folded`, `prom`, `json`, `csv`, `md`, `html`, `svg`, `png`).
    Log(Box<LogArgs>),

    /// Merge multiple log, trace, flamegraph, or metric streams into one unified output.
    LogMerge {
        /// Ordered input log/telemetry files to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination merged output path (`.logfmt`, `.syslog`, `.cef`, `.leef`, `.clf`, `.otlp`, `.ctrace`, `.folded`, `.prom`, `.svg`, `.png`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// Crypto, PKI, certificates, keys, tokens & SBOM pipeline (`pem`, `der`, `csr`, `jwk`, `jwks`, `jwt`, `sshkey`, `pgp`, `sbom`, `json`, `csv`, `md`, `html`, `svg`, `png`).
    Sec(Box<SecArgs>),

    /// Merge multiple certificates, JWKs, SSH keys, or SBOMs into one unified security bundle.
    SecMerge {
        /// Ordered input security artifact paths to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination merged output path (`.pem`, `.jwks`, `.sshkey`, `.sbom`, `.svg`, `.png`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// Networking, packet captures, flows, DNS & proxy pipeline (`pcap`, `pcapng`, `zone`, `hosts`, `netflow`, `zeek`, `iptables`, `haproxy`, `nginx`, `json`, `csv`, `md`, `html`, `svg`, `png`).
    Net(Box<NetArgs>),

    /// Merge multiple packet captures, flow logs, DNS zones, hosts tables, or proxy configs.
    NetMerge {
        /// Ordered input network files to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination merged output path (`.pcap`, `.pcapng`, `.zone`, `.hosts`, `.netflow`, `.zeek`, `.svg`, `.png`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// Cloud, `DevOps`, `IaC` & API schema pipeline (`dockerfile`, `compose`, `k8s`, `tf`, `openapi`, `graphql`, `proto`, `gha`, `helm`, `json`, `csv`, `md`, `html`, `svg`, `png`).
    Devops(Box<DevopsArgs>),

    /// Merge multiple `DevOps`, `K8s`, Compose, Terraform, or API schema files into one unified bundle.
    DevopsMerge {
        /// Ordered input `DevOps`/`IaC`/schema files to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination merged output path (`.k8s`, `.compose`, `.tf`, `.openapi`, `.graphql`, `.proto`, `.svg`, `.png`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// Finance, accounting, banking & filing pipeline (`ofx`, `qif`, `mt940`, `camt053`, `pain001`, `ach`, `beancount`, `ledger`, `xbrl`, `json`, `csv`, `xlsx`, `md`, `html`, `svg`, `png`).
    Fin(Box<FinArgs>),

    /// Merge multiple bank statements, payment batches, ledgers, or XBRL filings into one unified output.
    FinMerge {
        /// Ordered input finance/accounting files to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination merged output path (`.ofx`, `.qif`, `.mt940`, `.camt053`, `.beancount`, `.ledger`, `.csv`, `.xlsx`, `.svg`, `.png`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// Academic, citation, `LaTeX`, and knowledge-graph pipeline (`bib`, `ris`, `csljson`, `enw`, `tex`, `org`, `ttl`, `jsonld`, `graphml`, `json`, `csv`, `md`, `html`, `svg`, `png`).
    Acad(Box<AcadArgs>),

    /// Merge multiple bibliographies, manuscripts, or RDF/GraphML knowledge graphs into one deduplicated output.
    AcadMerge {
        /// Ordered input academic/citation/knowledge-graph files to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination merged output path (`.bib`, `.ris`, `.csljson`, `.enw`, `.tex`, `.org`, `.ttl`, `.jsonld`, `.graphml`, `.svg`, `.png`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// AI, ML weights, datasets, tokenizers, evals, and PEFT adapters (`gguf`, `safetensors`, `onnx`, `npy`, `hftok`, `chatjsonl`, `modelcard`, `mleval`, `peft`, `json`, `csv`, `md`, `html`, `svg`, `png`).
    Ml(Box<MlArgs>),

    /// Merge multiple AI/ML datasets, weight headers, tokenizers, or eval reports into one deduplicated output.
    MlMerge {
        /// Ordered input AI/ML files to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination merged output path (`.chatjsonl`, `.gguf`, `.safetensors`, `.hftok`, `.mleval`, `.modelcard`, `.json`, `.csv`, `.svg`, `.png`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// Healthcare, clinical records, biosignals & medical imaging (`dcm`, `hl7`, `fhirjson`, `fhirndjson`, `cda`, `edf`, `nii`, `hea`, `astm`, `json`, `csv`, `md`, `html`, `svg`, `png`).
    Med(Box<MedArgs>),

    /// Merge multiple clinical records, HL7/FHIR/ASTM bundles, or imaging metadata files into one deduplicated output.
    MedMerge {
        /// Ordered input medical files to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination merged output path (`.fhirjson`, `.fhirndjson`, `.hl7`, `.cda`, `.astm`, `.json`, `.csv`, `.md`, `.svg`, `.png`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// Game dev, voxels, mocap, tilemaps, sprites, fonts, atlases, PBR materials & dialogue (`vox`, `bvh`, `tmx`, `ldtk`, `aseprite`, `fnt`, `atlas`, `mtl`, `yarn`, `json`, `csv`, `md`, `html`, `svg`, `png`).
    Game(Box<GameArgs>),

    /// Merge multiple game assets (atlases, PBR materials, dialogue scripts, tilemaps, or voxels) into one deduplicated output.
    GameMerge {
        /// Ordered input game asset files to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination merged output path (`.atlas`, `.mtl`, `.yarn`, `.tmx`, `.ldtk`, `.vox`, `.json`, `.csv`, `.svg`, `.png`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },

    /// Automotive, robotics, CAN bus, ROS 2 MCAP, URDF/SDF, NMEA, `InfluxDB` LP & `MAVLink` waypoints (`dbc`, `canasc`, `candump`, `mcap`, `urdf`, `gsdf`, `nmea`, `influxlp`, `waypoints`, `json`, `csv`, `md`, `html`, `svg`, `png`).
    Telemetry(Box<TelemetryArgs>),

    /// Merge multiple CAN, ROS 2 MCAP, URDF/SDF, NMEA, `InfluxDB` LP, or waypoint files into one output.
    TelemetryMerge {
        /// Ordered input telemetry/robotics files to combine.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Destination merged output path (`.candump`, `.dbc`, `.mcap`, `.urdf`, `.nmea`, `.lp`, `.waypoints`, `.svg`, `.png`).
        #[arg(short, long)]
        output: PathBuf,
        /// Optional explicit target format.
        #[arg(short, long)]
        format: Option<Format>,
    },
}

#[derive(Debug, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "CLI flags map 1:1 to telemetry pipeline switches")]
struct TelemetryArgs {
    /// Input `.dbc`, `.canasc`, `.candump`, `.mcap`, `.urdf`, `.world`, `.nmea`, `.lp`, or `.waypoints` file.
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit output format.
    #[arg(short, long)]
    format: Option<Format>,
    /// Keep only matching CAN IDs (comma-separated hex like `0x100,0x201`).
    #[arg(long)]
    can_ids: Option<String>,
    /// Keep only matching ROS/MCAP topics or channels (comma-separated).
    #[arg(long)]
    topics: Option<String>,
    /// Filter signals, frames, or links by substring query.
    #[arg(long)]
    query: Option<String>,
    /// Downsample/decimate telemetry or GNSS stream to target Hz (`0.1..=1000`).
    #[arg(long)]
    resample_hz: Option<f64>,
    /// Rebase timestamps so the trace begins at `start_sec`.
    #[arg(long)]
    rebase_time: Option<f64>,
    /// Mask/anonymize GPS coordinates to N decimal places (`0..=6`).
    #[arg(long)]
    anonymize_gps: Option<u8>,
    /// Optional latitude offset in degrees applied when `--anonymize-gps` is set.
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    shift_lat: f64,
    /// Optional longitude offset in degrees applied when `--anonymize-gps` is set.
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    shift_lon: f64,
    /// Clamp `MAVLink` waypoint altitude (meters).
    #[arg(long)]
    max_altitude_m: Option<f64>,
    /// Clamp speed or joint velocity limit (m/s or rad/s).
    #[arg(long)]
    max_speed_mps: Option<f64>,
    /// Clamp URDF/SDF joint effort limit (N or N*m).
    #[arg(long)]
    max_effort: Option<f64>,
    /// Strip CAN `ErrorFrame` records, invalid NMEA checksums, and non-finite samples.
    #[arg(long)]
    strip_errors: bool,
    /// Normalize imperial/nautical units (`mph`, `km/h`, `knots`, `ft`, `degF`) to SI.
    #[arg(long)]
    normalize_units: bool,
    /// Repair missing URDF/SDF inertial masses and revolute/prismatic joint `<limit>` bounds.
    #[arg(long)]
    audit_robot: bool,
    /// Strip DBC `CM_` comments, CAN/Influx comments, and non-essential metadata.
    #[arg(long)]
    strip_metadata: bool,
    /// Sort telemetry frames, signals, links, or waypoints (`time`, `id`, `name`).
    #[arg(long)]
    sort: Option<String>,
    /// Sort descending.
    #[arg(long)]
    desc: bool,
    /// Emit structured JSON summary.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "CLI flags map 1:1 to game pipeline switches")]
struct GameArgs {
    /// Input `MagicaVoxel` `.vox`, BVH `.bvh`, Tiled `.tmx`, `LDtk` `.ldtk`, Aseprite `.aseprite`, `BMFont` `.fnt`, `.atlas`, `.mtl`, or `.yarn` file.
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit output format.
    #[arg(short, long)]
    format: Option<Format>,
    /// Strip hidden/invisible tile or sprite layers.
    #[arg(long)]
    strip_hidden_layers: bool,
    /// Scale voxel coordinates or BVH bone offsets by factor (e.g. `0.5`).
    #[arg(long)]
    scale_voxels: Option<f64>,
    /// Trim BVH mocap or Aseprite frames starting from frame index.
    #[arg(long)]
    start_frame: Option<usize>,
    /// Trim BVH mocap or Aseprite frames up to exclusive end frame index.
    #[arg(long)]
    end_frame: Option<usize>,
    /// Resample BVH mocap or Aseprite animations to target FPS (`1..=240`).
    #[arg(long)]
    resample_fps: Option<f64>,
    /// Prune empty tile layers, zero-size regions, zero kerning pairs, or unreachable Yarn nodes.
    #[arg(long)]
    prune_unused: bool,
    /// Quantize `MagicaVoxel` or Aseprite color palette down to N colors (`2..=256`).
    #[arg(long)]
    quantize_palette: Option<usize>,
    /// Filter regions, glyphs, entities, materials, or Yarn nodes by substring.
    #[arg(long)]
    query: Option<String>,
    /// Minimum pixel width/height threshold when filtering regions/glyphs.
    #[arg(long)]
    min_size: Option<u32>,
    /// Normalize MTL PBR scalar ranges and Windows texture paths.
    #[arg(long)]
    normalize_pbr: bool,
    /// Strip Yarn `//` and MTL `#` comments.
    #[arg(long)]
    strip_comments: bool,
    /// Sort game regions, materials, layers, or dialogue nodes (`name`, `size`, `id`).
    #[arg(long)]
    sort: Option<String>,
    /// Sort descending.
    #[arg(long)]
    desc: bool,
    /// Emit structured JSON summary.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "CLI flags map 1:1 to healthcare/clinical pipeline switches")]
struct MedArgs {
    /// Input DICOM, HL7 v2, FHIR R4 JSON/NDJSON, C-CDA, EDF/EDF+, NIfTI-1, WFDB `.hea`, or ASTM E1394 file.
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit target format.
    #[arg(short, long)]
    format: Option<Format>,
    /// Redact HIPAA Safe Harbor 18 identifiers (patient names, DOB, MRN, SSN, phone, address, accession, physician, DICOM `(0010,xxxx)`).
    #[arg(long)]
    deidentify_hipaa: bool,
    /// Filter observations by code or test display substring (e.g. `2345-7`, `GLU`).
    #[arg(long)]
    code: Option<String>,
    /// Keep only abnormal or critical flagged clinical observations.
    #[arg(long)]
    abnormal_only: bool,
    /// Minimum numeric observation value filter.
    #[arg(long)]
    min_value: Option<f64>,
    /// Maximum numeric observation value filter.
    #[arg(long)]
    max_value: Option<f64>,
    /// Case-insensitive observation substring query.
    #[arg(long)]
    query: Option<String>,
    /// Keep (or drop with `--drop-channels`) EDF/WFDB channels matching comma-separated substrings.
    #[arg(long, value_delimiter = ',')]
    channels: Vec<String>,
    /// Drop channels specified by `--channels` instead of keeping them.
    #[arg(long)]
    drop_channels: bool,
    /// Trim EDF/WFDB biosignal waveform starting at this second offset.
    #[arg(long)]
    start_secs: Option<f64>,
    /// Optional EDF/WFDB biosignal waveform end second offset.
    #[arg(long)]
    end_secs: Option<f64>,
    /// Normalize clinical lab & vital units to SI/UCUM (`degF -> Cel`, `lb -> kg`, `mg/dL -> mmol/L`).
    #[arg(long)]
    normalize_units: bool,
    /// Set DICOM / `NIfTI` grayscale window center (`WL`).
    #[arg(long)]
    window_center: Option<f64>,
    /// Set DICOM / `NIfTI` grayscale window width (`WW`).
    #[arg(long)]
    window_width: Option<f64>,
    /// Strip free-text clinical notes (`NTE`, `C|`, WFDB `#`, `NIfTI` `descrip`) and odd-group DICOM private tags.
    #[arg(long)]
    strip_notes: bool,
    /// Sort observations, patients, or channels by `code`, `value`, `time`, or `name`.
    #[arg(long)]
    sort: Option<String>,
    /// Sort descending (used with `--sort`).
    #[arg(long)]
    desc: bool,
    /// Evaluate every numeric observation against its reference range and update abnormal flags.
    #[arg(long)]
    flag_abnormal: bool,
    /// Resample `EDF` / `WFDB` biosignal waveform channels to this target Hz (e.g. `250`).
    #[arg(long)]
    resample_hz: Option<f64>,
    /// Emit JSON summary instead of plain text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "CLI flags map 1:1 to AI/ML pipeline switches")]
struct MlArgs {
    /// Input GGUF, Safetensors, ONNX, `NumPy` `.npy`, HF Tokenizer, Chat/SFT JSONL, Model Card, ML Eval, or PEFT/LoRA config file.
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit target format.
    #[arg(short, long)]
    format: Option<Format>,
    /// Mask emails, API keys, secrets, SSNs, and IPs in ML datasets, model cards, and tensor metadata.
    #[arg(long)]
    redact_pii: bool,
    /// Deduplicate chat/SFT examples, duplicate tensors, vocabulary entries, or eval tasks.
    #[arg(long)]
    dedupe: bool,
    /// Convert chat/SFT dataset schema (`openai`, `sharegpt`, `alpaca`, `dpo`).
    #[arg(long)]
    chat_schema: Option<String>,
    /// Filter chat/SFT examples requiring a specific role (`system`, `user`, `assistant`).
    #[arg(long)]
    role: Option<String>,
    /// Filter chat/SFT examples with at least this many approximate tokens.
    #[arg(long)]
    min_tokens: Option<usize>,
    /// Filter chat/SFT examples with at most this many approximate tokens.
    #[arg(long)]
    max_tokens: Option<usize>,
    /// Filter chat/SFT examples or tensors containing this substring (case-insensitive).
    #[arg(long)]
    query: Option<String>,
    /// Strip custom metadata KV pairs from GGUF, Safetensors, ONNX, or model cards.
    #[arg(long)]
    strip_metadata: bool,
    /// Insert or update a metadata key-value entry (`KEY=VALUE`).
    #[arg(long)]
    set_meta: Option<String>,
    /// Project tensor quantization (`4`, `8`, or `16` bits) and recalculate VRAM estimates.
    #[arg(long)]
    quantize_bits: Option<u8>,
    /// Sort tensors, examples, eval tasks, or vocab by `name`, `params`, `tokens`, or `score`.
    #[arg(long)]
    sort: Option<String>,
    /// Sort descending (used with `--sort`).
    #[arg(long)]
    desc: bool,
    /// Replace non-finite (`NaN`/`Inf`) float weights (`F32`/`F64`/`F16`/`BF16`) and eval scores with `0.0`.
    #[arg(long)]
    sanitize_nan: bool,
    /// Truncate oversized chat/SFT/DPO example messages to fit within this approximate token budget.
    #[arg(long)]
    truncate_tokens: Option<usize>,
    /// Emit JSON summary instead of plain text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "CLI flags map 1:1 to academic/knowledge-graph pipeline switches")]
struct AcadArgs {
    /// Input `BibTeX`, RIS, CSL-JSON, `EndNote`, `LaTeX`, Org-mode, RDF Turtle, JSON-LD, or `GraphML` file.
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit target format.
    #[arg(short, long)]
    format: Option<Format>,
    /// Deduplicate citations (by normalized DOI or title+year), RDF triples, and graph edges.
    #[arg(long)]
    dedupe: bool,
    /// Normalize DOIs, ORCIDs, author formatting (`Last, First`), citation keys, and RDF prefixes.
    #[arg(long)]
    normalize: bool,
    /// Strip `LaTeX` `%` comments, `\todo`/`\fixme`/`\draft` macros, and Org `TODO`/`COMMENT` draft sections.
    #[arg(long)]
    strip_drafts: bool,
    /// Inclusive minimum publication year filter.
    #[arg(long)]
    min_year: Option<i32>,
    /// Inclusive maximum publication year filter.
    #[arg(long)]
    max_year: Option<i32>,
    /// Filter citations by entry type (`article`, `inproceedings`, `book`) or RDF/graph by predicate/label.
    #[arg(long)]
    entry_type: Option<String>,
    /// Sort citations by `year`, `author`, `title`, or `key`.
    #[arg(long)]
    sort: Option<String>,
    /// Sort descending (used with `--sort`).
    #[arg(long)]
    desc: bool,
    /// Anonymize author names and ORCIDs for double-blind peer review (`Anonymous Author N`).
    #[arg(long)]
    redact_authors: bool,
    /// Prune self-loops, duplicate edges, isolated orphan nodes, and unused RDF namespace prefixes.
    #[arg(long)]
    compact_graph: bool,
    /// Format bibliography exports (`md`, `html`) using `apa`, `ieee`, or `chicago` citation style.
    #[arg(long)]
    style: Option<String>,
    /// Remove unresolved `\cite{key}` and `[cite:@key]` references missing from the bibliography.
    #[arg(long)]
    prune_broken_cites: bool,
    /// Emit JSON summary instead of plain text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "CLI flags map 1:1 to finance/accounting pipeline switches")]
struct FinArgs {
    /// Input OFX, QIF, MT940, `camt.053`, `pain.001`, NACHA/ACH, Beancount, Ledger, or XBRL file.
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit target format.
    #[arg(short, long)]
    format: Option<Format>,
    /// Mask IBANs, account/routing numbers, PANs, and SSNs with `****`.
    #[arg(long)]
    redact_pii: bool,
    /// Reconcile unbalanced double-entry postings and recompute closing statement balances.
    #[arg(long)]
    reconcile: bool,
    /// Auto-categorize transactions using deterministic merchant/memo rules.
    #[arg(long)]
    categorize: bool,
    /// Convert all amounts to target ISO 4217 currency (`USD`, `EUR`, `GBP`, etc.).
    #[arg(long)]
    currency: Option<String>,
    /// Multiplicative FX exchange rate used with `--currency` (defaults to `1.0`).
    #[arg(long, default_value_t = 1.0)]
    rate: f64,
    /// Filter transactions by payee, memo, category, or account substring.
    #[arg(long)]
    query: Option<String>,
    /// Minimum absolute transaction amount filter.
    #[arg(long)]
    min_amount: Option<f64>,
    /// Maximum absolute transaction amount filter.
    #[arg(long)]
    max_amount: Option<f64>,
    /// Filter by direction (`credit` or `debit`).
    #[arg(long)]
    direction: Option<String>,
    /// Deduplicate repeated transactions sharing `FITID` or `(date, amount, payee)`.
    #[arg(long)]
    dedupe: bool,
    /// Sort transactions by `date`, `amount`, `payee`, or `category`.
    #[arg(long)]
    sort: Option<String>,
    /// Sort descending (used with `--sort`).
    #[arg(long)]
    desc: bool,
    /// Aggregate all transactions by category into a reconciled trial balance rollup.
    #[arg(long)]
    trial_balance: bool,
    /// Split gross transactions into net + paired tax entries at this percentage rate (e.g. `20.0`).
    #[arg(long)]
    split_tax: Option<f64>,
    /// Destination category/account for `--split-tax` entries (defaults to `Expenses:Taxes`).
    #[arg(long, default_value = "Expenses:Taxes")]
    tax_account: String,
    /// Emit JSON summary instead of plain text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "CLI flags map 1:1 to DevOps/IaC pipeline switches")]
struct DevopsArgs {
    /// Input `Dockerfile`, Compose, `K8s`, Terraform, `OpenAPI`, `GraphQL`, `Protobuf`, `GitHub` Actions, or Helm file.
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit target format.
    #[arg(short, long)]
    format: Option<Format>,
    /// Pin `:latest` / tagless images and `@main`/`@master` CI refs to a version tag (defaults to `1.0.0`).
    #[arg(long, num_args = 0..=1, default_missing_value = "1.0.0")]
    pin_versions: Option<String>,
    /// Mask hardcoded credentials (`PASSWORD`, `API_KEY`, `SECRET`, `TOKEN`, `sk_live_`, `ghp_`) with `${REDACTED}`.
    #[arg(long)]
    redact_secrets: bool,
    /// Harden containers, `K8s`, Terraform, and CI workflows (non-root user, drop `privileged`, add limits, restrict `0.0.0.0/0` & `write-all`).
    #[arg(long)]
    harden: bool,
    /// Filter items by kind substring (`Deployment`, `resource`, `endpoint`, `type`, `message`, `job`).
    #[arg(long)]
    kind: Option<String>,
    /// Filter items by name, image, or field substring.
    #[arg(long)]
    query: Option<String>,
    /// Deduplicate items by `(kind, name)`.
    #[arg(long)]
    dedupe: bool,
    /// Sort items by `name`, `kind`, `risk`, or `deps` (topological order).
    #[arg(long)]
    sort: Option<String>,
    /// Sort descending (used with `--sort`).
    #[arg(long)]
    desc: bool,
    /// Extract a deduplicated supply-chain BOM of container images, CI runners, and `GitHub` Actions refs.
    #[arg(long)]
    extract_images: bool,
    /// Prune dangling `depends_on`/`needs`/`COPY --from` refs, break cycles, and topologically sort items.
    #[arg(long)]
    validate_refs: bool,
    /// Emit JSON summary instead of plain text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "CLI flags map 1:1 to security/PKI pipeline switches")]
struct SecArgs {
    /// Input PEM, DER, CSR, JWK, JWKS, JWT, SSH key, PGP, or SBOM file.
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit target format.
    #[arg(short, long)]
    format: Option<Format>,
    /// Strip private key blocks and private JWK parameters (`d`, `p`, `q`, `k`).
    #[arg(long)]
    strip_private_keys: bool,
    /// Filter out expired certificates and JWTs.
    #[arg(long)]
    filter_expired: bool,
    /// Redact sensitive JWT claims (`sub`, `email`, `secret`, `token`) and personal subjects.
    #[arg(long)]
    redact_claims: bool,
    /// Deduplicate items by SHA-256 fingerprint.
    #[arg(long)]
    dedupe: bool,
    /// Sort items by `name`, `expiry`, `kind`, or `fingerprint`.
    #[arg(long)]
    sort: Option<String>,
    /// Sort descending (used with `--sort`).
    #[arg(long)]
    desc: bool,
    /// Canonicalize PEM labels/wrapping, deduplicate, and sort.
    #[arg(long)]
    normalize: bool,
    /// Order an X.509 PEM certificate chain leaf -> intermediate -> root.
    #[arg(long)]
    order_chain: bool,
    /// Comma-separated allowed SPDX license substrings for SBOM filtering (e.g. `MIT,Apache-2.0`).
    #[arg(long)]
    allow_license: Option<String>,
    /// Comma-separated denied SPDX license substrings for SBOM filtering (e.g. `GPL,AGPL`).
    #[arg(long)]
    deny_license: Option<String>,
    /// Emit JSON summary instead of plain text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "CLI flags map 1:1 to network/packet pipeline switches")]
struct NetArgs {
    /// Input PCAP, PCAPNG, DNS Zone, Hosts, `NetFlow`, Zeek, iptables, `HAProxy`, or Nginx file.
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit target format.
    #[arg(short, long)]
    format: Option<Format>,
    /// Filter by protocol or DNS record type (`tcp`, `udp`, `a`, `mx`, `https`).
    #[arg(long)]
    protocol: Option<String>,
    /// Filter by source or destination port.
    #[arg(long)]
    port: Option<u16>,
    /// Filter by IP address or hostname substring.
    #[arg(long)]
    ip_or_host: Option<String>,
    /// Filter by firewall action or directive (`ACCEPT`, `DROP`, `BIND`).
    #[arg(long)]
    action: Option<String>,
    /// Subnet-preserving IPv4 anonymization prefix bits (`8`, `16`, or `24`).
    #[arg(long)]
    anonymize_ip: Option<u8>,
    /// Deduplicate records or aggregate identical 5-tuple flows.
    #[arg(long)]
    dedupe: bool,
    /// Sort records by `timestamp`, `bytes`, `port`, or `name`.
    #[arg(long)]
    sort: Option<String>,
    /// Sort descending (used with `--sort`).
    #[arg(long)]
    desc: bool,
    /// Strip L7 packet payloads (truncate PCAP frames to headers) and scrub inline proxy secrets.
    #[arg(long)]
    strip_payload: bool,
    /// Cap retained record count.
    #[arg(long)]
    limit: Option<usize>,
    /// Filter records using a BPF-style boolean expression (e.g. `tcp and port 443 and not icmp`).
    #[arg(long)]
    bpf: Option<String>,
    /// Extract dissected `UDP/53` DNS queries or DNS zone records into normalized DNS entries.
    #[arg(long)]
    extract_dns: bool,
    /// Emit JSON summary instead of plain text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "CLI flags map 1:1 to log/telemetry pipeline switches")]
struct LogArgs {
    /// Input log, security event, trace, flamegraph, or metric file.
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit target format.
    #[arg(short, long)]
    format: Option<Format>,
    /// Minimum severity (`trace`, `debug`, `info`, `warn`, `error`, `fatal`).
    #[arg(long)]
    min_severity: Option<String>,
    /// Filter entries by service or host substring.
    #[arg(long)]
    service: Option<String>,
    /// Substring query matched across message, service, and fields.
    #[arg(long)]
    query: Option<String>,
    /// Minimum HTTP status code (inclusive).
    #[arg(long)]
    min_status: Option<u16>,
    /// Maximum HTTP status code (inclusive).
    #[arg(long)]
    max_status: Option<u16>,
    /// Redact emails, Bearer/API/password tokens, and IPv4 addresses.
    #[arg(long)]
    redact_pii: bool,
    /// Deduplicate repeated log entries (or merge identical flamegraph stacks).
    #[arg(long)]
    dedupe: bool,
    /// Sort entries by `timestamp`, `severity`, `duration`, or `value`.
    #[arg(long)]
    sort: Option<String>,
    /// Sort descending (used with `--sort`).
    #[arg(long)]
    desc: bool,
    /// Shift all parsed timestamps by signed milliseconds (e.g. `+3600000` or `-500`).
    #[arg(long, allow_hyphen_values = true)]
    time_shift_ms: Option<i64>,
    /// Extract inline `key=value` fields from message text.
    #[arg(long)]
    extract_fields: bool,
    /// Keep only these field keys when extracting fields (repeatable).
    #[arg(long)]
    keep_field: Vec<String>,
    /// Deterministic stride sampling (keep 1 in every N entries).
    #[arg(long)]
    sample: Option<usize>,
    /// Do not force-retain ERROR/FATAL entries when sampling.
    #[arg(long)]
    drop_errors_on_sample: bool,
    /// Cap retained entry count.
    #[arg(long)]
    limit: Option<usize>,
    /// Anonymize IPv4 addresses while preserving subnet prefix (`8`, `16`, or `24`).
    #[arg(long)]
    anonymize_ip: Option<u8>,
    /// Correlate trace spans by parent-child tree (pass empty string for all traces, or a `trace_id`).
    #[arg(long)]
    correlate_trace: Option<String>,
    /// Collapse noisy log entries into Drain-style templates (pass minimum occurrence count, e.g. `1`).
    #[arg(long)]
    cluster_patterns: Option<usize>,
    /// Emit JSON summary instead of plain text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "CLI flags map 1:1 to web/mail pipeline switches")]
struct WebArgs {
    /// Input email, feed, or web capture (`eml`, `mbox`, `har`, `warc`, `rss`, `atom`, `jsonfeed`, `opml`, `mhtml`).
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit target format.
    #[arg(short, long)]
    format: Option<Format>,
    /// Redact PII (emails, Authorization/Cookie/Bearer/API tokens, IPv4 addresses).
    #[arg(long)]
    redact_pii: bool,
    /// Explicit HTTP/MIME headers to strip (case-insensitive, repeatable).
    #[arg(long)]
    strip_header: Vec<String>,
    /// Strip tracking/routing headers (`Received`, `Cookie`, `User-Agent`, `Referer`) and `utm_*` query params.
    #[arg(long)]
    strip_tracking: bool,
    /// Strip MIME attachments from email or MHTML bundles.
    #[arg(long)]
    strip_attachments: bool,
    /// MIME prefixes to keep when stripping attachments (e.g. `image/`).
    #[arg(long)]
    keep_mime: Vec<String>,
    /// Substring query matched across title, body, URL, and tags.
    #[arg(long)]
    query: Option<String>,
    /// Substring matched against sender/author or URL domain.
    #[arg(long)]
    sender_or_domain: Option<String>,
    /// Minimum HTTP status code (inclusive, e.g. `400`).
    #[arg(long)]
    min_status: Option<u16>,
    /// Maximum HTTP status code (inclusive, e.g. `599`).
    #[arg(long)]
    max_status: Option<u16>,
    /// Deduplicate items by URL/GUID/Message-ID.
    #[arg(long)]
    dedupe: bool,
    /// Sort items by `date`, `title`, `duration`, or `size`.
    #[arg(long)]
    sort: Option<String>,
    /// Sort descending (used with `--sort`).
    #[arg(long)]
    desc: bool,
    /// Convert HTML bodies into clean plain text (stripping tags, scripts, styles).
    #[arg(long)]
    strip_html: bool,
    /// Keep at most N items.
    #[arg(long)]
    limit: Option<usize>,
    /// Canonicalize URLs (lowercase scheme/host, strip default ports and trackers, sort query keys).
    #[arg(long)]
    canonicalize_urls: bool,
    /// Strip `#fragment` suffixes when canonicalizing URLs.
    #[arg(long)]
    strip_fragments: bool,
    /// Upgrade `http://` links to `https://` when canonicalizing URLs.
    #[arg(long)]
    force_https: bool,
    /// Extract all discovered HTTP/HTTPS links into a flat link inventory.
    #[arg(long)]
    extract_links: bool,
    /// Keep duplicate extracted links instead of deduplicating (used with `--extract-links`).
    #[arg(long)]
    keep_duplicate_links: bool,
    /// Emit JSON summary instead of plain text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "CLI flags map 1:1 to archive pipeline switches")]
struct ArchiveArgs {
    /// Input archive or package (`zip`, `tar`, `tar.gz`, `tgz`, `gz`, `cpio`, `ar`, `deb`, `whl`, `jar`).
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit target format.
    #[arg(short, long)]
    format: Option<Format>,
    /// Keep only entries matching these glob or substring patterns.
    #[arg(long)]
    include: Vec<String>,
    /// Drop entries matching these glob or substring patterns.
    #[arg(long)]
    exclude: Vec<String>,
    /// Strip OS metadata junk (`.DS_Store`, `__MACOSX/`, `Thumbs.db`, `._*`).
    #[arg(long)]
    strip_junk: bool,
    /// Strip a leading directory prefix from all entries.
    #[arg(long)]
    strip_prefix: Option<String>,
    /// Strip N leading path components (like `tar --strip-components=N`).
    #[arg(long)]
    strip_components: Option<u8>,
    /// Prepend a root directory prefix to all entries.
    #[arg(long)]
    add_prefix: Option<String>,
    /// Deduplicate entries by normalized path.
    #[arg(long)]
    dedupe: bool,
    /// Deduplicate entries by identical SHA-256 content.
    #[arg(long)]
    dedupe_content: bool,
    /// Reproducible normalization: sanitize unsafe paths, sort entries, zero timestamps, normalize modes.
    #[arg(long)]
    normalize: bool,
    /// Compression level (`0` = store, `1..=9` = DEFLATE/Gzip level).
    #[arg(long)]
    level: Option<u8>,
    /// Flatten nested folders into a single top-level directory.
    #[arg(long)]
    flatten: bool,
    /// Optional separator when flattening directory paths (e.g. `"__"`).
    #[arg(long)]
    flatten_sep: Option<String>,
    /// Inject deterministic `export2-manifest.json` with per-file SHA-256 checksums.
    #[arg(long)]
    manifest: bool,
    /// Rewrite entry path substrings (`FROM:TO`, e.g. `src/:lib/`).
    #[arg(long)]
    rename: Option<String>,
    /// Set octal POSIX permissions on matching files (e.g. `755` or `644`).
    #[arg(long)]
    chmod: Option<String>,
    /// Optional glob or substring filter for `--chmod` (e.g. `*.sh`).
    #[arg(long)]
    chmod_pattern: Option<String>,
    /// Emit JSON summary instead of plain text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
struct MusicArgs {
    /// Input music file (`mid`, `musicxml`, `mxl`, `abc`, `ly`, `cho`, `rtttl`, `mml`, `midcsv`).
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit target format (`midi`, `musicxml`, `mxl`, `abc`, `lilypond`, `chordpro`, `rtttl`, `mml`, `midcsv`, `wav`, `flac`, `svg`, `png`, `pdf`, `lrc`, `srt`).
    #[arg(short, long)]
    format: Option<Format>,
    /// Transpose non-percussion notes and chords by semitones (`-48..=48`).
    #[arg(long, allow_hyphen_values = true)]
    transpose: Option<i8>,
    /// Set absolute tempo in BPM (`20..=360`).
    #[arg(long)]
    bpm: Option<f64>,
    /// Scale all tempo events by a factor (`0.25..=4.0`).
    #[arg(long)]
    tempo_scale: Option<f64>,
    /// Quantize note starts to musical grid (`4`, `8`, `12`, `16`, `24`, `32`).
    #[arg(long)]
    quantize: Option<u16>,
    /// Quantize pull strength (`0.0..=1.0`, defaults to `1.0`).
    #[arg(long, default_value_t = 1.0)]
    quantize_strength: f64,
    /// Normalize note velocities toward target (`1..=127`, e.g. `96`).
    #[arg(long)]
    normalize_velocity: Option<u8>,
    /// Keep only tracks matching these name substrings or 1-based indices.
    #[arg(long)]
    keep_track: Vec<String>,
    /// Strip tracks matching these name substrings or 1-based indices.
    #[arg(long)]
    strip_track: Vec<String>,
    /// Strip MIDI channel 10 (index 9) percussion tracks.
    #[arg(long)]
    strip_percussion: bool,
    /// Trim starting at beat offset (0-based quarter notes).
    #[arg(long)]
    trim_start_beats: Option<f64>,
    /// Trim ending at exclusive beat offset (quarter notes).
    #[arg(long)]
    trim_end_beats: Option<f64>,
    /// Humanize micro-timing by +/- milliseconds (`0..=100`).
    #[arg(long)]
    humanize_ms: Option<f64>,
    /// Humanize velocity by +/- range (`0..=64`, defaults to `10`).
    #[arg(long, default_value_t = 10)]
    humanize_vel: u8,
    /// Collapse all tracks into a single unified multi-voice track.
    #[arg(long)]
    merge_tracks: bool,
    /// Apply musical swing/shuffle ratio (`0.0..=0.5`, e.g. `0.33` for triplet swing).
    #[arg(long)]
    swing: Option<f64>,
    /// Swing subdivision grid (`8` or `16`, defaults to `8`).
    #[arg(long, default_value_t = 8)]
    swing_grid: u16,
    /// Arpeggiate simultaneous chords (`up`, `down`, or `up-down`).
    #[arg(long)]
    arpeggiate: Option<String>,
    /// Arpeggio step grid (`8`, `16`, or `32`, defaults to `16`).
    #[arg(long, default_value_t = 16)]
    arp_grid: u16,
    /// Emit JSON summary instead of plain text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
struct CadArgs {
    /// Input CAD, PCB, or CAM file (`dxf`, `gcode`, `hpgl`, `gerber`, `excellon`, `kicad_pcb`, `step`, `iges`, `dst`).
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit target format (`dxf`, `gcode`, `hpgl`, `gerber`, `excellon`, `kicad-pcb`, `step`, `iges`, `dst`, `svg`, `png`, `pdf`, `obj`, `stl`, `glb`).
    #[arg(short, long)]
    format: Option<Format>,
    /// Uniformly scale coordinates, widths, and drills (e.g. `25.4` for in->mm).
    #[arg(long)]
    scale: Option<f64>,
    /// Translate lower-left bounding box to `(margin, margin)` mm (`0.0` snaps to origin).
    #[arg(long)]
    normalize_origin: Option<f64>,
    /// Keep only layers matching this glob or substring.
    #[arg(long)]
    filter_layer: Option<String>,
    /// Remove layers matching this glob or substring.
    #[arg(long)]
    strip_layer: Option<String>,
    /// Flatten all layers into a single named production layer (e.g. `"0"`).
    #[arg(long)]
    flatten_layers: Option<String>,
    /// Reorder cutting paths via greedy nearest-neighbor TSP to minimize rapid air travel.
    #[arg(long)]
    optimize_toolpath: bool,
    /// Simplify polylines using Ramer-Douglas-Peucker tolerance in millimeters.
    #[arg(long)]
    simplify_mm: Option<f64>,
    /// Kerf / cutter radius offset in millimeters (positive outward, negative inward).
    #[arg(long)]
    offset_mm: Option<f64>,
    /// Step-and-repeat panelization as `COLS x ROWS` (e.g. `2x2` or `3x2`).
    #[arg(long)]
    panelize: Option<String>,
    /// Gap between panelized copies in millimeters (defaults to `2.0`).
    #[arg(long, default_value_t = 2.0)]
    panel_spacing_mm: f64,
    /// Set 3D extrusion or PCB thickness in millimeters (for `OBJ`/`STL`/`PLY`/`GLB`).
    #[arg(long)]
    extrude_mm: Option<f64>,
    /// Mirror CAD/PCB geometry horizontally (`x`) or vertically (`y`) around its center.
    #[arg(long)]
    mirror: Option<String>,
    /// Rotate CAD/PCB geometry around its center in degrees (CCW positive, e.g. `90`).
    #[arg(long)]
    rotate: Option<f64>,
    /// Emit JSON summary instead of plain text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "CLI flags map 1:1 to bio operation switches")]
struct BioArgs {
    /// Input scientific/bio file (`fasta`, `fastq`, `gbk`, `gff3`, `bed`, `biovcf`, `pdb`, `mmcif`, `sdf`).
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit target format (`fasta`, `fastq`, `genbank`, `gff3`, `bed`, `biovcf`, `pdb`, `mmcif`, `sdf`, `obj`, `stl`, `svg`, `png`, `csv`, `xlsx`).
    #[arg(short, long)]
    format: Option<Format>,
    /// Reverse-complement DNA/RNA sequences (IUPAC-aware) and reverse Phred quality strings.
    #[arg(long)]
    revcomp: bool,
    /// Transcribe DNA to RNA (`T -> U`).
    #[arg(long)]
    to_rna: bool,
    /// Reverse-transcribe RNA to DNA (`U -> T`).
    #[arg(long)]
    to_dna: bool,
    /// Translate nucleotide sequences to 1-letter amino acids (reading frame `1`, `2`, or `3`).
    #[arg(long)]
    translate_frame: Option<u8>,
    /// Trim low-quality Phred+33 bases from 5' and 3' ends of `FASTQ` reads.
    #[arg(long)]
    trim_phred: Option<u8>,
    /// Keep only records with length/atoms >= `min_len`.
    #[arg(long)]
    min_len: Option<usize>,
    /// Keep only records with length/atoms <= `max_len`.
    #[arg(long)]
    max_len: Option<usize>,
    /// Keep only reads/variants/features with mean Phred or QUAL/score >= `min_qual`.
    #[arg(long)]
    min_qual: Option<f64>,
    /// Strip water (`HOH`) and non-polymer `HETATM` ligands from `PDB`/`mmCIF` structures.
    #[arg(long)]
    strip_hetatm: bool,
    /// Center 3D molecular coordinates (`PDB`/`mmCIF`/`SDF`) at `(0, 0, 0)` Angstroms.
    #[arg(long)]
    center: bool,
    /// Strip descriptive headers, authors, comments, and `INFO` annotations.
    #[arg(long)]
    strip_metadata: bool,
    /// Scan all 6 reading frames and extract translated protein ORFs with at least `MIN_AA` residues.
    #[arg(long)]
    find_orfs: Option<usize>,
    /// Emit JSON summary instead of plain text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
struct GeoArgs {
    /// Input geospatial (`geojson`, `geojsonl`, `kml`, `kmz`, `gpx`, `topojson`, `wkt`, `polyline`, `shp`) or lat/lon tabular file.
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit output format (`geojson`, `geojsonl`, `kml`, `kmz`, `gpx`, `topojson`, `wkt`, `polyline`, `shp`, `svg`, `png`, `html`, `csv`, `xlsx`, `pdf`).
    #[arg(short, long)]
    format: Option<Format>,
    /// Simplify lines and polygon rings using Ramer-Douglas-Peucker tolerance in meters.
    #[arg(long)]
    simplify_m: Option<f64>,
    /// Round coordinate precision to `N` decimal places (`0..=10`).
    #[arg(long)]
    decimals: Option<u8>,
    /// Clip features to bounding box `min_lon,min_lat,max_lon,max_lat`.
    #[arg(long)]
    clip_bbox: Option<String>,
    /// Enforce RFC 7946 Right-Hand Rule polygon winding, close rings, and repair WGS84 bounds.
    #[arg(long)]
    rewind: bool,
    /// Filter to features matching geometry type (`Point`, `LineString`, `Polygon`, etc.).
    #[arg(long)]
    geometry_type: Option<String>,
    /// Filter to features containing property key.
    #[arg(long)]
    property_key: Option<String>,
    /// Filter to features whose `--property-key` value contains this substring.
    #[arg(long)]
    property_value: Option<String>,
    /// Strip properties (pass comma-separated keys to keep, or empty string to strip all).
    #[arg(long)]
    keep_properties: Option<String>,
    /// Strip timestamps and personal/device metadata.
    #[arg(long)]
    strip_metadata: bool,
    /// Emit JSON summary instead of plain text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "CLI boolean flags map directly to clap options"
)]
struct LocArgs {
    /// Input localization, config, calendar, contacts, or spreadsheet file.
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit output format (`xcstrings`, `strings`, `android-xml`, `arb`, `po`, `xliff`, `properties`, `ini`, `env`, `ics`, `vcf`, `csv`, `xlsx`, `markdown`, `html`, `pdf`, `png`).
    #[arg(short, long)]
    format: Option<Format>,
    /// Deterministically sort catalog keys alphabetically.
    #[arg(long)]
    sort: bool,
    /// Sort descending when `--sort` is set.
    #[arg(long)]
    desc: bool,
    /// Deduplicate repeated keys (keeping last entry).
    #[arg(long)]
    dedupe: bool,
    /// Keep only translations for this locale alongside the source language.
    #[arg(long)]
    locale: Option<String>,
    /// Keep only entries with empty / missing translations.
    #[arg(long)]
    missing_only: bool,
    /// Keep only entries whose key starts with this prefix.
    #[arg(long)]
    prefix: Option<String>,
    /// Fill missing / empty translations from source text (optionally pass a prefix like `[TODO] `).
    #[arg(long, num_args = 0..=1, default_missing_value = "")]
    fill_missing: Option<String>,
    /// Normalize format placeholders (`printf`, `apple`, `icu`, `mustache`).
    #[arg(long)]
    placeholders: Option<String>,
    /// Redact detected unmasked secrets (`API_KEY`, `SECRET`, `TOKEN`, `PASSWORD`, DSNs) with `REDACTED`.
    #[arg(long)]
    redact_secrets: bool,
    /// Emit structured JSON summary.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
struct DataArgs {
    /// Input dataset (`csv`, `tsv`, `xlsx`, `json`, `jsonl`, `yaml`, `toml`, `xml`, `sql`).
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit output format (`csv`, `tsv`, `xlsx`, `jsondata`, `jsonl`, `yaml`, `toml`, `xmldata`, `sql`, `markdown`, `html`, `pdf`, `svg`, `png`).
    #[arg(short, long)]
    format: Option<Format>,
    /// Comma-separated list of column names to keep and reorder (e.g. `id,name,revenue`).
    #[arg(long)]
    select: Option<String>,
    /// Filter rows with `column:op:value` (ops: `eq`, `neq`, `contains`, `starts_with`, `gt`, `gte`, `lt`, `lte`, `non_empty`).
    #[arg(long)]
    filter: Option<String>,
    /// Sort rows by this column name.
    #[arg(long)]
    sort: Option<String>,
    /// Sort descending when `--sort` is set.
    #[arg(long)]
    desc: bool,
    /// Deduplicate rows (optionally pass comma-separated key columns, e.g. `--dedupe email`).
    #[arg(long, num_args = 0..=1, default_missing_value = "")]
    dedupe: Option<String>,
    /// Maximum number of rows to keep.
    #[arg(long)]
    limit: Option<usize>,
    /// Zero-based starting row offset when `--limit` is set.
    #[arg(long, default_value_t = 0)]
    offset: usize,
    /// Detect and redact PII (emails, phones, SSNs, `IPv4` addresses, API keys/tokens) across dataset columns.
    #[arg(long)]
    mask_pii: bool,
    /// Emit structured JSON summary.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
struct DocArgs {
    /// Input document (`pdf`, `docx`, `pptx`, `epub`, `md`, `rtf`).
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit output format (`pdf`, `markdown`, `html`, `docx`, `pptx`, `epub`, `rtf`, `svg`, `png`).
    #[arg(short, long)]
    format: Option<Format>,
    /// Inclusive 1-based page/slide/chapter range (e.g. `1-3` or `2`).
    #[arg(long)]
    pages: Option<String>,
    /// Stamp a diagonal watermark across every page or slide.
    #[arg(long)]
    watermark: Option<String>,
    /// Watermark opacity (`0.05..=1.0`, default `0.22`).
    #[arg(long, default_value_t = 0.22)]
    watermark_opacity: f32,
    /// Watermark angle in degrees (default `38.0`).
    #[arg(long, default_value_t = 38.0, allow_hyphen_values = true)]
    watermark_angle: f32,
    /// Compress embedded images inside `DOCX`, `PPTX`, `EPUB`, or `PDF` in place.
    #[arg(long)]
    compress_images: bool,
    /// Maximum embedded image width when `--compress-images` is set (default `1600`).
    #[arg(long, default_value_t = 1600)]
    max_width: u32,
    /// Target JPEG quality (`1..=100`, default `78`).
    #[arg(short, long)]
    quality: Option<u8>,
    /// Strip author, creator, and editorial privacy metadata.
    #[arg(long)]
    strip_metadata: bool,
    /// Emit structured JSON summary.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, clap::Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "CLI boolean flags map directly to clap options"
)]
struct PhotoArgs {
    /// Input photo or Camera RAW file (`jpg`, `png`, `webp`, `tiff`, `heic`, `avif`, `jxl`, `dng`, `cr2`, `nef`, `arw`).
    input: PathBuf,
    /// Output file path (format inferred from extension unless `--format` is set).
    #[arg(short, long)]
    output: PathBuf,
    /// Optional explicit output format (e.g. `avif`, `jxl`, `dng`, `tiff`, `pdf`, `png`, `webp`, `jpeg`).
    #[arg(short, long)]
    format: Option<Format>,
    /// Linear-light exposure compensation in EV stops (`-4.0..=4.0`).
    #[arg(long, allow_hyphen_values = true)]
    ev: Option<f32>,
    /// White-balance warmth/coolness shift (`-1.0..=1.0`).
    #[arg(long, allow_hyphen_values = true)]
    temp: Option<f32>,
    /// White-balance green/magenta tint shift (`-1.0..=1.0`).
    #[arg(long, allow_hyphen_values = true)]
    tint: Option<f32>,
    /// Highlight recovery/boost (`-1.0..=1.0`).
    #[arg(long, allow_hyphen_values = true)]
    highlights: Option<f32>,
    /// Shadow lift/crush (`-1.0..=1.0`).
    #[arg(long, allow_hyphen_values = true)]
    shadows: Option<f32>,
    /// Skin-tone-safe vibrance (`-1.0..=1.0`).
    #[arg(long, allow_hyphen_values = true)]
    vibrance: Option<f32>,
    /// Rotate/flip pixels to upright orientation according to EXIF Orientation tag.
    #[arg(long)]
    auto_orient: bool,
    /// Strip GPS and location metadata while preserving clean image output.
    #[arg(long)]
    strip_gps: bool,
    /// Enable print-shop prepress pipeline (DPI, bleed, crop marks, CMYK soft-proof / output).
    #[arg(long)]
    print_prep: bool,
    /// Target print resolution in DPI (`72..=1200`, default `300`).
    #[arg(long, default_value_t = 300)]
    dpi: u32,
    /// Edge-extended bleed margin in millimeters (default `3.0`).
    #[arg(long, default_value_t = 3.0)]
    bleed_mm: f32,
    /// Draw corner registration crop marks and CMYK control patches.
    #[arg(long)]
    crop_marks: bool,
    /// Enable FOGRA39/SWOP CMYK soft-proof and emit genuine CMYK TIFF or `/DeviceCMYK` PDF when exporting to `tiff`/`pdf`.
    #[arg(long)]
    cmyk: bool,
    /// Total Area Coverage (TAC) ink limit percentage (`200..=400`, default `300`).
    #[arg(long, default_value_t = 300)]
    ink_limit: u16,
    /// Embed photographer / creator `Artist` metadata into EXIF/XMP.
    #[arg(long)]
    artist: Option<String>,
    /// Embed `Copyright` notice into EXIF/XMP.
    #[arg(long)]
    copyright: Option<String>,
    /// Output encoder quality (`1..=100`).
    #[arg(short, long)]
    quality: Option<u8>,
    /// Emit structured JSON summary.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Subcommand)]
enum MacosAction {
    /// Inspect native macOS codec and automation availability (`sips`, `afconvert`, `qlmanage`, `shortcuts`, `launchctl`).
    Status {
        /// Emit capabilities as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Install a Finder right-click Quick Action `.workflow` directly into `~/Library/Services` (or `--output-dir`).
    InstallQuickAction {
        /// Recipe YAML/JSON path.
        recipe: PathBuf,
        /// Display name in Finder Quick Actions menu.
        #[arg(short, long, default_value = "Export2 Pipeline")]
        name: String,
        /// Optional custom destination directory (defaults to `~/Library/Services`).
        #[arg(short, long)]
        output_dir: Option<PathBuf>,
    },
    /// Install a reboot-persistent `launchd` `WatchPaths` `LaunchAgent` `.plist` into `~/Library/LaunchAgents`.
    InstallLaunchAgent {
        /// Recipe YAML/JSON path.
        recipe: PathBuf,
        /// Input directory to monitor via macOS `WatchPaths`.
        input: PathBuf,
        /// Output directory for exported files.
        #[arg(short, long, default_value = "./export2-out")]
        output: PathBuf,
        /// Agent label name.
        #[arg(short, long, default_value = "studio")]
        name: String,
        /// Optional custom destination directory (defaults to `~/Library/LaunchAgents`).
        #[arg(long)]
        agents_dir: Option<PathBuf>,
    },
    /// Generate an executable Raycast Script Command `.sh` wired to a recipe.
    RaycastScript {
        /// Recipe YAML/JSON path.
        recipe: PathBuf,
        /// Command title in Raycast.
        #[arg(short, long, default_value = "Run Pipeline")]
        name: String,
        /// Output directory for processed files.
        #[arg(short, long, default_value = "./export2-out")]
        output: PathBuf,
        /// Directory where the `.sh` script will be written.
        #[arg(long, default_value = ".")]
        scripts_dir: PathBuf,
    },
    /// Generate a Finder Folder Action `.applescript`.
    FolderAction {
        /// Recipe YAML/JSON path.
        recipe: PathBuf,
        /// Folder Action display name.
        #[arg(short, long, default_value = "Auto Export")]
        name: String,
        /// Output directory for processed files.
        #[arg(short, long, default_value = "./export2-out")]
        output: PathBuf,
        /// Directory where the `.applescript` will be written.
        #[arg(long, default_value = ".")]
        scripts_dir: PathBuf,
    },
    /// Read an image from the macOS clipboard, convert it, and copy the result back to the clipboard.
    Clipboard {
        /// Target format (e.g. `png`, `webp`, `svg`, `datauri`, `ascii`).
        #[arg(short, long, default_value = "png")]
        format: Format,
        /// Optional resize width in pixels.
        #[arg(long)]
        width: Option<u32>,
        /// Optional color swap (`from:to`).
        #[arg(long)]
        recolor: Option<String>,
        /// Show a macOS Notification Center confirmation.
        #[arg(long)]
        notify: bool,
    },
    /// Render a macOS `QuickLook` PNG thumbnail for any local file using `qlmanage`.
    Quicklook {
        /// Input file path.
        input: PathBuf,
        /// Output PNG path.
        #[arg(short, long, default_value = "quicklook-thumb.png")]
        output: PathBuf,
        /// Maximum thumbnail edge in pixels.
        #[arg(long, default_value_t = 512)]
        size: u32,
    },
    /// Apply a macOS Finder color/search tag via `xattr` (and optionally reveal in Finder).
    Tag {
        /// File to tag.
        path: PathBuf,
        /// Finder tag label (e.g. `Exported`, `Blue`, `Green`).
        tag: String,
        /// Also reveal the file in Finder (`open -R`).
        #[arg(long)]
        reveal: bool,
    },
    /// Apple Vision neural image tasks on Apple Silicon (`cutout`, `ocr`, `classify`, `redact`, `deskew`).
    Vision {
        #[command(subcommand)]
        op: VisionAction,
    },
    /// Apple Neural Engine (`ANE`) Core ML runner & model cache (`probe`, `models`, `run`).
    Ane {
        #[command(subcommand)]
        op: AneAction,
    },
}

#[derive(Debug, Subcommand)]
enum VisionAction {
    /// Neural foreground subject cutout (`VNGenerateForegroundInstanceMaskRequest`).
    Cutout {
        /// Input image file.
        input: PathBuf,
        /// Output transparent PNG path.
        #[arg(short, long, default_value = "cutout.png")]
        output: PathBuf,
    },
    /// High-accuracy OCR text extraction (`VNRecognizeTextRequest`).
    Ocr {
        /// Input image file.
        input: PathBuf,
        /// Emit structured JSON with bounding boxes & confidences.
        #[arg(long)]
        json: bool,
    },
    /// Semantic image classification (`VNClassifyImageRequest`) with optional Finder Spotlight auto-tagging.
    Classify {
        /// Input image file.
        input: PathBuf,
        /// Number of top labels to return.
        #[arg(long, default_value_t = 6)]
        top: usize,
        /// Apply the top classification label directly as a macOS Finder Spotlight tag!
        #[arg(long)]
        tag: bool,
        /// Emit structured JSON.
        #[arg(long)]
        json: bool,
    },
    /// Privacy redaction blurring detected faces and/or OCR text lines.
    Redact {
        /// Input image file.
        input: PathBuf,
        /// Output PNG path.
        #[arg(short, long, default_value = "redacted.png")]
        output: PathBuf,
        /// Blur detected human faces.
        #[arg(long, default_value_t = true)]
        faces: bool,
        /// Blur detected OCR text lines.
        #[arg(long, default_value_t = true)]
        text: bool,
        /// Blur radius in pixels.
        #[arg(long, default_value_t = 14.0)]
        radius: f32,
    },
    /// Perspective-rectify a photographed document, whiteboard, or sketch.
    Deskew {
        /// Input image file.
        input: PathBuf,
        /// Output PNG path.
        #[arg(short, long, default_value = "deskewed.png")]
        output: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
enum AneAction {
    /// Probe Apple Silicon `ANE` & Vision capabilities and list cached Core ML models.
    Probe {
        /// Emit JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Run a local `.mlpackage` or `.mlmodelc` Core ML model on the Apple Neural Engine (`ANE`).
    Run {
        /// Path or cached filename of `.mlpackage` / `.mlmodelc` model.
        model: String,
        /// Input image file.
        input: PathBuf,
        /// Output PNG path.
        #[arg(short, long, default_value = "ane-out.png")]
        output: PathBuf,
        /// Compute unit target: `ane`, `all`, `gpu`, or `cpu`.
        #[arg(long, default_value = "ane")]
        compute: String,
    },
}

#[derive(Debug, clap::Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "CLI boolean flags map directly to clap options"
)]
struct ConvertArgs {
    /// Source asset file (PNG, JPG, WebP, GIF, PSD, SVG, Lottie JSON, GLB, glTF).
    input: PathBuf,
    /// Output file path. Format is inferred from extension unless `--format` is set.
    #[arg(short, long)]
    output: PathBuf,
    /// Explicit target format (png, jpg, webp, gif, svg, lottie, glb, gltf).
    #[arg(short, long)]
    format: Option<Format>,
    /// Strip layers/nodes: `all`, `hidden`, or a glob pattern (e.g. `guide*`). Repeatable.
    #[arg(long = "strip-layers")]
    strip_layers: Vec<String>,
    /// Flatten layer hierarchy while keeping visible artwork.
    #[arg(long)]
    flatten: bool,
    /// Swap color in `from:to` form (e.g. `red:blue` or `#ff0000:#0055ff`). Repeatable.
    #[arg(long = "recolor")]
    recolor: Vec<String>,
    /// Color match tolerance `0.0..=1.0` for `--recolor`.
    #[arg(long, default_value_t = DEFAULT_COLOR_TOLERANCE)]
    tolerance: f32,
    /// Restrict `--recolor` to materials matching this glob (for GLB/glTF).
    #[arg(long)]
    material: Option<String>,
    /// Resize width in pixels (or max texture width for GLB).
    #[arg(long)]
    width: Option<u32>,
    /// Resize height in pixels (or max texture height for GLB).
    #[arg(long)]
    height: Option<u32>,
    /// Crop uniform or transparent borders.
    #[arg(long)]
    trim: bool,
    /// Remove solid/edge-connected background into transparent alpha.
    #[arg(long)]
    remove_bg: bool,
    /// Color tolerance (`0..=255`) for `--remove-bg`.
    #[arg(long, default_value_t = 28)]
    bg_tolerance: u8,
    /// Soft alpha feathering band (`0..=120`) for `--remove-bg`.
    #[arg(long, default_value_t = 16)]
    bg_feather: u8,
    /// Composite an overlay PNG/SVG watermark onto the asset.
    #[arg(long)]
    composite: Option<String>,
    /// Convert colors to grayscale.
    #[arg(long)]
    grayscale: bool,
    /// Invert RGB channels.
    #[arg(long)]
    invert: bool,
    /// Adjust brightness (`-1.0..=1.0`).
    #[arg(long, allow_hyphen_values = true)]
    brightness: Option<f32>,
    /// Adjust contrast (`-1.0..=1.0`).
    #[arg(long, allow_hyphen_values = true)]
    contrast: Option<f32>,
    /// Adjust saturation (`-1.0..=1.0`).
    #[arg(long, allow_hyphen_values = true)]
    saturation: Option<f32>,
    /// Rotate hue in degrees (`-180..=180`).
    #[arg(long, allow_hyphen_values = true)]
    hue: Option<f32>,
    /// Apply box blur radius (`0..=24` px).
    #[arg(long)]
    blur: Option<f32>,
    /// Apply duotone gradient in `shadow:highlight` form (e.g. `#1e1b4b:#38bdf8`).
    #[arg(long)]
    duotone: Option<String>,
    /// Frame to aspect ratio `W:H` (e.g. `16:9`, `1:1`, `9:16`).
    #[arg(long)]
    aspect: Option<String>,
    /// Output width in pixels for `--aspect` (default `1200`).
    #[arg(long, default_value_t = 1200)]
    aspect_width: u32,
    /// Framing mode for `--aspect`: `crop`, `blur-fill`, or `solid-fill`.
    #[arg(long, default_value = "blur-fill")]
    aspect_mode: String,
    /// Stamp a crisp text label or watermark onto the output (supports `{width}x{height}`).
    #[arg(long)]
    stamp: Option<String>,
    /// Optimize 3D mesh target ratio (`0.05..=1.0`).
    #[arg(long)]
    decimate: Option<f32>,
    /// Cap embedded 3D texture max dimension in pixels.
    #[arg(long)]
    max_tex: Option<u32>,
    /// Target maximum output file size in KB (auto-optimizes quality/scale).
    #[arg(long)]
    max_kb: Option<u32>,
    /// Apply a built-in filmic LUT (`kodak-2383`, `fuji-velvia`, `bleach-bypass`, `warm-film`) or `.cube` file path.
    #[arg(long)]
    lut: Option<String>,
    /// LUT blend intensity (`0.0..=1.0`, default `0.85`).
    #[arg(long, default_value_t = 0.85)]
    lut_intensity: f32,
    /// Strip animation clips (GLB/glTF) or freeze Lottie to frame 0.
    #[arg(long)]
    strip_animations: bool,
    /// Strip editor metadata, comments, and glTF extras.
    #[arg(long)]
    strip_metadata: bool,
    /// Uniform 3D scale multiplier (GLB/glTF).
    #[arg(long)]
    scale_3d: Option<f32>,
    /// Center 3D mesh at origin (combine with `--ground-y` or `--normalize-3d`).
    #[arg(long)]
    center_3d: bool,
    /// Ground 3D mesh bottom at `y = 0` when centering.
    #[arg(long)]
    ground_y: bool,
    /// Normalize 3D mesh bounding extent to `1.0` when centering.
    #[arg(long)]
    normalize_3d: bool,
    /// Fit and center artwork onto a fixed `WxH` canvas (e.g. `1024x1024`).
    #[arg(long)]
    pad: Option<String>,
    /// Safe margin in pixels for `--pad`.
    #[arg(long, default_value_t = 0)]
    pad_margin: u32,
    /// Optional background fill color for `--pad` (e.g. `#ffffff`).
    #[arg(long)]
    pad_bg: Option<String>,
    /// Optimize output (strip comments, round Lottie floats, compact output).
    #[arg(long)]
    optimize: bool,
    /// Video transcode preset (`web-1080p`, `web-720p`, `social-vertical`, `x-twitter`, `discord-8mb`, `apple-hevc`, `prores-422`, `archive-av1`, `remux-fast`, `gif-hq`, `thumbnail-sheet`).
    #[arg(long)]
    video_preset: Option<String>,
    /// Video codec (`auto`, `h264`, `h265`, `av1`, `vp9`, `prores`, `mjpeg`, `copy`).
    #[arg(long)]
    video_codec: Option<String>,
    /// Video CRF quality (`0..=51`, lower = higher quality).
    #[arg(long)]
    crf: Option<u8>,
    /// Target video bitrate in kbps.
    #[arg(long)]
    bitrate: Option<u32>,
    /// Disable GPU/Media Engine hardware encoding (use CPU software encoders).
    #[arg(long)]
    no_hw_accel: bool,
    /// Video trim start timestamp in seconds.
    #[arg(long)]
    trim_start: Option<f64>,
    /// Video trim end timestamp in seconds.
    #[arg(long)]
    trim_end: Option<f64>,
    /// Video trim duration in seconds.
    #[arg(long)]
    trim_duration: Option<f64>,
    /// Target video frame rate (fps).
    #[arg(long)]
    fps: Option<f32>,
    /// Video playback speed multiplier (e.g. `2.0` timelapse, `0.5` slow-mo).
    #[arg(long)]
    speed: Option<f32>,
    /// Strip audio tracks from video.
    #[arg(long)]
    mute: bool,
    /// Relocate MP4/MOV `moov` atom before `mdat` for instant web streaming.
    #[arg(long)]
    faststart: bool,
    /// Deinterlace broadcast video (`bwdif`).
    #[arg(long)]
    deinterlace: bool,
    /// Auto-detect and crop black letterbox/pillarbox bars.
    #[arg(long)]
    autocrop: bool,
    /// Extract a single video frame at the given timestamp in seconds.
    #[arg(long)]
    extract_frame: Option<f64>,
    /// Render a `COLSxROWS` video storyboard contact sheet (e.g. `4x3`).
    #[arg(long)]
    contact_sheet: Option<String>,
    /// Burn subtitles (SRT/VTT/ASS file path or inline text) onto video frames.
    #[arg(long)]
    burn_subtitles: Option<String>,
    /// Shift subtitle timestamps by signed milliseconds (e.g. `1500` or `-500`).
    #[arg(long, allow_hyphen_values = true)]
    sub_shift: Option<i64>,
    /// Scale subtitle speed factor (e.g. `1.0427` for 23.976->25fps sync).
    #[arg(long)]
    sub_speed: Option<f32>,
    /// Clean subtitles (strip SDH brackets, inline tags, and repair overlapping cues).
    #[arg(long)]
    sub_clean: bool,
    /// Wrap subtitle lines to broadcast width (e.g. `42` chars).
    #[arg(long)]
    sub_wrap: Option<usize>,
    /// Subtitle font family for styled exports (ASS/VTT/TTML).
    #[arg(long)]
    sub_font: Option<String>,
    /// Subtitle font size in px/pt.
    #[arg(long)]
    sub_size: Option<u32>,
    /// Subtitle primary hex color (e.g. `#ffffff`).
    #[arg(long)]
    sub_color: Option<String>,
    /// JPEG/WebP/Video quality (1..=100).
    #[arg(long)]
    quality: Option<u8>,
}

#[expect(
    clippy::too_many_lines,
    reason = "top-level CLI subcommand dispatch matches all clap variants"
)]
fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Inspect { input, json } => cmd_inspect(&input, json),
        Command::Convert(args) => cmd_convert(*args),
        Command::Run {
            recipe,
            input,
            output,
            dry_run,
            allow_exec,
            vars,
            jobs,
            skip_existing,
            atomic,
            timeout,
            video_threads,
            json,
        } => cmd_run(
            &recipe,
            &input,
            &output,
            dry_run,
            ProcessOptions {
                allow_exec,
                max_jobs: jobs,
                skip_existing,
                atomic_write: atomic,
                timeout_secs: timeout,
                video_threads,
            },
            &vars,
            json,
        ),
        Command::Check {
            input,
            max_bytes,
            max_width,
            max_height,
            forbid_hidden_layers,
            forbid_animations,
            max_triangles,
            max_pages,
            forbid_author_metadata,
            max_rows,
            forbid_pii,
            forbid_missing_translations,
            forbid_placeholder_mismatches,
            forbid_secrets,
            max_vertices,
            forbid_invalid_coords,
            max_coord_decimals,
            min_bio_quality,
            max_ambiguous_pct,
            forbid_water_hetatm,
            max_cad_entities,
            max_cad_width_mm,
            min_cad_feature_mm,
            forbid_web_pii,
            forbid_web_tracking,
            forbid_web_auth_fail,
            max_web_p95_ms,
            forbid_log_pii,
            max_log_errors,
            max_log_p95_ms,
            forbid_private_keys,
            forbid_expired_certs,
            forbid_weak_alg,
            forbid_copyleft,
            require_valid_chain,
            forbid_insecure_ports,
            forbid_net_ips,
            forbid_unpinned_images,
            forbid_devops_secrets,
            require_hardened_devops,
            forbid_cyclic_devops_deps,
            forbid_fin_pii,
            require_balanced_ledger,
            forbid_fin_duplicates,
            forbid_fin_invalid_ids,
            forbid_acad_invalid_ids,
            forbid_acad_drafts,
            forbid_acad_missing_doi,
            forbid_acad_broken_citations,
            forbid_ml_pii,
            forbid_ml_nan,
            forbid_ml_pickle,
            max_ml_vram_mb,
            forbid_hipaa_phi,
            forbid_med_abnormal,
            forbid_dicom_private_tags,
            forbid_game_hidden_layers,
            forbid_game_missing_refs,
            max_game_frames,
            forbid_telem_errors,
            forbid_telem_gps_pii,
            forbid_robot_invalid_joints,
            fix,
            json,
        } => cmd_check(
            &input,
            &AssetPolicy {
                max_bytes,
                max_width,
                max_height,
                forbid_hidden_layers,
                forbid_animations,
                max_triangles,
                max_pages,
                forbid_author_metadata,
                max_rows,
                forbid_pii,
                forbid_missing_translations,
                forbid_placeholder_mismatches,
                forbid_secrets,
                max_vertices,
                forbid_invalid_coords,
                max_coord_decimals,
                min_bio_quality,
                max_ambiguous_pct,
                forbid_water_hetatm,
                max_cad_entities,
                max_cad_width_mm,
                min_cad_feature_mm,
                max_music_polyphony: None,
                max_music_notes: None,
                forbid_unsafe_archive_paths: false,
                forbid_archive_junk: false,
                max_archive_entries: None,
                forbid_archive_executables: false,
                max_archive_expansion_ratio: None,
                forbid_web_pii,
                forbid_web_tracking,
                max_web_items: None,
                forbid_web_auth_fail,
                max_web_p95_ms,
                forbid_log_pii,
                max_log_errors,
                max_log_p95_ms,
                max_log_entries: None,
                forbid_private_keys,
                forbid_expired_certs,
                forbid_weak_alg,
                forbid_copyleft,
                require_valid_chain,
                forbid_insecure_ports,
                forbid_net_ips,
                max_net_records: None,
                forbid_unpinned_images,
                forbid_devops_secrets,
                require_hardened_devops,
                forbid_cyclic_devops_deps,
                forbid_fin_pii,
                require_balanced_ledger,
                forbid_fin_duplicates,
                forbid_fin_invalid_ids,
                forbid_acad_invalid_ids,
                forbid_acad_drafts,
                forbid_acad_missing_doi,
                forbid_acad_broken_citations,
                forbid_ml_pii,
                forbid_ml_nan,
                forbid_ml_pickle,
                max_ml_vram_mb,
                forbid_hipaa_phi,
                forbid_med_abnormal,
                forbid_dicom_private_tags,
                forbid_game_hidden_layers,
                forbid_game_missing_refs,
                max_game_frames,
                forbid_telem_errors,
                forbid_telem_gps_pii,
                forbid_robot_invalid_joints,
            },
            fix,
            json,
        ),
        Command::Watch {
            recipe,
            input,
            output,
        } => cmd_watch(&recipe, &input, &output),
        Command::WatchAll { config } => cmd_watch_all(&config),
        Command::Init { path } => cmd_init(&path),
        Command::Mcp => mcp::run_stdio(),
        Command::Doctor { json } => video::run_doctor(json),
        Command::Serve {
            host,
            port,
            workers,
            output_dir,
            api_key,
        } => serve::run_serve(&host, port, workers, output_dir, api_key),
        Command::Diff {
            before,
            after,
            heatmap,
            threshold,
            json,
        } => cmd_diff(&before, &after, heatmap.as_deref(), threshold, json),
        Command::Atlas {
            inputs,
            output,
            manifest,
            padding,
            max_width,
        } => {
            let m = pack_atlas(&inputs, &output, manifest.as_deref(), padding, max_width)?;
            println!(
                "Export² atlas: {} sprites -> {} ({}x{})",
                m.sprites.len(),
                output.display(),
                m.width,
                m.height
            );
            Ok(())
        }
        Command::ContactSheet {
            inputs,
            output,
            columns,
            cell_size,
            gap,
            background,
        } => {
            let bg = background.parse::<Rgba>().context("parsing --background")?;
            let (w, h) = contact_sheet(&inputs, &output, columns, cell_size, gap, bg)?;
            println!(
                "Export² contact-sheet: {} assets -> {} ({w}x{h})",
                inputs.len(),
                output.display()
            );
            Ok(())
        }
        Command::Gif {
            inputs,
            output,
            fps,
        } => {
            let count = assemble_gif(&inputs, &output, fps)?;
            println!(
                "Export² gif: {count} frames @ {fps} fps -> {}",
                output.display()
            );
            Ok(())
        }
        Command::Video(args) => video::run_video(&args),
        Command::VideoConcat {
            inputs,
            output,
            transition,
            duration,
        } => video::run_video_concat(&inputs, &output, transition.as_deref(), duration),
        Command::VideoDiff {
            reference,
            distorted,
            json,
        } => video::run_video_diff(&reference, &distorted, json),
        Command::Make {
            prompt,
            output,
            json,
        } => {
            let compiled = compile_natural_language_recipe(&prompt);
            if let Some(out_path) = output {
                fs::write(&out_path, &compiled.yaml)
                    .with_context(|| format!("writing {}", out_path.display()))?;
                println!("Wrote {} ({})", out_path.display(), compiled.summary);
            } else if json {
                println!("{}", serde_json::to_string_pretty(&compiled)?);
            } else {
                println!("# {}", compiled.summary);
                print!("{}", compiled.yaml);
            }
            Ok(())
        }
        Command::Bundle { inputs, output } => {
            let mut entries = Vec::with_capacity(inputs.len());
            for path in &inputs {
                let bytes =
                    fs::read(path).with_context(|| format!("reading {}", path.display()))?;
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("asset.bin")
                    .to_string();
                let fmt = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("bin")
                    .to_ascii_lowercase();
                entries.push(BundleEntry {
                    path: name,
                    input_bytes: bytes.len(),
                    bytes,
                    format: fmt,
                });
            }
            let (zip_bytes, receipt) = create_zip_bundle(&entries);
            if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(parent)?;
            }
            fs::write(&output, &zip_bytes)
                .with_context(|| format!("writing {}", output.display()))?;
            println!(
                "Export² bundle: {} files -> {} ({} bytes, receipt sha256 included)",
                receipt.file_count,
                output.display(),
                zip_bytes.len()
            );
            Ok(())
        }
        Command::CiInit { root, pre_commit } => {
            let created = scaffold::write_ci_scaffold(&root, pre_commit)?;
            for p in created {
                println!("Created {}", p.display());
            }
            Ok(())
        }
        Command::Completions { shell } => {
            let script = scaffold::completion_script(&shell)?;
            print!("{script}");
            Ok(())
        }
        Command::QuickAction {
            recipe,
            name,
            output_dir,
        } => {
            let bundle = scaffold::write_macos_quick_action(&recipe, &name, &output_dir)?;
            println!("Created macOS Quick Action: {}", bundle.display());
            Ok(())
        }
        Command::Explode { input, output } => {
            let bytes = fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
            let exploded = explode_bytes(&bytes, Some(&input))?;
            if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(parent)?;
            }
            fs::write(&output, &exploded.zip_bytes)
                .with_context(|| format!("writing {}", output.display()))?;
            println!(
                "Export² explode ({}): {} files -> {} ({} bytes)",
                exploded.source_format,
                exploded.receipt.file_count,
                output.display(),
                exploded.zip_bytes.len()
            );
            Ok(())
        }
        Command::Macos { action } => cmd_macos(action),
        Command::Photo(args) => cmd_photo(*args),
        Command::Doc(args) => cmd_doc(*args),
        Command::DocMerge { inputs, output } => cmd_doc_merge(&inputs, &output),
        Command::Data(args) => cmd_data(*args),
        Command::DataMerge { inputs, output } => cmd_data_merge(&inputs, &output),
        Command::Loc(args) => cmd_loc(*args),
        Command::LocMerge {
            inputs,
            output,
            format,
        } => cmd_loc_merge(&inputs, &output, format),
        Command::Geo(args) => cmd_geo(*args),
        Command::GeoMerge {
            inputs,
            output,
            format,
        } => cmd_geo_merge(&inputs, &output, format),
        Command::Bio(args) => cmd_bio(&args),
        Command::BioMerge {
            inputs,
            output,
            format,
        } => cmd_bio_merge(&inputs, &output, format),
        Command::Cad(args) => cmd_cad(&args),
        Command::CadMerge {
            inputs,
            output,
            format,
        } => cmd_cad_merge(&inputs, &output, format),
        Command::Music(args) => cmd_music(&args),
        Command::MusicMerge {
            inputs,
            output,
            format,
        } => cmd_music_merge(&inputs, &output, format),
        Command::Archive(args) => cmd_archive(&args),
        Command::ArchiveMerge {
            inputs,
            output,
            format,
        } => cmd_archive_merge(&inputs, &output, format),
        Command::Web(args) => cmd_web(&args),
        Command::WebMerge {
            inputs,
            output,
            format,
        } => cmd_web_merge(&inputs, &output, format),
        Command::Log(args) => cmd_log(&args),
        Command::LogMerge {
            inputs,
            output,
            format,
        } => cmd_log_merge(&inputs, &output, format),
        Command::Sec(args) => cmd_sec(&args),
        Command::SecMerge {
            inputs,
            output,
            format,
        } => cmd_sec_merge(&inputs, &output, format),
        Command::Net(args) => cmd_net(&args),
        Command::NetMerge {
            inputs,
            output,
            format,
        } => cmd_net_merge(&inputs, &output, format),
        Command::Devops(args) => cmd_devops(&args),
        Command::DevopsMerge {
            inputs,
            output,
            format,
        } => cmd_devops_merge(&inputs, &output, format),
        Command::Fin(args) => cmd_fin(&args),
        Command::FinMerge {
            inputs,
            output,
            format,
        } => cmd_fin_merge(&inputs, &output, format),
        Command::Acad(args) => cmd_acad(&args),
        Command::AcadMerge {
            inputs,
            output,
            format,
        } => cmd_acad_merge(&inputs, &output, format),
        Command::Ml(args) => cmd_ml(&args),
        Command::MlMerge {
            inputs,
            output,
            format,
        } => cmd_ml_merge(&inputs, &output, format),
        Command::Med(args) => cmd_med(&args),
        Command::MedMerge {
            inputs,
            output,
            format,
        } => cmd_med_merge(&inputs, &output, format),
        Command::Game(args) => cmd_game(&args),
        Command::GameMerge {
            inputs,
            output,
            format,
        } => cmd_game_merge(&inputs, &output, format),
        Command::Telemetry(args) => cmd_telemetry(&args),
        Command::TelemetryMerge {
            inputs,
            output,
            format,
        } => cmd_telemetry_merge(&inputs, &output, format),
    }
}

fn cmd_doc(args: DocArgs) -> Result<()> {
    let mut ops = Vec::new();
    if let Some(spec) = &args.pages {
        let trimmed = spec.trim();
        let (start, end) = if let Some((a, b)) = trimmed.split_once('-') {
            let s = a
                .trim()
                .parse::<usize>()
                .with_context(|| format!("invalid page start in `{spec}`"))?;
            let e = if b.trim().is_empty() {
                None
            } else {
                Some(
                    b.trim()
                        .parse::<usize>()
                        .with_context(|| format!("invalid page end in `{spec}`"))?,
                )
            };
            (s.max(1), e)
        } else {
            let s = trimmed
                .parse::<usize>()
                .with_context(|| format!("invalid page number `{spec}`"))?;
            (s.max(1), Some(s.max(1)))
        };
        ops.push(Operation::DocPageRange { start, end });
    }
    if let Some(text) = args.watermark {
        ops.push(Operation::DocWatermark {
            text,
            opacity: args.watermark_opacity,
            angle_deg: args.watermark_angle,
            color: None,
        });
    }
    if args.compress_images {
        ops.push(Operation::DocCompressImages {
            max_width: args.max_width,
            quality: args.quality.unwrap_or(78),
        });
    }
    if args.strip_metadata {
        ops.push(Operation::DocStripMetadata);
    }
    let target = args.format.or_else(|| {
        args.output
            .extension()
            .and_then(|e| e.to_str())
            .and_then(|e| e.parse::<Format>().ok())
    });
    let res = process_file(&args.input, &args.output, &ops, target, args.quality)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "document_after": res.after.document,
            }))?
        );
    } else {
        println!(
            "Export² doc: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_doc_merge(inputs: &[PathBuf], output: &Path) -> Result<()> {
    let mut buffers = Vec::with_capacity(inputs.len());
    for p in inputs {
        buffers.push(fs::read(p).with_context(|| format!("reading {}", p.display()))?);
    }
    let refs: Vec<(&[u8], Option<&Path>)> = buffers
        .iter()
        .zip(inputs.iter())
        .map(|(b, p)| (b.as_slice(), Some(p.as_path())))
        .collect();
    let merged = merge_documents_to_pdf(&refs)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &merged).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "Export² doc-merge: {} documents -> {} ({} bytes)",
        inputs.len(),
        output.display(),
        merged.len()
    );
    Ok(())
}

fn cmd_data_merge(inputs: &[PathBuf], output: &Path) -> Result<()> {
    let mut buffers = Vec::with_capacity(inputs.len());
    for p in inputs {
        buffers.push(fs::read(p).with_context(|| format!("reading {}", p.display()))?);
    }
    let refs: Vec<(&[u8], Option<&Path>)> = buffers
        .iter()
        .zip(inputs.iter())
        .map(|(b, p)| (b.as_slice(), Some(p.as_path())))
        .collect();
    let merged = merge_data_to_xlsx(&refs)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &merged).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "Export² data-merge: {} datasets -> {} ({} bytes)",
        inputs.len(),
        output.display(),
        merged.len()
    );
    Ok(())
}

fn infer_loc_target_from_path(path: &Path) -> Option<Format> {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        let lower = name.to_ascii_lowercase();
        if lower == ".env" || lower.starts_with(".env.") {
            return Some(Format::Dotenv);
        }
        if lower == "strings.xml" || lower.ends_with(".android.xml") {
            return Some(Format::AndroidXml);
        }
    }
    path.extension()
        .and_then(|e| e.to_str())
        .and_then(|e| {
            if e.eq_ignore_ascii_case("json") {
                Some(Format::JsonData)
            } else if e.eq_ignore_ascii_case("xml") {
                Some(Format::AndroidXml)
            } else {
                e.parse::<Format>().ok()
            }
        })
}

fn cmd_loc_merge(inputs: &[PathBuf], output: &Path, explicit_format: Option<Format>) -> Result<()> {
    let mut buffers = Vec::with_capacity(inputs.len());
    for p in inputs {
        let b = fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        buffers.push(b);
    }
    let refs: Vec<(&[u8], Option<&Path>)> = buffers
        .iter()
        .zip(inputs.iter())
        .map(|(b, p)| (b.as_slice(), Some(p.as_path())))
        .collect();
    let target = explicit_format
        .or_else(|| infer_loc_target_from_path(output))
        .unwrap_or(Format::Xcstrings);
    let merged = merge_localizations(&refs, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &merged).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "Export² loc-merge: {} files -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_geo_merge(inputs: &[PathBuf], output: &Path, explicit_format: Option<Format>) -> Result<()> {
    let mut buffers = Vec::with_capacity(inputs.len());
    for p in inputs {
        let b = fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        buffers.push(b);
    }
    let refs: Vec<(&[u8], Option<&Path>)> = buffers
        .iter()
        .zip(inputs.iter())
        .map(|(b, p)| (b.as_slice(), Some(p.as_path())))
        .collect();
    let target = explicit_format
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Geojson);
    let merged = merge_geo(&refs, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &merged).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "Export² geo-merge: {} layers -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_geo(args: GeoArgs) -> Result<()> {
    let mut ops = Vec::new();
    if args.rewind {
        ops.push(Operation::GeoRewind);
    }
    if let Some(tol) = args.simplify_m {
        ops.push(Operation::GeoSimplify { tolerance_m: tol });
    }
    if let Some(decimals) = args.decimals {
        ops.push(Operation::GeoRoundPrecision { decimals });
    }
    if let Some(bbox_str) = &args.clip_bbox {
        let nums: Vec<f64> = bbox_str
            .split(',')
            .filter_map(|s| s.trim().parse::<f64>().ok())
            .collect();
        if nums.len() != 4 {
            bail!("--clip-bbox expects 4 comma-separated floats: min_lon,min_lat,max_lon,max_lat");
        }
        ops.push(Operation::GeoClipBbox {
            min_lon: nums[0],
            min_lat: nums[1],
            max_lon: nums[2],
            max_lat: nums[3],
        });
    }
    if args.geometry_type.is_some()
        || args.property_key.is_some()
        || args.property_value.is_some()
    {
        ops.push(Operation::GeoFilter {
            geometry_type: args.geometry_type,
            property_key: args.property_key,
            property_value: args.property_value,
        });
    }
    if let Some(keep_raw) = &args.keep_properties {
        let keys: Vec<String> = keep_raw
            .split(',')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        ops.push(Operation::GeoStripProperties {
            keep_keys: (!keys.is_empty()).then_some(keys),
        });
    }
    if args.strip_metadata {
        ops.push(Operation::StripMetadata);
    }
    let target = args.format.or_else(|| {
        args.output
            .extension()
            .and_then(|e| e.to_str())
            .and_then(|e| e.parse::<Format>().ok())
    });
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "geo_after": res.after.geo,
            }))?
        );
    } else {
        println!(
            "Export² geo: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_bio_merge(inputs: &[PathBuf], output: &Path, explicit_format: Option<Format>) -> Result<()> {
    let mut buffers = Vec::with_capacity(inputs.len());
    for p in inputs {
        let b = fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        buffers.push(b);
    }
    let refs: Vec<(&[u8], Option<&Path>)> = buffers
        .iter()
        .zip(inputs.iter())
        .map(|(b, p)| (b.as_slice(), Some(p.as_path())))
        .collect();
    let target = explicit_format
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Fasta);
    let merged = merge_bio(&refs, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &merged).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "Export² bio-merge: {} files -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_cad_merge(inputs: &[PathBuf], output: &Path, explicit_format: Option<Format>) -> Result<()> {
    let mut named = Vec::with_capacity(inputs.len());
    for p in inputs {
        let bytes = fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("layer.dxf")
            .to_owned();
        named.push((name, bytes));
    }
    let target = explicit_format
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Dxf);
    let merged = merge_cad(&named, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &merged).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "Export² cad-merge: {} files -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_cad(args: &CadArgs) -> Result<()> {
    let mut ops = Vec::new();
    if let Some(factor) = args.scale {
        ops.push(Operation::CadScale { factor });
    }
    if let Some(margin_mm) = args.normalize_origin {
        ops.push(Operation::CadNormalizeOrigin { margin_mm });
    }
    if let Some(pattern) = &args.filter_layer {
        ops.push(Operation::CadFilterLayer {
            pattern: pattern.clone(),
            keep: true,
        });
    }
    if let Some(pattern) = &args.strip_layer {
        ops.push(Operation::CadFilterLayer {
            pattern: pattern.clone(),
            keep: false,
        });
    }
    if let Some(layer_name) = &args.flatten_layers {
        ops.push(Operation::CadFlattenLayers {
            layer_name: layer_name.clone(),
        });
    }
    if args.optimize_toolpath {
        ops.push(Operation::CadOptimizeToolpath);
    }
    if let Some(tolerance_mm) = args.simplify_mm {
        ops.push(Operation::CadSimplify { tolerance_mm });
    }
    if let Some(distance_mm) = args.offset_mm {
        ops.push(Operation::CadOffset { distance_mm });
    }
    if let Some(spec) = &args.panelize {
        let lower = spec.to_ascii_lowercase();
        let Some((c_str, r_str)) = lower.split_once('x') else {
            bail!("--panelize expects COLSxROWS (e.g. 2x2 or 3x2)");
        };
        let cols: usize = c_str.trim().parse().context("invalid panel columns")?;
        let rows: usize = r_str.trim().parse().context("invalid panel rows")?;
        ops.push(Operation::CadPanelize {
            cols,
            rows,
            spacing_mm: args.panel_spacing_mm,
        });
    }
    if let Some(depth_mm) = args.extrude_mm {
        ops.push(Operation::CadExtrude { depth_mm });
    }
    if let Some(axis) = &args.mirror {
        ops.push(Operation::CadMirror { axis: axis.clone() });
    }
    if let Some(angle_deg) = args.rotate {
        ops.push(Operation::CadRotate { angle_deg });
    }
    let target = args.format.or_else(|| {
        args.output
            .extension()
            .and_then(|e| e.to_str())
            .and_then(|e| e.parse::<Format>().ok())
    });
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "cad_after": res.after.cad,
            }))?
        );
    } else {
        println!(
            "Export² cad: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn infer_format_from_output_path(output: &Path) -> Option<Format> {
    if let Some(fname) = output.file_name().and_then(|n| n.to_str()) {
        let lower = fname.to_ascii_lowercase();
        if lower.ends_with(".tar.gz")
            || Path::new(&lower)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("tgz"))
        {
            return Some(Format::TarGz);
        }
    }
    output
        .extension()
        .and_then(|e| e.to_str())
        .and_then(|e| e.parse::<Format>().ok())
}

fn cmd_archive_merge(
    inputs: &[PathBuf],
    output: &Path,
    explicit_format: Option<Format>,
) -> Result<()> {
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in inputs {
        let bytes = fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("archive.zip")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let target = explicit_format
        .or_else(|| infer_format_from_output_path(output))
        .unwrap_or(Format::Zip);
    let merged = merge_archives(&slices, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &merged).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "Export² archive-merge: {} archives -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_archive(args: &ArchiveArgs) -> Result<()> {
    let mut ops = Vec::new();
    if !args.include.is_empty() || !args.exclude.is_empty() || args.strip_junk {
        ops.push(Operation::ArchiveFilter {
            include: args.include.clone(),
            exclude: args.exclude.clone(),
            strip_junk: args.strip_junk,
        });
    }
    if args.strip_prefix.is_some() || args.strip_components.is_some() {
        ops.push(Operation::ArchiveStripPrefix {
            prefix: args.strip_prefix.clone(),
            levels: args.strip_components.unwrap_or(1),
        });
    }
    if let Some(prefix) = &args.add_prefix {
        ops.push(Operation::ArchiveAddPrefix {
            prefix: prefix.clone(),
        });
    }
    if args.dedupe || args.dedupe_content {
        ops.push(Operation::ArchiveDedupe {
            by_content: args.dedupe_content,
        });
    }
    if args.normalize {
        ops.push(Operation::ArchiveNormalize {
            sort_entries: true,
            zero_timestamps: true,
            sanitize_paths: true,
        });
    }
    if args.flatten || args.flatten_sep.is_some() {
        ops.push(Operation::ArchiveFlatten {
            separator: args.flatten_sep.clone(),
        });
    }
    if args.manifest {
        ops.push(Operation::ArchiveManifest {
            include_sha256: true,
        });
    }
    if let Some(spec) = &args.rename {
        let (from, to) = spec
            .split_once(':')
            .ok_or_else(|| anyhow!("--rename expects FROM:TO format, got `{spec}`"))?;
        ops.push(Operation::ArchiveRename {
            from: from.to_owned(),
            to: to.to_owned(),
        });
    }
    if let Some(mode_str) = &args.chmod {
        let trimmed = mode_str.trim().trim_start_matches("0o").trim_start_matches("0O");
        let mode = u32::from_str_radix(trimmed, 8)
            .with_context(|| format!("invalid octal mode `{mode_str}` for --chmod"))?;
        ops.push(Operation::ArchiveChmod {
            pattern: args.chmod_pattern.clone(),
            mode,
        });
    }
    if let Some(level) = args.level {
        ops.push(Operation::ArchiveRecompress { level });
    }
    let target = args
        .format
        .or_else(|| infer_format_from_output_path(&args.output));
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "archive_after": res.after.archive,
            }))?
        );
    } else {
        println!(
            "Export² archive: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_web_merge(
    inputs: &[PathBuf],
    output: &Path,
    explicit_format: Option<Format>,
) -> Result<()> {
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in inputs {
        let bytes = fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("feed.rss")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let target = explicit_format
        .or_else(|| infer_format_from_output_path(output))
        .unwrap_or(Format::Mbox);
    let merged = merge_web(&slices, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &merged).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "Export² web-merge: {} inputs -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_web(args: &WebArgs) -> Result<()> {
    let mut ops = Vec::new();
    if args.redact_pii {
        ops.push(Operation::WebRedactPii {
            redact_emails: true,
            redact_tokens: true,
            redact_ips: true,
        });
    }
    if !args.strip_header.is_empty() || args.strip_tracking {
        ops.push(Operation::WebStripHeaders {
            headers: args.strip_header.clone(),
            strip_tracking: args.strip_tracking,
        });
    }
    if args.strip_attachments || !args.keep_mime.is_empty() {
        ops.push(Operation::WebStripAttachments {
            keep_mime: args.keep_mime.clone(),
        });
    }
    if args.query.is_some()
        || args.sender_or_domain.is_some()
        || args.min_status.is_some()
        || args.max_status.is_some()
    {
        ops.push(Operation::WebFilter {
            query: args.query.clone(),
            sender_or_domain: args.sender_or_domain.clone(),
            min_status: args.min_status,
            max_status: args.max_status,
        });
    }
    if args.dedupe {
        ops.push(Operation::WebDedupe { by_url_or_id: true });
    }
    if let Some(by) = &args.sort {
        ops.push(Operation::WebSort {
            by: by.clone(),
            descending: args.desc,
        });
    }
    if args.strip_html {
        ops.push(Operation::WebStripHtml);
    }
    if let Some(limit) = args.limit {
        ops.push(Operation::WebLimit { limit });
    }
    if args.canonicalize_urls || args.strip_fragments || args.force_https {
        ops.push(Operation::WebCanonicalizeUrls {
            strip_fragments: args.strip_fragments,
            force_https: args.force_https,
        });
    }
    if args.extract_links {
        ops.push(Operation::WebExtractLinks {
            unique_only: !args.keep_duplicate_links,
        });
    }
    let target = args
        .format
        .or_else(|| infer_format_from_output_path(&args.output));
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "web_after": res.after.web,
            }))?
        );
    } else {
        println!(
            "Export² web: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_log_merge(
    inputs: &[PathBuf],
    output: &Path,
    explicit_format: Option<Format>,
) -> Result<()> {
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in inputs {
        let bytes = fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("app.logfmt")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let target = explicit_format
        .or_else(|| infer_format_from_output_path(output))
        .unwrap_or(Format::Logfmt);
    let merged = merge_logs(&slices, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &merged).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "Export² log-merge: {} inputs -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

#[expect(clippy::too_many_lines, reason = "maps all 11 CLI log/telemetry operation flags onto export2-core")]
fn cmd_log(args: &LogArgs) -> Result<()> {
    let mut ops = Vec::new();
    if args.min_severity.is_some()
        || args.service.is_some()
        || args.query.is_some()
        || args.min_status.is_some()
        || args.max_status.is_some()
    {
        ops.push(Operation::LogFilter {
            min_severity: args.min_severity.clone(),
            service: args.service.clone(),
            query: args.query.clone(),
            min_status: args.min_status,
            max_status: args.max_status,
        });
    }
    if args.redact_pii {
        ops.push(Operation::LogRedactPii {
            redact_emails: true,
            redact_tokens: true,
            redact_ips: true,
        });
    }
    if args.dedupe {
        ops.push(Operation::LogDedupe);
    }
    if let Some(by) = &args.sort {
        ops.push(Operation::LogSort {
            by: by.clone(),
            descending: args.desc,
        });
    }
    if let Some(offset_ms) = args.time_shift_ms {
        ops.push(Operation::LogTimeShift { offset_ms });
    }
    if args.extract_fields || !args.keep_field.is_empty() {
        ops.push(Operation::LogExtractFields {
            keep_fields: args.keep_field.clone(),
        });
    }
    if let Some(every_n) = args.sample {
        ops.push(Operation::LogSample {
            every_n,
            keep_errors: !args.drop_errors_on_sample,
        });
    }
    if let Some(limit) = args.limit {
        ops.push(Operation::LogLimit { limit });
    }
    if let Some(bits) = args.anonymize_ip {
        ops.push(Operation::LogAnonymizeIp {
            ipv4_prefix_bits: bits,
        });
    }
    if let Some(tid) = &args.correlate_trace {
        let trimmed = tid.trim();
        ops.push(Operation::LogCorrelateTrace {
            trace_id: if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("all") {
                None
            } else {
                Some(trimmed.to_owned())
            },
        });
    }
    if let Some(min_count) = args.cluster_patterns {
        ops.push(Operation::LogClusterPatterns {
            min_count: min_count.max(1),
        });
    }
    let target = args
        .format
        .or_else(|| infer_format_from_output_path(&args.output));
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "log_after": res.after.log,
            }))?
        );
    } else {
        println!(
            "Export² log: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_sec_merge(
    inputs: &[PathBuf],
    output: &Path,
    explicit_format: Option<Format>,
) -> Result<()> {
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in inputs {
        let bytes = fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("bundle.pem")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let target = explicit_format
        .or_else(|| infer_format_from_output_path(output))
        .unwrap_or(Format::Pem);
    let merged = merge_security(&slices, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &merged).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "Export² sec-merge: {} files -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_sec(args: &SecArgs) -> Result<()> {
    let mut ops = Vec::new();
    if args.strip_private_keys {
        ops.push(Operation::SecStripPrivateKeys);
    }
    if args.filter_expired {
        ops.push(Operation::SecFilterExpired {
            now_epoch_secs: None,
        });
    }
    if args.redact_claims {
        ops.push(Operation::SecRedactClaims);
    }
    if args.dedupe {
        ops.push(Operation::SecDedupe);
    }
    if let Some(by) = &args.sort {
        ops.push(Operation::SecSort {
            by: by.clone(),
            descending: args.desc,
        });
    }
    if args.normalize {
        ops.push(Operation::SecNormalize);
    }
    if args.order_chain {
        ops.push(Operation::SecOrderChain);
    }
    if args.allow_license.is_some() || args.deny_license.is_some() {
        let parse_csv = |opt: &Option<String>| -> Vec<String> {
            opt.as_deref()
                .map(|s| {
                    s.split(',')
                        .map(|t| t.trim().to_owned())
                        .filter(|t| !t.is_empty())
                        .collect()
                })
                .unwrap_or_default()
        };
        ops.push(Operation::SecFilterLicense {
            allow: parse_csv(&args.allow_license),
            deny: parse_csv(&args.deny_license),
        });
    }
    let target = args
        .format
        .or_else(|| infer_format_from_output_path(&args.output));
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "security_after": res.after.security,
            }))?
        );
    } else {
        println!(
            "Export² sec: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_net_merge(
    inputs: &[PathBuf],
    output: &Path,
    explicit_format: Option<Format>,
) -> Result<()> {
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in inputs {
        let bytes = fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("capture.pcap")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let target = explicit_format
        .or_else(|| infer_format_from_output_path(output))
        .unwrap_or(Format::Pcap);
    let merged = merge_network(&slices, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &merged).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "Export² net-merge: {} files -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_net(args: &NetArgs) -> Result<()> {
    let mut ops = Vec::new();
    if args.protocol.is_some()
        || args.port.is_some()
        || args.ip_or_host.is_some()
        || args.action.is_some()
    {
        ops.push(Operation::NetFilter {
            protocol: args.protocol.clone(),
            port: args.port,
            ip_or_host: args.ip_or_host.clone(),
            action: args.action.clone(),
        });
    }
    if let Some(bits) = args.anonymize_ip {
        ops.push(Operation::NetAnonymizeIp {
            ipv4_prefix_bits: bits,
        });
    }
    if args.dedupe {
        ops.push(Operation::NetDedupe);
    }
    if let Some(by) = &args.sort {
        ops.push(Operation::NetSort {
            by: by.clone(),
            descending: args.desc,
        });
    }
    if args.strip_payload {
        ops.push(Operation::NetStripPayload);
    }
    if let Some(limit) = args.limit {
        ops.push(Operation::NetLimit { limit });
    }
    if let Some(expr) = &args.bpf {
        ops.push(Operation::NetFilterBpf { expr: expr.clone() });
    }
    if args.extract_dns {
        ops.push(Operation::NetExtractDns);
    }
    let target = args
        .format
        .or_else(|| infer_format_from_output_path(&args.output));
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "network_after": res.after.network,
            }))?
        );
    } else {
        println!(
            "Export² net: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_devops_merge(
    inputs: &[PathBuf],
    output: &Path,
    explicit_format: Option<Format>,
) -> Result<()> {
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in inputs {
        let bytes = fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("manifest.k8s")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let target = explicit_format
        .or_else(|| infer_format_from_output_path(output))
        .unwrap_or(Format::K8s);
    let merged = merge_devops(&slices, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &merged).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "Export² devops-merge: {} files -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_devops(args: &DevopsArgs) -> Result<()> {
    let mut ops = Vec::new();
    if let Some(tag) = &args.pin_versions {
        ops.push(Operation::DevopsPinVersions {
            default_tag: tag.clone(),
        });
    }
    if args.redact_secrets {
        ops.push(Operation::DevopsRedactSecrets);
    }
    if args.harden {
        ops.push(Operation::DevopsHarden);
    }
    if args.kind.is_some() || args.query.is_some() {
        ops.push(Operation::DevopsFilter {
            kind: args.kind.clone(),
            query: args.query.clone(),
        });
    }
    if args.dedupe {
        ops.push(Operation::DevopsDedupe);
    }
    if let Some(by) = &args.sort {
        ops.push(Operation::DevopsSort {
            by: by.clone(),
            descending: args.desc,
        });
    }
    if args.extract_images {
        ops.push(Operation::DevopsExtractImages);
    }
    if args.validate_refs {
        ops.push(Operation::DevopsValidateRefs);
    }
    let target = args
        .format
        .or_else(|| infer_format_from_output_path(&args.output));
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "devops_after": res.after.devops,
            }))?
        );
    } else {
        println!(
            "Export² devops: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_fin_merge(
    inputs: &[PathBuf],
    output: &Path,
    explicit_format: Option<Format>,
) -> Result<()> {
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in inputs {
        let bytes = fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("statement.ofx")
            .to_owned();
        loaded.push((name, bytes));
    }
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let target = explicit_format
        .or_else(|| infer_format_from_output_path(output))
        .unwrap_or(Format::Ofx);
    let merged = merge_finance(&slices, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &merged).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "Export² fin-merge: {} files -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_fin(args: &FinArgs) -> Result<()> {
    let mut ops = Vec::new();
    if args.redact_pii {
        ops.push(Operation::FinRedactPii);
    }
    if args.reconcile {
        ops.push(Operation::FinReconcile);
    }
    if args.categorize {
        ops.push(Operation::FinCategorize);
    }
    if let Some(ccy) = &args.currency {
        ops.push(Operation::FinConvertCurrency {
            target_currency: ccy.clone(),
            rate: args.rate,
        });
    }
    if args.query.is_some()
        || args.min_amount.is_some()
        || args.max_amount.is_some()
        || args.direction.is_some()
    {
        ops.push(Operation::FinFilter {
            query: args.query.clone(),
            min_amount: args.min_amount,
            max_amount: args.max_amount,
            direction: args.direction.clone(),
        });
    }
    if args.dedupe {
        ops.push(Operation::FinDedupe);
    }
    if let Some(by) = &args.sort {
        ops.push(Operation::FinSort {
            by: by.clone(),
            descending: args.desc,
        });
    }
    if args.trial_balance {
        ops.push(Operation::FinTrialBalance);
    }
    if let Some(rate_pct) = args.split_tax {
        ops.push(Operation::FinSplitTax {
            rate_pct,
            tax_account: args.tax_account.clone(),
        });
    }
    let target = args
        .format
        .or_else(|| infer_format_from_output_path(&args.output));
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "finance_after": res.after.finance,
            }))?
        );
    } else {
        println!(
            "Export² fin: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_acad_merge(
    inputs: &[PathBuf],
    output: &Path,
    explicit_format: Option<Format>,
) -> Result<()> {
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in inputs {
        let bytes = std::fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("refs.bib")
            .to_owned();
        loaded.push((name, bytes));
    }
    let target = explicit_format
        .or_else(|| infer_format_from_output_path(output))
        .unwrap_or(Format::Bibtex);
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_academic(&slices, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(output, &merged)?;
    println!(
        "Export² acad-merge: {} input(s) -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_acad(args: &AcadArgs) -> Result<()> {
    let mut ops = Vec::new();
    if args.dedupe {
        ops.push(Operation::AcadDedupe);
    }
    if args.normalize {
        ops.push(Operation::AcadNormalize);
    }
    if args.strip_drafts {
        ops.push(Operation::AcadStripDrafts);
    }
    if args.min_year.is_some() || args.max_year.is_some() {
        ops.push(Operation::AcadFilterYear {
            min_year: args.min_year,
            max_year: args.max_year,
        });
    }
    if let Some(et) = &args.entry_type {
        ops.push(Operation::AcadFilterType {
            entry_type: et.clone(),
        });
    }
    if let Some(by) = &args.sort {
        ops.push(Operation::AcadSort {
            by: by.clone(),
            descending: args.desc,
        });
    }
    if args.redact_authors {
        ops.push(Operation::AcadRedactAuthors);
    }
    if args.compact_graph {
        ops.push(Operation::AcadCompactGraph);
    }
    if let Some(style) = &args.style {
        ops.push(Operation::AcadFormatStyle {
            style: style.clone(),
        });
    }
    if args.prune_broken_cites {
        ops.push(Operation::AcadPruneBrokenCites);
    }
    let target = args
        .format
        .or_else(|| infer_format_from_output_path(&args.output));
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "academic_after": res.after.academic,
            }))?
        );
    } else {
        println!(
            "Export² acad: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_ml_merge(
    inputs: &[PathBuf],
    output: &Path,
    explicit_format: Option<Format>,
) -> Result<()> {
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in inputs {
        let bytes = std::fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("dataset.chatjsonl")
            .to_owned();
        loaded.push((name, bytes));
    }
    let target = explicit_format
        .or_else(|| infer_format_from_output_path(output))
        .unwrap_or(Format::ChatJsonl);
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_ml(&slices, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(output, &merged)?;
    println!(
        "Export² ml-merge: {} input(s) -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_ml(args: &MlArgs) -> Result<()> {
    let mut ops = Vec::new();
    if args.redact_pii {
        ops.push(Operation::MlRedactPii);
    }
    if args.dedupe {
        ops.push(Operation::MlDedupe);
    }
    if let Some(schema) = &args.chat_schema {
        ops.push(Operation::MlConvertChatSchema {
            schema: schema.clone(),
        });
    }
    if args.role.is_some()
        || args.min_tokens.is_some()
        || args.max_tokens.is_some()
        || args.query.is_some()
    {
        ops.push(Operation::MlFilterExamples {
            role: args.role.clone(),
            min_tokens: args.min_tokens,
            max_tokens: args.max_tokens,
            query: args.query.clone(),
        });
    }
    if args.strip_metadata {
        ops.push(Operation::MlStripMetadata);
    }
    if let Some(kv) = &args.set_meta
        && let Some((k, v)) = kv.split_once('=')
    {
        ops.push(Operation::MlEditMetadata {
            key: k.trim().to_owned(),
            value: v.trim().to_owned(),
        });
    }
    if let Some(bits) = args.quantize_bits {
        ops.push(Operation::MlQuantizeEstimate { bits });
    }
    if let Some(by) = &args.sort {
        ops.push(Operation::MlSort {
            by: by.clone(),
            descending: args.desc,
        });
    }
    if args.sanitize_nan {
        ops.push(Operation::MlSanitizeNan);
    }
    if let Some(max_tokens) = args.truncate_tokens {
        ops.push(Operation::MlTruncateTokens { max_tokens });
    }
    let target = args
        .format
        .or_else(|| infer_format_from_output_path(&args.output));
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "ml_after": res.after.ml,
            }))?
        );
    } else {
        println!(
            "Export² ml: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_med_merge(
    inputs: &[PathBuf],
    output: &Path,
    explicit_format: Option<Format>,
) -> Result<()> {
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in inputs {
        let bytes = std::fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("record.fhir.json")
            .to_owned();
        loaded.push((name, bytes));
    }
    let target = explicit_format
        .or_else(|| infer_format_from_output_path(output))
        .unwrap_or(Format::FhirJson);
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_med(&slices, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(output, &merged)?;
    println!(
        "Export² med-merge: {} input(s) -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_med(args: &MedArgs) -> Result<()> {
    let mut ops = Vec::new();
    if args.deidentify_hipaa {
        ops.push(Operation::MedDeidentifyHipaa);
    }
    if args.code.is_some()
        || args.abnormal_only
        || args.min_value.is_some()
        || args.max_value.is_some()
        || args.query.is_some()
    {
        ops.push(Operation::MedFilterObservations {
            code: args.code.clone(),
            abnormal_only: args.abnormal_only,
            min_value: args.min_value,
            max_value: args.max_value,
            query: args.query.clone(),
        });
    }
    if !args.channels.is_empty() {
        ops.push(Operation::MedFilterChannels {
            channels: args.channels.clone(),
            drop: args.drop_channels,
        });
    }
    if args.start_secs.is_some() || args.end_secs.is_some() {
        ops.push(Operation::MedTrimSignal {
            start_secs: args.start_secs.unwrap_or(0.0),
            end_secs: args.end_secs,
        });
    }
    if args.normalize_units {
        ops.push(Operation::MedNormalizeUnits);
    }
    if args.window_center.is_some() || args.window_width.is_some() {
        ops.push(Operation::MedWindowLevel {
            center: args.window_center.unwrap_or(128.0),
            width: args.window_width.unwrap_or(256.0),
        });
    }
    if args.strip_notes {
        ops.push(Operation::MedStripNotes);
    }
    if let Some(by) = &args.sort {
        ops.push(Operation::MedSort {
            by: by.clone(),
            descending: args.desc,
        });
    }
    if args.flag_abnormal {
        ops.push(Operation::MedFlagAbnormal);
    }
    if let Some(target_hz) = args.resample_hz {
        ops.push(Operation::MedResampleSignal { target_hz });
    }
    let target = args
        .format
        .or_else(|| infer_format_from_output_path(&args.output));
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "med_after": res.after.med,
            }))?
        );
    } else {
        println!(
            "Export² med: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_game_merge(
    inputs: &[PathBuf],
    output: &Path,
    explicit_format: Option<Format>,
) -> Result<()> {
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in inputs {
        let bytes = std::fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("asset.atlas")
            .to_owned();
        loaded.push((name, bytes));
    }
    let target = explicit_format
        .or_else(|| infer_format_from_output_path(output))
        .unwrap_or(Format::Atlas);
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_game(&slices, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(output, &merged)?;
    println!(
        "Export² game-merge: {} input(s) -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_game(args: &GameArgs) -> Result<()> {
    let mut ops = Vec::new();
    if args.strip_hidden_layers {
        ops.push(Operation::GameStripHiddenLayers);
    }
    if let Some(factor) = args.scale_voxels {
        ops.push(Operation::GameScaleVoxels { factor });
    }
    if args.start_frame.is_some() || args.end_frame.is_some() {
        ops.push(Operation::GameTrimMocap {
            start_frame: args.start_frame.unwrap_or(0),
            end_frame: args.end_frame,
        });
    }
    if let Some(target_fps) = args.resample_fps {
        ops.push(Operation::GameResampleMocap { target_fps });
    }
    if args.prune_unused {
        ops.push(Operation::GamePruneUnused);
    }
    if let Some(max_colors) = args.quantize_palette {
        ops.push(Operation::GameQuantizePalette { max_colors });
    }
    if args.query.is_some() || args.min_size.is_some() {
        ops.push(Operation::GameFilterRegions {
            query: args.query.clone(),
            min_size: args.min_size,
        });
    }
    if args.normalize_pbr {
        ops.push(Operation::GameNormalizePbr);
    }
    if args.strip_comments {
        ops.push(Operation::GameStripComments);
    }
    if let Some(by) = &args.sort {
        ops.push(Operation::GameSort {
            by: by.clone(),
            descending: args.desc,
        });
    }
    let target = args
        .format
        .or_else(|| infer_format_from_output_path(&args.output));
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "game_after": res.after.game,
            }))?
        );
    } else {
        println!(
            "Export² game: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_telemetry_merge(
    inputs: &[PathBuf],
    output: &Path,
    explicit_format: Option<Format>,
) -> Result<()> {
    let mut loaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in inputs {
        let bytes = std::fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("trace.candump")
            .to_owned();
        loaded.push((name, bytes));
    }
    let target = explicit_format
        .or_else(|| infer_format_from_output_path(output))
        .unwrap_or(Format::Candump);
    let slices: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let merged = merge_telemetry(&slices, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(output, &merged)?;
    println!(
        "Export² telemetry-merge: {} input(s) -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_telemetry(args: &TelemetryArgs) -> Result<()> {
    let mut ops = Vec::new();
    if args.strip_errors {
        ops.push(Operation::TelemStripErrors);
    }
    let can_ids: Vec<String> = args
        .can_ids
        .as_deref()
        .map(|s| s.split(',').map(|x| x.trim().to_owned()).filter(|x| !x.is_empty()).collect())
        .unwrap_or_default();
    let topics: Vec<String> = args
        .topics
        .as_deref()
        .map(|s| s.split(',').map(|x| x.trim().to_owned()).filter(|x| !x.is_empty()).collect())
        .unwrap_or_default();
    if !can_ids.is_empty() || !topics.is_empty() || args.query.is_some() {
        ops.push(Operation::TelemFilterIds {
            can_ids,
            topics,
            query: args.query.clone(),
        });
    }
    if let Some(start_sec) = args.rebase_time {
        ops.push(Operation::TelemRebaseTime { start_sec });
    }
    if let Some(target_hz) = args.resample_hz {
        ops.push(Operation::TelemResample { target_hz });
    }
    if let Some(dp) = args.anonymize_gps {
        ops.push(Operation::TelemAnonymizeGps {
            precision_decimals: dp,
            shift_lat: args.shift_lat,
            shift_lon: args.shift_lon,
        });
    }
    if args.max_altitude_m.is_some() || args.max_speed_mps.is_some() || args.max_effort.is_some() {
        ops.push(Operation::TelemClampLimits {
            max_altitude_m: args.max_altitude_m,
            max_speed_mps: args.max_speed_mps,
            max_effort: args.max_effort,
        });
    }
    if args.normalize_units {
        ops.push(Operation::TelemNormalizeUnits);
    }
    if args.audit_robot {
        ops.push(Operation::TelemAuditRobot);
    }
    if args.strip_metadata {
        ops.push(Operation::TelemStripMetadata);
    }
    if let Some(by) = &args.sort {
        ops.push(Operation::TelemSort {
            by: by.clone(),
            descending: args.desc,
        });
    }
    let target = args
        .format
        .or_else(|| infer_format_from_output_path(&args.output));
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "telemetry_after": res.after.telemetry,
            }))?
        );
    } else {
        println!(
            "Export² telemetry: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_music_merge(inputs: &[PathBuf], output: &Path, explicit_format: Option<Format>) -> Result<()> {
    let mut loaded: Vec<(Format, Vec<u8>)> = Vec::with_capacity(inputs.len());
    for p in inputs {
        let bytes = fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        let fmt = Format::detect(Some(p), &bytes)
            .with_context(|| format!("detecting format for {}", p.display()))?;
        loaded.push((fmt, bytes));
    }
    let slices: Vec<(Format, &[u8])> = loaded.iter().map(|(f, b)| (*f, b.as_slice())).collect();
    let target = explicit_format
        .or_else(|| {
            output
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<Format>().ok())
        })
        .unwrap_or(Format::Midi);
    let merged = merge_music(&slices, target)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &merged).with_context(|| format!("writing {}", output.display()))?;
    println!(
        "Export² music-merge: {} files -> {} ({}, {} bytes)",
        inputs.len(),
        output.display(),
        target,
        merged.len()
    );
    Ok(())
}

fn cmd_music(args: &MusicArgs) -> Result<()> {
    let mut ops = Vec::new();
    if let Some(semitones) = args.transpose {
        ops.push(Operation::MusicTranspose { semitones });
    }
    if args.bpm.is_some() || args.tempo_scale.is_some() {
        ops.push(Operation::MusicTempo {
            bpm: args.bpm,
            scale: args.tempo_scale,
        });
    }
    if let Some(grid_divisions) = args.quantize {
        ops.push(Operation::MusicQuantize {
            grid_divisions,
            strength: args.quantize_strength,
        });
    }
    if let Some(target) = args.normalize_velocity {
        ops.push(Operation::MusicVelocityNormalize {
            target,
            min_vel: 32,
            max_vel: 120,
        });
    }
    if !args.keep_track.is_empty() || !args.strip_track.is_empty() || args.strip_percussion {
        ops.push(Operation::MusicFilterTracks {
            keep_tracks: args.keep_track.clone(),
            strip_tracks: args.strip_track.clone(),
            strip_percussion: args.strip_percussion,
        });
    }
    if args.trim_start_beats.is_some() || args.trim_end_beats.is_some() {
        ops.push(Operation::MusicTrim {
            start_beats: args.trim_start_beats.unwrap_or(0.0),
            end_beats: args.trim_end_beats,
        });
    }
    if let Some(timing_ms) = args.humanize_ms {
        ops.push(Operation::MusicHumanize {
            timing_ms,
            velocity_range: args.humanize_vel,
        });
    }
    if args.merge_tracks {
        ops.push(Operation::MusicMerge);
    }
    if let Some(amount) = args.swing {
        ops.push(Operation::MusicSwing {
            amount,
            grid_divisions: args.swing_grid,
        });
    }
    if let Some(direction) = &args.arpeggiate {
        ops.push(Operation::MusicArpeggiate {
            step_divisions: args.arp_grid,
            direction: direction.clone(),
        });
    }
    let target = args.format.or_else(|| {
        args.output
            .extension()
            .and_then(|e| e.to_str())
            .and_then(|e| e.parse::<Format>().ok())
    });
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "music_after": res.after.music,
            }))?
        );
    } else {
        println!(
            "Export² music: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_bio(args: &BioArgs) -> Result<()> {
    let mut ops = Vec::new();
    if args.revcomp {
        ops.push(Operation::BioReverseComplement);
    }
    if args.to_rna {
        ops.push(Operation::BioTranscribe { to_rna: true });
    } else if args.to_dna {
        ops.push(Operation::BioTranscribe { to_rna: false });
    }
    if let Some(frame) = args.translate_frame {
        ops.push(Operation::BioTranslate { frame });
    }
    if let Some(min_phred) = args.trim_phred {
        ops.push(Operation::BioTrimQuality { min_phred });
    }
    if args.min_len.is_some() || args.max_len.is_some() {
        ops.push(Operation::BioFilterLength {
            min_len: args.min_len.unwrap_or(1),
            max_len: args.max_len,
        });
    }
    if let Some(min_qual) = args.min_qual {
        ops.push(Operation::BioFilterQuality { min_qual });
    }
    if args.strip_hetatm {
        ops.push(Operation::BioStripHetatm);
    }
    if args.center {
        ops.push(Operation::BioCenterMolecule);
    }
    if args.strip_metadata {
        ops.push(Operation::BioStripMetadata);
    }
    if let Some(min_aa) = args.find_orfs {
        ops.push(Operation::BioFindOrfs { min_aa });
    }
    let target = args.format.or_else(|| {
        args.output
            .extension()
            .and_then(|e| e.to_str())
            .and_then(|e| e.parse::<Format>().ok())
    });
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "bio_after": res.after.bio,
            }))?
        );
    } else {
        println!(
            "Export² bio: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_loc(args: LocArgs) -> Result<()> {
    let mut ops = Vec::new();
    if args.dedupe {
        ops.push(Operation::LocDedupeKeys);
    }
    if args.locale.is_some() || args.missing_only || args.prefix.is_some() {
        ops.push(Operation::LocFilter {
            locale: args.locale,
            missing_only: args.missing_only,
            prefix: args.prefix,
        });
    }
    if let Some(fb) = args.fill_missing {
        let is_non_empty = !fb.trim().is_empty();
        ops.push(Operation::LocFillMissing {
            fallback: is_non_empty.then_some(fb),
        });
    }
    if let Some(style) = args.placeholders {
        ops.push(Operation::LocNormalizePlaceholders { style });
    }
    if args.redact_secrets {
        ops.push(Operation::LocRedactSecrets);
    }
    if args.sort {
        ops.push(Operation::LocSortKeys {
            descending: args.desc,
        });
    }
    let target = args
        .format
        .or_else(|| infer_loc_target_from_path(&args.output));
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "localization_after": res.after.localization,
            }))?
        );
    } else {
        println!(
            "Export² loc: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
    }
    Ok(())
}

fn cmd_data(args: DataArgs) -> Result<()> {
    let mut ops = Vec::new();
    if let Some(cols) = args.select {
        let list: Vec<String> = cols
            .split(',')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        if !list.is_empty() {
            ops.push(Operation::DataSelectColumns { columns: list });
        }
    }
    if let Some(expr) = args.filter {
        let parts: Vec<&str> = expr.splitn(3, ':').collect();
        if parts.len() >= 2 {
            ops.push(Operation::DataFilter {
                column: parts[0].trim().to_owned(),
                cmp: parts[1].trim().to_owned(),
                value: parts.get(2).copied().unwrap_or("").trim().to_owned(),
            });
        }
    }
    if let Some(col) = args.sort {
        ops.push(Operation::DataSort {
            column: col,
            descending: args.desc,
        });
    }
    if let Some(dedupe_cols) = args.dedupe {
        let cols: Vec<String> = dedupe_cols
            .split(',')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        ops.push(Operation::DataDedupe {
            columns: (!cols.is_empty()).then_some(cols),
        });
    }
    if let Some(limit) = args.limit {
        ops.push(Operation::DataLimit {
            offset: args.offset,
            limit,
        });
    }
    if args.mask_pii {
        ops.push(Operation::DataMaskPii { columns: None });
    }
    let target = args.format.or_else(|| {
        args.output
            .extension()
            .and_then(|e| e.to_str())
            .and_then(|e| {
                if e.eq_ignore_ascii_case("json") {
                    Some(Format::JsonData)
                } else if e.eq_ignore_ascii_case("xml") {
                    Some(Format::XmlData)
                } else {
                    e.parse::<Format>().ok()
                }
            })
    });
    let res = process_file(&args.input, &args.output, &ops, target, None)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "data_after": res.after.data,
            }))?
        );
    } else {
        println!(
            "Export² data: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

fn cmd_photo(args: PhotoArgs) -> Result<()> {
    let mut ops = Vec::new();
    if args.auto_orient {
        ops.push(Operation::AutoOrient);
    }
    if args.ev.is_some()
        || args.temp.is_some()
        || args.tint.is_some()
        || args.highlights.is_some()
        || args.shadows.is_some()
        || args.vibrance.is_some()
    {
        ops.push(Operation::RawDevelop {
            exposure_ev: args.ev.unwrap_or(0.0),
            temperature: args.temp.unwrap_or(0.0),
            tint: args.tint.unwrap_or(0.0),
            highlights: args.highlights.unwrap_or(0.0),
            shadows: args.shadows.unwrap_or(0.0),
            vibrance: args.vibrance.unwrap_or(0.0),
        });
    }
    if args.print_prep || args.cmyk || args.crop_marks {
        ops.push(Operation::PrintPrep {
            dpi: args.dpi.clamp(72, 1200),
            bleed_mm: args.bleed_mm,
            crop_marks: args.crop_marks || args.print_prep,
            cmyk_softproof: args.cmyk || args.print_prep,
            ink_limit_pct: args.ink_limit.clamp(200, 400),
        });
    }
    if args.strip_gps {
        ops.push(Operation::StripGps);
    }
    if args.artist.is_some() || args.copyright.is_some() {
        ops.push(Operation::CopyrightTag {
            artist: args.artist,
            copyright: args.copyright,
        });
    }

    let target = args.format.or_else(|| {
        args.output
            .extension()
            .and_then(|e| e.to_str())
            .and_then(|e| e.parse::<Format>().ok())
    });
    let res = process_file(&args.input, &args.output, &ops, target, args.quality)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "source_format": res.source_format,
                "output_format": res.output_format,
                "input_bytes": res.before.byte_size,
                "output_bytes": res.after.byte_size,
                "applied_ops": res.applied_ops,
                "elapsed_ms": res.elapsed_ms,
                "photo_before": res.before.photo,
                "photo_after": res.after.photo,
            }))?
        );
    } else {
        println!(
            "Export² photo: {} ({}) -> {} ({}, {} bytes in {} ms)",
            args.input.display(),
            res.source_format,
            args.output.display(),
            res.output_format,
            res.after.byte_size,
            res.elapsed_ms
        );
        for op in &res.applied_ops {
            println!("  - {op}");
        }
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "dispatches all macOS CLI subcommands in one handler"
)]
fn cmd_macos(action: MacosAction) -> Result<()> {
    match action {
        MacosAction::Status { json } => {
            let caps = export2_core::probe_capabilities();
            if json {
                println!("{}", serde_json::to_string_pretty(&caps)?);
            } else {
                println!("macOS host:     {}", caps.is_macos);
                println!("sips (HEIC/JP2): {}", caps.has_sips);
                println!("afconvert (M4A): {}", caps.has_afconvert);
                println!("qlmanage (QL):   {}", caps.has_qlmanage);
                println!("shortcuts CLI:   {}", caps.has_shortcuts);
                println!("launchctl:       {}", caps.has_launchctl);
                println!("Apple Vision/ANE: {}", caps.has_apple_ml);
                if let Some(p) = &caps.apple_ml_path {
                    println!("apple-ml helper: {p}");
                }
                if let Some(dir) = &caps.services_dir {
                    println!("Services dir:    {dir}");
                }
                if let Some(dir) = &caps.launch_agents_dir {
                    println!("LaunchAgents:    {dir}");
                }
            }
            Ok(())
        }
        MacosAction::InstallQuickAction {
            recipe,
            name,
            output_dir,
        } => {
            let dest = output_dir.unwrap_or_else(|| {
                let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_owned());
                PathBuf::from(home).join("Library/Services")
            });
            let bundle = scaffold::write_macos_quick_action(&recipe, &name, &dest)?;
            println!("Installed macOS Quick Action: {}", bundle.display());
            Ok(())
        }
        MacosAction::InstallLaunchAgent {
            recipe,
            input,
            output,
            name,
            agents_dir,
        } => {
            let dest = agents_dir.unwrap_or_else(|| {
                let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_owned());
                PathBuf::from(home).join("Library/LaunchAgents")
            });
            let plist = scaffold::write_macos_launch_agent(&recipe, &name, &input, &output, &dest)?;
            println!("Installed LaunchAgent: {}", plist.display());
            println!("Load with: launchctl load -w \"{}\"", plist.display());
            Ok(())
        }
        MacosAction::RaycastScript {
            recipe,
            name,
            output,
            scripts_dir,
        } => {
            let path = scaffold::write_macos_raycast_script(&recipe, &name, &output, &scripts_dir)?;
            println!("Created Raycast Script Command: {}", path.display());
            Ok(())
        }
        MacosAction::FolderAction {
            recipe,
            name,
            output,
            scripts_dir,
        } => {
            let path = scaffold::write_macos_folder_action(&recipe, &name, &output, &scripts_dir)?;
            println!("Created Finder Folder Action: {}", path.display());
            Ok(())
        }
        MacosAction::Clipboard {
            format,
            width,
            recolor,
            notify,
        } => {
            let png = export2_core::macos::read_clipboard_png()?;
            let mut ops = Vec::new();
            if let Some(w) = width {
                ops.push(Operation::Resize {
                    width: Some(w),
                    height: None,
                    mode: ResizeMode::Fit,
                });
            }
            if let Some(pair) = recolor {
                let (from, to) = parse_color_pair(&pair)?;
                ops.push(Operation::Recolor {
                    from,
                    to,
                    tolerance: DEFAULT_COLOR_TOLERANCE,
                    target_name: None,
                });
            }
            let res = process_bytes_with_options(
                &png,
                Some(Path::new("clipboard.png")),
                &ops,
                Some(format),
                None,
                ProcessOptions::default(),
            )?;
            let is_text = matches!(
                format,
                Format::Svg
                    | Format::Smil
                    | Format::Tsx
                    | Format::Vue
                    | Format::Svelte
                    | Format::SwiftUi
                    | Format::VectorDrawable
                    | Format::Html
                    | Format::Ascii
                    | Format::Ansi
                    | Format::Tokens
                    | Format::Css
                    | Format::Plist
                    | Format::Xcassets
                    | Format::Glsl
                    | Format::DataUri
            );
            export2_core::macos::write_clipboard(&res.bytes, is_text)?;
            println!(
                "Export² clipboard: PNG ({} B) -> {} ({} B, {} ms)",
                res.before.byte_size,
                res.output_format,
                res.after.byte_size,
                res.elapsed_ms
            );
            if notify {
                let _ = export2_core::macos::send_notification(
                    "Export2 Clipboard",
                    &format!("Converted to {} ({} B)", res.output_format, res.after.byte_size),
                );
            }
            Ok(())
        }
        MacosAction::Quicklook {
            input,
            output,
            size,
        } => {
            let png = export2_core::macos::quicklook_thumbnail_png(&input, size)?;
            fs::write(&output, &png)
                .with_context(|| format!("writing {}", output.display()))?;
            println!(
                "Export² QuickLook: {} -> {} ({} bytes)",
                input.display(),
                output.display(),
                png.len()
            );
            Ok(())
        }
        MacosAction::Tag { path, tag, reveal } => {
            export2_core::macos::tag_finder_file(&path, &tag)?;
            println!("Tagged {} with Finder tag `{tag}`", path.display());
            if reveal {
                export2_core::macos::reveal_in_finder(&path)?;
            }
            Ok(())
        }
        MacosAction::Vision { op } => cmd_macos_vision(op),
        MacosAction::Ane { op } => cmd_macos_ane(op),
    }
}

fn load_as_png_bytes(path: &Path) -> Result<Vec<u8>> {
    let raw = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let res = process_bytes_with_options(
        &raw,
        Some(path),
        &[],
        Some(Format::Png),
        None,
        ProcessOptions::default(),
    )?;
    Ok(res.bytes)
}

fn cmd_macos_vision(op: VisionAction) -> Result<()> {
    match op {
        VisionAction::Cutout { input, output } => {
            let png = load_as_png_bytes(&input)?;
            let cut = export2_core::macos::vision_cutout_png(&png)?;
            fs::write(&output, &cut)?;
            println!("Apple Vision Cutout: {} -> {} ({} B)", input.display(), output.display(), cut.len());
            Ok(())
        }
        VisionAction::Ocr { input, json } => {
            let png = load_as_png_bytes(&input)?;
            let res = export2_core::macos::vision_ocr_png(&png)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!("{}", res.text);
                eprintln!("[Apple Vision OCR: {} blocks in {} ms]", res.blocks.len(), res.elapsed_ms);
            }
            Ok(())
        }
        VisionAction::Classify {
            input,
            top,
            tag,
            json,
        } => {
            let png = load_as_png_bytes(&input)?;
            let res = export2_core::macos::vision_classify_png(&png, top)?;
            if tag && let Some(best) = res.labels.first() {
                let _ = export2_core::macos::tag_finder_file(&input, &best.label);
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                for item in &res.labels {
                    println!("  {:>5.1}%  {}", item.confidence * 100.0, item.label);
                }
                eprintln!("[Apple Vision Classify: {} ms]", res.elapsed_ms);
            }
            Ok(())
        }
        VisionAction::Redact {
            input,
            output,
            faces,
            text,
            radius,
        } => {
            let png = load_as_png_bytes(&input)?;
            let out = export2_core::macos::vision_redact_png(&png, faces, text, radius)?;
            fs::write(&output, &out)?;
            println!("Apple Vision Redact: {} -> {} ({} B)", input.display(), output.display(), out.len());
            Ok(())
        }
        VisionAction::Deskew { input, output } => {
            let png = load_as_png_bytes(&input)?;
            let out = export2_core::macos::vision_deskew_png(&png)?;
            fs::write(&output, &out)?;
            println!("Apple Vision Deskew: {} -> {} ({} B)", input.display(), output.display(), out.len());
            Ok(())
        }
    }
}

fn cmd_macos_ane(op: AneAction) -> Result<()> {
    match op {
        AneAction::Probe { json } => {
            let p = export2_core::macos::apple_ml_probe()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&p)?);
            } else {
                println!("Apple Silicon arch:  {} (macOS {})", p.arch, p.os_version);
                println!("Core ML ANE ready:   {}", p.coreml_ane);
                println!("Vision Subject Mask: {}", p.vision_subject_cutout);
                println!("Vision OCR/Classify: {} / {}", p.vision_ocr, p.vision_classify);
                println!("Models cache dir:    {}", p.models_dir);
                println!("Cached models ({}):   {}", p.cached_models.len(), p.cached_models.join(", "));
            }
            Ok(())
        }
        AneAction::Run {
            model,
            input,
            output,
            compute,
        } => {
            let png = load_as_png_bytes(&input)?;
            let (out_png, meta) = export2_core::macos::ane_infer_png(&model, &png, &compute)?;
            fs::write(&output, &out_png)?;
            println!(
                "Core ML ANE `{}` ({}): {} -> {} ({}x{}, {} ms)",
                meta.model,
                meta.compute_units,
                input.display(),
                output.display(),
                meta.width,
                meta.height,
                meta.elapsed_ms
            );
            Ok(())
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "maps all CLI convert flags and stdin/stdout piping in one entrypoint"
)]
fn cmd_convert(args: ConvertArgs) -> Result<()> {
    let mut ops = Vec::new();
    for spec in args.strip_layers {
        ops.push(Operation::StripLayers {
            target: parse_layer_target(&spec),
        });
    }
    if args.flatten {
        ops.push(Operation::Flatten);
    }
    if args.recolor.len() > 1 {
        let mut pairs = Vec::with_capacity(args.recolor.len());
        for pair in args.recolor {
            let (from, to) = parse_color_pair(&pair)?;
            pairs.push(ColorSwap { from, to });
        }
        ops.push(Operation::RecolorMap {
            pairs,
            tolerance: args.tolerance,
            target_name: args.material.clone(),
        });
    } else if let Some(pair) = args.recolor.into_iter().next() {
        let (from, to) = parse_color_pair(&pair)?;
        ops.push(Operation::Recolor {
            from,
            to,
            tolerance: args.tolerance,
            target_name: args.material.clone(),
        });
    }
    if args.width.is_some() || args.height.is_some() {
        ops.push(Operation::Resize {
            width: args.width,
            height: args.height,
            mode: ResizeMode::Fit,
        });
    }
    if let Some(pad_spec) = &args.pad {
        let (pw, ph) = parse_dimensions(pad_spec)?;
        let background = args
            .pad_bg
            .as_deref()
            .map(str::parse::<Rgba>)
            .transpose()
            .context("parsing --pad-bg color")?;
        ops.push(Operation::Pad {
            width: pw,
            height: ph,
            background,
            margin: args.pad_margin,
        });
    }
    if args.trim {
        ops.push(Operation::Trim { tolerance: 0 });
    }
    if args.remove_bg {
        ops.push(Operation::RemoveBg {
            tolerance: args.bg_tolerance,
            feather: args.bg_feather,
            background: None,
        });
    }
    if let Some(overlay_path) = args.composite {
        ops.push(Operation::Composite {
            overlay_path,
            anchor: Anchor::BottomRight,
            scale: 0.22,
            opacity: 0.85,
            margin: 16,
        });
    }
    if args.grayscale {
        ops.push(Operation::Grayscale);
    }
    if args.invert {
        ops.push(Operation::Invert);
    }
    if args.brightness.is_some()
        || args.contrast.is_some()
        || args.saturation.is_some()
        || args.hue.is_some()
        || args.blur.is_some()
    {
        ops.push(Operation::AdjustColor {
            brightness: args.brightness.unwrap_or(0.0),
            contrast: args.contrast.unwrap_or(0.0),
            saturation: args.saturation.unwrap_or(0.0),
            hue_rotate: args.hue.unwrap_or(0.0),
            blur: args.blur.unwrap_or(0.0),
        });
    }
    if let Some(spec) = &args.duotone {
        let (s_str, h_str) = spec
            .split_once(':')
            .ok_or_else(|| anyhow!("--duotone expects `shadow:highlight` (got `{spec}`)"))?;
        ops.push(Operation::Duotone {
            shadow: s_str.parse::<Rgba>()?,
            highlight: h_str.parse::<Rgba>()?,
        });
    }
    if let Some(ratio) = &args.aspect {
        let (w_part, h_part) = ratio
            .split_once(':')
            .ok_or_else(|| anyhow!("--aspect expects `W:H` (got `{ratio}`)"))?;
        let mode = match args.aspect_mode.to_ascii_lowercase().as_str() {
            "crop" => AspectFrameMode::Crop,
            "smart-crop" | "smart" => AspectFrameMode::SmartCrop,
            "solid-fill" | "solid" => AspectFrameMode::SolidFill,
            _ => AspectFrameMode::BlurFill,
        };
        ops.push(Operation::AspectFrame {
            ratio_w: w_part.parse::<u32>()?,
            ratio_h: h_part.parse::<u32>()?,
            width: args.aspect_width,
            mode,
            background: None,
        });
    }
    if let Some(label) = &args.stamp {
        ops.push(Operation::Stamp {
            text: label.clone(),
            anchor: Anchor::BottomRight,
            color: Rgba::rgb(255, 255, 255),
            opacity: 0.9,
            scale: 2,
        });
    }
    if args.decimate.is_some() || args.max_tex.is_some() {
        ops.push(Operation::Decimate3d {
            ratio: args.decimate.unwrap_or(1.0),
            max_texture_size: args.max_tex,
        });
    }
    if let Some(lut_spec) = &args.lut {
        let lut_path = Path::new(lut_spec);
        let (preset, cube_data) = if lut_path.is_file() {
            let text = fs::read_to_string(lut_path)
                .with_context(|| format!("reading .cube LUT {}", lut_path.display()))?;
            (lut_spec.clone(), Some(text))
        } else {
            (lut_spec.clone(), None)
        };
        ops.push(Operation::Lut3d {
            preset,
            cube_data,
            intensity: args.lut_intensity,
        });
    }
    if let Some(max_kb) = args.max_kb {
        ops.push(Operation::TargetSize {
            max_kb,
            min_quality: 35,
        });
    }
    if args.strip_animations {
        ops.push(Operation::StripAnimations { pattern: None });
    }
    if args.strip_metadata {
        ops.push(Operation::StripMetadata);
    }
    if args.center_3d || args.ground_y || args.normalize_3d {
        ops.push(Operation::Center3d {
            ground_y: args.ground_y,
            normalize_unit: args.normalize_3d,
        });
    }
    if let Some(factor) = args.scale_3d {
        ops.push(Operation::Scale3d { factor });
    }
    if args.optimize {
        ops.push(Operation::Optimize);
    }
    if let Some(p) = &args.video_preset {
        let preset = match p.to_ascii_lowercase().as_str() {
            "web-1080p" | "1080p" => VideoPreset::Web1080p,
            "web-720p" | "720p" => VideoPreset::Web720p,
            "social-vertical" | "vertical" | "reels" | "shorts" => VideoPreset::SocialVertical,
            "x-twitter" | "x" | "twitter" => VideoPreset::XTwitter,
            "discord-8mb" | "discord" => VideoPreset::Discord8mb,
            "apple-hevc" | "hevc" => VideoPreset::AppleHevc,
            "prores-422" | "prores" => VideoPreset::Prores422,
            "archive-av1" | "av1" => VideoPreset::ArchiveAv1,
            "remux-fast" | "remux" => VideoPreset::RemuxFast,
            "gif-hq" | "gif" => VideoPreset::GifHq,
            "thumbnail-sheet" | "sheet" => VideoPreset::ThumbnailSheet,
            other => bail!("unknown --video-preset `{other}`"),
        };
        ops.push(Operation::VideoPreset { preset });
    }
    if args.video_codec.is_some() || args.crf.is_some() || args.bitrate.is_some() || args.no_hw_accel {
        let codec = match args
            .video_codec
            .as_deref()
            .unwrap_or("auto")
            .to_ascii_lowercase()
            .as_str()
        {
            "auto" => VideoCodec::Auto,
            "h264" | "avc" => VideoCodec::H264,
            "h265" | "hevc" => VideoCodec::H265,
            "av1" => VideoCodec::Av1,
            "vp9" => VideoCodec::Vp9,
            "prores" => VideoCodec::Prores,
            "mjpeg" => VideoCodec::Mjpeg,
            "copy" => VideoCodec::Copy,
            other => bail!("unknown --video-codec `{other}`"),
        };
        ops.push(Operation::VideoCodec {
            codec,
            crf: args.crf,
            bitrate_kbps: args.bitrate,
            hw_accel: !args.no_hw_accel,
        });
    }
    if args.trim_start.is_some() || args.trim_end.is_some() || args.trim_duration.is_some() {
        ops.push(Operation::VideoTrim {
            start_secs: args.trim_start.unwrap_or(0.0),
            end_secs: args.trim_end,
            duration_secs: args.trim_duration,
        });
    }
    if let Some(fps) = args.fps {
        ops.push(Operation::VideoFps { fps });
    }
    if let Some(factor) = args.speed {
        ops.push(Operation::VideoSpeed { factor });
    }
    if args.mute {
        ops.push(Operation::VideoMute);
    }
    if args.faststart {
        ops.push(Operation::VideoFaststart);
    }
    if args.deinterlace {
        ops.push(Operation::VideoDeinterlace);
    }
    if args.autocrop {
        ops.push(Operation::VideoAutocrop);
    }
    if let Some(at_secs) = args.extract_frame {
        ops.push(Operation::VideoExtractFrame { at_secs });
    }
    if let Some(grid) = &args.contact_sheet {
        let (cols, rows) = parse_dimensions(grid)?;
        ops.push(Operation::VideoContactSheet { cols, rows });
    }
    if let Some(sub_spec) = &args.burn_subtitles {
        let subtitle_text = if Path::new(sub_spec).is_file() {
            fs::read_to_string(sub_spec)
                .with_context(|| format!("reading subtitles {sub_spec}"))?
        } else {
            sub_spec.clone()
        };
        ops.push(Operation::VideoBurnSubtitles {
            subtitle_text,
            font_size: args.sub_size,
            color: args
                .sub_color
                .as_deref()
                .map(str::parse::<Rgba>)
                .transpose()?,
        });
    }
    if let Some(offset_ms) = args.sub_shift {
        ops.push(Operation::SubShift { offset_ms });
    }
    if let Some(factor) = args.sub_speed {
        ops.push(Operation::SubSpeed { factor });
    }
    if args.sub_clean {
        ops.push(Operation::SubClean {
            strip_sdh: true,
            fix_overlaps: true,
            strip_formatting: true,
        });
    }
    if let Some(max_chars) = args.sub_wrap {
        ops.push(Operation::SubWrap { max_chars });
    }
    if args.sub_font.is_some() || args.sub_size.is_some() || args.sub_color.is_some() {
        ops.push(Operation::SubStyle {
            font: args.sub_font.clone(),
            font_size: args.sub_size,
            color: args
                .sub_color
                .as_deref()
                .map(str::parse::<Rgba>)
                .transpose()?,
            outline_color: None,
        });
    }

    let read_stdin = args.input == Path::new("-");
    let write_stdout = args.output == Path::new("-");
    if read_stdin || write_stdout {
        let input_bytes = if read_stdin {
            let mut buf = Vec::new();
            io::stdin()
                .read_to_end(&mut buf)
                .context("reading asset from stdin")?;
            buf
        } else {
            fs::read(&args.input)
                .with_context(|| format!("reading {}", args.input.display()))?
        };
        let hint = if read_stdin {
            None
        } else {
            Some(args.input.as_path())
        };
        let target = args.format.or_else(|| {
            if write_stdout {
                None
            } else {
                args.output
                    .extension()
                    .and_then(|e| e.to_str())
                    .and_then(|e| e.parse::<Format>().ok())
            }
        });
        let res = process_bytes_with_options(
            &input_bytes,
            hint,
            &ops,
            target,
            args.quality,
            ProcessOptions::default(),
        )?;
        if write_stdout {
            io::stdout()
                .write_all(&res.bytes)
                .context("writing asset to stdout")?;
            eprintln!(
                "Export²: {} -> {} | {} B -> {} B | {} ms",
                res.source_format,
                res.output_format,
                res.before.byte_size,
                res.after.byte_size,
                res.elapsed_ms
            );
        } else {
            if let Some(parent) = args.output.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            fs::write(&args.output, &res.bytes)?;
            println!(
                "Export²: stdin ({}) -> {} ({}) | {} B -> {} B | {} ms",
                res.source_format,
                args.output.display(),
                res.output_format,
                res.before.byte_size,
                res.after.byte_size,
                res.elapsed_ms
            );
        }
        return Ok(());
    }

    let res = process_file(&args.input, &args.output, &ops, args.format, args.quality)
        .with_context(|| format!("processing {}", args.input.display()))?;

    println!(
        "Export²: {} ({}) -> {} ({}) | {} B -> {} B | {} ms",
        args.input.display(),
        res.source_format,
        args.output.display(),
        res.output_format,
        res.before.byte_size,
        res.after.byte_size,
        res.elapsed_ms
    );
    for step in &res.applied_ops {
        println!("  • {step}");
    }
    Ok(())
}

fn cmd_run(
    recipe: &Path,
    input: &Path,
    output: &Path,
    dry_run: bool,
    options: ProcessOptions,
    raw_vars: &[String],
    as_json: bool,
) -> Result<()> {
    let loaded = if raw_vars.is_empty() {
        Recipe::from_file(recipe)
            .with_context(|| format!("loading recipe {}", recipe.display()))?
    } else {
        let mut overrides = std::collections::BTreeMap::new();
        for pair in raw_vars {
            let (k, v) = pair
                .split_once('=')
                .ok_or_else(|| anyhow!("invalid --var `{pair}`; expected key=value"))?;
            overrides.insert(k.trim().to_owned(), v.trim().to_owned());
        }
        let raw = fs::read_to_string(recipe)
            .with_context(|| format!("reading recipe {}", recipe.display()))?;
        Recipe::from_yaml_with_vars(&raw, &overrides)
            .with_context(|| format!("loading recipe {}", recipe.display()))?
    };
    let mode = if dry_run {
        ExecutionMode::DryRun
    } else {
        ExecutionMode::Apply
    };
    let report = run_recipe_with_options(&loaded, input, output, mode, options)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    println!(
        "Export² `{}`: {} processed, {} skipped, {} failed",
        loaded.name,
        report.processed.len(),
        report.skipped.len(),
        report.failed.len()
    );
    for item in &report.processed {
        let tag = if item.dry_run { "PLAN" } else { "OK" };
        println!(
            "  [{tag}] {} -> {} ({} -> {}, {} ms)",
            item.input.display(),
            item.output.display(),
            item.source_format,
            item.output_format,
            item.elapsed_ms
        );
    }
    for fail in &report.failed {
        eprintln!("  [ERR] {}: {}", fail.input.display(), fail.error);
    }
    if !report.failed.is_empty() {
        bail!("{} file(s) failed", report.failed.len());
    }
    Ok(())
}

fn cmd_diff(
    before: &Path,
    after: &Path,
    heatmap: Option<&Path>,
    threshold: Option<f64>,
    as_json: bool,
) -> Result<()> {
    let report = diff_files(before, after, heatmap)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "Export² diff: {} ({}) vs {} ({})",
            before.display(),
            report.before_format,
            after.display(),
            report.after_format
        );
        println!(
            "  pixels changed: {:.2}% (RMSE {:.2}, max channel delta {})",
            report.changed_pixel_pct, report.rmse, report.max_channel_delta
        );
        println!(
            "  size delta: {:+} B ({:+.1}%)",
            report.byte_delta, report.byte_delta_pct
        );
        if !report.removed_layers.is_empty() {
            println!("  removed layers: {}", report.removed_layers.join(", "));
        }
        if !report.added_layers.is_empty() {
            println!("  added layers: {}", report.added_layers.join(", "));
        }
        if let Some(hm) = heatmap {
            println!("  heatmap: {}", hm.display());
        }
    }
    if let Some(limit) = threshold
        && report.changed_pixel_pct > limit
    {
        bail!(
            "visual diff {:.2}% exceeded threshold {:.2}%",
            report.changed_pixel_pct,
            limit
        );
    }
    Ok(())
}

fn cmd_check(input: &Path, policy: &AssetPolicy, fix: bool, as_json: bool) -> Result<()> {
    let report = check_path(input, policy, fix)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "Export² check: {} checked, {} passed, {} fixed",
            report.checked_files, report.passed_files, report.fixed_files
        );
        for item in &report.results {
            if item.fixed {
                println!(
                    "  [FIX] {} ({})",
                    item.path.display(),
                    item.applied_fixes.join(", ")
                );
            }
            for v in &item.violations {
                eprintln!("  [FAIL] {} [{}]: {}", item.path.display(), v.code, v.message);
            }
        }
    }
    if !report.is_clean() {
        bail!("asset policy check failed");
    }
    Ok(())
}

fn cmd_watch_all(config_path: &Path) -> Result<()> {
    let cfg = MultiWatchConfig::from_file(config_path)
        .with_context(|| format!("loading multi-watch config {}", config_path.display()))?;
    println!(
        "Export² watching {} folder rule(s) concurrently. Press Ctrl+C to stop.",
        cfg.watchers.len()
    );
    let stop = Arc::new(AtomicBool::new(false));
    watch_multiple(&cfg, &stop, |name, event| match event {
        WatchEvent::Processed(rep) => {
            println!(
                "  [{name}] [OK] {} -> {} ({} ms)",
                rep.input.display(),
                rep.output.display(),
                rep.elapsed_ms
            );
        }
        WatchEvent::Failed { path, error } => {
            eprintln!("  [{name}] [ERR] {}: {error}", path.display());
        }
    })?;
    Ok(())
}

fn parse_dimensions(raw: &str) -> Result<(u32, u32)> {
    let lower = raw.trim().to_ascii_lowercase();
    let Some((ws, hs)) = lower.split_once('x') else {
        bail!("invalid --pad `{raw}`: expected `WxH` (e.g. `1024x1024`)");
    };
    let w: u32 = ws.trim().parse().context("parsing pad width")?;
    let h: u32 = hs.trim().parse().context("parsing pad height")?;
    if w == 0 || h == 0 {
        bail!("pad dimensions must be greater than zero");
    }
    Ok((w, h))
}

fn cmd_watch(recipe: &Path, input: &Path, output: &Path) -> Result<()> {
    let loaded = Recipe::from_file(recipe)
        .with_context(|| format!("loading recipe {}", recipe.display()))?;
    println!(
        "Export² watching {} with `{}` -> {}",
        input.display(),
        loaded.name,
        output.display()
    );
    println!("Press Ctrl+C to stop.");
    let stop = Arc::new(AtomicBool::new(false));
    watch_folder(&loaded, input, output, &stop, |event| match event {
        WatchEvent::Processed(rep) => {
            println!(
                "  [OK] {} -> {} ({} ms)",
                rep.input.display(),
                rep.output.display(),
                rep.elapsed_ms
            );
        }
        WatchEvent::Failed { path, error } => {
            eprintln!("  [ERR] {}: {error}", path.display());
        }
    })?;
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "formats all inspection metadata sections for human output"
)]
fn cmd_inspect(path: &Path, as_json: bool) -> Result<()> {
    let info = inspect_file(path).with_context(|| format!("inspecting {}", path.display()))?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&info)?);
        return Ok(());
    }

    println!(
        "{}: {} ({:?}, {} bytes)",
        path.display(),
        info.format,
        info.kind,
        info.byte_size
    );
    if let (Some(w), Some(h)) = (info.width, info.height) {
        println!("  dimensions: {w}x{h}");
    }
    if !info.layers.is_empty() {
        println!("  layers ({}):", info.layers.len());
        for layer in &info.layers {
            let vis = if layer.visible { "visible" } else { "hidden" };
            println!("    - {} [{}, {vis}]", layer.name, layer.layer_type);
        }
    }
    if !info.colors.is_empty() {
        println!("  colors: {}", info.colors.join(", "));
    }
    if let Some(anim) = &info.animation {
        if let (Some(fps), Some(frames)) = (anim.fps, anim.frames) {
            println!("  animation: {frames} frames @ {fps} fps");
        }
        if !anim.clips.is_empty() {
            println!("  clips: {}", anim.clips.join(", "));
        }
    }
    if let Some(scene) = &info.scene3d {
        println!(
            "  3d scene: {} meshes, {} tris, {} textures, {} animations",
            scene.mesh_count, scene.triangle_count, scene.texture_count, scene.animation_count
        );
        if !scene.nodes.is_empty() {
            println!("  nodes: {}", scene.nodes.join(", "));
        }
        for mat in &scene.materials {
            println!(
                "  material #{}: {} ({})",
                mat.index, mat.name, mat.base_color
            );
        }
    }
    if let Some(v) = &info.video {
        println!(
            "  video: {} container | video={} | audio={}",
            v.container,
            v.video_codec.as_deref().unwrap_or("unknown"),
            v.audio_codec.as_deref().unwrap_or(if v.has_audio { "yes" } else { "none" }),
        );
        if let Some(dur) = v.duration_secs {
            print!("  duration: {dur:.2}s");
            if let Some(fps) = v.fps {
                print!(" | {fps:.2} fps");
            }
            if let Some(kbps) = v.bitrate_kbps {
                print!(" | {kbps} kbps");
            }
            println!();
        }
        if let Some(fs_ok) = v.faststart {
            println!("  web faststart: {fs_ok}");
        }
        if !v.subtitle_tracks.is_empty() {
            println!("  subtitle tracks: {}", v.subtitle_tracks.join(", "));
        }
        let accel = probe_video_accel();
        println!(
            "  host video accel: {} (h264={})",
            accel.backend,
            accel.h264_encoder.as_deref().unwrap_or("pure-rust")
        );
    }
    if let Some(sub) = &info.subtitle {
        println!(
            "  subtitles: {} cues | {:.2}s | {} lines | max {} chars/line | {} overlaps",
            sub.cue_count, sub.duration_secs, sub.line_count, sub.max_line_chars, sub.overlapping_cues
        );
        if !sub.styles.is_empty() {
            println!("  styles: {}", sub.styles.join(", "));
        }
        for cue in sub.preview_cues.iter().take(4) {
            println!(
                "    [{:.2}s -> {:.2}s] {}",
                cue.start_ms as f64 / 1000.0,
                cue.end_ms as f64 / 1000.0,
                cue.text.replace('\n', " / ")
            );
        }
    }
    if let Some(p) = &info.photo {
        let cam = match (&p.make, &p.model) {
            (Some(mk), Some(md)) => format!("{mk} {md}"),
            (None, Some(md)) => md.clone(),
            (Some(mk), None) => mk.clone(),
            (None, None) => "unknown camera".to_owned(),
        };
        println!("  photo: {cam}");
        let mut exif_parts = Vec::new();
        if let Some(fl) = p.focal_length_mm {
            exif_parts.push(format!("{fl:.0}mm"));
        }
        if let Some(fnum) = p.f_number {
            exif_parts.push(format!("f/{fnum:.1}"));
        }
        if let Some(exp) = &p.exposure_time {
            exif_parts.push(exp.clone());
        }
        if let Some(iso) = p.iso {
            exif_parts.push(format!("ISO {iso}"));
        }
        if let Some(ori) = p.orientation {
            exif_parts.push(format!("orientation={ori}"));
        }
        if !exif_parts.is_empty() {
            println!("  exposure: {}", exif_parts.join(" | "));
        }
        if let Some(cs) = &p.color_space {
            print!("  color: {cs}");
            if let Some(icc) = &p.icc_profile {
                print!(" (ICC: {icc})");
            }
            println!();
        } else if let Some(icc) = &p.icc_profile {
            println!("  icc profile: {icc}");
        }
        if p.has_gps {
            match (p.gps_lat, p.gps_lon) {
                (Some(lat), Some(lon)) => println!("  gps: {lat:.5}, {lon:.5} (location tag present)"),
                _ => println!("  gps: present"),
            }
        }
        if p.artist.is_some() || p.copyright.is_some() {
            println!(
                "  rights: artist={} | copyright={}",
                p.artist.as_deref().unwrap_or("-"),
                p.copyright.as_deref().unwrap_or("-")
            );
        }
    }
    if let Some(doc) = &info.document {
        println!(
            "  document: {} page(s) | {} words | {} embedded image(s)",
            doc.page_count, doc.word_count, doc.embedded_images
        );
        if doc.title.is_some() || doc.author.is_some() {
            println!(
                "  meta: title={} | author={}",
                doc.title.as_deref().unwrap_or("-"),
                doc.author.as_deref().unwrap_or("-")
            );
        }
        if let Some(ver) = &doc.pdf_version {
            println!("  pdf version: {ver}");
        }
        if !doc.headings.is_empty() {
            println!("  headings: {}", doc.headings.join(" | "));
        }
    }
    if let Some(data) = &info.data {
        println!(
            "  data: {} row(s) x {} column(s) | sheets: {}",
            data.row_count,
            data.column_count,
            data.sheet_names.join(", ")
        );
        if !data.columns.is_empty() {
            let schema: Vec<String> = data
                .columns
                .iter()
                .take(10)
                .map(|c| format!("{}:{}", c.name, c.data_type))
                .collect();
            println!("  schema: {}", schema.join(", "));
        }
        if !data.pii_columns.is_empty() {
            println!("  PII warning: {}", data.pii_columns.join(", "));
        }
    }
    if let Some(loc) = &info.localization {
        println!(
            "  catalog ({}): {} entry(ies) | locales: {} | missing: {} | dupes: {}",
            loc.kind,
            loc.entry_count,
            loc.locales.join(", "),
            loc.missing_translations,
            loc.duplicate_keys
        );
        if !loc.placeholder_mismatches.is_empty() {
            println!(
                "  placeholder mismatches: {}",
                loc.placeholder_mismatches.join(", ")
            );
        }
        if !loc.secret_keys.is_empty() {
            println!("  secret warning: {}", loc.secret_keys.join(", "));
        }
    }
    if let Some(log) = &info.log {
        println!(
            "  log ({}): {} entry(ies) | errors: {} | warns: {} | PII: {} | services: {}",
            log.log_kind,
            log.entry_count,
            log.error_count,
            log.warn_count,
            log.pii_findings,
            log.services.join(", ")
        );
        if let (Some(p50), Some(p95), Some(p99)) = (log.p50_ms, log.p95_ms, log.p99_ms) {
            println!("  latency: P50 {p50:.1}ms | P95 {p95:.1}ms | P99 {p99:.1}ms");
        }
        if log.trace_count > 0 || log.critical_path_ms.is_some() {
            println!(
                "  traces: {} | critical path: {}",
                log.trace_count,
                log.critical_path_ms
                    .map_or_else(|| "-".to_owned(), |v| format!("{v:.1}ms"))
            );
        }
        if !log.pattern_clusters.is_empty() {
            let top: Vec<String> = log
                .pattern_clusters
                .iter()
                .take(4)
                .map(|(p, c)| format!("[{c}x] {p}"))
                .collect();
            println!("  patterns: {}", top.join(" | "));
        }
    }
    if let Some(sec) = &info.security {
        println!(
            "  security ({}): {} item(s) | private keys: {} | expired: {} | weak: {}",
            sec.sec_kind,
            sec.item_count,
            sec.private_key_count,
            sec.expired_count,
            sec.weak_findings.len()
        );
        if !sec.algorithms.is_empty() {
            println!("  algorithms/licenses: {}", sec.algorithms.join(", "));
        }
        if let Some(chain) = &sec.chain_status {
            println!("  cert chain: {chain}");
        }
        if !sec.sans.is_empty() {
            println!("  SANs: {}", sec.sans.join(", "));
        }
        if !sec.copyleft_findings.is_empty() {
            println!("  copyleft warning: {}", sec.copyleft_findings.join(", "));
        }
    }
    if let Some(net) = &info.network {
        println!(
            "  network ({}): {} record(s) | {} bytes | endpoints: {} | IPs: {} | SYN: {} | insecure: {}",
            net.net_kind,
            net.record_count,
            net.total_bytes,
            net.endpoints.len(),
            net.ip_findings,
            net.tcp_syn_count,
            net.insecure_findings.len()
        );
        if !net.dns_queries.is_empty() {
            println!("  DNS queries: {}", net.dns_queries.join(", "));
        }
    }
    if let Some(dev) = &info.devops {
        println!(
            "  devops ({}): {} item(s) | score: {}/100 | unpinned: {} | secrets: {} | security risks: {}",
            dev.devops_kind,
            dev.item_count,
            dev.compliance_score,
            dev.unpinned_images.len(),
            dev.secret_findings.len(),
            dev.security_findings.len()
        );
        if !dev.dependencies.is_empty() {
            println!("  deps: {}", dev.dependencies.join(" | "));
        }
        if !dev.circular_deps.is_empty() {
            println!("  circular deps: {}", dev.circular_deps.join(" | "));
        }
    }
    if let Some(fin) = &info.finance {
        println!(
            "  finance ({}): {} txn(s) | {} | inflow +{:.2} | outflow -{:.2} | net {:+.2} | pii: {} | unbalanced: {} | dupes: {}",
            fin.fin_kind,
            fin.transaction_count,
            fin.currency,
            fin.total_inflow,
            fin.total_outflow,
            fin.net_cashflow,
            fin.pii_findings.len(),
            fin.unbalanced_count,
            fin.duplicate_count
        );
        if !fin.validation_warnings.is_empty() {
            println!("  warnings: {}", fin.validation_warnings.join(" | "));
        }
        if !fin.anomalies.is_empty() {
            println!("  anomalies: {}", fin.anomalies.join(" | "));
        }
    }
    if let Some(acad) = &info.academic {
        println!(
            "  academic ({}): {} citation(s) | {} author(s) | {} triple(s) | {} node(s) / {} edge(s) ({} components) | dois: {} | drafts: {}",
            acad.acad_kind,
            acad.citation_count,
            acad.unique_authors,
            acad.triple_count,
            acad.node_count,
            acad.edge_count,
            acad.connected_components,
            acad.doi_count,
            acad.draft_markers
        );
        if !acad.validation_warnings.is_empty() {
            println!("  warnings: {}", acad.validation_warnings.join(" | "));
        }
        if !acad.broken_citations.is_empty() {
            println!("  broken citations: {}", acad.broken_citations.join(", "));
        }
    }
    if let Some(ml) = &info.ml {
        println!(
            "  ml ({}): {} tensor(s) | {} params | {:.2} MB VRAM | {} vocab | {} example(s) ({} tok) | {} eval(s) | nan/inf: {} | pii: {}",
            ml.ml_kind,
            ml.tensor_count,
            ml.total_params,
            ml.estimated_vram_mb,
            ml.vocab_size,
            ml.example_count,
            ml.total_tokens,
            ml.eval_task_count,
            ml.nan_inf_count,
            ml.pii_findings.len()
        );
        if !ml.pii_findings.is_empty() {
            println!("  ml pii findings: {}", ml.pii_findings.join(" | "));
        }
    }
    Ok(())
}

fn cmd_init(path: &Path) -> Result<()> {
    let sample = Recipe {
        name: "Export² Starter Pipeline".to_owned(),
        description: Some(
            "Strip guide layers, swap red to brand blue, and export web-ready 2D, Lottie, and 3D assets"
                .to_owned(),
        ),
        vars: std::collections::BTreeMap::new(),
        rules: vec![
            export2_core::Rule {
                name: "Clean SVGs & turn red blue".to_owned(),
                when: export2_core::MatchFilter {
                    glob: Some("*.svg".to_owned()),
                    formats: vec![Format::Svg],
                    ..Default::default()
                },
                ops: vec![
                    Operation::StripLayers {
                        target: LayerTarget::Hidden,
                    },
                    Operation::Recolor {
                        from: Rgba::rgb(255, 0, 0),
                        to: Rgba::rgb(37, 99, 235),
                        tolerance: 0.25,
                        target_name: None,
                    },
                    Operation::Optimize,
                ],
                export: OutputSpec {
                    format: Some(Format::Svg),
                    filename: Some("{stem}.clean.{ext}".to_owned()),
                    subdir: Some("svg".to_owned()),
                    quality: None,
                },
                exports: Vec::new(),
            },
            export2_core::Rule {
                name: "Flatten PSDs to WebP".to_owned(),
                when: export2_core::MatchFilter {
                    glob: Some("*.psd".to_owned()),
                    formats: vec![Format::Psd],
                    ..Default::default()
                },
                ops: vec![
                    Operation::StripLayers {
                        target: LayerTarget::Hidden,
                    },
                    Operation::Resize {
                        width: Some(1600),
                        height: None,
                        mode: ResizeMode::Fit,
                    },
                ],
                export: OutputSpec {
                    format: Some(Format::Webp),
                    filename: Some("{stem}.{ext}".to_owned()),
                    subdir: Some("images".to_owned()),
                    quality: Some(88),
                },
                exports: Vec::new(),
            },
            export2_core::Rule {
                name: "Optimize GLB 3D Assets".to_owned(),
                when: export2_core::MatchFilter {
                    glob: Some("*.glb".to_owned()),
                    formats: vec![Format::Glb],
                    ..Default::default()
                },
                ops: vec![
                    Operation::StripAnimations { pattern: None },
                    Operation::Resize {
                        width: Some(1024),
                        height: Some(1024),
                        mode: ResizeMode::Fit,
                    },
                    Operation::StripMetadata,
                ],
                export: OutputSpec {
                    format: Some(Format::Glb),
                    filename: Some("{stem}.opt.{ext}".to_owned()),
                    subdir: Some("3d".to_owned()),
                    quality: Some(85),
                },
                exports: Vec::new(),
            },
        ],
    };

    let yaml = sample.to_yaml_string()?;
    fs::write(path, yaml).with_context(|| format!("writing {}", path.display()))?;
    println!("Wrote starter recipe to {}", path.display());
    Ok(())
}

fn parse_layer_target(raw: &str) -> LayerTarget {
    match raw.trim().to_ascii_lowercase().as_str() {
        "all" => LayerTarget::All,
        "hidden" => LayerTarget::Hidden,
        _ => LayerTarget::Matching {
            pattern: raw.trim().to_owned(),
        },
    }
}

fn parse_color_pair(raw: &str) -> Result<(Rgba, Rgba)> {
    let Some((from_s, to_s)) = raw.split_once(':').or_else(|| raw.split_once("->")) else {
        bail!(
            "invalid --recolor `{raw}`: expected `from:to` (e.g. `red:blue` or `#ff0000:#0055ff`)"
        );
    };
    let from = from_s
        .trim()
        .parse::<Rgba>()
        .with_context(|| format!("parsing source color `{from_s}`"))?;
    let to = to_s
        .trim()
        .parse::<Rgba>()
        .with_context(|| format!("parsing target color `{to_s}`"))?;
    Ok((from, to))
}
