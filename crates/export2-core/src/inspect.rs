//! Structured inspection metadata returned for every supported asset type.

use serde::{Deserialize, Serialize};

use crate::format::{Format, MediaKind};

/// Summary of an asset's structure (dimensions, layers, colors, 3D scene graph).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssetInspection {
    /// Detected file format.
    pub format: Format,
    /// Broad media category.
    pub kind: MediaKind,
    /// Byte size of the file.
    pub byte_size: usize,
    /// Width in pixels (for raster, PSD, SVG, and Lottie).
    pub width: Option<u32>,
    /// Height in pixels (for raster, PSD, SVG, and Lottie).
    pub height: Option<u32>,
    /// Layers or groups (PSD layers, SVG `<g>` elements, Lottie layers).
    pub layers: Vec<LayerInfo>,
    /// Dominant or explicit hex colors discovered in the asset.
    pub colors: Vec<String>,
    /// Animation metadata (Lottie framerate / frame range, or GLB animation clips).
    pub animation: Option<AnimationInfo>,
    /// 3D scene metadata (GLB / glTF).
    pub scene3d: Option<Scene3dInfo>,
    /// Video container & stream metadata (MP4, MOV, MKV, `WebM`, AVI, Y4M, etc.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<VideoInfo>,
    /// Subtitle / timed-text metadata (SRT, VTT, ASS, SSA, SBV, SUB, LRC, TTML, SCC).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<SubtitleInfo>,
    /// Camera EXIF, GPS, ICC color profile, and XMP photography metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<PhotoInfo>,
    /// Document, presentation, or e-book structure metadata (PDF, DOCX, PPTX, EPUB, Markdown, RTF).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document: Option<DocumentInfo>,
    /// Tabular / structured dataset schema and PII inspection metadata (CSV, TSV, XLSX, JSON, JSONL, YAML, TOML, XML, SQL).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<DataInfo>,
    /// Localization, app config, calendar, or contacts catalog summary (XCSTRINGS, STRINGS, Android XML, ARB, PO, XLIFF, PROPERTIES, INI, ENV, ICS, VCF).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub localization: Option<LocalizationInfo>,
    /// Geospatial vector, GPS track, and cartography metadata (`GeoJSON`, `GeoJSONSeq`, KML, KMZ, GPX, `TopoJSON`, WKT, Polyline, Shapefile).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geo: Option<GeoInfo>,
    /// Scientific, bioinformatics, genomics, and 3D molecular structure metadata (`FASTA`, `FASTQ`, `GenBank`, `GFF3`, `BED`, `BioVCF`, `PDB`, `mmCIF`, `SDF/MOL`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bio: Option<BioInfo>,
    /// 2D CAD, technical drawing, PCB artwork, CNC/laser toolpath, and CAM metadata (`DXF`, `G-Code`, `HP-GL`, `Gerber`, `Excellon`, `KiCad PCB`, `STEP`, `IGES`, `DST`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cad: Option<CadInfo>,
    /// Symbolic music, MIDI, sheet notation, lead sheet, chiptune, and ringtone metadata (`MIDI`, `MusicXML`, `MXL`, `ABC`, `LilyPond`, `ChordPro`, `RTTTL`, `MML`, `Midicsv`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music: Option<MusicInfo>,
    /// Archive, tarball, and software package inspection metadata (`ZIP`, `TAR`, `TAR.GZ`, `GZIP`, `CPIO`, `AR`, `DEB`, `WHL`, `JAR`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive: Option<ArchiveInfo>,
    /// Email, messaging, syndication feed, and web capture inspection metadata (`EML`, `MBOX`, `HAR`, `WARC`, `RSS`, `ATOM`, `JSONFEED`, `OPML`, `MHTML`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web: Option<WebInfo>,
    /// Logs, telemetry, distributed traces, flamegraphs, and metrics inspection metadata (`Syslog`, `CEF`, `LEEF`, `CLF`, `Logfmt`, `OTLP`, `ChromeTrace`, `Folded`, `Prom`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<LogInfo>,
    /// Structural, cryptographic, expiry, and leak audit summary for PKI, keys, tokens, and SBOM files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub security: Option<SecurityInfo>,
    /// Structural, protocol, volume, and security audit summary for packet captures, flows, DNS, and proxy configs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<NetworkInfo>,
    /// Structural, pinning, secret-leak, and hardening summary for `DevOps`, `IaC`, container, and API schema files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub devops: Option<DevopsInfo>,
    /// Cashflow, balance, reconciliation, and PII audit summary for finance, accounting, banking, and filing files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finance: Option<FinanceInfo>,
    /// Citation, manuscript, validation, and knowledge-graph summary for academic and linked-data files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub academic: Option<AcademicInfo>,
    /// AI/ML model weights, tensor metadata, tokenizer, dataset, eval, and adapter summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ml: Option<MlInfo>,
    /// Healthcare, clinical record, biosignal waveform, and medical imaging inspection summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub med: Option<MedInfo>,
    /// Game dev, voxel, mocap, tilemap, sprite, atlas, PBR material, and dialogue inspection summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<GameInfo>,
    /// Automotive, robotics, CAN bus, ROS, GNSS, and `IoT` telemetry inspection summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telemetry: Option<TelemetryInfo>,
    /// Valid target formats this asset can be exported to.
    pub export_targets: Vec<Format>,
}

impl AssetInspection {
    /// Creates a minimal inspection record for `format` and `byte_size`.
    #[must_use]
    pub fn new(format: Format, byte_size: usize) -> Self {
        Self {
            format,
            kind: format.kind(),
            byte_size,
            width: None,
            height: None,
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
            log: None,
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
        }
    }
}

/// Metadata for a single layer or group inside a PSD, SVG, or Lottie file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerInfo {
    /// Human-readable layer name or element ID.
    pub name: String,
    /// Whether the layer is currently visible.
    pub visible: bool,
    /// Format-specific layer kind (e.g. `"pixel"`, `"group"`, `"shape"`, `"solid"`).
    pub layer_type: String,
}

/// Timing and clip summary for animated assets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimationInfo {
    /// Frames per second (Lottie).
    pub fps: Option<f64>,
    /// Total frame count (Lottie).
    pub frames: Option<f64>,
    /// Duration in seconds when known.
    pub duration_secs: Option<f64>,
    /// Named animation clips (GLB/glTF).
    pub clips: Vec<String>,
}

/// Structural summary of a 3D glTF/GLB scene.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scene3dInfo {
    /// Named scene nodes.
    pub nodes: Vec<String>,
    /// Material definitions and base colors.
    pub materials: Vec<MaterialInfo>,
    /// Number of meshes in the document.
    pub mesh_count: usize,
    /// Approximate triangle count across mesh primitives.
    pub triangle_count: usize,
    /// Number of embedded or referenced images.
    pub texture_count: usize,
    /// Number of animation clips.
    pub animation_count: usize,
}

/// Summary of a PBR material inside a 3D asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialInfo {
    /// Material index in the glTF document.
    pub index: usize,
    /// Material name (or `"material_<index>"` when unnamed).
    pub name: String,
    /// sRGB hex representation of `baseColorFactor`.
    pub base_color: String,
    /// Whether the material references a base color texture.
    pub has_texture: bool,
}

