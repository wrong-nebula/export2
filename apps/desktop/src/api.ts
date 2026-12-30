import {
  wasmArchiveMerge,
  wasmAssembleApng,
  wasmAssembleGif,
  wasmBioMerge,
  wasmBundleZip,
  wasmCadMerge,
  wasmCheckAssets,
  wasmCompileNl,
  wasmContactSheet,
  wasmDataMerge,
  wasmDiff,
  wasmDocMerge,
  wasmExplodeAsset,
  wasmGeoMerge,
  wasmInspect,
  wasmLocMerge,
  wasmLogMerge,
  wasmSecMerge,
  wasmNetMerge,
  wasmDevopsMerge,
  wasmFinMerge,
  wasmAcadMerge,
  wasmMlMerge,
  wasmMedMerge,
  wasmGameMerge,
  wasmTelemetryMerge,
  wasmMusicMerge,
  wasmPackAtlas,
  wasmProcess,
  wasmWebMerge,
} from "./export2Wasm";
import {
  base64ToUint8Array,
  renderScultaTurntableFrames,
  runClipenConvert,
  runClipenToSculta3d,
  runHullyeahOn3d,
  runScultaExport3d,
  uint8ArrayToBase64,
} from "./wrongStack";
import type {
  AssetInspection,
  AssetPolicy,
  AtlasManifest,
  AuditReport,
  BundleZipResult,
  CompiledIntent,
  DiffResponse,
  ExplodeZipResult,
  FanoutBranch,
  Format,
  InspectResponse,
  Operation,
  OutputSpec,
  PreviewResponse,
  QueuedAsset,
  Recipe,
  WatchLogEntry,
  WatchStatus,
  WhenTriggers,
  WorkbenchRule,
} from "./types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export async function pickFiles(): Promise<string[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  const { open } = await import("@tauri-apps/plugin-dialog");
  const selected = await open({
    multiple: true,
    filters: [
      {
        name: "Export² Assets",
        extensions: [
          "png", "jpg", "jpeg", "webp", "avif", "jxl", "dng", "cr2", "nef", "arw",
          "heic", "tiff", "tif", "gif", "psd", "svg", "json", "glb", "gltf",
          "pdf", "md", "markdown", "docx", "pptx", "epub", "rtf",
          "mp4", "mov", "mkv", "webm", "y4m", "srt", "vtt", "ass",
        ],
      },
    ],
  });
  if (!selected) return [];
  return Array.isArray(selected) ? selected : [selected];
}

export interface PickedFolderResult {
  path: string;
  source: "tauri" | "fs-access" | "webkitdirectory";
  handle?: FileSystemDirectoryHandle;
  fileCount?: number;
  files?: File[];
}

const SUPPORTED_EXT_RX =
  /\.(png|jpe?g|webp|avif|jxl|dng|cr2|nef|arw|gif|apng|bmp|qoi|ppm|pam|hdr|exr|pcx|fits?|fts|ff|pgm|pbm|xbm|xpm|sgi|ras|cur|heic|heif|jp2|dds|ktx2|tiff?|tga|ico|icns|psd|svg|ai|dxf|pdf|md|markdown|docx|pptx|epub|rtf|csv|tsv|xlsx|jsonl|ndjson|ya?ml|toml|sql|xcstrings|strings|arb|po|pot|xliff|xlf|properties|ini|cfg|env|ics|vcf|vcard|geojson|geojsonl|geojsons|kml|kmz|gpx|topojson|wkt|ewkt|polyline|shp|fasta|fa|fna|faa|fastq|fq|gb|gbk|genbank|gff|gff3|gtf|bed|gvcf|pdb|ent|cif|mmcif|sdf|mol|gbr|gerber|gtl|gbl|gts|gbs|gto|gbo|gko|gm1|drl|xln|exc|excellon|kicad_pcb|step|stp|igs|iges|dst|eps|ps|tsx|vue|svelte|xml|swift|css|html?|txt|ans|tres|plist|glsl|ase|gpl|aco|cube|json|lottie|wav|aiff?|aif|au|snd|caf|flac|mid|midi|m4a|mp3|ogg|opus|mp4|mov|mkv|webm|avi|m4v|3gp|flv|ts|m2ts|ogv|y4m|mjpeg|mjpg|m3u8|srt|vtt|ass|ssa|sbv|sub|lrc|ttml|scc|glb|gltf|obj|stl|ply|off|xyz|pcd|dae|x3d|wrl|gcode|hpgl|hpg|plt|nc|ngc|tap|cnc|usdz|fbx|mjcf|scad|ttf|otf|woff|dcm|dicom|hl7|fhir|cda|edf|nii|hea|astm|vox|bvh|tmx|ldtk|aseprite|fnt|atlas|mtl|yarn)$/i;

const FORMAT_MIME: Record<Format, string> = {
  png: "image/png",
  jpeg: "image/jpeg",
  webp: "image/webp",
  gif: "image/gif",
  apng: "image/apng",
  bmp: "image/bmp",
  qoi: "image/qoi",
  ppm: "image/x-portable-pixmap",
  hdr: "image/vnd.radiance",
  exr: "image/x-exr",
  pcx: "image/vnd.zbrush.pcx",
  fits: "image/fits",
  ff: "image/farbfeld",
  pgm: "image/x-portable-graymap",
  pbm: "image/x-portable-bitmap",
  xbm: "image/x-xbitmap",
  xpm: "image/x-xpixmap",
  sgi: "image/x-sgi",
  ras: "image/x-cmu-raster",
  cur: "image/x-win-bitmap",
  heic: "image/heic",
  jp2: "image/jp2",
  dds: "image/vnd-ms.dds",
  ktx2: "image/ktx2",
  tiff: "image/tiff",
  tga: "image/x-tga",
  ico: "image/x-icon",
  icns: "image/icns",
  pdf: "application/pdf",
  eps: "application/postscript",
  ps: "application/postscript",
  svg: "image/svg+xml",
  smil: "image/svg+xml",
  tsx: "text/tsx",
  vue: "text/plain",
  svelte: "text/plain",
  vectordrawable: "application/xml",
  swiftui: "text/x-swift",
  hpgl: "text/plain",
  geojson: "application/json",
  html: "text/html",
  ascii: "text/plain",
  ansi: "text/plain",
  ai: "application/postscript",
  dxf: "application/dxf",
  psd: "image/vnd.adobe.photoshop",
  tokens: "application/json",
  css: "text/css",
  tres: "text/plain",
  plist: "application/x-plist",
  xcassets: "application/json",
  glsl: "text/plain",
  datauri: "text/plain",
  ase: "application/octet-stream",
  gpl: "text/plain",
  aco: "application/octet-stream",
  cube: "text/plain",
  lottie: "application/json",
  dotlottie: "application/zip",
  wav: "audio/wav",
  aiff: "audio/aiff",
  au: "audio/basic",
  caf: "audio/x-caf",
  flac: "audio/flac",
  midi: "audio/midi",
  m4a: "audio/mp4",
  glb: "model/gltf-binary",
  gltf: "model/gltf+json",
  obj: "text/plain",
  stl: "model/stl",
  ply: "text/plain",
  off: "text/plain",
  xyz: "text/plain",
  pcd: "text/plain",
  dae: "model/vnd.collada+xml",
  x3d: "model/x3d+xml",
  wrl: "model/vrml",
  gcode: "text/plain",
  usdz: "model/vnd.usdz+zip",
  fbx: "text/plain",
  mjcf: "application/xml",
  scad: "text/plain",
  step: "application/step",
  "3mf": "model/3mf",
  usda: "text/plain",
  tscn: "text/plain",
  urdf: "application/xml",
  ttf: "font/ttf",
  otf: "font/otf",
  woff: "font/woff",
  mp3: "audio/mpeg",
  ogg: "audio/ogg",
  opus: "audio/opus",
  mp4: "video/mp4",
  mov: "video/quicktime",
  mkv: "video/x-matroska",
  webm: "video/webm",
  avi: "video/x-msvideo",
  m4v: "video/x-m4v",
  "3gp": "video/3gpp",
  flv: "video/x-flv",
  ts: "video/mp2t",
  ogv: "video/ogg",
  y4m: "video/x-yuv4mpeg",
  mjpeg: "video/x-motion-jpeg",
  m3u8: "application/vnd.apple.mpegurl",
  srt: "application/x-subrip",
  vtt: "text/vtt",
  ass: "text/x-ssa",
  ssa: "text/x-ssa",
  sbv: "text/plain",
  sub: "text/plain",
  lrc: "text/plain",
  ttml: "application/ttml+xml",
  scc: "text/plain",
  subjson: "application/json",
  avif: "image/avif",
  jxl: "image/jxl",
  dng: "image/x-adobe-dng",
  cr2: "image/x-canon-cr2",
  nef: "image/x-nikon-nef",
  arw: "image/x-sony-arw",
  markdown: "text/markdown",
  docx: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
  pptx: "application/vnd.openxmlformats-officedocument.presentationml.presentation",
  epub: "application/epub+zip",
  rtf: "application/rtf",
  csv: "text/csv",
  tsv: "text/tab-separated-values",
  xlsx: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
  jsondata: "application/json",
  jsonl: "application/x-ndjson",
  yaml: "application/yaml",
  toml: "application/toml",
  xmldata: "application/xml",
  sql: "application/sql",
  xcstrings: "application/json",
  strings: "text/plain",
  "android-xml": "application/xml",
  arb: "application/json",
  po: "text/plain",
  xliff: "application/xml",
  properties: "text/plain",
  ini: "text/plain",
  env: "text/plain",
  ics: "text/calendar",
  vcf: "text/vcard",
  geojsonl: "application/geo+json-seq",
  kml: "application/vnd.google-earth.kml+xml",
  kmz: "application/vnd.google-earth.kmz",
  gpx: "application/gpx+xml",
  topojson: "application/json",
  wkt: "text/plain",
  polyline: "text/plain",
  shp: "application/octet-stream",
  fasta: "text/plain",
  fastq: "text/plain",
  genbank: "text/plain",
  gff3: "text/plain",
  bed: "text/plain",
  biovcf: "text/plain",
  pdb: "chemical/x-pdb",
  mmcif: "chemical/x-mmcif",
  sdf: "chemical/x-mdl-sdfile",
  gerber: "application/vnd.gerber",
  excellon: "text/plain",
  "kicad-pcb": "text/plain",
  iges: "model/iges",
  dst: "application/octet-stream",
  musicxml: "application/vnd.recordare.musicxml+xml",
  mxl: "application/vnd.recordare.musicxml",
  abc: "text/plain",
  lilypond: "text/plain",
  chordpro: "text/plain",
  rtttl: "text/plain",
  mml: "text/plain",
  midcsv: "text/csv",
  zip: "application/zip",
  tar: "application/x-tar",
  "tar.gz": "application/gzip",
  gzip: "application/gzip",
  cpio: "application/x-cpio",
  ar: "application/x-archive",
  deb: "application/vnd.debian.binary-package",
  whl: "application/x-wheel+zip",
  jar: "application/java-archive",
  eml: "message/rfc822",
  mbox: "application/mbox",
  har: "application/json",
  warc: "application/warc",
  rss: "application/rss+xml",
  atom: "application/atom+xml",
  jsonfeed: "application/feed+json",
  opml: "text/x-opml",
  mhtml: "multipart/related",
  syslog: "text/plain",
  cef: "text/plain",
  leef: "text/plain",
  clf: "text/plain",
  logfmt: "text/plain",
  otlp: "application/json",
  ctrace: "application/json",
  folded: "text/plain",
  prom: "text/plain",
  pem: "application/x-pem-file",
  der: "application/pkix-cert",
  csr: "application/pkcs10",
  jwk: "application/jwk+json",
  jwks: "application/jwk-set+json",
  jwt: "application/jwt",
  sshkey: "text/plain",
  pgp: "application/pgp-keys",
  sbom: "application/vnd.cyclonedx+json",
  pcap: "application/vnd.tcpdump.pcap",
  pcapng: "application/x-pcapng",
  zone: "text/dns",
  hosts: "text/plain",
  netflow: "application/json",
  zeek: "text/tab-separated-values",
  iptables: "text/plain",
  haproxy: "text/plain",
  nginx: "text/plain",
  dockerfile: "text/plain",
  compose: "application/yaml",
  k8s: "application/yaml",
  tf: "text/plain",
  openapi: "application/json",
  graphql: "text/plain",
  proto: "text/plain",
  gha: "application/yaml",
  helm: "application/yaml",
  ofx: "application/xml",
  qif: "text/plain",
  mt940: "text/plain",
  camt053: "application/xml",
  pain001: "application/xml",
  ach: "text/plain",
  beancount: "text/plain",
  ledger: "text/plain",
  xbrl: "application/xml",
  bib: "text/plain",
  ris: "text/plain",
  csljson: "application/json",
  enw: "text/plain",
  tex: "text/plain",
  org: "text/plain",
  ttl: "text/turtle",
  jsonld: "application/ld+json",
  graphml: "application/xml",
  gguf: "application/octet-stream",
  safetensors: "application/octet-stream",
  onnx: "application/octet-stream",
  npy: "application/octet-stream",
  hftok: "application/json",
  chatjsonl: "application/x-ndjson",
  modelcard: "text/markdown",
  mleval: "application/json",
  peft: "application/json",
  dicom: "application/octet-stream",
  hl7: "text/plain",
  fhirjson: "application/json",
  fhirndjson: "application/x-ndjson",
  cda: "application/xml",
  edf: "application/octet-stream",
  nifti: "application/octet-stream",
  wfdb: "text/plain",
  astm: "text/plain",
  vox: "application/octet-stream",
  bvh: "text/plain",
  tmx: "application/xml",
  ldtk: "application/json",
  aseprite: "application/octet-stream",
  bmfont: "text/plain",
  atlas: "text/plain",
  mtl: "text/plain",
  yarn: "text/plain",
  dbc: "text/plain",
  canasc: "text/plain",
  candump: "text/plain",
  mcap: "application/octet-stream",
  gsdf: "application/xml",
  nmea: "text/plain",
  influxlp: "text/plain",
  waypoints: "text/plain",
};

function enrichExportTargets(info: AssetInspection): AssetInspection {
  const existing = new Set<Format>(info.export_targets);
  if (info.kind === "raster" || info.kind === "design") {
    for (const f of [
      "png", "webp", "avif", "jxl", "jpeg", "dng", "heic", "jp2", "gif", "apng", "bmp", "qoi", "ppm", "ff", "pgm", "pbm",
      "xbm", "xpm", "sgi", "ras", "hdr", "exr", "pcx", "fits", "dds", "ktx2", "tiff", "tga", "ico",
      "cur", "icns", "pdf", "eps", "ps", "svg", "smil", "html", "ascii", "ansi", "ai", "dxf",
      "gcode", "ase", "gpl", "aco", "cube", "tokens", "css", "plist", "xcassets", "glsl",
      "datauri", "glb", "step",
    ] as Format[]) {
      existing.add(f);
    }
  } else if (info.kind === "vector") {
    for (const f of [
      "svg", "smil", "tsx", "vue", "svelte", "vectordrawable", "swiftui", "hpgl", "geojson",
      "html", "gcode", "ai", "pdf", "eps", "ps", "dxf", "png", "webp", "avif", "jxl", "heic", "qoi", "ico",
      "cur", "icns", "ascii", "ansi", "ase", "gpl", "aco", "tokens", "css", "plist", "xcassets",
      "glsl", "datauri", "glb", "step", "3mf",
    ] as Format[]) {
      existing.add(f);
    }
  } else if (info.kind === "model3d") {
    for (const f of [
      "glb", "gltf", "usdz", "obj", "stl", "ply", "off", "xyz", "pcd", "dae", "x3d", "wrl",
      "gcode", "hpgl", "geojson", "fbx", "mjcf", "scad", "step", "3mf", "usda", "tscn", "urdf",
      "png", "gif", "svg", "html", "pdf", "tokens", "plist", "glsl", "datauri", "ase", "gpl",
    ] as Format[]) {
      existing.add(f);
    }
  } else if (info.kind === "font") {
    for (const f of [
      "svg", "woff", "smil", "png", "webp", "tsx", "vue", "svelte", "swiftui", "html", "gcode",
      "hpgl", "pdf", "obj", "stl", "usdz", "plist", "datauri",
    ] as Format[]) {
      existing.add(f);
    }
  } else if (info.kind === "audio") {
    for (const f of [
      "wav", "aiff", "au", "caf", "flac", "m4a", "mp3", "ogg", "opus", "midi", "svg", "smil",
      "png", "webp", "lottie", "dotlottie", "tsx", "vue", "svelte", "swiftui", "html", "gcode",
      "ascii", "ansi", "tokens", "css", "plist", "datauri",
    ] as Format[]) {
      existing.add(f);
    }
  } else if (info.kind === "video") {
    for (const f of [
      "mp4", "mov", "mkv", "webm", "avi", "m4v", "3gp", "flv", "ts", "ogv", "y4m", "mjpeg",
      "m3u8", "gif", "apng", "webp", "png", "jpeg", "wav", "mp3", "opus", "m4a", "flac",
      "srt", "vtt", "ass", "html", "ascii", "ansi", "plist", "datauri",
    ] as Format[]) {
      existing.add(f);
    }
  } else if (info.kind === "subtitle") {
    for (const f of [
      "srt", "vtt", "ass", "ssa", "sbv", "sub", "lrc", "ttml", "scc", "subjson",
      "html", "ascii", "svg", "png", "plist", "datauri",
    ] as Format[]) {
      existing.add(f);
    }
  } else if (info.kind === "palette") {
    for (const f of [
      "ase", "gpl", "aco", "cube", "tokens", "css", "plist", "xcassets", "glsl", "svg", "png",
      "webp", "html", "datauri",
    ] as Format[]) {
      existing.add(f);
    }
  } else if (info.kind === "document") {
    for (const f of [
      "pdf", "markdown", "html", "docx", "pptx", "epub", "rtf", "svg", "png", "webp", "jpeg", "ascii", "plist", "datauri",
    ] as Format[]) {
      existing.add(f);
    }
  } else if (info.kind === "data") {
    for (const f of [
      "csv", "tsv", "xlsx", "jsondata", "jsonl", "yaml", "toml", "xmldata", "sql",
      "markdown", "html", "pdf", "svg", "png", "webp", "jpeg", "ascii", "plist", "datauri",
    ] as Format[]) {
      existing.add(f);
    }
  } else if (info.kind === "geo") {
    for (const f of [
      "geojson", "geojsonl", "kml", "kmz", "gpx", "topojson", "wkt", "polyline", "shp",
      "svg", "png", "webp", "jpeg", "html", "markdown", "pdf", "csv", "tsv", "xlsx",
      "jsondata", "jsonl", "yaml", "toml", "xmldata", "sql", "ascii", "plist", "datauri",
    ] as Format[]) {
      existing.add(f);
    }
  }
  return { ...info, export_targets: [...existing] };
}

function makeDataUrl(format: Format, base64: string, previewPngBase64?: string | null): string | null {
  if (previewPngBase64) return `data:image/png;base64,${previewPngBase64}`;
  if (["png", "jpeg", "webp", "gif", "apng", "ico", "svg"].includes(format)) {
    return `data:${FORMAT_MIME[format]};base64,${base64}`;
  }
  return null;
}

const WRONG_STACK_VECTOR_OUT = new Set<Format>(["ai", "dxf"]);
const WRONG_STACK_SCULTA_OUT = new Set<Format>(["step", "3mf"]);
const WRONG_STACK_HULLYEAH_OUT = new Set<Format>(["usda", "tscn", "urdf"]);

function toCoreOps(ops: Operation[]): Operation[] {
  // Convert RemoveBg float tolerance (0..1 UI slider) to Rust core u8 (0..255) cleanly
  return ops.map((op) => {
    if (op.op === "remove-bg") {
      return {
        ...op,
        tolerance: op.tolerance <= 1 ? Math.round(op.tolerance * 255) : Math.round(op.tolerance),
        feather: op.feather <= 1 ? Math.round(op.feather * 255) : Math.round(op.feather),
      };
    }
    return op;
  });
}

export async function pickFolder(title: string): Promise<string | null> {
  const picked = await pickFolderDetailed(title, "input");
  return picked?.path ?? null;
}

