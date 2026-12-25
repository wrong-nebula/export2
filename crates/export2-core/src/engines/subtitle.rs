//! Pure-Rust Subtitle & Timed-Text engine supporting 10 formats:
//! SRT, `WebVTT`, ASS, SSA, `YouTube` SBV, `MicroDVD` SUB, Synchronized LRC,
//! W3C/Netflix TTML, Broadcast CEA-608 SCC, and structured `SubJSON`.
//!
//! Also exports searchable HTML transcripts, clean plain-text transcripts,
//! and SVG/PNG cue timeline visualizations, plus retiming (`sub-shift`, `sub-speed`),
//! SDH/tag/overlap cleanup (`sub-clean`), broadcast line wrapping (`sub-wrap`),
//! and typography styling (`sub-style`).

#![expect(
    clippy::too_many_lines,
    reason = "self-contained parser/serializer suite across 10 timed-text formats"
)]

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::color::Rgba;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, SubtitleCuePreview, SubtitleInfo};
use crate::recipe::Operation;

const DEFAULT_SUB_FPS: f64 = 23.976;
const MAX_CUES: usize = 50_000;

/// Styling configuration applied when exporting styled subtitles (`ASS`, `SSA`, `VTT`, `TTML`, `HTML`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SubStyleConfig {
    pub(crate) font: String,
    pub(crate) font_size: u32,
    pub(crate) color: Rgba,
    pub(crate) outline_color: Rgba,
}

impl Default for SubStyleConfig {
    fn default() -> Self {
        Self {
            font: "Inter".to_owned(),
            font_size: 22,
            color: Rgba::rgb(255, 255, 255),
            outline_color: Rgba::rgb(12, 12, 16),
        }
    }
}

/// Canonical timed subtitle cue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SubCue {
    pub(crate) start_ms: u64,
    pub(crate) end_ms: u64,
    pub(crate) text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) speaker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) style: Option<String>,
}

/// Parsed subtitle document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SubtitleDoc {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) title: Option<String>,
    #[serde(default = "default_doc_fps")]
    pub(crate) fps: f64,
    #[serde(default)]
    pub(crate) styles: Vec<String>,
    #[serde(default)]
    pub(crate) style_cfg: SubStyleConfig,
    pub(crate) cues: Vec<SubCue>,
}

const fn default_doc_fps() -> f64 {
    DEFAULT_SUB_FPS
}

impl Default for SubtitleDoc {
    fn default() -> Self {
        Self {
            title: None,
            fps: DEFAULT_SUB_FPS,
            styles: vec!["Default".to_owned()],
            style_cfg: SubStyleConfig::default(),
            cues: Vec::new(),
        }
    }
}

/// Parses subtitle bytes in any of the 10 supported formats.
pub(crate) fn parse_subtitle(format: Format, bytes: &[u8]) -> Result<SubtitleDoc> {
    let raw = String::from_utf8_lossy(bytes);
    let text = raw.trim_start_matches('\u{feff}');
    let mut doc = match format {
        Format::Srt => parse_srt(text),
        Format::Vtt => parse_vtt(text),
        Format::Ass | Format::Ssa => parse_ass_ssa(text),
        Format::Sbv => parse_sbv(text),
        Format::Sub => parse_microdvd(text),
        Format::Lrc => parse_lrc(text),
        Format::Ttml => parse_ttml(text),
        Format::Scc => parse_scc(text),
        Format::SubJson => parse_subjson(text)?,
        _ => {
            return Err(Error::codec(
                "subtitle",
                format!("unsupported subtitle format `{format}`"),
            ));
        }
    };
    if doc.cues.len() > MAX_CUES {
        doc.cues.truncate(MAX_CUES);
    }
    Ok(doc)
}

/// Auto-parses raw subtitle text (used by `video-burn-subtitles` when given inline SRT/VTT/ASS).
pub(crate) fn parse_subtitle_auto(text: &str) -> SubtitleDoc {
    let fmt = Format::sniff_bytes(text.as_bytes())
        .filter(|f| f.is_subtitle())
        .unwrap_or(Format::Srt);
    parse_subtitle(fmt, text.as_bytes()).unwrap_or_default()
}

/// Inspects any subtitle file and returns rich cue, timing, overlap, and styling metrics.
pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_subtitle(format, bytes)?;
    let duration_secs = doc
        .cues
        .iter()
        .map(|c| c.end_ms)
        .max()
        .unwrap_or(0) as f64
        / 1000.0;
    let mut line_count = 0usize;
    let mut max_line_chars = 0usize;
    let mut overlapping_cues = 0usize;
    let mut has_styling = false;
    let mut prev_end = 0u64;

    for (idx, cue) in doc.cues.iter().enumerate() {
        if idx > 0 && cue.start_ms < prev_end {
            overlapping_cues += 1;
        }
        prev_end = prev_end.max(cue.end_ms);
        if cue.text.contains("{\\")
            || cue.text.contains("<i>")
            || cue.text.contains("<b>")
            || cue.text.contains("<c.")
            || cue.text.contains("<font")
        {
            has_styling = true;
        }
        for line in cue.text.lines() {
            line_count += 1;
            let len = strip_inline_tags(line).chars().count();
            if len > max_line_chars {
                max_line_chars = len;
            }
        }
    }

    let preview_cues = doc
        .cues
        .iter()
        .take(8)
        .map(|c| SubtitleCuePreview {
            start_ms: c.start_ms,
            end_ms: c.end_ms,
            text: c.text.clone(),
        })
        .collect();

    let mut info = AssetInspection::new(format, bytes.len());
    info.kind = MediaKind::Subtitle;
    info.colors = vec![
        doc.style_cfg.color.to_hex(),
        doc.style_cfg.outline_color.to_hex(),
    ];
    info.subtitle = Some(SubtitleInfo {
        cue_count: doc.cues.len(),
        duration_secs,
        line_count,
        max_line_chars,
        overlapping_cues,
        has_styling,
        styles: doc.styles,
        preview_cues,
    });
    Ok(info)
}

