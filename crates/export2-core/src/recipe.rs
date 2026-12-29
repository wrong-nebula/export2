//! Declarative IFTTT-style recipes: match rules, operation pipelines, and output templates.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::color::Rgba;
use crate::error::{Error, Result};
use crate::format::Format;
use crate::inspect::AssetInspection;

/// Default color matching tolerance (`0.0..=1.0`).
pub const DEFAULT_COLOR_TOLERANCE: f32 = 0.25;

/// A complete Export² automation recipe containing one or more IFTTT rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    /// Human-readable recipe name.
    pub name: String,
    /// Optional description of what the recipe automates.
    #[serde(default)]
    pub description: Option<String>,
    /// Named template variables (`{{key}}`) resolved before parsing rules.
    #[serde(default)]
    pub vars: BTreeMap<String, String>,
    /// Ordered list of rules evaluated against incoming files.
    pub rules: Vec<Rule>,
}

impl Recipe {
    /// Loads a recipe from a `.yaml`, `.yml`, or `.json` file on disk.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] if the file cannot be read or [`Error::InvalidRecipe`] if parsing or
    /// validation fails.
    pub fn from_file(path: &Path) -> Result<Self> {
        let content = fs::read_to_string(path).map_err(|err| Error::io(path, err))?;
        let is_json = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("json"));
        let recipe = if is_json {
            Self::from_json_str(&content)?
        } else {
            Self::from_yaml_str(&content)?
        };
        recipe.validate()?;
        Ok(recipe)
    }

    /// Parses a recipe from a YAML string.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidRecipe`] if YAML syntax or schema validation fails.
    pub fn from_yaml_str(yaml: &str) -> Result<Self> {
        let recipe: Self = serde_yaml::from_str(yaml).map_err(|err| Error::InvalidRecipe {
            detail: err.to_string(),
        })?;
        recipe.validate()?;
        Ok(recipe)
    }

    /// Parses a recipe from a YAML string, expanding any `{{var}}` placeholders from `vars:` and `overrides`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidRecipe`] if YAML syntax or schema validation fails.
    pub fn from_yaml_with_vars(yaml: &str, overrides: &BTreeMap<String, String>) -> Result<Self> {
        let mut merged = extract_yaml_vars(yaml);
        for (k, v) in overrides {
            merged.insert(k.clone(), v.clone());
        }
        let mut expanded = yaml.to_owned();
        for (k, v) in &merged {
            expanded = expanded.replace(&format!("{{{{{k}}}}}"), v);
        }
        Self::from_yaml_str(&expanded)
    }

    /// Parses a recipe from a JSON string.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidRecipe`] if JSON syntax or schema validation fails.
    pub fn from_json_str(json: &str) -> Result<Self> {
        let recipe: Self = serde_json::from_str(json).map_err(|err| Error::InvalidRecipe {
            detail: err.to_string(),
        })?;
        recipe.validate()?;
        Ok(recipe)
    }

    /// Serializes this recipe to formatted YAML.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidRecipe`] if serialization fails.
    pub fn to_yaml_string(&self) -> Result<String> {
        serde_yaml::to_string(self).map_err(|err| Error::InvalidRecipe {
            detail: err.to_string(),
        })
    }

    /// Validates all rules, globs, and operation parameters in this recipe.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidRecipe`] or [`Error::InvalidGlob`] on invalid configuration.
    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err(Error::InvalidRecipe {
                detail: "recipe name cannot be empty".to_owned(),
            });
        }
        if self.rules.is_empty() {
            return Err(Error::InvalidRecipe {
                detail: "recipe must define at least one rule".to_owned(),
            });
        }
        for rule in &self.rules {
            rule.validate()?;
        }
        Ok(())
    }

    /// Finds the first rule matching `path` and detected `format`.
    #[must_use]
    pub fn matching_rule(&self, path: &Path, format: Format) -> Option<&Rule> {
        self.rules.iter().find(|r| r.matches(path, format))
    }

    /// Finds the first rule matching `path` and full inspected asset metadata.
    #[must_use]
    pub fn matching_rule_for_inspection(
        &self,
        path: &Path,
        inspection: &AssetInspection,
    ) -> Option<&Rule> {
        self.rules
            .iter()
            .find(|r| r.matches_inspection(path, inspection))
    }
}

/// An additional fan-out output branch on a [`Rule`], allowing 1 input → N outputs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FanoutTarget {
    /// Extra operations appended after the rule's shared `ops` for this output branch.
    #[serde(default)]
    pub ops: Vec<Operation>,
    /// Output format, filename template, subdirectory, and quality for this branch.
    #[serde(default)]
    pub export: OutputSpec,
}

/// A single IFTTT rule: *if* a file matches `when`, *then* run `ops` and write `export` (or fan-out `exports`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    /// Human-readable rule label.
    pub name: String,
    /// Match filter deciding which incoming files trigger this rule.
    #[serde(default)]
    pub when: MatchFilter,
    /// Ordered sequence of operations to execute on matched files.
    #[serde(default)]
    pub ops: Vec<Operation>,
    /// Primary output format and filename configuration (used when `exports` is empty).
    #[serde(default)]
    pub export: OutputSpec,
    /// Optional multi-output fan-out targets (1 input → N outputs in one pass).
    #[serde(default)]
    pub exports: Vec<FanoutTarget>,
}

impl Rule {
    /// Validates glob patterns and operation invariants.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidGlob`] or [`Error::InvalidRecipe`] when invalid.
    pub fn validate(&self) -> Result<()> {
        if let Some(glob) = &self.when.glob {
            compile_glob(glob)?;
        }
        validate_ops(&self.ops)?;
        for target in &self.exports {
            validate_ops(&target.ops)?;
        }
        Ok(())
    }

    /// Returns the resolved `(combined_ops, output_spec)` pairs for this rule.
    ///
    /// When `exports` is non-empty, returns one branch per fan-out target (with shared `ops`
    /// followed by branch-specific `ops`); otherwise returns the single `export` target.
    #[must_use]
    pub fn resolved_targets(&self) -> Vec<(Vec<Operation>, OutputSpec)> {
        if self.exports.is_empty() {
            return vec![(self.ops.clone(), self.export.clone())];
        }
        self.exports
            .iter()
            .map(|branch| {
                let mut combined = self.ops.clone();
                combined.extend(branch.ops.iter().cloned());
                (combined, branch.export.clone())
            })
            .collect()
    }

    /// Checks whether a candidate file matches this rule's path & format filters.
    #[must_use]
    pub fn matches(&self, path: &Path, format: Format) -> bool {
        if !self.when.formats.is_empty() && !self.when.formats.contains(&format) {
            return false;
        }
        if let Some(pattern) = &self.when.glob {
            let Ok(matcher) = compile_glob(pattern) else {
                return false;
            };
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if !matcher.is_match(path) && !matcher.is_match(file_name) {
                return false;
            }
        }
        true
    }

    /// Checks whether a candidate file matches both path/format and inspected metadata filters.
    #[must_use]
    pub fn matches_inspection(&self, path: &Path, info: &AssetInspection) -> bool {
        if !self.matches(path, info.format) {
            return false;
        }
        let f = &self.when;
        if let Some(min_w) = f.min_width
            && info.width.is_none_or(|w| w < min_w)
        {
            return false;
        }
        if let Some(max_w) = f.max_width
            && info.width.is_none_or(|w| w > max_w)
        {
            return false;
        }
        if let Some(min_h) = f.min_height
            && info.height.is_none_or(|h| h < min_h)
        {
            return false;
        }
        if let Some(max_h) = f.max_height
            && info.height.is_none_or(|h| h > max_h)
        {
            return false;
        }
        if let Some(min_b) = f.min_bytes
            && info.byte_size < min_b
        {
            return false;
        }
        if let Some(max_b) = f.max_bytes
            && info.byte_size > max_b
        {
            return false;
        }
        if let Some(want_hidden) = f.has_hidden_layers {
            let has_hidden = info.layers.iter().any(|l| !l.visible);
            if has_hidden != want_hidden {
                return false;
            }
        }
        if let Some(want_anim) = f.has_animations {
            let has_anim = info.kind == crate::format::MediaKind::Animation
                || (info.kind != crate::format::MediaKind::Audio
                    && info.animation.as_ref().is_some_and(|a| {
                        a.frames.is_some_and(|n| n > 1.0) || !a.clips.is_empty()
                    }))
                || info
                    .scene3d
                    .as_ref()
                    .is_some_and(|s| s.animation_count > 0);
            if has_anim != want_anim {
                return false;
            }
        }
        if let Some(min_t) = f.min_triangles
            && info.scene3d.as_ref().is_none_or(|s| s.triangle_count < min_t)
        {
            return false;
        }
        if let Some(max_t) = f.max_triangles
            && info.scene3d.as_ref().is_none_or(|s| s.triangle_count > max_t)
        {
            return false;
        }
        if let Some(target_color) = f.contains_color {
            let matched = info.colors.iter().any(|hex| {
                hex.parse::<Rgba>()
                    .is_ok_and(|c| c.matches_with_tolerance(target_color, DEFAULT_COLOR_TOLERANCE))
            });
            if !matched {
                return false;
            }
        }
        true
    }
}

#[expect(clippy::too_many_lines, reason = "validates all operation parameter bounds in one match")]
fn validate_ops(ops: &[Operation]) -> Result<()> {
    for op in ops {
        match op {
            Operation::StripLayers {
                target: LayerTarget::Matching { pattern },
            }
            | Operation::Recolor {
                target_name: Some(pattern),
                ..
            }
            | Operation::RecolorMap {
                target_name: Some(pattern),
                ..
            }
            | Operation::StripAnimations {
                pattern: Some(pattern),
            } => {
                compile_glob(pattern)?;
            }
            Operation::Scale3d { factor } if *factor <= 0.0 || !factor.is_finite() => {
                return Err(Error::InvalidRecipe {
                    detail: format!("scale-3d factor must be positive and finite, got {factor}"),
                });
            }
            Operation::Pad { width, height, .. } if *width == 0 || *height == 0 => {
                return Err(Error::InvalidRecipe {
                    detail: "pad width and height must be greater than zero".to_owned(),
                });
            }
            Operation::Exec { program, .. } if program.trim().is_empty() => {
                return Err(Error::InvalidRecipe {
                    detail: "exec operation requires a non-empty program name".to_owned(),
                });
            }
            Operation::Composite { overlay_path, .. } if overlay_path.trim().is_empty() => {
                return Err(Error::InvalidRecipe {
                    detail: "composite operation requires a non-empty overlay_path".to_owned(),
                });
            }
            Operation::AspectFrame {
                ratio_w,
                ratio_h,
                width,
                ..
            } if *ratio_w == 0 || *ratio_h == 0 || *width == 0 => {
                return Err(Error::InvalidRecipe {
                    detail: "aspect-frame requires positive ratio_w, ratio_h, and width".to_owned(),
                });
            }
            Operation::Decimate3d { ratio, .. }
                if !ratio.is_finite() || *ratio <= 0.0 || *ratio > 1.0 =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!("decimate-3d ratio must be in (0.0, 1.0], got {ratio}"),
                });
            }
            Operation::TargetSize { max_kb, .. } if *max_kb == 0 => {
                return Err(Error::InvalidRecipe {
                    detail: "target-size max_kb must be greater than zero".to_owned(),
                });
            }
            Operation::Lut3d { intensity, .. }
                if !intensity.is_finite() || *intensity < 0.0 || *intensity > 1.0 =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!("lut-3d intensity must be in 0.0..=1.0, got {intensity}"),
                });
            }
            Operation::VideoFps { fps } if !fps.is_finite() || *fps <= 0.0 || *fps > 240.0 => {
                return Err(Error::InvalidRecipe {
                    detail: format!("video-fps must be in (0.0, 240.0], got {fps}"),
                });
            }
            Operation::VideoSpeed { factor }
                if !factor.is_finite() || *factor < 0.1 || *factor > 16.0 =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!("video-speed factor must be in 0.1..=16.0, got {factor}"),
                });
            }
            Operation::VideoTrim {
                start_secs,
                end_secs,
                duration_secs,
            } if !start_secs.is_finite()
                || *start_secs < 0.0
                || end_secs.is_some_and(|e| !e.is_finite() || e <= *start_secs)
                || duration_secs.is_some_and(|d| !d.is_finite() || d <= 0.0) =>
            {
                return Err(Error::InvalidRecipe {
                    detail: "video-trim requires non-negative start_secs and positive duration/end > start".to_owned(),
                });
            }
            Operation::VideoContactSheet { cols, rows }
                if *cols == 0 || *rows == 0 || *cols > 16 || *rows > 16 =>
            {
                return Err(Error::InvalidRecipe {
                    detail: "video-contact-sheet cols and rows must be in 1..=16".to_owned(),
                });
            }
            Operation::VideoCrop { width, height, .. } if *width == 0 || *height == 0 => {
                return Err(Error::InvalidRecipe {
                    detail: "video-crop requires positive width and height".to_owned(),
                });
            }
            Operation::VideoFade {
                fade_in_secs,
                fade_out_secs,
                ..
            } if !fade_in_secs.is_finite()
                || !fade_out_secs.is_finite()
                || *fade_in_secs < 0.0
                || *fade_out_secs < 0.0 =>
            {
                return Err(Error::InvalidRecipe {
                    detail: "video-fade durations must be finite and non-negative".to_owned(),
                });
            }
            Operation::VideoCleanup {
                denoise, sharpen, ..
            } if !denoise.is_finite()
                || !sharpen.is_finite()
                || *denoise < 0.0
                || *sharpen < 0.0 =>
            {
                return Err(Error::InvalidRecipe {
                    detail: "video-cleanup denoise and sharpen must be finite and non-negative".to_owned(),
                });
            }
            Operation::VideoReplaceAudio { audio_path, .. } if audio_path.trim().is_empty() => {
                return Err(Error::InvalidRecipe {
                    detail: "video-replace-audio requires a non-empty audio_path".to_owned(),
                });
            }
            Operation::VideoOverlay { overlay_path, .. } if overlay_path.trim().is_empty() => {
                return Err(Error::InvalidRecipe {
                    detail: "video-overlay requires a non-empty overlay_path".to_owned(),
                });
            }
            Operation::VideoLoudnorm {
                target_lufs,
                true_peak_db,
                lra,
            } if !target_lufs.is_finite()
                || !true_peak_db.is_finite()
                || !lra.is_finite()
                || *target_lufs < -70.0
                || *target_lufs > -5.0
                || *true_peak_db < -9.0
                || *true_peak_db > 0.0
                || *lra < 1.0
                || *lra > 50.0 =>
            {
                return Err(Error::InvalidRecipe {
                    detail: "video-loudnorm requires target_lufs in -70..=-5, true_peak_db in -9..=0, lra in 1..=50".to_owned(),
                });
            }
            Operation::VideoTrimSilence {
                noise_db,
                min_silence_secs,
            } if !noise_db.is_finite()
                || !min_silence_secs.is_finite()
                || *noise_db < -90.0
                || *noise_db > 0.0
                || *min_silence_secs < 0.05
                || *min_silence_secs > 30.0 =>
            {
                return Err(Error::InvalidRecipe {
                    detail: "video-trim-silence requires noise_db in -90..=0 and min_silence_secs in 0.05..=30".to_owned(),
                });
            }
            Operation::SubSpeed { factor }
                if !factor.is_finite() || *factor < 0.1 || *factor > 10.0 =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!("sub-speed factor must be in 0.1..=10.0, got {factor}"),
                });
            }
            Operation::SubWrap { max_chars } if *max_chars < 12 || *max_chars > 200 => {
                return Err(Error::InvalidRecipe {
                    detail: format!("sub-wrap max_chars must be in 12..=200, got {max_chars}"),
                });
            }
            Operation::BioTranslate { frame } if *frame == 0 || *frame > 3 => {
                return Err(Error::InvalidRecipe {
                    detail: format!("bio-translate frame must be 1, 2, or 3, got {frame}"),
                });
            }
            Operation::BioTrimQuality { min_phred } if *min_phred > 93 => {
                return Err(Error::InvalidRecipe {
                    detail: format!("bio-trim-quality min_phred must be in 0..=93, got {min_phred}"),
                });
            }
            Operation::BioFilterQuality { min_qual } if !min_qual.is_finite() || *min_qual < 0.0 => {
                return Err(Error::InvalidRecipe {
                    detail: format!("bio-filter-quality min_qual must be finite and >= 0, got {min_qual}"),
                });
            }
            Operation::BioFindOrfs { min_aa } if *min_aa == 0 => {
                return Err(Error::InvalidRecipe {
                    detail: "bio-find-orfs min_aa must be >= 1".to_owned(),
                });
            }
            Operation::CadScale { factor } if !factor.is_finite() || *factor <= 0.0 => {
                return Err(Error::InvalidRecipe {
                    detail: format!("cad-scale factor must be positive and finite, got {factor}"),
                });
            }
            Operation::CadNormalizeOrigin { margin_mm }
                if !margin_mm.is_finite() || *margin_mm < 0.0 =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!(
                        "cad-normalize-origin margin_mm must be finite and >= 0, got {margin_mm}"
                    ),
                });
            }
            Operation::CadSimplify { tolerance_mm }
                if !tolerance_mm.is_finite() || *tolerance_mm <= 0.0 =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!(
                        "cad-simplify tolerance_mm must be positive and finite, got {tolerance_mm}"
                    ),
                });
            }
            Operation::CadOffset { distance_mm } if !distance_mm.is_finite() => {
                return Err(Error::InvalidRecipe {
                    detail: format!("cad-offset distance_mm must be finite, got {distance_mm}"),
                });
            }
            Operation::CadPanelize {
                cols,
                rows,
                spacing_mm,
            } if *cols == 0
                || *rows == 0
                || *cols > 32
                || *rows > 32
                || !spacing_mm.is_finite()
                || *spacing_mm < 0.0 =>
            {
                return Err(Error::InvalidRecipe {
                    detail: "cad-panelize requires cols/rows in 1..=32 and spacing_mm >= 0"
                        .to_owned(),
                });
            }
            Operation::CadExtrude { depth_mm } if !depth_mm.is_finite() || *depth_mm <= 0.0 => {
                return Err(Error::InvalidRecipe {
                    detail: format!(
                        "cad-extrude depth_mm must be positive and finite, got {depth_mm}"
                    ),
                });
            }
            Operation::CadMirror { axis }
                if !matches!(axis.trim().to_ascii_lowercase().as_str(), "x" | "y") =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!("cad-mirror axis must be 'x' or 'y', got '{axis}'"),
                });
            }
            Operation::CadRotate { angle_deg } if !angle_deg.is_finite() => {
                return Err(Error::InvalidRecipe {
                    detail: format!("cad-rotate angle_deg must be finite, got {angle_deg}"),
                });
            }
            Operation::MusicTranspose { semitones } if !(-48..=48).contains(semitones) => {
                return Err(Error::InvalidRecipe {
                    detail: format!("music-transpose semitones must be in -48..=48, got {semitones}"),
                });
            }
            Operation::MlTruncateTokens { max_tokens } if *max_tokens == 0 => {
                return Err(Error::InvalidRecipe {
                    detail: "ml-truncate-tokens max_tokens must be >= 1".to_owned(),
                });
            }
            Operation::MedWindowLevel { center, width }
                if !center.is_finite() || !width.is_finite() || *width <= 0.0 =>
            {
                return Err(Error::InvalidRecipe {
                    detail: "med-window-level requires finite center and positive finite width"
                        .to_owned(),
                });
            }
            Operation::MedTrimSignal {
                start_secs,
                end_secs,
            } if !start_secs.is_finite()
                || *start_secs < 0.0
                || end_secs.is_some_and(|e| !e.is_finite() || e < *start_secs) =>
            {
                return Err(Error::InvalidRecipe {
                    detail: "med-trim-signal requires start_secs >= 0 and end_secs >= start_secs"
                        .to_owned(),
                });
            }
            Operation::MedResampleSignal { target_hz }
                if !target_hz.is_finite() || !(1.0..=10_000.0).contains(target_hz) =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!(
                        "med-resample-signal target_hz must be in 1.0..=10000.0, got {target_hz}"
                    ),
                });
            }
            Operation::GameScaleVoxels { factor }
                if !factor.is_finite() || !(0.125..=4.0).contains(factor) =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!(
                        "game-scale-voxels factor must be in 0.125..=4.0, got {factor}"
                    ),
                });
            }
            Operation::GameResampleMocap { target_fps }
                if !target_fps.is_finite() || !(1.0..=240.0).contains(target_fps) =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!(
                        "game-resample-mocap target_fps must be in 1.0..=240.0, got {target_fps}"
                    ),
                });
            }
            Operation::GameQuantizePalette { max_colors } if !(2..=256).contains(max_colors) => {
                return Err(Error::InvalidRecipe {
                    detail: format!(
                        "game-quantize-palette max_colors must be in 2..=256, got {max_colors}"
                    ),
                });
            }
            Operation::MusicTempo { bpm, scale } => {
                if let Some(b) = bpm
                    && (!b.is_finite() || !(20.0..=360.0).contains(b))
                {
                    return Err(Error::InvalidRecipe {
                        detail: format!("music-tempo bpm must be in 20..=360, got {b}"),
                    });
                }
                if let Some(s) = scale
                    && (!s.is_finite() || !(0.25..=4.0).contains(s))
                {
                    return Err(Error::InvalidRecipe {
                        detail: format!("music-tempo scale must be in 0.25..=4.0, got {s}"),
                    });
                }
            }
            Operation::MusicQuantize {
                grid_divisions,
                strength,
            } if !matches!(grid_divisions, 4 | 8 | 12 | 16 | 24 | 32)
                || !strength.is_finite()
                || !(0.0..=1.0).contains(strength) =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!(
                        "music-quantize requires grid_divisions in {{4,8,12,16,24,32}} and strength in 0..=1, got {grid_divisions} / {strength}"
                    ),
                });
            }
            Operation::MusicVelocityNormalize {
                target,
                min_vel,
                max_vel,
            } if *target == 0 || *target > 127 || *min_vel == 0 || *max_vel > 127 || *min_vel > *max_vel => {
                return Err(Error::InvalidRecipe {
                    detail: format!(
                        "music-velocity-normalize requires 1 <= min_vel <= max_vel <= 127 and target in 1..=127, got target={target}, min={min_vel}, max={max_vel}"
                    ),
                });
            }
            Operation::MusicTrim {
                start_beats,
                end_beats,
            } if !start_beats.is_finite()
                || *start_beats < 0.0
                || end_beats.is_some_and(|e| !e.is_finite() || e <= *start_beats) =>
            {
                return Err(Error::InvalidRecipe {
                    detail: "music-trim requires start_beats >= 0 and optional end_beats > start_beats".to_owned(),
                });
            }
            Operation::MusicHumanize {
                timing_ms,
                velocity_range,
            } if !timing_ms.is_finite() || !(0.0..=100.0).contains(timing_ms) || *velocity_range > 64 => {
                return Err(Error::InvalidRecipe {
                    detail: format!(
                        "music-humanize requires timing_ms in 0..=100 and velocity_range <= 64, got {timing_ms}ms / {velocity_range}"
                    ),
                });
            }
            Operation::MusicSwing {
                amount,
                grid_divisions,
            } if !amount.is_finite()
                || !(0.0..=0.5).contains(amount)
                || !matches!(grid_divisions, 8 | 16) =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!(
                        "music-swing requires amount in 0.0..=0.5 and grid_divisions in {{8,16}}, got {amount} / {grid_divisions}"
                    ),
                });
            }
            Operation::MusicArpeggiate {
                step_divisions,
                direction,
            } if !matches!(step_divisions, 8 | 16 | 32)
                || !matches!(
                    direction.trim().to_ascii_lowercase().as_str(),
                    "up" | "down" | "up-down"
                ) =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!(
                        "music-arpeggiate requires step_divisions in {{8,16,32}} and direction in up|down|up-down, got {step_divisions} / {direction}"
                    ),
                });
            }
            Operation::ArchiveRecompress { level } if *level > 9 => {
                return Err(Error::InvalidRecipe {
                    detail: format!("archive-recompress requires level in 0..=9, got {level}"),
                });
            }
            Operation::ArchiveStripPrefix { prefix, levels }
                if prefix.as_deref().is_none_or(|p| p.trim().is_empty()) && *levels == 0 =>
            {
                return Err(Error::InvalidRecipe {
                    detail: "archive-strip-prefix requires non-empty prefix or levels >= 1"
                        .to_owned(),
                });
            }
            Operation::ArchiveAddPrefix { prefix } if prefix.trim().is_empty() => {
                return Err(Error::InvalidRecipe {
                    detail: "archive-add-prefix requires a non-empty prefix".to_owned(),
                });
            }
            Operation::ArchiveRename { from, .. } if from.is_empty() => {
                return Err(Error::InvalidRecipe {
                    detail: "archive-rename requires a non-empty `from` pattern".to_owned(),
                });
            }
            Operation::ArchiveChmod { mode, .. } if *mode > 0o7777 => {
                return Err(Error::InvalidRecipe {
                    detail: format!("archive-chmod requires mode <= 0o7777, got {mode:#o}"),
                });
            }
            Operation::WebLimit { limit } if *limit == 0 => {
                return Err(Error::InvalidRecipe {
                    detail: "web-limit requires limit >= 1".to_owned(),
                });
            }
            Operation::WebSort { by, .. }
                if !matches!(
                    by.trim().to_ascii_lowercase().as_str(),
                    "date" | "title" | "subject" | "duration" | "time" | "size"
                ) =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!(
                        "web-sort requires `by` in date|title|duration|size, got `{by}`"
                    ),
                });
            }
            Operation::LogLimit { limit } if *limit == 0 => {
                return Err(Error::InvalidRecipe {
                    detail: "log-limit requires limit >= 1".to_owned(),
                });
            }
            Operation::LogSample { every_n, .. } if *every_n == 0 => {
                return Err(Error::InvalidRecipe {
                    detail: "log-sample requires every_n >= 1".to_owned(),
                });
            }
            Operation::LogAnonymizeIp { ipv4_prefix_bits }
                if !matches!(ipv4_prefix_bits, 8 | 16 | 24) =>
            {
                return Err(Error::InvalidRecipe {
                    detail: "log-anonymize-ip requires ipv4_prefix_bits of 8, 16, or 24".to_owned(),
                });
            }
            Operation::LogClusterPatterns { min_count } if *min_count == 0 => {
                return Err(Error::InvalidRecipe {
                    detail: "log-cluster-patterns requires min_count >= 1".to_owned(),
                });
            }
            Operation::NetAnonymizeIp { ipv4_prefix_bits }
                if !matches!(ipv4_prefix_bits, 8 | 16 | 24) =>
            {
                return Err(Error::InvalidRecipe {
                    detail: "net-anonymize-ip requires ipv4_prefix_bits of 8, 16, or 24".to_owned(),
                });
            }
            Operation::NetLimit { limit } if *limit == 0 => {
                return Err(Error::InvalidRecipe {
                    detail: "net-limit requires limit >= 1".to_owned(),
                });
            }
            Operation::NetFilterBpf { expr } if expr.trim().is_empty() => {
                return Err(Error::InvalidRecipe {
                    detail: "net-filter-bpf requires a non-empty BPF expression".to_owned(),
                });
            }
            Operation::LogSort { by, .. }
                if !matches!(
                    by.trim().to_ascii_lowercase().as_str(),
                    "timestamp" | "time" | "severity" | "level" | "duration" | "latency" | "value" | "samples"
                ) =>
            {
                return Err(Error::InvalidRecipe {
                    detail: format!(
                        "log-sort requires `by` in timestamp|severity|duration|value, got `{by}`"
                    ),
                });
            }
            _ => {}
        }
    }
    Ok(())
}