export async function pickFolderDetailed(
  title: string,
  role: "input" | "output" = "input",
): Promise<PickedFolderResult | null> {
  if (isTauriRuntime()) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const selected = await open({ directory: true, multiple: false, title });
    return typeof selected === "string"
      ? { path: selected, source: "tauri" }
      : null;
  }

  // Browser File System Access API (Chrome, Edge, Arc, Brave, Safari TP)
  type DirPickerFn = (opts?: {
    id?: string;
    mode?: "read" | "readwrite";
    startIn?: string;
  }) => Promise<FileSystemDirectoryHandle>;
  const showDirPicker = (window as unknown as { showDirectoryPicker?: DirPickerFn })
    .showDirectoryPicker;

  if (typeof showDirPicker === "function") {
    try {
      const handle = await showDirPicker({
        id: `export2-${role}`,
        mode: role === "output" ? "readwrite" : "read",
        startIn: "desktop",
      });
      let fileCount = 0;
      if (role === "input") {
        const iter = (
          handle as unknown as {
            values: () => AsyncIterable<FileSystemHandle>;
          }
        ).values();
        for await (const entry of iter) {
          if (entry.kind === "file" && SUPPORTED_EXT_RX.test(entry.name)) {
            fileCount += 1;
          }
        }
      }
      return {
        path: handle.name,
        source: "fs-access",
        handle,
        fileCount,
      };
    } catch (err) {
      if (err instanceof DOMException && err.name === "AbortError") {
        return null;
      }
      // Fall through to webkitdirectory picker if blocked (e.g. iframe / restricted origin)
    }
  }

  // Universal browser fallback: hidden <input webkitdirectory>
  return new Promise<PickedFolderResult | null>((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = true;
    input.setAttribute("webkitdirectory", "");
    input.setAttribute("directory", "");
    input.style.position = "fixed";
    input.style.left = "-9999px";
    document.body.appendChild(input);

    let settled = false;
    const finish = (result: PickedFolderResult | null) => {
      if (settled) return;
      settled = true;
      input.remove();
      resolve(result);
    };

    input.addEventListener("change", () => {
      const files = Array.from(input.files ?? []);
      if (files.length === 0) {
        finish(null);
        return;
      }
      const rel = (files[0] as File & { webkitRelativePath?: string }).webkitRelativePath ?? "";
      const folderName = rel.includes("/") ? rel.split("/")[0] : files[0].name;
      const matching = files.filter((f) => SUPPORTED_EXT_RX.test(f.name));
      finish({
        path: folderName,
        source: "webkitdirectory",
        fileCount: matching.length,
        files: matching,
      });
    });

    input.addEventListener("cancel", () => finish(null));
    input.click();
  });
}

export async function inspectAsset(params: {
  bytesBase64?: string;
  filePath?: string;
  fileName?: string;
}): Promise<InspectResponse> {
  if (isTauriRuntime()) {
    const res = await tauriInvoke<InspectResponse>("inspect_asset", {
      bytesBase64: params.bytesBase64 ?? null,
      filePath: params.filePath ?? null,
      fileName: params.fileName ?? null,
    });
    return { ...res, inspection: enrichExportTargets(res.inspection) };
  }
  const b64 = params.bytesBase64 ?? "";
  const name = params.fileName ?? "asset";

  // Native Adobe Illustrator `.ai` files routed through Clipen WASM (wrong.systems/stack)
  if (name.toLowerCase().endsWith(".ai") && b64) {
    try {
      const raw = base64ToUint8Array(b64);
      const clipped = await runClipenConvert({
        sourceKind: "ai",
        bytes: raw,
        targetFormat: "svg",
        repair: true,
      });
      const svgB64 = uint8ArrayToBase64(clipped.bytes);
      const inspected = await wasmInspect(svgB64, name.replace(/\.ai$/i, ".svg"));
      return {
        inspection: enrichExportTargets({ ...inspected.inspection, format: "ai", byte_size: raw.length }),
        previewDataUrl: `data:image/svg+xml;base64,${svgB64}`,
      };
    } catch {
      // fall through
    }
  }

  // Real pure-Rust `export2-wasm` engine in the browser
  if (b64) {
    try {
      const w = await wasmInspect(b64, name);
      const info = enrichExportTargets(w.inspection);
      return {
        inspection: info,
        previewDataUrl: makeDataUrl(info.format, b64, w.previewPngBase64),
      };
    } catch {
      // Fallback to JS engine if WASM fails to load
    }
  }
  const fb = await browserFallbackInspect(b64, name);
  return { ...fb, inspection: enrichExportTargets(fb.inspection) };
}

export async function previewPipeline(params: {
  bytesBase64?: string;
  filePath?: string;
  fileName?: string;
  ops: Operation[];
  targetFormat: Format | null;
  quality?: number | null;
}): Promise<PreviewResponse> {
  const started = performance.now();
  const b64 = params.bytesBase64 ?? "";
  const fileName = params.fileName ?? "asset";
  const target = params.targetFormat;

  // 1. Route wrong.systems/stack specialized targets (Clipen, Hullyeah, Sculta) in real WASM
  if (b64 && target) {
    const lower = fileName.toLowerCase();
    const is3dSource = lower.endsWith(".glb") || lower.endsWith(".obj") || lower.endsWith(".stl");
    const isSvgOrAi = lower.endsWith(".svg") || lower.endsWith(".ai");
    const isRasterSource = /\.(png|jpe?g|webp|gif|psd|tiff?|tga|ico|icns)$/i.test(lower);
    const decimateOp = params.ops.find(
      (o): o is Extract<Operation, { op: "decimate-3d" }> => o.op === "decimate-3d",
    );
    const centerOp = params.ops.find((o) => o.op === "center-3d");

    // 1a. Sculta WASM: 3D -> Analytic STEP / 3MF / Dimensioned Blueprint SVG
    if (is3dSource && (WRONG_STACK_SCULTA_OUT.has(target) || target === "svg")) {
      const beforeRes = await inspectAsset({ bytesBase64: b64, fileName });
      const rawBytes = base64ToUint8Array(b64);
      const sc = await runScultaExport3d(rawBytes, fileName, target as "step" | "3mf" | "svg");
      const outB64 = uint8ArrayToBase64(sc.bytes);
      const previewUrl =
        target === "svg"
          ? `data:image/svg+xml;base64,${outB64}`
          : sc.previewPngBytes
            ? `data:image/png;base64,${uint8ArrayToBase64(sc.previewPngBytes)}`
            : null;
      return {
        sourceFormat: beforeRes.inspection.format,
        outputFormat: target,
        before: beforeRes.inspection,
        after: { ...beforeRes.inspection, format: target, byte_size: sc.bytes.length },
        beforeDataUrl: beforeRes.previewDataUrl,
        afterDataUrl: previewUrl,
        afterTextSnippet:
          target === "step" || target === "svg"
            ? new TextDecoder().decode(sc.bytes.slice(0, 1400))
            : `3MF archive (${sc.bytes.length} bytes) exported via Sculta WASM`,
        outputBase64: outB64,
        engineUsed: "Sculta WASM",
        appliedOps: [...params.ops.map((o) => o.op), `sculta -> ${target}`],
        elapsedMs: Math.max(1, Math.round(performance.now() - started)),
      };
    }

    // 1a-ii. Cross-engine 3D -> Animated Turntable GIF (Sculta 5-view render -> export2-wasm GIF)
    if (is3dSource && target === "gif") {
      const beforeRes = await inspectAsset({ bytesBase64: b64, fileName });
      const frames = await renderScultaTurntableFrames(base64ToUint8Array(b64), fileName);
      const gifRes = await wasmAssembleGif({ items: frames, fps: 3 });
      const byteSize = Math.round((gifRes.gifBase64.length * 3) / 4);
      return {
        sourceFormat: beforeRes.inspection.format,
        outputFormat: "gif",
        before: beforeRes.inspection,
        after: {
          ...beforeRes.inspection,
          format: "gif",
          kind: "raster",
          width: 320,
          height: 320,
          byte_size: byteSize,
        },
        beforeDataUrl: beforeRes.previewDataUrl,
        afterDataUrl: `data:image/gif;base64,${gifRes.gifBase64}`,
        afterTextSnippet: `3D Turntable GIF (${gifRes.frames} views @ 3 fps, ${byteSize} bytes)`,
        outputBase64: gifRes.gifBase64,
        engineUsed: "Sculta -> GIF",
        appliedOps: [...params.ops.map((o) => o.op), "sculta 5-view turntable -> gif"],
        elapsedMs: Math.max(1, Math.round(performance.now() - started)),
      };
    }

    // 1a-iii. Cross-engine 2D (SVG / AI / PNG) -> 3D Extrude (Clipen .forma -> Sculta GLB/STEP/3MF)
    if (
      (isSvgOrAi || isRasterSource) &&
      (target === "glb" || target === "step" || target === "3mf")
    ) {
      const interFmt: Format = isSvgOrAi ? "svg" : "png";
      const pre = await wasmProcess({
        bytesBase64: b64,
        fileName,
        ops: toCoreOps(params.ops),
        targetFormat: interFmt,
        quality: params.quality,
      });
      const extruded = await runClipenToSculta3d({
        sourceKind: lower.endsWith(".ai") ? "ai" : isSvgOrAi ? "svg" : "png",
        bytes: base64ToUint8Array(pre.outputBase64),
        targetFormat: target,
        traceColors: 6,
      });
      const outB64 = uint8ArrayToBase64(extruded.bytes);
      const isoUrl = `data:image/png;base64,${uint8ArrayToBase64(extruded.previewPngBytes)}`;
      return {
        sourceFormat: pre.sourceFormat,
        outputFormat: target,
        before: enrichExportTargets(pre.before),
        after: enrichExportTargets({
          ...pre.after,
          format: target,
          kind: "model3d",
          byte_size: extruded.bytes.length,
        }),
        beforeDataUrl: makeDataUrl(pre.sourceFormat, b64, null),
        afterDataUrl: isoUrl,
        afterTextSnippet:
          target === "step"
            ? new TextDecoder().decode(extruded.bytes.slice(0, 1400))
            : `Extruded ${extruded.partsCount} 3D parts via Clipen -> Sculta (${extruded.bytes.length} bytes)\n\n${extruded.formaScript.slice(0, 600)}`,
        outputBase64: outB64,
        engineUsed: "Clipen -> Sculta",
        appliedOps: [...pre.appliedOps, `clipen .forma -> sculta extrude (${extruded.partsCount} parts) -> ${target}`],
        elapsedMs: Math.max(1, Math.round(performance.now() - started)),
      };
    }

    // 1b. Hullyeah WASM: 3D conditioning (decimate/weld/UV/hulls) or USDA/TSCN/URDF/Studio Clay PNG
    if (
      is3dSource &&
      (WRONG_STACK_HULLYEAH_OUT.has(target) ||
        (decimateOp && (target === "glb" || target === "obj" || target === "stl" || target === "png")) ||
        target === "png")
    ) {
      try {
        const beforeRes = await inspectAsset({ bytesBase64: b64, fileName });
        const ext: "glb" | "obj" | "stl" = lower.endsWith(".obj")
          ? "obj"
          : lower.endsWith(".stl")
            ? "stl"
            : "glb";
        const hull = await runHullyeahOn3d(
          base64ToUint8Array(b64),
          ext,
          target as "glb" | "obj" | "stl" | "usda" | "tscn" | "urdf" | "png",
          {
            repair: decimateOp?.repair ?? true,
            decimateRatio: decimateOp?.ratio ?? null,
            uvPack: decimateOp?.uv_pack ?? false,
            convexHulls: decimateOp?.convex_hulls ?? false,
            centerGround: Boolean(centerOp),
          },
        );
        const outB64 = uint8ArrayToBase64(hull.bytes);
        const previewUrl = hull.previewPngBytes
          ? `data:image/png;base64,${uint8ArrayToBase64(hull.previewPngBytes)}`
          : null;
        const textOut =
          target === "usda" || target === "tscn" || target === "urdf" || target === "obj"
            ? new TextDecoder().decode(hull.bytes.slice(0, 1400))
            : hull.diagnostics.slice(0, 1000);
        return {
          sourceFormat: beforeRes.inspection.format,
          outputFormat: target,
          before: beforeRes.inspection,
          after: { ...beforeRes.inspection, format: target, byte_size: hull.bytes.length },
          beforeDataUrl: beforeRes.previewDataUrl,
          afterDataUrl: previewUrl,
          afterTextSnippet: textOut,
          outputBase64: outB64,
          engineUsed: "Hullyeah WASM",
          appliedOps: [...params.ops.map((o) => o.op), `hullyeah -> ${target}`],
          elapsedMs: Math.max(1, Math.round(performance.now() - started)),
        };
      } catch {
        // Fall through to export2-wasm if Hullyeah rejects a mesh
      }
    }

    // 1c. Clipen WASM: Vector -> AI/PDF/DXF or Raster -> real Bezier SVG/AI/DXF
    if (
      (isSvgOrAi && (WRONG_STACK_VECTOR_OUT.has(target) || target === "pdf")) ||
      (isRasterSource && (target === "svg" || WRONG_STACK_VECTOR_OUT.has(target)))
    ) {
      try {
        // First run export2-wasm ops (recolor, remove-bg, adjust-color, etc.) to get clean intermediate
        const interFmt: Format = isSvgOrAi ? "svg" : "png";
        const pre = await wasmProcess({
          bytesBase64: b64,
          fileName,
          ops: toCoreOps(params.ops),
          targetFormat: interFmt,
          quality: params.quality,
        });
        const clip = await runClipenConvert({
          sourceKind: lower.endsWith(".ai") ? "ai" : isSvgOrAi ? "svg" : "png",
          bytes: base64ToUint8Array(pre.outputBase64),
          targetFormat: target as "svg" | "ai" | "pdf" | "dxf",
          repair: true,
          traceColors: 8,
        });
        const outB64 = uint8ArrayToBase64(clip.bytes);
        const afterUrl = clip.previewSvg
          ? `data:image/svg+xml;base64,${uint8ArrayToBase64(new TextEncoder().encode(clip.previewSvg))}`
          : null;
        return {
          sourceFormat: pre.sourceFormat,
          outputFormat: target,
          before: enrichExportTargets(pre.before),
          after: enrichExportTargets({ ...pre.after, format: target, byte_size: clip.bytes.length }),
          beforeDataUrl: makeDataUrl(pre.sourceFormat, b64, null),
          afterDataUrl: afterUrl,
          afterTextSnippet:
            target === "svg" || target === "dxf"
              ? new TextDecoder().decode(clip.bytes.slice(0, 1400))
              : `${target.toUpperCase()} (${clip.bytes.length} bytes) via Clipen WASM\n${clip.diagnostics}`,
          outputBase64: outB64,
          engineUsed: "Clipen WASM",
          appliedOps: [...pre.appliedOps, `clipen -> ${target}`],
          elapsedMs: Math.max(1, Math.round(performance.now() - started)),
        };
      } catch {
        // Fall through to export2-wasm
      }
    }
  }

  // 2. Native Tauri backend when running desktop app
  if (isTauriRuntime()) {
    const res = await tauriInvoke<PreviewResponse>("preview_pipeline", {
      req: {
        bytesBase64: params.bytesBase64 ?? null,
        filePath: params.filePath ?? null,
        fileName: params.fileName ?? null,
        ops: toCoreOps(params.ops),
        targetFormat: params.targetFormat,
        quality: params.quality ?? null,
      },
    });
    return {
      ...res,
      before: enrichExportTargets(res.before),
      after: enrichExportTargets(res.after),
      engineUsed: "export2-core (Native)",
    };
  }

  // 3. Real pure-Rust `export2-wasm` in the browser
  if (b64) {
    try {
      const w = await wasmProcess({
        bytesBase64: b64,
        fileName,
        ops: toCoreOps(params.ops),
        targetFormat: params.targetFormat,
        quality: params.quality,
      });
      const textFormats = new Set<Format>([
        "svg",
        "smil",
        "tsx",
        "vue",
        "svelte",
        "vectordrawable",
        "swiftui",
        "hpgl",
        "geojson",
        "html",
        "ascii",
        "ansi",
        "tokens",
        "css",
        "tres",
        "plist",
        "xcassets",
        "glsl",
        "datauri",
        "xbm",
        "xpm",
        "gpl",
        "cube",
        "eps",
        "ps",
        "lottie",
        "gltf",
        "obj",
        "ply",
        "off",
        "xyz",
        "pcd",
        "dae",
        "x3d",
        "wrl",
        "gcode",
        "fbx",
        "mjcf",
        "scad",
        "m3u8",
        "srt",
        "vtt",
        "ass",
        "ssa",
        "sbv",
        "sub",
        "lrc",
        "ttml",
        "scc",
        "subjson",
        "markdown",
        "rtf",
        "csv",
        "tsv",
        "jsondata",
        "jsonl",
        "yaml",
        "toml",
        "xmldata",
        "sql",
        "xcstrings",
        "strings",
        "android-xml",
        "arb",
        "po",
        "xliff",
        "properties",
        "ini",
        "env",
        "ics",
        "vcf",
        "geojsonl",
        "kml",
        "gpx",
        "topojson",
        "wkt",
        "polyline",
        "fasta",
        "fastq",
        "genbank",
        "gff3",
        "bed",
        "biovcf",
        "pdb",
        "mmcif",
        "sdf",
        "dxf",
        "gerber",
        "excellon",
        "kicad-pcb",
        "step",
        "iges",
      ]);
      const snippet = textFormats.has(w.outputFormat)
        ? new TextDecoder().decode(base64ToUint8Array(w.outputBase64)).slice(0, 1800)
        : w.outputFormat === "pdf"
          ? `PDF-1.4 Document (${w.outputBytes} bytes) encoded via export2-wasm`
          : w.outputFormat === "usdz"
            ? `Apple AR / VisionOS USDZ Archive (${w.outputBytes} bytes, 64-byte aligned scene.usda)`
            : w.outputFormat === "dotlottie"
              ? `dotLottie (.lottie) Archive (${w.outputBytes} bytes: manifest.json + animations/main.json)`
              : w.outputFormat === "ase" || w.outputFormat === "aco"
                ? `Adobe ${w.outputFormat.toUpperCase()} Binary Swatch Palette (${w.outputBytes} bytes, ${w.after.colors.length} swatches)`
                : w.outputFormat === "exr" || w.outputFormat === "fits" || w.outputFormat === "pcx"
                  ? `${w.outputFormat.toUpperCase()} Studio Raster (${w.outputBytes} bytes) decoded & previewed via export2-wasm`
                  : null;
      return {
        sourceFormat: w.sourceFormat,
        outputFormat: w.outputFormat,
        before: enrichExportTargets(w.before),
        after: enrichExportTargets(w.after),
        beforeDataUrl: makeDataUrl(w.sourceFormat, b64, null),
        afterDataUrl: makeDataUrl(w.outputFormat, w.outputBase64, w.previewPngBase64),
        afterTextSnippet: snippet,
        outputBase64: w.outputBase64,
        engineUsed: "export2-wasm",
        appliedOps: w.appliedOps,
        elapsedMs: Math.max(1, Math.round(performance.now() - started)),
      };
    } catch {
      // Fallback to JS engine if WASM fails
    }
  }

  const fb = await browserFallbackPreview(
    b64,
    fileName,
    params.ops,
    params.targetFormat,
    params.quality ?? 88,
  );
  return { ...fb, engineUsed: "Canvas Fallback" };
}

export async function diffAssets(params: {
  beforeBase64: string;
  afterBase64: string;
  beforeName?: string;
  afterName?: string;
}): Promise<DiffResponse> {
  const res = await wasmDiff(params);
  return {
    diff: res.diff,
    heatmapDataUrl: res.heatmapPngBase64
      ? `data:image/png;base64,${res.heatmapPngBase64}`
      : null,
  };
}

export async function combinePackAtlas(params: {
  items: { name: string; bytesBase64: string }[];
  padding: number;
  maxWidth: number;
}): Promise<{ dataUrl: string; manifest: AtlasManifest; byteSize: number }> {
  const res = await wasmPackAtlas(params);
  return {
    dataUrl: `data:image/png;base64,${res.imageBase64}`,
    manifest: res.manifest,
    byteSize: Math.round((res.imageBase64.length * 3) / 4),
  };
}

export async function combineContactSheet(params: {
  items: { name: string; bytesBase64: string }[];
  columns: number;
  cellSize: number;
  gap: number;
  background: string;
  format: Format;
}): Promise<{ dataUrl: string; base64: string; format: Format; width: number; height: number; byteSize: number }> {
  const res = await wasmContactSheet(params);
  const mime = res.format === "pdf" ? "application/pdf" : "image/png";
  return {
    dataUrl: `data:${mime};base64,${res.imageBase64}`,
    base64: res.imageBase64,
    format: res.format,
    width: res.width,
    height: res.height,
    byteSize: Math.round((res.imageBase64.length * 3) / 4),
  };
}

export async function combineAssembleGif(params: {
  items: { name: string; bytesBase64: string }[];
  fps: number;
}): Promise<{ dataUrl: string; frames: number; byteSize: number }> {
  const res = await wasmAssembleGif(params);
  return {
    dataUrl: `data:image/gif;base64,${res.gifBase64}`,
    frames: res.frames,
    byteSize: Math.round((res.gifBase64.length * 3) / 4),
  };
}

export async function auditAssets(params: {
  items: { name: string; bytesBase64: string }[];
  policy: AssetPolicy;
  fix: boolean;
}): Promise<AuditReport> {
  return wasmCheckAssets(params);
}

