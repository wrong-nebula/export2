//! Pure-Rust PCM audio engine (`WAV`, `AIFF`, `AU`) with DSP operations and audio-to-visual bridges
//! (`SVG` waveform, `PNG`/`WebP` spectrogram, and `Lottie` audio-reactive equalizer bars).

use std::fmt::Write as _;
use std::sync::OnceLock;

use image::RgbaImage;

use crate::engines::codegen::encode_dotlottie;
use crate::engines::raster;
use crate::error::{Error, Result};
use crate::format::Format;
use crate::inspect::{AnimationInfo, AssetInspection, LayerInfo};
use crate::recipe::Operation;

#[derive(Debug, Clone)]
pub(crate) struct PcmAudio {
    pub sample_rate: u32,
    pub channels: u16,
    /// Interleaved normalized samples in `-1.0..=1.0`.
    pub samples: Vec<f32>,
}

impl PcmAudio {
    pub(crate) fn frame_count(&self) -> usize {
        self.samples.len() / usize::from(self.channels.max(1))
    }

    pub(crate) fn duration_secs(&self) -> f64 {
        let sr = f64::from(self.sample_rate.max(1));
        self.frame_count() as f64 / sr
    }

    fn peak_db(&self) -> f32 {
        let peak = self
            .samples
            .iter()
            .fold(0.0f32, |acc, &s| acc.max(s.abs()));
        if peak <= 1e-7 {
            -96.0
        } else {
            20.0 * peak.log10()
        }
    }

    fn rms_db(&self) -> f32 {
        if self.samples.is_empty() {
            return -96.0;
        }
        let sum_sq: f64 = self.samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
        let rms = (sum_sq / self.samples.len() as f64).sqrt() as f32;
        if rms <= 1e-7 {
            -96.0
        } else {
            20.0 * rms.log10()
        }
    }

    pub(crate) fn mono_mix(&self) -> Vec<f32> {
        let ch = usize::from(self.channels.max(1));
        if ch == 1 {
            return self.samples.clone();
        }
        let frames = self.frame_count();
        let mut out = Vec::with_capacity(frames);
        for f in 0..frames {
            let mut sum = 0.0f32;
            for c in 0..ch {
                sum += self.samples[f * ch + c];
            }
            out.push(sum / ch as f32);
        }
        out
    }