/// Applies subtitle operations and encodes to any subtitle, transcript, HTML, SVG, or PNG target.
pub(crate) fn process(
    source: Format,
    bytes: &[u8],
    target: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_subtitle(source, bytes)?;
    let mut log = Vec::new();

    for op in ops {
        match op {
            Operation::SubShift { offset_ms } => {
                for cue in &mut doc.cues {
                    let s = (i128::from(cue.start_ms) + i128::from(*offset_ms))
                        .clamp(0, i128::from(MAX_SUB_MS)) as u64;
                    let e = (i128::from(cue.end_ms) + i128::from(*offset_ms))
                        .clamp(i128::from(s), i128::from(MAX_SUB_MS)) as u64;
                    cue.start_ms = s;
                    cue.end_ms = e;
                }
                log.push(format!("shift subtitles by {offset_ms:+}ms"));
            }
            Operation::SubSpeed { factor } => {
                let raw = if factor.is_finite() {
                    factor.clamp(0.1, 10.0)
                } else {
                    1.0
                };
                let f = f64::from(raw);
                for cue in &mut doc.cues {
                    cue.start_ms = ((cue.start_ms as f64) / f)
                        .round()
                        .clamp(0.0, MAX_SUB_MS as f64) as u64;
                    cue.end_ms = ((cue.end_ms as f64) / f)
                        .round()
                        .clamp(cue.start_ms as f64, MAX_SUB_MS as f64)
                        as u64;
                }
                log.push(format!("scale subtitle timing speed x{f:.4}"));
            }
            Operation::SubClean {
                strip_sdh,
                fix_overlaps,
                strip_formatting,
            } => {
                let before_count = doc.cues.len();
                let mut fixed_overlaps = 0usize;
                for cue in &mut doc.cues {
                    if *strip_formatting {
                        cue.text = strip_inline_tags(&cue.text);
                    }
                    if *strip_sdh {
                        cue.text = strip_sdh_annotations(&cue.text);
                    }
                    cue.text = cue
                        .text
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n");
                }
                doc.cues.retain(|c| !c.text.trim().is_empty());
                doc.cues.sort_by_key(|c| (c.start_ms, c.end_ms));
                if *fix_overlaps && doc.cues.len() > 1 {
                    for i in 0..doc.cues.len() - 1 {
                        let next_start = doc.cues[i + 1].start_ms;
                        if doc.cues[i].end_ms > next_start {
                            doc.cues[i].end_ms = next_start.max(doc.cues[i].start_ms);
                            fixed_overlaps += 1;
                        }
                    }
                }
                let removed = before_count.saturating_sub(doc.cues.len());
                log.push(format!(
                    "clean subtitles (removed {removed} empty/SDH cues, fixed {fixed_overlaps} overlaps)"
                ));
            }
            Operation::SubWrap { max_chars } => {
                let limit = (*max_chars).clamp(12, 200);
                for cue in &mut doc.cues {
                    cue.text = wrap_subtitle_text(&cue.text, limit);
                }
                log.push(format!("wrap subtitle lines to {limit} chars"));
            }
            Operation::SubStyle {
                font,
                font_size,
                color,
                outline_color,
            } => {
                if let Some(f) = font {
                    doc.style_cfg.font.clone_from(f);
                }
                if let Some(sz) = font_size {
                    doc.style_cfg.font_size = (*sz).clamp(8, 120);
                }
                if let Some(c) = color {
                    doc.style_cfg.color = *c;
                }
                if let Some(oc) = outline_color {
                    doc.style_cfg.outline_color = *oc;
                }
                log.push(format!(
                    "style subtitles ({} {}px {})",
                    doc.style_cfg.font,
                    doc.style_cfg.font_size,
                    doc.style_cfg.color.to_hex()
                ));
            }
            Operation::StripMetadata => {
                doc.title = None;
                for cue in &mut doc.cues {
                    cue.speaker = None;
                }
                log.push("strip subtitle metadata & speaker tags".to_owned());
            }
            Operation::Optimize => {
                doc.cues.retain(|c| !c.text.trim().is_empty());
                doc.cues.sort_by_key(|c| (c.start_ms, c.end_ms));
                log.push("optimize & sort subtitle cues".to_owned());
            }
            _ => {}
        }
    }

    let out = match target {
        Format::Srt => encode_srt(&doc).into_bytes(),
        Format::Vtt => encode_vtt(&doc).into_bytes(),
        Format::Ass => encode_ass(&doc).into_bytes(),
        Format::Ssa => encode_ssa(&doc).into_bytes(),
        Format::Sbv => encode_sbv(&doc).into_bytes(),
        Format::Sub => encode_microdvd(&doc).into_bytes(),
        Format::Lrc => encode_lrc(&doc).into_bytes(),
        Format::Ttml => encode_ttml(&doc).into_bytes(),
        Format::Scc => encode_scc(&doc).into_bytes(),
        Format::SubJson => serde_json::to_vec_pretty(&doc)
            .map_err(|e| Error::codec("subjson", e.to_string()))?,
        Format::Html => encode_transcript_html(&doc).into_bytes(),
        Format::Ascii => encode_plain_transcript(&doc).into_bytes(),
        Format::Svg => encode_timeline_svg(&doc).into_bytes(),
        Format::Png => {
            let svg = encode_timeline_svg(&doc);
            let (png, _) = crate::engines::svg::process(
                svg.as_bytes(),
                Format::Png,
                &[],
                quality,
            )?;
            png
        }
        other => {
            return Err(Error::UnsupportedConversion {
                from: source.to_string(),
                to: other.to_string(),
            });
        }
    };

    if target != source {
        log.push(format!(
            "convert {source} -> {target} ({} cues)",
            doc.cues.len()
        ));
    }
    Ok((out, log))
}

