//! Hardware-accelerated native video & compressed-audio transcoder.
//!
//! Automatically detects GPU / Media Engine encoders (`h264_videotoolbox`, `hevc_videotoolbox`,
//! `prores_videotoolbox`, `h264_nvenc`, `hevc_nvenc`, `av1_nvenc`, `h264_qsv`, `h264_vaapi`),
//! streams directly file-to-file (`input_path -> output_path`) with zero full-file RAM buffering
//! and live `-progress pipe:1` reporting, supports zero-copy stream remuxing (`-c copy +faststart`),
//! `HandBrake` presets, true 2-pass ABR, HDR->SDR tonemapping, 10-bit & `-hwaccel` decode,
//! multi-track audio/subtitle selection & soft muxing, embedded subtitle extraction,
//! multi-clip concat/xfade, adaptive HLS ladders, lossless segment splitting, and PSNR/SSIM/VMAF diff.

#![expect(
    clippy::too_many_lines,
    clippy::struct_excessive_bools,
    reason = "single cohesive hardware-probing, streaming runner, and ffmpeg filter-graph compiler"
)]

use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::engines::{palette, subtitle};
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AnimationInfo, AssetInspection, VideoInfo};
use crate::recipe::{Anchor, Operation, VideoCodec, VideoPreset};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);
static ACCEL_PROBE: OnceLock<VideoAccelInfo> = OnceLock::new();

/// Probed hardware and software video transcoding capabilities on the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoAccelInfo {
    /// Whether `ffmpeg` is installed and executable.
    pub ffmpeg_available: bool,
    /// Detected hardware backend (`"videotoolbox"`, `"nvenc"`, `"qsv"`, `"vaapi"`, or `"software"`).
    pub backend: String,
    /// Fastest available H.264 encoder (e.g. `"h264_videotoolbox"` or `"libx264"`).
    pub h264_encoder: Option<String>,
    /// Fastest available H.265/HEVC encoder (e.g. `"hevc_videotoolbox"` or `"libx265"`).
    pub hevc_encoder: Option<String>,
    /// Fastest available AV1 encoder (e.g. `"av1_nvenc"` or `"libsvtav1"`).
    pub av1_encoder: Option<String>,
    /// Fastest available Apple `ProRes` encoder (e.g. `"prores_videotoolbox"` or `"prores_ks"`).
    pub prores_encoder: Option<String>,
    /// Fastest available VP9 encoder (`"libvpx-vp9"`).
    pub vp9_encoder: Option<String>,
}

/// Real-time transcode progress snapshot parsed from `ffmpeg -progress pipe:1`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoProgress {
    /// Completion percentage (`0.0..=100.0`) when source duration is known.
    pub percent: Option<f32>,
    /// Encoded output media timestamp in seconds.
    pub out_time_secs: f64,
    /// Current encode speed in frames per second.
    pub fps: f32,
    /// Realtime speed multiplier (e.g. `"3.42x"`).
    pub speed: String,
    /// Active pipeline stage (`"pass1"`, `"transcode"`, `"remux"`, `"done"`).
    pub stage: String,
}

/// Objective perceptual video quality metrics comparing a reference and transcoded video.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoQualityMetrics {
    /// Average Peak Signal-to-Noise Ratio in dB (higher is better; `> 40 dB` is visually transparent).
    pub psnr_db: Option<f64>,
    /// Structural Similarity Index (`0.0..=1.0`, higher is better; `> 0.97` is visually transparent).
    pub ssim: Option<f64>,
    /// Netflix VMAF perceptual score (`0.0..=100.0`), populated when `libvmaf` is compiled into `FFmpeg`.
    pub vmaf: Option<f64>,
}

/// Resolves the `ffmpeg` binary path (`EXPORT2_FFMPEG_PATH` env override or `"ffmpeg"`).
#[must_use]
pub fn ffmpeg_bin() -> String {
    std::env::var("EXPORT2_FFMPEG_PATH")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ffmpeg".to_owned())
}

/// Resolves the `ffprobe` binary path (`EXPORT2_FFPROBE_PATH` env override or `"ffprobe"`).
#[must_use]
pub fn ffprobe_bin() -> String {
    std::env::var("EXPORT2_FFPROBE_PATH")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ffprobe".to_owned())
}

/// Returns `true` when `path_str` is a network stream URL (`http://`, `https://`, `rtmp://`,
/// `rtsp://`, `srt://`, `s3://`) or stdin/stdout pipe (`"-"`).
#[must_use]
pub fn is_stream_url(path_str: &str) -> bool {
    let s = path_str.trim();
    s == "-"
        || s.starts_with("http://")
        || s.starts_with("https://")
        || s.starts_with("rtmp://")
        || s.starts_with("rtmps://")
        || s.starts_with("rtsp://")
        || s.starts_with("srt://")
        || s.starts_with("s3://")
}

/// Execution guardrails for headless native video jobs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoExecConfig {
    /// Optional wall-clock timeout in seconds before killing a stuck `ffmpeg` process.
    pub timeout_secs: Option<u64>,
    /// Optional per-process `FFmpeg` thread cap (`-threads N`).
    pub threads: Option<u32>,
    /// When `true`, encode to a sibling temp file and atomically rename into place on success.
    pub atomic_write: bool,
}

/// Report returned by [`export_hls_ladder`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HlsLadderReport {
    /// Path to the generated master `.m3u8` adaptive playlist.
    pub master_playlist: PathBuf,
    /// Generated rendition labels (e.g. `["1080p", "720p", "480p"]`).
    pub renditions: Vec<String>,
    /// Total `.ts` media segments emitted across all renditions.
    pub segment_count: usize,
}

/// Report returned by [`detect_video_scenes`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneDetectReport {
    /// Extracted scene-change keyframe image paths.
    pub scene_frames: Vec<PathBuf>,
    /// Scene-change timestamps in seconds.
    pub timestamps_secs: Vec<f64>,
    /// Sharp non-black hero thumbnail path generated alongside scene cuts.
    pub hero_thumbnail: Option<PathBuf>,
}

/// Report returned by [`export_video_sprites_vtt`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpriteVttReport {
    /// Path to the tiled JPEG sprite sheet (`sprites.jpg`).
    pub sprite_image: PathBuf,
    /// Path to the player-ready `WebVTT` hover-scrub cues (`thumbs.vtt`).
    pub vtt_file: PathBuf,
    /// Number of thumbnail cues generated.
    pub cue_count: usize,
    /// Grid columns and rows.
    pub columns: u32,
    /// Grid rows.
    pub rows: u32,
}

/// Report returned by [`export_cmaf_dash_hls`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CmafPackageReport {
    /// Path to the MPEG-DASH manifest (`manifest.mpd`).
    pub dash_manifest: PathBuf,
    /// Path to the CMAF HLS master playlist (`master.m3u8`).
    pub hls_playlist: Option<PathBuf>,
    /// Number of `.m4s` / `.mp4` CMAF segment files generated.
    pub segment_count: usize,
}

/// Report returned by [`transcode_video_chunked`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChunkedEncodeReport {
    /// Final concatenated output video path.
    pub output: PathBuf,
    /// Number of parallel keyframe chunks encoded.
    pub chunk_count: usize,
    /// Number of concurrent worker threads used.
    pub workers: usize,
}

/// Probes host hardware video encoders once and caches the result.
#[must_use]
pub fn probe_video_accel() -> &'static VideoAccelInfo {
    ACCEL_PROBE.get_or_init(|| {
        let Ok(out) = Command::new(ffmpeg_bin())
            .args(["-hide_banner", "-encoders"])
            .output()
        else {
            return VideoAccelInfo {
                ffmpeg_available: false,
                backend: "pure-rust".to_owned(),
                h264_encoder: None,
                hevc_encoder: None,
                av1_encoder: None,
                prores_encoder: None,
                vp9_encoder: None,
            };
        };
        if !out.status.success() {
            return VideoAccelInfo {
                ffmpeg_available: false,
                backend: "pure-rust".to_owned(),
                h264_encoder: None,
                hevc_encoder: None,
                av1_encoder: None,
                prores_encoder: None,
                vp9_encoder: None,
            };
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let has = |enc: &str| text.contains(enc);

        let (backend, h264, hevc, av1, prores) =
            if cfg!(target_os = "macos") && has("h264_videotoolbox") {
                (
                    "videotoolbox",
                    Some("h264_videotoolbox".to_owned()),
                    has("hevc_videotoolbox")
                        .then(|| "hevc_videotoolbox".to_owned())
                        .or_else(|| has("libx265").then(|| "libx265".to_owned())),
                    has("libsvtav1")
                        .then(|| "libsvtav1".to_owned())
                        .or_else(|| has("libaom-av1").then(|| "libaom-av1".to_owned())),
                    has("prores_videotoolbox")
                        .then(|| "prores_videotoolbox".to_owned())
                        .or_else(|| has("prores_ks").then(|| "prores_ks".to_owned())),
                )
            } else if has("h264_nvenc") {
                (
                    "nvenc",
                    Some("h264_nvenc".to_owned()),
                    has("hevc_nvenc")
                        .then(|| "hevc_nvenc".to_owned())
                        .or_else(|| has("libx265").then(|| "libx265".to_owned())),
                    has("av1_nvenc")
                        .then(|| "av1_nvenc".to_owned())
                        .or_else(|| has("libsvtav1").then(|| "libsvtav1".to_owned())),
                    has("prores_ks").then(|| "prores_ks".to_owned()),
                )
            } else if has("h264_qsv") {
                (
                    "qsv",
                    Some("h264_qsv".to_owned()),
                    has("hevc_qsv")
                        .then(|| "hevc_qsv".to_owned())
                        .or_else(|| has("libx265").then(|| "libx265".to_owned())),
                    has("av1_qsv")
                        .then(|| "av1_qsv".to_owned())
                        .or_else(|| has("libsvtav1").then(|| "libsvtav1".to_owned())),
                    has("prores_ks").then(|| "prores_ks".to_owned()),
                )
            } else if has("h264_vaapi") {
                (
                    "vaapi",
                    Some("h264_vaapi".to_owned()),
                    has("hevc_vaapi")
                        .then(|| "hevc_vaapi".to_owned())
                        .or_else(|| has("libx265").then(|| "libx265".to_owned())),
                    has("libsvtav1").then(|| "libsvtav1".to_owned()),
                    has("prores_ks").then(|| "prores_ks".to_owned()),
                )
            } else {
                (
                    "software",
                    has("libx264").then(|| "libx264".to_owned()),
                    has("libx265").then(|| "libx265".to_owned()),
                    has("libsvtav1")
                        .then(|| "libsvtav1".to_owned())
                        .or_else(|| has("libaom-av1").then(|| "libaom-av1".to_owned())),
                    has("prores_ks").then(|| "prores_ks".to_owned()),
                )
            };

        VideoAccelInfo {
            ffmpeg_available: true,
            backend: backend.to_owned(),
            h264_encoder: h264,
            hevc_encoder: hevc,
            av1_encoder: av1,
            prores_encoder: prores,
            vp9_encoder: has("libvpx-vp9").then(|| "libvpx-vp9".to_owned()),
        }
    })
}

/// Decides whether native `FFmpeg` hardware/software acceleration should handle `(source, target, ops)`.
pub(crate) fn should_use_native(source: Format, target: Format, ops: &[Operation]) -> bool {
    if !probe_video_accel().ffmpeg_available {
        return false;
    }
    if target == Format::M3u8
        || target == Format::Html
        || target == Format::Ascii
        || target == Format::Ansi
    {
        return false;
    }
    let compressed_container = matches!(
        source,
        Format::Mp4
            | Format::Mov
            | Format::Mkv
            | Format::Webm
            | Format::M4v
            | Format::ThreeGp
            | Format::Flv
            | Format::Ts
            | Format::Ogv
    ) || matches!(
        target,
        Format::Mp4
            | Format::Mov
            | Format::Mkv
            | Format::Webm
            | Format::M4v
            | Format::ThreeGp
            | Format::Flv
            | Format::Ts
            | Format::Ogv
            | Format::Wav
            | Format::Mp3
            | Format::Opus
            | Format::M4a
            | Format::Flac
    ) || target.is_subtitle();

    let wants_hw_op = ops.iter().any(|op| {
        matches!(
            op,
            Operation::VideoPreset { .. }
                | Operation::VideoCodec { .. }
                | Operation::VideoDeinterlace
                | Operation::VideoBurnSubtitles { .. }
                | Operation::VideoTracks { .. }
                | Operation::VideoMuxSubtitle { .. }
                | Operation::VideoHdrToSdr { .. }
                | Operation::VideoEncodeOpts { .. }
                | Operation::VideoRotate { .. }
                | Operation::VideoCrop { .. }
                | Operation::VideoFade { .. }
                | Operation::VideoCleanup { .. }
                | Operation::VideoReverse { .. }
                | Operation::VideoReplaceAudio { .. }
                | Operation::VideoOverlay { .. }
                | Operation::VideoLoudnorm { .. }
                | Operation::VideoTrimSilence { .. }
                | Operation::TargetSize { .. }
                | Operation::AudioNormalize { .. }
        )
    });
    compressed_container || wants_hw_op
}

/// Native `FFmpeg` audio decoder to 16-bit PCM WAV (powers MP3/OGG/OPUS/M4A/FLAC everywhere).
pub(crate) fn decode_audio_to_wav_native(bytes: &[u8], ext: &str) -> Result<Vec<u8>> {
    if !probe_video_accel().ffmpeg_available {
        return Err(Error::codec("audio", "ffmpeg not available on host"));
    }
    let dir = make_temp_dir("audio_dec")?;
    let in_path = dir.join(format!("input.{ext}"));
    let out_path = dir.join("output.wav");
    fs::write(&in_path, bytes).map_err(|e| Error::io(&in_path, e))?;
    let out = Command::new(ffmpeg_bin())
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-i",
            in_path.to_string_lossy().as_ref(),
            "-vn",
            "-c:a",
            "pcm_s16le",
            out_path.to_string_lossy().as_ref(),
        ])
        .output()
        .map_err(|e| Error::codec("audio", format!("ffmpeg spawn failed: {e}")))?;
    let res = if out.status.success() {
        fs::read(&out_path).map_err(|e| Error::io(&out_path, e))
    } else {
        Err(Error::codec(
            "audio",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ))
    };
    let _ = fs::remove_dir_all(&dir);
    res
}

