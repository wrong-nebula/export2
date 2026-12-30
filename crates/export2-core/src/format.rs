//! Supported media formats and magic-byte/extension detection (59 pure-Rust core formats).

use std::fmt;
use std::path::Path;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::bundle::read_zip_entries;
use crate::error::{Error, Result};

/// Broad media category for a [`Format`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum MediaKind {
    /// Pixel-based raster, HDR, VFX, scientific, or GPU texture image.
    Raster,
    /// Layered design document or design token sheet.
    Design,
    /// Structured vector graphic, print document, CNC toolpath, or vector code export.
    Vector,
    /// Vector motion graphic (Lottie JSON / dotLottie / SMIL).
    Animation,
    /// 3D scene, CAD, robotics, or point-cloud mesh asset.
    Model3d,
    /// OpenType / TrueType vector font file.
    Font,
    /// Uncompressed or compressed audio file (WAV, AIFF, AU, CAF, FLAC, M4A, MP3, OGG, OPUS, MIDI).
    Audio,
    /// Color swatch palette or 3D color-grading LUT (ASE, GPL, ACO, CUBE).
    Palette,
    /// Digital video container, raw video stream, or adaptive playlist (MP4, MOV, MKV, `WebM`, AVI, Y4M, etc.).
    Video,
    /// Subtitles, closed captions, and synchronized lyrics (SRT, VTT, ASS, SSA, SBV, SUB, LRC, TTML, SCC).
    Subtitle,
    /// Documents, slide decks, publishing, and e-books (PDF, DOCX, PPTX, EPUB, Markdown, RTF).
    Document,
    /// Spreadsheets, tabular datasets, and structured configs (CSV, TSV, XLSX, JSON, JSONL, YAML, TOML, XML, SQL).
    Data,
    /// Localization catalogs, app configs, calendars, and contacts (XCSTRINGS, STRINGS, Android XML, ARB, PO, XLIFF, PROPERTIES, INI, ENV, ICS, VCF).
    Localization,
    /// Geospatial vector datasets, GPS tracks, and cartographic formats (`GeoJSON`, `GeoJSONSeq`, KML, KMZ, GPX, `TopoJSON`, WKT, Polyline, Shapefile).
    Geo,
    /// Scientific, bioinformatics, genomics, and molecular structure formats (`FASTA`, `FASTQ`, `GenBank`, `GFF3`, `BED`, `BioVCF`, `PDB`, `mmCIF`, `SDF/MOL`).
    Bio,
    /// 2D CAD, technical drawings, PCB artwork, CNC/laser toolpaths, and CAM formats (`DXF`, `G-Code`, `HP-GL`, `Gerber`, `Excellon`, `KiCad PCB`, `STEP`, `IGES`, `DST`).
    Cad,
    /// Music, MIDI sequences, sheet notation, lead sheets, chiptune MML, and ringtones (`MIDI`, `MusicXML`, `MXL`, `ABC`, `LilyPond`, `ChordPro`, `RTTTL`, `MML`, `Midicsv`).
    Music,
    /// Archives, tarballs, and software package containers (`ZIP`, `TAR`, `TAR.GZ`, `GZIP`, `CPIO`, `AR`, `DEB`, `WHL`, `JAR`).
    Archive,
    /// Email, messaging, syndication feeds, and web captures (`EML`, `MBOX`, `HAR`, `WARC`, `RSS`, `ATOM`, `JSONFEED`, `OPML`, `MHTML`).
    Web,
    /// Logs, security events, distributed traces, flamegraphs, and metrics (`Syslog`, `CEF`, `LEEF`, `CLF`, `Logfmt`, `OTLP`, `ChromeTrace`, `Folded`, `Prom`).
    Log,
    /// Crypto, PKI, X.509 certificates, keys, JWTs, `OpenPGP`, and SBOM artifacts (`PEM`, `DER`, `CSR`, `JWK`, `JWKS`, `JWT`, `SSH`, `PGP`, `SBOM`).
    Security,
    /// Networking, packet captures, flows, DNS zones, firewalls, and reverse-proxy configs (`PCAP`, `PCAPNG`, `Zone`, `Hosts`, `NetFlow`, `Zeek`, `iptables`, `HAProxy`, `Nginx`).
    Network,
    /// Cloud, `DevOps`, `IaC`, container stacks, CI workflows, and API schemas (`Dockerfile`, `Compose`, `K8s`, `Terraform`, `OpenAPI`, `GraphQL`, `Protobuf`, `GhActions`, `Helm`).
    Devops,
    /// Finance, accounting, banking statements, payment batches, and filings (`OFX`, `QIF`, `MT940`, `camt.053`, `pain.001`, `NACHA`, `Beancount`, `Ledger`, `XBRL`).
    Finance,
    /// Academic citations, scholarly manuscripts, and linked-data knowledge graphs (`BibTeX`, `RIS`, `CSL-JSON`, `EndNote`, `LaTeX`, `Org-mode`, `Turtle`, `JSON-LD`, `GraphML`).
    Academic,
    /// AI, machine-learning model weights, tensors, tokenizers, SFT/DPO datasets, model cards, evals, and adapters (`GGUF`, `Safetensors`, `ONNX`, `NumPy`, `HF Tokenizer`, `Chat JSONL`, `Model Card`, `ML Eval`, `PEFT/LoRA`).
    Ml,
    /// Healthcare, clinical records, biosignal waveforms, and medical imaging (`DICOM`, `HL7 v2`, `FHIR R4 JSON`, `FHIR R4 NDJSON`, `C-CDA`, `EDF/EDF+`, `NIfTI-1`, `WFDB`, `ASTM E1394`).
    Med,
    /// Game dev, voxels, skeletal mocap, tilemaps, sprites, bitmap fonts, texture atlases, PBR materials, and dialogue scripts (`VOX`, `BVH`, `TMX`, `LDtk`, `Aseprite`, `BMFont`, `Atlas`, `MTL`, `Yarn`).
    Game,
    /// Automotive, robotics, CAN bus, ROS 2, GNSS, drone, and `IoT` telemetry (`DBC`, `CAN ASC`, `SocketCAN`, `MCAP`, `URDF`, `Gazebo SDF`, `NMEA-0183`, `InfluxDB LP`, `MAVLink Waypoints`).
    Telemetry,
}

/// File formats supported natively by `export2-core`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Format {
    /// Portable Network Graphics (`.png`).
    Png,
    /// JPEG image (`.jpg`, `.jpeg`).
    Jpeg,
    /// WebP image (`.webp`).
    Webp,
    /// Graphics Interchange Format (`.gif`).
    Gif,
    /// Animated PNG (`.apng`).
    Apng,
    /// Windows Bitmap (`.bmp`).
    Bmp,
    /// Quite OK Image (`.qoi`).
    Qoi,
    /// Netpbm Portable Pixmap / Arbitrary Map (`.ppm`, `.pam`).
    Ppm,
    /// Radiance RGBE High Dynamic Range image (`.hdr`).
    Hdr,
    /// `OpenEXR` uncompressed float VFX raster (`.exr`).
    Exr,
    /// `ZSoft` PCX raster image (`.pcx`).
    Pcx,
    /// NASA FITS 16-bit scientific/astronomy raster (`.fits`).
    Fits,
    /// `DirectDraw` Surface GPU texture (`.dds`).
    Dds,
    /// Khronos Texture 2.0 GPU container (`.ktx2`).
    Ktx2,
    /// Icon container with embedded PNG (`.ico`).
    Ico,
    /// Apple macOS icon bundle with embedded PNG (`.icns`).
    Icns,
    /// Tagged Image File Format (`.tif`, `.tiff`).
    Tiff,
    /// Truevision TGA texture format (`.tga`).
    Tga,
    /// Portable Document Format (`.pdf`).
    Pdf,
    /// Encapsulated PostScript (`.eps`).
    Eps,
    /// Scalable Vector Graphics (`.svg`).
    Svg,
    /// Zero-JS SMIL animated SVG (`.smil.svg`).
    Smil,
    /// React TSX vector icon component (`.tsx`).
    Tsx,
    /// Android `VectorDrawable` XML (`.vd.xml`).
    VectorDrawable,
    /// Apple `SwiftUI` Shape path source (`.swift`).
    SwiftUi,
    /// Self-contained Base64 HTML preview card (`.html`).
    Html,
    /// Godot 4 `AtlasTexture` resource (`.tres`).
    Tres,
    /// Plain-text ASCII art (`.txt`).
    Ascii,
    /// 24-bit `TrueColor` Unicode half-block ANSI art (`.ans`).
    Ansi,
    /// Plotter / laser / CNC 2.5D toolpath (`.gcode`).
    Gcode,
    /// Adobe Photoshop Document (`.psd`).
    Psd,
    /// W3C DTCG Design Tokens JSON (`.tokens.json`).
    Tokens,
    /// CSS custom properties & data-URI stylesheet (`.css`).
    Css,
    /// Adobe Swatch Exchange color palette (`.ase`).
    Ase,
    /// GIMP / Inkscape color palette (`.gpl`).
    Gpl,
    /// Adobe Photoshop color swatches (`.aco`).
    Aco,
    /// Adobe 3D Color Grading LUT (`.cube`).
    Cube,
    /// Bodymovin / Lottie JSON animation (`.json`, `.lottie.json`).
    Lottie,
    /// `dotLottie` archive bundle (`.lottie`).
    DotLottie,
    /// Binary glTF 2.0 3D asset (`.glb`).
    Glb,
    /// JSON glTF 2.0 3D asset (`.gltf`).
    Gltf,
    /// Wavefront OBJ 3D mesh (`.obj`).
    Obj,
    /// Binary STL 3D mesh (`.stl`).
    Stl,
    /// Polygon File Format 3D scan/mesh (`.ply`).
    Ply,
    /// Object File Format 3D mesh (`.off`).
    Off,
    /// ASCII XYZ `LiDAR` point cloud (`.xyz`).
    Xyz,
    /// Point Cloud Data ASCII format (`.pcd`).
    Pcd,
    /// Apple AR Quick Look / `VisionOS` 64-byte aligned USDZ archive (`.usdz`).
    Usdz,
    /// Autodesk FBX ASCII 3D mesh (`.fbx`).
    Fbx,
    /// COLLADA 3D interchange XML (`.dae`).
    Dae,
    /// ISO X3D XML 3D scene (`.x3d`).
    X3d,
    /// VRML97 3D scene text (`.wrl`).
    Wrl,
    /// `MuJoCo` Robotics MJCF XML scene (`.mjcf`).
    Mjcf,
    /// `OpenSCAD` polyhedron script (`.scad`).
    Scad,
    /// TrueType vector font (`.ttf`).
    Ttf,
    /// OpenType CFF/SFNT vector font (`.otf`).
    Otf,
    /// PCM Waveform Audio (`.wav`).
    Wav,
    /// Apple Audio Interchange File Format (`.aiff`).
    Aiff,
    /// Sun/NeXT PCM Audio (`.au`).
    Au,
    /// Apple Core Audio Format (`.caf`).
    Caf,
    /// Free Lossless Audio Codec (`.flac`).
    Flac,
    /// Standard MIDI Sequence (`.mid`).
    Midi,
    /// Apple MPEG-4 Audio (`.m4a`).
    M4a,
    /// Farbfeld 16-bit RGBA raster (`.ff`).
    Ff,
    /// Netpbm Grayscale Pixmap (`.pgm`).
    Pgm,
    /// Netpbm 1-bit Portable Bitmap (`.pbm`).
    Pbm,
    /// X11 C-header 1-bit Bitmap (`.xbm`).
    Xbm,
    /// X11 `PixMap` C-array raster (`.xpm`).
    Xpm,
    /// Silicon Graphics RGB image (`.sgi`).
    Sgi,
    /// Sun Raster image (`.ras`).
    Ras,
    /// Mouse Cursor with hotspot (`.cur`).
    Cur,
    /// Apple HEIF/HEIC image (`.heic`, native macOS `sips` + ISOBMFF).
    Heic,
    /// JPEG 2000 image (`.jp2`, native macOS `sips` + JP2 box).
    Jp2,
    /// Web Open Font Format 1.0 (`.woff`).
    Woff,
    /// Vue 3 Single-File icon component (`.vue`).
    Vue,
    /// Svelte 5 icon component (`.svelte`).
    Svelte,
    /// HP-GL/2 pen plotter vector toolpath (`.hpgl`).
    Hpgl,
    /// Standalone `PostScript` Level 2 document (`.ps`).
    Ps,
    /// Apple XML Property List metadata/palette (`.plist`).
    Plist,
    /// Apple Xcode Asset Catalog `Contents.json` (`.xcassets.json`).
    Xcassets,
    /// RFC 7946 `GeoJSON` `FeatureCollection` (`.geojson`).
    Geojson,
    /// WebGL / GLSL 3.00 fragment shader (`.glsl`).
    Glsl,
    /// Inline Base64 Data URI string (`.uri.txt`).
    DataUri,
    /// MPEG-1/2 Layer III Audio (`.mp3`).
    Mp3,
    /// Ogg Vorbis Audio (`.ogg`).
    Ogg,
    /// Ogg Opus Audio (`.opus`).
    Opus,
    /// MPEG-4 Part 14 Video (`.mp4`).
    Mp4,
    /// Apple `QuickTime` Movie (`.mov`).
    Mov,
    /// Matroska Multimedia Container (`.mkv`).
    Mkv,
    /// `WebM` Open Web Video (`.webm`).
    Webm,
    /// Audio Video Interleave (`.avi`).
    Avi,
    /// Apple iTunes MPEG-4 Video (`.m4v`).
    M4v,
    /// 3GPP Mobile Video (`.3gp`).
    #[serde(rename = "3gp")]
    ThreeGp,
    /// Flash Video Container (`.flv`).
    Flv,
    /// MPEG Transport Stream (`.ts`, `.m2ts`).
    Ts,
    /// Ogg Theora Video (`.ogv`).
    Ogv,
    /// Raw YUV4MPEG2 Uncompressed Video Stream (`.y4m`).
    Y4m,
    /// Motion JPEG Video Stream (`.mjpeg`, `.mjpg`).
    Mjpeg,
    /// HLS / VLC M3U8 Media Playlist (`.m3u8`).
    M3u8,
    /// `SubRip` Subtitles (`.srt`).
    Srt,
    /// `WebVTT` HTML5 Video Text Tracks (`.vtt`).
    Vtt,
    /// Advanced `SubStation` Alpha Styled Subtitles (`.ass`).
    Ass,
    /// `SubStation` Alpha v4 Subtitles (`.ssa`).
    Ssa,
    /// `YouTube` `SubViewer` Subtitles (`.sbv`).
    Sbv,
    /// `MicroDVD` Frame-Based Subtitles (`.sub`).
    Sub,
    /// Synchronized Song Lyrics (`.lrc`).
    Lrc,
    /// W3C Timed Text Markup Language / Netflix DFXP (`.ttml`).
    Ttml,
    /// Scenarist Closed Captions CEA-608 Broadcast (`.scc`).
    Scc,
    /// Structured JSON Timed-Text Cues (`.sub.json`).
    SubJson,
    /// AV1 Image File Format (`.avif`).
    Avif,
    /// JPEG XL next-gen image format (`.jxl`).
    Jxl,
    /// Adobe Digital Negative Camera RAW (`.dng`).
    Dng,
    /// Canon RAW Version 2 (`.cr2`).
    Cr2,
    /// Nikon Electronic Format Camera RAW (`.nef`).
    Nef,
    /// Sony Alpha RAW (`.arw`).
    Arw,
    /// Markdown document (`.md`, `.markdown`).
    Markdown,
    /// Microsoft Word Open XML Document (`.docx`).
    Docx,
    /// Microsoft `PowerPoint` Open XML Presentation (`.pptx`).
    Pptx,
    /// IDPF / W3C Electronic Publication e-book (`.epub`).
    Epub,
    /// Rich Text Format document (`.rtf`).
    Rtf,
    /// Comma-Separated Values tabular data (`.csv`).
    Csv,
    /// Tab-Separated Values tabular data (`.tsv`).
    Tsv,
    /// Microsoft Excel Open XML Workbook (`.xlsx`).
    Xlsx,
    /// Structured JSON data records or objects (`.json`).
    JsonData,
    /// Newline-Delimited JSON records (`.jsonl`, `.ndjson`).
    Jsonl,
    /// YAML structured data or config (`.yaml`, `.yml`).
    Yaml,
    /// TOML structured config or table array (`.toml`).
    Toml,
    /// Structured XML dataset (`.xml`).
    XmlData,
    /// SQL `CREATE TABLE` + `INSERT INTO` batch script (`.sql`).
    Sql,
    /// Apple Xcode String Catalog JSON (`.xcstrings`).
    Xcstrings,
    /// Apple iOS/macOS Localizable Strings (`.strings`).
    #[serde(rename = "strings")]
    AppleStrings,
    /// Android `strings.xml` resource catalog (`.android.xml`).
    #[serde(rename = "android-xml")]
    AndroidXml,
    /// Flutter Application Resource Bundle JSON (`.arb`).
    Arb,
    /// GNU Gettext Portable Object translation catalog (`.po`, `.pot`).
    Po,
    /// OASIS XLIFF 1.2 / 2.0 localization interchange XML (`.xliff`, `.xlf`).
    Xliff,
    /// Java / JVM Properties resource bundle (`.properties`).
    Properties,
    /// INI / CFG sectioned configuration file (`.ini`, `.cfg`).
    Ini,
    /// Environment variable configuration file (`.env`).
    #[serde(rename = "env")]
    Dotenv,
    /// RFC 5545 iCalendar event schedule (`.ics`).
    Ics,
    /// RFC 6350 vCard contacts bundle (`.vcf`).
    Vcf,
    /// RFC 8142 Newline-Delimited `GeoJSON` Feature Sequence (`.geojsonl`, `.geojsons`).
    #[serde(rename = "geojsonl")]
    GeojsonSeq,
    /// OGC Keyhole Markup Language 2.2 (`.kml`).
    Kml,
    /// Compressed Google Earth KMZ Archive (`.kmz`).
    Kmz,
    /// GPS Exchange Format 1.1 tracks, routes, and waypoints (`.gpx`).
    Gpx,
    /// Quantized shared-arc `TopoJSON` v1 topology (`.topojson`).
    Topojson,
    /// OGC Simple Features Well-Known Text / EWKT (`.wkt`).
    Wkt,
    /// Google / Mapbox / Strava Encoded Polyline5 (`.polyline`).
    Polyline,
    /// ESRI Binary Shapefile geometry (`.shp`).
    Shp,
    /// FASTA DNA, RNA, or protein sequence records (`.fasta`, `.fa`, `.fna`, `.faa`).
    Fasta,
    /// FASTQ sequencing reads with Phred+33 quality scores (`.fastq`, `.fq`).
    Fastq,
    /// NCBI `GenBank` annotated sequence flatfile (`.gb`, `.gbk`, `.genbank`).
    Genbank,
    /// Generic Feature Format v3 / GTF genomic annotations (`.gff3`, `.gff`, `.gtf`).
    Gff3,
    /// UCSC Browser Extensible Data genomic intervals (`.bed`).
    Bed,
    /// Variant Call Format 4.2 genomic variant records (`.bio.vcf`, `.gvcf`, or sniffed `.vcf`).
    #[serde(rename = "biovcf")]
    BioVcf,
    /// Protein Data Bank 3D atomic coordinates (`.pdb`, `.ent`).
    Pdb,
    /// Macromolecular Crystallographic Information File (`.cif`, `.mmcif`).
    Mmcif,
    /// MDL V2000/V3000 Molecular Structure-Data File (`.sdf`, `.mol`).
    Sdf,
    /// `AutoCAD` DXF ASCII 2D CAD drawing (`.dxf`).
    Dxf,
    /// RS-274X / Gerber X2 PCB fabrication artwork (`.gbr`, `.gtl`, `.gbl`, `.gts`, `.gbs`, `.gto`, `.gbo`, `.gko`, `.gm1`).
    Gerber,
    /// Excellon NC PCB drill & routed slot file (`.drl`, `.xln`, `.exc`).
    Excellon,
    /// `KiCad` S-expression PCB layout document (`.kicad_pcb`).
    #[serde(rename = "kicad-pcb")]
    KicadPcb,
    /// ISO 10303-21 STEP AP214 CAD geometry exchange (`.step`, `.stp`).
    Step,
    /// ANSI / ISO IGES 5.3 fixed-width CAD geometry exchange (`.igs`, `.iges`).
    Iges,
    /// Tajima DST binary embroidery stitch CAM format (`.dst`).
    Dst,
    /// W3C `MusicXML` 4.0 partwise symbolic score XML (`.musicxml`).
    MusicXml,
    /// Compressed `MusicXML` ZIP container with `META-INF/container.xml` (`.mxl`).
    Mxl,
    /// ABC Music Notation v2.1 text score (`.abc`).
    Abc,
    /// GNU `LilyPond` symbolic sheet-music source (`.ly`).
    LilyPond,
    /// `ChordPro` songbook / lead sheet with inline chord brackets and lyrics (`.cho`, `.chopro`, `.chordpro`).
    ChordPro,
    /// Nokia / embedded Ring Tone Text Transfer Language melody (`.rtttl`).
    Rtttl,
    /// Music Macro Language chiptune / FM synthesizer score (`.mml`).
    Mml,
    /// Structured tabular `Midicsv` MIDI event stream (`.midcsv`).
    MidCsv,
    /// Universal PKZIP compressed archive (`.zip`).
    Zip,
    /// POSIX USTAR / PAX tape archive (`.tar`).
    Tar,
    /// Gzip-compressed POSIX TAR archive (`.tar.gz`, `.tgz`).
    #[serde(rename = "tar.gz", alias = "tgz", alias = "targz")]
    TarGz,
    /// RFC 1952 single-stream Gzip file (`.gz`).
    Gzip,
    /// SVR4 `newc` / `crc` / POSIX `odc` CPIO archive (`.cpio`).
    Cpio,
    /// Unix static archive container (`.ar`, `.a`).
    Ar,
    /// Debian binary software package (`.deb`).
    Deb,
    /// Python Wheel PEP 427 binary package (`.whl`).
    Whl,
    /// Java Archive with `META-INF/MANIFEST.MF` (`.jar`).
    Jar,
    /// RFC 5322 / MIME internet email message (`.eml`).
    Eml,
    /// Unix mailbox archive of RFC 5322 messages (`.mbox`).
    Mbox,
    /// HTTP Archive 1.2 network waterfall capture JSON (`.har`).
    Har,
    /// ISO 28500 Web `ARChive` container (`.warc`).
    Warc,
    /// RSS 2.0 XML syndication feed (`.rss`).
    Rss,
    /// RFC 4287 Atom 1.0 XML syndication feed (`.atom`).
    Atom,
    /// JSON Feed v1.1 structured web feed (`.jsonfeed`).
    JsonFeed,
    /// OPML 2.0 feed subscription and outline XML (`.opml`).
    Opml,
    /// RFC 2557 MIME aggregate HTML web snapshot (`.mhtml`, `.mht`).
    Mhtml,
    /// RFC 5424 / RFC 3164 structured syslog stream (`.syslog`).
    Syslog,
    /// `ArcSight` Common Event Format security logs (`.cef`).
    Cef,
    /// IBM `QRadar` Log Event Extended Format (`.leef`).
    Leef,
    /// Apache / Nginx Common & Combined HTTP Access Log (`.clf`, `.accesslog`).
    Clf,
    /// Structured `key=value` logfmt stream (`.logfmt`).
    Logfmt,
    /// `OpenTelemetry` Protocol JSON spans & logs (`.otlp`).
    Otlp,
    /// Chrome Trace Event JSON profile (`.ctrace`, `.trace`).
    #[serde(rename = "ctrace")]
    ChromeTrace,
    /// Collapsed CPU flamegraph stack profile (`.folded`).
    Folded,
    /// Prometheus / `OpenMetrics` exposition format (`.prom`, `.openmetrics`).
    Prom,
    /// PEM-encoded X.509 certificate, chain, CSR, or key (`.pem`, `.crt`, `.cer`).
    Pem,
    /// Binary ASN.1 DER X.509 certificate or key (`.der`).
    Der,
    /// PKCS#10 Certificate Signing Request (`.csr`).
    Csr,
    /// RFC 7517 JSON Web Key (`.jwk`).
    Jwk,
    /// JSON Web Key Set (`.jwks`).
    Jwks,
    /// JSON Web Token (`.jwt`).
    Jwt,
    /// OpenSSH public or private key (`.pub`, `.sshkey`).
    #[serde(rename = "sshkey")]
    SshKey,
    /// `OpenPGP` ASCII Armor key block or signed message (`.asc`, `.pgp`).
    Pgp,
    /// `CycloneDX` or SPDX Software Bill of Materials JSON (`.sbom`, `.cdx`, `.spdx`).
    Sbom,
    /// Classic libpcap binary packet capture (`.pcap`).
    Pcap,
    /// Next-Generation PCAPNG binary packet capture (`.pcapng`).
    Pcapng,
    /// BIND / RFC 1035 DNS Zone file (`.zone`).
    #[serde(rename = "zone")]
    DnsZone,
    /// `/etc/hosts` IP-to-hostname table (`.hosts`).
    Hosts,
    /// `NetFlow` / IPFIX JSON or CSV flow records (`.netflow`).
    Netflow,
    /// Zeek/Bro TSV network connection log (`.zeek`).
    Zeek,
    /// Linux `iptables-save` firewall ruleset (`.iptables`).
    Iptables,
    /// `HAProxy` frontend/backend load-balancer config (`.haproxy`).
    Haproxy,
    /// Nginx server/upstream/location reverse-proxy config (`.nginx`).
    Nginx,
    /// Multi-stage container `Dockerfile` (`.dockerfile`, `Dockerfile`).
    Dockerfile,
    /// Docker Compose multi-service stack YAML (`.compose`, `docker-compose.yml`).
    Compose,
    /// Kubernetes multi-document YAML manifest (`.k8s`, `.k8s.yaml`).
    K8s,
    /// Terraform HCL infrastructure configuration (`.tf`, `.hcl`).
    #[serde(rename = "tf")]
    Terraform,
    /// `OpenAPI` 3.x / Swagger 2.0 REST API specification (`.openapi`).
    OpenApi,
    /// `GraphQL` Schema Definition Language (`.graphql`, `.gql`).
    Graphql,
    /// Protocol Buffers v2/v3 IDL (`.proto`).
    #[serde(rename = "proto")]
    Protobuf,
    /// `GitHub` Actions CI/CD workflow YAML (`.gha`).
    #[serde(rename = "gha")]
    GhActions,
    /// Helm Chart / values YAML (`.helm`, `Chart.yaml`, `values.yaml`).
    Helm,
    /// Open Financial Exchange bank & credit card statement (`.ofx`, `.qfx`).
    Ofx,
    /// Quicken Interchange Format statement (`.qif`).
    Qif,
    /// SWIFT MT940 structured bank statement (`.mt940`, `.sta`).
    Mt940,
    /// ISO 20022 `camt.053` Bank-to-Customer Statement XML (`.camt053`, `.camt`).
    Camt053,
    /// ISO 20022 `pain.001` SEPA Credit Transfer Initiation XML (`.pain001`, `.sepa`).
    Pain001,
    /// NACHA / ACH US fixed-width payment batch (`.ach`, `.nacha`).
    #[serde(rename = "ach")]
    Nacha,
    /// Beancount plain-text double-entry accounting ledger (`.beancount`).
    Beancount,
    /// Ledger / hledger plain-text double-entry journal (`.ledger`, `.journal`).
    Ledger,
    /// XBRL / iXBRL financial reporting filing XML (`.xbrl`).
    Xbrl,
    /// `BibTeX` / `BibLaTeX` bibliography database (`.bib`, `.bibtex`).
    #[serde(rename = "bib")]
    Bibtex,
    /// Research Information Systems tagged citation format (`.ris`).
    Ris,
    /// Citation Style Language JSON bibliography (`.csljson`, `.csl.json`).
    #[serde(rename = "csljson")]
    CslJson,
    /// `EndNote` Refer tagged bibliography or `EndNote` XML (`.enw`).
    #[serde(rename = "enw")]
    Endnote,
    /// `LaTeX` scholarly manuscript source (`.tex`, `.ltx`).
    #[serde(rename = "tex")]
    Latex,
    /// Emacs Org-mode structured document and outline (`.org`).
    #[serde(rename = "org")]
    OrgMode,
    /// W3C RDF Turtle linked-data graph (`.ttl`, `.nt`).
    #[serde(rename = "ttl")]
    Turtle,
    /// W3C JSON-LD linked-data graph (`.jsonld`).
    #[serde(rename = "jsonld")]
    JsonLd,
    /// W3C `GraphML` XML citation and knowledge graph (`.graphml`).
    Graphml,
    /// `llama.cpp` GGUF v2/v3 binary model weights & metadata (`.gguf`).
    Gguf,
    /// Hugging Face `Safetensors` binary tensor container (`.safetensors`).
    Safetensors,
    /// Open Neural Network Exchange binary protobuf model graph (`.onnx`).
    Onnx,
    /// `NumPy` v1/v2 binary N-dimensional array (`.npy`).
    Npy,
    /// Hugging Face `tokenizers` JSON vocabulary & merge rules (`.hftok`, `.tokenizer.json`).
    #[serde(rename = "hftok")]
    HfTokenizer,
    /// Conversational SFT / DPO training dataset JSONL (`OpenAI`, `ShareGPT`, `Alpaca`, `.chatjsonl`, `.sft.jsonl`).
    #[serde(rename = "chatjsonl")]
    ChatJsonl,
    /// Hugging Face Model Card with YAML frontmatter & Markdown documentation (`.modelcard`, `.modelcard.md`).
    #[serde(rename = "modelcard")]
    ModelCard,
    /// ML benchmark evaluation report JSON (`.mleval`, `.eval.json`).
    #[serde(rename = "mleval")]
    MlEval,
    /// Hugging Face PEFT / `LoRA` adapter configuration JSON (`.peft`, `.lora`, `adapter_config.json`).
    #[serde(rename = "peft")]
    PeftConfig,
    /// Digital Imaging and Communications in Medicine Part-10 binary file (`.dcm`, `.dicom`).
    Dicom,
    /// HL7 v2.x pipe-delimited clinical message (`.hl7`).
    Hl7,
    /// HL7 FHIR R4 JSON resource or bundle (`.fhirjson`, `.fhir.json`).
    #[serde(rename = "fhirjson")]
    FhirJson,
    /// HL7 FHIR R4 bulk line-delimited NDJSON resources (`.fhirndjson`, `.fhir.ndjson`).
    #[serde(rename = "fhirndjson")]
    FhirNdjson,
    /// HL7 C-CDA Clinical Document Architecture XML (`.cda`, `.ccda`).
    Cda,
    /// European Data Format / EDF+ physiological waveform recording (`.edf`).
    Edf,
    /// NIfTI-1 binary 3D/4D neuroimaging volume (`.nii`).
    Nifti,
    /// `PhysioNet` / MIT-BIH WFDB ECG & biosignal record header (`.hea`).
    Wfdb,
    /// ASTM E1394 / CLSI LIS2-A2 clinical laboratory analyzer message (`.astm`, `.lis`).
    Astm,
    /// `MagicaVoxel` 3D voxel model (`.vox`).
    Vox,
    /// `BioVision` Hierarchy skeletal motion capture (`.bvh`).
    Bvh,
    /// Tiled Editor XML tilemap (`.tmx`).
    Tmx,
    /// Level Designer Toolkit JSON level (`.ldtk`).
    Ldtk,
    /// Aseprite binary sprite animation (`.aseprite`).
    Aseprite,
    /// `AngelCode` bitmap font atlas (`.fnt`, `.bmfont`).
    Bmfont,
    /// Spine / libGDX sprite texture atlas (`.atlas`).
    Atlas,
    /// Wavefront PBR material library (`.mtl`).
    Mtl,
    /// Yarn Spinner interactive dialogue script (`.yarn`).
    Yarn,
    /// Vector CAN Bus Signal Database (`.dbc`).
    Dbc,
    /// Vector CAN ASCII Trace Log (`.canasc`, `.can.asc`).
    #[serde(rename = "canasc")]
    CanAsc,
    /// Linux `SocketCAN` `candump -L` log (`.candump`).
    Candump,
    /// Foxglove / ROS 2 MCAP binary recording container (`.mcap`).
    Mcap,
    /// ROS Unified Robot Description Format XML (`.urdf`).
    Urdf,
    /// Gazebo Simulation Description Format world/model XML (`.world`, `.sdf.xml`).
    #[serde(rename = "gsdf")]
    GazeboSdf,
    /// NMEA-0183 GNSS/IMU telemetry sentences (`.nmea`).
    Nmea,
    /// `InfluxDB` Line Protocol `IoT` time-series (`.lp`).
    #[serde(rename = "influxlp")]
    InfluxLp,
    /// `QGroundControl` / `ArduPilot` `MAVLink` mission waypoints (`.waypoints`).
    Waypoints,
}

