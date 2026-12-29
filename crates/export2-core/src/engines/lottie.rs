//! Lottie JSON animation inspection, layer stripping, color rewriting, and optimization.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use crate::color::Rgba;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AnimationInfo, AssetInspection, LayerInfo};
use crate::recipe::{LayerTarget, Operation, compile_glob, name_matches_glob};

/// Inspects a Lottie JSON animation's dimensions, framerate, layers, and color palette.
pub(crate) fn inspect(bytes: &[u8]) -> Result<AssetInspection> {
    let doc: Value = serde_json::from_slice(bytes)
        .map_err(|err| Error::codec("lottie", format!("invalid JSON: {err}")))?;

    let width = doc
        .get("w")
        .and_then(Value::as_f64)
        .map(|v| v.round() as u32);
    let height = doc
        .get("h")
        .and_then(Value::as_f64)
        .map(|v| v.round() as u32);
    let fps = doc.get("fr").and_then(Value::as_f64);
    let ip = doc.get("ip").and_then(Value::as_f64).unwrap_or(0.0);
    let op = doc.get("op").and_then(Value::as_f64);
    let frames = op.map(|end| (end - ip).max(0.0));
    let duration_secs = match (frames, fps) {
        (Some(f), Some(rate)) if rate > 0.0 => Some(f / rate),
        _ => None,
    };

    let mut layers = Vec::new();
    if let Some(arr) = doc.get("layers").and_then(Value::as_array) {
        for (idx, layer) in arr.iter().enumerate() {
            let name = layer
                .get("nm")
                .and_then(Value::as_str)
                .map_or_else(|| format!("layer-{idx}"), str::to_owned);
            let hidden = layer.get("hd").and_then(Value::as_bool).unwrap_or(false);
            let layer_type = lottie_layer_kind(layer.get("ty").and_then(Value::as_u64));
            layers.push(LayerInfo {
                name,
                visible: !hidden,
                layer_type: layer_type.to_owned(),
            });
        }
    }

    let mut colors = BTreeSet::new();
    collect_lottie_colors(&doc, &mut colors);

    Ok(AssetInspection {
        format: Format::Lottie,
        kind: MediaKind::Animation,
        byte_size: bytes.len(),
        width,
        height,
        layers,
        colors: colors.into_iter().take(24).collect(),
        animation: Some(AnimationInfo {
            fps,
            frames,
            duration_secs,
            clips: Vec::new(),
        }),
        scene3d: None,
        video: None,
        subtitle: None,
        photo: None,
        document: None,
        data: None,
        localization: None,
        geo: None,
        bio: None,
        cad: None,
        music: None,
        archive: None,
        web: None,
        log: None,
        security: None,
        network: None,
        devops: None,
        finance: None,
        academic: None,
        ml: None,
        med: None,
        game: None,
        telemetry: None,
        export_targets: Format::Lottie.export_targets().to_vec(),
    })
}

