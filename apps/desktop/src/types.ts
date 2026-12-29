export type Format =
  | "png"
  | "jpeg"
  | "webp"
  | "gif"
  | "apng"
  | "bmp"
  | "qoi"
  | "ppm"
  | "hdr"
  | "exr"
  | "pcx"
  | "fits"
  | "ff"
  | "pgm"
  | "pbm"
  | "xbm"
  | "xpm"
  | "sgi"
  | "ras"
  | "cur"
  | "heic"
  | "jp2"
  | "dds"
  | "ktx2"
  | "tiff"
  | "tga"
  | "ico"
  | "icns"
  | "pdf"
  | "eps"
  | "ps"
  | "svg"
  | "smil"
  | "tsx"
  | "vue"
  | "svelte"
  | "vectordrawable"
  | "swiftui"
  | "hpgl"
  | "geojson"
  | "html"
  | "ascii"
  | "ansi"
  | "ai"
  | "dxf"
  | "psd"
  | "tokens"
  | "css"
  | "tres"
  | "plist"
  | "xcassets"
  | "glsl"
  | "datauri"
  | "ase"
  | "gpl"
  | "aco"
  | "cube"
  | "lottie"
  | "dotlottie"
  | "wav"
  | "aiff"
  | "au"
  | "caf"
  | "flac"
  | "midi"
  | "m4a"
  | "glb"
  | "gltf"
  | "obj"
  | "stl"
  | "ply"
  | "off"
  | "xyz"
  | "pcd"
  | "dae"
  | "x3d"
  | "wrl"
  | "gcode"
  | "usdz"
  | "fbx"
  | "mjcf"
  | "scad"
  | "step"
  | "3mf"
  | "usda"
  | "tscn"
  | "urdf"
  | "ttf"
  | "otf"
  | "woff"
  | "mp3"
  | "ogg"
  | "opus"
  | "mp4"
  | "mov"
  | "mkv"
  | "webm"
  | "avi"
  | "m4v"
  | "3gp"
  | "flv"
  | "ts"
  | "ogv"
  | "y4m"
  | "mjpeg"
  | "m3u8"
  | "srt"
  | "vtt"
  | "ass"
  | "ssa"
  | "sbv"
  | "sub"
  | "lrc"
  | "ttml"
  | "scc"
  | "subjson"
  | "avif"
  | "jxl"
  | "dng"
  | "cr2"
  | "nef"
  | "arw"
  | "markdown"
  | "docx"
  | "pptx"
  | "epub"
  | "rtf"
  | "csv"
  | "tsv"
  | "xlsx"
  | "jsondata"
  | "jsonl"
  | "yaml"
  | "toml"
  | "xmldata"
  | "sql"
  | "xcstrings"
  | "strings"
  | "android-xml"
  | "arb"
  | "po"
  | "xliff"
  | "properties"
  | "ini"
  | "env"
  | "ics"
  | "vcf"
  | "geojsonl"
  | "kml"
  | "kmz"
  | "gpx"
  | "topojson"
  | "wkt"
  | "polyline"
  | "shp"
  | "fasta"
  | "fastq"
  | "genbank"
  | "gff3"
  | "bed"
  | "biovcf"
  | "pdb"
  | "mmcif"
  | "sdf"
  | "gerber"
  | "excellon"
  | "kicad-pcb"
  | "iges"
  | "dst"
  | "musicxml"
  | "mxl"
  | "abc"
  | "lilypond"
  | "chordpro"
  | "rtttl"
  | "mml"
  | "midcsv"
  | "zip"
  | "tar"
  | "tar.gz"
  | "gzip"
  | "cpio"
  | "ar"
  | "deb"
  | "whl"
  | "jar"
  | "eml"
  | "mbox"
  | "har"
  | "warc"
  | "rss"
  | "atom"
  | "jsonfeed"
  | "opml"
  | "mhtml"
  | "syslog"
  | "cef"
  | "leef"
  | "clf"
  | "logfmt"
  | "otlp"
  | "ctrace"
  | "folded"
  | "prom"
  | "pem"
  | "der"
  | "csr"
  | "jwk"
  | "jwks"
  | "jwt"
  | "sshkey"
  | "pgp"
  | "sbom"
  | "pcap"
  | "pcapng"
  | "zone"
  | "hosts"
  | "netflow"
  | "zeek"
  | "iptables"
  | "haproxy"
  | "nginx"
  | "dockerfile"
  | "compose"
  | "k8s"
  | "tf"
  | "openapi"
  | "graphql"
  | "proto"
  | "gha"
  | "helm"
  | "ofx"
  | "qif"
  | "mt940"
  | "camt053"
  | "pain001"
  | "ach"
  | "beancount"
  | "ledger"
  | "xbrl"
  | "bib"
  | "ris"
  | "csljson"
  | "enw"
  | "tex"
  | "org"
  | "ttl"
  | "jsonld"
  | "graphml"
  | "gguf"
  | "safetensors"
  | "onnx"
  | "npy"
  | "hftok"
  | "chatjsonl"
  | "modelcard"
  | "mleval"
  | "peft"
  | "dicom"
  | "hl7"
  | "fhirjson"
  | "fhirndjson"
  | "cda"
  | "edf"
  | "nifti"
  | "wfdb"
  | "astm"
  | "vox"
  | "bvh"
  | "tmx"
  | "ldtk"
  | "aseprite"
  | "bmfont"
  | "atlas"
  | "mtl"
  | "yarn"
  | "dbc"
  | "canasc"
  | "candump"
  | "mcap"
  | "urdf"
  | "gsdf"
  | "nmea"
  | "influxlp"
  | "waypoints";

export type MediaKind =
  | "raster"
  | "design"
  | "vector"
  | "animation"
  | "model3d"
  | "font"
  | "audio"
  | "palette"
  | "video"
  | "subtitle"
  | "document"
  | "data"
  | "localization"
  | "geo"
  | "bio"
  | "cad"
  | "music"
  | "archive"
  | "web"
  | "log"
  | "security"
  | "network"
  | "devops"
  | "finance"
  | "academic"
  | "ml"
  | "med"
  | "game"
  | "telemetry";