impl Format {
    /// Returns a slice of all 280 core media formats supported by `export2-core`.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Png, Self::Jpeg, Self::Webp, Self::Gif, Self::Apng, Self::Bmp, Self::Qoi,
            Self::Ppm, Self::Hdr, Self::Exr, Self::Pcx, Self::Fits, Self::Dds, Self::Ktx2,
            Self::Ico, Self::Icns, Self::Tiff, Self::Tga, Self::Pdf, Self::Eps, Self::Svg,
            Self::Smil, Self::Tsx, Self::VectorDrawable, Self::SwiftUi, Self::Html, Self::Tres,
            Self::Ascii, Self::Ansi, Self::Gcode, Self::Psd, Self::Tokens, Self::Css, Self::Ase,
            Self::Gpl, Self::Aco, Self::Cube, Self::Lottie, Self::DotLottie, Self::Glb, Self::Gltf,
            Self::Obj, Self::Stl, Self::Ply, Self::Off, Self::Xyz, Self::Pcd, Self::Usdz,
            Self::Fbx, Self::Dae, Self::X3d, Self::Wrl, Self::Mjcf, Self::Scad, Self::Ttf,
            Self::Otf, Self::Wav, Self::Aiff, Self::Au, Self::Caf, Self::Flac, Self::Midi,
            Self::M4a, Self::Ff, Self::Pgm, Self::Pbm, Self::Xbm, Self::Xpm, Self::Sgi, Self::Ras,
            Self::Cur, Self::Heic, Self::Jp2, Self::Woff, Self::Vue, Self::Svelte, Self::Hpgl,
            Self::Ps, Self::Plist, Self::Xcassets, Self::Geojson, Self::Glsl, Self::DataUri,
            Self::Mp3, Self::Ogg, Self::Opus, Self::Mp4, Self::Mov, Self::Mkv, Self::Webm,
            Self::Avi, Self::M4v, Self::ThreeGp, Self::Flv, Self::Ts, Self::Ogv, Self::Y4m,
            Self::Mjpeg, Self::M3u8, Self::Srt, Self::Vtt, Self::Ass, Self::Ssa, Self::Sbv,
            Self::Sub, Self::Lrc, Self::Ttml, Self::Scc, Self::SubJson, Self::Avif, Self::Jxl,
            Self::Dng, Self::Cr2, Self::Nef, Self::Arw, Self::Markdown, Self::Docx, Self::Pptx,
            Self::Epub, Self::Rtf, Self::Csv, Self::Tsv, Self::Xlsx, Self::JsonData, Self::Jsonl,
            Self::Yaml, Self::Toml, Self::XmlData, Self::Sql, Self::Xcstrings, Self::AppleStrings,
            Self::AndroidXml, Self::Arb, Self::Po, Self::Xliff, Self::Properties, Self::Ini,
            Self::Dotenv, Self::Ics, Self::Vcf, Self::GeojsonSeq, Self::Kml, Self::Kmz, Self::Gpx,
            Self::Topojson, Self::Wkt, Self::Polyline, Self::Shp, Self::Fasta, Self::Fastq,
            Self::Genbank, Self::Gff3, Self::Bed, Self::BioVcf, Self::Pdb, Self::Mmcif, Self::Sdf,
            Self::Dxf, Self::Gerber, Self::Excellon, Self::KicadPcb, Self::Step, Self::Iges,
            Self::Dst, Self::MusicXml, Self::Mxl, Self::Abc, Self::LilyPond, Self::ChordPro,
            Self::Rtttl, Self::Mml, Self::MidCsv, Self::Zip, Self::Tar, Self::TarGz, Self::Gzip,
            Self::Cpio, Self::Ar, Self::Deb, Self::Whl, Self::Jar, Self::Eml, Self::Mbox,
            Self::Har, Self::Warc, Self::Rss, Self::Atom, Self::JsonFeed, Self::Opml, Self::Mhtml,
            Self::Syslog, Self::Cef, Self::Leef, Self::Clf, Self::Logfmt, Self::Otlp,
            Self::ChromeTrace, Self::Folded, Self::Prom,
            Self::Pem, Self::Der, Self::Csr, Self::Jwk, Self::Jwks, Self::Jwt,
            Self::SshKey, Self::Pgp, Self::Sbom,
            Self::Pcap, Self::Pcapng, Self::DnsZone, Self::Hosts, Self::Netflow,
            Self::Zeek, Self::Iptables, Self::Haproxy, Self::Nginx,
            Self::Dockerfile, Self::Compose, Self::K8s, Self::Terraform, Self::OpenApi,
            Self::Graphql, Self::Protobuf, Self::GhActions, Self::Helm,
            Self::Ofx, Self::Qif, Self::Mt940, Self::Camt053, Self::Pain001,
            Self::Nacha, Self::Beancount, Self::Ledger, Self::Xbrl,
            Self::Bibtex, Self::Ris, Self::CslJson, Self::Endnote, Self::Latex,
            Self::OrgMode, Self::Turtle, Self::JsonLd, Self::Graphml,
            Self::Gguf, Self::Safetensors, Self::Onnx, Self::Npy, Self::HfTokenizer,
            Self::ChatJsonl, Self::ModelCard, Self::MlEval, Self::PeftConfig,
            Self::Dicom, Self::Hl7, Self::FhirJson, Self::FhirNdjson, Self::Cda,
            Self::Edf, Self::Nifti, Self::Wfdb, Self::Astm,
            Self::Vox, Self::Bvh, Self::Tmx, Self::Ldtk, Self::Aseprite,
            Self::Bmfont, Self::Atlas, Self::Mtl, Self::Yarn,
            Self::Dbc, Self::CanAsc, Self::Candump, Self::Mcap, Self::Urdf,
            Self::GazeboSdf, Self::Nmea, Self::InfluxLp, Self::Waypoints,
        ]
    }
}

const RASTER_EXPORT_TARGETS: &[Format] = &[
    Format::Png,
    Format::Webp,
    Format::Avif,
    Format::Jxl,
    Format::Jpeg,
    Format::Dng,
    Format::Heic,
    Format::Jp2,
    Format::Gif,
    Format::Apng,
    Format::Bmp,
    Format::Qoi,
    Format::Ppm,
    Format::Ff,
    Format::Pgm,
    Format::Pbm,
    Format::Xbm,
    Format::Xpm,
    Format::Sgi,
    Format::Ras,
    Format::Hdr,
    Format::Exr,
    Format::Pcx,
    Format::Fits,
    Format::Dds,
    Format::Ktx2,
    Format::Tiff,
    Format::Tga,
    Format::Ico,
    Format::Cur,
    Format::Icns,
    Format::Pdf,
    Format::Eps,
    Format::Ps,
    Format::Svg,
    Format::Smil,
    Format::Html,
    Format::Ascii,
    Format::Ansi,
    Format::Gcode,
    Format::Cube,
    Format::Ase,
    Format::Gpl,
    Format::Aco,
    Format::Tokens,
    Format::Css,
    Format::Plist,
    Format::Xcassets,
    Format::Glsl,
    Format::DataUri,
];

const VECTOR_EXPORT_TARGETS: &[Format] = &[
    Format::Svg,
    Format::Smil,
    Format::Tsx,
    Format::Vue,
    Format::Svelte,
    Format::VectorDrawable,
    Format::SwiftUi,
    Format::Gcode,
    Format::Hpgl,
    Format::Geojson,
    Format::Html,
    Format::Png,
    Format::Webp,
    Format::Avif,
    Format::Jxl,
    Format::Jpeg,
    Format::Heic,
    Format::Qoi,
    Format::Tiff,
    Format::Ico,
    Format::Cur,
    Format::Icns,
    Format::Pdf,
    Format::Eps,
    Format::Ps,
    Format::Ascii,
    Format::Ansi,
    Format::Ase,
    Format::Gpl,
    Format::Tokens,
    Format::Css,
    Format::Plist,
    Format::Xcassets,
    Format::Glsl,
    Format::DataUri,
];

const MODEL3D_EXPORT_TARGETS: &[Format] = &[
    Format::Glb,
    Format::Gltf,
    Format::Usdz,
    Format::Obj,
    Format::Stl,
    Format::Ply,
    Format::Off,
    Format::Xyz,
    Format::Pcd,
    Format::Fbx,
    Format::Dae,
    Format::X3d,
    Format::Wrl,
    Format::Mjcf,
    Format::Scad,
    Format::Gcode,
    Format::Hpgl,
    Format::Geojson,
    Format::Png,
    Format::Webp,
    Format::Html,
    Format::Ascii,
    Format::Ansi,
    Format::Pdf,
    Format::Tokens,
    Format::Plist,
    Format::Glsl,
    Format::DataUri,
];

#[cfg(feature = "native")]
const AUDIO_EXPORT_TARGETS: &[Format] = &[
    Format::Wav,
    Format::Aiff,
    Format::Au,
    Format::Caf,
    Format::Flac,
    Format::M4a,
    Format::Mp3,
    Format::Ogg,
    Format::Opus,
    Format::Midi,
    Format::Svg,
    Format::Png,
    Format::Webp,
    Format::Lottie,
    Format::DotLottie,
    Format::Tsx,
    Format::Vue,
    Format::Svelte,
    Format::Html,
    Format::Ascii,
    Format::Ansi,
    Format::Plist,
    Format::DataUri,
];

#[cfg(not(feature = "native"))]
const AUDIO_EXPORT_TARGETS: &[Format] = &[
    Format::Wav,
    Format::Aiff,
    Format::Au,
    Format::Caf,
    Format::Flac,
    Format::M4a,
    Format::Midi,
    Format::Svg,
    Format::Png,
    Format::Webp,
    Format::Lottie,
    Format::DotLottie,
    Format::Tsx,
    Format::Vue,
    Format::Svelte,
    Format::Html,
    Format::Ascii,
    Format::Ansi,
    Format::Plist,
    Format::DataUri,
];

#[cfg(feature = "native")]
const VIDEO_EXPORT_TARGETS: &[Format] = &[
    Format::Mp4,
    Format::Mov,
    Format::Mkv,
    Format::Webm,
    Format::Avi,
    Format::M4v,
    Format::ThreeGp,
    Format::Flv,
    Format::Ts,
    Format::Ogv,
    Format::Y4m,
    Format::Mjpeg,
    Format::M3u8,
    Format::Gif,
    Format::Apng,
    Format::Webp,
    Format::Png,
    Format::Jpeg,
    Format::Wav,
    Format::Mp3,
    Format::Opus,
    Format::M4a,
    Format::Flac,
    Format::Html,
    Format::Ascii,
    Format::Ansi,
    Format::Plist,
    Format::DataUri,
];

#[cfg(not(feature = "native"))]
const VIDEO_EXPORT_TARGETS: &[Format] = &[
    Format::Mp4,
    Format::Mov,
    Format::Avi,
    Format::M4v,
    Format::ThreeGp,
    Format::Y4m,
    Format::Mjpeg,
    Format::M3u8,
    Format::Gif,
    Format::Apng,
    Format::Webp,
    Format::Png,
    Format::Jpeg,
    Format::Html,
    Format::Ascii,
    Format::Ansi,
    Format::Plist,
    Format::DataUri,
];

const SUBTITLE_EXPORT_TARGETS: &[Format] = &[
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
    Format::Plist,
    Format::DataUri,
];

const PALETTE_EXPORT_TARGETS: &[Format] = &[
    Format::Ase,
    Format::Gpl,
    Format::Aco,
    Format::Cube,
    Format::Tokens,
    Format::Css,
    Format::Plist,
    Format::Xcassets,
    Format::Glsl,
    Format::Svg,
    Format::Png,
    Format::Html,
    Format::DataUri,
];

const DOCUMENT_EXPORT_TARGETS: &[Format] = &[
    Format::Pdf,
    Format::Markdown,
    Format::Html,
    Format::Docx,
    Format::Pptx,
    Format::Epub,
    Format::Rtf,
    Format::Svg,
    Format::Png,
    Format::Webp,
    Format::Jpeg,
    Format::Ascii,
    Format::Plist,
    Format::DataUri,
];

const DATA_EXPORT_TARGETS: &[Format] = &[
    Format::Csv,
    Format::Tsv,
    Format::Xlsx,
    Format::JsonData,
    Format::Jsonl,
    Format::Yaml,
    Format::Toml,
    Format::XmlData,
    Format::Sql,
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
    Format::Markdown,
    Format::Html,
    Format::Pdf,
    Format::Svg,
    Format::Png,
    Format::Webp,
    Format::Jpeg,
    Format::Ascii,
    Format::Plist,
    Format::DataUri,
];

const LOCALIZATION_EXPORT_TARGETS: &[Format] = &[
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
    Format::Webp,
    Format::Jpeg,
    Format::Ascii,
    Format::Plist,
    Format::DataUri,
];

const GEO_EXPORT_TARGETS: &[Format] = &[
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
    Format::Webp,
    Format::Jpeg,
    Format::Html,
    Format::Markdown,
    Format::Pdf,
    Format::Csv,
    Format::Tsv,
    Format::Xlsx,
    Format::JsonData,
    Format::Jsonl,
    Format::Yaml,
    Format::Toml,
    Format::XmlData,
    Format::Sql,
    Format::Ascii,
    Format::Plist,
    Format::DataUri,
];

const BIO_SEQ_EXPORT_TARGETS: &[Format] = &[
    Format::Fasta,
    Format::Fastq,
    Format::Genbank,
    Format::Gff3,
    Format::Bed,
    Format::BioVcf,
    Format::Svg,
    Format::Png,
    Format::Webp,
    Format::Jpeg,
    Format::Html,
    Format::Markdown,
    Format::Pdf,
    Format::Csv,
    Format::Tsv,
    Format::Xlsx,
    Format::JsonData,
    Format::Jsonl,
    Format::Yaml,
    Format::Toml,
    Format::XmlData,
    Format::Sql,
    Format::Ascii,
    Format::Plist,
    Format::DataUri,
];

const BIO_MOL_EXPORT_TARGETS: &[Format] = &[
    Format::Pdb,
    Format::Mmcif,
    Format::Sdf,
    Format::Fasta,
    Format::Obj,
    Format::Stl,
    Format::Ply,
    Format::Xyz,
    Format::Svg,
    Format::Png,
    Format::Webp,
    Format::Jpeg,
    Format::Html,
    Format::Markdown,
    Format::Pdf,
    Format::Csv,
    Format::Tsv,
    Format::Xlsx,
    Format::JsonData,
    Format::Jsonl,
    Format::Yaml,
    Format::Toml,
    Format::XmlData,
    Format::Sql,
    Format::Ascii,
    Format::Plist,
    Format::DataUri,
];

const CAD_EXPORT_TARGETS: &[Format] = &[
    Format::Dxf,
    Format::Gcode,
    Format::Hpgl,
    Format::Gerber,
    Format::Excellon,
    Format::KicadPcb,
    Format::Step,
    Format::Iges,
    Format::Dst,
    Format::Svg,
    Format::Png,
    Format::Webp,
    Format::Jpeg,
    Format::Pdf,
    Format::Html,
    Format::Obj,
    Format::Stl,
    Format::Ply,
    Format::Glb,
    Format::JsonData,
    Format::Csv,
    Format::Markdown,
    Format::Ascii,
    Format::Plist,
    Format::DataUri,
];

