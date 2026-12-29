//! 1-to-N Explode / Split engine: bursts multi-layer PSDs, grouped SVGs, or animated GIF/Lottie assets
//! into individual files packaged inside a single `.zip` archive with SHA-256 `export2-receipt.json`.

use std::io::Cursor;
use std::path::Path;

use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, DynamicImage, ImageFormat, RgbaImage};

use crate::bundle::{BundleEntry, BundleReceipt, create_zip_bundle};
use crate::engines::codegen::decode_dotlottie_json;
use crate::engines::lottie;
use crate::error::{Error, Result};
use crate::format::Format;

/// Output of exploding a multi-layer or multi-frame asset into a `.zip` bundle.
#[derive(Debug, Clone)]
pub struct ExplodedBundle {
    /// Source format detected.
    pub source_format: Format,
    /// Raw `.zip` bytes containing every extracted piece plus `export2-receipt.json`.
    pub zip_bytes: Vec<u8>,
    /// Build receipt with SHA-256 hashes of every extracted layer/frame.
    pub receipt: BundleReceipt,
}

/// Splits a multi-layer (`PSD`, `SVG`) or multi-frame (`GIF`, `Lottie`, `DotLottie`) asset into
/// individual files and packages them with a SHA-256 receipt inside one `.zip` archive.
///
/// # Errors
///
/// Returns an error when the source asset cannot be decoded or has no splittable items.
#[expect(clippy::too_many_lines, reason = "dispatches explode across all multi-item asset families")]
pub fn explode_bytes(bytes: &[u8], file_hint: Option<&Path>) -> Result<ExplodedBundle> {
    let format = Format::detect(file_hint, bytes)?;
    let raw_stem = file_hint
        .and_then(|p| p.file_stem())
        .and_then(|s| s.to_str())
        .unwrap_or("asset");
    let stem = sanitize_piece(raw_stem);

    let entries = match format {
        Format::Psd => explode_psd(bytes, &stem)?,
        Format::Svg => explode_svg_groups(bytes, &stem)?,
        Format::Gif => explode_gif_frames(bytes, &stem)?,
        Format::Lottie => explode_lottie_layers(bytes, &stem)?,
        Format::DotLottie => {
            let json = decode_dotlottie_json(bytes)?;
            explode_lottie_layers(&json, &stem)?
        }
        Format::Pdf | Format::Docx | Format::Pptx | Format::Epub => {
            crate::engines::document::explode_document(format, bytes, &stem)?
        }
        Format::Csv
        | Format::Tsv
        | Format::Xlsx
        | Format::JsonData
        | Format::Jsonl
        | Format::Yaml
        | Format::Toml
        | Format::XmlData
        | Format::Sql => crate::engines::data::explode_data(format, bytes, &stem)?,
        Format::Xcstrings
        | Format::AppleStrings
        | Format::AndroidXml
        | Format::Arb
        | Format::Po
        | Format::Xliff
        | Format::Properties
        | Format::Ini
        | Format::Dotenv
        | Format::Ics
        | Format::Vcf => crate::engines::localization::explode_localization(format, bytes, &stem)?,
        Format::Geojson
        | Format::GeojsonSeq
        | Format::Kml
        | Format::Kmz
        | Format::Gpx
        | Format::Topojson
        | Format::Wkt
        | Format::Polyline
        | Format::Shp => crate::engines::geo::explode_geo(format, bytes, &stem)?,
        Format::Fasta
        | Format::Fastq
        | Format::Genbank
        | Format::Gff3
        | Format::Bed
        | Format::BioVcf
        | Format::Pdb
        | Format::Mmcif
        | Format::Sdf => crate::engines::bio::explode_bio(format, bytes, &stem)?,
        Format::Dxf
        | Format::Gcode
        | Format::Hpgl
        | Format::Gerber
        | Format::Excellon
        | Format::KicadPcb
        | Format::Step
        | Format::Iges
        | Format::Dst => crate::engines::cad::explode_cad(format, bytes, &stem)?,
        Format::Midi
        | Format::MusicXml
        | Format::Mxl
        | Format::Abc
        | Format::LilyPond
        | Format::ChordPro
        | Format::Rtttl
        | Format::Mml
        | Format::MidCsv => crate::engines::music::explode_music(format, bytes, &stem)?,
        Format::Zip
        | Format::Tar
        | Format::TarGz
        | Format::Gzip
        | Format::Cpio
        | Format::Ar
        | Format::Deb
        | Format::Whl
        | Format::Jar => crate::engines::archive::explode_archive(format, bytes, &stem)?,
        Format::Eml
        | Format::Mbox
        | Format::Har
        | Format::Warc
        | Format::Rss
        | Format::Atom
        | Format::JsonFeed
        | Format::Opml
        | Format::Mhtml => crate::engines::web::explode_web(format, bytes, &stem)?,
        Format::Syslog
        | Format::Cef
        | Format::Leef
        | Format::Clf
        | Format::Logfmt
        | Format::Otlp
        | Format::ChromeTrace
        | Format::Folded
        | Format::Prom => crate::engines::logs::explode_logs(format, bytes, &stem)?,
        Format::Pem
        | Format::Der
        | Format::Csr
        | Format::Jwk
        | Format::Jwks
        | Format::Jwt
        | Format::SshKey
        | Format::Pgp
        | Format::Sbom => crate::engines::security::explode_security(format, bytes, &stem)?,
        Format::Pcap
        | Format::Pcapng
        | Format::DnsZone
        | Format::Hosts
        | Format::Netflow
        | Format::Zeek
        | Format::Iptables
        | Format::Haproxy
        | Format::Nginx => crate::engines::network::explode_network(format, bytes, &stem)?,
        Format::Dockerfile
        | Format::Compose
        | Format::K8s
        | Format::Terraform
        | Format::OpenApi
        | Format::Graphql
        | Format::Protobuf
        | Format::GhActions
        | Format::Helm => crate::engines::devops::explode_devops(format, bytes, &stem)?,
        Format::Ofx
        | Format::Qif
        | Format::Mt940
        | Format::Camt053
        | Format::Pain001
        | Format::Nacha
        | Format::Beancount
        | Format::Ledger
        | Format::Xbrl => crate::engines::finance::explode_finance(format, bytes, &stem)?,
        Format::Bibtex
        | Format::Ris
        | Format::CslJson
        | Format::Endnote
        | Format::Latex
        | Format::OrgMode
        | Format::Turtle
        | Format::JsonLd
        | Format::Graphml => crate::engines::academic::explode_academic(format, bytes, &stem)?,
        Format::Gguf
        | Format::Safetensors
        | Format::Onnx
        | Format::Npy
        | Format::HfTokenizer
        | Format::ChatJsonl
        | Format::ModelCard
        | Format::MlEval
        | Format::PeftConfig => crate::engines::ml::explode_ml(format, bytes, &stem)?,
        Format::Dicom
        | Format::Hl7
        | Format::FhirJson
        | Format::FhirNdjson
        | Format::Cda
        | Format::Edf
        | Format::Nifti
        | Format::Wfdb
        | Format::Astm => crate::engines::med::explode_med(format, bytes, &stem)?,
        Format::Vox
        | Format::Bvh
        | Format::Tmx
        | Format::Ldtk
        | Format::Aseprite
        | Format::Bmfont
        | Format::Atlas
        | Format::Mtl
        | Format::Yarn => crate::engines::game::explode_game(format, bytes, &stem)?,
        Format::Dbc
        | Format::CanAsc
        | Format::Candump
        | Format::Mcap
        | Format::Urdf
        | Format::GazeboSdf
        | Format::Nmea
        | Format::InfluxLp
        | Format::Waypoints => crate::engines::telemetry::explode_telemetry(format, bytes, &stem)?,
        other => {
            return Err(Error::codec(
                other.extension(),
                format!(
                    "explode supports PSD layers, SVG groups, GIF frames, Lottie/dotLottie layers, PDF/DOCX/PPTX/EPUB documents, spreadsheet/data files, localization/config catalogs, geospatial maps/tracks, scientific/bio files, 2D CAD/PCB/CAM files, symbolic music/MIDI scores, and archive/package containers (got {other})"
                ),
            ));
        }
    };

    let (zip_bytes, receipt) = create_zip_bundle(&entries);
    Ok(ExplodedBundle {
        source_format: format,
        zip_bytes,
        receipt,
    })
}