    #[expect(
        clippy::too_many_lines,
        reason = "dispatches all seven audio DSP operations in one sequential pass"
    )]
    fn apply_ops(&mut self, ops: &[Operation]) -> Vec<String> {
        let mut log = Vec::new();
        for op in ops {
            match op {
                Operation::AudioNormalize { target_db } => {
                    let db = if target_db.is_finite() {
                        target_db.clamp(-24.0, 0.0)
                    } else {
                        -1.0
                    };
                    let peak = self.samples.iter().fold(0.0f32, |a, &s| a.max(s.abs()));
                    if peak > 1e-6 {
                        let target_lin = 10.0f32.powf(db / 20.0);
                        let gain = target_lin / peak;
                        for s in &mut self.samples {
                            *s = (*s * gain).clamp(-1.0, 1.0);
                        }
                    }
                    log.push(format!("audio-normalize ({db:+.1} dBFS)"));
                }
                Operation::AudioGain { gain_db } => {
                    let db = if gain_db.is_finite() {
                        gain_db.clamp(-36.0, 24.0)
                    } else {
                        0.0
                    };
                    let gain = 10.0f32.powf(db / 20.0);
                    for s in &mut self.samples {
                        *s = (*s * gain).clamp(-1.0, 1.0);
                    }
                    log.push(format!("audio-gain ({db:+.1} dB)"));
                }
                Operation::AudioTrim {
                    start_secs,
                    duration_secs,
                } => {
                    let ch = usize::from(self.channels.max(1));
                    let total_frames = self.frame_count();
                    let sr = f64::from(self.sample_rate.max(1));
                    let start_clean = if start_secs.is_finite() {
                        f64::from(*start_secs).max(0.0)
                    } else {
                        0.0
                    };
                    let start_f = (start_clean * sr).round().min(total_frames as f64) as usize;
                    let end_f = match duration_secs {
                        Some(dur) if dur.is_finite() => {
                            let span = (f64::from(*dur).max(0.01) * sr)
                                .round()
                                .min(total_frames as f64) as usize;
                            start_f.saturating_add(span).min(total_frames)
                        }
                        _ => total_frames,
                    };
                    let safe_end = end_f.max(start_f).min(total_frames);
                    self.samples = self.samples[start_f * ch..safe_end * ch].to_vec();
                    log.push(format!(
                        "audio-trim ({start_clean:.2}s -> {:.2}s)",
                        self.duration_secs()
                    ));
                }
                Operation::AudioFade {
                    fade_in_secs,
                    fade_out_secs,
                } => {
                    let ch = usize::from(self.channels.max(1));
                    let frames = self.frame_count();
                    let sr = f64::from(self.sample_rate.max(1));
                    let fi = if fade_in_secs.is_finite() {
                        f64::from(*fade_in_secs).max(0.0)
                    } else {
                        0.0
                    };
                    let fo = if fade_out_secs.is_finite() {
                        f64::from(*fade_out_secs).max(0.0)
                    } else {
                        0.0
                    };
                    let in_f = (fi * sr).round().min(frames as f64) as usize;
                    let out_f = (fo * sr).round().min(frames as f64) as usize;
                    for f in 0..in_f {
                        let gain = f as f32 / in_f.max(1) as f32;
                        for c in 0..ch {
                            self.samples[f * ch + c] *= gain;
                        }
                    }
                    for i in 0..out_f {
                        let f = frames - 1 - i;
                        let gain = i as f32 / out_f.max(1) as f32;
                        for c in 0..ch {
                            self.samples[f * ch + c] *= gain;
                        }
                    }
                    log.push(format!("audio-fade (in={fi:.2}s, out={fo:.2}s)"));
                }
                Operation::AudioReverse => {
                    let ch = usize::from(self.channels.max(1));
                    let frames = self.frame_count();
                    for f in 0..(frames / 2) {
                        let other = frames - 1 - f;
                        for c in 0..ch {
                            self.samples.swap(f * ch + c, other * ch + c);
                        }
                    }
                    log.push("audio-reverse".to_owned());
                }
                Operation::AudioMono => {
                    self.samples = self.mono_mix();
                    self.channels = 1;
                    log.push("audio-mono".to_owned());
                }
                Operation::AudioSpeed { factor } => {
                    let speed = if factor.is_finite() {
                        factor.clamp(0.25, 4.0)
                    } else {
                        1.0
                    };
                    let ch = usize::from(self.channels.max(1));
                    let src_frames = self.frame_count();
                    if src_frames == 0 {
                        log.push(format!("audio-speed ({speed:.2}x, empty)"));
                        continue;
                    }
                    let dst_frames = ((src_frames as f32) / speed).round().max(1.0) as usize;
                    let mut out = Vec::with_capacity(dst_frames * ch);
                    for df in 0..dst_frames {
                        let pos = df as f32 * speed;
                        let i0 = (pos.floor() as usize).min(src_frames.saturating_sub(1));
                        let i1 = (i0 + 1).min(src_frames.saturating_sub(1));
                        let frac = pos - pos.floor();
                        for c in 0..ch {
                            let s0 = self.samples[i0 * ch + c];
                            let s1 = self.samples[i1 * ch + c];
                            out.push(s0 + (s1 - s0) * frac);
                        }
                    }
                    self.samples = out;
                    log.push(format!("audio-speed ({speed:.2}x)"));
                }
                _ => {}
            }
        }
        log
    }
}

/// Inspects an audio asset (PCM WAV/AIFF/AU/CAF/FLAC/M4A plus pure-Rust MP3/OGG/OPUS headers).
pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    if matches!(format, Format::Mp3 | Format::Ogg | Format::Opus) {
        if let Ok(audio) = decode_audio(format, bytes) {
            return Ok(build_audio_inspection(format, bytes.len(), &audio));
        }
        return Ok(inspect_compressed_audio_headers(format, bytes));
    }
    let audio = decode_audio(format, bytes)?;
    Ok(build_audio_inspection(format, bytes.len(), &audio))
}

