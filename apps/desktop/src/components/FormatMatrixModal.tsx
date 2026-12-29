import { useEffect, useMemo, useState } from "react";
import { Badge, Button, Input } from "@export2/ui";
import type { Format } from "../types";
import { CloseIcon, SparklesIcon } from "./Icons";

export interface FormatMatrixEntry {
  format: Format;
  ext: string;
  category:
    | "Automotive, Robotics & IoT"
    | "Game Dev & Voxels"
    | "Healthcare & Medical"
    | "AI, ML & Datasets"
    | "Cloud, DevOps & Schemas"
    | "Finance, Accounting & Banking"
    | "Academic & Knowledge Graphs"
    | "Security & PKI"
    | "Networking & Packets"
    | "Logs & Telemetry"
    | "Email, Feeds & Web"
    | "Archives & Packages"
    | "Music & Notation"
    | "CAD, PCB & CAM"
    | "Scientific & Bio"
    | "Geospatial & GIS"
    | "Localization & Config"
    | "Data & Spreadsheets"
    | "Documents & Office"
    | "Photo & Camera RAW"
    | "Video & Streaming"
    | "Subtitles & Lyrics"
    | "Raster & HDR"
    | "Apple & macOS"
    | "GPU & VFX"
    | "Audio & MIDI"
    | "Palettes & LUTs"
    | "Design & Print"
    | "Vector & Code"
    | "Motion & Web"
    | "3D & CNC"
    | "Fonts";
  io: "Read / Write" | "Read Only" | "Write Only";
  engine:
    | "export2-wasm"
    | "VideoToolbox / FFmpeg / WASM"
    | "macOS sips / WASM"
    | "macOS afconvert / WASM"
    | "Clipen WASM"
    | "Sculta WASM"
    | "Hullyeah WASM";
  summary: string;
  sampleId?: string;
}

