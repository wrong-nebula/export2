//! Pure-Rust extended 3D mesh, scan, Apple AR (`.usdz`), robotics (`.mjcf`), and CAD/maker (`.scad`, `.fbx`) engine.

use std::fmt::Write as _;

use crate::bundle::encode_stored_zip_aligned;
use crate::color::Rgba;
use crate::error::{Error, Result};
use crate::format::Format;
use crate::inspect::{AssetInspection, MaterialInfo, Scene3dInfo};
use crate::recipe::Operation;

/// Simple indexed triangle mesh used across PLY, OFF, OBJ, STL, USDZ, FBX, MJCF, SCAD, and GLB.
#[derive(Debug, Clone)]
pub(crate) struct TriMesh {
    pub name: String,
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<[u32; 3]>,
    pub base_color: Rgba,
}

impl TriMesh {
    pub(crate) fn apply_ops(&mut self, ops: &[Operation]) -> Vec<String> {
        let mut applied = Vec::new();
        for op in ops {
            match op {
                Operation::Scale3d { factor } => {
                    let f = *factor;
                    for p in &mut self.positions {
                        p[0] *= f;
                        p[1] *= f;
                        p[2] *= f;
                    }
                    applied.push("scale-3d".to_owned());
                }
                Operation::Center3d {
                    ground_y,
                    normalize_unit,
                } => {
                    self.center_and_normalize(*ground_y, *normalize_unit);
                    applied.push("center-3d".to_owned());
                }
                Operation::Recolor { to, .. } => {
                    self.base_color = *to;
                    applied.push("recolor".to_owned());
                }
                Operation::RecolorMap { pairs, .. } => {
                    if let Some(first) = pairs.first() {
                        self.base_color = first.to;
                    }
                    applied.push("recolor-map".to_owned());
                }
                Operation::Grayscale => {
                    let y = (0.2126 * f32::from(self.base_color.r)
                        + 0.7152 * f32::from(self.base_color.g)
                        + 0.0722 * f32::from(self.base_color.b))
                    .round()
                    .clamp(0.0, 255.0) as u8;
                    self.base_color = Rgba::new(y, y, y, self.base_color.a);
                    applied.push("grayscale".to_owned());
                }
                Operation::Invert => {
                    self.base_color = Rgba::new(
                        255 - self.base_color.r,
                        255 - self.base_color.g,
                        255 - self.base_color.b,
                        self.base_color.a,
                    );
                    applied.push("invert".to_owned());
                }
                Operation::Decimate3d { ratio, .. } => {
                    let target = ((self.indices.len() as f32) * ratio.clamp(0.1, 1.0)).ceil() as usize;
                    if target < self.indices.len() && target >= 1 {
                        let stride = (self.indices.len() as f32 / target as f32).max(1.0);
                        let mut kept = Vec::with_capacity(target);
                        let mut acc = 0.0f32;
                        while (acc as usize) < self.indices.len() && kept.len() < target {
                            kept.push(self.indices[acc as usize]);
                            acc += stride;
                        }
                        self.indices = kept;
                    }
                    applied.push("decimate-3d".to_owned());
                }
                Operation::Optimize | Operation::StripMetadata => {
                    applied.push(op.kind_name().to_owned());
                }
                _ => {}
            }
        }
        applied
    }

