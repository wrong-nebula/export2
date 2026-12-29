//! Pure-Rust Game Dev, Voxels, Mocap & Level Pipelines engine (`#![forbid(unsafe_code)]`).
//!
//! Supports 9 game development asset formats (`MediaKind::Game`) with zero new dependencies:
//! - **`MagicaVoxel`** (`.vox`): RIFF binary `VOX ` v150 `MAIN`/`SIZE`/`XYZI`/`RGBA` voxel models & isometric preview
//! - **BVH Mocap** (`.bvh`): `BioVision` Hierarchy skeletal rig (`ROOT`/`JOINT`/`End Site`) & motion frame channels
//! - **Tiled Tilemap** (`.tmx`): Tiled XML `<map>` tile layers, hidden layer flags, and `<objectgroup>` entities
//! - **`LDtk` Level** (`.ldtk`): Level Designer Toolkit JSON levels, `intGridCsv`, `gridTiles`, and entity instances
//! - **Aseprite Sprite** (`.aseprite`): Binary 128-byte header (`0xA5E0`), frames (`0xF1FA`), layer (`0x2004`), tag (`0x2018`), and palette (`0x2019`) chunks
//! - **`BMFont`** (`.fnt`): `AngelCode` bitmap font atlas metrics, glyph rects, and kerning pairs
//! - **Texture Atlas** (`.atlas`): Spine / libGDX sprite atlas pages, UV regions, rotation, and packing bounds
//! - **Wavefront PBR Material** (`.mtl`): Material definitions (`Kd`/`Ks`/`Ns`/`d`/`Pr`/`Pm`) and texture slots (`map_Kd`, `map_Bump`, `map_Roughness`, `map_Metallic`)
//! - **Yarn Spinner Dialogue** (`.yarn`): Interactive dialogue nodes (`title:`/`---`/`===`), choices, commands, and `<<jump>>` link graph

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use quick_xml::Reader;
use quick_xml::events::Event;
use serde_json::{Value as JsonValue, json};

use crate::bundle::BundleEntry;
use crate::diff::GameDiff;
use crate::error::{Error, Result};
use crate::format::{Format, MediaKind};
use crate::inspect::{AssetInspection, GameInfo, GameItemPreview};
use crate::recipe::Operation;

const MAX_GAME_ITEMS: usize = 16_384;
const MAX_VOXELS: usize = 32_768;
const MAX_FRAMES: usize = 4_096;

#[derive(Debug, Clone, Default)]
pub(crate) struct GameVoxel {
    pub(crate) x: u8,
    pub(crate) y: u8,
    pub(crate) z: u8,
    pub(crate) color_index: u8,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct GameBone {
    pub(crate) name: String,
    pub(crate) parent: Option<usize>,
    pub(crate) offset: [f64; 3],
    pub(crate) channels: Vec<String>,
    pub(crate) is_end_site: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct GameLayer {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) visible: bool,
    pub(crate) opacity: f64,
    pub(crate) tiles: Vec<u32>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct GameRegion {
    pub(crate) name: String,
    pub(crate) id: u32,
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) xoffset: i32,
    pub(crate) yoffset: i32,
    pub(crate) xadvance: i32,
    pub(crate) rotated: bool,
    pub(crate) index: i32,
    pub(crate) kind: String,
    pub(crate) entity_type: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct GameMaterial {
    pub(crate) name: String,
    pub(crate) ka: Option<[f64; 3]>,
    pub(crate) kd: [f64; 3],
    pub(crate) ks: [f64; 3],
    pub(crate) ke: Option<[f64; 3]>,
    pub(crate) ns: f64,
    pub(crate) ni: Option<f64>,
    pub(crate) illum: Option<u8>,
    pub(crate) opacity: f64,
    pub(crate) roughness: f64,
    pub(crate) metallic: f64,
    pub(crate) maps: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct GameDialogueNode {
    pub(crate) title: String,
    pub(crate) tags: Vec<String>,
    pub(crate) position: Option<String>,
    pub(crate) lines: Vec<String>,
    pub(crate) jumps: Vec<String>,
    pub(crate) choice_count: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct GameDoc {
    pub(crate) game_kind: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) depth: u32,
    pub(crate) tile_width: u32,
    pub(crate) tile_height: u32,
    pub(crate) fps: f64,
    pub(crate) frame_durations_ms: Vec<u16>,
    pub(crate) voxels: Vec<GameVoxel>,
    pub(crate) palette: Vec<[u8; 4]>,
    pub(crate) bones: Vec<GameBone>,
    pub(crate) motion_frames: Vec<Vec<f64>>,
    pub(crate) layers: Vec<GameLayer>,
    pub(crate) regions: Vec<GameRegion>,
    pub(crate) kernings: Vec<(u32, u32, i32)>,
    pub(crate) materials: Vec<GameMaterial>,
    pub(crate) nodes: Vec<GameDialogueNode>,
    pub(crate) tags: Vec<(String, u16, u16)>,
    pub(crate) comments: Vec<String>,
    pub(crate) metadata: BTreeMap<String, String>,
}

impl GameDoc {
    fn new(kind: &str) -> Self {
        Self {
            game_kind: kind.to_owned(),
            width: 0,
            height: 0,
            depth: 0,
            tile_width: 16,
            tile_height: 16,
            fps: 0.0,
            frame_durations_ms: Vec::new(),
            voxels: Vec::new(),
            palette: Vec::new(),
            bones: Vec::new(),
            motion_frames: Vec::new(),
            layers: Vec::new(),
            regions: Vec::new(),
            kernings: Vec::new(),
            materials: Vec::new(),
            nodes: Vec::new(),
            tags: Vec::new(),
            comments: Vec::new(),
            metadata: BTreeMap::new(),
        }
    }

    fn effective_frame_count(&self) -> usize {
        if self.motion_frames.is_empty() {
            self.frame_durations_ms.len()
        } else {
            self.motion_frames.len()
        }
    }
}

fn game_kind_for_format(format: Format) -> &'static str {
    match format {
        Format::Vox => "MagicaVoxel VOX",
        Format::Bvh => "BVH Mocap",
        Format::Tmx => "Tiled TMX",
        Format::Ldtk => "LDtk Level",
        Format::Aseprite => "Aseprite Sprite",
        Format::Bmfont => "BMFont Atlas",
        Format::Atlas => "Texture Atlas",
        Format::Mtl => "Wavefront PBR MTL",
        Format::Yarn => "Yarn Dialogue",
        _ => "Game Asset",
    }
}

pub(crate) fn inspect(format: Format, bytes: &[u8]) -> Result<AssetInspection> {
    let doc = parse_game(format, bytes)?;
    let info = build_game_info(&doc);
    let mut inspection = AssetInspection::new(format, bytes.len());
    inspection.kind = MediaKind::Game;
    inspection.width = Some(960);
    inspection.height = Some(560);
    inspection.game = Some(info);
    inspection.export_targets = format.export_targets().to_vec();
    Ok(inspection)
}

pub(crate) fn process(
    format: Format,
    bytes: &[u8],
    ops: &[Operation],
    target: Format,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut doc = parse_game(format, bytes)?;
    let mut applied = Vec::new();

    for op in ops {
        match op {
            Operation::GameStripHiddenLayers => {
                let removed = apply_strip_hidden_layers(&mut doc);
                applied.push(format!("game-strip-hidden-layers ({removed} hidden layers removed)"));
            }
            Operation::GameScaleVoxels { factor } => {
                let scaled = apply_scale_voxels(&mut doc, *factor);
                applied.push(format!("game-scale-voxels ({factor:.2}x, {scaled} items scaled)"));
            }
            Operation::GameTrimMocap {
                start_frame,
                end_frame,
            } => {
                let remaining = apply_trim_mocap(&mut doc, *start_frame, *end_frame);
                applied.push(format!("game-trim-mocap ({remaining} frames retained)"));
            }
            Operation::GameResampleMocap { target_fps } => {
                let frames = apply_resample_mocap(&mut doc, *target_fps);
                applied.push(format!(
                    "game-resample-mocap ({frames} frames @ {:.1} fps)",
                    target_fps.clamp(1.0, 240.0)
                ));
            }
            Operation::GamePruneUnused => {
                let pruned = apply_prune_unused(&mut doc);
                applied.push(format!("game-prune-unused ({pruned} unused entries removed)"));
            }
            Operation::GameQuantizePalette { max_colors } => {
                let kept = apply_quantize_palette(&mut doc, *max_colors);
                applied.push(format!("game-quantize-palette ({kept} colors)"));
            }
            Operation::GameFilterRegions { query, min_size } => {
                let kept = apply_filter_regions(&mut doc, query.as_deref(), *min_size);
                applied.push(format!("game-filter-regions ({kept} items kept)"));
            }
            Operation::GameNormalizePbr => {
                let norm = apply_normalize_pbr(&mut doc);
                applied.push(format!("game-normalize-pbr ({norm} materials normalized)"));
            }
            Operation::GameStripComments => {
                let removed = apply_strip_comments(&mut doc);
                applied.push(format!("game-strip-comments ({removed} comments/meta stripped)"));
            }
            Operation::GameSort { by, descending } => {
                apply_sort(&mut doc, by, *descending);
                applied.push(format!(
                    "game-sort ({by}, {})",
                    if *descending { "desc" } else { "asc" }
                ));
            }
            _ => {}
        }
    }

    let out = encode_game(&doc, target)?;
    Ok((out, applied))
}

/// Merges multiple game assets (atlases, materials, dialogue graphs, tilemaps, or voxels) into one target format.
pub fn merge_game(inputs: &[(&str, &[u8])], target: Format) -> Result<Vec<u8>> {
    if inputs.is_empty() {
        return Err(Error::codec("game", "merge_game requires at least one input"));
    }
    let mut merged = GameDoc::new(game_kind_for_format(target));

    for (idx, (name, bytes)) in inputs.iter().enumerate() {
        let fmt = Format::detect(Some(std::path::Path::new(name)), bytes)?;
        let doc = parse_game(fmt, bytes)?;
        if idx == 0 {
            merged.width = doc.width;
            merged.height = doc.height;
            merged.depth = doc.depth;
            merged.tile_width = doc.tile_width;
            merged.tile_height = doc.tile_height;
            merged.fps = doc.fps;
            merged.palette = doc.palette;
            merged.bones = doc.bones;
            merged.motion_frames = doc.motion_frames;
            merged.frame_durations_ms = doc.frame_durations_ms;
        } else {
            merged.width = merged.width.max(doc.width);
            merged.height = merged.height.max(doc.height);
            merged.depth = merged.depth.max(doc.depth);
            if merged.palette.is_empty() {
                merged.palette = doc.palette;
            }
            if merged.bones.is_empty() {
                merged.bones = doc.bones;
                merged.motion_frames = doc.motion_frames;
            }
            if merged.frame_durations_ms.is_empty() {
                merged.frame_durations_ms = doc.frame_durations_ms;
            }
        }
        for (k, v) in doc.metadata {
            merged.metadata.entry(k).or_insert(v);
        }
        for v in doc.voxels {
            if merged.voxels.len() < MAX_VOXELS {
                merged.voxels.push(v);
            }
        }
        for l in doc.layers {
            if merged.layers.len() < MAX_GAME_ITEMS {
                merged.layers.push(l);
            }
        }
        for r in doc.regions {
            if merged.regions.len() < MAX_GAME_ITEMS {
                merged.regions.push(r);
            }
        }
        for k in doc.kernings {
            if merged.kernings.len() < MAX_GAME_ITEMS {
                merged.kernings.push(k);
            }
        }
        for m in doc.materials {
            if merged.materials.len() < MAX_GAME_ITEMS {
                merged.materials.push(m);
            }
        }
        for n in doc.nodes {
            if merged.nodes.len() < MAX_GAME_ITEMS {
                merged.nodes.push(n);
            }
        }
        for t in doc.tags {
            if merged.tags.len() < MAX_GAME_ITEMS {
                merged.tags.push(t);
            }
        }
        for c in doc.comments {
            if merged.comments.len() < MAX_GAME_ITEMS {
                merged.comments.push(c);
            }
        }
    }

    // Deduplicate named materials, dialogue nodes, and atlas regions
    let mut seen_mat = BTreeSet::new();
    merged
        .materials
        .retain(|m| seen_mat.insert(m.name.to_ascii_lowercase()));
    let mut seen_node = BTreeSet::new();
    merged
        .nodes
        .retain(|n| seen_node.insert(n.title.to_ascii_lowercase()));
    let mut seen_reg = BTreeSet::new();
    merged
        .regions
        .retain(|r| seen_reg.insert(format!("{}:{}:{}", r.kind, r.name.to_ascii_lowercase(), r.id)));

    encode_game(&merged, target)
}

/// Computes a structural game asset diff between two game files.
pub(crate) fn diff_game(
    before_fmt: Format,
    before_bytes: &[u8],
    after_fmt: Format,
    after_bytes: &[u8],
) -> Option<GameDiff> {
    let doc_a = parse_game(before_fmt, before_bytes).ok()?;
    let doc_b = parse_game(after_fmt, after_bytes).ok()?;
    let info_a = build_game_info(&doc_a);
    let info_b = build_game_info(&doc_b);

    let names_of = |doc: &GameDoc| -> BTreeSet<String> {
        let mut set = BTreeSet::new();
        for l in &doc.layers {
            set.insert(l.name.clone());
        }
        for r in &doc.regions {
            set.insert(r.name.clone());
        }
        for m in &doc.materials {
            set.insert(m.name.clone());
        }
        for n in &doc.nodes {
            set.insert(n.title.clone());
        }
        for b in &doc.bones {
            if !b.is_end_site {
                set.insert(b.name.clone());
            }
        }
        set.remove("");
        set
    };

    let set_a = names_of(&doc_a);
    let set_b = names_of(&doc_b);

    Some(GameDiff {
        layers_delta: (info_b.layer_count as i64) - (info_a.layer_count as i64),
        frames_delta: (info_b.frame_count as i64) - (info_a.frame_count as i64),
        voxels_delta: (info_b.voxel_count as i64) - (info_a.voxel_count as i64),
        regions_delta: (info_b.region_count as i64) - (info_a.region_count as i64),
        issues_delta: (info_b.ref_issues.len() as i64) - (info_a.ref_issues.len() as i64),
        added_items: set_b.difference(&set_a).take(16).cloned().collect(),
        removed_items: set_a.difference(&set_b).take(16).cloned().collect(),
    })
}

/// Explodes a game asset into per-layer CSVs, per-node Yarn files, or per-material MTL files plus `game-audit.json` and `#game-chart` SVG.
pub(crate) fn explode_game(format: Format, bytes: &[u8], stem: &str) -> Result<Vec<BundleEntry>> {
    let doc = parse_game(format, bytes)?;
    let info = build_game_info(&doc);
    let mut entries = Vec::new();

    if !doc.nodes.is_empty() {
        for (idx, node) in doc.nodes.iter().take(16).enumerate() {
            let mut sub = GameDoc::new("Yarn Dialogue");
            sub.nodes.push(node.clone());
            entries.push(BundleEntry {
                path: format!("{stem}_node{:02}_{}.yarn", idx + 1, sanitize_slug(&node.title)),
                bytes: encode_yarn(&sub),
                input_bytes: bytes.len(),
                format: "yarn".to_owned(),
            });
        }
    } else if !doc.materials.is_empty() {
        for (idx, mat) in doc.materials.iter().take(16).enumerate() {
            let mut sub = GameDoc::new("Wavefront PBR MTL");
            sub.materials.push(mat.clone());
            entries.push(BundleEntry {
                path: format!("{stem}_mat{:02}_{}.mtl", idx + 1, sanitize_slug(&mat.name)),
                bytes: encode_mtl(&sub),
                input_bytes: bytes.len(),
                format: "mtl".to_owned(),
            });
        }
    } else if !doc.layers.is_empty() {
        for (idx, layer) in doc.layers.iter().take(16).enumerate() {
            let mut csv = String::new();
            let w = layer.width.max(1) as usize;
            if layer.tiles.is_empty() {
                csv.push_str("layer,visible,width,height\n");
                let _ = writeln!(csv, "{},{},{},{}", csv_cell(&layer.name), layer.visible, layer.width, layer.height);
            } else {
                for row in layer.tiles.chunks(w) {
                    let line: Vec<String> = row.iter().map(u32::to_string).collect();
                    csv.push_str(&line.join(","));
                    csv.push('\n');
                }
            }
            entries.push(BundleEntry {
                path: format!("{stem}_layer{:02}_{}.csv", idx + 1, sanitize_slug(&layer.name)),
                bytes: csv.into_bytes(),
                input_bytes: bytes.len(),
                format: "csv".to_owned(),
            });
        }
    } else {
        entries.push(BundleEntry {
            path: format!("{stem}_data.csv"),
            bytes: encode_csv_report(&doc).into_bytes(),
            input_bytes: bytes.len(),
            format: "csv".to_owned(),
        });
    }

    entries.push(BundleEntry {
        path: format!("{stem}_chart.svg"),
        bytes: render_game_svg(&doc, &info).into_bytes(),
        input_bytes: bytes.len(),
        format: "svg".to_owned(),
    });
    entries.push(BundleEntry {
        path: "game-audit.json".to_owned(),
        bytes: encode_json_report(&doc, &info).into_bytes(),
        input_bytes: bytes.len(),
        format: "jsondata".to_owned(),
    });
    Ok(entries)
}

// ---------------------------------------------------------------------------
// Parsers Across All 9 Game Dev / Voxels / Mocap / Level Formats
// ---------------------------------------------------------------------------

fn parse_game(format: Format, bytes: &[u8]) -> Result<GameDoc> {
    match format {
        Format::Vox => parse_vox(bytes),
        Format::Bvh => parse_bvh(&String::from_utf8_lossy(bytes)),
        Format::Tmx => parse_tmx(&String::from_utf8_lossy(bytes)),
        Format::Ldtk => parse_ldtk(&String::from_utf8_lossy(bytes)),
        Format::Aseprite => parse_aseprite(bytes),
        Format::Bmfont => parse_bmfont(&String::from_utf8_lossy(bytes)),
        Format::Atlas => parse_atlas(&String::from_utf8_lossy(bytes)),
        Format::Mtl => parse_mtl(&String::from_utf8_lossy(bytes)),
        Format::Yarn => parse_yarn(&String::from_utf8_lossy(bytes)),
        _ => Err(Error::codec(
            format.extension(),
            format!("unsupported game source format {format}"),
        )),
    }
}

fn default_vox_palette() -> Vec<[u8; 4]> {
    let mut pal = Vec::with_capacity(256);
    for i in 0..256u32 {
        let r = (((i * 37) + 40) % 240) as u8;
        let g = (((i * 73) + 60) % 240) as u8;
        let b = (((i * 131) + 80) % 240) as u8;
        pal.push([r, g, b, 255]);
    }
    pal[0] = [0, 0, 0, 0];
    pal[1] = [56, 189, 248, 255];
    pal[2] = [52, 211, 153, 255];
    pal[3] = [251, 191, 36, 255];
    pal[4] = [248, 113, 113, 255];
    pal[5] = [167, 139, 250, 255];
    pal[6] = [244, 114, 182, 255];
    pal[7] = [226, 232, 240, 255];
    pal
}

fn parse_vox(bytes: &[u8]) -> Result<GameDoc> {
    if bytes.len() < 20 || &bytes[0..4] != b"VOX " {
        return Err(Error::codec("vox", "invalid MagicaVoxel header (missing 'VOX ' magic)"));
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let mut doc = GameDoc::new("MagicaVoxel VOX");
    doc.metadata.insert("vox.version".to_owned(), version.to_string());
    doc.palette = default_vox_palette();

    let mut pos = 8usize;
    let mut chunks_read = 0usize;
    while pos + 12 <= bytes.len() && chunks_read < MAX_GAME_ITEMS {
        let id = &bytes[pos..pos + 4];
        let content_len = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize;
        let _children_len = u32::from_le_bytes([bytes[pos + 8], bytes[pos + 9], bytes[pos + 10], bytes[pos + 11]]) as usize;
        pos += 12;
        chunks_read += 1;

        if id == b"MAIN" {
            // MAIN has 0 content and children follow immediately
            let Some(next) = pos.checked_add(content_len).filter(|&e| e <= bytes.len()) else {
                break;
            };
            pos = next;
            continue;
        }
        let Some(end) = pos.checked_add(content_len).filter(|&e| e <= bytes.len()) else {
            break;
        };
        let chunk = &bytes[pos..end];
        pos = end;

        match id {
            b"SIZE" if chunk.len() >= 12 => {
                doc.width = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]).clamp(1, 256);
                doc.depth = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]).clamp(1, 256);
                doc.height = u32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]).clamp(1, 256);
            }
            b"XYZI" if chunk.len() >= 4 => {
                let n = (u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) as usize).min(MAX_VOXELS);
                for i in 0..n {
                    let off = 4 + i * 4;
                    if off + 4 > chunk.len() {
                        break;
                    }
                    doc.voxels.push(GameVoxel {
                        x: chunk[off],
                        y: chunk[off + 1],
                        z: chunk[off + 2],
                        color_index: chunk[off + 3],
                    });
                }
            }
            b"RGBA" if chunk.len() >= 1020 => {
                let mut pal = vec![[0u8, 0, 0, 0]];
                for i in 0..255 {
                    let off = i * 4;
                    if off + 4 <= chunk.len() {
                        pal.push([chunk[off], chunk[off + 1], chunk[off + 2], chunk[off + 3]]);
                    }
                }
                doc.palette = pal;
            }
            _ => {}
        }
    }

    if doc.width == 0 && !doc.voxels.is_empty() {
        doc.width = doc.voxels.iter().map(|v| u32::from(v.x) + 1).max().unwrap_or(1);
        doc.depth = doc.voxels.iter().map(|v| u32::from(v.y) + 1).max().unwrap_or(1);
        doc.height = doc.voxels.iter().map(|v| u32::from(v.z) + 1).max().unwrap_or(1);
    }
    if doc.width == 0 && doc.voxels.is_empty() {
        return Err(Error::codec("vox", "VOX file contains no SIZE or XYZI chunks"));
    }
    Ok(doc)
}

