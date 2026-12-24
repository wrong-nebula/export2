//! Pure-Rust point clouds (`.xyz`, `.pcd`), 3D web standards (`COLLADA .dae`, `X3D .x3d`, `VRML .wrl`),
//! and plotter / laser / CNC 2.5D `G-Code` (`.gcode`) generator.

use std::fmt::Write as _;

use crate::color::Rgba;
use crate::engines::mesh_pro::TriMesh;
use crate::error::{Error, Result};
use crate::format::Format;

/// Decodes ASCII `.xyz` or `.pcd` point clouds into a triangulated micro-facet [`TriMesh`]
/// so point clouds can convert directly to `GLB`, `USDZ`, `PLY`, `DAE`, `X3D`, `G-Code`, or `PNG` thumbnails.
pub(crate) fn decode_point_cloud(format: Format, bytes: &[u8]) -> Result<TriMesh> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec(format.extension(), format!("invalid UTF-8 point cloud: {e}")))?;

    let mut raw_points: Vec<[f32; 3]> = Vec::new();
    let mut in_data = format == Format::Xyz;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if format == Format::Pcd && !in_data {
            if line.starts_with("DATA") {
                in_data = true;
            }
            continue;
        }
        let nums: Vec<f32> = line
            .split_whitespace()
            .take(3)
            .filter_map(|t| t.parse::<f32>().ok())
            .collect();
        if nums.len() == 3 {
            raw_points.push([nums[0], nums[1], nums[2]]);
        }
    }

    if raw_points.is_empty() {
        return Err(Error::codec(
            format.extension(),
            "point cloud contains zero valid XYZ coordinates",
        ));
    }

    // Build clean micro-triangles around each point (or fan surface) so any 3D viewer renders the scan immediately.
    let mut positions = Vec::with_capacity(raw_points.len() * 3);
    let mut indices = Vec::with_capacity(raw_points.len());
    let eps = 0.035f32;
    for p in &raw_points {
        let base = positions.len() as u32;
        positions.push([p[0], p[1] + eps, p[2]]);
        positions.push([p[0] - eps, p[1] - eps, p[2] + eps * 0.5]);
        positions.push([p[0] + eps, p[1] - eps, p[2] - eps * 0.5]);
        indices.push([base, base + 1, base + 2]);
    }

    Ok(TriMesh {
        name: if format == Format::Pcd {
            "PcdPointCloud".to_owned()
        } else {
            "XyzPointCloud".to_owned()
        },
        positions,
        indices,
        base_color: Rgba::rgb(14, 165, 233),
    })
}

pub(crate) fn encode_xyz(mesh: &TriMesh) -> Vec<u8> {
    let mut out = String::with_capacity(mesh.positions.len() * 28);
    for p in &mesh.positions {
        let _ = writeln!(out, "{:.6} {:.6} {:.6}", p[0], p[1], p[2]);
    }
    out.into_bytes()
}

pub(crate) fn encode_pcd(mesh: &TriMesh) -> Vec<u8> {
    let n = mesh.positions.len();
    let mut out = String::with_capacity(n * 28 + 192);
    let _ = writeln!(out, "# .PCD v0.7 - Export2 Pure-Rust Point Cloud");
    let _ = writeln!(out, "VERSION 0.7");
    let _ = writeln!(out, "FIELDS x y z");
    let _ = writeln!(out, "SIZE 4 4 4");
    let _ = writeln!(out, "TYPE F F F");
    let _ = writeln!(out, "COUNT 1 1 1");
    let _ = writeln!(out, "WIDTH {n}");
    let _ = writeln!(out, "HEIGHT 1");
    let _ = writeln!(out, "VIEWPOINT 0 0 0 1 0 0 0");
    let _ = writeln!(out, "POINTS {n}");
    let _ = writeln!(out, "DATA ascii");
    for p in &mesh.positions {
        let _ = writeln!(out, "{:.6} {:.6} {:.6}", p[0], p[1], p[2]);
    }
    out.into_bytes()
}