/// Predicate controlling which input assets trigger a [`Rule`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchFilter {
    /// Optional glob matched against filename or relative path (e.g. `"*.psd"`, `"icons/**"`).
    #[serde(default)]
    pub glob: Option<String>,
    /// Optional allow-list of source formats. Empty means all supported formats match.
    #[serde(default)]
    pub formats: Vec<Format>,
    /// Optional minimum width in pixels.
    #[serde(default)]
    pub min_width: Option<u32>,
    /// Optional maximum width in pixels.
    #[serde(default)]
    pub max_width: Option<u32>,
    /// Optional minimum height in pixels.
    #[serde(default)]
    pub min_height: Option<u32>,
    /// Optional maximum height in pixels.
    #[serde(default)]
    pub max_height: Option<u32>,
    /// Optional minimum file size in bytes.
    #[serde(default)]
    pub min_bytes: Option<usize>,
    /// Optional maximum file size in bytes.
    #[serde(default)]
    pub max_bytes: Option<usize>,
    /// Require (`true`) or forbid (`false`) hidden layers.
    #[serde(default)]
    pub has_hidden_layers: Option<bool>,
    /// Require (`true`) or forbid (`false`) animations or 3D clips.
    #[serde(default)]
    pub has_animations: Option<bool>,
    /// Optional minimum 3D triangle count.
    #[serde(default)]
    pub min_triangles: Option<usize>,
    /// Optional maximum 3D triangle count.
    #[serde(default)]
    pub max_triangles: Option<usize>,
    /// Trigger only when the inspected asset contains a color matching this target.
    #[serde(default)]
    pub contains_color: Option<Rgba>,
}

/// Output format, quality, and naming specification.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputSpec {
    /// Target format. When omitted, preserves the source format (or PNG for PSD).
    #[serde(default)]
    pub format: Option<Format>,
    /// Output filename template supporting `{stem}` and `{ext}` (defaults to `"{stem}.{ext}"`).
    #[serde(default)]
    pub filename: Option<String>,
    /// Optional relative subdirectory inside the output root.
    #[serde(default)]
    pub subdir: Option<String>,
    /// JPEG/WebP quality (`1..=100`). Defaults to `88`.
    #[serde(default)]
    pub quality: Option<u8>,
}

impl OutputSpec {
    /// Resolves the output file path given `input_path`, `output_root`, and final `target_format`.
    #[must_use]
    pub fn resolve_output_path(
        &self,
        input_path: &Path,
        output_root: &Path,
        target_format: Format,
    ) -> PathBuf {
        let stem = input_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output");
        let ext = target_format.extension();
        let template = self.filename.as_deref().unwrap_or("{stem}.{ext}");
        let file_name = template.replace("{stem}", stem).replace("{ext}", ext);

        let mut dest = output_root.to_path_buf();
        if let Some(sub) = &self.subdir
            && !sub.trim().is_empty()
        {
            for comp in Path::new(sub).components() {
                if let std::path::Component::Normal(seg) = comp {
                    dest.push(seg);
                }
            }
        }
        let mut pushed_file = false;
        for comp in Path::new(&file_name).components() {
            if let std::path::Component::Normal(seg) = comp {
                dest.push(seg);
                pushed_file = true;
            }
        }
        if !pushed_file {
            dest.push(format!("{stem}.{ext}"));
        }
        dest
    }
}

/// Selector for layer or node stripping operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
#[non_exhaustive]
pub enum LayerTarget {
    /// Strip every layer/group wrapper (flattens PSD/SVG hierarchy; clears Lottie layers).
    All,
    /// Strip only hidden layers (`visible == false`, `display:none`, `hd: true`).
    Hidden,
    /// Strip layers or scene nodes whose name/ID matches a glob pattern (e.g. `"guide*"`).
    Matching {
        /// Case-insensitive glob pattern.
        pattern: String,
    },
}

/// Sizing strategy for [`Operation::Resize`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum ResizeMode {
    /// Fit inside `(width, height)` preserving aspect ratio.
    #[default]
    Fit,
    /// Stretch to exact `(width, height)`.
    Exact,
    /// Cover `(width, height)` preserving aspect ratio and center-cropping overflow.
    Fill,
}

/// Framing strategy for [`Operation::AspectFrame`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum AspectFrameMode {
    /// Fill target aspect ratio and center-crop overflow.
    #[default]
    Crop,
    /// Saliency-weighted smart crop centered on the highest-energy subject region.
    SmartCrop,
    /// Fit subject inside target aspect ratio over a soft blurred copy of the image.
    BlurFill,
    /// Fit subject inside target aspect ratio over a solid backdrop color.
    SolidFill,
}

/// Anchor placement for [`Operation::Composite`] overlays and watermarks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Anchor {
    /// Top-left corner.
    TopLeft,
    /// Top-right corner.
    TopRight,
    /// Bottom-left corner.
    BottomLeft,
    /// Bottom-right corner (default for watermarks).
    #[default]
    BottomRight,
    /// Centered on the canvas.
    Center,
}

/// Tone-mapping operator for [`Operation::Tonemap`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum TonemapMode {
    /// ACES Filmic studio curve.
    #[default]
    Aces,
    /// `AgX` neutral highlight desaturation curve.
    Agx,
    /// Simple Reinhard global curve.
    Reinhard,
}

/// PBR channel packing mode for [`Operation::ChannelPack`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum ChannelPackMode {
    /// glTF ORM (`R` = Occlusion, `G` = Roughness, `B` = Metallic).
    #[default]
    Orm,
    /// Unity HDRP Mask (`R` = Metallic, `G` = AO, `B` = Detail, `A` = Smoothness).
    MaskHdrp,
    /// Grayscale luminance in RGB preserving original Alpha.
    GrayAlpha,
}

/// Ordered/error-diffusion dithering strategy for [`Operation::Dither`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum DitherMode {
    /// Classic 4-neighbor Floyd-Steinberg error diffusion.
    #[default]
    FloydSteinberg,
    /// 4x4 Bayer ordered threshold matrix.
    Bayer4,
    /// 4-shade retro handheld green palette.
    Gameboy,
    /// Crisp 1-bit high-contrast monochrome dither.
    Mono,
}

/// A single `from -> to` entry inside [`Operation::RecolorMap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorSwap {
    /// Source color to match.
    pub from: Rgba,
    /// Destination color.
    pub to: Rgba,
}

/// Curated `HandBrake` / broadcast / social video transcoding preset.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum VideoPreset {
    /// Fast web-ready 1080p H.264 MP4 with `+faststart` and AAC 160k.
    #[default]
    #[serde(rename = "web-1080p", alias = "web1080p")]
    Web1080p,
    /// Compact web-ready 720p H.264 MP4 with `+faststart` and AAC 128k.
    #[serde(rename = "web-720p", alias = "web720p")]
    Web720p,
    /// Vertical 1080x1920 9:16 social cut (Reels / Shorts / `TikTok`).
    SocialVertical,
    /// High-compatibility 1080p60 H.264 MP4 tuned for X / Twitter.
    XTwitter,
    /// Automatically bitrate-budgeted H.264 MP4 guaranteed under 8 MB.
    #[serde(rename = "discord-8mb", alias = "discord8mb")]
    Discord8mb,
    /// Hardware-accelerated Apple H.265/HEVC (`hvc1` tag) MP4/MOV.
    AppleHevc,
    /// Studio editing intermediate Apple `ProRes` 422 MOV.
    #[serde(rename = "prores-422", alias = "prores422")]
    Prores422,
    /// High-efficiency archival AV1 + Opus video.
    ArchiveAv1,
    /// Zero-reencode lossless stream-copy container remux + `+faststart`.
    RemuxFast,
    /// 2-pass palette-optimized high-quality animated GIF.
    GifHq,
    /// 4x4 timestamped visual storyboard contact sheet PNG.
    ThumbnailSheet,
}

/// Video codec selection for [`Operation::VideoCodec`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum VideoCodec {
    /// Automatically choose the best codec for the target container (hardware-first).
    #[default]
    Auto,
    /// H.264 / AVC (`h264_videotoolbox` / `h264_nvenc` / `libx264`).
    #[serde(alias = "avc", alias = "x264")]
    H264,
    /// H.265 / HEVC (`hevc_videotoolbox` / `hevc_nvenc` / `libx265`).
    #[serde(alias = "hevc", alias = "x265")]
    H265,
    /// AV1 (`av1_nvenc` / `libsvtav1`).
    Av1,
    /// VP9 (`libvpx-vp9`) for `WebM`.
    Vp9,
    /// Apple `ProRes` 422 (`prores_videotoolbox` / `prores_ks`).
    Prores,
    /// Motion JPEG (`mjpeg`, pure-Rust compatible).
    Mjpeg,
    /// Lossless zero-reencode stream copy (`-c copy`).
    Copy,
}

