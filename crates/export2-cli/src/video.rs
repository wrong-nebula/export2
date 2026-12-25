//! Hardware-accelerated video CLI (`export2 video`, `export2 video-concat`, `export2 video-diff`)
//! powered by `export2-core`.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Args;
use export2_core::{
    Anchor, Operation, ProcessOptions, ResizeMode, VideoCodec, VideoPreset, capture_live_stream,
    concat_videos, detect_video_scenes, export_cmaf_dash_hls, export_hls_ladder,
    export_video_sprites_vtt, ffmpeg_bin, ffprobe_bin, is_stream_url, measure_video_quality,
    probe_capabilities, probe_video_accel, process_file_with_options_and_progress,
    split_video_segments, transcode_video_chunked,
};
use serde_json::json;

/// Full `HandBrake` + `FFmpeg` parity flags for `export2 video`.
#[derive(Debug, Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "clap CLI flag struct exposes explicit boolean switches"
)]
pub struct VideoArgs {
    /// Input video file path (`.mp4`, `.mov`, `.mkv`, `.webm`, `.avi`, `.ts`, `.y4m`, etc.).
    pub input: PathBuf,
    /// Output file path (or output directory for `--hls` / `--split-secs`).
    #[arg(short, long)]
    pub output: PathBuf,
    /// HandBrake-style preset (`web-1080p`, `web-720p`, `discord-8mb`, `social-vertical`, `x-twitter`, `apple-hevc`, `archive-av1`, `prores-422`, `remux-fast`, `gif-hq`, `thumbnail-sheet`).
    #[arg(long)]
    pub preset: Option<String>,
    /// Video codec (`auto`, `h264`, `h265`, `av1`, `vp9`, `prores`, `mjpeg`, `copy`).
    #[arg(long)]
    pub codec: Option<String>,
    /// Visual quality (`1..=100`).
    #[arg(short, long)]
    pub quality: Option<u8>,
    /// Target output byte size (e.g. `8mb`, `25mb`, `500kb`, or raw kilobytes).
    #[arg(long)]
    pub target_size: Option<String>,
    /// Enable true 2-pass ABR encoding (ideal with `--target-size`).
    #[arg(long)]
    pub two_pass: bool,
    /// Enable GPU hardware decode (`-hwaccel videotoolbox|cuda|auto`).
    #[arg(long)]
    pub hwaccel: bool,
    /// Encode 10-bit color (`yuv420p10le` / `p010le`).
    #[arg(long)]
    pub ten_bit: bool,
    /// Explicit pixel format override (e.g. `yuv420p`, `yuv420p10le`, `yuv444p`).
    #[arg(long)]
    pub pix_fmt: Option<String>,
    /// Keyframe interval (GOP size in frames).
    #[arg(long)]
    pub gop: Option<u32>,
    /// Enforce constant frame rate (`CFR`) output.
    #[arg(long)]
    pub cfr: bool,
    /// Encoder tune hint (e.g. `film`, `animation`, `fastdecode`, `zerolatency`).
    #[arg(long)]
    pub tune: Option<String>,
    /// Stream-copy video/audio losslessly without re-encoding (`-c copy`).
    #[arg(long)]
    pub lossless: bool,
    /// Tone-map HDR10/HLG video to Rec.709 SDR (`hable`, `mobius`, `reinhard`, `clip`).
    #[arg(long, num_args = 0..=1, default_missing_value = "hable")]
    pub hdr_to_sdr: Option<String>,
    /// Optional framerate (`1..=120`).
    #[arg(long)]
    pub fps: Option<f32>,
    /// Optional output width in pixels (aspect-preserving unless `--height` also set).
    #[arg(long)]
    pub width: Option<u32>,
    /// Optional output height in pixels.
    #[arg(long)]
    pub height: Option<u32>,
    /// Trim start timestamp in seconds.
    #[arg(long)]
    pub start: Option<f64>,
    /// Trim end timestamp in seconds.
    #[arg(long)]
    pub end: Option<f64>,
    /// Trim duration in seconds.
    #[arg(long)]
    pub duration: Option<f64>,
    /// Playback speed multiplier (e.g. `2.0` timelapse, `0.5` slow-motion).
    #[arg(long)]
    pub speed: Option<f32>,
    /// Rotate video clockwise (`90`, `180`, `270`).
    #[arg(long)]
    pub rotate: Option<i32>,
    /// Mirror horizontally.
    #[arg(long)]
    pub flip_h: bool,
    /// Mirror vertically.
    #[arg(long)]
    pub flip_v: bool,
    /// Explicit crop rectangle (`WxH+X+Y` or `X,Y,W,H`).
    #[arg(long)]
    pub crop: Option<String>,
    /// Fade-in duration in seconds.
    #[arg(long)]
    pub fade_in: Option<f32>,
    /// Fade-out duration in seconds.
    #[arg(long)]
    pub fade_out: Option<f32>,
    /// Spatial/temporal denoise strength (`0.0..=10.0`).
    #[arg(long)]
    pub denoise: Option<f32>,
    /// Unsharp mask sharpen strength (`0.0..=3.0`).
    #[arg(long)]
    pub sharpen: Option<f32>,
    /// Stabilize shaky camera footage (2-pass vidstab / deshake).
    #[arg(long)]
    pub stabilize: bool,
    /// Reverse video and audio playback.
    #[arg(long)]
    pub reverse: bool,
    /// Create seamless forward+reverse boomerang loop.
    #[arg(long)]
    pub boomerang: bool,
    /// Strip audio tracks completely.
    #[arg(long)]
    pub mute: bool,
    /// Move MP4/MOV `moov` atom to front for instant web streaming (`+faststart`).
    #[arg(long)]
    pub faststart: bool,
    /// Deinterlace interlaced broadcast/DVD video (`bwdif`).
    #[arg(long)]
    pub deinterlace: bool,
    /// Automatically detect and crop black letterbox/pillarbox bars.
    #[arg(long)]
    pub autocrop: bool,
    /// Path to `.srt`/`.vtt`/`.ass` subtitle file to hardcode (burn-in).
    #[arg(long)]
    pub burn_subtitles: Option<PathBuf>,
    /// Path to `.srt`/`.vtt`/`.ass` subtitle file to soft-mux as selectable track.
    #[arg(long)]
    pub mux_subtitle: Option<PathBuf>,
    /// ISO-639 language tag for `--mux-subtitle` (default `eng`).
    #[arg(long, default_value = "eng")]
    pub sub_lang: String,
    /// Select 0-based audio stream index.
    #[arg(long)]
    pub audio_track: Option<u32>,
    /// Select 0-based subtitle stream index to preserve.
    #[arg(long)]
    pub subtitle_track: Option<u32>,
    /// Keep all source audio tracks instead of only the primary stream.
    #[arg(long)]
    pub keep_all_audio: bool,
    /// Drop source chapter markers instead of preserving them.
    #[arg(long)]
    pub no_chapters: bool,
    /// Audio encoder override (`aac`, `opus`, `copy`, `flac`, `mp3`).
    #[arg(long)]
    pub audio_codec: Option<String>,
    /// Audio bitrate in kbps (e.g. `128`, `192`, `320`).
    #[arg(long)]
    pub audio_bitrate: Option<u32>,
    /// Downmix surround audio (5.1/7.1) to stereo (`-ac 2`).
    #[arg(long)]
    pub stereo: bool,
    /// Replace source audio with an external audio file.
    #[arg(long)]
    pub replace_audio: Option<PathBuf>,
    /// Mix ratio of original audio (`0.0` = full replace, `0.25` = duck original to 25%).
    #[arg(long, default_value_t = 0.0)]
    pub mix_audio: f32,
    /// Overlay watermark image or picture-in-picture video file.
    #[arg(long)]
    pub overlay: Option<PathBuf>,
    /// Overlay corner anchor (`top-left`, `top-right`, `bottom-left`, `bottom-right`, `center`).
    #[arg(long, default_value = "bottom-right")]
    pub overlay_anchor: String,
    /// Overlay width fraction relative to main video (`0.05..=1.0`).
    #[arg(long, default_value_t = 0.2)]
    pub overlay_scale: f32,
    /// Overlay opacity (`0.05..=1.0`).
    #[arg(long, default_value_t = 0.9)]
    pub overlay_opacity: f32,
    /// Render a `CxR` video contact sheet / storyboard (e.g. `4x4`).
    #[arg(long)]
    pub storyboard: Option<String>,
    /// Losslessly split input into keyframe-aligned chunks of N seconds into `--output` directory.
    #[arg(long)]
    pub split_secs: Option<u32>,
    /// Export an adaptive multi-rendition HLS ladder (`1080p`/`720p`/`480p` `master.m3u8` + `.ts`) into `--output` directory.
    #[arg(long)]
    pub hls: bool,
    /// HLS segment duration in seconds when `--hls` or `--cmaf` is active.
    #[arg(long, default_value_t = 4)]
    pub hls_segment_secs: u32,
    /// Package modern single-package CMAF fMP4 (MPEG-DASH `manifest.mpd` + CMAF HLS `master.m3u8`) into `--output` directory.
    #[arg(long)]
    pub cmaf: bool,
    /// Normalize audio to broadcast EBU R128 loudness (2-pass `loudnorm`).
    #[arg(long)]
    pub loudnorm: bool,
    /// Target integrated loudness in LUFS when `--loudnorm` is enabled (default `-14.0` web, use `-24.0` broadcast).
    #[arg(long, default_value_t = -14.0, allow_hyphen_values = true)]
    pub target_lufs: f32,
    /// True-peak ceiling in dBTP for `--loudnorm` (default `-1.5`).
    #[arg(long, default_value_t = -1.5, allow_hyphen_values = true)]
    pub true_peak: f32,
    /// Detect dead-air silence spans (`silencedetect`) and jump-cut them cleanly.
    #[arg(long)]
    pub trim_silence: bool,
    /// Silence noise threshold in dB for `--trim-silence` (default `-35.0`).
    #[arg(long, default_value_t = -35.0, allow_hyphen_values = true)]
    pub silence_db: f32,
    /// Minimum silence duration in seconds before cutting (default `0.5`).
    #[arg(long, default_value_t = 0.5)]
    pub min_silence: f32,
    /// Detect scene cuts, extract keyframes, and save a hero thumbnail into this directory.
    #[arg(long)]
    pub scenes_dir: Option<PathBuf>,
    /// Scene-change sensitivity threshold (`0.05..=0.95`, default `0.3`).
    #[arg(long, default_value_t = 0.3)]
    pub scene_threshold: f32,
    /// Maximum scene keyframes to extract when `--scenes-dir` is set.
    #[arg(long, default_value_t = 24)]
    pub max_scenes: usize,
    /// Export player-ready hover-scrub JPEG sprite sheet (`sprites.jpg`) and `thumbs.vtt` into this directory.
    #[arg(long)]
    pub sprites_dir: Option<PathBuf>,
    /// Capture interval in seconds between sprite frames (default `2.0`).
    #[arg(long, default_value_t = 2.0)]
    pub sprite_interval: f32,
    /// Grid columns for `--sprites-dir` (default `5`).
    #[arg(long, default_value_t = 5)]
    pub sprite_cols: u32,
    /// Tile width in pixels for `--sprites-dir` (default `160`).
    #[arg(long, default_value_t = 160)]
    pub sprite_width: u32,
    /// Parallel GOP-chunked transcoding: split on keyframes every N seconds, encode concurrently, and concat back.
    #[arg(long)]
    pub chunked_secs: Option<u32>,
    /// Concurrent chunk workers for `--chunked-secs` (default `4`).
    #[arg(long, default_value_t = 4)]
    pub jobs: usize,
    /// Cap `FFmpeg` CPU threads per process (`-threads N`).
    #[arg(long)]
    pub threads: Option<u32>,
    /// Kill `ffmpeg` and fail if a transcode exceeds this wall-clock timeout in seconds.
    #[arg(long)]
    pub timeout: Option<u64>,
    /// Write output to a sibling temp file and atomically rename on completion.
    #[arg(long)]
    pub atomic: bool,
    /// Capture duration in seconds when ingesting a live `rtmp://`/`rtsp://`/`srt://` stream.
    #[arg(long)]
    pub live_duration: Option<u64>,
    /// Pluggable headless speech-to-text command template (uses `{input}` and `{output}` `.srt` placeholders) whose output is auto-soft-muxed.
    #[arg(long)]
    pub transcribe_cmd: Option<String>,
    /// Emit machine-readable NDJSON progress events to stderr.
    #[arg(long)]
    pub progress_json: bool,
    /// Emit final summary as structured JSON to stdout.
    #[arg(long)]
    pub json: bool,
    /// Suppress live stderr progress updates.
    #[arg(long)]
    pub quiet: bool,
}