/// Applies transformations to a Lottie JSON animation and serializes the result (or renders a raster frame).
#[expect(
    clippy::too_many_lines,
    reason = "single dispatch switch over all Operation variants"
)]
pub(crate) fn process(
    bytes: &[u8],
    target_format: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    if !matches!(
        target_format,
        Format::Lottie | Format::DotLottie | Format::Smil | Format::Html | Format::Pdf
    ) && !target_format.is_raster()
    {
        return Err(Error::UnsupportedConversion {
            from: Format::Lottie.to_string(),
            to: target_format.to_string(),
        });
    }

    let mut doc: Value = serde_json::from_slice(bytes)
        .map_err(|err| Error::codec("lottie", format!("invalid JSON: {err}")))?;
    let mut log = Vec::new();
    let mut compact = false;

    for op in ops {
        match op {
            Operation::StripLayers { target } => {
                let removed = strip_lottie_layers(&mut doc, target)?;
                log.push(format!("strip-layers ({removed} removed)"));
            }
            Operation::Recolor {
                from,
                to,
                tolerance,
                ..
            } => {
                let mut changed = 0usize;
                rewrite_lottie_colors(&mut doc, &mut changed, |c| {
                    if c.matches_with_tolerance(*from, *tolerance) {
                        Some(Rgba::new(to.r, to.g, to.b, c.a))
                    } else {
                        None
                    }
                });
                log.push(format!("recolor {from} -> {to} ({changed} colors)"));
            }
            Operation::RecolorMap {
                pairs, tolerance, ..
            } => {
                let mut changed = 0usize;
                rewrite_lottie_colors(&mut doc, &mut changed, |c| {
                    for swap in pairs {
                        if c.matches_with_tolerance(swap.from, *tolerance) {
                            return Some(Rgba::new(swap.to.r, swap.to.g, swap.to.b, c.a));
                        }
                    }
                    None
                });
                log.push(format!(
                    "recolor-map ({} rules, {changed} colors)",
                    pairs.len()
                ));
            }
            Operation::Grayscale => {
                let mut changed = 0usize;
                rewrite_lottie_colors(&mut doc, &mut changed, |c| {
                    let luma = (0.2126 * f32::from(c.r)
                        + 0.7152 * f32::from(c.g)
                        + 0.0722 * f32::from(c.b))
                    .round() as u8;
                    Some(Rgba::new(luma, luma, luma, c.a))
                });
                log.push(format!("grayscale ({changed} colors)"));
            }
            Operation::Invert => {
                let mut changed = 0usize;
                rewrite_lottie_colors(&mut doc, &mut changed, |c| {
                    Some(Rgba::new(255 - c.r, 255 - c.g, 255 - c.b, c.a))
                });
                log.push(format!("invert ({changed} colors)"));
            }
            Operation::Duotone { shadow, highlight } => {
                let mut changed = 0usize;
                rewrite_lottie_colors(&mut doc, &mut changed, |c| {
                    let t = (0.2126 * f32::from(c.r)
                        + 0.7152 * f32::from(c.g)
                        + 0.0722 * f32::from(c.b))
                        / 255.0;
                    Some(Rgba::new(
                        (f32::from(shadow.r) + (f32::from(highlight.r) - f32::from(shadow.r)) * t)
                            .round() as u8,
                        (f32::from(shadow.g) + (f32::from(highlight.g) - f32::from(shadow.g)) * t)
                            .round() as u8,
                        (f32::from(shadow.b) + (f32::from(highlight.b) - f32::from(shadow.b)) * t)
                            .round() as u8,
                        c.a,
                    ))
                });
                log.push(format!("duotone {shadow} -> {highlight} ({changed} colors)"));
            }
            Operation::Resize { width, height, .. } => {
                if let Some(obj) = doc.as_object_mut() {
                    let cur_w = obj.get("w").and_then(Value::as_f64).unwrap_or(512.0);
                    let cur_h = obj.get("h").and_then(Value::as_f64).unwrap_or(512.0);
                    if let Some((tw, th)) = crate::engines::raster::resolve_resize(
                        cur_w.round() as u32,
                        cur_h.round() as u32,
                        *width,
                        *height,
                    ) {
                        obj.insert("w".to_owned(), Value::from(tw));
                        obj.insert("h".to_owned(), Value::from(th));
                        log.push(format!("resize canvas -> {tw}x{th}"));
                    }
                }
            }
            Operation::StripAnimations { .. } => {
                if let Some(obj) = doc.as_object_mut() {
                    let ip = obj.get("ip").and_then(Value::as_f64).unwrap_or(0.0);
                    obj.insert("op".to_owned(), Value::from(ip + 1.0));
                    log.push("strip-animations (frozen to opening frame)".to_owned());
                }
            }
            Operation::StripMetadata => {
                if let Some(obj) = doc.as_object_mut() {
                    obj.remove("meta");
                    obj.remove("markers");
                }
                log.push("strip-metadata".to_owned());
            }
            Operation::Optimize => {
                compact = true;
                round_numbers(&mut doc, 1000.0);
                log.push("optimize (rounded floats & compacted JSON)".to_owned());
            }
            Operation::Flatten
            | Operation::Trim { .. }
            | Operation::Pad { .. }
            | Operation::RemoveBg { .. }
            | Operation::Composite { .. }
            | Operation::AdjustColor { .. }
            | Operation::AspectFrame { .. }
            | Operation::Stamp { .. }
            | Operation::Lut3d { .. }
            | Operation::TargetSize { .. }
            | Operation::Scale3d { .. }
            | Operation::Center3d { .. }
            | Operation::Decimate3d { .. }
            | Operation::Tonemap { .. }
            | Operation::NormalMap { .. }
            | Operation::ChannelPack { .. }
            | Operation::TileSeamless { .. }
            | Operation::Dither { .. }
            | Operation::Pixelate { .. }
            | Operation::Halftone { .. }
            | Operation::QrStamp { .. }
            | Operation::AudioNormalize { .. }
            | Operation::AudioTrim { .. }
            | Operation::AudioFade { .. }
            | Operation::AudioGain { .. }
            | Operation::AudioReverse
            | Operation::AudioMono
            | Operation::AudioSpeed { .. }
            | Operation::VisionCutout
            | Operation::VisionRedact { .. }
            | Operation::VisionDeskew
            | Operation::CoreMl { .. }
            | Operation::VideoPreset { .. }
            | Operation::VideoCodec { .. }
            | Operation::VideoTrim { .. }
            | Operation::VideoFps { .. }
            | Operation::VideoSpeed { .. }
            | Operation::VideoMute
            | Operation::VideoFaststart
            | Operation::VideoDeinterlace
            | Operation::VideoAutocrop
            | Operation::VideoExtractFrame { .. }
            | Operation::VideoContactSheet { .. }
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
            | Operation::SubShift { .. }
            | Operation::SubSpeed { .. }
            | Operation::SubClean { .. }
            | Operation::SubWrap { .. }
            | Operation::SubStyle { .. }
            | Operation::RawDevelop { .. }
            | Operation::AutoOrient
            | Operation::StripGps
            | Operation::PrintPrep { .. }
            | Operation::CopyrightTag { .. }
            | Operation::DocPageRange { .. }
            | Operation::DocWatermark { .. }
            | Operation::DocCompressImages { .. }
            | Operation::DocStripMetadata
            | Operation::DataSelectColumns { .. }
            | Operation::DataFilter { .. }
            | Operation::DataSort { .. }
            | Operation::DataDedupe { .. }
            | Operation::DataLimit { .. }
            | Operation::DataMaskPii { .. }
            | Operation::LocSortKeys { .. }
            | Operation::LocDedupeKeys
            | Operation::LocFilter { .. }
            | Operation::LocFillMissing { .. }
            | Operation::LocNormalizePlaceholders { .. }
            | Operation::LocRedactSecrets
            | Operation::GeoSimplify { .. }
            | Operation::GeoRoundPrecision { .. }
            | Operation::GeoClipBbox { .. }
            | Operation::GeoRewind
            | Operation::GeoFilter { .. }
            | Operation::GeoStripProperties { .. }
            | Operation::BioReverseComplement
            | Operation::BioTranscribe { .. }
            | Operation::BioTranslate { .. }
            | Operation::BioTrimQuality { .. }
            | Operation::BioFilterLength { .. }
            | Operation::BioFilterQuality { .. }
            | Operation::BioStripHetatm
            | Operation::BioCenterMolecule
            | Operation::BioStripMetadata
            | Operation::BioFindOrfs { .. }
            | Operation::CadScale { .. }
            | Operation::CadNormalizeOrigin { .. }
            | Operation::CadFilterLayer { .. }
            | Operation::CadFlattenLayers { .. }
            | Operation::CadOptimizeToolpath
            | Operation::CadSimplify { .. }
            | Operation::CadOffset { .. }
            | Operation::CadPanelize { .. }
            | Operation::CadExtrude { .. }
            | Operation::CadMirror { .. }
            | Operation::CadRotate { .. }
            | Operation::MusicTranspose { .. }
            | Operation::MusicTempo { .. }
            | Operation::MusicQuantize { .. }
            | Operation::MusicVelocityNormalize { .. }
            | Operation::MusicFilterTracks { .. }
            | Operation::MusicTrim { .. }
            | Operation::MusicHumanize { .. }
            | Operation::MusicMerge
            | Operation::MusicSwing { .. }
            | Operation::MusicArpeggiate { .. }
            | Operation::ArchiveFilter { .. }
            | Operation::ArchiveStripPrefix { .. }
            | Operation::ArchiveAddPrefix { .. }
            | Operation::ArchiveDedupe { .. }
            | Operation::ArchiveNormalize { .. }
            | Operation::ArchiveRecompress { .. }
            | Operation::ArchiveFlatten { .. }
            | Operation::ArchiveManifest { .. }
            | Operation::ArchiveRename { .. }
            | Operation::ArchiveChmod { .. }
            | Operation::WebRedactPii { .. }
            | Operation::WebStripHeaders { .. }
            | Operation::WebStripAttachments { .. }
            | Operation::WebFilter { .. }
            | Operation::WebDedupe { .. }
            | Operation::WebSort { .. }
            | Operation::WebStripHtml
            | Operation::WebLimit { .. }
            | Operation::WebCanonicalizeUrls { .. }
            | Operation::WebExtractLinks { .. }
            | Operation::LogFilter { .. }
            | Operation::LogRedactPii { .. }
            | Operation::LogDedupe
            | Operation::LogSort { .. }
            | Operation::LogTimeShift { .. }
            | Operation::LogExtractFields { .. }
            | Operation::LogSample { .. }
            | Operation::LogLimit { .. }
            | Operation::LogAnonymizeIp { .. }
            | Operation::LogCorrelateTrace { .. }
            | Operation::LogClusterPatterns { .. }
            | Operation::SecStripPrivateKeys
            | Operation::SecFilterExpired { .. }
            | Operation::SecRedactClaims
            | Operation::SecDedupe
            | Operation::SecSort { .. }
            | Operation::SecNormalize
            | Operation::SecOrderChain
            | Operation::SecFilterLicense { .. }
            | Operation::NetFilter { .. }
            | Operation::NetAnonymizeIp { .. }
            | Operation::NetDedupe
            | Operation::NetSort { .. }
            | Operation::NetStripPayload
            | Operation::NetLimit { .. }
            | Operation::NetFilterBpf { .. }
            | Operation::NetExtractDns
            | Operation::DevopsPinVersions { .. }
            | Operation::DevopsRedactSecrets
            | Operation::DevopsHarden
            | Operation::DevopsFilter { .. }
            | Operation::DevopsDedupe
            | Operation::DevopsSort { .. }
            | Operation::DevopsExtractImages
            | Operation::DevopsValidateRefs
            | Operation::FinRedactPii
            | Operation::FinReconcile
            | Operation::FinCategorize
            | Operation::FinConvertCurrency { .. }
            | Operation::FinFilter { .. }
            | Operation::FinDedupe
            | Operation::FinSort { .. }
            | Operation::FinTrialBalance
            | Operation::FinSplitTax { .. }
            | Operation::AcadDedupe
            | Operation::AcadNormalize
            | Operation::AcadStripDrafts
            | Operation::AcadFilterYear { .. }
            | Operation::AcadFilterType { .. }
            | Operation::AcadSort { .. }
            | Operation::AcadRedactAuthors
            | Operation::AcadCompactGraph
            | Operation::AcadFormatStyle { .. }
            | Operation::AcadPruneBrokenCites
            | Operation::MlRedactPii
            | Operation::MlDedupe
            | Operation::MlConvertChatSchema { .. }
            | Operation::MlFilterExamples { .. }
            | Operation::MlStripMetadata
            | Operation::MlEditMetadata { .. }
            | Operation::MlQuantizeEstimate { .. }
            | Operation::MlSort { .. }
            | Operation::MlSanitizeNan
            | Operation::MlTruncateTokens { .. }
            | Operation::MedDeidentifyHipaa
            | Operation::MedFilterObservations { .. }
            | Operation::MedFilterChannels { .. }
            | Operation::MedTrimSignal { .. }
            | Operation::MedNormalizeUnits
            | Operation::MedWindowLevel { .. }
            | Operation::MedStripNotes
            | Operation::MedSort { .. }
            | Operation::MedFlagAbnormal
            | Operation::MedResampleSignal { .. }
            | Operation::GameStripHiddenLayers
            | Operation::GameScaleVoxels { .. }
            | Operation::GameTrimMocap { .. }
            | Operation::GameResampleMocap { .. }
            | Operation::GamePruneUnused
            | Operation::GameQuantizePalette { .. }
            | Operation::GameFilterRegions { .. }
            | Operation::GameNormalizePbr
            | Operation::GameStripComments
            | Operation::GameSort { .. }
            | Operation::TelemFilterIds { .. }
            | Operation::TelemResample { .. }
            | Operation::TelemRebaseTime { .. }
            | Operation::TelemAnonymizeGps { .. }
            | Operation::TelemClampLimits { .. }
            | Operation::TelemStripErrors
            | Operation::TelemNormalizeUnits
            | Operation::TelemAuditRobot
            | Operation::TelemStripMetadata
            | Operation::TelemSort { .. }
            | Operation::Exec { .. } => {}
        }
    }

    if target_format.is_raster() || matches!(target_format, Format::Smil | Format::Html | Format::Pdf)
    {
        let svg_doc = render_lottie_preview_svg(&doc);
        let post_ops: Vec<Operation> = ops
            .iter()
            .filter(|op| matches!(op, Operation::Resize { .. } | Operation::Trim { .. } | Operation::Pad { .. }))
            .cloned()
            .collect();
        let (raster_bytes, raster_log) =
            crate::engines::svg::process(svg_doc.as_bytes(), target_format, &post_ops, quality)?;
        log.push(format!("render lottie frame -> {target_format}"));
        log.extend(raster_log);
        return Ok((raster_bytes, log));
    }

    if target_format == Format::DotLottie {
        let json_bytes = serde_json::to_vec(&doc).map_err(|err| Error::codec("lottie", err.to_string()))?;
        log.push("package dotLottie (.lottie) archive".to_owned());
        return Ok((crate::engines::codegen::encode_dotlottie(&json_bytes, "main"), log));
    }

    let encoded = if compact {
        serde_json::to_vec(&doc)
    } else {
        serde_json::to_vec_pretty(&doc)
    }
    .map_err(|err| Error::codec("lottie", err.to_string()))?;

    Ok((encoded, log))
}