export function matchRuleForAsset(
  asset: QueuedAsset,
  rules: WorkbenchRule[],
): WorkbenchRule | null {
  for (const rule of rules) {
    if (rule.enabled === false) {
      continue;
    }
    if (rule.formats.length > 0 && !rule.formats.includes(asset.inspection.format)) {
      continue;
    }
    if (rule.when.hasHiddenLayers && !asset.inspection.layers.some((l) => !l.visible)) {
      continue;
    }
    if (rule.when.minWidth && (asset.inspection.width == null || asset.inspection.width < rule.when.minWidth)) {
      continue;
    }
    if (rule.when.hasAnimations) {
      const hasAnim =
        asset.inspection.kind === "animation" ||
        (asset.inspection.kind !== "audio" &&
          Boolean(
            asset.inspection.animation &&
              ((asset.inspection.animation.frames ?? 0) > 1 ||
                asset.inspection.animation.clips.length > 0),
          )) ||
        Boolean(asset.inspection.scene3d && asset.inspection.scene3d.animation_count > 0);
      if (!hasAnim) continue;
    }
    if (rule.when.containsColor) {
      const targetHex = rule.when.containsColor.toLowerCase();
      if (!asset.inspection.colors.some((c) => c.toLowerCase() === targetHex)) {
        continue;
      }
    }
    return rule;
  }
  return null;
}

function yamlScalar(value: string): string {
  // Always quote empty, leading/trailing whitespace, YAML keywords, numbers, dates,
  // leading '-' / '.' (sequence / document markers / .inf / .nan), or non-plain characters.
  if (
    value.length > 0 &&
    /^[A-Za-z_][A-Za-z0-9._/ -]*$/.test(value) &&
    value.trim() === value &&
    !/^(true|false|null|yes|no|on|off|y|n|~)$/i.test(value)
  ) {
    return value;
  }
  return JSON.stringify(value);
}

export function buildMultiRuleYaml(name: string, rules: WorkbenchRule[]): string {
  const enabledRules = rules.filter((r) => r.enabled !== false);
  if (enabledRules.length === 0) {
    return `name: ${yamlScalar(name)}\nrules: []`;
  }
  const lines = [`name: ${yamlScalar(name)}`, `rules:`];
  for (const rule of enabledRules) {
    const activeOps = rule.steps.filter((s) => s.enabled).map((s) => s.op);
    const outFmt = rule.targetFormat ?? rule.formats[0] ?? "png";
    const single = buildYamlRecipe(
      name,
      rule.formats[0] ?? "png",
      activeOps,
      outFmt,
      rule.quality,
      rule.when,
      rule.fanout,
    );
    const ruleLines = single.split("\n").slice(2);
    if (ruleLines[0]) {
      ruleLines[0] = `  - name: ${yamlScalar(rule.name)}`;
    }
    if (rule.formats.length > 0) {
      const fmtIdx = ruleLines.findIndex((l) => l.trim().startsWith("formats:"));
      if (fmtIdx >= 0) {
        ruleLines[fmtIdx] = `      formats: [${rule.formats.join(", ")}]`;
      }
    }
    lines.push(...ruleLines);
  }
  return lines.join("\n");
}

export async function exportSingleFile(params: {
  filePath: string;
  outputDir: string;
  ops: Operation[];
  spec: OutputSpec;
}): Promise<{ output: string; output_bytes: number; elapsed_ms: number }> {
  return tauriInvoke("export_single", { req: params });
}

export interface BatchItemOutcome {
  id: string;
  fileName: string;
  outputPath: string | null;
  inputBytes: number;
  outputBytes: number;
  elapsedMs: number;
  error: string | null;
}

export async function exportBatchFiles(params: {
  items: {
    id: string;
    fileName: string;
    filePath?: string;
    bytesBase64?: string;
    targetFormat?: Format | null;
  }[];
  outputDir: string;
  ops: Operation[];
  quality?: number | null;
}): Promise<BatchItemOutcome[]> {
  return tauriInvoke("export_batch_files", { req: params });
}

export function triggerBrowserDownload(
  fileName: string,
  targetFormat: Format | "yaml" | "json" | "zip",
  dataUrl: string | null,
  textSnippet: string | null,
  rawBase64?: string | null,
): void {
  const stem = fileName.replace(/\.[^.]+$/, "");
  const extMap: Partial<Record<Format, string>> = {
    jpeg: "jpg",
    lottie: "json",
    dotlottie: "lottie",
    smil: "smil.svg",
    vectordrawable: "vd.xml",
    swiftui: "swift",
    tokens: "tokens.json",
    ascii: "txt",
    ansi: "ans",
    midi: "mid",
    xcassets: "xcassets.json",
    datauri: "uri.txt",
    subjson: "sub.json",
    markdown: "md",
    jsondata: "json",
    xmldata: "xml",
    "android-xml": "android.xml",
  };
  const ext =
    targetFormat === "yaml" || targetFormat === "json" || targetFormat === "zip"
      ? targetFormat
      : (extMap[targetFormat] ?? targetFormat);
  const outName =
    targetFormat === "yaml"
      ? `${stem}.yaml`
      : targetFormat === "json"
        ? `${stem}.json`
        : targetFormat === "zip"
          ? `${stem}.zip`
          : `${stem}.export2.${ext}`;
  const a = document.createElement("a");
  let revokeUrl: string | null = null;
  if (rawBase64) {
    const bytes = base64ToUint8Array(rawBase64);
    const mime =
      targetFormat === "yaml"
        ? "text/yaml"
        : targetFormat === "json"
          ? "application/json"
          : targetFormat === "zip"
            ? "application/zip"
            : (FORMAT_MIME[targetFormat] ?? "application/octet-stream");
    const blob = new Blob([bytes.buffer as ArrayBuffer], { type: mime });
    revokeUrl = URL.createObjectURL(blob);
    a.href = revokeUrl;
  } else if (dataUrl) {
    a.href = dataUrl;
  } else if (textSnippet != null) {
    const blob = new Blob([textSnippet], { type: "text/plain;charset=utf-8" });
    revokeUrl = URL.createObjectURL(blob);
    a.href = revokeUrl;
  } else {
    return;
  }
  a.download = outName;
  document.body.appendChild(a);
  a.click();
  a.remove();
  if (revokeUrl) {
    window.setTimeout(() => URL.revokeObjectURL(revokeUrl!), 2000);
  }
}

export async function bundleOutputsZip(
  items: { path: string; bytesBase64: string; inputBytes?: number; format?: string }[],
): Promise<BundleZipResult> {
  return wasmBundleZip({ items });
}

export async function compileNaturalLanguage(prompt: string): Promise<CompiledIntent> {
  return wasmCompileNl(prompt);
}

export async function explodeAssetToZip(
  bytesBase64: string,
  fileName?: string,
): Promise<ExplodeZipResult> {
  return wasmExplodeAsset(bytesBase64, fileName);
}

export async function combineAssembleApng(params: {
  items: { name: string; bytesBase64: string }[];
  fps?: number;
}): Promise<{ dataUrl: string; frames: number; byteSize: number; base64: string }> {
  const res = await wasmAssembleApng(params);
  const raw = base64ToUint8Array(res.apngBase64);
  return {
    dataUrl: `data:image/apng;base64,${res.apngBase64}`,
    frames: res.frames,
    byteSize: raw.byteLength,
    base64: res.apngBase64,
  };
}

export async function combineMergePdf(params: {
  items: { name: string; bytesBase64: string }[];
}): Promise<{
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  pageCount: number;
  wordCount: number;
  embeddedImages: number;
}> {
  const res = await wasmDocMerge(params);
  return {
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    pageCount: res.pageCount,
    wordCount: res.wordCount,
    embeddedImages: res.embeddedImages,
  };
}

export async function combineMergeXlsx(params: {
  items: { name: string; bytesBase64: string }[];
}): Promise<{
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  sheetNames: string[];
  rowCount: number;
  columnCount: number;
}> {
  const res = await wasmDataMerge(params);
  return {
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    sheetNames: res.sheetNames,
    rowCount: res.rowCount,
    columnCount: res.columnCount,
  };
}

export async function combineMergeLocales(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  entryCount: number;
  locales: string[];
  missingTranslations: number;
}> {
  const res = await wasmLocMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    entryCount: res.entryCount,
    locales: res.locales,
    missingTranslations: res.missingTranslations,
  };
}

export async function combineMergeGeo(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  featureCount: number;
  vertexCount: number;
  totalLengthKm: number;
  totalAreaKm2: number;
}> {
  const res = await wasmGeoMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    featureCount: res.featureCount,
    vertexCount: res.vertexCount,
    totalLengthKm: res.totalLengthKm,
    totalAreaKm2: res.totalAreaKm2,
  };
}

export async function combineMergeBio(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  recordCount: number;
  totalBpOrAa: number;
  atomCount: number;
  molecularFormula: string | null;
}> {
  const res = await wasmBioMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    recordCount: res.recordCount,
    totalBpOrAa: res.totalBpOrAa,
    atomCount: res.atomCount,
    molecularFormula: res.molecularFormula,
  };
}

export async function combineMergeCad(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  entityCount: number;
  layerCount: number;
  widthMm: number;
  heightMm: number;
  cutLengthMm: number;
}> {
  const res = await wasmCadMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    entityCount: res.entityCount,
    layerCount: res.layerCount,
    widthMm: res.widthMm,
    heightMm: res.heightMm,
    cutLengthMm: res.cutLengthMm,
  };
}

export async function combineMergeMusic(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  trackCount: number;
  noteCount: number;
  durationSecs: number;
  tempoBpm: number;
}> {
  const res = await wasmMusicMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    trackCount: res.trackCount,
    noteCount: res.noteCount,
    durationSecs: res.durationSecs,
    tempoBpm: res.tempoBpm,
  };
}

export async function combineMergeArchives(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  entryCount: number;
  uncompressedBytes: number;
  rootSha256: string;
}> {
  const res = await wasmArchiveMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    entryCount: res.entryCount,
    uncompressedBytes: res.uncompressedBytes,
    rootSha256: res.rootSha256,
  };
}

export async function combineMergeWeb(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  itemCount: number;
  attachmentCount: number;
  piiFindings: number;
  trackingFindings: number;
  totalDurationMs: number;
}> {
  const res = await wasmWebMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    itemCount: res.itemCount,
    attachmentCount: res.attachmentCount,
    piiFindings: res.piiFindings,
    trackingFindings: res.trackingFindings,
    totalDurationMs: res.totalDurationMs,
  };
}

export async function combineMergeLogs(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  entryCount: number;
  errorCount: number;
  piiFindings: number;
  p95Ms?: number | null;
}> {
  const res = await wasmLogMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    entryCount: res.entryCount,
    errorCount: res.errorCount,
    piiFindings: res.piiFindings,
    p95Ms: res.p95Ms,
  };
}

export async function combineMergeSecurity(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  itemCount: number;
  privateKeyCount: number;
  expiredCount: number;
}> {
  const res = await wasmSecMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    itemCount: res.itemCount,
    privateKeyCount: res.privateKeyCount,
    expiredCount: res.expiredCount,
  };
}

export async function combineMergeNetwork(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  recordCount: number;
  totalBytes: number;
}> {
  const res = await wasmNetMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    recordCount: res.recordCount,
    totalBytes: res.totalBytes,
  };
}

export async function combineMergeDevops(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  itemCount: number;
  secretFindings: number;
  securityFindings: number;
}> {
  const res = await wasmDevopsMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    itemCount: res.itemCount,
    secretFindings: res.secretFindings,
    securityFindings: res.securityFindings,
  };
}

export async function combineMergeFinance(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  transactionCount: number;
  netCashflow: number;
  piiFindings: number;
}> {
  const res = await wasmFinMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    transactionCount: res.transactionCount,
    netCashflow: res.netCashflow,
    piiFindings: res.piiFindings,
  };
}

export async function combineMergeAcademic(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  citationCount: number;
  tripleCount: number;
  nodeCount: number;
  edgeCount: number;
}> {
  const res = await wasmAcadMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    citationCount: res.citationCount,
    tripleCount: res.tripleCount,
    nodeCount: res.nodeCount,
    edgeCount: res.edgeCount,
  };
}

export async function combineMergeMl(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  tensorCount: number;
  totalParams: number;
  exampleCount: number;
  vocabSize: number;
}> {
  const res = await wasmMlMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    tensorCount: res.tensorCount,
    totalParams: res.totalParams,
    exampleCount: res.exampleCount,
    vocabSize: res.vocabSize,
  };
}

export async function combineMergeMed(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  patientCount: number;
  observationCount: number;
  abnormalCount: number;
  channelCount: number;
}> {
  const res = await wasmMedMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    patientCount: res.patientCount,
    observationCount: res.observationCount,
    abnormalCount: res.abnormalCount,
    channelCount: res.channelCount,
  };
}

export async function combineMergeGame(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  layerCount: number;
  regionCount: number;
  materialCount: number;
  nodeCount: number;
}> {
  const res = await wasmGameMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    layerCount: res.layerCount,
    regionCount: res.regionCount,
    materialCount: res.materialCount,
    nodeCount: res.nodeCount,
  };
}

export async function combineMergeTelemetry(params: {
  items: { name: string; bytesBase64: string }[];
  targetFormat?: Format;
}): Promise<{
  format: Format;
  previewDataUrl: string | null;
  base64: string;
  byteSize: number;
  inputCount: number;
  messageCount: number;
  signalCount: number;
  linkCount: number;
  errorCount: number;
}> {
  const res = await wasmTelemetryMerge(params);
  return {
    format: res.format,
    previewDataUrl: res.previewPngBase64
      ? `data:image/png;base64,${res.previewPngBase64}`
      : null,
    base64: res.outputBase64,
    byteSize: res.byteSize,
    inputCount: res.inputCount,
    messageCount: res.messageCount,
    signalCount: res.signalCount,
    linkCount: res.linkCount,
    errorCount: res.errorCount,
  };
}

export async function startWatchFolder(params: {
  recipe: Recipe;
  watchDir: string;
  outputDir: string;
}): Promise<WatchStatus> {
  if (!isTauriRuntime()) {
    return { running: true, watchDir: params.watchDir, outputDir: params.outputDir };
  }
  return tauriInvoke<WatchStatus>("start_watch", { req: params });
}

export async function stopWatchFolder(): Promise<WatchStatus> {
  if (!isTauriRuntime()) {
    return { running: false, watchDir: null, outputDir: null };
  }
  return tauriInvoke<WatchStatus>("stop_watch");
}

export async function subscribeWatchEvents(
  onEntry: (entry: WatchLogEntry) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  const { listen } = await import("@tauri-apps/api/event");
  const unlisten = await listen<Omit<WatchLogEntry, "id" | "timestamp">>(
    "export2://watch-event",
    (event) => {
      onEntry({
        ...event.payload,
        id: crypto.randomUUID(),
        timestamp: new Date().toLocaleTimeString(),
      });
    },
  );
  return unlisten;
}