/// Native `FFmpeg` audio encoder from WAV to MP3 / OGG (Vorbis) / OPUS / M4A / FLAC.
pub(crate) fn encode_audio_from_wav_native(
    wav_bytes: &[u8],
    target: Format,
    quality: Option<u8>,
) -> Result<Vec<u8>> {
    if !probe_video_accel().ffmpeg_available {
        return Err(Error::codec("audio", "ffmpeg not available on host"));
    }
    let dir = make_temp_dir("audio_enc")?;
    let in_path = dir.join("input.wav");
    let out_path = dir.join(format!("output.{}", target.extension()));
    fs::write(&in_path, wav_bytes).map_err(|e| Error::io(&in_path, e))?;
    let bitrate = match quality.unwrap_or(85) {
        0..=45 => "96k",
        46..=75 => "128k",
        76..=90 => "192k",
        _ => "256k",
    };
    let mut args = vec![
        "-y".to_owned(),
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-i".to_owned(),
        in_path.to_string_lossy().into_owned(),
    ];
    match target {
        Format::Mp3 => args.extend(["-c:a".into(), "libmp3lame".into(), "-b:a".into(), bitrate.into()]),
        Format::Ogg => args.extend(["-c:a".into(), "libvorbis".into(), "-b:a".into(), bitrate.into()]),
        Format::Opus => args.extend(["-c:a".into(), "libopus".into(), "-b:a".into(), bitrate.into()]),
        Format::M4a => args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), bitrate.into()]),
        Format::Flac => args.extend(["-c:a".into(), "flac".into()]),
        _ => {}
    }
    args.push(out_path.to_string_lossy().into_owned());

    let out = Command::new(ffmpeg_bin())
        .args(&args)
        .output()
        .map_err(|e| Error::codec("audio", format!("ffmpeg spawn failed: {e}")))?;
    let res = if out.status.success() {
        fs::read(&out_path).map_err(|e| Error::io(&out_path, e))
    } else {
        Err(Error::codec(
            "audio",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ))
    };
    let _ = fs::remove_dir_all(&dir);
    res
}

/// Streams a video directly file-to-file (`input_path -> output_path`) without buffering the full
/// video in RAM, emitting live [`VideoProgress`] updates from `ffmpeg -progress pipe:1`.
pub fn process_video_file_native(
    input_path: &Path,
    output_path: &Path,
    source: Format,
    target: Format,
    ops: &[Operation],
    quality: Option<u8>,
    on_progress: Option<&mut dyn FnMut(VideoProgress)>,
) -> Result<Vec<String>> {
    process_video_file_native_with_config(
        input_path,
        output_path,
        source,
        target,
        ops,
        quality,
        VideoExecConfig::default(),
        on_progress,
    )
}

/// Streams a video directly file-to-file (or from a network URL / stdin pipe) with explicit
/// headless execution guardrails (`timeout_secs`, `threads`, and `atomic_write`).
#[expect(clippy::too_many_arguments, reason = "full streaming pipeline entry point with exec config and callback")]
pub fn process_video_file_native_with_config(
    input_path: &Path,
    output_path: &Path,
    source: Format,
    target: Format,
    ops: &[Operation],
    quality: Option<u8>,
    config: VideoExecConfig,
    mut on_progress: Option<&mut dyn FnMut(VideoProgress)>,
) -> Result<Vec<String>> {
    let out_is_pipe = output_path.as_os_str() == "-";
    if !out_is_pipe
        && let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    let accel = probe_video_accel();
    let work_dir = make_temp_dir("video_stream")?;
    let meta = probe_file_meta(input_path, source);

    let (staged_out, use_atomic) = if config.atomic_write && !out_is_pipe {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let ext = output_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_else(|| target.extension());
        let stem = output_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output");
        let parent = output_path.parent().unwrap_or_else(|| Path::new("."));
        let tmp = parent.join(format!(".{stem}.export2.tmp.{}.{seq}.{ext}", std::process::id()));
        (tmp, true)
    } else {
        (output_path.to_path_buf(), false)
    };

    let res = run_native_pipeline_to_file(
        accel,
        &work_dir,
        input_path,
        &staged_out,
        source,
        target,
        ops,
        quality,
        &meta,
        config,
        &mut on_progress,
    );
    let _ = fs::remove_dir_all(&work_dir);

    match res {
        Ok(log) => {
            if use_atomic {
                fs::rename(&staged_out, output_path).map_err(|e| Error::io(output_path, e))?;
            }
            Ok(log)
        }
        Err(err) => {
            if use_atomic {
                let _ = fs::remove_file(&staged_out);
            }
            Err(err)
        }
    }
}

/// Zero-RAM metadata inspection for video files or network stream URLs using `ffprobe -of json`.
#[must_use]
pub fn inspect_video_file_native(path: &Path, format: Format) -> Option<AssetInspection> {
    let out = Command::new(ffprobe_bin())
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration,size,bit_rate:stream=codec_type,codec_name,width,height,r_frame_rate,nb_frames,pix_fmt:stream_tags=language",
            "-of",
            "json",
            path.to_string_lossy().as_ref(),
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let root: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let fmt_obj = root.get("format");
    let byte_size = fmt_obj
        .and_then(|f| f.get("size"))
        .and_then(serde_json::Value::as_str)
        .and_then(|s| s.parse::<usize>().ok())
        .or_else(|| fs::metadata(path).ok().map(|m| m.len() as usize))
        .unwrap_or(0);
    let duration_secs = fmt_obj
        .and_then(|f| f.get("duration"))
        .and_then(serde_json::Value::as_str)
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d > 0.0);
    let bitrate_kbps = fmt_obj
        .and_then(|f| f.get("bit_rate"))
        .and_then(serde_json::Value::as_str)
        .and_then(|s| s.parse::<u64>().ok())
        .map(|b| (b / 1000) as u32);

    let mut width = None;
    let mut height = None;
    let mut video_codec = None;
    let mut audio_codec = None;
    let mut fps = None;
    let mut frame_count = None;
    let mut pixel_format = None;
    let mut subtitle_tracks = Vec::new();

    if let Some(streams) = root.get("streams").and_then(serde_json::Value::as_array) {
        for st in streams {
            let kind = st
                .get("codec_type")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let cname = st
                .get("codec_name")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            match kind {
                "video" if video_codec.is_none() => {
                    video_codec = cname;
                    width = st
                        .get("width")
                        .and_then(serde_json::Value::as_u64)
                        .map(|v| v as u32);
                    height = st
                        .get("height")
                        .and_then(serde_json::Value::as_u64)
                        .map(|v| v as u32);
                    pixel_format = st
                        .get("pix_fmt")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned);
                    frame_count = st
                        .get("nb_frames")
                        .and_then(serde_json::Value::as_str)
                        .and_then(|s| s.parse::<u64>().ok())
                        .filter(|n| *n > 0);
                    if let Some(rfr) = st.get("r_frame_rate").and_then(serde_json::Value::as_str)
                        && let Some((a, b)) = rfr.split_once('/')
                        && let (Ok(n), Ok(d)) = (a.parse::<f64>(), b.parse::<f64>())
                        && d > 0.0
                        && n > 0.0
                    {
                        fps = Some(((n / d) * 100.0).round() / 100.0);
                    }
                }
                "audio" if audio_codec.is_none() => {
                    audio_codec = cname;
                }
                "subtitle" => {
                    let lang = st
                        .get("tags")
                        .and_then(|t| t.get("language"))
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("und");
                    let label = cname.unwrap_or_else(|| "sub".to_owned());
                    subtitle_tracks.push(format!("{label}:{lang}"));
                }
                _ => {}
            }
        }
    }

    if frame_count.is_none()
        && let (Some(d), Some(f)) = (duration_secs, fps)
    {
        frame_count = Some((d * f).round().max(1.0) as u64);
    }

    let mut info = AssetInspection::new(format, byte_size);
    info.kind = MediaKind::Video;
    info.width = width;
    info.height = height;
    if fps.is_some() || frame_count.is_some() || duration_secs.is_some() {
        info.animation = Some(AnimationInfo {
            fps,
            frames: frame_count.map(|f| f as f64),
            duration_secs,
            clips: video_codec.clone().into_iter().collect(),
        });
    }
    info.video = Some(VideoInfo {
        container: format.to_string(),
        video_codec,
        audio_codec: audio_codec.clone(),
        fps,
        frame_count,
        duration_secs,
        bitrate_kbps,
        has_audio: audio_codec.is_some(),
        subtitle_tracks,
        faststart: None,
        pixel_format,
    });
    Some(info)
}

/// Hardware-accelerated native video transcoding for in-memory buffers (`process_bytes`).
pub(crate) fn process_native(
    source: Format,
    bytes: &[u8],
    target: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let accel = probe_video_accel();
    let dir = make_temp_dir("video")?;
    let in_path = dir.join(format!("input.{}", source.extension()));
    let out_ext = target.extension();
    let out_path = dir.join(format!("output.{out_ext}"));
    fs::write(&in_path, bytes).map_err(|e| Error::io(&in_path, e))?;

    let info = crate::engines::video::inspect(source, bytes);
    let meta = ProbedVideoMeta {
        duration_secs: info.video.as_ref().and_then(|v| v.duration_secs),
        fps: info.video.as_ref().and_then(|v| v.fps),
        frame_count: info.video.as_ref().and_then(|v| v.frame_count),
    };
    let mut no_cb: Option<&mut dyn FnMut(VideoProgress)> = None;
    let log_res = run_native_pipeline_to_file(
        accel,
        &dir,
        &in_path,
        &out_path,
        source,
        target,
        ops,
        quality,
        &meta,
        VideoExecConfig::default(),
        &mut no_cb,
    );
    let result = match log_res {
        Ok(log) => {
            let out_bytes = fs::read(&out_path).map_err(|e| Error::io(&out_path, e))?;
            Ok((out_bytes, log))
        }
        Err(err) => Err(err),
    };
    let _ = fs::remove_dir_all(&dir);
    result
}

/// Joins multiple video clips into one output: uses lossless `-f concat -c copy` when `transition`
/// is `None`, or smooth `xfade` + `acrossfade` transitions when specified (e.g. `"fade"`, `"wipeleft"`).
pub fn concat_videos(
    inputs: &[PathBuf],
    output: &Path,
    transition: Option<&str>,
    transition_secs: f32,
) -> Result<Vec<String>> {
    if !probe_video_accel().ffmpeg_available {
        return Err(Error::codec("video", "concat requires ffmpeg on host"));
    }
    if inputs.len() < 2 {
        return Err(Error::InvalidRecipe {
            detail: "video-concat requires at least 2 input clips".to_owned(),
        });
    }
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    let dir = make_temp_dir("concat")?;
    let mut log = Vec::new();

    if let Some(xfade_name) = transition.filter(|t| !t.trim().is_empty() && *t != "none") {
        let d = f64::from(transition_secs.clamp(0.1, 4.0));
        let mut args = vec![
            "-y".to_owned(),
            "-hide_banner".to_owned(),
            "-loglevel".to_owned(),
            "error".to_owned(),
        ];
        let mut durations = Vec::with_capacity(inputs.len());
        for p in inputs {
            args.extend(["-i".into(), p.to_string_lossy().into_owned()]);
            let meta = probe_file_meta(p, Format::Mp4);
            durations.push(meta.duration_secs.unwrap_or(2.0).max(d + 0.1));
        }

        // Build chained xfade filter graph across N inputs
        let mut graph = String::new();
        let mut offset = (durations[0] - d).max(0.0);
        let mut prev_label = "[0:v]".to_owned();
        for (i, &dur) in durations.iter().enumerate().skip(1) {
            let out_lbl = if i + 1 == inputs.len() {
                "[vout]".to_owned()
            } else {
                format!("[v{i}]")
            };
            let _ = write!(
                graph,
                "{prev_label}[{i}:v]xfade=transition={xfade_name}:duration={d:.3}:offset={offset:.3}{out_lbl};"
            );
            prev_label = out_lbl;
            offset += (dur - d).max(0.1);
        }
        if graph.ends_with(';') {
            graph.pop();
        }
        let accel = probe_video_accel();
        let (mut vcodec, _) = pick_video_encoder(accel, Format::Mp4, VideoCodec::H264, true);
        let build_xfade_args = |enc: &str| {
            let mut a = args.clone();
            a.extend([
                "-filter_complex".into(),
                graph.clone(),
                "-map".into(),
                "[vout]".into(),
                "-c:v".into(),
                enc.to_owned(),
                "-pix_fmt".into(),
                "yuv420p".into(),
                "-movflags".into(),
                "+faststart".into(),
                output.to_string_lossy().into_owned(),
            ]);
            a
        };
        let mut res = run_ffmpeg(&build_xfade_args(&vcodec));
        if res.is_err() && vcodec != "libx264" {
            "libx264".clone_into(&mut vcodec);
            res = run_ffmpeg(&build_xfade_args(&vcodec));
        }
        let _ = fs::remove_dir_all(&dir);
        res?;
        log.push(format!(
            "concat {} clips with `{xfade_name}` ({d:.2}s) xfade ({vcodec})",
            inputs.len()
        ));
        return Ok(log);
    }

    // Lossless zero-reencode concat demuxer
    let list_path = dir.join("concat.txt");
    let mut list_body = String::new();
    for p in inputs {
        let abs = fs::canonicalize(p).unwrap_or_else(|_| p.clone());
        let escaped = abs.to_string_lossy().replace('\'', "'\\''");
        let _ = writeln!(list_body, "file '{escaped}'");
    }
    fs::write(&list_path, list_body.as_bytes()).map_err(|e| Error::io(&list_path, e))?;

    let args = vec![
        "-y".to_owned(),
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-f".to_owned(),
        "concat".to_owned(),
        "-safe".to_owned(),
        "0".to_owned(),
        "-i".to_owned(),
        list_path.to_string_lossy().into_owned(),
        "-c".to_owned(),
        "copy".to_owned(),
        "-movflags".to_owned(),
        "+faststart".to_owned(),
        output.to_string_lossy().into_owned(),
    ];
    let res = run_ffmpeg(&args);
    let _ = fs::remove_dir_all(&dir);
    res?;
    log.push(format!("lossless concat {} clips (-c copy)", inputs.len()));
    Ok(log)
}