/// Runs `export2 video` with full headless streaming transcode, CMAF/HLS, chunked parallel encode,
/// scene detection, sprite VTT, live ingest, and NDJSON telemetry.
#[expect(clippy::too_many_lines, reason = "top-level video command dispatches all headless modes cleanly")]
pub fn run_video(args: &VideoArgs) -> Result<()> {
    // Optional headless scene detection & sprite VTT sidecars
    if let Some(ref scenes_dir) = args.scenes_dir {
        let rep = detect_video_scenes(
            &args.input,
            scenes_dir,
            args.scene_threshold,
            args.max_scenes,
        )
        .with_context(|| format!("detecting scenes for {}", args.input.display()))?;
        if args.json {
            println!("{}", serde_json::to_string_pretty(&rep)?);
        } else {
            println!(
                "Export² scenes: {} scene keyframe(s) -> {}",
                rep.scene_frames.len(),
                scenes_dir.display()
            );
        }
        return Ok(());
    }

    if let Some(ref sprites_dir) = args.sprites_dir {
        let rep = export_video_sprites_vtt(
            &args.input,
            sprites_dir,
            args.sprite_interval,
            args.sprite_cols,
            args.sprite_width,
        )
        .with_context(|| format!("exporting hover-scrub sprites for {}", args.input.display()))?;
        if args.json {
            println!("{}", serde_json::to_string_pretty(&rep)?);
        } else {
            println!(
                "Export² sprites: {} ({}x{}, {} cues) + {}",
                rep.sprite_image.display(),
                rep.columns,
                rep.rows,
                rep.cue_count,
                rep.vtt_file.display()
            );
        }
        return Ok(());
    }

    if args.cmaf {
        let rep = export_cmaf_dash_hls(&args.input, &args.output, args.hls_segment_secs)
            .with_context(|| format!("packaging CMAF DASH/HLS for {}", args.input.display()))?;
        if args.json {
            println!("{}", serde_json::to_string_pretty(&rep)?);
        } else {
            println!(
                "Export² CMAF: {} -> {} ({} fMP4 segments)",
                args.input.display(),
                rep.dash_manifest.display(),
                rep.segment_count
            );
        }
        return Ok(());
    }

    if args.hls {
        let report = export_hls_ladder(&args.input, &args.output, args.hls_segment_secs)
            .with_context(|| format!("exporting HLS ladder for {}", args.input.display()))?;
        if args.json {
            println!("{}", serde_json::to_string_pretty(&report)?);
        } else {
            println!(
                "Export² HLS: {} -> {} ({} renditions: {}, {} segments)",
                args.input.display(),
                report.master_playlist.display(),
                report.renditions.len(),
                report.renditions.join(", "),
                report.segment_count
            );
        }
        return Ok(());
    }

    let in_str = args.input.to_string_lossy();
    if is_stream_url(&in_str) && (args.live_duration.is_some() || args.split_secs.is_some()) {
        let log = capture_live_stream(
            &in_str,
            &args.output,
            args.live_duration,
            args.split_secs,
            args.timeout,
        )?;
        if args.json {
            println!("{}", serde_json::to_string_pretty(&json!({ "output": args.output, "log": log }))?);
        } else {
            for line in log {
                println!("Export² live: {line}");
            }
        }
        return Ok(());
    }

    if let Some(secs) = args.split_secs {
        let parts = split_video_segments(&args.input, &args.output, secs)
            .with_context(|| format!("splitting {} into {secs}s segments", args.input.display()))?;
        if args.json {
            println!("{}", serde_json::to_string_pretty(&json!({ "segments": parts }))?);
        } else {
            println!(
                "Export² split: {} -> {} ({} lossless segment(s))",
                args.input.display(),
                args.output.display(),
                parts.len()
            );
        }
        return Ok(());
    }

    let mut ops = build_video_ops(args)?;

    // Optional pluggable headless speech-to-text transcription hook -> auto soft-mux subtitle track
    if let Some(ref tmpl) = args.transcribe_cmd {
        let sub_text = run_transcribe_hook(tmpl, &args.input)?;
        ops.push(Operation::VideoMuxSubtitle {
            subtitle_text: sub_text,
            language: Some(args.sub_lang.clone()),
            title: Some("Auto Captions".to_owned()),
        });
    }

    if let Some(chunk_secs) = args.chunked_secs {
        let rep = transcode_video_chunked(
            &args.input,
            &args.output,
            chunk_secs,
            args.jobs,
            &ops,
            args.quality,
        )
        .with_context(|| format!("chunked parallel transcode of {}", args.input.display()))?;
        if args.json {
            println!("{}", serde_json::to_string_pretty(&rep)?);
        } else {
            println!(
                "Export² video (chunked): {} -> {} ({} chunks across {} workers)",
                args.input.display(),
                rep.output.display(),
                rep.chunk_count,
                rep.workers
            );
        }
        return Ok(());
    }

    let quiet = args.quiet;
    let progress_json = args.progress_json;
    let mut progress_cb = |p: export2_core::VideoProgress| {
        if quiet {
            return;
        }
        if progress_json {
            if let Ok(line) = serde_json::to_string(&p) {
                let _ = writeln!(io::stderr(), "{line}");
            }
            return;
        }
        let pct = p
            .percent
            .map_or_else(|| "  --%".to_owned(), |v| format!("{v:5.1}%"));
        let _ = write!(
            io::stderr(),
            "\r  [{}] {} | {:6.1}s | {:5.1} fps | {:>6}   ",
            p.stage,
            pct,
            p.out_time_secs,
            p.fps,
            if p.speed.is_empty() { "-" } else { &p.speed }
        );
        let _ = io::stderr().flush();
    };

    let options = ProcessOptions {
        allow_exec: false,
        max_jobs: Some(args.jobs),
        skip_existing: false,
        atomic_write: args.atomic,
        timeout_secs: args.timeout,
        video_threads: args.threads,
    };

    let res = process_file_with_options_and_progress(
        &args.input,
        &args.output,
        &ops,
        None,
        args.quality,
        options,
        Some(&mut progress_cb),
    )
    .with_context(|| format!("converting video {}", args.input.display()))?;

    if !quiet && !progress_json {
        let _ = writeln!(io::stderr());
    }

    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "input": args.input.display().to_string(),
                "output": args.output.display().to_string(),
                "sourceFormat": res.source_format,
                "outputFormat": res.output_format,
                "inputBytes": res.before.byte_size,
                "outputBytes": res.after.byte_size,
                "appliedOps": res.applied_ops,
                "elapsedMs": res.elapsed_ms,
                "after": res.after,
            }))?
        );
        return Ok(());
    }

    println!(
        "Export² video: {} ({}) -> {} ({}) | {} B -> {} B | {} ms",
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

fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn run_transcribe_hook(template: &str, input: &Path) -> Result<String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static STT_SEQ: AtomicU64 = AtomicU64::new(1);
    let seq = STT_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_srt = std::env::temp_dir().join(format!("export2_stt_{}_{seq}.srt", std::process::id()));
    let q_in = shell_single_quote(&input.to_string_lossy());
    let q_out = shell_single_quote(&tmp_srt.to_string_lossy());
    let cmd_str = template.replace("{input}", &q_in).replace("{output}", &q_out);
    let output = std::process::Command::new("/bin/sh")
        .args(["-c", &cmd_str])
        .output()
        .with_context(|| format!("running --transcribe-cmd `{cmd_str}`"))?;
    if !output.status.success() {
        let _ = fs::remove_file(&tmp_srt);
        bail!(
            "--transcribe-cmd failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let srt = if tmp_srt.exists() {
        let text = fs::read_to_string(&tmp_srt)?;
        let _ = fs::remove_file(&tmp_srt);
        text
    } else {
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    if srt.trim().is_empty() {
        bail!("--transcribe-cmd produced empty subtitle output");
    }
    Ok(srt)
}

/// Runs `export2 doctor` to diagnose host video encoders, `FFmpeg`/`ffprobe` paths, CPU cores, and Apple ML.
pub fn run_doctor(as_json: bool) -> Result<()> {
    let accel = probe_video_accel();
    let mac = probe_capabilities();
    let cpus = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let payload = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "cpuCores": cpus,
        "ffmpegBin": ffmpeg_bin(),
        "ffprobeBin": ffprobe_bin(),
        "video": accel,
        "macos": mac,
    });
    if as_json {
        println!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }
    println!(
        "Export² doctor ({} {} | {} CPU cores)",
        std::env::consts::OS,
        std::env::consts::ARCH,
        cpus
    );
    println!("  FFmpeg binary : {} (available: {})", ffmpeg_bin(), accel.ffmpeg_available);
    println!("  FFprobe binary: {}", ffprobe_bin());
    println!("  HW backend    : {}", accel.backend);
    println!("  H.264 encoder : {}", accel.h264_encoder.as_deref().unwrap_or("none"));
    println!("  HEVC encoder  : {}", accel.hevc_encoder.as_deref().unwrap_or("none"));
    println!("  AV1 encoder   : {}", accel.av1_encoder.as_deref().unwrap_or("none"));
    println!("  ProRes encoder: {}", accel.prores_encoder.as_deref().unwrap_or("none"));
    println!("  VP9 encoder   : {}", accel.vp9_encoder.as_deref().unwrap_or("none"));
    if mac.is_macos {
        println!("  Apple ML/AVF  : {}", mac.apple_ml_path.as_deref().unwrap_or("not found"));
    }
    if !accel.ffmpeg_available {
        println!("  Hint: install ffmpeg or set EXPORT2_FFMPEG_PATH=/path/to/ffmpeg for full H.264/HEVC/AV1 transcoding.");
    }
    Ok(())
}

