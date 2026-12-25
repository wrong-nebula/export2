//! Pure-Rust Video Container Inspector, ISOBMFF Fast-Start Remuxer,
//! Multi-Frame Filter Pipeline, Contact-Sheet Renderer, and Y4M/MJPEG/AVI/MP4 Muxer.
//!
//! Works identically across native CLI, Desktop, and browser WASM with zero C dependencies.
//! On native hosts with GPU/Media Engine acceleration, [`super::video_native`] transparently
//! accelerates H.264/HEVC/AV1/VP9/ProRes transcoding and zero-copy stream remuxing.

#![expect(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::many_single_char_names,
    reason = "self-contained zero-dependency container parsers, muxers, and frame pipeline"
)]

use std::io::Write as _;

use image::{ExtendedColorType, ImageEncoder as _, Rgba as ImgRgba, RgbaImage};
#[cfg(feature = "native")]
use rayon::prelude::*;

use crate::color::Rgba;
use crate::combine::assemble_gif_from_rgba;
use crate::engines::{raster, raster_pro, subtitle};
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AnimationInfo, AssetInspection, VideoInfo};
#[cfg(feature = "native")]
use crate::recipe::Anchor;
#[cfg(all(feature = "native", target_os = "macos"))]
use crate::recipe::VideoCodec;
use crate::recipe::{Operation, TonemapMode, VideoPreset};

const MAX_PURE_FRAMES: usize = 360;
const MAX_VIDEO_DIM: u32 = 4096;

/// Decoded in-memory video frame sequence for pure-Rust filtering and muxing.
pub(crate) struct VideoSequence {
    pub(crate) frames: Vec<RgbaImage>,
    pub(crate) fps: f64,
}

/// Zero-spawn pure-Rust container inspection across all 13 video formats.
pub(crate) fn inspect(format: Format, bytes: &[u8]) -> AssetInspection {
    let (width, height, vinfo) = match format {
        Format::Mp4 | Format::Mov | Format::M4v | Format::ThreeGp => inspect_isobmff(format, bytes),
        Format::Mkv | Format::Webm => inspect_ebml(format, bytes),
        Format::Avi => inspect_avi(bytes),
        Format::Y4m => inspect_y4m(bytes),
        Format::Mjpeg => inspect_mjpeg(bytes),
        Format::Flv => inspect_flv(bytes),
        Format::Ts => inspect_mpegts(bytes),
        Format::Ogv => inspect_ogv(bytes),
        Format::M3u8 => inspect_m3u8(bytes),
        _ => (
            None,
            None,
            VideoInfo {
                container: format.to_string(),
                video_codec: None,
                audio_codec: None,
                fps: None,
                frame_count: None,
                duration_secs: None,
                bitrate_kbps: None,
                has_audio: false,
                subtitle_tracks: Vec::new(),
                faststart: None,
                pixel_format: None,
            },
        ),
    };

    let mut info = AssetInspection::new(format, bytes.len());
    info.kind = MediaKind::Video;
    info.width = width;
    info.height = height;
    if vinfo.fps.is_some() || vinfo.frame_count.is_some() || vinfo.duration_secs.is_some() {
        info.animation = Some(AnimationInfo {
            fps: vinfo.fps,
            frames: vinfo.frame_count.map(|f| f as f64),
            duration_secs: vinfo.duration_secs,
            clips: vinfo.video_codec.clone().into_iter().collect(),
        });
    }
    info.video = Some(vinfo);
    info
}