// ============================================================================
// Parsers
// ============================================================================

const MAX_SUB_MS: u64 = 359_999_999; // 99:59:59.999

fn parse_timestamp_ms(raw: &str) -> Option<u64> {
    let s = raw.trim().replace(',', ".");
    if let Some(ms_str) = s.strip_suffix("ms") {
        let val: f64 = ms_str.trim().parse().ok()?;
        if !val.is_finite() || val < 0.0 {
            return None;
        }
        return Some((val.round() as u64).min(MAX_SUB_MS));
    }
    let parts: Vec<&str> = s.split(':').collect();
    let total = match parts.as_slice() {
        [hh, mm, ss_ms] => {
            let h: u64 = hh.trim().parse().ok()?;
            let m: u64 = mm.trim().parse().ok()?;
            let (sec, ms) = parse_sec_frac(ss_ms)?;
            h.saturating_mul(3_600_000)
                .saturating_add(m.saturating_mul(60_000))
                .saturating_add(sec.saturating_mul(1000))
                .saturating_add(ms)
        }
        [mm, ss_ms] => {
            let m: u64 = mm.trim().parse().ok()?;
            let (sec, ms) = parse_sec_frac(ss_ms)?;
            m.saturating_mul(60_000)
                .saturating_add(sec.saturating_mul(1000))
                .saturating_add(ms)
        }
        [ss_ms] => {
            let clean = ss_ms.trim_end_matches('s');
            let (sec, ms) = parse_sec_frac(clean)?;
            sec.saturating_mul(1000).saturating_add(ms)
        }
        _ => return None,
    };
    Some(total.min(MAX_SUB_MS))
}

fn parse_sec_frac(s: &str) -> Option<(u64, u64)> {
    let trimmed = s.trim();
    if let Some((sec_s, frac_s)) = trimmed.split_once('.') {
        let sec: u64 = sec_s.parse().ok()?;
        let digits: String = frac_s.chars().take_while(char::is_ascii_digit).collect();
        let ms = match digits.len() {
            0 => 0,
            1 => digits.parse::<u64>().ok()? * 100,
            2 => digits.parse::<u64>().ok()? * 10,
            _ => digits[..3].parse::<u64>().ok()?,
        };
        Some((sec, ms))
    } else {
        let sec: u64 = trimmed.parse().ok()?;
        Some((sec, 0))
    }
}

fn parse_srt(text: &str) -> SubtitleDoc {
    let mut doc = SubtitleDoc::default();
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block.lines().map(str::trim_end).collect();
        let Some(arrow_idx) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let timing = lines[arrow_idx];
        let Some((left, right)) = timing.split_once("-->") else {
            continue;
        };
        let right_ts = right.split_whitespace().next().unwrap_or_default();
        let (Some(start_ms), Some(end_ms)) =
            (parse_timestamp_ms(left), parse_timestamp_ms(right_ts))
        else {
            continue;
        };
        let body = lines[arrow_idx + 1..].join("\n").trim().to_owned();
        if !body.is_empty() {
            doc.cues.push(SubCue {
                start_ms,
                end_ms: end_ms.max(start_ms),
                text: body,
                speaker: None,
                style: None,
            });
        }
    }
    doc
}

fn parse_vtt(text: &str) -> SubtitleDoc {
    let mut doc = SubtitleDoc::default();
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    for block in normalized.split("\n\n") {
        let trimmed = block.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("WEBVTT")
            || trimmed.starts_with("NOTE")
            || trimmed.starts_with("STYLE")
            || trimmed.starts_with("REGION")
        {
            continue;
        }
        let lines: Vec<&str> = block.lines().collect();
        let Some(arrow_idx) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let Some((left, right)) = lines[arrow_idx].split_once("-->") else {
            continue;
        };
        let right_ts = right.split_whitespace().next().unwrap_or_default();
        let (Some(start_ms), Some(end_ms)) =
            (parse_timestamp_ms(left), parse_timestamp_ms(right_ts))
        else {
            continue;
        };
        let body = lines[arrow_idx + 1..].join("\n").trim().to_owned();
        if !body.is_empty() {
            let (speaker, cleaned) = extract_vtt_voice(&body);
            doc.cues.push(SubCue {
                start_ms,
                end_ms: end_ms.max(start_ms),
                text: cleaned,
                speaker,
                style: None,
            });
        }
    }
    doc
}

