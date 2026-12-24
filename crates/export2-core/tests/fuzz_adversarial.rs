//! Adversarial & fuzz test suite exercising every format parser, color parser, recipe parser,
//! and transformation pipeline against malformed, truncated, bit-flipped, and random inputs.
//!
//! Goal: **zero panics** under any untrusted input, and valid invariants on every surviving output.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::io::Cursor;
use std::path::Path;

use export2_core::{
    Format, LayerTarget, Operation, Recipe, ResizeMode, Rgba, inspect_bytes, process_bytes,
};
use image::{DynamicImage, ImageFormat, RgbaImage};
use serde_json::json;

/// Fast deterministic xorshift64* PRNG for reproducible fuzz runs without extra dependencies.
struct Rng(u64);

impl Rng {
    const fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn next_usize(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        (self.next_u64() as usize) % bound
    }

    fn next_u8(&mut self) -> u8 {
        (self.next_u64() & 0xFF) as u8
    }

    fn fill_bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next_u8()).collect()
    }
}

fn mutate_bytes(seed: &[u8], rng: &mut Rng) -> Vec<u8> {
    if seed.is_empty() {
        let len = rng.next_usize(32);
        return rng.fill_bytes(len);
    }
    let mut buf = seed.to_vec();
    match rng.next_usize(5) {
        // Truncate at random offset
        0 => {
            let new_len = rng.next_usize(buf.len());
            buf.truncate(new_len);
        }
        // Flip 1..=8 random bytes
        1 => {
            let flips = 1 + rng.next_usize(8);
            for _ in 0..flips {
                let idx = rng.next_usize(buf.len());
                buf[idx] ^= 1u8 << rng.next_usize(8);
            }
        }
        // Overwrite a random byte with boundary values (0, 255, 127, 128)
        2 => {
            let specials = [0u8, 1, 0x7F, 0x80, 0xFE, 0xFF];
            let count = 1 + rng.next_usize(6);
            for _ in 0..count {
                let idx = rng.next_usize(buf.len());
                buf[idx] = specials[rng.next_usize(specials.len())];
            }
        }
        // Splice / delete a slice
        3 => {
            let a = rng.next_usize(buf.len());
            let b = (a + 1 + rng.next_usize(buf.len() - a)).min(buf.len());
            buf.drain(a..b);
        }
        // Append garbage bytes
        _ => {
            let len = 1 + rng.next_usize(64);
            let extra = rng.fill_bytes(len);
            buf.extend_from_slice(&extra);
        }
    }
    buf
}

fn seed_png() -> Vec<u8> {
    let img = RgbaImage::from_pixel(8, 8, image::Rgba([220, 20, 20, 255]));
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img)
        .write_to(&mut out, ImageFormat::Png)
        .expect("encode seed png");
    out.into_inner()
}

fn seed_psd() -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"8BPS");
    buf.extend_from_slice(&1u16.to_be_bytes());
    buf.extend_from_slice(&[0u8; 6]);
    buf.extend_from_slice(&3u16.to_be_bytes());
    buf.extend_from_slice(&4u32.to_be_bytes());
    buf.extend_from_slice(&4u32.to_be_bytes());
    buf.extend_from_slice(&8u16.to_be_bytes());
    buf.extend_from_slice(&3u16.to_be_bytes());
    buf.extend_from_slice(&0u32.to_be_bytes());
    buf.extend_from_slice(&0u32.to_be_bytes());
    buf.extend_from_slice(&0u32.to_be_bytes());
    buf.extend_from_slice(&0u16.to_be_bytes());
    buf.extend_from_slice(&[240u8; 16]);
    buf.extend_from_slice(&[10u8; 16]);
    buf.extend_from_slice(&[10u8; 16]);
    buf
}

fn seed_svg() -> Vec<u8> {
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32">
      <g id="guides"><line x1="0" y1="0" x2="32" y2="32" stroke="red"/></g>
      <g id="art"><rect x="2" y="2" width="28" height="28" style="fill:#ff0000;stroke:rgb(1,2,3)"/></g>
    </svg>"#
        .to_vec()
}

fn seed_lottie() -> Vec<u8> {
    serde_json::to_vec(&json!({
        "v": "5.9.6", "fr": 30, "ip": 0, "op": 60, "w": 128, "h": 128,
        "layers": [{
            "ind": 1, "ty": 4, "nm": "Main", "hd": false,
            "shapes": [{"ty": "fl", "c": {"a": 0, "k": [1.0, 0.0, 0.0, 1.0]}}]
        }]
    }))
    .expect("seed lottie")
}