/// Container and stream summary for video assets (zero-spawn pure-Rust inspection).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoInfo {
    /// Container format name (e.g. `"mp4"`, `"mkv"`, `"webm"`, `"mov"`, `"y4m"`).
    pub container: String,
    /// Primary video codec identifier when present (e.g. `"h264"`, `"hevc"`, `"av1"`, `"vp9"`, `"mjpeg"`).
    pub video_codec: Option<String>,
    /// Primary audio codec identifier when present (e.g. `"aac"`, `"opus"`, `"mp3"`, `"pcm"`).
    pub audio_codec: Option<String>,
    /// Video frame rate in frames per second.
    pub fps: Option<f64>,
    /// Total video frames when known.
    pub frame_count: Option<u64>,
    /// Total duration in seconds when known.
    pub duration_secs: Option<f64>,
    /// Overall bitrate in kilobits per second.
    pub bitrate_kbps: Option<u32>,
    /// Whether the container includes an audio track.
    pub has_audio: bool,
    /// Embedded subtitle track descriptions (e.g. `"S_TEXT/UTF8"`, `"tx3g"`).
    pub subtitle_tracks: Vec<String>,
    /// Whether `moov` appears before `mdat` for instant web streaming (MP4/MOV/M4V).
    pub faststart: Option<bool>,
    /// Pixel format / chroma subsampling when known (e.g. `"yuv420p"`, `"yuv444p"`).
    pub pixel_format: Option<String>,
}

/// Preview record for a single timed subtitle cue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleCuePreview {
    /// Start timestamp in milliseconds.
    pub start_ms: u64,
    /// End timestamp in milliseconds.
    pub end_ms: u64,
    /// Rendered cue text.
    pub text: String,
}

/// Structural summary of a subtitle or timed-text file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubtitleInfo {
    /// Total number of timed cues.
    pub cue_count: usize,
    /// Total span from `0` to the final cue end time in seconds.
    pub duration_secs: f64,
    /// Total text lines across all cues.
    pub line_count: usize,
    /// Longest single line in characters (broadcast standard is `<= 42`).
    pub max_line_chars: usize,
    /// Number of cues whose start time overlaps the previous cue's end time.
    pub overlapping_cues: usize,
    /// Whether cues contain inline formatting or ASS/VTT styling tags.
    pub has_styling: bool,
    /// Named style definitions found in the document (e.g. ASS styles).
    pub styles: Vec<String>,
    /// First few cues for fast inspection and UI preview.
    pub preview_cues: Vec<SubtitleCuePreview>,
}

/// Camera EXIF, GPS, ICC color profile, and XMP photography metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoInfo {
    /// Camera manufacturer (EXIF `Make`, e.g. `"Canon"`, `"Sony"`, `"Apple"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub make: Option<String>,
    /// Camera model (EXIF `Model`, e.g. `"EOS R5"`, `"iPhone 16 Pro"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Processing software tag (EXIF `Software`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub software: Option<String>,
    /// Capture timestamp (EXIF `DateTimeOriginal` or `DateTime`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date_time: Option<String>,
    /// EXIF Orientation (`1..=8`, where `1` is normal upright).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<u16>,
    /// ISO sensitivity rating.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iso: Option<u32>,
    /// Lens aperture f-number (e.g. `2.8`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub f_number: Option<f64>,
    /// Shutter speed formatted as a human-readable string (e.g. `"1/250s"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposure_time: Option<String>,
    /// Lens focal length in millimeters (e.g. `50.0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focal_length_mm: Option<f64>,
    /// Whether embedded GPS location metadata is present.
    pub has_gps: bool,
    /// Decimal GPS latitude when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gps_lat: Option<f64>,
    /// Decimal GPS longitude when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gps_lon: Option<f64>,
    /// Copyright notice (EXIF `Copyright` or XMP `dc:rights`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copyright: Option<String>,
    /// Photographer / creator name (EXIF `Artist` or XMP `dc:creator`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    /// Color space label (e.g. `"sRGB"`, `"Display P3"`, `"CMYK"`, `"Linear RAW"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_space: Option<String>,
    /// Embedded ICC profile description name when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icc_profile: Option<String>,
    /// Whether an XMP XML metadata packet is embedded.
    pub has_xmp: bool,
}

/// Structural summary for documents, slide decks, and e-books (PDF, DOCX, PPTX, EPUB, Markdown, RTF).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentInfo {
    /// Document title from PDF `/Info`, OOXML `docProps/core.xml`, EPUB OPF, or leading `# ` heading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Document author or creator metadata when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Total pages (PDF), slides (PPTX), chapters (EPUB), or estimated pages (DOCX/MD/RTF).
    pub page_count: usize,
    /// Extracted word count across all readable sections.
    pub word_count: usize,
    /// Number of embedded images discovered inside the document container.
    pub embedded_images: usize,
    /// PDF header version when applicable (e.g. `"1.4"`, `"1.7"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf_version: Option<String>,
    /// Leading headings, slide titles, or chapter titles (up to 12).
    #[serde(default)]
    pub headings: Vec<String>,
    /// Short plain-text excerpt for quick inspection and preview cards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_text: Option<String>,
}

/// Inferred schema metadata for a single column inside a tabular or structured dataset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataColumnInfo {
    /// Column header or field name.
    pub name: String,
    /// Inferred semantic type (`"integer"`, `"number"`, `"boolean"`, `"email"`, `"phone"`, `"ip"`, `"date"`, `"string"`, `"empty"`).
    pub data_type: String,
    /// Count of empty / null cells in this column.
    pub null_count: usize,
    /// First non-empty sample cell value (truncated for display).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<String>,
}

/// Structural summary for spreadsheets and structured data assets (`CSV`, `TSV`, `XLSX`, `JSON`, `JSONL`, `YAML`, `TOML`, `XML`, `SQL`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataInfo {
    /// Total data rows (excluding header row).
    pub row_count: usize,
    /// Total columns / fields.
    pub column_count: usize,
    /// Worksheet names (`XLSX`) or logical table name.
    #[serde(default)]
    pub sheet_names: Vec<String>,
    /// Per-column inferred schema metadata.
    #[serde(default)]
    pub columns: Vec<DataColumnInfo>,
    /// Column names containing detected unmasked PII (emails, phones, SSNs, IPs, secrets).
    #[serde(default)]
    pub pii_columns: Vec<String>,
    /// Up to 5 leading rows for instant inspection and preview.
    #[serde(default)]
    pub preview_rows: Vec<Vec<String>>,
}

