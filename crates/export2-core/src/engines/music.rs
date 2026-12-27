//! Pure-Rust symbolic music, MIDI, sheet notation, lead sheet, chiptune, and ringtone engine
//! (`MIDI`, `MusicXML`, `MXL`, `ABC`, `LilyPond`, `ChordPro`, `RTTTL`, `MML`, `Midicsv`).
//!
//! Provides deterministic inspection (`MusicInfo`), 8 structural symbolic operations, lossless-ish
//! cross-format conversion, architectural Piano-Roll SVG/PNG/PDF rendering, polyphonic pure-Rust
//! audio synthesis (`WAV`/`FLAC`/`AIFF`/`CAF`/`AU`/`M4A`), synchronized lyric extraction
//! (`LRC`/`SRT`/`VTT`), per-track explode, and multi-score merge.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::bundle::{BundleEntry, encode_deflated_zip, read_zip_entries};
use crate::engines::audio::{self, PcmAudio};
use crate::engines::{raster, svg};
use crate::error::{Error, Result};
use crate::format::Format;
use crate::inspect::{AnimationInfo, AssetInspection, LayerInfo, MusicInfo, MusicTrackPreview};
use crate::recipe::Operation;

const DEFAULT_PPQ: u16 = 480;
const MAX_TRACKS: usize = 64;
const MAX_NOTES_TOTAL: usize = 60_000;
const MAX_SYNTH_SECS: f64 = 30.0;
const TRACK_PALETTE: &[&str] = &[
    "#60a5fa", "#34d399", "#f472b6", "#fbbf24", "#a78bfa", "#38bdf8", "#fb7185", "#4ade80",
];

/// A single symbolic note event in absolute ticks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MusicNote {
    pub start_tick: u64,
    pub duration_ticks: u64,
    pub pitch: u8,
    pub velocity: u8,
    pub channel: u8,
}

/// A tempo change event in the master tempo map.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TempoEvent {
    pub tick: u64,
    pub bpm: f64,
}

/// A synchronized vocal lyric syllable or line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LyricEvent {
    pub tick: u64,
    pub text: String,
}

/// An explicit chord symbol annotation (from `ChordPro`, `ABC`, `MusicXML`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChordEvent {
    pub tick: u64,
    pub symbol: String,
}

/// A single instrument track or notation part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MusicTrack {
    pub name: String,
    pub channel: u8,
    pub program: u8,
    pub notes: Vec<MusicNote>,
}

/// Canonical intermediate representation for all 9 Wave 15 music formats.
#[derive(Debug, Clone)]
pub(crate) struct MusicDoc {
    pub kind_label: String,
    pub title: Option<String>,
    pub composer: Option<String>,
    pub ppq: u16,
    pub tempos: Vec<TempoEvent>,
    pub time_num: u8,
    pub time_den: u8,
    pub key_fifths: i8,
    pub key_minor: bool,
    pub tracks: Vec<MusicTrack>,
    pub lyrics: Vec<LyricEvent>,
    pub chords: Vec<ChordEvent>,
}

impl MusicDoc {
    fn new(kind_label: &str) -> Self {
        Self {
            kind_label: kind_label.to_owned(),
            title: None,
            composer: None,
            ppq: DEFAULT_PPQ,
            tempos: vec![TempoEvent {
                tick: 0,
                bpm: 120.0,
            }],
            time_num: 4,
            time_den: 4,
            key_fifths: 0,
            key_minor: false,
            tracks: Vec::new(),
            lyrics: Vec::new(),
            chords: Vec::new(),
        }
    }

    fn normalize(&mut self) {
        self.ppq = self.ppq.clamp(24, 9600);
        self.time_num = self.time_num.clamp(1, 32);
        self.time_den = match self.time_den {
            1 | 2 | 4 | 8 | 16 | 32 => self.time_den,
            _ => 4,
        };
        self.key_fifths = self.key_fifths.clamp(-7, 7);
        self.tempos.retain(|t| t.bpm.is_finite());
        for t in &mut self.tempos {
            t.bpm = t.bpm.clamp(20.0, 360.0);
        }
        self.tempos.sort_by_key(|t| t.tick);
        if self.tempos.is_empty() || self.tempos[0].tick > 0 {
            let initial = self.tempos.first().map_or(120.0, |t| t.bpm);
            self.tempos.insert(
                0,
                TempoEvent {
                    tick: 0,
                    bpm: initial,
                },
            );
        }
        self.tracks.truncate(MAX_TRACKS);
        let mut remaining = MAX_NOTES_TOTAL;
        for tr in &mut self.tracks {
            tr.channel = tr.channel.min(15);
            tr.program = tr.program.min(127);
            if tr.notes.len() > remaining {
                tr.notes.truncate(remaining);
            }
            remaining = remaining.saturating_sub(tr.notes.len());
            for n in &mut tr.notes {
                n.pitch = n.pitch.min(127);
                n.velocity = n.velocity.clamp(1, 127);
                n.duration_ticks = n.duration_ticks.max(1);
                n.channel = n.channel.min(15);
            }
            tr.notes.sort_by_key(|n| (n.start_tick, n.pitch));
        }
        self.lyrics.sort_by_key(|l| l.tick);
        self.chords.sort_by_key(|c| c.tick);
    }

    fn initial_bpm(&self) -> f64 {
        self.tempos.first().map_or(120.0, |t| t.bpm)
    }

    fn total_ticks(&self) -> u64 {
        let mut end = 0u64;
        for tr in &self.tracks {
            for n in &tr.notes {
                end = end.max(n.start_tick.saturating_add(n.duration_ticks));
            }
        }
        for l in &self.lyrics {
            end = end.max(l.tick.saturating_add(u64::from(self.ppq)));
        }
        end
    }

    fn tick_to_secs(&self, target_tick: u64) -> f64 {
        let ppq = f64::from(self.ppq.max(1));
        let mut secs = 0.0f64;
        let mut prev_tick = 0u64;
        let mut cur_bpm = self.initial_bpm();
        for ev in &self.tempos {
            if ev.tick >= target_tick {
                break;
            }
            if ev.tick > prev_tick {
                let dt = (ev.tick - prev_tick) as f64;
                secs += (dt / ppq) * (60.0 / cur_bpm);
                prev_tick = ev.tick;
            }
            cur_bpm = ev.bpm.clamp(20.0, 360.0);
        }
        if target_tick > prev_tick {
            let dt = (target_tick - prev_tick) as f64;
            secs += (dt / ppq) * (60.0 / cur_bpm);
        }
        secs
    }

    fn duration_secs(&self) -> f64 {
        self.tick_to_secs(self.total_ticks())
    }

    fn max_polyphony(&self) -> usize {
        let mut events: Vec<(u64, i32)> = Vec::new();
        for tr in &self.tracks {
            for n in &tr.notes {
                events.push((n.start_tick, 1));
                events.push((n.start_tick.saturating_add(n.duration_ticks), -1));
            }
        }
        // Sort note-offs (-1) before note-ons (+1) at identical ticks.
        events.sort_by_key(|&(t, delta)| (t, delta));
        let mut cur = 0i32;
        let mut peak = 0usize;
        for (_, delta) in events {
            cur = (cur + delta).max(0);
            peak = peak.max(cur as usize);
        }
        peak
    }

    fn key_signature_label(&self) -> String {
        key_name_from_fifths(self.key_fifths, self.key_minor).to_owned()
    }

    fn total_notes(&self) -> usize {
        self.tracks.iter().map(|t| t.notes.len()).sum()
    }
}

/// Inspects any of the 9 Wave 15 music formats into a structured [`AssetInspection`].
pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_music(format, bytes)?;
    Ok(build_inspection(format, bytes.len(), &doc))
}

fn build_inspection(format: Format, byte_size: usize, doc: &MusicDoc) -> AssetInspection {
    let mut info = AssetInspection::new(format, byte_size);
    let mut min_p: Option<u8> = None;
    let mut max_p: Option<u8> = None;
    let mut preview_tracks = Vec::new();
    let mut layers = Vec::new();

    for (idx, tr) in doc.tracks.iter().enumerate() {
        let t_min = tr.notes.iter().map(|n| n.pitch).min();
        let t_max = tr.notes.iter().map(|n| n.pitch).max();
        if let Some(lo) = t_min {
            min_p = Some(min_p.map_or(lo, |m| m.min(lo)));
        }
        if let Some(hi) = t_max {
            max_p = Some(max_p.map_or(hi, |m| m.max(hi)));
        }
        let range = match (t_min, t_max) {
            (Some(lo), Some(hi)) => format!("{}-{}", midi_note_name(lo), midi_note_name(hi)),
            _ => "empty".to_owned(),
        };
        let inst = if tr.channel == 9 {
            "Standard Drum Kit".to_owned()
        } else {
            gm_instrument_name(tr.program).to_owned()
        };
        let name = if tr.name.trim().is_empty() {
            format!("Track {}", idx + 1)
        } else {
            tr.name.clone()
        };
        layers.push(LayerInfo {
            name: name.clone(),
            visible: true,
            layer_type: if tr.channel == 9 {
                "percussion".to_owned()
            } else {
                format!("ch{} / {}", tr.channel + 1, inst)
            },
        });
        if preview_tracks.len() < 16 {
            preview_tracks.push(MusicTrackPreview {
                name,
                channel: tr.channel,
                program: tr.program,
                instrument: inst,
                note_count: tr.notes.len(),
                pitch_range: range,
            });
        }
    }

    let duration_secs = (doc.duration_secs() * 1000.0).round() / 1000.0;
    let pitch_range = match (min_p, max_p) {
        (Some(lo), Some(hi)) => Some(format!("{}-{}", midi_note_name(lo), midi_note_name(hi))),
        _ => None,
    };

    info.width = Some(1040);
    info.height = Some(560);
    info.layers = layers;
    info.colors = TRACK_PALETTE
        .iter()
        .take(doc.tracks.len().clamp(1, 5))
        .map(|s| (*s).to_owned())
        .collect();
    info.animation = Some(AnimationInfo {
        fps: Some(doc.initial_bpm()),
        frames: Some(doc.total_notes() as f64),
        duration_secs: Some(duration_secs),
        clips: vec![format!(
            "{} ({:.2}s, {:.0} BPM)",
            doc.title.as_deref().unwrap_or("Music Score"),
            duration_secs,
            doc.initial_bpm()
        )],
    });
    info.music = Some(MusicInfo {
        music_kind: doc.kind_label.clone(),
        title: doc.title.clone(),
        composer: doc.composer.clone(),
        track_count: doc.tracks.len(),
        note_count: doc.total_notes(),
        duration_secs,
        tempo_bpm: (doc.initial_bpm() * 100.0).round() / 100.0,
        time_signature: format!("{}/{}", doc.time_num, doc.time_den),
        key_signature: doc.key_signature_label(),
        ppq: doc.ppq,
        min_pitch: min_p,
        max_pitch: max_p,
        pitch_range,
        max_polyphony: doc.max_polyphony(),
        has_lyrics: !doc.lyrics.is_empty(),
        lyric_count: doc.lyrics.len(),
        chord_count: doc.chords.len(),
        detected_chords: detect_chord_progression(doc),
        preview_tracks,
    });
    info
}

fn detect_chord_progression(doc: &MusicDoc) -> Vec<String> {
    if !doc.chords.is_empty() {
        let mut out = Vec::new();
        for c in &doc.chords {
            if out.last().map(String::as_str) != Some(c.symbol.as_str()) {
                out.push(c.symbol.clone());
                if out.len() >= 16 {
                    break;
                }
            }
        }
        return out;
    }
    let measure_ticks =
        (u64::from(doc.ppq) * 4 * u64::from(doc.time_num)) / u64::from(doc.time_den.max(1));
    let total_measures = doc.total_ticks().div_ceil(measure_ticks.max(1)).min(16);
    let mut out = Vec::new();
    for m in 0..total_measures {
        let m_start = m * measure_ticks;
        let m_end = m_start + measure_ticks;
        let mut pcs = Vec::new();
        for tr in &doc.tracks {
            if tr.channel == 9 {
                continue;
            }
            for n in &tr.notes {
                if n.start_tick >= m_start && n.start_tick < m_end {
                    pcs.push(n.pitch % 12);
                }
            }
        }
        if !pcs.is_empty() {
            let sym = infer_chord_from_pcs(&pcs);
            if out.last().map(String::as_str) != Some(sym.as_str()) {
                out.push(sym);
            }
        }
    }
    out
}

/// Processes any Wave 15 music asset with symbolic operations and converts to `target`.
#[expect(
    clippy::too_many_lines,
    reason = "dispatches all music, audio, visual, lyric, and tabular export targets"
)]
pub(crate) fn process(
    source: Format,
    bytes: &[u8],
    target: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_music(source, bytes)?;
    let mut log = apply_ops(&mut doc, ops);

    match target {
        Format::Midi => {
            log.push(format!("encode midi ({} tracks, {} notes)", doc.tracks.len(), doc.total_notes()));
            Ok((encode_midi(&doc), log))
        }
        Format::MusicXml => {
            log.push(format!("encode musicxml ({} parts)", doc.tracks.len().max(1)));
            Ok((encode_musicxml(&doc).into_bytes(), log))
        }
        Format::Mxl => {
            log.push(format!("encode compressed mxl ({} parts)", doc.tracks.len().max(1)));
            Ok((encode_mxl(&doc), log))
        }
        Format::Abc => {
            log.push("encode abc notation v2.1".to_owned());
            Ok((encode_abc(&doc).into_bytes(), log))
        }
        Format::LilyPond => {
            log.push("encode gnu lilypond score".to_owned());
            Ok((encode_lilypond(&doc).into_bytes(), log))
        }
        Format::ChordPro => {
            log.push("encode chordpro lead sheet".to_owned());
            Ok((encode_chordpro(&doc).into_bytes(), log))
        }
        Format::Rtttl => {
            log.push("encode rtttl ringtone melody".to_owned());
            Ok((encode_rtttl(&doc).into_bytes(), log))
        }
        Format::Mml => {
            log.push("encode mml chiptune sequence".to_owned());
            Ok((encode_mml(&doc).into_bytes(), log))
        }
        Format::MidCsv => {
            log.push("encode midicsv event stream".to_owned());
            Ok((encode_midcsv(&doc).into_bytes(), log))
        }
        Format::Wav
        | Format::Aiff
        | Format::Au
        | Format::Caf
        | Format::Flac
        | Format::M4a
        | Format::Mp3
        | Format::Ogg
        | Format::Opus
        | Format::Lottie
        | Format::DotLottie => {
            let pcm = synthesize_pcm(&doc);
            let (out, alog) = audio::encode_pcm_target(source, pcm, target, ops, quality)?;
            log.push(format!("synthesize polyphonic pcm -> {target}"));
            log.extend(alog);
            Ok((out, log))
        }
        Format::Svg => {
            let svg_str = render_piano_roll_svg(&doc);
            log.push("render piano-roll blueprint -> svg".to_owned());
            Ok((svg_str.into_bytes(), log))
        }
        Format::Tsx | Format::Vue | Format::Svelte => {
            let svg_str = render_piano_roll_svg(&doc);
            let (code, clog) = svg::process(svg_str.as_bytes(), target, &[], quality)?;
            log.push(format!("render piano-roll -> {target}"));
            log.extend(clog);
            Ok((code, log))
        }
        Format::Png | Format::Webp | Format::Jpeg | Format::Pdf => {
            let svg_str = render_piano_roll_svg(&doc);
            let (out, slog) = svg::process(svg_str.as_bytes(), target, ops, quality)?;
            log.push(format!("render piano-roll -> {target}"));
            log.extend(slog);
            Ok((out, log))
        }
        Format::Html => {
            let svg_str = render_piano_roll_svg(&doc);
            let html = render_html_card(&doc, &svg_str);
            log.push("render music score card -> html".to_owned());
            Ok((html.into_bytes(), log))
        }
        Format::Lrc | Format::Srt | Format::Vtt => {
            let text = encode_lyrics_timed(&doc, target);
            log.push(format!("extract timed lyrics -> {target}"));
            Ok((text.into_bytes(), log))
        }
        Format::Csv | Format::Tsv | Format::JsonData | Format::Jsonl | Format::Markdown => {
            let out = encode_structured_report(&doc, target);
            log.push(format!("export note table -> {target}"));
            Ok((out.into_bytes(), log))
        }
        Format::Ascii | Format::Ansi => {
            let svg_str = render_piano_roll_svg(&doc);
            let (png, _) = svg::process(svg_str.as_bytes(), Format::Png, &[], quality)?;
            let (out, rlog) = raster::process(&png, Format::Png, target, &[], quality)?;
            log.extend(rlog);
            Ok((out, log))
        }
        other => Err(Error::UnsupportedConversion {
            from: source.to_string(),
            to: other.to_string(),
        }),
    }
}

/// Splits a multi-track music file into one file per track for `explode_bytes`.
pub(crate) fn explode_music(format: Format, bytes: &[u8], stem: &str) -> Result<Vec<BundleEntry>> {
    let doc = parse_music(format, bytes)?;
    let mut entries = Vec::new();
    let export_fmt = if format == Format::Rtttl {
        Format::Midi
    } else {
        format
    };
    let ext = export_fmt.extension();
    for (idx, tr) in doc.tracks.iter().enumerate() {
        let mut single = doc.clone();
        single.tracks = vec![tr.clone()];
        let data = encode_music_format(&single, export_fmt);
        let safe_name = sanitize_piece(&tr.name, idx + 1);
        entries.push(BundleEntry {
            path: format!("{stem}/track_{:02}_{safe_name}.{ext}", idx + 1),
            input_bytes: bytes.len(),
            bytes: data,
            format: export_fmt.to_string(),
        });
    }
    if entries.is_empty() {
        entries.push(BundleEntry {
            path: format!("{stem}/track_01_empty.{ext}"),
            input_bytes: bytes.len(),
            bytes: encode_music_format(&doc, export_fmt),
            format: export_fmt.to_string(),
        });
    }
    let svg_preview = render_piano_roll_svg(&doc).into_bytes();
    entries.push(BundleEntry {
        path: format!("{stem}/piano_roll.svg"),
        input_bytes: bytes.len(),
        bytes: svg_preview,
        format: "svg".to_owned(),
    });
    Ok(entries)
}