export interface LayerInfo {
  name: string;
  visible: boolean;
  layer_type: string;
}

export interface AnimationInfo {
  fps: number | null;
  frames: number | null;
  duration_secs: number | null;
  clips: string[];
}

export interface MaterialInfo {
  index: number;
  name: string;
  base_color: string;
  has_texture: boolean;
}

export interface Scene3dInfo {
  nodes: string[];
  materials: MaterialInfo[];
  mesh_count: number;
  triangle_count: number;
  texture_count: number;
  animation_count: number;
}

export interface VideoInfo {
  container: string;
  video_codec: string | null;
  audio_codec: string | null;
  fps: number | null;
  frame_count: number | null;
  duration_secs: number | null;
  bitrate_kbps: number | null;
  has_audio: boolean;
  subtitle_tracks: string[];
  faststart: boolean | null;
  pixel_format: string | null;
}

export interface SubtitleCuePreview {
  start_ms: number;
  end_ms: number;
  text: string;
}

export interface SubtitleInfo {
  cue_count: number;
  duration_secs: number;
  line_count: number;
  max_line_chars: number;
  overlapping_cues: number;
  has_styling: boolean;
  styles: string[];
  preview_cues: SubtitleCuePreview[];
}

export interface PhotoInfo {
  make?: string | null;
  model?: string | null;
  software?: string | null;
  date_time?: string | null;
  orientation?: number | null;
  iso?: number | null;
  f_number?: number | null;
  exposure_time?: string | null;
  focal_length_mm?: number | null;
  has_gps: boolean;
  gps_lat?: number | null;
  gps_lon?: number | null;
  copyright?: string | null;
  artist?: string | null;
  color_space?: string | null;
  icc_profile?: string | null;
  has_xmp: boolean;
}

export interface DocumentInfo {
  title?: string | null;
  author?: string | null;
  page_count: number;
  word_count: number;
  embedded_images: number;
  pdf_version?: string | null;
  headings: string[];
  preview_text?: string | null;
}

export interface DataColumnInfo {
  name: string;
  data_type: string;
  null_count: number;
  sample?: string | null;
}

export interface DataInfo {
  row_count: number;
  column_count: number;
  sheet_names: string[];
  columns: DataColumnInfo[];
  pii_columns: string[];
  preview_rows: string[][];
}

export interface CatalogPreviewRow {
  key: string;
  value: string;
  translation?: string | null;
  section?: string | null;
  note?: string | null;
}

export interface LocalizationInfo {
  kind: string;
  entry_count: number;
  locales: string[];
  missing_translations: number;
  placeholder_mismatches: string[];
  duplicate_keys: number;
  secret_keys: string[];
  preview_entries: CatalogPreviewRow[];
}

export interface GeoFeaturePreview {
  name: string;
  geometry_type: string;
  vertex_count: number;
  length_km: number;
  summary: string;
}

export interface GeoInfo {
  feature_count: number;
  vertex_count: number;
  geometry_types: string[];
  bbox?: [number, number, number, number] | null;
  has_elevation: boolean;
  min_elevation_m?: number | null;
  max_elevation_m?: number | null;
  total_length_km: number;
  total_area_km2: number;
  invalid_coord_count: number;
  max_precision_decimals: number;
  property_keys: string[];
  preview_features: GeoFeaturePreview[];
}

export interface BioRecordPreview {
  id: string;
  label: string;
  length: number;
  metric: string;
}

export interface BioInfo {
  domain: string;
  molecule_type: string;
  record_count: number;
  total_bp_or_aa: number;
  gc_content_pct?: number | null;
  mean_phred_quality?: number | null;
  ambiguous_pct?: number | null;
  atom_count: number;
  bond_count: number;
  residue_count: number;
  chains: string[];
  elements: string[];
  molecular_formula?: string | null;
  molecular_weight_da?: number | null;
  has_water_or_hetatm: boolean;
  melting_temp_c?: number | null;
  ring_count?: number | null;
  secondary_structure_summary?: string | null;
  preview_records: BioRecordPreview[];
}

export interface CadLayerPreview {
  name: string;
  entity_count: number;
  cut_length_mm: number;
  metric: string;
}

export interface CadInfo {
  cad_kind: string;
  units: string;
  entity_count: number;
  layer_count: number;
  layers: string[];
  tool_count: number;
  drill_count: number;
  pad_count: number;
  rapid_move_count: number;
  width_mm: number;
  height_mm: number;
  min_z_mm?: number | null;
  max_z_mm?: number | null;
  bbox?: [number, number, number, number] | null;
  cut_length_mm: number;
  rapid_length_mm: number;
  estimated_time_secs: number;
  min_feature_mm?: number | null;
  open_contour_count: number;
  preview_layers: CadLayerPreview[];
}

export interface MusicTrackPreview {
  name: string;
  channel: number;
  program: number;
  instrument: string;
  note_count: number;
  pitch_range: string;
}

export interface MusicInfo {
  music_kind: string;
  title?: string | null;
  composer?: string | null;
  track_count: number;
  note_count: number;
  duration_secs: number;
  tempo_bpm: number;
  time_signature: string;
  key_signature: string;
  ppq: number;
  min_pitch?: number | null;
  max_pitch?: number | null;
  pitch_range?: string | null;
  max_polyphony: number;
  has_lyrics: boolean;
  lyric_count: number;
  chord_count: number;
  detected_chords?: string[];
  preview_tracks: MusicTrackPreview[];
}

export interface ArchiveEntryPreview {
  path: string;
  size: number;
  sha256: string;
  mode: string;
  is_dir: boolean;
  ext: string;
}

export interface ArchiveInfo {
  container_format: string;
  entry_count: number;
  dir_count: number;
  uncompressed_bytes: number;
  compressed_bytes: number;
  compression_ratio: number;
  expansion_ratio?: number;
  executable_count?: number;
  duplicate_count: number;
  unsafe_paths: string[];
  junk_files: string[];
  package_name?: string | null;
  package_version?: string | null;
  package_meta: [string, string][];
  root_sha256: string;
  entries: ArchiveEntryPreview[];
}

export interface WebItemPreview {
  title: string;
  author_or_host?: string | null;
  date?: string | null;
  status?: number | null;
  duration_ms?: number | null;
  size_bytes: number;
  attachments: number;
}