export const FORMAT_MATRIX: FormatMatrixEntry[] = [
  // Automotive, Robotics & IoT Telemetry (9)
  { format: "dbc", ext: ".dbc", category: "Automotive, Robotics & IoT", io: "Read / Write", engine: "export2-wasm", summary: "Vector CAN Bus Signal Database (BO_/SG_/BU_): signal bit-layout chart, SI unit normalization & ID filtering <-> ASC/MCAP/JSON", sampleId: "sample-dbc" },
  { format: "canasc", ext: ".canasc", category: "Automotive, Robotics & IoT", io: "Read / Write", engine: "export2-wasm", summary: "Vector CAN ASCII trace log: ErrorFrame stripping, timestamp rebasing, Hz downsampling & bus traffic histogram <-> SocketCAN/MCAP", sampleId: "sample-canasc" },
  { format: "candump", ext: ".candump", category: "Automotive, Robotics & IoT", io: "Read / Write", engine: "export2-wasm", summary: "Linux SocketCAN candump -L stream: CAN_ERR_FLAG stripping, ID filtering & multi-bus merging <-> ASC/MCAP/CSV/SVG", sampleId: "sample-candump" },
  { format: "mcap", ext: ".mcap", category: "Automotive, Robotics & IoT", io: "Read / Write", engine: "export2-wasm", summary: "Foxglove / ROS 2 binary MCAP recording: topic channel inspection, timestamp rebasing, downsampling & JSON field extraction", sampleId: "sample-mcap" },
  { format: "urdf", ext: ".urdf", category: "Automotive, Robotics & IoT", io: "Read / Write", engine: "export2-wasm", summary: "ROS Unified Robot Description XML: link inertial mass & joint <limit> safety audit/auto-repair & kinematic tree SVG <-> Gazebo SDF", sampleId: "sample-urdf" },
  { format: "gsdf", ext: ".world", category: "Automotive, Robotics & IoT", io: "Read / Write", engine: "export2-wasm", summary: "Gazebo Simulation Description Format XML: world/model links, joints, sensors, gravity & safety audit <-> URDF/JSON/SVG", sampleId: "sample-gsdf" },
  { format: "nmea", ext: ".nmea", category: "Automotive, Robotics & IoT", io: "Read / Write", engine: "export2-wasm", summary: "NMEA-0183 GNSS/IMU telemetry: XOR *XX checksum verification, GPS PII anonymization & trajectory/altitude SVG <-> Waypoints/Influx", sampleId: "sample-nmea" },
  { format: "influxlp", ext: ".lp", category: "Automotive, Robotics & IoT", io: "Read / Write", engine: "export2-wasm", summary: "InfluxDB Line Protocol IoT time-series: unit SI conversion, NaN/Inf stripping, Hz resampling & channel histogram <-> MCAP/CSV/SVG", sampleId: "sample-influxlp" },
  { format: "waypoints", ext: ".waypoints", category: "Automotive, Robotics & IoT", io: "Read / Write", engine: "export2-wasm", summary: "QGroundControl / ArduPilot MAVLink mission plan (QGC WPL 110): altitude/speed safety clamping, GPS anonymization & flight path SVG", sampleId: "sample-waypoints" },

  // Game Dev, Voxels, Mocap & Level Pipelines (9)
  { format: "vox", ext: ".vox", category: "Game Dev & Voxels", io: "Read / Write", engine: "export2-wasm", summary: "MagicaVoxel binary 3D voxel model (VOX v150 SIZE/XYZI/RGBA): voxel scaling, palette quantization & isometric SVG/PNG preview", sampleId: "sample-vox" },
  { format: "bvh", ext: ".bvh", category: "Game Dev & Voxels", io: "Read / Write", engine: "export2-wasm", summary: "BioVision Hierarchy skeletal mocap (ROOT/JOINT/MOTION): frame trimming, linear FPS resampling & 2D skeleton rig preview", sampleId: "sample-bvh" },
  { format: "tmx", ext: ".tmx", category: "Game Dev & Voxels", io: "Read / Write", engine: "export2-wasm", summary: "Tiled Editor XML tilemap: strip hidden layers, prune empty layers & color-coded tilemap + spawn entity preview <-> LDtk/CSV/SVG", sampleId: "sample-tmx" },
  { format: "ldtk", ext: ".ldtk", category: "Game Dev & Voxels", io: "Read / Write", engine: "export2-wasm", summary: "LDtk level JSON: IntGrid layers, entity instances, hidden-layer cleanup & level preview <-> TMX/JSON/SVG", sampleId: "sample-ldtk" },
  { format: "aseprite", ext: ".aseprite", category: "Game Dev & Voxels", io: "Read / Write", engine: "export2-wasm", summary: "Aseprite binary sprite animation (0xA5E0): layer visibility audit, frame trim/FPS retiming, palette quantize & sprite sheet preview", sampleId: "sample-aseprite" },
  { format: "bmfont", ext: ".fnt", category: "Game Dev & Voxels", io: "Read / Write", engine: "export2-wasm", summary: "AngelCode BMFont bitmap font atlas: glyph packing bounds audit, zero-kerning pruning & atlas layout preview <-> Atlas/CSV/SVG", sampleId: "sample-bmfont" },
  { format: "atlas", ext: ".atlas", category: "Game Dev & Voxels", io: "Read / Write", engine: "export2-wasm", summary: "Spine / libGDX sprite texture atlas: UV out-of-bounds audit, region filtering/sorting & packed UV overlay <-> BMFont/JSON/SVG", sampleId: "sample-atlas" },
  { format: "mtl", ext: ".mtl", category: "Game Dev & Voxels", io: "Read / Write", engine: "export2-wasm", summary: "Wavefront PBR material library (Kd/Ks/Pr/Pm/map_*): clamp PBR scalars, fix Windows backslash paths & material swatch cards", sampleId: "sample-mtl" },
  { format: "yarn", ext: ".yarn", category: "Game Dev & Voxels", io: "Read / Write", engine: "export2-wasm", summary: "Yarn Spinner interactive dialogue: broken <<jump>> ref audit, unreachable orphan pruning & node flow graph SVG/PNG", sampleId: "sample-yarn" },

  // Healthcare, Clinical & Medical Imaging (9)
  { format: "dicom", ext: ".dcm", category: "Healthcare & Medical", io: "Read / Write", engine: "export2-wasm", summary: "DICOM Part-10 medical imaging: tag audit, private-tag stripping, HIPAA Safe Harbor de-ID & windowed axial slice preview <-> NIfTI/FHIR/SVG", sampleId: "sample-dcm" },
  { format: "hl7", ext: ".hl7", category: "Healthcare & Medical", io: "Read / Write", engine: "export2-wasm", summary: "HL7 v2.x clinical messages (MSH/PID/OBX/NTE): HIPAA de-identification, abnormal lab filtering & SI unit normalization <-> FHIR/C-CDA/ASTM", sampleId: "sample-hl7" },
  { format: "fhirjson", ext: ".fhir.json", category: "Healthcare & Medical", io: "Read / Write", engine: "export2-wasm", summary: "HL7 FHIR R4 Bundle/Patient/Observation JSON: HIPAA Safe Harbor scrubbing, unit conversion & abnormal lab chart <-> HL7/NDJSON/C-CDA/SVG", sampleId: "sample-fhir" },
  { format: "fhirndjson", ext: ".fhir.ndjson", category: "Healthcare & Medical", io: "Read / Write", engine: "export2-wasm", summary: "Bulk FHIR R4 NDJSON line-delimited resources: batch de-identification, lab filtering & bundle merge <-> FHIR JSON/HL7/CSV", sampleId: "sample-fhirndjson" },
  { format: "cda", ext: ".cda", category: "Healthcare & Medical", io: "Read / Write", engine: "export2-wasm", summary: "HL7 C-CDA ClinicalDocument XML: patientRole & observation extraction, PHI scrubbing & note stripping <-> FHIR/HL7/Markdown", sampleId: "sample-cda" },
  { format: "edf", ext: ".edf", category: "Healthcare & Medical", io: "Read / Write", engine: "export2-wasm", summary: "EDF / EDF+ binary EEG/ECG/PSG biosignals: channel filtering, time-window trimming, HIPAA scrubbing & multi-lead waveform SVG/PNG", sampleId: "sample-edf" },
  { format: "nifti", ext: ".nii", category: "Healthcare & Medical", io: "Read / Write", engine: "export2-wasm", summary: "NIfTI-1 3D/4D neuroimaging volumes: binary header/voxel-spacing audit, descrip scrubbing & windowed axial slice preview <-> DICOM/SVG", sampleId: "sample-nii" },
  { format: "wfdb", ext: ".hea", category: "Healthcare & Medical", io: "Read / Write", engine: "export2-wasm", summary: "PhysioNet / MIT-BIH WFDB ECG header: multi-lead gain/baseline inspection, comment scrubbing & QRS waveform strip chart <-> EDF/CSV/SVG", sampleId: "sample-wfdb" },
  { format: "astm", ext: ".astm", category: "Healthcare & Medical", io: "Read / Write", engine: "export2-wasm", summary: "ASTM E1394 / LIS2-A2 clinical lab analyzer records (H/P/O/R/C/L): abnormal flag audit & unit normalization <-> HL7/FHIR/CSV", sampleId: "sample-astm" },

  // AI, ML Weights, Datasets & Tokenizers (9)
  { format: "gguf", ext: ".gguf", category: "AI, ML & Datasets", io: "Read / Write", engine: "export2-wasm", summary: "llama.cpp GGUF v2/v3 model headers, KV metadata, tensor shapes & 4/8/16-bit VRAM projection <-> Safetensors/ModelCard/SVG", sampleId: "sample-gguf" },
  { format: "safetensors", ext: ".safetensors", category: "AI, ML & Datasets", io: "Read / Write", engine: "export2-wasm", summary: "Hugging Face Safetensors binary weight container: JSON header audit, NaN/Inf scan & __metadata__ scrub <-> GGUF/NPY/SVG", sampleId: "sample-safetensors" },
  { format: "onnx", ext: ".onnx", category: "AI, ML & Datasets", io: "Read / Write", engine: "export2-wasm", summary: "Open Neural Network Exchange protobuf graph: pure-Rust op topology, initializers & parameter audit <-> Safetensors/ModelCard/SVG", sampleId: "sample-onnx" },
  { format: "npy", ext: ".npy", category: "AI, ML & Datasets", io: "Read / Write", engine: "export2-wasm", summary: "NumPy v1/v2 binary N-dimensional tensor array: 64-byte aligned header, dtype/shape stats & NaN/Inf scan <-> Safetensors/CSV/SVG", sampleId: "sample-npy" },
  { format: "hftok", ext: ".hftok", category: "AI, ML & Datasets", io: "Read / Write", engine: "export2-wasm", summary: "Hugging Face tokenizers JSON: BPE/WordPiece/Unigram vocab size, merges & special token audit <-> JSON/CSV/ModelCard/SVG", sampleId: "sample-hftok" },
  { format: "chatjsonl", ext: ".chatjsonl", category: "AI, ML & Datasets", io: "Read / Write", engine: "export2-wasm", summary: "SFT & DPO training JSONL: redact PII/API keys, dedupe & transcode OpenAI <-> ShareGPT <-> Alpaca <-> DPO", sampleId: "sample-chatjsonl" },
  { format: "modelcard", ext: ".modelcard", category: "AI, ML & Datasets", io: "Read / Write", engine: "export2-wasm", summary: "Hugging Face Model Card (YAML frontmatter + Markdown): license, base_model, tags & auto-generated weight/eval tables", sampleId: "sample-modelcard" },
  { format: "mleval", ext: ".mleval", category: "AI, ML & Datasets", io: "Read / Write", engine: "export2-wasm", summary: "ML benchmark evaluation JSON (lm-eval): MMLU/HumanEval/GSM8K score summary, diff & SVG/PNG chart export", sampleId: "sample-mleval" },
  { format: "peft", ext: ".peft", category: "AI, ML & Datasets", io: "Read / Write", engine: "export2-wasm", summary: "PEFT / LoRA adapter_config.json: rank, alpha, dropout, target_modules & adapter parameter overhead audit <-> ModelCard/JSON/SVG", sampleId: "sample-peft" },

  // Academic, Citations, LaTeX & Knowledge Graphs (9)
  { format: "bib", ext: ".bib", category: "Academic & Knowledge Graphs", io: "Read / Write", engine: "export2-wasm", summary: "BibTeX / BibLaTeX bibliography: DOI/ORCID/ISBN/ISSN validation, dedupe, normalize & double-blind redaction <-> RIS/CSL-JSON/Turtle/SVG", sampleId: "sample-bib" },
  { format: "ris", ext: ".ris", category: "Academic & Knowledge Graphs", io: "Read / Write", engine: "export2-wasm", summary: "Research Information Systems tagged references (TY/AU/TI/DO/ER) <-> BibTeX, CSL-JSON, EndNote & CSV", sampleId: "sample-bib" },
  { format: "csljson", ext: ".csljson", category: "Academic & Knowledge Graphs", io: "Read / Write", engine: "export2-wasm", summary: "Citation Style Language JSON bibliography arrays (Zotero/Pandoc) <-> BibTeX, RIS, EndNote & JSON-LD", sampleId: "sample-bib" },
  { format: "enw", ext: ".enw", category: "Academic & Knowledge Graphs", io: "Read / Write", engine: "export2-wasm", summary: "EndNote Refer tagged (%0/%A/%T/%R) and EndNote XML citation interchange <-> BibTeX/RIS/CSL-JSON", sampleId: "sample-bib" },
  { format: "tex", ext: ".tex", category: "Academic & Knowledge Graphs", io: "Read / Write", engine: "export2-wasm", summary: "LaTeX scholarly manuscripts: strip % comments & \\todo/\\fixme drafts, audit \\cite keys & double-blind anonymize <-> Org/BibTeX/SVG", sampleId: "sample-tex" },
  { format: "org", ext: ".org", category: "Academic & Knowledge Graphs", io: "Read / Write", engine: "export2-wasm", summary: "Emacs Org-mode outlines & references: strip TODO/COMMENT drafts, extract [cite:@key] <-> LaTeX/BibTeX/Markdown", sampleId: "sample-tex" },
  { format: "ttl", ext: ".ttl", category: "Academic & Knowledge Graphs", io: "Read / Write", engine: "export2-wasm", summary: "W3C RDF Turtle linked-data triples: prefix compaction, graph dedupe & schema.org scholarly projection <-> JSON-LD/GraphML/SVG", sampleId: "sample-ttl" },
  { format: "jsonld", ext: ".jsonld", category: "Academic & Knowledge Graphs", io: "Read / Write", engine: "export2-wasm", summary: "W3C JSON-LD @context/@graph linked data for ScholarlyArticle & knowledge graphs <-> Turtle/GraphML/CSL-JSON", sampleId: "sample-ttl" },
  { format: "graphml", ext: ".graphml", category: "Academic & Knowledge Graphs", io: "Read / Write", engine: "export2-wasm", summary: "W3C GraphML XML (and DOT) citation & knowledge graphs: prune orphans/self-loops, render #acad-graph SVG/PNG", sampleId: "sample-graphml" },

  // Cloud, DevOps, IaC & API Schemas (9)
  { format: "dockerfile", ext: ".dockerfile", category: "Cloud, DevOps & Schemas", io: "Read / Write", engine: "export2-wasm", summary: "Multi-stage Dockerfile: pin :latest base images, add non-root USER, scrub ENV secrets <-> Compose/K8s/SVG", sampleId: "sample-dockerfile" },
  { format: "compose", ext: ".compose", category: "Cloud, DevOps & Schemas", io: "Read / Write", engine: "export2-wasm", summary: "Docker Compose YAML stack: service dependency graph, drop privileged, add resource limits <-> K8s/Helm/SVG", sampleId: "sample-compose" },
  { format: "k8s", ext: ".k8s", category: "Cloud, DevOps & Schemas", io: "Read / Write", engine: "export2-wasm", summary: "Kubernetes multi-doc YAML manifests: audit root/limits/Secrets, pin container tags, merge & explode <-> Compose/Helm", sampleId: "sample-k8s" },
  { format: "tf", ext: ".tf", category: "Cloud, DevOps & Schemas", io: "Read / Write", engine: "export2-wasm", summary: "Terraform HCL infrastructure blocks: detect 0.0.0.0/0 open CIDRs & hardcoded secrets, resource graph <-> K8s/JSON/SVG", sampleId: "sample-tf" },
  { format: "openapi", ext: ".openapi", category: "Cloud, DevOps & Schemas", io: "Read / Write", engine: "export2-wasm", summary: "OpenAPI 3.x / Swagger 2.0 JSON & YAML specs: endpoint & schema inventory, breaking diff <-> GraphQL/Protobuf/MD", sampleId: "sample-openapi" },
  { format: "graphql", ext: ".graphql", category: "Cloud, DevOps & Schemas", io: "Read / Write", engine: "export2-wasm", summary: "GraphQL SDL schemas (type/input/enum/interface): filter, dedupe, sort & schema diff <-> OpenAPI/Protobuf/SVG", sampleId: "sample-graphql" },
  { format: "proto", ext: ".proto", category: "Cloud, DevOps & Schemas", io: "Read / Write", engine: "export2-wasm", summary: "Protocol Buffers v2/v3 IDL (message/enum/service/rpc): cross-convert schemas <-> GraphQL/OpenAPI/JSON/SVG", sampleId: "sample-proto" },
  { format: "gha", ext: ".gha", category: "Cloud, DevOps & Schemas", io: "Read / Write", engine: "export2-wasm", summary: "GitHub Actions CI/CD workflows: pin @main actions, restrict write-all permissions, scrub secrets & job graph SVG", sampleId: "sample-gha" },
  { format: "helm", ext: ".helm", category: "Cloud, DevOps & Schemas", io: "Read / Write", engine: "export2-wasm", summary: "Helm Chart & values YAML: pin image tags, add resource limits, redact env secrets <-> K8s/Compose/SVG", sampleId: "sample-helm" },
  // Finance, Accounting & Banking (9)
  { format: "ofx", ext: ".ofx", category: "Finance, Accounting & Banking", io: "Read / Write", engine: "export2-wasm", summary: "OFX/QFX bank & card statements: redact account/PAN PII, dedupe FITIDs, reconcile balances <-> QIF/Beancount/XLSX/SVG", sampleId: "sample-ofx" },
  { format: "qif", ext: ".qif", category: "Finance, Accounting & Banking", io: "Read / Write", engine: "export2-wasm", summary: "Quicken Interchange Format statements: categorize merchants, convert FX currency, dedupe & sort <-> OFX/Ledger/CSV", sampleId: "sample-qif" },
  { format: "mt940", ext: ".mt940", category: "Finance, Accounting & Banking", io: "Read / Write", engine: "export2-wasm", summary: "SWIFT MT940 international bank statements (:25:/:60F:/:61:/:86:/:62F:): mask IBANs, reconcile <-> camt.053/Beancount", sampleId: "sample-mt940" },
  { format: "camt053", ext: ".camt053", category: "Finance, Accounting & Banking", io: "Read / Write", engine: "export2-wasm", summary: "ISO 20022 camt.053 Bank-to-Customer XML statements: IBAN masking, cashflow charts & audit <-> MT940/OFX/XLSX/SVG", sampleId: "sample-camt053" },
  { format: "pain001", ext: ".pain001", category: "Finance, Accounting & Banking", io: "Read / Write", engine: "export2-wasm", summary: "ISO 20022 SEPA pain.001 Credit Transfer Initiation XML: scrub debtor/creditor IBANs, FX convert <-> NACHA/camt.053", sampleId: "sample-pain001" },
  { format: "ach", ext: ".ach", category: "Finance, Accounting & Banking", io: "Read / Write", engine: "export2-wasm", summary: "NACHA / ACH fixed-width 94-column US payment batches (Types 1/5/6/8/9): mask routing/account PII <-> pain.001/CSV/SVG", sampleId: "sample-nacha" },
  { format: "beancount", ext: ".beancount", category: "Finance, Accounting & Banking", io: "Read / Write", engine: "export2-wasm", summary: "Beancount plain-text double-entry accounting: detect & reconcile unbalanced postings, categorize <-> Ledger/OFX/XLSX", sampleId: "sample-beancount" },
  { format: "ledger", ext: ".ledger", category: "Finance, Accounting & Banking", io: "Read / Write", engine: "export2-wasm", summary: "Ledger / hledger plain-text double-entry journals: balance check, FX convert, cashflow breakdown <-> Beancount/QIF/SVG", sampleId: "sample-ledger" },
  { format: "xbrl", ext: ".xbrl", category: "Finance, Accounting & Banking", io: "Read / Write", engine: "export2-wasm", summary: "XBRL / iXBRL US-GAAP & IFRS financial reporting XML facts: inspect, FX convert, diff & report <-> JSON/XLSX/MD/SVG", sampleId: "sample-xbrl" },

  // Crypto, PKI, Certificates & SBOM (9)
  { format: "pem", ext: ".pem", category: "Security & PKI", io: "Read / Write", engine: "export2-wasm", summary: "PEM X.509 certificates, chains, CSRs & keys: ASN.1 expiry/CN audit, strip private keys, normalize <-> DER/JWKS/SVG", sampleId: "sample-pem" },
  { format: "der", ext: ".der", category: "Security & PKI", io: "Read / Write", engine: "export2-wasm", summary: "Binary ASN.1 DER X.509 certificate or key container: parse OIDs/validity/fingerprints <-> PEM, CSR, JSON & SVG", sampleId: "sample-der" },
  { format: "csr", ext: ".csr", category: "Security & PKI", io: "Read / Write", engine: "export2-wasm", summary: "PKCS#10 Certificate Signing Request (PEM or DER): inspect subject DN, key algorithm & fingerprint <-> PEM/DER", sampleId: "sample-csr" },
  { format: "jwk", ext: ".jwk", category: "Security & PKI", io: "Read / Write", engine: "export2-wasm", summary: "RFC 7517 JSON Web Key (RSA, EC, OKP, oct): detect & strip private params (d/p/q/k) <-> JWKS, PEM, SSH & SVG", sampleId: "sample-jwk" },
  { format: "jwks", ext: ".jwks", category: "Security & PKI", io: "Read / Write", engine: "export2-wasm", summary: "JSON Web Key Set ({keys:[...]}): dedupe by fingerprint, strip private fields, sort by kid & explode to JWK", sampleId: "sample-jwks" },
  { format: "jwt", ext: ".jwt", category: "Security & PKI", io: "Read / Write", engine: "export2-wasm", summary: "JSON Web Token (header.payload.signature): Base64URL decode, alg=none & expiry audit, redact sensitive claims", sampleId: "sample-jwt" },
  { format: "sshkey", ext: ".pub", category: "Security & PKI", io: "Read / Write", engine: "export2-wasm", summary: "OpenSSH public/private keys (Ed25519, RSA, ECDSA): SHA-256 fingerprint, private key leak guard <-> PEM/JWK", sampleId: "sample-sshkey" },
  { format: "pgp", ext: ".asc", category: "Security & PKI", io: "Read / Write", engine: "export2-wasm", summary: "OpenPGP ASCII Armor key blocks & signed messages: detect private blocks, audit comments <-> JSON/Markdown/SVG", sampleId: "sample-pgp" },
  { format: "sbom", ext: ".sbom", category: "Security & PKI", io: "Read / Write", engine: "export2-wasm", summary: "CycloneDX & SPDX Software Bill of Materials JSON: license/component inventory, dedupe, merge & SVG diagram", sampleId: "sample-sbom" },

  // Networking & Packet Captures (9)
  { format: "pcap", ext: ".pcap", category: "Networking & Packets", io: "Read / Write", engine: "export2-wasm", summary: "Classic libpcap binary capture (Ethernet/IPv4/TCP/UDP): subnet IP masking, L7 payload strip <-> PCAPNG/NetFlow/Zeek", sampleId: "sample-pcap" },
  { format: "pcapng", ext: ".pcapng", category: "Networking & Packets", io: "Read / Write", engine: "export2-wasm", summary: "Next-Gen PCAPNG binary capture (SHB/IDB/EPB): protocol histogram, IP anonymization & payload strip <-> PCAP/Zeek", sampleId: "sample-pcapng" },
  { format: "zone", ext: ".zone", category: "Networking & Packets", io: "Read / Write", engine: "export2-wasm", summary: "BIND / RFC 1035 DNS Zone file ($ORIGIN, $TTL, SOA/A/AAAA/MX/TXT): dedupe, filter by record type <-> Hosts/JSON/CSV", sampleId: "sample-zone" },
  { format: "hosts", ext: ".hosts", category: "Networking & Packets", io: "Read / Write", engine: "export2-wasm", summary: "/etc/hosts IP-to-hostname mapping table: deduplicate, anonymize IPv4 subnets <-> DNS Zone, JSON, CSV & SVG", sampleId: "sample-hosts" },
  { format: "netflow", ext: ".netflow", category: "Networking & Packets", io: "Read / Write", engine: "export2-wasm", summary: "NetFlow / IPFIX JSON & CSV flow records: aggregate 5-tuple bytes/packets, sort top talkers <-> PCAP/Zeek/SVG", sampleId: "sample-netflow" },
  { format: "zeek", ext: ".zeek", category: "Networking & Packets", io: "Read / Write", engine: "export2-wasm", summary: "Zeek/Bro TSV connection logs (#separator, #fields): filter protocol/port, mask IPs, aggregate flows <-> NetFlow/PCAP", sampleId: "sample-zeek" },
  { format: "iptables", ext: ".iptables", category: "Networking & Packets", io: "Read / Write", engine: "export2-wasm", summary: "Linux iptables-save firewall ruleset: audit open cleartext ports (21/23/80), filter chains/actions <-> JSON/MD/SVG", sampleId: "sample-iptables" },
  { format: "haproxy", ext: ".haproxy", category: "Networking & Packets", io: "Read / Write", engine: "export2-wasm", summary: "HAProxy frontend/backend load-balancer config: inspect TLS vs HTTP bindings & upstream servers <-> Nginx/JSON/SVG", sampleId: "sample-haproxy" },
  { format: "nginx", ext: ".nginx", category: "Networking & Packets", io: "Read / Write", engine: "export2-wasm", summary: "Nginx server/location/proxy_pass config: audit cleartext listeners, route topology diagram <-> HAProxy/JSON/SVG", sampleId: "sample-nginx" },

  // Logs, Telemetry & Traces (9)
  { format: "syslog", ext: ".syslog", category: "Logs & Telemetry", io: "Read / Write", engine: "export2-wasm", summary: "RFC 5424 & RFC 3164 Syslog stream: severity filter, PII/IP redaction, clock shift, timeline SVG/PNG <-> Logfmt/CEF/OTLP", sampleId: "sample-syslog" },
  { format: "cef", ext: ".cef", category: "Logs & Telemetry", io: "Read / Write", engine: "export2-wasm", summary: "ArcSight Common Event Format (CEF:0) SIEM security events: scrub IPs/tokens, filter severity <-> LEEF/Syslog/CSV/JSON", sampleId: "sample-cef" },
  { format: "leef", ext: ".leef", category: "Logs & Telemetry", io: "Read / Write", engine: "export2-wasm", summary: "IBM QRadar Log Event Extended Format (LEEF:1.0) security logs <-> CEF, Syslog, Logfmt, Markdown & SVG timeline", sampleId: "sample-leef" },
  { format: "clf", ext: ".clf", category: "Logs & Telemetry", io: "Read / Write", engine: "export2-wasm", summary: "Apache/Nginx Common & Combined HTTP Access Log: filter 4xx/5xx status, scrub client IPs, dedupe <-> Logfmt/OTLP/CSV", sampleId: "sample-clf" },
  { format: "logfmt", ext: ".logfmt", category: "Logs & Telemetry", io: "Read / Write", engine: "export2-wasm", summary: "Structured key=value logs (Go, Heroku, Kubernetes): extract fields, sample 1/N, shift timestamps <-> Syslog/OTLP/Prom", sampleId: "sample-logfmt" },
  { format: "otlp", ext: ".otlp", category: "Logs & Telemetry", io: "Read / Write", engine: "export2-wasm", summary: "OpenTelemetry Protocol JSON (resourceSpans/resourceLogs): P50/P95/P99 span waterfall SVG/PNG & trace diff <-> Chrome Trace", sampleId: "sample-otlp" },
  { format: "ctrace", ext: ".ctrace", category: "Logs & Telemetry", io: "Read / Write", engine: "export2-wasm", summary: "Chrome Trace Event JSON (traceEvents): span duration sorting, latency percentile audit & flamegraph export <-> OTLP/Folded", sampleId: "sample-ctrace" },
  { format: "folded", ext: ".folded", category: "Logs & Telemetry", io: "Read / Write", engine: "export2-wasm", summary: "Brendan Gregg collapsed CPU flamegraph stacks (a;b;c N): stack dedupe/sum, top-N hot paths & flamegraph SVG/PNG <-> OTLP", sampleId: "sample-folded" },
  { format: "prom", ext: ".prom", category: "Logs & Telemetry", io: "Read / Write", engine: "export2-wasm", summary: "Prometheus / OpenMetrics exposition format (# HELP, # TYPE, labeled samples) <-> JSON, CSV, Logfmt, Markdown & SVG", sampleId: "sample-prom" },

  // Email, Feeds & Web Captures (9)
  { format: "eml", ext: ".eml", category: "Email, Feeds & Web", io: "Read / Write", engine: "export2-wasm", summary: "RFC 5322 / MIME email (multipart, Base64/QP, attachments): redact PII/tokens, strip trackers/attachments <-> MBOX/MD/HTML/SVG", sampleId: "sample-eml" },
  { format: "mbox", ext: ".mbox", category: "Email, Feeds & Web", io: "Read / Write", engine: "export2-wasm", summary: "Unix mailbox archive (multi-message threads with >From escaping): dedupe, filter by sender/query, explode to EML & Markdown digest", sampleId: "sample-mbox" },
  { format: "har", ext: ".har", category: "Email, Feeds & Web", io: "Read / Write", engine: "export2-wasm", summary: "HTTP Archive 1.2 JSON trace: redact auth/cookies/IPs, filter 4xx/5xx status, latency waterfall SVG/PNG <-> WARC/CSV/JSON", sampleId: "sample-har" },
  { format: "warc", ext: ".warc", category: "Email, Feeds & Web", io: "Read / Write", engine: "export2-wasm", summary: "ISO 28500 Web ARChive (WARC/1.0 & 1.1 records + HTTP payloads): privacy audit, strip tracking headers <-> HAR/MHTML/SVG", sampleId: "sample-warc" },
  { format: "rss", ext: ".rss", category: "Email, Feeds & Web", io: "Read / Write", engine: "export2-wasm", summary: "RSS 2.0 XML syndication feed: strip utm_* trackers, dedupe GUIDs, sort by date, strip HTML <-> Atom/JSON Feed/OPML/Markdown", sampleId: "sample-rss" },
  { format: "atom", ext: ".atom", category: "Email, Feeds & Web", io: "Read / Write", engine: "export2-wasm", summary: "RFC 4287 Atom 1.0 XML feed with entries, authors, links & categories <-> RSS 2.0, JSON Feed 1.1, OPML & HTML digest", sampleId: "sample-atom" },
  { format: "jsonfeed", ext: ".jsonfeed", category: "Email, Feeds & Web", io: "Read / Write", engine: "export2-wasm", summary: "JSON Feed v1.1 modern syndication schema (items, tags, content_html/text) <-> RSS, Atom, OPML, CSV & Markdown", sampleId: "sample-jsonfeed" },
  { format: "opml", ext: ".opml", category: "Email, Feeds & Web", io: "Read / Write", engine: "export2-wasm", summary: "OPML 2.0 feed subscription outline with nested folder hierarchy <-> RSS, Atom, JSON Feed, CSV & Markdown directory", sampleId: "sample-opml" },
  { format: "mhtml", ext: ".mhtml", category: "Email, Feeds & Web", io: "Read / Write", engine: "export2-wasm", summary: "RFC 2557 MIME aggregate web page snapshot (HTML + embedded subresources): strip HTML/attachments & explode assets <-> EML/WARC", sampleId: "sample-mhtml" },

  // Archives, Packages & Container Bundles (9)
  { format: "zip", ext: ".zip", category: "Archives & Packages", io: "Read / Write", engine: "export2-wasm", summary: "PKZIP archive (Store/DEFLATE): strip OS junk, reproducible normalize, SHA-256 dedupe, treemap SVG/PNG & cross-pack", sampleId: "sample-zip" },
  { format: "tar", ext: ".tar", category: "Archives & Packages", io: "Read / Write", engine: "export2-wasm", summary: "POSIX USTAR / PAX tape archive: strip/add prefix, reproducible zero-mtime sort, manifest injection <-> ZIP/TGZ/CPIO", sampleId: "sample-tar" },
  { format: "tar.gz", ext: ".tar.gz", category: "Archives & Packages", io: "Read / Write", engine: "export2-wasm", summary: "Gzip-compressed POSIX tarball (.tar.gz / .tgz): bounded inflate, audit unsafe paths, recompress L0-L9 & treemap PNG", sampleId: "sample-targz" },
  { format: "gzip", ext: ".gz", category: "Archives & Packages", io: "Read / Write", engine: "export2-wasm", summary: "RFC 1952 single-stream Gzip with FNAME/MTIME header preservation <-> ZIP, TAR, JSON manifest & CSV inventory", sampleId: "sample-gzip" },
  { format: "cpio", ext: ".cpio", category: "Archives & Packages", io: "Read / Write", engine: "export2-wasm", summary: "SVR4 newc (070701) / crc / odc CPIO archive for Linux initramfs & RPM payloads <-> TAR, TAR.GZ & ZIP", sampleId: "sample-cpio" },
  { format: "ar", ext: ".ar", category: "Archives & Packages", io: "Read / Write", engine: "export2-wasm", summary: "Unix static archive (!<arch>) with GNU // and BSD #1/ long filenames <-> TAR, ZIP, CPIO & DEB", sampleId: "sample-ar" },
  { format: "deb", ext: ".deb", category: "Archives & Packages", io: "Read / Write", engine: "export2-wasm", summary: "Debian binary package (debian-binary + control.tar.gz + data.tar.gz): inspects Package/Version/Arch & payload", sampleId: "sample-deb" },
  { format: "whl", ext: ".whl", category: "Archives & Packages", io: "Read / Write", engine: "export2-wasm", summary: "Python Wheel PEP 427 binary package (*.dist-info/METADATA, WHEEL, SHA-256 RECORD) <-> ZIP, TAR.GZ & JSON", sampleId: "sample-whl" },
  { format: "jar", ext: ".jar", category: "Archives & Packages", io: "Read / Write", engine: "export2-wasm", summary: "Java Archive (META-INF/MANIFEST.MF Main-Class, Implementation-Title/Version) <-> ZIP, TAR.GZ & inventory", sampleId: "sample-jar" },

  // Music, MIDI & Symbolic Notation (9)
  { format: "midi", ext: ".mid", category: "Music & Notation", io: "Read / Write", engine: "export2-wasm", summary: "Standard MIDI File (Type 0/1/2, tempo map, multi-track, lyrics): transpose, quantize, piano-roll SVG/PNG & polyphonic WAV synth", sampleId: "sample-midi" },
  { format: "musicxml", ext: ".musicxml", category: "Music & Notation", io: "Read / Write", engine: "export2-wasm", summary: "W3C MusicXML 4.0 partwise sheet music (parts, measures, key/meter, harmonies, lyrics) <-> MIDI, ABC, LilyPond, MXL & WAV", sampleId: "sample-musicxml" },
  { format: "mxl", ext: ".mxl", category: "Music & Notation", io: "Read / Write", engine: "export2-wasm", summary: "Compressed MusicXML ZIP bundle (META-INF/container.xml + score.musicxml) <-> MIDI, MusicXML, ABC & Piano-Roll PNG", sampleId: "sample-mxl" },
  { format: "abc", ext: ".abc", category: "Music & Notation", io: "Read / Write", engine: "export2-wasm", summary: "ABC Music Notation v2.1 text scores (multi-voice, chords, inline harmony, lyrics) <-> MIDI, MusicXML, LilyPond & WAV", sampleId: "sample-abc" },
  { format: "lilypond", ext: ".ly", category: "Music & Notation", io: "Read / Write", engine: "export2-wasm", summary: "GNU LilyPond engraving source (\\version, \\header, \\tempo, \\key, multi-staff) <-> MIDI, MusicXML, ABC & Piano-Roll SVG", sampleId: "sample-lilypond" },
  { format: "chordpro", ext: ".cho", category: "Music & Notation", io: "Read / Write", engine: "export2-wasm", summary: "ChordPro songbooks & lead sheets ({title:}, {key:}, {capo:}, [Cmaj7]lyrics): auto-voiced harmony -> MIDI, LRC/SRT & WAV", sampleId: "sample-chordpro" },
  { format: "rtttl", ext: ".rtttl", category: "Music & Notation", io: "Read / Write", engine: "export2-wasm", summary: "Nokia / embedded buzzer RTTTL ringtone melodies (Name:d=,o=,b=:notes) <-> MIDI, MML, ABC & polyphonic WAV synth", sampleId: "sample-rtttl" },
  { format: "mml", ext: ".mml", category: "Music & Notation", io: "Read / Write", engine: "export2-wasm", summary: "Music Macro Language multi-channel chiptune/FM sequences (t/l/o/v/notes) <-> MIDI, MusicXML, RTTTL & WAV", sampleId: "sample-mml" },
  { format: "midcsv", ext: ".midcsv", category: "Music & Notation", io: "Read / Write", engine: "export2-wasm", summary: "Midicsv structured tabular MIDI event stream for DAW scripting, music ML datasets & lossless MIDI roundtrip", sampleId: "sample-midcsv" },

  // 2D CAD, Technical Drawings, PCB Artwork & CAM (9)
  { format: "dxf", ext: ".dxf", category: "CAD, PCB & CAM", io: "Read / Write", engine: "export2-wasm", summary: "AutoCAD DXF 2D CAD drawings (lines, polylines, circles, arcs, layers, $INSUNITS) <-> G-Code, Gerber, STEP, SVG blueprint & 3D OBJ/STL", sampleId: "sample-dxf" },
  { format: "gcode", ext: ".gcode", category: "CAD, PCB & CAM", io: "Read / Write", engine: "export2-wasm", summary: "CNC / laser / plotter G-Code toolpaths (G0/G1/G2/G3, G20/G21, F/T): TSP rapid optimization, machining time, blueprint SVG & DXF", sampleId: "sample-gcode" },
  { format: "hpgl", ext: ".hpgl", category: "CAD, PCB & CAM", io: "Read / Write", engine: "export2-wasm", summary: "HP-GL/2 pen plotter vector toolpaths (PU/PD/SP/CI/EA/LB) for AxiDraw & vinyl cutters <-> DXF, G-Code & SVG", sampleId: "sample-dxf" },
  { format: "gerber", ext: ".gbr", category: "CAD, PCB & CAM", io: "Read / Write", engine: "export2-wasm", summary: "RS-274X / Gerber X2 PCB copper artwork (apertures, traces, flashed pads, G36/G37 pours) <-> KiCad, DXF, SVG & 3D PCB", sampleId: "sample-gerber" },
  { format: "excellon", ext: ".drl", category: "CAD, PCB & CAM", io: "Read / Write", engine: "export2-wasm", summary: "Excellon NC PCB drill & G85 routed slot files (M48 tool table, DRC min drill check) <-> Gerber, KiCad, G-Code & DXF", sampleId: "sample-excellon" },
  { format: "kicad-pcb", ext: ".kicad_pcb", category: "CAD, PCB & CAM", io: "Read / Write", engine: "export2-wasm", summary: "KiCad S-expression PCB layouts (F.Cu traces, vias, footprints, Edge.Cuts, panelization) <-> Gerber, Excellon, DXF & 3D STL/GLB", sampleId: "sample-kicad" },
  { format: "step", ext: ".step", category: "CAD, PCB & CAM", io: "Read / Write", engine: "export2-wasm", summary: "ISO 10303-21 STEP AP214 CAD geometry (points, edges, circles, polylines) <-> DXF, IGES, SVG blueprint & 3D meshes", sampleId: "sample-step" },
  { format: "iges", ext: ".igs", category: "CAD, PCB & CAM", io: "Read / Write", engine: "export2-wasm", summary: "ANSI / ISO IGES 5.3 fixed-width 80-column CAD exchange (lines, arcs, polylines, points) <-> DXF, STEP & G-Code", sampleId: "sample-iges" },
  { format: "dst", ext: ".dst", category: "CAD, PCB & CAM", io: "Read / Write", engine: "export2-wasm", summary: "Tajima DST binary embroidery stitch CAM (512-byte header + balanced-ternary stitches, thread changes) <-> DXF, SVG & G-Code", sampleId: "sample-dst" },

  // Scientific, Bioinformatics, Genomics & Molecular Structure (9)
  { format: "fasta", ext: ".fasta", category: "Scientific & Bio", io: "Read / Write", engine: "export2-wasm", summary: "FASTA DNA/RNA/protein sequences: IUPAC revcomp, transcribe, NCBI translate, GC% SVG profile & CSV/XLSX bridge", sampleId: "sample-fasta" },
  { format: "fastq", ext: ".fastq", category: "Scientific & Bio", io: "Read / Write", engine: "export2-wasm", summary: "FASTQ sequencing reads with Phred+33 quality scores, 5'/3' Q-trimming, quality filter & Q20/Q30 chart", sampleId: "sample-fastq" },
  { format: "genbank", ext: ".gbk", category: "Scientific & Bio", io: "Read / Write", engine: "export2-wasm", summary: "NCBI GenBank annotated flatfile (LOCUS, FEATURES, ORIGIN) <-> FASTA, GFF3, BED & tabular reports", sampleId: "sample-fasta" },
  { format: "gff3", ext: ".gff3", category: "Scientific & Bio", io: "Read / Write", engine: "export2-wasm", summary: "Generic Feature Format v3 / GTF genomic annotations with strand track SVG browser & BED conversion", sampleId: "sample-fasta" },
  { format: "bed", ext: ".bed", category: "Scientific & Bio", io: "Read / Write", engine: "export2-wasm", summary: "UCSC BED 0-based half-open genomic intervals <-> 1-based GFF3, BioVCF, CSV & XLSX tables", sampleId: "sample-fasta" },
  { format: "biovcf", ext: ".bio.vcf", category: "Scientific & Bio", io: "Read / Write", engine: "export2-wasm", summary: "Variant Call Format 4.2 SNP/INDEL records (auto-sniffed .vcf) with QUAL filtering & lollipop SVG plot", sampleId: "sample-biovcf" },
  { format: "pdb", ext: ".pdb", category: "Scientific & Bio", io: "Read / Write", engine: "export2-wasm", summary: "Protein Data Bank 3D atomic coordinates: CPK 3D SVG, HOH/HETATM strip, centering, FASTA & OBJ/STL mesh", sampleId: "sample-pdb" },
  { format: "mmcif", ext: ".cif", category: "Scientific & Bio", io: "Read / Write", engine: "export2-wasm", summary: "Macromolecular Crystallographic Information File (_atom_site loops) <-> PDB, SDF, FASTA & 3D meshes", sampleId: "sample-pdb" },
  { format: "sdf", ext: ".sdf", category: "Scientific & Bio", io: "Read / Write", engine: "export2-wasm", summary: "MDL V2000/V3000 Molecular Structure-Data File (atoms, bond orders, Euler ring count, <TAG> props) <-> PDB/mmCIF/OBJ/STL", sampleId: "sample-sdf" },

  // Geospatial, GIS, GPS Tracks & Cartography (9)
  { format: "geojson", ext: ".geojson", category: "Geospatial & GIS", io: "Read / Write", engine: "export2-wasm", summary: "RFC 7946 GeoJSON full read/write, RDP simplify, bbox clip, rewind, Mercator SVG/PNG map & CSV/XLSX bridge", sampleId: "sample-geojson" },
  { format: "geojsonl", ext: ".geojsonl", category: "Geospatial & GIS", io: "Read / Write", engine: "export2-wasm", summary: "RFC 8142 Newline-Delimited GeoJSON feature stream for Tippecanoe, QGIS & streaming GIS", sampleId: "sample-geojson" },
  { format: "kml", ext: ".kml", category: "Geospatial & GIS", io: "Read / Write", engine: "export2-wasm", summary: "OGC Google Earth KML 2.2 Placemarks, gx:Track, ExtendedData & Polygons with holes <-> GeoJSON/GPX/SVG", sampleId: "sample-kml" },
  { format: "kmz", ext: ".kmz", category: "Geospatial & GIS", io: "Read / Write", engine: "export2-wasm", summary: "DEFLATE-compressed Google Earth KMZ archive (doc.kml) inspect, merge & cross-convert", sampleId: "sample-kml" },
  { format: "gpx", ext: ".gpx", category: "Geospatial & GIS", io: "Read / Write", engine: "export2-wasm", summary: "GPS Exchange Format 1.1 tracks, routes, waypoints, elevation & timestamps (Strava/Garmin/Apple Watch)", sampleId: "sample-gpx" },
  { format: "topojson", ext: ".topojson", category: "Geospatial & GIS", io: "Read / Write", engine: "export2-wasm", summary: "Quantized delta-encoded shared-arc TopoJSON v1 topology decoder & encoder", sampleId: "sample-geojson" },
  { format: "wkt", ext: ".wkt", category: "Geospatial & GIS", io: "Read / Write", engine: "export2-wasm", summary: "OGC Simple Features Well-Known Text & PostGIS EWKT (SRID=4326) geometry interchange", sampleId: "sample-geojson" },
  { format: "polyline", ext: ".polyline", category: "Geospatial & GIS", io: "Read / Write", engine: "export2-wasm", summary: "Google / Mapbox / Strava Encoded Polyline5 (1e5 precision) route decoder & encoder", sampleId: "sample-gpx" },
  { format: "shp", ext: ".shp", category: "Geospatial & GIS", io: "Read / Write", engine: "export2-wasm", summary: "ESRI Binary Shapefile 2D & 3D Z geometry (PointZ/PolyLineZ/PolygonZ + MultiPolygon) pure-Rust codec", sampleId: "sample-geojson" },

  // Localization, Config, Calendar & Contacts (11)
  { format: "xcstrings", ext: ".xcstrings", category: "Localization & Config", io: "Read / Write", engine: "export2-wasm", summary: "Apple Xcode String Catalog JSON multi-locale inspect, placeholder audit, merge & cross-export", sampleId: "sample-xcstrings" },
  { format: "strings", ext: ".strings", category: "Localization & Config", io: "Read / Write", engine: "export2-wasm", summary: "Apple iOS/macOS Localizable.strings <-> xcstrings, Android XML, Flutter ARB, PO & XLSX", sampleId: "sample-xcstrings" },
  { format: "android-xml", ext: ".android.xml", category: "Localization & Config", io: "Read / Write", engine: "export2-wasm", summary: "Android strings.xml resource catalog with apostrophe escaping & placeholder normalization", sampleId: "sample-xcstrings" },
  { format: "arb", ext: ".arb", category: "Localization & Config", io: "Read / Write", engine: "export2-wasm", summary: "Flutter Application Resource Bundle (@@locale + @key descriptions) <-> iOS/Android/XLSX", sampleId: "sample-xcstrings" },
  { format: "po", ext: ".po", category: "Localization & Config", io: "Read / Write", engine: "export2-wasm", summary: "GNU Gettext PO/POT translation catalog (msgid/msgstr/msgctxt) <-> XLIFF, xcstrings & CSV", sampleId: "sample-xcstrings" },
  { format: "xliff", ext: ".xliff", category: "Localization & Config", io: "Read / Write", engine: "export2-wasm", summary: "OASIS XLIFF 1.2 / 2.0 localization interchange XML for TMS & translator workflows", sampleId: "sample-xcstrings" },
  { format: "properties", ext: ".properties", category: "Localization & Config", io: "Read / Write", engine: "export2-wasm", summary: "Java / JVM .properties resource bundle <-> .env, .ini, JSON, YAML & CSV", sampleId: "sample-env" },
  { format: "ini", ext: ".ini", category: "Localization & Config", io: "Read / Write", engine: "export2-wasm", summary: "Sectioned INI/CFG application config <-> .env, .properties, TOML, YAML & JSON", sampleId: "sample-env" },
  { format: "env", ext: ".env", category: "Localization & Config", io: "Read / Write", engine: "export2-wasm", summary: "Dotenv config with token-boundary secret detection & one-click REDACTED scrubbing", sampleId: "sample-env" },
  { format: "ics", ext: ".ics", category: "Localization & Config", io: "Read / Write", engine: "export2-wasm", summary: "RFC 5545 iCalendar VEVENT schedule (RRULE + TZID) <-> CSV, XLSX, JSON, Markdown & PDF", sampleId: "sample-ics" },
  { format: "vcf", ext: ".vcf", category: "Localization & Config", io: "Read / Write", engine: "export2-wasm", summary: "RFC 6350 vCard contacts directory <-> CSV, XLSX, JSON, Markdown & PDF", sampleId: "sample-xcstrings" },

  // Data & Spreadsheets (9)
  { format: "csv", ext: ".csv", category: "Data & Spreadsheets", io: "Read / Write", engine: "export2-wasm", summary: "RFC 4180 CSV schema inference, PII redaction, filter/sort/dedupe -> XLSX, SQL, JSONL & PNG", sampleId: "sample-csv" },
  { format: "tsv", ext: ".tsv", category: "Data & Spreadsheets", io: "Read / Write", engine: "export2-wasm", summary: "Tab-separated values tabular data <-> CSV, XLSX, JSON, YAML, TOML & Markdown", sampleId: "sample-csv" },
  { format: "xlsx", ext: ".xlsx", category: "Data & Spreadsheets", io: "Read / Write", engine: "export2-wasm", summary: "Pure-Rust Excel OOXML workbook (DEFLATE ZIP + sharedStrings) multi-sheet inspect, explode & write", sampleId: "sample-csv" },
  { format: "jsondata", ext: ".json", category: "Data & Spreadsheets", io: "Read / Write", engine: "export2-wasm", summary: "Structured JSON arrays & records with type inference -> CSV, XLSX, YAML, TOML, SQL & HTML", sampleId: "sample-csv" },
  { format: "jsonl", ext: ".jsonl", category: "Data & Spreadsheets", io: "Read / Write", engine: "export2-wasm", summary: "Newline-delimited JSON (NDJSON) streaming record feed <-> CSV, XLSX, YAML & SQL", sampleId: "sample-csv" },
  { format: "yaml", ext: ".yaml", category: "Data & Spreadsheets", io: "Read / Write", engine: "export2-wasm", summary: "Structured YAML datasets & configs <-> JSON, TOML, CSV, XLSX & Markdown tables", sampleId: "sample-csv" },
  { format: "toml", ext: ".toml", category: "Data & Spreadsheets", io: "Read / Write", engine: "export2-wasm", summary: "Pure-Rust TOML configs & [[table]] arrays <-> JSON, YAML, CSV & SQL", sampleId: "sample-csv" },
  { format: "xmldata", ext: ".xml", category: "Data & Spreadsheets", io: "Read / Write", engine: "export2-wasm", summary: "Structured XML record collections <-> CSV, XLSX, JSON, YAML & SQL", sampleId: "sample-csv" },
  { format: "sql", ext: ".sql", category: "Data & Spreadsheets", io: "Read / Write", engine: "export2-wasm", summary: "Inferred SQL CREATE TABLE + INSERT INTO batch script <-> CSV, XLSX, JSON & Markdown", sampleId: "sample-csv" },

  // Documents & Office (5 new + PDF upgraded)
  { format: "markdown", ext: ".md", category: "Documents & Office", io: "Read / Write", engine: "export2-wasm", summary: "Markdown AST -> multi-page PDF, EPUB 3.0, DOCX, PPTX, HTML, RTF & PNG preview", sampleId: "sample-md" },
  { format: "docx", ext: ".docx", category: "Documents & Office", io: "Read / Write", engine: "export2-wasm", summary: "Microsoft Word OOXML inspect, in-place image slimming, explode & cross-convert", sampleId: "sample-md" },
  { format: "pptx", ext: ".pptx", category: "Documents & Office", io: "Read / Write", engine: "export2-wasm", summary: "PowerPoint deck slide inspect, in-place media slimming, explode & PDF/Markdown export", sampleId: "sample-md" },
  { format: "epub", ext: ".epub", category: "Documents & Office", io: "Read / Write", engine: "export2-wasm", summary: "EPUB 3.0 e-book chapters/OPF inspect, media slimming & PDF/Markdown/HTML export", sampleId: "sample-md" },
  { format: "rtf", ext: ".rtf", category: "Documents & Office", io: "Read / Write", engine: "export2-wasm", summary: "Rich Text Format Unicode parser/writer <-> Markdown, HTML, DOCX, EPUB & PDF", sampleId: "sample-md" },

  // Photo & Camera RAW (6)
  { format: "avif", ext: ".avif", category: "Photo & Camera RAW", io: "Read / Write", engine: "export2-wasm", summary: "AV1 Image File Format with EXIF/ICC inspect & compact web output", sampleId: "sample-dng" },
  { format: "jxl", ext: ".jxl", category: "Photo & Camera RAW", io: "Read / Write", engine: "export2-wasm", summary: "JPEG XL next-gen archival & web photo format", sampleId: "sample-dng" },
  { format: "dng", ext: ".dng", category: "Photo & Camera RAW", io: "Read / Write", engine: "export2-wasm", summary: "Adobe Digital Negative Camera RAW (Bayer CFA demosaic, EXIF/GPS & RGB DNG write)", sampleId: "sample-dng" },
  { format: "cr2", ext: ".cr2", category: "Photo & Camera RAW", io: "Read Only", engine: "macOS sips / WASM", summary: "Canon RAW v2 EXIF/GPS inspection, preview decode & RAW develop", sampleId: "sample-dng" },
  { format: "nef", ext: ".nef", category: "Photo & Camera RAW", io: "Read Only", engine: "macOS sips / WASM", summary: "Nikon Electronic Format RAW EXIF/GPS inspection & RAW develop", sampleId: "sample-dng" },
  { format: "arw", ext: ".arw", category: "Photo & Camera RAW", io: "Read Only", engine: "macOS sips / WASM", summary: "Sony Alpha RAW EXIF/GPS inspection & RAW develop", sampleId: "sample-dng" },

  // Raster & HDR (20)
  { format: "png", ext: ".png", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Lossless RGBA raster with alpha & shader ops", sampleId: "sample-png" },
  { format: "webp", ext: ".webp", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Modern web raster with Target-Size KB optimization", sampleId: "sample-png" },
  { format: "jpeg", ext: ".jpg", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Tunable-quality photographic raster", sampleId: "sample-png" },
  { format: "gif", ext: ".gif", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Looping animations & 1-to-N frame explode", sampleId: "sample-png" },
  { format: "apng", ext: ".apng", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Full-alpha lossless Animated PNG (acTL/fcTL/fdAT)", sampleId: "sample-png" },
  { format: "bmp", ext: ".bmp", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "24/32-bit Windows Bitmap", sampleId: "sample-png" },
  { format: "qoi", ext: ".qoi", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Quite OK Image ultra-fast lossless game raster", sampleId: "sample-png" },
  { format: "ppm", ext: ".ppm", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Netpbm P6 binary raster for Unix graphics pipes", sampleId: "sample-png" },
  { format: "ff", ext: ".ff", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Farbfeld 16-bit big-endian lossless RGBA image", sampleId: "sample-png" },
  { format: "pgm", ext: ".pgm", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Netpbm P5/P2 8-bit grayscale pixmap", sampleId: "sample-png" },
  { format: "pbm", ext: ".pbm", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Netpbm P4/P1 1-bit monochrome bitmap", sampleId: "sample-png" },
  { format: "xbm", ext: ".xbm", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "X11 C-header 1-bit cursor & icon bitmap", sampleId: "sample-xbm" },
  { format: "xpm", ext: ".xpm", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "X11 XPM3 C-array indexed color pixmap", sampleId: "sample-xbm" },
  { format: "sgi", ext: ".sgi", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Silicon Graphics planar RGB workstation raster", sampleId: "sample-png" },
  { format: "ras", ext: ".ras", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Sun Raster 24-bit classic workstation image", sampleId: "sample-png" },
  { format: "hdr", ext: ".hdr", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Radiance RGBE 32-bit float HDRI with ACES/AgX tonemap", sampleId: "sample-hdr" },
  { format: "tiff", ext: ".tiff", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Studio print & archival RGBA TIFF", sampleId: "sample-png" },
  { format: "tga", ext: ".tga", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Truevision TGA game engine texture", sampleId: "sample-png" },
  { format: "ico", ext: ".ico", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Multi-res favicon bundle (16..256px)", sampleId: "sample-png" },
  { format: "cur", ext: ".cur", category: "Raster & HDR", io: "Read / Write", engine: "export2-wasm", summary: "Mouse cursor with center hotspot & PNG payload", sampleId: "sample-xbm" },

  // Apple & macOS (9)
  { format: "heic", ext: ".heic", category: "Apple & macOS", io: "Read / Write", engine: "macOS sips / WASM", summary: "Apple HEIF/HEIC image (native sips on macOS + ISOBMFF)", sampleId: "sample-png" },
  { format: "jp2", ext: ".jp2", category: "Apple & macOS", io: "Read / Write", engine: "macOS sips / WASM", summary: "JPEG 2000 archival image (native sips on macOS)", sampleId: "sample-png" },
  { format: "icns", ext: ".icns", category: "Apple & macOS", io: "Read / Write", engine: "export2-wasm", summary: "Multi-res macOS app icon bundle (128..512px)", sampleId: "sample-png" },
  { format: "usdz", ext: ".usdz", category: "Apple & macOS", io: "Write Only", engine: "export2-wasm", summary: "Apple AR Quick Look / VisionOS 64-byte aligned USDZ", sampleId: "sample-glb" },
  { format: "swiftui", ext: ".swift", category: "Apple & macOS", io: "Write Only", engine: "export2-wasm", summary: "Apple SwiftUI Shape path struct", sampleId: "sample-svg" },
  { format: "plist", ext: ".plist", category: "Apple & macOS", io: "Write Only", engine: "export2-wasm", summary: "Apple XML Property List metadata & swatch manifest", sampleId: "sample-ase" },
  { format: "xcassets", ext: ".xcassets.json", category: "Apple & macOS", io: "Write Only", engine: "export2-wasm", summary: "Xcode Asset Catalog Contents.json (1x/2x/3x or sRGB Color Set)", sampleId: "sample-ase" },
  { format: "caf", ext: ".caf", category: "Apple & macOS", io: "Read / Write", engine: "export2-wasm", summary: "Apple Core Audio Format linear PCM container", sampleId: "sample-caf" },
  { format: "m4a", ext: ".m4a", category: "Apple & macOS", io: "Read / Write", engine: "macOS afconvert / WASM", summary: "Apple AAC / Core Audio M4A container", sampleId: "sample-caf" },

  // GPU & VFX (6)
  { format: "exr", ext: ".exr", category: "GPU & VFX", io: "Read / Write", engine: "export2-wasm", summary: "OpenEXR 2.0 32-bit float scanline VFX compositing raster", sampleId: "sample-hdr" },
  { format: "fits", ext: ".fits", category: "GPU & VFX", io: "Read / Write", engine: "export2-wasm", summary: "NASA FITS 16-bit scientific & astrophotography raster", sampleId: "sample-fits" },
  { format: "pcx", ext: ".pcx", category: "GPU & VFX", io: "Read / Write", engine: "export2-wasm", summary: "ZSoft PCX 24-bit RLE retro & industrial raster", sampleId: "sample-png" },
  { format: "dds", ext: ".dds", category: "GPU & VFX", io: "Read / Write", engine: "export2-wasm", summary: "DirectDraw Surface RGBA8 GPU texture container", sampleId: "sample-png" },
  { format: "ktx2", ext: ".ktx2", category: "GPU & VFX", io: "Read / Write", engine: "export2-wasm", summary: "Khronos Texture 2.0 (WebGPU / Three.js / glTF)", sampleId: "sample-png" },
  { format: "glsl", ext: ".glsl", category: "GPU & VFX", io: "Write Only", engine: "export2-wasm", summary: "WebGL / GLSL 3.00 fragment shader with palette uniforms", sampleId: "sample-ase" },

  // Audio & MIDI (5)
  { format: "wav", ext: ".wav", category: "Audio & MIDI", io: "Read / Write", engine: "export2-wasm", summary: "PCM 8/16/24/32-bit WAV + 7 DSP ops, Waveform & Spectrogram", sampleId: "sample-wav" },
  { format: "aiff", ext: ".aiff", category: "Audio & MIDI", io: "Read / Write", engine: "export2-wasm", summary: "Apple Audio Interchange File Format (big-endian PCM)", sampleId: "sample-wav" },
  { format: "au", ext: ".au", category: "Audio & MIDI", io: "Read / Write", engine: "export2-wasm", summary: "Sun/Unix NeXT .au uncompressed studio audio container", sampleId: "sample-wav" },
  { format: "flac", ext: ".flac", category: "Audio & MIDI", io: "Read / Write", engine: "macOS afconvert / WASM", summary: "FLAC lossless audio (STREAMINFO + afconvert on macOS)", sampleId: "sample-wav" },
  { format: "mp3", ext: ".mp3", category: "Audio & MIDI", io: "Read / Write", engine: "VideoToolbox / FFmpeg / WASM", summary: "MPEG Layer III audio (pure-Rust header inspect + native transcode)", sampleId: "sample-wav" },
  { format: "ogg", ext: ".ogg", category: "Audio & MIDI", io: "Read / Write", engine: "VideoToolbox / FFmpeg / WASM", summary: "Ogg Vorbis audio (pure-Rust header inspect + native transcode)", sampleId: "sample-wav" },
  { format: "opus", ext: ".opus", category: "Audio & MIDI", io: "Read / Write", engine: "VideoToolbox / FFmpeg / WASM", summary: "Ogg Opus ultra-efficient voice & web audio", sampleId: "sample-wav" },

  // Video & Streaming (13)
  { format: "mp4", ext: ".mp4", category: "Video & Streaming", io: "Read / Write", engine: "VideoToolbox / FFmpeg / WASM", summary: "ISOBMFF MP4: pure-Rust inspect + faststart remux + HW H.264/HEVC/AV1", sampleId: "sample-y4m" },
  { format: "mov", ext: ".mov", category: "Video & Streaming", io: "Read / Write", engine: "VideoToolbox / FFmpeg / WASM", summary: "Apple QuickTime MOV: ProRes 422 / HEVC / lossless zero-copy remux", sampleId: "sample-y4m" },
  { format: "mkv", ext: ".mkv", category: "Video & Streaming", io: "Read / Write", engine: "VideoToolbox / FFmpeg / WASM", summary: "Matroska EBML multi-track video/audio/subtitle + instant MKV->MP4 copy", sampleId: "sample-y4m" },
  { format: "webm", ext: ".webm", category: "Video & Streaming", io: "Read / Write", engine: "VideoToolbox / FFmpeg / WASM", summary: "Open web VP9/AV1 + Opus video container", sampleId: "sample-y4m" },
  { format: "avi", ext: ".avi", category: "Video & Streaming", io: "Read / Write", engine: "export2-wasm", summary: "RIFF AVI pure-Rust MJPEG muxer/demuxer + container inspect", sampleId: "sample-y4m" },
  { format: "m4v", ext: ".m4v", category: "Video & Streaming", io: "Read / Write", engine: "VideoToolbox / FFmpeg / WASM", summary: "Apple M4V ISOBMFF container with pure-Rust faststart", sampleId: "sample-y4m" },
  { format: "3gp", ext: ".3gp", category: "Video & Streaming", io: "Read / Write", engine: "VideoToolbox / FFmpeg / WASM", summary: "3GPP mobile video container", sampleId: "sample-y4m" },
  { format: "flv", ext: ".flv", category: "Video & Streaming", io: "Read / Write", engine: "VideoToolbox / FFmpeg / WASM", summary: "Flash Video tag-stream inspection & instant remux to MP4", sampleId: "sample-y4m" },
  { format: "ts", ext: ".ts", category: "Video & Streaming", io: "Read / Write", engine: "VideoToolbox / FFmpeg / WASM", summary: "Broadcast MPEG-TS 188-byte packet inspect & zero-copy remux", sampleId: "sample-y4m" },
  { format: "ogv", ext: ".ogv", category: "Video & Streaming", io: "Read / Write", engine: "VideoToolbox / FFmpeg / WASM", summary: "Ogg Theora open video inspection & transcode", sampleId: "sample-y4m" },
  { format: "y4m", ext: ".y4m", category: "Video & Streaming", io: "Read / Write", engine: "export2-wasm", summary: "YUV4MPEG2 raw video stream (100% pure-Rust encode/decode + filters)", sampleId: "sample-y4m" },
  { format: "mjpeg", ext: ".mjpeg", category: "Video & Streaming", io: "Read / Write", engine: "export2-wasm", summary: "Motion JPEG frame stream (100% pure-Rust encode/decode + contact sheets)", sampleId: "sample-y4m" },
  { format: "m3u8", ext: ".m3u8", category: "Video & Streaming", io: "Read / Write", engine: "export2-wasm", summary: "HLS / VLC M3U8 adaptive playlist inspector & generator", sampleId: "sample-y4m" },

  // Subtitles & Lyrics (10)
  { format: "srt", ext: ".srt", category: "Subtitles & Lyrics", io: "Read / Write", engine: "export2-wasm", summary: "SubRip captions: shift, speed sync, SDH clean, 42-char wrap & convert", sampleId: "sample-srt" },
  { format: "vtt", ext: ".vtt", category: "Subtitles & Lyrics", io: "Read / Write", engine: "export2-wasm", summary: "HTML5 WebVTT video text tracks with speaker voice tags", sampleId: "sample-srt" },
  { format: "ass", ext: ".ass", category: "Subtitles & Lyrics", io: "Read / Write", engine: "export2-wasm", summary: "Advanced SubStation Alpha styled captions (fonts, colors, outlines)", sampleId: "sample-srt" },
  { format: "ssa", ext: ".ssa", category: "Subtitles & Lyrics", io: "Read / Write", engine: "export2-wasm", summary: "SubStation Alpha v4 timed dialogue script", sampleId: "sample-srt" },
  { format: "sbv", ext: ".sbv", category: "Subtitles & Lyrics", io: "Read / Write", engine: "export2-wasm", summary: "YouTube SubViewer captions import & export", sampleId: "sample-srt" },
  { format: "sub", ext: ".sub", category: "Subtitles & Lyrics", io: "Read / Write", engine: "export2-wasm", summary: "MicroDVD frame-based subtitles with FPS conversion", sampleId: "sample-srt" },
  { format: "lrc", ext: ".lrc", category: "Subtitles & Lyrics", io: "Read / Write", engine: "export2-wasm", summary: "Synchronized LRC song lyrics for VLC & music players", sampleId: "sample-srt" },
  { format: "ttml", ext: ".ttml", category: "Subtitles & Lyrics", io: "Read / Write", engine: "export2-wasm", summary: "W3C / Netflix DFXP TTML XML broadcast timed text", sampleId: "sample-srt" },
  { format: "scc", ext: ".scc", category: "Subtitles & Lyrics", io: "Read / Write", engine: "export2-wasm", summary: "Broadcast CEA-608 Scenarist Closed Captions with odd-parity hex", sampleId: "sample-srt" },
  { format: "subjson", ext: ".sub.json", category: "Subtitles & Lyrics", io: "Read / Write", engine: "export2-wasm", summary: "Structured JSON timed cues + HTML transcript & SVG timeline", sampleId: "sample-srt" },

  // Palettes & LUTs (4)
  { format: "ase", ext: ".ase", category: "Palettes & LUTs", io: "Read / Write", engine: "export2-wasm", summary: "Adobe Swatch Exchange binary palette (extract or convert)", sampleId: "sample-ase" },
  { format: "gpl", ext: ".gpl", category: "Palettes & LUTs", io: "Read / Write", engine: "export2-wasm", summary: "GIMP / Inkscape / Krita text swatch palette", sampleId: "sample-ase" },
  { format: "aco", ext: ".aco", category: "Palettes & LUTs", io: "Read / Write", engine: "export2-wasm", summary: "Adobe Photoshop binary color swatch file", sampleId: "sample-ase" },
  { format: "cube", ext: ".cube", category: "Palettes & LUTs", io: "Read / Write", engine: "export2-wasm", summary: "Adobe/Resolve 3D LUT (inspect or bake pipeline ops into 17^3 LUT)", sampleId: "sample-png" },

  // Design & Print (7)
  { format: "psd", ext: ".psd", category: "Design & Print", io: "Read Only", engine: "export2-wasm", summary: "Photoshop layered documents, selective strip & 1-to-N explode" },
  { format: "pdf", ext: ".pdf", category: "Design & Print", io: "Write Only", engine: "Clipen WASM", summary: "Prepress PDF-1.4 & multi-tile studio contact sheets", sampleId: "sample-svg" },
  { format: "eps", ext: ".eps", category: "Design & Print", io: "Write Only", engine: "export2-wasm", summary: "Encapsulated PostScript Level 2 print handoff", sampleId: "sample-png" },
  { format: "ps", ext: ".ps", category: "Design & Print", io: "Write Only", engine: "export2-wasm", summary: "Standalone PostScript Level 2 print document", sampleId: "sample-png" },
  { format: "tokens", ext: ".tokens.json", category: "Design & Print", io: "Write Only", engine: "export2-wasm", summary: "W3C DTCG Design Tokens extracted from any asset", sampleId: "sample-ase" },
  { format: "css", ext: ".css", category: "Design & Print", io: "Write Only", engine: "export2-wasm", summary: "CSS :root custom properties & sprite sheet classes", sampleId: "sample-ase" },
  { format: "datauri", ext: ".uri.txt", category: "Design & Print", io: "Write Only", engine: "export2-wasm", summary: "Inline Base64 data:<mime>;base64,... string", sampleId: "sample-svg" },

  // Vector & Code (10)
  { format: "svg", ext: ".svg", category: "Vector & Code", io: "Read / Write", engine: "export2-wasm", summary: "Group strip/flatten, recolor, Bezier trace & waveform bridge", sampleId: "sample-svg" },
  { format: "ai", ext: ".ai", category: "Vector & Code", io: "Read / Write", engine: "Clipen WASM", summary: "Adobe Illustrator vector import & export", sampleId: "sample-svg" },
  { format: "tsx", ext: ".tsx", category: "Vector & Code", io: "Write Only", engine: "export2-wasm", summary: "Typed React SVGProps<SVGSVGElement> icon component", sampleId: "sample-svg" },
  { format: "vue", ext: ".vue", category: "Vector & Code", io: "Write Only", engine: "export2-wasm", summary: "Typed Vue 3 <script setup lang=\"ts\"> icon component", sampleId: "sample-svg" },
  { format: "svelte", ext: ".svelte", category: "Vector & Code", io: "Write Only", engine: "export2-wasm", summary: "Typed Svelte 5 $props() icon component", sampleId: "sample-svg" },
  { format: "vectordrawable", ext: ".vd.xml", category: "Vector & Code", io: "Write Only", engine: "export2-wasm", summary: "Android VectorDrawable XML resource", sampleId: "sample-svg" },
  { format: "tres", ext: ".tres", category: "Vector & Code", io: "Write Only", engine: "export2-wasm", summary: "Godot 4 AtlasTexture sprite resource manifest", sampleId: "sample-png" },

  // Motion & Web (6)
  { format: "lottie", ext: ".json", category: "Motion & Web", io: "Read / Write", engine: "export2-wasm", summary: "Bodymovin Lottie JSON recolor, strip, compact & audio EQ", sampleId: "sample-lottie" },
  { format: "dotlottie", ext: ".lottie", category: "Motion & Web", io: "Read / Write", engine: "export2-wasm", summary: "Zipped dotLottie v1 container (manifest + animations)", sampleId: "sample-lottie" },
  { format: "smil", ext: ".smil.svg", category: "Motion & Web", io: "Write Only", engine: "export2-wasm", summary: "Zero-JS declarative SMIL animated SVG", sampleId: "sample-svg" },
  { format: "html", ext: ".html", category: "Motion & Web", io: "Write Only", engine: "export2-wasm", summary: "Self-contained Base64 single-file HTML preview card", sampleId: "sample-png" },
  { format: "ascii", ext: ".txt", category: "Motion & Web", io: "Write Only", engine: "export2-wasm", summary: "Luminance-mapped monospace ASCII art text", sampleId: "sample-png" },
  { format: "ansi", ext: ".ans", category: "Motion & Web", io: "Write Only", engine: "export2-wasm", summary: "24-bit TrueColor Unicode half-block terminal art", sampleId: "sample-png" },

  // 3D & CNC (20)
  { format: "glb", ext: ".glb", category: "3D & CNC", io: "Read / Write", engine: "export2-wasm", summary: "Binary glTF 2.0 scenes, PBR materials & animations", sampleId: "sample-glb" },
  { format: "gltf", ext: ".gltf", category: "3D & CNC", io: "Read / Write", engine: "export2-wasm", summary: "JSON glTF 2.0 with embedded buffers", sampleId: "sample-glb" },
  { format: "ply", ext: ".ply", category: "3D & CNC", io: "Read / Write", engine: "export2-wasm", summary: "ASCII & Binary 3D scan / point-cloud mesh", sampleId: "sample-ply" },
  { format: "off", ext: ".off", category: "3D & CNC", io: "Read / Write", engine: "export2-wasm", summary: "Object File Format academic/CAD mesh", sampleId: "sample-ply" },
  { format: "xyz", ext: ".xyz", category: "3D & CNC", io: "Read / Write", engine: "export2-wasm", summary: "ASCII XYZ LiDAR point cloud triangulated to 3D mesh", sampleId: "sample-pcd" },
  { format: "pcd", ext: ".pcd", category: "3D & CNC", io: "Read / Write", engine: "export2-wasm", summary: "Point Cloud Library v0.7 LiDAR & photogrammetry scan", sampleId: "sample-pcd" },
  { format: "dae", ext: ".dae", category: "3D & CNC", io: "Write Only", engine: "export2-wasm", summary: "COLLADA 1.4.1 XML interchange for SketchUp / Blender / Gazebo", sampleId: "sample-glb" },
  { format: "x3d", ext: ".x3d", category: "3D & CNC", io: "Write Only", engine: "export2-wasm", summary: "Web3D Consortium ISO X3D XML 3D scene", sampleId: "sample-glb" },
  { format: "wrl", ext: ".wrl", category: "3D & CNC", io: "Write Only", engine: "export2-wasm", summary: "VRML97 IndexedFaceSet 3D interchange & KiCad/ECAD", sampleId: "sample-glb" },
  { format: "obj", ext: ".obj", category: "3D & CNC", io: "Read / Write", engine: "export2-wasm", summary: "Wavefront OBJ mesh interchange", sampleId: "sample-glb" },
  { format: "stl", ext: ".stl", category: "3D & CNC", io: "Read / Write", engine: "export2-wasm", summary: "Binary STL watertight 3D printing mesh", sampleId: "sample-glb" },
  { format: "fbx", ext: ".fbx", category: "3D & CNC", io: "Write Only", engine: "export2-wasm", summary: "Autodesk FBX 7.4 ASCII mesh for Maya / Unreal / Unity", sampleId: "sample-glb" },
  { format: "mjcf", ext: ".mjcf", category: "3D & CNC", io: "Write Only", engine: "export2-wasm", summary: "MuJoCo robotics XML scene with inline mesh buffers", sampleId: "sample-ply" },
  { format: "scad", ext: ".scad", category: "3D & CNC", io: "Write Only", engine: "export2-wasm", summary: "OpenSCAD polyhedron script for parametric makers", sampleId: "sample-ply" },
  { format: "3mf", ext: ".3mf", category: "3D & CNC", io: "Write Only", engine: "Sculta WASM", summary: "3D Manufacturing Format slicer package", sampleId: "sample-glb" },
  { format: "usda", ext: ".usda", category: "3D & CNC", io: "Write Only", engine: "Hullyeah WASM", summary: "OpenUSD ASCII scene with UCX collision hulls", sampleId: "sample-glb" },
  { format: "tscn", ext: ".tscn", category: "3D & CNC", io: "Write Only", engine: "Hullyeah WASM", summary: "Godot 4 scene resource", sampleId: "sample-glb" },

  // Fonts (3)
  { format: "ttf", ext: ".ttf", category: "Fonts", io: "Read Only", engine: "export2-wasm", summary: "TrueType SFNT inspection, specimen SVG/PNG, WOFF, Vue & 3D", sampleId: "sample-ttf" },
  { format: "otf", ext: ".otf", category: "Fonts", io: "Read Only", engine: "export2-wasm", summary: "OpenType SFNT inspection & glyph specimen rendering", sampleId: "sample-ttf" },
  { format: "woff", ext: ".woff", category: "Fonts", io: "Read / Write", engine: "export2-wasm", summary: "Web Open Font Format 1.0 web font repack & inspection", sampleId: "sample-ttf" },
];

const CATEGORIES = [
  "All",
  "Automotive, Robotics & IoT",
  "Game Dev & Voxels",
  "Healthcare & Medical",
  "AI, ML & Datasets",
  "Academic & Knowledge Graphs",
  "Cloud, DevOps & Schemas",
  "Finance, Accounting & Banking",
  "Security & PKI",
  "Networking & Packets",
  "Logs & Telemetry",
  "Email, Feeds & Web",
  "Archives & Packages",
  "Music & Notation",
  "CAD, PCB & CAM",
  "Scientific & Bio",
  "Geospatial & GIS",
  "Localization & Config",
  "Data & Spreadsheets",
  "Documents & Office",
  "Photo & Camera RAW",
  "Video & Streaming",
  "Subtitles & Lyrics",
  "Apple & macOS",
  "Raster & HDR",
  "GPU & VFX",
  "Audio & MIDI",
  "Palettes & LUTs",
  "Design & Print",
  "Vector & Code",
  "Motion & Web",
  "3D & CNC",
  "Fonts",
] as const;

export function FormatMatrixModal({
  open,
  onClose,
  onTryFormat,
}: {
  open: boolean;
  onClose: () => void;
  onTryFormat: (entry: FormatMatrixEntry) => void;
}) {
  const [query, setQuery] = useState("");
  const [cat, setCat] = useState<(typeof CATEGORIES)[number]>("All");

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return FORMAT_MATRIX.filter((item) => {
      if (cat !== "All" && item.category !== cat) return false;
      if (!q) return true;
      return `${item.format} ${item.ext} ${item.category} ${item.engine} ${item.summary}`
        .toLowerCase()
        .includes(q);
    });
  }, [query, cat]);

  if (!open) return null;

  return (
    <div
      className="cmdk-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label={`Export² ${FORMAT_MATRIX.length}-Format Compatibility Matrix`}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="fmatrix-panel">
        <div className="fmatrix-head">
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <SparklesIcon size={15} style={{ color: "var(--e2-accent)" }} />
            <span style={{ fontWeight: 650, fontSize: 14 }}>
              Any-to-Any Format Matrix
            </span>
            <Badge tone="accent">{FORMAT_MATRIX.length} formats</Badge>
            <Badge tone="ok">4 WASM + Native HW</Badge>
          </div>
          <Button variant="ghost" size="icon" aria-label="Close matrix" onClick={onClose}>
            <CloseIcon size={14} />
          </Button>
        </div>

        <div className="fmatrix-toolbar">
          <Input
            autoFocus
            value={query}
            placeholder={`Filter ${FORMAT_MATRIX.length} formats (e.g. mp4, srt, heic, glb, lottie, wav)…`}
            onChange={(e) => setQuery(e.target.value)}
            style={{ width: 290, height: 28, fontSize: 12 }}
          />
          <div className="fmatrix-cats" role="tablist" aria-label="Format categories">
            {CATEGORIES.map((c) => (
              <button
                key={c}
                type="button"
                role="tab"
                aria-selected={cat === c}
                className={`rule-tab-chip ${cat === c ? "active" : ""}`}
                onClick={() => setCat(c)}
              >
                {c}
              </button>
            ))}
          </div>
        </div>

        <div className="fmatrix-grid">
          {filtered.length === 0 ? (
            <div
              style={{
                gridColumn: "1 / -1",
                display: "flex",
                flexDirection: "column",
                alignItems: "center",
                justifyContent: "center",
                gap: 8,
                padding: "36px 16px",
                color: "var(--e2-ink-muted)",
              }}
            >
              <span>No formats match &ldquo;{query}&rdquo; in {cat}.</span>
              <Button
                size="sm"
                onClick={() => {
                  setQuery("");
                  setCat("All");
                }}
              >
                Reset filter
              </Button>
            </div>
          ) : (
            filtered.map((item) => (
              <div key={item.format} className="fmatrix-card">
                <div className="fmatrix-card-top">
                  <div style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                    <span className="mono" style={{ fontWeight: 700, fontSize: 12.5 }}>
                      {item.format.toUpperCase()}
                    </span>
                    <span className="mono" style={{ fontSize: 11, color: "var(--e2-ink-muted)" }}>
                      {item.ext}
                    </span>
                  </div>
                  <Badge tone={item.io === "Read / Write" ? "ok" : "neutral"}>{item.io}</Badge>
                </div>
                <p className="fmatrix-desc">{item.summary}</p>
                <div className="fmatrix-card-foot">
                  <Badge tone={item.engine === "export2-wasm" ? "accent" : "neutral"}>
                    {item.engine}
                  </Badge>
                  {item.sampleId && (
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        onTryFormat(item);
                        onClose();
                      }}
                    >
                      Try
                    </Button>
                  )}
                </div>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