fn explode_psd(bytes: &[u8], stem: &str) -> Result<Vec<BundleEntry>> {
    let doc = crate::engines::psd::parse_psd_safe(bytes)?;
    let w = doc.width();
    let h = doc.height();
    let mut entries = Vec::new();
    for (idx, layer) in doc.layers().iter().enumerate() {
        let rgba = layer.rgba();
        let Some(img) = RgbaImage::from_raw(w, h, rgba) else {
            continue;
        };
        let png = encode_rgba_png(&img)?;
        let safe_name = sanitize_piece(layer.name());
        entries.push(BundleEntry {
            path: format!("{stem}/layer_{:02}_{safe_name}.png", idx + 1),
            input_bytes: bytes.len(),
            bytes: png,
            format: "png".to_owned(),
        });
    }
    if entries.is_empty() {
        let flat = doc.rgba();
        if let Some(img) = RgbaImage::from_raw(w, h, flat) {
            let png = encode_rgba_png(&img)?;
            entries.push(BundleEntry {
                path: format!("{stem}/composite.png"),
                input_bytes: bytes.len(),
                bytes: png,
                format: "png".to_owned(),
            });
        }
    }
    Ok(entries)
}

fn explode_svg_groups(bytes: &[u8], stem: &str) -> Result<Vec<BundleEntry>> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| Error::codec("svg", format!("invalid UTF-8 SVG: {e}")))?;
    let open_end = text
        .find("<svg")
        .and_then(|s| text[s..].find('>').map(|e| s + e + 1))
        .ok_or_else(|| Error::codec("svg", "missing <svg> root tag"))?;
    let svg_open = &text[..open_end];
    let mut entries = Vec::new();
    let mut cursor = open_end;
    let mut idx = 0usize;

    while let Some(start) = find_next_g_open(text, cursor) {
        let Some(end) = find_matching_g_close(text, start) else {
            break;
        };
        let group_xml = &text[start..end];
        let id = extract_id_attr(group_xml).unwrap_or_else(|| format!("group_{:02}", idx + 1));
        let standalone = format!("{svg_open}\n  {group_xml}\n</svg>\n");
        entries.push(BundleEntry {
            path: format!("{stem}/{:02}_{}.svg", idx + 1, sanitize_piece(&id)),
            input_bytes: bytes.len(),
            bytes: standalone.into_bytes(),
            format: "svg".to_owned(),
        });
        idx += 1;
        cursor = end;
    }

    if entries.is_empty() {
        entries.push(BundleEntry {
            path: format!("{stem}/01_root.svg"),
            input_bytes: bytes.len(),
            bytes: bytes.to_vec(),
            format: "svg".to_owned(),
        });
    }
    Ok(entries)
}

