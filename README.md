# Export²

[![CI](https://github.com/wrong-nebula/export2/actions/workflows/ci.yml/badge.svg)](https://github.com/wrong-nebula/export2/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/wrong-nebula/export2?label=release)](https://github.com/wrong-nebula/export2/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](./LICENSE)

Convert and edit creative files in one step.

Export² is a pure-Rust CLI, WebAssembly engine, and desktop app for transforming 109 image, vector, animation, video, subtitle, 3D, audio, font, and palette formats (116 in Desktop Studio with companion CAD/USD WASM). Chain structural edits (strip layers, recolor, resize, hardware transcode, clean captions, decimate, normalize) with format conversion, or run YAML recipes on a folder.

![Export² multi-format pipeline preview](./docs/preview.png)

## Install

### Prebuilt binaries (macOS, Linux, Windows)

Download the latest CLI archive or desktop installer (`.dmg`, `.deb`, `.AppImage`, `.msi`, `.exe`) from [GitHub Releases](https://github.com/wrong-nebula/export2/releases/latest).

### From source (Cargo)

```bash
cargo install --git https://github.com/wrong-nebula/export2 export2-cli
```

## Quickstart

### CLI

```bash
# Inspect layers, colors, dimensions, or 3D materials
export2 inspect logo.svg

# Strip hidden layers, shift red to blue, resize, and export PNG
export2 convert logo.svg -o logo.png \
  --strip-layers hidden \
  --recolor red:#1d4ed8 \
  --width 512

# Hardware-accelerated video transcode or zero-copy MKV -> MP4 remux
export2 video demo.mkv -o demo.mp4 --faststart
export2 video raw.mov -o launch.mp4 --preset x-twitter

# Clean SDH tags, fix overlaps, wrap to 42 chars, and convert SRT -> WebVTT
export2 sub captions.srt -o captions.vtt --clean --wrap 42

# Run a recipe across a folder, or watch for incoming files
export2 run examples/design-pipeline.yaml ./raw -o ./dist
export2 watch examples/design-pipeline.yaml ./inbox -o ./dist
```

### Desktop App (from source)

```bash
cd apps/desktop
bun install
bun run dev        # Browser studio (runs export2-wasm in a Web Worker)
bun run tauri dev  # Native Tauri v2 app
```

## Capabilities

| Domain | Formats | Operations |
| :--- | :--- | :--- |
| **Video & Streaming** | MP4, MOV, MKV, WebM, AVI, M4V, 3GP, FLV, TS, OGV, Y4M, MJPEG, M3U8 | Zero-copy remux, pure-Rust faststart, VideoToolbox/NVENC/QSV/VAAPI, 11 presets, trim, mute, storyboard, burn captions |
| **Subtitles & Lyrics** | SRT, VTT, ASS, SSA, SBV, SUB, LRC, TTML, SCC, SubJSON | Shift, speed sync, strip SDH/tags, fix overlaps, 42-char wrap, style, HTML transcript, SVG timeline |
| **Raster & VFX** | PNG, JPEG, WebP, GIF, APNG, TIFF, EXR, HDR, DDS, KTX2, HEIC, PDF | Recolor, resize, trim, pad, blur, dither, tonemap, normal map, target size |
| **Design & Vector** | PSD, SVG, SMIL, TSX, Vue, Svelte, SwiftUI, VectorDrawable, G-code | Strip layers, flatten groups, recolor, optimize, rasterize, codegen |
| **Animation** | Lottie, dotLottie, GIF, APNG, SMIL | Strip layers or animations, recolor keyframes, assemble frames |
| **3D & Spatial** | GLB, glTF, OBJ, STL, PLY, OFF, USDZ, FBX, DAE, X3D, SCAD | Strip nodes, recolor PBR materials, decimate, scale, center, thumbnails |
| **Audio & MIDI** | WAV, AIFF, AU, CAF, FLAC, MIDI, M4A, MP3, OGG, Opus | Normalize, trim, fade, gain, speed, waveform SVG, spectrogram PNG |
| **Fonts & Palettes** | TTF, OTF, WOFF, ASE, GPL, ACO, `.cube` LUT, Design Tokens, CSS | Extract palettes, bake 3D LUTs, export W3C tokens, CSS variables, GLSL |

Also included: sprite atlas packing, contact sheets, layer explosion (`explode`), visual diff heatmaps, policy auditing (`check --fix`), deterministic ZIP bundles with SHA-256 receipts, an MCP stdio server (`mcp`), and optional macOS Apple Vision / Core ML (ANE) ops.

<details>
<summary>All supported formats</summary>

- **Video & Streaming:** `mp4`, `mov`, `mkv`, `webm`, `avi`, `m4v`, `3gp`, `flv`, `ts`, `ogv`, `y4m`, `mjpeg`, `m3u8`
- **Subtitles & Lyrics:** `srt`, `vtt`, `ass`, `ssa`, `sbv`, `sub`, `lrc`, `ttml`, `scc`, `subjson`
- **Raster & VFX:** `png`, `jpg`, `webp`, `gif`, `apng`, `bmp`, `tiff`, `tga`, `ico`, `cur`, `icns`, `qoi`, `ppm`, `pgm`, `pbm`, `xbm`, `xpm`, `ff`, `sgi`, `ras`, `hdr`, `exr`, `pcx`, `fits`, `dds`, `ktx2`, `heic`, `jp2`, `ascii`, `ansi`, `html`, `pdf`, `eps`, `ps`
- **Design, Vector & Code:** `psd`, `svg`, `smil`, `tsx`, `vue`, `svelte`, `vectordrawable`, `swiftui`, `hpgl`, `geojson`, `gcode`, `tres`, `plist`, `xcassets`, `glsl`, `datauri`, `tokens`, `css`
- **Animation:** `lottie`, `dotlottie`
- **3D:** `glb`, `gltf`, `obj`, `stl`, `ply`, `off`, `xyz`, `pcd`, `usdz`, `fbx`, `dae`, `x3d`, `wrl`, `mjcf`, `scad`
- **Audio:** `wav`, `aiff`, `au`, `caf`, `flac`, `midi`, `m4a`, `mp3`, `ogg`, `opus`
- **Fonts & Palettes:** `ttf`, `otf`, `woff`, `ase`, `gpl`, `aco`, `cube`

</details>

## Workspace

| Path | Role |
| :--- | :--- |
| `crates/export2-core` | Safe Rust (`#![forbid(unsafe_code)]`) codecs, ops, recipes, auditor, watcher |
| `crates/export2-cli` | `export2` CLI and MCP server |
| `crates/export2-wasm` | Zero-import WebAssembly bridge (JSON and binary C-ABI) |
| `crates/export2-apple-ml` | Optional macOS Swift helper for Apple Vision and Core ML |
| `apps/desktop` | Tauri v2 and React studio app |
| `packages/ui` | `@export2/ui` component library |
| `examples` | Sample YAML pipelines |

## Development

```bash
# Rust tests
cargo test -p export2-core --test integration
cargo test -p export2-wasm

# Rebuild the WebAssembly engine
cargo build --profile wasm-release -p export2-wasm --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/wasm-release/export2_wasm.wasm apps/desktop/public/wasm/export2_wasm.wasm

# Property-based and stateful tests
cd apps/desktop
bun run test:pbt
bun run test:tear
```

## License

MIT. See [LICENSE](./LICENSE).