fn parse_bvh(text: &str) -> Result<GameDoc> {
    let mut doc = GameDoc::new("BVH Mocap");
    let mut stack: Vec<usize> = Vec::new();
    let mut in_motion = false;
    let mut expected_channels = 0usize;
    let mut saw_hierarchy = false;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.eq_ignore_ascii_case("HIERARCHY") {
            saw_hierarchy = true;
            continue;
        }
        if line.eq_ignore_ascii_case("MOTION") {
            in_motion = true;
            continue;
        }
        if !in_motion {
            if let Some(rest) = line.strip_prefix("ROOT").or_else(|| line.strip_prefix("JOINT")) {
                saw_hierarchy = true;
                let name = rest.trim().trim_end_matches('{').trim().to_owned();
                let parent = stack.last().copied();
                let idx = doc.bones.len();
                if idx < MAX_GAME_ITEMS {
                    doc.bones.push(GameBone {
                        name: if name.is_empty() { format!("Bone_{idx}") } else { name },
                        parent,
                        offset: [0.0, 0.0, 0.0],
                        channels: Vec::new(),
                        is_end_site: false,
                    });
                    stack.push(idx);
                }
            } else if line.starts_with("End") && line.contains("Site") {
                let parent = stack.last().copied();
                let idx = doc.bones.len();
                if idx < MAX_GAME_ITEMS {
                    doc.bones.push(GameBone {
                        name: "EndSite".to_owned(),
                        parent,
                        offset: [0.0, 0.0, 0.0],
                        channels: Vec::new(),
                        is_end_site: true,
                    });
                    stack.push(idx);
                }
            } else if line == "}" {
                let _ = stack.pop();
            } else if let Some(rest) = line.strip_prefix("OFFSET") {
                let nums: Vec<f64> = rest
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f64>().ok())
                    .filter(|v| v.is_finite())
                    .collect();
                if let Some(&cur) = stack.last()
                    && nums.len() >= 3
                {
                    doc.bones[cur].offset = [nums[0], nums[1], nums[2]];
                }
            } else if let Some(rest) = line.strip_prefix("CHANNELS") {
                let mut parts = rest.split_whitespace();
                let _count = parts.next();
                let chs: Vec<String> = parts.map(ToOwned::to_owned).collect();
                if let Some(&cur) = stack.last() {
                    expected_channels += chs.len();
                    doc.bones[cur].channels = chs;
                }
            }
        } else if let Some(rest) = line.strip_prefix("Frames:") {
            doc.metadata.insert("bvh.declared_frames".to_owned(), rest.trim().to_owned());
        } else if let Some(rest) = line.strip_prefix("Frame Time:") {
            if let Ok(ft) = rest.trim().parse::<f64>()
                && ft.is_finite()
                && ft > 0.0
            {
                doc.fps = round2((1.0 / ft).clamp(1.0, 1000.0));
            }
        } else if doc.motion_frames.len() < MAX_FRAMES {
            let vals: Vec<f64> = line
                .split_whitespace()
                .filter_map(|t| t.parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .collect();
            if !vals.is_empty() {
                doc.motion_frames.push(vals);
            }
        }
    }

    if !saw_hierarchy || doc.bones.is_empty() {
        return Err(Error::codec("bvh", "missing BVH HIERARCHY or ROOT bone"));
    }
    if doc.fps <= 0.0 {
        doc.fps = 30.0;
    }
    doc.metadata
        .insert("bvh.total_channels".to_owned(), expected_channels.to_string());
    Ok(doc)
}

#[expect(clippy::too_many_lines, reason = "parses Tiled TMX map, tilesets, CSV/XML tile layers, objectgroups, and comments")]
fn parse_tmx(text: &str) -> Result<GameDoc> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut doc = GameDoc::new("Tiled TMX");
    let mut saw_map = false;
    let mut cur_layer: Option<GameLayer> = None;
    let mut in_data = false;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let attrs = collect_xml_attrs(&e);
                match name.as_str() {
                    "map" => {
                        saw_map = true;
                        doc.width = attrs.get("width").and_then(|s| s.parse().ok()).unwrap_or(16);
                        doc.height = attrs.get("height").and_then(|s| s.parse().ok()).unwrap_or(16);
                        doc.tile_width = attrs.get("tilewidth").and_then(|s| s.parse().ok()).unwrap_or(16);
                        doc.tile_height = attrs.get("tileheight").and_then(|s| s.parse().ok()).unwrap_or(16);
                        if let Some(orient) = attrs.get("orientation") {
                            doc.metadata.insert("tmx.orientation".to_owned(), orient.clone());
                        }
                    }
                    "layer" => {
                        let visible = attrs.get("visible").is_none_or(|v| v != "0" && v != "false");
                        cur_layer = Some(GameLayer {
                            id: attrs.get("id").and_then(|s| s.parse().ok()).unwrap_or((doc.layers.len() + 1) as u32),
                            name: attrs.get("name").cloned().unwrap_or_else(|| format!("Layer_{}", doc.layers.len() + 1)),
                            width: attrs.get("width").and_then(|s| s.parse().ok()).unwrap_or(doc.width.max(1)),
                            height: attrs.get("height").and_then(|s| s.parse().ok()).unwrap_or(doc.height.max(1)),
                            visible,
                            opacity: attrs.get("opacity").and_then(|s| s.parse().ok()).unwrap_or(1.0),
                            tiles: Vec::new(),
                        });
                    }
                    "tileset" => {
                        if let Some(src) = attrs.get("source").or_else(|| attrs.get("name")) {
                            doc.metadata.insert("tmx.tileset".to_owned(), src.clone());
                        }
                    }
                    "data" => in_data = true,
                    "object" => push_tmx_object(&attrs, &mut doc),
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let attrs = collect_xml_attrs(&e);
                if name == "map" {
                    saw_map = true;
                } else if name == "object" {
                    push_tmx_object(&attrs, &mut doc);
                } else if name == "tile" && in_data {
                    if let Some(layer) = cur_layer.as_mut()
                        && layer.tiles.len() < MAX_GAME_ITEMS
                    {
                        let gid = attrs.get("gid").and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
                        layer.tiles.push(gid);
                    }
                } else if name == "tileset"
                    && let Some(src) = attrs.get("source").or_else(|| attrs.get("name"))
                {
                    doc.metadata.insert("tmx.tileset".to_owned(), src.clone());
                }
            }
            Ok(Event::Comment(c)) => {
                let comment = String::from_utf8_lossy(c.as_ref()).trim().to_owned();
                if !comment.is_empty() && doc.comments.len() < MAX_GAME_ITEMS {
                    doc.comments.push(comment);
                }
            }
            Ok(Event::Text(t)) if in_data => {
                if let Some(layer) = cur_layer.as_mut() {
                    let content = t.unescape().unwrap_or_default();
                    for tok in content.split([',', '\n', '\r', ' ', '\t']) {
                        if let Ok(gid) = tok.trim().parse::<u32>()
                            && layer.tiles.len() < MAX_GAME_ITEMS
                        {
                            layer.tiles.push(gid);
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                if name == "data" {
                    in_data = false;
                } else if name == "layer"
                    && let Some(layer) = cur_layer.take()
                {
                    doc.layers.push(layer);
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::codec("tmx", format!("malformed TMX XML: {e}"))),
            _ => {}
        }
        buf.clear();
    }

    if !saw_map {
        return Err(Error::codec("tmx", "missing Tiled <map> root element"));
    }
    Ok(doc)
}

fn push_tmx_object(attrs: &BTreeMap<String, String>, doc: &mut GameDoc) {
    if doc.regions.len() >= MAX_GAME_ITEMS {
        return;
    }
    let id = attrs.get("id").and_then(|s| s.parse().ok()).unwrap_or((doc.regions.len() + 1) as u32);
    let name = attrs
        .get("name")
        .filter(|s| !s.is_empty())
        .or_else(|| attrs.get("type"))
        .cloned()
        .unwrap_or_else(|| format!("Object_{id}"));
    let x = attrs.get("x").and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0).max(0.0) as u32;
    let y = attrs.get("y").and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0).max(0.0) as u32;
    let width = attrs.get("width").and_then(|s| s.parse::<f64>().ok()).unwrap_or(16.0).max(0.0) as u32;
    let height = attrs.get("height").and_then(|s| s.parse::<f64>().ok()).unwrap_or(16.0).max(0.0) as u32;
    let entity_type = attrs
        .get("type")
        .or_else(|| attrs.get("class"))
        .cloned()
        .unwrap_or_default();
    doc.regions.push(GameRegion {
        name,
        id,
        x,
        y,
        width,
        height,
        xoffset: 0,
        yoffset: 0,
        xadvance: 0,
        rotated: false,
        index: -1,
        kind: "entity".to_owned(),
        entity_type,
    });
}

#[expect(clippy::too_many_lines, reason = "parses LDtk levels, IntGrid/Tile layers, and entity instances without duplicating entity layers")]
fn parse_ldtk(text: &str) -> Result<GameDoc> {
    let val: JsonValue = serde_json::from_str(text).map_err(|e| Error::codec("ldtk", e.to_string()))?;
    let Some(levels) = val.get("levels").and_then(JsonValue::as_array) else {
        return Err(Error::codec("ldtk", "missing LDtk 'levels' array"));
    };
    let mut doc = GameDoc::new("LDtk Level");
    if let Some(ver) = val.get("jsonVersion").and_then(JsonValue::as_str) {
        doc.metadata.insert("ldtk.version".to_owned(), ver.to_owned());
    }
    doc.metadata
        .insert("ldtk.level_count".to_owned(), levels.len().to_string());
    doc.tile_width = val
        .get("defaultGridSize")
        .and_then(JsonValue::as_u64)
        .unwrap_or(16) as u32;
    doc.tile_height = doc.tile_width;

    if let Some(first_lvl) = levels.first() {
        let px_w = first_lvl.get("pxWid").and_then(JsonValue::as_u64).unwrap_or(256) as u32;
        let px_h = first_lvl.get("pxHei").and_then(JsonValue::as_u64).unwrap_or(256) as u32;
        doc.width = (px_w / doc.tile_width.max(1)).max(1);
        doc.height = (px_h / doc.tile_height.max(1)).max(1);
        if let Some(lid) = first_lvl.get("identifier").and_then(JsonValue::as_str) {
            doc.metadata.insert("ldtk.level".to_owned(), lid.to_owned());
        }
        if let Some(layers) = first_lvl.get("layerInstances").and_then(JsonValue::as_array) {
            for (idx, l) in layers.iter().take(MAX_GAME_ITEMS).enumerate() {
                let name = l
                    .get("__identifier")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("Layer")
                    .to_owned();
                let ltype = l.get("__type").and_then(JsonValue::as_str).unwrap_or("");
                let cw = l.get("__cWid").and_then(JsonValue::as_u64).unwrap_or(u64::from(doc.width)) as u32;
                let ch = l.get("__cHei").and_then(JsonValue::as_u64).unwrap_or(u64::from(doc.height)) as u32;
                let grid_size = l
                    .get("__gridSize")
                    .and_then(JsonValue::as_u64)
                    .unwrap_or(u64::from(doc.tile_width.max(1)))
                    .max(1) as u32;
                let visible = l.get("visible").and_then(JsonValue::as_bool).unwrap_or(true);
                let opacity = l.get("__opacity").and_then(JsonValue::as_f64).unwrap_or(1.0);
                let mut tiles: Vec<u32> = l
                    .get("intGridCsv")
                    .and_then(JsonValue::as_array)
                    .map(|arr| {
                        arr.iter()
                            .take(MAX_GAME_ITEMS)
                            .filter_map(|v| v.as_u64().map(|n| n as u32))
                            .collect()
                    })
                    .unwrap_or_default();
                if tiles.is_empty() {
                    let tile_arr = l
                        .get("gridTiles")
                        .and_then(JsonValue::as_array)
                        .filter(|a| !a.is_empty())
                        .or_else(|| {
                            l.get("autoLayerTiles")
                                .and_then(JsonValue::as_array)
                                .filter(|a| !a.is_empty())
                        });
                    if let Some(arr) = tile_arr {
                        let cell_count = ((cw.max(1) as usize).saturating_mul(ch.max(1) as usize)).min(MAX_GAME_ITEMS);
                        tiles = vec![0u32; cell_count];
                        for t in arr.iter().take(MAX_GAME_ITEMS) {
                            let tid = t.get("t").and_then(JsonValue::as_u64).unwrap_or(1) as u32;
                            if let Some(px) = t.get("px").and_then(JsonValue::as_array) {
                                let tx = px.first().and_then(JsonValue::as_u64).unwrap_or(0) as u32 / grid_size;
                                let ty = px.get(1).and_then(JsonValue::as_u64).unwrap_or(0) as u32 / grid_size;
                                let flat = (ty as usize)
                                    .saturating_mul(cw.max(1) as usize)
                                    .saturating_add(tx as usize);
                                if flat < tiles.len() {
                                    tiles[flat] = tid.max(1);
                                }
                            }
                        }
                    }
                }
                let ents = l.get("entityInstances").and_then(JsonValue::as_array);
                let is_entities_only = ltype.eq_ignore_ascii_case("Entities") && tiles.is_empty();
                if !is_entities_only || !visible {
                    doc.layers.push(GameLayer {
                        id: (idx + 1) as u32,
                        name,
                        width: cw.max(1),
                        height: ch.max(1),
                        visible,
                        opacity,
                        tiles,
                    });
                }

                if let Some(ents) = ents {
                    for ent in ents.iter().take(MAX_GAME_ITEMS) {
                        let ename = ent
                            .get("__identifier")
                            .and_then(JsonValue::as_str)
                            .unwrap_or("Entity")
                            .to_owned();
                        let px = ent.get("px").and_then(JsonValue::as_array);
                        let x = px.and_then(|a| a.first()).and_then(JsonValue::as_u64).unwrap_or(0) as u32;
                        let y = px.and_then(|a| a.get(1)).and_then(JsonValue::as_u64).unwrap_or(0) as u32;
                        let ew = ent.get("width").and_then(JsonValue::as_u64).unwrap_or(16) as u32;
                        let eh = ent.get("height").and_then(JsonValue::as_u64).unwrap_or(16) as u32;
                        doc.regions.push(GameRegion {
                            name: ename,
                            id: (doc.regions.len() + 1) as u32,
                            x,
                            y,
                            width: ew,
                            height: eh,
                            xoffset: 0,
                            yoffset: 0,
                            xadvance: 0,
                            rotated: false,
                            index: -1,
                            kind: "entity".to_owned(),
                            entity_type: String::new(),
                        });
                    }
                }
            }
        }
    }
    Ok(doc)
}