/// Combines multiple music files into a single multi-track score or MIDI file.
///
/// # Errors
///
/// Returns [`Error::Codec`] if `inputs` is empty or any input fails to parse.
pub fn merge_music(inputs: &[(Format, &[u8])], target: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec("music", "merge_music requires at least one input"));
    }
    let mut merged = MusicDoc::new("midi");
    let mut next_channel = 0u8;
    for (idx, &(fmt, bytes)) in inputs.iter().enumerate() {
        let doc = parse_music(fmt, bytes)?;
        if idx == 0 {
            merged.title.clone_from(&doc.title);
            merged.composer.clone_from(&doc.composer);
            merged.tempos.clone_from(&doc.tempos);
            merged.time_num = doc.time_num;
            merged.time_den = doc.time_den;
            merged.key_fifths = doc.key_fifths;
            merged.key_minor = doc.key_minor;
        }
        let scale = f64::from(merged.ppq) / f64::from(doc.ppq.max(1));
        for mut tr in doc.tracks {
            if tr.channel != 9 {
                tr.channel = next_channel;
                next_channel = (next_channel + 1) % 16;
                if next_channel == 9 {
                    next_channel = 10;
                }
            }
            for n in &mut tr.notes {
                n.start_tick = ((n.start_tick as f64) * scale).round().max(0.0) as u64;
                n.duration_ticks = ((n.duration_ticks as f64) * scale).round().max(1.0) as u64;
                n.channel = tr.channel;
            }
            merged.tracks.push(tr);
        }
        for mut l in doc.lyrics {
            l.tick = ((l.tick as f64) * scale).round().max(0.0) as u64;
            merged.lyrics.push(l);
        }
        for mut c in doc.chords {
            c.tick = ((c.tick as f64) * scale).round().max(0.0) as u64;
            merged.chords.push(c);
        }
    }
    merged.normalize();
    Ok(encode_music_format(&merged, target))
}

fn encode_music_format(doc: &MusicDoc, fmt: Format) -> Vec<u8> {
    match fmt {
        Format::MusicXml => encode_musicxml(doc).into_bytes(),
        Format::Mxl => encode_mxl(doc),
        Format::Abc => encode_abc(doc).into_bytes(),
        Format::LilyPond => encode_lilypond(doc).into_bytes(),
        Format::ChordPro => encode_chordpro(doc).into_bytes(),
        Format::Rtttl => encode_rtttl(doc).into_bytes(),
        Format::Mml => encode_mml(doc).into_bytes(),
        Format::MidCsv => encode_midcsv(doc).into_bytes(),
        _ => encode_midi(doc),
    }
}

fn sanitize_piece(name: &str, fallback_idx: usize) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        format!("part_{fallback_idx}")
    } else {
        trimmed.chars().take(32).collect()
    }
}

// ============================================================================
// Operations
// ============================================================================

#[expect(clippy::too_many_lines, reason = "applies all 8 symbolic music operations sequentially")]
fn apply_ops(doc: &mut MusicDoc, ops: &[Operation]) -> Vec<String> {
    let mut log = Vec::new();
    for op in ops {
        match op {
            Operation::MusicTranspose { semitones } => {
                let shift = (*semitones).clamp(-48, 48);
                if shift != 0 {
                    for tr in &mut doc.tracks {
                        if tr.channel == 9 {
                            continue;
                        }
                        for n in &mut tr.notes {
                            let shifted = i16::from(n.pitch) + i16::from(shift);
                            n.pitch = shifted.clamp(0, 127) as u8;
                        }
                    }
                    for c in &mut doc.chords {
                        c.symbol = transpose_chord_symbol(&c.symbol, shift);
                    }
                    doc.key_fifths = transpose_fifths(doc.key_fifths, shift);
                }
                log.push(format!("music-transpose ({shift:+} st)"));
            }
            Operation::MusicTempo { bpm, scale } => {
                if let Some(target_bpm) = bpm {
                    let clean = if target_bpm.is_finite() {
                        target_bpm.clamp(20.0, 360.0)
                    } else {
                        120.0
                    };
                    let base = doc.initial_bpm().max(1.0);
                    let ratio = clean / base;
                    for ev in &mut doc.tempos {
                        ev.bpm = (ev.bpm * ratio).clamp(20.0, 360.0);
                    }
                    log.push(format!("music-tempo (bpm={clean:.1})"));
                } else if let Some(factor) = scale {
                    let clean = if factor.is_finite() {
                        factor.clamp(0.25, 4.0)
                    } else {
                        1.0
                    };
                    for ev in &mut doc.tempos {
                        ev.bpm = (ev.bpm * clean).clamp(20.0, 360.0);
                    }
                    log.push(format!("music-tempo (scale={clean:.2}x)"));
                }
            }
            Operation::MusicQuantize {
                grid_divisions,
                strength,
            } => {
                let div = match grid_divisions {
                    4 | 8 | 12 | 16 | 24 | 32 => *grid_divisions,
                    _ => 16,
                };
                let pull = if strength.is_finite() {
                    strength.clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let step = (u64::from(doc.ppq) * 4 / u64::from(div)).max(1);
                for tr in &mut doc.tracks {
                    for n in &mut tr.notes {
                        let snapped = ((n.start_tick + step / 2) / step) * step;
                        let blended = (n.start_tick as f64)
                            + ((snapped as f64) - (n.start_tick as f64)) * pull;
                        n.start_tick = blended.round().max(0.0) as u64;
                        let dur_snap = ((n.duration_ticks + step / 2) / step).max(1) * step;
                        let blended_dur = (n.duration_ticks as f64)
                            + ((dur_snap as f64) - (n.duration_ticks as f64)) * pull;
                        n.duration_ticks = blended_dur.round().max(1.0) as u64;
                    }
                    tr.notes.sort_by_key(|n| (n.start_tick, n.pitch));
                }
                log.push(format!("music-quantize (1/{div}, {:.0}%)", pull * 100.0));
            }
            Operation::MusicVelocityNormalize {
                target,
                min_vel,
                max_vel,
            } => {
                let lo = (*min_vel).clamp(1, 127);
                let hi = (*max_vel).clamp(lo, 127);
                let tgt = (*target).clamp(lo, hi);
                let all_vels: Vec<f64> = doc
                    .tracks
                    .iter()
                    .flat_map(|t| t.notes.iter().map(|n| f64::from(n.velocity)))
                    .collect();
                if !all_vels.is_empty() {
                    let mean = all_vels.iter().sum::<f64>() / (all_vels.len() as f64);
                    let ratio = f64::from(tgt) / mean.max(1.0);
                    for tr in &mut doc.tracks {
                        for n in &mut tr.notes {
                            let scaled = (f64::from(n.velocity) * ratio).round();
                            n.velocity = scaled.clamp(f64::from(lo), f64::from(hi)) as u8;
                        }
                    }
                }
                log.push(format!("music-velocity-normalize (target={tgt}, {lo}..{hi})"));
            }
            Operation::MusicFilterTracks {
                keep_tracks,
                strip_tracks,
                strip_percussion,
            } => {
                let before = doc.tracks.len();
                let keep_lower: Vec<String> = keep_tracks
                    .iter()
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect();
                let strip_lower: Vec<String> = strip_tracks
                    .iter()
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect();
                let mut filtered = Vec::new();
                for (idx, tr) in doc.tracks.drain(..).enumerate() {
                    if *strip_percussion && tr.channel == 9 {
                        continue;
                    }
                    let name_low = tr.name.to_ascii_lowercase();
                    let idx_str = (idx + 1).to_string();
                    if !keep_lower.is_empty()
                        && !keep_lower
                            .iter()
                            .any(|k| name_low.contains(k) || idx_str == *k)
                    {
                        continue;
                    }
                    if strip_lower
                        .iter()
                        .any(|s| name_low.contains(s) || idx_str == *s)
                    {
                        continue;
                    }
                    filtered.push(tr);
                }
                doc.tracks = filtered;
                log.push(format!(
                    "music-filter-tracks ({before} -> {} tracks)",
                    doc.tracks.len()
                ));
            }
            Operation::MusicTrim {
                start_beats,
                end_beats,
            } => {
                let ppq = f64::from(doc.ppq.max(1));
                let start_t = (start_beats.max(0.0) * ppq).round() as u64;
                let end_t = end_beats.map(|e| (e.max(*start_beats) * ppq).round() as u64);
                for tr in &mut doc.tracks {
                    tr.notes.retain_mut(|n| {
                        let n_end = n.start_tick.saturating_add(n.duration_ticks);
                        if n_end <= start_t {
                            return false;
                        }
                        if let Some(et) = end_t
                            && n.start_tick >= et
                        {
                            return false;
                        }
                        let clipped_start = n.start_tick.max(start_t);
                        let clipped_end = end_t.map_or(n_end, |et| n_end.min(et));
                        n.start_tick = clipped_start - start_t;
                        n.duration_ticks = clipped_end.saturating_sub(clipped_start).max(1);
                        true
                    });
                }
                doc.lyrics.retain_mut(|l| {
                    if l.tick < start_t || end_t.is_some_and(|et| l.tick >= et) {
                        return false;
                    }
                    l.tick -= start_t;
                    true
                });
                doc.chords.retain_mut(|c| {
                    if c.tick < start_t || end_t.is_some_and(|et| c.tick >= et) {
                        return false;
                    }
                    c.tick -= start_t;
                    true
                });
                log.push(format!("music-trim (start={start_beats:.2} beats)"));
            }
            Operation::MusicHumanize {
                timing_ms,
                velocity_range,
            } => {
                let max_ms = if timing_ms.is_finite() {
                    timing_ms.clamp(0.0, 100.0)
                } else {
                    12.0
                };
                let vel_r = i16::from((*velocity_range).min(64));
                let bpm = doc.initial_bpm();
                let ticks_per_ms = (f64::from(doc.ppq) * bpm) / 60_000.0;
                let max_tick_jit = (max_ms * ticks_per_ms).round() as i64;
                for (ti, tr) in doc.tracks.iter_mut().enumerate() {
                    for (ni, n) in tr.notes.iter_mut().enumerate() {
                        let h = deterministic_hash(ti as u64, ni as u64, n.start_tick, u64::from(n.pitch));
                        if max_tick_jit > 0 {
                            let span = (max_tick_jit * 2 + 1) as u64;
                            let delta = ((h % span) as i64) - max_tick_jit;
                            n.start_tick = (n.start_tick as i64 + delta).max(0) as u64;
                        }
                        if vel_r > 0 {
                            let span = (vel_r * 2 + 1) as u64;
                            let dv = (((h >> 16) % span) as i16) - vel_r;
                            n.velocity = (i16::from(n.velocity) + dv).clamp(1, 127) as u8;
                        }
                    }
                    tr.notes.sort_by_key(|n| (n.start_tick, n.pitch));
                }
                log.push(format!("music-humanize (+/-{max_ms:.1}ms, +/-{vel_r} vel)"));
            }
            Operation::MusicMerge => {
                if doc.tracks.len() > 1 {
                    let first_prog = doc.tracks[0].program;
                    let mut all_notes = Vec::new();
                    for tr in doc.tracks.drain(..) {
                        all_notes.extend(tr.notes);
                    }
                    all_notes.sort_by_key(|n| (n.start_tick, n.pitch));
                    doc.tracks.push(MusicTrack {
                        name: doc
                            .title
                            .clone()
                            .unwrap_or_else(|| "Merged Ensemble".to_owned()),
                        channel: 0,
                        program: first_prog,
                        notes: all_notes,
                    });
                }
                log.push("music-merge (collapsed tracks)".to_owned());
            }
            Operation::MusicSwing {
                amount,
                grid_divisions,
            } => {
                let ratio = if amount.is_finite() {
                    amount.clamp(0.0, 0.5)
                } else {
                    0.33
                };
                let div = if *grid_divisions == 16 { 16u64 } else { 8u64 };
                let step = (u64::from(doc.ppq) * 4 / div).max(1);
                let pair = step * 2;
                let shift_ticks = ((step as f64) * ratio).round() as u64;
                if shift_ticks > 0 {
                    for tr in &mut doc.tracks {
                        for n in &mut tr.notes {
                            let phase = n.start_tick % pair;
                            let dist_offbeat = phase.abs_diff(step);
                            if dist_offbeat <= (step / 4).max(1) {
                                n.start_tick = n.start_tick.saturating_add(shift_ticks);
                                n.duration_ticks = n.duration_ticks.saturating_sub(shift_ticks).max(1);
                            }
                        }
                        tr.notes.sort_by_key(|n| (n.start_tick, n.pitch));
                    }
                }
                log.push(format!("music-swing ({:.0}%, 1/{div})", ratio * 100.0));
            }
            Operation::MusicArpeggiate {
                step_divisions,
                direction,
            } => {
                let div = match step_divisions {
                    8 | 16 | 32 => u64::from(*step_divisions),
                    _ => 16,
                };
                let dir = direction.trim().to_ascii_lowercase();
                let step = (u64::from(doc.ppq) * 4 / div).max(1);
                for tr in &mut doc.tracks {
                    if tr.channel == 9 {
                        continue;
                    }
                    let mut out_notes = Vec::with_capacity(tr.notes.len() * 2);
                    let mut idx = 0usize;
                    while idx < tr.notes.len() {
                        let start = tr.notes[idx].start_tick;
                        let mut group = vec![tr.notes[idx].clone()];
                        while idx + 1 < tr.notes.len() && tr.notes[idx + 1].start_tick == start {
                            idx += 1;
                            group.push(tr.notes[idx].clone());
                        }
                        if group.len() <= 1 {
                            out_notes.extend(group);
                        } else {
                            group.sort_by_key(|n| n.pitch);
                            let span = group.iter().map(|n| n.duration_ticks).max().unwrap_or(step);
                            let mut seq: Vec<MusicNote> = match dir.as_str() {
                                "down" => {
                                    group.reverse();
                                    group
                                }
                                "up-down" => {
                                    let mut full = group.clone();
                                    if group.len() >= 3 {
                                        for rev in group[1..group.len() - 1].iter().rev() {
                                            full.push(rev.clone());
                                        }
                                    }
                                    full
                                }
                                _ => group,
                            };
                            let seq_len = seq.len().max(1);
                            let n_steps = (span / step).clamp(seq_len as u64, 32) as usize;
                            for k in 0..n_steps {
                                let mut n = seq[k % seq_len].clone();
                                n.start_tick = start.saturating_add((k as u64) * step);
                                n.duration_ticks = step.max(1);
                                out_notes.push(n);
                            }
                            seq.clear();
                        }
                        idx += 1;
                    }
                    out_notes.sort_by_key(|n| (n.start_tick, n.pitch));
                    tr.notes = out_notes;
                }
                log.push(format!("music-arpeggiate ({dir}, 1/{div})"));
            }
            Operation::Optimize => {
                // Drop empty tracks and deduplicate identical overlapping notes.
                doc.tracks.retain(|t| !t.notes.is_empty());
                for tr in &mut doc.tracks {
                    tr.notes.sort_by_key(|n| (n.start_tick, n.pitch, n.duration_ticks));
                    tr.notes.dedup_by(|a, b| a.start_tick == b.start_tick && a.pitch == b.pitch);
                }
                log.push("optimize music score".to_owned());
            }
            _ => {}
        }
    }
    doc.normalize();
    log
}

const fn deterministic_hash(seed_a: u64, seed_b: u64, seed_c: u64, seed_d: u64) -> u64 {
    let mut mixed = seed_a
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(seed_b.wrapping_mul(0xBF58_476D_1CE4_E5B9))
        .wrapping_add(seed_c.wrapping_mul(0x94D0_49BB_1331_11EB))
        .wrapping_add(seed_d.wrapping_mul(0x517C_C1B7_2722_0A95));
    mixed ^= mixed >> 30;
    mixed = mixed.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed ^= mixed >> 27;
    mixed = mixed.wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ (mixed >> 31)
}

// ============================================================================
// Parsers
// ============================================================================

fn parse_music(format: Format, bytes: &[u8]) -> Result<MusicDoc> {
    let mut doc = match format {
        Format::Midi => parse_midi(bytes)?,
        Format::MusicXml => parse_musicxml(bytes)?,
        Format::Mxl => parse_mxl(bytes)?,
        Format::Abc => parse_abc(bytes)?,
        Format::LilyPond => parse_lilypond(bytes)?,
        Format::ChordPro => parse_chordpro(bytes)?,
        Format::Rtttl => parse_rtttl(bytes)?,
        Format::Mml => parse_mml(bytes)?,
        Format::MidCsv => parse_midcsv(bytes)?,
        other => {
            return Err(Error::codec(
                other.extension(),
                format!("not a music format: {other}"),
            ));
        }
    };
    doc.normalize();
    Ok(doc)
}

#[expect(clippy::too_many_lines, reason = "full Standard MIDI File Type 0/1/2 track decoder")]
fn parse_midi(bytes: &[u8]) -> Result<MusicDoc> {
    if bytes.len() < 14 || &bytes[0..4] != b"MThd" {
        return Err(Error::codec("mid", "invalid Standard MIDI header (missing MThd)"));
    }
    let header_len = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    if header_len < 6 || 8 + header_len > bytes.len() {
        return Err(Error::codec("mid", "truncated MIDI header chunk"));
    }
    let division = u16::from_be_bytes([bytes[12], bytes[13]]);
    let ppq = if (division & 0x8000) == 0 && division > 0 {
        division
    } else {
        DEFAULT_PPQ
    };

    let mut doc = MusicDoc::new("midi");
    doc.ppq = ppq;
    doc.tempos.clear();

    let mut pos = 8 + header_len;
    let mut track_idx = 0usize;
    while pos + 8 <= bytes.len() && track_idx < MAX_TRACKS {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_len = u32::from_be_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        pos += 8;
        let end = pos.saturating_add(chunk_len).min(bytes.len());
        if chunk_id != b"MTrk" {
            pos = end;
            continue;
        }

        let mut cur = pos;
        let mut tick = 0u64;
        let mut running_status = 0u8;
        let mut track_name: Option<String> = None;
        let mut track_program = 0u8;
        let mut primary_channel: Option<u8> = None;
        let mut notes: Vec<MusicNote> = Vec::new();
        let mut active: HashMap<(u8, u8), Vec<(u64, u8)>> = HashMap::new();

        while cur < end {
            let Some(delta) = read_vlq(bytes, &mut cur, end) else {
                break;
            };
            tick = tick.saturating_add(delta);
            if cur >= end {
                break;
            }
            let status = if (bytes[cur] & 0x80) != 0 {
                let s = bytes[cur];
                cur += 1;
                if s < 0xF0 {
                    running_status = s;
                }
                s
            } else if running_status != 0 {
                running_status
            } else {
                break;
            };

            match status {
                0xFF => {
                    if cur >= end {
                        break;
                    }
                    let meta_type = bytes[cur];
                    cur += 1;
                    let Some(meta_len) = read_vlq(bytes, &mut cur, end) else {
                        break;
                    };
                    let mlen = (meta_len as usize).min(end.saturating_sub(cur));
                    let payload = &bytes[cur..cur + mlen];
                    cur += mlen;
                    match meta_type {
                        0x03 => {
                            let s = clean_ascii_text(payload);
                            if !s.is_empty() {
                                if doc.title.is_none() && track_idx == 0 {
                                    doc.title = Some(s.clone());
                                }
                                track_name = Some(s);
                            }
                        }
                        0x05 | 0x01 => {
                            let s = clean_ascii_text(payload);
                            if !s.is_empty() && doc.lyrics.len() < 4096 {
                                doc.lyrics.push(LyricEvent { tick, text: s });
                            }
                        }
                        0x51 if payload.len() >= 3 => {
                            let us = (u32::from(payload[0]) << 16)
                                | (u32::from(payload[1]) << 8)
                                | u32::from(payload[2]);
                            if us > 0 {
                                let bpm = 60_000_000.0 / f64::from(us);
                                doc.tempos.push(TempoEvent { tick, bpm });
                            }
                        }
                        0x58 if payload.len() >= 2 => {
                            doc.time_num = payload[0].clamp(1, 32);
                            doc.time_den = 1u8.checked_shl(u32::from(payload[1].min(5))).unwrap_or(4);
                        }
                        0x59 if payload.len() >= 2 => {
                            doc.key_fifths = (payload[0] as i8).clamp(-7, 7);
                            doc.key_minor = payload[1] != 0;
                        }
                        0x2F => break,
                        _ => {}
                    }
                }
                0xF0 | 0xF7 => {
                    let Some(slen) = read_vlq(bytes, &mut cur, end) else {
                        break;
                    };
                    cur = cur.saturating_add(slen as usize).min(end);
                }
                0x80..=0xEF => {
                    let kind = status & 0xF0;
                    let ch = status & 0x0F;
                    let data_len = if matches!(kind, 0xC0 | 0xD0) { 1 } else { 2 };
                    if cur + data_len > end {
                        break;
                    }
                    let d1 = bytes[cur] & 0x7F;
                    let d2 = if data_len == 2 { bytes[cur + 1] & 0x7F } else { 0 };
                    cur += data_len;
                    match kind {
                        0x90 if d2 > 0 => {
                            primary_channel.get_or_insert(ch);
                            active.entry((ch, d1)).or_default().push((tick, d2));
                        }
                        0x80 | 0x90 => {
                            if let Some(stack) = active.get_mut(&(ch, d1))
                                && let Some((start_tick, vel)) = stack.pop()
                                && notes.len() < MAX_NOTES_TOTAL
                            {
                                notes.push(MusicNote {
                                    start_tick,
                                    duration_ticks: tick.saturating_sub(start_tick).max(1),
                                    pitch: d1,
                                    velocity: vel,
                                    channel: ch,
                                });
                            }
                        }
                        0xC0 => {
                            primary_channel.get_or_insert(ch);
                            track_program = d1;
                        }
                        _ => {}
                    }
                }
                _ => break,
            }
        }

        // Flush any dangling note-ons cleanly.
        for ((ch, pitch), stack) in active {
            for (start_tick, vel) in stack {
                if notes.len() < MAX_NOTES_TOTAL {
                    let dur = tick.saturating_sub(start_tick).max(u64::from(ppq) / 2);
                    notes.push(MusicNote {
                        start_tick,
                        duration_ticks: dur,
                        pitch,
                        velocity: vel,
                        channel: ch,
                    });
                }
            }
        }

        if !notes.is_empty() {
            let ch = primary_channel.unwrap_or((track_idx % 16) as u8);
            doc.tracks.push(MusicTrack {
                name: track_name.unwrap_or_else(|| format!("Track {}", doc.tracks.len() + 1)),
                channel: ch,
                program: track_program,
                notes,
            });
        }

        track_idx += 1;
        pos = end;
    }

    if doc.tempos.is_empty() {
        doc.tempos.push(TempoEvent {
            tick: 0,
            bpm: 120.0,
        });
    }
    Ok(doc)
}

fn read_vlq(bytes: &[u8], cur: &mut usize, end: usize) -> Option<u64> {
    let mut val = 0u64;
    for _ in 0..4 {
        if *cur >= end {
            return None;
        }
        let b = bytes[*cur];
        *cur += 1;
        val = (val << 7) | u64::from(b & 0x7F);
        if (b & 0x80) == 0 {
            return Some(val);
        }
    }
    Some(val)
}

fn write_vlq(out: &mut Vec<u8>, mut val: u64) {
    let mut buf = [0u8; 10];
    let mut idx = 0usize;
    buf[idx] = (val & 0x7F) as u8;
    val >>= 7;
    while val > 0 && idx + 1 < buf.len() {
        idx += 1;
        buf[idx] = ((val & 0x7F) as u8) | 0x80;
        val >>= 7;
    }
    for i in (0..=idx).rev() {
        out.push(buf[i]);
    }
}

fn clean_ascii_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .chars()
        .filter(|c| !c.is_control() || *c == ' ')
        .collect::<String>()
        .trim()
        .to_owned()
}