/// Runs `export2 video-concat` for lossless or `xfade`-transition clip joining.
pub fn run_video_concat(
    inputs: &[PathBuf],
    output: &Path,
    transition: Option<&str>,
    duration_secs: f32,
) -> Result<()> {
    let log = concat_videos(inputs, output, transition, duration_secs)
        .with_context(|| format!("concatenating {} video clips", inputs.len()))?;
    println!(
        "Export² video-concat: {} clips -> {}",
        inputs.len(),
        output.display()
    );
    for step in &log {
        println!("  • {step}");
    }
    Ok(())
}

/// Runs `export2 video-diff` to compute PSNR, SSIM, and optional VMAF between two videos.
pub fn run_video_diff(
    reference: &Path,
    distorted: &Path,
    as_json: bool,
) -> Result<()> {
    let metrics = measure_video_quality(reference, distorted)
        .with_context(|| "measuring perceptual video quality (PSNR/SSIM/VMAF)")?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&metrics)?);
    } else {
        println!(
            "Export² video-diff: {} vs {}",
            reference.display(),
            distorted.display()
        );
        if let Some(psnr) = metrics.psnr_db {
            println!("  PSNR : {psnr:.2} dB");
        }
        if let Some(ssim) = metrics.ssim {
            println!("  SSIM : {ssim:.5}");
        }
        if let Some(vmaf) = metrics.vmaf {
            println!("  VMAF : {vmaf:.2} / 100");
        }
    }
    Ok(())
}