#[expect(clippy::too_many_lines, reason = "parses Aseprite 128-byte binary header, frame headers, and layer/tag/palette chunks")]
fn parse_aseprite(bytes: &[u8]) -> Result<GameDoc> {
    if bytes.len() < 128 {
        return Err(Error::codec("aseprite", "truncated Aseprite header (< 128 bytes)"));
    }
    let magic = u16::from_le_bytes([bytes[4], bytes[5]]);
    if magic != 0xA5E0 {
        return Err(Error::codec("aseprite", "invalid Aseprite header magic (expected 0xA5E0)"));
    }
    let frames = usize::from(u16::from_le_bytes([bytes[6], bytes[7]])).min(MAX_FRAMES);
    let width = u32::from(u16::from_le_bytes([bytes[8], bytes[9]]));
    let height = u32::from(u16::from_le_bytes([bytes[10], bytes[11]]));
    let depth = u16::from_le_bytes([bytes[12], bytes[13]]);
    let default_speed = u16::from_le_bytes([bytes[18], bytes[19]]).max(1);

    let mut doc = GameDoc::new("Aseprite Sprite");
    doc.width = width;
    doc.height = height;
    doc.metadata.insert("aseprite.color_depth".to_owned(), depth.to_string());

    let mut pos = 128usize;
    for _ in 0..frames {
        if pos + 16 > bytes.len() {
            break;
        }
        let frame_bytes = u32::from_le_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
        let fmagic = u16::from_le_bytes([bytes[pos + 4], bytes[pos + 5]]);
        if fmagic != 0xF1FA || frame_bytes < 16 {
            break;
        }
        let old_chunks = u32::from(u16::from_le_bytes([bytes[pos + 6], bytes[pos + 7]]));
        let dur_ms = u16::from_le_bytes([bytes[pos + 8], bytes[pos + 9]]);
        let new_chunks = u32::from_le_bytes([bytes[pos + 12], bytes[pos + 13], bytes[pos + 14], bytes[pos + 15]]);
        let num_chunks = if new_chunks > 0 { new_chunks } else { old_chunks } as usize;
        doc.frame_durations_ms.push(if dur_ms > 0 { dur_ms } else { default_speed });

        let Some(frame_end) = pos.checked_add(frame_bytes).filter(|&e| e <= bytes.len()) else {
            break;
        };
        let mut cpos = pos + 16;
        for _ in 0..num_chunks.min(MAX_GAME_ITEMS) {
            if cpos + 6 > frame_end {
                break;
            }
            let csize = u32::from_le_bytes([bytes[cpos], bytes[cpos + 1], bytes[cpos + 2], bytes[cpos + 3]]) as usize;
            let ctype = u16::from_le_bytes([bytes[cpos + 4], bytes[cpos + 5]]);
            if csize < 6 {
                break;
            }
            let Some(cend) = cpos.checked_add(csize).filter(|&e| e <= frame_end) else {
                break;
            };
            let cdata = &bytes[cpos + 6..cend];
            cpos = cend;

            match ctype {
                0x2004 if cdata.len() >= 18 => {
                    let flags = u16::from_le_bytes([cdata[0], cdata[1]]);
                    let opacity = f64::from(cdata[13]) / 255.0;
                    let nlen = usize::from(u16::from_le_bytes([cdata[16], cdata[17]]));
                    let name = if 18 + nlen <= cdata.len() {
                        String::from_utf8_lossy(&cdata[18..18 + nlen]).into_owned()
                    } else {
                        format!("Layer_{}", doc.layers.len() + 1)
                    };
                    doc.layers.push(GameLayer {
                        id: (doc.layers.len() + 1) as u32,
                        name,
                        width,
                        height,
                        visible: (flags & 1) != 0,
                        opacity: round2(opacity),
                        tiles: Vec::new(),
                    });
                }
                0x2018 if cdata.len() >= 10 => {
                    let count = usize::from(u16::from_le_bytes([cdata[0], cdata[1]]));
                    let mut tpos = 10usize;
                    for _ in 0..count.min(256) {
                        if tpos + 19 > cdata.len() {
                            break;
                        }
                        let from = u16::from_le_bytes([cdata[tpos], cdata[tpos + 1]]);
                        let to = u16::from_le_bytes([cdata[tpos + 2], cdata[tpos + 3]]);
                        let nlen = usize::from(u16::from_le_bytes([cdata[tpos + 17], cdata[tpos + 18]]));
                        tpos += 19;
                        if tpos + nlen > cdata.len() {
                            break;
                        }
                        let tname = String::from_utf8_lossy(&cdata[tpos..tpos + nlen]).into_owned();
                        tpos += nlen;
                        doc.tags.push((tname, from, to));
                    }
                }
                0x2019 if cdata.len() >= 20 => {
                    let first = u32::from_le_bytes([cdata[4], cdata[5], cdata[6], cdata[7]]) as usize;
                    let last = u32::from_le_bytes([cdata[8], cdata[9], cdata[10], cdata[11]]) as usize;
                    let mut pal_cursor = 20usize;
                    let count = last.saturating_sub(first).saturating_add(1).min(256);
                    let mut pal = Vec::with_capacity(count);
                    for _ in 0..count {
                        if pal_cursor + 6 > cdata.len() {
                            break;
                        }
                        let eflags = u16::from_le_bytes([cdata[pal_cursor], cdata[pal_cursor + 1]]);
                        pal.push([
                            cdata[pal_cursor + 2],
                            cdata[pal_cursor + 3],
                            cdata[pal_cursor + 4],
                            cdata[pal_cursor + 5],
                        ]);
                        pal_cursor += 6;
                        if (eflags & 1) != 0 && pal_cursor + 2 <= cdata.len() {
                            let nlen = usize::from(u16::from_le_bytes([
                                cdata[pal_cursor],
                                cdata[pal_cursor + 1],
                            ]));
                            pal_cursor = pal_cursor.saturating_add(2 + nlen);
                        }
                    }
                    if !pal.is_empty() {
                        doc.palette = pal;
                    }
                }
                _ => {}
            }
        }
        pos = frame_end;
    }

    let avg_ms = if doc.frame_durations_ms.is_empty() {
        f64::from(default_speed)
    } else {
        let sum: f64 = doc.frame_durations_ms.iter().map(|&d| f64::from(d)).sum();
        (sum / (doc.frame_durations_ms.len() as f64)).max(1.0)
    };
    doc.fps = round2(1000.0 / avg_ms);
    Ok(doc)
}

fn parse_bmfont(text: &str) -> Result<GameDoc> {
    if text.trim_start().starts_with('<') {
        return parse_bmfont_xml(text);
    }
    let mut doc = GameDoc::new("BMFont Atlas");
    let mut saw_bmf = false;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(tag) = parts.next() else {
            continue;
        };
        let kv = parse_kv_pairs(line);
        match tag {
            "info" => {
                saw_bmf = true;
                for (k, meta_k) in [
                    ("face", "bmfont.face"),
                    ("size", "bmfont.size"),
                    ("padding", "bmfont.padding"),
                    ("spacing", "bmfont.spacing"),
                ] {
                    if let Some(val) = kv.get(k) {
                        doc.metadata.insert(meta_k.to_owned(), val.clone());
                    }
                }
            }
            "common" => {
                saw_bmf = true;
                doc.width = kv.get("scaleW").and_then(|s| s.parse().ok()).unwrap_or(256);
                doc.height = kv.get("scaleH").and_then(|s| s.parse().ok()).unwrap_or(256);
                if let Some(lh) = kv.get("lineHeight") {
                    doc.metadata.insert("bmfont.lineHeight".to_owned(), lh.clone());
                }
                if let Some(base) = kv.get("base") {
                    doc.metadata.insert("bmfont.base".to_owned(), base.clone());
                }
            }
            "page" => {
                saw_bmf = true;
                if let Some(file) = kv.get("file") {
                    doc.metadata.entry("bmfont.page".to_owned()).or_insert_with(|| file.clone());
                }
            }
            "char" => {
                saw_bmf = true;
                push_bmfont_glyph(&kv, &mut doc);
            }
            "kerning" => {
                saw_bmf = true;
                if doc.kernings.len() < MAX_GAME_ITEMS {
                    let first = kv.get("first").and_then(|s| s.parse().ok()).unwrap_or(0);
                    let second = kv.get("second").and_then(|s| s.parse().ok()).unwrap_or(0);
                    let amount = kv.get("amount").and_then(|s| s.parse().ok()).unwrap_or(0);
                    doc.kernings.push((first, second, amount));
                }
            }
            _ => {}
        }
    }

    if !saw_bmf {
        return Err(Error::codec("bmfont", "no valid BMFont records found"));
    }
    Ok(doc)
}

fn parse_bmfont_xml(text: &str) -> Result<GameDoc> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut doc = GameDoc::new("BMFont Atlas");
    let mut saw_bmf = false;
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e) | Event::Empty(e)) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let kv = collect_xml_attrs(&e);
                match tag.as_str() {
                    "info" => {
                        saw_bmf = true;
                        for (k, meta_k) in [
                            ("face", "bmfont.face"),
                            ("size", "bmfont.size"),
                            ("padding", "bmfont.padding"),
                            ("spacing", "bmfont.spacing"),
                        ] {
                            if let Some(val) = kv.get(k) {
                                doc.metadata.insert(meta_k.to_owned(), val.clone());
                            }
                        }
                    }
                    "common" => {
                        saw_bmf = true;
                        doc.width = kv.get("scaleW").and_then(|s| s.parse().ok()).unwrap_or(256);
                        doc.height = kv.get("scaleH").and_then(|s| s.parse().ok()).unwrap_or(256);
                        if let Some(lh) = kv.get("lineHeight") {
                            doc.metadata.insert("bmfont.lineHeight".to_owned(), lh.clone());
                        }
                        if let Some(base) = kv.get("base") {
                            doc.metadata.insert("bmfont.base".to_owned(), base.clone());
                        }
                    }
                    "page" => {
                        saw_bmf = true;
                        if let Some(file) = kv.get("file") {
                            doc.metadata.entry("bmfont.page".to_owned()).or_insert_with(|| file.clone());
                        }
                    }
                    "char" => {
                        saw_bmf = true;
                        push_bmfont_glyph(&kv, &mut doc);
                    }
                    "kerning" => {
                        saw_bmf = true;
                        if doc.kernings.len() < MAX_GAME_ITEMS {
                            let first = kv.get("first").and_then(|s| s.parse().ok()).unwrap_or(0);
                            let second = kv.get("second").and_then(|s| s.parse().ok()).unwrap_or(0);
                            let amount = kv.get("amount").and_then(|s| s.parse().ok()).unwrap_or(0);
                            doc.kernings.push((first, second, amount));
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::codec("bmfont", format!("malformed BMFont XML: {e}"))),
            _ => {}
        }
        buf.clear();
    }
    if !saw_bmf {
        return Err(Error::codec("bmfont", "no valid BMFont XML records found"));
    }
    Ok(doc)
}

fn push_bmfont_glyph(kv: &BTreeMap<String, String>, doc: &mut GameDoc) {
    if doc.regions.len() >= MAX_GAME_ITEMS {
        return;
    }
    let id = kv.get("id").and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let ch_name = char::from_u32(id)
        .filter(|c| !c.is_control())
        .map_or_else(|| format!("U+{id:04X}"), |c| c.to_string());
    doc.regions.push(GameRegion {
        name: ch_name,
        id,
        x: kv.get("x").and_then(|s| s.parse().ok()).unwrap_or(0),
        y: kv.get("y").and_then(|s| s.parse().ok()).unwrap_or(0),
        width: kv.get("width").and_then(|s| s.parse().ok()).unwrap_or(0),
        height: kv.get("height").and_then(|s| s.parse().ok()).unwrap_or(0),
        xoffset: kv.get("xoffset").and_then(|s| s.parse().ok()).unwrap_or(0),
        yoffset: kv.get("yoffset").and_then(|s| s.parse().ok()).unwrap_or(0),
        xadvance: kv.get("xadvance").and_then(|s| s.parse().ok()).unwrap_or(0),
        rotated: false,
        index: -1,
        kind: "glyph".to_owned(),
        entity_type: String::new(),
    });
}