/// Generates a real multi-rendition HLS adaptive bitrate ladder (`master.m3u8` + rendition playlists
/// and `.ts` segments) inside `output_dir`.
pub fn export_hls_ladder(
    input_path: &Path,
    output_dir: &Path,
    segment_secs: u32,
) -> Result<HlsLadderReport> {
    if !probe_video_accel().ffmpeg_available {
        return Err(Error::codec("hls", "HLS ladder export requires ffmpeg on host"));
    }
    fs::create_dir_all(output_dir).map_err(|e| Error::io(output_dir, e))?;
    let seg = segment_secs.clamp(2, 15);
    let accel = probe_video_accel();
    let (vcodec, _) = pick_video_encoder(accel, Format::Mp4, VideoCodec::H264, true);

    let tiers: &[(&str, u32, u32, &str, u32)] = &[
        ("1080p", 1920, 1080, "5000k", 5_200_000),
        ("720p", 1280, 720, "2800k", 2_950_000),
        ("480p", 854, 480, "1400k", 1_520_000),
    ];

    let mut master = String::from("#EXTM3U\n#EXT-X-VERSION:3\n");
    let mut renditions = Vec::new();
    let mut total_segments = 0usize;

    for (label, max_w, max_h, br, bw) in tiers {
        let sub_dir = output_dir.join(label);
        fs::create_dir_all(&sub_dir).map_err(|e| Error::io(&sub_dir, e))?;
        let playlist = sub_dir.join("index.m3u8");
        let seg_pat = sub_dir.join("seg_%03d.ts");
        let vf = format!(
            "scale='min({max_w},iw)':'min({max_h},ih)':force_original_aspect_ratio=decrease,scale=trunc(iw/2)*2:trunc(ih/2)*2"
        );
        let make_hls_args = |enc: &str| {
            vec![
                "-y".to_owned(),
                "-hide_banner".to_owned(),
                "-loglevel".to_owned(),
                "error".to_owned(),
                "-i".to_owned(),
                input_path.to_string_lossy().into_owned(),
                "-vf".to_owned(),
                vf.clone(),
                "-c:v".to_owned(),
                enc.to_owned(),
                "-b:v".to_owned(),
                (*br).to_owned(),
                "-pix_fmt".to_owned(),
                "yuv420p".to_owned(),
                "-c:a".to_owned(),
                "aac".to_owned(),
                "-b:a".to_owned(),
                "128k".to_owned(),
                "-hls_time".to_owned(),
                seg.to_string(),
                "-hls_playlist_type".to_owned(),
                "vod".to_owned(),
                "-hls_segment_filename".to_owned(),
                seg_pat.to_string_lossy().into_owned(),
                playlist.to_string_lossy().into_owned(),
            ]
        };
        let mut ok = run_ffmpeg(&make_hls_args(&vcodec)).is_ok();
        if !ok && vcodec != "libx264" {
            ok = run_ffmpeg(&make_hls_args("libx264")).is_ok();
        }
        if ok {
            let segs = fs::read_dir(&sub_dir).map_or(0, |rd| {
                rd.filter_map(std::result::Result::ok)
                    .filter(|e| e.path().extension().is_some_and(|x| x == "ts"))
                    .count()
            });
            total_segments += segs;
            renditions.push((*label).to_owned());
            let _ = writeln!(
                master,
                "#EXT-X-STREAM-INF:BANDWIDTH={bw},RESOLUTION={max_w}x{max_h}\n{label}/index.m3u8"
            );
        }
    }

    if renditions.is_empty() {
        return Err(Error::codec("hls", "failed to generate HLS ladder renditions"));
    }
    let master_path = output_dir.join("master.m3u8");
    fs::write(&master_path, master.as_bytes()).map_err(|e| Error::io(&master_path, e))?;
    Ok(HlsLadderReport {
        master_playlist: master_path,
        renditions,
        segment_count: total_segments,
    })
}

/// Splits a video into keyframe-aligned lossless segments of `segment_secs` seconds each.
pub fn split_video_segments(
    input_path: &Path,
    output_dir: &Path,
    segment_secs: u32,
) -> Result<Vec<PathBuf>> {
    if !probe_video_accel().ffmpeg_available {
        return Err(Error::codec("video", "splitting video requires ffmpeg on host"));
    }
    fs::create_dir_all(output_dir).map_err(|e| Error::io(output_dir, e))?;
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4");
    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("clip");
    let pattern = output_dir.join(format!("{stem}_part_%03d.{ext}"));
    let args = vec![
        "-y".to_owned(),
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-i".to_owned(),
        input_path.to_string_lossy().into_owned(),
        "-c".to_owned(),
        "copy".to_owned(),
        "-map".to_owned(),
        "0".to_owned(),
        "-f".to_owned(),
        "segment".to_owned(),
        "-segment_time".to_owned(),
        segment_secs.max(1).to_string(),
        "-reset_timestamps".to_owned(),
        "1".to_owned(),
        pattern.to_string_lossy().into_owned(),
    ];
    run_ffmpeg(&args)?;
    let mut parts: Vec<PathBuf> = fs::read_dir(output_dir)
        .map_err(|e| Error::io(output_dir, e))?
        .filter_map(std::result::Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&format!("{stem}_part_")))
        })
        .collect();
    parts.sort();
    Ok(parts)
}

/// Computes objective video quality metrics (PSNR, SSIM, and VMAF when supported by `FFmpeg`)
/// between a `reference` source video and a `distorted` transcoded output.
pub fn measure_video_quality(reference: &Path, distorted: &Path) -> Result<VideoQualityMetrics> {
    if !probe_video_accel().ffmpeg_available {
        return Err(Error::codec("video", "quality metrics require ffmpeg on host"));
    }
    // Single-pass SSIM + PSNR via split filtergraph
    let out = Command::new(ffmpeg_bin())
        .args([
            "-hide_banner",
            "-i",
            distorted.to_string_lossy().as_ref(),
            "-i",
            reference.to_string_lossy().as_ref(),
            "-lavfi",
            "[0:v]split[d1][d2];[1:v]split[r1][r2];[d1][r1]ssim;[d2][r2]psnr",
            "-f",
            "null",
            "-",
        ])
        .output()
        .map_err(|e| Error::codec("video", format!("ffmpeg spawn failed: {e}")))?;

    let stderr = String::from_utf8_lossy(&out.stderr);
    let psnr_db = stderr
        .lines()
        .rev()
        .find_map(|l| l.split("average:").nth(1))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|v| {
            if v.eq_ignore_ascii_case("inf") {
                Some(99.99)
            } else {
                v.parse::<f64>().ok()
            }
        });
    let ssim = stderr
        .lines()
        .rev()
        .find_map(|l| l.split("All:").nth(1))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|v| v.parse::<f64>().ok());

    // Optional VMAF probe if libvmaf is compiled into host FFmpeg
    let vmaf = Command::new(ffmpeg_bin())
        .args([
            "-hide_banner",
            "-i",
            distorted.to_string_lossy().as_ref(),
            "-i",
            reference.to_string_lossy().as_ref(),
            "-lavfi",
            "libvmaf",
            "-f",
            "null",
            "-",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            let s = String::from_utf8_lossy(&o.stderr);
            s.lines()
                .rev()
                .find_map(|l| l.split("VMAF score:").nth(1))
                .and_then(|r| r.split_whitespace().next())
                .and_then(|v| v.parse::<f64>().ok())
        });

    Ok(VideoQualityMetrics {
        psnr_db,
        ssim,
        vmaf,
    })
}

fn sanitize_f32(v: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback.clamp(min, max)
    }
}

/// Detects scene changes, extracts keyframe stills (`scene_001.jpg`, ...), and renders a sharp
/// non-black `hero_thumbnail.jpg` into `output_dir`.
pub fn detect_video_scenes(
    input_path: &Path,
    output_dir: &Path,
    threshold: f32,
    max_frames: usize,
) -> Result<SceneDetectReport> {
    if !probe_video_accel().ffmpeg_available {
        return Err(Error::codec("video", "scene detection requires ffmpeg on host"));
    }
    fs::create_dir_all(output_dir).map_err(|e| Error::io(output_dir, e))?;
    let thr = sanitize_f32(threshold, 0.3, 0.05, 0.95);
    let max_n = max_frames.clamp(1, 200);
    let out_pat = output_dir.join("scene_%03d.jpg");
    let vf = format!("select='gt(scene,{thr:.3})',showinfo");
    let out = Command::new(ffmpeg_bin())
        .args([
            "-y",
            "-hide_banner",
            "-i",
            input_path.to_string_lossy().as_ref(),
            "-vf",
            &vf,
            "-vsync",
            "vfr",
            "-frames:v",
            &max_n.to_string(),
            "-q:v",
            "3",
            out_pat.to_string_lossy().as_ref(),
        ])
        .output()
        .map_err(|e| Error::codec("video", format!("ffmpeg scene detect failed: {e}")))?;

    let stderr = String::from_utf8_lossy(&out.stderr);
    let mut timestamps_secs = Vec::new();
    for line in stderr.lines() {
        if let Some(rest) = line.split("pts_time:").nth(1)
            && let Some(tok) = rest.split_whitespace().next()
            && let Ok(ts) = tok.parse::<f64>()
            && ts.is_finite()
        {
            timestamps_secs.push(ts);
        }
    }

    let mut scene_frames: Vec<PathBuf> = fs::read_dir(output_dir)
        .map_err(|e| Error::io(output_dir, e))?
        .filter_map(std::result::Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("scene_"))
                && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("jpg"))
        })
        .collect();
    scene_frames.sort();

    let hero_path = output_dir.join("hero_thumbnail.jpg");
    let hero_ok = run_ffmpeg(&[
        "-y".to_owned(),
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-i".to_owned(),
        input_path.to_string_lossy().into_owned(),
        "-vf".to_owned(),
        "thumbnail=24".to_owned(),
        "-frames:v".to_owned(),
        "1".to_owned(),
        "-q:v".to_owned(),
        "2".to_owned(),
        hero_path.to_string_lossy().into_owned(),
    ])
    .is_ok();

    Ok(SceneDetectReport {
        scene_frames,
        timestamps_secs,
        hero_thumbnail: hero_ok.then_some(hero_path),
    })
}

/// Generates a tiled JPEG sprite sheet (`sprites.jpg`) and player-ready `WebVTT` hover-scrub file
/// (`thumbs.vtt`) with `#xywh=x,y,w,h` coordinates for web video players.
pub fn export_video_sprites_vtt(
    input_path: &Path,
    output_dir: &Path,
    interval_secs: f32,
    columns: u32,
    thumb_width: u32,
) -> Result<SpriteVttReport> {
    if !probe_video_accel().ffmpeg_available {
        return Err(Error::codec("video", "sprite VTT export requires ffmpeg on host"));
    }
    fs::create_dir_all(output_dir).map_err(|e| Error::io(output_dir, e))?;
    let step = f64::from(sanitize_f32(interval_secs, 2.0, 0.2, 60.0));
    let cols = columns.clamp(1, 20);
    let tw = (thumb_width.clamp(64, 640)) & !1;
    let meta = probe_file_meta(input_path, Format::Mp4);
    let dur = meta.duration_secs.unwrap_or(10.0).max(step);
    let est_cues = ((dur / step).ceil() as u32).clamp(1, cols * 40);
    let rows = est_cues.div_ceil(cols).max(1);

    let src_info = inspect_video_file_native(input_path, Format::Mp4);
    let (src_w, src_h) = src_info
        .as_ref()
        .and_then(|i| Some((i.width?, i.height?)))
        .unwrap_or((16, 9));
    let th = (((f64::from(tw) * f64::from(src_h)) / f64::from(src_w.max(1))).round() as u32)
        .max(2)
        & !1;

    let sprite_path = output_dir.join("sprites.jpg");
    let vf = format!("fps=1/{step:.3},scale={tw}:{th},tile={cols}x{rows}");
    run_ffmpeg(&[
        "-y".to_owned(),
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-i".to_owned(),
        input_path.to_string_lossy().into_owned(),
        "-vf".to_owned(),
        vf,
        "-frames:v".to_owned(),
        "1".to_owned(),
        "-q:v".to_owned(),
        "4".to_owned(),
        sprite_path.to_string_lossy().into_owned(),
    ])?;

    let mut vtt = String::from("WEBVTT\n\n");
    for idx in 0..est_cues {
        let t0 = f64::from(idx) * step;
        let t1 = (t0 + step).min(dur.max(t0 + 0.1));
        let col = idx % cols;
        let row = idx / cols;
        let x = col * tw;
        let y = row * th;
        let _ = writeln!(
            vtt,
            "{} --> {}\nsprites.jpg#xywh={x},{y},{tw},{th}\n",
            fmt_vtt_ts(t0),
            fmt_vtt_ts(t1)
        );
    }
    let vtt_path = output_dir.join("thumbs.vtt");
    fs::write(&vtt_path, vtt.as_bytes()).map_err(|e| Error::io(&vtt_path, e))?;

    Ok(SpriteVttReport {
        sprite_image: sprite_path,
        vtt_file: vtt_path,
        cue_count: est_cues as usize,
        columns: cols,
        rows,
    })
}

