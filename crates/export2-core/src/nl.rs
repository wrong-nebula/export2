//! Deterministic plain-English recipe compiler (`export2 make "..."` and `⌘K` Command Palette).
//!
//! Compiles natural-language creative automation instructions into a validated, inspectable
//! Export² [`Recipe`] with zero network calls or non-deterministic LLM drift.

use crate::color::Rgba;
use crate::format::Format;
use crate::recipe::{
    Anchor, AspectFrameMode, ChannelPackMode, DitherMode, FanoutTarget, LayerTarget, MatchFilter,
    Operation, OutputSpec, Recipe, ResizeMode, Rule, TonemapMode, VideoPreset,
};

/// Result of compiling a plain-English automation goal into an Export² recipe.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledIntent {
    /// Validated deterministic recipe.
    pub recipe: Recipe,
    /// Human-readable summary of what was parsed.
    pub summary: String,
    /// Generated YAML representation.
    pub yaml: String,
}

/// Compiles a plain-English prompt (e.g. `"make all PNGs 1:1 smart-crop WebP under 150KB with Kodak 2383"`)
/// into a validated Export² [`Recipe`].
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "single readable deterministic intent parser covering formats, triggers, ops, and fan-out"
)]
pub fn compile_natural_language_recipe(prompt: &str) -> CompiledIntent {
    let trimmed = prompt.trim();
    let lower = trimmed.to_ascii_lowercase();
    let mut ops = Vec::new();
    let mut when = MatchFilter::default();

    // 1. Source format hints
    for (kw, fmt) in [
        ("png", Format::Png),
        ("jpg", Format::Jpeg),
        ("jpeg", Format::Jpeg),
        ("psd", Format::Psd),
        ("svg", Format::Svg),
        ("lottie", Format::Lottie),
        ("glb", Format::Glb),
        ("gltf", Format::Gltf),
        ("tiff", Format::Tiff),
        ("tga", Format::Tga),
        ("avif", Format::Avif),
        ("jxl", Format::Jxl),
        ("dng", Format::Dng),
        ("cr2", Format::Cr2),
        ("nef", Format::Nef),
        ("arw", Format::Arw),
        ("pdf", Format::Pdf),
        ("markdown", Format::Markdown),
        ("md", Format::Markdown),
        ("docx", Format::Docx),
        ("pptx", Format::Pptx),
        ("epub", Format::Epub),
        ("rtf", Format::Rtf),
        ("xlsx", Format::Xlsx),
        ("excel", Format::Xlsx),
        ("csv", Format::Csv),
        ("tsv", Format::Tsv),
        ("jsonl", Format::Jsonl),
        ("ndjson", Format::Jsonl),
        ("yaml", Format::Yaml),
        ("toml", Format::Toml),
        ("sql", Format::Sql),
        ("jsondata", Format::JsonData),
        ("xmldata", Format::XmlData),
        ("mp4", Format::Mp4),
        ("mov", Format::Mov),
        ("mkv", Format::Mkv),
        ("webm", Format::Webm),
        ("avi", Format::Avi),
        ("y4m", Format::Y4m),
        ("srt", Format::Srt),
        ("vtt", Format::Vtt),
        ("ass", Format::Ass),
        ("mp3", Format::Mp3),
        ("opus", Format::Opus),
        ("dbc", Format::Dbc),
        ("canasc", Format::CanAsc),
        ("candump", Format::Candump),
        ("socketcan", Format::Candump),
        ("mcap", Format::Mcap),
        ("urdf", Format::Urdf),
        ("gsdf", Format::GazeboSdf),
        ("gazebo", Format::GazeboSdf),
        ("nmea", Format::Nmea),
        ("influxlp", Format::InfluxLp),
        ("waypoints", Format::Waypoints),
        ("mavlink", Format::Waypoints),
    ] {
        if has_source_hint(&lower, kw) && !when.formats.contains(&fmt) {
            when.formats.push(fmt);
        }
    }

    // 2. Target format detection
    let target_format = detect_target_format(&lower);

    // 3. Metadata triggers
    if lower.contains("if hidden") || lower.contains("with hidden") {
        when.has_hidden_layers = Some(true);
    }
    if lower.contains("wide") || lower.contains("> 1024") || lower.contains("over 1024") {
        when.min_width = Some(1024);
    }

    // 4. Structural operations
    if lower.contains("hidden") && (lower.contains("strip") || lower.contains("remove") || lower.contains("clean")) {
        ops.push(Operation::StripLayers {
            target: LayerTarget::Hidden,
        });
    } else if lower.contains("all layers") || lower.contains("remove layers") {
        ops.push(Operation::StripLayers {
            target: LayerTarget::All,
        });
    }
    if lower.contains("flatten") {
        ops.push(Operation::Flatten);
    }
    if lower.contains("no anim") || lower.contains("strip anim") || lower.contains("freeze") {
        ops.push(Operation::StripAnimations { pattern: None });
    }

    // 5. Background removal & trim
    if lower.contains("transparent")
        || lower.contains("remove bg")
        || lower.contains("remove background")
        || lower.contains("cutout")
        || lower.contains("no background")
    {
        ops.push(Operation::RemoveBg {
            tolerance: 36,
            feather: 14,
            background: None,
        });
    }
    if lower.contains("trim") || lower.contains("autocrop") {
        ops.push(Operation::Trim { tolerance: 0 });
    }

    // 6. Color operations (recolor, duotone, grayscale, invert, 3D LUT, grade)
    if let Some((from, to)) = parse_recolor_phrase(&lower) {
        ops.push(Operation::Recolor {
            from,
            to,
            tolerance: 0.28,
            target_name: None,
        });
    }
    if lower.contains("grayscale") || lower.contains("black and white") || lower.contains("monochrome") {
        ops.push(Operation::Grayscale);
    }
    if lower.contains("invert") {
        ops.push(Operation::Invert);
    }
    if lower.contains("duotone") {
        ops.push(Operation::Duotone {
            shadow: Rgba::rgb(30, 27, 75),
            highlight: Rgba::rgb(56, 189, 248),
        });
    }
    if let Some(preset) = detect_lut_preset(&lower) {
        ops.push(Operation::Lut3d {
            preset: preset.to_owned(),
            cube_data: None,
            intensity: 0.85,
        });
    }
    if lower.contains("bright") || lower.contains("contrast") || lower.contains("blur") || lower.contains("vibrant") {
        ops.push(Operation::AdjustColor {
            brightness: if lower.contains("bright") { 0.12 } else { 0.0 },
            contrast: if lower.contains("contrast") { 0.18 } else { 0.0 },
            saturation: if lower.contains("vibrant") { 0.25 } else { 0.0 },
            hue_rotate: 0.0,
            blur: if lower.contains("blur") && !lower.contains("blur fill") && !lower.contains("blur-fill") {
                3.0
            } else {
                0.0
            },
        });
    }

    // 7. Aspect framing & resize & pad
    if let Some((rw, rh, width)) = detect_aspect_ratio(&lower) {
        let mode = if lower.contains("smart") {
            AspectFrameMode::SmartCrop
        } else if lower.contains("blur") {
            AspectFrameMode::BlurFill
        } else if lower.contains("solid") {
            AspectFrameMode::SolidFill
        } else {
            AspectFrameMode::SmartCrop
        };
        ops.push(Operation::AspectFrame {
            ratio_w: rw,
            ratio_h: rh,
            width,
            mode,
            background: None,
        });
    } else if let Some(px) = extract_number_with_suffix(&lower, "px") {
        if lower.contains("pad") || lower.contains("square") {
            ops.push(Operation::Pad {
                width: px.clamp(32, 4096),
                height: px.clamp(32, 4096),
                background: Some(Rgba::rgb(255, 255, 255)),
                margin: (px / 14).max(8),
            });
        } else {
            ops.push(Operation::Resize {
                width: Some(px.clamp(16, 8192)),
                height: None,
                mode: ResizeMode::Fit,
            });
        }
    }

    // 8. Stamp watermark
    if lower.contains("stamp") || lower.contains("watermark") || lower.contains("proof") {
        ops.push(Operation::Stamp {
            text: "PROOF {width}x{height}".to_owned(),
            anchor: Anchor::BottomRight,
            color: Rgba::rgb(255, 255, 255),
            opacity: 0.9,
            scale: 2,
        });
    }

    // 8b. Pro shader / PBR / creative ops
    if lower.contains("tonemap") || lower.contains("aces") || lower.contains("agx") {
        let mode = if lower.contains("agx") {
            TonemapMode::Agx
        } else if lower.contains("reinhard") {
            TonemapMode::Reinhard
        } else {
            TonemapMode::Aces
        };
        ops.push(Operation::Tonemap {
            mode,
            exposure: 0.0,
        });
    }
    if lower.contains("normal map") || lower.contains("normal-map") || lower.contains("bump") {
        ops.push(Operation::NormalMap {
            strength: 2.5,
            invert_y: lower.contains("directx") || lower.contains("dx"),
        });
    }
    if lower.contains("orm") || lower.contains("channel pack") || lower.contains("channel-pack") {
        ops.push(Operation::ChannelPack {
            mode: if lower.contains("hdrp") {
                ChannelPackMode::MaskHdrp
            } else {
                ChannelPackMode::Orm
            },
        });
    }
    if lower.contains("seamless") || lower.contains("tileable") {
        ops.push(Operation::TileSeamless { blend_pct: 0.2 });
    }
    if lower.contains("dither") || lower.contains("gameboy") || lower.contains("1-bit") {
        let mode = if lower.contains("gameboy") {
            DitherMode::Gameboy
        } else if lower.contains("bayer") {
            DitherMode::Bayer4
        } else if lower.contains("1-bit") || lower.contains("mono") {
            DitherMode::Mono
        } else {
            DitherMode::FloydSteinberg
        };
        ops.push(Operation::Dither { mode, colors: 4 });
    }
    if lower.contains("pixelate") || lower.contains("pixel art") {
        ops.push(Operation::Pixelate { block_size: 8 });
    }
    if lower.contains("halftone") {
        ops.push(Operation::Halftone { cell_size: 8 });
    }
    if lower.contains("qr") {
        ops.push(Operation::QrStamp {
            data: "https://export2.dev".to_owned(),
            anchor: Anchor::BottomRight,
            scale: 0.18,
        });
    }
    if lower.contains("lift subject") || lower.contains("vision cutout") || lower.contains("subject cutout") {
        ops.push(Operation::VisionCutout);
    }
    if lower.contains("redact") || lower.contains("blur faces") || lower.contains("hide faces") {
        ops.push(Operation::VisionRedact {
            faces: true,
            text: lower.contains("text") || lower.contains("redact"),
            blur_radius: 14.0,
        });
    }
    if lower.contains("deskew") || lower.contains("rectify document") {
        ops.push(Operation::VisionDeskew);
    }

    // 8c. Audio DSP ops
    if lower.contains("normalize audio") || lower.contains("loudness") {
        ops.push(Operation::AudioNormalize { target_db: -1.0 });
    }
    if lower.contains("reverse audio") || lower.contains("backwards") {
        ops.push(Operation::AudioReverse);
    }
    if lower.contains("mono") && (lower.contains("wav") || lower.contains("audio") || lower.contains("aiff")) {
        ops.push(Operation::AudioMono);
    }
    if lower.contains("fade") {
        ops.push(Operation::AudioFade {
            fade_in_secs: 0.15,
            fade_out_secs: 0.2,
        });
    }

    // 9. 3D ops
    if lower.contains("center") || lower.contains("ground") || lower.contains("normalize") {
        ops.push(Operation::Center3d {
            ground_y: true,
            normalize_unit: true,
        });
    }
    if lower.contains("decimate") || lower.contains("low poly") || lower.contains("simplify") {
        ops.push(Operation::Decimate3d {
            ratio: 0.5,
            max_texture_size: Some(1024),
        });
    }

    // 10. Metadata, photo/print, optimize, video & subtitle ops, & target KB/MB size
    if lower.contains("strip gps") || lower.contains("remove gps") || lower.contains("strip location") {
        ops.push(Operation::StripGps);
    } else if lower.contains("strip metadata") || lower.contains("exif") {
        ops.push(Operation::StripMetadata);
    }
    if lower.contains("auto orient") || lower.contains("auto-orient") || lower.contains("fix orientation") {
        ops.push(Operation::AutoOrient);
    }
    if lower.contains("raw develop")
        || lower.contains("develop raw")
        || lower.contains("warmer")
        || lower.contains("lift shadows")
        || lower.contains("recover highlights")
    {
        ops.push(Operation::RawDevelop {
            exposure_ev: if lower.contains("brighter") || lower.contains("+1 ev") {
                0.75
            } else {
                0.2
            },
            temperature: if lower.contains("warmer") {
                0.25
            } else if lower.contains("cooler") {
                -0.25
            } else {
                0.0
            },
            tint: 0.0,
            highlights: if lower.contains("recover highlights") { -0.4 } else { -0.15 },
            shadows: if lower.contains("lift shadows") { 0.45 } else { 0.2 },
            vibrance: 0.2,
        });
    }
    if lower.contains("print prep")
        || lower.contains("print-prep")
        || lower.contains("cmyk")
        || lower.contains("bleed")
        || lower.contains("crop marks")
        || lower.contains("300 dpi")
        || lower.contains("300dpi")
        || lower.contains("prepress")
    {
        ops.push(Operation::PrintPrep {
            dpi: extract_number_with_suffix(&lower, "dpi").unwrap_or(300).clamp(72, 1200),
            bleed_mm: if lower.contains("no bleed") { 0.0 } else { 3.0 },
            crop_marks: !lower.contains("no crop marks"),
            cmyk_softproof: lower.contains("cmyk") || lower.contains("prepress") || lower.contains("print prep") || lower.contains("print-prep"),
            ink_limit_pct: 300,
        });
    }
    if lower.contains("compress images") || lower.contains("slim deck") || lower.contains("shrink pdf") {
        ops.push(Operation::DocCompressImages {
            max_width: 1600,
            quality: 76,
        });
    }
    if lower.contains("confidential") || (lower.contains("watermark") && (lower.contains("pdf") || lower.contains("doc") || lower.contains("epub") || lower.contains("markdown"))) {
        ops.push(Operation::DocWatermark {
            text: if lower.contains("draft") {
                "DRAFT".to_owned()
            } else {
                "CONFIDENTIAL".to_owned()
            },
            opacity: 0.22,
            angle_deg: 38.0,
            color: None,
        });
    }
    if lower.contains("strip doc") || lower.contains("clean metadata") {
        ops.push(Operation::DocStripMetadata);
    }
    if lower.contains("mask pii") || lower.contains("redact pii") || lower.contains("anonymize") {
        ops.push(Operation::DataMaskPii { columns: None });
    }
    if lower.contains("dedupe") || lower.contains("deduplicate") || lower.contains("remove duplicates") {
        ops.push(Operation::DataDedupe { columns: None });
    }
    if let Some(lim) = extract_number_with_prefix(&lower, "limit ")
        .or_else(|| extract_number_with_prefix(&lower, "first "))
    {
        if lower.contains("row") || lower.contains("csv") || lower.contains("xlsx") || lower.contains("jsonl") || lower.contains("limit ") {
            ops.push(Operation::DataLimit {
                offset: 0,
                limit: (lim as usize).clamp(1, 50_000),
            });
        }
    }
    if lower.contains("optimize") || lower.contains("compact") || lower.contains("minify") {
        ops.push(Operation::Optimize);
    }
    if lower.contains("discord") || lower.contains("8mb") || lower.contains("8 mb") {
        ops.push(Operation::VideoPreset {
            preset: VideoPreset::Discord8mb,
        });
    } else if lower.contains("prores") {
        ops.push(Operation::VideoPreset {
            preset: VideoPreset::Prores422,
        });
    } else if lower.contains("hevc") || lower.contains("h265") || lower.contains("h.265") {
        ops.push(Operation::VideoPreset {
            preset: VideoPreset::AppleHevc,
        });
    } else if lower.contains("av1") {
        ops.push(Operation::VideoPreset {
            preset: VideoPreset::ArchiveAv1,
        });
    } else if lower.contains("remux") || lower.contains("stream copy") {
        ops.push(Operation::VideoPreset {
            preset: VideoPreset::RemuxFast,
        });
    } else if lower.contains("1080p") {
        ops.push(Operation::VideoPreset {
            preset: VideoPreset::Web1080p,
        });
    } else if lower.contains("720p") {
        ops.push(Operation::VideoPreset {
            preset: VideoPreset::Web720p,
        });
    }
    if lower.contains("mute") || lower.contains("no audio") || lower.contains("remove audio") {
        ops.push(Operation::VideoMute);
    }
    if lower.contains("faststart") || lower.contains("web stream") {
        ops.push(Operation::VideoFaststart);
    }
    if lower.contains("deinterlace") {
        ops.push(Operation::VideoDeinterlace);
    }
    if lower.contains("autocrop") || lower.contains("black bar") || lower.contains("letterbox") {
        ops.push(Operation::VideoAutocrop);
    }
    if lower.contains("contact sheet") || lower.contains("storyboard") {
        ops.push(Operation::VideoContactSheet { cols: 4, rows: 3 });
    }
    if lower.contains("hdr to sdr") || lower.contains("hdr->sdr") || lower.contains("tonemap video") {
        ops.push(Operation::VideoHdrToSdr {
            mode: "hable".to_owned(),
        });
    }
    if lower.contains("stabilize") || lower.contains("deshake") {
        ops.push(Operation::VideoCleanup {
            denoise: 0.0,
            sharpen: 0.0,
            stabilize: true,
        });
    } else if lower.contains("denoise") || lower.contains("sharpen") {
        ops.push(Operation::VideoCleanup {
            denoise: if lower.contains("denoise") { 3.0 } else { 0.0 },
            sharpen: if lower.contains("sharpen") { 1.0 } else { 0.0 },
            stabilize: false,
        });
    }
    if lower.contains("boomerang") {
        ops.push(Operation::VideoReverse { boomerang: true });
    } else if lower.contains("reverse video") {
        ops.push(Operation::VideoReverse { boomerang: false });
    }
    if lower.contains("rotate 90") || lower.contains("rotate 180") || lower.contains("rotate 270") || lower.contains("flip horizontal") || lower.contains("flip vertical") {
        let degrees = if lower.contains("rotate 270") {
            270
        } else if lower.contains("rotate 180") {
            180
        } else if lower.contains("rotate 90") {
            90
        } else {
            0
        };
        ops.push(Operation::VideoRotate {
            degrees,
            flip_h: lower.contains("flip horizontal"),
            flip_v: lower.contains("flip vertical"),
        });
    }
    if lower.contains("fade in") || lower.contains("fade out") {
        ops.push(Operation::VideoFade {
            fade_in_secs: if lower.contains("fade in") { 0.5 } else { 0.0 },
            fade_out_secs: if lower.contains("fade out") { 0.5 } else { 0.0 },
            fade_audio: true,
        });
    }
    if lower.contains("10-bit") || lower.contains("10bit") || lower.contains("2-pass") || lower.contains("two-pass") || lower.contains("hwaccel") || lower.contains("cfr") {
        ops.push(Operation::VideoEncodeOpts {
            pix_fmt: None,
            ten_bit: lower.contains("10-bit") || lower.contains("10bit"),
            gop: None,
            two_pass: lower.contains("2-pass") || lower.contains("two-pass"),
            hwaccel_decode: lower.contains("hwaccel"),
            vsync_cfr: lower.contains("cfr"),
            tune: None,
            lossless_copy: lower.contains("lossless copy"),
        });
    }
    if lower.contains("stereo") && (lower.contains("video") || lower.contains("mp4") || lower.contains("mkv") || lower.contains("mov")) {
        ops.push(Operation::VideoTracks {
            audio_track: None,
            subtitle_track: None,
            keep_all_audio: false,
            keep_chapters: true,
            audio_codec: None,
            audio_bitrate_kbps: None,
            downmix_stereo: true,
        });
    }
    if lower.contains("loudnorm") || lower.contains("lufs") || lower.contains("broadcast loudness") {
        let target_lufs = if lower.contains("-24") || lower.contains("broadcast") {
            -24.0
        } else if lower.contains("-16") || lower.contains("podcast") {
            -16.0
        } else {
            -14.0
        };
        ops.push(Operation::VideoLoudnorm {
            target_lufs,
            true_peak_db: -1.5,
            lra: 11.0,
        });
    }
    if lower.contains("trim silence") || lower.contains("remove silence") || lower.contains("jump cut") {
        ops.push(Operation::VideoTrimSilence {
            noise_db: -35.0,
            min_silence_secs: 0.5,
        });
    }
    if lower.contains("clean sub") || lower.contains("strip sdh") || lower.contains("fix overlap") {
        ops.push(Operation::SubClean {
            strip_sdh: true,
            fix_overlaps: true,
            strip_formatting: true,
        });
    }
    if lower.contains("wrap sub") || lower.contains("42 char") {
        ops.push(Operation::SubWrap { max_chars: 42 });
    }
    // Localization & config operations
    if lower.contains("sort keys") || lower.contains("sort strings") {
        ops.push(Operation::LocSortKeys {
            descending: lower.contains("desc"),
        });
    }
    if lower.contains("dedupe keys") || lower.contains("deduplicate keys") {
        ops.push(Operation::LocDedupeKeys);
    }
    if lower.contains("fill missing") {
        ops.push(Operation::LocFillMissing { fallback: None });
    }
    if lower.contains("redact secret") || lower.contains("mask secret") || lower.contains("scrub secret") {
        ops.push(Operation::LocRedactSecrets);
    }
    if lower.contains("normalize placeholder") {
        let style = if lower.contains("apple") || lower.contains("swift") {
            "apple"
        } else if lower.contains("printf") || lower.contains("android") {
            "printf"
        } else if lower.contains("mustache") {
            "mustache"
        } else {
            "icu"
        };
        ops.push(Operation::LocNormalizePlaceholders {
            style: style.to_owned(),
        });
    }
    // Geospatial & GPS operations
    if lower.contains("simplify") {
        let tol = extract_number_with_suffix(&lower, "m").map_or(15.0, f64::from);
        ops.push(Operation::GeoSimplify { tolerance_m: tol });
    }
    if lower.contains("round coord") || lower.contains("round precision") || lower.contains("decimals") {
        let decimals = if lower.contains("4 decimal") {
            4
        } else if lower.contains("5 decimal") {
            5
        } else if lower.contains("7 decimal") {
            7
        } else {
            6
        };
        ops.push(Operation::GeoRoundPrecision { decimals });
    }
    if lower.contains("rewind") || lower.contains("right-hand") || lower.contains("close ring") {
        ops.push(Operation::GeoRewind);
    }
    if lower.contains("strip properties") || lower.contains("drop properties") {
        ops.push(Operation::GeoStripProperties { keep_keys: None });
    }
    // Scientific, bioinformatics & molecular operations
    if lower.contains("reverse complement") || lower.contains("revcomp") {
        ops.push(Operation::BioReverseComplement);
    }
    if lower.contains("transcribe") || lower.contains("to rna") {
        ops.push(Operation::BioTranscribe {
            to_rna: !lower.contains("to dna") && !lower.contains("reverse transcribe"),
        });
    }
    if lower.contains("translate") && (lower.contains("protein") || lower.contains("amino") || lower.contains("fasta") || lower.contains("dna") || lower.contains("rna") || lower.contains("frame")) {
        let frame = if lower.contains("frame 2") {
            2
        } else if lower.contains("frame 3") {
            3
        } else {
            1
        };
        ops.push(Operation::BioTranslate { frame });
    }
    if lower.contains("trim quality") || lower.contains("phred") || lower.contains("trim low quality") {
        let q = extract_number_with_prefix(&lower, "q")
            .or_else(|| extract_number_with_prefix(&lower, "phred "))
            .map_or(20u8, |n| (n as u8).min(60));
        ops.push(Operation::BioTrimQuality { min_phred: q });
    }
    if lower.contains("strip water") || lower.contains("strip hetatm") || lower.contains("remove water") || lower.contains("remove ligand") {
        ops.push(Operation::BioStripHetatm);
    }
    if lower.contains("center molecule") || lower.contains("center atoms") || lower.contains("center pdb") {
        ops.push(Operation::BioCenterMolecule);
    }
    if lower.contains("find orf") || lower.contains("open reading frame") || lower.contains("orfs") {
        let min_aa = extract_number_with_prefix(&lower, "min ")
            .map_or(10usize, |n| (n as usize).clamp(3, 500));
        ops.push(Operation::BioFindOrfs { min_aa });
    }
    if lower.contains("normalize origin") || lower.contains("snap to origin") || lower.contains("zero origin") {
        ops.push(Operation::CadNormalizeOrigin { margin_mm: 0.0 });
    }
    if lower.contains("optimize toolpath") || lower.contains("minimize rapid") || lower.contains("tsp toolpath") {
        ops.push(Operation::CadOptimizeToolpath);
    }
    if lower.contains("flatten layer") || lower.contains("merge cad layer") {
        ops.push(Operation::CadFlattenLayers {
            layer_name: "0".to_owned(),
        });
    }
    if lower.contains("kerf") || lower.contains("cutter offset") || lower.contains("cad offset") {
        ops.push(Operation::CadOffset { distance_mm: 0.1 });
    }
    if lower.contains("panelize") || lower.contains("step and repeat") {
        let cols = if lower.contains("3x") { 3 } else { 2 };
        let rows = if lower.contains("x3") { 3 } else { 2 };
        ops.push(Operation::CadPanelize {
            cols,
            rows,
            spacing_mm: 2.0,
        });
    }
    if lower.contains("extrude") && (lower.contains("mm") || lower.contains("cad") || lower.contains("dxf") || lower.contains("pcb")) {
        let depth_mm = extract_number_with_suffix(&lower, "mm")
            .map_or(1.6, |n| f64::from(n).clamp(0.2, 200.0));
        ops.push(Operation::CadExtrude { depth_mm });
    }
    if lower.contains("mirror") && (lower.contains("cad") || lower.contains("dxf") || lower.contains("pcb") || lower.contains("gerber") || lower.contains("gcode") || lower.contains("dst")) {
        let axis = if lower.contains("mirror y") || lower.contains("vertical") {
            "y"
        } else {
            "x"
        };
        ops.push(Operation::CadMirror {
            axis: axis.to_owned(),
        });
    }
    if lower.contains("rotate") && (lower.contains("cad") || lower.contains("dxf") || lower.contains("pcb") || lower.contains("gerber") || lower.contains("gcode")) {
        let angle_deg = if lower.contains("270") {
            270.0
        } else if lower.contains("180") {
            180.0
        } else {
            90.0
        };
        ops.push(Operation::CadRotate { angle_deg });
    }
    if lower.contains("transpose") {
        let semitones = if lower.contains("octave down") || lower.contains("-12") {
            -12
        } else if lower.contains("octave") || lower.contains("+12") {
            12
        } else if let Some(n) = extract_number_with_prefix(&lower, "down ") {
            -(n.min(48) as i8)
        } else if let Some(n) = extract_number_with_prefix(&lower, "up ") {
            n.min(48) as i8
        } else if let Some(n) = extract_number_with_prefix(&lower, "transpose ") {
            n.min(48) as i8
        } else {
            2
        };
        ops.push(Operation::MusicTranspose { semitones });
    }
    if lower.contains("bpm") || lower.contains("tempo") {
        let bpm = extract_number_with_suffix(&lower, "bpm")
            .or_else(|| extract_number_with_prefix(&lower, "tempo "))
            .map(|n| f64::from(n).clamp(20.0, 360.0));
        if bpm.is_some() {
            ops.push(Operation::MusicTempo { bpm, scale: None });
        }
    }
    if lower.contains("quantize")
        && !lower.contains("palette")
        && !lower.contains("vox")
        && !lower.contains("color")
    {
        let grid_divisions = if lower.contains("32nd") || lower.contains("1/32") {
            32
        } else if lower.contains("8th") || lower.contains("1/8") {
            8
        } else if lower.contains("quarter") || lower.contains("1/4") {
            4
        } else {
            16
        };
        ops.push(Operation::MusicQuantize {
            grid_divisions,
            strength: 1.0,
        });
    }
    if lower.contains("normalize velocity") || lower.contains("balance velocity") {
        ops.push(Operation::MusicVelocityNormalize {
            target: 96,
            min_vel: 32,
            max_vel: 120,
        });
    }
    if lower.contains("strip drums") || lower.contains("strip percussion") || lower.contains("remove drums") {
        ops.push(Operation::MusicFilterTracks {
            keep_tracks: Vec::new(),
            strip_tracks: Vec::new(),
            strip_percussion: true,
        });
    }
    if lower.contains("humanize") {
        ops.push(Operation::MusicHumanize {
            timing_ms: 12.0,
            velocity_range: 10,
        });
    }
    if lower.contains("merge tracks") || lower.contains("collapse tracks") || lower.contains("type 0") {
        ops.push(Operation::MusicMerge);
    }
    if lower.contains("swing") || lower.contains("shuffle") {
        let grid_divisions = if lower.contains("16th") || lower.contains("1/16") {
            16
        } else {
            8
        };
        ops.push(Operation::MusicSwing {
            amount: 0.33,
            grid_divisions,
        });
    }
    if lower.contains("arpeggiat") || lower.contains("arp ") || lower.ends_with(" arp") {
        let direction = if lower.contains("up-down") || lower.contains("up down") {
            "up-down"
        } else if lower.contains("down") {
            "down"
        } else {
            "up"
        };
        let step_divisions = if lower.contains("32nd") || lower.contains("1/32") {
            32
        } else if lower.contains("8th") || lower.contains("1/8") {
            8
        } else {
            16
        };
        ops.push(Operation::MusicArpeggiate {
            step_divisions,
            direction: direction.to_owned(),
        });
    }
    if lower.contains("strip junk")
        || lower.contains("ds_store")
        || lower.contains("__macosx")
        || lower.contains("clean archive")
    {
        ops.push(Operation::ArchiveFilter {
            include: Vec::new(),
            exclude: Vec::new(),
            strip_junk: true,
        });
    }
    if lower.contains("reproducible")
        || lower.contains("normalize archive")
        || lower.contains("sanitize path")
        || lower.contains("zero timestamp")
    {
        ops.push(Operation::ArchiveNormalize {
            sort_entries: true,
            zero_timestamps: true,
            sanitize_paths: true,
        });
    }
    if lower.contains("dedupe archive")
        || lower.contains("deduplicate files")
        || (lower.contains("dedupe") && (lower.contains("zip") || lower.contains("tar") || lower.contains("archive")))
    {
        ops.push(Operation::ArchiveDedupe { by_content: true });
    }
    if lower.contains("strip prefix") || lower.contains("strip components") {
        ops.push(Operation::ArchiveStripPrefix {
            prefix: None,
            levels: 1,
        });
    }
    if lower.contains("flatten archive") || lower.contains("flatten folder") {
        ops.push(Operation::ArchiveFlatten { separator: None });
    }
    if lower.contains("archive manifest") || lower.contains("sha256 manifest") || lower.contains("inject manifest") {
        ops.push(Operation::ArchiveManifest {
            include_sha256: true,
        });
    }
    if lower.contains("recompress") || lower.contains("max compression") {
        let level = if lower.contains("store") || lower.contains("uncompressed") {
            0
        } else {
            9
        };
        ops.push(Operation::ArchiveRecompress { level });
    }
    if lower.contains("chmod 755") || lower.contains("make executable") {
        ops.push(Operation::ArchiveChmod {
            pattern: if lower.contains(".sh") || lower.contains("script") {
                Some("*.sh".to_owned())
            } else {
                None
            },
            mode: 0o755,
        });
    } else if lower.contains("chmod 644") || lower.contains("strip executable") || lower.contains("remove executable") {
        ops.push(Operation::ArchiveChmod {
            pattern: None,
            mode: 0o644,
        });
    }
    if lower.contains("redact email")
        || lower.contains("scrub har")
        || lower.contains("redact har")
        || (lower.contains("redact")
            && (lower.contains("eml")
                || lower.contains("mbox")
                || lower.contains("har")
                || lower.contains("warc")
                || lower.contains("mail")))
    {
        ops.push(Operation::WebRedactPii {
            redact_emails: true,
            redact_tokens: true,
            redact_ips: true,
        });
    }
    if lower.contains("strip tracking") || lower.contains("strip utm") || lower.contains("strip cookie") {
        ops.push(Operation::WebStripHeaders {
            headers: Vec::new(),
            strip_tracking: true,
        });
    }
    if lower.contains("strip attachment") || lower.contains("remove attachment") {
        ops.push(Operation::WebStripAttachments {
            keep_mime: Vec::new(),
        });
    }
    if lower.contains("strip html") || lower.contains("plain text mail") {
        ops.push(Operation::WebStripHtml);
    }
    if lower.contains("dedupe feed") || lower.contains("dedupe mail") || lower.contains("dedupe rss") {
        ops.push(Operation::WebDedupe { by_url_or_id: true });
    }
    if lower.contains("canonicalize url") || lower.contains("normalize url") || lower.contains("force https") {
        ops.push(Operation::WebCanonicalizeUrls {
            strip_fragments: lower.contains("fragment") || lower.contains("hash"),
            force_https: lower.contains("https"),
        });
    }
    if lower.contains("extract link") || lower.contains("list link") {
        ops.push(Operation::WebExtractLinks { unique_only: true });
    }
    if lower.contains("redact log") || lower.contains("scrub log") || lower.contains("anonymize log") {
        ops.push(Operation::LogRedactPii {
            redact_emails: true,
            redact_tokens: true,
            redact_ips: true,
        });
    }
    if lower.contains("errors only") || lower.contains("only errors") || lower.contains("filter errors") {
        ops.push(Operation::LogFilter {
            min_severity: Some("error".to_owned()),
            service: None,
            query: None,
            min_status: None,
            max_status: None,
        });
    }
    if lower.contains("dedupe log") || lower.contains("collapse stack") {
        ops.push(Operation::LogDedupe);
    }
    if lower.contains("sample log") || lower.contains("downsample log") {
        ops.push(Operation::LogSample {
            every_n: 5,
            keep_errors: true,
        });
    }
    if lower.contains("anonymize ip") || lower.contains("mask subnet") || lower.contains("truncate ip") {
        let ipv4_prefix_bits = if lower.contains("/16") {
            16
        } else if lower.contains("/8") {
            8
        } else {
            24
        };
        ops.push(Operation::LogAnonymizeIp { ipv4_prefix_bits });
    }
    if lower.contains("correlate trace") || lower.contains("trace tree") || lower.contains("span hierarchy") {
        ops.push(Operation::LogCorrelateTrace { trace_id: None });
    }
    if lower.contains("cluster log") || lower.contains("log pattern") || lower.contains("log template") {
        ops.push(Operation::LogClusterPatterns { min_count: 1 });
    }
    if lower.contains("strip private key") || lower.contains("remove private key") || lower.contains("public key only") {
        ops.push(Operation::SecStripPrivateKeys);
    }
    if lower.contains("filter expired") || lower.contains("drop expired") || lower.contains("valid certs") {
        ops.push(Operation::SecFilterExpired {
            now_epoch_secs: None,
        });
    }
    if lower.contains("redact claim") || lower.contains("scrub jwt") {
        ops.push(Operation::SecRedactClaims);
    }
    if lower.contains("normalize pem") || lower.contains("normalize sbom") || lower.contains("normalize jwks") {
        ops.push(Operation::SecNormalize);
    }
    if lower.contains("order chain") || lower.contains("sort chain") || lower.contains("validate chain") {
        ops.push(Operation::SecOrderChain);
    }
    if lower.contains("strip copyleft") || lower.contains("drop gpl") || lower.contains("filter license") {
        ops.push(Operation::SecFilterLicense {
            allow: Vec::new(),
            deny: vec!["GPL".to_owned(), "AGPL".to_owned(), "SSPL".to_owned()],
        });
    }
    if lower.contains("strip payload") || lower.contains("header only pcap") || lower.contains("truncate packet") {
        ops.push(Operation::NetStripPayload);
    }
    if lower.contains("anonymize pcap") || lower.contains("mask netflow") || lower.contains("mask pcap") {
        ops.push(Operation::NetAnonymizeIp {
            ipv4_prefix_bits: 24,
        });
    }
    if lower.contains("dedupe flow") || lower.contains("aggregate flow") || lower.contains("dedupe dns") {
        ops.push(Operation::NetDedupe);
    }
    if lower.contains("extract dns") || lower.contains("dns queries") {
        ops.push(Operation::NetExtractDns);
    }
    if let Some(idx) = lower.find("bpf ") {
        let raw_expr = trimmed[idx + 4..].split(" export").next().unwrap_or("").trim();
        if !raw_expr.is_empty() {
            ops.push(Operation::NetFilterBpf {
                expr: raw_expr.to_owned(),
            });
        }
    }
    if lower.contains("pin image") || lower.contains("pin version") || lower.contains("pin latest") {
        ops.push(Operation::DevopsPinVersions {
            default_tag: "1.0.0".to_owned(),
        });
    }
    if lower.contains("redact devops") || lower.contains("scrub k8s") || lower.contains("scrub terraform") || lower.contains("scrub compose") {
        ops.push(Operation::DevopsRedactSecrets);
    }
    if lower.contains("harden docker") || lower.contains("harden k8s") || lower.contains("harden devops") || lower.contains("non-root") {
        ops.push(Operation::DevopsHarden);
    }
    if lower.contains("extract images") || lower.contains("image bom") || lower.contains("container bom") {
        ops.push(Operation::DevopsExtractImages);
    }
    if lower.contains("validate refs") || lower.contains("break cycle") || lower.contains("topo sort") || lower.contains("topological") {
        ops.push(Operation::DevopsValidateRefs);
    }
    if lower.contains("redact iban") || lower.contains("mask iban") || lower.contains("scrub bank") || lower.contains("redact finance") {
        ops.push(Operation::FinRedactPii);
    }
    if lower.contains("reconcile") || lower.contains("balance ledger") {
        ops.push(Operation::FinReconcile);
    }
    if lower.contains("categorize") || lower.contains("auto-categorize") {
        ops.push(Operation::FinCategorize);
    }
    if lower.contains("dedupe transactions") || lower.contains("dedupe bank") || lower.contains("dedupe statement") {
        ops.push(Operation::FinDedupe);
    }
    if lower.contains("trial balance") || lower.contains("cashflow rollup") {
        ops.push(Operation::FinTrialBalance);
    }
    if lower.contains("split vat") || lower.contains("split tax") {
        ops.push(Operation::FinSplitTax {
            rate_pct: 20.0,
            tax_account: "Expenses:Taxes".to_owned(),
        });
    }
    if lower.contains("dedupe citations") || lower.contains("dedupe bib") || lower.contains("dedupe references") {
        ops.push(Operation::AcadDedupe);
    }
    if lower.contains("normalize citations") || lower.contains("normalize doi") || lower.contains("normalize bib") {
        ops.push(Operation::AcadNormalize);
    }
    if lower.contains("strip drafts") || lower.contains("strip todo") || lower.contains("camera ready") || lower.contains("camera-ready") {
        ops.push(Operation::AcadStripDrafts);
    }
    if lower.contains("double blind") || lower.contains("double-blind") || lower.contains("redact authors") || lower.contains("anonymize authors") {
        ops.push(Operation::AcadRedactAuthors);
    }
    if lower.contains("compact graph") || lower.contains("prune orphans") || lower.contains("compact rdf") {
        ops.push(Operation::AcadCompactGraph);
    }
    if lower.contains("apa style") || lower.contains("format apa") {
        ops.push(Operation::AcadFormatStyle {
            style: "apa".to_owned(),
        });
    } else if lower.contains("ieee style") || lower.contains("format ieee") {
        ops.push(Operation::AcadFormatStyle {
            style: "ieee".to_owned(),
        });
    } else if lower.contains("chicago style") || lower.contains("format chicago") {
        ops.push(Operation::AcadFormatStyle {
            style: "chicago".to_owned(),
        });
    }
    if lower.contains("prune broken cite") || lower.contains("fix broken citation") || lower.contains("strip broken cite") {
        ops.push(Operation::AcadPruneBrokenCites);
    }
    if lower.contains("redact ml pii") || lower.contains("scrub dataset") || lower.contains("redact dataset") || lower.contains("scrub sft") {
        ops.push(Operation::MlRedactPii);
    }
    if lower.contains("dedupe dataset") || lower.contains("dedupe sft") || lower.contains("dedupe examples") || lower.contains("dedupe ml") {
        ops.push(Operation::MlDedupe);
    }
    if lower.contains("sharegpt") {
        ops.push(Operation::MlConvertChatSchema {
            schema: "sharegpt".to_owned(),
        });
    } else if lower.contains("alpaca") {
        ops.push(Operation::MlConvertChatSchema {
            schema: "alpaca".to_owned(),
        });
    } else if lower.contains("dpo schema") || lower.contains("to dpo") {
        ops.push(Operation::MlConvertChatSchema {
            schema: "dpo".to_owned(),
        });
    } else if lower.contains("openai schema") || lower.contains("openai chat") {
        ops.push(Operation::MlConvertChatSchema {
            schema: "openai".to_owned(),
        });
    }
    if lower.contains("strip ml metadata") || lower.contains("strip tensor metadata") || lower.contains("strip gguf metadata") {
        ops.push(Operation::MlStripMetadata);
    }
    if lower.contains("quantize 4bit") || lower.contains("quantize 4-bit") || lower.contains("q4 estimate") {
        ops.push(Operation::MlQuantizeEstimate { bits: 4 });
    } else if lower.contains("quantize 8bit") || lower.contains("quantize 8-bit") || lower.contains("q8 estimate") {
        ops.push(Operation::MlQuantizeEstimate { bits: 8 });
    } else if lower.contains("quantize 16bit") || lower.contains("quantize 16-bit") || lower.contains("fp16 estimate") {
        ops.push(Operation::MlQuantizeEstimate { bits: 16 });
    }
    if lower.contains("sanitize nan")
        || lower.contains("fix nan")
        || lower.contains("remove nan")
        || lower.contains("clean nan")
    {
        ops.push(Operation::MlSanitizeNan);
    }
    if lower.contains("truncate tokens") || lower.contains("cap tokens") || lower.contains("max context") {
        let max_tokens = extract_number_with_suffix(&lower, "tok")
            .or_else(|| extract_number_with_suffix(&lower, "tokens"))
            .map_or(2048, |n| (n as usize).max(16));
        ops.push(Operation::MlTruncateTokens { max_tokens });
    }
    if lower.contains("deidentify")
        || lower.contains("de-identify")
        || lower.contains("hipaa")
        || lower.contains("redact phi")
        || lower.contains("scrub phi")
    {
        ops.push(Operation::MedDeidentifyHipaa);
    }
    if lower.contains("abnormal only") || lower.contains("abnormal labs") || lower.contains("abnormal observations") {
        ops.push(Operation::MedFilterObservations {
            code: None,
            abnormal_only: true,
            min_value: None,
            max_value: None,
            query: None,
        });
    }
    if lower.contains("normalize units") || lower.contains("si units") || lower.contains("ucum") {
        ops.push(Operation::MedNormalizeUnits);
    }
    if lower.contains("strip clinical notes") || lower.contains("strip private tags") || lower.contains("strip dicom private") {
        ops.push(Operation::MedStripNotes);
    }
    if lower.contains("flag abnormal") || lower.contains("check reference range") || lower.contains("out of range") {
        ops.push(Operation::MedFlagAbnormal);
    }
    if lower.contains("resample signal") || lower.contains("resample ecg") || lower.contains("resample eeg") {
        let hz = extract_number_with_suffix(&lower, "hz").map_or(250.0, f64::from);
        ops.push(Operation::MedResampleSignal {
            target_hz: hz.clamp(1.0, 10_000.0),
        });
    }
    if lower.contains("strip hidden tile") || lower.contains("strip game layers") || lower.contains("strip hidden game") {
        ops.push(Operation::GameStripHiddenLayers);
    }
    if lower.contains("scale voxels") || lower.contains("downsample voxels") {
        ops.push(Operation::GameScaleVoxels { factor: 0.5 });
    }
    if lower.contains("resample mocap") || lower.contains("resample bvh") {
        let fps = extract_number_with_suffix(&lower, "fps").map_or(30.0, f64::from);
        ops.push(Operation::GameResampleMocap {
            target_fps: fps.clamp(1.0, 240.0),
        });
    }
    if lower.contains("prune unused") || lower.contains("prune dialogue") || lower.contains("prune orphan") {
        ops.push(Operation::GamePruneUnused);
    }
    if lower.contains("quantize palette") || lower.contains("quantize vox") {
        let cols = extract_number_with_suffix(&lower, "colors").map_or(16, |n| (n as usize).clamp(2, 256));
        ops.push(Operation::GameQuantizePalette { max_colors: cols });
    }
    if lower.contains("normalize pbr") || lower.contains("fix mtl") {
        ops.push(Operation::GameNormalizePbr);
    }
    if lower.contains("strip yarn comments") || lower.contains("strip mtl comments") {
        ops.push(Operation::GameStripComments);
    }
    if lower.contains("trim mocap") || lower.contains("trim bvh") || lower.contains("trim animation") {
        let end_frame = extract_number_with_suffix(&lower, "frames")
            .or_else(|| extract_number_with_prefix(&lower, "to "))
            .map(|n| (n as usize).max(1));
        ops.push(Operation::GameTrimMocap {
            start_frame: 0,
            end_frame,
        });
    }
    if lower.contains("sort game") || lower.contains("sort regions") || lower.contains("sort materials") {
        let by = if lower.contains("by size") {
            "size"
        } else if lower.contains("by id") {
            "id"
        } else {
            "name"
        };
        ops.push(Operation::GameSort {
            by: by.to_owned(),
            descending: lower.contains("desc"),
        });
    }
    if lower.contains("anonymize gps") || lower.contains("mask gps") || lower.contains("geofence") {
        ops.push(Operation::TelemAnonymizeGps {
            precision_decimals: 2,
            shift_lat: 0.0,
            shift_lon: 0.0,
        });
    }
    if lower.contains("strip can errors") || lower.contains("strip telemetry errors") || lower.contains("strip error frames") {
        ops.push(Operation::TelemStripErrors);
    }
    if lower.contains("rebase time") || lower.contains("zero timestamps") && (lower.contains("can") || lower.contains("mcap") || lower.contains("telemetry")) {
        ops.push(Operation::TelemRebaseTime { start_sec: 0.0 });
    }
    if lower.contains("resample telemetry") || lower.contains("resample can") || lower.contains("downsample telemetry") {
        let hz = extract_number_with_suffix(&lower, "hz").map_or(10.0, f64::from);
        ops.push(Operation::TelemResample {
            target_hz: hz.clamp(0.1, 1000.0),
        });
    }
    if lower.contains("audit robot") || lower.contains("fix urdf") || lower.contains("repair joints") {
        ops.push(Operation::TelemAuditRobot);
    }
    if lower.contains("clamp altitude") || lower.contains("clamp waypoint") || lower.contains("clamp joint") {
        let alt = extract_number_with_suffix(&lower, "m").map(f64::from);
        ops.push(Operation::TelemClampLimits {
            max_altitude_m: alt.or(Some(120.0)),
            max_speed_mps: None,
            max_effort: None,
        });
    }
    if lower.contains("normalize telemetry units") || lower.contains("normalize dbc") {
        ops.push(Operation::TelemNormalizeUnits);
    }
    if lower.contains("strip telemetry metadata") || lower.contains("strip dbc comments") || lower.contains("strip urdf comments") {
        ops.push(Operation::TelemStripMetadata);
    }
    if lower.contains("sort telemetry") || lower.contains("sort can") || lower.contains("sort waypoints") {
        let by = if lower.contains("by id") {
            "id"
        } else if lower.contains("by name") {
            "name"
        } else {
            "time"
        };
        ops.push(Operation::TelemSort {
            by: by.to_owned(),
            descending: lower.contains("desc") || lower.contains("reverse"),
        });
    }
    if lower.contains("filter can ") || lower.contains("filter topic ") {
        let mut can_ids = Vec::new();
        let mut topics = Vec::new();
        for tok in trimmed.split_whitespace() {
            let clean = tok.trim_matches(|c: char| matches!(c, ',' | ';' | '"' | '\''));
            if (clean.starts_with("0x") || clean.starts_with("0X")) && clean.len() >= 3 {
                can_ids.push(clean.to_owned());
            } else if clean.starts_with('/') && clean.len() >= 2 {
                topics.push(clean.to_owned());
            }
        }
        if !can_ids.is_empty() || !topics.is_empty() {
            ops.push(Operation::TelemFilterIds {
                can_ids,
                topics,
                query: None,
            });
        }
    }
    if let Some(kb) = extract_number_with_suffix(&lower, "kb") {
        ops.push(Operation::TargetSize {
            max_kb: kb.max(1),
            min_quality: 35,
        });
    } else if let Some(mb) = extract_number_with_suffix(&lower, "mb") {
        ops.push(Operation::TargetSize {
            max_kb: mb.saturating_mul(1024).max(1),
            min_quality: 35,
        });
    }

    // 11. Multi-output fan-out detection
    let mut exports = Vec::new();
    let wants_favicon = lower.contains("favicon") || lower.contains("ico");
    let wants_icns = lower.contains("icns") || lower.contains("macos icon");
    let wants_2x = lower.contains("@2x") || lower.contains("retina");
    let wants_thumb = lower.contains("thumb");
    if (wants_favicon || wants_icns || wants_2x || wants_thumb)
        && target_format.is_some()
    {
        let primary = target_format.unwrap_or(Format::Webp);
        exports.push(FanoutTarget {
            ops: Vec::new(),
            export: OutputSpec {
                format: Some(primary),
                filename: Some("{stem}.{ext}".to_owned()),
                subdir: None,
                quality: Some(88),
            },
        });
        if wants_2x {
            exports.push(FanoutTarget {
                ops: vec![Operation::Resize {
                    width: Some(1024),
                    height: None,
                    mode: ResizeMode::Fit,
                }],
                export: OutputSpec {
                    format: Some(primary),
                    filename: Some("{stem}@2x.{ext}".to_owned()),
                    subdir: None,
                    quality: Some(88),
                },
            });
        }
        if wants_thumb {
            exports.push(FanoutTarget {
                ops: vec![Operation::Resize {
                    width: Some(512),
                    height: None,
                    mode: ResizeMode::Fit,
                }],
                export: OutputSpec {
                    format: Some(Format::Png),
                    filename: Some("{stem}-thumb.{ext}".to_owned()),
                    subdir: None,
                    quality: None,
                },
            });
        }
        if wants_favicon && primary != Format::Ico {
            exports.push(FanoutTarget {
                ops: Vec::new(),
                export: OutputSpec {
                    format: Some(Format::Ico),
                    filename: Some("{stem}-favicon.ico".to_owned()),
                    subdir: None,
                    quality: None,
                },
            });
        }
        if wants_icns && primary != Format::Icns {
            exports.push(FanoutTarget {
                ops: Vec::new(),
                export: OutputSpec {
                    format: Some(Format::Icns),
                    filename: Some("{stem}-app.icns".to_owned()),
                    subdir: None,
                    quality: None,
                },
            });
        }
    }

    let primary_export = OutputSpec {
        format: target_format,
        filename: None,
        subdir: None,
        quality: Some(88),
    };

    let rule_name = if trimmed.is_empty() {
        "Compiled Rule".to_owned()
    } else {
        trimmed.chars().take(52).collect()
    };

    let recipe = Recipe {
        name: "Export² Compiled Recipe".to_owned(),
        description: Some(format!("Compiled from prompt: {trimmed}")),
        vars: std::collections::BTreeMap::new(),
        rules: vec![Rule {
            name: rule_name,
            when,
            ops: ops.clone(),
            export: primary_export,
            exports: exports.clone(),
        }],
    };
    let yaml = recipe.to_yaml_string().unwrap_or_default();
    let out_label = target_format.map_or_else(|| "auto".to_owned(), |f| f.to_string().to_uppercase());
    let summary = format!(
        "{} ops -> {}{}",
        ops.len(),
        out_label,
        if exports.len() > 1 {
            format!(" (+{} fan-out outputs)", exports.len() - 1)
        } else {
            String::new()
        }
    );
    CompiledIntent {
        recipe,
        summary,
        yaml,
    }
}