fn build_audio_inspection(format: Format, byte_size: usize, audio: &PcmAudio) -> AssetInspection {
    let mut info = AssetInspection::new(format, byte_size);
    info.width = Some(audio.sample_rate);
    info.height = Some(u32::from(audio.channels));
    info.colors = vec!["#2563eb".to_owned(), "#38bdf8".to_owned(), "#f59e0b".to_owned()];
    info.animation = Some(AnimationInfo {
        fps: Some(f64::from(audio.sample_rate)),
        frames: Some(audio.frame_count() as f64),
        duration_secs: Some(audio.duration_secs()),
        clips: vec![format!("{}ch {} Hz", audio.channels, audio.sample_rate)],
    });
    info.layers = vec![
        LayerInfo {
            name: format!("Sample rate: {} Hz · {} ch", audio.sample_rate, audio.channels),
            visible: true,
            layer_type: "audio-format".to_owned(),
        },
        LayerInfo {
            name: format!("Duration: {:.2}s ({} frames)", audio.duration_secs(), audio.frame_count()),
            visible: true,
            layer_type: "audio-duration".to_owned(),
        },
        LayerInfo {
            name: format!("Peak {:.1} dBFS · RMS {:.1} dBFS", audio.peak_db(), audio.rms_db()),
            visible: true,
            layer_type: "audio-loudness".to_owned(),
        },
    ];
    info
}

fn inspect_compressed_audio_headers(format: Format, bytes: &[u8]) -> AssetInspection {
    let mut info = AssetInspection::new(format, bytes.len());
    let (sample_rate, channels) = match format {
        Format::Opus => {
            let ch = bytes
                .windows(10)
                .find(|w| &w[..8] == b"OpusHead")
                .map_or(2u32, |w| u32::from(w[9]).max(1));
            (48_000u32, ch)
        }
        Format::Ogg => {
            if let Some(pos) = bytes.windows(7).position(|w| w == b"\x01vorbis")
                && pos + 16 <= bytes.len()
            {
                let ch = u32::from(bytes[pos + 11]).max(1);
                let sr = u32::from_le_bytes([
                    bytes[pos + 12],
                    bytes[pos + 13],
                    bytes[pos + 14],
                    bytes[pos + 15],
                ]);
                (if sr > 0 { sr } else { 44_100 }, ch)
            } else {
                (44_100, 2)
            }
        }
        _ => (44_100, 2),
    };
    info.width = Some(sample_rate);
    info.height = Some(channels);
    info.colors = vec!["#2563eb".to_owned(), "#38bdf8".to_owned(), "#f59e0b".to_owned()];
    info.layers = vec![LayerInfo {
        name: format!("Compressed {format}: {sample_rate} Hz · {channels} ch"),
        visible: true,
        layer_type: "audio-format".to_owned(),
    }];
    info
}

/// Processes PCM audio through DSP ops and exports to WAV, AIFF, AU, SVG Waveform, PNG/WebP Spectrogram, or Lottie EQ.
pub(crate) fn process(
    format: Format,
    bytes: &[u8],
    target: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let audio = decode_audio(format, bytes)?;
    encode_pcm_target(format, audio, target, ops, quality)
}