export interface WebInfo {
  web_kind: string;
  title?: string | null;
  item_count: number;
  attachment_count: number;
  total_body_bytes: number;
  total_duration_ms: number;
  error_status_count: number;
  pii_findings: number;
  tracking_findings: number;
  auth_status?: string | null;
  p50_ms?: number | null;
  p95_ms?: number | null;
  p99_ms?: number | null;
  domains: string[];
  preview_items: WebItemPreview[];
}

export interface LogEntryPreview {
  timestamp?: string | null;
  severity: string;
  service: string;
  message: string;
  status?: number | null;
  duration_ms?: number | null;
  value?: number | null;
}

export interface LogInfo {
  log_kind: string;
  entry_count: number;
  error_count: number;
  warn_count: number;
  pii_findings: number;
  total_duration_ms: number;
  p50_ms?: number | null;
  p95_ms?: number | null;
  p99_ms?: number | null;
  services: string[];
  severities: [string, number][];
  trace_count?: number;
  critical_path_ms?: number | null;
  pattern_clusters?: [string, number][];
  metric_types?: [string, number][];
  preview_entries: LogEntryPreview[];
}

export interface SecurityItemPreview {
  name: string;
  item_kind: string;
  algorithm?: string | null;
  fingerprint?: string | null;
  expires_at?: string | null;
  expired: boolean;
  is_private: boolean;
}

export interface SecurityInfo {
  sec_kind: string;
  item_count: number;
  private_key_count: number;
  expired_count: number;
  weak_findings: string[];
  algorithms: string[];
  chain_status?: string | null;
  sans?: string[];
  license_counts?: [string, number][];
  copyleft_findings?: string[];
  preview_items: SecurityItemPreview[];
}

export interface NetworkRecordPreview {
  timestamp?: string | null;
  protocol: string;
  src: string;
  dst?: string | null;
  port?: number | null;
  bytes?: number | null;
  summary: string;
}

export interface NetworkInfo {
  net_kind: string;
  record_count: number;
  total_bytes: number;
  endpoints: string[];
  protocols: [string, number][];
  ip_findings: number;
  insecure_findings: string[];
  dns_queries?: string[];
  top_talkers?: [string, number][];
  tcp_syn_count?: number;
  preview_records: NetworkRecordPreview[];
}

export interface DevopsItemPreview {
  name: string;
  item_kind: string;
  image_or_type?: string | null;
  detail?: string | null;
  risk?: string | null;
}

export interface DevopsInfo {
  devops_kind: string;
  item_count: number;
  unpinned_images: string[];
  secret_findings: string[];
  security_findings: string[];
  dependencies: string[];
  circular_deps?: string[];
  compliance_score?: number;
  preview_items: DevopsItemPreview[];
}

export interface FinanceTxnPreview {
  date: string;
  payee: string;
  amount: number;
  currency: string;
  category: string;
  balanced: boolean;
}

export interface FinanceInfo {
  fin_kind: string;
  currency: string;
  transaction_count: number;
  total_inflow: number;
  total_outflow: number;
  net_cashflow: number;
  opening_balance?: number | null;
  closing_balance?: number | null;
  unbalanced_count: number;
  duplicate_count: number;
  pii_findings: string[];
  validation_warnings?: string[];
  anomalies?: string[];
  categories: [string, number][];
  preview_txns: FinanceTxnPreview[];
}

export interface AcademicItemPreview {
  key: string;
  entry_type: string;
  title: string;
  authors: string;
  year?: number | null;
  doi?: string | null;
}

export interface AcademicInfo {
  acad_kind: string;
  title?: string | null;
  citation_count: number;
  unique_authors: number;
  section_count: number;
  triple_count: number;
  node_count: number;
  edge_count: number;
  year_min?: number | null;
  year_max?: number | null;
  doi_count: number;
  missing_doi_count: number;
  broken_citations: string[];
  draft_markers: number;
  comments_count: number;
  validation_warnings: string[];
  entry_types: string[];
  connected_components?: number;
  top_hubs?: [string, number][];
  preview_items: AcademicItemPreview[];
}

export interface MlItemPreview {
  name: string;
  kind: string;
  detail: string;
  value: number;
}

export interface MlInfo {
  ml_kind: string;
  model_name?: string | null;
  architecture?: string | null;
  context_length?: number | null;
  layer_count?: number | null;
  license?: string | null;
  chat_schema?: string | null;
  tensor_count: number;
  total_params: number;
  estimated_vram_mb: number;
  dtypes: string[];
  graph_op_count: number;
  vocab_size: number;
  merge_count: number;
  example_count: number;
  total_tokens: number;
  eval_task_count: number;
  mean_eval_score?: number | null;
  nan_inf_count: number;
  unsafe_pickle_detected: boolean;
  pii_findings: string[];
  preview_items: MlItemPreview[];
}

export interface MedItemPreview {
  name: string;
  kind: string;
  detail: string;
  value: number;
}

export interface MedInfo {
  med_kind: string;
  modality?: string | null;
  patient_count: number;
  observation_count: number;
  abnormal_count: number;
  channel_count: number;
  sample_rate_hz?: number | null;
  duration_secs?: number | null;
  volume_dims: number[];
  voxel_spacing_mm: number[];
  window_level?: [number, number] | null;
  dicom_private_tag_count: number;
  phi_findings: string[];
  preview_items: MedItemPreview[];
}

export interface GameItemPreview {
  name: string;
  kind: string;
  detail: string;
  value: number;
}

export interface GameInfo {
  game_kind: string;
  dimensions: number[];
  voxel_count: number;
  bone_count: number;
  frame_count: number;
  fps?: number | null;
  layer_count: number;
  hidden_layer_count: number;
  region_count: number;
  material_count: number;
  node_count: number;
  palette_size: number;
  ref_issues: string[];
  preview_items: GameItemPreview[];
}

export interface TelemetryItemPreview {
  name: string;
  kind: string;
  detail: string;
  value: number;
}

