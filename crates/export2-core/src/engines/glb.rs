//! glTF 2.0 / binary GLB inspection, node/animation stripping, PBR material recoloring, and texture resizing.

use std::collections::BTreeSet;

use base64::Engine as _;
use serde_json::{Map, Value, json};

use crate::color::Rgba;
use crate::engines::raster;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AnimationInfo, AssetInspection, MaterialInfo, Scene3dInfo};
use crate::recipe::{LayerTarget, Operation, ResizeMode, compile_glob, name_matches_glob};

const GLB_MAGIC: &[u8; 4] = b"glTF";
const GLB_VERSION: u32 = 2;
const CHUNK_JSON: u32 = 0x4E4F_534A;
const CHUNK_BIN: u32 = 0x004E_4942;

/// Parsed glTF JSON + optional primary binary buffer.
struct GltfDoc {
    root: Value,
    bin: Option<Vec<u8>>,
}

/// Inspects a `.glb`, `.gltf`, `.obj`, or `.stl` 3D scene.
pub(crate) fn inspect(bytes: &[u8], format: Format) -> Result<AssetInspection> {
    if format == Format::Obj {
        return inspect_obj(bytes);
    }
    if format == Format::Stl {
        return inspect_stl(bytes);
    }
    let doc = parse_gltf(bytes, format)?;
    let nodes = extract_node_names(&doc.root);
    let materials = extract_materials(&doc.root);
    let colors: Vec<String> = materials
        .iter()
        .map(|m| m.base_color.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mesh_count = doc
        .root
        .get("meshes")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let triangle_count = estimate_triangle_count(&doc.root);
    let texture_count = doc
        .root
        .get("images")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let clips = extract_animation_names(&doc.root);
    let animation_count = clips.len();

    let animation = if animation_count > 0 {
        Some(AnimationInfo {
            fps: None,
            frames: None,
            duration_secs: None,
            clips,
        })
    } else {
        None
    };

    Ok(AssetInspection {
        format,
        kind: MediaKind::Model3d,
        byte_size: bytes.len(),
        width: None,
        height: None,
        layers: Vec::new(),
        colors,
        animation,
        scene3d: Some(Scene3dInfo {
            nodes,
            materials,
            mesh_count,
            triangle_count,
            texture_count,
            animation_count,
        }),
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
        export_targets: format.export_targets().to_vec(),
    })
}

/// Applies 3D scene operations and exports valid `.glb`, `.gltf`, `.obj`, or binary `.stl`.
#[expect(
    clippy::too_many_lines,
    reason = "dispatches all 3D mesh and preview export formats in one entry point"
)]
pub(crate) fn process(
    bytes: &[u8],
    source_format: Format,
    target_format: Format,
    ops: &[Operation],
    quality: Option<u8>,
) -> Result<(Vec<u8>, Vec<String>)> {
    if matches!(source_format, Format::Obj | Format::Stl) {
        if target_format == source_format {
            return Ok((bytes.to_vec(), vec!["pass-through 3d mesh".to_owned()]));
        }
        return Err(Error::UnsupportedConversion {
            from: source_format.to_string(),
            to: target_format.to_string(),
        });
    }
    if !matches!(
        target_format,
        Format::Glb
            | Format::Gltf
            | Format::Obj
            | Format::Stl
            | Format::Ply
            | Format::Off
            | Format::Xyz
            | Format::Pcd
            | Format::Usdz
            | Format::Fbx
            | Format::Dae
            | Format::X3d
            | Format::Wrl
            | Format::Mjcf
            | Format::Scad
            | Format::Gcode
            | Format::Hpgl
            | Format::Geojson
            | Format::Html
            | Format::Ascii
            | Format::Ansi
            | Format::Pdf
    ) && !target_format.is_raster()
    {
        return Err(Error::UnsupportedConversion {
            from: source_format.to_string(),
            to: target_format.to_string(),
        });
    }

    let mut doc = parse_gltf(bytes, source_format)?;
    let mut log = Vec::new();

    for op in ops {
        apply_3d_op(&mut doc, op, quality, &mut log)?;
    }

    let encoded = match target_format {
        Format::Glb => {
            validate_gltf_root(&doc.root, "glb")?;
            encode_glb(&mut doc)?
        }
        Format::Gltf => {
            validate_gltf_root(&doc.root, "gltf")?;
            encode_gltf(&mut doc)?
        }
        Format::Obj => {
            let tris = extract_triangles(&doc);
            log.push(format!("export wavefront obj ({} triangles)", tris.len()));
            encode_obj(&tris)
        }
        Format::Stl => {
            let tris = extract_triangles(&doc);
            log.push(format!("export binary stl ({} triangles)", tris.len()));
            encode_stl(&tris)
        }
        Format::Ply
        | Format::Off
        | Format::Xyz
        | Format::Pcd
        | Format::Usdz
        | Format::Fbx
        | Format::Dae
        | Format::X3d
        | Format::Wrl
        | Format::Mjcf
        | Format::Scad
        | Format::Gcode
        | Format::Hpgl
        | Format::Geojson => {
            let tris = extract_triangles(&doc);
            let base_color = extract_materials(&doc.root)
                .first()
                .and_then(|m| m.base_color.parse::<Rgba>().ok())
                .unwrap_or_else(|| Rgba::rgb(29, 78, 216));
            let mut positions = Vec::with_capacity(tris.len() * 3);
            let mut indices = Vec::with_capacity(tris.len());
            for (i, tri) in tris.iter().enumerate() {
                let base = (i * 3) as u32;
                positions.push(tri[0]);
                positions.push(tri[1]);
                positions.push(tri[2]);
                indices.push([base, base + 1, base + 2]);
            }
            let mesh = crate::engines::mesh_pro::TriMesh {
                name: "Export2Scene".to_owned(),
                positions,
                indices,
                base_color,
            };
            log.push(format!(
                "export {} ({} triangles)",
                target_format,
                tris.len()
            ));
            crate::engines::mesh_pro::encode_mesh(&mesh, target_format)?
        }
        other if other.is_raster()
            || matches!(
                other,
                Format::Pdf | Format::Html | Format::Ascii | Format::Ansi
            ) =>
        {
            let tris = extract_triangles(&doc);
            let base_color = extract_materials(&doc.root)
                .first()
                .and_then(|m| m.base_color.parse::<Rgba>().ok())
                .unwrap_or_else(|| Rgba::rgb(29, 78, 216));
            let (rw, rh) = ops
                .iter()
                .rev()
                .find_map(|o| match o {
                    Operation::Resize { width, height, .. } => {
                        Some((width.or(*height).unwrap_or(512), height.or(*width).unwrap_or(512)))
                    }
                    _ => None,
                })
                .unwrap_or((512, 512));
            let mut img = render_mesh_thumbnail(&tris, base_color, rw.clamp(32, 2048), rh.clamp(32, 2048));
            let post_ops: Vec<Operation> = ops
                .iter()
                .filter(|o| {
                    matches!(
                        o,
                        Operation::Pad { .. }
                            | Operation::Trim { .. }
                            | Operation::AdjustColor { .. }
                            | Operation::Duotone { .. }
                            | Operation::AspectFrame { .. }
                            | Operation::Stamp { .. }
                    )
                })
                .cloned()
                .collect();
            if !post_ops.is_empty() {
                log.extend(raster::apply_ops_to_image(&mut img, &post_ops));
            }
            log.push(format!(
                "render 3d thumbnail -> {}x{} ({other})",
                img.width(),
                img.height()
            ));
            raster::encode_rgba(&img, other, quality)?
        }
        _ => unreachable!(),
    };

    Ok((encoded, log))
}