fn extract_vtt_voice(body: &str) -> (Option<String>, String) {
    if let Some(rest) = body.strip_prefix("<v ")
        && let Some((speaker, after)) = rest.split_once('>')
    {
        let text = after.trim_end_matches("</v>").trim().to_owned();
        return (Some(speaker.trim().to_owned()), text);
    }
    (None, body.to_owned())
}

fn parse_ass_ssa(text: &str) -> SubtitleDoc {
    let mut doc = SubtitleDoc::default();
    doc.styles.clear();
    let mut section = "";
    let mut start_col = 1usize;
    let mut end_col = 2usize;
    let mut style_col = 3usize;
    let mut name_col = 4usize;
    let mut text_col = 9usize;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line;
            continue;
        }
        if section.eq_ignore_ascii_case("[Script Info]") {
            if let Some(title) = line.strip_prefix("Title:") {
                let t = title.trim();
                if !t.is_empty() {
                    doc.title = Some(t.to_owned());
                }
            }
        } else if section.eq_ignore_ascii_case("[V4+ Styles]")
            || section.eq_ignore_ascii_case("[V4 Styles]")
        {
            if let Some(rest) = line.strip_prefix("Style:") {
                let fields: Vec<&str> = rest.split(',').map(str::trim).collect();
                if let Some(&name) = fields.first()
                    && !name.is_empty()
                {
                    doc.styles.push(name.to_owned());
                }
                if fields.len() >= 6 && doc.styles.len() == 1 {
                    if !fields[1].is_empty() {
                        fields[1].clone_into(&mut doc.style_cfg.font);
                    }
                    if let Ok(sz) = fields[2].parse::<u32>() {
                        doc.style_cfg.font_size = sz.clamp(8, 120);
                    }
                    if let Some(c) = parse_ass_color(fields[3]) {
                        doc.style_cfg.color = c;
                    }
                    if let Some(oc) = parse_ass_color(fields[5]) {
                        doc.style_cfg.outline_color = oc;
                    }
                }
            }
        } else if section.eq_ignore_ascii_case("[Events]") {
            if let Some(fmt_rest) = line.strip_prefix("Format:") {
                for (idx, col) in fmt_rest.split(',').map(str::trim).enumerate() {
                    match col.to_ascii_lowercase().as_str() {
                        "start" => start_col = idx,
                        "end" => end_col = idx,
                        "style" => style_col = idx,
                        "name" | "actor" => name_col = idx,
                        "text" => text_col = idx,
                        _ => {}
                    }
                }
            } else if let Some(dlg) = line.strip_prefix("Dialogue:") {
                let fields: Vec<&str> = dlg.splitn(text_col + 1, ',').collect();
                if fields.len() <= text_col {
                    continue;
                }
                let (Some(start_ms), Some(end_ms)) = (
                    parse_timestamp_ms(fields[start_col]),
                    parse_timestamp_ms(fields[end_col]),
                ) else {
                    continue;
                };
                let style = fields
                    .get(style_col)
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty());
                let speaker = fields
                    .get(name_col)
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty());
                let text = fields[text_col]
                    .trim()
                    .replace("\\N", "\n")
                    .replace("\\n", "\n")
                    .replace("\\h", " ");
                if !text.is_empty() {
                    doc.cues.push(SubCue {
                        start_ms,
                        end_ms: end_ms.max(start_ms),
                        text,
                        speaker,
                        style,
                    });
                }
            }
        }
    }
    if doc.styles.is_empty() {
        doc.styles.push("Default".to_owned());
    }
    doc
}

fn parse_ass_color(raw: &str) -> Option<Rgba> {
    let hex = raw.trim().trim_start_matches("&H").trim_start_matches("&h");
    let val = u32::from_str_radix(hex, 16).ok()?;
    let r = (val & 0xFF) as u8;
    let g = ((val >> 8) & 0xFF) as u8;
    let b = ((val >> 16) & 0xFF) as u8;
    Some(Rgba::rgb(r, g, b))
}

fn parse_sbv(text: &str) -> SubtitleDoc {
    let mut doc = SubtitleDoc::default();
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block.lines().collect();
        let Some((&first, rest)) = lines.split_first() else {
            continue;
        };
        let Some((a, b)) = first.trim().split_once(',') else {
            continue;
        };
        let (Some(start_ms), Some(end_ms)) = (parse_timestamp_ms(a), parse_timestamp_ms(b)) else {
            continue;
        };
        let body = rest.join("\n").trim().to_owned();
        if !body.is_empty() {
            doc.cues.push(SubCue {
                start_ms,
                end_ms: end_ms.max(start_ms),
                text: body,
                speaker: None,
                style: None,
            });
        }
    }
    doc
}

fn parse_microdvd(text: &str) -> SubtitleDoc {
    let mut doc = SubtitleDoc::default();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        let Some(rest) = line.strip_prefix('{') else {
            continue;
        };
        let Some((s_str, after_s)) = rest.split_once("}{") else {
            continue;
        };
        let Some((e_str, body)) = after_s.split_once('}') else {
            continue;
        };
        let (Ok(sf), Ok(ef)) = (s_str.parse::<u64>(), e_str.parse::<u64>()) else {
            continue;
        };
        if sf == 1
            && ef == 1
            && let Ok(fps) = body.trim().parse::<f64>()
            && fps.is_finite()
            && (1.0..=240.0).contains(&fps)
        {
            doc.fps = fps;
            continue;
        }
        let start_ms = (((sf as f64 / doc.fps) * 1000.0).round() as u64).min(MAX_SUB_MS);
        let end_ms = (((ef as f64 / doc.fps) * 1000.0).round() as u64).min(MAX_SUB_MS);
        let text = body.replace('|', "\n").trim().to_owned();
        if !text.is_empty() {
            doc.cues.push(SubCue {
                start_ms,
                end_ms: end_ms.max(start_ms),
                text,
                speaker: None,
                style: None,
            });
        }
    }
    doc
}