#[expect(clippy::too_many_lines, reason = "maps all CLI video flags directly to core Operations")]
fn build_video_ops(args: &VideoArgs) -> Result<Vec<Operation>> {
    let mut ops = Vec::new();

    if let Some(ref p) = args.preset {
        ops.push(Operation::VideoPreset {
            preset: parse_video_preset(p)?,
        });
    }
    if let Some(ref c) = args.codec {
        ops.push(Operation::VideoCodec {
            codec: parse_video_codec(c)?,
            crf: None,
            bitrate_kbps: None,
            hw_accel: true,
        });
    }
    if let Some(ref sz) = args.target_size {
        ops.push(Operation::TargetSize {
            max_kb: parse_target_kb(sz)?,
            min_quality: 35,
        });
    }
    if args.two_pass
        || args.hwaccel
        || args.ten_bit
        || args.pix_fmt.is_some()
        || args.gop.is_some()
        || args.cfr
        || args.tune.is_some()
        || args.lossless
    {
        ops.push(Operation::VideoEncodeOpts {
            pix_fmt: args.pix_fmt.clone(),
            ten_bit: args.ten_bit,
            gop: args.gop,
            two_pass: args.two_pass,
            hwaccel_decode: args.hwaccel,
            vsync_cfr: args.cfr,
            tune: args.tune.clone(),
            lossless_copy: args.lossless,
        });
    }
    if let Some(ref mode) = args.hdr_to_sdr {
        ops.push(Operation::VideoHdrToSdr { mode: mode.clone() });
    }
    if args.start.is_some() || args.end.is_some() || args.duration.is_some() {
        ops.push(Operation::VideoTrim {
            start_secs: args.start.unwrap_or(0.0),
            end_secs: args.end,
            duration_secs: args.duration,
        });
    }
    if let Some(fps) = args.fps {
        ops.push(Operation::VideoFps { fps });
    }
    if args.width.is_some() || args.height.is_some() {
        ops.push(Operation::Resize {
            width: args.width,
            height: args.height,
            mode: ResizeMode::Fit,
        });
    }
    if let Some(factor) = args.speed {
        ops.push(Operation::VideoSpeed { factor });
    }
    if args.rotate.is_some() || args.flip_h || args.flip_v {
        ops.push(Operation::VideoRotate {
            degrees: args.rotate.unwrap_or(0),
            flip_h: args.flip_h,
            flip_v: args.flip_v,
        });
    }
    if let Some(ref crop_spec) = args.crop {
        let (x, y, width, height) = parse_crop_spec(crop_spec)?;
        ops.push(Operation::VideoCrop {
            x,
            y,
            width,
            height,
        });
    }
    if args.fade_in.is_some() || args.fade_out.is_some() {
        ops.push(Operation::VideoFade {
            fade_in_secs: args.fade_in.unwrap_or(0.0),
            fade_out_secs: args.fade_out.unwrap_or(0.0),
            fade_audio: true,
        });
    }
    if args.denoise.is_some() || args.sharpen.is_some() || args.stabilize {
        ops.push(Operation::VideoCleanup {
            denoise: args.denoise.unwrap_or(0.0),
            sharpen: args.sharpen.unwrap_or(0.0),
            stabilize: args.stabilize,
        });
    }
    if args.reverse || args.boomerang {
        ops.push(Operation::VideoReverse {
            boomerang: args.boomerang,
        });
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
    if args.audio_track.is_some()
        || args.subtitle_track.is_some()
        || args.keep_all_audio
        || args.no_chapters
        || args.audio_codec.is_some()
        || args.audio_bitrate.is_some()
        || args.stereo
    {
        ops.push(Operation::VideoTracks {
            audio_track: args.audio_track,
            subtitle_track: args.subtitle_track,
            keep_all_audio: args.keep_all_audio,
            keep_chapters: !args.no_chapters,
            audio_codec: args.audio_codec.clone(),
            audio_bitrate_kbps: args.audio_bitrate,
            downmix_stereo: args.stereo,
        });
    }
    if let Some(ref sub_path) = args.burn_subtitles {
        let subtitle_text = fs::read_to_string(sub_path)
            .with_context(|| format!("reading subtitles {}", sub_path.display()))?;
        ops.push(Operation::VideoBurnSubtitles {
            subtitle_text,
            font_size: None,
            color: None,
        });
    }
    if let Some(ref sub_path) = args.mux_subtitle {
        let subtitle_text = fs::read_to_string(sub_path)
            .with_context(|| format!("reading subtitles {}", sub_path.display()))?;
        ops.push(Operation::VideoMuxSubtitle {
            subtitle_text,
            language: Some(args.sub_lang.clone()),
            title: sub_path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::to_owned),
        });
    }
    if let Some(ref audio_path) = args.replace_audio {
        ops.push(Operation::VideoReplaceAudio {
            audio_path: audio_path.to_string_lossy().into_owned(),
            mix_original: args.mix_audio,
        });
    }
    if let Some(ref overlay_path) = args.overlay {
        ops.push(Operation::VideoOverlay {
            overlay_path: overlay_path.to_string_lossy().into_owned(),
            anchor: parse_anchor(&args.overlay_anchor)?,
            scale: args.overlay_scale,
            opacity: args.overlay_opacity,
            margin: 16,
        });
    }
    if let Some(ref grid) = args.storyboard {
        let (cols, rows) = parse_grid_spec(grid)?;
        ops.push(Operation::VideoContactSheet { cols, rows });
    }
    if args.loudnorm {
        ops.push(Operation::VideoLoudnorm {
            target_lufs: args.target_lufs,
            true_peak_db: args.true_peak,
            lra: 11.0,
        });
    }
    if args.trim_silence {
        ops.push(Operation::VideoTrimSilence {
            noise_db: args.silence_db,
            min_silence_secs: args.min_silence,
        });
    }
    Ok(ops)
}

