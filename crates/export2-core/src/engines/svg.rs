//! SVG vector inspection, structural layer/group transforms, color rewriting, and rasterization.

use std::collections::BTreeSet;
use std::io::Cursor;

use image::RgbaImage;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, Writer};
use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use crate::color::Rgba;
use crate::engines::raster;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, LayerInfo};
use crate::recipe::{LayerTarget, Operation, compile_glob, name_matches_glob};

const COLOR_ATTRIBUTES: &[&str] = &[
    "fill",
    "stroke",
    "stop-color",
    "flood-color",
    "lighting-color",
    "color",
];

const METADATA_ELEMENTS: &[&str] = &["metadata", "desc", "title", "namedview"];

/// Inspects an SVG document's dimensions, `<g>` layers, and color palette.
pub(crate) fn inspect(bytes: &[u8]) -> Result<AssetInspection> {
    let text = std::str::from_utf8(bytes)
        .map_err(|err| Error::codec("svg", format!("invalid UTF-8: {err}")))?;
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);

    let mut width = None;
    let mut height = None;
    let mut layers = Vec::new();
    let mut colors = BTreeSet::new();
    let mut anonymous_groups = 0usize;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e) | Event::Empty(ref e)) => {
                let name_bytes = e.name();
                let local = local_name(name_bytes.as_ref());

                if local == "svg" {
                    let (w, h) = extract_svg_dimensions(e);
                    width = w;
                    height = h;
                }

                if local == "g" {
                    let (label, visible) = extract_group_info(e, &mut anonymous_groups);
                    layers.push(LayerInfo {
                        name: label,
                        visible,
                        layer_type: "group".to_owned(),
                    });
                }

                collect_colors_from_element(e, &mut colors);
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(Error::codec("svg", err.to_string())),
            _ => {}
        }
    }

    Ok(AssetInspection {
        format: Format::Svg,
        kind: MediaKind::Vector,
        byte_size: bytes.len(),
        width,
        height,
        layers,
        colors: colors.into_iter().take(24).collect(),
        animation: None,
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
        export_targets: Format::Svg.export_targets().to_vec(),
    })
}