function shellQuote(value: string): string {
  const escaped = value
    .replace(/\\/g, "\\\\")
    .replace(/"/g, '\\"')
    .replace(/\$/g, "\\$")
    .replace(/`/g, "\\`")
    .replace(/\r?\n/g, " ");
  return `"${escaped}"`;
}

export function buildCliCommand(
  fileName: string,
  ops: Operation[],
  targetFormat: Format,
  quality?: number | null,
): string {
  const stem = fileName.replace(/\.[^.]+$/, "");
  const extMap: Partial<Record<Format, string>> = {
    jpeg: "jpg",
    lottie: "json",
    dotlottie: "lottie",
    smil: "smil.svg",
    vectordrawable: "vd.xml",
    swiftui: "swift",
    tokens: "tokens.json",
    ascii: "txt",
    ansi: "ans",
    midi: "mid",
    xcassets: "xcassets.json",
    datauri: "uri.txt",
    subjson: "sub.json",
    markdown: "md",
    jsondata: "json",
    xmldata: "xml",
    "android-xml": "android.xml",
    genbank: "gbk",
    biovcf: "bio.vcf",
    mmcif: "cif",
    gerber: "gbr",
    excellon: "drl",
    "kicad-pcb": "kicad_pcb",
    lilypond: "ly",
    chordpro: "cho",
    gzip: "gz",
  };
  const ext = extMap[targetFormat] ?? targetFormat;
  const hasVideoOp = ops.some((o) => o.op.startsWith("video-"));
  const hasDocOp =
    !hasVideoOp && ops.some((o) => o.op.startsWith("doc-"));
  const hasDataOp =
    !hasVideoOp && !hasDocOp && ops.some((o) => o.op.startsWith("data-"));
  const hasLocOp =
    !hasVideoOp && !hasDocOp && !hasDataOp && ops.some((o) => o.op.startsWith("loc-"));
  const hasGeoOp =
    !hasVideoOp && !hasDocOp && !hasDataOp && !hasLocOp && ops.some((o) => o.op.startsWith("geo-"));
  const hasBioOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    ops.some((o) => o.op.startsWith("bio-"));
  const hasCadOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    ops.some((o) => o.op.startsWith("cad-"));
  const hasMusicOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    !hasCadOp &&
    ops.some((o) => o.op.startsWith("music-"));
  const hasArchiveOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    !hasCadOp &&
    !hasMusicOp &&
    ops.some((o) => o.op.startsWith("archive-"));
  const hasWebOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    !hasCadOp &&
    !hasMusicOp &&
    !hasArchiveOp &&
    ops.some((o) => o.op.startsWith("web-"));
  const hasLogOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    !hasCadOp &&
    !hasMusicOp &&
    !hasArchiveOp &&
    !hasWebOp &&
    ops.some((o) => o.op.startsWith("log-"));
  const hasSecOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    !hasCadOp &&
    !hasMusicOp &&
    !hasArchiveOp &&
    !hasWebOp &&
    !hasLogOp &&
    ops.some((o) => o.op.startsWith("sec-"));
  const hasNetOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    !hasCadOp &&
    !hasMusicOp &&
    !hasArchiveOp &&
    !hasWebOp &&
    !hasLogOp &&
    !hasSecOp &&
    ops.some((o) => o.op.startsWith("net-"));
  const hasDevopsOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    !hasCadOp &&
    !hasMusicOp &&
    !hasArchiveOp &&
    !hasWebOp &&
    !hasLogOp &&
    !hasSecOp &&
    !hasNetOp &&
    ops.some((o) => o.op.startsWith("devops-"));
  const hasFinOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    !hasCadOp &&
    !hasMusicOp &&
    !hasArchiveOp &&
    !hasWebOp &&
    !hasLogOp &&
    !hasSecOp &&
    !hasNetOp &&
    !hasDevopsOp &&
    ops.some((o) => o.op.startsWith("fin-"));
  const hasAcadOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    !hasCadOp &&
    !hasMusicOp &&
    !hasArchiveOp &&
    !hasWebOp &&
    !hasLogOp &&
    !hasSecOp &&
    !hasNetOp &&
    !hasDevopsOp &&
    !hasFinOp &&
    ops.some((o) => o.op.startsWith("acad-"));
  const hasMlOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    !hasCadOp &&
    !hasMusicOp &&
    !hasArchiveOp &&
    !hasWebOp &&
    !hasLogOp &&
    !hasSecOp &&
    !hasNetOp &&
    !hasDevopsOp &&
    !hasFinOp &&
    !hasAcadOp &&
    ops.some((o) => o.op.startsWith("ml-"));
  const hasMedOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    !hasCadOp &&
    !hasMusicOp &&
    !hasArchiveOp &&
    !hasWebOp &&
    !hasLogOp &&
    !hasSecOp &&
    !hasNetOp &&
    !hasDevopsOp &&
    !hasFinOp &&
    !hasAcadOp &&
    !hasMlOp &&
    ops.some((o) => o.op.startsWith("med-"));
  const hasGameOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    !hasCadOp &&
    !hasMusicOp &&
    !hasArchiveOp &&
    !hasWebOp &&
    !hasLogOp &&
    !hasSecOp &&
    !hasNetOp &&
    !hasDevopsOp &&
    !hasFinOp &&
    !hasAcadOp &&
    !hasMlOp &&
    !hasMedOp &&
    ops.some((o) => o.op.startsWith("game-"));
  const hasTelemOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    !hasCadOp &&
    !hasMusicOp &&
    !hasArchiveOp &&
    !hasWebOp &&
    !hasLogOp &&
    !hasSecOp &&
    !hasNetOp &&
    !hasDevopsOp &&
    !hasFinOp &&
    !hasAcadOp &&
    !hasMlOp &&
    !hasMedOp &&
    !hasGameOp &&
    ops.some((o) => o.op.startsWith("telem-"));
  const hasPhotoOp =
    !hasVideoOp &&
    !hasDocOp &&
    !hasDataOp &&
    !hasLocOp &&
    !hasGeoOp &&
    !hasBioOp &&
    !hasCadOp &&
    !hasMusicOp &&
    !hasArchiveOp &&
    !hasWebOp &&
    !hasLogOp &&
    !hasSecOp &&
    !hasNetOp &&
    !hasDevopsOp &&
    !hasFinOp &&
    !hasAcadOp &&
    !hasMlOp &&
    !hasMedOp &&
    !hasGameOp &&
    !hasTelemOp &&
    ops.some(
      (o) =>
        o.op === "raw-develop" ||
        o.op === "auto-orient" ||
        o.op === "strip-gps" ||
        o.op === "print-prep" ||
        o.op === "copyright-tag",
    );
  const subcmd = hasVideoOp
    ? "video"
    : hasDocOp
      ? "doc"
      : hasDataOp
        ? "data"
        : hasLocOp
          ? "loc"
          : hasGeoOp
            ? "geo"
            : hasBioOp
              ? "bio"
              : hasCadOp
                ? "cad"
                : hasMusicOp
                  ? "music"
                  : hasArchiveOp
                    ? "archive"
                    : hasWebOp
                      ? "web"
                      : hasLogOp
                        ? "log"
                        : hasSecOp
                          ? "sec"
                          : hasNetOp
                            ? "net"
                            : hasDevopsOp
                              ? "devops"
                              : hasFinOp
                                ? "fin"
                                : hasAcadOp
                                  ? "acad"
                                  : hasMlOp
                                    ? "ml"
                                    : hasMedOp
                                      ? "med"
                                      : hasGameOp
                                        ? "game"
                                        : hasTelemOp
                                          ? "telemetry"
                                          : hasPhotoOp
                                            ? "photo"
                                            : "convert";
  const parts = [`export2 ${subcmd} ${shellQuote(fileName)}`, `-o ${shellQuote(`${stem}.out.${ext}`)}`];

  for (const op of ops) {
    if (hasMusicOp) {
      switch (op.op) {
        case "music-transpose":
          parts.push(`--transpose ${op.semitones}`);
          break;
        case "music-tempo":
          if (op.bpm != null) parts.push(`--bpm ${op.bpm}`);
          if (op.scale != null) parts.push(`--tempo-scale ${op.scale}`);
          break;
        case "music-quantize":
          parts.push(`--quantize ${op.grid_divisions}`);
          if (op.strength !== 1) parts.push(`--quantize-strength ${op.strength}`);
          break;
        case "music-velocity-normalize":
          parts.push(`--normalize-velocity ${op.target}`);
          break;
        case "music-filter-tracks":
          for (const k of op.keep_tracks) parts.push(`--keep-track ${shellQuote(k)}`);
          for (const s of op.strip_tracks) parts.push(`--strip-track ${shellQuote(s)}`);
          if (op.strip_percussion) parts.push("--strip-percussion");
          break;
        case "music-trim":
          if (op.start_beats > 0) parts.push(`--trim-start-beats ${op.start_beats}`);
          if (op.end_beats != null) parts.push(`--trim-end-beats ${op.end_beats}`);
          break;
        case "music-humanize":
          parts.push(`--humanize-ms ${op.timing_ms}`);
          if (op.velocity_range !== 10) parts.push(`--humanize-vel ${op.velocity_range}`);
          break;
        case "music-merge":
          parts.push("--merge-tracks");
          break;
        case "music-swing":
          parts.push(`--swing ${op.amount}`);
          if (op.grid_divisions !== 8) parts.push(`--swing-grid ${op.grid_divisions}`);
          break;
        case "music-arpeggiate":
          parts.push(`--arpeggiate ${op.direction}`);
          if (op.step_divisions !== 16) parts.push(`--arp-grid ${op.step_divisions}`);
          break;
      }
      continue;
    }
    if (hasArchiveOp) {
      switch (op.op) {
        case "archive-filter":
          for (const inc of op.include) parts.push(`--include ${shellQuote(inc)}`);
          for (const exc of op.exclude) parts.push(`--exclude ${shellQuote(exc)}`);
          if (op.strip_junk) parts.push("--strip-junk");
          break;
        case "archive-strip-prefix":
          if (op.prefix) parts.push(`--strip-prefix ${shellQuote(op.prefix)}`);
          else parts.push(`--strip-components ${op.levels}`);
          break;
        case "archive-add-prefix":
          parts.push(`--add-prefix ${shellQuote(op.prefix)}`);
          break;
        case "archive-dedupe":
          parts.push(op.by_content ? "--dedupe-content" : "--dedupe");
          break;
        case "archive-normalize":
          parts.push("--normalize");
          break;
        case "archive-recompress":
          parts.push(`--level ${op.level}`);
          break;
        case "archive-flatten":
          parts.push("--flatten");
          if (op.separator) parts.push(`--flatten-sep ${shellQuote(op.separator)}`);
          break;
        case "archive-manifest":
          parts.push("--manifest");
          break;
        case "archive-rename":
          parts.push(`--rename ${shellQuote(`${op.from}:${op.to}`)}`);
          break;
        case "archive-chmod":
          parts.push(`--chmod ${op.mode.toString(8).padStart(3, "0")}`);
          if (op.pattern) parts.push(`--chmod-pattern ${shellQuote(op.pattern)}`);
          break;
      }
      continue;
    }
    if (hasWebOp) {
      switch (op.op) {
        case "web-redact-pii":
          parts.push("--redact-pii");
          break;
        case "web-strip-headers":
          for (const h of op.headers) parts.push(`--strip-header ${shellQuote(h)}`);
          if (op.strip_tracking) parts.push("--strip-tracking");
          break;
        case "web-strip-attachments":
          parts.push("--strip-attachments");
          for (const m of op.keep_mime) parts.push(`--keep-mime ${shellQuote(m)}`);
          break;
        case "web-filter":
          if (op.query) parts.push(`--query ${shellQuote(op.query)}`);
          if (op.sender_or_domain) parts.push(`--sender-or-domain ${shellQuote(op.sender_or_domain)}`);
          if (op.min_status != null) parts.push(`--min-status ${op.min_status}`);
          if (op.max_status != null) parts.push(`--max-status ${op.max_status}`);
          break;
        case "web-dedupe":
          parts.push("--dedupe");
          break;
        case "web-sort":
          parts.push(`--sort ${shellQuote(op.by)}`);
          if (op.descending) parts.push("--desc");
          break;
        case "web-strip-html":
          parts.push("--strip-html");
          break;
        case "web-limit":
          parts.push(`--limit ${op.limit}`);
          break;
        case "web-canonicalize-urls":
          parts.push("--canonicalize-urls");
          if (op.strip_fragments) parts.push("--strip-fragments");
          if (op.force_https) parts.push("--force-https");
          break;
        case "web-extract-links":
          parts.push("--extract-links");
          if (!op.unique_only) parts.push("--keep-duplicate-links");
          break;
      }
      continue;
    }
    if (hasLogOp) {
      switch (op.op) {
        case "log-filter":
          if (op.min_severity) parts.push(`--min-severity ${shellQuote(op.min_severity)}`);
          if (op.service) parts.push(`--service ${shellQuote(op.service)}`);
          if (op.query) parts.push(`--query ${shellQuote(op.query)}`);
          if (op.min_status != null) parts.push(`--min-status ${op.min_status}`);
          if (op.max_status != null) parts.push(`--max-status ${op.max_status}`);
          break;
        case "log-redact-pii":
          parts.push("--redact-pii");
          break;
        case "log-dedupe":
          parts.push("--dedupe");
          break;
        case "log-sort":
          parts.push(`--sort ${shellQuote(op.by)}`);
          if (op.descending) parts.push("--desc");
          break;
        case "log-time-shift":
          parts.push(`--time-shift-ms ${op.offset_ms}`);
          break;
        case "log-extract-fields":
          parts.push("--extract-fields");
          for (const kf of op.keep_fields) parts.push(`--keep-field ${shellQuote(kf)}`);
          break;
        case "log-sample":
          parts.push(`--sample ${op.every_n}`);
          if (!op.keep_errors) parts.push("--drop-errors-on-sample");
          break;
        case "log-limit":
          parts.push(`--limit ${op.limit}`);
          break;
        case "log-anonymize-ip":
          parts.push(`--anonymize-ip ${op.ipv4_prefix_bits}`);
          break;
        case "log-correlate-trace":
          parts.push(`--correlate-trace ${shellQuote(op.trace_id || "all")}`);
          break;
        case "log-cluster-patterns":
          parts.push(`--cluster-patterns ${op.min_count}`);
          break;
      }
      continue;
    }
    if (hasSecOp) {
      switch (op.op) {
        case "sec-strip-private-keys":
          parts.push("--strip-private-keys");
          break;
        case "sec-filter-expired":
          parts.push("--filter-expired");
          break;
        case "sec-redact-claims":
          parts.push("--redact-claims");
          break;
        case "sec-dedupe":
          parts.push("--dedupe");
          break;
        case "sec-sort":
          parts.push(`--sort ${shellQuote(op.by)}`);
          if (op.descending) parts.push("--desc");
          break;
        case "sec-normalize":
          parts.push("--normalize");
          break;
        case "sec-order-chain":
          parts.push("--order-chain");
          break;
        case "sec-filter-license":
          if (op.allow.length > 0) parts.push(`--allow-license ${shellQuote(op.allow.join(","))}`);
          if (op.deny.length > 0) parts.push(`--deny-license ${shellQuote(op.deny.join(","))}`);
          break;
      }
      continue;
    }
    if (hasNetOp) {
      switch (op.op) {
        case "net-filter":
          if (op.protocol) parts.push(`--protocol ${shellQuote(op.protocol)}`);
          if (op.port != null) parts.push(`--port ${op.port}`);
          if (op.ip_or_host) parts.push(`--ip-or-host ${shellQuote(op.ip_or_host)}`);
          if (op.action) parts.push(`--action ${shellQuote(op.action)}`);
          break;
        case "net-anonymize-ip":
          parts.push(`--anonymize-ip ${op.ipv4_prefix_bits}`);
          break;
        case "net-dedupe":
          parts.push("--dedupe");
          break;
        case "net-sort":
          parts.push(`--sort ${shellQuote(op.by)}`);
          if (op.descending) parts.push("--desc");
          break;
        case "net-strip-payload":
          parts.push("--strip-payload");
          break;
        case "net-limit":
          parts.push(`--limit ${op.limit}`);
          break;
        case "net-filter-bpf":
          parts.push(`--bpf ${shellQuote(op.expr)}`);
          break;
        case "net-extract-dns":
          parts.push("--extract-dns");
          break;
      }
      continue;
    }
    if (hasDevopsOp) {
      switch (op.op) {
        case "devops-pin-versions":
          parts.push(`--pin-versions ${shellQuote(op.default_tag)}`);
          break;
        case "devops-redact-secrets":
          parts.push("--redact-secrets");
          break;
        case "devops-harden":
          parts.push("--harden");
          break;
        case "devops-filter":
          if (op.kind) parts.push(`--kind ${shellQuote(op.kind)}`);
          if (op.query) parts.push(`--query ${shellQuote(op.query)}`);
          break;
        case "devops-dedupe":
          parts.push("--dedupe");
          break;
        case "devops-sort":
          parts.push(`--sort ${shellQuote(op.by)}`);
          if (op.descending) parts.push("--desc");
          break;
        case "devops-extract-images":
          parts.push("--extract-images");
          break;
        case "devops-validate-refs":
          parts.push("--validate-refs");
          break;
      }
      continue;
    }
    if (hasFinOp) {
      switch (op.op) {
        case "fin-redact-pii":
          parts.push("--redact-pii");
          break;
        case "fin-reconcile":
          parts.push("--reconcile");
          break;
        case "fin-categorize":
          parts.push("--categorize");
          break;
        case "fin-convert-currency":
          parts.push(`--currency ${shellQuote(op.target_currency)} --rate ${op.rate}`);
          break;
        case "fin-filter":
          if (op.query) parts.push(`--query ${shellQuote(op.query)}`);
          if (op.min_amount != null) parts.push(`--min-amount ${op.min_amount}`);
          if (op.max_amount != null) parts.push(`--max-amount ${op.max_amount}`);
          if (op.direction) parts.push(`--direction ${shellQuote(op.direction)}`);
          break;
        case "fin-dedupe":
          parts.push("--dedupe");
          break;
        case "fin-sort":
          parts.push(`--sort ${shellQuote(op.by)}`);
          if (op.descending) parts.push("--desc");
          break;
        case "fin-trial-balance":
          parts.push("--trial-balance");
          break;
        case "fin-split-tax":
          parts.push(`--split-tax ${op.rate_pct} --tax-account ${shellQuote(op.tax_account)}`);
          break;
      }
      continue;
    }
    if (hasAcadOp) {
      switch (op.op) {
        case "acad-dedupe":
          parts.push("--dedupe");
          break;
        case "acad-normalize":
          parts.push("--normalize");
          break;
        case "acad-strip-drafts":
          parts.push("--strip-drafts");
          break;
        case "acad-filter-year":
          if (op.min_year != null) parts.push(`--min-year ${op.min_year}`);
          if (op.max_year != null) parts.push(`--max-year ${op.max_year}`);
          break;
        case "acad-filter-type":
          parts.push(`--entry-type ${shellQuote(op.entry_type)}`);
          break;
        case "acad-sort":
          parts.push(`--sort ${shellQuote(op.by)}`);
          if (op.descending) parts.push("--desc");
          break;
        case "acad-redact-authors":
          parts.push("--redact-authors");
          break;
        case "acad-compact-graph":
          parts.push("--compact-graph");
          break;
        case "acad-format-style":
          parts.push(`--style ${shellQuote(op.style)}`);
          break;
        case "acad-prune-broken-cites":
          parts.push("--prune-broken-cites");
          break;
      }
      continue;
    }
    if (hasMlOp) {
      switch (op.op) {
        case "ml-redact-pii":
          parts.push("--redact-pii");
          break;
        case "ml-dedupe":
          parts.push("--dedupe");
          break;
        case "ml-convert-chat-schema":
          parts.push(`--chat-schema ${shellQuote(op.schema)}`);
          break;
        case "ml-filter-examples":
          if (op.role) parts.push(`--role ${shellQuote(op.role)}`);
          if (op.min_tokens != null) parts.push(`--min-tokens ${op.min_tokens}`);
          if (op.max_tokens != null) parts.push(`--max-tokens ${op.max_tokens}`);
          if (op.query) parts.push(`--query ${shellQuote(op.query)}`);
          break;
        case "ml-strip-metadata":
          parts.push("--strip-metadata");
          break;
        case "ml-edit-metadata":
          parts.push(`--set-meta ${shellQuote(`${op.key}=${op.value}`)}`);
          break;
        case "ml-quantize-estimate":
          parts.push(`--quantize-bits ${op.bits}`);
          break;
        case "ml-sort":
          parts.push(`--sort ${shellQuote(op.by)}`);
          if (op.descending) parts.push("--desc");
          break;
        case "ml-sanitize-nan":
          parts.push("--sanitize-nan");
          break;
        case "ml-truncate-tokens":
          parts.push(`--truncate-tokens ${op.max_tokens}`);
          break;
      }
      continue;
    }
    if (hasMedOp) {
      switch (op.op) {
        case "med-deidentify-hipaa":
          parts.push("--deidentify-hipaa");
          break;
        case "med-filter-observations":
          if (op.code) parts.push(`--code ${shellQuote(op.code)}`);
          if (op.abnormal_only) parts.push("--abnormal-only");
          if (op.min_value != null) parts.push(`--min-value ${op.min_value}`);
          if (op.max_value != null) parts.push(`--max-value ${op.max_value}`);
          if (op.query) parts.push(`--query ${shellQuote(op.query)}`);
          break;
        case "med-filter-channels":
          if (op.channels.length > 0) parts.push(`--channels ${shellQuote(op.channels.join(","))}`);
          if (op.drop) parts.push("--drop-channels");
          break;
        case "med-trim-signal":
          parts.push(`--start-secs ${op.start_secs}`);
          if (op.end_secs != null) parts.push(`--end-secs ${op.end_secs}`);
          break;
        case "med-normalize-units":
          parts.push("--normalize-units");
          break;
        case "med-window-level":
          parts.push(`--window-center ${op.center} --window-width ${op.width}`);
          break;
        case "med-strip-notes":
          parts.push("--strip-notes");
          break;
        case "med-sort":
          parts.push(`--sort ${shellQuote(op.by)}`);
          if (op.descending) parts.push("--desc");
          break;
        case "med-flag-abnormal":
          parts.push("--flag-abnormal");
          break;
        case "med-resample-signal":
          parts.push(`--resample-hz ${op.target_hz}`);
          break;
      }
      continue;
    }
    if (hasGameOp) {
      switch (op.op) {
        case "game-strip-hidden-layers":
          parts.push("--strip-hidden-layers");
          break;
        case "game-scale-voxels":
          parts.push(`--scale-voxels ${op.factor}`);
          break;
        case "game-trim-mocap":
          parts.push(`--start-frame ${op.start_frame}`);
          if (op.end_frame != null) parts.push(`--end-frame ${op.end_frame}`);
          break;
        case "game-resample-mocap":
          parts.push(`--resample-fps ${op.target_fps}`);
          break;
        case "game-prune-unused":
          parts.push("--prune-unused");
          break;
        case "game-quantize-palette":
          parts.push(`--quantize-palette ${op.max_colors}`);
          break;
        case "game-filter-regions":
          if (op.query) parts.push(`--query ${shellQuote(op.query)}`);
          if (op.min_size != null) parts.push(`--min-size ${op.min_size}`);
          break;
        case "game-normalize-pbr":
          parts.push("--normalize-pbr");
          break;
        case "game-strip-comments":
          parts.push("--strip-comments");
          break;
        case "game-sort":
          parts.push(`--sort ${shellQuote(op.by)}`);
          if (op.descending) parts.push("--desc");
          break;
      }
      continue;
    }
    if (hasTelemOp) {
      switch (op.op) {
        case "telem-filter-ids":
          if (op.can_ids.length > 0) parts.push(`--can-ids ${shellQuote(op.can_ids.join(","))}`);
          if (op.topics.length > 0) parts.push(`--topics ${shellQuote(op.topics.join(","))}`);
          if (op.query) parts.push(`--query ${shellQuote(op.query)}`);
          break;
        case "telem-resample":
          parts.push(`--resample-hz ${op.target_hz}`);
          break;
        case "telem-rebase-time":
          parts.push(`--rebase-time ${op.start_sec}`);
          break;
        case "telem-anonymize-gps":
          parts.push(`--anonymize-gps ${op.precision_decimals}`);
          if (op.shift_lat !== 0) parts.push(`--shift-lat ${op.shift_lat}`);
          if (op.shift_lon !== 0) parts.push(`--shift-lon ${op.shift_lon}`);
          break;
        case "telem-clamp-limits":
          if (op.max_altitude_m != null) parts.push(`--max-altitude-m ${op.max_altitude_m}`);
          if (op.max_speed_mps != null) parts.push(`--max-speed-mps ${op.max_speed_mps}`);
          if (op.max_effort != null) parts.push(`--max-effort ${op.max_effort}`);
          break;
        case "telem-strip-errors":
          parts.push("--strip-errors");
          break;
        case "telem-normalize-units":
          parts.push("--normalize-units");
          break;
        case "telem-audit-robot":
          parts.push("--audit-robot");
          break;
        case "telem-strip-metadata":
          parts.push("--strip-metadata");
          break;
        case "telem-sort":
          parts.push(`--sort ${shellQuote(op.by)}`);
          if (op.descending) parts.push("--desc");
          break;
      }
      continue;
    }
    if (hasCadOp) {
      switch (op.op) {
        case "cad-scale":
          parts.push(`--scale ${op.factor}`);
          break;
        case "cad-normalize-origin":
          parts.push(`--normalize-origin ${op.margin_mm}`);
          break;
        case "cad-filter-layer":
          parts.push(`${op.keep ? "--filter-layer" : "--strip-layer"} ${shellQuote(op.pattern)}`);
          break;
        case "cad-flatten-layers":
          parts.push(`--flatten-layers ${shellQuote(op.layer_name)}`);
          break;
        case "cad-optimize-toolpath":
          parts.push("--optimize-toolpath");
          break;
        case "cad-simplify":
          parts.push(`--simplify-mm ${op.tolerance_mm}`);
          break;
        case "cad-offset":
          parts.push(`--offset-mm ${op.distance_mm}`);
          break;
        case "cad-panelize":
          parts.push(`--panelize ${op.cols}x${op.rows}`);
          if (op.spacing_mm !== 2) parts.push(`--panel-spacing-mm ${op.spacing_mm}`);
          break;
        case "cad-extrude":
          parts.push(`--extrude-mm ${op.depth_mm}`);
          break;
        case "cad-mirror":
          parts.push(`--mirror ${op.axis}`);
          break;
        case "cad-rotate":
          parts.push(`--rotate ${op.angle_deg}`);
          break;
      }
      continue;
    }
    if (hasBioOp) {
      switch (op.op) {
        case "bio-reverse-complement":
          parts.push("--revcomp");
          break;
        case "bio-transcribe":
          parts.push(op.to_rna ? "--to-rna" : "--to-dna");
          break;
        case "bio-translate":
          parts.push(`--translate-frame ${op.frame}`);
          break;
        case "bio-trim-quality":
          parts.push(`--trim-phred ${op.min_phred}`);
          break;
        case "bio-filter-length":
          parts.push(`--min-len ${op.min_len}`);
          if (op.max_len != null) parts.push(`--max-len ${op.max_len}`);
          break;
        case "bio-filter-quality":
          parts.push(`--min-qual ${op.min_qual}`);
          break;
        case "bio-strip-hetatm":
          parts.push("--strip-hetatm");
          break;
        case "bio-center-molecule":
          parts.push("--center");
          break;
        case "bio-strip-metadata":
        case "strip-metadata":
          parts.push("--strip-metadata");
          break;
        case "bio-find-orfs":
          parts.push(`--find-orfs ${op.min_aa}`);
          break;
      }
      continue;
    }
    if (hasGeoOp) {
      switch (op.op) {
        case "geo-simplify":
          parts.push(`--simplify-m ${op.tolerance_m}`);
          break;
        case "geo-round-precision":
          parts.push(`--decimals ${op.decimals}`);
          break;
        case "geo-clip-bbox":
          parts.push(
            `--clip-bbox ${shellQuote(`${op.min_lon},${op.min_lat},${op.max_lon},${op.max_lat}`)}`,
          );
          break;
        case "geo-rewind":
          parts.push("--rewind");
          break;
        case "geo-filter":
          if (op.geometry_type) parts.push(`--geometry-type ${shellQuote(op.geometry_type)}`);
          if (op.property_key) parts.push(`--property-key ${shellQuote(op.property_key)}`);
          if (op.property_value) parts.push(`--property-value ${shellQuote(op.property_value)}`);
          break;
        case "geo-strip-properties":
          parts.push(
            `--keep-properties ${shellQuote(op.keep_keys && op.keep_keys.length > 0 ? op.keep_keys.join(",") : "")}`,
          );
          break;
        case "strip-metadata":
          parts.push("--strip-metadata");
          break;
      }
      continue;
    }
    if (hasLocOp) {
      // Emit strictly flags accepted by `export2 loc` (crates/export2-cli/src/main.rs :: LocArgs)
      switch (op.op) {
        case "loc-sort-keys":
          parts.push("--sort");
          if (op.descending) parts.push("--desc");
          break;
        case "loc-dedupe-keys":
          parts.push("--dedupe");
          break;
        case "loc-filter":
          if (op.locale) parts.push(`--locale ${shellQuote(op.locale)}`);
          if (op.missing_only) parts.push("--missing-only");
          if (op.prefix) parts.push(`--prefix ${shellQuote(op.prefix)}`);
          break;
        case "loc-fill-missing":
          parts.push(
            op.fallback ? `--fill-missing ${shellQuote(op.fallback)}` : "--fill-missing",
          );
          break;
        case "loc-normalize-placeholders":
          parts.push(`--placeholders ${shellQuote(op.style)}`);
          break;
        case "loc-redact-secrets":
          parts.push("--redact-secrets");
          break;
      }
      continue;
    }
    if (hasDataOp) {
      // Emit strictly flags accepted by `export2 data` (crates/export2-cli/src/main.rs :: DataArgs)
      switch (op.op) {
        case "data-select-columns":
          if (op.columns.length > 0) parts.push(`--select ${shellQuote(op.columns.join(","))}`);
          break;
        case "data-filter":
          parts.push(`--filter ${shellQuote(`${op.column}:${op.cmp}:${op.value}`)}`);
          break;
        case "data-sort":
          parts.push(`--sort ${shellQuote(op.column)}`);
          if (op.descending) parts.push("--desc");
          break;
        case "data-dedupe":
          parts.push(
            op.columns && op.columns.length > 0
              ? `--dedupe ${shellQuote(op.columns.join(","))}`
              : "--dedupe",
          );
          break;
        case "data-limit":
          parts.push(`--limit ${op.limit}`);
          if (op.offset > 0) parts.push(`--offset ${op.offset}`);
          break;
        case "data-mask-pii":
          parts.push("--mask-pii");
          break;
      }
      continue;
    }
    if (hasDocOp) {
      // Emit strictly flags accepted by `export2 doc` (crates/export2-cli/src/main.rs :: DocArgs)
      switch (op.op) {
        case "doc-page-range":
          parts.push(`--pages ${shellQuote(op.end != null ? `${op.start}-${op.end}` : `${op.start}-`)}`);
          break;
        case "doc-watermark":
          parts.push(`--watermark ${shellQuote(op.text)}`);
          if (Math.abs(op.opacity - 0.22) > 0.01) parts.push(`--watermark-opacity ${op.opacity.toFixed(2)}`);
          if (Math.abs(op.angle_deg - 38) > 0.5) parts.push(`--watermark-angle ${Math.round(op.angle_deg)}`);
          break;
        case "doc-compress-images":
          parts.push("--compress-images");
          if (op.max_width !== 1600) parts.push(`--max-width ${op.max_width}`);
          if (op.quality !== 78) parts.push(`--quality ${op.quality}`);
          break;
        case "doc-strip-metadata":
          parts.push("--strip-metadata");
          break;
      }
      continue;
    }
    if (hasPhotoOp) {
      // Emit strictly flags accepted by `export2 photo` (crates/export2-cli/src/main.rs :: PhotoArgs)
      switch (op.op) {
        case "raw-develop":
          if (Math.abs(op.exposure_ev) > 0.005) parts.push(`--ev ${op.exposure_ev.toFixed(2)}`);
          if (Math.abs(op.temperature) > 0.005) parts.push(`--temp ${op.temperature.toFixed(2)}`);
          if (Math.abs(op.tint) > 0.005) parts.push(`--tint ${op.tint.toFixed(2)}`);
          if (Math.abs(op.highlights) > 0.005) parts.push(`--highlights ${op.highlights.toFixed(2)}`);
          if (Math.abs(op.shadows) > 0.005) parts.push(`--shadows ${op.shadows.toFixed(2)}`);
          if (Math.abs(op.vibrance) > 0.005) parts.push(`--vibrance ${op.vibrance.toFixed(2)}`);
          break;
        case "auto-orient":
          parts.push("--auto-orient");
          break;
        case "strip-gps":
          parts.push("--strip-gps");
          break;
        case "print-prep":
          parts.push("--print-prep");
          if (op.dpi !== 300) parts.push(`--dpi ${op.dpi}`);
          if (Math.abs(op.bleed_mm - 3.0) > 0.05) parts.push(`--bleed-mm ${op.bleed_mm.toFixed(1)}`);
          if (op.crop_marks) parts.push("--crop-marks");
          if (op.cmyk_softproof) parts.push("--cmyk");
          if (op.ink_limit_pct !== 300) parts.push(`--ink-limit ${op.ink_limit_pct}`);
          break;
        case "copyright-tag":
          if (op.artist) parts.push(`--artist ${shellQuote(op.artist)}`);
          if (op.copyright) parts.push(`--copyright ${shellQuote(op.copyright)}`);
          break;
      }
      continue;
    }
    if (hasVideoOp) {
      // Emit strictly flags accepted by `export2 video` (crates/export2-cli/src/video.rs :: VideoArgs)
      switch (op.op) {
        case "resize":
          if (op.width) parts.push(`--width ${op.width}`);
          if (op.height) parts.push(`--height ${op.height}`);
          break;
        case "target-size":
          parts.push(`--target-size ${op.max_kb}kb`);
          break;
        case "video-preset":
          parts.push(`--preset ${shellQuote(op.preset)}`);
          break;
        case "video-codec":
          parts.push(`--codec ${shellQuote(op.codec)}`);
          break;
        case "video-trim":
          if (op.start_secs > 0) parts.push(`--start ${op.start_secs}`);
          if (op.end_secs != null) parts.push(`--end ${op.end_secs}`);
          else if (op.duration_secs != null) parts.push(`--duration ${op.duration_secs}`);
          break;
        case "video-fps":
          parts.push(`--fps ${op.fps}`);
          break;
        case "video-speed":
          parts.push(`--speed ${op.factor}`);
          break;
        case "video-mute":
          parts.push("--mute");
          break;
        case "video-faststart":
          parts.push("--faststart");
          break;
        case "video-deinterlace":
          parts.push("--deinterlace");
          break;
        case "video-autocrop":
          parts.push("--autocrop");
          break;
        case "video-contact-sheet":
          parts.push(`--storyboard ${op.cols}x${op.rows}`);
          break;
        case "video-tracks":
          if (op.audio_track != null) parts.push(`--audio-track ${op.audio_track}`);
          if (op.subtitle_track != null) parts.push(`--subtitle-track ${op.subtitle_track}`);
          if (op.keep_all_audio) parts.push("--keep-all-audio");
          if (!op.keep_chapters) parts.push("--no-chapters");
          if (op.audio_codec) parts.push(`--audio-codec ${shellQuote(op.audio_codec)}`);
          if (op.audio_bitrate_kbps != null) parts.push(`--audio-bitrate ${op.audio_bitrate_kbps}`);
          if (op.downmix_stereo) parts.push("--stereo");
          break;
        case "video-hdr-to-sdr":
          parts.push(`--hdr-to-sdr ${shellQuote(op.mode)}`);
          break;
        case "video-encode-opts":
          if (op.pix_fmt) parts.push(`--pix-fmt ${shellQuote(op.pix_fmt)}`);
          if (op.ten_bit) parts.push("--ten-bit");
          if (op.two_pass) parts.push("--two-pass");
          if (op.hwaccel_decode) parts.push("--hwaccel");
          if (op.vsync_cfr) parts.push("--cfr");
          if (op.tune) parts.push(`--tune ${shellQuote(op.tune)}`);
          if (op.lossless_copy) parts.push("--lossless");
          if (op.gop != null) parts.push(`--gop ${op.gop}`);
          break;
        case "video-rotate":
          if (op.degrees) parts.push(`--rotate ${op.degrees}`);
          if (op.flip_h) parts.push("--flip-h");
          if (op.flip_v) parts.push("--flip-v");
          break;
        case "video-crop":
          parts.push(`--crop ${op.width}x${op.height}+${op.x}+${op.y}`);
          break;
        case "video-fade":
          if (op.fade_in_secs > 0) parts.push(`--fade-in ${op.fade_in_secs}`);
          if (op.fade_out_secs > 0) parts.push(`--fade-out ${op.fade_out_secs}`);
          break;
        case "video-cleanup":
          if (op.denoise > 0) parts.push(`--denoise ${op.denoise}`);
          if (op.sharpen > 0) parts.push(`--sharpen ${op.sharpen}`);
          if (op.stabilize) parts.push("--stabilize");
          break;
        case "video-reverse":
          parts.push(op.boomerang ? "--boomerang" : "--reverse");
          break;
        case "video-replace-audio":
          parts.push(`--replace-audio ${shellQuote(op.audio_path)}`);
          if (op.mix_original > 0) parts.push(`--mix-audio ${op.mix_original}`);
          break;
        case "video-overlay":
          parts.push(`--overlay ${shellQuote(op.overlay_path)}`);
          parts.push(`--overlay-anchor ${shellQuote(op.anchor)}`);
          parts.push(`--overlay-scale ${op.scale}`);
          parts.push(`--overlay-opacity ${op.opacity}`);
          break;
        case "video-loudnorm":
          parts.push(`--loudnorm --target-lufs ${op.target_lufs} --true-peak ${op.true_peak_db}`);
          break;
        case "video-trim-silence":
          parts.push(`--trim-silence --silence-db ${op.noise_db} --min-silence ${op.min_silence_secs}`);
          break;
      }
      continue;
    }

    switch (op.op) {
      case "strip-layers":
        if (op.target.mode === "matching") {
          parts.push(`--strip-layers ${shellQuote(op.target.pattern)}`);
        } else {
          parts.push(`--strip-layers ${op.target.mode}`);
        }
        break;
      case "flatten":
        parts.push("--flatten");
        break;
      case "recolor":
        parts.push(`--recolor ${shellQuote(`${op.from}:${op.to}`)}`);
        if (op.target_name) {
          parts.push(`--material ${shellQuote(op.target_name)}`);
        }
        break;
      case "recolor-map":
        for (const pair of op.pairs) {
          parts.push(`--recolor ${shellQuote(`${pair.from}:${pair.to}`)}`);
        }
        break;
      case "resize":
        if (op.width) parts.push(`--width ${op.width}`);
        if (op.height) parts.push(`--height ${op.height}`);
        break;
      case "pad":
        parts.push(`--pad ${op.width}x${op.height}`);
        if (op.margin > 0) parts.push(`--pad-margin ${op.margin}`);
        if (op.background) parts.push(`--pad-bg ${shellQuote(op.background)}`);
        break;
      case "remove-bg":
        parts.push("--remove-bg");
        if (Math.abs(op.tolerance - 0.14) > 0.005) {
          parts.push(`--bg-tolerance ${op.tolerance.toFixed(2)}`);
        }
        if (op.feather > 0.005) {
          parts.push(`--bg-feather ${op.feather.toFixed(2)}`);
        }
        break;
      case "trim":
        parts.push("--trim");
        break;
      case "grayscale":
        parts.push("--grayscale");
        break;
      case "invert":
        parts.push("--invert");
        break;
      case "adjust-color":
        if (Math.abs(op.brightness) > 0.01) parts.push(`--brightness ${op.brightness.toFixed(2)}`);
        if (Math.abs(op.contrast) > 0.01) parts.push(`--contrast ${op.contrast.toFixed(2)}`);
        if (Math.abs(op.saturation) > 0.01) parts.push(`--saturation ${op.saturation.toFixed(2)}`);
        if (Math.abs(op.hue_rotate) > 0.5) parts.push(`--hue ${Math.round(op.hue_rotate)}`);
        if (op.blur > 0.1) parts.push(`--blur ${op.blur.toFixed(1)}`);
        break;
      case "duotone":
        parts.push(`--duotone ${shellQuote(`${op.shadow}:${op.highlight}`)}`);
        break;
      case "aspect-frame":
        parts.push(`--aspect ${shellQuote(`${op.ratio_w}:${op.ratio_h}`)} --aspect-width ${op.width} --aspect-mode ${shellQuote(op.mode)}`);
        break;
      case "stamp":
        parts.push(`--stamp ${shellQuote(op.text)}`);
        break;
      case "decimate-3d":
        parts.push(`--decimate ${op.ratio.toFixed(2)}`);
        if (op.max_texture_size) parts.push(`--max-tex ${op.max_texture_size}`);
        break;
      case "target-size":
        parts.push(`--max-kb ${op.max_kb}`);
        break;
      case "lut-3d":
        parts.push(`--lut ${shellQuote(op.preset)}`);
        if (Math.abs(op.intensity - 0.85) > 0.02) {
          parts.push(`--lut-intensity ${op.intensity.toFixed(2)}`);
        }
        break;
      case "strip-animations":
        parts.push("--strip-animations");
        break;
      case "strip-metadata":
        parts.push("--strip-metadata");
        break;
      case "scale-3d":
        parts.push(`--scale-3d ${op.factor}`);
        break;
      case "center-3d":
        parts.push("--center-3d");
        if (op.ground_y) parts.push("--ground-y");
        if (op.normalize_unit) parts.push("--normalize-3d");
        break;
      case "optimize":
        parts.push("--optimize");
        break;
    }
  }
  if (
    quality &&
    (targetFormat === "jpeg" ||
      targetFormat === "webp" ||
      targetFormat === "avif" ||
      targetFormat === "jxl" ||
      (hasVideoOp && ["mp4", "mov", "mkv", "webm", "m4v"].includes(targetFormat)))
  ) {
    parts.push(`--quality ${quality}`);
  }
  return parts.join(" \\\n  ");
}

export function buildYamlRecipe(
  name: string,
  sourceFormat: Format,
  ops: Operation[],
  targetFormat: Format,
  quality?: number | null,
  whenTriggers?: WhenTriggers,
  fanout?: FanoutBranch[],
): string {
  const lines = [
    `name: ${yamlScalar(name)}`,
    `rules:`,
    `  - name: ${yamlScalar(`Transform ${sourceFormat.toUpperCase()} -> ${fanout && fanout.length > 0 ? `${fanout.length + 1} outputs` : targetFormat.toUpperCase()}`)}`,
    `    when:`,
    `      formats: [${sourceFormat}]`,
  ];
  if (whenTriggers?.hasHiddenLayers) {
    lines.push(`      has_hidden_layers: true`);
  }
  if (whenTriggers?.minWidth) {
    lines.push(`      min_width: ${whenTriggers.minWidth}`);
  }
  if (whenTriggers?.hasAnimations) {
    lines.push(`      has_animations: true`);
  }
  if (whenTriggers?.containsColor) {
    lines.push(`      contains_color: ${JSON.stringify(whenTriggers.containsColor)}`);
  }
  lines.push(`    ops:`);
  if (ops.length === 0) {
    lines[lines.length - 1] = `    ops: []`;
  } else {
    for (const op of ops) {
      lines.push(`      - op: ${op.op}`);
      if (op.op === "strip-layers") {
        lines.push(`        target:`);
        lines.push(`          mode: ${op.target.mode}`);
        if (op.target.mode === "matching") {
          lines.push(`          pattern: ${JSON.stringify(op.target.pattern)}`);
        }
      } else if (op.op === "recolor") {
        lines.push(`        from: ${JSON.stringify(op.from)}`);
        lines.push(`        to: ${JSON.stringify(op.to)}`);
        lines.push(`        tolerance: ${op.tolerance}`);
        if (op.target_name) {
          lines.push(`        target_name: ${JSON.stringify(op.target_name)}`);
        }
      } else if (op.op === "recolor-map") {
        lines.push(`        tolerance: ${op.tolerance}`);
        lines.push(`        pairs:`);
        for (const p of op.pairs) {
          lines.push(`          - { from: ${JSON.stringify(p.from)}, to: ${JSON.stringify(p.to)} }`);
        }
      } else if (op.op === "resize") {
        if (op.width) lines.push(`        width: ${op.width}`);
        if (op.height) lines.push(`        height: ${op.height}`);
        lines.push(`        mode: ${op.mode}`);
      } else if (op.op === "pad") {
        lines.push(`        width: ${op.width}`);
        lines.push(`        height: ${op.height}`);
        lines.push(`        margin: ${op.margin}`);
        if (op.background) lines.push(`        background: ${JSON.stringify(op.background)}`);
      } else if (op.op === "remove-bg") {
        const tol = op.tolerance > 0 && op.tolerance < 1 ? Math.round(op.tolerance * 255) : Math.round(op.tolerance);
        const fth = op.feather > 0 && op.feather < 1 ? Math.round(op.feather * 255) : Math.round(op.feather);
        lines.push(`        tolerance: ${tol}`);
        lines.push(`        feather: ${fth}`);
        if (op.background) lines.push(`        background: ${JSON.stringify(op.background)}`);
      } else if (op.op === "trim") {
        lines.push(`        tolerance: ${op.tolerance}`);
      } else if (op.op === "adjust-color") {
        lines.push(`        brightness: ${op.brightness}`);
        lines.push(`        contrast: ${op.contrast}`);
        lines.push(`        saturation: ${op.saturation}`);
        lines.push(`        hue_rotate: ${op.hue_rotate}`);
        lines.push(`        blur: ${op.blur}`);
      } else if (op.op === "duotone") {
        lines.push(`        shadow: ${JSON.stringify(op.shadow)}`);
        lines.push(`        highlight: ${JSON.stringify(op.highlight)}`);
      } else if (op.op === "aspect-frame") {
        lines.push(`        ratio_w: ${op.ratio_w}`);
        lines.push(`        ratio_h: ${op.ratio_h}`);
        lines.push(`        width: ${op.width}`);
        lines.push(`        mode: ${op.mode}`);
        if (op.background) lines.push(`        background: ${JSON.stringify(op.background)}`);
      } else if (op.op === "stamp") {
        lines.push(`        text: ${JSON.stringify(op.text)}`);
        lines.push(`        anchor: ${op.anchor}`);
        lines.push(`        color: ${JSON.stringify(op.color)}`);
        lines.push(`        opacity: ${op.opacity}`);
        lines.push(`        scale: ${op.scale}`);
      } else if (op.op === "strip-animations") {
        if (op.pattern) lines.push(`        pattern: ${JSON.stringify(op.pattern)}`);
      } else if (op.op === "decimate-3d") {
        lines.push(`        ratio: ${op.ratio}`);
        if (op.max_texture_size) lines.push(`        max_texture_size: ${op.max_texture_size}`);
        if (op.repair) lines.push(`        repair: true`);
        if (op.uv_pack) lines.push(`        uv_pack: true`);
        if (op.convex_hulls) lines.push(`        convex_hulls: true`);
      } else if (op.op === "target-size") {
        lines.push(`        max_kb: ${op.max_kb}`);
        lines.push(`        min_quality: ${op.min_quality}`);
      } else if (op.op === "lut-3d") {
        lines.push(`        preset: ${JSON.stringify(op.preset)}`);
        lines.push(`        intensity: ${op.intensity}`);
      } else if (op.op === "scale-3d") {
        lines.push(`        factor: ${op.factor}`);
      } else if (op.op === "center-3d") {
        lines.push(`        ground_y: ${op.ground_y}`);
        lines.push(`        normalize_unit: ${op.normalize_unit}`);
      } else if (op.op === "tonemap") {
        lines.push(`        mode: ${op.mode}`);
        lines.push(`        exposure: ${op.exposure}`);
      } else if (op.op === "normal-map") {
        lines.push(`        strength: ${op.strength}`);
        lines.push(`        invert_y: ${op.invert_y}`);
      } else if (op.op === "channel-pack") {
        lines.push(`        mode: ${op.mode}`);
      } else if (op.op === "tile-seamless") {
        lines.push(`        blend_pct: ${op.blend_pct}`);
      } else if (op.op === "dither") {
        lines.push(`        mode: ${op.mode}`);
        lines.push(`        colors: ${op.colors}`);
      } else if (op.op === "pixelate") {
        lines.push(`        block_size: ${op.block_size}`);
      } else if (op.op === "halftone") {
        lines.push(`        cell_size: ${op.cell_size}`);
      } else if (op.op === "qr-stamp") {
        lines.push(`        data: ${JSON.stringify(op.data)}`);
        lines.push(`        anchor: ${op.anchor}`);
        lines.push(`        scale: ${op.scale}`);
      } else if (op.op === "audio-normalize") {
        lines.push(`        target_db: ${op.target_db}`);
      } else if (op.op === "audio-trim") {
        lines.push(`        start_secs: ${op.start_secs}`);
        if (op.duration_secs != null) lines.push(`        duration_secs: ${op.duration_secs}`);
      } else if (op.op === "audio-fade") {
        lines.push(`        fade_in_secs: ${op.fade_in_secs}`);
        lines.push(`        fade_out_secs: ${op.fade_out_secs}`);
      } else if (op.op === "audio-gain") {
        lines.push(`        gain_db: ${op.gain_db}`);
      } else if (op.op === "audio-speed") {
        lines.push(`        factor: ${op.factor}`);
      } else if (op.op === "vision-redact") {
        lines.push(`        faces: ${op.faces}`);
        lines.push(`        text: ${op.text}`);
        lines.push(`        blur_radius: ${op.blur_radius}`);
      } else if (op.op === "coreml") {
        lines.push(`        model: ${JSON.stringify(op.model)}`);
        lines.push(`        compute: ${op.compute}`);
      } else if (op.op === "video-preset") {
        lines.push(`        preset: ${op.preset}`);
      } else if (op.op === "video-codec") {
        lines.push(`        codec: ${op.codec}`);
        if (op.crf != null) lines.push(`        crf: ${op.crf}`);
        if (op.bitrate_kbps != null) lines.push(`        bitrate_kbps: ${op.bitrate_kbps}`);
        lines.push(`        hw_accel: ${op.hw_accel}`);
      } else if (op.op === "video-trim") {
        lines.push(`        start_secs: ${op.start_secs}`);
        if (op.end_secs != null) lines.push(`        end_secs: ${op.end_secs}`);
        if (op.duration_secs != null) lines.push(`        duration_secs: ${op.duration_secs}`);
      } else if (op.op === "video-fps") {
        lines.push(`        fps: ${op.fps}`);
      } else if (op.op === "video-speed") {
        lines.push(`        factor: ${op.factor}`);
      } else if (op.op === "video-extract-frame") {
        lines.push(`        at_secs: ${op.at_secs}`);
      } else if (op.op === "video-contact-sheet") {
        lines.push(`        cols: ${op.cols}`);
        lines.push(`        rows: ${op.rows}`);
      } else if (op.op === "video-burn-subtitles") {
        lines.push(`        subtitle_text: ${JSON.stringify(op.subtitle_text)}`);
      } else if (op.op === "video-tracks") {
        if (op.audio_track != null) lines.push(`        audio_track: ${op.audio_track}`);
        if (op.subtitle_track != null) lines.push(`        subtitle_track: ${op.subtitle_track}`);
        if (op.keep_all_audio) lines.push(`        keep_all_audio: true`);
        lines.push(`        keep_chapters: ${op.keep_chapters}`);
        if (op.audio_codec) lines.push(`        audio_codec: ${JSON.stringify(op.audio_codec)}`);
        if (op.audio_bitrate_kbps != null) lines.push(`        audio_bitrate_kbps: ${op.audio_bitrate_kbps}`);
        if (op.downmix_stereo) lines.push(`        downmix_stereo: true`);
      } else if (op.op === "video-mux-subtitle") {
        lines.push(`        subtitle_text: ${JSON.stringify(op.subtitle_text)}`);
        if (op.language) lines.push(`        language: ${JSON.stringify(op.language)}`);
        if (op.title) lines.push(`        title: ${JSON.stringify(op.title)}`);
      } else if (op.op === "video-hdr-to-sdr") {
        lines.push(`        mode: ${op.mode}`);
      } else if (op.op === "video-encode-opts") {
        if (op.pix_fmt) lines.push(`        pix_fmt: ${JSON.stringify(op.pix_fmt)}`);
        if (op.ten_bit) lines.push(`        ten_bit: true`);
        if (op.gop != null) lines.push(`        gop: ${op.gop}`);
        if (op.two_pass) lines.push(`        two_pass: true`);
        if (op.hwaccel_decode) lines.push(`        hwaccel_decode: true`);
        if (op.vsync_cfr) lines.push(`        vsync_cfr: true`);
        if (op.tune) lines.push(`        tune: ${JSON.stringify(op.tune)}`);
        if (op.lossless_copy) lines.push(`        lossless_copy: true`);
      } else if (op.op === "video-rotate") {
        lines.push(`        degrees: ${op.degrees}`);
        if (op.flip_h) lines.push(`        flip_h: true`);
        if (op.flip_v) lines.push(`        flip_v: true`);
      } else if (op.op === "video-crop") {
        lines.push(`        x: ${op.x}`);
        lines.push(`        y: ${op.y}`);
        lines.push(`        width: ${op.width}`);
        lines.push(`        height: ${op.height}`);
      } else if (op.op === "video-fade") {
        lines.push(`        fade_in_secs: ${op.fade_in_secs}`);
        lines.push(`        fade_out_secs: ${op.fade_out_secs}`);
        lines.push(`        fade_audio: ${op.fade_audio}`);
      } else if (op.op === "video-cleanup") {
        lines.push(`        denoise: ${op.denoise}`);
        lines.push(`        sharpen: ${op.sharpen}`);
        if (op.stabilize) lines.push(`        stabilize: true`);
      } else if (op.op === "video-reverse") {
        lines.push(`        boomerang: ${op.boomerang}`);
      } else if (op.op === "video-replace-audio") {
        lines.push(`        audio_path: ${JSON.stringify(op.audio_path)}`);
        lines.push(`        mix_original: ${op.mix_original}`);
      } else if (op.op === "video-overlay") {
        lines.push(`        overlay_path: ${JSON.stringify(op.overlay_path)}`);
        lines.push(`        anchor: ${op.anchor}`);
        lines.push(`        scale: ${op.scale}`);
        lines.push(`        opacity: ${op.opacity}`);
        lines.push(`        margin: ${op.margin}`);
      } else if (op.op === "video-loudnorm") {
        lines.push(`        target_lufs: ${op.target_lufs}`);
        lines.push(`        true_peak_db: ${op.true_peak_db}`);
        lines.push(`        lra: ${op.lra}`);
      } else if (op.op === "video-trim-silence") {
        lines.push(`        noise_db: ${op.noise_db}`);
        lines.push(`        min_silence_secs: ${op.min_silence_secs}`);
      } else if (op.op === "sub-shift") {
        lines.push(`        offset_ms: ${op.offset_ms}`);
      } else if (op.op === "sub-speed") {
        lines.push(`        factor: ${op.factor}`);
      } else if (op.op === "sub-clean") {
        lines.push(`        strip_sdh: ${op.strip_sdh}`);
        lines.push(`        fix_overlaps: ${op.fix_overlaps}`);
        lines.push(`        strip_formatting: ${op.strip_formatting}`);
      } else if (op.op === "sub-wrap") {
        lines.push(`        max_chars: ${op.max_chars}`);
      } else if (op.op === "sub-style") {
        if (op.font) lines.push(`        font: ${yamlScalar(op.font)}`);
        if (op.font_size != null) lines.push(`        font_size: ${op.font_size}`);
        if (op.color) lines.push(`        color: ${yamlScalar(op.color)}`);
      } else if (op.op === "raw-develop") {
        lines.push(`        exposure_ev: ${op.exposure_ev}`);
        lines.push(`        temperature: ${op.temperature}`);
        lines.push(`        tint: ${op.tint}`);
        lines.push(`        highlights: ${op.highlights}`);
        lines.push(`        shadows: ${op.shadows}`);
        lines.push(`        vibrance: ${op.vibrance}`);
      } else if (op.op === "print-prep") {
        lines.push(`        dpi: ${op.dpi}`);
        lines.push(`        bleed_mm: ${op.bleed_mm}`);
        lines.push(`        crop_marks: ${op.crop_marks}`);
        lines.push(`        cmyk_softproof: ${op.cmyk_softproof}`);
        lines.push(`        ink_limit_pct: ${op.ink_limit_pct}`);
      } else if (op.op === "copyright-tag") {
        if (op.artist) lines.push(`        artist: ${yamlScalar(op.artist)}`);
        if (op.copyright) lines.push(`        copyright: ${yamlScalar(op.copyright)}`);
      } else if (op.op === "doc-page-range") {
        lines.push(`        start: ${op.start}`);
        if (op.end != null) lines.push(`        end: ${op.end}`);
      } else if (op.op === "doc-watermark") {
        lines.push(`        text: ${yamlScalar(op.text)}`);
        lines.push(`        opacity: ${op.opacity}`);
        lines.push(`        angle_deg: ${op.angle_deg}`);
        if (op.color) lines.push(`        color: ${yamlScalar(op.color)}`);
      } else if (op.op === "doc-compress-images") {
        lines.push(`        max_width: ${op.max_width}`);
        lines.push(`        quality: ${op.quality}`);
      } else if (op.op === "data-select-columns") {
        lines.push(`        columns: [${op.columns.map(yamlScalar).join(", ")}]`);
      } else if (op.op === "data-filter") {
        lines.push(`        column: ${yamlScalar(op.column)}`);
        lines.push(`        cmp: ${yamlScalar(op.cmp)}`);
        lines.push(`        value: ${yamlScalar(op.value)}`);
      } else if (op.op === "data-sort") {
        lines.push(`        column: ${yamlScalar(op.column)}`);
        lines.push(`        descending: ${op.descending}`);
      } else if (op.op === "data-dedupe") {
        if (op.columns && op.columns.length > 0) {
          lines.push(`        columns: [${op.columns.map(yamlScalar).join(", ")}]`);
        }
      } else if (op.op === "data-limit") {
        lines.push(`        offset: ${op.offset}`);
        lines.push(`        limit: ${op.limit}`);
      } else if (op.op === "data-mask-pii") {
        if (op.columns && op.columns.length > 0) {
          lines.push(`        columns: [${op.columns.map(yamlScalar).join(", ")}]`);
        }
      } else if (op.op === "loc-sort-keys") {
        lines.push(`        descending: ${op.descending}`);
      } else if (op.op === "loc-filter") {
        if (op.locale) lines.push(`        locale: ${yamlScalar(op.locale)}`);
        lines.push(`        missing_only: ${op.missing_only}`);
        if (op.prefix) lines.push(`        prefix: ${yamlScalar(op.prefix)}`);
      } else if (op.op === "loc-fill-missing") {
        if (op.fallback) lines.push(`        fallback: ${yamlScalar(op.fallback)}`);
      } else if (op.op === "loc-normalize-placeholders") {
        lines.push(`        style: ${yamlScalar(op.style)}`);
      } else if (op.op === "geo-simplify") {
        lines.push(`        tolerance_m: ${op.tolerance_m}`);
      } else if (op.op === "geo-round-precision") {
        lines.push(`        decimals: ${op.decimals}`);
      } else if (op.op === "geo-clip-bbox") {
        lines.push(`        min_lon: ${op.min_lon}`);
        lines.push(`        min_lat: ${op.min_lat}`);
        lines.push(`        max_lon: ${op.max_lon}`);
        lines.push(`        max_lat: ${op.max_lat}`);
      } else if (op.op === "geo-filter") {
        if (op.geometry_type) lines.push(`        geometry_type: ${yamlScalar(op.geometry_type)}`);
        if (op.property_key) lines.push(`        property_key: ${yamlScalar(op.property_key)}`);
        if (op.property_value) lines.push(`        property_value: ${yamlScalar(op.property_value)}`);
      } else if (op.op === "geo-strip-properties") {
        if (op.keep_keys && op.keep_keys.length > 0) {
          lines.push(`        keep_keys: [${op.keep_keys.map(yamlScalar).join(", ")}]`);
        }
      } else if (op.op === "bio-transcribe") {
        lines.push(`        to_rna: ${op.to_rna}`);
      } else if (op.op === "bio-translate") {
        lines.push(`        frame: ${op.frame}`);
      } else if (op.op === "bio-trim-quality") {
        lines.push(`        min_phred: ${op.min_phred}`);
      } else if (op.op === "bio-filter-length") {
        lines.push(`        min_len: ${op.min_len}`);
        if (op.max_len != null) lines.push(`        max_len: ${op.max_len}`);
      } else if (op.op === "bio-filter-quality") {
        lines.push(`        min_qual: ${op.min_qual}`);
      } else if (op.op === "bio-find-orfs") {
        lines.push(`        min_aa: ${op.min_aa}`);
      } else if (op.op === "cad-scale") {
        lines.push(`        factor: ${op.factor}`);
      } else if (op.op === "cad-normalize-origin") {
        lines.push(`        margin_mm: ${op.margin_mm}`);
      } else if (op.op === "cad-filter-layer") {
        lines.push(`        pattern: ${JSON.stringify(op.pattern)}`);
        lines.push(`        keep: ${op.keep}`);
      } else if (op.op === "cad-flatten-layers") {
        lines.push(`        layer_name: ${JSON.stringify(op.layer_name)}`);
      } else if (op.op === "cad-simplify") {
        lines.push(`        tolerance_mm: ${op.tolerance_mm}`);
      } else if (op.op === "cad-offset") {
        lines.push(`        distance_mm: ${op.distance_mm}`);
      } else if (op.op === "cad-panelize") {
        lines.push(`        cols: ${op.cols}`);
        lines.push(`        rows: ${op.rows}`);
        lines.push(`        spacing_mm: ${op.spacing_mm}`);
      } else if (op.op === "cad-extrude") {
        lines.push(`        depth_mm: ${op.depth_mm}`);
      } else if (op.op === "cad-mirror") {
        lines.push(`        axis: ${JSON.stringify(op.axis)}`);
      } else if (op.op === "cad-rotate") {
        lines.push(`        angle_deg: ${op.angle_deg}`);
      } else if (op.op === "music-transpose") {
        lines.push(`        semitones: ${op.semitones}`);
      } else if (op.op === "music-tempo") {
        if (op.bpm != null) lines.push(`        bpm: ${op.bpm}`);
        if (op.scale != null) lines.push(`        scale: ${op.scale}`);
      } else if (op.op === "music-quantize") {
        lines.push(`        grid_divisions: ${op.grid_divisions}`);
        lines.push(`        strength: ${op.strength}`);
      } else if (op.op === "music-velocity-normalize") {
        lines.push(`        target: ${op.target}`);
        lines.push(`        min_vel: ${op.min_vel}`);
        lines.push(`        max_vel: ${op.max_vel}`);
      } else if (op.op === "music-filter-tracks") {
        if (op.keep_tracks.length > 0) {
          lines.push(`        keep_tracks: [${op.keep_tracks.map((s) => JSON.stringify(s)).join(", ")}]`);
        }
        if (op.strip_tracks.length > 0) {
          lines.push(`        strip_tracks: [${op.strip_tracks.map((s) => JSON.stringify(s)).join(", ")}]`);
        }
        if (op.strip_percussion) lines.push(`        strip_percussion: true`);
      } else if (op.op === "music-trim") {
        lines.push(`        start_beats: ${op.start_beats}`);
        if (op.end_beats != null) lines.push(`        end_beats: ${op.end_beats}`);
      } else if (op.op === "music-humanize") {
        lines.push(`        timing_ms: ${op.timing_ms}`);
        lines.push(`        velocity_range: ${op.velocity_range}`);
      } else if (op.op === "music-swing") {
        lines.push(`        amount: ${op.amount}`);
        lines.push(`        grid_divisions: ${op.grid_divisions}`);
      } else if (op.op === "music-arpeggiate") {
        lines.push(`        step_divisions: ${op.step_divisions}`);
        lines.push(`        direction: ${JSON.stringify(op.direction)}`);
      } else if (op.op === "archive-filter") {
        if (op.include.length > 0) lines.push(`        include: ${JSON.stringify(op.include)}`);
        if (op.exclude.length > 0) lines.push(`        exclude: ${JSON.stringify(op.exclude)}`);
        lines.push(`        strip_junk: ${op.strip_junk}`);
      } else if (op.op === "archive-strip-prefix") {
        if (op.prefix) lines.push(`        prefix: ${JSON.stringify(op.prefix)}`);
        lines.push(`        levels: ${op.levels}`);
      } else if (op.op === "archive-add-prefix") {
        lines.push(`        prefix: ${JSON.stringify(op.prefix)}`);
      } else if (op.op === "archive-dedupe") {
        lines.push(`        by_content: ${op.by_content}`);
      } else if (op.op === "archive-normalize") {
        lines.push(`        sort_entries: ${op.sort_entries}`);
        lines.push(`        zero_timestamps: ${op.zero_timestamps}`);
        lines.push(`        sanitize_paths: ${op.sanitize_paths}`);
      } else if (op.op === "archive-recompress") {
        lines.push(`        level: ${op.level}`);
      } else if (op.op === "archive-flatten") {
        if (op.separator) lines.push(`        separator: ${JSON.stringify(op.separator)}`);
      } else if (op.op === "archive-manifest") {
        lines.push(`        include_sha256: ${op.include_sha256}`);
      } else if (op.op === "archive-rename") {
        lines.push(`        from: ${JSON.stringify(op.from)}`);
        lines.push(`        to: ${JSON.stringify(op.to)}`);
      } else if (op.op === "archive-chmod") {
        if (op.pattern) lines.push(`        pattern: ${JSON.stringify(op.pattern)}`);
        lines.push(`        mode: ${op.mode}`);
      } else if (op.op === "web-redact-pii") {
        lines.push(`        redact_emails: ${op.redact_emails}`);
        lines.push(`        redact_tokens: ${op.redact_tokens}`);
        lines.push(`        redact_ips: ${op.redact_ips}`);
      } else if (op.op === "web-strip-headers") {
        if (op.headers.length > 0) lines.push(`        headers: ${JSON.stringify(op.headers)}`);
        lines.push(`        strip_tracking: ${op.strip_tracking}`);
      } else if (op.op === "web-strip-attachments") {
        if (op.keep_mime.length > 0) lines.push(`        keep_mime: ${JSON.stringify(op.keep_mime)}`);
      } else if (op.op === "web-filter") {
        if (op.query) lines.push(`        query: ${JSON.stringify(op.query)}`);
        if (op.sender_or_domain) lines.push(`        sender_or_domain: ${JSON.stringify(op.sender_or_domain)}`);
        if (op.min_status != null) lines.push(`        min_status: ${op.min_status}`);
        if (op.max_status != null) lines.push(`        max_status: ${op.max_status}`);
      } else if (op.op === "web-dedupe") {
        lines.push(`        by_url_or_id: ${op.by_url_or_id}`);
      } else if (op.op === "web-sort") {
        lines.push(`        by: ${JSON.stringify(op.by)}`);
        lines.push(`        descending: ${op.descending}`);
      } else if (op.op === "web-limit") {
        lines.push(`        limit: ${op.limit}`);
      } else if (op.op === "web-canonicalize-urls") {
        lines.push(`        strip_fragments: ${op.strip_fragments}`);
        lines.push(`        force_https: ${op.force_https}`);
      } else if (op.op === "web-extract-links") {
        lines.push(`        unique_only: ${op.unique_only}`);
      } else if (op.op === "log-filter") {
        if (op.min_severity) lines.push(`        min_severity: ${JSON.stringify(op.min_severity)}`);
        if (op.service) lines.push(`        service: ${JSON.stringify(op.service)}`);
        if (op.query) lines.push(`        query: ${JSON.stringify(op.query)}`);
        if (op.min_status != null) lines.push(`        min_status: ${op.min_status}`);
        if (op.max_status != null) lines.push(`        max_status: ${op.max_status}`);
      } else if (op.op === "log-redact-pii") {
        lines.push(`        redact_emails: ${op.redact_emails}`);
        lines.push(`        redact_tokens: ${op.redact_tokens}`);
        lines.push(`        redact_ips: ${op.redact_ips}`);
      } else if (op.op === "log-sort") {
        lines.push(`        by: ${JSON.stringify(op.by)}`);
        lines.push(`        descending: ${op.descending}`);
      } else if (op.op === "log-time-shift") {
        lines.push(`        offset_ms: ${op.offset_ms}`);
      } else if (op.op === "log-extract-fields") {
        if (op.keep_fields.length > 0) lines.push(`        keep_fields: ${JSON.stringify(op.keep_fields)}`);
      } else if (op.op === "log-sample") {
        lines.push(`        every_n: ${op.every_n}`);
        lines.push(`        keep_errors: ${op.keep_errors}`);
      } else if (op.op === "log-limit") {
        lines.push(`        limit: ${op.limit}`);
      } else if (op.op === "log-anonymize-ip") {
        lines.push(`        ipv4_prefix_bits: ${op.ipv4_prefix_bits}`);
      } else if (op.op === "log-correlate-trace") {
        if (op.trace_id) lines.push(`        trace_id: ${JSON.stringify(op.trace_id)}`);
      } else if (op.op === "log-cluster-patterns") {
        lines.push(`        min_count: ${op.min_count}`);
      } else if (op.op === "sec-filter-expired") {
        if (op.now_epoch_secs != null) lines.push(`        now_epoch_secs: ${op.now_epoch_secs}`);
      } else if (op.op === "sec-sort") {
        lines.push(`        by: ${JSON.stringify(op.by)}`);
        lines.push(`        descending: ${op.descending}`);
      } else if (op.op === "sec-filter-license") {
        if (op.allow.length > 0) lines.push(`        allow: ${JSON.stringify(op.allow)}`);
        if (op.deny.length > 0) lines.push(`        deny: ${JSON.stringify(op.deny)}`);
      } else if (op.op === "net-filter") {
        if (op.protocol) lines.push(`        protocol: ${JSON.stringify(op.protocol)}`);
        if (op.port != null) lines.push(`        port: ${op.port}`);
        if (op.ip_or_host) lines.push(`        ip_or_host: ${JSON.stringify(op.ip_or_host)}`);
        if (op.action) lines.push(`        action: ${JSON.stringify(op.action)}`);
      } else if (op.op === "net-anonymize-ip") {
        lines.push(`        ipv4_prefix_bits: ${op.ipv4_prefix_bits}`);
      } else if (op.op === "net-sort") {
        lines.push(`        by: ${JSON.stringify(op.by)}`);
        lines.push(`        descending: ${op.descending}`);
      } else if (op.op === "net-limit") {
        lines.push(`        limit: ${op.limit}`);
      } else if (op.op === "net-filter-bpf") {
        lines.push(`        expr: ${JSON.stringify(op.expr)}`);
      } else if (op.op === "devops-pin-versions") {
        lines.push(`        default_tag: ${JSON.stringify(op.default_tag)}`);
      } else if (op.op === "devops-filter") {
        if (op.kind) lines.push(`        kind: ${JSON.stringify(op.kind)}`);
        if (op.query) lines.push(`        query: ${JSON.stringify(op.query)}`);
      } else if (op.op === "devops-sort") {
        lines.push(`        by: ${JSON.stringify(op.by)}`);
        lines.push(`        descending: ${op.descending}`);
      } else if (op.op === "fin-convert-currency") {
        lines.push(`        target_currency: ${JSON.stringify(op.target_currency)}`);
        lines.push(`        rate: ${op.rate}`);
      } else if (op.op === "fin-filter") {
        if (op.query) lines.push(`        query: ${JSON.stringify(op.query)}`);
        if (op.min_amount != null) lines.push(`        min_amount: ${op.min_amount}`);
        if (op.max_amount != null) lines.push(`        max_amount: ${op.max_amount}`);
        if (op.direction) lines.push(`        direction: ${JSON.stringify(op.direction)}`);
      } else if (op.op === "fin-sort") {
        lines.push(`        by: ${JSON.stringify(op.by)}`);
        lines.push(`        descending: ${op.descending}`);
      } else if (op.op === "fin-split-tax") {
        lines.push(`        rate_pct: ${op.rate_pct}`);
        lines.push(`        tax_account: ${JSON.stringify(op.tax_account)}`);
      } else if (op.op === "acad-filter-year") {
        if (op.min_year != null) lines.push(`        min_year: ${op.min_year}`);
        if (op.max_year != null) lines.push(`        max_year: ${op.max_year}`);
      } else if (op.op === "acad-filter-type") {
        lines.push(`        entry_type: ${JSON.stringify(op.entry_type)}`);
      } else if (op.op === "acad-sort") {
        lines.push(`        by: ${JSON.stringify(op.by)}`);
        lines.push(`        descending: ${op.descending}`);
      } else if (op.op === "acad-format-style") {
        lines.push(`        style: ${JSON.stringify(op.style)}`);
      } else if (op.op === "ml-convert-chat-schema") {
        lines.push(`        schema: ${JSON.stringify(op.schema)}`);
      } else if (op.op === "ml-filter-examples") {
        if (op.role) lines.push(`        role: ${JSON.stringify(op.role)}`);
        if (op.min_tokens != null) lines.push(`        min_tokens: ${op.min_tokens}`);
        if (op.max_tokens != null) lines.push(`        max_tokens: ${op.max_tokens}`);
        if (op.query) lines.push(`        query: ${JSON.stringify(op.query)}`);
      } else if (op.op === "ml-edit-metadata") {
        lines.push(`        key: ${JSON.stringify(op.key)}`);
        lines.push(`        value: ${JSON.stringify(op.value)}`);
      } else if (op.op === "ml-quantize-estimate") {
        lines.push(`        bits: ${op.bits}`);
      } else if (op.op === "ml-sort") {
        lines.push(`        by: ${JSON.stringify(op.by)}`);
        lines.push(`        descending: ${op.descending}`);
      } else if (op.op === "ml-truncate-tokens") {
        lines.push(`        max_tokens: ${op.max_tokens}`);
      } else if (op.op === "med-filter-observations") {
        if (op.code) lines.push(`        code: ${JSON.stringify(op.code)}`);
        if (op.abnormal_only) lines.push(`        abnormal_only: true`);
        if (op.min_value != null) lines.push(`        min_value: ${op.min_value}`);
        if (op.max_value != null) lines.push(`        max_value: ${op.max_value}`);
        if (op.query) lines.push(`        query: ${JSON.stringify(op.query)}`);
      } else if (op.op === "med-filter-channels") {
        lines.push(`        channels: ${JSON.stringify(op.channels)}`);
        lines.push(`        drop: ${op.drop}`);
      } else if (op.op === "med-trim-signal") {
        lines.push(`        start_secs: ${op.start_secs}`);
        if (op.end_secs != null) lines.push(`        end_secs: ${op.end_secs}`);
      } else if (op.op === "med-window-level") {
        lines.push(`        center: ${op.center}`);
        lines.push(`        width: ${op.width}`);
      } else if (op.op === "med-sort") {
        lines.push(`        by: ${JSON.stringify(op.by)}`);
        lines.push(`        descending: ${op.descending}`);
      } else if (op.op === "med-resample-signal") {
        lines.push(`        target_hz: ${op.target_hz}`);
      } else if (op.op === "game-scale-voxels") {
        lines.push(`        factor: ${op.factor}`);
      } else if (op.op === "game-trim-mocap") {
        lines.push(`        start_frame: ${op.start_frame}`);
        if (op.end_frame != null) lines.push(`        end_frame: ${op.end_frame}`);
      } else if (op.op === "game-resample-mocap") {
        lines.push(`        target_fps: ${op.target_fps}`);
      } else if (op.op === "game-quantize-palette") {
        lines.push(`        max_colors: ${op.max_colors}`);
      } else if (op.op === "game-filter-regions") {
        if (op.query) lines.push(`        query: ${JSON.stringify(op.query)}`);
        if (op.min_size != null) lines.push(`        min_size: ${op.min_size}`);
      } else if (op.op === "game-sort") {
        lines.push(`        by: ${JSON.stringify(op.by)}`);
        lines.push(`        descending: ${op.descending}`);
      } else if (op.op === "telem-filter-ids") {
        if (op.can_ids.length > 0) lines.push(`        can_ids: [${op.can_ids.map((s) => JSON.stringify(s)).join(", ")}]`);
        if (op.topics.length > 0) lines.push(`        topics: [${op.topics.map((s) => JSON.stringify(s)).join(", ")}]`);
        if (op.query) lines.push(`        query: ${JSON.stringify(op.query)}`);
      } else if (op.op === "telem-resample") {
        lines.push(`        target_hz: ${op.target_hz}`);
      } else if (op.op === "telem-rebase-time") {
        lines.push(`        start_sec: ${op.start_sec}`);
      } else if (op.op === "telem-anonymize-gps") {
        lines.push(`        precision_decimals: ${op.precision_decimals}`);
        if (op.shift_lat !== 0) lines.push(`        shift_lat: ${op.shift_lat}`);
        if (op.shift_lon !== 0) lines.push(`        shift_lon: ${op.shift_lon}`);
      } else if (op.op === "telem-clamp-limits") {
        if (op.max_altitude_m != null) lines.push(`        max_altitude_m: ${op.max_altitude_m}`);
        if (op.max_speed_mps != null) lines.push(`        max_speed_mps: ${op.max_speed_mps}`);
        if (op.max_effort != null) lines.push(`        max_effort: ${op.max_effort}`);
      } else if (op.op === "telem-sort") {
        lines.push(`        by: ${JSON.stringify(op.by)}`);
        lines.push(`        descending: ${op.descending}`);
      }
    }
  }
  if (fanout && fanout.length > 0) {
    lines.push(`    exports:`);
    lines.push(`      - format: ${targetFormat}`);
    lines.push(`        filename: "{stem}.{ext}"`);
    if (quality && (targetFormat === "jpeg" || targetFormat === "webp")) {
      lines.push(`        quality: ${quality}`);
    }
    for (const branch of fanout) {
      lines.push(`      - format: ${branch.format}`);
      lines.push(`        filename: "{stem}${branch.suffix}.{ext}"`);
      if (branch.quality && (branch.format === "jpeg" || branch.format === "webp")) {
        lines.push(`        quality: ${branch.quality}`);
      }
      if (branch.width) {
        lines.push(`        ops:`);
        lines.push(`          - op: resize`);
        lines.push(`            width: ${branch.width}`);
        lines.push(`            mode: fit`);
      }
    }
  } else {
    lines.push(`    export:`);
    lines.push(`      format: ${targetFormat}`);
    if (quality && (targetFormat === "jpeg" || targetFormat === "webp")) {
      lines.push(`      quality: ${quality}`);
    }
  }
  return lines.join("\n");
}

export interface SharedRecipePayload {
  v: 1;
  ops: Operation[];
  targetFormat: Format | null;
  quality: number;
  when?: WhenTriggers;
  fanout?: FanoutBranch[];
}

export function encodeRecipeShareHash(payload: SharedRecipePayload): string {
  const json = JSON.stringify(payload);
  const bytes = new TextEncoder().encode(json);
  let binary = "";
  for (const b of bytes) binary += String.fromCharCode(b);
  const b64url = btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
  return `#recipe=${b64url}`;
}

export function decodeRecipeShareHash(hash: string): SharedRecipePayload | null {
  const match = /^#recipe=([A-Za-z0-9_-]+)$/.exec(hash.trim());
  if (!match) return null;
  try {
    const padded = match[1].replace(/-/g, "+").replace(/_/g, "/") + "===".slice((match[1].length + 3) % 4);
    const binary = atob(padded);
    const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
    const parsed = JSON.parse(new TextDecoder().decode(bytes)) as SharedRecipePayload;
    if (!parsed || parsed.v !== 1 || !Array.isArray(parsed.ops)) return null;
    return parsed;
  } catch {
    return null;
  }
}

// ---------- Rich browser preview engine (mirrors export2-core when running in Vite without Tauri) ----------

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.trim().toLowerCase().replace(/^#/, "");
  if (clean === "red") return [255, 0, 0];
  if (clean === "blue") return [0, 0, 255];
  if (clean === "green") return [0, 128, 0];
  if (clean.length === 6) {
    const n = Number.parseInt(clean, 16);
    if (!Number.isNaN(n)) return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  }
  return [255, 0, 0];
}

function rgbToHex(r: number, g: number, b: number): string {
  const to2 = (v: number) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, "0");
  return `#${to2(r)}${to2(g)}${to2(b)}`;
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const d = max - min;
  const l = (max + min) / 2;
  if (d < 1e-5) return [0, 0, l];
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h =
    max === rn ? ((gn - bn) / d) % 6 : max === gn ? (bn - rn) / d + 2 : (rn - gn) / d + 4;
  h *= 60;
  if (h < 0) h += 360;
  return [h, s, l];
}

function hslToRgb(h: number, s: number, l: number): [number, number, number] {
  const hh = ((h % 360) + 360) % 360;
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((hh / 60) % 2) - 1));
  const m = l - c / 2;
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  if (hh < 60) [r1, g1, b1] = [c, x, 0];
  else if (hh < 120) [r1, g1, b1] = [x, c, 0];
  else if (hh < 180) [r1, g1, b1] = [0, c, x];
  else if (hh < 240) [r1, g1, b1] = [0, x, c];
  else if (hh < 300) [r1, g1, b1] = [x, 0, c];
  else [r1, g1, b1] = [c, 0, x];
  return [Math.round((r1 + m) * 255), Math.round((g1 + m) * 255), Math.round((b1 + m) * 255)];
}