#[expect(clippy::too_many_lines, reason = "MusicXML 4.0 score-partwise state machine")]
fn parse_musicxml(bytes: &[u8]) -> Result<MusicDoc> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Error::codec("musicxml", "MusicXML file is not valid UTF-8"))?;
    if !text.contains("<score-partwise") && !text.contains("<score-timewise") {
        return Err(Error::codec(
            "musicxml",
            "missing <score-partwise> root element",
        ));
    }

    let mut doc = MusicDoc::new("score");
    let mut part_names: HashMap<String, String> = HashMap::new();
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);

    let mut cur_tag = String::new();
    let mut cur_part_id = String::new();
    let mut cur_track: Option<MusicTrack> = None;
    let mut divisions = 1u64;
    let mut cur_tick = 0u64;
    let mut last_note_tick = 0u64;

    // Current note state
    let mut in_note = false;
    let mut in_backup = false;
    let mut in_forward = false;
    let mut in_harmony = false;
    let mut in_lyric = false;
    let mut note_is_chord = false;
    let mut note_is_rest = false;
    let mut note_tie_start = false;
    let mut note_tie_stop = false;
    let mut open_ties: HashMap<u8, usize> = HashMap::new();
    let mut note_step = 'C';
    let mut note_alter = 0i8;
    let mut note_octave = 4i8;
    let mut note_dur = 1u64;
    let mut harm_root = String::new();
    let mut harm_kind = String::new();

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                cur_tag.clone_from(&name);
                match name.as_str() {
                    "score-part" => {
                        cur_part_id = xml_attr(e, b"id").unwrap_or_default();
                    }
                    "part" => {
                        let pid = xml_attr(e, b"id").unwrap_or_else(|| format!("P{}", doc.tracks.len() + 1));
                        let pname = part_names
                            .get(&pid)
                            .cloned()
                            .unwrap_or_else(|| format!("Part {}", doc.tracks.len() + 1));
                        let ch = (doc.tracks.len() % 15) as u8;
                        cur_track = Some(MusicTrack {
                            name: pname,
                            channel: if ch >= 9 { ch + 1 } else { ch },
                            program: 0,
                            notes: Vec::new(),
                        });
                        cur_tick = 0;
                        last_note_tick = 0;
                        divisions = 1;
                        open_ties.clear();
                    }
                    "note" => {
                        in_note = true;
                        note_is_chord = false;
                        note_is_rest = false;
                        note_tie_start = false;
                        note_tie_stop = false;
                        note_step = 'C';
                        note_alter = 0;
                        note_octave = 4;
                        note_dur = divisions.max(1);
                    }
                    "tie" if in_note => {
                        if let Some(kind) = xml_attr(e, b"type") {
                            if kind.eq_ignore_ascii_case("start") {
                                note_tie_start = true;
                            } else if kind.eq_ignore_ascii_case("stop") {
                                note_tie_stop = true;
                            }
                        }
                    }
                    "backup" => in_backup = true,
                    "forward" => in_forward = true,
                    "harmony" => {
                        in_harmony = true;
                        harm_root.clear();
                        harm_kind.clear();
                    }
                    "lyric" => in_lyric = true,
                    "sound" => {
                        if let Some(t) = xml_attr(e, b"tempo")
                            && let Ok(bpm) = t.parse::<f64>()
                            && bpm.is_finite()
                        {
                            doc.tempos.push(TempoEvent { tick: cur_tick, bpm });
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match name.as_str() {
                    "chord" if in_note => note_is_chord = true,
                    "rest" if in_note => note_is_rest = true,
                    "tie" if in_note => {
                        if let Some(kind) = xml_attr(e, b"type") {
                            if kind.eq_ignore_ascii_case("start") {
                                note_tie_start = true;
                            } else if kind.eq_ignore_ascii_case("stop") {
                                note_tie_stop = true;
                            }
                        }
                    }
                    "sound" => {
                        if let Some(t) = xml_attr(e, b"tempo")
                            && let Ok(bpm) = t.parse::<f64>()
                            && bpm.is_finite()
                        {
                            doc.tempos.push(TempoEvent { tick: cur_tick, bpm });
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                let val = e
                    .unescape()
                    .map(std::borrow::Cow::into_owned)
                    .unwrap_or_default();
                if val.is_empty() {
                    continue;
                }
                match cur_tag.as_str() {
                    "work-title" | "movement-title" => {
                        if doc.title.is_none() {
                            doc.title = Some(val);
                        }
                    }
                    "creator" => {
                        if doc.composer.is_none() {
                            doc.composer = Some(val);
                        }
                    }
                    "part-name" if !cur_part_id.is_empty() => {
                        part_names.insert(cur_part_id.clone(), val);
                    }
                    "divisions" => {
                        if let Ok(d) = val.parse::<u64>() {
                            divisions = d.clamp(1, 4096);
                        }
                    }
                    "fifths" => {
                        if let Ok(f) = val.parse::<i8>() {
                            doc.key_fifths = f.clamp(-7, 7);
                        }
                    }
                    "mode" => {
                        doc.key_minor = val.eq_ignore_ascii_case("minor");
                    }
                    "beats" => {
                        if let Ok(b) = val.parse::<u8>() {
                            doc.time_num = b.clamp(1, 32);
                        }
                    }
                    "beat-type" => {
                        if let Ok(bt) = val.parse::<u8>() {
                            doc.time_den = bt;
                        }
                    }
                    "per-minute" => {
                        if let Ok(bpm) = val.parse::<f64>()
                            && bpm.is_finite()
                        {
                            doc.tempos.push(TempoEvent { tick: cur_tick, bpm });
                        }
                    }
                    "step" if in_note => {
                        if let Some(ch) = val.chars().next() {
                            note_step = ch.to_ascii_uppercase();
                        }
                    }
                    "alter" if in_note => {
                        if let Ok(a) = val.parse::<i8>() {
                            note_alter = a.clamp(-2, 2);
                        }
                    }
                    "octave" if in_note => {
                        if let Ok(o) = val.parse::<i8>() {
                            note_octave = o.clamp(-1, 9);
                        }
                    }
                    "duration" => {
                        if let Ok(d) = val.parse::<u64>() {
                            let ticks = (d * u64::from(doc.ppq)) / divisions.max(1);
                            if in_note {
                                note_dur = ticks.max(1);
                            } else if in_backup {
                                cur_tick = cur_tick.saturating_sub(ticks);
                            } else if in_forward {
                                cur_tick = cur_tick.saturating_add(ticks);
                            }
                        }
                    }
                    "text" if in_lyric => {
                        doc.lyrics.push(LyricEvent {
                            tick: if note_is_chord { last_note_tick } else { cur_tick },
                            text: val,
                        });
                    }
                    "root-step" if in_harmony => harm_root = val,
                    "kind" if in_harmony => harm_kind = val,
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match name.as_str() {
                    "note" => {
                        let start = if note_is_chord { last_note_tick } else { cur_tick };
                        if !note_is_rest
                            && let Some(tr) = cur_track.as_mut()
                        {
                            let pitch = step_alter_oct_to_midi(note_step, note_alter, note_octave);
                            if note_tie_stop
                                && let Some(&prev_idx) = open_ties.get(&pitch)
                                && let Some(prev_note) = tr.notes.get_mut(prev_idx)
                            {
                                prev_note.duration_ticks = prev_note
                                    .duration_ticks
                                    .saturating_add(note_dur.max(1));
                                if !note_tie_start {
                                    open_ties.remove(&pitch);
                                }
                            } else {
                                let new_idx = tr.notes.len();
                                tr.notes.push(MusicNote {
                                    start_tick: start,
                                    duration_ticks: note_dur.max(1),
                                    pitch,
                                    velocity: 90,
                                    channel: tr.channel,
                                });
                                if note_tie_start {
                                    open_ties.insert(pitch, new_idx);
                                }
                            }
                        }
                        if !note_is_chord {
                            last_note_tick = cur_tick;
                            cur_tick = cur_tick.saturating_add(note_dur);
                        }
                        in_note = false;
                    }
                    "backup" => in_backup = false,
                    "forward" => in_forward = false,
                    "lyric" => in_lyric = false,
                    "harmony" => {
                        if !harm_root.is_empty() {
                            let suffix = match harm_kind.to_ascii_lowercase().as_str() {
                                "minor" => "m",
                                "dominant" => "7",
                                "major-seventh" => "maj7",
                                "minor-seventh" => "m7",
                                "diminished" => "dim",
                                "augmented" => "aug",
                                _ => "",
                            };
                            doc.chords.push(ChordEvent {
                                tick: cur_tick,
                                symbol: format!("{harm_root}{suffix}"),
                            });
                        }
                        in_harmony = false;
                    }
                    "part" => {
                        if let Some(tr) = cur_track.take() {
                            doc.tracks.push(tr);
                        }
                    }
                    _ => {}
                }
                cur_tag.clear();
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::codec("musicxml", format!("XML parse error: {e}"))),
            _ => {}
        }
        buf.clear();
    }

    if doc.tracks.is_empty() {
        doc.tracks.push(MusicTrack {
            name: "Part 1".to_owned(),
            channel: 0,
            program: 0,
            notes: Vec::new(),
        });
    }
    Ok(doc)
}

fn xml_attr(e: &quick_xml::events::BytesStart<'_>, key: &[u8]) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .and_then(|a| a.unescape_value().ok())
        .map(std::borrow::Cow::into_owned)
}

fn parse_mxl(bytes: &[u8]) -> Result<MusicDoc> {
    let entries = read_zip_entries(bytes);
    if entries.is_empty() {
        return Err(Error::codec("mxl", "invalid or empty MXL ZIP container"));
    }
    let mut root_path: Option<String> = None;
    if let Some((_, container_bytes)) = entries.iter().find(|(n, _)| n == "META-INF/container.xml")
        && let Ok(text) = std::str::from_utf8(container_bytes)
        && let Some(idx) = text.find("full-path=\"")
    {
        let rest = &text[idx + 11..];
        if let Some(end) = rest.find('"') {
            root_path = Some(rest[..end].to_owned());
        }
    }

    let score_bytes = if let Some(ref rp) = root_path {
        entries.iter().find(|(n, _)| n == rp).map(|(_, d)| d.as_slice())
    } else {
        None
    }
    .or_else(|| {
        entries
            .iter()
            .find(|(n, _)| {
                !n.starts_with("META-INF/")
                    && std::path::Path::new(n).extension().is_some_and(|ext| {
                        ext.eq_ignore_ascii_case("musicxml") || ext.eq_ignore_ascii_case("xml")
                    })
            })
            .map(|(_, d)| d.as_slice())
    })
    .ok_or_else(|| Error::codec("mxl", "MXL archive contains no MusicXML score entry"))?;

    let mut doc = parse_musicxml(score_bytes)?;
    "score".clone_into(&mut doc.kind_label);
    Ok(doc)
}

#[expect(clippy::too_many_lines, reason = "ABC v2.1 multi-voice header, note, chord, and lyric parser")]
fn parse_abc(bytes: &[u8]) -> Result<MusicDoc> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Error::codec("abc", "ABC file is not valid UTF-8"))?;
    let mut doc = MusicDoc::new("score");
    let mut unit_ticks = u64::from(doc.ppq) / 2; // default L:1/8
    let mut tracks_map: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    let mut current_voice = "1".to_owned();
    let mut in_body = false;

    for raw_line in text.lines() {
        let line = raw_line.split('%').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("T:") {
            if doc.title.is_none() {
                doc.title = Some(rest.trim().to_owned());
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("C:") {
            doc.composer = Some(rest.trim().to_owned());
            continue;
        }
        if let Some(rest) = line.strip_prefix("M:") {
            let m = rest.trim();
            if m == "C" {
                doc.time_num = 4;
                doc.time_den = 4;
            } else if m == "C|" {
                doc.time_num = 2;
                doc.time_den = 2;
            } else if let Some((a, b)) = m.split_once('/')
                && let (Ok(num), Ok(den)) = (a.trim().parse::<u8>(), b.trim().parse::<u8>())
            {
                doc.time_num = num;
                doc.time_den = den;
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("L:") {
            if let Some((a, b)) = rest.trim().split_once('/')
                && let (Ok(num), Ok(den)) = (a.trim().parse::<u64>(), b.trim().parse::<u64>())
                && den > 0
            {
                unit_ticks = ((u64::from(doc.ppq) * 4 * num) / den).max(1);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("Q:") {
            let r = rest.trim();
            let bpm_str = r.rsplit('=').next().unwrap_or(r).trim();
            if let Ok(bpm) = bpm_str.parse::<f64>()
                && bpm.is_finite()
            {
                doc.tempos = vec![TempoEvent { tick: 0, bpm }];
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("K:") {
            let (fifths, minor) = parse_key_name(rest.trim());
            doc.key_fifths = fifths;
            doc.key_minor = minor;
            in_body = true;
            continue;
        }
        if let Some(rest) = line.strip_prefix("V:") {
            let vid = rest.split_whitespace().next().unwrap_or("1").to_owned();
            current_voice = vid;
            continue;
        }
        if let Some(rest) = line.strip_prefix("w:") {
            let &(tidx, _) = tracks_map.get(&current_voice).unwrap_or(&(0, 0));
            let syllables: Vec<&str> = rest
                .split(|c: char| c.is_whitespace() || c == '-')
                .filter(|s| !s.is_empty() && *s != "|" && *s != "*")
                .collect();
            if let Some(tr) = doc.tracks.get(tidx) {
                for (si, syl) in syllables.into_iter().enumerate() {
                    let tick = tr
                        .notes
                        .get(si)
                        .map_or((si as u64) * unit_ticks, |n| n.start_tick);
                    doc.lyrics.push(LyricEvent {
                        tick,
                        text: syl.to_owned(),
                    });
                }
            }
            continue;
        }
        if line.len() >= 2 && line.as_bytes()[1] == b':' && line.as_bytes()[0].is_ascii_alphabetic() {
            continue;
        }
        if !in_body {
            continue;
        }

        let entry = tracks_map.entry(current_voice.clone()).or_insert_with(|| {
            let idx = doc.tracks.len();
            let ch = (idx % 15) as u8;
            doc.tracks.push(MusicTrack {
                name: format!("Voice {current_voice}"),
                channel: if ch >= 9 { ch + 1 } else { ch },
                program: 0,
                notes: Vec::new(),
            });
            (idx, 0)
        });
        let tidx = entry.0;
        let mut tick = entry.1;
        let key_acc = key_signature_accidentals(doc.key_fifths);
        let bytes_l = line.as_bytes();
        let mut i = 0usize;

        while i < bytes_l.len() {
            let b = bytes_l[i];
            if b.is_ascii_whitespace() || matches!(b, b'|' | b':' | b'(' | b')' | b'-' | b'~') {
                i += 1;
                continue;
            }
            // Inline chord symbol: "Cmaj7"
            if b == b'"' {
                i += 1;
                let start = i;
                while i < bytes_l.len() && bytes_l[i] != b'"' {
                    i += 1;
                }
                let sym = line[start..i].trim();
                if !sym.is_empty() {
                    doc.chords.push(ChordEvent {
                        tick,
                        symbol: sym.to_owned(),
                    });
                }
                if i < bytes_l.len() {
                    i += 1;
                }
                continue;
            }
            // Rest: z or x
            if matches!(b, b'z' | b'x' | b'Z') {
                i += 1;
                let mult = parse_abc_duration(bytes_l, &mut i);
                let dur = ((unit_ticks as f64) * mult).round().max(1.0) as u64;
                tick = tick.saturating_add(dur);
                continue;
            }
            // Chord block [CEG]2
            if b == b'[' {
                i += 1;
                let mut chord_pitches = Vec::new();
                while i < bytes_l.len() && bytes_l[i] != b']' {
                    if let Some((pitch, _)) = parse_abc_note_token(bytes_l, &mut i, key_acc) {
                        chord_pitches.push(pitch);
                    } else {
                        i += 1;
                    }
                }
                if i < bytes_l.len() && bytes_l[i] == b']' {
                    i += 1;
                }
                let mult = parse_abc_duration(bytes_l, &mut i);
                let dur = ((unit_ticks as f64) * mult).round().max(1.0) as u64;
                let ch = doc.tracks[tidx].channel;
                for p in chord_pitches {
                    doc.tracks[tidx].notes.push(MusicNote {
                        start_tick: tick,
                        duration_ticks: dur,
                        pitch: p,
                        velocity: 88,
                        channel: ch,
                    });
                }
                tick = tick.saturating_add(dur);
                continue;
            }
            if let Some((pitch, mult)) = parse_abc_note_token(bytes_l, &mut i, key_acc) {
                let dur = ((unit_ticks as f64) * mult).round().max(1.0) as u64;
                let ch = doc.tracks[tidx].channel;
                doc.tracks[tidx].notes.push(MusicNote {
                    start_tick: tick,
                    duration_ticks: dur,
                    pitch,
                    velocity: 92,
                    channel: ch,
                });
                tick = tick.saturating_add(dur);
                continue;
            }
            i += 1;
        }
        if let Some(e) = tracks_map.get_mut(&current_voice) {
            e.1 = tick;
        }
    }

    if doc.tracks.is_empty() {
        return Err(Error::codec("abc", "ABC notation contains no playable notes"));
    }
    Ok(doc)
}

fn parse_abc_note_token(bytes: &[u8], i: &mut usize, key_acc: [i8; 7]) -> Option<(u8, f64)> {
    let start = *i;
    let mut acc_override: Option<i8> = None;
    while *i < bytes.len() {
        match bytes[*i] {
            b'^' => {
                acc_override = Some(acc_override.unwrap_or(0) + 1);
                *i += 1;
            }
            b'_' => {
                acc_override = Some(acc_override.unwrap_or(0) - 1);
                *i += 1;
            }
            b'=' => {
                acc_override = Some(0);
                *i += 1;
            }
            _ => break,
        }
    }
    if *i >= bytes.len() {
        *i = start;
        return None;
    }
    let ch = bytes[*i] as char;
    let (step, mut octave) = match ch {
        'A'..='G' => (ch, 4i8),
        'a'..='g' => (ch.to_ascii_uppercase(), 5i8),
        _ => {
            *i = start;
            return None;
        }
    };
    *i += 1;
    while *i < bytes.len() {
        match bytes[*i] {
            b'\'' => {
                octave += 1;
                *i += 1;
            }
            b',' => {
                octave -= 1;
                *i += 1;
            }
            _ => break,
        }
    }
    let alter = acc_override.unwrap_or_else(|| key_acc[step_index(step)]);
    let mult = parse_abc_duration(bytes, i);
    Some((step_alter_oct_to_midi(step, alter, octave), mult))
}

fn parse_abc_duration(bytes: &[u8], i: &mut usize) -> f64 {
    let mut num = 0u64;
    let mut has_num = false;
    while *i < bytes.len() && bytes[*i].is_ascii_digit() {
        has_num = true;
        num = num.saturating_mul(10).saturating_add(u64::from(bytes[*i] - b'0'));
        *i += 1;
    }
    let n = if has_num && num > 0 { num as f64 } else { 1.0 };
    if *i < bytes.len() && bytes[*i] == b'/' {
        let mut slashes = 0u32;
        while *i < bytes.len() && bytes[*i] == b'/' {
            slashes += 1;
            *i += 1;
        }
        let mut den = 0u64;
        let mut has_den = false;
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            has_den = true;
            den = den.saturating_mul(10).saturating_add(u64::from(bytes[*i] - b'0'));
            *i += 1;
        }
        let d = if has_den && den > 0 {
            den as f64
        } else {
            f64::from(1u32 << slashes.min(5))
        };
        (n / d).clamp(0.0625, 16.0)
    } else {
        n.clamp(0.0625, 16.0)
    }
}

#[expect(clippy::too_many_lines, reason = "GNU LilyPond score/header/staff/pitch parser")]
fn parse_lilypond(bytes: &[u8]) -> Result<MusicDoc> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Error::codec("ly", "LilyPond file is not valid UTF-8"))?;
    let mut doc = MusicDoc::new("score");

    // Extract title & composer from \header
    for line in text.lines() {
        let t = line.split('%').next().unwrap_or("").trim();
        if let Some(rest) = t.strip_prefix("title")
            && let Some(q) = extract_quoted(rest)
        {
            doc.title = Some(q);
        }
        if let Some(rest) = t.strip_prefix("composer")
            && let Some(q) = extract_quoted(rest)
        {
            doc.composer = Some(q);
        }
        if let Some(idx) = t.find("\\tempo") {
            let after = &t[idx + 6..];
            if let Some(eq) = after.find('=') {
                let bpm_tok = after[eq + 1..]
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches(|c: char| !c.is_ascii_digit() && c != '.');
                if let Ok(bpm) = bpm_tok.parse::<f64>()
                    && bpm.is_finite()
                {
                    doc.tempos = vec![TempoEvent { tick: 0, bpm }];
                }
            }
        }
        if let Some(idx) = t.find("\\time") {
            let after = t[idx + 5..].trim();
            if let Some(tok) = after.split_whitespace().next()
                && let Some((a, b)) = tok.split_once('/')
                && let (Ok(num), Ok(den)) = (a.parse::<u8>(), b.parse::<u8>())
            {
                doc.time_num = num;
                doc.time_den = den;
            }
        }
        if let Some(idx) = t.find("\\key") {
            let parts: Vec<&str> = t[idx + 4..].split_whitespace().take(2).collect();
            if let Some(&root) = parts.first() {
                let minor = parts.get(1).is_some_and(|m| m.contains("minor"));
                let key_str = format!(
                    "{}{}",
                    lily_root_to_key(root),
                    if minor { "m" } else { "" }
                );
                let (f, m) = parse_key_name(&key_str);
                doc.key_fifths = f;
                doc.key_minor = m;
            }
        }
    }

    // Remove line comments and parse note blocks (one track per \new Staff or single default track)
    let stripped: String = text
        .lines()
        .map(|l| l.split('%').next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");

    let mut staff_blocks: Vec<(String, Option<u8>)> = Vec::new();
    let mut search_from = 0usize;
    while let Some(rel) = stripped[search_from..].find("\\new Staff") {
        let start = search_from + rel;
        if let Some(brace_rel) = stripped[start..].find('{') {
            let bstart = start + brace_rel;
            let rel_ref = extract_lily_relative_ref(&stripped[start..bstart]);
            if let Some(bend) = find_matching_brace(&stripped, bstart) {
                staff_blocks.push((stripped[bstart + 1..bend].to_owned(), rel_ref));
                search_from = bend + 1;
                continue;
            }
        }
        break;
    }
    if staff_blocks.is_empty() {
        // Fallback: take content inside \relative ... { ... } or entire stripped body
        if let Some(rel) = stripped.find("\\relative")
            && let Some(br) = stripped[rel..].find('{')
            && let Some(end) = find_matching_brace(&stripped, rel + br)
        {
            let rel_ref = extract_lily_relative_ref(&stripped[rel..rel + br]).or(Some(60));
            staff_blocks.push((stripped[rel + br + 1..end].to_owned(), rel_ref));
        } else {
            staff_blocks.push((stripped, None));
        }
    }

    for (idx, (block, mut rel_prev)) in staff_blocks.iter().cloned().enumerate() {
        let ch = (idx % 15) as u8;
        let mut tr = MusicTrack {
            name: format!("Staff {}", idx + 1),
            channel: if ch >= 9 { ch + 1 } else { ch },
            program: 0,
            notes: Vec::new(),
        };
        let mut tick = 0u64;
        let mut last_dur_ticks = u64::from(doc.ppq); // quarter note default
        let tokens = tokenize_lilypond(&block);
        let mut ti = 0usize;
        while ti < tokens.len() {
            let tok = &tokens[ti];
            if tok.starts_with('\\') {
                if tok == "\\relative" {
                    if let Some(next_tok) = tokens.get(ti + 1)
                        && let Some((ref_p, _)) = parse_lily_pitch(next_tok)
                    {
                        rel_prev = Some(ref_p);
                        ti += 2;
                    } else {
                        rel_prev = Some(60);
                        ti += 1;
                    }
                    continue;
                }
                // Skip commands like \clef treble, \key c \major, \time 4/4, \tempo 4 = 120
                if matches!(tok.as_str(), "\\clef" | "\\time" | "\\override") {
                    ti += 2;
                } else if tok == "\\key" {
                    ti += 3;
                } else if tok == "\\tempo" {
                    ti += 4;
                } else {
                    ti += 1;
                }
                continue;
            }
            if tok.starts_with('<') && tok.ends_with('>') {
                let inner = &tok[1..tok.len() - 1];
                let mut chord_pitches = Vec::new();
                let mut chord_prev = rel_prev;
                for (ci, sub) in inner.split_whitespace().enumerate() {
                    if let Some((p, _)) = parse_lily_pitch_with_rel(sub, chord_prev) {
                        chord_pitches.push(p);
                        if ci == 0 && rel_prev.is_some() {
                            rel_prev = Some(p);
                        }
                        if chord_prev.is_some() {
                            chord_prev = Some(p);
                        }
                    }
                }
                // Check trailing duration if attached to next token or inside
                let dur = if ti + 1 < tokens.len()
                    && tokens[ti + 1]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_digit())
                {
                    ti += 1;
                    parse_lily_duration(&tokens[ti], doc.ppq).unwrap_or(last_dur_ticks)
                } else {
                    last_dur_ticks
                };
                last_dur_ticks = dur;
                for p in chord_pitches {
                    tr.notes.push(MusicNote {
                        start_tick: tick,
                        duration_ticks: dur,
                        pitch: p,
                        velocity: 88,
                        channel: tr.channel,
                    });
                }
                tick = tick.saturating_add(dur);
                ti += 1;
                continue;
            }
            if let Some(rest_tail) = tok.strip_prefix('r').or_else(|| tok.strip_prefix('R'))
                && (rest_tail.is_empty()
                    || rest_tail
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_digit() || c == '.'))
            {
                let dur = parse_lily_duration(rest_tail, doc.ppq).unwrap_or(last_dur_ticks);
                last_dur_ticks = dur;
                tick = tick.saturating_add(dur);
                ti += 1;
                continue;
            }
            if let Some((pitch, dur_tail)) = parse_lily_pitch_with_rel(tok, rel_prev) {
                if rel_prev.is_some() {
                    rel_prev = Some(pitch);
                }
                let dur = parse_lily_duration(dur_tail, doc.ppq).unwrap_or(last_dur_ticks);
                last_dur_ticks = dur;
                tr.notes.push(MusicNote {
                    start_tick: tick,
                    duration_ticks: dur,
                    pitch,
                    velocity: 92,
                    channel: tr.channel,
                });
                tick = tick.saturating_add(dur);
            }
            ti += 1;
        }
        if !tr.notes.is_empty() || staff_blocks.len() == 1 {
            doc.tracks.push(tr);
        }
    }

    if doc.tracks.is_empty() {
        return Err(Error::codec("ly", "LilyPond file contains no playable notes"));
    }
    Ok(doc)
}

fn find_matching_brace(s: &str, open_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, ch) in s[open_idx..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(open_idx + offset);
                }
            }
            _ => {}
        }
    }
    None
}

fn tokenize_lilypond(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() || matches!(bytes[i], b'|' | b'{' | b'}' | b'>' | b'~') {
            i += 1;
            continue;
        }
        if bytes[i] == b'<' {
            let start = i;
            while i < bytes.len() && bytes[i] != b'>' {
                i += 1;
            }
            if i < bytes.len() {
                i += 1;
            }
            out.push(s[start..i].to_owned());
            continue;
        }
        if bytes[i] == b'"' {
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                i += 1;
            }
            if i < bytes.len() {
                i += 1;
            }
            continue;
        }
        let start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && !matches!(bytes[i], b'|' | b'{' | b'}' | b'<' | b'>' | b'~')
        {
            i += 1;
        }
        if i == start {
            i += 1;
            continue;
        }
        out.push(s[start..i].to_owned());
    }
    out
}