pub(crate) fn encode_pcm_target(
    format: Format,
    mut audio: PcmAudio,
    target: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut log = audio.apply_ops(ops);

    match target {
        Format::Wav => {
            log.push(format!("encode wav ({} Hz, {} ch)", audio.sample_rate, audio.channels));
            Ok((encode_wav(&audio), log))
        }
        Format::Aiff => {
            log.push(format!("encode aiff ({} Hz, {} ch)", audio.sample_rate, audio.channels));
            Ok((encode_aiff(&audio), log))
        }
        Format::Au => {
            log.push(format!("encode sun au ({} Hz, {} ch)", audio.sample_rate, audio.channels));
            Ok((encode_au(&audio), log))
        }
        Format::Caf => {
            log.push(format!("encode apple caf ({} Hz, {} ch)", audio.sample_rate, audio.channels));
            Ok((crate::engines::formats_ext::encode_caf(&audio), log))
        }
        Format::Flac => {
            log.push(format!("encode flac ({} Hz, {} ch)", audio.sample_rate, audio.channels));
            Ok((crate::engines::formats_ext::encode_flac(&audio), log))
        }
        Format::M4a => {
            log.push(format!("encode apple m4a ({} Hz, {} ch)", audio.sample_rate, audio.channels));
            Ok((crate::engines::formats_ext::encode_m4a(&audio), log))
        }
        Format::Mp3 | Format::Ogg | Format::Opus => {
            #[cfg(feature = "native")]
            {
                let wav = encode_wav(&audio);
                let encoded =
                    crate::engines::video_native::encode_audio_from_wav_native(&wav, target, quality)?;
                log.push(format!("encode {target} ({} Hz, {} ch)", audio.sample_rate, audio.channels));
                Ok((encoded, log))
            }
            #[cfg(not(feature = "native"))]
            {
                Err(Error::codec(
                    target.extension(),
                    format!("encoding compressed `{target}` requires native FFmpeg (use wav, aiff, au, caf, flac, or m4a in WASM)"),
                ))
            }
        }
        Format::Midi => {
            log.push("extract melodic midi sequence from audio".to_owned());
            Ok((crate::engines::formats_ext::encode_midi_from_audio(&audio), log))
        }
        Format::Svg => {
            let accent = ops
                .iter()
                .rev()
                .find_map(|o| match o {
                    Operation::Recolor { to, .. } => Some(to.to_hex()),
                    _ => None,
                })
                .unwrap_or_else(|| "#2563eb".to_owned());
            let svg = render_waveform_svg(&audio, &accent);
            log.push("render audio waveform -> svg".to_owned());
            Ok((svg.into_bytes(), log))
        }
        Format::Lottie | Format::DotLottie => {
            let json = render_audio_reactive_lottie(&audio);
            if target == Format::DotLottie {
                log.push("render audio-reactive equalizer -> dotlottie".to_owned());
                Ok((encode_dotlottie(&json, "audio-eq"), log))
            } else {
                log.push("render audio-reactive equalizer -> lottie".to_owned());
                Ok((json, log))
            }
        }
        other if other.is_raster() => {
            let mut img = render_spectrogram_rgba(&audio, 512, 240);
            let raster_log = raster::apply_ops_to_image(&mut img, ops);
            log.extend(raster_log);
            log.push(format!("render audio spectrogram -> {other}"));
            let encoded = raster::encode_rgba_with_ops(&img, other, ops, quality, &mut log)?;
            Ok((encoded, log))
        }
        other => Err(Error::UnsupportedConversion {
            from: format.to_string(),
            to: other.to_string(),
        }),
    }
}

pub(crate) fn decode_audio(format: Format, bytes: &[u8]) -> Result<PcmAudio> {
    match format {
        Format::Wav => decode_wav(bytes),
        Format::Aiff => decode_aiff(bytes),
        Format::Au => decode_au(bytes),
        Format::Caf => crate::engines::formats_ext::decode_caf(bytes),
        Format::Flac => crate::engines::formats_ext::decode_flac(bytes),
        Format::M4a => crate::engines::formats_ext::decode_m4a(bytes),
        Format::Mp3 | Format::Ogg | Format::Opus => {
            #[cfg(feature = "native")]
            {
                if let Ok(wav) = crate::engines::video_native::decode_audio_to_wav_native(
                    bytes,
                    format.extension(),
                ) {
                    return decode_wav(&wav);
                }
            }
            Err(Error::codec(
                format.extension(),
                format!("decoding compressed `{format}` requires native FFmpeg"),
            ))
        }
        Format::Midi => crate::engines::formats_ext::decode_midi_to_pcm(bytes),
        other => Err(Error::codec(other.extension(), format!("not an audio format: {other}"))),
    }
}