#[expect(clippy::too_many_lines, reason = "parses Spine 3.x and 4.x multi-page texture atlases including bounds/offsets")]
fn parse_atlas(text: &str) -> Result<GameDoc> {
    let mut doc = GameDoc::new("Texture Atlas");
    let mut cur: Option<GameRegion> = None;
    let mut page_count = 0usize;
    let mut in_page_header = false;

    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            if let Some(prev) = cur.take() {
                doc.regions.push(prev);
            }
            in_page_header = false;
            continue;
        }
        let is_indented = raw.starts_with(' ') || raw.starts_with('\t');
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if (!is_indented && cur.is_none()) || in_page_header {
                match key {
                    "size" => {
                        if let Some((w, h)) = parse_u32_pair(val) {
                            doc.width = doc.width.max(w);
                            doc.height = doc.height.max(h);
                            if page_count == 0 {
                                page_count = 1;
                            }
                        }
                    }
                    "format" | "filter" | "repeat" | "pma" | "scale" => {
                        doc.metadata.entry(format!("atlas.{key}")).or_insert_with(|| val.to_owned());
                        if page_count == 0 {
                            page_count = 1;
                        }
                    }
                    _ => {}
                }
            } else if let Some(reg) = cur.as_mut() {
                match key {
                    "xy" => {
                        if let Some((x, y)) = parse_u32_pair(val) {
                            reg.x = x;
                            reg.y = y;
                        }
                    }
                    "size" => {
                        if let Some((w, h)) = parse_u32_pair(val) {
                            reg.width = w;
                            reg.height = h;
                        }
                    }
                    "bounds" => {
                        let nums: Vec<u32> = val
                            .split(',')
                            .filter_map(|s| s.trim().parse::<u32>().ok())
                            .collect();
                        if nums.len() >= 4 {
                            reg.x = nums[0];
                            reg.y = nums[1];
                            reg.width = nums[2];
                            reg.height = nums[3];
                        }
                    }
                    "offsets" => {
                        let nums: Vec<i32> = val
                            .split(',')
                            .filter_map(|s| s.trim().parse::<i32>().ok())
                            .collect();
                        if nums.len() >= 2 {
                            reg.xoffset = nums[0];
                            reg.yoffset = nums[1];
                        }
                    }
                    "offset" => {
                        let nums: Vec<i32> = val
                            .split(',')
                            .filter_map(|s| s.trim().parse::<i32>().ok())
                            .collect();
                        if nums.len() >= 2 {
                            reg.xoffset = nums[0];
                            reg.yoffset = nums[1];
                        }
                    }
                    "rotate" => {
                        reg.rotated = val.eq_ignore_ascii_case("true") || val == "90" || val == "270";
                    }
                    "index" => {
                        reg.index = val.parse().unwrap_or(-1);
                    }
                    _ => {}
                }
            }
        } else if !is_indented {
            let is_img_page = std::path::Path::new(trimmed)
                .extension()
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("png")
                        || ext.eq_ignore_ascii_case("webp")
                        || ext.eq_ignore_ascii_case("jpg")
                        || ext.eq_ignore_ascii_case("jpeg")
                        || ext.eq_ignore_ascii_case("ktx2")
                });
            if is_img_page {
                if let Some(prev) = cur.take() {
                    doc.regions.push(prev);
                }
                page_count += 1;
                doc.metadata
                    .entry("atlas.page".to_owned())
                    .or_insert_with(|| trimmed.to_owned());
                in_page_header = true;
            } else {
                in_page_header = false;
                if let Some(prev) = cur.take() {
                    doc.regions.push(prev);
                }
                if doc.regions.len() < MAX_GAME_ITEMS {
                    cur = Some(GameRegion {
                        name: trimmed.to_owned(),
                        id: (doc.regions.len() + 1) as u32,
                        x: 0,
                        y: 0,
                        width: 0,
                        height: 0,
                        xoffset: 0,
                        yoffset: 0,
                        xadvance: 0,
                        rotated: false,
                        index: -1,
                        kind: "sprite".to_owned(),
                        entity_type: String::new(),
                    });
                }
            }
        }
    }
    if let Some(last) = cur.take() {
        doc.regions.push(last);
    }
    if page_count > 1 {
        doc.metadata
            .insert("atlas.pages".to_owned(), page_count.to_string());
    }

    if page_count == 0 && doc.regions.is_empty() {
        return Err(Error::codec("atlas", "no valid Spine/libGDX texture atlas pages or regions found"));
    }
    Ok(doc)
}

#[expect(clippy::too_many_lines, reason = "parses Wavefront PBR MTL material properties and texture map slots")]
fn parse_mtl(text: &str) -> Result<GameDoc> {
    let mut doc = GameDoc::new("Wavefront PBR MTL");
    let mut cur: Option<GameMaterial> = None;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(comment) = line.strip_prefix('#') {
            let c = comment.trim();
            if !c.is_empty() {
                doc.comments.push(c.to_owned());
            }
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(cmd) = parts.next() else {
            continue;
        };
        match cmd {
            "newmtl" => {
                if let Some(prev) = cur.take() {
                    doc.materials.push(prev);
                }
                if doc.materials.len() < MAX_GAME_ITEMS {
                    let name = parts.collect::<Vec<_>>().join(" ");
                    cur = Some(GameMaterial {
                        name: if name.is_empty() {
                            format!("Material_{}", doc.materials.len() + 1)
                        } else {
                            name
                        },
                        ka: None,
                        kd: [0.8, 0.8, 0.8],
                        ks: [0.5, 0.5, 0.5],
                        ke: None,
                        ns: 64.0,
                        ni: None,
                        illum: None,
                        opacity: 1.0,
                        roughness: 0.5,
                        metallic: 0.0,
                        maps: BTreeMap::new(),
                    });
                }
            }
            "Ka" | "Kd" | "Ks" | "Ke" => {
                if let Some(mat) = cur.as_mut() {
                    let vals: Vec<f64> = parts
                        .filter_map(|s| s.parse().ok())
                        .filter(|v: &f64| v.is_finite())
                        .collect();
                    if vals.len() >= 3 {
                        let rgb = [vals[0], vals[1], vals[2]];
                        match cmd {
                            "Ka" => mat.ka = Some(rgb),
                            "Kd" => mat.kd = rgb,
                            "Ks" => mat.ks = rgb,
                            "Ke" => mat.ke = Some(rgb),
                            _ => {}
                        }
                    }
                }
            }
            "Ns" => {
                if let Some(mat) = cur.as_mut()
                    && let Some(v) = parts.next().and_then(|s| s.parse::<f64>().ok()).filter(|v| v.is_finite())
                {
                    mat.ns = v;
                }
            }
            "Ni" => {
                if let Some(mat) = cur.as_mut()
                    && let Some(v) = parts.next().and_then(|s| s.parse::<f64>().ok()).filter(|v| v.is_finite())
                {
                    mat.ni = Some(v);
                }
            }
            "illum" => {
                if let Some(mat) = cur.as_mut()
                    && let Some(v) = parts.next().and_then(|s| s.parse::<u8>().ok())
                {
                    mat.illum = Some(v);
                }
            }
            "d" => {
                if let Some(mat) = cur.as_mut()
                    && let Some(v) = parts.next().and_then(|s| s.parse::<f64>().ok()).filter(|v| v.is_finite())
                {
                    mat.opacity = v;
                }
            }
            "Tr" => {
                if let Some(mat) = cur.as_mut()
                    && let Some(v) = parts.next().and_then(|s| s.parse::<f64>().ok()).filter(|v| v.is_finite())
                {
                    mat.opacity = 1.0 - v;
                }
            }
            "Pr" => {
                if let Some(mat) = cur.as_mut()
                    && let Some(v) = parts.next().and_then(|s| s.parse::<f64>().ok()).filter(|v| v.is_finite())
                {
                    mat.roughness = v;
                }
            }
            "Pm" => {
                if let Some(mat) = cur.as_mut()
                    && let Some(v) = parts.next().and_then(|s| s.parse::<f64>().ok()).filter(|v| v.is_finite())
                {
                    mat.metallic = v;
                }
            }
            "map_Ka"
            | "map_Kd"
            | "map_Ks"
            | "map_Ke"
            | "map_Ns"
            | "map_d"
            | "map_Bump"
            | "bump"
            | "norm"
            | "disp"
            | "refl"
            | "map_Pr"
            | "map_Pm"
            | "map_Roughness"
            | "map_Metallic"
            | "map_Ao" => {
                if let Some(mat) = cur.as_mut() {
                    let path = parts.collect::<Vec<_>>().join(" ");
                    mat.maps.insert(cmd.to_owned(), path);
                }
            }
            _ => {}
        }
    }
    if let Some(last) = cur.take() {
        doc.materials.push(last);
    }

    if doc.materials.is_empty() {
        return Err(Error::codec("mtl", "no 'newmtl' material definitions found"));
    }
    Ok(doc)
}

fn parse_yarn(text: &str) -> Result<GameDoc> {
    let mut doc = GameDoc::new("Yarn Dialogue");
    let mut cur: Option<GameDialogueNode> = None;
    let mut in_body = false;

    for raw in text.lines() {
        let trimmed = raw.trim();
        if let Some(comment) = trimmed.strip_prefix("//") {
            let c = comment.trim();
            if !c.is_empty() {
                doc.comments.push(c.to_owned());
            }
            continue;
        }
        if !in_body {
            if let Some(rest) = trimmed.strip_prefix("title:") {
                if let Some(prev) = cur.take() {
                    doc.nodes.push(prev);
                }
                cur = Some(GameDialogueNode {
                    title: rest.trim().to_owned(),
                    tags: Vec::new(),
                    position: None,
                    lines: Vec::new(),
                    jumps: Vec::new(),
                    choice_count: 0,
                });
            } else if let Some(rest) = trimmed.strip_prefix("tags:") {
                if let Some(node) = cur.as_mut() {
                    node.tags = rest
                        .split_whitespace()
                        .map(ToOwned::to_owned)
                        .collect();
                }
            } else if let Some(rest) = trimmed.strip_prefix("position:") {
                if let Some(node) = cur.as_mut() {
                    let pos = rest.trim();
                    if !pos.is_empty() {
                        node.position = Some(pos.to_owned());
                    }
                }
            } else if trimmed == "---" && cur.is_some() {
                in_body = true;
            }
        } else if trimmed == "===" {
            if let Some(node) = cur.take()
                && doc.nodes.len() < MAX_GAME_ITEMS
            {
                doc.nodes.push(node);
            }
            in_body = false;
        } else if let Some(node) = cur.as_mut()
            && !trimmed.is_empty()
        {
            if trimmed.starts_with("->") {
                node.choice_count += 1;
            }
            extract_yarn_targets(trimmed, "<<jump ", &mut node.jumps);
            extract_yarn_targets(trimmed, "<<detour ", &mut node.jumps);
            // Preserve leading indentation (significant in Yarn choice/if blocks)
            node.lines.push(raw.trim_end().to_owned());
        }
    }
    if let Some(last) = cur.take() {
        doc.nodes.push(last);
    }

    if doc.nodes.is_empty() {
        return Err(Error::codec("yarn", "no Yarn Spinner 'title:' dialogue nodes found"));
    }
    Ok(doc)
}

fn extract_yarn_targets(line: &str, cmd_prefix: &str, out: &mut Vec<String>) {
    let mut rest = line;
    while let Some(start) = rest.find(cmd_prefix) {
        let after = &rest[start + cmd_prefix.len()..];
        let Some(end) = after.find(">>") else {
            break;
        };
        let target = after[..end].trim();
        if !target.is_empty() && !out.iter().any(|t| t == target) {
            out.push(target.to_owned());
        }
        rest = &after[end + 2..];
    }
}

// ---------------------------------------------------------------------------
// 10 Structural Game Dev Operations
// ---------------------------------------------------------------------------

fn apply_strip_hidden_layers(doc: &mut GameDoc) -> usize {
    let before = doc.layers.len();
    doc.layers.retain(|l| l.visible);
    before.saturating_sub(doc.layers.len())
}

fn apply_scale_voxels(doc: &mut GameDoc, factor: f64) -> usize {
    let f = factor.clamp(0.125, 4.0);
    if !doc.voxels.is_empty() {
        doc.width = ((f64::from(doc.width.max(1)) * f).round() as u32).clamp(1, 255);
        doc.height = ((f64::from(doc.height.max(1)) * f).round() as u32).clamp(1, 255);
        doc.depth = ((f64::from(doc.depth.max(1)) * f).round() as u32).clamp(1, 255);
        let mut dedup = BTreeMap::new();
        if f > 1.0 {
            'outer: for v in &doc.voxels {
                let x0 = ((f64::from(v.x) * f).floor() as u32).min(254);
                let x1 = ((f64::from(u32::from(v.x) + 1) * f).floor() as u32).clamp(x0 + 1, 255);
                let y0 = ((f64::from(v.y) * f).floor() as u32).min(254);
                let y1 = ((f64::from(u32::from(v.y) + 1) * f).floor() as u32).clamp(y0 + 1, 255);
                let z0 = ((f64::from(v.z) * f).floor() as u32).min(254);
                let z1 = ((f64::from(u32::from(v.z) + 1) * f).floor() as u32).clamp(z0 + 1, 255);
                for nx in x0..x1 {
                    for ny in y0..y1 {
                        for nz in z0..z1 {
                            if dedup.len() >= MAX_VOXELS {
                                break 'outer;
                            }
                            dedup.entry((nx as u8, ny as u8, nz as u8)).or_insert(v.color_index);
                        }
                    }
                }
            }
        } else {
            for v in &doc.voxels {
                let nx = ((f64::from(v.x) * f).floor() as u32).min(254) as u8;
                let ny = ((f64::from(v.y) * f).floor() as u32).min(254) as u8;
                let nz = ((f64::from(v.z) * f).floor() as u32).min(254) as u8;
                dedup.entry((nx, ny, nz)).or_insert(v.color_index);
            }
        }
        doc.voxels = dedup
            .into_iter()
            .take(MAX_VOXELS)
            .map(|((x, y, z), color_index)| GameVoxel { x, y, z, color_index })
            .collect();
        return doc.voxels.len();
    }
    if !doc.bones.is_empty() {
        for b in &mut doc.bones {
            b.offset = [
                round2(b.offset[0] * f),
                round2(b.offset[1] * f),
                round2(b.offset[2] * f),
            ];
        }
        return doc.bones.len();
    }
    0
}

fn apply_trim_mocap(doc: &mut GameDoc, start_frame: usize, end_frame: Option<usize>) -> usize {
    if !doc.motion_frames.is_empty() {
        let len = doc.motion_frames.len();
        let s = start_frame.min(len);
        let e = end_frame.map_or(len, |v| v.clamp(s, len));
        doc.motion_frames = doc.motion_frames[s..e].to_vec();
        return doc.motion_frames.len();
    }
    if !doc.frame_durations_ms.is_empty() {
        let len = doc.frame_durations_ms.len();
        let s = start_frame.min(len);
        let e = end_frame.map_or(len, |v| v.clamp(s, len));
        doc.frame_durations_ms = doc.frame_durations_ms[s..e].to_vec();
        let new_len = doc.frame_durations_ms.len();
        if new_len == 0 {
            doc.tags.clear();
        } else {
            let s_u16 = s.min(usize::from(u16::MAX)) as u16;
            let e_excl = e.min(usize::from(u16::MAX)) as u16;
            doc.tags.retain_mut(|(_, from, to)| {
                if *to < s_u16 || *from >= e_excl {
                    return false;
                }
                *from = from.saturating_sub(s_u16);
                *to = (*to).min(e_excl.saturating_sub(1)).saturating_sub(s_u16);
                true
            });
        }
        return new_len;
    }
    0
}

fn apply_resample_mocap(doc: &mut GameDoc, target_fps: f64) -> usize {
    let dst_fps = target_fps.clamp(1.0, 240.0);
    if doc.motion_frames.len() >= 2 {
        let src_fps = if doc.fps > 0.0 { doc.fps } else { 30.0 };
        let src_len = doc.motion_frames.len();
        let dur_secs = (src_len as f64) / src_fps;
        let dst_len = ((dur_secs * dst_fps).round() as usize).clamp(2, MAX_FRAMES);
        let max_idx = (src_len - 1) as f64;
        let rot_flags: Vec<bool> = doc
            .bones
            .iter()
            .flat_map(|b| b.channels.iter().map(|c| c.to_ascii_lowercase().contains("rotation")))
            .collect();
        let mut out = Vec::with_capacity(dst_len);
        for i in 0..dst_len {
            let src_pos = ((i as f64) * src_fps / dst_fps).clamp(0.0, max_idx);
            let lo = src_pos.floor() as usize;
            let hi = (lo + 1).min(src_len - 1);
            let frac = src_pos - (lo as f64);
            let fa = &doc.motion_frames[lo];
            let fb = &doc.motion_frames[hi];
            let n = fa.len().min(fb.len());
            let mut row = Vec::with_capacity(n);
            for k in 0..n {
                let val = if rot_flags.get(k).copied().unwrap_or(false) {
                    lerp_angle_deg(fa[k], fb[k], frac)
                } else {
                    fa[k] * (1.0 - frac) + fb[k] * frac
                };
                row.push(round2(val));
            }
            out.push(row);
        }
        doc.motion_frames = out;
        doc.fps = round2(dst_fps);
        return doc.motion_frames.len();
    }
    if doc.motion_frames.len() == 1 {
        doc.fps = round2(dst_fps);
        return 1;
    }
    if !doc.frame_durations_ms.is_empty() {
        let new_ms = (1000.0 / dst_fps).round().clamp(1.0, 60_000.0) as u16;
        doc.frame_durations_ms.fill(new_ms);
        doc.fps = round2(dst_fps);
        return doc.frame_durations_ms.len();
    }
    0
}

fn lerp_angle_deg(a: f64, b: f64, t: f64) -> f64 {
    let mut delta = (b - a).rem_euclid(360.0);
    if delta > 180.0 {
        delta -= 360.0;
    }
    a + delta * t
}

fn apply_prune_unused(doc: &mut GameDoc) -> usize {
    let mut pruned = 0usize;
    // Remove zero-size regions
    let before_reg = doc.regions.len();
    doc.regions.retain(|r| r.width > 0 || r.height > 0 || r.kind == "entity");
    pruned += before_reg.saturating_sub(doc.regions.len());

    // Remove zero-amount kerning pairs
    let before_kern = doc.kernings.len();
    doc.kernings.retain(|&(_, _, amt)| amt != 0);
    pruned += before_kern.saturating_sub(doc.kernings.len());

    // Remove empty all-zero tile layers (if >1 layers)
    if doc.layers.len() > 1 {
        let before_lay = doc.layers.len();
        doc.layers
            .retain(|l| l.tiles.is_empty() || l.tiles.iter().any(|&t| t != 0));
        pruned += before_lay.saturating_sub(doc.layers.len());
    }

    // Prune unreachable Yarn dialogue nodes (keeping first/Start node + reachable closure)
    if doc.nodes.len() > 1 {
        let mut reachable = BTreeSet::new();
        let mut queue = Vec::new();
        let start_title = doc
            .nodes
            .iter()
            .find(|n| n.title.eq_ignore_ascii_case("Start"))
            .map_or_else(|| doc.nodes[0].title.clone(), |n| n.title.clone());
        reachable.insert(start_title.clone());
        queue.push(start_title);
        while let Some(cur) = queue.pop() {
            if let Some(node) = doc.nodes.iter().find(|n| n.title == cur) {
                for j in &node.jumps {
                    if reachable.insert(j.clone()) {
                        queue.push(j.clone());
                    }
                }
            }
        }
        let before_nodes = doc.nodes.len();
        doc.nodes.retain(|n| reachable.contains(&n.title));
        pruned += before_nodes.saturating_sub(doc.nodes.len());
    }
    pruned
}