    fn center_and_normalize(&mut self, ground_y: bool, normalize_unit: bool) {
        if self.positions.is_empty() {
            return;
        }
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for p in &self.positions {
            for i in 0..3 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
        let cx = min[0] + (max[0] - min[0]) * 0.5;
        let cy = if ground_y {
            min[1]
        } else {
            min[1] + (max[1] - min[1]) * 0.5
        };
        let cz = min[2] + (max[2] - min[2]) * 0.5;
        let extent = (max[0] - min[0])
            .max(max[1] - min[1])
            .max(max[2] - min[2])
            .max(1e-5);
        let scale = if normalize_unit { 1.0 / extent } else { 1.0 };
        for p in &mut self.positions {
            p[0] = (p[0] - cx) * scale;
            p[1] = (p[1] - cy) * scale;
            p[2] = (p[2] - cz) * scale;
        }
    }

    pub(crate) fn inspect(&self, format: Format, byte_size: usize) -> AssetInspection {
        let color_hex = self.base_color.to_hex();
        let mut info = AssetInspection::new(format, byte_size);
        info.colors = vec![color_hex.clone()];
        info.scene3d = Some(Scene3dInfo {
            nodes: vec![self.name.clone()],
            materials: vec![MaterialInfo {
                index: 0,
                name: "PrimaryMaterial".to_owned(),
                base_color: color_hex,
                has_texture: false,
            }],
            mesh_count: 1,
            triangle_count: self.indices.len(),
            texture_count: 0,
            animation_count: 0,
        });
        info
    }
}

/// Decodes a PLY (ASCII or binary little-endian), OFF, Wavefront OBJ, or binary STL mesh into [`TriMesh`].
pub(crate) fn decode_mesh(format: Format, bytes: &[u8]) -> Result<TriMesh> {
    match format {
        Format::Ply => decode_ply(bytes),
        Format::Off => decode_off(bytes),
        Format::Obj => decode_obj(bytes),
        Format::Stl => decode_stl(bytes),
        Format::Xyz | Format::Pcd => crate::engines::spatial_fab::decode_point_cloud(format, bytes),
        other => Err(Error::codec(
            other.extension(),
            format!("cannot decode {other} as a polygonal mesh"),
        )),
    }
}

/// Encodes a [`TriMesh`] into any supported 3D or preview target format.
pub(crate) fn encode_mesh(mesh: &TriMesh, target: Format) -> Result<Vec<u8>> {
    match target {
        Format::Ply => Ok(encode_ply_ascii(mesh)),
        Format::Off => Ok(encode_off(mesh)),
        Format::Obj => Ok(encode_obj(mesh)),
        Format::Stl => Ok(encode_stl_binary(mesh)),
        Format::Xyz => Ok(crate::engines::spatial_fab::encode_xyz(mesh)),
        Format::Pcd => Ok(crate::engines::spatial_fab::encode_pcd(mesh)),
        Format::Usdz => Ok(encode_usdz(mesh)),
        Format::Fbx => Ok(encode_fbx_ascii(mesh)),
        Format::Dae => Ok(crate::engines::spatial_fab::encode_collada_dae(mesh)),
        Format::X3d => Ok(crate::engines::spatial_fab::encode_x3d(mesh)),
        Format::Wrl => Ok(crate::engines::spatial_fab::encode_vrml_wrl(mesh)),
        Format::Mjcf => Ok(encode_mjcf(mesh)),
        Format::Scad => Ok(encode_scad(mesh)),
        Format::Gcode => Ok(crate::engines::spatial_fab::encode_gcode_from_mesh(mesh)),
        Format::Hpgl => Ok(crate::engines::formats_ext::encode_hpgl_from_mesh(mesh).into_bytes()),
        Format::Geojson => Ok(crate::engines::formats_ext::encode_geojson_from_mesh(mesh).into_bytes()),
        Format::Glb => encode_minimal_glb(mesh),
        Format::Gltf => encode_minimal_gltf(mesh),
        other => Err(Error::codec(
            other.extension(),
            format!("unsupported 3D target format {other}"),
        )),
    }
}

/// Decodes ASCII or binary little-endian `.ply` files.
#[expect(
    clippy::too_many_lines,
    reason = "parses PLY header, ASCII body, and binary little-endian body in one function"
)]
pub(crate) fn decode_ply(bytes: &[u8]) -> Result<TriMesh> {
    let header_end = find_subsequence(bytes, b"end_header\n")
        .map(|i| (i, i + 11))
        .or_else(|| find_subsequence(bytes, b"end_header\r\n").map(|i| (i, i + 12)))
        .ok_or_else(|| Error::codec("ply", "missing `end_header` marker in PLY file"))?;
    let header = std::str::from_utf8(&bytes[..header_end.0])
        .map_err(|e| Error::codec("ply", format!("invalid UTF-8 PLY header: {e}")))?;
    let body = &bytes[header_end.1..];

    let mut is_binary_le = false;
    let mut vertex_count = 0usize;
    let mut face_count = 0usize;
    let mut current_elem = "";
    let mut vertex_prop_bytes = 0usize;
    let mut x_offset = None;
    let mut y_offset = None;
    let mut z_offset = None;

    for line in header.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }
        match parts[0] {
            "format" if parts.len() >= 2 => {
                is_binary_le = parts[1] == "binary_little_endian";
            }
            "element" if parts.len() >= 3 => {
                current_elem = parts[1];
                let count = parts[2].parse::<usize>().unwrap_or(0);
                if current_elem == "vertex" {
                    vertex_count = count;
                } else if current_elem == "face" {
                    face_count = count;
                }
            }
            "property" if current_elem == "vertex" && parts.len() >= 3 && parts[1] != "list" => {
                let sz = ply_type_size(parts[1]);
                match parts[2] {
                    "x" => x_offset = Some(vertex_prop_bytes),
                    "y" => y_offset = Some(vertex_prop_bytes),
                    "z" => z_offset = Some(vertex_prop_bytes),
                    _ => {}
                }
                vertex_prop_bytes += sz;
            }
            _ => {}
        }
    }

    let mut positions = Vec::with_capacity(vertex_count.min(200_000));
    let mut indices = Vec::with_capacity(face_count.min(400_000));

    if is_binary_le {
        let stride = vertex_prop_bytes.max(12);
        let xo = x_offset.unwrap_or(0);
        let yo = y_offset.unwrap_or(4);
        let zo = z_offset.unwrap_or(8);
        let mut cursor = 0usize;
        for _ in 0..vertex_count {
            if cursor + stride > body.len() {
                break;
            }
            let x = read_f32_le(body, cursor + xo);
            let y = read_f32_le(body, cursor + yo);
            let z = read_f32_le(body, cursor + zo);
            if x.is_finite() && y.is_finite() && z.is_finite() {
                positions.push([x, y, z]);
            }
            cursor += stride;
        }
        for _ in 0..face_count {
            if cursor >= body.len() {
                break;
            }
            let n = usize::from(body[cursor]);
            cursor += 1;
            if cursor + n * 4 > body.len() {
                break;
            }
            let mut poly = Vec::with_capacity(n);
            for _ in 0..n {
                poly.push(u32::from_le_bytes([
                    body[cursor],
                    body[cursor + 1],
                    body[cursor + 2],
                    body[cursor + 3],
                ]));
                cursor += 4;
            }
            fan_triangulate(&poly, &mut indices);
        }
    } else {
        let text = std::str::from_utf8(body)
            .map_err(|e| Error::codec("ply", format!("invalid UTF-8 PLY body: {e}")))?;
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        for _ in 0..vertex_count {
            let Some(line) = lines.next() else { break };
            let nums: Vec<f32> = line
                .split_whitespace()
                .take(3)
                .filter_map(|t| t.parse::<f32>().ok().filter(|v| v.is_finite()))
                .collect();
            if nums.len() == 3 {
                positions.push([nums[0], nums[1], nums[2]]);
            }
        }
        for _ in 0..face_count {
            let Some(line) = lines.next() else { break };
            let mut it = line.split_whitespace();
            let count = it.next().and_then(|t| t.parse::<usize>().ok()).unwrap_or(0);
            let poly: Vec<u32> = it.take(count).filter_map(|t| t.parse::<u32>().ok()).collect();
            fan_triangulate(&poly, &mut indices);
        }
    }

    if positions.is_empty() {
        return Err(Error::codec("ply", "PLY contains zero vertices"));
    }
    let vlen = positions.len();
    indices.retain(|&[a, b, c]| (a as usize) < vlen && (b as usize) < vlen && (c as usize) < vlen);

    Ok(TriMesh {
        name: "PlyScanMesh".to_owned(),
        positions,
        indices,
        base_color: Rgba::rgb(218, 68, 55),
    })
}