/// A deterministic transformation step in an Export² pipeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Operation {
    /// Remove layers (PSD, SVG, Lottie) or scene nodes (GLB/glTF).
    StripLayers {
        /// Which layers or nodes to strip.
        target: LayerTarget,
    },
    /// Flatten layer hierarchy while keeping visible artwork.
    Flatten,
    /// Replace or shift a color across pixels, vectors, Lottie keyframes, or 3D materials.
    Recolor {
        /// Source color to match (hex, `rgb(...)`, or CSS name like `"red"`).
        from: Rgba,
        /// Destination color (hex, `rgb(...)`, or CSS name like `"blue"`).
        to: Rgba,
        /// Match tolerance in `0.0..=1.0` (defaults to `0.25`).
        #[serde(default = "default_tolerance")]
        tolerance: f32,
        /// Optional material or layer name glob to restrict recoloring (primarily 3D materials).
        #[serde(default)]
        target_name: Option<String>,
    },
    /// Atomically map an entire color palette in a single pass (e.g. Light <-> Dark theme swap).
    RecolorMap {
        /// Ordered `from -> to` color mappings evaluated once per pixel/element.
        pairs: Vec<ColorSwap>,
        /// Match tolerance in `0.0..=1.0` (defaults to `0.25`).
        #[serde(default = "default_tolerance")]
        tolerance: f32,
        /// Optional material name glob for 3D scenes.
        #[serde(default)]
        target_name: Option<String>,
    },
    /// Resize canvas, raster dimensions, or embedded 3D textures.
    Resize {
        /// Target width in pixels.
        #[serde(default)]
        width: Option<u32>,
        /// Target height in pixels.
        #[serde(default)]
        height: Option<u32>,
        /// Aspect-ratio strategy.
        #[serde(default)]
        mode: ResizeMode,
    },
    /// Fit and center artwork inside a fixed `width x height` canvas with optional margin and background.
    Pad {
        /// Final canvas width in pixels.
        width: u32,
        /// Final canvas height in pixels.
        height: u32,
        /// Optional fill color (`None` = transparent).
        #[serde(default)]
        background: Option<Rgba>,
        /// Safe inner margin in pixels on each side.
        #[serde(default)]
        margin: u32,
    },
    /// Crop transparent or uniform outer borders (raster, PSD, rasterized SVG).
    Trim {
        /// Per-channel delta tolerance (`0..=255`).
        #[serde(default)]
        tolerance: u8,
    },
    /// Remove a solid/edge-connected backdrop into smooth transparent alpha (raster, PSD, SVG).
    RemoveBg {
        /// Color distance tolerance (`0..=255`, defaults to `28`).
        #[serde(default = "default_bg_tolerance")]
        tolerance: u8,
        /// Soft alpha feathering band beyond `tolerance` (`0..=120`, defaults to `16`).
        #[serde(default = "default_bg_feather")]
        feather: u8,
        /// Optional explicit backdrop color (`None` auto-samples the top-left corner).
        #[serde(default)]
        background: Option<Rgba>,
    },
    /// Composite an external PNG/SVG watermark or badge onto the asset.
    Composite {
        /// Path to the overlay PNG or SVG file.
        overlay_path: String,
        /// Corner or center placement anchor.
        #[serde(default)]
        anchor: Anchor,
        /// Relative width of overlay compared to base image (`0.05..=1.0`, defaults to `0.22`).
        #[serde(default = "default_overlay_scale")]
        scale: f32,
        /// Overlay opacity (`0.0..=1.0`, defaults to `0.85`).
        #[serde(default = "default_overlay_opacity")]
        opacity: f32,
        /// Margin in pixels from edges (defaults to `16`).
        #[serde(default = "default_overlay_margin")]
        margin: u32,
    },
    /// Convert asset colors to grayscale.
    Grayscale,
    /// Invert RGB color channels.
    Invert,
    /// Studio tone and color grading (brightness, contrast, saturation, hue shift, and blur).
    AdjustColor {
        /// Brightness offset in `-1.0..=1.0` (`0.0` = neutral).
        #[serde(default)]
        brightness: f32,
        /// Contrast offset in `-1.0..=1.0` (`0.0` = neutral).
        #[serde(default)]
        contrast: f32,
        /// Saturation offset in `-1.0..=1.0` (`0.0` = neutral, `-1.0` = grayscale).
        #[serde(default)]
        saturation: f32,
        /// Hue rotation in degrees (`-180.0..=180.0`).
        #[serde(default)]
        hue_rotate: f32,
        /// Box blur radius in pixels (`0.0..=24.0`).
        #[serde(default)]
        blur: f32,
    },
    /// Map luminance smoothly from a shadow tint to a highlight tint.
    Duotone {
        /// Dark shadow color.
        shadow: Rgba,
        /// Bright highlight color.
        highlight: Rgba,
    },
    /// Frame an image to a social or storefront aspect ratio (`1:1`, `16:9`, `9:16`, `4:5`, OG).
    AspectFrame {
        /// Aspect ratio width component (e.g. `16`).
        ratio_w: u32,
        /// Aspect ratio height component (e.g. `9`).
        ratio_h: u32,
        /// Target output width in pixels (height derived from `ratio_w:ratio_h`).
        #[serde(default = "default_frame_width")]
        width: u32,
        /// Framing strategy (`crop`, `blur-fill`, or `solid-fill`).
        #[serde(default)]
        mode: AspectFrameMode,
        /// Optional backdrop color for `solid-fill`.
        #[serde(default)]
        background: Option<Rgba>,
    },
    /// Stamp a crisp bitmap text label or watermark onto the image.
    Stamp {
        /// Label text (supports `{width}x{height}` token).
        text: String,
        /// Placement anchor.
        #[serde(default)]
        anchor: Anchor,
        /// Text foreground color (defaults to white).
        #[serde(default = "default_stamp_color")]
        color: Rgba,
        /// Opacity in `0.0..=1.0` (defaults to `0.9`).
        #[serde(default = "default_overlay_opacity")]
        opacity: f32,
        /// Pixel scale multiplier (`1..=6`, defaults to `2`).
        #[serde(default = "default_stamp_scale")]
        scale: u32,
    },
    /// Optimize 3D mesh density and optionally cap embedded texture dimensions.
    #[serde(rename = "decimate-3d", alias = "decimate3d")]
    Decimate3d {
        /// Target triangle retention ratio in `(0.0, 1.0]` (e.g. `0.5`).
        #[serde(default = "default_decimate_ratio")]
        ratio: f32,
        /// Optional max width/height for embedded 3D textures.
        #[serde(default)]
        max_texture_size: Option<u32>,
    },
    /// Automatically fit encoded raster output under a target byte budget (KB) by optimizing quality/scale.
    TargetSize {
        /// Target maximum file size in kilobytes (e.g. `150`).
        max_kb: u32,
        /// Minimum JPEG/WebP quality floor (`10..=95`, defaults to `40`).
        #[serde(default = "default_min_quality")]
        min_quality: u8,
    },
    /// Apply a `.cube` 3D LUT or built-in filmic studio LUT (`kodak-2383`, `fuji-velvia`, `bleach-bypass`, `warm-film`).
    #[serde(rename = "lut-3d", alias = "lut3d")]
    Lut3d {
        /// Preset name or custom `.cube` title.
        #[serde(default = "default_lut_preset")]
        preset: String,
        /// Optional raw Adobe `.cube` file text (overrides `preset` when non-empty).
        #[serde(default)]
        cube_data: Option<String>,
        /// Blend strength (`0.0..=1.0`, defaults to `0.85`).
        #[serde(default = "default_overlay_opacity")]
        intensity: f32,
    },
    /// Remove animation clips (GLB/glTF) or freeze animation to its opening frame (Lottie).
    StripAnimations {
        /// Optional clip name glob. Omit to strip all animations.
        #[serde(default)]
        pattern: Option<String>,
    },
    /// Remove editor metadata, XML comments, EXIF chunks, and glTF `extras`.
    StripMetadata,
    /// Scale a 3D model uniformly across all axes.
    #[serde(rename = "scale-3d", alias = "scale3d")]
    Scale3d {
        /// Uniform multiplier (e.g. `0.01` to convert cm → m).
        factor: f32,
    },
    /// Center a 3D mesh at the origin, optionally grounding at `y = 0` and normalizing to unit bounds.
    #[serde(rename = "center-3d", alias = "center3d")]
    Center3d {
        /// Align bottom of bounding box to `y = 0`.
        #[serde(default)]
        ground_y: bool,
        /// Uniformly scale so max bounding extent equals `1.0`.
        #[serde(default)]
        normalize_unit: bool,
    },
    /// Apply HDR/SDR filmic tone mapping (`aces`, `agx`, `reinhard`) with exposure EV adjustment.
    Tonemap {
        /// Tone-mapping curve.
        #[serde(default)]
        mode: TonemapMode,
        /// Exposure offset in stops (`-6.0..=6.0`, defaults to `0.0`).
        #[serde(default)]
        exposure: f32,
    },
    /// Convert height/albedo luminance into a tangent-space normal map using a 3x3 Sobel filter.
    NormalMap {
        /// Bump strength multiplier (`0.1..=16.0`, defaults to `2.5`).
        #[serde(default = "default_normal_strength")]
        strength: f32,
        /// Flip green channel for DirectX vs OpenGL convention.
        #[serde(default)]
        invert_y: bool,
    },
    /// Synthesize a PBR channel-packed texture (`orm`, `mask-hdrp`, `gray-alpha`).
    ChannelPack {
        /// Target engine packing layout.
        #[serde(default)]
        mode: ChannelPackMode,
    },
    /// Offset and cosine-blend seams to synthesize a seamlessly tileable texture.
    TileSeamless {
        /// Edge cross-fade fraction (`0.05..=0.45`, defaults to `0.2`).
        #[serde(default = "default_tile_blend")]
        blend_pct: f32,
    },
    /// Apply ordered or error-diffusion dithering and color quantization.
    Dither {
        /// Dithering algorithm or retro palette.
        #[serde(default)]
        mode: DitherMode,
        /// Color levels per channel (`2..=16`, defaults to `4`).
        #[serde(default = "default_dither_colors")]
        colors: u8,
    },
    /// Mosaic pixelation into crisp square blocks.
    Pixelate {
        /// Block width/height in pixels (`2..=64`, defaults to `8`).
        #[serde(default = "default_pixelate_block")]
        block_size: u32,
    },
    /// Print-inspired halftone dot screen rendering.
    Halftone {
        /// Dot cell pitch in pixels (`4..=24`, defaults to `8`).
        #[serde(default = "default_halftone_cell")]
        cell_size: u32,
    },
    /// Stamp a deterministic high-contrast QR-style verification badge onto the image.
    QrStamp {
        /// Payload text or URL encoded into the matrix badge.
        data: String,
        /// Corner or center placement anchor.
        #[serde(default)]
        anchor: Anchor,
        /// Relative badge width (`0.10..=0.45`, defaults to `0.18`).
        #[serde(default = "default_qr_scale")]
        scale: f32,
    },
    /// Peak-normalize PCM audio to `target_db` (default `-1.0` dBFS).
    AudioNormalize {
        /// Target peak loudness in dBFS (`-24.0..=0.0`, defaults to `-1.0`).
        #[serde(default = "default_audio_target_db")]
        target_db: f32,
    },
    /// Trim PCM audio starting at `start_secs` for an optional `duration_secs`.
    AudioTrim {
        /// Trim start offset in seconds.
        #[serde(default)]
        start_secs: f32,
        /// Optional output duration in seconds.
        #[serde(default)]
        duration_secs: Option<f32>,
    },
    /// Apply smooth linear fade-in and fade-out ramps to PCM audio.
    AudioFade {
        /// Fade-in duration in seconds.
        #[serde(default = "default_fade_secs")]
        fade_in_secs: f32,
        /// Fade-out duration in seconds.
        #[serde(default = "default_fade_secs")]
        fade_out_secs: f32,
    },
    /// Adjust PCM audio volume by `gain_db` decibels.
    AudioGain {
        /// Gain offset in decibels (`-36.0..=24.0`).
        #[serde(default)]
        gain_db: f32,
    },
    /// Reverse PCM audio samples in time.
    AudioReverse,
    /// Downmix multi-channel PCM audio to mono.
    AudioMono,
    /// Resample PCM audio playback speed/pitch by `factor` (`0.25..=4.0`).
    AudioSpeed {
        /// Speed multiplier (`1.0` = original).
        #[serde(default = "default_speed_factor")]
        factor: f32,
    },
    /// Apple Vision neural foreground subject cutout (`VNGenerateForegroundInstanceMaskRequest`)
    /// on macOS, falling back to edge flood-fill background removal on other platforms/WASM.
    VisionCutout,
    /// Apple Vision privacy redaction blurring detected faces and/or OCR text regions.
    VisionRedact {
        /// Blur detected human faces (`VNDetectFaceRectanglesRequest`).
        #[serde(default = "default_true")]
        faces: bool,
        /// Blur detected OCR text lines (`VNRecognizeTextRequest`).
        #[serde(default = "default_true")]
        text: bool,
        /// Gaussian blur radius in pixels.
        #[serde(default = "default_redact_blur")]
        blur_radius: f32,
    },
    /// Apple Vision document segmentation & perspective deskew (`VNDetectDocumentSegmentationRequest`).
    VisionDeskew,
    /// Run a local Core ML `.mlpackage` / `.mlmodelc` model on the Apple Neural Engine (`ANE`).
    #[serde(rename = "coreml")]
    CoreMl {
        /// Model path or cached name in `~/.config/export2/models/`.
        model: String,
        /// Target compute units (`ane`, `all`, `gpu`, or `cpu`).
        #[serde(default = "default_coreml_compute")]
        compute: String,
    },
    /// Apply a curated HandBrake/broadcast video preset (`web-1080p`, `apple-hevc`, `discord-8mb`, `remux-fast`, etc.).
    VideoPreset {
        /// Preset profile name.
        #[serde(default)]
        preset: VideoPreset,
    },
    /// Configure explicit video codec, quality (CRF), bitrate, and hardware acceleration.
    VideoCodec {
        /// Target video codec (`auto`, `h264`, `h265`, `av1`, `vp9`, `prores`, `mjpeg`, `copy`).
        #[serde(default)]
        codec: VideoCodec,
        /// Constant rate factor (`0..=51`, lower is higher quality).
        #[serde(default)]
        crf: Option<u8>,
        /// Target video bitrate in kbps (overrides CRF when set).
        #[serde(default)]
        bitrate_kbps: Option<u32>,
        /// Prefer GPU/Media Engine hardware encoders (`VideoToolbox`, `NVENC`, `QSV`, `VAAPI`).
        #[serde(default = "default_true")]
        hw_accel: bool,
    },
    /// Trim a video clip starting at `start_secs` until `end_secs` or for `duration_secs`.
    VideoTrim {
        /// Start offset in seconds.
        #[serde(default)]
        start_secs: f64,
        /// Optional end timestamp in seconds.
        #[serde(default)]
        end_secs: Option<f64>,
        /// Optional output duration in seconds.
        #[serde(default)]
        duration_secs: Option<f64>,
    },
    /// Change video frame rate (e.g. `24`, `30`, `60`, `15`).
    VideoFps {
        /// Target frames per second (`0.5..=240.0`).
        fps: f32,
    },
    /// Speed up or slow down video (and audio pitch-preservingly) by `factor` (`0.25..=8.0`).
    VideoSpeed {
        /// Playback speed multiplier (`2.0` = 2x timelapse, `0.5` = half-speed slow-mo).
        #[serde(default = "default_speed_factor")]
        factor: f32,
    },
    /// Strip all audio tracks from a video cleanly.
    VideoMute,
    /// Relocate MP4/MOV `moov` atom before `mdat` for instant progressive web streaming.
    VideoFaststart,
    /// Deinterlace broadcast interlaced video (`bwdif` / scanline blend).
    VideoDeinterlace,
    /// Automatically detect and crop black letterbox/pillarbox bars (`HandBrake` autocrop).
    VideoAutocrop,
    /// Extract a single full-resolution video frame at `at_secs`.
    VideoExtractFrame {
        /// Timestamp in seconds (`0.0` for first frame).
        #[serde(default)]
        at_secs: f64,
    },
    /// Render a `cols x rows` timestamped storyboard contact sheet from video frames.
    VideoContactSheet {
        /// Grid columns (`1..=16`, defaults to `4`).
        #[serde(default = "default_contact_grid")]
        cols: u32,
        /// Grid rows (`1..=16`, defaults to `3`).
        #[serde(default = "default_contact_rows")]
        rows: u32,
    },
    /// Burn SRT/VTT/ASS subtitle text directly onto video frames.
    VideoBurnSubtitles {
        /// Raw SRT/VTT/ASS subtitle content (or path on native CLI).
        subtitle_text: String,
        /// Optional font size in pixels.
        #[serde(default)]
        font_size: Option<u32>,
        /// Optional caption text color.
        #[serde(default)]
        color: Option<Rgba>,
    },
    /// Select audio/subtitle tracks, preserve chapters, configure audio codec/bitrate, or downmix 5.1 to stereo.
    VideoTracks {
        /// Zero-based audio stream index to select (e.g. `0` = first audio track, `1` = second).
        #[serde(default)]
        audio_track: Option<u32>,
        /// Zero-based embedded subtitle stream index to keep or extract.
        #[serde(default)]
        subtitle_track: Option<u32>,
        /// Preserve all audio tracks from the source container (`-map 0:a?`).
        #[serde(default)]
        keep_all_audio: bool,
        /// Preserve source chapter markers (`-map_chapters 0`).
        #[serde(default = "default_true")]
        keep_chapters: bool,
        /// Explicit audio codec (`copy`, `aac`, `opus`, `flac`, `ac3`, `mp3`).
        #[serde(default)]
        audio_codec: Option<String>,
        /// Explicit audio bitrate in kbps (e.g. `128`, `192`, `320`).
        #[serde(default)]
        audio_bitrate_kbps: Option<u32>,
        /// Downmix surround (5.1/7.1) audio cleanly to stereo (`-ac 2`).
        #[serde(default)]
        downmix_stereo: bool,
    },
    /// Mux a soft (selectable, non-burned) subtitle track into MP4/MOV/MKV/WebM.
    VideoMuxSubtitle {
        /// Raw subtitle text (any of the 10 supported formats) or file path on native CLI.
        subtitle_text: String,
        /// ISO 639-2 language code (e.g. `"eng"`, `"jpn"`, `"fra"`).
        #[serde(default)]
        language: Option<String>,
        /// Optional track title shown in video players.
        #[serde(default)]
        title: Option<String>,
    },
    /// Tonemap HDR10/HLG video to Rec.709 SDR using `zscale` + filmic tonemapping (`hable`, `mobius`, `reinhard`).
    VideoHdrToSdr {
        /// Tonemapping curve (`"hable"`, `"mobius"`, or `"reinhard"`).
        #[serde(default = "default_hdr_mode")]
        mode: String,
    },
    /// Advanced HandBrake/FFmpeg encoding options (10-bit, 2-pass, hardware decode, pixel format, GOP, CFR, lossless copy).
    VideoEncodeOpts {
        /// Explicit pixel format (e.g. `"yuv420p"`, `"yuv420p10le"`, `"yuv444p"`).
        #[serde(default)]
        pix_fmt: Option<String>,
        /// Encode 10-bit color (`yuv420p10le` / Main10 HEVC/AV1/ProRes).
        #[serde(default)]
        ten_bit: bool,
        /// Explicit keyframe / GOP interval in frames (e.g. `48`, `60`, `120`).
        #[serde(default)]
        gop: Option<u32>,
        /// Enable true 2-pass ABR encoding when targeting a bitrate or file-size budget.
        #[serde(default)]
        two_pass: bool,
        /// Enable hardware-accelerated video decoding (`-hwaccel videotoolbox/cuda/qsv/vaapi`).
        #[serde(default)]
        hwaccel_decode: bool,
        /// Convert variable frame rate (VFR) captures to constant frame rate (CFR).
        #[serde(default)]
        vsync_cfr: bool,
        /// Encoder tune hint (`"film"`, `"animation"`, `"grain"`, `"fastdecode"`, `"zerolatency"`).
        #[serde(default)]
        tune: Option<String>,
        /// Perform keyframe-aligned lossless stream-copy trim/remux (`-c copy`) without re-encoding.
        #[serde(default)]
        lossless_copy: bool,
    },
    /// Rotate video by 90/180/270 degrees and/or mirror horizontally or vertically.
    VideoRotate {
        /// Clockwise rotation in degrees (`0`, `90`, `180`, `270`, or `-90`).
        #[serde(default)]
        degrees: i32,
        /// Mirror horizontally (`hflip`).
        #[serde(default)]
        flip_h: bool,
        /// Mirror vertically (`vflip`).
        #[serde(default)]
        flip_v: bool,
    },
    /// Crop video frames to an explicit `(x, y, width, height)` rectangle.
    VideoCrop {
        /// Left crop offset in pixels.
        #[serde(default)]
        x: u32,
        /// Top crop offset in pixels.
        #[serde(default)]
        y: u32,
        /// Output crop width in pixels.
        width: u32,
        /// Output crop height in pixels.
        height: u32,
    },
    /// Apply smooth black fade-in and/or fade-out ramps to video and optionally audio.
    VideoFade {
        /// Fade-in duration in seconds (`0.0` disables).
        #[serde(default = "default_fade_secs")]
        fade_in_secs: f32,
        /// Fade-out duration in seconds (`0.0` disables).
        #[serde(default = "default_fade_secs")]
        fade_out_secs: f32,
        /// Also fade audio in/out to match video ramps.
        #[serde(default = "default_true")]
        fade_audio: bool,
    },
    /// Video cleanup: temporal denoising (`hqdn3d`), unsharp mask sharpening, and 2-pass stabilization (`vidstab`).
    VideoCleanup {
        /// Denoise strength (`0.0..=10.0`, `0.0` disables).
        #[serde(default)]
        denoise: f32,
        /// Sharpen strength (`0.0..=3.0`, `0.0` disables).
        #[serde(default)]
        sharpen: f32,
        /// Run 2-pass camera stabilization (`vidstabdetect` + `vidstabtransform` on native `FFmpeg`).
        #[serde(default)]
        stabilize: bool,
    },
    /// Reverse video playback or create a seamless forward+reverse boomerang loop.
    VideoReverse {
        /// When `true`, plays forward then reversed as a seamless boomerang loop.
        #[serde(default)]
        boomerang: bool,
    },
    /// Replace a video's audio track with an external audio file (or mix with original audio).
    VideoReplaceAudio {
        /// Path to external audio file (`.wav`, `.mp3`, `.m4a`, `.aac`, `.opus`, `.flac`).
        audio_path: String,
        /// Mix ratio of original audio (`0.0` = full replace, `0.25` = duck original to 25% behind new audio).
        #[serde(default)]
        mix_original: f32,
    },
    /// Composite an image or video watermark / picture-in-picture overlay onto video frames.
    VideoOverlay {
        /// Path to overlay image/video (`.png`, `.svg`, `.mp4`, `.mov`, `.webm`).
        overlay_path: String,
        /// Placement anchor corner or center.
        #[serde(default)]
        anchor: Anchor,
        /// Relative overlay width (`0.05..=1.0`, defaults to `0.22`).
        #[serde(default = "default_overlay_scale")]
        scale: f32,
        /// Overlay opacity (`0.05..=1.0`, defaults to `0.95`).
        #[serde(default = "default_overlay_opacity")]
        opacity: f32,
        /// Edge inset margin in pixels.
        #[serde(default = "default_overlay_margin")]
        margin: u32,
    },
    /// Broadcast EBU R128 2-pass loudness normalization (`loudnorm`, default `-14 LUFS` web / `-24 LUFS` broadcast).
    VideoLoudnorm {
        /// Target integrated loudness in LUFS (`-70.0..=-5.0`, defaults to `-14.0`).
        #[serde(default = "default_target_lufs")]
        target_lufs: f32,
        /// Maximum true peak in dBTP (`-9.0..=0.0`, defaults to `-1.5`).
        #[serde(default = "default_true_peak_db")]
        true_peak_db: f32,
        /// Target loudness range in LU (`1.0..=50.0`, defaults to `11.0`).
        #[serde(default = "default_lra")]
        lra: f32,
    },
    /// Detect dead-air silent spans (`silencedetect`) and jump-cut them cleanly out of video and audio.
    VideoTrimSilence {
        /// Silence noise floor threshold in dB (`-90.0..=0.0`, defaults to `-35.0`).
        #[serde(default = "default_silence_db")]
        noise_db: f32,
        /// Minimum contiguous silence duration in seconds before cutting (`0.05..=30.0`, defaults to `0.5`).
        #[serde(default = "default_min_silence_secs")]
        min_silence_secs: f32,
    },
    /// Shift all subtitle cue timestamps by `offset_ms` milliseconds (clamped at 0).
    SubShift {
        /// Signed offset in milliseconds (e.g. `1500` or `-500`).
        offset_ms: i64,
    },
    /// Scale subtitle timing speed by `factor` (e.g. `25.0 / 23.976` for PAL/NTSC sync).
    SubSpeed {
        /// Timing multiplier (`1.0` = unchanged).
        #[serde(default = "default_sub_speed")]
        factor: f32,
    },
    /// Clean subtitles: remove SDH annotations (`[music]`), strip inline tags, and repair overlapping cues.
    SubClean {
        /// Strip `[music]` / `(laughs)` hearing-impaired cues.
        #[serde(default = "default_true")]
        strip_sdh: bool,
        /// Clamp overlapping cue end times to the next cue's start time.
        #[serde(default = "default_true")]
        fix_overlaps: bool,
        /// Strip inline HTML/ASS override tags (`<i>`, `{\an8}`).
        #[serde(default = "default_true")]
        strip_formatting: bool,
    },
    /// Reflow subtitle lines cleanly to broadcast width (default `42` characters per line).
    SubWrap {
        /// Maximum characters per line (`12..=200`, defaults to `42`).
        #[serde(default = "default_sub_wrap")]
        max_chars: usize,
    },
    /// Apply typography and color styling to subtitle exports (ASS/SSA/VTT/TTML/HTML).
    SubStyle {
        /// Font family name (e.g. `"Inter"`, `"Arial"`).
        #[serde(default)]
        font: Option<String>,
        /// Font size in points/pixels.
        #[serde(default)]
        font_size: Option<u32>,
        /// Primary caption color.
        #[serde(default)]
        color: Option<Rgba>,
        /// Outline/stroke color.
        #[serde(default)]
        outline_color: Option<Rgba>,
    },
    /// Linear-light photo & Camera RAW development (exposure EV, white balance, highlights/shadows, vibrance).
    RawDevelop {
        /// Exposure compensation in EV stops (`-4.0..=4.0`, defaults to `0.0`).
        #[serde(default)]
        exposure_ev: f32,
        /// White balance temperature shift (`-1.0` cool .. `1.0` warm, defaults to `0.0`).
        #[serde(default)]
        temperature: f32,
        /// White balance green-magenta tint shift (`-1.0..=1.0`, defaults to `0.0`).
        #[serde(default)]
        tint: f32,
        /// Highlight recovery/boost (`-1.0..=1.0`, defaults to `0.0`).
        #[serde(default)]
        highlights: f32,
        /// Shadow lift/crush (`-1.0..=1.0`, defaults to `0.0`).
        #[serde(default)]
        shadows: f32,
        /// Skin-tone-safe selective saturation (`-1.0..=1.0`, defaults to `0.0`).
        #[serde(default)]
        vibrance: f32,
    },
    /// Physically rotate/flip pixels to match EXIF Orientation (`1..=8`) so photos render upright everywhere.
    AutoOrient,
    /// Strip GPS / location EXIF metadata while preserving clean image output.
    StripGps,
    /// Prepress print preparation: CMYK gamut soft-proof, edge-extended bleed, crop marks, DPI, and TAC ink limit.
    PrintPrep {
        /// Print resolution in DPI (`72..=1200`, defaults to `300`).
        #[serde(default = "default_print_dpi")]
        dpi: u32,
        /// Edge bleed around trim box in millimeters (`0.0..=25.0`, defaults to `3.0`).
        #[serde(default = "default_bleed_mm")]
        bleed_mm: f32,
        /// Draw crisp corner trim crop marks and CMYK registration bar in the slug margin.
        #[serde(default = "default_true")]
        crop_marks: bool,
        /// Apply FOGRA39/SWOP CMYK soft-proof and emit true `/DeviceCMYK` PDF or 4-channel CMYK TIFF.
        #[serde(default = "default_true")]
        cmyk_softproof: bool,
        /// Total Area Coverage (TAC) ink limit percentage (`200..=400`, defaults to `300`).
        #[serde(default = "default_ink_limit")]
        ink_limit_pct: u16,
    },
    /// Embed EXIF `Artist`/`Copyright` and XMP `dc:creator`/`dc:rights` tags into exported JPEG/PNG/DNG photos.
    CopyrightTag {
        /// Photographer or studio creator name.
        #[serde(default)]
        artist: Option<String>,
        /// Copyright notice string (e.g. `"© 2026 Studio"`).
        #[serde(default)]
        copyright: Option<String>,
    },
    /// Extract a 1-based inclusive page, slide, or chapter range from a document (`PDF`/`PPTX`/`EPUB`/`DOCX`/`MD`/`RTF`).
    DocPageRange {
        /// First page/slide/chapter to keep (1-based, defaults to `1`).
        #[serde(default = "default_doc_start")]
        start: usize,
        /// Optional inclusive last page/slide/chapter to keep (omit for end of document).
        #[serde(default)]
        end: Option<usize>,
    },
    /// Stamp a text watermark across every page or slide of a document (`PDF`/`HTML`/`EPUB`/`SVG`/`PNG`).
    DocWatermark {
        /// Watermark text (e.g. `"CONFIDENTIAL"` or `"DRAFT"`).
        text: String,
        /// Opacity in `0.05..=1.0` (defaults to `0.22`).
        #[serde(default = "default_doc_watermark_opacity")]
        opacity: f32,
        /// Rotation angle in degrees (defaults to `38.0`).
        #[serde(default = "default_doc_watermark_angle")]
        angle_deg: f32,
        /// Optional watermark color (defaults to cool slate gray).
        #[serde(default)]
        color: Option<Rgba>,
    },
    /// Compress embedded images inside `DOCX`, `PPTX`, `EPUB`, or `PDF` containers in place to slash file size.
    DocCompressImages {
        /// Maximum width in pixels for embedded images (defaults to `1600`).
        #[serde(default = "default_doc_max_width")]
        max_width: u32,
        /// Target JPEG quality `1..=100` for recompressed embedded images (defaults to `78`).
        #[serde(default = "default_doc_quality")]
        quality: u8,
    },
    /// Strip author, creator, company, and editorial privacy metadata from `PDF`, `DOCX`, `PPTX`, `EPUB`, or `RTF`.
    DocStripMetadata,
    /// Select and reorder specific columns in a spreadsheet or structured dataset (`CSV`/`TSV`/`XLSX`/`JSON`/`JSONL`/`YAML`/`TOML`/`XML`).
    DataSelectColumns {
        /// Ordered list of column names to keep.
        columns: Vec<String>,
    },
    /// Filter dataset rows using a column predicate (`eq`, `neq`, `contains`, `starts_with`, `gt`, `gte`, `lt`, `lte`, `non_empty`).
    DataFilter {
        /// Target column name.
        column: String,
        /// Comparison operator (`eq`, `neq`, `contains`, `starts_with`, `gt`, `gte`, `lt`, `lte`, `non_empty`).
        #[serde(default = "default_data_filter_op")]
        cmp: String,
        /// Value to compare against.
        #[serde(default)]
        value: String,
    },
    /// Sort dataset rows by a column (numeric when values parse as floats, otherwise case-insensitive lexicographic).
    DataSort {
        /// Target column name to sort by.
        column: String,
        /// Sort descending when `true` (defaults to ascending).
        #[serde(default)]
        descending: bool,
    },
    /// Remove duplicate rows across all columns or a specified key column subset (preserving first occurrence).
    DataDedupe {
        /// Optional subset of key columns to deduplicate on (`None` = full row match).
        #[serde(default)]
        columns: Option<Vec<String>>,
    },
    /// Slice dataset rows to `offset..offset+limit` for pagination or sampling.
    DataLimit {
        /// Zero-based starting row index (defaults to `0`).
        #[serde(default)]
        offset: usize,
        /// Maximum number of rows to keep (defaults to `100`).
        #[serde(default = "default_data_limit")]
        limit: usize,
    },
    /// Detect and redact PII (emails, phone numbers, SSNs, IPv4 addresses, API keys/tokens) across dataset columns.
    DataMaskPii {
        /// Optional explicit list of columns to redact (`None` = auto-detect PII columns and patterns).
        #[serde(default)]
        columns: Option<Vec<String>>,
    },
    /// Sort localization or configuration keys deterministically (ascending or descending).
    LocSortKeys {
        /// Sort descending when `true` (default ascending).
        #[serde(default)]
        descending: bool,
    },
    /// Remove duplicate keys in a localization or configuration catalog (keeping the last entry).
    LocDedupeKeys,
    /// Filter localization or configuration entries by locale, missing-only status, or key prefix.
    LocFilter {
        /// Keep only translations for this locale alongside the source language.
        #[serde(default)]
        locale: Option<String>,
        /// Keep only entries with empty / missing translations.
        #[serde(default)]
        missing_only: bool,
        /// Keep only entries whose key starts with this prefix.
        #[serde(default)]
        prefix: Option<String>,
    },
    /// Fill missing / empty translations from the source string (optionally prefixed with `fallback`).
    LocFillMissing {
        /// Optional prefix prepended to auto-filled source strings (e.g. `"[TODO] "`).
        #[serde(default)]
        fallback: Option<String>,
    },
    /// Normalize format placeholders across platforms (`"printf"`, `"apple"`, `"icu"`, `"mustache"`).
    LocNormalizePlaceholders {
        /// Target placeholder syntax (`"printf"`, `"apple"`, `"icu"`, or `"mustache"`).
        #[serde(default = "default_loc_placeholder_style")]
        style: String,
    },
    /// Redact detected unmasked secrets and credentials (`API_KEY`, `SECRET`, `TOKEN`, `PASSWORD`, DSNs) with `REDACTED`.
    LocRedactSecrets,
    /// Simplify geospatial lines and polygon rings using Ramer-Douglas-Peucker with a meter tolerance.
    GeoSimplify {
        /// Simplification tolerance in meters (e.g. `10.0`).
        #[serde(default = "default_geo_tolerance_m")]
        tolerance_m: f64,
    },
    /// Round geospatial coordinates to a fixed decimal precision (`0..=10`, RFC 7946 recommends `6`).
    GeoRoundPrecision {
        /// Fractional decimal places (`0..=10`, default `6`).
        #[serde(default = "default_geo_decimals")]
        decimals: u8,
    },
    /// Clip and filter geospatial features to a WGS84 bounding box `[min_lon, min_lat, max_lon, max_lat]`.
    GeoClipBbox {
        /// Western longitude bound (`-180.0..=180.0`).
        min_lon: f64,
        /// Southern latitude bound (`-90.0..=90.0`).
        min_lat: f64,
        /// Eastern longitude bound (`-180.0..=180.0`).
        max_lon: f64,
        /// Northern latitude bound (`-90.0..=90.0`).
        max_lat: f64,
    },
    /// Enforce RFC 7946 Right-Hand Rule polygon winding (CCW exterior, CW holes), close rings, and clamp invalid WGS84 coordinates.
    GeoRewind,
    /// Filter geospatial features by geometry type and/or property key/value substring.
    GeoFilter {
        /// Optional geometry type filter (`Point`, `LineString`, `Polygon`, `MultiLineString`, `MultiPolygon`, `MultiPoint`).
        #[serde(default)]
        geometry_type: Option<String>,
        /// Optional property key that must exist on matching features.
        #[serde(default)]
        property_key: Option<String>,
        /// Optional case-insensitive substring matched against `property_key`'s value.
        #[serde(default)]
        property_value: Option<String>,
    },
    /// Strip non-whitelisted properties from geospatial features (or strip all properties when `keep_keys` is empty/omitted).
    GeoStripProperties {
        /// Optional list of property keys to preserve (e.g. `["name", "category"]`).
        #[serde(default)]
        keep_keys: Option<Vec<String>>,
    },
    /// Reverse-complement DNA/RNA sequences (IUPAC-aware) and reverse Phred quality strings in lockstep.
    BioReverseComplement,
    /// Transcribe DNA to RNA (`T -> U`) when `to_rna == true`, or reverse-transcribe RNA to DNA (`U -> T`).
    BioTranscribe {
        /// Transcribe to RNA when `true` (default), or reverse-transcribe to DNA when `false`.
        #[serde(default = "default_true")]
        to_rna: bool,
    },
    /// Translate nucleotide sequences to 1-letter amino acid protein sequences (NCBI Genetic Code 1).
    BioTranslate {
        /// Reading frame (`1`, `2`, or `3`, defaults to `1`).
        #[serde(default = "default_bio_frame")]
        frame: u8,
    },
    /// Trim low-quality Phred+33 bases from both 5' and 3' ends of `FASTQ` reads.
    BioTrimQuality {
        /// Minimum Phred quality score (`0..=93`, defaults to `20`).
        #[serde(default = "default_bio_phred")]
        min_phred: u8,
    },
    /// Filter sequences, reads, or genomic intervals by minimum and optional maximum length (bp/aa).
    BioFilterLength {
        /// Minimum length to retain (defaults to `1`).
        #[serde(default = "default_doc_start")]
        min_len: usize,
        /// Optional maximum length to retain.
        #[serde(default)]
        max_len: Option<usize>,
    },
    /// Filter `FASTQ` reads by mean Phred score, or `BioVCF`/`GFF3`/`BED` records by quality/score threshold.
    BioFilterQuality {
        /// Minimum quality/score threshold (defaults to `20.0`).
        #[serde(default = "default_bio_qual")]
        min_qual: f64,
    },
    /// Strip water (`HOH`) and non-polymer `HETATM` ligands from `PDB`/`mmCIF` molecular structures.
    BioStripHetatm,
    /// Translate 3D molecular coordinates (`PDB`/`mmCIF`/`SDF`) so the centroid sits at `(0, 0, 0)` Angstroms.
    BioCenterMolecule,
    /// Strip descriptive headers, authors, comments, and `INFO` annotations from bio/molecular files.
    BioStripMetadata,
    /// Scan all 6 reading frames (`+1..+3`, `-1..-3`) of DNA/RNA sequences and extract translated protein ORFs (`>= min_aa`).
    BioFindOrfs {
        /// Minimum amino-acid length for retained Open Reading Frames (defaults to `10`).
        #[serde(default = "default_bio_min_aa")]
        min_aa: usize,
    },
    /// Uniformly scale 2D CAD, PCB, or CAM coordinates, radii, trace widths, and drills by `factor` (e.g. `25.4` for in->mm).
    CadScale {
        /// Positive scale multiplier (defaults to `1.0`).
        #[serde(default = "default_cad_scale")]
        factor: f64,
    },
    /// Translate 2D CAD/CAM geometry so its lower-left bounding box sits at `(margin_mm, margin_mm)`.
    CadNormalizeOrigin {
        /// Origin margin in millimeters (defaults to `0.0`).
        #[serde(default)]
        margin_mm: f64,
    },
    /// Keep (`keep == true`) or strip (`keep == false`) CAD/PCB layers matching a case-insensitive glob or substring.
    CadFilterLayer {
        /// Layer glob or substring pattern (e.g. `"F.Cu"`, `"Edge*"`, `"Construction"`).
        pattern: String,
        /// Keep matching layers when `true` (default), or remove them when `false`.
        #[serde(default = "default_true")]
        keep: bool,
    },
    /// Flatten all CAD/PCB/CAM layers into a single unified production layer.
    CadFlattenLayers {
        /// Destination layer name (defaults to `"0"`).
        #[serde(default = "default_cad_layer_name")]
        layer_name: String,
    },
    /// Reorder CAD/CNC/plotter/drill entities via greedy nearest-neighbor TSP to minimize rapid air-travel distance.
    CadOptimizeToolpath,
    /// Simplify CAD/CAM polylines using Ramer-Douglas-Peucker decimation and drop zero-length segments.
    CadSimplify {
        /// Simplification tolerance in millimeters (defaults to `0.1`).
        #[serde(default = "default_cad_simplify_mm")]
        tolerance_mm: f64,
    },
    /// Apply kerf or cutter-radius compensation by offsetting closed contours and circles by `distance_mm`.
    CadOffset {
        /// Offset distance in millimeters (positive = outward, negative = inward; defaults to `0.1`).
        #[serde(default = "default_cad_offset_mm")]
        distance_mm: f64,
    },
    /// Step-and-repeat a CAD/PCB layout into a `cols x rows` manufacturing panel with `spacing_mm` clearance.
    CadPanelize {
        /// Panel columns (`1..=32`, defaults to `2`).
        #[serde(default = "default_cad_panel_dim")]
        cols: usize,
        /// Panel rows (`1..=32`, defaults to `2`).
        #[serde(default = "default_cad_panel_dim")]
        rows: usize,
        /// Gap between copies in millimeters (defaults to `2.0`).
        #[serde(default = "default_cad_panel_spacing")]
        spacing_mm: f64,
    },
    /// Set CAD/PCB 3D extrusion or board thickness in millimeters (used for `OBJ`/`STL`/`PLY`/`GLB` exports).
    CadExtrude {
        /// Extrusion height / board thickness in millimeters (defaults to `1.6`).
        #[serde(default = "default_cad_extrude_mm")]
        depth_mm: f64,
    },
    /// Mirror 2D CAD/PCB/CAM geometry horizontally (`"x"`) or vertically (`"y"`) around its bounding-box center.
    CadMirror {
        /// Mirror axis (`"x"` flips left-to-right, `"y"` flips top-to-bottom; defaults to `"x"`).
        #[serde(default = "default_cad_mirror_axis")]
        axis: String,
    },
    /// Rotate 2D CAD/PCB/CAM geometry around its bounding-box center by `angle_deg` degrees (CCW positive).
    CadRotate {
        /// Rotation angle in degrees (e.g. `90.0`, `180.0`, `-90.0`; defaults to `90.0`).
        #[serde(default = "default_cad_rotate_deg")]
        angle_deg: f64,
    },
    /// Transpose all non-percussion musical notes and chords by `semitones` (`-48..=48`).
    MusicTranspose {
        /// Semitone shift (`+12` = up one octave, `-2` = down a whole step).
        semitones: i8,
    },
    /// Set absolute tempo BPM (`20..=360`) or scale all tempo events by `scale` (`0.25..=4.0`).
    MusicTempo {
        /// Optional absolute tempo in beats per minute (`20..=360`).
        #[serde(default)]
        bpm: Option<f64>,
        /// Optional tempo multiplier (`0.25..=4.0`, e.g. `1.25` for 25% faster).
        #[serde(default)]
        scale: Option<f64>,
    },
    /// Snap note start times to a musical grid (`4`, `8`, `12`, `16`, `24`, or `32` divisions per whole note).
    MusicQuantize {
        /// Grid subdivision per whole note (`4`=quarter, `8`=eighth, `16`=sixteenth; defaults to `16`).
        #[serde(default = "default_music_quantize_grid")]
        grid_divisions: u16,
        /// Quantize pull strength (`0.0..=1.0`, defaults to `1.0`).
        #[serde(default = "default_music_quantize_strength")]
        strength: f64,
    },
    /// Normalize and clamp MIDI/score note velocities toward `target` within `[min_vel, max_vel]`.
    MusicVelocityNormalize {
        /// Target mean velocity (`1..=127`, defaults to `96`).
        #[serde(default = "default_music_vel_target")]
        target: u8,
        /// Minimum allowed velocity (`1..=127`, defaults to `32`).
        #[serde(default = "default_music_vel_min")]
        min_vel: u8,
        /// Maximum allowed velocity (`1..=127`, defaults to `120`).
        #[serde(default = "default_music_vel_max")]
        max_vel: u8,
    },
    /// Keep or remove music tracks by name/index substring, or strip MIDI percussion (channel 10).
    MusicFilterTracks {
        /// Optional allow-list of track name substrings to keep.
        #[serde(default)]
        keep_tracks: Vec<String>,
        /// Optional deny-list of track name substrings to drop.
        #[serde(default)]
        strip_tracks: Vec<String>,
        /// Drop channel-10 (index 9) percussion tracks when `true`.
        #[serde(default)]
        strip_percussion: bool,
    },
    /// Trim a score or MIDI sequence to a beat range `[start_beats, end_beats]`, rebasing start to beat 0.
    MusicTrim {
        /// Start beat offset (0-based quarter notes, defaults to `0.0`).
        #[serde(default)]
        start_beats: f64,
        /// Optional exclusive end beat offset (quarter notes).
        #[serde(default)]
        end_beats: Option<f64>,
    },
    /// Apply deterministic micro-timing and velocity humanization to mechanical/quantized notes.
    MusicHumanize {
        /// Maximum micro-timing offset in milliseconds (`0..=100`, defaults to `12.0`).
        #[serde(default = "default_music_humanize_ms")]
        timing_ms: f64,
        /// Maximum velocity variation (`0..=64`, defaults to `10`).
        #[serde(default = "default_music_humanize_vel")]
        velocity_range: u8,
    },
    /// Merge all tracks in a score or MIDI file into a single unified multi-voice track.
    MusicMerge,
    /// Apply musical swing/shuffle groove by delaying off-beat subdivisions (`8` or `16`) by `amount` (`0.0..=0.5`).
    MusicSwing {
        /// Swing delay ratio (`0.0..=0.5`, where `0.33` = classic triplet jazz swing; defaults to `0.33`).
        #[serde(default = "default_music_swing_amount")]
        amount: f64,
        /// Grid subdivision to swing (`8` = eighth notes, `16` = sixteenth notes; defaults to `8`).
        #[serde(default = "default_music_swing_grid")]
        grid_divisions: u16,
    },
    /// Break simultaneous chord stacks into rhythmic arpeggio patterns (`"up"`, `"down"`, or `"up-down"`).
    MusicArpeggiate {
        /// Arpeggio note step subdivision (`8`, `16`, or `32`; defaults to `16`).
        #[serde(default = "default_music_arp_step")]
        step_divisions: u16,
        /// Traversal order (`"up"`, `"down"`, or `"up-down"`; defaults to `"up"`).
        #[serde(default = "default_music_arp_dir")]
        direction: String,
    },
    /// Filter archive entries by include/exclude glob patterns and optionally strip OS junk (`.DS_Store`, `__MACOSX/`).
    ArchiveFilter {
        /// Keep only paths matching at least one pattern (empty keeps all).
        #[serde(default)]
        include: Vec<String>,
        /// Drop any path matching one of these patterns.
        #[serde(default)]
        exclude: Vec<String>,
        /// Strip `.DS_Store`, `__MACOSX/`, `Thumbs.db`, and `AppleDouble` `._*` junk files.
        #[serde(default = "default_true")]
        strip_junk: bool,
    },
    /// Strip a leading directory prefix or `levels` leading path components (like `tar --strip-components=N`).
    ArchiveStripPrefix {
        /// Explicit leading directory prefix to remove when set.
        #[serde(default)]
        prefix: Option<String>,
        /// Number of leading path segments to strip when `prefix` is omitted (defaults to `1`).
        #[serde(default = "default_archive_strip_levels")]
        levels: u8,
    },
    /// Prepend a root directory prefix to all entries inside an archive.
    ArchiveAddPrefix {
        /// Root directory prefix to add (e.g. `"release-v1.0"`).
        prefix: String,
    },
    /// Deduplicate archive entries by normalized path and optionally by identical SHA-256 content.
    ArchiveDedupe {
        /// When `true`, also drop later files with identical SHA-256 payload bytes.
        #[serde(default)]
        by_content: bool,
    },
    /// Reproducible archive normalization: sanitize traversal paths, zero timestamps, normalize permissions, and sort entries.
    ArchiveNormalize {
        /// Lexicographically sort entries for deterministic archives.
        #[serde(default = "default_true")]
        sort_entries: bool,
        /// Reset timestamps to Unix epoch 0 and normalize POSIX modes (`0644`/`0755`).
        #[serde(default = "default_true")]
        zero_timestamps: bool,
        /// Sanitize `../`, absolute paths, drive letters, backslashes, and drop symlinks.
        #[serde(default = "default_true")]
        sanitize_paths: bool,
    },
    /// Re-pack archive with explicit DEFLATE/Gzip compression level (`0` = store, `9` = max compression).
    ArchiveRecompress {
        /// Compression level (`0..=9`, defaults to `9`).
        #[serde(default = "default_archive_comp_level")]
        level: u8,
    },
    /// Flatten nested archive directories into a single top-level directory.
    ArchiveFlatten {
        /// Optional separator used to join directory segments (e.g. `"__"`), or `None` to keep basenames.
        #[serde(default)]
        separator: Option<String>,
    },
    /// Inject or refresh a deterministic `export2-manifest.json` inventory inside the archive.
    ArchiveManifest {
        /// Include lowercase hex SHA-256 digests for every file entry.
        #[serde(default = "default_true")]
        include_sha256: bool,
    },
    /// Rewrite matching path substrings or prefixes across all archive entries.
    ArchiveRename {
        /// Substring or path prefix to match inside entry paths.
        from: String,
        /// Replacement string (empty string removes `from`).
        to: String,
    },
    /// Set POSIX permission bits (`0o644`, `0o755`, etc.) on matching archive file entries.
    ArchiveChmod {
        /// Optional glob or substring filter (`None` applies to all regular files).
        #[serde(default)]
        pattern: Option<String>,
        /// POSIX permission mode (e.g. `0o644` = `420`, `0o755` = `493`).
        #[serde(default = "default_archive_chmod_mode")]
        mode: u32,
    },
    /// Redact emails, auth/cookie tokens, and IPv4 addresses across email, feed, or HAR/WARC captures.
    WebRedactPii {
        /// Replace email addresses with `[REDACTED_EMAIL]`.
        #[serde(default = "default_true")]
        redact_emails: bool,
        /// Replace Authorization/Cookie/Bearer/API tokens with `[REDACTED_TOKEN]`.
        #[serde(default = "default_true")]
        redact_tokens: bool,
        /// Replace IPv4 addresses with `[REDACTED_IP]`.
        #[serde(default = "default_true")]
        redact_ips: bool,
    },
    /// Strip explicit HTTP/MIME headers and optionally strip tracking headers and `utm_*` query params.
    WebStripHeaders {
        /// Explicit header names to strip (case-insensitive).
        #[serde(default)]
        headers: Vec<String>,
        /// Also strip tracking/routing headers (`Received`, `Cookie`, `User-Agent`, `Referer`) and `utm_*` params.
        #[serde(default = "default_true")]
        strip_tracking: bool,
    },
    /// Remove MIME attachments from email or MHTML bundles (optionally keeping matching MIME prefixes).
    WebStripAttachments {
        /// Optional MIME prefixes to retain (e.g. `["image/"]`; empty strips all attachments).
        #[serde(default)]
        keep_mime: Vec<String>,
    },
    /// Filter email messages, feed articles, or HAR/WARC HTTP captures by text, sender/domain, or status range.
    WebFilter {
        /// Substring query matched across title, body, URL, and tags.
        #[serde(default)]
        query: Option<String>,
        /// Substring matched against sender/author or URL domain.
        #[serde(default)]
        sender_or_domain: Option<String>,
        /// Minimum HTTP status code (inclusive, e.g. `400`).
        #[serde(default)]
        min_status: Option<u16>,
        /// Maximum HTTP status code (inclusive, e.g. `599`).
        #[serde(default)]
        max_status: Option<u16>,
    },
    /// Deduplicate messages, feed items, or captures by URL/Message-ID or title+date.
    WebDedupe {
        /// Deduplicate by URL/GUID/Message-ID when `true`, else by title+date.
        #[serde(default = "default_true")]
        by_url_or_id: bool,
    },
    /// Sort messages, feed articles, or captures by `"date"`, `"title"`, `"duration"`, or `"size"`.
    WebSort {
        /// Sort key (`"date"`, `"title"`, `"duration"`, or `"size"`).
        #[serde(default = "default_web_sort_by")]
        by: String,
        /// Sort descending when `true`.
        #[serde(default)]
        descending: bool,
    },
    /// Convert HTML email, feed, or MHTML bodies into clean plain text (stripping tags, scripts, styles).
    WebStripHtml,
    /// Cap the number of messages, feed items, or capture entries kept.
    WebLimit {
        /// Maximum items to retain (`>= 1`).
        limit: usize,
    },
    /// Canonicalize URLs across items, headers, and bodies (lowercase scheme/host, strip default ports & tracking params, sort query keys).
    WebCanonicalizeUrls {
        /// Strip `#fragment` suffixes when `true`.
        #[serde(default)]
        strip_fragments: bool,
        /// Upgrade `http://` URLs to `https://` when `true`.
        #[serde(default)]
        force_https: bool,
    },
    /// Extract all discovered HTTP/HTTPS links across items, HTML bodies, and text into a flat link inventory.
    WebExtractLinks {
        /// Deduplicate extracted links by canonical URL when `true`.
        #[serde(default = "default_true")]
        unique_only: bool,
    },
    /// Filter log, trace, or metric entries by minimum severity, service/host, query text, or HTTP status range.
    LogFilter {
        /// Minimum severity (`trace`, `debug`, `info`, `warn`, `error`, `fatal`).
        #[serde(default)]
        min_severity: Option<String>,
        /// Substring matched against service or host name.
        #[serde(default)]
        service: Option<String>,
        /// Substring query matched against message, service, or structured fields.
        #[serde(default)]
        query: Option<String>,
        /// Minimum HTTP status code (inclusive).
        #[serde(default)]
        min_status: Option<u16>,
        /// Maximum HTTP status code (inclusive).
        #[serde(default)]
        max_status: Option<u16>,
    },
    /// Redact emails, Bearer/API/password tokens, and `IPv4` addresses across log messages, hosts, and fields.
    LogRedactPii {
        /// Redact email addresses when `true`.
        #[serde(default = "default_true")]
        redact_emails: bool,
        /// Redact Bearer/API/password/secret tokens when `true`.
        #[serde(default = "default_true")]
        redact_tokens: bool,
        /// Redact `IPv4` addresses when `true`.
        #[serde(default = "default_true")]
        redact_ips: bool,
    },
    /// Deduplicate repeated log entries (or merge identical flamegraph stacks by summing sample counts).
    LogDedupe,
    /// Sort log, trace, flamegraph, or metric entries by `"timestamp"`, `"severity"`, `"duration"`, or `"value"`.
    LogSort {
        /// Sort key (`"timestamp"`, `"severity"`, `"duration"`, or `"value"`).
        #[serde(default = "default_log_sort_by")]
        by: String,
        /// Sort descending when `true`.
        #[serde(default)]
        descending: bool,
    },
    /// Shift all parsed timestamps by `offset_ms` milliseconds to align clocks across hosts or timezones.
    LogTimeShift {
        /// Signed offset in milliseconds (e.g. `+3600000` or `-500`).
        offset_ms: i64,
    },
    /// Extract inline `key=value` fields from message bodies and optionally retain only `keep_fields`.
    LogExtractFields {
        /// Optional list of field keys to keep (empty keeps all extracted fields).
        #[serde(default)]
        keep_fields: Vec<String>,
    },
    /// Deterministic stride sampling (keep 1 in every `every_n` entries, optionally always preserving `ERROR`/`FATAL`).
    LogSample {
        /// Keep every Nth entry (`>= 1`).
        every_n: usize,
        /// Always preserve `ERROR` and `FATAL` entries when `true`.
        #[serde(default = "default_true")]
        keep_errors: bool,
    },
    /// Cap the number of retained log, trace, flamegraph, or metric entries.
    LogLimit {
        /// Maximum entries to retain (`>= 1`).
        limit: usize,
    },
    /// Subnet-preserving IPv4 anonymization (zeroes host octets to `.x` for `/8`, `/16`, or `/24` while preserving subnet grouping).
    LogAnonymizeIp {
        /// Network prefix length in bits (`8`, `16`, or `24`; defaults to `24`).
        #[serde(default = "default_ipv4_prefix_bits")]
        ipv4_prefix_bits: u8,
    },
    /// Correlate distributed trace spans and logs by `trace_id` into parent-child span hierarchy order.
    LogCorrelateTrace {
        /// Optional specific `trace_id` to isolate (`None` orders all traces by parent-child tree).
        #[serde(default)]
        trace_id: Option<String>,
    },
    /// Collapse noisy log entries into deduplicated normalized pattern templates sorted by frequency.
    LogClusterPatterns {
        /// Minimum occurrence count required to keep a template (`>= 1`, defaults to `1`).
        #[serde(default = "default_log_cluster_min")]
        min_count: usize,
    },
    /// Strip private key blocks (`PRIVATE KEY`, `OPENSSH PRIVATE KEY`, `PGP PRIVATE KEY`) and private JWK parameters (`d`, `p`, `q`, `k`).
    SecStripPrivateKeys,
    /// Filter out expired certificates or JWTs relative to `now_epoch_secs` (defaults to audit reference clock).
    SecFilterExpired {
        /// Optional Unix epoch timestamp in seconds for expiry comparison.
        #[serde(default)]
        now_epoch_secs: Option<i64>,
    },
    /// Redact sensitive JWT claims (`sub`, `email`, `secret`, `token`) and personal subject fields.
    SecRedactClaims,
    /// Deduplicate repeated certificates, keys, tokens, or SBOM components by SHA-256 fingerprint.
    SecDedupe,
    /// Sort security items by `"name"`, `"expiry"`, `"kind"`, or `"fingerprint"`.
    SecSort {
        /// Sort key (`"name"`, `"expiry"`, `"kind"`, or `"fingerprint"`).
        #[serde(default = "default_sec_sort_by")]
        by: String,
        /// Sort descending when `true`.
        #[serde(default)]
        descending: bool,
    },
    /// Canonicalize PEM line wrapping, uppercase labels, deduplicate, and sort keys/SBOM components.
    SecNormalize,
    /// Order an X.509 PEM certificate chain from leaf -> intermediate(s) -> root by issuer/subject linkage.
    SecOrderChain,
    /// Filter SBOM components by allowed or denied SPDX license substrings (e.g. drop `GPL`/`AGPL` copyleft).
    SecFilterLicense {
        /// Keep only components matching at least one allowed license substring (empty = allow all).
        #[serde(default)]
        allow: Vec<String>,
        /// Exclude components matching any denied license substring (e.g. `["GPL", "AGPL", "SSPL"]`).
        #[serde(default)]
        deny: Vec<String>,
    },
    /// Filter packets, flows, DNS records, firewall rules, or proxy routes by protocol, port, IP/host, or action.
    NetFilter {
        /// Protocol or DNS record type filter (e.g. `tcp`, `udp`, `a`, `mx`, `https`).
        #[serde(default)]
        protocol: Option<String>,
        /// Match source or destination port.
        #[serde(default)]
        port: Option<u16>,
        /// Substring matched against source, destination, or summary.
        #[serde(default)]
        ip_or_host: Option<String>,
        /// Substring matched against firewall action or directive (`ACCEPT`, `DROP`, `BIND`).
        #[serde(default)]
        action: Option<String>,
    },
    /// Subnet-preserving IPv4 anonymization across text records and binary PCAP/PCAPNG Ethernet/IPv4 headers.
    NetAnonymizeIp {
        /// Network prefix length in bits (`8`, `16`, or `24`; defaults to `24`).
        #[serde(default = "default_ipv4_prefix_bits")]
        ipv4_prefix_bits: u8,
    },
    /// Deduplicate DNS/firewall records or aggregate identical 5-tuple network flows by summing bytes & packets.
    NetDedupe,
    /// Sort network records by `"timestamp"`, `"bytes"`, `"port"`, or `"name"`.
    NetSort {
        /// Sort key (`"timestamp"`, `"bytes"`, `"port"`, or `"name"`).
        #[serde(default = "default_log_sort_by")]
        by: String,
        /// Sort descending when `true`.
        #[serde(default)]
        descending: bool,
    },
    /// Strip L7 packet payloads (truncating PCAP/PCAPNG frames to L3/L4 headers) and scrub inline proxy secrets.
    NetStripPayload,
    /// Cap retained packets, flows, DNS records, firewall rules, or proxy routes.
    NetLimit {
        /// Maximum records to retain (`>= 1`).
        limit: usize,
    },
    /// Filter network records using a BPF-style boolean expression (`tcp and port 443`, `not icmp`, `src host 10.0.0.1`, `len > 60`).
    NetFilterBpf {
        /// BPF-style filter expression (`and`, `or`, `not`, `tcp`, `udp`, `icmp`, `dns`, `port N`, `src/dst/host X`, `len >|< N`).
        expr: String,
    },
    /// Extract dissected `UDP/53` DNS queries or DNS zone records into a clean normalized DNS record set.
    NetExtractDns,
    /// Pin unpinned `:latest` / tagless container images and `@main`/`@master` `GitHub` Actions refs.
    DevopsPinVersions {
        /// Default tag applied when pinning unpinned container images or action refs (defaults to `"1.0.0"`).
        #[serde(default = "default_devops_pin_tag")]
        default_tag: String,
    },
    /// Mask hardcoded credentials (`PASSWORD`, `API_KEY`, `SECRET`, `TOKEN`, `sk_live_`, `ghp_`) with `${REDACTED}`.
    DevopsRedactSecrets,
    /// Harden `Dockerfiles`, Compose, `K8s`, Terraform, and `GitHub` Actions (non-root user, drop `privileged`, add limits, restrict `0.0.0.0/0` & `write-all`).
    DevopsHarden,
    /// Filter `DevOps` stages, services, `K8s` manifests, Terraform blocks, API endpoints, schema types, or CI jobs.
    DevopsFilter {
        /// Substring matched against item kind (`Deployment`, `resource`, `endpoint`, `type`, `message`, `job`).
        #[serde(default)]
        kind: Option<String>,
        /// Substring matched against item name, image/type, or fields.
        #[serde(default)]
        query: Option<String>,
    },
    /// Deduplicate repeated `DevOps` resources, services, endpoints, schema types, or CI jobs by `(kind, name)`.
    DevopsDedupe,
    /// Sort `DevOps` or schema items by `"name"`, `"kind"`, `"risk"`, or `"deps"` (topological order).
    DevopsSort {
        /// Sort key (`"name"`, `"kind"`, `"risk"`, or `"deps"`).
        #[serde(default = "default_devops_sort_by")]
        by: String,
        /// Sort descending when `true`.
        #[serde(default)]
        descending: bool,
    },
    /// Extract a deduplicated supply-chain BOM of container images, CI runners, and `GitHub` Actions references.
    DevopsExtractImages,
    /// Prune dangling `depends_on`/`needs`/`COPY --from` references, break dependency cycles, and topologically sort items.
    DevopsValidateRefs,
    /// Mask IBANs, bank account numbers, routing numbers, PANs, and SSNs in financial statements, payments, and ledgers.
    FinRedactPii,
    /// Reconcile unbalanced double-entry postings and recompute closing statement balances (`opening + net`).
    FinReconcile,
    /// Auto-categorize transactions (`Income:Revenue`, `Expenses:Cloud`, `Expenses:Dining`, `Expenses:Housing`, `Expenses:Travel`, etc.).
    FinCategorize,
    /// Convert transaction and balance amounts to `target_currency` using deterministic FX `rate`.
    FinConvertCurrency {
        /// ISO 4217 target currency code (`USD`, `EUR`, `GBP`, etc.).
        #[serde(default = "default_fin_currency")]
        target_currency: String,
        /// Multiplicative FX exchange rate (defaults to `1.0`).
        #[serde(default = "default_fin_rate")]
        rate: f64,
    },
    /// Filter financial transactions by query, amount bounds, or direction (`"credit"` / `"debit"`).
    FinFilter {
        /// Substring matched against payee, memo, category, or account.
        #[serde(default)]
        query: Option<String>,
        /// Minimum absolute transaction amount.
        #[serde(default)]
        min_amount: Option<f64>,
        /// Maximum absolute transaction amount.
        #[serde(default)]
        max_amount: Option<f64>,
        /// Direction filter (`"credit"` / `"debit"`).
        #[serde(default)]
        direction: Option<String>,
    },
    /// Deduplicate repeated transactions sharing `FITID` or `(date, amount, payee)`.
    FinDedupe,
    /// Sort financial transactions by `"date"`, `"amount"`, `"payee"`, or `"category"`.
    FinSort {
        /// Sort key (`"date"`, `"amount"`, `"payee"`, or `"category"`).
        #[serde(default = "default_fin_sort_by")]
        by: String,
        /// Sort descending when `true`.
        #[serde(default)]
        descending: bool,
    },
    /// Aggregate all transactions by category into a reconciled double-entry trial balance / cashflow rollup.
    FinTrialBalance,
    /// Split gross transactions into net + paired tax entries (`rate_pct` VAT/sales tax) preserving exact net cashflow.
    FinSplitTax {
        /// Tax percentage rate (e.g. `20.0` for 20% VAT or `8.25` for 8.25% sales tax).
        #[serde(default = "default_fin_tax_pct")]
        rate_pct: f64,
        /// Destination tax category/account (defaults to `"Expenses:Taxes"`).
        #[serde(default = "default_fin_tax_account")]
        tax_account: String,
    },
    /// Deduplicate citations (by normalized DOI or title+year), RDF triples, and graph edges.
    AcadDedupe,
    /// Normalize DOIs, ORCIDs, author formatting (`Last, First`), citation keys, and RDF prefixes.
    AcadNormalize,
    /// Strip `LaTeX` `%` comments, `\todo`/`\fixme`/`\draft` macros, and Org `TODO`/`COMMENT` draft sections.
    AcadStripDrafts,
    /// Filter academic citations by publication year range.
    AcadFilterYear {
        /// Inclusive minimum publication year.
        #[serde(default)]
        min_year: Option<i32>,
        /// Inclusive maximum publication year.
        #[serde(default)]
        max_year: Option<i32>,
    },
    /// Filter citations by entry type (`article`, `inproceedings`, `book`) or RDF/graph items by predicate/label.
    AcadFilterType {
        /// Entry type or predicate substring filter.
        entry_type: String,
    },
    /// Sort citations, triples, and graph edges by `"year"`, `"author"`, `"title"`, or `"key"`.
    AcadSort {
        /// Sort key (`"year"`, `"author"`, `"title"`, or `"key"`).
        #[serde(default = "default_acad_sort_by")]
        by: String,
        /// Sort descending when `true`.
        #[serde(default)]
        descending: bool,
    },
    /// Anonymize author names and ORCIDs for double-blind peer review (`Anonymous Author N`).
    AcadRedactAuthors,
    /// Prune self-loops, duplicate edges, isolated orphan nodes, and unused RDF namespace prefixes.
    AcadCompactGraph,
    /// Format bibliography exports (`Markdown`, `HTML`, `LaTeX`, `Org-mode`) using `"apa"`, `"ieee"`, or `"chicago"` style.
    AcadFormatStyle {
        /// Citation style (`"apa"`, `"ieee"`, or `"chicago"`).
        #[serde(default = "default_acad_style")]
        style: String,
    },
    /// Remove unresolved `\cite{key}` and `[cite:@key]` references missing from the bibliography.
    AcadPruneBrokenCites,
    /// Mask emails, API keys, secrets, SSNs, and IPs in ML datasets, model cards, and tensor metadata.
    MlRedactPii,
    /// Deduplicate chat/SFT examples, duplicate tensors, vocab entries, or eval tasks.
    MlDedupe,
    /// Convert chat/SFT dataset schema (`"openai"`, `"sharegpt"`, `"alpaca"`, or `"dpo"`).
    MlConvertChatSchema {
        /// Target chat schema (`"openai"`, `"sharegpt"`, `"alpaca"`, `"dpo"`).
        #[serde(default = "default_ml_schema")]
        schema: String,
    },
    /// Filter chat/SFT examples by role, token budget, or substring query (or tensors by name query).
    MlFilterExamples {
        /// Optional required message role (`"system"`, `"user"`, `"assistant"`).
        #[serde(default)]
        role: Option<String>,
        /// Optional minimum approximate token count.
        #[serde(default)]
        min_tokens: Option<usize>,
        /// Optional maximum approximate token count.
        #[serde(default)]
        max_tokens: Option<usize>,
        /// Optional case-insensitive substring filter.
        #[serde(default)]
        query: Option<String>,
    },
    /// Strip custom metadata KV pairs from GGUF, Safetensors `__metadata__`, ONNX, or model cards.
    MlStripMetadata,
    /// Insert or update a metadata key-value entry on an AI/ML artifact.
    MlEditMetadata {
        /// Metadata key name.
        key: String,
        /// Metadata value string.
        value: String,
    },
    /// Project tensor quantization (`4`, `8`, or `16` bits) and update VRAM estimates and dtypes.
    MlQuantizeEstimate {
        /// Target bit width (`4`, `8`, or `16`, defaults to `4`).
        #[serde(default = "default_ml_quant_bits")]
        bits: u8,
    },
    /// Sort tensors, examples, eval tasks, or vocabulary entries by `"name"`, `"params"`, `"tokens"`, or `"score"`.
    MlSort {
        /// Sort key (`"name"`, `"params"`, `"tokens"`, or `"score"`).
        #[serde(default = "default_ml_sort_by")]
        by: String,
        /// Sort descending when `true`.
        #[serde(default)]
        descending: bool,
    },
    /// Replace non-finite (`NaN`/`Inf`) float weights (`F32`/`F64`/`F16`/`BF16`) and eval scores with `0.0`.
    MlSanitizeNan,
    /// Truncate oversized chat/SFT/DPO example messages to fit within a maximum approximate token budget.
    MlTruncateTokens {
        /// Maximum approximate token budget per example (defaults to `2048`).
        #[serde(default = "default_ml_truncate_tokens")]
        max_tokens: usize,
    },
    /// Redact HIPAA Safe Harbor 18 identifiers (patient names, DOB, MRN, SSN, phone, address, physician, accession, DICOM `(0010,xxxx)`).
    MedDeidentifyHipaa,
    /// Filter clinical observations or lab results by code, abnormal flag, numeric range, or query.
    MedFilterObservations {
        /// Optional code or test name filter (e.g. LOINC `"2345-7"` or `"GLU"`).
        #[serde(default)]
        code: Option<String>,
        /// Keep only abnormal/critical flagged observations when `true`.
        #[serde(default)]
        abnormal_only: bool,
        /// Optional minimum numeric observation value.
        #[serde(default)]
        min_value: Option<f64>,
        /// Optional maximum numeric observation value.
        #[serde(default)]
        max_value: Option<f64>,
        /// Optional case-insensitive substring query.
        #[serde(default)]
        query: Option<String>,
    },
    /// Keep or drop physiological biosignal channels (`EDF`, `WFDB`) by label substring.
    MedFilterChannels {
        /// Channel label patterns to keep (or drop when `drop == true`).
        #[serde(default)]
        channels: Vec<String>,
        /// Drop matching channels instead of keeping them.
        #[serde(default)]
        drop: bool,
    },
    /// Trim `EDF` / `WFDB` biosignal waveform channels to a `[start_secs, end_secs]` time window.
    MedTrimSignal {
        /// Window start time in seconds.
        #[serde(default)]
        start_secs: f64,
        /// Optional window end time in seconds.
        #[serde(default)]
        end_secs: Option<f64>,
    },
    /// Normalize clinical lab & vital units to SI/UCUM (`degF -> Cel`, `lb -> kg`, `mg/dL -> mmol/L` for glucose/cholesterol).
    MedNormalizeUnits,
    /// Set DICOM / `NIfTI` grayscale visualization window center (`WL`) and width (`WW`).
    MedWindowLevel {
        /// Window center / level (`WL`).
        #[serde(default = "default_med_window_center")]
        center: f64,
        /// Window width (`WW`, must be `> 0`).
        #[serde(default = "default_med_window_width")]
        width: f64,
    },
    /// Strip free-text clinical notes (`NTE`, `C|`, WFDB `#`, `NIfTI` `descrip`) and odd-group DICOM private tags.
    MedStripNotes,
    /// Sort clinical observations, patients, or biosignal channels by `"code"`, `"value"`, `"time"`, or `"name"`.
    MedSort {
        /// Sort key (`"code"`, `"value"`, `"time"`, or `"name"`).
        #[serde(default = "default_med_sort_by")]
        by: String,
        /// Sort descending when `true`.
        #[serde(default)]
        descending: bool,
    },
    /// Evaluate every numeric clinical observation against its reference range and update abnormal flags.
    MedFlagAbnormal,
    /// Resample `EDF` / `WFDB` biosignal waveform channels to a uniform `target_hz` sampling rate via linear interpolation.
    MedResampleSignal {
        /// Target sampling frequency in Hz (`1.0..=10000.0`, defaults to `250.0`).
        #[serde(default = "default_med_resample_hz")]
        target_hz: f64,
    },
    /// Strip hidden/invisible tile or sprite layers in Tiled `.tmx`, `LDtk`, and `Aseprite` assets.
    GameStripHiddenLayers,
    /// Scale `MagicaVoxel` `.vox` coordinates or `BVH` bone offsets by `factor` (`0.125..=4.0`).
    GameScaleVoxels {
        /// Uniform scale factor (defaults to `0.5`).
        #[serde(default = "default_game_scale_factor")]
        factor: f64,
    },
    /// Trim `BVH` mocap or `Aseprite` sprite animation frames to `[start_frame, end_frame]`.
    GameTrimMocap {
        /// Inclusive start frame index (0-based).
        #[serde(default)]
        start_frame: usize,
        /// Exclusive end frame index (optional).
        #[serde(default)]
        end_frame: Option<usize>,
    },
    /// Linearly resample `BVH` mocap pose channels or `Aseprite` frame durations to `target_fps`.
    GameResampleMocap {
        /// Target playback frame rate in fps (`1.0..=240.0`, defaults to `30.0`).
        #[serde(default = "default_game_target_fps")]
        target_fps: f64,
    },
    /// Prune empty tile layers, zero-size atlas regions, zero kerning pairs, or unreachable Yarn dialogue nodes.
    GamePruneUnused,
    /// Quantize `MagicaVoxel` or `Aseprite` color palettes down to `max_colors` (`2..=256`).
    GameQuantizePalette {
        /// Maximum palette entries to retain (defaults to `16`).
        #[serde(default = "default_game_max_colors")]
        max_colors: usize,
    },
    /// Filter atlas regions, glyphs, entities, materials, or Yarn dialogue nodes by substring `query` or `min_size`.
    GameFilterRegions {
        /// Case-insensitive name/kind/tag filter.
        #[serde(default)]
        query: Option<String>,
        /// Minimum pixel width/height threshold for regions or glyphs.
        #[serde(default)]
        min_size: Option<u32>,
    },
    /// Clamp `MTL` PBR scalars (`Kd`, `Ks`, `Pr`, `Pm`, `d`, `Ns`) and normalize Windows texture map paths (`\\` -> `/`).
    GameNormalizePbr,
    /// Strip comments from `Yarn` (`//`) and `MTL` (`#`) files.
    GameStripComments,
    /// Deterministically sort game regions, materials, dialogue nodes, or layers by `"name"`, `"size"`, or `"id"`.
    GameSort {
        /// Sort key (`"name"`, `"size"`, or `"id"`).
        #[serde(default = "default_game_sort_by")]
        by: String,
        /// Sort descending when `true`.
        #[serde(default)]
        descending: bool,
    },
    /// Filter CAN frames/signals, ROS 2 MCAP topics, Influx measurements, or URDF links by hex ID, topic, or substring query.
    TelemFilterIds {
        /// Allowed CAN IDs (hex strings like `"0x123"`).
        #[serde(default)]
        can_ids: Vec<String>,
        /// Allowed topic or channel substrings.
        #[serde(default)]
        topics: Vec<String>,
        /// Case-insensitive substring query.
        #[serde(default)]
        query: Option<String>,
    },
    /// Uniformly downsample/decimate telemetry frames or GNSS tracks to `target_hz` (`0.1..=1000.0`).
    TelemResample {
        /// Target sample rate in Hz (defaults to `10.0`).
        #[serde(default = "default_telem_resample_hz")]
        target_hz: f64,
    },
    /// Rebase telemetry frame or GNSS timestamps so the recording begins at `start_sec`.
    TelemRebaseTime {
        /// Target start timestamp in seconds (defaults to `0.0`).
        #[serde(default)]
        start_sec: f64,
    },
    /// Mask/anonymize NMEA/MAVLink GPS coordinates to `precision_decimals` and optional lat/lon shift.
    TelemAnonymizeGps {
        /// Decimal degrees precision to retain (`0..=6`, defaults to `2`).
        #[serde(default = "default_telem_gps_decimals")]
        precision_decimals: u8,
        /// Optional latitude offset in degrees.
        #[serde(default)]
        shift_lat: f64,
        /// Optional longitude offset in degrees.
        #[serde(default)]
        shift_lon: f64,
    },
    /// Safety-clamp `MAVLink` waypoint altitudes/speeds and URDF/SDF joint velocity/effort limits.
    TelemClampLimits {
        /// Maximum altitude in meters.
        #[serde(default)]
        max_altitude_m: Option<f64>,
        /// Maximum speed or joint velocity in m/s or rad/s.
        #[serde(default)]
        max_speed_mps: Option<f64>,
        /// Maximum joint effort in N or N*m.
        #[serde(default)]
        max_effort: Option<f64>,
    },
    /// Strip CAN `ErrorFrame` records, invalid NMEA `*XX` checksum sentences, and non-finite samples.
    TelemStripErrors,
    /// Normalize imperial/nautical telemetry units (`mph`, `km/h`, `knots`, `ft`, `degF`) to SI (`m/s`, `m`, `C`).
    TelemNormalizeUnits,
    /// Repair missing URDF/SDF link inertial masses and missing revolute/prismatic joint `<limit>` bounds.
    TelemAuditRobot,
    /// Strip DBC `CM_` comments, CAN/Influx comments, and non-essential metadata headers.
    TelemStripMetadata,
    /// Deterministically sort telemetry frames, signals, links, joints, or waypoints by `"time"`, `"id"`, or `"name"`.
    TelemSort {
        /// Sort key (`"time"`, `"id"`, or `"name"`).
        #[serde(default = "default_telem_sort_by")]
        by: String,
        /// Sort descending when `true`.
        #[serde(default)]
        descending: bool,
    },
    /// Optimize representation (strip comments/empty groups, round floats, repack buffers).
    Optimize,
    /// Run an opt-in external tool (e.g. `oxipng`, `svgo`, `ffmpeg`, `gltfpack`) with `{input}` and `{output}` placeholders.
    Exec {
        /// Executable binary name or path (invoked directly without a shell).
        program: String,
        /// Arguments passed to `program`; `{input}` and `{output}` are substituted with temp file paths.
        #[serde(default)]
        args: Vec<String>,
    },
}