fn parse_video_preset(raw: &str) -> Result<VideoPreset> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "web-1080p" | "web1080p" | "1080p" => Ok(VideoPreset::Web1080p),
        "web-720p" | "web720p" | "720p" => Ok(VideoPreset::Web720p),
        "discord-8mb" | "discord" => Ok(VideoPreset::Discord8mb),
        "social-vertical" | "vertical" | "reels" | "tiktok" => Ok(VideoPreset::SocialVertical),
        "x-twitter" | "twitter" | "x" => Ok(VideoPreset::XTwitter),
        "apple-hevc" | "archive-hevc" | "hevc" => Ok(VideoPreset::AppleHevc),
        "archive-av1" | "av1" => Ok(VideoPreset::ArchiveAv1),
        "prores-422" | "prores" => Ok(VideoPreset::Prores422),
        "remux-fast" | "remux" => Ok(VideoPreset::RemuxFast),
        "gif-hq" | "gif-loop" | "gif" => Ok(VideoPreset::GifHq),
        "thumbnail-sheet" | "storyboard" => Ok(VideoPreset::ThumbnailSheet),
        other => bail!(
            "unknown video preset `{other}` (expected web-1080p, web-720p, discord-8mb, social-vertical, x-twitter, apple-hevc, archive-av1, prores-422, remux-fast, gif-hq, thumbnail-sheet)"
        ),
    }
}