/// Processes a video asset through `ops` and encodes to `target` (video, GIF/APNG, image/contact sheet, audio, or HTML).
pub(crate) fn process(
    source: Format,
    bytes: &[u8],
    target: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    // 1. Pure-Rust zero-reencode MP4/MOV/M4V fast-start optimization when no transcode is required
    let only_faststart_or_noop = target == source
        && matches!(source, Format::Mp4 | Format::Mov | Format::M4v | Format::ThreeGp)
        && ops
            .iter()
            .all(|op| matches!(op, Operation::VideoFaststart | Operation::Optimize));
    if only_faststart_or_noop && ops.iter().any(|op| matches!(op, Operation::VideoFaststart | Operation::Optimize)) {
        let (relocated, moved) = relocate_moov_faststart(bytes);
        let msg = if moved {
            "relocate ISOBMFF moov atom before mdat (pure-Rust faststart)".to_owned()
        } else {
            "ISOBMFF already web faststart (moov before mdat)".to_owned()
        };
        return Ok((relocated, vec![msg]));
    }

    // 2. Native hardware-accelerated FFmpeg/VideoToolbox/NVENC/QSV fast-path
    #[cfg(feature = "native")]
    {
        if crate::engines::video_native::should_use_native(source, target, ops) {
            if let Ok(native_res) =
                crate::engines::video_native::process_native(source, bytes, target, ops, quality)
            {
                return Ok(native_res);
            }
        }
    }

    // 2b. Zero-FFmpeg macOS AVFoundation / VideoToolbox hardware fallback for MP4/MOV/M4V
    #[cfg(all(feature = "native", target_os = "macos"))]
    {
        let avf_supported = matches!(source, Format::Mp4 | Format::Mov | Format::M4v)
            && matches!(target, Format::Mp4 | Format::Mov | Format::M4v)
            && !crate::engines::video_native::probe_video_accel().ffmpeg_available
            && ops.iter().all(|op| {
                matches!(
                    op,
                    Operation::VideoTrim { .. }
                        | Operation::VideoMute
                        | Operation::VideoFaststart
                        | Operation::VideoCodec { .. }
                        | Operation::Optimize
                )
            });
        if avf_supported {
            let codec_str = ops
                .iter()
                .find_map(|op| match op {
                    Operation::VideoCodec { codec, .. } => Some(match codec {
                        VideoCodec::H265 => "hevc",
                        VideoCodec::Prores => "prores",
                        _ => "h264",
                    }),
                    _ => None,
                })
                .unwrap_or("h264");
            let (start_s, dur_s) = ops
                .iter()
                .find_map(|op| match op {
                    Operation::VideoTrim {
                        start_secs,
                        end_secs,
                        duration_secs,
                    } => {
                        let d = duration_secs
                            .or_else(|| end_secs.map(|e| (e - *start_secs).max(0.05)));
                        Some((Some(*start_secs), d))
                    }
                    _ => None,
                })
                .unwrap_or((None, None));
            let mute = ops.iter().any(|op| matches!(op, Operation::VideoMute));
            let faststart = ops.iter().any(|op| matches!(op, Operation::VideoFaststart))
                || matches!(target, Format::Mp4 | Format::M4v);
            if let Ok(avf_bytes) = crate::macos::avfoundation_transcode_video(
                bytes,
                source.extension(),
                target.extension(),
                codec_str,
                start_s,
                dur_s,
                mute,
                faststart,
            ) {
                return Ok((
                    avf_bytes,
                    vec![format!(
                        "transcode {source} -> {target} via Apple AVFoundation/VideoToolbox ({codec_str})"
                    )],
                ));
            }
        }
    }

    // 3. M3U8 playlist pass-through / inspection conversion
    if source == Format::M3u8 && target == Format::M3u8 {
        return Ok((bytes.to_vec(), vec!["preserve HLS M3U8 playlist".to_owned()]));
    }

    // 4. Pure-Rust multi-frame decode -> filter -> encode pipeline (works in WASM & FFmpeg-free hosts)
    let mut seq = decode_pure_frames(source, bytes)?;
    let mut log = Vec::new();
    apply_pure_video_ops(&mut seq, ops, &mut log);

    // Special target: contact sheet op or ThumbnailSheet preset overrides image export
    let contact_grid = ops.iter().find_map(|op| match op {
        Operation::VideoContactSheet { cols, rows } => Some((*cols, *rows)),
        Operation::VideoPreset {
            preset: VideoPreset::ThumbnailSheet,
        } => Some((4, 4)),
        _ => None,
    });
    let extract_at = ops.iter().find_map(|op| match op {
        Operation::VideoExtractFrame { at_secs } => Some(*at_secs),
        _ => None,
    });

    let q = quality.unwrap_or(84).clamp(10, 100);
    let out = match target {
        Format::Y4m => {
            log.push(format!("encode Y4M ({} frames @ {:.2} fps)", seq.frames.len(), seq.fps));
            encode_y4m(&seq)
        }
        Format::Mjpeg => {
            log.push(format!("encode MJPEG stream ({} frames)", seq.frames.len()));
            encode_mjpeg(&seq, q)?
        }
        Format::Avi => {
            log.push(format!("mux RIFF AVI MJPEG ({} frames @ {:.2} fps)", seq.frames.len(), seq.fps));
            encode_mjpeg_avi(&seq, q)?
        }
        Format::Mp4 | Format::Mov | Format::M4v | Format::ThreeGp => {
            log.push(format!(
                "mux ISOBMFF {} faststart ({} frames @ {:.2} fps)",
                target.extension().to_uppercase(),
                seq.frames.len(),
                seq.fps
            ));
            encode_mjpeg_mp4(&seq, target, q)?
        }
        Format::Gif => {
            let fps_u32 = seq.fps.round().clamp(1.0, 60.0) as u32;
            log.push(format!("encode animated GIF ({} frames, {fps_u32} fps)", seq.frames.len()));
            assemble_gif_from_rgba(&seq.frames, fps_u32)?
        }
        Format::Apng => {
            let fps_u32 = seq.fps.round().clamp(1.0, 60.0) as u32;
            log.push(format!("encode animated APNG ({} frames, {fps_u32} fps)", seq.frames.len()));
            raster_pro::encode_apng_frames(&seq.frames, fps_u32)?
        }
        Format::M3u8 => {
            let dur = (seq.frames.len() as f64 / seq.fps.max(1.0)).max(0.1);
            log.push("generate HLS M3U8 VOD playlist".to_owned());
            format!(
                "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:{}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXTINF:{dur:.3},\nsegment_000.ts\n#EXT-X-ENDLIST\n",
                dur.ceil() as u64
            )
            .into_bytes()
        }
        Format::Png | Format::Webp | Format::Jpeg | Format::Ascii | Format::Ansi => {
            let mut img = if let Some((cols, rows)) = contact_grid {
                log.push(format!("render {cols}x{rows} video contact sheet"));
                render_contact_sheet(&seq, cols, rows)
            } else {
                let idx = extract_at.map_or(0, |t| {
                    ((t.max(0.0) * seq.fps).round() as usize).min(seq.frames.len().saturating_sub(1))
                });
                log.push(format!("extract frame #{idx} ({:.2}s)", idx as f64 / seq.fps.max(1.0)));
                seq.frames
                    .get(idx)
                    .cloned()
                    .ok_or_else(|| Error::codec("video", "video contains no frames"))?
            };
            let (encoded, _) = raster::process_rgba(&mut img, Format::Png, target, &[], quality)?;
            encoded
        }
        Format::Html => {
            let sheet = render_contact_sheet(&seq, 3, 2);
            let mut png_buf = Vec::new();
            let mut tmp = sheet;
            let (png, _) = raster::process_rgba(&mut tmp, Format::Png, Format::Png, &[], quality)?;
            png_buf.extend_from_slice(&png);
            let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &png_buf);
            let (w, h) = seq.frames.first().map_or((0, 0), RgbaImage::dimensions);
            let dur = seq.frames.len() as f64 / seq.fps.max(1.0);
            log.push("export HTML5 video storyboard preview card".to_owned());
            format!(
                "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"/><title>Export2 Video Preview</title>\
                 <style>body{{margin:0;background:#0a0a0c;color:#f4f4f5;font:13px/1.5 system-ui,sans-serif;display:grid;place-items:center;min-height:100vh;padding:24px}}\
                 .card{{max-width:960px;background:#111114;border:1px solid #27272a;border-radius:14px;overflow:hidden;box-shadow:0 20px 50px rgba(0,0,0,.45)}}\
                 img{{display:block;width:100%;height:auto}}.meta{{padding:14px 18px;display:flex;gap:18px;color:#a1a1aa;font-family:ui-monospace,monospace}}</style></head>\
                 <body><div class=\"card\"><img src=\"data:image/png;base64,{b64}\" alt=\"Video Storyboard\"/>\
                 <div class=\"meta\"><span>{w}x{h}</span><span>{:.2} fps</span><span>{} frames</span><span>{dur:.2}s</span></div></div></body></html>",
                seq.fps,
                seq.frames.len()
            )
            .into_bytes()
        }
        Format::Mkv | Format::Webm | Format::Flv | Format::Ts | Format::Ogv => {
            return Err(Error::codec(
                "video",
                format!(
                    "encoding `{target}` requires native FFmpeg hardware/software transcoder (use mp4, mov, avi, y4m, mjpeg, gif, or apng in pure-Rust/WASM mode)"
                ),
            ));
        }
        other => {
            return Err(Error::UnsupportedConversion {
                from: source.to_string(),
                to: other.to_string(),
            });
        }
    };

    Ok((out, log))
}

// ============================================================================
// Pure-Rust Container Inspectors (ISOBMFF, EBML, AVI, Y4M, MJPEG, FLV, TS, OGV, M3U8)
// ============================================================================

fn read_u32_be(bytes: &[u8], off: usize) -> Option<u32> {
    let sl = bytes.get(off..off + 4)?;
    Some(u32::from_be_bytes([sl[0], sl[1], sl[2], sl[3]]))
}

fn read_u64_be(bytes: &[u8], off: usize) -> Option<u64> {
    let sl = bytes.get(off..off + 8)?;
    Some(u64::from_be_bytes([
        sl[0], sl[1], sl[2], sl[3], sl[4], sl[5], sl[6], sl[7],
    ]))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let sl = bytes.get(off..off + 4)?;
    Some(u32::from_le_bytes([sl[0], sl[1], sl[2], sl[3]]))
}

fn iter_isobmff_boxes(bytes: &[u8]) -> Vec<([u8; 4], usize, usize, usize)> {
    // Returns (box_type, box_start, payload_start, box_end)
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos + 8 <= bytes.len() && out.len() < 512 {
        let raw_size = read_u32_be(bytes, pos).unwrap_or(0) as usize;
        let kind = [bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]];
        let (header_len, end) = if raw_size == 1 {
            let Some(ext) = read_u64_be(bytes, pos + 8) else {
                break;
            };
            let ext_usize = usize::try_from(ext).unwrap_or(bytes.len());
            if ext_usize < 16 {
                break;
            }
            (16, pos.saturating_add(ext_usize).min(bytes.len()))
        } else if raw_size == 0 {
            (8, bytes.len())
        } else if raw_size < 8 {
            break;
        } else {
            (8, pos.saturating_add(raw_size).min(bytes.len()))
        };
        if pos + header_len > end {
            break;
        }
        out.push((kind, pos, pos + header_len, end));
        if end <= pos {
            break;
        }
        pos = end;
    }
    out
}

fn map_fourcc_codec(fourcc: &[u8]) -> String {
    match fourcc {
        b"avc1" | b"avc3" | b"H264" | b"h264" => "h264".to_owned(),
        b"hvc1" | b"hev1" | b"HEVC" => "hevc".to_owned(),
        b"av01" | b"AV01" => "av1".to_owned(),
        b"vp09" | b"VP90" => "vp9".to_owned(),
        b"vp08" | b"VP80" => "vp8".to_owned(),
        b"apch" | b"apcn" | b"apcs" | b"apco" | b"ap4h" | b"ap4x" => "prores".to_owned(),
        b"mp4v" => "mpeg4".to_owned(),
        b"jpeg" | b"mjpa" | b"mjpb" | b"MJPG" => "mjpeg".to_owned(),
        b"mp4a" => "aac".to_owned(),
        b"Opus" => "opus".to_owned(),
        b"ac-3" | b"ec-3" => "ac3".to_owned(),
        b"fLaC" => "flac".to_owned(),
        b"lpcm" | b"sowt" | b"twos" | b"in24" | b"in32" => "pcm".to_owned(),
        _ => String::from_utf8_lossy(fourcc).trim().to_owned(),
    }
}

fn inspect_isobmff(format: Format, bytes: &[u8]) -> (Option<u32>, Option<u32>, VideoInfo) {
    let mut width = None;
    let mut height = None;
    let mut duration_secs = None;
    let mut video_codec = None;
    let mut audio_codec = None;
    let mut frame_count = None;
    let mut subtitle_tracks = Vec::new();
    let mut moov_pos: Option<usize> = None;
    let mut mdat_pos: Option<usize> = None;

    for (kind, start, payload_start, end) in iter_isobmff_boxes(bytes) {
        if &kind == b"moov" {
            moov_pos = Some(start);
            let moov_body = &bytes[payload_start..end];
            for (ckind, _, cpay, cend) in iter_isobmff_boxes(moov_body) {
                let body = &moov_body[cpay..cend];
                if &ckind == b"mvhd" && body.len() >= 20 {
                    let version = body[0];
                    if version == 0 && body.len() >= 20 {
                        let ts = read_u32_be(body, 12).unwrap_or(0);
                        let dur = read_u32_be(body, 16).unwrap_or(0);
                        if ts > 0 && dur > 0 {
                            duration_secs = Some(f64::from(dur) / f64::from(ts));
                        }
                    } else if version == 1 && body.len() >= 32 {
                        let ts = read_u32_be(body, 20).unwrap_or(0);
                        let dur = read_u64_be(body, 24).unwrap_or(0);
                        if ts > 0 && dur > 0 {
                            duration_secs = Some(dur as f64 / f64::from(ts));
                        }
                    }
                } else if &ckind == b"trak" {
                    parse_isobmff_trak(
                        body,
                        &mut width,
                        &mut height,
                        &mut video_codec,
                        &mut audio_codec,
                        &mut frame_count,
                        &mut subtitle_tracks,
                    );
                }
            }
        } else if &kind == b"mdat" && mdat_pos.is_none() {
            mdat_pos = Some(start);
        }
    }

    let fps = match (frame_count, duration_secs) {
        (Some(fc), Some(d)) if fc > 0 && d > 0.001 => Some(((fc as f64 / d) * 100.0).round() / 100.0),
        _ => None,
    };
    let bitrate_kbps = duration_secs.and_then(|d| {
        if d > 0.01 {
            Some((((bytes.len() as f64) * 8.0 / d) / 1000.0).round() as u32)
        } else {
            None
        }
    });
    let faststart = match (moov_pos, mdat_pos) {
        (Some(m), Some(d)) => Some(m < d),
        _ => None,
    };

    let vinfo = VideoInfo {
        container: format.to_string(),
        video_codec,
        audio_codec: audio_codec.clone(),
        fps,
        frame_count,
        duration_secs,
        bitrate_kbps,
        has_audio: audio_codec.is_some(),
        subtitle_tracks,
        faststart,
        pixel_format: None,
    };
    (width, height, vinfo)
}

fn parse_isobmff_trak(
    trak_body: &[u8],
    width: &mut Option<u32>,
    height: &mut Option<u32>,
    video_codec: &mut Option<String>,
    audio_codec: &mut Option<String>,
    frame_count: &mut Option<u64>,
    subtitle_tracks: &mut Vec<String>,
) {
    let mut tk_w = 0u32;
    let mut tk_h = 0u32;
    let mut handler = [0u8; 4];
    let mut sample_codec: Option<String> = None;
    let mut sample_count: Option<u64> = None;

    for (kind, _, pstart, end) in iter_isobmff_boxes(trak_body) {
        let body = &trak_body[pstart..end];
        if &kind == b"tkhd" {
            let ver = body.first().copied().unwrap_or(0);
            let off = if ver == 1 { 88 } else { 76 };
            if body.len() >= off + 8 {
                tk_w = read_u32_be(body, off).unwrap_or(0) >> 16;
                tk_h = read_u32_be(body, off + 4).unwrap_or(0) >> 16;
            }
        } else if &kind == b"mdia" {
            for (mkind, _, mp, mend) in iter_isobmff_boxes(body) {
                let mbody = &body[mp..mend];
                if &mkind == b"hdlr" && mbody.len() >= 12 {
                    handler.copy_from_slice(&mbody[8..12]);
                } else if &mkind == b"minf" {
                    for (ikind, _, ip, iend) in iter_isobmff_boxes(mbody) {
                        if &ikind == b"stbl" {
                            let stbl = &mbody[ip..iend];
                            for (skind, _, sp, send) in iter_isobmff_boxes(stbl) {
                                let sbody = &stbl[sp..send];
                                if &skind == b"stsd" && sbody.len() >= 16 {
                                    sample_codec = Some(map_fourcc_codec(&sbody[12..16]));
                                } else if &skind == b"stsz" && sbody.len() >= 12 {
                                    let count = read_u32_be(sbody, 8).unwrap_or(0);
                                    if count > 0 {
                                        sample_count = Some(u64::from(count));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    match &handler {
        b"vide" => {
            if tk_w > 0 && tk_h > 0 && width.is_none() {
                *width = Some(tk_w);
                *height = Some(tk_h);
            }
            if video_codec.is_none() {
                *video_codec = sample_codec;
            }
            if frame_count.is_none() {
                *frame_count = sample_count;
            }
        }
        b"soun" => {
            if audio_codec.is_none() {
                *audio_codec = sample_codec.or_else(|| Some("audio".to_owned()));
            }
        }
        b"sbtl" | b"text" | b"subt" => {
            subtitle_tracks.push(sample_codec.unwrap_or_else(|| "tx3g".to_owned()));
        }
        _ => {}
    }
}

/// Pure-Rust ISOBMFF fast-start relocator: moves `moov` before `mdat` and patches `stco`/`co64`.
pub(crate) fn relocate_moov_faststart(bytes: &[u8]) -> (Vec<u8>, bool) {
    let boxes = iter_isobmff_boxes(bytes);
    let moov_idx = boxes.iter().position(|(k, _, _, _)| k == b"moov");
    let mdat_idx = boxes.iter().position(|(k, _, _, _)| k == b"mdat");
    let (Some(mi), Some(di)) = (moov_idx, mdat_idx) else {
        return (bytes.to_vec(), false);
    };
    if mi < di {
        return (bytes.to_vec(), false);
    }

    let (_, moov_start, _, moov_end) = boxes[mi];
    let mut moov = bytes[moov_start..moov_end].to_vec();
    let shift = moov.len() as u64;
    if !patch_moov_chunk_offsets(&mut moov, shift) {
        return (bytes.to_vec(), false);
    }

    let mut out = Vec::with_capacity(bytes.len());
    for (idx, (_, start, _, end)) in boxes.iter().enumerate() {
        if idx == di {
            out.extend_from_slice(&moov);
        }
        if idx != mi {
            out.extend_from_slice(&bytes[*start..*end]);
        }
    }
    (out, true)
}

fn patch_moov_chunk_offsets(buf: &mut [u8], shift: u64) -> bool {
    let mut pos = 0usize;
    while pos + 8 <= buf.len() {
        let raw_size = u32::from_be_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]) as usize;
        let size = if raw_size == 0 { buf.len() - pos } else { raw_size };
        let kind = [buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]];
        if size < 8 || pos + size > buf.len() {
            break;
        }
        let body = &mut buf[pos + 8..pos + size];
        match &kind {
            b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"edts" | b"dinf" => {
                if !patch_moov_chunk_offsets(body, shift) {
                    return false;
                }
            }
            b"stco" if body.len() >= 8 => {
                let count = u32::from_be_bytes([body[4], body[5], body[6], body[7]]) as usize;
                if 8 + count * 4 > body.len() {
                    return false;
                }
                for i in 0..count {
                    let off = 8 + i * 4;
                    let old = u32::from_be_bytes([
                        body[off],
                        body[off + 1],
                        body[off + 2],
                        body[off + 3],
                    ]);
                    let Ok(new_val) = u32::try_from(u64::from(old).saturating_add(shift)) else {
                        return false;
                    };
                    body[off..off + 4].copy_from_slice(&new_val.to_be_bytes());
                }
            }
            b"co64" if body.len() >= 8 => {
                let count = u32::from_be_bytes([body[4], body[5], body[6], body[7]]) as usize;
                if 8 + count * 8 > body.len() {
                    return false;
                }
                for i in 0..count {
                    let off = 8 + i * 8;
                    let old = u64::from_be_bytes([
                        body[off],
                        body[off + 1],
                        body[off + 2],
                        body[off + 3],
                        body[off + 4],
                        body[off + 5],
                        body[off + 6],
                        body[off + 7],
                    ]);
                    let new_val = old.saturating_add(shift);
                    body[off..off + 8].copy_from_slice(&new_val.to_be_bytes());
                }
            }
            _ => {}
        }
        pos += size;
    }
    true
}

// ---------- EBML / Matroska / WebM Inspector ----------

fn read_ebml_id(bytes: &[u8], pos: usize) -> Option<(u32, usize)> {
    let first = *bytes.get(pos)?;
    let len = first.leading_zeros() as usize + 1;
    if len == 0 || len > 4 || pos + len > bytes.len() {
        return None;
    }
    let mut id = 0u32;
    for b in &bytes[pos..pos + len] {
        id = (id << 8) | u32::from(*b);
    }
    Some((id, len))
}

fn read_ebml_vint(bytes: &[u8], pos: usize) -> Option<(u64, usize)> {
    let first = *bytes.get(pos)?;
    let len = first.leading_zeros() as usize + 1;
    if len == 0 || len > 8 || pos + len > bytes.len() {
        return None;
    }
    let mask = if len == 8 { 0 } else { 0xFFu8 >> len };
    let mut val = u64::from(first & mask);
    for b in &bytes[pos + 1..pos + len] {
        val = (val << 8) | u64::from(*b);
    }
    Some((val, len))
}

fn ebml_uint(slice: &[u8]) -> u64 {
    let mut v = 0u64;
    for &b in slice.iter().take(8) {
        v = (v << 8) | u64::from(b);
    }
    v
}

fn ebml_float(slice: &[u8]) -> Option<f64> {
    if slice.len() == 4 {
        Some(f64::from(f32::from_be_bytes([
            slice[0], slice[1], slice[2], slice[3],
        ])))
    } else if slice.len() == 8 {
        Some(f64::from_be_bytes([
            slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
        ]))
    } else {
        None
    }
}

fn inspect_ebml(format: Format, bytes: &[u8]) -> (Option<u32>, Option<u32>, VideoInfo) {
    let mut width = None;
    let mut height = None;
    let mut timecode_scale = 1_000_000u64;
    let mut raw_duration: Option<f64> = None;
    let mut video_codec = None;
    let mut audio_codec = None;
    let mut fps = None;
    let mut subtitle_tracks = Vec::new();

    // Scan top-level EBML + Segment children (cap scan to first 256 KB where Info & Tracks reside)
    let limit = bytes.len().min(262_144);
    let mut pos = 0usize;
    let mut ops_guard = 0usize;
    while pos < limit && ops_guard < 2048 {
        ops_guard += 1;
        let Some((id, id_len)) = read_ebml_id(bytes, pos) else {
            break;
        };
        let Some((size, sz_len)) = read_ebml_vint(bytes, pos + id_len) else {
            break;
        };
        let data_start = pos + id_len + sz_len;
        if id == 0x1853_8067 {
            // Segment: step directly into children
            pos = data_start;
            continue;
        }
        let data_end = data_start
            .saturating_add(usize::try_from(size).unwrap_or(limit))
            .min(limit);
        let body = &bytes[data_start..data_end];
        if id == 0x1549_A966 {
            // Segment Info
            let mut p = 0usize;
            while p < body.len() {
                let Some((cid, cl)) = read_ebml_id(body, p) else { break };
                let Some((csz, sl)) = read_ebml_vint(body, p + cl) else { break };
                let ds = p + cl + sl;
                let de = ds.saturating_add(usize::try_from(csz).unwrap_or(0)).min(body.len());
                if cid == 0x002A_D7B1 {
                    timecode_scale = ebml_uint(&body[ds..de]).max(1);
                } else if cid == 0x4489 {
                    raw_duration = ebml_float(&body[ds..de]);
                }
                if de <= p { break }
                p = de;
            }
        } else if id == 0x1654_AE6B {
            // Tracks
            let mut p = 0usize;
            while p < body.len() {
                let Some((cid, cl)) = read_ebml_id(body, p) else { break };
                let Some((csz, sl)) = read_ebml_vint(body, p + cl) else { break };
                let ds = p + cl + sl;
                let de = ds.saturating_add(usize::try_from(csz).unwrap_or(0)).min(body.len());
                if cid == 0xAE {
                    parse_ebml_track_entry(
                        &body[ds..de],
                        &mut width,
                        &mut height,
                        &mut video_codec,
                        &mut audio_codec,
                        &mut fps,
                        &mut subtitle_tracks,
                    );
                }
                if de <= p { break }
                p = de;
            }
        } else if id == 0x1F43_B675 {
            // First Cluster reached: metadata headers are done
            break;
        }
        if data_end <= pos {
            break;
        }
        pos = data_end;
    }

    let duration_secs = raw_duration
        .map(|d| (d * (timecode_scale as f64)) / 1_000_000_000.0)
        .filter(|d| d.is_finite() && *d >= 0.0 && *d < 1e8);
    let fps = fps.filter(|f| f.is_finite() && *f > 0.0 && *f <= 1000.0);
    let bitrate_kbps = duration_secs.and_then(|d| {
        if d > 0.01 {
            Some((((bytes.len() as f64) * 8.0 / d) / 1000.0).round() as u32)
        } else {
            None
        }
    });
    let vinfo = VideoInfo {
        container: format.to_string(),
        video_codec,
        audio_codec: audio_codec.clone(),
        fps,
        frame_count: match (fps, duration_secs) {
            (Some(f), Some(d)) if f > 0.0 && d > 0.0 => Some((f * d).round() as u64),
            _ => None,
        },
        duration_secs,
        bitrate_kbps,
        has_audio: audio_codec.is_some(),
        subtitle_tracks,
        faststart: None,
        pixel_format: None,
    };
    (width, height, vinfo)
}

fn parse_ebml_track_entry(
    body: &[u8],
    width: &mut Option<u32>,
    height: &mut Option<u32>,
    video_codec: &mut Option<String>,
    audio_codec: &mut Option<String>,
    fps: &mut Option<f64>,
    subtitle_tracks: &mut Vec<String>,
) {
    let mut track_type = 0u64;
    let mut codec_id = String::new();
    let mut def_dur = 0u64;
    let mut pw = None;
    let mut ph = None;

    let mut p = 0usize;
    while p < body.len() {
        let Some((id, il)) = read_ebml_id(body, p) else { break };
        let Some((sz, sl)) = read_ebml_vint(body, p + il) else { break };
        let ds = p + il + sl;
        let de = ds.saturating_add(usize::try_from(sz).unwrap_or(0)).min(body.len());
        let val = &body[ds..de];
        match id {
            0x83 => track_type = ebml_uint(val),
            0x86 => String::from_utf8_lossy(val).trim().clone_into(&mut codec_id),
            0x0023_E383 => def_dur = ebml_uint(val),
            0xE0 => {
                // Video sub-element
                let mut vp = 0usize;
                while vp < val.len() {
                    let Some((vid, vl)) = read_ebml_id(val, vp) else { break };
                    let Some((vsz, vsl)) = read_ebml_vint(val, vp + vl) else { break };
                    let vds = vp + vl + vsl;
                    let vde = vds.saturating_add(usize::try_from(vsz).unwrap_or(0)).min(val.len());
                    if vid == 0xB0 {
                        pw = Some(ebml_uint(&val[vds..vde]) as u32);
                    } else if vid == 0xBA {
                        ph = Some(ebml_uint(&val[vds..vde]) as u32);
                    }
                    if vde <= vp { break }
                    vp = vde;
                }
            }
            _ => {}
        }
        if de <= p { break }
        p = de;
    }

    let friendly = match codec_id.as_str() {
        "V_MPEG4/ISO/AVC" => "h264".to_owned(),
        "V_MPEGH/ISO/HEVC" => "hevc".to_owned(),
        "V_VP9" => "vp9".to_owned(),
        "V_VP8" => "vp8".to_owned(),
        "V_AV1" => "av1".to_owned(),
        "A_OPUS" => "opus".to_owned(),
        "A_VORBIS" => "vorbis".to_owned(),
        "A_AAC" => "aac".to_owned(),
        "A_FLAC" => "flac".to_owned(),
        "A_MPEG/L3" => "mp3".to_owned(),
        other => other.to_owned(),
    };

    match track_type {
        1 => {
            if width.is_none() {
                *width = pw;
                *height = ph;
            }
            if video_codec.is_none() && !friendly.is_empty() {
                *video_codec = Some(friendly);
            }
            if fps.is_none() && def_dur > 0 {
                *fps = Some(((1_000_000_000.0 / def_dur as f64) * 100.0).round() / 100.0);
            }
        }
        2 => {
            if audio_codec.is_none() && !friendly.is_empty() {
                *audio_codec = Some(friendly);
            }
        }
        17 => {
            subtitle_tracks.push(if friendly.is_empty() {
                "subtitle".to_owned()
            } else {
                friendly
            });
        }
        _ => {}
    }
}

// ---------- RIFF AVI Inspector ----------

fn inspect_avi(bytes: &[u8]) -> (Option<u32>, Option<u32>, VideoInfo) {
    let mut width = None;
    let mut height = None;
    let mut fps = None;
    let mut frame_count = None;
    let mut video_codec = None;
    let mut has_audio = false;

    // AVI headers live in the leading RIFF hdrl list; bound scans to the first 64 KiB.
    let head = &bytes[..bytes.len().min(65_536)];
    if let Some(avih) = head.windows(4).position(|w| w == b"avih")
        && avih + 48 <= head.len()
    {
        let base = avih + 8;
        let usec = read_u32_le(head, base).unwrap_or(0);
        let frames = read_u32_le(head, base + 16).unwrap_or(0);
        let w = read_u32_le(head, base + 32).unwrap_or(0);
        let h = read_u32_le(head, base + 36).unwrap_or(0);
        if (1..=65_535).contains(&w) && (1..=65_535).contains(&h) {
            width = Some(w);
            height = Some(h);
        }
        if usec > 0 {
            fps = Some(((1_000_000.0 / f64::from(usec)) * 100.0).round() / 100.0);
        }
        if frames > 0 {
            frame_count = Some(u64::from(frames));
        }
    }
    if head.windows(4).any(|w| w == b"MJPG") {
        video_codec = Some("mjpeg".to_owned());
    } else if head.windows(4).any(|w| w == b"H264") {
        video_codec = Some("h264".to_owned());
    }
    if head.windows(4).any(|w| w == b"auds") {
        has_audio = true;
    }

    let duration_secs = match (frame_count, fps) {
        (Some(fc), Some(f)) if f > 0.0 => Some(fc as f64 / f),
        _ => None,
    };
    let vinfo = VideoInfo {
        container: "avi".to_owned(),
        video_codec,
        audio_codec: if has_audio { Some("pcm".to_owned()) } else { None },
        fps,
        frame_count,
        duration_secs,
        bitrate_kbps: duration_secs.and_then(|d| {
            if d > 0.01 {
                Some((((bytes.len() as f64) * 8.0 / d) / 1000.0).round() as u32)
            } else {
                None
            }
        }),
        has_audio,
        subtitle_tracks: Vec::new(),
        faststart: None,
        pixel_format: None,
    };
    (width, height, vinfo)
}

// ---------- Y4M (YUV4MPEG2) Inspector ----------

fn parse_y4m_header(bytes: &[u8]) -> Option<(u32, u32, f64, String, usize)> {
    if !bytes.starts_with(b"YUV4MPEG2 ") {
        return None;
    }
    let nl = bytes.iter().position(|&b| b == b'\n')?;
    let header = std::str::from_utf8(&bytes[..nl]).ok()?;
    let mut w = 0u32;
    let mut h = 0u32;
    let mut fps = 24.0f64;
    let mut chroma = "420".to_owned();

    for tok in header.split_ascii_whitespace().skip(1) {
        if let Some(rest) = tok.strip_prefix('W') {
            w = rest.parse().unwrap_or(0);
        } else if let Some(rest) = tok.strip_prefix('H') {
            h = rest.parse().unwrap_or(0);
        } else if let Some(rest) = tok.strip_prefix('F')
            && let Some((num, den)) = rest.split_once(':')
        {
            let n: f64 = num.parse().unwrap_or(24.0);
            let d: f64 = den.parse().unwrap_or(1.0);
            if d > 0.0 && n > 0.0 {
                fps = n / d;
            }
        } else if let Some(rest) = tok.strip_prefix('C') {
            rest.clone_into(&mut chroma);
        }
    }
    if w == 0 || h == 0 {
        return None;
    }
    Some((w, h, fps, chroma, nl + 1))
}

fn y4m_frame_byte_size(w: u32, h: u32, chroma: &str) -> usize {
    let y = (w as usize).saturating_mul(h as usize);
    if chroma.starts_with("444") {
        y.saturating_mul(3)
    } else if chroma.starts_with("422") {
        y.saturating_mul(2)
    } else if chroma.starts_with("mono") {
        y
    } else {
        let cw = (w as usize).div_ceil(2);
        let ch = (h as usize).div_ceil(2);
        y.saturating_add(cw.saturating_mul(ch).saturating_mul(2))
    }
}

fn inspect_y4m(bytes: &[u8]) -> (Option<u32>, Option<u32>, VideoInfo) {
    let Some((w, h, fps, chroma, mut pos)) = parse_y4m_header(bytes) else {
        return (
            None,
            None,
            VideoInfo {
                container: "y4m".to_owned(),
                video_codec: Some("rawvideo".to_owned()),
                audio_codec: None,
                fps: None,
                frame_count: None,
                duration_secs: None,
                bitrate_kbps: None,
                has_audio: false,
                subtitle_tracks: Vec::new(),
                faststart: None,
                pixel_format: None,
            },
        );
    };
    let frame_sz = y4m_frame_byte_size(w, h, &chroma);
    let mut frames = 0u64;
    while pos < bytes.len() && bytes[pos..].starts_with(b"FRAME") {
        let Some(rel_nl) = bytes[pos..].iter().position(|&b| b == b'\n') else {
            break;
        };
        let payload = pos + rel_nl + 1;
        let Some(next) = payload.checked_add(frame_sz) else {
            break;
        };
        if next > bytes.len() {
            break;
        }
        frames += 1;
        pos = next;
    }
    let dur = if fps > 0.0 && frames > 0 {
        Some(frames as f64 / fps)
    } else {
        None
    };
    let vinfo = VideoInfo {
        container: "y4m".to_owned(),
        video_codec: Some("rawvideo".to_owned()),
        audio_codec: None,
        fps: Some((fps * 100.0).round() / 100.0),
        frame_count: Some(frames),
        duration_secs: dur,
        bitrate_kbps: dur.and_then(|d| {
            if d > 0.001 {
                Some((((bytes.len() as f64) * 8.0 / d) / 1000.0).round() as u32)
            } else {
                None
            }
        }),
        has_audio: false,
        subtitle_tracks: Vec::new(),
        faststart: None,
        pixel_format: Some(format!("yuv{chroma}")),
    };
    (Some(w), Some(h), vinfo)
}

// ---------- MJPEG Inspector ----------

fn split_mjpeg_frames(bytes: &[u8]) -> Vec<&[u8]> {
    let mut frames = Vec::new();
    let mut i = 0usize;
    while i + 3 < bytes.len() && frames.len() < MAX_PURE_FRAMES {
        if bytes[i] == 0xFF && bytes[i + 1] == 0xD8 && bytes[i + 2] == 0xFF {
            let start = i;
            i += 2;
            let mut found_end = None;
            while i + 1 < bytes.len() {
                if bytes[i] == 0xFF && bytes[i + 1] == 0xD9 {
                    found_end = Some(i + 2);
                    i += 2;
                    break;
                }
                i += 1;
            }
            if let Some(end) = found_end {
                frames.push(&bytes[start..end]);
            } else {
                break;
            }
        } else {
            i += 1;
        }
    }
    frames
}

fn parse_jpeg_sof_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut i = 2usize;
    while i + 4 <= bytes.len() {
        while i < bytes.len() && bytes[i] != 0xFF {
            i += 1;
        }
        while i < bytes.len() && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let marker = bytes[i];
        i += 1;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if matches!(marker, 0xD0..=0xD8 | 0x01) {
            continue;
        }
        if i + 2 > bytes.len() {
            break;
        }
        let seg_len = usize::from(u16::from_be_bytes([bytes[i], bytes[i + 1]]));
        if seg_len < 2 || i + seg_len > bytes.len() {
            break;
        }
        if matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        ) && seg_len >= 7
        {
            let h = u32::from(u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]));
            let w = u32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
            if w > 0 && h > 0 {
                return Some((w, h));
            }
        }
        i += seg_len;
    }
    None
}

fn inspect_mjpeg(bytes: &[u8]) -> (Option<u32>, Option<u32>, VideoInfo) {
    let frames = split_mjpeg_frames(bytes);
    let dims = frames.first().and_then(|f| {
        parse_jpeg_sof_dims(f).or_else(|| {
            image::ImageReader::with_format(std::io::Cursor::new(f), image::ImageFormat::Jpeg)
                .into_dimensions()
                .ok()
        })
    });
    let fc = frames.len() as u64;
    let fps = 24.0;
    let dur = if fc > 0 { Some(fc as f64 / fps) } else { None };
    let vinfo = VideoInfo {
        container: "mjpeg".to_owned(),
        video_codec: Some("mjpeg".to_owned()),
        audio_codec: None,
        fps: Some(fps),
        frame_count: Some(fc),
        duration_secs: dur,
        bitrate_kbps: dur.and_then(|d| {
            if d > 0.001 {
                Some((((bytes.len() as f64) * 8.0 / d) / 1000.0).round() as u32)
            } else {
                None
            }
        }),
        has_audio: false,
        subtitle_tracks: Vec::new(),
        faststart: None,
        pixel_format: Some("yuvj420p".to_owned()),
    };
    (dims.map(|d| d.0), dims.map(|d| d.1), vinfo)
}

// ---------- FLV / MPEG-TS / Ogg Theora / M3U8 Inspectors ----------

fn inspect_flv(bytes: &[u8]) -> (Option<u32>, Option<u32>, VideoInfo) {
    let flags = bytes.get(4).copied().unwrap_or(0);
    let has_audio = (flags & 0x04) != 0;
    let mut video_codec = None;
    let mut audio_codec = None;
    let mut max_ts_ms = 0u32;
    let mut pos = read_u32_be(bytes, 5).unwrap_or(9) as usize + 4;

    while pos + 11 <= bytes.len() {
        let tag_type = bytes[pos];
        let data_size = ((u32::from(bytes[pos + 1]) << 16)
            | (u32::from(bytes[pos + 2]) << 8)
            | u32::from(bytes[pos + 3])) as usize;
        let ts = (u32::from(bytes[pos + 7]) << 24)
            | (u32::from(bytes[pos + 4]) << 16)
            | (u32::from(bytes[pos + 5]) << 8)
            | u32::from(bytes[pos + 6]);
        max_ts_ms = max_ts_ms.max(ts);
        let payload = pos + 11;
        if let Some(&first) = bytes.get(payload) {
            if tag_type == 9 && video_codec.is_none() {
                video_codec = Some(
                    match first & 0x0F {
                        2 => "h263",
                        4 | 5 => "vp6",
                        7 => "h264",
                        12 => "hevc",
                        _ => "flv-video",
                    }
                    .to_owned(),
                );
            } else if tag_type == 8 && audio_codec.is_none() {
                audio_codec = Some(
                    match (first >> 4) & 0x0F {
                        2 => "mp3",
                        10 => "aac",
                        0 | 3 => "pcm",
                        _ => "flv-audio",
                    }
                    .to_owned(),
                );
            }
        }
        let Some(next) = payload.checked_add(data_size).and_then(|n| n.checked_add(4)) else {
            break;
        };
        if next <= pos || next > bytes.len() {
            break;
        }
        pos = next;
    }

    let duration_secs = if max_ts_ms > 0 {
        Some(f64::from(max_ts_ms) / 1000.0)
    } else {
        None
    };
    (
        None,
        None,
        VideoInfo {
            container: "flv".to_owned(),
            video_codec,
            audio_codec,
            fps: None,
            frame_count: None,
            duration_secs,
            bitrate_kbps: None,
            has_audio,
            subtitle_tracks: Vec::new(),
            faststart: None,
            pixel_format: None,
        },
    )
}

fn inspect_mpegts(bytes: &[u8]) -> (Option<u32>, Option<u32>, VideoInfo) {
    let mut video_codec = None;
    let mut audio_codec = None;
    let mut packets = 0usize;
    let mut pos = 0usize;
    while pos + 188 <= bytes.len() && packets < 4096 {
        if bytes[pos] == 0x47 {
            packets += 1;
            let pid = ((u16::from(bytes[pos + 1]) & 0x1F) << 8) | u16::from(bytes[pos + 2]);
            // Look for PMT table_id = 0x02 inside non-zero PIDs to detect H.264/HEVC/AAC
            if pid > 0 && pid != 0x1FFF {
                let p = &bytes[pos..pos + 188];
                if p.windows(3).any(|w| w[0] == 0x1B && (w[1] & 0xE0) == 0xE0) && video_codec.is_none() {
                    video_codec = Some("h264".to_owned());
                } else if p.windows(3).any(|w| w[0] == 0x24 && (w[1] & 0xE0) == 0xE0) && video_codec.is_none() {
                    video_codec = Some("hevc".to_owned());
                }
                if p.windows(3).any(|w| w[0] == 0x0F && (w[1] & 0xE0) == 0xE0) && audio_codec.is_none() {
                    audio_codec = Some("aac".to_owned());
                } else if p.windows(3).any(|w| (w[0] == 0x03 || w[0] == 0x04) && (w[1] & 0xE0) == 0xE0) && audio_codec.is_none() {
                    audio_codec = Some("mp3".to_owned());
                }
            }
            pos += 188;
        } else {
            pos += 1;
        }
    }
    (
        None,
        None,
        VideoInfo {
            container: "ts".to_owned(),
            video_codec,
            audio_codec: audio_codec.clone(),
            fps: None,
            frame_count: None,
            duration_secs: None,
            bitrate_kbps: None,
            has_audio: audio_codec.is_some(),
            subtitle_tracks: Vec::new(),
            faststart: None,
            pixel_format: None,
        },
    )
}

fn inspect_ogv(bytes: &[u8]) -> (Option<u32>, Option<u32>, VideoInfo) {
    let mut width = None;
    let mut height = None;
    let mut fps = None;
    if let Some(pos) = bytes.windows(7).position(|w| w == b"\x80theora")
        && pos + 30 <= bytes.len()
    {
        let h = &bytes[pos..];
        let pw = (u32::from(h[14]) << 16) | (u32::from(h[15]) << 8) | u32::from(h[16]);
        let ph = (u32::from(h[17]) << 16) | (u32::from(h[18]) << 8) | u32::from(h[19]);
        if pw > 0 && ph > 0 && pw <= 8192 && ph <= 8192 {
            width = Some(pw);
            height = Some(ph);
        }
        let fn_num = read_u32_be(h, 22).unwrap_or(0);
        let fn_den = read_u32_be(h, 26).unwrap_or(0);
        if fn_num > 0 && fn_den > 0 {
            fps = Some(((f64::from(fn_num) / f64::from(fn_den)) * 100.0).round() / 100.0);
        }
    }
    let has_audio = bytes.windows(7).any(|w| w == b"\x01vorbis")
        || bytes.windows(8).any(|w| w == b"OpusHead");
    let audio_codec = if bytes.windows(8).any(|w| w == b"OpusHead") {
        Some("opus".to_owned())
    } else if has_audio {
        Some("vorbis".to_owned())
    } else {
        None
    };
    (
        width,
        height,
        VideoInfo {
            container: "ogv".to_owned(),
            video_codec: Some("theora".to_owned()),
            audio_codec,
            fps,
            frame_count: None,
            duration_secs: None,
            bitrate_kbps: None,
            has_audio,
            subtitle_tracks: Vec::new(),
            faststart: None,
            pixel_format: Some("yuv420p".to_owned()),
        },
    )
}

fn inspect_m3u8(bytes: &[u8]) -> (Option<u32>, Option<u32>, VideoInfo) {
    let text = String::from_utf8_lossy(bytes);
    let mut width = None;
    let mut height = None;
    let mut fps = None;
    let mut total_dur = 0.0f64;
    let mut segments = 0u64;
    let mut bitrate_kbps = None;
    let mut codecs = None;

    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let num = rest.split(',').next().unwrap_or_default().trim();
            if let Ok(d) = num.parse::<f64>()
                && d.is_finite()
                && d > 0.0
            {
                total_dur += d;
                segments += 1;
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            for attr in rest.split(',') {
                if let Some(res) = attr.trim().strip_prefix("RESOLUTION=")
                    && let Some((w, h)) = res.split_once('x')
                {
                    width = w.parse().ok();
                    height = h.parse().ok();
                } else if let Some(bw) = attr.trim().strip_prefix("BANDWIDTH=")
                    && let Ok(bps) = bw.parse::<u32>()
                {
                    bitrate_kbps = Some(bps / 1000);
                } else if let Some(fr) = attr.trim().strip_prefix("FRAME-RATE=") {
                    fps = fr.parse().ok();
                } else if let Some(c) = attr.trim().strip_prefix("CODECS=") {
                    codecs = Some(c.trim_matches('"').to_owned());
                }
            }
        }
    }

    (
        width,
        height,
        VideoInfo {
            container: "m3u8".to_owned(),
            video_codec: codecs,
            audio_codec: None,
            fps,
            frame_count: if segments > 0 { Some(segments) } else { None },
            duration_secs: if total_dur > 0.0 { Some(total_dur) } else { None },
            bitrate_kbps,
            has_audio: true,
            subtitle_tracks: Vec::new(),
            faststart: Some(true),
            pixel_format: None,
        },
    )
}

// ============================================================================
// Pure-Rust Multi-Frame Decoders (Y4M, MJPEG, AVI-MJPEG, MP4/MOV-MJPEG)
// ============================================================================

fn decode_pure_frames(format: Format, bytes: &[u8]) -> Result<VideoSequence> {
    match format {
        Format::Y4m => decode_y4m(bytes),
        Format::Mjpeg => decode_mjpeg_frames(bytes, 24.0),
        Format::Avi => {
            let (_, _, info) = inspect_avi(bytes);
            decode_mjpeg_frames(bytes, info.fps.unwrap_or(24.0))
        }
        Format::Mp4 | Format::Mov | Format::M4v | Format::ThreeGp => {
            let (_, _, info) = inspect_isobmff(format, bytes);
            decode_mjpeg_frames(bytes, info.fps.unwrap_or(24.0)).map_err(|_| {
                Error::codec(
                    "video",
                    format!(
                        "pure-Rust pixel decoding of H.264/HEVC/AV1 `{format}` requires native FFmpeg; pure-Rust supports inspection, faststart remuxing, and Y4M/MJPEG/AVI/MJPEG-MP4 streams"
                    ),
                )
            })
        }
        other => Err(Error::codec(
            "video",
            format!("decoding `{other}` frames requires native FFmpeg"),
        )),
    }
}

fn decode_y4m(bytes: &[u8]) -> Result<VideoSequence> {
    let (w, h, fps, chroma, mut pos) =
        parse_y4m_header(bytes).ok_or_else(|| Error::codec("y4m", "invalid YUV4MPEG2 header"))?;
    if w > MAX_VIDEO_DIM || h > MAX_VIDEO_DIM {
        return Err(Error::codec("y4m", "Y4M frame dimensions exceed 4096px limit"));
    }
    let frame_sz = y4m_frame_byte_size(w, h, &chroma);
    let wu = w as usize;
    let hu = h as usize;
    let y_len = wu * hu;
    let is_444 = chroma.starts_with("444");
    let is_mono = chroma.starts_with("mono");
    let cw = wu.div_ceil(2);
    let ch = hu.div_ceil(2);

    let mut raw_slices: Vec<&[u8]> = Vec::new();
    while pos < bytes.len() && bytes[pos..].starts_with(b"FRAME") && raw_slices.len() < MAX_PURE_FRAMES {
        let Some(rel_nl) = bytes[pos..].iter().position(|&b| b == b'\n') else {
            break;
        };
        let payload = pos + rel_nl + 1;
        let Some(next) = payload.checked_add(frame_sz) else {
            break;
        };
        if next > bytes.len() {
            break;
        }
        raw_slices.push(&bytes[payload..next]);
        pos = next;
    }

    let decode_one = |fdata: &[u8]| -> Option<RgbaImage> {
        let y_plane = &fdata[..y_len];
        let mut rgba = vec![0u8; y_len * 4];
        if is_mono {
            for (yi, &yv) in y_plane.iter().enumerate() {
                let o = yi * 4;
                rgba[o] = yv;
                rgba[o + 1] = yv;
                rgba[o + 2] = yv;
                rgba[o + 3] = 255;
            }
        } else if is_444 {
            let u_plane = &fdata[y_len..y_len * 2];
            let v_plane = &fdata[y_len * 2..y_len * 3];
            for yi in 0..y_len {
                let y = f32::from(y_plane[yi]);
                let cb = f32::from(u_plane[yi]) - 128.0;
                let cr = f32::from(v_plane[yi]) - 128.0;
                let o = yi * 4;
                rgba[o] = (y + 1.402 * cr).round().clamp(0.0, 255.0) as u8;
                rgba[o + 1] = (y - 0.344_136 * cb - 0.714_136 * cr).round().clamp(0.0, 255.0) as u8;
                rgba[o + 2] = (y + 1.772 * cb).round().clamp(0.0, 255.0) as u8;
                rgba[o + 3] = 255;
            }
        } else {
            let u_plane = &fdata[y_len..y_len + cw * ch];
            let v_plane = &fdata[y_len + cw * ch..y_len + cw * ch * 2];
            for py in 0..hu {
                let c_row = (py / 2) * cw;
                let y_row = py * wu;
                let o_row = y_row * 4;
                for px in 0..wu {
                    let y = f32::from(y_plane[y_row + px]);
                    let ci = c_row + (px / 2);
                    let cb = f32::from(u_plane[ci]) - 128.0;
                    let cr = f32::from(v_plane[ci]) - 128.0;
                    let o = o_row + px * 4;
                    rgba[o] = (y + 1.402 * cr).round().clamp(0.0, 255.0) as u8;
                    rgba[o + 1] =
                        (y - 0.344_136 * cb - 0.714_136 * cr).round().clamp(0.0, 255.0) as u8;
                    rgba[o + 2] = (y + 1.772 * cb).round().clamp(0.0, 255.0) as u8;
                    rgba[o + 3] = 255;
                }
            }
        }
        RgbaImage::from_raw(w, h, rgba)
    };

    #[cfg(feature = "native")]
    let frames: Vec<RgbaImage> = raw_slices.par_iter().filter_map(|f| decode_one(f)).collect();
    #[cfg(not(feature = "native"))]
    let frames: Vec<RgbaImage> = raw_slices.iter().filter_map(|f| decode_one(f)).collect();

    if frames.is_empty() {
        return Err(Error::codec("y4m", "no valid Y4M frames found"));
    }
    Ok(VideoSequence { frames, fps })
}

fn decode_mjpeg_frames(bytes: &[u8], fps: f64) -> Result<VideoSequence> {
    let raw_frames = split_mjpeg_frames(bytes);
    #[cfg(feature = "native")]
    let frames: Vec<RgbaImage> = raw_frames
        .par_iter()
        .filter_map(|raw| {
            image::load_from_memory_with_format(raw, image::ImageFormat::Jpeg)
                .ok()
                .map(|img| img.to_rgba8())
        })
        .collect();
    #[cfg(not(feature = "native"))]
    let frames: Vec<RgbaImage> = raw_frames
        .iter()
        .filter_map(|raw| {
            image::load_from_memory_with_format(raw, image::ImageFormat::Jpeg)
                .ok()
                .map(|img| img.to_rgba8())
        })
        .collect();
    if frames.is_empty() {
        return Err(Error::codec("mjpeg", "no decodable JPEG frames found"));
    }
    Ok(VideoSequence { frames, fps })
}

// ============================================================================
// Pure-Rust Multi-Frame Filters & Subtitle Burn-In
// ============================================================================

fn apply_pure_video_ops(seq: &mut VideoSequence, ops: &[Operation], log: &mut Vec<String>) {
    let mut per_frame_raster_ops: Vec<Operation> = Vec::new();
    let mut autocrop = false;
    let mut deinterlace = false;
    let mut burn_sub: Option<(subtitle::SubtitleDoc, u32, Rgba)> = None;

    for op in ops {
        match op {
            Operation::VideoTrim {
                start_secs,
                end_secs,
                duration_secs,
            } => {
                if seq.frames.is_empty() {
                    continue;
                }
                let fps = if seq.fps.is_finite() && seq.fps > 0.0 {
                    seq.fps
                } else {
                    24.0
                };
                let start_clean = if start_secs.is_finite() {
                    (*start_secs).max(0.0)
                } else {
                    0.0
                };
                let start_f = (start_clean * fps).round().min(seq.frames.len() as f64) as usize;
                let end_f = end_secs
                    .filter(|e| e.is_finite())
                    .map(|e| (e.max(0.0) * fps).round().min(seq.frames.len() as f64) as usize)
                    .or_else(|| {
                        duration_secs.filter(|d| d.is_finite()).map(|d| {
                            let span = (d.max(0.0) * fps).round().min(seq.frames.len() as f64) as usize;
                            start_f.saturating_add(span)
                        })
                    })
                    .unwrap_or(seq.frames.len());
                let s = start_f.min(seq.frames.len().saturating_sub(1));
                let e = end_f.clamp(s + 1, seq.frames.len());
                seq.frames = seq.frames[s..e].to_vec();
                log.push(format!("trim video to frames {s}..{e}"));
            }
            Operation::VideoFps { fps } => {
                let raw_fps = if fps.is_finite() {
                    fps.clamp(1.0, 120.0)
                } else {
                    24.0
                };
                let target_fps = f64::from(raw_fps);
                if (target_fps - seq.fps).abs() > 0.01 && seq.frames.len() > 1 {
                    let dur = seq.frames.len() as f64 / seq.fps.max(1.0);
                    let new_count = (dur * target_fps).round().clamp(1.0, MAX_PURE_FRAMES as f64) as usize;
                    let mut resampled = Vec::with_capacity(new_count);
                    for i in 0..new_count {
                        let src_idx = ((i as f64 / target_fps) * seq.fps)
                            .floor()
                            .clamp(0.0, (seq.frames.len() - 1) as f64) as usize;
                        resampled.push(seq.frames[src_idx].clone());
                    }
                    seq.frames = resampled;
                }
                seq.fps = target_fps;
                log.push(format!("set video framerate to {target_fps:.2} fps"));
            }
            Operation::VideoSpeed { factor } => {
                let raw_f = if factor.is_finite() {
                    factor.clamp(0.1, 16.0)
                } else {
                    1.0
                };
                let f = f64::from(raw_f);
                seq.fps = (seq.fps * f).clamp(1.0, 120.0);
                log.push(format!("scale video speed x{f:.2}"));
            }
            Operation::VideoAutocrop => {
                autocrop = true;
            }
            Operation::VideoDeinterlace => {
                deinterlace = true;
            }
            Operation::VideoMute => {
                log.push("mute audio track".to_owned());
            }
            Operation::VideoFaststart => {
                log.push("enable ISOBMFF web faststart".to_owned());
            }
            Operation::VideoRotate {
                degrees,
                flip_h,
                flip_v,
            } => {
                let norm = (*degrees).rem_euclid(360);
                let do_rot = norm == 90 || norm == 180 || norm == 270;
                if do_rot || *flip_h || *flip_v {
                    for frame in &mut seq.frames {
                        if norm == 90 {
                            *frame = image::imageops::rotate90(frame);
                        } else if norm == 180 {
                            *frame = image::imageops::rotate180(frame);
                        } else if norm == 270 {
                            *frame = image::imageops::rotate270(frame);
                        }
                        if *flip_h {
                            image::imageops::flip_horizontal_in_place(frame);
                        }
                        if *flip_v {
                            image::imageops::flip_vertical_in_place(frame);
                        }
                    }
                    log.push(format!(
                        "rotate/flip video ({norm}deg, flip_h={flip_h}, flip_v={flip_v})"
                    ));
                }
            }
            Operation::VideoCrop {
                x,
                y,
                width,
                height,
            } => {
                if !seq.frames.is_empty() {
                    let mut last_dims = (0u32, 0u32, 0u32, 0u32);
                    for frame in &mut seq.frames {
                        let (fw, fh) = frame.dimensions();
                        if fw == 0 || fh == 0 {
                            continue;
                        }
                        let cx = (*x).min(fw.saturating_sub(1));
                        let cy = (*y).min(fh.saturating_sub(1));
                        let max_w = fw.saturating_sub(cx).max(1);
                        let max_h = fh.saturating_sub(cy).max(1);
                        let cw = (*width).max(1).min(max_w);
                        let ch = (*height).max(1).min(max_h);
                        *frame = image::imageops::crop_imm(frame, cx, cy, cw, ch).to_image();
                        last_dims = (cw, ch, cx, cy);
                    }
                    log.push(format!(
                        "crop video to {}x{}+{}+{}",
                        last_dims.0, last_dims.1, last_dims.2, last_dims.3
                    ));
                }
            }
            Operation::VideoFade {
                fade_in_secs,
                fade_out_secs,
                ..
            } => {
                let fi = f64::from(if fade_in_secs.is_finite() {
                    fade_in_secs.max(0.0)
                } else {
                    0.0
                });
                let fo = f64::from(if fade_out_secs.is_finite() {
                    fade_out_secs.max(0.0)
                } else {
                    0.0
                });
                if (fi > 0.0 || fo > 0.0) && !seq.frames.is_empty() {
                    let total_dur = seq.frames.len() as f64 / seq.fps.max(1.0);
                    for (idx, frame) in seq.frames.iter_mut().enumerate() {
                        let t = idx as f64 / seq.fps.max(1.0);
                        let mut alpha = 1.0f64;
                        if fi > 0.0 && t < fi {
                            alpha = alpha.min((t / fi).clamp(0.0, 1.0));
                        }
                        if fo > 0.0 && t > total_dur - fo {
                            alpha = alpha.min(((total_dur - t) / fo).clamp(0.0, 1.0));
                        }
                        if alpha < 0.999 {
                            let scale = (alpha * 256.0).round() as u32;
                            for px in frame.pixels_mut() {
                                px[0] = ((u32::from(px[0]) * scale) >> 8) as u8;
                                px[1] = ((u32::from(px[1]) * scale) >> 8) as u8;
                                px[2] = ((u32::from(px[2]) * scale) >> 8) as u8;
                            }
                        }
                    }
                    log.push(format!("apply video fade (in={fi:.2}s, out={fo:.2}s)"));
                }
            }
            Operation::VideoCleanup {
                denoise,
                sharpen,
                stabilize,
            } => {
                let d = if denoise.is_finite() {
                    denoise.clamp(0.0, 10.0)
                } else {
                    0.0
                };
                let s = if sharpen.is_finite() {
                    sharpen.clamp(0.0, 3.0)
                } else {
                    0.0
                };
                if d > 0.01 {
                    let sigma = 0.4 + (d / 10.0) * 1.8;
                    for frame in &mut seq.frames {
                        *frame = image::imageops::blur(frame, sigma);
                    }
                    log.push(format!("denoise video frames (strength={d:.2})"));
                }
                if s > 0.01 {
                    let norm_s = (s / 3.0).clamp(0.0, 1.0);
                    let sigma = 0.8 + norm_s * 1.2;
                    let threshold = ((1.0_f32 - norm_s) * 12.0_f32).round() as i32;
                    for frame in &mut seq.frames {
                        *frame = image::imageops::unsharpen(frame, sigma, threshold);
                    }
                    log.push(format!("sharpen video frames (strength={s:.2})"));
                }
                if *stabilize {
                    log.push("stabilize requires native FFmpeg vidstab/deshake (skipped in pure-Rust mode)".to_owned());
                }
            }
            Operation::VideoReverse { boomerang } => {
                if seq.frames.len() > 1 {
                    if *boomerang {
                        let tail_len = seq.frames.len().saturating_sub(2);
                        let cap = MAX_PURE_FRAMES.saturating_sub(seq.frames.len());
                        let take = tail_len.min(cap);
                        let mut tail = Vec::with_capacity(take);
                        for i in 0..take {
                            let idx = seq.frames.len() - 2 - i;
                            tail.push(seq.frames[idx].clone());
                        }
                        seq.frames.extend(tail);
                        log.push(format!("create boomerang loop ({} frames)", seq.frames.len()));
                    } else {
                        seq.frames.reverse();
                        log.push(format!("reverse video ({} frames)", seq.frames.len()));
                    }
                }
            }
            Operation::VideoHdrToSdr { mode } => {
                let tm = match mode.to_ascii_lowercase().as_str() {
                    "reinhard" => TonemapMode::Reinhard,
                    "mobius" | "agx" => TonemapMode::Agx,
                    _ => TonemapMode::Aces,
                };
                for frame in &mut seq.frames {
                    raster_pro::apply_tonemap(frame, tm, 0.0);
                }
                log.push(format!("HDR->SDR tonemap ({mode}) across {} frames", seq.frames.len()));
            }
            Operation::VideoOverlay {
                overlay_path,
                anchor,
                scale,
                opacity,
                margin,
            } => {
                #[cfg(feature = "native")]
                if let Ok(ov_bytes) = std::fs::read(overlay_path)
                    && let Ok(ov_fmt) = Format::detect(Some(std::path::Path::new(overlay_path)), &ov_bytes)
                    && let Ok(ov_rgba) = raster::decode_rgba(&ov_bytes, ov_fmt)
                    && let Some(first) = seq.frames.first()
                {
                    let (fw, fh) = first.dimensions();
                    let target_w = ((fw as f32) * scale.clamp(0.05, 1.0)).round().max(4.0) as u32;
                    let target_h = ((ov_rgba.height() as f32) * (target_w as f32 / ov_rgba.width().max(1) as f32))
                        .round()
                        .max(4.0) as u32;
                    let resized = image::imageops::resize(
                        &ov_rgba,
                        target_w,
                        target_h,
                        image::imageops::FilterType::Triangle,
                    );
                    let m = (*margin).min(fw.min(fh) / 2);
                    let (ox, oy) = match anchor {
                        Anchor::TopLeft => (m, m),
                        Anchor::TopRight => (fw.saturating_sub(target_w + m), m),
                        Anchor::BottomLeft => (m, fh.saturating_sub(target_h + m)),
                        Anchor::BottomRight => (
                            fw.saturating_sub(target_w + m),
                            fh.saturating_sub(target_h + m),
                        ),
                        Anchor::Center => (
                            fw.saturating_sub(target_w) / 2,
                            fh.saturating_sub(target_h) / 2,
                        ),
                    };
                    let op_f = opacity.clamp(0.0, 1.0);
                    for frame in &mut seq.frames {
                        for y in 0..target_h {
                            let dy = oy + y;
                            if dy >= fh {
                                break;
                            }
                            for x in 0..target_w {
                                let dx = ox + x;
                                if dx >= fw {
                                    break;
                                }
                                let src = resized.get_pixel(x, y);
                                let a = (f32::from(src[3]) / 255.0) * op_f;
                                if a <= 0.001 {
                                    continue;
                                }
                                let dst = frame.get_pixel_mut(dx, dy);
                                let inv = 1.0 - a;
                                dst[0] = (f32::from(src[0]) * a + f32::from(dst[0]) * inv).round() as u8;
                                dst[1] = (f32::from(src[1]) * a + f32::from(dst[1]) * inv).round() as u8;
                                dst[2] = (f32::from(src[2]) * a + f32::from(dst[2]) * inv).round() as u8;
                            }
                        }
                    }
                    log.push(format!("composite overlay {overlay_path} ({target_w}x{target_h})"));
                }
                #[cfg(not(feature = "native"))]
                {
                    let _ = (overlay_path, anchor, scale, opacity, margin);
                    log.push("video overlay from file path requires native filesystem".to_owned());
                }
            }
            Operation::VideoBurnSubtitles {
                subtitle_text,
                font_size,
                color,
            } => {
                let doc = subtitle::parse_subtitle_auto(subtitle_text);
                burn_sub = Some((
                    doc,
                    font_size.unwrap_or(2).clamp(1, 6),
                    color.unwrap_or_else(|| Rgba::rgb(255, 255, 255)),
                ));
            }
            Operation::Resize { .. }
            | Operation::AdjustColor { .. }
            | Operation::Grayscale
            | Operation::Invert
            | Operation::Duotone { .. }
            | Operation::Lut3d { .. }
            | Operation::Dither { .. }
            | Operation::Pixelate { .. }
            | Operation::Halftone { .. }
            | Operation::Recolor { .. }
            | Operation::Stamp { .. }
            | Operation::QrStamp { .. } => {
                per_frame_raster_ops.push(op.clone());
            }
            _ => {}
        }
    }

    if autocrop && !seq.frames.is_empty() {
        let (w, h) = seq.frames[0].dimensions();
        if let Some((min_x, min_y, max_x, max_y)) = detect_black_bar_bounds(&seq.frames) {
            let cw = (max_x - min_x + 1).max(2) & !1;
            let ch = (max_y - min_y + 1).max(2) & !1;
            if cw < w || ch < h {
                for frame in &mut seq.frames {
                    *frame = image::imageops::crop_imm(frame, min_x, min_y, cw, ch).to_image();
                }
                log.push(format!("autocrop black bars {w}x{h} -> {cw}x{ch}"));
            }
        }
    }

    if deinterlace {
        #[cfg(feature = "native")]
        seq.frames.par_iter_mut().for_each(deinterlace_blend);
        #[cfg(not(feature = "native"))]
        for frame in &mut seq.frames {
            deinterlace_blend(frame);
        }
        log.push("deinterlace video frames (scanline blend)".to_owned());
    }

    if !per_frame_raster_ops.is_empty() {
        #[cfg(feature = "native")]
        seq.frames.par_iter_mut().for_each(|frame| {
            let _ = raster::apply_ops_to_image(frame, &per_frame_raster_ops);
        });
        #[cfg(not(feature = "native"))]
        for frame in &mut seq.frames {
            let _ = raster::apply_ops_to_image(frame, &per_frame_raster_ops);
        }
        log.push(format!(
            "apply {} visual filter(s) across {} frames",
            per_frame_raster_ops.len(),
            seq.frames.len()
        ));
    }

    if let Some((doc, scale, color)) = burn_sub {
        for (idx, frame) in seq.frames.iter_mut().enumerate() {
            let t_ms = ((idx as f64 / seq.fps.max(1.0)) * 1000.0).round() as u64;
            if let Some(cue) = doc
                .cues
                .iter()
                .find(|c| t_ms >= c.start_ms && t_ms <= c.end_ms)
            {
                burn_caption_on_frame(frame, &subtitle::strip_inline_tags(&cue.text), scale, color);
            }
        }
        log.push(format!("burn {} subtitle cue(s) onto frames", doc.cues.len()));
    }
}

fn detect_black_bar_bounds(frames: &[RgbaImage]) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = frames.first()?.dimensions();
    if w < 16 || h < 16 {
        return None;
    }
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let step = (frames.len() / 8).max(1);

    for frame in frames.iter().step_by(step) {
        for y in 0..h {
            for x in 0..w {
                let p = frame.get_pixel(x, y);
                if p[0] > 18 || p[1] > 18 || p[2] > 18 {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }
    }
    if min_x < max_x && min_y < max_y {
        Some((min_x, min_y, max_x, max_y))
    } else {
        None
    }
}

fn deinterlace_blend(frame: &mut RgbaImage) {
    let (w, h) = frame.dimensions();
    if h < 3 || w == 0 {
        return;
    }
    // Odd scanlines only read unmodified even scanlines (y-1 and y+1), so blending is zero-clone in-place.
    let stride = (w as usize) * 4;
    let raw = frame.as_mut();
    for y in (1..h as usize - 1).step_by(2) {
        let (head, rest) = raw.split_at_mut(y * stride);
        let above = &head[(y - 1) * stride..y * stride];
        let (curr, tail) = rest.split_at_mut(stride);
        let below = &tail[..stride];
        for i in (0..stride).step_by(4) {
            curr[i] = ((u16::from(above[i]) + u16::from(curr[i]) * 2 + u16::from(below[i])) / 4) as u8;
            curr[i + 1] = ((u16::from(above[i + 1])
                + u16::from(curr[i + 1]) * 2
                + u16::from(below[i + 1]))
                / 4) as u8;
            curr[i + 2] = ((u16::from(above[i + 2])
                + u16::from(curr[i + 2]) * 2
                + u16::from(below[i + 2]))
                / 4) as u8;
        }
    }
}

fn burn_caption_on_frame(frame: &mut RgbaImage, text: &str, scale: u32, color: Rgba) {
    let (w, h) = frame.dimensions();
    let s = scale.clamp(1, 5);
    let lines: Vec<&str> = text.lines().take(2).collect();
    if lines.is_empty() || w < 24 || h < 24 {
        return;
    }
    let char_w = 6 * s;
    let line_h = 9 * s;
    let max_chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1) as u32;
    let box_w = (max_chars * char_w + 16).min(w.saturating_sub(8));
    let box_h = (lines.len() as u32 * line_h + 12).min(h.saturating_sub(8));
    let bx0 = (w.saturating_sub(box_w)) / 2;
    let by0 = h.saturating_sub(box_h + 10);

    for y in by0..(by0 + box_h).min(h) {
        for x in bx0..(bx0 + box_w).min(w) {
            let px = frame.get_pixel(x, y);
            frame.put_pixel(
                x,
                y,
                ImgRgba([
                    (u16::from(px[0]) * 30 / 100) as u8,
                    (u16::from(px[1]) * 30 / 100) as u8,
                    (u16::from(px[2]) * 30 / 100) as u8,
                    255,
                ]),
            );
        }
    }
    for (li, line) in lines.iter().enumerate() {
        let lw = line.chars().count() as u32 * char_w;
        let tx = bx0 + box_w.saturating_sub(lw) / 2;
        let ty = by0 + 6 + li as u32 * line_h;
        draw_mini_text(frame, line, tx, ty, s, color);
    }
}

fn draw_mini_text(img: &mut RgbaImage, text: &str, x0: u32, y0: u32, scale: u32, color: Rgba) {
    let (w, h) = img.dimensions();
    let mut cx = x0;
    for ch in text.chars() {
        let glyph = glyph_5x7(ch.to_ascii_uppercase());
        for (row, &bits) in glyph.iter().enumerate() {
            for col in 0..5u32 {
                if (bits >> (4 - col)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = cx + col * scale + sx;
                            let py = y0 + row as u32 * scale + sy;
                            if px < w && py < h {
                                img.put_pixel(px, py, ImgRgba([color.r, color.g, color.b, 255]));
                            }
                        }
                    }
                }
            }
        }
        cx = cx.saturating_add(6 * scale);
        if cx >= w {
            break;
        }
    }
}

const fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' | '0' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x0E, 0x10, 0x1E, 0x11, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        '?' => [0x0E, 0x11, 0x02, 0x04, 0x04, 0x00, 0x04],
        _ => [0x00; 7],
    }
}

fn render_contact_sheet(seq: &VideoSequence, cols: u32, rows: u32) -> RgbaImage {
    let cols = cols.clamp(1, 16);
    let rows = rows.clamp(1, 16);
    let total = (cols * rows) as usize;
    let (src_w, src_h) = seq.frames.first().map_or((320, 180), RgbaImage::dimensions);
    let thumb_w = src_w.clamp(96, 320);
    let thumb_h = ((f64::from(thumb_w) * f64::from(src_h) / f64::from(src_w.max(1))).round() as u32)
        .clamp(64, 240);
    let pad = 8u32;
    let header_h = 28u32;
    let out_w = pad + cols * (thumb_w + pad);
    let out_h = header_h + pad + rows * (thumb_h + pad);
    let mut canvas = RgbaImage::from_pixel(out_w, out_h, ImgRgba([14, 15, 19, 255]));

    let dur = seq.frames.len() as f64 / seq.fps.max(1.0);
    let hdr = format!(
        "EXPORT2 {}X{} {:.1}FPS {:.1}S",
        src_w, src_h, seq.fps, dur
    );
    draw_mini_text(&mut canvas, &hdr, 10, 10, 1, Rgba::rgb(228, 228, 231));

    for slot in 0..total {
        let idx = if seq.frames.len() <= 1 || total <= 1 {
            0
        } else {
            (slot * (seq.frames.len() - 1)) / (total - 1)
        };
        let frame = &seq.frames[idx.min(seq.frames.len() - 1)];
        let thumb = image::imageops::resize(
            frame,
            thumb_w,
            thumb_h,
            image::imageops::FilterType::Triangle,
        );
        let col = (slot as u32) % cols;
        let row = (slot as u32) / cols;
        let dx = pad + col * (thumb_w + pad);
        let dy = header_h + pad + row * (thumb_h + pad);
        image::imageops::overlay(&mut canvas, &thumb, i64::from(dx), i64::from(dy));

        let ts_secs = idx as f64 / seq.fps.max(1.0);
        let label = format!("{:02}:{:04.1}", (ts_secs as u64) / 60, ts_secs % 60.0);
        draw_mini_text(
            &mut canvas,
            &label,
            dx + 6,
            dy + thumb_h.saturating_sub(14),
            1,
            Rgba::rgb(255, 255, 255),
        );
    }
    canvas
}

// ============================================================================
// Pure-Rust Video Encoders (Y4M, MJPEG, RIFF AVI, ISOBMFF MP4/MOV)
// ============================================================================

fn encode_y4m_frame(frame: &RgbaImage, w: u32, h: u32, cw: usize, ch: usize) -> Vec<u8> {
    let wu = w as usize;
    let hu = h as usize;
    let y_len = wu * hu;
    let c_len = cw * ch;
    let mut buf = vec![0u8; 6 + y_len + c_len * 2];
    buf[..6].copy_from_slice(b"FRAME\n");
    let (y_plane, uv_planes) = buf[6..].split_at_mut(y_len);
    let (u_plane, v_plane) = uv_planes.split_at_mut(c_len);
    let raw = frame.as_raw();
    let row_bytes = wu * 4;

    for py in 0..hu {
        let src_row = &raw[py * row_bytes..(py + 1) * row_bytes];
        let y_row = &mut y_plane[py * wu..(py + 1) * wu];
        if py % 2 == 0 {
            let c_row = (py / 2) * cw;
            for (px, (y_dst, src_px)) in y_row
                .iter_mut()
                .zip(src_row.chunks_exact(4))
                .enumerate()
            {
                let r = f32::from(src_px[0]);
                let g = f32::from(src_px[1]);
                let b = f32::from(src_px[2]);
                *y_dst = (0.299 * r + 0.587 * g + 0.114 * b).round().clamp(0.0, 255.0) as u8;
                if px % 2 == 0 {
                    let ci = c_row + (px / 2);
                    u_plane[ci] = (-0.168_736 * r - 0.331_264 * g + 0.5 * b + 128.0)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    v_plane[ci] = (0.5 * r - 0.418_688 * g - 0.081_312 * b + 128.0)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
            }
        } else {
            for (y_dst, src_px) in y_row.iter_mut().zip(src_row.chunks_exact(4)) {
                let r = f32::from(src_px[0]);
                let g = f32::from(src_px[1]);
                let b = f32::from(src_px[2]);
                *y_dst = (0.299 * r + 0.587 * g + 0.114 * b).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    buf
}

fn encode_y4m(seq: &VideoSequence) -> Vec<u8> {
    let Some(first) = seq.frames.first() else {
        return Vec::new();
    };
    let (w, h) = first.dimensions();
    let fps_num = (seq.fps.max(1.0) * 1000.0).round() as u32;
    let cw = (w as usize).div_ceil(2);
    let ch = (h as usize).div_ceil(2);
    let frame_sz = (w as usize) * (h as usize) + cw * ch * 2;
    let mut out = Vec::with_capacity(64 + seq.frames.len() * (frame_sz + 6));
    let _ = writeln!(out, "YUV4MPEG2 W{w} H{h} F{fps_num}:1000 Ip A1:1 C420jpeg");

    #[cfg(feature = "native")]
    let encoded: Vec<Vec<u8>> = seq
        .frames
        .par_iter()
        .map(|frame| encode_y4m_frame(frame, w, h, cw, ch))
        .collect();
    #[cfg(not(feature = "native"))]
    let encoded: Vec<Vec<u8>> = seq
        .frames
        .iter()
        .map(|frame| encode_y4m_frame(frame, w, h, cw, ch))
        .collect();

    for chunk in encoded {
        out.extend_from_slice(&chunk);
    }
    out
}

fn encode_jpeg_frame(frame: &RgbaImage, quality: u8) -> Result<Vec<u8>> {
    let (w, h) = frame.dimensions();
    let raw = frame.as_raw();
    let mut rgb = Vec::with_capacity((raw.len() / 4) * 3);
    for px in raw.chunks_exact(4) {
        rgb.push(px[0]);
        rgb.push(px[1]);
        rgb.push(px[2]);
    }
    let mut buf = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality)
        .write_image(&rgb, w, h, ExtendedColorType::Rgb8)
        .map_err(|e| Error::codec("mjpeg", e.to_string()))?;
    Ok(buf)
}

fn encode_all_jpeg_frames(frames: &[RgbaImage], quality: u8) -> Result<Vec<Vec<u8>>> {
    #[cfg(feature = "native")]
    {
        frames
            .par_iter()
            .map(|frame| encode_jpeg_frame(frame, quality))
            .collect()
    }
    #[cfg(not(feature = "native"))]
    {
        frames
            .iter()
            .map(|frame| encode_jpeg_frame(frame, quality))
            .collect()
    }
}

fn encode_mjpeg(seq: &VideoSequence, quality: u8) -> Result<Vec<u8>> {
    let jpegs = encode_all_jpeg_frames(&seq.frames, quality)?;
    let total: usize = jpegs.iter().map(Vec::len).sum();
    let mut out = Vec::with_capacity(total);
    for jpg in jpegs {
        out.extend_from_slice(&jpg);
    }
    Ok(out)
}

fn encode_mjpeg_avi(seq: &VideoSequence, quality: u8) -> Result<Vec<u8>> {
    let Some(first) = seq.frames.first() else {
        return Err(Error::codec("avi", "no video frames to encode"));
    };
    let (w, h) = first.dimensions();
    let jpegs = encode_all_jpeg_frames(&seq.frames, quality)?;
    let nframes = jpegs.len() as u32;
    let fps_scaled = (seq.fps.max(1.0) * 1000.0).round() as u32;
    let usec_per_frame = (1_000_000.0 / seq.fps.max(1.0)).round() as u32;
    let max_frame = jpegs.iter().map(Vec::len).max().unwrap_or(0) as u32;

    // avih (56 bytes)
    let mut avih = Vec::with_capacity(56);
    avih.extend_from_slice(&usec_per_frame.to_le_bytes());
    avih.extend_from_slice(&(max_frame.saturating_mul(24)).to_le_bytes());
    avih.extend_from_slice(&0u32.to_le_bytes());
    avih.extend_from_slice(&0x10u32.to_le_bytes()); // AVIF_HASINDEX
    avih.extend_from_slice(&nframes.to_le_bytes());
    avih.extend_from_slice(&0u32.to_le_bytes());
    avih.extend_from_slice(&1u32.to_le_bytes());
    avih.extend_from_slice(&max_frame.to_le_bytes());
    avih.extend_from_slice(&w.to_le_bytes());
    avih.extend_from_slice(&h.to_le_bytes());
    avih.extend_from_slice(&[0u8; 16]);

    // strh (56 bytes)
    let mut strh = Vec::with_capacity(56);
    strh.extend_from_slice(b"vids");
    strh.extend_from_slice(b"MJPG");
    strh.extend_from_slice(&0u32.to_le_bytes());
    strh.extend_from_slice(&0u32.to_le_bytes());
    strh.extend_from_slice(&0u32.to_le_bytes());
    strh.extend_from_slice(&1000u32.to_le_bytes());
    strh.extend_from_slice(&fps_scaled.to_le_bytes());
    strh.extend_from_slice(&0u32.to_le_bytes());
    strh.extend_from_slice(&nframes.to_le_bytes());
    strh.extend_from_slice(&max_frame.to_le_bytes());
    strh.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    strh.extend_from_slice(&0u32.to_le_bytes());
    strh.extend_from_slice(&0u32.to_le_bytes());
    strh.extend_from_slice(&(w as u16).to_le_bytes());
    strh.extend_from_slice(&(h as u16).to_le_bytes());

    // strf (BITMAPINFOHEADER 40 bytes)
    let mut strf = Vec::with_capacity(40);
    strf.extend_from_slice(&40u32.to_le_bytes());
    strf.extend_from_slice(&(w as i32).to_le_bytes());
    strf.extend_from_slice(&(h as i32).to_le_bytes());
    strf.extend_from_slice(&1u16.to_le_bytes());
    strf.extend_from_slice(&24u16.to_le_bytes());
    strf.extend_from_slice(b"MJPG");
    strf.extend_from_slice(&(w.saturating_mul(h).saturating_mul(3)).to_le_bytes());
    strf.extend_from_slice(&[0u8; 16]);

    let strl_body = [
        riff_chunk(*b"strh", &strh),
        riff_chunk(*b"strf", &strf),
    ]
    .concat();
    let hdrl_body = [
        riff_chunk(*b"avih", &avih),
        riff_list(*b"strl", &strl_body),
    ]
    .concat();
    let hdrl = riff_list(*b"hdrl", &hdrl_body);

    let mut movi_body = Vec::new();
    let mut idx1 = Vec::with_capacity(jpegs.len() * 16);
    for jpg in &jpegs {
        let rel_off = (movi_body.len() + 4) as u32;
        movi_body.extend_from_slice(&riff_chunk(*b"00dc", jpg));
        idx1.extend_from_slice(b"00dc");
        idx1.extend_from_slice(&0x10u32.to_le_bytes()); // AVIIF_KEYFRAME
        idx1.extend_from_slice(&rel_off.to_le_bytes());
        idx1.extend_from_slice(&(jpg.len() as u32).to_le_bytes());
    }
    let movi = riff_list(*b"movi", &movi_body);
    let idx = riff_chunk(*b"idx1", &idx1);

    let total_body = hdrl.len() + movi.len() + idx.len() + 4;
    let mut out = Vec::with_capacity(total_body + 8);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(total_body as u32).to_le_bytes());
    out.extend_from_slice(b"AVI ");
    out.extend_from_slice(&hdrl);
    out.extend_from_slice(&movi);
    out.extend_from_slice(&idx);
    Ok(out)
}

fn riff_chunk(fourcc: [u8; 4], data: &[u8]) -> Vec<u8> {
    let mut c = Vec::with_capacity(8 + data.len() + 1);
    c.extend_from_slice(&fourcc);
    c.extend_from_slice(&(data.len() as u32).to_le_bytes());
    c.extend_from_slice(data);
    if data.len() % 2 == 1 {
        c.push(0);
    }
    c
}

fn riff_list(fourcc: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut c = Vec::with_capacity(12 + body.len());
    c.extend_from_slice(b"LIST");
    c.extend_from_slice(&((body.len() + 4) as u32).to_le_bytes());
    c.extend_from_slice(&fourcc);
    c.extend_from_slice(body);
    c
}

/// Pure-Rust fast-start ISOBMFF MP4/MOV muxer packing MJPEG frames (`mp4v`/`jpeg`).
fn encode_mjpeg_mp4(seq: &VideoSequence, target: Format, quality: u8) -> Result<Vec<u8>> {
    let Some(first) = seq.frames.first() else {
        return Err(Error::codec("mp4", "no video frames to encode"));
    };
    let (w, h) = first.dimensions();
    let jpegs = encode_all_jpeg_frames(&seq.frames, quality)?;
    let nframes = jpegs.len() as u32;
    let timescale = 90_000u32;
    let frame_delta = (f64::from(timescale) / seq.fps.max(1.0)).round().max(1.0) as u32;
    let total_dur = frame_delta.saturating_mul(nframes);

    // ftyp
    let brand: &[u8; 4] = match target {
        Format::Mov => b"qt  ",
        Format::M4v => b"M4V ",
        Format::ThreeGp => b"3gp4",
        _ => b"isom",
    };
    let mut ftyp_body = Vec::new();
    ftyp_body.extend_from_slice(brand);
    ftyp_body.extend_from_slice(&0x0000_0200u32.to_be_bytes());
    ftyp_body.extend_from_slice(b"isomiso2mp41qt  ");
    let ftyp = mp4_box(*b"ftyp", &ftyp_body);

    // Build mdat payload
    let mdat_payload_len: usize = jpegs.iter().map(Vec::len).sum();
    let mut mdat_body = Vec::with_capacity(mdat_payload_len);
    for jpg in &jpegs {
        mdat_body.extend_from_slice(jpg);
    }

    // Build moov with placeholder stco, then patch exact mdat payload offset
    let moov_placeholder = build_mjpeg_moov(w, h, timescale, frame_delta, total_dur, &jpegs, 0);
    let mdat_data_offset = (ftyp.len() + moov_placeholder.len() + 8) as u32;
    let moov = build_mjpeg_moov(w, h, timescale, frame_delta, total_dur, &jpegs, mdat_data_offset);
    let mdat = mp4_box(*b"mdat", &mdat_body);

    let mut out = Vec::with_capacity(ftyp.len() + moov.len() + mdat.len());
    out.extend_from_slice(&ftyp);
    out.extend_from_slice(&moov);
    out.extend_from_slice(&mdat);
    Ok(out)
}

fn mp4_box(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(8 + body.len());
    b.extend_from_slice(&((8 + body.len()) as u32).to_be_bytes());
    b.extend_from_slice(&kind);
    b.extend_from_slice(body);
    b
}

fn mp4_full_box(kind: [u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
    let mut inner = Vec::with_capacity(4 + body.len());
    inner.push(version);
    inner.push(((flags >> 16) & 0xFF) as u8);
    inner.push(((flags >> 8) & 0xFF) as u8);
    inner.push((flags & 0xFF) as u8);
    inner.extend_from_slice(body);
    mp4_box(kind, &inner)
}

fn build_mjpeg_moov(
    w: u32,
    h: u32,
    timescale: u32,
    frame_delta: u32,
    total_dur: u32,
    jpegs: &[Vec<u8>],
    mdat_data_offset: u32,
) -> Vec<u8> {
    // mvhd (version 0)
    let mut mvhd_b = Vec::with_capacity(96);
    mvhd_b.extend_from_slice(&0u32.to_be_bytes()); // creation
    mvhd_b.extend_from_slice(&0u32.to_be_bytes()); // mod
    mvhd_b.extend_from_slice(&timescale.to_be_bytes());
    mvhd_b.extend_from_slice(&total_dur.to_be_bytes());
    mvhd_b.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // rate 1.0
    mvhd_b.extend_from_slice(&0x0100u16.to_be_bytes()); // volume 1.0
    mvhd_b.extend_from_slice(&[0u8; 10]);
    // Identity matrix (36 bytes)
    for v in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        mvhd_b.extend_from_slice(&v.to_be_bytes());
    }
    mvhd_b.extend_from_slice(&[0u8; 24]);
    mvhd_b.extend_from_slice(&2u32.to_be_bytes()); // next_track_id
    let mvhd = mp4_full_box(*b"mvhd", 0, 0, &mvhd_b);

    // tkhd (version 0, flags=3 enabled+in_movie)
    let mut tkhd_b = Vec::with_capacity(80);
    tkhd_b.extend_from_slice(&0u32.to_be_bytes());
    tkhd_b.extend_from_slice(&0u32.to_be_bytes());
    tkhd_b.extend_from_slice(&1u32.to_be_bytes()); // track_id
    tkhd_b.extend_from_slice(&0u32.to_be_bytes());
    tkhd_b.extend_from_slice(&total_dur.to_be_bytes());
    tkhd_b.extend_from_slice(&[0u8; 16]);
    for v in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        tkhd_b.extend_from_slice(&v.to_be_bytes());
    }
    tkhd_b.extend_from_slice(&(w << 16).to_be_bytes());
    tkhd_b.extend_from_slice(&(h << 16).to_be_bytes());
    let tkhd = mp4_full_box(*b"tkhd", 0, 3, &tkhd_b);

    // mdhd
    let mut mdhd_b = Vec::with_capacity(20);
    mdhd_b.extend_from_slice(&0u32.to_be_bytes());
    mdhd_b.extend_from_slice(&0u32.to_be_bytes());
    mdhd_b.extend_from_slice(&timescale.to_be_bytes());
    mdhd_b.extend_from_slice(&total_dur.to_be_bytes());
    mdhd_b.extend_from_slice(&0x55C4u16.to_be_bytes()); // und
    mdhd_b.extend_from_slice(&0u16.to_be_bytes());
    let mdhd = mp4_full_box(*b"mdhd", 0, 0, &mdhd_b);

    // hdlr
    let mut hdlr_b = Vec::with_capacity(32);
    hdlr_b.extend_from_slice(&0u32.to_be_bytes());
    hdlr_b.extend_from_slice(b"vide");
    hdlr_b.extend_from_slice(&[0u8; 12]);
    hdlr_b.extend_from_slice(b"VideoHandler\0");
    let hdlr = mp4_full_box(*b"hdlr", 0, 0, &hdlr_b);

    // vmhd + dinf/dref
    let vmhd = mp4_full_box(*b"vmhd", 0, 1, &[0u8; 8]);
    let url_box = mp4_full_box(*b"url ", 0, 1, &[]);
    let mut dref_b = Vec::with_capacity(4 + url_box.len());
    dref_b.extend_from_slice(&1u32.to_be_bytes());
    dref_b.extend_from_slice(&url_box);
    let dinf = mp4_box(*b"dinf", &mp4_full_box(*b"dref", 0, 0, &dref_b));

    // stsd (jpeg visual sample entry)
    let mut entry = Vec::with_capacity(78);
    entry.extend_from_slice(&[0u8; 6]);
    entry.extend_from_slice(&1u16.to_be_bytes()); // data_ref_index
    entry.extend_from_slice(&[0u8; 16]);
    entry.extend_from_slice(&(w as u16).to_be_bytes());
    entry.extend_from_slice(&(h as u16).to_be_bytes());
    entry.extend_from_slice(&0x0048_0000u32.to_be_bytes()); // 72 dpi
    entry.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    entry.extend_from_slice(&0u32.to_be_bytes());
    entry.extend_from_slice(&1u16.to_be_bytes()); // frame_count
    entry.extend_from_slice(&[0u8; 32]); // compressorname
    entry.extend_from_slice(&0x0018u16.to_be_bytes()); // depth 24
    entry.extend_from_slice(&0xFFFFu16.to_be_bytes());
    let jpeg_entry = mp4_box(*b"jpeg", &entry);
    let mut stsd_b = Vec::with_capacity(4 + jpeg_entry.len());
    stsd_b.extend_from_slice(&1u32.to_be_bytes());
    stsd_b.extend_from_slice(&jpeg_entry);
    let stsd = mp4_full_box(*b"stsd", 0, 0, &stsd_b);

    // stts
    let mut stts_b = Vec::with_capacity(12);
    stts_b.extend_from_slice(&1u32.to_be_bytes());
    stts_b.extend_from_slice(&(jpegs.len() as u32).to_be_bytes());
    stts_b.extend_from_slice(&frame_delta.to_be_bytes());
    let stts = mp4_full_box(*b"stts", 0, 0, &stts_b);

    // stsc (1 chunk containing all frames)
    let mut stsc_b = Vec::with_capacity(16);
    stsc_b.extend_from_slice(&1u32.to_be_bytes());
    stsc_b.extend_from_slice(&1u32.to_be_bytes());
    stsc_b.extend_from_slice(&(jpegs.len() as u32).to_be_bytes());
    stsc_b.extend_from_slice(&1u32.to_be_bytes());
    let stsc = mp4_full_box(*b"stsc", 0, 0, &stsc_b);

    // stsz
    let mut stsz_b = Vec::with_capacity(8 + jpegs.len() * 4);
    stsz_b.extend_from_slice(&0u32.to_be_bytes());
    stsz_b.extend_from_slice(&(jpegs.len() as u32).to_be_bytes());
    for jpg in jpegs {
        stsz_b.extend_from_slice(&(jpg.len() as u32).to_be_bytes());
    }
    let stsz = mp4_full_box(*b"stsz", 0, 0, &stsz_b);

    // stco
    let mut stco_b = Vec::with_capacity(8);
    stco_b.extend_from_slice(&1u32.to_be_bytes());
    stco_b.extend_from_slice(&mdat_data_offset.to_be_bytes());
    let stco = mp4_full_box(*b"stco", 0, 0, &stco_b);

    let stbl = mp4_box(*b"stbl", &[stsd, stts, stsc, stsz, stco].concat());
    let minf = mp4_box(*b"minf", &[vmhd, dinf, stbl].concat());
    let mdia = mp4_box(*b"mdia", &[mdhd, hdlr, minf].concat());
    let trak = mp4_box(*b"trak", &[tkhd, mdia].concat());
    mp4_box(*b"moov", &[mvhd, trak].concat())
}