const fn default_print_dpi() -> u32 {
    300
}

fn default_devops_pin_tag() -> String {
    "1.0.0".to_owned()
}

fn default_devops_sort_by() -> String {
    "name".to_owned()
}

fn default_fin_currency() -> String {
    "USD".to_owned()
}

const fn default_fin_rate() -> f64 {
    1.0
}

fn default_fin_sort_by() -> String {
    "date".to_owned()
}

fn default_acad_sort_by() -> String {
    "year".to_owned()
}

fn default_acad_style() -> String {
    "apa".to_owned()
}

fn default_ml_schema() -> String {
    "openai".to_owned()
}

const fn default_ml_quant_bits() -> u8 {
    4
}

fn default_ml_sort_by() -> String {
    "name".to_owned()
}

const fn default_ml_truncate_tokens() -> usize {
    2048
}

const fn default_med_window_center() -> f64 {
    128.0
}

const fn default_med_window_width() -> f64 {
    256.0
}

fn default_med_sort_by() -> String {
    "code".to_owned()
}

const fn default_med_resample_hz() -> f64 {
    250.0
}

const fn default_telem_resample_hz() -> f64 {
    10.0
}

const fn default_telem_gps_decimals() -> u8 {
    2
}

fn default_telem_sort_by() -> String {
    "time".to_owned()
}