/// Packages a video into modern single-package **CMAF fMP4** (`.m4s` + `init`) serving both
/// MPEG-DASH (`manifest.mpd`) and CMAF HLS (`master.m3u8`) simultaneously.
pub fn export_cmaf_dash_hls(
    input_path: &Path,
    output_dir: &Path,
    segment_secs: u32,
) -> Result<CmafPackageReport> {
    if !probe_video_accel().ffmpeg_available {
        return Err(Error::codec("cmaf", "CMAF DASH/HLS packaging requires ffmpeg on host"));
    }
    fs::create_dir_all(output_dir).map_err(|e| Error::io(output_dir, e))?;
    let seg = segment_secs.clamp(1, 15);
    let mpd_path = output_dir.join("manifest.mpd");
    let accel = probe_video_accel();
    let (vcodec, _) = pick_video_encoder(accel, Format::Mp4, VideoCodec::H264, true);

    let build_cmaf_args = |enc: &str| {
        vec![
            "-y".to_owned(),
            "-hide_banner".to_owned(),
            "-loglevel".to_owned(),
            "error".to_owned(),
            "-i".to_owned(),
            input_path.to_string_lossy().into_owned(),
            "-vf".to_owned(),
            "scale=trunc(iw/2)*2:trunc(ih/2)*2".to_owned(),
            "-c:v".to_owned(),
            enc.to_owned(),
            "-b:v".to_owned(),
            "3000k".to_owned(),
            "-pix_fmt".to_owned(),
            "yuv420p".to_owned(),
            "-c:a".to_owned(),
            "aac".to_owned(),
            "-b:a".to_owned(),
            "128k".to_owned(),
            "-f".to_owned(),
            "dash".to_owned(),
            "-seg_duration".to_owned(),
            seg.to_string(),
            "-use_template".to_owned(),
            "1".to_owned(),
            "-use_timeline".to_owned(),
            "1".to_owned(),
            "-hls_playlist".to_owned(),
            "1".to_owned(),
            "-hls_master_name".to_owned(),
            "master.m3u8".to_owned(),
            mpd_path.to_string_lossy().into_owned(),
        ]
    };
    let mut res = run_ffmpeg(&build_cmaf_args(&vcodec));
    if res.is_err() && vcodec != "libx264" {
        res = run_ffmpeg(&build_cmaf_args("libx264"));
    }
    res?;

    let seg_count = fs::read_dir(output_dir).map_or(0, |rd| {
        rd.filter_map(std::result::Result::ok)
            .filter(|e| {
                e.path()
                    .extension()
                    .is_some_and(|x| x == "m4s" || x == "mp4")
            })
            .count()
    });
    let hls_master = output_dir.join("master.m3u8");
    Ok(CmafPackageReport {
        dash_manifest: mpd_path,
        hls_playlist: hls_master.exists().then_some(hls_master),
        segment_count: seg_count,
    })
}

/// Parallel GOP-chunked transcoding: losslessly splits `input_path` at keyframe boundaries into
/// `chunk_secs` pieces, encodes all chunks concurrently across up to `max_jobs` worker threads,
/// and concatenates them losslessly back into `output_path`.
pub fn transcode_video_chunked(
    input_path: &Path,
    output_path: &Path,
    chunk_secs: u32,
    max_jobs: usize,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<ChunkedEncodeReport> {
    if !probe_video_accel().ffmpeg_available {
        return Err(Error::codec("video", "chunked parallel encoding requires ffmpeg on host"));
    }
    let work_dir = make_temp_dir("chunked")?;
    let split_dir = work_dir.join("in_chunks");
    let enc_dir = work_dir.join("out_chunks");
    fs::create_dir_all(&enc_dir).map_err(|e| Error::io(&enc_dir, e))?;

    let chunks = split_video_segments(input_path, &split_dir, chunk_secs)?;
    if chunks.is_empty() {
        let _ = fs::remove_dir_all(&work_dir);
        return Err(Error::codec("video", "split produced zero chunks"));
    }

    let workers = max_jobs.clamp(1, chunks.len().max(1));
    let target = output_path
        .extension()
        .and_then(|e| e.to_str())
        .and_then(|e| e.parse::<Format>().ok())
        .unwrap_or(Format::Mp4);
    let out_ext = target.extension();

    let encode_all = || -> Result<Vec<PathBuf>> {
        let results: Vec<Result<PathBuf>> = chunks
            .par_iter()
            .enumerate()
            .map(|(idx, chunk_in)| {
                let chunk_out = enc_dir.join(format!("enc_{idx:04}.{out_ext}"));
                process_video_file_native_with_config(
                    chunk_in,
                    &chunk_out,
                    Format::Mp4,
                    target,
                    ops,
                    quality,
                    VideoExecConfig {
                        timeout_secs: None,
                        threads: Some(2),
                        atomic_write: false,
                    },
                    None,
                )?;
                Ok(chunk_out)
            })
            .collect();
        let mut outs = Vec::with_capacity(results.len());
        for r in results {
            outs.push(r?);
        }
        Ok(outs)
    };

    let encoded_chunks = if let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(workers).build() {
        pool.install(encode_all)
    } else {
        encode_all()
    };

    let final_res = match encoded_chunks {
        Ok(outs) => {
            if outs.len() == 1 {
                if let Some(parent) = output_path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
                }
                fs::copy(&outs[0], output_path).map_err(|e| Error::io(output_path, e))?;
                Ok(ChunkedEncodeReport {
                    output: output_path.to_path_buf(),
                    chunk_count: 1,
                    workers,
                })
            } else {
                concat_videos(&outs, output_path, None, 0.0)?;
                Ok(ChunkedEncodeReport {
                    output: output_path.to_path_buf(),
                    chunk_count: outs.len(),
                    workers,
                })
            }
        }
        Err(e) => Err(e),
    };
    let _ = fs::remove_dir_all(&work_dir);
    final_res
}

/// Headless live stream ingest (`rtmp://`, `rtsp://`, `srt://`, `https://...m3u8`) into a file
/// or rolling segmented archive.
pub fn capture_live_stream(
    stream_url: &str,
    output_path: &Path,
    duration_secs: Option<u64>,
    segment_secs: Option<u32>,
    timeout_secs: Option<u64>,
) -> Result<Vec<String>> {
    if !probe_video_accel().ffmpeg_available {
        return Err(Error::codec("live", "live stream capture requires ffmpeg on host"));
    }
    let mut args = vec![
        "-y".to_owned(),
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-i".to_owned(),
        stream_url.to_owned(),
    ];
    if let Some(d) = duration_secs {
        args.extend(["-t".into(), d.to_string()]);
    }
    if let Some(seg) = segment_secs {
        fs::create_dir_all(output_path).map_err(|e| Error::io(output_path, e))?;
        let pat = output_path.join("live_%04d.ts");
        args.extend([
            "-c".into(),
            "copy".into(),
            "-f".into(),
            "segment".into(),
            "-segment_time".into(),
            seg.clamp(1, 3600).to_string(),
            "-reset_timestamps".into(),
            "1".into(),
            pat.to_string_lossy().into_owned(),
        ]);
    } else {
        if let Some(parent) = output_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        args.extend([
            "-c".into(),
            "copy".into(),
            "-movflags".into(),
            "+faststart".into(),
            output_path.to_string_lossy().into_owned(),
        ]);
    }
    let cfg = VideoExecConfig {
        timeout_secs,
        threads: None,
        atomic_write: false,
    };
    run_ffmpeg_timed(&args, cfg)?;
    Ok(vec![format!("captured live stream `{stream_url}` -> {}", output_path.display())])
}

fn fmt_vtt_ts(secs: f64) -> String {
    let total_ms = (secs.max(0.0) * 1000.0).round() as u64;
    let h = total_ms / 3_600_000;
    let m = (total_ms / 60_000) % 60;
    let s = (total_ms / 1000) % 60;
    let ms = total_ms % 1000;
    format!("{h:02}:{m:02}:{s:02}.{ms:03}")
}

struct ProbedVideoMeta {
    duration_secs: Option<f64>,
    fps: Option<f64>,
    frame_count: Option<u64>,
}

fn probe_file_meta(path: &Path, source: Format) -> ProbedVideoMeta {
    // Fast ffprobe check first (zero full-file read, works on 50GB 4K files in <10ms)
    if let Ok(out) = Command::new(ffprobe_bin())
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "format=duration:stream=r_frame_rate,nb_frames",
            "-of",
            "default=noprint_wrappers=1",
            path.to_string_lossy().as_ref(),
        ])
        .output()
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        let mut dur = None;
        let mut fps = None;
        let mut frames = None;
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("duration=") {
                dur = v.trim().parse::<f64>().ok().filter(|d| d.is_finite() && *d > 0.0);
            } else if let Some(v) = line.strip_prefix("nb_frames=") {
                frames = v.trim().parse::<u64>().ok().filter(|n| *n > 0);
            } else if let Some(v) = line.strip_prefix("r_frame_rate=")
                && let Some((a, b)) = v.trim().split_once('/')
                && let (Ok(n), Ok(d)) = (a.parse::<f64>(), b.parse::<f64>())
                && d > 0.0
                && n > 0.0
            {
                fps = Some(n / d);
            }
        }
        if frames.is_none()
            && let (Some(d), Some(f)) = (dur, fps)
        {
            frames = Some((d * f).round().max(1.0) as u64);
        }
        return ProbedVideoMeta {
            duration_secs: dur,
            fps,
            frame_count: frames,
        };
    }

    // Fallback: read only leading 64 KiB for pure-Rust header inspect
    if let Ok(mut file) = fs::File::open(path) {
        use std::io::Read as _;
        let mut head = vec![0u8; 65_536];
        if let Ok(n) = file.read(&mut head) {
            head.truncate(n);
            let info = crate::engines::video::inspect(source, &head);
            return ProbedVideoMeta {
                duration_secs: info.video.as_ref().and_then(|v| v.duration_secs),
                fps: info.video.as_ref().and_then(|v| v.fps),
                frame_count: info.video.as_ref().and_then(|v| v.frame_count),
            };
        }
    }
    ProbedVideoMeta {
        duration_secs: None,
        fps: None,
        frame_count: None,
    }
}

#[derive(Default)]
struct EncodeState {
    pix_fmt: Option<String>,
    ten_bit: bool,
    gop: Option<u32>,
    two_pass: bool,
    hwaccel_decode: bool,
    vsync_cfr: bool,
    tune: Option<String>,
    lossless_copy: bool,
    audio_track: Option<u32>,
    subtitle_track: Option<u32>,
    keep_all_audio: bool,
    keep_chapters: bool,
    audio_codec: Option<String>,
    audio_bitrate_kbps: Option<u32>,
    downmix_stereo: bool,
    mux_sub_path: Option<PathBuf>,
    mux_sub_lang: Option<String>,
    mux_sub_title: Option<String>,
    replace_audio: Option<(PathBuf, f32)>,
    overlay: Option<(PathBuf, Anchor, f32, f32, u32)>,
    boomerang: bool,
}