#[cfg(feature = "native")]
const MUSIC_EXPORT_TARGETS: &[Format] = &[
    Format::Midi,
    Format::MusicXml,
    Format::Mxl,
    Format::Abc,
    Format::LilyPond,
    Format::ChordPro,
    Format::Rtttl,
    Format::Mml,
    Format::MidCsv,
    Format::Wav,
    Format::Flac,
    Format::Aiff,
    Format::Au,
    Format::Caf,
    Format::M4a,
    Format::Mp3,
    Format::Ogg,
    Format::Opus,
    Format::Svg,
    Format::Png,
    Format::Webp,
    Format::Jpeg,
    Format::Pdf,
    Format::Html,
    Format::Lottie,
    Format::DotLottie,
    Format::Tsx,
    Format::Vue,
    Format::Svelte,
    Format::Lrc,
    Format::Srt,
    Format::Vtt,
    Format::Csv,
    Format::Tsv,
    Format::JsonData,
    Format::Jsonl,
    Format::Markdown,
    Format::Ascii,
    Format::Ansi,
    Format::Plist,
    Format::DataUri,
];

#[cfg(not(feature = "native"))]
const MUSIC_EXPORT_TARGETS: &[Format] = &[
    Format::Midi,
    Format::MusicXml,
    Format::Mxl,
    Format::Abc,
    Format::LilyPond,
    Format::ChordPro,
    Format::Rtttl,
    Format::Mml,
    Format::MidCsv,
    Format::Wav,
    Format::Flac,
    Format::Aiff,
    Format::Au,
    Format::Caf,
    Format::M4a,
    Format::Svg,
    Format::Png,
    Format::Webp,
    Format::Jpeg,
    Format::Pdf,
    Format::Html,
    Format::Lottie,
    Format::DotLottie,
    Format::Tsx,
    Format::Vue,
    Format::Svelte,
    Format::Lrc,
    Format::Srt,
    Format::Vtt,
    Format::Csv,
    Format::Tsv,
    Format::JsonData,
    Format::Jsonl,
    Format::Markdown,
    Format::Ascii,
    Format::Ansi,
    Format::Plist,
    Format::DataUri,
];

const ARCHIVE_EXPORT_TARGETS: &[Format] = &[
    Format::Zip,
    Format::Tar,
    Format::TarGz,
    Format::Gzip,
    Format::Cpio,
    Format::Ar,
    Format::Deb,
    Format::Whl,
    Format::Jar,
    Format::JsonData,
    Format::Csv,
    Format::Markdown,
    Format::Html,
    Format::Svg,
    Format::Png,
];

const WEB_EXPORT_TARGETS: &[Format] = &[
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
];

const LOG_EXPORT_TARGETS: &[Format] = &[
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
];

const SECURITY_EXPORT_TARGETS: &[Format] = &[
    Format::Pem,
    Format::Der,
    Format::Csr,
    Format::Jwk,
    Format::Jwks,
    Format::Jwt,
    Format::SshKey,
    Format::Pgp,
    Format::Sbom,
    Format::JsonData,
    Format::Csv,
    Format::Markdown,
    Format::Html,
    Format::Svg,
    Format::Png,
];

const NETWORK_EXPORT_TARGETS: &[Format] = &[
    Format::Pcap,
    Format::Pcapng,
    Format::DnsZone,
    Format::Hosts,
    Format::Netflow,
    Format::Zeek,
    Format::Iptables,
    Format::Haproxy,
    Format::Nginx,
    Format::JsonData,
    Format::Csv,
    Format::Markdown,
    Format::Html,
    Format::Svg,
    Format::Png,
];

const DEVOPS_EXPORT_TARGETS: &[Format] = &[
    Format::Dockerfile,
    Format::Compose,
    Format::K8s,
    Format::Terraform,
    Format::OpenApi,
    Format::Graphql,
    Format::Protobuf,
    Format::GhActions,
    Format::Helm,
    Format::JsonData,
    Format::Csv,
    Format::Markdown,
    Format::Html,
    Format::Svg,
    Format::Png,
];

const FINANCE_EXPORT_TARGETS: &[Format] = &[
    Format::Ofx,
    Format::Qif,
    Format::Mt940,
    Format::Camt053,
    Format::Pain001,
    Format::Nacha,
    Format::Beancount,
    Format::Ledger,
    Format::Xbrl,
    Format::JsonData,
    Format::Csv,
    Format::Xlsx,
    Format::Markdown,
    Format::Html,
    Format::Svg,
    Format::Png,
];

const ACADEMIC_EXPORT_TARGETS: &[Format] = &[
    Format::Bibtex,
    Format::Ris,
    Format::CslJson,
    Format::Endnote,
    Format::Latex,
    Format::OrgMode,
    Format::Turtle,
    Format::JsonLd,
    Format::Graphml,
    Format::JsonData,
    Format::Csv,
    Format::Markdown,
    Format::Html,
    Format::Svg,
    Format::Png,
];

const ML_EXPORT_TARGETS: &[Format] = &[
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
];

const MED_EXPORT_TARGETS: &[Format] = &[
    Format::Dicom,
    Format::Hl7,
    Format::FhirJson,
    Format::FhirNdjson,
    Format::Cda,
    Format::Edf,
    Format::Nifti,
    Format::Wfdb,
    Format::Astm,
    Format::JsonData,
    Format::Csv,
    Format::Markdown,
    Format::Html,
    Format::Svg,
    Format::Png,
];

const GAME_EXPORT_TARGETS: &[Format] = &[
    Format::Vox,
    Format::Bvh,
    Format::Tmx,
    Format::Ldtk,
    Format::Aseprite,
    Format::Bmfont,
    Format::Atlas,
    Format::Mtl,
    Format::Yarn,
    Format::JsonData,
    Format::Csv,
    Format::Markdown,
    Format::Html,
    Format::Svg,
    Format::Png,
];

const TELEMETRY_EXPORT_TARGETS: &[Format] = &[
    Format::Dbc,
    Format::CanAsc,
    Format::Candump,
    Format::Mcap,
    Format::Urdf,
    Format::GazeboSdf,
    Format::Nmea,
    Format::InfluxLp,
    Format::Waypoints,
    Format::JsonData,
    Format::Csv,
    Format::Markdown,
    Format::Html,
    Format::Svg,
    Format::Png,
];