export interface TelemetryInfo {
  telemetry_kind: string;
  message_count: number;
  signal_count: number;
  channel_count: number;
  link_count: number;
  joint_count: number;
  waypoint_count: number;
  error_count: number;
  gps_pii_count: number;
  robot_issues: string[];
  sample_rate_hz?: number | null;
  duration_sec: number;
  preview_items: TelemetryItemPreview[];
}

export interface AssetInspection {
  format: Format;
  kind: MediaKind;
  byte_size: number;
  width: number | null;
  height: number | null;
  layers: LayerInfo[];
  colors: string[];
  animation: AnimationInfo | null;
  scene3d: Scene3dInfo | null;
  video?: VideoInfo | null;
  subtitle?: SubtitleInfo | null;
  photo?: PhotoInfo | null;
  document?: DocumentInfo | null;
  data?: DataInfo | null;
  localization?: LocalizationInfo | null;
  geo?: GeoInfo | null;
  bio?: BioInfo | null;
  cad?: CadInfo | null;
  music?: MusicInfo | null;
  archive?: ArchiveInfo | null;
  web?: WebInfo | null;
  log?: LogInfo | null;
  security?: SecurityInfo | null;
  network?: NetworkInfo | null;
  devops?: DevopsInfo | null;
  finance?: FinanceInfo | null;
  academic?: AcademicInfo | null;
  ml?: MlInfo | null;
  med?: MedInfo | null;
  game?: GameInfo | null;
  telemetry?: TelemetryInfo | null;
  export_targets: Format[];
}

export type LayerTarget =
  | { mode: "all" }
  | { mode: "hidden" }
  | { mode: "matching"; pattern: string };

export type ResizeMode = "fit" | "exact" | "fill";
export type AspectFrameMode = "crop" | "smart-crop" | "blur-fill" | "solid-fill";
export type Anchor = "top-left" | "top-right" | "bottom-left" | "bottom-right" | "center";
export type TonemapMode = "aces" | "agx" | "reinhard";
export type ChannelPackMode = "orm" | "mask-hdrp" | "gray-alpha";
export type DitherMode = "floyd-steinberg" | "bayer4" | "gameboy" | "mono";
export type VideoPreset =
  | "web-1080p"
  | "web-720p"
  | "social-vertical"
  | "x-twitter"
  | "discord-8mb"
  | "apple-hevc"
  | "prores-422"
  | "archive-av1"
  | "remux-fast"
  | "gif-hq"
  | "thumbnail-sheet";
export type VideoCodec = "auto" | "h264" | "h265" | "av1" | "vp9" | "prores" | "mjpeg" | "copy";

export interface ColorSwap {
  from: string;
  to: string;
}