fn explode_gif_frames(bytes: &[u8], stem: &str) -> Result<Vec<BundleEntry>> {
    let decoder = GifDecoder::new(Cursor::new(bytes))
        .map_err(|e| Error::codec("gif", format!("GIF decode error: {e}")))?;
    let frames = decoder
        .into_frames()
        .collect_frames()
        .map_err(|e| Error::codec("gif", format!("GIF frame decode error: {e}")))?;
    let mut entries = Vec::with_capacity(frames.len());
    for (idx, frame) in frames.into_iter().enumerate() {
        let img = frame.into_buffer();
        let png = encode_rgba_png(&img)?;
        entries.push(BundleEntry {
            path: format!("{stem}/frame_{:03}.png", idx + 1),
            input_bytes: bytes.len(),
            bytes: png,
            format: "png".to_owned(),
        });
    }
    Ok(entries)
}

fn explode_lottie_layers(bytes: &[u8], stem: &str) -> Result<Vec<BundleEntry>> {
    let val: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|e| Error::codec("lottie", format!("invalid Lottie JSON: {e}")))?;
    let layers = val
        .get("layers")
        .and_then(|l| l.as_array())
        .cloned()
        .unwrap_or_default();
    let mut entries = Vec::new();
    for (idx, layer) in layers.iter().enumerate() {
        let mut isolated = val.clone();
        if let Some(obj) = isolated.as_object_mut() {
            obj.insert("layers".to_owned(), serde_json::Value::Array(vec![layer.clone()]));
        }
        let name = layer
            .get("nm")
            .and_then(|n| n.as_str())
            .unwrap_or("layer");
        let serialized = serde_json::to_vec_pretty(&isolated).unwrap_or_default();
        entries.push(BundleEntry {
            path: format!("{stem}/layer_{:02}_{}.json", idx + 1, sanitize_piece(name)),
            input_bytes: bytes.len(),
            bytes: serialized,
            format: "lottie".to_owned(),
        });
    }
    if let Ok((thumb, _)) = lottie::process(bytes, Format::Png, &[], Some(90)) {
        entries.push(BundleEntry {
            path: format!("{stem}/preview.png"),
            input_bytes: bytes.len(),
            bytes: thumb,
            format: "png".to_owned(),
        });
    }
    Ok(entries)
}