impl Format {
    /// Returns the canonical lowercase file extension for this format.
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "maps all 109 core formats to extensions")]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Gif => "gif",
            Self::Apng => "apng",
            Self::Bmp => "bmp",
            Self::Qoi => "qoi",
            Self::Ppm => "ppm",
            Self::Hdr => "hdr",
            Self::Exr => "exr",
            Self::Pcx => "pcx",
            Self::Fits => "fits",
            Self::Dds => "dds",
            Self::Ktx2 => "ktx2",
            Self::Ico => "ico",
            Self::Icns => "icns",
            Self::Tiff => "tiff",
            Self::Tga => "tga",
            Self::Pdf => "pdf",
            Self::Eps => "eps",
            Self::Svg => "svg",
            Self::Smil => "smil.svg",
            Self::Tsx => "tsx",
            Self::VectorDrawable | Self::XmlData => "xml",
            Self::SwiftUi => "swift",
            Self::Html => "html",
            Self::Tres => "tres",
            Self::Ascii => "txt",
            Self::Ansi => "ans",
            Self::Gcode => "gcode",
            Self::Psd => "psd",
            Self::Tokens => "tokens.json",
            Self::Css => "css",
            Self::Ase => "ase",
            Self::Gpl => "gpl",
            Self::Aco => "aco",
            Self::Cube => "cube",
            Self::Lottie | Self::JsonData => "json",
            Self::DotLottie => "lottie",
            Self::Glb => "glb",
            Self::Gltf => "gltf",
            Self::Obj => "obj",
            Self::Stl => "stl",
            Self::Ply => "ply",
            Self::Off => "off",
            Self::Xyz => "xyz",
            Self::Pcd => "pcd",
            Self::Usdz => "usdz",
            Self::Fbx => "fbx",
            Self::Dae => "dae",
            Self::X3d => "x3d",
            Self::Wrl => "wrl",
            Self::Mjcf => "mjcf",
            Self::Scad => "scad",
            Self::Ttf => "ttf",
            Self::Otf => "otf",
            Self::Wav => "wav",
            Self::Aiff => "aiff",
            Self::Au => "au",
            Self::Caf => "caf",
            Self::Flac => "flac",
            Self::Midi => "mid",
            Self::M4a => "m4a",
            Self::Ff => "ff",
            Self::Pgm => "pgm",
            Self::Pbm => "pbm",
            Self::Xbm => "xbm",
            Self::Xpm => "xpm",
            Self::Sgi => "sgi",
            Self::Ras => "ras",
            Self::Cur => "cur",
            Self::Heic => "heic",
            Self::Jp2 => "jp2",
            Self::Woff => "woff",
            Self::Vue => "vue",
            Self::Svelte => "svelte",
            Self::Hpgl => "hpgl",
            Self::Ps => "ps",
            Self::Plist => "plist",
            Self::Xcassets => "xcassets.json",
            Self::Geojson => "geojson",
            Self::Glsl => "glsl",
            Self::DataUri => "uri.txt",
            Self::Mp3 => "mp3",
            Self::Ogg => "ogg",
            Self::Opus => "opus",
            Self::Mp4 => "mp4",
            Self::Mov => "mov",
            Self::Mkv => "mkv",
            Self::Webm => "webm",
            Self::Avi => "avi",
            Self::M4v => "m4v",
            Self::ThreeGp => "3gp",
            Self::Flv => "flv",
            Self::Ts => "ts",
            Self::Ogv => "ogv",
            Self::Y4m => "y4m",
            Self::Mjpeg => "mjpeg",
            Self::M3u8 => "m3u8",
            Self::Srt => "srt",
            Self::Vtt => "vtt",
            Self::Ass => "ass",
            Self::Ssa => "ssa",
            Self::Sbv => "sbv",
            Self::Sub => "sub",
            Self::Lrc => "lrc",
            Self::Ttml => "ttml",
            Self::Scc => "scc",
            Self::SubJson => "sub.json",
            Self::Avif => "avif",
            Self::Jxl => "jxl",
            Self::Dng => "dng",
            Self::Cr2 => "cr2",
            Self::Nef => "nef",
            Self::Arw => "arw",
            Self::Markdown => "md",
            Self::Docx => "docx",
            Self::Pptx => "pptx",
            Self::Epub => "epub",
            Self::Rtf => "rtf",
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::Xlsx => "xlsx",
            Self::Jsonl => "jsonl",
            Self::Yaml => "yaml",
            Self::Toml => "toml",
            Self::Sql => "sql",
            Self::Xcstrings => "xcstrings",
            Self::AppleStrings => "strings",
            Self::AndroidXml => "android.xml",
            Self::Arb => "arb",
            Self::Po => "po",
            Self::Xliff => "xliff",
            Self::Properties => "properties",
            Self::Ini => "ini",
            Self::Dotenv => "env",
            Self::Ics => "ics",
            Self::Vcf => "vcf",
            Self::GeojsonSeq => "geojsonl",
            Self::Kml => "kml",
            Self::Kmz => "kmz",
            Self::Gpx => "gpx",
            Self::Topojson => "topojson",
            Self::Wkt => "wkt",
            Self::Polyline => "polyline",
            Self::Shp => "shp",
            Self::Fasta => "fasta",
            Self::Fastq => "fastq",
            Self::Genbank => "gbk",
            Self::Gff3 => "gff3",
            Self::Bed => "bed",
            Self::BioVcf => "bio.vcf",
            Self::Pdb => "pdb",
            Self::Mmcif => "cif",
            Self::Sdf => "sdf",
            Self::Dxf => "dxf",
            Self::Gerber => "gbr",
            Self::Excellon => "drl",
            Self::KicadPcb => "kicad_pcb",
            Self::Step => "step",
            Self::Iges => "iges",
            Self::Dst => "dst",
            Self::MusicXml => "musicxml",
            Self::Mxl => "mxl",
            Self::Abc => "abc",
            Self::LilyPond => "ly",
            Self::ChordPro => "cho",
            Self::Rtttl => "rtttl",
            Self::Mml => "mml",
            Self::MidCsv => "midcsv",
            Self::Zip => "zip",
            Self::Tar => "tar",
            Self::TarGz => "tar.gz",
            Self::Gzip => "gz",
            Self::Cpio => "cpio",
            Self::Ar => "ar",
            Self::Deb => "deb",
            Self::Whl => "whl",
            Self::Jar => "jar",
            Self::Eml => "eml",
            Self::Mbox => "mbox",
            Self::Har => "har",
            Self::Warc => "warc",
            Self::Rss => "rss",
            Self::Atom => "atom",
            Self::JsonFeed => "jsonfeed",
            Self::Opml => "opml",
            Self::Mhtml => "mhtml",
            Self::Syslog => "syslog",
            Self::Cef => "cef",
            Self::Leef => "leef",
            Self::Clf => "clf",
            Self::Logfmt => "logfmt",
            Self::Otlp => "otlp",
            Self::ChromeTrace => "ctrace",
            Self::Folded => "folded",
            Self::Prom => "prom",
            Self::Pem => "pem",
            Self::Der => "der",
            Self::Csr => "csr",
            Self::Jwk => "jwk",
            Self::Jwks => "jwks",
            Self::Jwt => "jwt",
            Self::SshKey => "sshkey",
            Self::Pgp => "pgp",
            Self::Sbom => "sbom",
            Self::Pcap => "pcap",
            Self::Pcapng => "pcapng",
            Self::DnsZone => "zone",
            Self::Hosts => "hosts",
            Self::Netflow => "netflow",
            Self::Zeek => "zeek",
            Self::Iptables => "iptables",
            Self::Haproxy => "haproxy",
            Self::Nginx => "nginx",
            Self::Dockerfile => "dockerfile",
            Self::Compose => "compose",
            Self::K8s => "k8s",
            Self::Terraform => "tf",
            Self::OpenApi => "openapi",
            Self::Graphql => "graphql",
            Self::Protobuf => "proto",
            Self::GhActions => "gha",
            Self::Helm => "helm",
            Self::Ofx => "ofx",
            Self::Qif => "qif",
            Self::Mt940 => "mt940",
            Self::Camt053 => "camt053",
            Self::Pain001 => "pain001",
            Self::Nacha => "ach",
            Self::Beancount => "beancount",
            Self::Ledger => "ledger",
            Self::Xbrl => "xbrl",
            Self::Bibtex => "bib",
            Self::Ris => "ris",
            Self::CslJson => "csljson",
            Self::Endnote => "enw",
            Self::Latex => "tex",
            Self::OrgMode => "org",
            Self::Turtle => "ttl",
            Self::JsonLd => "jsonld",
            Self::Graphml => "graphml",
            Self::Gguf => "gguf",
            Self::Safetensors => "safetensors",
            Self::Onnx => "onnx",
            Self::Npy => "npy",
            Self::HfTokenizer => "hftok",
            Self::ChatJsonl => "chatjsonl",
            Self::ModelCard => "modelcard",
            Self::MlEval => "mleval",
            Self::PeftConfig => "peft",
            Self::Dicom => "dcm",
            Self::Hl7 => "hl7",
            Self::FhirJson => "fhirjson",
            Self::FhirNdjson => "fhirndjson",
            Self::Cda => "cda",
            Self::Edf => "edf",
            Self::Nifti => "nii",
            Self::Wfdb => "hea",
            Self::Astm => "astm",
            Self::Vox => "vox",
            Self::Bvh => "bvh",
            Self::Tmx => "tmx",
            Self::Ldtk => "ldtk",
            Self::Aseprite => "aseprite",
            Self::Bmfont => "fnt",
            Self::Atlas => "atlas",
            Self::Mtl => "mtl",
            Self::Yarn => "yarn",
            Self::Dbc => "dbc",
            Self::CanAsc => "canasc",
            Self::Candump => "candump",
            Self::Mcap => "mcap",
            Self::Urdf => "urdf",
            Self::GazeboSdf => "world",
            Self::Nmea => "nmea",
            Self::InfluxLp => "lp",
            Self::Waypoints => "waypoints",
        }
    }

    /// Returns the media category for this format.
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "maps all 109 core formats to media kinds")]
    pub const fn kind(self) -> MediaKind {
        match self {
            Self::Png
            | Self::Jpeg
            | Self::Webp
            | Self::Gif
            | Self::Apng
            | Self::Bmp
            | Self::Qoi
            | Self::Ppm
            | Self::Hdr
            | Self::Exr
            | Self::Pcx
            | Self::Fits
            | Self::Dds
            | Self::Ktx2
            | Self::Ico
            | Self::Cur
            | Self::Icns
            | Self::Tiff
            | Self::Tga
            | Self::Ff
            | Self::Pgm
            | Self::Pbm
            | Self::Xbm
            | Self::Xpm
            | Self::Sgi
            | Self::Ras
            | Self::Heic
            | Self::Jp2
            | Self::Avif
            | Self::Jxl
            | Self::Dng
            | Self::Cr2
            | Self::Nef
            | Self::Arw => MediaKind::Raster,
            Self::Psd
            | Self::Tokens
            | Self::Css
            | Self::Html
            | Self::Tres
            | Self::Plist
            | Self::Xcassets
            | Self::Glsl
            | Self::DataUri => MediaKind::Design,
            Self::Svg
            | Self::Eps
            | Self::Ps
            | Self::Tsx
            | Self::Vue
            | Self::Svelte
            | Self::VectorDrawable
            | Self::SwiftUi
            | Self::Ascii
            | Self::Ansi => MediaKind::Vector,
            Self::Lottie | Self::DotLottie | Self::Smil => MediaKind::Animation,
            Self::Glb
            | Self::Gltf
            | Self::Obj
            | Self::Stl
            | Self::Ply
            | Self::Off
            | Self::Xyz
            | Self::Pcd
            | Self::Usdz
            | Self::Fbx
            | Self::Dae
            | Self::X3d
            | Self::Wrl
            | Self::Mjcf
            | Self::Scad => MediaKind::Model3d,
            Self::Ttf | Self::Otf | Self::Woff => MediaKind::Font,
            Self::Wav
            | Self::Aiff
            | Self::Au
            | Self::Caf
            | Self::Flac
            | Self::M4a
            | Self::Mp3
            | Self::Ogg
            | Self::Opus => MediaKind::Audio,
            Self::Ase | Self::Gpl | Self::Aco | Self::Cube => MediaKind::Palette,
            Self::Mp4
            | Self::Mov
            | Self::Mkv
            | Self::Webm
            | Self::Avi
            | Self::M4v
            | Self::ThreeGp
            | Self::Flv
            | Self::Ts
            | Self::Ogv
            | Self::Y4m
            | Self::Mjpeg
            | Self::M3u8 => MediaKind::Video,
            Self::Srt
            | Self::Vtt
            | Self::Ass
            | Self::Ssa
            | Self::Sbv
            | Self::Sub
            | Self::Lrc
            | Self::Ttml
            | Self::Scc
            | Self::SubJson => MediaKind::Subtitle,
            Self::Pdf | Self::Markdown | Self::Docx | Self::Pptx | Self::Epub | Self::Rtf => {
                MediaKind::Document
            }
            Self::Csv
            | Self::Tsv
            | Self::Xlsx
            | Self::JsonData
            | Self::Jsonl
            | Self::Yaml
            | Self::Toml
            | Self::XmlData
            | Self::Sql => MediaKind::Data,
            Self::Xcstrings
            | Self::AppleStrings
            | Self::AndroidXml
            | Self::Arb
            | Self::Po
            | Self::Xliff
            | Self::Properties
            | Self::Ini
            | Self::Dotenv
            | Self::Ics
            | Self::Vcf => MediaKind::Localization,
            Self::Geojson
            | Self::GeojsonSeq
            | Self::Kml
            | Self::Kmz
            | Self::Gpx
            | Self::Topojson
            | Self::Wkt
            | Self::Polyline
            | Self::Shp => MediaKind::Geo,
            Self::Fasta
            | Self::Fastq
            | Self::Genbank
            | Self::Gff3
            | Self::Bed
            | Self::BioVcf
            | Self::Pdb
            | Self::Mmcif
            | Self::Sdf => MediaKind::Bio,
            Self::Dxf
            | Self::Gcode
            | Self::Hpgl
            | Self::Gerber
            | Self::Excellon
            | Self::KicadPcb
            | Self::Step
            | Self::Iges
            | Self::Dst => MediaKind::Cad,
            Self::Midi
            | Self::MusicXml
            | Self::Mxl
            | Self::Abc
            | Self::LilyPond
            | Self::ChordPro
            | Self::Rtttl
            | Self::Mml
            | Self::MidCsv => MediaKind::Music,
            Self::Zip
            | Self::Tar
            | Self::TarGz
            | Self::Gzip
            | Self::Cpio
            | Self::Ar
            | Self::Deb
            | Self::Whl
            | Self::Jar => MediaKind::Archive,
            Self::Eml
            | Self::Mbox
            | Self::Har
            | Self::Warc
            | Self::Rss
            | Self::Atom
            | Self::JsonFeed
            | Self::Opml
            | Self::Mhtml => MediaKind::Web,
            Self::Syslog
            | Self::Cef
            | Self::Leef
            | Self::Clf
            | Self::Logfmt
            | Self::Otlp
            | Self::ChromeTrace
            | Self::Folded
            | Self::Prom => MediaKind::Log,
            Self::Pem
            | Self::Der
            | Self::Csr
            | Self::Jwk
            | Self::Jwks
            | Self::Jwt
            | Self::SshKey
            | Self::Pgp
            | Self::Sbom => MediaKind::Security,
            Self::Pcap
            | Self::Pcapng
            | Self::DnsZone
            | Self::Hosts
            | Self::Netflow
            | Self::Zeek
            | Self::Iptables
            | Self::Haproxy
            | Self::Nginx => MediaKind::Network,
            Self::Dockerfile
            | Self::Compose
            | Self::K8s
            | Self::Terraform
            | Self::OpenApi
            | Self::Graphql
            | Self::Protobuf
            | Self::GhActions
            | Self::Helm => MediaKind::Devops,
            Self::Ofx
            | Self::Qif
            | Self::Mt940
            | Self::Camt053
            | Self::Pain001
            | Self::Nacha
            | Self::Beancount
            | Self::Ledger
            | Self::Xbrl => MediaKind::Finance,
            Self::Bibtex
            | Self::Ris
            | Self::CslJson
            | Self::Endnote
            | Self::Latex
            | Self::OrgMode
            | Self::Turtle
            | Self::JsonLd
            | Self::Graphml => MediaKind::Academic,
            Self::Gguf
            | Self::Safetensors
            | Self::Onnx
            | Self::Npy
            | Self::HfTokenizer
            | Self::ChatJsonl
            | Self::ModelCard
            | Self::MlEval
            | Self::PeftConfig => MediaKind::Ml,
            Self::Dicom
            | Self::Hl7
            | Self::FhirJson
            | Self::FhirNdjson
            | Self::Cda
            | Self::Edf
            | Self::Nifti
            | Self::Wfdb
            | Self::Astm => MediaKind::Med,
            Self::Vox
            | Self::Bvh
            | Self::Tmx
            | Self::Ldtk
            | Self::Aseprite
            | Self::Bmfont
            | Self::Atlas
            | Self::Mtl
            | Self::Yarn => MediaKind::Game,
            Self::Dbc
            | Self::CanAsc
            | Self::Candump
            | Self::Mcap
            | Self::Urdf
            | Self::GazeboSdf
            | Self::Nmea
            | Self::InfluxLp
            | Self::Waypoints => MediaKind::Telemetry,
        }
    }

    /// Returns `true` when this format is a flat raster or GPU texture image.
    #[must_use]
    pub const fn is_raster(self) -> bool {
        matches!(self.kind(), MediaKind::Raster)
    }

    /// Returns `true` when this format is an audio waveform format.
    #[must_use]
    pub const fn is_audio(self) -> bool {
        matches!(self.kind(), MediaKind::Audio)
    }

    /// Returns `true` when this format is a digital video container or stream.
    #[must_use]
    pub const fn is_video(self) -> bool {
        matches!(self.kind(), MediaKind::Video)
    }

    /// Returns `true` when this format is a subtitle or timed-text format.
    #[must_use]
    pub const fn is_subtitle(self) -> bool {
        matches!(self.kind(), MediaKind::Subtitle)
    }

    /// Returns `true` when this format is a document, deck, or e-book format.
    #[must_use]
    pub const fn is_document(self) -> bool {
        matches!(self.kind(), MediaKind::Document)
    }

    /// Returns `true` when this format is a spreadsheet, tabular, or structured data format.
    #[must_use]
    pub const fn is_data(self) -> bool {
        matches!(self.kind(), MediaKind::Data)
    }

    /// Returns `true` when this format is a localization, app config, calendar, or contact format.
    #[must_use]
    pub const fn is_localization(self) -> bool {
        matches!(self.kind(), MediaKind::Localization)
    }

    /// Returns `true` when this format is a geospatial, GIS, GPS track, or cartographic format.
    #[must_use]
    pub const fn is_geo(self) -> bool {
        matches!(self.kind(), MediaKind::Geo)
    }

    /// Returns `true` when this format is a scientific, bioinformatics, genomics, or molecular structure format.
    #[must_use]
    pub const fn is_bio(self) -> bool {
        matches!(self.kind(), MediaKind::Bio)
    }

    /// Returns `true` when this format is a 3D molecular coordinate format (`PDB`, `mmCIF`, `SDF/MOL`).
    #[must_use]
    pub const fn is_bio_molecule(self) -> bool {
        matches!(self, Self::Pdb | Self::Mmcif | Self::Sdf)
    }

    /// Returns `true` when this format is a 2D CAD, PCB, CNC/laser toolpath, or CAM format.
    #[must_use]
    pub const fn is_cad(self) -> bool {
        matches!(self.kind(), MediaKind::Cad)
    }

    /// Returns `true` when this format is a symbolic music, MIDI, sheet notation, lead sheet, or chiptune format.
    #[must_use]
    pub const fn is_music(self) -> bool {
        matches!(self.kind(), MediaKind::Music)
    }

    /// Returns `true` when this format is an archive, tarball, or software package container.
    #[must_use]
    pub const fn is_archive(self) -> bool {
        matches!(self.kind(), MediaKind::Archive)
    }

    /// Returns `true` when this format is an email, syndication feed, outline, or web capture container.
    #[must_use]
    pub const fn is_web(self) -> bool {
        matches!(self.kind(), MediaKind::Web)
    }

    /// Returns `true` when this format is a log, telemetry, trace, flamegraph, or metric format.
    #[must_use]
    pub const fn is_log(self) -> bool {
        matches!(self.kind(), MediaKind::Log)
    }

    /// Returns `true` when this format is a security, PKI, key, token, or SBOM format.
    #[must_use]
    pub const fn is_security(self) -> bool {
        matches!(self.kind(), MediaKind::Security)
    }

    /// Returns `true` when this format is a networking, packet capture, DNS, or proxy config format.
    #[must_use]
    pub const fn is_network(self) -> bool {
        matches!(self.kind(), MediaKind::Network)
    }

    /// Returns `true` when this format is a `DevOps`, `IaC`, container, CI, or API schema format.
    #[must_use]
    pub const fn is_devops(self) -> bool {
        matches!(self.kind(), MediaKind::Devops)
    }

    /// Returns `true` when this format is a finance, accounting, banking, or filing format.
    #[must_use]
    pub const fn is_finance(self) -> bool {
        matches!(self.kind(), MediaKind::Finance)
    }

    /// Returns `true` when this format is an academic citation, manuscript, or knowledge-graph format.
    #[must_use]
    pub const fn is_academic(self) -> bool {
        matches!(self.kind(), MediaKind::Academic)
    }

    /// Returns `true` when this format is an AI/ML model weight, tokenizer, dataset, eval, or adapter format.
    #[must_use]
    pub const fn is_ml(self) -> bool {
        matches!(self.kind(), MediaKind::Ml)
    }

    /// Returns `true` when this format is a healthcare, clinical, biosignal, or medical imaging format.
    #[must_use]
    pub const fn is_med(self) -> bool {
        matches!(self.kind(), MediaKind::Med)
    }

    /// Returns `true` when this format is a game dev, voxel, mocap, level, sprite, atlas, material, or dialogue format.
    #[must_use]
    pub const fn is_game(self) -> bool {
        matches!(self.kind(), MediaKind::Game)
    }

    /// Returns `true` when this format is an automotive, robotics, CAN, ROS, GNSS, or `IoT` telemetry format.
    #[must_use]
    pub const fn is_telemetry(self) -> bool {
        matches!(self.kind(), MediaKind::Telemetry)
    }

    /// Returns MIME type used for data-URI previews and browser rendering.
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "maps all 109 core formats to MIME types")]
    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Gif => "image/gif",
            Self::Apng => "image/apng",
            Self::Bmp => "image/bmp",
            Self::Qoi => "image/qoi",
            Self::Ppm => "image/x-portable-pixmap",
            Self::Hdr => "image/vnd.radiance",
            Self::Exr => "image/x-exr",
            Self::Pcx => "image/vnd.zbrush.pcx",
            Self::Fits => "image/fits",
            Self::Dds => "image/vnd-ms.dds",
            Self::Ktx2 => "image/ktx2",
            Self::Ico => "image/x-icon",
            Self::Icns => "image/icns",
            Self::Tiff => "image/tiff",
            Self::Tga => "image/x-tga",
            Self::Pdf => "application/pdf",
            Self::Eps | Self::Ps => "application/postscript",
            Self::Svg | Self::Smil => "image/svg+xml",
            Self::Tsx => "text/tsx",
            Self::VectorDrawable
            | Self::Mjcf
            | Self::Dae
            | Self::X3d
            | Self::XmlData
            | Self::AndroidXml
            | Self::Xliff
            | Self::Ofx
            | Self::Camt053
            | Self::Pain001
            | Self::Xbrl
            | Self::Graphml
            | Self::Cda
            | Self::Tmx
            | Self::Urdf
            | Self::GazeboSdf => "application/xml",
            Self::SwiftUi => "text/x-swift",
            Self::Html => "text/html",
            Self::Psd => "image/vnd.adobe.photoshop",
            Self::Tokens
            | Self::Lottie
            | Self::Xcassets
            | Self::Geojson
            | Self::Topojson
            | Self::SubJson
            | Self::JsonData
            | Self::Xcstrings
            | Self::Arb
            | Self::Otlp
            | Self::ChromeTrace
            | Self::Netflow
            | Self::OpenApi
            | Self::CslJson
            | Self::JsonLd
            | Self::HfTokenizer
            | Self::MlEval
            | Self::PeftConfig
            | Self::FhirJson
            | Self::Ldtk => "application/json",
            Self::Css => "text/css",
            Self::DotLottie | Self::Zip => "application/zip",
            Self::Glb => "model/gltf-binary",
            Self::Gltf => "model/gltf+json",
            Self::Obj
            | Self::Ply
            | Self::Off
            | Self::Xyz
            | Self::Pcd
            | Self::Fbx
            | Self::Wrl
            | Self::Scad
            | Self::Gcode
            | Self::Gpl
            | Self::Cube
            | Self::Tres
            | Self::Ascii
            | Self::Ansi
            | Self::Vue
            | Self::Svelte
            | Self::Hpgl
            | Self::Glsl
            | Self::DataUri
            | Self::Sbv
            | Self::Sub
            | Self::Lrc
            | Self::Scc
            | Self::AppleStrings
            | Self::Po
            | Self::Properties
            | Self::Ini
            | Self::Dotenv
            | Self::Wkt
            | Self::Polyline
            | Self::Fasta
            | Self::Fastq
            | Self::Genbank
            | Self::Gff3
            | Self::Bed
            | Self::BioVcf
            | Self::Excellon
            | Self::KicadPcb
            | Self::Abc
            | Self::LilyPond
            | Self::ChordPro
            | Self::Rtttl
            | Self::Mml
            | Self::Syslog
            | Self::Cef
            | Self::Leef
            | Self::Clf
            | Self::Logfmt
            | Self::Folded
            | Self::SshKey
            | Self::Hosts
            | Self::Iptables
            | Self::Haproxy
            | Self::Nginx
            | Self::Dockerfile
            | Self::Terraform
            | Self::Graphql
            | Self::Protobuf
            | Self::Qif
            | Self::Mt940
            | Self::Nacha
            | Self::Beancount
            | Self::Ledger
            | Self::Bibtex
            | Self::Ris
            | Self::Endnote
            | Self::Latex
            | Self::OrgMode
            | Self::Turtle
            | Self::Hl7
            | Self::Wfdb
            | Self::Astm
            | Self::Bvh
            | Self::Bmfont
            | Self::Atlas
            | Self::Mtl
            | Self::Yarn
            | Self::Dbc
            | Self::CanAsc
            | Self::Candump
            | Self::Nmea
            | Self::InfluxLp
            | Self::Waypoints => "text/plain",
            Self::MusicXml => "application/vnd.recordare.musicxml+xml",
            Self::Mxl => "application/vnd.recordare.musicxml",
            Self::Dxf => "image/vnd.dxf",
            Self::Gerber => "application/vnd.gerber",
            Self::Step => "application/step",
            Self::Iges => "model/iges",
            Self::Pdb => "chemical/x-pdb",
            Self::Mmcif => "chemical/x-mmcif",
            Self::Sdf => "chemical/x-mdl-sdfile",
            Self::Stl => "model/stl",
            Self::Usdz => "model/vnd.usdz+zip",
            Self::Ase
            | Self::Aco
            | Self::Shp
            | Self::Dst
            | Self::Gguf
            | Self::Safetensors
            | Self::Onnx
            | Self::Npy
            | Self::Dicom
            | Self::Edf
            | Self::Nifti
            | Self::Vox
            | Self::Aseprite
            | Self::Mcap => "application/octet-stream",
            Self::Ttf => "font/ttf",
            Self::Otf => "font/otf",
            Self::Woff => "font/woff",
            Self::Wav => "audio/wav",
            Self::Aiff => "audio/aiff",
            Self::Au => "audio/basic",
            Self::Caf => "audio/x-caf",
            Self::Flac => "audio/flac",
            Self::Midi => "audio/midi",
            Self::M4a => "audio/mp4",
            Self::Ff => "image/farbfeld",
            Self::Pgm => "image/x-portable-graymap",
            Self::Pbm => "image/x-portable-bitmap",
            Self::Xbm => "image/x-xbitmap",
            Self::Xpm => "image/x-xpixmap",
            Self::Sgi => "image/x-sgi",
            Self::Ras => "image/x-cmu-raster",
            Self::Cur => "image/x-win-bitmap",
            Self::Heic => "image/heic",
            Self::Jp2 => "image/jp2",
            Self::Plist => "application/x-plist",
            Self::Mp3 => "audio/mpeg",
            Self::Ogg => "audio/ogg",
            Self::Opus => "audio/opus",
            Self::Mp4 => "video/mp4",
            Self::Mov => "video/quicktime",
            Self::Mkv => "video/x-matroska",
            Self::Webm => "video/webm",
            Self::Avi => "video/x-msvideo",
            Self::M4v => "video/x-m4v",
            Self::ThreeGp => "video/3gpp",
            Self::Flv => "video/x-flv",
            Self::Ts => "video/mp2t",
            Self::Ogv => "video/ogg",
            Self::Y4m => "video/x-yuv4mpeg",
            Self::Mjpeg => "video/x-motion-jpeg",
            Self::M3u8 => "application/vnd.apple.mpegurl",
            Self::Srt => "application/x-subrip",
            Self::Vtt => "text/vtt",
            Self::Ass | Self::Ssa => "text/x-ssa",
            Self::Ttml => "application/ttml+xml",
            Self::Avif => "image/avif",
            Self::Jxl => "image/jxl",
            Self::Dng => "image/x-adobe-dng",
            Self::Cr2 => "image/x-canon-cr2",
            Self::Nef => "image/x-nikon-nef",
            Self::Arw => "image/x-sony-arw",
            Self::Markdown | Self::ModelCard => "text/markdown",
            Self::Docx => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            Self::Pptx => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            Self::Epub => "application/epub+zip",
            Self::Rtf => "application/rtf",
            Self::Csv | Self::MidCsv => "text/csv",
            Self::Tsv | Self::Zeek => "text/tab-separated-values",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Self::Jsonl | Self::ChatJsonl | Self::FhirNdjson => "application/x-ndjson",
            Self::Yaml
            | Self::Compose
            | Self::K8s
            | Self::GhActions
            | Self::Helm => "application/yaml",
            Self::Toml => "application/toml",
            Self::Sql => "application/sql",
            Self::Ics => "text/calendar",
            Self::Vcf => "text/vcard",
            Self::GeojsonSeq => "application/geo+json-seq",
            Self::Kml => "application/vnd.google-earth.kml+xml",
            Self::Kmz => "application/vnd.google-earth.kmz",
            Self::Gpx => "application/gpx+xml",
            Self::Tar => "application/x-tar",
            Self::TarGz | Self::Gzip => "application/gzip",
            Self::Cpio => "application/x-cpio",
            Self::Ar => "application/x-archive",
            Self::Deb => "application/vnd.debian.binary-package",
            Self::Whl => "application/x-wheel+zip",
            Self::Jar => "application/java-archive",
            Self::Eml => "message/rfc822",
            Self::Mbox => "application/mbox",
            Self::Har => "application/har+json",
            Self::Warc => "application/warc",
            Self::Rss => "application/rss+xml",
            Self::Atom => "application/atom+xml",
            Self::JsonFeed => "application/feed+json",
            Self::Opml => "text/x-opml",
            Self::Mhtml => "multipart/related",
            Self::Prom => "text/plain; version=0.0.4",
            Self::Pem => "application/x-pem-file",
            Self::Der => "application/pkix-cert",
            Self::Csr => "application/pkcs10",
            Self::Jwk => "application/jwk+json",
            Self::Jwks => "application/jwk-set+json",
            Self::Jwt => "application/jwt",
            Self::Pgp => "application/pgp-keys",
            Self::Sbom => "application/vnd.cyclonedx+json",
            Self::Pcap => "application/vnd.tcpdump.pcap",
            Self::Pcapng => "application/x-pcapng",
            Self::DnsZone => "text/dns",
        }
    }

    /// Returns all valid target formats this source format can export to.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "maps all 83 pure-Rust core formats to their valid target slices"
    )]
    pub const fn export_targets(self) -> &'static [Self] {
        match self {
            Self::Png
            | Self::Jpeg
            | Self::Webp
            | Self::Gif
            | Self::Apng
            | Self::Bmp
            | Self::Qoi
            | Self::Ppm
            | Self::Hdr
            | Self::Exr
            | Self::Pcx
            | Self::Fits
            | Self::Dds
            | Self::Ktx2
            | Self::Ico
            | Self::Cur
            | Self::Icns
            | Self::Tiff
            | Self::Tga
            | Self::Ff
            | Self::Pgm
            | Self::Pbm
            | Self::Xbm
            | Self::Xpm
            | Self::Sgi
            | Self::Ras
            | Self::Heic
            | Self::Jp2
            | Self::Avif
            | Self::Jxl
            | Self::Dng
            | Self::Cr2
            | Self::Nef
            | Self::Arw
            | Self::Psd => RASTER_EXPORT_TARGETS,
            Self::Svg | Self::Smil => VECTOR_EXPORT_TARGETS,
            Self::Pdf | Self::Markdown | Self::Docx | Self::Pptx | Self::Epub | Self::Rtf => {
                DOCUMENT_EXPORT_TARGETS
            }
            Self::Eps => &[Self::Eps],
            Self::Ps => &[Self::Ps],
            Self::Tsx => &[Self::Tsx],
            Self::Vue => &[Self::Vue],
            Self::Svelte => &[Self::Svelte],
            Self::VectorDrawable => &[Self::VectorDrawable],
            Self::SwiftUi => &[Self::SwiftUi],
            Self::Html => &[Self::Html],
            Self::Tres => &[Self::Tres],
            Self::Ascii => &[Self::Ascii],
            Self::Ansi => &[Self::Ansi],
            Self::Dxf
            | Self::Gcode
            | Self::Hpgl
            | Self::Gerber
            | Self::Excellon
            | Self::KicadPcb
            | Self::Step
            | Self::Iges
            | Self::Dst => CAD_EXPORT_TARGETS,
            Self::Geojson
            | Self::GeojsonSeq
            | Self::Kml
            | Self::Kmz
            | Self::Gpx
            | Self::Topojson
            | Self::Wkt
            | Self::Polyline
            | Self::Shp => GEO_EXPORT_TARGETS,
            Self::Plist => &[Self::Plist],
            Self::Xcassets => &[Self::Xcassets],
            Self::Glsl => &[Self::Glsl],
            Self::DataUri => &[Self::DataUri],
            Self::Tokens => &[Self::Tokens, Self::Css, Self::Ase, Self::Gpl, Self::Aco],
            Self::Css => &[Self::Css],
            Self::Ase | Self::Gpl | Self::Aco | Self::Cube => PALETTE_EXPORT_TARGETS,
            Self::Lottie | Self::DotLottie => &[
                Self::Lottie,
                Self::DotLottie,
                Self::Smil,
                Self::Png,
                Self::Webp,
                Self::Jpeg,
                Self::Apng,
                Self::Ico,
                Self::Pdf,
                Self::Html,
                Self::Ase,
                Self::Tokens,
                Self::Css,
            ],
            Self::Glb
            | Self::Gltf
            | Self::Ply
            | Self::Off
            | Self::Xyz
            | Self::Pcd
            | Self::Obj
            | Self::Stl => MODEL3D_EXPORT_TARGETS,
            Self::Usdz => &[Self::Usdz],
            Self::Fbx => &[Self::Fbx],
            Self::Dae => &[Self::Dae],
            Self::X3d => &[Self::X3d],
            Self::Wrl => &[Self::Wrl],
            Self::Mjcf => &[Self::Mjcf],
            Self::Scad => &[Self::Scad],
            Self::Ttf | Self::Otf | Self::Woff => &[
                Self::Svg,
                Self::Woff,
                Self::Png,
                Self::Webp,
                Self::Tsx,
                Self::Vue,
                Self::Svelte,
                Self::SwiftUi,
                Self::Gcode,
                Self::Hpgl,
                Self::Html,
                Self::Pdf,
                Self::Obj,
                Self::Stl,
                Self::Usdz,
                Self::Plist,
                Self::DataUri,
            ],
            Self::Wav
            | Self::Aiff
            | Self::Au
            | Self::Caf
            | Self::Flac
            | Self::M4a
            | Self::Mp3
            | Self::Ogg
            | Self::Opus => AUDIO_EXPORT_TARGETS,
            Self::Midi
            | Self::MusicXml
            | Self::Mxl
            | Self::Abc
            | Self::LilyPond
            | Self::ChordPro
            | Self::Rtttl
            | Self::Mml
            | Self::MidCsv => MUSIC_EXPORT_TARGETS,
            Self::Mp4
            | Self::Mov
            | Self::Mkv
            | Self::Webm
            | Self::Avi
            | Self::M4v
            | Self::ThreeGp
            | Self::Flv
            | Self::Ts
            | Self::Ogv
            | Self::Y4m
            | Self::Mjpeg
            | Self::M3u8 => VIDEO_EXPORT_TARGETS,
            Self::Srt
            | Self::Vtt
            | Self::Ass
            | Self::Ssa
            | Self::Sbv
            | Self::Sub
            | Self::Lrc
            | Self::Ttml
            | Self::Scc
            | Self::SubJson => SUBTITLE_EXPORT_TARGETS,
            Self::Csv
            | Self::Tsv
            | Self::Xlsx
            | Self::JsonData
            | Self::Jsonl
            | Self::Yaml
            | Self::Toml
            | Self::XmlData
            | Self::Sql => DATA_EXPORT_TARGETS,
            Self::Xcstrings
            | Self::AppleStrings
            | Self::AndroidXml
            | Self::Arb
            | Self::Po
            | Self::Xliff
            | Self::Properties
            | Self::Ini
            | Self::Dotenv
            | Self::Ics
            | Self::Vcf => LOCALIZATION_EXPORT_TARGETS,
            Self::Fasta
            | Self::Fastq
            | Self::Genbank
            | Self::Gff3
            | Self::Bed
            | Self::BioVcf => BIO_SEQ_EXPORT_TARGETS,
            Self::Pdb | Self::Mmcif | Self::Sdf => BIO_MOL_EXPORT_TARGETS,
            Self::Zip
            | Self::Tar
            | Self::TarGz
            | Self::Gzip
            | Self::Cpio
            | Self::Ar
            | Self::Deb
            | Self::Whl
            | Self::Jar => ARCHIVE_EXPORT_TARGETS,
            Self::Eml
            | Self::Mbox
            | Self::Har
            | Self::Warc
            | Self::Rss
            | Self::Atom
            | Self::JsonFeed
            | Self::Opml
            | Self::Mhtml => WEB_EXPORT_TARGETS,
            Self::Syslog
            | Self::Cef
            | Self::Leef
            | Self::Clf
            | Self::Logfmt
            | Self::Otlp
            | Self::ChromeTrace
            | Self::Folded
            | Self::Prom => LOG_EXPORT_TARGETS,
            Self::Pem
            | Self::Der
            | Self::Csr
            | Self::Jwk
            | Self::Jwks
            | Self::Jwt
            | Self::SshKey
            | Self::Pgp
            | Self::Sbom => SECURITY_EXPORT_TARGETS,
            Self::Pcap
            | Self::Pcapng
            | Self::DnsZone
            | Self::Hosts
            | Self::Netflow
            | Self::Zeek
            | Self::Iptables
            | Self::Haproxy
            | Self::Nginx => NETWORK_EXPORT_TARGETS,
            Self::Dockerfile
            | Self::Compose
            | Self::K8s
            | Self::Terraform
            | Self::OpenApi
            | Self::Graphql
            | Self::Protobuf
            | Self::GhActions
            | Self::Helm => DEVOPS_EXPORT_TARGETS,
            Self::Ofx
            | Self::Qif
            | Self::Mt940
            | Self::Camt053
            | Self::Pain001
            | Self::Nacha
            | Self::Beancount
            | Self::Ledger
            | Self::Xbrl => FINANCE_EXPORT_TARGETS,
            Self::Bibtex
            | Self::Ris
            | Self::CslJson
            | Self::Endnote
            | Self::Latex
            | Self::OrgMode
            | Self::Turtle
            | Self::JsonLd
            | Self::Graphml => ACADEMIC_EXPORT_TARGETS,
            Self::Gguf
            | Self::Safetensors
            | Self::Onnx
            | Self::Npy
            | Self::HfTokenizer
            | Self::ChatJsonl
            | Self::ModelCard
            | Self::MlEval
            | Self::PeftConfig => ML_EXPORT_TARGETS,
            Self::Dicom
            | Self::Hl7
            | Self::FhirJson
            | Self::FhirNdjson
            | Self::Cda
            | Self::Edf
            | Self::Nifti
            | Self::Wfdb
            | Self::Astm => MED_EXPORT_TARGETS,
            Self::Vox
            | Self::Bvh
            | Self::Tmx
            | Self::Ldtk
            | Self::Aseprite
            | Self::Bmfont
            | Self::Atlas
            | Self::Mtl
            | Self::Yarn => GAME_EXPORT_TARGETS,
            Self::Dbc
            | Self::CanAsc
            | Self::Candump
            | Self::Mcap
            | Self::Urdf
            | Self::GazeboSdf
            | Self::Nmea
            | Self::InfluxLp
            | Self::Waypoints => TELEMETRY_EXPORT_TARGETS,
        }
    }

    /// Detects a format from file contents first, falling back to the path extension.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedFormat`] when neither bytes nor filename match a supported format.
    #[expect(clippy::too_many_lines, reason = "dispatches extension and magic-byte detection across all 181 core formats")]
    pub fn detect(path: Option<&Path>, bytes: &[u8]) -> Result<Self> {
        // Motion JPEG streams begin with a standard JPEG SOI (`FFD8FF`), so honour explicit `.mjpeg`/`.mjpg` hints first.
        if let Some(p) = path {
            if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
                let lower_name = fname.to_ascii_lowercase();
                if lower_name == ".env" || lower_name.starts_with(".env.") {
                    return Ok(Self::Dotenv);
                }
                if lower_name == "strings.xml" || lower_name.ends_with(".android.xml") {
                    return Ok(Self::AndroidXml);
                }
                if lower_name == "dockerfile" || lower_name.starts_with("dockerfile.") {
                    return Ok(Self::Dockerfile);
                }
                if lower_name == "docker-compose.yml"
                    || lower_name == "docker-compose.yaml"
                    || lower_name == "compose.yml"
                    || lower_name == "compose.yaml"
                {
                    return Ok(Self::Compose);
                }
                if lower_name == "chart.yaml" || lower_name == "values.yaml" {
                    return Ok(Self::Helm);
                }
                if lower_name.ends_with(".csl.json") {
                    return Ok(Self::CslJson);
                }
                if lower_name == "tokenizer.json" || lower_name.ends_with(".tokenizer.json") {
                    return Ok(Self::HfTokenizer);
                }
                if lower_name.ends_with(".sft.jsonl")
                    || lower_name.ends_with(".chat.jsonl")
                    || lower_name.ends_with(".dpo.jsonl")
                {
                    return Ok(Self::ChatJsonl);
                }
                if lower_name == "modelcard.md" || lower_name.ends_with(".modelcard.md") {
                    return Ok(Self::ModelCard);
                }
                if lower_name.ends_with(".eval.json") {
                    return Ok(Self::MlEval);
                }
                if lower_name == "adapter_config.json" || lower_name.ends_with(".peft.json") {
                    return Ok(Self::PeftConfig);
                }
                if lower_name.ends_with(".fhir.json") {
                    return Ok(Self::FhirJson);
                }
                if lower_name.ends_with(".fhir.ndjson") {
                    return Ok(Self::FhirNdjson);
                }
                if lower_name.ends_with(".can.asc") {
                    return Ok(Self::CanAsc);
                }
                if lower_name.ends_with(".sdf.xml") || lower_name.ends_with(".gazebo.sdf") {
                    return Ok(Self::GazeboSdf);
                }
                if lower_name.ends_with(".tar.gz")
                    || Path::new(&lower_name)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("tgz"))
                {
                    return Ok(Self::TarGz);
                }
            }
            if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                if ext.eq_ignore_ascii_case("mjpeg") || ext.eq_ignore_ascii_case("mjpg") {
                    return Ok(Self::Mjpeg);
                }
                // Text-based localization & config files often start with `# ` comments; honour explicit extensions first.
                match ext.to_ascii_lowercase().as_str() {
                    "xcstrings" => return Ok(Self::Xcstrings),
                    "strings" => return Ok(Self::AppleStrings),
                    "arb" => return Ok(Self::Arb),
                    "po" | "pot" => return Ok(Self::Po),
                    "xliff" | "xlf" => return Ok(Self::Xliff),
                    "properties" => return Ok(Self::Properties),
                    "ini" | "cfg" => return Ok(Self::Ini),
                    "env" => return Ok(Self::Dotenv),
                    "ics" => return Ok(Self::Ics),
                    "vcard" => return Ok(Self::Vcf),
                    "vcf" => {
                        if looks_like_bio_vcf_bytes(bytes) {
                            return Ok(Self::BioVcf);
                        }
                        return Ok(Self::Vcf);
                    }
                    "gvcf" | "biovcf" => return Ok(Self::BioVcf),
                    "fasta" | "fa" | "fna" | "faa" => return Ok(Self::Fasta),
                    "fastq" | "fq" => return Ok(Self::Fastq),
                    "gb" | "gbk" | "genbank" => return Ok(Self::Genbank),
                    "gff" | "gff3" | "gtf" => return Ok(Self::Gff3),
                    "bed" => return Ok(Self::Bed),
                    "pdb" | "ent" => return Ok(Self::Pdb),
                    "cif" | "mmcif" => return Ok(Self::Mmcif),
                    "sdf" => {
                        if looks_like_gazebo_sdf_bytes(bytes) {
                            return Ok(Self::GazeboSdf);
                        }
                        return Ok(Self::Sdf);
                    }
                    "mol" => return Ok(Self::Sdf),
                    "geojson" => return Ok(Self::Geojson),
                    "geojsonl" | "geojsons" => return Ok(Self::GeojsonSeq),
                    "kml" => return Ok(Self::Kml),
                    "kmz" => return Ok(Self::Kmz),
                    "gpx" => return Ok(Self::Gpx),
                    "topojson" => return Ok(Self::Topojson),
                    "wkt" | "ewkt" => return Ok(Self::Wkt),
                    "polyline" | "poly" => return Ok(Self::Polyline),
                    "shp" => return Ok(Self::Shp),
                    "dxf" => return Ok(Self::Dxf),
                    "gcode" | "nc" | "ngc" | "tap" | "cnc" => return Ok(Self::Gcode),
                    "hpgl" | "hpg" | "plt" => return Ok(Self::Hpgl),
                    "gbr" | "gerber" | "gtl" | "gbl" | "gts" | "gbs" | "gto" | "gbo" | "gko"
                    | "gm1" => return Ok(Self::Gerber),
                    "drl" | "xln" | "exc" | "excellon" => return Ok(Self::Excellon),
                    "kicad_pcb" | "kicadpcb" => return Ok(Self::KicadPcb),
                    "step" | "stp" => return Ok(Self::Step),
                    "igs" | "iges" => return Ok(Self::Iges),
                    "dst" => return Ok(Self::Dst),
                    "kar" => return Ok(Self::Midi),
                    "musicxml" => return Ok(Self::MusicXml),
                    "mxl" => return Ok(Self::Mxl),
                    "abc" => return Ok(Self::Abc),
                    "ly" | "lilypond" => return Ok(Self::LilyPond),
                    "cho" | "chopro" | "chordpro" | "crd" => return Ok(Self::ChordPro),
                    "rtttl" | "rtx" => return Ok(Self::Rtttl),
                    "mml" => return Ok(Self::Mml),
                    "midcsv" => return Ok(Self::MidCsv),
                    "zip" => return Ok(Self::Zip),
                    "tar" => return Ok(Self::Tar),
                    "tgz" => return Ok(Self::TarGz),
                    "gz" | "gzip" => {
                        if crate::engines::archive::is_gzip_tar(bytes) {
                            return Ok(Self::TarGz);
                        }
                        return Ok(Self::Gzip);
                    }
                    "cpio" => return Ok(Self::Cpio),
                    "ar" | "a" => return Ok(Self::Ar),
                    "deb" => return Ok(Self::Deb),
                    "whl" => return Ok(Self::Whl),
                    "jar" => return Ok(Self::Jar),
                    "eml" => return Ok(Self::Eml),
                    "mbox" => return Ok(Self::Mbox),
                    "har" => return Ok(Self::Har),
                    "warc" => return Ok(Self::Warc),
                    "rss" => return Ok(Self::Rss),
                    "atom" => return Ok(Self::Atom),
                    "jsonfeed" => return Ok(Self::JsonFeed),
                    "opml" => return Ok(Self::Opml),
                    "mhtml" | "mht" => return Ok(Self::Mhtml),
                    "syslog" => return Ok(Self::Syslog),
                    "cef" => return Ok(Self::Cef),
                    "leef" => return Ok(Self::Leef),
                    "clf" | "accesslog" => return Ok(Self::Clf),
                    "logfmt" => return Ok(Self::Logfmt),
                    "otlp" => return Ok(Self::Otlp),
                    "ctrace" | "trace" => return Ok(Self::ChromeTrace),
                    "folded" => return Ok(Self::Folded),
                    "prom" | "openmetrics" => return Ok(Self::Prom),
                    "pem" | "crt" | "cer" => return Ok(Self::Pem),
                    "der" => return Ok(Self::Der),
                    "csr" => return Ok(Self::Csr),
                    "jwk" => return Ok(Self::Jwk),
                    "jwks" => return Ok(Self::Jwks),
                    "jwt" => return Ok(Self::Jwt),
                    "pub" | "sshkey" => return Ok(Self::SshKey),
                    "asc" => {
                        if looks_like_canasc_bytes(bytes) {
                            return Ok(Self::CanAsc);
                        }
                        return Ok(Self::Pgp);
                    }
                    "pgp" => return Ok(Self::Pgp),
                    "sbom" | "cdx" | "spdx" => return Ok(Self::Sbom),
                    "pcap" => return Ok(Self::Pcap),
                    "pcapng" => return Ok(Self::Pcapng),
                    "zone" => return Ok(Self::DnsZone),
                    "hosts" => return Ok(Self::Hosts),
                    "netflow" => return Ok(Self::Netflow),
                    "zeek" => return Ok(Self::Zeek),
                    "iptables" => return Ok(Self::Iptables),
                    "haproxy" => return Ok(Self::Haproxy),
                    "nginx" => return Ok(Self::Nginx),
                    "dockerfile" => return Ok(Self::Dockerfile),
                    "compose" => return Ok(Self::Compose),
                    "k8s" => return Ok(Self::K8s),
                    "tf" | "hcl" => return Ok(Self::Terraform),
                    "openapi" | "swagger" => return Ok(Self::OpenApi),
                    "graphql" | "gql" => return Ok(Self::Graphql),
                    "proto" => return Ok(Self::Protobuf),
                    "gha" => return Ok(Self::GhActions),
                    "helm" => return Ok(Self::Helm),
                    "ofx" | "qfx" => return Ok(Self::Ofx),
                    "qif" => return Ok(Self::Qif),
                    "mt940" | "sta" => return Ok(Self::Mt940),
                    "camt053" | "camt" => return Ok(Self::Camt053),
                    "pain001" | "sepa" => return Ok(Self::Pain001),
                    "ach" | "nacha" => return Ok(Self::Nacha),
                    "beancount" => return Ok(Self::Beancount),
                    "ledger" | "journal" => return Ok(Self::Ledger),
                    "xbrl" => return Ok(Self::Xbrl),
                    "bib" | "bibtex" => return Ok(Self::Bibtex),
                    "ris" => return Ok(Self::Ris),
                    "csljson" => return Ok(Self::CslJson),
                    "enw" | "enxml" => return Ok(Self::Endnote),
                    "tex" | "ltx" => return Ok(Self::Latex),
                    "org" => return Ok(Self::OrgMode),
                    "ttl" | "nt" => return Ok(Self::Turtle),
                    "jsonld" => return Ok(Self::JsonLd),
                    "graphml" => return Ok(Self::Graphml),
                    "gguf" => return Ok(Self::Gguf),
                    "safetensors" => return Ok(Self::Safetensors),
                    "onnx" => return Ok(Self::Onnx),
                    "npy" => return Ok(Self::Npy),
                    "hftok" => return Ok(Self::HfTokenizer),
                    "chatjsonl" => return Ok(Self::ChatJsonl),
                    "modelcard" => return Ok(Self::ModelCard),
                    "mleval" => return Ok(Self::MlEval),
                    "peft" | "lora" => return Ok(Self::PeftConfig),
                    "dcm" | "dicom" => return Ok(Self::Dicom),
                    "hl7" => return Ok(Self::Hl7),
                    "fhirjson" | "fhir" => return Ok(Self::FhirJson),
                    "fhirndjson" => return Ok(Self::FhirNdjson),
                    "cda" | "ccda" => return Ok(Self::Cda),
                    "edf" => return Ok(Self::Edf),
                    "nii" | "nifti" => return Ok(Self::Nifti),
                    "hea" | "wfdb" => return Ok(Self::Wfdb),
                    "astm" | "lis" => return Ok(Self::Astm),
                    "vox" => return Ok(Self::Vox),
                    "bvh" => return Ok(Self::Bvh),
                    "tmx" => return Ok(Self::Tmx),
                    "ldtk" => return Ok(Self::Ldtk),
                    "aseprite" => return Ok(Self::Aseprite),
                    "fnt" | "bmfont" => return Ok(Self::Bmfont),
                    "atlas" => return Ok(Self::Atlas),
                    "mtl" => return Ok(Self::Mtl),
                    "yarn" => return Ok(Self::Yarn),
                    "dbc" => return Ok(Self::Dbc),
                    "canasc" => return Ok(Self::CanAsc),
                    "candump" => return Ok(Self::Candump),
                    "mcap" => return Ok(Self::Mcap),
                    "urdf" => return Ok(Self::Urdf),
                    "world" | "gsdf" => return Ok(Self::GazeboSdf),
                    "nmea" => return Ok(Self::Nmea),
                    "lp" | "influxlp" => return Ok(Self::InfluxLp),
                    "waypoints" => return Ok(Self::Waypoints),
                    _ => {}
                }
            }
        }
        if let Some(detected) = Self::sniff_bytes(bytes) {
            return Ok(detected);
        }
        if let Some(p) = path
            && let Some(ext) = p.extension().and_then(|e| e.to_str())
            && let Ok(fmt) = ext.parse::<Self>()
        {
            return Ok(fmt);
        }
        let hint = path.map_or_else(
            || format!("{} bytes", bytes.len()),
            |p| p.display().to_string(),
        );
        Err(Error::UnsupportedFormat { detail: hint })
    }

    /// Detects format purely from leading magic bytes or structural markers.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "single sequential magic-byte table covering all 59 pure-Rust formats"
    )]
    pub fn sniff_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() >= 16 && bytes.starts_with(b"\x89MCAP0\r\n") {
            return Some(Self::Mcap);
        }
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            if png_has_actl_chunk(bytes) {
                return Some(Self::Apng);
            }
            return Some(Self::Png);
        }
        if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            return Some(Self::Jpeg);
        }
        if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            return Some(Self::Webp);
        }
        if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
            return Some(Self::Wav);
        }
        if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"AVI " {
            return Some(Self::Avi);
        }
        if bytes.len() >= 12 && &bytes[0..4] == b"FORM" && &bytes[8..12] == b"AIFF" {
            return Some(Self::Aiff);
        }
        if bytes.len() >= 24 && bytes.starts_with(b".snd") {
            return Some(Self::Au);
        }
        if bytes.len() >= 12 && bytes.starts_with(b"caff") {
            return Some(Self::Caf);
        }
        if bytes.len() >= 42 && bytes.starts_with(b"fLaC") {
            return Some(Self::Flac);
        }
        if bytes.len() >= 14 && bytes.starts_with(b"MThd") {
            return Some(Self::Midi);
        }
        if bytes.len() >= 24
            && matches!(
                &bytes[0..4],
                [0xd4, 0xc3, 0xb2, 0xa1]
                    | [0x4d, 0x3c, 0xb2, 0xa1]
                    | [0xa1, 0xb2, 0xc3, 0xd4]
                    | [0xa1, 0xb2, 0x3c, 0x4d]
            )
        {
            return Some(Self::Pcap);
        }
        if bytes.len() >= 28
            && bytes[0..4] == [0x0a, 0x0d, 0x0d, 0x0a]
            && matches!(
                bytes.get(8..12),
                Some([0x4d, 0x3c, 0x2b, 0x1a] | [0x1a, 0x2b, 0x3c, 0x4d])
            )
        {
            return Some(Self::Pcapng);
        }
        if bytes.len() >= 10 && bytes.starts_with(b"YUV4MPEG2 ") {
            return Some(Self::Y4m);
        }
        if bytes.len() >= 9 && bytes.starts_with(b"FLV\x01") {
            return Some(Self::Flv);
        }
        // EBML / Matroska / WebM container
        if bytes.len() >= 16 && bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
            let head = &bytes[..bytes.len().min(64)];
            if head.windows(4).any(|w| w == b"webm") {
                return Some(Self::Webm);
            }
            return Some(Self::Mkv);
        }
        // Ogg container (Theora video, Opus audio, Vorbis audio)
        if bytes.len() >= 28 && bytes.starts_with(b"OggS") {
            let head = &bytes[..bytes.len().min(128)];
            if head.windows(7).any(|w| w == b"\x80theora") || head.windows(7).any(|w| w == b"fishead") {
                return Some(Self::Ogv);
            }
            if head.windows(8).any(|w| w == b"OpusHead") {
                return Some(Self::Opus);
            }
            return Some(Self::Ogg);
        }
        // MPEG Transport Stream (188-byte packets starting with 0x47 sync byte)
        if bytes.len() >= 564 && bytes[0] == 0x47 && bytes[188] == 0x47 && bytes[376] == 0x47 {
            return Some(Self::Ts);
        }
        // MP3 (ID3v2 header or verified MPEG-1 Layer III frame sync + second sync frame)
        if bytes.len() >= 10 && bytes.starts_with(b"ID3") && bytes[3] <= 4 && bytes[4] == 0 {
            return Some(Self::Mp3);
        }
        if looks_like_raw_mp3(bytes) {
            return Some(Self::Mp3);
        }
        if bytes.len() >= 16 && bytes.starts_with(b"farbfeld") {
            return Some(Self::Ff);
        }
        if bytes.len() >= 44 && bytes.starts_with(b"wOFF") {
            return Some(Self::Woff);
        }
        if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
            let brand = &bytes[8..12];
            if matches!(brand, b"avif" | b"avis") {
                return Some(Self::Avif);
            }
            if matches!(brand, b"heic" | b"heix" | b"mif1" | b"msf1" | b"hevc") {
                return Some(Self::Heic);
            }
            if matches!(brand, b"M4A " | b"M4B ") {
                return Some(Self::M4a);
            }
            if matches!(brand, b"qt  ") {
                return Some(Self::Mov);
            }
            if matches!(brand, b"M4V " | b"M4VP") {
                return Some(Self::M4v);
            }
            if brand.starts_with(b"3gp") || brand.starts_with(b"3g2") {
                return Some(Self::ThreeGp);
            }
            if matches!(
                brand,
                b"isom" | b"iso2" | b"iso5" | b"iso6" | b"mp41" | b"mp42" | b"avc1" | b"av01"
                    | b"dash" | b"f4v " | b"MSNV"
            ) {
                return Some(Self::Mp4);
            }
        }
        // Classic QuickTime MOV without leading ftyp atom
        if bytes.len() >= 16 && matches!(&bytes[4..8], b"wide" | b"moov") {
            let box_size = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
            if box_size >= 8 && box_size <= bytes.len() {
                return Some(Self::Mov);
            }
        }
        if bytes.len() >= 12
            && bytes.starts_with(&[
                0x00, 0x00, 0x00, 0x0C, 0x4A, 0x58, 0x4C, 0x20, 0x0D, 0x0A, 0x87, 0x0A,
            ])
        {
            return Some(Self::Jxl);
        }
        if bytes.len() >= 12 && bytes[0] == 0xFF && bytes[1] == 0x0A {
            return Some(Self::Jxl);
        }
        if bytes.len() >= 12
            && bytes.starts_with(&[
                0x00, 0x00, 0x00, 0x0C, 0x6A, 0x50, 0x20, 0x20, 0x0D, 0x0A, 0x87, 0x0A,
            ])
        {
            return Some(Self::Jp2);
        }
        if bytes.len() >= 32
            && u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) == 0x59A6_6A95
        {
            return Some(Self::Ras);
        }
        if bytes.len() >= 512 && u16::from_be_bytes([bytes[0], bytes[1]]) == 474 && bytes[2] <= 1 {
            return Some(Self::Sgi);
        }
        if bytes.len() >= 22 && bytes.starts_with(&[0x00, 0x00, 0x02, 0x00]) {
            let count = u16::from_le_bytes([bytes[4], bytes[5]]);
            if (1..=64).contains(&count) {
                return Some(Self::Cur);
            }
        }
        if bytes.starts_with(b"P5\n") || bytes.starts_with(b"P5 ") || bytes.starts_with(b"P2\n") {
            return Some(Self::Pgm);
        }
        if bytes.starts_with(b"P4\n") || bytes.starts_with(b"P4 ") || bytes.starts_with(b"P1\n") {
            return Some(Self::Pbm);
        }
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            return Some(Self::Gif);
        }
        if bytes.len() >= 54 && bytes.starts_with(b"BM") {
            let file_size = u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize;
            if file_size >= 54 && file_size <= bytes.len().saturating_add(16) {
                return Some(Self::Bmp);
            }
        }
        if bytes.len() >= 14 && bytes.starts_with(b"qoif") {
            return Some(Self::Qoi);
        }
        if bytes.starts_with(b"#?RADIANCE") || bytes.starts_with(b"#?RGBE") {
            return Some(Self::Hdr);
        }
        if bytes.len() >= 16 && bytes.starts_with(&[0x76, 0x2F, 0x31, 0x01]) {
            return Some(Self::Exr);
        }
        if bytes.len() >= 128 && bytes[0] == 0x0A && bytes[1] <= 5 && bytes[2] == 1 && bytes[3] == 8
        {
            return Some(Self::Pcx);
        }
        if bytes.len() >= 2880 && bytes.starts_with(b"SIMPLE  =") {
            return Some(Self::Fits);
        }
        if bytes.len() >= 128 && bytes.starts_with(b"DDS ") {
            return Some(Self::Dds);
        }
        if bytes.len() >= 80
            && bytes.starts_with(&[
                0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
            ])
        {
            return Some(Self::Ktx2);
        }
        if bytes.starts_with(b"P6\n") || bytes.starts_with(b"P6 ") || bytes.starts_with(b"P7\n") {
            return Some(Self::Ppm);
        }
        if bytes.len() >= 12 && bytes.starts_with(b"ASEF") {
            return Some(Self::Ase);
        }
        if bytes.len() >= 22 && bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
            let count = u16::from_le_bytes([bytes[4], bytes[5]]);
            if (1..=64).contains(&count) {
                return Some(Self::Ico);
            }
        }
        if bytes.len() >= 16 && bytes.starts_with(b"icns") {
            return Some(Self::Icns);
        }
        if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
            if let Some(raw_fmt) = crate::engines::photo::sniff_tiff_raw_variant(bytes) {
                return Some(raw_fmt);
            }
            return Some(Self::Tiff);
        }
        if bytes.starts_with(b"%PDF-") {
            return Some(Self::Pdf);
        }
        if bytes.starts_with(b"%!PS-Adobe-") {
            let head = &bytes[..bytes.len().min(64)];
            if head.windows(5).any(|w| w == b"EPSF-") {
                return Some(Self::Eps);
            }
            return Some(Self::Ps);
        }
        if bytes.len() >= 26 && &bytes[bytes.len() - 18..] == b"TRUEVISION-XFILE.\0" {
            return Some(Self::Tga);
        }
        if bytes.starts_with(b"8BPS") {
            return Some(Self::Psd);
        }
        if bytes.starts_with(b"glTF") {
            return Some(Self::Glb);
        }
        if bytes.len() >= 24 && bytes.starts_with(b"GGUF") {
            let ver = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
            if (2..=3).contains(&ver) {
                return Some(Self::Gguf);
            }
        }
        if bytes.len() >= 10 && bytes.starts_with(b"\x93NUMPY") {
            return Some(Self::Npy);
        }
        if bytes.len() >= 136 && &bytes[128..132] == b"DICM" {
            return Some(Self::Dicom);
        }
        if bytes.len() >= 20 && &bytes[0..4] == b"VOX " {
            return Some(Self::Vox);
        }
        if bytes.len() >= 128 && u16::from_le_bytes([bytes[4], bytes[5]]) == 0xA5E0 {
            return Some(Self::Aseprite);
        }
        if bytes.len() >= 16 && &bytes[0..8] == b"\x89MCAP0\r\n" {
            return Some(Self::Mcap);
        }
        if bytes.len() >= 348 && (&bytes[344..348] == b"n+1\0" || &bytes[344..348] == b"ni1\0") {
            let little_sz = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            let big_sz = i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            if little_sz == 348 || big_sz == 348 {
                return Some(Self::Nifti);
            }
        }
        if bytes.len() >= 512 && &bytes[0..8] == b"0       " && bytes[252..256].iter().any(u8::is_ascii_digit) {
            return Some(Self::Edf);
        }
        if bytes.len() >= 16 {
            let hdr_len = u64::from_le_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ]);
            if (2..=16_777_216).contains(&hdr_len)
                && 8usize.saturating_add(hdr_len as usize) <= bytes.len()
                && bytes[8] == b'{'
            {
                let scan_end = 8 + (hdr_len as usize).min(4096);
                let hdr = &bytes[8..scan_end];
                if hdr.windows(12).any(|w| w == b"data_offsets")
                    || hdr.windows(12).any(|w| w == b"__metadata__")
                {
                    return Some(Self::Safetensors);
                }
            }
        }
        // SFNT OpenType / TrueType font headers (12-byte offset table)
        if bytes.len() >= 12 {
            let sfnt = &bytes[0..4];
            if sfnt == b"OTTO" {
                return Some(Self::Otf);
            }
            if sfnt == [0x00, 0x01, 0x00, 0x00] || sfnt == b"true" {
                let num_tables = u16::from_be_bytes([bytes[4], bytes[5]]);
                if (1..=64).contains(&num_tables) && bytes.len() >= 12 + usize::from(num_tables) * 16
                {
                    return Some(Self::Ttf);
                }
            }
        }
        // ESRI Shapefile binary header: 4-byte BE magic 9994 (0x0000270A) + LE version 1000
        if bytes.len() >= 100
            && bytes[0..4] == [0x00, 0x00, 0x27, 0x0A]
            && i32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]) == 1000
        {
            return Some(Self::Shp);
        }
        // ZIP container sniffing (.xlsx / .docx / .pptx / .epub / .kmz / .usdz / .lottie)
        if bytes.starts_with(b"PK\x03\x04") {
            let entries = read_zip_entries(bytes);
            if entries.iter().any(|(n, _)| {
                Path::new(n)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("kml"))
            }) {
                return Some(Self::Kmz);
            }
            if entries.iter().any(|(n, _)| n == "xl/workbook.xml") {
                return Some(Self::Xlsx);
            }
            if entries.iter().any(|(n, data)| {
                n == "mimetype" && data.starts_with(b"application/epub+zip")
            }) || (entries.iter().any(|(n, _)| n == "META-INF/container.xml")
                && entries.iter().any(|(n, _)| {
                    std::path::Path::new(n)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("opf"))
                }))
            {
                return Some(Self::Epub);
            }
            if entries.iter().any(|(n, _)| {
                Path::new(n)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("musicxml"))
            }) || (entries.iter().any(|(n, _)| n == "META-INF/container.xml")
                && !entries.iter().any(|(n, _)| {
                    Path::new(n)
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("opf"))
                })
                && entries.iter().any(|(n, data)| {
                    n == "META-INF/container.xml"
                        && (data.windows(8).any(|w| w == b"musicxml")
                            || data.windows(10).any(|w| w == b".xml\" full"))
                        || data.windows(15).any(|w| w == b"<score-partwise")
                }))
            {
                return Some(Self::Mxl);
            }
            if entries.iter().any(|(n, _)| n == "word/document.xml") {
                return Some(Self::Docx);
            }
            if entries.iter().any(|(n, _)| n == "ppt/presentation.xml") {
                return Some(Self::Pptx);
            }
            if entries.iter().any(|(n, _)| {
                Path::new(n).extension().is_some_and(|e| {
                    e.eq_ignore_ascii_case("usda")
                        || e.eq_ignore_ascii_case("usdc")
                        || e.eq_ignore_ascii_case("usd")
                })
            }) {
                return Some(Self::Usdz);
            }
            if entries
                .iter()
                .any(|(n, _)| n == "manifest.json" || n.starts_with("animations/"))
            {
                return Some(Self::DotLottie);
            }
            if entries
                .iter()
                .any(|(n, _)| n.ends_with(".dist-info/WHEEL") || n.ends_with(".dist-info/METADATA"))
            {
                return Some(Self::Whl);
            }
            if entries
                .iter()
                .any(|(n, _)| n.eq_ignore_ascii_case("META-INF/MANIFEST.MF"))
            {
                return Some(Self::Jar);
            }
            return Some(Self::Zip);
        }
        if bytes.starts_with(b"PK\x05\x06") && bytes.len() >= 22 {
            return Some(Self::Zip);
        }
        if bytes.len() >= 10 && bytes[0] == 0x1f && bytes[1] == 0x8b {
            if crate::engines::archive::is_gzip_tar(bytes) {
                return Some(Self::TarGz);
            }
            return Some(Self::Gzip);
        }
        if bytes.starts_with(b"!<arch>\n") {
            if crate::engines::archive::is_deb_ar(bytes) {
                return Some(Self::Deb);
            }
            return Some(Self::Ar);
        }
        if bytes.starts_with(b"070701")
            || bytes.starts_with(b"070702")
            || bytes.starts_with(b"070707")
        {
            return Some(Self::Cpio);
        }
        if crate::engines::archive::is_tar_header(bytes) {
            return Some(Self::Tar);
        }
        // Binary STL: 80-byte header + u32 triangle count + 50 * tri_count bytes
        if bytes.len() >= 84 {
            let tri_count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
            if let Some(expected) = tri_count.checked_mul(50).and_then(|n| n.checked_add(84))
                && tri_count > 0
                && expected == bytes.len()
            {
                return Some(Self::Stl);
            }
        }
        if bytes.starts_with(b"ply\n") || bytes.starts_with(b"ply\r\n") {
            return Some(Self::Ply);
        }
        // Adobe Color Swatches (.aco): version 1 or 2 followed by count and 10-byte swatches
        if bytes.len() >= 14
            && (bytes[0..2] == [0x00, 0x01] || bytes[0..2] == [0x00, 0x02])
        {
            let count = usize::from(u16::from_be_bytes([bytes[2], bytes[3]]));
            if count > 0 && count <= 512 && bytes.len() == 4 + count * 10 {
                return Some(Self::Aco);
            }
        }
        // Tajima DST binary embroidery stitch CAM (.dst): 512-byte ASCII header + 3-byte stitch packets
        if bytes.len() >= 515
            && bytes.starts_with(b"LA:")
            && bytes[..512].windows(3).any(|w| w == b"ST:")
            && bytes[..512].windows(3).any(|w| w == b"CO:")
        {
            return Some(Self::Dst);
        }

        // Text-based XML / JSON / 3D / Palette / Subtitle / Playlist / G-Code detection.
        let prefix = std::str::from_utf8(&bytes[..bytes.len().min(4096)]).ok()?;
        let trimmed = prefix.trim_start_matches('\u{feff}').trim_start();
        if trimmed.starts_with("BEGIN:VCALENDAR") {
            return Some(Self::Ics);
        }
        if trimmed.starts_with("BEGIN:VCARD") {
            return Some(Self::Vcf);
        }
        if trimmed.starts_with("WARC/1.") {
            return Some(Self::Warc);
        }
        if trimmed.starts_with("From ")
            && (trimmed.contains("\nFrom:") || trimmed.contains("\r\nFrom:") || trimmed.contains("\nSubject:"))
        {
            return Some(Self::Mbox);
        }
        if (trimmed.contains("Snapshot-Content-Location:")
            || (trimmed.contains("multipart/related") && trimmed.contains("Content-Location:")))
            && trimmed.contains("MIME-Version:")
        {
            return Some(Self::Mhtml);
        }
        if (trimmed.starts_with("From:")
            || trimmed.starts_with("Return-Path:")
            || trimmed.starts_with("Received:")
            || trimmed.starts_with("Message-ID:"))
            && (trimmed.contains("\nSubject:") || trimmed.contains("\r\nSubject:") || trimmed.contains("\nTo:"))
        {
            return Some(Self::Eml);
        }
        if trimmed.contains("<rss") && trimmed.contains("<channel") {
            return Some(Self::Rss);
        }
        if trimmed.contains("<feed") && trimmed.contains("http://www.w3.org/2005/Atom") {
            return Some(Self::Atom);
        }
        if trimmed.contains("<opml") && trimmed.contains("<outline") {
            return Some(Self::Opml);
        }
        if trimmed.starts_with('{') {
            if trimmed.contains("\"https://jsonfeed.org/version/") {
                return Some(Self::JsonFeed);
            }
            if trimmed.contains("\"log\"") && trimmed.contains("\"entries\"") && trimmed.contains("\"request\"") {
                return Some(Self::Har);
            }
            if trimmed.contains("\"resourceSpans\"")
                || trimmed.contains("\"resourceLogs\"")
                || trimmed.contains("\"resourceMetrics\"")
            {
                return Some(Self::Otlp);
            }
            if trimmed.contains("\"traceEvents\"") {
                return Some(Self::ChromeTrace);
            }
            if (trimmed.contains("\"bomFormat\"") && trimmed.contains("\"CycloneDX\""))
                || trimmed.contains("\"spdxVersion\"")
            {
                return Some(Self::Sbom);
            }
            if trimmed.contains("\"keys\"") && trimmed.contains("\"kty\"") {
                return Some(Self::Jwks);
            }
            if trimmed.contains("\"kty\"")
                && (trimmed.contains("\"crv\"") || trimmed.contains("\"n\"") || trimmed.contains("\"k\""))
            {
                return Some(Self::Jwk);
            }
            if trimmed.contains("\"flows\"") && trimmed.contains("\"src_ip\"") {
                return Some(Self::Netflow);
            }
        }
        if trimmed.contains("-----BEGIN PGP ") {
            return Some(Self::Pgp);
        }
        if trimmed.contains("-----BEGIN CERTIFICATE REQUEST-----") {
            return Some(Self::Csr);
        }
        if trimmed.contains("-----BEGIN ") && trimmed.contains("-----END ") {
            return Some(Self::Pem);
        }
        if trimmed.starts_with("ssh-ed25519 ")
            || trimmed.starts_with("ssh-rsa ")
            || trimmed.starts_with("ecdsa-sha2-")
        {
            return Some(Self::SshKey);
        }
        if trimmed.starts_with("#separator") && trimmed.contains("#fields") {
            return Some(Self::Zeek);
        }
        if trimmed.starts_with("$ORIGIN ") || (trimmed.starts_with("$TTL ") && trimmed.contains(" IN ")) {
            return Some(Self::DnsZone);
        }
        if trimmed.starts_with("*filter") && (trimmed.contains("-A ") || trimmed.contains("COMMIT")) {
            return Some(Self::Iptables);
        }
        if trimmed.contains("frontend ") && trimmed.contains("backend ") && trimmed.contains("bind ") {
            return Some(Self::Haproxy);
        }
        if trimmed.contains("server {") && trimmed.contains("listen ") && trimmed.contains("proxy_pass") {
            return Some(Self::Nginx);
        }
        if trimmed.starts_with("FROM ") && (trimmed.contains("\nRUN ") || trimmed.contains("\nCOPY ") || trimmed.contains("\nEXPOSE ") || trimmed.contains("\nCMD ") || trimmed.contains("\nUSER ")) {
            return Some(Self::Dockerfile);
        }
        if trimmed.starts_with("syntax = \"proto") || trimmed.starts_with("syntax=\"proto") {
            return Some(Self::Protobuf);
        }
        if (trimmed.starts_with("type ") || trimmed.starts_with("input ") || trimmed.starts_with("schema "))
            && trimmed.contains('{')
            && trimmed.contains(':')
            && trimmed.contains('}')
        {
            return Some(Self::Graphql);
        }
        if (trimmed.starts_with("resource \"") || trimmed.starts_with("provider \"") || trimmed.starts_with("module \""))
            && trimmed.contains('{')
        {
            return Some(Self::Terraform);
        }
        if trimmed.starts_with('{') && (trimmed.contains("\"openapi\"") || trimmed.contains("\"swagger\"")) && trimmed.contains("\"paths\"") {
            return Some(Self::OpenApi);
        }
        if trimmed.contains("apiVersion:") && trimmed.contains("\nkind:") && trimmed.contains("\nmetadata:") {
            return Some(Self::K8s);
        }
        if trimmed.starts_with("services:") && trimmed.contains("\n    image:") {
            return Some(Self::Compose);
        }
        if trimmed.contains("\njobs:") && trimmed.contains("runs-on:") {
            return Some(Self::GhActions);
        }
        if trimmed.contains("OFXHEADER:") || trimmed.contains("<OFX>") {
            return Some(Self::Ofx);
        }
        if trimmed.starts_with("!Type:") && trimmed.contains("\n^") {
            return Some(Self::Qif);
        }
        if trimmed.contains(":20:") && trimmed.contains(":61:") {
            return Some(Self::Mt940);
        }
        if trimmed.contains("<BkToCstmrStmt") || trimmed.contains("camt.053") {
            return Some(Self::Camt053);
        }
        if trimmed.contains("<CstmrCdtTrfInitn") || trimmed.contains("pain.001") {
            return Some(Self::Pain001);
        }
        if trimmed.starts_with("101 ") && trimmed.contains("\n5200") && trimmed.contains("\n62") {
            return Some(Self::Nacha);
        }
        if trimmed.contains("option \"operating_currency\"") {
            return Some(Self::Beancount);
        }
        if trimmed.contains("<xbrl") && trimmed.contains("contextRef=") {
            return Some(Self::Xbrl);
        }
        if trimmed.contains("<graphml") && trimmed.contains("<graph") {
            return Some(Self::Graphml);
        }
        if trimmed.contains("\"@context\"")
            && (trimmed.contains("\"@graph\"") || trimmed.contains("\"@type\""))
        {
            return Some(Self::JsonLd);
        }
        if trimmed.starts_with("TY  -") && trimmed.contains("ER  -") {
            return Some(Self::Ris);
        }
        if trimmed.starts_with("%0 ") && (trimmed.contains("\n%T ") || trimmed.contains("\n%A ")) {
            return Some(Self::Endnote);
        }
        if trimmed.contains("\\documentclass")
            || (trimmed.contains("\\begin{document}") && trimmed.contains("\\section{"))
        {
            return Some(Self::Latex);
        }
        if trimmed.starts_with("#+TITLE:") || trimmed.starts_with("#+title:") {
            return Some(Self::OrgMode);
        }
        if trimmed.contains("@prefix ") && trimmed.contains(" .") {
            return Some(Self::Turtle);
        }
        if (trimmed.contains("@article{")
            || trimmed.contains("@inproceedings{")
            || trimmed.contains("@book{")
            || trimmed.contains("@misc{"))
            && trimmed.contains('=')
        {
            return Some(Self::Bibtex);
        }
        if trimmed.starts_with("CEF:0|") || trimmed.contains(" CEF:0|") {
            return Some(Self::Cef);
        }
        if trimmed.starts_with("LEEF:1.") || trimmed.starts_with("LEEF:2.") || trimmed.contains(" LEEF:") {
            return Some(Self::Leef);
        }
        if trimmed.starts_with('<')
            && trimmed.len() > 8
            && let Some(gt) = trimmed.as_bytes()[1..5.min(trimmed.len())]
                .iter()
                .position(|&b| b == b'>')
            && gt > 0
            && trimmed.as_bytes()[1..=gt].iter().all(u8::is_ascii_digit)
            && trimmed.as_bytes().get(gt + 2).is_some_and(u8::is_ascii_digit)
        {
            return Some(Self::Syslog);
        }
        if (trimmed.starts_with("# HELP ") || trimmed.starts_with("# TYPE "))
            && trimmed.contains('\n')
        {
            return Some(Self::Prom);
        }
        if looks_like_bio_vcf(trimmed) {
            return Some(Self::BioVcf);
        }
        if trimmed.starts_with("##gff-version") {
            return Some(Self::Gff3);
        }
        if trimmed.starts_with("LOCUS ") && (trimmed.contains("ORIGIN") || trimmed.contains("FEATURES")) {
            return Some(Self::Genbank);
        }
        if trimmed.starts_with("data_") && trimmed.contains("_atom_site.") {
            return Some(Self::Mmcif);
        }
        if trimmed.starts_with("HEADER    ")
            || trimmed.lines().take(24).any(|l| {
                (l.starts_with("ATOM  ") || l.starts_with("HETATM")) && l.len() >= 54
            })
        {
            return Some(Self::Pdb);
        }
        if trimmed.contains("V2000") || trimmed.contains("V3000") || trimmed.contains("\nM  END") {
            return Some(Self::Sdf);
        }
        if looks_like_fastq(trimmed) {
            return Some(Self::Fastq);
        }
        if looks_like_fasta(trimmed) {
            return Some(Self::Fasta);
        }
        if trimmed.starts_with("{\\rtf") {
            return Some(Self::Rtf);
        }
        if trimmed.starts_with("#EXTM3U") {
            return Some(Self::M3u8);
        }
        if trimmed.starts_with("WEBVTT") {
            return Some(Self::Vtt);
        }
        if trimmed.starts_with("Scenarist_SCC") {
            return Some(Self::Scc);
        }
        if trimmed.starts_with("[Script Info]") {
            if trimmed.contains("[V4+ Styles]") || trimmed.contains("v4.00+") {
                return Some(Self::Ass);
            }
            return Some(Self::Ssa);
        }
        if (trimmed.starts_with("<tt ") || trimmed.starts_with("<tt>") || trimmed.starts_with("<?xml"))
            && (trimmed.contains("http://www.w3.org/ns/ttml") || trimmed.contains("<tt "))
        {
            return Some(Self::Ttml);
        }
        if looks_like_srt(trimmed) {
            return Some(Self::Srt);
        }
        if looks_like_sbv(trimmed) {
            return Some(Self::Sbv);
        }
        if looks_like_microdvd(trimmed) {
            return Some(Self::Sub);
        }
        if looks_like_lrc(trimmed) {
            return Some(Self::Lrc);
        }
        if trimmed.starts_with("/* XPM */") {
            return Some(Self::Xpm);
        }
        if trimmed.starts_with("#define ") && trimmed.contains("_width") && trimmed.contains("_bits") {
            return Some(Self::Xbm);
        }
        if trimmed.starts_with("GIMP Palette") {
            return Some(Self::Gpl);
        }
        if trimmed.contains("LUT_3D_SIZE") {
            return Some(Self::Cube);
        }
        if trimmed.starts_with("# .PCD") || trimmed.starts_with("VERSION .7") || trimmed.contains("\nDATA ascii") {
            return Some(Self::Pcd);
        }
        if trimmed.starts_with("OFF\n") || trimmed.starts_with("OFF\r\n") || trimmed.starts_with("OFF ")
        {
            return Some(Self::Off);
        }
        if trimmed.starts_with("#VRML V2.0") {
            return Some(Self::Wrl);
        }
        if trimmed.starts_with("; Export2 G-Code") {
            return Some(Self::Gcode);
        }
        if trimmed.starts_with("ISO-10303-21;") {
            return Some(Self::Step);
        }
        if trimmed.starts_with("(kicad_pcb") {
            return Some(Self::KicadPcb);
        }
        if looks_like_gerber(trimmed) {
            return Some(Self::Gerber);
        }
        if looks_like_excellon(trimmed) {
            return Some(Self::Excellon);
        }
        if looks_like_dxf(trimmed) {
            return Some(Self::Dxf);
        }
        if looks_like_iges(trimmed) {
            return Some(Self::Iges);
        }
        if looks_like_hpgl(trimmed) {
            return Some(Self::Hpgl);
        }
        if looks_like_gcode(trimmed) {
            return Some(Self::Gcode);
        }
        if trimmed.starts_with("<COLLADA") || (trimmed.starts_with("<?xml") && trimmed.contains("<COLLADA")) {
            return Some(Self::Dae);
        }
        if trimmed.starts_with("<X3D") || (trimmed.starts_with("<?xml") && trimmed.contains("<X3D")) {
            return Some(Self::X3d);
        }
        if trimmed.starts_with("<svg")
            || ((trimmed.starts_with("<?xml") || trimmed.starts_with("<!--"))
                && trimmed.contains("<svg"))
        {
            if trimmed.contains("<animate")
                || std::str::from_utf8(bytes).is_ok_and(|full| full.contains("<animate"))
            {
                return Some(Self::Smil);
            }
            return Some(Self::Svg);
        }
        if trimmed.starts_with("<!DOCTYPE html") || trimmed.starts_with("<html") {
            return Some(Self::Html);
        }
        if trimmed.starts_with("QGC WPL ") {
            return Some(Self::Waypoints);
        }
        if (trimmed.starts_with("<robot ") || (trimmed.starts_with("<?xml") && trimmed.contains("<robot ")))
            && (trimmed.contains("<link") || trimmed.contains("<joint"))
        {
            return Some(Self::Urdf);
        }
        if (trimmed.starts_with("<sdf ") || (trimmed.starts_with("<?xml") && trimmed.contains("<sdf ")))
            && (trimmed.contains("<world") || trimmed.contains("<model"))
        {
            return Some(Self::GazeboSdf);
        }
        if (trimmed.starts_with("VERSION ") || trimmed.contains("\nBU_:"))
            && (trimmed.contains("\nBO_ ") || trimmed.contains(" SG_ "))
        {
            return Some(Self::Dbc);
        }
        if looks_like_canasc(trimmed) {
            return Some(Self::CanAsc);
        }
        if looks_like_candump(trimmed) {
            return Some(Self::Candump);
        }
        if looks_like_nmea(trimmed) {
            return Some(Self::Nmea);
        }
        if trimmed.starts_with("<mujoco") {
            return Some(Self::Mjcf);
        }
        if trimmed.starts_with("; FBX") {
            return Some(Self::Fbx);
        }
        if trimmed.starts_with("# Export2 Wavefront OBJ")
            || (trimmed.lines().any(|l| l.starts_with("v "))
                && trimmed.lines().any(|l| l.starts_with("f ")))
        {
            return Some(Self::Obj);
        }
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(bytes) {
                if val.get("asset").and_then(|a| a.get("version")).is_some()
                    && (val.get("scenes").is_some()
                        || val.get("nodes").is_some()
                        || val.get("meshes").is_some())
                {
                    return Some(Self::Gltf);
                }
                if val.get("layers").is_some()
                    && (val.get("v").is_some()
                        || val.get("fr").is_some()
                        || val.get("op").is_some())
                {
                    return Some(Self::Lottie);
                }
                if val.get("color").is_some() && val.get("$schema").is_some() {
                    return Some(Self::Tokens);
                }
                if val.get("cues").and_then(|c| c.as_array()).is_some() {
                    return Some(Self::SubJson);
                }
                if val.get("type").and_then(|t| t.as_str()) == Some("Topology")
                    && val.get("objects").is_some()
                    && val.get("arcs").is_some()
                {
                    return Some(Self::Topojson);
                }
                if val.get("type").and_then(|t| t.as_str()).is_some_and(|t| {
                    matches!(
                        t,
                        "FeatureCollection"
                            | "Feature"
                            | "GeometryCollection"
                            | "Point"
                            | "MultiPoint"
                            | "LineString"
                            | "MultiLineString"
                            | "Polygon"
                            | "MultiPolygon"
                    )
                }) {
                    return Some(Self::Geojson);
                }
                if val.get("sourceLanguage").is_some() && val.get("strings").is_some() {
                    return Some(Self::Xcstrings);
                }
                if val.get("@@locale").is_some() {
                    return Some(Self::Arb);
                }
                if val.get("peft_type").is_some()
                    && (val.get("r").is_some() || val.get("target_modules").is_some())
                {
                    return Some(Self::PeftConfig);
                }
                if val.get("resourceType").and_then(|t| t.as_str()).is_some_and(|rt| {
                    matches!(
                        rt,
                        "Bundle"
                            | "Patient"
                            | "Observation"
                            | "DiagnosticReport"
                            | "Condition"
                            | "MedicationRequest"
                            | "Encounter"
                            | "DocumentReference"
                    )
                }) {
                    return Some(Self::FhirJson);
                }
                if val.get("jsonVersion").is_some()
                    && val.get("levels").and_then(|l| l.as_array()).is_some()
                {
                    return Some(Self::Ldtk);
                }
                if val.get("model").and_then(|m| m.get("vocab")).is_some()
                    && (val.get("added_tokens").is_some() || val.get("version").is_some())
                {
                    return Some(Self::HfTokenizer);
                }
                if (val.get("results").is_some()
                    || val.get("tasks").and_then(|t| t.as_array()).is_some())
                    && (val.get("harness").is_some()
                        || val.get("eval_tasks").is_some()
                        || val.get("model_name").is_some())
                {
                    return Some(Self::MlEval);
                }
                if val.get("messages").and_then(|m| m.as_array()).is_some()
                    || val.get("conversations").and_then(|m| m.as_array()).is_some()
                    || (val.get("chosen").is_some() && val.get("rejected").is_some())
                {
                    return Some(Self::ChatJsonl);
                }
                if val.is_array() || val.is_object() {
                    return Some(Self::JsonData);
                }
            } else if trimmed.starts_with('{') || trimmed.starts_with('\u{001e}') {
                // Multi-line GeoJSONSeq / ChatJsonl / NDJSON sniffing
                let mut non_empty = trimmed
                    .lines()
                    .map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '\u{001e}'))
                    .filter(|l| !l.is_empty());
                if let Some(l1) = non_empty.next()
                    && l1.starts_with('{')
                    && let Ok(v1) = serde_json::from_str::<serde_json::Value>(l1)
                {
                    if v1.get("type").and_then(|t| t.as_str()) == Some("Feature")
                        && v1.get("geometry").is_some()
                    {
                        return Some(Self::GeojsonSeq);
                    }
                    if v1.get("resourceType").and_then(|t| t.as_str()).is_some() {
                        return Some(Self::FhirNdjson);
                    }
                    if v1.get("messages").and_then(|m| m.as_array()).is_some()
                        || v1.get("conversations").and_then(|m| m.as_array()).is_some()
                        || (v1.get("instruction").is_some() && v1.get("output").is_some())
                        || (v1.get("chosen").is_some() && v1.get("rejected").is_some())
                    {
                        return Some(Self::ChatJsonl);
                    }
                    if let Some(l2) = non_empty.next()
                        && l2.starts_with('{')
                        && serde_json::from_str::<serde_json::Value>(l2).is_ok()
                    {
                        return Some(Self::Jsonl);
                    }
                }
            }
        }
        if (trimmed.starts_with("<?xml") || trimmed.starts_with("<ClinicalDocument"))
            && trimmed.contains("<ClinicalDocument")
        {
            return Some(Self::Cda);
        }
        if trimmed.starts_with("MSH|") {
            return Some(Self::Hl7);
        }
        if trimmed.starts_with("H|\\^&") {
            return Some(Self::Astm);
        }
        if (trimmed.starts_with("<?xml") || trimmed.starts_with("<map"))
            && trimmed.contains("<map ")
            && trimmed.contains("tilewidth=")
        {
            return Some(Self::Tmx);
        }
        if trimmed.starts_with("HIERARCHY") && trimmed.contains("ROOT ") {
            return Some(Self::Bvh);
        }
        if trimmed.starts_with("info face=") && trimmed.contains("chars count=") {
            return Some(Self::Bmfont);
        }
        if trimmed.starts_with("title:") && trimmed.contains("---") && trimmed.contains("===") {
            return Some(Self::Yarn);
        }
        if trimmed.starts_with("QGC WPL") {
            return Some(Self::Waypoints);
        }
        if (trimmed.starts_with("$GP") || trimmed.starts_with("$GN") || trimmed.starts_with("$HC"))
            && trimmed.contains('*')
        {
            return Some(Self::Nmea);
        }
        if (trimmed.starts_with("<?xml") || trimmed.starts_with("<robot"))
            && trimmed.contains("<robot ")
            && (trimmed.contains("<link ") || trimmed.contains("<joint "))
        {
            return Some(Self::Urdf);
        }
        if (trimmed.starts_with("<?xml") || trimmed.starts_with("<sdf"))
            && trimmed.contains("<sdf ")
        {
            return Some(Self::GazeboSdf);
        }
        if trimmed.contains("BO_ ") && trimmed.contains("SG_ ") {
            return Some(Self::Dbc);
        }
        if trimmed.starts_with("date ") && trimmed.contains("base hex") {
            return Some(Self::CanAsc);
        }
        if (trimmed.starts_with("<?xml") || trimmed.starts_with("<kml"))
            && trimmed.contains("<kml")
        {
            return Some(Self::Kml);
        }
        if (trimmed.starts_with("<?xml") || trimmed.starts_with("<gpx"))
            && trimmed.contains("<gpx")
        {
            return Some(Self::Gpx);
        }
        if trimmed.contains("<score-partwise") || trimmed.contains("<score-timewise") {
            return Some(Self::MusicXml);
        }
        if looks_like_midcsv(trimmed) {
            return Some(Self::MidCsv);
        }
        if looks_like_abc(trimmed) {
            return Some(Self::Abc);
        }
        if looks_like_lilypond(trimmed) {
            return Some(Self::LilyPond);
        }
        if looks_like_chordpro(trimmed) {
            return Some(Self::ChordPro);
        }
        if looks_like_rtttl(trimmed) {
            return Some(Self::Rtttl);
        }
        if looks_like_mml(trimmed) {
            return Some(Self::Mml);
        }
        if looks_like_wkt(trimmed) {
            return Some(Self::Wkt);
        }
        if (trimmed.starts_with("<?xml") || trimmed.starts_with("<xliff"))
            && trimmed.contains("<xliff")
        {
            return Some(Self::Xliff);
        }
        if (trimmed.starts_with("<?xml") || trimmed.starts_with("<resources"))
            && trimmed.contains("<resources")
            && (trimmed.contains("<string") || trimmed.contains("<plurals"))
        {
            return Some(Self::AndroidXml);
        }
        if trimmed.contains("msgid \"") && trimmed.contains("msgstr \"") {
            return Some(Self::Po);
        }
        if (trimmed.starts_with("<?xml")
            || trimmed.starts_with("<rows")
            || trimmed.starts_with("<records")
            || trimmed.starts_with("<dataset")
            || trimmed.starts_with("<items"))
            && !trimmed.contains("<vector")
            && !trimmed.contains("<plist")
        {
            return Some(Self::XmlData);
        }
        if trimmed.starts_with("CREATE TABLE ") || trimmed.starts_with("INSERT INTO ") {
            return Some(Self::Sql);
        }
        if trimmed.starts_with("[[") && trimmed.contains("]]\n") && trimmed.contains(" = ") {
            return Some(Self::Toml);
        }
        if (trimmed.starts_with("---\n") || trimmed.starts_with("---\r\n"))
            && (trimmed.contains("\nbase_model:")
                || trimmed.contains("\npipeline_tag:")
                || trimmed.contains("\nmodel_name:")
                || (trimmed.contains("\nlicense:") && trimmed.contains("\ntags:")))
        {
            return Some(Self::ModelCard);
        }
        if (trimmed.starts_with("# ")
            || trimmed.starts_with("## ")
            || trimmed.starts_with("### ")
            || trimmed.starts_with("#### "))
            && !trimmed.starts_with("# Export2 Wavefront OBJ")
            && !trimmed.starts_with("# .PCD")
        {
            return Some(Self::Markdown);
        }
        None
    }
}