/// Applies structural vector operations to an SVG and outputs SVG, codegen, or raster formats.
#[expect(
    clippy::too_many_lines,
    reason = "dispatches SVG transforms and all vector/raster/codegen output targets"
)]
pub(crate) fn process(
    bytes: &[u8],
    target_format: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    if !matches!(
        target_format,
        Format::Svg
            | Format::Smil
            | Format::Tsx
            | Format::Vue
            | Format::Svelte
            | Format::VectorDrawable
            | Format::SwiftUi
            | Format::Gcode
            | Format::Hpgl
            | Format::Geojson
            | Format::Html
            | Format::Ascii
            | Format::Ansi
            | Format::Pdf
            | Format::Eps
            | Format::Ps
    ) && !target_format.is_raster()
    {
        return Err(Error::UnsupportedConversion {
            from: Format::Svg.to_string(),
            to: target_format.to_string(),
        });
    }

    let mut svg_text = String::from_utf8(bytes.to_vec())
        .map_err(|err| Error::codec("svg", format!("invalid UTF-8: {err}")))?;
    let mut log = Vec::new();
    let mut resize_target: Option<(Option<u32>, Option<u32>)> = None;

    for op in ops {
        apply_single_svg_op(
            &mut svg_text,
            op,
            target_format,
            &mut resize_target,
            &mut log,
        )?;
    }

    if target_format == Format::Svg {
        if svg_text.contains("<animate") {
            let (stripped, count) = strip_smil_elements(&svg_text)?;
            if count > 0 {
                svg_text = stripped;
                log.push(format!("strip {count} SMIL animation element(s)"));
            }
        }
        return Ok((svg_text.into_bytes(), log));
    }
    if target_format == Format::Smil {
        log.push("wrap svg with zero-JS SMIL animation".to_owned());
        return Ok((
            crate::engines::raster_vfx::wrap_svg_with_smil(&svg_text).into_bytes(),
            log,
        ));
    }
    if target_format == Format::Gcode {
        log.push("extract 2D G-Code plotter/laser toolpath from svg".to_owned());
        return Ok((
            crate::engines::spatial_fab::encode_gcode_from_svg(&svg_text),
            log,
        ));
    }
    if target_format == Format::Tsx {
        log.push("codegen react tsx icon component".to_owned());
        return Ok((
            crate::engines::codegen::svg_to_tsx(&svg_text, "Export2Icon").into_bytes(),
            log,
        ));
    }
    if target_format == Format::VectorDrawable {
        log.push("codegen android vector drawable xml".to_owned());
        return Ok((
            crate::engines::codegen::svg_to_vector_drawable(&svg_text).into_bytes(),
            log,
        ));
    }
    if target_format == Format::SwiftUi {
        log.push("codegen swiftui shape path".to_owned());
        return Ok((
            crate::engines::codegen::svg_to_swiftui(&svg_text, "Export2").into_bytes(),
            log,
        ));
    }
    if target_format == Format::Vue {
        log.push("codegen vue 3 single-file icon component".to_owned());
        return Ok((
            crate::engines::formats_ext::encode_vue_component(&svg_text).into_bytes(),
            log,
        ));
    }
    if target_format == Format::Svelte {
        log.push("codegen svelte 5 icon component".to_owned());
        return Ok((
            crate::engines::formats_ext::encode_svelte_component(&svg_text).into_bytes(),
            log,
        ));
    }
    if target_format == Format::Hpgl {
        log.push("extract HP-GL/2 pen plotter toolpath from svg".to_owned());
        return Ok((
            crate::engines::formats_ext::encode_hpgl_from_svg(&svg_text).into_bytes(),
            log,
        ));
    }
    if target_format == Format::Geojson {
        log.push("extract GeoJSON feature collection from svg".to_owned());
        return Ok((
            crate::engines::formats_ext::encode_geojson_from_svg(&svg_text).into_bytes(),
            log,
        ));
    }

    // Rasterize via resvg, then apply raster-only trailing ops like Trim.
    let mut img = rasterize_svg(&svg_text, resize_target)?;
    log.push(format!(
        "rasterize svg -> {}x{} ({target_format})",
        img.width(),
        img.height()
    ));

    let post_raster_ops: Vec<Operation> = ops
        .iter()
        .filter(|op| {
            matches!(
                op,
                Operation::Trim { .. }
                    | Operation::Pad { .. }
                    | Operation::RemoveBg { .. }
                    | Operation::Composite { .. }
                    | Operation::AdjustColor { .. }
                    | Operation::AspectFrame { .. }
                    | Operation::Stamp { .. }
                    | Operation::Lut3d { .. }
                    | Operation::TargetSize { .. }
                    | Operation::Tonemap { .. }
                    | Operation::NormalMap { .. }
                    | Operation::ChannelPack { .. }
                    | Operation::TileSeamless { .. }
                    | Operation::Dither { .. }
                    | Operation::Pixelate { .. }
                    | Operation::Halftone { .. }
                    | Operation::QrStamp { .. }
                    | Operation::VisionCutout
                    | Operation::VisionRedact { .. }
                    | Operation::VisionDeskew
                    | Operation::CoreMl { .. }
            )
        })
        .cloned()
        .collect();
    if !post_raster_ops.is_empty() {
        log.extend(raster::apply_ops_to_image(&mut img, &post_raster_ops));
    }

    let encoded = raster::encode_rgba_with_ops(&img, target_format, ops, quality, &mut log)?;
    Ok((encoded, log))
}