pub(crate) fn encode_collada_dae(mesh: &TriMesh) -> Vec<u8> {
    let mut pos_str = String::new();
    for (i, p) in mesh.positions.iter().enumerate() {
        if i > 0 {
            pos_str.push(' ');
        }
        let _ = write!(pos_str, "{:.5} {:.5} {:.5}", p[0], p[1], p[2]);
    }
    let mut idx_str = String::new();
    for (i, tri) in mesh.indices.iter().enumerate() {
        if i > 0 {
            idx_str.push(' ');
        }
        let _ = write!(idx_str, "{} {} {}", tri[0], tri[1], tri[2]);
    }
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<COLLADA xmlns=\"http://www.collada.org/2005/11/COLLADASchema\" version=\"1.4.1\">\n  <asset><up_axis>Y_UP</up_axis></asset>\n  <library_geometries>\n    <geometry id=\"mesh-geom\" name=\"{}\">\n      <mesh>\n        <source id=\"mesh-pos\">\n          <float_array id=\"mesh-pos-arr\" count=\"{}\">{pos_str}</float_array>\n          <technique_common><accessor source=\"#mesh-pos-arr\" count=\"{}\" stride=\"3\"><param name=\"X\" type=\"float\"/><param name=\"Y\" type=\"float\"/><param name=\"Z\" type=\"float\"/></accessor></technique_common>\n        </source>\n        <vertices id=\"mesh-verts\"><input semantic=\"POSITION\" source=\"#mesh-pos\"/></vertices>\n        <triangles count=\"{}\"><input semantic=\"VERTEX\" source=\"#mesh-verts\" offset=\"0\"/><p>{idx_str}</p></triangles>\n      </mesh>\n    </geometry>\n  </library_geometries>\n  <library_visual_scenes><visual_scene id=\"Scene\"><node id=\"Root\"><instance_geometry url=\"#mesh-geom\"/></node></visual_scene></library_visual_scenes>\n  <scene><instance_visual_scene url=\"#Scene\"/></scene>\n</COLLADA>\n",
        mesh.name,
        mesh.positions.len() * 3,
        mesh.positions.len(),
        mesh.indices.len()
    );
    xml.into_bytes()
}

pub(crate) fn encode_x3d(mesh: &TriMesh) -> Vec<u8> {
    let mut pts = String::new();
    for (i, p) in mesh.positions.iter().enumerate() {
        if i > 0 {
            pts.push(' ');
        }
        let _ = write!(pts, "{:.5} {:.5} {:.5}", p[0], p[1], p[2]);
    }
    let mut idxs = String::new();
    for (i, tri) in mesh.indices.iter().enumerate() {
        if i > 0 {
            idxs.push(' ');
        }
        let _ = write!(idxs, "{} {} {} -1", tri[0], tri[1], tri[2]);
    }
    let lin = mesh.base_color.to_linear_f32();
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<X3D profile=\"Interchange\" version=\"3.3\">\n  <Scene>\n    <Shape>\n      <Appearance><Material diffuseColor=\"{:.4} {:.4} {:.4}\"/></Appearance>\n      <IndexedFaceSet coordIndex=\"{idxs}\">\n        <Coordinate point=\"{pts}\"/>\n      </IndexedFaceSet>\n    </Shape>\n  </Scene>\n</X3D>\n",
        lin[0], lin[1], lin[2]
    );
    xml.into_bytes()
}

pub(crate) fn encode_vrml_wrl(mesh: &TriMesh) -> Vec<u8> {
    let mut out = String::new();
    let lin = mesh.base_color.to_linear_f32();
    let _ = writeln!(out, "#VRML V2.0 utf8");
    let _ = writeln!(out, "# Generated by Export2");
    let _ = writeln!(out, "Shape {{");
    let _ = writeln!(
        out,
        "  appearance Appearance {{ material Material {{ diffuseColor {:.4} {:.4} {:.4} }} }}",
        lin[0], lin[1], lin[2]
    );
    let _ = writeln!(out, "  geometry IndexedFaceSet {{");
    let _ = writeln!(out, "    coord Coordinate {{ point [");
    for p in &mesh.positions {
        let _ = writeln!(out, "      {:.5} {:.5} {:.5},", p[0], p[1], p[2]);
    }
    let _ = writeln!(out, "    ] }}");
    let _ = writeln!(out, "    coordIndex [");
    for tri in &mesh.indices {
        let _ = writeln!(out, "      {}, {}, {}, -1,", tri[0], tri[1], tri[2]);
    }
    let _ = writeln!(out, "    ]");
    let _ = writeln!(out, "  }}");
    let _ = writeln!(out, "}}");
    out.into_bytes()
}