fn parse_lrc(text: &str) -> SubtitleDoc {
    let mut doc = SubtitleDoc::default();
    let mut timed: Vec<(u64, String)> = Vec::new();
    for raw_line in text.lines() {
        let mut line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("[ti:").and_then(|s| s.strip_suffix(']')) {
            doc.title = Some(rest.trim().to_owned());
            continue;
        }
        let mut stamps = Vec::new();
        while let Some(after_open) = line.strip_prefix('[') {
            let Some((tag, rest)) = after_open.split_once(']') else {
                break;
            };
            if let Some(ms) = parse_timestamp_ms(tag) {
                stamps.push(ms);
                line = rest;
            } else {
                break;
            }
        }
        let lyric = line.trim();
        if !stamps.is_empty() && !lyric.is_empty() {
            for ts in stamps {
                timed.push((ts, lyric.to_owned()));
            }
        }
    }
    timed.sort_by_key(|(ts, _)| *ts);
    for (idx, (start_ms, body)) in timed.iter().enumerate() {
        let end_ms = timed.get(idx + 1).map_or_else(
            || start_ms.saturating_add(3000).min(MAX_SUB_MS),
            |(next_s, _)| (*next_s).max(*start_ms),
        );
        doc.cues.push(SubCue {
            start_ms: *start_ms,
            end_ms,
            text: body.clone(),
            speaker: None,
            style: None,
        });
    }
    doc
}

fn parse_ttml(text: &str) -> SubtitleDoc {
    let mut doc = SubtitleDoc::default();
    let mut rest = text;
    while let Some(pos) = rest.find("<p").and_then(|idx| {
        let next = rest.as_bytes().get(idx + 2).copied()?;
        if next.is_ascii_whitespace() {
            Some(idx)
        } else {
            None
        }
    }) {
        rest = &rest[pos + 3..];
        let Some(gt) = rest.find('>') else {
            break;
        };
        let attrs = &rest[..gt];
        rest = &rest[gt + 1..];
        let Some(end_p) = rest.find("</p>") else {
            break;
        };
        let inner = &rest[..end_p];
        rest = &rest[end_p + 4..];

        let begin = extract_xml_attr(attrs, "begin").and_then(|v| parse_timestamp_ms(&v));
        let end = extract_xml_attr(attrs, "end").and_then(|v| parse_timestamp_ms(&v));
        let dur = extract_xml_attr(attrs, "dur").and_then(|v| parse_timestamp_ms(&v));
        let Some(start_ms) = begin else {
            continue;
        };
        let end_ms = end
            .or_else(|| dur.map(|d| start_ms.saturating_add(d).min(MAX_SUB_MS)))
            .unwrap_or_else(|| start_ms.saturating_add(2500).min(MAX_SUB_MS));
        let stripped = strip_inline_tags(
            &inner
                .replace("<br/>", "\n")
                .replace("<br />", "\n")
                .replace("<br>", "\n"),
        );
        let cleaned = decode_xml_entities(&stripped).trim().to_owned();
        if !cleaned.is_empty() {
            doc.cues.push(SubCue {
                start_ms,
                end_ms: end_ms.max(start_ms),
                text: cleaned,
                speaker: None,
                style: None,
            });
        }
    }
    doc
}

fn extract_xml_attr(attrs: &str, name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let pat = format!("{name}={quote}");
        if let Some(pos) = attrs.find(&pat) {
            let start = pos + pat.len();
            if let Some(end) = attrs[start..].find(quote) {
                return Some(attrs[start..start + end].to_owned());
            }
        }
    }
    None
}

fn parse_scc(text: &str) -> SubtitleDoc {
    let mut doc = SubtitleDoc::default();
    let mut raw_cues: Vec<(u64, String)> = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("Scenarist_SCC") {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(tc) = parts.next() else {
            continue;
        };
        let Some(ms) = parse_smpte_tc_ms(tc) else {
            continue;
        };
        let mut buf = String::new();
        for hex_word in parts {
            let Ok(word) = u16::from_str_radix(hex_word, 16) else {
                continue;
            };
            let hi = ((word >> 8) as u8) & 0x7F;
            let lo = (word as u8) & 0x7F;
            // Control codes start with 0x10..=0x1F; printable CEA-608 ASCII is 0x20..=0x7E.
            if (0x20..=0x7E).contains(&hi) {
                buf.push(hi as char);
            }
            if (0x20..=0x7E).contains(&lo) {
                buf.push(lo as char);
            }
        }
        let cleaned = buf.trim().to_owned();
        if !cleaned.is_empty() {
            raw_cues.push((ms, cleaned));
        }
    }
    for (idx, (start_ms, text)) in raw_cues.iter().enumerate() {
        let end_ms = raw_cues.get(idx + 1).map_or_else(
            || start_ms.saturating_add(3000).min(MAX_SUB_MS),
            |(ns, _)| (*ns).max(*start_ms),
        );
        doc.cues.push(SubCue {
            start_ms: *start_ms,
            end_ms,
            text: text.clone(),
            speaker: None,
            style: None,
        });
    }
    doc
}