fn looks_like_bio_vcf_bytes(bytes: &[u8]) -> bool {
    let prefix = std::str::from_utf8(&bytes[..bytes.len().min(4096)]).unwrap_or_default();
    let trimmed = prefix.trim_start_matches('\u{feff}').trim_start();
    looks_like_bio_vcf(trimmed)
}

fn looks_like_bio_vcf(s: &str) -> bool {
    s.starts_with("##fileformat=VCF")
        || s.lines().take(32).any(|l| l.starts_with("#CHROM\tPOS"))
}

fn looks_like_fasta(s: &str) -> bool {
    let mut lines = s.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(h) = lines.next() else {
        return false;
    };
    if !h.starts_with('>') || h.len() < 2 {
        return false;
    }
    let Some(seq) = lines.next() else {
        return false;
    };
    seq.len() >= 4
        && seq
            .bytes()
            .all(|b| b.is_ascii_alphabetic() || matches!(b, b'-' | b'*' | b'.'))
}

fn looks_like_fastq(s: &str) -> bool {
    let mut lines = s.lines().map(str::trim_end);
    let (Some(h), Some(seq), Some(plus), Some(qual)) =
        (lines.next(), lines.next(), lines.next(), lines.next())
    else {
        return false;
    };
    h.starts_with('@')
        && h.len() >= 2
        && !seq.is_empty()
        && plus.starts_with('+')
        && qual.len() == seq.len()
        && seq.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
}