export type Operation =
  | { op: "strip-layers"; target: LayerTarget }
  | { op: "flatten" }
  | {
      op: "recolor";
      from: string;
      to: string;
      tolerance: number;
      target_name?: string | null;
    }
  | {
      op: "recolor-map";
      pairs: ColorSwap[];
      tolerance: number;
      target_name?: string | null;
    }
  | { op: "resize"; width?: number | null; height?: number | null; mode: ResizeMode }
  | { op: "pad"; width: number; height: number; background?: string | null; margin: number }
  | { op: "remove-bg"; tolerance: number; feather: number; background?: string | null }
  | { op: "trim"; tolerance: number }
  | { op: "grayscale" }
  | { op: "invert" }
  | {
      op: "adjust-color";
      brightness: number;
      contrast: number;
      saturation: number;
      hue_rotate: number;
      blur: number;
    }
  | { op: "duotone"; shadow: string; highlight: string }
  | {
      op: "aspect-frame";
      ratio_w: number;
      ratio_h: number;
      width: number;
      mode: AspectFrameMode;
      background?: string | null;
    }
  | {
      op: "stamp";
      text: string;
      anchor: Anchor;
      color: string;
      opacity: number;
      scale: number;
    }
  | { op: "strip-animations"; pattern?: string | null }
  | { op: "strip-metadata" }
  | { op: "scale-3d"; factor: number }
  | { op: "center-3d"; ground_y: boolean; normalize_unit: boolean }
  | {
      op: "decimate-3d";
      ratio: number;
      max_texture_size?: number | null;
      repair?: boolean;
      uv_pack?: boolean;
      convex_hulls?: boolean;
    }
  | { op: "target-size"; max_kb: number; min_quality: number }
  | { op: "lut-3d"; preset: string; cube_data?: string | null; intensity: number }
  | { op: "tonemap"; mode: TonemapMode; exposure: number }
  | { op: "normal-map"; strength: number; invert_y: boolean }
  | { op: "channel-pack"; mode: ChannelPackMode }
  | { op: "tile-seamless"; blend_pct: number }
  | { op: "dither"; mode: DitherMode; colors: number }
  | { op: "pixelate"; block_size: number }
  | { op: "halftone"; cell_size: number }
  | { op: "qr-stamp"; data: string; anchor: Anchor; scale: number }
  | { op: "audio-normalize"; target_db: number }
  | { op: "audio-trim"; start_secs: number; duration_secs?: number | null }
  | { op: "audio-fade"; fade_in_secs: number; fade_out_secs: number }
  | { op: "audio-gain"; gain_db: number }
  | { op: "audio-reverse" }
  | { op: "audio-mono" }
  | { op: "audio-speed"; factor: number }
  | { op: "vision-cutout" }
  | { op: "vision-redact"; faces: boolean; text: boolean; blur_radius: number }
  | { op: "vision-deskew" }
  | { op: "coreml"; model: string; compute: "ane" | "all" | "gpu" | "cpu" }
  | { op: "video-preset"; preset: VideoPreset }
  | { op: "video-codec"; codec: VideoCodec; crf?: number | null; bitrate_kbps?: number | null; hw_accel: boolean }
  | { op: "video-trim"; start_secs: number; end_secs?: number | null; duration_secs?: number | null }
  | { op: "video-fps"; fps: number }
  | { op: "video-speed"; factor: number }
  | { op: "video-mute" }
  | { op: "video-faststart" }
  | { op: "video-deinterlace" }
  | { op: "video-autocrop" }
  | { op: "video-extract-frame"; at_secs: number }
  | { op: "video-contact-sheet"; cols: number; rows: number }
  | { op: "video-burn-subtitles"; subtitle_text: string; font_size?: number | null; color?: string | null }
  | {
      op: "video-tracks";
      audio_track?: number | null;
      subtitle_track?: number | null;
      keep_all_audio: boolean;
      keep_chapters: boolean;
      audio_codec?: string | null;
      audio_bitrate_kbps?: number | null;
      downmix_stereo: boolean;
    }
  | { op: "video-mux-subtitle"; subtitle_text: string; language?: string | null; title?: string | null }
  | { op: "video-hdr-to-sdr"; mode: string }
  | {
      op: "video-encode-opts";
      pix_fmt?: string | null;
      ten_bit: boolean;
      gop?: number | null;
      two_pass: boolean;
      hwaccel_decode: boolean;
      vsync_cfr: boolean;
      tune?: string | null;
      lossless_copy: boolean;
    }
  | { op: "video-rotate"; degrees: number; flip_h: boolean; flip_v: boolean }
  | { op: "video-crop"; x: number; y: number; width: number; height: number }
  | { op: "video-fade"; fade_in_secs: number; fade_out_secs: number; fade_audio: boolean }
  | { op: "video-cleanup"; denoise: number; sharpen: number; stabilize: boolean }
  | { op: "video-reverse"; boomerang: boolean }
  | { op: "video-replace-audio"; audio_path: string; mix_original: number }
  | {
      op: "video-overlay";
      overlay_path: string;
      anchor: Anchor;
      scale: number;
      opacity: number;
      margin: number;
    }
  | { op: "video-loudnorm"; target_lufs: number; true_peak_db: number; lra: number }
  | { op: "video-trim-silence"; noise_db: number; min_silence_secs: number }
  | { op: "sub-shift"; offset_ms: number }
  | { op: "sub-speed"; factor: number }
  | { op: "sub-clean"; strip_sdh: boolean; fix_overlaps: boolean; strip_formatting: boolean }
  | { op: "sub-wrap"; max_chars: number }
  | { op: "sub-style"; font?: string | null; font_size?: number | null; color?: string | null; outline_color?: string | null }
  | {
      op: "raw-develop";
      exposure_ev: number;
      temperature: number;
      tint: number;
      highlights: number;
      shadows: number;
      vibrance: number;
    }
  | { op: "auto-orient" }
  | { op: "strip-gps" }
  | {
      op: "print-prep";
      dpi: number;
      bleed_mm: number;
      crop_marks: boolean;
      cmyk_softproof: boolean;
      ink_limit_pct: number;
    }
  | { op: "copyright-tag"; artist?: string | null; copyright?: string | null }
  | { op: "doc-page-range"; start: number; end?: number | null }
  | { op: "doc-watermark"; text: string; opacity: number; angle_deg: number; color?: string | null }
  | { op: "doc-compress-images"; max_width: number; quality: number }
  | { op: "doc-strip-metadata" }
  | { op: "data-select-columns"; columns: string[] }
  | { op: "data-filter"; column: string; cmp: string; value: string }
  | { op: "data-sort"; column: string; descending: boolean }
  | { op: "data-dedupe"; columns?: string[] | null }
  | { op: "data-limit"; offset: number; limit: number }
  | { op: "data-mask-pii"; columns?: string[] | null }
  | { op: "loc-sort-keys"; descending: boolean }
  | { op: "loc-dedupe-keys" }
  | { op: "loc-filter"; locale?: string | null; missing_only: boolean; prefix?: string | null }
  | { op: "loc-fill-missing"; fallback?: string | null }
  | { op: "loc-normalize-placeholders"; style: string }
  | { op: "loc-redact-secrets" }
  | { op: "geo-simplify"; tolerance_m: number }
  | { op: "geo-round-precision"; decimals: number }
  | {
      op: "geo-clip-bbox";
      min_lon: number;
      min_lat: number;
      max_lon: number;
      max_lat: number;
    }
  | { op: "geo-rewind" }
  | {
      op: "geo-filter";
      geometry_type?: string | null;
      property_key?: string | null;
      property_value?: string | null;
    }
  | { op: "geo-strip-properties"; keep_keys?: string[] | null }
  | { op: "bio-reverse-complement" }
  | { op: "bio-transcribe"; to_rna: boolean }
  | { op: "bio-translate"; frame: number }
  | { op: "bio-trim-quality"; min_phred: number }
  | { op: "bio-filter-length"; min_len: number; max_len?: number | null }
  | { op: "bio-filter-quality"; min_qual: number }
  | { op: "bio-strip-hetatm" }
  | { op: "bio-center-molecule" }
  | { op: "bio-strip-metadata" }
  | { op: "bio-find-orfs"; min_aa: number }
  | { op: "cad-scale"; factor: number }
  | { op: "cad-normalize-origin"; margin_mm: number }
  | { op: "cad-filter-layer"; pattern: string; keep: boolean }
  | { op: "cad-flatten-layers"; layer_name: string }
  | { op: "cad-optimize-toolpath" }
  | { op: "cad-simplify"; tolerance_mm: number }
  | { op: "cad-offset"; distance_mm: number }
  | { op: "cad-panelize"; cols: number; rows: number; spacing_mm: number }
  | { op: "cad-extrude"; depth_mm: number }
  | { op: "cad-mirror"; axis: "x" | "y" }
  | { op: "cad-rotate"; angle_deg: number }
  | { op: "music-transpose"; semitones: number }
  | { op: "music-tempo"; bpm?: number | null; scale?: number | null }
  | { op: "music-quantize"; grid_divisions: number; strength: number }
  | { op: "music-velocity-normalize"; target: number; min_vel: number; max_vel: number }
  | {
      op: "music-filter-tracks";
      keep_tracks: string[];
      strip_tracks: string[];
      strip_percussion: boolean;
    }
  | { op: "music-trim"; start_beats: number; end_beats?: number | null }
  | { op: "music-humanize"; timing_ms: number; velocity_range: number }
  | { op: "music-merge" }
  | { op: "music-swing"; amount: number; grid_divisions: number }
  | { op: "music-arpeggiate"; step_divisions: number; direction: "up" | "down" | "up-down" }
  | { op: "archive-filter"; include: string[]; exclude: string[]; strip_junk: boolean }
  | { op: "archive-strip-prefix"; prefix?: string | null; levels: number }
  | { op: "archive-add-prefix"; prefix: string }
  | { op: "archive-dedupe"; by_content: boolean }
  | {
      op: "archive-normalize";
      sort_entries: boolean;
      zero_timestamps: boolean;
      sanitize_paths: boolean;
    }
  | { op: "archive-recompress"; level: number }
  | { op: "archive-flatten"; separator?: string | null }
  | { op: "archive-manifest"; include_sha256: boolean }
  | { op: "archive-rename"; from: string; to: string }
  | { op: "archive-chmod"; pattern?: string | null; mode: number }
  | {
      op: "web-redact-pii";
      redact_emails: boolean;
      redact_tokens: boolean;
      redact_ips: boolean;
    }
  | { op: "web-strip-headers"; headers: string[]; strip_tracking: boolean }
  | { op: "web-strip-attachments"; keep_mime: string[] }
  | {
      op: "web-filter";
      query?: string | null;
      sender_or_domain?: string | null;
      min_status?: number | null;
      max_status?: number | null;
    }
  | { op: "web-dedupe"; by_url_or_id: boolean }
  | { op: "web-sort"; by: string; descending: boolean }
  | { op: "web-strip-html" }
  | { op: "web-limit"; limit: number }
  | { op: "web-canonicalize-urls"; strip_fragments: boolean; force_https: boolean }
  | { op: "web-extract-links"; unique_only: boolean }
  | {
      op: "log-filter";
      min_severity?: string | null;
      service?: string | null;
      query?: string | null;
      min_status?: number | null;
      max_status?: number | null;
    }
  | {
      op: "log-redact-pii";
      redact_emails: boolean;
      redact_tokens: boolean;
      redact_ips: boolean;
    }
  | { op: "log-dedupe" }
  | { op: "log-sort"; by: string; descending: boolean }
  | { op: "log-time-shift"; offset_ms: number }
  | { op: "log-extract-fields"; keep_fields: string[] }
  | { op: "log-sample"; every_n: number; keep_errors: boolean }
  | { op: "log-limit"; limit: number }
  | { op: "log-anonymize-ip"; ipv4_prefix_bits: number }
  | { op: "log-correlate-trace"; trace_id?: string | null }
  | { op: "log-cluster-patterns"; min_count: number }
  | { op: "sec-strip-private-keys" }
  | { op: "sec-filter-expired"; now_epoch_secs?: number | null }
  | { op: "sec-redact-claims" }
  | { op: "sec-dedupe" }
  | { op: "sec-sort"; by: string; descending: boolean }
  | { op: "sec-normalize" }
  | { op: "sec-order-chain" }
  | { op: "sec-filter-license"; allow: string[]; deny: string[] }
  | {
      op: "net-filter";
      protocol?: string | null;
      port?: number | null;
      ip_or_host?: string | null;
      action?: string | null;
    }
  | { op: "net-anonymize-ip"; ipv4_prefix_bits: number }
  | { op: "net-dedupe" }
  | { op: "net-sort"; by: string; descending: boolean }
  | { op: "net-strip-payload" }
  | { op: "net-limit"; limit: number }
  | { op: "net-filter-bpf"; expr: string }
  | { op: "net-extract-dns" }
  | { op: "devops-pin-versions"; default_tag: string }
  | { op: "devops-redact-secrets" }
  | { op: "devops-harden" }
  | { op: "devops-filter"; kind?: string | null; query?: string | null }
  | { op: "devops-dedupe" }
  | { op: "devops-sort"; by: string; descending: boolean }
  | { op: "devops-extract-images" }
  | { op: "devops-validate-refs" }
  | { op: "fin-redact-pii" }
  | { op: "fin-reconcile" }
  | { op: "fin-categorize" }
  | { op: "fin-convert-currency"; target_currency: string; rate: number }
  | {
      op: "fin-filter";
      query?: string | null;
      min_amount?: number | null;
      max_amount?: number | null;
      direction?: string | null;
    }
  | { op: "fin-dedupe" }
  | { op: "fin-sort"; by: string; descending: boolean }
  | { op: "fin-trial-balance" }
  | { op: "fin-split-tax"; rate_pct: number; tax_account: string }
  | { op: "acad-dedupe" }
  | { op: "acad-normalize" }
  | { op: "acad-strip-drafts" }
  | { op: "acad-filter-year"; min_year?: number | null; max_year?: number | null }
  | { op: "acad-filter-type"; entry_type: string }
  | { op: "acad-sort"; by: string; descending: boolean }
  | { op: "acad-redact-authors" }
  | { op: "acad-compact-graph" }
  | { op: "acad-format-style"; style: string }
  | { op: "acad-prune-broken-cites" }
  | { op: "ml-redact-pii" }
  | { op: "ml-dedupe" }
  | { op: "ml-convert-chat-schema"; schema: string }
  | {
      op: "ml-filter-examples";
      role?: string | null;
      min_tokens?: number | null;
      max_tokens?: number | null;
      query?: string | null;
    }
  | { op: "ml-strip-metadata" }
  | { op: "ml-edit-metadata"; key: string; value: string }
  | { op: "ml-quantize-estimate"; bits: number }
  | { op: "ml-sort"; by: string; descending: boolean }
  | { op: "ml-sanitize-nan" }
  | { op: "ml-truncate-tokens"; max_tokens: number }
  | { op: "med-deidentify-hipaa" }
  | {
      op: "med-filter-observations";
      code?: string | null;
      abnormal_only: boolean;
      min_value?: number | null;
      max_value?: number | null;
      query?: string | null;
    }
  | { op: "med-filter-channels"; channels: string[]; drop: boolean }
  | { op: "med-trim-signal"; start_secs: number; end_secs?: number | null }
  | { op: "med-normalize-units" }
  | { op: "med-window-level"; center: number; width: number }
  | { op: "med-strip-notes" }
  | { op: "med-sort"; by: string; descending: boolean }
  | { op: "med-flag-abnormal" }
  | { op: "med-resample-signal"; target_hz: number }
  | { op: "game-strip-hidden-layers" }
  | { op: "game-scale-voxels"; factor: number }
  | { op: "game-trim-mocap"; start_frame: number; end_frame?: number | null }
  | { op: "game-resample-mocap"; target_fps: number }
  | { op: "game-prune-unused" }
  | { op: "game-quantize-palette"; max_colors: number }
  | { op: "game-filter-regions"; query?: string | null; min_size?: number | null }
  | { op: "game-normalize-pbr" }
  | { op: "game-strip-comments" }
  | { op: "game-sort"; by: string; descending: boolean }
  | { op: "telem-filter-ids"; can_ids: string[]; topics: string[]; query?: string | null }
  | { op: "telem-resample"; target_hz: number }
  | { op: "telem-rebase-time"; start_sec: number }
  | { op: "telem-anonymize-gps"; precision_decimals: number; shift_lat: number; shift_lon: number }
  | {
      op: "telem-clamp-limits";
      max_altitude_m?: number | null;
      max_speed_mps?: number | null;
      max_effort?: number | null;
    }
  | { op: "telem-strip-errors" }
  | { op: "telem-normalize-units" }
  | { op: "telem-audit-robot" }
  | { op: "telem-strip-metadata" }
  | { op: "telem-sort"; by: string; descending: boolean }
  | { op: "optimize" };