#[allow(clippy::too_many_arguments)]
fn run_native_pipeline_to_file(
    accel: &VideoAccelInfo,
    dir: &Path,
    in_path: &Path,
    out_path: &Path,
    source: Format,
    target: Format,
    ops: &[Operation],
    quality: Option<u8>,
    meta: &ProbedVideoMeta,
    config: VideoExecConfig,
    on_progress: &mut Option<&mut dyn FnMut(VideoProgress)>,
) -> Result<Vec<String>> {
    let mut log = Vec::new();
    let mut vfilters: Vec<String> = Vec::new();
    let mut afilters: Vec<String> = Vec::new();
    let mut trim_start: Option<f64> = None;
    let mut trim_end: Option<f64> = None;
    let mut trim_dur: Option<f64> = None;
    let mut mute = false;
    let mut strip_meta = false;
    let mut faststart = matches!(target, Format::Mp4 | Format::Mov | Format::M4v);
    let mut req_codec = VideoCodec::Auto;
    let mut req_crf: Option<u8> = None;
    let mut req_bitrate_kbps: Option<u32> = None;
    let mut hw_accel = true;
    let mut target_kb: Option<u32> = None;
    let mut extract_frame_at: Option<f64> = None;
    let mut contact_grid: Option<(u32, u32)> = None;
    let mut gif_hq = false;
    let mut autocrop_requested = false;
    let mut stabilize_requested = false;
    let mut state = EncodeState {
        keep_chapters: true,
        ..EncodeState::default()
    };

    // 1. Apply preset defaults first so explicit ops override them cleanly
    for op in ops {
        if let Operation::VideoPreset { preset } = op {
            match preset {
                VideoPreset::Web1080p => {
                    vfilters.push(
                        "scale='min(1920,iw)':'min(1080,ih)':force_original_aspect_ratio=decrease"
                            .into(),
                    );
                    req_codec = VideoCodec::H264;
                    faststart = true;
                    log.push("preset web-1080p (1080p H.264 +faststart)".into());
                }
                VideoPreset::Web720p => {
                    vfilters.push(
                        "scale='min(1280,iw)':'min(720,ih)':force_original_aspect_ratio=decrease"
                            .into(),
                    );
                    req_codec = VideoCodec::H264;
                    req_crf = Some(24);
                    faststart = true;
                    log.push("preset web-720p (720p H.264 +faststart)".into());
                }
                VideoPreset::SocialVertical => {
                    vfilters.push(
                        "scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920"
                            .into(),
                    );
                    vfilters.push("fps=30".into());
                    req_codec = VideoCodec::H264;
                    faststart = true;
                    log.push("preset social-vertical (1080x1920 30fps)".into());
                }
                VideoPreset::XTwitter => {
                    vfilters.push(
                        "scale='min(1920,iw)':'min(1080,ih)':force_original_aspect_ratio=decrease"
                            .into(),
                    );
                    if meta.fps.unwrap_or(30.0) > 60.0 {
                        vfilters.push("fps=60".into());
                    }
                    req_codec = VideoCodec::H264;
                    faststart = true;
                    log.push("preset x-twitter (1080p60 yuv420p +faststart)".into());
                }
                VideoPreset::Discord8mb => {
                    req_codec = VideoCodec::H264;
                    target_kb = Some(7800);
                    faststart = true;
                    log.push("preset discord-8mb (auto-budgeted < 8MB)".into());
                }
                VideoPreset::AppleHevc => {
                    req_codec = VideoCodec::H265;
                    faststart = true;
                    log.push("preset apple-hevc (HEVC hvc1 +faststart)".into());
                }
                VideoPreset::Prores422 => {
                    req_codec = VideoCodec::Prores;
                    log.push("preset prores-422 (Apple ProRes 422 HQ)".into());
                }
                VideoPreset::ArchiveAv1 => {
                    req_codec = VideoCodec::Av1;
                    log.push("preset archive-av1 (AV1 + Opus)".into());
                }
                VideoPreset::RemuxFast => {
                    req_codec = VideoCodec::Copy;
                    faststart = true;
                    log.push("preset remux-fast (zero-reencode stream copy)".into());
                }
                VideoPreset::GifHq => {
                    gif_hq = true;
                    log.push("preset gif-hq (2-pass palettegen GIF)".into());
                }
                VideoPreset::ThumbnailSheet => {
                    contact_grid = Some((4, 4));
                    log.push("preset thumbnail-sheet (4x4 storyboard)".into());
                }
            }
        }
    }

    // 2. Collect explicit operations
    let effective_dur = meta.duration_secs.unwrap_or(10.0).max(0.2);
    for op in ops {
        match op {
            Operation::VideoCodec {
                codec,
                crf,
                bitrate_kbps,
                hw_accel: hw,
            } => {
                req_codec = *codec;
                if crf.is_some() {
                    req_crf = *crf;
                }
                if bitrate_kbps.is_some() {
                    req_bitrate_kbps = *bitrate_kbps;
                }
                hw_accel = *hw;
            }
            Operation::VideoTrim {
                start_secs,
                end_secs,
                duration_secs,
            } => {
                trim_start = Some(*start_secs);
                trim_end = *end_secs;
                trim_dur = *duration_secs;
                log.push(format!("trim video from {start_secs:.2}s"));
            }
            Operation::VideoFps { fps } => {
                let f = sanitize_f32(*fps, 24.0, 1.0, 240.0);
                vfilters.push(format!("fps={f:.3}"));
                log.push(format!("set framerate {f:.2} fps"));
            }
            Operation::VideoSpeed { factor } => {
                let f = f64::from(sanitize_f32(*factor, 1.0, 0.1, 16.0));
                vfilters.push(format!("setpts=PTS/{f:.4}"));
                afilters.extend(build_atempo_chain(f));
                log.push(format!("video speed x{f:.2}"));
            }
            Operation::VideoMute => {
                mute = true;
                log.push("mute audio track".into());
            }
            Operation::VideoFaststart => {
                faststart = true;
                log.push("enable +faststart".into());
            }
            Operation::VideoDeinterlace => {
                vfilters.push("bwdif=mode=0".into());
                log.push("deinterlace (bwdif)".into());
            }
            Operation::VideoAutocrop => {
                autocrop_requested = true;
            }
            Operation::VideoExtractFrame { at_secs } => {
                extract_frame_at = Some(*at_secs);
            }
            Operation::VideoContactSheet { cols, rows } => {
                contact_grid = Some((*cols, *rows));
            }
            Operation::VideoBurnSubtitles { subtitle_text, .. } => {
                let sub_path = prepare_subtitle_file(dir, subtitle_text, "burn_captions")?;
                let escaped = escape_ffmpeg_filter_path(&sub_path);
                vfilters.push(format!("subtitles='{escaped}'"));
                log.push("burn subtitles onto video".into());
            }
            Operation::VideoTracks {
                audio_track,
                subtitle_track,
                keep_all_audio,
                keep_chapters,
                audio_codec,
                audio_bitrate_kbps,
                downmix_stereo,
            } => {
                state.audio_track = *audio_track;
                state.subtitle_track = *subtitle_track;
                state.keep_all_audio = *keep_all_audio;
                state.keep_chapters = *keep_chapters;
                state.audio_codec.clone_from(audio_codec);
                state.audio_bitrate_kbps = *audio_bitrate_kbps;
                state.downmix_stereo = *downmix_stereo;
                log.push("configure video tracks & audio mapping".into());
            }
            Operation::VideoMuxSubtitle {
                subtitle_text,
                language,
                title,
            } => {
                let sub_path = prepare_subtitle_file(dir, subtitle_text, "mux_sub")?;
                state.mux_sub_path = Some(sub_path);
                state.mux_sub_lang.clone_from(language);
                state.mux_sub_title.clone_from(title);
                log.push("mux soft subtitle track".into());
            }
            Operation::VideoHdrToSdr { mode } => {
                let curve = match mode.to_ascii_lowercase().as_str() {
                    "mobius" => "mobius",
                    "reinhard" => "reinhard",
                    _ => "hable",
                };
                vfilters.push(format!(
                    "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap={curve}:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p"
                ));
                log.push(format!("HDR->SDR tonemap ({curve}, Rec.709)"));
            }
            Operation::VideoEncodeOpts {
                pix_fmt,
                ten_bit,
                gop,
                two_pass,
                hwaccel_decode,
                vsync_cfr,
                tune,
                lossless_copy,
            } => {
                if pix_fmt.is_some() {
                    state.pix_fmt.clone_from(pix_fmt);
                }
                state.ten_bit |= *ten_bit;
                if gop.is_some() {
                    state.gop = *gop;
                }
                state.two_pass |= *two_pass;
                state.hwaccel_decode |= *hwaccel_decode;
                state.vsync_cfr |= *vsync_cfr;
                if tune.is_some() {
                    state.tune.clone_from(tune);
                }
                state.lossless_copy |= *lossless_copy;
                if *lossless_copy {
                    req_codec = VideoCodec::Copy;
                }
                log.push("apply advanced video encode options".into());
            }
            Operation::VideoRotate {
                degrees,
                flip_h,
                flip_v,
            } => {
                let norm = degrees.rem_euclid(360);
                match norm {
                    90 => vfilters.push("transpose=1".into()),
                    180 => vfilters.push("transpose=1,transpose=1".into()),
                    270 => vfilters.push("transpose=2".into()),
                    _ => {}
                }
                if *flip_h {
                    vfilters.push("hflip".into());
                }
                if *flip_v {
                    vfilters.push("vflip".into());
                }
                log.push(format!(
                    "rotate {norm}deg (flip_h={flip_h}, flip_v={flip_v})"
                ));
            }
            Operation::VideoCrop {
                x,
                y,
                width,
                height,
            } => {
                vfilters.push(format!("crop={width}:{height}:{x}:{y}"));
                log.push(format!("crop video {width}x{height}+{x}+{y}"));
            }
            Operation::VideoFade {
                fade_in_secs,
                fade_out_secs,
                fade_audio,
            } => {
                let fi = f64::from(sanitize_f32(*fade_in_secs, 0.0, 0.0, 3600.0));
                let fo = f64::from(sanitize_f32(*fade_out_secs, 0.0, 0.0, 3600.0));
                if fi > 0.01 {
                    vfilters.push(format!("fade=t=in:st=0:d={fi:.3}"));
                    if *fade_audio {
                        afilters.push(format!("afade=t=in:st=0:d={fi:.3}"));
                    }
                }
                if fo > 0.01 {
                    let clip_len = trim_dur
                        .or_else(|| trim_end.map(|e| (e - trim_start.unwrap_or(0.0)).max(0.1)))
                        .unwrap_or(effective_dur);
                    let st = (clip_len - fo).max(0.0);
                    vfilters.push(format!("fade=t=out:st={st:.3}:d={fo:.3}"));
                    if *fade_audio {
                        afilters.push(format!("afade=t=out:st={st:.3}:d={fo:.3}"));
                    }
                }
                log.push(format!("fade video in={fi:.2}s out={fo:.2}s"));
            }
            Operation::VideoCleanup {
                denoise,
                sharpen,
                stabilize,
            } => {
                if *stabilize {
                    stabilize_requested = true;
                }
                if denoise.is_finite() && *denoise > 0.05 {
                    let d = sanitize_f32(*denoise, 1.0, 0.1, 10.0);
                    vfilters.push(format!("hqdn3d={d:.2}:{:.2}:{:.2}:{:.2}", d * 0.75, d * 1.5, d * 1.2));
                    log.push(format!("temporal denoise (hqdn3d={d:.1})"));
                }
                if sharpen.is_finite() && *sharpen > 0.05 {
                    let s = sanitize_f32(*sharpen, 0.5, 0.1, 3.0);
                    vfilters.push(format!("unsharp=5:5:{s:.2}:5:5:0.0"));
                    log.push(format!("sharpen video (unsharp={s:.2})"));
                }
            }
            Operation::VideoReverse { boomerang } => {
                if *boomerang {
                    state.boomerang = true;
                    log.push("boomerang loop (forward + reverse)".into());
                } else {
                    vfilters.push("reverse".into());
                    afilters.push("areverse".into());
                    log.push("reverse video playback".into());
                }
            }
            Operation::VideoReplaceAudio {
                audio_path,
                mix_original,
            } => {
                state.replace_audio = Some((
                    PathBuf::from(audio_path),
                    sanitize_f32(*mix_original, 0.0, 0.0, 1.0),
                ));
                log.push(format!("replace/mix audio track from `{audio_path}`"));
            }
            Operation::VideoOverlay {
                overlay_path,
                anchor,
                scale,
                opacity,
                margin,
            } => {
                state.overlay = Some((
                    PathBuf::from(overlay_path),
                    *anchor,
                    sanitize_f32(*scale, 0.2, 0.05, 1.0),
                    sanitize_f32(*opacity, 0.9, 0.05, 1.0),
                    *margin,
                ));
                log.push(format!("overlay `{overlay_path}` ({anchor:?})"));
            }
            Operation::VideoLoudnorm {
                target_lufs,
                true_peak_db,
                lra,
            } => {
                let filt = measure_loudnorm_filter(in_path, *target_lufs, *true_peak_db, *lra);
                afilters.push(filt);
                log.push(format!(
                    "EBU R128 2-pass loudnorm ({target_lufs:.1} LUFS, TP {true_peak_db:.1} dB)"
                ));
            }
            Operation::VideoTrimSilence {
                noise_db,
                min_silence_secs,
            } => {
                if let Some((v_sel, a_sel, kept)) =
                    build_silence_trim_filters(in_path, meta.duration_secs, *noise_db, *min_silence_secs)
                {
                    vfilters.push(v_sel);
                    afilters.push(a_sel);
                    log.push(format!(
                        "trim silence (< {noise_db:.0} dB, >= {min_silence_secs:.2}s): kept {kept} segment(s)"
                    ));
                } else {
                    log.push("silence detection found no dead-air spans to trim".into());
                }
            }
            Operation::StripMetadata => {
                strip_meta = true;
                log.push("strip container metadata".into());
            }
            Operation::Resize { width, height, .. } => {
                let w = width.map_or_else(|| "-2".to_owned(), |v| v.to_string());
                let h = height.map_or_else(|| "-2".to_owned(), |v| v.to_string());
                vfilters.push(format!("scale={w}:{h}"));
                log.push(format!("resize video {w}x{h}"));
            }
            Operation::Grayscale => {
                vfilters.push("hue=s=0".into());
                log.push("grayscale video".into());
            }
            Operation::Invert => {
                vfilters.push("negate".into());
                log.push("invert video colors".into());
            }
            Operation::AdjustColor {
                brightness,
                contrast,
                saturation,
                blur,
                ..
            } => {
                let b = sanitize_f32(*brightness, 0.0, -1.0, 1.0);
                let c_delta = sanitize_f32(*contrast, 0.0, -0.9, 2.0);
                let s_delta = sanitize_f32(*saturation, 0.0, -1.0, 2.0);
                if b.abs() > 0.001 || c_delta.abs() > 0.001 || s_delta.abs() > 0.001 {
                    let c = (1.0 + c_delta).clamp(0.1, 3.0);
                    let s = (1.0 + s_delta).clamp(0.0, 3.0);
                    vfilters.push(format!(
                        "eq=brightness={b:.3}:contrast={c:.3}:saturation={s:.3}"
                    ));
                }
                if blur.is_finite() && *blur > 0.05 {
                    vfilters.push(format!("gblur=sigma={:.2}", sanitize_f32(*blur, 1.0, 0.1, 32.0)));
                }
                log.push("apply video color grading".into());
            }
            Operation::Lut3d { .. } => {
                let cube_path = dir.join("grade.cube");
                let cube_text = palette::bake_cube_lut_from_ops(std::slice::from_ref(op), 17);
                if fs::write(&cube_path, cube_text.as_bytes()).is_ok() {
                    let escaped = escape_ffmpeg_filter_path(&cube_path);
                    vfilters.push(format!("lut3d='{escaped}'"));
                    log.push("apply 3D cinema LUT to video".into());
                }
            }
            Operation::TargetSize { max_kb, .. } => {
                target_kb = Some(*max_kb);
            }
            Operation::AudioNormalize { .. } => {
                afilters.push("loudnorm=I=-16:TP=-1.5:LRA=11".into());
                log.push("EBU R128 loudness normalize audio".into());
            }
            _ => {}
        }
    }

    // Optional 2-pass camera stabilization (`vidstabdetect` -> `vidstabtransform`)
    if stabilize_requested {
        let trf = dir.join("transforms.trf");
        let trf_esc = escape_ffmpeg_filter_path(&trf);
        let detect_args = vec![
            "-y".to_owned(),
            "-hide_banner".to_owned(),
            "-loglevel".to_owned(),
            "error".to_owned(),
            "-i".to_owned(),
            in_path.to_string_lossy().into_owned(),
            "-vf".to_owned(),
            format!("vidstabdetect=shakiness=5:accuracy=15:result='{trf_esc}'"),
            "-f".to_owned(),
            "null".to_owned(),
            "-".to_owned(),
        ];
        if run_ffmpeg(&detect_args).is_ok() && trf.exists() {
            vfilters.insert(0, format!("vidstabtransform=input='{trf_esc}':smoothing=10"));
            log.push("2-pass camera stabilization (vidstab)".into());
        } else {
            // Clean fallback when host FFmpeg is built without libvidstab
            vfilters.insert(0, "deshake".into());
            log.push("camera stabilization (deshake)".into());
        }
    }

    // Optional HandBrake-style black-bar autocrop via fast 2s cropdetect probe
    if autocrop_requested && let Some(crop_expr) = probe_cropdetect(in_path) {
        vfilters.insert(0, crop_expr.clone());
        log.push(format!("autocrop black bars ({crop_expr})"));
    }

    // 3. Special target: Extract embedded subtitle track to ANY of the 10 subtitle formats
    if target.is_subtitle() {
        let sub_idx = state.subtitle_track.unwrap_or(0);
        let raw_srt = dir.join("extracted.srt");
        let args = vec![
            "-y".to_owned(),
            "-hide_banner".to_owned(),
            "-loglevel".to_owned(),
            "error".to_owned(),
            "-i".to_owned(),
            in_path.to_string_lossy().into_owned(),
            "-map".to_owned(),
            format!("0:s:{sub_idx}"),
            "-f".to_owned(),
            "srt".to_owned(),
            raw_srt.to_string_lossy().into_owned(),
        ];
        run_ffmpeg(&args)?;
        let srt_bytes = fs::read(&raw_srt).map_err(|e| Error::io(&raw_srt, e))?;
        let (converted, sub_log) = subtitle::process(Format::Srt, &srt_bytes, target, ops, quality)?;
        fs::write(out_path, &converted).map_err(|e| Error::io(out_path, e))?;
        log.push(format!("extract embedded subtitle track #{sub_idx} -> {target}"));
        log.extend(sub_log);
        return Ok(log);
    }

    // 4. Special target: Audio-only extraction from video
    if target.is_audio() {
        let mut args = build_input_args(in_path, trim_start, trim_end, trim_dur, None);
        if let Some(aidx) = state.audio_track {
            args.extend(["-map".into(), format!("0:a:{aidx}")]);
        }
        args.push("-vn".into());
        if state.downmix_stereo {
            args.extend(["-ac".into(), "2".into()]);
        }
        if !afilters.is_empty() {
            args.extend(["-af".into(), afilters.join(",")]);
        }
        let br = state
            .audio_bitrate_kbps
            .map_or_else(|| "192k".to_owned(), |k| format!("{k}k"));
        match target {
            Format::Wav => args.extend(["-c:a".into(), "pcm_s16le".into()]),
            Format::Mp3 => args.extend(["-c:a".into(), "libmp3lame".into(), "-b:a".into(), br]),
            Format::Opus => args.extend(["-c:a".into(), "libopus".into(), "-b:a".into(), "128k".into()]),
            Format::Ogg => args.extend(["-c:a".into(), "libvorbis".into(), "-b:a".into(), "160k".into()]),
            Format::M4a => args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), br]),
            Format::Flac => args.extend(["-c:a".into(), "flac".into()]),
            _ => {}
        }
        args.push(out_path.to_string_lossy().into_owned());
        run_ffmpeg_with_progress_cfg(&args, meta.duration_secs, "extract-audio", config, on_progress)?;
        log.push(format!("extract audio track -> {target}"));
        return Ok(log);
    }

    // 5. Special target: Still frame extraction or Contact Sheet PNG/WebP/JPEG
    if matches!(target, Format::Png | Format::Webp | Format::Jpeg) {
        let mut args = build_input_args(in_path, extract_frame_at.or(trim_start), None, None, None);
        if let Some((cols, rows)) = contact_grid {
            let n = (cols * rows).max(1);
            let frame_count = meta.frame_count.unwrap_or(u64::from(n));
            let step = (frame_count / u64::from(n)).max(1);
            let mut vf = vfilters;
            if step > 1 {
                vf.push(format!("select='not(mod(n\\,{step}))'"));
            }
            vf.push(format!(
                "scale=320:-1,tile={cols}x{rows}:padding=6:margin=8:color=0x0e0f13"
            ));
            args.extend([
                "-vf".into(),
                vf.join(","),
                "-vsync".into(),
                "vfr".into(),
                "-frames:v".into(),
                "1".into(),
            ]);
            log.push(format!("render {cols}x{rows} video contact sheet ({n} tiles)"));
        } else {
            if !vfilters.is_empty() {
                args.extend(["-vf".into(), vfilters.join(",")]);
            }
            args.extend(["-frames:v".into(), "1".into()]);
            log.push(format!(
                "extract video frame @ {:.2}s",
                extract_frame_at.unwrap_or(0.0)
            ));
        }
        args.push(out_path.to_string_lossy().into_owned());
        run_ffmpeg(&args)?;
        return Ok(log);
    }

    // 6. Special target: 2-pass Palette-Optimized High-Quality GIF
    if target == Format::Gif {
        let mut args = build_input_args(in_path, trim_start, trim_end, trim_dur, None);
        let pre = if vfilters.is_empty() {
            "fps=15,scale='min(720,iw)':-1:flags=lanczos".to_owned()
        } else {
            vfilters.join(",")
        };
        let graph = format!(
            "{pre},split[s0][s1];[s0]palettegen=stats_mode=diff[p];[s1][p]paletteuse=dither=sierra2_4a"
        );
        args.extend(["-vf".into(), graph, "-loop".into(), "0".into()]);
        args.push(out_path.to_string_lossy().into_owned());
        run_ffmpeg_with_progress_cfg(&args, meta.duration_secs, "gif", config, on_progress)?;
        if !gif_hq {
            log.push("encode 2-pass palettegen GIF".into());
        }
        return Ok(log);
    }

    // 7. Zero-copy Stream-Copy Fast-Path (1000x realtime lossless remux, trim, or soft subtitle mux!)
    let needs_reencode = !vfilters.is_empty()
        || !afilters.is_empty()
        || target_kb.is_some()
        || req_crf.is_some()
        || req_bitrate_kbps.is_some()
        || state.ten_bit
        || state.pix_fmt.is_some()
        || state.gop.is_some()
        || state.vsync_cfr
        || state.two_pass
        || state.boomerang
        || state.overlay.is_some()
        || state.downmix_stereo
        || state
            .audio_codec
            .as_deref()
            .is_some_and(|c| !c.eq_ignore_ascii_case("copy"));

    let can_stream_copy = (!needs_reencode || state.lossless_copy)
        && matches!(req_codec, VideoCodec::Auto | VideoCodec::Copy)
        && (containers_compatible_for_copy(source, target) || state.lossless_copy);

    if can_stream_copy {
        let mut args = build_input_args(in_path, trim_start, trim_end, trim_dur, None);
        let mut next_input_idx = 1usize;
        let sub_input_idx = state.mux_sub_path.as_ref().map(|p| {
            args.extend(["-i".into(), p.to_string_lossy().into_owned()]);
            let idx = next_input_idx;
            next_input_idx += 1;
            idx
        });
        let audio_input_idx = state.replace_audio.as_ref().map(|(p, _)| {
            args.extend(["-i".into(), p.to_string_lossy().into_owned()]);
            let idx = next_input_idx;
            next_input_idx += 1;
            idx
        });
        let _ = next_input_idx;

        args.extend(["-map".into(), "0:v:0".into()]);
        if !mute {
            if let Some(a_in) = audio_input_idx {
                args.extend(["-map".into(), format!("{a_in}:a:0")]);
            } else if let Some(aidx) = state.audio_track {
                args.extend(["-map".into(), format!("0:a:{aidx}?")]);
            } else if state.keep_all_audio {
                args.extend(["-map".into(), "0:a?".into()]);
            } else {
                args.extend(["-map".into(), "0:a:0?".into()]);
            }
        }
        if let Some(s_in) = sub_input_idx {
            args.extend(["-map".into(), format!("{s_in}:0")]);
            let scodec = subtitle_codec_for_container(target);
            args.extend(["-c:s".into(), scodec.to_owned()]);
            if let Some(lang) = &state.mux_sub_lang {
                args.extend(["-metadata:s:s:0".into(), format!("language={lang}")]);
            }
            if let Some(title) = &state.mux_sub_title {
                args.extend(["-metadata:s:s:0".into(), format!("title={title}")]);
            }
        } else if let Some(sidx) = state.subtitle_track {
            args.extend(["-map".into(), format!("0:s:{sidx}?"), "-c:s".into(), "copy".into()]);
        }

        args.extend(["-c:v".into(), "copy".into()]);
        if mute {
            args.push("-an".into());
        } else if audio_input_idx.is_some() {
            args.extend(["-c:a".into(), "aac".into(), "-shortest".into()]);
        } else {
            args.extend(["-c:a".into(), "copy".into()]);
        }
        if state.keep_chapters {
            args.extend(["-map_chapters".into(), "0".into()]);
        } else {
            args.extend(["-map_chapters".into(), "-1".into()]);
        }
        if strip_meta {
            args.extend(["-map_metadata".into(), "-1".into()]);
        }
        if out_path.as_os_str() == "-" {
            append_pipe_muxer_args(&mut args, target);
        } else if faststart && matches!(target, Format::Mp4 | Format::Mov | Format::M4v) {
            args.extend(["-movflags".into(), "+faststart".into()]);
        }
        args.push(out_path.to_string_lossy().into_owned());
        if run_ffmpeg_with_progress_cfg(&args, meta.duration_secs, "remux", config, on_progress).is_ok() {
            log.push(format!("zero-copy stream remux {source} -> {target} (-c copy)"));
            return Ok(log);
        }
    }

    // 8. Hardware-First Transcode (with true 2-pass ABR & automatic software fallback)
    if let Some(max_kb) = target_kb {
        let dur = trim_dur
            .or_else(|| trim_end.map(|e| (e - trim_start.unwrap_or(0.0)).max(0.5)))
            .or(meta.duration_secs)
            .unwrap_or(10.0)
            .max(1.0);
        let total_kbps = ((f64::from(max_kb) * 8.0 * 0.94) / dur).floor() as u32;
        let audio_kbps = if mute { 0 } else { 96.min(total_kbps / 4) };
        req_bitrate_kbps = Some(total_kbps.saturating_sub(audio_kbps).max(120));
        log.push(format!(
            "target-size {max_kb}KB -> computed video bitrate {}kbps",
            req_bitrate_kbps.unwrap_or(500)
        ));
    }

    let hwaccel_flag = if state.hwaccel_decode && hw_accel {
        hwaccel_name_for_backend(&accel.backend)
    } else {
        None
    };

    // True 2-pass ABR uses software encoder (x264/x265/vp9) for exact rate-control statistics
    let use_two_pass = state.two_pass && req_bitrate_kbps.is_some();
    let (vcodec, is_hw) = pick_video_encoder(accel, target, req_codec, hw_accel && !use_two_pass);

    if use_two_pass && matches!(vcodec.as_str(), "libx264" | "libx265" | "libvpx-vp9") {
        let passlog = dir.join("ffmpeg2pass");
        let null_sink = if cfg!(windows) { "NUL" } else { "/dev/null" };
        let pass1_args = build_transcode_args(
            in_path,
            Path::new(null_sink),
            target,
            &vcodec,
            false,
            req_crf,
            req_bitrate_kbps,
            quality,
            &vfilters,
            &afilters,
            trim_start,
            trim_end,
            trim_dur,
            true,
            strip_meta,
            false,
            hwaccel_flag,
            &state,
            Some((1, &passlog)),
        );
        run_ffmpeg_with_progress_cfg(&pass1_args, meta.duration_secs, "pass1", config, on_progress)?;
        let pass2_args = build_transcode_args(
            in_path,
            out_path,
            target,
            &vcodec,
            false,
            req_crf,
            req_bitrate_kbps,
            quality,
            &vfilters,
            &afilters,
            trim_start,
            trim_end,
            trim_dur,
            mute,
            strip_meta,
            faststart,
            hwaccel_flag,
            &state,
            Some((2, &passlog)),
        );
        run_ffmpeg_with_progress_cfg(&pass2_args, meta.duration_secs, "pass2", config, on_progress)?;
        log.push(format!("2-pass ABR transcode {source} -> {target} ({vcodec})"));
        return Ok(log);
    }

    let attempt_args = build_transcode_args(
        in_path,
        out_path,
        target,
        &vcodec,
        is_hw,
        req_crf,
        req_bitrate_kbps,
        quality,
        &vfilters,
        &afilters,
        trim_start,
        trim_end,
        trim_dur,
        mute,
        strip_meta,
        faststart,
        hwaccel_flag,
        &state,
        None,
    );

    if run_ffmpeg_with_progress_cfg(&attempt_args, meta.duration_secs, "transcode", config, on_progress).is_err()
    {
        // Clean software fallback (also drops zscale/hwaccel if host FFmpeg lacks them)
        let (sw_codec, _) = pick_video_encoder(accel, target, req_codec, false);
        let fallback_vf: Vec<String> = vfilters
            .iter()
            .filter(|f| !f.starts_with("zscale="))
            .cloned()
            .collect();
        let sw_args = build_transcode_args(
            in_path,
            out_path,
            target,
            &sw_codec,
            false,
            req_crf,
            req_bitrate_kbps,
            quality,
            &fallback_vf,
            &afilters,
            trim_start,
            trim_end,
            trim_dur,
            mute,
            strip_meta,
            faststart,
            None,
            &state,
            None,
        );
        run_ffmpeg_with_progress_cfg(&sw_args, meta.duration_secs, "transcode", config, on_progress)?;
        log.push(format!("transcode {source} -> {target} ({sw_codec} software)"));
    } else {
        let tag = if is_hw { accel.backend.as_str() } else { "software" };
        log.push(format!("transcode {source} -> {target} ({vcodec} via {tag})"));
    }

    Ok(log)
}