fn looks_like_wkt(s: &str) -> bool {
    let first = s
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap_or_default();
    let check = first
        .strip_prefix("SRID=")
        .or_else(|| first.strip_prefix("srid="))
        .and_then(|rest| rest.split_once(';').map(|(_, g)| g.trim()))
        .unwrap_or(first);
    let upper = check.to_ascii_uppercase();
    [
        "POINT",
        "LINESTRING",
        "POLYGON",
        "MULTIPOINT",
        "MULTILINESTRING",
        "MULTIPOLYGON",
        "GEOMETRYCOLLECTION",
    ]
    .iter()
    .any(|kw| {
        upper.starts_with(kw)
            && upper[kw.len()..].contains('(')
            && upper.ends_with(')')
    })
}

fn looks_like_raw_mp3(bytes: &[u8]) -> bool {
    const BITRATES: [usize; 16] = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
    ];
    const RATES: [usize; 4] = [44_100, 48_000, 32_000, 0];
    // Verify MPEG-1 Layer III header + matching second sync frame at exact computed frame length.
    if bytes.len() < 48 || bytes[0] != 0xFF || (bytes[1] & 0xFE) != 0xFA {
        return false;
    }
    let br_idx = ((bytes[2] >> 4) & 0x0F) as usize;
    let sr_idx = ((bytes[2] >> 2) & 0x03) as usize;
    let pad = usize::from((bytes[2] >> 1) & 0x01);
    let br = BITRATES[br_idx];
    let sr = RATES[sr_idx];
    if br == 0 || sr == 0 {
        return false;
    }
    let frame_len = (144_000 * br) / sr + pad;
    frame_len >= 24
        && frame_len + 2 <= bytes.len()
        && bytes[frame_len] == 0xFF
        && (bytes[frame_len + 1] & 0xE0) == 0xE0
}