fn has_source_hint(lower: &str, ext: &str) -> bool {
    lower.contains(&format!("all {ext}"))
        || lower.contains(&format!("every {ext}"))
        || lower.contains(&format!("{ext}s "))
        || lower.contains(&format!("from {ext}"))
        || lower.contains(&format!("convert {ext}"))
        || lower.contains(&format!(".{ext}"))
}

#[expect(
    clippy::too_many_lines,
    reason = "single keyword-to-Format lookup table covering all 83 pure-Rust formats"
)]
fn detect_target_format(lower: &str) -> Option<Format> {
    let pairs: &[(&str, Format)] = &[
        ("heic", Format::Heic),
        ("heif", Format::Heic),
        ("avif", Format::Avif),
        ("jxl", Format::Jxl),
        ("jpeg xl", Format::Jxl),
        ("dng", Format::Dng),
        ("jp2", Format::Jp2),
        ("farbfeld", Format::Ff),
        ("pgm", Format::Pgm),
        ("pbm", Format::Pbm),
        ("xbm", Format::Xbm),
        ("xpm", Format::Xpm),
        ("sgi", Format::Sgi),
        ("cur", Format::Cur),
        ("cursor", Format::Cur),
        ("caf", Format::Caf),
        ("flac", Format::Flac),
        ("midi", Format::Midi),
        ("m4a", Format::M4a),
        ("mp3", Format::Mp3),
        ("opus", Format::Opus),
        ("ogg", Format::Ogg),
        ("mp4", Format::Mp4),
        ("mov", Format::Mov),
        ("mkv", Format::Mkv),
        ("webm", Format::Webm),
        ("avi", Format::Avi),
        ("m4v", Format::M4v),
        ("3gp", Format::ThreeGp),
        ("flv", Format::Flv),
        ("mpegts", Format::Ts),
        ("ogv", Format::Ogv),
        ("y4m", Format::Y4m),
        ("mjpeg", Format::Mjpeg),
        ("m3u8", Format::M3u8),
        ("hls", Format::M3u8),
        ("srt", Format::Srt),
        ("subrip", Format::Srt),
        ("webvtt", Format::Vtt),
        ("vtt", Format::Vtt),
        ("ass", Format::Ass),
        ("ssa", Format::Ssa),
        ("sbv", Format::Sbv),
        ("lrc", Format::Lrc),
        ("ttml", Format::Ttml),
        ("scc", Format::Scc),
        ("subjson", Format::SubJson),
        ("woff", Format::Woff),
        ("vue", Format::Vue),
        ("svelte", Format::Svelte),
        ("hpgl", Format::Hpgl),
        ("plotter", Format::Hpgl),
        ("plist", Format::Plist),
        ("xcassets", Format::Xcassets),
        ("xcstrings", Format::Xcstrings),
        ("android-xml", Format::AndroidXml),
        ("strings.xml", Format::AndroidXml),
        ("xliff", Format::Xliff),
        ("gettext", Format::Po),
        ("arb", Format::Arb),
        ("properties", Format::Properties),
        ("dotenv", Format::Dotenv),
        ("ical", Format::Ics),
        ("ics", Format::Ics),
        ("vcard", Format::Vcf),
        ("vcf", Format::Vcf),
        ("xcode", Format::Xcassets),
        ("geojsonl", Format::GeojsonSeq),
        ("geojsonseq", Format::GeojsonSeq),
        ("geojson", Format::Geojson),
        ("topojson", Format::Topojson),
        ("kml", Format::Kml),
        ("kmz", Format::Kmz),
        ("gpx", Format::Gpx),
        ("wkt", Format::Wkt),
        ("ewkt", Format::Wkt),
        ("polyline", Format::Polyline),
        ("shapefile", Format::Shp),
        ("shp", Format::Shp),
        ("fasta", Format::Fasta),
        ("fastq", Format::Fastq),
        ("genbank", Format::Genbank),
        ("gbk", Format::Genbank),
        ("gff3", Format::Gff3),
        ("gff", Format::Gff3),
        ("gtf", Format::Gff3),
        ("bed", Format::Bed),
        ("biovcf", Format::BioVcf),
        ("gvcf", Format::BioVcf),
        ("pdb", Format::Pdb),
        ("mmcif", Format::Mmcif),
        ("cif", Format::Mmcif),
        ("sdf", Format::Sdf),
        ("mol", Format::Sdf),
        ("dxf", Format::Dxf),
        ("gerber", Format::Gerber),
        ("gbr", Format::Gerber),
        ("excellon", Format::Excellon),
        ("drill", Format::Excellon),
        ("drl", Format::Excellon),
        ("kicad_pcb", Format::KicadPcb),
        ("kicad-pcb", Format::KicadPcb),
        ("kicad", Format::KicadPcb),
        ("step", Format::Step),
        ("stp", Format::Step),
        ("iges", Format::Iges),
        ("igs", Format::Iges),
        ("tajima", Format::Dst),
        ("embroidery", Format::Dst),
        ("dst", Format::Dst),
        ("musicxml", Format::MusicXml),
        ("mxl", Format::Mxl),
        ("abc notation", Format::Abc),
        ("abc", Format::Abc),
        ("lilypond", Format::LilyPond),
        ("chordpro", Format::ChordPro),
        ("rtttl", Format::Rtttl),
        ("ringtone", Format::Rtttl),
        ("mml", Format::Mml),
        ("chiptune", Format::Mml),
        ("midcsv", Format::MidCsv),
        ("midicsv", Format::MidCsv),
        ("tar.gz", Format::TarGz),
        ("tgz", Format::TarGz),
        ("tarball", Format::TarGz),
        ("zip", Format::Zip),
        ("tar", Format::Tar),
        ("gzip", Format::Gzip),
        ("cpio", Format::Cpio),
        ("deb", Format::Deb),
        ("debian", Format::Deb),
        ("whl", Format::Whl),
        ("wheel", Format::Whl),
        ("jar", Format::Jar),
        ("eml", Format::Eml),
        ("email", Format::Eml),
        ("mbox", Format::Mbox),
        ("mailbox", Format::Mbox),
        ("har", Format::Har),
        ("warc", Format::Warc),
        ("rss", Format::Rss),
        ("atom", Format::Atom),
        ("jsonfeed", Format::JsonFeed),
        ("opml", Format::Opml),
        ("mhtml", Format::Mhtml),
        ("mht", Format::Mhtml),
        ("syslog", Format::Syslog),
        ("cef", Format::Cef),
        ("leef", Format::Leef),
        ("clf", Format::Clf),
        ("accesslog", Format::Clf),
        ("logfmt", Format::Logfmt),
        ("otlp", Format::Otlp),
        ("ctrace", Format::ChromeTrace),
        ("chrometrace", Format::ChromeTrace),
        ("folded", Format::Folded),
        ("flamegraph", Format::Folded),
        ("prom", Format::Prom),
        ("openmetrics", Format::Prom),
        ("prometheus", Format::Prom),
        ("pem", Format::Pem),
        ("der", Format::Der),
        ("csr", Format::Csr),
        ("jwks", Format::Jwks),
        ("jwk", Format::Jwk),
        ("jwt", Format::Jwt),
        ("sshkey", Format::SshKey),
        ("pgp", Format::Pgp),
        ("sbom", Format::Sbom),
        ("cyclonedx", Format::Sbom),
        ("spdx", Format::Sbom),
        ("pcapng", Format::Pcapng),
        ("pcap", Format::Pcap),
        ("dnszone", Format::DnsZone),
        ("zone", Format::DnsZone),
        ("hosts", Format::Hosts),
        ("netflow", Format::Netflow),
        ("zeek", Format::Zeek),
        ("iptables", Format::Iptables),
        ("haproxy", Format::Haproxy),
        ("nginx", Format::Nginx),
        ("dockerfile", Format::Dockerfile),
        ("docker-compose", Format::Compose),
        ("compose", Format::Compose),
        ("kubernetes", Format::K8s),
        ("k8s", Format::K8s),
        ("terraform", Format::Terraform),
        ("openapi", Format::OpenApi),
        ("swagger", Format::OpenApi),
        ("graphql", Format::Graphql),
        ("protobuf", Format::Protobuf),
        ("proto", Format::Protobuf),
        ("github-actions", Format::GhActions),
        ("gha", Format::GhActions),
        ("helm", Format::Helm),
        ("ofx", Format::Ofx),
        ("qfx", Format::Ofx),
        ("qif", Format::Qif),
        ("mt940", Format::Mt940),
        ("camt053", Format::Camt053),
        ("pain001", Format::Pain001),
        ("sepa", Format::Pain001),
        ("nacha", Format::Nacha),
        ("ach", Format::Nacha),
        ("beancount", Format::Beancount),
        ("ledger", Format::Ledger),
        ("xbrl", Format::Xbrl),
        ("bibtex", Format::Bibtex),
        ("bib", Format::Bibtex),
        ("ris", Format::Ris),
        ("csljson", Format::CslJson),
        ("csl-json", Format::CslJson),
        ("endnote", Format::Endnote),
        ("enw", Format::Endnote),
        ("latex", Format::Latex),
        ("tex", Format::Latex),
        ("orgmode", Format::OrgMode),
        ("org-mode", Format::OrgMode),
        ("org", Format::OrgMode),
        ("turtle", Format::Turtle),
        ("ttl", Format::Turtle),
        ("jsonld", Format::JsonLd),
        ("json-ld", Format::JsonLd),
        ("graphml", Format::Graphml),
        ("gguf", Format::Gguf),
        ("safetensors", Format::Safetensors),
        ("onnx", Format::Onnx),
        ("npy", Format::Npy),
        ("numpy", Format::Npy),
        ("hftok", Format::HfTokenizer),
        ("tokenizer", Format::HfTokenizer),
        ("chatjsonl", Format::ChatJsonl),
        ("sft", Format::ChatJsonl),
        ("modelcard", Format::ModelCard),
        ("mleval", Format::MlEval),
        ("peft", Format::PeftConfig),
        ("lora", Format::PeftConfig),
        ("dicom", Format::Dicom),
        ("dcm", Format::Dicom),
        ("hl7", Format::Hl7),
        ("fhirjson", Format::FhirJson),
        ("fhir", Format::FhirJson),
        ("fhirndjson", Format::FhirNdjson),
        ("ccda", Format::Cda),
        ("cda", Format::Cda),
        ("edf", Format::Edf),
        ("nifti", Format::Nifti),
        ("nii", Format::Nifti),
        ("wfdb", Format::Wfdb),
        ("astm", Format::Astm),
        ("vox", Format::Vox),
        ("magicavoxel", Format::Vox),
        ("bvh", Format::Bvh),
        ("tmx", Format::Tmx),
        ("tiled", Format::Tmx),
        ("ldtk", Format::Ldtk),
        ("aseprite", Format::Aseprite),
        ("bmfont", Format::Bmfont),
        ("fnt", Format::Bmfont),
        ("atlas", Format::Atlas),
        ("mtl", Format::Mtl),
        ("yarn", Format::Yarn),
        ("dbc", Format::Dbc),
        ("canasc", Format::CanAsc),
        ("candump", Format::Candump),
        ("socketcan", Format::Candump),
        ("mcap", Format::Mcap),
        ("urdf", Format::Urdf),
        ("gsdf", Format::GazeboSdf),
        ("gazebo", Format::GazeboSdf),
        ("nmea", Format::Nmea),
        ("influxlp", Format::InfluxLp),
        ("influx", Format::InfluxLp),
        ("waypoints", Format::Waypoints),
        ("mavlink", Format::Waypoints),
        ("glsl", Format::Glsl),
        ("shader", Format::Glsl),
        ("datauri", Format::DataUri),
        ("wav", Format::Wav),
        ("aiff", Format::Aiff),
        ("gcode", Format::Gcode),
        ("g-code", Format::Gcode),
        ("collada", Format::Dae),
        ("dae", Format::Dae),
        ("x3d", Format::X3d),
        ("vrml", Format::Wrl),
        ("wrl", Format::Wrl),
        ("pcd", Format::Pcd),
        ("xyz", Format::Xyz),
        ("exr", Format::Exr),
        ("fits", Format::Fits),
        ("pcx", Format::Pcx),
        ("ase", Format::Ase),
        ("gpl", Format::Gpl),
        ("aco", Format::Aco),
        ("cube", Format::Cube),
        ("smil", Format::Smil),
        ("html", Format::Html),
        ("ansi", Format::Ansi),
        ("ascii", Format::Ascii),
        ("waveform", Format::Svg),
        ("spectrogram", Format::Png),
        ("usdz", Format::Usdz),
        ("ply", Format::Ply),
        ("off", Format::Off),
        ("fbx", Format::Fbx),
        ("mjcf", Format::Mjcf),
        ("scad", Format::Scad),
        ("ktx2", Format::Ktx2),
        ("dds", Format::Dds),
        ("hdr", Format::Hdr),
        ("qoi", Format::Qoi),
        ("bmp", Format::Bmp),
        ("ppm", Format::Ppm),
        ("apng", Format::Apng),
        ("eps", Format::Eps),
        ("tsx", Format::Tsx),
        ("react", Format::Tsx),
        ("vectordrawable", Format::VectorDrawable),
        ("android", Format::VectorDrawable),
        ("swiftui", Format::SwiftUi),
        ("swift", Format::SwiftUi),
        ("tokens", Format::Tokens),
        ("css", Format::Css),
        ("dotlottie", Format::DotLottie),
        ("webp", Format::Webp),
        ("icns", Format::Icns),
        ("favicon", Format::Ico),
        ("ico", Format::Ico),
        ("pdf", Format::Pdf),
        ("markdown", Format::Markdown),
        ("docx", Format::Docx),
        ("pptx", Format::Pptx),
        ("epub", Format::Epub),
        ("rtf", Format::Rtf),
        ("xlsx", Format::Xlsx),
        ("excel", Format::Xlsx),
        ("csv", Format::Csv),
        ("tsv", Format::Tsv),
        ("jsonl", Format::Jsonl),
        ("ndjson", Format::Jsonl),
        ("yaml", Format::Yaml),
        ("toml", Format::Toml),
        ("sql", Format::Sql),
        ("jsondata", Format::JsonData),
        ("xmldata", Format::XmlData),
        ("tiff", Format::Tiff),
        ("tga", Format::Tga),
        ("gif", Format::Gif),
        ("jpeg", Format::Jpeg),
        ("jpg", Format::Jpeg),
        ("stl", Format::Stl),
        ("obj", Format::Obj),
        ("glb", Format::Glb),
        ("extrude", Format::Glb),
        ("3d", Format::Glb),
        ("svg", Format::Svg),
        ("png", Format::Png),
    ];
    for &(kw, fmt) in pairs {
        if lower.contains(&format!("to {kw}"))
            || lower.contains(&format!("as {kw}"))
            || lower.contains(&format!("into {kw}"))
            || lower.contains(&format!("-> {kw}"))
        {
            return Some(fmt);
        }
    }
    for &(kw, fmt) in pairs {
        if lower.contains(kw) && !has_source_hint(lower, kw) {
            return Some(fmt);
        }
    }
    None
}