/// Preview row for a localization, config, calendar, or contact catalog entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogPreviewRow {
    /// Entry key, UID, or contact display name.
    pub key: String,
    /// Source string, config value, event summary, or primary email/phone.
    pub value: String,
    /// Primary target translation or secondary field (e.g. `dtstart` or `tel`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
    /// Optional INI section, Gettext `msgctxt`, or record type (`VEVENT`/`VCARD`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    /// Optional translator comment, location, or organization note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Structural and audit summary for localization catalogs, app configs, calendars, and contacts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalizationInfo {
    /// Catalog category (`"localization"`, `"config"`, `"calendar"`, or `"contacts"`).
    pub kind: String,
    /// Total number of entries/keys/events/contacts.
    pub entry_count: usize,
    /// Languages or scopes discovered in the catalog.
    #[serde(default)]
    pub locales: Vec<String>,
    /// Count of empty / missing translations across target locales.
    pub missing_translations: usize,
    /// Keys whose translation placeholders (`%s`, `%@`, `{name}`, `{{var}}`) do not match source.
    #[serde(default)]
    pub placeholder_mismatches: Vec<String>,
    /// Count of duplicate keys detected in the source catalog.
    pub duplicate_keys: usize,
    /// Keys carrying detected unmasked secrets (`API_KEY`, `SECRET`, `TOKEN`, `PASSWORD`, credentials).
    #[serde(default)]
    pub secret_keys: Vec<String>,
    /// Up to 12 leading entries for instant inspection and UI preview.
    #[serde(default)]
    pub preview_entries: Vec<CatalogPreviewRow>,
}

/// Preview record for a single geospatial feature inside a map or GPS track.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeoFeaturePreview {
    /// Feature label or fallback index name.
    pub name: String,
    /// Simple Feature geometry type (`Point`, `LineString`, `Polygon`, etc.).
    pub geometry_type: String,
    /// Total coordinate vertices in this feature.
    pub vertex_count: usize,
    /// Geodesic length or perimeter in kilometers.
    pub length_km: f64,
    /// Compact coordinate anchor summary.
    pub summary: String,
}

/// Structural and geodesy summary for geospatial datasets (`GeoJSON`, KML, KMZ, GPX, `TopoJSON`, WKT, Polyline, Shapefile).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeoInfo {
    /// Total number of geographic features.
    pub feature_count: usize,
    /// Total coordinate vertices across all features.
    pub vertex_count: usize,
    /// Distinct geometry types present (`Point`, `LineString`, `Polygon`, etc.).
    #[serde(default)]
    pub geometry_types: Vec<String>,
    /// Bounding box `[min_lon, min_lat, max_lon, max_lat]` in WGS84 degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bbox: Option<[f64; 4]>,
    /// Whether any coordinate carries 3D elevation/altitude values.
    pub has_elevation: bool,
    /// Minimum elevation in meters when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_elevation_m: Option<f64>,
    /// Maximum elevation in meters when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_elevation_m: Option<f64>,
    /// Total geodesic line/track/perimeter length in kilometers (Haversine WGS84).
    pub total_length_km: f64,
    /// Total polygon surface area in square kilometers.
    pub total_area_km2: f64,
    /// Count of out-of-range WGS84 coordinates, non-finite values, or unclosed polygon rings.
    pub invalid_coord_count: usize,
    /// Maximum fractional decimal precision detected in coordinates.
    pub max_precision_decimals: usize,
    /// Discovered attribute/property keys across features.
    #[serde(default)]
    pub property_keys: Vec<String>,
    /// Up to 12 leading features for instant inspection and UI preview.
    #[serde(default)]
    pub preview_features: Vec<GeoFeaturePreview>,
}

/// Preview record for a single sequence, genomic annotation, variant, or molecular entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BioRecordPreview {
    /// Sequence accession, contig/gene ID, variant ID, or molecule title.
    pub id: String,
    /// Human-readable description, feature type, allele change, or chemical formula.
    pub label: String,
    /// Length in bases/residues, genomic span, or atom count.
    pub length: usize,
    /// Secondary scientific metric (e.g. `"GC 54.2%"`, `"Q36.4"`, `"PASS"`, `"194.2 Da"`).
    pub metric: String,
}

/// Structural and quantitative summary for scientific, bioinformatics, genomics, and molecular assets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BioInfo {
    /// Scientific subdomain (`"sequence"`, `"genomics"`, `"variant"`, or `"structure"`).
    pub domain: String,
    /// Detected molecule or record class (`"dna"`, `"rna"`, `"protein"`, `"genomic"`, `"variant"`, `"small-molecule"`, `"macromolecule"`).
    pub molecule_type: String,
    /// Total sequences, reads, genomic features, variants, or molecules.
    pub record_count: usize,
    /// Total bases, amino acid residues, or genomic span bp across records.
    pub total_bp_or_aa: usize,
    /// Aggregate GC content percentage (`0.0..=100.0`) for DNA/RNA sequences.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gc_content_pct: Option<f64>,
    /// Mean Phred quality score (`FASTQ`) or mean QUAL (`BioVCF`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean_phred_quality: Option<f64>,
    /// Percentage of ambiguous (`N` / `X`) residues across sequence records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ambiguous_pct: Option<f64>,
    /// Total atoms (`PDB` / `mmCIF` / `SDF`).
    pub atom_count: usize,
    /// Total covalent bonds (`SDF` explicit or `PDB`/`mmCIF` inferred/CONECT).
    pub bond_count: usize,
    /// Total polymeric residues (`PDB` / `mmCIF`).
    pub residue_count: usize,
    /// Polymer chain identifiers (`["A", "B"]`) or chromosome/contig names.
    #[serde(default)]
    pub chains: Vec<String>,
    /// Distinct chemical element symbols (`["C", "H", "N", "O"]`).
    #[serde(default)]
    pub elements: Vec<String>,
    /// Hill-system molecular formula (e.g. `"C8H10N4O2"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub molecular_formula: Option<String>,
    /// Approximate molecular weight in Daltons (`g/mol`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub molecular_weight_da: Option<f64>,
    /// Whether `PDB`/`mmCIF` contains solvent water (`HOH`) or non-polymer `HETATM` ligands.
    pub has_water_or_hetatm: bool,
    /// Estimated DNA oligonucleotide melting temperature (`Tm`) in Celsius when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub melting_temp_c: Option<f64>,
    /// Topological ring count (Euler cyclomatic number `E - V + C`) for molecular graphs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring_count: Option<usize>,
    /// Ramachandran backbone secondary-structure summary (`alpha`/`beta`/`coil`) for polypeptide chains.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_structure_summary: Option<String>,
    /// Up to 12 leading records for instant inspection and UI preview.
    #[serde(default)]
    pub preview_records: Vec<BioRecordPreview>,
}

/// Preview summary for a single layer or tool inside a 2D CAD, PCB, or CAM file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CadLayerPreview {
    /// Layer name, pen/tool ID, or PCB layer (`"0"`, `"F.Cu"`, `"Edge.Cuts"`, `"T01"`).
    pub name: String,
    /// Number of geometric entities, pads, drills, or stitches on this layer.
    pub entity_count: usize,
    /// Total cut, trace, or stitch length in millimeters.
    pub cut_length_mm: f64,
    /// Secondary manufacturing metric (e.g. `"0.80mm drill"`, `"0.25mm trace"`, `"1280 stitches"`).
    pub metric: String,
}