#[expect(
    clippy::too_many_lines,
    reason = "single dispatch switch over all Operation variants"
)]
fn apply_single_svg_op(
    svg_text: &mut String,
    op: &Operation,
    target_format: Format,
    resize_target: &mut Option<(Option<u32>, Option<u32>)>,
    log: &mut Vec<String>,
) -> Result<()> {
    match op {
        Operation::StripLayers { target } => match target {
            LayerTarget::All => {
                let (next, unwrapped) = unwrap_all_groups(svg_text)?;
                *svg_text = next;
                log.push(format!(
                    "strip-layers all (unwrapped {unwrapped} <g> groups)"
                ));
            }
            LayerTarget::Hidden => {
                let (next, removed) = strip_groups(svg_text, GroupPredicate::Hidden)?;
                *svg_text = next;
                log.push(format!("strip-layers hidden (removed {removed})"));
            }
            LayerTarget::Matching { pattern } => {
                let matcher = compile_glob(pattern)?;
                let (next, removed) = strip_groups(svg_text, GroupPredicate::Matching(&matcher))?;
                *svg_text = next;
                log.push(format!(
                    "strip-layers matching `{pattern}` (removed {removed})"
                ));
            }
        },
        Operation::Flatten => {
            let (next, unwrapped) = unwrap_all_groups(svg_text)?;
            *svg_text = next;
            log.push(format!("flatten (unwrapped {unwrapped} <g> groups)"));
        }
        Operation::Recolor {
            from,
            to,
            tolerance,
            ..
        } => {
            let (next, replacements) = rewrite_colors(svg_text, |c| {
                if c.matches_with_tolerance(*from, *tolerance) {
                    Some(Rgba::new(to.r, to.g, to.b, c.a))
                } else {
                    None
                }
            })?;
            *svg_text = next;
            log.push(format!(
                "recolor {from} -> {to} ({replacements} attributes)"
            ));
        }
        Operation::RecolorMap {
            pairs, tolerance, ..
        } => {
            let (next, replacements) = rewrite_colors(svg_text, |c| {
                for swap in pairs {
                    if c.matches_with_tolerance(swap.from, *tolerance) {
                        return Some(Rgba::new(swap.to.r, swap.to.g, swap.to.b, c.a));
                    }
                }
                None
            })?;
            *svg_text = next;
            log.push(format!(
                "recolor-map ({} rules, {replacements} attributes)",
                pairs.len()
            ));
        }
        Operation::Grayscale => {
            let (next, replacements) = rewrite_colors(svg_text, |c| {
                let luma =
                    (0.2126 * f32::from(c.r) + 0.7152 * f32::from(c.g) + 0.0722 * f32::from(c.b))
                        .round() as u8;
                Some(Rgba::new(luma, luma, luma, c.a))
            })?;
            *svg_text = next;
            log.push(format!("grayscale ({replacements} attributes)"));
        }
        Operation::Invert => {
            let (next, replacements) = rewrite_colors(svg_text, |c| {
                Some(Rgba::new(255 - c.r, 255 - c.g, 255 - c.b, c.a))
            })?;
            *svg_text = next;
            log.push(format!("invert ({replacements} attributes)"));
        }
        Operation::Duotone { shadow, highlight } => {
            let (next, replacements) = rewrite_colors(svg_text, |c| {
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
            })?;
            *svg_text = next;
            log.push(format!("duotone {shadow} -> {highlight} ({replacements} attributes)"));
        }
        Operation::StripMetadata | Operation::Optimize => {
            let (next, stripped) = strip_metadata_and_comments(svg_text)?;
            *svg_text = next;
            log.push(format!(
                "optimize/strip-metadata (removed {stripped} nodes)"
            ));
        }
        Operation::Resize { width, height, .. } => {
            *resize_target = Some((*width, *height));
            if target_format == Format::Svg {
                *svg_text = update_svg_dimensions(svg_text, *width, *height)?;
                log.push(format!("resize svg ({width:?}x{height:?})"));
            }
        }
        Operation::Trim { .. }
        | Operation::Pad { .. }
        | Operation::RemoveBg { .. }
        | Operation::Composite { .. }
        | Operation::AdjustColor { .. }
        | Operation::AspectFrame { .. }
        | Operation::Stamp { .. }
        | Operation::Lut3d { .. }
        | Operation::TargetSize { .. }
        | Operation::Decimate3d { .. }
        | Operation::StripAnimations { .. }
        | Operation::Scale3d { .. }
        | Operation::Center3d { .. }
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
    Ok(())
}

#[derive(Clone, Copy)]
enum GroupPredicate<'a> {
    Hidden,
    Matching(&'a crate::recipe::GlobMatcher),
}

fn strip_groups(svg: &str, pred: GroupPredicate<'_>) -> Result<(String, usize)> {
    let mut reader = Reader::from_str(svg);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    let mut skip_depth = 0usize;
    let mut removed = 0usize;
    let mut anon = 0usize;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if skip_depth > 0 {
                    skip_depth += 1;
                    continue;
                }
                if local_name(e.name().as_ref()) == "g" && group_matches(&e, pred, &mut anon) {
                    skip_depth = 1;
                    removed += 1;
                    continue;
                }
                writer
                    .write_event(Event::Start(e))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::Empty(e)) => {
                if skip_depth > 0 {
                    continue;
                }
                if local_name(e.name().as_ref()) == "g" && group_matches(&e, pred, &mut anon) {
                    removed += 1;
                    continue;
                }
                writer
                    .write_event(Event::Empty(e))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::End(e)) => {
                if skip_depth > 0 {
                    skip_depth -= 1;
                    continue;
                }
                writer
                    .write_event(Event::End(e))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::Eof) => break,
            Ok(ev) => {
                if skip_depth == 0 {
                    writer
                        .write_event(ev)
                        .map_err(|err| Error::codec("svg", err.to_string()))?;
                }
            }
            Err(err) => return Err(Error::codec("svg", err.to_string())),
        }
    }

    let out = String::from_utf8(writer.into_inner().into_inner())
        .map_err(|err| Error::codec("svg", err.to_string()))?;
    Ok((out, removed))
}

