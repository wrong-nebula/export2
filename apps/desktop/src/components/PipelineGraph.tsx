import { Badge, Button } from "@export2/ui";
import type {
  FanoutBranch,
  Format,
  Operation,
  PipelineStep,
  PreviewResponse,
  QueuedAsset,
  WhenTriggers,
} from "../types";
import { EyeIcon, EyeOffIcon, LayersIcon, SparklesIcon } from "./Icons";

function summarizeOp(op: Operation): string {
  switch (op.op) {
    case "strip-layers":
      return op.target.mode === "matching" ? `glob ${op.target.pattern}` : op.target.mode;
    case "flatten":
      return "merge groups";
    case "recolor":
      return `${op.from} -> ${op.to}`;
    case "recolor-map":
      return `${op.pairs.length} color pairs`;
    case "resize":
      return `${op.width ?? "auto"}x${op.height ?? "auto"} (${op.mode})`;
    case "pad":
      return `${op.width}x${op.height} margin ${op.margin}px`;
    case "remove-bg":
      return `tol ${Math.round((op.tolerance <= 1 ? op.tolerance : op.tolerance / 255) * 100)}%`;
    case "trim":
      return `tol ${op.tolerance}`;
    case "grayscale":
      return "luminance";
    case "invert":
      return "invert RGB";
    case "adjust-color":
      return `B${op.brightness >= 0 ? "+" : ""}${Math.round(op.brightness * 100)}% C${op.contrast >= 0 ? "+" : ""}${Math.round(op.contrast * 100)}%`;
    case "duotone":
      return `${op.shadow} -> ${op.highlight}`;
    case "aspect-frame":
      return `${op.ratio_w}:${op.ratio_h} ${op.mode} (${op.width}px)`;
    case "stamp":
      return `"${op.text}" @ ${op.anchor}`;
    case "strip-animations":
      return op.pattern ? `glob ${op.pattern}` : "all clips";
    case "strip-metadata":
      return "EXIF / extras";
    case "scale-3d":
      return `${op.factor.toFixed(2)}x`;
    case "center-3d":
      return op.ground_y ? "origin + Y=0" : "origin";
    case "decimate-3d":
      return `${Math.round(op.ratio * 100)}% tris${op.uv_pack ? " + UV" : ""}`;
    case "target-size":
      return `<= ${op.max_kb} KB`;
    case "lut-3d":
      return `${op.preset} (${Math.round(op.intensity * 100)}%)`;
    case "tonemap":
      return `${op.mode.toUpperCase()} (${op.exposure >= 0 ? "+" : ""}${op.exposure.toFixed(1)} EV)`;
    case "normal-map":
      return `str ${op.strength.toFixed(1)}${op.invert_y ? " DX" : " GL"}`;
    case "channel-pack":
      return op.mode.toUpperCase();
    case "tile-seamless":
      return `blend ${Math.round(op.blend_pct * 100)}%`;
    case "dither":
      return `${op.mode} (${op.colors} lvl)`;
    case "pixelate":
      return `${op.block_size}px blocks`;
    case "halftone":
      return `${op.cell_size}px dots`;
    case "qr-stamp":
      return `"${op.data.slice(0, 14)}" @ ${op.anchor}`;
    case "audio-normalize":
      return `${op.target_db >= 0 ? "+" : ""}${op.target_db.toFixed(1)} dBFS`;
    case "audio-trim":
      return `${op.start_secs.toFixed(2)}s${op.duration_secs ? ` (${op.duration_secs.toFixed(2)}s)` : "+"}`;
    case "audio-fade":
      return `in ${op.fade_in_secs.toFixed(2)}s / out ${op.fade_out_secs.toFixed(2)}s`;
    case "audio-gain":
      return `${op.gain_db >= 0 ? "+" : ""}${op.gain_db.toFixed(1)} dB`;
    case "audio-reverse":
      return "reverse frames";
    case "audio-mono":
      return "mix to mono";
    case "audio-speed":
      return `${op.factor.toFixed(2)}x pitch/tempo`;
    case "vision-cutout":
      return "Apple Vision subject mask";
    case "vision-redact":
      return `${op.faces ? "faces" : ""}${op.faces && op.text ? " + " : ""}${op.text ? "OCR text" : ""}`;
    case "vision-deskew":
      return "document perspective";
    case "coreml":
      return `${op.model || "model.mlpackage"} (${op.compute.toUpperCase()})`;
    case "video-preset":
      return op.preset;
    case "video-codec":
      return `${op.codec}${op.crf != null ? ` crf ${op.crf}` : ""}${op.hw_accel ? " HW" : " CPU"}`;
    case "video-trim":
      return `${op.start_secs.toFixed(1)}s${op.duration_secs != null ? ` (${op.duration_secs.toFixed(1)}s)` : "+"}`;
    case "video-fps":
      return `${op.fps} fps`;
    case "video-speed":
      return `${op.factor.toFixed(2)}x`;
    case "video-mute":
      return "strip audio";
    case "video-faststart":
      return "moov before mdat";
    case "video-deinterlace":
      return "bwdif deinterlace";
    case "video-autocrop":
      return "remove black bars";
    case "video-extract-frame":
      return `frame @ ${op.at_secs.toFixed(2)}s`;
    case "video-contact-sheet":
      return `${op.cols}x${op.rows} storyboard`;
    case "video-burn-subtitles":
      return "burn captions";
    case "video-tracks":
      return `${op.keep_all_audio ? "all audio" : `audio #${op.audio_track ?? 0}`}${op.downmix_stereo ? " -> stereo" : ""}`;
    case "video-mux-subtitle":
      return `soft sub (${op.language ?? "eng"})`;
    case "video-hdr-to-sdr":
      return `HDR -> SDR (${op.mode})`;
    case "video-encode-opts":
      return [
        op.ten_bit ? "10-bit" : "",
        op.two_pass ? "2-pass" : "",
        op.hwaccel_decode ? "HW-dec" : "",
        op.vsync_cfr ? "CFR" : "",
        op.lossless_copy ? "copy" : "",
      ]
        .filter(Boolean)
        .join(" · ") || "pro encode";
    case "video-rotate":
      return `${op.degrees}deg${op.flip_h ? " H" : ""}${op.flip_v ? " V" : ""}`;
    case "video-crop":
      return `${op.width}x${op.height}+${op.x}+${op.y}`;
    case "video-fade":
      return `in ${op.fade_in_secs}s / out ${op.fade_out_secs}s`;
    case "video-cleanup":
      return [
        op.denoise > 0 ? `dn ${op.denoise}` : "",
        op.sharpen > 0 ? `sh ${op.sharpen}` : "",
        op.stabilize ? "stabilize" : "",
      ]
        .filter(Boolean)
        .join(" · ") || "cleanup";
    case "video-reverse":
      return op.boomerang ? "boomerang loop" : "reverse clip";
    case "video-replace-audio":
      return op.mix_original > 0 ? `mix ${op.audio_path}` : `swap ${op.audio_path}`;
    case "video-overlay":
      return `${op.overlay_path} @ ${op.anchor}`;
    case "video-loudnorm":
      return `${op.target_lufs} LUFS`;
    case "video-trim-silence":
      return `< ${op.noise_db} dB (${op.min_silence_secs}s)`;
    case "sub-shift":
      return `${op.offset_ms >= 0 ? "+" : ""}${op.offset_ms} ms`;
    case "sub-speed":
      return `${op.factor.toFixed(3)}x timing`;
    case "sub-clean":
      return "SDH + overlaps + tags";
    case "sub-wrap":
      return `${op.max_chars} chars/line`;
    case "sub-style":
      return `${op.font ?? "Inter"} ${op.font_size ?? 22}px`;
    case "raw-develop":
      return `EV ${op.exposure_ev >= 0 ? "+" : ""}${op.exposure_ev.toFixed(1)} · WB ${op.temperature >= 0 ? "+" : ""}${Math.round(op.temperature * 100)}`;
    case "auto-orient":
      return "EXIF upright";
    case "strip-gps":
      return "remove GPS & location";
    case "print-prep":
      return `${op.dpi} DPI · ${op.bleed_mm}mm${op.cmyk_softproof ? " CMYK" : ""}`;
    case "copyright-tag":
      return op.copyright || op.artist || "EXIF/XMP rights";
    case "doc-page-range":
      return op.end != null ? `pages ${op.start}..${op.end}` : `from page ${op.start}`;
    case "doc-watermark":
      return `"${op.text}" (${Math.round(op.opacity * 100)}%)`;
    case "doc-compress-images":
      return `<=${op.max_width}px q${op.quality}`;
    case "doc-strip-metadata":
      return "strip author/info";
    case "data-select-columns":
      return op.columns.join(", ") || "select cols";
    case "data-filter":
      return `${op.column} ${op.cmp} ${op.value}`;
    case "data-sort":
      return `${op.column} (${op.descending ? "desc" : "asc"})`;
    case "data-dedupe":
      return op.columns && op.columns.length > 0 ? `unique(${op.columns.join(",")})` : "unique rows";
    case "data-limit":
      return `rows ${op.offset}..${op.offset + op.limit}`;
    case "data-mask-pii":
      return "redact PII cells";
    case "loc-sort-keys":
      return op.descending ? "sort keys (desc)" : "sort keys (asc)";
    case "loc-dedupe-keys":
      return "unique catalog keys";
    case "loc-filter":
      return op.missing_only ? "missing only" : op.prefix || op.locale || "filter entries";
    case "loc-fill-missing":
      return op.fallback ? `fill (${op.fallback})` : "fill from source";
    case "loc-normalize-placeholders":
      return `placeholders -> ${op.style}`;
    case "loc-redact-secrets":
      return "redact config secrets";
    case "geo-simplify":
      return `RDP ${op.tolerance_m}m`;
    case "geo-round-precision":
      return `${op.decimals} decimals`;
    case "geo-clip-bbox":
      return `bbox [${op.min_lon.toFixed(2)},${op.min_lat.toFixed(2)}]`;
    case "geo-rewind":
      return "RFC 7946 rewind";
    case "geo-filter":
      return op.geometry_type || op.property_key || "filter features";
    case "geo-strip-properties":
      return op.keep_keys && op.keep_keys.length > 0 ? `keep ${op.keep_keys.join(",")}` : "strip properties";
    case "bio-reverse-complement":
      return "reverse complement";
    case "bio-transcribe":
      return op.to_rna ? "DNA -> RNA" : "RNA -> DNA";
    case "bio-translate":
      return `translate (frame ${op.frame})`;
    case "bio-trim-quality":
      return `trim Q>=${op.min_phred}`;
    case "bio-filter-length":
      return op.max_len ? `${op.min_len}..${op.max_len} bp` : `>= ${op.min_len} bp`;
    case "bio-filter-quality":
      return `qual >= ${op.min_qual}`;
    case "bio-strip-hetatm":
      return "strip HOH / HETATM";
    case "bio-center-molecule":
      return "center 3D centroid";
    case "bio-strip-metadata":
      return "strip bio metadata";
    case "bio-find-orfs":
      return `6-frame ORFs (>=${op.min_aa}aa)`;
    case "cad-scale":
      return `scale x${op.factor}`;
    case "cad-normalize-origin":
      return `origin (${op.margin_mm}mm)`;
    case "cad-filter-layer":
      return `${op.keep ? "keep" : "strip"} ${op.pattern}`;
    case "cad-flatten-layers":
      return `flatten -> ${op.layer_name}`;
    case "cad-optimize-toolpath":
      return "TSP toolpath";
    case "cad-simplify":
      return `RDP ${op.tolerance_mm}mm`;
    case "cad-offset":
      return `kerf ${op.distance_mm >= 0 ? "+" : ""}${op.distance_mm}mm`;
    case "cad-panelize":
      return `panel ${op.cols}x${op.rows}`;
    case "cad-extrude":
      return `extrude ${op.depth_mm}mm`;
    case "cad-mirror":
      return `mirror ${op.axis.toUpperCase()}`;
    case "cad-rotate":
      return `rotate ${op.angle_deg}°`;
    case "music-transpose":
      return `transpose ${op.semitones >= 0 ? "+" : ""}${op.semitones} st`;
    case "music-tempo":
      return op.bpm != null ? `${op.bpm} BPM` : `tempo x${op.scale ?? 1}`;
    case "music-quantize":
      return `quantize 1/${op.grid_divisions}`;
    case "music-velocity-normalize":
      return `vel -> ${op.target}`;
    case "music-filter-tracks":
      return op.strip_percussion ? "strip drums" : "filter tracks";
    case "music-trim":
      return `trim ${op.start_beats}-${op.end_beats ?? "end"}b`;
    case "music-humanize":
      return `humanize ±${op.timing_ms}ms`;
    case "music-merge":
      return "merge tracks";
    case "music-swing":
      return `swing ${Math.round(op.amount * 100)}% (1/${op.grid_divisions})`;
    case "music-arpeggiate":
      return `arp ${op.direction} 1/${op.step_divisions}`;
    case "archive-filter":
      return op.strip_junk ? "filter + strip junk" : "filter archive";
    case "archive-strip-prefix":
      return op.prefix ? `strip ${op.prefix}` : `strip ${op.levels} lvl`;
    case "archive-add-prefix":
      return `prefix ${op.prefix}`;
    case "archive-dedupe":
      return op.by_content ? "dedupe SHA-256" : "dedupe paths";
    case "archive-normalize":
      return "reproducible normalize";
    case "archive-recompress":
      return `recompress L${op.level}`;
    case "archive-flatten":
      return op.separator ? `flatten (${op.separator})` : "flatten paths";
    case "archive-manifest":
      return op.include_sha256 ? "inject SHA-256 manifest" : "inject manifest";
    case "archive-rename":
      return `rename ${op.from} -> ${op.to || "∅"}`;
    case "archive-chmod":
      return `chmod ${op.mode.toString(8).padStart(3, "0")}${op.pattern ? ` (${op.pattern})` : ""}`;
    case "web-redact-pii":
      return "redact PII / tokens / IPs";
    case "web-strip-headers":
      return op.strip_tracking ? "strip tracking + headers" : `strip ${op.headers.length} headers`;
    case "web-strip-attachments":
      return op.keep_mime.length > 0 ? `keep ${op.keep_mime.join(",")}` : "strip attachments";
    case "web-filter":
      return op.min_status != null
        ? `HTTP ${op.min_status}..${op.max_status ?? 599}`
        : op.sender_or_domain || op.query || "filter web/mail";
    case "web-dedupe":
      return op.by_url_or_id ? "dedupe ID/URL" : "dedupe title+date";
    case "web-sort":
      return `sort ${op.by} (${op.descending ? "desc" : "asc"})`;
    case "web-strip-html":
      return "HTML -> plain text";
    case "web-limit":
      return `limit ${op.limit} items`;
    case "web-canonicalize-urls":
      return op.force_https ? "canonicalize URLs (HTTPS)" : "canonicalize URLs";
    case "web-extract-links":
      return op.unique_only ? "extract unique links" : "extract all links";
    case "log-filter":
      return op.min_severity
        ? `>= ${op.min_severity.toUpperCase()}`
        : op.service || op.query || "filter logs";
    case "log-redact-pii":
      return "redact PII / tokens / IPs";
    case "log-dedupe":
      return "dedupe / collapse stacks";
    case "log-sort":
      return `sort ${op.by} (${op.descending ? "desc" : "asc"})`;
    case "log-time-shift":
      return `shift ${op.offset_ms >= 0 ? "+" : ""}${op.offset_ms}ms`;
    case "log-extract-fields":
      return op.keep_fields.length > 0 ? `keep ${op.keep_fields.join(",")}` : "extract KV fields";
    case "log-sample":
      return `sample 1/${op.every_n}`;
    case "log-limit":
      return `limit ${op.limit} entries`;
    case "log-anonymize-ip":
      return `mask IPv4 /${op.ipv4_prefix_bits}`;
    case "log-correlate-trace":
      return op.trace_id ? `trace ${op.trace_id.slice(0, 10)}` : "correlate trace tree";
    case "log-cluster-patterns":
      return `cluster patterns (>=${op.min_count})`;
    case "sec-strip-private-keys":
      return "strip private keys";
    case "sec-filter-expired":
      return "filter expired certs/JWT";
    case "sec-redact-claims":
      return "redact sensitive claims";
    case "sec-dedupe":
      return "dedupe by fingerprint";
    case "sec-sort":
      return `sort ${op.by} (${op.descending ? "desc" : "asc"})`;
    case "sec-normalize":
      return "normalize PEM/JWK/SBOM";
    case "sec-order-chain":
      return "order cert chain leaf -> root";
    case "sec-filter-license":
      return op.deny.length > 0
        ? `deny ${op.deny.join(",")}`
        : op.allow.length > 0
          ? `allow ${op.allow.join(",")}`
          : "filter SBOM licenses";
    case "net-filter":
      return op.protocol
        ? `proto ${op.protocol.toUpperCase()}`
        : op.port != null
          ? `port ${op.port}`
          : op.ip_or_host || op.action || "filter network";
    case "net-anonymize-ip":
      return `mask IPv4 /${op.ipv4_prefix_bits}`;
    case "net-dedupe":
      return "dedupe / aggregate flows";
    case "net-sort":
      return `sort ${op.by} (${op.descending ? "desc" : "asc"})`;
    case "net-strip-payload":
      return "strip L7 payload / secrets";
    case "net-limit":
      return `limit ${op.limit} records`;
    case "net-filter-bpf":
      return `bpf: ${op.expr}`;
    case "net-extract-dns":
      return "extract DNS queries";
    case "devops-pin-versions":
      return `pin images/actions (:${op.default_tag})`;
    case "devops-redact-secrets":
      return "redact DevOps secrets";
    case "devops-harden":
      return "harden non-root / limits / perms";
    case "devops-filter":
      return op.kind || op.query || "filter DevOps items";
    case "devops-dedupe":
      return "dedupe DevOps resources";
    case "devops-sort":
      return `sort ${op.by} (${op.descending ? "desc" : "asc"})`;
    case "devops-extract-images":
      return "extract image/action BOM";
    case "devops-validate-refs":
      return "validate refs & topo-sort";
    case "fin-redact-pii":
      return "redact IBAN / account / PAN";
    case "fin-reconcile":
      return "reconcile ledger & balances";
    case "fin-categorize":
      return "auto-categorize transactions";
    case "fin-convert-currency":
      return `FX -> ${op.target_currency} (${op.rate}x)`;
    case "fin-filter":
      return op.query || op.direction || "filter transactions";
    case "fin-dedupe":
      return "dedupe transactions";
    case "fin-sort":
      return `sort ${op.by} (${op.descending ? "desc" : "asc"})`;
    case "fin-trial-balance":
      return "trial balance rollup";
    case "fin-split-tax":
      return `split tax (${op.rate_pct}% -> ${op.tax_account})`;
    case "acad-dedupe":
      return "dedupe citations & triples";
    case "acad-normalize":
      return "normalize DOIs / authors / keys";
    case "acad-strip-drafts":
      return "strip drafts & comments";
    case "acad-filter-year":
      return `years ${op.min_year ?? "*"}..${op.max_year ?? "*"}`;
    case "acad-filter-type":
      return `type: ${op.entry_type}`;
    case "acad-sort":
      return `sort ${op.by} (${op.descending ? "desc" : "asc"})`;
    case "acad-redact-authors":
      return "double-blind redact authors";
    case "acad-compact-graph":
      return "compact RDF / graph";
    case "acad-format-style":
      return `style ${op.style.toUpperCase()}`;
    case "acad-prune-broken-cites":
      return "prune broken cites";
    case "ml-redact-pii":
      return "redact ML PII / secrets";
    case "ml-dedupe":
      return "dedupe ML items";
    case "ml-convert-chat-schema":
      return `schema -> ${op.schema}`;
    case "ml-filter-examples":
      return op.query || op.role || "filter ML examples";
    case "ml-strip-metadata":
      return "strip ML metadata";
    case "ml-edit-metadata":
      return `meta ${op.key}=${op.value}`;
    case "ml-quantize-estimate":
      return `quantize ${op.bits}-bit est.`;
    case "ml-sort":
      return `sort ${op.by} (${op.descending ? "desc" : "asc"})`;
    case "ml-sanitize-nan":
      return "sanitize NaN/Inf weights";
    case "ml-truncate-tokens":
      return `cap <= ${op.max_tokens} tokens`;
    case "med-deidentify-hipaa":
      return "HIPAA Safe Harbor de-ID";
    case "med-filter-observations":
      return op.abnormal_only ? "abnormal labs only" : op.code || op.query || "filter observations";
    case "med-filter-channels":
      return `${op.drop ? "drop" : "keep"} ${op.channels.join(",") || "channels"}`;
    case "med-trim-signal":
      return `trim ${op.start_secs}s..${op.end_secs ?? "end"}s`;
    case "med-normalize-units":
      return "normalize SI/UCUM units";
    case "med-window-level":
      return `WL ${op.center} / WW ${op.width}`;
    case "med-strip-notes":
      return "strip notes & private tags";
    case "med-sort":
      return `sort ${op.by} (${op.descending ? "desc" : "asc"})`;
    case "med-flag-abnormal":
      return "flag out-of-range labs";
    case "med-resample-signal":
      return `resample ${op.target_hz} Hz`;
    case "game-strip-hidden-layers":
      return "strip hidden tile/sprite layers";
    case "game-scale-voxels":
      return `scale voxels ${op.factor}x`;
    case "game-trim-mocap":
      return `frames ${op.start_frame}..${op.end_frame ?? "end"}`;
    case "game-resample-mocap":
      return `resample ${op.target_fps} fps`;
    case "game-prune-unused":
      return "prune unused nodes/regions";
    case "game-quantize-palette":
      return `quantize <= ${op.max_colors} colors`;
    case "game-filter-regions":
      return op.query ? `filter "${op.query}"` : `min size ${op.min_size ?? 0}px`;
    case "game-normalize-pbr":
      return "normalize MTL PBR & paths";
    case "game-strip-comments":
      return "strip Yarn/MTL comments";
    case "game-sort":
      return `sort ${op.by} (${op.descending ? "desc" : "asc"})`;
    case "telem-filter-ids":
      return op.can_ids.length > 0
        ? `CAN IDs ${op.can_ids.join(",")}`
        : op.topics.length > 0
          ? `topics ${op.topics.join(",")}`
          : op.query
            ? `filter "${op.query}"`
            : "filter telemetry";
    case "telem-resample":
      return `resample ${op.target_hz} Hz`;
    case "telem-rebase-time":
      return `rebase t=${op.start_sec}s`;
    case "telem-anonymize-gps":
      return `mask GPS (${op.precision_decimals} dp)`;
    case "telem-clamp-limits":
      return `clamp ${op.max_altitude_m != null ? `${op.max_altitude_m}m` : op.max_effort != null ? `${op.max_effort}Nm` : "limits"}`;
    case "telem-strip-errors":
      return "strip CAN/NMEA errors";
    case "telem-normalize-units":
      return "normalize units to SI";
    case "telem-audit-robot":
      return "repair URDF/SDF limits";
    case "telem-strip-metadata":
      return "strip telemetry metadata";
    case "telem-sort":
      return `sort ${op.by} (${op.descending ? "desc" : "asc"})`;
    case "optimize":
      return "compact output";
  }
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function PipelineGraph({
  selected,
  ruleName,
  ruleFormats,
  whenTriggers,
  steps,
  soloStepIndex,
  onSelectSoloStep,
  onToggleStep,
  targetFormat,
  fanoutBranches,
  preview,
}: {
  selected: QueuedAsset | null;
  ruleName: string;
  ruleFormats: Format[];
  whenTriggers: WhenTriggers;
  steps: PipelineStep[];
  soloStepIndex: number | null;
  onSelectSoloStep: (index: number | null) => void;
  onToggleStep: (stepId: string) => void;
  targetFormat: Format;
  fanoutBranches: FanoutBranch[];
  preview: PreviewResponse | null;
}) {
  const triggerBadges: string[] = [];
  if (whenTriggers.hasHiddenLayers) triggerBadges.push("has_hidden_layers");
  if (whenTriggers.minWidth) triggerBadges.push(`width >= ${whenTriggers.minWidth}px`);
  if (whenTriggers.hasAnimations) triggerBadges.push("has_animations");
  if (whenTriggers.containsColor) triggerBadges.push(`color ${whenTriggers.containsColor}`);

  const engineLabel = preview?.engineUsed ?? "export2-wasm";

  return (
    <div className="pgraph-root" aria-label="Visual pipeline DAG">
      {soloStepIndex !== null && (
        <div className="pgraph-solo-banner">
          <span>
            Inspecting after <strong>Step {soloStepIndex + 1}</strong>
          </span>
          <Button size="sm" variant="ghost" onClick={() => onSelectSoloStep(null)}>
            Show full pipeline
          </Button>
        </div>
      )}

      {/* Source Node */}
      <div className="pgraph-node pgraph-node--source">
        <div className="pgraph-node-head">
          <span className="pgraph-node-title">
            <LayersIcon size={12} />
            Source
          </span>
          <Badge>{selected ? selected.inspection.format.toUpperCase() : "ANY"}</Badge>
        </div>
        <div className="pgraph-node-meta">
          <span>{selected ? selected.name : "Drop or select an asset"}</span>
          {selected && (
            <span className="mono num">
              {selected.inspection.width && selected.inspection.height
                ? `${selected.inspection.width}×${selected.inspection.height} · `
                : ""}
              {formatBytes(selected.inspection.byte_size)}
            </span>
          )}
        </div>
      </div>

      {/* Rule / Filter Node */}
      {(ruleFormats.length > 0 || triggerBadges.length > 0) && (
        <>
          <div className="pgraph-edge" aria-hidden="true" />
          <div className="pgraph-node pgraph-node--filter">
            <div className="pgraph-node-head">
              <span className="pgraph-node-title">Rule Filter · {ruleName}</span>
              <Badge tone="accent">IFTTT</Badge>
            </div>
            <div className="pgraph-chip-row">
              {ruleFormats.map((f) => (
                <Badge key={f}>{f.toUpperCase()}</Badge>
              ))}
              {triggerBadges.map((t) => (
                <Badge key={t} tone="accent">
                  {t}
                </Badge>
              ))}
            </div>
          </div>
        </>
      )}

      {/* Step Nodes */}
      {steps.length === 0 ? (
        <>
          <div className="pgraph-edge" aria-hidden="true" />
          <div className="pgraph-node pgraph-node--muted">
            <div className="pgraph-node-meta">
              Pass-through conversion (add operations below or press ⌘K)
            </div>
          </div>
        </>
      ) : (
        steps.map((step, index) => {
          const isSoloTarget = soloStepIndex === index;
          const isDownstreamOfSolo = soloStepIndex !== null && index > soloStepIndex;
          return (
            <div key={step.id} className="pgraph-step-wrap">
              <div
                className={`pgraph-edge ${isDownstreamOfSolo ? "is-dimmed" : ""}`}
                aria-hidden="true"
              />
              <div
                className={`pgraph-node pgraph-node--step ${!step.enabled ? "is-bypassed" : ""} ${
                  isSoloTarget ? "is-solo" : ""
                } ${isDownstreamOfSolo ? "is-dimmed" : ""}`}
              >
                <div className="pgraph-node-head">
                  <button
                    type="button"
                    className="pgraph-step-pick"
                    title="Click to solo live preview right after this step"
                    onClick={() => onSelectSoloStep(isSoloTarget ? null : index)}
                  >
                    <span className="op-step-num num">{index + 1}</span>
                    <span className="pgraph-step-name">{step.op.op}</span>
                    {isSoloTarget && <Badge tone="accent">SOLO</Badge>}
                  </button>
                  <button
                    type="button"
                    className="pgraph-eye-btn"
                    title={step.enabled ? "Bypass step" : "Enable step"}
                    aria-label={step.enabled ? "Bypass step" : "Enable step"}
                    onClick={() => onToggleStep(step.id)}
                  >
                    {step.enabled ? <EyeIcon size={12} /> : <EyeOffIcon size={12} />}
                  </button>
                </div>
                <div className="pgraph-node-meta mono">
                  <span>{summarizeOp(step.op)}</span>
                  <button
                    type="button"
                    className="pgraph-solo-link"
                    onClick={() => onSelectSoloStep(isSoloTarget ? null : index)}
                  >
                    {isSoloTarget ? "Release" : "Inspect here"}
                  </button>
                </div>
              </div>
            </div>
          );
        })
      )}

      {/* Engine Router Node */}
      <div className="pgraph-edge" aria-hidden="true" />
      <div className="pgraph-node pgraph-node--engine">
        <div className="pgraph-node-head">
          <span className="pgraph-node-title">
            <SparklesIcon size={12} />
            Engine Router
          </span>
          <Badge tone="accent">{engineLabel}</Badge>
        </div>
        <div className="pgraph-node-meta">
          <span>
            {soloStepIndex !== null
              ? `Previewing steps 1..${soloStepIndex + 1}`
              : `${steps.filter((s) => s.enabled).length} active ops`}
          </span>
          {preview && <span className="mono num">{preview.elapsedMs} ms</span>}
        </div>
      </div>

      {/* Outputs + Fan-out */}
      <div className="pgraph-edge" aria-hidden="true" />
      <div className="pgraph-outputs">
        <div className="pgraph-node pgraph-node--output">
          <div className="pgraph-node-head">
            <span className="pgraph-node-title">Primary Output</span>
            <Badge tone="ok">{targetFormat.toUpperCase()}</Badge>
          </div>
          <div className="pgraph-node-meta mono num">
            <span>{preview ? formatBytes(preview.after.byte_size) : "Ready"}</span>
            {preview?.after.width && preview.after.height && (
              <span>
                {preview.after.width}×{preview.after.height}
              </span>
            )}
          </div>
        </div>

        {fanoutBranches.map((branch) => (
          <div key={branch.id} className="pgraph-node pgraph-node--fanout">
            <div className="pgraph-node-head">
              <span className="pgraph-node-title">{branch.label}</span>
              <Badge>{branch.format.toUpperCase()}</Badge>
            </div>
            <div className="pgraph-node-meta mono">
              <span>suffix {branch.suffix}</span>
              {branch.width && <span>{branch.width}px</span>}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