const fn default_game_scale_factor() -> f64 {
    0.5
}

const fn default_game_target_fps() -> f64 {
    30.0
}

const fn default_game_max_colors() -> usize {
    16
}

fn default_game_sort_by() -> String {
    "name".to_owned()
}

const fn default_fin_tax_pct() -> f64 {
    20.0
}

fn default_fin_tax_account() -> String {
    "Expenses:Taxes".to_owned()
}

const fn default_music_quantize_grid() -> u16 {
    16
}

const fn default_music_quantize_strength() -> f64 {
    1.0
}

const fn default_music_vel_target() -> u8 {
    96
}

const fn default_music_vel_min() -> u8 {
    32
}

const fn default_music_vel_max() -> u8 {
    120
}

const fn default_music_humanize_ms() -> f64 {
    12.0
}

const fn default_music_humanize_vel() -> u8 {
    10
}

const fn default_music_swing_amount() -> f64 {
    0.33
}

const fn default_archive_strip_levels() -> u8 {
    1
}

const fn default_archive_comp_level() -> u8 {
    9
}

const fn default_archive_chmod_mode() -> u32 {
    0o644
}

fn default_web_sort_by() -> String {
    "date".to_owned()
}

fn default_log_sort_by() -> String {
    "timestamp".to_owned()
}