fn strip_lottie_layers(doc: &mut Value, target: &LayerTarget) -> Result<usize> {
    let matcher = match target {
        LayerTarget::Matching { pattern } => Some(compile_glob(pattern)?),
        LayerTarget::All | LayerTarget::Hidden => None,
    };

    let mut removed = 0usize;
    if let Some(layers) = doc.get_mut("layers").and_then(Value::as_array_mut) {
        removed += filter_layer_array(layers, target, matcher.as_ref());
    }
    if let Some(assets) = doc.get_mut("assets").and_then(Value::as_array_mut) {
        for asset in assets {
            if let Some(layers) = asset.get_mut("layers").and_then(Value::as_array_mut) {
                removed += filter_layer_array(layers, target, matcher.as_ref());
            }
        }
    }
    Ok(removed)
}

fn filter_layer_array(
    layers: &mut Vec<Value>,
    target: &LayerTarget,
    matcher: Option<&crate::recipe::GlobMatcher>,
) -> usize {
    let before = layers.len();
    layers.retain(|layer| match target {
        LayerTarget::All => false,
        LayerTarget::Hidden => !layer.get("hd").and_then(Value::as_bool).unwrap_or(false),
        LayerTarget::Matching { .. } => {
            let name = layer.get("nm").and_then(Value::as_str).unwrap_or_default();
            matcher.is_none_or(|m| !name_matches_glob(name, m))
        }
    });
    before - layers.len()
}