fn apply_quantize_palette(doc: &mut GameDoc, max_colors: usize) -> usize {
    let cap = max_colors.clamp(2, 256);
    if doc.palette.is_empty() {
        return 0;
    }
    let old = doc.palette.clone();
    if !doc.voxels.is_empty() {
        // Prioritize active voxel colors by frequency, then farthest-point color diversity
        let mut counts: BTreeMap<u8, usize> = BTreeMap::new();
        for v in &doc.voxels {
            *counts.entry(v.color_index).or_insert(0) += 1;
        }
        let mut active: Vec<([u8; 4], usize)> = counts
            .into_iter()
            .filter_map(|(idx, freq)| old.get(usize::from(idx)).copied().map(|c| (c, freq)))
            .collect();
        active.sort_by_key(|a| std::cmp::Reverse(a.1));

        let color_budget = cap.min(255);
        let mut chosen: Vec<[u8; 4]> = Vec::with_capacity(color_budget);
        if let Some((first, _)) = active.first() {
            chosen.push(*first);
        }
        while chosen.len() < color_budget && chosen.len() < active.len() {
            let mut best_cand: Option<[u8; 4]> = None;
            let mut best_score = 0u64;
            for &(cand, freq) in &active {
                if chosen.contains(&cand) {
                    continue;
                }
                let min_dist = chosen
                    .iter()
                    .map(|p| rgb_dist_sq(cand, *p))
                    .min()
                    .unwrap_or(u32::MAX);
                let score = u64::from(min_dist).saturating_mul((freq as u64).max(1));
                if score >= best_score {
                    best_score = score;
                    best_cand = Some(cand);
                }
            }
            if let Some(c) = best_cand {
                chosen.push(c);
            } else {
                break;
            }
        }

        // Preserve VOX index 0 as transparent sentinel
        let mut reduced = Vec::with_capacity(chosen.len() + 1);
        reduced.push([0, 0, 0, 0]);
        reduced.extend(chosen);

        for v in &mut doc.voxels {
            let c = old
                .get(usize::from(v.color_index))
                .copied()
                .unwrap_or([200, 200, 200, 255]);
            let mut best_i = 1usize.min(reduced.len().saturating_sub(1));
            let mut best_d = u32::MAX;
            for (idx, p) in reduced.iter().enumerate().skip(1) {
                let d = rgb_dist_sq(c, *p);
                if d < best_d {
                    best_d = d;
                    best_i = idx;
                }
            }
            v.color_index = best_i as u8;
        }
        doc.palette = reduced;
        return doc.palette.len().saturating_sub(1);
    }

    if old.len() <= cap {
        return old.len();
    }
    let mut reduced = Vec::with_capacity(cap);
    reduced.push(old[0]);
    while reduced.len() < cap {
        let mut best_c = old[0];
        let mut best_d = 0u32;
        for &cand in &old {
            let d = reduced.iter().map(|p| rgb_dist_sq(cand, *p)).min().unwrap_or(0);
            if d >= best_d {
                best_d = d;
                best_c = cand;
            }
        }
        reduced.push(best_c);
    }
    doc.palette = reduced;
    doc.palette.len()
}

fn rgb_dist_sq(a: [u8; 4], b: [u8; 4]) -> u32 {
    let dr = i32::from(a[0]) - i32::from(b[0]);
    let dg = i32::from(a[1]) - i32::from(b[1]);
    let db = i32::from(a[2]) - i32::from(b[2]);
    (dr * dr + dg * dg + db * db) as u32
}

fn apply_filter_regions(doc: &mut GameDoc, query: Option<&str>, min_size: Option<u32>) -> usize {
    let q = query.map(str::to_ascii_lowercase).filter(|s| !s.is_empty());
    if !doc.regions.is_empty() {
        doc.regions.retain(|r| {
            if let Some(ms) = min_size
                && r.width < ms
                && r.height < ms
            {
                return false;
            }
            if let Some(needle) = &q
                && !r.name.to_ascii_lowercase().contains(needle)
                && !r.kind.to_ascii_lowercase().contains(needle)
            {
                return false;
            }
            true
        });
        return doc.regions.len();
    }
    if !doc.materials.is_empty() {
        if let Some(needle) = &q {
            doc.materials
                .retain(|m| m.name.to_ascii_lowercase().contains(needle));
        }
        return doc.materials.len();
    }
    if !doc.nodes.is_empty() {
        if let Some(needle) = &q {
            doc.nodes.retain(|n| {
                n.title.to_ascii_lowercase().contains(needle)
                    || n.tags.iter().any(|t| t.to_ascii_lowercase().contains(needle))
            });
        }
        return doc.nodes.len();
    }
    0
}

fn apply_normalize_pbr(doc: &mut GameDoc) -> usize {
    let mut changed = 0usize;
    for mat in &mut doc.materials {
        let mut dirty = false;
        for c in &mut mat.kd {
            let clamped = c.clamp(0.0, 1.0);
            if (clamped - *c).abs() > f64::EPSILON {
                *c = round2(clamped);
                dirty = true;
            }
        }
        for c in &mut mat.ks {
            let clamped = c.clamp(0.0, 1.0);
            if (clamped - *c).abs() > f64::EPSILON {
                *c = round2(clamped);
                dirty = true;
            }
        }
        let op = mat.opacity.clamp(0.0, 1.0);
        if (op - mat.opacity).abs() > f64::EPSILON {
            mat.opacity = round2(op);
            dirty = true;
        }
        let pr = mat.roughness.clamp(0.0, 1.0);
        if (pr - mat.roughness).abs() > f64::EPSILON {
            mat.roughness = round2(pr);
            dirty = true;
        }
        let pm = mat.metallic.clamp(0.0, 1.0);
        if (pm - mat.metallic).abs() > f64::EPSILON {
            mat.metallic = round2(pm);
            dirty = true;
        }
        let ns = mat.ns.clamp(0.0, 1000.0);
        if (ns - mat.ns).abs() > f64::EPSILON {
            mat.ns = round2(ns);
            dirty = true;
        }
        if let Some(ka) = &mut mat.ka {
            for c in ka {
                let clamped = c.clamp(0.0, 1.0);
                if (clamped - *c).abs() > f64::EPSILON {
                    *c = round2(clamped);
                    dirty = true;
                }
            }
        }
        if let Some(ke) = &mut mat.ke {
            for c in ke {
                let clamped = c.clamp(0.0, 1.0);
                if (clamped - *c).abs() > f64::EPSILON {
                    *c = round2(clamped);
                    dirty = true;
                }
            }
        }
        for path in mat.maps.values_mut() {
            if path.contains('\\') {
                *path = path.replace('\\', "/");
                dirty = true;
            }
        }
        if dirty {
            changed += 1;
        }
    }
    changed
}

fn apply_strip_comments(doc: &mut GameDoc) -> usize {
    let removed = doc.comments.len();
    doc.comments.clear();
    removed
}

fn apply_sort(doc: &mut GameDoc, by: &str, descending: bool) {
    match by.to_ascii_lowercase().as_str() {
        "size" => {
            doc.regions
                .sort_by_key(|r| u64::from(r.width) * u64::from(r.height));
            doc.nodes.sort_by_key(|n| n.lines.len());
            doc.layers.sort_by_key(|l| l.tiles.len());
        }
        "id" => {
            doc.regions.sort_by_key(|r| r.id);
            doc.layers.sort_by_key(|l| l.id);
        }
        _ => {
            doc.regions.sort_by_key(|r| r.name.to_ascii_lowercase());
            doc.materials.sort_by_key(|m| m.name.to_ascii_lowercase());
            doc.nodes.sort_by_key(|n| n.title.to_ascii_lowercase());
            doc.layers.sort_by_key(|l| l.name.to_ascii_lowercase());
        }
    }
    if descending {
        doc.regions.reverse();
        doc.materials.reverse();
        doc.nodes.reverse();
        doc.layers.reverse();
    }
}

// ---------------------------------------------------------------------------
// Inspection & Asset Ref / Hidden-Layer Audit
// ---------------------------------------------------------------------------

#[expect(clippy::too_many_lines, reason = "aggregates game asset dimensions, counts, reference audits, and preview items")]
pub(crate) fn build_game_info(doc: &GameDoc) -> GameInfo {
    let hidden_layer_count = doc.layers.iter().filter(|l| !l.visible).count();
    let frame_count = doc.effective_frame_count();
    let bone_count = doc.bones.iter().filter(|b| !b.is_end_site).count();
    let palette_size = if doc.voxels.is_empty() {
        doc.palette.len()
    } else {
        let used: BTreeSet<u8> = doc.voxels.iter().map(|v| v.color_index).collect();
        used.len()
    };

    let mut ref_issues = Vec::new();
    // 1. Yarn broken <<jump>> targets
    if !doc.nodes.is_empty() {
        let titles: BTreeSet<String> = doc.nodes.iter().map(|n| n.title.clone()).collect();
        for node in &doc.nodes {
            for target in &node.jumps {
                if !titles.contains(target) && ref_issues.len() < 16 {
                    ref_issues.push(format!("yarn '{}': missing jump target '{target}'", node.title));
                }
            }
        }
    }
    // 2. Atlas/BMFont regions exceeding page dimensions
    if doc.width > 0 && doc.height > 0 {
        for r in &doc.regions {
            if (r.kind == "sprite" || r.kind == "glyph")
                && (r.x.saturating_add(r.width) > doc.width
                    || r.y.saturating_add(r.height) > doc.height)
                && ref_issues.len() < 16
            {
                ref_issues.push(format!("region '{}': exceeds page {}x{}", r.name, doc.width, doc.height));
            }
        }
    }
    // 3. MTL Windows backslash paths or out-of-range PBR scalars
    for mat in &doc.materials {
        for (slot, path) in &mat.maps {
            if (path.is_empty() || path.contains('\\')) && ref_issues.len() < 16 {
                ref_issues.push(format!("mtl '{}' {slot}: non-portable path '{path}'", mat.name));
            }
        }
        let pbr_oob = mat.kd.iter().any(|&c| !(0.0..=1.0).contains(&c))
            || mat.ks.iter().any(|&c| !(0.0..=1.0).contains(&c))
            || !(0.0..=1.0).contains(&mat.roughness)
            || !(0.0..=1.0).contains(&mat.metallic)
            || !(0.0..=1.0).contains(&mat.opacity);
        if pbr_oob && ref_issues.len() < 16 {
            ref_issues.push(format!(
                "mtl '{}': out-of-range PBR scalar (Pr={:.2}, Pm={:.2}, d={:.2})",
                mat.name, mat.roughness, mat.metallic, mat.opacity
            ));
        }
    }

    let mut preview_items = Vec::new();
    for m in doc.materials.iter().take(24) {
        preview_items.push(GameItemPreview {
            name: truncate_str(&m.name, 36),
            kind: "material".to_owned(),
            detail: format!("Pr={:.2} Pm={:.2} maps={}", m.roughness, m.metallic, m.maps.len()),
            value: m.roughness,
        });
    }
    if preview_items.is_empty() {
        for n in doc.nodes.iter().take(24) {
            preview_items.push(GameItemPreview {
                name: truncate_str(&n.title, 36),
                kind: "dialogue".to_owned(),
                detail: format!("{} lines, {} choices, {} jumps", n.lines.len(), n.choice_count, n.jumps.len()),
                value: n.lines.len() as f64,
            });
        }
    }
    if preview_items.is_empty() {
        for r in doc.regions.iter().take(24) {
            preview_items.push(GameItemPreview {
                name: truncate_str(&r.name, 36),
                kind: r.kind.clone(),
                detail: format!("{}x{} @ ({},{})", r.width, r.height, r.x, r.y),
                value: f64::from(r.width.saturating_mul(r.height)),
            });
        }
    }
    if preview_items.is_empty() {
        for l in doc.layers.iter().take(24) {
            preview_items.push(GameItemPreview {
                name: truncate_str(&l.name, 36),
                kind: if l.visible { "layer".to_owned() } else { "hidden".to_owned() },
                detail: format!("{}x{} ({} tiles)", l.width, l.height, l.tiles.len()),
                value: l.tiles.len() as f64,
            });
        }
    }
    if preview_items.is_empty() {
        for b in doc.bones.iter().filter(|b| !b.is_end_site).take(24) {
            preview_items.push(GameItemPreview {
                name: truncate_str(&b.name, 36),
                kind: "bone".to_owned(),
                detail: format!("offset ({:.1}, {:.1}, {:.1})", b.offset[0], b.offset[1], b.offset[2]),
                value: b.channels.len() as f64,
            });
        }
    }
    if preview_items.is_empty() && !doc.voxels.is_empty() {
        preview_items.push(GameItemPreview {
            name: format!("{}x{}x{} Voxels", doc.width, doc.height, doc.depth),
            kind: "voxel".to_owned(),
            detail: format!("{} voxels, {} palette colors", doc.voxels.len(), palette_size),
            value: doc.voxels.len() as f64,
        });
    }

    let dimensions = if doc.depth > 0 {
        vec![doc.width, doc.height, doc.depth]
    } else if doc.width > 0 || doc.height > 0 {
        vec![doc.width, doc.height]
    } else {
        Vec::new()
    };

    GameInfo {
        game_kind: doc.game_kind.clone(),
        dimensions,
        voxel_count: doc.voxels.len(),
        bone_count,
        frame_count,
        fps: if doc.fps > 0.0 { Some(doc.fps) } else { None },
        layer_count: doc.layers.len(),
        hidden_layer_count,
        region_count: doc.regions.len(),
        material_count: doc.materials.len(),
        node_count: doc.nodes.len(),
        palette_size,
        ref_issues,
        preview_items,
    }
}

// ---------------------------------------------------------------------------
// Encoders Across All 9 Game Formats + JSON, CSV, Markdown, HTML, SVG, PNG
// ---------------------------------------------------------------------------

fn encode_game(doc: &GameDoc, target: Format) -> Result<Vec<u8>> {
    let info = build_game_info(doc);
    match target {
        Format::Vox => Ok(encode_vox(doc)),
        Format::Bvh => Ok(encode_bvh(doc)),
        Format::Tmx => Ok(encode_tmx(doc)),
        Format::Ldtk => Ok(encode_ldtk(doc)),
        Format::Aseprite => Ok(encode_aseprite(doc)),
        Format::Bmfont => Ok(encode_bmfont(doc)),
        Format::Atlas => Ok(encode_atlas(doc)),
        Format::Mtl => Ok(encode_mtl(doc)),
        Format::Yarn => Ok(encode_yarn(doc)),
        Format::JsonData => Ok(encode_json_report(doc, &info).into_bytes()),
        Format::Csv => Ok(encode_csv_report(doc).into_bytes()),
        Format::Markdown => Ok(encode_markdown_report(doc, &info).into_bytes()),
        Format::Html => Ok(encode_html_report(doc, &info).into_bytes()),
        Format::Svg => Ok(render_game_svg(doc, &info).into_bytes()),
        Format::Png => {
            let svg = render_game_svg(doc, &info);
            let res = crate::engines::svg::process(svg.as_bytes(), Format::Png, &[], None)?;
            Ok(res.0)
        }
        _ => Err(Error::UnsupportedConversion {
            from: doc.game_kind.clone(),
            to: target.to_string(),
        }),
    }
}

fn push_vox_chunk(out: &mut Vec<u8>, id: [u8; 4], content: &[u8], children: &[u8]) {
    out.extend_from_slice(&id);
    out.extend_from_slice(&(content.len() as u32).to_le_bytes());
    out.extend_from_slice(&(children.len() as u32).to_le_bytes());
    out.extend_from_slice(content);
    out.extend_from_slice(children);
}