fn extract_lily_relative_ref(header: &str) -> Option<u8> {
    let idx = header.find("\\relative")?;
    let after = header[idx + 9..].trim();
    let tok = after.split_whitespace().next()?;
    parse_lily_pitch(tok).map(|(p, _)| p).or(Some(60))
}

fn parse_lily_pitch_with_rel(tok: &str, rel_prev: Option<u8>) -> Option<(u8, &str)> {
    let Some(prev) = rel_prev else {
        return parse_lily_pitch(tok);
    };
    let mut chars = tok.chars();
    let first = chars.next()?;
    if !matches!(first, 'a'..='g') {
        return None;
    }
    let step = first.to_ascii_uppercase();
    let rest = &tok[1..];
    let (alter, after_acc) = if let Some(r) = rest.strip_prefix("isis") {
        (2i8, r)
    } else if let Some(r) = rest.strip_prefix("eses") {
        (-2i8, r)
    } else if let Some(r) = rest.strip_prefix("is") {
        (1i8, r)
    } else if let Some(r) = rest.strip_prefix("es") {
        (-1i8, r)
    } else if let Some(r) = rest.strip_prefix('s') {
        (1i8, r)
    } else if let Some(r) = rest.strip_prefix('f') {
        (-1i8, r)
    } else {
        (0i8, rest)
    };
    let mut oct_shift = 0i8;
    let mut idx = 0usize;
    for ch in after_acc.chars() {
        match ch {
            '\'' => {
                oct_shift += 1;
                idx += 1;
            }
            ',' => {
                oct_shift -= 1;
                idx += 1;
            }
            _ => break,
        }
    }
    let dur_tail = &after_acc[idx..];
    if !dur_tail.is_empty()
        && !dur_tail
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == '.')
    {
        return None;
    }
    let prev_oct = (i16::from(prev / 12) - 1) as i8;
    let base = i16::from(step_alter_oct_to_midi(step, alter, prev_oct));
    let mut best = base;
    for cand in [base - 12, base, base + 12] {
        if (cand - i16::from(prev)).abs() < (best - i16::from(prev)).abs() {
            best = cand;
        }
    }
    let final_pitch = (best + i16::from(oct_shift) * 12).clamp(0, 127) as u8;
    Some((final_pitch, dur_tail))
}

fn parse_lily_pitch(tok: &str) -> Option<(u8, &str)> {
    let mut chars = tok.chars();
    let first = chars.next()?;
    if !matches!(first, 'a'..='g') {
        return None;
    }
    let step = first.to_ascii_uppercase();
    let rest = &tok[1..];
    let (alter, after_acc) = if let Some(r) = rest.strip_prefix("isis") {
        (2i8, r)
    } else if let Some(r) = rest.strip_prefix("eses") {
        (-2i8, r)
    } else if let Some(r) = rest.strip_prefix("is") {
        (1i8, r)
    } else if let Some(r) = rest.strip_prefix("es") {
        (-1i8, r)
    } else if let Some(r) = rest.strip_prefix('s') {
        (1i8, r)
    } else if let Some(r) = rest.strip_prefix('f') {
        (-1i8, r)
    } else {
        (0i8, rest)
    };
    let mut octave = 3i8; // LilyPond absolute `c` = C3, `c'` = C4 (middle C)
    let mut idx = 0usize;
    for ch in after_acc.chars() {
        match ch {
            '\'' => {
                octave += 1;
                idx += 1;
            }
            ',' => {
                octave -= 1;
                idx += 1;
            }
            _ => break,
        }
    }
    let dur_tail = &after_acc[idx..];
    if !dur_tail.is_empty()
        && !dur_tail
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == '.')
    {
        return None;
    }
    Some((step_alter_oct_to_midi(step, alter, octave), dur_tail))
}

fn parse_lily_duration(s: &str, ppq: u16) -> Option<u64> {
    if s.is_empty() {
        return None;
    }
    let digits_end = s
        .bytes()
        .take_while(u8::is_ascii_digit)
        .count();
    if digits_end == 0 {
        return None;
    }
    let denom = s[..digits_end].parse::<u64>().ok()?;
    if denom == 0 || denom > 128 {
        return None;
    }
    let mut ticks = (u64::from(ppq) * 4 / denom).max(1);
    let dots = s[digits_end..].bytes().filter(|&b| b == b'.').count();
    let mut add = ticks / 2;
    for _ in 0..dots.min(2) {
        ticks = ticks.saturating_add(add);
        add /= 2;
    }
    Some(ticks)
}