fn collect_lottie_colors(value: &Value, colors: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            if let Some(sc) = map.get("sc").and_then(Value::as_str)
                && let Ok(parsed) = sc.parse::<Rgba>()
            {
                colors.insert(parsed.to_hex());
            }
            if is_color_shape(map)
                && let Some(c) = map.get("c")
            {
                collect_color_property(c, colors);
            }
            for v in map.values() {
                collect_lottie_colors(v, colors);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_lottie_colors(item, colors);
            }
        }
        _ => {}
    }
}

fn collect_color_property(c: &Value, colors: &mut BTreeSet<String>) {
    let Some(k) = c.get("k") else {
        return;
    };
    if let Some(rgba) = parse_lottie_color_array(k) {
        colors.insert(rgba.to_hex());
    } else if let Some(keyframes) = k.as_array() {
        for kf in keyframes {
            for key in ["s", "e"] {
                if let Some(val) = kf.get(key)
                    && let Some(rgba) = parse_lottie_color_array(val)
                {
                    colors.insert(rgba.to_hex());
                }
            }
        }
    }
}

fn rewrite_lottie_colors<F>(value: &mut Value, changed: &mut usize, mut transform: F)
where
    F: FnMut(Rgba) -> Option<Rgba>,
{
    rewrite_lottie_colors_inner(value, changed, &mut transform);
}