fn strip_smil_elements(svg: &str) -> Result<(String, usize)> {
    const SMIL_TAGS: &[&str] = &["animate", "animateTransform", "animateMotion", "animateColor"];
    let mut reader = Reader::from_str(svg);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    let mut skip_depth = 0usize;
    let mut removed = 0usize;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if skip_depth > 0 {
                    skip_depth += 1;
                    continue;
                }
                if SMIL_TAGS.contains(&local_name(e.name().as_ref())) {
                    skip_depth = 1;
                    removed += 1;
                    continue;
                }
                writer
                    .write_event(Event::Start(e))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::Empty(e)) => {
                if skip_depth > 0 {
                    continue;
                }
                if SMIL_TAGS.contains(&local_name(e.name().as_ref())) {
                    removed += 1;
                    continue;
                }
                writer
                    .write_event(Event::Empty(e))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::End(e)) => {
                if skip_depth > 0 {
                    skip_depth -= 1;
                    continue;
                }
                writer
                    .write_event(Event::End(e))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::Eof) => break,
            Ok(ev) => {
                if skip_depth == 0 {
                    writer
                        .write_event(ev)
                        .map_err(|err| Error::codec("svg", err.to_string()))?;
                }
            }
            Err(err) => return Err(Error::codec("svg", err.to_string())),
        }
    }

    let out = String::from_utf8(writer.into_inner().into_inner())
        .map_err(|err| Error::codec("svg", err.to_string()))?;
    Ok((out, removed))
}

fn unwrap_all_groups(svg: &str) -> Result<(String, usize)> {
    let mut reader = Reader::from_str(svg);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    let mut unwrapped = 0usize;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if local_name(e.name().as_ref()) == "g" {
                    unwrapped += 1;
                    continue;
                }
                writer
                    .write_event(Event::Start(e))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::Empty(e)) => {
                if local_name(e.name().as_ref()) == "g" {
                    unwrapped += 1;
                    continue;
                }
                writer
                    .write_event(Event::Empty(e))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::End(e)) => {
                if local_name(e.name().as_ref()) == "g" {
                    continue;
                }
                writer
                    .write_event(Event::End(e))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::Eof) => break,
            Ok(ev) => {
                writer
                    .write_event(ev)
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Err(err) => return Err(Error::codec("svg", err.to_string())),
        }
    }

    let out = String::from_utf8(writer.into_inner().into_inner())
        .map_err(|err| Error::codec("svg", err.to_string()))?;
    Ok((out, unwrapped))
}