fn encode_vox(doc: &GameDoc) -> Vec<u8> {
    let voxels: Vec<GameVoxel> = if doc.voxels.is_empty() {
        vec![
            GameVoxel { x: 0, y: 0, z: 0, color_index: 1 },
            GameVoxel { x: 1, y: 0, z: 0, color_index: 2 },
            GameVoxel { x: 0, y: 1, z: 0, color_index: 3 },
            GameVoxel { x: 0, y: 0, z: 1, color_index: 4 },
        ]
    } else {
        doc.voxels.clone()
    };
    let sx = doc.width.max(voxels.iter().map(|v| u32::from(v.x) + 1).max().unwrap_or(2)).clamp(1, 255);
    let sy = doc.depth.max(voxels.iter().map(|v| u32::from(v.y) + 1).max().unwrap_or(2)).clamp(1, 255);
    let sz = doc.height.max(voxels.iter().map(|v| u32::from(v.z) + 1).max().unwrap_or(2)).clamp(1, 255);

    let mut children = Vec::new();
    let mut size_buf = Vec::with_capacity(12);
    size_buf.extend_from_slice(&sx.to_le_bytes());
    size_buf.extend_from_slice(&sy.to_le_bytes());
    size_buf.extend_from_slice(&sz.to_le_bytes());
    push_vox_chunk(&mut children, *b"SIZE", &size_buf, &[]);

    let mut xyzi = Vec::with_capacity(4 + voxels.len() * 4);
    xyzi.extend_from_slice(&(voxels.len() as u32).to_le_bytes());
    for v in &voxels {
        xyzi.extend_from_slice(&[v.x, v.y, v.z, v.color_index.max(1)]);
    }
    push_vox_chunk(&mut children, *b"XYZI", &xyzi, &[]);

    let pal = if doc.palette.is_empty() {
        default_vox_palette()
    } else {
        doc.palette.clone()
    };
    let mut rgba = Vec::with_capacity(1024);
    for i in 1..=255usize {
        let c = pal.get(i).copied().unwrap_or([128, 128, 128, 255]);
        rgba.extend_from_slice(&c);
    }
    rgba.extend_from_slice(&[0, 0, 0, 0]);
    push_vox_chunk(&mut children, *b"RGBA", &rgba, &[]);

    let mut out = Vec::with_capacity(20 + children.len());
    out.extend_from_slice(b"VOX ");
    out.extend_from_slice(&150u32.to_le_bytes());
    push_vox_chunk(&mut out, *b"MAIN", &[], &children);
    out
}

fn encode_bvh(doc: &GameDoc) -> Vec<u8> {
    let bones: Vec<GameBone> = if doc.bones.is_empty() {
        vec![
            GameBone {
                name: "Hips".to_owned(),
                parent: None,
                offset: [0.0, 0.0, 0.0],
                channels: vec![
                    "Xposition".to_owned(),
                    "Yposition".to_owned(),
                    "Zposition".to_owned(),
                    "Zrotation".to_owned(),
                    "Xrotation".to_owned(),
                    "Yrotation".to_owned(),
                ],
                is_end_site: false,
            },
            GameBone {
                name: "EndSite".to_owned(),
                parent: Some(0),
                offset: [0.0, 10.0, 0.0],
                channels: Vec::new(),
                is_end_site: true,
            },
        ]
    } else {
        doc.bones.clone()
    };

    let mut out = String::from("HIERARCHY\n");
    let roots: Vec<usize> = bones
        .iter()
        .enumerate()
        .filter_map(|(i, b)| b.parent.is_none().then_some(i))
        .collect();
    if roots.is_empty() {
        write_bvh_bone(&bones, 0, 0, &mut out);
    } else {
        for r in roots {
            write_bvh_bone(&bones, r, 0, &mut out);
        }
    }
    let total_ch: usize = bones.iter().map(|b| b.channels.len()).sum();
    let frame_width = total_ch.max(1);
    let frames: Vec<Vec<f64>> = if doc.motion_frames.is_empty() {
        vec![vec![0.0; total_ch.max(6)]]
    } else {
        doc.motion_frames
            .iter()
            .map(|row| {
                let mut norm = row.iter().copied().take(frame_width).collect::<Vec<_>>();
                while norm.len() < frame_width {
                    norm.push(0.0);
                }
                norm
            })
            .collect()
    };
    let fps = if doc.fps > 0.0 { doc.fps } else { 30.0 };
    let _ = writeln!(out, "MOTION\nFrames: {}\nFrame Time: {:.6}", frames.len(), 1.0 / fps);
    for row in &frames {
        let line: Vec<String> = row.iter().map(|v| format!("{v:.3}")).collect();
        out.push_str(&line.join(" "));
        out.push('\n');
    }
    out.into_bytes()
}

fn write_bvh_bone(bones: &[GameBone], idx: usize, depth: usize, out: &mut String) {
    let Some(b) = bones.get(idx) else {
        return;
    };
    let indent = "  ".repeat(depth);
    if b.is_end_site {
        let _ = writeln!(
            out,
            "{indent}End Site\n{indent}{{\n{indent}  OFFSET {:.3} {:.3} {:.3}\n{indent}}}",
            b.offset[0], b.offset[1], b.offset[2]
        );
        return;
    }
    let kw = if depth == 0 { "ROOT" } else { "JOINT" };
    let _ = writeln!(out, "{indent}{kw} {}\n{indent}{{", b.name);
    let _ = writeln!(
        out,
        "{indent}  OFFSET {:.3} {:.3} {:.3}",
        b.offset[0], b.offset[1], b.offset[2]
    );
    if !b.channels.is_empty() {
        let _ = writeln!(
            out,
            "{indent}  CHANNELS {} {}",
            b.channels.len(),
            b.channels.join(" ")
        );
    }
    for (ci, child) in bones.iter().enumerate() {
        if child.parent == Some(idx) {
            write_bvh_bone(bones, ci, depth + 1, out);
        }
    }
    let _ = writeln!(out, "{indent}}}");
}

fn encode_tmx(doc: &GameDoc) -> Vec<u8> {
    let w = doc.width.clamp(1, 256);
    let h = doc.height.clamp(1, 256);
    let tw = doc.tile_width.max(1);
    let th = doc.tile_height.max(1);
    let orient = doc
        .metadata
        .get("tmx.orientation")
        .map_or("orthogonal", String::as_str);
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<map version=\"1.10\" orientation=\"{}\" width=\"{w}\" height=\"{h}\" tilewidth=\"{tw}\" tileheight=\"{th}\">\n",
        xml_escape(orient)
    );
    for c in &doc.comments {
        let _ = writeln!(out, "  <!-- {} -->", c.replace("--", "- -"));
    }
    if let Some(ts) = doc.metadata.get("tmx.tileset") {
        let _ = writeln!(out, "  <tileset firstgid=\"1\" source=\"{}\"/>", xml_escape(ts));
    }
    let layers: Vec<GameLayer> = if doc.layers.is_empty() {
        vec![GameLayer {
            id: 1,
            name: "Ground".to_owned(),
            width: w,
            height: h,
            visible: true,
            opacity: 1.0,
            tiles: vec![1; (w as usize).min(16) * (h as usize).min(16)],
        }]
    } else {
        doc.layers.clone()
    };
    for l in &layers {
        let vis = if l.visible { "" } else { " visible=\"0\"" };
        let opac = if (l.opacity - 1.0).abs() > 0.005 {
            format!(" opacity=\"{:.2}\"", l.opacity.clamp(0.0, 1.0))
        } else {
            String::new()
        };
        let _ = writeln!(
            out,
            "  <layer id=\"{}\" name=\"{}\" width=\"{}\" height=\"{}\"{vis}{opac}>\n    <data encoding=\"csv\">",
            l.id,
            xml_escape(&l.name),
            l.width.max(1),
            l.height.max(1)
        );
        let lw = l.width.max(1) as usize;
        let rows: Vec<String> = l
            .tiles
            .chunks(lw)
            .map(|r| r.iter().map(u32::to_string).collect::<Vec<_>>().join(","))
            .collect();
        out.push_str(&rows.join(",\n"));
        out.push_str("\n    </data>\n  </layer>\n");
    }
    if !doc.regions.is_empty() {
        out.push_str("  <objectgroup id=\"99\" name=\"Entities\">\n");
        for r in &doc.regions {
            let ty = if r.entity_type.is_empty() {
                String::new()
            } else {
                format!(" type=\"{}\"", xml_escape(&r.entity_type))
            };
            let _ = writeln!(
                out,
                "    <object id=\"{}\" name=\"{}\"{ty} x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/>",
                r.id,
                xml_escape(&r.name),
                r.x,
                r.y,
                r.width,
                r.height
            );
        }
        out.push_str("  </objectgroup>\n");
    }
    out.push_str("</map>\n");
    out.into_bytes()
}

fn encode_ldtk(doc: &GameDoc) -> Vec<u8> {
    let gs = doc.tile_width.max(8);
    let cw = doc.width.clamp(1, 256);
    let ch = doc.height.clamp(1, 256);
    let layer_instances: Vec<JsonValue> = doc
        .layers
        .iter()
        .map(|l| {
            json!({
                "__identifier": l.name,
                "__type": "IntGrid",
                "__cWid": l.width.max(1),
                "__cHei": l.height.max(1),
                "__gridSize": gs,
                "__opacity": l.opacity,
                "visible": l.visible,
                "intGridCsv": l.tiles,
                "entityInstances": [],
            })
        })
        .collect();
    let ent_instances: Vec<JsonValue> = doc
        .regions
        .iter()
        .map(|r| {
            json!({
                "__identifier": r.name,
                "px": [r.x, r.y],
                "width": r.width,
                "height": r.height,
            })
        })
        .collect();
    let mut all_layers = layer_instances;
    if !ent_instances.is_empty() || all_layers.is_empty() {
        all_layers.push(json!({
            "__identifier": "Entities",
            "__type": "Entities",
            "__cWid": cw,
            "__cHei": ch,
            "__gridSize": gs,
            "__opacity": 1.0,
            "visible": true,
            "intGridCsv": [],
            "entityInstances": ent_instances,
        }));
    }
    let root = json!({
        "jsonVersion": doc.metadata.get("ldtk.version").map_or("1.5.3", String::as_str),
        "defaultGridSize": gs,
        "levels": [{
            "identifier": doc.metadata.get("ldtk.level").map_or("Level_0", String::as_str),
            "pxWid": cw * gs,
            "pxHei": ch * gs,
            "layerInstances": all_layers,
        }]
    });
    serde_json::to_string_pretty(&root)
        .unwrap_or_else(|_| "{}".to_owned())
        .into_bytes()
}

#[expect(clippy::too_many_lines, reason = "encodes Aseprite 128-byte binary header, layer (0x2004), tag (0x2018), and palette (0x2019) chunks")]
fn encode_aseprite(doc: &GameDoc) -> Vec<u8> {
    let w = doc.width.clamp(1, 4096) as u16;
    let h = doc.height.clamp(1, 4096) as u16;
    let color_depth: u16 = doc
        .metadata
        .get("aseprite.color_depth")
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|&d| matches!(d, 8 | 16 | 32))
        .unwrap_or(32);
    let durations: Vec<u16> = if doc.frame_durations_ms.is_empty() {
        vec![100]
    } else {
        doc.frame_durations_ms.clone()
    };
    let pal = if doc.palette.is_empty() {
        vec![[15, 23, 42, 255], [56, 189, 248, 255], [52, 211, 153, 255], [248, 113, 113, 255]]
    } else {
        doc.palette.clone()
    };

    let mut frames_buf = Vec::new();
    for (fidx, &dur) in durations.iter().enumerate() {
        let mut chunks_buf = Vec::new();
        let mut chunk_count = 0u32;
        if fidx == 0 {
            // Layer chunks (0x2004)
            let layers: Vec<GameLayer> = if doc.layers.is_empty() {
                vec![GameLayer {
                    id: 1,
                    name: "Sprite".to_owned(),
                    width: u32::from(w),
                    height: u32::from(h),
                    visible: true,
                    opacity: 1.0,
                    tiles: Vec::new(),
                }]
            } else {
                doc.layers.clone()
            };
            for l in &layers {
                let nb = l.name.as_bytes();
                let mut data = Vec::with_capacity(18 + nb.len());
                let flags = u16::from(l.visible);
                data.extend_from_slice(&flags.to_le_bytes());
                data.extend_from_slice(&0u16.to_le_bytes()); // normal layer
                data.extend_from_slice(&0u16.to_le_bytes()); // child level
                data.extend_from_slice(&0u16.to_le_bytes());
                data.extend_from_slice(&0u16.to_le_bytes());
                data.extend_from_slice(&0u16.to_le_bytes()); // blend
                data.push(0); // reserved
                data.push((l.opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
                data.extend_from_slice(&[0u8; 2]);
                data.extend_from_slice(&(nb.len() as u16).to_le_bytes());
                data.extend_from_slice(nb);
                let csize = (6 + data.len()) as u32;
                chunks_buf.extend_from_slice(&csize.to_le_bytes());
                chunks_buf.extend_from_slice(&0x2004u16.to_le_bytes());
                chunks_buf.extend_from_slice(&data);
                chunk_count += 1;
            }
            // Tags chunk (0x2018)
            if !doc.tags.is_empty() {
                let tags_slice = &doc.tags[..doc.tags.len().min(256)];
                let mut tdata = Vec::with_capacity(10 + tags_slice.len() * 28);
                tdata.extend_from_slice(&(tags_slice.len() as u16).to_le_bytes());
                tdata.extend_from_slice(&[0u8; 8]);
                for (name, from, to) in tags_slice {
                    let nb = name.as_bytes();
                    tdata.extend_from_slice(&from.to_le_bytes());
                    tdata.extend_from_slice(&to.to_le_bytes());
                    tdata.push(0); // loop direction: forward
                    tdata.extend_from_slice(&0u16.to_le_bytes()); // repeat count
                    tdata.extend_from_slice(&[0u8; 6]); // reserved
                    tdata.extend_from_slice(&[56, 189, 248]); // RGB tag color
                    tdata.push(0); // extra zero byte
                    tdata.extend_from_slice(&(nb.len().min(usize::from(u16::MAX)) as u16).to_le_bytes());
                    tdata.extend_from_slice(&nb[..nb.len().min(usize::from(u16::MAX))]);
                }
                let tsize = (6 + tdata.len()) as u32;
                chunks_buf.extend_from_slice(&tsize.to_le_bytes());
                chunks_buf.extend_from_slice(&0x2018u16.to_le_bytes());
                chunks_buf.extend_from_slice(&tdata);
                chunk_count += 1;
            }
            // Palette chunk (0x2019)
            let pcount = pal.len().min(256);
            let mut pdata = Vec::with_capacity(20 + pcount * 6);
            pdata.extend_from_slice(&(pcount as u32).to_le_bytes());
            pdata.extend_from_slice(&0u32.to_le_bytes());
            pdata.extend_from_slice(&((pcount.saturating_sub(1)) as u32).to_le_bytes());
            pdata.extend_from_slice(&[0u8; 8]);
            for c in &pal[..pcount] {
                pdata.extend_from_slice(&0u16.to_le_bytes());
                pdata.extend_from_slice(c);
            }
            let psize = (6 + pdata.len()) as u32;
            chunks_buf.extend_from_slice(&psize.to_le_bytes());
            chunks_buf.extend_from_slice(&0x2019u16.to_le_bytes());
            chunks_buf.extend_from_slice(&pdata);
            chunk_count += 1;
        }
        let fsize = (16 + chunks_buf.len()) as u32;
        frames_buf.extend_from_slice(&fsize.to_le_bytes());
        frames_buf.extend_from_slice(&0xF1FAu16.to_le_bytes());
        frames_buf.extend_from_slice(&(chunk_count.min(0xFFFE) as u16).to_le_bytes());
        frames_buf.extend_from_slice(&dur.to_le_bytes());
        frames_buf.extend_from_slice(&[0u8; 2]);
        frames_buf.extend_from_slice(&chunk_count.to_le_bytes());
        frames_buf.extend_from_slice(&chunks_buf);
    }

    let total_size = (128 + frames_buf.len()) as u32;
    let mut hdr = vec![0u8; 128];
    hdr[0..4].copy_from_slice(&total_size.to_le_bytes());
    hdr[4..6].copy_from_slice(&0xA5E0u16.to_le_bytes());
    hdr[6..8].copy_from_slice(&(durations.len() as u16).to_le_bytes());
    hdr[8..10].copy_from_slice(&w.to_le_bytes());
    hdr[10..12].copy_from_slice(&h.to_le_bytes());
    hdr[12..14].copy_from_slice(&color_depth.to_le_bytes());
    hdr[18..20].copy_from_slice(&durations[0].to_le_bytes());
    hdr.extend_from_slice(&frames_buf);
    hdr
}

fn encode_bmfont(doc: &GameDoc) -> Vec<u8> {
    let face = doc.metadata.get("bmfont.face").map_or("Export2Pixel", String::as_str);
    let size = doc.metadata.get("bmfont.size").map_or("16", String::as_str);
    let padding = doc.metadata.get("bmfont.padding").map_or("0,0,0,0", String::as_str);
    let spacing = doc.metadata.get("bmfont.spacing").map_or("1,1", String::as_str);
    let lh = doc.metadata.get("bmfont.lineHeight").map_or("20", String::as_str);
    let base = doc.metadata.get("bmfont.base").map_or("14", String::as_str);
    let page = doc.metadata.get("bmfont.page").map_or("atlas_0.png", String::as_str);
    let sw = doc.width.max(128);
    let sh = doc.height.max(128);
    let mut out = format!(
        "info face=\"{face}\" size={size} bold=0 italic=0 charset=\"\" unicode=1 stretchH=100 smooth=1 aa=1 padding={padding} spacing={spacing}\n\
         common lineHeight={lh} base={base} scaleW={sw} scaleH={sh} pages=1 packed=0\n\
         page id=0 file=\"{page}\"\n\
         chars count={}\n",
        doc.regions.len()
    );
    for r in &doc.regions {
        let _ = writeln!(
            out,
            "char id={} x={} y={} width={} height={} xoffset={} yoffset={} xadvance={} page=0 chnl=15",
            r.id,
            r.x,
            r.y,
            r.width,
            r.height,
            r.xoffset,
            r.yoffset,
            if r.xadvance > 0 { r.xadvance } else { r.width as i32 }
        );
    }
    if !doc.kernings.is_empty() {
        let _ = writeln!(out, "kernings count={}", doc.kernings.len());
        for &(a, b, amt) in &doc.kernings {
            let _ = writeln!(out, "kerning first={a} second={b} amount={amt}");
        }
    }
    out.into_bytes()
}

fn encode_atlas(doc: &GameDoc) -> Vec<u8> {
    let page = doc.metadata.get("atlas.page").map_or("sprites.png", String::as_str);
    let fmt = doc.metadata.get("atlas.format").map_or("RGBA8888", String::as_str);
    let filter = doc.metadata.get("atlas.filter").map_or("Linear,Linear", String::as_str);
    let repeat = doc.metadata.get("atlas.repeat").map_or("none", String::as_str);
    let sw = doc.width.max(128);
    let sh = doc.height.max(128);
    let mut out = format!(
        "\n{page}\nsize: {sw},{sh}\nformat: {fmt}\nfilter: {filter}\nrepeat: {repeat}\n"
    );
    let regs: Vec<GameRegion> = if doc.regions.is_empty() {
        vec![GameRegion {
            name: "frame_0".to_owned(),
            id: 1,
            x: 0,
            y: 0,
            width: 32,
            height: 32,
            xoffset: 0,
            yoffset: 0,
            xadvance: 32,
            rotated: false,
            index: -1,
            kind: "sprite".to_owned(),
            entity_type: String::new(),
        }]
    } else {
        doc.regions.clone()
    };
    for r in &regs {
        let _ = writeln!(
            out,
            "{}\n  rotate: {}\n  xy: {}, {}\n  size: {}, {}\n  orig: {}, {}\n  offset: {}, {}\n  index: {}",
            r.name, r.rotated, r.x, r.y, r.width, r.height, r.width, r.height, r.xoffset, r.yoffset, r.index
        );
    }
    out.into_bytes()
}

fn encode_mtl(doc: &GameDoc) -> Vec<u8> {
    let mut out = String::new();
    for c in &doc.comments {
        let _ = writeln!(out, "# {c}");
    }
    let mats: Vec<GameMaterial> = if doc.materials.is_empty() {
        vec![GameMaterial {
            name: "DefaultPBR".to_owned(),
            ka: None,
            kd: [0.8, 0.8, 0.8],
            ks: [0.5, 0.5, 0.5],
            ke: None,
            ns: 64.0,
            ni: None,
            illum: None,
            opacity: 1.0,
            roughness: 0.5,
            metallic: 0.0,
            maps: BTreeMap::new(),
        }]
    } else {
        doc.materials.clone()
    };
    for m in &mats {
        let _ = writeln!(out, "newmtl {}", m.name);
        if let Some([ka0, ka1, ka2]) = m.ka {
            let _ = writeln!(out, "Ka {ka0:.4} {ka1:.4} {ka2:.4}");
        }
        let _ = writeln!(out, "Kd {:.4} {:.4} {:.4}", m.kd[0], m.kd[1], m.kd[2]);
        let _ = writeln!(out, "Ks {:.4} {:.4} {:.4}", m.ks[0], m.ks[1], m.ks[2]);
        if let Some([ke0, ke1, ke2]) = m.ke {
            let _ = writeln!(out, "Ke {ke0:.4} {ke1:.4} {ke2:.4}");
        }
        let _ = writeln!(out, "Ns {:.2}", m.ns);
        if let Some(ni) = m.ni {
            let _ = writeln!(out, "Ni {ni:.4}");
        }
        if let Some(illum) = m.illum {
            let _ = writeln!(out, "illum {illum}");
        }
        let _ = writeln!(out, "d {:.4}", m.opacity);
        let _ = writeln!(out, "Pr {:.4}", m.roughness);
        let _ = writeln!(out, "Pm {:.4}", m.metallic);
        for (slot, path) in &m.maps {
            let _ = writeln!(out, "{slot} {path}");
        }
        out.push('\n');
    }
    out.into_bytes()
}

fn encode_yarn(doc: &GameDoc) -> Vec<u8> {
    let mut out = String::new();
    for c in &doc.comments {
        let _ = writeln!(out, "// {c}");
    }
    let nodes: Vec<GameDialogueNode> = if doc.nodes.is_empty() {
        vec![GameDialogueNode {
            title: "Start".to_owned(),
            tags: vec!["generated".to_owned()],
            position: None,
            lines: vec![format!("System: Exported {} asset.", doc.game_kind)],
            jumps: Vec::new(),
            choice_count: 0,
        }]
    } else {
        doc.nodes.clone()
    };
    for n in &nodes {
        let _ = writeln!(out, "title: {}", n.title);
        if !n.tags.is_empty() {
            let _ = writeln!(out, "tags: {}", n.tags.join(" "));
        }
        if let Some(pos) = &n.position {
            let _ = writeln!(out, "position: {pos}");
        }
        out.push_str("---\n");
        for l in &n.lines {
            out.push_str(l);
            out.push('\n');
        }
        out.push_str("===\n\n");
    }
    out.into_bytes()
}

fn encode_json_report(doc: &GameDoc, info: &GameInfo) -> String {
    let payload = json!({
        "summary": info,
        "metadata": doc.metadata,
        "layers": doc.layers.iter().map(|l| json!({
            "id": l.id,
            "name": l.name,
            "visible": l.visible,
            "width": l.width,
            "height": l.height,
            "tile_count": l.tiles.len(),
        })).collect::<Vec<_>>(),
        "regions": doc.regions.iter().take(128).map(|r| json!({
            "name": r.name,
            "kind": r.kind,
            "x": r.x,
            "y": r.y,
            "width": r.width,
            "height": r.height,
        })).collect::<Vec<_>>(),
        "materials": doc.materials.iter().map(|m| json!({
            "name": m.name,
            "kd": m.kd,
            "roughness": m.roughness,
            "metallic": m.metallic,
            "maps": m.maps,
        })).collect::<Vec<_>>(),
        "nodes": doc.nodes.iter().map(|n| json!({
            "title": n.title,
            "tags": n.tags,
            "lines": n.lines.len(),
            "choices": n.choice_count,
            "jumps": n.jumps,
        })).collect::<Vec<_>>(),
        "animation_tags": doc.tags.iter().map(|(name, from, to)| json!({
            "name": name,
            "from_frame": from,
            "to_frame": to,
        })).collect::<Vec<_>>(),
    });
    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_owned())
}