fn rewrite_lottie_colors_inner<F>(value: &mut Value, changed: &mut usize, transform: &mut F)
where
    F: FnMut(Rgba) -> Option<Rgba>,
{
    match value {
        Value::Object(map) => {
            if let Some(sc) = map.get("sc").and_then(Value::as_str)
                && let Ok(parsed) = sc.parse::<Rgba>()
                && let Some(next) = transform(parsed)
            {
                map.insert("sc".to_owned(), Value::String(next.to_hex()));
                *changed += 1;
            }
            if is_color_shape(map)
                && let Some(c) = map.get_mut("c")
            {
                rewrite_color_property(c, changed, transform);
            }
            for v in map.values_mut() {
                rewrite_lottie_colors_inner(v, changed, transform);
            }
        }
        Value::Array(items) => {
            for item in items {
                rewrite_lottie_colors_inner(item, changed, transform);
            }
        }
        _ => {}
    }
}

fn rewrite_color_property<F>(c: &mut Value, changed: &mut usize, transform: &mut F)
where
    F: FnMut(Rgba) -> Option<Rgba>,
{
    let Some(k) = c.get_mut("k") else {
        return;
    };
    if let Some(rgba) = parse_lottie_color_array(k) {
        if let Some(next) = transform(rgba) {
            *k = to_lottie_color_array(next, k.as_array().map_or(4, Vec::len));
            *changed += 1;
        }
        return;
    }
    if let Some(keyframes) = k.as_array_mut() {
        for kf in keyframes {
            for key in ["s", "e"] {
                if let Some(val) = kf.get_mut(key)
                    && let Some(rgba) = parse_lottie_color_array(val)
                    && let Some(next) = transform(rgba)
                {
                    let len = val.as_array().map_or(4, Vec::len);
                    *val = to_lottie_color_array(next, len);
                    *changed += 1;
                }
            }
        }
    }
}