fn detect_lut_preset(lower: &str) -> Option<&'static str> {
    if lower.contains("kodak") || lower.contains("2383") {
        return Some("kodak-2383");
    }
    if lower.contains("fuji") || lower.contains("velvia") {
        return Some("fuji-velvia");
    }
    if lower.contains("bleach") {
        return Some("bleach-bypass");
    }
    if lower.contains("warm film") || lower.contains("analog") || lower.contains("lut") {
        return Some("warm-film");
    }
    None
}

fn detect_aspect_ratio(lower: &str) -> Option<(u32, u32, u32)> {
    if lower.contains("16:9") || lower.contains("youtube") || lower.contains("widescreen") {
        return Some((16, 9, 1280));
    }
    if lower.contains("9:16") || lower.contains("story") || lower.contains("reel") || lower.contains("tiktok") {
        return Some((9, 16, 720));
    }
    if lower.contains("4:5") || lower.contains("instagram") {
        return Some((4, 5, 1080));
    }
    if lower.contains("1:1") || lower.contains("square") {
        return Some((1, 1, 1024));
    }
    if lower.contains("og ") || lower.contains("open graph") || lower.contains("1200x630") {
        return Some((1200, 630, 1200));
    }
    None
}

fn extract_number_with_suffix(lower: &str, suffix: &str) -> Option<u32> {
    for token in lower.split(|c: char| !(c.is_ascii_alphanumeric())) {
        if let Some(num) = token.strip_suffix(suffix)
            && !num.is_empty()
            && let Ok(val) = num.parse::<u32>()
        {
            return Some(val);
        }
    }
    let words: Vec<&str> = lower.split_whitespace().collect();
    for pair in words.windows(2) {
        if pair[1].trim_matches(|c: char| !c.is_ascii_alphabetic()) == suffix
            && let Ok(val) = pair[0].parse::<u32>()
        {
            return Some(val);
        }
    }
    None
}