fn decode_wav(bytes: &[u8]) -> Result<PcmAudio> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(Error::codec("wav", "invalid RIFF WAVE header"));
    }
    let mut pos = 12usize;
    let mut audio_fmt = 1u16;
    let mut channels = 1u16;
    let mut sample_rate = 44_100u32;
    let mut bits_per_sample = 16u16;
    let mut data_slice: Option<&[u8]> = None;

    while bytes.len().saturating_sub(pos) >= 8 {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]])
            as usize;
        let start = pos + 8;
        let end = start.saturating_add(size).min(bytes.len());
        if id == b"fmt " && end - start >= 16 {
            audio_fmt = u16::from_le_bytes([bytes[start], bytes[start + 1]]);
            channels = u16::from_le_bytes([bytes[start + 2], bytes[start + 3]]).max(1);
            let raw_sr = u32::from_le_bytes([
                bytes[start + 4],
                bytes[start + 5],
                bytes[start + 6],
                bytes[start + 7],
            ]);
            sample_rate = if raw_sr == 0 {
                44_100
            } else {
                raw_sr.clamp(8_000, 192_000)
            };
            bits_per_sample = u16::from_le_bytes([bytes[start + 14], bytes[start + 15]]);
            if audio_fmt == 0xFFFE && end - start >= 26 {
                audio_fmt = u16::from_le_bytes([bytes[start + 24], bytes[start + 25]]);
            }
        } else if id == b"data" {
            data_slice = Some(&bytes[start..end]);
        }
        pos = start.saturating_add(size.saturating_add(size & 1));
    }

    let data = data_slice.ok_or_else(|| Error::codec("wav", "missing data chunk"))?;
    let mut samples = Vec::new();
    match (audio_fmt, bits_per_sample) {
        (1, 8) => {
            samples.extend(data.iter().map(|&b| (f32::from(b) - 128.0) / 128.0));
        }
        (1, 16) => {
            for c in data.chunks_exact(2) {
                samples.push(f32::from(i16::from_le_bytes([c[0], c[1]])) / 32_768.0);
            }
        }
        (1, 24) => {
            for c in data.chunks_exact(3) {
                let raw = i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8;
                samples.push(raw as f32 / 8_388_608.0);
            }
        }
        (3, 32) => {
            for c in data.chunks_exact(4) {
                let f = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                samples.push(if f.is_finite() { f.clamp(-1.0, 1.0) } else { 0.0 });
            }
        }
        _ => {
            return Err(Error::codec(
                "wav",
                format!("unsupported WAV encoding fmt={audio_fmt} bits={bits_per_sample}"),
            ));
        }
    }

    Ok(PcmAudio {
        sample_rate,
        channels,
        samples,
    })
}

pub(crate) fn encode_wav(audio: &PcmAudio) -> Vec<u8> {
    let data_bytes = (audio.samples.len() * 2) as u32;
    let byte_rate = audio.sample_rate * u32::from(audio.channels) * 2;
    let block_align = audio.channels * 2;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&audio.channels.to_le_bytes());
    out.extend_from_slice(&audio.sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in &audio.samples {
        let pcm = (s.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    out
}

fn decode_aiff(bytes: &[u8]) -> Result<PcmAudio> {
    if bytes.len() < 46 || &bytes[0..4] != b"FORM" || &bytes[8..12] != b"AIFF" {
        return Err(Error::codec("aiff", "invalid FORM AIFF header"));
    }
    let mut pos = 12usize;
    let mut channels = 1u16;
    let mut sample_rate = 44_100u32;
    let mut ssnd: Option<&[u8]> = None;

    while bytes.len().saturating_sub(pos) >= 8 {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_be_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]])
            as usize;
        let start = pos + 8;
        let end = start.saturating_add(size).min(bytes.len());
        if id == b"COMM" && end - start >= 18 {
            channels = u16::from_be_bytes([bytes[start], bytes[start + 1]]).max(1);
            let raw_sr = decode_ieee80_be(&bytes[start + 8..start + 18]);
            sample_rate = if raw_sr == 0 {
                44_100
            } else {
                raw_sr.clamp(8_000, 192_000)
            };
        } else if id == b"SSND" && end - start >= 8 {
            ssnd = Some(&bytes[start + 8..end]);
        }
        pos = start.saturating_add(size.saturating_add(size & 1));
    }

    let data = ssnd.ok_or_else(|| Error::codec("aiff", "missing SSND chunk"))?;
    let mut samples = Vec::with_capacity(data.len() / 2);
    for c in data.chunks_exact(2) {
        samples.push(f32::from(i16::from_be_bytes([c[0], c[1]])) / 32_768.0);
    }
    Ok(PcmAudio {
        sample_rate,
        channels,
        samples,
    })
}