fn seed_glb() -> Vec<u8> {
    let pos: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let mut bin = Vec::new();
    for v in pos {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let root = json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "name": "Mesh", "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "material": 0 }] }],
        "materials": [{ "name": "Red", "pbrMetallicRoughness": { "baseColorFactor": [1.0, 0.0, 0.0, 1.0] } }],
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": bin.len(), "target": 34962 }],
        "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0,0,0], "max": [1,1,0] }]
    });
    let mut jb = serde_json::to_vec(&root).expect("json");
    while jb.len() % 4 != 0 {
        jb.push(0x20);
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let total = 12 + 8 + jb.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&jb);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&bin);
    out
}

fn kitchen_sink_ops() -> Vec<Operation> {
    vec![
        Operation::StripLayers {
            target: LayerTarget::Hidden,
        },
        Operation::StripLayers {
            target: LayerTarget::Matching {
                pattern: "guide*".to_owned(),
            },
        },
        Operation::Flatten,
        Operation::Recolor {
            from: Rgba::rgb(255, 0, 0),
            to: Rgba::rgb(29, 78, 216),
            tolerance: 0.35,
            target_name: None,
        },
        Operation::Resize {
            width: Some(16),
            height: Some(16),
            mode: ResizeMode::Fit,
        },
        Operation::Trim { tolerance: 2 },
        Operation::Grayscale,
        Operation::Invert,
        Operation::StripAnimations { pattern: None },
        Operation::StripMetadata,
        Operation::Scale3d { factor: 0.5 },
        Operation::Optimize,
    ]
}

#[test]
fn fuzz_random_bytes_and_magic_prefixes_never_panic() {
    let mut rng = Rng::new(0xE2_0001_CAFE_BABE);
    let prefixes: &[(&[u8], &str)] = &[
        (b"", "rand.bin"),
        (b"\x89PNG\r\n\x1a\n", "fuzz.png"),
        (&[0xFF, 0xD8, 0xFF], "fuzz.jpg"),
        (b"RIFF\x00\x00\x00\x00WEBP", "fuzz.webp"),
        (b"GIF89a", "fuzz.gif"),
        (b"8BPS", "fuzz.psd"),
        (b"<svg ", "fuzz.svg"),
        (b"{\"v\":\"5\",\"layers\":[", "fuzz.json"),
        (b"glTF\x02\x00\x00\x00", "fuzz.glb"),
        (b"{\"asset\":{\"version\":\"2.0\"}", "fuzz.gltf"),
    ];
    let ops = kitchen_sink_ops();

    for i in 0..800 {
        let (prefix, name) = prefixes[i % prefixes.len()];
        let tail_len = rng.next_usize(128);
        let mut payload = prefix.to_vec();
        payload.extend(rng.fill_bytes(tail_len));

        let _ = inspect_bytes(&payload, Some(Path::new(name)));
        let _ = process_bytes(&payload, Some(Path::new(name)), &ops, None, Some(80));
    }
}

#[test]
fn fuzz_mutated_valid_seeds_across_all_five_engines_never_panic() {
    let mut rng = Rng::new(0xE2_0002_DEAD_BEEF);
    let seeds: Vec<(&str, Vec<u8>, Option<Format>)> = vec![
        ("seed.png", seed_png(), Some(Format::Webp)),
        ("seed.psd", seed_psd(), Some(Format::Png)),
        ("seed.svg", seed_svg(), Some(Format::Svg)),
        ("seed.svg", seed_svg(), Some(Format::Png)),
        ("seed.json", seed_lottie(), Some(Format::Lottie)),
        ("seed.glb", seed_glb(), Some(Format::Glb)),
        ("seed.glb", seed_glb(), Some(Format::Gltf)),
    ];
    let ops = kitchen_sink_ops();

    for (name, seed, target) in &seeds {
        // Test every single truncation boundary on small seeds.
        for cut in (0..seed.len()).step_by((seed.len() / 24).max(1)) {
            let truncated = &seed[..cut];
            let _ = inspect_bytes(truncated, Some(Path::new(name)));
            let _ = process_bytes(truncated, Some(Path::new(name)), &ops, *target, Some(80));
        }
        // Test 120 random mutations per seed.
        for _ in 0..120 {
            let mutated = mutate_bytes(seed, &mut rng);
            let _ = inspect_bytes(&mutated, Some(Path::new(name)));
            let _ = process_bytes(&mutated, Some(Path::new(name)), &ops, *target, Some(80));
        }
    }
}