fn extract_number_with_prefix(lower: &str, prefix: &str) -> Option<u32> {
    let rest = lower.split_once(prefix)?.1;
    let digits: String = rest
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse::<u32>().ok()
}

fn parse_recolor_phrase(lower: &str) -> Option<(Rgba, Rgba)> {
    let colors: &[(&str, Rgba)] = &[
        ("red", Rgba::rgb(255, 0, 0)),
        ("blue", Rgba::rgb(29, 78, 216)),
        ("cobalt", Rgba::rgb(29, 78, 216)),
        ("green", Rgba::rgb(22, 163, 74)),
        ("emerald", Rgba::rgb(22, 163, 74)),
        ("yellow", Rgba::rgb(234, 179, 8)),
        ("amber", Rgba::rgb(217, 119, 6)),
        ("orange", Rgba::rgb(234, 88, 12)),
        ("purple", Rgba::rgb(124, 58, 237)),
        ("violet", Rgba::rgb(124, 58, 237)),
        ("teal", Rgba::rgb(13, 148, 136)),
        ("black", Rgba::rgb(22, 22, 20)),
        ("white", Rgba::rgb(255, 255, 255)),
    ];
    let mut hits: Vec<(usize, Rgba)> = Vec::new();
    for &(name, rgba) in colors {
        if let Some(pos) = lower.find(name) {
            hits.push((pos, rgba));
        }
    }
    hits.sort_by_key(|(pos, _)| *pos);
    if hits.len() >= 2 && (lower.contains("turn ") || lower.contains("recolor") || lower.contains("swap") || lower.contains("change ")) {
        return Some((hits[0].1, hits[1].1));
    }
    None
}