export interface WatchRuleBinding {
  id: string;
  name: string;
  inputDir: string;
  outputDir: string;
  opsCount: number;
  targetFormat: Format;
}

export interface WhenTriggers {
  hasHiddenLayers: boolean;
  minWidth: number | null;
  hasAnimations: boolean;
  containsColor: string | null;
}

export interface FanoutBranch {
  id: string;
  label: string;
  format: Format;
  suffix: string;
  width?: number | null;
  quality?: number | null;
}

export interface OutputSpec {
  format?: Format | null;
  filename?: string | null;
  subdir?: string | null;
  quality?: number | null;
}

export interface MatchFilter {
  glob?: string | null;
  formats: Format[];
}

export interface Rule {
  name: string;
  when: MatchFilter;
  ops: Operation[];
  export: OutputSpec;
}

export interface Recipe {
  name: string;
  description?: string | null;
  rules: Rule[];
}

export interface InspectResponse {
  inspection: AssetInspection;
  previewDataUrl: string | null;
}

export interface PreviewResponse {
  sourceFormat: Format;
  outputFormat: Format;
  before: AssetInspection;
  after: AssetInspection;
  beforeDataUrl: string | null;
  afterDataUrl: string | null;
  afterTextSnippet: string | null;
  outputBase64?: string | null;
  engineUsed?: string;
  appliedOps: string[];
  elapsedMs: number;
}