/// Structural, DRC, and toolpath summary for 2D CAD, PCB, CNC, plotter, and stitch CAM assets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CadInfo {
    /// CAD/CAM subdomain (`"drawing"`, `"toolpath"`, `"pcb"`, `"drill"`, `"embroidery"`, `"step"`, `"iges"`).
    pub cad_kind: String,
    /// Original drawing or machine units (`"mm"` or `"in"`).
    pub units: String,
    /// Total geometric entities (lines, polylines, circles, arcs, pads, drills, text).
    pub entity_count: usize,
    /// Number of distinct layers or thread colors.
    pub layer_count: usize,
    /// Discovered layer names (up to 32).
    #[serde(default)]
    pub layers: Vec<String>,
    /// Number of distinct tools, apertures, pens, or thread colors.
    pub tool_count: usize,
    /// Number of drill hits or routed slots (`Excellon`, `KiCad PCB`, `DXF`).
    pub drill_count: usize,
    /// Number of flashed SMD/THT PCB pads (`Gerber`, `KiCad PCB`).
    pub pad_count: usize,
    /// Number of rapid air-travel / pen-up / jump moves.
    pub rapid_move_count: usize,
    /// Overall workpiece width in millimeters (`max_x - min_x`).
    pub width_mm: f64,
    /// Overall workpiece height in millimeters (`max_y - min_y`).
    pub height_mm: f64,
    /// Minimum Z depth in millimeters when 2.5D/3D coordinates are present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_z_mm: Option<f64>,
    /// Maximum Z height in millimeters when 2.5D/3D coordinates are present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_z_mm: Option<f64>,
    /// Bounding box `[min_x, min_y, max_x, max_y]` in millimeters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bbox: Option<[f64; 4]>,
    /// Total cutting, drawing, copper trace, or stitch length in millimeters.
    pub cut_length_mm: f64,
    /// Total rapid air-travel, pen-up, or jump length in millimeters.
    pub rapid_length_mm: f64,
    /// Estimated CNC/plotter/drill/stitch machining time in seconds.
    pub estimated_time_secs: f64,
    /// Smallest trace width, aperture, or drill diameter in millimeters (for DRC checks).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_feature_mm: Option<f64>,
    /// Count of open (unclosed) polylines or contours.
    pub open_contour_count: usize,
    /// Up to 12 leading layer/tool summaries for instant inspection and UI preview.
    #[serde(default)]
    pub preview_layers: Vec<CadLayerPreview>,
}

/// Preview summary for a single instrument track or voice inside a music score or MIDI file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MusicTrackPreview {
    /// Track or part name (e.g. `"Piano"`, `"Lead Synth"`, `"Drums"`).
    pub name: String,
    /// MIDI channel (`0..=15`, where `9` is General MIDI percussion).
    pub channel: u8,
    /// General MIDI program number (`0..=127`).
    pub program: u8,
    /// Human-readable General MIDI instrument label.
    pub instrument: String,
    /// Total notes on this track.
    pub note_count: usize,
    /// Note pitch range formatted as `"C4-G5"` or `"empty"`.
    pub pitch_range: String,
}

/// Structural, harmonic, and performance summary for symbolic music, MIDI, and notation assets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MusicInfo {
    /// Music subdomain (`"midi"`, `"score"`, `"lead-sheet"`, `"chiptune"`, `"ringtone"`, `"event-log"`).
    pub music_kind: String,
    /// Song or movement title when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Composer or artist name when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composer: Option<String>,
    /// Number of instrument tracks / parts.
    pub track_count: usize,
    /// Total note events across all tracks.
    pub note_count: usize,
    /// Total playback duration in seconds integrated across the tempo map.
    pub duration_secs: f64,
    /// Initial or primary tempo in beats per minute (BPM).
    pub tempo_bpm: f64,
    /// Primary time signature (e.g. `"4/4"`, `"3/4"`, `"6/8"`).
    pub time_signature: String,
    /// Primary key signature (e.g. `"C major"`, `"A minor"`, `"G major"`).
    pub key_signature: String,
    /// Pulses (ticks) per quarter note (PPQ).
    pub ppq: u16,
    /// Lowest MIDI pitch (`0..=127`) across all tracks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_pitch: Option<u8>,
    /// Highest MIDI pitch (`0..=127`) across all tracks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_pitch: Option<u8>,
    /// Human-readable overall pitch span (e.g. `"C3-C6"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_range: Option<String>,
    /// Peak simultaneous sounding notes across all tracks.
    pub max_polyphony: usize,
    /// Whether synchronized lyrics or vocal text are present.
    pub has_lyrics: bool,
    /// Count of lyric syllables or timed lyric lines.
    pub lyric_count: usize,
    /// Count of explicit chord annotations (`ChordPro`, `ABC`, `MusicXML`).
    pub chord_count: usize,
    /// Explicit or automatically inferred per-measure chord progression (up to 16 symbols).
    #[serde(default)]
    pub detected_chords: Vec<String>,
    /// Up to 16 leading tracks for instant inspection and UI preview.
    #[serde(default)]
    pub preview_tracks: Vec<MusicTrackPreview>,
}

/// Preview metadata for a single file entry inside an archive or software package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveEntryPreview {
    /// Entry path inside the container.
    pub path: String,
    /// Uncompressed file size in bytes.
    pub size: u64,
    /// Short lowercase hex SHA-256 prefix (16 hex characters).
    pub sha256: String,
    /// Octal POSIX permission string (e.g. `"0644"`, `"0755"`).
    pub mode: String,
    /// Whether this entry is a directory.
    pub is_dir: bool,
    /// Lowercase file extension or `"file"` when absent.
    pub ext: String,
}

/// Structural, security, and package summary for archives and software package containers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArchiveInfo {
    /// Container extension label (`"zip"`, `"tar"`, `"tar.gz"`, `"gz"`, `"cpio"`, `"ar"`, `"deb"`, `"whl"`, `"jar"`).
    pub container_format: String,
    /// Number of file entries inside the archive.
    pub entry_count: usize,
    /// Number of directory entries inside the archive.
    pub dir_count: usize,
    /// Total uncompressed bytes across all file entries.
    pub uncompressed_bytes: u64,
    /// Input container size in bytes.
    pub compressed_bytes: u64,
    /// Compression ratio (`compressed_bytes / uncompressed_bytes`, or `1.0` if empty).
    pub compression_ratio: f64,
    /// Decompression expansion ratio (`uncompressed_bytes / compressed_bytes`, useful for zip-bomb detection).
    #[serde(default)]
    pub expansion_ratio: f64,
    /// Number of file entries with POSIX execute permission bits (`mode & 0o111 != 0`).
    #[serde(default)]
    pub executable_count: usize,
    /// Count of files sharing byte-identical SHA-256 content with an earlier entry.
    pub duplicate_count: usize,
    /// Paths containing traversal (`..`), absolute roots, drive letters, backslashes, or symlinks.
    #[serde(default)]
    pub unsafe_paths: Vec<String>,
    /// OS metadata junk entries (`.DS_Store`, `__MACOSX/`, `Thumbs.db`, `._*`).
    #[serde(default)]
    pub junk_files: Vec<String>,
    /// Software package name when present (DEB `Package`, WHL `Name`, JAR `Implementation-Title`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_name: Option<String>,
    /// Software package version when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_version: Option<String>,
    /// Additional package metadata key-value attributes.
    #[serde(default)]
    pub package_meta: Vec<(String, String)>,
    /// Deterministic Merkle-style SHA-256 over sorted `(normalized_path, size, sha256)` entries.
    pub root_sha256: String,
    /// Up to 64 leading file entries for instant inspection and UI preview.
    #[serde(default)]
    pub entries: Vec<ArchiveEntryPreview>,
}