fn lily_root_to_key(root: &str) -> String {
    let r = root.to_ascii_lowercase();
    let mut out = String::new();
    if let Some(c) = r.chars().next() {
        out.push(c.to_ascii_uppercase());
        if r.contains("is") || r.ends_with('s') {
            out.push('#');
        } else if r.contains("es") || r.ends_with('f') {
            out.push('b');
        }
    }
    out
}

fn extract_quoted(s: &str) -> Option<String> {
    let start = s.find('"')?;
    let rest = &s[start + 1..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

#[expect(clippy::too_many_lines, reason = "ChordPro directive, chord-voicing, and lyric parser")]
fn parse_chordpro(bytes: &[u8]) -> Result<MusicDoc> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Error::codec("cho", "ChordPro file is not valid UTF-8"))?;
    let mut doc = MusicDoc::new("lead-sheet");
    let mut chord_track = MusicTrack {
        name: "Acoustic Guitar".to_owned(),
        channel: 0,
        program: 24, // Acoustic Guitar (nylon)
        notes: Vec::new(),
    };
    let mut bass_track = MusicTrack {
        name: "Bass".to_owned(),
        channel: 1,
        program: 32, // Acoustic Bass
        notes: Vec::new(),
    };

    let mut tick = 0u64;
    let beat_ticks = u64::from(doc.ppq);
    let mut capo = 0i8;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('{') && line.ends_with('}') {
            let inner = &line[1..line.len() - 1];
            if let Some((k, v)) = inner.split_once(':') {
                let key = k.trim().to_ascii_lowercase();
                let val = v.trim();
                match key.as_str() {
                    "title" | "t" => doc.title = Some(val.to_owned()),
                    "artist" | "subtitle" | "st" | "composer" => {
                        if doc.composer.is_none() {
                            doc.composer = Some(val.to_owned());
                        }
                    }
                    "key" => {
                        let (f, m) = parse_key_name(val);
                        doc.key_fifths = f;
                        doc.key_minor = m;
                    }
                    "tempo" => {
                        if let Ok(bpm) = val.parse::<f64>()
                            && bpm.is_finite()
                        {
                            doc.tempos = vec![TempoEvent { tick: 0, bpm }];
                        }
                    }
                    "capo" => {
                        if let Ok(c) = val.parse::<i8>() {
                            capo = c.clamp(-12, 12);
                        }
                    }
                    _ => {}
                }
            }
            continue;
        }

        // Parse inline [Chord]lyric segments
        let mut cursor = line;
        let mut line_lyrics = String::new();
        let line_start_tick = tick;
        while let Some(open) = cursor.find('[') {
            line_lyrics.push_str(&cursor[..open]);
            let after_open = &cursor[open + 1..];
            if let Some(close) = after_open.find(']') {
                let sym = after_open[..close].trim();
                if !sym.is_empty() {
                    let transposed = if capo == 0 {
                        sym.to_owned()
                    } else {
                        transpose_chord_symbol(sym, capo)
                    };
                    doc.chords.push(ChordEvent {
                        tick,
                        symbol: transposed.clone(),
                    });
                    let voicing = voice_chord_symbol(&transposed);
                    if let Some(&root) = voicing.first() {
                        bass_track.notes.push(MusicNote {
                            start_tick: tick,
                            duration_ticks: beat_ticks * 2,
                            pitch: root.saturating_sub(12).max(28),
                            velocity: 84,
                            channel: 1,
                        });
                    }
                    for &p in &voicing {
                        chord_track.notes.push(MusicNote {
                            start_tick: tick,
                            duration_ticks: beat_ticks * 2,
                            pitch: p,
                            velocity: 82,
                            channel: 0,
                        });
                    }
                    tick = tick.saturating_add(beat_ticks * 2);
                }
                cursor = &after_open[close + 1..];
            } else {
                line_lyrics.push_str(cursor);
                cursor = "";
                break;
            }
        }
        line_lyrics.push_str(cursor);
        let cleaned_lyric = line_lyrics.trim();
        if !cleaned_lyric.is_empty() {
            doc.lyrics.push(LyricEvent {
                tick: line_start_tick,
                text: cleaned_lyric.to_owned(),
            });
            if tick == line_start_tick {
                tick = tick.saturating_add(beat_ticks * 4);
            }
        }
    }

    if !chord_track.notes.is_empty() {
        doc.tracks.push(chord_track);
    }
    if !bass_track.notes.is_empty() {
        doc.tracks.push(bass_track);
    }
    if doc.tracks.is_empty() {
        // Ensure lead sheet with only lyrics/headers still has a valid track
        doc.tracks.push(MusicTrack {
            name: "Lead Sheet".to_owned(),
            channel: 0,
            program: 0,
            notes: vec![MusicNote {
                start_tick: 0,
                duration_ticks: beat_ticks,
                pitch: 60,
                velocity: 80,
                channel: 0,
            }],
        });
    }
    Ok(doc)
}

#[expect(clippy::too_many_lines, reason = "RTTTL header and note sequence parser")]
fn parse_rtttl(bytes: &[u8]) -> Result<MusicDoc> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Error::codec("rtttl", "RTTTL file is not valid UTF-8"))?;
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .ok_or_else(|| Error::codec("rtttl", "empty RTTTL file"))?;
    let parts: Vec<&str> = line.split(':').collect();
    if parts.len() != 3 {
        return Err(Error::codec(
            "rtttl",
            "RTTTL must have 3 colon-separated sections (name:defaults:notes)",
        ));
    }

    let mut doc = MusicDoc::new("ringtone");
    doc.title = Some(parts[0].trim().to_owned());

    let mut def_dur = 4u64;
    let mut def_oct = 5i8;
    let mut bpm = 120.0f64;
    for kv in parts[1].split(',') {
        let kv = kv.trim().to_ascii_lowercase();
        if let Some(v) = kv.strip_prefix("d=")
            && let Ok(d) = v.parse::<u64>()
            && matches!(d, 1 | 2 | 4 | 8 | 16 | 32)
        {
            def_dur = d;
        } else if let Some(v) = kv.strip_prefix("o=")
            && let Ok(o) = v.parse::<i8>()
            && (3..=7).contains(&o)
        {
            def_oct = o;
        } else if let Some(v) = kv.strip_prefix("b=")
            && let Ok(b) = v.parse::<f64>()
            && b.is_finite()
        {
            bpm = b.clamp(25.0, 360.0);
        }
    }
    doc.tempos = vec![TempoEvent { tick: 0, bpm }];

    let mut notes = Vec::new();
    let mut tick = 0u64;
    for raw_tok in parts[2].split(',') {
        let tok = raw_tok.trim().to_ascii_lowercase();
        if tok.is_empty() {
            continue;
        }
        let b = tok.as_bytes();
        let mut i = 0usize;
        let mut dur = 0u64;
        while i < b.len() && b[i].is_ascii_digit() {
            dur = dur.saturating_mul(10).saturating_add(u64::from(b[i] - b'0'));
            i += 1;
        }
        let denom = if matches!(dur, 1 | 2 | 4 | 8 | 16 | 32) {
            dur
        } else {
            def_dur
        };
        if i >= b.len() {
            continue;
        }
        let note_ch = b[i] as char;
        i += 1;
        let mut alter = 0i8;
        if i < b.len() && b[i] == b'#' {
            alter = 1;
            i += 1;
        }
        let mut dotted = false;
        let mut oct = def_oct;
        while i < b.len() {
            if b[i] == b'.' {
                dotted = true;
            } else if b[i].is_ascii_digit() {
                oct = ((b[i] - b'0') as i8).clamp(3, 8);
            }
            i += 1;
        }
        let mut step_ticks = (u64::from(doc.ppq) * 4 / denom).max(1);
        if dotted {
            step_ticks = step_ticks.saturating_add(step_ticks / 2);
        }
        if note_ch != 'p' && matches!(note_ch, 'a'..='g') {
            let pitch = step_alter_oct_to_midi(note_ch.to_ascii_uppercase(), alter, oct);
            notes.push(MusicNote {
                start_tick: tick,
                duration_ticks: step_ticks,
                pitch,
                velocity: 100,
                channel: 0,
            });
        }
        tick = tick.saturating_add(step_ticks);
    }

    doc.tracks.push(MusicTrack {
        name: doc.title.clone().unwrap_or_else(|| "Ringtone".to_owned()),
        channel: 0,
        program: 80, // Lead 1 (square)
        notes,
    });
    Ok(doc)
}

#[expect(clippy::too_many_lines, reason = "multi-channel MML chiptune token parser")]
fn parse_mml(bytes: &[u8]) -> Result<MusicDoc> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Error::codec("mml", "MML file is not valid UTF-8"))?;
    let mut doc = MusicDoc::new("chiptune");

    let mut body_lines = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("#TITLE") {
            doc.title = Some(rest.trim().to_owned());
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("#COMPOSER") {
            doc.composer = Some(rest.trim().to_owned());
            continue;
        }
        if trimmed.starts_with("; Export2 MML") || trimmed.starts_with("//") {
            continue;
        }
        body_lines.push(trimmed);
    }
    let joined = body_lines.join(" ");
    let channel_streams: Vec<&str> = joined
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if channel_streams.is_empty() {
        return Err(Error::codec("mml", "empty MML score"));
    }

    for (idx, stream) in channel_streams.iter().enumerate().take(MAX_TRACKS) {
        let ch = (idx % 15) as u8;
        let mut tr = MusicTrack {
            name: format!("Channel {}", idx + 1),
            channel: if ch >= 9 { ch + 1 } else { ch },
            program: if idx == 0 { 80 } else { 81 }, // Square / Saw lead
            notes: Vec::new(),
        };
        let mut tick = 0u64;
        let mut octave = 4i8;
        let mut def_len = 4u64;
        let mut velocity = 96u8;
        let b = stream.as_bytes();
        let mut i = 0usize;

        while i < b.len() {
            let c = (b[i] as char).to_ascii_lowercase();
            i += 1;
            match c {
                't' => {
                    let v = read_mml_number(b, &mut i);
                    if (20..=360).contains(&v) {
                        doc.tempos.push(TempoEvent {
                            tick,
                            bpm: v as f64,
                        });
                    }
                }
                'l' => {
                    let v = read_mml_number(b, &mut i);
                    if (1..=64).contains(&v) {
                        def_len = v;
                    }
                }
                'o' => {
                    let v = read_mml_number(b, &mut i);
                    if (1..=8).contains(&v) {
                        octave = v as i8;
                    }
                }
                '>' => octave = (octave + 1).min(8),
                '<' => octave = (octave - 1).max(1),
                'v' => {
                    let v = read_mml_number(b, &mut i);
                    velocity = if v <= 15 {
                        ((v * 8).clamp(8, 127)) as u8
                    } else {
                        v.clamp(1, 127) as u8
                    };
                }
                'r' | 'p' => {
                    let denom = read_mml_number_or(b, &mut i, def_len);
                    let mut dur = (u64::from(doc.ppq) * 4 / denom.max(1)).max(1);
                    while i < b.len() && b[i] == b'.' {
                        dur = dur.saturating_add(dur / 2);
                        i += 1;
                    }
                    tick = tick.saturating_add(dur);
                }
                'a'..='g' => {
                    let mut alter = 0i8;
                    if i < b.len() && matches!(b[i], b'+' | b'#') {
                        alter = 1;
                        i += 1;
                    } else if i < b.len() && b[i] == b'-' {
                        alter = -1;
                        i += 1;
                    }
                    let denom = read_mml_number_or(b, &mut i, def_len);
                    let mut dur = (u64::from(doc.ppq) * 4 / denom.max(1)).max(1);
                    while i < b.len() && b[i] == b'.' {
                        dur = dur.saturating_add(dur / 2);
                        i += 1;
                    }
                    let pitch = step_alter_oct_to_midi(c.to_ascii_uppercase(), alter, octave);
                    tr.notes.push(MusicNote {
                        start_tick: tick,
                        duration_ticks: dur,
                        pitch,
                        velocity,
                        channel: tr.channel,
                    });
                    tick = tick.saturating_add(dur);
                }
                _ => {}
            }
        }
        doc.tracks.push(tr);
    }

    Ok(doc)
}

fn read_mml_number(b: &[u8], i: &mut usize) -> u64 {
    let mut val = 0u64;
    while *i < b.len() && b[*i].is_ascii_digit() {
        val = val.saturating_mul(10).saturating_add(u64::from(b[*i] - b'0'));
        *i += 1;
    }
    val
}

fn read_mml_number_or(b: &[u8], i: &mut usize, fallback: u64) -> u64 {
    let start = *i;
    let val = read_mml_number(b, i);
    if *i == start || val == 0 {
        fallback
    } else {
        val.min(64)
    }
}

#[expect(clippy::too_many_lines, reason = "standard midicsv row parser")]
fn parse_midcsv(bytes: &[u8]) -> Result<MusicDoc> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Error::codec("midcsv", "Midicsv file is not valid UTF-8"))?;
    let mut doc = MusicDoc::new("event-log");
    doc.tempos.clear();

    let mut tracks_by_id: BTreeMap<usize, MusicTrack> = BTreeMap::new();
    let mut active: HashMap<(usize, u8, u8), Vec<(u64, u8)>> = HashMap::new();
    let mut max_tick = 0u64;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.splitn(6, ',').map(str::trim).collect();
        if cols.len() < 3 {
            continue;
        }
        let Ok(track_id) = cols[0].parse::<usize>() else {
            continue;
        };
        let Ok(tick) = cols[1].parse::<u64>() else {
            continue;
        };
        max_tick = max_tick.max(tick);
        let ev = cols[2].to_ascii_lowercase();
        match ev.as_str() {
            "header" if cols.len() >= 6 => {
                if let Ok(ppq) = cols[5].parse::<u16>()
                    && ppq > 0
                {
                    doc.ppq = ppq;
                }
            }
            "title_t" if cols.len() >= 4 => {
                let s = cols[3].trim_matches('"').to_owned();
                if !s.is_empty() {
                    if doc.title.is_none() && track_id <= 1 {
                        doc.title = Some(s.clone());
                    }
                    let tr = tracks_by_id
                        .entry(track_id)
                        .or_insert_with(|| MusicTrack {
                            name: s.clone(),
                            channel: 0,
                            program: 0,
                            notes: Vec::new(),
                        });
                    tr.name = s;
                }
            }
            "tempo" if cols.len() >= 4 => {
                if let Ok(us) = cols[3].parse::<u32>()
                    && us > 0
                {
                    doc.tempos.push(TempoEvent {
                        tick,
                        bpm: 60_000_000.0 / f64::from(us),
                    });
                }
            }
            "time_signature" if cols.len() >= 5 => {
                if let (Ok(num), Ok(den_pow)) = (cols[3].parse::<u8>(), cols[4].parse::<u32>()) {
                    doc.time_num = num;
                    doc.time_den = 1u8.checked_shl(den_pow.min(5)).unwrap_or(4);
                }
            }
            "key_signature" if cols.len() >= 5 => {
                if let Ok(f) = cols[3].parse::<i8>() {
                    doc.key_fifths = f;
                    doc.key_minor = cols[4].trim_matches('"').eq_ignore_ascii_case("minor");
                }
            }
            "program_c" if cols.len() >= 5 => {
                if let (Ok(ch), Ok(prog)) = (cols[3].parse::<u8>(), cols[4].parse::<u8>()) {
                    let tr = tracks_by_id.entry(track_id).or_insert_with(|| MusicTrack {
                        name: format!("Track {track_id}"),
                        channel: ch.min(15),
                        program: prog.min(127),
                        notes: Vec::new(),
                    });
                    tr.channel = ch.min(15);
                    tr.program = prog.min(127);
                }
            }
            "note_on_c" if cols.len() >= 6 => {
                let ch = cols[3].parse::<u8>().unwrap_or(0).min(15);
                let pitch = cols[4].parse::<u8>().unwrap_or(60).min(127);
                let vel = cols[5].parse::<u8>().unwrap_or(0).min(127);
                if vel > 0 {
                    active.entry((track_id, ch, pitch)).or_default().push((tick, vel));
                    let tr = tracks_by_id.entry(track_id).or_insert_with(|| MusicTrack {
                        name: format!("Track {track_id}"),
                        channel: ch,
                        program: 0,
                        notes: Vec::new(),
                    });
                    if tr.notes.is_empty() {
                        tr.channel = ch;
                    }
                } else if let Some(stack) = active.get_mut(&(track_id, ch, pitch))
                    && let Some((st, v)) = stack.pop()
                    && let Some(tr) = tracks_by_id.get_mut(&track_id)
                {
                    tr.notes.push(MusicNote {
                        start_tick: st,
                        duration_ticks: tick.saturating_sub(st).max(1),
                        pitch,
                        velocity: v,
                        channel: ch,
                    });
                }
            }
            "note_off_c" if cols.len() >= 5 => {
                let ch = cols[3].parse::<u8>().unwrap_or(0).min(15);
                let pitch = cols[4].parse::<u8>().unwrap_or(60).min(127);
                if let Some(stack) = active.get_mut(&(track_id, ch, pitch))
                    && let Some((st, v)) = stack.pop()
                    && let Some(tr) = tracks_by_id.get_mut(&track_id)
                {
                    tr.notes.push(MusicNote {
                        start_tick: st,
                        duration_ticks: tick.saturating_sub(st).max(1),
                        pitch,
                        velocity: v,
                        channel: ch,
                    });
                }
            }
            "lyric_t" | "text_t" if cols.len() >= 4 => {
                let s = cols[3].trim_matches('"').to_owned();
                if !s.is_empty() {
                    doc.lyrics.push(LyricEvent { tick, text: s });
                }
            }
            _ => {}
        }
    }

    for ((tid, ch, pitch), stack) in active {
        if let Some(tr) = tracks_by_id.get_mut(&tid) {
            for (st, v) in stack {
                tr.notes.push(MusicNote {
                    start_tick: st,
                    duration_ticks: max_tick.saturating_sub(st).max(u64::from(doc.ppq) / 2),
                    pitch,
                    velocity: v,
                    channel: ch,
                });
            }
        }
    }

    for (_, tr) in tracks_by_id {
        if !tr.notes.is_empty() {
            doc.tracks.push(tr);
        }
    }
    if doc.tempos.is_empty() {
        doc.tempos.push(TempoEvent {
            tick: 0,
            bpm: 120.0,
        });
    }
    Ok(doc)
}