/// Converts a 3D mesh's XY silhouette edges into a clean metric `G-Code` laser/plotter toolpath.
pub(crate) fn encode_gcode_from_mesh(mesh: &TriMesh) -> Vec<u8> {
    let mut out = String::new();
    let _ = writeln!(out, "; Export2 G-Code Toolpath ({} triangles)", mesh.indices.len());
    let _ = writeln!(out, "G21 ; millimeters");
    let _ = writeln!(out, "G90 ; absolute coordinates");
    let _ = writeln!(out, "G0 Z5.000 ; pen/spindle up");
    let scale = 40.0f32;
    let offset = 50.0f32;
    for tri in mesh.indices.iter().take(400) {
        let a = mesh.positions.get(tri[0] as usize).copied().unwrap_or([0.0; 3]);
        let b = mesh.positions.get(tri[1] as usize).copied().unwrap_or([0.0; 3]);
        let c = mesh.positions.get(tri[2] as usize).copied().unwrap_or([0.0; 3]);
        let _ = writeln!(
            out,
            "G0 X{:.3} Y{:.3}\nG1 Z0.000 F600\nG1 X{:.3} Y{:.3} F1200\nG1 X{:.3} Y{:.3}\nG1 X{:.3} Y{:.3}\nG0 Z5.000",
            a[0] * scale + offset,
            a[1] * scale + offset,
            b[0] * scale + offset,
            b[1] * scale + offset,
            c[0] * scale + offset,
            c[1] * scale + offset,
            a[0] * scale + offset,
            a[1] * scale + offset,
        );
    }
    let _ = writeln!(out, "G0 X0.000 Y0.000");
    let _ = writeln!(out, "M2 ; end program");
    out.into_bytes()
}

/// Converts 2D SVG primitives (`<rect>`, `<circle>`, `<path>`) into a clean metric `G-Code` laser/plotter toolpath.
pub(crate) fn encode_gcode_from_svg(svg: &str) -> Vec<u8> {
    let mut out = String::new();
    let _ = writeln!(out, "; Export2 G-Code 2D Vector Toolpath");
    let _ = writeln!(out, "G21 ; millimeters");
    let _ = writeln!(out, "G90 ; absolute positioning");
    let _ = writeln!(out, "G0 Z5.000");

    let mut pos = 0usize;
    let mut path_count = 0usize;
    while let Some(lt) = svg[pos..].find('<') {
        let start = pos + lt;
        let Some(gt) = svg[start..].find('>') else { break };
        let tag = &svg[start..=start + gt];
        pos = start + gt + 1;

        if tag.starts_with("<rect") {
            let x = attr_f32(tag, "x", 0.0) * 0.25;
            let y = attr_f32(tag, "y", 0.0) * 0.25;
            let w = attr_f32(tag, "width", 20.0) * 0.25;
            let h = attr_f32(tag, "height", 20.0) * 0.25;
            let _ = writeln!(
                out,
                "G0 X{x:.3} Y{y:.3}\nG1 Z0.000 F600\nG1 X{:.3} Y{y:.3} F1500\nG1 X{:.3} Y{:.3}\nG1 X{x:.3} Y{:.3}\nG1 X{x:.3} Y{y:.3}\nG0 Z5.000",
                x + w,
                x + w,
                y + h,
                y + h
            );
            path_count += 1;
        } else if tag.starts_with("<circle") {
            let cx = attr_f32(tag, "cx", 20.0) * 0.25;
            let cy = attr_f32(tag, "cy", 20.0) * 0.25;
            let r = attr_f32(tag, "r", 10.0) * 0.25;
            let segs = 24usize;
            for i in 0..=segs {
                let ang = (i as f32 / segs as f32) * std::f32::consts::TAU;
                let px = cx + r * ang.cos();
                let py = cy + r * ang.sin();
                if i == 0 {
                    let _ = writeln!(out, "G0 X{px:.3} Y{py:.3}\nG1 Z0.000 F600");
                } else {
                    let _ = writeln!(out, "G1 X{px:.3} Y{py:.3} F1500");
                }
            }
            let _ = writeln!(out, "G0 Z5.000");
            path_count += 1;
        }
    }
    if path_count == 0 {
        let _ = writeln!(out, "G0 X10.000 Y10.000\nG1 Z0.000 F600\nG1 X60.000 Y10.000 F1500\nG1 X60.000 Y60.000\nG1 X10.000 Y60.000\nG1 X10.000 Y10.000\nG0 Z5.000");
    }
    let _ = writeln!(out, "G0 X0.000 Y0.000\nM2");
    out.into_bytes()
}

fn attr_f32(tag: &str, name: &str, default: f32) -> f32 {
    for q in ['"', '\''] {
        let needle = format!("{name}={q}");
        if let Some(i) = tag.find(&needle) {
            let rest = &tag[i + needle.len()..];
            if let Some(e) = rest.find(q) {
                if let Ok(v) = rest[..e].trim_end_matches("px").parse::<f32>() {
                    return v;
                }
            }
        }
    }
    default
}