/// Decodes ASCII `.off` (Object File Format) meshes.
pub(crate) fn decode_off(bytes: &[u8]) -> Result<TriMesh> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec("off", format!("invalid UTF-8 OFF mesh: {e}")))?;
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));

    let first = lines.next().ok_or_else(|| Error::codec("off", "empty OFF file"))?;
    let counts_line = if first == "OFF" {
        lines.next().unwrap_or("")
    } else {
        first.strip_prefix("OFF").unwrap_or(first).trim()
    };
    let counts: Vec<usize> = counts_line
        .split_whitespace()
        .filter_map(|t| t.parse::<usize>().ok())
        .collect();
    if counts.len() < 2 {
        return Err(Error::codec("off", "missing vertex/face counts in OFF header"));
    }
    let v_count = counts[0];
    let f_count = counts[1];

    let mut positions = Vec::with_capacity(v_count.min(200_000));
    for _ in 0..v_count {
        let Some(line) = lines.next() else { break };
        let nums: Vec<f32> = line
            .split_whitespace()
            .take(3)
            .filter_map(|t| t.parse::<f32>().ok().filter(|v| v.is_finite()))
            .collect();
        if nums.len() == 3 {
            positions.push([nums[0], nums[1], nums[2]]);
        }
    }

    let mut indices = Vec::with_capacity(f_count.min(400_000));
    for _ in 0..f_count {
        let Some(line) = lines.next() else { break };
        let mut it = line.split_whitespace();
        let n = it.next().and_then(|t| t.parse::<usize>().ok()).unwrap_or(0);
        let poly: Vec<u32> = it.take(n).filter_map(|t| t.parse::<u32>().ok()).collect();
        fan_triangulate(&poly, &mut indices);
    }

    let vlen = positions.len();
    indices.retain(|&[a, b, c]| (a as usize) < vlen && (b as usize) < vlen && (c as usize) < vlen);

    Ok(TriMesh {
        name: "OffMesh".to_owned(),
        positions,
        indices,
        base_color: Rgba::rgb(37, 99, 235),
    })
}