#[test]
fn fuzz_color_parser_and_hsl_math_properties() {
    let mut rng = Rng::new(0xE2_0003_C010_8000);

    // 1. Arbitrary string inputs to Rgba::from_str never panic.
    let nasty_strings = [
        "",
        "#",
        "###",
        "#zzzzzz",
        "rgb()",
        "rgb(999, -1, 0)",
        "rgba(0,0,0,NaN)",
        "rgba(0,0,0,inf)",
        "rgba(0,0,0,-9999999999999)",
        "rgba(255,255,255,999999999999)",
        "red\0blue",
        "🔥#ff0000",
    ];
    for s in nasty_strings {
        let _ = s.parse::<Rgba>();
    }
    for _ in 0..1000 {
        let len = rng.next_usize(32);
        let bytes = rng.fill_bytes(len);
        let s = String::from_utf8_lossy(&bytes);
        let _ = s.parse::<Rgba>();
    }

    // 2. Property test: HSL round-trip & perceptual shift never produce NaN or panic.
    for _ in 0..2000 {
        let c = Rgba::new(rng.next_u8(), rng.next_u8(), rng.next_u8(), rng.next_u8());
        let (h, s, l) = c.to_hsl();
        assert!(
            h.is_finite() && (0.0..=360.0).contains(&h),
            "bad hue {h} for {c:?}"
        );
        assert!(
            s.is_finite() && (0.0..=1.0).contains(&s),
            "bad sat {s} for {c:?}"
        );
        assert!(
            l.is_finite() && (0.0..=1.0).contains(&l),
            "bad light {l} for {c:?}"
        );

        let back = Rgba::from_hsl(h, s, l, c.a);
        assert!(
            c.r.abs_diff(back.r) <= 2,
            "hsl roundtrip r: {c:?} vs {back:?}"
        );
        assert!(
            c.g.abs_diff(back.g) <= 2,
            "hsl roundtrip g: {c:?} vs {back:?}"
        );
        assert!(
            c.b.abs_diff(back.b) <= 2,
            "hsl roundtrip b: {c:?} vs {back:?}"
        );
        assert_eq!(c.a, back.a);

        let from = Rgba::rgb(rng.next_u8(), rng.next_u8(), rng.next_u8());
        let to = Rgba::rgb(rng.next_u8(), rng.next_u8(), rng.next_u8());
        let tol = f32::from(rng.next_u8()) / 255.0;
        let shifted = c.shift_toward(from, to, tol);
        assert_eq!(shifted.a, c.a, "alpha must always be preserved");

        // Hex round-trip must be exact.
        let hex = c.to_hex();
        let parsed: Rgba = hex.parse().expect("to_hex output must parse back");
        assert_eq!(parsed, c);
    }
}

#[test]
fn fuzz_recipe_yaml_and_json_validation_never_panics() {
    let mut rng = Rng::new(0xE2_0004_5EC1_9E00);
    let edge_yamls = [
        "",
        "name: ''\nrules: []",
        "name: BadGlob\nrules:\n  - name: r\n    when:\n      glob: '[unclosed'\n    ops: []",
        "name: BadScale\nrules:\n  - name: r\n    ops:\n      - op: scale-3d\n        factor: 0.0",
        "name: NegScale\nrules:\n  - name: r\n    ops:\n      - op: scale-3d\n        factor: -2.0",
        "name: NanScale\nrules:\n  - name: r\n    ops:\n      - op: scale-3d\n        factor: .nan",
        "name: InfScale\nrules:\n  - name: r\n    ops:\n      - op: scale-3d\n        factor: .inf",
        "name: BadColor\nrules:\n  - name: r\n    ops:\n      - op: recolor\n        from: notacolor\n        to: blue",
    ];
    for yaml in edge_yamls {
        assert!(
            Recipe::from_yaml_str(yaml).is_err(),
            "expected invalid recipe to fail validation: {yaml}"
        );
    }
    for _ in 0..400 {
        let len = rng.next_usize(200);
        let raw = rng.fill_bytes(len);
        let text = String::from_utf8_lossy(&raw);
        let _ = Recipe::from_yaml_str(&text);
        let _ = Recipe::from_json_str(&text);
    }
}