const fn default_ipv4_prefix_bits() -> u8 {
    24
}

const fn default_log_cluster_min() -> usize {
    1
}

fn default_sec_sort_by() -> String {
    "name".to_owned()
}

const fn default_music_swing_grid() -> u16 {
    8
}

const fn default_music_arp_step() -> u16 {
    16
}

fn default_music_arp_dir() -> String {
    "up".to_owned()
}

const fn default_bleed_mm() -> f32 {
    3.0
}

const fn default_ink_limit() -> u16 {
    300
}

const fn default_doc_start() -> usize {
    1
}

const fn default_doc_watermark_opacity() -> f32 {
    0.22
}

const fn default_doc_watermark_angle() -> f32 {
    38.0
}

const fn default_doc_max_width() -> u32 {
    1600
}

const fn default_doc_quality() -> u8 {
    78
}

fn default_data_filter_op() -> String {
    "eq".to_owned()
}

const fn default_data_limit() -> usize {
    100
}

fn default_loc_placeholder_style() -> String {
    "icu".to_owned()
}

const fn default_geo_tolerance_m() -> f64 {
    10.0
}

const fn default_geo_decimals() -> u8 {
    6
}

const fn default_bio_frame() -> u8 {
    1
}

const fn default_bio_phred() -> u8 {
    20
}