fn parse_smpte_tc_ms(tc: &str) -> Option<u64> {
    let normalized = tc.replace(';', ":");
    let parts: Vec<&str> = normalized.split(':').collect();
    if parts.len() != 4 {
        return None;
    }
    let h: u64 = parts[0].parse().ok()?;
    let m: u64 = parts[1].parse().ok()?;
    let s: u64 = parts[2].parse().ok()?;
    let f: u64 = parts[3].parse().ok()?;
    let frame_ms = (((f.min(60) as f64) / 29.97) * 1000.0).round() as u64;
    let total = h
        .saturating_mul(3_600_000)
        .saturating_add(m.saturating_mul(60_000))
        .saturating_add(s.saturating_mul(1000))
        .saturating_add(frame_ms);
    Some(total.min(MAX_SUB_MS))
}

fn parse_subjson(text: &str) -> Result<SubtitleDoc> {
    serde_json::from_str::<SubtitleDoc>(text).map_err(|e| Error::codec("subjson", e.to_string()))
}

// ============================================================================
// Encoders
// ============================================================================

fn fmt_hms_ms(ms: u64, sep: char) -> String {
    let total_s = ms / 1000;
    let rem_ms = ms % 1000;
    let h = total_s / 3600;
    let m = (total_s % 3600) / 60;
    let s = total_s % 60;
    format!("{h:02}:{m:02}:{s:02}{sep}{rem_ms:03}")
}

fn fmt_ass_ts(ms: u64) -> String {
    let centis = ms / 10;
    let cs = centis % 100;
    let secs = centis / 100;
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{h}:{m:02}:{s:02}.{cs:02}")
}

fn sanitize_block_cue_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn sanitize_ass_field(s: &str) -> String {
    s.replace(['\r', '\n', ','], " ").trim().to_owned()
}

pub(crate) fn encode_srt(doc: &SubtitleDoc) -> String {
    let mut out = String::new();
    for (idx, cue) in doc.cues.iter().enumerate() {
        let _ = writeln!(
            out,
            "{}\n{} --> {}\n{}\n",
            idx + 1,
            fmt_hms_ms(cue.start_ms, ','),
            fmt_hms_ms(cue.end_ms, ','),
            sanitize_block_cue_text(&cue.text)
        );
    }
    out
}

fn encode_vtt(doc: &SubtitleDoc) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for cue in &doc.cues {
        let _ = writeln!(
            out,
            "{} --> {}",
            fmt_hms_ms(cue.start_ms, '.'),
            fmt_hms_ms(cue.end_ms, '.')
        );
        let body = sanitize_block_cue_text(&cue.text);
        if let Some(speaker) = &cue.speaker {
            let safe_speaker = speaker.replace(['\r', '\n', '>'], " ");
            let _ = writeln!(out, "<v {}>{body}</v>\n", safe_speaker.trim());
        } else {
            let _ = writeln!(out, "{body}\n");
        }
    }
    out
}

fn rgba_to_ass_bgr(c: Rgba) -> String {
    format!("&H00{:02X}{:02X}{:02X}", c.b, c.g, c.r)
}

fn encode_ass(doc: &SubtitleDoc) -> String {
    let title = sanitize_ass_field(doc.title.as_deref().unwrap_or("Export2 Subtitles"));
    let font = sanitize_ass_field(&doc.style_cfg.font);
    let primary = rgba_to_ass_bgr(doc.style_cfg.color);
    let outline = rgba_to_ass_bgr(doc.style_cfg.outline_color);
    let mut out = format!(
        "[Script Info]\nTitle: {title}\nScriptType: v4.00+\nWrapStyle: 0\nPlayResX: 1920\nPlayResY: 1080\n\n\
         [V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Default,{font},{},{primary},&H000000FF,{outline},&H80000000,0,0,0,0,100,100,0,0,1,2,1,2,40,40,36,1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
        doc.style_cfg.font_size * 2,
    );
    for cue in &doc.cues {
        let style = sanitize_ass_field(cue.style.as_deref().unwrap_or("Default"));
        let speaker = sanitize_ass_field(cue.speaker.as_deref().unwrap_or(""));
        let body = cue
            .text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\n', "\\N");
        let _ = writeln!(
            out,
            "Dialogue: 0,{},{},{style},{speaker},0,0,0,,{body}",
            fmt_ass_ts(cue.start_ms),
            fmt_ass_ts(cue.end_ms),
        );
    }
    out
}

