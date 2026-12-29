//! `export2-core`: programmable file automation and cross-media pipeline engine.
//!
//! Supports deterministic inspection, rule-based transformation, and format conversion across:
//! - **2D Raster:** PNG, JPEG, WebP, GIF
//! - **Design:** Adobe PSD (layer inspection, selective stripping, flattening, compositing)
//! - **Vector:** SVG (group stripping/flattening, color rewriting, metadata stripping, rasterization)
//! - **Animation:** Lottie JSON (layer stripping, keyframe & fill/stroke recoloring, compaction)
//! - **3D:** GLB & glTF 2.0 (node & animation stripping, linear-accurate PBR material recoloring,
//!   embedded texture resizing, GLB ↔ glTF conversion)

pub mod bundle;
pub mod check;
pub mod color;
pub mod combine;
pub mod diff;
pub mod error;
pub mod explode;
pub mod format;
pub mod inspect;
pub mod macos;
pub mod nl;
pub mod pipeline;
pub mod recipe;
#[cfg(feature = "native")]
pub mod watch;

mod engines;

pub use crate::bundle::{BundleEntry, BundleReceipt, ReceiptFile, create_zip_bundle, sha256_hex};
pub use crate::check::{
    AssetPolicy, CheckReport, CheckedBytesResult, CheckedFile, PolicyViolation, check_bytes,
};
pub use crate::nl::{CompiledIntent, compile_natural_language_recipe};
#[cfg(feature = "native")]
pub use crate::check::check_path;
pub use crate::color::Rgba;
pub use crate::combine::{
    AtlasManifest, AtlasSprite, CombineInput, assemble_apng_bytes, assemble_gif_bytes,
    contact_sheet_bytes, pack_atlas_bytes,
};
#[cfg(feature = "native")]
pub use crate::combine::{assemble_gif, contact_sheet, pack_atlas};
pub use crate::diff::{
    AcademicDiff, ArchiveDiff, AssetDiff, DevopsDiff, DiffResult, FinanceDiff, GameDiff, LogDiff,
    MedDiff, MlDiff, NetworkDiff, SecurityDiff, TelemetryDiff, WebDiff, diff_bytes,
};
#[cfg(feature = "native")]
pub use crate::diff::diff_files;
pub use crate::engines::academic::merge_academic;
pub use crate::engines::archive::merge_archives;
pub use crate::engines::bio::merge_bio;
pub use crate::engines::cad::merge_cad;
pub use crate::engines::data::merge_data_to_xlsx;
pub use crate::engines::devops::merge_devops;
pub use crate::engines::document::{merge_documents_to_pdf, merge_pdfs};
pub use crate::engines::finance::merge_finance;
pub use crate::engines::game::merge_game;
pub use crate::engines::geo::merge_geo;
pub use crate::engines::localization::merge_localizations;
pub use crate::engines::logs::merge_logs;
pub use crate::engines::med::merge_med;
pub use crate::engines::ml::merge_ml;
pub use crate::engines::music::merge_music;
pub use crate::engines::network::merge_network;
pub use crate::engines::security::merge_security;
pub use crate::engines::telemetry::merge_telemetry;
pub use crate::engines::web::merge_web;
pub use crate::error::{Error, Result};
pub use crate::explode::{ExplodedBundle, explode_bytes};
pub use crate::format::{Format, MediaKind};
pub use crate::inspect::{
    AcademicInfo, AcademicItemPreview, AnimationInfo, ArchiveEntryPreview, ArchiveInfo,
    AssetInspection, BioInfo, BioRecordPreview,
    CadInfo, CadLayerPreview, CatalogPreviewRow, DataColumnInfo, DataInfo, DevopsInfo,
    DevopsItemPreview, DocumentInfo, FinanceInfo, FinanceTxnPreview, GameInfo, GameItemPreview,
    GeoFeaturePreview, GeoInfo, LayerInfo, LocalizationInfo, LogEntryPreview, LogInfo, MaterialInfo,
    MedInfo, MedItemPreview, MlInfo, MlItemPreview, MusicInfo, MusicTrackPreview, NetworkInfo, NetworkRecordPreview, PhotoInfo, Scene3dInfo,
    SecurityInfo, SecurityItemPreview, SubtitleCuePreview, SubtitleInfo, TelemetryInfo,
    TelemetryItemPreview, VideoInfo, WebInfo, WebItemPreview,
};
pub use crate::macos::{
    AneInferResult, AppleMlProbe, MacOsCapabilities, VisionClassifyResult, VisionLabel,
    VisionOcrBlock, VisionOcrResult, generate_folder_action_applescript,
    generate_launch_agent_plist, generate_quick_action_files, generate_raycast_script,
    generate_shortcuts_snippet, probe_capabilities,
};
pub use crate::pipeline::{
    ExecutionMode, ProcessOptions, ProcessedAsset, inspect_bytes, process_bytes,
    process_bytes_with_options,
};
#[cfg(feature = "native")]
pub use crate::pipeline::{
    BatchReport, FileFailure, FileReport, inspect_file, process_file,
    process_file_with_options_and_progress, process_file_with_progress, run_adhoc, run_recipe,
    run_recipe_on_file, run_recipe_on_file_fanout, run_recipe_with_options,
};
pub use crate::recipe::{
    Anchor, AspectFrameMode, ChannelPackMode, ColorSwap, DEFAULT_COLOR_TOLERANCE, DitherMode,
    FanoutTarget, LayerTarget, MatchFilter, Operation, OutputSpec, Recipe, ResizeMode, Rule,
    TonemapMode, VideoCodec, VideoPreset,
};
#[cfg(feature = "native")]
pub use crate::engines::video_native::{
    ChunkedEncodeReport, CmafPackageReport, HlsLadderReport, SceneDetectReport, SpriteVttReport,
    VideoAccelInfo, VideoExecConfig, VideoProgress, VideoQualityMetrics, capture_live_stream,
    concat_videos, detect_video_scenes, export_cmaf_dash_hls, export_hls_ladder,
    export_video_sprites_vtt, ffmpeg_bin, ffprobe_bin, inspect_video_file_native, is_stream_url,
    measure_video_quality, probe_video_accel, process_video_file_native,
    process_video_file_native_with_config, split_video_segments, transcode_video_chunked,
};
#[cfg(feature = "native")]
pub use crate::watch::{
    MultiWatchConfig, MultiWatchEntry, WatchEvent, watch_folder, watch_multiple,
};