const fn default_bio_qual() -> f64 {
    20.0
}

const fn default_bio_min_aa() -> usize {
    10
}

const fn default_cad_scale() -> f64 {
    1.0
}

fn default_cad_layer_name() -> String {
    "0".to_owned()
}

const fn default_cad_simplify_mm() -> f64 {
    0.1
}

const fn default_cad_offset_mm() -> f64 {
    0.1
}

const fn default_cad_panel_dim() -> usize {
    2
}

const fn default_cad_panel_spacing() -> f64 {
    2.0
}

const fn default_cad_extrude_mm() -> f64 {
    1.6
}

fn default_cad_mirror_axis() -> String {
    "x".to_owned()
}

const fn default_cad_rotate_deg() -> f64 {
    90.0
}

fn default_hdr_mode() -> String {
    "hable".to_owned()
}

const fn default_tolerance() -> f32 {
    DEFAULT_COLOR_TOLERANCE
}

const fn default_bg_tolerance() -> u8 {
    28
}

const fn default_bg_feather() -> u8 {
    16
}

const fn default_overlay_scale() -> f32 {
    0.22
}

const fn default_overlay_opacity() -> f32 {
    0.85
}

const fn default_overlay_margin() -> u32 {
    16
}

const fn default_target_lufs() -> f32 {
    -14.0
}

const fn default_true_peak_db() -> f32 {
    -1.5
}

const fn default_lra() -> f32 {
    11.0
}

const fn default_silence_db() -> f32 {
    -35.0
}

const fn default_min_silence_secs() -> f32 {
    0.5
}

const fn default_frame_width() -> u32 {
    1200
}

const fn default_stamp_color() -> Rgba {
    Rgba::rgb(255, 255, 255)
}

const fn default_stamp_scale() -> u32 {
    2
}

const fn default_decimate_ratio() -> f32 {
    0.5
}

const fn default_min_quality() -> u8 {
    40
}

fn default_lut_preset() -> String {
    "kodak-2383".to_owned()
}

const fn default_normal_strength() -> f32 {
    2.5
}

const fn default_tile_blend() -> f32 {
    0.2
}

const fn default_dither_colors() -> u8 {
    4
}

const fn default_pixelate_block() -> u32 {
    8
}

const fn default_halftone_cell() -> u32 {
    8
}

const fn default_qr_scale() -> f32 {
    0.18
}

const fn default_audio_target_db() -> f32 {
    -1.0
}

const fn default_fade_secs() -> f32 {
    0.15
}

const fn default_speed_factor() -> f32 {
    1.25
}

const fn default_true() -> bool {
    true
}

const fn default_redact_blur() -> f32 {
    14.0
}

fn default_coreml_compute() -> String {
    "ane".to_owned()
}

const fn default_contact_grid() -> u32 {
    4
}

const fn default_contact_rows() -> u32 {
    3
}

const fn default_sub_speed() -> f32 {
    1.0
}

const fn default_sub_wrap() -> usize {
    42
}

fn extract_yaml_vars(yaml: &str) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    let Ok(val) = serde_yaml::from_str::<serde_yaml::Value>(yaml) else {
        return vars;
    };
    if let Some(map) = val.get("vars").and_then(serde_yaml::Value::as_mapping) {
        for (k, v) in map {
            if let Some(ks) = k.as_str() {
                let vs = match v {
                    serde_yaml::Value::String(s) => s.clone(),
                    serde_yaml::Value::Number(n) => n.to_string(),
                    serde_yaml::Value::Bool(b) => b.to_string(),
                    _ => continue,
                };
                vars.insert(ks.to_owned(), vs);
            }
        }
    }
    vars
}