fn encode_aiff(audio: &PcmAudio) -> Vec<u8> {
    let frames = audio.frame_count() as u32;
    let pcm_bytes = (audio.samples.len() * 2) as u32;
    let ssnd_size = 8 + pcm_bytes;
    let form_size = 4 + (8 + 18) + (8 + ssnd_size);
    let mut out = Vec::with_capacity((form_size + 8) as usize);
    out.extend_from_slice(b"FORM");
    out.extend_from_slice(&form_size.to_be_bytes());
    out.extend_from_slice(b"AIFF");
    out.extend_from_slice(b"COMM");
    out.extend_from_slice(&18u32.to_be_bytes());
    out.extend_from_slice(&audio.channels.to_be_bytes());
    out.extend_from_slice(&frames.to_be_bytes());
    out.extend_from_slice(&16u16.to_be_bytes());
    out.extend_from_slice(&encode_ieee80_be(audio.sample_rate));
    out.extend_from_slice(b"SSND");
    out.extend_from_slice(&ssnd_size.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes()); // offset
    out.extend_from_slice(&0u32.to_be_bytes()); // blockSize
    for &s in &audio.samples {
        let pcm = (s.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        out.extend_from_slice(&pcm.to_be_bytes());
    }
    out
}

fn decode_au(bytes: &[u8]) -> Result<PcmAudio> {
    if bytes.len() < 24 || !bytes.starts_with(b".snd") {
        return Err(Error::codec("au", "invalid Sun AU header"));
    }
    let data_off = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let raw_sr = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let sample_rate = if raw_sr == 0 {
        44_100
    } else {
        raw_sr.clamp(8_000, 192_000)
    };
    let channels = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]).clamp(1, 8) as u16;
    if data_off > bytes.len() {
        return Err(Error::codec("au", "AU data offset exceeds file length"));
    }
    let mut samples = Vec::new();
    for c in bytes[data_off..].chunks_exact(2) {
        samples.push(f32::from(i16::from_be_bytes([c[0], c[1]])) / 32_768.0);
    }
    Ok(PcmAudio {
        sample_rate,
        channels,
        samples,
    })
}