#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
fn build_transcode_args(
    in_path: &Path,
    out_path: &Path,
    target: Format,
    vcodec: &str,
    is_hw: bool,
    req_crf: Option<u8>,
    req_bitrate_kbps: Option<u32>,
    quality: Option<u8>,
    vfilters: &[String],
    afilters: &[String],
    trim_start: Option<f64>,
    trim_end: Option<f64>,
    trim_dur: Option<f64>,
    mute: bool,
    strip_meta: bool,
    faststart: bool,
    hwaccel: Option<&str>,
    state: &EncodeState,
    two_pass: Option<(u8, &Path)>,
) -> Vec<String> {
    let mut args = build_input_args(in_path, trim_start, trim_end, trim_dur, hwaccel);

    let mut next_input = 1usize;
    let overlay_idx = state.overlay.as_ref().map(|(p, ..)| {
        args.extend(["-i".into(), p.to_string_lossy().into_owned()]);
        let i = next_input;
        next_input += 1;
        i
    });
    let audio_in_idx = state.replace_audio.as_ref().map(|(p, _)| {
        args.extend(["-i".into(), p.to_string_lossy().into_owned()]);
        let i = next_input;
        next_input += 1;
        i
    });
    let sub_in_idx = if two_pass.is_some_and(|(p, _)| p == 1) {
        None
    } else {
        state.mux_sub_path.as_ref().map(|p| {
            args.extend(["-i".into(), p.to_string_lossy().into_owned()]);
            let i = next_input;
            next_input += 1;
            i
        })
    };
    let _ = next_input;

    // Ensure even pixel dimensions for YUV codecs
    let mut vf = vfilters.to_vec();
    if matches!(
        target,
        Format::Mp4
            | Format::Mov
            | Format::Mkv
            | Format::Webm
            | Format::M4v
            | Format::ThreeGp
            | Format::Flv
            | Format::Ts
            | Format::Ogv
    ) {
        vf.push("scale=trunc(iw/2)*2:trunc(ih/2)*2".into());
    }

    let uses_complex = state.boomerang
        || overlay_idx.is_some()
        || (audio_in_idx.is_some()
            && state.replace_audio.as_ref().is_some_and(|(_, mix)| *mix > 0.01));

    if uses_complex {
        let mut parts: Vec<String> = Vec::new();
        let mut cur_v = "[0:v]".to_owned();
        if !vf.is_empty() {
            parts.push(format!("{cur_v}{}[vpre]", vf.join(",")));
            "[vpre]".clone_into(&mut cur_v);
        }
        if let (Some(ov_i), Some((_, anchor, scale, opacity, margin))) = (overlay_idx, &state.overlay)
        {
            let pos = match anchor {
                Anchor::TopLeft => format!("{margin}:{margin}"),
                Anchor::TopRight => format!("W-w-{margin}:{margin}"),
                Anchor::BottomLeft => format!("{margin}:H-h-{margin}"),
                Anchor::BottomRight => format!("W-w-{margin}:H-h-{margin}"),
                Anchor::Center => "(W-w)/2:(H-h)/2".to_owned(),
            };
            parts.push(format!(
                "[{ov_i}:v]{cur_v}scale2ref=w=iw*{scale:.3}:h=-1[ov_s][base_s];[ov_s]format=rgba,colorchannelmixer=aa={opacity:.2}[ov_a];[base_s][ov_a]overlay={pos}[vov]"
            ));
            "[vov]".clone_into(&mut cur_v);
        }
        if state.boomerang {
            parts.push(format!(
                "{cur_v}split[bf][br0];[br0]reverse[br];[bf][br]concat=n=2:v=1:a=0[vout]"
            ));
            "[vout]".clone_into(&mut cur_v);
        }
        let mut custom_audio_label: Option<&str> = None;
        if let (Some(a_i), Some((_, mix))) = (audio_in_idx, &state.replace_audio)
            && *mix > 0.01
            && !mute
        {
            parts.push(format!(
                "[0:a]volume={mix:.2}[a0];[a0][{a_i}:a]amix=inputs=2:duration=first[aout]"
            ));
            custom_audio_label = Some("[aout]");
        }
        args.extend(["-filter_complex".into(), parts.join(";")]);
        args.extend(["-map".into(), cur_v]);
        if !mute && !state.boomerang {
            if let Some(lbl) = custom_audio_label {
                args.extend(["-map".into(), lbl.to_owned()]);
            } else if let Some(a_i) = audio_in_idx {
                args.extend(["-map".into(), format!("{a_i}:a:0")]);
            } else if let Some(aidx) = state.audio_track {
                args.extend(["-map".into(), format!("0:a:{aidx}?")]);
            } else if state.keep_all_audio {
                args.extend(["-map".into(), "0:a?".into()]);
            } else {
                args.extend(["-map".into(), "0:a:0?".into()]);
            }
        }
    } else {
        if !vf.is_empty() {
            args.extend(["-vf".into(), vf.join(",")]);
        }
        args.extend(["-map".into(), "0:v:0".into()]);
        if !mute {
            if let Some(a_i) = audio_in_idx {
                args.extend(["-map".into(), format!("{a_i}:a:0")]);
            } else if let Some(aidx) = state.audio_track {
                args.extend(["-map".into(), format!("0:a:{aidx}?")]);
            } else if state.keep_all_audio {
                args.extend(["-map".into(), "0:a?".into()]);
            } else {
                args.extend(["-map".into(), "0:a:0?".into()]);
            }
        }
    }

    if let Some(s_i) = sub_in_idx {
        args.extend(["-map".into(), format!("{s_i}:0")]);
        args.extend([
            "-c:s".into(),
            subtitle_codec_for_container(target).to_owned(),
        ]);
        if let Some(lang) = &state.mux_sub_lang {
            args.extend(["-metadata:s:s:0".into(), format!("language={lang}")]);
        }
        if let Some(title) = &state.mux_sub_title {
            args.extend(["-metadata:s:s:0".into(), format!("title={title}")]);
        }
    } else if let Some(sidx) = state.subtitle_track {
        args.extend([
            "-map".into(),
            format!("0:s:{sidx}?"),
            "-c:s".into(),
            subtitle_codec_for_container(target).to_owned(),
        ]);
    }

    args.extend(["-c:v".into(), vcodec.to_owned()]);
    if vcodec.contains("videotoolbox") {
        if let Some(kb) = req_bitrate_kbps {
            args.extend(["-b:v".into(), format!("{kb}k")]);
        } else {
            let qv = quality.unwrap_or(72).clamp(25, 95);
            args.extend(["-q:v".into(), qv.to_string()]);
        }
        if vcodec == "hevc_videotoolbox" {
            args.extend(["-tag:v".into(), "hvc1".into()]);
            if state.ten_bit {
                args.extend(["-profile:v".into(), "main10".into()]);
            }
        }
    } else if vcodec.contains("nvenc") {
        args.extend(["-preset".into(), "p4".into()]);
        if let Some(kb) = req_bitrate_kbps {
            args.extend(["-b:v".into(), format!("{kb}k")]);
        } else {
            let cq = req_crf.unwrap_or(23);
            args.extend(["-cq".into(), cq.to_string()]);
        }
    } else if vcodec == "libx264" || vcodec == "libx265" {
        args.extend(["-preset".into(), "fast".into()]);
        if let Some(kb) = req_bitrate_kbps {
            args.extend(["-b:v".into(), format!("{kb}k")]);
        } else {
            let crf = req_crf.unwrap_or_else(|| quality_to_crf(quality.unwrap_or(82)));
            args.extend(["-crf".into(), crf.to_string()]);
        }
        if let Some(tune) = &state.tune {
            args.extend(["-tune".into(), tune.clone()]);
        }
        if vcodec == "libx265" {
            args.extend(["-tag:v".into(), "hvc1".into()]);
            if state.ten_bit {
                args.extend(["-profile:v".into(), "main10".into()]);
            }
        }
    } else if vcodec == "libvpx-vp9" {
        if let Some(kb) = req_bitrate_kbps {
            args.extend(["-b:v".into(), format!("{kb}k")]);
        } else {
            let crf = req_crf.unwrap_or(30);
            args.extend(["-crf".into(), crf.to_string(), "-b:v".into(), "0".into()]);
        }
        args.extend(["-deadline".into(), "good".into(), "-cpu-used".into(), "4".into()]);
    } else if vcodec == "libsvtav1" {
        let crf = req_crf.unwrap_or(32);
        args.extend(["-crf".into(), crf.to_string(), "-preset".into(), "8".into()]);
    } else if vcodec == "prores_ks" || vcodec == "prores_videotoolbox" {
        let prof = if state.ten_bit { "3" } else { "2" };
        args.extend(["-profile:v".into(), prof.to_owned()]);
    } else if !is_hw && let Some(kb) = req_bitrate_kbps {
        args.extend(["-b:v".into(), format!("{kb}k")]);
    }

    if let Some(gop) = state.gop {
        args.extend(["-g".into(), gop.max(1).to_string()]);
    }
    if state.vsync_cfr {
        args.extend(["-fps_mode".into(), "cfr".into()]);
    }

    if let Some(pf) = &state.pix_fmt {
        args.extend(["-pix_fmt".into(), pf.clone()]);
    } else if state.ten_bit && target != Format::Y4m && !vcodec.contains("prores") {
        args.extend(["-pix_fmt".into(), "yuv420p10le".into()]);
    } else if target != Format::Y4m && !vcodec.contains("prores") {
        args.extend(["-pix_fmt".into(), "yuv420p".into()]);
    }

    if let Some((pass_num, passlog)) = two_pass {
        args.extend([
            "-pass".into(),
            pass_num.to_string(),
            "-passlogfile".into(),
            passlog.to_string_lossy().into_owned(),
        ]);
        if pass_num == 1 {
            args.extend(["-an".into(), "-f".into(), "null".into()]);
            args.push(out_path.to_string_lossy().into_owned());
            return args;
        }
    }

    if mute || state.boomerang || matches!(target, Format::Y4m | Format::Mjpeg) {
        args.push("-an".into());
    } else {
        if state.downmix_stereo {
            args.extend(["-ac".into(), "2".into()]);
        }
        if !afilters.is_empty() && !uses_complex {
            args.extend(["-af".into(), afilters.join(",")]);
        }
        if audio_in_idx.is_some() {
            args.push("-shortest".into());
        }
        let ab = state
            .audio_bitrate_kbps
            .map_or_else(|| "160k".to_owned(), |k| format!("{k}k"));
        if let Some(ac) = &state.audio_codec {
            match ac.to_ascii_lowercase().as_str() {
                "copy" => args.extend(["-c:a".into(), "copy".into()]),
                "opus" => args.extend(["-c:a".into(), "libopus".into(), "-b:a".into(), ab]),
                "flac" => args.extend(["-c:a".into(), "flac".into()]),
                "mp3" => args.extend(["-c:a".into(), "libmp3lame".into(), "-b:a".into(), ab]),
                "ac3" => args.extend(["-c:a".into(), "ac3".into(), "-b:a".into(), ab]),
                _ => args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), ab]),
            }
        } else {
            match target {
                Format::Webm => args.extend(["-c:a".into(), "libopus".into(), "-b:a".into(), "128k".into()]),
                Format::Ogv => args.extend(["-c:a".into(), "libvorbis".into(), "-b:a".into(), "128k".into()]),
                Format::Mov if vcodec.contains("prores") => {
                    args.extend(["-c:a".into(), "pcm_s16le".into()]);
                }
                _ => args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), ab]),
            }
        }
    }

    if state.keep_chapters {
        args.extend(["-map_chapters".into(), "0".into()]);
    } else {
        args.extend(["-map_chapters".into(), "-1".into()]);
    }
    if strip_meta {
        args.extend(["-map_metadata".into(), "-1".into()]);
    }
    if out_path.as_os_str() == "-" {
        append_pipe_muxer_args(&mut args, target);
    } else if faststart && matches!(target, Format::Mp4 | Format::Mov | Format::M4v) {
        args.extend(["-movflags".into(), "+faststart".into()]);
    }
    args.push(out_path.to_string_lossy().into_owned());
    args
}