function hueDist(a: number, b: number): number {
  const d = Math.abs(a - b) % 360;
  return d > 180 ? 360 - d : d;
}

function colorMatches(hex: string, fromHex: string, tol: number): boolean {
  const [r1, g1, b1] = hexToRgb(hex);
  const [r2, g2, b2] = hexToRgb(fromHex);
  const [h1, s1] = rgbToHsl(r1, g1, b1);
  const [h2, s2] = rgbToHsl(r2, g2, b2);
  if (s2 < 0.15) {
    const dist = Math.hypot(r1 - r2, g1 - g2, b1 - b2) / (255 * Math.sqrt(3));
    return dist <= tol;
  }
  return s1 >= 0.12 && hueDist(h1, h2) <= 12 + tol * 60;
}

function globToRegex(pattern: string): RegExp {
  const escaped = pattern.replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*").replace(/\?/g, ".");
  return new RegExp(`^${escaped}$`, "i");
}

function loadImage(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error("Failed to decode image in browser preview"));
    img.src = src;
  });
}

async function browserFallbackInspect(bytesBase64: string, fileName: string): Promise<InspectResponse> {
  const lower = fileName.toLowerCase();
  const raw = atob(bytesBase64);

  if (lower.endsWith(".png") || lower.endsWith(".jpg") || lower.endsWith(".jpeg") || lower.endsWith(".webp") || lower.endsWith(".gif")) {
    const fmt: Format = lower.endsWith(".webp")
      ? "webp"
      : lower.endsWith(".jpg") || lower.endsWith(".jpeg")
        ? "jpeg"
        : lower.endsWith(".gif")
          ? "gif"
          : "png";
    const mime = fmt === "jpeg" ? "image/jpeg" : `image/${fmt}`;
    const dataUrl = `data:${mime};base64,${bytesBase64}`;
    const img = await loadImage(dataUrl);
    return {
      inspection: {
        format: fmt,
        kind: "raster",
        byte_size: raw.length,
        width: img.naturalWidth,
        height: img.naturalHeight,
        layers: [],
        colors: ["#dc2626", "#16a34a", "#ffffff"],
        animation: null,
        scene3d: null,
        export_targets: ["png", "webp", "jpeg", "gif", "ico", "icns", "svg"],
      },
      previewDataUrl: dataUrl,
    };
  }

  if (lower.endsWith(".svg")) {
    const layers = [...raw.matchAll(/<g[^>]*id="([^"]+)"[^>]*>/g)].map((m) => ({
      name: m[1],
      visible: !m[0].includes('display="none"'),
      layer_type: "group",
    }));
    const colors = [...new Set([...raw.matchAll(/#[0-9a-fA-F]{6}/g)].map((m) => m[0].toLowerCase()))];
    return {
      inspection: {
        format: "svg",
        kind: "vector",
        byte_size: raw.length,
        width: 320,
        height: 240,
        layers,
        colors,
        animation: null,
        scene3d: null,
        export_targets: ["svg", "png", "webp", "jpeg", "ico", "icns"],
      },
      previewDataUrl: `data:image/svg+xml;base64,${bytesBase64}`,
    };
  }

  if (lower.endsWith(".json")) {
    const parsed = JSON.parse(raw);
    const colors = new Set<string>();
    const collect = (node: unknown) => {
      if (!node || typeof node !== "object") return;
      const rec = node as Record<string, unknown>;
      if ((rec.ty === "fl" || rec.ty === "st") && rec.c && typeof rec.c === "object") {
        const k = (rec.c as Record<string, unknown>).k;
        if (Array.isArray(k) && typeof k[0] === "number") {
          colors.add(rgbToHex(k[0] * 255, (k[1] as number) * 255, (k[2] as number) * 255));
        } else if (Array.isArray(k)) {
          for (const kf of k) {
            const s = (kf as Record<string, unknown>)?.s;
            if (Array.isArray(s) && typeof s[0] === "number") {
              colors.add(rgbToHex(s[0] * 255, (s[1] as number) * 255, (s[2] as number) * 255));
            }
          }
        }
      }
      for (const v of Object.values(rec)) collect(v);
    };
    collect(parsed);
    const fr = parsed.fr ?? 60;
    const frames = Math.max(0, (parsed.op ?? 90) - (parsed.ip ?? 0));
    return {
      inspection: {
        format: "lottie",
        kind: "animation",
        byte_size: raw.length,
        width: parsed.w ?? 400,
        height: parsed.h ?? 400,
        layers: (parsed.layers ?? []).map((l: { nm?: string; hd?: boolean }) => ({
          name: l.nm ?? "layer",
          visible: !l.hd,
          layer_type: "shape",
        })),
        colors: [...colors],
        animation: { fps: fr, frames, duration_secs: fr > 0 ? frames / fr : 0, clips: [] },
        scene3d: null,
        export_targets: ["lottie", "png", "webp", "ico", "icns"],
      },
      previewDataUrl: null,
    };
  }

  // Parse GLB JSON chunk directly
  const bytes = Uint8Array.from(raw, (c) => c.charCodeAt(0));
  const view = new DataView(bytes.buffer);
  const jsonLen = bytes.length >= 20 ? view.getUint32(12, true) : 0;
  const gltf =
    jsonLen > 0 && 20 + jsonLen <= bytes.length
      ? JSON.parse(new TextDecoder().decode(bytes.slice(20, 20 + jsonLen)))
      : { nodes: [], materials: [], meshes: [], animations: [] };

  const activeNodeIndices: number[] = gltf.scenes?.[0]?.nodes ?? [];
  const allNodes: { name?: string }[] = gltf.nodes ?? [];
  const visibleNodes =
    activeNodeIndices.length > 0
      ? activeNodeIndices.map((idx) => allNodes[idx]?.name ?? `node_${idx}`)
      : allNodes.map((n, i) => n.name ?? `node_${i}`);

  const materials = (gltf.materials ?? []).map(
    (m: { name?: string; pbrMetallicRoughness?: { baseColorFactor?: number[] } }, idx: number) => {
      const f = m.pbrMetallicRoughness?.baseColorFactor ?? [1, 1, 1, 1];
      const toSrgb = (v: number) => (v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055);
      return {
        index: idx,
        name: m.name ?? `material_${idx}`,
        base_color: rgbToHex(toSrgb(f[0]) * 255, toSrgb(f[1]) * 255, toSrgb(f[2]) * 255),
        has_texture: false,
      };
    },
  );
  const clips = (gltf.animations ?? []).map((a: { name?: string }, i: number) => a.name ?? `clip_${i}`);

  const triCount = (() => {
    let total = 0;
    const accs = gltf.accessors ?? [];
    for (const m of gltf.meshes ?? []) {
      for (const p of m.primitives ?? []) {
        const idx = p.indices ?? p.attributes?.POSITION;
        if (idx != null && accs[idx]?.count) total += Math.floor(accs[idx].count / 3);
      }
    }
    return Math.max(1, total);
  })();

  return {
    inspection: {
      format: "glb",
      kind: "model3d",
      byte_size: raw.length,
      width: null,
      height: null,
      layers: [],
      colors: materials.map((m: { base_color: string }) => m.base_color),
      animation: clips.length > 0 ? { fps: null, frames: null, duration_secs: null, clips } : null,
      scene3d: {
        nodes: visibleNodes,
        materials,
        mesh_count: (gltf.meshes ?? []).length,
        triangle_count: triCount,
        texture_count: (gltf.images ?? []).length,
        animation_count: clips.length,
      },
      export_targets: ["glb", "gltf", "obj", "stl", "png"],
    },
    previewDataUrl: null,
  };
}

async function browserFallbackPreview(
  bytesBase64: string,
  fileName: string,
  ops: Operation[],
  targetFormat: Format | null,
  quality: number,
): Promise<PreviewResponse> {
  const started = performance.now();
  const base = await browserFallbackInspect(bytesBase64, fileName);
  const fmt = base.inspection.format;
  const outFmt = targetFormat ?? fmt;

  // 1. Raster PNG/JPG/WebP/GIF via HTML5 Canvas
  if (base.inspection.kind === "raster" && base.previewDataUrl) {
    const img = await loadImage(base.previewDataUrl);
    let canvas = document.createElement("canvas");
    canvas.width = img.naturalWidth;
    canvas.height = img.naturalHeight;
    let ctx = canvas.getContext("2d")!;
    ctx.drawImage(img, 0, 0);

    for (const op of ops) {
      const data = ctx.getImageData(0, 0, canvas.width, canvas.height);
      const px = data.data;
      if (op.op === "recolor") {
        const [fr, fg, fb] = hexToRgb(op.from);
        const [tr, tg, tb] = hexToRgb(op.to);
        const [fh, fs, fl] = rgbToHsl(fr, fg, fb);
        const [th, ts, tl] = rgbToHsl(tr, tg, tb);
        const maxHue = 12 + op.tolerance * 60;
        for (let i = 0; i < px.length; i += 4) {
          if (px[i + 3] === 0) continue;
          const [sh, ss, sl] = rgbToHsl(px[i], px[i + 1], px[i + 2]);
          if (ss >= 0.12 && hueDist(sh, fh) <= maxHue) {
            const [nr, ng, nb] = hslToRgb(
              th,
              Math.min(1, ss * (ts / Math.max(0.1, fs))),
              Math.max(0, Math.min(1, sl + (tl - fl) * 0.45)),
            );
            px[i] = nr;
            px[i + 1] = ng;
            px[i + 2] = nb;
          }
        }
        ctx.putImageData(data, 0, 0);
      } else if (op.op === "recolor-map") {
        const parsedPairs = op.pairs.map((p) => {
          const [fr, fg, fb] = hexToRgb(p.from);
          const [tr, tg, tb] = hexToRgb(p.to);
          return { f: rgbToHsl(fr, fg, fb), t: rgbToHsl(tr, tg, tb) };
        });
        const maxHue = 12 + op.tolerance * 60;
        for (let i = 0; i < px.length; i += 4) {
          if (px[i + 3] === 0) continue;
          const [sh, ss, sl] = rgbToHsl(px[i], px[i + 1], px[i + 2]);
          for (const pair of parsedPairs) {
            if (ss >= 0.12 && hueDist(sh, pair.f[0]) <= maxHue) {
              const [nr, ng, nb] = hslToRgb(
                pair.t[0],
                Math.min(1, ss * (pair.t[1] / Math.max(0.1, pair.f[1]))),
                Math.max(0, Math.min(1, sl + (pair.t[2] - pair.f[2]) * 0.45)),
              );
              px[i] = nr;
              px[i + 1] = ng;
              px[i + 2] = nb;
              break;
            }
          }
        }
        ctx.putImageData(data, 0, 0);
      } else if (op.op === "pad") {
        const next = document.createElement("canvas");
        next.width = Math.max(1, op.width);
        next.height = Math.max(1, op.height);
        const nctx = next.getContext("2d")!;
        if (op.background) {
          nctx.fillStyle = op.background;
          nctx.fillRect(0, 0, next.width, next.height);
        }
        const innerW = Math.max(1, next.width - op.margin * 2);
        const innerH = Math.max(1, next.height - op.margin * 2);
        const scale = Math.min(innerW / canvas.width, innerH / canvas.height);
        const dw = Math.max(1, Math.round(canvas.width * scale));
        const dh = Math.max(1, Math.round(canvas.height * scale));
        nctx.drawImage(canvas, Math.round((next.width - dw) / 2), Math.round((next.height - dh) / 2), dw, dh);
        canvas = next;
        ctx = nctx;
      } else if (op.op === "remove-bg") {
        const w = canvas.width;
        const h = canvas.height;
        const total = w * h;
        const bgRgb: [number, number, number] = op.background
          ? hexToRgb(op.background)
          : (() => {
              let rSum = 0;
              let gSum = 0;
              let bSum = 0;
              let count = 0;
              for (let x = 0; x < w; x += 1) {
                for (const y of [0, h - 1]) {
                  const idx = (y * w + x) * 4;
                  if (px[idx + 3] > 20) {
                    rSum += px[idx];
                    gSum += px[idx + 1];
                    bSum += px[idx + 2];
                    count += 1;
                  }
                }
              }
              return count > 0
                ? [Math.round(rSum / count), Math.round(gSum / count), Math.round(bSum / count)]
                : [255, 255, 255];
            })();
        const maxDist = Math.max(0.01, op.tolerance) * 441.67;
        const softDist = maxDist + Math.max(0, op.feather) * 441.67;
        const visited = new Uint8Array(total);
        const queue = new Int32Array(total);
        let head = 0;
        let tail = 0;
        const colorDist = (pIdx: number) => {
          const i = pIdx * 4;
          if (px[i + 3] < 16) return 0;
          return Math.hypot(px[i] - bgRgb[0], px[i + 1] - bgRgb[1], px[i + 2] - bgRgb[2]);
        };
        const enqueue = (pIdx: number) => {
          if (visited[pIdx]) return;
          if (colorDist(pIdx) <= softDist) {
            visited[pIdx] = 1;
            queue[tail++] = pIdx;
          }
        };
        for (let x = 0; x < w; x += 1) {
          enqueue(x);
          enqueue((h - 1) * w + x);
        }
        for (let y = 0; y < h; y += 1) {
          enqueue(y * w);
          enqueue(y * w + (w - 1));
        }
        while (head < tail) {
          const cur = queue[head++];
          const d = colorDist(cur);
          const i = cur * 4;
          if (d <= maxDist) {
            px[i + 3] = 0;
          } else if (softDist > maxDist) {
            const t = (d - maxDist) / (softDist - maxDist);
            px[i + 3] = Math.round(px[i + 3] * Math.max(0, Math.min(1, t)));
          }
          const cx = cur % w;
          const cy = (cur - cx) / w;
          if (cx > 0) enqueue(cur - 1);
          if (cx + 1 < w) enqueue(cur + 1);
          if (cy > 0) enqueue(cur - w);
          if (cy + 1 < h) enqueue(cur + w);
        }
        ctx.putImageData(data, 0, 0);
      } else if (op.op === "grayscale") {
        for (let i = 0; i < px.length; i += 4) {
          const y = Math.round(0.2126 * px[i] + 0.7152 * px[i + 1] + 0.0722 * px[i + 2]);
          px[i] = y;
          px[i + 1] = y;
          px[i + 2] = y;
        }
        ctx.putImageData(data, 0, 0);
      } else if (op.op === "invert") {
        for (let i = 0; i < px.length; i += 4) {
          px[i] = 255 - px[i];
          px[i + 1] = 255 - px[i + 1];
          px[i + 2] = 255 - px[i + 2];
        }
        ctx.putImageData(data, 0, 0);
      } else if (op.op === "trim") {
        let minX = canvas.width;
        let minY = canvas.height;
        let maxX = 0;
        let maxY = 0;
        for (let y = 0; y < canvas.height; y += 1) {
          for (let x = 0; x < canvas.width; x += 1) {
            if (px[(y * canvas.width + x) * 4 + 3] > op.tolerance) {
              if (x < minX) minX = x;
              if (y < minY) minY = y;
              if (x > maxX) maxX = x;
              if (y > maxY) maxY = y;
            }
          }
        }
        if (maxX >= minX && maxY >= minY) {
          const cw = maxX - minX + 1;
          const ch = maxY - minY + 1;
          const next = document.createElement("canvas");
          next.width = cw;
          next.height = ch;
          next.getContext("2d")!.drawImage(canvas, minX, minY, cw, ch, 0, 0, cw, ch);
          canvas = next;
          ctx = canvas.getContext("2d")!;
        }
      } else if (op.op === "resize" && (op.width || op.height)) {
        const tw = op.width ?? Math.round((canvas.width / canvas.height) * (op.height ?? canvas.height));
        const th = op.height ?? Math.round((canvas.height / canvas.width) * tw);
        const next = document.createElement("canvas");
        next.width = Math.max(1, tw);
        next.height = Math.max(1, th);
        next.getContext("2d")!.drawImage(canvas, 0, 0, next.width, next.height);
        canvas = next;
        ctx = canvas.getContext("2d")!;
      }
    }

    if (outFmt === "svg") {
      // Quantized horizontal run-length SVG tracer mirroring export2-core raster_to_svg
      const scale = Math.min(1, 96 / Math.max(canvas.width, canvas.height));
      const tw = Math.max(1, Math.round(canvas.width * scale));
      const th = Math.max(1, Math.round(canvas.height * scale));
      const small = document.createElement("canvas");
      small.width = tw;
      small.height = th;
      const sctx = small.getContext("2d")!;
      sctx.drawImage(canvas, 0, 0, tw, th);
      const sd = sctx.getImageData(0, 0, tw, th).data;
      const rects: string[] = [];
      const quant = (v: number) => Math.min(255, Math.round(v / 32) * 32);
      for (let y = 0; y < th; y += 1) {
        let x = 0;
        while (x < tw) {
          const i = (y * tw + x) * 4;
          if (sd[i + 3] < 24) {
            x += 1;
            continue;
          }
          const hex = rgbToHex(quant(sd[i]), quant(sd[i + 1]), quant(sd[i + 2]));
          const start = x;
          x += 1;
          while (x < tw) {
            const j = (y * tw + x) * 4;
            if (sd[j + 3] < 24) break;
            if (rgbToHex(quant(sd[j]), quant(sd[j + 1]), quant(sd[j + 2])) !== hex) break;
            x += 1;
          }
          rects.push(`<rect x="${start}" y="${y}" width="${x - start}" height="1" fill="${hex}"/>`);
        }
      }
      const svgOut = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${tw} ${th}" shape-rendering="crispEdges">\n${rects.join("\n")}\n</svg>`;
      const svgB64 = btoa(svgOut);
      return {
        sourceFormat: fmt,
        outputFormat: "svg",
        before: base.inspection,
        after: {
          ...base.inspection,
          format: "svg",
          kind: "vector",
          byte_size: svgOut.length,
          width: tw,
          height: th,
        },
        beforeDataUrl: base.previewDataUrl,
        afterDataUrl: `data:image/svg+xml;base64,${svgB64}`,
        afterTextSnippet: svgOut.slice(0, 1400),
        appliedOps: [...ops.map((o) => o.op), "trace-svg"],
        elapsedMs: Math.max(1, Math.round(performance.now() - started)),
      };
    }

    const mime =
      outFmt === "jpeg" ? "image/jpeg" : outFmt === "webp" ? "image/webp" : "image/png";
    const afterUrl = canvas.toDataURL(mime, quality / 100);
    const afterB64 = afterUrl.slice(afterUrl.indexOf(",") + 1);
    const afterBytes = Math.round((afterB64.length * 3) / 4);
    return {
      sourceFormat: fmt,
      outputFormat: outFmt,
      before: base.inspection,
      after: {
        ...base.inspection,
        format: outFmt,
        byte_size: afterBytes,
        width: canvas.width,
        height: canvas.height,
      },
      beforeDataUrl: base.previewDataUrl,
      afterDataUrl: afterUrl,
      afterTextSnippet: null,
      appliedOps: ops.map((o) => o.op),
      elapsedMs: Math.max(1, Math.round(performance.now() - started)),
    };
  }

  // 2. SVG
  if (fmt === "svg") {
    let svgText = atob(bytesBase64);
    for (const op of ops) {
      if (op.op === "recolor") {
        svgText = svgText.replace(/#[0-9a-fA-F]{6}/g, (match) =>
          colorMatches(match, op.from, op.tolerance) ? op.to : match,
        );
      } else if (op.op === "recolor-map") {
        svgText = svgText.replace(/#[0-9a-fA-F]{6}/g, (match) => {
          for (const pair of op.pairs) {
            if (colorMatches(match, pair.from, op.tolerance)) return pair.to;
          }
          return match;
        });
      } else if (op.op === "grayscale") {
        svgText = svgText.replace(/#[0-9a-fA-F]{6}/g, (match) => {
          const [r, g, b] = hexToRgb(match);
          const y = Math.round(0.2126 * r + 0.7152 * g + 0.0722 * b);
          return rgbToHex(y, y, y);
        });
      } else if (op.op === "invert") {
        svgText = svgText.replace(/#[0-9a-fA-F]{6}/g, (match) => {
          const [r, g, b] = hexToRgb(match);
          return rgbToHex(255 - r, 255 - g, 255 - b);
        });
      } else if (op.op === "strip-layers" && op.target.mode === "matching") {
        const rx = globToRegex(op.target.pattern);
        svgText = svgText.replace(/<g[^>]*id="([^"]+)"[^>]*>[\s\S]*?<\/g>/gi, (full, id) =>
          rx.test(id) ? "" : full,
        );
      } else if (op.op === "strip-layers" && op.target.mode === "hidden") {
        svgText = svgText.replace(/<g[^>]*display="none"[^>]*>[\s\S]*?<\/g>/gi, "");
      } else if (op.op === "flatten" || (op.op === "strip-layers" && op.target.mode === "all")) {
        svgText = svgText.replace(/<\/?g[^>]*>/gi, "");
      } else if (op.op === "optimize" || op.op === "strip-metadata") {
        svgText = svgText
          .replace(/<!--[\s\S]*?-->/g, "")
          .replace(/<metadata>[\s\S]*?<\/metadata>/gi, "")
          .replace(/\n\s*\n/g, "\n");
      }
    }
    const afterB64 = btoa(svgText);
    const afterInfo = await browserFallbackInspect(afterB64, fileName);
    return {
      sourceFormat: "svg",
      outputFormat: outFmt,
      before: base.inspection,
      after: { ...afterInfo.inspection, format: outFmt },
      beforeDataUrl: base.previewDataUrl,
      afterDataUrl: afterInfo.previewDataUrl,
      afterTextSnippet: svgText.slice(0, 1200),
      appliedOps: ops.map((o) => o.op),
      elapsedMs: Math.max(1, Math.round(performance.now() - started)),
    };
  }

  // 3. Lottie JSON
  if (fmt === "lottie") {
    const doc = JSON.parse(atob(bytesBase64));
    let compact = false;
    for (const op of ops) {
      if (op.op === "strip-layers" && Array.isArray(doc.layers)) {
        if (op.target.mode === "all") doc.layers = [];
        else if (op.target.mode === "hidden") doc.layers = doc.layers.filter((l: { hd?: boolean }) => !l.hd);
        else {
          const rx = globToRegex(op.target.pattern);
          doc.layers = doc.layers.filter((l: { nm?: string }) => !rx.test(l.nm ?? ""));
        }
      } else if (op.op === "recolor" || op.op === "recolor-map" || op.op === "grayscale" || op.op === "invert") {
        const visit = (node: unknown) => {
          if (!node || typeof node !== "object") return;
          const rec = node as Record<string, unknown>;
          const rewriteArr = (arr: number[]) => {
            const hex = rgbToHex(arr[0] * 255, arr[1] * 255, arr[2] * 255);
            if (op.op === "recolor" && colorMatches(hex, op.from, op.tolerance)) {
              const [r, g, b] = hexToRgb(op.to);
              return [r / 255, g / 255, b / 255, arr[3] ?? 1];
            }
            if (op.op === "recolor-map") {
              for (const pair of op.pairs) {
                if (colorMatches(hex, pair.from, op.tolerance)) {
                  const [r, g, b] = hexToRgb(pair.to);
                  return [r / 255, g / 255, b / 255, arr[3] ?? 1];
                }
              }
            }
            if (op.op === "grayscale") {
              const y = 0.2126 * arr[0] + 0.7152 * arr[1] + 0.0722 * arr[2];
              return [y, y, y, arr[3] ?? 1];
            }
            if (op.op === "invert") {
              return [1 - arr[0], 1 - arr[1], 1 - arr[2], arr[3] ?? 1];
            }
            return arr;
          };
          if ((rec.ty === "fl" || rec.ty === "st") && rec.c && typeof rec.c === "object") {
            const c = rec.c as Record<string, unknown>;
            if (Array.isArray(c.k) && typeof c.k[0] === "number") {
              c.k = rewriteArr(c.k as number[]);
            } else if (Array.isArray(c.k)) {
              for (const kf of c.k as Record<string, unknown>[]) {
                if (Array.isArray(kf.s) && typeof kf.s[0] === "number") kf.s = rewriteArr(kf.s as number[]);
              }
            }
          }
          for (const v of Object.values(rec)) visit(v);
        };
        visit(doc);
      } else if (op.op === "strip-animations") {
        doc.op = (doc.ip ?? 0) + 1;
      } else if (op.op === "strip-metadata") {
        delete doc.meta;
      } else if (op.op === "optimize") {
        compact = true;
      }
    }
    const serialized = compact ? JSON.stringify(doc) : JSON.stringify(doc, null, 2);
    const afterInfo = await browserFallbackInspect(btoa(serialized), fileName);
    return {
      sourceFormat: "lottie",
      outputFormat: "lottie",
      before: base.inspection,
      after: afterInfo.inspection,
      beforeDataUrl: null,
      afterDataUrl: null,
      afterTextSnippet: serialized.slice(0, 1200),
      appliedOps: ops.map((o) => o.op),
      elapsedMs: Math.max(1, Math.round(performance.now() - started)),
    };
  }

  // 4. GLB / glTF
  const afterScene = structuredClone(base.inspection) as AssetInspection;
  let estBytes = base.inspection.byte_size;
  for (const op of ops) {
    if (op.op === "strip-layers" && afterScene.scene3d) {
      if (op.target.mode === "matching") {
        const rx = globToRegex(op.target.pattern);
        afterScene.scene3d.nodes = afterScene.scene3d.nodes.filter((n) => !rx.test(n));
        estBytes = Math.max(200, estBytes - 36);
      } else if (op.target.mode === "all") {
        afterScene.scene3d.nodes = afterScene.scene3d.nodes.filter((n) => !/helper|rig/i.test(n));
      }
    } else if (op.op === "strip-animations" && afterScene.scene3d) {
      afterScene.scene3d.animation_count = 0;
      afterScene.animation = null;
      estBytes = Math.max(200, estBytes - 64);
    } else if (op.op === "recolor" && afterScene.scene3d) {
      const rx = op.target_name ? globToRegex(op.target_name) : null;
      for (const m of afterScene.scene3d.materials) {
        if ((rx && rx.test(m.name)) || (!rx && colorMatches(m.base_color, op.from, op.tolerance))) {
          m.base_color = op.to;
        }
      }
      afterScene.colors = afterScene.scene3d.materials.map((m) => m.base_color);
    } else if (op.op === "recolor-map" && afterScene.scene3d) {
      for (const m of afterScene.scene3d.materials) {
        for (const pair of op.pairs) {
          if (colorMatches(m.base_color, pair.from, op.tolerance)) {
            m.base_color = pair.to;
            break;
          }
        }
      }
      afterScene.colors = afterScene.scene3d.materials.map((m) => m.base_color);
    } else if (op.op === "grayscale" && afterScene.scene3d) {
      for (const m of afterScene.scene3d.materials) {
        const [r, g, b] = hexToRgb(m.base_color);
        const y = Math.round(0.2126 * r + 0.7152 * g + 0.0722 * b);
        m.base_color = rgbToHex(y, y, y);
      }
      afterScene.colors = afterScene.scene3d.materials.map((m) => m.base_color);
    } else if (op.op === "invert" && afterScene.scene3d) {
      for (const m of afterScene.scene3d.materials) {
        const [r, g, b] = hexToRgb(m.base_color);
        m.base_color = rgbToHex(255 - r, 255 - g, 255 - b);
      }
      afterScene.colors = afterScene.scene3d.materials.map((m) => m.base_color);
    } else if (op.op === "strip-metadata" || op.op === "optimize") {
      estBytes = Math.max(200, estBytes - 48);
    }
  }
  afterScene.format = outFmt;
  const scaleFactor = ops.reduce((acc, o) => (o.op === "scale-3d" ? acc * o.factor : acc), 1);
  const objSnippet =
    outFmt === "obj"
      ? `# Export2 Wavefront OBJ\no HeroBadgeMesh\n# Scale: ${scaleFactor.toFixed(2)}x · ${afterScene.scene3d?.triangle_count ?? 8} triangles\nv 0.000000 ${(1.05 * scaleFactor).toFixed(6)} 0.000000\nv ${(0.85 * scaleFactor).toFixed(6)} 0.000000 0.000000\nv 0.000000 0.000000 ${(0.85 * scaleFactor).toFixed(6)}\nf 1 3 2\n...`
      : null;
  const stlBytes = 84 + (afterScene.scene3d?.triangle_count ?? 8) * 50;
  afterScene.byte_size =
    outFmt === "gltf"
      ? Math.round(estBytes * 1.45)
      : outFmt === "obj"
        ? (objSnippet?.length ?? 280)
        : outFmt === "stl"
          ? stlBytes
          : estBytes;
  return {
    sourceFormat: fmt,
    outputFormat: outFmt,
    before: base.inspection,
    after: afterScene,
    beforeDataUrl: null,
    afterDataUrl: null,
    afterTextSnippet:
      outFmt === "obj"
        ? objSnippet
        : outFmt === "gltf"
          ? JSON.stringify(
              {
                asset: { version: "2.0" },
                nodes: afterScene.scene3d?.nodes ?? [],
                materials: afterScene.scene3d?.materials ?? [],
                animations: afterScene.scene3d?.animation_count ?? 0,
              },
              null,
              2,
            )
          : outFmt === "stl"
            ? `Binary STL · 80-byte header + ${afterScene.scene3d?.triangle_count ?? 8} triangles (${stlBytes} B)`
            : null,
    appliedOps: ops.map((o) => o.op),
    elapsedMs: Math.max(1, Math.round(performance.now() - started)),
  };
}