fn encode_au(audio: &PcmAudio) -> Vec<u8> {
    let data_bytes = (audio.samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(24 + data_bytes as usize);
    out.extend_from_slice(b".snd");
    out.extend_from_slice(&24u32.to_be_bytes()); // data offset
    out.extend_from_slice(&data_bytes.to_be_bytes());
    out.extend_from_slice(&3u32.to_be_bytes()); // 16-bit linear PCM
    out.extend_from_slice(&audio.sample_rate.to_be_bytes());
    out.extend_from_slice(&u32::from(audio.channels).to_be_bytes());
    for &s in &audio.samples {
        let pcm = (s.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        out.extend_from_slice(&pcm.to_be_bytes());
    }
    out
}

fn encode_ieee80_be(rate: u32) -> [u8; 10] {
    if rate == 0 {
        return [0u8; 10];
    }
    let lz = rate.leading_zeros();
    let exp = (16_383 + 31 - lz) as u16;
    let mantissa = u64::from(rate) << (32 + lz);
    let mut out = [0u8; 10];
    out[0..2].copy_from_slice(&exp.to_be_bytes());
    out[2..10].copy_from_slice(&mantissa.to_be_bytes());
    out
}

fn decode_ieee80_be(b: &[u8]) -> u32 {
    if b.len() < 10 {
        return 44_100;
    }
    let exp = i32::from(u16::from_be_bytes([b[0], b[1]]) & 0x7FFF) - 16_383;
    let mant = u64::from_be_bytes([b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9]]);
    if !(0..=31).contains(&exp) {
        return 44_100;
    }
    (mant >> (63 - exp)) as u32
}

pub(crate) fn render_waveform_svg(audio: &PcmAudio, accent: &str) -> String {
    let mono = audio.mono_mix();
    let bars = 96usize;
    let width = 640u32;
    let height = 220u32;
    let mid = height as f32 * 0.5;
    let chunk = (mono.len() / bars).max(1);

    let mut svg = String::new();
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
    );
    let _ = writeln!(svg, "  <rect x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" rx=\"12\" fill=\"#14151a\"/>");
    let _ = writeln!(svg, "  <line x1=\"24\" y1=\"{mid:.1}\" x2=\"{}\" y2=\"{mid:.1}\" stroke=\"#2c2f3a\" stroke-width=\"1\"/>", width - 24);

    let inner_w = (width - 48) as f32;
    let step = inner_w / bars as f32;
    let bar_w = (step * 0.62).max(2.0);
    for i in 0..bars {
        let start = i * chunk;
        let end = (start + chunk).min(mono.len());
        let peak = if start < end {
            mono[start..end].iter().fold(0.0f32, |a, &s| a.max(s.abs()))
        } else {
            0.0
        };
        let bar_h = (peak * (height as f32 * 0.78)).max(4.0);
        let x = 24.0 + i as f32 * step;
        let y = mid - bar_h * 0.5;
        let _ = writeln!(
            svg,
            "  <rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{bar_w:.1}\" height=\"{bar_h:.1}\" rx=\"1.5\" fill=\"{accent}\"/>"
        );
    }
    let _ = writeln!(svg, "</svg>");
    svg
}

const SPEC_BINS: usize = 48;
const SPEC_WIN: usize = 96;

struct SpectrogramTables {
    /// Precomputed `hann[n] * cos(2*pi*(k+1)*n/WIN)` for each frequency bin `k`.
    cos_h: Box<[[f32; SPEC_WIN]]>,
    /// Precomputed `hann[n] * sin(2*pi*(k+1)*n/WIN)` for each frequency bin `k`.
    sin_h: Box<[[f32; SPEC_WIN]]>,
    /// Precomputed 256-entry Inferno RGBA color lookup table.
    inferno_lut: [[u8; 4]; 256],
}

fn spectrogram_tables() -> &'static SpectrogramTables {
    static TABLES: OnceLock<SpectrogramTables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut cos_h = vec![[0.0f32; SPEC_WIN]; SPEC_BINS].into_boxed_slice();
        let mut sin_h = vec![[0.0f32; SPEC_WIN]; SPEC_BINS].into_boxed_slice();
        let inv_win = 1.0 / (SPEC_WIN as f32);
        let two_pi = 2.0 * std::f32::consts::PI;

        for n in 0..SPEC_WIN {
            let w_hann = 0.5 - 0.5 * (two_pi * (n as f32) * inv_win).cos();
            for k in 0..SPEC_BINS {
                let ang = two_pi * ((k + 1) as f32) * (n as f32) * inv_win;
                cos_h[k][n] = w_hann * ang.cos();
                sin_h[k][n] = w_hann * ang.sin();
            }
        }

        let mut inferno_lut = [[0u8; 4]; 256];
        for (i, slot) in inferno_lut.iter_mut().enumerate() {
            let t = (i as f32) / 255.0;
            *slot = inferno_color_rgba(t);
        }

        SpectrogramTables {
            cos_h,
            sin_h,
            inferno_lut,
        }
    })
}