fn is_srt_timing_line(line: &str) -> bool {
    if line.contains("<!--") {
        return false;
    }
    let Some((left, right)) = line.split_once("-->") else {
        return false;
    };
    let l = left.trim();
    let r = right.split_whitespace().next().unwrap_or_default();
    l.contains(':')
        && r.contains(':')
        && l.chars().all(|c| c.is_ascii_digit() || matches!(c, ':' | ',' | '.'))
        && r.chars().all(|c| c.is_ascii_digit() || matches!(c, ':' | ',' | '.'))
}

fn looks_like_srt(s: &str) -> bool {
    let mut lines = s.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(first) = lines.next() else {
        return false;
    };
    if is_srt_timing_line(first) {
        return true;
    }
    let Some(second) = lines.next() else {
        return false;
    };
    !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) && is_srt_timing_line(second)
}

fn looks_like_sbv(s: &str) -> bool {
    let Some(first) = s.lines().map(str::trim).find(|l| !l.is_empty()) else {
        return false;
    };
    let Some((a, b)) = first.split_once(',') else {
        return false;
    };
    a.contains(':') && a.contains('.') && b.contains(':') && b.contains('.')
        && a.chars().all(|c| c.is_ascii_digit() || c == ':' || c == '.')
        && b.chars().all(|c| c.is_ascii_digit() || c == ':' || c == '.')
}

fn looks_like_microdvd(s: &str) -> bool {
    let Some(first) = s.lines().map(str::trim).find(|l| !l.is_empty()) else {
        return false;
    };
    let Some(rest) = first.strip_prefix('{') else {
        return false;
    };
    let Some((a, after_a)) = rest.split_once("}{") else {
        return false;
    };
    let Some((b, _)) = after_a.split_once('}') else {
        return false;
    };
    !a.is_empty()
        && !b.is_empty()
        && a.chars().all(|c| c.is_ascii_digit())
        && b.chars().all(|c| c.is_ascii_digit())
}

fn looks_like_lrc(s: &str) -> bool {
    s.lines().take(12).any(|line| {
        let l = line.trim();
        let bytes = l.as_bytes();
        // Standard LRC timestamps are `[mm:ss.xx]` or `[mm:ss.xxx]` (never `[hh:mm:ss.xxx]`).
        bytes.len() >= 10
            && bytes[0] == b'['
            && bytes[1].is_ascii_digit()
            && bytes[2].is_ascii_digit()
            && bytes[3] == b':'
            && bytes[4].is_ascii_digit()
            && bytes[5].is_ascii_digit()
            && bytes[6] == b'.'
            && bytes[7].is_ascii_digit()
            && bytes[8].is_ascii_digit()
            && (bytes[9] == b']'
                || (bytes.len() >= 11 && bytes[9].is_ascii_digit() && bytes[10] == b']'))
    })
}

fn looks_like_dxf(s: &str) -> bool {
    let mut has_section = false;
    let mut has_cad_marker = false;
    for line in s.lines().take(80) {
        let t = line.trim();
        if t.eq_ignore_ascii_case("SECTION") {
            has_section = true;
        } else if t.eq_ignore_ascii_case("HEADER")
            || t.eq_ignore_ascii_case("ENTITIES")
            || t.eq_ignore_ascii_case("TABLES")
            || t.eq_ignore_ascii_case("BLOCKS")
        {
            has_cad_marker = true;
        }
    }
    has_section && has_cad_marker
}

fn looks_like_gerber(s: &str) -> bool {
    s.contains("%FSLA")
        || s.contains("%FSTA")
        || s.contains("%MOMM*%")
        || s.contains("%MOIN*%")
        || s.contains("%TF.FileFunction")
        || (s.contains("%ADD") && s.contains("*%"))
}

fn looks_like_excellon(s: &str) -> bool {
    let mut has_m48 = false;
    let mut has_drill_marker = false;
    for line in s.lines().take(32) {
        let t = line.trim();
        if t == "M48" || t.starts_with("M48;") {
            has_m48 = true;
        } else if t.starts_with("METRIC")
            || t.starts_with("INCH")
            || (t.starts_with('T') && t.contains('C'))
        {
            has_drill_marker = true;
        }
    }
    has_m48 && has_drill_marker
}

fn looks_like_iges(s: &str) -> bool {
    let mut valid = 0usize;
    for line in s.lines().take(6) {
        let raw = line.trim_end_matches('\r');
        if raw.len() == 80 {
            let b = raw.as_bytes();
            let sec = b[72];
            if matches!(sec, b'S' | b'G' | b'D' | b'P' | b'T')
                && raw[73..80].trim().chars().all(|c| c.is_ascii_digit())
            {
                valid += 1;
            }
        }
    }
    valid >= 2
}

fn looks_like_hpgl(s: &str) -> bool {
    let upper = s.trim_start().to_ascii_uppercase();
    if upper.starts_with("IN;") || upper.starts_with("SP") && upper.contains(';') {
        return upper.contains("PU") || upper.contains("PD") || upper.contains("PA") || upper.contains("CI");
    }
    (upper.starts_with("PU") || upper.starts_with("PD")) && upper.contains(';')
}

fn looks_like_gcode(s: &str) -> bool {
    let mut g_cmds = 0usize;
    let mut has_coord = false;
    for line in s.lines().take(48) {
        let t = line.trim();
        if t.is_empty() || t.starts_with(';') || t.starts_with('(') {
            continue;
        }
        let upper = t.to_ascii_uppercase();
        let first = upper.split_whitespace().next().unwrap_or("");
        if matches!(
            first,
            "G0" | "G00" | "G1" | "G01" | "G2" | "G02" | "G3" | "G03" | "G20" | "G21" | "G90" | "G91"
        ) || (first.starts_with("G0") || first.starts_with("G1") || first.starts_with("G2") || first.starts_with("G3"))
            && first.len() >= 2
            && first.as_bytes()[1].is_ascii_digit()
        {
            g_cmds += 1;
            if upper.contains(" X") || upper.contains(" Y") || upper.contains(" Z")
                || upper.starts_with("G0X") || upper.starts_with("G1X")
            {
                has_coord = true;
            }
        }
    }
    g_cmds >= 2 && has_coord
}

fn looks_like_midcsv(s: &str) -> bool {
    let first = s
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap_or_default();
    let lower = first.to_ascii_lowercase();
    lower.starts_with("0, 0, header,") || lower.starts_with("0,0,header,")
}

fn looks_like_abc(s: &str) -> bool {
    let mut has_x = false;
    let mut has_k = false;
    let mut has_t_or_m = false;
    for line in s.lines().take(24) {
        let t = line.trim();
        if t.starts_with("X:") && t.len() >= 3 && t.as_bytes()[2..].iter().any(u8::is_ascii_digit) {
            has_x = true;
        } else if t.starts_with("K:") && t.len() >= 3 {
            has_k = true;
        } else if t.starts_with("T:") || t.starts_with("M:") || t.starts_with("L:") {
            has_t_or_m = true;
        }
    }
    has_x && has_k && has_t_or_m
}

fn looks_like_lilypond(s: &str) -> bool {
    (s.contains("\\version")
        && (s.contains("\\score")
            || s.contains("\\relative")
            || s.contains("\\new Staff")
            || s.contains("\\tempo")))
        || (s.contains("\\score")
            && (s.contains("\\new Staff") || s.contains("\\relative") || s.contains("\\fixed")))
}

fn looks_like_chordpro(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    let has_dir = lower.contains("{title:")
        || lower.contains("{t:")
        || lower.contains("{artist:")
        || lower.contains("{key:")
        || lower.contains("{start_of_chorus")
        || lower.contains("{soc}");
    let has_chord = s.contains('[') && s.contains(']');
    has_dir && (has_chord || lower.contains("{subtitle:") || lower.contains("{tempo:"))
}

fn looks_like_rtttl(s: &str) -> bool {
    let first = s
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap_or_default();
    let parts: Vec<&str> = first.split(':').collect();
    if parts.len() != 3 || parts[0].is_empty() || parts[0].len() > 48 || parts[2].is_empty() {
        return false;
    }
    let defaults = parts[1].to_ascii_lowercase();
    (defaults.contains("d=") || defaults.contains("o=") || defaults.contains("b="))
        && parts[2].contains(',')
}

fn looks_like_mml(s: &str) -> bool {
    let first = s
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    if first.starts_with("; Export2 MML") || first.starts_with("#TITLE") {
        return true;
    }
    let lower = first.to_ascii_lowercase();
    lower.starts_with('t')
        && lower.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
        && (lower.contains(" o") || lower.contains(" l"))
        && lower.contains(' ')
}

fn png_has_actl_chunk(bytes: &[u8]) -> bool {
    let mut pos = 8usize;
    while bytes.len().saturating_sub(pos) >= 12 {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let kind = &bytes[pos + 4..pos + 8];
        if kind == b"acTL" {
            return true;
        }
        if kind == b"IDAT" || kind == b"IEND" {
            return false;
        }
        let Some(next) = pos.checked_add(12).and_then(|n| n.checked_add(len)) else {
            return false;
        };
        pos = next;
    }
    false
}

impl fmt::Display for Format {
    #[expect(clippy::too_many_lines, reason = "formats all 109 core format names")]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Webp => "webp",
            Self::Gif => "gif",
            Self::Apng => "apng",
            Self::Bmp => "bmp",
            Self::Qoi => "qoi",
            Self::Ppm => "ppm",
            Self::Hdr => "hdr",
            Self::Exr => "exr",
            Self::Pcx => "pcx",
            Self::Fits => "fits",
            Self::Dds => "dds",
            Self::Ktx2 => "ktx2",
            Self::Ico => "ico",
            Self::Icns => "icns",
            Self::Tiff => "tiff",
            Self::Tga => "tga",
            Self::Pdf => "pdf",
            Self::Eps => "eps",
            Self::Svg => "svg",
            Self::Smil => "smil",
            Self::Tsx => "tsx",
            Self::VectorDrawable => "vectordrawable",
            Self::SwiftUi => "swiftui",
            Self::Html => "html",
            Self::Tres => "tres",
            Self::Ascii => "ascii",
            Self::Ansi => "ansi",
            Self::Gcode => "gcode",
            Self::Psd => "psd",
            Self::Tokens => "tokens",
            Self::Css => "css",
            Self::Ase => "ase",
            Self::Gpl => "gpl",
            Self::Aco => "aco",
            Self::Cube => "cube",
            Self::Lottie => "lottie",
            Self::DotLottie => "dotlottie",
            Self::Glb => "glb",
            Self::Gltf => "gltf",
            Self::Obj => "obj",
            Self::Stl => "stl",
            Self::Ply => "ply",
            Self::Off => "off",
            Self::Xyz => "xyz",
            Self::Pcd => "pcd",
            Self::Usdz => "usdz",
            Self::Fbx => "fbx",
            Self::Dae => "dae",
            Self::X3d => "x3d",
            Self::Wrl => "wrl",
            Self::Mjcf => "mjcf",
            Self::Scad => "scad",
            Self::Ttf => "ttf",
            Self::Otf => "otf",
            Self::Wav => "wav",
            Self::Aiff => "aiff",
            Self::Au => "au",
            Self::Caf => "caf",
            Self::Flac => "flac",
            Self::Midi => "midi",
            Self::M4a => "m4a",
            Self::Ff => "ff",
            Self::Pgm => "pgm",
            Self::Pbm => "pbm",
            Self::Xbm => "xbm",
            Self::Xpm => "xpm",
            Self::Sgi => "sgi",
            Self::Ras => "ras",
            Self::Cur => "cur",
            Self::Heic => "heic",
            Self::Jp2 => "jp2",
            Self::Woff => "woff",
            Self::Vue => "vue",
            Self::Svelte => "svelte",
            Self::Hpgl => "hpgl",
            Self::Ps => "ps",
            Self::Plist => "plist",
            Self::Xcassets => "xcassets",
            Self::Geojson => "geojson",
            Self::Glsl => "glsl",
            Self::DataUri => "datauri",
            Self::Mp3 => "mp3",
            Self::Ogg => "ogg",
            Self::Opus => "opus",
            Self::Mp4 => "mp4",
            Self::Mov => "mov",
            Self::Mkv => "mkv",
            Self::Webm => "webm",
            Self::Avi => "avi",
            Self::M4v => "m4v",
            Self::ThreeGp => "3gp",
            Self::Flv => "flv",
            Self::Ts => "ts",
            Self::Ogv => "ogv",
            Self::Y4m => "y4m",
            Self::Mjpeg => "mjpeg",
            Self::M3u8 => "m3u8",
            Self::Srt => "srt",
            Self::Vtt => "vtt",
            Self::Ass => "ass",
            Self::Ssa => "ssa",
            Self::Sbv => "sbv",
            Self::Sub => "sub",
            Self::Lrc => "lrc",
            Self::Ttml => "ttml",
            Self::Scc => "scc",
            Self::SubJson => "subjson",
            Self::Avif => "avif",
            Self::Jxl => "jxl",
            Self::Dng => "dng",
            Self::Cr2 => "cr2",
            Self::Nef => "nef",
            Self::Arw => "arw",
            Self::Markdown => "markdown",
            Self::Docx => "docx",
            Self::Pptx => "pptx",
            Self::Epub => "epub",
            Self::Rtf => "rtf",
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::Xlsx => "xlsx",
            Self::JsonData => "jsondata",
            Self::Jsonl => "jsonl",
            Self::Yaml => "yaml",
            Self::Toml => "toml",
            Self::XmlData => "xmldata",
            Self::Sql => "sql",
            Self::Xcstrings => "xcstrings",
            Self::AppleStrings => "strings",
            Self::AndroidXml => "android-xml",
            Self::Arb => "arb",
            Self::Po => "po",
            Self::Xliff => "xliff",
            Self::Properties => "properties",
            Self::Ini => "ini",
            Self::Dotenv => "env",
            Self::Ics => "ics",
            Self::Vcf => "vcf",
            Self::GeojsonSeq => "geojsonl",
            Self::Kml => "kml",
            Self::Kmz => "kmz",
            Self::Gpx => "gpx",
            Self::Topojson => "topojson",
            Self::Wkt => "wkt",
            Self::Polyline => "polyline",
            Self::Shp => "shp",
            Self::Fasta => "fasta",
            Self::Fastq => "fastq",
            Self::Genbank => "genbank",
            Self::Gff3 => "gff3",
            Self::Bed => "bed",
            Self::BioVcf => "biovcf",
            Self::Pdb => "pdb",
            Self::Mmcif => "mmcif",
            Self::Sdf => "sdf",
            Self::Dxf => "dxf",
            Self::Gerber => "gerber",
            Self::Excellon => "excellon",
            Self::KicadPcb => "kicad-pcb",
            Self::Step => "step",
            Self::Iges => "iges",
            Self::Dst => "dst",
            Self::MusicXml => "musicxml",
            Self::Mxl => "mxl",
            Self::Abc => "abc",
            Self::LilyPond => "lilypond",
            Self::ChordPro => "chordpro",
            Self::Rtttl => "rtttl",
            Self::Mml => "mml",
            Self::MidCsv => "midcsv",
            Self::Zip => "zip",
            Self::Tar => "tar",
            Self::TarGz => "tar.gz",
            Self::Gzip => "gzip",
            Self::Cpio => "cpio",
            Self::Ar => "ar",
            Self::Deb => "deb",
            Self::Whl => "whl",
            Self::Jar => "jar",
            Self::Eml => "eml",
            Self::Mbox => "mbox",
            Self::Har => "har",
            Self::Warc => "warc",
            Self::Rss => "rss",
            Self::Atom => "atom",
            Self::JsonFeed => "jsonfeed",
            Self::Opml => "opml",
            Self::Mhtml => "mhtml",
            Self::Syslog => "syslog",
            Self::Cef => "cef",
            Self::Leef => "leef",
            Self::Clf => "clf",
            Self::Logfmt => "logfmt",
            Self::Otlp => "otlp",
            Self::ChromeTrace => "ctrace",
            Self::Folded => "folded",
            Self::Prom => "prom",
            Self::Pem => "pem",
            Self::Der => "der",
            Self::Csr => "csr",
            Self::Jwk => "jwk",
            Self::Jwks => "jwks",
            Self::Jwt => "jwt",
            Self::SshKey => "sshkey",
            Self::Pgp => "pgp",
            Self::Sbom => "sbom",
            Self::Pcap => "pcap",
            Self::Pcapng => "pcapng",
            Self::DnsZone => "zone",
            Self::Hosts => "hosts",
            Self::Netflow => "netflow",
            Self::Zeek => "zeek",
            Self::Iptables => "iptables",
            Self::Haproxy => "haproxy",
            Self::Nginx => "nginx",
            Self::Dockerfile => "dockerfile",
            Self::Compose => "compose",
            Self::K8s => "k8s",
            Self::Terraform => "tf",
            Self::OpenApi => "openapi",
            Self::Graphql => "graphql",
            Self::Protobuf => "proto",
            Self::GhActions => "gha",
            Self::Helm => "helm",
            Self::Ofx => "ofx",
            Self::Qif => "qif",
            Self::Mt940 => "mt940",
            Self::Camt053 => "camt053",
            Self::Pain001 => "pain001",
            Self::Nacha => "ach",
            Self::Beancount => "beancount",
            Self::Ledger => "ledger",
            Self::Xbrl => "xbrl",
            Self::Bibtex => "bib",
            Self::Ris => "ris",
            Self::CslJson => "csljson",
            Self::Endnote => "enw",
            Self::Latex => "tex",
            Self::OrgMode => "org",
            Self::Turtle => "ttl",
            Self::JsonLd => "jsonld",
            Self::Graphml => "graphml",
            Self::Gguf => "gguf",
            Self::Safetensors => "safetensors",
            Self::Onnx => "onnx",
            Self::Npy => "npy",
            Self::HfTokenizer => "hftok",
            Self::ChatJsonl => "chatjsonl",
            Self::ModelCard => "modelcard",
            Self::MlEval => "mleval",
            Self::PeftConfig => "peft",
            Self::Dicom => "dcm",
            Self::Hl7 => "hl7",
            Self::FhirJson => "fhirjson",
            Self::FhirNdjson => "fhirndjson",
            Self::Cda => "cda",
            Self::Edf => "edf",
            Self::Nifti => "nii",
            Self::Wfdb => "hea",
            Self::Astm => "astm",
            Self::Vox => "vox",
            Self::Bvh => "bvh",
            Self::Tmx => "tmx",
            Self::Ldtk => "ldtk",
            Self::Aseprite => "aseprite",
            Self::Bmfont => "fnt",
            Self::Atlas => "atlas",
            Self::Mtl => "mtl",
            Self::Yarn => "yarn",
            Self::Dbc => "dbc",
            Self::CanAsc => "canasc",
            Self::Candump => "candump",
            Self::Mcap => "mcap",
            Self::Urdf => "urdf",
            Self::GazeboSdf => "gsdf",
            Self::Nmea => "nmea",
            Self::InfluxLp => "influxlp",
            Self::Waypoints => "waypoints",
        })
    }
}