fn append_pipe_muxer_args(args: &mut Vec<String>, target: Format) {
    match target {
        Format::Mp4 | Format::M4v => {
            args.extend([
                "-movflags".into(),
                "frag_keyframe+empty_moov".into(),
                "-f".into(),
                "mp4".into(),
            ]);
        }
        Format::Mov => {
            args.extend([
                "-movflags".into(),
                "frag_keyframe+empty_moov".into(),
                "-f".into(),
                "mov".into(),
            ]);
        }
        Format::Webm => args.extend(["-f".into(), "webm".into()]),
        Format::Ts => args.extend(["-f".into(), "mpegts".into()]),
        Format::Avi => args.extend(["-f".into(), "avi".into()]),
        Format::Flv => args.extend(["-f".into(), "flv".into()]),
        Format::Ogv => args.extend(["-f".into(), "ogg".into()]),
        Format::Y4m => args.extend(["-f".into(), "yuv4mpegpipe".into()]),
        Format::Mjpeg => args.extend(["-f".into(), "mjpeg".into()]),
        _ => args.extend(["-f".into(), "matroska".into()]),
    }
}

fn subtitle_codec_for_container(target: Format) -> &'static str {
    match target {
        Format::Mp4 | Format::Mov | Format::M4v | Format::ThreeGp => "mov_text",
        Format::Webm => "webvtt",
        _ => "srt",
    }
}

fn hwaccel_name_for_backend(backend: &str) -> Option<&'static str> {
    match backend {
        "videotoolbox" => Some("videotoolbox"),
        "nvenc" => Some("cuda"),
        "qsv" => Some("qsv"),
        "vaapi" => Some("vaapi"),
        _ => None,
    }
}

fn prepare_subtitle_file(dir: &Path, subtitle_text: &str, stem: &str) -> Result<PathBuf> {
    if Path::new(subtitle_text).is_file() {
        let is_ass = Path::new(subtitle_text)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ass") || ext.eq_ignore_ascii_case("ssa"));
        if is_ass {
            return Ok(PathBuf::from(subtitle_text));
        }
        let raw = fs::read_to_string(subtitle_text).map_err(|e| Error::io(Path::new(subtitle_text), e))?;
        let doc = subtitle::parse_subtitle_auto(&raw);
        let out = dir.join(format!("{stem}.srt"));
        fs::write(&out, subtitle::encode_srt(&doc).as_bytes()).map_err(|e| Error::io(&out, e))?;
        Ok(out)
    } else {
        let doc = subtitle::parse_subtitle_auto(subtitle_text);
        let out = dir.join(format!("{stem}.srt"));
        fs::write(&out, subtitle::encode_srt(&doc).as_bytes()).map_err(|e| Error::io(&out, e))?;
        Ok(out)
    }
}