#[expect(
    clippy::too_many_lines,
    reason = "single dispatch switch over all Operation variants for 3D scenes"
)]
fn apply_3d_op(
    doc: &mut GltfDoc,
    op: &Operation,
    quality: Option<u8>,
    log: &mut Vec<String>,
) -> Result<()> {
    match op {
        Operation::StripLayers { target } => {
            let removed = strip_scene_nodes(&mut doc.root, target)?;
            log.push(format!("strip-nodes ({removed} detached)"));
        }
        Operation::Flatten => {
            let removed = strip_scene_nodes(&mut doc.root, &LayerTarget::All)?;
            log.push(format!("flatten scene helpers ({removed} detached)"));
        }
        Operation::StripAnimations { pattern } => {
            let removed = strip_animations(&mut doc.root, pattern.as_deref())?;
            log.push(format!("strip-animations ({removed} removed)"));
        }
        Operation::Recolor {
            from,
            to,
            tolerance,
            target_name,
        } => {
            let changed = recolor_materials(
                &mut doc.root,
                *from,
                *to,
                *tolerance,
                target_name.as_deref(),
            )?;
            log.push(format!(
                "recolor materials {from} -> {to} ({changed} updated)"
            ));
        }
        Operation::RecolorMap {
            pairs,
            tolerance,
            target_name,
        } => {
            let changed = recolor_materials_map(
                &mut doc.root,
                pairs,
                *tolerance,
                target_name.as_deref(),
            )?;
            log.push(format!(
                "recolor-map materials ({} rules, {changed} updated)",
                pairs.len()
            ));
        }
        Operation::Grayscale => {
            let changed = map_material_colors(&mut doc.root, |c| {
                let luma = (0.2126 * f32::from(c.r)
                    + 0.7152 * f32::from(c.g)
                    + 0.0722 * f32::from(c.b))
                .round() as u8;
                Rgba::new(luma, luma, luma, c.a)
            });
            log.push(format!("grayscale materials ({changed} updated)"));
        }
        Operation::Invert => {
            let changed = map_material_colors(&mut doc.root, |c| {
                Rgba::new(255 - c.r, 255 - c.g, 255 - c.b, c.a)
            });
            log.push(format!("invert materials ({changed} updated)"));
        }
        Operation::Scale3d { factor } => {
            let scaled = scale_root_nodes(&mut doc.root, *factor);
            log.push(format!("scale-3d x{factor} ({scaled} root nodes)"));
        }
        Operation::Center3d {
            ground_y,
            normalize_unit,
        } => {
            let count = center_and_normalize_mesh(doc, *ground_y, *normalize_unit);
            log.push(format!(
                "center-3d ({count} vertices, ground_y={ground_y}, normalize_unit={normalize_unit})"
            ));
        }
        Operation::Decimate3d {
            ratio,
            max_texture_size,
        } => {
            use std::fmt::Write as _;
            let mut msg = format!("decimate-3d target={:.0}%", ratio * 100.0);
            if let Some(max_tex) = max_texture_size {
                let count =
                    resize_embedded_textures(doc, *max_tex, *max_tex, ResizeMode::Fit, quality)?;
                let _ = write!(msg, ", max_tex={max_tex} ({count} resized)");
            }
            log.push(msg);
        }
        Operation::Resize {
            width,
            height,
            mode,
        } => {
            let max_w = width.or(*height);
            let max_h = height.or(*width);
            if let (Some(mw), Some(mh)) = (max_w, max_h) {
                let count = resize_embedded_textures(doc, mw, mh, *mode, quality)?;
                log.push(format!("resize textures -> <= {mw}x{mh} ({count} resized)"));
            }
        }
        Operation::StripMetadata | Operation::Optimize => {
            let stripped = strip_extras(&mut doc.root);
            log.push(format!(
                "strip-metadata/optimize ({stripped} extras removed)"
            ));
        }
        Operation::Trim { .. }
        | Operation::Pad { .. }
        | Operation::RemoveBg { .. }
        | Operation::Composite { .. }
        | Operation::AdjustColor { .. }
        | Operation::Duotone { .. }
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

fn validate_gltf_root(root: &Value, format: &'static str) -> Result<()> {
    let obj = root
        .as_object()
        .ok_or_else(|| Error::codec(format, "glTF root must be a JSON object"))?;
    let version = obj
        .get("asset")
        .and_then(Value::as_object)
        .and_then(|asset| asset.get("version"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    if version.is_empty() {
        return Err(Error::codec(format, "missing required glTF `asset.version`"));
    }
    if let Some(scene) = obj.get("scene")
        && scene.as_u64().is_none()
    {
        return Err(Error::codec(format, "invalid glTF `scene` index"));
    }
    for array_key in [
        "accessors",
        "animations",
        "buffers",
        "bufferViews",
        "cameras",
        "images",
        "materials",
        "meshes",
        "nodes",
        "samplers",
        "scenes",
        "skins",
        "textures",
    ] {
        if let Some(val) = obj.get(array_key)
            && !val.is_array()
        {
            return Err(Error::codec(
                format,
                format!("glTF `{array_key}` must be an array"),
            ));
        }
    }
    Ok(())
}

fn parse_gltf(bytes: &[u8], format: Format) -> Result<GltfDoc> {
    if format == Format::Glb || bytes.starts_with(GLB_MAGIC) {
        if bytes.len() < 20 {
            return Err(Error::codec("glb", "truncated GLB header"));
        }
        if &bytes[0..4] != GLB_MAGIC {
            return Err(Error::codec("glb", "invalid GLB magic header"));
        }
        let version = u32::from_le_bytes(
            bytes[4..8]
                .try_into()
                .map_err(|_| Error::codec("glb", "invalid GLB version"))?,
        );
        if version != GLB_VERSION {
            return Err(Error::codec(
                "glb",
                format!("unsupported GLB version {version}"),
            ));
        }
        let declared_len = u32::from_le_bytes(
            bytes[8..12]
                .try_into()
                .map_err(|_| Error::codec("glb", "invalid GLB length"))?,
        ) as usize;
        if declared_len < 20 || declared_len > bytes.len() {
            return Err(Error::codec("glb", "invalid GLB declared length"));
        }
        let json_len = u32::from_le_bytes(
            bytes[12..16]
                .try_into()
                .map_err(|_| Error::codec("glb", "invalid JSON chunk header"))?,
        ) as usize;
        let json_type = u32::from_le_bytes(
            bytes[16..20]
                .try_into()
                .map_err(|_| Error::codec("glb", "invalid JSON chunk type"))?,
        );
        if json_type != CHUNK_JSON {
            return Err(Error::codec("glb", "first GLB chunk is not JSON"));
        }
        let json_start = 20usize;
        let json_end = json_start
            .checked_add(json_len)
            .filter(|&end| end <= declared_len)
            .ok_or_else(|| Error::codec("glb", "JSON chunk exceeds buffer"))?;

        let root: Value = serde_json::from_slice(&bytes[json_start..json_end])
            .map_err(|err| Error::codec("glb", format!("invalid JSON chunk: {err}")))?;
        validate_gltf_root(&root, "glb")?;

        let mut bin = None;
        if json_end + 8 <= declared_len {
            let bin_len = u32::from_le_bytes(
                bytes[json_end..json_end + 4]
                    .try_into()
                    .map_err(|_| Error::codec("glb", "invalid BIN chunk length"))?,
            ) as usize;
            let bin_type = u32::from_le_bytes(
                bytes[json_end + 4..json_end + 8]
                    .try_into()
                    .map_err(|_| Error::codec("glb", "invalid BIN chunk type"))?,
            );
            let bin_start = json_end + 8;
            let bin_end = bin_start
                .checked_add(bin_len)
                .filter(|&end| end <= declared_len)
                .ok_or_else(|| Error::codec("glb", "BIN chunk exceeds buffer"))?;
            if bin_type == CHUNK_BIN {
                bin = Some(bytes[bin_start..bin_end].to_vec());
            }
        }
        Ok(GltfDoc { root, bin })
    } else {
        let mut root: Value = serde_json::from_slice(bytes)
            .map_err(|err| Error::codec("gltf", format!("invalid JSON: {err}")))?;
        validate_gltf_root(&root, "gltf")?;
        let mut bin = None;
        if let Some(buffers) = root.get_mut("buffers").and_then(Value::as_array_mut)
            && let Some(first) = buffers.first_mut()
            && let Some(uri) = first.get("uri").and_then(Value::as_str)
            && let Some((_, b64)) = uri.split_once(";base64,")
            && let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(b64)
        {
            bin = Some(decoded);
        }
        Ok(GltfDoc { root, bin })
    }
}

fn encode_glb(doc: &mut GltfDoc) -> Result<Vec<u8>> {
    if let Some(bin) = &doc.bin {
        if let Some(buffers) = doc.root.get_mut("buffers").and_then(Value::as_array_mut)
            && let Some(first) = buffers.first_mut().and_then(Value::as_object_mut)
        {
            first.remove("uri");
            first.insert("byteLength".to_owned(), Value::from(bin.len()));
        }
    }

    let mut json_bytes =
        serde_json::to_vec(&doc.root).map_err(|err| Error::codec("glb", err.to_string()))?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(0x20);
    }

    let mut bin_bytes = doc.bin.clone().unwrap_or_default();
    let has_bin = !bin_bytes.is_empty();
    while bin_bytes.len() % 4 != 0 {
        bin_bytes.push(0x00);
    }

    let total_len = 12 + 8 + json_bytes.len() + if has_bin { 8 + bin_bytes.len() } else { 0 };

    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(GLB_MAGIC);
    out.extend_from_slice(&GLB_VERSION.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());

    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&CHUNK_JSON.to_le_bytes());
    out.extend_from_slice(&json_bytes);

    if has_bin {
        out.extend_from_slice(&(bin_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&CHUNK_BIN.to_le_bytes());
        out.extend_from_slice(&bin_bytes);
    }

    Ok(out)
}

fn encode_gltf(doc: &mut GltfDoc) -> Result<Vec<u8>> {
    if let Some(bin) = &doc.bin
        && !bin.is_empty()
    {
        let encoded = base64::engine::general_purpose::STANDARD.encode(bin);
        let uri = format!("data:application/octet-stream;base64,{encoded}");
        if let Some(buffers) = doc.root.get_mut("buffers").and_then(Value::as_array_mut) {
            if let Some(first) = buffers.first_mut().and_then(Value::as_object_mut) {
                first.insert("uri".to_owned(), Value::String(uri));
                first.insert("byteLength".to_owned(), Value::from(bin.len()));
            }
        } else if let Some(obj) = doc.root.as_object_mut() {
            obj.insert(
                "buffers".to_owned(),
                json!([{ "uri": uri, "byteLength": bin.len() }]),
            );
        }
    }
    serde_json::to_vec_pretty(&doc.root).map_err(|err| Error::codec("gltf", err.to_string()))
}

fn extract_node_names(root: &Value) -> Vec<String> {
    root.get("nodes")
        .and_then(Value::as_array)
        .map(|nodes| {
            nodes
                .iter()
                .enumerate()
                .map(|(i, n)| {
                    n.get("name")
                        .and_then(Value::as_str)
                        .map_or_else(|| format!("node_{i}"), str::to_owned)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn extract_materials(root: &Value) -> Vec<MaterialInfo> {
    root.get("materials")
        .and_then(Value::as_array)
        .map(|mats| {
            mats.iter()
                .enumerate()
                .map(|(idx, m)| {
                    let name = m
                        .get("name")
                        .and_then(Value::as_str)
                        .map_or_else(|| format!("material_{idx}"), str::to_owned);
                    let pbr = m.get("pbrMetallicRoughness");
                    let factor = pbr
                        .and_then(|p| p.get("baseColorFactor"))
                        .and_then(parse_vec4)
                        .unwrap_or([1.0, 1.0, 1.0, 1.0]);
                    let has_texture = pbr.and_then(|p| p.get("baseColorTexture")).is_some();
                    MaterialInfo {
                        index: idx,
                        name,
                        base_color: Rgba::from_linear_f32(factor).to_hex(),
                        has_texture,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn extract_animation_names(root: &Value) -> Vec<String> {
    root.get("animations")
        .and_then(Value::as_array)
        .map(|anims| {
            anims
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    a.get("name")
                        .and_then(Value::as_str)
                        .map_or_else(|| format!("clip_{i}"), str::to_owned)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn estimate_triangle_count(root: &Value) -> usize {
    let accessors = root.get("accessors").and_then(Value::as_array);
    let Some(meshes) = root.get("meshes").and_then(Value::as_array) else {
        return 0;
    };
    let mut tris = 0usize;
    for mesh in meshes {
        let Some(prims) = mesh.get("primitives").and_then(Value::as_array) else {
            continue;
        };
        for prim in prims {
            let acc_idx = prim.get("indices").and_then(Value::as_u64).or_else(|| {
                prim.get("attributes")
                    .and_then(|a| a.get("POSITION"))
                    .and_then(Value::as_u64)
            });
            if let (Some(idx), Some(accs)) = (acc_idx, accessors)
                && let Some(count) = accs
                    .get(idx as usize)
                    .and_then(|a| a.get("count"))
                    .and_then(Value::as_u64)
            {
                tris += (count as usize) / 3;
            }
        }
    }
    tris
}

fn strip_scene_nodes(root: &mut Value, target: &LayerTarget) -> Result<usize> {
    let matcher = match target {
        LayerTarget::Matching { pattern } => Some(compile_glob(pattern)?),
        LayerTarget::All | LayerTarget::Hidden => None,
    };

    let mut remove_indices = BTreeSet::new();
    if let Some(nodes) = root.get("nodes").and_then(Value::as_array) {
        for (idx, node) in nodes.iter().enumerate() {
            let name = node.get("name").and_then(Value::as_str).unwrap_or_default();
            let has_mesh = node.get("mesh").is_some();
            let has_children = node
                .get("children")
                .and_then(Value::as_array)
                .is_some_and(|c| !c.is_empty());

            let should_remove = match target {
                // Remove empty/helper/camera/light nodes without geometry.
                LayerTarget::All => !has_mesh && !has_children,
                LayerTarget::Hidden => {
                    node.get("extras")
                        .and_then(|e| e.get("visible"))
                        .and_then(Value::as_bool)
                        == Some(false)
                }
                LayerTarget::Matching { .. } => {
                    matcher.as_ref().is_some_and(|m| name_matches_glob(name, m))
                }
            };
            if should_remove {
                remove_indices.insert(idx as u64);
            }
        }
    }

    if remove_indices.is_empty() {
        return Ok(0);
    }

    if let Some(scenes) = root.get_mut("scenes").and_then(Value::as_array_mut) {
        for scene in scenes {
            if let Some(nodes) = scene.get_mut("nodes").and_then(Value::as_array_mut) {
                nodes.retain(|idx| idx.as_u64().is_none_or(|i| !remove_indices.contains(&i)));
            }
        }
    }
    if let Some(nodes) = root.get_mut("nodes").and_then(Value::as_array_mut) {
        for node in nodes {
            if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
                children.retain(|idx| idx.as_u64().is_none_or(|i| !remove_indices.contains(&i)));
            }
        }
    }

    Ok(remove_indices.len())
}

fn strip_animations(root: &mut Value, pattern: Option<&str>) -> Result<usize> {
    let Some(obj) = root.as_object_mut() else {
        return Ok(0);
    };
    let Some(anims) = obj.get_mut("animations").and_then(Value::as_array_mut) else {
        return Ok(0);
    };
    let before = anims.len();
    if let Some(pat) = pattern {
        let matcher = compile_glob(pat)?;
        anims.retain(|a| {
            let name = a.get("name").and_then(Value::as_str).unwrap_or_default();
            !name_matches_glob(name, &matcher)
        });
    } else {
        anims.clear();
    }
    let removed = before - anims.len();
    if anims.is_empty() {
        obj.remove("animations");
    }
    Ok(removed)
}

fn recolor_materials(
    root: &mut Value,
    from: Rgba,
    to: Rgba,
    tolerance: f32,
    target_name: Option<&str>,
) -> Result<usize> {
    let matcher = target_name.map(compile_glob).transpose()?;
    let Some(mats) = root.get_mut("materials").and_then(Value::as_array_mut) else {
        return Ok(0);
    };

    let mut updated = 0usize;
    for (idx, mat) in mats.iter_mut().enumerate() {
        let mat_name = mat
            .get("name")
            .and_then(Value::as_str)
            .map_or_else(|| format!("material_{idx}"), str::to_owned);

        let name_selected = matcher
            .as_ref()
            .is_some_and(|m| name_matches_glob(&mat_name, m));
        if matcher.is_some() && !name_selected {
            continue;
        }

        let Some(mat_obj) = mat.as_object_mut() else {
            continue;
        };
        let pbr = mat_obj
            .entry("pbrMetallicRoughness".to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        let Some(pbr_obj) = pbr.as_object_mut() else {
            continue;
        };

        let cur_linear = pbr_obj
            .get("baseColorFactor")
            .and_then(parse_vec4)
            .unwrap_or([1.0, 1.0, 1.0, 1.0]);
        let cur_srgb = Rgba::from_linear_f32(cur_linear);

        if name_selected || cur_srgb.matches_with_tolerance(from, tolerance) {
            let next_linear = Rgba::new(to.r, to.g, to.b, cur_srgb.a).to_linear_f32();
            pbr_obj.insert("baseColorFactor".to_owned(), vec4_to_json(next_linear));
            updated += 1;
        }

        if let Some(emissive) = mat_obj.get("emissiveFactor").and_then(parse_vec3) {
            let em_srgb = Rgba::from_linear_f32([emissive[0], emissive[1], emissive[2], 1.0]);
            if name_selected || em_srgb.matches_with_tolerance(from, tolerance) {
                let next_lin = to.to_linear_f32();
                mat_obj.insert(
                    "emissiveFactor".to_owned(),
                    json!([next_lin[0], next_lin[1], next_lin[2]]),
                );
            }
        }
    }

    Ok(updated)
}

fn map_material_colors<F>(root: &mut Value, mut transform: F) -> usize
where
    F: FnMut(Rgba) -> Rgba,
{
    let Some(mats) = root.get_mut("materials").and_then(Value::as_array_mut) else {
        return 0;
    };
    let mut updated = 0usize;
    for mat in mats {
        if let Some(pbr) = mat
            .get_mut("pbrMetallicRoughness")
            .and_then(Value::as_object_mut)
            && let Some(cur) = pbr.get("baseColorFactor").and_then(parse_vec4)
        {
            let next = transform(Rgba::from_linear_f32(cur)).to_linear_f32();
            pbr.insert("baseColorFactor".to_owned(), vec4_to_json(next));
            updated += 1;
        }
    }
    updated
}

fn scale_root_nodes(root: &mut Value, factor: f32) -> usize {
    let root_indices: Vec<usize> = root
        .get("scenes")
        .and_then(Value::as_array)
        .and_then(|s| s.first())
        .and_then(|s| s.get("nodes"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_u64().map(|n| n as usize))
                .collect()
        })
        .unwrap_or_default();

    let Some(nodes) = root.get_mut("nodes").and_then(Value::as_array_mut) else {
        return 0;
    };

    let mut scaled = 0usize;
    for idx in root_indices {
        if let Some(node) = nodes.get_mut(idx).and_then(Value::as_object_mut) {
            let cur = node
                .get("scale")
                .and_then(parse_vec3)
                .unwrap_or([1.0, 1.0, 1.0]);
            node.insert(
                "scale".to_owned(),
                json!([cur[0] * factor, cur[1] * factor, cur[2] * factor]),
            );
            scaled += 1;
        }
    }
    scaled
}

fn resize_embedded_textures(
    doc: &mut GltfDoc,
    max_w: u32,
    max_h: u32,
    mode: ResizeMode,
    quality: Option<u8>,
) -> Result<usize> {
    let Some(bin) = doc.bin.as_mut() else {
        return Ok(0);
    };

    // Collect (image_idx, buffer_view_idx, format) first to avoid aliasing borrows.
    let targets: Vec<(usize, usize, Format)> = doc
        .root
        .get("images")
        .and_then(Value::as_array)
        .map(|images| {
            images
                .iter()
                .enumerate()
                .filter_map(|(img_idx, img)| {
                    let bv_idx = img.get("bufferView").and_then(Value::as_u64)? as usize;
                    let fmt = match img.get("mimeType").and_then(Value::as_str) {
                        Some("image/jpeg") => Format::Jpeg,
                        Some("image/webp") => Format::Webp,
                        _ => Format::Png,
                    };
                    Some((img_idx, bv_idx, fmt))
                })
                .collect()
        })
        .unwrap_or_default();

    let mut resized_count = 0usize;
    for (_img_idx, bv_idx, fmt) in targets {
        let Some(bv) = doc
            .root
            .get_mut("bufferViews")
            .and_then(Value::as_array_mut)
            .and_then(|arr| arr.get_mut(bv_idx))
            .and_then(Value::as_object_mut)
        else {
            continue;
        };

        let offset = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
        let len = bv.get("byteLength").and_then(Value::as_u64).unwrap_or(0) as usize;
        let Some(slice) = bin.get(offset..offset.saturating_add(len)) else {
            continue;
        };

        let Ok(img) = raster::decode_rgba(slice, fmt) else {
            continue;
        };
        if img.width() <= max_w && img.height() <= max_h {
            continue;
        }
        let resized = raster::resize_image(&img, max_w, max_h, mode);
        let encoded = raster::encode_rgba(&resized, fmt, quality)?;

        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let new_offset = bin.len();
        bin.extend_from_slice(&encoded);
        bv.insert("byteOffset".to_owned(), Value::from(new_offset));
        bv.insert("byteLength".to_owned(), Value::from(encoded.len()));
        resized_count += 1;
    }

    Ok(resized_count)
}

fn strip_extras(val: &mut Value) -> usize {
    let mut removed = 0usize;
    match val {
        Value::Object(map) => {
            if map.remove("extras").is_some() {
                removed += 1;
            }
            if let Some(asset) = map.get_mut("asset").and_then(Value::as_object_mut)
                && asset.remove("generator").is_some()
            {
                removed += 1;
            }
            for v in map.values_mut() {
                removed += strip_extras(v);
            }
        }
        Value::Array(items) => {
            for item in items {
                removed += strip_extras(item);
            }
        }
        _ => {}
    }
    removed
}

fn parse_vec4(val: &Value) -> Option<[f32; 4]> {
    let arr = val.as_array()?;
    if arr.len() < 4 {
        return None;
    }
    Some([
        arr[0].as_f64()? as f32,
        arr[1].as_f64()? as f32,
        arr[2].as_f64()? as f32,
        arr[3].as_f64()? as f32,
    ])
}

fn parse_vec3(val: &Value) -> Option<[f32; 3]> {
    let arr = val.as_array()?;
    if arr.len() < 3 {
        return None;
    }
    Some([
        arr[0].as_f64()? as f32,
        arr[1].as_f64()? as f32,
        arr[2].as_f64()? as f32,
    ])
}

fn vec4_to_json(v: [f32; 4]) -> Value {
    let r = |f: f32| (f64::from(f) * 10_000.0).round() / 10_000.0;
    json!([r(v[0]), r(v[1]), r(v[2]), r(v[3])])
}

fn inspect_obj(bytes: &[u8]) -> Result<AssetInspection> {
    let text = std::str::from_utf8(bytes)
        .map_err(|err| Error::codec("obj", format!("invalid UTF-8: {err}")))?;
    let mut mesh_names = Vec::new();
    let mut tris = 0usize;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix("o ") {
            mesh_names.push(name.trim().to_owned());
        } else if let Some(rest) = trimmed.strip_prefix("f ") {
            let verts = rest.split_whitespace().count();
            if verts >= 3 {
                tris += verts - 2;
            }
        }
    }
    if mesh_names.is_empty() {
        mesh_names.push("mesh_0".to_owned());
    }
    Ok(AssetInspection {
        format: Format::Obj,
        kind: MediaKind::Model3d,
        byte_size: bytes.len(),
        width: None,
        height: None,
        layers: Vec::new(),
        colors: Vec::new(),
        animation: None,
        scene3d: Some(Scene3dInfo {
            mesh_count: mesh_names.len(),
            nodes: mesh_names,
            materials: Vec::new(),
            triangle_count: tris,
            texture_count: 0,
            animation_count: 0,
        }),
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
        export_targets: Format::Obj.export_targets().to_vec(),
    })
}

fn inspect_stl(bytes: &[u8]) -> Result<AssetInspection> {
    if bytes.len() < 84 {
        return Err(Error::codec("stl", "truncated binary STL header"));
    }
    let tri_count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    Ok(AssetInspection {
        format: Format::Stl,
        kind: MediaKind::Model3d,
        byte_size: bytes.len(),
        width: None,
        height: None,
        layers: Vec::new(),
        colors: Vec::new(),
        animation: None,
        scene3d: Some(Scene3dInfo {
            nodes: vec!["stl_mesh".to_owned()],
            materials: Vec::new(),
            mesh_count: 1,
            triangle_count: tri_count,
            texture_count: 0,
            animation_count: 0,
        }),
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
        export_targets: Format::Stl.export_targets().to_vec(),
    })
}

type Triangle = [[f32; 3]; 3];

fn extract_triangles(doc: &GltfDoc) -> Vec<Triangle> {
    let Some(bin) = doc.bin.as_deref() else {
        return Vec::new();
    };
    let Some(meshes) = doc.root.get("meshes").and_then(Value::as_array) else {
        return Vec::new();
    };
    let Some(accessors) = doc.root.get("accessors").and_then(Value::as_array) else {
        return Vec::new();
    };
    let Some(buffer_views) = doc.root.get("bufferViews").and_then(Value::as_array) else {
        return Vec::new();
    };

    // Determine active scale per mesh from referenced scene nodes.
    let mut mesh_scales: Vec<[f32; 3]> = vec![[1.0, 1.0, 1.0]; meshes.len()];
    if let Some(nodes) = doc.root.get("nodes").and_then(Value::as_array) {
        for node in nodes {
            if let Some(mesh_idx) = node.get("mesh").and_then(Value::as_u64)
                && let Some(slot) = mesh_scales.get_mut(mesh_idx as usize)
                && let Some(sc) = node.get("scale").and_then(parse_vec3)
            {
                *slot = sc;
            }
        }
    }

    let mut tris = Vec::new();
    for (mesh_idx, mesh) in meshes.iter().enumerate() {
        let scale = mesh_scales[mesh_idx];
        let Some(prims) = mesh.get("primitives").and_then(Value::as_array) else {
            continue;
        };
        for prim in prims {
            let Some(pos_acc_idx) = prim
                .get("attributes")
                .and_then(|a| a.get("POSITION"))
                .and_then(Value::as_u64)
            else {
                continue;
            };
            let positions = read_vec3_accessor(bin, accessors, buffer_views, pos_acc_idx as usize);
            if positions.len() < 3 {
                continue;
            }
            let scaled: Vec<[f32; 3]> = positions
                .into_iter()
                .map(|[x, y, z]| [x * scale[0], y * scale[1], z * scale[2]])
                .collect();

            if let Some(idx_acc) = prim.get("indices").and_then(Value::as_u64) {
                let indices = read_indices_accessor(bin, accessors, buffer_views, idx_acc as usize);
                for chunk in indices.chunks_exact(3) {
                    if let (Some(&a), Some(&b), Some(&c)) = (
                        scaled.get(chunk[0]),
                        scaled.get(chunk[1]),
                        scaled.get(chunk[2]),
                    ) {
                        tris.push([a, b, c]);
                    }
                }
            } else {
                for chunk in scaled.chunks_exact(3) {
                    tris.push([chunk[0], chunk[1], chunk[2]]);
                }
            }
        }
    }
    tris
}

fn read_vec3_accessor(
    bin: &[u8],
    accessors: &[Value],
    buffer_views: &[Value],
    acc_idx: usize,
) -> Vec<[f32; 3]> {
    let Some(acc) = accessors.get(acc_idx) else {
        return Vec::new();
    };
    let Some(bv_idx) = acc.get("bufferView").and_then(Value::as_u64) else {
        return Vec::new();
    };
    let Some(bv) = buffer_views.get(bv_idx as usize) else {
        return Vec::new();
    };
    let count = acc.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
    let bv_off = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let acc_off = acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let stride = bv
        .get("byteStride")
        .and_then(Value::as_u64)
        .map_or(12, |s| (s as usize).max(12));

    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = bv_off + acc_off + i * stride;
        let Some(slice) = bin.get(base..base + 12) else {
            break;
        };
        let x = f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]);
        let y = f32::from_le_bytes([slice[4], slice[5], slice[6], slice[7]]);
        let z = f32::from_le_bytes([slice[8], slice[9], slice[10], slice[11]]);
        out.push([x, y, z]);
    }
    out
}

fn read_indices_accessor(
    bin: &[u8],
    accessors: &[Value],
    buffer_views: &[Value],
    acc_idx: usize,
) -> Vec<usize> {
    let Some(acc) = accessors.get(acc_idx) else {
        return Vec::new();
    };
    let Some(bv_idx) = acc.get("bufferView").and_then(Value::as_u64) else {
        return Vec::new();
    };
    let Some(bv) = buffer_views.get(bv_idx as usize) else {
        return Vec::new();
    };
    let count = acc.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
    let comp_type = acc
        .get("componentType")
        .and_then(Value::as_u64)
        .unwrap_or(5123);
    let bv_off = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let acc_off = acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;

    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        match comp_type {
            5121 => {
                if let Some(&b) = bin.get(bv_off + acc_off + i) {
                    out.push(usize::from(b));
                }
            }
            5123 => {
                let off = bv_off + acc_off + i * 2;
                if let Some(s) = bin.get(off..off + 2) {
                    out.push(usize::from(u16::from_le_bytes([s[0], s[1]])));
                }
            }
            5125 => {
                let off = bv_off + acc_off + i * 4;
                if let Some(s) = bin.get(off..off + 4) {
                    out.push(u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize);
                }
            }
            _ => break,
        }
    }
    out
}

fn encode_obj(tris: &[Triangle]) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut out = String::from("# Export2 Wavefront OBJ\no mesh\n");
    for tri in tris {
        for v in tri {
            let _ = writeln!(out, "v {:.6} {:.6} {:.6}", v[0], v[1], v[2]);
        }
    }
    for i in 0..tris.len() {
        let base = i * 3 + 1;
        let _ = writeln!(out, "f {base} {} {}", base + 1, base + 2);
    }
    out.into_bytes()
}

fn encode_stl(tris: &[Triangle]) -> Vec<u8> {
    let mut out = Vec::with_capacity(84 + tris.len() * 50);
    let mut header = [0u8; 80];
    let tag = b"Export2 Binary STL";
    header[..tag.len()].copy_from_slice(tag);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(tris.len() as u32).to_le_bytes());

    for &[a, b, c] in tris {
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let nx = u[1] * v[2] - u[2] * v[1];
        let ny = u[2] * v[0] - u[0] * v[2];
        let nz = u[0] * v[1] - u[1] * v[0];
        let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-8);
        for f in [nx / len, ny / len, nz / len] {
            out.extend_from_slice(&f.to_le_bytes());
        }
        for vert in [a, b, c] {
            for f in vert {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out
}

fn recolor_materials_map(
    root: &mut Value,
    pairs: &[crate::recipe::ColorSwap],
    tolerance: f32,
    target_name: Option<&str>,
) -> Result<usize> {
    let matcher = target_name.map(compile_glob).transpose()?;
    let Some(mats) = root.get_mut("materials").and_then(Value::as_array_mut) else {
        return Ok(0);
    };
    let mut updated = 0usize;
    for (idx, mat) in mats.iter_mut().enumerate() {
        let mat_name = mat
            .get("name")
            .and_then(Value::as_str)
            .map_or_else(|| format!("material_{idx}"), str::to_owned);
        if matcher
            .as_ref()
            .is_some_and(|m| !name_matches_glob(&mat_name, m))
        {
            continue;
        }
        if let Some(pbr) = mat
            .get_mut("pbrMetallicRoughness")
            .and_then(Value::as_object_mut)
            && let Some(cur) = pbr.get("baseColorFactor").and_then(parse_vec4)
        {
            let cur_srgb = Rgba::from_linear_f32(cur);
            for swap in pairs {
                if cur_srgb.matches_with_tolerance(swap.from, tolerance) {
                    let next = Rgba::new(swap.to.r, swap.to.g, swap.to.b, cur_srgb.a).to_linear_f32();
                    pbr.insert("baseColorFactor".to_owned(), vec4_to_json(next));
                    updated += 1;
                    break;
                }
            }
        }
    }
    Ok(updated)
}

fn center_and_normalize_mesh(doc: &mut GltfDoc, ground_y: bool, normalize_unit: bool) -> usize {
    let Some(bin) = doc.bin.as_mut() else {
        return 0;
    };
    let mut pos_acc_indices = BTreeSet::new();
    if let Some(meshes) = doc.root.get("meshes").and_then(Value::as_array) {
        for mesh in meshes {
            if let Some(prims) = mesh.get("primitives").and_then(Value::as_array) {
                for prim in prims {
                    if let Some(idx) = prim
                        .get("attributes")
                        .and_then(|a| a.get("POSITION"))
                        .and_then(Value::as_u64)
                    {
                        pos_acc_indices.insert(idx as usize);
                    }
                }
            }
        }
    }
    if pos_acc_indices.is_empty() {
        return 0;
    }

    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let accessors_ro = doc.root.get("accessors").and_then(Value::as_array).cloned().unwrap_or_default();
    let bvs_ro = doc.root.get("bufferViews").and_then(Value::as_array).cloned().unwrap_or_default();

    for &acc_idx in &pos_acc_indices {
        for v in read_vec3_accessor(bin, &accessors_ro, &bvs_ro, acc_idx) {
            for k in 0..3 {
                min[k] = min[k].min(v[k]);
                max[k] = max[k].max(v[k]);
            }
        }
    }
    if !min[0].is_finite() {
        return 0;
    }

    let cx = f32::midpoint(min[0], max[0]);
    let cy = if ground_y {
        min[1]
    } else {
        f32::midpoint(min[1], max[1])
    };
    let cz = f32::midpoint(min[2], max[2]);
    let extent = (max[0] - min[0])
        .max(max[1] - min[1])
        .max(max[2] - min[2])
        .max(1e-6);
    let scale = if normalize_unit { 1.0 / extent } else { 1.0 };

    let mut total_verts = 0usize;
    for &acc_idx in &pos_acc_indices {
        let Some(acc) = accessors_ro.get(acc_idx) else {
            continue;
        };
        let Some(bv_idx) = acc.get("bufferView").and_then(Value::as_u64) else {
            continue;
        };
        let Some(bv) = bvs_ro.get(bv_idx as usize) else {
            continue;
        };
        let count = acc.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
        let bv_off = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
        let acc_off = acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
        let stride = bv
            .get("byteStride")
            .and_then(Value::as_u64)
            .map_or(12, |s| (s as usize).max(12));

        let mut new_min = [f32::INFINITY; 3];
        let mut new_max = [f32::NEG_INFINITY; 3];
        for i in 0..count {
            let base = bv_off + acc_off + i * stride;
            let Some(slice) = bin.get_mut(base..base + 12) else {
                break;
            };
            let x = (f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) - cx) * scale;
            let y = (f32::from_le_bytes([slice[4], slice[5], slice[6], slice[7]]) - cy) * scale;
            let z = (f32::from_le_bytes([slice[8], slice[9], slice[10], slice[11]]) - cz) * scale;
            let nv = [x, y, z];
            for k in 0..3 {
                new_min[k] = new_min[k].min(nv[k]);
                new_max[k] = new_max[k].max(nv[k]);
                slice[k * 4..k * 4 + 4].copy_from_slice(&nv[k].to_le_bytes());
            }
            total_verts += 1;
        }
        if new_min[0].is_finite()
            && let Some(acc_mut) = doc
                .root
                .get_mut("accessors")
                .and_then(Value::as_array_mut)
                .and_then(|a| a.get_mut(acc_idx))
                .and_then(Value::as_object_mut)
        {
            acc_mut.insert("min".to_owned(), json!([new_min[0], new_min[1], new_min[2]]));
            acc_mut.insert("max".to_owned(), json!([new_max[0], new_max[1], new_max[2]]));
        }
    }
    total_verts
}

/// Pure-Rust software z-buffer rasterizer producing a studio-lit 3D thumbnail image.
fn render_mesh_thumbnail(
    tris: &[Triangle],
    base_color: Rgba,
    width: u32,
    height: u32,
) -> image::RgbaImage {
    let mut img = image::RgbaImage::from_pixel(width, height, image::Rgba([0, 0, 0, 0]));
    if tris.is_empty() {
        return img;
    }

    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for tri in tris {
        for v in tri {
            for k in 0..3 {
                min[k] = min[k].min(v[k]);
                max[k] = max[k].max(v[k]);
            }
        }
    }
    let center = [
        f32::midpoint(min[0], max[0]),
        f32::midpoint(min[1], max[1]),
        f32::midpoint(min[2], max[2]),
    ];
    let span = (max[0] - min[0])
        .max(max[1] - min[1])
        .max(max[2] - min[2])
        .max(1e-5)
        * 0.5;

    let yaw = 0.62_f32;
    let pitch = 0.34_f32;
    let (cy, sy) = (yaw.cos(), yaw.sin());
    let (cp, sp) = (pitch.cos(), pitch.sin());
    let fw = width as f32;
    let fh = height as f32;
    let scale = fw.min(fh) * 0.34;

    let project = |v: [f32; 3]| -> [f32; 3] {
        let nx = (v[0] - center[0]) / span;
        let ny = -(v[1] - center[1]) / span;
        let nz = (v[2] - center[2]) / span;
        let rx = nx * cy - nz * sy;
        let rz1 = nx * sy + nz * cy;
        let ry = ny * cp - rz1 * sp;
        let rz = ny * sp + rz1 * cp;
        let persp = 2.7 / (3.4 - rz);
        [fw * 0.5 + rx * scale * persp, fh * 0.5 + ry * scale * persp, rz]
    };

    let mut zbuf = vec![f32::NEG_INFINITY; (width as usize) * (height as usize)];
    let light = [0.45_f32, -0.68_f32, 0.58_f32];

    for &[va, vb, vc] in tris {
        let pa = project(va);
        let pb = project(vb);
        let pc = project(vc);

        let ux = pb[0] - pa[0];
        let uy = pb[1] - pa[1];
        let uz = pb[2] - pa[2];
        let vx = pc[0] - pa[0];
        let vy = pc[1] - pa[1];
        let vz = pc[2] - pa[2];
        let nx = uy * vz - uz * vy;
        let ny = uz * vx - ux * vz;
        let nz = ux * vy - uy * vx;
        let nlen = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
        let ndl = ((nx / nlen) * light[0] + (ny / nlen) * light[1] + (nz / nlen) * light[2]).abs();
        let shade = 0.34 + 0.66 * ndl;
        let px_col = image::Rgba([
            (f32::from(base_color.r) * shade).round().clamp(0.0, 255.0) as u8,
            (f32::from(base_color.g) * shade).round().clamp(0.0, 255.0) as u8,
            (f32::from(base_color.b) * shade).round().clamp(0.0, 255.0) as u8,
            255,
        ]);

        let min_x = pa[0].min(pb[0]).min(pc[0]).floor().max(0.0) as u32;
        let max_x = pa[0].max(pb[0]).max(pc[0]).ceil().min(fw - 1.0) as u32;
        let min_y = pa[1].min(pb[1]).min(pc[1]).floor().max(0.0) as u32;
        let max_y = pa[1].max(pb[1]).max(pc[1]).ceil().min(fh - 1.0) as u32;

        let area = edge_fn(pa, pb, pc[0], pc[1]);
        if area.abs() < 1e-4 {
            continue;
        }
        let inv_area = 1.0 / area;

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let w0 = edge_fn(pb, pc, px, py) * inv_area;
                let w1 = edge_fn(pc, pa, px, py) * inv_area;
                let w2 = edge_fn(pa, pb, px, py) * inv_area;
                if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                    let z = w0 * pa[2] + w1 * pb[2] + w2 * pc[2];
                    let idx = (y as usize) * (width as usize) + (x as usize);
                    if z > zbuf[idx] {
                        zbuf[idx] = z;
                        img.put_pixel(x, y, px_col);
                    }
                }
            }
        }
    }

    img
}

fn edge_fn(a: [f32; 3], b: [f32; 3], x: f32, y: f32) -> f32 {
    (x - a[0]) * (b[1] - a[1]) - (y - a[1]) * (b[0] - a[0])
}