impl Operation {
    /// Returns the canonical kebab-case identifier for this operation.
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "maps all 96 core operations to kebab-case names")]
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::StripLayers { .. } => "strip-layers",
            Self::Flatten => "flatten",
            Self::Recolor { .. } => "recolor",
            Self::RecolorMap { .. } => "recolor-map",
            Self::Resize { .. } => "resize",
            Self::Pad { .. } => "pad",
            Self::Trim { .. } => "trim",
            Self::RemoveBg { .. } => "remove-bg",
            Self::Composite { .. } => "composite",
            Self::Grayscale => "grayscale",
            Self::Invert => "invert",
            Self::AdjustColor { .. } => "adjust-color",
            Self::Duotone { .. } => "duotone",
            Self::AspectFrame { .. } => "aspect-frame",
            Self::Stamp { .. } => "stamp",
            Self::Decimate3d { .. } => "decimate-3d",
            Self::TargetSize { .. } => "target-size",
            Self::Lut3d { .. } => "lut-3d",
            Self::StripAnimations { .. } => "strip-animations",
            Self::StripMetadata => "strip-metadata",
            Self::Scale3d { .. } => "scale-3d",
            Self::Center3d { .. } => "center-3d",
            Self::Tonemap { .. } => "tonemap",
            Self::NormalMap { .. } => "normal-map",
            Self::ChannelPack { .. } => "channel-pack",
            Self::TileSeamless { .. } => "tile-seamless",
            Self::Dither { .. } => "dither",
            Self::Pixelate { .. } => "pixelate",
            Self::Halftone { .. } => "halftone",
            Self::QrStamp { .. } => "qr-stamp",
            Self::AudioNormalize { .. } => "audio-normalize",
            Self::AudioTrim { .. } => "audio-trim",
            Self::AudioFade { .. } => "audio-fade",
            Self::AudioGain { .. } => "audio-gain",
            Self::AudioReverse => "audio-reverse",
            Self::AudioMono => "audio-mono",
            Self::AudioSpeed { .. } => "audio-speed",
            Self::VisionCutout => "vision-cutout",
            Self::VisionRedact { .. } => "vision-redact",
            Self::VisionDeskew => "vision-deskew",
            Self::CoreMl { .. } => "coreml",
            Self::VideoPreset { .. } => "video-preset",
            Self::VideoCodec { .. } => "video-codec",
            Self::VideoTrim { .. } => "video-trim",
            Self::VideoFps { .. } => "video-fps",
            Self::VideoSpeed { .. } => "video-speed",
            Self::VideoMute => "video-mute",
            Self::VideoFaststart => "video-faststart",
            Self::VideoDeinterlace => "video-deinterlace",
            Self::VideoAutocrop => "video-autocrop",
            Self::VideoExtractFrame { .. } => "video-extract-frame",
            Self::VideoContactSheet { .. } => "video-contact-sheet",
            Self::VideoBurnSubtitles { .. } => "video-burn-subtitles",
            Self::VideoTracks { .. } => "video-tracks",
            Self::VideoMuxSubtitle { .. } => "video-mux-subtitle",
            Self::VideoHdrToSdr { .. } => "video-hdr-to-sdr",
            Self::VideoEncodeOpts { .. } => "video-encode-opts",
            Self::VideoRotate { .. } => "video-rotate",
            Self::VideoCrop { .. } => "video-crop",
            Self::VideoFade { .. } => "video-fade",
            Self::VideoCleanup { .. } => "video-cleanup",
            Self::VideoReverse { .. } => "video-reverse",
            Self::VideoReplaceAudio { .. } => "video-replace-audio",
            Self::VideoOverlay { .. } => "video-overlay",
            Self::VideoLoudnorm { .. } => "video-loudnorm",
            Self::VideoTrimSilence { .. } => "video-trim-silence",
            Self::SubShift { .. } => "sub-shift",
            Self::SubSpeed { .. } => "sub-speed",
            Self::SubClean { .. } => "sub-clean",
            Self::SubWrap { .. } => "sub-wrap",
            Self::SubStyle { .. } => "sub-style",
            Self::RawDevelop { .. } => "raw-develop",
            Self::AutoOrient => "auto-orient",
            Self::StripGps => "strip-gps",
            Self::PrintPrep { .. } => "print-prep",
            Self::CopyrightTag { .. } => "copyright-tag",
            Self::DocPageRange { .. } => "doc-page-range",
            Self::DocWatermark { .. } => "doc-watermark",
            Self::DocCompressImages { .. } => "doc-compress-images",
            Self::DocStripMetadata => "doc-strip-metadata",
            Self::DataSelectColumns { .. } => "data-select-columns",
            Self::DataFilter { .. } => "data-filter",
            Self::DataSort { .. } => "data-sort",
            Self::DataDedupe { .. } => "data-dedupe",
            Self::DataLimit { .. } => "data-limit",
            Self::DataMaskPii { .. } => "data-mask-pii",
            Self::LocSortKeys { .. } => "loc-sort-keys",
            Self::LocDedupeKeys => "loc-dedupe-keys",
            Self::LocFilter { .. } => "loc-filter",
            Self::LocFillMissing { .. } => "loc-fill-missing",
            Self::LocNormalizePlaceholders { .. } => "loc-normalize-placeholders",
            Self::LocRedactSecrets => "loc-redact-secrets",
            Self::GeoSimplify { .. } => "geo-simplify",
            Self::GeoRoundPrecision { .. } => "geo-round-precision",
            Self::GeoClipBbox { .. } => "geo-clip-bbox",
            Self::GeoRewind => "geo-rewind",
            Self::GeoFilter { .. } => "geo-filter",
            Self::GeoStripProperties { .. } => "geo-strip-properties",
            Self::BioReverseComplement => "bio-reverse-complement",
            Self::BioTranscribe { .. } => "bio-transcribe",
            Self::BioTranslate { .. } => "bio-translate",
            Self::BioTrimQuality { .. } => "bio-trim-quality",
            Self::BioFilterLength { .. } => "bio-filter-length",
            Self::BioFilterQuality { .. } => "bio-filter-quality",
            Self::BioStripHetatm => "bio-strip-hetatm",
            Self::BioCenterMolecule => "bio-center-molecule",
            Self::BioStripMetadata => "bio-strip-metadata",
            Self::BioFindOrfs { .. } => "bio-find-orfs",
            Self::CadScale { .. } => "cad-scale",
            Self::CadNormalizeOrigin { .. } => "cad-normalize-origin",
            Self::CadFilterLayer { .. } => "cad-filter-layer",
            Self::CadFlattenLayers { .. } => "cad-flatten-layers",
            Self::CadOptimizeToolpath => "cad-optimize-toolpath",
            Self::CadSimplify { .. } => "cad-simplify",
            Self::CadOffset { .. } => "cad-offset",
            Self::CadPanelize { .. } => "cad-panelize",
            Self::CadExtrude { .. } => "cad-extrude",
            Self::CadMirror { .. } => "cad-mirror",
            Self::CadRotate { .. } => "cad-rotate",
            Self::MusicTranspose { .. } => "music-transpose",
            Self::MusicTempo { .. } => "music-tempo",
            Self::MusicQuantize { .. } => "music-quantize",
            Self::MusicVelocityNormalize { .. } => "music-velocity-normalize",
            Self::MusicFilterTracks { .. } => "music-filter-tracks",
            Self::MusicTrim { .. } => "music-trim",
            Self::MusicHumanize { .. } => "music-humanize",
            Self::MusicMerge => "music-merge",
            Self::MusicSwing { .. } => "music-swing",
            Self::MusicArpeggiate { .. } => "music-arpeggiate",
            Self::ArchiveFilter { .. } => "archive-filter",
            Self::ArchiveStripPrefix { .. } => "archive-strip-prefix",
            Self::ArchiveAddPrefix { .. } => "archive-add-prefix",
            Self::ArchiveDedupe { .. } => "archive-dedupe",
            Self::ArchiveNormalize { .. } => "archive-normalize",
            Self::ArchiveRecompress { .. } => "archive-recompress",
            Self::ArchiveFlatten { .. } => "archive-flatten",
            Self::ArchiveManifest { .. } => "archive-manifest",
            Self::ArchiveRename { .. } => "archive-rename",
            Self::ArchiveChmod { .. } => "archive-chmod",
            Self::WebRedactPii { .. } => "web-redact-pii",
            Self::WebStripHeaders { .. } => "web-strip-headers",
            Self::WebStripAttachments { .. } => "web-strip-attachments",
            Self::WebFilter { .. } => "web-filter",
            Self::WebDedupe { .. } => "web-dedupe",
            Self::WebSort { .. } => "web-sort",
            Self::WebStripHtml => "web-strip-html",
            Self::WebLimit { .. } => "web-limit",
            Self::WebCanonicalizeUrls { .. } => "web-canonicalize-urls",
            Self::WebExtractLinks { .. } => "web-extract-links",
            Self::LogFilter { .. } => "log-filter",
            Self::LogRedactPii { .. } => "log-redact-pii",
            Self::LogDedupe => "log-dedupe",
            Self::LogSort { .. } => "log-sort",
            Self::LogTimeShift { .. } => "log-time-shift",
            Self::LogExtractFields { .. } => "log-extract-fields",
            Self::LogSample { .. } => "log-sample",
            Self::LogLimit { .. } => "log-limit",
            Self::LogAnonymizeIp { .. } => "log-anonymize-ip",
            Self::LogCorrelateTrace { .. } => "log-correlate-trace",
            Self::LogClusterPatterns { .. } => "log-cluster-patterns",
            Self::SecStripPrivateKeys => "sec-strip-private-keys",
            Self::SecFilterExpired { .. } => "sec-filter-expired",
            Self::SecRedactClaims => "sec-redact-claims",
            Self::SecDedupe => "sec-dedupe",
            Self::SecSort { .. } => "sec-sort",
            Self::SecNormalize => "sec-normalize",
            Self::SecOrderChain => "sec-order-chain",
            Self::SecFilterLicense { .. } => "sec-filter-license",
            Self::NetFilter { .. } => "net-filter",
            Self::NetAnonymizeIp { .. } => "net-anonymize-ip",
            Self::NetDedupe => "net-dedupe",
            Self::NetSort { .. } => "net-sort",
            Self::NetStripPayload => "net-strip-payload",
            Self::NetLimit { .. } => "net-limit",
            Self::NetFilterBpf { .. } => "net-filter-bpf",
            Self::NetExtractDns => "net-extract-dns",
            Self::DevopsPinVersions { .. } => "devops-pin-versions",
            Self::DevopsRedactSecrets => "devops-redact-secrets",
            Self::DevopsHarden => "devops-harden",
            Self::DevopsFilter { .. } => "devops-filter",
            Self::DevopsDedupe => "devops-dedupe",
            Self::DevopsSort { .. } => "devops-sort",
            Self::DevopsExtractImages => "devops-extract-images",
            Self::DevopsValidateRefs => "devops-validate-refs",
            Self::FinRedactPii => "fin-redact-pii",
            Self::FinReconcile => "fin-reconcile",
            Self::FinCategorize => "fin-categorize",
            Self::FinConvertCurrency { .. } => "fin-convert-currency",
            Self::FinFilter { .. } => "fin-filter",
            Self::FinDedupe => "fin-dedupe",
            Self::FinSort { .. } => "fin-sort",
            Self::FinTrialBalance => "fin-trial-balance",
            Self::FinSplitTax { .. } => "fin-split-tax",
            Self::AcadDedupe => "acad-dedupe",
            Self::AcadNormalize => "acad-normalize",
            Self::AcadStripDrafts => "acad-strip-drafts",
            Self::AcadFilterYear { .. } => "acad-filter-year",
            Self::AcadFilterType { .. } => "acad-filter-type",
            Self::AcadSort { .. } => "acad-sort",
            Self::AcadRedactAuthors => "acad-redact-authors",
            Self::AcadCompactGraph => "acad-compact-graph",
            Self::AcadFormatStyle { .. } => "acad-format-style",
            Self::AcadPruneBrokenCites => "acad-prune-broken-cites",
            Self::MlRedactPii => "ml-redact-pii",
            Self::MlDedupe => "ml-dedupe",
            Self::MlConvertChatSchema { .. } => "ml-convert-chat-schema",
            Self::MlFilterExamples { .. } => "ml-filter-examples",
            Self::MlStripMetadata => "ml-strip-metadata",
            Self::MlEditMetadata { .. } => "ml-edit-metadata",
            Self::MlQuantizeEstimate { .. } => "ml-quantize-estimate",
            Self::MlSort { .. } => "ml-sort",
            Self::MlSanitizeNan => "ml-sanitize-nan",
            Self::MlTruncateTokens { .. } => "ml-truncate-tokens",
            Self::MedDeidentifyHipaa => "med-deidentify-hipaa",
            Self::MedFilterObservations { .. } => "med-filter-observations",
            Self::MedFilterChannels { .. } => "med-filter-channels",
            Self::MedTrimSignal { .. } => "med-trim-signal",
            Self::MedNormalizeUnits => "med-normalize-units",
            Self::MedWindowLevel { .. } => "med-window-level",
            Self::MedStripNotes => "med-strip-notes",
            Self::MedSort { .. } => "med-sort",
            Self::MedFlagAbnormal => "med-flag-abnormal",
            Self::MedResampleSignal { .. } => "med-resample-signal",
            Self::GameStripHiddenLayers => "game-strip-hidden-layers",
            Self::GameScaleVoxels { .. } => "game-scale-voxels",
            Self::GameTrimMocap { .. } => "game-trim-mocap",
            Self::GameResampleMocap { .. } => "game-resample-mocap",
            Self::GamePruneUnused => "game-prune-unused",
            Self::GameQuantizePalette { .. } => "game-quantize-palette",
            Self::GameFilterRegions { .. } => "game-filter-regions",
            Self::GameNormalizePbr => "game-normalize-pbr",
            Self::GameStripComments => "game-strip-comments",
            Self::GameSort { .. } => "game-sort",
            Self::TelemFilterIds { .. } => "telem-filter-ids",
            Self::TelemResample { .. } => "telem-resample",
            Self::TelemRebaseTime { .. } => "telem-rebase-time",
            Self::TelemAnonymizeGps { .. } => "telem-anonymize-gps",
            Self::TelemClampLimits { .. } => "telem-clamp-limits",
            Self::TelemStripErrors => "telem-strip-errors",
            Self::TelemNormalizeUnits => "telem-normalize-units",
            Self::TelemAuditRobot => "telem-audit-robot",
            Self::TelemStripMetadata => "telem-strip-metadata",
            Self::TelemSort { .. } => "telem-sort",
            Self::Optimize => "optimize",
            Self::Exec { .. } => "exec",
        }
    }
}

/// Lightweight case-insensitive glob matcher supporting `*`, `**`, `?`,
/// `[abc]` / `[a-z]` / `[!a-z]` character classes, `{a,b}` alternations, and `\x` escapes.
#[derive(Debug, Clone)]
pub(crate) struct GlobMatcher {
    branches: Vec<Vec<GlobToken>>,
}

#[derive(Debug, Clone)]
enum GlobToken {
    Star,
    Any,
    Literal(char),
    Class {
        negated: bool,
        chars: Vec<char>,
        ranges: Vec<(char, char)>,
    },
}

const MAX_GLOB_ALTERNATIONS: usize = 256;

impl GlobMatcher {
    fn compile(pattern: &str) -> Result<Self> {
        let lower = pattern.to_ascii_lowercase();
        let expanded = expand_braces(&lower).map_err(|detail| Error::InvalidGlob {
            pattern: pattern.to_owned(),
            detail,
        })?;
        let mut branches = Vec::with_capacity(expanded.len());
        for branch in expanded {
            let tokens = tokenize_glob(&branch).map_err(|detail| Error::InvalidGlob {
                pattern: pattern.to_owned(),
                detail,
            })?;
            branches.push(tokens);
        }
        Ok(Self { branches })
    }

    pub(crate) fn is_match(&self, candidate: impl AsRef<Path>) -> bool {
        let raw = candidate.as_ref().to_string_lossy();
        let chars: Vec<char> = raw
            .chars()
            .map(|c| if c == '\\' { '/' } else { c.to_ascii_lowercase() })
            .collect();
        self.branches
            .iter()
            .any(|tokens| match_tokens(tokens, &chars))
    }
}

fn expand_braces(pattern: &str) -> std::result::Result<Vec<String>, String> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut results = vec![String::new()];
    let mut i = 0usize;
    let mut in_class = false;

    while i < chars.len() {
        let ch = chars[i];
        if ch == '\\' && i + 1 < chars.len() {
            for r in &mut results {
                r.push(ch);
                r.push(chars[i + 1]);
            }
            i += 2;
            continue;
        }
        if ch == '[' && !in_class {
            in_class = true;
            for r in &mut results {
                r.push(ch);
            }
            i += 1;
            continue;
        }
        if ch == ']' && in_class {
            in_class = false;
            for r in &mut results {
                r.push(ch);
            }
            i += 1;
            continue;
        }
        if !in_class && ch == '{' {
            let mut depth = 1usize;
            let mut j = i + 1;
            let mut class_inner = false;
            let mut alts = Vec::new();
            let mut start = j;
            while j < chars.len() && depth > 0 {
                let c = chars[j];
                if c == '\\' && j + 1 < chars.len() {
                    j += 2;
                    continue;
                }
                if c == '[' && !class_inner {
                    class_inner = true;
                } else if c == ']' && class_inner {
                    class_inner = false;
                } else if !class_inner {
                    if c == '{' {
                        depth += 1;
                    } else if c == '}' {
                        depth -= 1;
                        if depth == 0 {
                            alts.push(chars[start..j].iter().collect::<String>());
                            break;
                        }
                    } else if c == ',' && depth == 1 {
                        alts.push(chars[start..j].iter().collect::<String>());
                        start = j + 1;
                    }
                }
                j += 1;
            }
            if depth != 0 {
                return Err("unclosed `{`".to_owned());
            }
            let mut expanded_alts = Vec::new();
            for alt in alts {
                expanded_alts.extend(expand_braces(&alt)?);
            }
            let total = results.len().saturating_mul(expanded_alts.len());
            if total > MAX_GLOB_ALTERNATIONS {
                return Err(format!(
                    "too many brace alternations (exceeds {MAX_GLOB_ALTERNATIONS})"
                ));
            }
            let mut next = Vec::with_capacity(total);
            for prefix in &results {
                for alt in &expanded_alts {
                    let mut combined = String::with_capacity(prefix.len() + alt.len());
                    combined.push_str(prefix);
                    combined.push_str(alt);
                    next.push(combined);
                }
            }
            results = next;
            i = j + 1;
            continue;
        }
        if !in_class && ch == '}' {
            return Err("unmatched `}`".to_owned());
        }
        for r in &mut results {
            r.push(ch);
        }
        i += 1;
    }
    Ok(results)
}

fn tokenize_glob(pattern: &str) -> std::result::Result<Vec<GlobToken>, String> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;

    while i < chars.len() {
        match chars[i] {
            '*' => {
                if !matches!(tokens.last(), Some(GlobToken::Star)) {
                    tokens.push(GlobToken::Star);
                }
                i += 1;
            }
            '?' => {
                tokens.push(GlobToken::Any);
                i += 1;
            }
            '\\' => {
                i += 1;
                if let Some(&escaped) = chars.get(i) {
                    tokens.push(GlobToken::Literal(escaped));
                    i += 1;
                } else {
                    tokens.push(GlobToken::Literal('\\'));
                }
            }
            '[' => {
                i += 1;
                let negated = matches!(chars.get(i), Some('!' | '^'));
                if negated {
                    i += 1;
                }
                let mut class_chars = Vec::new();
                let mut ranges = Vec::new();
                let mut closed = false;
                let mut first = true;
                while i < chars.len() {
                    if chars[i] == ']' && !first {
                        closed = true;
                        i += 1;
                        break;
                    }
                    first = false;
                    let start = if chars[i] == '\\' && i + 1 < chars.len() {
                        i += 1;
                        chars[i]
                    } else {
                        chars[i]
                    };
                    if i + 2 < chars.len() && chars[i + 1] == '-' && chars[i + 2] != ']' {
                        let mut end_idx = i + 2;
                        let end = if chars[end_idx] == '\\' && end_idx + 1 < chars.len() {
                            end_idx += 1;
                            chars[end_idx]
                        } else {
                            chars[end_idx]
                        };
                        if start > end {
                            return Err(format!("invalid character range `{start}-{end}`"));
                        }
                        ranges.push((start, end));
                        i = end_idx + 1;
                    } else {
                        class_chars.push(start);
                        i += 1;
                    }
                }
                if !closed {
                    return Err("unclosed `[` character class".to_owned());
                }
                tokens.push(GlobToken::Class {
                    negated,
                    chars: class_chars,
                    ranges,
                });
            }
            ch => {
                tokens.push(GlobToken::Literal(ch));
                i += 1;
            }
        }
    }
    Ok(tokens)
}

fn token_matches(token: &GlobToken, ch: char) -> bool {
    match token {
        GlobToken::Star => false,
        GlobToken::Any => true,
        GlobToken::Literal(c) => *c == ch,
        GlobToken::Class {
            negated,
            chars,
            ranges,
        } => {
            let hit = chars.contains(&ch) || ranges.iter().any(|&(lo, hi)| ch >= lo && ch <= hi);
            if *negated { !hit } else { hit }
        }
    }
}

fn match_tokens(tokens: &[GlobToken], input: &[char]) -> bool {
    let mut token_idx = 0usize;
    let mut input_idx = 0usize;
    let mut star_token: Option<usize> = None;
    let mut star_input = 0usize;

    while input_idx < input.len() {
        if let Some(GlobToken::Star) = tokens.get(token_idx) {
            star_token = Some(token_idx);
            star_input = input_idx;
            token_idx += 1;
        } else if tokens
            .get(token_idx)
            .is_some_and(|t| token_matches(t, input[input_idx]))
        {
            token_idx += 1;
            input_idx += 1;
        } else if let Some(st) = star_token {
            star_input += 1;
            input_idx = star_input;
            token_idx = st + 1;
        } else {
            return false;
        }
    }

    while matches!(tokens.get(token_idx), Some(GlobToken::Star)) {
        token_idx += 1;
    }
    token_idx == tokens.len()
}

/// Compiles a case-insensitive glob matcher.
///
/// # Errors
///
/// Returns [`Error::InvalidGlob`] if the pattern syntax is invalid.
pub(crate) fn compile_glob(pattern: &str) -> Result<GlobMatcher> {
    GlobMatcher::compile(pattern)
}

/// Checks whether `name` matches a case-insensitive glob pattern.
pub(crate) fn name_matches_glob(name: &str, matcher: &GlobMatcher) -> bool {
    matcher.is_match(name)
}

#[cfg(test)]
mod glob_tests {
    use super::{Result, compile_glob, name_matches_glob};

    #[test]
    fn glob_matches_wildcards_classes_and_braces() -> Result<()> {
        let m = compile_glob("*.{png,jpg}")?;
        assert!(name_matches_glob("hero.PNG", &m));
        assert!(name_matches_glob("hero.jpg", &m));
        assert!(!name_matches_glob("hero.svg", &m));

        let nested = compile_glob("icon-{[a-z],{1,2}}?.svg")?;
        assert!(name_matches_glob("icon-ax.svg", &nested));
        assert!(name_matches_glob("icon-10.svg", &nested));
        assert!(!name_matches_glob("icon-99.svg", &nested));

        let neg = compile_glob("[!0-9]*guide*")?;
        assert!(name_matches_glob("a_Guide_layer", &neg));
        assert!(!name_matches_glob("1_guide", &neg));

        let star_bomb = compile_glob("a*a*a*a*a*a*a*b")?;
        assert!(!name_matches_glob(&"a".repeat(200), &star_bomb));
        Ok(())
    }

    #[test]
    fn glob_rejects_malformed_syntax() {
        assert!(compile_glob("[unclosed").is_err());
        assert!(compile_glob("{a,b").is_err());
        assert!(compile_glob("a}").is_err());
        assert!(compile_glob("[z-a]").is_err());
    }
}