fn decode_obj(bytes: &[u8]) -> Result<TriMesh> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec("obj", format!("invalid UTF-8 OBJ: {e}")))?;
    let mut name = "ObjMesh".to_owned();
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("o ") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                name.clear();
                name.push_str(trimmed);
            }
        } else if let Some(rest) = line.strip_prefix("v ") {
            let nums: Vec<f32> = rest
                .split_whitespace()
                .take(3)
                .filter_map(|t| t.parse::<f32>().ok().filter(|v| v.is_finite()))
                .collect();
            if nums.len() == 3 {
                positions.push([nums[0], nums[1], nums[2]]);
            }
        } else if let Some(rest) = line.strip_prefix("f ") {
            let poly: Vec<u32> = rest
                .split_whitespace()
                .filter_map(|tok| tok.split('/').next()?.parse::<i64>().ok())
                .filter_map(|idx| match idx.cmp(&0) {
                    std::cmp::Ordering::Greater => u32::try_from(idx - 1).ok(),
                    std::cmp::Ordering::Less => u32::try_from(positions.len() as i64 + idx).ok(),
                    std::cmp::Ordering::Equal => None,
                })
                .collect();
            fan_triangulate(&poly, &mut indices);
        }
    }
    let vlen = positions.len();
    indices.retain(|&[a, b, c]| (a as usize) < vlen && (b as usize) < vlen && (c as usize) < vlen);
    Ok(TriMesh {
        name,
        positions,
        indices,
        base_color: Rgba::rgb(22, 163, 74),
    })
}

fn decode_stl(bytes: &[u8]) -> Result<TriMesh> {
    if bytes.len() < 84 {
        return Err(Error::codec("stl", "STL payload shorter than 84-byte header"));
    }
    let tri_count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    let mut positions = Vec::with_capacity(tri_count.saturating_mul(3).min(300_000));
    let mut indices = Vec::with_capacity(tri_count.min(100_000));
    let mut pos = 84usize;
    for _ in 0..tri_count {
        if pos + 50 > bytes.len() {
            break;
        }
        // Skip 12-byte normal
        let v_off = pos + 12;
        let base = positions.len() as u32;
        for k in 0..3 {
            let o = v_off + k * 12;
            let sanitize = |v: f32| if v.is_finite() { v } else { 0.0 };
            positions.push([
                sanitize(read_f32_le(bytes, o)),
                sanitize(read_f32_le(bytes, o + 4)),
                sanitize(read_f32_le(bytes, o + 8)),
            ]);
        }
        indices.push([base, base + 1, base + 2]);
        pos += 50;
    }
    Ok(TriMesh {
        name: "StlMesh".to_owned(),
        positions,
        indices,
        base_color: Rgba::rgb(124, 58, 237),
    })
}