/// Preview record for an email message, HTTP request/response, feed article, or OPML subscription.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WebItemPreview {
    /// Subject line, article title, outline label, or HTTP request summary.
    pub title: String,
    /// Sender, author, or target host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_or_host: Option<String>,
    /// Timestamp string when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// HTTP status code when applicable (HAR/WARC).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// Latency in milliseconds when applicable (HAR).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    /// Body + attachment byte count.
    pub size_bytes: u64,
    /// Embedded MIME attachment count.
    pub attachments: usize,
}

/// Structural, latency, and privacy summary for email, syndication feed, and web capture assets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WebInfo {
    /// Subdomain kind (`"mail"`, `"capture"`, `"feed"`, `"outline"`).
    pub web_kind: String,
    /// Feed, mailbox, capture, or outline title when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Number of messages, HTTP entries, feed items, or OPML subscriptions.
    pub item_count: usize,
    /// Total MIME attachments / embedded subresources across all items.
    pub attachment_count: usize,
    /// Combined body + attachment size in bytes.
    pub total_body_bytes: u64,
    /// Total request duration in milliseconds (HAR captures).
    pub total_duration_ms: f64,
    /// Count of HTTP `>= 400` error responses (HAR/WARC).
    pub error_status_count: usize,
    /// Count of detected unredacted PII occurrences (emails, bearer/API tokens, cookies, `IPv4s`).
    pub pii_findings: usize,
    /// Count of detected tracking headers or `utm_*`/`fbclid`/`gclid` URL parameters.
    pub tracking_findings: usize,
    /// Email authentication audit status (`"pass"`, `"warn"`, `"fail"`) derived from `Authentication-Results`, `Received-SPF`, and `DKIM-Signature`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_status: Option<String>,
    /// Median (P50) HTTP request latency in milliseconds when timing data is present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p50_ms: Option<f64>,
    /// 95th percentile (P95) HTTP request latency in milliseconds when timing data is present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p95_ms: Option<f64>,
    /// 99th percentile (P99) HTTP request latency in milliseconds when timing data is present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p99_ms: Option<f64>,
    /// Up to 16 unique domains discovered across URLs and sender addresses.
    #[serde(default)]
    pub domains: Vec<String>,
    /// Up to 24 leading item summaries for instant inspection and UI preview.
    #[serde(default)]
    pub preview_items: Vec<WebItemPreview>,
}

/// Preview record for a single log line, security event, trace span, flamegraph stack, or metric sample.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogEntryPreview {
    /// Timestamp string when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
    /// Normalized severity level (`TRACE`, `DEBUG`, `INFO`, `WARN`, `ERROR`, `FATAL`).
    pub severity: String,
    /// Service, application, host, or stack root name.
    pub service: String,
    /// Message text, span name, collapsed stack, or metric summary.
    pub message: String,
    /// HTTP status code when present (`CLF`, `OTLP`, `Logfmt`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// Span duration or latency in milliseconds when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    /// Numeric sample count, byte count, or Prometheus metric value when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
}

/// Structural, severity, latency, and privacy summary for log, trace, flamegraph, and metric files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogInfo {
    /// Subdomain kind (`"logs"`, `"access"`, `"trace"`, `"flamegraph"`, `"metrics"`).
    pub log_kind: String,
    /// Total number of parsed entries, spans, stacks, or metric samples.
    pub entry_count: usize,
    /// Count of `ERROR` and `FATAL` entries.
    pub error_count: usize,
    /// Count of `WARN` entries.
    pub warn_count: usize,
    /// Count of detected unredacted PII occurrences (emails, secret tokens, `IPv4s`).
    pub pii_findings: usize,
    /// Combined duration in milliseconds across timed spans/requests.
    pub total_duration_ms: f64,
    /// Median (P50) duration in milliseconds when timing data is present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p50_ms: Option<f64>,
    /// 95th percentile (P95) duration in milliseconds when timing data is present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p95_ms: Option<f64>,
    /// 99th percentile (P99) duration in milliseconds when timing data is present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p99_ms: Option<f64>,
    /// Up to 16 unique services, apps, or flamegraph roots.
    #[serde(default)]
    pub services: Vec<String>,
    /// Severity frequency histogram (`(level, count)` pairs).
    #[serde(default)]
    pub severities: Vec<(String, usize)>,
    /// Distinct distributed trace IDs discovered (`OTLP`, `Logfmt`, spans).
    #[serde(default)]
    pub trace_count: usize,
    /// Critical path or trace wall-clock span duration in milliseconds when trace timing is present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub critical_path_ms: Option<f64>,
    /// Top recurring normalized log message templates (`(template, count)` pairs).
    #[serde(default)]
    pub pattern_clusters: Vec<(String, usize)>,
    /// Prometheus / `OpenMetrics` metric type breakdown (`(type, count)` pairs).
    #[serde(default)]
    pub metric_types: Vec<(String, usize)>,
    /// Up to 24 leading entries for instant inspection and UI preview.
    #[serde(default)]
    pub preview_entries: Vec<LogEntryPreview>,
}

/// Preview record for a certificate, cryptographic key, JWT, PGP block, or SBOM component.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecurityItemPreview {
    /// Subject DN, key ID (`kid`), SSH comment, JWT subject/issuer, or SBOM package name.
    pub name: String,
    /// Item classification (`"certificate"`, `"csr"`, `"public-key"`, `"private-key"`, `"jwt"`, `"pgp"`, `"component"`).
    pub item_kind: String,
    /// Key or signature algorithm (`RSA-2048`, `Ed25519`, `ECDSA-P256`, `RS256`, `none`, or SBOM license).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub algorithm: Option<String>,
    /// SHA-256 fingerprint or PURL identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// Expiration timestamp (`notAfter` / `exp`) in ISO-8601 when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    /// Whether this item is expired relative to the audit reference clock.
    pub expired: bool,
    /// Whether this item exposes secret/private key material.
    pub is_private: bool,
}