// ============================================================================
// Serializers
// ============================================================================

fn encode_midi(doc: &MusicDoc) -> Vec<u8> {
    let mut chunks: Vec<Vec<u8>> = Vec::new();

    // Track 0: Master tempo, time signature, key signature, title, and lyrics
    let mut meta_events: Vec<(u64, Vec<u8>)> = Vec::new();
    if let Some(ref title) = doc.title {
        let mut ev = vec![0xFF, 0x03];
        write_vlq(&mut ev, title.len() as u64);
        ev.extend_from_slice(title.as_bytes());
        meta_events.push((0, ev));
    }
    let den_pow = match doc.time_den {
        1 => 0,
        2 => 1,
        8 => 3,
        16 => 4,
        32 => 5,
        _ => 2,
    };
    meta_events.push((0, vec![0xFF, 0x58, 0x04, doc.time_num, den_pow, 24, 8]));
    meta_events.push((
        0,
        vec![
            0xFF,
            0x59,
            0x02,
            doc.key_fifths as u8,
            u8::from(doc.key_minor),
        ],
    ));
    for t in &doc.tempos {
        let us = (60_000_000.0 / t.bpm.clamp(20.0, 360.0)).round() as u32;
        meta_events.push((
            t.tick,
            vec![
                0xFF,
                0x51,
                0x03,
                ((us >> 16) & 0xFF) as u8,
                ((us >> 8) & 0xFF) as u8,
                (us & 0xFF) as u8,
            ],
        ));
    }
    for l in &doc.lyrics {
        let mut ev = vec![0xFF, 0x05];
        write_vlq(&mut ev, l.text.len() as u64);
        ev.extend_from_slice(l.text.as_bytes());
        meta_events.push((l.tick, ev));
    }
    meta_events.sort_by_key(|(tick, _)| *tick);
    chunks.push(pack_midi_track(&meta_events));

    for tr in &doc.tracks {
        let mut evs: Vec<(u64, u8, Vec<u8>)> = Vec::new();
        if !tr.name.is_empty() {
            let mut ev = vec![0xFF, 0x03];
            write_vlq(&mut ev, tr.name.len() as u64);
            ev.extend_from_slice(tr.name.as_bytes());
            evs.push((0, 0, ev));
        }
        evs.push((0, 1, vec![0xC0 | (tr.channel & 0x0F), tr.program & 0x7F]));
        for n in &tr.notes {
            let ch = n.channel & 0x0F;
            evs.push((n.start_tick, 3, vec![0x90 | ch, n.pitch & 0x7F, n.velocity.clamp(1, 127)]));
            evs.push((
                n.start_tick.saturating_add(n.duration_ticks),
                2,
                vec![0x80 | ch, n.pitch & 0x7F, 0],
            ));
        }
        evs.sort_by_key(|(tick, order, _)| (*tick, *order));
        let plain: Vec<(u64, Vec<u8>)> = evs.into_iter().map(|(t, _, b)| (t, b)).collect();
        chunks.push(pack_midi_track(&plain));
    }

    let mut out = Vec::new();
    out.extend_from_slice(b"MThd");
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes()); // Type 1 multi-track
    out.extend_from_slice(&(chunks.len() as u16).to_be_bytes());
    out.extend_from_slice(&doc.ppq.to_be_bytes());
    for chunk in chunks {
        out.extend_from_slice(b"MTrk");
        out.extend_from_slice(&(chunk.len() as u32).to_be_bytes());
        out.extend_from_slice(&chunk);
    }
    out
}

fn pack_midi_track(events: &[(u64, Vec<u8>)]) -> Vec<u8> {
    let mut data = Vec::new();
    let mut prev_tick = 0u64;
    for (tick, payload) in events {
        let delta = tick.saturating_sub(prev_tick);
        prev_tick = *tick;
        write_vlq(&mut data, delta);
        data.extend_from_slice(payload);
    }
    data.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]); // End of Track
    data
}

#[expect(clippy::too_many_lines, reason = "MusicXML 4.0 score-partwise measure serializer")]
fn encode_musicxml(doc: &MusicDoc) -> String {
    let mut s = String::new();
    s.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    s.push_str("<score-partwise version=\"4.0\">\n");
    if let Some(ref title) = doc.title {
        let _ = writeln!(s, "  <work><work-title>{}</work-title></work>", escape_xml(title));
    }
    if let Some(ref comp) = doc.composer {
        let _ = writeln!(
            s,
            "  <identification><creator type=\"composer\">{}</creator></identification>",
            escape_xml(comp)
        );
    }
    s.push_str("  <part-list>\n");
    let track_count = doc.tracks.len().max(1);
    for i in 0..track_count {
        let name = doc
            .tracks
            .get(i)
            .map_or("Part 1", |t| t.name.as_str());
        let _ = writeln!(
            s,
            "    <score-part id=\"P{}\"><part-name>{}</part-name></score-part>",
            i + 1,
            escape_xml(name)
        );
    }
    s.push_str("  </part-list>\n");

    let divs = u64::from(doc.ppq);
    let measure_ticks = (divs * 4 * u64::from(doc.time_num)) / u64::from(doc.time_den.max(1));
    let total_ticks = doc.total_ticks().max(measure_ticks);
    let total_measures = total_ticks.div_ceil(measure_ticks.max(1)).clamp(1, 512);

    for i in 0..track_count {
        let _ = writeln!(s, "  <part id=\"P{}\">", i + 1);
        let notes = doc.tracks.get(i).map_or(&[][..], |t| t.notes.as_slice());
        for m in 0..total_measures {
            let m_start = m * measure_ticks;
            let m_end = m_start + measure_ticks;
            let _ = writeln!(s, "    <measure number=\"{}\">", m + 1);
            if m == 0 {
                let mode = if doc.key_minor { "minor" } else { "major" };
                let _ = writeln!(
                    s,
                    "      <attributes><divisions>{divs}</divisions><key><fifths>{}</fifths><mode>{mode}</mode></key><time><beats>{}</beats><beat-type>{}</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>",
                    doc.key_fifths, doc.time_num, doc.time_den
                );
                let _ = writeln!(
                    s,
                    "      <direction placement=\"above\"><sound tempo=\"{:.2}\"/></direction>",
                    doc.initial_bpm()
                );
            }
            let mut m_notes: Vec<&MusicNote> = notes
                .iter()
                .filter(|n| n.start_tick >= m_start && n.start_tick < m_end)
                .collect();
            m_notes.sort_by_key(|n| (n.start_tick, n.pitch));

            let mut cursor = m_start;
            let mut prev_start: Option<u64> = None;
            if m_notes.is_empty() {
                let _ = writeln!(
                    s,
                    "      <note><rest/><duration>{measure_ticks}</duration><type>whole</type></note>"
                );
            } else {
                for n in m_notes {
                    let is_chord = prev_start == Some(n.start_tick);
                    if !is_chord && n.start_tick > cursor {
                        let gap = n.start_tick - cursor;
                        let rtype = ticks_to_xml_note_type(gap, divs);
                        let _ = writeln!(
                            s,
                            "      <note><rest/><duration>{gap}</duration><type>{rtype}</type></note>"
                        );
                        cursor = n.start_tick;
                    }
                    let (step, alter, oct) = midi_to_step_alter_oct(n.pitch);
                    let dur = n.duration_ticks.min(m_end.saturating_sub(n.start_tick)).max(1);
                    let ntype = ticks_to_xml_note_type(dur, divs);
                    let chord_tag = if is_chord { "<chord/>" } else { "" };
                    let alter_tag = if alter != 0 {
                        format!("<alter>{alter}</alter>")
                    } else {
                        String::new()
                    };
                    let _ = writeln!(
                        s,
                        "      <note>{chord_tag}<pitch><step>{step}</step>{alter_tag}<octave>{oct}</octave></pitch><duration>{dur}</duration><type>{ntype}</type></note>"
                    );
                    if !is_chord {
                        cursor = n.start_tick.saturating_add(dur);
                    }
                    prev_start = Some(n.start_tick);
                }
            }
            s.push_str("    </measure>\n");
        }
        s.push_str("  </part>\n");
    }
    s.push_str("</score-partwise>\n");
    s
}

fn encode_mxl(doc: &MusicDoc) -> Vec<u8> {
    let container_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<container>\n  <rootfiles>\n    <rootfile full-path=\"score.musicxml\" media-type=\"application/vnd.recordare.musicxml+xml\"/>\n  </rootfiles>\n</container>\n";
    let score_xml = encode_musicxml(doc);
    let files: Vec<(String, &[u8])> = vec![
        ("META-INF/container.xml".to_owned(), container_xml.as_bytes()),
        ("score.musicxml".to_owned(), score_xml.as_bytes()),
    ];
    encode_deflated_zip(&files)
}

fn encode_abc(doc: &MusicDoc) -> String {
    let mut s = String::new();
    s.push_str("X:1\n");
    let _ = writeln!(s, "T:{}", doc.title.as_deref().unwrap_or("Export2 Score"));
    if let Some(ref c) = doc.composer {
        let _ = writeln!(s, "C:{c}");
    }
    let _ = writeln!(s, "M:{}/{}", doc.time_num, doc.time_den);
    s.push_str("L:1/8\n");
    let _ = writeln!(s, "Q:1/4={:.0}", doc.initial_bpm());
    let key_short = key_short_abc(doc.key_fifths, doc.key_minor);
    let _ = writeln!(s, "K:{key_short}");

    let eighth = (u64::from(doc.ppq) / 2).max(1);
    let measure_ticks =
        (u64::from(doc.ppq) * 4 * u64::from(doc.time_num)) / u64::from(doc.time_den.max(1));

    for (ti, tr) in doc.tracks.iter().enumerate() {
        if doc.tracks.len() > 1 {
            let _ = writeln!(s, "V:{} name=\"{}\"", ti + 1, tr.name.replace('"', "'"));
        }
        let mut cursor = 0u64;
        let mut i = 0usize;
        let mut bar_accum = 0u64;
        while i < tr.notes.len() {
            let start = tr.notes[i].start_tick;
            if start > cursor {
                let gap = ((start - cursor) as f64 / (eighth as f64)).round().max(1.0) as u64;
                if gap == 1 {
                    s.push_str("z ");
                } else {
                    let _ = write!(s, "z{gap} ");
                }
                bar_accum += start - cursor;
            }
            let mut chord = vec![&tr.notes[i]];
            while i + 1 < tr.notes.len() && tr.notes[i + 1].start_tick == start {
                i += 1;
                chord.push(&tr.notes[i]);
            }
            let dur_ticks = chord[0].duration_ticks;
            let units = ((dur_ticks as f64) / (eighth as f64)).round().clamp(1.0, 16.0) as u64;
            let len_str = if units == 1 {
                String::new()
            } else {
                units.to_string()
            };
            if chord.len() == 1 {
                let _ = write!(s, "{}{len_str} ", midi_to_abc_pitch(chord[0].pitch));
            } else {
                s.push('[');
                for n in &chord {
                    s.push_str(&midi_to_abc_pitch(n.pitch));
                }
                let _ = write!(s, "]{len_str} ");
            }
            cursor = start.saturating_add(dur_ticks);
            bar_accum += dur_ticks;
            if bar_accum >= measure_ticks {
                s.push_str("| ");
                bar_accum %= measure_ticks.max(1);
            }
            i += 1;
        }
        s.push_str("|]\n");
    }
    if !doc.lyrics.is_empty() {
        let joined: Vec<&str> = doc.lyrics.iter().map(|l| l.text.as_str()).take(64).collect();
        let _ = writeln!(s, "w: {}", joined.join(" "));
    }
    s
}

fn encode_lilypond(doc: &MusicDoc) -> String {
    let mut s = String::new();
    s.push_str("\\version \"2.24.0\"\n\\header {\n");
    let _ = writeln!(
        s,
        "  title = \"{}\"",
        doc.title.as_deref().unwrap_or("Export2 Score").replace('"', "'")
    );
    if let Some(ref c) = doc.composer {
        let _ = writeln!(s, "  composer = \"{}\"", c.replace('"', "'"));
    }
    s.push_str("}\n\\score {\n  <<\n");

    let ppq = u64::from(doc.ppq).max(1);
    for tr in &doc.tracks {
        let _ = writeln!(s, "    \\new Staff {{");
        let _ = writeln!(
            s,
            "      \\tempo 4 = {:.0} \\time {}/{} \\key {} {}",
            doc.initial_bpm(),
            doc.time_num,
            doc.time_den,
            lily_key_root(doc.key_fifths, doc.key_minor),
            if doc.key_minor { "\\minor" } else { "\\major" }
        );
        s.push_str("      ");
        let mut cursor = 0u64;
        let mut i = 0usize;
        while i < tr.notes.len() {
            let start = tr.notes[i].start_tick;
            if start > cursor {
                let d = ticks_to_lily_dur(start - cursor, ppq);
                let _ = write!(s, "r{d} ");
            }
            let mut chord = vec![&tr.notes[i]];
            while i + 1 < tr.notes.len() && tr.notes[i + 1].start_tick == start {
                i += 1;
                chord.push(&tr.notes[i]);
            }
            let d = ticks_to_lily_dur(chord[0].duration_ticks, ppq);
            if chord.len() == 1 {
                let _ = write!(s, "{}{d} ", midi_to_lily_pitch(chord[0].pitch));
            } else {
                s.push('<');
                for (ci, n) in chord.iter().enumerate() {
                    if ci > 0 {
                        s.push(' ');
                    }
                    s.push_str(&midi_to_lily_pitch(n.pitch));
                }
                let _ = write!(s, ">{d} ");
            }
            cursor = start.saturating_add(chord[0].duration_ticks);
            i += 1;
        }
        s.push_str("\n    }\n");
    }
    s.push_str("  >>\n  \\layout {}\n  \\midi {}\n}\n");
    s
}

fn encode_chordpro(doc: &MusicDoc) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "{{title: {}}}",
        doc.title.as_deref().unwrap_or("Export2 Song")
    );
    if let Some(ref c) = doc.composer {
        let _ = writeln!(s, "{{artist: {c}}}");
    }
    let _ = writeln!(s, "{{key: {}}}", key_short_abc(doc.key_fifths, doc.key_minor));
    let _ = writeln!(s, "{{tempo: {:.0}}}", doc.initial_bpm());
    s.push('\n');

    if !doc.chords.is_empty() || !doc.lyrics.is_empty() {
        let mut events: Vec<(u64, bool, &str)> = Vec::new();
        for c in &doc.chords {
            events.push((c.tick, false, c.symbol.as_str()));
        }
        for l in &doc.lyrics {
            events.push((l.tick, true, l.text.as_str()));
        }
        events.sort_by_key(|&(t, is_lyr, _)| (t, is_lyr));
        let mut count_in_line = 0usize;
        for (_, is_lyr, txt) in events {
            if is_lyr {
                let _ = write!(s, "{txt} ");
            } else {
                let _ = write!(s, "[{txt}]");
            }
            count_in_line += 1;
            if count_in_line >= 8 {
                s.push('\n');
                count_in_line = 0;
            }
        }
        if count_in_line > 0 {
            s.push('\n');
        }
        return s;
    }

    // Infer chord symbols per measure from track notes!
    let measure_ticks =
        (u64::from(doc.ppq) * 4 * u64::from(doc.time_num)) / u64::from(doc.time_den.max(1));
    let total_measures = doc
        .total_ticks()
        .div_ceil(measure_ticks.max(1))
        .clamp(1, 128);
    for m in 0..total_measures {
        let m_start = m * measure_ticks;
        let m_end = m_start + measure_ticks;
        let mut pcs = Vec::new();
        for tr in &doc.tracks {
            if tr.channel == 9 {
                continue;
            }
            for n in &tr.notes {
                if n.start_tick >= m_start && n.start_tick < m_end {
                    pcs.push(n.pitch % 12);
                }
            }
        }
        let chord = infer_chord_from_pcs(&pcs);
        let _ = write!(s, "[{chord}] ");
        if (m + 1) % 4 == 0 {
            s.push('\n');
        }
    }
    s.push('\n');
    s
}

fn encode_rtttl(doc: &MusicDoc) -> String {
    let name: String = doc
        .title
        .as_deref()
        .unwrap_or("Export2")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == ' ')
        .take(24)
        .collect();
    let bpm = doc.initial_bpm().round().clamp(25.0, 360.0) as u32;
    let mut out = format!("{}:d=4,o=5,b={bpm}:", if name.is_empty() { "Export2" } else { &name });

    let Some(tr) = doc.tracks.iter().find(|t| t.channel != 9 && !t.notes.is_empty()) else {
        out.push_str("4c5,4e5,4g5,2c6\n");
        return out;
    };

    let ppq = u64::from(doc.ppq).max(1);
    let mut tokens = Vec::new();
    let mut cursor = 0u64;
    let mut i = 0usize;
    while i < tr.notes.len() && tokens.len() < 128 {
        let start = tr.notes[i].start_tick;
        if start > cursor {
            let d = ticks_to_rtttl_dur(start - cursor, ppq);
            tokens.push(format!("{d}p"));
        }
        // Take highest sounding pitch at `start` for monophonic melody extraction
        let mut best = &tr.notes[i];
        while i + 1 < tr.notes.len() && tr.notes[i + 1].start_tick == start {
            i += 1;
            if tr.notes[i].pitch > best.pitch {
                best = &tr.notes[i];
            }
        }
        let (step, alter, oct) = midi_to_step_alter_oct(best.pitch);
        let oct_clamped = oct.clamp(4, 7);
        let d = ticks_to_rtttl_dur(best.duration_ticks, ppq);
        let sharp = if alter > 0 { "#" } else { "" };
        tokens.push(format!("{d}{}{sharp}{oct_clamped}", step.to_ascii_lowercase()));
        cursor = start.saturating_add(best.duration_ticks);
        i += 1;
    }
    if tokens.is_empty() {
        tokens.push("4c5".to_owned());
    }
    out.push_str(&tokens.join(","));
    out.push('\n');
    out
}