pub(crate) fn encode_ply_ascii(mesh: &TriMesh) -> Vec<u8> {
    let mut out = String::with_capacity(mesh.positions.len() * 32 + mesh.indices.len() * 20 + 256);
    let _ = writeln!(out, "ply");
    let _ = writeln!(out, "format ascii 1.0");
    let _ = writeln!(out, "comment Export2 Pure-Rust PLY");
    let _ = writeln!(out, "element vertex {}", mesh.positions.len());
    let _ = writeln!(out, "property float x");
    let _ = writeln!(out, "property float y");
    let _ = writeln!(out, "property float z");
    let _ = writeln!(out, "element face {}", mesh.indices.len());
    let _ = writeln!(out, "property list uchar int vertex_indices");
    let _ = writeln!(out, "end_header");
    for p in &mesh.positions {
        let _ = writeln!(out, "{:.6} {:.6} {:.6}", p[0], p[1], p[2]);
    }
    for tri in &mesh.indices {
        let _ = writeln!(out, "3 {} {} {}", tri[0], tri[1], tri[2]);
    }
    out.into_bytes()
}

pub(crate) fn encode_off(mesh: &TriMesh) -> Vec<u8> {
    let mut out = String::with_capacity(mesh.positions.len() * 32 + mesh.indices.len() * 20 + 64);
    let _ = writeln!(out, "OFF");
    let _ = writeln!(out, "{} {} 0", mesh.positions.len(), mesh.indices.len());
    for p in &mesh.positions {
        let _ = writeln!(out, "{:.6} {:.6} {:.6}", p[0], p[1], p[2]);
    }
    for tri in &mesh.indices {
        let _ = writeln!(out, "3 {} {} {}", tri[0], tri[1], tri[2]);
    }
    out.into_bytes()
}

pub(crate) fn encode_obj(mesh: &TriMesh) -> Vec<u8> {
    let mut out = String::new();
    let _ = writeln!(out, "# Export2 Wavefront OBJ");
    let _ = writeln!(out, "o {}", mesh.name);
    for p in &mesh.positions {
        let _ = writeln!(out, "v {:.6} {:.6} {:.6}", p[0], p[1], p[2]);
    }
    for tri in &mesh.indices {
        let _ = writeln!(out, "f {} {} {}", tri[0] + 1, tri[1] + 1, tri[2] + 1);
    }
    out.into_bytes()
}