/// Structural, cryptographic, expiry, and leak audit summary for PKI, keys, tokens, and SBOM files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecurityInfo {
    /// Subdomain kind (`"pki"`, `"keys"`, `"token"`, `"pgp"`, `"sbom"`).
    pub sec_kind: String,
    /// Total certificates, keys, tokens, PGP blocks, or SBOM components.
    pub item_count: usize,
    /// Number of exposed private/secret key blocks or private JWK fields detected.
    pub private_key_count: usize,
    /// Number of expired certificates or JWTs detected.
    pub expired_count: usize,
    /// Weak cryptographic algorithm or security findings (e.g. `alg=none`, `MD5`, `SHA1`, `RSA<2048`).
    #[serde(default)]
    pub weak_findings: Vec<String>,
    /// Unique algorithms or SPDX licenses discovered (up to 16).
    #[serde(default)]
    pub algorithms: Vec<String>,
    /// X.509 certificate chain validation status (`"valid"`, `"self-signed"`, or `"broken"` when certs are present).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chain_status: Option<String>,
    /// Subject Alternative Name (SAN) DNS names and IP addresses extracted from X.509 extensions (up to 16).
    #[serde(default)]
    pub sans: Vec<String>,
    /// SPDX license distribution across SBOM components (`(license, count)` pairs).
    #[serde(default)]
    pub license_counts: Vec<(String, usize)>,
    /// SBOM components carrying strong copyleft licenses (`GPL`, `AGPL`, `SSPL`, `EUPL`, `CPAL`).
    #[serde(default)]
    pub copyleft_findings: Vec<String>,
    /// Up to 24 leading item summaries for instant inspection and UI preview.
    #[serde(default)]
    pub preview_items: Vec<SecurityItemPreview>,
}

/// Preview record for a packet, flow, DNS record, host entry, firewall rule, or proxy route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetworkRecordPreview {
    /// Timestamp string when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
    /// Protocol or record type (`TCP`, `UDP`, `ICMP`, `A`, `AAAA`, `MX`, `TXT`, `ACCEPT`, `DROP`, `HTTP`).
    pub protocol: String,
    /// Source IP, hostname, DNS owner, or frontend/server name.
    pub src: String,
    /// Destination IP, target host/IP, or backend upstream.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dst: Option<String>,
    /// Destination or bound port when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// Packet/flow byte length or DNS TTL when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    /// Human-readable rule, route, or packet summary.
    pub summary: String,
}

/// Structural, protocol, volume, and security audit summary for packet captures, flows, DNS, and proxy configs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetworkInfo {
    /// Subdomain kind (`"capture"`, `"flow"`, `"dns"`, `"firewall"`, `"proxy"`).
    pub net_kind: String,
    /// Total packets, flows, DNS records, host entries, firewall rules, or proxy routes.
    pub record_count: usize,
    /// Total bytes observed across packets or flows.
    pub total_bytes: u64,
    /// Unique endpoints, hosts, or domains discovered (up to 16).
    #[serde(default)]
    pub endpoints: Vec<String>,
    /// Protocol / record-type frequency histogram (`(proto, count)` pairs).
    #[serde(default)]
    pub protocols: Vec<(String, usize)>,
    /// Count of detected unmasked `IPv4` addresses across records.
    pub ip_findings: usize,
    /// Insecure cleartext ports or permissive rules detected (e.g. port 21/23/80 or `0.0.0.0`).
    #[serde(default)]
    pub insecure_findings: Vec<String>,
    /// Unique DNS query hostnames dissected from `UDP/53` packets or DNS zone records (up to 16).
    #[serde(default)]
    pub dns_queries: Vec<String>,
    /// Top source endpoints ranked by total bytes transferred (`(endpoint, bytes)` pairs, up to 8).
    #[serde(default)]
    pub top_talkers: Vec<(String, u64)>,
    /// Number of TCP `SYN` packets observed in packet captures (useful for scan/SYN-flood auditing).
    #[serde(default)]
    pub tcp_syn_count: usize,
    /// Up to 24 leading record summaries for instant inspection and UI preview.
    #[serde(default)]
    pub preview_records: Vec<NetworkRecordPreview>,
}

/// Preview record for a container stage, Compose service, `K8s` workload, Terraform block, API endpoint, or CI job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevopsItemPreview {
    /// Stage alias, service/workload/resource/type/message/job name, or HTTP route.
    pub name: String,
    /// Item classification (`"stage"`, `"service"`, `"Deployment"`, `"resource"`, `"endpoint"`, `"type"`, `"message"`, `"job"`, `"chart"`).
    pub item_kind: String,
    /// Container image, resource type, HTTP method, runner, or schema kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_or_type: Option<String>,
    /// Secondary detail (exposed ports or field count).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Highest severity risk tag when present (`"secret"`, `"privileged"`, `"unpinned"`, `"root"`, `"no-limits"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<String>,
}

/// Structural, version-pinning, secret-leak, and security hardening summary for `DevOps`, `IaC`, and API schema files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevopsInfo {
    /// Subdomain kind (`"container"`, `"k8s"`, `"iac"`, `"api"`, `"ci"`, `"helm"`).
    pub devops_kind: String,
    /// Total stages, services, manifests, resources, endpoints, schema types, messages, jobs, or charts.
    pub item_count: usize,
    /// Unpinned `:latest` / tagless container images or `@main`/`@master` CI action references.
    #[serde(default)]
    pub unpinned_images: Vec<String>,
    /// Hardcoded credential or token findings (`PASSWORD`, `SECRET`, `API_KEY`, `TOKEN`, `sk_live_`, `ghp_`).
    #[serde(default)]
    pub secret_findings: Vec<String>,
    /// Security hardening findings (`root` user, `privileged: true`, `0.0.0.0/0`, missing limits, `write-all`).
    #[serde(default)]
    pub security_findings: Vec<String>,
    /// Service, stage, or job dependency edges (`a -> b`, up to 16).
    #[serde(default)]
    pub dependencies: Vec<String>,
    /// Circular dependency chains detected across stages, services, resources, jobs, or schemas (up to 8).
    #[serde(default)]
    pub circular_deps: Vec<String>,
    /// Overall hardening and supply-chain compliance score (`0..=100`, `100` = fully hardened with zero findings).
    #[serde(default)]
    pub compliance_score: u8,
    /// Up to 24 leading item summaries for instant inspection and UI preview.
    #[serde(default)]
    pub preview_items: Vec<DevopsItemPreview>,
}

/// Preview record for a single bank transaction, payment instruction, ledger entry, or XBRL fact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinanceTxnPreview {
    /// Posting or execution date (`YYYY-MM-DD`).
    pub date: String,
    /// Payee, merchant, beneficiary, or XBRL concept name.
    pub payee: String,
    /// Signed transaction amount (positive = inflow/credit, negative = outflow/debit).
    pub amount: f64,
    /// ISO 4217 currency code (`USD`, `EUR`, `GBP`, etc.).
    pub currency: String,
    /// Assigned accounting category (`Expenses:Cloud`, `Income:Revenue`, etc.).
    pub category: String,
    /// Whether this transaction's double-entry postings balance to zero.
    pub balanced: bool,
}