fn encode_ssa(doc: &SubtitleDoc) -> String {
    let title = sanitize_ass_field(doc.title.as_deref().unwrap_or("Export2 Subtitles"));
    let font = sanitize_ass_field(&doc.style_cfg.font);
    let primary = u32::from(doc.style_cfg.color.r)
        | (u32::from(doc.style_cfg.color.g) << 8)
        | (u32::from(doc.style_cfg.color.b) << 16);
    let outline = u32::from(doc.style_cfg.outline_color.r)
        | (u32::from(doc.style_cfg.outline_color.g) << 8)
        | (u32::from(doc.style_cfg.outline_color.b) << 16);
    let mut out = format!(
        "[Script Info]\nTitle: {title}\nScriptType: v4.00\nPlayResX: 1920\nPlayResY: 1080\n\n\
         [V4 Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, TertiaryColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, AlphaLevel, Encoding\n\
         Style: Default,{font},{},{primary},65535,{outline},0,0,0,1,2,1,2,40,40,36,0,1\n\n\
         [Events]\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
        doc.style_cfg.font_size * 2,
    );
    for cue in &doc.cues {
        let style = sanitize_ass_field(cue.style.as_deref().unwrap_or("Default"));
        let speaker = sanitize_ass_field(cue.speaker.as_deref().unwrap_or(""));
        let body = cue
            .text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\n', "\\N");
        let _ = writeln!(
            out,
            "Dialogue: Marked=0,{},{},{style},{speaker},0000,0000,0000,,{body}",
            fmt_ass_ts(cue.start_ms),
            fmt_ass_ts(cue.end_ms),
        );
    }
    out
}

fn encode_sbv(doc: &SubtitleDoc) -> String {
    let mut out = String::new();
    for cue in &doc.cues {
        let s = fmt_hms_ms(cue.start_ms, '.');
        let e = fmt_hms_ms(cue.end_ms, '.');
        let _ = writeln!(
            out,
            "{},{}\n{}\n",
            s.strip_prefix('0').unwrap_or(&s),
            e.strip_prefix('0').unwrap_or(&e),
            sanitize_block_cue_text(&cue.text)
        );
    }
    out
}

fn encode_microdvd(doc: &SubtitleDoc) -> String {
    let fps = if doc.fps.is_finite() && doc.fps > 1.0 {
        doc.fps
    } else {
        DEFAULT_SUB_FPS
    };
    let mut out = format!("{{1}}{{1}}{fps:.3}\n");
    for cue in &doc.cues {
        let sf = ((cue.start_ms as f64 / 1000.0) * fps).round() as u64;
        let ef = ((cue.end_ms as f64 / 1000.0) * fps).round().max((sf + 1) as f64) as u64;
        let _ = writeln!(out, "{{{sf}}}{{{ef}}}{}", cue.text.replace('\n', "|"));
    }
    out
}

fn encode_lrc(doc: &SubtitleDoc) -> String {
    let mut out = String::new();
    if let Some(title) = &doc.title {
        let _ = writeln!(out, "[ti:{title}]");
    }
    for cue in &doc.cues {
        let centis = cue.start_ms / 10;
        let cs = centis % 100;
        let secs = centis / 100;
        let m = secs / 60;
        let s = secs % 60;
        let _ = writeln!(out, "[{m:02}:{s:02}.{cs:02}]{}", cue.text.replace('\n', " "));
    }
    out
}

fn encode_ttml(doc: &SubtitleDoc) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:tts=\"http://www.w3.org/ns/ttml#styling\" xml:lang=\"en\">\n\
         <head><styling><style xml:id=\"s1\" tts:fontFamily=\"{}\" tts:fontSize=\"{}px\" tts:color=\"{}\"/></styling></head>\n\
         <body><div style=\"s1\">\n",
        escape_xml(&doc.style_cfg.font),
        doc.style_cfg.font_size,
        doc.style_cfg.color.to_hex()
    );
    for cue in &doc.cues {
        let escaped = escape_xml(&cue.text).replace('\n', "<br/>");
        let _ = writeln!(
            out,
            "  <p begin=\"{}\" end=\"{}\">{}</p>",
            fmt_hms_ms(cue.start_ms, '.'),
            fmt_hms_ms(cue.end_ms, '.'),
            escaped
        );
    }
    out.push_str("</div></body>\n</tt>\n");
    out
}

fn odd_parity(byte: u8) -> u8 {
    let b = byte & 0x7F;
    if b.count_ones() % 2 == 0 {
        b | 0x80
    } else {
        b
    }
}

fn encode_scc(doc: &SubtitleDoc) -> String {
    let mut out = String::from("Scenarist_SCC V1.0\n\n");
    for cue in &doc.cues {
        let total_s = cue.start_ms / 1000;
        let h = total_s / 3600;
        let m = (total_s % 3600) / 60;
        let s = total_s % 60;
        let f = ((((cue.start_ms % 1000) as f64 / 1000.0) * 29.97).round() as u64).min(29);
        let _ = write!(out, "{h:02}:{m:02}:{s:02}:{f:02}\t9420 9420");
        let clean = strip_inline_tags(&cue.text)
            .replace('\n', " ")
            .replace(['\u{2018}', '\u{2019}'], "'")
            .replace(['\u{201C}', '\u{201D}'], "\"")
            .replace('\u{2026}', "...")
            .replace(['\u{2013}', '\u{2014}'], "-")
            .replace('\u{00B2}', "2");
        let bytes: Vec<u8> = clean
            .bytes()
            .filter(|b| (0x20..=0x7E).contains(b))
            .take(64)
            .collect();
        for pair in bytes.chunks(2) {
            let b0 = odd_parity(pair[0]);
            let b1 = odd_parity(pair.get(1).copied().unwrap_or(0x80));
            let _ = write!(out, " {b0:02x}{b1:02x}");
        }
        out.push_str(" 942f 942f\n\n");
    }
    out
}