impl FromStr for Format {
    type Err = Error;

    #[expect(clippy::too_many_lines, reason = "parses all 109 core format aliases")]
    fn from_str(s: &str) -> Result<Self> {
        match s
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str()
        {
            "png" => Ok(Self::Png),
            "jpg" | "jpeg" => Ok(Self::Jpeg),
            "webp" => Ok(Self::Webp),
            "gif" => Ok(Self::Gif),
            "apng" => Ok(Self::Apng),
            "bmp" => Ok(Self::Bmp),
            "qoi" => Ok(Self::Qoi),
            "ppm" | "pam" | "pnm" => Ok(Self::Ppm),
            "hdr" | "rgbe" => Ok(Self::Hdr),
            "exr" => Ok(Self::Exr),
            "pcx" => Ok(Self::Pcx),
            "fits" | "fit" => Ok(Self::Fits),
            "dds" => Ok(Self::Dds),
            "ktx2" => Ok(Self::Ktx2),
            "ico" => Ok(Self::Ico),
            "icns" => Ok(Self::Icns),
            "tif" | "tiff" => Ok(Self::Tiff),
            "tga" => Ok(Self::Tga),
            "pdf" => Ok(Self::Pdf),
            "eps" => Ok(Self::Eps),
            "svg" => Ok(Self::Svg),
            "smil" => Ok(Self::Smil),
            "tsx" | "jsx" => Ok(Self::Tsx),
            "vectordrawable" | "vd" | "xml" => Ok(Self::VectorDrawable),
            "swiftui" | "swift" => Ok(Self::SwiftUi),
            "html" | "htm" => Ok(Self::Html),
            "tres" => Ok(Self::Tres),
            "ascii" | "txt" => Ok(Self::Ascii),
            "ansi" | "ans" => Ok(Self::Ansi),
            "gcode" | "nc" | "ngc" | "tap" | "cnc" => Ok(Self::Gcode),
            "psd" => Ok(Self::Psd),
            "tokens" | "dtcg" => Ok(Self::Tokens),
            "css" => Ok(Self::Css),
            "ase" => Ok(Self::Ase),
            "gpl" => Ok(Self::Gpl),
            "aco" => Ok(Self::Aco),
            "cube" | "lut" => Ok(Self::Cube),
            "lottie" | "json" => Ok(Self::Lottie),
            "dotlottie" => Ok(Self::DotLottie),
            "glb" => Ok(Self::Glb),
            "gltf" => Ok(Self::Gltf),
            "obj" => Ok(Self::Obj),
            "stl" => Ok(Self::Stl),
            "ply" => Ok(Self::Ply),
            "off" => Ok(Self::Off),
            "xyz" => Ok(Self::Xyz),
            "pcd" => Ok(Self::Pcd),
            "usdz" => Ok(Self::Usdz),
            "fbx" => Ok(Self::Fbx),
            "dae" | "collada" => Ok(Self::Dae),
            "x3d" => Ok(Self::X3d),
            "wrl" | "vrml" => Ok(Self::Wrl),
            "mjcf" => Ok(Self::Mjcf),
            "scad" => Ok(Self::Scad),
            "ttf" => Ok(Self::Ttf),
            "otf" => Ok(Self::Otf),
            "wav" | "wave" => Ok(Self::Wav),
            "aiff" | "aif" => Ok(Self::Aiff),
            "au" | "snd" => Ok(Self::Au),
            "caf" => Ok(Self::Caf),
            "flac" => Ok(Self::Flac),
            "mid" | "midi" | "kar" => Ok(Self::Midi),
            "m4a" | "aac" => Ok(Self::M4a),
            "ff" | "farbfeld" => Ok(Self::Ff),
            "pgm" => Ok(Self::Pgm),
            "pbm" => Ok(Self::Pbm),
            "xbm" => Ok(Self::Xbm),
            "xpm" => Ok(Self::Xpm),
            "sgi" | "rgb" => Ok(Self::Sgi),
            "ras" | "sun" => Ok(Self::Ras),
            "cur" => Ok(Self::Cur),
            "heic" | "heif" => Ok(Self::Heic),
            "jp2" | "j2k" => Ok(Self::Jp2),
            "woff" => Ok(Self::Woff),
            "vue" => Ok(Self::Vue),
            "svelte" => Ok(Self::Svelte),
            "hpgl" | "plt" | "hpg" => Ok(Self::Hpgl),
            "ps" => Ok(Self::Ps),
            "plist" => Ok(Self::Plist),
            "xcassets" => Ok(Self::Xcassets),
            "geojson" => Ok(Self::Geojson),
            "glsl" | "frag" => Ok(Self::Glsl),
            "datauri" | "uri" => Ok(Self::DataUri),
            "mp3" => Ok(Self::Mp3),
            "ogg" | "oga" => Ok(Self::Ogg),
            "opus" => Ok(Self::Opus),
            "mp4" => Ok(Self::Mp4),
            "mov" | "qt" => Ok(Self::Mov),
            "mkv" | "matroska" => Ok(Self::Mkv),
            "webm" => Ok(Self::Webm),
            "avi" => Ok(Self::Avi),
            "m4v" => Ok(Self::M4v),
            "3gp" | "3g2" | "threegp" => Ok(Self::ThreeGp),
            "flv" => Ok(Self::Flv),
            "ts" | "m2ts" | "mts" | "mpegts" => Ok(Self::Ts),
            "ogv" => Ok(Self::Ogv),
            "y4m" | "yuv4mpeg" => Ok(Self::Y4m),
            "mjpeg" | "mjpg" => Ok(Self::Mjpeg),
            "m3u8" | "hls" | "m3u" => Ok(Self::M3u8),
            "srt" | "subrip" => Ok(Self::Srt),
            "vtt" | "webvtt" => Ok(Self::Vtt),
            "ass" => Ok(Self::Ass),
            "ssa" => Ok(Self::Ssa),
            "sbv" => Ok(Self::Sbv),
            "sub" | "microdvd" => Ok(Self::Sub),
            "lrc" | "lyrics" => Ok(Self::Lrc),
            "ttml" | "dfxp" => Ok(Self::Ttml),
            "scc" => Ok(Self::Scc),
            "subjson" | "sub.json" | "cues" => Ok(Self::SubJson),
            "avif" | "avis" => Ok(Self::Avif),
            "jxl" | "jpegxl" => Ok(Self::Jxl),
            "dng" => Ok(Self::Dng),
            "cr2" => Ok(Self::Cr2),
            "nef" => Ok(Self::Nef),
            "arw" => Ok(Self::Arw),
            "md" | "markdown" | "mdown" => Ok(Self::Markdown),
            "docx" => Ok(Self::Docx),
            "pptx" => Ok(Self::Pptx),
            "epub" => Ok(Self::Epub),
            "rtf" => Ok(Self::Rtf),
            "csv" => Ok(Self::Csv),
            "tsv" | "tab" => Ok(Self::Tsv),
            "xlsx" => Ok(Self::Xlsx),
            "jsondata" | "json-data" => Ok(Self::JsonData),
            "jsonl" | "ndjson" => Ok(Self::Jsonl),
            "yaml" | "yml" => Ok(Self::Yaml),
            "toml" => Ok(Self::Toml),
            "xmldata" | "xml-data" => Ok(Self::XmlData),
            "sql" => Ok(Self::Sql),
            "xcstrings" => Ok(Self::Xcstrings),
            "strings" | "applestrings" | "apple-strings" => Ok(Self::AppleStrings),
            "android-xml" | "androidxml" | "android.xml" => Ok(Self::AndroidXml),
            "arb" => Ok(Self::Arb),
            "po" | "pot" | "gettext" => Ok(Self::Po),
            "xliff" | "xlf" => Ok(Self::Xliff),
            "properties" => Ok(Self::Properties),
            "ini" | "cfg" => Ok(Self::Ini),
            "env" | "dotenv" => Ok(Self::Dotenv),
            "ics" | "ical" | "icalendar" => Ok(Self::Ics),
            "vcf" | "vcard" => Ok(Self::Vcf),
            "geojsonl" | "geojsons" | "geojsonseq" | "ndgeojson" => Ok(Self::GeojsonSeq),
            "kml" => Ok(Self::Kml),
            "kmz" => Ok(Self::Kmz),
            "gpx" => Ok(Self::Gpx),
            "topojson" | "topo" => Ok(Self::Topojson),
            "wkt" | "ewkt" => Ok(Self::Wkt),
            "polyline" | "poly" => Ok(Self::Polyline),
            "shp" | "shapefile" => Ok(Self::Shp),
            "fasta" | "fa" | "fna" | "faa" => Ok(Self::Fasta),
            "fastq" | "fq" => Ok(Self::Fastq),
            "genbank" | "gb" | "gbk" => Ok(Self::Genbank),
            "gff3" | "gff" | "gtf" => Ok(Self::Gff3),
            "bed" => Ok(Self::Bed),
            "biovcf" | "gvcf" | "bio.vcf" => Ok(Self::BioVcf),
            "pdb" | "ent" => Ok(Self::Pdb),
            "mmcif" | "cif" => Ok(Self::Mmcif),
            "sdf" | "mol" => Ok(Self::Sdf),
            "dxf" => Ok(Self::Dxf),
            "gerber" | "gbr" | "gtl" | "gbl" | "gts" | "gbs" | "gto" | "gbo" | "gko" | "gm1" => {
                Ok(Self::Gerber)
            }
            "excellon" | "drl" | "xln" | "exc" => Ok(Self::Excellon),
            "kicad-pcb" | "kicad_pcb" | "kicadpcb" => Ok(Self::KicadPcb),
            "step" | "stp" => Ok(Self::Step),
            "iges" | "igs" => Ok(Self::Iges),
            "dst" => Ok(Self::Dst),
            "musicxml" | "mxml" => Ok(Self::MusicXml),
            "mxl" => Ok(Self::Mxl),
            "abc" => Ok(Self::Abc),
            "ly" | "lilypond" => Ok(Self::LilyPond),
            "cho" | "chopro" | "chordpro" | "crd" => Ok(Self::ChordPro),
            "rtttl" | "rtx" => Ok(Self::Rtttl),
            "mml" => Ok(Self::Mml),
            "midcsv" | "mid.csv" | "midicsv" => Ok(Self::MidCsv),
            "zip" => Ok(Self::Zip),
            "tar" => Ok(Self::Tar),
            "tar.gz" | "tgz" | "targz" => Ok(Self::TarGz),
            "gz" | "gzip" => Ok(Self::Gzip),
            "cpio" => Ok(Self::Cpio),
            "ar" | "a" => Ok(Self::Ar),
            "deb" => Ok(Self::Deb),
            "whl" | "wheel" => Ok(Self::Whl),
            "jar" => Ok(Self::Jar),
            "eml" | "email" => Ok(Self::Eml),
            "mbox" => Ok(Self::Mbox),
            "har" => Ok(Self::Har),
            "warc" => Ok(Self::Warc),
            "rss" => Ok(Self::Rss),
            "atom" => Ok(Self::Atom),
            "jsonfeed" | "feed.json" => Ok(Self::JsonFeed),
            "opml" => Ok(Self::Opml),
            "mhtml" | "mht" => Ok(Self::Mhtml),
            "syslog" => Ok(Self::Syslog),
            "cef" => Ok(Self::Cef),
            "leef" => Ok(Self::Leef),
            "clf" | "accesslog" => Ok(Self::Clf),
            "logfmt" => Ok(Self::Logfmt),
            "otlp" => Ok(Self::Otlp),
            "ctrace" | "trace" | "chrometrace" => Ok(Self::ChromeTrace),
            "folded" | "flamegraph" => Ok(Self::Folded),
            "prom" | "openmetrics" | "prometheus" => Ok(Self::Prom),
            "pem" | "crt" | "cer" | "x509" => Ok(Self::Pem),
            "der" => Ok(Self::Der),
            "csr" | "pkcs10" => Ok(Self::Csr),
            "jwk" => Ok(Self::Jwk),
            "jwks" => Ok(Self::Jwks),
            "jwt" => Ok(Self::Jwt),
            "pub" | "sshkey" | "ssh-key" | "openssh" => Ok(Self::SshKey),
            "asc" | "pgp" | "gpg" => Ok(Self::Pgp),
            "sbom" | "cdx" | "cyclonedx" | "spdx" => Ok(Self::Sbom),
            "pcap" => Ok(Self::Pcap),
            "pcapng" => Ok(Self::Pcapng),
            "zone" | "dns" | "dnszone" => Ok(Self::DnsZone),
            "hosts" => Ok(Self::Hosts),
            "netflow" | "ipfix" => Ok(Self::Netflow),
            "zeek" | "bro" => Ok(Self::Zeek),
            "iptables" => Ok(Self::Iptables),
            "haproxy" => Ok(Self::Haproxy),
            "nginx" => Ok(Self::Nginx),
            "dockerfile" | "docker" => Ok(Self::Dockerfile),
            "compose" | "docker-compose" => Ok(Self::Compose),
            "k8s" | "kubernetes" => Ok(Self::K8s),
            "tf" | "terraform" | "hcl" => Ok(Self::Terraform),
            "openapi" | "swagger" => Ok(Self::OpenApi),
            "graphql" | "gql" => Ok(Self::Graphql),
            "proto" | "protobuf" => Ok(Self::Protobuf),
            "gha" | "gh-actions" | "github-actions" | "workflow" => Ok(Self::GhActions),
            "helm" | "chart" => Ok(Self::Helm),
            "ofx" | "qfx" => Ok(Self::Ofx),
            "qif" => Ok(Self::Qif),
            "mt940" | "sta" => Ok(Self::Mt940),
            "camt053" | "camt" => Ok(Self::Camt053),
            "pain001" | "sepa" => Ok(Self::Pain001),
            "ach" | "nacha" => Ok(Self::Nacha),
            "beancount" => Ok(Self::Beancount),
            "ledger" | "journal" | "hledger" => Ok(Self::Ledger),
            "xbrl" | "ixbrl" => Ok(Self::Xbrl),
            "bib" | "bibtex" | "biblatex" => Ok(Self::Bibtex),
            "ris" => Ok(Self::Ris),
            "csljson" | "csl" | "csl-json" => Ok(Self::CslJson),
            "enw" | "endnote" | "enxml" => Ok(Self::Endnote),
            "tex" | "ltx" | "latex" => Ok(Self::Latex),
            "org" | "orgmode" | "org-mode" => Ok(Self::OrgMode),
            "ttl" | "turtle" | "rdf" | "nt" => Ok(Self::Turtle),
            "jsonld" | "json-ld" => Ok(Self::JsonLd),
            "graphml" => Ok(Self::Graphml),
            "gguf" => Ok(Self::Gguf),
            "safetensors" => Ok(Self::Safetensors),
            "onnx" => Ok(Self::Onnx),
            "npy" | "numpy" => Ok(Self::Npy),
            "hftok" | "tokenizer" | "tokenizer.json" => Ok(Self::HfTokenizer),
            "chatjsonl" | "sft" | "sft.jsonl" | "dpo" => Ok(Self::ChatJsonl),
            "modelcard" | "modelcard.md" => Ok(Self::ModelCard),
            "mleval" | "eval.json" => Ok(Self::MlEval),
            "peft" | "lora" | "adapter_config.json" => Ok(Self::PeftConfig),
            "dcm" | "dicom" => Ok(Self::Dicom),
            "hl7" | "hl7v2" => Ok(Self::Hl7),
            "fhirjson" | "fhir" | "fhir.json" => Ok(Self::FhirJson),
            "fhirndjson" | "fhir.ndjson" => Ok(Self::FhirNdjson),
            "cda" | "ccda" => Ok(Self::Cda),
            "edf" | "edf+" => Ok(Self::Edf),
            "nii" | "nifti" => Ok(Self::Nifti),
            "hea" | "wfdb" => Ok(Self::Wfdb),
            "astm" | "lis" => Ok(Self::Astm),
            "vox" => Ok(Self::Vox),
            "bvh" => Ok(Self::Bvh),
            "tmx" => Ok(Self::Tmx),
            "ldtk" => Ok(Self::Ldtk),
            "aseprite" => Ok(Self::Aseprite),
            "fnt" | "bmfont" => Ok(Self::Bmfont),
            "atlas" => Ok(Self::Atlas),
            "mtl" => Ok(Self::Mtl),
            "yarn" => Ok(Self::Yarn),
            "dbc" => Ok(Self::Dbc),
            "canasc" | "can.asc" => Ok(Self::CanAsc),
            "candump" | "socketcan" => Ok(Self::Candump),
            "mcap" => Ok(Self::Mcap),
            "urdf" => Ok(Self::Urdf),
            "gsdf" | "world" | "sdf.xml" | "gazebo" => Ok(Self::GazeboSdf),
            "nmea" => Ok(Self::Nmea),
            "lp" | "influxlp" | "influx" => Ok(Self::InfluxLp),
            "waypoints" | "mavlink" | "qgc" => Ok(Self::Waypoints),
            other => Err(Error::UnsupportedFormat {
                detail: other.to_owned(),
            }),
        }
    }
}

fn looks_like_gazebo_sdf_bytes(bytes: &[u8]) -> bool {
    std::str::from_utf8(&bytes[..bytes.len().min(2048)]).is_ok_and(|s| {
        let trimmed = s.trim_start_matches('\u{feff}').trim_start();
        (trimmed.starts_with("<sdf") || (trimmed.starts_with("<?xml") && trimmed.contains("<sdf")))
            && (trimmed.contains("<world") || trimmed.contains("<model") || trimmed.contains("<link"))
    })
}

fn looks_like_canasc_bytes(bytes: &[u8]) -> bool {
    std::str::from_utf8(&bytes[..bytes.len().min(2048)]).is_ok_and(|s| {
        let trimmed = s.trim_start_matches('\u{feff}').trim_start();
        looks_like_canasc(trimmed)
    })
}

fn looks_like_canasc(trimmed: &str) -> bool {
    if trimmed.contains("-----BEGIN PGP ") {
        return false;
    }
    trimmed.starts_with("date ")
        && (trimmed.contains("\nbase hex")
            || trimmed.contains("\nbase dec")
            || trimmed.contains("Begin Triggerblock"))
}

fn looks_like_candump(trimmed: &str) -> bool {
    for raw in trimmed.lines().take(12) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(ts) = parts.next() else {
            return false;
        };
        let Some(_iface) = parts.next() else {
            return false;
        };
        let Some(frame) = parts.next() else {
            return false;
        };
        if !(ts.starts_with('(') && ts.ends_with(')')) {
            return false;
        }
        let ts_inner = &ts[1..ts.len() - 1];
        if ts_inner.parse::<f64>().is_err() {
            return false;
        }
        if let Some((id_hex, _payload)) = frame.split_once('#') {
            return !id_hex.is_empty() && id_hex.chars().all(|c| c.is_ascii_hexdigit());
        }
        return false;
    }
    false
}

fn looks_like_nmea(trimmed: &str) -> bool {
    for raw in trimmed.lines().take(8) {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('$')
            && line.len() >= 10
            && let Some((body, cs)) = line[1..].split_once('*')
        {
            let tag = body.split(',').next().unwrap_or("");
            let valid_talker = tag.is_ascii()
                && tag.len() == 5
                && matches!(&tag[..2], "GP" | "GN" | "GL" | "GA" | "GB" | "HC" | "II" | "HE");
            let valid_cs = cs
                .as_bytes()
                .get(0..2)
                .is_some_and(|b| b.iter().all(u8::is_ascii_hexdigit));
            if valid_talker && valid_cs {
                return true;
            }
        }
        return false;
    }
    false
}