fn parse_video_codec(raw: &str) -> Result<VideoCodec> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "auto" => Ok(VideoCodec::Auto),
        "h264" | "avc" | "x264" => Ok(VideoCodec::H264),
        "h265" | "hevc" | "x265" => Ok(VideoCodec::H265),
        "av1" | "svtav1" => Ok(VideoCodec::Av1),
        "vp9" => Ok(VideoCodec::Vp9),
        "prores" => Ok(VideoCodec::Prores),
        "mjpeg" => Ok(VideoCodec::Mjpeg),
        "copy" => Ok(VideoCodec::Copy),
        other => bail!("unknown video codec `{other}` (expected auto, h264, h265, av1, vp9, prores, mjpeg, copy)"),
    }
}

fn parse_anchor(raw: &str) -> Result<Anchor> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "top-left" | "tl" => Ok(Anchor::TopLeft),
        "top-right" | "tr" => Ok(Anchor::TopRight),
        "bottom-left" | "bl" => Ok(Anchor::BottomLeft),
        "bottom-right" | "br" => Ok(Anchor::BottomRight),
        "center" | "c" => Ok(Anchor::Center),
        other => bail!("unknown anchor `{other}` (expected top-left, top-right, bottom-left, bottom-right, center)"),
    }
}

fn parse_target_kb(raw: &str) -> Result<u32> {
    let s = raw.trim().to_ascii_lowercase();
    let (num, kb_mult) = if let Some(n) = s.strip_suffix("gb") {
        (n, 1_000_000.0)
    } else if let Some(n) = s.strip_suffix("mb") {
        (n, 1_000.0)
    } else if let Some(n) = s.strip_suffix("kb") {
        (n, 1.0)
    } else if let Some(n) = s.strip_suffix('b') {
        (n, 0.001)
    } else {
        (s.as_str(), 1.0)
    };
    let v: f64 = num
        .trim()
        .parse()
        .with_context(|| format!("invalid target size `{raw}`"))?;
    if !v.is_finite() || v <= 0.0 {
        bail!("target size `{raw}` must be positive");
    }
    Ok(((v * kb_mult).round() as u32).max(1))
}