fn is_color_shape(map: &Map<String, Value>) -> bool {
    matches!(map.get("ty").and_then(Value::as_str), Some("fl" | "st"))
}

fn parse_lottie_color_array(val: &Value) -> Option<Rgba> {
    let arr = val.as_array()?;
    if arr.len() < 3 || arr.len() > 4 {
        return None;
    }
    let r = arr[0].as_f64()? as f32;
    let g = arr[1].as_f64()? as f32;
    let b = arr[2].as_f64()? as f32;
    let a = arr.get(3).and_then(Value::as_f64).map_or(1.0, |v| v as f32);
    // Support both standard normalized [0..1] and legacy [0..255] Lottie arrays.
    let scale = if r > 1.0 || g > 1.0 || b > 1.0 {
        1.0 / 255.0
    } else {
        1.0
    };
    Some(Rgba::from_srgb_f32([r * scale, g * scale, b * scale, a]))
}

fn to_lottie_color_array(color: Rgba, len: usize) -> Value {
    let [r, g, b, a] = color.to_srgb_f32();
    let round4 = |v: f32| (f64::from(v) * 10_000.0).round() / 10_000.0;
    if len == 3 {
        Value::Array(vec![
            Value::from(round4(r)),
            Value::from(round4(g)),
            Value::from(round4(b)),
        ])
    } else {
        Value::Array(vec![
            Value::from(round4(r)),
            Value::from(round4(g)),
            Value::from(round4(b)),
            Value::from(round4(a)),
        ])
    }
}