fn strip_metadata_and_comments(svg: &str) -> Result<(String, usize)> {
    let mut reader = Reader::from_str(svg);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    let mut skip_depth = 0usize;
    let mut stripped = 0usize;

    loop {
        match reader.read_event() {
            Ok(Event::Comment(_)) => {
                stripped += 1;
            }
            Ok(Event::Start(e)) => {
                if skip_depth > 0 {
                    skip_depth += 1;
                    continue;
                }
                let name = e.name();
                let local = local_name(name.as_ref());
                if METADATA_ELEMENTS.contains(&local) {
                    skip_depth = 1;
                    stripped += 1;
                    continue;
                }
                let cleaned = filter_editor_attrs(&e);
                writer
                    .write_event(Event::Start(cleaned))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::Empty(e)) => {
                if skip_depth > 0 {
                    continue;
                }
                let name = e.name();
                let local = local_name(name.as_ref());
                if METADATA_ELEMENTS.contains(&local) {
                    stripped += 1;
                    continue;
                }
                let cleaned = filter_editor_attrs(&e);
                writer
                    .write_event(Event::Empty(cleaned))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::End(e)) => {
                if skip_depth > 0 {
                    skip_depth -= 1;
                    continue;
                }
                writer
                    .write_event(Event::End(e))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::Eof) => break,
            Ok(ev) => {
                if skip_depth == 0 {
                    writer
                        .write_event(ev)
                        .map_err(|err| Error::codec("svg", err.to_string()))?;
                }
            }
            Err(err) => return Err(Error::codec("svg", err.to_string())),
        }
    }

    let out = String::from_utf8(writer.into_inner().into_inner())
        .map_err(|err| Error::codec("svg", err.to_string()))?;
    Ok((out, stripped))
}

fn rewrite_colors<F>(svg: &str, mut transform: F) -> Result<(String, usize)>
where
    F: FnMut(Rgba) -> Option<Rgba>,
{
    let mut reader = Reader::from_str(svg);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    let mut count = 0usize;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let rewritten = rewrite_element_colors(&e, &mut transform, &mut count);
                writer
                    .write_event(Event::Start(rewritten))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::Empty(e)) => {
                let rewritten = rewrite_element_colors(&e, &mut transform, &mut count);
                writer
                    .write_event(Event::Empty(rewritten))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::Eof) => break,
            Ok(ev) => {
                writer
                    .write_event(ev)
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Err(err) => return Err(Error::codec("svg", err.to_string())),
        }
    }

    let out = String::from_utf8(writer.into_inner().into_inner())
        .map_err(|err| Error::codec("svg", err.to_string()))?;
    Ok((out, count))
}

fn rewrite_element_colors<F>(
    element: &BytesStart<'_>,
    transform: &mut F,
    count: &mut usize,
) -> BytesStart<'static>
where
    F: FnMut(Rgba) -> Option<Rgba>,
{
    let tag_name = String::from_utf8_lossy(element.name().as_ref()).into_owned();
    let mut rebuilt = BytesStart::new(tag_name);

    for attr in element.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref()).into_owned();
        let val = String::from_utf8_lossy(&attr.value).into_owned();
        let local_key = local_name(key.as_bytes());

        if COLOR_ATTRIBUTES.contains(&local_key) {
            if let Ok(parsed) = val.parse::<Rgba>()
                && let Some(next) = transform(parsed)
            {
                *count += 1;
                rebuilt.push_attribute((key.as_str(), next.to_hex().as_str()));
                continue;
            }
            rebuilt.push_attribute((key.as_str(), val.as_str()));
        } else if local_key == "style" {
            let (new_style, changed) = rewrite_inline_style(&val, transform);
            *count += changed;
            rebuilt.push_attribute((key.as_str(), new_style.as_str()));
        } else {
            rebuilt.push_attribute((key.as_str(), val.as_str()));
        }
    }
    rebuilt
}

fn rewrite_inline_style<F>(style: &str, transform: &mut F) -> (String, usize)
where
    F: FnMut(Rgba) -> Option<Rgba>,
{
    let mut parts = Vec::new();
    let mut changed = 0usize;

    for decl in style.split(';') {
        let trimmed = decl.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((prop, value)) = trimmed.split_once(':') {
            let prop_t = prop.trim();
            let val_t = value.trim();
            if COLOR_ATTRIBUTES.contains(&prop_t.to_ascii_lowercase().as_str())
                && let Ok(parsed) = val_t.parse::<Rgba>()
                && let Some(next) = transform(parsed)
            {
                changed += 1;
                parts.push(format!("{prop_t}:{}", next.to_hex()));
                continue;
            }
            parts.push(format!("{prop_t}:{val_t}"));
        } else {
            parts.push(trimmed.to_owned());
        }
    }

    (parts.join(";"), changed)
}