fn encode_mml(doc: &MusicDoc) -> String {
    let mut s = String::from("; Export2 MML\n");
    if let Some(ref title) = doc.title {
        let _ = writeln!(s, "#TITLE {title}");
    }
    if let Some(ref c) = doc.composer {
        let _ = writeln!(s, "#COMPOSER {c}");
    }
    let bpm = doc.initial_bpm().round() as u32;
    let ppq = u64::from(doc.ppq).max(1);
    let mut streams = Vec::new();

    for tr in &doc.tracks {
        if tr.notes.is_empty() {
            continue;
        }
        let mut cur_oct = 4i8;
        let mut buf = format!("t{bpm} l4 o4 ");
        let mut cursor = 0u64;
        let mut i = 0usize;
        while i < tr.notes.len() {
            let start = tr.notes[i].start_tick;
            if start > cursor {
                let d = ticks_to_rtttl_dur(start - cursor, ppq);
                let _ = write!(buf, "r{d} ");
            }
            let mut best = &tr.notes[i];
            while i + 1 < tr.notes.len() && tr.notes[i + 1].start_tick == start {
                i += 1;
                if tr.notes[i].pitch > best.pitch {
                    best = &tr.notes[i];
                }
            }
            let (step, alter, oct) = midi_to_step_alter_oct(best.pitch);
            let target_oct = oct.clamp(1, 8);
            if target_oct != cur_oct {
                let _ = write!(buf, "o{target_oct} ");
                cur_oct = target_oct;
            }
            let acc = if alter > 0 { "+" } else { "" };
            let d = ticks_to_rtttl_dur(best.duration_ticks, ppq);
            let _ = write!(buf, "{}{acc}{d} ", step.to_ascii_lowercase());
            cursor = start.saturating_add(best.duration_ticks);
            i += 1;
        }
        streams.push(buf.trim_end().to_owned());
    }
    if streams.is_empty() {
        streams.push(format!("t{bpm} l4 o4 c d e g"));
    }
    s.push_str(&streams.join(";\n"));
    s.push('\n');
    s
}

fn encode_midcsv(doc: &MusicDoc) -> String {
    let mut s = String::new();
    let n_tracks = doc.tracks.len() + 1;
    let _ = writeln!(s, "0, 0, Header, 1, {n_tracks}, {}", doc.ppq);
    s.push_str("1, 0, Start_track\n");
    if let Some(ref title) = doc.title {
        let _ = writeln!(s, "1, 0, Title_t, \"{}\"", title.replace('"', "'"));
    }
    let den_pow = match doc.time_den {
        1 => 0,
        2 => 1,
        8 => 3,
        16 => 4,
        32 => 5,
        _ => 2,
    };
    let _ = writeln!(s, "1, 0, Time_signature, {}, {den_pow}, 24, 8", doc.time_num);
    let _ = writeln!(
        s,
        "1, 0, Key_signature, {}, \"{}\"",
        doc.key_fifths,
        if doc.key_minor { "minor" } else { "major" }
    );
    for t in &doc.tempos {
        let us = (60_000_000.0 / t.bpm.clamp(20.0, 360.0)).round() as u32;
        let _ = writeln!(s, "1, {}, Tempo, {us}", t.tick);
    }
    for l in &doc.lyrics {
        let _ = writeln!(s, "1, {}, Lyric_t, \"{}\"", l.tick, l.text.replace('"', "'"));
    }
    let end_meta = doc.total_ticks();
    let _ = writeln!(s, "1, {end_meta}, End_track");

    for (idx, tr) in doc.tracks.iter().enumerate() {
        let tid = idx + 2;
        let _ = writeln!(s, "{tid}, 0, Start_track");
        let _ = writeln!(s, "{tid}, 0, Title_t, \"{}\"", tr.name.replace('"', "'"));
        let _ = writeln!(s, "{tid}, 0, Program_c, {}, {}", tr.channel, tr.program);
        let mut evs: Vec<(u64, u8, u8, u8, u8)> = Vec::new();
        for n in &tr.notes {
            evs.push((n.start_tick, 1, n.channel, n.pitch, n.velocity));
            evs.push((
                n.start_tick.saturating_add(n.duration_ticks),
                0,
                n.channel,
                n.pitch,
                0,
            ));
        }
        evs.sort_by_key(|&(t, on, _, p, _)| (t, on, p));
        let mut last_t = 0u64;
        for (t, on, ch, p, v) in evs {
            last_t = last_t.max(t);
            if on == 1 {
                let _ = writeln!(s, "{tid}, {t}, Note_on_c, {ch}, {p}, {v}");
            } else {
                let _ = writeln!(s, "{tid}, {t}, Note_off_c, {ch}, {p}, 0");
            }
        }
        let _ = writeln!(s, "{tid}, {last_t}, End_track");
    }
    s.push_str("0, 0, End_of_file\n");
    s
}

// ============================================================================
// Piano-Roll SVG, HTML Card, Polyphonic Synth, Lyrics & Reports
// ============================================================================

#[expect(clippy::too_many_lines, reason = "renders architectural dark-studio piano-roll SVG")]
fn render_piano_roll_svg(doc: &MusicDoc) -> String {
    let canvas_w = 1040.0f64;
    let canvas_h = 560.0f64;
    let header_h = 54.0f64;
    let vel_h = 44.0f64;
    let footer_h = 30.0f64;
    let key_w = 56.0f64;
    let plot_x = key_w;
    let plot_y = header_h;
    let plot_w = canvas_w - key_w - 16.0;
    let plot_h = canvas_h - header_h - vel_h - footer_h - 16.0;

    let min_p = doc
        .tracks
        .iter()
        .flat_map(|t| t.notes.iter().map(|n| n.pitch))
        .min()
        .unwrap_or(60)
        .saturating_sub(2);
    let max_p = doc
        .tracks
        .iter()
        .flat_map(|t| t.notes.iter().map(|n| n.pitch))
        .max()
        .unwrap_or(72)
        .saturating_add(2)
        .min(127);
    let pitch_lo = min_p.min(max_p.saturating_sub(11));
    let pitch_hi = max_p.max(pitch_lo.saturating_add(11)).min(127);
    let pitch_span = f64::from((pitch_hi - pitch_lo) + 1);
    let row_h = plot_h / pitch_span;

    let total_ticks = doc.total_ticks().max(u64::from(doc.ppq) * 4);
    let ppq = u64::from(doc.ppq).max(1);

    let mut out = String::with_capacity(8192);
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {canvas_w} {canvas_h}\" width=\"{canvas_w}\" height=\"{canvas_h}\">"
    );
    out.push_str("  <rect width=\"100%\" height=\"100%\" fill=\"#0b1120\"/>\n");

    // Header strip
    let title = doc.title.as_deref().unwrap_or("Music Score");
    let _ = writeln!(
        out,
        "  <rect x=\"0\" y=\"0\" width=\"{canvas_w}\" height=\"{header_h}\" fill=\"#111827\"/>"
    );
    let _ = writeln!(
        out,
        "  <text x=\"16\" y=\"24\" fill=\"#f8fafc\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"15\" font-weight=\"600\">{}</text>",
        escape_xml(title)
    );
    let _ = writeln!(
        out,
        "  <text x=\"16\" y=\"42\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"11\">{:.0} BPM  |  {}/{}  |  {}  |  {} tracks  |  {} notes  |  poly {}  |  {:.2}s</text>",
        doc.initial_bpm(),
        doc.time_num,
        doc.time_den,
        escape_xml(&doc.key_signature_label()),
        doc.tracks.len(),
        doc.total_notes(),
        doc.max_polyphony(),
        doc.duration_secs()
    );

    // Horizontal pitch lanes + piano keyboard left rail
    for pitch in pitch_lo..=pitch_hi {
        let row_idx = f64::from(pitch_hi - pitch);
        let lane_y = plot_y + row_idx * row_h;
        let is_black = matches!(pitch % 12, 1 | 3 | 6 | 8 | 10);
        let lane_fill = if is_black { "#0f172a" } else { "#131c31" };
        let key_fill = if is_black { "#1e293b" } else { "#e2e8f0" };
        let _ = writeln!(
            out,
            "  <rect x=\"{plot_x:.1}\" y=\"{lane_y:.1}\" width=\"{plot_w:.1}\" height=\"{row_h:.2}\" fill=\"{lane_fill}\" stroke=\"#1e293b\" stroke-width=\"0.5\"/>"
        );
        let _ = writeln!(
            out,
            "  <rect x=\"0\" y=\"{lane_y:.1}\" width=\"{key_w:.1}\" height=\"{row_h:.2}\" fill=\"{key_fill}\" stroke=\"#334155\" stroke-width=\"0.5\"/>"
        );
        if pitch % 12 == 0 || row_h >= 12.0 {
            let txt_fill = if is_black { "#cbd5e1" } else { "#0f172a" };
            let _ = writeln!(
                out,
                "  <text x=\"6\" y=\"{:.1}\" fill=\"{txt_fill}\" font-family=\"ui-monospace,monospace\" font-size=\"9\">{}</text>",
                lane_y + row_h * 0.72,
                midi_note_name(pitch)
            );
        }
    }

    // Vertical beat & measure grid lines
    let beats_per_measure = u64::from(doc.time_num).max(1);
    let total_beats = total_ticks.div_ceil(ppq).min(256);
    let beat_step = if total_beats > 64 { beats_per_measure } else { 1 };
    let mut beat_idx = 0u64;
    while beat_idx <= total_beats {
        let grid_x = plot_x + ((beat_idx * ppq) as f64 / (total_ticks as f64)) * plot_w;
        let is_measure = beat_idx % beats_per_measure == 0;
        let stroke = if is_measure { "#334155" } else { "#1e293b" };
        let sw = if is_measure { "1.1" } else { "0.6" };
        let _ = writeln!(
            out,
            "  <line x1=\"{grid_x:.1}\" y1=\"{plot_y:.1}\" x2=\"{grid_x:.1}\" y2=\"{:.1}\" stroke=\"{stroke}\" stroke-width=\"{sw}\"/>",
            plot_y + plot_h
        );
        if is_measure && grid_x < canvas_w - 36.0 {
            let _ = writeln!(
                out,
                "  <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#64748b\" font-family=\"ui-monospace,monospace\" font-size=\"9\">m{}</text>",
                grid_x + 3.0,
                plot_y + plot_h + 14.0,
                (beat_idx / beats_per_measure) + 1
            );
        }
        beat_idx += beat_step;
    }

    // Chord annotations along top rail (explicit or auto-detected per measure)
    if doc.chords.is_empty() {
        let detected = detect_chord_progression(doc);
        let m_ticks = (ppq * 4 * u64::from(doc.time_num)) / u64::from(doc.time_den.max(1));
        for (mi, sym) in detected.iter().take(16).enumerate() {
            let chord_x = plot_x + (((mi as u64) * m_ticks) as f64 / (total_ticks as f64)) * plot_w;
            if chord_x >= plot_x && chord_x <= plot_x + plot_w - 24.0 {
                let _ = writeln!(
                    out,
                    "  <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#fbbf24\" font-family=\"ui-monospace,monospace\" font-size=\"10\" font-weight=\"600\">{}</text>",
                    chord_x + 3.0,
                    plot_y + 12.0,
                    escape_xml(sym)
                );
            }
        }
    } else {
        for chord in doc.chords.iter().take(48) {
            let chord_x = plot_x + ((chord.tick as f64) / (total_ticks as f64)) * plot_w;
            if chord_x >= plot_x && chord_x <= plot_x + plot_w - 20.0 {
                let _ = writeln!(
                    out,
                    "  <text x=\"{chord_x:.1}\" y=\"{:.1}\" fill=\"#fbbf24\" font-family=\"ui-monospace,monospace\" font-size=\"10\" font-weight=\"600\">{}</text>",
                    plot_y + 12.0,
                    escape_xml(&chord.symbol)
                );
            }
        }
    }

    // Note bars
    out.push_str("  <g id=\"piano-roll-notes\">\n");
    for (ti, tr) in doc.tracks.iter().enumerate() {
        let color = TRACK_PALETTE[ti % TRACK_PALETTE.len()];
        for note in tr.notes.iter().take(4000) {
            if note.pitch < pitch_lo || note.pitch > pitch_hi {
                continue;
            }
            let note_x = plot_x + ((note.start_tick as f64) / (total_ticks as f64)) * plot_w;
            let note_w = (((note.duration_ticks as f64) / (total_ticks as f64)) * plot_w).max(2.5);
            let note_y = plot_y + f64::from(pitch_hi - note.pitch) * row_h + 0.8;
            let note_h = (row_h - 1.6).max(2.0);
            let opacity = 0.45 + (f64::from(note.velocity) / 127.0) * 0.55;
            let _ = writeln!(
                out,
                "    <rect x=\"{note_x:.1}\" y=\"{note_y:.1}\" width=\"{note_w:.1}\" height=\"{note_h:.1}\" rx=\"2\" fill=\"{color}\" fill-opacity=\"{opacity:.2}\"/>"
            );
        }
    }
    out.push_str("  </g>\n");

    // Velocity stem strip
    let vel_y = plot_y + plot_h + 18.0;
    let _ = writeln!(
        out,
        "  <rect x=\"{plot_x:.1}\" y=\"{vel_y:.1}\" width=\"{plot_w:.1}\" height=\"{vel_h:.1}\" fill=\"#0f172a\" stroke=\"#1e293b\" stroke-width=\"0.6\"/>"
    );
    let _ = writeln!(
        out,
        "  <text x=\"6\" y=\"{:.1}\" fill=\"#64748b\" font-family=\"ui-monospace,monospace\" font-size=\"9\">VEL</text>",
        vel_y + vel_h * 0.6
    );
    out.push_str("  <g id=\"piano-roll-velocity\">\n");
    for (ti, tr) in doc.tracks.iter().enumerate() {
        let color = TRACK_PALETTE[ti % TRACK_PALETTE.len()];
        for note in tr.notes.iter().take(2000) {
            let vx = plot_x + ((note.start_tick as f64) / (total_ticks as f64)) * plot_w;
            let bar_h = (f64::from(note.velocity) / 127.0) * (vel_h - 6.0);
            let by = vel_y + vel_h - 2.0 - bar_h;
            let _ = writeln!(
                out,
                "    <rect x=\"{vx:.1}\" y=\"{by:.1}\" width=\"2.5\" height=\"{bar_h:.1}\" rx=\"1\" fill=\"{color}\" fill-opacity=\"0.85\"/>"
            );
        }
    }
    out.push_str("  </g>\n");

    // Track legend footer
    let mut legend_x = plot_x;
    for (ti, tr) in doc.tracks.iter().take(6).enumerate() {
        let color = TRACK_PALETTE[ti % TRACK_PALETTE.len()];
        let _ = writeln!(
            out,
            "  <rect x=\"{legend_x:.1}\" y=\"{:.1}\" width=\"10\" height=\"8\" rx=\"2\" fill=\"{color}\"/>",
            canvas_h - 15.0
        );
        let label: String = tr.name.chars().take(18).collect();
        let _ = writeln!(
            out,
            "  <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#cbd5e1\" font-family=\"ui-sans-serif,system-ui,sans-serif\" font-size=\"10\">{}</text>",
            legend_x + 14.0,
            canvas_h - 8.0,
            escape_xml(&label)
        );
        legend_x += 148.0;
    }

    out.push_str("</svg>\n");
    out
}