fn encode_csv_report(doc: &GameDoc) -> String {
    if !doc.regions.is_empty() {
        let mut out = String::from("name,kind,x,y,width,height,rotated\n");
        for r in &doc.regions {
            let _ = writeln!(
                out,
                "{},{},{},{},{},{},{}",
                csv_cell(&r.name),
                csv_cell(&r.kind),
                r.x,
                r.y,
                r.width,
                r.height,
                r.rotated
            );
        }
        return out;
    }
    if !doc.materials.is_empty() {
        let mut out = String::from("material,r,g,b,roughness,metallic,opacity,maps\n");
        for m in &doc.materials {
            let _ = writeln!(
                out,
                "{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{}",
                csv_cell(&m.name),
                m.kd[0],
                m.kd[1],
                m.kd[2],
                m.roughness,
                m.metallic,
                m.opacity,
                m.maps.len()
            );
        }
        return out;
    }
    if !doc.nodes.is_empty() {
        let mut out = String::from("title,lines,choices,jumps\n");
        for n in &doc.nodes {
            let _ = writeln!(
                out,
                "{},{},{},{}",
                csv_cell(&n.title),
                n.lines.len(),
                n.choice_count,
                csv_cell(&n.jumps.join(";"))
            );
        }
        return out;
    }
    let mut out = String::from("x,y,z,color_index\n");
    for v in doc.voxels.iter().take(2048) {
        let _ = writeln!(out, "{},{},{},{}", v.x, v.y, v.z, v.color_index);
    }
    out
}

fn encode_markdown_report(doc: &GameDoc, info: &GameInfo) -> String {
    let mut out = format!("# {} Asset Report\n\n", info.game_kind);
    let dims = if info.dimensions.is_empty() {
        "-".to_owned()
    } else {
        info.dimensions
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join("x")
    };
    let _ = writeln!(
        out,
        "- **Dimensions:** {dims}\n- **Voxels / Bones / Frames:** {} / {} / {}\n- **Layers (Hidden) / Regions:** {} ({}) / {}\n- **Materials / Dialogue Nodes:** {} / {}\n- **Ref Issues:** {}\n",
        info.voxel_count,
        info.bone_count,
        info.frame_count,
        info.layer_count,
        info.hidden_layer_count,
        info.region_count,
        info.material_count,
        info.node_count,
        info.ref_issues.len()
    );
    if !doc.materials.is_empty() {
        out.push_str("\n## Materials\n| Name | Roughness | Metallic | Opacity | Maps |\n|---|---:|---:|---:|---:|\n");
        for m in doc.materials.iter().take(32) {
            let _ = writeln!(
                out,
                "| {} | {:.2} | {:.2} | {:.2} | {} |",
                m.name, m.roughness, m.metallic, m.opacity, m.maps.len()
            );
        }
    }
    out
}