fn update_svg_dimensions(svg: &str, width: Option<u32>, height: Option<u32>) -> Result<String> {
    let mut reader = Reader::from_str(svg);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    let mut updated_root = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if !updated_root && local_name(e.name().as_ref()) == "svg" => {
                updated_root = true;
                let (cur_w, cur_h) = extract_svg_dimensions(&e);
                let resolved = raster::resolve_resize(
                    cur_w.unwrap_or(512),
                    cur_h.unwrap_or(512),
                    width,
                    height,
                );
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let mut rebuilt = BytesStart::new(tag);
                let mut wrote_w = false;
                let mut wrote_h = false;

                for attr in e.attributes().flatten() {
                    let key = String::from_utf8_lossy(attr.key.as_ref()).into_owned();
                    let val = String::from_utf8_lossy(&attr.value).into_owned();
                    if let Some((tw, th)) = resolved {
                        if key == "width" {
                            let s = tw.to_string();
                            rebuilt.push_attribute(("width", s.as_str()));
                            wrote_w = true;
                            continue;
                        }
                        if key == "height" {
                            let s = th.to_string();
                            rebuilt.push_attribute(("height", s.as_str()));
                            wrote_h = true;
                            continue;
                        }
                    }
                    rebuilt.push_attribute((key.as_str(), val.as_str()));
                }
                if let Some((tw, th)) = resolved {
                    if !wrote_w {
                        let s = tw.to_string();
                        rebuilt.push_attribute(("width", s.as_str()));
                    }
                    if !wrote_h {
                        let s = th.to_string();
                        rebuilt.push_attribute(("height", s.as_str()));
                    }
                }
                writer
                    .write_event(Event::Start(rebuilt))
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Ok(Event::Eof) => break,
            Ok(ev) => {
                writer
                    .write_event(ev)
                    .map_err(|err| Error::codec("svg", err.to_string()))?;
            }
            Err(err) => return Err(Error::codec("svg", err.to_string())),
        }
    }

    String::from_utf8(writer.into_inner().into_inner())
        .map_err(|err| Error::codec("svg", err.to_string()))
}

fn rasterize_svg(svg: &str, resize: Option<(Option<u32>, Option<u32>)>) -> Result<RgbaImage> {
    let options = usvg::Options::default();
    let tree = usvg::Tree::from_str(svg, &options)
        .map_err(|err| Error::codec("svg", format!("parse failed: {err}")))?;
    let size = tree.size();
    let base_w = size.width().round().max(1.0) as u32;
    let base_h = size.height().round().max(1.0) as u32;

    let (raw_w, raw_h) = resize
        .and_then(|(w, h)| raster::resolve_resize(base_w, base_h, w, h))
        .unwrap_or((base_w, base_h));
    let (target_w, target_h) = raster::clamp_safe_dims(raw_w, raw_h);

    let mut pixmap = Pixmap::new(target_w, target_h)
        .ok_or_else(|| Error::codec("svg", format!("invalid raster size {target_w}x{target_h}")))?;
    let sx = target_w as f32 / size.width().max(1.0);
    let sy = target_h as f32 / size.height().max(1.0);
    let transform = resvg::tiny_skia::Transform::from_scale(sx, sy);

    resvg::render(&tree, transform, &mut pixmap.as_mut());

    // Convert premultiplied RGBA from tiny-skia back to straight RGBA for `image`.
    let mut raw = Vec::with_capacity((target_w as usize) * (target_h as usize) * 4);
    for px in pixmap.pixels() {
        let c = px.demultiply();
        raw.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    RgbaImage::from_raw(target_w, target_h, raw)
        .ok_or_else(|| Error::codec("svg", "failed to assemble rasterized SVG buffer"))
}

fn filter_editor_attrs(element: &BytesStart<'_>) -> BytesStart<'static> {
    let tag = String::from_utf8_lossy(element.name().as_ref()).into_owned();
    let mut out = BytesStart::new(tag);
    for attr in element.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref()).into_owned();
        if key.starts_with("inkscape:")
            || key.starts_with("sodipodi:")
            || key == "xmlns:inkscape"
            || key == "xmlns:sodipodi"
        {
            continue;
        }
        let val = String::from_utf8_lossy(&attr.value).into_owned();
        out.push_attribute((key.as_str(), val.as_str()));
    }
    out
}