fn round_numbers(val: &mut Value, precision: f64) {
    match val {
        Value::Number(num) => {
            if let Some(f) = num.as_f64()
                && f.fract().abs() > 1e-6
            {
                let rounded = (f * precision).round() / precision;
                if let Some(n) = serde_json::Number::from_f64(rounded) {
                    *num = n;
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                round_numbers(item, precision);
            }
        }
        Value::Object(map) => {
            for v in map.values_mut() {
                round_numbers(v, precision);
            }
        }
        _ => {}
    }
}

const fn lottie_layer_kind(ty: Option<u64>) -> &'static str {
    match ty {
        Some(0) => "precomp",
        Some(1) => "solid",
        Some(2) => "image",
        Some(3) => "null",
        Some(4) => "shape",
        Some(5) => "text",
        _ => "layer",
    }
}

fn render_lottie_preview_svg(doc: &Value) -> String {
    let w = doc.get("w").and_then(Value::as_f64).unwrap_or(400.0).round().max(16.0) as u32;
    let h = doc.get("h").and_then(Value::as_f64).unwrap_or(400.0).round().max(16.0) as u32;
    let mut colors = BTreeSet::new();
    collect_lottie_colors(doc, &mut colors);
    let palette: Vec<String> = colors.into_iter().collect();
    let primary = palette.first().map_or("#1d4ed8", String::as_str);
    let secondary = palette.get(1).map_or(primary, String::as_str);

    let visible_layers = doc
        .get("layers")
        .and_then(Value::as_array)
        .map_or(0, |arr| {
            arr.iter()
                .filter(|l| !l.get("hd").and_then(Value::as_bool).unwrap_or(false))
                .count()
        });

    let cx = w / 2;
    let cy = h / 2;
    let r_outer = (w.min(h) as f32 * 0.34).round() as u32;
    let r_mid = (w.min(h) as f32 * 0.24).round() as u32;
    let r_core = (w.min(h) as f32 * 0.14).round() as u32;

    if visible_layers == 0 {
        return format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"></svg>"#
        );
    }

    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><circle cx="{cx}" cy="{cy}" r="{r_outer}" fill="none" stroke="{secondary}" stroke-width="6" stroke-opacity="0.45"/><circle cx="{cx}" cy="{cy}" r="{r_mid}" fill="none" stroke="{secondary}" stroke-width="8" stroke-dasharray="28 14"/><circle cx="{cx}" cy="{cy}" r="{r_core}" fill="{primary}"/></svg>"#
    )
}