fn encode_html_report(doc: &GameDoc, info: &GameInfo) -> String {
    let svg = render_game_svg(doc, info);
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title><style>body{{font-family:system-ui,sans-serif;background:#0f172a;color:#e2e8f0;margin:24px}}</style></head><body><h1>{} Report</h1>{svg}</body></html>",
        xml_escape(&info.game_kind),
        xml_escape(&info.game_kind)
    )
}

/// Renders a dark-slate game dev dashboard (`#game-chart`, `#game-stage-panel`, `#game-audit-panel`).
#[expect(
    clippy::too_many_lines,
    reason = "renders isometric voxels, BVH skeleton rig, tilemap/atlas layout, PBR material swatches, or Yarn node graph"
)]
pub(crate) fn render_game_svg(doc: &GameDoc, info: &GameInfo) -> String {
    let mut svg = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 560\" width=\"960\" height=\"560\" id=\"game-chart\">\n  <rect width=\"960\" height=\"560\" rx=\"14\" fill=\"#0f172a\"/>\n",
    );
    let _ = writeln!(
        svg,
        "  <text x=\"28\" y=\"38\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"20\" font-weight=\"700\">{} Pipeline Inspector</text>",
        xml_escape(&info.game_kind)
    );
    let _ = writeln!(
        svg,
        "  <text x=\"28\" y=\"60\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"12\">{} voxels | {} bones | {} frames | {} layers ({} hidden) | {} regions | {} issues</text>",
        info.voxel_count,
        info.bone_count,
        info.frame_count,
        info.layer_count,
        info.hidden_layer_count,
        info.region_count,
        info.ref_issues.len()
    );

    // Left stage viewport (#game-stage-panel)
    svg.push_str("  <g id=\"game-stage-panel\">\n");
    svg.push_str("    <rect x=\"28\" y=\"84\" width=\"600\" height=\"444\" rx=\"10\" fill=\"#1e293b\"/>\n");

    if !doc.voxels.is_empty() {
        svg.push_str("    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">Isometric 3D Voxel Projection</text>\n");
        let max_dim = f64::from(doc.width.max(doc.height).max(doc.depth).max(1));
        let step = (150.0 / max_dim).clamp(3.0, 26.0);
        let mut sorted: Vec<&GameVoxel> = doc.voxels.iter().take(1024).collect();
        sorted.sort_by_key(|v| (u32::from(v.x) + u32::from(v.y), u32::from(v.z)));
        let cx = 328.0;
        let cy = 372.0;
        let dx = step * 0.866;
        let dy = step * 0.5;
        for v in sorted {
            let fx = f64::from(v.x) - f64::from(doc.width) * 0.5;
            let fy = f64::from(v.y) - f64::from(doc.depth) * 0.5;
            let fz = f64::from(v.z);
            let px = cx + (fx - fy) * dx;
            let py = cy + (fx + fy) * dy - fz * step;
            let c = doc
                .palette
                .get(usize::from(v.color_index))
                .copied()
                .unwrap_or([56, 189, 248, 255]);
            let (tr, tg, tb) = (c[0], c[1], c[2]);
            let (lr, lg, lb) = (
                (f64::from(tr) * 0.78) as u8,
                (f64::from(tg) * 0.78) as u8,
                (f64::from(tb) * 0.78) as u8,
            );
            let (rr, rg, rb) = (
                (f64::from(tr) * 0.56) as u8,
                (f64::from(tg) * 0.56) as u8,
                (f64::from(tb) * 0.56) as u8,
            );
            // Top diamond face
            let _ = writeln!(
                svg,
                "    <polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"rgb({tr},{tg},{tb})\" stroke=\"#0f172a\" stroke-width=\"0.4\"/>",
                px,
                py - step,
                px + dx,
                py - dy,
                px,
                py,
                px - dx,
                py - dy
            );
            // Left shaded face
            let _ = writeln!(
                svg,
                "    <polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"rgb({lr},{lg},{lb})\" stroke=\"#0f172a\" stroke-width=\"0.4\"/>",
                px - dx,
                py - dy,
                px,
                py,
                px,
                py + step,
                px - dx,
                py + dy
            );
            // Right shaded face
            let _ = writeln!(
                svg,
                "    <polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"rgb({rr},{rg},{rb})\" stroke=\"#0f172a\" stroke-width=\"0.4\"/>",
                px,
                py,
                px + dx,
                py - dy,
                px + dx,
                py + dy,
                px,
                py + step
            );
        }
        // Palette strip (#game-palette-bar)
        svg.push_str("    <g id=\"game-palette-bar\">\n");
        for (i, c) in doc.palette.iter().skip(1).take(16).enumerate() {
            let sx = 46.0 + (i as f64) * 34.0;
            let _ = writeln!(
                svg,
                "      <rect x=\"{sx:.1}\" y=\"498\" width=\"28\" height=\"14\" rx=\"3\" fill=\"rgb({},{},{})\"/>",
                c[0], c[1], c[2]
            );
        }
        svg.push_str("    </g>\n");
    } else if !doc.bones.is_empty() {
        let _ = writeln!(
            svg,
            "    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">Skeletal Mocap Rig Preview ({} frames @ {:.1} fps)</text>",
            info.frame_count, doc.fps
        );
        let mut world = vec![[0.0f64; 3]; doc.bones.len()];
        for (i, b) in doc.bones.iter().enumerate() {
            if let Some(p) = b.parent
                && p < i
            {
                world[i] = [
                    world[p][0] + b.offset[0],
                    world[p][1] + b.offset[1],
                    world[p][2] + b.offset[2],
                ];
            } else {
                world[i] = b.offset;
            }
        }
        let max_span = world
            .iter()
            .flat_map(|p| [p[0].abs(), p[1].abs()])
            .fold(1.0_f64, f64::max);
        let scale = 150.0 / max_span;
        let ox = 328.0;
        let oy = 350.0;
        // Ground horizon reference line
        let _ = writeln!(
            svg,
            "    <line x1=\"72\" y1=\"{oy:.1}\" x2=\"584\" y2=\"{oy:.1}\" stroke=\"#334155\" stroke-width=\"1\" stroke-dasharray=\"4 4\"/>"
        );
        let mut labeled = 0usize;
        for (i, b) in doc.bones.iter().enumerate() {
            let x2 = ox + world[i][0] * scale;
            let y2 = oy - world[i][1] * scale;
            if let Some(p) = b.parent
                && p < i
            {
                let x1 = ox + world[p][0] * scale;
                let y1 = oy - world[p][1] * scale;
                let _ = writeln!(
                    svg,
                    "    <line x1=\"{x1:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" stroke=\"#38bdf8\" stroke-width=\"2.4\"/>"
                );
            }
            let fill = if b.is_end_site { "#fbbf24" } else { "#34d399" };
            let _ = writeln!(
                svg,
                "    <circle cx=\"{x2:.1}\" cy=\"{y2:.1}\" r=\"4.2\" fill=\"{fill}\"/>"
            );
            if !b.is_end_site && labeled < 10 {
                let _ = writeln!(
                    svg,
                    "    <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#cbd5e1\" font-family=\"ui-monospace,monospace\" font-size=\"9\">{}</text>",
                    x2 + 8.0,
                    y2 + 3.0,
                    xml_escape(&truncate_str(&b.name, 14))
                );
                labeled += 1;
            }
        }
    } else if !doc.materials.is_empty() {
        svg.push_str("    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">PBR Material Swatches</text>\n");
        for (idx, m) in doc.materials.iter().take(8).enumerate() {
            let y = 132.0 + (idx as f64) * 46.0;
            let r = (m.kd[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            let g = (m.kd[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            let b = (m.kd[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            let _ = writeln!(
                svg,
                "    <rect x=\"46\" y=\"{y:.1}\" width=\"32\" height=\"32\" rx=\"6\" fill=\"rgb({r},{g},{b})\" stroke=\"#475569\"/>"
            );
            let _ = writeln!(
                svg,
                "    <text x=\"92\" y=\"{:.1}\" fill=\"#f8fafc\" font-family=\"ui-monospace,monospace\" font-size=\"12\" font-weight=\"600\">{}</text>",
                y + 14.0,
                xml_escape(&truncate_str(&m.name, 26))
            );
            let _ = writeln!(
                svg,
                "    <text x=\"92\" y=\"{:.1}\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"10\">Roughness {:.2} | Metallic {:.2} | Opacity {:.2} | {} texture maps</text>",
                y + 30.0,
                m.roughness,
                m.metallic,
                m.opacity,
                m.maps.len()
            );
        }
    } else if !doc.nodes.is_empty() {
        svg.push_str("    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">Yarn Dialogue Node Graph</text>\n");
        let n_nodes = doc.nodes.len().min(8);
        let all_titles: BTreeSet<&str> = doc.nodes.iter().map(|n| n.title.as_str()).collect();
        let mut centers: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
        for (idx, node) in doc.nodes.iter().take(n_nodes).enumerate() {
            let col = idx % 2;
            let row = idx / 2;
            let x = 52.0 + (col as f64) * 284.0;
            let y = 136.0 + (row as f64) * 90.0;
            centers.insert(node.title.as_str(), (x + 128.0, y + 35.0));
        }
        // Directed jump edges
        for node in doc.nodes.iter().take(n_nodes) {
            if let Some(&(x1, y1)) = centers.get(node.title.as_str()) {
                for target in &node.jumps {
                    if let Some(&(x2, y2)) = centers.get(target.as_str()) {
                        let mx = f64::midpoint(x1, x2);
                        let my = f64::midpoint(y1, y2) - 16.0;
                        let _ = writeln!(
                            svg,
                            "    <path d=\"M {x1:.1} {y1:.1} Q {mx:.1} {my:.1} {x2:.1} {y2:.1}\" fill=\"none\" stroke=\"#38bdf8\" stroke-width=\"1.4\" stroke-opacity=\"0.65\"/>"
                        );
                    }
                }
            }
        }
        for (idx, node) in doc.nodes.iter().take(n_nodes).enumerate() {
            let col = idx % 2;
            let row = idx / 2;
            let x = 52.0 + (col as f64) * 284.0;
            let y = 136.0 + (row as f64) * 90.0;
            let has_broken = node.jumps.iter().any(|t| !all_titles.contains(t.as_str()));
            let stroke = if has_broken { "#f87171" } else { "#38bdf8" };
            let _ = writeln!(
                svg,
                "    <rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"256\" height=\"70\" rx=\"8\" fill=\"#0f172a\" stroke=\"{stroke}\" stroke-width=\"1.4\"/>"
            );
            let _ = writeln!(
                svg,
                "    <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#f8fafc\" font-family=\"ui-monospace,monospace\" font-size=\"12\" font-weight=\"600\">{}</text>",
                x + 12.0,
                y + 24.0,
                xml_escape(&truncate_str(&node.title, 26))
            );
            let _ = writeln!(
                svg,
                "    <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"10\">{} lines | {} choices | -> {}</text>",
                x + 12.0,
                y + 48.0,
                node.lines.len(),
                node.choice_count,
                xml_escape(&truncate_str(&node.jumps.join(", "), 18))
            );
        }
    } else if let Some(layer) = doc
        .layers
        .iter()
        .find(|l| l.visible && !l.tiles.is_empty())
        .or_else(|| doc.layers.iter().find(|l| !l.tiles.is_empty()))
    {
        svg.push_str("    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">Tilemap Grid &amp; Entity Overlay</text>\n");
        let lw = layer.width.clamp(1, 32) as usize;
        let lh = layer.height.clamp(1, 24) as usize;
        let cell = (540.0 / (lw as f64)).min(340.0 / (lh as f64));
        let ox = 52.0;
        let oy = 136.0;
        let pal = ["#0f172a", "#38bdf8", "#34d399", "#fbbf24", "#a78bfa", "#f472b6"];
        for r in 0..lh {
            for c in 0..lw {
                let gid = layer.tiles.get(r * lw + c).copied().unwrap_or(0) as usize;
                let fill = pal[gid % pal.len()];
                let _ = writeln!(
                    svg,
                    "    <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"{fill}\" stroke=\"#1e293b\" stroke-width=\"0.6\"/>",
                    ox + (c as f64) * cell,
                    oy + (r as f64) * cell,
                    cell,
                    cell
                );
            }
        }
        // Overlay entity markers scaled from map pixel coordinates onto the tilemap grid
        let map_px_w = f64::from(lw as u32 * doc.tile_width.max(1)).max(1.0);
        let map_px_h = f64::from(lh as u32 * doc.tile_height.max(1)).max(1.0);
        let grid_w = (lw as f64) * cell;
        let grid_h = (lh as f64) * cell;
        for r in doc.regions.iter().take(24) {
            let ex = ox + (f64::from(r.x) / map_px_w).clamp(0.0, 0.96) * grid_w;
            let ey = oy + (f64::from(r.y) / map_px_h).clamp(0.0, 0.96) * grid_h;
            let ew = ((f64::from(r.width.max(8)) / map_px_w) * grid_w).clamp(10.0, grid_w);
            let eh = ((f64::from(r.height.max(8)) / map_px_h) * grid_h).clamp(10.0, grid_h);
            let _ = writeln!(
                svg,
                "    <rect x=\"{ex:.1}\" y=\"{ey:.1}\" width=\"{ew:.1}\" height=\"{eh:.1}\" rx=\"3\" fill=\"#fbbf24\" fill-opacity=\"0.32\" stroke=\"#fbbf24\" stroke-width=\"1.5\"/>"
            );
            let _ = writeln!(
                svg,
                "    <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#fef3c7\" font-family=\"ui-monospace,monospace\" font-size=\"9\">{}</text>",
                ex + 3.0,
                ey + 11.0,
                xml_escape(&truncate_str(&r.name, 12))
            );
        }
    } else if !doc.frame_durations_ms.is_empty() {
        svg.push_str("    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">Aseprite Layers, Timeline &amp; Tags</text>\n");
        for (idx, l) in doc.layers.iter().take(5).enumerate() {
            let y = 132.0 + (idx as f64) * 34.0;
            let fill = if l.visible { "#34d399" } else { "#f87171" };
            let _ = writeln!(
                svg,
                "    <rect x=\"46\" y=\"{y:.1}\" width=\"548\" height=\"26\" rx=\"6\" fill=\"#0f172a\" stroke=\"{fill}\"/>"
            );
            let _ = writeln!(
                svg,
                "    <text x=\"60\" y=\"{:.1}\" fill=\"#e2e8f0\" font-family=\"ui-monospace,monospace\" font-size=\"11\">{} ({}, {:.0}%)</text>",
                y + 17.0,
                xml_escape(&truncate_str(&l.name, 30)),
                if l.visible { "visible" } else { "HIDDEN" },
                l.opacity * 100.0
            );
        }
        // Frame duration bars
        let fc = doc.frame_durations_ms.len().min(16);
        let max_ms = f64::from(doc.frame_durations_ms.iter().copied().max().unwrap_or(100).max(1));
        let bar_w = (548.0 / (fc.max(1) as f64) - 4.0).clamp(12.0, 56.0);
        for (idx, &dur) in doc.frame_durations_ms.iter().take(fc).enumerate() {
            let bx = 46.0 + (idx as f64) * (bar_w + 4.0);
            let bh = (f64::from(dur) / max_ms * 58.0).max(8.0);
            let by = 408.0 - bh;
            let _ = writeln!(
                svg,
                "    <rect x=\"{bx:.1}\" y=\"{by:.1}\" width=\"{bar_w:.1}\" height=\"{bh:.1}\" rx=\"3\" fill=\"#38bdf8\" fill-opacity=\"0.8\"/>"
            );
            let _ = writeln!(
                svg,
                "    <text x=\"{bx:.1}\" y=\"422\" fill=\"#94a3b8\" font-family=\"ui-monospace,monospace\" font-size=\"9\">F{idx} {dur}ms</text>"
            );
        }
        // Animation tag pills
        for (idx, (tname, from, to)) in doc.tags.iter().take(4).enumerate() {
            let tx = 46.0 + (idx as f64) * 138.0;
            let _ = writeln!(
                svg,
                "    <rect x=\"{tx:.1}\" y=\"442\" width=\"130\" height=\"24\" rx=\"6\" fill=\"#0f172a\" stroke=\"#a78bfa\"/>"
            );
            let _ = writeln!(
                svg,
                "    <text x=\"{:.1}\" y=\"458\" fill=\"#ddd6fe\" font-family=\"ui-monospace,monospace\" font-size=\"10\">{} [{from}..{to}]</text>",
                tx + 8.0,
                xml_escape(&truncate_str(tname, 10))
            );
        }
        // Palette strip (#game-palette-bar)
        svg.push_str("    <g id=\"game-palette-bar\">\n");
        for (i, c) in doc.palette.iter().take(16).enumerate() {
            let sx = 46.0 + (i as f64) * 34.0;
            let _ = writeln!(
                svg,
                "      <rect x=\"{sx:.1}\" y=\"494\" width=\"28\" height=\"14\" rx=\"3\" fill=\"rgb({},{},{})\"/>",
                c[0], c[1], c[2]
            );
        }
        svg.push_str("    </g>\n");
    } else if !doc.regions.is_empty() {
        svg.push_str("    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">Packed Atlas &amp; Glyph Bounds</text>\n");
        let pw = f64::from(doc.width.max(128));
        let ph = f64::from(doc.height.max(128));
        let scale = (540.0 / pw).min(360.0 / ph);
        let ox = 56.0;
        let oy = 134.0;
        let _ = writeln!(
            svg,
            "    <rect x=\"{ox:.1}\" y=\"{oy:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"#0f172a\" stroke=\"#475569\"/>",
            pw * scale,
            ph * scale
        );
        let colors = ["#38bdf8", "#34d399", "#a78bfa", "#fbbf24", "#f472b6"];
        for (idx, r) in doc.regions.iter().take(64).enumerate() {
            let oob = doc.width > 0
                && doc.height > 0
                && (r.x.saturating_add(r.width) > doc.width || r.y.saturating_add(r.height) > doc.height);
            let rx = ox + f64::from(r.x) * scale;
            let ry = oy + f64::from(r.y) * scale;
            let rw = (f64::from(r.width.max(4)) * scale).max(6.0);
            let rh = (f64::from(r.height.max(4)) * scale).max(6.0);
            let col = if oob { "#f87171" } else { colors[idx % colors.len()] };
            let _ = writeln!(
                svg,
                "    <rect x=\"{rx:.1}\" y=\"{ry:.1}\" width=\"{rw:.1}\" height=\"{rh:.1}\" fill=\"{col}\" fill-opacity=\"0.28\" stroke=\"{col}\" stroke-width=\"1.2\"/>"
            );
            if rw >= 26.0 && rh >= 14.0 {
                let _ = writeln!(
                    svg,
                    "    <text x=\"{:.1}\" y=\"{:.1}\" fill=\"#e2e8f0\" font-family=\"ui-monospace,monospace\" font-size=\"8\">{}</text>",
                    rx + 3.0,
                    ry + 11.0,
                    xml_escape(&truncate_str(&r.name, 10))
                );
            }
        }
    } else {
        svg.push_str("    <text x=\"46\" y=\"112\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">Tilemap &amp; Sprite Layers</text>\n");
        for (idx, l) in doc.layers.iter().take(8).enumerate() {
            let y = 144.0 + (idx as f64) * 40.0;
            let fill = if l.visible { "#34d399" } else { "#f87171" };
            let _ = writeln!(
                svg,
                "    <rect x=\"46\" y=\"{y:.1}\" width=\"548\" height=\"28\" rx=\"6\" fill=\"#0f172a\" stroke=\"{fill}\"/>"
            );
            let _ = writeln!(
                svg,
                "    <text x=\"60\" y=\"{:.1}\" fill=\"#e2e8f0\" font-family=\"ui-monospace,monospace\" font-size=\"11\">{} ({})</text>",
                y + 18.0,
                xml_escape(&truncate_str(&l.name, 36)),
                if l.visible { "visible" } else { "HIDDEN" }
            );
        }
    }
    svg.push_str("  </g>\n");

    // Right sidebar: Game Asset Audit (#game-audit-panel)
    svg.push_str("  <g id=\"game-audit-panel\">\n");
    svg.push_str("    <rect x=\"648\" y=\"84\" width=\"284\" height=\"444\" rx=\"10\" fill=\"#1e293b\"/>\n");
    svg.push_str("    <text x=\"668\" y=\"114\" fill=\"#f8fafc\" font-family=\"system-ui,sans-serif\" font-size=\"14\" font-weight=\"600\">Game Pipeline Audit</text>\n");
    let dims_str = if info.dimensions.is_empty() {
        "-".to_owned()
    } else {
        info.dimensions
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join("x")
    };
    let rows = [
        ("Format", info.game_kind.clone()),
        ("Dimensions", dims_str),
        ("Voxels", info.voxel_count.to_string()),
        ("Skeleton Bones", info.bone_count.to_string()),
        ("Frames", info.frame_count.to_string()),
        (
            "Frame Rate",
            info.fps.map_or_else(|| "-".to_owned(), |f| format!("{f:.1} fps")),
        ),
        ("Layers", info.layer_count.to_string()),
        ("Hidden Layers", info.hidden_layer_count.to_string()),
        ("Regions / Glyphs", info.region_count.to_string()),
        ("Materials", info.material_count.to_string()),
        ("Dialogue Nodes", info.node_count.to_string()),
        (
            "Asset Status",
            if info.ref_issues.is_empty() && info.hidden_layer_count == 0 {
                "SHIP READY".to_owned()
            } else {
                format!("{} WARN", info.ref_issues.len() + info.hidden_layer_count)
            },
        ),
    ];
    for (idx, (k, v)) in rows.iter().enumerate() {
        let y = 148.0 + (idx as f64) * 30.0;
        let _ = writeln!(
            svg,
            "    <text x=\"668\" y=\"{y:.1}\" fill=\"#94a3b8\" font-family=\"system-ui,sans-serif\" font-size=\"11\">{k}</text>"
        );
        let val_fill = if *k == "Asset Status" {
            if info.ref_issues.is_empty() && info.hidden_layer_count == 0 {
                "#34d399"
            } else {
                "#f87171"
            }
        } else {
            "#f8fafc"
        };
        let _ = writeln!(
            svg,
            "    <text x=\"914\" y=\"{y:.1}\" fill=\"{val_fill}\" font-family=\"ui-monospace,monospace\" font-size=\"11\" font-weight=\"{}\" text-anchor=\"end\">{}</text>",
            if *k == "Asset Status" { "700" } else { "400" },
            xml_escape(&truncate_str(v, 18))
        );
    }
    svg.push_str("  </g>\n");
    svg.push_str("</svg>\n");
    svg
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn collect_xml_attrs(e: &quick_xml::events::BytesStart<'_>) -> BTreeMap<String, String> {
    let mut attrs = BTreeMap::new();
    for a in e.attributes().flatten() {
        let k = String::from_utf8_lossy(a.key.as_ref()).into_owned();
        let v = String::from_utf8_lossy(&a.value).into_owned();
        attrs.insert(k, v);
    }
    attrs
}

fn parse_kv_pairs(line: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let kstart = i;
        while i < chars.len() && chars[i] != '=' && !chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() || chars[i] != '=' {
            continue;
        }
        let key: String = chars[kstart..i].iter().collect();
        i += 1; // skip '='
        let val = if i < chars.len() && chars[i] == '"' {
            i += 1;
            let vstart = i;
            while i < chars.len() && chars[i] != '"' {
                i += 1;
            }
            let s: String = chars[vstart..i].iter().collect();
            if i < chars.len() {
                i += 1;
            }
            s
        } else {
            let vstart = i;
            while i < chars.len() && !chars[i].is_whitespace() {
                i += 1;
            }
            chars[vstart..i].iter().collect()
        };
        map.insert(key, val);
    }
    map
}

fn parse_u32_pair(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

fn sanitize_slug(s: &str) -> String {
    let mut out = String::new();
    let mut prev_us = false;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_us = false;
        } else if !prev_us && !out.is_empty() {
            out.push('_');
            prev_us = true;
        }
    }
    out.trim_matches('_').chars().take(40).collect()
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push_str("...");
    }
    out
}
