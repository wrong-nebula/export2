//! Hardware-accelerated native video & compressed-audio transcoder.
//!
//! Automatically detects GPU / Media Engine encoders (`h264_videotoolbox`, `hevc_videotoolbox`,
//! `prores_videotoolbox`, `h264_nvenc`, `hevc_nvenc`, `av1_nvenc`, `h264_qsv`, `h264_vaapi`),
//! executes zero-copy stream-copy remuxing (`-c copy +faststart`) when containers change without
//! pixel edits, and composes `HandBrake` presets, LUTs, autocrop, deinterlacing, subtitle burn-in,
//! EBU R128 loudness normalization, and exact `target-size` bitrate budgets in a single pass.

#![expect(
    clippy::too_many_lines,
    reason = "single cohesive hardware-probing and ffmpeg filter-graph compiler"
)]

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::engines::palette;
use crate::error::{Error, Result};
use crate::format::Format;
use crate::recipe::{Operation, VideoCodec, VideoPreset};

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

/// Probes host hardware video encoders once and caches the result.
#[must_use]
pub fn probe_video_accel() -> &'static VideoAccelInfo {
    ACCEL_PROBE.get_or_init(|| {
        let Ok(out) = Command::new("ffmpeg")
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

        let (backend, h264, hevc, av1, prores) = if cfg!(target_os = "macos") && has("h264_videotoolbox") {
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
    if target == Format::M3u8 || target == Format::Html || target == Format::Ascii || target == Format::Ansi {
        return false;
    }
    // Always accelerate compressed video containers, audio extractions, or hardware codecs/presets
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
    );
    let wants_hw_op = ops.iter().any(|op| {
        matches!(
            op,
            Operation::VideoPreset { .. }
                | Operation::VideoCodec { .. }
                | Operation::VideoDeinterlace
                | Operation::VideoBurnSubtitles { .. }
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
    let out = Command::new("ffmpeg")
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
pub(crate) fn encode_audio_from_wav_native(wav_bytes: &[u8], target: Format, quality: Option<u8>) -> Result<Vec<u8>> {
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

    let out = Command::new("ffmpeg")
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

/// Hardware-accelerated native video transcoding, zero-copy remuxing, GIF palettegen, and storyboard extraction.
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

    let result = run_native_pipeline(accel, &dir, &in_path, &out_path, source, bytes, target, ops, quality);
    let _ = fs::remove_dir_all(&dir);
    result
}

#[allow(clippy::too_many_arguments)]
fn run_native_pipeline(
    accel: &VideoAccelInfo,
    dir: &std::path::Path,
    in_path: &std::path::Path,
    out_path: &std::path::Path,
    source: Format,
    bytes: &[u8],
    target: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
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

    // 1. Apply preset defaults first so explicit ops override them cleanly
    for op in ops {
        if let Operation::VideoPreset { preset } = op {
            match preset {
                VideoPreset::Web1080p => {
                    vfilters.push("scale='min(1920,iw)':'min(1080,ih)':force_original_aspect_ratio=decrease".into());
                    req_codec = VideoCodec::H264;
                    faststart = true;
                    log.push("preset web-1080p (1080p H.264 +faststart)".into());
                }
                VideoPreset::Web720p => {
                    vfilters.push("scale='min(1280,iw)':'min(720,ih)':force_original_aspect_ratio=decrease".into());
                    req_codec = VideoCodec::H264;
                    req_crf = Some(24);
                    faststart = true;
                    log.push("preset web-720p (720p H.264 +faststart)".into());
                }
                VideoPreset::SocialVertical => {
                    vfilters.push("scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920".into());
                    vfilters.push("fps=30".into());
                    req_codec = VideoCodec::H264;
                    faststart = true;
                    log.push("preset social-vertical (1080x1920 30fps)".into());
                }
                VideoPreset::XTwitter => {
                    vfilters.push("scale='min(1920,iw)':'min(1080,ih)':force_original_aspect_ratio=decrease".into());
                    let src_fps = crate::engines::video::inspect(source, bytes)
                        .video
                        .and_then(|v| v.fps)
                        .unwrap_or(30.0);
                    if src_fps > 60.0 {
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
                vfilters.push(format!("fps={fps:.3}"));
                log.push(format!("set framerate {fps:.2} fps"));
            }
            Operation::VideoSpeed { factor } => {
                let f = f64::from((*factor).clamp(0.1, 16.0));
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
                let sub_path = if std::path::Path::new(subtitle_text).is_file() {
                    let raw = fs::read_to_string(subtitle_text).unwrap_or_default();
                    if subtitle_text.to_ascii_lowercase().ends_with(".ass")
                        || subtitle_text.to_ascii_lowercase().ends_with(".ssa")
                    {
                        PathBuf::from(subtitle_text)
                    } else {
                        let doc = crate::engines::subtitle::parse_subtitle_auto(&raw);
                        let p = dir.join("captions.srt");
                        let _ = fs::write(&p, crate::engines::subtitle::encode_srt(&doc).as_bytes());
                        p
                    }
                } else {
                    let doc = crate::engines::subtitle::parse_subtitle_auto(subtitle_text);
                    let p = dir.join("captions.srt");
                    let _ = fs::write(&p, crate::engines::subtitle::encode_srt(&doc).as_bytes());
                    p
                };
                let escaped = sub_path
                    .to_string_lossy()
                    .replace('\\', "\\\\")
                    .replace(':', "\\:")
                    .replace('\'', "\\'");
                vfilters.push(format!("subtitles='{escaped}'"));
                log.push("burn subtitles onto video".into());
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
                if brightness.abs() > 0.001 || contrast.abs() > 0.001 || saturation.abs() > 0.001 {
                    let b = brightness.clamp(-1.0, 1.0);
                    let c = (1.0 + contrast).clamp(0.1, 3.0);
                    let s = (1.0 + saturation).clamp(0.0, 3.0);
                    vfilters.push(format!("eq=brightness={b:.3}:contrast={c:.3}:saturation={s:.3}"));
                }
                if *blur > 0.05 {
                    vfilters.push(format!("gblur=sigma={:.2}", blur.clamp(0.1, 32.0)));
                }
                log.push("apply video color grading".into());
            }
            Operation::Lut3d { .. } => {
                let cube_path = dir.join("grade.cube");
                let cube_text = palette::bake_cube_lut_from_ops(std::slice::from_ref(op), 17);
                if fs::write(&cube_path, cube_text.as_bytes()).is_ok() {
                    let escaped = cube_path.to_string_lossy().replace(':', "\\:");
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

    // Optional HandBrake-style black-bar autocrop via fast 1.5s cropdetect probe
    if autocrop_requested {
        if let Some(crop_expr) = probe_cropdetect(in_path) {
            vfilters.insert(0, crop_expr.clone());
            log.push(format!("autocrop black bars ({crop_expr})"));
        }
    }

    // 3. Special target: Audio-only extraction from video
    if target.is_audio() {
        let mut args = build_input_args(in_path, trim_start, trim_end, trim_dur);
        args.push("-vn".into());
        if !afilters.is_empty() {
            args.extend(["-af".into(), afilters.join(",")]);
        }
        match target {
            Format::Wav => args.extend(["-c:a".into(), "pcm_s16le".into()]),
            Format::Mp3 => args.extend(["-c:a".into(), "libmp3lame".into(), "-b:a".into(), "192k".into()]),
            Format::Opus => args.extend(["-c:a".into(), "libopus".into(), "-b:a".into(), "128k".into()]),
            Format::Ogg => args.extend(["-c:a".into(), "libvorbis".into(), "-b:a".into(), "160k".into()]),
            Format::M4a => args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "192k".into()]),
            Format::Flac => args.extend(["-c:a".into(), "flac".into()]),
            _ => {}
        }
        args.push(out_path.to_string_lossy().into_owned());
        run_ffmpeg(&args)?;
        log.push(format!("extract audio track -> {target}"));
        let out_bytes = fs::read(out_path).map_err(|e| Error::io(out_path, e))?;
        return Ok((out_bytes, log));
    }

    // 4. Special target: Still frame extraction or Contact Sheet PNG/WebP/JPEG
    if matches!(target, Format::Png | Format::Webp | Format::Jpeg) {
        let mut args = build_input_args(in_path, extract_frame_at.or(trim_start), None, None);
        if let Some((cols, rows)) = contact_grid {
            let n = (cols * rows).max(1);
            let frame_count = crate::engines::video::inspect(source, bytes)
                .video
                .and_then(|v| v.frame_count)
                .unwrap_or(u64::from(n));
            let step = (frame_count / u64::from(n)).max(1);
            let mut vf = vfilters;
            if step > 1 {
                vf.push(format!("select='not(mod(n\\,{step}))'"));
            }
            vf.push(format!(
                "scale=320:-1,tile={cols}x{rows}:padding=6:margin=8:color=0x0e0f13"
            ));
            args.extend(["-vf".into(), vf.join(","), "-vsync".into(), "vfr".into(), "-frames:v".into(), "1".into()]);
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
        let out_bytes = fs::read(out_path).map_err(|e| Error::io(out_path, e))?;
        return Ok((out_bytes, log));
    }

    // 5. Special target: 2-pass Palette-Optimized High-Quality GIF
    if target == Format::Gif {
        let mut args = build_input_args(in_path, trim_start, trim_end, trim_dur);
        let pre = if vfilters.is_empty() {
            "fps=15,scale='min(720,iw)':-1:flags=lanczos".to_owned()
        } else {
            vfilters.join(",")
        };
        let graph = format!("{pre},split[s0][s1];[s0]palettegen=stats_mode=diff[p];[s1][p]paletteuse=dither=sierra2_4a");
        args.extend(["-vf".into(), graph, "-loop".into(), "0".into()]);
        args.push(out_path.to_string_lossy().into_owned());
        run_ffmpeg(&args)?;
        if !gif_hq {
            log.push("encode 2-pass palettegen GIF".into());
        }
        let out_bytes = fs::read(out_path).map_err(|e| Error::io(out_path, e))?;
        return Ok((out_bytes, log));
    }

    // 6. Zero-copy Stream-Copy Fast-Path (1000x realtime lossless remux!)
    let can_stream_copy = vfilters.is_empty()
        && afilters.is_empty()
        && target_kb.is_none()
        && req_crf.is_none()
        && req_bitrate_kbps.is_none()
        && matches!(req_codec, VideoCodec::Auto | VideoCodec::Copy)
        && containers_compatible_for_copy(source, target);

    if can_stream_copy {
        let mut args = build_input_args(in_path, trim_start, trim_end, trim_dur);
        args.extend(["-c:v".into(), "copy".into()]);
        if mute {
            args.push("-an".into());
        } else {
            args.extend(["-c:a".into(), "copy".into()]);
        }
        if strip_meta {
            args.extend(["-map_metadata".into(), "-1".into()]);
        }
        if faststart && matches!(target, Format::Mp4 | Format::Mov | Format::M4v) {
            args.extend(["-movflags".into(), "+faststart".into()]);
        }
        args.push(out_path.to_string_lossy().into_owned());
        if run_ffmpeg(&args).is_ok() {
            log.push(format!("zero-copy stream remux {source} -> {target} (-c copy)"));
            let out_bytes = fs::read(out_path).map_err(|e| Error::io(out_path, e))?;
            return Ok((out_bytes, log));
        }
    }

    // 7. Hardware-First Transcode (with automatic software fallback)
    if let Some(max_kb) = target_kb {
        let dur = crate::engines::video::inspect(source, bytes)
            .video
            .and_then(|v| v.duration_secs)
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

    let (vcodec, is_hw) = pick_video_encoder(accel, target, req_codec, hw_accel);
    let mut attempt_args = build_transcode_args(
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
    );

    if run_ffmpeg(&attempt_args).is_err() && is_hw {
        // Clean software fallback if hardware encoder rejects odd format/profile
        let (sw_codec, _) = pick_video_encoder(accel, target, req_codec, false);
        attempt_args = build_transcode_args(
            in_path,
            out_path,
            target,
            &sw_codec,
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
        );
        run_ffmpeg(&attempt_args)?;
        log.push(format!("transcode {source} -> {target} ({sw_codec} software)"));
    } else {
        let tag = if is_hw { accel.backend.as_str() } else { "software" };
        log.push(format!("transcode {source} -> {target} ({vcodec} via {tag})"));
    }

    let out_bytes = fs::read(out_path).map_err(|e| Error::io(out_path, e))?;
    Ok((out_bytes, log))
}

#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
fn build_transcode_args(
    in_path: &std::path::Path,
    out_path: &std::path::Path,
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
) -> Vec<String> {
    let mut args = build_input_args(in_path, trim_start, trim_end, trim_dur);

    // Ensure even pixel dimensions for YUV420p codecs
    let mut vf = vfilters.to_vec();
    if matches!(
        target,
        Format::Mp4 | Format::Mov | Format::Mkv | Format::Webm | Format::M4v | Format::ThreeGp | Format::Flv | Format::Ts | Format::Ogv
    ) {
        vf.push("scale=trunc(iw/2)*2:trunc(ih/2)*2".into());
    }
    if !vf.is_empty() {
        args.extend(["-vf".into(), vf.join(",")]);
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
        if vcodec == "libx265" {
            args.extend(["-tag:v".into(), "hvc1".into()]);
        }
    } else if vcodec == "libvpx-vp9" {
        let crf = req_crf.unwrap_or(30);
        args.extend(["-crf".into(), crf.to_string(), "-b:v".into(), "0".into(), "-deadline".into(), "good".into(), "-cpu-used".into(), "4".into()]);
    } else if vcodec == "libsvtav1" {
        let crf = req_crf.unwrap_or(32);
        args.extend(["-crf".into(), crf.to_string(), "-preset".into(), "8".into()]);
    } else if vcodec == "prores_ks" || vcodec == "prores_videotoolbox" {
        args.extend(["-profile:v".into(), "2".into()]);
    } else if !is_hw && let Some(kb) = req_bitrate_kbps {
        args.extend(["-b:v".into(), format!("{kb}k")]);
    }

    if target != Format::Y4m && !vcodec.contains("prores") {
        args.extend(["-pix_fmt".into(), "yuv420p".into()]);
    }

    if mute || matches!(target, Format::Y4m | Format::Mjpeg) {
        args.push("-an".into());
    } else {
        if !afilters.is_empty() {
            args.extend(["-af".into(), afilters.join(",")]);
        }
        match target {
            Format::Webm => args.extend(["-c:a".into(), "libopus".into(), "-b:a".into(), "128k".into()]),
            Format::Ogv => args.extend(["-c:a".into(), "libvorbis".into(), "-b:a".into(), "128k".into()]),
            Format::Mov if vcodec.contains("prores") => {
                args.extend(["-c:a".into(), "pcm_s16le".into()]);
            }
            _ => args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "160k".into()]),
        }
    }

    if strip_meta {
        args.extend(["-map_metadata".into(), "-1".into()]);
    }
    if faststart && matches!(target, Format::Mp4 | Format::Mov | Format::M4v) {
        args.extend(["-movflags".into(), "+faststart".into()]);
    }
    args.push(out_path.to_string_lossy().into_owned());
    args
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
            accel.vp9_encoder.clone().unwrap_or_else(|| "libvpx-vp9".to_owned()),
            false,
        ),
        VideoCodec::Prores => pick_hw(&accel.prores_encoder, "prores_ks"),
        VideoCodec::Mjpeg => ("mjpeg".to_owned(), false),
        VideoCodec::Copy => ("copy".to_owned(), false),
        VideoCodec::Auto => match target {
            Format::Webm => (
                accel.vp9_encoder.clone().unwrap_or_else(|| "libvpx-vp9".to_owned()),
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
    // Map quality 100 -> CRF 16, quality 80 -> CRF 22, quality 50 -> CRF 30
    (44u16.saturating_sub((u16::from(q) * 28) / 100)) as u8
}

fn build_input_args(
    in_path: &std::path::Path,
    trim_start: Option<f64>,
    trim_end: Option<f64>,
    trim_dur: Option<f64>,
) -> Vec<String> {
    let mut args = vec![
        "-y".to_owned(),
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
    ];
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

fn probe_cropdetect(in_path: &std::path::Path) -> Option<String> {
    let out = Command::new("ffmpeg")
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

fn run_ffmpeg(args: &[String]) -> Result<()> {
    let out = Command::new("ffmpeg")
        .args(args)
        .output()
        .map_err(|e| Error::codec("video", format!("ffmpeg spawn failed: {e}")))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(Error::codec(
            "video",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ))
    }
}

fn make_temp_dir(tag: &str) -> Result<PathBuf> {
    let id = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("export2_{tag}_{}_{id}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    Ok(dir)
}