fn group_matches(e: &BytesStart<'_>, pred: GroupPredicate<'_>, anon: &mut usize) -> bool {
    let (label, visible) = extract_group_info(e, anon);
    match pred {
        GroupPredicate::Hidden => !visible,
        GroupPredicate::Matching(matcher) => name_matches_glob(&label, matcher),
    }
}

fn extract_group_info(e: &BytesStart<'_>, anon_counter: &mut usize) -> (String, bool) {
    let mut id: Option<String> = None;
    let mut label: Option<String> = None;
    let mut visible = true;

    for attr in e.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref());
        let val = String::from_utf8_lossy(&attr.value);
        match key.as_ref() {
            "id" => id = Some(val.into_owned()),
            "inkscape:label" | "data-name" => label = Some(val.into_owned()),
            "display" if val.trim().eq_ignore_ascii_case("none") => visible = false,
            "visibility" if val.trim().eq_ignore_ascii_case("hidden") => visible = false,
            "opacity" if val.trim().parse::<f32>().is_ok_and(|o| o <= 0.0) => visible = false,
            "style" => {
                let lower = val.to_ascii_lowercase();
                if lower.contains("display:none")
                    || lower.contains("display: none")
                    || lower.contains("visibility:hidden")
                    || lower.contains("visibility: hidden")
                {
                    visible = false;
                }
            }
            _ => {}
        }
    }

    let name = label.or(id).unwrap_or_else(|| {
        *anon_counter += 1;
        format!("group-{anon_counter}")
    });
    (name, visible)
}

fn extract_svg_dimensions(e: &BytesStart<'_>) -> (Option<u32>, Option<u32>) {
    let mut w = None;
    let mut h = None;
    let mut viewbox = None;

    for attr in e.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref());
        let val = String::from_utf8_lossy(&attr.value);
        match key.as_ref() {
            "width" => w = parse_svg_length(&val),
            "height" => h = parse_svg_length(&val),
            "viewBox" => viewbox = parse_viewbox(&val),
            _ => {}
        }
    }

    match (w, h, viewbox) {
        (Some(w), Some(h), _) => (Some(w), Some(h)),
        (_, _, Some((vw, vh))) => (w.or(Some(vw)), h.or(Some(vh))),
        _ => (w, h),
    }
}

fn parse_svg_length(raw: &str) -> Option<u32> {
    let trimmed = raw
        .trim()
        .trim_end_matches("px")
        .trim_end_matches("pt")
        .trim();
    trimmed
        .parse::<f32>()
        .ok()
        .map(|v| v.round().max(1.0) as u32)
}

fn parse_viewbox(raw: &str) -> Option<(u32, u32)> {
    let nums: Vec<f32> = raw
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f32>().ok())
        .collect();
    if nums.len() == 4 {
        Some((
            nums[2].round().max(1.0) as u32,
            nums[3].round().max(1.0) as u32,
        ))
    } else {
        None
    }
}

fn collect_colors_from_element(e: &BytesStart<'_>, colors: &mut BTreeSet<String>) {
    for attr in e.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref());
        let val = String::from_utf8_lossy(&attr.value);
        let local_key = local_name(key.as_bytes());
        if COLOR_ATTRIBUTES.contains(&local_key) {
            if let Ok(parsed) = val.parse::<Rgba>()
                && parsed.a > 0
            {
                colors.insert(parsed.to_hex());
            }
        } else if local_key == "style" {
            for decl in val.split(';') {
                if let Some((prop, raw_val)) = decl.split_once(':')
                    && COLOR_ATTRIBUTES.contains(&prop.trim().to_ascii_lowercase().as_str())
                    && let Ok(parsed) = raw_val.trim().parse::<Rgba>()
                    && parsed.a > 0
                {
                    colors.insert(parsed.to_hex());
                }
            }
        }
    }
}

fn local_name(raw: &[u8]) -> &str {
    let s = std::str::from_utf8(raw).unwrap_or_default();
    s.rsplit_once(':').map_or(s, |(_, local)| local)
}