fn parse_crop_spec(raw: &str) -> Result<(u32, u32, u32, u32)> {
    // Supports either `WxH+X+Y` (ImageMagick/FFmpeg style) or `X,Y,W,H`
    if let Some((wh, xy)) = raw.split_once('+') {
        let (w_s, h_s) = wh
            .split_once(['x', 'X'])
            .with_context(|| format!("invalid crop `{raw}` (use WxH+X+Y or X,Y,W,H)"))?;
        let (x_s, y_s) = xy
            .split_once('+')
            .with_context(|| format!("invalid crop `{raw}` (use WxH+X+Y or X,Y,W,H)"))?;
        return Ok((x_s.parse()?, y_s.parse()?, w_s.parse()?, h_s.parse()?));
    }
    let parts: Vec<&str> = raw.split(',').collect();
    if parts.len() == 4 {
        return Ok((
            parts[0].trim().parse()?,
            parts[1].trim().parse()?,
            parts[2].trim().parse()?,
            parts[3].trim().parse()?,
        ));
    }
    bail!("invalid crop `{raw}` (expected WxH+X+Y or X,Y,W,H)");
}

fn parse_grid_spec(raw: &str) -> Result<(u32, u32)> {
    let (c, r) = raw
        .split_once(['x', 'X'])
        .with_context(|| format!("invalid grid `{raw}` (expected CxR, e.g. 4x4)"))?;
    Ok((c.trim().parse()?, r.trim().parse()?))
}
