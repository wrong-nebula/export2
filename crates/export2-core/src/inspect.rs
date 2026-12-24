//! Structured inspection metadata returned for every supported asset type.

use serde::{Deserialize, Serialize};

use crate::format::{Format, MediaKind};

/// Summary of an asset's structure (dimensions, layers, colors, 3D scene graph).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssetInspection {
    /// Detected file format.
    pub format: Format,
    /// Broad media category.
    pub kind: MediaKind,
    /// Byte size of the file.
    pub byte_size: usize,
    /// Width in pixels (for raster, PSD, SVG, and Lottie).
    pub width: Option<u32>,
    /// Height in pixels (for raster, PSD, SVG, and Lottie).
    pub height: Option<u32>,
    /// Layers or groups (PSD layers, SVG `<g>` elements, Lottie layers).
    pub layers: Vec<LayerInfo>,
    /// Dominant or explicit hex colors discovered in the asset.
    pub colors: Vec<String>,
    /// Animation metadata (Lottie framerate / frame range, or GLB animation clips).
    pub animation: Option<AnimationInfo>,
    /// 3D scene metadata (GLB / glTF).
    pub scene3d: Option<Scene3dInfo>,
    /// Valid target formats this asset can be exported to.
    pub export_targets: Vec<Format>,
}

impl AssetInspection {
    /// Creates a minimal inspection record for `format` and `byte_size`.
    #[must_use]
    pub fn new(format: Format, byte_size: usize) -> Self {
        Self {
            format,
            kind: format.kind(),
            byte_size,
            width: None,
            height: None,
            layers: Vec::new(),
            colors: Vec::new(),
            animation: None,
            scene3d: None,
            export_targets: format.export_targets().to_vec(),
        }
    }
}

/// Metadata for a single layer or group inside a PSD, SVG, or Lottie file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerInfo {
    /// Human-readable layer name or element ID.
    pub name: String,
    /// Whether the layer is currently visible.
    pub visible: bool,
    /// Format-specific layer kind (e.g. `"pixel"`, `"group"`, `"shape"`, `"solid"`).
    pub layer_type: String,
}

/// Timing and clip summary for animated assets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimationInfo {
    /// Frames per second (Lottie).
    pub fps: Option<f64>,
    /// Total frame count (Lottie).
    pub frames: Option<f64>,
    /// Duration in seconds when known.
    pub duration_secs: Option<f64>,
    /// Named animation clips (GLB/glTF).
    pub clips: Vec<String>,
}

/// Structural summary of a 3D glTF/GLB scene.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scene3dInfo {
    /// Named scene nodes.
    pub nodes: Vec<String>,
    /// Material definitions and base colors.
    pub materials: Vec<MaterialInfo>,
    /// Number of meshes in the document.
    pub mesh_count: usize,
    /// Approximate triangle count across mesh primitives.
    pub triangle_count: usize,
    /// Number of embedded or referenced images.
    pub texture_count: usize,
    /// Number of animation clips.
    pub animation_count: usize,
}

/// Summary of a PBR material inside a 3D asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialInfo {
    /// Material index in the glTF document.
    pub index: usize,
    /// Material name (or `"material_<index>"` when unnamed).
    pub name: String,
    /// sRGB hex representation of `baseColorFactor`.
    pub base_color: String,
    /// Whether the material references a base color texture.
    pub has_texture: bool,
}