/// Cashflow, reconciliation, duplicate, and PII audit summary for finance, banking, and accounting files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinanceInfo {
    /// Subdomain kind (`"statement"`, `"payment"`, `"ledger"`, `"filing"`).
    pub fin_kind: String,
    /// Primary ISO 4217 currency code (`USD`, `EUR`, `GBP`, etc.).
    pub currency: String,
    /// Total transactions, payment instructions, ledger entries, or XBRL facts.
    pub transaction_count: usize,
    /// Sum of all positive credit/inflow entries.
    pub total_inflow: f64,
    /// Sum of absolute values of all negative debit/outflow entries.
    pub total_outflow: f64,
    /// Net cashflow (`total_inflow - total_outflow`).
    pub net_cashflow: f64,
    /// Opening statement balance when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_balance: Option<f64>,
    /// Closing statement balance when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closing_balance: Option<f64>,
    /// Count of unbalanced double-entry transactions or statement balance mismatches.
    pub unbalanced_count: usize,
    /// Count of duplicate transactions sharing `FITID` or `(date, amount, payee)`.
    pub duplicate_count: usize,
    /// Unmasked IBAN, account/routing number, PAN, or SSN PII findings (up to 16).
    #[serde(default)]
    pub pii_findings: Vec<String>,
    /// Checksum or format validation warnings (invalid ISO 13616 IBAN MOD-97, invalid US ABA routing check digit, or bad dates, up to 16).
    #[serde(default)]
    pub validation_warnings: Vec<String>,
    /// Statistical outlier or burst anomalies detected across transaction amounts and dates (up to 12).
    #[serde(default)]
    pub anomalies: Vec<String>,
    /// Top categories ranked by absolute cashflow (`(category, net_amount)` pairs, up to 12).
    #[serde(default)]
    pub categories: Vec<(String, f64)>,
    /// Up to 24 leading transactions for instant inspection and UI preview.
    #[serde(default)]
    pub preview_txns: Vec<FinanceTxnPreview>,
}

/// Preview record for a single academic citation or RDF triple.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcademicItemPreview {
    /// Citation key or RDF subject.
    pub key: String,
    /// Entry type (`article`, `inproceedings`, `book`) or RDF predicate.
    pub entry_type: String,
    /// Title or RDF object preview.
    pub title: String,
    /// Primary author (when present).
    pub authors: String,
    /// Publication year (when present).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    /// DOI identifier (when present).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doi: Option<String>,
}

/// Bibliography, manuscript, identifier validation, and knowledge-graph summary for academic files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcademicInfo {
    /// Subdomain format label (`"BibTeX"`, `"RIS"`, `"CSL-JSON"`, `"EndNote"`, `"LaTeX"`, `"Org-mode"`, `"RDF Turtle"`, `"JSON-LD"`, `"GraphML"`).
    pub acad_kind: String,
    /// Document or collection title when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Total citation / bibliography entries.
    pub citation_count: usize,
    /// Count of distinct authors across citations and manuscript metadata.
    pub unique_authors: usize,
    /// Manuscript section count (`LaTeX` / `Org-mode`).
    pub section_count: usize,
    /// RDF triple count.
    pub triple_count: usize,
    /// Knowledge-graph node count.
    pub node_count: usize,
    /// Knowledge-graph edge count.
    pub edge_count: usize,
    /// Earliest publication year found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year_min: Option<i32>,
    /// Latest publication year found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year_max: Option<i32>,
    /// Citations carrying a DOI.
    pub doi_count: usize,
    /// Citations missing a DOI.
    pub missing_doi_count: usize,
    /// Citation keys referenced in manuscript text (`\cite{...}` / `[cite:@...]`) without a matching bibliography entry.
    #[serde(default)]
    pub broken_citations: Vec<String>,
    /// Count of draft markers (`\todo`, `\fixme`, `\draft`, `TODO`/`COMMENT` headings).
    pub draft_markers: usize,
    /// Count of source comments (`%` / `#`).
    pub comments_count: usize,
    /// Identifier checksum warnings (invalid DOI syntax, ORCID MOD 11-2, ISBN-10/13, or ISSN).
    #[serde(default)]
    pub validation_warnings: Vec<String>,
    /// Distinct citation entry types present.
    #[serde(default)]
    pub entry_types: Vec<String>,
    /// Count of undirected connected components across the citation / knowledge graph.
    #[serde(default)]
    pub connected_components: usize,
    /// Top-degree hub nodes (`(label, degree)` pairs, up to 6, sorted descending).
    #[serde(default)]
    pub top_hubs: Vec<(String, usize)>,
    /// Up to 24 leading citations or RDF triples for instant inspection.
    #[serde(default)]
    pub preview_items: Vec<AcademicItemPreview>,
}

/// Preview record for a single tensor, graph op, dataset example, eval task, or tokenizer token.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MlItemPreview {
    /// Tensor name, graph op name, token text, example role/snippet, or eval task name.
    pub name: String,
    /// Item kind (`"tensor"`, `"op"`, `"token"`, `"example"`, `"eval"`, `"module"`).
    pub kind: String,
    /// Shape/dtype, op inputs, role/tokens, or metric summary.
    pub detail: String,
    /// Primary numeric value (parameter count, score, token count, or rank).
    pub value: f64,
}

/// Structural, parameter, VRAM, safety, PII, and evaluation summary for AI/ML artifacts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MlInfo {
    /// Subdomain format label (`"GGUF"`, `"Safetensors"`, `"ONNX"`, `"NumPy"`, `"HF Tokenizer"`, `"Chat/SFT JSONL"`, `"Model Card"`, `"Eval Report"`, `"PEFT/LoRA Config"`).
    pub ml_kind: String,
    /// Model, dataset, or adapter name when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_name: Option<String>,
    /// Architecture family (e.g. `"llama"`, `"qwen2"`, `"mistral"`, `"lora"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub architecture: Option<String>,
    /// Declared context window length when present in model metadata (e.g. GGUF `*.context_length`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_length: Option<u64>,
    /// Transformer block / hidden layer count when present in model metadata (e.g. GGUF `*.block_count`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_count: Option<u32>,
    /// Declared license string when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// Detected chat/fine-tuning schema (`"openai"`, `"sharegpt"`, `"alpaca"`, `"dpo"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_schema: Option<String>,
    /// Number of tensors or weight arrays.
    pub tensor_count: usize,
    /// Total parameter count across tensors.
    pub total_params: u64,
    /// Estimated inference VRAM footprint in megabytes (weights + ~15% KV/activation overhead).
    pub estimated_vram_mb: f64,
    /// Distinct tensor data types present (`F32`, `F16`, `BF16`, `Q4_K`, `Q8_0`, etc.).
    #[serde(default)]
    pub dtypes: Vec<String>,
    /// Computation graph operator count (`ONNX`).
    pub graph_op_count: usize,
    /// Vocabulary size (`HF Tokenizer` / `GGUF`).
    pub vocab_size: usize,
    /// BPE merge rule count (`HF Tokenizer`).
    pub merge_count: usize,
    /// Training / SFT / DPO example count (`Chat/SFT JSONL`).
    pub example_count: usize,
    /// Approximate total token count across examples.
    pub total_tokens: usize,
    /// Benchmark evaluation task count (`ML Eval`).
    pub eval_task_count: usize,
    /// Mean evaluation score across benchmark tasks when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean_eval_score: Option<f64>,
    /// Count of non-finite (`NaN` / `Inf`) weight values detected.
    pub nan_inf_count: usize,
    /// Whether unsafe pickle/code-execution opcodes or signatures were detected.
    pub unsafe_pickle_detected: bool,
    /// Unredacted PII or secret findings detected across dataset examples or metadata (up to 16).
    #[serde(default)]
    pub pii_findings: Vec<String>,
    /// Up to 24 leading tensors, ops, examples, tokens, or eval tasks for instant preview.
    #[serde(default)]
    pub preview_items: Vec<MlItemPreview>,
}