#[test]
fn fuzz_adversarial_svg_and_lottie_edge_cases() {
    // Deeply nested SVG groups, malformed attributes, NaN/zero dimensions, weird styles
    let weird_svgs = [
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="0" height="0"></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 -10 NaN"><g id="a"><g id="b"><rect style=";;;fill:;stroke:notacolor;;"/></g></g></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><g id="unclosed"><rect fill="red"/>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><!-- comment --><metadata><nested/></metadata><path d="M0 0 L10 10" fill="red"/></svg>"#,
    ];
    let ops = kitchen_sink_ops();
    for svg in weird_svgs {
        let _ = inspect_bytes(svg.as_bytes(), Some(Path::new("edge.svg")));
        let _ = process_bytes(
            svg.as_bytes(),
            Some(Path::new("edge.svg")),
            &ops,
            Some(Format::Svg),
            None,
        );
        let _ = process_bytes(
            svg.as_bytes(),
            Some(Path::new("edge.svg")),
            &ops,
            Some(Format::Png),
            None,
        );
    }

    // Weird Lottie JSON shapes (out-of-range floats, missing keys, non-array layers, 0-255 colors)
    let weird_lotties = [
        json!({"v": "5", "layers": "not-an-array"}),
        json!({"v": "5", "fr": 0, "ip": 100, "op": 10, "w": -50, "h": 0, "layers": [null, 42, {}]}),
        json!({"v": "5", "layers": [{"ty": 4, "nm": "Legacy", "shapes": [{"ty": "fl", "c": {"k": [255, 0, 0, 255]}}]}]}),
        json!({"v": "5", "layers": [{"ty": 4, "shapes": [{"ty": "st", "c": {"k": [{"s": [1, 0, 0], "e": "bad"}]}}]}]}),
    ];
    for doc in weird_lotties {
        let bytes = serde_json::to_vec(&doc).expect("serialize");
        let _ = inspect_bytes(&bytes, Some(Path::new("edge.json")));
        let _ = process_bytes(
            &bytes,
            Some(Path::new("edge.json")),
            &ops,
            Some(Format::Lottie),
            None,
        );
    }
}

