//! Optional `ffmpeg` video bridge (`export2 video`) for MP4/MOV/WebM -> GIF/WebP/PNG/MP4.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

/// Parameters for [`convert_video`].
pub struct VideoOptions<'a> {
    /// Input video file path (`.mp4`, `.mov`, `.webm`, `.mkv`).
    pub input: &'a Path,
    /// Output destination path (`.gif`, `.webp`, `.mp4`, `.webm`, `.png`).
    pub output: &'a Path,
    /// Target framerate for GIF/WebP/video output.
    pub fps: Option<u32>,
    /// Target width in pixels (preserves aspect ratio).
    pub width: Option<u32>,
    /// Optional start timestamp in seconds.
    pub start_secs: Option<f32>,
    /// Optional clip duration in seconds.
    pub duration_secs: Option<f32>,
}

/// Converts a video file using auto-detected `ffmpeg` on `PATH`.
pub fn convert_video(opts: &VideoOptions<'_>) -> Result<()> {
    let probe = Command::new("ffmpeg").arg("-version").output();
    if probe.is_err() {
        bail!(
            "`ffmpeg` was not found on PATH. Install it (e.g. `brew install ffmpeg`) to use `export2 video`."
        );
    }

    if let Some(parent) = opts.output.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }

    let ext = opts
        .output
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-loglevel", "error"]);
    if let Some(start) = opts.start_secs {
        cmd.args(["-ss", &format!("{start:.3}")]);
    }
    cmd.arg("-i").arg(opts.input);
    if let Some(dur) = opts.duration_secs {
        cmd.args(["-t", &format!("{dur:.3}")]);
    }

    let mut filters = Vec::new();
    if let Some(fps) = opts.fps {
        filters.push(format!("fps={fps}"));
    }
    if let Some(w) = opts.width {
        filters.push(format!("scale={w}:-1:flags=lanczos"));
    }

    if ext == "png" || ext == "jpg" || ext == "jpeg" {
        if !filters.is_empty() {
            cmd.args(["-vf", &filters.join(",")]);
        }
        cmd.args(["-frames:v", "1"]);
    } else if ext == "gif" {
        let base = if filters.is_empty() {
            "fps=15".to_owned()
        } else {
            filters.join(",")
        };
        let palette_filter = format!(
            "{base},split[s0][s1];[s0]palettegen=stats_mode=diff[p];[s1][p]paletteuse=dither=bayer"
        );
        cmd.args(["-vf", &palette_filter, "-loop", "0"]);
    } else {
        if !filters.is_empty() {
            cmd.args(["-vf", &filters.join(",")]);
        }
        if ext == "webp" {
            cmd.args(["-loop", "0"]);
        }
    }

    cmd.arg(opts.output);

    let out = cmd.output().context("executing ffmpeg")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("ffmpeg failed ({}): {}", out.status, err.trim());
    }
    Ok(())
}