/// Preview record for a single clinical observation, biosignal channel, or medical imaging slice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MedItemPreview {
    /// Observation display name, channel label, or imaging modality.
    pub name: String,
    /// Item kind (`"laboratory"`, `"abnormal"`, `"diagnosis"`, `"channel"`, `"image"`).
    pub kind: String,
    /// Value with unit, sampling rate, or image dimensions.
    pub detail: String,
    /// Primary numeric value (observation value, sample rate, or pixel count).
    pub value: f64,
}

/// Structural clinical, biosignal, neuroimaging, and HIPAA Safe Harbor PHI audit summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MedInfo {
    /// Subdomain format label (`"DICOM"`, `"HL7 v2"`, `"FHIR R4 JSON"`, `"FHIR R4 NDJSON"`, `"C-CDA XML"`, `"EDF/EDF+"`, `"NIfTI-1"`, `"WFDB ECG"`, `"ASTM E1394"`).
    pub med_kind: String,
    /// Imaging or physiological modality (`"CT"`, `"MR"`, `"CR"`, `"EEG"`, `"ECG"`, `"OT"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modality: Option<String>,
    /// Number of patient records present.
    pub patient_count: usize,
    /// Number of clinical observations, lab results, or diagnoses.
    pub observation_count: usize,
    /// Number of observations flagged abnormal or critical.
    pub abnormal_count: usize,
    /// Number of physiological signal channels (`EDF`, `WFDB`).
    pub channel_count: usize,
    /// Primary channel sampling rate in Hz when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_rate_hz: Option<f64>,
    /// Total signal recording duration in seconds when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<f64>,
    /// Image or neuroimaging volume dimensions (`[cols, rows, slices, ...]`).
    #[serde(default)]
    pub volume_dims: Vec<u32>,
    /// Voxel or pixel spacing in millimeters when present.
    #[serde(default)]
    pub voxel_spacing_mm: Vec<f64>,
    /// Active DICOM / `NIfTI` grayscale window `[center, width]` when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_level: Option<[f64; 2]>,
    /// Count of odd-group DICOM private tags detected.
    pub dicom_private_tag_count: usize,
    /// Unredacted HIPAA Safe Harbor PHI findings detected (up to 16).
    #[serde(default)]
    pub phi_findings: Vec<String>,
    /// Up to 24 leading observations, channels, or image metadata rows for instant preview.
    #[serde(default)]
    pub preview_items: Vec<MedItemPreview>,
}

/// Preview row for a single game asset item (region, glyph, material, layer, bone, or dialogue node).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameItemPreview {
    /// Item name or identifier.
    pub name: String,
    /// Item kind (`"voxel"`, `"bone"`, `"layer"`, `"hidden"`, `"sprite"`, `"glyph"`, `"entity"`, `"material"`, `"dialogue"`).
    pub kind: String,
    /// Compact human-readable detail summary.
    pub detail: String,
    /// Primary numeric metric for sorting or display.
    pub value: f64,
}

/// Structural game dev, voxel, mocap, tilemap, sprite, atlas, PBR material, and dialogue inspection summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameInfo {
    /// Subdomain format label (`"MagicaVoxel VOX"`, `"BVH Mocap"`, `"Tiled TMX"`, `"LDtk Level"`, `"Aseprite Sprite"`, `"BMFont Atlas"`, `"Texture Atlas"`, `"Wavefront PBR MTL"`, `"Yarn Dialogue"`).
    pub game_kind: String,
    /// Asset dimensions (`[w, h]` or `[w, h, d]`).
    #[serde(default)]
    pub dimensions: Vec<u32>,
    /// Number of occupied 3D voxels (`MagicaVoxel`).
    pub voxel_count: usize,
    /// Number of non-end-site skeletal joints (`BVH`).
    pub bone_count: usize,
    /// Number of animation or motion capture frames (`BVH`, `Aseprite`).
    pub frame_count: usize,
    /// Frame rate in frames per second when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    /// Number of tile or sprite layers (`TMX`, `LDtk`, `Aseprite`).
    pub layer_count: usize,
    /// Number of hidden/invisible layers (`TMX`, `LDtk`, `Aseprite`).
    pub hidden_layer_count: usize,
    /// Number of atlas regions, glyphs, or level entities.
    pub region_count: usize,
    /// Number of PBR material definitions (`MTL`).
    pub material_count: usize,
    /// Number of dialogue nodes (`Yarn`).
    pub node_count: usize,
    /// Palette color count (`VOX`, `Aseprite`).
    pub palette_size: usize,
    /// Detected broken references, out-of-bounds UV regions, or non-portable texture paths (up to 16).
    #[serde(default)]
    pub ref_issues: Vec<String>,
    /// Up to 24 leading game items for instant preview.
    #[serde(default)]
    pub preview_items: Vec<GameItemPreview>,
}

/// Compact telemetry/robotics preview item (CAN signal, frame, robot link/joint, or GPS waypoint).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryItemPreview {
    /// Item name or identifier.
    pub name: String,
    /// Item kind (`"signal"`, `"frame"`, `"link"`, `"revolute"`, `"fixed"`, `"gps"`, `"error"`).
    pub kind: String,
    /// Compact human-readable detail summary.
    pub detail: String,
    /// Primary numeric metric for sorting or display.
    pub value: f64,
}

/// Structural automotive, robotics, CAN bus, ROS, GNSS, and `IoT` telemetry inspection summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryInfo {
    /// Subdomain format label (`"CAN Database (DBC)"`, `"Vector CAN Trace (ASC)"`, `"SocketCAN Log"`, `"ROS 2 MCAP Recording"`, `"ROS URDF Robot"`, `"Gazebo SDF World"`, `"NMEA-0183 GNSS/IMU"`, `"InfluxDB Line Protocol"`, `"MAVLink Waypoints"`).
    pub telemetry_kind: String,
    /// Total telemetry frames, messages, or GNSS points.
    pub message_count: usize,
    /// Number of CAN bus signal definitions (`DBC`).
    pub signal_count: usize,
    /// Number of distinct topics, CAN IDs, or channels.
    pub channel_count: usize,
    /// Number of robot links (`URDF`, `Gazebo SDF`).
    pub link_count: usize,
    /// Number of robot joints (`URDF`, `Gazebo SDF`).
    pub joint_count: usize,
    /// Number of GNSS/MAVLink waypoints or track fixes (`NMEA`, `Waypoints`).
    pub waypoint_count: usize,
    /// Number of CAN error frames, corrupt NMEA checksums, or non-finite samples.
    pub error_count: usize,
    /// Number of high-precision unmasked GPS points (`>= 4` decimal degrees).
    pub gps_pii_count: usize,
    /// Detected robot safety issues (missing/zero link mass or missing revolute/prismatic `<limit>`).
    #[serde(default)]
    pub robot_issues: Vec<String>,
    /// Effective sample rate in Hz when timestamps span a positive duration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_rate_hz: Option<f64>,
    /// Total recording duration in seconds.
    pub duration_sec: f64,
    /// Up to 24 leading telemetry items for instant preview.
    #[serde(default)]
    pub preview_items: Vec<TelemetryItemPreview>,
}
