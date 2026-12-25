//! Pure-Rust vector-to-code, W3C Design Tokens, CSS variables, and dotLottie (`.lottie`) engine.

use std::fmt::Write as _;
use std::path::Path;

use crate::bundle::{encode_stored_zip, read_stored_zip};
use crate::error::{Error, Result};
use crate::inspect::AssetInspection;

/// Converts an SVG markup string into a clean typed React `.tsx` icon component.
#[must_use]
pub(crate) fn svg_to_tsx(svg: &str, component_name: &str) -> String {
    let comp = to_pascal_case(component_name);
    let mut body = strip_xml_comments(svg.trim());
    // Strip XML declaration and DOCTYPE prologue if present, jumping straight to `<svg`
    if let Some(svg_start) = body.find("<svg") {
        body = body[svg_start..].trim().to_owned();
    }
    // Convert common SVG kebab-case attributes to React camelCase
    for (kebab, camel) in [
        ("stroke-width=", "strokeWidth="),
        ("stroke-linecap=", "strokeLinecap="),
        ("stroke-linejoin=", "strokeLinejoin="),
        ("stroke-dasharray=", "strokeDasharray="),
        ("stroke-opacity=", "strokeOpacity="),
        ("fill-opacity=", "fillOpacity="),
        ("fill-rule=", "fillRule="),
        ("clip-rule=", "clipRule="),
        ("stop-color=", "stopColor="),
        ("stop-opacity=", "stopOpacity="),
        ("class=", "className="),
    ] {
        body = body.replace(kebab, camel);
    }
    // Spread `{...props}` into the opening `<svg ...>` tag (preserving self-closing `/>`)
    if let Some(gt) = body.find('>') {
        let insert_at = if gt > 0 && body.as_bytes()[gt - 1] == b'/' {
            gt - 1
        } else {
            gt
        };
        body.insert_str(insert_at, " {...props}");
    }

    format!(
        "import type {{ SVGProps }} from \"react\";\n\nexport function {comp}(props: SVGProps<SVGSVGElement>) {{\n  return (\n    {body}\n  );\n}}\n\nexport default {comp};\n"
    )
}

