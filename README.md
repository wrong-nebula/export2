# Export²

[![CI](https://github.com/wrong-nebula/export2/actions/workflows/ci.yml/badge.svg)](https://github.com/wrong-nebula/export2/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/wrong-nebula/export2?label=release)](https://github.com/wrong-nebula/export2/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](./LICENSE)

Convert and edit creative files in one step.

Export² is a pure-Rust CLI, WebAssembly engine, and desktop app for transforming 280 image, photo/RAW, document/office, data/spreadsheet, localization/config, geospatial/GIS, scientific/bio, 2D CAD/PCB/CAM, music/MIDI/notation, archive/package, email/feed/web capture, logs/telemetry/traces, security/PKI/SBOM, networking/packet captures, cloud/DevOps/IaC/API schemas, finance/accounting/banking, academic/citations/LaTeX/knowledge-graph, AI/ML weights/datasets/tokenizers, healthcare/clinical/medical-imaging, game-dev/voxels/mocap/levels, automotive/robotics/CAN/ROS/IoT telemetry, vector, animation, video, subtitle, 3D, audio, font, and palette formats (284 in Desktop Studio with companion CAD/USD WASM). Chain structural edits (strip layers, recolor, RAW develop, CMYK print prep, PDF/deck slimming & watermarking, CSV/XLSX filtering & PII redaction, iOS/Android/Flutter localization sync & `.env` secret scrubbing, GPS/GeoJSON simplification, bbox clipping & Mercator SVG/PNG mapping, FASTA/FASTQ revcomp, translate & Phred QC trimming, PDB water stripping & 3D centering, CAD/PCB origin normalization, TSP toolpath optimization, kerf offset & panelization, MIDI/MusicXML transposition, tempo scaling, quantization, humanization & polyphonic WAV synth, ZIP/TAR/DEB/WHL/JAR junk stripping, SHA-256 deduplication, reproducible normalization & treemap visualization, EML/MBOX/HAR/WARC/RSS/Atom/JSON Feed/OPML/MHTML PII/token redaction, tracker stripping & waterfall rendering, Syslog/CEF/LEEF/CLF/Logfmt/OTLP/Chrome Trace/Folded/Prometheus PII scrubbing, severity filtering, clock shift, stack collapsing & flamegraph/timeline SVG/PNG, PEM/DER/CSR/JWK/JWKS/JWT/SSH/PGP/SBOM private-key stripping, expiry filtering, claim redaction & audit diagrams, PCAP/PCAPNG/BIND Zone/Hosts/NetFlow/Zeek/iptables/HAProxy/Nginx IP anonymization, payload stripping, flow dedupe & topology SVG/PNG, Dockerfile/Compose/K8s/Terraform/OpenAPI/GraphQL/Protobuf/GitHub Actions/Helm image pinning, secret redaction, hardening & architecture SVG/PNG, OFX/QIF/MT940/camt.053/pain.001/NACHA/Beancount/Ledger/XBRL IBAN/account PII masking, double-entry reconciliation, auto-categorization, FX conversion & cashflow charts, BibTeX/RIS/CSL-JSON/EndNote/LaTeX/Org-mode/Turtle/JSON-LD/GraphML DOI/ORCID/ISBN/ISSN validation, draft stripping, double-blind author anonymization & citation graph SVG/PNG, GGUF/Safetensors/ONNX/NumPy/HF Tokenizer/Chat SFT JSONL/Model Card/ML Eval/PEFT LoRA NaN & VRAM auditing, dataset PII scrubbing, OpenAI/ShareGPT/Alpaca/DPO schema conversion & parameter charts, resize, hardware transcode, clean captions, decimate, normalize) with format conversion, or run YAML recipes on a folder.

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

# Hardware-accelerated headless video: 2-pass loudnorm, CMAF DASH+HLS, sprites VTT, chunked encode, job server
export2 video raw.mov -o launch.mp4 --preset x-twitter --loudnorm --atomic --progress-json
export2 video master.mov -o ./cmaf --cmaf
export2 video talk.mp4 -o ./sprites --sprites-dir ./sprites
export2 video long.mov -o fast.mp4 --chunked-secs 30 --jobs 4
export2 video-concat intro.mp4 main.mp4 -o cut.mp4 --transition fade --duration 0.5
export2 video-diff master.mov launch.mp4
export2 doctor
# Headless HTTP/1.1 job server (CORS, API key auth, bounded workers, webhooks) and Docker
export2 serve --host 0.0.0.0 --port 8080 --workers 2 --api-key "$EXPORT2_API_KEY"
docker build -f docker/Dockerfile -t export2 .

# Clean SDH tags, fix overlaps, wrap to 42 chars, and convert SRT -> WebVTT
export2 sub captions.srt -o captions.vtt --clean --wrap 42

# Photo, Camera RAW (DNG/CR2/NEF/ARW), next-gen AVIF/JXL, EXIF/XMP copyright, and CMYK print prep
export2 photo shot.dng -o hero.avif --auto-orient --ev +0.4 --temp +0.15 --strip-gps --artist "Studio" --copyright "Copyright 2026"
export2 photo poster.png -o press.pdf --print-prep --dpi 300 --bleed-mm 3 --crop-marks --cmyk --ink-limit 300

# Documents, Office Decks & Publishing: Markdown -> PDF/EPUB/DOCX/PPTX/RTF, in-place image slimming, PDF merge
export2 doc handbook.md -o handbook.pdf --pages 1-3 --watermark "CONFIDENTIAL" --strip-metadata
export2 doc deck.pptx -o slim.pptx --compress-images --max-width 1600 --quality 76 --strip-metadata
export2 doc-merge part1.pdf part2.pdf -o combined.pdf

# Data, Spreadsheets & Structured Formats: CSV/TSV/XLSX/JSON/JSONL/YAML/TOML/XML/SQL query, PII masking & merge
export2 data sales.csv -o clean.xlsx --dedupe --filter revenue:gte:2000 --sort revenue --desc --mask-pii
export2 data metrics.xlsx -o seed.sql --select customer,email,revenue --limit 100 --mask-pii
export2 data-merge sales.csv events.jsonl -o workbook.xlsx

# Localization, App Configs, Calendar & Contacts: iOS/Android/Flutter sync, secret scrubbing & multi-locale merge
export2 loc app.xcstrings -o strings.xml --fill-missing --placeholders printf --sort
export2 loc .env -o .env.example --redact-secrets
export2 loc-merge en.arb fr.arb es.strings -o unified.xcstrings

# Geospatial, GIS, GPS Tracks & Cartography: GeoJSON/GPX/KML/KMZ/TopoJSON/WKT/Polyline/SHP, RDP simplify & maps
export2 geo ridge-run.gpx -o trail.topojson --rewind --simplify-m 20 --decimals 5
export2 geo bay-trail.geojson -o map.svg --clip-bbox -122.52,37.78,-122.38,37.84
export2 geo-merge bay-trail.geojson ridge-run.gpx landmarks.csv -o combined.kmz

# Scientific, Bio & Lab Data: FASTA/FASTQ/GenBank/GFF3/BED/BioVCF/PDB/mmCIF/SDF, QC trim, translate & 3D CPK/STL
export2 bio reads.fastq -o clean.fasta --trim-phred 20 --min-qual 25 --revcomp
export2 bio protein.pdb -o clean.cif --strip-hetatm --center
export2 bio-merge seq1.fasta seq2.gbk -o combined.fasta

# 2D CAD, Technical Drawings, PCB & CAM: DXF/G-Code/HP-GL/Gerber/Excellon/KiCad/STEP/IGES/DST, TSP, kerf & panelize
export2 cad bracket.dxf -o job.gcode --normalize-origin 0 --offset-mm 0.1 --optimize-toolpath
export2 cad board.kicad_pcb -o panel.gbr --panelize 2x2 --panel-spacing-mm 2.0
export2 cad-merge top.gbr board.drl outline.dxf -o stackup.svg

# Archives & Software Packages: ZIP/TAR/TAR.GZ/GZIP/CPIO/AR/DEB/WHL/JAR audit, normalize, dedupe & merge
export2 archive release.zip -o clean.tar.gz --strip-junk --dedupe-content --normalize --manifest --level 9
export2 archive pkg.deb -o treemap.svg
export2 archive-merge core.tar.gz plugins.zip -o bundle.tar.gz

# Email, Feeds & Web Captures: EML/MBOX/HAR/WARC/RSS/Atom/JSON Feed/OPML/MHTML PII redaction, trackers & waterfall
export2 web checkout.har -o sanitized.warc --redact-pii --strip-tracking --min-status 400 --sort duration --desc
export2 web inbox.mbox -o digest.md --redact-pii --strip-attachments --dedupe --strip-html
export2 web-merge blog.rss releases.atom -o unified.jsonfeed

# Logs, Telemetry, Traces & Flamegraphs: Syslog/CEF/LEEF/CLF/Logfmt/OTLP/Chrome Trace/Folded/Prom scrub, filter & merge
export2 log edge.syslog -o clean.otlp --redact-pii --min-severity warn --time-shift-ms 60000 --sort duration --desc
export2 log cpu.folded -o flamegraph.svg --dedupe --sort value --desc
export2 log-merge edge.syslog waf.cef -o merged.logfmt

# Security, PKI, Certificates & SBOM: PEM/DER/CSR/JWK/JWKS/JWT/SSH/PGP/SBOM strip keys, audit & merge
export2 sec bundle.pem -o public.pem --strip-private-keys --filter-expired --normalize
export2 sec token.jwt -o audit.svg --redact-claims
export2 sec-merge app.sbom root-ca.pem -o trust-audit.json

# Networking & Packet Captures: PCAP/PCAPNG/Zone/Hosts/NetFlow/Zeek/iptables/HAProxy/Nginx scrub & merge
export2 net capture.pcap -o safe.pcapng --anonymize-ip 24 --strip-payload --protocol tcp --port 443
export2 net example.zone -o topology.svg --dedupe --sort bytes --desc
export2 net-merge edge.pcapng firewall.iptables -o merged.netflow

# Cloud, DevOps, IaC & API Schemas: Dockerfile/Compose/K8s/Terraform/OpenAPI/GraphQL/Protobuf/GHA/Helm harden, BOM & merge
export2 devops prod.k8s -o hardened.k8s --pin-versions 1.27 --redact-secrets --harden --validate-refs
export2 devops api.openapi -o schema.graphql --sort deps
export2 devops release.gha -o images.json --extract-images
export2 devops-merge deploy.k8s stack.compose -o architecture.svg

# Finance, Accounting & Banking: OFX/QIF/MT940/camt.053/pain.001/NACHA/Beancount/Ledger/XBRL reconcile, tax-split, trial-balance & merge
export2 fin checking.ofx -o books.beancount --redact-pii --dedupe --reconcile --categorize --split-tax 20
export2 fin statement.mt940 -o trial-balance.xlsx --currency USD --rate 1.08 --trial-balance
export2 fin-merge checking.ofx studio.ledger -o cashflow.svg

# Academic, Citations, LaTeX & Knowledge Graphs: BibTeX/RIS/CSL-JSON/EndNote/LaTeX/Org/Turtle/JSON-LD/GraphML validate, strip drafts, double-blind redact & merge
export2 acad refs.bib -o clean.csljson --dedupe --normalize --sort year --desc
export2 acad paper.tex -o blind.org --strip-drafts --redact-authors
export2 acad-merge refs.bib graph.ttl -o citations.svg

# AI, ML Weights, Datasets & Tokenizers: GGUF/Safetensors/ONNX/NumPy/HF Tokenizer/Chat SFT JSONL/Model Card/ML Eval/PEFT LoRA audit, PII scrub, schema transcode & merge
export2 ml instruct.sft.jsonl -o sharegpt.chatjsonl --redact-pii --dedupe --chat-schema sharegpt
export2 ml model.safetensors -o quantized.gguf --strip-metadata --set-meta general.license=apache-2.0 --quantize-bits 4
export2 ml-merge train.sft.jsonl bench.eval.json -o release.modelcard

# Run a recipe across a folder (bounded workers, atomic writes, resumable), or watch for incoming files
export2 run examples/design-pipeline.yaml ./raw -o ./dist --jobs 4 --atomic --skip-existing
export2 watch examples/design-pipeline.yaml ./inbox -o ./dist

# Perceptual diff heatmap, policy audit with auto-fix (PII, secrets, private keys, weak crypto, insecure ports, geo coords, bio QC/HOH, CAD DRC/bed), or MCP stdio server
export2 diff before.png after.png --heatmap diff.png
export2 check ./assets --forbid-pii --forbid-secrets --forbid-private-keys --forbid-expired-certs --forbid-weak-alg --forbid-insecure-ports --forbid-net-ips --fix
export2 mcp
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
| **Video & Streaming** | MP4, MOV, MKV, WebM, AVI, M4V, 3GP, FLV, TS, OGV, Y4M, MJPEG, M3U8 | Zero-RAM streaming inspect/batch/watch, URL/pipe/live ingest, zero-copy remux, pure-Rust faststart, VideoToolbox/NVENC/QSV/VAAPI + AVFoundation + WebCodecs, 11 presets, 2-pass ABR & EBU R128 loudnorm, silence jump-cut, scene detection, hover-scrub sprites VTT, CMAF DASH+HLS, parallel chunked encoding, PSNR/SSIM/VMAF diff, HTTP job server (`serve`), MCP video tools |
| **Subtitles & Lyrics** | SRT, VTT, ASS, SSA, SBV, SUB, LRC, TTML, SCC, SubJSON | Shift, speed sync, strip SDH/tags, fix overlaps, 42-char wrap, style, HTML transcript, SVG timeline |
| **Automotive, Robotics & IoT Telemetry** | CAN Database (`.dbc`), Vector CAN Trace (`.canasc`, `.can.asc`), SocketCAN (`.candump`), Foxglove / ROS 2 MCAP (`.mcap`), ROS URDF (`.urdf`), Gazebo SDF (`.world`, `.sdf.xml`), NMEA-0183 (`.nmea`), InfluxDB Line Protocol (`.lp`), MAVLink Waypoints (`.waypoints`) | Pure-Rust binary MCAP (`\x89MCAP0\r\n`), DBC signal bit-layout, SocketCAN/ASC `ErrorFrame` & NMEA XOR `*XX` checksum stripping (`--strip-errors`, auto-fixable `--forbid-telem-errors`), GPS coordinate PII masking & geofence shifting (`--anonymize-gps`, auto-fixable `--forbid-telem-gps-pii`), URDF/SDF link inertial mass & joint `<limit>` safety auditing/auto-repair (`--audit-robot`, auto-fixable `--forbid-robot-invalid-joints`), drone altitude/speed & joint effort clamping (`--max-altitude-m`, `--max-effort`), timestamp rebasing (`--rebase-time`), Hz downsampling (`--resample-hz`), imperial/nautical-to-SI unit normalization (`--normalize-units`), cross-format `TelemetryDiff` (`export2 diff`), dark-slate `#telem-chart` kinematic tree / GNSS trajectory / CAN signal histogram SVG/PNG + JSON/CSV/Markdown/HTML reports, multi-bus merge (`telemetry-merge`), and per-channel CSV explode |
| **Game Dev, Voxels & Mocap** | MagicaVoxel (`.vox`), BVH Mocap (`.bvh`), Tiled (`.tmx`), LDtk (`.ldtk`), Aseprite (`.aseprite`), BMFont (`.fnt`), Texture Atlas (`.atlas`), Wavefront PBR (`.mtl`), Yarn Spinner (`.yarn`) | Pure-Rust binary VOX v150 & Aseprite (`0xA5E0`) parsing/encoding, hidden tile/sprite layer stripping (`--strip-hidden-layers`, auto-fixable `--forbid-game-hidden-layers`), voxel/skeleton scaling (`--scale-voxels`), palette quantization (`--quantize-palette`), BVH/Aseprite frame trimming & linear FPS resampling (`--resample-fps`, auto-fixable `--max-game-frames`), unused layer/kerning/unreachable Yarn node pruning (`--prune-unused`), PBR scalar clamping & Windows texture path normalization (`--normalize-pbr`), broken Yarn jump & UV bounds auditing (`--forbid-game-missing-refs`), cross-format `GameDiff` (`export2 diff`), dark-slate `#game-chart` isometric voxel / skeleton rig / atlas / PBR swatch / Yarn graph SVG/PNG + JSON/CSV/Markdown/HTML reports, multi-asset merge (`game-merge`), and per-layer/material/node explode |
| **Healthcare, Clinical & Medical Imaging** | DICOM Part-10 (`.dcm`, `.dicom`), HL7 v2 (`.hl7`), FHIR R4 JSON (`.fhir.json`), FHIR R4 NDJSON (`.fhir.ndjson`), C-CDA XML (`.cda`, `.ccda`), EDF/EDF+ (`.edf`), NIfTI-1 (`.nii`), PhysioNet WFDB (`.hea`), ASTM E1394 (`.astm`, `.lis`) | Pure-Rust HIPAA Safe Harbor 18-identifier de-identification (`--deidentify-hipaa`, auto-fixable `--forbid-hipaa-phi`, DICOM `StudyInstanceUID` & EDF+ `01.01.85` date shifting), HL7 v2 <-> FHIR R4 <-> C-CDA <-> ASTM clinical transcoding, SI/UCUM unit + reference-range normalization (`degF -> Cel`, `lb -> kg`, `in -> cm`, `kPa -> mm[Hg]`, `mg/dL -> mmol/L`), automatic reference-range abnormal flagging (`--flag-abnormal`, `--abnormal-only`, `--forbid-med-abnormal`), DICOM 16-bit Hounsfield Rescale Slope/Intercept, private-tag stripping (`--strip-notes`, `--forbid-dicom-private-tags`), DICOM/NIfTI window/level (`--window-center`, `--window-width`) axial slice preview (`#med-wl-bar`), dynamic-range EDF/WFDB channel filtering, linear resampling (`--resample-hz`) & time-window trimming (`#med-signal-stats`), cross-format `MedDiff` (`export2 diff`), dark-slate `#med-chart` / `#med-signal-panel` / `#med-audit-panel` SVG/PNG + JSON/CSV/Markdown/HTML reports, multi-record merge (`med-merge`), and per-channel CSV / per-observation FHIR explode |
| **AI, ML Weights & Datasets** | GGUF v2/v3 (`.gguf`), Safetensors (`.safetensors`), ONNX (`.onnx`), NumPy (`.npy`), HF Tokenizer (`.hftok`, `.tokenizer.json`), Chat/SFT/DPO JSONL (`.chatjsonl`, `.sft.jsonl`), Model Card (`.modelcard`, `.modelcard.md`), ML Eval (`.mleval`, `.eval.json`), PEFT/LoRA Config (`.peft`, `.lora`, `adapter_config.json`) | Pure-Rust binary GGUF/Safetensors/ONNX-protobuf/NumPy header & tensor inspection (`context_length`, `layer_count`, `opset_version`), multi-dtype (`F32`/`F64`/`F16`/`BF16`) NaN/Inf weight scanning & in-place sanitization (`--sanitize-nan`), unsafe pickle/`data.pkl` detection, 4/8/16-bit VRAM estimation (`--quantize-bits`), multiline dataset/metadata/IPv4/API-key PII scrubbing (`--redact-pii`), context-window token capping (`--truncate-tokens`), OpenAI <-> ShareGPT <-> Alpaca <-> DPO chat schema transcoding (`--chat-schema`), role/token/query filtering, example/tensor/vocab/eval deduplication (`--dedupe`), metadata strip/edit (`--strip-metadata`, `--set-meta`), deterministic sorting (`--sort`), cross-format `MlDiff` (`export2 diff`), policy audit (`--forbid-ml-pii`, `--forbid-ml-nan`, `--forbid-ml-pickle`, `--max-ml-vram-mb`), dark-slate `#ml-chart` / `#ml-audit-panel` / `#ml-vram-breakdown` SVG/PNG + JSON/CSV/Markdown/HTML reports, multi-artifact merge (`ml-merge`), and per-tensor `.npy` / train-val split explode |
| **Academic & Knowledge Graphs** | BibTeX (`.bib`), RIS (`.ris`), CSL-JSON (`.csljson`), EndNote (`.enw`/XML), LaTeX (`.tex`), Org-mode (`.org`), RDF Turtle (`.ttl`), JSON-LD (`.jsonld`), GraphML (`.graphml`) | Pure-Rust bibliography (with BibLaTeX `@string` macro expansion & LaTeX diacritic decoding), scholarly manuscript & linked-data (with Turtle `"""..."""` literals & `[...]` blank nodes) inspection with ISO 26324 DOI syntax, ORCID ISO 7064 MOD 11-2, ISBN-10/13 & ISO 3297 ISSN check-digit validation, connected-components/degree-hub graph analytics & broken `\cite{key}` auditing, citation/triple deduplication (`--dedupe`), DOI/author/key/prefix normalization (`--normalize`), APA/IEEE/Chicago bibliography styling (`--style`), broken citation pruning (`--prune-broken-cites`), camera-ready LaTeX/Org draft & comment stripping (`--strip-drafts`), double-blind peer-review author & ORCID anonymization (`--redact-authors`), year/entry-type filtering, sorting, RDF/GraphML orphan & self-loop compaction (`--compact-graph`), cross-format `AcademicDiff` (`export2 diff`), policy audit (`--forbid-acad-invalid-ids`, `--forbid-acad-drafts`, `--forbid-acad-missing-doi`, `--forbid-acad-broken-citations`), dark-slate `#acad-graph` citation network, year histogram & `#acad-hubs` centrality SVG/PNG + JSON/CSV/Markdown/HTML reports, multi-source merge (`acad-merge`), and per-type explode |
| **Finance, Accounting & Banking** | OFX/QFX, QIF, SWIFT MT940, ISO 20022 `camt.053`, ISO 20022 SEPA `pain.001`, NACHA/ACH (`.ach`), Beancount, Ledger/hledger, XBRL/iXBRL | Pure-Rust bank statement, SEPA/ACH payment batch (with exact NACHA Entry Hash `mod 10^10`), double-entry ledger & XBRL fact inspection with ISO 13616 IBAN MOD-97, US ABA routing check-digit, Luhn PAN & statistical outlier anomaly validation, IBAN/account/routing/PAN/SSN PII redaction (`--redact-pii`), double-entry & statement balance reconciliation (`--reconcile`), deterministic merchant categorization (`--categorize`), FX currency conversion (`--currency`, `--rate`), VAT/sales tax splitting (`--split-tax`), category trial-balance rollups (`--trial-balance`), payee/amount/direction filtering, FITID/transaction deduplication (`--dedupe`), sorting, cross-format `FinanceDiff` with per-category deltas (`export2 diff`), policy audit (`--forbid-fin-pii`, `--require-balanced-ledger`, `--forbid-fin-duplicates`, `--forbid-fin-invalid-ids`), dark-slate cashflow, `#fin-balance-curve` sparkline & category breakdown SVG/PNG + JSON/CSV/XLSX/Markdown/HTML reports, multi-statement merge (`fin-merge`), and per-category explode |
| **Cloud, DevOps & Schemas** | Dockerfile, Docker Compose (`.compose`), Kubernetes YAML (`.k8s`), Terraform HCL (`.tf`), OpenAPI 3.x / Swagger (`.openapi`), GraphQL SDL (`.graphql`), Protocol Buffers (`.proto`), GitHub Actions (`.gha`), Helm Chart/Values (`.helm`) | Pure-Rust multi-stage BuildKit `\` continuation & `COPY --from`/`HEALTHCHECK` container, service topology, K8s workload (`hostNetwork`/`allowPrivilegeEscalation`), Terraform HCL ref-graph, OpenAPI `$ref`/GraphQL/Protobuf schema & 40-char commit-SHA CI workflow inspection with `0..100` compliance scoring and cycle detection, `:latest` image & `@main` action pinning (`--pin-versions`), hardcoded credential redaction (`--redact-secrets`), container/K8s/Terraform/CI hardening (`--harden`: non-root `USER`, drop `privileged`, sanitize `curl\|sh`/`chmod 777`, narrow `0.0.0.0:` ports & `0.0.0.0/0` CIDRs, add `resources.limits`, drop `write-all`), image/action supply-chain BOM extraction (`--extract-images`), dangling/cyclic reference pruning & Kahn topological sorting (`--validate-refs`, `--sort deps`), kind/query filtering, deduplication, cross-format `DevopsDiff` with API schema `breaking_changes` (`export2 diff`), policy audit (`--forbid-unpinned-images`, `--forbid-devops-secrets`, `--require-hardened-devops`, `--forbid-cyclic-devops-deps`), dark-slate architecture & `#devops-dep-graph` SVG/PNG + JSON/CSV/Markdown/HTML reports, multi-manifest merge (`devops-merge`), and per-resource explode |
| **Security, PKI & SBOM** | PEM (`.pem`/`.crt`/`.cer`), ASN.1 DER (`.der`), CSR (`.csr`), JWK (`.jwk`), JWKS (`.jwks`), JWT (`.jwt`), SSH Public Keys (`.pub`/`.sshkey`), OpenPGP ASCII Armor (`.asc`/`.pgp`), SBOM (CycloneDX & SPDX `.sbom`/`.cdx`/`.spdx`) | Pure-Rust ASN.1 DER/X.509 parser (subject/issuer CN, SAN DNS/IP extensions, exact RSA SPKI & EC curve key bits, OIDs, UTCTime/GeneralizedTime expiry, SHA-256 fingerprint), certificate chain validation & leaf-to-root ordering (`--order-chain`), private-key exposure & weak-algorithm detection (`alg=none`, MD5, SHA-1, `<2048`-bit RSA), SBOM SPDX license breakdown & copyleft filtering (`--allow-license`/`--deny-license`), private-key/secret JWK stripping (`--strip-private-keys`), expired cert/token filtering (`--filter-expired`), JWT claim redaction (`--redact-claims`), SHA-256 deduplication, sorting, PEM canonicalization (`--normalize`), cross-format `SecurityDiff` (`export2 diff`), policy audit (`--forbid-private-keys`, `--forbid-expired-certs`, `--forbid-weak-alg`, `--forbid-copyleft`, `--require-valid-chain`), dark-slate chain-timeline & license audit SVG/PNG + JSON/CSV/Markdown/HTML reports, multi-artifact merge (`sec-merge`), and per-item explode |
| **Networking & Packet Captures** | Libpcap (`.pcap`, LE/BE micro/nano), PCAPNG (`.pcapng`, SHB/IDB/EPB), BIND DNS Zone (`.zone`), Hosts (`.hosts`), NetFlow (`.netflow`), Zeek TSV (`.zeek`), iptables (`iptables-save` `.iptables`), HAProxy (`.haproxy`), Nginx (`.nginx`) | Pure-Rust Ethernet/IPv4/IPv6/TCP/UDP/ICMP header & TCP flag (`SYN`/`ACK`/`FIN`/`RST`) dissection, wire-format `UDP/53` DNS query decoding & extraction (`--extract-dns`), BPF-style boolean packet filtering (`--bpf "tcp and port 443 and not icmp"`), protocol/port/IP/action filtering, GDPR subnet-preserving IPv4 & IPv6 `/48` anonymization with Wireshark-valid RFC 1071 IPv4/TCP/UDP checksum recalculation (`--anonymize-ip 24|16|8`), L3/L4 payload truncation & proxy secret scrubbing (`--strip-payload`), 5-tuple flow aggregation (`--dedupe`), record sorting & limiting, cross-format `NetworkDiff` (`export2 diff`), policy audit (`--forbid-insecure-ports`, `--forbid-net-ips`, `--max-net-records`), dark-slate topology & top-talkers SVG/PNG + JSON/CSV/Markdown/HTML reports, multi-capture merge (`net-merge`), and per-protocol explode |
| **Logs, Telemetry & Traces** | Syslog (RFC 5424/3164), CEF (`ArcSight`), LEEF (`QRadar`), CLF/Combined (Apache/Nginx timestamps), Logfmt, OTLP JSON (`resourceSpans`/`resourceLogs`/`resourceMetrics`), Chrome Trace (`.ctrace`), Folded Flamegraph (`.folded`), Prometheus / OpenMetrics (`.prom` + `_bucket` histograms) | Pure-Rust severity histogram, P50/P95/P99 span latency & Prometheus histogram quantile estimation, critical-path trace analysis, Drain-style pattern clustering & PII inspection, severity/service/query/HTTP status filtering (`--min-severity`), email/token/IPv4 redaction (`--redact-pii`), GDPR subnet-preserving IPv4 anonymization (`--anonymize-ip 24|16|8`), parent-child trace tree correlation (`--correlate-trace`), Drain-style log template clustering (`--cluster-patterns`), entry deduplication & flamegraph stack collapsing (`--dedupe`), timestamp/severity/duration/value sorting, signed clock-skew shifting (`--time-shift-ms`), inline `key=value` field extraction (`--extract-fields`), deterministic 1/N error-preserving sampling (`--sample`), entry limiting, cross-format `LogDiff` with added/resolved patterns (`export2 diff`), policy audit (`--forbid-log-pii`, `--max-log-errors`, `--max-log-p95-ms`), stacked SVG flamegraph icicle chart & parent-child trace waterfall SVG/PNG + JSON/CSV/Markdown/HTML reports, chronological multi-stream merge (`log-merge`), and per-service explode |
| **Email, Feeds & Web Captures** | EML (RFC 5322/MIME + RFC 2047), MBOX, HAR 1.2, WARC 1.0/1.1 (ISO 28500), RSS 2.0, Atom 1.0, JSON Feed 1.1, OPML 2.0, MHTML (RFC 2557) | Pure-Rust MIME multipart + Base64/QP + RFC 2047 header decoding, SPF/DKIM/DMARC email auth auditing (`--forbid-web-auth-fail`), HTTP latency P50/P95/P99 inspection & budget checking, cross-format structural/privacy/latency diff (`export2 diff`), PII & credential scanning (emails, Authorization/Cookie/Bearer/API tokens, IPv4s), tracking header & `utm_*`/`fbclid`/`gclid` stripping, URL canonicalization (`--canonicalize-urls`, `--force-https`, `--strip-fragments`), link inventory extraction (`--extract-links`), MIME attachment stripping, query/sender/domain/HTTP status filtering, GUID/URL/Message-ID deduplication, date/title/duration/size sorting, HTML-to-plain-text scrubbing, item limiting, dark-slate HTTP waterfall & metrics SVG/PNG + JSON/CSV/Markdown/HTML digests, multi-feed/thread merge (`web-merge`), and per-message/attachment explode |
| **Archives & Packages** | ZIP, TAR (USTAR/PAX/GNU), TAR.GZ/TGZ, GZIP (RFC 1952 `FNAME`), CPIO (`newc`/`crc`/`odc`), AR (GNU/BSD), DEB, WHL (PEP 427), JAR | Pure-Rust entry, compression/expansion ratio (zip-bomb guard), executable-bit, duplicate SHA-256, unsafe path traversal/symlink, OS junk & package metadata inspection (`DEBIAN/control`, `METADATA`/`WHEEL`/`RECORD`, `META-INF/MANIFEST.MF`), Merkle `root_sha256` content parity, cross-format entry-level SHA-256 diff (`export2 diff`), glob filtering + OS junk stripping, prefix strip/add, path rename (`--rename`), POSIX `chmod` (`--chmod`), path & SHA-256 deduplication, reproducible normalization (sorted entries, zeroed timestamps, sanitized paths), compression level 0..9 repack, directory flattening, CycloneDX-1.5-lite SBOM `export2-manifest.json` injection, dark-slate size treemap SVG/PNG with security bar & JSON/CSV/Markdown/HTML reports, multi-archive merge (`archive-merge`), and path-safe explode |
| **Music, MIDI & Notation** | MIDI (`.mid`/`.kar`), MusicXML 4.0 (`<tie>` merge), MXL (compressed), ABC v2.1, GNU LilyPond (`\relative` + absolute `.ly`), ChordPro (`.cho`), RTTTL, Chiptune MML, Midicsv | Pure-Rust tempo-map duration, polyphony, key/meter, auto-detected chord progression & GM instrument inspection, semitone transpose (with circle-of-fifths key & chord shift), tempo BPM/scale, rhythmic quantization (`1/4`..`1/32`), swing/shuffle groove (`--swing`), chord arpeggiation (`--arpeggiate`), velocity normalization, track/percussion filtering, beat-range trim, deterministic humanization, track merge, dark-studio Piano-Roll SVG/PNG/PDF with velocity strip, polyphonic additive/ADSR WAV/FLAC/AIFF/CAF synth, synchronized LRC/SRT/VTT lyric extraction, multi-score merge (`music-merge`), and per-track explode |
| **2D CAD, PCB & CAM** | DXF (`BLOCKS`/`INSERT` + `ELLIPSE`), G-Code (`I`/`J` + `R` arcs), HP-GL, Gerber X2 (`%LPD*%`/`%LPC*%`), Excellon, KiCad PCB, STEP AP214, IGES 5.3, Tajima DST | Pure-Rust workpiece dimensions, cut/rapid path length, machining time & DRC min-feature inspection, unit scaling, origin normalization, mirror (`--mirror x|y`), rotate (`--rotate`), layer filter/flatten, nearest-neighbor + 2-opt TSP toolpath optimization, RDP polyline simplification, kerf/cutter offset, `cols x rows` PCB panelization, 3D extrusion (`OBJ`/`STL`/`PLY`/`GLB`), dark blueprint SVG/PNG/PDF with `(0,0)` datum crosshair & cut efficiency, manufacturing BOM (`JSON`/`CSV`/`Markdown`), stackup merge (`cad-merge`), and per-layer explode |
| **Scientific & Bio** | FASTA, FASTQ, GenBank, GFF3/GTF, BED, BioVCF (4.2), PDB, mmCIF, SDF/MOL | Pure-Rust GC%, DNA `Tm` & Phred+33 QC inspection, IUPAC reverse-complement, DNA/RNA transcription, NCBI Table 1 translation & 6-frame ORF finder (`--find-orfs`), 5'/3' Phred quality trimming, length/quality filtering, PDB water/HETATM stripping, 3D centroid centering, Euler ring counts, Ramachandran `phi`/`psi` secondary-structure inset, Hill formula & Da molecular weight, CPK 3D SVG/PNG & ball-and-stick 3D OBJ/STL/PLY/XYZ export, multi-file merge (`bio-merge`), and per-record/chain explode |
| **Geospatial & GIS** | GeoJSON, GeoJSONSeq (`.geojsonl`), KML (`gx:Track`), KMZ (DEFLATE), GPX, TopoJSON, WKT/EWKT, Encoded Polyline, ESRI Shapefile (2D/3D Z `.shp`) | Pure-Rust Haversine geodesy & area inspection, Ramer-Douglas-Peucker simplification (`--simplify-m`), precision rounding, exact Sutherland-Hodgman polygon bbox clipping, RFC 7946 Right-Hand Rule ring rewinding, property filtering/stripping, Web Mercator SVG/PNG/HTML cartography with geodesic scale bars & elevation sparklines, lat/lon CSV/XLSX bridge, multi-layer merge (`geo-merge`), and per-layer explode |
| **Localization & Configs** | XCSTRINGS, `.strings`, Android `strings.xml`, ARB, PO/POT, XLIFF, `.properties`, INI, `.env`, ICS, VCF | Pure-Rust cross-platform catalog sync (`iOS <-> Android <-> Flutter <-> Gettext <-> XLIFF <-> CSV/XLSX`), missing-translation fill, placeholder mismatch audit & normalization (`%@`/`%s`/`{0}`/`{{0}}`), `.env` secret detection & redaction, multi-locale merge (`loc-merge`), and per-locale explode |
| **Data & Spreadsheets** | CSV, TSV, XLSX, JSON, JSONL, YAML, TOML, XML, SQL | Pure-Rust Excel OOXML/CSV/JSONL/YAML/TOML/XML/SQL schema inference, PII detection & masking (`--mask-pii`), column select, row filter/sort/dedupe/limit, multi-sheet workbook merge (`data-merge`) & explode, and cross-export to Markdown/HTML/PDF/PNG tables |
| **Documents & Office** | PDF, DOCX, PPTX, EPUB, Markdown, RTF | Pure-Rust PDF 1.x/OOXML/EPUB/RTF inspect, cross-convert, multi-page PDF writer with diagonal watermarks, page/slide slicing, in-place embedded image compression, metadata stripping, multi-document PDF merge (`doc-merge`), and asset explosion (`explode`) |
| **Photo, RAW & Print** | AVIF, JXL, DNG, CR2, NEF, ARW, TIFF (RGB/CMYK), PDF (`/DeviceCMYK`), HEIC, JPEG | Pure-Rust EXIF/GPS/ICC/XMP inspection, linear-light RAW develop (EV, WB, highlights/shadows, vibrance), auto-orient, strip GPS, copyright/artist tagging, 300 DPI bleed + crop marks + FOGRA39/SWOP CMYK TIFF & PDF (`/MediaBox`/`/BleedBox`/`/TrimBox`) |
| **Raster & VFX** | PNG, JPEG, WebP, GIF, APNG, TIFF, EXR, HDR, DDS, KTX2, HEIC, PDF | Recolor, resize, trim, pad, blur, dither, tonemap, normal map, target size |
| **Design & Vector** | PSD, SVG, SMIL, TSX, Vue, Svelte, SwiftUI, VectorDrawable, G-code | Strip layers, flatten groups, recolor, optimize, rasterize, codegen |
| **Animation** | Lottie, dotLottie, GIF, APNG, SMIL | Strip layers or animations, recolor keyframes, assemble frames |
| **3D & Spatial** | GLB, glTF, OBJ, STL, PLY, OFF, USDZ, FBX, DAE, X3D, SCAD | Strip nodes, recolor PBR materials, decimate, scale, center, thumbnails |
| **Audio** | WAV, AIFF, AU, CAF, FLAC, M4A, MP3, OGG, Opus | Normalize, trim, fade, gain, speed, waveform SVG, spectrogram PNG |
| **Fonts & Palettes** | TTF, OTF, WOFF, ASE, GPL, ACO, `.cube` LUT, Design Tokens, CSS | Extract palettes, bake 3D LUTs, export W3C tokens, CSS variables, GLSL |

Also included: sprite atlas packing, contact sheets, layer explosion (`explode`), visual diff heatmaps, policy auditing (`check --fix`), deterministic ZIP bundles with SHA-256 receipts, an MCP stdio server (`mcp`), and optional macOS Apple Vision / Core ML (ANE) ops.

<details>
<summary>All supported formats</summary>

- **Video & Streaming:** `mp4`, `mov`, `mkv`, `webm`, `avi`, `m4v`, `3gp`, `flv`, `ts`, `ogv`, `y4m`, `mjpeg`, `m3u8`
- **Subtitles & Lyrics:** `srt`, `vtt`, `ass`, `ssa`, `sbv`, `sub`, `lrc`, `ttml`, `scc`, `subjson`
- **Automotive, Robotics & IoT Telemetry:** `dbc`, `canasc` (`.canasc`, `.can.asc`), `candump`, `mcap`, `urdf`, `gsdf` (`.world`, `.sdf.xml`), `nmea`, `influxlp` (`.lp`), `waypoints`
- **Game Dev, Voxels & Mocap:** `vox`, `bvh`, `tmx`, `ldtk`, `aseprite`, `fnt` (`.fnt`, `.bmfont`), `atlas`, `mtl`, `yarn`
- **Healthcare, Clinical & Medical Imaging:** `dcm` (`.dcm`, `.dicom`), `hl7`, `fhirjson` (`.fhir.json`), `fhirndjson` (`.fhir.ndjson`), `cda` (`.cda`, `.ccda`), `edf`, `nii`, `hea`, `astm` (`.astm`, `.lis`)
- **AI, ML Weights & Datasets:** `gguf`, `safetensors`, `onnx`, `npy`, `hftok` (`.hftok`, `.tokenizer.json`), `chatjsonl` (`.chatjsonl`, `.sft.jsonl`), `modelcard` (`.modelcard`, `.modelcard.md`), `mleval` (`.mleval`, `.eval.json`), `peft` (`.peft`, `.lora`, `adapter_config.json`)
- **Academic & Knowledge Graphs:** `bib` (`.bib`, `.bibtex`), `ris`, `csljson` (`.csljson`, `.csl.json`), `enw` (`.enw`, `.enxml`), `tex` (`.tex`, `.ltx`), `org`, `ttl` (`.ttl`, `.nt`), `jsonld`, `graphml`
- **Finance, Accounting & Banking:** `ofx` (`.ofx`, `.qfx`), `qif`, `mt940` (`.mt940`, `.sta`), `camt053` (`.camt053`, `.camt`), `pain001` (`.pain001`, `.sepa`), `ach` (`.ach`, `.nacha`), `beancount`, `ledger` (`.ledger`, `.journal`), `xbrl`
- **Cloud, DevOps & Schemas:** `dockerfile`, `compose`, `k8s`, `tf` (`.tf`, `.hcl`), `openapi`, `graphql` (`.graphql`, `.gql`), `proto`, `gha`, `helm`
- **Security, PKI & SBOM:** `pem` (`.pem`, `.crt`, `.cer`), `der`, `csr`, `jwk`, `jwks`, `jwt`, `sshkey` (`.pub`, `.sshkey`), `pgp` (`.asc`, `.pgp`), `sbom` (`.sbom`, `.cdx`, `.spdx`)
- **Networking & Packet Captures:** `pcap`, `pcapng`, `zone` (`.zone`), `hosts`, `netflow`, `zeek`, `iptables`, `haproxy`, `nginx`
- **Logs, Telemetry & Traces:** `syslog`, `cef`, `leef`, `clf`, `accesslog`, `logfmt`, `otlp`, `ctrace`, `trace`, `folded`, `prom`, `openmetrics`
- **Email, Feeds & Web Captures:** `eml`, `mbox`, `har`, `warc`, `rss`, `atom`, `jsonfeed`, `opml`, `mhtml`, `mht`
- **Archives & Packages:** `zip`, `tar`, `tar.gz`, `tgz`, `gz`, `cpio`, `ar`, `a`, `deb`, `whl`, `jar`
- **Music, MIDI & Notation:** `midi` (`.mid`, `.kar`), `musicxml`, `mxl`, `abc`, `lilypond` (`.ly`), `chordpro` (`.cho`), `rtttl`, `mml`, `midcsv`
- **2D CAD, PCB & CAM:** `dxf`, `gcode`, `nc`, `hpgl`, `plt`, `gerber` (`.gbr`), `excellon` (`.drl`), `kicad-pcb` (`.kicad_pcb`), `step`, `iges`, `dst`
- **Scientific & Bio:** `fasta`, `fastq`, `genbank`, `gff3`, `bed`, `biovcf`, `pdb`, `mmcif`, `sdf`
- **Geospatial & GIS:** `geojson`, `geojsonl`, `geojsons`, `kml`, `kmz`, `gpx`, `topojson`, `wkt`, `ewkt`, `polyline`, `shp`
- **Localization & Configs:** `xcstrings`, `strings`, `android.xml`, `arb`, `po`, `pot`, `xliff`, `xlf`, `properties`, `ini`, `cfg`, `env`, `ics`, `vcf`
- **Data & Spreadsheets:** `csv`, `tsv`, `xlsx`, `json`, `jsonl`, `yaml`, `toml`, `xml`, `sql`
- **Documents & Office:** `pdf`, `md`, `docx`, `pptx`, `epub`, `rtf`
- **Photo & Camera RAW:** `avif`, `jxl`, `dng`, `cr2`, `nef`, `arw`
- **Raster & VFX:** `png`, `jpg`, `webp`, `gif`, `apng`, `bmp`, `tiff`, `tga`, `ico`, `cur`, `icns`, `qoi`, `ppm`, `pgm`, `pbm`, `xbm`, `xpm`, `ff`, `sgi`, `ras`, `hdr`, `exr`, `pcx`, `fits`, `dds`, `ktx2`, `heic`, `jp2`, `ascii`, `ansi`, `html`, `pdf`, `eps`, `ps`
- **Design, Vector & Code:** `psd`, `svg`, `smil`, `tsx`, `vue`, `svelte`, `vectordrawable`, `swiftui`, `hpgl`, `geojson`, `gcode`, `tres`, `plist`, `xcassets`, `glsl`, `datauri`, `tokens`, `css`
- **Animation:** `lottie`, `dotlottie`
- **3D:** `glb`, `gltf`, `obj`, `stl`, `ply`, `off`, `xyz`, `pcd`, `usdz`, `fbx`, `dae`, `x3d`, `wrl`, `mjcf`, `scad`
- **Audio:** `wav`, `aiff`, `au`, `caf`, `flac`, `m4a`, `mp3`, `ogg`, `opus`
- **Fonts & Palettes:** `ttf`, `otf`, `woff`, `ase`, `gpl`, `aco`, `cube`

</details>

## Performance

Export² is engineered for speed without downgrading output quality (every optimization is verified bit-identical by SHA-256):

- **Hardware-first streaming video & zero-copy remuxing:** streams multi-gigabyte videos directly file-to-file (`input -> output`) with live `-progress` telemetry (zero full-file RAM buffering), automatically selects `VideoToolbox` (Apple Silicon), `NVENC`, `QSV`, or `VAAPI` (plus zero-FFmpeg macOS `AVFoundation` fallback and browser `WebCodecs`), uses `-c copy` stream remuxing for lossless container changes, and relocates MP4/MOV `moov` atoms in pure Rust for instant web faststart.
- **Multi-core & LUT-accelerated raster/shader kernels:** 256-entry channel LUTs for tonemapping and color adjustments, precomputed HSL color shifters, single-pass Sobel luma and separable seam weights, zero-clone resize/trim/deinterlace, single-decode perceptual diff, and Rayon row/frame parallelism on native.
- **Compact footprint:** single native CLI binary (`~3.3 MB` release) and zero-import `export2_wasm.wasm` running off the UI thread in a Web Worker over a zero-Base64 binary C-ABI.
- **Hardened & Tear-verified:** `#![forbid(unsafe_code)]`, non-blocking FFmpeg timeout watchdogs, ZIP-slip and duplicate-entry protection, HTTP API key auth / payload & header caps, and continuous property-based + concurrent stateful model testing via `@anomaly/tear`.

| 1024x1024 End-to-End Workload (`--release`, PNG decode + op + QOI/PNG encode) | Time | Quality |
| :--- | ---: | :--- |
| AgX / ACES filmic tonemap | 12.7 - 13.4 ms | Bit-identical (256-entry LUT) |
| Edge-seeded BFS background removal | 11.8 ms | Bit-identical |
| Auto-trim + inward edge scan | 13.3 ms | Bit-identical |
| Seamless tiling / Bayer 4x4 dither | 14.1 - 14.5 ms | Bit-identical |
| Sobel normal map / HSL recolor / Kodak 2383 LUT | 17.1 - 18.9 ms | Bit-identical (Rayon multi-core) |
| Perceptual visual diff + PNG heatmap | 23.9 ms | Bit-identical (single-decode) |
| MJPEG container inspection (zero-decode SOF) | 0.06 ms | Exact dimensions |

## Workspace

| Path | Role |
| :--- | :--- |
| `crates/export2-core` | Safe Rust (`#![forbid(unsafe_code)]`) codecs, ops, recipes, auditor, watcher |
| `crates/export2-cli` | `export2` CLI, headless HTTP job server (`serve`), diagnostics (`doctor`), and 55-tool MCP server |
| `docker/` | Production CPU (`Dockerfile`) and NVIDIA NVENC (`Dockerfile.nvidia`) container images |
| `crates/export2-wasm` | Zero-import WebAssembly bridge (JSON and binary C-ABI) |
| `crates/export2-apple-ml` | Optional macOS Swift helper for Apple Vision, Core ML (ANE), and AVFoundation |
| `apps/desktop` | Tauri v2 and React studio app |
| `packages/ui` | `@export2/ui` component library |
| `examples` | Sample YAML pipelines |

## Development

```bash
# Rust tests (core unit + integration, WASM, CLI MCP)
cargo test -p export2-core --lib
cargo test -p export2-core --test integration
cargo test -p export2-wasm
cargo test -p export2-cli

# Rebuild the WebAssembly engine
cargo build --profile wasm-release -p export2-wasm --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/wasm-release/export2_wasm.wasm apps/desktop/public/wasm/export2_wasm.wasm

# Property-based (223 tests across 33 suites) and 22 concurrent stateful Tear MBT suites
cd apps/desktop
bun run test:pbt
bun run test:tear
```

## License

MIT. See [LICENSE](./LICENSE).