export interface AssetDiff {
  before_format: Format;
  after_format: Format;
  before_bytes: number;
  after_bytes: number;
  before_dimensions: [number, number] | null;
  after_dimensions: [number, number] | null;
  changed_pixel_pct: number;
  rmse: number;
  max_channel_delta: number;
  added_layers: string[];
  removed_layers: string[];
  added_colors: string[];
  removed_colors: string[];
  triangle_delta: number | null;
  archive_diff?: {
    added_entries: string[];
    removed_entries: string[];
    modified_entries: string[];
    unchanged_count: number;
    root_hash_matches: boolean;
  } | null;
  web_diff?: {
    item_count_before: number;
    item_count_after: number;
    added_items: string[];
    removed_items: string[];
    pii_delta: number;
    tracking_delta: number;
    error_count_delta: number;
    p95_ms_before?: number | null;
    p95_ms_after?: number | null;
    p95_delta_ms?: number | null;
    new_patterns?: string[];
    resolved_patterns?: string[];
  } | null;
  log_diff?: {
    entry_count_before: number;
    entry_count_after: number;
    error_delta: number;
    warn_delta: number;
    pii_delta: number;
    added_services: string[];
    removed_services: string[];
    p95_ms_before?: number | null;
    p95_ms_after?: number | null;
    p95_delta_ms?: number | null;
    new_patterns?: string[];
    resolved_patterns?: string[];
  } | null;
  security_diff?: {
    item_count_before: number;
    item_count_after: number;
    private_key_delta: number;
    expired_delta: number;
    weak_findings_delta: number;
    added_items: string[];
    removed_items: string[];
    modified_items?: string[];
    breaking_changes?: string[];
  } | null;
  network_diff?: {
    record_count_before: number;
    record_count_after: number;
    bytes_delta: number;
    ip_findings_delta: number;
    insecure_delta: number;
    added_endpoints: string[];
    removed_endpoints: string[];
  } | null;
  devops_diff?: {
    item_count_before: number;
    item_count_after: number;
    unpinned_delta: number;
    secrets_delta: number;
    security_delta: number;
    added_items: string[];
    removed_items: string[];
    modified_items?: string[];
    breaking_changes?: string[];
  } | null;
  finance_diff?: {
    txn_count_before: number;
    txn_count_after: number;
    net_cashflow_delta: number;
    inflow_delta?: number;
    outflow_delta?: number;
    pii_delta: number;
    unbalanced_delta: number;
    category_deltas?: [string, number][];
    added_txns: string[];
    removed_txns: string[];
  } | null;
  academic_diff?: {
    citations_before: number;
    citations_after: number;
    citations_added: number;
    citations_removed: number;
    citations_changed: number;
    triples_added: number;
    triples_removed: number;
    nodes_delta: number;
    edges_delta: number;
    sections_delta: number;
    doi_delta: number;
    added_keys: string[];
    removed_keys: string[];
  } | null;
  ml_diff?: {
    tensors_before: number;
    tensors_after: number;
    param_delta: number;
    vram_delta_mb: number;
    examples_delta: number;
    vocab_delta: number;
    pii_delta: number;
    mean_eval_delta?: number | null;
    added_tensors: string[];
    removed_tensors: string[];
  } | null;
  med_diff?: {
    patients_delta: number;
    observations_delta: number;
    abnormal_delta: number;
    channels_delta: number;
    phi_delta: number;
    added_codes: string[];
    removed_codes: string[];
  } | null;
  game_diff?: {
    layers_delta: number;
    frames_delta: number;
    voxels_delta: number;
    regions_delta: number;
    issues_delta: number;
    added_items: string[];
    removed_items: string[];
  } | null;
}