fn strip_xml_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        if let Some(end) = after.find("-->") {
            rest = &after[end + 3..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

/// Converts an SVG markup string into an Android `VectorDrawable` XML resource.
#[must_use]
pub(crate) fn svg_to_vector_drawable(svg: &str) -> String {
    let (w, h) = extract_svg_viewport(svg);
    let mut out = String::new();
    let _ = writeln!(out, "<?xml version=\"1.0\" encoding=\"utf-8\"?>");
    let _ = writeln!(
        out,
        "<vector xmlns:android=\"http://schemas.android.com/apk/res/android\""
    );
    let _ = writeln!(out, "    android:width=\"{w}dp\"");
    let _ = writeln!(out, "    android:height=\"{h}dp\"");
    let _ = writeln!(out, "    android:viewportWidth=\"{w}\"");
    let _ = writeln!(out, "    android:viewportHeight=\"{h}\">");

    for tag in extract_svg_shapes(svg) {
        match tag {
            SvgShape::Path { d, fill } => {
                let _ = writeln!(
                    out,
                    "    <path android:fillColor=\"{fill}\" android:pathData=\"{d}\"/>"
                );
            }
            SvgShape::Rect { x, y, w, h, fill } => {
                let d = format!("M{x},{y} h{w} v{h} h-{w} Z");
                let _ = writeln!(
                    out,
                    "    <path android:fillColor=\"{fill}\" android:pathData=\"{d}\"/>"
                );
            }
            SvgShape::Circle { cx, cy, r, fill } => {
                let left = cx - r;
                let d = format!(
                    "M{left:.2},{cy:.2} a{r:.2},{r:.2} 0 1,0 {:.2},0 a{r:.2},{r:.2} 0 1,0 -{:.2},0 Z",
                    r * 2.0,
                    r * 2.0
                );
                let _ = writeln!(
                    out,
                    "    <path android:fillColor=\"{fill}\" android:pathData=\"{d}\"/>"
                );
            }
        }
    }
    let _ = writeln!(out, "</vector>");
    out
}

/// Converts an SVG markup string into a `SwiftUI` `Shape` struct scaled to `CGRect`.
#[must_use]
pub(crate) fn svg_to_swiftui(svg: &str, shape_name: &str) -> String {
    let name = to_pascal_case(shape_name);
    let (view_w, view_h) = extract_svg_viewport(svg);
    let mut out = String::new();
    let _ = writeln!(out, "import SwiftUI\n");
    let _ = writeln!(out, "public struct {name}Shape: Shape {{");
    let _ = writeln!(out, "    public init() {{}}\n");
    let _ = writeln!(out, "    public func path(in rect: CGRect) -> Path {{");
    let _ = writeln!(out, "        var path = Path()");
    let _ = writeln!(out, "        let sx = rect.width / {view_w:.2}");
    let _ = writeln!(out, "        let sy = rect.height / {view_h:.2}");

    let shapes = extract_svg_shapes(svg);
    for shape in &shapes {
        match shape {
            SvgShape::Rect { x, y, w: rw, h: rh, .. } => {
                let _ = writeln!(
                    out,
                    "        path.addRect(CGRect(x: rect.minX + {x:.2} * sx, y: rect.minY + {y:.2} * sy, width: {rw:.2} * sx, height: {rh:.2} * sy))"
                );
            }
            SvgShape::Circle { cx, cy, r, .. } => {
                let origin_x = cx - r;
                let origin_y = cy - r;
                let diam = r * 2.0;
                let _ = writeln!(
                    out,
                    "        path.addEllipse(in: CGRect(x: rect.minX + {origin_x:.2} * sx, y: rect.minY + {origin_y:.2} * sy, width: {diam:.2} * sx, height: {diam:.2} * sy))"
                );
            }
            SvgShape::Path { d, .. } => {
                emit_swiftui_path_commands(d, &mut out);
            }
        }
    }
    if shapes.is_empty() {
        let _ = writeln!(out, "        path.addRect(rect)");
    }
    let _ = writeln!(out, "        return path");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out
}

/// Inspects a W3C DTCG `.tokens.json` file, extracting its hex color swatches and pixel dimensions.
#[must_use]
pub(crate) fn inspect_w3c_tokens(bytes: &[u8]) -> AssetInspection {
    let mut info = AssetInspection::new(crate::format::Format::Tokens, bytes.len());
    let Ok(root) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return info;
    };
    let mut colors = Vec::new();
    collect_token_colors(&root, &mut colors);
    colors.truncate(24);
    info.colors = colors;
    if let Some(dims) = root.get("dimension").and_then(serde_json::Value::as_object) {
        info.width = dims
            .get("width")
            .and_then(|v| v.get("$value"))
            .and_then(serde_json::Value::as_str)
            .and_then(|s| s.trim_end_matches("px").parse::<u32>().ok());
        info.height = dims
            .get("height")
            .and_then(|v| v.get("$value"))
            .and_then(serde_json::Value::as_str)
            .and_then(|s| s.trim_end_matches("px").parse::<u32>().ok());
    }
    info
}

fn collect_token_colors(val: &serde_json::Value, out: &mut Vec<String>) {
    let Some(map) = val.as_object() else {
        return;
    };
    if let Some(raw) = map.get("$value").and_then(serde_json::Value::as_str)
        && raw.parse::<crate::color::Rgba>().is_ok()
    {
        let normalized = raw.to_ascii_lowercase();
        if !out.contains(&normalized) {
            out.push(normalized);
        }
        return;
    }
    for child in map.values() {
        collect_token_colors(child, out);
    }
}

/// Exports extracted palette colors & asset dimensions into W3C DTCG `.tokens.json` format.
#[must_use]
pub(crate) fn inspection_to_w3c_tokens(info: &AssetInspection, asset_name: &str) -> Vec<u8> {
    let mut colors = serde_json::Map::new();
    for (idx, hex) in info.colors.iter().take(16).enumerate() {
        let key = format!("swatch-{}", idx + 1);
        colors.insert(
            key,
            serde_json::json!({
                "$value": hex,
                "$type": "color"
            }),
        );
    }
    let mut dims = serde_json::Map::new();
    if let Some(w) = info.width {
        dims.insert(
            "width".to_owned(),
            serde_json::json!({ "$value": format!("{w}px"), "$type": "dimension" }),
        );
    }
    if let Some(h) = info.height {
        dims.insert(
            "height".to_owned(),
            serde_json::json!({ "$value": format!("{h}px"), "$type": "dimension" }),
        );
    }
    let root = serde_json::json!({
        "$schema": "https://design-tokens.github.io/community-group/format/",
        "$description": format!("Extracted by Export2 from {asset_name} ({})", info.format),
        "color": colors,
        "dimension": dims
    });
    serde_json::to_vec_pretty(&root).unwrap_or_else(|_| b"{}".to_vec())
}

/// Exports CSS custom properties (`:root`) and optional data-URI utility class from any asset.
#[must_use]
pub(crate) fn inspection_to_css_tokens(info: &AssetInspection, asset_name: &str) -> Vec<u8> {
    let mut out = String::new();
    let safe_name = asset_name
        .replace("*/", "* /")
        .replace(['\r', '\n'], " ");
    let _ = writeln!(out, "/* Export2 Design Tokens for {safe_name} ({}) */", info.format);
    let _ = writeln!(out, ":root {{");
    for (idx, hex) in info.colors.iter().take(16).enumerate() {
        let _ = writeln!(out, "  --e2-color-{}: {hex};", idx + 1);
    }
    if let Some(w) = info.width {
        let _ = writeln!(out, "  --e2-asset-width: {w}px;");
    }
    if let Some(h) = info.height {
        let _ = writeln!(out, "  --e2-asset-height: {h}px;");
    }
    let _ = writeln!(out, "}}");
    out.into_bytes()
}

/// Extracts the primary animation JSON payload from a `.lottie` (dotLottie) ZIP container.
pub(crate) fn decode_dotlottie_json(bytes: &[u8]) -> Result<Vec<u8>> {
    let entries = read_stored_zip(bytes);
    let is_json = |name: &str| {
        Path::new(name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    };
    if let Some((_, data)) = entries
        .iter()
        .find(|(name, _)| name.starts_with("animations/") && is_json(name))
    {
        return Ok(data.clone());
    }
    if let Some((_, data)) = entries
        .iter()
        .find(|(name, _)| is_json(name) && name != "manifest.json")
    {
        return Ok(data.clone());
    }
    Err(Error::codec(
        "dotlottie",
        "no stored animation JSON found inside .lottie archive",
    ))
}

/// Packages a Lottie JSON document into a standards-compliant `.lottie` (dotLottie v1) ZIP container.
#[must_use]
pub(crate) fn encode_dotlottie(lottie_json: &[u8], anim_id: &str) -> Vec<u8> {
    let safe_id = if anim_id.is_empty() { "main" } else { anim_id };
    let manifest = serde_json::json!({
        "version": "1.0",
        "generator": "Export2",
        "animations": [
            {
                "id": safe_id,
                "loop": true,
                "speed": 1.0,
                "direction": 1
            }
        ]
    });
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap_or_else(|_| b"{}".to_vec());
    encode_stored_zip(&[
        ("manifest.json".to_owned(), manifest_bytes.as_slice()),
        (format!("animations/{safe_id}.json"), lottie_json),
    ])
}

enum SvgShape {
    Path { d: String, fill: String },
    Rect { x: f32, y: f32, w: f32, h: f32, fill: String },
    Circle { cx: f32, cy: f32, r: f32, fill: String },
}

fn extract_svg_viewport(svg: &str) -> (f32, f32) {
    if let Some(vb) = extract_attr(svg, "viewBox") {
        let nums: Vec<f32> = vb
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter_map(|t| t.parse::<f32>().ok())
            .collect();
        if nums.len() == 4
            && nums[2].is_finite()
            && nums[3].is_finite()
            && nums[2] > 0.0
            && nums[3] > 0.0
        {
            return (nums[2], nums[3]);
        }
    }
    let w = extract_attr(svg, "width")
        .and_then(|v| v.trim_end_matches("px").parse::<f32>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(24.0);
    let h = extract_attr(svg, "height")
        .and_then(|v| v.trim_end_matches("px").parse::<f32>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(24.0);
    (w, h)
}

fn extract_svg_shapes(svg: &str) -> Vec<SvgShape> {
    let mut shapes = Vec::new();
    let mut pos = 0usize;
    while let Some(lt) = svg[pos..].find('<') {
        let start = pos + lt;
        let Some(gt) = svg[start..].find('>') else { break };
        let tag = &svg[start..=start + gt];
        pos = start + gt + 1;
        let fill = extract_attr(tag, "fill")
            .filter(|f| f != "none")
            .unwrap_or_else(|| "#111827".to_owned());
        if tag.starts_with("<path")
            && let Some(d) = extract_attr(tag, "d")
        {
            shapes.push(SvgShape::Path { d, fill });
        } else if tag.starts_with("<rect") {
            let x = extract_attr_f32(tag, "x", 0.0);
            let y = extract_attr_f32(tag, "y", 0.0);
            let w = extract_attr_f32(tag, "width", 16.0);
            let h = extract_attr_f32(tag, "height", 16.0);
            shapes.push(SvgShape::Rect { x, y, w, h, fill });
        } else if tag.starts_with("<circle") {
            let cx = extract_attr_f32(tag, "cx", 12.0);
            let cy = extract_attr_f32(tag, "cy", 12.0);
            let r = extract_attr_f32(tag, "r", 8.0);
            shapes.push(SvgShape::Circle { cx, cy, r, fill });
        }
    }
    shapes
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let needle = format!("{attr}={quote}");
        if let Some(i) = tag.find(&needle) {
            let rest = &tag[i + needle.len()..];
            if let Some(end) = rest.find(quote) {
                return Some(rest[..end].to_owned());
            }
        }
    }
    None
}

fn extract_attr_f32(tag: &str, attr: &str, default: f32) -> f32 {
    extract_attr(tag, attr)
        .and_then(|v| v.trim_end_matches("px").parse::<f32>().ok())
        .unwrap_or(default)
}

fn emit_swiftui_path_commands(d: &str, out: &mut String) {
    // Tokenize M/L/Z commands and numeric coordinates in one pass.
    let mut spaced = String::with_capacity(d.len() + 16);
    for ch in d.chars() {
        match ch {
            ',' => spaced.push(' '),
            'M' | 'L' => {
                spaced.push(' ');
                spaced.push(ch);
                spaced.push(' ');
            }
            'Z' | 'z' => spaced.push_str(" Z "),
            other => spaced.push(other),
        }
    }
    let mut it = spaced.split_whitespace().peekable();
    let mut cmd = 'M';
    while let Some(tok) = it.next() {
        match tok {
            "M" | "L" => cmd = tok.chars().next().unwrap_or('L'),
            "Z" => {
                let _ = writeln!(out, "        path.closeSubpath()");
            }
            num_str => {
                if let Ok(x) = num_str.parse::<f32>()
                    && let Some(y_str) = it.peek().copied()
                    && let Ok(y) = y_str.parse::<f32>()
                {
                    let _ = it.next();
                    if cmd == 'M' {
                        let _ = writeln!(
                            out,
                            "        path.move(to: CGPoint(x: rect.minX + {x:.2} * sx, y: rect.minY + {y:.2} * sy))"
                        );
                        cmd = 'L';
                    } else {
                        let _ = writeln!(
                            out,
                            "        path.addLine(to: CGPoint(x: rect.minX + {x:.2} * sx, y: rect.minY + {y:.2} * sy))"
                        );
                    }
                }
            }
        }
    }
}

fn to_pascal_case(raw: &str) -> String {
    let mut out = String::new();
    for part in raw.split(|c: char| !c.is_ascii_alphanumeric()) {
        if part.is_empty() {
            continue;
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        format!("Export2Icon{out}")
    } else {
        out
    }
}