fn render_html_card(doc: &MusicDoc, svg_str: &str) -> String {
    let title = escape_xml(doc.title.as_deref().unwrap_or("Export2 Music Score"));
    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{title}</title>\
<style>body{{margin:0;padding:24px;background:#090d16;color:#f8fafc;font-family:ui-sans-serif,system-ui,sans-serif;}}\
.wrap{{max-width:1080px;margin:0 auto;}}svg{{width:100%;height:auto;border-radius:12px;border:1px solid #1e293b;}}</style>\
</head><body><div class=\"wrap\">{svg_str}</div></body></html>\n"
    )
}

/// Pure-Rust polyphonic additive/ADSR synthesizer (22050 Hz stereo, capped at 30s).
fn synthesize_pcm(doc: &MusicDoc) -> PcmAudio {
    let sr = 22_050u32;
    let sr_f = f64::from(sr);
    let dur_secs = doc.duration_secs().clamp(0.25, MAX_SYNTH_SECS);
    let total_frames = ((dur_secs + 0.15) * sr_f).round() as usize;
    let mut stereo = vec![0.0f32; total_frames * 2];

    for (ti, tr) in doc.tracks.iter().enumerate() {
        let pan = if doc.tracks.len() <= 1 {
            0.0f32
        } else {
            let norm = (ti as f32) / ((doc.tracks.len() - 1) as f32);
            (norm - 0.5) * 0.7
        };
        let gain_l = ((1.0 - pan) * 0.5).sqrt();
        let gain_r = f32::midpoint(1.0, pan).sqrt();
        let is_perc = tr.channel == 9;

        for n in tr.notes.iter().take(4000) {
            let start_s = doc.tick_to_secs(n.start_tick);
            if start_s >= MAX_SYNTH_SECS {
                continue;
            }
            let end_s = doc
                .tick_to_secs(n.start_tick.saturating_add(n.duration_ticks))
                .min(MAX_SYNTH_SECS);
            let note_dur = (end_s - start_s).clamp(0.03, 4.0);
            let f0 = (start_s * sr_f) as usize;
            let len_f = ((note_dur + 0.06) * sr_f) as usize;
            let f1 = (f0 + len_f).min(total_frames);
            if f0 >= f1 {
                continue;
            }

            let freq = 440.0 * 2.0f64.powf((f64::from(n.pitch) - 69.0) / 12.0);
            let vel_amp = (f32::from(n.velocity) / 127.0) * 0.22;
            let attack = (0.012 * sr_f).max(1.0);
            let release = (0.06 * sr_f).max(1.0);
            let active_f = (note_dur * sr_f).max(1.0);

            for (k, frame) in (f0..f1).enumerate() {
                let kf = k as f64;
                let env = if kf < attack {
                    kf / attack
                } else if kf > active_f {
                    (1.0 - (kf - active_f) / release).max(0.0)
                } else {
                    let decay = (-kf / (sr_f * 1.4)).exp();
                    0.35 + 0.65 * decay
                };
                let t = kf / sr_f;
                let wave = if is_perc {
                    // Kick/snare deterministic percussion synthesis
                    let noise = ((deterministic_hash(frame as u64, u64::from(n.pitch), ti as u64, 7)
                        & 0xFFFF) as f64
                        / 32768.0)
                        - 1.0;
                    let kick = (2.0 * std::f64::consts::PI * (110.0 * (-t * 18.0).exp() + 45.0) * t).sin();
                    let p_env = (-t * 16.0).exp();
                    if n.pitch <= 38 {
                        (kick * 0.8 + noise * 0.2) * p_env
                    } else {
                        noise * 0.65 * (-t * 28.0).exp()
                    }
                } else {
                    let phase = 2.0 * std::f64::consts::PI * freq * t;
                    0.68 * phase.sin() + 0.22 * (2.0 * phase).sin() + 0.10 * (3.0 * phase).sin()
                };
                let sample = (wave * env) as f32 * vel_amp;
                stereo[frame * 2] += sample * gain_l;
                stereo[frame * 2 + 1] += sample * gain_r;
            }
        }
    }

    // Soft tanh limiter to prevent digital clipping on dense chords
    for s in &mut stereo {
        *s = (*s).tanh();
    }

    PcmAudio {
        sample_rate: sr,
        channels: 2,
        samples: stereo,
    }
}

fn encode_lyrics_timed(doc: &MusicDoc, target: Format) -> String {
    let mut cues: Vec<(f64, f64, String)> = Vec::new();
    if doc.lyrics.is_empty() {
        for c in &doc.chords {
            let st = doc.tick_to_secs(c.tick);
            cues.push((st, st + 1.5, format!("[{}]", c.symbol)));
        }
    } else {
        for (i, l) in doc.lyrics.iter().enumerate() {
            let st = doc.tick_to_secs(l.tick);
            let en = doc
                .lyrics
                .get(i + 1)
                .map_or(st + 2.0, |next| doc.tick_to_secs(next.tick).max(st + 0.25));
            cues.push((st, en, l.text.clone()));
        }
    }
    if cues.is_empty() {
        cues.push((
            0.0,
            doc.duration_secs().max(1.0),
            doc.title.clone().unwrap_or_else(|| "Instrumental".to_owned()),
        ));
    }

    let mut s = String::new();
    match target {
        Format::Lrc => {
            if let Some(ref title) = doc.title {
                let _ = writeln!(s, "[ti:{title}]");
            }
            if let Some(ref comp) = doc.composer {
                let _ = writeln!(s, "[ar:{comp}]");
            }
            for (st, _, text) in cues {
                let mins = (st / 60.0).floor() as u32;
                let secs = st - f64::from(mins) * 60.0;
                let _ = writeln!(s, "[{mins:02}:{secs:05.2}]{text}");
            }
        }
        Format::Vtt => {
            s.push_str("WEBVTT\n\n");
            for (st, en, text) in cues {
                let _ = writeln!(
                    s,
                    "{} --> {}\n{text}\n",
                    format_hms_ms(st, '.'),
                    format_hms_ms(en, '.')
                );
            }
        }
        _ => {
            for (i, (st, en, text)) in cues.into_iter().enumerate() {
                let _ = writeln!(
                    s,
                    "{}\n{} --> {}\n{text}\n",
                    i + 1,
                    format_hms_ms(st, ','),
                    format_hms_ms(en, ',')
                );
            }
        }
    }
    s
}

fn format_hms_ms(secs: f64, sep: char) -> String {
    let total_ms = (secs.max(0.0) * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let s = (total_ms / 1000) % 60;
    let m = (total_ms / 60_000) % 60;
    let h = total_ms / 3_600_000;
    format!("{h:02}:{m:02}:{s:02}{sep}{ms:03}")
}

#[expect(clippy::too_many_lines, reason = "serializes CSV, TSV, JSON, JSONL, and Markdown music reports")]
fn encode_structured_report(doc: &MusicDoc, target: Format) -> String {
    match target {
        Format::Csv | Format::Tsv => {
            let sep = if target == Format::Tsv { '\t' } else { ',' };
            let mut s = format!("track{sep}channel{sep}start_tick{sep}start_secs{sep}duration_ticks{sep}midi_pitch{sep}note_name{sep}velocity\n");
            for tr in &doc.tracks {
                let clean_name = tr.name.replace([',', '\t', '\n', '\r'], " ");
                for n in &tr.notes {
                    let _ = writeln!(
                        s,
                        "{clean_name}{sep}{}{sep}{}{sep}{:.4}{sep}{}{sep}{}{sep}{}{sep}{}",
                        n.channel,
                        n.start_tick,
                        doc.tick_to_secs(n.start_tick),
                        n.duration_ticks,
                        n.pitch,
                        midi_note_name(n.pitch),
                        n.velocity
                    );
                }
            }
            s
        }
        Format::Jsonl => {
            let mut s = String::new();
            for tr in &doc.tracks {
                for n in &tr.notes {
                    let row = serde_json::json!({
                        "track": tr.name,
                        "channel": n.channel,
                        "start_tick": n.start_tick,
                        "start_secs": (doc.tick_to_secs(n.start_tick) * 10000.0).round() / 10000.0,
                        "duration_ticks": n.duration_ticks,
                        "pitch": n.pitch,
                        "note": midi_note_name(n.pitch),
                        "velocity": n.velocity,
                    });
                    s.push_str(&row.to_string());
                    s.push('\n');
                }
            }
            s
        }
        Format::JsonData => {
            let tracks_json: Vec<serde_json::Value> = doc
                .tracks
                .iter()
                .map(|tr| {
                    serde_json::json!({
                        "name": tr.name,
                        "channel": tr.channel,
                        "program": tr.program,
                        "instrument": gm_instrument_name(tr.program),
                        "note_count": tr.notes.len(),
                        "notes": tr.notes.iter().map(|n| serde_json::json!({
                            "start_tick": n.start_tick,
                            "duration_ticks": n.duration_ticks,
                            "pitch": n.pitch,
                            "note": midi_note_name(n.pitch),
                            "velocity": n.velocity,
                        })).collect::<Vec<_>>()
                    })
                })
                .collect();
            let obj = serde_json::json!({
                "title": doc.title,
                "composer": doc.composer,
                "tempo_bpm": doc.initial_bpm(),
                "time_signature": format!("{}/{}", doc.time_num, doc.time_den),
                "key_signature": doc.key_signature_label(),
                "ppq": doc.ppq,
                "duration_secs": (doc.duration_secs() * 1000.0).round() / 1000.0,
                "tracks": tracks_json,
                "chords": doc.chords.iter().map(|c| serde_json::json!({"tick": c.tick, "symbol": c.symbol})).collect::<Vec<_>>(),
                "lyrics": doc.lyrics.iter().map(|l| serde_json::json!({"tick": l.tick, "text": l.text})).collect::<Vec<_>>(),
            });
            serde_json::to_string_pretty(&obj).unwrap_or_else(|_| "{}".to_owned())
        }
        _ => {
            let mut s = String::new();
            let _ = writeln!(s, "# {}\n", doc.title.as_deref().unwrap_or("Music Score"));
            let _ = writeln!(
                s,
                "- **Tempo:** {:.1} BPM\n- **Meter:** {}/{}\n- **Key:** {}\n- **Duration:** {:.2}s\n- **Notes:** {} (max polyphony {})\n",
                doc.initial_bpm(),
                doc.time_num,
                doc.time_den,
                doc.key_signature_label(),
                doc.duration_secs(),
                doc.total_notes(),
                doc.max_polyphony()
            );
            s.push_str("| Track | Ch | Instrument | Notes |\n|---|---|---|---|\n");
            for tr in &doc.tracks {
                let _ = writeln!(
                    s,
                    "| {} | {} | {} | {} |",
                    tr.name.replace('|', "/"),
                    tr.channel + 1,
                    if tr.channel == 9 {
                        "Standard Drum Kit"
                    } else {
                        gm_instrument_name(tr.program)
                    },
                    tr.notes.len()
                );
            }
            s
        }
    }
}

// ============================================================================
// Music Theory & Pitch Utilities
// ============================================================================

const NOTE_NAMES_SHARP: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

fn midi_note_name(pitch: u8) -> String {
    let pc = usize::from(pitch % 12);
    let oct = i16::from(pitch / 12) - 1;
    format!("{}{oct}", NOTE_NAMES_SHARP[pc])
}

fn step_index(step: char) -> usize {
    match step {
        'C' => 0,
        'D' => 1,
        'E' => 2,
        'F' => 3,
        'G' => 4,
        'A' => 5,
        _ => 6,
    }
}

fn step_alter_oct_to_midi(step: char, alter: i8, octave: i8) -> u8 {
    let semi = match step {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        _ => 11,
    };
    let val = (i16::from(octave) + 1) * 12 + semi + i16::from(alter);
    val.clamp(0, 127) as u8
}

fn midi_to_step_alter_oct(pitch: u8) -> (char, i8, i8) {
    let oct = (i16::from(pitch / 12) - 1) as i8;
    match pitch % 12 {
        0 => ('C', 0, oct),
        1 => ('C', 1, oct),
        2 => ('D', 0, oct),
        3 => ('D', 1, oct),
        4 => ('E', 0, oct),
        5 => ('F', 0, oct),
        6 => ('F', 1, oct),
        7 => ('G', 0, oct),
        8 => ('G', 1, oct),
        9 => ('A', 0, oct),
        10 => ('A', 1, oct),
        _ => ('B', 0, oct),
    }
}

fn midi_to_abc_pitch(pitch: u8) -> String {
    let (step, alter, oct) = midi_to_step_alter_oct(pitch);
    let mut s = String::new();
    if alter > 0 {
        s.push('^');
    } else if alter < 0 {
        s.push('_');
    }
    if oct >= 5 {
        s.push(step.to_ascii_lowercase());
        for _ in 5..oct {
            s.push('\'');
        }
    } else {
        s.push(step);
        for _ in oct..4 {
            s.push(',');
        }
    }
    s
}

fn midi_to_lily_pitch(pitch: u8) -> String {
    let (step, alter, oct) = midi_to_step_alter_oct(pitch);
    let mut s = String::new();
    s.push(step.to_ascii_lowercase());
    if alter > 0 {
        s.push_str("is");
    } else if alter < 0 {
        s.push_str("es");
    }
    if oct > 3 {
        for _ in 3..oct {
            s.push('\'');
        }
    } else if oct < 3 {
        for _ in oct..3 {
            s.push(',');
        }
    }
    s
}

fn ticks_to_xml_note_type(ticks: u64, ppq: u64) -> &'static str {
    let beats = (ticks as f64) / (ppq.max(1) as f64);
    if beats >= 3.5 {
        "whole"
    } else if beats >= 1.5 {
        "half"
    } else if beats >= 0.75 {
        "quarter"
    } else if beats >= 0.375 {
        "eighth"
    } else {
        "16th"
    }
}

fn ticks_to_lily_dur(ticks: u64, ppq: u64) -> &'static str {
    let beats = (ticks as f64) / (ppq.max(1) as f64);
    if beats >= 3.5 {
        "1"
    } else if beats >= 2.6 {
        "2."
    } else if beats >= 1.75 {
        "2"
    } else if beats >= 1.3 {
        "4."
    } else if beats >= 0.75 {
        "4"
    } else if beats >= 0.375 {
        "8"
    } else {
        "16"
    }
}

fn ticks_to_rtttl_dur(ticks: u64, ppq: u64) -> &'static str {
    let beats = (ticks as f64) / (ppq.max(1) as f64);
    if beats >= 3.0 {
        "1"
    } else if beats >= 1.5 {
        "2"
    } else if beats >= 0.75 {
        "4"
    } else if beats >= 0.375 {
        "8"
    } else if beats >= 0.18 {
        "16"
    } else {
        "32"
    }
}

fn key_signature_accidentals(fifths: i8) -> [i8; 7] {
    // Index order: C=0, D=1, E=2, F=3, G=4, A=5, B=6
    let sharps = [3, 0, 4, 1, 5, 2, 6]; // F C G D A E B
    let flats = [6, 2, 5, 1, 4, 0, 3]; // B E A D G C F
    let mut acc = [0i8; 7];
    if fifths > 0 {
        for &idx in sharps.iter().take(fifths.min(7) as usize) {
            acc[idx] = 1;
        }
    } else if fifths < 0 {
        for &idx in flats.iter().take((-fifths).min(7) as usize) {
            acc[idx] = -1;
        }
    }
    acc
}

fn parse_key_name(raw: &str) -> (i8, bool) {
    let cleaned = raw.split_whitespace().next().unwrap_or("C");
    let minor = cleaned.ends_with('m')
        || raw.to_ascii_lowercase().contains("min");
    let root = cleaned.trim_end_matches('m').trim_end_matches("min");
    let fifths = if minor {
        match root {
            "E" => 1,
            "B" => 2,
            "F#" => 3,
            "C#" => 4,
            "G#" => 5,
            "D#" => 6,
            "A#" => 7,
            "D" => -1,
            "G" => -2,
            "C" => -3,
            "F" => -4,
            "Bb" => -5,
            "Eb" => -6,
            "Ab" => -7,
            _ => 0,
        }
    } else {
        match root {
            "G" => 1,
            "D" => 2,
            "A" => 3,
            "E" => 4,
            "B" => 5,
            "F#" => 6,
            "C#" => 7,
            "F" => -1,
            "Bb" => -2,
            "Eb" => -3,
            "Ab" => -4,
            "Db" => -5,
            "Gb" => -6,
            "Cb" => -7,
            _ => 0,
        }
    };
    (fifths, minor)
}

fn key_name_from_fifths(fifths: i8, minor: bool) -> &'static str {
    const MAJOR: [&str; 15] = [
        "Cb major", "Gb major", "Db major", "Ab major", "Eb major", "Bb major", "F major",
        "C major", "G major", "D major", "A major", "E major", "B major", "F# major", "C# major",
    ];
    const MINOR: [&str; 15] = [
        "Ab minor", "Eb minor", "Bb minor", "F minor", "C minor", "G minor", "D minor",
        "A minor", "E minor", "B minor", "F# minor", "C# minor", "G# minor", "D# minor", "A# minor",
    ];
    let idx = (fifths.clamp(-7, 7) + 7) as usize;
    if minor { MINOR[idx] } else { MAJOR[idx] }
}

fn key_short_abc(fifths: i8, minor: bool) -> String {
    let full = key_name_from_fifths(fifths, minor);
    let root = full.split_whitespace().next().unwrap_or("C");
    if minor {
        format!("{root}m")
    } else {
        root.to_owned()
    }
}

fn lily_key_root(fifths: i8, minor: bool) -> String {
    let root = key_name_from_fifths(fifths, minor)
        .split_whitespace()
        .next()
        .unwrap_or("C");
    let mut out = String::new();
    let mut chars = root.chars();
    if let Some(c) = chars.next() {
        out.push(c.to_ascii_lowercase());
        match chars.next() {
            Some('#') => out.push_str("is"),
            Some('b') => out.push_str("es"),
            _ => {}
        }
    }
    out
}

fn transpose_fifths(fifths: i8, semitones: i8) -> i8 {
    // Each +1 semitone shifts +7 (or -5) on the circle of fifths mod 12
    let shift = i32::from(semitones) * 7;
    let cur = i32::from(fifths) + shift;
    let mut m = ((cur + 5).rem_euclid(12)) - 5;
    if m > 7 {
        m -= 12;
    }
    m.clamp(-7, 7) as i8
}

fn parse_pitch_class(sym: &str) -> Option<(u8, &str)> {
    let mut chars = sym.chars();
    let first = chars.next()?.to_ascii_uppercase();
    let base: i8 = match first {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = &sym[1..];
    let (acc, tail) = if let Some(r) = rest.strip_prefix('#') {
        (1, r)
    } else if let Some(r) = rest.strip_prefix('b') {
        (-1, r)
    } else {
        (0, rest)
    };
    Some(((base + acc).rem_euclid(12) as u8, tail))
}

fn transpose_chord_symbol(sym: &str, semitones: i8) -> String {
    if let Some((main, bass)) = sym.split_once('/') {
        let m = transpose_chord_symbol(main, semitones);
        let b = transpose_chord_symbol(bass, semitones);
        return format!("{m}/{b}");
    }
    let Some((pc, tail)) = parse_pitch_class(sym) else {
        return sym.to_owned();
    };
    let new_pc = (i16::from(pc) + i16::from(semitones)).rem_euclid(12) as usize;
    format!("{}{tail}", NOTE_NAMES_SHARP[new_pc])
}

fn voice_chord_symbol(sym: &str) -> Vec<u8> {
    let main = sym.split('/').next().unwrap_or(sym);
    let Some((pc, tail)) = parse_pitch_class(main) else {
        return vec![60, 64, 67];
    };
    let root = 48 + pc; // C3..B3
    let t = tail.to_ascii_lowercase();
    let mut intervals: Vec<u8> = if t.starts_with("dim") {
        vec![0, 3, 6]
    } else if t.starts_with("aug") || t.starts_with('+') {
        vec![0, 4, 8]
    } else if t.starts_with("sus4") {
        vec![0, 5, 7]
    } else if t.starts_with("sus2") {
        vec![0, 2, 7]
    } else if t.starts_with('m') && !t.starts_with("maj") {
        vec![0, 3, 7]
    } else {
        vec![0, 4, 7]
    };
    if t.contains("maj7") {
        intervals.push(11);
    } else if t.contains('7') {
        intervals.push(10);
    }
    intervals
        .into_iter()
        .map(|iv| (root + iv).min(127))
        .collect()
}

fn infer_chord_from_pcs(pcs: &[u8]) -> String {
    if pcs.is_empty() {
        return "N.C.".to_owned();
    }
    let mut counts = [0usize; 12];
    for &p in pcs {
        counts[usize::from(p % 12)] += 1;
    }
    let mut best_name = "C".to_owned();
    let mut best_score = 0isize;
    for root in 0..12 {
        let maj = (counts[root] * 3 + counts[(root + 4) % 12] * 2 + counts[(root + 7) % 12] * 2) as isize;
        if maj > best_score {
            best_score = maj;
            NOTE_NAMES_SHARP[root].clone_into(&mut best_name);
        }
        let min = (counts[root] * 3 + counts[(root + 3) % 12] * 2 + counts[(root + 7) % 12] * 2) as isize;
        if min > best_score {
            best_score = min;
            best_name = format!("{}m", NOTE_NAMES_SHARP[root]);
        }
    }
    best_name
}

fn gm_instrument_name(program: u8) -> &'static str {
    match program {
        0 => "Acoustic Grand Piano",
        1 => "Bright Acoustic Piano",
        4..=5 => "Electric Piano",
        6 => "Harpsichord",
        16..=23 => "Organ",
        24..=25 => "Acoustic Guitar",
        26..=31 => "Electric Guitar",
        32..=39 => "Bass",
        40 => "Violin",
        41 => "Viola",
        42 => "Cello",
        43 => "Contrabass",
        48..=51 => "String Ensemble",
        52..=54 => "Choir / Voice",
        56 => "Trumpet",
        57 => "Trombone",
        60 => "French Horn",
        64..=67 => "Saxophone",
        73 => "Flute",
        80 => "Lead 1 (Square)",
        81 => "Lead 2 (Sawtooth)",
        88..=95 => "Synth Pad",
        _ => "GM Instrument",
    }
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}