export interface DiffResponse {
  diff: AssetDiff;
  heatmapDataUrl: string | null;
}

export interface AtlasSprite {
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface AtlasManifest {
  width: number;
  height: number;
  sprites: AtlasSprite[];
}

export interface AssetPolicy {
  max_bytes?: number | null;
  max_width?: number | null;
  max_height?: number | null;
  forbid_hidden_layers: boolean;
  forbid_animations: boolean;
  max_triangles?: number | null;
  max_pages?: number | null;
  forbid_author_metadata?: boolean;
  max_rows?: number | null;
  forbid_pii?: boolean;
  forbid_missing_translations?: boolean;
  forbid_placeholder_mismatches?: boolean;
  forbid_secrets?: boolean;
  max_vertices?: number | null;
  forbid_invalid_coords?: boolean;
  max_coord_decimals?: number | null;
  min_bio_quality?: number | null;
  max_ambiguous_pct?: number | null;
  forbid_water_hetatm?: boolean;
  max_cad_entities?: number | null;
  max_cad_width_mm?: number | null;
  min_cad_feature_mm?: number | null;
  forbid_private_keys?: boolean;
  forbid_expired_certs?: boolean;
  forbid_weak_alg?: boolean;
  forbid_copyleft?: boolean;
  require_valid_chain?: boolean;
  forbid_insecure_ports?: boolean;
  forbid_net_ips?: boolean;
  max_net_records?: number | null;
  forbid_unpinned_images?: boolean;
  forbid_devops_secrets?: boolean;
  require_hardened_devops?: boolean;
  forbid_cyclic_devops_deps?: boolean;
  forbid_fin_pii?: boolean;
  require_balanced_ledger?: boolean;
  forbid_fin_duplicates?: boolean;
  forbid_fin_invalid_ids?: boolean;
  forbid_acad_invalid_ids?: boolean;
  forbid_acad_drafts?: boolean;
  forbid_acad_missing_doi?: boolean;
  forbid_acad_broken_citations?: boolean;
  forbid_ml_pii?: boolean;
  forbid_ml_nan?: boolean;
  forbid_ml_pickle?: boolean;
  max_ml_vram_mb?: number | null;
  forbid_hipaa_phi?: boolean;
  forbid_med_abnormal?: boolean;
  forbid_dicom_private_tags?: boolean;
  forbid_game_hidden_layers?: boolean;
  forbid_game_missing_refs?: boolean;
  max_game_frames?: number | null;
  forbid_telem_errors?: boolean;
  forbid_telem_gps_pii?: boolean;
  forbid_robot_invalid_joints?: boolean;
}

export interface PolicyViolation {
  code: string;
  message: string;
  fixable: boolean;
}

export interface CheckedItemReport {
  name: string;
  format: Format;
  beforeBytes: number;
  afterBytes: number;
  violations: PolicyViolation[];
  fixed: boolean;
  appliedFixes: string[];
  fixedBase64: string | null;
}

export interface AuditReport {
  checkedFiles: number;
  passedFiles: number;
  fixedFiles: number;
  results: CheckedItemReport[];
}

export interface PipelineStep {
  id: string;
  enabled: boolean;
  op: Operation;
}

export interface WorkbenchRule {
  id: string;
  name: string;
  enabled?: boolean;
  formats: Format[];
  when: WhenTriggers;
  steps: PipelineStep[];
  targetFormat: Format | null;
  quality: number;
  fanout: FanoutBranch[];
}

export interface QueuedAsset {
  id: string;
  name: string;
  filePath?: string;
  bytesBase64?: string;
  inspection: AssetInspection;
  previewDataUrl: string | null;
  lastExportSummary?: string;
}

export interface SavedRecipePreset {
  id: string;
  name: string;
  description: string;
  builtin?: boolean;
  targetFormat: Format | null;
  quality: number;
  ops: Operation[];
  fanout?: FanoutBranch[];
}

export interface WatchLogEntry {
  id: string;
  status: "ok" | "error";
  input: string;
  output: string | null;
  detail: string;
  elapsedMs: number | null;
  timestamp: string;
}

export interface WatchStatus {
  running: boolean;
  watchDir: string | null;
  outputDir: string | null;
}

export interface MacOsCapabilities {
  isMacos: boolean;
  hasSips: boolean;
  hasAfconvert: boolean;
  hasQlmanage: boolean;
  hasShortcuts: boolean;
  hasLaunchctl: boolean;
  servicesDir: string | null;
  launchAgentsDir: string | null;
}

export interface BundleReceiptFile {
  path: string;
  format: string;
  input_bytes: number;
  output_bytes: number;
  sha256: string;
}

export interface BundleReceipt {
  generator: string;
  file_count: number;
  total_input_bytes: number;
  total_output_bytes: number;
  files: BundleReceiptFile[];
}

export interface BundleZipResult {
  zipBase64: string;
  zipBytes: number;
  receipt: BundleReceipt;
}

export interface ExplodeZipResult {
  sourceFormat: Format;
  zipBase64: string;
  zipBytes: number;
  receipt: BundleReceipt;
}

export interface ExportHistoryEntry {
  id: string;
  timestamp: string;
  label: string;
  kind: "single" | "zip";
  fileName: string;
  format: Format | "zip";
  inputBytes: number;
  outputBytes: number;
  zipBase64?: string | null;
  dataUrl?: string | null;
  rawBase64?: string | null;
  textSnippet?: string | null;
  receipt?: BundleReceipt | null;
}

export interface CompiledRuleFanout {
  ops: Operation[];
  export: OutputSpec;
}

export interface CompiledRecipeRule {
  name: string;
  when: {
    glob?: string | null;
    formats?: Format[];
    min_width?: number | null;
    has_hidden_layers?: boolean | null;
    has_animations?: boolean | null;
  };
  ops: Operation[];
  export: OutputSpec;
  exports?: CompiledRuleFanout[];
}

export interface CompiledIntent {
  recipe: {
    name: string;
    description?: string | null;
    rules: CompiledRecipeRule[];
  };
  summary: string;
  yaml: string;
}
