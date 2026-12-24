//! Hardware-accelerated video bridge (`export2 video`) powered by `export2-core`.

use std::path::Path;

use anyhow::{Context, Result};
use export2_core::{Operation, ResizeMode, process_file};

/// Parameters for [`convert_video`].
pub struct VideoOptions<'a> {
    /// Input video file path (`.mp4`, `.mov`, `.webm`, `.mkv`, `.avi`, `.y4m`, `.mjpeg`, etc.).
    pub input: &'a Path,
    /// Output destination path (`.mp4`, `.mov`, `.mkv`, `.webm`, `.gif`, `.webp`, `.png`, `.mp3`, etc.).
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

/// Converts a video file through `export2-core` (auto-using VideoToolbox/NVENC/QSV/zero-copy remux or pure-Rust).
pub fn convert_video(opts: &VideoOptions<'_>) -> Result<()> {
    let mut pipeline_ops = Vec::new();
    if opts.start_secs.is_some() || opts.duration_secs.is_some() {
        pipeline_ops.push(Operation::VideoTrim {
            start_secs: f64::from(opts.start_secs.unwrap_or(0.0)),
            end_secs: None,
            duration_secs: opts.duration_secs.map(f64::from),
        });
    }
    if let Some(fps) = opts.fps {
        pipeline_ops.push(Operation::VideoFps { fps: fps as f32 });
    }
    if let Some(width) = opts.width {
        pipeline_ops.push(Operation::Resize {
            width: Some(width),
            height: None,
            mode: ResizeMode::Fit,
        });
    }
    process_file(opts.input, opts.output, &pipeline_ops, None, None)
        .with_context(|| format!("converting video {}", opts.input.display()))?;
    Ok(())
}