pub(crate) fn encode_stl_binary(mesh: &TriMesh) -> Vec<u8> {
    let mut out = Vec::with_capacity(84 + mesh.indices.len() * 50);
    let mut header = [0u8; 80];
    let tag = b"Export2 Binary STL";
    header[..tag.len()].copy_from_slice(tag);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(mesh.indices.len() as u32).to_le_bytes());
    for tri in &mesh.indices {
        let a = mesh.positions.get(tri[0] as usize).copied().unwrap_or([0.0; 3]);
        let b = mesh.positions.get(tri[1] as usize).copied().unwrap_or([0.0; 3]);
        let c = mesh.positions.get(tri[2] as usize).copied().unwrap_or([0.0; 3]);
        let n = face_normal(a, b, c);
        for v in [n, a, b, c] {
            for coord in v {
                out.extend_from_slice(&coord.to_le_bytes());
            }
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out
}

/// Generates an `OpenUSD` ASCII (`.usda`) scene document and packs it into a 64-byte-aligned `.usdz` archive.
pub(crate) fn encode_usdz(mesh: &TriMesh) -> Vec<u8> {
    let mut usda = String::new();
    let _ = writeln!(usda, "#usda 1.0");
    let _ = writeln!(usda, "(");
    let _ = writeln!(usda, "    defaultPrim = \"Root\"");
    let _ = writeln!(usda, "    metersPerUnit = 1");
    let _ = writeln!(usda, "    upAxis = \"Y\"");
    let _ = writeln!(usda, ")\n");
    let _ = writeln!(usda, "def Xform \"Root\" {{");
    let _ = writeln!(usda, "    def Mesh \"{}\" {{", sanitize_ident(&mesh.name));

    let counts = vec!["3"; mesh.indices.len()].join(", ");
    let _ = writeln!(usda, "        int[] faceVertexCounts = [{counts}]");

    let mut idx_list = String::new();
    for (i, tri) in mesh.indices.iter().enumerate() {
        if i > 0 {
            idx_list.push_str(", ");
        }
        let _ = write!(idx_list, "{}, {}, {}", tri[0], tri[1], tri[2]);
    }
    let _ = writeln!(usda, "        int[] faceVertexIndices = [{idx_list}]");

    let mut pts_list = String::new();
    for (i, p) in mesh.positions.iter().enumerate() {
        if i > 0 {
            pts_list.push_str(", ");
        }
        let _ = write!(pts_list, "({:.5}, {:.5}, {:.5})", p[0], p[1], p[2]);
    }
    let _ = writeln!(usda, "        point3f[] points = [{pts_list}]");

    let lin = mesh.base_color.to_linear_f32();
    let _ = writeln!(
        usda,
        "        color3f[] primvars:displayColor = [({:.4}, {:.4}, {:.4})]",
        lin[0], lin[1], lin[2]
    );
    let _ = writeln!(usda, "    }}");
    let _ = writeln!(usda, "}}");

    encode_stored_zip_aligned(&[("scene.usda".to_owned(), usda.as_bytes())], 64)
}

/// Encodes an Autodesk FBX 7.4 ASCII mesh file.
pub(crate) fn encode_fbx_ascii(mesh: &TriMesh) -> Vec<u8> {
    let mut out = String::new();
    let _ = writeln!(out, "; FBX 7.4.0 project file");
    let _ = writeln!(out, "; Generated by Export2 pure-Rust 3D engine");
    let _ = writeln!(out, "FBXHeaderExtension:  {{");
    let _ = writeln!(out, "    FBXHeaderVersion: 1003");
    let _ = writeln!(out, "    FBXVersion: 7400");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out, "Objects:  {{");
    let _ = writeln!(
        out,
        "    Geometry: 1001, \"Geometry::{}\", \"Mesh\" {{",
        sanitize_ident(&mesh.name)
    );
    let mut verts = String::new();
    for (i, p) in mesh.positions.iter().enumerate() {
        if i > 0 {
            verts.push(',');
        }
        let _ = write!(verts, "{:.6},{:.6},{:.6}", p[0], p[1], p[2]);
    }
    let _ = writeln!(out, "        Vertices: *{} {{ a: {} }}", mesh.positions.len() * 3, verts);

    let mut polys = String::new();
    for (i, tri) in mesh.indices.iter().enumerate() {
        if i > 0 {
            polys.push(',');
        }
        // FBX marks end-of-polygon index with bitwise NOT (-(last + 1))
        let last_neg = -(i64::from(tri[2]) + 1);
        let _ = write!(polys, "{},{},{}", tri[0], tri[1], last_neg);
    }
    let _ = writeln!(
        out,
        "        PolygonVertexIndex: *{} {{ a: {} }}",
        mesh.indices.len() * 3,
        polys
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(
        out,
        "    Model: 2001, \"Model::{}\", \"Mesh\" {{ Version: 232 }}",
        sanitize_ident(&mesh.name)
    );
    let _ = writeln!(out, "}}");
    let _ = writeln!(out, "Connections:  {{");
    let _ = writeln!(out, "    C: \"OO\",1001,2001");
    let _ = writeln!(out, "    C: \"OO\",2001,0");
    let _ = writeln!(out, "}}");
    out.into_bytes()
}

/// Encodes a `MuJoCo` MJCF XML robotics asset with inline vertex & face buffers.
pub(crate) fn encode_mjcf(mesh: &TriMesh) -> Vec<u8> {
    let mut out = String::new();
    let ident = sanitize_ident(&mesh.name);
    let mut verts = String::new();
    for (i, p) in mesh.positions.iter().enumerate() {
        if i > 0 {
            verts.push(' ');
        }
        let _ = write!(verts, "{:.5} {:.5} {:.5}", p[0], p[1], p[2]);
    }
    let mut faces = String::new();
    for (i, tri) in mesh.indices.iter().enumerate() {
        if i > 0 {
            faces.push(' ');
        }
        let _ = write!(faces, "{} {} {}", tri[0], tri[1], tri[2]);
    }
    let lin = mesh.base_color.to_linear_f32();
    let _ = writeln!(out, "<mujoco model=\"{ident}\">");
    let _ = writeln!(out, "  <compiler angle=\"radian\" coordinate=\"local\"/>");
    let _ = writeln!(out, "  <asset>");
    let _ = writeln!(
        out,
        "    <mesh name=\"{ident}_mesh\" vertex=\"{verts}\" face=\"{faces}\"/>"
    );
    let _ = writeln!(
        out,
        "    <material name=\"{ident}_mat\" rgba=\"{:.4} {:.4} {:.4} 1.0\"/>",
        lin[0], lin[1], lin[2]
    );
    let _ = writeln!(out, "  </asset>");
    let _ = writeln!(out, "  <worldbody>");
    let _ = writeln!(out, "    <body name=\"{ident}\" pos=\"0 0 0\">");
    let _ = writeln!(
        out,
        "      <geom type=\"mesh\" mesh=\"{ident}_mesh\" material=\"{ident}_mat\"/>"
    );
    let _ = writeln!(out, "    </body>");
    let _ = writeln!(out, "  </worldbody>");
    let _ = writeln!(out, "</mujoco>");
    out.into_bytes()
}

/// Encodes a parametric `OpenSCAD` `.scad` polyhedron script.
pub(crate) fn encode_scad(mesh: &TriMesh) -> Vec<u8> {
    let mut out = String::new();
    let _ = writeln!(out, "// Export2 OpenSCAD Polyhedron: {}", mesh.name);
    let _ = writeln!(out, "polyhedron(");
    let _ = writeln!(out, "  points = [");
    for (i, p) in mesh.positions.iter().enumerate() {
        let comma = if i + 1 < mesh.positions.len() { "," } else { "" };
        let _ = writeln!(out, "    [{:.5}, {:.5}, {:.5}]{comma}", p[0], p[1], p[2]);
    }
    let _ = writeln!(out, "  ],");
    let _ = writeln!(out, "  faces = [");
    for (i, tri) in mesh.indices.iter().enumerate() {
        let comma = if i + 1 < mesh.indices.len() { "," } else { "" };
        let _ = writeln!(out, "    [{}, {}, {}]{comma}", tri[0], tri[1], tri[2]);
    }
    let _ = writeln!(out, "  ]");
    let _ = writeln!(out, ");");
    out.into_bytes()
}

/// Packs a [`TriMesh`] into a valid self-contained binary glTF 2.0 (`.glb`) asset.
pub(crate) fn encode_minimal_glb(mesh: &TriMesh) -> Result<Vec<u8>> {
    let (json_bytes, bin_bytes) = build_gltf_payload(mesh)?;
    let mut json_padded = json_bytes;
    while json_padded.len() % 4 != 0 {
        json_padded.push(b' ');
    }
    let mut bin_padded = bin_bytes;
    while bin_padded.len() % 4 != 0 {
        bin_padded.push(0);
    }
    let total_len = 12 + 8 + json_padded.len() + 8 + bin_padded.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_padded.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&json_padded);
    out.extend_from_slice(&(bin_padded.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&bin_padded);
    Ok(out)
}

/// Packs a [`TriMesh`] into a self-contained JSON `.gltf` with embedded data-URI buffer.
pub(crate) fn encode_minimal_gltf(mesh: &TriMesh) -> Result<Vec<u8>> {
    use base64::Engine as _;
    let (json_bytes, bin_bytes) = build_gltf_payload(mesh)?;
    let mut val: serde_json::Value =
        serde_json::from_slice(&json_bytes).map_err(|e| Error::codec("gltf", e.to_string()))?;
    let uri = format!(
        "data:application/octet-stream;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bin_bytes)
    );
    if let Some(buf) = val
        .get_mut("buffers")
        .and_then(|b| b.as_array_mut())
        .and_then(|arr| arr.first_mut())
        .and_then(|o| o.as_object_mut())
    {
        buf.insert("uri".to_owned(), serde_json::Value::String(uri));
    }
    serde_json::to_vec_pretty(&val).map_err(|e| Error::codec("gltf", e.to_string()))
}

fn build_gltf_payload(mesh: &TriMesh) -> Result<(Vec<u8>, Vec<u8>)> {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let mut bin = Vec::with_capacity(mesh.positions.len() * 12 + mesh.indices.len() * 12);
    for p in &mesh.positions {
        for i in 0..3 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
            bin.extend_from_slice(&p[i].to_le_bytes());
        }
    }
    if mesh.positions.is_empty() {
        min = [0.0; 3];
        max = [0.0; 3];
    }
    let pos_len = bin.len();
    let idx_offset = bin.len();
    for tri in &mesh.indices {
        for idx in tri {
            bin.extend_from_slice(&idx.to_le_bytes());
        }
    }
    let idx_len = bin.len() - idx_offset;
    let lin = mesh.base_color.to_linear_f32();

    let json = serde_json::json!({
        "asset": { "version": "2.0", "generator": "Export2" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "name": mesh.name, "mesh": 0 }],
        "materials": [{
            "name": "PrimaryMaterial",
            "pbrMetallicRoughness": {
                "baseColorFactor": [lin[0], lin[1], lin[2], 1.0],
                "metallicFactor": 0.15,
                "roughnessFactor": 0.55
            }
        }],
        "meshes": [{
            "name": mesh.name,
            "primitives": [{
                "attributes": { "POSITION": 0 },
                "indices": 1,
                "material": 0
            }]
        }],
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": pos_len, "target": 34962 },
            { "buffer": 0, "byteOffset": idx_offset, "byteLength": idx_len, "target": 34963 }
        ],
        "accessors": [
            {
                "bufferView": 0,
                "componentType": 5126,
                "count": mesh.positions.len(),
                "type": "VEC3",
                "min": min,
                "max": max
            },
            {
                "bufferView": 1,
                "componentType": 5125,
                "count": mesh.indices.len() * 3,
                "type": "SCALAR"
            }
        ]
    });
    let json_bytes = serde_json::to_vec(&json).map_err(|e| Error::codec("glb", e.to_string()))?;
    Ok((json_bytes, bin))
}