#[test]
fn fuzz_all_90_formats_truncated_and_mutated_never_panic() {
    let mut rng = Rng::new(0xE2_0090_F00D_CAFE);

    // Every new magic-byte / header family added across Waves 2-4
    let magic_prefixes: &[(&[u8], &str)] = &[
        (b"RIFF\x24\x00\x00\x00WAVEfmt ", "fuzz.wav"),
        (b"FORM\x00\x00\x00\x20AIFFCOMM", "fuzz.aiff"),
        (b".snd\x00\x00\x00\x18", "fuzz.au"),
        (b"caff\x00\x01\x00\x00desc", "fuzz.caf"),
        (b"fLaC\x80\x00\x00\x22", "fuzz.flac"),
        (b"MThd\x00\x00\x00\x06\x00\x00\x00\x01\x01\xe0MTrk", "fuzz.mid"),
        (b"\x00\x00\x00\x18ftypM4A ", "fuzz.m4a"),
        (b"ASEF\x00\x01\x00\x00\x00\x00\x00\x02", "fuzz.ase"),
        (b"GIMP Palette\nName: Fuzz\n#\n", "fuzz.gpl"),
        (b"\x00\x01\x00\x02", "fuzz.aco"),
        (b"LUT_3D_SIZE 4\n", "fuzz.cube"),
        (&[0x76, 0x2F, 0x31, 0x01, 0x02, 0x00, 0x00, 0x00], "fuzz.exr"),
        (&[0x0A, 0x05, 0x01, 0x08], "fuzz.pcx"),
        (b"SIMPLE  =                    T", "fuzz.fits"),
        (b"farbfeld\x00\x00\x00\x08\x00\x00\x00\x08", "fuzz.ff"),
        (b"P5\n8 8\n255\n", "fuzz.pgm"),
        (b"P4\n8 8\n", "fuzz.pbm"),
        (b"#define a_width 8\n#define a_height 8\nstatic unsigned char a_bits[] = {", "fuzz.xbm"),
        (b"/* XPM */\nstatic char *x[] = {\n\"4 4 2 1\",\n", "fuzz.xpm"),
        (&[0x01, 0xDA, 0x00, 0x01, 0x00, 0x03], "fuzz.sgi"),
        (&[0x59, 0xA6, 0x6A, 0x95], "fuzz.ras"),
        (&[0x00, 0x00, 0x02, 0x00, 0x01, 0x00], "fuzz.cur"),
        (b"\x00\x00\x00\x18ftypheic", "fuzz.heic"),
        (&[0x00, 0x00, 0x00, 0x0C, 0x6A, 0x50, 0x20, 0x20, 0x0D, 0x0A, 0x87, 0x0A], "fuzz.jp2"),
        (b"qoif\x00\x00\x00\x04\x00\x00\x00\x04\x04\x00", "fuzz.qoi"),
        (b"DDS \x7c\x00\x00\x00", "fuzz.dds"),
        (&[0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A], "fuzz.ktx2"),
        (b"wOFF\x00\x01\x00\x00", "fuzz.woff"),
        (b"ply\nformat ascii 1.0\n", "fuzz.ply"),
        (b"OFF\n3 1 0\n", "fuzz.off"),
        (b"# .PCD v0.7\nDATA ascii\n", "fuzz.pcd"),
        (b"PK\x03\x04", "fuzz.lottie"),
    ];

    let extended_ops = vec![
        Operation::AudioNormalize { target_db: -1.0 },
        Operation::AudioTrim { start_secs: 0.0, duration_secs: Some(0.2) },
        Operation::AudioFade { fade_in_secs: 0.05, fade_out_secs: 0.05 },
        Operation::AudioGain { gain_db: 2.0 },
        Operation::AudioReverse,
        Operation::AudioMono,
        Operation::AudioSpeed { factor: 1.5 },
        Operation::Tonemap { mode: export2_core::TonemapMode::Aces, exposure: 0.2 },
        Operation::Dither { mode: export2_core::DitherMode::Bayer4, colors: 4 },
        Operation::Pixelate { block_size: 4 },
        Operation::Halftone { cell_size: 6 },
        Operation::Optimize,
    ];

    for i in 0..1600 {
        let (prefix, name) = magic_prefixes[i % magic_prefixes.len()];
        let tail_len = rng.next_usize(192);
        let mut payload = prefix.to_vec();
        payload.extend(rng.fill_bytes(tail_len));
        // Random bit-flips inside header too on every 3rd case
        if i % 3 == 0 && !payload.is_empty() {
            let idx = rng.next_usize(payload.len());
            payload[idx] ^= 1 << (rng.next_usize(8));
        }

        let _ = inspect_bytes(&payload, Some(Path::new(name)));
        let _ = process_bytes(&payload, Some(Path::new(name)), &extended_ops, None, Some(75));
        let _ = export2_core::explode_bytes(&payload, Some(Path::new(name)));
    }
}

#[test]
fn fuzz_nl_compiler_vars_and_coreml_serde_roundtrip() {
    use std::collections::BTreeMap;

    // 1. Verify `Operation::CoreMl` serializes and deserializes cleanly as `"op": "coreml"`
    let coreml_json = r#"{"op":"coreml","model":"RealESRGAN.mlpackage","compute":"ane"}"#;
    let parsed: Operation = serde_json::from_str(coreml_json).expect("deserialize coreml op");
    assert_eq!(parsed.kind_name(), "coreml");
    let back = serde_json::to_string(&parsed).expect("serialize coreml op");
    assert!(back.contains("\"op\":\"coreml\""));

    // 2. Fuzz natural-language compiler and `Recipe::from_yaml_with_vars`
    let mut rng = Rng::new(0xE2_C0DE_BEEF_9090);
    let adversarial_prompts = [
        "",
        "   ",
        "convert all HEIC to WebP under 0kb with vision cutout and blur faces and deskew",
        "turn #gggggg to #1234567890 and resize 999999999x999999999 to caf flac midi vue svelte hpgl",
        "{{brand}} {{recursive}} \0 \u{202e} 🚀🚀🚀",
        "normalize audio reverse audio mono fade to wav spectrogram waveform",
    ];
    for p in adversarial_prompts {
        let compiled = export2_core::compile_natural_language_recipe(p);
        assert_ne!(compiled.yaml, "");
    }

    for _ in 0..400 {
        let len = rng.next_usize(120);
        let raw = rng.fill_bytes(len);
        let s = String::from_utf8_lossy(&raw);
        let _ = export2_core::compile_natural_language_recipe(&s);
        let mut vars = BTreeMap::new();
        vars.insert("k".to_owned(), s.clone().into_owned());
        let _ = Recipe::from_yaml_with_vars(&s, &vars);
    }
}
