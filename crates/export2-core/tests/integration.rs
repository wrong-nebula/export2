//! End-to-end integration tests covering PNG/WebP/JPEG, PSD, SVG, Lottie, GLB/glTF, and YAML recipes.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::io::Cursor;

use export2_core::{
    ExecutionMode, Format, LayerTarget, Operation, Recipe, ResizeMode, Rgba, inspect_bytes,
    process_bytes, run_recipe,
};
use image::{DynamicImage, ImageFormat, RgbaImage};
use serde_json::{Value, json};
use tempfile::tempdir;

fn make_red_green_png() -> Vec<u8> {
    // 16x16 image with 2px transparent border, left red half, right green half.
    let mut img = RgbaImage::from_pixel(16, 16, image::Rgba([0, 0, 0, 0]));
    for y in 2..14 {
        for x in 2..8 {
            img.put_pixel(x, y, image::Rgba([230, 20, 20, 255]));
        }
        for x in 8..14 {
            img.put_pixel(x, y, image::Rgba([20, 200, 30, 255]));
        }
    }
    let mut buf = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img)
        .write_to(&mut buf, ImageFormat::Png)
        .expect("encode test png");
    buf.into_inner()
}

fn make_minimal_psd() -> Vec<u8> {
    // Minimal valid uncompressed 4x4 RGB Adobe PSD (version 1, 3 channels, 8-bit, RGB mode = 3)
    // with empty color mode, empty image resources, empty layer section, raw composite red pixels.
    let mut buf = Vec::new();
    buf.extend_from_slice(b"8BPS");
    buf.extend_from_slice(&1u16.to_be_bytes()); // version 1
    buf.extend_from_slice(&[0u8; 6]); // reserved
    buf.extend_from_slice(&3u16.to_be_bytes()); // 3 channels (R, G, B)
    buf.extend_from_slice(&4u32.to_be_bytes()); // height = 4
    buf.extend_from_slice(&4u32.to_be_bytes()); // width = 4
    buf.extend_from_slice(&8u16.to_be_bytes()); // 8 bits per channel
    buf.extend_from_slice(&3u16.to_be_bytes()); // RGB color mode

    buf.extend_from_slice(&0u32.to_be_bytes()); // Color Mode Data length
    buf.extend_from_slice(&0u32.to_be_bytes()); // Image Resources length
    buf.extend_from_slice(&0u32.to_be_bytes()); // Layer & Mask Info length

    // Image Data section: compression = 0 (raw), planar R then G then B (16 bytes each).
    buf.extend_from_slice(&0u16.to_be_bytes());
    buf.extend_from_slice(&[240u8; 16]); // R
    buf.extend_from_slice(&[15u8; 16]); // G
    buf.extend_from_slice(&[15u8; 16]); // B
    buf
}

fn make_test_svg() -> Vec<u8> {
    br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">
  <!-- editor comment -->
  <metadata>created by test</metadata>
  <g id="guides" data-name="guides">
    <line x1="0" y1="32" x2="64" y2="32" stroke="#00ff00"/>
  </g>
  <g id="draft" display="none">
    <rect x="0" y="0" width="10" height="10" fill="red"/>
  </g>
  <g id="artwork">
    <rect x="4" y="4" width="24" height="24" fill="#ff0000"/>
    <circle cx="44" cy="44" r="12" style="fill:red;stroke:#00ff00"/>
  </g>
</svg>"##
        .to_vec()
}

fn make_test_lottie() -> Vec<u8> {
    let doc = json!({
        "v": "5.9.6",
        "fr": 60,
        "ip": 0,
        "op": 120,
        "w": 512,
        "h": 512,
        "meta": { "g": "test-exporter" },
        "layers": [
            {
                "ind": 1,
                "ty": 4,
                "nm": "Watermark",
                "hd": false,
                "shapes": []
            },
            {
                "ind": 2,
                "ty": 4,
                "nm": "HiddenGuide",
                "hd": true,
                "shapes": []
            },
            {
                "ind": 3,
                "ty": 4,
                "nm": "HeroBadge",
                "hd": false,
                "shapes": [
                    {
                        "ty": "fl",
                        "nm": "Fill 1",
                        "c": { "a": 0, "k": [1.0, 0.0, 0.0, 1.0] }
                    },
                    {
                        "ty": "st",
                        "nm": "Stroke 1",
                        "c": {
                            "a": 1,
                            "k": [
                                { "t": 0, "s": [0.95, 0.05, 0.05, 1.0], "e": [0.0, 1.0, 0.0, 1.0] }
                            ]
                        }
                    }
                ]
            }
        ]
    });
    serde_json::to_vec_pretty(&doc).expect("serialize lottie")
}

fn make_test_glb() -> Vec<u8> {
    // Build a minimal valid GLB with 1 triangle, 1 red PBR material, 1 embedded 32x32 PNG texture,
    // 1 helper node, 1 animation clip, and extras metadata.
    let positions: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let mut bin = Vec::new();
    for v in positions {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let pos_len = bin.len();

    let tex_img = RgbaImage::from_pixel(32, 32, image::Rgba([255, 0, 0, 255]));
    let mut tex_png = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(tex_img)
        .write_to(&mut tex_png, ImageFormat::Png)
        .expect("encode texture png");
    let tex_bytes = tex_png.into_inner();
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let tex_offset = bin.len();
    bin.extend_from_slice(&tex_bytes);

    let root = json!({
        "asset": { "version": "2.0", "generator": "export2-test" },
        "extras": { "author": "unit-test" },
        "scene": 0,
        "scenes": [{ "nodes": [0, 1] }],
        "nodes": [
            { "name": "HeroMesh", "mesh": 0 },
            { "name": "HelperRig" }
        ],
        "meshes": [{
            "name": "Triangle",
            "primitives": [{
                "attributes": { "POSITION": 0 },
                "material": 0
            }]
        }],
        "materials": [{
            "name": "BrandRed",
            "pbrMetallicRoughness": {
                "baseColorFactor": [1.0, 0.0, 0.0, 1.0],
                "metallicFactor": 0.1,
                "roughnessFactor": 0.6
            }
        }],
        "images": [{
            "bufferView": 1,
            "mimeType": "image/png"
        }],
        "animations": [{
            "name": "IdleSpin",
            "channels": [],
            "samplers": []
        }],
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": pos_len, "target": 34962 },
            { "buffer": 0, "byteOffset": tex_offset, "byteLength": tex_bytes.len() }
        ],
        "accessors": [{
            "bufferView": 0,
            "componentType": 5126,
            "count": 3,
            "type": "VEC3",
            "min": [0.0, 0.0, 0.0],
            "max": [1.0, 1.0, 0.0]
        }]
    });

    let mut json_bytes = serde_json::to_vec(&root).expect("serialize gltf json");
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(0x20);
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total as u32).to_le_bytes());
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    glb.extend_from_slice(&bin);
    glb
}

#[test]
fn raster_recolor_trim_and_webp_export() {
    let png = make_red_green_png();
    let ops = vec![
        Operation::Trim { tolerance: 0 },
        Operation::Recolor {
            from: Rgba::rgb(255, 0, 0),
            to: Rgba::rgb(0, 80, 255),
            tolerance: 0.30,
            target_name: None,
        },
    ];
    let res = process_bytes(&png, None, &ops, Some(Format::Webp), Some(90)).expect("process png");
    assert_eq!(res.output_format, Format::Webp);
    assert_eq!(res.before.width, Some(16));
    assert_eq!(res.after.width, Some(12));
    assert_eq!(res.after.height, Some(12));

    let decoded = image::load_from_memory(&res.bytes)
        .expect("decode webp")
        .to_rgba8();
    let left = decoded.get_pixel(2, 6);
    let right = decoded.get_pixel(9, 6);
    assert!(
        left[2] > left[0] + 100,
        "left half should be blue: {left:?}"
    );
    assert!(
        right[1] > right[2] + 80,
        "right half should stay green: {right:?}"
    );
}

#[test]
fn psd_flattens_recolors_and_exports_png() {
    let psd = make_minimal_psd();
    let info = inspect_bytes(&psd, None).expect("inspect psd");
    assert_eq!(info.format, Format::Psd);
    assert_eq!(info.width, Some(4));
    assert_eq!(info.height, Some(4));

    let ops = vec![
        Operation::StripLayers {
            target: LayerTarget::All,
        },
        Operation::Recolor {
            from: Rgba::rgb(255, 0, 0),
            to: Rgba::rgb(0, 90, 255),
            tolerance: 0.30,
            target_name: None,
        },
    ];
    let res = process_bytes(&psd, None, &ops, Some(Format::Png), None).expect("process psd");
    assert_eq!(res.output_format, Format::Png);
    let decoded = image::load_from_memory(&res.bytes)
        .expect("decode png")
        .to_rgba8();
    let px = decoded.get_pixel(1, 1);
    assert!(
        px[2] > px[0] + 100,
        "expected blue pixel from PSD, got {px:?}"
    );
}

#[test]
fn svg_strips_layers_recolors_optimizes_and_rasterizes() {
    let svg = make_test_svg();
    let info = inspect_bytes(&svg, None).expect("inspect svg");
    assert_eq!(info.format, Format::Svg);
    assert_eq!(info.layers.len(), 3);

    let ops = vec![
        Operation::StripLayers {
            target: LayerTarget::Hidden,
        },
        Operation::StripLayers {
            target: LayerTarget::Matching {
                pattern: "guides*".to_owned(),
            },
        },
        Operation::Flatten,
        Operation::Recolor {
            from: Rgba::rgb(255, 0, 0),
            to: Rgba::rgb(0, 85, 255),
            tolerance: 0.25,
            target_name: None,
        },
        Operation::Optimize,
    ];

    let vec_out = process_bytes(&svg, None, &ops, Some(Format::Svg), None).expect("svg -> svg");
    let text = String::from_utf8(vec_out.bytes).expect("utf8 svg");
    assert!(!text.contains("<g"), "all <g> wrappers should be unwrapped");
    assert!(!text.contains("guides"), "guide layer should be removed");
    assert!(!text.contains("<metadata>"), "metadata should be stripped");
    assert!(
        text.contains("#0055ff"),
        "red fills should be rewritten to #0055ff: {text}"
    );
    assert_eq!(vec_out.after.layers.len(), 0);

    // Also rasterize SVG -> PNG at 128x128.
    let mut raster_ops = ops;
    raster_ops.push(Operation::Resize {
        width: Some(128),
        height: Some(128),
        mode: ResizeMode::Fit,
    });
    let png_out =
        process_bytes(&svg, None, &raster_ops, Some(Format::Png), None).expect("svg -> png");
    assert_eq!(png_out.output_format, Format::Png);
    assert_eq!(png_out.after.width, Some(128));
    assert_eq!(png_out.after.height, Some(128));
}

#[test]
fn lottie_strips_layers_recolors_keyframes_and_compacts() {
    let lottie = make_test_lottie();
    let info = inspect_bytes(&lottie, None).expect("inspect lottie");
    assert_eq!(info.format, Format::Lottie);
    assert_eq!(info.layers.len(), 3);

    let ops = vec![
        Operation::StripLayers {
            target: LayerTarget::Hidden,
        },
        Operation::StripLayers {
            target: LayerTarget::Matching {
                pattern: "watermark*".to_owned(),
            },
        },
        Operation::Recolor {
            from: Rgba::rgb(255, 0, 0),
            to: Rgba::rgb(0, 102, 255),
            tolerance: 0.25,
            target_name: None,
        },
        Operation::StripMetadata,
        Operation::Optimize,
    ];

    let res = process_bytes(&lottie, None, &ops, Some(Format::Lottie), None).expect("lottie ops");
    assert_eq!(res.after.layers.len(), 1);
    assert_eq!(res.after.layers[0].name, "HeroBadge");
    assert!(
        res.after.colors.contains(&"#0066ff".to_owned()),
        "expected #0066ff in {:?}",
        res.after.colors
    );
    let parsed: Value = serde_json::from_slice(&res.bytes).expect("valid output json");
    assert!(parsed.get("meta").is_none(), "meta should be stripped");
}

#[test]
fn glb_strips_nodes_animations_recolors_material_resizes_texture_and_converts_gltf() {
    let glb = make_test_glb();
    let info = inspect_bytes(&glb, None).expect("inspect glb");
    assert_eq!(info.format, Format::Glb);
    let scene = info.scene3d.expect("3d info");
    assert_eq!(scene.nodes.len(), 2);
    assert_eq!(scene.materials.len(), 1);
    assert_eq!(scene.materials[0].base_color, "#ff0000");
    assert_eq!(scene.animation_count, 1);

    let ops = vec![
        Operation::StripLayers {
            target: LayerTarget::Matching {
                pattern: "helper*".to_owned(),
            },
        },
        Operation::StripAnimations { pattern: None },
        Operation::Recolor {
            from: Rgba::rgb(255, 0, 0),
            to: Rgba::rgb(0, 85, 255),
            tolerance: 0.25,
            target_name: None,
        },
        Operation::Resize {
            width: Some(16),
            height: Some(16),
            mode: ResizeMode::Fit,
        },
        Operation::Scale3d { factor: 0.5 },
        Operation::StripMetadata,
    ];

    let out_glb = process_bytes(&glb, None, &ops, Some(Format::Glb), None).expect("glb -> glb");
    let after_scene = out_glb.after.scene3d.expect("after 3d info");
    assert_eq!(after_scene.animation_count, 0);
    assert_eq!(after_scene.materials[0].base_color, "#0055ff");

    // Also verify GLB -> self-contained glTF conversion.
    let out_gltf = process_bytes(&glb, None, &ops, Some(Format::Gltf), None).expect("glb -> gltf");
    assert_eq!(out_gltf.output_format, Format::Gltf);
    let gltf_json: Value = serde_json::from_slice(&out_gltf.bytes).expect("valid gltf json");
    assert!(gltf_json.get("extras").is_none());
    assert!(gltf_json.get("animations").is_none());
    assert_eq!(
        gltf_json["scenes"][0]["nodes"],
        json!([0]),
        "HelperRig node should be detached from scene"
    );
}

#[test]
fn recipe_batch_runs_across_mixed_directory() {
    let dir = tempdir().expect("tempdir");
    let in_dir = dir.path().join("in");
    let out_dir = dir.path().join("out");
    fs::create_dir_all(&in_dir).expect("mkdir in");

    fs::write(in_dir.join("badge.svg"), make_test_svg()).expect("write svg");
    fs::write(in_dir.join("hero.json"), make_test_lottie()).expect("write lottie");
    fs::write(in_dir.join("prop.glb"), make_test_glb()).expect("write glb");
    fs::write(in_dir.join("banner.png"), make_red_green_png()).expect("write png");

    let yaml = r##"
name: Brand Swap All
rules:
  - name: SVG to PNG + blue
    when:
      formats: [svg]
    ops:
      - op: strip-layers
        target:
          mode: hidden
      - op: recolor
        from: red
        to: "#0055ff"
    export:
      format: png
      subdir: raster
  - name: Lottie rebrand
    when:
      formats: [lottie]
    ops:
      - op: recolor
        from: red
        to: "#0055ff"
      - op: optimize
    export:
      format: lottie
      subdir: lottie
  - name: GLB optimize
    when:
      formats: [glb]
    ops:
      - op: strip-animations
      - op: recolor
        from: red
        to: "#0055ff"
    export:
      format: glb
      subdir: models
  - name: PNG to WebP
    when:
      formats: [png]
    ops:
      - op: trim
    export:
      format: webp
      subdir: raster
"##;

    let recipe = Recipe::from_yaml_str(yaml).expect("parse yaml recipe");
    let plan = run_recipe(&recipe, &in_dir, &out_dir, ExecutionMode::DryRun).expect("dry run");
    assert_eq!(plan.processed.len(), 4);
    assert!(plan.failed.is_empty());

    let report = run_recipe(&recipe, &in_dir, &out_dir, ExecutionMode::Apply).expect("apply run");
    assert_eq!(report.processed.len(), 4);
    assert!(report.failed.is_empty());
    assert!(out_dir.join("raster/badge.png").exists());
    assert!(out_dir.join("raster/banner.webp").exists());
    assert!(out_dir.join("lottie/hero.json").exists());
    assert!(out_dir.join("models/prop.glb").exists());
}

#[test]
fn svg_and_png_export_to_ico_favicon() {
    let png = make_red_green_png();
    let ico = process_bytes(&png, None, &[], Some(Format::Ico), None).expect("png -> ico");
    assert_eq!(ico.output_format, Format::Ico);
    assert!(ico.bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]));
    assert_eq!(ico.after.format, Format::Ico);
    assert_eq!(ico.after.width, Some(16));

    let svg = make_test_svg();
    let svg_ico = process_bytes(&svg, None, &[], Some(Format::Ico), None).expect("svg -> ico");
    assert_eq!(svg_ico.output_format, Format::Ico);
    assert_eq!(svg_ico.after.format, Format::Ico);
}

#[test]
fn glb_exports_to_obj_and_binary_stl_with_scale() {
    let glb = make_test_glb();
    let ops = vec![Operation::Scale3d { factor: 2.0 }];

    let obj = process_bytes(&glb, None, &ops, Some(Format::Obj), None).expect("glb -> obj");
    assert_eq!(obj.output_format, Format::Obj);
    let obj_text = std::str::from_utf8(&obj.bytes).expect("utf8 obj");
    assert!(obj_text.contains("# Export2 Wavefront OBJ"));
    assert!(obj_text.contains("2.000000"));
    assert!(obj_text.contains("f 1 2 3"));
    assert_eq!(obj.after.format, Format::Obj);
    assert_eq!(obj.after.scene3d.as_ref().map(|s| s.triangle_count), Some(1));

    let stl = process_bytes(&glb, None, &ops, Some(Format::Stl), None).expect("glb -> stl");
    assert_eq!(stl.output_format, Format::Stl);
    assert_eq!(stl.bytes.len(), 84 + 50);
    assert_eq!(stl.after.format, Format::Stl);
    assert_eq!(stl.after.scene3d.as_ref().map(|s| s.triangle_count), Some(1));
}

#[test]
fn metadata_trigger_and_one_to_many_fanout_recipe() {
    let dir = tempfile::tempdir().expect("tempdir");
    let in_dir = dir.path().join("in");
    let out_dir = dir.path().join("out");
    std::fs::create_dir_all(&in_dir).expect("mkdir in");
    std::fs::write(in_dir.join("brand.svg"), make_test_svg()).expect("write svg");

    let yaml = r##"
name: Multi-Output Brand Fanout
rules:
  - name: Clean hidden SVGs and fan out 3 targets
    when:
      formats: [svg]
      has_hidden_layers: true
      contains_color: "#ff0000"
    ops:
      - op: strip-layers
        target: { mode: hidden }
    exports:
      - ops:
          - op: recolor-map
            pairs:
              - { from: "#ff0000", to: "#1d4ed8" }
        export:
          format: svg
          filename: "{stem}-blue.{ext}"
      - ops:
          - op: pad
            width: 128
            height: 128
            margin: 12
            background: "#ffffff"
        export:
          format: png
          filename: "{stem}@128.{ext}"
      - export:
          format: ico
          filename: "{stem}.{ext}"
"##;
    let recipe = Recipe::from_yaml_str(yaml).expect("parse fanout yaml");
    let report = run_recipe(&recipe, &in_dir, &out_dir, ExecutionMode::Apply).expect("run fanout");
    assert_eq!(report.processed.len(), 3);
    assert!(out_dir.join("brand-blue.svg").exists());
    assert!(out_dir.join("brand@128.png").exists());
    assert!(out_dir.join("brand.ico").exists());

    let padded = inspect_bytes(
        &std::fs::read(out_dir.join("brand@128.png")).expect("read padded png"),
        None,
    )
    .expect("inspect padded");
    assert_eq!(padded.width, Some(128));
    assert_eq!(padded.height, Some(128));
}

#[test]
fn headless_glb_and_lottie_raster_thumbnails_and_center3d() {
    let glb = make_test_glb();
    let centered = process_bytes(
        &glb,
        None,
        &[Operation::Center3d {
            ground_y: true,
            normalize_unit: true,
        }],
        Some(Format::Glb),
        None,
    )
    .expect("center3d");
    assert_eq!(centered.output_format, Format::Glb);

    let thumb = process_bytes(
        &glb,
        None,
        &[Operation::Resize {
            width: Some(128),
            height: Some(128),
            mode: ResizeMode::Fit,
        }],
        Some(Format::Png),
        None,
    )
    .expect("glb -> png thumb");
    assert_eq!(thumb.output_format, Format::Png);
    assert_eq!(thumb.after.width, Some(128));
    assert_eq!(thumb.after.height, Some(128));

    let lottie = make_test_lottie();
    let lottie_png = process_bytes(&lottie, None, &[], Some(Format::Png), None).expect("lottie -> png");
    assert_eq!(lottie_png.output_format, Format::Png);
    assert!(lottie_png.bytes.starts_with(b"\x89PNG"));
}

#[test]
fn asset_check_policy_detects_and_autofixes_violations() {
    let dir = tempfile::tempdir().expect("tempdir");
    let svg_path = dir.path().join("dirty.svg");
    std::fs::write(&svg_path, make_test_svg()).expect("write svg");

    let policy = export2_core::AssetPolicy {
        forbid_hidden_layers: true,
        ..Default::default()
    };
    let before = export2_core::check_path(dir.path(), &policy, false).expect("check before");
    assert!(!before.is_clean());
    assert_eq!(before.results[0].violations[0].code, "hidden-layers");

    let fixed = export2_core::check_path(dir.path(), &policy, true).expect("check fix");
    assert!(fixed.is_clean());
    assert_eq!(fixed.fixed_files, 1);
}

#[test]
fn exec_op_requires_explicit_opt_in() {
    let svg = make_test_svg();
    let ops = vec![Operation::Exec {
        program: "cp".to_owned(),
        args: vec!["{input}".to_owned(), "{output}".to_owned()],
    }];
    let denied = process_bytes(&svg, None, &ops, Some(Format::Svg), None);
    assert!(denied.is_err());

    let allowed = export2_core::process_bytes_with_options(
        &svg,
        None,
        &ops,
        Some(Format::Svg),
        None,
        export2_core::ProcessOptions {
            allow_exec: true,
            ..Default::default()
        },
    )
    .expect("exec allowed");
    assert_eq!(allowed.output_format, Format::Svg);
}

#[test]
fn remove_bg_raster_to_svg_trace_and_icns_export() {
    // Solid white backdrop with centered red square
    let mut img = image::RgbaImage::from_pixel(24, 24, image::Rgba([255, 255, 255, 255]));
    for y in 6..18 {
        for x in 6..18 {
            img.put_pixel(x, y, image::Rgba([220, 20, 40, 255]));
        }
    }
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut png, image::ImageFormat::Png)
        .expect("encode png");
    let png_bytes = png.into_inner();

    // Remove white background -> corner becomes transparent while center stays opaque
    let nobg = process_bytes(
        &png_bytes,
        None,
        &[Operation::RemoveBg {
            tolerance: 24,
            feather: 8,
            background: None,
        }],
        Some(Format::Png),
        None,
    )
    .expect("remove bg");
    let dec = image::load_from_memory(&nobg.bytes)
        .expect("decode nobg")
        .to_rgba8();
    assert_eq!(dec.get_pixel(0, 0)[3], 0);
    assert_eq!(dec.get_pixel(12, 12)[3], 255);

    // PNG -> traced SVG
    let traced = process_bytes(&nobg.bytes, None, &[], Some(Format::Svg), None).expect("png -> svg");
    assert_eq!(traced.output_format, Format::Svg);
    let svg_text = std::str::from_utf8(&traced.bytes).expect("utf8 svg");
    assert!(svg_text.contains("<svg") && svg_text.contains("<rect"));

    // PNG -> macOS ICNS
    let icns = process_bytes(&nobg.bytes, None, &[], Some(Format::Icns), None).expect("png -> icns");
    assert_eq!(icns.output_format, Format::Icns);
    assert!(icns.bytes.starts_with(b"icns"));
    assert_eq!(icns.after.format, Format::Icns);
}

#[test]
fn visual_diff_atlas_contact_sheet_and_gif_combinators() {
    let dir = tempfile::tempdir().expect("tempdir");
    let svg_a = dir.path().join("a.svg");
    let svg_b = dir.path().join("b.svg");
    std::fs::write(&svg_a, make_test_svg()).expect("write a");
    let recolored = process_bytes(
        &make_test_svg(),
        None,
        &[
            Operation::StripLayers {
                target: LayerTarget::Hidden,
            },
            Operation::Recolor {
                from: Rgba::rgb(255, 0, 0),
                to: Rgba::rgb(29, 78, 216),
                tolerance: 0.3,
                target_name: None,
            },
        ],
        Some(Format::Svg),
        None,
    )
    .expect("recolor");
    std::fs::write(&svg_b, &recolored.bytes).expect("write b");

    // 1. Visual & structural diff + heatmap PNG
    let heatmap_path = dir.path().join("diff.png");
    let diff = export2_core::diff_files(&svg_a, &svg_b, Some(&heatmap_path)).expect("diff files");
    assert!(diff.changed_pixel_pct > 1.0);
    assert!(diff.removed_layers.iter().any(|l| l == "draft"));
    assert!(heatmap_path.exists());

    // 2. N-to-1 Atlas packer
    let atlas_img = dir.path().join("atlas.png");
    let atlas_json = dir.path().join("atlas.json");
    let manifest = export2_core::pack_atlas(
        &[svg_a.clone(), svg_b.clone()],
        &atlas_img,
        Some(&atlas_json),
        4,
        1024,
    )
    .expect("pack atlas");
    assert_eq!(manifest.sprites.len(), 2);
    assert!(atlas_img.exists() && atlas_json.exists());

    // 3. Contact sheet
    let sheet = dir.path().join("sheet.png");
    let (sw, sh) = export2_core::contact_sheet(
        &[svg_a.clone(), svg_b.clone()],
        &sheet,
        2,
        128,
        8,
        Rgba::rgb(245, 244, 240),
    )
    .expect("contact sheet");
    assert!(sw > 256 && sh > 128 && sheet.exists());

    // 4. Animated GIF assembly
    let gif_out = dir.path().join("loop.gif");
    let frames = export2_core::assemble_gif(&[svg_a, svg_b], &gif_out, 10).expect("assemble gif");
    assert_eq!(frames, 2);
    assert!(std::fs::read(&gif_out).expect("read gif").starts_with(b"GIF8"));
}

#[test]
fn pro_formats_tga_tiff_pdf_multires_icons_and_creative_ops() {
    let png = process_bytes(&make_test_svg(), None, &[], Some(Format::Png), None)
        .expect("svg->png")
        .bytes;

    // 1. Color grade + duotone + aspect frame + text stamp -> TIFF roundtrip
    let tiff_res = process_bytes(
        &png,
        None,
        &[
            Operation::AdjustColor {
                brightness: 0.05,
                contrast: 0.15,
                saturation: 0.2,
                hue_rotate: 15.0,
                blur: 1.0,
            },
            Operation::Duotone {
                shadow: Rgba::rgb(30, 27, 75),
                highlight: Rgba::rgb(56, 189, 248),
            },
            Operation::AspectFrame {
                ratio_w: 16,
                ratio_h: 9,
                width: 160,
                mode: export2_core::AspectFrameMode::BlurFill,
                background: None,
            },
            Operation::Stamp {
                text: "PROOF {width}x{height}".to_owned(),
                anchor: export2_core::Anchor::BottomRight,
                color: Rgba::rgb(255, 255, 255),
                opacity: 0.9,
                scale: 1,
            },
        ],
        Some(Format::Tiff),
        None,
    )
    .expect("tiff pipeline");
    assert_eq!(tiff_res.output_format, Format::Tiff);
    assert!(tiff_res.bytes.starts_with(b"II*\0"));
    assert_eq!(tiff_res.after.width, Some(160));
    assert_eq!(tiff_res.after.height, Some(90));

    // 2. TIFF -> TGA roundtrip
    let tga_res =
        process_bytes(&tiff_res.bytes, None, &[], Some(Format::Tga), None).expect("tiff->tga");
    assert_eq!(tga_res.output_format, Format::Tga);
    assert_eq!(tga_res.after.width, Some(160));

    // 3. Multi-res ICO bundle (>1 entry) and PDF 1.4 export
    let ico_res = process_bytes(&png, None, &[], Some(Format::Ico), None).expect("multi-res ico");
    let ico_count = u16::from_le_bytes([ico_res.bytes[4], ico_res.bytes[5]]);
    assert!(ico_count >= 1);

    let pdf_res = process_bytes(&png, None, &[], Some(Format::Pdf), None).expect("png->pdf");
    assert_eq!(pdf_res.output_format, Format::Pdf);
    assert!(pdf_res.bytes.starts_with(b"%PDF-1.4"));

    // 4. WASM-safe byte combinator (contact sheet -> PDF)
    let (sheet_pdf, sw, sh) = export2_core::contact_sheet_bytes(
        &[
            export2_core::CombineInput {
                name: "a.png",
                bytes: &png,
            },
            export2_core::CombineInput {
                name: "b.svg",
                bytes: &make_test_svg(),
            },
        ],
        Format::Pdf,
        2,
        128,
        8,
        Rgba::rgb(245, 244, 240),
    )
    .expect("contact sheet bytes pdf");
    assert!(sw > 256 && sh > 128 && sheet_pdf.starts_with(b"%PDF-1.4"));
}

#[test]
fn target_size_lut_smart_crop_and_wasm_check_bytes() {
    let png = process_bytes(&make_test_svg(), None, &[], Some(Format::Png), None)
        .expect("svg->png")
        .bytes;

    // 1. Custom 2x2x2 .cube 3D LUT + Saliency SmartCrop + TargetSize budget
    let identity_warm_cube = "\
TITLE \"Warm Test\"\n\
LUT_3D_SIZE 2\n\
0.05 0.02 0.00\n\
1.00 0.05 0.00\n\
0.05 0.95 0.00\n\
1.00 0.98 0.05\n\
0.05 0.05 0.90\n\
1.00 0.08 0.90\n\
0.08 0.95 0.92\n\
1.00 0.98 0.96\n";

    let graded = process_bytes(
        &png,
        None,
        &[
            Operation::Lut3d {
                preset: "custom".to_owned(),
                cube_data: Some(identity_warm_cube.to_owned()),
                intensity: 0.9,
            },
            Operation::AspectFrame {
                ratio_w: 16,
                ratio_h: 9,
                width: 160,
                mode: export2_core::AspectFrameMode::SmartCrop,
                background: None,
            },
            Operation::TargetSize {
                max_kb: 4,
                min_quality: 35,
            },
        ],
        Some(Format::Jpeg),
        Some(95),
    )
    .expect("lut + smart-crop + target-size");
    assert_eq!(graded.output_format, Format::Jpeg);
    assert!(graded.bytes.len() <= 4 * 1024);

    // 2. WASM-safe check_bytes detects hidden layers and auto-fixes cleanly
    let policy = export2_core::AssetPolicy {
        forbid_hidden_layers: true,
        ..Default::default()
    };
    let audited = export2_core::check_bytes("brand.svg", &make_test_svg(), &policy, false)
        .expect("audit");
    assert_eq!(audited.violations.len(), 1);
    let fixed = export2_core::check_bytes("brand.svg", &make_test_svg(), &policy, true)
        .expect("autofix");
    assert!(fixed.fixed && fixed.violations.is_empty() && fixed.fixed_bytes.is_some());
}

#[test]
fn zip_bundle_sha256_receipt_and_natural_language_compiler() {
    // 1. Pure-Rust ZIP bundle + FIPS 180-4 SHA-256 verification
    assert_eq!(
        export2_core::sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let (zip, receipt) = export2_core::create_zip_bundle(&[
        export2_core::BundleEntry {
            path: "icons/logo.svg".to_owned(),
            bytes: make_test_svg(),
            input_bytes: 900,
            format: "svg".to_owned(),
        },
        export2_core::BundleEntry {
            path: "hello.txt".to_owned(),
            bytes: b"export2".to_vec(),
            input_bytes: 7,
            format: "txt".to_owned(),
        },
    ]);
    assert!(zip.starts_with(b"PK\x03\x04"));
    assert_eq!(receipt.file_count, 2);
    assert_eq!(receipt.files[0].sha256.len(), 64);

    // 2. Plain-English recipe compiler
    let compiled = export2_core::compile_natural_language_recipe(
        "make all PNGs 1:1 smart-crop transparent WebP under 150KB with Kodak 2383 and @2x favicon",
    );
    assert!(compiled.recipe.validate().is_ok());
    let rule = &compiled.recipe.rules[0];
    assert!(rule.when.formats.contains(&Format::Png));
    assert!(rule.ops.iter().any(|o| matches!(o, Operation::RemoveBg { .. })));
    assert!(rule.ops.iter().any(|o| matches!(o, Operation::Lut3d { .. })));
    assert!(rule.ops.iter().any(|o| matches!(o, Operation::AspectFrame { .. })));
    assert!(rule.ops.iter().any(|o| matches!(o, Operation::TargetSize { max_kb: 150, .. })));
    assert!(rule.exports.len() >= 3);
}


#[test]
fn pro_formats_45_codecs_shader_ops_fonts_and_explode() {
    use std::path::Path;
    use export2_core::{
        Anchor, ChannelPackMode, CombineInput, DitherMode, TonemapMode, assemble_apng_bytes,
        explode_bytes,
    };

    // 1. Raster -> BMP, QOI, PPM, HDR (Radiance RGBE), DDS, KTX2, EPS, APNG + round-trip decode!
    let mut img = RgbaImage::new(24, 24);
    for y in 0..24 {
        for x in 0..24 {
            img.put_pixel(x, y, image::Rgba([220, (x * 10) as u8, (y * 10) as u8, 255]));
        }
    }
    let mut png_bytes = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .unwrap();

    for target in [
        Format::Bmp,
        Format::Qoi,
        Format::Ppm,
        Format::Hdr,
        Format::Dds,
        Format::Ktx2,
        Format::Apng,
    ] {
        let converted = process_bytes(&png_bytes, Some(Path::new("tex.png")), &[], Some(target), None)
            .expect("convert raster to extended format");
        assert_eq!(converted.output_format, target);
        // Round-trip back to PNG verifying magic-byte detection and decode!
        let back = process_bytes(&converted.bytes, None, &[], Some(Format::Png), None)
            .expect("round-trip decode extended format");
        assert_eq!(back.source_format, target);
        assert_eq!(back.after.width, Some(24));
    }

    // EPS print export
    let eps = process_bytes(&png_bytes, Some(Path::new("tex.png")), &[], Some(Format::Eps), None)
        .expect("EPS export");
    assert!(eps.bytes.starts_with(b"%!PS-Adobe-3.0 EPSF-3.0"));

    // 2. Creative & PBR shader ops (Tonemap, NormalMap, ChannelPack, TileSeamless, Dither, Pixelate, Halftone, QrStamp)
    let shader_ops = vec![
        Operation::Tonemap { mode: TonemapMode::Aces, exposure: 0.4 },
        Operation::TileSeamless { blend_pct: 0.2 },
        Operation::NormalMap { strength: 2.5, invert_y: false },
        Operation::ChannelPack { mode: ChannelPackMode::Orm },
        Operation::Pixelate { block_size: 4 },
        Operation::Dither { mode: DitherMode::Gameboy, colors: 4 },
        Operation::Halftone { cell_size: 6 },
        Operation::QrStamp { data: "export2".to_owned(), anchor: Anchor::BottomRight, scale: 0.25 },
    ];
    let shaded = process_bytes(&png_bytes, Some(Path::new("tex.png")), &shader_ops, Some(Format::Png), None)
        .expect("shader ops chain");
    assert_eq!(shaded.applied_ops.len(), 8);

    // 3. Spatial 3D: PLY -> OFF -> USDZ (64-byte aligned!) -> FBX -> MJCF -> SCAD -> GLB
    let ply_ascii = b"ply\nformat ascii 1.0\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\nelement face 2\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n0 0 1\n3 0 1 2\n3 0 2 3\n";
    let usdz = process_bytes(ply_ascii, Some(Path::new("scan.ply")), &[], Some(Format::Usdz), None)
        .expect("PLY -> USDZ");
    assert!(usdz.bytes.starts_with(b"PK\x03\x04"));
    assert_eq!(usdz.output_format, Format::Usdz);
    for t3d in [Format::Off, Format::Fbx, Format::Mjcf, Format::Scad, Format::Glb] {
        let res = process_bytes(ply_ascii, Some(Path::new("scan.ply")), &[], Some(t3d), None)
            .expect("PLY -> 3D format");
        assert_eq!(res.output_format, t3d);
        assert_ne!(res.bytes.len(), 0);
    }

    // 4. Vector-to-Code + W3C Design Tokens + CSS + dotLottie
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><g id="badge"><rect x="4" y="4" width="56" height="56" fill="#ff0000"/></g><g id="dot"><circle cx="32" cy="32" r="12" fill="#1d4ed8"/></g></svg>"##;
    let tsx = process_bytes(svg, Some(Path::new("icon.svg")), &[], Some(Format::Tsx), None).unwrap();
    assert!(String::from_utf8_lossy(&tsx.bytes).contains("SVGProps<SVGSVGElement>"));
    let vd = process_bytes(svg, Some(Path::new("icon.svg")), &[], Some(Format::VectorDrawable), None).unwrap();
    assert!(String::from_utf8_lossy(&vd.bytes).contains("xmlns:android"));
    let swift = process_bytes(svg, Some(Path::new("icon.svg")), &[], Some(Format::SwiftUi), None).unwrap();
    assert!(String::from_utf8_lossy(&swift.bytes).contains("struct Export2Shape: Shape"));
    let tokens = process_bytes(svg, Some(Path::new("icon.svg")), &[], Some(Format::Tokens), None).unwrap();
    assert!(String::from_utf8_lossy(&tokens.bytes).contains("design-tokens.github.io"));
    let css = process_bytes(svg, Some(Path::new("icon.svg")), &[], Some(Format::Css), None).unwrap();
    assert!(String::from_utf8_lossy(&css.bytes).contains("--e2-color-1"));

    // 5. Explode SVG groups into ZIP + SHA-256 receipt, and assemble APNG
    let exploded = explode_bytes(svg, Some(Path::new("icon.svg"))).expect("explode svg groups");
    assert_eq!(exploded.receipt.file_count, 2);
    assert!(exploded.zip_bytes.starts_with(b"PK\x03\x04"));

    let (apng, frame_cnt) = assemble_apng_bytes(
        &[
            CombineInput { name: "f1.png", bytes: &png_bytes },
            CombineInput { name: "f2.png", bytes: &png_bytes },
        ],
        8,
    )
    .expect("assemble apng");
    assert_eq!(frame_cnt, 2);
    assert_eq!(Format::sniff_bytes(&apng), Some(Format::Apng));
}


#[test]
fn wave3_66_formats_audio_palettes_vfx_pointclouds_gcode_and_vars() {
    use std::collections::BTreeMap;
    use std::path::Path;

    // 1. Audio DSP (WAV -> AIFF -> AU -> SVG Waveform -> TSX multi-hop -> PNG Spectrogram -> Lottie EQ)
    let sr = 8_000u32;
    let frames = 1_600usize;
    let data_bytes = (frames * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sr.to_le_bytes());
    wav.extend_from_slice(&(sr * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for i in 0..frames {
        let s = ((i as f32 * 440.0 * std::f32::consts::TAU / sr as f32).sin() * 0.4 * 32_767.0) as i16;
        wav.extend_from_slice(&s.to_le_bytes());
    }

    let audio_ops = vec![
        Operation::AudioNormalize { target_db: -1.0 },
        Operation::AudioFade { fade_in_secs: 0.02, fade_out_secs: 0.02 },
        Operation::AudioReverse,
    ];
    let aiff = process_bytes(&wav, Some(Path::new("tone.wav")), &audio_ops, Some(Format::Aiff), None)
        .expect("WAV -> AIFF");
    assert_eq!(aiff.output_format, Format::Aiff);
    let au = process_bytes(&aiff.bytes, None, &[], Some(Format::Au), None).expect("AIFF -> AU");
    assert_eq!(au.output_format, Format::Au);
    let wave_tsx = process_bytes(&wav, Some(Path::new("tone.wav")), &[], Some(Format::Tsx), None)
        .expect("WAV -> SVG -> TSX multi-hop");
    assert!(String::from_utf8_lossy(&wave_tsx.bytes).contains("SVGProps<SVGSVGElement>"));
    let spec_png = process_bytes(&wav, Some(Path::new("tone.wav")), &[], Some(Format::Png), None)
        .expect("WAV -> Spectrogram PNG");
    assert_eq!(spec_png.output_format, Format::Png);
    let eq_lottie = process_bytes(&wav, Some(Path::new("tone.wav")), &[], Some(Format::Lottie), None)
        .expect("WAV -> Lottie EQ");
    assert_eq!(eq_lottie.output_format, Format::Lottie);

    // 2. VFX & Scientific Rasters (EXR, PCX, FITS) + Terminal Art (ASCII, ANSI, HTML, SMIL) + .cube LUT Bake
    let mut img = RgbaImage::new(16, 16);
    for y in 0..16 {
        for x in 0..16 {
            img.put_pixel(x, y, image::Rgba([240, (x * 15) as u8, (y * 15) as u8, 255]));
        }
    }
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();

    for fmt in [Format::Exr, Format::Pcx, Format::Fits] {
        let enc = process_bytes(&png, Some(Path::new("a.png")), &[], Some(fmt), None).expect("encode vfx");
        assert_eq!(enc.output_format, fmt);
        let back = process_bytes(&enc.bytes, None, &[], Some(Format::Png), None).expect("decode vfx");
        assert_eq!(back.source_format, fmt);
    }
    let cube = process_bytes(&png, Some(Path::new("a.png")), &[Operation::Grayscale], Some(Format::Cube), None)
        .expect("bake .cube LUT");
    assert!(String::from_utf8_lossy(&cube.bytes).contains("LUT_3D_SIZE 17"));
    let ase = process_bytes(&png, Some(Path::new("a.png")), &[], Some(Format::Ase), None)
        .expect("extract .ase palette");
    assert_eq!(ase.output_format, Format::Ase);
    let gpl = process_bytes(&ase.bytes, None, &[], Some(Format::Gpl), None).expect("ASE -> GPL");
    assert!(String::from_utf8_lossy(&gpl.bytes).contains("GIMP Palette"));
    let ansi = process_bytes(&png, Some(Path::new("a.png")), &[], Some(Format::Ansi), None).expect("ANSI art");
    assert!(String::from_utf8_lossy(&ansi.bytes).contains("\x1b[38;2;"));
    let html = process_bytes(&png, Some(Path::new("a.png")), &[], Some(Format::Html), None).expect("HTML card");
    assert!(String::from_utf8_lossy(&html.bytes).contains("data:image/png;base64,"));

    // 3. Point Cloud PCD -> COLLADA DAE, X3D, VRML WRL, G-Code
    let pcd = b"# .PCD v0.7\nVERSION 0.7\nFIELDS x y z\nSIZE 4 4 4\nTYPE F F F\nCOUNT 1 1 1\nWIDTH 3\nHEIGHT 1\nPOINTS 3\nDATA ascii\n0.0 0.0 0.0\n1.0 0.0 0.0\n0.0 1.0 0.5\n";
    for t in [Format::Dae, Format::X3d, Format::Wrl, Format::Gcode, Format::Xyz] {
        let out = process_bytes(pcd, Some(Path::new("scan.pcd")), &[], Some(t), None).expect("PCD convert");
        assert_eq!(out.output_format, t);
        assert_ne!(out.bytes.len(), 0);
    }

    // 4. Parameterized Recipe Variables (`vars:`)
    let yaml = "name: Themed\nvars:\n  brand: \"#1d4ed8\"\n  outfmt: webp\nrules:\n  - name: Brand\n    when:\n      formats: [png]\n    ops:\n      - op: recolor\n        from: \"#ff0000\"\n        to: \"{{brand}}\"\n    export:\n      format: {{outfmt}}\n";
    let mut overrides = BTreeMap::new();
    overrides.insert("brand".to_owned(), "#16a34a".to_owned());
    let recipe = Recipe::from_yaml_with_vars(yaml, &overrides).expect("parse parameterized recipe");
    assert_eq!(recipe.rules[0].export.format, Some(Format::Webp));
}

#[test]
fn wave4_90_formats_and_macos_automation() {
    use std::path::Path;

    // 1. Extended Pure-Rust Rasters (Farbfeld, PGM, PBM, XBM, XPM, SGI, RAS, CUR, HEIC, JP2, PS)
    let img = image::RgbaImage::from_pixel(16, 16, image::Rgba([225, 29, 72, 255]));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();

    for fmt in [
        Format::Ff,
        Format::Pgm,
        Format::Pbm,
        Format::Xbm,
        Format::Xpm,
        Format::Sgi,
        Format::Ras,
        Format::Cur,
        Format::Heic,
        Format::Jp2,
    ] {
        let encoded = process_bytes(&png, Some(Path::new("a.png")), &[], Some(fmt), None)
            .expect("encode extended raster");
        assert_eq!(encoded.output_format, fmt);
        assert_ne!(encoded.bytes.len(), 0);
        let back = process_bytes(&encoded.bytes, None, &[], Some(Format::Png), None)
            .expect("roundtrip extended raster -> png");
        assert_eq!(back.output_format, Format::Png);
    }

    // 2. PostScript, Apple Plist, Xcode Asset Catalog, GLSL Shader, Data URI
    for fmt in [Format::Ps, Format::Plist, Format::Xcassets, Format::Glsl, Format::DataUri] {
        let out = process_bytes(&png, Some(Path::new("a.png")), &[], Some(fmt), None)
            .expect("encode dev/apple format");
        assert_eq!(out.output_format, fmt);
        assert_ne!(out.bytes.len(), 0);
    }

    // 3. Apple CAF, FLAC, M4A & Standard MIDI Synth -> WAV / SVG / Vue / Svelte
    let midi: Vec<u8> = vec![
        b'M', b'T', b'h', b'd', 0, 0, 0, 6, 0, 0, 0, 1, 0x01, 0xE0,
        b'M', b'T', b'r', b'k', 0, 0, 0, 16,
        0x00, 0x90, 60, 100, 0x60, 0x80, 60, 64,
        0x00, 0x90, 64, 100, 0x60, 0x80, 64, 64,
    ];
    let caf = process_bytes(&midi, Some(Path::new("melody.mid")), &[], Some(Format::Caf), None)
        .expect("MIDI -> Apple CAF");
    assert!(caf.bytes.starts_with(b"caff"));
    let flac = process_bytes(&caf.bytes, None, &[], Some(Format::Flac), None)
        .expect("CAF -> FLAC");
    assert!(flac.bytes.starts_with(b"fLaC"));
    let back_mid = process_bytes(&flac.bytes, None, &[], Some(Format::Midi), None)
        .expect("FLAC -> MIDI");
    assert!(back_mid.bytes.starts_with(b"MThd"));
    let vue_wave = process_bytes(&midi, Some(Path::new("m.mid")), &[], Some(Format::Vue), None)
        .expect("MIDI -> Vue waveform");
    assert!(String::from_utf8_lossy(&vue_wave.bytes).contains("<script setup lang=\"ts\">"));

    // 4. SVG -> Vue, Svelte, HP-GL/2 Plotter, GeoJSON
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect x="4" y="4" width="40" height="40" fill="#2563eb"/></svg>"##;
    let svelte = process_bytes(svg, Some(Path::new("i.svg")), &[], Some(Format::Svelte), None).unwrap();
    assert!(String::from_utf8_lossy(&svelte.bytes).contains("$props()"));
    let hpgl = process_bytes(svg, Some(Path::new("i.svg")), &[], Some(Format::Hpgl), None).unwrap();
    assert!(String::from_utf8_lossy(&hpgl.bytes).starts_with("IN;"));
    let geo = process_bytes(svg, Some(Path::new("i.svg")), &[], Some(Format::Geojson), None).unwrap();
    assert!(String::from_utf8_lossy(&geo.bytes).contains("FeatureCollection"));

    // 5. macOS Automation Generators (LaunchAgent, Quick Action, Raycast, Folder Action, Shortcuts)
    let plist = export2_core::generate_launch_agent_plist("Studio Watch", "/tmp/r.yaml", "/tmp/in", "/tmp/out");
    assert!(plist.contains("WatchPaths"));
    let (info, wflow) = export2_core::generate_quick_action_files("Studio Export", "/tmp/r.yaml");
    assert!(info.contains("NSServices"));
    assert!(wflow.contains("Run Shell Script"));
    let raycast = export2_core::generate_raycast_script("Studio Export", "/tmp/r.yaml", "/tmp/out");
    assert!(raycast.contains("@raycast.schemaVersion 1"));
    let fa = export2_core::generate_folder_action_applescript("Studio", "/tmp/r.yaml", "/tmp/out");
    assert!(fa.contains("adding folder items to"));
}

#[test]
fn tear_bug_hunt_regressions() {
    use std::path::Path;
    // 1. Short 1-frame WAV -> MIDI must never slice-panic when mono.len() < 16
    let mut wav = Vec::with_capacity(46);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&38u32.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&8000u32.to_le_bytes());
    wav.extend_from_slice(&16000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&2u32.to_le_bytes());
    wav.extend_from_slice(&12_000i16.to_le_bytes());
    let mid = process_bytes(&wav, Some(Path::new("tiny.wav")), &[], Some(Format::Midi), None)
        .expect("1-frame WAV -> MIDI");
    assert_eq!(mid.output_format, Format::Midi);
    assert!(mid.bytes.starts_with(b"MThd"));

    // 2. SVG with XML prologue -> SMIL keeps <animate> inside <svg> and sniffs as Format::Smil, then roundtrips back to static SVG
    let svg = br##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><rect width="24" height="24" fill="#e11d48"/></svg>"##;
    let smil = process_bytes(svg, Some(Path::new("mark.svg")), &[], Some(Format::Smil), None)
        .expect("SVG -> SMIL");
    assert_eq!(smil.output_format, Format::Smil);
    let smil_text = String::from_utf8(smil.bytes.clone()).unwrap();
    let svg_pos = smil_text.find("<svg").unwrap();
    let anim_pos = smil_text.find("<animate").unwrap();
    assert!(anim_pos > svg_pos, "SMIL <animate> must be inside <svg>");
    assert_eq!(inspect_bytes(&smil.bytes, None).unwrap().format, Format::Smil);
    let back_svg = process_bytes(&smil.bytes, None, &[], Some(Format::Svg), None)
        .expect("SMIL -> SVG");
    assert_eq!(back_svg.output_format, Format::Svg);

    // 3. GLB -> HPGL & GeoJSON (advertised in MODEL3D_EXPORT_TARGETS)
    let ply = b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
    let glb = process_bytes(ply, Some(Path::new("tri.ply")), &[], Some(Format::Glb), None)
        .expect("PLY -> GLB");
    let hpgl = process_bytes(&glb.bytes, None, &[], Some(Format::Hpgl), None)
        .expect("GLB -> HPGL");
    assert_eq!(hpgl.output_format, Format::Hpgl);
    assert!(String::from_utf8_lossy(&hpgl.bytes).starts_with("IN;"));
    let geo = process_bytes(&glb.bytes, None, &[], Some(Format::Geojson), None)
        .expect("GLB -> GeoJSON");
    assert_eq!(geo.output_format, Format::Geojson);
    assert!(String::from_utf8_lossy(&geo.bytes).contains("FeatureCollection"));

    // 4. W3C Design Tokens -> CSS & GPL preserves real extracted colors
    let tokens = br##"{"$schema":"https://tr.designtokens.org/format/","color":{"brand":{"$type":"color","$value":"#e11d48"}}}"##;
    let tok_info = inspect_bytes(tokens, Some(Path::new("brand.tokens.json"))).unwrap();
    assert_eq!(tok_info.colors, vec!["#e11d48".to_owned()]);
    let css = process_bytes(tokens, Some(Path::new("brand.tokens.json")), &[], Some(Format::Css), None)
        .expect("Tokens -> CSS");
    assert_eq!(css.output_format, Format::Css);
    let css_text = String::from_utf8(css.bytes).unwrap();
    assert!(css_text.contains(":root"));
    assert!(css_text.contains("#e11d48"));

    // 5. Crafted overflow RAS, OOM PCX, and NaN-sample-rate CAF headers never panic
    let mut evil_ras = vec![0u8; 64];
    evil_ras[0..4].copy_from_slice(&0x59A6_6A95u32.to_be_bytes());
    evil_ras[4..8].copy_from_slice(&0x5555_5556u32.to_be_bytes());
    evil_ras[8..12].copy_from_slice(&4u32.to_be_bytes());
    evil_ras[12..16].copy_from_slice(&24u32.to_be_bytes());
    assert!(inspect_bytes(&evil_ras, Some(Path::new("evil.ras"))).is_err());

    let mut evil_pcx = vec![0u8; 140];
    evil_pcx[0] = 0x0A;
    evil_pcx[1] = 5;
    evil_pcx[2] = 1;
    evil_pcx[3] = 8;
    evil_pcx[8..10].copy_from_slice(&u16::MAX.to_le_bytes());
    evil_pcx[10..12].copy_from_slice(&u16::MAX.to_le_bytes());
    evil_pcx[65] = 3;
    evil_pcx[66..68].copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(inspect_bytes(&evil_pcx, Some(Path::new("evil.pcx"))).is_err());

    let mut nan_caf = vec![0u8; 80];
    nan_caf[0..4].copy_from_slice(b"caff");
    nan_caf[4..6].copy_from_slice(&1u16.to_be_bytes());
    nan_caf[8..12].copy_from_slice(b"desc");
    nan_caf[16..20].copy_from_slice(&32u32.to_be_bytes());
    nan_caf[20..28].copy_from_slice(&f64::NAN.to_be_bytes());
    nan_caf[28..32].copy_from_slice(b"lpcm");
    nan_caf[44..48].copy_from_slice(&1u32.to_be_bytes());
    nan_caf[48..52].copy_from_slice(&16u32.to_be_bytes());
    nan_caf[52..56].copy_from_slice(b"data");
    nan_caf[60..64].copy_from_slice(&12u32.to_be_bytes());
    let wav_out = process_bytes(&nan_caf, Some(Path::new("nan.caf")), &[], Some(Format::Wav), None)
        .expect("NaN CAF falls back cleanly to 44100 Hz");
    let sr = u32::from_le_bytes([wav_out.bytes[24], wav_out.bytes[25], wav_out.bytes[26], wav_out.bytes[27]]);
    assert_eq!(sr, 44_100);
}

#[test]
fn tear_round4_parser_regressions() {
    use std::path::Path;
    // Round-4 regressions: OOM PPM, OOM BMP, wrapped ICNS chunk length, wrapped MIDI chunk length, and NaN OBJ
    assert!(inspect_bytes(b"P6\n65536 65536\n255\nABC", Some(Path::new("oom.ppm"))).is_err());
    let mut oom_bmp = vec![0u8; 64];
    oom_bmp[0..2].copy_from_slice(b"BM");
    oom_bmp[2..6].copy_from_slice(&64u32.to_le_bytes());
    oom_bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
    oom_bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
    oom_bmp[18..22].copy_from_slice(&0x1F00_0010i32.to_le_bytes());
    oom_bmp[22..26].copy_from_slice(&16i32.to_le_bytes());
    oom_bmp[28..30].copy_from_slice(&32u16.to_le_bytes());
    assert!(inspect_bytes(&oom_bmp, Some(Path::new("oom.bmp"))).is_err());
    let mut wrap_icns = vec![0u8; 32];
    wrap_icns[0..4].copy_from_slice(b"icns");
    wrap_icns[4..8].copy_from_slice(&32u32.to_be_bytes());
    wrap_icns[8..12].copy_from_slice(b"ic07");
    wrap_icns[12..16].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(inspect_bytes(&wrap_icns, Some(Path::new("wrap.icns"))).is_err());

    let mut wrap_mid = vec![0u8; 40];
    wrap_mid[0..4].copy_from_slice(b"MThd");
    wrap_mid[4..8].copy_from_slice(&6u32.to_be_bytes());
    wrap_mid[10..12].copy_from_slice(&1u16.to_be_bytes());
    wrap_mid[12..14].copy_from_slice(&480u16.to_be_bytes());
    wrap_mid[14..18].copy_from_slice(b"MTrk");
    wrap_mid[18..22].copy_from_slice(&u32::MAX.to_be_bytes());
    let _ = process_bytes(&wrap_mid, Some(Path::new("wrap.mid")), &[], Some(Format::Wav), None);

    let nan_obj = b"v NaN Inf -Inf\nv 1 0 0\nv 0 1 0\nv 0 0 1\nf 1 2 3\n";
    let gltf_out = process_bytes(nan_obj, Some(Path::new("nan.obj")), &[], Some(Format::Gltf), None)
        .expect("OBJ with skipped NaN vertex still converts cleanly");
    let gltf_str = String::from_utf8_lossy(&gltf_out.bytes);
    assert!(!gltf_str.contains("NaN") && !gltf_str.contains("null"));

    // Round-5 regressions: OOM PSD explode & extreme atlas/contact-sheet OOM params never panic
    let mut oom_psd = vec![0u8; 64];
    oom_psd[0..4].copy_from_slice(b"8BPS");
    oom_psd[4..6].copy_from_slice(&1u16.to_be_bytes());
    oom_psd[12..14].copy_from_slice(&4u16.to_be_bytes());
    oom_psd[14..18].copy_from_slice(&30_000u32.to_be_bytes());
    oom_psd[18..22].copy_from_slice(&30_000u32.to_be_bytes());
    oom_psd[22..24].copy_from_slice(&8u16.to_be_bytes());
    oom_psd[24..26].copy_from_slice(&3u16.to_be_bytes());
    assert!(export2_core::explode_bytes(&oom_psd, Some(Path::new("oom.psd"))).is_err());

    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#e11d48"/></svg>"##;
    let png = process_bytes(svg, Some(Path::new("a.svg")), &[], Some(Format::Png), None)
        .unwrap()
        .bytes;
    let item = export2_core::CombineInput { name: "a.png", bytes: &png };
    let atlas = export2_core::pack_atlas_bytes(std::slice::from_ref(&item), Format::Png, 100_000, 100_000)
        .expect("atlas clamps extreme padding cleanly");
    assert!(atlas.1.width <= 16_384 && atlas.1.height <= 16_384);
    let sheet = export2_core::contact_sheet_bytes(&[item], Format::Png, 100_000, 100_000, 100_000, Rgba::rgb(255, 255, 255))
        .expect("contact sheet clamps extreme cell/gap cleanly");
    assert!(sheet.1 <= 16_384 && sheet.2 <= 16_384);
}

#[test]
fn tear_round6_security_regressions() {
    use std::path::Path;

    // 1. Out-of-bounds 3D face indices never panic in HPGL or GeoJSON export
    let oob_obj = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 999 1 2\nf 1 2 3\n";
    let hpgl = process_bytes(oob_obj, Some(Path::new("oob.obj")), &[], Some(Format::Hpgl), None)
        .expect("OOB OBJ -> HPGL");
    assert!(String::from_utf8_lossy(&hpgl.bytes).starts_with("IN;"));
    let geo = process_bytes(oob_obj, Some(Path::new("oob.obj")), &[], Some(Format::Geojson), None)
        .expect("OOB OBJ -> GeoJSON");
    assert!(String::from_utf8_lossy(&geo.bytes).contains("FeatureCollection"));

    // 2. OutputSpec::resolve_output_path blocks `..` and absolute path traversal
    let spec = export2_core::OutputSpec {
        format: Some(Format::Png),
        filename: Some("../../etc/passwd".to_owned()),
        subdir: Some("/abs/../../escape".to_owned()),
        quality: None,
    };
    let root = Path::new("/tmp/export2-safe-root");
    let resolved = spec.resolve_output_path(Path::new("logo.svg"), root, Format::Png);
    assert!(resolved.starts_with(root), "resolved path escaped root: {resolved:?}");
    assert!(!resolved.components().any(|c| matches!(c, std::path::Component::ParentDir)));

    // 3. macOS automation generators safely quote shell & AppleScript metacharacters and strip newlines
    let evil_name = "Test\n$(whoami) \"x\"";
    let evil_path = "/tmp/a'b \"$(id)\" `uname`.yaml";
    let plist = export2_core::generate_launch_agent_plist("!!!", evil_path, "/tmp/in", "/tmp/out");
    assert!(plist.contains("<string>dev.export2.watch.default</string>"));
    assert!(plist.contains("&#x27;") || plist.contains("'\\''"));
    let ray = export2_core::generate_raycast_script(evil_name, evil_path, "/tmp/out");
    assert!(!ray.contains("\n$(whoami)"));
    assert!(ray.contains("'\\''"));
    let fa = export2_core::generate_folder_action_applescript(evil_name, evil_path, "/tmp/out");
    assert!(!fa.contains("\n$(whoami)"));
    assert!(fa.contains("\\\""));

    // 4. Rule::matches_inspection `has_animations` matches SMIL and rejects static WAV audio
    let rule = export2_core::Recipe::from_yaml_str(
        "name: Anim\nrules:\n  - name: OnlyAnim\n    when:\n      has_animations: true\n    export:\n      format: png\n",
    )
    .unwrap();
    let smil_svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><animate attributeName="opacity" values="0;1" dur="1s"/></svg>"#;
    let smil_info = inspect_bytes(smil_svg, None).unwrap();
    assert_eq!(smil_info.format, Format::Smil);
    assert!(rule.matching_rule_for_inspection(Path::new("a.smil.svg"), &smil_info).is_some());

    // 5. 20000x20000 SVG Pixmap decompression bomb clamps safely to <= 16 MP
    let bomb_svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="20000" height="20000"><rect width="10" height="10" fill="#e11d48"/></svg>"##;
    let qoi = process_bytes(bomb_svg, Some(Path::new("bomb.svg")), &[], Some(Format::Qoi), None)
        .expect("20k SVG clamps safely");
    assert!(qoi.after.width.unwrap() * qoi.after.height.unwrap() <= 16_777_216);
}

#[test]
#[expect(clippy::too_many_lines, reason = "end-to-end suite covering 10 subtitle formats, pure-Rust video, and HW presets")]
fn wave5_video_subtitles_and_hw_transcode() {
    use std::path::Path;
    // 1. Subtitles: all 10 formats round-trip + clean/shift/speed/wrap/style + HTML/ASCII/SVG/PNG
    let srt = b"1\n00:00:01,000 --> 00:00:04,500\n[music] <i>Export once and ship every single format across desktop, CLI, and WASM effortlessly.</i>\n\n2\n00:00:03,800 --> 00:00:07,000\nSecond overlapping cue.\n";
    let sub_info = inspect_bytes(srt, Some(Path::new("demo.srt"))).expect("inspect srt");
    assert_eq!(sub_info.format, Format::Srt);
    let sm = sub_info.subtitle.as_ref().expect("subtitle metadata");
    assert_eq!(sm.cue_count, 2);
    assert_eq!(sm.overlapping_cues, 1);
    assert!(sm.has_styling);

    let sub_ops = [
        Operation::SubClean {
            strip_sdh: true,
            fix_overlaps: true,
            strip_formatting: true,
        },
        Operation::SubShift { offset_ms: 500 },
        Operation::SubWrap { max_chars: 42 },
        Operation::SubStyle {
            font: Some("Inter".to_owned()),
            font_size: Some(24),
            color: Some(Rgba::rgb(255, 255, 255)),
            outline_color: Some(Rgba::rgb(12, 12, 16)),
        },
    ];
    for target in [
        Format::Srt,
        Format::Vtt,
        Format::Ass,
        Format::Ssa,
        Format::Sbv,
        Format::Sub,
        Format::Lrc,
        Format::Ttml,
        Format::Scc,
        Format::SubJson,
        Format::Html,
        Format::Ascii,
        Format::Svg,
        Format::Png,
    ] {
        let out = process_bytes(srt, Some(Path::new("demo.srt")), &sub_ops, Some(target), None)
            .unwrap_or_else(|e| panic!("subtitle -> {target} failed: {e}"));
        assert!(!out.bytes.is_empty(), "empty output for subtitle -> {target}");
        if target.is_subtitle() {
            let reinsp = inspect_bytes(&out.bytes, None).unwrap_or_else(|e| {
                panic!(
                    "re-inspect subtitle target {target} failed ({e}): {:?}",
                    String::from_utf8_lossy(&out.bytes)
                )
            });
            assert_eq!(reinsp.format, target);
            let rmeta = reinsp.subtitle.expect("re-inspected subtitle info");
            assert_eq!(rmeta.cue_count, 2);
            if matches!(target, Format::Srt | Format::Vtt | Format::Ass | Format::Ttml | Format::SubJson) {
                assert_eq!(rmeta.overlapping_cues, 0, "overlaps repaired in {target}");
                assert!(rmeta.max_line_chars <= 42, "wrapped <= 42 chars in {target}");
            }
        }
    }

    // 2. Pure-Rust multi-frame Y4M video creation -> inspect -> AVI / MJPEG / MP4 / GIF / APNG / Contact Sheet / HTML / M3U8
    let (w, h, frames) = (64usize, 48usize, 6usize);
    let mut y4m = format!("YUV4MPEG2 W{w} H{h} F12:1 Ip A1:1 C420jpeg\n").into_bytes();
    for f in 0..frames {
        y4m.extend_from_slice(b"FRAME\n");
        let y_val = (40 + f * 30) as u8;
        y4m.extend(std::iter::repeat_n(y_val, w * h));
        y4m.extend(std::iter::repeat_n(128u8, (w / 2) * (h / 2) * 2));
    }
    let vinfo = inspect_bytes(&y4m, Some(Path::new("clip.y4m"))).expect("inspect y4m");
    assert_eq!(vinfo.format, Format::Y4m);
    assert_eq!(vinfo.width, Some(64));
    assert_eq!(vinfo.height, Some(48));
    let vm = vinfo.video.as_ref().expect("video info");
    assert_eq!(vm.frame_count, Some(6));
    assert!((vm.fps.unwrap_or(0.0) - 12.0).abs() < 0.1);

    let video_ops = [
        Operation::VideoBurnSubtitles {
            subtitle_text: "1\n00:00:00,000 --> 00:00:05,000\nEXPORT2\n".to_owned(),
            font_size: Some(1),
            color: None,
        },
        Operation::VideoDeinterlace,
    ];
    for target in [Format::Y4m, Format::Mjpeg, Format::Avi, Format::Gif, Format::Apng, Format::M3u8, Format::Html] {
        let out = process_bytes(&y4m, Some(Path::new("clip.y4m")), &video_ops, Some(target), Some(80))
            .unwrap_or_else(|e| panic!("y4m -> {target} failed: {e}"));
        assert_ne!(out.bytes.len(), 0);
    }

    let sheet = process_bytes(
        &y4m,
        Some(Path::new("clip.y4m")),
        &[Operation::VideoContactSheet { cols: 3, rows: 2 }],
        Some(Format::Png),
        None,
    )
    .expect("video contact sheet");
    assert_eq!(sheet.after.format, Format::Png);
    assert!(sheet.after.width.unwrap_or(0) > 200);

    // 3. Hardware-accelerated native transcode + zero-copy stream remux (MP4 -> MKV -> MP4 faststart)
    let accel = export2_core::probe_video_accel();
    if accel.ffmpeg_available {
        let mp4 = process_bytes(
            &y4m,
            Some(Path::new("clip.y4m")),
            &[Operation::VideoPreset {
                preset: export2_core::VideoPreset::Web720p,
            }],
            Some(Format::Mp4),
            None,
        )
        .expect("y4m -> hw mp4");
        assert_eq!(mp4.after.format, Format::Mp4);
        let mp4_v = mp4.after.video.as_ref().expect("mp4 video info");
        assert_eq!(mp4_v.faststart, Some(true));
        assert_eq!(mp4_v.video_codec.as_deref(), Some("h264"));

        // Zero-copy instant stream remux MP4 -> MKV
        let mkv = process_bytes(
            &mp4.bytes,
            Some(Path::new("clip.mp4")),
            &[Operation::VideoPreset {
                preset: export2_core::VideoPreset::RemuxFast,
            }],
            Some(Format::Mkv),
            None,
        )
        .expect("mp4 -> mkv stream remux");
        assert_eq!(mkv.after.format, Format::Mkv);
        assert!(mkv.applied_ops.iter().any(|s| s.contains("zero-copy stream remux")));
        let mkv_v = mkv.after.video.as_ref().expect("mkv video info");
        assert_eq!(mkv_v.video_codec.as_deref(), Some("h264"));

        // Verify XTwitter, Discord8mb, AppleHevc, GifHq, and ThumbnailSheet presets work end-to-end
        for (preset, target) in [
            (export2_core::VideoPreset::XTwitter, Format::Mp4),
            (export2_core::VideoPreset::Discord8mb, Format::Mp4),
            (export2_core::VideoPreset::AppleHevc, Format::Mov),
            (export2_core::VideoPreset::GifHq, Format::Gif),
            (export2_core::VideoPreset::ThumbnailSheet, Format::Png),
        ] {
            let res = process_bytes(
                &y4m,
                Some(Path::new("clip.y4m")),
                &[Operation::VideoPreset { preset }],
                Some(target),
                None,
            )
            .unwrap_or_else(|e| panic!("preset {preset:?} -> {target} failed: {e}"));
            assert_ne!(res.bytes.len(), 0);
        }

        // Verify WebVTT burn-in onto video (auto-normalized to SRT for FFmpeg subtitles filter)
        let burned = process_bytes(
            &y4m,
            Some(Path::new("clip.y4m")),
            &[Operation::VideoBurnSubtitles {
                subtitle_text: "WEBVTT\n\n00:00:00.000 --> 00:00:05.000\nBurned WebVTT caption\n".to_owned(),
                font_size: None,
                color: None,
            }],
            Some(Format::Mp4),
            None,
        )
        .expect("burn WebVTT subtitles onto MP4");
        assert_eq!(burned.after.format, Format::Mp4);
    }

    // 3b. Adversarial subtitle overflow + tight-overlap (<100ms) + single-quoted TTML regression test
    let tight_srt = b"1\n99999999999999999:00:00,000 --> 99999999999999999:00:01,000\nHuge timestamp\n\n2\n00:00:01,000 --> 00:00:03,000\nFirst\n\n3\n00:00:01,040 --> 00:00:02,000\nTight 40ms overlap\n";
    let cleaned = process_bytes(
        tight_srt,
        Some(Path::new("tight.srt")),
        &[Operation::SubClean {
            strip_sdh: true,
            fix_overlaps: true,
            strip_formatting: true,
        }],
        Some(Format::Srt),
        None,
    )
    .expect("tight overlap + overflow srt cleans cleanly");
    assert_eq!(cleaned.after.subtitle.as_ref().expect("sub").overlapping_cues, 0);

    let ttml_single = b"<tt xmlns='http://www.w3.org/ns/ttml'><body><div><p\n begin='500ms' end='1500ms'>Single-quoted TTML</p></div></body></tt>";
    let ttml_info = inspect_bytes(ttml_single, Some(Path::new("sq.ttml"))).expect("inspect single-quoted ttml");
    assert_eq!(ttml_info.subtitle.as_ref().expect("sub").cue_count, 1);

    // 4. Natural-language compiler for video & subtitle goals
    let nl_vid = export2_core::compile_natural_language_recipe(
        "remux all mkvs to mp4 faststart mute under 8mb",
    );
    assert_eq!(nl_vid.recipe.rules[0].export.format, Some(Format::Mp4));
    assert!(nl_vid.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::VideoMute)));
    assert!(nl_vid.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::VideoFaststart)));

    let nl_sub = export2_core::compile_natural_language_recipe(
        "clean subtitles and wrap to 42 chars to vtt",
    );
    assert_eq!(nl_sub.recipe.rules[0].export.format, Some(Format::Vtt));
    assert!(nl_sub.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::SubClean { .. })));
    assert!(nl_sub.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::SubWrap { max_chars: 42 })));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end verification of streaming I/O, progress, pro filters, soft subs, concat, HLS, split, and PSNR/SSIM diff"
)]
fn wave6_video_pro_suite_streaming_tracks_concat_hls_diff() {
    use std::path::Path;

    // Build synthetic 64x48 10-frame Y4M video
    let (w, h, frames) = (64usize, 48usize, 10usize);
    let mut y4m = format!("YUV4MPEG2 W{w} H{h} F10:1 Ip A1:1 C420jpeg\n").into_bytes();
    for f in 0..frames {
        y4m.extend_from_slice(b"FRAME\n");
        let y_val = (32 + f * 20) as u8;
        y4m.extend(std::iter::repeat_n(y_val, w * h));
        y4m.extend(std::iter::repeat_n(128u8, (w / 2) * (h / 2) * 2));
    }

    // 1. Pure-Rust pro video filter ops (Rotate 90 swaps W/H, Crop, Fade, Cleanup, Boomerang, HDR->SDR)
    let rot_y4m = process_bytes(
        &y4m,
        Some(Path::new("clip.y4m")),
        &[Operation::VideoRotate {
            degrees: 90,
            flip_h: true,
            flip_v: false,
        }],
        Some(Format::Y4m),
        None,
    )
    .expect("pure-Rust video rotate 90");
    assert_eq!(rot_y4m.after.width, Some(48));
    assert_eq!(rot_y4m.after.height, Some(64));

    let boom_y4m = process_bytes(
        &y4m,
        Some(Path::new("clip.y4m")),
        &[
            Operation::VideoCrop {
                x: 4,
                y: 4,
                width: 40,
                height: 32,
            },
            Operation::VideoFade {
                fade_in_secs: 0.2,
                fade_out_secs: 0.2,
                fade_audio: false,
            },
            Operation::VideoCleanup {
                denoise: 1.5,
                sharpen: 0.5,
                stabilize: false,
            },
            Operation::VideoHdrToSdr {
                mode: "hable".to_owned(),
            },
            Operation::VideoReverse { boomerang: true },
        ],
        Some(Format::Y4m),
        None,
    )
    .expect("pure-Rust crop+fade+cleanup+hdr+boomerang");
    assert_eq!(boom_y4m.after.width, Some(40));
    assert_eq!(boom_y4m.after.height, Some(32));
    // 10 frames forward + reversed tail (18 in pure-Rust, 20 in native FFmpeg concat)
    let boom_frames = boom_y4m.after.video.as_ref().and_then(|v| v.frame_count).unwrap_or(0);
    assert!((18..=20).contains(&boom_frames), "expected 18..=20 boomerang frames, got {boom_frames}");

    // 2. Natural-language compiler for pro video intents
    let nl_pro = export2_core::compile_natural_language_recipe(
        "hdr to sdr rotate 90 boomerang 10-bit 2-pass stabilize stereo mp4",
    );
    assert!(nl_pro.recipe.validate().is_ok());
    let nl_ops = &nl_pro.recipe.rules[0].ops;
    assert!(nl_ops.iter().any(|o| matches!(o, Operation::VideoHdrToSdr { .. })));
    assert!(nl_ops.iter().any(|o| matches!(o, Operation::VideoRotate { degrees: 90, .. })));
    assert!(nl_ops.iter().any(|o| matches!(o, Operation::VideoReverse { boomerang: true })));
    assert!(nl_ops.iter().any(|o| matches!(
        o,
        Operation::VideoEncodeOpts {
            ten_bit: true,
            two_pass: true,
            ..
        }
    )));
    assert!(nl_ops.iter().any(|o| matches!(o, Operation::VideoCleanup { stabilize: true, .. })));
    assert!(nl_ops.iter().any(|o| matches!(o, Operation::VideoTracks { downmix_stereo: true, .. })));

    // 3. Native FFmpeg streaming file-to-file I/O, live progress, soft subs, concat, HLS, split, PSNR/SSIM
    if export2_core::probe_video_accel().ffmpeg_available {
        let dir = tempfile::tempdir().expect("tempdir");
        let y4m_path = dir.path().join("src.y4m");
        std::fs::write(&y4m_path, &y4m).expect("write y4m");

        // 3a. Streaming file-to-file transcode with live progress callback + soft subtitle mux
        let mp4_sub = dir.path().join("subbed.mp4");
        let mut progress_events = 0usize;
        let mut on_prog = |_p: export2_core::VideoProgress| {
            progress_events += 1;
        };
        let streamed = export2_core::process_file_with_progress(
            &y4m_path,
            &mp4_sub,
            &[
                Operation::VideoMuxSubtitle {
                    subtitle_text: "1\n00:00:00,000 --> 00:00:00,900\nSoft muxed subtitle\n".to_owned(),
                    language: Some("eng".to_owned()),
                    title: Some("English".to_owned()),
                },
                Operation::VideoFade {
                    fade_in_secs: 0.1,
                    fade_out_secs: 0.1,
                    fade_audio: false,
                },
                Operation::VideoEncodeOpts {
                    pix_fmt: None,
                    ten_bit: false,
                    gop: Some(10),
                    two_pass: false,
                    hwaccel_decode: false,
                    vsync_cfr: true,
                    tune: None,
                    lossless_copy: false,
                },
            ],
            Some(Format::Mp4),
            Some(85),
            Some(&mut on_prog),
        )
        .expect("streaming process_file_with_progress");
        assert!(mp4_sub.exists());
        assert!(streamed.bytes.is_empty(), "streaming fast-path must not buffer full video in RAM");
        assert!(streamed.after.byte_size > 100);
        assert!(progress_events > 0, "expected live ffmpeg progress callbacks");

        // 3b. Extract embedded soft subtitle track back to WebVTT
        let vtt_out = dir.path().join("extracted.vtt");
        export2_core::process_file(&mp4_sub, &vtt_out, &[], Some(Format::Vtt), None)
            .expect("extract embedded subtitle to VTT");
        let vtt_text = std::fs::read_to_string(&vtt_out).expect("read vtt");
        assert!(vtt_text.contains("WEBVTT") && vtt_text.contains("Soft muxed subtitle"));

        // 3c. True 2-pass ABR target-size transcode
        let mp4_2p = dir.path().join("twopass.mp4");
        export2_core::process_file(
            &mp4_sub,
            &mp4_2p,
            &[
                Operation::TargetSize {
                    max_kb: 500,
                    min_quality: 35,
                },
                Operation::VideoEncodeOpts {
                    pix_fmt: None,
                    ten_bit: false,
                    gop: None,
                    two_pass: true,
                    hwaccel_decode: false,
                    vsync_cfr: false,
                    tune: None,
                    lossless_copy: false,
                },
            ],
            Some(Format::Mp4),
            None,
        )
        .expect("2-pass ABR encode");
        assert!(mp4_2p.exists() && std::fs::metadata(&mp4_2p).unwrap().len() > 100);

        // 3d. Multi-clip concat (lossless + xfade transition)
        let concat_copy = dir.path().join("concat_copy.mp4");
        export2_core::concat_videos(&[mp4_sub.clone(), mp4_sub.clone()], &concat_copy, None, 0.3)
            .expect("lossless concat");
        assert!(concat_copy.exists() && std::fs::metadata(&concat_copy).unwrap().len() > 100);

        let concat_xfade = dir.path().join("concat_xfade.mp4");
        export2_core::concat_videos(
            &[mp4_sub.clone(), mp4_sub.clone()],
            &concat_xfade,
            Some("fade"),
            0.25,
        )
        .expect("xfade concat");
        assert!(concat_xfade.exists() && std::fs::metadata(&concat_xfade).unwrap().len() > 100);

        // 3e. Adaptive multi-rendition HLS ladder
        let hls_dir = dir.path().join("hls");
        let hls = export2_core::export_hls_ladder(&concat_copy, &hls_dir, 2)
            .expect("export HLS ladder");
        assert!(hls.master_playlist.exists());
        assert_ne!(hls.renditions.len(), 0);
        assert!(hls.segment_count > 0);
        let master_txt = std::fs::read_to_string(&hls.master_playlist).expect("read master.m3u8");
        assert!(master_txt.contains("#EXT-X-STREAM-INF"));

        // 3f. Lossless segment split
        let split_dir = dir.path().join("splits");
        let chunks = export2_core::split_video_segments(&concat_copy, &split_dir, 1)
            .expect("lossless segment split");
        assert_ne!(chunks.len(), 0);

        // 3g. Objective PSNR / SSIM quality diff
        let metrics = export2_core::measure_video_quality(&mp4_sub, &mp4_2p)
            .expect("measure PSNR/SSIM video quality");
        assert!(metrics.psnr_db.is_some(), "expected PSNR metric");
        assert!(metrics.ssim.is_some(), "expected SSIM metric");
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end verification of headless streaming batch, atomic writes, skip-existing, loudnorm, scenes, sprites VTT, CMAF DASH/HLS, and chunked parallel encoding"
)]
fn wave7_headless_video_streaming_workers_scenes_sprites_cmaf_chunked() {
    // 1. NL compiler for headless loudnorm & silence trim intents
    let nl = export2_core::compile_natural_language_recipe(
        "broadcast loudness -24 lufs and trim silence to mp4",
    );
    assert!(nl.recipe.validate().is_ok());
    let ops = &nl.recipe.rules[0].ops;
    assert!(ops.iter().any(|o| matches!(
        o,
        Operation::VideoLoudnorm { target_lufs, .. } if (*target_lufs - -24.0).abs() < 0.1
    )));
    assert!(ops.iter().any(|o| matches!(o, Operation::VideoTrimSilence { .. })));

    // 2. Native headless suite (gated on host FFmpeg availability)
    if !export2_core::probe_video_accel().ffmpeg_available {
        return;
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let in_dir = dir.path().join("in");
    let out_dir = dir.path().join("out");
    std::fs::create_dir_all(&in_dir).expect("mkdir in");

    // Generate a 2-second 128x96 MP4 with an alternating scene cut + tone audio via ffmpeg
    let clip_path = in_dir.join("sample.mp4");
    let status = std::process::Command::new(export2_core::ffmpeg_bin())
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=128x96:rate=15:duration=2",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=2",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-g",
            "15",
            "-c:a",
            "aac",
            clip_path.to_string_lossy().as_ref(),
        ])
        .status()
        .expect("generate sample mp4");
    assert!(status.success(), "sample mp4 generation failed");

    // 2a. Zero-RAM streaming inspect_file via ffprobe
    let info = export2_core::inspect_file(&clip_path).expect("streaming inspect_file");
    assert_eq!(info.format, Format::Mp4);
    assert_eq!(info.width, Some(128));
    assert_eq!(info.height, Some(96));
    assert!(info.video.as_ref().is_some_and(|v| v.has_audio));

    // 2b. Streaming batch recipe with bounded workers + atomic writes + 2-pass loudnorm + skip-existing resume
    let recipe = Recipe::from_yaml_str(
        "name: HeadlessVideo\nrules:\n  - name: WebLoudnorm\n    when:\n      formats: [mp4]\n    ops:\n      - op: video-loudnorm\n        target_lufs: -14.0\n    export:\n      format: mp4\n",
    )
    .expect("parse recipe");
    let batch_options = export2_core::ProcessOptions {
        allow_exec: false,
        max_jobs: Some(2),
        skip_existing: true,
        atomic_write: true,
        timeout_secs: Some(60),
        video_threads: Some(2),
    };
    let first = export2_core::run_recipe_with_options(
        &recipe,
        &in_dir,
        &out_dir,
        export2_core::ExecutionMode::Apply,
        batch_options,
    )
    .expect("first batch run");
    assert_eq!(first.processed.len(), 1);
    assert!(first.failed.is_empty());
    assert!(out_dir.join("sample.mp4").exists());

    let second = export2_core::run_recipe_with_options(
        &recipe,
        &in_dir,
        &out_dir,
        export2_core::ExecutionMode::Apply,
        batch_options,
    )
    .expect("second resumable batch run");
    assert_eq!(second.processed.len(), 1);
    assert!(
        second.processed[0]
            .applied_ops
            .iter()
            .any(|s| s.contains("skipped")),
        "expected skip_existing on second batch run"
    );

    // 2c. Scene detection + hero thumbnail
    let scenes_dir = dir.path().join("scenes");
    let scenes = export2_core::detect_video_scenes(&clip_path, &scenes_dir, 0.2, 8)
        .expect("detect scenes");
    assert!(
        scenes
            .hero_thumbnail
            .as_ref()
            .is_some_and(|p| p.exists()),
        "expected hero_thumbnail.jpg"
    );

    // 2d. Hover-scrub sprites.jpg + thumbs.vtt
    let sprites_dir = dir.path().join("sprites");
    let sprites = export2_core::export_video_sprites_vtt(&clip_path, &sprites_dir, 0.5, 4, 96)
        .expect("export sprites VTT");
    assert!(sprites.sprite_image.exists());
    let vtt_txt = std::fs::read_to_string(&sprites.vtt_file).expect("read thumbs.vtt");
    assert!(vtt_txt.starts_with("WEBVTT"));
    assert!(vtt_txt.contains("sprites.jpg#xywh="));

    // 2e. Single-package CMAF fMP4 (MPEG-DASH manifest.mpd + CMAF HLS master.m3u8)
    let cmaf_dir = dir.path().join("cmaf");
    let cmaf = export2_core::export_cmaf_dash_hls(&clip_path, &cmaf_dir, 1)
        .expect("export CMAF DASH+HLS");
    assert!(cmaf.dash_manifest.exists());
    assert_ne!(cmaf.segment_count, 0);

    // 2f. Parallel GOP-chunked transcode
    let chunked_out = dir.path().join("chunked.mp4");
    let chunked = export2_core::transcode_video_chunked(
        &clip_path,
        &chunked_out,
        1,
        2,
        &[Operation::VideoFaststart],
        Some(80),
    )
    .expect("chunked parallel transcode");
    assert!(chunked.output.exists());
    assert!(chunked.chunk_count >= 1);
}

#[test]
#[expect(clippy::too_many_lines, reason = "end-to-end Wave 8 photo, RAW, EXIF, and CMYK print prep test")]
fn wave8_photo_raw_exif_and_cmyk_print_prep() {
    use std::path::Path;
    assert_eq!(Format::all().len(), 280);

    // 1. Create a colorful 48x32 PNG fixture
    let mut img = image::RgbaImage::new(48, 32);
    for (x, y, px) in img.enumerate_pixels_mut() {
        *px = image::Rgba([
            (x * 5).min(255) as u8,
            (y * 7).min(255) as u8,
            ((x + y) * 3).min(255) as u8,
            255,
        ]);
    }
    let mut png_bytes = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .expect("encode png");

    // 2. AVIF and JPEG XL encode + sniff + decode round-trips
    for (target, name) in [(Format::Avif, "out.avif"), (Format::Jxl, "out.jxl")] {
        let encoded = process_bytes(
            &png_bytes,
            Some(Path::new("src.png")),
            &[],
            Some(target),
            Some(85),
        )
        .unwrap_or_else(|e| panic!("png -> {target} failed: {e}"));
        assert_eq!(Format::sniff_bytes(&encoded.bytes), Some(target));
        let back = process_bytes(
            &encoded.bytes,
            Some(Path::new(name)),
            &[],
            Some(Format::Png),
            None,
        )
        .unwrap_or_else(|e| panic!("{target} -> png failed: {e}"));
        assert_eq!(back.after.width, Some(48));
        assert_eq!(back.after.height, Some(32));
    }

    // 3. Adobe DNG encode + copyright tag + inspect EXIF + RAW develop -> PNG
    let dng = process_bytes(
        &png_bytes,
        Some(Path::new("src.png")),
        &[Operation::CopyrightTag {
            artist: Some("Studio Lens".to_owned()),
            copyright: Some("Copyright 2026 Studio".to_owned()),
        }],
        Some(Format::Dng),
        None,
    )
    .expect("encode dng");
    assert_eq!(Format::sniff_bytes(&dng.bytes), Some(Format::Dng));
    let dng_info = inspect_bytes(&dng.bytes, None).expect("inspect dng");
    let dng_photo = dng_info.photo.as_ref().expect("dng photo info");
    assert_eq!(dng_photo.artist.as_deref(), Some("Studio Lens"));
    assert_eq!(dng_photo.copyright.as_deref(), Some("Copyright 2026 Studio"));

    let developed = process_bytes(
        &dng.bytes,
        Some(Path::new("raw.dng")),
        &[Operation::RawDevelop {
            exposure_ev: 0.5,
            temperature: 0.2,
            tint: 0.0,
            highlights: -0.25,
            shadows: 0.3,
            vibrance: 0.2,
        }],
        Some(Format::Png),
        None,
    )
    .expect("raw-develop dng -> png");
    assert_eq!(developed.after.width, Some(48));
    assert_eq!(developed.after.height, Some(32));
    assert_ne!(developed.bytes, png_bytes);

    // 4. JPEG CopyrightTag -> EXIF + XMP inspect round-trip
    let tagged_jpg = process_bytes(
        &png_bytes,
        Some(Path::new("src.png")),
        &[Operation::CopyrightTag {
            artist: Some("Alex Photo".to_owned()),
            copyright: Some("All Rights Reserved 2026".to_owned()),
        }],
        Some(Format::Jpeg),
        Some(90),
    )
    .expect("tagged jpeg");
    let jpg_info = inspect_bytes(&tagged_jpg.bytes, None).expect("inspect tagged jpeg");
    let jpg_photo = jpg_info.photo.as_ref().expect("jpeg photo info");
    assert_eq!(jpg_photo.artist.as_deref(), Some("Alex Photo"));
    assert_eq!(jpg_photo.copyright.as_deref(), Some("All Rights Reserved 2026"));
    assert!(jpg_photo.has_xmp);

    // 5. PrintPrep -> 4-channel CMYK TIFF round-trip & /DeviceCMYK PDF with /TrimBox + /BleedBox
    let print_ops = [Operation::PrintPrep {
        dpi: 300,
        bleed_mm: 2.0,
        crop_marks: true,
        cmyk_softproof: true,
        ink_limit_pct: 300,
    }];
    let cmyk_tiff = process_bytes(
        &png_bytes,
        Some(Path::new("src.png")),
        &print_ops,
        Some(Format::Tiff),
        None,
    )
    .expect("print-prep -> cmyk tiff");
    assert_eq!(Format::sniff_bytes(&cmyk_tiff.bytes), Some(Format::Tiff));
    let tiff_info = inspect_bytes(&cmyk_tiff.bytes, None).expect("inspect cmyk tiff");
    assert_eq!(
        tiff_info.photo.as_ref().and_then(|p| p.color_space.as_deref()),
        Some("CMYK")
    );
    assert!(tiff_info.width.unwrap_or(0) > 48);
    assert!(tiff_info.height.unwrap_or(0) > 32);

    let cmyk_pdf = process_bytes(
        &png_bytes,
        Some(Path::new("src.png")),
        &print_ops,
        Some(Format::Pdf),
        None,
    )
    .expect("print-prep -> cmyk pdf");
    let pdf_str = String::from_utf8_lossy(&cmyk_pdf.bytes);
    assert!(pdf_str.contains("/DeviceCMYK"), "expected /DeviceCMYK in PDF");
    assert!(pdf_str.contains("/BleedBox"), "expected /BleedBox in PDF");
    assert!(pdf_str.contains("/TrimBox"), "expected /TrimBox in PDF");
}

#[test]
fn wave9_documents_pdf_ooxml_epub_markdown_rtf() {
    use std::path::Path;

    let md = b"# Export2 Field Guide\n\nPure Rust documents and publishing.\n\n- Zero unsafe\n- Full WASM\n\n---\n\n## Chapter Two\n\nMulti-page PDF, DOCX, PPTX, EPUB 3.0, and RTF.\n";
    let md_info = inspect_bytes(md, Some(Path::new("guide.md"))).expect("inspect markdown");
    assert_eq!(md_info.format, Format::Markdown);
    let doc = md_info.document.as_ref().expect("document info");
    assert_eq!(doc.page_count, 2);
    assert_eq!(doc.title.as_deref(), Some("Export2 Field Guide"));

    // Cross-convert Markdown -> DOCX, PPTX, EPUB, RTF, PDF, HTML, SVG, PNG
    for target in [
        Format::Docx,
        Format::Pptx,
        Format::Epub,
        Format::Rtf,
        Format::Pdf,
        Format::Html,
        Format::Svg,
        Format::Png,
    ] {
        let out = process_bytes(md, Some(Path::new("guide.md")), &[], Some(target), None)
            .unwrap_or_else(|e| panic!("markdown -> {target} failed: {e}"));
        assert_ne!(out.bytes.len(), 0);
        if target.is_document() {
            let reinsp = inspect_bytes(&out.bytes, None)
                .unwrap_or_else(|e| panic!("re-inspect {target} failed: {e}"));
            assert_eq!(reinsp.format, target);
            let rd = reinsp.document.expect("re-inspected doc info");
            assert!(rd.page_count >= 1);
            assert!(rd.word_count >= 5, "word_count too low for {target}: {}", rd.word_count);
        }
    }

    // Page slicing + watermark + metadata strip -> PDF
    let sliced = process_bytes(
        md,
        Some(Path::new("guide.md")),
        &[
            Operation::DocPageRange {
                start: 1,
                end: Some(1),
            },
            Operation::DocWatermark {
                text: "CONFIDENTIAL".to_owned(),
                opacity: 0.25,
                angle_deg: 35.0,
                color: None,
            },
            Operation::DocStripMetadata,
        ],
        Some(Format::Pdf),
        None,
    )
    .expect("slice + watermark pdf");
    let sliced_info = inspect_bytes(&sliced.bytes, None).expect("inspect sliced pdf");
    assert_eq!(sliced_info.document.as_ref().expect("doc").page_count, 1);
    assert!(sliced_info.document.as_ref().expect("doc").author.is_none());
    let pdf_txt = String::from_utf8_lossy(&sliced.bytes);
    assert!(pdf_txt.contains("CONFIDENTIAL"));

    // Merge two PDFs -> combined multi-page PDF
    let merged = export2_core::merge_pdfs(&[&sliced.bytes, &sliced.bytes]).expect("merge pdfs");
    let merged_info = inspect_bytes(&merged, None).expect("inspect merged pdf");
    assert_eq!(merged_info.document.as_ref().expect("doc").page_count, 2);

    // Mixed-format merge_documents_to_pdf (Markdown + RTF -> unified multi-page PDF)
    let rtf = br"{\rtf1\ansi{\info{\title Release Notes}{\author Studio Team}}{\b Release Notes}\par Pure-Rust publishing.\par}";
    let mixed_merged = export2_core::merge_documents_to_pdf(&[
        (md, Some(Path::new("guide.md"))),
        (rtf, Some(Path::new("notes.rtf"))),
    ])
    .expect("merge mixed docs");
    let mixed_info = inspect_bytes(&mixed_merged, None).expect("inspect mixed merged pdf");
    assert!(mixed_info.document.as_ref().expect("doc").page_count >= 3);

    // Non-destructive DocStripMetadata on DOCX preserves title while removing author
    let docx_with_meta = process_bytes(rtf, Some(Path::new("notes.rtf")), &[], Some(Format::Docx), None)
        .expect("rtf -> docx");
    let docx_stripped = process_bytes(
        &docx_with_meta.bytes,
        Some(Path::new("notes.docx")),
        &[Operation::DocStripMetadata],
        Some(Format::Docx),
        None,
    )
    .expect("strip docx meta");
    let stripped_doc = docx_stripped.after.document.as_ref().expect("docx doc info");
    assert_eq!(stripped_doc.title.as_deref(), Some("Release Notes"));
    assert!(stripped_doc.author.is_none());

    // Explode PPTX -> ZIP with content.md + slide_01.md + slide_02.md
    let pptx = process_bytes(md, Some(Path::new("deck.md")), &[], Some(Format::Pptx), None)
        .expect("md -> pptx");
    let exploded = export2_core::explode_bytes(&pptx.bytes, Some(Path::new("deck.pptx")))
        .expect("explode pptx");
    assert_eq!(exploded.source_format, Format::Pptx);
    assert!(exploded.receipt.file_count >= 3);
}

#[test]
fn delimited_data_preserves_explicit_empty_records() {
    use std::path::Path;

    let csv = b",\r\nname,value\r\nfirst,1\r\n,\r\n\r\n   \r\nsecond,2\r\n\"\",\"\"";
    let tsv = b"\t\nname\tvalue\nfirst\t1\n\t\n\n   \nsecond\t2\n\"\"\t\"\"";
    for (filename, input) in [("data.csv", csv.as_slice()), ("data.tsv", tsv.as_slice())] {
        let path = Path::new(filename);
        let output = process_bytes(input, Some(path), &[], Some(Format::JsonData), None)
            .expect("convert delimited records to JSON");
        let rows: Value = serde_json::from_slice(&output.bytes).expect("decode JSON records");
        assert_eq!(
            rows,
            json!([
                {"name": "first", "value": 1},
                {"name": null, "value": null},
                {"name": "second", "value": 2},
                {"name": null, "value": null},
            ]),
            "{filename}"
        );

        let page = process_bytes(
            input,
            Some(path),
            &[
                Operation::DataSelectColumns {
                    columns: vec!["value".to_string()],
                },
                Operation::DataLimit {
                    offset: 1,
                    limit: 1,
                },
            ],
            Some(Format::JsonData),
            None,
        )
        .expect("convert the selected page to JSON");
        let rows: Value = serde_json::from_slice(&page.bytes).expect("decode JSON page");
        assert_eq!(rows, json!([{"value": null}]), "{filename}");
    }
}

#[test]
fn delimited_data_round_trips_single_empty_fields() {
    use std::path::Path;

    let input = b"\"\"\nvalue\nfirst\n\"\"\n\nlast\n\"\"";
    for (filename, format) in [("data.csv", Format::Csv), ("data.tsv", Format::Tsv)] {
        let path = Path::new(filename);
        let output = process_bytes(input, Some(path), &[], Some(format), None)
            .expect("round-trip delimited records");
        assert_eq!(
            output.bytes.as_slice(),
            b"value\nfirst\n\"\"\nlast\n\"\"\n",
            "{filename}"
        );
        let data = inspect_bytes(&output.bytes, Some(path))
            .expect("inspect delimited output")
            .data
            .expect("data inspection");
        assert_eq!(data.row_count, 4, "{filename}");
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end Wave 10 data, spreadsheets, PII, SQL, TOML order, and multi-sheet merge test"
)]
fn wave10_data_spreadsheets_xlsx_csv_jsonl_yaml_toml_xml_sql() {
    use std::path::Path;
    let csv = b"id,name,email,phone,revenue,region\n\
1,Alice,alice@acme.io,+1-555-234-5678,4200,US\n\
2,Bob,bob@beta.dev,+1-555-876-5432,1850,EU\n\
2,Bob,bob@beta.dev,+1-555-876-5432,1850,EU\n\
3,Cara,cara@gamma.org,+1-555-345-6789,9100,US\n";

    // 1. Inspect CSV schema & PII detection
    let info = inspect_bytes(csv, Some(Path::new("sales.csv"))).expect("inspect csv");
    assert_eq!(info.format, Format::Csv);
    let data = info.data.as_ref().expect("data info");
    assert_eq!(data.row_count, 4);
    assert_eq!(data.column_count, 6);
    assert!(data.pii_columns.iter().any(|c| c == "email"));
    assert!(data.pii_columns.iter().any(|c| c == "phone"));

    // 2. Cross-convert across all 9 data formats + Markdown/HTML/PDF/SVG/PNG
    for target in [
        Format::Tsv,
        Format::Xlsx,
        Format::JsonData,
        Format::Jsonl,
        Format::Yaml,
        Format::Toml,
        Format::XmlData,
        Format::Sql,
        Format::Markdown,
        Format::Html,
        Format::Pdf,
        Format::Svg,
        Format::Png,
    ] {
        let out = process_bytes(csv, Some(Path::new("sales.csv")), &[], Some(target), None)
            .unwrap_or_else(|e| panic!("csv -> {target} failed: {e}"));
        assert_ne!(out.bytes.len(), 0);
        if target.is_data() {
            let hint_name = format!("out.{}", target.extension());
            let reinsp = inspect_bytes(&out.bytes, Some(Path::new(&hint_name)))
                .unwrap_or_else(|e| panic!("re-inspect {target} failed: {e}"));
            assert_eq!(reinsp.format, target);
            let rd = reinsp.data.expect("re-inspected data info");
            assert_eq!(rd.row_count, 4, "row count mismatch for {target}");
            assert_eq!(rd.column_count, 6, "col count mismatch for {target}");
        }
    }

    // 3. Dedupe + Filter + Sort + Select + MaskPii -> XLSX
    let processed = process_bytes(
        csv,
        Some(Path::new("sales.csv")),
        &[
            Operation::DataDedupe { columns: None },
            Operation::DataFilter {
                column: "revenue".to_owned(),
                cmp: "gte".to_owned(),
                value: "2000".to_owned(),
            },
            Operation::DataSort {
                column: "revenue".to_owned(),
                descending: true,
            },
            Operation::DataMaskPii { columns: None },
            Operation::DataSelectColumns {
                columns: vec!["name".to_owned(), "email".to_owned(), "revenue".to_owned()],
            },
        ],
        Some(Format::Xlsx),
        None,
    )
    .expect("query + mask -> xlsx");
    let after_data = processed.after.data.as_ref().expect("xlsx data info");
    assert_eq!(after_data.row_count, 2);
    assert_eq!(after_data.column_count, 3);
    assert_eq!(after_data.pii_columns.len(), 0);
    assert_eq!(after_data.preview_rows[0][0], "Cara");
    assert!(after_data.preview_rows[0][1].contains("***@"));

    // 4. Data-aware check_bytes auto-fixes PII + row limit
    let policy = export2_core::AssetPolicy {
        max_width: Some(64),
        max_rows: Some(2),
        forbid_pii: true,
        ..Default::default()
    };
    let fixed = export2_core::check_bytes("sales.csv", csv, &policy, true).expect("check csv");
    assert!(fixed.fixed);
    assert_eq!(fixed.violations.len(), 0);

    // 5. Explode XLSX -> ZIP with sheets/sheet1.csv + schema.json + table.md
    let exploded =
        export2_core::explode_bytes(&processed.bytes, Some(Path::new("sales.xlsx")))
            .expect("explode xlsx");
    assert_eq!(exploded.source_format, Format::Xlsx);
    assert!(exploded.receipt.file_count >= 3);

    // 6. Wave 10 polish: PII false-positive resistance, TOML column order, multi-tuple SQL, and N-to-1 merge_data_to_xlsx
    let benign_csv = b"description,ship_date,hotel,zip_code,user_ip\nWidget,2026-06-01,Grand,94107,203.0.113.5\n";
    let benign_info = inspect_bytes(benign_csv, Some(Path::new("benign.csv"))).expect("inspect benign csv");
    let benign_pii = &benign_info.data.as_ref().expect("data").pii_columns;
    assert_eq!(benign_pii, &vec!["user_ip".to_owned()]);

    let toml_out = process_bytes(benign_csv, Some(Path::new("benign.csv")), &[], Some(Format::Toml), None)
        .expect("csv -> toml");
    let toml_info = inspect_bytes(&toml_out.bytes, Some(Path::new("benign.toml"))).expect("inspect toml");
    let toml_cols: Vec<&str> = toml_info
        .data
        .as_ref()
        .expect("toml data")
        .columns
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(toml_cols, vec!["description", "ship_date", "hotel", "zip_code", "user_ip"]);

    let multi_sql = b"-- Seed events\nINSERT INTO events (id, title, score) VALUES\n  (1, 'Alpha', 10),\n  (2, 'Beta', 20),\n  (3, 'Gamma', 30);\n";
    let sql_info = inspect_bytes(multi_sql, Some(Path::new("events.sql"))).expect("inspect multi-tuple sql");
    assert_eq!(sql_info.format, Format::Sql);
    assert_eq!(sql_info.data.as_ref().expect("sql data").row_count, 3);

    let merged_xlsx = export2_core::merge_data_to_xlsx(&[
        (csv, Some(Path::new("sales.csv"))),
        (benign_csv, Some(Path::new("shipments.csv"))),
    ])
    .expect("merge_data_to_xlsx");
    let merged_info = inspect_bytes(&merged_xlsx, Some(Path::new("merged.xlsx"))).expect("inspect merged xlsx");
    let merged_data = merged_info.data.as_ref().expect("merged xlsx data");
    assert_eq!(merged_data.sheet_names.len(), 2);
    let merged_exploded = export2_core::explode_bytes(&merged_xlsx, Some(Path::new("merged.xlsx")))
        .expect("explode merged xlsx");
    let sheet_csvs = merged_exploded
        .receipt
        .files
        .iter()
        .filter(|f| {
            f.path.contains("/sheets/")
                && Path::new(&f.path)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"))
        })
        .count();
    assert_eq!(sheet_csvs, 2);
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end Wave 11 localization, configs, calendar, contacts, merge, and policy audit test"
)]
fn wave11_localization_configs_calendar_contacts() {
    use std::path::Path;

    let xcstrings = br#"{
  "sourceLanguage": "en",
  "version": "1.0",
  "strings": {
    "welcome.user": {
      "comment": "Greeting banner",
      "localizations": {
        "en": { "stringUnit": { "state": "translated", "value": "Hello, %@!" } },
        "fr": { "stringUnit": { "state": "translated", "value": "Bonjour, %@ !" } },
        "es": { "stringUnit": { "state": "new", "value": "" } }
      }
    },
    "export.summary": {
      "comment": "Export badge",
      "localizations": {
        "en": { "stringUnit": { "state": "translated", "value": "Exported %lld files to %@" } },
        "fr": { "stringUnit": { "state": "translated", "value": "%lld fichiers" } },
        "es": { "stringUnit": { "state": "translated", "value": "%lld archivos a %@" } }
      }
    },
    "action.close": {
      "localizations": {
        "en": { "stringUnit": { "state": "translated", "value": "Close" } },
        "fr": { "stringUnit": { "state": "translated", "value": "Fermer" } },
        "es": { "stringUnit": { "state": "translated", "value": "Cerrar" } }
      }
    }
  }
}"#;

    // 1. Inspect Xcode String Catalog: locales, missing translations, placeholder mismatches
    let info = inspect_bytes(xcstrings, Some(Path::new("app.xcstrings"))).expect("inspect xcstrings");
    assert_eq!(info.format, Format::Xcstrings);
    let loc = info.localization.as_ref().expect("localization info");
    assert_eq!(loc.entry_count, 3);
    assert_eq!(loc.missing_translations, 1);
    assert_eq!(loc.placeholder_mismatches, vec!["export.summary".to_owned()]);

    // 2. Cross-convert across all 11 localization/config/calendar/contact formats + CSV/XLSX/MD/HTML/PDF/PNG
    for target in [
        Format::Xcstrings,
        Format::AppleStrings,
        Format::AndroidXml,
        Format::Arb,
        Format::Po,
        Format::Xliff,
        Format::Properties,
        Format::Ini,
        Format::Dotenv,
        Format::Ics,
        Format::Vcf,
        Format::Csv,
        Format::Xlsx,
        Format::Markdown,
        Format::Html,
        Format::Pdf,
        Format::Png,
    ] {
        let out = process_bytes(
            xcstrings,
            Some(Path::new("app.xcstrings")),
            &[
                Operation::LocFillMissing { fallback: None },
                Operation::LocNormalizePlaceholders {
                    style: "printf".to_owned(),
                },
                Operation::LocSortKeys { descending: false },
            ],
            Some(target),
            None,
        )
        .unwrap_or_else(|e| panic!("xcstrings -> {target} failed: {e}"));
        assert_ne!(out.bytes.len(), 0);
        if target.is_localization() {
            let hint_name = format!("out.{}", target.extension());
            let reinsp = inspect_bytes(&out.bytes, Some(Path::new(&hint_name)))
                .unwrap_or_else(|e| panic!("re-inspect {target} failed: {e}"));
            assert_eq!(reinsp.format, target);
            assert_eq!(
                reinsp.localization.as_ref().expect("loc").entry_count,
                3,
                "entry count mismatch for {target}"
            );
        }
    }

    // 3. Translator CSV -> Android XML & XCSTRINGS round-trip
    let csv_sheet = b"key,en,fr,comment\ngreeting,Hello {name},Bonjour {name},Welcome banner\ncta.save,Save,Enregistrer,Button\n";
    let from_csv = process_bytes(
        csv_sheet,
        Some(Path::new("translations.csv")),
        &[Operation::LocSortKeys { descending: false }],
        Some(Format::Xcstrings),
        None,
    )
    .expect("csv -> xcstrings");
    let from_csv_loc = from_csv.after.localization.as_ref().expect("xcstrings loc");
    assert_eq!(from_csv_loc.entry_count, 2);
    assert!(from_csv_loc.locales.iter().any(|l| l == "fr"));

    // 4. .env secret detection (zero false positives on benign keys) + LocRedactSecrets + check_bytes auto-fix
    let env_bytes = b"# Production config\nAPP_REGION=us-west-2\nLOG_LEVEL=info\nTOKEN_TTL_SECS=3600\nSTRIPE_SECRET_KEY=sk_live_abc123456\nDATABASE_URL=postgres://admin:pass123@db.internal:5432/app\n";
    let env_info = inspect_bytes(env_bytes, Some(Path::new(".env"))).expect("inspect .env");
    assert_eq!(env_info.format, Format::Dotenv);
    let env_loc = env_info.localization.as_ref().expect("env loc");
    assert_eq!(env_loc.entry_count, 5);
    assert_eq!(
        env_loc.secret_keys,
        vec!["STRIPE_SECRET_KEY".to_owned(), "DATABASE_URL".to_owned()]
    );

    let policy = export2_core::AssetPolicy {
        max_width: Some(64),
        forbid_missing_translations: true,
        forbid_secrets: true,
        ..Default::default()
    };
    let fixed_env = export2_core::check_bytes(".env", env_bytes, &policy, true).expect("check .env");
    assert!(fixed_env.fixed);
    assert_eq!(fixed_env.violations.len(), 0);

    let fixed_xc =
        export2_core::check_bytes("app.xcstrings", xcstrings, &policy, true).expect("check xcstrings");
    assert!(fixed_xc.fixed);
    assert_eq!(fixed_xc.violations.len(), 0);

    // 5. Multi-locale merge_localizations (en.arb + fr.arb + es.strings -> unified 3-locale xcstrings)
    let en_arb = br#"{"@@locale":"en","hello":"Hello","bye":"Goodbye"}"#;
    let fr_arb = br#"{"@@locale":"fr","hello":"Bonjour","bye":"Au revoir"}"#;
    let es_strings = br#""hello" = "Hola"; "bye" = "Adios";"#;
    let merged = export2_core::merge_localizations(
        &[
            (en_arb, Some(Path::new("en.arb"))),
            (fr_arb, Some(Path::new("fr.arb"))),
            (es_strings, Some(Path::new("es.strings"))),
        ],
        Format::Xcstrings,
    )
    .expect("merge_localizations");
    let merged_info = inspect_bytes(&merged, Some(Path::new("merged.xcstrings"))).expect("inspect merged");
    let merged_loc = merged_info.localization.as_ref().expect("merged loc");
    assert_eq!(merged_loc.entry_count, 2);
    assert_eq!(merged_loc.locales.len(), 3);
    assert_eq!(merged_loc.missing_translations, 0);

    // 6. ICS calendar & VCF contacts inspect + CSV export
    let ics = b"BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:launch-1\r\nDTSTART:20260601T140000Z\r\nDTEND:20260601T150000Z\r\nSUMMARY:Export2 Launch\r\nLOCATION:Studio HQ\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let ics_info = inspect_bytes(ics, None).expect("sniff + inspect ics");
    assert_eq!(ics_info.format, Format::Ics);
    assert_eq!(ics_info.localization.as_ref().expect("ics").entry_count, 1);

    let vcf = b"BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Ada Lovelace\r\nEMAIL:ada@example.org\r\nTEL:+1-555-0100\r\nORG:Analytical Engine\r\nEND:VCARD\r\n";
    let vcf_info = inspect_bytes(vcf, None).expect("sniff + inspect vcf");
    assert_eq!(vcf_info.format, Format::Vcf);
    assert_eq!(vcf_info.localization.as_ref().expect("vcf").entry_count, 1);

    // 7. Explode multi-locale xcstrings -> per-locale files + catalog.csv + audit.json + SHA-256 receipt
    let exploded = export2_core::explode_bytes(&merged, Some(Path::new("merged.xcstrings")))
        .expect("explode xcstrings");
    assert_eq!(exploded.source_format, Format::Xcstrings);
    assert!(exploded.receipt.file_count >= 12);

    // 8. NL compiler for localization & secret redaction
    let nl = export2_core::compile_natural_language_recipe(
        "redact secrets fill missing sort keys normalize placeholders to android-xml",
    );
    assert_eq!(nl.recipe.rules[0].export.format, Some(Format::AndroidXml));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::LocRedactSecrets)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::LocFillMissing { .. })));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::LocSortKeys { .. })));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::LocNormalizePlaceholders { .. })));

    // 9. Wave 11 polish: Unicode \UXXXX/\uXXXX, plurals round-trip, ARB @key.placeholders, PO plurals+fuzzy, ICS RRULE/TZID, VCF multi-email/tel
    let apple_uni = br#""cafe" = "Caf\U00e9 \U2014 Open";"#;
    let apple_out = process_bytes(apple_uni, Some(Path::new("fr.strings")), &[], Some(Format::Arb), None)
        .expect("apple unicode -> arb");
    assert!(String::from_utf8_lossy(&apple_out.bytes).contains("Café"));

    let props_uni = br"greeting=Caf\u00E9 \u4E2D\u6587";
    let props_out = process_bytes(props_uni, Some(Path::new("app.properties")), &[], Some(Format::JsonData), None)
        .expect("properties unicode -> json");
    let props_txt = String::from_utf8_lossy(&props_out.bytes);
    assert!(props_txt.contains("Café") && props_txt.contains("中文"));

    let plural_xc = br#"{
  "sourceLanguage": "en",
  "version": "1.0",
  "strings": {
    "files_exported": {
      "localizations": {
        "en": {
          "variations": {
            "plural": {
              "one": { "stringUnit": { "state": "translated", "value": "%lld file" } },
              "other": { "stringUnit": { "state": "translated", "value": "%lld files" } }
            }
          }
        },
        "fr": {
          "variations": {
            "plural": {
              "one": { "stringUnit": { "state": "translated", "value": "%lld fichier" } },
              "other": { "stringUnit": { "state": "translated", "value": "%lld fichiers" } }
            }
          }
        }
      }
    }
  }
}"#;
    let android_plurals = process_bytes(plural_xc, Some(Path::new("p.xcstrings")), &[], Some(Format::AndroidXml), None)
        .expect("xcstrings plurals -> android xml");
    let android_str = String::from_utf8_lossy(&android_plurals.bytes);
    assert!(android_str.contains("<plurals name=\"files_exported\">"));
    assert!(android_str.contains("quantity=\"one\""));
    assert!(android_str.contains("quantity=\"other\""));
    let back_xc = process_bytes(&android_plurals.bytes, Some(Path::new("strings.xml")), &[], Some(Format::Xcstrings), None)
        .expect("android plurals -> xcstrings");
    assert!(String::from_utf8_lossy(&back_xc.bytes).contains("\"variations\""));

    let po_plural = b"#, fuzzy\nmsgid \"%d item\"\nmsgid_plural \"%d items\"\nmsgstr[0] \"%d article\"\nmsgstr[1] \"%d articles\"\n";
    let po_info = inspect_bytes(po_plural, Some(Path::new("fr.po"))).expect("inspect po plural");
    assert_eq!(po_info.localization.as_ref().expect("po").entry_count, 2);

    let arb_src = br#""welcome" = "Hi {user}, you have {count} alerts";"#;
    let arb_out = process_bytes(arb_src, Some(Path::new("en.strings")), &[], Some(Format::Arb), None)
        .expect("strings -> arb placeholders");
    let arb_str = String::from_utf8_lossy(&arb_out.bytes);
    assert!(arb_str.contains("\"@welcome\"") && arb_str.contains("\"placeholders\"") && arb_str.contains("\"user\""));

    let rrule_ics = b"BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:sync-1\r\nDTSTART;TZID=America/New_York:20260601T093000\r\nDTEND;TZID=America/New_York:20260601T100000\r\nRRULE:FREQ=WEEKLY;BYDAY=MO\r\nSUMMARY:Weekly Sync\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let ics_rt = process_bytes(rrule_ics, Some(Path::new("s.ics")), &[], Some(Format::Ics), None)
        .expect("ics rrule/tzid round-trip");
    let ics_str = String::from_utf8_lossy(&ics_rt.bytes);
    assert!(ics_str.contains("TZID=America/New_York"));
    assert!(ics_str.contains("RRULE:FREQ=WEEKLY;BYDAY=MO"));

    let multi_vcf = b"BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Grace Hopper\r\nEMAIL:grace@navy.mil\r\nEMAIL:grace@compiler.org\r\nTEL:+1-555-0101\r\nTEL:+1-555-0202\r\nEND:VCARD\r\n";
    let vcf_rt = process_bytes(multi_vcf, Some(Path::new("g.vcf")), &[], Some(Format::Vcf), None)
        .expect("vcf multi-email/tel round-trip");
    let vcf_str = String::from_utf8_lossy(&vcf_rt.bytes);
    assert!(vcf_str.contains("grace@navy.mil") && vcf_str.contains("grace@compiler.org"));
    assert!(vcf_str.contains("+1-555-0101") && vcf_str.contains("+1-555-0202"));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end Wave 12 geospatial, GIS, GPS track, cartography, merge, explode, audit, and NL test"
)]
fn wave12_geospatial_gis_gps_tracks_and_cartography() {
    use std::path::Path;

    let geojson = br#"{
  "type": "FeatureCollection",
  "name": "SF Bay Trail",
  "features": [
    {
      "type": "Feature",
      "properties": { "name": "Presidio Loop", "category": "park" },
      "geometry": {
        "type": "Polygon",
        "coordinates": [[
          [-122.478212345678, 37.801234567891],
          [-122.456112345678, 37.804834567891],
          [-122.452412345678, 37.789534567891],
          [-122.476512345678, 37.787934567891],
          [-122.478212345678, 37.801234567891]
        ]]
      }
    },
    {
      "type": "Feature",
      "properties": { "name": "Embarcadero Bikeway", "category": "trail" },
      "geometry": {
        "type": "LineString",
        "coordinates": [
          [-122.4771, 37.8085, 8.0],
          [-122.4642, 37.8069, 6.5],
          [-122.4488, 37.8058, 5.2],
          [-122.4325, 37.8062, 4.0],
          [-122.4162, 37.8074, 3.8],
          [-122.3936, 37.7955, 3.1]
        ]
      }
    },
    {
      "type": "Feature",
      "properties": { "name": "Ferry Building", "category": "waypoint" },
      "geometry": { "type": "Point", "coordinates": [-122.3935, 37.7956, 4.2] }
    }
  ]
}"#;

    // 1. Inspect GeoJSON geodesy & schema
    let info = inspect_bytes(geojson, Some(Path::new("bay-trail.geojson"))).expect("inspect geojson");
    assert_eq!(info.format, Format::Geojson);
    assert_eq!(info.kind, export2_core::MediaKind::Geo);
    let geo = info.geo.as_ref().expect("geo info");
    assert_eq!(geo.feature_count, 3);
    assert_eq!(geo.vertex_count, 12);
    assert!(geo.has_elevation);
    assert!(geo.total_length_km > 5.0);
    assert!(geo.total_area_km2 > 1.0);
    assert!(geo.max_precision_decimals > 6);

    // 2. Cross-convert across all 9 geospatial formats + SVG/PNG/HTML/Markdown/CSV/XLSX/PDF
    for target in [
        Format::Geojson,
        Format::GeojsonSeq,
        Format::Kml,
        Format::Kmz,
        Format::Gpx,
        Format::Topojson,
        Format::Wkt,
        Format::Polyline,
        Format::Shp,
        Format::Svg,
        Format::Png,
        Format::Html,
        Format::Markdown,
        Format::Csv,
        Format::Xlsx,
        Format::Pdf,
    ] {
        let out = process_bytes(
            geojson,
            Some(Path::new("bay-trail.geojson")),
            &[],
            Some(target),
            None,
        )
        .unwrap_or_else(|e| panic!("geojson -> {target} failed: {e}"));
        assert_eq!(out.output_format, target);
        assert_ne!(out.bytes.len(), 0);
        if target.is_geo() {
            let hint_name = format!("out.{}", target.extension());
            let reinsp = inspect_bytes(&out.bytes, Some(Path::new(&hint_name)))
                .unwrap_or_else(|e| panic!("re-inspect {target} failed: {e}"));
            assert_eq!(reinsp.format, target);
            assert!(reinsp.geo.as_ref().expect("geo").feature_count >= 1);
            if target != Format::Polyline {
                assert_eq!(Format::sniff_bytes(&out.bytes), Some(target));
            }
        }
    }

    // 3. Spatial ops: Rewind + Simplify + RoundPrecision + ClipBbox + Filter + StripProperties
    let dense_line = br#"{
  "type": "FeatureCollection",
  "features": [{
    "type": "Feature",
    "properties": { "name": "Dense Track", "secret_tag": "drop-me" },
    "geometry": {
      "type": "LineString",
      "coordinates": [
        [-122.450000123456, 37.800000123456],
        [-122.445000123456, 37.800010123456],
        [-122.440000123456, 37.800005123456],
        [-122.435000123456, 37.800015123456],
        [-122.430000123456, 37.800000123456]
      ]
    }
  }]
}"#;
    let simplified = process_bytes(
        dense_line,
        Some(Path::new("dense.geojson")),
        &[
            Operation::GeoSimplify { tolerance_m: 50.0 },
            Operation::GeoRoundPrecision { decimals: 5 },
            Operation::GeoStripProperties {
                keep_keys: Some(vec!["name".to_owned()]),
            },
        ],
        Some(Format::Geojson),
        None,
    )
    .expect("simplify + round + strip");
    let simp_geo = simplified.after.geo.as_ref().expect("simp geo");
    assert_eq!(simp_geo.vertex_count, 2);
    assert!(simp_geo.max_precision_decimals <= 5);
    assert!(!String::from_utf8_lossy(&simplified.bytes).contains("secret_tag"));

    // 4. Policy audit & auto-fix: invalid coords + unclosed polygon ring + excess decimals
    let bad_poly = br#"{
  "type": "FeatureCollection",
  "features": [{
    "type": "Feature",
    "properties": { "name": "Open Ring" },
    "geometry": {
      "type": "Polygon",
      "coordinates": [[
        [-122.47123456789, 37.80123456789],
        [-122.45123456789, 37.80123456789],
        [-122.45123456789, 37.78123456789]
      ]]
    }
  }]
}"#;
    let policy = export2_core::AssetPolicy {
        forbid_invalid_coords: true,
        max_coord_decimals: Some(5),
        max_width: Some(64),
        ..export2_core::AssetPolicy::default()
    };
    let checked = export2_core::check_bytes("bad.geojson", bad_poly, &policy, true)
        .expect("check bad geojson");
    assert!(checked.fixed);
    assert!(checked.violations.is_empty(), "remaining: {:?}", checked.violations);

    // 5. Bidirectional Tabular CSV (lat/lon) -> GeoJSON & Multi-layer merge_geo (GeoJSON + GPX -> KMZ / SVG)
    let latlon_csv = b"name,lat,lon,elevation_m,category\nSummit,37.8271,-122.4995,280.5,peak\nTrailhead,37.8324,-122.4796,62.0,start\n";
    let from_csv = process_bytes(
        latlon_csv,
        Some(Path::new("peaks.csv")),
        &[],
        Some(Format::Gpx),
        None,
    )
    .expect("csv -> gpx");
    assert_eq!(from_csv.output_format, Format::Gpx);
    assert_eq!(from_csv.after.geo.as_ref().expect("gpx geo").feature_count, 2);

    let merged_kmz = export2_core::merge_geo(
        &[
            (geojson, Some(Path::new("bay.geojson"))),
            (&from_csv.bytes, Some(Path::new("peaks.gpx"))),
        ],
        Format::Kmz,
    )
    .expect("merge geojson + gpx -> kmz");
    assert_eq!(Format::sniff_bytes(&merged_kmz), Some(Format::Kmz));
    let merged_info = inspect_bytes(&merged_kmz, Some(Path::new("merged.kmz"))).expect("inspect merged kmz");
    assert_eq!(merged_info.geo.as_ref().expect("merged geo").feature_count, 5);

    // 6. Explode GeoJSON -> layers/*.geojson + features.csv + map.svg + manifest.json + SHA-256 receipt
    let exploded = export2_core::explode_bytes(geojson, Some(Path::new("bay-trail.geojson")))
        .expect("explode geojson");
    assert_eq!(exploded.source_format, Format::Geojson);
    assert!(exploded.receipt.file_count >= 6);
    assert!(exploded.receipt.files.iter().any(|f| f.path.ends_with("map.svg")));
    assert!(exploded.receipt.files.iter().any(|f| f.path.ends_with("features.csv")));

    // 7. NL compiler for geospatial pipelines
    let nl = export2_core::compile_natural_language_recipe(
        "rewind and simplify 20m round coordinates 5 decimals to topojson",
    );
    assert_eq!(nl.recipe.rules[0].export.format, Some(Format::Topojson));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::GeoRewind)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::GeoSimplify { .. })));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::GeoRoundPrecision { decimals: 5 })));

    // 8. Wave 12 Polish: Sutherland-Hodgman exact polygon bbox clipping
    let diamond = br#"{
  "type": "FeatureCollection",
  "features": [{
    "type": "Feature",
    "properties": { "name": "Diamond" },
    "geometry": {
      "type": "Polygon",
      "coordinates": [[
        [0.0, 1.0], [1.0, 0.0], [2.0, 1.0], [1.0, 2.0], [0.0, 1.0]
      ]]
    }
  }]
}"#;
    let clipped = process_bytes(
        diamond,
        Some(Path::new("diamond.geojson")),
        &[Operation::GeoClipBbox {
            min_lon: 0.5,
            min_lat: 0.5,
            max_lon: 1.5,
            max_lat: 1.5,
        }],
        Some(Format::Geojson),
        None,
    )
    .expect("sutherland-hodgman polygon clip");
    let before_area = clipped.before.geo.as_ref().expect("before").total_area_km2;
    let after_geo = clipped.after.geo.as_ref().expect("after");
    assert_eq!(after_geo.feature_count, 1);
    assert!(after_geo.total_area_km2 > 0.0 && after_geo.total_area_km2 < before_area);
    let cb = after_geo.bbox.expect("clipped bbox");
    assert!(cb[0] >= 0.5 - 1e-6 && cb[1] >= 0.5 - 1e-6 && cb[2] <= 1.5 + 1e-6 && cb[3] <= 1.5 + 1e-6);

    // 9. Wave 12 Polish: 3D Z Shapefile elevation preservation & MultiPolygon SHP round-trip
    let track_3d = br#"{
  "type": "FeatureCollection",
  "features": [{
    "type": "Feature",
    "properties": { "name": "Summit Track" },
    "geometry": {
      "type": "LineString",
      "coordinates": [[-122.50, 37.82, 120.5], [-122.49, 37.83, 285.0], [-122.48, 37.84, 190.0]]
    }
  }]
}"#;
    let shp_3d = process_bytes(track_3d, Some(Path::new("t.geojson")), &[], Some(Format::Shp), None)
        .expect("3d geojson -> shpz");
    // ShapeType in header bytes 32..36 should be 13 (PolyLineZ)
    assert_eq!(i32::from_le_bytes([shp_3d.bytes[32], shp_3d.bytes[33], shp_3d.bytes[34], shp_3d.bytes[35]]), 13);
    let shp_info = inspect_bytes(&shp_3d.bytes, Some(Path::new("t.shp"))).expect("inspect shpz");
    let shp_geo = shp_info.geo.as_ref().expect("shpz geo");
    assert!(shp_geo.has_elevation);
    assert_eq!(shp_geo.min_elevation_m, Some(120.5));
    assert_eq!(shp_geo.max_elevation_m, Some(285.0));

    let multi_island = br#"{
  "type": "FeatureCollection",
  "features": [{
    "type": "Feature",
    "properties": { "name": "Twin Islands" },
    "geometry": {
      "type": "MultiPolygon",
      "coordinates": [
        [[[0.0,0.0],[1.0,0.0],[1.0,1.0],[0.0,1.0],[0.0,0.0]]],
        [[[3.0,3.0],[4.0,3.0],[4.0,4.0],[3.0,4.0],[3.0,3.0]]]
      ]
    }
  }]
}"#;
    let shp_mp = process_bytes(multi_island, Some(Path::new("m.geojson")), &[], Some(Format::Shp), None)
        .expect("multipolygon -> shp");
    let mp_info = inspect_bytes(&shp_mp.bytes, Some(Path::new("m.shp"))).expect("inspect mp shp");
    assert!(mp_info.geo.as_ref().expect("mp geo").geometry_types.iter().any(|g| g == "MultiPolygon"));

    // 10. Wave 12 Polish: KML <gx:Track>, DEFLATE-compressed KMZ, and SVG scale bar + elevation profile sparkline
    let gx_kml = br#"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2" xmlns:gx="http://www.google.com/kml/ext/2.2">
<Document><name>Headlands</name>
  <Placemark><name>Ridge Flight</name>
    <gx:Track>
      <when>2026-06-15T08:00:00Z</when>
      <gx:coord>-122.518 37.812 120.5</gx:coord>
      <gx:coord>-122.502 37.824 245.0</gx:coord>
      <gx:coord>-122.484 37.831 180.2</gx:coord>
    </gx:Track>
  </Placemark>
</Document></kml>"#;
    let gx_info = inspect_bytes(gx_kml, Some(Path::new("flight.kml"))).expect("inspect gx:Track kml");
    let gx_geo = gx_info.geo.as_ref().expect("gx geo");
    assert_eq!(gx_geo.feature_count, 1);
    assert!(gx_geo.has_elevation);
    assert_eq!(gx_geo.max_elevation_m, Some(245.0));

    let kmz_deflated = process_bytes(geojson, Some(Path::new("bay.geojson")), &[], Some(Format::Kmz), None)
        .expect("geojson -> deflated kmz");
    // ZIP local header compression method at bytes 8..10 should be 8 (DEFLATE)
    assert_eq!(u16::from_le_bytes([kmz_deflated.bytes[8], kmz_deflated.bytes[9]]), 8);
    let kml_raw = process_bytes(geojson, Some(Path::new("bay.geojson")), &[], Some(Format::Kml), None)
        .expect("geojson -> kml");
    assert!(kmz_deflated.bytes.len() < kml_raw.bytes.len());

    let map_svg = process_bytes(gx_kml, Some(Path::new("flight.kml")), &[], Some(Format::Svg), None)
        .expect("gx:Track -> svg map");
    let svg_str = String::from_utf8_lossy(&map_svg.bytes);
    assert!(svg_str.contains("id=\"scale-bar\""));
    assert!(svg_str.contains("id=\"elevation-profile\""));
}

#[test]
#[expect(
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "end-to-end Wave 13 scientific, bioinformatics, genomics, and molecular structure integration test"
)]
fn wave13_scientific_bio_genomics_and_molecular_structures() {
    use export2_core::{AssetPolicy, check_bytes, compile_natural_language_recipe, explode_bytes};
    use std::path::Path;

    let fasta = b">egfp_cds Enhanced GFP exon\nATGGTGAGCAAGGGCGAGGAGCTGTTCACC\n>spacer_1 Cas9 target\nGGAATCCCTTCTGCAGCACCTGGTTTTAGA\n";
    let fastq = b"@READ_1 lane=1\nATGGTGAGCAAGGGCGAGGAGCTGTTNNNN\n+\nIIIIIIIIIIIIIIIIIIIIIIIIII####\n@READ_2 lane=1\nGGAATCCCTTCTGCAGCACCTGGTTTTAGA\n+\n!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!\n";
    let gbk = b"LOCUS       SYN_GENE              30 bp    DNA     linear   UNA 01-JAN-2026\nDEFINITION  Synthetic coding locus.\nFEATURES             Location/Qualifiers\n     CDS             1..30\n                     /gene=\"egfp\"\nORIGIN\n        1 atggtgagca agggcgagga gctgttcacc\n//\n";
    let biovcf = b"##fileformat=VCFv4.2\n#CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\nchr1\t1042\trs12345\tA\tG\t65.0\tPASS\tDP=42\nchr1\t2099\trs67890\tCT\tC\t12.0\tLowQual\tDP=5\n";
    let pdb = b"HEADER    MINI PEPTIDE\nATOM      1  N   ALA A   1       1.000   2.000   3.000  1.00 12.00           N\nATOM      2  CA  ALA A   1       2.458   2.000   3.000  1.00 11.50           C\nATOM      3  N   GLY A   2       3.900   2.000   3.000  1.00 10.80           N\nATOM      4  CA  GLY A   2       5.350   2.000   3.000  1.00 10.40           C\nATOM      5  N   CYS A   3       6.800   2.000   3.000  1.00 11.00           N\nATOM      6  SG  CYS A   3       8.200   3.200   3.000  1.00 15.20           S\nHETATM    7  O   HOH A 101      10.000   5.000   5.000  1.00 28.00           O\nEND\n";

    // 1. Inspect FASTA and verify DNA GC% + sequence cross-conversions
    let fa_info = inspect_bytes(fasta, Some(Path::new("gene.fasta"))).expect("inspect fasta");
    assert_eq!(fa_info.format, Format::Fasta);
    assert_eq!(fa_info.kind, export2_core::MediaKind::Bio);
    let fa_bio = fa_info.bio.as_ref().expect("bio info");
    assert_eq!(fa_bio.record_count, 2);
    assert_eq!(fa_bio.total_bp_or_aa, 60);
    assert_eq!(fa_bio.molecule_type, "dna");
    assert!(fa_bio.gc_content_pct.expect("gc%") > 50.0);

    for &target in &[
        Format::Fasta,
        Format::Fastq,
        Format::Genbank,
        Format::Gff3,
        Format::Bed,
        Format::BioVcf,
        Format::Svg,
        Format::Png,
        Format::Csv,
        Format::Xlsx,
        Format::Html,
        Format::Markdown,
    ] {
        let out = process_bytes(fasta, Some(Path::new("gene.fasta")), &[], Some(target), None)
            .expect("fasta convert");
        assert!(!out.bytes.is_empty(), "empty output for {target}");
    }

    // 2. IUPAC reverse-complement involution, DNA->RNA transcription, and NCBI Table 1 translation
    let rc1 = process_bytes(
        fasta,
        Some(Path::new("gene.fasta")),
        &[Operation::BioReverseComplement],
        Some(Format::Fasta),
        None,
    )
    .expect("revcomp 1");
    let rc2 = process_bytes(
        &rc1.bytes,
        Some(Path::new("gene.fasta")),
        &[Operation::BioReverseComplement],
        Some(Format::Fasta),
        None,
    )
    .expect("revcomp 2");
    assert_eq!(
        String::from_utf8_lossy(&rc2.bytes),
        String::from_utf8_lossy(fasta)
    );

    let rna = process_bytes(
        fasta,
        Some(Path::new("gene.fasta")),
        &[Operation::BioTranscribe { to_rna: true }],
        Some(Format::Fasta),
        None,
    )
    .expect("transcribe rna");
    assert_eq!(rna.after.bio.as_ref().expect("rna bio").molecule_type, "rna");
    assert!(String::from_utf8_lossy(&rna.bytes).contains("AUGGUG"));

    let prot = process_bytes(
        fasta,
        Some(Path::new("gene.fasta")),
        &[Operation::BioTranslate { frame: 1 }],
        Some(Format::Fasta),
        None,
    )
    .expect("translate protein");
    assert!(String::from_utf8_lossy(&prot.bytes).contains("MVSKGEELFT"));
    assert_eq!(
        prot.after.bio.as_ref().expect("prot bio").molecule_type,
        "protein"
    );

    // 3. FASTQ Phred+33 quality trimming, filtering & policy auto-fix
    let fq_trimmed = process_bytes(
        fastq,
        Some(Path::new("reads.fastq")),
        &[
            Operation::BioTrimQuality { min_phred: 20 },
            Operation::BioFilterQuality { min_qual: 25.0 },
        ],
        Some(Format::Fastq),
        None,
    )
    .expect("trim + filter fastq");
    let fq_bio = fq_trimmed.after.bio.as_ref().expect("fq bio");
    assert_eq!(fq_bio.record_count, 1);
    assert_eq!(fq_bio.total_bp_or_aa, 26);
    assert!(fq_bio.mean_phred_quality.expect("q") >= 35.0);

    let policy = AssetPolicy {
        min_bio_quality: Some(25),
        ..Default::default()
    };
    let checked_fq = check_bytes("reads.fastq", fastq, &policy, true).expect("check fastq");
    assert!(checked_fq.fixed);
    assert_eq!(checked_fq.violations.len(), 0);

    // 4. GenBank FEATURES -> GFF3/BED & .vcf disambiguation (BioVCF vs vCard)
    let gbk_gff = process_bytes(gbk, Some(Path::new("syn.gbk")), &[], Some(Format::Gff3), None)
        .expect("gbk -> gff3");
    assert!(String::from_utf8_lossy(&gbk_gff.bytes).contains("Name=egfp"));

    let vcf_bio_info = inspect_bytes(biovcf, Some(Path::new("variants.vcf"))).expect("biovcf sniff");
    assert_eq!(vcf_bio_info.format, Format::BioVcf);
    assert_eq!(vcf_bio_info.bio.as_ref().expect("vcf bio").record_count, 2);

    let vcard = b"BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Ada Lovelace\r\nEMAIL:ada@example.com\r\nEND:VCARD\r\n";
    let vcard_info = inspect_bytes(vcard, Some(Path::new("contact.vcf"))).expect("vcard sniff");
    assert_eq!(vcard_info.format, Format::Vcf);

    // 5. PDB 3D structure: strip water/HETATM, center centroid to (0,0,0), mmCIF/SDF/FASTA/OBJ/STL/SVG
    let pdb_info = inspect_bytes(pdb, Some(Path::new("mini.pdb"))).expect("inspect pdb");
    let pdb_bio = pdb_info.bio.as_ref().expect("pdb bio");
    assert_eq!(pdb_bio.atom_count, 7);
    assert!(pdb_bio.has_water_or_hetatm);
    assert!(pdb_bio.molecular_formula.is_some());

    let pdb_policy = AssetPolicy {
        forbid_water_hetatm: true,
        ..Default::default()
    };
    let checked_pdb = check_bytes("mini.pdb", pdb, &pdb_policy, true).expect("check pdb");
    assert!(checked_pdb.fixed);
    assert_eq!(checked_pdb.violations.len(), 0);

    let cleaned_mmcif = process_bytes(
        pdb,
        Some(Path::new("mini.pdb")),
        &[Operation::BioStripHetatm, Operation::BioCenterMolecule],
        Some(Format::Mmcif),
        None,
    )
    .expect("pdb -> mmcif");
    assert_eq!(cleaned_mmcif.after.bio.as_ref().expect("cif bio").atom_count, 6);
    assert!(!cleaned_mmcif.after.bio.as_ref().expect("cif bio").has_water_or_hetatm);

    let sdf = process_bytes(
        &cleaned_mmcif.bytes,
        Some(Path::new("mini.cif")),
        &[],
        Some(Format::Sdf),
        None,
    )
    .expect("mmcif -> sdf");
    assert!(String::from_utf8_lossy(&sdf.bytes).contains("V2000"));
    assert_eq!(sdf.after.bio.as_ref().expect("sdf bio").atom_count, 6);

    let pdb_fasta = process_bytes(pdb, Some(Path::new("mini.pdb")), &[], Some(Format::Fasta), None)
        .expect("pdb -> fasta");
    assert!(String::from_utf8_lossy(&pdb_fasta.bytes).contains("AGC"));

    let pdb_obj = process_bytes(pdb, Some(Path::new("mini.pdb")), &[], Some(Format::Obj), None)
        .expect("pdb -> obj");
    assert!(String::from_utf8_lossy(&pdb_obj.bytes).contains("\nv "));

    let pdb_stl = process_bytes(pdb, Some(Path::new("mini.pdb")), &[], Some(Format::Stl), None)
        .expect("pdb -> stl");
    assert!(pdb_stl.bytes.len() > 84);

    let pdb_svg = process_bytes(pdb, Some(Path::new("mini.pdb")), &[], Some(Format::Svg), None)
        .expect("pdb -> svg");
    let pdb_svg_str = String::from_utf8_lossy(&pdb_svg.bytes);
    assert!(pdb_svg_str.contains("id=\"bio-atoms\""));
    assert!(pdb_svg_str.contains("id=\"bio-scale-bar\""));

    // 6. merge_bio (sequences + structures) & explode_bio & NL compiler
    let merged_fa = export2_core::merge_bio(
        &[
            (fasta, Some(Path::new("a.fasta"))),
            (gbk, Some(Path::new("b.gbk"))),
        ],
        Format::Fasta,
    )
    .expect("merge_bio fasta");
    let merged_fa_info = inspect_bytes(&merged_fa, Some(Path::new("m.fasta"))).expect("inspect merged fasta");
    assert_eq!(merged_fa_info.bio.as_ref().expect("m bio").record_count, 3);

    let merged_pdb = export2_core::merge_bio(
        &[
            (pdb, Some(Path::new("a.pdb"))),
            (pdb, Some(Path::new("b.pdb"))),
        ],
        Format::Pdb,
    )
    .expect("merge_bio pdb");
    let merged_pdb_info = inspect_bytes(&merged_pdb, Some(Path::new("m.pdb"))).expect("inspect merged pdb");
    assert_eq!(merged_pdb_info.bio.as_ref().expect("mpdb").atom_count, 14);
    assert!(merged_pdb_info.bio.as_ref().expect("mpdb").chains.len() >= 2);

    let exploded = explode_bytes(fasta, Some(Path::new("gene.fasta"))).expect("explode fasta");
    assert!(exploded.receipt.file_count >= 4); // 2 seqs + summary.json + overview.svg

    let nl = compile_natural_language_recipe("reverse complement and translate dna to fasta");
    assert_eq!(nl.recipe.rules[0].export.format, Some(Format::Fasta));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::BioReverseComplement)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::BioTranslate { .. })));

    // 7. Wave 13 Polish: 6-frame BioFindOrfs, DNA Tm, Caffeine SDF Euler ring count + bond prisms, PDB Ramachandran phi/psi inset
    assert!(fa_bio.melting_temp_c.is_some());
    let orf_dna = b">dual_orf\nATGGTGAGCAAGGGCGAGGAGCTGTTCACCTAA\n";
    let orfs = process_bytes(
        orf_dna,
        Some(Path::new("dual.fasta")),
        &[Operation::BioFindOrfs { min_aa: 8 }],
        Some(Format::Fasta),
        None,
    )
    .expect("bio-find-orfs");
    let orf_text = String::from_utf8_lossy(&orfs.bytes);
    assert!(orf_text.contains("frame=+1"));
    assert!(orf_text.contains("MVSKGEELFT"));

    let caffeine_sdf = b"Caffeine\n  Export2 3D\n\n 14 15  0  0  0  0  0  0  0  0999 V2000\n   -1.3180    0.5430    0.0000 N   0  0  0  0  0  0  0  0  0  0  0  0\n   -0.0560    1.1320    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n    1.0450    0.2640    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n    0.8560   -1.1020    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n   -0.4120   -1.6820    0.0000 N   0  0  0  0  0  0  0  0  0  0  0  0\n   -1.5080   -0.8440    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n    2.3920    0.5340    0.0000 N   0  0  0  0  0  0  0  0  0  0  0  0\n    2.9780   -0.6740    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n    2.0660   -1.6920    0.0000 N   0  0  0  0  0  0  0  0  0  0  0  0\n    0.1020    2.3600    0.0000 O   0  0  0  0  0  0  0  0  0  0  0  0\n   -2.6480   -1.3040    0.0000 O   0  0  0  0  0  0  0  0  0  0  0  0\n   -2.4660    1.4480    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n   -0.6020   -3.1360    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n    3.0840    1.8160    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0\n  1  2  1  0  0  0  0\n  2  3  1  0  0  0  0\n  3  4  2  0  0  0  0\n  4  5  1  0  0  0  0\n  5  6  1  0  0  0  0\n  6  1  1  0  0  0  0\n  3  7  1  0  0  0  0\n  7  8  1  0  0  0  0\n  8  9  2  0  0  0  0\n  9  4  1  0  0  0  0\n  2 10  2  0  0  0  0\n  6 11  2  0  0  0  0\n  1 12  1  0  0  0  0\n  5 13  1  0  0  0  0\n  7 14  1  0  0  0  0\nM  END\n$$$$\n";
    let caf_info = inspect_bytes(caffeine_sdf, Some(Path::new("caffeine.sdf"))).expect("inspect caffeine sdf");
    let caf_bio = caf_info.bio.as_ref().expect("caf bio");
    assert_eq!(caf_bio.ring_count, Some(2));
    assert_eq!(caf_bio.bond_count, 15);
    let caf_obj = process_bytes(caffeine_sdf, Some(Path::new("caffeine.sdf")), &[], Some(Format::Obj), None)
        .expect("caffeine -> obj");
    let caf_obj_str = String::from_utf8_lossy(&caf_obj.bytes);
    // 14 atoms * 6 verts + 15 bonds * 12 prism verts = 264 vertices
    assert!(caf_obj_str.lines().filter(|l| l.starts_with("v ")).count() >= 260);

    let backbone_pdb = b"HEADER    BACKBONE TRI-PEPTIDE\nATOM      1  N   ALA A   1       0.000   0.000   0.000  1.00 10.00           N\nATOM      2  CA  ALA A   1       1.458   0.000   0.000  1.00 10.00           C\nATOM      3  C   ALA A   1       2.009   1.420   0.000  1.00 10.00           C\nATOM      4  N   GLY A   2       3.328   1.540   0.000  1.00 10.00           N\nATOM      5  CA  GLY A   2       3.960   2.852   0.000  1.00 10.00           C\nATOM      6  C   GLY A   2       5.475   2.760   0.200  1.00 10.00           C\nATOM      7  N   CYS A   3       6.040   3.960   0.500  1.00 10.00           N\nATOM      8  CA  CYS A   3       7.492   4.060   0.800  1.00 10.00           C\nATOM      9  C   CYS A   3       8.200   5.300   1.200  1.00 10.00           C\nEND\n";
    let bb_info = inspect_bytes(backbone_pdb, Some(Path::new("bb.pdb"))).expect("inspect backbone pdb");
    assert!(bb_info.bio.as_ref().expect("bb bio").secondary_structure_summary.is_some());
    let bb_svg = process_bytes(backbone_pdb, Some(Path::new("bb.pdb")), &[], Some(Format::Svg), None)
        .expect("backbone pdb -> svg");
    assert!(String::from_utf8_lossy(&bb_svg.bytes).contains("id=\"bio-ramachandran\""));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end Wave 14 2D CAD, PCB & CAM test covering all 9 formats, 9 ops, DRC, 3D extrusion, merge, and explode"
)]
fn wave14_cad_pcb_cam_dxf_gcode_hpgl_gerber_excellon_kicad_step_iges_dst() {
    use std::path::Path;

    let dxf = b"0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n\
0\nLWPOLYLINE\n8\nOutline\n90\n4\n70\n1\n10\n10\n20\n10\n10\n90\n20\n10\n10\n90\n20\n55\n10\n10\n20\n55\n\
0\nCIRCLE\n8\nHoles\n10\n20\n20\n20\n40\n2.5\n\
0\nCIRCLE\n8\nHoles\n10\n80\n20\n45\n40\n2.5\n\
0\nLINE\n8\nSlot\n10\n30\n20\n32.5\n11\n70\n21\n32.5\n\
0\nTEXT\n8\nNotes\n10\n20\n20\n50\n40\n2.5\n1\nBRACKET REV A\n\
0\nENDSEC\n0\nEOF\n";

    // 1. Inspect DXF
    let info = inspect_bytes(dxf, Some(Path::new("bracket.dxf"))).expect("inspect dxf");
    assert_eq!(info.format, Format::Dxf);
    assert_eq!(info.kind, export2_core::MediaKind::Cad);
    let cad = info.cad.as_ref().expect("cad info");
    assert_eq!(cad.entity_count, 5);
    assert_eq!(cad.layer_count, 4);
    assert!((cad.width_mm - 80.0).abs() < 0.1);
    assert!((cad.height_mm - 45.0).abs() < 0.1);
    assert!(cad.cut_length_mm > 250.0);

    // 2. Cross-convert DXF across all 9 CAD/PCB/CAM formats + re-inspect each!
    for target in [
        Format::Dxf,
        Format::Gcode,
        Format::Hpgl,
        Format::Gerber,
        Format::Excellon,
        Format::KicadPcb,
        Format::Step,
        Format::Iges,
        Format::Dst,
    ] {
        let out = process_bytes(dxf, Some(Path::new("bracket.dxf")), &[], Some(target), None)
            .unwrap_or_else(|e| panic!("dxf -> {target} failed: {e}"));
        assert_eq!(out.output_format, target);
        assert_ne!(out.bytes.len(), 0);
        assert_eq!(
            Format::sniff_bytes(&out.bytes),
            Some(target),
            "sniff_bytes failed for encoded {target}"
        );
        let reinsp = inspect_bytes(&out.bytes, None)
            .unwrap_or_else(|e| panic!("re-inspect {target} failed: {e}"));
        assert_eq!(reinsp.format, target);
        assert!(reinsp.cad.as_ref().expect("cad").entity_count >= 1);
    }

    // 3. Blueprint SVG, PNG, PDF, HTML, 3D OBJ/STL/PLY/GLB, and BOM JSON/CSV/Markdown
    for target in [
        Format::Svg,
        Format::Png,
        Format::Pdf,
        Format::Html,
        Format::Obj,
        Format::Stl,
        Format::Ply,
        Format::Glb,
        Format::JsonData,
        Format::Csv,
        Format::Markdown,
    ] {
        let out = process_bytes(
            dxf,
            Some(Path::new("bracket.dxf")),
            &[Operation::CadExtrude { depth_mm: 2.4 }],
            Some(target),
            None,
        )
        .unwrap_or_else(|e| panic!("dxf -> {target} failed: {e}"));
        assert_ne!(out.bytes.len(), 0);
        if target == Format::Svg {
            let s = String::from_utf8_lossy(&out.bytes);
            assert!(s.contains("id=\"cad-grid\""));
            assert!(s.contains("id=\"cad-dimensions\""));
            assert!(s.contains("id=\"cad-title-block\""));
        }
    }

    // 4. All CAD ops: scale, normalize-origin, filter-layer, flatten-layers, TSP, simplify, kerf offset, panelize
    let transformed = process_bytes(
        dxf,
        Some(Path::new("bracket.dxf")),
        &[
            Operation::CadFilterLayer {
                pattern: "Notes".to_owned(),
                keep: false,
            },
            Operation::CadScale { factor: 0.5 },
            Operation::CadNormalizeOrigin { margin_mm: 5.0 },
            Operation::CadOffset { distance_mm: 0.2 },
            Operation::CadOptimizeToolpath,
            Operation::CadFlattenLayers {
                layer_name: "PROD".to_owned(),
            },
            Operation::CadPanelize {
                cols: 2,
                rows: 2,
                spacing_mm: 2.0,
            },
        ],
        Some(Format::Dxf),
        None,
    )
    .expect("cad transform chain");
    let tcad = transformed.after.cad.as_ref().expect("tcad");
    assert_eq!(tcad.layer_count, 1);
    assert_eq!(tcad.layers, vec!["PROD".to_owned()]);
    assert_eq!(tcad.entity_count, 16); // 4 remaining entities * 2x2 panel

    // 5. PCB Gerber + Excellon + KiCad PCB inspect & merge_cad stackup
    let gerber = b"%TF.FileFunction,Copper,L1,Top*%\n%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.2000*%\n%ADD11R,1.6000X1.0000*%\nD11*\nX5000000Y5000000D03*\nD10*\nG01*\nX5000000Y5000000D02*\nX20000000Y5000000D01*\nM02*\n";
    let excellon = b"M48\nMETRIC,TZ\nT01C0.400\n%\nG90\nT01\nX5.000Y5.000\nX20.000Y5.000\nM30\n";
    let gbr_info = inspect_bytes(gerber, Some(Path::new("top.gbr"))).expect("inspect gerber");
    assert_eq!(gbr_info.cad.as_ref().expect("gbr").pad_count, 1);
    let drl_info = inspect_bytes(excellon, Some(Path::new("board.drl"))).expect("inspect excellon");
    assert_eq!(drl_info.cad.as_ref().expect("drl").drill_count, 2);

    let merged_svg = export2_core::merge_cad(
        &[
            ("top.gbr".to_owned(), gerber.to_vec()),
            ("board.drl".to_owned(), excellon.to_vec()),
        ],
        Format::Svg,
    )
    .expect("merge gerber + excellon -> svg");
    assert!(String::from_utf8_lossy(&merged_svg).contains("id=\"cad-title-block\""));

    // 6. Explode multi-layer DXF into per-layer files + blueprint.svg + manifest.json
    let exploded = export2_core::explode_bytes(dxf, Some(Path::new("bracket.dxf"))).expect("explode dxf");
    assert_eq!(exploded.source_format, Format::Dxf);
    assert!(exploded.receipt.file_count >= 6); // 4 layers + blueprint.svg + manifest.json

    // 7. Policy DRC & bed-size check + auto-fix
    let policy = export2_core::AssetPolicy {
        max_cad_width_mm: Some(50.0),
        ..Default::default()
    };
    let checked = export2_core::check_bytes("bracket.dxf", dxf, &policy, true)
        .expect("check + auto-fix oversized dxf");
    assert!(checked.fixed);
    assert_eq!(checked.violations.len(), 0);

    // 8. Natural language compiler recognizes CAD ops & formats
    let nl = export2_core::compile_natural_language_recipe(
        "normalize origin, optimize toolpath, panelize 2x3 and export to gerber",
    );
    assert_eq!(nl.recipe.rules[0].export.format, Some(Format::Gerber));
    assert!(
        nl.recipe.rules[0]
            .ops
            .iter()
            .any(|o| matches!(o, Operation::CadNormalizeOrigin { .. }))
    );
    assert!(
        nl.recipe.rules[0]
            .ops
            .iter()
            .any(|o| matches!(o, Operation::CadOptimizeToolpath))
    );
    assert!(
        nl.recipe.rules[0]
            .ops
            .iter()
            .any(|o| matches!(o, Operation::CadPanelize { cols: 2, rows: 3, .. }))
    );

    // 9. Wave 14 Polish: DXF BLOCKS/INSERT + ELLIPSE, G-Code R-radius arcs, Gerber %LPC*% polarity, CadMirror & CadRotate, SVG origin crosshair
    let dxf_blocks = b"0\nSECTION\n2\nBLOCKS\n\
0\nBLOCK\n2\nBOLT\n10\n0\n20\n0\n\
0\nCIRCLE\n8\nHoles\n10\n0\n20\n0\n40\n2.0\n\
0\nENDBLK\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n\
0\nINSERT\n2\nBOLT\n8\nHoles\n10\n10\n20\n10\n41\n1.0\n42\n1.0\n50\n0\n\
0\nINSERT\n2\nBOLT\n8\nHoles\n10\n50\n20\n30\n41\n1.5\n42\n1.5\n50\n0\n\
0\nELLIPSE\n8\nOval\n10\n30\n20\n20\n11\n12\n21\n0\n40\n0.5\n41\n0\n42\n6.283185\n\
0\nENDSEC\n0\nEOF\n";
    let blk_info = inspect_bytes(dxf_blocks, Some(Path::new("blocks.dxf"))).expect("inspect dxf blocks");
    let blk_cad = blk_info.cad.as_ref().expect("blk cad");
    assert_eq!(blk_cad.entity_count, 3);

    let gcode_r = b"G21\nG90\nG0 X0 Y0\nG1 X20 Y0 F600\nG3 X20 Y20 R10 F600\nG1 X0 Y20\nM30\n";
    let arc_info = inspect_bytes(gcode_r, Some(Path::new("r_arc.gcode"))).expect("inspect gcode R arc");
    assert!(arc_info.cad.as_ref().expect("r_arc").cut_length_mm > 65.0);

    let gbr_pol = b"%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.5*%\n%LPD*%\nD10*\nX5000000Y5000000D03*\n%LPC*%\nX15000000Y15000000D03*\n%LPD*%\nM02*\n";
    let polarity_info = inspect_bytes(gbr_pol, Some(Path::new("pol.gbr"))).expect("inspect gerber polarity");
    assert_eq!(polarity_info.cad.as_ref().expect("pol").pad_count, 1);

    // CadRotate 90 swaps 80x45 bracket to 45x80, CadMirror preserves dimensions, SVG draws id="cad-origin"
    let rotated = process_bytes(
        dxf,
        Some(Path::new("bracket.dxf")),
        &[
            Operation::CadNormalizeOrigin { margin_mm: 0.0 },
            Operation::CadRotate { angle_deg: 90.0 },
            Operation::CadMirror {
                axis: "x".to_owned(),
            },
        ],
        Some(Format::Dxf),
        None,
    )
    .expect("cad rotate + mirror");
    let rcad = rotated.after.cad.as_ref().expect("rcad");
    assert!((rcad.width_mm - 45.0).abs() < 0.25);
    assert!((rcad.height_mm - 80.0).abs() < 0.25);
    let origin_svg = process_bytes(
        dxf,
        Some(Path::new("bracket.dxf")),
        &[Operation::CadNormalizeOrigin { margin_mm: 0.0 }],
        Some(Format::Svg),
        None,
    )
    .expect("origin svg");
    assert!(String::from_utf8_lossy(&origin_svg.bytes).contains("id=\"cad-origin\""));
}

#[test]
#[expect(clippy::too_many_lines, reason = "end-to-end integration test across all 9 Wave 15 music formats")]
fn wave15_music_midi_musicxml_mxl_abc_lilypond_chordpro_rtttl_mml_midcsv() {
    use export2_core::{
        AssetPolicy, Format, Operation, check_bytes, compile_natural_language_recipe,
        explode_bytes, inspect_bytes, merge_music, process_bytes,
    };
    use std::path::Path;

    // 1. MusicXML inspect + compressed MXL + Standard MIDI + Midicsv roundtrip
    let score_xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<score-partwise version="4.0">
  <work><work-title>Prelude in C</work-title></work>
  <identification><creator type="composer">Studio</creator></identification>
  <part-list><score-part id="P1"><part-name>Grand Piano</part-name></score-part></part-list>
  <part id="P1">
    <measure number="1">
      <attributes><divisions>2</divisions><key><fifths>0</fifths><mode>major</mode></key><time><beats>4</beats><beat-type>4</beat-type></time></attributes>
      <direction><sound tempo="120"/></direction>
      <note><pitch><step>C</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type><lyric><text>Hello</text></lyric></note>
      <note><pitch><step>E</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type><lyric><text>world</text></lyric></note>
      <note><pitch><step>G</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type></note>
      <note><chord/><pitch><step>B</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type></note>
      <note><pitch><step>C</step><octave>5</octave></pitch><duration>2</duration><type>quarter</type></note>
    </measure>
  </part>
</score-partwise>
"#;
    let score_info = inspect_bytes(score_xml, Some(Path::new("prelude.musicxml"))).expect("inspect musicxml");
    assert_eq!(score_info.format, Format::MusicXml);
    let mmeta = score_info.music.as_ref().expect("music info");
    assert_eq!(mmeta.note_count, 5);
    assert_eq!(mmeta.max_polyphony, 2);
    assert!(mmeta.has_lyrics);
    assert!((mmeta.tempo_bpm - 120.0).abs() < 0.5);

    let compressed_mxl = process_bytes(score_xml, Some(Path::new("prelude.musicxml")), &[], Some(Format::Mxl), None)
        .expect("musicxml -> mxl");
    assert!(compressed_mxl.bytes.starts_with(b"PK\x03\x04"));
    assert_eq!(inspect_bytes(&compressed_mxl.bytes, None).expect("sniff mxl").format, Format::Mxl);

    let midi = process_bytes(&compressed_mxl.bytes, None, &[], Some(Format::Midi), None).expect("mxl -> midi");
    assert!(midi.bytes.starts_with(b"MThd"));
    let midcsv = process_bytes(&midi.bytes, None, &[], Some(Format::MidCsv), None).expect("midi -> midcsv");
    assert!(String::from_utf8_lossy(&midcsv.bytes).starts_with("0, 0, Header,"));
    let round_mid = process_bytes(&midcsv.bytes, None, &[], Some(Format::Midi), None).expect("midcsv -> midi");
    assert_eq!(round_mid.after.music.as_ref().expect("round music").note_count, 5);

    // 2. ABC, LilyPond, ChordPro, RTTTL, MML inspect & cross-convert
    let abc = b"X:1\nT:Morning Jig\nM:6/8\nL:1/8\nQ:1/4=126\nK:G\n\"G\" G2B d2g | \"C\" e2c A2G |]\n";
    let abc_info = inspect_bytes(abc, Some(Path::new("jig.abc"))).expect("inspect abc");
    assert_eq!(abc_info.format, Format::Abc);
    assert!(abc_info.music.as_ref().expect("abc").note_count >= 6);

    let ly = b"\\version \"2.24.0\"\n\\header { title = \"Etude\" }\n\\score { << \\new Staff { \\tempo 4 = 110 \\time 4/4 \\key d \\major d'4 fis'4 a'4 d''4 } >> }\n";
    let ly_info = inspect_bytes(ly, Some(Path::new("etude.ly"))).expect("inspect lilypond");
    assert_eq!(ly_info.format, Format::LilyPond);
    assert_eq!(ly_info.music.as_ref().expect("ly").note_count, 4);

    let cho = b"{title: Campfire}\n{key: C}\n{tempo: 100}\n[C]Walking down the [G]road\n[Am]Underneath the [F]stars\n";
    let cho_info = inspect_bytes(cho, Some(Path::new("song.cho"))).expect("inspect chordpro");
    assert_eq!(cho_info.format, Format::ChordPro);
    let cm = cho_info.music.as_ref().expect("cho");
    assert_eq!(cm.chord_count, 4);
    assert!(cm.has_lyrics);
    assert!(cm.note_count >= 12);

    let rtttl = b"Beep:d=8,o=5,b=150:c,e,g,c6,p,g,e,c\n";
    let rtttl_info = inspect_bytes(rtttl, Some(Path::new("beep.rtttl"))).expect("inspect rtttl");
    assert_eq!(rtttl_info.format, Format::Rtttl);
    assert_eq!(rtttl_info.music.as_ref().expect("rtttl").note_count, 7);

    let chip_mml = b"; Export2 MML\n#TITLE Chip\nt140 l8 o5 c e g > c;\nt140 l4 o3 c g\n";
    let chip_info = inspect_bytes(chip_mml, Some(Path::new("chip.mml"))).expect("inspect mml");
    assert_eq!(chip_info.format, Format::Mml);
    assert_eq!(chip_info.music.as_ref().expect("mml").track_count, 2);

    // 3. Structural operations: transpose, tempo, quantize, velocity normalize, humanize, trim, merge
    let shifted = process_bytes(
        &midi.bytes,
        None,
        &[
            Operation::MusicTranspose { semitones: 5 },
            Operation::MusicTempo {
                bpm: Some(240.0),
                scale: None,
            },
            Operation::MusicQuantize {
                grid_divisions: 16,
                strength: 1.0,
            },
            Operation::MusicVelocityNormalize {
                target: 100,
                min_vel: 40,
                max_vel: 120,
            },
            Operation::MusicHumanize {
                timing_ms: 8.0,
                velocity_range: 6,
            },
            Operation::MusicMerge,
        ],
        Some(Format::Midi),
        None,
    )
    .expect("music ops");
    let sm = shifted.after.music.as_ref().expect("shifted music");
    assert_eq!(sm.min_pitch, Some(65)); // C4 (60) + 5 = F4 (65)
    assert!((sm.tempo_bpm - 240.0).abs() < 1.0);
    assert_eq!(sm.track_count, 1);

    // 4. Piano-Roll SVG, PNG, polyphonic WAV synth, LRC lyrics, CSV report, explode & merge
    let roll_svg = process_bytes(&midi.bytes, None, &[], Some(Format::Svg), None).expect("midi -> svg");
    assert!(String::from_utf8_lossy(&roll_svg.bytes).contains("id=\"piano-roll-notes\""));
    let roll_png = process_bytes(&midi.bytes, None, &[], Some(Format::Png), None).expect("midi -> png");
    assert!(roll_png.bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    let synth_wav = process_bytes(cho, Some(Path::new("song.cho")), &[], Some(Format::Wav), None)
        .expect("chordpro -> wav");
    assert!(synth_wav.bytes.starts_with(b"RIFF"));
    let lrc = process_bytes(cho, Some(Path::new("song.cho")), &[], Some(Format::Lrc), None)
        .expect("chordpro -> lrc");
    assert!(String::from_utf8_lossy(&lrc.bytes).contains("[00:"));

    let exploded = explode_bytes(chip_mml, Some(Path::new("chip.mml"))).expect("explode mml");
    assert!(exploded.receipt.file_count >= 3); // 2 channels + piano_roll.svg

    let merged = merge_music(&[(Format::Abc, abc), (Format::Rtttl, rtttl)], Format::Midi)
        .expect("merge music");
    assert_eq!(inspect_bytes(&merged, None).expect("inspect merged").music.as_ref().expect("m").track_count, 2);

    // 5. Policy check + NL compiler
    let pol = AssetPolicy {
        max_music_polyphony: Some(1),
        ..Default::default()
    };
    let chk = check_bytes("prelude.musicxml", score_xml, &pol, false).expect("check music");
    assert!(chk.violations.iter().any(|v| v.code == "max-music-polyphony"));

    let nl = compile_natural_language_recipe("transpose up 3 semitones 140 bpm quantize 16th swing arpeggiate up to musicxml");
    assert_eq!(nl.recipe.rules[0].export.format, Some(Format::MusicXml));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MusicTranspose { semitones: 3 })));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MusicQuantize { grid_divisions: 16, .. })));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MusicSwing { .. })));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MusicArpeggiate { .. })));

    // 6. Wave 15 Polish: MusicXML <tie> merging, LilyPond \relative octave tracking, MusicSwing, MusicArpeggiate, detected_chords & velocity strip
    let tied_xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<score-partwise version="4.0">
  <part-list><score-part id="P1"><part-name>Strings</part-name></score-part></part-list>
  <part id="P1"><measure number="1">
    <attributes><divisions>2</divisions><time><beats>4</beats><beat-type>4</beat-type></time></attributes>
    <note><pitch><step>C</step><octave>4</octave></pitch><duration>2</duration><tie type="start"/><type>quarter</type></note>
    <note><pitch><step>C</step><octave>4</octave></pitch><duration>2</duration><tie type="stop"/><type>quarter</type></note>
    <note><pitch><step>E</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type></note>
    <note><pitch><step>G</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type></note>
  </measure></part>
</score-partwise>
"#;
    let tied_info = inspect_bytes(tied_xml, Some(Path::new("tied.musicxml"))).expect("inspect tied musicxml");
    let tied_music = tied_info.music.as_ref().expect("tied music");
    assert_eq!(tied_music.note_count, 3); // C4+C4 merged into 1 half note + E4 + G4
    assert_eq!(tied_music.detected_chords.first().map(String::as_str), Some("C"));

    let rel_ly = b"\\version \"2.24.0\"\n\\score { \\relative c' { c4 d e f g a b c } }\n";
    let rel_info = inspect_bytes(rel_ly, Some(Path::new("scale.ly"))).expect("inspect relative lilypond");
    let rel_music = rel_info.music.as_ref().expect("rel music");
    assert_eq!(rel_music.min_pitch, Some(60)); // C4
    assert_eq!(rel_music.max_pitch, Some(72)); // C5 (wrapped up smoothly in \relative c')

    let arped = process_bytes(
        cho,
        Some(Path::new("song.cho")),
        &[
            Operation::MusicArpeggiate {
                step_divisions: 16,
                direction: "up-down".to_owned(),
            },
            Operation::MusicSwing {
                amount: 0.33,
                grid_divisions: 8,
            },
        ],
        Some(Format::Svg),
        None,
    )
    .expect("arp + swing -> svg");
    let arp_svg = String::from_utf8_lossy(&arped.bytes);
    assert!(arp_svg.contains("id=\"piano-roll-notes\""));
    assert!(arp_svg.contains("id=\"piano-roll-velocity\""));

    // Regression: stray '>' in LilyPond tokenizer must never infinite-loop or trap WASM
    let _ = inspect_bytes(&[0, b'>', 31], Some(Path::new("stray_gt.ly")));
}

#[test]
#[expect(clippy::too_many_lines, reason = "end-to-end Wave 16 archive and package verification")]
fn wave16_archives_packages_roundtrip_ops_audit_merge_and_explode() {
    use std::path::Path;
    use export2_core::{
        AssetPolicy, BundleEntry, MediaKind, check_bytes, compile_natural_language_recipe,
        create_zip_bundle, explode_bytes, merge_archives,
    };

    // 1. Seed a ZIP archive with nested files, duplicates, OS junk, and an unsafe traversal path
    let (seed_zip, _) = create_zip_bundle(&[
        BundleEntry {
            path: "release/README.md".to_owned(),
            bytes: b"# Export2 Release\nPure-Rust archive engine.\n".to_vec(),
            input_bytes: 42,
            format: "md".to_owned(),
        },
        BundleEntry {
            path: "release/config/app.json".to_owned(),
            bytes: b"{\"env\":\"prod\",\"workers\":8}\n".to_vec(),
            input_bytes: 28,
            format: "json".to_owned(),
        },
        BundleEntry {
            path: "release/config/app-dup.json".to_owned(),
            bytes: b"{\"env\":\"prod\",\"workers\":8}\n".to_vec(),
            input_bytes: 28,
            format: "json".to_owned(),
        },
        BundleEntry {
            path: "release/.DS_Store".to_owned(),
            bytes: b"junk-ds-store".to_vec(),
            input_bytes: 13,
            format: "bin".to_owned(),
        },
        BundleEntry {
            path: "__MACOSX/release/._README.md".to_owned(),
            bytes: b"appledouble".to_vec(),
            input_bytes: 11,
            format: "bin".to_owned(),
        },
    ]);

    let info = inspect_bytes(&seed_zip, Some(Path::new("release.zip"))).expect("inspect zip");
    assert_eq!(info.format, Format::Zip);
    assert_eq!(info.kind, MediaKind::Archive);
    let arch = info.archive.as_ref().expect("archive info");
    assert_eq!(arch.entry_count, 6); // 5 entries + export2-receipt.json
    assert_eq!(arch.duplicate_count, 1);
    assert_eq!(arch.junk_files.len(), 2);

    // 2. Cross-convert across all 9 archive/package formats (ZIP, TAR, TAR.GZ, GZIP, CPIO, AR, DEB, WHL, JAR)
    let clean_ops = [
        Operation::ArchiveFilter {
            include: Vec::new(),
            exclude: vec!["export2-receipt.json".to_owned()],
            strip_junk: true,
        },
        Operation::ArchiveDedupe { by_content: true },
        Operation::ArchiveNormalize {
            sort_entries: true,
            zero_timestamps: true,
            sanitize_paths: true,
        },
    ];
    let clean_zip = process_bytes(&seed_zip, Some(Path::new("release.zip")), &clean_ops, Some(Format::Zip), None)
        .expect("clean zip");
    let clean_root = clean_zip
        .after
        .archive
        .as_ref()
        .expect("clean arch")
        .root_sha256
        .clone();
    assert_eq!(clean_zip.after.archive.as_ref().expect("a").entry_count, 2);
    assert_eq!(clean_zip.after.archive.as_ref().expect("a").junk_files.len(), 0);

    for target in [
        Format::Tar,
        Format::TarGz,
        Format::Cpio,
        Format::Ar,
        Format::Deb,
        Format::Whl,
        Format::Jar,
        Format::Gzip,
    ] {
        let conv = process_bytes(&clean_zip.bytes, Some(Path::new("clean.zip")), &[], Some(target), None)
            .expect("archive cross-convert");
        assert_eq!(conv.output_format, target);
        let reinsp = inspect_bytes(&conv.bytes, None).expect("magic sniff converted archive");
        assert_eq!(reinsp.format, target);
        assert_eq!(reinsp.kind, MediaKind::Archive);
        let ra = reinsp.archive.as_ref().expect("reinspected archive");
        assert!(ra.entry_count >= 1);
        // Lossless Merkle content parity across pure multi-file containers
        if matches!(target, Format::Tar | Format::TarGz | Format::Cpio | Format::Ar | Format::Deb) {
            assert_eq!(ra.root_sha256, clean_root, "root_sha256 parity failed for {target}");
        }
    }

    // 3. Reproducible determinism + strip-prefix, add-prefix, flatten, manifest, recompress
    let norm_a = process_bytes(
        &clean_zip.bytes,
        None,
        &[
            Operation::ArchiveStripPrefix {
                prefix: Some("release".to_owned()),
                levels: 1,
            },
            Operation::ArchiveAddPrefix {
                prefix: "dist".to_owned(),
            },
            Operation::ArchiveManifest {
                include_sha256: true,
            },
            Operation::ArchiveNormalize {
                sort_entries: true,
                zero_timestamps: true,
                sanitize_paths: true,
            },
            Operation::ArchiveRecompress { level: 9 },
        ],
        Some(Format::TarGz),
        None,
    )
    .expect("reproducible targz A");
    let norm_b = process_bytes(
        &clean_zip.bytes,
        None,
        &[
            Operation::ArchiveStripPrefix {
                prefix: Some("release".to_owned()),
                levels: 1,
            },
            Operation::ArchiveAddPrefix {
                prefix: "dist".to_owned(),
            },
            Operation::ArchiveManifest {
                include_sha256: true,
            },
            Operation::ArchiveNormalize {
                sort_entries: true,
                zero_timestamps: true,
                sanitize_paths: true,
            },
            Operation::ArchiveRecompress { level: 9 },
        ],
        Some(Format::TarGz),
        None,
    )
    .expect("reproducible targz B");
    assert_eq!(norm_a.bytes, norm_b.bytes, "normalized TAR.GZ must be byte-identical");
    assert_eq!(norm_a.after.archive.as_ref().expect("a").entry_count, 3); // 2 files + export2-manifest.json

    let flat = process_bytes(
        &clean_zip.bytes,
        None,
        &[Operation::ArchiveFlatten {
            separator: Some("__".to_owned()),
        }],
        Some(Format::Zip),
        None,
    )
    .expect("flatten zip");
    assert!(
        flat.after
            .archive
            .as_ref()
            .expect("flat")
            .entries
            .iter()
            .all(|e| !e.path.contains('/'))
    );

    // 4. Visual treemap SVG, PNG, JSON, CSV, Markdown, HTML exports + explode + merge
    let svg = process_bytes(&clean_zip.bytes, None, &[], Some(Format::Svg), None).expect("zip -> svg");
    let svg_str = String::from_utf8_lossy(&svg.bytes);
    assert!(svg_str.contains("id=\"archive-treemap\""));
    assert!(svg_str.contains("id=\"archive-tree\""));

    let png = process_bytes(&clean_zip.bytes, None, &[], Some(Format::Png), None).expect("zip -> png");
    assert!(png.bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

    let json = process_bytes(&clean_zip.bytes, None, &[], Some(Format::JsonData), None).expect("zip -> json");
    assert!(String::from_utf8_lossy(&json.bytes).contains(&clean_root));

    let exploded = explode_bytes(&clean_zip.bytes, Some(Path::new("clean.zip"))).expect("explode zip");
    assert!(exploded.receipt.file_count >= 3); // 2 files + archive-manifest.json

    let tar_conv = process_bytes(&clean_zip.bytes, None, &[Operation::ArchiveAddPrefix { prefix: "pkg2".to_owned() }], Some(Format::Tar), None)
        .expect("second archive");
    let merged = merge_archives(
        &[("one.zip", &clean_zip.bytes), ("two.tar", &tar_conv.bytes)],
        Format::TarGz,
    )
    .expect("merge archives");
    let merged_info = inspect_bytes(&merged, None).expect("inspect merged");
    assert_eq!(merged_info.format, Format::TarGz);
    assert_eq!(merged_info.archive.as_ref().expect("merged").entry_count, 4);

    // 5. Policy check auto-fix for archive-os-junk + NL compiler
    let pol = AssetPolicy {
        forbid_archive_junk: true,
        forbid_unsafe_archive_paths: true,
        ..Default::default()
    };
    let chk = check_bytes("release.zip", &seed_zip, &pol, true).expect("check + fix archive");
    assert!(chk.fixed);
    assert_eq!(chk.violations.len(), 0);

    let nl = compile_natural_language_recipe("strip junk normalize archive dedupe archive inject manifest chmod 644 to tar.gz");
    assert_eq!(nl.recipe.rules[0].export.format, Some(Format::TarGz));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::ArchiveFilter { strip_junk: true, .. })));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::ArchiveNormalize { .. })));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::ArchiveDedupe { by_content: true })));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::ArchiveManifest { include_sha256: true })));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::ArchiveChmod { mode: 0o644, .. })));

    // 6. Wave 16 Polish: ArchiveRename, ArchiveChmod, CycloneDX-1.5-lite SBOM, security bar, archive diff, and executable policy auto-fix
    let renamed_exec = process_bytes(
        &clean_zip.bytes,
        None,
        &[
            Operation::ArchiveRename {
                from: "release/".to_owned(),
                to: "v2/".to_owned(),
            },
            Operation::ArchiveChmod {
                pattern: Some("*.md".to_owned()),
                mode: 0o755,
            },
            Operation::ArchiveManifest {
                include_sha256: true,
            },
        ],
        Some(Format::Tar),
        None,
    )
    .expect("rename + chmod + manifest -> tar");
    let re_arch = renamed_exec.after.archive.as_ref().expect("renamed arch");
    assert_eq!(re_arch.executable_count, 1);
    assert!(re_arch.entries.iter().any(|e| e.path == "v2/README.md" && e.mode == "0755"));
    assert!(String::from_utf8_lossy(&renamed_exec.bytes).contains("CycloneDX-1.5-lite"));

    let sec_svg = process_bytes(&renamed_exec.bytes, None, &[], Some(Format::Svg), None).expect("svg security bar");
    assert!(String::from_utf8_lossy(&sec_svg.bytes).contains("id=\"archive-security-bar\""));

    // Cross-format archive structural diff (ZIP vs modified TAR)
    let diff_res = export2_core::diff_bytes(&clean_zip.bytes, None, &renamed_exec.bytes, None).expect("diff archives");
    let ad = diff_res.diff.archive_diff.as_ref().expect("archive_diff present");
    assert!(!ad.root_hash_matches);
    assert!(ad.added_entries.contains(&"v2/README.md".to_owned()));
    assert!(ad.removed_entries.contains(&"release/README.md".to_owned()));

    // Policy audit + auto-fix for archive-executables
    let exec_pol = AssetPolicy {
        forbid_archive_executables: true,
        ..Default::default()
    };
    let exec_chk = check_bytes("v2.tar", &renamed_exec.bytes, &exec_pol, true).expect("check + fix exec");
    assert!(exec_chk.fixed);
    assert_eq!(exec_chk.violations.len(), 0);
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end Wave 17 email, syndication feed, and web capture roundtrip, ops, audit, merge, and explode test"
)]
fn wave17_email_feeds_web_captures_roundtrip_ops_audit_merge_and_explode() {
    use export2_core::{AssetPolicy, check_bytes, compile_natural_language_recipe, explode_bytes, merge_web};
    use std::path::Path;

    let eml = concat!(
        "From: ops-lead@example.com\r\n",
        "To: security@example.com\r\n",
        "Subject: Staging Alert 503\r\n",
        "Date: Fri, 26 Dec 2026 14:20:00 +0000\r\n",
        "Message-ID: <alert-503@example.com>\r\n",
        "Received: from relay.internal (10.24.18.92) by mx.example.com\r\n",
        "Authorization: Bearer sk_live_demo994411223344\r\n",
        "MIME-Version: 1.0\r\n",
        "Content-Type: multipart/mixed; boundary=\"e2-test\"\r\n",
        "\r\n",
        "--e2-test\r\n",
        "Content-Type: text/html; charset=\"utf-8\"\r\n",
        "\r\n",
        "<html><body><h1>Alert</h1><p>Notify bob@example.com at 192.168.10.42 <a href=\"https://status.example.com/inc?utm_source=mail\">link</a></p></body></html>\r\n",
        "--e2-test\r\n",
        "Content-Type: text/plain; name=\"trace.log\"\r\n",
        "Content-Disposition: attachment; filename=\"trace.log\"\r\n",
        "Content-Transfer-Encoding: base64\r\n",
        "\r\n",
        "RVJST1IgNTAzIHRpbWVvdXQK\r\n",
        "--e2-test--\r\n",
    )
    .as_bytes();

    // 1. Inspect EML: PII, trackers, and attachment detected
    let eml_info = inspect_bytes(eml, Some(Path::new("alert.eml"))).expect("inspect eml");
    assert_eq!(eml_info.format, Format::Eml);
    let web = eml_info.web.as_ref().expect("web info");
    assert_eq!(web.item_count, 1);
    assert_eq!(web.attachment_count, 1);
    assert!(web.pii_findings > 0);
    assert!(web.tracking_findings > 0);

    // 2. Cross-convert across all 9 Wave 17 formats + structured & visual exports
    for target in [
        Format::Eml,
        Format::Mbox,
        Format::Har,
        Format::Warc,
        Format::Rss,
        Format::Atom,
        Format::JsonFeed,
        Format::Opml,
        Format::Mhtml,
        Format::JsonData,
        Format::Csv,
        Format::Markdown,
        Format::Html,
        Format::Svg,
        Format::Png,
    ] {
        let out = process_bytes(eml, Some(Path::new("alert.eml")), &[], Some(target), None)
            .unwrap_or_else(|e| panic!("eml -> {target} failed: {e}"));
        assert_ne!(out.bytes.len(), 0);
        if target.is_web() {
            let hint_name = format!("out.{}", target.extension());
            let reinsp = inspect_bytes(&out.bytes, Some(Path::new(&hint_name)))
                .unwrap_or_else(|e| panic!("re-inspect {target} failed: {e}"));
            assert_eq!(reinsp.format, target);
            assert!(reinsp.web.as_ref().expect("re-inspected web info").item_count >= 1);
        } else if target == Format::Svg {
            let s = String::from_utf8_lossy(&out.bytes);
            assert!(s.contains("id=\"web-waterfall\""));
            assert!(s.contains("id=\"web-privacy-bar\""));
        } else if target == Format::Png {
            assert!(out.bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        }
    }

    // 3. Apply privacy redaction + tracker stripping + attachment strip + HTML strip
    let cleaned = process_bytes(
        eml,
        Some(Path::new("alert.eml")),
        &[
            Operation::WebRedactPii {
                redact_emails: true,
                redact_tokens: true,
                redact_ips: true,
            },
            Operation::WebStripHeaders {
                headers: vec!["X-Custom".to_owned()],
                strip_tracking: true,
            },
            Operation::WebStripAttachments { keep_mime: vec![] },
            Operation::WebStripHtml,
        ],
        Some(Format::Eml),
        None,
    )
    .expect("clean eml");
    let clean_web = cleaned.after.web.as_ref().expect("cleaned web info");
    assert_eq!(clean_web.pii_findings, 0);
    assert_eq!(clean_web.tracking_findings, 0);
    assert_eq!(clean_web.attachment_count, 0);
    let clean_txt = String::from_utf8_lossy(&cleaned.bytes);
    assert!(!clean_txt.contains("bob@example.com"));
    assert!(!clean_txt.contains("sk_live_demo994411223344"));
    assert!(!clean_txt.contains("192.168.10.42"));
    assert!(!clean_txt.contains("utm_source"));

    // 4. HAR status filtering, sorting, dedupe, and limit
    let har = br#"{
      "log": {
        "version": "1.2",
        "entries": [
          {
            "startedDateTime": "2026-12-26T10:00:00Z",
            "time": 40.0,
            "request": { "method": "GET", "url": "https://api.example.com/ok", "headers": [] },
            "response": { "status": 200, "headers": [], "content": { "size": 10, "mimeType": "application/json", "text": "{}" } }
          },
          {
            "startedDateTime": "2026-12-26T10:00:01Z",
            "time": 210.0,
            "request": { "method": "POST", "url": "https://api.example.com/fail", "headers": [{ "name": "Authorization", "value": "Bearer tok_1234567890" }] },
            "response": { "status": 502, "headers": [], "content": { "size": 20, "mimeType": "application/json", "text": "{\"err\":1}" } }
          },
          {
            "startedDateTime": "2026-12-26T10:00:02Z",
            "time": 120.0,
            "request": { "method": "POST", "url": "https://api.example.com/fail", "headers": [] },
            "response": { "status": 500, "headers": [], "content": { "size": 20, "mimeType": "application/json", "text": "{\"err\":2}" } }
          }
        ]
      }
    }"#;
    let har_filtered = process_bytes(
        har,
        Some(Path::new("trace.har")),
        &[
            Operation::WebFilter {
                query: None,
                sender_or_domain: Some("api.example.com".to_owned()),
                min_status: Some(500),
                max_status: Some(599),
            },
            Operation::WebSort {
                by: "duration".to_owned(),
                descending: true,
            },
            Operation::WebDedupe { by_url_or_id: true },
            Operation::WebLimit { limit: 1 },
        ],
        Some(Format::Warc),
        None,
    )
    .expect("filter + sort + dedupe + limit har -> warc");
    let har_w = har_filtered.after.web.as_ref().expect("warc web info");
    assert_eq!(har_w.item_count, 1);
    assert_eq!(har_w.error_status_count, 1);

    // 5. Merge EML + RSS -> unified MBOX + explode EML
    let rss = br#"<?xml version="1.0"?><rss version="2.0"><channel><title>Feed</title><item><title>Post One</title><link>https://blog.example.com/1</link><guid>p1</guid><description>Hello RSS</description></item></channel></rss>"#;
    let merged = merge_web(&[("alert.eml", eml), ("blog.rss", rss)], Format::Mbox).expect("merge web");
    let merged_info = inspect_bytes(&merged, Some(Path::new("merged.mbox"))).expect("inspect merged mbox");
    assert_eq!(merged_info.web.as_ref().expect("merged web").item_count, 2);

    let exploded = explode_bytes(eml, Some(Path::new("alert.eml"))).expect("explode eml");
    assert_eq!(exploded.source_format, Format::Eml);
    assert!(exploded.receipt.file_count >= 2);

    // 6. Policy check + auto-fix for web-pii, web-tracking, max-web-items
    let policy = AssetPolicy {
        forbid_web_pii: true,
        forbid_web_tracking: true,
        max_web_items: Some(1),
        ..Default::default()
    };
    let chk = check_bytes("alert.eml", eml, &policy, true).expect("check + fix eml");
    assert!(chk.fixed);
    assert_eq!(chk.violations.len(), 0);

    // 7. Natural language compiler emits web-* ops
    let compiled = compile_natural_language_recipe("redact pii and strip tracking from har export to warc");
    assert_eq!(compiled.recipe.rules[0].export.format, Some(Format::Warc));
    assert!(compiled.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::WebRedactPii { .. })));
    assert!(compiled.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::WebStripHeaders { .. })));

    // 8. Wave 17 polish: RFC 2047 encoded-word decoding, SPF/DKIM/DMARC auth audit, HAR P50/P95/P99,
    //    web-canonicalize-urls, web-extract-links, and cross-format WebDiff
    let rfc2047_eml = concat!(
        "From: =?UTF-8?Q?Caf=C3=A9_Ops?= <ops@example.com>\r\n",
        "Subject: =?UTF-8?B?UmVsZWFzZSDwn5qA?= =?UTF-8?Q?_Report?=\r\n",
        "Authentication-Results: mx.example.com; spf=fail; dkim=fail; dmarc=fail\r\n",
        "Date: Sun, 27 Dec 2026 09:00:00 +0000\r\n",
        "Content-Type: text/html; charset=utf-8\r\n\r\n",
        "<p>See <a href=\"HTTP://Docs.Example.COM:80/guide?z=2&utm_source=mail&a=1#top\">docs</a> and https://status.example.com:443/live</p>\r\n",
    )
    .as_bytes();
    let rfc_info = inspect_bytes(rfc2047_eml, Some(Path::new("intl.eml"))).expect("inspect rfc2047 eml");
    let rfc_web = rfc_info.web.as_ref().expect("rfc2047 web info");
    assert_eq!(rfc_web.title.as_deref(), Some("Release 🚀 Report"));
    assert_eq!(rfc_web.auth_status.as_deref(), Some("fail"));

    // Policy catches auth fail
    let auth_pol = AssetPolicy {
        forbid_web_auth_fail: true,
        ..Default::default()
    };
    let auth_chk = check_bytes("intl.eml", rfc2047_eml, &auth_pol, false).expect("check auth fail");
    assert!(auth_chk.violations.iter().any(|v| v.code == "web-auth-fail"));

    // Canonicalize URLs + extract unique links
    let canon = process_bytes(
        rfc2047_eml,
        Some(Path::new("intl.eml")),
        &[
            Operation::WebCanonicalizeUrls {
                strip_fragments: true,
                force_https: true,
            },
            Operation::WebExtractLinks { unique_only: true },
        ],
        Some(Format::JsonData),
        None,
    )
    .expect("canonicalize + extract links");
    let canon_str = String::from_utf8_lossy(&canon.bytes);
    assert!(canon_str.contains("https://docs.example.com/guide?a=1&z=2"));
    assert!(canon_str.contains("https://status.example.com/live"));
    assert!(!canon_str.contains("#top"));
    assert!(!canon_str.contains("utm_source"));

    // HAR P50/P95/P99 latency metrics + SVG metrics badge + policy budget + WebDiff
    let har_info = inspect_bytes(har, Some(Path::new("trace.har"))).expect("inspect har percentiles");
    let har_web = har_info.web.as_ref().expect("har web info");
    assert!(har_web.p50_ms.is_some());
    assert!(har_web.p95_ms.is_some());
    assert!(har_web.p99_ms.is_some());
    let har_svg = process_bytes(har, Some(Path::new("trace.har")), &[], Some(Format::Svg), None)
        .expect("har -> svg metrics");
    let har_svg_str = String::from_utf8_lossy(&har_svg.bytes);
    assert!(har_svg_str.contains("id=\"web-metrics-badge\""));
    assert!(har_svg_str.contains("P95 "));

    let p95_pol = AssetPolicy {
        max_web_p95_ms: Some(100.0),
        ..Default::default()
    };
    let p95_chk = check_bytes("trace.har", har, &p95_pol, false).expect("check p95 budget");
    assert!(p95_chk.violations.iter().any(|v| v.code == "web-p95-latency"));

    let diff_res = export2_core::diff_bytes(eml, Some(Path::new("before.eml")), &cleaned.bytes, Some(Path::new("after.eml")))
        .expect("diff before/after eml");
    let wd = diff_res.diff.web_diff.as_ref().expect("web_diff present");
    assert!(wd.pii_delta < 0);
    assert!(wd.tracking_delta < 0);
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end Wave 18 logs, telemetry, traces, flamegraphs, metrics, diff, audit, merge, and explode test"
)]
fn wave18_logs_telemetry_traces_flamegraphs_and_metrics() {
    use export2_core::{AssetPolicy, check_bytes, compile_natural_language_recipe, diff_bytes, explode_bytes, merge_logs};
    use std::path::Path;

    let logfmt = concat!(
        "ts=2026-12-27T10:00:00Z level=info service=checkout host=10.2.1.4 status=200 duration_ms=28.5 msg=\"order ok\" user=alice@example.com\n",
        "ts=2026-12-27T10:00:01Z level=error service=payments host=10.2.1.9 status=503 duration_ms=412.0 msg=\"gateway timeout retry=3\" token=tok_secret_991122\n",
        "ts=2026-12-27T10:00:02Z level=warn service=inventory host=10.2.1.6 status=200 duration_ms=94.2 msg=\"low stock\"\n",
        "ts=2026-12-27T10:00:02Z level=warn service=inventory host=10.2.1.6 status=200 duration_ms=94.2 msg=\"low stock\"\n",
    )
    .as_bytes();

    // 1. Inspect Logfmt: entries, errors, PII, latency percentiles
    let info = inspect_bytes(logfmt, Some(Path::new("app.logfmt"))).expect("inspect logfmt");
    assert_eq!(info.format, Format::Logfmt);
    let log_info = info.log.as_ref().expect("log info");
    assert_eq!(log_info.entry_count, 4);
    assert_eq!(log_info.error_count, 1);
    assert_eq!(log_info.warn_count, 2);
    assert!(log_info.pii_findings > 0);
    assert!(log_info.p95_ms.is_some());

    // 2. Cross-convert across all 9 Wave 18 formats + structured & visual exports
    for target in [
        Format::Syslog,
        Format::Cef,
        Format::Leef,
        Format::Clf,
        Format::Logfmt,
        Format::Otlp,
        Format::ChromeTrace,
        Format::Folded,
        Format::Prom,
        Format::JsonData,
        Format::Csv,
        Format::Markdown,
        Format::Html,
        Format::Svg,
        Format::Png,
    ] {
        let out = process_bytes(logfmt, Some(Path::new("app.logfmt")), &[], Some(target), None)
            .unwrap_or_else(|e| panic!("logfmt -> {target} failed: {e}"));
        assert_ne!(out.bytes.len(), 0);
        if target.is_log() {
            let hint_name = format!("out.{}", target.extension());
            let reinsp = inspect_bytes(&out.bytes, Some(Path::new(&hint_name)))
                .unwrap_or_else(|e| panic!("re-inspect {target} failed: {e}"));
            assert_eq!(reinsp.format, target);
            assert!(reinsp.log.as_ref().expect("re-inspected log info").entry_count >= 1);
        } else if target == Format::Svg {
            let s = String::from_utf8_lossy(&out.bytes);
            assert!(s.contains("id=\"log-timeline\""));
            assert!(s.contains("id=\"log-metrics-badge\""));
            assert!(s.contains("id=\"log-privacy-bar\""));
        } else if target == Format::Png {
            assert!(out.bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        }
    }

    // 3. Redact PII + Dedupe + ExtractFields + TimeShift + Sort -> Logfmt
    let cleaned = process_bytes(
        logfmt,
        Some(Path::new("app.logfmt")),
        &[
            Operation::LogRedactPii {
                redact_emails: true,
                redact_tokens: true,
                redact_ips: true,
            },
            Operation::LogDedupe,
            Operation::LogExtractFields { keep_fields: vec![] },
            Operation::LogTimeShift { offset_ms: 60_000 },
            Operation::LogSort {
                by: "duration".to_owned(),
                descending: true,
            },
        ],
        Some(Format::Logfmt),
        None,
    )
    .expect("redact + dedupe + shift + sort");
    let clean_log = cleaned.after.log.as_ref().expect("clean log info");
    assert_eq!(clean_log.entry_count, 3);
    assert_eq!(clean_log.pii_findings, 0);
    let clean_txt = String::from_utf8_lossy(&cleaned.bytes);
    assert!(!clean_txt.contains("alice@example.com"));
    assert!(!clean_txt.contains("tok_secret_991122"));
    assert!(!clean_txt.contains("10.2.1.4"));
    assert!(clean_txt.contains("2026-12-27T10:01:0"));

    // 4. Filter errors only + Sample + Limit
    let errs = process_bytes(
        logfmt,
        Some(Path::new("app.logfmt")),
        &[Operation::LogFilter {
            min_severity: Some("error".to_owned()),
            service: Some("payments".to_owned()),
            query: None,
            min_status: Some(500),
            max_status: Some(599),
        }],
        Some(Format::Otlp),
        None,
    )
    .expect("filter errors -> otlp");
    assert_eq!(errs.after.log.as_ref().expect("otlp log").entry_count, 1);

    // 5. Folded flamegraph stack summing via LogDedupe
    let folded = b"main;http;parse 100\nmain;http;parse 50\nmain;worker;encode 200\n";
    let collapsed = process_bytes(
        folded,
        Some(Path::new("cpu.folded")),
        &[
            Operation::LogDedupe,
            Operation::LogSort {
                by: "value".to_owned(),
                descending: true,
            },
        ],
        Some(Format::Folded),
        None,
    )
    .expect("collapse folded stacks");
    assert_eq!(collapsed.after.log.as_ref().expect("folded").entry_count, 2);
    assert!(String::from_utf8_lossy(&collapsed.bytes).contains("main;http;parse 150"));

    // 6. Merge mixed streams + Explode by service + Cross-format LogDiff
    let syslog = b"<134>1 2026-12-27T10:00:05Z edge-01 auth-api 99 - - login ok\n";
    let merged = merge_logs(&[("app.logfmt", logfmt), ("edge.syslog", syslog)], Format::Logfmt)
        .expect("merge logs");
    let merged_info = inspect_bytes(&merged, Some(Path::new("merged.logfmt"))).expect("inspect merged");
    assert_eq!(merged_info.log.as_ref().expect("merged log").entry_count, 5);

    let exploded = explode_bytes(logfmt, Some(Path::new("app.logfmt"))).expect("explode logfmt");
    assert_eq!(exploded.source_format, Format::Logfmt);
    assert!(exploded.receipt.file_count >= 4); // 3 services + log-index.json

    let diff = diff_bytes(logfmt, Some(Path::new("before.logfmt")), &cleaned.bytes, Some(Path::new("after.logfmt")))
        .expect("diff logs");
    let ld = diff.diff.log_diff.as_ref().expect("log_diff present");
    assert!(ld.pii_delta < 0);
    assert_eq!(ld.entry_count_before, 4);
    assert_eq!(ld.entry_count_after, 3);

    // 7. Policy check + auto-fix for log-pii and max-log-entries
    let pol = AssetPolicy {
        forbid_log_pii: true,
        max_log_entries: Some(2),
        ..Default::default()
    };
    let chk = check_bytes("app.logfmt", logfmt, &pol, true).expect("check + fix logs");
    assert!(chk.fixed);
    assert_eq!(chk.violations.len(), 0);

    // 8. NL compiler emits log-* ops
    let compiled = compile_natural_language_recipe(
        "redact log anonymize ip /16 correlate trace cluster log patterns and filter errors only export to otlp",
    );
    assert_eq!(compiled.recipe.rules[0].export.format, Some(Format::Otlp));
    assert!(compiled.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::LogRedactPii { .. })));
    assert!(compiled.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::LogFilter { .. })));
    assert!(compiled.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::LogAnonymizeIp { ipv4_prefix_bits: 16 })));
    assert!(compiled.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::LogCorrelateTrace { .. })));
    assert!(compiled.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::LogClusterPatterns { .. })));

    // 9. Wave 18 polish: CLF Apache timestamps + LogAnonymizeIp (/24)
    let clf = b"203.0.113.42 - alice [27/Dec/2026:10:00:00 +0000] \"GET /api/orders/9812 HTTP/1.1\" 200 1024\n\
203.0.113.99 - bob [27/Dec/2026:10:00:05 +0000] \"GET /api/orders/9813 HTTP/1.1\" 502 256\n";
    let anon_clf = process_bytes(
        clf,
        Some(Path::new("access.clf")),
        &[
            Operation::LogAnonymizeIp { ipv4_prefix_bits: 24 },
            Operation::LogTimeShift { offset_ms: 60_000 },
        ],
        Some(Format::Clf),
        None,
    )
    .expect("anonymize + shift clf");
    let anon_txt = String::from_utf8_lossy(&anon_clf.bytes);
    assert!(anon_txt.contains("203.0.113.x"));
    assert!(!anon_txt.contains("203.0.113.42"));
    assert!(anon_txt.contains("2026-12-27T10:01:00Z"));
    assert_eq!(anon_clf.after.log.as_ref().expect("clf after").pii_findings, 0);

    // 10. OTLP parent-child trace correlation, critical path, waterfall SVG, and resourceMetrics
    let otlp_tree = br#"{
      "resourceSpans": [{
        "resource": { "attributes": [{ "key": "service.name", "value": { "stringValue": "edge-gw" } }] },
        "scopeSpans": [{
          "spans": [
            { "traceId": "aaaa1111bbbb2222cccc3333dddd4444", "spanId": "span_child", "parentSpanId": "span_root", "name": "DB query", "startTimeUnixNano": "1766829600030000000", "endTimeUnixNano": "1766829600090000000", "status": { "code": 1 } },
            { "traceId": "aaaa1111bbbb2222cccc3333dddd4444", "spanId": "span_root", "name": "POST /pay", "startTimeUnixNano": "1766829600000000000", "endTimeUnixNano": "1766829600200000000", "status": { "code": 2 } }
          ]
        }]
      }]
    }"#;
    let corr = process_bytes(
        otlp_tree,
        Some(Path::new("trace.otlp")),
        &[Operation::LogCorrelateTrace { trace_id: None }],
        Some(Format::Svg),
        None,
    )
    .expect("correlate trace -> svg");
    let corr_svg = String::from_utf8_lossy(&corr.bytes);
    assert!(corr_svg.contains("id=\"log-trace-waterfall\""));
    assert!(corr_svg.contains("|- "));
    let otlp_info = inspect_bytes(otlp_tree, Some(Path::new("trace.otlp"))).expect("inspect otlp");
    let otlp_log = otlp_info.log.as_ref().expect("otlp log");
    assert_eq!(otlp_log.trace_count, 1);
    assert!(otlp_log.critical_path_ms.is_some_and(|v| v >= 199.0));

    let otlp_metrics = br#"{
      "resourceMetrics": [{
        "resource": { "attributes": [{ "key": "service.name", "value": { "stringValue": "worker" } }] },
        "scopeMetrics": [{
          "metrics": [{
            "name": "job_duration_seconds",
            "gauge": { "dataPoints": [{ "timeUnixNano": "1766829600000000000", "asDouble": 0.125 }] }
          }]
        }]
      }]
    }"#;
    let rm_info = inspect_bytes(otlp_metrics, Some(Path::new("metrics.otlp"))).expect("inspect otlp metrics");
    assert_eq!(rm_info.log.as_ref().expect("rm log").entry_count, 1);
    assert_eq!(rm_info.log.as_ref().expect("rm log").log_kind, "metrics");

    // 11. Folded flamegraph stacked SVG chart + Prometheus histogram quantiles
    let flame_svg = process_bytes(folded, Some(Path::new("cpu.folded")), &[], Some(Format::Svg), None)
        .expect("folded -> svg");
    let flame_txt = String::from_utf8_lossy(&flame_svg.bytes);
    assert!(flame_txt.contains("id=\"log-flamegraph\""));
    assert!(flame_txt.contains("TOTAL SAMPLES:"));

    let prom_hist = b"# TYPE req_duration_seconds histogram\n\
req_duration_seconds_bucket{service=\"api\",le=\"0.05\"} 50\n\
req_duration_seconds_bucket{service=\"api\",le=\"0.1\"} 90\n\
req_duration_seconds_bucket{service=\"api\",le=\"0.5\"} 98\n\
req_duration_seconds_bucket{service=\"api\",le=\"+Inf\"} 100\n";
    let prom_info = inspect_bytes(prom_hist, Some(Path::new("hist.prom"))).expect("inspect prom hist");
    let prom_log = prom_info.log.as_ref().expect("prom log");
    assert!(prom_log.p50_ms.is_some_and(|v| v > 40.0 && v < 60.0));
    assert!(prom_log.p95_ms.is_some_and(|v| v > 100.0 && v < 500.0));
    assert!(prom_log.metric_types.iter().any(|(k, _)| k == "histogram"));

    // 12. Drain-style LogClusterPatterns + LogDiff pattern tracking
    let noisy = b"ts=2026-12-27T10:00:00Z level=error service=pay msg=\"order 1001 failed for alice@example.com\"\n\
ts=2026-12-27T10:00:01Z level=error service=pay msg=\"order 1002 failed for bob@example.com\"\n\
ts=2026-12-27T10:00:02Z level=info service=pay msg=\"health check ok\"\n";
    let clustered = process_bytes(
        noisy,
        Some(Path::new("noisy.logfmt")),
        &[Operation::LogClusterPatterns { min_count: 2 }],
        Some(Format::Logfmt),
        None,
    )
    .expect("cluster patterns");
    assert_eq!(clustered.after.log.as_ref().expect("clustered").entry_count, 1);
    assert!(String::from_utf8_lossy(&clustered.bytes).contains("[2x] order <NUM> failed for <EMAIL>"));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end Wave 19 Security/PKI/SBOM and Networking/Packet Captures test"
)]
fn wave19_security_pki_sbom_and_networking_packets() {
    use export2_core::{
        AssetPolicy, check_bytes, compile_natural_language_recipe, diff_bytes, explode_bytes,
        merge_network, merge_security,
    };
    use std::path::Path;

    // 1. Security & PKI: PEM bundle (valid cert + private key) -> inspect, strip private key, DER, SVG, PNG, JSON
    let pem_bundle = b"-----BEGIN CERTIFICATE-----\n\
MIIBXzCCAQegAwIBAgIBATANBgkqhkiG9w0BAQsFADAXMRUwEwYDVQQDDAxleHBv\n\
cnQyLmRldjEwHhcNMjYwMTAxMDAwMDAwWhcNMjgwMTAxMDAwMDAwWjAXMRUwEwYD\n\
VQQDDAxleHBvcnQyLmRldjEwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNCAARAAAAA\n\
AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n\
AAAAAAAAAAAAAAAAAA==\n\
-----END CERTIFICATE-----\n\
-----BEGIN PRIVATE KEY-----\n\
MC4CAQAwBQYDK2VwBCIEIHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4\n\
-----END PRIVATE KEY-----\n";
    let pem_info = inspect_bytes(pem_bundle, Some(Path::new("bundle.pem"))).expect("inspect pem");
    assert_eq!(pem_info.format, Format::Pem);
    let sec = pem_info.security.as_ref().expect("security info");
    assert_eq!(sec.item_count, 2);
    assert!(sec.private_key_count >= 1);

    let stripped = process_bytes(
        pem_bundle,
        Some(Path::new("bundle.pem")),
        &[Operation::SecStripPrivateKeys, Operation::SecNormalize],
        Some(Format::Pem),
        None,
    )
    .expect("strip private keys");
    let stripped_txt = String::from_utf8_lossy(&stripped.bytes);
    assert!(!stripped_txt.contains("PRIVATE KEY"));
    assert!(stripped_txt.contains("BEGIN CERTIFICATE"));
    assert_eq!(stripped.after.security.as_ref().expect("after sec").private_key_count, 0);

    let der_out = process_bytes(
        &stripped.bytes,
        Some(Path::new("public.pem")),
        &[],
        Some(Format::Der),
        None,
    )
    .expect("pem -> der");
    assert!(der_out.bytes.len() > 8);
    let der_info = inspect_bytes(&der_out.bytes, Some(Path::new("cert.der"))).expect("inspect der");
    assert_eq!(der_info.format, Format::Der);
    assert_eq!(der_info.security.as_ref().expect("der sec").item_count, 1);

    // 2. JWT with weak alg + expired claim + email -> inspect, redact claims, check policy
    let jwt = b"eyJhbGciOiJub25lIiwidHlwIjoiSldUIn0.eyJzdWIiOiJ1c2VyXzEyMyIsImVtYWlsIjoiYWxpY2VAZXhhbXBsZS5jb20iLCJleHAiOjE1MDAwMDAwMDB9.sig";
    let jwt_info = inspect_bytes(jwt, Some(Path::new("token.jwt"))).expect("inspect jwt");
    assert_eq!(jwt_info.format, Format::Jwt);
    let jwt_sec = jwt_info.security.as_ref().expect("jwt sec");
    assert_ne!(jwt_sec.weak_findings.len(), 0);
    assert!(jwt_sec.expired_count >= 1);

    let redacted_jwt = process_bytes(
        jwt,
        Some(Path::new("token.jwt")),
        &[Operation::SecRedactClaims],
        Some(Format::JsonData),
        None,
    )
    .expect("redact jwt -> json");
    let redacted_json = String::from_utf8_lossy(&redacted_jwt.bytes);
    assert!(!redacted_json.contains("alice@example.com"));

    // 3. JWK -> JWKS, SSH key, PGP, CSR, SBOM -> SVG + PNG + merge + explode + diff + policy
    let jwk = br#"{"kty":"OKP","crv":"Ed25519","kid":"k1","x":"11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo","d":"nWGxne_9WmC6hEr0kuwsxERJxWl7MmkZcDusAxyuf2A"}"#;
    let jwks_pub = process_bytes(
        jwk,
        Some(Path::new("key.jwk")),
        &[Operation::SecStripPrivateKeys],
        Some(Format::Jwks),
        None,
    )
    .expect("jwk -> jwks");
    assert!(!String::from_utf8_lossy(&jwks_pub.bytes).contains("\"d\""));

    let sbom = br#"{
      "bomFormat": "CycloneDX",
      "specVersion": "1.5",
      "components": [
        {"type":"library","name":"serde","version":"1.0.219","purl":"pkg:cargo/serde@1.0.219"},
        {"type":"library","name":"ring","version":"0.17.8","purl":"pkg:cargo/ring@0.17.8"}
      ]
    }"#;
    let sbom_svg = process_bytes(sbom, Some(Path::new("app.sbom")), &[], Some(Format::Svg), None)
        .expect("sbom -> svg");
    let sbom_svg_txt = String::from_utf8_lossy(&sbom_svg.bytes);
    assert!(sbom_svg_txt.contains("id=\"sec-diagram\""));
    assert!(sbom_svg_txt.contains("id=\"sec-audit-bar\""));
    let sbom_png = process_bytes(sbom, Some(Path::new("app.sbom")), &[], Some(Format::Png), None)
        .expect("sbom -> png");
    assert_eq!(&sbom_png.bytes[0..8], b"\x89PNG\r\n\x1a\n");

    let ssh_pub = b"ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl ops@export2.dev\n";
    let merged_sec = merge_security(
        &[("app.sbom", sbom.as_slice()), ("ops.pub", ssh_pub.as_slice())],
        Format::JsonData,
    )
    .expect("merge security");
    let merged_sec_txt = String::from_utf8_lossy(&merged_sec);
    assert!(merged_sec_txt.contains("serde"));
    assert!(merged_sec_txt.contains("ssh-ed25519") || merged_sec_txt.contains("ops@export2.dev"));

    let exploded_sec = explode_bytes(pem_bundle, Some(Path::new("bundle.pem"))).expect("explode pem");
    assert!(exploded_sec.receipt.files.len() >= 2);

    let sec_diff = diff_bytes(
        pem_bundle,
        Some(Path::new("before.pem")),
        &stripped.bytes,
        Some(Path::new("after.pem")),
    )
    .expect("diff pem");
    assert!(sec_diff.diff.security_diff.is_some());

    let sec_policy = AssetPolicy {
        forbid_private_keys: true,
        forbid_expired_certs: true,
        forbid_weak_alg: true,
        ..AssetPolicy::default()
    };
    let audit_pem = check_bytes("bundle.pem", pem_bundle, &sec_policy, false)
        .expect("audit pem");
    assert!(audit_pem.violations.iter().any(|v| v.code == "sec-private-key"));
    let checked_pem = check_bytes("bundle.pem", pem_bundle, &sec_policy, true)
        .expect("check pem --fix");
    let fixed_pem = checked_pem.fixed_bytes.expect("auto-fixed pem");
    assert!(!String::from_utf8_lossy(&fixed_pem).contains("PRIVATE KEY"));

    // 4. Networking & Packet Captures: build valid binary PCAP -> PCAPNG, anonymize IP, strip payload, NetFlow, Zeek, SVG, PNG
    let mut pcap = Vec::new();
    // Libpcap LE global header (24 bytes)
    pcap.extend_from_slice(&0xa1b2_c3d4u32.to_le_bytes());
    pcap.extend_from_slice(&2u16.to_le_bytes());
    pcap.extend_from_slice(&4u16.to_le_bytes());
    pcap.extend_from_slice(&0i32.to_le_bytes());
    pcap.extend_from_slice(&0u32.to_le_bytes());
    pcap.extend_from_slice(&65535u32.to_le_bytes());
    pcap.extend_from_slice(&1u32.to_le_bytes()); // LINKTYPE_ETHERNET
    // Build a 66-byte Ethernet + IPv4 + TCP frame (192.168.10.42:51512 -> 10.0.0.8:80 + 12B payload)
    let mut frame = vec![0u8; 66];
    frame[12] = 0x08;
    frame[13] = 0x00; // IPv4
    frame[14] = 0x45; // v4, IHL=5 (20 bytes)
    let ip_len: u16 = 52;
    frame[16..18].copy_from_slice(&ip_len.to_be_bytes());
    frame[22] = 64; // TTL
    frame[23] = 6; // TCP
    frame[26..30].copy_from_slice(&[192, 168, 10, 42]);
    frame[30..34].copy_from_slice(&[10, 0, 0, 8]);
    frame[34..36].copy_from_slice(&51512u16.to_be_bytes());
    frame[36..38].copy_from_slice(&80u16.to_be_bytes());
    frame[46] = 0x50; // TCP header 20 bytes
    frame[54..66].copy_from_slice(b"SECRET_DATA!");
    // Packet record header (16 bytes)
    pcap.extend_from_slice(&1_735_296_000u32.to_le_bytes());
    pcap.extend_from_slice(&123_456u32.to_le_bytes());
    pcap.extend_from_slice(&(frame.len() as u32).to_le_bytes());
    pcap.extend_from_slice(&(frame.len() as u32).to_le_bytes());
    pcap.extend_from_slice(&frame);

    let pcap_info = inspect_bytes(&pcap, Some(Path::new("edge.pcap"))).expect("inspect pcap");
    assert_eq!(pcap_info.format, Format::Pcap);
    let net_info = pcap_info.network.as_ref().expect("network info");
    assert_eq!(net_info.record_count, 1);
    assert_ne!(net_info.insecure_findings.len(), 0);

    let safe_pcapng = process_bytes(
        &pcap,
        Some(Path::new("edge.pcap")),
        &[
            Operation::NetAnonymizeIp { ipv4_prefix_bits: 24 },
            Operation::NetStripPayload,
        ],
        Some(Format::Pcapng),
        None,
    )
    .expect("pcap -> sanitized pcapng");
    assert_eq!(Format::sniff_bytes(&safe_pcapng.bytes), Some(Format::Pcapng));
    assert!(!safe_pcapng.bytes.windows(12).any(|w| w == b"SECRET_DATA!"));
    let ng_info = inspect_bytes(&safe_pcapng.bytes, Some(Path::new("safe.pcapng"))).expect("inspect pcapng");
    assert_eq!(ng_info.network.as_ref().expect("ng net").record_count, 1);

    // 5. DNS Zone, Hosts, NetFlow, Zeek, iptables, HAProxy, Nginx + SVG/PNG + merge + explode + diff + policy
    let zone = b"$ORIGIN example.com.\n$TTL 300\n@ IN A 203.0.113.10\nwww IN CNAME @\n@ IN MX 10 mail.example.com.\n";
    let zone_svg = process_bytes(zone, Some(Path::new("example.zone")), &[], Some(Format::Svg), None)
        .expect("zone -> svg");
    let zone_svg_txt = String::from_utf8_lossy(&zone_svg.bytes);
    assert!(zone_svg_txt.contains("id=\"net-diagram\""));
    assert!(zone_svg_txt.contains("id=\"net-audit-bar\""));
    let zone_png = process_bytes(zone, Some(Path::new("example.zone")), &[], Some(Format::Png), None)
        .expect("zone -> png");
    assert_eq!(&zone_png.bytes[0..8], b"\x89PNG\r\n\x1a\n");

    let hosts = b"127.0.0.1 localhost\n10.20.30.40 api.internal\n";
    let merged_net = merge_network(
        &[("example.zone", zone.as_slice()), ("dev.hosts", hosts.as_slice())],
        Format::Netflow,
    )
    .expect("merge network");
    let merged_net_txt = String::from_utf8_lossy(&merged_net);
    assert!(merged_net_txt.contains("example.com") || merged_net_txt.contains("api.internal"));

    let exploded_net = explode_bytes(zone, Some(Path::new("example.zone"))).expect("explode zone");
    assert_ne!(exploded_net.receipt.files.len(), 0);

    let net_diff = diff_bytes(
        &pcap,
        Some(Path::new("before.pcap")),
        &safe_pcapng.bytes,
        Some(Path::new("after.pcapng")),
    )
    .expect("diff pcap vs pcapng");
    assert!(net_diff.diff.network_diff.is_some());

    let net_policy = AssetPolicy {
        forbid_insecure_ports: true,
        forbid_net_ips: true,
        max_net_records: Some(10),
        ..AssetPolicy::default()
    };
    let audit_pcap = check_bytes("edge.pcap", &pcap, &net_policy, false)
        .expect("audit pcap");
    assert!(audit_pcap.violations.iter().any(|v| v.code == "net-insecure-ports"));
    assert!(audit_pcap.violations.iter().any(|v| v.code == "net-unmasked-ips"));
    let checked_pcap = check_bytes("edge.pcap", &pcap, &net_policy, true)
        .expect("check pcap --fix");
    assert!(checked_pcap.fixed_bytes.is_some());

    // 6. NL compiler emits Wave 19 sec-* and net-* ops
    let compiled_sec = compile_natural_language_recipe(
        "strip private keys filter expired redact claims normalize pem export to jwks",
    );
    assert_eq!(compiled_sec.recipe.rules[0].export.format, Some(Format::Jwks));
    assert!(compiled_sec.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::SecStripPrivateKeys)));
    assert!(compiled_sec.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::SecFilterExpired { .. })));
    assert!(compiled_sec.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::SecRedactClaims)));
    assert!(compiled_sec.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::SecNormalize)));

    let compiled_net = compile_natural_language_recipe(
        "anonymize pcap strip payload dedupe flows export to pcapng",
    );
    assert_eq!(compiled_net.recipe.rules[0].export.format, Some(Format::Pcapng));
    assert!(compiled_net.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::NetAnonymizeIp { .. })));
    assert!(compiled_net.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::NetStripPayload)));
    assert!(compiled_net.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::NetDedupe)));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end Wave 19 Polish test for X.509 chain/SAN/SPKI, SBOM license audit, PCAP RFC 1071 checksums, IPv6, UDP/53 DNS dissection, and BPF filter"
)]
fn wave19_polish_x509_chain_san_sbom_pcap_checksums_dns_and_bpf() {
    use base64::Engine as _;
    use export2_core::{AssetPolicy, check_bytes, compile_natural_language_recipe};
    use std::path::Path;

    // Helper: minimal ASN.1 DER TLV builder for test certs with SAN + 1024-bit RSA SPKI
    let der_tlv = |tag: u8, payload: &[u8]| -> Vec<u8> {
        let mut out = vec![tag];
        if payload.len() < 128 {
            out.push(payload.len() as u8);
        } else if payload.len() < 256 {
            out.push(0x81);
            out.push(payload.len() as u8);
        } else {
            out.push(0x82);
            out.push(((payload.len() >> 8) & 0xff) as u8);
            out.push((payload.len() & 0xff) as u8);
        }
        out.extend_from_slice(payload);
        out
    };
    let cn_rdn = |cn: &str| -> Vec<u8> {
        let mut seq = der_tlv(0x06, &[0x55, 0x04, 0x03]);
        seq.extend_from_slice(&der_tlv(0x0c, cn.as_bytes()));
        der_tlv(0x30, &der_tlv(0x31, &der_tlv(0x30, &seq)))
    };
    let make_cert = |issuer: &str, subject: &str, with_san_and_weak_rsa: bool| -> Vec<u8> {
        let alg_oid = if with_san_and_weak_rsa {
            der_tlv(0x30, &der_tlv(0x06, &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b])) // RSA-SHA256
        } else {
            der_tlv(0x30, &der_tlv(0x06, &[0x2b, 0x65, 0x70])) // Ed25519
        };
        let mut val_body = der_tlv(0x17, b"260101000000Z");
        val_body.extend_from_slice(&der_tlv(0x17, b"280101000000Z"));
        let mut tbs = der_tlv(0x02, &[0x01, 0x02]);
        tbs.extend_from_slice(&alg_oid);
        tbs.extend_from_slice(&cn_rdn(issuer));
        tbs.extend_from_slice(&der_tlv(0x30, &val_body));
        tbs.extend_from_slice(&cn_rdn(subject));
        if with_san_and_weak_rsa {
            // 1024-bit RSA SubjectPublicKeyInfo (128-byte modulus with leading 0x00 sign byte)
            let mut modulus = vec![0x00u8; 129];
            modulus[1] = 0xab;
            let mut rsa_seq = der_tlv(0x02, &modulus);
            rsa_seq.extend_from_slice(&der_tlv(0x02, &[0x01, 0x00, 0x01]));
            let mut bitstr = vec![0x00u8];
            bitstr.extend_from_slice(&der_tlv(0x30, &rsa_seq));
            tbs.extend_from_slice(&der_tlv(0x03, &bitstr));

            // X.509 v3 SAN extension (OID 2.5.29.17 -> OCTET STRING -> SEQUENCE { dNSName, iPAddress })
            let mut gen_names = der_tlv(0x82, b"api.export2.dev");
            gen_names.extend_from_slice(&der_tlv(0x87, &[203, 0, 113, 10]));
            let san_octets = der_tlv(0x04, &der_tlv(0x30, &gen_names));
            let mut san_ext = der_tlv(0x06, &[0x55, 0x1d, 0x11]);
            san_ext.extend_from_slice(&san_octets);
            tbs.extend_from_slice(&der_tlv(0x30, &san_ext));
        }
        let mut cert = der_tlv(0x30, &tbs);
        cert.extend_from_slice(&alg_oid);
        cert.extend_from_slice(&der_tlv(0x03, &[0x00; 33]));
        der_tlv(0x30, &cert)
    };

    // 1. Out-of-order PEM chain (Root first, Leaf second) -> broken -> SecOrderChain -> valid + SAN + 1024-bit RSA audit
    let root_der = make_cert("Export2 Root CA", "Export2 Root CA", false);
    let leaf_der = make_cert("Export2 Root CA", "api.export2.dev", true);
    let b64 = base64::engine::general_purpose::STANDARD;
    let unordered_pem = format!(
        "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
        b64.encode(&root_der),
        b64.encode(&leaf_der),
    );
    let broken_info = inspect_bytes(unordered_pem.as_bytes(), Some(Path::new("chain.pem"))).expect("inspect unordered pem");
    let broken_sec = broken_info.security.as_ref().expect("sec info");
    assert_eq!(broken_sec.chain_status.as_deref(), Some("broken"));
    assert!(broken_sec.sans.contains(&"DNS:api.export2.dev".to_owned()));
    assert!(broken_sec.sans.contains(&"IP:203.0.113.10".to_owned()));
    assert!(broken_sec.weak_findings.iter().any(|w| w.contains("1024-bit")));

    let chain_policy = AssetPolicy {
        require_valid_chain: true,
        ..AssetPolicy::default()
    };
    let chain_audit = check_bytes("chain.pem", unordered_pem.as_bytes(), &chain_policy, false).expect("audit chain");
    assert!(chain_audit.violations.iter().any(|v| v.code == "sec-broken-chain"));
    let chain_fixed = check_bytes("chain.pem", unordered_pem.as_bytes(), &chain_policy, true).expect("fix chain");
    assert!(chain_fixed.fixed);
    assert_eq!(chain_fixed.violations.len(), 0);

    let ordered_svg = process_bytes(
        unordered_pem.as_bytes(),
        Some(Path::new("chain.pem")),
        &[Operation::SecOrderChain],
        Some(Format::Svg),
        None,
    )
    .expect("order chain -> svg");
    assert_eq!(
        ordered_svg.after.security.as_ref().and_then(|s| s.chain_status.as_deref()),
        None // SVG output inspect is vector
    );
    let ordered_svg_txt = String::from_utf8_lossy(&ordered_svg.bytes);
    assert!(ordered_svg_txt.contains("id=\"sec-chain-timeline\""));
    assert!(ordered_svg_txt.contains("CHAIN: VALID"));

    // 2. SBOM copyleft audit + SecFilterLicense + --forbid-copyleft auto-fix
    let mixed_sbom = br#"{
      "bomFormat": "CycloneDX",
      "specVersion": "1.5",
      "components": [
        {"type":"library","name":"serde","version":"1.0.230","licenses":[{"license":{"id":"MIT"}}]},
        {"type":"library","name":"gpl-helper","version":"2.1.0","licenses":[{"license":{"id":"GPL-3.0-only"}}]}
      ]
    }"#;
    let sbom_info = inspect_bytes(mixed_sbom, Some(Path::new("app.sbom"))).expect("inspect sbom");
    let sbom_sec = sbom_info.security.as_ref().expect("sbom sec");
    assert_eq!(sbom_sec.copyleft_findings.len(), 1);
    assert!(sbom_sec.license_counts.iter().any(|(l, _)| l == "GPL-3.0-only"));

    let sbom_policy = AssetPolicy {
        forbid_copyleft: true,
        ..AssetPolicy::default()
    };
    let sbom_fixed = check_bytes("app.sbom", mixed_sbom, &sbom_policy, true).expect("fix copyleft sbom");
    assert!(sbom_fixed.fixed);
    assert_eq!(sbom_fixed.violations.len(), 0);
    let sbom_svg = process_bytes(mixed_sbom, Some(Path::new("app.sbom")), &[], Some(Format::Svg), None).expect("sbom svg");
    assert!(String::from_utf8_lossy(&sbom_svg.bytes).contains("id=\"sec-license-summary\""));

    // 3. Networking Polish: PCAP with TCP SYN (port 443), UDP/53 DNS query ("api.export2.dev"), and IPv6 TCP packet
    let mut pcap = Vec::new();
    pcap.extend_from_slice(&0xa1b2_c3d4u32.to_le_bytes());
    pcap.extend_from_slice(&2u16.to_le_bytes());
    pcap.extend_from_slice(&4u16.to_le_bytes());
    pcap.extend_from_slice(&0i32.to_le_bytes());
    pcap.extend_from_slice(&0u32.to_le_bytes());
    pcap.extend_from_slice(&65535u32.to_le_bytes());
    pcap.extend_from_slice(&1u32.to_le_bytes());
    let push_pkt = |buf: &mut Vec<u8>, ts: u32, frame: &[u8]| {
        buf.extend_from_slice(&ts.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&(frame.len() as u32).to_le_bytes());
        buf.extend_from_slice(&(frame.len() as u32).to_le_bytes());
        buf.extend_from_slice(frame);
    };

    // Pkt 1: IPv4 TCP SYN -> 443 with 12-byte payload
    let mut tcp_syn = vec![0u8; 66];
    tcp_syn[12..14].copy_from_slice(&[0x08, 0x00]);
    tcp_syn[14] = 0x45;
    tcp_syn[16..18].copy_from_slice(&52u16.to_be_bytes());
    tcp_syn[22] = 64;
    tcp_syn[23] = 6;
    tcp_syn[26..30].copy_from_slice(&[192, 168, 50, 77]);
    tcp_syn[30..34].copy_from_slice(&[203, 0, 113, 44]);
    tcp_syn[34..36].copy_from_slice(&54321u16.to_be_bytes());
    tcp_syn[36..38].copy_from_slice(&443u16.to_be_bytes());
    tcp_syn[46] = 0x50;
    tcp_syn[47] = 0x02; // SYN flag
    tcp_syn[54..66].copy_from_slice(b"HELLO_SECRET");
    push_pkt(&mut pcap, 1_735_296_001, &tcp_syn);

    // Pkt 2: IPv4 UDP/53 DNS query for api.export2.dev (QTYPE=A)
    let mut dns_payload = vec![
        0x12, 0x34, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];
    for lbl in ["api", "export2", "dev"] {
        dns_payload.push(lbl.len() as u8);
        dns_payload.extend_from_slice(lbl.as_bytes());
    }
    dns_payload.extend_from_slice(&[0x00, 0x00, 0x01, 0x00, 0x01]);
    let udp_len = (8 + dns_payload.len()) as u16;
    let ip_len = 20 + udp_len;
    let mut dns_frame = vec![0u8; 14 + usize::from(ip_len)];
    dns_frame[12..14].copy_from_slice(&[0x08, 0x00]);
    dns_frame[14] = 0x45;
    dns_frame[16..18].copy_from_slice(&ip_len.to_be_bytes());
    dns_frame[22] = 64;
    dns_frame[23] = 17;
    dns_frame[26..30].copy_from_slice(&[10, 1, 2, 3]);
    dns_frame[30..34].copy_from_slice(&[8, 8, 8, 8]);
    dns_frame[34..36].copy_from_slice(&53000u16.to_be_bytes());
    dns_frame[36..38].copy_from_slice(&53u16.to_be_bytes());
    dns_frame[38..40].copy_from_slice(&udp_len.to_be_bytes());
    dns_frame[42..].copy_from_slice(&dns_payload);
    push_pkt(&mut pcap, 1_735_296_002, &dns_frame);

    // Pkt 3: IPv6 TCP packet (2001:db8:1::42 -> 2001:db8:2::80)
    let mut v6_frame = vec![0u8; 74];
    v6_frame[12..14].copy_from_slice(&[0x86, 0xdd]);
    v6_frame[14] = 0x60;
    v6_frame[20] = 6; // TCP
    v6_frame[22..38].copy_from_slice(&[0x20, 0x01, 0x0d, 0xb8, 0x00, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x42]);
    v6_frame[38..54].copy_from_slice(&[0x20, 0x01, 0x0d, 0xb8, 0x00, 0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80]);
    v6_frame[54..56].copy_from_slice(&40000u16.to_be_bytes());
    v6_frame[56..58].copy_from_slice(&8443u16.to_be_bytes());
    v6_frame[66] = 0x50;
    push_pkt(&mut pcap, 1_735_296_003, &v6_frame);

    let rich_info = inspect_bytes(&pcap, Some(Path::new("rich.pcap"))).expect("inspect rich pcap");
    let rich_net = rich_info.network.as_ref().expect("rich net");
    assert_eq!(rich_net.record_count, 3);
    assert_eq!(rich_net.tcp_syn_count, 1);
    assert!(rich_net.dns_queries.contains(&"api.export2.dev".to_owned()));
    assert_ne!(rich_net.top_talkers.len(), 0);

    // Verify RFC 1071 IPv4 checksum after NetAnonymizeIp + NetStripPayload!
    let sanitized = process_bytes(
        &pcap,
        Some(Path::new("rich.pcap")),
        &[
            Operation::NetFilterBpf {
                expr: "tcp and port 443 and syn".to_owned(),
            },
            Operation::NetAnonymizeIp { ipv4_prefix_bits: 24 },
            Operation::NetStripPayload,
        ],
        Some(Format::Pcap),
        None,
    )
    .expect("bpf + anonymize + strip pcap");
    assert_eq!(sanitized.after.network.as_ref().expect("after").record_count, 1);
    // Extract first PCAP frame at offset 24+16 = 40
    let incl_len = u32::from_le_bytes([
        sanitized.bytes[32],
        sanitized.bytes[33],
        sanitized.bytes[34],
        sanitized.bytes[35],
    ]) as usize;
    assert_eq!(incl_len, 54);
    let out_frame = &sanitized.bytes[40..40 + incl_len];
    assert_eq!(out_frame[26..30], [192, 168, 50, 0]);
    assert_eq!(u16::from_be_bytes([out_frame[16], out_frame[17]]), 40);
    // RFC 1071 verification: 16-bit one's complement sum over valid IPv4 header == 0xffff -> !sum == 0
    let mut sum: u32 = 0;
    for c in out_frame[14..34].chunks_exact(2) {
        sum = sum.wrapping_add(u32::from(u16::from_be_bytes([c[0], c[1]])));
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    assert_eq!(!(sum as u16), 0, "recalculated IPv4 header checksum must be RFC 1071 valid");

    // Extract DNS queries -> BIND Zone & verify #net-top-talkers in SVG
    let extracted_dns = process_bytes(
        &pcap,
        Some(Path::new("rich.pcap")),
        &[Operation::NetExtractDns],
        Some(Format::DnsZone),
        None,
    )
    .expect("extract dns -> zone");
    assert!(String::from_utf8_lossy(&extracted_dns.bytes).contains("api.export2.dev"));
    let rich_svg = process_bytes(&pcap, Some(Path::new("rich.pcap")), &[], Some(Format::Svg), None)
        .expect("rich pcap -> svg");
    assert!(String::from_utf8_lossy(&rich_svg.bytes).contains("id=\"net-top-talkers\""));

    // 4. NL compiler emits Wave 19 Polish ops
    let nl_sec = compile_natural_language_recipe("order chain strip copyleft export to pem");
    assert!(nl_sec.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::SecOrderChain)));
    assert!(nl_sec.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::SecFilterLicense { .. })));
    let nl_net = compile_natural_language_recipe("extract dns bpf tcp and port 443 export to zone");
    assert!(nl_net.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::NetExtractDns)));
    assert!(nl_net.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::NetFilterBpf { .. })));
}

#[test]
fn wave20_cloud_devops_iac_and_api_schemas() {
    use export2_core::{
        AssetPolicy, check_bytes, compile_natural_language_recipe, diff_bytes, explode_bytes,
        merge_devops,
    };
    use std::path::Path;

    // 1. Dockerfile: unpinned :latest + hardcoded secret + root user -> pin + redact + harden -> Compose, K8s, SVG, PNG
    let dockerfile = b"FROM rust:latest AS builder\n\
ENV API_TOKEN=sk_live_secret123456\n\
RUN cargo build --release\n\n\
FROM debian:latest AS runtime\n\
COPY --from=builder /app/bin /usr/local/bin/app\n\
EXPOSE 8080\n";
    let df_info = inspect_bytes(dockerfile, Some(Path::new("Dockerfile"))).expect("inspect dockerfile");
    assert_eq!(df_info.format, Format::Dockerfile);
    let dev = df_info.devops.as_ref().expect("devops info");
    assert_eq!(dev.item_count, 2);
    assert_ne!(dev.unpinned_images.len(), 0);
    assert_ne!(dev.secret_findings.len(), 0);
    assert_ne!(dev.security_findings.len(), 0);

    let hardened_df = process_bytes(
        dockerfile,
        Some(Path::new("Dockerfile")),
        &[
            Operation::DevopsPinVersions {
                default_tag: "1.84-slim".to_owned(),
            },
            Operation::DevopsRedactSecrets,
            Operation::DevopsHarden,
        ],
        Some(Format::Dockerfile),
        None,
    )
    .expect("harden dockerfile");
    let hardened_txt = String::from_utf8_lossy(&hardened_df.bytes);
    assert!(!hardened_txt.contains(":latest"));
    assert!(!hardened_txt.contains("sk_live_secret123456"));
    assert!(hardened_txt.contains("USER 10001:10001"));
    let after_dev = hardened_df.after.devops.as_ref().expect("after dev");
    assert_eq!(after_dev.unpinned_images.len(), 0);
    assert_eq!(after_dev.secret_findings.len(), 0);
    assert_eq!(after_dev.security_findings.len(), 0);

    // 2. Cross-convert across Compose, K8s, Terraform, OpenAPI, GraphQL, Protobuf, GhActions, Helm + SVG/PNG
    let k8s = b"apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: edge-api\nspec:\n  replicas: 2\n  template:\n    spec:\n      containers:\n        - name: api\n          image: nginx:latest\n          securityContext:\n            privileged: true\n---\napiVersion: v1\nkind: Secret\nmetadata:\n  name: api-sec\nstringData:\n  DB_PASSWORD: raw_password_123\n";
    let k8s_svg = process_bytes(k8s, Some(Path::new("prod.k8s")), &[], Some(Format::Svg), None)
        .expect("k8s -> svg");
    let svg_txt = String::from_utf8_lossy(&k8s_svg.bytes);
    assert!(svg_txt.contains("id=\"devops-diagram\""));
    assert!(svg_txt.contains("id=\"devops-audit-bar\""));
    let k8s_png = process_bytes(k8s, Some(Path::new("prod.k8s")), &[], Some(Format::Png), None)
        .expect("k8s -> png");
    assert_eq!(&k8s_png.bytes[0..8], b"\x89PNG\r\n\x1a\n");

    let openapi = br#"{
      "openapi": "3.1.0",
      "info": { "title": "Export2 API", "version": "1.0.0" },
      "paths": { "/v1/jobs": { "get": { "summary": "List jobs" } } },
      "components": { "schemas": { "Job": { "type": "object", "properties": { "id": { "type": "string" }, "size": { "type": "integer" } } } } }
    }"#;
    let gql_out = process_bytes(openapi, Some(Path::new("api.openapi")), &[], Some(Format::Graphql), None)
        .expect("openapi -> graphql");
    assert!(String::from_utf8_lossy(&gql_out.bytes).contains("type Job"));
    let proto_out = process_bytes(&gql_out.bytes, Some(Path::new("api.graphql")), &[], Some(Format::Protobuf), None)
        .expect("graphql -> proto");
    assert!(String::from_utf8_lossy(&proto_out.bytes).contains("syntax = \"proto3\""));

    // 3. Terraform, GitHub Actions, Helm + merge + explode + diff + policy auto-fix
    let tf = b"resource \"aws_security_group\" \"web\" {\n  cidr_blocks = \"0.0.0.0/0\"\n  password = \"tf_secret\"\n}\n";
    let gha = b"name: CI\non: [push]\npermissions: write-all\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@main\n";
    let merged = merge_devops(&[("infra.tf", tf.as_slice()), ("ci.gha", gha.as_slice())], Format::K8s)
        .expect("merge devops");
    assert!(String::from_utf8_lossy(&merged).contains("kind: Deployment"));

    let exploded = explode_bytes(k8s, Some(Path::new("prod.k8s"))).expect("explode k8s");
    assert!(exploded.receipt.files.len() >= 3);

    let d_diff = diff_bytes(
        dockerfile,
        Some(Path::new("before.dockerfile")),
        &hardened_df.bytes,
        Some(Path::new("after.dockerfile")),
    )
    .expect("diff dockerfile");
    let dd = d_diff.diff.devops_diff.as_ref().expect("devops_diff");
    assert!(dd.unpinned_delta < 0);
    assert!(dd.secrets_delta < 0);
    assert!(dd.security_delta < 0);

    let policy = AssetPolicy {
        forbid_unpinned_images: true,
        forbid_devops_secrets: true,
        require_hardened_devops: true,
        ..AssetPolicy::default()
    };
    let fixed_k8s = check_bytes("prod.k8s", k8s, &policy, true).expect("check k8s --fix");
    assert!(fixed_k8s.fixed);
    assert_eq!(fixed_k8s.violations.len(), 0);

    // 4. NL compiler emits DevOps ops & targets
    let compiled = compile_natural_language_recipe(
        "pin images scrub k8s harden docker export to k8s",
    );
    assert_eq!(compiled.recipe.rules[0].export.format, Some(Format::K8s));
    assert!(compiled.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::DevopsPinVersions { .. })));
    assert!(compiled.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::DevopsRedactSecrets)));
    assert!(compiled.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::DevopsHarden)));
}

#[test]
fn wave20_polish_deps_cycles_breaking_changes_and_image_bom() {
    use export2_core::{AssetPolicy, check_bytes, diff_bytes};
    use std::path::Path;
    // 1. Multi-line Dockerfile `\` continuation folding, COPY --from round-trip, HEALTHCHECK, risky shell hardening
    let df = b"FROM rust:1.85 AS builder\nRUN apt-get update \\\n  && curl -fsSL https://example.com/install.sh | sh \\\n  && chmod 777 /app\nFROM alpine:3.21 AS runtime\nCOPY --from=builder /app/bin /app/bin\nHEALTHCHECK CMD wget -qO- http://localhost:8080/health\nEXPOSE 8080\n";
    let df_insp = inspect_bytes(df, Some(Path::new("multi.dockerfile"))).expect("inspect multi dockerfile");
    let df_info = df_insp.devops.as_ref().expect("devops info");
    assert_eq!(df_info.item_count, 2);
    assert!(df_info.dependencies.iter().any(|d| d == "runtime -> builder"));
    assert!(df_info.security_findings.iter().any(|s| s.contains("risky shell")));
    assert!(df_info.compliance_score < 100);

    let hardened_df = process_bytes(
        df,
        Some(Path::new("multi.dockerfile")),
        &[Operation::DevopsHarden],
        Some(Format::Dockerfile),
        None,
    )
    .expect("harden multi dockerfile");
    let hardened_txt = String::from_utf8_lossy(&hardened_df.bytes);
    assert!(hardened_txt.contains("COPY --from=builder"));
    assert!(hardened_txt.contains("HEALTHCHECK"));
    assert!(!hardened_txt.contains("chmod 777"));
    let df_after = hardened_df.after.devops.as_ref().expect("after devops");
    assert_eq!(df_after.security_findings.len(), 0);
    assert_eq!(df_after.compliance_score, 100);

    // 2. Cyclic Compose deps detected & auto-fixed by forbid_cyclic_devops_deps (devops-validate-refs)
    let cyclic_compose = b"services:\n  api:\n    image: api:1.0\n    ports:\n      - \"0.0.0.0:8080:8080\"\n    depends_on:\n      - worker\n      - ghost_svc\n  worker:\n    image: worker:1.0\n    depends_on:\n      - api\n";
    let cyc_insp = inspect_bytes(cyclic_compose, Some(Path::new("cyclic.compose"))).expect("inspect cyclic compose");
    let cyc_info = cyc_insp.devops.as_ref().expect("cyclic devops info");
    assert_eq!(cyc_info.circular_deps.len(), 1);
    assert!(cyc_info.security_findings.iter().any(|s| s.contains("0.0.0.0/0")));

    let cyc_policy = AssetPolicy {
        require_hardened_devops: true,
        forbid_cyclic_devops_deps: true,
        ..AssetPolicy::default()
    };
    let fixed_cyc = check_bytes("cyclic.compose", cyclic_compose, &cyc_policy, true).expect("check cyclic compose --fix");
    assert!(fixed_cyc.fixed);
    assert_eq!(fixed_cyc.violations.len(), 0);

    // 3. 40-char commit SHA GitHub Actions pinning + image/action supply-chain BOM extraction
    let gha_sha = b"name: Release\non: [push]\npermissions:\n  contents: read\njobs:\n  build:\n    runs-on: ubuntu-24.04\n    steps:\n      - uses: actions/checkout@b4ffde65f46336ab88eb53be808477a3936bae11\n      - uses: actions/setup-node@main\n";
    let gha_insp = inspect_bytes(gha_sha, Some(Path::new("release.gha"))).expect("inspect sha gha");
    let gha_info = gha_insp.devops.as_ref().expect("gha info");
    assert_eq!(gha_info.unpinned_images.len(), 1);
    assert!(gha_info.unpinned_images[0].contains("setup-node@main"));

    let bom = process_bytes(
        gha_sha,
        Some(Path::new("release.gha")),
        &[Operation::DevopsExtractImages],
        Some(Format::JsonData),
        None,
    )
    .expect("extract image bom");
    let bom_txt = String::from_utf8_lossy(&bom.bytes);
    assert!(bom_txt.contains("actions/checkout@b4ffde65f46336ab88eb53be808477a3936bae11"));
    assert!(bom_txt.contains("ubuntu-24.04"));

    // 4. Terraform HCL deps + GraphQL/OpenAPI breaking-change detection + #devops-dep-graph SVG
    let tf_deps = b"resource \"aws_vpc\" \"main\" {\n  cidr_block = \"10.0.0.0/16\"\n}\nresource \"aws_subnet\" \"app\" {\n  vpc_id = aws_vpc.main.id\n}\n";
    let tf_svg = process_bytes(
        tf_deps,
        Some(Path::new("net.tf")),
        &[Operation::DevopsSort {
            by: "deps".to_owned(),
            descending: false,
        }],
        Some(Format::Svg),
        None,
    )
    .expect("tf deps svg");
    let tf_svg_txt = String::from_utf8_lossy(&tf_svg.bytes);
    assert!(tf_svg_txt.contains("id=\"devops-dep-graph\""));
    assert!(tf_svg_txt.contains("app -&gt; main"));

    let gql_v1 = b"type User {\n  id: ID!\n  email: String!\n  role: Role\n}\ntype Role {\n  name: String!\n}\n";
    let gql_v2 = b"type User {\n  id: ID!\n  email: Int!\n}\n";
    let api_diff = diff_bytes(
        gql_v1,
        Some(Path::new("v1.graphql")),
        gql_v2,
        Some(Path::new("v2.graphql")),
    )
    .expect("diff graphql breaking");
    let dd = api_diff.diff.devops_diff.as_ref().expect("graphql devops_diff");
    assert!(dd.breaking_changes.iter().any(|b| b.contains("removed type:Role")));
    assert!(dd.breaking_changes.iter().any(|b| b.contains("removed field `User.role`")));
    assert!(dd.breaking_changes.iter().any(|b| b.contains("changed type `User.email`")));
}

#[test]
fn wave21_finance_accounting_and_banking() {
    use export2_core::{
        AssetPolicy, check_bytes, compile_natural_language_recipe, diff_bytes, explode_bytes,
        merge_finance,
    };
    use std::path::Path;

    // 1. OFX inspect, PII/duplicate detection, redact + dedupe + reconcile + categorize -> Beancount & SVG
    let ofx = b"OFXHEADER:100\nDATA:OFXSGML\n<OFX><BANKMSGSRSV1><STMTTRNRS><STMTRS><CURDEF>USD</CURDEF><BANKACCTFROM><BANKID>021000021</BANKID><ACCTID>9876543210</ACCTID></BANKACCTFROM><BANKTRANLIST>\n<STMTTRN><TRNTYPE>CREDIT</TRNTYPE><DTPOSTED>20260105</DTPOSTED><TRNAMT>8500.00</TRNAMT><FITID>F1</FITID><NAME>Stripe Payout</NAME><MEMO>SaaS revenue</MEMO></STMTTRN>\n<STMTTRN><TRNTYPE>DEBIT</TRNTYPE><DTPOSTED>20260108</DTPOSTED><TRNAMT>-420.50</TRNAMT><FITID>F2</FITID><NAME>AWS Cloud</NAME><MEMO>Card 4111111111111111</MEMO></STMTTRN>\n<STMTTRN><TRNTYPE>DEBIT</TRNTYPE><DTPOSTED>20260108</DTPOSTED><TRNAMT>-420.50</TRNAMT><FITID>F2</FITID><NAME>AWS Cloud</NAME><MEMO>Duplicate</MEMO></STMTTRN>\n</BANKTRANLIST><LEDGERBAL><BALAMT>7659.00</BALAMT></LEDGERBAL></STMTRS></STMTTRNRS></BANKMSGSRSV1></OFX>\n";
    let insp = inspect_bytes(ofx, Some(Path::new("bank.ofx"))).expect("inspect ofx");
    let fin = insp.finance.as_ref().expect("finance info");
    assert_eq!(fin.transaction_count, 3);
    assert_eq!(fin.duplicate_count, 1);
    assert_ne!(fin.pii_findings.len(), 0);

    let cleaned = process_bytes(
        ofx,
        Some(Path::new("bank.ofx")),
        &[
            Operation::FinRedactPii,
            Operation::FinDedupe,
            Operation::FinReconcile,
            Operation::FinCategorize,
        ],
        Some(Format::Beancount),
        None,
    )
    .expect("ofx -> beancount");
    let clean_info = cleaned.after.finance.as_ref().expect("beancount info");
    assert_eq!(clean_info.transaction_count, 2);
    assert_eq!(clean_info.pii_findings.len(), 0);
    assert_eq!(clean_info.duplicate_count, 0);
    assert_eq!(clean_info.unbalanced_count, 0);

    // 2. Cross-convert across MT940 -> camt.053 -> pain.001 -> NACHA -> QIF -> Ledger -> XBRL -> XLSX + SVG
    let mt940 = b":20:STMT1\n:25:DE89370400440532013000\n:60F:C260101EUR1000,00\n:61:260105C250,00NTRFINV1\n:86:Client GmbH/Invoice\n:61:260109D40,00NTRFAWS1\n:86:AWS Cloud/Compute\n:62F:C260131EUR1210,00\n";
    let camt = process_bytes(
        mt940,
        Some(Path::new("s.mt940")),
        &[Operation::FinConvertCurrency {
            target_currency: "USD".to_owned(),
            rate: 1.1,
        }],
        Some(Format::Camt053),
        None,
    )
    .expect("mt940 -> camt053");
    assert_eq!(camt.after.finance.as_ref().unwrap().currency, "USD");
    let pain = process_bytes(&camt.bytes, Some(Path::new("s.camt053")), &[], Some(Format::Pain001), None)
        .expect("camt053 -> pain001");
    let ach = process_bytes(&pain.bytes, Some(Path::new("s.pain001")), &[], Some(Format::Nacha), None)
        .expect("pain001 -> ach");
    let qif = process_bytes(&ach.bytes, Some(Path::new("s.ach")), &[], Some(Format::Qif), None)
        .expect("ach -> qif");
    let ledger = process_bytes(&qif.bytes, Some(Path::new("s.qif")), &[], Some(Format::Ledger), None)
        .expect("qif -> ledger");
    let xbrl = process_bytes(&ledger.bytes, Some(Path::new("s.ledger")), &[], Some(Format::Xbrl), None)
        .expect("ledger -> xbrl");
    assert!(String::from_utf8_lossy(&xbrl.bytes).contains("contextRef=\"FY2026\""));

    let xlsx = process_bytes(&ledger.bytes, Some(Path::new("s.ledger")), &[], Some(Format::Xlsx), None)
        .expect("ledger -> xlsx");
    assert_eq!(&xlsx.bytes[0..2], b"PK");

    let svg = process_bytes(&ledger.bytes, Some(Path::new("s.ledger")), &[], Some(Format::Svg), None)
        .expect("ledger -> svg");
    let svg_txt = String::from_utf8_lossy(&svg.bytes);
    assert!(svg_txt.contains("id=\"fin-chart\""));
    assert!(svg_txt.contains("id=\"fin-audit-bar\""));

    // 3. Unbalanced Beancount + check_bytes auto-fix + merge + explode + diff + NL compiler
    let unbal = b"option \"operating_currency\" \"USD\"\n\n2026-01-10 * \"AWS\" \"Unbalanced\"\n  Assets:Checking  -100.00 USD\n  Expenses:Cloud  90.00 USD\n";
    let policy = AssetPolicy {
        forbid_fin_pii: true,
        require_balanced_ledger: true,
        forbid_fin_duplicates: true,
        ..AssetPolicy::default()
    };
    let fixed_unbal = check_bytes("books.beancount", unbal, &policy, true).expect("check unbalanced");
    assert!(fixed_unbal.fixed);
    assert_eq!(fixed_unbal.violations.len(), 0);

    let merged = merge_finance(
        &[("bank.ofx", ofx.as_slice()), ("books.beancount", unbal.as_slice())],
        Format::Beancount,
    )
    .expect("merge finance");
    assert!(String::from_utf8_lossy(&merged).contains("operating_currency"));

    let exploded = explode_bytes(&cleaned.bytes, Some(Path::new("clean.beancount"))).expect("explode finance");
    assert!(exploded.receipt.files.len() >= 2);

    let diff = diff_bytes(ofx, Some(Path::new("before.ofx")), &cleaned.bytes, Some(Path::new("after.beancount")))
        .expect("diff finance");
    let fd = diff.diff.finance_diff.as_ref().expect("finance_diff");
    assert!(fd.pii_delta < 0);

    let compiled = compile_natural_language_recipe(
        "redact iban reconcile categorize dedupe transactions export to beancount",
    );
    assert_eq!(compiled.recipe.rules[0].export.format, Some(Format::Beancount));
    assert!(compiled.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::FinRedactPii)));
    assert!(compiled.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::FinReconcile)));
    assert!(compiled.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::FinCategorize)));
    assert!(compiled.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::FinDedupe)));
}

#[test]
fn wave21_polish_mod97_aba_nacha_hash_trial_balance_and_tax_split() {
    use export2_core::{AssetPolicy, check_bytes, diff_bytes};
    use std::path::Path;

    // 1. Valid vs invalid ISO 13616 IBAN MOD-97 & US ABA routing checksum detection + forbid_fin_invalid_ids
    let bad_mt940 = b":20:BAD1\n:25:DE00370400440532013000\n:60F:C260101EUR500,00\n:61:260105C100,00NTRFR1\n:86:Client/Pay\n:62F:C260131EUR600,00\n";
    let bad_insp = inspect_bytes(bad_mt940, Some(Path::new("bad.mt940"))).expect("inspect bad mt940");
    let bad_fin = bad_insp.finance.as_ref().expect("finance info");
    assert_eq!(bad_fin.validation_warnings.len(), 1);
    assert!(bad_fin.validation_warnings[0].contains("MOD-97"));

    let bad_policy = AssetPolicy {
        forbid_fin_invalid_ids: true,
        ..AssetPolicy::default()
    };
    let bad_chk = check_bytes("bad.mt940", bad_mt940, &bad_policy, false).expect("check bad iban");
    assert_eq!(bad_chk.violations.len(), 1);
    assert_eq!(bad_chk.violations[0].code, "fin-invalid-id");

    // 2. NACHA Entry Hash exact computation (sum of 8-digit receiving DFI routing numbers mod 10^10)
    let ach_in = b"101 021000021 1234567892601151200A094101EXAMPLE BANK           ACME CORP                      \n5200ACME CORP                           1234567890PPDPAYROLL   260115260115   1021000020000001\n622021000021123456789012     0000100000ID1            ALICE                   0021000020000001\n622021000021987654321098     0000200000ID2            BOB                     0021000020000002\n820000000200042000040000000000000000003000001234567890                         021000020000001\n9000001000001000000020004200004000000000000000000300000                                       \n";
    let ach_out = process_bytes(ach_in, Some(Path::new("pay.ach")), &[], Some(Format::Nacha), None)
        .expect("roundtrip ach");
    let ach_txt = String::from_utf8_lossy(&ach_out.bytes);
    // 02100002 + 02100002 = 0004200004
    assert!(ach_txt.contains("82000000020004200004"));
    assert!(ach_txt.contains("9000001000001000000020004200004"));

    // 3. fin-split-tax preserves exact net_cashflow & fin-trial-balance rolls up categories + #fin-balance-curve SVG
    let ledger = b"2026-01-05 * Stripe Payout  ; Revenue\n    Assets:Checking    1200.00 USD\n    Income:Revenue    -1200.00 USD\n\n2026-01-08 * AWS Cloud  ; Compute\n    Assets:Checking    -240.00 USD\n    Expenses:Cloud      240.00 USD\n\n2026-01-12 * GitHub Actions  ; CI\n    Assets:Checking     -60.00 USD\n    Expenses:Cloud       60.00 USD\n";
    let before_info = inspect_bytes(ledger, Some(Path::new("books.ledger"))).expect("inspect ledger");
    let before_net = before_info.finance.as_ref().unwrap().net_cashflow;

    let taxed = process_bytes(
        ledger,
        Some(Path::new("books.ledger")),
        &[Operation::FinSplitTax {
            rate_pct: 20.0,
            tax_account: "Expenses:VAT".to_owned(),
        }],
        Some(Format::Beancount),
        None,
    )
    .expect("split tax");
    let taxed_info = taxed.after.finance.as_ref().unwrap();
    assert_eq!(taxed_info.transaction_count, 6);
    assert!((taxed_info.net_cashflow - before_net).abs() < 0.005);

    let tb = process_bytes(
        ledger,
        Some(Path::new("books.ledger")),
        &[Operation::FinTrialBalance],
        Some(Format::Svg),
        None,
    )
    .expect("trial balance svg");
    let tb_svg = String::from_utf8_lossy(&tb.bytes);
    assert!(tb_svg.contains("id=\"fin-balance-curve\""));
    assert!(tb_svg.contains("id=\"fin-chart\""));

    // 4. FinanceDiff category_deltas reports exact per-category delta after tax split
    let diff = diff_bytes(ledger, Some(Path::new("b.ledger")), &taxed.bytes, Some(Path::new("a.beancount")))
        .expect("diff taxed");
    let fd = diff.diff.finance_diff.as_ref().expect("finance_diff");
    assert!(fd.category_deltas.iter().any(|(c, _)| c == "Expenses:VAT"));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end Wave 22 academic, citation, LaTeX, and knowledge-graph test"
)]
fn wave22_academic_citations_latex_and_knowledge_graphs() {
    use export2_core::{
        AssetPolicy, check_bytes, compile_natural_language_recipe, diff_bytes, explode_bytes,
        merge_academic,
    };
    use std::path::Path;

    let bib = concat!(
        "% Core papers\n",
        "@inproceedings{Vaswani2017,\n",
        "  title = {Attention Is All You Need},\n",
        "  author = {Ashish Vaswani and Noam Shazeer},\n",
        "  year = {2017},\n",
        "  booktitle = {NeurIPS},\n",
        "  doi = {https://doi.org/10.48550/arXiv.1706.03762},\n",
        "  orcid = {0000-0002-1825-0097},\n",
        "  isbn = {978-0-262-03561-3},\n",
        "  issn = {0028-0836}\n",
        "}\n\n",
        "@article{LeCun2015,\n",
        "  title = {Deep learning},\n",
        "  author = {Yann LeCun and Geoffrey Hinton},\n",
        "  year = {2015},\n",
        "  journal = {Nature},\n",
        "  doi = {10.1038/nature14539}\n",
        "}\n\n",
        "@inproceedings{VaswaniDup,\n",
        "  title = {Attention Is All You Need},\n",
        "  author = {Ashish Vaswani},\n",
        "  year = {2017},\n",
        "  doi = {10.48550/arXiv.1706.03762}\n",
        "}\n"
    )
    .as_bytes();

    // 1. Inspect + dedupe + normalize + cross-convert across RIS, CSL-JSON, EndNote, Turtle, JSON-LD, GraphML, SVG, PNG
    let insp = inspect_bytes(bib, Some(Path::new("refs.bib"))).expect("inspect bib");
    let acad = insp.academic.as_ref().expect("academic info");
    assert_eq!(acad.citation_count, 3);
    assert_eq!(acad.validation_warnings.len(), 0);

    let clean = process_bytes(
        bib,
        Some(Path::new("refs.bib")),
        &[
            Operation::AcadDedupe,
            Operation::AcadNormalize,
            Operation::AcadSort {
                by: "year".to_owned(),
                descending: true,
            },
        ],
        Some(Format::Ris),
        None,
    )
    .expect("bib -> ris");
    assert_eq!(clean.after.academic.as_ref().unwrap().citation_count, 2);
    let ris_txt = String::from_utf8_lossy(&clean.bytes);
    assert!(ris_txt.contains("TY  - CONF"));
    assert!(ris_txt.contains("DO  - 10.48550/arXiv.1706.03762"));

    let csl = process_bytes(&clean.bytes, Some(Path::new("r.ris")), &[], Some(Format::CslJson), None)
        .expect("ris -> csljson");
    assert_eq!(csl.after.academic.as_ref().unwrap().citation_count, 2);

    let enw = process_bytes(&csl.bytes, Some(Path::new("r.csljson")), &[], Some(Format::Endnote), None)
        .expect("csljson -> enw");
    assert!(String::from_utf8_lossy(&enw.bytes).contains("%R 10.48550/arXiv.1706.03762"));

    let ttl = process_bytes(&enw.bytes, Some(Path::new("r.enw")), &[], Some(Format::Turtle), None)
        .expect("enw -> ttl");
    let ttl_txt = String::from_utf8_lossy(&ttl.bytes);
    assert!(ttl_txt.contains("@prefix schema:"));
    assert!(ttl_txt.contains("dc:title"));

    let jsonld = process_bytes(&ttl.bytes, Some(Path::new("r.ttl")), &[], Some(Format::JsonLd), None)
        .expect("ttl -> jsonld");
    assert!(String::from_utf8_lossy(&jsonld.bytes).contains("\"@context\""));

    let graphml = process_bytes(
        &jsonld.bytes,
        Some(Path::new("r.jsonld")),
        &[Operation::AcadCompactGraph],
        Some(Format::Graphml),
        None,
    )
    .expect("jsonld -> graphml");
    assert!(String::from_utf8_lossy(&graphml.bytes).contains("<graphml"));

    let svg = process_bytes(&clean.bytes, Some(Path::new("r.ris")), &[], Some(Format::Svg), None)
        .expect("ris -> svg");
    assert!(String::from_utf8_lossy(&svg.bytes).contains("id=\"acad-graph\""));

    let png = process_bytes(&clean.bytes, Some(Path::new("r.ris")), &[], Some(Format::Png), None)
        .expect("ris -> png");
    assert!(png.bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

    // 2. Double-blind author anonymization & year filtering
    let anon = process_bytes(
        &clean.bytes,
        Some(Path::new("r.ris")),
        &[Operation::AcadRedactAuthors],
        Some(Format::Bibtex),
        None,
    )
    .expect("redact authors");
    let anon_txt = String::from_utf8_lossy(&anon.bytes);
    assert!(anon_txt.contains("Anonymous Author 1"));
    assert!(!anon_txt.contains("Vaswani"));

    let recent = process_bytes(
        &clean.bytes,
        Some(Path::new("r.ris")),
        &[Operation::AcadFilterYear {
            min_year: Some(2016),
            max_year: None,
        }],
        Some(Format::Bibtex),
        None,
    )
    .expect("filter year");
    assert_eq!(recent.after.academic.as_ref().unwrap().citation_count, 1);

    // 3. Invalid DOI/ORCID/ISBN/ISSN checksum detection + LaTeX draft stripping + policy auto-fix
    let bad_bib = b"@article{bad1,\n  title = {Broken IDs},\n  author = {Test},\n  year = {2025},\n  doi = {not-a-doi},\n  orcid = {0000-0002-1825-0099},\n  isbn = {978-0-262-03561-0},\n  issn = {0028-0830}\n}\n";
    let bad_pol = AssetPolicy {
        forbid_acad_invalid_ids: true,
        ..AssetPolicy::default()
    };
    let bad_chk = check_bytes("bad.bib", bad_bib, &bad_pol, false).expect("check bad ids");
    assert_eq!(bad_chk.violations.len(), 1);
    assert_eq!(bad_chk.violations[0].code, "acad-invalid-id");
    assert_eq!(
        inspect_bytes(bad_bib, Some(Path::new("bad.bib")))
            .unwrap()
            .academic
            .unwrap()
            .validation_warnings
            .len(),
        4
    );

    let draft_tex = b"% draft comment\n\\documentclass{article}\n\\title{Demo}\n\\author{Ada}\n\\begin{document}\n\\section{Intro}\nText \\todo{fix me} citing \\cite{missing_ref}.\n\\section{TODO Scratch}\nHidden draft.\n\\end{document}\n";
    let draft_pol = AssetPolicy {
        forbid_acad_drafts: true,
        ..AssetPolicy::default()
    };
    let fixed_tex = check_bytes("paper.tex", draft_tex, &draft_pol, true).expect("check + fix tex");
    assert!(fixed_tex.fixed);
    assert_eq!(fixed_tex.violations.len(), 0);

    let tex_to_org = process_bytes(
        draft_tex,
        Some(Path::new("paper.tex")),
        &[Operation::AcadStripDrafts],
        Some(Format::OrgMode),
        None,
    )
    .expect("tex -> org");
    let org_txt = String::from_utf8_lossy(&tex_to_org.bytes);
    assert!(org_txt.contains("#+TITLE: Demo"));
    assert!(!org_txt.contains("TODO Scratch"));

    // 4. Merge, explode, AcademicDiff, and NL compiler
    let merged = merge_academic(
        &[("a.bib", bib), ("b.ris", clean.bytes.as_slice())],
        Format::CslJson,
    )
    .expect("merge academic");
    assert_eq!(
        inspect_bytes(&merged, Some(Path::new("m.csljson")))
            .unwrap()
            .academic
            .unwrap()
            .citation_count,
        2
    );

    let exploded = explode_bytes(&clean.bytes, Some(Path::new("clean.ris"))).expect("explode academic");
    assert!(exploded.receipt.files.len() >= 3);

    let diff = diff_bytes(
        bib,
        Some(Path::new("before.bib")),
        &recent.bytes,
        Some(Path::new("after.bib")),
    )
    .expect("diff academic");
    let ad = diff.diff.academic_diff.as_ref().expect("academic_diff");
    assert_eq!(ad.citations_removed, 1);

    let nl = compile_natural_language_recipe(
        "dedupe citations normalize doi strip drafts double-blind redact authors compact graph export to jsonld",
    );
    assert_eq!(nl.recipe.rules[0].export.format, Some(Format::JsonLd));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::AcadDedupe)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::AcadNormalize)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::AcadStripDrafts)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::AcadRedactAuthors)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::AcadCompactGraph)));

    // 5. Fuzz regression: non-UTF-8 mutated Turtle / EndNote / GraphML must never panic on char boundaries
    let fuzz_ttl = b"\x40\x70\x72\x65\x66\x80\x78\x20\x73\x63\x23\x65\x6d\x61\x3a\x20\x61\x68\x74\x74\x70\x04\x3a\x2f\x2f\x73\x63\x42";
    let _ = inspect_bytes(fuzz_ttl, Some(Path::new("scholarly-kg.ttl")));
    let _ = inspect_bytes(b"%\x80abc\n", Some(Path::new("bad.enw")));
    let _ = inspect_bytes(b"<graphml><node </node> id=\"x\"></graphml>", Some(Path::new("bad.graphml")));
}

#[test]
fn wave22_polish_macros_diacritics_blank_nodes_hubs_styles_and_broken_cites() {
    use export2_core::{AssetPolicy, check_bytes, compile_natural_language_recipe};
    use std::path::Path;

    // 1. BibLaTeX @string macro expansion (# concatenation) + LaTeX diacritic decoding
    let bib = concat!(
        "@string{neurips = \"Advances in Neural Information Processing Systems\"}\n",
        "@inproceedings{scholkopf2001,\n",
        "  title = {Learning with Kernels},\n",
        "  author = {Sch{\\\"o}lkopf, Bernhard and M{\\\"u}ller, Klaus-Robert and Bengio, Yoshua},\n",
        "  booktitle = neurips # \" 2001\",\n",
        "  year = {2001},\n",
        "  doi = {10.7551/mitpress/4175.001.0001}\n",
        "}\n"
    )
    .as_bytes();
    let md_ieee = process_bytes(
        bib,
        Some(Path::new("macros.bib")),
        &[Operation::AcadFormatStyle {
            style: "ieee".to_owned(),
        }],
        Some(Format::Markdown),
        None,
    )
    .expect("bib -> ieee markdown");
    let md_txt = String::from_utf8_lossy(&md_ieee.bytes);
    assert!(md_txt.contains("Schölkopf"));
    assert!(md_txt.contains("Müller"));
    assert!(md_txt.contains("Advances in Neural Information Processing Systems 2001"));
    assert!(md_txt.contains("[1] "));

    let svg = process_bytes(bib, Some(Path::new("macros.bib")), &[], Some(Format::Svg), None)
        .expect("bib -> svg");
    let svg_txt = String::from_utf8_lossy(&svg.bytes);
    assert!(svg_txt.contains("id=\"acad-hubs\""));
    let insp = inspect_bytes(bib, Some(Path::new("macros.bib"))).expect("inspect bib");
    let acad = insp.academic.as_ref().expect("academic info");
    assert_eq!(acad.connected_components, 1);
    assert_ne!(acad.top_hubs.len(), 0);

    // 2. RDF Turtle triple-quoted """...""" literals & inline blank nodes [...]
    let ttl = concat!(
        "@prefix schema: <https://schema.org/> .\n",
        "@prefix ex: <https://example.org/kg/> .\n",
        "ex:paper1 a schema:ScholarlyArticle ;\n",
        "  schema:name \"\"\"Multi-line\nAbstract. With dots.\"\"\" ;\n",
        "  schema:author [ schema:name \"Ada Lovelace\" ; schema:affiliation \"Analytical Engine\" ] .\n"
    )
    .as_bytes();
    let ttl_insp = inspect_bytes(ttl, Some(Path::new("bnode.ttl"))).expect("inspect ttl");
    let ttl_acad = ttl_insp.academic.as_ref().expect("ttl info");
    assert!(ttl_acad.triple_count >= 5);

    // 3. Broken citation policy (--forbid-acad-broken-citations) + auto-fix via acad-prune-broken-cites
    let tex_broken = concat!(
        "\\documentclass{article}\n",
        "\\title{Citation Check}\n",
        "\\begin{document}\n",
        "\\section{Intro}\n",
        "Valid \\cite{known2024,ghost999} and orphan \\cite{missing123}.\n",
        "\\begin{thebibliography}{9}\n",
        "\\bibitem{known2024} Lovelace, Ada (2024). Known Paper.\n",
        "\\end{thebibliography}\n",
        "\\end{document}\n"
    )
    .as_bytes();
    let pol = AssetPolicy {
        forbid_acad_broken_citations: true,
        ..AssetPolicy::default()
    };
    let chk = check_bytes("broken.tex", tex_broken, &pol, true).expect("check + fix broken cites");
    assert!(chk.fixed);
    assert_eq!(chk.violations.len(), 0);
    let fixed_txt = String::from_utf8_lossy(chk.fixed_bytes.as_ref().expect("fixed bytes"));
    assert!(fixed_txt.contains("\\cite{known2024}"));
    assert!(!fixed_txt.contains("ghost999"));
    assert!(!fixed_txt.contains("missing123"));

    // 4. NL compiler triggers for citation style & broken citation pruning
    let nl = compile_natural_language_recipe("format ieee prune broken cites export to md");
    assert!(nl
        .recipe
        .rules[0]
        .ops
        .iter()
        .any(|o| matches!(o, Operation::AcadFormatStyle { style } if style == "ieee")));
    assert!(nl
        .recipe
        .rules[0]
        .ops
        .iter()
        .any(|o| matches!(o, Operation::AcadPruneBrokenCites)));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end Wave 23 AI/ML weights, datasets, tokenizers, evals, PEFT, policy, diff, merge, and explode test"
)]
fn wave23_ai_ml_weights_datasets_and_tokenizers() {
    use export2_core::{
        AssetPolicy, MediaKind, check_bytes, compile_natural_language_recipe, diff_bytes,
        explode_bytes, merge_ml,
    };
    use std::path::Path;

    // 1. Build valid Safetensors fixture (including one NaN float to test NaN audit)
    let st_header = br#"{"__metadata__":{"model_name":"export2-mini","architecture":"llama","license":"apache-2.0","contact":"ops@example.com"},"blk.0.attn.weight":{"dtype":"F32","shape":[2,4],"data_offsets":[0,32]},"blk.0.bias":{"dtype":"F32","shape":[4],"data_offsets":[32,48]}}"#;
    let mut st_bytes = Vec::new();
    st_bytes.extend_from_slice(&(st_header.len() as u64).to_le_bytes());
    st_bytes.extend_from_slice(st_header);
    for i in 0..12 {
        let val: f32 = if i == 3 { f32::NAN } else { (i as f32) * 0.25 };
        st_bytes.extend_from_slice(&val.to_le_bytes());
    }

    let st_info = inspect_bytes(&st_bytes, Some(Path::new("mini.safetensors")))
        .expect("inspect safetensors");
    assert_eq!(st_info.format, Format::Safetensors);
    assert_eq!(st_info.kind, MediaKind::Ml);
    let ml = st_info.ml.as_ref().expect("ml info");
    assert_eq!(ml.tensor_count, 2);
    assert_eq!(ml.total_params, 12);
    assert_eq!(ml.nan_inf_count, 1);
    assert_ne!(ml.pii_findings.len(), 0);

    // Policy catches NaN weights, PII, and tight VRAM budget
    let nan_pol = AssetPolicy {
        forbid_ml_nan: true,
        forbid_ml_pii: true,
        max_ml_vram_mb: Some(0.00001),
        ..Default::default()
    };
    let nan_chk = check_bytes("mini.safetensors", &st_bytes, &nan_pol, false).expect("check ml");
    assert!(nan_chk.violations.iter().any(|v| v.code == "ml-nan-weights"));
    assert!(nan_chk.violations.iter().any(|v| v.code == "ml-pii"));
    assert!(nan_chk.violations.iter().any(|v| v.code == "max-ml-vram"));

    // 2. Cross-convert across all 9 Wave 23 formats + structured & visual exports
    for target in [
        Format::Gguf,
        Format::Safetensors,
        Format::Onnx,
        Format::Npy,
        Format::HfTokenizer,
        Format::ChatJsonl,
        Format::ModelCard,
        Format::MlEval,
        Format::PeftConfig,
        Format::JsonData,
        Format::Csv,
        Format::Markdown,
        Format::Html,
        Format::Svg,
        Format::Png,
    ] {
        let out = process_bytes(
            &st_bytes,
            Some(Path::new("mini.safetensors")),
            &[],
            Some(target),
            None,
        )
        .unwrap_or_else(|e| panic!("safetensors -> {target} failed: {e}"));
        assert_ne!(out.bytes.len(), 0);
        if target.is_ml() {
            let hint_name = format!("out.{}", target.extension());
            let reinsp = inspect_bytes(&out.bytes, Some(Path::new(&hint_name)))
                .unwrap_or_else(|e| panic!("re-inspect {target} failed: {e}"));
            assert_eq!(reinsp.format, target);
            assert_eq!(reinsp.kind, MediaKind::Ml);
        } else if target == Format::Svg {
            let s = String::from_utf8_lossy(&out.bytes);
            assert!(s.contains("id=\"ml-chart\""));
            assert!(s.contains("id=\"ml-audit-panel\""));
        } else if target == Format::Png {
            assert!(out.bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        }
    }

    // 3. Quantization VRAM estimate + Metadata edit/strip + Sort -> GGUF + Diff
    let gguf_q4 = process_bytes(
        &st_bytes,
        Some(Path::new("mini.safetensors")),
        &[
            Operation::MlStripMetadata,
            Operation::MlEditMetadata {
                key: "general.license".to_owned(),
                value: "mit".to_owned(),
            },
            Operation::MlQuantizeEstimate { bits: 4 },
            Operation::MlSort {
                by: "params".to_owned(),
                descending: true,
            },
        ],
        Some(Format::Gguf),
        None,
    )
    .expect("safetensors -> q4 gguf");
    assert!(gguf_q4.bytes.starts_with(b"GGUF"));
    let q4_info = inspect_bytes(&gguf_q4.bytes, None).expect("magic sniff gguf");
    assert_eq!(q4_info.format, Format::Gguf);
    let q4_ml = q4_info.ml.as_ref().expect("gguf ml info");
    assert_eq!(q4_ml.tensor_count, 2);
    assert!(q4_ml.dtypes.iter().any(|d| d == "Q4_K"));
    assert!(q4_ml.estimated_vram_mb <= ml.estimated_vram_mb);

    let ml_diff = diff_bytes(
        &st_bytes,
        Some(Path::new("a.safetensors")),
        &gguf_q4.bytes,
        Some(Path::new("b.gguf")),
    )
    .expect("diff safetensors vs gguf");
    let md = ml_diff.diff.ml_diff.as_ref().expect("ml_diff present");
    assert_eq!(md.tensors_before, 2);
    assert_eq!(md.tensors_after, 2);
    assert_eq!(md.param_delta, 0);

    // 4. Chat/SFT JSONL: PII redaction, dedupe, schema conversion (OpenAI -> ShareGPT -> Alpaca -> DPO), filter, and auto-fix policy
    let sft_jsonl = concat!(
        "{\"messages\":[{\"role\":\"system\",\"content\":\"Be concise.\"},{\"role\":\"user\",\"content\":\"Email alice@example.com with sk-proj-1234567890abcdef123456\"},{\"role\":\"assistant\",\"content\":\"Done.\"}]}\n",
        "{\"messages\":[{\"role\":\"user\",\"content\":\"What is GGUF?\"},{\"role\":\"assistant\",\"content\":\"Binary quantized LLM container.\"}]}\n",
        "{\"messages\":[{\"role\":\"user\",\"content\":\"What is GGUF?\"},{\"role\":\"assistant\",\"content\":\"Binary quantized LLM container.\"}]}\n"
    )
    .as_bytes();
    let pii_pol = AssetPolicy {
        forbid_ml_pii: true,
        ..Default::default()
    };
    let fixed_sft = check_bytes("train.sft.jsonl", sft_jsonl, &pii_pol, true)
        .expect("check + fix ml pii");
    assert!(fixed_sft.fixed);
    assert_eq!(fixed_sft.violations.len(), 0);
    let fixed_sft_str = String::from_utf8_lossy(fixed_sft.fixed_bytes.as_ref().expect("fixed bytes"));
    assert!(!fixed_sft_str.contains("alice@example.com"));
    assert!(!fixed_sft_str.contains("sk-proj-1234567890abcdef123456"));

    for schema in ["sharegpt", "alpaca", "dpo", "openai"] {
        let conv = process_bytes(
            sft_jsonl,
            Some(Path::new("train.sft.jsonl")),
            &[
                Operation::MlRedactPii,
                Operation::MlDedupe,
                Operation::MlConvertChatSchema {
                    schema: schema.to_owned(),
                },
            ],
            Some(Format::ChatJsonl),
            None,
        )
        .expect("convert chat schema");
        let after_ml = conv.after.ml.as_ref().expect("chat ml info");
        assert_eq!(after_ml.example_count, 2);
        assert_eq!(after_ml.pii_findings.len(), 0);
        assert_eq!(after_ml.chat_schema.as_deref(), Some(schema));
    }

    // 5. Merge SFT + Eval + ModelCard + Explode Safetensors into .npy slices + NL compiler
    let eval_json = br#"{"model_name":"Nano-7B","harness":"lm-eval","results":{"mmlu":{"acc":0.74,"samples":100},"gsm8k":{"exact_match":0.82,"samples":100}}}"#;
    let merged = merge_ml(
        &[("train.sft.jsonl", sft_jsonl), ("eval.eval.json", eval_json)],
        Format::ModelCard,
    )
    .expect("merge ml -> modelcard");
    let merged_str = String::from_utf8_lossy(&merged);
    assert!(merged_str.contains("mmlu"));
    assert!(merged_str.contains("gsm8k"));

    let exploded = explode_bytes(&st_bytes, Some(Path::new("mini.safetensors")))
        .expect("explode safetensors");
    assert_eq!(exploded.source_format, Format::Safetensors);
    assert!(exploded.receipt.file_count >= 4); // 2 .npy + diagram.svg + ml-audit.json

    let nl = compile_natural_language_recipe(
        "redact ml pii dedupe dataset sharegpt quantize 4bit export to modelcard",
    );
    assert_eq!(nl.recipe.rules[0].export.format, Some(Format::ModelCard));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MlRedactPii)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MlDedupe)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MlConvertChatSchema { schema } if schema == "sharegpt")));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MlQuantizeEstimate { bits: 4 })));

    // 6. Fuzz safety: malformed/truncated binary GGUF, Safetensors, ONNX, and NPY never panic
    let _ = inspect_bytes(b"GGUF\x03\x00\x00\x00\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff", Some(Path::new("bad.gguf")));
    let _ = inspect_bytes(b"\x93NUMPY\x01\x00\xff\xff{'descr':'<f4'", Some(Path::new("bad.npy")));
    let _ = inspect_bytes(b"\xff\xff\xff\xff\xff\xff\xff\xff{", Some(Path::new("bad.safetensors")));
    let _ = inspect_bytes(b"\x08\x08\x3a\xff\xff\xff\xff\x0f", Some(Path::new("bad.onnx")));
}

#[test]
#[expect(clippy::too_many_lines, reason = "end-to-end Wave 23 polish verification")]
fn wave23_polish_multidtype_nan_sanitize_eval_metrics_multiline_pii_and_vram_breakdown() {
    use std::path::Path;
    use export2_core::{AssetPolicy, check_bytes, compile_natural_language_recipe};

    // 1. Multi-dtype NaN/Inf scanning (F16, BF16, F64) + auto-fix via MlSanitizeNan
    let mut raw = Vec::new();
    raw.extend_from_slice(&0x3C00u16.to_le_bytes()); // F16 1.0
    raw.extend_from_slice(&0x7E00u16.to_le_bytes()); // F16 NaN
    raw.extend_from_slice(&0x3F80u16.to_le_bytes()); // BF16 1.0
    raw.extend_from_slice(&0x7FC0u16.to_le_bytes()); // BF16 NaN
    raw.extend_from_slice(&1.0f64.to_le_bytes());
    raw.extend_from_slice(&f64::INFINITY.to_le_bytes());
    let hdr = serde_json::json!({
        "__metadata__": {"model_name": "Nano-BF16", "context_length": "8192", "num_hidden_layers": "32"},
        "w_f16": {"dtype": "F16", "shape": [2], "data_offsets": [0, 4]},
        "w_bf16": {"dtype": "BF16", "shape": [2], "data_offsets": [4, 8]},
        "w_f64": {"dtype": "F64", "shape": [2], "data_offsets": [8, 24]}
    })
    .to_string();
    let mut st = Vec::new();
    st.extend_from_slice(&(hdr.len() as u64).to_le_bytes());
    st.extend_from_slice(hdr.as_bytes());
    st.extend_from_slice(&raw);

    let insp = inspect_bytes(&st, Some(Path::new("multi.safetensors"))).expect("inspect multi-dtype safetensors");
    let ml = insp.ml.as_ref().expect("ml info");
    assert_eq!(ml.nan_inf_count, 3);
    assert_eq!(ml.context_length, Some(8192));
    assert_eq!(ml.layer_count, Some(32));

    // Auto-fix forbid_ml_nan via MlSanitizeNan
    let nan_pol = AssetPolicy {
        forbid_ml_nan: true,
        ..Default::default()
    };
    let fixed = check_bytes("multi.safetensors", &st, &nan_pol, true).expect("check + fix ml nan");
    assert!(fixed.fixed);
    assert_eq!(fixed.violations.len(), 0);
    let fixed_insp = inspect_bytes(
        fixed.fixed_bytes.as_ref().expect("fixed safetensors bytes"),
        Some(Path::new("multi.safetensors")),
    )
    .expect("re-inspect sanitized safetensors");
    assert_eq!(fixed_insp.ml.as_ref().expect("ml").nan_inf_count, 0);

    // ONNX raw_data NaN preservation & sanitize round-trip
    let onnx_out = process_bytes(&st, Some(Path::new("multi.safetensors")), &[], Some(Format::Onnx), None)
        .expect("safetensors -> onnx with raw_data");
    assert_eq!(onnx_out.after.ml.as_ref().expect("onnx ml").nan_inf_count, 3);
    let onnx_clean = process_bytes(
        &onnx_out.bytes,
        Some(Path::new("multi.onnx")),
        &[Operation::MlSanitizeNan],
        Some(Format::Onnx),
        None,
    )
    .expect("sanitize onnx nan");
    assert_eq!(onnx_clean.after.ml.as_ref().expect("onnx clean").nan_inf_count, 0);

    // Big-endian NumPy >f8 NaN scan + sanitize
    let mut npy_hdr = String::from("{'descr': '>f8', 'fortran_order': False, 'shape': (2,), }");
    while (10 + npy_hdr.len() + 1) % 64 != 0 {
        npy_hdr.push(' ');
    }
    npy_hdr.push('\n');
    let mut npy = Vec::new();
    npy.extend_from_slice(b"\x93NUMPY\x01\x00");
    npy.extend_from_slice(&(npy_hdr.len() as u16).to_le_bytes());
    npy.extend_from_slice(npy_hdr.as_bytes());
    npy.extend_from_slice(&1.5f64.to_be_bytes());
    npy.extend_from_slice(&f64::NAN.to_be_bytes());
    let npy_insp = inspect_bytes(&npy, Some(Path::new("be.npy"))).expect("inspect BE npy");
    assert_eq!(npy_insp.ml.as_ref().expect("npy ml").nan_inf_count, 1);

    // 2. Eval report metric selection skips latency_ms/samples even when alphabetically earlier than pass@1
    let eval_json = br#"{"model":"Nano-7B","results":{"humaneval":{"latency_ms":42.1,"pass@1":0.689,"samples":164}}}"#;
    let eval_insp = inspect_bytes(eval_json, Some(Path::new("bench.mleval"))).expect("inspect mleval");
    let eval_ml = eval_insp.ml.as_ref().expect("eval ml");
    assert_eq!(eval_ml.eval_task_count, 1);
    assert_eq!(eval_ml.mean_eval_score, Some(0.69));
    assert_eq!(eval_ml.preview_items[0].kind, "pass@1");

    // 3. Multiline/tab PII + IPv4 + gho_ + rejected DPO field redaction + token truncation
    let dpo = "{\"prompt\":\"Line1:\\nalice@corp.io\\t10.42.8.19\\tgho_1234567890abcdef1234\",\"chosen\":\"This is a very long assistant response that repeats words over and over again to easily exceed the strict twelve token context window budget during dataset truncation testing.\",\"rejected\":\"Contact bob@corp.io on 192.168.1.50\"}\n";
    let dpo_insp = inspect_bytes(dpo.as_bytes(), Some(Path::new("dpo.sft.jsonl"))).expect("inspect dpo");
    let dpo_ml = dpo_insp.ml.as_ref().expect("dpo ml");
    assert!(dpo_ml.pii_findings.len() >= 5);

    let redacted = process_bytes(
        dpo.as_bytes(),
        Some(Path::new("dpo.sft.jsonl")),
        &[Operation::MlRedactPii],
        Some(Format::ChatJsonl),
        None,
    )
    .expect("redact multiline pii");
    let clean_ml = redacted.after.ml.as_ref().expect("clean dpo ml");
    assert_eq!(clean_ml.pii_findings.len(), 0);
    let clean_txt = String::from_utf8_lossy(&redacted.bytes);
    assert!(clean_txt.contains("[REDACTED_EMAIL]"));
    assert!(clean_txt.contains("[REDACTED_IP]"));
    assert!(clean_txt.contains("[REDACTED_KEY]"));
    assert!(clean_txt.contains("\\n"));
    assert!(clean_txt.contains("\\t"));

    let truncated = process_bytes(
        &redacted.bytes,
        Some(Path::new("dpo.sft.jsonl")),
        &[Operation::MlTruncateTokens { max_tokens: 12 }],
        Some(Format::ChatJsonl),
        None,
    )
    .expect("truncate dpo tokens");
    assert!(truncated.after.ml.as_ref().expect("truncated dpo ml").total_tokens <= 12);

    // 4. Inline YAML tags in ModelCard, GGUF long string array KV skipping, pickle policy, & #ml-vram-breakdown SVG
    let card = b"---\nlicense: mit\ntags: [llm, gguf, \"quantized\"]\n---\n# Inline Tags Card\n";
    let card_out = process_bytes(card, Some(Path::new("README.modelcard")), &[], Some(Format::ModelCard), None)
        .expect("round-trip inline tags modelcard");
    let card_str = String::from_utf8_lossy(&card_out.bytes);
    assert!(card_str.contains("- llm"));
    assert!(card_str.contains("- gguf"));
    assert!(card_str.contains("- quantized"));

    // Build GGUF v3 with a 70-entry string array (>64) followed by context_length + block_count + 1 tensor
    let mut gguf = Vec::new();
    gguf.extend_from_slice(b"GGUF");
    gguf.extend_from_slice(&3u32.to_le_bytes());
    gguf.extend_from_slice(&1u64.to_le_bytes()); // 1 tensor
    gguf.extend_from_slice(&3u64.to_le_bytes()); // 3 KVs
    // KV 1: tokenizer.ggml.tokens (array of 70 strings)
    let k1 = b"tokenizer.ggml.tokens";
    gguf.extend_from_slice(&(k1.len() as u64).to_le_bytes());
    gguf.extend_from_slice(k1);
    gguf.extend_from_slice(&9u32.to_le_bytes()); // ARRAY
    gguf.extend_from_slice(&8u32.to_le_bytes()); // STRING elem
    gguf.extend_from_slice(&70u64.to_le_bytes()); // 70 items
    for i in 0..70u32 {
        let tok = format!("tok_{i}");
        gguf.extend_from_slice(&(tok.len() as u64).to_le_bytes());
        gguf.extend_from_slice(tok.as_bytes());
    }
    // KV 2: llama.context_length = 4096 (u32)
    let k2 = b"llama.context_length";
    gguf.extend_from_slice(&(k2.len() as u64).to_le_bytes());
    gguf.extend_from_slice(k2);
    gguf.extend_from_slice(&4u32.to_le_bytes()); // UINT32
    gguf.extend_from_slice(&4096u32.to_le_bytes());
    // KV 3: llama.block_count = 24 (u32)
    let k3 = b"llama.block_count";
    gguf.extend_from_slice(&(k3.len() as u64).to_le_bytes());
    gguf.extend_from_slice(k3);
    gguf.extend_from_slice(&4u32.to_le_bytes());
    gguf.extend_from_slice(&24u32.to_le_bytes());
    // Tensor 1: blk.0.attn_q.weight [64, 64] Q4_K (12)
    let tn = b"blk.0.attn_q.weight";
    gguf.extend_from_slice(&(tn.len() as u64).to_le_bytes());
    gguf.extend_from_slice(tn);
    gguf.extend_from_slice(&2u32.to_le_bytes());
    gguf.extend_from_slice(&64u64.to_le_bytes());
    gguf.extend_from_slice(&64u64.to_le_bytes());
    gguf.extend_from_slice(&12u32.to_le_bytes());
    gguf.extend_from_slice(&0u64.to_le_bytes());

    let gguf_insp = inspect_bytes(&gguf, Some(Path::new("aligned.gguf"))).expect("inspect aligned gguf");
    let gml = gguf_insp.ml.as_ref().expect("gguf ml");
    assert_eq!(gml.context_length, Some(4096));
    assert_eq!(gml.layer_count, Some(24));
    assert_eq!(gml.tensor_count, 1);

    let svg = process_bytes(&gguf, Some(Path::new("aligned.gguf")), &[], Some(Format::Svg), None)
        .expect("render gguf svg");
    let svg_txt = String::from_utf8_lossy(&svg.bytes);
    assert!(svg_txt.contains("id=\"ml-vram-breakdown\""));
    assert!(svg_txt.contains("FP16"));
    assert!(svg_txt.contains("Q8_0"));
    assert!(svg_txt.contains("Q4_K"));

    // Pickle policy check on a modelcard carrying pickle GLOBAL payload
    let bad_card = b"---\nlicense: mit\n---\n# Pickle Test\ncposix\nsystem\n";
    let pickle_pol = AssetPolicy {
        forbid_ml_pickle: true,
        ..Default::default()
    };
    let pchk = check_bytes("suspect.modelcard", bad_card, &pickle_pol, false).expect("check pickle");
    assert!(pchk.violations.iter().any(|v| v.code == "ml-unsafe-pickle"));

    // NL compiler for new Wave 23 polish ops
    let nl = compile_natural_language_recipe("sanitize nan truncate tokens 512tok export to safetensors");
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MlSanitizeNan)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MlTruncateTokens { max_tokens: 512 })));
}

#[test]
#[expect(clippy::too_many_lines, reason = "end-to-end Wave 24 healthcare, clinical, biosignal, and medical imaging suite")]
fn wave24_healthcare_clinical_dicom_hl7_fhir_cda_edf_nifti_wfdb_astm() {
    use std::path::Path;
    use export2_core::{AssetPolicy, MediaKind, check_bytes, compile_natural_language_recipe, diff_bytes, explode_bytes, merge_med};

    // 1. HL7 v2 -> inspect PHI & abnormal labs -> auto-fix HIPAA PHI -> cross-convert across all 9 medical formats + SVG/PNG
    let hl7 = concat!(
        "MSH|^~\\&|LABSYS|MERCY_HOSP|||202601151030||ORU^R01|MSG1|P|2.5.1\r",
        "PID|1||MRN90210||DOE^JANE||19840512|F|||123 MAIN ST^BOSTON||555-014-9988||||||123-45-6789\r",
        "PV1|1|O|||||SMITH^ALICE^MD\r",
        "OBR|1||ACC-2026-44|BMP^Panel\r",
        "OBX|1|NM|2345-7^Glucose||180.18|mg/dL|70-99|H|||F|||202601151015\r",
        "OBX|2|NM|8310-5^Body Temp||98.6|degF|97-99|N|||F|||202601151015\r",
        "OBX|3|NM|29463-7^Body Weight||154.32|lb|100-220|N|||F|||202601151015\r",
        "NTE|1|L|Email jane.doe@clinic.org phone 555-014-9988.\r"
    )
    .as_bytes();

    let hl7_info = inspect_bytes(hl7, Some(Path::new("labs.hl7"))).expect("inspect hl7");
    assert_eq!(hl7_info.kind, MediaKind::Med);
    let m = hl7_info.med.as_ref().expect("med info");
    assert_eq!(m.patient_count, 1);
    assert_eq!(m.observation_count, 3);
    assert_eq!(m.abnormal_count, 1);
    assert!(m.phi_findings.len() >= 4);

    // Policy check + auto-fix HIPAA PHI
    let phi_pol = AssetPolicy {
        forbid_hipaa_phi: true,
        forbid_med_abnormal: true,
        ..Default::default()
    };
    let chk = check_bytes("labs.hl7", hl7, &phi_pol, false).expect("check hipaa");
    assert!(chk.violations.iter().any(|v| v.code == "med-hipaa-phi"));
    assert!(chk.violations.iter().any(|v| v.code == "med-abnormal-result"));

    let hipaa_only = AssetPolicy {
        forbid_hipaa_phi: true,
        ..Default::default()
    };
    let fixed = check_bytes("labs.hl7", hl7, &hipaa_only, true).expect("auto-fix hipaa");
    assert!(fixed.fixed);
    assert_eq!(fixed.violations.len(), 0);
    let fixed_bytes = fixed.fixed_bytes.as_ref().expect("fixed hl7 bytes");
    let fixed_str = String::from_utf8_lossy(fixed_bytes);
    assert!(!fixed_str.contains("DOE^JANE"));
    assert!(!fixed_str.contains("jane.doe@clinic.org"));
    assert!(!fixed_str.contains("123-45-6789"));

    // Cross-convert across all 9 medical formats
    let all_med = [
        Format::Dicom,
        Format::Hl7,
        Format::FhirJson,
        Format::FhirNdjson,
        Format::Cda,
        Format::Edf,
        Format::Nifti,
        Format::Wfdb,
        Format::Astm,
    ];
    for target in all_med {
        let conv = process_bytes(hl7, Some(Path::new("labs.hl7")), &[], Some(target), None)
            .expect("cross-convert hl7");
        assert_eq!(conv.output_format, target);
        let reinsp = inspect_bytes(&conv.bytes, Some(Path::new(&format!("out.{}", target.extension()))))
            .expect("re-inspect medical target");
        assert_eq!(reinsp.kind, MediaKind::Med);
        assert!(reinsp.med.is_some());
    }

    // 2. Unit normalization (mg/dL -> mmol/L, degF -> Cel, lb -> kg) + abnormal filtering + MedDiff
    let norm = process_bytes(
        hl7,
        Some(Path::new("labs.hl7")),
        &[
            Operation::MedDeidentifyHipaa,
            Operation::MedNormalizeUnits,
            Operation::MedSort {
                by: "value".to_owned(),
                descending: true,
            },
        ],
        Some(Format::FhirJson),
        None,
    )
    .expect("normalize units -> fhirjson");
    let fhir_str = String::from_utf8_lossy(&norm.bytes);
    assert!(fhir_str.contains("mmol/L"));
    assert!(fhir_str.contains("Cel"));
    assert!(fhir_str.contains("kg"));

    let diff = diff_bytes(hl7, Some(Path::new("labs.hl7")), &norm.bytes, Some(Path::new("clean.fhir.json")))
        .expect("diff hl7 vs clean fhir");
    let md = diff.diff.med_diff.as_ref().expect("med_diff present");
    assert!(md.phi_delta < 0);

    // 3. DICOM private tag detection + auto-fix + Window/Level + SVG/PNG slice preview
    let mut dcm = vec![0u8; 128];
    dcm.extend_from_slice(b"DICM");
    let mut push_dcm = |g: u16, e: u16, vr: &[u8; 2], v: &[u8]| {
        dcm.extend_from_slice(&g.to_le_bytes());
        dcm.extend_from_slice(&e.to_le_bytes());
        dcm.extend_from_slice(vr);
        let pad = v.len() % 2;
        dcm.extend_from_slice(&((v.len() + pad) as u16).to_le_bytes());
        dcm.extend_from_slice(v);
        if pad == 1 {
            dcm.push(b' ');
        }
    };
    push_dcm(0x0008, 0x0060, b"CS", b"CT");
    push_dcm(0x0010, 0x0010, b"PN", b"SMITH^JOHN");
    push_dcm(0x0011, 0x0010, b"LO", b"VENDOR_PRIVATE");
    push_dcm(0x0028, 0x0010, b"US", &8u16.to_le_bytes());
    push_dcm(0x0028, 0x0011, b"US", &8u16.to_le_bytes());
    push_dcm(0x0028, 0x0100, b"US", &8u16.to_le_bytes());
    dcm.extend_from_slice(&0x7FE0u16.to_le_bytes());
    dcm.extend_from_slice(&0x0010u16.to_le_bytes());
    dcm.extend_from_slice(b"OB\0\0");
    dcm.extend_from_slice(&64u32.to_le_bytes());
    dcm.extend((0..64u8).map(|i| i.saturating_mul(3)));

    let dcm_pol = AssetPolicy {
        forbid_hipaa_phi: true,
        forbid_dicom_private_tags: true,
        ..Default::default()
    };
    let dcm_fix = check_bytes("scan.dcm", &dcm, &dcm_pol, true).expect("autofix dicom phi + private");
    assert!(dcm_fix.fixed);
    assert_eq!(dcm_fix.violations.len(), 0);

    let dcm_svg = process_bytes(
        &dcm,
        Some(Path::new("scan.dcm")),
        &[Operation::MedWindowLevel { center: 100.0, width: 200.0 }],
        Some(Format::Svg),
        None,
    )
    .expect("dicom -> svg slice");
    let dcm_svg_txt = String::from_utf8_lossy(&dcm_svg.bytes);
    assert!(dcm_svg_txt.contains("id=\"med-chart\""));
    assert!(dcm_svg_txt.contains("id=\"med-signal-panel\""));
    assert!(dcm_svg_txt.contains("id=\"med-audit-panel\""));

    // 4. EDF biosignal channel filter & trim + explode + merge_med + NL compiler
    let edf = process_bytes(
        b"mit100 2 64 128\nmit100.dat 212 200/mV 11 1024 0 0 0 MLII\nmit100.dat 212 200/mV 11 1024 0 0 0 V5\n",
        Some(Path::new("mit100.hea")),
        &[
            Operation::MedFilterChannels {
                channels: vec!["MLII".to_owned()],
                drop: false,
            },
            Operation::MedTrimSignal {
                start_secs: 0.0,
                end_secs: Some(1.0),
            },
        ],
        Some(Format::Edf),
        None,
    )
    .expect("wfdb -> filtered trimmed edf");
    let edf_ml = edf.after.med.as_ref().expect("edf med info");
    assert_eq!(edf_ml.channel_count, 1);

    let exploded = explode_bytes(&edf.bytes, Some(Path::new("ecg.edf"))).expect("explode edf");
    assert!(exploded.receipt.file_count >= 3); // 1 channel csv + chart.svg + med-audit.json

    let astm = b"H|\\^&|||CHEM||||||||1|20260115\rP|1|P2|||LEE^SAM||19900101|M\rR|1|^^^K|5.9|mmol/L|3.5-5.0|H||F\rL|1|N\r";
    let merged = merge_med(&[("labs.hl7", hl7), ("chem.astm", astm)], Format::FhirJson)
        .expect("merge hl7 + astm -> fhirjson");
    let merged_info = inspect_bytes(&merged, Some(Path::new("merged.fhir.json"))).expect("inspect merged");
    assert_eq!(merged_info.med.as_ref().expect("merged med").observation_count, 4);

    let nl = compile_natural_language_recipe("deidentify hipaa normalize units abnormal only strip clinical notes export to fhirjson");
    assert_eq!(nl.recipe.rules[0].export.format, Some(Format::FhirJson));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MedDeidentifyHipaa)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MedNormalizeUnits)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MedStripNotes)));

    // 5. Fuzz safety on malformed binary DICOM, EDF, NIfTI, and invalid-UTF8 HL7
    let _ = inspect_bytes(b"DICM\x00\xff\xff", Some(Path::new("bad.dcm")));
    let _ = inspect_bytes(b"0       truncated", Some(Path::new("bad.edf")));
    let _ = inspect_bytes(b"\x5c\x01\x00\x00truncated", Some(Path::new("bad.nii")));
    let _ = inspect_bytes(b"a\x80\x80|MSH", Some(Path::new("bad.hl7")));
}

#[test]
#[expect(clippy::too_many_lines, reason = "end-to-end Wave 24 polish verification")]
fn wave24_polish_hounsfield_rescale_dynamic_edf_ref_range_flag_abnormal_and_resample() {
    use std::path::Path;
    use export2_core::compile_natural_language_recipe;

    // 1. DICOM 16-bit CT with RescaleIntercept (-1024), RescaleSlope (1.0), 128x128 strided downsampling, WL/WW, study_uid anonymization, & #med-wl-bar
    let mut dcm = vec![0u8; 128];
    dcm.extend_from_slice(b"DICM");
    let mut push_dcm = |g: u16, e: u16, vr: &[u8; 2], v: &[u8]| {
        dcm.extend_from_slice(&g.to_le_bytes());
        dcm.extend_from_slice(&e.to_le_bytes());
        dcm.extend_from_slice(vr);
        let pad = v.len() % 2;
        dcm.extend_from_slice(&((v.len() + pad) as u16).to_le_bytes());
        dcm.extend_from_slice(v);
        if pad == 1 {
            dcm.push(b' ');
        }
    };
    push_dcm(0x0008, 0x0060, b"CS", b"CT");
    push_dcm(0x0010, 0x0010, b"PN", b"DOE^ALEX");
    push_dcm(0x0020, 0x000D, b"UI", b"1.2.840.99999.12345");
    push_dcm(0x0028, 0x0010, b"US", &128u16.to_le_bytes());
    push_dcm(0x0028, 0x0011, b"US", &128u16.to_le_bytes());
    push_dcm(0x0028, 0x0100, b"US", &16u16.to_le_bytes());
    push_dcm(0x0028, 0x1050, b"DS", b"40");
    push_dcm(0x0028, 0x1051, b"DS", b"400");
    push_dcm(0x0028, 0x1052, b"DS", b"-1024");
    push_dcm(0x0028, 0x1053, b"DS", b"1.0");
    dcm.extend_from_slice(&0x7FE0u16.to_le_bytes());
    dcm.extend_from_slice(&0x0010u16.to_le_bytes());
    dcm.extend_from_slice(b"OW\0\0");
    dcm.extend_from_slice(&((128 * 128 * 2) as u32).to_le_bytes());
    for i in 0..(128 * 128u16) {
        let raw_hu: u16 = 1024 + (i % 256);
        dcm.extend_from_slice(&raw_hu.to_le_bytes());
    }

    let dcm_insp = inspect_bytes(&dcm, Some(Path::new("ct128.dcm"))).expect("inspect 128x128 CT");
    let dml = dcm_insp.med.as_ref().expect("med info");
    assert_eq!(dml.volume_dims, vec![128, 128, 1]);
    assert_eq!(dml.window_level, Some([40.0, 400.0]));

    let dcm_svg = process_bytes(&dcm, Some(Path::new("ct128.dcm")), &[], Some(Format::Svg), None)
        .expect("render ct svg");
    let dcm_svg_txt = String::from_utf8_lossy(&dcm_svg.bytes);
    assert!(dcm_svg_txt.contains("id=\"med-wl-bar\""));
    assert!(dcm_svg_txt.contains("WL: 40.0 | WW: 400.0"));

    let dcm_anon = process_bytes(
        &dcm,
        Some(Path::new("ct128.dcm")),
        &[Operation::MedDeidentifyHipaa],
        Some(Format::Dicom),
        None,
    )
    .expect("deidentify dicom study_uid");
    assert!(!String::from_utf8_lossy(&dcm_anon.bytes).contains("1.2.840.99999.12345"));
    assert!(String::from_utf8_lossy(&dcm_anon.bytes).contains("2.25.0000000000000001"));

    // 2. Unit normalization converts reference ranges + MedFlagAbnormal auto-flags out-of-range FHIR labs
    let fhir_unflagged = br#"{
        "resourceType": "Bundle",
        "type": "collection",
        "entry": [
            {
                "resource": {
                    "resourceType": "Observation",
                    "code": { "coding": [{ "code": "2345-7", "display": "Glucose" }] },
                    "valueQuantity": { "value": 162.16, "unit": "mg/dL" },
                    "referenceRange": [{ "text": "70-99" }]
                }
            },
            {
                "resource": {
                    "resourceType": "Observation",
                    "code": { "coding": [{ "code": "8310-5", "display": "Temp" }] },
                    "valueQuantity": { "value": 98.6, "unit": "degF" },
                    "referenceRange": [{ "text": "97-99" }]
                }
            },
            {
                "resource": {
                    "resourceType": "Observation",
                    "code": { "coding": [{ "code": "8302-2", "display": "Height" }] },
                    "valueQuantity": { "value": 70, "unit": "in" },
                    "referenceRange": [{ "text": "60-76" }]
                }
            }
        ]
    }"#;
    let flagged = process_bytes(
        fhir_unflagged,
        Some(Path::new("unflagged.fhir.json")),
        &[Operation::MedNormalizeUnits, Operation::MedFlagAbnormal],
        Some(Format::FhirJson),
        None,
    )
    .expect("normalize ref ranges + flag abnormal");
    let f_ml = flagged.after.med.as_ref().expect("flagged med");
    assert_eq!(f_ml.observation_count, 3);
    assert_eq!(f_ml.abnormal_count, 1); // Only Glucose (9.0 mmol/L > 5.49 mmol/L) is out of range!
    let f_txt = String::from_utf8_lossy(&flagged.bytes);
    assert!(f_txt.contains("3.88-5.49")); // converted 70-99 mg/dL -> mmol/L!
    assert!(f_txt.contains("36.11-37.22")); // converted 97-99 degF -> Cel!
    assert!(f_txt.contains("\"cm\""));

    // 3. Linear resampling WFDB 360Hz -> 128Hz EDF with dynamic per-channel scaling + #med-signal-stats SVG
    let wfdb = b"mit100 2 360 180\nmit100.dat 212 200/mV 11 1024 0 0 0 MLII\nmit100.dat 212 200/mV 11 1024 0 0 0 V5\n";
    let resampled = process_bytes(
        wfdb,
        Some(Path::new("mit100.hea")),
        &[
            Operation::MedDeidentifyHipaa,
            Operation::MedResampleSignal { target_hz: 128.0 },
        ],
        Some(Format::Edf),
        None,
    )
    .expect("resample 360Hz -> 128Hz EDF");
    let r_ml = resampled.after.med.as_ref().expect("resampled edf med");
    assert_eq!(r_ml.channel_count, 2);
    assert_eq!(r_ml.sample_rate_hz, Some(128.0));
    assert!(String::from_utf8_lossy(&resampled.bytes[168..176]).contains("01.01.85"));

    let sig_svg = process_bytes(&resampled.bytes, Some(Path::new("ecg.edf")), &[], Some(Format::Svg), None)
        .expect("render resampled edf svg");
    assert!(String::from_utf8_lossy(&sig_svg.bytes).contains("id=\"med-signal-stats\""));

    // 4. NL compiler for new Wave 24 polish ops
    let nl = compile_natural_language_recipe("flag abnormal resample ecg 128hz export to edf");
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MedFlagAbnormal)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MedResampleSignal { target_hz } if (*target_hz - 128.0).abs() < 0.01)));
}

#[test]
#[expect(clippy::too_many_lines, reason = "verifies second-pass Wave 24 polish fixes across DICOM 16-bit HU, NIfTI 3D middle slice, FHIR components, C-CDA round-trip, and SI lab units")]
fn wave24_polish_pass2_dicom_hu_roundtrip_nifti_midslice_fhir_components_cda_and_si_units() {
    use std::path::Path;

    // 1. Lossless 16-bit signed CT DICOM HU round-trip + StudyDate HIPAA redaction
    let mut dcm = vec![0u8; 128];
    dcm.extend_from_slice(b"DICM");
    let mut push_dcm = |g: u16, e: u16, vr: &[u8; 2], v: &[u8]| {
        dcm.extend_from_slice(&g.to_le_bytes());
        dcm.extend_from_slice(&e.to_le_bytes());
        dcm.extend_from_slice(vr);
        let pad = v.len() % 2;
        dcm.extend_from_slice(&((v.len() + pad) as u16).to_le_bytes());
        dcm.extend_from_slice(v);
        if pad == 1 {
            dcm.push(b' ');
        }
    };
    push_dcm(0x0008, 0x0020, b"DA", b"20260415");
    push_dcm(0x0008, 0x0060, b"CS", b"CT");
    push_dcm(0x0010, 0x0010, b"PN", b"DOE^CASEY");
    push_dcm(0x0028, 0x0010, b"US", &8u16.to_le_bytes());
    push_dcm(0x0028, 0x0011, b"US", &8u16.to_le_bytes());
    push_dcm(0x0028, 0x0100, b"US", &16u16.to_le_bytes());
    push_dcm(0x0028, 0x0103, b"US", &1u16.to_le_bytes()); // signed i16 HU directly
    push_dcm(0x0028, 0x1050, b"DS", b"40");
    push_dcm(0x0028, 0x1051, b"DS", b"400");
    dcm.extend_from_slice(&0x7FE0u16.to_le_bytes());
    dcm.extend_from_slice(&0x0010u16.to_le_bytes());
    dcm.extend_from_slice(b"OW\0\0");
    dcm.extend_from_slice(&((8 * 8 * 2) as u32).to_le_bytes());
    for i in 0..(8 * 8usize) {
        let hu: i16 = if i < 20 { -1000 } else if i < 44 { 40 } else { 1000 };
        dcm.extend_from_slice(&hu.to_le_bytes());
    }

    let before_insp = inspect_bytes(&dcm, Some(Path::new("signed_ct.dcm"))).expect("inspect signed CT");
    assert!(
        before_insp
            .med
            .as_ref()
            .expect("med")
            .phi_findings
            .iter()
            .any(|f| f.contains("study_date"))
    );

    let rt = process_bytes(
        &dcm,
        Some(Path::new("signed_ct.dcm")),
        &[Operation::MedDeidentifyHipaa],
        Some(Format::Dicom),
        None,
    )
    .expect("deidentify signed CT -> DICOM");
    assert_eq!(rt.after.med.as_ref().expect("rt med").phi_findings.len(), 0);
    assert!(!String::from_utf8_lossy(&rt.bytes).contains("20260415"));
    // Verify 16-bit OW PixelData preserved Hounsfield range via DICOM -> NIfTI float32 slice
    let nii = process_bytes(&rt.bytes, Some(Path::new("clean.dcm")), &[], Some(Format::Nifti), None)
        .expect("clean DICOM -> NIfTI");
    let vox0 = f32::from_le_bytes([nii.bytes[352], nii.bytes[353], nii.bytes[354], nii.bytes[355]]);
    let vox_last_off = 352 + 63 * 4;
    let vox_last = f32::from_le_bytes([
        nii.bytes[vox_last_off],
        nii.bytes[vox_last_off + 1],
        nii.bytes[vox_last_off + 2],
        nii.bytes[vox_last_off + 3],
    ]);
    assert!((vox0 + 1000.0).abs() < 2.0, "expected -1000 HU preserved, got {vox0}");
    assert!((vox_last - 1000.0).abs() < 2.0, "expected +1000 HU preserved, got {vox_last}");

    // 2. 128x128x6 NIfTI-1 strided middle-slice extraction with scl_slope=2.0, scl_inter=-100.0
    let mut nii3d = vec![0u8; 352];
    nii3d[0..4].copy_from_slice(&348i32.to_le_bytes());
    nii3d[40..42].copy_from_slice(&3i16.to_le_bytes());
    nii3d[42..44].copy_from_slice(&128i16.to_le_bytes());
    nii3d[44..46].copy_from_slice(&128i16.to_le_bytes());
    nii3d[46..48].copy_from_slice(&6i16.to_le_bytes());
    nii3d[70..72].copy_from_slice(&4i16.to_le_bytes()); // INT16
    nii3d[72..74].copy_from_slice(&16i16.to_le_bytes());
    nii3d[108..112].copy_from_slice(&352.0f32.to_le_bytes());
    nii3d[112..116].copy_from_slice(&2.0f32.to_le_bytes()); // scl_slope
    nii3d[116..120].copy_from_slice(&(-100.0f32).to_le_bytes()); // scl_inter
    nii3d[344..348].copy_from_slice(b"n+1\0");
    for z in 0..6usize {
        let raw_val: i16 = if z == 3 { 300 } else { 0 };
        for _ in 0..(128 * 128) {
            nii3d.extend_from_slice(&raw_val.to_le_bytes());
        }
    }
    let nii_out = process_bytes(&nii3d, Some(Path::new("brain.nii")), &[], Some(Format::Nifti), None)
        .expect("re-encode 128x128x6 NIfTI");
    // Encoded NIfTI header must report slices = 1 to match its 2D preview payload
    let enc_slices = i16::from_le_bytes([nii_out.bytes[46], nii_out.bytes[47]]);
    assert_eq!(enc_slices, 1);
    let mid_vox = f32::from_le_bytes([
        nii_out.bytes[352],
        nii_out.bytes[353],
        nii_out.bytes[354],
        nii_out.bytes[355],
    ]);
    assert!((mid_vox - 500.0).abs() < 1.0, "expected middle slice 300*2-100 = 500.0, got {mid_vox}");

    // 3. FHIR Blood Pressure Observation.component + C-CDA ref-range/timestamp round-trip + L/H flags
    let bp_fhir = br#"{
        "resourceType": "Bundle",
        "type": "collection",
        "entry": [{
            "resource": {
                "resourceType": "Observation",
                "code": { "coding": [{ "code": "85354-9", "display": "Blood pressure" }] },
                "effectiveDateTime": "2026-03-10T09:15:00Z",
                "note": [{ "text": "Seated left arm measurement" }],
                "component": [
                    {
                        "code": { "coding": [{ "code": "8480-6", "display": "Systolic BP" }] },
                        "valueQuantity": { "value": 152, "unit": "mm[Hg]" },
                        "referenceRange": [{ "text": "90-120" }]
                    },
                    {
                        "code": { "coding": [{ "code": "8462-4", "display": "Diastolic BP" }] },
                        "valueQuantity": { "value": 54, "unit": "mm[Hg]" },
                        "referenceRange": [{ "text": "60-80" }]
                    }
                ]
            }
        }]
    }"#;
    let bp_cda = process_bytes(
        bp_fhir,
        Some(Path::new("bp.fhir.json")),
        &[Operation::MedFlagAbnormal],
        Some(Format::Cda),
        None,
    )
    .expect("BP FHIR -> C-CDA");
    let cda_str = String::from_utf8_lossy(&bp_cda.bytes);
    assert!(cda_str.contains("8480-6"));
    assert!(cda_str.contains("8462-4"));
    assert!(cda_str.contains("<referenceRange>"));
    assert!(cda_str.contains("90-120"));
    assert!(cda_str.contains("2026-03-10T09:15:00Z"));
    assert!(cda_str.contains("code=\"H\""));
    assert!(cda_str.contains("code=\"L\""));

    let bp_hl7 = process_bytes(&bp_cda.bytes, Some(Path::new("bp.cda")), &[], Some(Format::Hl7), None)
        .expect("BP C-CDA -> HL7");
    let hl7_str = String::from_utf8_lossy(&bp_hl7.bytes);
    assert!(hl7_str.contains("|90-120|H|"));
    assert!(hl7_str.contains("|60-80|L|"));
    assert!(hl7_str.contains("Seated left arm measurement"));

    // 4. Expanded SI/UCUM lab conversions (Creatinine, BUN, Calcium, Bilirubin) + negative-bound range + idempotency
    let chem_hl7 = concat!(
        "MSH|^~\\&|LAB|HOSP|||20260310||ORU^R01|1|P|2.5.1\r",
        "OBX|1|NM|2160-0^Creatinine||1.5|mg/dL|0.6-1.2|N|||F\r",
        "OBX|2|NM|3094-0^BUN||20|mg/dL|7-20|N|||F\r",
        "OBX|3|NM|17861-6^Calcium||9.5|mg/dL|8.5-10.2|N|||F\r",
        "OBX|4|NM|1975-2^Bilirubin||2.0|mg/dL|0.1-1.2|N|||F\r",
        "OBX|5|NM|BE^Base Excess||-6.5|mmol/L|-2.0-2.0|N|||F\r"
    )
    .as_bytes();
    let pass1 = process_bytes(
        chem_hl7,
        Some(Path::new("chem.hl7")),
        &[Operation::MedNormalizeUnits, Operation::MedFlagAbnormal],
        Some(Format::FhirJson),
        None,
    )
    .expect("normalize chem panel");
    let p1_txt = String::from_utf8_lossy(&pass1.bytes);
    assert!(p1_txt.contains("umol/L"));
    assert!(p1_txt.contains("mmol/L"));
    // Creatinine (1.5 > 1.2), Bilirubin (2.0 > 1.2), and Base Excess (-6.5 < -2.0) must be flagged abnormal!
    assert_eq!(pass1.after.med.as_ref().expect("p1 med").abnormal_count, 3);

    // Second pass of MedNormalizeUnits must be idempotent (0 observations normalized)
    let pass2 = process_bytes(
        &pass1.bytes,
        Some(Path::new("chem.fhir.json")),
        &[Operation::MedNormalizeUnits],
        Some(Format::FhirJson),
        None,
    )
    .expect("idempotent normalize pass 2");
    assert!(
        pass2
            .applied_ops
            .iter()
            .any(|s| s.contains("0 observations normalized")),
        "expected idempotent 0 normalized, got {:?}",
        pass2.applied_ops
    );
}

#[test]
#[expect(clippy::too_many_lines, reason = "end-to-end Wave 25 game dev, voxels, mocap, tilemap, sprite, atlas, PBR material, and dialogue suite")]
fn wave25_game_dev_vox_bvh_tmx_ldtk_aseprite_bmfont_atlas_mtl_yarn() {
    use std::path::Path;
    use export2_core::{
        AssetPolicy, MediaKind, check_bytes, compile_natural_language_recipe, diff_bytes,
        explode_bytes, merge_game,
    };

    // 1. Tiled TMX -> inspect hidden layer -> policy auto-fix -> cross-convert across all 9 game formats + SVG/PNG
    let tmx = br#"<?xml version="1.0" encoding="UTF-8"?>
<map version="1.10" orientation="orthogonal" width="4" height="3" tilewidth="16" tileheight="16">
  <layer id="1" name="Ground" width="4" height="3">
    <data encoding="csv">1,1,1,1,1,2,2,1,1,1,1,1</data>
  </layer>
  <layer id="2" name="Debug" width="4" height="3" visible="0">
    <data encoding="csv">0,0,0,0,0,3,0,0,0,0,0,0</data>
  </layer>
  <objectgroup id="3" name="Entities">
    <object id="10" name="Spawn" x="16" y="16" width="16" height="16"/>
  </objectgroup>
</map>"#;
    let tmx_info = inspect_bytes(tmx, Some(Path::new("level.tmx"))).expect("inspect tmx");
    assert_eq!(tmx_info.kind, MediaKind::Game);
    let g = tmx_info.game.as_ref().expect("game info");
    assert_eq!(g.layer_count, 2);
    assert_eq!(g.hidden_layer_count, 1);
    assert_eq!(g.region_count, 1);

    let hid_pol = AssetPolicy {
        forbid_game_hidden_layers: true,
        ..Default::default()
    };
    let chk = check_bytes("level.tmx", tmx, &hid_pol, true).expect("autofix hidden game layer");
    assert!(chk.fixed);
    assert_eq!(chk.violations.len(), 0);
    let clean_tmx = chk.fixed_bytes.as_ref().expect("fixed tmx");

    let all_game = [
        Format::Vox,
        Format::Bvh,
        Format::Tmx,
        Format::Ldtk,
        Format::Aseprite,
        Format::Bmfont,
        Format::Atlas,
        Format::Mtl,
        Format::Yarn,
    ];
    for target in all_game {
        let conv = process_bytes(clean_tmx, Some(Path::new("clean.tmx")), &[], Some(target), None)
            .expect("cross-convert tmx");
        assert_eq!(conv.output_format, target);
        let reinsp = inspect_bytes(&conv.bytes, Some(Path::new(&format!("out.{}", target.extension()))))
            .expect("re-inspect game target");
        assert_eq!(reinsp.kind, MediaKind::Game);
        assert!(reinsp.game.is_some());
    }

    // 2. MagicaVoxel VOX -> scale 0.5x + quantize 8 colors + isometric SVG (#game-palette-bar) & PNG
    let vox = process_bytes(
        clean_tmx,
        Some(Path::new("clean.tmx")),
        &[],
        Some(Format::Vox),
        None,
    )
    .expect("generate vox");
    assert_eq!(Format::sniff_bytes(&vox.bytes), Some(Format::Vox));
    let vox_q = process_bytes(
        &vox.bytes,
        Some(Path::new("model.vox")),
        &[
            Operation::GameScaleVoxels { factor: 2.0 },
            Operation::GameQuantizePalette { max_colors: 8 },
        ],
        Some(Format::Vox),
        None,
    )
    .expect("scale + quantize vox");
    assert_eq!(vox_q.after.game.as_ref().expect("vox game").voxel_count, 32);
    let vox_svg = process_bytes(&vox_q.bytes, Some(Path::new("model.vox")), &[], Some(Format::Svg), None)
        .expect("vox -> svg");
    let vox_svg_txt = String::from_utf8_lossy(&vox_svg.bytes);
    assert!(vox_svg_txt.contains("id=\"game-chart\""));
    assert!(vox_svg_txt.contains("id=\"game-stage-panel\""));
    assert!(vox_svg_txt.contains("id=\"game-audit-panel\""));
    assert!(vox_svg_txt.contains("id=\"game-palette-bar\""));
    let vox_png = process_bytes(&vox_q.bytes, Some(Path::new("model.vox")), &[], Some(Format::Png), None)
        .expect("vox -> png");
    assert_eq!(&vox_png.bytes[0..8], b"\x89PNG\r\n\x1a\n");

    // 3. BVH skeletal mocap: trim + linear FPS resample + max_game_frames auto-fix + GameDiff
    let bvh = b"HIERARCHY\nROOT Hips\n{\n  OFFSET 0 0 0\n  CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation\n  JOINT Spine\n  {\n    OFFSET 0 10 0\n    CHANNELS 3 Zrotation Xrotation Yrotation\n    End Site\n    {\n      OFFSET 0 8 0\n    }\n  }\n}\nMOTION\nFrames: 6\nFrame Time: 0.016667\n0 0 0 0 0 0 0 0 0\n0 1 0 0 2 0 1 0 0\n0 2 0 0 4 0 2 0 0\n0 3 0 0 6 0 3 0 0\n0 4 0 0 8 0 4 0 0\n0 5 0 0 10 0 5 0 0\n";
    let bvh_res = process_bytes(
        bvh,
        Some(Path::new("walk.bvh")),
        &[Operation::GameResampleMocap { target_fps: 30.0 }],
        Some(Format::Bvh),
        None,
    )
    .expect("resample bvh 60 -> 30fps");
    let bvh_g = bvh_res.after.game.as_ref().expect("bvh game");
    assert_eq!(bvh_g.bone_count, 2);
    assert_eq!(bvh_g.frame_count, 3);

    let frame_pol = AssetPolicy {
        max_game_frames: Some(2),
        ..Default::default()
    };
    let bvh_fix = check_bytes("walk.bvh", bvh, &frame_pol, true).expect("autofix max_game_frames");
    assert!(bvh_fix.fixed);
    assert_eq!(bvh_fix.violations.len(), 0);

    let diff = diff_bytes(bvh, Some(Path::new("before.bvh")), &bvh_res.bytes, Some(Path::new("after.bvh")))
        .expect("diff bvh");
    let gd = diff.diff.game_diff.as_ref().expect("game_diff present");
    assert!(gd.frames_delta < 0);

    // 4. Wavefront PBR MTL normalization + Yarn broken-ref audit + unreachable-node pruning + merge_game + explode_game + NL compiler
    let mtl = b"# comment\nnewmtl Steel\nKd 1.5 0.5 0.5\nPr 1.8\nPm -0.2\nmap_Kd tex\\steel.png\n";
    let mtl_pol = AssetPolicy {
        forbid_game_missing_refs: true,
        ..Default::default()
    };
    let mtl_chk = check_bytes("armor.mtl", mtl, &mtl_pol, false).expect("check mtl paths");
    assert!(mtl_chk.violations.iter().any(|v| v.code == "game-missing-ref"));
    let mtl_norm = process_bytes(
        mtl,
        Some(Path::new("armor.mtl")),
        &[Operation::GameNormalizePbr, Operation::GameStripComments],
        Some(Format::Mtl),
        None,
    )
    .expect("normalize pbr mtl");
    let mtl_txt = String::from_utf8_lossy(&mtl_norm.bytes);
    assert!(mtl_txt.contains("tex/steel.png"));
    assert!(!mtl_txt.contains("# comment"));
    assert_eq!(mtl_norm.after.game.as_ref().expect("norm mtl").ref_issues.len(), 0);

    let yarn = b"// intro\ntitle: Start\n---\nNPC: Hello!\n-> Go\n  <<jump Town>>\n-> Broken\n  <<jump MissingNode>>\n===\ntitle: Town\n---\nNPC: Welcome.\n===\ntitle: Orphan\n---\nDev: Unreachable.\n===\n";
    let yarn_chk = check_bytes("quest.yarn", yarn, &mtl_pol, false).expect("check yarn broken jump");
    assert!(yarn_chk.violations.iter().any(|v| v.code == "game-missing-ref"));
    let yarn_pruned = process_bytes(
        yarn,
        Some(Path::new("quest.yarn")),
        &[Operation::GamePruneUnused, Operation::GameStripComments],
        Some(Format::Yarn),
        None,
    )
    .expect("prune unreachable yarn node");
    assert_eq!(yarn_pruned.after.game.as_ref().expect("pruned yarn").node_count, 2);
    assert!(!String::from_utf8_lossy(&yarn_pruned.bytes).contains("Orphan"));

    let exploded = explode_bytes(&yarn_pruned.bytes, Some(Path::new("quest.yarn"))).expect("explode yarn");
    assert!(exploded.receipt.file_count >= 4); // 2 node .yarn + chart.svg + game-audit.json

    let yarn2 = b"title: Shop\n---\nMerchant: Buy potions.\n===\n";
    let merged = merge_game(&[("a.yarn", &yarn_pruned.bytes), ("b.yarn", yarn2)], Format::Yarn)
        .expect("merge yarn scripts");
    let merged_info = inspect_bytes(&merged, Some(Path::new("merged.yarn"))).expect("inspect merged yarn");
    assert_eq!(merged_info.game.as_ref().expect("merged yarn").node_count, 3);

    let nl = compile_natural_language_recipe("strip hidden game layers prune unused normalize pbr resample bvh 30fps export to ldtk");
    assert_eq!(nl.recipe.rules[0].export.format, Some(Format::Ldtk));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::GameStripHiddenLayers)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::GamePruneUnused)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::GameNormalizePbr)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::GameResampleMocap { target_fps } if (*target_fps - 30.0).abs() < 0.01)));

    // 5. Fuzz safety on malformed binary VOX, Aseprite, and text TMX/BVH
    let _ = inspect_bytes(b"VOX \x96\x00\x00\x00truncated", Some(Path::new("bad.vox")));
    let _ = inspect_bytes(b"\x00\x00\x00\x00\xe0\xa5truncated", Some(Path::new("bad.aseprite")));
    let _ = inspect_bytes(b"<map><broken", Some(Path::new("bad.tmx")));
    let _ = inspect_bytes(b"HIERARCHY\n\xff\xfe", Some(Path::new("bad.bvh")));
}

#[test]
#[expect(clippy::too_many_lines, reason = "verifies Wave 25 polish round-trip fidelity, active-color quantization, shortest-arc BVH lerp, Spine 4.x, XML BMFont, and MTL auto-fix")]
fn wave25_polish_fidelity_roundtrip_and_visuals() {
    use std::path::Path;
    use export2_core::{AssetPolicy, check_bytes, compile_natural_language_recipe};

    // 1. MagicaVoxel solid 2x scaling, 0.5x downscaling, active-color quantization, and 3-face shaded isometric SVG
    let vox_src = process_bytes(
        br#"<?xml version="1.0"?><map width="2" height="2" tilewidth="16" tileheight="16"><layer id="1" name="G" width="2" height="2"><data encoding="csv">1,1,1,1</data></layer></map>"#,
        Some(Path::new("seed.tmx")),
        &[],
        Some(Format::Vox),
        None,
    )
    .expect("seed vox");
    let vox_up = process_bytes(
        &vox_src.bytes,
        Some(Path::new("m.vox")),
        &[Operation::GameScaleVoxels { factor: 2.0 }],
        Some(Format::Vox),
        None,
    )
    .expect("2x solid vox");
    assert_eq!(vox_up.after.game.as_ref().expect("vox up").voxel_count, 32);
    let vox_q = process_bytes(
        &vox_up.bytes,
        Some(Path::new("m.vox")),
        &[
            Operation::GameScaleVoxels { factor: 0.5 },
            Operation::GameQuantizePalette { max_colors: 2 },
        ],
        Some(Format::Vox),
        None,
    )
    .expect("0.5x + quantize 2 colors");
    let vox_g = vox_q.after.game.as_ref().expect("vox q");
    assert_eq!(vox_g.voxel_count, 4);
    assert!(vox_g.palette_size <= 2, "expected <= 2 active colors, got {}", vox_g.palette_size);
    let vox_svg = process_bytes(&vox_q.bytes, Some(Path::new("m.vox")), &[], Some(Format::Svg), None)
        .expect("vox shaded svg");
    let vox_svg_txt = String::from_utf8_lossy(&vox_svg.bytes);
    assert!(vox_svg_txt.contains("<polygon points="), "expected 3-face isometric voxel polygons");
    assert!(vox_svg_txt.contains("id=\"game-palette-bar\""));

    // 2. LDtk non-duplicating round-trip + gridTiles parsing + tilemap+entity overlay SVG
    let ldtk = br#"{
      "jsonVersion": "1.5.3",
      "defaultGridSize": 16,
      "levels": [{
        "identifier": "Dungeon_01",
        "pxWid": 64,
        "pxHei": 48,
        "layerInstances": [
          {
            "__identifier": "Tiles",
            "__type": "Tiles",
            "__cWid": 4,
            "__cHei": 3,
            "__gridSize": 16,
            "__opacity": 1.0,
            "visible": true,
            "intGridCsv": [],
            "gridTiles": [
              { "px": [0, 0], "t": 1 },
              { "px": [16, 0], "t": 2 },
              { "px": [32, 16], "t": 3 }
            ],
            "entityInstances": []
          },
          {
            "__identifier": "Entities",
            "__type": "Entities",
            "__cWid": 4,
            "__cHei": 3,
            "__gridSize": 16,
            "__opacity": 1.0,
            "visible": true,
            "intGridCsv": [],
            "entityInstances": [
              { "__identifier": "Hero", "px": [16, 16], "width": 16, "height": 16 }
            ]
          }
        ]
      }]
    }"#;
    let ldtk_rt1 = process_bytes(ldtk, Some(Path::new("d.ldtk")), &[], Some(Format::Ldtk), None)
        .expect("ldtk rt1");
    let ldtk_rt2 = process_bytes(&ldtk_rt1.bytes, Some(Path::new("d.ldtk")), &[], Some(Format::Ldtk), None)
        .expect("ldtk rt2");
    assert_eq!(
        ldtk_rt1.after.game.as_ref().expect("rt1").layer_count,
        ldtk_rt2.after.game.as_ref().expect("rt2").layer_count,
        "LDtk round-trip must not duplicate Entities layer"
    );
    assert_eq!(ldtk_rt2.after.game.as_ref().expect("rt2").region_count, 1);
    let ldtk_svg = process_bytes(&ldtk_rt1.bytes, Some(Path::new("d.ldtk")), &[], Some(Format::Svg), None)
        .expect("ldtk svg");
    let ldtk_svg_txt = String::from_utf8_lossy(&ldtk_svg.bytes);
    assert!(ldtk_svg_txt.contains("Tilemap Grid &amp; Entity Overlay"));
    assert!(ldtk_svg_txt.contains("Hero"));

    // 3. Tiled TMX lossless orientation, tileset, opacity, object type, XML comments, and <tile gid/> data
    let tmx_xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<map version="1.10" orientation="isometric" width="2" height="2" tilewidth="32" tileheight="16">
  <!-- level author note -->
  <tileset firstgid="1" source="iso.tsx"/>
  <layer id="1" name="Floor" width="2" height="2" opacity="0.75">
    <data><tile gid="1"/><tile gid="2"/><tile gid="0"/><tile gid="3"/></data>
  </layer>
  <objectgroup id="2" name="Entities">
    <object id="5" name="Chest" type="Loot" x="16" y="8" width="16" height="16"/>
  </objectgroup>
</map>"#;
    let tmx_rt = process_bytes(tmx_xml, Some(Path::new("iso.tmx")), &[], Some(Format::Tmx), None)
        .expect("tmx round-trip");
    let tmx_txt = String::from_utf8_lossy(&tmx_rt.bytes);
    assert!(tmx_txt.contains("orientation=\"isometric\""));
    assert!(tmx_txt.contains("source=\"iso.tsx\""));
    assert!(tmx_txt.contains("opacity=\"0.75\""));
    assert!(tmx_txt.contains("type=\"Loot\""));
    assert!(tmx_txt.contains("<!-- level author note -->"));
    assert!(tmx_txt.contains("1,2,\n0,3"));

    // 4. Aseprite binary 0x2018 tags + color_depth round-trip + trim tag rebasing + timeline SVG
    let mut ase = vec![0u8; 128];
    ase[4..6].copy_from_slice(&0xA5E0u16.to_le_bytes());
    ase[6..8].copy_from_slice(&4u16.to_le_bytes()); // 4 frames
    ase[8..10].copy_from_slice(&32u16.to_le_bytes());
    ase[10..12].copy_from_slice(&32u16.to_le_bytes());
    ase[12..14].copy_from_slice(&8u16.to_le_bytes()); // indexed 8-bit
    ase[18..20].copy_from_slice(&100u16.to_le_bytes());
    // Frame 0 with 0x2018 tags chunk ("Idle" [0..1], "Run" [2..3])
    let mut tdata = Vec::new();
    tdata.extend_from_slice(&2u16.to_le_bytes());
    tdata.extend_from_slice(&[0u8; 8]);
    for (name, from, to) in [("Idle", 0u16, 1u16), ("Run", 2u16, 3u16)] {
        tdata.extend_from_slice(&from.to_le_bytes());
        tdata.extend_from_slice(&to.to_le_bytes());
        tdata.push(0);
        tdata.extend_from_slice(&0u16.to_le_bytes());
        tdata.extend_from_slice(&[0u8; 6]);
        tdata.extend_from_slice(&[56, 189, 248, 0]);
        tdata.extend_from_slice(&(name.len() as u16).to_le_bytes());
        tdata.extend_from_slice(name.as_bytes());
    }
    let mut f0_chunks = Vec::new();
    f0_chunks.extend_from_slice(&((6 + tdata.len()) as u32).to_le_bytes());
    f0_chunks.extend_from_slice(&0x2018u16.to_le_bytes());
    f0_chunks.extend_from_slice(&tdata);
    for fidx in 0..4 {
        let chunks = if fidx == 0 { f0_chunks.as_slice() } else { &[] };
        let ccount: u32 = u32::from(fidx == 0);
        let fsize = (16 + chunks.len()) as u32;
        ase.extend_from_slice(&fsize.to_le_bytes());
        ase.extend_from_slice(&0xF1FAu16.to_le_bytes());
        ase.extend_from_slice(&(ccount as u16).to_le_bytes());
        ase.extend_from_slice(&100u16.to_le_bytes());
        ase.extend_from_slice(&[0u8; 2]);
        ase.extend_from_slice(&ccount.to_le_bytes());
        ase.extend_from_slice(chunks);
    }
    let total_ase = ase.len() as u32;
    ase[0..4].copy_from_slice(&total_ase.to_le_bytes());

    let ase_rt = process_bytes(&ase, Some(Path::new("hero.aseprite")), &[], Some(Format::Aseprite), None)
        .expect("aseprite round-trip");
    // Color depth 8 preserved
    assert_eq!(u16::from_le_bytes([ase_rt.bytes[12], ase_rt.bytes[13]]), 8);
    // Tags preserved in JSON report and SVG timeline
    let ase_json = process_bytes(&ase_rt.bytes, Some(Path::new("hero.aseprite")), &[], Some(Format::JsonData), None)
        .expect("aseprite json");
    let ase_json_txt = String::from_utf8_lossy(&ase_json.bytes);
    assert!(ase_json_txt.contains("\"Idle\""));
    assert!(ase_json_txt.contains("\"Run\""));
    let ase_svg = process_bytes(&ase_rt.bytes, Some(Path::new("hero.aseprite")), &[], Some(Format::Svg), None)
        .expect("aseprite svg");
    let ase_svg_txt = String::from_utf8_lossy(&ase_svg.bytes);
    assert!(ase_svg_txt.contains("Aseprite Layers, Timeline &amp; Tags"));
    assert!(ase_svg_txt.contains("id=\"game-palette-bar\""));

    // Trimming frames [2..4] rebases "Run" to [0..1] and drops "Idle"
    let ase_trim = process_bytes(
        &ase_rt.bytes,
        Some(Path::new("hero.aseprite")),
        &[Operation::GameTrimMocap {
            start_frame: 2,
            end_frame: Some(4),
        }],
        Some(Format::JsonData),
        None,
    )
    .expect("trim aseprite frames");
    let trim_txt = String::from_utf8_lossy(&ase_trim.bytes);
    assert!(!trim_txt.contains("\"Idle\""));
    assert!(trim_txt.contains("\"Run\""));
    assert!(trim_txt.contains("\"from_frame\": 0"));
    assert!(trim_txt.contains("\"to_frame\": 1"));

    // 5. BVH shortest-arc rotation lerp across 179 -> -179 deg (must stay near +/-180, NOT 0!)
    let bvh_wrap = b"HIERARCHY\nROOT Spin {\n  OFFSET 0 0 0\n  CHANNELS 4 Xposition Zrotation Xrotation Yrotation\n  End Site {\n    OFFSET 0 5 0\n  }\n}\nMOTION\nFrames: 2\nFrame Time: 0.033333\n0 179 0 0\n10 -179 0 0\n";
    let bvh_up = process_bytes(
        bvh_wrap,
        Some(Path::new("spin.bvh")),
        &[Operation::GameResampleMocap { target_fps: 60.0 }],
        Some(Format::Bvh),
        None,
    )
    .expect("resample wrap bvh");
    let bvh_txt = String::from_utf8_lossy(&bvh_up.bytes);
    assert!(bvh_txt.contains("ROOT Spin\n"), "trailing brace should be stripped from bone name");
    // Midpoint Zrotation between 179 and -179 must be ~180 (abs > 170), never ~0
    let frame_lines: Vec<&str> = bvh_txt
        .lines()
        .skip_while(|l| !l.starts_with("Frame Time:"))
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .collect();
    assert!(frame_lines.len() >= 3);
    let mid_zrot: f64 = frame_lines[1]
        .split_whitespace()
        .nth(1)
        .expect("mid zrot")
        .parse()
        .expect("parse zrot");
    assert!(mid_zrot.abs() > 170.0, "expected shortest-arc angle near +/-180, got {mid_zrot}");

    // 6. Spine 4.x `bounds:` + multi-page `.atlas` + format/filter/repeat preservation
    let spine4 = b"\npage1.png\nsize: 512,512\nformat: RGBA4444\nfilter: Nearest,Nearest\nrepeat: xy\nhero_idle\n  bounds: 10, 20, 64, 64\n  offsets: 2, 4, 64, 64\n  rotate: 90\n\npage2.png\nsize: 512,512\nformat: RGBA4444\nhero_run\n  bounds: 80, 20, 48, 48\n";
    let atlas_rt = process_bytes(spine4, Some(Path::new("hero.atlas")), &[], Some(Format::Atlas), None)
        .expect("spine4 atlas round-trip");
    let atlas_g = atlas_rt.after.game.as_ref().expect("atlas game");
    assert_eq!(atlas_g.region_count, 2, "page2.png must not become a fake sprite region");
    let atlas_txt = String::from_utf8_lossy(&atlas_rt.bytes);
    assert!(atlas_txt.contains("format: RGBA4444"));
    assert!(atlas_txt.contains("filter: Nearest,Nearest"));
    assert!(atlas_txt.contains("repeat: xy"));
    assert!(atlas_txt.contains("xy: 10, 20"));
    assert!(atlas_txt.contains("size: 64, 64"));
    assert!(atlas_txt.contains("offset: 2, 4"));

    // 7. AngelCode XML BMFont + xoffset/yoffset/base round-trip
    let xml_fnt = br#"<?xml version="1.0"?>
<font>
  <info face="PixelBold" size="24" padding="2,2,2,2" spacing="1,1"/>
  <common lineHeight="28" base="22" scaleW="256" scaleH="256" pages="1"/>
  <pages><page id="0" file="pixel_0.png"/></pages>
  <chars count="1">
    <char id="65" x="4" y="6" width="14" height="18" xoffset="1" yoffset="3" xadvance="16"/>
  </chars>
  <kernings count="1">
    <kerning first="65" second="86" amount="-2"/>
  </kernings>
</font>"#;
    let fnt_rt = process_bytes(xml_fnt, Some(Path::new("ui.fnt")), &[], Some(Format::Bmfont), None)
        .expect("xml bmfont -> text bmfont");
    let fnt_txt = String::from_utf8_lossy(&fnt_rt.bytes);
    assert!(fnt_txt.contains("face=\"PixelBold\""));
    assert!(fnt_txt.contains("base=22"));
    assert!(fnt_txt.contains("xoffset=1 yoffset=3 xadvance=16"));

    // 8. Wavefront MTL Ka/Ke/Ni/illum preservation + out-of-range PBR policy auto-fix
    let mtl_oob = b"newmtl NeonGlass\nKa 0.1 0.1 0.1\nKd 0.2 0.8 1.0\nKs 0.9 0.9 0.9\nKe 0.0 0.5 1.0\nNi 1.52\nillum 2\nPr 1.75\nPm 0.2\n";
    let ref_pol = AssetPolicy {
        forbid_game_missing_refs: true,
        ..Default::default()
    };
    let mtl_chk = check_bytes("glass.mtl", mtl_oob, &ref_pol, true).expect("autofix mtl pbr");
    assert!(mtl_chk.fixed, "MTL game-missing-ref should be auto-fixable");
    assert_eq!(mtl_chk.violations.len(), 0);
    let fixed_mtl = String::from_utf8_lossy(mtl_chk.fixed_bytes.as_ref().expect("fixed mtl"));
    assert!(fixed_mtl.contains("Ka 0.1000 0.1000 0.1000"));
    assert!(fixed_mtl.contains("Ke 0.0000 0.5000 1.0000"));
    assert!(fixed_mtl.contains("Ni 1.5200"));
    assert!(fixed_mtl.contains("illum 2"));
    assert!(fixed_mtl.contains("Pr 1.0000"));

    // 9. Yarn indentation preservation, <<detour>>, position:, and SVG directed edges
    let yarn_adv = b"title: Start\nposition: 120,240\n---\nHero: Ready?\n-> Yes\n    <<detour Shop>>\n    <<jump End>>\n===\ntitle: Shop\n---\nClerk: Welcome!\n===\ntitle: End\n---\nNarrator: Done.\n===\n";
    let yarn_rt = process_bytes(yarn_adv, Some(Path::new("story.yarn")), &[], Some(Format::Yarn), None)
        .expect("yarn round-trip");
    let yarn_txt = String::from_utf8_lossy(&yarn_rt.bytes);
    assert!(yarn_txt.contains("position: 120,240"));
    assert!(yarn_txt.contains("    <<detour Shop>>"), "leading Yarn indentation must be preserved");
    let yarn_svg = process_bytes(&yarn_rt.bytes, Some(Path::new("story.yarn")), &[], Some(Format::Svg), None)
        .expect("yarn svg graph");
    let yarn_svg_txt = String::from_utf8_lossy(&yarn_svg.bytes);
    assert!(yarn_svg_txt.contains("<path d=\"M "), "expected directed jump edge paths in Yarn SVG");

    // 10. NL compiler: `quantize palette 8 colors` must NOT emit MusicQuantize
    let nl = compile_natural_language_recipe("quantize palette 8 colors and trim mocap 30 frames export to vox");
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::GameQuantizePalette { max_colors: 8 })));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::GameTrimMocap { end_frame: Some(30), .. })));
    assert!(!nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::MusicQuantize { .. })));
}

#[test]
#[expect(clippy::too_many_lines, reason = "end-to-end Wave 26 automotive, robotics, CAN, ROS 2 MCAP, URDF/SDF, NMEA, InfluxDB LP, and MAVLink suite")]
fn wave26_automotive_robotics_and_iot_telemetry() {
    use std::path::Path;
    use export2_core::{
        AssetPolicy, MediaKind, check_bytes, compile_natural_language_recipe, diff_bytes,
        explode_bytes, merge_telemetry,
    };

    // 1. SocketCAN candump -> detect CAN_ERR_FLAG -> policy auto-fix -> cross-convert all 9 telemetry formats + SVG/PNG
    let candump = concat!(
        "# SocketCAN bench trace\n",
        "(1700000100.000000) can0 100#1A2B004000000000\n",
        "(1700000100.050000) can0 201#0500123400000000\n",
        "(1700000100.075000) can0 20000004#0000000000000000\n",
        "(1700000100.100000) can0 100#2231004400000000\n",
    )
    .as_bytes();
    let cd_info = inspect_bytes(candump, Some(Path::new("bus.candump"))).expect("inspect candump");
    assert_eq!(cd_info.kind, MediaKind::Telemetry);
    let t = cd_info.telemetry.as_ref().expect("telemetry info");
    assert_eq!(t.message_count, 4);
    assert_eq!(t.error_count, 1);

    let err_pol = AssetPolicy {
        forbid_telem_errors: true,
        ..Default::default()
    };
    let chk = check_bytes("bus.candump", candump, &err_pol, true).expect("autofix can errors");
    assert!(chk.fixed);
    assert_eq!(chk.violations.len(), 0);
    let clean_cd = chk.fixed_bytes.as_ref().expect("fixed candump");

    let all_telem = [
        Format::Dbc,
        Format::CanAsc,
        Format::Candump,
        Format::Mcap,
        Format::Urdf,
        Format::GazeboSdf,
        Format::Nmea,
        Format::InfluxLp,
        Format::Waypoints,
    ];
    for target in all_telem {
        let conv = process_bytes(clean_cd, Some(Path::new("clean.candump")), &[], Some(target), None)
            .unwrap_or_else(|e| panic!("candump -> {target} failed: {e}"));
        assert_eq!(conv.output_format, target);
        let reinsp = inspect_bytes(
            &conv.bytes,
            Some(Path::new(&format!("out.{}", target.extension()))),
        )
        .unwrap_or_else(|e| panic!("re-inspect {target} failed: {e}"));
        assert_eq!(reinsp.kind, MediaKind::Telemetry);
        assert!(reinsp.telemetry.is_some());
    }

    // 2. Binary MCAP magic sniffing + timestamp rebasing + resampling + TelemetryDiff + SVG/PNG
    let mcap = process_bytes(
        clean_cd,
        Some(Path::new("clean.candump")),
        &[
            Operation::TelemRebaseTime { start_sec: 0.0 },
            Operation::TelemResample { target_hz: 10.0 },
        ],
        Some(Format::Mcap),
        None,
    )
    .expect("candump -> rebased mcap");
    assert_eq!(Format::sniff_bytes(&mcap.bytes), Some(Format::Mcap));
    assert_eq!(&mcap.bytes[0..8], b"\x89MCAP0\r\n");

    let diff = diff_bytes(
        candump,
        Some(Path::new("before.candump")),
        &mcap.bytes,
        Some(Path::new("after.mcap")),
    )
    .expect("diff candump -> mcap");
    let td = diff.diff.telemetry_diff.as_ref().expect("telemetry_diff present");
    assert!(td.errors_delta < 0);

    let mcap_svg = process_bytes(&mcap.bytes, Some(Path::new("out.mcap")), &[], Some(Format::Svg), None)
        .expect("mcap -> svg");
    let mcap_svg_txt = String::from_utf8_lossy(&mcap_svg.bytes);
    assert!(mcap_svg_txt.contains("id=\"telem-chart\""));
    assert!(mcap_svg_txt.contains("id=\"telem-stage-panel\""));
    assert!(mcap_svg_txt.contains("id=\"telem-audit-panel\""));
    assert!(mcap_svg_txt.contains("id=\"telem-signal-bar\""));

    let mcap_png = process_bytes(&mcap.bytes, Some(Path::new("out.mcap")), &[], Some(Format::Png), None)
        .expect("mcap -> png");
    assert_eq!(&mcap_png.bytes[0..8], b"\x89PNG\r\n\x1a\n");

    // 3. ROS URDF joint/mass safety audit -> policy auto-fix -> Gazebo SDF conversion
    let urdf = br#"<?xml version="1.0"?>
<robot name="arm6">
  <link name="base_link"><inertial><mass value="4.0"/></inertial></link>
  <link name="wrist_link"><visual><geometry><box size="0.1 0.1 0.1"/></geometry></visual></link>
  <joint name="wrist_pitch" type="revolute">
    <parent link="base_link"/>
    <child link="wrist_link"/>
  </joint>
</robot>"#;
    let robot_pol = AssetPolicy {
        forbid_robot_invalid_joints: true,
        ..Default::default()
    };
    let urdf_chk = check_bytes("arm.urdf", urdf, &robot_pol, true).expect("autofix urdf");
    assert!(urdf_chk.fixed);
    assert_eq!(urdf_chk.violations.len(), 0);
    let fixed_urdf = urdf_chk.fixed_bytes.as_ref().expect("fixed urdf");
    let gsdf = process_bytes(
        fixed_urdf,
        Some(Path::new("arm.urdf")),
        &[Operation::TelemClampLimits {
            max_altitude_m: None,
            max_speed_mps: Some(1.5),
            max_effort: Some(25.0),
        }],
        Some(Format::GazeboSdf),
        None,
    )
    .expect("urdf -> gazebo sdf");
    let gsdf_txt = String::from_utf8_lossy(&gsdf.bytes);
    assert!(gsdf_txt.contains("<sdf version="));
    assert!(gsdf_txt.contains("<effort>25.00</effort>"));
    assert!(gsdf_txt.contains("<velocity>1.50</velocity>"));

    // 4. NMEA XOR checksum audit + GPS PII anonymization + MAVLink waypoint altitude clamp
    let nmea = concat!(
        "$GPGGA,120000.00,3746.4940,N,12225.1640,W,1,09,0.8,180.0,M,0.0,M,,*4F\r\n",
        "$GPGGA,120001.00,3746.5120,N,12225.1400,W,1,09,0.8,190.0,M,0.0,M,,*00\r\n",
    )
    .as_bytes();
    let gps_pol = AssetPolicy {
        forbid_telem_errors: true,
        forbid_telem_gps_pii: true,
        ..Default::default()
    };
    let nmea_chk = check_bytes("track.nmea", nmea, &gps_pol, true).expect("autofix nmea");
    assert!(nmea_chk.fixed);
    assert_eq!(nmea_chk.violations.len(), 0);
    let wpl = process_bytes(
        nmea_chk.fixed_bytes.as_ref().expect("fixed nmea"),
        Some(Path::new("track.nmea")),
        &[Operation::TelemClampLimits {
            max_altitude_m: Some(120.0),
            max_speed_mps: None,
            max_effort: None,
        }],
        Some(Format::Waypoints),
        None,
    )
    .expect("nmea -> clamped waypoints");
    let wpl_txt = String::from_utf8_lossy(&wpl.bytes);
    assert!(wpl_txt.contains("QGC WPL 110"));
    assert!(wpl_txt.contains("120.00"));

    // 5. DBC SI unit normalization + merge_telemetry + explode_telemetry + NL compiler + fuzz safety
    let dbc = b"VERSION \"1.0\"\nBU_: ECU1\nBO_ 256 SpeedMsg: 8 ECU1\n SG_ Speed : 0|16@1+ (1,0) [0|100] \"mph\" ECU1\n";
    let dbc_si = process_bytes(
        dbc,
        Some(Path::new("car.dbc")),
        &[Operation::TelemNormalizeUnits],
        Some(Format::Dbc),
        None,
    )
    .expect("normalize dbc units");
    assert!(String::from_utf8_lossy(&dbc_si.bytes).contains("\"m/s\""));

    let merged = merge_telemetry(&[("a.candump", clean_cd), ("b.mcap", &mcap.bytes)], Format::Candump)
        .expect("merge telemetry");
    let merged_info = inspect_bytes(&merged, Some(Path::new("merged.candump"))).expect("inspect merged");
    assert!(merged_info.telemetry.as_ref().expect("merged telem").message_count >= 5);

    let exploded = explode_bytes(clean_cd, Some(Path::new("clean.candump"))).expect("explode candump");
    assert!(exploded.receipt.file_count >= 4); // 2 IDs + chart.svg + telemetry-audit.json

    let nl = compile_natural_language_recipe(
        "strip can errors anonymize gps audit robot resample telemetry 20hz clamp altitude 100m export to mcap",
    );
    assert_eq!(nl.recipe.rules[0].export.format, Some(Format::Mcap));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::TelemStripErrors)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::TelemAnonymizeGps { .. })));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::TelemAuditRobot)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::TelemResample { target_hz } if (*target_hz - 20.0).abs() < 0.01)));

    // Malformed fuzz safety
    let _ = inspect_bytes(b"\x89MCAP0\r\n\x05\xff\xff\xff\xff\xff\xff\xff\xff", Some(Path::new("bad.mcap")));
    let _ = inspect_bytes(b"<robot><broken", Some(Path::new("bad.urdf")));
    let _ = inspect_bytes(b"$GPGGA,bad*ZZ\n", Some(Path::new("bad.nmea")));
}

#[test]
#[expect(clippy::too_many_lines, reason = "covers Wave 26 telemetry polish regressions end-to-end")]
fn wave26_telemetry_polish_regressions() {
    use export2_core::nl::compile_natural_language_recipe;
    use std::path::Path;

    // 1. Content sniffing (no filename) + .sdf / .asc disambiguation
    let dbc_raw = b"VERSION \"2.1\"\nBU_: BMS VCU\nBO_ 256 PackState: 6 BMS\n SG_ PackVoltage : 0|16@0- (0.1,0) [-500|500] \"V\" VCU\nBO_ 512 MotorCmd: 8 VCU\n SG_ Torque : 0|16@1+ (0.5,-100) [-100|100] \"Nm\" BMS\n";
    assert_eq!(Format::detect(None, dbc_raw).unwrap(), Format::Dbc);

    let canasc_dec = b"date Tue Dec 30 12:00:00.000 pm 2026\nbase dec  timestamps absolute\nBegin Triggerblock Tue Dec 30 12:00:00.000 pm 2026\n   0.100000 1  256             Rx   d 4 01 02 03 04\n   0.200000 CANFD 1 Rx 512 1 0 8 4 AA BB CC DD\nEnd TriggerBlock\n";
    assert_eq!(Format::detect(None, canasc_dec).unwrap(), Format::CanAsc);
    assert_eq!(Format::detect(Some(Path::new("trace.asc")), canasc_dec).unwrap(), Format::CanAsc);
    let pgp_asc = b"-----BEGIN PGP PUBLIC KEY BLOCK-----\n\nmQENBF...\n-----END PGP PUBLIC KEY BLOCK-----\n";
    assert_eq!(Format::detect(Some(Path::new("key.asc")), pgp_asc).unwrap(), Format::Pgp);

    let canasc_info = inspect_bytes(canasc_dec, None).expect("inspect base dec + CANFD canasc");
    assert_eq!(canasc_info.telemetry.as_ref().unwrap().message_count, 2);
    // 256 decimal = 0x100, 512 decimal = 0x200
    assert_eq!(canasc_info.telemetry.as_ref().unwrap().preview_items[0].name, "0x100");
    assert_eq!(canasc_info.telemetry.as_ref().unwrap().preview_items[1].name, "0x200");

    let candump_fd = b"(100.000000) can0 123##1DEADBEEFCAFEBABE\n(101.000000) can0 20000004#00000000\n";
    assert_eq!(Format::detect(None, candump_fd).unwrap(), Format::Candump);
    let fd_info = inspect_bytes(candump_fd, None).expect("inspect SocketCAN CANFD");
    assert_eq!(fd_info.telemetry.as_ref().unwrap().message_count, 2);
    assert_eq!(fd_info.telemetry.as_ref().unwrap().error_count, 1);

    let gsdf_xml = br#"<?xml version="1.0"?><sdf version="1.9"><world name="sim"><model name="bot"><link name="base"><inertial><mass>2.5</mass></inertial><visual name="v"><geometry><cylinder/></geometry></visual></link><joint name="arm_j" type="revolute"><parent>base</parent><child>missing_arm</child></joint></model></world></sdf>"#;
    assert_eq!(Format::detect(None, gsdf_xml).unwrap(), Format::GazeboSdf);
    assert_eq!(Format::detect(Some(Path::new("robot.sdf")), gsdf_xml).unwrap(), Format::GazeboSdf);
    let bio_mol = b"Benzene\n  Export2\n\n  6  6  0  0  0  0            999 V2000\nM  END\n$$$$\n";
    assert_eq!(Format::detect(Some(Path::new("mol.sdf")), bio_mol).unwrap(), Format::Sdf);

    // 2. DBC filter_ids filters signals too, and preserves DLC, TX ECU, @0- endian/sign, and receivers
    let dbc_filt = process_bytes(
        dbc_raw,
        Some(Path::new("ev.dbc")),
        &[Operation::TelemFilterIds {
            can_ids: vec!["0x100".to_owned()],
            topics: vec![],
            query: None,
        }],
        Some(Format::Dbc),
        None,
    )
    .expect("filter DBC by 0x100");
    let dbc_out = String::from_utf8_lossy(&dbc_filt.bytes);
    assert!(dbc_out.contains("BO_ 256 PackState: 6 BMS"));
    assert!(dbc_out.contains("0|16@0-"));
    assert!(dbc_out.contains("\"V\" VCU"));
    assert!(!dbc_out.contains("Torque"));
    assert_eq!(dbc_filt.after.telemetry.as_ref().unwrap().signal_count, 1);

    // 3. InfluxDB LP rebased nanosecond timestamp round-trip (0s, 1s, 2s, 5s) + quoted spaces + km/h
    let lp_src = b"vehicle,unit=km/h speed=72.0,note=\"highway cruise\" 0\nvehicle,unit=km/h speed=90.0 1000000000\nvehicle,unit=km/h speed=108.0 2000000000\nvehicle,unit=km/h speed=36.0 5000000000\n";
    let lp_si = process_bytes(
        lp_src,
        Some(Path::new("drive.lp")),
        &[Operation::TelemNormalizeUnits],
        Some(Format::InfluxLp),
        None,
    )
    .expect("normalize km/h LP");
    let lp_info = lp_si.after.telemetry.as_ref().unwrap();
    assert!((lp_info.duration_sec - 5.0).abs() < 0.01, "expected 5.0s duration, got {}", lp_info.duration_sec);
    let lp_txt = String::from_utf8_lossy(&lp_si.bytes);
    assert!(lp_txt.contains("unit=m_s") || lp_txt.contains("speed=20"));
    assert!(!lp_txt.contains("km/h"));

    // 4. MCAP preserves error flag, nested fields, CAN ID, and GNSS /gnss/fix round-trip + magic sniff
    let mcap_err = process_bytes(candump_fd, Some(Path::new("fd.candump")), &[], Some(Format::Mcap), None)
        .expect("candump -> mcap");
    assert_eq!(Format::detect(None, &mcap_err.bytes).unwrap(), Format::Mcap);
    assert_eq!(mcap_err.after.telemetry.as_ref().unwrap().error_count, 1);

    let nmea_rmc = b"$GPRMC,120000.00,A,3759.9999,N,12225.1640,W,19.44,0.0,301226,,,*5D\r\n";
    let nmea_to_mcap = process_bytes(nmea_rmc, Some(Path::new("rmc.nmea")), &[], Some(Format::Mcap), None)
        .expect("nmea -> mcap");
    assert_eq!(nmea_to_mcap.after.telemetry.as_ref().unwrap().waypoint_count, 1);
    let mcap_to_wpl = process_bytes(&nmea_to_mcap.bytes, None, &[], Some(Format::Waypoints), None)
        .expect("mcap -> waypoints");
    let wpl_info = mcap_to_wpl.after.telemetry.as_ref().unwrap();
    assert_eq!(wpl_info.waypoint_count, 1);

    // 5. URDF/SDF dangling child link audit & repair + proper cylinder geometry encoding
    let gsdf_insp = inspect_bytes(gsdf_xml, None).expect("inspect broken gsdf");
    let issues = &gsdf_insp.telemetry.as_ref().unwrap().robot_issues;
    assert!(issues.iter().any(|s| s.contains("missing_arm")), "expected dangling link warning: {issues:?}");
    let fixed_urdf = process_bytes(
        gsdf_xml,
        None,
        &[Operation::TelemAuditRobot],
        Some(Format::Urdf),
        None,
    )
    .expect("repair gsdf -> urdf");
    let urdf_txt = String::from_utf8_lossy(&fixed_urdf.bytes);
    assert!(urdf_txt.contains("name=\"missing_arm\""));
    assert!(urdf_txt.contains("<cylinder radius="));
    assert_eq!(fixed_urdf.after.telemetry.as_ref().unwrap().robot_issues.len(), 0);

    // 6. NMEA minute carry (37.999999 -> 3800.0, never 3760.0) & anonymize preserves bad checksum status
    let nmea_carry = process_bytes(
        nmea_rmc,
        Some(Path::new("carry.nmea")),
        &[Operation::TelemAnonymizeGps {
            precision_decimals: 1,
            shift_lat: 0.0,
            shift_lon: 0.0,
        }],
        Some(Format::Nmea),
        None,
    )
    .expect("nmea minute carry");
    let nmea_out = String::from_utf8_lossy(&nmea_carry.bytes);
    assert!(nmea_out.contains("$GPRMC,"));
    assert!(!nmea_out.contains("3760"));

    // 7. NL compiler source hints + filter/sort/strip-metadata ops
    let nl = compile_natural_language_recipe(
        "convert candump filter can 0x100 strip telemetry metadata sort telemetry by id desc export to mcap",
    );
    assert!(nl.recipe.rules[0].when.formats.contains(&Format::Candump));
    assert_eq!(nl.recipe.rules[0].export.format, Some(Format::Mcap));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::TelemFilterIds { can_ids, .. } if can_ids == &["0x100"])));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::TelemStripMetadata)));
    assert!(nl.recipe.rules[0].ops.iter().any(|o| matches!(o, Operation::TelemSort { by, descending: true } if by == "id")));

    // 8. UTF-8 char-boundary safety on mutated NMEA and CANFD inputs (Tear PBT counterexample regression)
    let _ = inspect_bytes(b"$GP\xff A,120000.00,3746>4940,N,12225.164],W,1,09,0.8,42.5| ,0.0,M,,*75\r\n", Some(Path::new("mut.nmea")));
    let _ = inspect_bytes(b"$GPGGA,12\xff000.00,3746.4940,N,12225.1640,W,1,09,0.8,42.5,M,0.0,M,,*75\r\n", Some(Path::new("mut2.nmea")));
    let _ = inspect_bytes(b"(0.100000) can0 123##\xffDEADBEEF\n", Some(Path::new("mut.candump")));
}