fn escape_ffmpeg_filter_path(p: &Path) -> String {
    p.to_string_lossy()
        .replace('\\', "\\\\")
        .replace(':', "\\:")
        .replace('\'', "\\'")
}

fn pick_video_encoder(
    accel: &VideoAccelInfo,
    target: Format,
    req: VideoCodec,
    hw: bool,
) -> (String, bool) {
    let pick_hw = |hw_opt: &Option<String>, sw_default: &str| -> (String, bool) {
        if hw && let Some(enc) = hw_opt {
            let is_hw = enc.contains("videotoolbox")
                || enc.contains("nvenc")
                || enc.contains("qsv")
                || enc.contains("vaapi");
            return (enc.clone(), is_hw);
        }
        (sw_default.to_owned(), false)
    };

    match req {
        VideoCodec::H264 => pick_hw(&accel.h264_encoder, "libx264"),
        VideoCodec::H265 => pick_hw(&accel.hevc_encoder, "libx265"),
        VideoCodec::Av1 => pick_hw(&accel.av1_encoder, "libsvtav1"),
        VideoCodec::Vp9 => (
            accel
                .vp9_encoder
                .clone()
                .unwrap_or_else(|| "libvpx-vp9".to_owned()),
            false,
        ),
        VideoCodec::Prores => pick_hw(&accel.prores_encoder, "prores_ks"),
        VideoCodec::Mjpeg => ("mjpeg".to_owned(), false),
        VideoCodec::Copy => ("copy".to_owned(), false),
        VideoCodec::Auto => match target {
            Format::Webm => (
                accel
                    .vp9_encoder
                    .clone()
                    .unwrap_or_else(|| "libvpx-vp9".to_owned()),
                false,
            ),
            Format::Ogv => ("libtheora".to_owned(), false),
            Format::Mjpeg | Format::Avi => ("mjpeg".to_owned(), false),
            Format::Y4m => ("rawvideo".to_owned(), false),
            _ => pick_hw(&accel.h264_encoder, "libx264"),
        },
    }
}

fn containers_compatible_for_copy(source: Format, target: Format) -> bool {
    matches!(
        (source, target),
        (
            Format::Mp4 | Format::Mov | Format::Mkv | Format::M4v | Format::Ts | Format::Flv,
            Format::Mp4 | Format::Mov | Format::Mkv | Format::M4v | Format::Ts
        ) | (Format::Webm, Format::Webm | Format::Mkv)
    )
}

fn quality_to_crf(q: u8) -> u8 {
    let q = q.clamp(1, 100);
    (44u16.saturating_sub((u16::from(q) * 28) / 100)) as u8
}

fn build_input_args(
    in_path: &Path,
    trim_start: Option<f64>,
    trim_end: Option<f64>,
    trim_dur: Option<f64>,
    hwaccel: Option<&str>,
) -> Vec<String> {
    let mut args = vec![
        "-y".to_owned(),
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
    ];
    if let Some(hw) = hwaccel {
        args.extend(["-hwaccel".into(), hw.to_owned()]);
    }
    if let Some(s) = trim_start
        && s > 0.0
    {
        args.extend(["-ss".into(), format!("{s:.3}")]);
    }
    args.extend(["-i".into(), in_path.to_string_lossy().into_owned()]);
    if let Some(d) = trim_dur {
        args.extend(["-t".into(), format!("{d:.3}")]);
    } else if let Some(e) = trim_end {
        let dur = (e - trim_start.unwrap_or(0.0)).max(0.05);
        args.extend(["-t".into(), format!("{dur:.3}")]);
    }
    args
}

fn build_atempo_chain(mut factor: f64) -> Vec<String> {
    let mut chain = Vec::new();
    while factor > 2.0 {
        chain.push("atempo=2.0".to_owned());
        factor /= 2.0;
    }
    while factor < 0.5 {
        chain.push("atempo=0.5".to_owned());
        factor /= 0.5;
    }
    let mut s = String::new();
    let _ = write!(s, "atempo={factor:.4}");
    chain.push(s);
    chain
}

fn probe_cropdetect(in_path: &Path) -> Option<String> {
    let out = Command::new(ffmpeg_bin())
        .args([
            "-hide_banner",
            "-t",
            "2",
            "-i",
            in_path.to_string_lossy().as_ref(),
            "-vf",
            "cropdetect=24:2:0",
            "-f",
            "null",
            "-",
        ])
        .output()
        .ok()?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    stderr
        .lines()
        .rev()
        .find_map(|line| line.split("crop=").nth(1))
        .map(|expr| format!("crop={}", expr.split_whitespace().next().unwrap_or_default()))
}

/// Runs EBU R128 pass-1 loudness measurement and returns a linear pass-2 `loudnorm` filter
/// expression (falling back cleanly to single-pass `loudnorm` on short/silent streams).
fn measure_loudnorm_filter(in_path: &Path, i: f32, tp: f32, lra: f32) -> String {
    let i = sanitize_f32(i, -14.0, -70.0, -5.0);
    let tp = sanitize_f32(tp, -1.5, -9.0, 0.0);
    let lra = sanitize_f32(lra, 11.0, 1.0, 50.0);
    let base = format!("loudnorm=I={i:.1}:TP={tp:.1}:LRA={lra:.1}");
    let pass1_af = format!("{base}:print_format=json");
    let Ok(out) = Command::new(ffmpeg_bin())
        .args([
            "-hide_banner",
            "-i",
            in_path.to_string_lossy().as_ref(),
            "-vn",
            "-af",
            &pass1_af,
            "-f",
            "null",
            "-",
        ])
        .output()
    else {
        return base;
    };
    let stderr = String::from_utf8_lossy(&out.stderr);
    let Some(start) = stderr.rfind('{') else {
        return base;
    };
    let Some(end) = stderr[start..].find('}') else {
        return base;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&stderr[start..=start + end]) else {
        return base;
    };
    let get_f = |k: &str| {
        val.get(k)
            .and_then(serde_json::Value::as_str)
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    if let (Some(mi), Some(mtp), Some(mlra), Some(mth), Some(off)) = (
        get_f("input_i"),
        get_f("input_tp"),
        get_f("input_lra"),
        get_f("input_thresh"),
        get_f("target_offset"),
    ) {
        format!(
            "{base}:measured_I={mi:.2}:measured_TP={mtp:.2}:measured_LRA={mlra:.2}:measured_thresh={mth:.2}:offset={off:.2}:linear=true"
        )
    } else {
        base
    }
}

/// Runs `silencedetect` and builds synchronized `select` / `aselect` jump-cut filter expressions
/// for all non-silent speech/action intervals.
fn build_silence_trim_filters(
    in_path: &Path,
    total_dur: Option<f64>,
    noise_db: f32,
    min_silence: f32,
) -> Option<(String, String, usize)> {
    let noise_db = sanitize_f32(noise_db, -35.0, -90.0, -5.0);
    let min_silence = sanitize_f32(min_silence, 0.5, 0.05, 60.0);
    let af = format!("silencedetect=noise={noise_db:.1}dB:d={min_silence:.2}");
    let out = Command::new(ffmpeg_bin())
        .args([
            "-hide_banner",
            "-i",
            in_path.to_string_lossy().as_ref(),
            "-vn",
            "-af",
            &af,
            "-f",
            "null",
            "-",
        ])
        .output()
        .ok()?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    let mut silences: Vec<(f64, f64)> = Vec::new();
    let mut cur_start: Option<f64> = None;
    for line in stderr.lines() {
        if let Some(rest) = line.split("silence_start:").nth(1)
            && let Some(tok) = rest.split_whitespace().next()
            && let Ok(t) = tok.parse::<f64>()
        {
            cur_start = Some(t);
        } else if let Some(rest) = line.split("silence_end:").nth(1)
            && let Some(tok) = rest.split_whitespace().next()
            && let Ok(t_end) = tok.parse::<f64>()
        {
            let s = cur_start.take().unwrap_or(0.0);
            if t_end > s {
                silences.push((s, t_end));
            }
        }
    }
    if silences.is_empty() {
        return None;
    }
    let dur = total_dur.unwrap_or_else(|| silences.last().map_or(10.0, |&(_, e)| e + 1.0));
    let mut keep: Vec<(f64, f64)> = Vec::new();
    let mut cursor = 0.0f64;
    for (s, e) in silences {
        if s > cursor + 0.05 {
            keep.push((cursor, s));
        }
        cursor = cursor.max(e);
    }
    if dur > cursor + 0.05 {
        keep.push((cursor, dur));
    }
    if keep.is_empty() {
        return None;
    }
    let expr: Vec<String> = keep
        .iter()
        .map(|(a, b)| format!("between(t,{a:.3},{b:.3})"))
        .collect();
    let joined = expr.join("+");
    Some((
        format!("select='{joined}',setpts=N/FRAME_RATE/TB"),
        format!("aselect='{joined}',asetpts=N/SR/TB"),
        keep.len(),
    ))
}

fn inject_threads_arg(args: &[String], threads: Option<u32>) -> Vec<String> {
    let Some(t) = threads.filter(|n| *n > 0) else {
        return args.to_vec();
    };
    let mut out = Vec::with_capacity(args.len() + 2);
    if args.len() > 1 {
        out.extend_from_slice(&args[..args.len() - 1]);
        out.push("-threads".to_owned());
        out.push(t.to_string());
        out.push(args[args.len() - 1].clone());
    } else {
        out.extend_from_slice(args);
    }
    out
}

fn run_ffmpeg(args: &[String]) -> Result<()> {
    run_ffmpeg_timed(args, VideoExecConfig::default())
}

fn run_ffmpeg_timed(args: &[String], config: VideoExecConfig) -> Result<()> {
    let final_args = inject_threads_arg(args, config.threads);
    let Some(secs) = config.timeout_secs else {
        let out = Command::new(ffmpeg_bin())
            .args(&final_args)
            .output()
            .map_err(|e| Error::codec("video", format!("ffmpeg spawn failed: {e}")))?;
        return if out.status.success() {
            Ok(())
        } else {
            Err(Error::codec(
                "video",
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            ))
        };
    };

    let mut child = Command::new(ffmpeg_bin())
        .args(&final_args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::codec("video", format!("ffmpeg spawn failed: {e}")))?;
    let deadline = Instant::now() + Duration::from_secs(secs.max(1));
    loop {
        if let Some(_status) = child
            .try_wait()
            .map_err(|e| Error::codec("video", format!("ffmpeg wait failed: {e}")))?
        {
            let out = child
                .wait_with_output()
                .map_err(|e| Error::codec("video", format!("ffmpeg wait failed: {e}")))?;
            return if out.status.success() {
                Ok(())
            } else {
                Err(Error::codec(
                    "video",
                    String::from_utf8_lossy(&out.stderr).trim().to_owned(),
                ))
            };
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::codec(
                "video",
                format!("ffmpeg timed out after {secs}s (process killed)"),
            ));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn run_ffmpeg_with_progress_cfg(
    args: &[String],
    total_dur_secs: Option<f64>,
    stage: &str,
    config: VideoExecConfig,
    on_progress: &mut Option<&mut dyn FnMut(VideoProgress)>,
) -> Result<()> {
    let Some(cb) = on_progress.as_mut() else {
        return run_ffmpeg_timed(args, config);
    };
    let threaded = inject_threads_arg(args, config.threads);
    let mut full_args = Vec::with_capacity(threaded.len() + 3);
    full_args.extend(["-progress".to_owned(), "pipe:1".to_owned(), "-nostats".to_owned()]);
    full_args.extend(threaded);

    let mut child = Command::new(ffmpeg_bin())
        .args(&full_args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::codec("video", format!("ffmpeg spawn failed: {e}")))?;

    let deadline = config
        .timeout_secs
        .map(|s| Instant::now() + Duration::from_secs(s.max(1)));

    // Read ffmpeg progress lines on a background thread so wall-clock timeouts still kill
    // silent or stalled streams instead of blocking indefinitely on `reader.lines()`.
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let reader_handle = child.stdout.take().map(|stdout| {
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(std::result::Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        })
    });

    let mut out_time_secs = 0.0f64;
    let mut fps = 0.0f32;
    let mut speed = String::from("0x");

    loop {
        if let Some(dl) = deadline
            && Instant::now() >= dl
        {
            let _ = child.kill();
            let _ = child.wait();
            if let Some(h) = reader_handle {
                let _ = h.join();
            }
            return Err(Error::codec(
                "video",
                format!(
                    "ffmpeg timed out after {}s (process killed)",
                    config.timeout_secs.unwrap_or(0)
                ),
            ));
        }

        match rx.recv_timeout(Duration::from_millis(25)) {
            Ok(line) => {
                if let Some(v) = line.strip_prefix("out_time_us=") {
                    if let Ok(us) = v.trim().parse::<i64>()
                        && us >= 0
                    {
                        out_time_secs = (us as f64) / 1_000_000.0;
                    }
                } else if let Some(v) = line.strip_prefix("fps=") {
                    if let Ok(f) = v.trim().parse::<f32>()
                        && f.is_finite()
                    {
                        fps = f;
                    }
                } else if let Some(v) = line.strip_prefix("speed=") {
                    v.trim().clone_into(&mut speed);
                } else if let Some(v) = line.strip_prefix("progress=") {
                    let done = v.trim() == "end";
                    let percent = if done {
                        Some(100.0)
                    } else {
                        total_dur_secs
                            .map(|d| ((out_time_secs / d.max(0.05)) * 100.0).clamp(0.0, 99.9) as f32)
                    };
                    cb(VideoProgress {
                        percent,
                        out_time_secs,
                        fps,
                        speed: speed.clone(),
                        stage: if done { "done".to_owned() } else { stage.to_owned() },
                    });
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    if let Some(h) = reader_handle {
        let _ = h.join();
    }

    let output = child
        .wait_with_output()
        .map_err(|e| Error::codec("video", format!("ffmpeg wait failed: {e}")))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(Error::codec(
            "video",
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ))
    }
}

fn make_temp_dir(tag: &str) -> Result<PathBuf> {
    let id = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("export2_{tag}_{}_{id}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    Ok(dir)
}