pub(crate) fn render_spectrogram_rgba(audio: &PcmAudio, width: u32, height: u32) -> RgbaImage {
    let mono = audio.mono_mix();
    let mut img = RgbaImage::new(width, height);
    if width == 0 || height == 0 {
        return img;
    }

    let tables = spectrogram_tables();
    let cols = width as usize;
    let rows = height as usize;
    let row_bins: Vec<usize> = (0..rows)
        .map(|row| (((rows - 1 - row) * SPEC_BINS) / rows).min(SPEC_BINS - 1))
        .collect();
    let raw: &mut [u8] = img.as_mut();
    let stride = cols * 4;

    for col in 0..cols {
        let center = if mono.is_empty() {
            0
        } else {
            (col * mono.len()) / cols
        };

        let mut frame = [0.0f32; SPEC_WIN];
        if center < mono.len() {
            let avail = (mono.len() - center).min(SPEC_WIN);
            frame[..avail].copy_from_slice(&mono[center..center + avail]);
        }

        let mut mags = [0.0f32; SPEC_BINS];
        let mut max_m = 1e-4f32;
        for k in 0..SPEC_BINS {
            let c_row = &tables.cos_h[k];
            let s_row = &tables.sin_h[k];
            let mut re = 0.0f32;
            let mut im = 0.0f32;
            for n in 0..SPEC_WIN {
                let s = frame[n];
                re += s * c_row[n];
                im -= s * s_row[n];
            }
            let mag = (re * re + im * im).sqrt();
            mags[k] = mag;
            max_m = max_m.max(mag);
        }

        let inv_max = 1.0 / max_m;
        let mut bin_colors = [[0u8; 4]; SPEC_BINS];
        for k in 0..SPEC_BINS {
            let norm = (mags[k] * inv_max).powf(0.45).clamp(0.0, 1.0);
            let lut_idx = (norm * 255.0).round() as usize;
            bin_colors[k] = tables.inferno_lut[lut_idx.min(255)];
        }

        let col_off = col * 4;
        for (row, &bin) in row_bins.iter().enumerate() {
            let dst = row * stride + col_off;
            raw[dst..dst + 4].copy_from_slice(&bin_colors[bin]);
        }
    }
    img
}

fn inferno_color_rgba(t: f32) -> [u8; 4] {
    let r = (255.0 * (t * 1.45).clamp(0.0, 1.0).powf(0.85)) as u8;
    let g = (255.0 * ((t - 0.25).max(0.0) * 1.35).clamp(0.0, 1.0).powf(1.2)) as u8;
    let b = (255.0 * (0.28 + 0.72 * (t * std::f32::consts::PI).sin().max(0.0))) as u8;
    [r, g, b, 255]
}

fn render_audio_reactive_lottie(audio: &PcmAudio) -> Vec<u8> {
    let mono = audio.mono_mix();
    let bar_count = 12usize;
    let chunk = (mono.len() / bar_count).max(1);
    let mut layers = Vec::with_capacity(bar_count);
    for i in 0..bar_count {
        let start = i * chunk;
        let end = (start + chunk).min(mono.len());
        let peak = if start < end {
            mono[start..end].iter().fold(0.1f32, |a, &s| a.max(s.abs()))
        } else {
            0.2
        };
        let x = 56.0 + i as f64 * 26.0;
        let h_peak = (f64::from(peak) * 240.0).clamp(24.0, 260.0);
        layers.push(serde_json::json!({
            "ind": i + 1,
            "ty": 4,
            "nm": format!("EQ_Bar_{:02}", i + 1),
            "hd": false,
            "ks": {
                "p": { "a": 0, "k": [x, 200.0] }
            },
            "shapes": [
                {
                    "ty": "rc",
                    "nm": "BarRect",
                    "s": {
                        "a": 1,
                        "k": [
                            { "t": 0, "s": [16.0, 28.0], "e": [16.0, h_peak] },
                            { "t": 30, "s": [16.0, h_peak], "e": [16.0, 28.0] }
                        ]
                    }
                },
                { "ty": "fl", "nm": "BarFill", "c": { "a": 0, "k": [0.15, 0.39, 0.92, 1.0] } }
            ]
        }));
    }
    let doc = serde_json::json!({
        "v": "5.10.2",
        "fr": 30,
        "ip": 0,
        "op": 60,
        "w": 400,
        "h": 400,
        "nm": "Export2 Audio EQ",
        "layers": layers
    });
    serde_json::to_vec_pretty(&doc).unwrap_or_else(|_| b"{}".to_vec())
}
