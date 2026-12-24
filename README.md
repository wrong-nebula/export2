# Export² (`export2`)

**IFTTT for creative files**: deterministic format conversion, structural editing, and cross-domain pipelines across **90 creative file formats** (2D raster, PSD, vector, Lottie/SMIL animation, 3D meshes & scenes, audio DSP, typography, color palettes/LUTs, and design tokens), shipping as a pure-Rust CLI, MCP server, WebAssembly Web Worker engine, and Tauri v2 desktop studio app.

## Highlights

- **Pure-Rust Core (`#![forbid(unsafe_code)]`)**: Zero external image/audio/3D CLI dependencies required for core conversions, compiling to both native binaries and a zero-import `export2_wasm.wasm` module.
- **90 Creative Formats**:
  - **2D & VFX Raster**: `PNG`, `JPEG`, `WebP`, `GIF`, `APNG`, `BMP`, `TIFF`, `TGA`, `ICO`, `CUR`, `ICNS`, `QOI`, `PPM`, `PGM`, `PBM`, `XBM`, `XPM`, `Farbfeld`, `SGI`, `RAS`, `HDR`, `EXR`, `PCX`, `FITS`, `DDS`, `KTX2`, `HEIC`, `JP2`, `ASCII`, `ANSI`, `HTML`, `PDF`, `EPS`, `PS`
  - **Design & Vector**: `PSD`, `SVG`, `SMIL`, `TSX`, `Vue`, `Svelte`, `Android VectorDrawable`, `SwiftUI Shape`, `HPGL`, `GeoJSON`, `G-code`
  - **Animation**: `Lottie (.json)`, `dotLottie (.lottie)`, `GIF`, `APNG`, `SMIL`
  - **3D & Spatial**: `GLB`, `glTF`, `OBJ`, `STL`, `PLY`, `OFF`, `XYZ`, `PCD`, `USDZ`, `FBX`, `DAE`, `X3D`, `WRL`, `MJCF`, `SCAD`, `Godot .tres`
  - **Audio & MIDI**: `WAV`, `AIFF`, `AU`, `CAF`, `FLAC`, `MIDI`, `M4A` (with DSP ops + spectrogram/waveform/audio-reactive Lottie visualizers)
  - **Fonts, Palettes & Codegen**: `TTF`, `OTF`, `WOFF`, `ASE`, `GPL`, `ACO`, `.cube` 3D LUT, W3C Design Tokens, CSS Variables, Apple `.plist`, Xcode `.xcassets`, GLSL shaders, inline Data URIs
- **IFTTT Automation & Watch Mode**: Declarative YAML recipes with metadata triggers (`when`), 1-to-N fan-out exports, parallel folder batch processing, live watch folders, and natural-language recipe compilation.
- **Asset QA & Combinators**: Pixel-diff heatmaps, policy budget auditing with one-click auto-fix (`check`), sprite atlas packing, contact sheets, animated GIF/APNG assembly, layer explosion (`explode`), and deterministic `.zip` bundles with SHA-256 receipts.
- **macOS & Apple Silicon Integrations**: Optional native Apple Vision & Core ML (Neural Engine / ANE) sidecar (`export2-apple-ml`) for subject cutout, PII redaction, deskew, and custom `.mlmodelc`/`.mlpackage` inference, plus macOS Finder Quick Action, LaunchAgent, Shortcuts, and Folder Action generators.

## CLI Quickstart

```bash
# Inspect any supported file (layers, colors, 3D materials, animations, audio)
cargo run -p export2-cli -- inspect asset.svg

# One-liner conversion: strip hidden & guide layers, recolor red -> blue, export PNG
cargo run -p export2-cli -- convert logo.svg -o logo.png \
  --strip-layers hidden \
  --strip-layers "guide*" \
  --recolor red:#1d4ed8 \
  --width 512

# Rebrand a 3D GLB and cap embedded textures at 1024px
cargo run -p export2-cli -- convert model.glb -o model.web.glb \
  --strip-animations \
  --recolor red:#1d4ed8 \
  --width 1024 --height 1024 \
  --strip-metadata

# Run a declarative YAML recipe across a folder in parallel
cargo run -p export2-cli -- run examples/design-pipeline.yaml ./raw -o ./dist

# IFTTT Watch Folder mode: auto-process files as they arrive
cargo run -p export2-cli -- watch examples/design-pipeline.yaml ./drop-folder -o ./dist
```

## Desktop App & WebAssembly Studio

```bash
# Build the size+speed hybrid WebAssembly engine (optional: prebuilt wasm is included)
cargo build --profile wasm-release -p export2-wasm --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/wasm-release/export2_wasm.wasm apps/desktop/public/wasm/export2_wasm.wasm

# Run the browser / Tauri v2 desktop app
cd apps/desktop
bun install
bun run dev        # Browser studio (runs export2-wasm in a dedicated Web Worker)
bun run tauri dev  # Full native desktop studio
```

## Testing

```bash
# Rust unit & integration tests
cargo test -p export2-core --test integration
cargo test -p export2-wasm

# Property-based & stateful model tests (Bun + @anomaly/tear)
cd apps/desktop
bun run test:pbt
bun run test:tear
```

## Workspace Layout

- `crates/export2-core`: Pure-Rust (`#![forbid(unsafe_code)]`) format engines, recipe compiler, policy auditor, combinators, parallel batch runner, and folder watcher
- `crates/export2-cli`: `export2` CLI (`inspect`, `convert`, `run`, `watch`, `init`, `mcp`)
- `crates/export2-wasm`: Zero-import WebAssembly bridge with both JSON and zero-Base64 binary C-ABI entrypoints
- `crates/export2-apple-ml`: Optional macOS Swift helper for Apple Vision and Core ML (ANE) operations
- `apps/desktop`: Tauri v2 + React desktop studio with dedicated Web Worker WASM execution
- `packages/ui`: Reusable `@export2/ui` studio design system
- `examples/`: Sample YAML recipes for design/vector, Lottie, and 3D GLB pipelines

## License

MIT License. See [LICENSE](./LICENSE) for details.