fn encode_plain_transcript(doc: &SubtitleDoc) -> String {
    let mut out = String::new();
    for cue in &doc.cues {
        let clean = strip_inline_tags(&cue.text);
        if let Some(speaker) = &cue.speaker {
            let _ = writeln!(out, "[{}] {speaker}: {clean}", fmt_hms_ms(cue.start_ms, '.'));
        } else {
            let _ = writeln!(out, "[{}] {clean}", fmt_hms_ms(cue.start_ms, '.'));
        }
    }
    out
}

fn encode_transcript_html(doc: &SubtitleDoc) -> String {
    let title = escape_xml(doc.title.as_deref().unwrap_or("Export2 Transcript"));
    let mut rows = String::new();
    for (idx, cue) in doc.cues.iter().enumerate() {
        let ts = fmt_hms_ms(cue.start_ms, '.');
        let end_ts = fmt_hms_ms(cue.end_ms, '.');
        let text = escape_xml(&strip_inline_tags(&cue.text)).replace('\n', "<br/>");
        let _ = writeln!(
            rows,
            "<div class=\"cue\"><span class=\"idx\">{}</span><span class=\"ts\">{ts} - {end_ts}</span><div class=\"txt\">{text}</div></div>",
            idx + 1
        );
    }
    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"/><title>{title}</title>\
         <style>body{{font:14px/1.6 system-ui,-apple-system,sans-serif;background:#0a0a0c;color:#f4f4f5;max-width:860px;margin:40px auto;padding:0 24px}}\
         h1{{font-size:20px;margin-bottom:16px}}.cue{{display:grid;grid-template-columns:40px 190px 1fr;gap:12px;padding:10px 0;border-bottom:1px solid #1f2026}}\
         .idx{{color:#71717a;font-variant-numeric:tabular-nums}}.ts{{color:#a1a1aa;font-family:ui-monospace,monospace;font-size:12px}}.txt{{color:#fafafa}}</style></head>\
         <body><h1>{title} ({} cues)</h1>{rows}</body></html>",
        doc.cues.len()
    )
}

fn encode_timeline_svg(doc: &SubtitleDoc) -> String {
    let w = 960.0f64;
    let pad = 40.0f64;
    let max_ms = doc.cues.iter().map(|c| c.end_ms).max().unwrap_or(1000).max(1000) as f64;
    let mut rects = String::new();
    for (i, cue) in doc.cues.iter().enumerate() {
        let x = pad + (cue.start_ms as f64 / max_ms) * (w - pad * 2.0);
        let cw = (((cue.end_ms.saturating_sub(cue.start_ms)) as f64 / max_ms) * (w - pad * 2.0)).max(3.0);
        let lane = (i % 4) as f64;
        let y = 52.0 + lane * 38.0;
        let _ = writeln!(
            rects,
            "  <rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{cw:.1}\" height=\"24\" rx=\"4\" fill=\"{}\" opacity=\"0.88\"/>",
            doc.style_cfg.color.to_hex()
        );
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"960\" height=\"240\" viewBox=\"0 0 960 240\">\n\
         <rect width=\"960\" height=\"240\" fill=\"#0b0c10\"/>\n\
         <line x1=\"40\" y1=\"210\" x2=\"920\" y2=\"210\" stroke=\"#27272a\" stroke-width=\"1\"/>\n\
         {rects}</svg>\n"
    )
}

// ============================================================================
// Text Cleaning & Broadcast Wrapping Utilities
// ============================================================================

pub(crate) fn strip_inline_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_angle = false;
    let mut in_ass_brace = false;
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '{' && chars.get(i + 1) == Some(&'\\') {
            in_ass_brace = true;
            i += 2;
            continue;
        }
        if in_ass_brace {
            if chars[i] == '}' {
                in_ass_brace = false;
            }
            i += 1;
            continue;
        }
        if chars[i] == '<' {
            in_angle = true;
            i += 1;
            continue;
        }
        if in_angle {
            if chars[i] == '>' {
                in_angle = false;
            }
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn strip_sdh_annotations(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut bracket_depth = 0usize;
    let mut paren_depth = 0usize;
    for ch in s.chars() {
        match ch {
            '[' => bracket_depth += 1,
            ']' if bracket_depth > 0 => bracket_depth -= 1,
            '(' => paren_depth += 1,
            ')' if paren_depth > 0 => paren_depth -= 1,
            c if bracket_depth == 0 && paren_depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}

fn wrap_subtitle_text(text: &str, max_chars: usize) -> String {
    let limit = max_chars.max(1);
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() <= limit {
        return joined;
    }
    let words: Vec<&str> = joined.split(' ').collect();
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in words {
        let word_len = word.chars().count();
        if word_len > limit {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            let chars: Vec<char> = word.chars().collect();
            for chunk in chars.chunks(limit) {
                let piece: String = chunk.iter().collect();
                if chunk.len() == limit {
                    lines.push(piece);
                } else {
                    current = piece;
                }
            }
            continue;
        }
        let next_len = if current.is_empty() {
            word_len
        } else {
            current.chars().count() + 1 + word_len
        };
        if next_len > limit && !current.is_empty() {
            lines.push(std::mem::take(&mut current));
            word.clone_into(&mut current);
        } else {
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines.join("\n")
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn decode_xml_entities(s: &str) -> String {
    // Decode `&amp;` LAST so double-escaped entities like `&amp;lt;` decode to `&lt;`, never `<`.
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}