fn fan_triangulate(poly: &[u32], out: &mut Vec<[u32; 3]>) {
    if poly.len() < 3 {
        return;
    }
    for i in 1..(poly.len() - 1) {
        out.push([poly[0], poly[i], poly[i + 1]]);
    }
}

fn ply_type_size(ty: &str) -> usize {
    match ty {
        "char" | "uchar" | "int8" | "uint8" => 1,
        "short" | "ushort" | "int16" | "uint16" => 2,
        "double" | "float64" => 8,
        _ => 4,
    }
}

fn read_f32_le(bytes: &[u8], off: usize) -> f32 {
    if off + 4 > bytes.len() {
        return 0.0;
    }
    f32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

fn face_normal(v0: [f32; 3], v1: [f32; 3], v2: [f32; 3]) -> [f32; 3] {
    let e1 = [v1[0] - v0[0], v1[1] - v0[1], v1[2] - v0[2]];
    let e2 = [v2[0] - v0[0], v2[1] - v0[1], v2[2] - v0[2]];
    let nx = e1[1] * e2[2] - e1[2] * e2[1];
    let ny = e1[2] * e2[0] - e1[0] * e2[2];
    let nz = e1[0] * e2[1] - e1[1] * e2[0];
    let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
    [nx / len, ny / len, nz / len]
}

fn sanitize_ident(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    if cleaned.is_empty() || cleaned.starts_with(|c: char| c.is_ascii_digit()) {
        format!("Mesh_{cleaned}")
    } else {
        cleaned
    }
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}