fn encode_rgba_png(img: &RgbaImage) -> Result<Vec<u8>> {
    let mut cursor = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut cursor, ImageFormat::Png)
        .map_err(|e| Error::codec("png", format!("PNG encode failed: {e}")))?;
    Ok(cursor.into_inner())
}

fn find_next_g_open(text: &str, mut from: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    while let Some(rel) = text[from..].find("<g") {
        let pos = from + rel;
        let next = bytes.get(pos + 2).copied();
        if matches!(next, Some(b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/')) {
            return Some(pos);
        }
        from = pos + 2;
    }
    None
}

fn find_matching_g_close(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut pos = start;
    let mut depth = 0usize;
    while pos < bytes.len() {
        let rel = text[pos..].find('<')?;
        let tag_start = pos + rel;
        let after = &text[tag_start..];
        if after.starts_with("</g")
            && matches!(bytes.get(tag_start + 3), Some(b'>' | b' ' | b'\t' | b'\n' | b'\r'))
        {
            let close_end = text[tag_start..].find('>')? + tag_start + 1;
            depth = depth.saturating_sub(1);
            pos = close_end;
            if depth == 0 {
                return Some(close_end);
            }
            continue;
        }
        if after.starts_with("<g")
            && matches!(bytes.get(tag_start + 2), Some(b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/'))
        {
            let tag_end = text[tag_start..].find('>')? + tag_start + 1;
            let self_closing = tag_end >= 2 && bytes[tag_end - 2] == b'/';
            if !self_closing {
                depth += 1;
            } else if depth == 0 {
                return Some(tag_end);
            }
            pos = tag_end;
            continue;
        }
        pos = tag_start + 1;
    }
    None
}

fn extract_id_attr(tag: &str) -> Option<String> {
    let head_end = tag.find('>')?;
    let head = &tag[..head_end];
    for q in ['"', '\''] {
        let needle = format!("id={q}");
        if let Some(i) = head.find(&needle) {
            let rest = &head[i + needle.len()..];
            if let Some(e) = rest.find(q) {
                return Some(rest[..e].to_owned());
            }
        }
    }
    None
}

fn sanitize_piece(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "item".to_owned()
    } else {
        trimmed.chars().take(32).collect()
    }
}
